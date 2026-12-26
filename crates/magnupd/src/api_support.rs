//! The support centre's foundation (5.0, karar 0062, docs/OMNICHANNEL.md, PROTOCOL §41):
//! workspaces, members and invitations, teams, inboxes, contacts, conversations and their
//! messages. A child module of `api`.
//!
//! Isolation rules (karar 0062 rule 4), followed by every function here:
//! * The only way into a workspace is [`access`]: it reads the caller's membership. Someone
//!   who is not a member gets `not_found`, the same answer as for a workspace that does not
//!   exist, so ids cannot be probed.
//! * Every row is read and written with `workspace_id = ?` next to its own id; a row of
//!   another workspace is `not_found`.
//! * Behind the code, schema 38's triggers refuse a row that points at another workspace's
//!   inbox, contact, team or conversation, or assigns someone who is not a member.
//! * Only people take part: bot and webhook accounts cannot open, join or be invited to a
//!   workspace (a bot token would otherwise reach customers' data).
//! * Internal notes (`kind = note`) never leave the server: connectors send only `out`.

use super::*;
use rusqlite::{params, OptionalExtension, ToSql};

#[path = "api_support_rules.rs"]
pub mod rules;

#[path = "api_support_csat.rs"]
pub mod csat;

#[path = "api_support_report.rs"]
mod report;

#[path = "api_support_hooks.rs"]
pub mod hooks;

#[path = "api_support_rest.rs"]
pub mod rest;

#[path = "api_support_ai.rs"]
pub mod ai;

#[path = "api_support_consult.rs"]
pub mod consult;

#[path = "api_support_more.rs"]
pub mod more;

pub(crate) use more::{may_write, quota};

pub const MAX_NAME: usize = 80;
pub const MAX_BODY: usize = 20_000;
pub const MAX_LABELS: usize = 20;
pub const MAX_LABEL: usize = 40;
pub const MAX_ATTRS: usize = 8_192;
pub const MAX_EXTERNAL_ID: usize = 256;
pub const MAX_INBOXES: i64 = 50;
pub const MAX_TEAMS: i64 = 100;
pub const MAX_INVITES: i64 = 100;
pub const MAX_MEMBERS: i64 = 1_000;
pub const MAX_CANNED: i64 = 500;
pub const MAX_CANNED_BODY: usize = 4_000;
const PAGE: i64 = 50;
/// Conversations [`waiting`] names; the app shows "99+" long before.
const MAX_WAITING: i64 = 200;
/// Inbox kinds that can be opened today. `api`: conversations come only through the
/// internal API; `telegram` and `email` are run by magnup-omni. The site widget, WhatsApp,
/// Instagram and Messenger add theirs as they arrive.
pub const INBOX_KINDS: &[&str] = &["api", "telegram", "email", "widget", "whatsapp", "messenger", "instagram"];
/// Kinds magnup-omni runs (it is given their secrets). Meta's kinds: magnup-omni sends,
/// their webhooks come to magnupd (meta_hooks.rs).
pub const CONNECTOR_KINDS: &[&str] = &["telegram", "email", "whatsapp", "messenger", "instagram"];

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Role {
    Viewer,
    Agent,
    Admin,
    Owner,
}

impl Role {
    pub fn parse(s: &str) -> Option<Role> {
        Some(match s {
            "viewer" => Role::Viewer,
            "agent" => Role::Agent,
            "admin" => Role::Admin,
            "owner" => Role::Owner,
            _ => return None,
        })
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Role::Viewer => "viewer",
            Role::Agent => "agent",
            Role::Admin => "admin",
            Role::Owner => "owner",
        }
    }
}

/// A workspace the caller belongs to, with their role in it.
#[derive(Clone, Copy, Debug)]
pub struct Ws {
    pub id: i64,
    pub role: Role,
    /// The caller.
    pub user: i64,
}

fn not_found() -> ApiError {
    ApiError::new(code::NOT_FOUND, tx!("error.support_not_found"))
}

fn role_needed(r: Role) -> ApiError {
    ApiError::new(code::FORBIDDEN, tx!("error.support_role_needed", role = r.as_str()))
}

fn role_of(c: &Connection, ws: i64, user: i64) -> rusqlite::Result<Option<Role>> {
    Ok(c.query_row_cached("SELECT role FROM sp_members WHERE workspace_id = ?1 AND user_id = ?2", params![ws, user], |r| r.get::<_, String>(0))
        .optional()?
        .and_then(|s| Role::parse(&s)))
}

/// The one way into a workspace (see the module comment).
fn access(c: &Connection, me: i64, p: &Value, min: Role) -> Result<Ws, ApiError> {
    let id = p.get("ws").and_then(Value::as_i64).ok_or_else(|| bad(tx!("error.field_required", key = "ws")))?;
    let role = role_of(c, id, me)?.ok_or_else(not_found)?;
    if role < min {
        return Err(role_needed(min));
    }
    if min > Role::Viewer && suspended(c, id)? {
        return Err(ApiError::new(code::FORBIDDEN, tx!("error.support_suspended")));
    }
    Ok(Ws { id, role, user: me })
}

/// Stopped by the server's owner: it can be read, nothing in it changes.
fn suspended(c: &Connection, ws: i64) -> rusqlite::Result<bool> {
    c.query_row_cached("SELECT suspended FROM sp_workspaces WHERE id = ?1", [ws], |r| r.get(0))
}

// ------------------------------------------------------------------ who sees which channel

/// Member `m` sees the conversations of inbox `i`: an open one everybody, a restricted one
/// the people and teams it names, and admins always.
const SEES: &str = "(i.restricted = 0 OR m.role IN ('owner', 'admin') OR EXISTS (SELECT 1 FROM sp_inbox_access a WHERE a.inbox_id = i.id
     AND (a.user_id = m.user_id OR a.team_id IN (SELECT team_id FROM sp_team_members WHERE user_id = m.user_id))))";

/// The members who see an inbox: whom its conversations' events go to.
fn seers(c: &Connection, ws: i64, inbox: i64) -> rusqlite::Result<Vec<i64>> {
    c.prepare_cached(&format!("SELECT m.user_id FROM sp_members m JOIN sp_inboxes i ON i.id = ?2 AND i.workspace_id = m.workspace_id WHERE m.workspace_id = ?1 AND {SEES}"))?
        .query_map([ws, inbox], |r| r.get(0))?
        .collect()
}

/// For notifications fetched later: `user` still sees the conversation.
pub(crate) fn may_see(c: &Connection, ws: i64, conv: i64, user: i64) -> bool {
    seers_of(c, ws, conv).is_ok_and(|l| l.contains(&user))
}

fn sees(c: &Connection, ws: i64, inbox: i64, user: i64) -> rusqlite::Result<bool> {
    c.query_row_cached(
        &format!("SELECT EXISTS (SELECT 1 FROM sp_members m JOIN sp_inboxes i ON i.id = ?2 AND i.workspace_id = m.workspace_id WHERE m.workspace_id = ?1 AND m.user_id = ?3 AND {SEES})"),
        [ws, inbox, user],
        |r| r.get(0),
    )
}

/// The inboxes a member does not see (nearly always none).
fn hidden(c: &Connection, ws: i64, user: i64) -> rusqlite::Result<Vec<i64>> {
    c.prepare_cached(&format!(
        "SELECT i.id FROM sp_inboxes i JOIN sp_members m ON m.workspace_id = i.workspace_id AND m.user_id = ?2 WHERE i.workspace_id = ?1 AND i.restricted = 1 AND NOT {SEES}"
    ))?
    .query_map([ws, user], |r| r.get(0))?
    .collect()
}

/// `(1, 2)` for a `NOT IN`; the ids are the database's own numbers.
fn id_list(ids: &[i64]) -> String {
    format!("({})", ids.iter().map(i64::to_string).collect::<Vec<_>>().join(", "))
}

/// A conversation, for someone in the workspace: one of a channel they do not see is as if it
/// did not exist.
fn conv_of(c: &Connection, ws: &Ws, id: i64) -> Result<Value, ApiError> {
    let v = conv_row(c, ws.id, id)?;
    if !sees(c, ws.id, v["inbox"].as_i64().unwrap_or(0), ws.user)? {
        return Err(not_found());
    }
    Ok(v)
}

/// The same for a customer: seen through any channel the member sees, or on none yet.
fn contact_seen(c: &Connection, ws: i64, user: i64, contact: i64) -> rusqlite::Result<bool> {
    let h = hidden(c, ws, user)?;
    if h.is_empty() {
        return Ok(true);
    }
    c.query_row(&format!("SELECT {}", contact_filter(&h, "?1")), [contact], |r| r.get(0))
}

fn contact_filter(hidden: &[i64], id: &str) -> String {
    let h = id_list(hidden);
    format!(
        "(EXISTS (SELECT 1 FROM sp_contact_ids x WHERE x.contact_id = {id} AND x.inbox_id NOT IN {h})
          OR EXISTS (SELECT 1 FROM sp_conversations x WHERE x.contact_id = {id} AND x.inbox_id NOT IN {h})
          OR NOT EXISTS (SELECT 1 FROM sp_contact_ids x WHERE x.contact_id = {id}))"
    )
}

fn contact_for(c: &Connection, ws: &Ws, id: i64) -> Result<Value, ApiError> {
    let v = contact_row(c, ws.id, id)?;
    if !contact_seen(c, ws.id, ws.user, id)? {
        return Err(not_found());
    }
    Ok(v)
}

fn contact_event(app: &App, c: &Connection, ws: i64, contact: &Value) -> Result<(), ApiError> {
    let id = contact["id"].as_i64().unwrap_or(0);
    let mut to = Vec::new();
    for u in members_of(c, ws)? {
        if contact_seen(c, ws, u, id)? {
            to.push(u);
        }
    }
    app.hub.send_users(&to, &event("support.contact.updated", json!({"ws": ws, "contact": contact})), None);
    Ok(())
}

fn is_constraint(e: &rusqlite::Error) -> bool {
    matches!(e, rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::ConstraintViolation)
}

// ------------------------------------------------------------------ input checks

/// One line of text: trimmed, no control characters, at most `max` characters.
fn line(p: &Value, key: &str, max: usize) -> Result<Option<String>, ApiError> {
    let Some(v) = p.get(key) else { return Ok(None) };
    let s = v.as_str().ok_or_else(|| bad(tx!("error.field_required", key = key)))?.trim();
    if s.chars().any(char::is_control) {
        return Err(bad(tx!("error.support_bad_text", key = key)));
    }
    if s.chars().count() > max {
        return Err(ApiError::new(code::TOO_LARGE, tx!("error.support_too_long", key = key, max = max)));
    }
    Ok(Some(s.to_string()))
}

fn name(p: &Value, key: &str) -> Result<String, ApiError> {
    line(p, key, MAX_NAME)?.filter(|s| !s.is_empty()).ok_or_else(|| bad(tx!("error.field_required", key = key)))
}

/// Message text: newlines and tabs kept, `\r` dropped, other control characters refused.
fn body(p: &Value) -> Result<String, ApiError> {
    let s = p.get("text").and_then(Value::as_str).ok_or_else(|| bad(tx!("error.field_required", key = "text")))?;
    let s: String = s.chars().filter(|c| *c != '\r').collect();
    if s.chars().any(|c| c.is_control() && c != '\n' && c != '\t') {
        return Err(bad(tx!("error.support_bad_text", key = "text")));
    }
    let s = s.trim().to_string();
    if s.is_empty() {
        return Err(bad(tx!("error.field_required", key = "text")));
    }
    if s.chars().count() > MAX_BODY {
        return Err(ApiError::new(code::TOO_LARGE, tx!("error.support_too_long", key = "text", max = MAX_BODY)));
    }
    Ok(s)
}

/// Text from outside (a customer, a connector): never refused, made safe instead.
fn clean_inbound(s: &str, max: usize) -> String {
    let s: String = s.chars().filter(|c| *c != '\r').map(|c| if c.is_control() && c != '\n' && c != '\t' { ' ' } else { c }).collect();
    s.trim().chars().take(max).collect()
}

fn email(p: &Value) -> Result<Option<String>, ApiError> {
    let Some(e) = line(p, "email", 254)? else { return Ok(None) };
    if !e.is_empty() && !util::valid_email(&e) {
        return Err(bad(tx!("error.support_bad_email")));
    }
    Ok(Some(e))
}

fn phone(p: &Value) -> Result<Option<String>, ApiError> {
    let Some(ph) = line(p, "phone", 32)? else { return Ok(None) };
    let ok = ph.chars().enumerate().all(|(i, c)| c.is_ascii_digit() || " -()".contains(c) || (c == '+' && i == 0));
    if !ok {
        return Err(bad(tx!("error.support_bad_phone")));
    }
    Ok(Some(ph))
}

fn lang(p: &Value) -> Result<Option<String>, ApiError> {
    let Some(l) = line(p, "lang", 16)? else { return Ok(None) };
    if !l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err(bad(tx!("error.support_bad_field", key = "lang")));
    }
    Ok(Some(l))
}

/// Custom fields: a flat object of short scalars.
fn attrs(p: &Value) -> Result<Option<String>, ApiError> {
    let Some(v) = p.get("attrs") else { return Ok(None) };
    let o = v.as_object().ok_or_else(|| bad(tx!("error.support_bad_field", key = "attrs")))?;
    for (k, x) in o {
        let ok_key = !k.is_empty() && k.chars().count() <= 40 && !k.chars().any(char::is_control);
        let ok_val = match x {
            Value::Null | Value::Bool(_) | Value::Number(_) => true,
            Value::String(s) => s.chars().count() <= 500 && !s.chars().any(char::is_control),
            _ => false,
        };
        if !ok_key || !ok_val {
            return Err(bad(tx!("error.support_bad_field", key = "attrs")));
        }
    }
    let s = v.to_string();
    if s.len() > MAX_ATTRS {
        return Err(ApiError::new(code::TOO_LARGE, tx!("error.support_too_long", key = "attrs", max = MAX_ATTRS)));
    }
    Ok(Some(s))
}

fn label(s: &str) -> Result<String, ApiError> {
    let s = s.trim();
    if s.is_empty() || s.chars().count() > MAX_LABEL || s.chars().any(|c| c.is_control() || c == ',') {
        return Err(bad(tx!("error.support_bad_label", max = MAX_LABEL)));
    }
    Ok(s.to_string())
}

fn id_of(p: &Value, key: &str) -> Result<i64, ApiError> {
    p.get(key).and_then(Value::as_i64).ok_or_else(|| bad(tx!("error.field_required", key = key)))
}

// ------------------------------------------------------------------ events and audit

fn members_of(c: &Connection, ws: i64) -> rusqlite::Result<Vec<i64>> {
    c.prepare_cached("SELECT user_id FROM sp_members WHERE workspace_id = ?1")?.query_map([ws], |r| r.get(0))?.collect()
}

fn audit(c: &Connection, ws: i64, actor: i64, action: &str, detail: Value) -> rusqlite::Result<()> {
    c.prepare_cached("INSERT INTO sp_audit (workspace_id, actor_id, action, detail, created) VALUES (?1, ?2, ?3, ?4, ?5)")?
        .execute(params![ws, actor, action, detail.to_string(), now_ms()])?;
    Ok(())
}

fn username(c: &Connection, id: Option<i64>) -> rusqlite::Result<Value> {
    let Some(id) = id else { return Ok(Value::Null) };
    Ok(c.query_row_cached("SELECT username FROM users WHERE id = ?1", [id], |r| r.get::<_, String>(0)).optional()?.map(Value::from).unwrap_or(Value::Null))
}

/// A person by username for membership: an existing, ordinary (not bot or webhook) account.
fn person(c: &Connection, user: &str) -> Result<db::UserRow, ApiError> {
    db::user_by_name(c, user)?
        .filter(|u| u.kind == "user")
        .ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.support_no_such_person", user = user)))
}

// ------------------------------------------------------------------ dispatch

/// The support centre is on, and the caller is a person.
fn people_only(app: &App, me: &AuthUser) -> Result<(), ApiError> {
    if !app.cfg.support.enabled {
        return Err(ApiError::new(code::NOT_FOUND, tx!("error.support_disabled")));
    }
    let c = app.db.lock().unwrap();
    let u = db::user_by_id(&c, me.id)?.ok_or_else(not_found)?;
    if u.kind != "user" {
        return Err(ApiError::new(code::FORBIDDEN, tx!("error.support_people_only")));
    }
    Ok(())
}

