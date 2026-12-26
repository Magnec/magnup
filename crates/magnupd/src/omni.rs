//! The internal API for magnup-omni (5.0, karar 0062, docs/OMNICHANNEL.md §3,
//! docs/OMNI-IC-PROTOKOL.md): the service that runs the support centre's channels
//! (Telegram, e-mail…) gets the inboxes it runs with their secrets, hands over customers'
//! messages, takes replies to send and reports what happened to them.
//!
//! It is served on a listener of its own (`[support] omni_listen`), never on the public one:
//! by default only on a loopback address, and every request needs `[support] omni_token`
//! (at least 32 characters), compared in constant time.

use crate::api::support::{self, Inbound, Ingested};
use crate::util::now_ms;
use crate::App;
use axum::extract::{DefaultBodyLimit, Json, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::Arc;

/// A claimed reply not reported back within this long is queued again (magnup-omni
/// stopped while sending it).
pub const CLAIM_TIMEOUT_MS: i64 = 5 * 60 * 1000;
pub const MIN_TOKEN: usize = 32;

/// Where to listen, or why not.
pub fn listen_addr(cfg: &crate::config::SupportConfig) -> Result<SocketAddr, String> {
    let addr: SocketAddr = cfg.omni_listen.parse().map_err(|_| format!("omni_listen: not an address: {}", cfg.omni_listen))?;
    if !addr.ip().is_loopback() && !cfg.omni_remote {
        return Err(format!("omni_listen {addr} is not a loopback address; set omni_remote = true only behind a firewall"));
    }
    if cfg.omni_token.chars().count() < MIN_TOKEN {
        return Err(format!("omni_token must be at least {MIN_TOKEN} characters"));
    }
    Ok(addr)
}

pub async fn serve(app: Arc<App>, addr: SocketAddr) {
    match tokio::net::TcpListener::bind(addr).await {
        Ok(l) => {
            tracing::info!("omni iç API'si dinleniyor: {addr}");
            if let Err(e) = axum::serve(l, router(app)).await {
                tracing::error!("omni: {e}");
            }
        }
        Err(e) => tracing::error!("omni_listen {addr}: {e}"),
    }
}

pub fn router(app: Arc<App>) -> axum::Router {
    axum::Router::new()
        .route("/omni/v1/inboxes", get(inboxes))
        .route("/omni/v1/status", post(status))
        .route("/omni/v1/inbound", post(inbound))
        .route("/omni/v1/outbox", post(outbox))
        .route("/omni/v1/delivery", post(delivery))
        .route("/omni/v1/templates", post(templates))
        .route("/omni/v1/media", post(media))
        .route("/omni/v1/media/{id}", post(media_done))
        .layer(DefaultBodyLimit::max(256 * 1024))
        .route("/omni/v1/files/{id}", get(file_get).post(file_put).layer(DefaultBodyLimit::max(crate::support_files::MAX_CHANNEL + 1024)))
        .merge(crate::omni_bridges::router())
        .with_state(app)
}

/// When magnup-omni last asked for something (0: not since the server started).
pub static LAST_SEEN: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// The token, or a refusal. With the support centre off or no (long enough) token set,
/// everything is refused.
pub(crate) fn authorized(app: &App, headers: &HeaderMap) -> Result<(), Response> {
    let want = &app.cfg.support.omni_token;
    if !(app.cfg.support.enabled || app.cfg.bridges.on()) || want.chars().count() < MIN_TOKEN {
        return Err((StatusCode::SERVICE_UNAVAILABLE, "omni API is not configured").into_response());
    }
    let got = headers.get("authorization").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).unwrap_or("");
    if !ct_eq(got.as_bytes(), want.as_bytes()) {
        return Err((StatusCode::UNAUTHORIZED, "bad token").into_response());
    }
    LAST_SEEN.store(now_ms(), std::sync::atomic::Ordering::Relaxed);
    Ok(())
}

pub(crate) fn bad(msg: &str) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({"error": msg}))).into_response()
}

pub(crate) fn internal(e: impl std::fmt::Display) -> Response {
    tracing::error!("omni: {e}");
    (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"error": "internal"}))).into_response()
}

