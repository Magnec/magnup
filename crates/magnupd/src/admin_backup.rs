//! Yönetim → Yedekler (karar 0046): copies of the database made with SQLite's online
//! backup into `<data>/backups/`, by hand or every few hours; the newest N automatic ones
//! are kept. Backups made by hand ("…-manual.db") are not rotated: only the owner deletes
//! them, and an admin may keep at most `MANUAL_MAX` of them.
//! Restoring is done on the server by hand (see docs/PANEL.md), never from the panel.
//!
//! * `GET    /api/admin/backups` — list and settings
//! * `POST   /api/admin/backups` — make one now
//! * `POST   /api/admin/backups/settings` — `{keep, every_hours}` (owner only)
//! * `GET    /api/admin/backups/{name}` — download (owner only)
//! * `DELETE /api/admin/backups/{name}` — delete (owner only)

use super::*;
use std::path::PathBuf;

fn backup_dir(app: &App) -> PathBuf {
    app.cfg.data_dir.join("backups")
}

/// Backups made with "back up now" carry this before `.db`; rotation leaves them alone.
const MANUAL: &str = "-manual";
/// How many backups made by hand there may be before an admin's "back up now" is refused
/// (the owner's drops the oldest one made by hand instead).
pub(crate) const MANUAL_MAX: usize = 10;

fn is_manual(name: &str) -> bool {
    name.contains(MANUAL)
}

fn valid_name(name: &str) -> bool {
    name.starts_with("magnup-") && name.ends_with(".db") && name.len() < 64 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
}

/// (name, bytes, modified ms), newest first.
pub(crate) fn list_files(app: &App) -> Vec<(String, u64, i64)> {
    let mut out: Vec<(String, u64, i64)> = std::fs::read_dir(backup_dir(app))
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().to_string();
                    if !valid_name(&name) {
                        return None;
                    }
                    let m = e.metadata().ok()?;
                    let at = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as i64;
                    Some((name, m.len(), at))
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort_by(|a, b| b.0.cmp(&a.0));
    out
}

/// The nightly backups that the install script's systemd timer writes (`magnupd-YYYY-MM-DD.db`
/// in /var/backups/magnupd): (count, newest modified ms). Only listed here, never served.
pub(crate) const SYSTEM_DIR: &str = "/var/backups/magnupd";

pub(crate) fn system_backups() -> (usize, Option<i64>) {
    let Ok(rd) = std::fs::read_dir(SYSTEM_DIR) else { return (0, None) };
    let times: Vec<i64> = rd
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n.starts_with("magnupd-") && n.ends_with(".db")
        })
        .filter_map(|e| e.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_millis() as i64))
        .collect();
    (times.len(), times.iter().copied().max())
}

/// "magnup-20261220-143005.db" (UTC).
fn file_name(ms: i64) -> String {
    let secs = ms / 1000;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("magnup-{y:04}{m:02}{d:02}-{:02}{:02}{:02}.db", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// Drops the oldest automatic backups beyond `keep`; backups made by hand stay.
fn rotate(app: &App, keep: usize) {
    let dir = backup_dir(app);
    for (old, _, _) in list_files(app).into_iter().filter(|b| !is_manual(&b.0)).skip(keep.max(1)) {
        let _ = std::fs::remove_file(dir.join(old));
    }
}

/// Makes a backup. An automatic one (`manual == false`) drops the oldest automatic ones
/// beyond `keep`; one made by hand deletes nothing. Blocking: call off the async threads.
pub fn make(app: &App, manual: bool) -> Result<(String, u64), String> {
    let dir = backup_dir(app);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut name = file_name(now_ms());
    if manual {
        name = name.replace(".db", &format!("{MANUAL}.db"));
    }
    // Several in one second (by hand, one after another): a free name.
    let base = name.clone();
    let mut n = 1;
    while dir.join(&name).exists() {
        name = base.replace(".db", &format!("-{n}.db"));
        n += 1;
    }
    let tmp = dir.join(format!(".{name}.part"));
    // A second connection: the online backup copies pages while the server keeps working.
    let src = rusqlite::Connection::open_with_flags(app.cfg.data_dir.join("magnupd.db"), rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("veritabanı açılamadı: {e}"))?;
    src.backup(rusqlite::MAIN_DB, &tmp, None).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("yedek alınamadı: {e}")
    })?;
    std::fs::rename(&tmp, dir.join(&name)).map_err(|e| e.to_string())?;
    let size = std::fs::metadata(dir.join(&name)).map(|m| m.len()).unwrap_or(0);
    if !manual {
        rotate(app, app.settings().backups.keep as usize);
    }
    tracing::info!("yedek alındı: {name} ({size} bayt)");
    Ok((name, size))
}

