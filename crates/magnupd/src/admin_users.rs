//! Yönetim → Kullanıcılar (karar 0046): search, filters, details, sessions, suspension and
//! bulk actions.
//!
//! * `GET    /api/admin/users?q=&role=&status=&online=&sort=&dir=&page=&per=`
//! * `GET    /api/admin/users/{id}` — profile, sessions, games, reports, audit entries
//! * `POST   /api/admin/users/{id}/suspend` — `{until, reason}` (`until` null: indefinite)
//! * `POST   /api/admin/users/{id}/unsuspend`
//! * `POST   /api/admin/users/{id}/edit` — `{username?, display_name?, about?, email?, avatar_remove?}` (5.3)
//! * `POST   /api/admin/users/{id}/reset` — e-mails a password reset code
//! * `DELETE /api/admin/users/{id}/sessions[/{sid}]` — log out one or all devices
//! * `POST   /api/admin/users/bulk` — `{ids, action, role?, until?, reason?}`

use super::*;
use axum::extract::Query;
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::HashMap;

type Fail = (StatusCode, String);

fn to_resp(e: Fail) -> Response {
    fail(e.0, &e.1)
}

fn db_err<E: std::fmt::Display>(e: E) -> Fail {
    tracing::error!("yönetim: {e}");
    (StatusCode::INTERNAL_SERVER_ERROR, tx!("admin.err.internal"))
}

