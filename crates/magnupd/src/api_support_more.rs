//! The support centre's daily tools (5.0, karar 0062 sixth round, PROTOCOL §41): search, who
//! sees which channel, typing and read marks, several conversations at once, macros, custom
//! fields, joining two records of one customer, a customer's data as a file, how long
//! conversations are kept, notification choices and the server owner's quotas.
//!
//! The isolation rules of `api_support.rs` hold here too.

use super::*;
use std::sync::atomic::{AtomicI64, Ordering};

pub const MAX_MACROS: i64 = 100;
pub const MAX_FIELDS: usize = 30;
pub const MAX_BULK: usize = 100;
/// The shortest and longest time resolved conversations may be kept (days; 0: for good).
pub const KEEP_DAYS: std::ops::RangeInclusive<i64> = 30..=3650;

fn field(key: &str) -> ApiError {
    bad(tx!("error.support_bad_field", key = key))
}

pub(super) fn handle(app: &App, me: &AuthUser, m: &str, p: &Value) -> R {
    match m {
        "support.inbox.access" => access_set(app, me, p),
        "support.conv.typing" => typing(app, me, p),
        "support.conv.bulk" => bulk(app, me, p),
        "support.conv.fields" => conv_fields(app, me, p),
        "support.macro.list" => macro_list(app, me, p),
        "support.macro.save" => macro_save(app, me, p),
        "support.macro.delete" => macro_delete(app, me, p),
        "support.macro.run" => macro_run(app, me, p),
        "support.contact.merge" => merge(app, me, p),
        "support.contact.export" => export(app, me, p),
        "support.member.notify" => notify(app, me, p),
        "support.member.views" => views(app, me, p),
        "support.labels" => labels(app, me, p),
        "support.identity.new" => identity_new(app, me, p),
        _ => Err(bad(tx!("error.unknown_method", method = m))),
    }
}

// ------------------------------------------------------------------ quotas

/// What the server's owner allows a workspace (0: no limit): its own number, or the
/// configuration's.
pub(crate) fn quota(app: &App, c: &Connection, ws: i64, key: &str) -> i64 {
    let own: Option<i64> = c
        .query_row_cached("SELECT json_extract(quota, '$.' || ?2) FROM sp_workspaces WHERE id = ?1", params![ws, key], |r| r.get(0))
        .optional()
        .ok()
        .flatten()
        .flatten();
    let q = &app.cfg.support.quota;
    own.unwrap_or(match key {
        "agents" => q.agents,
        "inboxes" => q.inboxes,
        "files_mb" => q.files_mb,
        "conversations" => q.conversations,
        "ai_calls" => q.ai_calls,
        _ => 0,
    })
}

pub(super) fn over(what: &str, max: i64) -> ApiError {
    ApiError::new(code::TOO_LARGE, match what {
        "agents" => tx!("error.support_quota_agents", max = max),
        "inboxes" => tx!("error.support_quota_inboxes", max = max),
        _ => tx!("error.support_quota_ai", max = max),
    })
}

/// One more person who works in it (not a viewer) fits. `but`: not counted (already asked in).
pub(super) fn room_for_agent(app: &App, c: &Connection, ws: i64, but: i64) -> Result<(), ApiError> {
    let max = quota(app, c, ws, "agents");
    if max <= 0 {
        return Ok(());
    }
    let n: i64 = c.query_row_cached(
        "SELECT (SELECT COUNT(*) FROM sp_members WHERE workspace_id = ?1 AND role <> 'viewer' AND user_id <> ?2)
              + (SELECT COUNT(*) FROM sp_invites WHERE workspace_id = ?1 AND role <> 'viewer' AND user_id <> ?2)",
        [ws, but],
        |r| r.get(0),
    )?;
    if n >= max {
        return Err(over("agents", max));
    }
    Ok(())
}

/// The first moment of this month (UTC), for monthly numbers.
pub fn month_start(now: i64) -> i64 {
    use jiff::{tz::TimeZone, Timestamp};
    Timestamp::from_millisecond(now)
        .ok()
        .and_then(|t| t.to_zoned(TimeZone::UTC).first_of_month().ok())
        .and_then(|z| z.start_of_day().ok())
        .map(|z| z.timestamp().as_millisecond())
        .unwrap_or(0)
}

