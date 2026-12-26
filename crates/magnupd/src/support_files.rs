//! Photos and files of support conversations (5.0, docs/OMNICHANNEL.md, PROTOCOL §41).
//!
//! They are kept apart from chat uploads (`<data>/support-files/<id>`), because they are
//! customers' documents:
//!
//! * Only signed addresses that run out open one: `/support/files/<id>/<name>?e=<until>&s=<HMAC>`.
//!   Members get them with the messages, a visitor with theirs, webhooks and the API with
//!   what they are told. A leaked address stops working in two days at most.
//! * Nothing is ever run or shown as a page: pictures, sound and video open in place, the
//!   rest is downloaded, and every answer carries `nosniff` and an empty sandbox.
//! * Programs and scripts are not taken from customers (an agent is one click away from
//!   opening what a stranger sent).
//! * A file belongs to its message: with the message (or customer, channel, workspace) the
//!   row goes, a trigger notes its id, and [`sweep`] removes it from the disk.

use crate::db::CachedQuery;
use crate::util::{self, now_ms};
use crate::App;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use base64::Engine;
use hmac::{Hmac, Mac};
use rand::RngCore;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use sha2::Sha256;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

/// Files in one message.
pub const MAX_FILES: usize = 10;
/// The largest file a visitor of a website may send.
pub const MAX_VISITOR: usize = 10 * 1024 * 1024;
/// The largest file a channel may bring (mail and chat apps allow about this much).
pub const MAX_CHANNEL: usize = 25 * 1024 * 1024;
/// Uploads that never reached a message are removed after this long.
const LOOSE_MS: i64 = 6 * 3_600_000;
const DAY: i64 = 86_400;
const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::URL_SAFE_NO_PAD;

pub fn dir(app: &App) -> PathBuf {
    app.data_dir().join("support-files")
}

/// The key addresses are signed with: made once, kept in the database (so a restored backup
/// works, and every part of the server that has the database has it).
fn key(c: &Connection) -> rusqlite::Result<Vec<u8>> {
    let read = || c.query_row_cached("SELECT value FROM settings WHERE key = 'support_files'", [], |r| r.get::<_, String>(0)).optional();
    if let Some(k) = read()?.and_then(|k| B64.decode(k).ok()).filter(|k| k.len() == 32) {
        return Ok(k);
    }
    let mut k = [0u8; 32];
    rand::rng().fill_bytes(&mut k);
    c.execute("INSERT OR REPLACE INTO settings (key, value) VALUES ('support_files', ?1)", [B64.encode(k)])?;
    Ok(k.to_vec())
}

fn mac(key: &[u8], id: &str, until: i64) -> Hmac<Sha256> {
    let mut m = Hmac::<Sha256>::new_from_slice(key).expect("any key length works");
    m.update(format!("support-file\n{id}\n{until}").as_bytes());
    m
}

/// A file's address (without the server's), good until the end of the next day (UTC). The
/// same all day long, so apps can keep what they fetched.
fn address(key: &[u8], id: &str, name: &str, now: i64) -> String {
    let until = (now / 1000 / DAY + 2) * DAY;
    let sig = B64.encode(mac(key, id, until).finalize().into_bytes());
    let enc = percent_encoding::utf8_percent_encode(name, percent_encoding::NON_ALPHANUMERIC);
    format!("/support/files/{id}/{enc}?e={until}&s={sig}")
}

fn address_ok(key: &[u8], id: &str, until: i64, sig: &str, now: i64) -> bool {
    let Ok(sig) = B64.decode(sig) else { return false };
    until > now / 1000 && until <= (now / 1000 / DAY + 3) * DAY && mac(key, id, until).verify_slice(&sig).is_ok()
}

