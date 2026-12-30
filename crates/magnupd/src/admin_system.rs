//! Yönetim → Genel bakış and Sistem (karar 0046): figures and charts from the database,
//! the process (version, uptime, memory, disk), the last log lines and the audit log.
//!
//! * `GET /api/admin/stats?days=30&tz=180` — KPI tiles, daily series, alerts
//! * `GET /api/admin/system` — process, database, folders, connections
//! * `GET /api/admin/logs?level=&q=` — the last log lines kept in memory
//! * `GET /api/admin/audit?q=&actor=&action=&before=&limit=` — the audit log, filtered
//! * `POST /api/admin/audit/settings` — `{days}` how long the audit log is kept

use super::*;
use axum::extract::Query;
use rusqlite::{params, Connection};
use std::collections::{BTreeMap, VecDeque};
use std::path::Path as FsPath;
use std::sync::{Mutex, OnceLock};

static STARTED: OnceLock<i64> = OnceLock::new();

/// Remembers when the process started (called when the routes are built).
pub fn mark_started() {
    STARTED.get_or_init(now_ms);
}

fn started() -> i64 {
    *STARTED.get_or_init(now_ms)
}

// ------------------------------------------------------------------ log lines in memory

const LOG_KEEP: usize = 1000;
static LOG: Mutex<VecDeque<(i64, &'static str, String)>> = Mutex::new(VecDeque::new());

/// A `tracing` layer that keeps the last log lines for the panel.
pub struct LogRing;

struct Fields(String);

impl tracing::field::Visit for Fields {
    fn record_str(&mut self, f: &tracing::field::Field, v: &str) {
        if f.name() == "message" {
            self.0.insert_str(0, v);
        } else {
            self.0.push_str(&format!(" {}={v}", f.name()));
        }
    }
    fn record_debug(&mut self, f: &tracing::field::Field, v: &dyn std::fmt::Debug) {
        if f.name() == "message" {
            self.0.insert_str(0, &format!("{v:?}"));
        } else {
            self.0.push_str(&format!(" {}={v:?}", f.name()));
        }
    }
}

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for LogRing {
    fn on_event(&self, ev: &tracing::Event<'_>, _ctx: tracing_subscriber::layer::Context<'_, S>) {
        let mut f = Fields(String::new());
        ev.record(&mut f);
        let level = match *ev.metadata().level() {
            tracing::Level::ERROR => "error",
            tracing::Level::WARN => "warn",
            tracing::Level::INFO => "info",
            tracing::Level::DEBUG => "debug",
            tracing::Level::TRACE => "trace",
        };
        let mut text = f.0;
        if text.len() > 2000 {
            let mut cut = 2000;
            while !text.is_char_boundary(cut) {
                cut -= 1;
            }
            text.truncate(cut);
        }
        let mut g = LOG.lock().unwrap();
        if g.len() >= LOG_KEEP {
            g.pop_front();
        }
        g.push_back((now_ms(), level, text));
    }
}

#[derive(Deserialize)]
pub struct LogQuery {
    #[serde(default)]
    level: String,
    #[serde(default)]
    q: String,
}

/// Hides the one-time codes that the mailer writes to the log when it cannot send mail
/// ("… kodu: 123456"). Only the owner, who runs the mail setup, sees them: an admin who could
/// read them could reset the password of anyone, the owner included (karar 0052 §C).
pub(crate) fn redact_codes(text: &str) -> String {
    const MARK: &str = "kodu: ";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(MARK) {
        out.push_str(&rest[..i + MARK.len()]);
        rest = &rest[i + MARK.len()..];
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        if digits > 0 {
            out.push_str("••••••");
            rest = &rest[digits..];
        }
    }
    out.push_str(rest);
    out
}

pub async fn logs(State(app): State<Arc<App>>, headers: HeaderMap, Query(q): Query<LogQuery>) -> Res {
    let me = admin_user(&app, &headers)?;
    let owner = me.role == "owner";
    let min = match q.level.as_str() {
        "error" => 0,
        "warn" => 1,
        _ => 2,
    };
    let rank = |l: &str| match l {
        "error" => 0,
        "warn" => 1,
        "info" => 2,
        _ => 3,
    };
    let needle = q.q.trim().to_lowercase();
    let g = LOG.lock().unwrap();
    let lines: Vec<Value> = g
        .iter()
        .rev()
        .filter(|(_, l, _)| rank(l) <= min)
        // Search what the viewer may see, or the search itself would reveal hidden codes.
        .map(|(ts, l, t)| (ts, l, if owner { t.clone() } else { redact_codes(t) }))
        .filter(|(_, _, t)| needle.is_empty() || t.to_lowercase().contains(&needle))
        .take(500)
        .map(|(ts, l, t)| json!({"ts": ts, "level": l, "text": t}))
        .collect();
    Ok(Json(json!({ "lines": lines, "kept": g.len(), "max": LOG_KEEP })))
}

// ------------------------------------------------------------------ files and disk

/// Bytes and files under a folder (recursively).
pub(crate) fn dir_size(p: &FsPath) -> (u64, u64) {
    let mut bytes = 0;
    let mut files = 0;
    let mut stack = vec![p.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() {
                stack.push(e.path());
            } else {
                bytes += m.len();
                files += 1;
            }
        }
    }
    (bytes, files)
}

