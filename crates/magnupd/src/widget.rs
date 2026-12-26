//! The site widget (5.0, karar 0062, docs/OMNICHANNEL.md §6.1 and "K3c — güvenlik
//! tasarımı"): visitors of a business's website write to its support workspace without an
//! account.
//!
//! * `GET /support/widget.js`: the widget (plain JavaScript in a Shadow DOM).
//! * `GET /support/widget/ws?key=…`: the visitor's WebSocket. The browser's `Origin` must be
//!   one of the inbox's allowed origins. Frames are JSON:
//!   - visitor → `{"t": "hello", "visitor"?: token, "name"?, "email"?, "identity"?}` (first, within 10 s)
//!   - server → `{"t": "welcome", "visitor"?: token, "config": {…}, "messages": [VisitorMsg]}`
//!     (`identity`: the site's own signed-in user, signed by its server, see [`Identity`])
//!   - visitor → `{"t": "msg", "id": <their id>, "text", "files"?: [id]}` → `{"t": "ack", "id", "message"}`
//!     (files go first to `POST /support/widget/files` with the welcome's `upload` ticket)
//!   - visitor → `{"t": "typing"}`, `{"t": "read", "id"}` · server → the same, about the agent
//!   - server → `{"t": "msg", "message": VisitorMsg}` (an agent's reply, or their own from
//!     another tab) · `{"t": "error", "code", "text"}`
//!
//!   - calls (K3e, where the inbox has them on): visitor → `call.ask {video}`, `call.unask`,
//!     `call.accept|decline|end {id}`, `rtc.join|offer|answer|media {id, …}`, `call.back {id}`;
//!     server → `call {id, state, name?, video?, reason?}`, `call.agent`, `rtc.join|answer|offer`
//!     (`voice_guest.rs`)
//!
//!   - visitor → `{"t": "who", "name", "email"}` (the form before the first message, where the
//!     inbox asks) · `{"t": "articles", "q"}` → `{"t": "articles", "q", "items": [{id, title, text}]}`
//!     (published articles, where the inbox shows them)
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
    /// Upload tickets of open connections: ticket → (inbox, whose file it will be).
    tickets: Mutex<HashMap<String, (i64, String)>>,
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
    /// Who it is on the inbox: a contact joined from two records may have two browsers, and
    /// each gets only its own conversations' messages.
    sender: String,
}

static NEXT_TAB: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// How long a visitor waits after asking to be called.
pub const ASK_WAIT: Duration = Duration::from_secs(60);

impl Hub {
    fn add(&self, contact: i64, conn: u64, tx: mpsc::UnboundedSender<String>, calls: bool, sender: &str) {
        self.conns.lock().unwrap().entry(contact).or_default().push(Tab { conn, tx, calls, sender: sender.to_string() });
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

    pub fn send(&self, contact: i64, frame: &str) {
        self.send_as(contact, None, frame);
    }

    fn send_as(&self, contact: i64, sender: Option<&str>, frame: &str) {
        let mut g = self.conns.lock().unwrap();
        if let Some(list) = g.get_mut(&contact) {
            list.retain(|t| if sender.is_none_or(|s| s == t.sender) { t.tx.send(frame.to_string()).is_ok() } else { !t.tx.is_closed() });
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

/// The site's own signed-in user (`hello {identity: {id, email?, name?, exp, hash}}`): `hash` is
/// HMAC-SHA256 in hex, under the inbox's signing secret, of `id\nemail\nname\nexp` (absent ones
/// empty; `exp` in seconds, at most 30 days ahead). Made by the site's server, so a visitor
/// cannot say they are somebody else.
pub struct Identity {
    pub id: String,
    pub email: String,
    pub name: String,
}

pub fn identity(v: &Value, secret: &str, now_s: i64) -> Option<Identity> {
    use hmac::{Hmac, Mac};
    let t = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let id = v["id"].as_str().map(str::to_string).or_else(|| v["id"].as_i64().map(|n| n.to_string()))?;
    let (email, name) = (t("email"), t("name"));
    let exp = v["exp"].as_i64()?;
    let plain = |s: &str, max: usize| s.chars().count() <= max && !s.chars().any(char::is_control);
    if secret.is_empty() || id.is_empty() || !plain(&id, 200) || !plain(&email, 254) || !plain(&name, 80) || exp <= now_s || exp > now_s + 30 * 86_400 {
        return None;
    }
    let hex = t("hash");
    let hash: Option<Vec<u8>> = (hex.len() == 64 && hex.is_ascii()).then(|| (0..32).map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()).collect::<Option<Vec<u8>>>()).flatten();
    let mut mac = Hmac::<sha2::Sha256>::new_from_slice(secret.as_bytes()).ok()?;
    mac.update(format!("{id}\n{email}\n{name}\n{exp}").as_bytes());
    mac.verify_slice(&hash?).ok()?;
    Some(Identity { id, email, name })
}

struct Inbox {
    id: i64,
    ws: i64,
    name: String,
    config: Value,
}

fn inbox_by_key(app: &App, key: &str) -> Option<Inbox> {
    if key.len() != 24 || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return None;
    }
    let c = app.db.lock().unwrap();
    c.query_row(
        "SELECT id, name, settings, workspace_id FROM sp_inboxes WHERE kind = 'widget' AND enabled = 1 AND json_extract(settings, '$.key') = ?1",
        [key],
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, i64>(3)?)),
    )
    .optional()
    .ok()
    .flatten()
    .map(|(id, name, cfg, ws)| Inbox { id, ws, name, config: serde_json::from_str(&cfg).unwrap_or_default() })
}