/// Every workspace with what it uses and may use, for the server owner's panel. No customer
/// data: names of businesses and numbers.
pub fn overview(app: &App) -> Result<Value, ApiError> {
    let c = app.db.lock().unwrap();
    let since = month_start(now_ms());
    let rows: Vec<(i64, String, i64, bool, String)> = c
        .prepare_cached("SELECT id, name, created, suspended, quota FROM sp_workspaces ORDER BY name COLLATE NOCASE")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut out = Vec::new();
    for (id, name, created, suspended, own) in rows {
        let n = |sql: &str| c.query_row_cached(sql, params![id, since], |r| r.get::<_, i64>(0));
        let owners: Vec<String> = c
            .prepare_cached("SELECT u.username FROM sp_members m JOIN users u ON u.id = m.user_id WHERE m.workspace_id = ?1 AND m.role = 'owner' ORDER BY m.added")?
            .query_map([id], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let used = json!({
            "agents": n("SELECT COUNT(*) FROM sp_members WHERE workspace_id = ?1 AND role <> 'viewer' AND ?2 = ?2")?,
            "inboxes": n("SELECT COUNT(*) FROM sp_inboxes WHERE workspace_id = ?1 AND ?2 = ?2")?,
            "files_mb": (n("SELECT COALESCE(SUM(size), 0) FROM sp_files WHERE workspace_id = ?1 AND ?2 = ?2")? + 1_048_575) / 1_048_576,
            "conversations": n("SELECT COUNT(*) FROM sp_conversations WHERE workspace_id = ?1 AND created >= ?2")?,
            "ai_calls": ai::calls_this_month(&c, id)?,
        });
        let mut max = serde_json::Map::new();
        for k in QUOTAS {
            max.insert((*k).into(), json!(quota(app, &c, id, k)));
        }
        out.push(json!({"id": id, "name": name, "created": created, "suspended": suspended, "owners": owners, "used": used, "max": max,
                        "own": serde_json::from_str::<Value>(&own).unwrap_or_else(|_| json!({}))}));
    }
    Ok(Value::Array(out))
}

pub const QUOTAS: &[&str] = &["agents", "inboxes", "files_mb", "conversations", "ai_calls"];

/// The owner's change to a workspace: `quota {key: number | null}` (null: the configuration's)
/// and `suspended`. False: there is none with this id.
pub fn set_limits(app: &App, id: i64, p: &Value) -> Result<bool, ApiError> {
    let c = app.db.lock().unwrap();
    let cur: Option<String> = c.query_row_cached("SELECT quota FROM sp_workspaces WHERE id = ?1", [id], |r| r.get(0)).optional()?;
    let Some(cur) = cur else { return Ok(false) };
    let mut q = serde_json::from_str::<Value>(&cur).ok().and_then(|v| v.as_object().cloned()).unwrap_or_default();
    for (k, v) in p.get("quota").and_then(Value::as_object).into_iter().flatten() {
        if !QUOTAS.contains(&k.as_str()) {
            return Err(field("quota"));
        }
        if v.is_null() {
            q.remove(k);
        } else {
            q.insert(k.clone(), json!(v.as_i64().filter(|n| (0..=1_000_000_000).contains(n)).ok_or_else(|| field(k))?));
        }
    }
    let tx = c.unchecked_transaction()?;
    tx.execute("UPDATE sp_workspaces SET quota = ?1 WHERE id = ?2", params![Value::Object(q).to_string(), id])?;
    if let Some(s) = p.get("suspended") {
        tx.execute("UPDATE sp_workspaces SET suspended = ?1 WHERE id = ?2", params![s.as_bool().ok_or_else(|| field("suspended"))?, id])?;
    }
    tx.commit()?;
    for u in members_of(&c, id)? {
        if let Some(r) = role_of(&c, id, u)? {
            app.hub.send_user(u, &event("support.ws.updated", json!({"workspace": ws_proto(app, &c, id, r)?})), None);
        }
    }
    Ok(true)
}

/// For uploads: a member who may write, in a workspace that is not stopped.
pub(crate) fn may_write(app: &App, ws: i64, user: i64) -> bool {
    let c = app.db.lock().unwrap();
    access(&c, user, &json!({"ws": ws}), Role::Agent).is_ok()
}

// ------------------------------------------------------------------ search

/// Adds "matches `q`" to a conversation list's query.
pub(super) fn search(sql: &mut String, args: &mut Vec<Box<dyn ToSql>>, ws: i64, q: &str) {
    sql.push_str(" AND (v.subject LIKE ? ESCAPE '\\' OR k.name LIKE ? ESCAPE '\\' OR k.email LIKE ? ESCAPE '\\' OR k.phone LIKE ? ESCAPE '\\'");
    for _ in 0..4 {
        args.push(Box::new(like(q)));
    }
    if let Some(n) = q.strip_prefix('#').and_then(|n| n.parse::<i64>().ok()) {
        sql.push_str(" OR v.id = ?");
        args.push(Box::new(n));
    }
    if let Some(m) = words(ws, q) {
        sql.push_str(" OR v.id IN (SELECT x.conversation_id FROM sp_messages_fts f JOIN sp_messages x ON x.id = f.rowid WHERE sp_messages_fts MATCH ? AND x.workspace_id = ?)");
        args.push(Box::new(m));
        args.push(Box::new(ws));
    }
    sql.push(')');
}

/// The full-text query: the workspace's own word, and every word of `q` by its beginning.
fn words(ws: i64, q: &str) -> Option<String> {
    db::search_query(q).map(|w| format!("ws : \"w{ws}w\" AND body : ({})", w.replace("\"* \"", "\"* AND \"")))
}

/// The newest line of a conversation that matches: `{message, kind, text}` (a part of it around
/// the first word), or null when the customer or subject matched.
pub(super) fn hit(c: &Connection, ws: i64, conv: i64, q: &str) -> Result<Value, ApiError> {
    let Some(m) = words(ws, q) else { return Ok(Value::Null) };
    let row: Option<(i64, String, String)> = c
        .query_row_cached(
            "SELECT x.id, x.kind, x.body FROM sp_messages_fts f JOIN sp_messages x ON x.id = f.rowid
             WHERE sp_messages_fts MATCH ?1 AND x.conversation_id = ?2 AND x.workspace_id = ?3 ORDER BY x.id DESC LIMIT 1",
            params![m, conv, ws],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    Ok(row.map(|(id, kind, body)| json!({"message": id, "kind": kind, "text": around(&body, q)})).unwrap_or(Value::Null))
}

/// About 120 characters of `body` around the first word of `q`, on one line.
fn around(body: &str, q: &str) -> String {
    let one: Vec<char> = body.split_whitespace().collect::<Vec<_>>().join(" ").chars().collect();
    let first: Vec<char> = db::search_norm(q).split(|c: char| !c.is_alphanumeric()).find(|w| !w.is_empty()).unwrap_or("").chars().collect();
    // Folded character by character, so places stay the same.
    let low: Vec<char> = one.iter().map(|c| db::search_norm(&c.to_string()).chars().next().unwrap_or(' ')).collect();
    let at = if first.is_empty() { 0 } else { low.windows(first.len()).position(|w| w == first.as_slice()).unwrap_or(0) };
    let from = at.saturating_sub(40);
    let to = (from + 120).min(one.len());
    format!("{}{}{}", if from > 0 { "…" } else { "" }, one[from..to].iter().collect::<String>().trim(), if to < one.len() { "…" } else { "" })
}

/// `support.labels {ws}`: the labels in use, the most used first (filters, suggestions).
fn labels(app: &App, me: &AuthUser, p: &Value) -> R {
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Viewer)?;
    let h = id_list(&hidden(&c, ws.id, me.id)?);
    let rows: Vec<Value> = c
        .prepare(&format!(
            "SELECT l.label, COUNT(*) AS n FROM sp_conv_labels l JOIN sp_conversations v ON v.id = l.conversation_id
             WHERE v.workspace_id = ?1 AND v.inbox_id NOT IN {h} GROUP BY l.label ORDER BY n DESC, l.label LIMIT 200"
        ))?
        .query_map([ws.id], |r| Ok(json!({"label": r.get::<_, String>(0)?, "count": r.get::<_, i64>(1)?})))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(json!({"labels": rows}))
}

// ------------------------------------------------------------------ who sees a channel

pub(super) fn inbox_access(c: &Connection, inbox: i64) -> Result<Value, ApiError> {
    let users: Vec<String> = c
        .prepare_cached("SELECT u.username FROM sp_inbox_access a JOIN users u ON u.id = a.user_id WHERE a.inbox_id = ?1 ORDER BY u.uname")?
        .query_map([inbox], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let teams: Vec<i64> = c
        .prepare_cached("SELECT team_id FROM sp_inbox_access WHERE inbox_id = ?1 AND team_id IS NOT NULL ORDER BY team_id")?
        .query_map([inbox], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(json!({"users": users, "teams": teams}))
}

/// `support.inbox.access {ws, inbox, restricted, users?: [username], teams?: [id]}` (admins):
/// a restricted channel is seen by these people and teams, and by admins. Conversations held
/// by someone who no longer sees it are nobody's again.
fn access_set(app: &App, me: &AuthUser, p: &Value) -> R {
    let inbox = id_of(p, "inbox")?;
    let on = p.get("restricted").and_then(Value::as_bool).ok_or_else(|| field("restricted"))?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    inbox_check(&c, ws.id, inbox)?;
    let list = |k: &str| -> Result<Vec<Value>, ApiError> {
        match p.get(k) {
            None => Ok(vec![]),
            Some(v) => v.as_array().filter(|a| a.len() as i64 <= MAX_MEMBERS).cloned().ok_or_else(|| field(k)),
        }
    };
    let mut users = Vec::new();
    for u in list("users")? {
        let n = u.as_str().ok_or_else(|| field("users"))?;
        let row = person(&c, n)?;
        if role_of(&c, ws.id, row.id)?.is_none() {
            return Err(ApiError::new(code::NOT_FOUND, tx!("error.support_not_member", user = n)));
        }
        users.push(row.id);
    }
    let mut teams = Vec::new();
    for t in list("teams")? {
        let t = t.as_i64().ok_or_else(|| field("teams"))?;
        team_check(&c, ws.id, t)?;
        teams.push(t);
    }
    let tx = c.unchecked_transaction()?;
    tx.execute("UPDATE sp_inboxes SET restricted = ?1 WHERE id = ?2 AND workspace_id = ?3", params![on, inbox, ws.id])?;
    tx.execute("DELETE FROM sp_inbox_access WHERE inbox_id = ?1", [inbox])?;
    if on {
        for u in &users {
            tx.execute("INSERT INTO sp_inbox_access (inbox_id, user_id) VALUES (?1, ?2)", params![inbox, u])?;
        }
        for t in &teams {
            tx.execute("INSERT INTO sp_inbox_access (inbox_id, team_id) VALUES (?1, ?2)", params![inbox, t])?;
        }
    }
    let see = seers(&tx, ws.id, inbox)?;
    tx.execute(
        &format!("UPDATE sp_conversations SET assignee_id = NULL WHERE workspace_id = ?1 AND inbox_id = ?2 AND assignee_id IS NOT NULL AND assignee_id NOT IN {}", id_list(&see)),
        params![ws.id, inbox],
    )?;
    audit(&tx, ws.id, me.id, "inbox.access", json!({"inbox": inbox, "restricted": on, "users": users.len(), "teams": teams.len()}))?;
    tx.commit()?;
    inboxes_event(app, &c, ws.id)?;
    Ok(json!({}))
}

// ------------------------------------------------------------------ typing and read marks

/// `support.conv.typing {ws, conversation, note?}`: the others who see the conversation are
/// told, and with a reply (not a note) the visitor of a website too.
fn typing(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = id_of(p, "conversation")?;
    let note = p.get("note") == Some(&Value::Bool(true));
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Agent)?;
    let v = conv_of(&c, &ws, id)?;
    if !util::ip_allow("support_typing", &format!("{}:{id}", me.id), 1, 1_500) {
        return Ok(json!({}));
    }
    let inbox = v["inbox"].as_i64().unwrap_or(0);
    let to: Vec<i64> = seers(&c, ws.id, inbox)?.into_iter().filter(|u| *u != me.id).collect();
    app.hub.send_users(&to, &event("support.typing", json!({"ws": ws.id, "conversation": id, "user": me.username, "note": note})), None);
    if !note {
        if let Some(k) = v["contact"]["id"].as_i64() {
            app.widget.send(k, &json!({"t": "typing"}).to_string());
        }
    }
    Ok(json!({}))
}

fn latest(c: &Connection, inbox: i64, contact: i64) -> Option<(i64, i64)> {
    c.query_row_cached("SELECT workspace_id, id FROM sp_conversations WHERE contact_id = ?1 AND inbox_id = ?2 ORDER BY id DESC LIMIT 1", [contact, inbox], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
        .ok()
        .flatten()
}

/// The visitor of a website is writing.
pub(crate) fn visitor_typing(app: &App, inbox: i64, contact: i64) {
    let c = app.db.lock().unwrap();
    let Some((ws, conv)) = latest(&c, inbox, contact) else { return };
    let to = seers(&c, ws, inbox).unwrap_or_default();
    app.hub.send_users(&to, &event("support.typing", json!({"ws": ws, "conversation": conv, "user": null, "note": false})), None);
}

/// The visitor has seen the replies up to `message`.
pub(crate) fn visitor_read(app: &App, inbox: i64, contact: i64, message: i64) {
    let c = app.db.lock().unwrap();
    let Some((ws, conv)) = latest(&c, inbox, contact) else { return };
    let last: i64 = c.query_row_cached("SELECT COALESCE(MAX(id), 0) FROM sp_messages WHERE conversation_id = ?1 AND kind = 'out' AND id <= ?2", [conv, message], |r| r.get(0)).unwrap_or(0);
    let moved = c.execute("UPDATE sp_conversations SET seen_by_customer = ?1 WHERE id = ?2 AND seen_by_customer < ?1", [last, conv]).unwrap_or(0);
    if last == 0 || moved == 0 {
        return;
    }
    let _ = c.execute("UPDATE sp_messages SET delivery = 'read' WHERE conversation_id = ?1 AND kind = 'out' AND id <= ?2 AND delivery IN ('sent', 'delivered')", [conv, last]);
    let to = seers(&c, ws, inbox).unwrap_or_default();
    app.hub.send_users(&to, &event("support.conv.seen", json!({"ws": ws, "conversation": conv, "message": last})), None);
}

/// Up to which of the visitor's own messages an agent has read.
pub(crate) fn read_by_agents(c: &Connection, inbox: i64, contact: i64) -> i64 {
    let Some((_, conv)) = latest(c, inbox, contact) else { return 0 };
    c.query_row_cached("SELECT COALESCE(MAX(last_read), 0) FROM sp_reads WHERE conversation_id = ?1", [conv], |r| r.get(0)).unwrap_or(0)
}

/// Another agent answered while this one was writing (`seen`: the last line they had).
pub(super) fn answered_meanwhile(c: &Connection, conv: i64, me: i64, seen: i64) -> Result<(), ApiError> {
    let who: Option<String> = c
        .query_row_cached(
            "SELECT CASE WHEN u.display_name <> '' THEN u.display_name ELSE u.username END FROM sp_messages m JOIN users u ON u.id = m.author_id
             WHERE m.conversation_id = ?1 AND m.id > ?2 AND m.kind = 'out' AND m.author_id <> ?3 ORDER BY m.id DESC LIMIT 1",
            [conv, seen, me],
            |r| r.get(0),
        )
        .optional()?;
    match who {
        Some(n) => Err(ApiError::new(code::CONFLICT, tx!("error.support_answered_meanwhile", user = n))),
        None => Ok(()),
    }
}

// ------------------------------------------------------------------ mentions and notices

/// `@username` of the members who see the channel, in a note: kept, and they are told.
#[allow(clippy::too_many_arguments)]
pub(super) fn mentions(app: &App, c: &Connection, ws: i64, conv: i64, inbox: i64, me: &AuthUser, message: i64, text: &str) -> Result<(), ApiError> {
    let mut told = Vec::new();
    for w in text.split(|ch: char| ch.is_whitespace() || matches!(ch, ',' | ';' | ':' | '(' | ')' | '!' | '?')) {
        let Some(n) = w.strip_prefix('@').map(|n| n.trim_end_matches(['.', '\'', '"', '’'])).filter(|n| !n.is_empty()) else { continue };
        // "@ece'ye": a Turkish ending after the name.
        let n = n.split(['\'', '’']).next().unwrap_or(n);
        let Some(u) = db::user_by_name(c, n)? else { continue };
        if u.id == me.id || told.contains(&u.id) || !sees(c, ws, inbox, u.id)? {
            continue;
        }
        c.execute("INSERT OR IGNORE INTO sp_mentions (message_id, user_id, workspace_id, conversation_id) VALUES (?1, ?2, ?3, ?4)", params![message, u.id, ws, conv])?;
        told.push(u.id);
        if told.len() >= 20 {
            break;
        }
    }
    told.retain(|u| wants(c, ws, *u, "mention").unwrap_or(true));
    if told.is_empty() {
        return Ok(());
    }
    let from: String = c.query_row_cached(
        "SELECT CASE WHEN k.name <> '' THEN k.name WHEN k.email <> '' THEN k.email ELSE k.phone END FROM sp_conversations v JOIN sp_contacts k ON k.id = v.contact_id WHERE v.id = ?1",
        [conv],
        |r| r.get(0),
    )?;
    app.hub.send_users(
        &told,
        &event("support.mentioned", json!({"ws": ws, "conversation": conv, "message": message, "by": me.username, "customer": from, "text": text.chars().take(200).collect::<String>()})),
        None,
    );
    crate::api::push::on_support(app, c, message, &told);
    Ok(())
}

const NOTICES: &[&str] = &["new", "reply", "mention", "sla"];

/// Does this member want to be told of `what`? (new: a conversation nobody has; reply: one of
/// theirs.) Yes unless they said no.
pub(super) fn wants(c: &Connection, ws: i64, user: i64, what: &str) -> rusqlite::Result<bool> {
    Ok(c.query_row_cached("SELECT COALESCE(json_extract(notify, '$.' || ?3), 1) FROM sp_members WHERE workspace_id = ?1 AND user_id = ?2", params![ws, user, what], |r| r.get(0)).optional()?.unwrap_or(false))
}

/// `support.member.notify {ws, new?, reply?, mention?, sla?}` → `{notify: {…}}`: the caller's own
/// choices in this workspace; without any, what they are.
fn notify(app: &App, me: &AuthUser, p: &Value) -> R {
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Viewer)?;
    let cur: String = c.query_row_cached("SELECT notify FROM sp_members WHERE workspace_id = ?1 AND user_id = ?2", [ws.id, me.id], |r| r.get(0))?;
    let mut cur = serde_json::from_str::<Value>(&cur).ok().and_then(|v| v.as_object().cloned()).unwrap_or_default();
    let mut changed = false;
    for k in NOTICES {
        if let Some(v) = p.get(*k) {
            cur.insert((*k).into(), json!(v.as_bool().ok_or_else(|| field(k))?));
            changed = true;
        }
    }
    if changed {
        c.execute("UPDATE sp_members SET notify = ?1 WHERE workspace_id = ?2 AND user_id = ?3", params![Value::Object(cur.clone()).to_string(), ws.id, me.id])?;
    }
    let out: serde_json::Map<String, Value> = NOTICES.iter().map(|k| ((*k).to_string(), json!(cur.get(*k) != Some(&Value::Bool(false))))).collect();
    drop(c);
    if changed {
        app.hub.send_user(me.id, &event("support.member.notify", json!({"ws": ws.id, "notify": out})), None);
    }
    Ok(json!({"notify": out}))
}

// ------------------------------------------------------------------ what the site widget asks

pub fn has_articles(c: &Connection, ws: i64) -> bool {
    c.query_row_cached("SELECT EXISTS (SELECT 1 FROM sp_articles WHERE workspace_id = ?1 AND enabled = 1)", [ws], |r| r.get(0)).unwrap_or(false)
}

/// Published articles for a visitor's words, the best first (at most 5); none said: the newest.
pub fn articles_public(c: &Connection, ws: i64, q: &str) -> Vec<Value> {
    let row = |r: &rusqlite::Row| Ok(json!({"id": r.get::<_, i64>(0)?, "title": r.get::<_, String>(1)?, "text": r.get::<_, String>(2)?}));
    // By the beginnings of words: Turkish puts endings on them.
    let mut words: Vec<String> = rules::fold(q).split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() >= 2).map(|w| format!("\"{}\"*", w.chars().take(5).collect::<String>())).collect();
    words.truncate(12);
    let found = if words.is_empty() {
        c.prepare_cached("SELECT id, title, body FROM sp_articles WHERE workspace_id = ?1 AND enabled = 1 ORDER BY updated DESC LIMIT 5").and_then(|mut st| st.query_map([ws], row)?.collect())
    } else {
        c.prepare_cached(
            "SELECT a.id, a.title, a.body FROM sp_articles_fts f JOIN sp_articles a ON a.id = f.rowid
             WHERE sp_articles_fts MATCH ?1 AND a.workspace_id = ?2 AND a.enabled = 1 ORDER BY bm25(sp_articles_fts, 4.0, 1.0) LIMIT 5",
        )
        .and_then(|mut st| st.query_map(params![words.join(" OR "), ws], row)?.collect())
    };
    found.unwrap_or_default()
}

pub fn contact_has_email(c: &Connection, contact: i64) -> bool {
    c.query_row_cached("SELECT email <> '' FROM sp_contacts WHERE id = ?1", [contact], |r| r.get(0)).unwrap_or(false)
}

/// A visitor says who they are after having written: only what was not known is taken, since
/// nobody vouches for it.
pub fn contact_said(app: &App, ws: i64, contact: i64, name: &str, email: &str) {
    let c = app.db.lock().unwrap();
    let done = c.execute(
        "UPDATE sp_contacts SET name = CASE WHEN (name = '' OR name LIKE 'Site · %') AND ?1 <> '' THEN ?1 ELSE name END,
             email = CASE WHEN email = '' THEN ?2 ELSE email END, updated = ?3
         WHERE id = ?4 AND workspace_id = ?5 AND verified = 0 AND ((?1 <> '' AND (name = '' OR name LIKE 'Site · %')) OR (?2 <> '' AND email = ''))",
        params![name, email, now_ms(), contact, ws],
    );
    if matches!(done, Ok(n) if n > 0) {
        if let Ok(k) = contact_row(&c, ws, contact) {
            let _ = contact_event(app, &c, ws, &k);
        }
    }
}

// ------------------------------------------------------------------ saved views

const MAX_VIEWS: usize = 20;

/// `support.member.views {ws, views?}` → `{views}`: the caller's own named filters of the list,
/// `[{name, filter: mine | unassigned | all, status, team?, inbox?, label?, priority?, mentioned?}]`.
fn views(app: &App, me: &AuthUser, p: &Value) -> R {
    let clean = match p.get("views") {
        None => None,
        Some(v) => {
            let list = v.as_array().filter(|a| a.len() <= MAX_VIEWS).ok_or_else(|| field("views"))?;
            let mut out: Vec<Value> = Vec::new();
            for x in list {
                let word = |k: &str, of: &[&str]| -> Result<Option<String>, ApiError> {
                    match x.get(k) {
                        None | Some(Value::Null) => Ok(None),
                        Some(v) => v.as_str().filter(|v| of.contains(v)).map(|v| Some(v.to_string())).ok_or_else(|| field(k)),
                    }
                };
                let mut one = json!({
                    "name": name(x, "name")?.chars().take(40).collect::<String>(),
                    "filter": word("filter", &["mine", "unassigned", "all"])?.unwrap_or_else(|| "all".into()),
                    "status": word("status", &["open", "pending", "snoozed", "resolved", "all"])?.unwrap_or_else(|| "open".into()),
                    "mentioned": x["mentioned"] == true,
                });
                if let Some(v) = word("priority", &["low", "medium", "high", "urgent"])? {
                    one["priority"] = json!(v);
                }
                for k in ["team", "inbox"] {
                    if let Some(v) = x[k].as_i64() {
                        one[k] = json!(v);
                    }
                }
                if let Some(v) = x["label"].as_str() {
                    one["label"] = json!(label(v)?);
                }
                if out.iter().any(|o| o["name"] == one["name"]) {
                    return Err(ApiError::new(code::CONFLICT, tx!("error.support_name_taken")));
                }
                out.push(one);
            }
            Some(Value::Array(out))
        }
    };
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Viewer)?;
    if let Some(v) = clean {
        c.execute("UPDATE sp_members SET views = ?1 WHERE workspace_id = ?2 AND user_id = ?3", params![v.to_string(), ws.id, me.id])?;
        app.hub.send_user(me.id, &event("support.member.views", json!({"ws": ws.id, "views": v})), None);
    }
    let v: String = c.query_row_cached("SELECT views FROM sp_members WHERE workspace_id = ?1 AND user_id = ?2", params![ws.id, me.id], |r| r.get(0))?;
    Ok(json!({"views": serde_json::from_str::<Value>(&v).unwrap_or_else(|_| json!([]))}))
}