pub(super) fn handle(app: &App, conn: &Conn, m: &str, p: &Value) -> R {
    let me = conn.me()?.clone();
    people_only(app, &me)?;
    match m {
        "support.ws.list" => ws_list(app, &me),
        "support.ws.create" => ws_create(app, &me, p),
        "support.ws.get" => ws_get(app, &me, p),
        "support.ws.update" => ws_update(app, &me, p),
        "support.ws.delete" => ws_delete(app, &me, p),
        "support.member.list" => member_list(app, &me, p),
        "support.member.invite" => member_invite(app, &me, p),
        "support.member.role" => member_role(app, &me, p),
        "support.member.remove" => member_remove(app, &me, p),
        "support.member.availability" => member_availability(app, &me, p),
        "support.invite.accept" => invite_answer(app, &me, p, true),
        "support.invite.decline" => invite_answer(app, &me, p, false),
        "support.invite.cancel" => invite_cancel(app, &me, p),
        "support.team.list" => team_list(app, &me, p),
        "support.team.create" => team_create(app, &me, p),
        "support.team.update" => team_update(app, &me, p),
        "support.team.delete" => team_delete(app, &me, p),
        "support.team.members" => team_members(app, &me, p),
        "support.inbox.list" => inbox_list(app, &me, p),
        "support.inbox.create" => inbox_create(app, &me, p),
        "support.inbox.update" => inbox_update(app, &me, p),
        "support.inbox.delete" => inbox_delete(app, &me, p),
        "support.contact.list" => contact_list(app, &me, p),
        "support.contact.get" => contact_get(app, &me, p),
        "support.contact.create" => contact_create(app, &me, p),
        "support.contact.update" => contact_update(app, &me, p),
        "support.contact.delete" => contact_delete(app, &me, p),
        "support.conv.list" => conv_list(app, &me, p),
        "support.conv.get" => conv_get(app, &me, p),
        "support.conv.messages" => conv_messages(app, &me, p),
        "support.conv.assign" => conv_assign(app, &me, p),
        "support.conv.status" => conv_status(app, &me, p),
        "support.conv.priority" => conv_priority(app, &me, p),
        "support.conv.labels" => conv_labels(app, &me, p),
        "support.msg.send" => msg_send(app, &me, p),
        "support.audit.list" => audit_list(app, &me, p),
        "support.canned.list" => canned_list(app, &me, p),
        "support.canned.create" => canned_save(app, &me, p, None),
        "support.canned.update" => canned_save(app, &me, p, Some(id_of(p, "canned")?)),
        "support.canned.delete" => canned_delete(app, &me, p),
        "support.conv.read" => conv_read(app, &me, p),
        "support.conv.ask" => consult::ask(app, &me, p),
        "support.report" => report::report(app, &me, p),
        "support.report.export" => report::export(app, &me, p),
        "support.rule.list" => rules::rule_list(app, &me, p),
        "support.rule.create" => rules::rule_save(app, &me, p, None),
        "support.rule.update" => rules::rule_save(app, &me, p, Some(id_of(p, "rule")?)),
        "support.rule.delete" => rules::rule_delete(app, &me, p),
        "support.rule.order" => rules::rule_order(app, &me, p),
        "support.rule.runs" => rules::rule_runs(app, &me, p),
        "support.webhook.list" => hooks::list(app, &me, p),
        "support.webhook.create" => hooks::create(app, &me, p),
        "support.webhook.update" => hooks::update(app, &me, p),
        "support.webhook.delete" => hooks::delete(app, &me, p),
        "support.webhook.test" => hooks::test(app, &me, p),
        "support.webhook.deliveries" => hooks::deliveries(app, &me, p),
        "support.webhook.resend" => hooks::resend(app, &me, p),
        "support.ai.get" => ai::get(app, &me, p),
        "support.ai.set" => ai::set(app, &me, p),
        "support.article.list" => ai::article_list(app, &me, p),
        "support.article.save" => ai::article_save(app, &me, p),
        "support.article.delete" => ai::article_delete(app, &me, p),
        "support.key.list" => rest::key_list(app, &me, p),
        "support.key.create" => rest::key_create(app, &me, p),
        "support.key.delete" => rest::key_delete(app, &me, p),
        _ => more::handle(app, &me, m, p),
    }
}

// ------------------------------------------------------------------ workspaces

