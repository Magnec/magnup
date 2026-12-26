//! Bridges to other networks (5.0 K7, karar 0062, docs/KOPRULER.md, PROTOCOL §42). A child
//! module of `api`; magnup-omni speaks to the networks (`omni_bridges.rs` is its side).
//!
//! Two kinds:
//! * **Accounts:** a person connects their own Telegram, WhatsApp, Matrix or Slack account and
//!   reads and answers its chats here (`br_accounts`, `br_rooms`, `br_messages`).
//! * **Links:** a channel here and a channel of a Discord server or Slack workspace mirror each
//!   other through a bot (`br_bots`, `br_links`, `br_link_out`). Discord allows no bridge with a
//!   personal account, so there is none.
//!
//! Safety, by design:
//! * Off unless the server's owner names the networks (`[bridges] networks`). WhatsApp has no
//!   permitted way: it is a network of its own to name, and each person confirms the risk.
//! * An account's rooms and messages are its owner's alone: every row is read through
//!   `user_id = me`, and someone else's id answers `not_found`. No admin can read them here.
//! * Sessions and tokens are sealed (support.key) and bound to their row; apps never get them.
//!   Codes and passwords typed while connecting are never written down: they wait in memory for
//!   magnup-omni and are gone once taken.
//! * Bridged rooms are not end-to-end encrypted, and say so. An encrypted channel here cannot be
//!   linked, and encrypted Matrix rooms are not bridged.
//! * Linking takes `MANAGE_CHANNEL` in the channel and one's own bot. A link never repeats its
//!   own messages, and nobody there can call everyone here (nor the other way round).

use super::*;
use rusqlite::{params, OptionalExtension};
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

pub const ACCOUNT_NETWORKS: &[&str] = &["telegram", "whatsapp", "matrix", "slack"];
pub const BOT_NETWORKS: &[&str] = &["discord", "slack"];
pub const MAX_ACCOUNTS: i64 = 8;
pub const MAX_BOTS: i64 = 10;
pub const MAX_LINKS: i64 = 50;
pub const MAX_BODY: usize = 20_000;
const PAGE: i64 = 50;
const MAX_TRIES: usize = 12;
const TRY_WINDOW_MS: i64 = 15 * 60_000;
const MAX_ROOMS: i64 = 300;
/// Messages kept in one bridged room; the network has the rest.
pub const KEEP_PER_ROOM: i64 = 2_000;

/// What waits in memory for magnup-omni: codes and passwords, read marks, sign-outs.
#[derive(Default)]
pub struct State {
    work: Mutex<VecDeque<Value>>,
    limits: Mutex<HashMap<i64, Bucket>>,
    /// Sign-ins started, tried again or answered, by person (ms).
    tries: Mutex<HashMap<i64, Vec<i64>>>,
    /// What should be running has changed (a bot or a link, added or removed).
    changed: std::sync::atomic::AtomicBool,
}

impl State {
    pub(crate) fn push(&self, v: Value) {
        let mut g = self.work.lock().unwrap();
        // Nobody takes it (magnup-omni is not running): the oldest go.
        if g.len() >= 1_000 {
            g.pop_front();
        }
        g.push_back(v);
    }

    pub(crate) fn take(&self) -> Vec<Value> {
        self.work.lock().unwrap().drain(..).collect()
    }

    /// A sign-in reaches out to somebody's phone or server: not many of them.
    fn may_try(&self, user: i64) -> Result<(), ApiError> {
        let now = now_ms();
        let mut g = self.tries.lock().unwrap();
        g.retain(|_, l| l.last().is_some_and(|t| now - t < TRY_WINDOW_MS));
        let l = g.entry(user).or_default();
        l.retain(|t| now - t < TRY_WINDOW_MS);
        if l.len() >= MAX_TRIES {
            return Err(ApiError::new(code::RATE_LIMITED, tx!("error.bridge_too_many_tries")));
        }
        l.push(now);
        Ok(())
    }

    pub(crate) fn take_changed(&self) -> bool {
        self.changed.swap(false, std::sync::atomic::Ordering::Relaxed)
    }

    fn forget(&self, account: i64) {
        self.work.lock().unwrap().retain(|v| v["account"].as_i64() != Some(account));
    }
}

pub fn networks(app: &App) -> Vec<&'static str> {
    let on = &app.cfg.bridges.networks;
    let mut out: Vec<&'static str> = Vec::new();
    for n in ACCOUNT_NETWORKS.iter().chain(BOT_NETWORKS) {
        let ready = *n != "telegram" || app.cfg.bridges.telegram_api_id > 0 && !app.cfg.bridges.telegram_api_hash.is_empty();
        if ready && on.iter().any(|x| x.eq_ignore_ascii_case(n)) && !out.contains(n) {
            out.push(n);
        }
    }
    out
}

fn not_found() -> ApiError {
    ApiError::new(code::NOT_FOUND, tx!("error.bridge_not_found"))
}

