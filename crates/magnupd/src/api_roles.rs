//! Roles, channel permissions, categories and channel arrangement (karar 0039).
//! A child module of `api`, so it shares its helpers.

use super::*;
use rusqlite::OptionalExtension;

fn role_arg(c: &Connection, p: &Value) -> Result<perms::Role, ApiError> {
    let id = i(p, "id").or_else(|_| i(p, "role"))?;
    perms::role(c, id)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_role")))
}

fn check_color(color: Option<&str>) -> Result<(), ApiError> {
    if let Some(col) = color {
        let ok = col.len() == 7 && col.starts_with('#') && col[1..].chars().all(|ch| ch.is_ascii_hexdigit());
        if !ok {
            return Err(bad(tx!("error.color_format")));
        }
    }
    Ok(())
}

fn check_role_name(name: &str) -> Result<String, ApiError> {
    let name = name.trim();
    let n = name.chars().count();
    if n == 0 || n > 32 || name.starts_with('@') {
        return Err(bad(tx!("error.role_name_rules")));
    }
    Ok(name.to_string())
}

/// The roles of a "Kimler yazabilir" choice (karar 0042): only for mode "roles", only
/// roles that exist.
pub(crate) fn write_roles(c: &Connection, mode: &str, p: &Value) -> Result<Vec<i64>, ApiError> {
    if !matches!(mode, "everyone" | "managers" | "roles") {
        return Err(ApiError::new(code::BAD_REQUEST, tx!("error.write_mode")));
    }
    if mode != "roles" {
        return Ok(vec![]);
    }
    let all = perms::roles(c)?;
    let mut out = Vec::new();
    for id in p.get("write_roles").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_i64) {
        if id != perms::EVERYONE && all.iter().any(|r| r.id == id) && !out.contains(&id) {
            out.push(id);
        }
    }
    if out.is_empty() {
        return Err(ApiError::new(code::BAD_REQUEST, tx!("error.pick_a_role")));
    }
    Ok(out)
}

/// Can `me` edit this role: manage roles, and the role sits below my rank.
fn can_edit_role(c: &Connection, me: i64, role: &perms::Role) -> Result<(), ApiError> {
    need_server(c, me, perms::MANAGE_ROLES, &tx!("error.cannot_manage_roles"))?;
    if role.id != perms::EVERYONE && role.position >= perms::rank(c, me)? {
        return Err(ApiError::new(code::FORBIDDEN, tx!("error.roles_below_only")));
    }
    Ok(())
}

/// Does this override, replacing the current one, take anything away from its target (a
/// new deny, or an allow removed)?
fn takes_away(c: &Connection, scope: &str, id: i64, kind: &str, target: i64, allow: u64, deny: u64) -> Result<bool, ApiError> {
    let old = perms::overrides(c, scope, id)?.into_iter().find(|o| o.kind == kind && o.target == target);
    let (oa, od) = old.map(|o| (o.allow, o.deny)).unwrap_or((0, 0));
    Ok(deny & !od != 0 || oa & !allow != 0)
}

/// May `me` restrict this override target? Moderation needs a higher rank (in a channel,
/// the channel rank); a role must sit below my rank. @everyone and myself are always fine.
fn below_me(c: &Connection, channel: Option<i64>, me: i64, kind: &str, target: i64) -> Result<bool, ApiError> {
    if kind == "role" {
        let Some(role) = perms::role(c, target)? else { return Ok(false) };
        return Ok(role.id == perms::EVERYONE || role.position < perms::rank(c, me)?);
    }
    if target == me {
        return Ok(true);
    }
    Ok(match channel {
        Some(ch) => perms::channel_rank(c, ch, me)? > perms::channel_rank(c, ch, target)?,
        None => perms::rank(c, me)? > perms::rank(c, target)?,
    })
}

/// Nobody hands out permissions they do not have themselves.
fn check_grant(c: &Connection, me: i64, bits: u64) -> Result<(), ApiError> {
    let mine = perms::base(c, me)?;
    if bits & !mine != 0 {
        return Err(ApiError::new(code::FORBIDDEN, tx!("error.perms_you_lack")));
    }
    Ok(())
}