/// From the minute job: a backup when the last one is older than the chosen interval.
pub fn auto(app: &Arc<App>) {
    let every = app.settings().backups.every_hours;
    if every == 0 {
        return;
    }
    let last = list_files(app).into_iter().map(|b| b.2).max().unwrap_or(0);
    if now_ms() - last < every as i64 * 3_600_000 {
        return;
    }
    match make(app, false) {
        Ok((name, _)) => {
            let _ = crate::audit::log(&app.db.lock().unwrap(), 0, "backup.auto", Some(&name), json!({}));
        }
        Err(e) => tracing::error!("otomatik yedek: {e}"),
    }
}

fn listing(app: &App) -> Value {
    let st = app.settings().backups;
    let files: Vec<Value> = list_files(app).into_iter().map(|(n, b, at)| json!({"manual": is_manual(&n), "name": n, "bytes": b, "created": at})).collect();
    let (sys_count, sys_last) = system_backups();
    json!({ "backups": files, "keep": st.keep, "every_hours": st.every_hours, "dir": backup_dir(app).display().to_string(),
            "system": {"dir": SYSTEM_DIR, "count": sys_count, "last": sys_last} })
}

pub async fn list(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    admin_user(&app, &headers)?;
    Ok(Json(listing(&app)))
}

/// Why a backup by hand was not made.
enum ManualErr {
    /// `MANUAL_MAX` backups by hand already, and the caller is not the owner.
    Full,
    Failed(String),
}

/// One backup by hand at a time: the count check and the new file belong together, so
/// several "back up now" at once cannot go past `MANUAL_MAX` (TUR-24).
static MANUAL_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Makes a backup by hand, keeping at most `MANUAL_MAX` of them: an admin's is refused
/// when they are full, the owner's drops the oldest instead. Blocking.
fn make_manual(app: &App, owner: bool) -> Result<(String, u64), ManualErr> {
    let _one = MANUAL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let manual: Vec<String> = list_files(app).into_iter().map(|b| b.0).filter(|n| is_manual(n)).collect();
    if manual.len() >= MANUAL_MAX {
        if !owner {
            return Err(ManualErr::Full);
        }
        let dir = backup_dir(app);
        for old in manual.iter().skip(MANUAL_MAX - 1) {
            let _ = std::fs::remove_file(dir.join(old));
        }
    }
    make(app, true).map_err(ManualErr::Failed)
}

pub async fn create(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    let me = admin_user(&app, &headers)?;
    // Backups made by hand are never rotated, so "back up now" cannot push the owner's
    // older backups out; an admin may make only a limited number of them.
    let a = app.clone();
    let owner = me.role == "owner";
    let (name, size) = match tokio::task::spawn_blocking(move || make_manual(&a, owner)).await.map_err(internal)? {
        Ok(v) => v,
        Err(ManualErr::Full) => return Err(fail(StatusCode::FORBIDDEN, tx!("admin.backup.err.manual_full", n = MANUAL_MAX))),
        Err(ManualErr::Failed(e)) => return Err(fail(StatusCode::INTERNAL_SERVER_ERROR, tx!("admin.backup.err.failed", e = e))),
    };
    let _ = crate::audit::log(&app.db.lock().unwrap(), me.id, "backup.create", Some(&name), json!({"bytes": size}));
    let mut v = listing(&app);
    v["made"] = json!(name);
    Ok(Json(v))
}