fn field(k: &str) -> ApiError {
    bad(tx!("error.support_bad_field", key = k))
}

fn one_line(p: &Value, k: &str, max: usize) -> Result<String, ApiError> {
    let t = p.get(k).and_then(Value::as_str).unwrap_or("").trim();
    if t.chars().count() > max || t.chars().any(char::is_control) {
        return Err(field(k));
    }
    Ok(t.to_string())
}

fn need(p: &Value, k: &str, max: usize) -> Result<String, ApiError> {
    let t = one_line(p, k, max)?;
    if t.is_empty() {
        return Err(bad(tx!("error.field_required", key = k)));
    }
    Ok(t)
}

/// Text from another network: never refused, made safe instead.
pub(crate) fn clean(s: &str, max: usize) -> String {
    let s: String = crate::i18n::sanitize(s).chars().filter(|c| *c != '\r').map(|c| if c.is_control() && c != '\n' && c != '\t' { ' ' } else { c }).collect();
    s.trim().chars().take(max).collect()
}

/// A name from another network: one line, and nothing that turns the text around it.
pub(crate) fn clean_name(s: &str, max: usize) -> String {
    let s: String = s.chars().filter(|c| !matches!(*c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}')).map(|c| if c.is_control() { ' ' } else { c }).collect();
    clean(&s, max)
}

pub(crate) fn account_owner(id: i64) -> String {
    format!("magnup-bridge-account:{id}")
}

pub(crate) fn bot_owner(id: i64) -> String {
    format!("magnup-bridge-bot:{id}")
}

pub(crate) fn seal(app: &App, owner: &str, v: &Value) -> Result<String, ApiError> {
    let k = crate::support_secrets::key(&app.cfg.data_dir).map_err(|e| {
        tracing::error!("support.key: {e}");
        ApiError::new(code::INTERNAL, tx!("error.internal"))
    })?;
    Ok(crate::support_secrets::seal_as(&k, owner, v))
}

// ------------------------------------------------------------------ reading

pub(crate) fn account_json(c: &Connection, id: i64) -> rusqlite::Result<Option<Value>> {
    c.query_row_cached("SELECT id, network, name, state, step, error, created FROM br_accounts WHERE id = ?1", [id], account_from).optional()
}

fn account_from(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": r.get::<_, i64>(0)?, "network": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?, "state": r.get::<_, String>(3)?,
        "step": r.get::<_, Option<String>>(4)?.and_then(|s| serde_json::from_str::<Value>(&s).ok()), "error": r.get::<_, Option<String>>(5)?, "created": r.get::<_, i64>(6)?,
    }))
}

const ROOM_COLS: &str = "r.id, r.account_id, r.name, r.kind, r.muted, r.last_at, r.locked,
    (SELECT COUNT(*) FROM br_messages m WHERE m.room_id = r.id AND m.mine = 0 AND m.id > r.last_read),
    (SELECT json_object('author', m.author, 'mine', m.mine, 'text', substr(m.body, 1, 140)) FROM br_messages m WHERE m.room_id = r.id AND m.deleted = 0 ORDER BY m.ts DESC, m.id DESC LIMIT 1)";

fn room_from(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    let last: Option<String> = r.get(8)?;
    let mut last = last.and_then(|s| serde_json::from_str::<Value>(&s).ok()).unwrap_or(Value::Null);
    if !last.is_null() {
        last["mine"] = json!(last["mine"] == 1);
    }
    Ok(json!({
        "id": r.get::<_, i64>(0)?, "account": r.get::<_, i64>(1)?, "name": r.get::<_, String>(2)?, "kind": r.get::<_, String>(3)?, "muted": r.get::<_, bool>(4)?,
        "last_at": r.get::<_, Option<i64>>(5)?, "locked": r.get::<_, bool>(6)?, "unread": r.get::<_, i64>(7)?, "last": last,
    }))
}

pub(crate) fn room_json(c: &Connection, id: i64) -> rusqlite::Result<Option<Value>> {
    c.query_row_cached(&format!("SELECT {ROOM_COLS} FROM br_rooms r WHERE r.id = ?1"), [id], room_from).optional()
}

pub(crate) const MSG_COLS: &str = "id, room_id, author, mine, body, delivery, error, ts, edited, deleted";

pub(crate) fn msg_from(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": r.get::<_, i64>(0)?, "room": r.get::<_, i64>(1)?, "author": r.get::<_, String>(2)?, "mine": r.get::<_, bool>(3)?, "text": r.get::<_, String>(4)?,
        "delivery": r.get::<_, Option<String>>(5)?, "error": r.get::<_, Option<String>>(6)?, "ts": r.get::<_, i64>(7)?, "edited": r.get::<_, bool>(8)?, "deleted": r.get::<_, bool>(9)?,
    }))
}