fn ws_proto(app: &App, c: &Connection, id: i64, role: Role) -> Result<Value, ApiError> {
    let (name, created, settings): (String, i64, String) =
        c.query_row_cached("SELECT name, created, settings FROM sp_workspaces WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    let settings: Value = serde_json::from_str(&settings).unwrap_or_else(|_| json!({}));
    Ok(json!({"id": id, "name": name, "created": created, "role": role.as_str(), "settings": settings, "ai": ai::on(app, c, id), "suspended": suspended(c, id)?, "over": over_quota(app, c, id)?}))
}

/// More new conversations this month than the server's owner planned for (nothing stops; the
/// admins are told).
fn over_quota(app: &App, c: &Connection, ws: i64) -> rusqlite::Result<bool> {
    let max = quota(app, c, ws, "conversations");
    if max <= 0 {
        return Ok(false);
    }
    let n: i64 = c.query_row_cached("SELECT COUNT(*) FROM sp_conversations WHERE workspace_id = ?1 AND created >= ?2", [ws, more::month_start(now_ms())], |r| r.get(0))?;
    Ok(n > max)
}

fn ws_list(app: &App, me: &AuthUser) -> R {
    let c = app.db.lock().unwrap();
    let mine: Vec<(i64, String)> = c
        .prepare_cached("SELECT workspace_id, role FROM sp_members WHERE user_id = ?1 ORDER BY workspace_id")?
        .query_map([me.id], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut out = Vec::new();
    for (id, role) in mine {
        if let Some(role) = Role::parse(&role) {
            out.push(ws_proto(app, &c, id, role)?);
        }
    }
    let invites: Vec<Value> = c
        .prepare_cached(
            "SELECT w.id, w.name, i.role, (SELECT username FROM users WHERE id = i.invited_by), i.created
             FROM sp_invites i JOIN sp_workspaces w ON w.id = i.workspace_id WHERE i.user_id = ?1 ORDER BY i.created",
        )?
        .query_map([me.id], |r| {
            Ok(json!({"ws": {"id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?}, "role": r.get::<_, String>(2)?,
                      "by": r.get::<_, Option<String>>(3)?, "created": r.get::<_, i64>(4)?}))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(json!({"workspaces": out, "invites": invites}))
}

fn may_create(app: &App, c: &Connection, me: &AuthUser) -> Result<(), ApiError> {
    if app.cfg.support.create == "everyone" {
        let u = db::user_by_id(c, me.id)?.ok_or_else(not_found)?;
        if !u.verified {
            return Err(ApiError::new(code::UNVERIFIED, tx!("error.support_verify_first")));
        }
        let owned: i64 = c.query_row_cached("SELECT COUNT(*) FROM sp_members WHERE user_id = ?1 AND role = 'owner'", [me.id], |r| r.get(0))?;
        if owned >= app.cfg.support.max_owned {
            return Err(ApiError::new(code::TOO_LARGE, tx!("error.support_too_many_owned", max = app.cfg.support.max_owned)));
        }
        return Ok(());
    }
    // Any other value fails closed to "admins".
    if perms::base(c, me.id)? & perms::ADMIN == 0 {
        return Err(ApiError::new(code::FORBIDDEN, tx!("error.support_create_admins")));
    }
    Ok(())
}

fn ws_create(app: &App, me: &AuthUser, p: &Value) -> R {
    let name = name(p, "name")?;
    let c = app.db.lock().unwrap();
    may_create(app, &c, me)?;
    let now = now_ms();
    let tx = c.unchecked_transaction()?;
    tx.execute("INSERT INTO sp_workspaces (name, created_by, created) VALUES (?1, ?2, ?3)", params![name, me.id, now])?;
    let id = tx.last_insert_rowid();
    tx.execute("INSERT INTO sp_members (workspace_id, user_id, role, added) VALUES (?1, ?2, 'owner', ?3)", params![id, me.id, now])?;
    audit(&tx, id, me.id, "ws.create", json!({"name": name}))?;
    tx.commit()?;
    let ws = ws_proto(app, &c, id, Role::Owner)?;
    drop(c);
    app.hub.send_user(me.id, &event("support.ws.updated", json!({"workspace": ws})), None);
    Ok(json!({"workspace": ws}))
}

fn ws_get(app: &App, me: &AuthUser, p: &Value) -> R {
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Viewer)?;
    let mut out = ws_proto(app, &c, ws.id, ws.role)?;
    if ws.role >= Role::Admin {
        let invites: Vec<Value> = c
            .prepare_cached(
                "SELECT u.username, i.role, (SELECT username FROM users WHERE id = i.invited_by), i.created
                 FROM sp_invites i JOIN users u ON u.id = i.user_id WHERE i.workspace_id = ?1 ORDER BY i.created",
            )?
            .query_map([ws.id], |r| {
                Ok(json!({"user": r.get::<_, String>(0)?, "role": r.get::<_, String>(1)?, "by": r.get::<_, Option<String>>(2)?, "created": r.get::<_, i64>(3)?}))
            })?
            .collect::<rusqlite::Result<_>>()?;
        out["invites"] = json!(invites);
    }
    Ok(json!({"workspace": out}))
}

/// Workspace settings known today; anything else is refused (nothing unchecked is stored).
fn settings_patch(cur: &mut serde_json::Map<String, Value>, p: &Value) -> Result<(), ApiError> {
    let Some(s) = p.get("settings") else { return Ok(()) };
    let o = s.as_object().ok_or_else(|| bad(tx!("error.support_bad_field", key = "settings")))?;
    for (k, v) in o {
        match k.as_str() {
            "timezone" => {
                let tz = v.as_str().ok_or_else(|| bad(tx!("error.support_bad_field", key = "timezone")))?;
                if !crate::support_sla::tz_ok(tz) {
                    return Err(bad(tx!("error.support_bad_field", key = "timezone")));
                }
                cur.insert(k.clone(), json!(tz));
            }
            "hours" => {
                let h = crate::support_sla::clean_hours(v).map_err(|k| bad(tx!("error.support_bad_field", key = k)))?;
                cur.insert(k.clone(), h);
            }
            "sla" => {
                let x = crate::support_sla::clean_sla(v).map_err(|k| bad(tx!("error.support_bad_field", key = k)))?;
                cur.insert(k.clone(), x);
            }
            "csat" => {
                let x = csat::clean(v).map_err(|k| bad(tx!("error.support_bad_field", key = k)))?;
                cur.insert(k.clone(), x);
            }
            "fields" => {
                cur.insert(k.clone(), more::clean_fields(v)?);
            }
            // Whoever goes away leaves their open conversations to the team.
            "away_release" => {
                cur.insert(k.clone(), json!(v.as_bool().ok_or_else(|| bad(tx!("error.support_bad_field", key = "away_release")))?));
            }
            // How long resolved conversations are kept (0: for good).
            "keep_days" => {
                let d = v.as_i64().filter(|d| *d == 0 || more::KEEP_DAYS.contains(d)).ok_or_else(|| bad(tx!("error.support_bad_field", key = "keep_days")))?;
                cur.insert(k.clone(), json!(d));
            }
            "lang" => {
                let l = v.as_str().ok_or_else(|| bad(tx!("error.support_bad_field", key = "lang")))?;
                if !matches!(l, "" | "tr" | "en") {
                    return Err(bad(tx!("error.support_bad_field", key = "lang")));
                }
                cur.insert(k.clone(), json!(l));
            }
            _ => return Err(bad(tx!("error.support_bad_field", key = k.as_str()))),
        }
    }
    Ok(())
}

fn ws_update(app: &App, me: &AuthUser, p: &Value) -> R {
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    let new_name = match p.get("name") {
        Some(_) => Some(name(p, "name")?),
        None => None,
    };
    let cur: String = c.query_row_cached("SELECT settings FROM sp_workspaces WHERE id = ?1", [ws.id], |r| r.get(0))?;
    let mut cur = serde_json::from_str::<Value>(&cur).ok().and_then(|v| v.as_object().cloned()).unwrap_or_default();
    settings_patch(&mut cur, p)?;
    let tx = c.unchecked_transaction()?;
    if let Some(n) = &new_name {
        tx.execute("UPDATE sp_workspaces SET name = ?1 WHERE id = ?2", params![n, ws.id])?;
    }
    tx.execute("UPDATE sp_workspaces SET settings = ?1 WHERE id = ?2", params![Value::Object(cur).to_string(), ws.id])?;
    audit(&tx, ws.id, me.id, "ws.update", json!({"name": new_name, "settings": p.get("settings")}))?;
    if p.get("settings").is_some_and(|s| s.get("hours").is_some() || s.get("sla").is_some() || s.get("timezone").is_some()) {
        crate::support_sla::recompute_workspace(&tx, ws.id)?;
    }
    tx.commit()?;
    let members = members_of(&c, ws.id)?;
    let mut out = Vec::new();
    for u in &members {
        if let Some(r) = role_of(&c, ws.id, *u)? {
            out.push((*u, ws_proto(app, &c, ws.id, r)?));
        }
    }
    let mine = ws_proto(app, &c, ws.id, ws.role)?;
    drop(c);
    for (u, w) in out {
        app.hub.send_user(u, &event("support.ws.updated", json!({"workspace": w})), None);
    }
    Ok(json!({"workspace": mine}))
}

/// `support.ws.delete {ws, confirm}`: the owner, typing the workspace's name. Everything in
/// it goes.
fn ws_delete(app: &App, me: &AuthUser, p: &Value) -> R {
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Owner)?;
    let name: String = c.query_row_cached("SELECT name FROM sp_workspaces WHERE id = ?1", [ws.id], |r| r.get(0))?;
    if p.get("confirm").and_then(Value::as_str) != Some(name.as_str()) {
        return Err(bad(tx!("error.support_confirm_name")));
    }
    let members = members_of(&c, ws.id)?;
    c.execute("DELETE FROM sp_workspaces WHERE id = ?1", [ws.id])?;
    drop(c);
    tracing::info!("support: workspace {} deleted by user {}", ws.id, me.id);
    app.hub.send_users(&members, &event("support.ws.removed", json!({"ws": ws.id})), None);
    Ok(json!({}))
}

// ------------------------------------------------------------------ members and invitations

fn member_rows(c: &Connection, ws: i64, only: Option<i64>) -> Result<Vec<Value>, ApiError> {
    let mut st = c.prepare_cached(
        "SELECT u.username, u.display_name, m.role, m.availability, m.added, u.id
         FROM sp_members m JOIN users u ON u.id = m.user_id
         WHERE m.workspace_id = ?1 AND (?2 IS NULL OR m.user_id = ?2) ORDER BY u.uname",
    )?;
    let rows = st
        .query_map(params![ws, only], |r| {
            Ok(json!({"user": r.get::<_, String>(0)?, "display_name": r.get::<_, String>(1)?, "role": r.get::<_, String>(2)?,
                      "availability": r.get::<_, String>(3)?, "added": r.get::<_, i64>(4)?}))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

fn member_list(app: &App, me: &AuthUser, p: &Value) -> R {
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Viewer)?;
    Ok(json!({"members": member_rows(&c, ws.id, None)?}))
}

/// Who may give `role` to someone whose current role is `cur` (None: not yet a member):
/// owners anything; admins only agents and viewers, and only to agents and viewers.
fn may_set(actor: Role, cur: Option<Role>, role: Role) -> bool {
    match actor {
        Role::Owner => true,
        Role::Admin => role <= Role::Agent && cur.is_none_or(|c| c <= Role::Agent),
        _ => false,
    }
}

fn owners(c: &Connection, ws: i64) -> rusqlite::Result<i64> {
    c.query_row_cached("SELECT COUNT(*) FROM sp_members WHERE workspace_id = ?1 AND role = 'owner'", [ws], |r| r.get(0))
}

fn member_event(app: &App, c: &Connection, ws: i64, user: i64) -> Result<(), ApiError> {
    let m = member_rows(c, ws, Some(user))?;
    let to = members_of(c, ws)?;
    if let Some(m) = m.into_iter().next() {
        app.hub.send_users(&to, &event("support.member.updated", json!({"ws": ws, "member": m})), None);
    }
    Ok(())
}

/// `support.member.invite {ws, user, role}`: the person sees the invitation and accepts or
/// declines it; nobody is put in a workspace without saying yes.
fn member_invite(app: &App, me: &AuthUser, p: &Value) -> R {
    let user = p.get("user").and_then(Value::as_str).ok_or_else(|| bad(tx!("error.field_required", key = "user")))?;
    let role = p.get("role").and_then(Value::as_str).and_then(Role::parse).ok_or_else(|| bad(tx!("error.support_bad_field", key = "role")))?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    if !may_set(ws.role, None, role) {
        return Err(role_needed(Role::Owner));
    }
    let u = person(&c, user)?;
    // Someone who has blocked the inviter is not told about the workspace (and the inviter
    // learns nothing more than for a missing name).
    if db::has_blocked(&c, u.id, me.id)? {
        return Err(ApiError::new(code::NOT_FOUND, tx!("error.support_no_such_person", user = user)));
    }
    if role_of(&c, ws.id, u.id)?.is_some() {
        return Err(ApiError::new(code::CONFLICT, tx!("error.support_already_member", user = u.username.as_str())));
    }
    let pending: i64 = c.query_row_cached("SELECT COUNT(*) FROM sp_invites WHERE workspace_id = ?1", [ws.id], |r| r.get(0))?;
    let members: i64 = c.query_row_cached("SELECT COUNT(*) FROM sp_members WHERE workspace_id = ?1", [ws.id], |r| r.get(0))?;
    if pending >= MAX_INVITES || members + pending >= MAX_MEMBERS {
        return Err(ApiError::new(code::TOO_LARGE, tx!("error.support_too_many_invites")));
    }
    if role > Role::Viewer {
        more::room_for_agent(app, &c, ws.id, u.id)?;
    }
    let now = now_ms();
    c.execute(
        "INSERT INTO sp_invites (workspace_id, user_id, role, invited_by, created) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(workspace_id, user_id) DO UPDATE SET role = excluded.role, invited_by = excluded.invited_by, created = excluded.created",
        params![ws.id, u.id, role.as_str(), me.id, now],
    )?;
    audit(&c, ws.id, me.id, "member.invite", json!({"user": u.username, "role": role.as_str()}))?;
    let ws_name: String = c.query_row_cached("SELECT name FROM sp_workspaces WHERE id = ?1", [ws.id], |r| r.get(0))?;
    drop(c);
    app.hub.send_user(
        u.id,
        &event("support.invited", json!({"ws": {"id": ws.id, "name": ws_name}, "role": role.as_str(), "by": me.username, "created": now})),
        None,
    );
    Ok(json!({}))
}

fn invite_answer(app: &App, me: &AuthUser, p: &Value, accept: bool) -> R {
    let ws_id = id_of(p, "ws")?;
    let c = app.db.lock().unwrap();
    let role: Option<String> =
        c.query_row_cached("SELECT role FROM sp_invites WHERE workspace_id = ?1 AND user_id = ?2", params![ws_id, me.id], |r| r.get(0)).optional()?;
    let role = role.and_then(|r| Role::parse(&r)).ok_or_else(not_found)?;
    let tx = c.unchecked_transaction()?;
    tx.execute("DELETE FROM sp_invites WHERE workspace_id = ?1 AND user_id = ?2", params![ws_id, me.id])?;
    if accept {
        tx.execute("INSERT INTO sp_members (workspace_id, user_id, role, added) VALUES (?1, ?2, ?3, ?4)", params![ws_id, me.id, role.as_str(), now_ms()])?;
        audit(&tx, ws_id, me.id, "member.join", json!({"role": role.as_str()}))?;
    }
    tx.commit()?;
    if !accept {
        return Ok(json!({}));
    }
    let ws = ws_proto(app, &c, ws_id, role)?;
    member_event(app, &c, ws_id, me.id)?;
    drop(c);
    app.hub.send_user(me.id, &event("support.ws.updated", json!({"workspace": ws})), None);
    Ok(json!({"workspace": ws}))
}

fn invite_cancel(app: &App, me: &AuthUser, p: &Value) -> R {
    let user = p.get("user").and_then(Value::as_str).ok_or_else(|| bad(tx!("error.field_required", key = "user")))?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    let u = person(&c, user)?;
    let role: Option<String> =
        c.query_row_cached("SELECT role FROM sp_invites WHERE workspace_id = ?1 AND user_id = ?2", params![ws.id, u.id], |r| r.get(0)).optional()?;
    let role = role.and_then(|r| Role::parse(&r)).ok_or_else(not_found)?;
    if !may_set(ws.role, None, role) {
        return Err(role_needed(Role::Owner));
    }
    c.execute("DELETE FROM sp_invites WHERE workspace_id = ?1 AND user_id = ?2", params![ws.id, u.id])?;
    audit(&c, ws.id, me.id, "member.invite_cancel", json!({"user": u.username}))?;
    drop(c);
    app.hub.send_user(u.id, &event("support.invite.cancelled", json!({"ws": ws.id})), None);
    Ok(json!({}))
}

fn member_role(app: &App, me: &AuthUser, p: &Value) -> R {
    let user = p.get("user").and_then(Value::as_str).ok_or_else(|| bad(tx!("error.field_required", key = "user")))?;
    let role = p.get("role").and_then(Value::as_str).and_then(Role::parse).ok_or_else(|| bad(tx!("error.support_bad_field", key = "role")))?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    let u = person(&c, user)?;
    let cur = role_of(&c, ws.id, u.id)?.ok_or_else(not_found)?;
    if !may_set(ws.role, Some(cur), role) {
        return Err(role_needed(Role::Owner));
    }
    if cur == Role::Owner && role != Role::Owner && owners(&c, ws.id)? <= 1 {
        return Err(ApiError::new(code::CONFLICT, tx!("error.support_last_owner")));
    }
    if cur == Role::Viewer && role > Role::Viewer {
        more::room_for_agent(app, &c, ws.id, u.id)?;
    }
    let tx = c.unchecked_transaction()?;
    tx.execute("UPDATE sp_members SET role = ?1 WHERE workspace_id = ?2 AND user_id = ?3", params![role.as_str(), ws.id, u.id])?;
    // A viewer cannot hold conversations.
    if role == Role::Viewer {
        tx.execute("UPDATE sp_conversations SET assignee_id = NULL WHERE workspace_id = ?1 AND assignee_id = ?2", params![ws.id, u.id])?;
    }
    audit(&tx, ws.id, me.id, "member.role", json!({"user": u.username, "from": cur.as_str(), "to": role.as_str()}))?;
    tx.commit()?;
    member_event(app, &c, ws.id, u.id)?;
    let w = ws_proto(app, &c, ws.id, role)?;
    drop(c);
    app.hub.send_user(u.id, &event("support.ws.updated", json!({"workspace": w})), None);
    Ok(json!({}))
}

/// `support.member.remove {ws, user}`: anyone may leave (but not the last owner); owners
/// remove anyone, admins only agents and viewers.
fn member_remove(app: &App, me: &AuthUser, p: &Value) -> R {
    let user = p.get("user").and_then(Value::as_str).ok_or_else(|| bad(tx!("error.field_required", key = "user")))?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Viewer)?;
    let u = person(&c, user)?;
    let cur = role_of(&c, ws.id, u.id)?.ok_or_else(not_found)?;
    let own = u.id == me.id;
    if !own && !(ws.role == Role::Owner || (ws.role == Role::Admin && cur <= Role::Agent)) {
        return Err(role_needed(if ws.role >= Role::Admin { Role::Owner } else { Role::Admin }));
    }
    if cur == Role::Owner && owners(&c, ws.id)? <= 1 {
        return Err(ApiError::new(code::CONFLICT, tx!("error.support_last_owner")));
    }
    let tx = c.unchecked_transaction()?;
    tx.execute("DELETE FROM sp_members WHERE workspace_id = ?1 AND user_id = ?2", params![ws.id, u.id])?;
    audit(&tx, ws.id, me.id, if own { "member.leave" } else { "member.remove" }, json!({"user": u.username}))?;
    tx.commit()?;
    let to = members_of(&c, ws.id)?;
    drop(c);
    app.hub.send_user(u.id, &event("support.ws.removed", json!({"ws": ws.id})), None);
    app.hub.send_users(&to, &event("support.member.removed", json!({"ws": ws.id, "user": u.username})), None);
    Ok(json!({}))
}

fn member_availability(app: &App, me: &AuthUser, p: &Value) -> R {
    let a = p.get("availability").and_then(Value::as_str).filter(|a| matches!(*a, "online" | "busy" | "away"));
    let a = a.ok_or_else(|| bad(tx!("error.support_bad_field", key = "availability")))?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Viewer)?;
    c.execute("UPDATE sp_members SET availability = ?1 WHERE workspace_id = ?2 AND user_id = ?3", params![a, ws.id, me.id])?;
    member_event(app, &c, ws.id, me.id)?;
    drop(c);
    if a == "away" && ws.role >= Role::Agent {
        more::release(app, me, ws.id)?;
    }
    Ok(json!({}))
}

// ------------------------------------------------------------------ teams

fn team_check(c: &Connection, ws: i64, team: i64) -> Result<(), ApiError> {
    c.query_row_cached("SELECT 1 FROM sp_teams WHERE id = ?1 AND workspace_id = ?2", params![team, ws], |_| Ok(())).optional()?.ok_or_else(not_found)
}

fn team_rows(c: &Connection, ws: i64) -> Result<Vec<Value>, ApiError> {
    let teams: Vec<(i64, String)> = c
        .prepare_cached("SELECT id, name FROM sp_teams WHERE workspace_id = ?1 ORDER BY name COLLATE NOCASE")?
        .query_map([ws], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut out = Vec::new();
    for (id, name) in teams {
        let members: Vec<String> = c
            .prepare_cached("SELECT u.username FROM sp_team_members t JOIN users u ON u.id = t.user_id WHERE t.team_id = ?1 ORDER BY u.uname")?
            .query_map([id], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        out.push(json!({"id": id, "name": name, "members": members}));
    }
    Ok(out)
}

fn teams_event(app: &App, c: &Connection, ws: i64) -> Result<Vec<Value>, ApiError> {
    let rows = team_rows(c, ws)?;
    app.hub.send_users(&members_of(c, ws)?, &event("support.teams", json!({"ws": ws, "teams": rows})), None);
    Ok(rows)
}

fn team_list(app: &App, me: &AuthUser, p: &Value) -> R {
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Viewer)?;
    Ok(json!({"teams": team_rows(&c, ws.id)?}))
}

fn team_create(app: &App, me: &AuthUser, p: &Value) -> R {
    let n = name(p, "name")?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    let count: i64 = c.query_row_cached("SELECT COUNT(*) FROM sp_teams WHERE workspace_id = ?1", [ws.id], |r| r.get(0))?;
    if count >= MAX_TEAMS {
        return Err(ApiError::new(code::TOO_LARGE, tx!("error.support_too_many_teams")));
    }
    match c.execute("INSERT INTO sp_teams (workspace_id, name, created) VALUES (?1, ?2, ?3)", params![ws.id, n, now_ms()]) {
        Err(e) if is_constraint(&e) => return Err(ApiError::new(code::CONFLICT, tx!("error.support_name_taken"))),
        r => r?,
    };
    let id = c.last_insert_rowid();
    audit(&c, ws.id, me.id, "team.create", json!({"team": id, "name": n}))?;
    teams_event(app, &c, ws.id)?;
    Ok(json!({"id": id}))
}

fn team_update(app: &App, me: &AuthUser, p: &Value) -> R {
    let team = id_of(p, "team")?;
    let n = name(p, "name")?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    team_check(&c, ws.id, team)?;
    match c.execute("UPDATE sp_teams SET name = ?1 WHERE id = ?2 AND workspace_id = ?3", params![n, team, ws.id]) {
        Err(e) if is_constraint(&e) => return Err(ApiError::new(code::CONFLICT, tx!("error.support_name_taken"))),
        r => r?,
    };
    audit(&c, ws.id, me.id, "team.update", json!({"team": team, "name": n}))?;
    teams_event(app, &c, ws.id)?;
    Ok(json!({}))
}

fn team_delete(app: &App, me: &AuthUser, p: &Value) -> R {
    let team = id_of(p, "team")?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    team_check(&c, ws.id, team)?;
    c.execute("DELETE FROM sp_teams WHERE id = ?1 AND workspace_id = ?2", params![team, ws.id])?;
    audit(&c, ws.id, me.id, "team.delete", json!({"team": team}))?;
    teams_event(app, &c, ws.id)?;
    Ok(json!({}))
}

/// `support.team.members {ws, team, users: [username]}`: the team's whole member list.
fn team_members(app: &App, me: &AuthUser, p: &Value) -> R {
    let team = id_of(p, "team")?;
    let users = p.get("users").and_then(Value::as_array).ok_or_else(|| bad(tx!("error.field_required", key = "users")))?;
    if users.len() as i64 > MAX_MEMBERS {
        return Err(ApiError::new(code::TOO_LARGE, tx!("error.support_too_many_users")));
    }
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    team_check(&c, ws.id, team)?;
    let mut ids = Vec::new();
    for u in users {
        let n = u.as_str().ok_or_else(|| bad(tx!("error.support_bad_field", key = "users")))?;
        let row = person(&c, n)?;
        if role_of(&c, ws.id, row.id)?.is_none() {
            return Err(ApiError::new(code::NOT_FOUND, tx!("error.support_not_member", user = n)));
        }
        ids.push(row.id);
    }
    let tx = c.unchecked_transaction()?;
    tx.execute("DELETE FROM sp_team_members WHERE team_id = ?1", [team])?;
    for u in &ids {
        tx.execute("INSERT OR IGNORE INTO sp_team_members (team_id, user_id) VALUES (?1, ?2)", params![team, u])?;
    }
    audit(&tx, ws.id, me.id, "team.members", json!({"team": team, "count": ids.len()}))?;
    tx.commit()?;
    teams_event(app, &c, ws.id)?;
    Ok(json!({}))
}

// ------------------------------------------------------------------ inboxes

fn inbox_rows(c: &Connection, ws: i64) -> Result<Vec<Value>, ApiError> {
    // `secrets` is never sent: only whether there are any.
    let rows = c
        .prepare_cached("SELECT id, kind, name, team_id, enabled, created, settings, status, secrets IS NOT NULL, templates, restricted FROM sp_inboxes WHERE workspace_id = ?1 ORDER BY id")?
        .query_map([ws], |r| {
            let config: String = r.get(6)?;
            let status: String = r.get(7)?;
            Ok(json!({"id": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?,
                      "team": r.get::<_, Option<i64>>(3)?, "enabled": r.get::<_, bool>(4)?, "created": r.get::<_, i64>(5)?,
                      "config": serde_json::from_str::<Value>(&config).unwrap_or_else(|_| json!({})),
                      "status": serde_json::from_str::<Value>(&status).unwrap_or_else(|_| json!({})),
                      "has_secrets": r.get::<_, bool>(8)?, "restricted": r.get::<_, bool>(10)?,
                      "templates": serde_json::from_str::<Value>(&r.get::<_, String>(9)?).unwrap_or_else(|_| json!([]))}))
        })?
        .collect::<rusqlite::Result<Vec<Value>>>()?;
    let mut rows = rows;
    for r in rows.iter_mut().filter(|r| r["restricted"] == true) {
        r["access"] = more::inbox_access(c, r["id"].as_i64().unwrap_or(0))?;
    }
    Ok(rows)
}

/// A host name or address for a mail server: letters, digits, dots, dashes; no scheme, no
/// port, no path. (Whether it leads into the server's own network is checked by magnup-omni
/// when it connects.)
fn host_ok(h: &str) -> bool {
    !h.is_empty() && h.len() <= 253 && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') && !h.starts_with('-') && !h.starts_with('.')
}

/// Checks a kind's public settings (`config`) and secrets against what that kind takes.
/// Anything not listed is refused, so nothing unchecked is stored. `secrets` may be partial
/// on an update (`merge` with the current ones).
fn inbox_config(kind: &str, config: Option<&Value>, secrets: Option<&Value>) -> Result<(Value, Option<Value>), ApiError> {
    let bad_cfg = |k: &str| bad(tx!("error.support_bad_field", key = k));
    let empty = serde_json::Map::new();
    let cfg = match config {
        None => &empty,
        Some(v) => v.as_object().ok_or_else(|| bad_cfg("config"))?,
    };
    let sec = match secrets {
        None => None,
        Some(v) => Some(v.as_object().ok_or_else(|| bad_cfg("secrets"))?),
    };
    let only = |o: &serde_json::Map<String, Value>, allowed: &[&str], what: &str| -> Result<(), ApiError> {
        match o.keys().find(|k| !allowed.contains(&k.as_str())) {
            Some(k) => Err(bad(tx!("error.support_bad_field", key = format!("{what}.{k}")))),
            None => Ok(()),
        }
    };
    let text = |o: &serde_json::Map<String, Value>, k: &str, max: usize| -> Result<Option<String>, ApiError> {
        match o.get(k) {
            None => Ok(None),
            Some(v) => {
                let s = v.as_str().ok_or_else(|| bad_cfg(k))?.trim();
                if s.chars().count() > max || s.chars().any(char::is_control) {
                    return Err(bad_cfg(k));
                }
                Ok(Some(s.to_string()))
            }
        }
    };
    match kind {
        "api" => {
            only(cfg, &[], "config")?;
            if sec.is_some_and(|s| !s.is_empty()) {
                return Err(bad_cfg("secrets"));
            }
            Ok((json!({}), None))
        }
        "telegram" => {
            only(cfg, &[], "config")?;
            let Some(sec) = sec else { return Ok((json!({}), None)) };
            only(sec, &["token"], "secrets")?;
            if let Some(t) = text(sec, "token", 100)? {
                // BotFather's form: <digits>:<35 or so of [A-Za-z0-9_-]>
                let ok = t.split_once(':').is_some_and(|(id, rest)| {
                    !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()) && rest.len() >= 30 && rest.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                });
                if !ok {
                    return Err(bad(tx!("error.support_bad_token")));
                }
                return Ok((json!({}), Some(json!({"token": t}))));
            }
            Ok((json!({}), Some(json!({}))))
        }
        "email" => {
            only(cfg, &["address"], "config")?;
            let address = text(cfg, "address", 254)?.unwrap_or_default();
            if !address.is_empty() && !util::valid_email(&address) {
                return Err(bad(tx!("error.support_bad_email")));
            }
            let cfg_out = json!({"address": address});
            let Some(sec) = sec else { return Ok((cfg_out, None)) };
            only(sec, &["imap_host", "imap_port", "imap_user", "imap_pass", "smtp_host", "smtp_port", "smtp_user", "smtp_pass"], "secrets")?;
            let mut out = serde_json::Map::new();
            for k in ["imap_host", "smtp_host"] {
                if let Some(h) = text(sec, k, 253)? {
                    if !host_ok(&h) {
                        return Err(bad_cfg(k));
                    }
                    out.insert(k.into(), json!(h.to_ascii_lowercase()));
                }
            }
            for k in ["imap_port", "smtp_port"] {
                if let Some(v) = sec.get(k) {
                    let n = v.as_u64().filter(|n| (1..=65535).contains(n)).ok_or_else(|| bad_cfg(k))?;
                    out.insert(k.into(), json!(n));
                }
            }
            for k in ["imap_user", "smtp_user"] {
                if let Some(u) = text(sec, k, 254)? {
                    out.insert(k.into(), json!(u));
                }
            }
            for k in ["imap_pass", "smtp_pass"] {
                if let Some(v) = sec.get(k) {
                    // Passwords keep their spaces; only control characters and length are checked.
                    let p = v.as_str().filter(|p| p.chars().count() <= 512 && !p.chars().any(char::is_control)).ok_or_else(|| bad_cfg(k))?;
                    out.insert(k.into(), json!(p));
                }
            }
            Ok((cfg_out, Some(Value::Object(out))))
        }
        "whatsapp" | "messenger" | "instagram" => {
            let id_key = match kind {
                "whatsapp" => "phone_number_id",
                "messenger" => "page_id",
                _ => "ig_id",
            };
            // WhatsApp also takes the business account's id, to read its templates.
            let allowed: &[&str] = if kind == "whatsapp" { &[id_key, "waba_id"] } else { &[id_key] };
            only(cfg, allowed, "config")?;
            let mut cfg_out = serde_json::Map::new();
            for k in allowed {
                let v = text(cfg, k, 32)?.unwrap_or_default();
                if !v.is_empty() && !v.chars().all(|c| c.is_ascii_digit()) {
                    return Err(bad_cfg(k));
                }
                if !v.is_empty() {
                    cfg_out.insert((*k).into(), json!(v));
                }
            }
            let cfg_out = Value::Object(cfg_out);
            let Some(sec) = sec else { return Ok((cfg_out, None)) };
            let token_key = if kind == "messenger" { "page_token" } else { "access_token" };
            only(sec, &[token_key, "app_secret"], "secrets")?;
            let mut out = serde_json::Map::new();
            if let Some(t) = text(sec, token_key, 1024)? {
                if t.chars().any(|c| c.is_whitespace()) {
                    return Err(bad_cfg(token_key));
                }
                out.insert(token_key.into(), json!(t));
            }
            if let Some(a) = text(sec, "app_secret", 128)? {
                if !a.chars().all(|c| c.is_ascii_alphanumeric()) {
                    return Err(bad_cfg("app_secret"));
                }
                out.insert("app_secret".into(), json!(a));
            }
            Ok((cfg_out, Some(Value::Object(out))))
        }
        "widget" => {
            only(cfg, &["origins", "color", "greeting", "position", "branding", "calls", "form", "articles", "reply_time", "logo"], "config")?;
            if sec.is_some_and(|s| !s.is_empty()) {
                return Err(bad_cfg("secrets"));
            }
            let mut origins = Vec::new();
            if let Some(v) = cfg.get("origins") {
                let list = v.as_array().filter(|l| l.len() <= crate::widget::MAX_ORIGINS).ok_or_else(|| bad_cfg("origins"))?;
                for o in list {
                    let o = o.as_str().and_then(crate::widget::origin).ok_or_else(|| bad(tx!("error.support_bad_origin")))?;
                    if !origins.contains(&o) {
                        origins.push(o);
                    }
                }
            }
            let color = text(cfg, "color", 7)?.unwrap_or_else(|| "#5B5BD6".into());
            if color.len() != 7 || !color.starts_with('#') || !color[1..].chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(bad_cfg("color"));
            }
            let greeting = text(cfg, "greeting", 200)?.unwrap_or_default();
            let position = text(cfg, "position", 5)?.unwrap_or_else(|| "right".into());
            if position != "right" && position != "left" {
                return Err(bad_cfg("position"));
            }
            let branding = match cfg.get("branding") {
                None => true,
                Some(v) => v.as_bool().ok_or_else(|| bad_cfg("branding"))?,
            };
            // Sound and video from the site (K3e): off until the workspace wants it.
            let calls = match cfg.get("calls") {
                None => false,
                Some(v) => v.as_bool().ok_or_else(|| bad_cfg("calls"))?,
            };
            // Name and e-mail before the first message.
            let form = text(cfg, "form", 8)?.unwrap_or_else(|| "off".into());
            if !matches!(form.as_str(), "off" | "optional" | "required") {
                return Err(bad_cfg("form"));
            }
            let yes = |k: &str, by: bool| match cfg.get(k) {
                None => Ok(by),
                Some(v) => v.as_bool().ok_or_else(|| bad_cfg(k)),
            };
            let (articles, reply_time) = (yes("articles", false)?, yes("reply_time", true)?);
            // A small picture kept in the settings themselves: the site loads nothing from
            // anywhere else. Its beginning must be what it says it is.
            let logo = text(cfg, "logo", 40_000)?.unwrap_or_default();
            if !logo.is_empty() && !crate::widget::logo_ok(&logo) {
                return Err(bad_cfg("logo"));
            }
            Ok((json!({"origins": origins, "color": color, "greeting": greeting, "position": position, "branding": branding, "calls": calls,
                       "form": form, "articles": articles, "reply_time": reply_time, "logo": logo}), None))
        }
        _ => Err(bad_cfg("kind")),
    }
}

/// The secrets an inbox needs before magnup-omni can run it.
fn secrets_complete(kind: &str, s: &Value) -> bool {
    let has = |k: &str| s.get(k).is_some_and(|v| v.as_str().is_some_and(|t| !t.is_empty()) || v.is_u64());
    match kind {
        "telegram" => has("token"),
        "email" => ["imap_host", "imap_port", "imap_user", "imap_pass", "smtp_host", "smtp_port", "smtp_user", "smtp_pass"].iter().all(|k| has(k)),
        "whatsapp" | "instagram" => has("access_token") && has("app_secret"),
        "messenger" => has("page_token") && has("app_secret"),
        _ => true,
    }
}

fn support_key(app: &App) -> Result<[u8; 32], ApiError> {
    crate::support_secrets::key(&app.cfg.data_dir).map_err(|e| {
        tracing::error!("support.key: {e}");
        ApiError::new(code::INTERNAL, tx!("error.internal"))
    })
}

/// The inbox's secrets, opened (None when it has none).
pub fn inbox_secrets(app: &App, c: &Connection, inbox: i64) -> Result<Option<Value>, ApiError> {
    let sealed: Option<String> = c.query_row_cached("SELECT secrets FROM sp_inboxes WHERE id = ?1", [inbox], |r| r.get(0)).optional()?.flatten();
    let Some(sealed) = sealed else { return Ok(None) };
    let key = support_key(app)?;
    Ok(crate::support_secrets::open(&key, inbox, &sealed))
}

/// The workspace's members get the inbox list again (magnup-omni reported a change).
pub fn inboxes_changed(app: &App, c: &Connection, ws: i64) -> Result<(), ApiError> {
    inboxes_event(app, c, ws)
}

/// A reply's delivery changed (magnup-omni): the members see the new state.
pub fn message_changed(app: &App, c: &Connection, ws: i64, id: i64) -> Result<(), ApiError> {
    let msg = msg_row(c, ws, id)?;
    app.hub.send_users(&seers_of(c, ws, msg["conversation"].as_i64().unwrap_or(0))?, &event("support.msg.updated", json!({"ws": ws, "message": msg})), None);
    Ok(())
}

/// The inbox list as one member gets it: without channels they do not see; who else sees a
/// channel is admins' business.
fn inboxes_for(c: &Connection, ws: i64, user: i64, mut rows: Vec<Value>) -> Result<Vec<Value>, ApiError> {
    let h = hidden(c, ws, user)?;
    rows.retain(|r| !h.contains(&r["id"].as_i64().unwrap_or(0)));
    if role_of(c, ws, user)?.is_none_or(|r| r < Role::Admin) {
        for r in &mut rows {
            r.as_object_mut().unwrap().remove("access");
        }
    }
    Ok(rows)
}

fn inboxes_event(app: &App, c: &Connection, ws: i64) -> Result<(), ApiError> {
    let rows = inbox_rows(c, ws)?;
    for u in members_of(c, ws)? {
        app.hub.send_user(u, &event("support.inboxes", json!({"ws": ws, "inboxes": inboxes_for(c, ws, u, rows.clone())?})), None);
    }
    Ok(())
}

fn inbox_check(c: &Connection, ws: i64, inbox: i64) -> Result<String, ApiError> {
    c.query_row_cached("SELECT name FROM sp_inboxes WHERE id = ?1 AND workspace_id = ?2", params![inbox, ws], |r| r.get(0)).optional()?.ok_or_else(not_found)
}

/// `team` in a request: absent (no change), null (none) or a team of this workspace.
fn team_param(c: &Connection, ws: i64, p: &Value) -> Result<Option<Option<i64>>, ApiError> {
    match p.get("team") {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(None)),
        Some(v) => {
            let t = v.as_i64().ok_or_else(|| bad(tx!("error.support_bad_field", key = "team")))?;
            team_check(c, ws, t)?;
            Ok(Some(Some(t)))
        }
    }
}

fn inbox_list(app: &App, me: &AuthUser, p: &Value) -> R {
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Viewer)?;
    Ok(json!({"inboxes": inboxes_for(&c, ws.id, me.id, inbox_rows(&c, ws.id)?)?}))
}

