//! Bridges to other networks (5.0 K7, karar 0062, docs/KOPRULER.md): people's own accounts
//! (Telegram, WhatsApp, Matrix, Slack) and bots that mirror channels (Discord, Slack).
//!
//! As with the support channels, nothing is kept here: what should run comes from magnupd
//! (`/omni/v1/bridges`), and every second what is to be done (`/omni/v1/bridges/work`):
//! sign-ins, codes, messages to send. The one exception is WhatsApp, whose keys live beside its
//! helper. Codes, passwords and messages are never logged.
//!
//! An error that starts with `@` is one of ours: the apps have words for it. The others are the
//! network's own.

use crate::{bridge_discord, bridge_matrix, bridge_slack, bridge_telegram, bridge_whatsapp, Magnupd, Settings};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

/// How long a code, a password or a new try is waited for.
pub const LOGIN_WAIT: Duration = Duration::from_secs(15 * 60);

/// What a network's code has to work with.
#[derive(Clone)]
pub struct Ctx {
    pub s: Settings,
    pub api: Magnupd,
    pub id: i64,
    pub network: String,
    pub config: Value,
    /// `{api_id, api_hash}`.
    pub telegram: Value,
    pub history_days: i64,
    signed: Arc<AtomicBool>,
}

pub enum Start {
    Login(Value),
    Session(Value),
}

pub enum Cmd {
    Answer(String),
    Retry,
    Send { message: i64, room: String, text: String },
    Read { room: String, message: Option<String> },
}

/// Why a connection ended.
#[derive(Debug)]
pub enum End {
    /// The network says this account is signed out here.
    SignedOut(String),
    /// Signing in failed; the person can try again.
    Login(String),
    /// Something passing: tried again by itself.
    Later(String),
}

/// What happened to a message.
pub enum Did {
    Sent(Option<String>),
    Failed(String),
    /// Not known to have left: magnupd hands it out again later.
    Later,
}

impl Ctx {
    async fn post(&self, path: &str, body: Value) -> Result<(), String> {
        self.api.call(&format!("/omni/v1/bridges{path}"), Some(body)).await.map(|_| ())
    }

    /// Hands something over, trying again while magnupd is away (a minute at most).
    async fn sure(&self, path: &str, body: Value) -> Result<(), String> {
        let mut wait = 1;
        loop {
            match self.post(path, body.clone()).await {
                Ok(()) => return Ok(()),
                // Gone (removed meanwhile) or refused: not to be tried again.
                Err(e) if e.contains(": 4") => {
                    tracing::debug!("{e}");
                    return Ok(());
                }
                Err(e) if wait > 32 => return Err(e),
                Err(_) => {
                    tokio::time::sleep(Duration::from_secs(wait)).await;
                    wait *= 2;
                }
            }
        }
    }

    pub async fn state(&self, state: &str, name: Option<&str>, step: Option<Value>, error: Option<&str>) {
        let _ = self.sure("/account", json!({"account": self.id, "state": state, "name": name, "step": step, "error": error})).await;
    }

    /// Saves what signs this account in next time.
    pub async fn session(&self, v: &Value) -> Result<(), String> {
        self.sure("/account", json!({"account": self.id, "session": v})).await?;
        self.signed.store(true, Ordering::Relaxed);
        Ok(())
    }

    pub async fn rooms(&self, rooms: Vec<Value>) -> Result<(), String> {
        for part in rooms.chunks(500) {
            self.sure("/rooms", json!({"account": self.id, "rooms": part})).await?;
        }
        Ok(())
    }

    pub async fn messages(&self, messages: Vec<Value>) -> Result<(), String> {
        for part in messages.chunks(200) {
            self.sure("/messages", json!({"account": self.id, "messages": part})).await?;
        }
        Ok(())
    }

    pub async fn done(&self, message: i64, did: Did) {
        let body = match did {
            Did::Sent(id) => json!({"message": message, "status": "sent", "external_id": id}),
            Did::Failed(e) => json!({"message": message, "status": "failed", "error": e}),
            Did::Later => return,
        };
        let _ = self.sure("/done", body).await;
    }

    pub async fn bot(&self, body: Value) {
        let mut body = body;
        body["bot"] = json!(self.id);
        let _ = self.sure("/bot", body).await;
    }

