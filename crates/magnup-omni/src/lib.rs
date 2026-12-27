//! magnup-omni: runs the support centre's outside channels (5.0, karar 0062,
//! docs/OMNICHANNEL.md §3, docs/OMNI-IC-PROTOKOL.md).
//!
//! It keeps no data. Every `inbox_refresh` it reads from magnupd's internal API which
//! inboxes to run (with their secrets) and starts or stops one task per inbox; every
//! `outbox_every` it takes the replies waiting to go out and sends them through their inbox's
//! channel, then reports what happened. Customers' messages go to magnupd as they come.
//!
//! Channels: Telegram (bot API, long polling: no public address needed) and e-mail (IMAP in,
//! SMTP out).

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::task::JoinHandle;

pub mod bridge_discord;
pub mod bridge_matrix;
pub mod bridge_slack;
pub mod bridge_telegram;
pub mod bridge_whatsapp;
pub mod bridges;
pub mod email;
pub mod meta;
pub mod telegram;
pub mod ws;

/// Nanoseconds since 1970 (unique ids).
pub fn now_nanos() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)
}

#[derive(Clone, Debug)]
pub struct Settings {
    /// magnupd's internal API, e.g. `http://127.0.0.1:8092`.
    pub magnupd: String,
    pub token: String,
    /// `https://api.telegram.org` (another address only for tests).
    pub telegram_api: String,
    pub inbox_refresh: Duration,
    pub outbox_every: Duration,
    /// Telegram's long-poll wait (seconds).
    pub poll_wait: u64,
    /// How often a mailbox is read.
    pub email_poll: Duration,
    /// Tests only: plain IMAP/SMTP without TLS or login to SMTP, private addresses allowed.
    pub email_insecure: bool,
    /// Meta's APIs (other addresses only for tests) and the Graph API version.
    pub graph_api: String,
    pub instagram_api: String,
    pub graph_version: String,
    /// How often a Meta token is checked and WhatsApp's templates read.
    pub meta_recheck: Duration,
    /// Bridges to other networks (docs/KOPRULER.md): how often what should run is read, and
    /// what is to be done.
    pub bridge_refresh: Duration,
    pub bridge_every: Duration,
    pub discord_api: String,
    pub slack_api: String,
    /// Tests only: Matrix servers without TLS and on private addresses, plain WebSockets.
    pub bridge_insecure: bool,
    /// The WhatsApp helper (`magnup-wa-bridge`) and where it keeps its keys.
    pub wa_helper: std::path::PathBuf,
    pub data_dir: std::path::PathBuf,
}

impl Settings {
    pub fn new(magnupd: impl Into<String>, token: impl Into<String>) -> Self {
        Settings {
            magnupd: magnupd.into().trim_end_matches('/').to_string(),
            token: token.into(),
            telegram_api: "https://api.telegram.org".into(),
            inbox_refresh: Duration::from_secs(30),
            outbox_every: Duration::from_secs(1),
            poll_wait: 25,
            email_poll: Duration::from_secs(60),
            email_insecure: false,
            graph_api: "https://graph.facebook.com".into(),
            instagram_api: "https://graph.instagram.com".into(),
            graph_version: "v26.0".into(),
            meta_recheck: Duration::from_secs(1800),
            bridge_refresh: Duration::from_secs(30),
            bridge_every: Duration::from_secs(1),
            discord_api: "https://discord.com/api/v10".into(),
            slack_api: "https://slack.com/api".into(),
            bridge_insecure: false,
            wa_helper: "magnup-wa-bridge".into(),
            data_dir: "/var/lib/magnup-omni".into(),
        }
    }
}

/// A request's error without its address: Telegram's addresses hold the bot token, and an
/// error's text must never carry it into a log or a status shown to admins.
pub fn clean_err(e: reqwest::Error) -> String {
    e.without_url().to_string()
}

/// magnupd's internal API.
#[derive(Clone)]
pub struct Magnupd {
    http: reqwest::Client,
    base: String,
    token: String,
}

impl Magnupd {
    pub fn new(s: &Settings) -> Self {
        let http = reqwest::Client::builder().timeout(Duration::from_secs(20)).redirect(reqwest::redirect::Policy::none()).build().expect("http client");
        Magnupd { http, base: s.magnupd.clone(), token: s.token.clone() }
    }

