//! Community features on the WebSocket side (karar 0048 §D). A child module of `api`.
//!
//! * message templates: `template.list|create|update|delete`, the `/snippet` command
//! * the welcome flow: `welcome.get|roles|done`, what happens when someone joins
//! * auto-moderation: [`automod`] runs before a channel message is stored
//! * role rewards: [`rewards_apply`] (every ten minutes and from the panel)

use super::*;
use crate::community::{self, Actions};
use rusqlite::{params, OptionalExtension};

pub const AUTOMOD: &str = "automod";
const MAX_PERSONAL: i64 = 100;
const MAX_SERVER: i64 = 200;

pub(crate) fn handles(m: &str) -> bool {
    m.starts_with("template.") || m.starts_with("welcome.")
}

pub(super) fn handle(app: &App, conn: &Conn, m: &str, p: &Value) -> R {
    let me = conn.me()?.clone();
    match m {
        "template.list" => {
            let c = app.db.lock().unwrap();
            templates_json(&c, me.id)
        }
        "template.create" | "template.update" | "template.delete" => template_change(app, &me, m, p),
        "welcome.get" => {
            let c = app.db.lock().unwrap();
            welcome_full(app, &c, me.id)
        }
        "welcome.roles" => welcome_roles(app, &me, p),
        "welcome.done" => {
            let c = app.db.lock().unwrap();
            c.execute("UPDATE users SET welcome_done = COALESCE(welcome_done, ?2) WHERE id = ?1", params![me.id, now_ms()])?;
            let w = community::load(&c).welcome;
            if let Some(ch) = w.intro_channel.and_then(|id| db::channel_by_id(&c, id).ok().flatten()) {
                if db::membership(&c, ch.id, me.id)?.is_none() && !db::is_banned(&c, ch.id, me.id)? && perms::channel(&c, &ch, me.id)? & perms::VIEW != 0 {
                    roles::join_and_tell(app, &c, &ch, me.id)?;
                }
            }
            app.hub.send_user(me.id, &event("safety.changed", moderation::safety_json(app, &c, me.id)?), None);
            welcome_full(app, &c, me.id)
        }
        _ => Err(bad(tx!("error.unknown_method", method = m))),
    }
}

// ------------------------------------------------------------------ templates

fn fold_name(s: &str) -> String {
    commands::fold(s.trim())
}

fn template_row(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": r.get::<_, i64>(0)?, "scope": if r.get::<_, Option<i64>>(1)?.is_some() { "personal" } else { "server" },
        "name": r.get::<_, String>(2)?, "text": r.get::<_, String>(3)?, "updated": r.get::<_, i64>(4)?,
        "by": r.get::<_, Option<String>>(5)?,
    }))
}

const TEMPLATE_COLS: &str = "t.id, t.owner, t.name, t.text, t.updated, u.username";

pub(crate) fn templates_json(c: &Connection, me: i64) -> R {
    let mut st = c.prepare(&format!("SELECT {TEMPLATE_COLS} FROM templates t LEFT JOIN users u ON u.id = t.created_by WHERE t.owner = ?1 ORDER BY t.lname"))?;
    let personal: Vec<Value> = st.query_map([me], template_row)?.collect::<rusqlite::Result<_>>()?;
    let mut st = c.prepare(&format!("SELECT {TEMPLATE_COLS} FROM templates t LEFT JOIN users u ON u.id = t.created_by WHERE t.owner IS NULL ORDER BY t.lname"))?;
    let server: Vec<Value> = st.query_map([], template_row)?.collect::<rusqlite::Result<_>>()?;
    Ok(json!({ "personal": personal, "server": server, "can_manage": perms::base(c, me)? & perms::MANAGE_SERVER != 0 }))
}