fn inbox_create(app: &App, me: &AuthUser, p: &Value) -> R {
    let kind = p.get("kind").and_then(Value::as_str).filter(|k| INBOX_KINDS.contains(k));
    let kind = kind.ok_or_else(|| bad(tx!("error.support_bad_field", key = "kind")))?;
    let n = name(p, "name")?;
    let (config, secrets) = inbox_config(kind, p.get("config"), p.get("secrets"))?;
    if CONNECTOR_KINDS.contains(&kind) && !secrets.as_ref().is_some_and(|s| secrets_complete(kind, s)) {
        return Err(bad(tx!("error.support_secrets_needed")));
    }
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    let team = team_param(&c, ws.id, p)?.flatten();
    let count: i64 = c.query_row_cached("SELECT COUNT(*) FROM sp_inboxes WHERE workspace_id = ?1", [ws.id], |r| r.get(0))?;
    if count >= MAX_INBOXES {
        return Err(ApiError::new(code::TOO_LARGE, tx!("error.support_too_many_inboxes")));
    }
    let max = quota(app, &c, ws.id, "inboxes");
    if max > 0 && count >= max {
        return Err(more::over("inboxes", max));
    }
    let key = if secrets.is_some() { Some(support_key(app)?) } else { None };
    let tx = c.unchecked_transaction()?;
    // A widget's key is the server's to make (random, never chosen by the caller).
    let mut config = config;
    if kind == "widget" {
        config["key"] = json!(crate::widget::new_key());
    }
    // Meta's: the webhook address's key and the token Meta echoes on subscribing.
    if crate::meta_hooks::KINDS.contains(&kind) {
        if config.get(match kind { "whatsapp" => "phone_number_id", "messenger" => "page_id", _ => "ig_id" }).is_none() {
            return Err(bad(tx!("error.support_bad_field", key = "config")));
        }
        config["hook_key"] = json!(crate::widget::new_key());
        config["verify_token"] = json!(crate::widget::new_key());
    }
    tx.execute(
        "INSERT INTO sp_inboxes (workspace_id, kind, name, team_id, settings, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![ws.id, kind, n, team, config.to_string(), now_ms()],
    )?;
    let id = tx.last_insert_rowid();
    if let (Some(k), Some(sec)) = (&key, &secrets) {
        tx.execute("UPDATE sp_inboxes SET secrets = ?1 WHERE id = ?2", params![crate::support_secrets::seal(k, id, sec), id])?;
    }
    // The audit log names what changed, never a secret's value.
    audit(&tx, ws.id, me.id, "inbox.create", json!({"inbox": id, "kind": kind, "name": n}))?;
    tx.commit()?;
    inboxes_event(app, &c, ws.id)?;
    Ok(json!({"id": id}))
}

fn inbox_update(app: &App, me: &AuthUser, p: &Value) -> R {
    let inbox = id_of(p, "inbox")?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    inbox_check(&c, ws.id, inbox)?;
    let kind: String = c.query_row_cached("SELECT kind FROM sp_inboxes WHERE id = ?1", [inbox], |r| r.get(0))?;
    let n = match p.get("name") {
        Some(_) => Some(name(p, "name")?),
        None => None,
    };
    let team = team_param(&c, ws.id, p)?;
    let enabled = match p.get("enabled") {
        None => None,
        Some(v) => Some(v.as_bool().ok_or_else(|| bad(tx!("error.support_bad_field", key = "enabled")))?),
    };
    let (config, new_secrets) = inbox_config(&kind, p.get("config"), p.get("secrets"))?;
    // New secrets are merged into the current ones (a password can be changed alone).
    let secrets = match new_secrets {
        Some(Value::Object(new)) if !new.is_empty() => {
            let mut cur = inbox_secrets(app, &c, inbox)?.and_then(|v| v.as_object().cloned()).unwrap_or_default();
            let changed: Vec<String> = new.keys().cloned().collect();
            cur.extend(new);
            Some((Value::Object(cur), changed))
        }
        _ => None,
    };
    let key = if secrets.is_some() { Some(support_key(app)?) } else { None };
    let tx = c.unchecked_transaction()?;
    if let Some(n) = &n {
        tx.execute("UPDATE sp_inboxes SET name = ?1 WHERE id = ?2 AND workspace_id = ?3", params![n, inbox, ws.id])?;
    }
    if let Some(t) = team {
        tx.execute("UPDATE sp_inboxes SET team_id = ?1 WHERE id = ?2 AND workspace_id = ?3", params![t, inbox, ws.id])?;
    }
    if let Some(e) = enabled {
        tx.execute("UPDATE sp_inboxes SET enabled = ?1 WHERE id = ?2 AND workspace_id = ?3", params![e, inbox, ws.id])?;
    }
    if p.get("config").is_some() {
        // Only the settings given change (checked above); the rest, and a widget's key, stay.
        let old: String = tx.query_row("SELECT settings FROM sp_inboxes WHERE id = ?1", [inbox], |r| r.get(0))?;
        let mut merged = serde_json::from_str::<Value>(&old).ok().and_then(|v| v.as_object().cloned()).unwrap_or_default();
        if let (Some(given), Some(checked)) = (p.get("config").and_then(Value::as_object), config.as_object()) {
            for k in given.keys() {
                if let Some(v) = checked.get(k) {
                    merged.insert(k.clone(), v.clone());
                }
            }
        }
        let config = Value::Object(merged);
        tx.execute("UPDATE sp_inboxes SET settings = ?1 WHERE id = ?2 AND workspace_id = ?3", params![config.to_string(), inbox, ws.id])?;
    }
    if let (Some(k), Some((sec, _))) = (&key, &secrets) {
        tx.execute("UPDATE sp_inboxes SET secrets = ?1, status = '{}' WHERE id = ?2 AND workspace_id = ?3", params![crate::support_secrets::seal(k, inbox, sec), inbox, ws.id])?;
    }
    let changed_secrets = secrets.as_ref().map(|(_, k)| k.clone());
    audit(&tx, ws.id, me.id, "inbox.update", json!({"inbox": inbox, "name": n, "team": team, "enabled": enabled, "secrets_changed": changed_secrets}))?;
    tx.commit()?;
    inboxes_event(app, &c, ws.id)?;
    Ok(json!({}))
}