pub(crate) fn msg_json(c: &Connection, id: i64) -> rusqlite::Result<Option<Value>> {
    c.query_row_cached(&format!("SELECT {MSG_COLS} FROM br_messages WHERE id = ?1"), [id], msg_from).optional()
}

/// A bot with its links, for its owner.
fn bots_json(c: &Connection, me: i64) -> rusqlite::Result<Vec<Value>> {
    let mut out: Vec<Value> = c
        .prepare_cached("SELECT id, network, name, state, error, channels, url FROM br_bots WHERE user_id = ?1 ORDER BY id")?
        .query_map([me], |r| {
            Ok(json!({"id": r.get::<_, i64>(0)?, "network": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?, "state": r.get::<_, String>(3)?, "error": r.get::<_, Option<String>>(4)?,
                      "channels": serde_json::from_str::<Value>(&r.get::<_, String>(5)?).unwrap_or_else(|_| json!([])), "url": r.get::<_, Option<String>>(6)?}))
        })?
        .collect::<rusqlite::Result<_>>()?;
    for b in &mut out {
        let links: Vec<Value> = c
            .prepare_cached("SELECT l.id, ch.name, l.external_id, l.external_name FROM br_links l JOIN channels ch ON ch.id = l.channel_id WHERE l.bot_id = ?1 ORDER BY ch.name")?
            .query_map([b["id"].as_i64()], |r| Ok(json!({"id": r.get::<_, i64>(0)?, "channel": r.get::<_, String>(1)?, "external": r.get::<_, String>(2)?, "name": r.get::<_, String>(3)?})))?
            .collect::<rusqlite::Result<_>>()?;
        b["links"] = json!(links);
    }
    Ok(out)
}

pub(crate) fn tell_bots(app: &App, c: &Connection, user: i64) {
    if let Ok(b) = bots_json(c, user) {
        app.hub.send_user(user, &event("bridge.bots", json!({"bots": b})), None);
    }
}

pub(crate) fn tell_account(app: &App, c: &Connection, user: i64, id: i64) {
    if let Ok(Some(a)) = account_json(c, id) {
        app.hub.send_user(user, &event("bridge.account", json!({"account": a})), None);
    }
}

fn my_account(c: &Connection, me: i64, id: i64) -> Result<(String, String), ApiError> {
    c.query_row_cached("SELECT network, state FROM br_accounts WHERE id = ?1 AND user_id = ?2", params![id, me], |r| Ok((r.get(0)?, r.get(1)?))).optional()?.ok_or_else(not_found)
}

/// A room of mine: (account, its id on the network, encrypted there).
fn my_room(c: &Connection, me: i64, id: i64) -> Result<(i64, String, bool), ApiError> {
    c.query_row_cached(
        "SELECT r.account_id, r.external_id, r.locked FROM br_rooms r JOIN br_accounts a ON a.id = r.account_id WHERE r.id = ?1 AND a.user_id = ?2",
        params![id, me],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )
    .optional()?
    .ok_or_else(not_found)
}

// ------------------------------------------------------------------ calls

pub(super) fn handle(app: &App, conn: &Conn, m: &str, p: &Value) -> R {
    let on = networks(app);
    if on.is_empty() {
        return Err(ApiError::new(code::NOT_FOUND, tx!("error.bridges_off")));
    }
    let me = conn.me()?.clone();
    {
        let c = app.db.lock().unwrap();
        if db::user_by_id(&c, me.id)?.is_none_or(|u| u.kind != "user") {
            return Err(ApiError::new(code::FORBIDDEN, tx!("error.support_people_only")));
        }
    }
    match m {
        "bridge.list" => list(app, &me, &on),
        "bridge.account.add" => account_add(app, &me, p, &on),
        "bridge.account.answer" => account_answer(app, &me, p),
        "bridge.account.retry" => account_retry(app, &me, p),
        "bridge.account.remove" => account_remove(app, &me, p),
        "bridge.rooms" => rooms(app, &me),
        "bridge.messages" => messages(app, &me, p),
        "bridge.send" => send(app, &me, p),
        "bridge.read" => read(app, &me, p),
        "bridge.room.mute" => mute(app, &me, p),
        "bridge.bot.add" => bot_add(app, &me, p, &on),
        "bridge.bot.remove" => bot_remove(app, &me, p),
        "bridge.link.add" => link_add(app, &me, p),
        "bridge.link.remove" => link_remove(app, &me, p),
        "bridge.links" => links(app, &me, p),
        _ => Err(bad(tx!("error.unknown_method", method = m))),
    }
}

/// `bridge.list` → `{networks: {accounts, bots}, accounts, bots}`.
fn list(app: &App, me: &AuthUser, on: &[&str]) -> R {
    let c = app.db.lock().unwrap();
    let accounts: Vec<Value> = c
        .prepare_cached("SELECT id, network, name, state, step, error, created FROM br_accounts WHERE user_id = ?1 ORDER BY id")?
        .query_map([me.id], account_from)?
        .collect::<rusqlite::Result<_>>()?;
    let pick = |all: &[&str]| on.iter().filter(|n| all.contains(n)).copied().collect::<Vec<_>>();
    Ok(json!({"networks": {"accounts": pick(ACCOUNT_NETWORKS), "bots": pick(BOT_NETWORKS)}, "accounts": accounts, "bots": bots_json(&c, me.id)?}))
}

