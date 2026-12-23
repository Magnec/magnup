//! Yönetim → Otomatik moderasyon, Ödüller, Karşılama, Keşif (karar 0048 §D), and the
//! directory admin's list when this server is the central directory.
//!
//! * `GET|POST /api/admin/automod` — the rules; GET also brings the log
//! * `GET|POST /api/admin/welcome`
//! * `GET|POST /api/admin/rewards`, `DELETE /api/admin/rewards/{id}`, `POST /api/admin/rewards/apply`
//! * `GET|POST /api/admin/discovery` — POST saves and reports to the directory at once
//! * `GET /api/admin/directory`, `POST /api/admin/directory/entry`,
//!   `POST /api/admin/directory/reports/{id}` — directory mode only
//!
//! Every change goes to the audit log.

use super::*;
use crate::api::community_api::{self as cm, REWARD_KINDS, RULE_TR};
use crate::community::{self, directory, Automod, Welcome, CATEGORIES, LANGUAGES, POWERFUL};
use rusqlite::{params, Connection, OptionalExtension};

fn roles_json(c: &Connection) -> Result<Vec<Value>, Response> {
    Ok(crate::perms::roles(c)
        .map_err(internal)?
        .into_iter()
        .filter(|r| r.id != crate::perms::EVERYONE)
        .map(|r| json!({"id": r.id, "name": r.name, "color": r.color, "position": r.position, "powerful": r.perms & POWERFUL != 0, "builtin": r.builtin}))
        .collect())
}

fn channels_json(c: &Connection) -> Result<Vec<Value>, Response> {
    Ok(db::all_channels(c).map_err(internal)?.into_iter().filter(|(ch, _)| ch.kind != "voice" && ch.kind != "ptt").map(|(ch, _)| json!({"id": ch.id, "name": ch.name, "kind": ch.kind})).collect())
}

fn channel_ok(c: &Connection, id: i64) -> bool {
    db::channel_by_id(c, id).ok().flatten().is_some_and(|ch| ch.kind != "voice" && ch.kind != "ptt")
}

fn words(list: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in list.iter().map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty() && w.chars().count() <= 40) {
        if !out.contains(&w) {
            out.push(w);
        }
    }
    out.truncate(500);
    out
}

fn hosts(list: &[String]) -> Vec<String> {
    let mut out: Vec<String> = list.iter().filter_map(|h| directory::clean_host(h)).collect();
    out.dedup();
    out.truncate(100);
    out
}

// ------------------------------------------------------------------ auto-moderation