/// `support.inbox.delete {ws, inbox, confirm}`: owners only, typing the inbox's name, since
/// its conversations go with it.
fn inbox_delete(app: &App, me: &AuthUser, p: &Value) -> R {
    let inbox = id_of(p, "inbox")?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Owner)?;
    let n = inbox_check(&c, ws.id, inbox)?;
    if p.get("confirm").and_then(Value::as_str) != Some(n.as_str()) {
        return Err(bad(tx!("error.support_confirm_name")));
    }
    c.execute("DELETE FROM sp_inboxes WHERE id = ?1 AND workspace_id = ?2", params![inbox, ws.id])?;
    audit(&c, ws.id, me.id, "inbox.delete", json!({"inbox": inbox, "name": n}))?;
    inboxes_event(app, &c, ws.id)?;
    Ok(json!({}))
}

// ------------------------------------------------------------------ contacts

const CONTACT_COLS: &str = "id, name, email, phone, lang, attrs, blocked, created, updated, verified";

fn contact_from(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    let attrs: String = r.get(5)?;
    Ok(json!({"id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "email": r.get::<_, String>(2)?, "phone": r.get::<_, String>(3)?,
              "lang": r.get::<_, String>(4)?, "attrs": serde_json::from_str::<Value>(&attrs).unwrap_or_else(|_| json!({})),
              "blocked": r.get::<_, bool>(6)?, "created": r.get::<_, i64>(7)?, "updated": r.get::<_, i64>(8)?, "verified": r.get::<_, bool>(9)?}))
}

fn contact_row(c: &Connection, ws: i64, id: i64) -> Result<Value, ApiError> {
    c.query_row_cached(&format!("SELECT {CONTACT_COLS} FROM sp_contacts WHERE id = ?1 AND workspace_id = ?2"), params![id, ws], contact_from)
        .optional()?
        .ok_or_else(not_found)
}

/// `%`, `_` and the escape character itself taken literally in a LIKE pattern.
fn like(q: &str) -> String {
    let mut s = String::from("%");
    for ch in q.chars() {
        if matches!(ch, '%' | '_' | '\\') {
            s.push('\\');
        }
        s.push(ch);
    }
    s.push('%');
    s
}

/// `support.contact.list {ws, q?, before?: [updated, id]}`: most recently active first.
fn contact_list(app: &App, me: &AuthUser, p: &Value) -> R {
    let q = line(p, "q", 100)?.filter(|q| !q.is_empty());
    let (bu, bi) = cursor(p)?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Viewer)?;
    let pat = q.as_deref().map(like);
    let h = hidden(&c, ws.id, me.id)?;
    let seen = if h.is_empty() { "1".to_string() } else { contact_filter(&h, "sp_contacts.id") };
    let mut st = c.prepare_cached(&format!(
        "SELECT {CONTACT_COLS} FROM sp_contacts WHERE workspace_id = ?1
         AND (?2 IS NULL OR name LIKE ?2 ESCAPE '\\' OR email LIKE ?2 ESCAPE '\\' OR phone LIKE ?2 ESCAPE '\\')
         AND (updated < ?3 OR (updated = ?3 AND id < ?4)) AND {seen}
         ORDER BY updated DESC, id DESC LIMIT ?5"
    ))?;
    let rows: Vec<Value> = st.query_map(params![ws.id, pat, bu, bi, PAGE + 1], contact_from)?.collect::<rusqlite::Result<_>>()?;
    let more = rows.len() as i64 > PAGE;
    Ok(json!({"contacts": rows.into_iter().take(PAGE as usize).collect::<Vec<_>>(), "more": more}))
}

/// A `before: [time, id]` cursor; absent: from the newest.
fn cursor(p: &Value) -> Result<(i64, i64), ApiError> {
    match p.get("before") {
        None | Some(Value::Null) => Ok((i64::MAX, i64::MAX)),
        Some(v) => {
            let a = v.as_array().filter(|a| a.len() == 2).ok_or_else(|| bad(tx!("error.support_bad_field", key = "before")))?;
            let t = a[0].as_i64().ok_or_else(|| bad(tx!("error.support_bad_field", key = "before")))?;
            let i = a[1].as_i64().ok_or_else(|| bad(tx!("error.support_bad_field", key = "before")))?;
            Ok((t, i))
        }
    }
}

fn contact_get(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = id_of(p, "contact")?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Viewer)?;
    let mut out = contact_for(&c, &ws, id)?;
    let h = id_list(&hidden(&c, ws.id, me.id)?);
    let ids: Vec<Value> = c
        .prepare(&format!("SELECT inbox_id, external_id FROM sp_contact_ids WHERE contact_id = ?1 AND workspace_id = ?2 AND inbox_id NOT IN {h} ORDER BY id"))?
        .query_map(params![id, ws.id], |r| Ok(json!({"inbox": r.get::<_, i64>(0)?, "external_id": r.get::<_, String>(1)?})))?
        .collect::<rusqlite::Result<_>>()?;
    let convs: Vec<i64> = c
        .prepare(&format!("SELECT id FROM sp_conversations WHERE contact_id = ?1 AND workspace_id = ?2 AND inbox_id NOT IN {h} ORDER BY updated DESC LIMIT 20"))?
        .query_map(params![id, ws.id], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    // Their conversations as the list shows them, newest first.
    let mut history = Vec::new();
    for v in &convs {
        history.push(conv_row(&c, ws.id, *v)?);
    }
    out["identities"] = json!(ids);
    out["conversations"] = json!(convs);
    out["history"] = json!(history);
    Ok(json!({"contact": out}))
}

fn contact_create(app: &App, me: &AuthUser, p: &Value) -> R {
    let n = line(p, "name", MAX_NAME)?.unwrap_or_default();
    let e = email(p)?.unwrap_or_default();
    let ph = phone(p)?.unwrap_or_default();
    let l = lang(p)?.unwrap_or_default();
    let a = attrs(p)?.unwrap_or_else(|| "{}".into());
    if n.is_empty() && e.is_empty() && ph.is_empty() {
        return Err(bad(tx!("error.support_contact_empty")));
    }
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Agent)?;
    let now = now_ms();
    c.execute(
        "INSERT INTO sp_contacts (workspace_id, name, email, phone, lang, attrs, created, updated) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
        params![ws.id, n, e, ph, l, a, now],
    )?;
    let id = c.last_insert_rowid();
    Ok(json!({"contact": contact_row(&c, ws.id, id)?}))
}

fn contact_update(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = id_of(p, "contact")?;
    let n = line(p, "name", MAX_NAME)?;
    let e = email(p)?;
    let ph = phone(p)?;
    let l = lang(p)?;
    let a = attrs(p)?;
    let blocked = match p.get("blocked") {
        None => None,
        Some(v) => Some(v.as_bool().ok_or_else(|| bad(tx!("error.support_bad_field", key = "blocked")))?),
    };
    let c = app.db.lock().unwrap();
    // Blocking a customer is an admin's decision; the rest any agent may correct.
    let ws = access(&c, me.id, p, if blocked.is_some() { Role::Admin } else { Role::Agent })?;
    contact_for(&c, &ws, id)?;
    let tx = c.unchecked_transaction()?;
    let set = |col: &str, v: &dyn ToSql| -> rusqlite::Result<usize> {
        tx.execute(&format!("UPDATE sp_contacts SET {col} = ?1 WHERE id = ?2 AND workspace_id = ?3"), params![v, id, ws.id])
    };
    if let Some(v) = &n {
        set("name", v)?;
    }
    if let Some(v) = &e {
        set("email", v)?;
    }
    if let Some(v) = &ph {
        set("phone", v)?;
    }
    if let Some(v) = &l {
        set("lang", v)?;
    }
    if let Some(v) = &a {
        more::fields_fit(&tx, ws.id, "contact", v)?;
        set("attrs", v)?;
    }
    if let Some(v) = &blocked {
        set("blocked", v)?;
    }
    set("updated", &now_ms())?;
    let after = contact_row(&tx, ws.id, id)?;
    if after["name"] == "" && after["email"] == "" && after["phone"] == "" {
        return Err(bad(tx!("error.support_contact_empty")));
    }
    if let Some(b) = blocked {
        audit(&tx, ws.id, me.id, if b { "contact.block" } else { "contact.unblock" }, json!({"contact": id}))?;
    }
    tx.commit()?;
    contact_event(app, &c, ws.id, &after)?;
    Ok(json!({"contact": after}))
}

/// `support.contact.delete {ws, contact}`: the customer and all their conversations (their
/// right to be forgotten). Admins.
fn contact_delete(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = id_of(p, "contact")?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    contact_row(&c, ws.id, id)?;
    let convs: Vec<i64> = c
        .prepare_cached("SELECT id FROM sp_conversations WHERE contact_id = ?1 AND workspace_id = ?2")?
        .query_map(params![id, ws.id], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    c.execute("DELETE FROM sp_contacts WHERE id = ?1 AND workspace_id = ?2", params![id, ws.id])?;
    audit(&c, ws.id, me.id, "contact.delete", json!({"contact": id, "conversations": convs.len()}))?;
    let to = members_of(&c, ws.id)?;
    drop(c);
    app.hub.send_users(&to, &event("support.contact.removed", json!({"ws": ws.id, "contact": id, "conversations": convs})), None);
    Ok(json!({}))
}

// ------------------------------------------------------------------ conversations

const CONV_COLS: &str = "v.id, v.inbox_id, v.contact_id, v.status, v.priority, v.assignee_id, v.team_id, v.subject, v.snooze_until, \
     v.created, v.updated, v.last_incoming, v.first_reply_at, v.resolved_at, k.name, k.email, k.phone, \
     v.sla_first_due, v.sla_next_due, v.sla_resolve_due, v.sla_breached, \
     (SELECT rating FROM sp_csat WHERE conversation_id = v.id), v.bot, v.attrs, v.seen_by_customer, k.verified";

fn conv_from(c: &Connection, r: &rusqlite::Row) -> Result<Value, ApiError> {
    let id: i64 = r.get(0)?;
    let labels: Vec<String> = c
        .prepare_cached("SELECT label FROM sp_conv_labels WHERE conversation_id = ?1 ORDER BY label")?
        .query_map([id], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    // The list's preview: the latest message to or from the customer (never a note).
    let last: Value = c
        .query_row_cached(
            "SELECT kind, body, created, id FROM sp_messages WHERE conversation_id = ?1 AND kind IN ('in', 'out') ORDER BY id DESC LIMIT 1",
            [id],
            |r| {
                let mut text: String = r.get(1)?;
                if text.is_empty() {
                    text = crate::support_files::title(c, r.get(3)?)?.unwrap_or_default();
                }
                Ok(json!({"kind": r.get::<_, String>(0)?, "text": text.chars().take(140).collect::<String>(), "created": r.get::<_, i64>(2)?}))
            },
        )
        .optional()?
        .unwrap_or(Value::Null);
    Ok(json!({
        "id": id, "inbox": r.get::<_, i64>(1)?, "last": last,
        "contact": {"id": r.get::<_, i64>(2)?, "name": r.get::<_, String>(14)?, "email": r.get::<_, String>(15)?, "phone": r.get::<_, String>(16)?, "verified": r.get::<_, bool>(25)?},
        "status": r.get::<_, String>(3)?, "priority": r.get::<_, String>(4)?,
        "assignee": username(c, r.get(5)?)?, "team": r.get::<_, Option<i64>>(6)?, "subject": r.get::<_, String>(7)?,
        "snooze_until": r.get::<_, Option<i64>>(8)?, "created": r.get::<_, i64>(9)?, "updated": r.get::<_, i64>(10)?,
        "last_incoming": r.get::<_, Option<i64>>(11)?, "first_reply_at": r.get::<_, Option<i64>>(12)?,
        "resolved_at": r.get::<_, Option<i64>>(13)?, "labels": labels,
        "sla": {"first_due": r.get::<_, Option<i64>>(17)?, "next_due": r.get::<_, Option<i64>>(18)?,
                "resolve_due": r.get::<_, Option<i64>>(19)?, "breached": r.get::<_, i64>(20)?},
        "csat": r.get::<_, Option<i64>>(21)?, "bot": r.get::<_, Option<String>>(22)?,
        "attrs": serde_json::from_str::<Value>(&r.get::<_, String>(23)?).unwrap_or_else(|_| json!({})), "seen": r.get::<_, i64>(24)?,
    }))
}

fn conv_row(c: &Connection, ws: i64, id: i64) -> Result<Value, ApiError> {
    let mut st = c.prepare_cached(&format!(
        "SELECT {CONV_COLS} FROM sp_conversations v JOIN sp_contacts k ON k.id = v.contact_id WHERE v.id = ?1 AND v.workspace_id = ?2"
    ))?;
    let mut rows = st.query(params![id, ws])?;
    let r = rows.next()?.ok_or_else(not_found)?;
    conv_from(c, r)
}

/// The members who see a conversation.
fn seers_of(c: &Connection, ws: i64, conv: i64) -> rusqlite::Result<Vec<i64>> {
    let inbox: Option<i64> = c.query_row_cached("SELECT inbox_id FROM sp_conversations WHERE id = ?1 AND workspace_id = ?2", params![conv, ws], |r| r.get(0)).optional()?;
    inbox.map(|i| seers(c, ws, i)).unwrap_or_else(|| Ok(vec![]))
}

fn conv_event(app: &App, c: &Connection, ws: i64, conv: &Value) -> Result<(), ApiError> {
    app.hub.send_users(&seers(c, ws, conv["inbox"].as_i64().unwrap_or(0))?, &event("support.conv.updated", json!({"ws": ws, "conversation": conv})), None);
    Ok(())
}

/// `support.conv.list {ws, status?, assignee?, team?, inbox?, label?, priority?, mentioned?, q?,
/// before?: [updated, id]}`. `status`: open (default), pending, snoozed, resolved or all.
/// `assignee`: me, none or a username. `mentioned`: notes in it name the caller. `q` finds words of the messages and notes, the
/// subject, the customer's name, e-mail or phone, or `#id`; a found conversation has `hit`, the
/// line that matched.
fn conv_list(app: &App, me: &AuthUser, p: &Value) -> R {
    let status = p.get("status").and_then(Value::as_str).unwrap_or("open");
    if !matches!(status, "open" | "pending" | "snoozed" | "resolved" | "all") {
        return Err(bad(tx!("error.support_bad_field", key = "status")));
    }
    let (bu, bi) = cursor(p)?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Viewer)?;
    let mut sql = format!("SELECT {CONV_COLS} FROM sp_conversations v JOIN sp_contacts k ON k.id = v.contact_id WHERE v.workspace_id = ?");
    let mut args: Vec<Box<dyn ToSql>> = vec![Box::new(ws.id)];
    if status != "all" {
        sql.push_str(" AND v.status = ?");
        args.push(Box::new(status.to_string()));
    }
    match p.get("assignee").and_then(Value::as_str) {
        None => {}
        Some("me") => {
            sql.push_str(" AND v.assignee_id = ?");
            args.push(Box::new(me.id));
        }
        Some("none") => sql.push_str(" AND v.assignee_id IS NULL"),
        Some(u) => {
            let id = db::user_by_name(&c, u)?.map(|u| u.id).unwrap_or(-1);
            sql.push_str(" AND v.assignee_id = ?");
            args.push(Box::new(id));
        }
    }
    if let Some(t) = p.get("team").and_then(Value::as_i64) {
        sql.push_str(" AND v.team_id = ?");
        args.push(Box::new(t));
    }
    if let Some(i) = p.get("inbox").and_then(Value::as_i64) {
        sql.push_str(" AND v.inbox_id = ?");
        args.push(Box::new(i));
    }
    if let Some(l) = p.get("label").and_then(Value::as_str) {
        sql.push_str(" AND EXISTS (SELECT 1 FROM sp_conv_labels WHERE conversation_id = v.id AND label = ?)");
        args.push(Box::new(label(l)?));
    }
    if let Some(x) = p.get("priority").and_then(Value::as_str) {
        sql.push_str(" AND v.priority = ?");
        args.push(Box::new(x.to_string()));
    }
    if p.get("mentioned") == Some(&Value::Bool(true)) {
        sql.push_str(" AND v.id IN (SELECT conversation_id FROM sp_mentions WHERE user_id = ? AND workspace_id = ?)");
        args.push(Box::new(me.id));
        args.push(Box::new(ws.id));
    }
    let h = hidden(&c, ws.id, me.id)?;
    if !h.is_empty() {
        sql.push_str(&format!(" AND v.inbox_id NOT IN {}", id_list(&h)));
    }
    let q = line(p, "q", 100)?.filter(|q| !q.is_empty());
    if let Some(q) = &q {
        more::search(&mut sql, &mut args, ws.id, q);
    }
    sql.push_str(" AND (v.updated < ? OR (v.updated = ? AND v.id < ?)) ORDER BY v.updated DESC, v.id DESC LIMIT ?");
    args.push(Box::new(bu));
    args.push(Box::new(bu));
    args.push(Box::new(bi));
    args.push(Box::new(PAGE + 1));
    let mut st = c.prepare(&sql)?;
    let mut rows = st.query(rusqlite::params_from_iter(args.iter().map(|a| a.as_ref())))?;
    let mut out = Vec::new();
    while let Some(r) = rows.next()? {
        out.push(conv_from(&c, r)?);
    }
    let more = out.len() as i64 > PAGE;
    out.truncate(PAGE as usize);
    for v in &mut out {
        with_unread(&c, v, me.id)?;
        if let Some(q) = &q {
            v["hit"] = more::hit(&c, ws.id, v["id"].as_i64().unwrap_or(0), q)?;
        }
    }
    let mut r = json!({"conversations": out, "more": more});
    if p.get("before").is_none() {
        r["waiting"] = json!(waiting(&c, ws.id, me.id)?);
    }
    Ok(r)
}

/// Open conversations with customer messages the caller has not read, that are theirs or
/// nobody's: whatever list is on screen, the app can say that someone waits elsewhere.
/// `[{conversation, mine, unread}]`, the newest [`MAX_WAITING`].
fn waiting(c: &Connection, ws: i64, me: i64) -> Result<Vec<Value>, ApiError> {
    Ok(c.prepare_cached(&format!(
        "SELECT id, mine, unread FROM (
            SELECT v.id, v.assignee_id IS NOT NULL AS mine, v.updated,
                (SELECT COUNT(*) FROM sp_messages x WHERE x.conversation_id = v.id AND x.kind = 'in'
                   AND x.id > COALESCE((SELECT last_read FROM sp_reads r WHERE r.conversation_id = v.id AND r.user_id = ?2), 0)) AS unread
            FROM sp_conversations v JOIN sp_inboxes i ON i.id = v.inbox_id JOIN sp_members m ON m.workspace_id = v.workspace_id AND m.user_id = ?2
            WHERE v.workspace_id = ?1 AND v.status = 'open' AND (v.assignee_id IS NULL OR v.assignee_id = ?2) AND v.bot IS NOT 'on' AND {SEES}
            ORDER BY v.updated DESC LIMIT 1000)
         WHERE unread > 0 ORDER BY updated DESC LIMIT ?3"
    ))?
    .query_map(params![ws, me, MAX_WAITING], |r| Ok(json!({"conversation": r.get::<_, i64>(0)?, "mine": r.get::<_, bool>(1)?, "unread": r.get::<_, i64>(2)?})))?
    .collect::<rusqlite::Result<_>>()?)
}

