//! C interface between the Flutter app and `magnup-core`.
//!
//! Four functions, no code generator (see docs/kararlar/0020-rust-flutter-koprusu.md):
//!
//! - `magnup_init(data_dir)`: start the core; returns 0 on success
//! - `magnup_call(json)`: run one command, returns a JSON reply
//! - `magnup_poll()`: returns all events since the last poll as a JSON array
//! - `magnup_free(ptr)`: free a string returned by the two functions above
//!
//! Every reply is `{"ok":true,...}` or `{"ok":false,"error":"..."}`.
//! The command logic lives in [`Core::call`] so it can be tested without FFI.

use std::collections::VecDeque;
use std::ffi::{c_char, CStr, CString};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use magnup_core::{AccountKind, CoreEvent, CoreEventKind, Manager, Secrets};
use magnup_irc::{format, Event, Message, ServerConfig};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
enum Command {
    Version,
    ListAccounts,
    AddIrcAccount {
        name: String,
        config: ServerConfig,
        #[serde(default = "yes")]
        autoconnect: bool,
    },
    UpdateIrcAccount {
        id: Uuid,
        name: String,
        config: ServerConfig,
        autoconnect: bool,
    },
    RemoveAccount {
        id: Uuid,
    },
    Connect {
        id: Uuid,
        #[serde(default)]
        server_password: Option<String>,
        #[serde(default)]
        sasl_password: Option<String>,
        #[serde(default)]
        token: Option<String>,
        /// PEM private key of the network's client certificate, from the keyring.
        #[serde(default)]
        client_key: Option<String>,
    },
    Disconnect {
        id: Uuid,
    },
    Input {
        id: Uuid,
        buffer: String,
        line: String,
    },
    State {
        id: Uuid,
    },
    Format {
        text: String,
    },
    Settings,
    SetHistory {
        enabled: bool,
    },
    HistoryBuffers {
        id: Uuid,
    },
    HistoryDelete {
        id: Uuid,
        buffer: String,
    },
    History {
        id: Uuid,
        buffer: String,
        #[serde(default = "default_limit")]
        limit: u32,
        /// Only lines older than this (ms): loading older history.
        #[serde(default)]
        before: Option<i64>,
    },
    Ignore {
        id: Uuid,
        mask: String,
    },
    /// Emoji reaction to message `msgid` in window `buffer`.
    React {
        id: Uuid,
        buffer: String,
        msgid: String,
        emoji: String,
    },
    /// A message replying to `msgid`.
    Reply {
        id: Uuid,
        buffer: String,
        msgid: String,
        text: String,
    },
    /// Typing notification: `active`, `paused` or `done`.
    Typing {
        id: Uuid,
        buffer: String,
        state: String,
    },
    /// The key that encrypts the local history (base64 of 32 bytes), from the keyring.
    HistoryKey { key: String },
    /// The app's language for Magnup servers (`hello.locale`, docs/COK-DIL.md); null: none.
    SetLocale {
        #[serde(default)]
        locale: Option<String>,
    },
    /// Our profile picture id for IRC networks (karar 0043); null stops sharing.
    IrcAvatar {
        #[serde(default)]
        avatar: Option<String>,
    },
    Nudge {
        id: Uuid,
        target: String,
    },
    Wink {
        id: Uuid,
        target: String,
        name: String,
    },
    Unignore {
        id: Uuid,
        mask: String,
    },
    AddMagnupAccount {
        name: String,
        config: magnup_core::MagnupConfig,
        #[serde(default = "yes")]
        autoconnect: bool,
    },
    UpdateMagnupAccount {
        id: Uuid,
        name: String,
        config: magnup_core::MagnupConfig,
        autoconnect: bool,
    },
    /// A `magnup/1` request; the answer arrives as an event `{source: Magnup, type: Reply, req}`.
    MagnupRequest {
        id: Uuid,
        req: u64,
        m: String,
        #[serde(default)]
        p: Value,
    },
    /// Upload a file (`kind: "file"`) or avatar (`kind: "avatar"`) to a Magnup server.
    MagnupUpload {
        id: Uuid,
        req: u64,
        path: String,
        kind: String,
    },
    /// What a typed line means (`/join #x` → `{type: Join, channel: "#x"}`).
    ParseInput {
        line: String,
        buffer: String,
    },
    /// A new self-signed client certificate for CertFP (`name` becomes its common name).
    /// Reply: `cert`, `key` (PEM; the app puts the key in the keyring), `sha256`, `sha512`.
    GenerateClientCert {
        #[serde(default)]
        name: String,
    },
    /// Checks an imported certificate: `cert` may hold the certificate and the key together
    /// (one `.pem` file), or the key comes in `key`. Reply as for `generate_client_cert`.
    ImportClientCert {
        cert: String,
        #[serde(default)]
        key: Option<String>,
    },
    /// Fingerprints of a certificate (PEM): `sha256`, `sha512`.
    ClientCertFingerprints { cert: String },
    /// Disconnect everything and delete the account list. Passwords live in the OS
    /// keyring and are removed by the app.
    Wipe,
    /// Yakındakiler (karar 0051 §A): `op` and its parameters, see `magnup_core::nearby`.
    /// Events come back with `source: "Nearby"`.
    Nearby {
        op: String,
        #[serde(default)]
        p: Value,
    },
}

