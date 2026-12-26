//! Outgoing webhooks of the support centre (5.0 K5e, karar 0062, docs/DESTEK-API.md, PROTOCOL
//! §41 **Webhooks**). A child module of `api::support`.
//!
//! A workspace's admins give an address; what happens in the workspace is sent there as signed
//! JSON. Every event is written to a queue in the database first and sent by a background task,
//! so a slow or broken address never holds up a customer's message, and nothing is lost when
//! the server restarts.
//!
//! Safety, by design:
//! * `https` only. The name must resolve to public addresses, and the connection goes to the
//!   very addresses that were checked (no DNS rebinding); redirects are not followed. The
//!   answer's body is never read, only its status.
//! * Signed: `X-Magnup-Signature: t=<seconds>,v1=<HMAC-SHA256 of "t.body">` with a secret of
//!   256 random bits, shown once, kept sealed (support.key) like the channels' secrets.
//! * Internal notes are never sent. A deleted conversation takes its waiting and kept
//!   deliveries with it.
//! * Bounded: [`MAX_HOOKS`] per workspace, [`MAX_WAITING`] waiting deliveries per address, one
//!   request at a time per address, 10 seconds each. An address that fails for
//!   [`DISABLE_AFTER_MS`] is turned off and its admins see why.

use super::*;
use hmac::{Hmac, Mac};
use std::sync::Arc;

pub const EVENTS: &[&str] =
    &["conversation.created", "conversation.status", "conversation.assigned", "message.created", "csat.answered", "sla.missed", "bot.handoff"];
pub const MAX_HOOKS: i64 = 10;
pub const MAX_WAITING: i64 = 5_000;
const MAX_URL: usize = 500;
/// Waits before the next tries; after the last one the delivery is given up.
const RETRY_S: &[i64] = &[60, 300, 1_800, 7_200, 21_600, 43_200];
pub const DISABLE_AFTER_MS: i64 = 3 * 86_400_000;
const KEEP_MS: i64 = 7 * 86_400_000;
const KEEP_DONE: i64 = 200;
const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
/// Requests going out at the same time, for the whole server.
const PARALLEL: usize = 32;

/// The sending side's state: woken when something is queued, and which addresses are being
/// served right now (one request at a time each).
pub struct State {
    pub wake: tokio::sync::Notify,
    busy: std::sync::Mutex<std::collections::HashSet<i64>>,
    slots: Arc<tokio::sync::Semaphore>,
    /// Rule e-mails per workspace today: (day, count).
    mails: std::sync::Mutex<std::collections::HashMap<i64, (i64, u32)>>,
}

/// Mails a workspace's rules may send a day.
const MAILS_A_DAY: u32 = 200;

impl State {
    pub(super) fn mail_allowed(&self, ws: i64, now: i64) -> bool {
        let day = now / 86_400_000;
        let mut g = self.mails.lock().unwrap();
        let e = g.entry(ws).or_insert((day, 0));
        if e.0 != day {
            *e = (day, 0);
        }
        e.1 += 1;
        e.1 <= MAILS_A_DAY
    }
}

impl Default for State {
    fn default() -> Self {
        State { wake: Default::default(), busy: Default::default(), slots: Arc::new(tokio::sync::Semaphore::new(PARALLEL)), mails: Default::default() }
    }
}

