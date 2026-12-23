//! Yönetim → Etkinlikler, Radyo, Kurallar ve duyurular, Dosyalar ve depolama (karar 0046).
//!
//! * `GET /api/admin/events?scope=upcoming|past`, `POST /api/admin/events`,
//!   `POST|DELETE /api/admin/events/{id}`
//! * `GET|POST /api/admin/radio`
//! * `GET|POST /api/admin/announce` — a notice from the server's system account to everyone
//! * `GET /api/admin/storage`, `GET /api/admin/uploads`, `DELETE /api/admin/uploads/{id}`,
//!   `POST /api/admin/uploads/cleanup`

use super::*;
use axum::extract::Query;
use rusqlite::{params, OptionalExtension};

fn api_err(e: crate::api::ApiError) -> Response {
    tracing::error!("yönetim: {}", e.msg);
    fail(StatusCode::INTERNAL_SERVER_ERROR, tx!("admin.err.internal"))
}

// ------------------------------------------------------------------ events

#[derive(Deserialize)]
pub struct EventsQuery {
    #[serde(default)]
    scope: String,
}

pub async fn events(State(app): State<Arc<App>>, headers: HeaderMap, Query(q): Query<EventsQuery>) -> Res {
    let me = admin_user(&app, &headers)?;
    let c = app.db.lock().unwrap();
    let now = now_ms();
    let sql = if q.scope == "past" {
        "SELECT id FROM events WHERE COALESCE(ends, starts + 7200000) < ?1 ORDER BY starts DESC LIMIT 200"
    } else {
        "SELECT id FROM events WHERE COALESCE(ends, starts + 7200000) >= ?1 ORDER BY starts LIMIT 200"
    };
    let ids: Vec<i64> = c.prepare(sql).map_err(internal)?.query_map([now], |r| r.get(0)).map_err(internal)?.collect::<rusqlite::Result<_>>().map_err(internal)?;
    let mut list = Vec::new();
    for id in ids {
        if let Some(e) = crate::api::events::event_json(&c, id, me.id).map_err(api_err)? {
            list.push(e);
        }
    }
    let places: Vec<String> = c.prepare("SELECT name FROM channels ORDER BY kind DESC, lname").map_err(internal)?.query_map([], |r| r.get(0)).map_err(internal)?.collect::<rusqlite::Result<_>>().map_err(internal)?;
    let counts = json!({
        "upcoming": c.query_row("SELECT COUNT(*) FROM events WHERE COALESCE(ends, starts + 7200000) >= ?1", [now], |r| r.get::<_, i64>(0)).unwrap_or(0),
        "past": c.query_row("SELECT COUNT(*) FROM events WHERE COALESCE(ends, starts + 7200000) < ?1", [now], |r| r.get::<_, i64>(0)).unwrap_or(0),
    });
    Ok(Json(json!({ "events": list, "places": places, "counts": counts })))
}

#[derive(Deserialize)]
pub struct EventReq {
    title: String,
    #[serde(default)]
    about: String,
    starts: i64,
    #[serde(default)]
    ends: Option<i64>,
    #[serde(default)]
    place: Option<String>,
    #[serde(default)]
    cancelled: Option<bool>,
}

fn check_event(req: &EventReq, new: bool) -> Result<(String, String, Option<String>), Response> {
    let title = req.title.trim().to_string();
    if title.is_empty() || title.chars().count() > 100 {
        return Err(bad(tx!("admin.event.err.title")));
    }
    let about = req.about.trim().to_string();
    if about.chars().count() > 2000 {
        return Err(bad(tx!("admin.event.err.about")));
    }
    if new && req.starts < now_ms() - 60_000 {
        return Err(bad(tx!("admin.event.err.past")));
    }
    if req.ends.is_some_and(|e| e <= req.starts) {
        return Err(bad(tx!("admin.event.err.end")));
    }
    let place = req.place.as_deref().map(str::trim).filter(|p| !p.is_empty()).map(|p| p.chars().take(80).collect());
    Ok((title, about, place))
}

pub async fn event_create(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<EventReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    let (title, about, place) = check_event(&req, true)?;
    let c = app.db.lock().unwrap();
    c.execute(
        "INSERT INTO events (title, about, starts, ends, place, created_by, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![title, about, req.starts, req.ends, place, me.id, now_ms()],
    )
    .map_err(internal)?;
    let id = c.last_insert_rowid();
    crate::audit::log(&c, me.id, "event.create", Some(&title), json!({"id": id, "starts": req.starts})).map_err(internal)?;
    crate::api::events::tell(&app, &c, id).map_err(api_err)?;
    Ok(Json(json!({ "event": crate::api::events::event_json(&c, id, me.id).map_err(api_err)? })))
}