    pub(crate) async fn call(&self, path: &str, body: Option<Value>) -> Result<Value, String> {
        let url = format!("{}{path}", self.base);
        let req = match body {
            Some(b) => self.http.post(url).json(&b),
            None => self.http.get(url),
        };
        let r = req.bearer_auth(&self.token).send().await.map_err(clean_err)?;
        let status = r.status();
        if !status.is_success() {
            return Err(format!("magnupd {path}: {status}"));
        }
        r.json().await.map_err(clean_err)
    }

    pub async fn inboxes(&self) -> Result<Vec<Value>, String> {
        Ok(self.call("/omni/v1/inboxes", None).await?["inboxes"].as_array().cloned().unwrap_or_default())
    }

    pub async fn inbound(&self, msg: Value) -> Result<Value, String> {
        self.call("/omni/v1/inbound", Some(msg)).await
    }

    pub async fn outbox(&self) -> Result<Vec<Value>, String> {
        Ok(self.call("/omni/v1/outbox", Some(json!({"limit": 20}))).await?["items"].as_array().cloned().unwrap_or_default())
    }

    pub async fn delivery(&self, body: Value) -> Result<(), String> {
        self.call("/omni/v1/delivery", Some(body)).await.map(|_| ())
    }

    pub async fn templates(&self, inbox: i64, templates: Value) -> Result<(), String> {
        self.call("/omni/v1/templates", Some(json!({"inbox": inbox, "templates": templates}))).await.map(|_| ())
    }

    /// Hands over a file a customer sent. None: not taken (a program, too big, no room).
    /// `medium`: the one [`Magnupd::media`] named, which it then belongs to.
    pub async fn put_file(&self, inbox: i64, name: &str, mime: &str, bytes: Vec<u8>, medium: Option<i64>) -> Result<Option<String>, String> {
        let name = percent_encoding::utf8_percent_encode(name, percent_encoding::NON_ALPHANUMERIC).to_string();
        let mime = if mime.is_ascii() && !mime.is_empty() && !mime.contains(|c: char| c.is_control()) { mime } else { "application/octet-stream" };
        let mut req = self.http.post(format!("{}/omni/v1/files/{inbox}", self.base)).timeout(Duration::from_secs(120)).header("x-filename", name).header("content-type", mime).body(bytes);
        if let Some(m) = medium {
            req = req.header("x-media", m.to_string());
        }
        let r = req.bearer_auth(&self.token).send().await.map_err(clean_err)?;
        if !r.status().is_success() {
            return Err(format!("magnupd files: {}", r.status()));
        }
        Ok(r.json::<Value>().await.map_err(clean_err)?["file"].as_str().map(str::to_string))
    }

    /// A file a reply carries.
    pub async fn get_file(&self, id: &str) -> Result<Vec<u8>, String> {
        let r = self.http.get(format!("{}/omni/v1/files/{id}", self.base)).timeout(Duration::from_secs(120)).bearer_auth(&self.token).send().await.map_err(clean_err)?;
        if !r.status().is_success() {
            return Err(format!("magnupd files: {}", r.status()));
        }
        Ok(r.bytes().await.map_err(clean_err)?.to_vec())
    }

    /// Media that came only by name (Meta), to be fetched.
    pub async fn media(&self) -> Result<Vec<Value>, String> {
        Ok(self.call("/omni/v1/media", Some(json!({"limit": 10}))).await?["items"].as_array().cloned().unwrap_or_default())
    }

    pub async fn media_gone(&self, id: i64) {
        let _ = self.call(&format!("/omni/v1/media/{id}"), Some(json!({}))).await;
    }

    pub async fn status(&self, inbox: i64, ok: bool, error: Option<&str>, info: Value) {
        if let Err(e) = self.call("/omni/v1/status", Some(json!({"inbox": inbox, "ok": ok, "error": error, "info": info}))).await {
            tracing::debug!("status {inbox}: {e}");
        }
    }
}

/// The largest file that is fetched from a channel.
pub const MAX_FILE: usize = 25 * 1024 * 1024;