fn random(n: usize) -> String {
    use base64::Engine;
    use rand::RngCore;
    let mut b = vec![0u8; n];
    rand::rng().fill_bytes(&mut b);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

fn owner(id: i64) -> String {
    format!("magnup-support-webhook:{id}")
}

/// An address a webhook may have: https (http only where private hosts are allowed, for
/// tests and closed networks), a host, no user or password, no fragment.
fn check_url(app: &App, v: &Value) -> Result<String, ApiError> {
    let wrong = || bad(tx!("error.support_bad_webhook_url"));
    let s = v.as_str().map(str::trim).filter(|s| !s.is_empty() && s.len() <= MAX_URL && !s.chars().any(|c| c.is_control() || c.is_whitespace())).ok_or_else(wrong)?;
    let mut u = url::Url::parse(s).map_err(|_| wrong())?;
    let open = app.cfg.bots.allow_private_hosts;
    if !(u.scheme() == "https" || open && u.scheme() == "http") || !u.username().is_empty() || u.password().is_some() {
        return Err(wrong());
    }
    let host = u.host_str().ok_or_else(wrong)?.trim_start_matches('[').trim_end_matches(']').to_string();
    // A plain address is told at once; names are checked on every send.
    if !open && host.parse::<std::net::IpAddr>().is_ok_and(crate::api::store::private_ip) {
        return Err(wrong());
    }
    u.set_fragment(None);
    Ok(u.to_string())
}

fn check_events(v: &Value) -> Result<String, ApiError> {
    let wrong = || bad(tx!("error.support_bad_field", key = "events"));
    let a = v.as_array().filter(|a| !a.is_empty() && a.len() <= EVENTS.len()).ok_or_else(wrong)?;
    let mut out: Vec<&str> = Vec::new();
    for e in a {
        let e = e.as_str().filter(|e| EVENTS.contains(e)).ok_or_else(wrong)?;
        if !out.contains(&e) {
            out.push(e);
        }
    }
    Ok(json!(out).to_string())
}

fn rows(c: &Connection, ws: i64) -> Result<Vec<Value>, ApiError> {
    Ok(c.prepare_cached(
        "SELECT id, url, events, enabled, created, last_at, last_status, last_error, failing_since, disabled,
                (SELECT COUNT(*) FROM sp_webhook_queue q WHERE q.webhook_id = w.id AND q.status = 'waiting')
         FROM sp_webhooks w WHERE workspace_id = ?1 ORDER BY id",
    )?
    .query_map([ws], |r| {
        Ok(json!({
            "id": r.get::<_, i64>(0)?, "url": r.get::<_, String>(1)?,
            "events": serde_json::from_str::<Value>(&r.get::<_, String>(2)?).unwrap_or_else(|_| json!([])),
            "enabled": r.get::<_, bool>(3)?, "created": r.get::<_, i64>(4)?,
            "last_at": r.get::<_, Option<i64>>(5)?, "last_status": r.get::<_, Option<i64>>(6)?, "last_error": r.get::<_, Option<String>>(7)?,
            "failing_since": r.get::<_, Option<i64>>(8)?, "disabled": r.get::<_, Option<String>>(9)?, "waiting": r.get::<_, i64>(10)?,
        }))
    })?
    .collect::<rusqlite::Result<_>>()?)
}

fn row(c: &Connection, ws: i64, id: i64) -> Result<Value, ApiError> {
    rows(c, ws)?.into_iter().find(|w| w["id"] == id).ok_or_else(not_found)
}

fn check(c: &Connection, ws: i64, id: i64) -> Result<(), ApiError> {
    c.query_row_cached("SELECT 1 FROM sp_webhooks WHERE id = ?1 AND workspace_id = ?2", params![id, ws], |_| Ok(())).optional()?.ok_or_else(not_found)
}

/// Is `id` a webhook of this workspace? (For the rules' "call a webhook" action.)
pub(super) fn exists(c: &Connection, ws: i64, id: i64) -> bool {
    check(c, ws, id).is_ok()
}

/// The new list, to the workspace's admins (only they see webhooks).
fn told(app: &App, c: &Connection, ws: i64) -> Result<(), ApiError> {
    let list = rows(c, ws)?;
    let admins: Vec<i64> = c
        .prepare_cached("SELECT user_id FROM sp_members WHERE workspace_id = ?1 AND role IN ('admin', 'owner')")?
        .query_map([ws], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    app.hub.send_users(&admins, &event("support.webhooks", json!({"ws": ws, "webhooks": list})), None);
    Ok(())
}

/// `support.webhook.list {ws}` → `{webhooks, events}` (admins).
pub(super) fn list(app: &App, me: &AuthUser, p: &Value) -> R {
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    Ok(json!({"webhooks": rows(&c, ws.id)?, "events": EVENTS}))
}

/// `support.webhook.create {ws, url, events}` → `{webhook, secret}` (the secret only now).
pub(super) fn create(app: &App, me: &AuthUser, p: &Value) -> R {
    let url = check_url(app, &p["url"])?;
    let events = check_events(&p["events"])?;
    let key = support_key(app)?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    let n: i64 = c.query_row_cached("SELECT COUNT(*) FROM sp_webhooks WHERE workspace_id = ?1", [ws.id], |r| r.get(0))?;
    if n >= MAX_HOOKS {
        return Err(ApiError::new(code::TOO_LARGE, tx!("error.support_too_many_webhooks", max = MAX_HOOKS)));
    }
    let secret = format!("whsec_{}", random(32));
    let tx = c.unchecked_transaction()?;
    tx.execute("INSERT INTO sp_webhooks (workspace_id, url, events, secret, created) VALUES (?1, ?2, ?3, '', ?4)", params![ws.id, url, events, now_ms()])?;
    let id = tx.last_insert_rowid();
    tx.execute("UPDATE sp_webhooks SET secret = ?1 WHERE id = ?2", params![crate::support_secrets::seal_as(&key, &owner(id), &json!(secret)), id])?;
    audit(&tx, ws.id, me.id, "webhook.create", json!({"webhook": id, "url": url}))?;
    tx.commit()?;
    told(app, &c, ws.id)?;
    Ok(json!({"webhook": row(&c, ws.id, id)?, "secret": secret}))
}

/// `support.webhook.update {ws, webhook, url?, events?, enabled?, new_secret?: true}` →
/// `{webhook, secret?}`. Turning it on again clears why it was turned off.
pub(super) fn update(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = id_of(p, "webhook")?;
    let url = p.get("url").map(|u| check_url(app, u)).transpose()?;
    let events = p.get("events").map(check_events).transpose()?;
    let enabled = p.get("enabled").map(|v| v.as_bool().ok_or_else(|| bad(tx!("error.support_bad_field", key = "enabled")))).transpose()?;
    let secret = (p.get("new_secret") == Some(&Value::Bool(true))).then(|| format!("whsec_{}", random(32)));
    let key = support_key(app)?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    check(&c, ws.id, id)?;
    let tx = c.unchecked_transaction()?;
    if let Some(u) = &url {
        // What waits was meant for the old address: it stays here.
        tx.execute(
            "UPDATE sp_webhook_queue SET status = 'failed', error = 'address changed', done_at = ?2
             WHERE webhook_id = ?1 AND status = 'waiting' AND (SELECT url FROM sp_webhooks WHERE id = ?1) <> ?3",
            params![id, now_ms(), u],
        )?;
        tx.execute("UPDATE sp_webhooks SET url = ?1, failing_since = NULL WHERE id = ?2", params![u, id])?;
    }
    if let Some(e) = &events {
        tx.execute("UPDATE sp_webhooks SET events = ?1 WHERE id = ?2", params![e, id])?;
    }
    if let Some(on) = enabled {
        tx.execute("UPDATE sp_webhooks SET enabled = ?1, disabled = NULL, failing_since = NULL WHERE id = ?2", params![on, id])?;
    }
    if let Some(s) = &secret {
        tx.execute("UPDATE sp_webhooks SET secret = ?1 WHERE id = ?2", params![crate::support_secrets::seal_as(&key, &owner(id), &json!(s)), id])?;
    }
    audit(&tx, ws.id, me.id, "webhook.update", json!({"webhook": id, "url": url, "enabled": enabled, "new_secret": secret.is_some()}))?;
    tx.commit()?;
    told(app, &c, ws.id)?;
    app.support_hooks.wake.notify_one();
    let mut out = json!({"webhook": row(&c, ws.id, id)?});
    if let Some(s) = secret {
        out["secret"] = json!(s);
    }
    Ok(out)
}

/// `support.webhook.delete {ws, webhook}`.
pub(super) fn delete(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = id_of(p, "webhook")?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    let url = row(&c, ws.id, id)?["url"].clone();
    c.execute("DELETE FROM sp_webhooks WHERE id = ?1 AND workspace_id = ?2", params![id, ws.id])?;
    audit(&c, ws.id, me.id, "webhook.delete", json!({"webhook": id, "url": url}))?;
    told(app, &c, ws.id)?;
    Ok(json!({}))
}

/// `support.webhook.test {ws, webhook}`: queues a `ping`.
pub(super) fn test(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = id_of(p, "webhook")?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    if row(&c, ws.id, id)?["enabled"] != true {
        return Err(bad(tx!("error.support_webhook_off")));
    }
    let d = put(&c, ws.id, id, None, "ping", &json!({}))?;
    app.support_hooks.wake.notify_one();
    Ok(json!({"delivery": d}))
}

/// `support.webhook.deliveries {ws, webhook}` → the newest 50, without their bodies.
pub(super) fn deliveries(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = id_of(p, "webhook")?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    check(&c, ws.id, id)?;
    let list: Vec<Value> = c
        .prepare_cached("SELECT id, event, conversation_id, created, status, attempts, http_status, error, next_at, done_at FROM sp_webhook_queue WHERE webhook_id = ?1 ORDER BY id DESC LIMIT 50")?
        .query_map([id], |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?, "event": r.get::<_, String>(1)?, "conversation": r.get::<_, Option<i64>>(2)?, "created": r.get::<_, i64>(3)?,
                "status": r.get::<_, String>(4)?, "attempts": r.get::<_, i64>(5)?, "http_status": r.get::<_, Option<i64>>(6)?,
                "error": r.get::<_, Option<String>>(7)?, "next_at": r.get::<_, Option<i64>>(8)?, "done_at": r.get::<_, Option<i64>>(9)?,
            }))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(json!({"deliveries": list}))
}