/// The site a request comes from, when it is one the inbox of `?key=` allows.
fn from_site(inbox: &Inbox, headers: &HeaderMap) -> Option<String> {
    let from = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()).and_then(origin)?;
    inbox.config["origins"].as_array().is_some_and(|l| l.iter().any(|o| o.as_str() == Some(from.as_str()))).then_some(from)
}

/// For uploads: (workspace, inbox, origin).
pub fn site(app: &App, q: &HashMap<String, String>, headers: &HeaderMap) -> Option<(i64, i64, String)> {
    if !app.cfg.support.enabled {
        return None;
    }
    let inbox = inbox_by_key(app, q.get("key")?)?;
    let from = from_site(&inbox, headers)?;
    Some((inbox.ws, inbox.id, from))
}

/// Whose upload an open connection's ticket stands for.
pub fn visitor_owner(app: &App, inbox: i64, ticket: &str) -> Option<String> {
    app.widget.tickets.lock().unwrap().get(ticket).filter(|(i, _)| *i == inbox).map(|(_, s)| s.clone())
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
    if from_site(&inbox, &headers).is_none() {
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
fn visitor_view(c: &rusqlite::Connection, row: (i64, String, Option<String>, String, i64), inbox_name: &str, survey: Value) -> Value {
    let (id, kind, author, text, ts) = row;
    let from = if kind == "in" { "me" } else { "agent" };
    let name = if from == "me" { String::new() } else { author.filter(|a| !a.is_empty()).unwrap_or_else(|| inbox_name.to_string()) };
    let mut v = json!({"id": id, "from": from, "name": name, "text": text, "ts": ts});
    if let Some(f) = crate::support_files::of(c, id).ok().filter(|f| !f.is_empty()) {
        v["files"] = json!(f);
    }
    // A satisfaction survey: the widget shows 1–5 under it ({rating: null} until answered).
    if !survey.is_null() {
        v["survey"] = survey;
    }
    v
}

/// The visitor's latest conversation in this inbox: messages to and from them only.
fn history(app: &App, inbox: &Inbox, contact: i64, sender: &str) -> Vec<Value> {
    let c = app.db.lock().unwrap();
    let Ok(mut st) = c.prepare_cached(
        "SELECT m.id, m.kind, (SELECT CASE WHEN display_name <> '' THEN display_name ELSE NULL END FROM users WHERE id = m.author_id), m.body, m.created
         FROM sp_messages m WHERE m.conversation_id = (SELECT id FROM sp_conversations WHERE contact_id = ?1 AND inbox_id = ?2 AND COALESCE(sender, ?3) = ?3 ORDER BY id DESC LIMIT 1)
         AND m.kind IN ('in', 'out') ORDER BY m.id DESC LIMIT 50",
    ) else {
        return vec![];
    };
    let mut rows: Vec<Value> = st
        .query_map(params![contact, inbox.id, sender], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
        .map(|it| it.filter_map(Result::ok).map(|row: (i64, String, Option<String>, String, i64)| { let s = crate::api::support::csat::widget_state(&c, row.0); visitor_view(&c, row, &inbox.name, s) }).collect())
        .unwrap_or_default();
    rows.reverse();
    rows
}

fn contact_for(app: &App, inbox: i64, sender: &str) -> Option<i64> {
    let c = app.db.lock().unwrap();
    c.query_row("SELECT contact_id FROM sp_contact_ids WHERE inbox_id = ?1 AND external_id = ?2", params![inbox, sender], |r| r.get(0)).optional().ok().flatten()
}

/// The kinds of picture a logo may be: PNG, JPEG or WebP, as a `data:` address whose first
/// bytes are what it says.
pub fn logo_ok(s: &str) -> bool {
    let Some((kind, data)) = s.strip_prefix("data:image/").and_then(|r| r.split_once(";base64,")) else { return false };
    let Ok(b) = base64::engine::general_purpose::STANDARD.decode(data) else { return false };
    match kind {
        "png" => b.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpeg" => b.starts_with(&[0xff, 0xd8, 0xff]),
        "webp" => b.len() > 12 && b.starts_with(b"RIFF") && &b[8..12] == b"WEBP",
        _ => false,
    }
}

/// How soon this inbox usually answers a first message (minutes, the median of the last 30
/// days), once there are enough answers to say so and it is within a day. Counted at most
/// every ten minutes.
fn usual_reply(app: &App, inbox: i64) -> Option<i64> {
    type Kept = HashMap<i64, (Instant, Option<i64>)>;
    static KEPT: Mutex<Option<Kept>> = Mutex::new(None);
    if let Some((at, v)) = KEPT.lock().unwrap().get_or_insert_with(HashMap::new).get(&inbox) {
        if at.elapsed() < Duration::from_secs(600) {
            return *v;
        }
    }
    let mut all: Vec<i64> = {
        let c = app.db.lock().unwrap();
        c.prepare_cached("SELECT first_reply_at - created FROM sp_conversations WHERE inbox_id = ?1 AND created > ?2 AND first_reply_at IS NOT NULL ORDER BY id DESC LIMIT 1000")
            .and_then(|mut st| st.query_map(params![inbox, now_ms() - 30 * 86_400_000], |r| r.get(0))?.collect::<rusqlite::Result<_>>())
            .unwrap_or_default()
    };
    all.sort_unstable();
    let v = (all.len() >= 5).then(|| (all[all.len() / 2] / 60_000).max(1)).filter(|m| *m < 1440);
    let mut g = KEPT.lock().unwrap();
    let m = g.get_or_insert_with(HashMap::new);
    if m.len() > 10_000 {
        m.clear();
    }
    m.insert(inbox, (Instant::now(), v));
    v
}

/// What the form before the first message asks here: `off`, `optional` or `required`. Out of
/// hours it is offered even where it is off: that is when somebody has to get back to them.
fn form_of(inbox: &Inbox, open: bool) -> &str {
    match inbox.config["form"].as_str().unwrap_or("off") {
        "off" if !open => "optional",
        f => f,
    }
}

fn open_now(app: &App, inbox: &Inbox) -> bool {
    crate::support_sla::open_now(&app.db.lock().unwrap(), inbox.ws)
}

/// Not more than an address needs: something, an @, a name with a dot.
fn email_ok(e: &str) -> bool {
    e.len() <= 254 && !e.contains(char::is_whitespace) && e.split_once('@').is_some_and(|(a, d)| !a.is_empty() && !d.contains('@') && d.split('.').count() > 1 && d.split('.').all(|p| !p.is_empty()))
}

fn public_config(app: &App, inbox: &Inbox, known: bool) -> Value {
    let c = &inbox.config;
    let open = open_now(app, inbox);
    let articles = c["articles"] == true && crate::api::support::more::has_articles(&app.db.lock().unwrap(), inbox.ws);
    json!({
        "form": if known { "off" } else { form_of(inbox, open) },
        "articles": articles,
        "open": open,
        "reply_minutes": if open && c["reply_time"].as_bool().unwrap_or(true) { usual_reply(app, inbox.id) } else { None },
        "logo": c["logo"].as_str().unwrap_or(""),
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
    let mut sender = sender_of(&token);
    // The site's signed-in user: the same person on every device, whatever this browser wrote
    // before without signing in.
    let mut known: Option<Identity> = None;
    let mut refused = false;
    if hello["identity"].is_object() {
        let secret = {
            let c = app.db.lock().unwrap();
            crate::api::support::inbox_secrets(&app, &c, inbox.id).ok().flatten().and_then(|s| s["identity"].as_str().map(str::to_string)).unwrap_or_default()
        };
        known = identity(&hello["identity"], &secret, now_ms() / 1000);
        refused = known.is_none();
    }
    if let Some(i) = &known {
        sender = format!("u:{}", util::sha256_hex(&i.id));
        contact = contact_for(&app, inbox.id, &sender);
    }
    let (mut name, mut email) = known.as_ref().map(|i| (i.name.clone(), i.email.clone())).unwrap_or((name, email));
    // Somebody we can already get back to is not asked again.
    let mut told = known.is_some() || contact.is_some_and(|k| crate::api::support::more::contact_has_email(&app.db.lock().unwrap(), k));
    let ticket = new_visitor();
    app.widget.tickets.lock().unwrap().insert(ticket.clone(), (inbox.id, sender.clone()));
    // The ticket ends with the connection.
    struct Ticket(Arc<App>, String);
    impl Drop for Ticket {
        fn drop(&mut self) {
            self.0.widget.tickets.lock().unwrap().remove(&self.1);
        }
    }
    let _ticket = Ticket(app.clone(), ticket.clone());
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    let conn = crate::voice::guest::GUEST | NEXT_TAB.fetch_add(1, Ordering::Relaxed);
    let calls = hello["calls"] == true && calls_on(&app, &inbox);
    if let Some(k) = contact {
        app.widget.add(k, conn, tx.clone(), calls, &sender);
    }
    let read = contact.map(|k| crate::api::support::more::read_by_agents(&app.db.lock().unwrap(), inbox.id, k)).unwrap_or(0);
    let welcome = json!({
        "t": "welcome",
        "visitor": if issued { Some(token.clone()) } else { None },
        "config": public_config(&app, &inbox, told),
        "messages": contact.map(|k| history(&app, &inbox, k, &sender)).unwrap_or_default(),
        "read": read,
        "upload": ticket,
    });
    if sink.send(Message::Text(welcome.to_string().into())).await.is_err() {
        return;
    }
    if refused {
        // Told to the page's developer (console), not to the visitor.
        let _ = tx.send(err("identity"));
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
                if f["t"] == "who" {
                    if known.is_some() || !util::ip_allow("widget_who", &sender, 5, 60_000) { continue; }
                    let (n, e) = (clean(&f["name"], 80), clean(&f["email"], 254));
                    if !e.is_empty() && !email_ok(&e) {
                        let _ = sink.send(Message::Text(err("email").into())).await;
                        continue;
                    }
                    if !n.is_empty() { name = n; }
                    if !e.is_empty() { email = e; told = true; }
                    if let Some(k) = contact {
                        crate::api::support::more::contact_said(&app, inbox.ws, k, &name, &email);
                    }
                    let _ = sink.send(Message::Text(json!({"t": "who", "ok": true}).to_string().into())).await;
                    continue;
                }
                if f["t"] == "articles" {
                    if inbox.config["articles"] != true || !util::ip_allow("widget_articles", &sender, 30, 60_000) { continue; }
                    let q = clean(&f["q"], 100);
                    let items = crate::api::support::more::articles_public(&app.db.lock().unwrap(), inbox.ws, &q);
                    let _ = sink.send(Message::Text(json!({"t": "articles", "q": q, "items": items}).to_string().into())).await;
                    continue;
                }
                if f["t"] == "typing" {
                    if let Some(k) = contact.filter(|k| util::ip_allow("widget_typing", &k.to_string(), 1, 2_000)) {
                        crate::api::support::more::visitor_typing(&app, inbox.id, k);
                    }
                    continue;
                }
                if f["t"] == "read" {
                    if let (Some(k), Some(id)) = (contact, f["id"].as_i64()) {
                        if util::ip_allow("widget_read", &k.to_string(), 30, 60_000) {
                            crate::api::support::more::visitor_read(&app, inbox.id, k, id);
                        }
                    }
                    continue;
                }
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
                let Some(files) = crate::support_files::ids(f.get("files")) else { continue };
                if text.is_empty() && files.is_empty() { continue; }
                if text.chars().count() > MAX_TEXT {
                    let _ = sink.send(Message::Text(err("too_long").into())).await;
                    continue;
                }
                // The form is the inbox's word, not the page's.
                if !told && inbox.config["form"] == "required" {
                    let _ = sink.send(Message::Text(err("who").into())).await;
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
                let m = crate::api::support::Inbound { inbox: inbox.id, sender: &sender, name: &shown, email: &email, phone: "", external_id: None, subject: "", text: &text, files, owner: &sender, verified: known.is_some(), ..Default::default() };
                match crate::api::support::ingest(&app, &m) {
                    Ok(crate::api::support::Ingested::New { message, .. }) => {
                        if contact.is_none() {
                            contact = contact_for(&app, inbox.id, &sender);
                            if let Some(k) = contact {
                                app.widget.add(k, conn, tx.clone(), calls, &sender);
                                *who.lock().unwrap() = contact;
                            }
                        }
                        let view = visitor_view(&app.db.lock().unwrap(), (message, "in".into(), None, text.clone(), now_ms()), &inbox.name, Value::Null);
                        let _ = sink.send(Message::Text(json!({"t": "ack", "id": cid, "message": view}).to_string().into())).await;
                        // The visitor's other tabs.
                        if let Some(k) = contact {
                            let frame = json!({"t": "msg", "message": view}).to_string();
                            let mut g = app.widget.conns.lock().unwrap();
                            if let Some(list) = g.get_mut(&k) { list.retain(|o| o.conn == conn || o.sender != sender || o.tx.send(frame.clone()).is_ok()); }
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

/// Whose conversation a message is in (None: from before this was kept).
fn sender_for(c: &rusqlite::Connection, message: i64) -> Option<String> {
    c.query_row("SELECT v.sender FROM sp_messages m JOIN sp_conversations v ON v.id = m.conversation_id WHERE m.id = ?1", [message], |r| r.get(0)).optional().ok().flatten().flatten()
}

/// An agent's reply in a widget inbox: to the visitor's open tabs. (api_support::msg_send)
#[allow(clippy::too_many_arguments)]
pub fn deliver(app: &App, c: &rusqlite::Connection, contact: i64, msg_id: i64, author_display: Option<&str>, inbox_name: &str, text: &str, ts: i64) {
    let view = visitor_view(c, (msg_id, "out".into(), author_display.map(str::to_string), text.to_string(), ts), inbox_name, Value::Null);
    app.widget.send_as(contact, sender_for(c, msg_id).as_deref(), &json!({"t": "msg", "message": view}).to_string());
}

/// A satisfaction survey in a widget inbox (api::support::csat).
pub fn deliver_survey(app: &App, c: &rusqlite::Connection, contact: i64, msg_id: i64, inbox_name: &str, text: &str, ts: i64) {
    let view = visitor_view(c, (msg_id, "out".into(), None, text.to_string(), ts), inbox_name, json!({"rating": null}));
    app.widget.send_as(contact, sender_for(c, msg_id).as_deref(), &json!({"t": "msg", "message": view}).to_string());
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
    fn signed_identities() {
        use hmac::{Hmac, Mac};
        let sign = |secret: &str, t: &str| {
            let mut m = Hmac::<sha2::Sha256>::new_from_slice(secret.as_bytes()).unwrap();
            m.update(t.as_bytes());
            m.finalize().into_bytes().iter().map(|b| format!("{b:02x}")).collect::<String>()
        };
        let h = sign("gizli", "42\nayse@x.com\nAyşe\n2000");
        let v = json!({"id": 42, "email": "ayse@x.com", "name": "Ayşe", "exp": 2000, "hash": h});
        assert_eq!(identity(&v, "gizli", 1000).unwrap().id, "42");
        assert!(identity(&v, "baska", 1000).is_none(), "another secret");
        assert!(identity(&v, "", 1000).is_none(), "no secret set");
        assert!(identity(&v, "gizli", 2000).is_none(), "run out");
        for (k, x) in [("id", json!("43")), ("email", json!("patron@x.com")), ("name", json!("Patron")), ("exp", json!(3000)), ("hash", json!("")), ("hash", json!("é".repeat(32)))] {
            let mut w = v.clone();
            w[k] = x;
            assert!(identity(&w, "gizli", 1000).is_none(), "{k} changed");
        }
        // A line break inside a value cannot move a border between values.
        let h = sign("gizli", "42\na\nb\n\n2000");
        assert!(identity(&json!({"id": "42\na", "email": "b", "exp": 2000, "hash": h}), "gizli", 1000).is_none());
        let far = 1000 + 31 * 86_400;
        assert!(identity(&json!({"id": "1", "exp": far, "hash": sign("gizli", &format!("1\n\n\n{far}"))}), "gizli", 1000).is_none(), "too far ahead");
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