/// A Matrix home server's address: https and public (checked again when connected to).
fn homeserver(app: &App, s: &str) -> Result<String, ApiError> {
    let s = if s.contains("://") { s.to_string() } else { format!("https://{s}") };
    let wrong = || bad(tx!("error.bridge_bad_homeserver"));
    let u = url::Url::parse(s.trim_end_matches('/')).map_err(|_| wrong())?;
    let host = u.host_str().unwrap_or("").trim_matches(['[', ']']).to_string();
    let open = app.cfg.bots.allow_private_hosts;
    let inside = host.parse::<std::net::IpAddr>().is_ok_and(store::private_ip);
    if host.is_empty() || !(u.scheme() == "https" || open && u.scheme() == "http") || inside && !open || !u.username().is_empty() || u.password().is_some() || u.query().is_some() || !matches!(u.path(), "" | "/") {
        return Err(wrong());
    }
    Ok(u.as_str().trim_end_matches('/').to_string())
}

/// `bridge.account.add {network, phone? | homeserver?, user?, password? | token?, app_token?,
/// accept?}` → `{account}`. What signs in goes to magnup-omni once and is not kept.
fn account_add(app: &App, me: &AuthUser, p: &Value, on: &[&str]) -> R {
    let net = p.get("network").and_then(Value::as_str).filter(|n| ACCOUNT_NETWORKS.contains(n) && on.contains(n)).ok_or_else(|| field("network"))?;
    let secret = |k: &str, max: usize| -> Result<String, ApiError> {
        // Passwords keep their spaces.
        let t = p.get(k).and_then(Value::as_str).unwrap_or("");
        if t.is_empty() || t.chars().count() > max || t.chars().any(char::is_control) {
            return Err(field(k));
        }
        Ok(t.to_string())
    };
    let (name, config, login) = match net {
        "telegram" => {
            let phone: String = need(p, "phone", 32)?.chars().filter(|c| c.is_ascii_digit() || *c == '+').collect();
            if !phone.starts_with('+') || !(8..=16).contains(&phone.len()) {
                return Err(bad(tx!("error.bridge_bad_phone")));
            }
            (phone.clone(), json!({}), json!({"phone": phone}))
        }
        "whatsapp" => {
            if p.get("accept") != Some(&Value::Bool(true)) {
                return Err(bad(tx!("error.bridge_accept_risk")));
            }
            ("WhatsApp".to_string(), json!({}), json!({}))
        }
        "matrix" => {
            let hs = homeserver(app, &need(p, "homeserver", 200)?)?;
            let user = need(p, "user", 200)?;
            (user.clone(), json!({"homeserver": hs}), json!({"user": user, "password": secret("password", 512)?}))
        }
        // The person's own Slack app: a user token and an app-level token (Socket Mode).
        _ => {
            let (t, a) = (need(p, "token", 300)?, need(p, "app_token", 300)?);
            if !t.starts_with("xoxp-") || !a.starts_with("xapp-") {
                return Err(bad(tx!("error.bridge_bad_slack_tokens")));
            }
            ("Slack".to_string(), json!({}), json!({"token": t, "app_token": a}))
        }
    };
    let c = app.db.lock().unwrap();
    let n: i64 = c.query_row_cached("SELECT COUNT(*) FROM br_accounts WHERE user_id = ?1", [me.id], |r| r.get(0))?;
    if n >= MAX_ACCOUNTS {
        return Err(ApiError::new(code::TOO_LARGE, tx!("error.bridge_too_many_accounts", max = MAX_ACCOUNTS)));
    }
    app.bridges.may_try(me.id)?;
    c.execute(
        "INSERT INTO br_accounts (user_id, network, name, config, state, created) VALUES (?1, ?2, ?3, ?4, 'connecting', ?5)",
        params![me.id, net, name, config.to_string(), now_ms()],
    )?;
    let id = c.last_insert_rowid();
    app.bridges.push(json!({"type": "login", "account": id, "network": net, "config": config, "login": login}));
    tell_account(app, &c, me.id, id);
    Ok(json!({"account": account_json(&c, id)?}))
}

/// `bridge.account.answer {account, answer}`: the code or password a step asked for.
fn account_answer(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = i(p, "account")?;
    let a = p.get("answer").and_then(Value::as_str).filter(|a| !a.is_empty() && a.chars().count() <= 512 && !a.chars().any(char::is_control)).ok_or_else(|| field("answer"))?;
    let c = app.db.lock().unwrap();
    let (_, state) = my_account(&c, me.id, id)?;
    if state != "login" {
        return Err(bad(tx!("error.bridge_no_question")));
    }
    app.bridges.may_try(me.id)?;
    c.execute("UPDATE br_accounts SET state = 'connecting', step = NULL WHERE id = ?1", [id])?;
    app.bridges.push(json!({"type": "answer", "account": id, "answer": a}));
    tell_account(app, &c, me.id, id);
    Ok(json!({}))
}