pub async fn event_update(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(req): Json<EventReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    let (title, about, place) = check_event(&req, false)?;
    let c = app.db.lock().unwrap();
    let old: Option<i64> = c.query_row("SELECT starts FROM events WHERE id = ?1", [id], |r| r.get(0)).optional().map_err(internal)?;
    let old = old.ok_or_else(|| fail(StatusCode::NOT_FOUND, tx!("admin.event.err.not_found")))?;
    c.execute(
        "UPDATE events SET title = ?2, about = ?3, starts = ?4, ends = ?5, place = ?6, cancelled = COALESCE(?7, cancelled),
                reminded = CASE WHEN ?4 <> ?8 THEN 0 ELSE reminded END WHERE id = ?1",
        params![id, title, about, req.starts, req.ends, place, req.cancelled, old],
    )
    .map_err(internal)?;
    let action = match req.cancelled {
        Some(true) => "event.cancel",
        _ => "event.update",
    };
    crate::audit::log(&c, me.id, action, Some(&title), json!({"id": id})).map_err(internal)?;
    crate::api::events::tell(&app, &c, id).map_err(api_err)?;
    Ok(Json(json!({ "event": crate::api::events::event_json(&c, id, me.id).map_err(api_err)? })))
}

pub async fn event_delete(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Res {
    let me = admin_user(&app, &headers)?;
    let c = app.db.lock().unwrap();
    let title: Option<String> = c.query_row("SELECT title FROM events WHERE id = ?1", [id], |r| r.get(0)).optional().map_err(internal)?;
    let title = title.ok_or_else(|| fail(StatusCode::NOT_FOUND, tx!("admin.event.err.not_found")))?;
    c.execute("DELETE FROM events WHERE id = ?1", [id]).map_err(internal)?;
    crate::audit::log(&c, me.id, "event.delete", Some(&title), json!({"id": id})).map_err(internal)?;
    drop(c);
    app.hub.send_all(&crate::hub::event("event.removed", json!({ "id": id })));
    Ok(Json(json!({})))
}

// ------------------------------------------------------------------ radio

fn stations(app: &App) -> Value {
    json!(app.settings().radio.iter().map(|s| json!({"id": s.id, "name": s.name, "url": s.url, "info": s.info})).collect::<Vec<_>>())
}

pub async fn radio(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    admin_user(&app, &headers)?;
    Ok(Json(json!({ "stations": stations(&app) })))
}

#[derive(Deserialize)]
pub struct RadioReq {
    stations: Vec<crate::settings::Station>,
}

pub async fn radio_save(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<RadioReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    if req.stations.len() > 20 {
        return Err(bad(tx!("admin.radio.err.max")));
    }
    let mut out = Vec::new();
    for (n, st) in req.stations.into_iter().enumerate() {
        let name = st.name.trim().to_string();
        let url = st.url.trim().to_string();
        let info = st.info.trim().to_string();
        if name.is_empty() || name.chars().count() > 60 {
            return Err(bad(tx!("admin.radio.err.name", n = n + 1)));
        }
        if !(url.starts_with("https://") || url.starts_with("http://")) || url.len() > 500 || url.contains(' ') {
            return Err(bad(tx!("admin.radio.err.stream", station = name)));
        }
        if !info.is_empty() && !crate::api::push::endpoint_ok(&info, false) {
            return Err(bad(tx!("admin.radio.err.info", station = name)));
        }
        let id = if st.id.trim().is_empty() { format!("s{}{}", now_ms() % 1_000_000, n) } else { st.id.trim().to_string() };
        out.push(crate::settings::Station { id, name, url, info });
    }
    let count = out.len();
    let mut s = app.settings();
    s.radio = out;
    app.save_settings(s).map_err(internal)?;
    let _ = crate::audit::log(&app.db.lock().unwrap(), me.id, "radio.set", None, json!({"stations": count}));
    let public: Vec<Value> = app.settings().radio.iter().map(|s| json!({"id": s.id, "name": s.name, "url": s.url})).collect();
    app.hub.send_all(&crate::hub::event("radio.changed", json!({ "stations": public })));
    Ok(Json(json!({ "stations": stations(&app) })))
}

// ------------------------------------------------------------------ announcements

pub async fn announcements(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    admin_user(&app, &headers)?;
    let c = app.db.lock().unwrap();
    let list: Vec<Value> = c
        .prepare("SELECT a.ts, COALESCE(u.username, '?'), a.data FROM audit a LEFT JOIN users u ON u.id = a.actor WHERE a.action = 'announce.send' ORDER BY a.id DESC LIMIT 30")
        .map_err(internal)?
        .query_map([], |r| {
            let data: String = r.get(2)?;
            let d: Value = serde_json::from_str(&data).unwrap_or(Value::Null);
            Ok(json!({"ts": r.get::<_, i64>(0)?, "by": r.get::<_, String>(1)?, "text": d["text"], "sent": d["sent"], "online_only": d["online_only"]}))
        })
        .map_err(internal)?
        .collect::<rusqlite::Result<_>>()
        .map_err(internal)?;
    let reach = c
        .query_row("SELECT COUNT(*) FROM users WHERE kind = 'user' AND verified = 1 AND (suspended_at IS NULL OR suspended_until <= ?1)", [now_ms()], |r| r.get::<_, i64>(0))
        .unwrap_or(0);
    let system: Option<String> = c.query_row("SELECT username FROM users WHERE kind = 'system'", [], |r| r.get(0)).optional().map_err(internal)?;
    Ok(Json(json!({ "history": list, "reach": reach, "online": app.hub.online_users().len(), "system": system.unwrap_or_else(|| "Magnup".into()) })))
}

#[derive(Deserialize)]
pub struct AnnounceReq {
    text: String,
    #[serde(default)]
    online_only: bool,
}

pub async fn announce(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<AnnounceReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    let text = req.text.trim().to_string();
    if text.is_empty() || text.chars().count() > 2000 {
        return Err(bad(tx!("admin.announce.err.length")));
    }
    let online_only = req.online_only;
    let a = app.clone();
    let t = text.clone();
    let by = me.username.clone();
    let sent = tokio::task::spawn_blocking(move || send_announcement(&a, &t, online_only, &by))
        .await
        .map_err(internal)?
        .map_err(|e| fail(StatusCode::INTERNAL_SERVER_ERROR, tx!("admin.announce.err.failed", e = e.to_string())))?;
    let _ = crate::audit::log(&app.db.lock().unwrap(), me.id, "announce.send", None, json!({"text": text, "sent": sent, "online_only": online_only}));
    Ok(Json(json!({ "sent": sent })))
}

/// Sends an announcement from the system account to everyone (or everyone online) as a
/// private message with a phone notification. The panel and the `/announce` command
/// (karar 0047) share it. Blocking: call it off the async threads.
/// Sends an announcement: a private message from the system account to everyone (or only
/// to those connected), and to everyone connected a live `server.announce` banner
/// (karar 0047). `by`: the admin's name.
pub fn send_announcement(a: &Arc<App>, text: &str, online_only: bool, by: &str) -> Result<usize, String> {
    let body = format!("📢 Duyuru\n{text}");
    let (sys, people) = {
        let c = a.db.lock().unwrap();
        let sys = crate::api::later::system_account(&c).map_err(|e| e.msg)?;
        let people: Vec<i64> = c
            .prepare("SELECT id FROM users WHERE kind = 'user' AND verified = 1 AND (suspended_at IS NULL OR suspended_until <= ?1)")
            .and_then(|mut st| st.query_map([now_ms()], |r| r.get(0)).map(|x| x.filter_map(Result::ok).collect()))
            .map_err(|e| e.to_string())?;
        (sys, people)
    };
    let online: std::collections::HashSet<i64> = a.hub.online_users().into_iter().collect();
    let mut n = 0;
    for u in people.into_iter().filter(|u| !online_only || online.contains(u)) {
        let Ok(mid) = crate::api::post_dm_notice(a, sys, u, &body) else { continue };
        let c = a.db.lock().unwrap();
        let _ = c.execute("UPDATE messages SET extra = json_patch(COALESCE(extra, '{}'), ?2) WHERE id = ?1", params![mid, json!({"announcement": true}).to_string()]);
        if let Ok(Some(row)) = db::message_by_id(&c, mid) {
            crate::api::push::on_message(a, &c, &row, &[u]);
        }
        n += 1;
    }
    a.hub.send_all(&crate::hub::event("server.announce", json!({"text": text, "by": by, "ts": now_ms()})));
    Ok(n)
}

// ------------------------------------------------------------------ files and storage

const KIND_SQL: &str = "CASE WHEN a.mime LIKE 'image/%' THEN 'image' WHEN a.mime LIKE 'video/%' THEN 'video' WHEN a.mime LIKE 'audio/%' THEN 'audio'
    WHEN a.mime IN ('application/pdf', 'text/plain', 'application/msword') OR a.mime LIKE 'application/vnd.%' THEN 'document'
    WHEN a.mime IN ('application/zip', 'application/x-7z-compressed', 'application/x-rar-compressed', 'application/gzip', 'application/x-tar') THEN 'archive'
    ELSE 'other' END";

/// `private`: the file's id is its only key (`/media/f/<id>/…` opens without a session), so
/// for files in private messages, and for files not yet sent (they may be on their way into
/// one), only the owner gets the id and the link.
fn upload_json(app: &App, r: &rusqlite::Row, owner: bool) -> rusqlite::Result<Value> {
    let id: String = r.get(0)?;
    let name: String = r.get(1)?;
    let enc = percent_encoding::utf8_percent_encode(&name, percent_encoding::NON_ALPHANUMERIC).to_string();
    let dm: Option<i64> = r.get(9)?;
    let message: Option<i64> = r.get(7)?;
    let hidden = !owner && (dm.is_some() || message.is_none());
    let (id, url) = if hidden { (None, None) } else { (Some(id.clone()), Some(format!("{}/media/f/{id}/{enc}", app.public_url()))) };
    Ok(json!({
        "id": id, "hidden": hidden, "name": name, "bytes": r.get::<_, i64>(2)?, "mime": r.get::<_, String>(3)?, "created": r.get::<_, i64>(4)?,
        "uploader": r.get::<_, Option<String>>(5)?, "kind": r.get::<_, String>(6)?, "message": message,
        "place": r.get::<_, Option<String>>(8)?.or_else(|| dm.map(|_| tx!("admin.uploads.private_message").to_string())),
        "url": url,
    }))
}

const UPLOAD_COLS: &str = "a.id, a.name, a.size, a.mime, a.created, u.username, KIND, a.message_id, ch.name, m.dm_id";
const UPLOAD_FROM: &str = "FROM attachments a LEFT JOIN users u ON u.id = a.uploader LEFT JOIN messages m ON m.id = a.message_id LEFT JOIN channels ch ON ch.id = m.channel_id";

pub async fn storage(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    admin_user(&app, &headers)?;
    let dir = app.cfg.data_dir.clone();
    let (folders, disk) = tokio::task::spawn_blocking(move || {
        let names = [("files", tx!("admin.storage.files")), ("avatars", tx!("admin.storage.avatars")), ("emoji", tx!("admin.storage.emoji")), ("brand", tx!("admin.storage.brand")), ("irc-avatars", tx!("admin.storage.irc_avatars")), ("exports", tx!("admin.storage.exports")), ("backups", tx!("admin.storage.backups"))];
        let mut list: Vec<Value> = names
            .iter()
            .map(|(k, label)| {
                let (b, n) = super::system_admin::dir_size(&dir.join(k));
                json!({"key": k, "label": label, "bytes": b, "files": n})
            })
            .collect();
        let db: u64 = ["magnupd.db", "magnupd.db-wal", "magnupd.db-shm"].iter().filter_map(|f| std::fs::metadata(dir.join(f)).ok()).map(|m| m.len()).sum();
        list.push(json!({"key": "db", "label": tx!("admin.storage.db"), "bytes": db, "files": 1}));
        (list, super::system_admin::disk(&dir))
    })
    .await
    .map_err(internal)?;
    let c = app.db.lock().unwrap();
    let kinds: Vec<Value> = c
        .prepare(&format!("SELECT {KIND_SQL} AS k, COUNT(*), COALESCE(SUM(a.size), 0) FROM attachments a GROUP BY k ORDER BY 3 DESC"))
        .map_err(internal)?
        .query_map([], |r| Ok(json!({"kind": r.get::<_, String>(0)?, "files": r.get::<_, i64>(1)?, "bytes": r.get::<_, i64>(2)?})))
        .map_err(internal)?
        .collect::<rusqlite::Result<_>>()
        .map_err(internal)?;
    let uploaders: Vec<Value> = c
        .prepare("SELECT COALESCE(u.username, '?'), COUNT(*), SUM(a.size) FROM attachments a LEFT JOIN users u ON u.id = a.uploader GROUP BY a.uploader ORDER BY 3 DESC LIMIT 8")
        .map_err(internal)?
        .query_map([], |r| Ok(json!({"user": r.get::<_, String>(0)?, "files": r.get::<_, i64>(1)?, "bytes": r.get::<_, i64>(2)?})))
        .map_err(internal)?
        .collect::<rusqlite::Result<_>>()
        .map_err(internal)?;
    let orphans: (i64, i64) = c
        .query_row("SELECT COUNT(*), COALESCE(SUM(size), 0) FROM attachments WHERE message_id IS NULL AND created < ?1", [now_ms() - 86_400_000], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(internal)?;
    Ok(Json(json!({
        "folders": folders, "disk": disk.map(|(t, f)| json!({"total": t, "free": f})), "kinds": kinds, "uploaders": uploaders,
        "orphans": {"files": orphans.0, "bytes": orphans.1}, "max_upload": app.cfg.max_upload_bytes(),
    })))
}

#[derive(Deserialize)]
pub struct UploadsQuery {
    #[serde(default)]
    q: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    sort: String,
    #[serde(default)]
    page: Option<i64>,
}

pub async fn uploads(State(app): State<Arc<App>>, headers: HeaderMap, Query(q): Query<UploadsQuery>) -> Res {
    let me = admin_user(&app, &headers)?;
    let owner = me.role == "owner";
    let per = 25;
    let order = match q.sort.as_str() {
        "new" => "a.created DESC",
        "old" => "a.created",
        _ => "a.size DESC",
    };
    let like = if q.q.trim().is_empty() { None } else { Some(format!("%{}%", q.q.trim())) };
    let kind = if q.kind.is_empty() { None } else { Some(q.kind.clone()) };
    let filter = format!("WHERE (?1 IS NULL OR a.name LIKE ?1 OR u.username LIKE ?1) AND (?2 IS NULL OR {KIND_SQL} = ?2)");
    let c = app.db.lock().unwrap();
    let total: i64 = c.query_row(&format!("SELECT COUNT(*) {UPLOAD_FROM} {filter}"), params![like, kind], |r| r.get(0)).map_err(internal)?;
    let pages = ((total + per - 1) / per).max(1);
    let page = q.page.unwrap_or(1).clamp(1, pages);
    let cols = UPLOAD_COLS.replace("KIND", KIND_SQL);
    let list: Vec<Value> = c
        .prepare(&format!("SELECT {cols} {UPLOAD_FROM} {filter} ORDER BY {order} LIMIT ?3 OFFSET ?4"))
        .map_err(internal)?
        .query_map(params![like, kind, per, (page - 1) * per], |r| upload_json(&app, r, owner))
        .map_err(internal)?
        .collect::<rusqlite::Result<_>>()
        .map_err(internal)?;
    Ok(Json(json!({ "uploads": list, "total": total, "page": page, "pages": pages })))
}

fn remove_upload(app: &App, c: &rusqlite::Connection, id: &str) -> Result<Option<(String, i64)>, rusqlite::Error> {
    let row: Option<(String, String, i64)> = c.query_row("SELECT path, name, size FROM attachments WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?;
    let Some((rel, name, size)) = row else { return Ok(None) };
    c.execute("DELETE FROM attachments WHERE id = ?1", [id])?;
    let _ = std::fs::remove_file(app.files_dir().join(rel));
    Ok(Some((name, size)))
}

pub async fn upload_delete(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<String>) -> Res {
    let me = admin_user(&app, &headers)?;
    let c = app.db.lock().unwrap();
    let (name, size) = remove_upload(&app, &c, &id).map_err(internal)?.ok_or_else(|| fail(StatusCode::NOT_FOUND, tx!("admin.err.file_not_found")))?;
    crate::audit::log(&c, me.id, "upload.delete", Some(&name), json!({"id": id, "bytes": size})).map_err(internal)?;
    Ok(Json(json!({})))
}

/// Uploads that never made it into a message (older than a day).
pub async fn uploads_cleanup(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    let me = admin_user(&app, &headers)?;
    let c = app.db.lock().unwrap();
    let ids: Vec<String> = c
        .prepare("SELECT id FROM attachments WHERE message_id IS NULL AND created < ?1")
        .map_err(internal)?
        .query_map([now_ms() - 86_400_000], |r| r.get(0))
        .map_err(internal)?
        .collect::<rusqlite::Result<_>>()
        .map_err(internal)?;
    let mut bytes = 0;
    for id in &ids {
        if let Some((_, s)) = remove_upload(&app, &c, id).map_err(internal)? {
            bytes += s;
        }
    }
    crate::audit::log(&c, me.id, "upload.cleanup", None, json!({"files": ids.len(), "bytes": bytes})).map_err(internal)?;
    Ok(Json(json!({ "files": ids.len(), "bytes": bytes })))
}