fn yes() -> bool {
    true
}

fn default_limit() -> u32 {
    500
}

/// The core with its own Tokio runtime and an event queue the UI drains with `poll`.
pub struct Core {
    rt: tokio::runtime::Runtime,
    data_dir: Option<PathBuf>,
    manager: Mutex<Manager>,
    queue: Arc<Mutex<VecDeque<Value>>>,
    /// Started on first use.
    nearby: OnceLock<Result<magnup_core::nearby::Nearby, String>>,
}

impl Core {
    pub fn new(data_dir: Option<PathBuf>) -> Result<Core, String> {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .thread_name("magnup-core")
            .build()
            .map_err(|e| e.to_string())?;
        let queue = Arc::new(Mutex::new(VecDeque::new()));
        let manager = Self::start_manager(&rt, data_dir.as_deref(), queue.clone())?;
        Ok(Core {
            rt,
            data_dir,
            manager: Mutex::new(manager),
            queue,
            nearby: OnceLock::new(),
        })
    }

    fn start_manager(
        rt: &tokio::runtime::Runtime,
        dir: Option<&std::path::Path>,
        queue: Arc<Mutex<VecDeque<Value>>>,
    ) -> Result<Manager, String> {
        let (manager, mut rx) = Manager::new(dir).map_err(|e| e.to_string())?;
        rt.spawn(async move {
            while let Some(ev) = rx.recv().await {
                queue.lock().expect("queue lock").push_back(event_json(&ev));
            }
        });
        Ok(manager)
    }

    fn nearby(&self) -> Result<&magnup_core::nearby::Nearby, String> {
        self.nearby
            .get_or_init(|| {
                let queue = self.queue.clone();
                let path = self.data_dir.as_ref().map(|d| d.join("nearby.db"));
                magnup_core::nearby::Nearby::new(path.as_deref(), move |v| queue.lock().expect("queue lock").push_back(v))
            })
            .as_ref()
            .map_err(Clone::clone)
    }

    /// Drains queued events.
    pub fn poll(&self) -> Value {
        let mut q = self.queue.lock().expect("queue lock");
        Value::Array(q.drain(..).collect())
    }