/// (total, free) bytes of the file system holding `p`, from `df` (Linux and macOS).
pub(crate) fn disk(p: &FsPath) -> Option<(u64, u64)> {
    let out = std::process::Command::new("df").arg("-Pk").arg(p).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let line = text.lines().nth(1)?;
    let f: Vec<&str> = line.split_whitespace().collect();
    Some((f.get(1)?.parse::<u64>().ok()? * 1024, f.get(3)?.parse::<u64>().ok()? * 1024))
}

fn db_bytes(app: &App) -> u64 {
    ["magnupd.db", "magnupd.db-wal", "magnupd.db-shm"].iter().filter_map(|f| std::fs::metadata(app.cfg.data_dir.join(f)).ok()).map(|m| m.len()).sum()
}

/// Resident memory of this process in bytes (Linux).
fn memory() -> Option<u64> {
    let s = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = s.lines().find(|l| l.starts_with("VmRSS:"))?;
    Some(line.split_whitespace().nth(1)?.parse::<u64>().ok()? * 1024)
}

fn threads() -> Option<u64> {
    let s = std::fs::read_to_string("/proc/self/status").ok()?;
    s.lines().find(|l| l.starts_with("Threads:"))?.split_whitespace().nth(1)?.parse().ok()
}

fn latest_backup(app: &App) -> Option<i64> {
    // The panel's own backups and the install script's nightly ones.
    super::backup_admin::list_files(app).into_iter().map(|b| b.2).chain(super::backup_admin::system_backups().1).max()
}

// ------------------------------------------------------------------ overview

#[derive(Deserialize)]
pub struct StatsQuery {
    #[serde(default)]
    days: Option<i64>,
    /// Minutes east of UTC, for where a day starts (Turkey: 180).
    #[serde(default)]
    tz: Option<i64>,
}

fn daily(c: &Connection, sql: &str, since: i64, off: i64, cols: usize) -> rusqlite::Result<BTreeMap<i64, Vec<i64>>> {
    let mut st = c.prepare(sql)?;
    let mut out = BTreeMap::new();
    for row in st.query_map(params![since, off], |r| {
        let mut v = Vec::with_capacity(cols);
        for i in 0..cols {
            v.push(r.get::<_, i64>(i + 1)?);
        }
        Ok((r.get::<_, i64>(0)?, v))
    })? {
        let (d, v) = row?;
        out.insert(d, v);
    }
    Ok(out)
}