#[derive(Deserialize)]
pub struct BackupSettingsReq {
    keep: u32,
    every_hours: u32,
}

pub async fn save_settings(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<BackupSettingsReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    // Fewer to keep (or no automatic backups) deletes or stops backups: the owner's call.
    if me.role != "owner" {
        return Err(fail(StatusCode::FORBIDDEN, tx!("admin.backup.err.owner_settings")));
    }
    if !(1..=100).contains(&req.keep) {
        return Err(bad(tx!("admin.backup.err.keep")));
    }
    if !matches!(req.every_hours, 0 | 6 | 12 | 24 | 48 | 168) {
        return Err(bad(tx!("admin.backup.err.interval")));
    }
    let mut st = app.settings();
    st.backups.keep = req.keep;
    st.backups.every_hours = req.every_hours;
    app.save_settings(st).map_err(internal)?;
    // Fewer to keep: drop the extras now.
    rotate(&app, req.keep as usize);
    let _ = crate::audit::log(&app.db.lock().unwrap(), me.id, "backup.settings", None, json!({"keep": req.keep, "every_hours": req.every_hours}));
    Ok(Json(listing(&app)))
}

fn owner_only(me: &db::UserRow) -> Result<(), Response> {
    if me.role != "owner" {
        return Err(fail(StatusCode::FORBIDDEN, tx!("admin.backup.err.owner")));
    }
    Ok(())
}

pub async fn download(State(app): State<Arc<App>>, headers: HeaderMap, Path(name): Path<String>) -> Response {
    let me = match admin_user(&app, &headers) {
        Ok(m) => m,
        Err(r) => return r,
    };
    if let Err(r) = owner_only(&me) {
        return r;
    }
    if !valid_name(&name) {
        return fail(StatusCode::NOT_FOUND, tx!("admin.backup.err.not_found"));
    }
    let Ok(bytes) = tokio::fs::read(backup_dir(&app).join(&name)).await else {
        return fail(StatusCode::NOT_FOUND, tx!("admin.backup.err.not_found"));
    };
    let _ = crate::audit::log(&app.db.lock().unwrap(), me.id, "backup.download", Some(&name), json!({}));
    (
        [
            (header::CONTENT_TYPE, "application/vnd.sqlite3".to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{name}\"")),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        bytes,
    )
        .into_response()
}

pub async fn remove(State(app): State<Arc<App>>, headers: HeaderMap, Path(name): Path<String>) -> Res {
    let me = admin_user(&app, &headers)?;
    owner_only(&me)?;
    if !valid_name(&name) || tokio::fs::remove_file(backup_dir(&app).join(&name)).await.is_err() {
        return Err(fail(StatusCode::NOT_FOUND, tx!("admin.backup.err.not_found")));
    }
    let _ = crate::audit::log(&app.db.lock().unwrap(), me.id, "backup.delete", Some(&name), json!({}));
    Ok(Json(listing(&app)))
}

#[cfg(test)]
mod tests {
    #[test]
    fn names() {
        assert_eq!(super::file_name(1_798_196_400_000), "magnup-20261225-110000.db");
        assert!(super::valid_name("magnup-20261225-110000.db"));
        assert!(super::valid_name("magnup-20261225-110000-manual-123.db"));
        assert!(super::is_manual("magnup-20261225-110000-manual.db"));
        assert!(!super::is_manual("magnup-20261225-110000.db"));
        assert!(!super::valid_name("../magnupd.db"));
        assert!(!super::valid_name("magnup-../../x.db"));
    }
}
