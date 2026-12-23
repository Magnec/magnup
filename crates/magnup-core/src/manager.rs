//! Supervises one connection per account, reconnects with backoff, and merges all
//! events into a single stream tagged with the account id.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use magnup_irc::{ClientHandle, Event, Message, NetworkState, ServerConfig};
use serde::Serialize;
use tokio::sync::{mpsc, watch};
use uuid::Uuid;

use crate::account::{Account, AccountKind, AccountStore, StoreError};
use crate::history::{History, StoredLine};
use crate::ignore::is_ignored;
use crate::input::{parse_input, Input};

type IgnoreMap = Arc<RwLock<HashMap<Uuid, Vec<String>>>>;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct Settings {
    #[serde(default = "yes")]
    history_enabled: bool,
}

fn yes() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Settings { history_enabled: true }
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Passwords supplied at connect time from the OS secure store. `Debug` shows only which
/// ones are set.
#[derive(Clone, Default)]
pub struct Secrets {
    pub server_password: Option<String>,
    pub sasl_password: Option<String>,
    /// Session token of a Magnup account.
    pub token: Option<String>,
    /// PEM private key of the IRC network's client certificate (CertFP).
    pub client_key: Option<String>,
}

impl std::fmt::Debug for Secrets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Secrets")
            .field("server_password", &self.server_password.is_some())
            .field("sasl_password", &self.sasl_password.is_some())
            .field("token", &self.token.is_some())
            .field("client_key", &self.client_key.is_some())
            .finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "status")]
pub enum ConnStatus {
    Connecting,
    Connected,
    /// Waiting before the next attempt.
    Reconnecting {
        in_secs: u64,
    },
    Disconnected,
}

/// Serialized with a `source` field: `{"source":"Irc","type":"Message",...}`,
/// `{"source":"Status","status":"Reconnecting","in_secs":2}`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "source")]
pub enum CoreEventKind {
    Status(ConnStatus),
    Irc(Event),
    /// Feedback for the user that did not come from the network (bad command, connect error).
    /// `key`/`args` say which (see `notice.rs`) so the app words it in its language; `text`
    /// is the English fallback; `error` marks failures.
    Notice {
        buffer: String,
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        key: Option<String>,
        #[serde(skip_serializing_if = "serde_json::Value::is_null")]
        args: serde_json::Value,
        error: bool,
    },
    /// The user asked to open a private window (`/query`).
    OpenBuffer {
        buffer: String,
    },
    /// Magnup server traffic (see `magnup.rs`).
    Magnup(crate::magnup::MagnupEvent),
}