/// Somebody went away and the workspace wants their open conversations back with the team.
pub(super) fn release(app: &App, me: &AuthUser, ws: i64) -> Result<(), ApiError> {
    let list: Vec<i64> = {
        let c = app.db.lock().unwrap();
        let on: Option<bool> = c.query_row_cached("SELECT json_extract(settings, '$.away_release') FROM sp_workspaces WHERE id = ?1", [ws], |r| r.get(0))?;
        if on != Some(true) {
            return Ok(());
        }
        let list = c.prepare_cached("SELECT id FROM sp_conversations WHERE workspace_id = ?1 AND assignee_id = ?2 AND status IN ('open', 'pending') LIMIT 500")?.query_map([ws, me.id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        list
    };
    for id in list {
        conv_assign(app, me, &json!({"ws": ws, "conversation": id, "user": null}))?;
    }
    Ok(())
}

// ------------------------------------------------------------------ words filled in

/// A field's value as text (a yes/no field: `true`).
pub(super) fn plain(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().to_string(),
        Value::Null | Value::Bool(false) => String::new(),
        v => v.to_string(),
    }
}

/// The workspace's own field `key` of `on` (contact | conversation).
pub(super) fn field_of(c: &Connection, ws: i64, on: &str, key: &str) -> Result<Option<Value>, ApiError> {
    let s: Option<String> = c.query_row_cached("SELECT json_extract(settings, '$.fields') FROM sp_workspaces WHERE id = ?1", [ws], |r| r.get(0))?;
    let list: Value = s.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    Ok(list.as_array().into_iter().flatten().find(|f| f["for"] == on && f["key"] == key).cloned())
}

/// Puts `{{contact.name}}` and the like into a written text: `contact.name|first_name|email|phone`
/// or one of the customer's own fields, `conversation.id` or one of its fields, `agent.name`.
/// `{{contact.name|dear customer}}` says what to write when there is none. Anything else in
/// braces stays as it is, so that whoever wrote it sees it.
pub(super) fn fill(c: &Connection, ws: i64, conv: i64, agent: Option<&AuthUser>, text: &str) -> Result<String, ApiError> {
    if !text.contains("{{") {
        return Ok(text.to_string());
    }
    let (name, email, phone, ka, va): (String, String, String, String, String) = c.query_row_cached(
        "SELECT k.name, k.email, k.phone, k.attrs, v.attrs FROM sp_conversations v JOIN sp_contacts k ON k.id = v.contact_id WHERE v.id = ?1 AND v.workspace_id = ?2",
        params![conv, ws],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
    )?;
    // The name the widget gives to somebody who did not say theirs is not one to greet.
    let name = if name.starts_with("Site · ") { String::new() } else { name };
    let (ka, va): (Value, Value) = (serde_json::from_str(&ka).unwrap_or_default(), serde_json::from_str(&va).unwrap_or_default());
    let agent_name = match agent {
        Some(a) => c.query_row_cached("SELECT CASE WHEN display_name <> '' THEN display_name ELSE username END FROM users WHERE id = ?1", [a.id], |r| r.get(0))?,
        None => String::new(),
    };
    let value = |k: &str| -> Result<Option<String>, ApiError> {
        Ok(Some(match k {
            "contact.name" => name.clone(),
            "contact.first_name" => name.split_whitespace().next().unwrap_or("").to_string(),
            "contact.email" => email.clone(),
            "contact.phone" => phone.clone(),
            "conversation.id" => conv.to_string(),
            "agent.name" => agent_name.clone(),
            _ => match k.split_once('.') {
                Some((on @ ("contact" | "conversation"), key)) if field_of(c, ws, on, key)?.is_some() => plain(&(if on == "contact" { &ka } else { &va })[key]),
                _ => return Ok(None),
            },
        }))
    };
    let (mut out, mut rest) = (String::new(), text);
    while let Some(at) = rest.find("{{") {
        let Some(end) = rest[at..].find("}}").map(|e| at + e) else { break };
        out.push_str(&rest[..at]);
        let inside = &rest[at + 2..end];
        let (key, other) = inside.split_once('|').unwrap_or((inside, ""));
        match value(key.trim())? {
            Some(v) if v.is_empty() => out.push_str(other.trim()),
            Some(v) => out.push_str(&v),
            None => out.push_str(&rest[at..end + 2]),
        }
        rest = &rest[end + 2..];
    }
    out.push_str(rest);
    Ok(out)
}

// ------------------------------------------------------------------ several at once

/// `support.conv.bulk {ws, conversations: [id], do: assign | status | priority | labels | read, …}`:
/// the same change on up to [`MAX_BULK`] conversations, each as if done alone (with its rules,
/// surveys and events). → `{done: [id], failed: [{conversation, error}]}`.
fn bulk(app: &App, me: &AuthUser, p: &Value) -> R {
    let list: Vec<i64> = p
        .get("conversations")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty() && a.len() <= MAX_BULK)
        .and_then(|a| a.iter().map(Value::as_i64).collect())
        .ok_or_else(|| field("conversations"))?;
    let f: fn(&App, &AuthUser, &Value) -> R = match p.get("do").and_then(Value::as_str) {
        Some("assign") => conv_assign,
        Some("status") => conv_status,
        Some("priority") => conv_priority,
        Some("labels") => conv_labels,
        Some("read") => conv_read,
        _ => return Err(field("do")),
    };
    // Whoever may not write here learns it once, not a hundred times.
    access(&app.db.lock().unwrap(), me.id, p, Role::Viewer)?;
    let (mut done, mut failed) = (Vec::new(), Vec::new());
    let mut one = p.clone();
    for id in list {
        one["conversation"] = json!(id);
        match f(app, me, &one) {
            Ok(_) => done.push(id),
            Err(e) if done.is_empty() && failed.is_empty() && e.code == code::FORBIDDEN => return Err(e),
            Err(e) => failed.push(json!({"conversation": id, "error": e.msg})),
        }
    }
    Ok(json!({"done": done, "failed": failed}))
}