    /// Runs one JSON command and returns the JSON reply.
    pub fn call(&self, request: &str) -> Value {
        let cmd: Command = match serde_json::from_str(request) {
            Ok(c) => c,
            Err(e) => return err(format!("geçersiz komut: {e}")),
        };
        let _guard = self.rt.enter(); // Manager spawns tasks; they need the runtime
        if let Command::Nearby { op, p } = &cmd {
            return match self.nearby() {
                Ok(n) => match n.call(op, p) {
                    Ok(mut v) => {
                        if let Some(o) = v.as_object_mut() {
                            o.insert("ok".into(), json!(true));
                        }
                        v
                    }
                    Err(e) => err(e),
                },
                Err(e) => err(e),
            };
        }
        let mut m = self.manager.lock().expect("manager lock");
        match cmd {
            Command::Version => json!({ "ok": true, "version": env!("CARGO_PKG_VERSION") }),
            Command::ListAccounts => json!({ "ok": true, "accounts": m.accounts() }),
            Command::AddIrcAccount {
                name,
                config,
                autoconnect,
            } => match m.add_irc_account(&name, config) {
                Ok(id) => {
                    if !autoconnect {
                        if let Some(mut acc) = m.accounts().iter().find(|a| a.id == id).cloned() {
                            acc.autoconnect = false;
                            let _ = m.update_account(acc);
                        }
                    }
                    json!({ "ok": true, "id": id })
                }
                Err(e) => err(e.to_string()),
            },
            Command::UpdateIrcAccount {
                id,
                name,
                config,
                autoconnect,
            } => {
                let Some(mut acc) = m.accounts().iter().find(|a| a.id == id).cloned() else {
                    return err("hesap bulunamadı".into());
                };
                acc.name = name;
                acc.kind = AccountKind::Irc { config };
                acc.autoconnect = autoconnect;
                match m.update_account(acc) {
                    Ok(_) => json!({ "ok": true }),
                    Err(e) => err(e.to_string()),
                }
            }
            Command::RemoveAccount { id } => match m.remove_account(id) {
                Ok(removed) => json!({ "ok": true, "removed": removed }),
                Err(e) => err(e.to_string()),
            },
            Command::AddMagnupAccount { name, config, autoconnect } => match m.add_magnup_account(&name, config, autoconnect) {
                Ok(id) => json!({ "ok": true, "id": id }),
                Err(e) => err(e.to_string()),
            },
            Command::UpdateMagnupAccount { id, name, config, autoconnect } => {
                let Some(mut acc) = m.accounts().iter().find(|a| a.id == id).cloned() else {
                    return err("hesap bulunamadı".into());
                };
                acc.name = name;
                acc.kind = AccountKind::Magnup { config };
                acc.autoconnect = autoconnect;
                match m.update_account(acc) {
                    Ok(_) => json!({ "ok": true }),
                    Err(e) => err(e.to_string()),
                }
            }
            Command::MagnupRequest { id, req, m: method, p } => {
                m.magnup_request(id, req, &method, p);
                json!({ "ok": true })
            }
            Command::MagnupUpload { id, req, path, kind } => {
                m.magnup_upload(id, req, &path, &kind);
                json!({ "ok": true })
            }
            Command::GenerateClientCert { name } => cert_reply(magnup_irc::certfp::generate(&name)),
            Command::ImportClientCert { cert, key } => cert_reply(magnup_irc::certfp::import(&cert, key.as_deref())),
            Command::ClientCertFingerprints { cert } => match magnup_irc::certfp::fingerprints(&cert) {
                Ok(fp) => json!({ "ok": true, "sha256": fp.sha256, "sha512": fp.sha512 }),
                Err(e) => err(e.to_string()),
            },
            Command::ParseInput { line, buffer } => {
                json!({ "ok": true, "input": magnup_core::parse_input(&line, &buffer) })
            }
            Command::Connect {
                id,
                server_password,
                sasl_password,
                token,
                client_key,
            } => {
                if m.connect(
                    id,
                    Secrets {
                        server_password,
                        sasl_password,
                        token,
                        client_key,
                    },
                ) {
                    json!({ "ok": true })
                } else {
                    err("hesap bulunamadı".into())
                }
            }
            Command::Disconnect { id } => {
                m.disconnect(id);
                json!({ "ok": true })
            }
            Command::Input { id, buffer, line } => {
                m.input(id, &buffer, &line);
                json!({ "ok": true })
            }
            Command::State { id } => match m.state(id) {
                Some(st) => {
                    let channels: Vec<Value> = st
                        .channels
                        .values()
                        .map(|c| {
                            json!({
                                "name": c.name,
                                "topic": c.topic,
                                "members": st.member_list(&c.name),
                                "modes": st.channel_modes(&c.name),
                                "my_prefixes": st.my_prefixes(&c.name),
                            })
                        })
                        .collect();
                    json!({ "ok": true, "state": { "me": st.me, "network": st.network, "channels": channels } })
                }
                None => json!({ "ok": true, "state": null }),
            },
            Command::Format { text } => json!({ "ok": true, "spans": format::parse(&text) }),
            Command::Settings => json!({ "ok": true, "history_enabled": m.history_enabled(), "history_encrypted": m.history_encrypted() }),
            Command::HistoryKey { key } => {
                use base64::Engine;
                match base64::engine::general_purpose::STANDARD.decode(key.trim()) {
                    Ok(k) if k.len() == 32 => json!({ "ok": true, "outcome": m.set_history_key(&k) }),
                    _ => json!({ "ok": false, "error": "key: 32 bytes, base64" }),
                }
            }
            Command::SetHistory { enabled } => {
                m.set_history_enabled(enabled);
                json!({ "ok": true })
            }
            Command::HistoryBuffers { id } => json!({ "ok": true, "buffers": m.history_buffers(id) }),
            Command::HistoryDelete { id, buffer } => {
                m.history_delete(id, &buffer);
                json!({ "ok": true })
            }
            Command::History { id, buffer, limit, before } => {
                let lines: Vec<Value> = m
                    .history_load_before(id, &buffer, before.unwrap_or(i64::MAX), limit)
                    .into_iter()
                    .map(|l| {
                        let mut ev = l.event;
                        // Stored messages get their mIRC formatting spans, like live ones.
                        if ev.get("type").and_then(Value::as_str) == Some("Message") {
                            let text = ev.get("text").and_then(Value::as_str).unwrap_or("").to_string();
                            if let Some(obj) = ev.as_object_mut() {
                                obj.insert(
                                    "spans".into(),
                                    serde_json::to_value(format::parse(&text)).unwrap_or(Value::Null),
                                );
                            }
                        }
                        json!({ "buffer": l.buffer, "ts": l.ts, "event": ev })
                    })
                    .collect();
                json!({ "ok": true, "lines": lines })
            }
            Command::React {
                id,
                buffer,
                msgid,
                emoji,
            } => {
                let mut msg = Message::new("TAGMSG", vec![buffer]);
                msg.tags = vec![
                    ("+draft/react".into(), Some(emoji)),
                    ("+draft/reply".into(), Some(msgid)),
                ];
                json!({ "ok": m.send_message(id, msg) })
            }
            Command::Reply {
                id,
                buffer,
                msgid,
                text,
            } => {
                let mut msg = Message::new("PRIVMSG", vec![buffer, text]);
                msg.tags = vec![("+draft/reply".into(), Some(msgid))];
                json!({ "ok": m.send_message(id, msg) })
            }
            Command::SetLocale { locale } => {
                magnup_core::magnup::set_locale(locale);
                json!({ "ok": true })
            }
            Command::IrcAvatar { avatar } => {
                m.set_irc_avatar(avatar);
                json!({ "ok": true })
            }
            Command::Typing { id, buffer, state } => {
                let mut msg = Message::new("TAGMSG", vec![buffer]);
                msg.tags = vec![("+typing".into(), Some(state))];
                json!({ "ok": m.send_message(id, msg) })
            }
            Command::Nudge { id, target } => {
                json!({ "ok": m.send_message(id, Message::new("PRIVMSG", vec![target, "\x01NUDGE\x01".into()])) })
            }
            Command::Wink { id, target, name } => {
                let text = format!("\x01MAGNUPWINK {name}\x01");
                json!({ "ok": m.send_message(id, Message::new("PRIVMSG", vec![target, text])) })
            }
            Command::Ignore { id, mask } => match m.ignore(id, &mask) {
                Ok(added) => json!({ "ok": true, "added": added }),
                Err(e) => err(e.to_string()),
            },
            Command::Unignore { id, mask } => match m.unignore(id, &mask) {
                Ok(removed) => json!({ "ok": true, "removed": removed }),
                Err(e) => err(e.to_string()),
            },
            Command::Nearby { .. } => unreachable!("handled above"),
            Command::Wipe => {
                if let Ok(n) = self.nearby() {
                    let _ = n.call("stop", &Value::Null);
                    let _ = n.call("clear", &json!({"all": true}));
                }
                m.disconnect_all();
                m.clear_history();
                if let Some(dir) = &self.data_dir {
                    let _ = std::fs::remove_file(dir.join("accounts.json"));
                    let _ = std::fs::remove_file(dir.join("settings.json"));
                }
                match Self::start_manager(&self.rt, self.data_dir.as_deref(), self.queue.clone()) {
                    Ok(fresh) => {
                        *m = fresh;
                        self.queue.lock().expect("queue lock").clear();
                        json!({ "ok": true })
                    }
                    Err(e) => err(e),
                }
            }
        }
    }
}