/// A download of at most [`MAX_FILE`] bytes: Err(true) when it is bigger or gone for good,
/// Err(false) when it may work later.
pub async fn download(req: reqwest::RequestBuilder) -> Result<(String, Vec<u8>), bool> {
    let mut r = req.timeout(Duration::from_secs(120)).send().await.map_err(|_| false)?;
    let s = r.status();
    if !s.is_success() {
        return Err(s.is_client_error() && s.as_u16() != 429);
    }
    if r.content_length().is_some_and(|n| n as usize > MAX_FILE) {
        return Err(true);
    }
    let mime = r.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let mut out = Vec::new();
    while let Some(c) = r.chunk().await.map_err(|_| false)? {
        if out.len() + c.len() > MAX_FILE {
            return Err(true);
        }
        out.extend_from_slice(&c);
    }
    Ok((mime, out))
}

/// A file of a reply: its bytes, name and type.
pub struct Attached {
    pub name: String,
    pub mime: String,
    /// Its address for a day or two (Instagram fetches it itself).
    pub url: String,
    pub bytes: Vec<u8>,
}

/// A reply's files, read from magnupd.
pub async fn attached(api: &Magnupd, item: &Value) -> Result<Vec<Attached>, String> {
    let mut out = Vec::new();
    for f in item["files"].as_array().into_iter().flatten() {
        let t = |k: &str| f[k].as_str().unwrap_or("").to_string();
        out.push(Attached { bytes: api.get_file(&t("id")).await?, name: t("name"), mime: t("mime"), url: t("url") });
    }
    Ok(out)
}

/// A name for a file that came without one.
pub fn name_for(kind: &str, mime: &str) -> String {
    let ext = match mime.split(';').next().unwrap_or("").trim() {
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/webp" => "webp",
        "image/gif" => "gif",
        "audio/ogg" | "audio/opus" => "ogg",
        "audio/mpeg" => "mp3",
        "audio/mp4" | "audio/aac" | "audio/x-m4a" => "m4a",
        "audio/amr" => "amr",
        "video/mp4" => "mp4",
        "video/3gpp" => "3gp",
        "video/webm" => "webm",
        "application/pdf" => "pdf",
        _ => "bin",
    };
    format!("{kind}.{ext}")
}

/// What happened to one reply.
#[derive(Debug, PartialEq, Eq)]
pub enum Sent {
    Ok { external_id: Option<String> },
    /// The channel refused it for good (blocked by the customer, invalid recipient…).
    Failed(String),
    /// Try again later (network, rate limit): nothing is reported, the claim times out and
    /// magnupd queues it again.
    Later(String),
}

/// A running inbox: what can send its replies.
#[derive(Clone)]
pub enum Channel {
    Telegram(Arc<telegram::Bot>),
    Email(Arc<email::Mailer>),
    Meta(Arc<meta::Meta>),
}

impl Channel {
    async fn send(&self, api: &Magnupd, item: &Value) -> Sent {
        let files = match attached(api, item).await {
            Ok(f) => f,
            Err(e) => return Sent::Later(e),
        };
        match self {
            Channel::Telegram(bot) => bot.send(item, files).await,
            Channel::Email(m) => m.send(item, files).await,
            Channel::Meta(m) => m.send(item, files).await,
        }
    }
}

/// A part of a reply did not go. Before anything went it may be tried again; after, trying
/// again would send the customer the first parts twice, so it is told to the agent.
pub(crate) fn stopped(sent: &Option<String>, r: Sent) -> Sent {
    match (sent, r) {
        (Some(_), Sent::Later(e)) => Sent::Failed(format!("only a part was sent: {e}")),
        (_, r) => r,
    }
}

struct Running {
    fingerprint: String,
    channel: Channel,
    task: JoinHandle<()>,
}