/// A message's files as everyone is told of them; `url` is this server's path.
pub fn of(c: &Connection, message: i64) -> rusqlite::Result<Vec<Value>> {
    type Row = (String, String, String, i64, Option<i64>, Option<i64>);
    let rows: Vec<Row> = c
        .prepare_cached("SELECT id, name, mime, size, width, height FROM sp_files WHERE message_id = ?1 ORDER BY created, rowid")?
        .query_map([message], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?
        .collect::<rusqlite::Result<_>>()?;
    if rows.is_empty() {
        return Ok(vec![]);
    }
    let k = key(c)?;
    let now = now_ms();
    Ok(rows
        .into_iter()
        .map(|(id, name, mime, size, w, h)| json!({"url": address(&k, &id, &name, now), "id": id, "name": name, "mime": mime, "size": size, "width": w, "height": h}))
        .collect())
}

/// The same with whole addresses: for webhooks, the API and the channels.
pub fn with_base(files: &mut Value, base: &str) {
    for f in files.as_array_mut().into_iter().flatten() {
        if let Some(u) = f["url"].as_str().filter(|u| u.starts_with('/')) {
            f["url"] = json!(format!("{base}{u}"));
        }
    }
}

/// What a message without words is called in lists and notifications.
pub fn title(c: &Connection, message: i64) -> rusqlite::Result<Option<String>> {
    let name: Option<String> = c.query_row_cached("SELECT name FROM sp_files WHERE message_id = ?1 ORDER BY created, rowid LIMIT 1", [message], |r| r.get(0)).optional()?;
    Ok(name.map(|n| format!("📎 {n}")))
}

/// Programs, scripts and shortcuts: what Windows, macOS, Linux and Android would run.
pub fn risky(name: &str) -> bool {
    const RUNS: &[&str] = &[
        "exe", "com", "bat", "cmd", "scr", "pif", "msi", "msp", "msix", "appx", "cpl", "dll", "sys", "vbs", "vbe", "js", "jse", "ws", "wsf", "wsh", "hta", "ps1", "psm1", "lnk", "url", "scf", "reg", "inf", "jar", "jnlp",
        "apk", "xapk", "aab", "app", "dmg", "pkg", "command", "workflow", "sh", "bash", "run", "desktop", "deb", "rpm", "appimage", "html", "htm", "xhtml", "svg", "chm", "iso", "img", "vhd", "vhdx", "one", "library-ms",
        "docm", "dotm", "xlsm", "xltm", "xlam", "pptm", "potm", "ppsm",
    ];
    // Windows drops dots and spaces at the end; "fatura.pdf.exe " is still a program.
    let n = name.trim_end_matches(['.', ' ']).to_lowercase();
    n.rsplit_once('.').is_some_and(|(_, ext)| RUNS.contains(&ext.trim()))
}

/// The type a file is served as: what a picture really is, a known sound, video or
/// document type as it was given, anything else plain bytes.
fn kind_of(bytes: &[u8], given: &str) -> (String, Option<(u32, u32)>) {
    if let Some((mime, dims)) = crate::http::picture(bytes) {
        return (mime.into(), Some(dims));
    }
    let g = given.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    let known = matches!(
        g.as_str(),
        "audio/ogg" | "audio/opus" | "audio/mpeg" | "audio/mp4" | "audio/aac" | "audio/amr" | "audio/wav" | "audio/webm" | "audio/x-m4a" | "video/mp4" | "video/webm" | "video/quicktime" | "video/3gpp" | "application/pdf" | "text/plain" | "text/csv" | "application/zip"
    ) || g.starts_with("application/vnd.openxmlformats-officedocument.")
        || g.starts_with("application/vnd.oasis.opendocument.")
        || matches!(g.as_str(), "application/msword" | "application/vnd.ms-excel" | "application/vnd.ms-powerpoint");
    (if known { g } else { "application/octet-stream".into() }, None)
}

/// A name as it may be kept: the last part of a path, no control characters, and none that
/// turn the reading direction around (with them a program can look like a picture).
pub fn clean_name(raw: &str) -> String {
    let n: String = crate::http::clean_filename(raw).chars().filter(|c| !matches!(*c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).collect();
    if n.trim().is_empty() { "dosya".into() } else { n }
}

pub struct New<'a> {
    pub ws: i64,
    pub inbox: Option<i64>,
    /// Who may put it in a message (sp_files.owner).
    pub owner: &'a str,
    /// Already cleaned ([`clean_name`]).
    pub name: &'a str,
    pub mime: &'a str,
}

pub enum Refused {
    /// The workspace has no room left.
    Full,
    TooMany,
    Broken,
}

/// Keeps an upload; it waits, tied to `owner`, for a message to put it in.
pub fn store(app: &App, new: &New, bytes: &[u8]) -> Result<Value, Refused> {
    let broken = |e: &dyn std::fmt::Display| {
        tracing::error!("support file: {e}");
        Refused::Broken
    };
    let (mime, dims) = kind_of(bytes, new.mime);
    let mut raw = [0u8; 24];
    rand::rng().fill_bytes(&mut raw);
    let id = B64.encode(raw);
    let folder = dir(app);
    std::fs::create_dir_all(&folder).map_err(|e| broken(&e))?;
    let path = folder.join(&id);
    std::fs::write(&path, bytes).map_err(|e| broken(&e))?;
    let done = (|| -> Result<Value, Refused> {
        let c = app.db.lock().unwrap();
        // Checked and written under one lock: uploads at once cannot go over together.
        let room = crate::api::support::quota(app, &c, new.ws, "files_mb");
        if room > 0 {
            let used: i64 = c.query_row_cached("SELECT COALESCE(SUM(size), 0) FROM sp_files WHERE workspace_id = ?1", [new.ws], |r| r.get(0)).map_err(|e| broken(&e))?;
            if used + bytes.len() as i64 > room * 1024 * 1024 {
                return Err(Refused::Full);
            }
        }
        let loose: i64 = c
            .query_row_cached("SELECT COUNT(*) FROM sp_files WHERE message_id IS NULL AND owner = ?1 AND workspace_id = ?2", params![new.owner, new.ws], |r| r.get(0))
            .map_err(|e| broken(&e))?;
        if loose >= if new.owner == "omni" { 500 } else { 4 * MAX_FILES as i64 } {
            return Err(Refused::TooMany);
        }
        let name = new.name;
        c.execute(
            "INSERT INTO sp_files (id, workspace_id, inbox_id, owner, name, mime, size, width, height, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![id, new.ws, new.inbox, new.owner, name, mime, bytes.len() as i64, dims.map(|d| d.0), dims.map(|d| d.1), now_ms()],
        )
        .map_err(|e| broken(&e))?;
        Ok(json!({"id": id, "name": name, "mime": mime, "size": bytes.len(), "width": dims.map(|d| d.0), "height": dims.map(|d| d.1)}))
    })();
    if done.is_err() {
        let _ = std::fs::remove_file(&path);
    }
    done
}

/// Puts `owner`'s waiting uploads in a message. False: one of them is not theirs, is in a
/// message already, or is of another workspace or channel; nothing is attached then (the
/// caller's transaction is not committed).
pub fn attach(c: &Connection, ws: i64, inbox: i64, owner: &str, ids: &[String], message: i64) -> rusqlite::Result<bool> {
    // In the order the writer gave them, whichever upload ended first.
    let now = now_ms();
    for (i, id) in ids.iter().enumerate() {
        let n = c
            .prepare_cached("UPDATE sp_files SET message_id = ?1, inbox_id = ?2, created = ?6 WHERE id = ?3 AND workspace_id = ?4 AND owner = ?5 AND message_id IS NULL AND (inbox_id IS NULL OR inbox_id = ?2)")?
            .execute(params![message, inbox, id, ws, owner, now + i as i64])?;
        if n != 1 {
            return Ok(false);
        }
    }
    Ok(true)
}

/// `files: [id]` of a request: at most [`MAX_FILES`], each once. None: malformed.
pub fn ids(v: Option<&Value>) -> Option<Vec<String>> {
    let Some(v) = v.filter(|v| !v.is_null()) else { return Some(vec![]) };
    let mut out: Vec<String> = Vec::new();
    for x in v.as_array().filter(|a| a.len() <= MAX_FILES)? {
        let id = x.as_str().filter(|i| id_ok(i))?;
        if out.iter().any(|o| o == id) {
            return None;
        }
        out.push(id.to_string());
    }
    Some(out)
}

fn id_ok(id: &str) -> bool {
    id.len() == 32 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// The bytes of a file magnup-omni is to send, with its name and type.
pub fn read(app: &App, id: &str) -> Option<(String, String, Vec<u8>)> {
    if !id_ok(id) {
        return None;
    }
    let (name, mime): (String, String) = {
        let c = app.db.lock().unwrap();
        c.query_row_cached("SELECT name, mime FROM sp_files WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional().ok()??
    };
    Some((name, mime, std::fs::read(dir(app).join(id)).ok()?))
}

/// Uploads nobody used, and files whose rows are gone: off the disk. Every few minutes.
pub fn sweep(app: &App) {
    let gone: Vec<String> = {
        let c = app.db.lock().unwrap();
        let _ = c.execute("DELETE FROM sp_files WHERE message_id IS NULL AND created < ?1", [now_ms() - LOOSE_MS]);
        let Ok(mut st) = c.prepare_cached("SELECT id FROM sp_files_gone LIMIT 5000") else { return };
        let rows = st.query_map([], |r| r.get::<_, String>(0)).map(|r| r.filter_map(Result::ok).collect()).unwrap_or_default();
        rows
    };
    if gone.is_empty() {
        return;
    }
    let folder = dir(app);
    let mut done = Vec::new();
    for id in gone.iter().filter(|i| id_ok(i)) {
        match std::fs::remove_file(folder.join(id)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => tracing::warn!("support file {id}: {e}"),
            _ => done.push(id),
        }
    }
    let c = app.db.lock().unwrap();
    for id in done {
        let _ = c.execute("DELETE FROM sp_files_gone WHERE id = ?1", [id]);
    }
}

// ------------------------------------------------------------------ HTTP

fn no(status: StatusCode, code: &str, msg: impl AsRef<str>) -> Response {
    (status, Json(json!({"err": {"code": code, "msg": msg.as_ref()}}))).into_response()
}

pub fn refusal(e: Refused) -> Response {
    match e {
        Refused::Full => no(StatusCode::PAYLOAD_TOO_LARGE, "too_large", crate::tx!("error.support_files_full")),
        Refused::TooMany => no(StatusCode::TOO_MANY_REQUESTS, "rate_limited", crate::tx!("upload.err.too_many")),
        Refused::Broken => no(StatusCode::INTERNAL_SERVER_ERROR, "internal", crate::tx!("upload.err.store")),
    }
}

pub fn text<'a>(h: &'a HeaderMap, k: &str) -> &'a str {
    h.get(k).and_then(|v| v.to_str().ok()).unwrap_or("")
}

/// `GET /support/files/{id}/{name}?e&s`.
pub async fn serve(State(app): State<Arc<App>>, Path((id, _)): Path<(String, String)>, Query(q): Query<HashMap<String, String>>) -> Response {
    let until = q.get("e").and_then(|e| e.parse::<i64>().ok()).unwrap_or(0);
    let sig = q.get("s").cloned().unwrap_or_default();
    let found = tokio::task::spawn_blocking(move || {
        if !id_ok(&id) {
            return None;
        }
        let k = key(&app.db.lock().unwrap()).ok()?;
        address_ok(&k, &id, until, &sig, now_ms()).then(|| read(&app, &id)).flatten()
    })
    .await;
    let Ok(Some((name, mime, bytes))) = found else { return StatusCode::NOT_FOUND.into_response() };
    let inline = crate::http::inline_ok(&mime);
    let enc = percent_encoding::utf8_percent_encode(&name, percent_encoding::NON_ALPHANUMERIC);
    let mut r = bytes.into_response();
    let h = r.headers_mut();
    let kind = if inline { mime.as_str() } else { "application/octet-stream" };
    h.insert(header::CONTENT_TYPE, HeaderValue::from_str(kind).unwrap_or(HeaderValue::from_static("application/octet-stream")));
    if let Ok(v) = HeaderValue::from_str(&format!("{}; filename*=UTF-8''{enc}", if inline { "inline" } else { "attachment" })) {
        h.insert(header::CONTENT_DISPOSITION, v);
    }
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=86400"));
    h.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("default-src 'none'; sandbox"));
    h.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    // The address is the permission; the app and the widget are on other origins.
    h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    r
}