// ------------------------------------------------------------------ macros

fn macro_rows(c: &Connection, ws: i64) -> Result<Vec<Value>, ApiError> {
    let rows: Vec<(i64, String, String)> = c
        .prepare_cached("SELECT id, name, actions FROM sp_macros WHERE workspace_id = ?1 ORDER BY name COLLATE NOCASE")?
        .query_map([ws], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    rows.into_iter().map(|(id, name, a)| Ok(json!({"id": id, "name": name, "actions": rules::actions_out(c, &a)?}))).collect()
}

fn macros_event(app: &App, c: &Connection, ws: i64) -> Result<Vec<Value>, ApiError> {
    let rows = macro_rows(c, ws)?;
    app.hub.send_users(&members_of(c, ws)?, &event("support.macros", json!({"ws": ws, "macros": rows})), None);
    Ok(rows)
}

fn macro_list(app: &App, me: &AuthUser, p: &Value) -> R {
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Viewer)?;
    Ok(json!({"macros": macro_rows(&c, ws.id)?}))
}

/// What a macro may do: the rules' actions a person could do by hand, `{type: assign, me: true}`
/// (whoever runs it) and `{type: text, text}` (a reply written in the macro).
fn clean_macro(c: &Connection, ws: i64, v: Option<&Value>) -> Result<Value, ApiError> {
    let list = v.and_then(Value::as_array).filter(|a| !a.is_empty() && a.len() <= 10).ok_or_else(|| field("actions"))?;
    let mut out = Vec::new();
    for x in list {
        let t = x.get("type").and_then(Value::as_str).unwrap_or("");
        out.push(match t {
            "assign" if x.get("me") == Some(&Value::Bool(true)) => json!({"type": "assign", "me": true}),
            "assign" if x.get("auto").is_some() => return Err(field("actions")),
            "text" => json!({"type": "text", "text": body(x)?.chars().take(MAX_CANNED_BODY).collect::<String>()}),
            "assign" | "team" | "label_add" | "label_remove" | "priority" | "status" | "reply" | "note" => rules::clean_actions(c, ws, &json!([x]))?[0].clone(),
            _ => return Err(field("actions")),
        });
    }
    Ok(Value::Array(out))
}