    /// The bot's owner sees that what is said here does not arrive there, and when it does again.
    pub async fn told(&self, did: &Did, failing: &mut bool) {
        match did {
            Did::Failed(e) => {
                *failing = true;
                self.bot(json!({"state": "on", "error": e})).await;
            }
            _ if *failing => {
                *failing = false;
                self.bot(json!({"state": "on"})).await;
            }
            _ => {}
        }
    }

    pub async fn link_done(&self, out: i64, did: Did) {
        let body = match did {
            Did::Sent(id) => json!({"out": out, "status": "sent", "external_id": id}),
            Did::Failed(e) => {
                tracing::info!("köprü {}: {e}", self.id);
                json!({"out": out, "status": "failed", "error": e})
            }
            Did::Later => return,
        };
        let _ = self.sure("/done", body).await;
    }

    pub async fn link_said(&self, body: Value) {
        let _ = self.sure("/link", body).await;
    }
}

/// A task that ends with whatever holds it.
pub struct Guard(pub JoinHandle<()>);

impl Drop for Guard {
    fn drop(&mut self) {
        self.0.abort();
    }
}

struct Account {
    tx: mpsc::Sender<Cmd>,
    signed: Arc<AtomicBool>,
    task: Guard,
}

/// `(link, channel there)`.
pub type Links = Vec<(i64, String)>;

struct Bot {
    secrets: String,
    links: watch::Sender<Links>,
    tx: mpsc::Sender<Value>,
    task: Guard,
}

async fn connect(ctx: &Ctx, start: &mut Start, rx: &mut mpsc::Receiver<Cmd>) -> End {
    match ctx.network.as_str() {
        "matrix" => bridge_matrix::run(ctx, start, rx).await,
        "slack" => bridge_slack::run(ctx, start, rx).await,
        "telegram" => bridge_telegram::run(ctx, start, rx).await,
        "whatsapp" => bridge_whatsapp::run(ctx, start, rx).await,
        n => End::SignedOut(format!("unknown network {n}")),
    }
}

/// One account, kept connected until it is signed out.
async fn account(ctx: Ctx, mut start: Start, mut rx: mpsc::Receiver<Cmd>) {
    let mut fails = 0u32;
    loop {
        let began = Instant::now();
        let end = connect(&ctx, &mut start, &mut rx).await;
        if began.elapsed() > Duration::from_secs(120) {
            fails = 0;
        }
        match end {
            End::SignedOut(e) => {
                ctx.state("signed_out", None, None, Some(&e)).await;
                return;
            }
            End::Login(e) => {
                ctx.state("error", None, None, Some(&e)).await;
                let again = tokio::time::timeout(LOGIN_WAIT, async {
                    loop {
                        match rx.recv().await {
                            Some(Cmd::Retry) => return true,
                            Some(_) => {}
                            None => return false,
                        }
                    }
                });
                if again.await != Ok(true) {
                    return;
                }
                fails = 0;
            }
            End::Later(e) => {
                fails += 1;
                tracing::debug!("köprü {} ({}): {e}", ctx.id, ctx.network);
                // Signing in does not wait behind the person's back.
                if matches!(start, Start::Login(_)) {
                    if fails >= 3 {
                        ctx.state("error", None, None, Some(&e)).await;
                    }
                } else if fails >= 2 {
                    ctx.state("error", None, None, Some(&e)).await;
                }
                let wait = Duration::from_secs(2u64.pow(fails.min(8)).min(300));
                let _ = tokio::time::timeout(wait, async {
                    loop {
                        match rx.recv().await {
                            Some(Cmd::Retry) | None => return,
                            // Handed out again by magnupd once connected.
                            Some(_) => {}
                        }
                    }
                })
                .await;
            }
        }
    }
}