/// Changes to an inbox's kind, settings or secrets restart its task.
fn fingerprint(inbox: &Value) -> String {
    let mut h = Sha256::new();
    h.update(inbox["kind"].to_string());
    h.update(inbox["config"].to_string());
    h.update(inbox["secrets"].to_string());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Runs until `stop` resolves.
pub async fn run(s: Settings, stop: impl std::future::Future<Output = ()>) {
    let api = Magnupd::new(&s);
    let mut running: HashMap<i64, Running> = HashMap::new();
    let mut refresh = tokio::time::interval(s.inbox_refresh);
    let mut outbox = tokio::time::interval(s.outbox_every);
    outbox.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    // The channels first: a reply taken before its inbox runs would have nowhere to go.
    refresh.tick().await;
    sync_inboxes(&s, &api, &mut running).await;
    // Ends with this, however this ends.
    let _bridges = bridges::Guard(tokio::spawn(bridges::run(s.clone(), api.clone())));
    tokio::pin!(stop);
    loop {
        tokio::select! {
            _ = &mut stop => break,
            _ = refresh.tick() => sync_inboxes(&s, &api, &mut running).await,
            _ = outbox.tick() => {
                send_outbox(&api, &running).await;
                fetch_media(&api, &running).await;
            }
        }
    }
    for (_, r) in running.drain() {
        r.task.abort();
    }
}

async fn sync_inboxes(s: &Settings, api: &Magnupd, running: &mut HashMap<i64, Running>) {
    let inboxes = match api.inboxes().await {
        Ok(v) => v,
        Err(e) => {
            // Once: with both features off magnupd does not listen here at all.
            static TOLD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if TOLD.swap(true, std::sync::atomic::Ordering::Relaxed) {
                tracing::debug!("{e}");
            } else {
                tracing::info!("magnupd is not reached ({e}); trying again quietly. Is [support] or [bridges] on in magnupd.toml?");
            }
            return;
        }
    };
    let mut seen = Vec::new();
    for inbox in inboxes {
        let Some(id) = inbox["id"].as_i64() else { continue };
        seen.push(id);
        let fp = fingerprint(&inbox);
        if running.get(&id).is_some_and(|r| r.fingerprint == fp && !r.task.is_finished()) {
            continue;
        }
        if let Some(old) = running.remove(&id) {
            old.task.abort();
        }
        let started = match inbox["kind"].as_str() {
            Some("telegram") => telegram::start(s, api.clone(), &inbox).map(|(bot, task)| (Channel::Telegram(bot), task)),
            Some("email") => email::start(s, api.clone(), &inbox).map(|(m, task)| (Channel::Email(m), task)),
            Some("whatsapp" | "messenger" | "instagram") => meta::start(s, api.clone(), &inbox).map(|(m, task)| (Channel::Meta(m), task)),
            _ => None,
        };
        if let Some((channel, task)) = started {
            tracing::info!("kanal başladı: kutu {id} ({})", inbox["kind"].as_str().unwrap_or(""));
            running.insert(id, Running { fingerprint: fp, channel, task });
        }
    }
    // Turned off, deleted or broken: stopped.
    running.retain(|id, r| {
        let keep = seen.contains(id);
        if !keep {
            r.task.abort();
            tracing::info!("kanal durdu: kutu {id}");
        }
        keep
    });
}

/// Photos and files customers sent through Meta: its webhooks only name them.
async fn fetch_media(api: &Magnupd, running: &HashMap<i64, Running>) {
    let Ok(items) = api.media().await else { return };
    for m in items {
        let (Some(id), Some(inbox)) = (m["id"].as_i64(), m["inbox"].as_i64()) else { continue };
        let Some(Running { channel: Channel::Meta(meta), .. }) = running.get(&inbox) else { continue };
        match meta.fetch(&m["ref"]).await {
            Ok((name, mime, bytes)) => match api.put_file(inbox, &name, &mime, bytes, Some(id)).await {
                Ok(Some(_)) => {}
                Ok(None) => api.media_gone(id).await,
                Err(e) => tracing::debug!("medium {id}: {e}"),
            },
            Err(true) => api.media_gone(id).await,
            // Taken again in two minutes, five times at most.
            Err(false) => {}
        }
    }
}

async fn send_outbox(api: &Magnupd, running: &HashMap<i64, Running>) {
    let items = match api.outbox().await {
        Ok(v) => v,
        Err(e) => {
            tracing::debug!("{e}");
            return;
        }
    };
    for item in items {
        let Some(id) = item["id"].as_i64() else { continue };
        let inbox = item["inbox"].as_i64().unwrap_or(0);
        let result = match running.get(&inbox) {
            Some(r) => r.channel.send(api, &item).await,
            // Its inbox is not running (just turned on, or its channel failed to start): left
            // for later; magnupd queues it again when the claim times out.
            None => Sent::Later("channel not running".into()),
        };
        let body = match result {
            Sent::Ok { external_id } => json!({"message": id, "status": "sent", "external_id": external_id}),
            Sent::Failed(e) => json!({"message": id, "status": "failed", "error": e}),
            Sent::Later(e) => {
                tracing::debug!("reply {id}: later: {e}");
                continue;
            }
        };
        if let Err(e) = api.delivery(body).await {
            tracing::warn!("reply {id}: {e}");
        }
    }
}