/// `GET /omni/v1/inboxes`: the enabled inboxes of the kinds magnup-omni runs, with their
/// secrets. One whose secrets do not open (another key) is left out and marked broken.
async fn inboxes(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if let Err(r) = authorized(&app, &headers) {
        return r;
    }
    let c = app.db.lock().unwrap();
    let rows: Vec<(i64, i64, String, String)> = match c
        .prepare_cached("SELECT id, workspace_id, kind, settings FROM sp_inboxes WHERE enabled = 1 AND secrets IS NOT NULL ORDER BY id")
        .and_then(|mut st| st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<rusqlite::Result<Vec<_>>>())
    {
        Ok(r) => r,
        Err(e) => return internal(e),
    };
    let mut out = Vec::new();
    for (id, ws, kind, config) in rows {
        if !support::CONNECTOR_KINDS.contains(&kind.as_str()) {
            continue;
        }
        match support::inbox_secrets(&app, &c, id) {
            Ok(Some(secrets)) => out.push(json!({
                "id": id, "ws": ws, "kind": kind,
                "config": serde_json::from_str::<Value>(&config).unwrap_or_else(|_| json!({})),
                "secrets": secrets,
            })),
            Ok(None) => tracing::warn!("omni: inbox {id}: its secrets do not open (support.key changed?)"),
            Err(_) => return internal("support.key"),
        }
    }
    Json(json!({"inboxes": out})).into_response()
}

/// `POST /omni/v1/status {inbox, ok, error?, info?}`: how the channel is doing, shown to the
/// workspace's admins (e.g. "the bot token was refused").
async fn status(State(app): State<Arc<App>>, headers: HeaderMap, Json(p): Json<Value>) -> Response {
    if let Err(r) = authorized(&app, &headers) {
        return r;
    }
    let Some(inbox) = p.get("inbox").and_then(Value::as_i64) else { return bad("inbox") };
    let ok = p.get("ok").and_then(Value::as_bool).unwrap_or(false);
    let error: Option<String> = p.get("error").and_then(Value::as_str).map(|e| e.chars().filter(|c| !c.is_control()).take(300).collect());
    // Only a few short, known facts about the channel.
    let mut info = serde_json::Map::new();
    if let Some(o) = p.get("info").and_then(Value::as_object) {
        for k in ["bot_username", "address"] {
            if let Some(v) = o.get(k).and_then(Value::as_str) {
                info.insert(k.into(), json!(v.chars().filter(|c| !c.is_control()).take(100).collect::<String>()));
            }
        }
    }
    let c = app.db.lock().unwrap();
    let st = json!({"ok": ok, "error": error, "info": info, "at": now_ms()});
    let prev: Option<(i64, String)> = match c.query_row("SELECT workspace_id, status FROM sp_inboxes WHERE id = ?1", [inbox], |r| Ok((r.get(0)?, r.get(1)?))).optional() {
        Ok(v) => v,
        Err(e) => return internal(e),
    };
    let Some((ws, prev)) = prev else { return (StatusCode::NOT_FOUND, "no such inbox").into_response() };
    if let Err(e) = c.execute("UPDATE sp_inboxes SET status = ?1 WHERE id = ?2", params![st.to_string(), inbox]) {
        return internal(e);
    }
    // Tell the workspace only when something it would see changed (not every heartbeat).
    let prev: Value = serde_json::from_str(&prev).unwrap_or_default();
    if prev.get("ok") != st.get("ok") || prev.get("error") != st.get("error") || prev.get("info") != st.get("info") {
        let _ = support::inboxes_changed(&app, &c, ws);
    }
    Json(json!({})).into_response()
}

/// `POST /omni/v1/templates {inbox, templates: [{name, language, body}]}`: a WhatsApp
/// inbox's approved templates, as read from Meta. Checked; the list replaces the last one.
async fn templates(State(app): State<Arc<App>>, headers: HeaderMap, Json(p): Json<Value>) -> Response {
    if let Err(r) = authorized(&app, &headers) {
        return r;
    }
    let Some(inbox) = p.get("inbox").and_then(Value::as_i64) else { return bad("inbox") };
    let list = Value::Array(support::clean_templates(&p["templates"]));
    let c = app.db.lock().unwrap();
    let ws: Option<(i64, String)> = match c.query_row("SELECT workspace_id, templates FROM sp_inboxes WHERE id = ?1 AND kind = 'whatsapp'", [inbox], |r| Ok((r.get(0)?, r.get(1)?))).optional() {
        Ok(v) => v,
        Err(e) => return internal(e),
    };
    let Some((ws, prev)) = ws else { return (StatusCode::NOT_FOUND, "no such inbox").into_response() };
    let text = list.to_string();
    if prev != text {
        if let Err(e) = c.execute("UPDATE sp_inboxes SET templates = ?1 WHERE id = ?2", params![text, inbox]) {
            return internal(e);
        }
        let _ = support::inboxes_changed(&app, &c, ws);
    }
    Json(json!({"templates": list.as_array().map(Vec::len).unwrap_or(0)})).into_response()
}