pub(super) fn roles_changed(app: &App, c: &Connection) -> Result<(), ApiError> {
    app.hub.send_all(&event("roles.changed", json!({ "roles": perms::roles(c)? })));
    Ok(())
}

fn categories_changed(app: &App, c: &Connection) -> Result<(), ApiError> {
    app.hub.send_all(&event("categories.changed", json!({ "categories": db::categories(c)? })));
    Ok(())
}

/// After roles, overrides or categories change: private channels follow who can see them
/// (people who can now see one join it, people who cannot leave it), then everyone online
/// gets their new permissions.
pub(super) fn refresh_access(app: &App, c: &Connection, leaves: &mut Vec<(String, i64)>) -> Result<(), ApiError> {
    let users: Vec<i64> = c.prepare("SELECT id FROM users")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let channels: Vec<db::ChannelRow> = db::all_channels(c)?.into_iter().map(|(ch, _)| ch).collect();
    for ch in &channels {
        let private = perms::is_private(c, ch)?;
        for &u in &users {
            let member = db::membership(c, ch.id, u)?.is_some();
            let p = perms::channel(c, ch, u)?;
            if member && p & perms::VIEW == 0 {
                db::remove_member(c, ch.id, u)?;
                leaves.push((ch.name.clone(), u));
                let name = db::user_by_id(c, u)?.map(|x| x.username).unwrap_or_default();
                app.hub.send_user(u, &event("channel.left", json!({"name": ch.name, "reason": "access"})), None);
                app.hub.send_users(&db::member_ids(c, ch.id)?, &event("member.left", json!({"channel": ch.name, "user": name, "reason": "access"})), None);
            } else if !member && private && p & perms::VIEW != 0 && !db::is_banned(c, ch.id, u)? {
                join_and_tell(app, c, ch, u)?;
            } else if !member && !private && p & perms::VIEW != 0 && app.hub.is_online(u) {
                // A channel opened up to everyone (4.2): in the list of people online at
                // once, the others get it when they next log in.
                super::public_ch::join_online(app, c, ch, u)?;
            }
        }
    }
    for u in app.hub.online_users() {
        let mut list = Vec::new();
        for ch in db::channels_of_user(c, u)? {
            list.push(json!({"name": ch.name, "perms": perms::channel(c, &ch, u)?, "private": ch.private}));
        }
        app.hub.send_user(u, &event("perms.changed", json!({"perms": perms::base(c, u)?, "channels": list})), None);
    }
    Ok(())
}

/// Adds `u` to `ch` as a member and tells them and the others.
pub(crate) fn join_and_tell(app: &App, c: &Connection, ch: &db::ChannelRow, u: i64) -> Result<(), ApiError> {
    let pu = app.public_url();
    db::add_member(c, ch.id, u, "member", now_ms())?;
    let Some(urow) = db::user_by_id(c, u)? else { return Ok(()) };
    let me = AuthUser { id: u, username: urow.username.clone() };
    let state = channel_state(c, ch, &me)?;
    let mut users_json = Vec::new();
    let mut presence = Vec::new();
    for (uid, ..) in db::members(c, ch.id)? {
        if let Some(x) = db::user_by_id(c, uid)? {
            users_json.push(x.to_proto(&pu));
        }
        if uid != u && app.hub.is_online(uid) {
            presence.push(presence_of(app, c, uid)?);
        }
    }
    app.hub.send_user(u, &event("channel.joined", json!({"state": state, "presence": presence, "users": users_json})), None);
    let others: Vec<i64> = db::member_ids(c, ch.id)?.into_iter().filter(|x| *x != u).collect();
    let frame = event("member.joined", json!({"channel": ch.name, "member": member_proto(&urow.username, "member", None, false), "user": urow.to_proto(&pu)}));
    app.hub.send_users(&others, &frame, None);
    Ok(())
}