/// `support.macro.save {ws, macro?, name, actions}` (admins): a new one, or `macro` changed.
fn macro_save(app: &App, me: &AuthUser, p: &Value) -> R {
    let n = name(p, "name")?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    let actions = clean_macro(&c, ws.id, p.get("actions"))?.to_string();
    let res = match p.get("macro").and_then(Value::as_i64) {
        Some(id) => {
            let r = c.execute("UPDATE sp_macros SET name = ?1, actions = ?2 WHERE id = ?3 AND workspace_id = ?4", params![n, actions, id, ws.id]);
            if matches!(r, Ok(0)) {
                return Err(not_found());
            }
            r
        }
        None => {
            let count: i64 = c.query_row_cached("SELECT COUNT(*) FROM sp_macros WHERE workspace_id = ?1", [ws.id], |r| r.get(0))?;
            if count >= MAX_MACROS {
                return Err(ApiError::new(code::TOO_LARGE, tx!("error.support_too_many_macros")));
            }
            c.execute("INSERT INTO sp_macros (workspace_id, name, actions, created) VALUES (?1, ?2, ?3, ?4)", params![ws.id, n, actions, now_ms()])
        }
    };
    match res {
        Err(e) if is_constraint(&e) => return Err(ApiError::new(code::CONFLICT, tx!("error.support_name_taken"))),
        r => r?,
    };
    audit(&c, ws.id, me.id, "macro.save", json!({"name": n}))?;
    Ok(json!({"macros": macros_event(app, &c, ws.id)?}))
}

