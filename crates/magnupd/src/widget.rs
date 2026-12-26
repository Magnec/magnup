//! The site widget (5.0, karar 0062, docs/OMNICHANNEL.md §6.1 and "K3c — güvenlik
//! tasarımı"): visitors of a business's website write to its support workspace without an
//! account.
//!
//! * `GET /support/widget.js`: the widget (plain JavaScript in a Shadow DOM).
//! * `GET /support/widget/ws?key=…`: the visitor's WebSocket. The browser's `Origin` must be
//!   one of the inbox's allowed origins. Frames are JSON:
//!   - visitor → `{"t": "hello", "visitor"?: token, "name"?, "email"?}` (first, within 10 s)
//!   - server → `{"t": "welcome", "visitor"?: token, "config": {…}, "messages": [VisitorMsg]}`
//!   - visitor → `{"t": "msg", "id": <their id>, "text"}` → `{"t": "ack", "id", "message"}`
//!   - server → `{"t": "msg", "message": VisitorMsg}` (an agent's reply, or their own from
//!     another tab) · `{"t": "error", "code", "text"}`
//!
//!   - calls (K3e, where the inbox has them on): visitor → `call.ask {video}`, `call.unask`,
//!     `call.accept|decline|end {id}`, `rtc.join|offer|answer|media {id, …}`, `call.back {id}`;
//!     server → `call {id, state, name?, video?, reason?}`, `call.agent`, `rtc.join|answer|offer`
//!     (`voice_guest.rs`)
//!
//!   VisitorMsg: `{id, from: "me" | "agent", name, text, ts}`. Notes, system lines, labels,
//!   assignment and agents' usernames never reach a visitor.
//!
//! A visitor token is 32 random bytes; the server keeps only its SHA-256 (as the contact's id
//! on that inbox, `v:<hex>`), and a visitor sees only that contact's conversation.

use crate::util::{self, now_ms};
use crate::App;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use base64::Engine;
use rand::RngCore;
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

pub const SCRIPT: &str = include_str!("../web/support-widget.js");
pub const MAX_TEXT: usize = 2000;
pub const MAX_ORIGINS: usize = 20;
/// Visitor connections at once on the whole server, and from one address.
pub const MAX_CONNECTIONS: usize = 5000;
pub const MAX_PER_ADDRESS: usize = 10;
/// New conversations one inbox takes per minute (a flood of fake visitors stops there).
pub const NEW_PER_INBOX_PER_MIN: usize = 30;
/// A visitor's messages: a burst, then one every few seconds.
const BURST: f64 = 5.0;
const REFILL_PER_SEC: f64 = 1.0 / 3.0;

/// Open visitor connections, by contact.
#[derive(Default)]
pub struct Hub {
    conns: Mutex<HashMap<i64, Vec<Tab>>>,
    total: AtomicUsize,
    /// Visitors waiting to be called: contact → (the tab that asked, when).
    asks: Mutex<HashMap<i64, (u64, Instant)>>,
}

/// One open tab of a visitor.
struct Tab {
    /// With [`crate::voice::guest::GUEST`] set.
    conn: u64,
    tx: mpsc::UnboundedSender<String>,
    /// Its browser can take part in a call.
    calls: bool,
}

static NEXT_TAB: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// How long a visitor waits after asking to be called.
pub const ASK_WAIT: Duration = Duration::from_secs(60);

impl Hub {
    fn add(&self, contact: i64, conn: u64, tx: mpsc::UnboundedSender<String>, calls: bool) {
        self.conns.lock().unwrap().entry(contact).or_default().push(Tab { conn, tx, calls });
    }

    /// To the tabs that can take part in a call.
    pub fn to_contact(&self, contact: i64, frame: &str) {
        self.to_others(contact, 0, frame);
    }

    pub fn to_others(&self, contact: i64, but: u64, frame: &str) {
        for t in self.conns.lock().unwrap().get(&contact).into_iter().flatten().filter(|t| t.calls && t.conn != but) {
            let _ = t.tx.send(frame.to_string());
        }
    }

    pub fn to_conn(&self, conn: u64, frame: &str) {
        if let Some(t) = self.conns.lock().unwrap().values().flatten().find(|t| t.conn == conn) {
            let _ = t.tx.send(frame.to_string());
        }
    }