pub async fn stats(State(app): State<Arc<App>>, headers: HeaderMap, Query(q): Query<StatsQuery>) -> Res {
    admin_user(&app, &headers)?;
    let days = q.days.unwrap_or(30).clamp(7, 365);
    let off = q.tz.unwrap_or(180).clamp(-14 * 60, 14 * 60) * 60_000;
    let now = now_ms();
    let today = (now + off).div_euclid(86_400_000);
    let first = today - days + 1;
    let since = first * 86_400_000 - off;
    let today_start = today * 86_400_000 - off;
    let st = app.settings();
    let (series, kpi, alerts_db) = {
        let c = app.db.lock().unwrap();
        let msgs = daily(
            &c,
            "SELECT (m.ts + ?2) / 86400000 AS d, COUNT(*), COUNT(DISTINCT m.from_id) FROM messages m JOIN users u ON u.id = m.from_id
             WHERE m.ts >= ?1 AND u.kind = 'user' GROUP BY d",
            since,
            off,
            2,
        )
        .map_err(internal)?;
        let users = daily(&c, "SELECT (created + ?2) / 86400000 AS d, COUNT(*) FROM users WHERE created >= ?1 AND kind = 'user' AND verified = 1 GROUP BY d", since, off, 1)
            .map_err(internal)?;
        let games = daily(&c, "SELECT (ts + ?2) / 86400000 AS d, COUNT(*) FROM game_results WHERE ts >= ?1 GROUP BY d", since, off, 1).map_err(internal)?;
        let files = daily(&c, "SELECT (created + ?2) / 86400000 AS d, COALESCE(SUM(size), 0) FROM attachments WHERE created >= ?1 GROUP BY d", since, off, 1)
            .map_err(internal)?;
        // Minutes in voice rooms, counted on the day the stay started (karar 0047), plus
        // the stays going on now (today).
        let mut voice = daily(&c, "SELECT (start + ?2) / 86400000 AS d, COALESCE(SUM(end - start), 0) / 60000 FROM voice_sessions WHERE start >= ?1 GROUP BY d", since, off, 1)
            .map_err(internal)?;
        let live: i64 = crate::voice::live_seconds(&app).values().sum();
        voice.entry(today).or_insert_with(|| vec![0])[0] += live / 60;
        let series: Vec<Value> = (first..=today)
            .map(|d| {
                let m = msgs.get(&d);
                json!({
                    "day": d * 86_400_000,
                    "messages": m.map_or(0, |v| v[0]),
                    "active": m.map_or(0, |v| v[1]),
                    "new_users": users.get(&d).map_or(0, |v| v[0]),
                    "games": games.get(&d).map_or(0, |v| v[0]),
                    "upload_bytes": files.get(&d).map_or(0, |v| v[0]),
                    "voice_minutes": voice.get(&d).map_or(0, |v| v[0]),
                })
            })
            .collect();
        let q1 = |sql: &str, p: i64| c.query_row(sql, [p], |r| r.get::<_, i64>(0)).unwrap_or(0);
        let kpi = json!({
            "users": q1("SELECT COUNT(*) FROM users WHERE kind = 'user' AND verified = 1 AND ?1 = ?1", 0),
            "new_7d": q1("SELECT COUNT(*) FROM users WHERE kind = 'user' AND verified = 1 AND created >= ?1", now - 7 * 86_400_000),
            "guests_in": q1("SELECT COUNT(*) FROM guests WHERE state = 'in' AND ?1 = ?1", 0),
            "guests_waiting": q1("SELECT COUNT(*) FROM guests WHERE state = 'waiting' AND ?1 = ?1", 0),
            "messages_today": q1("SELECT COUNT(*) FROM messages WHERE ts >= ?1", today_start),
            "messages": q1("SELECT COUNT(*) FROM messages WHERE deleted = 0 AND ?1 = ?1", 0),
            "channels": q1("SELECT COUNT(*) FROM channels WHERE ?1 = ?1", 0),
            "uploads_bytes": q1("SELECT COALESCE(SUM(size), 0) FROM attachments WHERE ?1 = ?1", 0),
            "suspended": q1("SELECT COUNT(*) FROM users WHERE suspended_at IS NOT NULL AND (suspended_until IS NULL OR suspended_until > ?1)", now),
            "active_7d": q1("SELECT COUNT(DISTINCT s.user_id) FROM sessions s JOIN users u ON u.id = s.user_id WHERE u.kind = 'user' AND s.last_seen >= ?1", now - 7 * 86_400_000),
        });
        let open_reports = q1("SELECT COUNT(*) FROM reports WHERE status = 'open' AND ?1 = ?1", 0);
        let unverified = q1("SELECT COUNT(*) FROM users WHERE kind = 'user' AND verified = 0 AND ?1 = ?1", 0);
        let upcoming = q1("SELECT COUNT(*) FROM events WHERE starts > ?1 AND cancelled = 0", now);
        (series, kpi, (open_reports, unverified, upcoming))
    };
    let (open_tables, playing) = {
        let t = app.games.map.lock().unwrap();
        let open = t.values().filter(|x| x.status != crate::games::Status::Done).count();
        let playing = t.values().filter(|x| x.status == crate::games::Status::Playing).count();
        (open, playing)
    };
    let data_dir = app.cfg.data_dir.clone();
    let (disk_info, storage, last_backup) = {
        let a = app.clone();
        tokio::task::spawn_blocking(move || (disk(&data_dir), dir_size(&data_dir).0, latest_backup(&a))).await.map_err(internal)?
    };
    let (_, connections) = app.hub.live_sessions();
    let mut kpi = kpi;
    kpi["online"] = json!(app.hub.online_users().len());
    kpi["connections"] = json!(connections);
    // Counts only: who talks where, and in which private channel, is not for this page.
    let rooms: Vec<usize> = crate::voice::rooms_snapshot(&app).as_array().map(|v| v.iter().map(|r| r["participants"].as_array().map_or(0, Vec::len)).filter(|n| *n > 0).collect()).unwrap_or_default();
    kpi["voice_rooms"] = json!(rooms.len());
    kpi["voice_people"] = json!(rooms.iter().sum::<usize>());
    kpi["open_tables"] = json!(open_tables);
    kpi["playing_tables"] = json!(playing);
    kpi["storage_bytes"] = json!(storage);
    kpi["db_bytes"] = json!(db_bytes(&app));
    kpi["uptime_s"] = json!((now - started()) / 1000);
    kpi["started"] = json!(started());
    kpi["version"] = json!(crate::VERSION);
    kpi["open_reports"] = json!(alerts_db.0);
    kpi["upcoming_events"] = json!(alerts_db.2);
    kpi["disk"] = json!(disk_info.map(|(t, f)| json!({"total": t, "free": f})));
    kpi["last_backup"] = json!(last_backup);

    // Things that need someone's attention, most serious first.
    let mut alerts = Vec::new();
    let mut alert = |level: &str, text: String, page: &str| alerts.push(json!({"level": level, "text": text, "page": page}));
    if let Some((total, free)) = disk_info {
        // By share and by size: 10 % of a big disk is still plenty.
        const GB: u64 = 1 << 30;
        if free < GB || (free < total / 20 && free < 5 * GB) {
            alert("bad", tx!("admin.alert.disk_low", free = human(free)), "files");
        } else if free < total / 10 && free < 10 * GB {
            alert("warn", tx!("admin.alert.disk_full", free = human(free)), "files");
        }
    }
    if let Some(s) = app.mailer().status.lock().unwrap().clone().filter(|s| !s.ok) {
        alert("bad", tx!("admin.alert.mail_failed", detail = s.message), "mail");
    }
    if alerts_db.0 > 0 {
        alert("warn", tx!("admin.alert.reports", n = alerts_db.0), "reports");
    }
    if st.mail.mode == "none" {
        let extra = if st.email_verify && alerts_db.1 > 0 { tx!("admin.alert.codes_waiting", n = alerts_db.1) } else { String::new() };
        alert("warn", tx!("admin.alert.mail_off", extra = extra), "mail");
    }
    if st.domain.is_none() {
        alert("warn", tx!("admin.alert.no_domain"), "settings");
    }
    if !app.voice.running() {
        alert("warn", tx!("admin.alert.voice_down"), "system");
    }
    if last_backup.is_none_or(|t| now - t > 7 * 86_400_000) {
        alert("info", if last_backup.is_none() { tx!("admin.alert.no_backup") } else { tx!("admin.alert.old_backup").to_string() }, "backups");
    }
    Ok(Json(json!({ "days": days, "daily": series, "kpi": kpi, "alerts": alerts })))
}

