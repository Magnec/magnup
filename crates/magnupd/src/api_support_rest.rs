//! The support centre's public API (5.0 K5e, karar 0062, docs/DESTEK-API.md): a workspace's own
//! systems read conversations, answer, assign and label over plain HTTPS and JSON, and bring
//! customers' messages from a channel of their own (`api` inboxes). A child module of
//! `api::support`: every request ends in the same functions the apps' calls do, so the same
//! role checks and workspace walls hold.
//!
//! Safety, by design:
//! * A key is 256 random bits, shown once, kept only as its SHA-256. It belongs to one
//!   workspace and acts as the member who made it, with the role they have *now*: demoted,
//!   suspended or gone from the workspace, their keys stop with them.
//! * A `read` key only reads. No key reaches members' roles, channels' settings, webhooks or
//!   other keys: those stay in the app.
//! * Internal notes are never read out through a key (an integration may be the customer's own
//!   view); a `write` key may add one.
//! * What is written through a key says so (`via`: the key's name).
//! * [`RATE`] requests a second per key, 64 KB a request.

use super::*;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, State as St};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Json;
use std::collections::HashMap;
use std::sync::Arc;

pub const MAX_KEYS: i64 = 20;
const PREFIX: &str = "mgk_";
const RATE: u32 = 10;
const BURST: u32 = 60;
const MAX_REQUEST: usize = 64 * 1024;
const MAX_DAYS: i64 = 3_650;

#[derive(Default)]
pub struct State {
    limits: std::sync::Mutex<HashMap<i64, Bucket>>,
}

impl State {
    fn allowed(&self, key: i64) -> bool {
        let mut g = self.limits.lock().unwrap();
        if g.len() > 10_000 {
            g.clear();
        }
        g.entry(key).or_insert_with(|| Bucket::new(RATE, BURST)).take()
    }
}

// ------------------------------------------------------------------ keys (the app's side)

fn key_rows(c: &Connection, ws: i64) -> Result<Vec<Value>, ApiError> {
    Ok(c.prepare_cached(
        "SELECT k.id, k.name, k.access, k.hint, u.username, k.expires, k.last_used, k.created FROM sp_api_keys k JOIN users u ON u.id = k.user_id
         WHERE k.workspace_id = ?1 ORDER BY k.id",
    )?
    .query_map([ws], |r| {
        Ok(json!({
            "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "access": r.get::<_, String>(2)?, "hint": r.get::<_, String>(3)?,
            "user": r.get::<_, String>(4)?, "expires": r.get::<_, Option<i64>>(5)?, "last_used": r.get::<_, Option<i64>>(6)?, "created": r.get::<_, i64>(7)?,
        }))
    })?
    .collect::<rusqlite::Result<_>>()?)
}

/// `support.key.list {ws}` → `{keys}` (admins).
pub(super) fn key_list(app: &App, me: &AuthUser, p: &Value) -> R {
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    Ok(json!({"keys": key_rows(&c, ws.id)?}))
}

/// `support.key.create {ws, name, access: read | write, days?}` → `{keys, token}` (the token
/// only now).
pub(super) fn key_create(app: &App, me: &AuthUser, p: &Value) -> R {
    let nm = name(p, "name")?;
    let field = |key: &str| bad(tx!("error.support_bad_field", key = key));
    let acc = p.get("access").and_then(Value::as_str).filter(|a| matches!(*a, "read" | "write")).ok_or_else(|| field("access"))?;
    let expires = match p.get("days") {
        None | Some(Value::Null) => None,
        Some(d) => Some(now_ms() + d.as_i64().filter(|d| (1..=MAX_DAYS).contains(d)).ok_or_else(|| field("days"))? * 86_400_000),
    };
    let token = format!("{PREFIX}{}", util::new_token());
    let hint: String = token.chars().skip(token.len() - 4).collect();
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    let n: i64 = c.query_row_cached("SELECT COUNT(*) FROM sp_api_keys WHERE workspace_id = ?1", [ws.id], |r| r.get(0))?;
    if n >= MAX_KEYS {
        return Err(ApiError::new(code::TOO_LARGE, tx!("error.support_too_many_keys", max = MAX_KEYS)));
    }
    let tx = c.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO sp_api_keys (workspace_id, user_id, name, access, token_hash, hint, expires, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![ws.id, me.id, nm, acc, util::sha256_hex(&token), hint, expires, now_ms()],
    )?;
    let id = tx.last_insert_rowid();
    audit(&tx, ws.id, me.id, "key.create", json!({"key": id, "name": nm, "access": acc, "expires": expires}))?;
    tx.commit()?;
    Ok(json!({"keys": key_rows(&c, ws.id)?, "token": token}))
}