/// `support.webhook.resend {ws, webhook, delivery}`: sends a kept delivery again, now.
pub(super) fn resend(app: &App, me: &AuthUser, p: &Value) -> R {
    let (id, d) = (id_of(p, "webhook")?, id_of(p, "delivery")?);
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    if row(&c, ws.id, id)?["enabled"] != true {
        return Err(bad(tx!("error.support_webhook_off")));
    }
    let n = c.execute(
        "UPDATE sp_webhook_queue SET status = 'waiting', attempts = 0, next_at = ?1, done_at = NULL, error = NULL, http_status = NULL WHERE id = ?2 AND webhook_id = ?3",
        params![now_ms(), d, id],
    )?;
    if n == 0 {
        return Err(not_found());
    }
    app.support_hooks.wake.notify_one();
    Ok(json!({}))
}

// ------------------------------------------------------------------ queueing

/// Writes one delivery. The body is fixed now: every try sends the same bytes.
fn put(c: &Connection, ws: i64, hook: i64, conv: Option<i64>, event: &str, data: &Value) -> rusqlite::Result<Option<i64>> {
    let waiting: i64 = c.query_row_cached("SELECT COUNT(*) FROM sp_webhook_queue WHERE webhook_id = ?1 AND status = 'waiting'", [hook], |r| r.get(0))?;
    if waiting >= MAX_WAITING {
        tracing::warn!(ws, hook, "support webhook: too many waiting deliveries, event dropped");
        return Ok(None);
    }
    let name: String = c.query_row_cached("SELECT name FROM sp_workspaces WHERE id = ?1", [ws], |r| r.get(0))?;
    let now = now_ms();
    let body = json!({"id": format!("evt_{}", random(16)), "event": event, "created": now, "workspace": {"id": ws, "name": name}, "data": data});
    c.prepare_cached("INSERT INTO sp_webhook_queue (webhook_id, conversation_id, event, body, created, next_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)")?
        .execute(params![hook, conv, event, body.to_string(), now])?;
    Ok(Some(c.last_insert_rowid()))
}