pub(super) fn handle(app: &App, conn: &Conn, m: &str, p: &Value) -> R {
    let me = conn.me()?.clone();
    let mut leaves = Vec::new();
    let c = app.db.lock().unwrap();
    let result = inner(app, &c, &me, m, p, &mut leaves);
    drop(c);
    // Voice rooms take the database lock themselves.
    for (room, user) in leaves {
        crate::voice::leave_room(app, &room, user);
    }
    if result.is_ok() && !matches!(m, "role.list" | "channel.perms" | "category.perms") {
        crate::voice::recheck_perms(app);
    }
    result
}

fn inner(app: &App, c: &Connection, me: &AuthUser, m: &str, p: &Value, leaves: &mut Vec<(String, i64)>) -> R {
    match m {
        "role.list" => Ok(json!({"roles": perms::roles(c)?, "perm_list": perms::list_json()})),
        "role.create" => {
            need_server(c, me.id, perms::MANAGE_ROLES, &tx!("error.cannot_manage_roles"))?;
            let name = check_role_name(s(p, "name")?)?;
            let color = os(p, "color");
            check_color(color)?;
            let bits = p.get("perms").and_then(Value::as_u64).unwrap_or(0) & perms::ALL;
            check_grant(c, me.id, bits)?;
            if perms::roles(c)?.len() >= 100 {
                return Err(ApiError::new(code::TOO_LARGE, tx!("error.roles_max")));
            }
            let id = perms::create_role(c, &name, color, bits, now_ms())?;
            for (key, col) in [("hoist", "hoist"), ("mentionable", "mentionable")] {
                if let Some(v) = p.get(key).and_then(Value::as_bool) {
                    c.execute(&format!("UPDATE roles SET {col} = ?2 WHERE id = ?1"), rusqlite::params![id, v as i64])?;
                }
            }
            crate::audit::log(c, me.id, "role.create", Some(&name), json!({"id": id, "perms": bits}))?;
            roles_changed(app, c)?;
            Ok(json!({"role": perms::role(c, id)?}))
        }
        "role.update" => {
            let role = role_arg(c, p)?;
            can_edit_role(c, me.id, &role)?;
            let mut changes = serde_json::Map::new();
            if let Some(name) = os(p, "name") {
                if role.id == perms::EVERYONE {
                    return Err(bad(tx!("error.everyone_rename")));
                }
                let name = check_role_name(name)?;
                c.execute("UPDATE roles SET name = ?2 WHERE id = ?1", rusqlite::params![role.id, name])?;
                changes.insert("name".into(), json!(name));
            }
            if p.get("color").is_some() {
                let color = os(p, "color").filter(|x| !x.is_empty());
                check_color(color)?;
                c.execute("UPDATE roles SET color = ?2 WHERE id = ?1", rusqlite::params![role.id, color])?;
                changes.insert("color".into(), json!(color));
            }
            if p.get("icon").is_some() {
                let icon = os(p, "icon").filter(|x| !x.is_empty()).map(|x| x.chars().take(8).collect::<String>());
                c.execute("UPDATE roles SET icon = ?2 WHERE id = ?1", rusqlite::params![role.id, icon])?;
                changes.insert("icon".into(), json!(icon));
            }
            if let Some(bits) = p.get("perms").and_then(Value::as_u64) {
                let bits = bits & perms::ALL;
                // Only the change has to be within my own permissions.
                check_grant(c, me.id, bits ^ role.perms)?;
                c.execute("UPDATE roles SET perms = ?2 WHERE id = ?1", rusqlite::params![role.id, bits as i64])?;
                changes.insert("perms".into(), json!(bits));
            }
            for key in ["hoist", "mentionable"] {
                if let Some(v) = p.get(key).and_then(Value::as_bool) {
                    if role.id == perms::EVERYONE {
                        continue;
                    }
                    c.execute(&format!("UPDATE roles SET {key} = ?2 WHERE id = ?1"), rusqlite::params![role.id, v as i64])?;
                    changes.insert(key.into(), json!(v));
                }
            }
            crate::audit::log(c, me.id, "role.update", Some(&role.name), Value::Object(changes))?;
            roles_changed(app, c)?;
            refresh_access(app, c, leaves)?;
            Ok(json!({"role": perms::role(c, role.id)?}))
        }
        "role.delete" => {
            let role = role_arg(c, p)?;
            if role.id == perms::EVERYONE {
                return Err(bad(tx!("error.everyone_delete")));
            }
            can_edit_role(c, me.id, &role)?;
            let holders = perms::role_members(c, role.id)?;
            perms::delete_role(c, role.id)?;
            crate::audit::log(c, me.id, "role.delete", Some(&role.name), json!({"id": role.id}))?;
            roles_changed(app, c)?;
            for u in holders {
                drop_user_cache(app, c, u);
            }
            refresh_access(app, c, leaves)?;
            Ok(json!({}))
        }
        "role.reorder" => {
            need_server(c, me.id, perms::MANAGE_ROLES, &tx!("error.cannot_manage_roles"))?;
            let ids: Vec<i64> = p.get("ids").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_i64).collect()).unwrap_or_default();
            let all = perms::roles(c)?;
            let others: Vec<i64> = all.iter().map(|r| r.id).filter(|id| *id != perms::EVERYONE).collect();
            let given: Vec<i64> = ids.iter().copied().filter(|id| *id != perms::EVERYONE).collect();
            let mut a = given.clone();
            let mut b = others.clone();
            a.sort();
            b.sort();
            if a != b {
                return Err(bad(tx!("error.role_order")));
            }
            let rank = perms::rank(c, me.id)?;
            let n = given.len() as i64;
            for (idx, id) in given.iter().enumerate() {
                let new_pos = n - idx as i64;
                let old = all.iter().find(|r| r.id == *id).map(|r| r.position).unwrap_or(0);
                if new_pos != old && (old >= rank || new_pos >= rank) {
                    return Err(ApiError::new(code::FORBIDDEN, tx!("error.roles_move_below_only")));
                }
            }
            perms::reorder_roles(c, &given)?;
            crate::audit::log(c, me.id, "role.reorder", None, json!({"ids": given}))?;
            roles_changed(app, c)?;
            Ok(json!({}))
        }
        "role.assign" => {
            let role = role_arg(c, p)?;
            let target = user_arg(c, p)?;
            let on = p.get("on").and_then(Value::as_bool).unwrap_or(true);
            if role.id == perms::EVERYONE {
                return Err(bad(tx!("error.everyone_has")));
            }
            if target.kind == "guest" {
                return Err(ApiError::new(code::FORBIDDEN, tx!("guest.err.no_roles")));
            }
            can_edit_role(c, me.id, &role)?;
            if target.id != me.id && perms::rank(c, target.id)? >= perms::rank(c, me.id)? && !perms::is_owner(c, me.id)? {
                return Err(ApiError::new(code::FORBIDDEN, tx!("error.roles_of_below_only")));
            }
            // Giving a role hands out its permissions: only ones I have myself.
            if on {
                check_grant(c, me.id, role.perms)?;
            }
            if perms::set_user_role(c, target.id, role.id, on)? {
                crate::audit::log(
                    c,
                    me.id,
                    if on { "role.give" } else { "role.take" },
                    Some(&target.username),
                    json!({"role": role.name, "role_id": role.id}),
                )?;
                drop_user_cache(app, c, target.id);
                refresh_access(app, c, leaves)?;
            }
            Ok(json!({}))
        }
        "channel.perms" => {
            let ch = channel_arg(c, p)?;
            need(c, &ch, me.id, perms::MANAGE_CHANNEL, &tx!("error.cannot_manage_channel"))?;
            let cat = match ch.category {
                Some(id) => perms::overrides(c, "category", id)?,
                None => vec![],
            };
            Ok(json!({"overrides": perms::overrides(c, "channel", ch.id)?, "category_overrides": cat}))
        }
        "channel.perms.set" | "category.perms.set" => {
            let kind = s(p, "kind")?;
            if !matches!(kind, "role" | "user") {
                return Err(bad(tx!("error.perm_kind")));
            }
            let target = i(p, "target")?;
            let exists = if kind == "role" { perms::role(c, target)?.is_some() } else { db::user_by_id(c, target)?.is_some() };
            if !exists {
                return Err(ApiError::new(code::NOT_FOUND, tx!("error.no_such_kind", kind = kind)));
            }
            let allow = p.get("allow").and_then(Value::as_u64).unwrap_or(0);
            let deny = p.get("deny").and_then(Value::as_u64).unwrap_or(0);
            let owner = perms::is_owner(c, me.id)?;
            let (scope, id, label) = if m == "channel.perms.set" {
                let ch = channel_arg(c, p)?;
                if !owner && takes_away(c, "channel", ch.id, kind, target, allow, deny)? && !below_me(c, Some(ch.id), me.id, kind, target)? {
                    return Err(ApiError::new(code::FORBIDDEN, tx!("error.only_below_you")));
                }
                let mine = ch_perms(c, &ch, me.id)?;
                if mine & perms::MANAGE_CHANNEL == 0 {
                    return Err(ApiError::new(code::FORBIDDEN, tx!("error.cannot_manage_channel")));
                }
                // An encrypted channel stays private (4.2): @everyone keeps being denied `VIEW`.
                // (`set_override` drops from `deny` what `allow` grants, so an allowed `VIEW`
                // would open it up too.)
                if ch.e2ee.is_some() && kind == "role" && target == perms::EVERYONE && (deny & perms::VIEW == 0 || allow & perms::VIEW != 0) {
                    return Err(bad(tx!("error.e2ee_channel_stays_private")));
                }
                if (allow | deny) & !mine & perms::CHANNEL_SCOPED != 0 {
                    return Err(ApiError::new(code::FORBIDDEN, tx!("error.perms_you_lack_here")));
                }
                ("channel", ch.id, ch.name)
            } else {
                need_server(c, me.id, perms::MANAGE_CHANNEL, &tx!("error.cannot_manage_categories"))?;
                check_grant(c, me.id, allow | deny)?;
                let id = i(p, "id")?;
                let cat = db::categories(c)?.into_iter().find(|x| x.id == id).ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_category")))?;
                if !owner && takes_away(c, "category", cat.id, kind, target, allow, deny)? && !below_me(c, None, me.id, kind, target)? {
                    return Err(ApiError::new(code::FORBIDDEN, tx!("error.only_below_you")));
                }
                ("category", cat.id, cat.name)
            };
            perms::set_override(c, scope, id, kind, target, allow, deny)?;
            crate::audit::log(c, me.id, "perms.set", Some(&label), json!({"kind": kind, "target": target, "allow": allow, "deny": deny}))?;
            refresh_access(app, c, leaves)?;
            Ok(json!({}))
        }
        "category.perms" => {
            need_server(c, me.id, perms::MANAGE_CHANNEL, &tx!("error.cannot_manage_categories"))?;
            Ok(json!({"overrides": perms::overrides(c, "category", i(p, "id")?)?}))
        }
        "category.create" => {
            need_server(c, me.id, perms::MANAGE_CHANNEL, &tx!("error.cannot_manage_categories"))?;
            let name = s(p, "name")?.trim();
            if name.is_empty() || name.chars().count() > 40 {
                return Err(bad(tx!("error.category_name_rules")));
            }
            if db::categories(c)?.len() >= 50 {
                return Err(ApiError::new(code::TOO_LARGE, tx!("error.categories_max")));
            }
            c.execute(
                "INSERT INTO categories (name, position, created) VALUES (?1, (SELECT COALESCE(MAX(position), -1) + 1 FROM categories), ?2)",
                rusqlite::params![name, now_ms()],
            )?;
            let id = c.last_insert_rowid();
            crate::audit::log(c, me.id, "category.create", Some(name), json!({"id": id}))?;
            categories_changed(app, c)?;
            Ok(json!({"id": id}))
        }
        "category.update" => {
            need_server(c, me.id, perms::MANAGE_CHANNEL, &tx!("error.cannot_manage_categories"))?;
            let id = i(p, "id")?;
            let name = s(p, "name")?.trim();
            if name.is_empty() || name.chars().count() > 40 {
                return Err(bad(tx!("error.category_name_rules")));
            }
            if c.execute("UPDATE categories SET name = ?2 WHERE id = ?1", rusqlite::params![id, name])? == 0 {
                return Err(ApiError::new(code::NOT_FOUND, tx!("error.no_such_category")));
            }
            crate::audit::log(c, me.id, "category.update", Some(name), json!({"id": id}))?;
            categories_changed(app, c)?;
            Ok(json!({}))
        }
        "category.delete" => {
            need_server(c, me.id, perms::MANAGE_CHANNEL, &tx!("error.cannot_manage_categories"))?;
            let id = i(p, "id")?;
            let name: Option<String> = c.query_row("SELECT name FROM categories WHERE id = ?1", [id], |r| r.get(0)).optional()?;
            let Some(name) = name else { return Err(ApiError::new(code::NOT_FOUND, tx!("error.no_such_category"))) };
            c.execute("UPDATE channels SET category = NULL WHERE category = ?1", [id])?;
            c.execute("DELETE FROM overrides WHERE scope = 'category' AND scope_id = ?1", [id])?;
            c.execute("DELETE FROM categories WHERE id = ?1", [id])?;
            crate::audit::log(c, me.id, "category.delete", Some(&name), json!({"id": id}))?;
            categories_changed(app, c)?;
            channels_moved(app, c)?;
            refresh_access(app, c, leaves)?;
            Ok(json!({}))
        }
        "channel.reorder" => {
            // [{name, category: id|null, position}] for some or all channels; categories: [ids in order].
            need_server(c, me.id, perms::MANAGE_CHANNEL, &tx!("error.cannot_arrange_channels"))?;
            if let Some(list) = p.get("categories").and_then(Value::as_array) {
                for (n, id) in list.iter().filter_map(Value::as_i64).enumerate() {
                    c.execute("UPDATE categories SET position = ?2 WHERE id = ?1", rusqlite::params![id, n as i64])?;
                }
                categories_changed(app, c)?;
            }
            let cats: Vec<i64> = db::categories(c)?.iter().map(|x| x.id).collect();
            for item in p.get("channels").and_then(Value::as_array).cloned().unwrap_or_default() {
                let ch = channel_arg(c, &item)?;
                let cat = item.get("category").and_then(Value::as_i64);
                if cat.is_some_and(|x| !cats.contains(&x)) {
                    return Err(bad(tx!("error.no_such_category")));
                }
                let pos = item.get("position").and_then(Value::as_i64).unwrap_or(ch.position);
                c.execute("UPDATE channels SET category = ?2, position = ?3 WHERE id = ?1", rusqlite::params![ch.id, cat, pos])?;
            }
            crate::audit::log(c, me.id, "channel.reorder", None, json!({}))?;
            channels_moved(app, c)?;
            refresh_access(app, c, leaves)?;
            Ok(json!({}))
        }
        "channel.update" => {
            let ch = channel_arg(c, p)?;
            need(c, &ch, me.id, perms::MANAGE_CHANNEL, &tx!("error.cannot_manage_channel"))?;
            let mut changes = serde_json::Map::new();
            // A new name (karar 0041): history, members and permissions stay with the channel.
            let mut ch = ch;
            if let Some(new) = os(p, "rename").map(str::trim).filter(|n| !n.is_empty()) {
                let new = if new.starts_with('#') { new.to_string() } else { format!("#{new}") };
                if new != ch.name {
                    if !crate::util::valid_channel(&new) {
                        return Err(bad(tx!("error.channel_name_short_rules")));
                    }
                    if !new.eq_ignore_ascii_case(&ch.name) && db::channel_by_name(c, &new)?.is_some() {
                        return Err(ApiError::new(code::CONFLICT, tx!("error.channel_exists")));
                    }
                    if crate::voice::room_occupied(app, &ch.name) {
                        return Err(ApiError::new(code::CONFLICT, tx!("error.voice_rename_busy")));
                    }
                    c.execute("UPDATE channels SET name = ?2, lname = ?3 WHERE id = ?1", rusqlite::params![ch.id, new, new.to_lowercase()])?;
                    c.execute("UPDATE scheduled SET target = ?2 WHERE lower(target) = lower(?1)", rusqlite::params![ch.name, new])?;
                    changes.insert("old".into(), json!(ch.name));
                    changes.insert("name".into(), json!(new));
                    app.hub.send_users(&db::member_ids(c, ch.id)?, &event("channel.renamed", json!({"old": ch.name, "name": new, "by": me.username})), None);
                    ch = db::channel_by_id(c, ch.id)?.expect("exists");
                }
            }
            if let Some(cat) = p.get("category") {
                let cat = cat.as_i64();
                need_server(c, me.id, perms::MANAGE_SERVER, &tx!("error.move_channels_admins"))?;
                if let Some(id) = cat {
                    if !db::categories(c)?.iter().any(|x| x.id == id) {
                        return Err(bad(tx!("error.no_such_category")));
                    }
                }
                c.execute("UPDATE channels SET category = ?2 WHERE id = ?1", rusqlite::params![ch.id, cat])?;
                changes.insert("category".into(), json!(cat));
            }
            if let Some(secs) = p.get("slowmode").and_then(Value::as_i64) {
                if !(0..=6 * 3600).contains(&secs) {
                    return Err(bad(tx!("error.slowmode_range")));
                }
                c.execute("UPDATE channels SET slowmode = ?2 WHERE id = ?1", rusqlite::params![ch.id, secs])?;
                changes.insert("slowmode".into(), json!(secs));
            }
            if let Some(topic) = os(p, "topic") {
                if topic.chars().count() > 390 {
                    return Err(ApiError::new(code::TOO_LARGE, tx!("error.topic_long")));
                }
                db::set_topic(c, ch.id, topic)?;
                changes.insert("topic".into(), json!(topic));
            }
            if let Some(ttl) = p.get("ptt_ttl").and_then(Value::as_i64) {
                // Telsiz (karar 0051 §B): how long clips stay; clips already there follow.
                if ch.kind != "ptt" {
                    return Err(bad(tx!("error.ptt_ttl_only")));
                }
                super::ptt::set_ttl(app, c, ch.id, ttl)?;
                changes.insert("ptt_ttl".into(), json!(ttl));
            }
            if let Some(tags) = p.get("tags").and_then(Value::as_array) {
                let tags: Vec<String> = tags.iter().filter_map(Value::as_str).map(|t| t.trim().chars().take(24).collect::<String>()).filter(|t| !t.is_empty()).take(20).collect();
                c.execute("UPDATE channels SET tags = ?2 WHERE id = ?1", rusqlite::params![ch.id, serde_json::to_string(&tags).unwrap_or_default()])?;
                changes.insert("tags".into(), json!(tags));
            }
            if p.get("private").and_then(Value::as_bool) == Some(false) && ch.e2ee.is_some() {
                return Err(bad(tx!("error.e2ee_channel_stays_private")));
            }
            if p.get("private").and_then(Value::as_bool).is_some() {
                let private = p.get("private").and_then(Value::as_bool).unwrap_or(false);
                let ev = perms::overrides(c, "channel", ch.id)?.into_iter().find(|o| o.kind == "role" && o.target == perms::EVERYONE);
                let (allow, deny) = ev.map(|o| (o.allow, o.deny)).unwrap_or((0, 0));
                let (allow, deny) = if private { (allow & !perms::VIEW, deny | perms::VIEW) } else { (allow, deny & !perms::VIEW) };
                perms::set_override(c, "channel", ch.id, "role", perms::EVERYONE, allow, deny)?;
                // Whoever makes it private keeps seeing it.
                if private && perms::channel(c, &ch, me.id)? & perms::VIEW == 0 {
                    db::set_member_role(c, ch.id, me.id, "manager")?;
                }
                changes.insert("private".into(), json!(private));
            }
            let write_changed = if let Some(mode) = os(p, "write") {
                let roles = write_roles(c, mode, p)?;
                perms::set_write_rule(c, ch.id, mode, &roles)?;
                changes.insert("write".into(), json!({"mode": mode, "roles": roles}));
                true
            } else {
                false
            };
            let renamed = changes.contains_key("name");
            crate::audit::log(c, me.id, "channel.update", Some(&ch.name), Value::Object(changes))?;
            let ch = db::channel_by_id(c, ch.id)?.expect("exists");
            let n = db::member_count(c, ch.id)?;
            app.hub.send_users(&db::member_ids(c, ch.id)?, &event("channel.updated", json!({"channel": ch.to_proto(n), "by": me.username})), None);
            // A new category brings that category's overrides: who may see it changes too.
            if p.get("private").is_some() || write_changed || p.get("category").is_some() {
                refresh_access(app, c, leaves)?;
            }
            if write_changed {
                let (mode, roles) = perms::write_rule(c, ch.id)?;
                app.hub.send_users(&db::member_ids(c, ch.id)?, &event("channel.write", json!({"name": ch.name, "write": {"mode": mode, "roles": roles}})), None);
            }
            if p.get("category").is_some() || renamed {
                channels_moved(app, c)?;
            }
            Ok(json!({"channel": ch.name}))
        }
        "channel.delete" => {
            let ch = channel_arg(c, p)?;
            need_server(c, me.id, perms::MANAGE_SERVER, &tx!("error.delete_channels_admins"))?;
            let members = db::member_ids(c, ch.id)?;
            let files = db::purge_channel(c, ch.id, &ch.name)?;
            for f in files {
                let _ = std::fs::remove_file(app.files_dir().join(f));
            }
            // The only trace: who deleted which channel, when (karar 0041).
            crate::audit::log(c, me.id, "channel.delete", Some(&ch.name), json!({}))?;
            for u in &members {
                leaves.push((ch.name.clone(), *u));
            }
            app.hub.send_users(&members, &event("channel.left", json!({"name": ch.name, "reason": "deleted"})), None);
            Ok(json!({}))
        }
        _ => Err(bad(tx!("error.unknown_method", method = m))),
    }
}