fn template_change(app: &App, me: &AuthUser, m: &str, p: &Value) -> R {
    let c = app.db.lock().unwrap();
    let manage = perms::base(&c, me.id)? & perms::MANAGE_SERVER != 0;
    let name = os(p, "name").map(|n| n.trim().to_string());
    let text = os(p, "text").map(|t| t.trim().to_string());
    if let Some(n) = &name {
        let len = n.chars().count();
        if len == 0 || len > 32 || n.contains(char::is_whitespace) {
            return Err(bad(tx!("snippet.err.name")));
        }
    }
    if let Some(t) = &text {
        if t.is_empty() {
            return Err(bad(tx!("snippet.err.empty")));
        }
        if t.chars().count() > 2000 {
            return Err(ApiError::new(code::TOO_LARGE, tx!("snippet.err.long")));
        }
    }
    let scope_owner: Option<i64>;
    let id: i64;
    match m {
        "template.create" => {
            let server = os(p, "scope") == Some("server");
            if server && !manage {
                return Err(ApiError::new(code::FORBIDDEN, tx!("snippet.err.admins")));
            }
            let (Some(n), Some(t)) = (name.clone(), text.clone()) else { return Err(bad(tx!("snippet.err.required"))) };
            scope_owner = if server { None } else { Some(me.id) };
            let count: i64 = c.query_row("SELECT COUNT(*) FROM templates WHERE owner IS ?1", [scope_owner], |r| r.get(0))?;
            if count >= if server { MAX_SERVER } else { MAX_PERSONAL } {
                return Err(ApiError::new(code::TOO_LARGE, if server { tx!("snippet.err.max_server") } else { tx!("snippet.err.max_personal") }));
            }
            let taken: bool = c.query_row("SELECT 1 FROM templates WHERE owner IS ?1 AND lname = ?2", params![scope_owner, fold_name(&n)], |_| Ok(())).optional()?.is_some();
            if taken {
                return Err(ApiError::new(code::CONFLICT, tx!("snippet.err.exists", n = n)));
            }
            c.execute(
                "INSERT INTO templates (owner, name, lname, text, created_by, created, updated) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
                params![scope_owner, n, fold_name(&n), t, me.id, now_ms()],
            )?;
            id = c.last_insert_rowid();
            if server {
                crate::audit::log(&c, me.id, "template.create", Some(&n), json!({}))?;
            }
        }
        _ => {
            id = i(p, "id")?;
            let owner: Option<Option<i64>> = c.query_row("SELECT owner FROM templates WHERE id = ?1", [id], |r| r.get(0)).optional()?;
            let Some(owner) = owner else { return Err(ApiError::new(code::NOT_FOUND, tx!("snippet.err.not_found"))) };
            match owner {
                Some(o) if o != me.id => return Err(ApiError::new(code::NOT_FOUND, tx!("snippet.err.not_found"))),
                None if !manage => return Err(ApiError::new(code::FORBIDDEN, tx!("snippet.err.admins"))),
                _ => {}
            }
            scope_owner = owner;
            let label: String = c.query_row("SELECT name FROM templates WHERE id = ?1", [id], |r| r.get(0))?;
            if m == "template.delete" {
                c.execute("DELETE FROM templates WHERE id = ?1", [id])?;
                if owner.is_none() {
                    crate::audit::log(&c, me.id, "template.delete", Some(&label), json!({}))?;
                }
            } else {
                if let Some(n) = &name {
                    let taken: bool = c
                        .query_row("SELECT 1 FROM templates WHERE owner IS ?1 AND lname = ?2 AND id <> ?3", params![owner, fold_name(n), id], |_| Ok(()))
                        .optional()?
                        .is_some();
                    if taken {
                        return Err(ApiError::new(code::CONFLICT, tx!("snippet.err.exists", n = n)));
                    }
                    c.execute("UPDATE templates SET name = ?2, lname = ?3, updated = ?4 WHERE id = ?1", params![id, n, fold_name(n), now_ms()])?;
                }
                if let Some(t) = &text {
                    c.execute("UPDATE templates SET text = ?2, updated = ?3 WHERE id = ?1", params![id, t, now_ms()])?;
                }
                if owner.is_none() {
                    crate::audit::log(&c, me.id, "template.update", Some(name.as_deref().unwrap_or(&label)), json!({}))?;
                }
            }
        }
    }
    // Server templates: everyone's menus; personal ones: my other devices.
    let frame = event("templates.changed", json!({ "scope": if scope_owner.is_some() { "personal" } else { "server" } }));
    match scope_owner {
        Some(u) => app.hub.send_user(u, &frame, None),
        None => app.hub.send_all(&frame),
    }
    let one = c.query_row(&format!("SELECT {TEMPLATE_COLS} FROM templates t LEFT JOIN users u ON u.id = t.created_by WHERE t.id = ?1"), [id], template_row).optional()?;
    let mut out = templates_json(&c, me.id)?;
    out["template"] = json!(one);
    Ok(out)
}

