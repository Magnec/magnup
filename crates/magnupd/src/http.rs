//! HTTP endpoints: server info, uploads, avatars, media.

use crate::util::{self, now_ms};
use crate::{api, db, App};
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use std::sync::Arc;

/// An error answer; `msg` may be a deferred text (rendered by the HTTP layer in the
/// language the request asks for, crate::i18n).
fn err(status: StatusCode, code: &str, msg: impl AsRef<str>) -> Response {
    (status, Json(json!({"err": {"code": code, "msg": msg.as_ref()}}))).into_response()
}

pub(crate) fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers.get(header::AUTHORIZATION)?.to_str().ok()?.strip_prefix("Bearer ").map(str::trim)
}

pub async fn info(State(app): State<Arc<App>>) -> impl IntoResponse {
    ([(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")], Json(app.info()))
}

/// The browser SDK for game pages (karar 0043, docs/OYUN-API.md): any site may load it.
/// The bot libraries (karar 0047 §4), for any site and any machine.
pub async fn bot_sdk_js() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8"), (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"), (header::CACHE_CONTROL, "public, max-age=3600")],
        include_str!("../../../sdk/js/magnup.js"),
    )
}

pub async fn bot_sdk_py() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/x-python; charset=utf-8"), (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"), (header::CACHE_CONTROL, "public, max-age=3600")],
        include_str!("../../../sdk/python/magnup.py"),
    )
}

pub async fn game_sdk() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "text/javascript; charset=utf-8"),
            (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
            (header::CACHE_CONTROL, "public, max-age=3600"),
        ],
        include_str!("../../../oyun-sdk/magnup-oyun.js"),
    )
}

fn image_dims(bytes: &[u8]) -> Option<(image::ImageFormat, (u32, u32))> {
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    let format = reader.format()?;
    let dims = reader.into_dimensions().ok()?;
    Some((format, dims))
}

/// A picture's real type and size; None when it is not one that is shown.
pub(crate) fn picture(bytes: &[u8]) -> Option<(&'static str, (u32, u32))> {
    let (f, d) = image_dims(bytes)?;
    let m = mime_for_format(f);
    m.starts_with("image/").then_some((m, d))
}

fn mime_for_format(f: image::ImageFormat) -> &'static str {
    match f {
        image::ImageFormat::Png => "image/png",
        image::ImageFormat::Jpeg => "image/jpeg",
        image::ImageFormat::Gif => "image/gif",
        image::ImageFormat::WebP => "image/webp",
        _ => "application/octet-stream",
    }
}

pub(crate) fn clean_filename(raw: &str) -> String {
    let decoded = percent_encoding::percent_decode_str(raw).decode_utf8_lossy().to_string();
    let base = decoded.rsplit(['/', '\\']).next().unwrap_or("").trim();
    // Without server-text markers (crate::i18n): a name is never rendered as a server text.
    let cleaned: String = base.chars().filter(|c| !c.is_control() && !matches!(*c, crate::i18n::OPEN | crate::i18n::SEP | crate::i18n::CLOSE)).take(120).collect();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        "dosya".into()
    } else {
        cleaned
    }
}