    pub fn conn_open(&self, conn: u64) -> bool {
        self.conns.lock().unwrap().values().flatten().any(|t| t.conn == conn && !t.tx.is_closed())
    }

    /// Has a tab open that can take part in a call.
    pub fn can_call(&self, contact: i64) -> bool {
        self.conns.lock().unwrap().get(&contact).is_some_and(|l| l.iter().any(|t| t.calls && !t.tx.is_closed()))
    }

    /// The tab that waits to be called, once.
    pub fn take_ask(&self, contact: i64) -> Option<u64> {
        let (conn, at) = self.asks.lock().unwrap().remove(&contact)?;
        (at.elapsed() < ASK_WAIT && self.conn_open(conn)).then_some(conn)
    }

    /// The visitor no longer waits (only the tab that asked says so).
    fn unask(&self, contact: i64, conn: u64) -> bool {
        let mut g = self.asks.lock().unwrap();
        let mine = g.get(&contact).is_some_and(|(c, _)| *c == conn);
        if mine {
            g.remove(&contact);
        }
        mine
    }

    fn send(&self, contact: i64, frame: &str) {
        let mut g = self.conns.lock().unwrap();
        if let Some(list) = g.get_mut(&contact) {
            list.retain(|t| t.tx.send(frame.to_string()).is_ok());
            if list.is_empty() {
                g.remove(&contact);
            }
        }
    }

    pub fn online(&self, contact: i64) -> bool {
        self.conns.lock().unwrap().get(&contact).is_some_and(|l| l.iter().any(|t| !t.tx.is_closed()))
    }
}

static PER_ADDRESS: Mutex<Option<HashMap<String, usize>>> = Mutex::new(None);
static NEW_CONVS: Mutex<Option<HashMap<i64, Vec<Instant>>>> = Mutex::new(None);

/// One connection counted against its address and the server's total until it closes.
struct Slot<'a>(&'a Hub, Option<String>);

impl<'a> Slot<'a> {
    fn take(hub: &'a Hub, ip: Option<&str>) -> Option<Slot<'a>> {
        if hub.total.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            hub.total.fetch_sub(1, Ordering::SeqCst);
            return None;
        }
        let key = ip.map(util::addr_key);
        if let Some(k) = &key {
            let mut g = PER_ADDRESS.lock().unwrap();
            let n = g.get_or_insert_with(HashMap::new).entry(k.clone()).or_insert(0);
            if *n >= MAX_PER_ADDRESS {
                drop(g);
                hub.total.fetch_sub(1, Ordering::SeqCst);
                return None;
            }
            *n += 1;
        }
        Some(Slot(hub, key))
    }
}

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        self.0.total.fetch_sub(1, Ordering::SeqCst);
        if let Some(k) = self.1.take() {
            let mut g = PER_ADDRESS.lock().unwrap();
            if let Some(m) = g.as_mut() {
                if let Some(n) = m.get_mut(&k) {
                    *n -= 1;
                    if *n == 0 {
                        m.remove(&k);
                    }
                }
            }
        }
    }
}

fn new_conv_allowed(inbox: i64) -> bool {
    let mut g = NEW_CONVS.lock().unwrap();
    let m = g.get_or_insert_with(HashMap::new);
    let list = m.entry(inbox).or_default();
    let now = Instant::now();
    list.retain(|t| now.duration_since(*t) < Duration::from_secs(60));
    if list.len() >= NEW_PER_INBOX_PER_MIN {
        return false;
    }
    list.push(now);
    true
}

/// `https://host[:port]` (or `http://localhost[:port]` for trying it out): lowercased,
/// without a path. None when it is not one.
pub fn origin(s: &str) -> Option<String> {
    let s = s.trim().trim_end_matches('/').to_ascii_lowercase();
    let (scheme, rest) = s.split_once("://")?;
    let host = rest.split(':').next()?;
    let port_ok = rest.split_once(':').is_none_or(|(_, p)| !p.is_empty() && p.len() <= 5 && p.chars().all(|c| c.is_ascii_digit()));
    let host_ok = !host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') && !host.starts_with('.') && !host.starts_with('-');
    let scheme_ok = scheme == "https" || (scheme == "http" && (host == "localhost" || host == "127.0.0.1"));
    (scheme_ok && host_ok && port_ok && !rest.contains('/')).then_some(s)
}