/// Everyone online gets the new place of each channel they can see (private ones stay hidden).
fn channels_moved(app: &App, c: &Connection) -> Result<(), ApiError> {
    let all: Vec<db::ChannelRow> = db::all_channels(c)?.into_iter().map(|(ch, _)| ch).collect();
    for u in app.hub.online_users() {
        let mut list = Vec::new();
        for ch in &all {
            if perms::channel(c, ch, u)? & perms::VIEW != 0 {
                list.push(json!({"name": ch.name, "category": ch.category, "position": ch.position, "private": ch.private}));
            }
        }
        app.hub.send_user(u, &event("channels.moved", json!({ "channels": list })), None);
    }
    Ok(())
}

/// Everyone who knows this person sees their new roles.
/// Gives a role from the server itself (a tournament's prize): permissions and private
/// channels follow, like `role.assign`. Returns whether it was new.
pub(crate) fn grant_from_server(app: &App, user: i64, role: i64) -> Result<bool, ApiError> {
    let mut leaves = Vec::new();
    let c = app.db.lock().unwrap();
    let new = perms::set_user_role(&c, user, role, true)?;
    if new {
        drop_user_cache(app, &c, user);
        refresh_access(app, &c, &mut leaves)?;
    }
    drop(c);
    for (room, u) in leaves {
        crate::voice::leave_room(app, &room, u);
    }
    crate::voice::recheck_perms(app);
    Ok(new)
}

pub(super) fn drop_user_cache(app: &App, c: &Connection, user: i64) {
    let Ok(Some(u)) = db::user_by_id(c, user) else { return };
    let frame = event("profile.updated", json!({ "user": u.to_proto(&app.public_url()) }));
    if let Ok(peers) = db::peers(c, user) {
        app.hub.send_users(&peers, &frame, None);
    }
    app.hub.send_user(user, &frame, None);
}