/// The conversation as webhooks and the API show it: with the customer's id on the channel,
/// so an integration knows whom a reply is for.
pub(super) fn conv_out(c: &Connection, ws: i64, conv: i64) -> Result<Value, ApiError> {
    let mut v = conv_row(c, ws, conv)?;
    let ext: Option<String> = c
        .query_row_cached(
            "SELECT COALESCE((SELECT sender FROM sp_conversations WHERE id = ?3), (SELECT external_id FROM sp_contact_ids WHERE contact_id = ?1 AND inbox_id = ?2 ORDER BY id LIMIT 1))",
            params![v["contact"]["id"].as_i64(), v["inbox"].as_i64(), conv],
            |r| r.get(0),
        )
        .optional()?;
    v["contact"]["external_id"] = json!(ext);
    Ok(v)
}

/// Queues `event` for every webhook of the workspace that asked for it. Never fails its
/// caller. `more` joins the conversation in `data`.
pub(super) fn emit(app: &App, c: &Connection, ws: i64, conv: i64, event: &str, more: Value) {
    let r = (|| -> Result<bool, ApiError> {
        let hooks: Vec<i64> = c
            .prepare_cached("SELECT id FROM sp_webhooks WHERE workspace_id = ?1 AND enabled = 1 AND EXISTS (SELECT 1 FROM json_each(events) WHERE value = ?2)")?
            .query_map(params![ws, event], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        if hooks.is_empty() {
            return Ok(false);
        }
        let mut data = more;
        data["conversation"] = conv_out(c, ws, conv)?;
        for h in hooks {
            put(c, ws, h, Some(conv), event, &data)?;
        }
        Ok(true)
    })();
    match r {
        Ok(true) => app.support_hooks.wake.notify_one(),
        Ok(false) => {}
        Err(e) => tracing::warn!(ws, conv, "support webhook {event}: {}", e.msg),
    }
}

/// Every new line of a conversation passes here (`send_msg_event`): messages to and from the
/// customer, and what the system lines say. Notes stay inside.
pub(super) fn on_line(app: &App, c: &Connection, ws: i64, msg: &Value) {
    let Some(conv) = msg["conversation"].as_i64() else { return };
    match msg["kind"].as_str() {
        Some("in" | "out") => {
            let mut m = msg.clone();
            crate::support_files::with_base(&mut m["files"], &app.public_url());
            emit(app, c, ws, conv, "message.created", json!({"message": m}))
        }
        Some("system") => {
            let what: Value = msg["text"].as_str().and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default();
            match what["event"].as_str() {
                Some("status") => emit(app, c, ws, conv, "conversation.status", json!({"status": what["status"], "by": what["by"], "rule": what["rule"]})),
                Some("assigned") => emit(app, c, ws, conv, "conversation.assigned", json!({"user": what["user"], "team": what["team"], "by": what["by"], "rule": what["rule"]})),
                Some("csat") => emit(app, c, ws, conv, "csat.answered", json!({"rating": what["rating"], "comment": what["comment"]})),
                Some("bot_handoff") => emit(app, c, ws, conv, "bot.handoff", json!({"why": what["why"]})),
                _ => {}
            }
        }
        _ => {}
    }
}

/// A rule's "call a webhook" action: to that one webhook, whatever it subscribed to.
pub(super) fn from_rule(app: &App, c: &Connection, ws: i64, conv: i64, hook: i64, rule: &str) -> Result<Option<&'static str>, ApiError> {
    let on: Option<bool> = c.query_row_cached("SELECT enabled FROM sp_webhooks WHERE id = ?1 AND workspace_id = ?2", params![hook, ws], |r| r.get(0)).optional()?;
    match on {
        None => Ok(Some("no_webhook")),
        Some(false) => Ok(Some("webhook_off")),
        Some(true) => {
            put(c, ws, hook, Some(conv), "rule", &json!({"rule": rule, "conversation": conv_out(c, ws, conv)?}))?;
            app.support_hooks.wake.notify_one();
            Ok(None)
        }
    }
}