fn conv_get(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = id_of(p, "conversation")?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Viewer)?;
    let mut v = conv_of(&c, &ws, id)?;
    with_unread(&c, &mut v, me.id)?;
    Ok(json!({"conversation": v}))
}

fn msg_from(c: &Connection, r: &rusqlite::Row) -> Result<Value, ApiError> {
    let files = crate::support_files::of(c, r.get(0)?)?;
    let ask = if r.get_ref(2)?.as_str().is_ok_and(|k| k == "note") { consult::of(c, r.get(0)?)? } else { None };
    Ok(json!({
        "files": files, "ask": ask,
        "id": r.get::<_, i64>(0)?, "conversation": r.get::<_, i64>(1)?, "kind": r.get::<_, String>(2)?,
        "author": username(c, r.get(3)?)?, "text": r.get::<_, String>(4)?, "delivery": r.get::<_, Option<String>>(5)?,
        "created": r.get::<_, i64>(6)?, "error": r.get::<_, Option<String>>(7)?, "template": r.get::<_, Option<String>>(8)?, "auto": r.get::<_, bool>(9)?,
        "via": r.get::<_, Option<String>>(10)?, "bot": r.get::<_, bool>(11)?,
        "articles": r.get::<_, Option<String>>(12)?.and_then(|a| serde_json::from_str::<Value>(&a).ok()),
    }))
}

const MSG_COLS: &str = "id, conversation_id, kind, author_id, body, delivery, created, error, json_extract(template, '$.name'), auto, via, bot, articles";

fn msg_row(c: &Connection, ws: i64, id: i64) -> Result<Value, ApiError> {
    let mut st = c.prepare_cached(&format!("SELECT {MSG_COLS} FROM sp_messages WHERE id = ?1 AND workspace_id = ?2"))?;
    let mut rows = st.query(params![id, ws])?;
    let r = rows.next()?.ok_or_else(not_found)?;
    msg_from(c, r)
}

/// `support.conv.messages {ws, conversation, before?: id}`: a page, oldest first.
fn conv_messages(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = id_of(p, "conversation")?;
    let before = p.get("before").and_then(Value::as_i64).unwrap_or(i64::MAX);
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Viewer)?;
    conv_of(&c, &ws, id)?;
    let mut st = c.prepare_cached(&format!(
        "SELECT {MSG_COLS} FROM sp_messages WHERE conversation_id = ?1 AND workspace_id = ?2 AND id < ?3 ORDER BY id DESC LIMIT ?4"
    ))?;
    let mut rows = st.query(params![id, ws.id, before, PAGE + 1])?;
    let mut out = Vec::new();
    while let Some(r) = rows.next()? {
        out.push(msg_from(&c, r)?);
    }
    let more = out.len() as i64 > PAGE;
    out.truncate(PAGE as usize);
    out.reverse();
    Ok(json!({"messages": out, "more": more}))
}

/// A system line in the conversation (assignment, status…). Its text is machine-readable
/// JSON; the apps turn it into a sentence in the reader's language.
fn system_msg(c: &Connection, ws: i64, conv: i64, actor: i64, what: Value) -> Result<Value, ApiError> {
    let inbox: i64 = c.query_row_cached("SELECT inbox_id FROM sp_conversations WHERE id = ?1 AND workspace_id = ?2", params![conv, ws], |r| r.get(0))?;
    c.prepare_cached("INSERT INTO sp_messages (workspace_id, conversation_id, inbox_id, kind, author_id, body, created) VALUES (?1, ?2, ?3, 'system', ?4, ?5, ?6)")?
        .execute(params![ws, conv, inbox, actor, what.to_string(), now_ms()])?;
    msg_row(c, ws, c.last_insert_rowid())
}

fn send_msg_event(app: &App, c: &Connection, ws: i64, msg: &Value) -> Result<(), ApiError> {
    let mut d = json!({"ws": ws, "message": msg});
    if msg["kind"] == "in" {
        // Who wrote and whose conversation it is: the apps notify the right person even when
        // the conversation is not in the list they have.
        (d["from"], d["assignee"]) = c.query_row_cached(
            "SELECT CASE WHEN k.name <> '' THEN k.name WHEN k.email <> '' THEN k.email ELSE k.phone END, u.username
             FROM sp_conversations v JOIN sp_contacts k ON k.id = v.contact_id LEFT JOIN users u ON u.id = v.assignee_id WHERE v.id = ?1",
            [msg["conversation"].as_i64()],
            |r| Ok((json!(r.get::<_, String>(0)?), json!(r.get::<_, Option<String>>(1)?))),
        )?;
        // The bot is on it: nobody needs calling yet (`support.bot.handoff` does if so).
        d["bot"] = json!(msg["conversation"].as_i64().is_some_and(|v| ai::bot_takes(app, c, ws, v)));
    }
    app.hub.send_users(&seers_of(c, ws, msg["conversation"].as_i64().unwrap_or(0))?, &event("support.msg.new", d), None);
    hooks::on_line(app, c, ws, msg);
    Ok(())
}

/// `support.conv.assign {ws, conversation, user?, team?}`: `user` a member who is at least an
/// agent (null: nobody); `team` a team of the workspace (null: none). Absent: unchanged.
fn conv_assign(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = id_of(p, "conversation")?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Agent)?;
    conv_of(&c, &ws, id)?;
    let user = match p.get("user") {
        None => None,
        Some(Value::Null) => Some(None),
        Some(v) => {
            let n = v.as_str().ok_or_else(|| bad(tx!("error.support_bad_field", key = "user")))?;
            let u = person(&c, n)?;
            match role_of(&c, ws.id, u.id)? {
                Some(r) if r >= Role::Agent => {
                    let inbox: i64 = c.query_row_cached("SELECT inbox_id FROM sp_conversations WHERE id = ?1", [id], |r| r.get(0))?;
                    if !sees(&c, ws.id, inbox, u.id)? {
                        return Err(bad(tx!("error.support_cannot_see", user = n)));
                    }
                    Some(Some(u.id))
                }
                Some(_) => return Err(bad(tx!("error.support_viewer_cannot_hold"))),
                None => return Err(ApiError::new(code::NOT_FOUND, tx!("error.support_not_member", user = n))),
            }
        }
    };
    let team = team_param(&c, ws.id, p)?;
    if user.is_none() && team.is_none() {
        return Err(bad(tx!("error.field_required", key = "user")));
    }
    let tx = c.unchecked_transaction()?;
    let now = now_ms();
    if let Some(u) = user {
        tx.execute("UPDATE sp_conversations SET assignee_id = ?1, updated = ?2 WHERE id = ?3 AND workspace_id = ?4", params![u, now, id, ws.id])?;
        if u.is_some() {
            ai::bot_off(&tx, id)?;
        }
    }
    if let Some(t) = team {
        tx.execute("UPDATE sp_conversations SET team_id = ?1, updated = ?2 WHERE id = ?3 AND workspace_id = ?4", params![t, now, id, ws.id])?;
    }
    let sys = system_msg(&tx, ws.id, id, me.id, json!({"event": "assigned", "user": username(&tx, user.flatten())?, "team": team.flatten(), "by": me.username}))?;
    tx.commit()?;
    let conv = conv_row(&c, ws.id, id)?;
    send_msg_event(app, &c, ws.id, &sys)?;
    conv_event(app, &c, ws.id, &conv)?;
    rules::run(app, &c, ws.id, id, &["conv.assigned"], "");
    Ok(json!({"conversation": conv_row(&c, ws.id, id)?}))
}

/// `support.conv.status {ws, conversation, status, snooze_until?}`.
fn conv_status(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = id_of(p, "conversation")?;
    let status = p.get("status").and_then(Value::as_str).filter(|s| matches!(*s, "open" | "pending" | "snoozed" | "resolved"));
    let status = status.ok_or_else(|| bad(tx!("error.support_bad_field", key = "status")))?;
    let now = now_ms();
    let snooze = if status == "snoozed" {
        let t = p.get("snooze_until").and_then(Value::as_i64).ok_or_else(|| bad(tx!("error.field_required", key = "snooze_until")))?;
        if t <= now || t > now + 366 * 86_400_000 {
            return Err(bad(tx!("error.support_bad_field", key = "snooze_until")));
        }
        Some(t)
    } else {
        None
    };
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Agent)?;
    let cur = conv_of(&c, &ws, id)?;
    if cur["status"] == status && status != "snoozed" {
        return Ok(json!({"conversation": cur}));
    }
    let tx = c.unchecked_transaction()?;
    tx.execute(
        "UPDATE sp_conversations SET status = ?1, snooze_until = ?2, updated = ?3,
             resolved_at = CASE WHEN ?1 = 'resolved' THEN ?3 ELSE NULL END
         WHERE id = ?4 AND workspace_id = ?5",
        params![status, snooze, now, id, ws.id],
    )?;
    let sys = system_msg(&tx, ws.id, id, me.id, json!({"event": "status", "status": status, "snooze_until": snooze, "by": me.username}))?;
    crate::support_sla::recompute(&tx, ws.id, id)?;
    tx.commit()?;
    let conv = conv_row(&c, ws.id, id)?;
    send_msg_event(app, &c, ws.id, &sys)?;
    conv_event(app, &c, ws.id, &conv)?;
    rules::run(app, &c, ws.id, id, &["conv.status"], "");
    if status == "resolved" {
        csat::on_resolved(app, &c, ws.id, id);
    }
    Ok(json!({"conversation": conv_row(&c, ws.id, id)?}))
}

fn conv_priority(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = id_of(p, "conversation")?;
    let pr = p.get("priority").and_then(Value::as_str).filter(|s| matches!(*s, "none" | "low" | "medium" | "high" | "urgent"));
    let pr = pr.ok_or_else(|| bad(tx!("error.support_bad_field", key = "priority")))?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Agent)?;
    conv_of(&c, &ws, id)?;
    c.execute("UPDATE sp_conversations SET priority = ?1, updated = ?2 WHERE id = ?3 AND workspace_id = ?4", params![pr, now_ms(), id, ws.id])?;
    crate::support_sla::recompute(&c, ws.id, id)?;
    let conv = conv_row(&c, ws.id, id)?;
    conv_event(app, &c, ws.id, &conv)?;
    Ok(json!({"conversation": conv}))
}

/// `support.conv.labels {ws, conversation, add?: [label], remove?: [label]}`.
fn conv_labels(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = id_of(p, "conversation")?;
    let list = |k: &str| -> Result<Vec<String>, ApiError> {
        match p.get(k) {
            None => Ok(vec![]),
            Some(v) => {
                let a = v.as_array().filter(|a| a.len() <= MAX_LABELS).ok_or_else(|| bad(tx!("error.support_bad_field", key = k)))?;
                a.iter().map(|x| x.as_str().ok_or_else(|| bad(tx!("error.support_bad_field", key = k))).and_then(label)).collect()
            }
        }
    };
    let add = list("add")?;
    let remove = list("remove")?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Agent)?;
    conv_of(&c, &ws, id)?;
    let tx = c.unchecked_transaction()?;
    for l in &remove {
        tx.execute("DELETE FROM sp_conv_labels WHERE conversation_id = ?1 AND label = ?2", params![id, l])?;
    }
    for l in &add {
        tx.execute("INSERT OR IGNORE INTO sp_conv_labels (conversation_id, label) VALUES (?1, ?2)", params![id, l])?;
    }
    let n: i64 = tx.query_row("SELECT COUNT(*) FROM sp_conv_labels WHERE conversation_id = ?1", [id], |r| r.get(0))?;
    if n as usize > MAX_LABELS {
        return Err(ApiError::new(code::TOO_LARGE, tx!("error.support_too_many_labels")));
    }
    tx.execute("UPDATE sp_conversations SET updated = ?1 WHERE id = ?2 AND workspace_id = ?3", params![now_ms(), id, ws.id])?;
    tx.commit()?;
    let conv = conv_row(&c, ws.id, id)?;
    conv_event(app, &c, ws.id, &conv)?;
    Ok(json!({"conversation": conv}))
}