pub async fn upload(State(app): State<Arc<App>>, headers: HeaderMap, body: Bytes) -> Response {
    let Some(user) = bearer(&headers).and_then(|t| api::user_for_token(&app, t)) else {
        return err(StatusCode::UNAUTHORIZED, "unauthorized", tx!("error.login_first"));
    };
    // A guest only where they may send files, and not much (karar 0064).
    let guest = user.kind == "guest";
    if guest && !crate::guests::get(&app.db.lock().unwrap(), user.id).is_ok_and(|g| g.is_some_and(|g| g.can(crate::guests::FILES))) {
        return err(StatusCode::FORBIDDEN, "forbidden", tx!("guest.err.not_allowed"));
    }
    let size = body.len() as u64;
    if size == 0 {
        return err(StatusCode::BAD_REQUEST, "bad_request", tx!("upload.err.empty"));
    }
    if size > app.cfg.max_upload_bytes() {
        return err(StatusCode::PAYLOAD_TOO_LARGE, "too_large", tx!("upload.err.too_large"));
    }
    let quota = app.cfg.limits.user_quota_mb.min(if guest { 100 } else { u64::MAX }) * 1024 * 1024;
    let used = db::user_upload_total(&app.db.lock().unwrap(), user.id).unwrap_or(0);
    if used + size > quota {
        return err(StatusCode::PAYLOAD_TOO_LARGE, "too_large", tx!("upload.err.quota"));
    }
    let name = clean_filename(headers.get("x-filename").and_then(|v| v.to_str().ok()).unwrap_or("dosya"));
    let mut mime = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|m| m.split(';').next().unwrap_or("").trim().to_lowercase())
        .filter(|m| !m.is_empty() && m.len() < 100)
        .unwrap_or_else(|| "application/octet-stream".into());
    let mut dims = None;
    if let Some((format, d)) = image_dims(&body) {
        let m = mime_for_format(format);
        if m != "application/octet-stream" {
            mime = m.into();
            dims = Some(d);
        }
    } else if mime.starts_with("image/") {
        // Claims to be an image but is not one we understand: store as a plain file.
        mime = "application/octet-stream".into();
    }
    let id: String = util::new_token().chars().take(22).collect();
    let path = app.files_dir().join(&id);
    if let Err(e) = tokio::fs::write(&path, &body).await {
        tracing::error!("dosya yazılamadı {}: {e}", path.display());
        return err(StatusCode::INTERNAL_SERVER_ERROR, "internal", tx!("upload.err.store"));
    }
    let rel = id.clone();
    // The total is checked again with the insert under one lock: parallel uploads that
    // passed the first check cannot together go over the quota.
    let stored = {
        let c = app.db.lock().unwrap();
        if db::user_upload_total(&c, user.id).unwrap_or(0) + size > quota {
            Err(None)
        } else {
            db::insert_attachment(&c, &id, user.id, &name, size, &mime, dims, &rel, now_ms()).map_err(Some)
        }
    };
    if let Err(None) = stored {
        let _ = tokio::fs::remove_file(&path).await;
        return err(StatusCode::PAYLOAD_TOO_LARGE, "too_large", tx!("upload.err.quota"));
    }
    if let Err(Some(e)) = stored {
        tracing::error!("ek kaydedilemedi: {e}");
        let _ = std::fs::remove_file(&path);
        return err(StatusCode::INTERNAL_SERVER_ERROR, "internal", tx!("upload.err.store"));
    }
    let att = magnup_proto::Attachment {
        url: db::media_url(&app.public_url(), &id, &name),
        id,
        name,
        size,
        mime,
        width: dims.map(|d| d.0),
        height: dims.map(|d| d.1),
    };
    Json(json!({ "attachment": att })).into_response()
}

/// Memory budget, in MiB of decoded pixels, shared by all avatar decodes running at once
/// (member avatars and IRC pictures). Each decode takes permits for its picture's size
/// (4 bytes a pixel, at least [`AVATAR_MIN_PERMITS`]) before it starts, so the work in flight
/// stays bounded however many requests arrive; a picture larger than the whole budget is
/// refused.
const AVATAR_BUDGET_MIB: u32 = 192;
const AVATAR_MIN_PERMITS: u32 = 16;
/// How long a request waits for room in the budget before it is turned away.
const AVATAR_WAIT: std::time::Duration = std::time::Duration::from_secs(20);
static AVATAR_BUDGET: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(AVATAR_BUDGET_MIB as usize);

/// Permits (MiB) a picture of `w`×`h` needs, or None when it exceeds the budget.
fn avatar_permits(w: u32, h: u32) -> Option<u32> {
    let mib = (u64::from(w) * u64::from(h) * 4).div_ceil(1024 * 1024);
    (mib <= u64::from(AVATAR_BUDGET_MIB)).then(|| (mib as u32).max(AVATAR_MIN_PERMITS))
}

enum AvatarErr {
    NotImage,
    Busy,
}

/// Decodes and shrinks a picture into an avatar inside the shared budget.
async fn avatar_job(body: Bytes) -> Result<Vec<u8>, AvatarErr> {
    avatar_job_within(body, AVATAR_WAIT).await
}