/// "1,5 GB" — for messages written by the server.
pub(crate) fn human(b: u64) -> String {
    let (v, u) = match b {
        0..1024 => return format!("{b} B"),
        1024..1_048_576 => (b as f64 / 1024.0, "KB"),
        1_048_576..1_073_741_824 => (b as f64 / 1_048_576.0, "MB"),
        _ => (b as f64 / 1_073_741_824.0, "GB"),
    };
    // The decimal mark belongs to the reader's language.
    let v = format!("{v:.1}");
    let (whole, tenth) = v.split_once('.').unwrap_or((&v, "0"));
    tx!("admin.size", whole = whole, tenth = tenth, unit = u)
}

// ------------------------------------------------------------------ system

pub async fn system(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    admin_user(&app, &headers)?;
    let dir = app.cfg.data_dir.clone();
    let folders = tokio::task::spawn_blocking(move || {
        let names = [("files", tx!("admin.storage.files_short")), ("avatars", tx!("admin.storage.avatars")), ("emoji", tx!("admin.storage.emoji_short")), ("brand", tx!("admin.storage.brand_short")), ("irc-avatars", tx!("admin.storage.irc_avatars")), ("exports", tx!("admin.storage.exports")), ("backups", tx!("admin.storage.backups"))];
        let list: Vec<Value> = names
            .iter()
            .map(|(k, label)| {
                let (b, n) = dir_size(&dir.join(k));
                json!({"key": k, "label": label, "bytes": b, "files": n})
            })
            .collect();
        (list, disk(&dir))
    })
    .await
    .map_err(internal)?;
    let (live, connections) = app.hub.live_sessions();
    let rooms = crate::voice::rooms_snapshot(&app);
    let in_voice: usize = rooms.as_array().map(|a| a.iter().map(|r| r["participants"].as_array().map_or(0, |p| p.len())).sum()).unwrap_or(0);
    let counts = {
        let c = app.db.lock().unwrap();
        let q = |t: &str| c.query_row(&format!("SELECT COUNT(*) FROM {t}"), [], |r| r.get::<_, i64>(0)).unwrap_or(0);
        json!({"users": q("users WHERE kind = 'user'"), "channels": q("channels"), "messages": q("messages"), "attachments": q("attachments"),
               "sessions": q("sessions"), "audit": q("audit"), "events": q("events"), "game_results": q("game_results")})
    };
    let now = now_ms();
    let st = app.settings();
    Ok(Json(json!({
        "version": crate::VERSION,
        "protocol": magnup_proto::PROTOCOL,
        "started": started(),
        "uptime_s": (now - started()) / 1000,
        "os": format!("{} / {}", std::env::consts::OS, std::env::consts::ARCH),
        "pid": std::process::id(),
        "memory": memory(),
        "threads": threads(),
        "sqlite": rusqlite::version(),
        "db_bytes": db_bytes(&app),
        "data_dir": app.cfg.data_dir.display().to_string(),
        "folders": folders.0,
        "disk": folders.1.map(|(t, f)| json!({"total": t, "free": f})),
        "public_url": app.public_url(),
        "tls": app.cfg.tls.mode,
        "online": app.hub.online_users().len(),
        "connections": connections,
        "sessions_live": live.len(),
        "voice": {"running": app.voice.running(), "rooms": rooms.as_array().map_or(0, |a| a.len()), "participants": in_voice, "turn_port": *app.turn_port.lock().unwrap()},
        "counts": counts,
        "audit_days": st.audit_days,
    })))
}