fn err(message: String) -> Value {
    json!({ "ok": false, "error": message })
}

/// A client certificate for the app: PEM halves and fingerprints. The key goes only to
/// the app, which stores it in the keyring.
fn cert_reply(result: Result<magnup_irc::ClientCert, magnup_irc::CertError>) -> Value {
    let cert = match result {
        Ok(c) => c,
        Err(e) => return err(e.to_string()),
    };
    match magnup_irc::certfp::fingerprints(&cert.cert_pem) {
        Ok(fp) => json!({ "ok": true, "cert": cert.cert_pem, "key": cert.key_pem, "sha256": fp.sha256, "sha512": fp.sha512 }),
        Err(e) => err(e.to_string()),
    }
}

/// Adds `spans` (mIRC formatting) to a Magnup message object.
fn add_spans(msg: &mut Value) {
    if let Some(obj) = msg.as_object_mut() {
        let text = obj.get("text").and_then(Value::as_str).unwrap_or("").to_string();
        obj.insert("spans".into(), serde_json::to_value(format::parse(&text)).unwrap_or(Value::Null));
    }
}

/// Serializes an event. Chat messages also carry their mIRC formatting as `spans`.
pub fn event_json(ev: &CoreEvent) -> Value {
    let mut v = serde_json::to_value(ev).unwrap_or(Value::Null);
    if let CoreEventKind::Magnup(_) = &ev.kind {
        if let Some(kind) = v.get_mut("kind") {
            // message.new {message}, msg.send reply {message}, msg.history reply {messages}
            for key in ["/d/message", "/r/message"] {
                if let Some(msg) = kind.pointer_mut(key) {
                    add_spans(msg);
                }
            }
            if let Some(Value::Array(list)) = kind.pointer_mut("/r/messages") {
                list.iter_mut().for_each(add_spans);
            }
            // message.edited {text}
            if kind.get("ev").and_then(Value::as_str) == Some("message.edited") {
                if let Some(d) = kind.get_mut("d") {
                    add_spans(d);
                }
            }
        }
        return v;
    }
    if let CoreEventKind::Irc(Event::Message { text, .. }) = &ev.kind {
        if let Some(kind) = v.get_mut("kind").and_then(Value::as_object_mut) {
            kind.insert(
                "spans".into(),
                serde_json::to_value(format::parse(text)).unwrap_or(Value::Null),
            );
        }
    }
    v
}