/// `bridge.account.retry {account}`: a WhatsApp code that ran out, or a connection that failed.
fn account_retry(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = i(p, "account")?;
    let c = app.db.lock().unwrap();
    let (net, state) = my_account(&c, me.id, id)?;
    if state == "on" {
        return Ok(json!({}));
    }
    app.bridges.may_try(me.id)?;
    c.execute("UPDATE br_accounts SET state = 'connecting', step = NULL, error = NULL WHERE id = ?1", [id])?;
    app.bridges.push(json!({"type": "retry", "account": id, "network": net}));
    tell_account(app, &c, me.id, id);
    Ok(json!({}))
}

/// `bridge.account.remove {account}`: signs out on the network and deletes everything of it here.
fn account_remove(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = i(p, "account")?;
    let c = app.db.lock().unwrap();
    my_account(&c, me.id, id)?;
    app.bridges.forget(id);
    // Signed out there by what the row's deletion leaves behind (`br_gone`).
    c.execute("DELETE FROM br_accounts WHERE id = ?1", [id])?;
    app.hub.send_user(me.id, &event("bridge.account.removed", json!({"account": id})), None);
    Ok(json!({}))
}

pub(crate) fn account_config(c: &Connection, id: i64) -> rusqlite::Result<Value> {
    let s: String = c.query_row_cached("SELECT config FROM br_accounts WHERE id = ?1", [id], |r| r.get(0))?;
    Ok(serde_json::from_str(&s).unwrap_or_else(|_| json!({})))
}

pub(crate) fn session_of(app: &App, c: &Connection, id: i64) -> Value {
    let s: Option<String> = c.query_row_cached("SELECT session FROM br_accounts WHERE id = ?1", [id], |r| r.get(0)).optional().ok().flatten().flatten();
    opened(app, id, s)
}

/// A sealed session of account `id`, opened.
pub(crate) fn opened(app: &App, id: i64, s: Option<String>) -> Value {
    let Some(s) = s else { return Value::Null };
    crate::support_secrets::key(&app.cfg.data_dir).ok().and_then(|k| crate::support_secrets::open_as(&k, &account_owner(id), &s)).unwrap_or(Value::Null)
}

/// `bridge.rooms` → `{rooms}`: of all my accounts, the latest first.
fn rooms(app: &App, me: &AuthUser) -> R {
    let c = app.db.lock().unwrap();
    let rows: Vec<Value> = c
        .prepare_cached(&format!("SELECT {ROOM_COLS} FROM br_rooms r JOIN br_accounts a ON a.id = r.account_id WHERE a.user_id = ?1 ORDER BY r.last_at IS NULL, r.last_at DESC, r.id LIMIT ?2"))?
        .query_map(params![me.id, MAX_ROOMS], room_from)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(json!({"rooms": rows}))
}

/// `bridge.messages {room, before?: [ts, id]}` → `{messages, more}`, oldest first.
fn messages(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = i(p, "room")?;
    let (bt, bi) = match p.get("before") {
        None | Some(Value::Null) => (i64::MAX, i64::MAX),
        Some(v) => (v[0].as_i64().ok_or_else(|| field("before"))?, v[1].as_i64().ok_or_else(|| field("before"))?),
    };
    let c = app.db.lock().unwrap();
    my_room(&c, me.id, id)?;
    let mut rows: Vec<Value> = c
        .prepare_cached(&format!("SELECT {MSG_COLS} FROM br_messages WHERE room_id = ?1 AND (ts < ?2 OR ts = ?2 AND id < ?3) ORDER BY ts DESC, id DESC LIMIT ?4"))?
        .query_map(params![id, bt, bi, PAGE + 1], msg_from)?
        .collect::<rusqlite::Result<_>>()?;
    let more = rows.len() as i64 > PAGE;
    rows.truncate(PAGE as usize);
    rows.reverse();
    Ok(json!({"messages": rows, "more": more}))
}