fn automod_json(app: &App) -> Result<Value, Response> {
    let c = app.db.lock().unwrap();
    let s = community::load(&c).automod;
    let mut st = c
        .prepare(
            "SELECT l.id, l.ts, u.username, ch.name, l.rule, l.detail, l.actions, l.excerpt FROM automod_log l
             LEFT JOIN users u ON u.id = l.user_id LEFT JOIN channels ch ON ch.id = l.channel_id ORDER BY l.id DESC LIMIT 100",
        )
        .map_err(internal)?;
    let log: Vec<Value> = st
        .query_map([], |r| {
            Ok(json!({"id": r.get::<_, i64>(0)?, "ts": r.get::<_, i64>(1)?, "user": r.get::<_, Option<String>>(2)?, "channel": r.get::<_, Option<String>>(3)?,
                "rule": r.get::<_, String>(4)?, "detail": r.get::<_, String>(5)?, "actions": serde_json::from_str::<Value>(&r.get::<_, String>(6)?).unwrap_or(json!([])),
                "excerpt": r.get::<_, String>(7)?}))
        })
        .map_err(internal)?
        .collect::<rusqlite::Result<_>>()
        .map_err(internal)?;
    let week: Vec<(String, i64)> = c
        .prepare("SELECT rule, COUNT(*) FROM automod_log WHERE ts > ?1 GROUP BY rule")
        .map_err(internal)?
        .query_map([now_ms() - 7 * 86_400_000], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(internal)?
        .collect::<rusqlite::Result<_>>()
        .map_err(internal)?;
    Ok(json!({
        "automod": s, "log": log, "week": week.into_iter().map(|(k, n)| json!({"rule": k, "count": n})).collect::<Vec<_>>(),
        "roles": roles_json(&c)?, "channels": channels_json(&c)?,
        "rules": RULE_TR.iter().map(|(k, n)| json!({"key": k, "name": tx!(n)})).collect::<Vec<_>>(),
        "builtin_count": community::BUILTIN_WORDS.len(),
    }))
}

pub async fn automod_get(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    admin_user(&app, &headers)?;
    Ok(Json(automod_json(&app)?))
}

fn clean_actions(a: &mut community::Actions) {
    a.mute_minutes = a.mute_minutes.clamp(0, 60 * 24 * 28);
}

pub async fn automod_save(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<Value>) -> Res {
    let me = admin_user(&app, &headers)?;
    let mut a: Automod = serde_json::from_value(req.get("automod").cloned().unwrap_or(req.clone())).map_err(|e| bad(tx!("admin.err.settings_read", e = e.to_string())))?;
    {
        let c = app.db.lock().unwrap();
        a.profanity.words = words(&a.profanity.words);
        a.profanity.allow = words(&a.profanity.allow);
        a.invites.allow_hosts = hosts(&a.invites.allow_hosts);
        a.links.allow_hosts = hosts(&a.links.allow_hosts);
        a.links.channels.retain(|id| channel_ok(&c, *id));
        a.exempt_channels.retain(|id| channel_ok(&c, *id));
        a.exempt_roles.retain(|id| crate::perms::role(&c, *id).ok().flatten().is_some());
        a.log_channel = a.log_channel.filter(|id| channel_ok(&c, *id));
        a.new_members.minutes = a.new_members.minutes.clamp(1, 60 * 24 * 30);
        a.mentions.max = a.mentions.max.clamp(1, 50);
        a.spam.repeats = a.spam.repeats.clamp(2, 20);
        a.spam.burst = a.spam.burst.clamp(3, 60);
        a.caps.min_letters = a.caps.min_letters.clamp(4, 200);
        a.caps.percent = a.caps.percent.clamp(50, 100);
        for x in [&mut a.profanity.actions, &mut a.invites.actions, &mut a.links.actions, &mut a.new_members.actions, &mut a.mentions.actions, &mut a.spam.actions, &mut a.caps.actions] {
            clean_actions(x);
        }
        let mut all = community::load(&c);
        let was = all.automod.enabled;
        all.automod = a.clone();
        community::save(&c, &all).map_err(internal)?;
        let on: Vec<&str> = [
            ("profanity", a.profanity.enabled),
            ("invites", a.invites.enabled),
            ("links", a.links.enabled),
            ("new_members", a.new_members.enabled),
            ("mentions", a.mentions.enabled),
            ("spam", a.spam.enabled),
            ("caps", a.caps.enabled),
        ]
        .into_iter()
        .filter(|x| x.1)
        .map(|x| x.0)
        .collect();
        crate::audit::log(&c, me.id, "automod.settings", None, json!({"enabled": a.enabled, "was": was, "rules": on})).map_err(internal)?;
    }
    Ok(Json(automod_json(&app)?))
}

// ------------------------------------------------------------------ welcome

fn welcome_json(app: &App) -> Result<Value, Response> {
    let c = app.db.lock().unwrap();
    let w = community::load(&c).welcome;
    let st = app.settings();
    let pending: i64 = c
        .query_row("SELECT COUNT(*) FROM users WHERE welcome_done IS NULL AND kind = 'user' AND role <> 'owner' AND created >= ?1", [w.enabled_at.unwrap_or(i64::MAX)], |r| r.get(0))
        .unwrap_or(0);
    let mut picks = Vec::new();
    for ir in &w.roles {
        let n: i64 = c.query_row("SELECT COUNT(*) FROM user_roles WHERE role_id = ?1", [ir.role], |r| r.get(0)).unwrap_or(0);
        picks.push(json!({"role": ir.role, "members": n}));
    }
    Ok(json!({
        "welcome": w, "roles": roles_json(&c)?, "channels": channels_json(&c)?, "picks": picks, "pending": pending,
        "rules": st.rules, "verification": st.verification, "server": st.name, "brand_welcome": st.brand.welcome,
    }))
}

pub async fn welcome_get(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    admin_user(&app, &headers)?;
    Ok(Json(welcome_json(&app)?))
}

pub async fn welcome_save(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<Value>) -> Res {
    let me = admin_user(&app, &headers)?;
    let mut w: Welcome = serde_json::from_value(req.get("welcome").cloned().unwrap_or(req.clone())).map_err(|e| bad(tx!("admin.err.settings_read", e = e.to_string())))?;
    {
        let c = app.db.lock().unwrap();
        let my_rank = crate::perms::rank(&c, me.id).map_err(internal)?;
        let mut seen = Vec::new();
        for ir in &mut w.roles {
            let Some(r) = crate::perms::role(&c, ir.role).map_err(internal)? else { return Err(bad(tx!("admin.err.role_gone"))) };
            if r.id == crate::perms::EVERYONE || r.perms & POWERFUL != 0 {
                return Err(bad(tx!("admin.err.role_powerful_self", role = r.name)));
            }
            if r.position >= my_rank {
                return Err(bad(tx!("admin.err.role_above_give", role = r.name)));
            }
            if seen.contains(&r.id) {
                return Err(bad(tx!("admin.err.role_twice", role = r.name)));
            }
            seen.push(r.id);
            ir.emoji = ir.emoji.trim().chars().take(8).collect();
            ir.description = ir.description.trim().chars().take(100).collect();
        }
        if w.roles.len() > 25 {
            return Err(bad(tx!("admin.err.interest_max")));
        }
        w.max_roles = w.max_roles.clamp(0, 25);
        w.intro_channel = w.intro_channel.filter(|id| channel_ok(&c, *id));
        w.message_channel = w.message_channel.filter(|id| channel_ok(&c, *id));
        if !matches!(w.message_mode.as_str(), "off" | "channel" | "dm") {
            return Err(bad(tx!("admin.err.welcome_mode")));
        }
        if w.message_mode == "channel" && w.message_channel.is_none() {
            return Err(bad(tx!("admin.err.welcome_channel")));
        }
        w.message = w.message.trim().chars().take(1000).collect();
        if w.message_mode != "off" && w.message.is_empty() {
            return Err(bad(tx!("admin.err.welcome_empty")));
        }
        let mut all = community::load(&c);
        // Only those who join after it is turned on are greeted.
        w.enabled_at = match (all.welcome.enabled, w.enabled) {
            (false, true) => Some(now_ms()),
            (_, true) => all.welcome.enabled_at.or(Some(now_ms())),
            _ => None,
        };
        all.welcome = w.clone();
        community::save(&c, &all).map_err(internal)?;
        crate::audit::log(&c, me.id, "welcome.settings", None, json!({"enabled": w.enabled, "roles": w.roles.len(), "message": w.message_mode})).map_err(internal)?;
        for u in app.hub.online_users() {
            if let Ok(v) = crate::api::safety_for(&app, &c, u) {
                app.hub.send_user(u, &crate::hub::event("safety.changed", v), None);
            }
        }
    }
    Ok(Json(welcome_json(&app)?))
}

// ------------------------------------------------------------------ role rewards

fn rewards_json(app: &App) -> Result<Value, Response> {
    let c = app.db.lock().unwrap();
    let list = cm::rewards(&c).map_err(|e| internal(e.msg))?;
    let mut out = Vec::new();
    for r in &list {
        let n: i64 = c.query_row("SELECT COUNT(*) FROM reward_grants WHERE reward_id = ?1", [r.id], |x| x.get(0)).unwrap_or(0);
        let role = crate::perms::role(&c, r.role).map_err(internal)?;
        out.push(json!({"id": r.id, "kind": r.kind, "game": r.game, "threshold": r.threshold, "role_id": r.role, "role": role.as_ref().map(|x| x.name.clone()),
            "color": role.as_ref().and_then(|x| x.color.clone()), "remove_below": r.remove_below, "notify": r.notify, "granted": n}));
    }
    let games: Vec<Value> = crate::games::KINDS.iter().map(|k| json!({"key": k.key, "name": k.name()})).collect();
    Ok(json!({
        "rewards": out, "roles": roles_json(&c)?, "games": games,
        "kinds": REWARD_KINDS.iter().map(|(k, n)| json!({"key": k, "name": tx!(n)})).collect::<Vec<_>>(),
        "ranks": ([("bronze", 1000), ("silver", 1150), ("gold", 1300), ("platinum", 1450), ("diamond", 1600), ("master", 1800)].iter().map(|(k, v)| json!([tx!(&format!("game.rank.{k}")), v])).collect::<Vec<_>>()),
    }))
}

pub async fn rewards_get(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    admin_user(&app, &headers)?;
    Ok(Json(rewards_json(&app)?))
}

#[derive(Deserialize)]
pub struct RewardReq {
    #[serde(default)]
    id: Option<i64>,
    kind: String,
    #[serde(default)]
    game: String,
    threshold: i64,
    role_id: i64,
    #[serde(default)]
    remove_below: bool,
    #[serde(default = "yes")]
    notify: bool,
}

fn yes() -> bool {
    true
}

pub async fn rewards_save(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<RewardReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    if !REWARD_KINDS.iter().any(|k| k.0 == req.kind) {
        return Err(bad(tx!("admin.err.reward_kind")));
    }
    if req.kind == "game_rating" && !req.game.is_empty() && crate::games::kind(&req.game).is_none() {
        return Err(bad(tx!("admin.err.no_game")));
    }
    let max = match req.kind.as_str() {
        "messages" => 10_000_000,
        "days" => 36_500,
        "voice_minutes" => 6_000_000,
        _ => 5000,
    };
    if !(1..=max).contains(&req.threshold) {
        return Err(bad(tx!("admin.err.threshold")));
    }
    {
        let c = app.db.lock().unwrap();
        let role = crate::perms::role(&c, req.role_id).map_err(internal)?.ok_or_else(|| bad(tx!("admin.err.no_role")))?;
        if role.id == crate::perms::EVERYONE || role.perms & POWERFUL != 0 {
            return Err(bad(tx!("admin.err.role_powerful_auto", role = role.name)));
        }
        if role.position >= crate::perms::rank(&c, me.id).map_err(internal)? {
            return Err(bad(tx!("admin.err.role_above_reward", role = role.name)));
        }
        let game = if req.kind == "game_rating" { req.game.clone() } else { String::new() };
        match req.id {
            Some(id) => {
                let n = c
                    .execute(
                        "UPDATE role_rewards SET kind = ?2, game = ?3, threshold = ?4, role_id = ?5, remove_below = ?6, notify = ?7 WHERE id = ?1",
                        params![id, req.kind, game, req.threshold, req.role_id, req.remove_below, req.notify],
                    )
                    .map_err(internal)?;
                if n == 0 {
                    return Err(fail(StatusCode::NOT_FOUND, tx!("admin.err.no_reward")));
                }
            }
            None => {
                let n: i64 = c.query_row("SELECT COUNT(*) FROM role_rewards", [], |r| r.get(0)).map_err(internal)?;
                if n >= 50 {
                    return Err(bad(tx!("admin.err.rewards_max")));
                }
                c.execute(
                    "INSERT INTO role_rewards (kind, game, threshold, role_id, remove_below, notify, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![req.kind, game, req.threshold, req.role_id, req.remove_below, req.notify, now_ms()],
                )
                .map_err(internal)?;
            }
        }
        crate::audit::log(&c, me.id, "reward.settings", Some(&role.name), json!({"kind": req.kind, "threshold": req.threshold})).map_err(internal)?;
    }
    Ok(Json(rewards_json(&app)?))
}

pub async fn rewards_delete(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Res {
    let me = admin_user(&app, &headers)?;
    {
        let c = app.db.lock().unwrap();
        // The roles it gave stay; only the rule goes.
        let n = c.execute("DELETE FROM role_rewards WHERE id = ?1", [id]).map_err(internal)?;
        if n == 0 {
            return Err(fail(StatusCode::NOT_FOUND, tx!("admin.err.no_reward")));
        }
        crate::audit::log(&c, me.id, "reward.delete", None, json!({"id": id})).map_err(internal)?;
    }
    Ok(Json(rewards_json(&app)?))
}

pub async fn rewards_apply(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    admin_user(&app, &headers)?;
    let a = app.clone();
    let (given, taken) = tokio::task::spawn_blocking(move || cm::rewards_apply(&a, None)).await.map_err(internal)?.map_err(|e| internal(e.msg))?;
    let mut v = rewards_json(&app)?;
    v["given"] = json!(given);
    v["taken"] = json!(taken);
    Ok(Json(v))
}

// ------------------------------------------------------------------ discovery

fn discovery_json(app: &App) -> Result<Value, Response> {
    let c = app.db.lock().unwrap();
    let d = community::load(&c).discovery;
    let st = app.settings();
    let info = app.info();
    Ok(json!({
        "discovery": d,
        "host": directory::own_host(app).ok(), "host_error": directory::own_host(app).err(),
        "categories": CATEGORIES.iter().map(|(k, n)| json!({"key": k, "name": tx!(n)})).collect::<Vec<_>>(),
        "languages": LANGUAGES.iter().map(|(k, n)| json!({"key": k, "name": tx!(n)})).collect::<Vec<_>>(),
        "brand": {"name": st.name, "description": st.brand.description, "icon": info.icon, "banner": info.banner, "color": info.color, "registration": info.registration},
        "directory_mode": app.cfg.directory.enabled,
        "online": app.hub.online_users().len(),
        "members": c.query_row("SELECT COUNT(*) FROM users WHERE verified = 1 AND kind = 'user'", [], |r| r.get::<_, i64>(0)).unwrap_or(0),
    }))
}

pub async fn discovery_get(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    admin_user(&app, &headers)?;
    Ok(Json(discovery_json(&app)?))
}

#[derive(Deserialize)]
pub struct DiscoveryReq {
    enabled: bool,
    category: String,
    #[serde(default)]
    languages: Vec<String>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    description: String,
    #[serde(default)]
    directory_url: String,
}

pub async fn discovery_save(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<DiscoveryReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    if !CATEGORIES.iter().any(|c| c.0 == req.category) {
        return Err(bad(tx!("admin.err.category")));
    }
    let langs: Vec<String> = req.languages.iter().filter(|l| LANGUAGES.iter().any(|x| x.0 == l.as_str())).take(5).cloned().collect();
    if req.enabled && langs.is_empty() {
        return Err(bad(tx!("admin.err.language")));
    }
    let mut tags: Vec<String> = Vec::new();
    for t in req.tags.iter().map(|t| t.trim().trim_start_matches('#').to_lowercase()).filter(|t| !t.is_empty()) {
        if t.chars().count() > 24 {
            return Err(bad(tx!("admin.err.tag_long")));
        }
        if !tags.contains(&t) {
            tags.push(t);
        }
    }
    if tags.len() > 8 {
        return Err(bad(tx!("admin.err.tags_max")));
    }
    let description: String = req.description.trim().to_string();
    if description.chars().count() > 300 {
        return Err(bad(tx!("admin.err.description_long")));
    }
    let url = if req.directory_url.trim().is_empty() { community::DEFAULT_DIRECTORY.to_string() } else { req.directory_url.trim().trim_end_matches('/').to_string() };
    if !url.starts_with("https://") && !(url.starts_with("http://") && app.cfg.directory.listing_allow_http) {
        return Err(bad(tx!("admin.err.directory_https")));
    }
    if req.enabled {
        directory::own_host(&app).map_err(|e| bad(&e))?;
    }
    {
        let c = app.db.lock().unwrap();
        let mut all = community::load(&c);
        let d = &mut all.discovery;
        d.enabled = req.enabled;
        d.category = req.category.clone();
        d.languages = langs;
        d.tags = tags;
        d.description = description;
        d.directory_url = url;
        community::save(&c, &all).map_err(internal)?;
        crate::audit::log(&c, me.id, "discovery.settings", None, json!({"enabled": req.enabled, "category": req.category})).map_err(internal)?;
    }
    let result = directory::sync(&app).await;
    let mut v = discovery_json(&app)?;
    v["sync_error"] = json!(result.err());
    Ok(Json(v))
}

// ------------------------------------------------------------------ directory admin

fn directory_json(app: &App) -> Result<Value, Response> {
    let c = app.db.lock().unwrap();
    let hosts: Vec<String> = c.prepare("SELECT host FROM directory_servers ORDER BY banned, hidden, last_seen DESC").map_err(internal)?.query_map([], |r| r.get(0)).map_err(internal)?.collect::<rusqlite::Result<_>>().map_err(internal)?;
    let mut entries = Vec::new();
    for h in hosts {
        if let Some(mut e) = directory::entry_json(&c, &h, true).map_err(internal)? {
            e["reports"] = json!(c.query_row("SELECT COUNT(*) FROM directory_reports WHERE host = ?1 AND status = 'open'", [&h], |r| r.get::<_, i64>(0)).unwrap_or(0));
            entries.push(e);
        }
    }
    let reports: Vec<Value> = c
        .prepare("SELECT id, host, reason, note, ts, status FROM directory_reports ORDER BY status = 'open' DESC, id DESC LIMIT 200")
        .map_err(internal)?
        .query_map([], |r| {
            let reason: String = r.get(2)?;
            Ok(json!({"id": r.get::<_, i64>(0)?, "host": r.get::<_, String>(1)?, "reason": reason,
                "reason_name": directory::REPORT_REASONS.iter().find(|x| x.0 == reason).map(|x| tx!(x.1)).unwrap_or_else(|| tx!("directory.reason.other")),
                "note": r.get::<_, String>(3)?, "ts": r.get::<_, i64>(4)?, "status": r.get::<_, String>(5)?}))
        })
        .map_err(internal)?
        .collect::<rusqlite::Result<_>>()
        .map_err(internal)?;
    Ok(json!({"entries": entries, "reports": reports, "stale_hours": directory::STALE_MS / 3_600_000}))
}

fn directory_admin(app: &App) -> Result<(), Response> {
    if app.cfg.directory.enabled {
        Ok(())
    } else {
        Err(fail(StatusCode::NOT_FOUND, tx!("admin.err.not_directory")))
    }
}

pub async fn directory_get(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    admin_user(&app, &headers)?;
    directory_admin(&app)?;
    Ok(Json(directory_json(&app)?))
}

#[derive(Deserialize)]
pub struct EntryReq {
    host: String,
    #[serde(default)]
    hidden: Option<bool>,
    #[serde(default)]
    banned: Option<bool>,
    #[serde(default)]
    featured: Option<bool>,
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    delete: bool,
}

pub async fn directory_entry(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<EntryReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    directory_admin(&app)?;
    {
        let c = app.db.lock().unwrap();
        let exists = c.query_row("SELECT 1 FROM directory_servers WHERE host = ?1", [&req.host], |_| Ok(())).optional().map_err(internal)?.is_some();
        if !exists {
            return Err(fail(StatusCode::NOT_FOUND, tx!("admin.err.not_listed")));
        }
        if req.delete {
            c.execute("DELETE FROM directory_servers WHERE host = ?1", [&req.host]).map_err(internal)?;
        }
        for (col, v) in [("hidden", req.hidden), ("banned", req.banned), ("featured", req.featured)] {
            if let Some(b) = v {
                c.execute(&format!("UPDATE directory_servers SET {col} = ?2 WHERE host = ?1"), params![req.host, b]).map_err(internal)?;
            }
        }
        if let Some(n) = &req.note {
            c.execute("UPDATE directory_servers SET note = ?2 WHERE host = ?1", params![req.host, n.chars().take(300).collect::<String>()]).map_err(internal)?;
        }
        if req.banned == Some(true) || req.hidden == Some(true) || req.delete {
            c.execute("UPDATE directory_reports SET status = 'resolved' WHERE host = ?1 AND status = 'open'", [&req.host]).map_err(internal)?;
        }
        crate::audit::log(&c, me.id, "directory.entry", Some(&req.host), json!({"hidden": req.hidden, "banned": req.banned, "featured": req.featured, "delete": req.delete}))
            .map_err(internal)?;
    }
    Ok(Json(directory_json(&app)?))
}

#[derive(Deserialize)]
pub struct ReportReq {
    status: String,
}

pub async fn directory_report(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(req): Json<ReportReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    directory_admin(&app)?;
    if !matches!(req.status.as_str(), "open" | "resolved" | "dismissed") {
        return Err(bad(tx!("admin.err.status")));
    }
    {
        let c = app.db.lock().unwrap();
        c.execute("UPDATE directory_reports SET status = ?2 WHERE id = ?1", params![id, req.status]).map_err(internal)?;
        crate::audit::log(&c, me.id, "directory.report", Some(&format!("#{id}")), json!({"status": req.status})).map_err(internal)?;
    }
    Ok(Json(directory_json(&app)?))
}

pub fn routes() -> axum::Router<Arc<App>> {
    use axum::routing::{delete, get, post};
    axum::Router::new()
        .route("/api/admin/automod", get(automod_get).post(automod_save))
        .route("/api/admin/welcome", get(welcome_get).post(welcome_save))
        .route("/api/admin/rewards", get(rewards_get).post(rewards_save))
        .route("/api/admin/rewards/apply", post(rewards_apply))
        .route("/api/admin/rewards/{id}", delete(rewards_delete))
        .route("/api/admin/discovery", get(discovery_get).post(discovery_save))
        .route("/api/admin/directory", get(directory_get))
        .route("/api/admin/directory/entry", post(directory_entry))
        .route("/api/admin/directory/reports/{id}", post(directory_report))
}