/// `POST /omni/v1/files/{inbox}`: a file a customer sent (the body; `X-Filename`), to be named in
/// `inbound {files}` → `{file}`; `{refused: kind | size}` for one that is not taken. With
/// `X-Media: id` it is the medium `/omni/v1/media` asked for, and goes into its message.
async fn file_put(State(app): State<Arc<App>>, axum::extract::Path(inbox): axum::extract::Path<i64>, headers: HeaderMap, body: axum::body::Bytes) -> Response {
    use crate::support_files as files;
    if let Err(r) = authorized(&app, &headers) {
        return r;
    }
    let ws: Option<i64> = app.db.lock().unwrap().query_row("SELECT workspace_id FROM sp_inboxes WHERE id = ?1", [inbox], |r| r.get(0)).optional().ok().flatten();
    let Some(ws) = ws else { return (StatusCode::NOT_FOUND, "no such inbox").into_response() };
    let name = files::clean_name(files::text(&headers, "x-filename"));
    if files::risky(&name) {
        return Json(json!({"refused": "kind"})).into_response();
    }
    if body.is_empty() || body.len() > files::MAX_CHANNEL {
        return Json(json!({"refused": "size"})).into_response();
    }
    let medium: Option<i64> = files::text(&headers, "x-media").parse().ok();
    let r = tokio::task::spawn_blocking(move || {
        let f = files::store(&app, &files::New { ws, inbox: Some(inbox), owner: "omni", name: &name, mime: files::text(&headers, "content-type") }, &body)?;
        if let Some(m) = medium {
            support::media_arrived(&app, inbox, m, f["id"].as_str().unwrap_or(""));
        }
        Ok(f["id"].clone())
    })
    .await;
    match r {
        Ok(Ok(id)) => Json(json!({"file": id})).into_response(),
        // No room: the message still comes, with the file's name.
        Ok(Err(files::Refused::Full)) => Json(json!({"refused": "size"})).into_response(),
        Ok(Err(e)) => files::refusal(e),
        Err(_) => internal("file"),
    }
}

/// `GET /omni/v1/files/{id}`: the bytes of a file a reply carries.
async fn file_get(State(app): State<Arc<App>>, axum::extract::Path(id): axum::extract::Path<String>, headers: HeaderMap) -> Response {
    if let Err(r) = authorized(&app, &headers) {
        return r;
    }
    match tokio::task::spawn_blocking(move || crate::support_files::read(&app, &id)).await {
        Ok(Some((_, _, bytes))) => bytes.into_response(),
        _ => (StatusCode::NOT_FOUND, "no such file").into_response(),
    }
}