// ------------------------------------------------------------------ sending

/// `t=<seconds>,v1=<hex HMAC-SHA256(secret, "<seconds>.<body>")>`.
pub fn signature(secret: &str, at_s: i64, body: &str) -> String {
    let mut m = <Hmac<sha2::Sha256> as Mac>::new_from_slice(secret.as_bytes()).expect("HMAC takes any key");
    m.update(format!("{at_s}.").as_bytes());
    m.update(body.as_bytes());
    let hex: String = m.finalize().into_bytes().iter().map(|b| format!("{b:02x}")).collect();
    format!("t={at_s},v1={hex}")
}

struct Due {
    id: i64,
    event: String,
    body: String,
    attempts: i64,
}

fn next_due(app: &App, hook: i64) -> Option<(String, String, Due)> {
    let c = app.db.lock().unwrap();
    c.query_row_cached(
        "SELECT w.url, w.secret, q.id, q.event, q.body, q.attempts FROM sp_webhook_queue q JOIN sp_webhooks w ON w.id = q.webhook_id
         WHERE q.webhook_id = ?1 AND q.status = 'waiting' AND q.next_at <= ?2 AND w.enabled = 1 ORDER BY q.next_at, q.id LIMIT 1",
        params![hook, now_ms()],
        |r| Ok((r.get(0)?, r.get(1)?, Due { id: r.get(2)?, event: r.get(3)?, body: r.get(4)?, attempts: r.get(5)? })),
    )
    .optional()
    .ok()
    .flatten()
}