/// `support.key.delete {ws, key}` → `{keys}`: the key stops at once.
pub(super) fn key_delete(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = id_of(p, "key")?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    let nm: String = c.query_row_cached("SELECT name FROM sp_api_keys WHERE id = ?1 AND workspace_id = ?2", params![id, ws.id], |r| r.get(0)).optional()?.ok_or_else(not_found)?;
    let tx = c.unchecked_transaction()?;
    tx.execute("DELETE FROM sp_api_keys WHERE id = ?1 AND workspace_id = ?2", params![id, ws.id])?;
    audit(&tx, ws.id, me.id, "key.delete", json!({"key": id, "name": nm}))?;
    tx.commit()?;
    Ok(json!({"keys": key_rows(&c, ws.id)?}))
}

// ------------------------------------------------------------------ requests

fn fail(status: StatusCode, code: &str, msg: impl AsRef<str>) -> Response {
    (status, Json(json!({"error": {"code": code, "message": msg.as_ref()}}))).into_response()
}

fn answer(r: R) -> Response {
    match r {
        // Customers' data: nothing on the way may keep it.
        Ok(v) => ([("cache-control", "no-store")], Json(v)).into_response(),
        Err(e) => {
            let st = match e.code {
                code::UNAUTHORIZED => StatusCode::UNAUTHORIZED,
                code::FORBIDDEN => StatusCode::FORBIDDEN,
                code::NOT_FOUND => StatusCode::NOT_FOUND,
                code::CONFLICT => StatusCode::CONFLICT,
                code::TOO_LARGE => StatusCode::PAYLOAD_TOO_LARGE,
                code::RATE_LIMITED => StatusCode::TOO_MANY_REQUESTS,
                code::INTERNAL => StatusCode::INTERNAL_SERVER_ERROR,
                _ => StatusCode::BAD_REQUEST,
            };
            fail(st, e.code, &e.msg)
        }
    }
}

/// Who calls: the key, its workspace, and the member it acts as.
struct Caller {
    key: i64,
    name: String,
    ws: i64,
    me: AuthUser,
}

#[allow(clippy::result_large_err)]
fn caller(app: &App, h: &HeaderMap, write: bool) -> Result<Caller, Response> {
    let no = || fail(StatusCode::UNAUTHORIZED, "unauthorized", tx!("error.support_bad_key"));
    if !app.cfg.support.enabled {
        return Err(fail(StatusCode::NOT_FOUND, "not_found", tx!("error.support_disabled")));
    }
    let token = h.get("authorization").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).map(str::trim);
    let token = token.filter(|t| t.starts_with(PREFIX) && t.len() < 100).ok_or_else(no)?;
    let now = now_ms();
    let c = app.db.lock().unwrap();
    let row = c
        .query_row_cached(
            "SELECT id, workspace_id, user_id, name, access, last_used FROM sp_api_keys WHERE token_hash = ?1 AND (expires IS NULL OR expires > ?2)",
            params![util::sha256_hex(token), now],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?, r.get::<_, Option<i64>>(5)?)),
        )
        .optional();
    let Ok(Some((key, ws, user, name, acc, used))) = row else { return Err(no()) };
    let person = db::user_by_id(&c, user).ok().flatten().filter(|u| u.kind == "user" && u.verified);
    let Some(u) = person.filter(|u| db::active_suspension(&c, u.id, now).is_ok_and(|s| s.is_none())) else { return Err(no()) };
    if !app.support_api.allowed(key) {
        let mut r = fail(StatusCode::TOO_MANY_REQUESTS, "rate_limited", tx!("hook.err.rate"));
        r.headers_mut().insert("retry-after", axum::http::HeaderValue::from_static("1"));
        return Err(r);
    }
    if write && acc != "write" {
        return Err(fail(StatusCode::FORBIDDEN, "forbidden", tx!("error.support_key_read_only")));
    }
    // "Last used" to the minute: not a write for every request.
    if used.is_none_or(|t| now - t > 60_000) {
        let _ = c.execute("UPDATE sp_api_keys SET last_used = ?1 WHERE id = ?2", params![now, key]);
    }
    Ok(Caller { key, name, ws, me: AuthUser { id: u.id, username: u.username } })
}