/// `bridge.send {room, text}` → `{message}` (`delivery: queued`).
fn send(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = i(p, "room")?;
    let raw = s(p, "text")?;
    let text = clean(raw, MAX_BODY + 1);
    if text.is_empty() {
        return Err(bad(tx!("error.message_empty")));
    }
    if text.chars().count() > MAX_BODY {
        return Err(ApiError::new(code::TOO_LARGE, tx!("error.message_long")));
    }
    // An account that suddenly writes fast is what networks ban.
    if !app.bridges.limits.lock().unwrap().entry(me.id).or_insert_with(|| Bucket::new(1, 10)).take() {
        return Err(ApiError::new(code::RATE_LIMITED, tx!("error.sending_too_fast")));
    }
    let c = app.db.lock().unwrap();
    let (account, _, locked) = my_room(&c, me.id, id)?;
    if locked {
        return Err(bad(tx!("error.bridge_room_encrypted")));
    }
    let (_, state) = my_account(&c, me.id, account)?;
    if state != "on" {
        return Err(ApiError::new(code::CONFLICT, tx!("error.bridge_not_connected")));
    }
    // Who answers has read.
    mark_read(app, &c, id)?;
    let now = now_ms();
    c.execute("INSERT INTO br_messages (room_id, author, mine, body, delivery, ts) VALUES (?1, '', 1, ?2, 'queued', ?3)", params![id, text, now])?;
    let mid = c.last_insert_rowid();
    c.execute("UPDATE br_rooms SET last_at = ?1, last_read = MAX(last_read, ?2) WHERE id = ?3", params![now, mid, id])?;
    let msg = msg_json(&c, mid)?;
    app.hub.send_user(me.id, &event("bridge.msg", json!({"message": msg, "room": room_json(&c, id)?})), None);
    Ok(json!({"message": msg}))
}

/// `bridge.read {room}`: read here, and on the network.
fn read(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = i(p, "room")?;
    let c = app.db.lock().unwrap();
    my_room(&c, me.id, id)?;
    if mark_read(app, &c, id)? {
        app.hub.send_user(me.id, &event("bridge.room", json!({"room": room_json(&c, id)?})), None);
    }
    Ok(json!({}))
}