/// `POST /api/support/files/{ws}`: an agent's upload (the body is the file, its name in
/// `X-Filename`), for `support.msg.send {files}`.
pub async fn agent_upload(State(app): State<Arc<App>>, Path(ws): Path<i64>, headers: HeaderMap, body: Bytes) -> Response {
    let Some(user) = crate::http::bearer(&headers).and_then(|t| crate::api::user_for_token(&app, t)) else {
        return no(StatusCode::UNAUTHORIZED, "unauthorized", crate::tx!("error.login_first"));
    };
    if !app.cfg.support.enabled || !crate::api::support::may_write(&app, ws, user.id) {
        return no(StatusCode::NOT_FOUND, "not_found", crate::tx!("error.support_not_found"));
    }
    if body.is_empty() {
        return no(StatusCode::BAD_REQUEST, "bad_request", crate::tx!("upload.err.empty"));
    }
    if body.len() as u64 > app.cfg.max_upload_bytes() || body.len() > MAX_CHANNEL {
        return no(StatusCode::PAYLOAD_TOO_LARGE, "too_large", crate::tx!("upload.err.too_large"));
    }
    let r = tokio::task::spawn_blocking(move || {
        store(&app, &New { ws, inbox: None, owner: &format!("u:{}", user.id), name: &clean_name(text(&headers, "x-filename")), mime: text(&headers, "content-type") }, &body)
    })
    .await;
    match r {
        Ok(Ok(f)) => Json(json!({"file": f})).into_response(),
        Ok(Err(e)) => refusal(e),
        Err(_) => refusal(Refused::Broken),
    }
}