fn macro_delete(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = id_of(p, "macro")?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    if c.execute("DELETE FROM sp_macros WHERE id = ?1 AND workspace_id = ?2", params![id, ws.id])? == 0 {
        return Err(not_found());
    }
    audit(&c, ws.id, me.id, "macro.delete", json!({"macro": id}))?;
    Ok(json!({"macros": macros_event(app, &c, ws.id)?}))
}

/// `support.macro.run {ws, macro, conversation}`: its actions in order, done by the caller as if
/// by hand (so with the caller's rights, and in their name). It stops at the first that fails.
fn macro_run(app: &App, me: &AuthUser, p: &Value) -> R {
    let (id, conv) = (id_of(p, "macro")?, id_of(p, "conversation")?);
    let (ws, steps) = {
        let c = app.db.lock().unwrap();
        let ws = access(&c, me.id, p, Role::Agent)?;
        conv_of(&c, &ws, conv)?;
        let a: String = c.query_row_cached("SELECT actions FROM sp_macros WHERE id = ?1 AND workspace_id = ?2", params![id, ws.id], |r| r.get(0)).optional()?.ok_or_else(not_found)?;
        let mut steps: Vec<(&str, Value)> = Vec::new();
        for a in serde_json::from_str::<Value>(&a).unwrap_or_default().as_array().into_iter().flatten() {
            steps.push(match a["type"].as_str().unwrap_or("") {
                "assign" if a["me"] == true => ("assign", json!({"user": me.username})),
                "assign" => ("assign", json!({"user": username(&c, a["user_id"].as_i64())?})),
                "team" => ("assign", json!({"team": a["team"]})),
                "label_add" => ("labels", json!({"add": a["labels"]})),
                "label_remove" => ("labels", json!({"remove": a["labels"]})),
                "priority" => ("priority", json!({"priority": a["priority"]})),
                "status" => ("status", json!({"status": a["status"]})),
                "note" => ("send", json!({"kind": "note", "text": fill(&c, ws.id, conv, Some(me), a["text"].as_str().unwrap_or(""))?})),
                "text" => ("send", json!({"kind": "reply", "text": fill(&c, ws.id, conv, Some(me), a["text"].as_str().unwrap_or(""))?})),
                "reply" => {
                    let t: Option<String> = c.query_row_cached("SELECT body FROM sp_canned WHERE id = ?1 AND workspace_id = ?2", params![a["canned"].as_i64(), ws.id], |r| r.get(0)).optional()?;
                    ("send", json!({"kind": "reply", "text": fill(&c, ws.id, conv, Some(me), &t.ok_or_else(not_found)?)?}))
                }
                _ => continue,
            });
        }
        (ws.id, steps)
    };
    for (what, mut q) in steps {
        q["ws"] = json!(ws);
        q["conversation"] = json!(conv);
        match what {
            "assign" => conv_assign(app, me, &q)?,
            "labels" => conv_labels(app, me, &q)?,
            "priority" => conv_priority(app, me, &q)?,
            "status" => conv_status(app, me, &q)?,
            _ => msg_send(app, me, &q)?,
        };
    }
    let c = app.db.lock().unwrap();
    Ok(json!({"conversation": conv_row(&c, ws, conv)?}))
}

// ------------------------------------------------------------------ custom fields

/// The workspace's own fields (`settings.fields`): `[{key, label, for: contact | conversation,
/// type: text | number | date | list | check, options?}]`.
pub(super) fn clean_fields(v: &Value) -> Result<Value, ApiError> {
    let list = v.as_array().filter(|a| a.len() <= MAX_FIELDS).ok_or_else(|| field("fields"))?;
    let mut out: Vec<Value> = Vec::new();
    for x in list {
        let key = x.get("key").and_then(Value::as_str).filter(|k| !k.is_empty() && k.len() <= 40 && k.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')).ok_or_else(|| field("fields.key"))?;
        let label = line(x, "label", 40)?.filter(|l| !l.is_empty()).ok_or_else(|| field("fields.label"))?;
        let on = x.get("for").and_then(Value::as_str).filter(|f| matches!(*f, "contact" | "conversation")).ok_or_else(|| field("fields.for"))?;
        let kind = x.get("type").and_then(Value::as_str).filter(|t| matches!(*t, "text" | "number" | "date" | "list" | "check")).ok_or_else(|| field("fields.type"))?;
        if out.iter().any(|o| o["key"] == key && o["for"] == on) {
            return Err(field("fields.key"));
        }
        let mut f = json!({"key": key, "label": label, "for": on, "type": kind});
        if kind == "list" {
            let opts: Option<Vec<String>> = x
                .get("options")
                .and_then(Value::as_array)
                .filter(|a| !a.is_empty() && a.len() <= 50)
                .and_then(|a| a.iter().map(|o| o.as_str().map(str::trim).filter(|o| !o.is_empty() && o.chars().count() <= 60 && !o.chars().any(char::is_control)).map(str::to_string)).collect());
            f["options"] = json!(opts.ok_or_else(|| field("fields.options"))?);
        }
        out.push(f);
    }
    Ok(Value::Array(out))
}

/// Values given for the fields the workspace defined fit them. Others (an integration's own)
/// are left as they are.
pub(super) fn fields_fit(c: &Connection, ws: i64, on: &str, attrs: &str) -> Result<(), ApiError> {
    let settings: String = c.query_row_cached("SELECT settings FROM sp_workspaces WHERE id = ?1", [ws], |r| r.get(0))?;
    let defs = serde_json::from_str::<Value>(&settings).unwrap_or_default();
    let vals = serde_json::from_str::<Value>(attrs).unwrap_or_default();
    for d in defs["fields"].as_array().into_iter().flatten().filter(|d| d["for"] == on) {
        let key = d["key"].as_str().unwrap_or("");
        let v = &vals[key];
        let ok = v.is_null()
            || match d["type"].as_str().unwrap_or("") {
                "number" => v.is_number(),
                "check" => v.is_boolean(),
                "date" => v.as_str().is_some_and(|s| s.is_empty() || s.parse::<jiff::civil::Date>().is_ok()),
                "list" => v.as_str().is_some_and(|s| s.is_empty() || d["options"].as_array().is_some_and(|o| o.iter().any(|x| x == s))),
                _ => v.is_string(),
            };
        if !ok {
            return Err(field(d["label"].as_str().unwrap_or(key)));
        }
    }
    Ok(())
}

/// `support.conv.fields {ws, conversation, attrs: {key: value | null}}`: the given ones change.
fn conv_fields(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = id_of(p, "conversation")?;
    attrs(p)?;
    let new = p.get("attrs").and_then(Value::as_object).ok_or_else(|| field("attrs"))?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Agent)?;
    let v = conv_of(&c, &ws, id)?;
    let mut cur = v["attrs"].as_object().cloned().unwrap_or_default();
    for (k, x) in new {
        if x.is_null() { cur.remove(k); } else { cur.insert(k.clone(), x.clone()); }
    }
    let all = attrs(&json!({"attrs": cur}))?.unwrap_or_else(|| "{}".into());
    fields_fit(&c, ws.id, "conversation", &all)?;
    c.execute("UPDATE sp_conversations SET attrs = ?1 WHERE id = ?2 AND workspace_id = ?3", params![all, id, ws.id])?;
    let v = conv_row(&c, ws.id, id)?;
    conv_event(app, &c, ws.id, &v)?;
    Ok(json!({"conversation": v}))
}