/// One try. `Ok(status)` whatever the address answered; `Err` when there was no answer.
async fn post(app: &App, url: &str, secret: &str, d: &Due) -> Result<u16, &'static str> {
    let client = if app.cfg.bots.allow_private_hosts {
        reqwest::Client::builder().timeout(TIMEOUT).redirect(reqwest::redirect::Policy::none()).build().map_err(|_| "client")?
    } else {
        // The name lookup counts against the same ten seconds.
        tokio::time::timeout(TIMEOUT, crate::api::store::public_client(url, TIMEOUT)).await.map_err(|_| "timeout")?.map_err(|_| "address")?
    };
    let r = client
        .post(url)
        .header("content-type", "application/json; charset=utf-8")
        .header("user-agent", concat!("magnupd/", env!("CARGO_PKG_VERSION"), " (webhooks)"))
        .header("x-magnup-event", &d.event)
        .header("x-magnup-delivery", d.id.to_string())
        .header("x-magnup-signature", signature(secret, now_ms() / 1000, &d.body))
        .body(d.body.clone())
        .send()
        .await;
    match r {
        Ok(r) => Ok(r.status().as_u16()),
        Err(e) if e.is_timeout() => Err("timeout"),
        Err(e) if e.is_connect() => Err("connect"),
        Err(_) => Err("request"),
    }
}

/// Writes down how a try went; turns the webhook off when it is gone (410) or has failed for
/// [`DISABLE_AFTER_MS`].
fn record(app: &App, hook: i64, d: &Due, r: Result<u16, &'static str>) -> rusqlite::Result<()> {
    let now = now_ms();
    let ok = matches!(r, Ok(s) if (200..300).contains(&s));
    let (status, error) = match r {
        Ok(s) => (Some(s as i64), (!ok).then(|| "status".to_string())),
        Err(e) => (None, Some(e.to_string())),
    };
    let c = app.db.lock().unwrap();
    let Some((ws, since)) = c.query_row_cached("SELECT workspace_id, failing_since FROM sp_webhooks WHERE id = ?1", [hook], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?))).optional()? else {
        return Ok(()); // deleted meanwhile
    };
    let tx = c.unchecked_transaction()?;
    let tries = d.attempts + 1;
    let wait = if ok { None } else { RETRY_S.get(d.attempts as usize) };
    let (state, next) = match (ok, wait) {
        (true, _) => ("sent", None),
        (false, Some(s)) => ("waiting", Some(now + s * 1000)),
        (false, None) => ("failed", None),
    };
    tx.execute(
        "UPDATE sp_webhook_queue SET status = ?1, attempts = ?2, http_status = ?3, error = ?4, next_at = ?5, done_at = ?6 WHERE id = ?7",
        params![state, tries, status, error, next, (state != "waiting").then_some(now), d.id],
    )?;
    let since = if ok { None } else { Some(since.unwrap_or(now)) };
    let off = match (status, since) {
        (Some(410), _) => Some("gone"),
        (_, Some(s)) if now - s >= DISABLE_AFTER_MS => Some("failing"),
        _ => None,
    };
    let was: (Option<i64>, Option<String>) = tx.query_row_cached("SELECT last_status, last_error FROM sp_webhooks WHERE id = ?1", [hook], |r| Ok((r.get(0)?, r.get(1)?)))?;
    tx.execute(
        "UPDATE sp_webhooks SET last_at = ?1, last_status = ?2, last_error = ?3, failing_since = ?4, enabled = CASE WHEN ?5 IS NULL THEN enabled ELSE 0 END,
                disabled = COALESCE(?5, disabled) WHERE id = ?6",
        params![now, status, error, since, off, hook],
    )?;
    if let Some(why) = off {
        tx.execute("INSERT INTO sp_audit (workspace_id, actor_id, action, detail, created) VALUES (?1, NULL, 'webhook.disabled', ?2, ?3)", params![ws, json!({"webhook": hook, "why": why}).to_string(), now])?;
    }
    // Kept a while for "deliveries" and "send again": the newest, and not for long (they
    // hold customers' messages).
    tx.execute(
        "DELETE FROM sp_webhook_queue WHERE webhook_id = ?1 AND status <> 'waiting'
           AND (done_at < ?2 OR id <= (SELECT id FROM sp_webhook_queue WHERE webhook_id = ?1 AND status <> 'waiting' ORDER BY id DESC LIMIT 1 OFFSET ?3))",
        params![hook, now - KEEP_MS, KEEP_DONE],
    )?;
    tx.commit()?;
    // The admins' list changes when the result does, not on every delivery.
    if off.is_some() || was != (status, error) {
        let _ = told(app, &c, ws);
    }
    Ok(())
}