/// "25 December 2026, 14:00" in Turkey's time (UTC+3), for messages written by the server
/// (a deferred text: each reader sees their language's month names).
pub fn tr_date(ms: i64) -> String {
    let secs = ms.div_euclid(1000) + 3 * 3600;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Days since 1970-01-01 → civil date (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    tx!("time.date", d = d, m = m, y = y, t = format!("{:02}:{:02}", rem / 3600, rem % 3600 / 60))
}

/// The text a suspended person sees when they try to log in (a deferred text), or None.
pub fn suspension_error(c: &Connection, user: i64) -> Option<String> {
    let (until, reason) = db::active_suspension(c, user, now_ms()).ok().flatten()?;
    let reason = reason.trim().trim_end_matches('.').to_string();
    let reason = if reason.is_empty() { "none".to_string() } else { reason };
    Some(match until {
        Some(t) => tx!("suspension.until", reason = reason, date = tr_date(t)),
        None => tx!("suspension.open", reason = reason),
    })
}

#[derive(Deserialize, Default)]
pub struct ListQuery {
    #[serde(default)]
    q: String,
    /// "owner", "none" (no roles) or a role id.
    #[serde(default)]
    role: String,
    /// "active", "suspended", "unverified" or empty for all.
    #[serde(default)]
    status: String,
    #[serde(default)]
    online: Option<String>,
    /// "name", "created", "seen", "messages".
    #[serde(default)]
    sort: String,
    #[serde(default)]
    dir: String,
    #[serde(default)]
    page: Option<usize>,
    #[serde(default)]
    per: Option<usize>,
}

struct Row {
    id: i64,
    username: String,
    email: String,
    display_name: String,
    role: String,
    verified: bool,
    created: i64,
    avatar: Option<String>,
    roles: Vec<i64>,
    last_seen: Option<i64>,
    suspended: Option<(i64, Option<i64>, String)>,
}

fn rows(c: &Connection, now: i64) -> rusqlite::Result<Vec<Row>> {
    let mut st = c.prepare(
        "SELECT id, username, email, display_name, role, verified, created, avatar,
                (SELECT group_concat(role_id) FROM user_roles WHERE user_id = users.id),
                (SELECT MAX(last_seen) FROM sessions WHERE user_id = users.id),
                suspended_at, suspended_until, suspend_reason
         FROM users WHERE kind = 'user'",
    )?;
    let v = st
        .query_map([], |r| {
            let at: Option<i64> = r.get(10)?;
            let until: Option<i64> = r.get(11)?;
            Ok(Row {
                id: r.get(0)?,
                username: r.get(1)?,
                email: r.get(2)?,
                display_name: r.get(3)?,
                role: r.get(4)?,
                verified: r.get::<_, i64>(5)? != 0,
                created: r.get(6)?,
                avatar: r.get(7)?,
                roles: r.get::<_, Option<String>>(8)?.map(|s| s.split(',').filter_map(|x| x.parse().ok()).collect()).unwrap_or_default(),
                last_seen: r.get(9)?,
                suspended: at.filter(|_| until.is_none_or(|u| u > now)).map(|a| (a, until, r.get::<_, String>(12).unwrap_or_default())),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(v)
}

fn message_counts(c: &Connection) -> rusqlite::Result<HashMap<i64, i64>> {
    let mut st = c.prepare("SELECT from_id, COUNT(*) FROM messages WHERE deleted = 0 GROUP BY from_id")?;
    let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<HashMap<_, _>>>()?;
    Ok(v)
}

fn row_json(app: &App, r: &Row, messages: i64) -> Value {
    let pu = app.public_url();
    json!({
        "id": r.id, "username": r.username, "email": r.email, "display_name": r.display_name,
        "role": r.role, "roles": r.roles, "verified": r.verified, "created": r.created,
        "last_seen": r.last_seen, "online": app.hub.is_online(r.id), "messages": messages,
        "avatar": r.avatar.as_ref().map(|h| format!("{pu}/media/a/{h}.png")),
        "suspended": r.suspended.as_ref().map(|(at, until, reason)| json!({"at": at, "until": until, "reason": reason})),
    })
}

pub async fn list(State(app): State<Arc<App>>, headers: HeaderMap, Query(q): Query<ListQuery>) -> Res {
    admin_user(&app, &headers)?;
    let now = now_ms();
    let (all, counts) = {
        let c = app.db.lock().unwrap();
        (rows(&c, now).map_err(internal)?, message_counts(&c).map_err(internal)?)
    };
    let needle = db::search_norm(q.q.trim());
    let want_online = q.online.as_deref().is_some_and(|v| v == "1" || v == "true");
    let tally = |f: &dyn Fn(&Row) -> bool| all.iter().filter(|r| f(r)).count();
    let summary = json!({
        "all": all.len(),
        "active": tally(&|r| r.verified && r.suspended.is_none()),
        "suspended": tally(&|r| r.suspended.is_some()),
        "unverified": tally(&|r| !r.verified),
        "online": tally(&|r| app.hub.is_online(r.id)),
    });
    let mut list: Vec<&Row> = all
        .iter()
        .filter(|r| {
            needle.is_empty()
                || db::search_norm(&r.username).contains(&needle)
                || db::search_norm(&r.display_name).contains(&needle)
                || r.email.to_lowercase().contains(&needle)
        })
        .filter(|r| match q.role.as_str() {
            "" => true,
            "owner" => r.role == "owner",
            "none" => r.roles.is_empty() && r.role != "owner",
            id => id.parse::<i64>().is_ok_and(|id| r.roles.contains(&id)),
        })
        .filter(|r| match q.status.as_str() {
            "active" => r.verified && r.suspended.is_none(),
            "suspended" => r.suspended.is_some(),
            "unverified" => !r.verified,
            _ => true,
        })
        .filter(|r| !want_online || app.hub.is_online(r.id))
        .collect();
    let msgs = |r: &Row| counts.get(&r.id).copied().unwrap_or(0);
    match q.sort.as_str() {
        "name" => list.sort_by_key(|r| r.username.to_lowercase()),
        "seen" => list.sort_by_key(|r| (app.hub.is_online(r.id), r.last_seen.unwrap_or(0))),
        "messages" => list.sort_by_key(|r| msgs(r)),
        _ => list.sort_by_key(|r| r.created),
    }
    // Names read A→Z by default, the rest newest / most first.
    let asc = match q.dir.as_str() {
        "asc" => true,
        "desc" => false,
        _ => q.sort == "name",
    };
    if !asc {
        list.reverse();
    }
    let per = q.per.unwrap_or(25).clamp(5, 200);
    let total = list.len();
    let pages = total.div_ceil(per).max(1);
    let page = q.page.unwrap_or(1).clamp(1, pages);
    let items: Vec<Value> = list.iter().skip((page - 1) * per).take(per).map(|r| row_json(&app, r, msgs(r))).collect();
    Ok(Json(json!({ "users": items, "total": total, "page": page, "pages": pages, "per": per, "summary": summary })))
}

pub async fn detail(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Res {
    admin_user(&app, &headers)?;
    let (live, _) = app.hub.live_sessions();
    let c = app.db.lock().unwrap();
    let now = now_ms();
    let u = db::user_by_id(&c, id).map_err(internal)?.filter(|u| u.kind == "user").ok_or_else(|| fail(StatusCode::NOT_FOUND, tx!("admin.err.no_user")))?;
    let row = rows(&c, now).map_err(internal)?.into_iter().find(|r| r.id == id).ok_or_else(|| fail(StatusCode::NOT_FOUND, tx!("admin.err.no_user")))?;
    let q1 = |sql: &str| c.query_row(sql, [id], |r| r.get::<_, i64>(0)).unwrap_or(0);
    let messages = q1("SELECT COUNT(*) FROM messages WHERE from_id = ?1 AND deleted = 0");
    let last_message: Option<i64> = c.query_row("SELECT MAX(ts) FROM messages WHERE from_id = ?1", [id], |r| r.get(0)).unwrap_or(None);
    let channels = q1("SELECT COUNT(*) FROM members WHERE user_id = ?1");
    let uploads = q1("SELECT COALESCE(SUM(size), 0) FROM attachments WHERE uploader = ?1");
    let invited_by: Option<String> = c
        .query_row("SELECT i.username FROM users u JOIN users i ON i.id = u.invited_by WHERE u.id = ?1", [id], |r| r.get(0))
        .optional()
        .map_err(internal)?;
    let suspended_by: Option<String> = c
        .query_row("SELECT b.username FROM users u JOIN users b ON b.id = u.suspended_by WHERE u.id = ?1", [id], |r| r.get(0))
        .optional()
        .map_err(internal)?;
    let sessions: Vec<Value> = c
        .prepare("SELECT id, device, created, last_seen, ip FROM sessions WHERE user_id = ?1 ORDER BY last_seen DESC")
        .map_err(internal)?
        .query_map([id], |r| {
            let sid: i64 = r.get(0)?;
            Ok(json!({"id": sid, "device": r.get::<_, String>(1)?, "created": r.get::<_, i64>(2)?, "last_seen": r.get::<_, i64>(3)?,
                      "ip": r.get::<_, Option<String>>(4)?, "live": live.contains(&sid)}))
        })
        .map_err(internal)?
        .collect::<rusqlite::Result<_>>()
        .map_err(internal)?;
    let games: Vec<Value> = c
        .prepare("SELECT kind, played, won, drawn, rating, best FROM game_stats WHERE user_id = ?1 AND played > 0 ORDER BY rating DESC")
        .map_err(internal)?
        .query_map([id], |r| {
            let rating: i64 = r.get(4)?;
            Ok(json!({"kind": r.get::<_, String>(0)?, "played": r.get::<_, i64>(1)?, "won": r.get::<_, i64>(2)?, "drawn": r.get::<_, i64>(3)?,
                      "rating": rating, "best": r.get::<_, i64>(5)?, "rank": crate::api::games_api::rank(rating)}))
        })
        .map_err(internal)?
        .collect::<rusqlite::Result<_>>()
        .map_err(internal)?;
    let reports: Vec<Value> = c
        .prepare("SELECT r.id, r.ts, r.reason, r.status, COALESCE(p.username, '') FROM reports r LEFT JOIN users p ON p.id = r.reporter WHERE r.target = ?1 ORDER BY r.id DESC LIMIT 10")
        .map_err(internal)?
        .query_map([id], |r| {
            Ok(json!({"id": r.get::<_, i64>(0)?, "ts": r.get::<_, i64>(1)?, "reason": r.get::<_, String>(2)?, "status": r.get::<_, String>(3)?, "reporter": r.get::<_, String>(4)?}))
        })
        .map_err(internal)?
        .collect::<rusqlite::Result<_>>()
        .map_err(internal)?;
    let audit: Vec<Value> = c
        .prepare(
            "SELECT a.id, a.ts, COALESCE(u.username, '?'), a.action, a.target, a.data FROM audit a LEFT JOIN users u ON u.id = a.actor
             WHERE a.target = ?1 COLLATE NOCASE OR a.actor = ?2 ORDER BY a.id DESC LIMIT 40",
        )
        .map_err(internal)?
        .query_map(params![u.username, id], |r| {
            let data: String = r.get(5)?;
            Ok(json!({"id": r.get::<_, i64>(0)?, "ts": r.get::<_, i64>(1)?, "actor": r.get::<_, String>(2)?, "action": r.get::<_, String>(3)?,
                      "target": r.get::<_, Option<String>>(4)?, "data": serde_json::from_str::<Value>(&data).unwrap_or(Value::Null)}))
        })
        .map_err(internal)?
        .collect::<rusqlite::Result<_>>()
        .map_err(internal)?;
    let two_factor = crate::api::account::two_factor_on(&c, id).unwrap_or(false);
    let mut j = row_json(&app, &row, messages);
    j["about"] = json!(u.about);
    // Their encrypted messages are bound to the name they have (see `edit`).
    j["e2ee"] = json!(db::has_e2ee(&c, id).map_err(internal)?);
    j["invited_by"] = json!(invited_by);
    j["last_message"] = json!(last_message);
    j["channels"] = json!(channels);
    j["uploads_bytes"] = json!(uploads);
    j["two_factor"] = json!(two_factor);
    // Time in voice rooms (karar 0047): written stays plus the one going on now.
    let written: i64 = c.query_row("SELECT COALESCE(SUM(end - start), 0) / 1000 FROM voice_sessions WHERE user_id = ?1", [id], |r| r.get(0)).unwrap_or(0);
    j["voice_seconds"] = json!(written + crate::voice::live_seconds(&app).get(&id).copied().unwrap_or(0));
    if let Some(s) = j.get_mut("suspended").filter(|s| s.is_object()) {
        s["by"] = json!(suspended_by);
    }
    Ok(Json(json!({ "user": j, "sessions": sessions, "games": games, "reports": reports, "audit": audit })))
}

/// Admins may act on members below their own rank; nobody acts on an owner or themselves.
fn check_target(c: &Connection, me: &db::UserRow, id: i64, what: &str) -> Result<db::UserRow, Fail> {
    let target = db::user_by_id(c, id).map_err(db_err)?.filter(|u| u.kind == "user").ok_or((StatusCode::NOT_FOUND, tx!("admin.err.no_user").to_string()))?;
    if target.id == me.id {
        return Err((StatusCode::BAD_REQUEST, tx!("admin.err.self_action", action = what)));
    }
    if target.role == "owner" {
        return Err((StatusCode::FORBIDDEN, tx!("admin.err.owner_protected", user = target.username)));
    }
    let above = crate::perms::rank(c, target.id).map_err(db_err)? >= crate::perms::rank(c, me.id).map_err(db_err)?;
    if above && me.role != "owner" {
        return Err((StatusCode::FORBIDDEN, tx!("admin.err.rank_protected", user = target.username)));
    }
    Ok(target)
}

/// Password reset codes and sessions: one's own, or (for admins) people below one's rank;
/// only an owner touches an owner's account. A reset code for someone above you would let
/// you take over their account wherever you can read the code (karar 0052 §C).
fn may_manage_account(c: &Connection, me: &db::UserRow, target: &db::UserRow) -> Result<(), Response> {
    if target.id == me.id || me.role == "owner" {
        return Ok(());
    }
    if target.role == "owner" {
        return Err(fail(StatusCode::FORBIDDEN, tx!("admin.err.owner_account_owner_only")));
    }
    if crate::perms::rank(c, target.id).map_err(internal)? >= crate::perms::rank(c, me.id).map_err(internal)? {
        return Err(fail(StatusCode::FORBIDDEN, tx!("admin.err.rank_account")));
    }
    Ok(())
}

fn do_suspend(app: &App, me: &db::UserRow, id: i64, until: Option<i64>, reason: &str) -> Result<(), Fail> {
    let now = now_ms();
    if until.is_some_and(|t| t <= now) {
        return Err((StatusCode::BAD_REQUEST, tx!("admin.err.end_future")));
    }
    let reason = reason.trim();
    if reason.chars().count() > 300 {
        return Err((StatusCode::BAD_REQUEST, tx!("admin.err.reason_long")));
    }
    let sessions = {
        let c = app.db.lock().unwrap();
        let target = check_target(&c, me, id, "suspend")?;
        c.execute(
            "UPDATE users SET suspended_at = ?2, suspended_until = ?3, suspend_reason = ?4, suspended_by = ?5 WHERE id = ?1",
            params![id, now, until, reason, me.id],
        )
        .map_err(db_err)?;
        let s = db::session_ids(&c, id).map_err(db_err)?;
        db::delete_sessions(&c, id).map_err(db_err)?;
        crate::api::end_account_access(&c, id).map_err(db_err)?;
        crate::audit::log(&c, me.id, "user.suspend", Some(&target.username), json!({"until": until, "reason": reason, "sessions": s.len()})).map_err(db_err)?;
        s
    };
    // Open apps are disconnected at once; their tokens no longer work.
    app.hub.close_sessions(&sessions);
    Ok(())
}

fn do_unsuspend(app: &App, me: &db::UserRow, id: i64) -> Result<(), Fail> {
    let c = app.db.lock().unwrap();
    // Same rank rule as suspend: lifting a suspension is acting on the account.
    let target = check_target(&c, me, id, "unsuspend")?;
    let n = c
        .execute("UPDATE users SET suspended_at = NULL, suspended_until = NULL, suspend_reason = '', suspended_by = NULL WHERE id = ?1 AND suspended_at IS NOT NULL", [id])
        .map_err(db_err)?;
    if n == 0 {
        return Err((StatusCode::BAD_REQUEST, tx!("admin.err.not_suspended", user = target.username)));
    }
    crate::audit::log(&c, me.id, "user.unsuspend", Some(&target.username), json!({})).map_err(db_err)?;
    Ok(())
}

fn do_delete(app: &App, me: &db::UserRow, id: i64) -> Result<(), Fail> {
    let sessions = {
        let c = app.db.lock().unwrap();
        let target = check_target(&c, me, id, "delete")?;
        let s = db::session_ids(&c, id).map_err(db_err)?;
        c.execute("DELETE FROM users WHERE id = ?1", [id]).map_err(db_err)?;
        crate::audit::log(&c, me.id, "user.delete", Some(&target.username), json!({})).map_err(db_err)?;
        s
    };
    app.hub.close_sessions(&sessions);
    Ok(())
}

#[derive(Deserialize)]
pub struct SuspendReq {
    #[serde(default)]
    until: Option<i64>,
    #[serde(default)]
    reason: String,
}

pub async fn suspend(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(req): Json<SuspendReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    do_suspend(&app, &me, id, req.until, &req.reason).map_err(to_resp)?;
    Ok(Json(json!({})))
}

pub async fn unsuspend(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Res {
    let me = admin_user(&app, &headers)?;
    do_unsuspend(&app, &me, id).map_err(to_resp)?;
    Ok(Json(json!({})))
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct EditReq {
    username: Option<String>,
    display_name: Option<String>,
    about: Option<String>,
    email: Option<String>,
    avatar_remove: bool,
}

/// Changes someone's names, text, picture or address (5.3, karar 0065): one's own, or people
/// below one's rank ([`may_manage_account`]). The address is the owner's alone: whoever
/// chooses it can have a password reset code sent there. Passwords are never set here.
pub async fn edit(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(req): Json<EditReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    let line = |s: &str| s.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_string();
    let (old, new_name, new_email, sessions, lang) = {
        let c = app.db.lock().unwrap();
        let u = db::user_by_id(&c, id).map_err(internal)?.filter(|u| u.kind == "user").ok_or_else(|| fail(StatusCode::NOT_FOUND, tx!("admin.err.no_user")))?;
        may_manage_account(&c, &me, &u)?;
        // Everything is checked before anything is written.
        let username = req.username.as_deref().map(str::trim).filter(|n| *n != u.username);
        if let Some(n) = username {
            if !util::valid_username(n) || crate::api::reserved_username(n) {
                return Err(bad(tx!("error.username_rules")));
            }
            if db::user_by_name(&c, n).map_err(internal)?.is_some_and(|x| x.id != id) {
                return Err(fail(StatusCode::CONFLICT, tx!("error.username_taken")));
            }
            if db::has_e2ee(&c, id).map_err(internal)? {
                return Err(fail(StatusCode::CONFLICT, tx!("admin.err.rename_e2ee")));
            }
        }
        let display = req.display_name.as_deref().map(line).filter(|d| *d != u.display_name);
        if display.as_ref().is_some_and(|d| d.chars().count() > 64) {
            return Err(bad(tx!("error.display_name_long")));
        }
        let about = req.about.as_deref().map(|a| a.chars().filter(|c| !c.is_control() || *c == '\n').collect::<String>().trim().to_string()).filter(|a| *a != u.about);
        if about.as_ref().is_some_and(|a| a.chars().count() > 300) {
            return Err(bad(tx!("error.about_long")));
        }
        let email = req.email.as_deref().map(str::trim).filter(|m| *m != u.email);
        if let Some(m) = email {
            if me.role != "owner" {
                return Err(fail(StatusCode::FORBIDDEN, tx!("admin.err.email_owner")));
            }
            if !util::valid_email(m) {
                return Err(bad(tx!("error.email_invalid")));
            }
            if db::user_by_email(&c, m).map_err(internal)?.is_some_and(|x| x.id != id) {
                return Err(fail(StatusCode::CONFLICT, tx!("error.email_taken")));
            }
        }
        let picture = req.avatar_remove && u.avatar.is_some();
        if username.is_none() && display.is_none() && about.is_none() && email.is_none() && !picture {
            return Ok(Json(json!({"username": u.username})));
        }
        let mut what = serde_json::Map::new();
        let t = c.unchecked_transaction().map_err(internal)?;
        if let Some(n) = username {
            db::rename_user(&t, id, n).map_err(internal)?;
            what.insert("username".into(), json!([u.username, n]));
        }
        if display.is_some() || about.is_some() {
            db::set_profile(&t, id, display.as_deref(), about.as_deref()).map_err(internal)?;
        }
        if let Some(d) = &display {
            what.insert("display_name".into(), json!([u.display_name, d]));
        }
        if let Some(a) = &about {
            what.insert("about".into(), json!([u.about, a]));
        }
        if let Some(m) = email {
            db::set_email(&t, id, m).map_err(internal)?;
            // The log is read by more people than addresses are.
            what.insert("email".into(), json!([crate::letters::hide_email(&u.email), crate::letters::hide_email(m)]));
        }
        if picture {
            what.insert("avatar".into(), json!("removed"));
        }
        crate::audit::log(&t, me.id, "user.edit", Some(username.unwrap_or(&u.username)), json!({ "changed": what })).map_err(internal)?;
        let sessions = if username.is_some() { db::session_ids(&t, id).map_err(internal)? } else { vec![] };
        t.commit().map_err(internal)?;
        let lang = db::user_lang(&c, id);
        (u, username.map(str::to_string), email.map(str::to_string), sessions, lang)
    };
    if req.avatar_remove && old.avatar.is_some() {
        crate::http::set_avatar_file(&app, id, None);
    }
    if let Some(n) = &new_name {
        crate::api::account_renamed(&app, id, &old.username);
        crate::voice::renamed(&app, id, n);
        crate::api::games_api::person_renamed(&app, id, n);
    }
    crate::api::profile_changed(&app, id);
    // Open apps know themselves by the old name: they come back with the same login.
    app.hub.close_sessions(&sessions);
    if (new_name.is_some() || new_email.is_some()) && old.verified && old.id != me.id {
        tell_changed(&app, &old, new_name.as_deref(), new_email.as_deref(), lang);
    }
    Ok(Json(json!({"username": new_name.unwrap_or(old.username)})))
}

/// Tells someone that an administrator changed how they log in: to the address they had, and
/// to the new one.
fn tell_changed(app: &Arc<App>, old: &db::UserRow, name: Option<&str>, email: Option<&str>, lang: crate::i18n::Lang) {
    let mailer = app.mailer();
    if mailer.logs_only() {
        return;
    }
    let user = name.unwrap_or(&old.username);
    let letter = crate::letters::Letter::changed(lang, &app.name(), user, name.map(|n| (old.username.as_str(), n)), email.map(|m| (old.email.as_str(), m))).draw(lang, &app.letter_sender());
    let to: Vec<String> = std::iter::once(old.email.clone()).chain(email.map(str::to_string)).collect();
    tokio::spawn(async move {
        for a in to {
            if let Err(e) = mailer.send(&a, &letter).await {
                tracing::warn!("hesap değişikliği bildirilemedi: {e}");
            }
        }
    });
}

pub async fn reset(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Res {
    let me = admin_user(&app, &headers)?;
    let now = now_ms();
    let mail = {
        let c = app.db.lock().unwrap();
        let u = db::user_by_id(&c, id).map_err(internal)?.filter(|u| u.kind == "user").ok_or_else(|| fail(StatusCode::NOT_FOUND, tx!("admin.err.no_user")))?;
        may_manage_account(&c, &me, &u)?;
        if !u.verified {
            return Err(bad(tx!("admin.err.unverified")));
        }
        if db::code_created(&c, u.id, "reset").map_err(internal)?.is_some_and(|t| now - t < 60_000) {
            return Err(bad(tx!("admin.err.code_recent")));
        }
        let code = util::new_code();
        db::set_code(&c, u.id, "reset", &code, now + 30 * 60 * 1000, now).map_err(internal)?;
        crate::audit::log(&c, me.id, "user.reset", Some(&u.username), json!({})).map_err(internal)?;
        let lang = db::user_lang(&c, u.id);
        crate::mail::CodeMail { user: u.id, to: u.email, username: u.username, purpose: "reset", code, lang }
    };
    let email = mail.to.clone();
    // Sent in its own task (tried again if turned away for now); the panel hears how the
    // first try went if it ends within a few seconds.
    let sent = crate::mail::send_code(&app, mail);
    let delivery = crate::mail::first_try(sent, std::time::Duration::from_secs(8)).await.map(|r| r.as_str());
    Ok(Json(json!({ "email": email, "mail": app.settings().mail.mode, "delivery": delivery })))
}

pub async fn revoke_all(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Res {
    revoke(app, headers, id, None).await
}

pub async fn revoke_one(State(app): State<Arc<App>>, headers: HeaderMap, Path((id, sid)): Path<(i64, i64)>) -> Res {
    revoke(app, headers, id, Some(sid)).await
}

async fn revoke(app: Arc<App>, headers: HeaderMap, id: i64, sid: Option<i64>) -> Res {
    let me = admin_user(&app, &headers)?;
    let ids = {
        let c = app.db.lock().unwrap();
        let u = db::user_by_id(&c, id).map_err(internal)?.filter(|u| u.kind == "user").ok_or_else(|| fail(StatusCode::NOT_FOUND, tx!("admin.err.no_user")))?;
        may_manage_account(&c, &me, &u)?;
        let ids = match sid {
            Some(s) => {
                if !db::delete_session(&c, id, s).map_err(internal)? {
                    return Err(fail(StatusCode::NOT_FOUND, tx!("admin.err.no_session")));
                }
                vec![s]
            }
            None => {
                let s = db::session_ids(&c, id).map_err(internal)?;
                db::delete_sessions(&c, id).map_err(internal)?;
                crate::api::end_account_access(&c, id).map_err(internal)?;
                s
            }
        };
        crate::audit::log(&c, me.id, "session.revoke", Some(&u.username), json!({"sessions": ids.len()})).map_err(internal)?;
        ids
    };
    app.hub.close_sessions(&ids);
    Ok(Json(json!({ "closed": ids.len() })))
}

#[derive(Deserialize)]
pub struct BulkReq {
    ids: Vec<i64>,
    /// role_add, role_remove, suspend, unsuspend, verify, delete
    action: String,
    #[serde(default)]
    role: Option<i64>,
    #[serde(default)]
    until: Option<i64>,
    #[serde(default)]
    reason: String,
}

pub async fn bulk(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<BulkReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    if req.ids.is_empty() || req.ids.len() > 500 {
        return Err(bad(tx!("admin.err.bulk_count")));
    }
    if !matches!(req.action.as_str(), "role_add" | "role_remove" | "suspend" | "unsuspend" | "verify" | "delete") {
        return Err(bad(tx!("admin.err.bulk_unknown")));
    }
    let mut done = 0;
    let mut failed = Vec::new();
    for &id in &req.ids {
        let name = db::user_by_id(&app.db.lock().unwrap(), id).ok().flatten().map(|u| u.username).unwrap_or_else(|| format!("#{id}"));
        let r: Result<(), String> = match req.action.as_str() {
            "suspend" => do_suspend(&app, &me, id, req.until, &req.reason).map_err(|e| e.1),
            "unsuspend" => do_unsuspend(&app, &me, id).map_err(|e| e.1),
            "delete" => do_delete(&app, &me, id).map_err(|e| e.1),
            "verify" => {
                let c = app.db.lock().unwrap();
                db::set_verified(&c, id).map_err(|e| db_err(e).1).and_then(|_| crate::audit::log(&c, me.id, "user.verify", Some(&name), json!({})).map_err(|e| db_err(e).1))
            }
            _ => {
                let role = match req.role {
                    Some(r) => r,
                    None => return Err(bad(tx!("admin.err.pick_role"))),
                };
                crate::api::call_as(&app, &me, "role.assign", &json!({"role": role, "user": name, "on": req.action == "role_add"})).await.map(|_| ()).map_err(|e| role_error(&e.1))
            }
        };
        match r {
            Ok(()) => done += 1,
            Err(e) => failed.push(json!({"user": name, "error": e})),
        }
    }
    Ok(Json(json!({ "done": done, "failed": failed })))
}

/// A role method's error, worded for the panel.
fn role_error(msg: &str) -> String {
    let key = crate::i18n::decode(msg).map(|(k, _)| k).unwrap_or_default();
    match key.as_str() {
        "error.roles_below_only" | "error.roles_of_below_only" | "error.roles_move_below_only" => tx!("admin.err.role_below"),
        "error.no_such_role" | "error.unknown_role" => tx!("admin.err.role_not_found"),
        "error.cannot_manage_roles" | "error.perms_you_lack" => tx!("admin.err.role_forbidden"),
        _ => tx!("admin.err.role_failed", detail = msg),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn turkish_dates() {
        // 2026-12-25 11:00 UTC = 14:00 in Turkey.
        let tr = |ms| crate::i18n::render_text(&super::tr_date(ms), crate::i18n::TR).into_owned();
        assert_eq!(tr(1_798_196_400_000), "25 Aralık 2026 14:00");
        assert_eq!(tr(0), "1 Ocak 1970 03:00");
        assert_eq!(crate::i18n::render_text(&super::tr_date(0), crate::i18n::EN), "1 January 1970, 03:00");
    }
}