async fn avatar_job_within(body: Bytes, wait: std::time::Duration) -> Result<Vec<u8>, AvatarErr> {
    let Some((_, (w, h))) = image_dims(&body) else { return Err(AvatarErr::NotImage) };
    if w == 0 || h == 0 || w > 8000 || h > 8000 {
        return Err(AvatarErr::NotImage);
    }
    let permits = avatar_permits(w, h).ok_or(AvatarErr::NotImage)?;
    let Ok(Ok(permit)) = tokio::time::timeout(wait, AVATAR_BUDGET.acquire_many(permits)).await else { return Err(AvatarErr::Busy) };
    let res = tokio::task::spawn_blocking(move || {
        let r = make_avatar(&body);
        drop(permit);
        r
    })
    .await;
    match res {
        Ok(Ok(png)) => Ok(png),
        _ => Err(AvatarErr::NotImage),
    }
}

fn avatar_err(e: AvatarErr) -> Response {
    match e {
        AvatarErr::NotImage => err(StatusCode::BAD_REQUEST, "bad_request", tx!("upload.err.not_image")),
        AvatarErr::Busy => err(StatusCode::SERVICE_UNAVAILABLE, "rate_limited", tx!("upload.err.too_many")),
    }
}

/// Crops to a centred square and scales to 256×256 PNG. The square is a view of the
/// decoded picture (no full-size copy); large pictures are first reduced with a cheap
/// area filter, then finished with Lanczos3.
fn make_avatar(bytes: &[u8]) -> Result<Vec<u8>, String> {
    use image::GenericImageView;
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().map_err(|e| e.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8000);
    limits.max_image_height = Some(8000);
    limits.max_alloc = Some(u64::from(AVATAR_BUDGET_MIB) * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode().map_err(|e| e.to_string())?;
    let side = img.width().min(img.height());
    let x = (img.width() - side) / 2;
    let y = (img.height() - side) / 2;
    let square = img.view(x, y, side, side);
    let small = if side > 1024 {
        let mid = image::imageops::thumbnail(&*square, 512, 512);
        image::imageops::resize(&mid, 256, 256, image::imageops::FilterType::Lanczos3)
    } else {
        image::imageops::resize(&*square, 256, 256, image::imageops::FilterType::Lanczos3)
    };
    drop(img);
    let mut out = Vec::new();
    small.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(out)
}

pub async fn avatar(State(app): State<Arc<App>>, headers: HeaderMap, body: Bytes) -> Response {
    let Some(user) = bearer(&headers).and_then(|t| api::user_for_token(&app, t)) else {
        return err(StatusCode::UNAUTHORIZED, "unauthorized", tx!("error.login_first"));
    };
    if user.kind == "guest" {
        return err(StatusCode::FORBIDDEN, "forbidden", tx!("guest.err.not_allowed"));
    }
    if body.is_empty() {
        // An empty body removes the avatar.
        set_avatar_file(&app, user.id, None);
        api::profile_changed(&app, user.id);
        let u = db::user_by_id(&app.db.lock().unwrap(), user.id).ok().flatten().map(|u| u.to_proto(&app.public_url()));
        return Json(json!({ "user": u })).into_response();
    }
    if body.len() > 10 * 1024 * 1024 {
        return err(StatusCode::PAYLOAD_TOO_LARGE, "too_large", tx!("upload.err.image_10mb"));
    }
    // A member changes their picture now and then: 20 an hour.
    if !util::ip_allow("avatar", &user.id.to_string(), 20, 3_600_000) {
        return err(StatusCode::TOO_MANY_REQUESTS, "rate_limited", tx!("upload.err.too_many"));
    }
    let png = match avatar_job(body).await {
        Ok(png) => png,
        Err(e) => return avatar_err(e),
    };
    let hash = util::sha256_hex_bytes(&png);
    let app2 = app.clone();
    let stored = tokio::task::spawn_blocking(move || set_avatar_file(&app2, user.id, Some((&hash, &png)))).await.unwrap_or(false);
    if !stored {
        return err(StatusCode::INTERNAL_SERVER_ERROR, "internal", tx!("upload.err.avatar_store"));
    }
    api::profile_changed(&app, user.id);
    let u = db::user_by_id(&app.db.lock().unwrap(), user.id).ok().flatten().map(|u| u.to_proto(&app.public_url()));
    Json(json!({ "user": u })).into_response()
}

/// Avatar files and the rows naming them change together under this lock, so a file is
/// never removed while another account is about to point at the same picture.
static AVATAR_FILES: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// An avatar file name: the picture's SHA-256 in hex.
fn avatar_hash_ok(h: &str) -> bool {
    h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

/// Gives `user` a new avatar (`Some((hash, png))`) or none, and removes the old picture's
/// file when no account uses it any more (4.1). False when the file could not be written.
pub fn set_avatar_file(app: &App, user: i64, new: Option<(&str, &[u8])>) -> bool {
    let _g = AVATAR_FILES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((hash, png)) = new {
        if let Err(e) = std::fs::write(app.avatars_dir().join(format!("{hash}.png")), png) {
            tracing::error!("avatar yazılamadı: {e}");
            return false;
        }
    }
    let c = app.db.lock().unwrap();
    let old = db::user_by_id(&c, user).ok().flatten().and_then(|u| u.avatar);
    let _ = db::set_avatar(&c, user, new.map(|(h, _)| h));
    if let Some(old) = old.filter(|o| Some(o.as_str()) != new.map(|(h, _)| h)) {
        remove_avatar_if_unused(app, &c, &old);
    }
    true
}

/// Removes the file of avatar `hash` when no account names it. Call with AVATAR_FILES held.
fn remove_avatar_if_unused(app: &App, c: &rusqlite::Connection, hash: &str) {
    if !avatar_hash_ok(hash) {
        return;
    }
    let used = c.query_row("SELECT 1 FROM users WHERE avatar = ?1 LIMIT 1", [hash], |_| Ok(())).is_ok();
    if !used {
        let _ = std::fs::remove_file(app.avatars_dir().join(format!("{hash}.png")));
    }
}

/// After an account let go of avatar `hash` some other way (deletion): its file goes when
/// unused.
pub fn forget_avatar(app: &App, hash: &str) {
    let _g = AVATAR_FILES.lock().unwrap_or_else(|e| e.into_inner());
    let c = app.db.lock().unwrap();
    remove_avatar_if_unused(app, &c, hash);
}

/// Hourly: avatar files no account names (left from before 4.1, or a failed upload) go
/// once they are an hour old; IRC pictures not uploaded again for `irc_avatar_days` go.
pub fn sweep_pictures(app: &App) {
    let hour = std::time::Duration::from_secs(3600);
    let old_enough = |e: &std::fs::DirEntry, age: std::time::Duration| e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).is_some_and(|d| d > age);
    {
        let _g = AVATAR_FILES.lock().unwrap_or_else(|e| e.into_inner());
        let used: std::collections::HashSet<String> = {
            let c = app.db.lock().unwrap();
            let mut st = match c.prepare("SELECT DISTINCT avatar FROM users WHERE avatar IS NOT NULL") {
                Ok(st) => st,
                Err(_) => return,
            };
            let rows = st.query_map([], |r| r.get::<_, String>(0)).map(|r| r.filter_map(Result::ok).collect());
            match rows {
                Ok(set) => set,
                Err(_) => return,
            }
        };
        if let Ok(dir) = std::fs::read_dir(app.avatars_dir()) {
            for e in dir.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                let Some(hash) = name.strip_suffix(".png").filter(|h| avatar_hash_ok(h)) else { continue };
                if !used.contains(hash) && old_enough(&e, hour) {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
    }
    let days = app.settings().irc_avatar_days.max(1) as u64;
    if let Ok(dir) = std::fs::read_dir(app.irc_avatars_dir()) {
        for e in dir.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let ok = name.strip_suffix(".png").is_some_and(irc_id_ok);
            if ok && old_enough(&e, std::time::Duration::from_secs(days * 86_400)) {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

// ---- Profile pictures for Magnup users on IRC (karar 0043)
//
// A Magnup app connected to an IRC network uploads its picture here and gets a short id
// back; on IRC it shares only the id (message tag `+magnup.com/avatar`, or a CTCP
// MAGNUPPROFILE answer). Other Magnup apps fetch the picture by id. No account is
// needed, so uploads are limited per address and in all.

const IRC_AVATARS_MAX: usize = 100_000;

fn irc_avatars_on(app: &App) -> Option<Response> {
    (!app.settings().irc_avatars).then(|| err(StatusCode::NOT_FOUND, "not_found", tx!("upload.err.no_irc_avatars")))
}

fn irc_id_ok(id: &str) -> bool {
    id.len() == 32 && id.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

pub async fn irc_avatar_preflight() -> Response {
    (
        [
            (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
            (header::ACCESS_CONTROL_ALLOW_METHODS, "POST, OPTIONS"),
            (header::ACCESS_CONTROL_ALLOW_HEADERS, "content-type"),
        ],
        StatusCode::NO_CONTENT,
    )
        .into_response()
}

pub async fn irc_avatar_upload(State(app): State<Arc<App>>, headers: HeaderMap, ext: axum::http::Extensions, body: Bytes) -> Response {
    if let Some(r) = irc_avatars_on(&app) {
        return r;
    }
    if body.is_empty() || body.len() > 2 * 1024 * 1024 {
        return err(StatusCode::PAYLOAD_TOO_LARGE, "too_large", tx!("upload.err.image_2mb"));
    }
    // 20 an hour from one address, 1000 an hour in all. X-Forwarded-For counts only when
    // it comes from a proxy on this machine or network (anyone can write the header).
    // IPv6 addresses count per /64 (one host usually has the whole block).
    let who = util::addr_key(&util::client_ip(&headers, &ext).unwrap_or_default());
    {
        let mut g = app.irc_avatar_uploads.lock().unwrap();
        if g.0.elapsed() > std::time::Duration::from_secs(3600) {
            *g = (std::time::Instant::now(), Default::default(), 0);
        }
        let (_, per, total) = &mut *g;
        let mine = per.entry(who).or_insert(0);
        if *mine >= 20 || *total >= 1000 {
            return err(StatusCode::TOO_MANY_REQUESTS, "rate_limited", tx!("upload.err.too_many"));
        }
        *mine += 1;
        *total += 1;
    }
    let png = match avatar_job(body).await {
        Ok(png) => png,
        Err(e) => return avatar_err(e),
    };
    let id = util::sha256_hex_bytes(&png)[..32].to_string();
    let dir = app.irc_avatars_dir();
    let path = dir.join(format!("{id}.png"));
    if path.exists() {
        // Uploaded again (the app does at start): the picture is in use, its age starts
        // over (pictures not uploaded for `irc_avatar_days` are removed).
        let _ = std::fs::File::options().append(true).open(&path).and_then(|f| f.set_modified(std::time::SystemTime::now()));
    } else {
        let count = std::fs::read_dir(&dir).map(|d| d.count()).unwrap_or(0);
        if count >= IRC_AVATARS_MAX {
            return err(StatusCode::INSUFFICIENT_STORAGE, "too_large", tx!("upload.err.store_full"));
        }
        if let Err(e) = tokio::fs::write(&path, &png).await {
            tracing::error!("IRC avatarı yazılamadı: {e}");
            return err(StatusCode::INTERNAL_SERVER_ERROR, "internal", tx!("upload.err.picture_store"));
        }
    }
    ([(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")], Json(json!({ "id": id, "url": format!("{}/api/irc-avatar/{id}.png", app.public_url()) }))).into_response()
}

pub async fn irc_avatar_get(State(app): State<Arc<App>>, Path(file): Path<String>) -> Response {
    if let Some(r) = irc_avatars_on(&app) {
        return r;
    }
    let Some(id) = file.strip_suffix(".png").filter(|i| irc_id_ok(i)) else { return StatusCode::NOT_FOUND.into_response() };
    let Ok(bytes) = tokio::fs::read(app.irc_avatars_dir().join(format!("{id}.png"))).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    (
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::CACHE_CONTROL, "public, max-age=86400"),
            (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
        ],
        bytes,
    )
        .into_response()
}

/// Someone finds a picture unsuitable: it goes to the audit log, where an admin can
/// look at it and remove it (Yönetim → Ayarlar).
pub async fn irc_avatar_report(State(app): State<Arc<App>>, Path(id): Path<String>, headers: HeaderMap, ext: axum::http::Extensions, body: Bytes) -> Response {
    if let Some(r) = irc_avatars_on(&app) {
        return r;
    }
    if !irc_id_ok(&id) || !app.irc_avatars_dir().join(format!("{id}.png")).exists() {
        return StatusCode::NOT_FOUND.into_response();
    }
    // No account is needed: 10 reports an hour from one address (IPv6 per /64), 500 in all,
    // and one report a day for the same picture is enough.
    let who = util::addr_key(&util::client_ip(&headers, &ext).unwrap_or_default());
    if !util::ip_allow("irc_avatar_report", &who, 10, 3_600_000) || !util::ip_allow("irc_avatar_report", "*", 500, 3_600_000) {
        return err(StatusCode::TOO_MANY_REQUESTS, "rate_limited", tx!("upload.err.too_many"));
    }
    if !util::ip_allow("irc_avatar_report_id", &id, 1, 86_400_000) {
        return ([(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")], Json(json!({}))).into_response();
    }
    let reason: String = serde_json::from_slice::<serde_json::Value>(&body)
        .ok()
        .and_then(|v| v["reason"].as_str().map(|s| s.chars().take(300).collect()))
        .unwrap_or_default();
    let _ = crate::audit::log(&app.db.lock().unwrap(), 0, "irc_avatar.report", Some(&id), json!({ "reason": reason }));
    ([(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")], Json(json!({}))).into_response()
}

/// Admin: remove an IRC picture (by id or its address).
pub fn irc_avatar_remove(app: &App, id_or_url: &str) -> bool {
    let id = id_or_url.trim().rsplit('/').next().unwrap_or("").trim_end_matches(".png").to_string();
    irc_id_ok(&id) && std::fs::remove_file(app.irc_avatars_dir().join(format!("{id}.png"))).is_ok()
}

pub(crate) fn inline_ok(mime: &str) -> bool {
    matches!(mime, "image/png" | "image/jpeg" | "image/gif" | "image/webp")
        || mime.starts_with("video/")
        || mime.starts_with("audio/")
}

/// A data export (karar 0039): a secret link that works for a day.
pub async fn media_export(State(app): State<Arc<App>>, Path(file): Path<String>) -> Response {
    let Some(token) = file.strip_suffix(".zip") else { return StatusCode::NOT_FOUND.into_response() };
    if token.len() > 80 || !token.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return StatusCode::NOT_FOUND.into_response();
    }
    let path = app.data_dir().join("exports").join(format!("{token}.zip"));
    let fresh = tokio::fs::metadata(&path).await.ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() <= 86_400);
    if !fresh {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Ok(bytes) = tokio::fs::read(&path).await else { return StatusCode::NOT_FOUND.into_response() };
    let mut resp = bytes.into_response();
    let h = resp.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/zip"));
    h.insert(header::CONTENT_DISPOSITION, HeaderValue::from_static("attachment; filename=\"magnup-verilerim.zip\""));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    resp
}

pub async fn media_file(State(app): State<Arc<App>>, Path((id, _name)): Path<(String, String)>) -> Response {
    if id.len() > 64 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Ok(Some((rel, mime, name))) = db::attachment_file(&app.db.lock().unwrap(), &id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(bytes) = tokio::fs::read(app.files_dir().join(rel)).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let inline = inline_ok(&mime);
    let served_type = if inline { mime.clone() } else { "application/octet-stream".into() };
    let enc = percent_encoding::utf8_percent_encode(&name, percent_encoding::NON_ALPHANUMERIC);
    let disposition = format!("{}; filename*=UTF-8''{enc}", if inline { "inline" } else { "attachment" });
    let mut resp = bytes.into_response();
    let h = resp.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_str(&served_type).unwrap_or(HeaderValue::from_static("application/octet-stream")));
    if let Ok(v) = HeaderValue::from_str(&disposition) {
        h.insert(header::CONTENT_DISPOSITION, v);
    }
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=31536000, immutable"));
    h.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("default-src 'none'; sandbox"));
    resp
}

pub async fn media_avatar(State(app): State<Arc<App>>, Path(file): Path<String>) -> Response {
    let Some(hash) = file.strip_suffix(".png") else { return StatusCode::NOT_FOUND.into_response() };
    if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Ok(bytes) = tokio::fs::read(app.avatars_dir().join(format!("{hash}.png"))).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    (
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
            (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
        ],
        bytes,
    )
        .into_response()
}

// ---- Server identity (karar 0046)

fn decode_limited(bytes: &[u8]) -> Result<image::DynamicImage, String> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().map_err(|e| e.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(10_000);
    limits.max_image_height = Some(10_000);
    limits.max_alloc = Some(384 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().map_err(|e| e.to_string())
}

/// Logo: the centre square, 512 × 512 PNG (transparency kept).
pub fn make_brand_icon(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let img = decode_limited(bytes)?;
    let side = img.width().min(img.height());
    let square = img.crop_imm((img.width() - side) / 2, (img.height() - side) / 2, side, side);
    let out_img = if side > 512 { square.resize_exact(512, 512, image::imageops::FilterType::Lanczos3) } else { square };
    let mut out = Vec::new();
    out_img.to_rgba8().write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Banner: at most 1920 px wide (and 1080 high), JPEG. Too narrow images are refused.
pub fn make_brand_banner(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let img = decode_limited(bytes)?;
    if img.width() < 600 || img.height() < 200 {
        return Err("small".into());
    }
    let img = if img.width() > 1920 || img.height() > 1080 { img.resize(1920, 1080, image::imageops::FilterType::Lanczos3) } else { img };
    let mut out = Vec::new();
    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 86);
    img.to_rgb8().write_with_encoder(enc).map_err(|e| e.to_string())?;
    Ok(out)
}

pub async fn media_brand(State(app): State<Arc<App>>, Path(file): Path<String>) -> Response {
    let (hash, mime) = match file.rsplit_once('.') {
        Some((h, "png")) => (h, "image/png"),
        Some((h, "jpg")) => (h, "image/jpeg"),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Ok(bytes) = tokio::fs::read(app.brand_dir().join(&file)).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    (
        [
            (header::CONTENT_TYPE, mime),
            (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
            (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
        ],
        bytes,
    )
        .into_response()
}

/// Turns an uploaded image into a custom emoji file. Animated GIFs up to 160×160 are kept
/// as they are; everything else becomes a PNG no larger than 128×128.
pub fn make_emoji(bytes: &[u8]) -> Result<(Vec<u8>, &'static str), String> {
    if bytes.len() > 512 * 1024 {
        return Err("too large".into());
    }
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().map_err(|e| e.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(2048);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let format = reader.format();
    let img = reader.decode().map_err(|e| e.to_string())?;
    if format == Some(image::ImageFormat::Gif) && img.width() <= 160 && img.height() <= 160 && bytes.len() <= 256 * 1024 {
        return Ok((bytes.to_vec(), "gif"));
    }
    let small = if img.width() > 128 || img.height() > 128 { img.resize(128, 128, image::imageops::FilterType::Lanczos3) } else { img };
    let mut out = Vec::new();
    small.to_rgba8().write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok((out, "png"))
}

pub async fn media_emoji(State(app): State<Arc<App>>, Path(file): Path<String>) -> Response {
    let (hash, mime) = match (file.strip_suffix(".png"), file.strip_suffix(".gif")) {
        (Some(h), _) => (h, "image/png"),
        (_, Some(h)) => (h, "image/gif"),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Ok(bytes) = tokio::fs::read(app.emoji_dir().join(&file)).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    (
        [
            (header::CONTENT_TYPE, HeaderValue::from_static(mime)),
            (header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=31536000, immutable")),
        ],
        bytes,
    )
        .into_response()
}

/// `POST /api/hooks/{id}/{token}`: posts into the webhook's channel. Magnup, Discord, Slack
/// and AzuraCast bodies are understood (see [`crate::hooks`]).
pub async fn webhook(State(app): State<Arc<App>>, Path((id, token)): Path<(i64, String)>, body: Bytes) -> Response {
    let auth = db::webhook_auth(&app.db.lock().unwrap(), id, &util::sha256_hex(&token)).ok().flatten();
    let Some((user, channel)) = auth else {
        return err(StatusCode::NOT_FOUND, "not_found", tx!("hook.err.unknown"));
    };
    if !app.hook_allowed(id) {
        return err(StatusCode::TOO_MANY_REQUESTS, "rate_limited", tx!("hook.err.rate"));
    }
    // Text from outside never carries server-text markers (crate::i18n); the hooks add
    // their own (AzuraCast lines).
    let body = match std::str::from_utf8(&body) {
        Ok(t) if crate::i18n::may_hold_marker(t) => match serde_json::from_str::<Value>(t) {
            Ok(mut v) => {
                crate::i18n::sanitize_value(&mut v);
                Bytes::from(v.to_string())
            }
            Err(_) => Bytes::from(crate::i18n::sanitize(t).into_owned()),
        },
        _ => body,
    };
    let (text, embeds, card_only) = match crate::hooks::parse(id, &body) {
        Ok(crate::hooks::Hook::Post { text, embeds, card_only }) => (text, embeds, card_only),
        Ok(crate::hooks::Hook::Skip(why)) => return Json(json!({ "skipped": why })).into_response(),
        Err(msg) => return err(StatusCode::BAD_REQUEST, "bad_request", &msg),
    };
    // Link buttons under a webhook's message (karar 0047 §2); nothing answers other clicks.
    let components = match serde_json::from_slice::<Value>(&body).ok().and_then(|v| v.get("components").cloned()) {
        Some(v) => match crate::components::sanitize(&v, true) {
            Ok(c) => c,
            Err(msg) => return err(StatusCode::BAD_REQUEST, "bad_request", &msg),
        },
        None => vec![],
    };
    let mut extra = (!embeds.is_empty()).then(|| json!({ "embeds": embeds }));
    if !components.is_empty() {
        extra.get_or_insert_with(|| json!({}))["components"] = Value::Array(components);
    }
    if card_only {
        if let Some(e) = extra.as_mut() {
            e["card_only"] = json!(true);
        }
    }
    match api::post_from_server_extra(&app, user, channel, &text, extra.as_ref()) {
        Ok(mid) => Json(json!({ "id": mid })).into_response(),
        Err(e) => err(StatusCode::BAD_REQUEST, e.code, &e.msg),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The decode budget covers the whole job: a picture's permits follow its size, and one
    /// larger than the budget is refused before anything is decoded.
    #[test]
    fn avatar_budget() {
        assert_eq!(avatar_permits(256, 256), Some(AVATAR_MIN_PERMITS));
        assert_eq!(avatar_permits(4000, 3000), Some(46));
        assert_eq!(avatar_permits(8000, 6000), Some(184));
        assert_eq!(avatar_permits(8000, 8000), None);
    }

    #[tokio::test]
    async fn avatars_are_made_inside_the_budget() {
        let mut png = Vec::new();
        image::RgbImage::from_pixel(3000, 2000, image::Rgb([10, 200, 90])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let out = avatar_job(Bytes::from(png.clone())).await.ok().unwrap();
        let img = image::load_from_memory(&out).unwrap();
        assert_eq!((img.width(), img.height()), (256, 256));
        assert_eq!(img.to_rgb8().get_pixel(128, 128).0, [10, 200, 90]);
        // While the budget is taken, a request waits and is then turned away.
        let held = AVATAR_BUDGET.acquire_many(AVATAR_BUDGET_MIB).await.unwrap();
        assert!(matches!(avatar_job_within(Bytes::from(png), std::time::Duration::from_millis(200)).await, Err(AvatarErr::Busy)));
        drop(held);
        // A tiny file declaring a huge picture is refused without decoding.
        let mut big = Vec::new();
        image::GrayImage::new(8000, 8000).write_to(&mut std::io::Cursor::new(&mut big), image::ImageFormat::Png).unwrap();
        assert!(big.len() < 2 * 1024 * 1024);
        assert!(matches!(avatar_job(Bytes::from(big)).await, Err(AvatarErr::NotImage)));
    }
}