fn due_hooks(app: &App) -> Vec<i64> {
    let c = app.db.lock().unwrap();
    let r = c
        .prepare_cached("SELECT DISTINCT q.webhook_id FROM sp_webhook_queue q JOIN sp_webhooks w ON w.id = q.webhook_id WHERE q.status = 'waiting' AND q.next_at <= ?1 AND w.enabled = 1")
        .and_then(|mut st| st.query_map([now_ms()], |r| r.get(0))?.collect::<rusqlite::Result<Vec<i64>>>());
    r.unwrap_or_default()
}

/// Sends what one webhook has due, oldest first, one at a time.
async fn serve_hook(app: Arc<App>, hook: i64) {
    let Ok(_slot) = app.support_hooks.slots.clone().acquire_owned().await else { return };
    let key = match crate::support_secrets::key(&app.cfg.data_dir) {
        Ok(k) => k,
        Err(e) => return tracing::error!("support.key: {e}"),
    };
    while let Some((url, sealed, d)) = next_due(&app, hook) {
        let secret = crate::support_secrets::open_as(&key, &owner(hook), &sealed).and_then(|v| v.as_str().map(str::to_string));
        let r = match secret {
            Some(s) => post(&app, &url, &s, &d).await,
            None => Err("secret"),
        };
        if let Err(e) = record(&app, hook, &d, r) {
            // Not written down: stop, or the same one would be sent in a circle.
            return tracing::error!(hook, "support webhook: {e}");
        }
    }
}

/// Sends everything that is due and returns when it is done (each address on its own, so a
/// slow one holds up only itself).
pub async fn deliver_due(app: &Arc<App>) {
    let mut set = tokio::task::JoinSet::new();
    for hook in due_hooks(app) {
        if !app.support_hooks.busy.lock().unwrap().insert(hook) {
            continue;
        }
        let app = app.clone();
        set.spawn(async move {
            serve_hook(app.clone(), hook).await;
            app.support_hooks.busy.lock().unwrap().remove(&hook);
            // Something queued just as this one was finishing found it busy: look again.
            if next_due(&app, hook).is_some() {
                app.support_hooks.wake.notify_one();
            }
        });
    }
    while set.join_next().await.is_some() {}
}

/// Deliveries hold customers' messages: none is kept longer than [`KEEP_MS`], also those of a
/// webhook that is off or no longer used.
pub fn tidy(app: &App, now: i64) {
    let c = app.db.lock().unwrap();
    if let Err(e) = c.execute("DELETE FROM sp_webhook_queue WHERE created < ?1", [now - KEEP_MS]) {
        tracing::warn!("support webhooks: {e}");
    }
}

/// The background task: whenever something is queued, and every 15 seconds for retries.
pub async fn run(app: Arc<App>) {
    let mut tidied = 0;
    loop {
        let _ = tokio::time::timeout(std::time::Duration::from_secs(15), app.support_hooks.wake.notified()).await;
        if now_ms() - tidied > 3_600_000 {
            tidied = now_ms();
            tidy(&app, tidied);
        }
        let a = app.clone();
        tokio::spawn(async move { deliver_due(&a).await });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signatures() {
        // Checked against: printf '1700000000.{"a":1}' | openssl dgst -sha256 -hmac whsec_test
        assert_eq!(signature("whsec_test", 1_700_000_000, "{\"a\":1}"), format!("t=1700000000,v1={}", EXPECTED));
        assert_ne!(signature("whsec_test", 1_700_000_001, "{\"a\":1}"), signature("whsec_test", 1_700_000_000, "{\"a\":1}"));
    }
    const EXPECTED: &str = "38877139021993b830af32feea6e18a8da83eb2f6e49ee50bd9e4cf4ca4d3789";
}