/// `true` when something was unread; the network is told then.
fn mark_read(app: &App, c: &Connection, id: i64) -> Result<bool, ApiError> {
    let last: Option<(i64, Option<String>)> =
        c.query_row_cached("SELECT id, external_id FROM br_messages WHERE room_id = ?1 AND mine = 0 ORDER BY id DESC LIMIT 1", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
    let Some((m, mext)) = last else { return Ok(false) };
    let n = c.execute("UPDATE br_rooms SET last_read = ?1 WHERE id = ?2 AND last_read < ?1", params![m, id])?;
    if n > 0 {
        let (account, ext): (i64, String) = c.query_row_cached("SELECT account_id, external_id FROM br_rooms WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        app.bridges.push(json!({"type": "read", "account": account, "room": ext, "message": mext}));
    }
    Ok(n > 0)
}

/// `bridge.room.mute {room, muted}`: no notifications from it here.
fn mute(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = i(p, "room")?;
    let on = p.get("muted").and_then(Value::as_bool).ok_or_else(|| field("muted"))?;
    let c = app.db.lock().unwrap();
    my_room(&c, me.id, id)?;
    c.execute("UPDATE br_rooms SET muted = ?1 WHERE id = ?2", params![on, id])?;
    app.hub.send_user(me.id, &event("bridge.room", json!({"room": room_json(&c, id)?})), None);
    Ok(json!({}))
}

// ------------------------------------------------------------------ links

/// `bridge.bot.add {network, token, app_token?}`: a Discord bot's token, or a Slack app's bot
/// token (`xoxb-`) and app-level token (`xapp-`).
fn bot_add(app: &App, me: &AuthUser, p: &Value, on: &[&str]) -> R {
    let net = p.get("network").and_then(Value::as_str).filter(|n| BOT_NETWORKS.contains(n) && on.contains(n)).ok_or_else(|| field("network"))?;
    let token = need(p, "token", 300)?;
    let secrets = if net == "slack" {
        let a = need(p, "app_token", 300)?;
        if !token.starts_with("xoxb-") || !a.starts_with("xapp-") {
            return Err(bad(tx!("error.bridge_bad_slack_tokens")));
        }
        json!({"token": token, "app_token": a})
    } else {
        // Three parts with dots, in the alphabet Discord uses.
        if token.split('.').count() != 3 || token.len() < 50 || !token.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')) {
            return Err(bad(tx!("error.support_bad_token")));
        }
        json!({"token": token})
    };
    let c = app.db.lock().unwrap();
    if perms::base(&c, me.id)? & (perms::MANAGE_CHANNEL | perms::ADMIN) == 0 && !manages_any(&c, me.id)? {
        return Err(ApiError::new(code::FORBIDDEN, tx!("error.bridge_need_channel")));
    }
    let n: i64 = c.query_row_cached("SELECT COUNT(*) FROM br_bots WHERE user_id = ?1", [me.id], |r| r.get(0))?;
    if n >= MAX_BOTS {
        return Err(ApiError::new(code::TOO_LARGE, tx!("error.bridge_too_many_accounts", max = MAX_BOTS)));
    }
    let tx = c.unchecked_transaction()?;
    tx.execute("INSERT INTO br_bots (user_id, network, name, state, secret, created) VALUES (?1, ?2, '', 'connecting', '', ?3)", params![me.id, net, now_ms()])?;
    let id = tx.last_insert_rowid();
    tx.execute("UPDATE br_bots SET secret = ?1 WHERE id = ?2", params![seal(app, &bot_owner(id), &secrets)?, id])?;
    tx.commit()?;
    app.bridges.changed.store(true, std::sync::atomic::Ordering::Relaxed);
    tell_bots(app, &c, me.id);
    Ok(json!({"id": id, "bots": bots_json(&c, me.id)?}))
}

fn manages_any(c: &Connection, me: i64) -> Result<bool, ApiError> {
    Ok(c.query_row_cached("SELECT EXISTS (SELECT 1 FROM members WHERE user_id = ?1 AND role = 'manager')", [me], |r| r.get(0))?)
}

fn my_bot(c: &Connection, me: i64, id: i64) -> Result<(String, Value), ApiError> {
    c.query_row_cached("SELECT network, channels FROM br_bots WHERE id = ?1 AND user_id = ?2", params![id, me], |r| Ok((r.get(0)?, r.get::<_, String>(1)?)))
        .optional()?
        .map(|(n, ch)| (n, serde_json::from_str(&ch).unwrap_or_else(|_| json!([]))))
        .ok_or_else(not_found)
}

fn bot_remove(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = i(p, "bot")?;
    let c = app.db.lock().unwrap();
    my_bot(&c, me.id, id)?;
    let links: Vec<i64> = c.prepare_cached("SELECT id FROM br_links WHERE bot_id = ?1")?.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    for l in links {
        unlink(app, &c, l)?;
    }
    c.execute("DELETE FROM br_bots WHERE id = ?1", [id])?;
    app.bridges.changed.store(true, std::sync::atomic::Ordering::Relaxed);
    tell_bots(app, &c, me.id);
    Ok(json!({"bots": bots_json(&c, me.id)?}))
}

/// `bridge.link.add {bot, channel, external}`: the channel here and one the bot sees there
/// mirror each other from now on.
fn link_add(app: &App, me: &AuthUser, p: &Value) -> R {
    let bot = i(p, "bot")?;
    let (chan, ext) = (s(p, "channel")?, s(p, "external")?);
    let c = app.db.lock().unwrap();
    let (net, seen) = my_bot(&c, me.id, bot)?;
    let there = seen.as_array().into_iter().flatten().find(|x| x["id"] == ext).ok_or_else(|| field("external"))?;
    let ch = db::channel_by_name(&c, chan)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_channel")))?;
    if perms::channel(&c, &ch, me.id)? & perms::MANAGE_CHANNEL == 0 {
        return Err(ApiError::new(code::FORBIDDEN, tx!("error.bridge_need_channel")));
    }
    if ch.kind != "text" {
        return Err(bad(tx!("error.bridge_text_only")));
    }
    if ch.e2ee.is_some() {
        return Err(bad(tx!("error.bridge_e2ee_channel")));
    }
    let n: i64 = c.query_row_cached("SELECT COUNT(*) FROM br_links WHERE bot_id = ?1", [bot], |r| r.get(0))?;
    if n >= MAX_LINKS {
        return Err(ApiError::new(code::TOO_LARGE, tx!("error.bridge_too_many_accounts", max = MAX_LINKS)));
    }
    let taken: bool = c.query_row_cached(
        "SELECT EXISTS (SELECT 1 FROM br_links l JOIN br_bots b ON b.id = l.bot_id WHERE b.network = ?1 AND (l.external_id = ?2 OR l.channel_id = ?3))",
        params![net, ext, ch.id],
        |r| r.get(0),
    )?;
    if taken {
        return Err(ApiError::new(code::CONFLICT, tx!("error.bridge_already_linked")));
    }
    let title = clean(&format!("{}{}", there["group"].as_str().map(|g| format!("{g} · ")).unwrap_or_default(), there["name"].as_str().unwrap_or(ext)), 100);
    let now = now_ms();
    let tx = c.unchecked_transaction()?;
    // Whose messages from there are here: an account of the link's own, a member of the
    // channel, that nobody can sign in to.
    let mut user = None;
    for k in 0..50 {
        let name = if k == 0 { format!("{net}-{}", ch.name.trim_start_matches('#')) } else { format!("{net}-{}-{k}", ch.name.trim_start_matches('#')) };
        let name: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(24).collect();
        let name = if k > 0 && !name.ends_with(&format!("-{k}")) { format!("{net}-kopru-{k}") } else { name };
        if db::user_by_name(&tx, &name)?.is_none() {
            user = Some(db::insert_bot(&tx, &name, if net == "slack" { "Slack" } else { "Discord" }, "webhook", now)?);
            break;
        }
    }
    let user = user.ok_or_else(|| ApiError::new(code::INTERNAL, tx!("error.internal")))?;
    db::add_member(&tx, ch.id, user, "member", now)?;
    tx.execute(
        "INSERT INTO br_links (bot_id, channel_id, external_id, external_name, webhook_user, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![bot, ch.id, ext, title, user, now],
    )?;
    crate::audit::log(&tx, me.id, "bridge.link", Some(&ch.name), json!({"network": net, "with": title}))?;
    tx.commit()?;
    app.bridges.changed.store(true, std::sync::atomic::Ordering::Relaxed);
    tell_bots(app, &c, me.id);
    let bots = bots_json(&c, me.id)?;
    drop(c);
    super::announce_join(app, &ch.name, user);
    Ok(json!({"bots": bots}))
}

/// Ends a link; what was mirrored stays, under its account's name.
fn unlink(app: &App, c: &Connection, id: i64) -> Result<(), ApiError> {
    let row: Option<(i64, i64, String)> =
        c.query_row_cached("SELECT l.webhook_user, l.channel_id, ch.name FROM br_links l JOIN channels ch ON ch.id = l.channel_id WHERE l.id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?;
    c.execute("DELETE FROM br_links WHERE id = ?1", [id])?;
    app.bridges.changed.store(true, std::sync::atomic::Ordering::Relaxed);
    if let Some((user, ch, name)) = row {
        c.execute("DELETE FROM members WHERE user_id = ?1 AND channel_id = ?2", params![user, ch])?;
        let who = db::user_by_id(c, user)?.map(|u| u.username).unwrap_or_default();
        let users = db::member_ids(c, ch)?;
        app.hub.send_users(&users, &event("member.left", json!({"channel": name, "user": who, "reason": "part"})), None);
    }
    Ok(())
}

/// `bridge.link.remove {link}`: its bot's owner, or whoever manages the channel.
fn link_remove(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = i(p, "link")?;
    let c = app.db.lock().unwrap();
    let (owner, ch): (i64, i64) =
        c.query_row_cached("SELECT b.user_id, l.channel_id FROM br_links l JOIN br_bots b ON b.id = l.bot_id WHERE l.id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?.ok_or_else(not_found)?;
    if owner != me.id && ch_perms_id(&c, ch, me.id)? & perms::MANAGE_CHANNEL == 0 {
        return Err(not_found());
    }
    unlink(app, &c, id)?;
    tell_bots(app, &c, owner);
    Ok(json!({"bots": bots_json(&c, me.id)?}))
}

/// `bridge.links {channel}` → `{links: [{id, network, name, by, mine}]}`: what a channel is
/// linked with, for whoever manages it.
fn links(app: &App, me: &AuthUser, p: &Value) -> R {
    let c = app.db.lock().unwrap();
    let ch = db::channel_by_name(&c, s(p, "channel")?)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_channel")))?;
    if perms::channel(&c, &ch, me.id)? & perms::MANAGE_CHANNEL == 0 {
        return Err(ApiError::new(code::FORBIDDEN, tx!("error.bridge_need_channel")));
    }
    let rows: Vec<Value> = c
        .prepare_cached("SELECT l.id, b.network, l.external_name, u.username, b.user_id FROM br_links l JOIN br_bots b ON b.id = l.bot_id JOIN users u ON u.id = b.user_id WHERE l.channel_id = ?1 ORDER BY l.id")?
        .query_map([ch.id], |r| Ok(json!({"id": r.get::<_, i64>(0)?, "network": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?, "by": r.get::<_, String>(3)?, "mine": r.get::<_, i64>(4)? == me.id})))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(json!({"links": rows}))
}

/// The channel is encrypted from now on: nothing of it goes to another network.
pub(crate) fn unlink_channel(app: &App, c: &Connection, channel: i64) -> Result<(), ApiError> {
    let rows: Vec<(i64, i64)> =
        c.prepare_cached("SELECT l.id, b.user_id FROM br_links l JOIN br_bots b ON b.id = l.bot_id WHERE l.channel_id = ?1")?.query_map([channel], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    for (id, owner) in rows {
        unlink(app, c, id)?;
        tell_bots(app, c, owner);
    }
    Ok(())
}

/// Old messages of bridged rooms (every hour): the newest [`KEEP_PER_ROOM`] of each stay.
pub fn prune(c: &Connection) {
    let r = c.execute(
        "DELETE FROM br_messages WHERE id IN (SELECT id FROM (SELECT id, ROW_NUMBER() OVER (PARTITION BY room_id ORDER BY ts DESC, id DESC) AS n FROM br_messages) WHERE n > ?1)",
        [KEEP_PER_ROOM],
    );
    if let Err(e) = r {
        tracing::warn!("köprü mesajları temizlenemedi: {e}");
    }
    let _ = c.execute("DELETE FROM br_gone WHERE created < ?1", [now_ms() - 30 * 86_400_000]);
    let _ = c.execute("DELETE FROM br_link_out WHERE created < ?1", [now_ms() - 86_400_000]);
    let _ = c.execute("DELETE FROM br_link_map WHERE created < ?1", [now_ms() - 30 * 86_400_000]);
}