// ------------------------------------------------------------------ one customer, one record

/// `support.contact.merge {ws, into, from}` (admins): `from`'s conversations, channel ids and
/// what `into` lacks go to `into`; `from` is removed.
///
/// A conversation keeps the channel id it began with (`sender`): on a website each browser
/// still sees only its own conversations, whoever says they are the same person.
fn merge(app: &App, me: &AuthUser, p: &Value) -> R {
    let (into, from) = (id_of(p, "into")?, id_of(p, "from")?);
    if into == from {
        return Err(field("from"));
    }
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    let a = contact_row(&c, ws.id, into)?;
    let b = contact_row(&c, ws.id, from)?;
    let tx = c.unchecked_transaction()?;
    tx.execute(
        "UPDATE sp_conversations SET sender = (SELECT external_id FROM sp_contact_ids x WHERE x.contact_id = sp_conversations.contact_id AND x.inbox_id = sp_conversations.inbox_id ORDER BY x.id LIMIT 1)
         WHERE sender IS NULL AND contact_id IN (?1, ?2)",
        [into, from],
    )?;
    tx.execute("UPDATE sp_csat SET contact_id = ?1 WHERE contact_id = ?2", [into, from])?;
    tx.execute("UPDATE sp_contact_ids SET contact_id = ?1 WHERE contact_id = ?2 AND workspace_id = ?3", params![into, from, ws.id])?;
    let convs: Vec<i64> = tx.prepare_cached("SELECT id FROM sp_conversations WHERE contact_id = ?1 AND workspace_id = ?2")?.query_map(params![from, ws.id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    tx.execute("UPDATE sp_conversations SET contact_id = ?1 WHERE contact_id = ?2 AND workspace_id = ?3", params![into, from, ws.id])?;
    for k in ["name", "email", "phone", "lang"] {
        if a[k] == "" && b[k] != "" {
            tx.execute(&format!("UPDATE sp_contacts SET {k} = ?1 WHERE id = ?2"), params![b[k].as_str(), into])?;
        }
    }
    let mut at = b["attrs"].as_object().cloned().unwrap_or_default();
    at.extend(a["attrs"].as_object().cloned().unwrap_or_default());
    let at = Value::Object(at).to_string();
    if at.len() <= MAX_ATTRS {
        tx.execute("UPDATE sp_contacts SET attrs = ?1 WHERE id = ?2", params![at, into])?;
    }
    // Blocked stays blocked, whichever of the two it was.
    tx.execute("UPDATE sp_contacts SET updated = MAX(updated, ?1), blocked = MAX(blocked, ?2) WHERE id = ?3", params![b["updated"].as_i64(), b["blocked"] == true, into])?;
    tx.execute("DELETE FROM sp_contacts WHERE id = ?1 AND workspace_id = ?2", params![from, ws.id])?;
    audit(&tx, ws.id, me.id, "contact.merge", json!({"into": into, "from": from, "conversations": convs.len()}))?;
    tx.commit()?;
    let after = contact_row(&c, ws.id, into)?;
    for v in &convs {
        conv_event(app, &c, ws.id, &conv_row(&c, ws.id, *v)?)?;
    }
    app.hub.send_users(&members_of(&c, ws.id)?, &event("support.contact.removed", json!({"ws": ws.id, "contact": from, "conversations": [], "into": into})), None);
    contact_event(app, &c, ws.id, &after)?;
    Ok(json!({"contact": after}))
}

/// `support.contact.export {ws, contact}` → `{url}` (admins): everything kept about a customer as
/// a ZIP (their record, conversations without the team's notes, files), at a secret address that
/// works for a day: what they may ask for (KVKK art. 11, GDPR art. 15 and 20).
fn export(app: &App, me: &AuthUser, p: &Value) -> R {
    use std::io::Write;
    let id = id_of(p, "contact")?;
    let (record, convs, files, ws) = {
        let c = app.db.lock().unwrap();
        let ws = access(&c, me.id, p, Role::Admin)?;
        let mut k = contact_row(&c, ws.id, id)?;
        k["channels"] = Value::Array(
            c.prepare_cached("SELECT i.kind, i.name, x.external_id FROM sp_contact_ids x JOIN sp_inboxes i ON i.id = x.inbox_id WHERE x.contact_id = ?1 AND x.workspace_id = ?2")?
                .query_map(params![id, ws.id], |r| Ok(json!({"kind": r.get::<_, String>(0)?, "channel": r.get::<_, String>(1)?, "id": r.get::<_, String>(2)?})))?
                .collect::<rusqlite::Result<_>>()?,
        );
        let mut convs = Vec::new();
        let mut files: Vec<(String, String)> = Vec::new();
        let rows: Vec<(i64, i64, String, String, String)> = c
            .prepare_cached("SELECT v.id, v.created, v.status, v.subject, i.name FROM sp_conversations v JOIN sp_inboxes i ON i.id = v.inbox_id WHERE v.contact_id = ?1 AND v.workspace_id = ?2 ORDER BY v.id")?
            .query_map(params![id, ws.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (v, created, status, subject, channel) in rows {
            let mut lines = Vec::new();
            let msgs: Vec<(i64, String, String, i64)> = c
                .prepare_cached("SELECT id, kind, body, created FROM sp_messages WHERE conversation_id = ?1 AND kind IN ('in', 'out') ORDER BY id")?
                .query_map([v], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                .collect::<rusqlite::Result<_>>()?;
            for (m, kind, text, at) in msgs {
                let mut names = Vec::new();
                for f in crate::support_files::of(&c, m)? {
                    let (fid, name) = (f["id"].as_str().unwrap_or("").to_string(), f["name"].as_str().unwrap_or("").to_string());
                    let kept = format!("{}-{}", &fid[..8.min(fid.len())], name.replace(['/', '\\'], "_"));
                    names.push(kept.clone());
                    files.push((fid, kept));
                }
                lines.push(json!({"at": at, "from": if kind == "in" { "customer" } else { "business" }, "text": text, "files": names}));
            }
            let rating: Option<(Option<i64>, String)> = c.query_row_cached("SELECT rating, comment FROM sp_csat WHERE conversation_id = ?1", [v], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
            convs.push(json!({"id": v, "channel": channel, "created": created, "status": status, "subject": subject, "messages": lines,
                              "rating": rating.as_ref().and_then(|r| r.0), "comment": rating.map(|r| r.1)}));
        }
        audit(&c, ws.id, me.id, "contact.export", json!({"contact": id}))?;
        (k, convs, files, ws.id)
    };
    let fail = |e: &dyn std::fmt::Display| {
        tracing::error!("support export {ws}: {e}");
        ApiError::new(code::INTERNAL, tx!("error.internal"))
    };
    let folder = app.data_dir().join("exports");
    std::fs::create_dir_all(&folder).map_err(|e| fail(&e))?;
    let token = util::new_token();
    let part = folder.join(format!("{token}.part"));
    let r = (|| -> Result<(), Box<dyn std::error::Error>> {
        let mut z = zip::ZipWriter::new(std::fs::File::create(&part)?);
        let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        z.start_file("customer.json", opt)?;
        z.write_all(serde_json::to_string_pretty(&record)?.as_bytes())?;
        z.start_file("conversations.json", opt)?;
        z.write_all(serde_json::to_string_pretty(&convs)?.as_bytes())?;
        for (fid, name) in &files {
            if let Some((_, _, bytes)) = crate::support_files::read(app, fid) {
                z.start_file(format!("files/{name}"), opt)?;
                z.write_all(&bytes)?;
            }
        }
        z.finish()?;
        std::fs::rename(&part, folder.join(format!("{token}.zip")))?;
        Ok(())
    })();
    if let Err(e) = r {
        let _ = std::fs::remove_file(&part);
        return Err(fail(&e));
    }
    Ok(json!({"url": format!("{}/media/x/{token}.zip", app.public_url())}))
}

// ------------------------------------------------------------------ signed identity (widget)

/// `support.identity.new {ws, inbox}` → `{secret}` (admins): a new signing secret for a website's
/// widget. The old one stops working; the site's server signs who its signed-in user is.
fn identity_new(app: &App, me: &AuthUser, p: &Value) -> R {
    let inbox = id_of(p, "inbox")?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    inbox_check(&c, ws.id, inbox)?;
    let secret = format!("{}{}", crate::widget::new_key(), crate::widget::new_key());
    let off = p.get("off") == Some(&Value::Bool(true));
    // Sealed like every channel secret; shown this once.
    let sealed = if off { None } else { Some(crate::support_secrets::seal(&support_key(app)?, inbox, &json!({"identity": secret}))) };
    let n = c.execute(
        "UPDATE sp_inboxes SET secrets = ?1, settings = json_set(settings, '$.identity', json(?2)) WHERE id = ?3 AND workspace_id = ?4 AND kind = 'widget'",
        params![sealed, if off { "false" } else { "true" }, inbox, ws.id],
    )?;
    if n == 0 {
        return Err(not_found());
    }
    audit(&c, ws.id, me.id, "inbox.identity", json!({"inbox": inbox, "off": off}))?;
    inboxes_event(app, &c, ws.id)?;
    Ok(json!({"secret": if off { Value::Null } else { json!(secret) }}))
}

// ------------------------------------------------------------------ how long things are kept

static LAST_KEEP: AtomicI64 = AtomicI64::new(0);
static LAST_SWEEP: AtomicI64 = AtomicI64::new(0);

/// Every half minute: files whose rows are gone (every 5 minutes), and what is past its
/// workspace's keeping time (every hour, a part at a time).
pub fn tick(app: &App) {
    let now = now_ms();
    if now - LAST_KEEP.load(Ordering::Relaxed) >= 3_600_000 {
        LAST_KEEP.store(now, Ordering::Relaxed);
        if let Err(e) = forget_old(app, now) {
            tracing::warn!("support: keeping times: {}", e.msg);
        }
    }
    rules::waiting_tick(app);
    if now - LAST_SWEEP.load(Ordering::Relaxed) >= 300_000 {
        LAST_SWEEP.store(now, Ordering::Relaxed);
        crate::support_files::sweep(app);
    }
}

/// Resolved conversations untouched for longer than the workspace keeps them, then customers
/// left without any (blocked ones stay: forgetting them would let them write again).
pub fn forget_old(app: &App, now: i64) -> Result<(), ApiError> {
    let c = app.db.lock().unwrap();
    let list: Vec<(i64, i64)> = c
        .prepare_cached("SELECT id, json_extract(settings, '$.keep_days') FROM sp_workspaces WHERE COALESCE(json_extract(settings, '$.keep_days'), 0) > 0")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (ws, days) in list {
        let before = now - days.max(*KEEP_DAYS.start()) * 86_400_000;
        let old: Vec<(i64, i64)> = c
            .prepare_cached("SELECT id, inbox_id FROM sp_conversations WHERE workspace_id = ?1 AND status = 'resolved' AND updated < ?2 ORDER BY updated LIMIT 1000")?
            .query_map([ws, before], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let tx = c.unchecked_transaction()?;
        for (v, _) in &old {
            tx.prepare_cached("DELETE FROM sp_conversations WHERE id = ?1")?.execute([v])?;
        }
        let people = tx.execute(
            "DELETE FROM sp_contacts WHERE id IN (SELECT k.id FROM sp_contacts k WHERE k.workspace_id = ?1 AND k.updated < ?2 AND k.blocked = 0
               AND NOT EXISTS (SELECT 1 FROM sp_conversations v WHERE v.contact_id = k.id) LIMIT 1000)",
            [ws, before],
        )?;
        if !old.is_empty() || people > 0 {
            tx.execute(
                "INSERT INTO sp_audit (workspace_id, actor_id, action, detail, created) VALUES (?1, NULL, 'keep.expired', ?2, ?3)",
                params![ws, json!({"conversations": old.len(), "contacts": people, "days": days}).to_string(), now],
            )?;
        }
        tx.commit()?;
        if !old.is_empty() {
            let ids: Vec<i64> = old.iter().map(|o| o.0).collect();
            app.hub.send_users(&members_of(&c, ws)?, &event("support.conv.removed", json!({"ws": ws, "conversations": ids})), None);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_around_the_word() {
        let long = format!("{} KARGOM nerede acaba {}", "önce ".repeat(30), "sonra ".repeat(40));
        let h = around(&long, "kargom");
        assert!(h.starts_with('…') && h.ends_with('…') && h.contains("KARGOM nerede"), "{h}");
        assert_eq!(around("İade\nistiyorum", "iade"), "İade istiyorum");
        assert_eq!(around("kısa", "yok"), "kısa");
    }

    #[test]
    fn searches_stay_in_their_workspace() {
        assert_eq!(words(7, "kargo nerede").unwrap(), "ws : \"w7w\" AND body : (\"kargo\"* AND \"nerede\"*)");
        assert_eq!(words(7, "\" OR ws : w8").unwrap(), "ws : \"w7w\" AND body : (\"or\"* AND \"ws\"* AND \"w8\"*)");
        assert!(words(7, "…").is_none());
    }

    #[test]
    fn months() {
        let m = month_start("2026-12-26T10:00:00Z".parse::<jiff::Timestamp>().unwrap().as_millisecond());
        assert_eq!(m, "2026-12-01T00:00:00Z".parse::<jiff::Timestamp>().unwrap().as_millisecond());
    }
}