/// `support.msg.send {ws, conversation, kind: reply|note, text?, files?: [id], seen?}`. A reply is
/// queued for the inbox's connector (`delivery: queued`); a note stays inside the workspace for
/// good, and tells those it names (`@username`). `files`: the caller's uploads. `seen`: the last
/// line the caller had on screen; when somebody else has answered since, `conflict`.
fn msg_send(app: &App, me: &AuthUser, p: &Value) -> R {
    msg_send_as(app, me, p, None)
}

/// A message written through the API: the key's name (shown next to its owner's), and the
/// caller's own id for it, so that a repeated request does not write it twice.
struct Via<'a> {
    key: &'a str,
    idem: Option<String>,
}

fn msg_send_as(app: &App, me: &AuthUser, p: &Value, via: Option<Via>) -> R {
    let id = id_of(p, "conversation")?;
    let (kind, is_template) = match p.get("kind").and_then(Value::as_str) {
        Some("reply") => ("out", false),
        Some("note") => ("note", false),
        Some("template") => ("out", true),
        _ => return Err(bad(tx!("error.support_bad_field", key = "kind"))),
    };
    let files = crate::support_files::ids(p.get("files")).filter(|f| f.is_empty() || !is_template).ok_or_else(|| bad(tx!("error.support_bad_field", key = "files")))?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Agent)?;
    conv_of(&c, &ws, id)?;
    if let Some(idem) = via.as_ref().and_then(|v| v.idem.as_ref()) {
        let had: Option<(i64, i64)> =
            c.query_row_cached("SELECT id, conversation_id FROM sp_messages WHERE workspace_id = ?1 AND idem = ?2", params![ws.id, idem], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        if let Some((m, conv)) = had {
            if conv != id {
                return Err(ApiError::new(code::CONFLICT, tx!("error.support_idem_used")));
            }
            return Ok(json!({"message": msg_row(&c, ws.id, m)?}));
        }
    }
    let (inbox, inbox_kind, inbox_name, contact, templates): (i64, String, String, i64, String) = c.query_row_cached(
        "SELECT v.inbox_id, i.kind, i.name, v.contact_id, i.templates FROM sp_conversations v JOIN sp_inboxes i ON i.id = v.inbox_id WHERE v.id = ?1 AND v.workspace_id = ?2",
        params![id, ws.id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
    )?;
    // A WhatsApp template: only one Meta approved for this inbox, with exactly its parameters.
    let (text, template) = if is_template {
        if inbox_kind != "whatsapp" {
            return Err(bad(tx!("error.support_bad_field", key = "kind")));
        }
        let (t, rendered) = template_reply(&templates, p.get("template"))?;
        (rendered, Some(t))
    } else if !files.is_empty() && p.get("text").and_then(Value::as_str).is_none_or(|t| t.trim().is_empty()) {
        (String::new(), None)
    } else {
        (body(p)?, None)
    };
    if let (Some(seen), "out") = (p.get("seen").and_then(Value::as_i64), kind) {
        more::answered_meanwhile(&c, id, me.id, seen)?;
    }
    let now = now_ms();
    // The site widget is served here: its replies need no connector.
    let widget = inbox_kind == "widget";
    let delivery = (kind == "out").then_some(if widget { "sent" } else { "queued" });
    let tx = c.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO sp_messages (workspace_id, conversation_id, inbox_id, kind, author_id, body, delivery, created, template, via, idem) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![ws.id, id, inbox, kind, me.id, text, delivery, now, template.map(|t| t.to_string()), via.as_ref().map(|v| v.key), via.as_ref().and_then(|v| v.idem.as_ref())],
    )?;
    let mid = tx.last_insert_rowid();
    if !crate::support_files::attach(&tx, ws.id, inbox, &format!("u:{}", me.id), &files, mid)? {
        return Err(ApiError::new(code::NOT_FOUND, tx!("error.support_file_gone")));
    }
    if kind == "out" {
        tx.execute(
            "UPDATE sp_conversations SET updated = ?1, first_reply_at = COALESCE(first_reply_at, ?1) WHERE id = ?2 AND workspace_id = ?3",
            params![now, id, ws.id],
        )?;
        ai::bot_off(&tx, id)?;
    } else {
        tx.execute("UPDATE sp_conversations SET updated = ?1 WHERE id = ?2 AND workspace_id = ?3", params![now, id, ws.id])?;
    }
    crate::support_sla::recompute(&tx, ws.id, id)?;
    tx.commit()?;
    let msg = msg_row(&c, ws.id, mid)?;
    let conv = conv_row(&c, ws.id, id)?;
    send_msg_event(app, &c, ws.id, &msg)?;
    conv_event(app, &c, ws.id, &conv)?;
    if widget && kind == "out" {
        let display: Option<String> = c.query_row_cached("SELECT display_name FROM users WHERE id = ?1", [me.id], |r| r.get(0)).optional()?;
        crate::widget::deliver(app, &c, contact, mid, display.as_deref().filter(|d| !d.is_empty()), &inbox_name, &text, now);
    }
    if kind == "note" && text.contains('@') {
        more::mentions(app, &c, ws.id, id, inbox, me, mid, &text)?;
    }
    Ok(json!({"message": msg}))
}

/// WhatsApp templates as magnup-omni reports them (`/omni/v1/templates`): checked and kept.
/// Each `{name, language, body, params}`; `params` is how many `{{n}}` the body has.
pub fn clean_templates(v: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    for t in v.as_array().map(|a| a.iter().take(200)).into_iter().flatten() {
        let name = t["name"].as_str().unwrap_or("");
        let lang = t["language"].as_str().unwrap_or("");
        let body: String = t["body"].as_str().unwrap_or("").chars().filter(|c| !c.is_control() || *c == '\n').take(1024).collect();
        let ok = !name.is_empty()
            && name.len() <= 512
            && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
            && !lang.is_empty()
            && lang.len() <= 15
            && lang.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !ok {
            continue;
        }
        let params = (1..=20).take_while(|n| body.contains(&format!("{{{{{n}}}}}"))).count();
        out.push(json!({"name": name, "language": lang, "body": body, "params": params}));
    }
    out
}

/// A template reply: the template (as sent to Meta) and its text with the parameters in.
fn template_reply(templates: &str, given: Option<&Value>) -> Result<(Value, String), ApiError> {
    let bad_t = || bad(tx!("error.support_bad_template"));
    let g = given.and_then(Value::as_object).ok_or_else(bad_t)?;
    let name = g.get("name").and_then(Value::as_str).ok_or_else(bad_t)?;
    let lang = g.get("language").and_then(Value::as_str).ok_or_else(bad_t)?;
    let list: Vec<Value> = serde_json::from_str(templates).unwrap_or_default();
    let t = list.iter().find(|t| t["name"] == name && t["language"] == lang).ok_or_else(bad_t)?;
    let want = t["params"].as_u64().unwrap_or(0) as usize;
    let params: Vec<String> = g.get("params").and_then(Value::as_array).map(|a| a.iter().map(|p| p.as_str().unwrap_or("").trim().to_string()).collect()).unwrap_or_default();
    // Meta's rules for parameters: not empty, no new lines or tabs, at most 1024 characters.
    if params.len() != want || params.iter().any(|p| p.is_empty() || p.chars().count() > 1024 || p.chars().any(|c| c.is_control())) {
        return Err(bad_t());
    }
    let mut text = t["body"].as_str().unwrap_or("").to_string();
    for (i, p) in params.iter().enumerate() {
        text = text.replace(&format!("{{{{{}}}}}", i + 1), p);
    }
    Ok((json!({"name": name, "language": lang, "params": params}), text))
}

fn audit_list(app: &App, me: &AuthUser, p: &Value) -> R {
    let before = p.get("before").and_then(Value::as_i64).unwrap_or(i64::MAX);
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    let rows: Vec<Value> = c
        .prepare_cached(
            "SELECT a.id, (SELECT username FROM users WHERE id = a.actor_id), a.action, a.detail, a.created
             FROM sp_audit a WHERE a.workspace_id = ?1 AND a.id < ?2 ORDER BY a.id DESC LIMIT ?3",
        )?
        .query_map(params![ws.id, before, PAGE + 1], |r| {
            let d: String = r.get(3)?;
            Ok(json!({"id": r.get::<_, i64>(0)?, "actor": r.get::<_, Option<String>>(1)?, "action": r.get::<_, String>(2)?,
                      "detail": serde_json::from_str::<Value>(&d).unwrap_or(Value::Null), "created": r.get::<_, i64>(4)?}))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let more = rows.len() as i64 > PAGE;
    Ok(json!({"entries": rows.into_iter().take(PAGE as usize).collect::<Vec<_>>(), "more": more}))
}

/// The caller's own count of customer messages they have not read (`unread`). Only in
/// answers to the caller: events go to everyone and carry no `unread`.
fn with_unread(c: &Connection, v: &mut Value, me: i64) -> Result<(), ApiError> {
    let id = v["id"].as_i64().unwrap_or(0);
    let n: i64 = c.query_row_cached(
        "SELECT COUNT(*) FROM sp_messages WHERE conversation_id = ?1 AND kind = 'in'
         AND id > COALESCE((SELECT last_read FROM sp_reads WHERE conversation_id = ?1 AND user_id = ?2), 0)",
        params![id, me],
        |r| r.get(0),
    )?;
    v["unread"] = json!(n);
    Ok(())
}

/// `support.conv.read {ws, conversation, message?}`: read up to `message` (default: the
/// latest). Marks only move forward. The caller's other devices get `support.conv.read`.
fn conv_read(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = id_of(p, "conversation")?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Viewer)?;
    let v = conv_of(&c, &ws, id)?;
    let last: i64 = c.query_row_cached("SELECT COALESCE(MAX(id), 0) FROM sp_messages WHERE conversation_id = ?1 AND workspace_id = ?2", params![id, ws.id], |r| r.get(0))?;
    let upto = p.get("message").and_then(Value::as_i64).map(|m| m.min(last)).unwrap_or(last);
    c.execute(
        "INSERT INTO sp_reads (conversation_id, user_id, last_read) VALUES (?1, ?2, ?3)
         ON CONFLICT(conversation_id, user_id) DO UPDATE SET last_read = MAX(last_read, excluded.last_read)",
        params![id, me.id, upto],
    )?;
    drop(c);
    // A visitor of a website sees that somebody read what they wrote.
    if let Some(k) = v["contact"]["id"].as_i64() {
        app.widget.send(k, &json!({"t": "read", "id": upto}).to_string());
    }
    app.hub.send_user(me.id, &event("support.conv.read", json!({"ws": ws.id, "conversation": id, "message": upto})), None);
    Ok(json!({}))
}

// ------------------------------------------------------------------ canned replies

fn canned_rows(c: &Connection, ws: i64) -> Result<Vec<Value>, ApiError> {
    let rows = c
        .prepare_cached("SELECT id, short, body FROM sp_canned WHERE workspace_id = ?1 ORDER BY short COLLATE NOCASE")?
        .query_map([ws], |r| Ok(json!({"id": r.get::<_, i64>(0)?, "short": r.get::<_, String>(1)?, "text": r.get::<_, String>(2)?})))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

fn canned_event(app: &App, c: &Connection, ws: i64) -> Result<(), ApiError> {
    app.hub.send_users(&members_of(c, ws)?, &event("support.canned", json!({"ws": ws, "canned": canned_rows(c, ws)?})), None);
    Ok(())
}

fn canned_list(app: &App, me: &AuthUser, p: &Value) -> R {
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Viewer)?;
    Ok(json!({"canned": canned_rows(&c, ws.id)?}))
}

/// `support.canned.create {ws, short, text}` / `.update {ws, canned, short?, text?}`:
/// admins. `short` is what an agent types after `/` (letters, digits, `-`, `_`).
fn canned_save(app: &App, me: &AuthUser, p: &Value, id: Option<i64>) -> R {
    let short = line(p, "short", 32)?;
    if let Some(sh) = &short {
        if sh.is_empty() || !sh.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') {
            return Err(bad(tx!("error.support_bad_short")));
        }
    }
    let text = match p.get("text") {
        Some(_) => {
            let t = body(p)?;
            if t.chars().count() > MAX_CANNED_BODY {
                return Err(ApiError::new(code::TOO_LARGE, tx!("error.support_too_long", key = "text", max = MAX_CANNED_BODY)));
            }
            Some(t)
        }
        None => None,
    };
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    let res = match id {
        None => {
            let (Some(sh), Some(t)) = (&short, &text) else { return Err(bad(tx!("error.field_required", key = "short"))) };
            let n: i64 = c.query_row_cached("SELECT COUNT(*) FROM sp_canned WHERE workspace_id = ?1", [ws.id], |r| r.get(0))?;
            if n >= MAX_CANNED {
                return Err(ApiError::new(code::TOO_LARGE, tx!("error.support_too_many_canned")));
            }
            c.execute("INSERT INTO sp_canned (workspace_id, short, body, created) VALUES (?1, ?2, ?3, ?4)", params![ws.id, sh, t, now_ms()])
        }
        Some(id) => {
            c.query_row_cached("SELECT 1 FROM sp_canned WHERE id = ?1 AND workspace_id = ?2", params![id, ws.id], |_| Ok(())).optional()?.ok_or_else(not_found)?;
            let mut r = Ok(0);
            if let Some(sh) = &short {
                r = c.execute("UPDATE sp_canned SET short = ?1 WHERE id = ?2 AND workspace_id = ?3", params![sh, id, ws.id]);
            }
            if let (Ok(_), Some(t)) = (&r, &text) {
                r = c.execute("UPDATE sp_canned SET body = ?1 WHERE id = ?2 AND workspace_id = ?3", params![t, id, ws.id]);
            }
            r
        }
    };
    match res {
        Err(e) if is_constraint(&e) => return Err(ApiError::new(code::CONFLICT, tx!("error.support_name_taken"))),
        r => r?,
    };
    let new_id = id.unwrap_or_else(|| c.last_insert_rowid());
    canned_event(app, &c, ws.id)?;
    Ok(json!({"id": new_id}))
}

fn canned_delete(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = id_of(p, "canned")?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    let n = c.execute("DELETE FROM sp_canned WHERE id = ?1 AND workspace_id = ?2", params![id, ws.id])?;
    if n == 0 {
        return Err(not_found());
    }
    canned_event(app, &c, ws.id)?;
    Ok(json!({}))
}

// ------------------------------------------------------------------ incoming messages

/// A customer's message as a connector hands it over (magnup-omni through the internal API;
/// tests). Everything in it comes from outside and is treated as untrusted.
#[derive(Default)]
pub struct Inbound<'a> {
    pub inbox: i64,
    /// The sender's id on that channel (phone number, Telegram id, e-mail address…).
    pub sender: &'a str,
    pub name: &'a str,
    pub email: &'a str,
    pub phone: &'a str,
    /// The message's id on that channel, to drop a delivery that comes twice.
    pub external_id: Option<&'a str>,
    pub subject: &'a str,
    /// May be empty with `files` or `media`.
    pub text: &'a str,
    /// Uploads that wait for this message, and whose they are (sp_files.owner).
    pub files: Vec<String>,
    pub owner: &'a str,
    /// Media the channel only named: magnup-omni fetches it (`/omni/v1/media`).
    pub media: Vec<Value>,
    /// The website signed who this is (widget.rs): name, e-mail and phone are taken as given.
    pub verified: bool,
}

/// What [`ingest`] did.
#[derive(Debug, PartialEq, Eq)]
pub enum Ingested {
    New { conversation: i64, message: i64 },
    /// The same `external_id` was stored before.
    Duplicate,
    /// The inbox is turned off or the customer is blocked: nothing stored.
    Dropped,
}