/// The JSON object a request carries (nothing: an empty one), without server-text markers.
fn object(body: &Bytes) -> Result<Value, ApiError> {
    if body.is_empty() {
        return Ok(json!({}));
    }
    let mut v: Value = serde_json::from_slice(body).ok().filter(Value::is_object).ok_or_else(|| bad(tx!("error.support_bad_json")))?;
    crate::i18n::sanitize_value(&mut v);
    Ok(v)
}

/// Query parameters as the calls take them: whole numbers as numbers, `before=a,b` as a pair.
fn from_query(q: HashMap<String, String>, allowed: &[&str]) -> Result<Value, ApiError> {
    let mut out = serde_json::Map::new();
    for (k, v) in q {
        if !allowed.contains(&k.as_str()) {
            return Err(bad(tx!("error.support_bad_field", key = crate::i18n::sanitize(&k))));
        }
        let wrong = || bad(tx!("error.support_bad_field", key = k));
        let val = match k.as_str() {
            "team" | "inbox" => json!(v.parse::<i64>().map_err(|_| wrong())?),
            "before" => match v.split_once(',') {
                Some((a, b)) => json!([a.parse::<i64>().map_err(|_| wrong())?, b.parse::<i64>().map_err(|_| wrong())?]),
                None => json!(v.parse::<i64>().map_err(|_| wrong())?),
            },
            _ => json!(crate::i18n::sanitize(&v)),
        };
        out.insert(k, val);
    }
    Ok(Value::Object(out))
}

type Q = Query<HashMap<String, String>>;
type S = St<Arc<App>>;

/// Runs a call on a thread that may wait for the database.
async fn call(app: Arc<App>, h: HeaderMap, write: bool, f: impl FnOnce(&App, &Caller) -> R + Send + 'static) -> Response {
    let r = tokio::task::spawn_blocking(move || match caller(&app, &h, write) {
        Ok(who) => answer(f(&app, &who)),
        Err(r) => r,
    })
    .await;
    r.unwrap_or_else(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, "internal", tx!("error.internal")))
}

/// `p` for this key's workspace; `more` overrides what the request said (ids of the path).
fn with(who: &Caller, mut p: Value, more: Value) -> Value {
    for (k, v) in more.as_object().into_iter().flatten() {
        p[k] = v.clone();
    }
    p["ws"] = json!(who.ws);
    p
}

/// A conversation as the API and webhooks show it: without what is only about the caller.
fn shown(app: &App, who: &Caller, id: i64) -> R {
    let c = app.db.lock().unwrap();
    let ws = access(&c, who.me.id, &json!({"ws": who.ws}), Role::Viewer)?;
    conv_of(&c, &ws, id)?;
    Ok(json!({"conversation": hooks::conv_out(&c, who.ws, id)?}))
}

pub fn router() -> axum::Router<Arc<App>> {
    axum::Router::new()
        .route("/api/support/v1/me", get(me))
        .route("/api/support/v1/inboxes", get(inboxes))
        .route("/api/support/v1/inboxes/{id}/messages", post(incoming))
        .route("/api/support/v1/members", get(members))
        .route("/api/support/v1/teams", get(teams))
        .route("/api/support/v1/contacts", get(contacts).post(contact_new))
        .route("/api/support/v1/contacts/{id}", get(contact).patch(contact_edit))
        .route("/api/support/v1/conversations", get(convs))
        .route("/api/support/v1/conversations/{id}", get(conv))
        .route("/api/support/v1/conversations/{id}/messages", get(messages).post(reply))
        .route("/api/support/v1/conversations/{id}/assign", post(assign))
        .route("/api/support/v1/conversations/{id}/status", post(status))
        .route("/api/support/v1/conversations/{id}/priority", post(priority))
        .route("/api/support/v1/conversations/{id}/labels", post(labels))
        .route("/api/support/v1/messages/{id}/delivery", post(delivery))
        .layer(DefaultBodyLimit::max(MAX_REQUEST))
        .route("/api/support/v1/files", post(file_new).layer(DefaultBodyLimit::max(crate::support_files::MAX_CHANNEL + 1024)))
}