// ------------------------------------------------------------------ audit log

#[derive(Deserialize)]
pub struct AuditQuery {
    #[serde(default)]
    q: String,
    #[serde(default)]
    actor: String,
    #[serde(default)]
    action: String,
    #[serde(default)]
    before: Option<i64>,
    #[serde(default)]
    limit: Option<i64>,
}

pub async fn audit(State(app): State<Arc<App>>, headers: HeaderMap, Query(q): Query<AuditQuery>) -> Res {
    admin_user(&app, &headers)?;
    let c = app.db.lock().unwrap();
    let limit = q.limit.unwrap_or(100).clamp(1, 500);
    let like = |s: &str| if s.trim().is_empty() { None } else { Some(format!("%{}%", s.trim())) };
    let entries: Vec<Value> = c
        .prepare(
            "SELECT a.id, a.ts, COALESCE(u.username, '?'), a.action, a.target, a.data FROM audit a LEFT JOIN users u ON u.id = a.actor
             WHERE (?1 IS NULL OR a.id < ?1) AND (?2 IS NULL OR u.username LIKE ?2) AND (?3 IS NULL OR a.action LIKE ?3 || '%')
               AND (?4 IS NULL OR a.target LIKE ?4 OR a.data LIKE ?4)
             ORDER BY a.id DESC LIMIT ?5",
        )
        .map_err(internal)?
        .query_map(params![q.before, like(&q.actor), if q.action.is_empty() { None } else { Some(q.action.as_str()) }, like(&q.q), limit], |r| {
            let data: String = r.get(5)?;
            Ok(json!({"id": r.get::<_, i64>(0)?, "ts": r.get::<_, i64>(1)?, "actor": r.get::<_, String>(2)?, "action": r.get::<_, String>(3)?,
                      "target": r.get::<_, Option<String>>(4)?, "data": serde_json::from_str::<Value>(&data).unwrap_or(Value::Null)}))
        })
        .map_err(internal)?
        .collect::<rusqlite::Result<_>>()
        .map_err(internal)?;
    let actions: Vec<String> = c
        .prepare("SELECT DISTINCT action FROM audit ORDER BY action")
        .map_err(internal)?
        .query_map([], |r| r.get(0))
        .map_err(internal)?
        .collect::<rusqlite::Result<_>>()
        .map_err(internal)?;
    let more = entries.len() as i64 == limit;
    Ok(Json(json!({ "entries": entries, "actions": actions, "more": more, "days": app.settings().audit_days })))
}