async fn bot(ctx: Ctx, secrets: Value, links: watch::Receiver<Links>, mut rx: mpsc::Receiver<Value>) {
    let mut fails = 0u32;
    loop {
        let began = Instant::now();
        let end = match ctx.network.as_str() {
            "discord" => bridge_discord::run(&ctx, &secrets, &links, &mut rx).await,
            "slack" => bridge_slack::run_bot(&ctx, &secrets, &links, &mut rx).await,
            _ => return,
        };
        if began.elapsed() > Duration::from_secs(120) {
            fails = 0;
        }
        fails += 1;
        let (e, wait) = match end {
            // A wrong token or a missing permission: until it is changed there.
            End::SignedOut(e) | End::Login(e) => (Some(e), 300),
            End::Later(e) => ((fails >= 2).then_some(e), 2u64.pow(fails.min(8)).min(300)),
        };
        if let Some(e) = e {
            ctx.bot(json!({"state": "error", "error": e})).await;
        }
        tokio::time::sleep(Duration::from_secs(wait)).await;
    }
}

struct Bridges {
    s: Settings,
    api: Magnupd,
    accounts: HashMap<i64, Account>,
    bots: HashMap<i64, Bot>,
    telegram: Value,
    history_days: i64,
}

impl Bridges {
    fn ctx(&self, id: i64, network: &str, config: Value) -> Ctx {
        Ctx {
            s: self.s.clone(),
            api: self.api.clone(),
            id,
            network: network.to_string(),
            config,
            telegram: self.telegram.clone(),
            history_days: self.history_days,
            signed: Default::default(),
        }
    }

    fn start(&mut self, id: i64, network: &str, config: Value, start: Start) {
        let ctx = self.ctx(id, network, config);
        let signed = ctx.signed.clone();
        signed.store(matches!(start, Start::Session(_)), Ordering::Relaxed);
        let (tx, rx) = mpsc::channel(256);
        let task = Guard(tokio::spawn(account(ctx, start, rx)));
        self.accounts.insert(id, Account { tx, signed, task });
    }

    /// Starts and stops what magnupd says. `false`: bridges are off there.
    async fn sync(&mut self) -> bool {
        // Signed in before asking: one that signs in meanwhile is not in the answer yet.
        let before: Vec<i64> = self.accounts.iter().filter(|(_, a)| a.signed.load(Ordering::Relaxed)).map(|(id, _)| *id).collect();
        let v = match self.api.call("/omni/v1/bridges", Some(json!({}))).await {
            Ok(v) => v,
            Err(e) if e.contains(": 404") => {
                self.accounts.clear();
                self.bots.clear();
                return false;
            }
            Err(e) => {
                tracing::debug!("{e}");
                return true;
            }
        };
        self.telegram = v["telegram"].clone();
        self.history_days = v["history_days"].as_i64().unwrap_or(7);
        let mut seen = Vec::new();
        for a in v["accounts"].as_array().into_iter().flatten() {
            let (Some(id), Some(net)) = (a["id"].as_i64(), a["network"].as_str()) else { continue };
            seen.push(id);
            if self.accounts.get(&id).is_none_or(|a| a.task.0.is_finished()) && !a["session"].is_null() {
                self.start(id, net, a["config"].clone(), Start::Session(a["session"].clone()));
                tracing::info!("köprü başladı: hesap {id} ({net})");
            }
        }
        self.accounts.retain(|id, a| !a.task.0.is_finished() && (seen.contains(id) || !before.contains(id)));
        let mut seen = Vec::new();
        for b in v["bots"].as_array().into_iter().flatten() {
            let (Some(id), Some(net)) = (b["id"].as_i64(), b["network"].as_str()) else { continue };
            seen.push(id);
            let links: Links = b["links"].as_array().into_iter().flatten().filter_map(|l| Some((l["id"].as_i64()?, l["external"].as_str()?.to_string()))).collect();
            let secrets = b["secrets"].to_string();
            if let Some(old) = self.bots.get(&id).filter(|o| o.secrets == secrets && !o.task.0.is_finished()) {
                old.links.send_if_modified(|l| {
                    let new = *l != links;
                    *l = links.clone();
                    new
                });
                continue;
            }
            let (ltx, lrx) = watch::channel(links);
            let (tx, rx) = mpsc::channel(256);
            let task = Guard(tokio::spawn(bot(self.ctx(id, net, Value::Null), b["secrets"].clone(), lrx, rx)));
            self.bots.insert(id, Bot { secrets, links: ltx, tx, task });
            tracing::info!("köprü başladı: bot {id} ({net})");
        }
        self.bots.retain(|id, _| seen.contains(id));
        true
    }