async fn me(St(app): S, h: HeaderMap) -> Response {
    call(app, h, false, |app, who| {
        let c = app.db.lock().unwrap();
        let ws = access(&c, who.me.id, &json!({"ws": who.ws}), Role::Viewer)?;
        let (name, acc): (String, String) = c.query_row_cached(
            "SELECT w.name, k.access FROM sp_api_keys k JOIN sp_workspaces w ON w.id = k.workspace_id WHERE k.id = ?1",
            [who.key],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok(json!({"workspace": {"id": who.ws, "name": name}, "key": who.name, "access": acc, "user": who.me.username, "role": ws.role.as_str()}))
    })
    .await
}

async fn inboxes(St(app): S, h: HeaderMap) -> Response {
    call(app, h, false, |app, who| {
        let c = app.db.lock().unwrap();
        access(&c, who.me.id, &json!({"ws": who.ws}), Role::Viewer)?;
        // Not their settings: a webhook address's key is nobody's business here.
        let h = hidden(&c, who.ws, who.me.id)?;
        let mut list: Vec<Value> = c
            .prepare_cached("SELECT id, kind, name, enabled FROM sp_inboxes WHERE workspace_id = ?1 ORDER BY id")?
            .query_map([who.ws], |r| Ok(json!({"id": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?, "enabled": r.get::<_, bool>(3)?})))?
            .collect::<rusqlite::Result<_>>()?;
        list.retain(|i| !h.contains(&i["id"].as_i64().unwrap_or(0)));
        Ok(json!({"inboxes": list}))
    })
    .await
}

async fn members(St(app): S, h: HeaderMap) -> Response {
    call(app, h, false, |app, who| member_list(app, &who.me, &json!({"ws": who.ws}))).await
}

async fn teams(St(app): S, h: HeaderMap) -> Response {
    call(app, h, false, |app, who| team_list(app, &who.me, &json!({"ws": who.ws}))).await
}

async fn contacts(St(app): S, h: HeaderMap, Query(q): Q) -> Response {
    call(app, h, false, |app, who| contact_list(app, &who.me, &with(who, from_query(q, &["q", "before"])?, json!({})))).await
}

async fn contact_new(St(app): S, h: HeaderMap, b: Bytes) -> Response {
    call(app, h, true, move |app, who| contact_create(app, &who.me, &with(who, object(&b)?, json!({})))).await
}

async fn contact(St(app): S, h: HeaderMap, Path(id): Path<i64>) -> Response {
    call(app, h, false, move |app, who| contact_get(app, &who.me, &json!({"ws": who.ws, "contact": id}))).await
}

async fn contact_edit(St(app): S, h: HeaderMap, Path(id): Path<i64>, b: Bytes) -> Response {
    call(app, h, true, move |app, who| contact_update(app, &who.me, &with(who, object(&b)?, json!({"contact": id})))).await
}

async fn convs(St(app): S, h: HeaderMap, Query(q): Q) -> Response {
    call(app, h, false, |app, who| {
        let mut r = conv_list(app, &who.me, &with(who, from_query(q, &["status", "assignee", "team", "inbox", "label", "priority", "q", "before"])?, json!({})))?;
        r.as_object_mut().unwrap().remove("waiting");
        for v in r["conversations"].as_array_mut().into_iter().flatten() {
            v.as_object_mut().unwrap().remove("unread");
        }
        Ok(r)
    })
    .await
}

async fn conv(St(app): S, h: HeaderMap, Path(id): Path<i64>) -> Response {
    call(app, h, false, move |app, who| shown(app, who, id)).await
}

async fn messages(St(app): S, h: HeaderMap, Path(id): Path<i64>, Query(q): Q) -> Response {
    call(app, h, false, move |app, who| {
        let mut r = conv_messages(app, &who.me, &with(who, from_query(q, &["before"])?, json!({"conversation": id})))?;
        // Where the next page starts, whether or not the oldest line is one that is shown.
        let first = r["messages"][0]["id"].clone();
        let list = r["messages"].as_array_mut().unwrap();
        list.retain(|m| m["kind"] != "note");
        for m in list {
            if m["kind"] == "system" {
                m["event"] = m["text"].as_str().and_then(|t| serde_json::from_str(t).ok()).unwrap_or(Value::Null);
                m.as_object_mut().unwrap().remove("text");
            }
        }
        for m in r["messages"].as_array_mut().unwrap() {
            crate::support_files::with_base(&mut m["files"], &app.public_url());
        }
        r["before"] = if r["more"] == true { first } else { Value::Null };
        Ok(r)
    })
    .await
}

/// `{text, kind?: reply (default) | note | template, template?}`; an `Idempotency-Key` header
/// makes a repeated request answer with the first one's message.
async fn reply(St(app): S, h: HeaderMap, Path(id): Path<i64>, b: Bytes) -> Response {
    let idem = h.get("idempotency-key").map(|v| v.to_str().map(str::to_string));
    call(app, h, true, move |app, who| {
        let idem = match idem {
            None => None,
            Some(Ok(k)) if !k.is_empty() && k.len() <= 100 => Some(format!("{}:{k}", who.key)),
            Some(_) => return Err(bad(tx!("error.support_bad_field", key = "Idempotency-Key"))),
        };
        let mut p = with(who, object(&b)?, json!({"conversation": id}));
        if p.get("kind").is_none() {
            p["kind"] = json!("reply");
        }
        msg_send_as(app, &who.me, &p, Some(Via { key: &who.name, idem }))
    })
    .await
}

/// A file to send (the body; its name in `X-Filename`): `{file: {id, …}}`, for `files` of a message.
async fn file_new(St(app): S, h: HeaderMap, b: Bytes) -> Response {
    use crate::support_files as files;
    let r = tokio::task::spawn_blocking(move || {
        let who = caller(&app, &h, true)?;
        if !may_write(&app, who.ws, who.me.id) {
            return Err(fail(StatusCode::FORBIDDEN, "forbidden", tx!("error.support_role_needed", role = "agent")));
        }
        if b.is_empty() {
            return Err(fail(StatusCode::BAD_REQUEST, "bad_request", tx!("upload.err.empty")));
        }
        if b.len() > files::MAX_CHANNEL {
            return Err(fail(StatusCode::PAYLOAD_TOO_LARGE, "too_large", tx!("upload.err.too_large")));
        }
        let new = files::New { ws: who.ws, inbox: None, owner: &format!("u:{}", who.me.id), name: &files::clean_name(files::text(&h, "x-filename")), mime: files::text(&h, "content-type") };
        files::store(&app, &new, &b).map_err(files::refusal)
    })
    .await;
    match r {
        Ok(Ok(f)) => axum::Json(json!({"file": f})).into_response(),
        Ok(Err(r)) => r,
        Err(_) => fail(StatusCode::INTERNAL_SERVER_ERROR, "internal", tx!("error.internal")),
    }
}

async fn assign(St(app): S, h: HeaderMap, Path(id): Path<i64>, b: Bytes) -> Response {
    call(app, h, true, move |app, who| {
        conv_assign(app, &who.me, &with(who, object(&b)?, json!({"conversation": id})))?;
        shown(app, who, id)
    })
    .await
}

async fn status(St(app): S, h: HeaderMap, Path(id): Path<i64>, b: Bytes) -> Response {
    call(app, h, true, move |app, who| {
        conv_status(app, &who.me, &with(who, object(&b)?, json!({"conversation": id})))?;
        shown(app, who, id)
    })
    .await
}

async fn priority(St(app): S, h: HeaderMap, Path(id): Path<i64>, b: Bytes) -> Response {
    call(app, h, true, move |app, who| {
        conv_priority(app, &who.me, &with(who, object(&b)?, json!({"conversation": id})))?;
        shown(app, who, id)
    })
    .await
}

async fn labels(St(app): S, h: HeaderMap, Path(id): Path<i64>, b: Bytes) -> Response {
    call(app, h, true, move |app, who| {
        conv_labels(app, &who.me, &with(who, object(&b)?, json!({"conversation": id})))?;
        shown(app, who, id)
    })
    .await
}

/// Is this an inbox of the key's workspace whose channel is the workspace's own system?
fn own_channel(app: &App, who: &Caller, inbox: i64) -> Result<(), ApiError> {
    let c = app.db.lock().unwrap();
    access(&c, who.me.id, &json!({"ws": who.ws}), Role::Agent)?;
    let kind: Option<String> = c.query_row_cached("SELECT kind FROM sp_inboxes WHERE id = ?1 AND workspace_id = ?2", params![inbox, who.ws], |r| r.get(0)).optional()?;
    match kind.as_deref() {
        None => Err(not_found()),
        Some("api") => Ok(()),
        // A real channel's customers are not to be spoken for.
        Some(_) => Err(ApiError::new(code::FORBIDDEN, tx!("error.support_api_inbox_only"))),
    }
}

/// `{sender, text, name?, email?, phone?, external_id?, subject?}`: a customer's message.
async fn incoming(St(app): S, h: HeaderMap, Path(inbox): Path<i64>, b: Bytes) -> Response {
    call(app, h, true, move |app, who| {
        own_channel(app, who, inbox)?;
        let p = object(&b)?;
        let t = |k: &str| p.get(k).and_then(Value::as_str).unwrap_or("");
        let m = Inbound {
            inbox,
            sender: t("sender"),
            name: t("name"),
            email: t("email"),
            phone: t("phone"),
            external_id: p.get("external_id").and_then(Value::as_str),
            subject: t("subject"),
            text: t("text"),
            files: crate::support_files::ids(p.get("files")).ok_or_else(|| bad(tx!("error.support_bad_field", key = "files")))?,
            owner: &format!("u:{}", who.me.id),
            ..Default::default()
        };
        Ok(match ingest(app, &m)? {
            Ingested::New { conversation, message } => json!({"result": "new", "conversation": conversation, "message": message}),
            Ingested::Duplicate => json!({"result": "duplicate"}),
            Ingested::Dropped => json!({"result": "dropped"}),
        })
    })
    .await
}

/// `{status: sent | delivered | read | failed, error?, external_id?}`: how a reply in an `api`
/// inbox fared on the workspace's own channel.
async fn delivery(St(app): S, h: HeaderMap, Path(id): Path<i64>, b: Bytes) -> Response {
    call(app, h, true, move |app, who| {
        let inbox: Option<i64> = {
            let c = app.db.lock().unwrap();
            c.query_row_cached("SELECT inbox_id FROM sp_messages WHERE id = ?1 AND workspace_id = ?2 AND kind = 'out'", params![id, who.ws], |r| r.get(0)).optional()?
        };
        own_channel(app, who, inbox.ok_or_else(not_found)?)?;
        let p = object(&b)?;
        let field = |k: &str| bad(tx!("error.support_bad_field", key = k));
        let st = p.get("status").and_then(Value::as_str).filter(|s| matches!(*s, "sent" | "delivered" | "read" | "failed")).ok_or_else(|| field("status"))?;
        let one = |k: &str, max: usize| p.get(k).and_then(Value::as_str).map(|e| e.chars().filter(|c| !c.is_control()).take(max).collect::<String>()).filter(|e| !e.is_empty());
        let changed = crate::omni::apply_delivery(app, id, st, one("external_id", MAX_EXTERNAL_ID), one("error", 300)).map_err(|e| {
            tracing::error!("support api: {e}");
            ApiError::new(code::INTERNAL, tx!("error.internal"))
        })?;
        Ok(json!({"changed": changed}))
    })
    .await
}