/// For `/snippet name`: my template first, then the server's; an exact name, or the only one
/// starting with it.
pub(crate) fn find_template(c: &Connection, me: i64, name: &str) -> Result<Option<(String, String)>, ApiError> {
    let want = fold_name(name);
    let mut st = c.prepare("SELECT name, lname, text, owner FROM templates WHERE owner = ?1 OR owner IS NULL ORDER BY owner IS NULL, lname")?;
    let all: Vec<(String, String, String)> = st.query_map([me], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
    if let Some(t) = all.iter().find(|t| t.1 == want) {
        return Ok(Some((t.0.clone(), t.2.clone())));
    }
    let starts: Vec<&(String, String, String)> = all.iter().filter(|t| t.1.starts_with(&want)).collect();
    Ok((starts.len() == 1).then(|| (starts[0].0.clone(), starts[0].2.clone())))
}

// ------------------------------------------------------------------ welcome

/// Is the welcome flow waiting for `user`?
fn welcome_pending(c: &Connection, w: &community::Welcome, user: i64) -> Result<bool, ApiError> {
    if !w.enabled {
        return Ok(false);
    }
    let row: Option<(Option<i64>, i64, String, String)> =
        c.query_row("SELECT welcome_done, created, kind, role FROM users WHERE id = ?1", [user], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()?;
    let Some((done, created, kind, role)) = row else { return Ok(false) };
    Ok(done.is_none() && kind == "user" && role != "owner" && created >= w.enabled_at.unwrap_or(0))
}

/// What `safety` (in `ready` and `safety.changed`) says about the welcome flow.
pub(super) fn welcome_brief(c: &Connection, user: i64) -> Result<Value, ApiError> {
    let w = community::load(c).welcome;
    Ok(json!({ "enabled": w.enabled, "pending": welcome_pending(c, &w, user)?, "roles": !w.roles.is_empty() }))
}

fn welcome_full(app: &App, c: &Connection, user: i64) -> R {
    let w = community::load(c).welcome;
    let mine = perms::user_roles(c, user)?;
    let mut roles = Vec::new();
    for ir in &w.roles {
        if let Some(r) = perms::role(c, ir.role)? {
            roles.push(json!({"id": r.id, "name": r.name, "color": r.color, "emoji": ir.emoji, "description": ir.description, "selected": mine.contains(&r.id)}));
        }
    }
    let intro = w.intro_channel.and_then(|id| db::channel_by_id(c, id).ok().flatten()).map(|ch| ch.name);
    let st = app.settings();
    let accepted: Option<i64> = c.query_row("SELECT rules_accepted FROM users WHERE id = ?1", [user], |r| r.get(0))?;
    Ok(json!({
        "enabled": w.enabled, "pending": welcome_pending(c, &w, user)?,
        "server": st.name, "welcome": st.brand.welcome, "rules": st.rules,
        "rules_required": matches!(st.verification.as_str(), "rules" | "both") && !st.rules.trim().is_empty(),
        "rules_accepted": accepted,
        "roles": roles, "max_roles": w.max_roles, "intro_channel": intro,
    }))
}

fn welcome_roles(app: &App, me: &AuthUser, p: &Value) -> R {
    let want: Vec<i64> = p.get("roles").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_i64).collect()).unwrap_or_default();
    let mut leaves = Vec::new();
    let out = {
        let c = app.db.lock().unwrap();
        let w = community::load(&c).welcome;
        let offered: Vec<i64> = w.roles.iter().map(|r| r.role).collect();
        if want.iter().any(|r| !offered.contains(r)) {
            return Err(bad(tx!("welcome.err.role_not_offered")));
        }
        if w.max_roles > 0 && want.len() as i64 > w.max_roles {
            return Err(bad(tx!("welcome.err.max_roles", max = w.max_roles)));
        }
        // The rules come first: choosing a role must not get around them.
        let st = app.settings();
        if matches!(st.verification.as_str(), "rules" | "both") && !st.rules.trim().is_empty() {
            let accepted: Option<i64> = c.query_row("SELECT rules_accepted FROM users WHERE id = ?1", [me.id], |r| r.get(0))?;
            if accepted.is_none() {
                return Err(ApiError::new(code::VERIFICATION, tx!("cmd.err.accept_rules")));
            }
        }
        let mut changed = false;
        for r in &offered {
            // A role that became powerful after it was offered is never handed out.
            let safe = perms::role(&c, *r)?.is_some_and(|x| x.perms & community::POWERFUL == 0 && x.id != perms::EVERYONE);
            let on = want.contains(r) && safe;
            if perms::set_user_role(&c, me.id, *r, on)? {
                changed = true;
            }
        }
        if changed {
            crate::audit::log(&c, me.id, "welcome.roles", Some(&me.username), json!({"roles": want}))?;
            roles::drop_user_cache(app, &c, me.id);
            roles::refresh_access(app, &c, &mut leaves)?;
        }
        welcome_full(app, &c, me.id)?
    };
    for (room, user) in leaves {
        crate::voice::leave_room(app, &room, user);
    }
    Ok(out)
}