fn from_site(resp: &mut Response, origin: &str) {
    let h = resp.headers_mut();
    if let Ok(v) = HeaderValue::from_str(origin) {
        h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, v);
    }
    h.insert(header::VARY, HeaderValue::from_static("Origin"));
    h.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, HeaderValue::from_static("content-type, x-filename, x-visitor"));
    h.insert(header::ACCESS_CONTROL_ALLOW_METHODS, HeaderValue::from_static("POST, OPTIONS"));
    h.insert(header::ACCESS_CONTROL_MAX_AGE, HeaderValue::from_static("600"));
}

/// `OPTIONS /support/widget/files?key=…`: the browser asks before a visitor's upload.
pub async fn visitor_ask(State(app): State<Arc<App>>, Query(q): Query<HashMap<String, String>>, headers: HeaderMap) -> Response {
    let Some((_, _, origin)) = crate::widget::site(&app, &q, &headers) else { return StatusCode::FORBIDDEN.into_response() };
    let mut r = StatusCode::NO_CONTENT.into_response();
    from_site(&mut r, &origin);
    r
}

/// `POST /support/widget/files?key=…`: a visitor's upload, from one of the inbox's sites, with
/// their token in `X-Visitor`; for the widget's `msg {files}`.
pub async fn visitor_upload(State(app): State<Arc<App>>, Query(q): Query<HashMap<String, String>>, headers: HeaderMap, ext: axum::http::Extensions, body: Bytes) -> Response {
    let Some((ws, inbox, origin)) = crate::widget::site(&app, &q, &headers) else { return StatusCode::FORBIDDEN.into_response() };
    let mut r = visitor_store(app, ws, inbox, headers, ext, body).await;
    from_site(&mut r, &origin);
    r
}