/// A new widget key: 24 characters of base64url.
pub fn new_key() -> String {
    let mut b = [0u8; 18];
    rand::rng().fill_bytes(&mut b);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

fn new_visitor() -> String {
    let mut b = [0u8; 32];
    rand::rng().fill_bytes(&mut b);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

fn visitor_ok(t: &str) -> bool {
    t.len() == 43 && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// The contact's id on the inbox for a visitor token: never the token itself.
fn sender_of(token: &str) -> String {
    format!("v:{}", util::sha256_hex(token))
}

pub async fn script() -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/javascript; charset=utf-8"),
            (header::CACHE_CONTROL, "public, max-age=300"),
            (header::HeaderName::from_static("x-content-type-options"), "nosniff"),
        ],
        SCRIPT,
    )
        .into_response()
}

struct Inbox {
    id: i64,
    name: String,
    config: Value,
}

fn inbox_by_key(app: &App, key: &str) -> Option<Inbox> {
    if key.len() != 24 || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return None;
    }
    let c = app.db.lock().unwrap();
    c.query_row(
        "SELECT id, name, settings FROM sp_inboxes WHERE kind = 'widget' AND enabled = 1 AND json_extract(settings, '$.key') = ?1",
        [key],
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)),
    )
    .optional()
    .ok()
    .flatten()
    .map(|(id, name, cfg)| Inbox { id, name, config: serde_json::from_str(&cfg).unwrap_or_default() })
}

pub async fn handler(
    ws: WebSocketUpgrade,
    State(app): State<Arc<App>>,
    Query(q): Query<HashMap<String, String>>,
    headers: HeaderMap,
    ext: axum::http::Extensions,
) -> Response {
    if !app.cfg.support.enabled {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(inbox) = q.get("key").and_then(|k| inbox_by_key(&app, k)) else { return StatusCode::NOT_FOUND.into_response() };
    // Only from the business's own site(s).
    let from = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()).and_then(origin);
    let allowed = inbox.config["origins"].as_array().is_some_and(|l| l.iter().any(|o| o.as_str().is_some() && o.as_str() == from.as_deref()));
    if !allowed {
        return StatusCode::FORBIDDEN.into_response();
    }
    let ip = util::client_ip(&headers, &ext);
    // An SDP (a call) is larger than any message; the rest is held to 8 KB below.
    ws.max_message_size(64 * 1024).max_frame_size(64 * 1024).on_upgrade(move |socket| async move {
        let Some(_slot) = Slot::take(&app.widget, ip.as_deref()) else {
            let mut socket = socket;
            let _ = socket.send(Message::Text(json!({"t": "error", "code": "busy", "text": "busy"}).to_string().into())).await;
            return;
        };
        run(app.clone(), socket, inbox).await;
    })
}

/// What a visitor sees of a message.
fn visitor_view(row: (i64, String, Option<String>, String, i64), inbox_name: &str, me_kind: &str, survey: Value) -> Value {
    let (id, kind, author, text, ts) = row;
    let from = if kind == me_kind { "me" } else { "agent" };
    let name = if from == "me" { String::new() } else { author.filter(|a| !a.is_empty()).unwrap_or_else(|| inbox_name.to_string()) };
    let mut v = json!({"id": id, "from": from, "name": name, "text": text, "ts": ts});
    // A satisfaction survey: the widget shows 1–5 under it ({rating: null} until answered).
    if !survey.is_null() {
        v["survey"] = survey;
    }
    v
}