fn fill(template: &str, user: &str, server: &str, channel: &str) -> String {
    // The admin's own text: Turkish and English placeholders both work.
    let at = format!("@{user}");
    template.replace("{kişi}", &at).replace("{kisi}", &at).replace("{user}", &at).replace("{sunucu}", server).replace("{server}", server).replace("{kanal}", channel).replace("{channel}", channel)
}

/// A new account is in (after e-mail verification, or at once): the intro channel and the
/// welcome message.
pub(super) fn on_new_member(app: &App, user: i64) {
    let r: Result<(), ApiError> = (|| {
        let c = app.db.lock().unwrap();
        let w = community::load(&c).welcome;
        let Some(u) = db::user_by_id(&c, user)? else { return Ok(()) };
        if u.kind != "user" {
            return Ok(());
        }
        let intro = w.intro_channel.and_then(|id| db::channel_by_id(&c, id).ok().flatten());
        if let Some(ch) = &intro {
            if db::membership(&c, ch.id, user)?.is_none() && perms::channel(&c, ch, user)? & perms::VIEW != 0 {
                roles::join_and_tell(app, &c, ch, user)?;
            }
        }
        let text = fill(&w.message, &u.username, &app.name(), intro.as_ref().map(|c| c.name.as_str()).unwrap_or("#genel"));
        if w.message.trim().is_empty() {
            return Ok(());
        }
        let sys = later::system_account(&c)?;
        match w.message_mode.as_str() {
            "channel" => {
                if let Some(ch) = w.message_channel.and_then(|id| db::channel_by_id(&c, id).ok().flatten()) {
                    db::add_member(&c, ch.id, sys, "member", now_ms())?;
                    post_with(app, &c, Conv::Channel(ch.id), sys, &format!("👋 {text}"), Some(json!({"welcome": u.username})))?;
                }
            }
            "dm" => {
                let dm = db::dm_id(&c, sys, user, true)?.expect("created");
                post_with(app, &c, Conv::Dm(dm), sys, &format!("👋 {text}"), Some(json!({"welcome": u.username})))?;
            }
            _ => {}
        }
        Ok(())
    })();
    if let Err(e) = r {
        tracing::warn!("karşılama: {}", e.msg);
    }
}