async fn visitor_store(app: Arc<App>, ws: i64, inbox: i64, headers: HeaderMap, ext: axum::http::Extensions, body: Bytes) -> Response {
    let refuse = |s: StatusCode, code: &str| (s, Json(json!({"error": code}))).into_response();
    let Some(owner) = crate::widget::visitor_owner(&app, inbox, text(&headers, "x-visitor")) else { return refuse(StatusCode::UNAUTHORIZED, "error") };
    if body.is_empty() {
        return refuse(StatusCode::BAD_REQUEST, "error");
    }
    if body.len() > MAX_VISITOR || body.len() as u64 > app.cfg.max_upload_bytes() {
        return refuse(StatusCode::PAYLOAD_TOO_LARGE, "too_big");
    }
    let name = clean_name(text(&headers, "x-filename"));
    if risky(&name) {
        return refuse(StatusCode::UNSUPPORTED_MEDIA_TYPE, "file_kind");
    }
    // No account is needed for this: held to a few a minute, by visitor and by address.
    let ip = util::addr_key(&util::client_ip(&headers, &ext).unwrap_or_default());
    if !util::ip_allow("widget_file", &owner, 12, 60_000) || !util::ip_allow("widget_file_ip", &ip, 60, 600_000) || !util::ip_allow("widget_file_inbox", &inbox.to_string(), 300, 60_000) {
        return refuse(StatusCode::TOO_MANY_REQUESTS, "too_fast");
    }
    let r = tokio::task::spawn_blocking(move || store(&app, &New { ws, inbox: Some(inbox), owner: &owner, name: &name, mime: text(&headers, "content-type") }, &body)).await;
    match r {
        Ok(Ok(f)) => Json(json!({"file": f["id"]})).into_response(),
        Ok(Err(Refused::Full)) => refuse(StatusCode::INSUFFICIENT_STORAGE, "error"),
        Ok(Err(Refused::TooMany)) => refuse(StatusCode::TOO_MANY_REQUESTS, "too_fast"),
        _ => refuse(StatusCode::INTERNAL_SERVER_ERROR, "error"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_signed_and_run_out() {
        let k = [7u8; 32];
        let id = "a".repeat(32);
        let now = 1_800_000_000_000;
        let a = address(&k, &id, "Fatura 1.pdf", now);
        let (path, q) = a.split_once('?').unwrap();
        assert_eq!(path, format!("/support/files/{id}/Fatura%201%2Epdf"));
        let e: i64 = q.split('&').next().unwrap()[2..].parse().unwrap();
        let s = &q.split_once("&s=").unwrap().1;
        assert!(address_ok(&k, &id, e, s, now));
        assert!(address_ok(&k, &id, e, s, now + 86_400_000 - 1000), "at least a day");
        assert!(!address_ok(&k, &id, e, s, now + 2 * 86_400_000 + 1000), "two days at most");
        assert!(!address_ok(&k, &"b".repeat(32), e, s, now), "another file");
        assert!(!address_ok(&k, &id, e + 86_400, s, now), "longer than signed");
        assert!(!address_ok(&[8u8; 32], &id, e, s, now), "another key");
        assert!(!address_ok(&k, &id, e, "", now));
        assert_eq!(a, address(&k, &id, "Fatura 1.pdf", now + 1000), "the same all day");
    }

    #[test]
    fn programs_are_not_taken() {
        for n in ["a.exe", "fatura.pdf.EXE", "x.js", "x.exe. ", "x.lnk", "sayfa.html", "resim.svg", "makro.xlsm", "u.apk"] {
            assert!(risky(n), "{n}");
        }
        for n in ["fatura.pdf", "resim.png", "exe", "tablo.xlsx", "not.txt", "ses.ogg", "arsiv.zip"] {
            assert!(!risky(n), "{n}");
        }
    }

    #[test]
    fn types_are_known_ones() {
        assert_eq!(kind_of(b"<html>", "text/html").0, "application/octet-stream");
        assert_eq!(kind_of(b"x", "image/svg+xml").0, "application/octet-stream");
        assert_eq!(kind_of(b"not a picture", "image/png").0, "application/octet-stream");
        assert_eq!(kind_of(b"%PDF", "application/pdf; x=1").0, "application/pdf");
    }

    #[test]
    fn id_lists() {
        let a = "a".repeat(32);
        assert_eq!(ids(None), Some(vec![]));
        assert_eq!(ids(Some(&json!([a]))), Some(vec![a.clone()]));
        assert_eq!(ids(Some(&json!([a, a]))), None);
        assert_eq!(ids(Some(&json!(["../../etc/passwd"]))), None);
        assert_eq!(ids(Some(&json!("x"))), None);
    }
}