/// The visitor's latest conversation in this inbox: messages to and from them only.
fn history(app: &App, inbox: &Inbox, contact: i64) -> Vec<Value> {
    let c = app.db.lock().unwrap();
    let Ok(mut st) = c.prepare_cached(
        "SELECT m.id, m.kind, (SELECT CASE WHEN display_name <> '' THEN display_name ELSE NULL END FROM users WHERE id = m.author_id), m.body, m.created
         FROM sp_messages m WHERE m.conversation_id = (SELECT id FROM sp_conversations WHERE contact_id = ?1 AND inbox_id = ?2 ORDER BY id DESC LIMIT 1)
         AND m.kind IN ('in', 'out') ORDER BY m.id DESC LIMIT 50",
    ) else {
        return vec![];
    };
    let mut rows: Vec<Value> = st
        .query_map(params![contact, inbox.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
        .map(|it| it.filter_map(Result::ok).map(|row: (i64, String, Option<String>, String, i64)| { let s = crate::api::support::csat::widget_state(&c, row.0); visitor_view(row, &inbox.name, "in", s) }).collect())
        .unwrap_or_default();
    rows.reverse();
    rows
}

fn contact_for(app: &App, inbox: i64, sender: &str) -> Option<i64> {
    let c = app.db.lock().unwrap();
    c.query_row("SELECT contact_id FROM sp_contact_ids WHERE inbox_id = ?1 AND external_id = ?2", params![inbox, sender], |r| r.get(0)).optional().ok().flatten()
}

fn public_config(app: &App, inbox: &Inbox) -> Value {
    let c = &inbox.config;
    json!({
        "title": inbox.name,
        "color": c["color"].as_str().unwrap_or("#5B5BD6"),
        "greeting": c["greeting"].as_str().unwrap_or(""),
        "position": c["position"].as_str().unwrap_or("right"),
        "branding": c["branding"].as_bool().unwrap_or(true),
        "calls": calls_on(app, inbox),
    })
}

fn calls_on(app: &App, inbox: &Inbox) -> bool {
    inbox.config["calls"] == true && app.voice.running()
}

fn err(code: &str) -> String {
    json!({"t": "error", "code": code}).to_string()
}

async fn run(app: Arc<App>, socket: WebSocket, inbox: Inbox) {
    use futures_util::{SinkExt, StreamExt};
    let (mut sink, mut stream) = socket.split();
    // hello, within 10 s
    let hello = match tokio::time::timeout(Duration::from_secs(10), stream.next()).await {
        Ok(Some(Ok(Message::Text(t)))) => serde_json::from_str::<Value>(t.as_str()).unwrap_or_default(),
        _ => return,
    };
    if hello["t"] != "hello" {
        return;
    }
    let clean = |v: &Value, max: usize| -> String { v.as_str().unwrap_or("").chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(max).collect() };
    let name = clean(&hello["name"], 80);
    let email = clean(&hello["email"], 254);
    let given = hello["visitor"].as_str().filter(|t| visitor_ok(t)).map(str::to_string);
    let mut contact = given.as_deref().and_then(|t| contact_for(&app, inbox.id, &sender_of(t)));
    // A well-formed token is kept even when no contact has it yet (the visitor never wrote,
    // or their contact was deleted): it is 256 random bits, nothing to guess.
    let (token, issued) = match &given {
        Some(t) => (t.clone(), false),
        None => (new_visitor(), true),
    };
    let sender = sender_of(&token);
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    let conn = crate::voice::guest::GUEST | NEXT_TAB.fetch_add(1, Ordering::Relaxed);
    let calls = hello["calls"] == true && calls_on(&app, &inbox);
    if let Some(k) = contact {
        app.widget.add(k, conn, tx.clone(), calls);
    }
    let welcome = json!({
        "t": "welcome",
        "visitor": if issued { Some(token.clone()) } else { None },
        "config": public_config(&app, &inbox),
        "messages": contact.map(|k| history(&app, &inbox, k)).unwrap_or_default(),
    });
    if sink.send(Message::Text(welcome.to_string().into())).await.is_err() {
        return;
    }
    if let Some(f) = contact.filter(|_| calls).and_then(|k| crate::voice::guest::ringing(&app, k)) {
        let _ = tx.send(f);
    }
    // Leaves whichever way this ends.
    struct Gone(Arc<App>, u64, Arc<Mutex<Option<i64>>>);
    impl Drop for Gone {
        fn drop(&mut self) {
            let Some(k) = *self.2.lock().unwrap() else { return };
            if self.0.widget.unask(k, self.1) {
                ask_over(&self.0, k);
            }
            if let Some(l) = self.0.widget.conns.lock().unwrap().get_mut(&k) {
                l.retain(|t| t.conn != self.1);
            }
            crate::voice::guest::closed(&self.0, k, self.1);
        }
    }
    let who = Arc::new(Mutex::new(contact));
    let _gone = Gone(app.clone(), conn, who.clone());
    // Call frames: a burst, then a few a second.
    let mut call_tokens = 20.0f64;
    let mut call_last = Instant::now();
    let mut tokens = BURST;
    let mut last = Instant::now();
    loop {
        tokio::select! {
            out = rx.recv() => {
                let Some(frame) = out else { break };
                if sink.send(Message::Text(frame.into())).await.is_err() { break; }
            }
            incoming = stream.next() => {
                let Some(Ok(msg)) = incoming else { break };
                let Message::Text(t) = msg else { continue };
                let f: Value = serde_json::from_str(t.as_str()).unwrap_or_default();
                let kind = f["t"].as_str().unwrap_or("");
                if kind.starts_with("call.") || kind.starts_with("rtc.") {
                    let now = Instant::now();
                    call_tokens = (call_tokens + now.duration_since(call_last).as_secs_f64() * 4.0).min(20.0);
                    call_last = now;
                    let Some(k) = contact.filter(|_| calls && call_tokens >= 1.0) else { continue };
                    call_tokens -= 1.0;
                    let reply = match kind {
                        "call.ask" => ask(&app, inbox.id, k, conn, f["video"] == true),
                        "call.unask" => {
                            if app.widget.unask(k, conn) { ask_over(&app, k); }
                            None
                        }
                        _ => crate::voice::guest::frame(&app, k, conn, &f).await,
                    };
                    if let Some(r) = reply {
                        let answered = r["t"] == "rtc.answer";
                        if sink.send(Message::Text(r.to_string().into())).await.is_err() { break; }
                        if answered { crate::voice::guest::replied(&app, k); }
                    }
                    continue;
                }
                if t.len() > 8 * 1024 { continue; }
                if f["t"] == "survey" {
                    // An answer to the survey of the visitor's latest conversation.
                    let now = Instant::now();
                    tokens = (tokens + now.duration_since(last).as_secs_f64() * REFILL_PER_SEC).min(BURST);
                    last = now;
                    let rating = f["rating"].as_i64().filter(|r| (1..=5).contains(r));
                    let ok = tokens >= 1.0 && match (contact, rating) {
                        (Some(k), Some(r)) => crate::api::support::csat::widget_answer(&app, inbox.id, k, r, f["comment"].as_str().unwrap_or("")),
                        _ => false,
                    };
                    tokens = (tokens - 1.0).max(0.0);
                    let frame = if ok { json!({"t": "survey", "id": f["id"], "rating": rating}).to_string() } else { err("error") };
                    let _ = sink.send(Message::Text(frame.into())).await;
                    continue;
                }
                if f["t"] != "msg" { continue; }
                let cid = f["id"].clone();
                let text: String = f["text"].as_str().unwrap_or("").chars().filter(|c| *c != '\r').collect::<String>().trim().to_string();
                if text.is_empty() { continue; }
                if text.chars().count() > MAX_TEXT {
                    let _ = sink.send(Message::Text(err("too_long").into())).await;
                    continue;
                }
                let now = Instant::now();
                tokens = (tokens + now.duration_since(last).as_secs_f64() * REFILL_PER_SEC).min(BURST);
                last = now;
                if tokens < 1.0 {
                    let _ = sink.send(Message::Text(err("too_fast").into())).await;
                    continue;
                }
                tokens -= 1.0;
                // A first message opens a conversation: limited per inbox.
                let opens = contact.is_none() || !has_open(&app, inbox.id, contact.unwrap_or(0));
                if opens && !new_conv_allowed(inbox.id) {
                    let _ = sink.send(Message::Text(err("busy").into())).await;
                    continue;
                }
                let shown = if name.is_empty() { format!("Site · {}", &sender[2..8]) } else { name.clone() };
                let m = crate::api::support::Inbound { inbox: inbox.id, sender: &sender, name: &shown, email: &email, phone: "", external_id: None, subject: "", text: &text };
                match crate::api::support::ingest(&app, &m) {
                    Ok(crate::api::support::Ingested::New { message, .. }) => {
                        if contact.is_none() {
                            contact = contact_for(&app, inbox.id, &sender);
                            if let Some(k) = contact {
                                app.widget.add(k, conn, tx.clone(), calls);
                                *who.lock().unwrap() = contact;
                            }
                        }
                        let view = json!({"id": message, "from": "me", "name": "", "text": text, "ts": now_ms()});
                        let _ = sink.send(Message::Text(json!({"t": "ack", "id": cid, "message": view}).to_string().into())).await;
                        // The visitor's other tabs.
                        if let Some(k) = contact {
                            let frame = json!({"t": "msg", "message": view}).to_string();
                            let mut g = app.widget.conns.lock().unwrap();
                            if let Some(list) = g.get_mut(&k) { list.retain(|o| o.conn == conn || o.tx.send(frame.clone()).is_ok()); }
                        }
                    }
                    Ok(_) => { let _ = sink.send(Message::Text(err("closed").into())).await; }
                    Err(_) => { let _ = sink.send(Message::Text(err("error").into())).await; }
                }
            }
        }
    }
}

/// A visitor asks to be called (once a minute): `call {state: waiting | nobody}`.
fn ask(app: &Arc<App>, inbox: i64, contact: i64, conn: u64, video: bool) -> Option<Value> {
    {
        let mut g = app.widget.asks.lock().unwrap();
        g.retain(|_, (_, at)| at.elapsed() < ASK_WAIT);
        if g.contains_key(&contact) {
            return None;
        }
        g.insert(contact, (conn, Instant::now()));
    }
    let Some((ws, conv)) = crate::api::support::call_asked(app, inbox, contact, video) else {
        app.widget.asks.lock().unwrap().remove(&contact);
        return Some(json!({"t": "call", "state": "nobody"}));
    };
    let weak = Arc::downgrade(app);
    tokio::spawn(async move {
        tokio::time::sleep(ASK_WAIT).await;
        let Some(app) = weak.upgrade() else { return };
        // Still this very request: nobody came.
        let late = app.widget.asks.lock().unwrap().get(&contact).is_some_and(|(c, at)| *c == conn && at.elapsed() >= ASK_WAIT);
        if late && app.widget.unask(contact, conn) {
            crate::api::support::call_ask_over(&app, ws, conv, None);
            app.widget.to_conn(conn, &json!({"t": "call", "state": "nobody"}).to_string());
        }
    });
    Some(json!({"t": "call", "state": "waiting"}))
}

/// The visitor gave up asking.
fn ask_over(app: &App, contact: i64) {
    let found = {
        let c = app.db.lock().unwrap();
        c.query_row("SELECT workspace_id, id FROM sp_conversations WHERE contact_id = ?1 ORDER BY id DESC LIMIT 1", [contact], |r| Ok((r.get(0)?, r.get(1)?))).optional().ok().flatten()
    };
    if let Some((ws, conv)) = found {
        crate::api::support::call_ask_over(app, ws, conv, None);
    }
}

fn has_open(app: &App, inbox: i64, contact: i64) -> bool {
    let c = app.db.lock().unwrap();
    c.query_row("SELECT 1 FROM sp_conversations WHERE contact_id = ?1 AND inbox_id = ?2 AND status <> 'resolved'", params![contact, inbox], |_| Ok(()))
        .optional()
        .ok()
        .flatten()
        .is_some()
}

/// An agent's reply in a widget inbox: to the visitor's open tabs. (api_support::msg_send)
pub fn deliver(app: &App, contact: i64, msg_id: i64, author_display: Option<&str>, inbox_name: &str, text: &str, ts: i64) {
    let view = visitor_view((msg_id, "out".into(), author_display.map(str::to_string), text.to_string(), ts), inbox_name, "in", Value::Null);
    app.widget.send(contact, &json!({"t": "msg", "message": view}).to_string());
}

/// A satisfaction survey in a widget inbox (api::support::csat).
pub fn deliver_survey(app: &App, contact: i64, msg_id: i64, inbox_name: &str, text: &str, ts: i64) {
    let view = visitor_view((msg_id, "out".into(), None, text.to_string(), ts), inbox_name, "in", json!({"rating": null}));
    app.widget.send(contact, &json!({"t": "msg", "message": view}).to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origins() {
        assert_eq!(origin("https://Dukkan.example.com/").as_deref(), Some("https://dukkan.example.com"));
        assert_eq!(origin("https://dukkan.example.com:8443").as_deref(), Some("https://dukkan.example.com:8443"));
        assert_eq!(origin("http://localhost:3000").as_deref(), Some("http://localhost:3000"));
        for bad in ["http://dukkan.example.com", "https://dukkan.example.com/yol", "javascript:alert(1)", "https://", "https://a b.com", "https://x.com:99999x", "ftp://x.com", "https://.x.com"] {
            assert!(origin(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn keys_and_tokens() {
        let k = new_key();
        assert_eq!(k.len(), 24);
        let t = new_visitor();
        assert!(visitor_ok(&t));
        assert!(!visitor_ok("kisa"));
        assert_ne!(sender_of(&t), format!("v:{t}"));
        assert!(!sender_of(&t).contains(&t));
    }
}