#[derive(Deserialize)]
pub struct AuditDays {
    days: i64,
}

pub async fn audit_settings(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<AuditDays>) -> Res {
    let me = admin_user(&app, &headers)?;
    // The audit log is the owner's record of what admins did: only the owner shortens it.
    if me.role != "owner" {
        return Err(fail(StatusCode::FORBIDDEN, tx!("admin.err.audit_days_owner")));
    }
    if !(7..=3650).contains(&req.days) {
        return Err(bad(tx!("admin.err.retention_days")));
    }
    let mut st = app.settings();
    st.audit_days = req.days;
    app.save_settings(st).map_err(internal)?;
    let _ = crate::audit::log(&app.db.lock().unwrap(), me.id, "audit.settings", None, json!({"days": req.days}));
    Ok(Json(json!({ "days": req.days })))
}

#[cfg(test)]
mod tests {
    #[test]
    fn codes_are_hidden_from_admins() {
        assert_eq!(super::redact_codes("e-posta ayarlı değil — ali <a@b.c> için reset kodu: 048215"), "e-posta ayarlı değil — ali <a@b.c> için reset kodu: ••••••");
        assert_eq!(super::redact_codes("x kodu: 1 y kodu: 22"), "x kodu: •••••• y kodu: ••••••");
        assert_eq!(super::redact_codes("kodu: yok"), "kodu: yok");
        assert_eq!(super::redact_codes("başka bir satır"), "başka bir satır");
    }
}