impl CoreEventKind {
    /// A [`CoreEventKind::Notice`] from a key of `notice.rs`.
    pub fn notice(buffer: &str, key: &str, args: serde_json::Value) -> CoreEventKind {
        CoreEventKind::Notice {
            buffer: buffer.to_string(),
            text: crate::notice::text(key, &args),
            key: Some(key.to_string()),
            error: crate::notice::is_error(key),
            args,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CoreEvent {
    pub account: Uuid,
    pub kind: CoreEventKind,
}

struct Running {
    stop: watch::Sender<bool>,
    handle: Arc<Mutex<Option<ClientHandle>>>,
    magnup: Option<Arc<crate::magnup::Shared>>,
}

pub struct Manager {
    store: AccountStore,
    running: HashMap<Uuid, Running>,
    events: mpsc::UnboundedSender<CoreEvent>,
    history: Option<Arc<History>>,
    history_enabled: Arc<AtomicBool>,
    ignores: IgnoreMap,
    settings_path: Option<PathBuf>,
    /// Our profile picture id on IRC networks (karar 0043), shared with every connection.
    irc_avatar: Arc<RwLock<Option<String>>>,
}

const BACKOFF_START: u64 = 2;
const BACKOFF_MAX: u64 = 60;

impl Manager {
    /// Opens the account store in `data_dir` (or memory if `None`) and returns the event stream.
    pub fn new(data_dir: Option<&Path>) -> Result<(Manager, mpsc::UnboundedReceiver<CoreEvent>), StoreError> {
        let store = match data_dir {
            Some(d) => AccountStore::open(d)?,
            None => AccountStore::memory(),
        };
        let settings_path = data_dir.map(|d| d.join("settings.json"));
        let settings: Settings = settings_path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        // History is optional: if the database cannot be opened the app still works.
        let history = data_dir
            .and_then(|d| History::open(&d.join("history.db")).ok())
            .map(Arc::new);
        if let Some(h) = &history {
            let _ = h.prune();
        }
        let ignores: HashMap<Uuid, Vec<String>> = store.list().iter().map(|a| (a.id, a.ignore.clone())).collect();
        let (tx, rx) = mpsc::unbounded_channel();
        Ok((
            Manager {
                store,
                running: HashMap::new(),
                events: tx,
                history,
                history_enabled: Arc::new(AtomicBool::new(settings.history_enabled)),
                ignores: Arc::new(RwLock::new(ignores)),
                settings_path,
                irc_avatar: Arc::new(RwLock::new(None)),
            },
            rx,
        ))
    }

    pub fn accounts(&self) -> &[Account] {
        self.store.list()
    }

    pub fn add_irc_account(&mut self, name: &str, config: ServerConfig) -> Result<Uuid, StoreError> {
        let id = self.store.add(name, AccountKind::Irc { config })?;
        self.ignores.write().expect("ignore lock").insert(id, Vec::new());
        Ok(id)
    }

    pub fn add_magnup_account(&mut self, name: &str, config: crate::magnup::MagnupConfig, autoconnect: bool) -> Result<Uuid, StoreError> {
        let id = self.store.add(name, AccountKind::Magnup { config })?;
        if !autoconnect {
            if let Some(mut a) = self.store.get(id).cloned() {
                a.autoconnect = false;
                self.store.update(a)?;
            }
        }
        self.ignores.write().expect("ignore lock").insert(id, Vec::new());
        Ok(id)
    }

    pub fn is_magnup(&self, id: Uuid) -> bool {
        matches!(self.store.get(id).map(|a| &a.kind), Some(AccountKind::Magnup { .. }))
    }

    fn emit_magnup(&self, id: Uuid, ev: crate::magnup::MagnupEvent) {
        let _ = self.events.send(CoreEvent { account: id, kind: CoreEventKind::Magnup(ev) });
    }

    /// Sends a `magnup/1` request; the answer comes back as `MagnupEvent::Reply { req }`.
    pub fn magnup_request(&self, id: Uuid, req: u64, method: &str, params: serde_json::Value) {
        let handle = self.running.get(&id).and_then(|r| r.magnup.as_ref()).and_then(|m| m.handle.lock().unwrap().clone());
        let sent = handle.is_some_and(|h| h.request(Some(req), method, params));
        if !sent {
            self.emit_magnup(
                id,
                crate::magnup::MagnupEvent::Reply {
                    req,
                    ok: false,
                    r: serde_json::Value::Null,
                    err: serde_json::json!({"code": "offline", "msg": "Sunucuya bağlı değil"}),
                },
            );
        }
    }

    /// Uploads a file or avatar to a Magnup server. Must be called inside a Tokio runtime.
    pub fn magnup_upload(&self, id: Uuid, req: u64, path: &str, kind: &str) {
        let Some(shared) = self.running.get(&id).and_then(|r| r.magnup.clone()) else {
            self.emit_magnup(
                id,
                crate::magnup::MagnupEvent::Reply {
                    req,
                    ok: false,
                    r: serde_json::Value::Null,
                    err: serde_json::json!({"code": "offline", "msg": "Sunucuya bağlı değil"}),
                },
            );
            return;
        };
        let cfg = shared.config.lock().unwrap().clone();
        let token = shared.token.lock().unwrap().clone();
        let events = self.events.clone();
        let emit: crate::magnup::Emit = Arc::new(move |ev| {
            let _ = events.send(CoreEvent { account: id, kind: CoreEventKind::Magnup(ev) });
        });
        tokio::spawn(crate::magnup::upload(cfg, token, req, path.to_string(), kind.to_string(), emit));
    }

    pub fn update_account(&mut self, account: Account) -> Result<bool, StoreError> {
        if let (AccountKind::Magnup { config }, Some(r)) = (&account.kind, self.running.get(&account.id)) {
            if let Some(m) = &r.magnup {
                *m.config.lock().unwrap() = config.clone();
            }
        }
        self.ignores
            .write()
            .expect("ignore lock")
            .insert(account.id, account.ignore.clone());
        self.store.update(account)
    }

    pub fn remove_account(&mut self, id: Uuid) -> Result<bool, StoreError> {
        self.disconnect(id);
        if let Some(h) = &self.history {
            let _ = h.delete_account(id);
        }
        self.ignores.write().expect("ignore lock").remove(&id);
        self.store.remove(id)
    }

    /// Shares (or, with None, stops sharing) our profile picture id with Magnup users on
    /// every IRC network, now and after reconnects (karar 0043).
    pub fn set_irc_avatar(&self, id: Option<String>) {
        *self.irc_avatar.write().expect("avatar lock") = id.clone();
        for r in self.running.values() {
            if let Some(h) = r.handle.lock().expect("handle lock").as_ref() {
                h.set_avatar(id.clone());
            }
        }
    }

    /// Sends a prepared message (e.g. with IRCv3 tags). Returns false if not connected.
    pub fn send_message(&self, id: Uuid, msg: Message) -> bool {
        let handle = self
            .running
            .get(&id)
            .and_then(|r| r.handle.lock().expect("handle lock").clone());
        handle.is_some_and(|h| h.send(msg))
    }

    // ---- ignore list

    pub fn ignore_list(&self, id: Uuid) -> Vec<String> {
        self.store.get(id).map(|a| a.ignore.clone()).unwrap_or_default()
    }

    /// Adds a pattern. Returns false if it was already there.
    pub fn ignore(&mut self, id: Uuid, mask: &str) -> Result<bool, StoreError> {
        let Some(mut acc) = self.store.get(id).cloned() else {
            return Ok(false);
        };
        if acc.ignore.iter().any(|m| m.eq_ignore_ascii_case(mask)) {
            return Ok(false);
        }
        acc.ignore.push(mask.to_string());
        self.update_account(acc)?;
        Ok(true)
    }

    /// Removes a pattern. Returns false if it was not on the list.
    pub fn unignore(&mut self, id: Uuid, mask: &str) -> Result<bool, StoreError> {
        let Some(mut acc) = self.store.get(id).cloned() else {
            return Ok(false);
        };
        let before = acc.ignore.len();
        acc.ignore.retain(|m| !m.eq_ignore_ascii_case(mask));
        if acc.ignore.len() == before {
            return Ok(false);
        }
        self.update_account(acc)?;
        Ok(true)
    }

    // ---- history

    /// Encrypts the local history with this 32-byte key from the system keyring (karar 0043).
    pub fn set_history_key(&self, key: &[u8]) -> Option<crate::history::KeyOutcome> {
        self.history.as_ref().and_then(|h| h.set_key(key).ok())
    }

    pub fn history_encrypted(&self) -> bool {
        self.history.as_ref().is_some_and(|h| h.encrypted())
    }

    pub fn history_enabled(&self) -> bool {
        self.history.is_some() && self.history_enabled.load(Ordering::Relaxed)
    }

    pub fn set_history_enabled(&mut self, enabled: bool) {
        self.history_enabled.store(enabled, Ordering::Relaxed);
        if let Some(p) = &self.settings_path {
            let json = serde_json::to_string_pretty(&Settings {
                history_enabled: enabled,
            })
            .unwrap_or_default();
            let _ = std::fs::write(p, json);
        }
    }

    /// Windows with stored history for an account.
    pub fn history_buffers(&self, id: Uuid) -> Vec<String> {
        self.history
            .as_ref()
            .and_then(|h| h.buffers(id).ok())
            .unwrap_or_default()
    }

    pub fn history_load(&self, id: Uuid, buffer: &str, limit: u32) -> Vec<StoredLine> {
        self.history_load_before(id, buffer, i64::MAX, limit)
    }

    /// Lines older than `before_ts` (ms): scrolling up in an IRC window.
    pub fn history_load_before(&self, id: Uuid, buffer: &str, before_ts: i64, limit: u32) -> Vec<StoredLine> {
        self.history
            .as_ref()
            .and_then(|h| h.load_before(id, buffer, before_ts, limit).ok())
            .unwrap_or_default()
    }

    /// Deletes the stored history of one window.
    pub fn history_delete(&self, id: Uuid, buffer: &str) {
        if let Some(h) = &self.history {
            let _ = h.delete_buffer(id, buffer);
        }
    }

    pub fn clear_history(&self) {
        if let Some(h) = &self.history {
            let _ = h.clear();
        }
    }

    pub fn is_running(&self, id: Uuid) -> bool {
        self.running.contains_key(&id)
    }

    /// Starts the supervised connection for an account. Must be called inside a Tokio runtime.
    pub fn connect(&mut self, id: Uuid, secrets: Secrets) -> bool {
        if self.running.contains_key(&id) {
            return true;
        }
        let Some(account) = self.store.get(id).cloned() else {
            return false;
        };
        let mut config = match account.kind {
            AccountKind::Irc { config } => config,
            AccountKind::Magnup { config } => {
                let shared = Arc::new(crate::magnup::Shared {
                    handle: Mutex::new(None),
                    token: Mutex::new(secrets.token),
                    config: Mutex::new(config),
                });
                let (stop_tx, stop_rx) = watch::channel(false);
                let events = self.events.clone();
                let emit: crate::magnup::Emit = Arc::new(move |ev| {
                    let _ = events.send(CoreEvent { account: id, kind: CoreEventKind::Magnup(ev) });
                });
                let events = self.events.clone();
                let status: crate::magnup::StatusEmit = Arc::new(move |st| {
                    let _ = events.send(CoreEvent { account: id, kind: CoreEventKind::Status(st) });
                });
                tokio::spawn(crate::magnup::supervise(shared.clone(), emit, status, stop_rx));
                self.running.insert(id, Running { stop: stop_tx, handle: Arc::new(Mutex::new(None)), magnup: Some(shared) });
                return true;
            }
        };
        config.password = secrets.server_password;
        if let (Some(sasl), Some(pw)) = (config.sasl.as_mut(), secrets.sasl_password) {
            sasl.password = pw;
        }
        config.client_key = secrets.client_key;

        let (stop_tx, stop_rx) = watch::channel(false);
        let handle = Arc::new(Mutex::new(None));
        let ctx = SuperviseCtx {
            id,
            events: self.events.clone(),
            slot: handle.clone(),
            history: self.history.clone(),
            history_enabled: self.history_enabled.clone(),
            ignores: self.ignores.clone(),
            avatar: self.irc_avatar.clone(),
        };
        tokio::spawn(supervise(ctx, config, stop_rx));
        self.running.insert(id, Running { stop: stop_tx, handle, magnup: None });
        true
    }

    /// Quits and stops reconnecting.
    pub fn disconnect(&mut self, id: Uuid) {
        if let Some(r) = self.running.remove(&id) {
            if let Some(h) = r.handle.lock().expect("handle lock").as_ref() {
                h.quit(None);
            }
            let _ = r.stop.send(true);
        }
    }

    pub fn disconnect_all(&mut self) {
        let ids: Vec<Uuid> = self.running.keys().copied().collect();
        for id in ids {
            self.disconnect(id);
        }
    }

    /// Current state (channels, members) of a connected account.
    pub fn state(&self, id: Uuid) -> Option<NetworkState> {
        let r = self.running.get(&id)?;
        let guard = r.handle.lock().expect("handle lock");
        guard.as_ref().map(|h| h.state())
    }

    /// Handles a line typed in `buffer` of account `id`.
    pub fn input(&mut self, id: Uuid, buffer: &str, line: &str) {
        if self.is_magnup(id) {
            // Magnup windows turn input into protocol requests in the UI (see `parse_input`).
            return;
        }
        let Some(input) = parse_input(line, buffer) else { return };
        let handle = self
            .running
            .get(&id)
            .and_then(|r| r.handle.lock().expect("handle lock").clone());
        let events = self.events.clone();
        let notice = move |key: &str, args: serde_json::Value| {
            let _ = events.send(CoreEvent { account: id, kind: CoreEventKind::notice(buffer, key, args) });
        };

        if let Input::Error { key, args } = &input {
            notice(key, args.clone());
            return;
        }
        if let Input::Quit { .. } = input {
            self.disconnect(id);
            return;
        }
        // The ignore list works without a connection.
        match &input {
            Input::Ignore { mask: None } => {
                let list = self.ignore_list(id);
                if list.is_empty() {
                    notice("ignore_empty", serde_json::Value::Null);
                } else {
                    notice("ignore_list", crate::notice::args(&[("list", &list.join(", "))]));
                }
                return;
            }
            Input::Ignore { mask: Some(m) } => {
                match self.ignore(id, m) {
                    Ok(true) => notice("ignored", crate::notice::args(&[("mask", m)])),
                    Ok(false) => notice("already_ignored", crate::notice::args(&[("mask", m)])),
                    Err(e) => notice("save_failed", crate::notice::args(&[("error", &e.to_string())])),
                }
                return;
            }
            Input::Unignore { mask } => {
                match self.unignore(id, mask) {
                    Ok(true) => notice("unignored", crate::notice::args(&[("mask", mask)])),
                    Ok(false) => notice("not_ignored", crate::notice::args(&[("mask", mask)])),
                    Err(e) => notice("save_failed", crate::notice::args(&[("error", &e.to_string())])),
                }
                return;
            }
            _ => {}
        }
        let Some(h) = handle else {
            notice("not_connected", serde_json::Value::Null);
            return;
        };

        match input {
            Input::Say { target, text } => {
                h.privmsg(&target, &text);
            }
            Input::Action { target, text } => {
                h.action(&target, &text);
            }
            Input::Notice { target, text } => {
                h.notice(&target, &text);
            }
            Input::Join { channel, key } => {
                h.join(&channel, key.as_deref());
            }
            Input::Part { channel, reason } => {
                h.part(&channel, reason.as_deref());
            }
            Input::Query { nick, text } => {
                let _ = self.events.send(CoreEvent {
                    account: id,
                    kind: CoreEventKind::OpenBuffer { buffer: nick.clone() },
                });
                if let Some(t) = text {
                    h.privmsg(&nick, &t);
                }
            }
            Input::Nick { nick } => {
                h.send(Message::new("NICK", vec![nick]));
            }
            Input::Topic { channel, topic } => {
                let mut params = vec![channel];
                if let Some(t) = topic {
                    params.push(t);
                }
                h.send(Message::new("TOPIC", params));
            }
            Input::Away { reason } => {
                h.send(Message::new("AWAY", reason.into_iter().collect()));
            }
            Input::List { mask } => {
                h.send(Message::new("LIST", mask.into_iter().collect()));
            }
            Input::Whois { nick } => {
                // "WHOIS nick nick" asks the user's own server, which also reports idle time.
                h.send(Message::new("WHOIS", vec![nick.clone(), nick]));
            }
            Input::Rank {
                channel,
                add,
                mode,
                nicks,
            } => {
                for n in nicks {
                    let flag = format!("{}{}", if add { '+' } else { '-' }, mode);
                    h.send(Message::new("MODE", vec![channel.clone(), flag, n]));
                }
            }
            Input::Kick { channel, nick, reason } => {
                let mut p = vec![channel, nick];
                p.extend(reason);
                h.send(Message::new("KICK", p));
            }
            Input::Ban {
                channel,
                target,
                kick,
                reason,
            } => {
                let mask = ban_mask(&h.state(), &target);
                h.send(Message::new("MODE", vec![channel.clone(), "+b".into(), mask]));
                if kick && !target.contains(['!', '@', '*']) {
                    let mut p = vec![channel, target];
                    p.extend(reason);
                    h.send(Message::new("KICK", p));
                }
            }
            Input::Unban { channel, mask } => {
                h.send(Message::new("MODE", vec![channel, "-b".into(), mask]));
            }
            Input::Mode { target, args } => {
                let mut p = vec![target];
                p.extend(args);
                h.send(Message::new("MODE", p));
            }
            Input::BanList { channel } => {
                h.send(Message::new("MODE", vec![channel, "+b".into()]));
            }
            Input::Invite { nick, channel } => {
                h.send(Message::new("INVITE", vec![nick, channel]));
            }
            Input::Service { service, text } => {
                h.privmsg(&service, &text);
            }
            Input::Ignore { .. } | Input::Unignore { .. } => unreachable!(),
            Input::Raw { line } => match Message::parse(&line) {
                Ok(m) => {
                    h.send(m);
                }
                Err(e) => notice("bad_line", crate::notice::args(&[("error", &e.to_string())])),
            },
            Input::Quit { .. } | Input::Error { .. } => unreachable!(),
        }
    }
}

impl Drop for Manager {
    fn drop(&mut self) {
        self.disconnect_all();
    }
}

/// Ban mask for a nick: `*!*@host` when we know the host, else `nick!*@*`.
/// Something that already looks like a mask is used as is.
pub fn ban_mask(state: &NetworkState, target: &str) -> String {
    if target.contains(['!', '@', '*']) {
        return target.to_string();
    }
    match state.host_of(target).and_then(|uh| uh.split_once('@')) {
        Some((_, host)) => format!("*!*@{host}"),
        None => format!("{target}!*@*"),
    }
}

struct SuperviseCtx {
    id: Uuid,
    events: mpsc::UnboundedSender<CoreEvent>,
    slot: Arc<Mutex<Option<ClientHandle>>>,
    history: Option<Arc<History>>,
    history_enabled: Arc<AtomicBool>,
    ignores: IgnoreMap,
    avatar: Arc<RwLock<Option<String>>>,
}

impl SuperviseCtx {
    fn send(&self, kind: CoreEventKind) {
        let _ = self.events.send(CoreEvent { account: self.id, kind });
    }

    /// Filters ignored senders, records history, forwards the event.
    fn forward(&self, ev: Event) {
        // Messages, reactions, typing, nudges and animations from ignored people are dropped.
        let sender = match &ev {
            Event::Message {
                from, is_self: false, ..
            }
            | Event::Reaction {
                from, is_self: false, ..
            }
            | Event::Nudge {
                from, is_self: false, ..
            }
            | Event::Wink {
                from, is_self: false, ..
            } => Some(from),
            Event::Typing { nick, .. } => Some(nick),
            _ => None,
        };
        if let Some(from) = sender {
            let ignored = self
                .ignores
                .read()
                .expect("ignore lock")
                .get(&self.id)
                .is_some_and(|l| is_ignored(l, from));
            if ignored {
                return;
            }
        }
        if let Some(h) = &self.history {
            if self.history_enabled.load(Ordering::Relaxed) {
                let ts = match &ev {
                    Event::Message { received_ms, .. } => *received_ms as i64,
                    _ => now_ms(),
                };
                let _ = h.record(self.id, &ev, ts);
            }
        }
        self.send(CoreEventKind::Irc(ev));
    }
}

async fn supervise(ctx: SuperviseCtx, config: ServerConfig, mut stop: watch::Receiver<bool>) {
    let mut backoff = BACKOFF_START;

    loop {
        if *stop.borrow() {
            break;
        }
        ctx.send(CoreEventKind::Status(ConnStatus::Connecting));
        match magnup_irc::connect(config.clone()).await {
            Ok((handle, mut rx)) => {
                handle.set_avatar(ctx.avatar.read().expect("avatar lock").clone());
                *ctx.slot.lock().expect("handle lock") = Some(handle);
                loop {
                    tokio::select! {
                        ev = rx.recv() => {
                            let Some(ev) = ev else { break };
                            if matches!(ev, Event::Registered { .. }) {
                                backoff = BACKOFF_START;
                                ctx.send(CoreEventKind::Status(ConnStatus::Connected));
                            }
                            ctx.forward(ev);
                        }
                        _ = stop.changed() => {
                            // Disconnect was requested; drain the final events (QUIT, Disconnected).
                            while let Ok(Some(ev)) = tokio::time::timeout(Duration::from_secs(3), rx.recv()).await {
                                ctx.forward(ev);
                            }
                            break;
                        }
                    }
                }
                *ctx.slot.lock().expect("handle lock") = None;
            }
            Err(e) => {
                ctx.send(CoreEventKind::notice("", "connect_failed", crate::notice::args(&[("error", &e.to_string())])));
            }
        }

        if *stop.borrow() {
            break;
        }
        ctx.send(CoreEventKind::Status(ConnStatus::Reconnecting { in_secs: backoff }));
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(backoff)) => {}
            _ = stop.changed() => break,
        }
        backoff = (backoff * 2).min(BACKOFF_MAX);
    }
    ctx.send(CoreEventKind::Status(ConnStatus::Disconnected));
}