// ---- C interface ----

static CORE: OnceLock<Core> = OnceLock::new();

fn to_c(v: Value) -> *mut c_char {
    // JSON never contains interior NUL bytes (they are escaped), so this cannot fail.
    CString::new(v.to_string())
        .map(CString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

unsafe fn from_c(p: *const c_char) -> Option<String> {
    if p.is_null() {
        return None;
    }
    CStr::from_ptr(p).to_str().ok().map(str::to_string)
}

/// Starts the core. `data_dir` is where the account list is stored (UTF-8 path).
/// Returns 0 on success, 1 if already started, -1 on error.
///
/// # Safety
/// `data_dir` must be null or a valid NUL-terminated string.
#[no_mangle]
pub unsafe extern "C" fn magnup_init(data_dir: *const c_char) -> i32 {
    if CORE.get().is_some() {
        return 1;
    }
    let dir = from_c(data_dir).map(PathBuf::from);
    let result = std::panic::catch_unwind(|| Core::new(dir));
    match result {
        Ok(Ok(core)) => {
            let _ = CORE.set(core);
            0
        }
        _ => -1,
    }
}

/// Runs a JSON command. The returned string must be freed with `magnup_free`.
///
/// # Safety
/// `request` must be a valid NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn magnup_call(request: *const c_char) -> *mut c_char {
    let Some(core) = CORE.get() else {
        return to_c(err("çekirdek başlatılmadı".into()));
    };
    let Some(req) = from_c(request) else {
        return to_c(err("boş komut".into()));
    };
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| core.call(&req))) {
        Ok(v) => to_c(v),
        Err(_) => to_c(err("çekirdekte beklenmeyen hata".into())),
    }
}

/// Returns queued events as a JSON array. Free with `magnup_free`.
#[no_mangle]
pub extern "C" fn magnup_poll() -> *mut c_char {
    match CORE.get() {
        Some(core) => to_c(core.poll()),
        None => to_c(Value::Array(Vec::new())),
    }
}

/// Frees a string returned by `magnup_call` or `magnup_poll`.
///
/// # Safety
/// `p` must come from one of those functions and be freed only once.
#[no_mangle]
pub unsafe extern "C" fn magnup_free(p: *mut c_char) {
    if !p.is_null() {
        drop(CString::from_raw(p));
    }
}