/// Stores a customer's message: finds or makes the contact (by their id on the channel) and
/// their open conversation in that inbox (a resolved one stays closed; a new one opens), and
/// tells the workspace's members.
pub fn ingest(app: &App, m: &Inbound) -> Result<Ingested, ApiError> {
    let sender = clean_inbound(m.sender, MAX_EXTERNAL_ID);
    if sender.is_empty() {
        return Err(bad(tx!("error.field_required", key = "sender")));
    }
    let ext = m.external_id.map(|e| clean_inbound(e, MAX_EXTERNAL_ID)).filter(|e| !e.is_empty());
    let text = clean_inbound(m.text, MAX_BODY);
    if text.is_empty() && m.files.is_empty() && m.media.is_empty() {
        return Err(bad(tx!("error.field_required", key = "text")));
    }
    let c = app.db.lock().unwrap();
    let Some((ws, enabled, team)) = c
        .query_row_cached("SELECT workspace_id, enabled, team_id FROM sp_inboxes WHERE id = ?1", [m.inbox], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, bool>(1)?, r.get::<_, Option<i64>>(2)?))
        })
        .optional()?
    else {
        return Err(not_found());
    };
    if !enabled || suspended(&c, ws)? {
        return Ok(Ingested::Dropped);
    }
    if let Some(e) = &ext {
        let seen = c.query_row_cached("SELECT 1 FROM sp_messages WHERE inbox_id = ?1 AND external_id = ?2", params![m.inbox, e], |_| Ok(())).optional()?;
        if seen.is_some() {
            return Ok(Ingested::Duplicate);
        }
    }
    let now = now_ms();
    let tx = c.unchecked_transaction()?;
    let contact: Option<i64> = tx
        .query_row_cached("SELECT contact_id FROM sp_contact_ids WHERE inbox_id = ?1 AND external_id = ?2", params![m.inbox, sender], |r| r.get(0))
        .optional()?;
    let contact = match contact {
        Some(k) => k,
        None => {
            let email = clean_inbound(m.email, 254);
            let email = if util::valid_email(&email) { email } else { String::new() };
            let phone: String = clean_inbound(m.phone, 32).chars().filter(|c| c.is_ascii_digit() || *c == '+').collect();
            let mut name = clean_inbound(m.name, MAX_NAME);
            if name.is_empty() && email.is_empty() && phone.is_empty() {
                name = sender.chars().take(MAX_NAME).collect();
            }
            tx.execute(
                "INSERT INTO sp_contacts (workspace_id, name, email, phone, created, updated) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
                params![ws, name, email, phone, now],
            )?;
            let k = tx.last_insert_rowid();
            tx.execute("INSERT INTO sp_contact_ids (workspace_id, contact_id, inbox_id, external_id) VALUES (?1, ?2, ?3, ?4)", params![ws, k, m.inbox, sender])?;
            k
        }
    };
    if m.verified {
        let email = clean_inbound(m.email, 254);
        let email = if util::valid_email(&email) { email } else { String::new() };
        // What the site knows wins; what it leaves out stays.
        tx.execute(
            "UPDATE sp_contacts SET verified = 1, name = CASE WHEN ?1 <> '' THEN ?1 ELSE name END, email = CASE WHEN ?2 <> '' THEN ?2 ELSE email END WHERE id = ?3",
            params![clean_inbound(m.name, MAX_NAME), email, contact],
        )?;
    }
    let blocked: bool = tx.query_row_cached("SELECT blocked FROM sp_contacts WHERE id = ?1", [contact], |r| r.get(0))?;
    if blocked {
        tx.commit()?;
        return Ok(Ingested::Dropped);
    }
    let open: Option<(i64, String)> = tx
        .query_row_cached(
            "SELECT id, status FROM sp_conversations WHERE contact_id = ?1 AND inbox_id = ?2 AND status <> 'resolved' AND COALESCE(sender, ?3) = ?3 ORDER BY id DESC LIMIT 1",
            params![contact, m.inbox, sender],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    // A lone digit soon after a satisfaction survey answers it (chat channels): it is kept in
    // that conversation, which stays resolved, and nobody is woken.
    if open.is_none() {
        if let (Some(rating), Some((survey, conv))) = (csat::digit(&text), csat::waiting_digit(&tx, m.inbox, contact, now)?) {
            tx.execute(
                "INSERT INTO sp_messages (workspace_id, conversation_id, inbox_id, kind, body, external_id, created) VALUES (?1, ?2, ?3, 'in', ?4, ?5, ?6)",
                params![ws, conv, m.inbox, text, ext, now],
            )?;
            let mid = tx.last_insert_rowid();
            let (_, _, sys) = csat::record(&tx, survey, rating, "", now)?;
            tx.commit()?;
            send_msg_event(app, &c, ws, &msg_row(&c, ws, mid)?)?;
            csat::answered(app, &c, ws, conv, sys)?;
            return Ok(Ingested::New { conversation: conv, message: mid });
        }
    }
    let is_new = open.is_none();
    let conv = match open {
        Some((id, status)) => {
            // A customer writing again wakes a snoozed or waiting conversation.
            let status = if status == "snoozed" || status == "pending" { "open" } else { status.as_str() };
            tx.execute(
                "UPDATE sp_conversations SET status = ?1, snooze_until = NULL, updated = ?2, last_incoming = ?2 WHERE id = ?3",
                params![status, now, id],
            )?;
            id
        }
        None => {
            let subject = clean_inbound(m.subject, 200);
            tx.execute(
                "INSERT INTO sp_conversations (workspace_id, inbox_id, contact_id, team_id, subject, created, updated, last_incoming, sender)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, ?6, ?7)",
                params![ws, m.inbox, contact, team, subject, now, sender],
            )?;
            tx.last_insert_rowid()
        }
    };
    tx.execute(
        "INSERT INTO sp_messages (workspace_id, conversation_id, inbox_id, kind, body, external_id, created) VALUES (?1, ?2, ?3, 'in', ?4, ?5, ?6)",
        params![ws, conv, m.inbox, text, ext, now],
    )?;
    let mid = tx.last_insert_rowid();
    if !crate::support_files::attach(&tx, ws, m.inbox, m.owner, &m.files, mid)? {
        return Err(ApiError::new(code::NOT_FOUND, tx!("error.support_file_gone")));
    }
    for r in m.media.iter().take(crate::support_files::MAX_FILES) {
        tx.execute("INSERT INTO sp_media (message_id, inbox_id, ref, next_at) VALUES (?1, ?2, ?3, ?4)", params![mid, m.inbox, r.to_string(), now])?;
    }
    tx.execute("UPDATE sp_contacts SET updated = ?1 WHERE id = ?2", params![now, contact])?;
    // Out of hours: the workspace's own reply (once in a while), sent like an agent's.
    let (inbox_kind, inbox_name): (String, String) = tx.query_row_cached("SELECT kind, name FROM sp_inboxes WHERE id = ?1", [m.inbox], |r| Ok((r.get(0)?, r.get(1)?)))?;
    // With the bot answering, its hand-over says this instead.
    let bot = ai::bot_takes(app, &tx, ws, conv);
    let auto = if bot { None } else { crate::support_sla::auto_reply_now(&tx, ws, conv, now) }.map(|t| more::fill(&tx, ws, conv, None, &t)).transpose()?;
    let mut auto_id = None;
    if let Some(text) = &auto {
        let delivery = if inbox_kind == "widget" { "sent" } else { "queued" };
        tx.execute(
            "INSERT INTO sp_messages (workspace_id, conversation_id, inbox_id, kind, body, delivery, created, auto) VALUES (?1, ?2, ?3, 'out', ?4, ?5, ?6, 1)",
            params![ws, conv, m.inbox, text, delivery, now],
        )?;
        auto_id = Some(tx.last_insert_rowid());
    }
    crate::support_sla::recompute(&tx, ws, conv)?;
    tx.commit()?;
    let msg = msg_row(&c, ws, mid)?;
    let cv = conv_row(&c, ws, conv)?;
    if is_new {
        hooks::emit(app, &c, ws, conv, "conversation.created", json!({}));
    }
    send_msg_event(app, &c, ws, &msg)?;
    if let (Some(aid), Some(text)) = (auto_id, &auto) {
        send_msg_event(app, &c, ws, &msg_row(&c, ws, aid)?)?;
        if inbox_kind == "widget" {
            crate::widget::deliver(app, &c, contact, aid, None, &inbox_name, text, now);
        }
    }
    conv_event(app, &c, ws, &cv)?;
    // Rules first: one may assign the conversation, and then only the assignee is woken.
    rules::run(app, &c, ws, conv, if is_new { &["conv.created", "msg.in"] } else { &["msg.in"] }, &text);
    if bot && ai::start(app, &c, ws, conv) {
        return Ok(Ingested::New { conversation: conv, message: mid });
    }
    // A rule gave it to somebody after all: the out-of-hours reply it was spared.
    if bot {
        if let Some(text) = crate::support_sla::auto_reply_now(&c, ws, conv, now) {
            ai::say(app, &c, ws, conv, &more::fill(&c, ws, conv, None, &text)?, None)?;
        }
    }
    let to = push_recipients(&c, ws, conv)?;
    super::push::on_support(app, &c, mid, &to);
    Ok(Ingested::New { conversation: conv, message: mid })
}

/// Missed SLA deadlines (support_sla::tick): the conversation again for everyone, and a
/// `support.sla.missed` event the apps turn into a notification for the assignee (or, with
/// nobody assigned, for every agent).
pub fn sla_missed(app: &App, ws: i64, conv: i64, bits: i64) {
    let c = app.db.lock().unwrap();
    let Ok(cv) = conv_row(&c, ws, conv) else { return };
    let to = seers(&c, ws, cv["inbox"].as_i64().unwrap_or(0)).unwrap_or_default();
    app.hub.send_users(&to, &event("support.conv.updated", json!({"ws": ws, "conversation": cv})), None);
    let kinds: Vec<&str> = [(1, "first"), (2, "next"), (4, "resolve")].into_iter().filter(|(b, _)| bits & b != 0).map(|(_, k)| k).collect();
    app.hub.send_users(&to, &event("support.sla.missed", json!({"ws": ws, "conversation": cv, "kinds": kinds})), None);
    hooks::emit(app, &c, ws, conv, "sla.missed", json!({"kinds": kinds}));
    rules::run(app, &c, ws, conv, &["sla.missed"], "");
}

/// A medium magnup-omni fetched: into its message (whose stand-in text, `📎 [image]`, goes).
pub(crate) fn media_arrived(app: &App, inbox: i64, medium: i64, file: &str) {
    let c = app.db.lock().unwrap();
    let r = (|| -> Result<(), ApiError> {
        let Some((msg, ws)) = c
            .query_row_cached("SELECT x.message_id, m.workspace_id FROM sp_media x JOIN sp_messages m ON m.id = x.message_id WHERE x.id = ?1 AND x.inbox_id = ?2", [medium, inbox], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
            })
            .optional()?
        else {
            return Ok(());
        };
        let tx = c.unchecked_transaction()?;
        if crate::support_files::attach(&tx, ws, inbox, "omni", &[file.to_string()], msg)? {
            tx.execute("UPDATE sp_messages SET body = '' WHERE id = ?1 AND body LIKE '📎 [%]'", [msg])?;
        }
        tx.execute("DELETE FROM sp_media WHERE id = ?1", [medium])?;
        tx.commit()?;
        message_changed(app, &c, ws, msg)
    })();
    if let Err(e) = r {
        tracing::warn!("support medium {medium}: {}", e.msg);
    }
}

// ------------------------------------------------------------------ calls with visitors (K3e)

/// The visitor of a conversation an agent wants to call: `{ws, conversation}`.
pub(crate) fn call_target(app: &App, me: &AuthUser, p: &Value) -> Result<crate::voice::guest::Guest, ApiError> {
    if !app.cfg.support.enabled {
        return Err(ApiError::new(code::NOT_FOUND, tx!("error.support_disabled")));
    }
    let id = id_of(p, "conversation")?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Agent)?;
    conv_of(&c, &ws, id)?;
    let row: Option<(i64, String, bool, String)> = c
        .query_row_cached(
            "SELECT v.contact_id, k.name, i.kind = 'widget' AND i.enabled = 1 AND json_extract(i.settings, '$.calls') = 1, i.name
             FROM sp_conversations v JOIN sp_contacts k ON k.id = v.contact_id JOIN sp_inboxes i ON i.id = v.inbox_id WHERE v.id = ?1 AND v.workspace_id = ?2",
            params![id, ws.id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, Option<bool>>(2)?.unwrap_or(false), r.get(3)?)),
        )
        .optional()?;
    let (contact, name, on, inbox) = row.ok_or_else(not_found)?;
    if !on {
        return Err(bad(tx!("error.support_calls_off")));
    }
    let agent: String = c.query_row_cached("SELECT display_name FROM users WHERE id = ?1", [me.id], |r| r.get(0))?;
    Ok(crate::voice::guest::Guest { ws: ws.id, conversation: id, contact, name, agent: if agent.is_empty() { inbox } else { agent } })
}

/// A line about a call in the conversation.
pub(crate) fn call_line(app: &App, ws: i64, conv: i64, by: Option<i64>, what: Value) {
    let c = app.db.lock().unwrap();
    let r = c
        .prepare_cached("INSERT INTO sp_messages (workspace_id, conversation_id, inbox_id, kind, author_id, body, created) SELECT workspace_id, id, inbox_id, 'system', ?3, ?4, ?5 FROM sp_conversations WHERE id = ?1 AND workspace_id = ?2")
        .and_then(|mut s| s.execute(params![conv, ws, by, what.to_string(), now_ms()]));
    // The conversation may have been deleted meanwhile.
    if r.is_ok_and(|n| n == 1) {
        if let Ok(m) = msg_row(&c, ws, c.last_insert_rowid()) {
            let _ = send_msg_event(app, &c, ws, &m);
        }
    }
}

/// A visitor asks to be called: the assignee, or the agents who are here, are told
/// (`support.call.asked`). None: nobody is here, or there is no open conversation.
pub(crate) fn call_asked(app: &App, inbox: i64, contact: i64, video: bool) -> Option<(i64, i64)> {
    let (ws, conv, to, name) = {
        let c = app.db.lock().unwrap();
        let (ws, conv, name): (i64, i64, String) = c
            .query_row_cached(
                "SELECT v.workspace_id, v.id, k.name FROM sp_conversations v JOIN sp_contacts k ON k.id = v.contact_id WHERE v.contact_id = ?1 AND v.inbox_id = ?2 AND k.blocked = 0 AND v.status <> 'resolved' ORDER BY v.id DESC LIMIT 1",
                params![contact, inbox],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .ok()??;
        (ws, conv, push_recipients(&c, ws, conv).unwrap_or_default(), name)
    };
    let here: Vec<i64> = to.into_iter().filter(|u| app.hub.is_online(*u)).collect();
    call_line(app, ws, conv, None, json!({"event": "call_asked", "video": video, "nobody": here.is_empty()}));
    if here.is_empty() {
        return None;
    }
    app.hub.send_users(&here, &event("support.call.asked", json!({"ws": ws, "conversation": conv, "name": name, "video": video})), None);
    Some((ws, conv))
}

/// Nobody needs to answer it any more (`by`: who did).
pub(crate) fn call_ask_over(app: &App, ws: i64, conv: i64, by: Option<&str>) {
    let c = app.db.lock().unwrap();
    app.hub.send_users(&seers_of(&c, ws, conv).unwrap_or_default(), &event("support.call.asked", json!({"ws": ws, "conversation": conv, "over": true, "by": by})), None);
}

/// Who is told on their phone about a customer's message (docs/OMNICHANNEL.md §8.10): the
/// assignee; with nobody assigned, the agents of the conversation's team (or of the whole
/// workspace) who are not away. Viewers never.
pub fn push_recipients(c: &Connection, ws: i64, conv: i64) -> Result<Vec<i64>, ApiError> {
    let (assignee, team): (Option<i64>, Option<i64>) =
        c.query_row_cached("SELECT assignee_id, team_id FROM sp_conversations WHERE id = ?1 AND workspace_id = ?2", params![conv, ws], |r| Ok((r.get(0)?, r.get(1)?)))?;
    if let Some(a) = assignee {
        return Ok(if more::wants(c, ws, a, "reply")? { vec![a] } else { vec![] });
    }
    let rows = c
        .prepare_cached(&format!(
            "SELECT m.user_id FROM sp_members m JOIN sp_conversations v ON v.id = ?3 JOIN sp_inboxes i ON i.id = v.inbox_id
             WHERE m.workspace_id = ?1 AND m.role IN ('agent', 'admin', 'owner') AND m.availability <> 'away' AND COALESCE(json_extract(m.notify, '$.new'), 1) = 1
             AND (?2 IS NULL OR m.user_id IN (SELECT user_id FROM sp_team_members WHERE team_id = ?2)) AND {SEES}"
        ))?
        .query_map(params![ws, team, conv], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}