/// Stores a message from a server-side sender with the database already locked and tells
/// everyone in the conversation (with phone notifications).
pub(super) fn post_with(app: &App, c: &Connection, conv: Conv, from: i64, text: &str, extra: Option<Value>) -> Result<i64, ApiError> {
    super::e2ee_ch::plain_refused(c, conv, extra.as_ref())?;
    let now = now_ms();
    let id = db::insert_message_extra(c, conv, from, text, None, None, extra.as_ref(), now)?;
    super::privacy::on_insert(c, conv, id, now)?;
    let row = db::message_by_id(c, id)?.expect("just inserted");
    let users = participants(c, conv)?;
    send_new(app, c, &row, &super::store::readers(app, c, conv, users.clone()), from, None, None)?;
    push::on_message(app, c, &row, &users);
    inbox::on_message(app, c, &row, &users);
    Ok(id)
}

// ------------------------------------------------------------------ auto-moderation

/// Why a message breaks a rule: (rule key, Turkish reason, detail for the log, actions).
type Hit = (&'static str, String, String, Actions);

fn own_host(app: &App) -> String {
    community::directory::clean_host(&app.public_url()).unwrap_or_default()
}

/// Checks a channel message against the rules before it is stored. On a hit the message
/// is not stored (blocked), the actions run, and the sender gets an `automod` error.
#[allow(clippy::too_many_arguments)]
pub(super) fn automod(app: &App, c: &Connection, me: &AuthUser, conv: Conv, text: &str, files: bool, chan_perms: u64) -> Result<(), ApiError> {
    let Conv::Channel(ch) = conv else { return Ok(()) };
    let rules = community::load(c).automod;
    if !rules.enabled || rules.exempt_channels.contains(&ch) || chan_perms & perms::MANAGE_MESSAGES != 0 {
        return Ok(());
    }
    let Some(user) = db::user_by_id(c, me.id)? else { return Ok(()) };
    if !matches!(user.kind.as_str(), "user" | "guest") || user.role == "owner" || user.roles.iter().any(|r| rules.exempt_roles.contains(r)) {
        return Ok(());
    }
    let Some(hit) = find_hit(app, c, &rules, me.id, ch, text, files)? else { return Ok(()) };
    enforce(app, c, &rules, &user, ch, text, &hit)?;
    Err(ApiError::new(AUTOMOD, tx!("automod.blocked", reason = hit.1)))
}

fn find_hit(app: &App, c: &Connection, r: &community::Automod, user: i64, ch: i64, text: &str, files: bool) -> Result<Option<Hit>, ApiError> {
    if r.profanity.enabled {
        if let Some(w) = community::find_profanity(text, &r.profanity) {
            return Ok(Some(("profanity", tx!("automod.reason.profanity"), w, r.profanity.actions.clone())));
        }
    }
    if r.invites.enabled {
        if let Some(l) = community::find_invite(text, &own_host(app), &r.invites.allow_hosts) {
            return Ok(Some(("invites", tx!("automod.reason.invites"), l, r.invites.actions.clone())));
        }
    }
    if r.links.enabled && r.links.channels.contains(&ch) {
        let own = own_host(app);
        if let Some((_, l)) = community::links(text).into_iter().find(|(h, _)| *h != own && !community::host_in(h, &r.links.allow_hosts)) {
            return Ok(Some(("links", tx!("automod.reason.links"), l, r.links.actions.clone())));
        }
    }
    if r.new_members.enabled && r.new_members.minutes > 0 {
        let created: i64 = c.query_row("SELECT created FROM users WHERE id = ?1", [user], |x| x.get(0))?;
        let left = created + r.new_members.minutes * 60_000 - now_ms();
        let (names, all) = community::mention_count(text);
        let risky = files || !community::links(text).is_empty() || names > 0 || all;
        if left > 0 && risky {
            let mins = (left + 59_999) / 60_000;
            return Ok(Some((
                "new_members",
                tx!("automod.reason.new_members", minutes = r.new_members.minutes, mins = mins),
                String::new(),
                r.new_members.actions.clone(),
            )));
        }
    }
    if r.mentions.enabled {
        let (names, all) = community::mention_count(text);
        let n = names as i64 + i64::from(all);
        if n > r.mentions.max.max(1) {
            return Ok(Some(("mentions", tx!("automod.reason.mentions", max = r.mentions.max.max(1)), format!("{n} etiket"), r.mentions.actions.clone())));
        }
    }
    if r.caps.enabled {
        let (share, letters) = community::caps_share(text);
        if letters >= r.caps.min_letters.max(4) && share >= r.caps.percent.clamp(50, 100) {
            return Ok(Some(("caps", tx!("automod.reason.caps"), format!("%{share}"), r.caps.actions.clone())));
        }
    }
    if r.spam.enabled {
        let now = now_ms();
        let burst: i64 = c.query_row("SELECT COUNT(*) FROM messages WHERE from_id = ?1 AND ts > ?2", params![user, now - 10_000], |x| x.get(0))?;
        if r.spam.burst > 0 && burst >= r.spam.burst {
            return Ok(Some(("spam", tx!("automod.reason.fast"), tx!("automod.detail.burst", n = burst + 1), r.spam.actions.clone())));
        }
        if r.spam.repeats > 1 && !text.trim().is_empty() {
            let key = community::repeat_key(text);
            let mut st = c.prepare("SELECT text FROM messages WHERE from_id = ?1 AND channel_id = ?2 AND ts > ?3 AND deleted = 0 ORDER BY id DESC LIMIT 30")?;
            let same = st.query_map(params![user, ch, now - 60_000], |x| x.get::<_, String>(0))?.filter_map(Result::ok).filter(|t| community::repeat_key(t) == key).count() as i64;
            if same + 1 >= r.spam.repeats {
                return Ok(Some(("spam", tx!("automod.reason.repeat"), format!("{} kez", same + 1), r.spam.actions.clone())));
            }
        }
    }
    Ok(None)
}

/// Automod rules and the translation keys of their names.
pub const RULE_TR: &[(&str, &str)] = &[
    ("profanity", "automod.rule.profanity"),
    ("invites", "automod.rule.invites"),
    ("links", "automod.rule.links"),
    ("new_members", "automod.rule.new_members"),
    ("mentions", "automod.rule.mentions"),
    ("caps", "automod.rule.caps"),
    ("spam", "automod.rule.spam"),
];

fn enforce(app: &App, c: &Connection, rules: &community::Automod, user: &db::UserRow, ch: i64, text: &str, hit: &Hit) -> Result<(), ApiError> {
    let (rule, reason, detail, a) = hit;
    let channel = db::channel_by_id(c, ch)?.map(|x| x.name).unwrap_or_default();
    let excerpt: String = text.chars().take(300).collect();
    let mut done = vec!["block".to_string()];
    let sys = later::system_account(c)?;
    if a.mute_minutes > 0 {
        let minutes = a.mute_minutes.min(60 * 24 * 28);
        let until = now_ms() + minutes * 60_000;
        for row in db::channels_of_user(c, user.id)? {
            db::set_member_mute(c, row.id, user.id, Some(until))?;
            member_event(app, c, &row, user.id)?;
        }
        done.push(format!("mute:{minutes}"));
    }
    if a.warn {
        let msg = if a.mute_minutes > 0 {
            tx!("automod.warn_muted", channel = channel, reason = reason, time = commands::duration_text(a.mute_minutes * 60_000))
        } else {
            tx!("automod.warn", channel = channel, reason = reason)
        };
        // A guest has no private chats: the refusal itself tells them.
        if let Some(dm) = db::dm_id(c, sys, user.id, true)? {
            post_with(app, c, Conv::Dm(dm), sys, &msg, Some(json!({"automod": rule})))?;
            done.push("warn".into());
        }
    }
    c.execute(
        "INSERT INTO automod_log (ts, user_id, channel_id, rule, detail, actions, excerpt) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![now_ms(), user.id, ch, rule, detail, serde_json::to_string(&done).unwrap_or_default(), excerpt],
    )?;
    crate::audit::log(c, 0, "automod.block", Some(&user.username), json!({"rule": rule, "channel": channel, "detail": detail, "actions": done}))?;
    if a.notify {
        let label = tx!(RULE_TR.iter().find(|x| x.0 == *rule).map(|x| x.1).unwrap_or("automod.rule.other"));
        let frame = event("automod.alert", json!({"user": user.username, "channel": channel, "rule": rule, "label": label, "detail": detail, "excerpt": excerpt, "ts": now_ms()}));
        // Only to moderators who can see that channel: the excerpt is its content.
        let row = db::channel_by_id(c, ch)?;
        for u in app.hub.online_users() {
            if perms::base(c, u)? & (perms::MANAGE_MESSAGES | perms::REPORTS) != 0
                && row.as_ref().is_some_and(|r| perms::channel(c, r, u).is_ok_and(|p| p & perms::VIEW != 0))
            {
                app.hub.send_user(u, &frame, None);
            }
        }
        if let Some(log) = rules.log_channel.and_then(|id| db::channel_by_id(c, id).ok().flatten()) {
            db::add_member(c, log.id, sys, "member", now_ms())?;
            let extra = if a.mute_minutes > 0 { tx!("automod.log_muted", time = commands::duration_text(a.mute_minutes * 60_000)) } else { String::new() };
            let line = format!("🛡️ {label}: @{} · {channel}{extra}\n> {}", user.username, excerpt.replace('\n', " ").chars().take(200).collect::<String>());
            post_with(app, c, Conv::Channel(log.id), sys, &line, Some(json!({"automod": rule})))?;
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ role rewards

/// (kind, Turkish name)
/// Reward kinds and the translation keys of their names.
pub const REWARD_KINDS: &[(&str, &str)] = &[("messages", "reward.kind.messages"), ("game_rating", "reward.kind.game_rating"), ("days", "reward.kind.days"), ("voice_minutes", "reward.kind.voice_minutes")];

#[derive(Debug, Clone)]
pub(crate) struct Reward {
    pub id: i64,
    pub kind: String,
    pub game: String,
    pub threshold: i64,
    pub role: i64,
    pub remove_below: bool,
    pub notify: bool,
}

pub(crate) fn rewards(c: &Connection) -> Result<Vec<Reward>, ApiError> {
    let mut st = c.prepare("SELECT id, kind, game, threshold, role_id, remove_below, notify FROM role_rewards ORDER BY kind, threshold")?;
    let v = st
        .query_map([], |r| {
            Ok(Reward { id: r.get(0)?, kind: r.get(1)?, game: r.get(2)?, threshold: r.get(3)?, role: r.get(4)?, remove_below: r.get::<_, i64>(5)? != 0, notify: r.get::<_, i64>(6)? != 0 })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(v)
}

/// Each person's value for a reward's measure.
pub(crate) fn metric(c: &Connection, kind: &str, game: &str) -> Result<std::collections::HashMap<i64, i64>, ApiError> {
    let sql = match kind {
        "messages" => "SELECT from_id, COUNT(*) FROM messages WHERE deleted = 0 GROUP BY from_id",
        "days" => "SELECT id, (?2 - created) / 86400000 FROM users",
        "voice_minutes" => "SELECT user_id, SUM(end - start) / 60000 FROM voice_sessions GROUP BY user_id",
        "game_rating" => "SELECT user_id, MAX(rating) FROM game_stats WHERE rated > 0 AND (?1 = '' OR kind = ?1) GROUP BY user_id",
        _ => return Ok(Default::default()),
    };
    let mut st = c.prepare(sql)?;
    let n = st.parameter_count();
    let map = match n {
        2 => st.query_map(params![game, now_ms()], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?.collect::<rusqlite::Result<_>>()?,
        1 => st.query_map(params![game], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?.collect::<rusqlite::Result<_>>()?,
        _ => st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?.collect::<rusqlite::Result<_>>()?,
    };
    Ok(map)
}

fn reward_text(r: &Reward, value: i64) -> String {
    match r.kind.as_str() {
        "messages" => tx!("reward.reason.messages", n = r.threshold.max(value.min(r.threshold))),
        "days" => tx!("reward.reason.days", n = r.threshold),
        "voice_minutes" => tx!("reward.reason.voice", time = commands::duration_text(r.threshold * 60_000)),
        "game_rating" => {
            let game = if r.game.is_empty() { "none".to_string() } else { crate::games::kind_name(&r.game) };
            tx!("reward.reason.rating", game = game, value = value, rank = games_api::rank(value))
        }
        _ => tx!("reward.reason.other"),
    }
}

/// Gives and takes reward roles. `only`: just this person. Returns (given, taken).
pub(crate) fn rewards_apply(app: &App, only: Option<i64>) -> Result<(usize, usize), ApiError> {
    let mut leaves = Vec::new();
    let out = {
        let c = app.db.lock().unwrap();
        let list = rewards(&c)?;
        if list.is_empty() {
            return Ok((0, 0));
        }
        let people: Vec<i64> = c
            .prepare("SELECT id FROM users WHERE kind = 'user' AND verified = 1 AND (?1 IS NULL OR id = ?1)")?
            .query_map([only], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let sys = later::system_account(&c)?;
        let (mut given, mut taken) = (0usize, 0usize);
        let mut touched = std::collections::HashSet::new();
        let mut cache: std::collections::HashMap<(String, String), std::collections::HashMap<i64, i64>> = Default::default();
        for r in &list {
            let Some(role) = perms::role(&c, r.role)? else { continue };
            if role.perms & community::POWERFUL != 0 || role.id == perms::EVERYONE {
                continue;
            }
            let key = (r.kind.clone(), r.game.clone());
            if !cache.contains_key(&key) {
                cache.insert(key.clone(), metric(&c, &r.kind, &r.game)?);
            }
            let values = &cache[&key];
            // Who has it already, in one query (not one per person).
            let had: std::collections::HashSet<i64> = c
                .prepare("SELECT user_id FROM reward_grants WHERE reward_id = ?1")?
                .query_map([r.id], |x| x.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            for &u in &people {
                let v = values.get(&u).copied().unwrap_or(0);
                let granted = had.contains(&u);
                if v >= r.threshold && !granted {
                    if perms::set_user_role(&c, u, r.role, true)? {
                        c.execute("INSERT OR IGNORE INTO reward_grants (user_id, reward_id, ts) VALUES (?1, ?2, ?3)", params![u, r.id, now_ms()])?;
                        given += 1;
                        touched.insert(u);
                        let name = db::user_by_id(&c, u)?.map(|x| x.username).unwrap_or_default();
                        crate::audit::log(&c, 0, "reward.give", Some(&name), json!({"role": role.name, "kind": r.kind, "value": v}))?;
                        if r.notify {
                            let dm = db::dm_id(&c, sys, u, true)?.expect("created");
                            let text = tx!("reward.dm", reason = reward_text(r, v), role = role.name);
                            post_with(app, &c, Conv::Dm(dm), sys, &text, Some(json!({"reward": {"role": role.name, "kind": r.kind}})))?;
                        }
                    }
                } else if v < r.threshold && granted && r.remove_below {
                    c.execute("DELETE FROM reward_grants WHERE user_id = ?1 AND reward_id = ?2", params![u, r.id])?;
                    // Another reward may still give the same role.
                    let other: bool = c
                        .query_row("SELECT 1 FROM reward_grants g JOIN role_rewards x ON x.id = g.reward_id WHERE g.user_id = ?1 AND x.role_id = ?2", params![u, r.role], |_| Ok(()))
                        .optional()?
                        .is_some();
                    if !other && perms::set_user_role(&c, u, r.role, false)? {
                        taken += 1;
                        touched.insert(u);
                        let name = db::user_by_id(&c, u)?.map(|x| x.username).unwrap_or_default();
                        crate::audit::log(&c, 0, "reward.take", Some(&name), json!({"role": role.name, "kind": r.kind, "value": v}))?;
                    }
                }
            }
        }
        if !touched.is_empty() {
            for u in &touched {
                roles::drop_user_cache(app, &c, *u);
            }
            roles::refresh_access(app, &c, &mut leaves)?;
        }
        (given, taken)
    };
    for (room, user) in leaves {
        crate::voice::leave_room(app, &room, user);
    }
    Ok(out)
}