/// `POST /omni/v1/media {limit?}` → `{items: [{id, inbox, ref}]}`: media Meta's webhooks only
/// named. Taken for two minutes; five tries, then given up.
async fn media(State(app): State<Arc<App>>, headers: HeaderMap, Json(p): Json<Value>) -> Response {
    if let Err(r) = authorized(&app, &headers) {
        return r;
    }
    let limit = p.get("limit").and_then(Value::as_i64).unwrap_or(10).clamp(1, 50);
    let now = now_ms();
    let c = app.db.lock().unwrap();
    let r = (|| -> rusqlite::Result<Vec<Value>> {
        let tx = c.unchecked_transaction()?;
        tx.execute("DELETE FROM sp_media WHERE tries >= 5 AND next_at <= ?1", [now])?;
        let rows: Vec<(i64, i64, String)> = tx
            .prepare_cached("SELECT id, inbox_id, ref FROM sp_media WHERE next_at <= ?1 ORDER BY next_at LIMIT ?2")?
            .query_map([now, limit], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (id, _, _) in &rows {
            tx.execute("UPDATE sp_media SET tries = tries + 1, next_at = ?1 WHERE id = ?2", [now + 120_000, *id])?;
        }
        tx.commit()?;
        Ok(rows.into_iter().map(|(id, inbox, r)| json!({"id": id, "inbox": inbox, "ref": serde_json::from_str::<Value>(&r).unwrap_or_default()})).collect())
    })();
    match r {
        Ok(items) => Json(json!({"items": items})).into_response(),
        Err(e) => internal(e),
    }
}

/// `POST /omni/v1/media/{id}`: it cannot be fetched (gone, too big, a program): given up.
async fn media_done(State(app): State<Arc<App>>, axum::extract::Path(id): axum::extract::Path<i64>, headers: HeaderMap) -> Response {
    if let Err(r) = authorized(&app, &headers) {
        return r;
    }
    match app.db.lock().unwrap().execute("DELETE FROM sp_media WHERE id = ?1", [id]) {
        Ok(_) => Json(json!({})).into_response(),
        Err(e) => internal(e),
    }
}

/// `POST /omni/v1/inbound {inbox, sender, name?, email?, phone?, external_id?, subject?, text, files?}`
/// → `{result: new | duplicate | dropped, conversation?, message?}`.
async fn inbound(State(app): State<Arc<App>>, headers: HeaderMap, Json(p): Json<Value>) -> Response {
    if let Err(r) = authorized(&app, &headers) {
        return r;
    }
    let s = |k: &str| p.get(k).and_then(Value::as_str).unwrap_or("");
    let Some(inbox) = p.get("inbox").and_then(Value::as_i64) else { return bad("inbox") };
    let Some(files) = crate::support_files::ids(p.get("files")) else { return bad("files") };
    let m = Inbound { inbox, sender: s("sender"), name: s("name"), email: s("email"), phone: s("phone"), external_id: p.get("external_id").and_then(Value::as_str), subject: s("subject"), text: s("text"), files, owner: "omni", ..Default::default() };
    match support::ingest(&app, &m) {
        Ok(Ingested::New { conversation, message }) => Json(json!({"result": "new", "conversation": conversation, "message": message})).into_response(),
        Ok(Ingested::Duplicate) => Json(json!({"result": "duplicate"})).into_response(),
        Ok(Ingested::Dropped) => Json(json!({"result": "dropped"})).into_response(),
        Err(e) if e.code == magnup_proto::code::NOT_FOUND => (StatusCode::NOT_FOUND, "no such inbox").into_response(),
        Err(e) => bad(&e.msg),
    }
}

/// `POST /omni/v1/outbox {limit?}`: claims queued replies of the channels magnup-omni runs
/// (they become `sending`) and returns them with what is needed to send them. Notes are
/// never here: only `out`.
async fn outbox(State(app): State<Arc<App>>, headers: HeaderMap, Json(p): Json<Value>) -> Response {
    if let Err(r) = authorized(&app, &headers) {
        return r;
    }
    let limit = p.get("limit").and_then(Value::as_i64).unwrap_or(20).clamp(1, 100);
    let c = app.db.lock().unwrap();
    let now = now_ms();
    let res = (|| -> rusqlite::Result<Vec<Value>> {
        let tx = c.unchecked_transaction()?;
        tx.execute("UPDATE sp_messages SET delivery = 'queued', claimed_at = NULL WHERE delivery = 'sending' AND claimed_at < ?1", [now - CLAIM_TIMEOUT_MS])?;
        let kinds = support::CONNECTOR_KINDS.iter().map(|k| format!("'{k}'")).collect::<Vec<_>>().join(", ");
        let rows: Vec<Value> = tx
            .prepare(&format!(
                "SELECT m.id, m.inbox_id, i.kind, m.body, m.created, v.id, v.subject, k.name, k.email,
                        COALESCE(v.sender, (SELECT external_id FROM sp_contact_ids WHERE contact_id = v.contact_id AND inbox_id = m.inbox_id ORDER BY id LIMIT 1)),
                        (SELECT external_id FROM sp_messages WHERE conversation_id = v.id AND kind = 'in' AND external_id IS NOT NULL ORDER BY id DESC LIMIT 1),
                        (SELECT username FROM users WHERE id = m.author_id), m.template
                 FROM sp_messages m JOIN sp_inboxes i ON i.id = m.inbox_id JOIN sp_conversations v ON v.id = m.conversation_id
                 JOIN sp_contacts k ON k.id = v.contact_id
                 WHERE m.kind = 'out' AND m.delivery = 'queued' AND i.enabled = 1 AND i.kind IN ({kinds})
                 ORDER BY m.id LIMIT ?1"
            ))?
            .query_map([limit], |r| {
                Ok(json!({
                    "id": r.get::<_, i64>(0)?, "inbox": r.get::<_, i64>(1)?, "kind": r.get::<_, String>(2)?, "text": r.get::<_, String>(3)?,
                    "created": r.get::<_, i64>(4)?, "conversation": r.get::<_, i64>(5)?, "subject": r.get::<_, String>(6)?,
                    "to": {"name": r.get::<_, String>(7)?, "email": r.get::<_, String>(8)?, "external_id": r.get::<_, Option<String>>(9)?},
                    "reply_to": r.get::<_, Option<String>>(10)?, "agent": r.get::<_, Option<String>>(11)?,
                    "template": r.get::<_, Option<String>>(12)?.and_then(|t| serde_json::from_str::<Value>(&t).ok()),
                }))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut rows = rows;
        for r in rows.iter_mut() {
            let mut f = Value::Array(crate::support_files::of(&tx, r["id"].as_i64().unwrap_or(0))?);
            crate::support_files::with_base(&mut f, &app.public_url());
            r["files"] = f;
        }
        for r in &rows {
            tx.execute("UPDATE sp_messages SET delivery = 'sending', claimed_at = ?1 WHERE id = ?2 AND delivery = 'queued'", params![now, r["id"].as_i64()])?;
        }
        tx.commit()?;
        Ok(rows)
    })();
    match res {
        Ok(items) => Json(json!({"items": items})).into_response(),
        Err(e) => internal(e),
    }
}

fn rank(d: &str) -> i32 {
    match d {
        "queued" => 0,
        "sending" => 1,
        "sent" => 2,
        "delivered" => 3,
        "read" => 4,
        _ => -1,
    }
}

/// A reply's new delivery state, by its id. Status only moves forward; `failed` only before
/// it was read. Returns whether it changed. Used by the internal API and by Meta's webhooks.
pub fn apply_delivery(app: &App, id: i64, st: &str, ext: Option<String>, error: Option<String>) -> Result<bool, String> {
    if !matches!(st, "sent" | "delivered" | "read" | "failed") {
        return Err("status".into());
    }
    let c = app.db.lock().unwrap();
    let cur: Option<(i64, Option<String>)> =
        c.query_row("SELECT workspace_id, delivery FROM sp_messages WHERE id = ?1 AND kind = 'out'", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional().map_err(|e| e.to_string())?;
    let Some((ws, cur)) = cur else { return Err("no such reply".into()) };
    let cur = cur.unwrap_or_default();
    let allowed = if st == "failed" { rank(&cur) < rank("read") && cur != "failed" } else { rank(st) > rank(&cur) };
    if !allowed {
        return Ok(false);
    }
    let r = c.execute(
        "UPDATE sp_messages SET delivery = ?1, error = ?2, claimed_at = NULL, external_id = COALESCE(external_id, ?3) WHERE id = ?4",
        params![st, if st == "failed" { error } else { None }, ext, id],
    );
    match r {
        // Someone else's id on that channel already: keep the status, drop the id.
        Err(e) if matches!(&e, rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::ConstraintViolation) => {
            c.execute("UPDATE sp_messages SET delivery = ?1, claimed_at = NULL WHERE id = ?2", params![st, id]).map_err(|e| e.to_string())?;
        }
        Err(e) => return Err(e.to_string()),
        Ok(_) => {}
    }
    let _ = support::message_changed(app, &c, ws, id);
    Ok(true)
}

/// `POST /omni/v1/delivery {message, status: sent | delivered | read | failed,
/// external_id?, error?}`.
async fn delivery(State(app): State<Arc<App>>, headers: HeaderMap, Json(p): Json<Value>) -> Response {
    if let Err(r) = authorized(&app, &headers) {
        return r;
    }
    let Some(id) = p.get("message").and_then(Value::as_i64) else { return bad("message") };
    let Some(st) = p.get("status").and_then(Value::as_str) else { return bad("status") };
    let ext: Option<String> = p.get("external_id").and_then(Value::as_str).map(|e| e.chars().filter(|c| !c.is_control()).take(support::MAX_EXTERNAL_ID).collect());
    let error: Option<String> = p.get("error").and_then(Value::as_str).map(|e| e.chars().filter(|c| !c.is_control()).take(300).collect());
    match apply_delivery(&app, id, st, ext, error) {
        Ok(changed) => Json(json!({"changed": changed})).into_response(),
        Err(e) if e == "status" => bad("status"),
        Err(e) if e == "no such reply" => (StatusCode::NOT_FOUND, "no such reply").into_response(),
        Err(e) => internal(e),
    }
}

#[cfg(test)]
mod tests {
    use super::ct_eq;

    #[test]
    fn token_comparison() {
        assert!(ct_eq(b"abc", b"abc"));
        assert!(!ct_eq(b"abc", b"abd"));
        assert!(!ct_eq(b"abc", b"abcd"));
        assert!(!ct_eq(b"", b"a"));
    }
}