    async fn work(&mut self) -> bool {
        let v = match self.api.call("/omni/v1/bridges/work", Some(json!({}))).await {
            Ok(v) => v,
            Err(e) => return !e.contains(": 404"),
        };
        if v["changed"] == true {
            self.sync().await;
        }
        for w in v["work"].as_array().into_iter().flatten() {
            self.one(w).await;
        }
        true
    }

    async fn one(&mut self, w: &Value) {
        let id = w["account"].as_i64().unwrap_or(0);
        let text = |k: &str| w[k].as_str().unwrap_or("").to_string();
        let cmd = match w["type"].as_str().unwrap_or("") {
            "login" => {
                self.start(id, &text("network"), w["config"].clone(), Start::Login(w["login"].clone()));
                return;
            }
            "logout" => {
                self.accounts.remove(&id);
                let ctx = self.ctx(id, &text("network"), w["config"].clone());
                let session = w["session"].clone();
                tokio::spawn(async move {
                    let api = ctx.api.clone();
                    let _ = tokio::time::timeout(Duration::from_secs(60), logout(ctx, session)).await;
                    let _ = api.call("/omni/v1/bridges/done", Some(json!({"gone": id}))).await;
                });
                return;
            }
            "link" => {
                if let Some(b) = w["bot"].as_i64().and_then(|b| self.bots.get(&b)) {
                    let _ = b.tx.try_send(w.clone());
                }
                return;
            }
            "answer" => Cmd::Answer(text("answer")),
            "retry" => {
                if self.accounts.get(&id).is_none_or(|a| a.task.0.is_finished()) {
                    // Its sign-in was forgotten here (a restart, or it waited too long). One
                    // that was signed in is started again by `sync`.
                    self.sync().await;
                    if !self.accounts.contains_key(&id) {
                        if text("network") == "whatsapp" {
                            self.start(id, "whatsapp", Value::Null, Start::Login(json!({})));
                        } else {
                            self.ctx(id, &text("network"), Value::Null).state("error", None, None, Some("@expired")).await;
                        }
                    }
                    return;
                }
                Cmd::Retry
            }
            "send" => Cmd::Send { message: w["message"].as_i64().unwrap_or(0), room: text("room"), text: text("text") },
            "read" => Cmd::Read { room: text("room"), message: w["message"].as_str().map(str::to_string) },
            _ => return,
        };
        if let Some(a) = self.accounts.get(&id) {
            let _ = a.tx.try_send(cmd);
        }
    }
}

async fn logout(ctx: Ctx, session: Value) {
    match ctx.network.as_str() {
        "matrix" => bridge_matrix::logout(&ctx, &session).await,
        "telegram" => bridge_telegram::logout(&ctx, &session).await,
        "whatsapp" => bridge_whatsapp::logout(&ctx, &session).await,
        // Slack: the tokens belong to the person's own Slack app and are simply forgotten.
        _ => {}
    }
}

pub async fn run(s: Settings, api: Magnupd) {
    let mut b = Bridges { s: s.clone(), api, accounts: HashMap::new(), bots: HashMap::new(), telegram: Value::Null, history_days: 7 };
    let mut on = false;
    let mut refreshed: Option<Instant> = None;
    loop {
        if refreshed.is_none_or(|t| t.elapsed() >= s.bridge_refresh) {
            on = b.sync().await;
            refreshed = Some(Instant::now());
        }
        if on {
            on = b.work().await;
        }
        tokio::time::sleep(s.bridge_every).await;
    }
}

/// Percent-encodes one part of a path.
pub fn enc(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Reads an answer, `max` bytes at most.
pub async fn read_json(mut r: reqwest::Response, max: usize) -> Result<Value, String> {
    let mut buf = Vec::new();
    while let Some(part) = r.chunk().await.map_err(crate::clean_err)? {
        buf.extend_from_slice(&part);
        if buf.len() > max {
            return Err("answer too large".into());
        }
    }
    if buf.is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_slice(&buf).map_err(|_| "not JSON".to_string())
}

/// Text cut at `max` characters, with a sign that it was.
pub fn cut(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    s.chars().take(max - 1).chain(['…']).collect()
}

pub fn now_ms() -> i64 {
    (crate::now_nanos() / 1_000_000) as i64
}
