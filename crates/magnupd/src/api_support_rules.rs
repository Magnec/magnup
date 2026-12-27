//! Automation rules of the support centre (5.0 K5b, karar 0062, docs/OMNICHANNEL.md §8.4,
//! PROTOCOL §41 **Automation rules**). A child module of `api::support`.
//!
//! A rule: when something happens to a conversation (`trigger`), if its conditions hold
//! (all, or any), do its actions in order. Rules run in their `position` order; a rule with
//! `stop` ends the round when it matched.
//!
//! Safety, by design:
//! * Only people trigger rules: what a rule does (assigning, changing the status…) never
//!   triggers another rule, so rules cannot loop. On top, a rule runs at most
//!   [`RUNS_PER_HOUR`] times an hour on one conversation (a customer's auto-responder answering
//!   a rule's reply cannot ping-pong forever).
//! * Everything a rule names (an inbox, a team, a canned reply, a member) is checked against
//!   the workspace when the rule is saved, and again when it runs (it may be gone by then:
//!   the action is skipped and the run says why).
//! * The "matches" condition uses the `regex` crate: linear time on any input, no
//!   backtracking, compiled with a small size limit.
//! * A rule failing never fails the customer's message or the agent's action that triggered
//!   it: the error goes to the rule's runs and to the log.

use super::*;

pub const TRIGGERS: &[&str] = &["conv.created", "msg.in", "conv.status", "conv.assigned", "conv.waiting", "sla.missed"];
/// How long a customer may wait before a `conv.waiting` rule (minutes; at most a week).
const AFTER_MIN: std::ops::RangeInclusive<i64> = 1..=10_080;
pub const MAX_RULES: i64 = 100;
const MAX_CONDITIONS: usize = 20;
const MAX_ACTIONS: usize = 10;
const MAX_WORDS: usize = 50;
const MAX_WORD: usize = 100;
const MAX_PATTERN: usize = 200;
const MAX_NOTE: usize = 2_000;
/// A rule runs at most this many times an hour on one conversation.
pub const RUNS_PER_HOUR: i64 = 3;
/// Runs kept per rule (the newest), for "last runs".
const KEEP_RUNS: i64 = 50;
const STATUSES: &[&str] = &["open", "pending", "snoozed", "resolved"];
const PRIORITIES: &[&str] = &["none", "low", "medium", "high", "urgent"];

fn field_err(key: &str) -> ApiError {
    bad(tx!("error.support_bad_field", key = key))
}

/// Text as conditions compare it: lower case, with Turkish dotted and dotless i read as i
/// ("İADE", "IADE" and "ıade" all match "iade").
pub fn fold(s: &str) -> String {
    s.to_lowercase().replace('\u{307}', "").replace('ı', "i")
}

fn compile(p: &str) -> Option<regex::Regex> {
    // Matched against folded text, case-insensitively.
    let p = p.replace(['İ', 'ı'], "i");
    regex::RegexBuilder::new(&p).case_insensitive(true).size_limit(1 << 16).dfa_size_limit(1 << 18).build().ok()
}

/// A compiled pattern, kept for the next message (at most 512 kept: rules' patterns are few).
fn pattern(p: &str) -> Option<regex::Regex> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<String, Option<regex::Regex>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(r) = cache.lock().unwrap().get(p) {
        return r.clone();
    }
    let r = compile(p);
    let mut c = cache.lock().unwrap();
    if c.len() >= 512 {
        c.clear();
    }
    c.insert(p.to_string(), r.clone());
    r
}

fn ids(v: Option<&Value>, key: &str) -> Result<Vec<i64>, ApiError> {
    let a = v.and_then(Value::as_array).filter(|a| !a.is_empty() && a.len() <= 50).ok_or_else(|| field_err(key))?;
    a.iter().map(|x| x.as_i64().ok_or_else(|| field_err(key))).collect()
}

fn words(v: Option<&Value>, key: &str, allowed: Option<&[&str]>) -> Result<Vec<String>, ApiError> {
    let a = v.and_then(Value::as_array).filter(|a| !a.is_empty() && a.len() <= MAX_WORDS).ok_or_else(|| field_err(key))?;
    let mut out = Vec::new();
    for w in a {
        let w = w.as_str().map(str::trim).filter(|w| !w.is_empty() && w.chars().count() <= MAX_WORD && !w.chars().any(char::is_control));
        let w = w.ok_or_else(|| field_err(key))?;
        if allowed.is_some_and(|al| !al.contains(&w)) {
            return Err(field_err(key));
        }
        out.push(if allowed.is_some() { w.to_string() } else { fold(w) });
    }
    Ok(out)
}

fn one_of<'a>(v: Option<&'a Value>, key: &str, allowed: &[&str]) -> Result<&'a str, ApiError> {
    v.and_then(Value::as_str).filter(|s| allowed.contains(s)).ok_or_else(|| field_err(key))
}

/// Checks a rule's conditions; returns them as stored: `[{field, op, value}]`.
fn clean_conditions(c: &Connection, ws: i64, v: &Value) -> Result<Value, ApiError> {
    let list = v.as_array().filter(|a| a.len() <= MAX_CONDITIONS).ok_or_else(|| field_err("conditions"))?;
    let mut out = Vec::new();
    for (i, x) in list.iter().enumerate() {
        let key = format!("conditions[{i}]");
        let field = x.get("field").and_then(Value::as_str).unwrap_or("");
        let op = x.get("op").and_then(Value::as_str).unwrap_or("");
        let val = x.get("value");
        let value: Value = match (field, op) {
            ("inbox", "in" | "not_in") => {
                let ids = ids(val, &key)?;
                for id in &ids {
                    inbox_check(c, ws, *id).map_err(|_| field_err(&key))?;
                }
                json!(ids)
            }
            ("team", "in" | "not_in") => {
                let ids = ids(val, &key)?;
                for id in &ids {
                    team_check(c, ws, *id).map_err(|_| field_err(&key))?;
                }
                json!(ids)
            }
            ("team" | "assignee", "is") => json!(one_of(val, &key, &["none", "any"])?),
            ("channel", "in" | "not_in") => json!(words(val, &key, Some(INBOX_KINDS))?),
            ("priority", "in" | "not_in") => json!(words(val, &key, Some(PRIORITIES))?),
            ("status", "in" | "not_in") => json!(words(val, &key, Some(STATUSES))?),
            ("text" | "subject" | "email", "contains" | "not_contains") => json!(words(val, &key, None)?),
            ("email", "ends_with") => json!(words(val, &key, None)?),
            ("text" | "subject", "matches") => {
                let p = val.and_then(Value::as_str).filter(|p| !p.is_empty() && p.chars().count() <= MAX_PATTERN).ok_or_else(|| field_err(&key))?;
                if pattern(p).is_none() {
                    return Err(bad(tx!("error.support_bad_pattern", key = key)));
                }
                json!(p)
            }
            ("hours", "is") => json!(one_of(val, &key, &["open", "closed"])?),
            ("label", "has" | "not_has") => json!(label(val.and_then(Value::as_str).ok_or_else(|| field_err(&key))?)?),
            // The workspace's own fields: `on` (contact | conversation) and `key` name one.
            ("attr", "is" | "is_not" | "set" | "not_set") => {
                let on = one_of(x.get("on"), &key, &["contact", "conversation"])?;
                let k = x.get("key").and_then(Value::as_str).unwrap_or("");
                super::more::field_of(c, ws, on, k)?.ok_or_else(|| field_err(&key))?;
                let v = match op {
                    "is" | "is_not" => json!(val.and_then(Value::as_str).map(str::trim).filter(|v| !v.is_empty() && v.chars().count() <= MAX_WORD).ok_or_else(|| field_err(&key))?),
                    _ => json!(true),
                };
                out.push(json!({"field": field, "op": op, "value": v, "on": on, "key": k}));
                continue;
            }
            _ => return Err(field_err(&key)),
        };
        out.push(json!({"field": field, "op": op, "value": value}));
    }
    Ok(Value::Array(out))
}

/// Checks a rule's actions; returns them as stored. A member is kept by id (usernames are
/// shown on the way out).
pub(super) fn clean_actions(c: &Connection, ws: i64, v: &Value) -> Result<Value, ApiError> {
    let list = v.as_array().filter(|a| !a.is_empty() && a.len() <= MAX_ACTIONS).ok_or_else(|| field_err("actions"))?;
    let mut out = Vec::new();
    for (i, x) in list.iter().enumerate() {
        let key = format!("actions[{i}]");
        let a = match x.get("type").and_then(Value::as_str).unwrap_or("") {
            "assign" => match (x.get("auto"), x.get("user")) {
                (Some(Value::Bool(true)), None) => {
                    let max = match x.get("max") {
                        None | Some(Value::Null) => Value::Null,
                        Some(m) => json!(m.as_i64().filter(|m| (1..=1000).contains(m)).ok_or_else(|| field_err(&key))?),
                    };
                    json!({"type": "assign", "auto": true, "max": max})
                }
                (None, Some(Value::Null)) => json!({"type": "assign", "user": null}),
                (None, Some(Value::String(n))) => {
                    let u = person(c, n)?;
                    match role_of(c, ws, u.id)? {
                        Some(r) if r >= Role::Agent => json!({"type": "assign", "user_id": u.id}),
                        Some(_) => return Err(bad(tx!("error.support_viewer_cannot_hold"))),
                        None => return Err(ApiError::new(code::NOT_FOUND, tx!("error.support_not_member", user = n))),
                    }
                }
                _ => return Err(field_err(&key)),
            },
            "team" => match x.get("team") {
                Some(Value::Null) => json!({"type": "team", "team": null}),
                Some(t) => {
                    let t = t.as_i64().ok_or_else(|| field_err(&key))?;
                    team_check(c, ws, t).map_err(|_| field_err(&key))?;
                    json!({"type": "team", "team": t})
                }
                None => return Err(field_err(&key)),
            },
            t @ ("label_add" | "label_remove") => {
                let a = x.get("labels").and_then(Value::as_array).filter(|a| !a.is_empty() && a.len() <= MAX_LABELS).ok_or_else(|| field_err(&key))?;
                let labels = a.iter().map(|l| l.as_str().ok_or_else(|| field_err(&key)).and_then(label)).collect::<Result<Vec<_>, _>>()?;
                json!({"type": t, "labels": labels})
            }
            "priority" => json!({"type": "priority", "priority": one_of(x.get("priority"), &key, PRIORITIES)?}),
            // Snoozing needs a time: not a rule's choice.
            "status" => json!({"type": "status", "status": one_of(x.get("status"), &key, &["open", "pending", "resolved"])?}),
            "reply" => {
                let id = x.get("canned").and_then(Value::as_i64).ok_or_else(|| field_err(&key))?;
                c.query_row_cached("SELECT 1 FROM sp_canned WHERE id = ?1 AND workspace_id = ?2", params![id, ws], |_| Ok(())).optional()?.ok_or_else(|| field_err(&key))?;
                json!({"type": "reply", "canned": id})
            }
            "note" => {
                let t = x.get("text").and_then(Value::as_str).map(|t| t.trim().replace('\r', "")).unwrap_or_default();
                if t.is_empty() || t.chars().count() > MAX_NOTE || t.chars().any(|c| c.is_control() && c != '\n') {
                    return Err(field_err(&key));
                }
                json!({"type": "note", "text": t})
            }
            // Outside the server only to an address the workspace's admins entered and signed for.
            "webhook" => {
                let id = x.get("webhook").and_then(Value::as_i64).filter(|id| super::hooks::exists(c, ws, *id)).ok_or_else(|| field_err(&key))?;
                json!({"type": "webhook", "webhook": id})
            }
            // Mail goes to members only, at the address of their account: rules must not turn
            // the server into something that mails strangers.
            "email" => {
                let n = x.get("user").and_then(Value::as_str).ok_or_else(|| field_err(&key))?;
                let u = person(c, n)?;
                if role_of(c, ws, u.id)?.is_none() {
                    return Err(ApiError::new(code::NOT_FOUND, tx!("error.support_not_member", user = n)));
                }
                let t = x.get("text").and_then(Value::as_str).map(|t| t.trim().replace('\r', "")).unwrap_or_default();
                if t.chars().count() > MAX_NOTE || t.chars().any(|c| c.is_control() && c != '\n') {
                    return Err(field_err(&key));
                }
                json!({"type": "email", "user_id": u.id, "text": t})
            }
            "ai" => json!({"type": "ai", "options": super::ai::clean_options(c, ws, x.get("options"), &key)?}),
            _ => return Err(field_err(&key)),
        };
        out.push(a);
    }
    Ok(Value::Array(out))
}

/// Actions as answers show them: members by username.
pub(super) fn actions_out(c: &Connection, actions: &str) -> Result<Value, ApiError> {
    let mut v: Value = serde_json::from_str(actions).unwrap_or_else(|_| json!([]));
    for a in v.as_array_mut().into_iter().flatten() {
        if let Some(id) = a.get("user_id").and_then(Value::as_i64) {
            let name = username(c, Some(id))?;
            let o = a.as_object_mut().unwrap();
            o.remove("user_id");
            o.insert("user".into(), name);
        }
    }
    Ok(v)
}

const RULE_COLS: &str = "id, name, enabled, trigger, match_any, conditions, actions, stop, position, runs, last_run, created, updated, after_min";

fn rule_from(c: &Connection, r: &rusqlite::Row) -> Result<Value, ApiError> {
    let actions: String = r.get(6)?;
    Ok(json!({
        "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "enabled": r.get::<_, bool>(2)?,
        "trigger": r.get::<_, String>(3)?, "match": if r.get::<_, bool>(4)? { "any" } else { "all" },
        "conditions": serde_json::from_str::<Value>(&r.get::<_, String>(5)?).unwrap_or_else(|_| json!([])),
        "actions": actions_out(c, &actions)?, "stop": r.get::<_, bool>(7)?, "position": r.get::<_, i64>(8)?,
        "runs": r.get::<_, i64>(9)?, "last_run": r.get::<_, Option<i64>>(10)?,
        "created": r.get::<_, i64>(11)?, "updated": r.get::<_, i64>(12)?, "after": r.get::<_, Option<i64>>(13)?,
    }))
}

fn rule_rows(c: &Connection, ws: i64) -> Result<Vec<Value>, ApiError> {
    let mut st = c.prepare_cached(&format!("SELECT {RULE_COLS} FROM sp_rules WHERE workspace_id = ?1 ORDER BY position, id"))?;
    let mut rows = st.query([ws])?;
    let mut out = Vec::new();
    while let Some(r) = rows.next()? {
        out.push(rule_from(c, r)?);
    }
    Ok(out)
}

fn rule_check(c: &Connection, ws: i64, id: i64) -> Result<(), ApiError> {
    c.query_row_cached("SELECT 1 FROM sp_rules WHERE id = ?1 AND workspace_id = ?2", params![id, ws], |_| Ok(())).optional()?.ok_or_else(not_found).map(|_| ())
}

/// The new list, to the workspace's admins (only they see rules).
fn rules_event(app: &App, c: &Connection, ws: i64) -> Result<Vec<Value>, ApiError> {
    let rules = rule_rows(c, ws)?;
    let admins: Vec<i64> = c
        .prepare_cached("SELECT user_id FROM sp_members WHERE workspace_id = ?1 AND role IN ('admin', 'owner')")?
        .query_map([ws], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    app.hub.send_users(&admins, &event("support.rules", json!({"ws": ws, "rules": rules})), None);
    Ok(rules)
}

/// `support.rule.list {ws}` → `{rules}` (admins).
pub(super) fn rule_list(app: &App, me: &AuthUser, p: &Value) -> R {
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    Ok(json!({"rules": rule_rows(&c, ws.id)?}))
}

/// `support.rule.create {ws, name, trigger, match?, conditions?, actions, enabled?, stop?}` and
/// `support.rule.update {ws, rule, …the same, each optional}`.
pub(super) fn rule_save(app: &App, me: &AuthUser, p: &Value, id: Option<i64>) -> R {
    let nm = match p.get("name") {
        Some(_) => Some(name(p, "name")?),
        None => None,
    };
    let trigger = match p.get("trigger") {
        Some(t) => Some(one_of(Some(t), "trigger", TRIGGERS)?.to_string()),
        None => None,
    };
    let any = match p.get("match") {
        Some(m) => Some(one_of(Some(m), "match", &["all", "any"])? == "any"),
        None => None,
    };
    let flag = |k: &str| -> Result<Option<bool>, ApiError> {
        match p.get(k) {
            None => Ok(None),
            Some(v) => v.as_bool().map(Some).ok_or_else(|| field_err(k)),
        }
    };
    let (enabled, stop) = (flag("enabled")?, flag("stop")?);
    let after = match p.get("after") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_i64().filter(|m| AFTER_MIN.contains(m)).ok_or_else(|| field_err("after"))?),
    };
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    let conditions = p.get("conditions").map(|v| clean_conditions(&c, ws.id, v)).transpose()?;
    let actions = p.get("actions").map(|v| clean_actions(&c, ws.id, v)).transpose()?;
    let now = now_ms();
    let tx = c.unchecked_transaction()?;
    let rid = match id {
        None => {
            let (Some(nm), Some(trigger), Some(actions)) = (&nm, &trigger, &actions) else {
                let missing = if nm.is_none() { "name" } else if trigger.is_none() { "trigger" } else { "actions" };
                return Err(bad(tx!("error.field_required", key = missing)));
            };
            let n: i64 = tx.query_row_cached("SELECT COUNT(*) FROM sp_rules WHERE workspace_id = ?1", [ws.id], |r| r.get(0))?;
            if n >= MAX_RULES {
                return Err(ApiError::new(code::TOO_LARGE, tx!("error.support_too_many_rules", max = MAX_RULES)));
            }
            let pos: i64 = tx.query_row_cached("SELECT COALESCE(MAX(position), 0) + 1 FROM sp_rules WHERE workspace_id = ?1", [ws.id], |r| r.get(0))?;
            tx.execute(
                "INSERT INTO sp_rules (workspace_id, name, enabled, trigger, match_any, conditions, actions, stop, position, created, updated, after_min)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10, ?11)",
                params![
                    ws.id, nm, enabled.unwrap_or(true), trigger, any.unwrap_or(false),
                    conditions.clone().unwrap_or_else(|| json!([])).to_string(), actions.to_string(), stop.unwrap_or(false), pos, now, after
                ],
            )?;
            tx.last_insert_rowid()
        }
        Some(id) => {
            rule_check(&tx, ws.id, id)?;
            let sets: [(&str, Option<Box<dyn ToSql>>); 8] = [
                ("after_min", after.map(|v| Box::new(v) as Box<dyn ToSql>)),
                ("name", nm.clone().map(|v| Box::new(v) as Box<dyn ToSql>)),
                ("trigger", trigger.clone().map(|v| Box::new(v) as Box<dyn ToSql>)),
                ("match_any", any.map(|v| Box::new(v) as Box<dyn ToSql>)),
                ("conditions", conditions.as_ref().map(|v| Box::new(v.to_string()) as Box<dyn ToSql>)),
                ("actions", actions.as_ref().map(|v| Box::new(v.to_string()) as Box<dyn ToSql>)),
                ("enabled", enabled.map(|v| Box::new(v) as Box<dyn ToSql>)),
                ("stop", stop.map(|v| Box::new(v) as Box<dyn ToSql>)),
            ];
            for (col, v) in sets {
                if let Some(v) = v {
                    tx.execute(&format!("UPDATE sp_rules SET {col} = ?1, updated = ?2 WHERE id = ?3 AND workspace_id = ?4"), params![v, now, id, ws.id])?;
                }
            }
            id
        }
    };
    let incomplete: bool = tx.query_row_cached("SELECT trigger = 'conv.waiting' AND after_min IS NULL FROM sp_rules WHERE id = ?1", [rid], |r| r.get(0))?;
    if incomplete {
        return Err(bad(tx!("error.field_required", key = "after")));
    }
    audit(&tx, ws.id, me.id, if id.is_some() { "rule.update" } else { "rule.create" }, json!({"rule": rid, "name": nm}))?;
    tx.commit()?;
    let rule = rule_rows(&c, ws.id)?.into_iter().find(|r| r["id"] == rid).unwrap_or(Value::Null);
    rules_event(app, &c, ws.id)?;
    Ok(json!({"rule": rule}))
}

/// `support.rule.delete {ws, rule}`.
pub(super) fn rule_delete(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = id_of(p, "rule")?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    rule_check(&c, ws.id, id)?;
    let name: String = c.query_row_cached("SELECT name FROM sp_rules WHERE id = ?1", [id], |r| r.get(0))?;
    c.execute("DELETE FROM sp_rules WHERE id = ?1 AND workspace_id = ?2", params![id, ws.id])?;
    audit(&c, ws.id, me.id, "rule.delete", json!({"rule": id, "name": name}))?;
    rules_event(app, &c, ws.id)?;
    Ok(json!({}))
}

/// `support.rule.order {ws, rules: [id]}`: every rule of the workspace, once, in the new order.
pub(super) fn rule_order(app: &App, me: &AuthUser, p: &Value) -> R {
    let order: Vec<i64> = p
        .get("rules")
        .and_then(Value::as_array)
        .filter(|a| a.len() as i64 <= MAX_RULES)
        .and_then(|a| a.iter().map(Value::as_i64).collect::<Option<_>>())
        .ok_or_else(|| field_err("rules"))?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    let mut have: Vec<i64> = c.prepare_cached("SELECT id FROM sp_rules WHERE workspace_id = ?1")?.query_map([ws.id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let mut given = order.clone();
    have.sort_unstable();
    given.sort_unstable();
    if have != given {
        return Err(field_err("rules"));
    }
    let tx = c.unchecked_transaction()?;
    for (i, id) in order.iter().enumerate() {
        tx.execute("UPDATE sp_rules SET position = ?1 WHERE id = ?2 AND workspace_id = ?3", params![i as i64 + 1, id, ws.id])?;
    }
    tx.commit()?;
    Ok(json!({"rules": rules_event(app, &c, ws.id)?}))
}

/// `support.rule.runs {ws, rule}` → `{runs: [{conversation, at, result}]}`, newest first.
pub(super) fn rule_runs(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = id_of(p, "rule")?;
    let c = app.db.lock().unwrap();
    let ws = access(&c, me.id, p, Role::Admin)?;
    rule_check(&c, ws.id, id)?;
    let runs: Vec<Value> = c
        .prepare_cached("SELECT conversation_id, at, result FROM sp_rule_runs WHERE rule_id = ?1 ORDER BY id DESC LIMIT ?2")?
        .query_map(params![id, KEEP_RUNS], |r| {
            let res: String = r.get(2)?;
            Ok(json!({"conversation": r.get::<_, Option<i64>>(0)?, "at": r.get::<_, i64>(1)?, "result": serde_json::from_str::<Value>(&res).unwrap_or(Value::Null)}))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(json!({"runs": runs}))
}

// ------------------------------------------------------------------ running

/// What the conditions look at.
struct Facts {
    inbox: i64,
    channel: String,
    text: String,
    subject: String,
    email: String,
    open_hours: bool,
    priority: String,
    status: String,
    labels: Vec<String>,
    assignee: Option<i64>,
    team: Option<i64>,
    /// The customer's and the conversation's own fields.
    attrs: (Value, Value),
}

fn facts(c: &Connection, ws: i64, conv: i64, text: &str) -> rusqlite::Result<Option<Facts>> {
    let row = c
        .query_row_cached(
            "SELECT v.inbox_id, i.kind, v.subject, k.email, v.priority, v.status, v.assignee_id, v.team_id, k.attrs, v.attrs
             FROM sp_conversations v JOIN sp_inboxes i ON i.id = v.inbox_id JOIN sp_contacts k ON k.id = v.contact_id
             WHERE v.id = ?1 AND v.workspace_id = ?2",
            params![conv, ws],
            |r| {
                Ok(Facts {
                    inbox: r.get(0)?,
                    channel: r.get(1)?,
                    text: fold(text),
                    subject: fold(&r.get::<_, String>(2)?),
                    email: fold(&r.get::<_, String>(3)?),
                    open_hours: true,
                    priority: r.get(4)?,
                    status: r.get(5)?,
                    labels: vec![],
                    assignee: r.get(6)?,
                    team: r.get(7)?,
                    attrs: (serde_json::from_str(&r.get::<_, String>(8)?).unwrap_or_default(), serde_json::from_str(&r.get::<_, String>(9)?).unwrap_or_default()),
                })
            },
        )
        .optional()?;
    let Some(mut f) = row else { return Ok(None) };
    f.labels = c.prepare_cached("SELECT label FROM sp_conv_labels WHERE conversation_id = ?1")?.query_map([conv], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let settings: String = c.query_row_cached("SELECT settings FROM sp_workspaces WHERE id = ?1", [ws], |r| r.get(0))?;
    let settings: Value = serde_json::from_str(&settings).unwrap_or_default();
    f.open_hours = crate::support_sla::Hours::of(&settings).map(|h| h.open_at(now_ms())).unwrap_or(true);
    Ok(Some(f))
}

fn strs(v: &Value) -> impl Iterator<Item = &str> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str)
}

fn holds(cond: &Value, f: &Facts) -> bool {
    let v = &cond["value"];
    let has_id = |id: Option<i64>| id.is_some_and(|id| v.as_array().is_some_and(|a| a.iter().any(|x| x.as_i64() == Some(id))));
    let has_str = |s: &str| strs(v).any(|x| x == s);
    let text_of = |field: &str| match field {
        "text" => f.text.as_str(),
        "subject" => f.subject.as_str(),
        _ => f.email.as_str(),
    };
    match (cond["field"].as_str().unwrap_or(""), cond["op"].as_str().unwrap_or("")) {
        ("inbox", "in") => has_id(Some(f.inbox)),
        ("inbox", "not_in") => !has_id(Some(f.inbox)),
        ("attr", op) => {
            let own = if cond["on"] == "conversation" { &f.attrs.1 } else { &f.attrs.0 };
            let now = super::more::plain(&own[cond["key"].as_str().unwrap_or("")]);
            match op {
                "is" => fold(&now) == fold(v.as_str().unwrap_or("")),
                "is_not" => fold(&now) != fold(v.as_str().unwrap_or("")),
                "set" => !now.is_empty(),
                _ => now.is_empty(),
            }
        }
        ("team", "in") => has_id(f.team),
        ("team", "not_in") => !has_id(f.team),
        ("team", "is") => (v == "any") == f.team.is_some(),
        ("assignee", "is") => (v == "any") == f.assignee.is_some(),
        ("channel", "in") => has_str(&f.channel),
        ("channel", "not_in") => !has_str(&f.channel),
        ("priority", "in") => has_str(&f.priority),
        ("priority", "not_in") => !has_str(&f.priority),
        ("status", "in") => has_str(&f.status),
        ("status", "not_in") => !has_str(&f.status),
        (field, "contains") => strs(v).any(|w| text_of(field).contains(w)),
        (field, "not_contains") => !strs(v).any(|w| text_of(field).contains(w)),
        ("email", "ends_with") => strs(v).any(|w| f.email.ends_with(w)),
        (field, "matches") => v.as_str().and_then(pattern).is_some_and(|re| re.is_match(text_of(field))),
        ("hours", "is") => (v == "open") == f.open_hours,
        ("label", "has") => v.as_str().is_some_and(|l| f.labels.iter().any(|x| x.eq_ignore_ascii_case(l))),
        ("label", "not_has") => !v.as_str().is_some_and(|l| f.labels.iter().any(|x| x.eq_ignore_ascii_case(l))),
        _ => false,
    }
}

/// What a round changed, sent once it is written.
#[derive(Default)]
struct Out {
    messages: Vec<i64>,
    /// Widget replies to deliver: (contact, message, text).
    widget: Vec<(i64, i64, String)>,
    changed: bool,
    /// A rule resolved the conversation: the satisfaction survey may follow.
    resolved: bool,
    /// Mail to members: (address, the rule's text, the rule's name).
    mails: Vec<(String, String, String)>,
    /// Conversations to sort: (the rule's name, its options).
    sort: Vec<(String, Value)>,
}

/// The assistant sorted a conversation for a rule: its label, and its team if it has one.
pub(super) fn sorted(app: &App, c: &Connection, ws: i64, conv: i64, rule: &str, label: &str, team: Option<i64>) -> Result<(), ApiError> {
    let Some(mut f) = facts(c, ws, conv, "")? else { return Ok(()) };
    let mut out = Out::default();
    let on = On { ws, conv, rule };
    let tx = c.unchecked_transaction()?;
    act(app, &tx, &on, &json!({"type": "label_add", "labels": [label]}), &mut f, &mut out)?;
    if team.is_some() {
        act(app, &tx, &on, &json!({"type": "team", "team": team}), &mut f, &mut out)?;
    }
    tx.commit()?;
    for m in &out.messages {
        send_msg_event(app, c, ws, &msg_row(c, ws, *m)?)?;
    }
    conv_event(app, c, ws, &conv_row(c, ws, conv)?)
}

/// Mails what the rules asked for, outside the caller's time. The customer's words stay out
/// of it: mail is not a place for them, the conversation is one tap away.
fn send_mails(app: &App, c: &Connection, ws: i64, conv: i64, mails: Vec<(String, String, String)>) -> Result<(), ApiError> {
    let (name, settings, who, inbox): (String, String, String, String) = c.query_row_cached(
        "SELECT w.name, w.settings, CASE WHEN k.name <> '' THEN k.name WHEN k.email <> '' THEN k.email ELSE k.phone END, i.name
         FROM sp_conversations v JOIN sp_workspaces w ON w.id = v.workspace_id JOIN sp_contacts k ON k.id = v.contact_id JOIN sp_inboxes i ON i.id = v.inbox_id
         WHERE v.id = ?1 AND v.workspace_id = ?2",
        params![conv, ws],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    let en = serde_json::from_str::<Value>(&settings).is_ok_and(|s| s["lang"] == "en");
    let lang = if en { crate::i18n::EN } else { crate::i18n::TR };
    let sender = app.letter_sender();
    let Ok(rt) = tokio::runtime::Handle::try_current() else { return Ok(()) };
    for (to, text, rule) in mails {
        // One line in the subject, whatever the names hold.
        let subject: String = format!("[{name}] {rule}").chars().map(|c| if c.is_control() { ' ' } else { c }).take(150).collect();
        let word = |k: &str| crate::i18n::t(lang, &format!("letter.rule.{k}"), Some(&json!({"name": name, "rule": rule})));
        let letter = crate::letters::Letter {
            subject,
            title: rule.clone(),
            hello: text,
            facts: vec![(word("customer"), who.clone()), (word("channel"), inbox.clone()), (word("conversation"), format!("#{conv}"))],
            button: Some((word("button"), app.public_url())),
            notes: vec![word("why")],
            ..Default::default()
        }
        .draw(lang, &sender);
        let mailer = app.mailer();
        rt.spawn(async move {
            if let Err(e) = mailer.send(&to, &letter).await {
                tracing::warn!(ws, conv, "support rule mail: {e}");
            }
        });
    }
    Ok(())
}

/// The least busy agent who is available and connected (of the conversation's team, if it
/// has one), oldest automatic assignment first on a tie. `max`: open conversations a person
/// may hold.
fn pick_agent(app: &App, c: &Connection, ws: i64, conv: i64, team: Option<i64>, max: Option<i64>) -> rusqlite::Result<Option<i64>> {
    let rows: Vec<(i64, i64)> = c
        .prepare_cached(&format!(
            "SELECT m.user_id,
                    (SELECT COUNT(*) FROM sp_conversations v WHERE v.workspace_id = m.workspace_id AND v.assignee_id = m.user_id AND v.status IN ('open', 'pending')) AS load
             FROM sp_members m JOIN sp_conversations t ON t.id = ?3 JOIN sp_inboxes i ON i.id = t.inbox_id
             WHERE m.workspace_id = ?1 AND m.role IN ('agent', 'admin', 'owner') AND m.availability = 'online' AND {SEES}
               AND (?2 IS NULL OR m.user_id IN (SELECT user_id FROM sp_team_members WHERE team_id = ?2))
             ORDER BY load, COALESCE(m.last_auto, 0), m.user_id"
        ))?
        .query_map(params![ws, team, conv], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows.into_iter().filter(|(_, load)| max.is_none_or(|m| *load < m)).map(|(u, _)| u).find(|u| app.hub.is_online(*u)))
}

fn sys(c: &Connection, ws: i64, conv: i64, rule: &str, what: Value, out: &mut Out) -> Result<(), ApiError> {
    let mut what = what;
    what["by"] = Value::Null;
    what["rule"] = json!(rule);
    let inbox: i64 = c.query_row_cached("SELECT inbox_id FROM sp_conversations WHERE id = ?1 AND workspace_id = ?2", params![conv, ws], |r| r.get(0))?;
    c.prepare_cached("INSERT INTO sp_messages (workspace_id, conversation_id, inbox_id, kind, body, created) VALUES (?1, ?2, ?3, 'system', ?4, ?5)")?
        .execute(params![ws, conv, inbox, what.to_string(), now_ms()])?;
    out.messages.push(c.last_insert_rowid());
    Ok(())
}

/// One action. `Ok(None)`: done; `Ok(Some(why))`: skipped, and why.
/// The conversation a rule is acting on, and the rule's name (for system lines).
struct On<'a> {
    ws: i64,
    conv: i64,
    rule: &'a str,
}

fn act(app: &App, c: &Connection, on: &On, a: &Value, f: &mut Facts, out: &mut Out) -> Result<Option<&'static str>, ApiError> {
    let (ws, conv, rule) = (on.ws, on.conv, on.rule);
    let now = now_ms();
    match a["type"].as_str().unwrap_or("") {
        "assign" => {
            let user = if a["auto"] == true {
                match pick_agent(app, c, ws, conv, f.team, a["max"].as_i64())? {
                    Some(u) => {
                        c.execute("UPDATE sp_members SET last_auto = ?1 WHERE workspace_id = ?2 AND user_id = ?3", params![now, ws, u])?;
                        Some(u)
                    }
                    None => return Ok(Some("nobody_available")),
                }
            } else if let Some(u) = a["user_id"].as_i64() {
                match role_of(c, ws, u)? {
                    Some(r) if r >= Role::Agent => {
                        let inbox: i64 = c.query_row_cached("SELECT inbox_id FROM sp_conversations WHERE id = ?1 AND workspace_id = ?2", params![conv, ws], |r| r.get(0))?;
                        if !sees(c, ws, inbox, u)? {
                            return Ok(Some("cannot_see"));
                        }
                        Some(u)
                    }
                    _ => return Ok(Some("not_member")),
                }
            } else {
                None
            };
            if user == f.assignee {
                return Ok(Some("unchanged"));
            }
            c.execute("UPDATE sp_conversations SET assignee_id = ?1, updated = ?2 WHERE id = ?3 AND workspace_id = ?4", params![user, now, conv, ws])?;
            f.assignee = user;
            sys(c, ws, conv, rule, json!({"event": "assigned", "user": username(c, user)?, "team": null}), out)?;
        }
        "team" => {
            let t = a["team"].as_i64();
            if let Some(t) = t {
                if team_check(c, ws, t).is_err() {
                    return Ok(Some("no_team"));
                }
            }
            if t == f.team {
                return Ok(Some("unchanged"));
            }
            c.execute("UPDATE sp_conversations SET team_id = ?1, updated = ?2 WHERE id = ?3 AND workspace_id = ?4", params![t, now, conv, ws])?;
            f.team = t;
            sys(c, ws, conv, rule, json!({"event": "assigned", "user": null, "team": t}), out)?;
        }
        "label_add" => {
            for l in strs(&a["labels"]) {
                if f.labels.len() >= MAX_LABELS {
                    return Ok(Some("too_many_labels"));
                }
                if c.execute("INSERT OR IGNORE INTO sp_conv_labels (conversation_id, label) VALUES (?1, ?2)", params![conv, l])? > 0 {
                    f.labels.push(l.to_string());
                }
            }
        }
        "label_remove" => {
            for l in strs(&a["labels"]) {
                c.execute("DELETE FROM sp_conv_labels WHERE conversation_id = ?1 AND label = ?2", params![conv, l])?;
                f.labels.retain(|x| x != l);
            }
        }
        "priority" => {
            let p = a["priority"].as_str().unwrap_or("none");
            if p == f.priority {
                return Ok(Some("unchanged"));
            }
            c.execute("UPDATE sp_conversations SET priority = ?1, updated = ?2 WHERE id = ?3 AND workspace_id = ?4", params![p, now, conv, ws])?;
            f.priority = p.to_string();
        }
        "status" => {
            let s = a["status"].as_str().unwrap_or("open");
            if s == f.status {
                return Ok(Some("unchanged"));
            }
            c.execute(
                "UPDATE sp_conversations SET status = ?1, snooze_until = NULL, updated = ?2,
                     resolved_at = CASE WHEN ?1 = 'resolved' THEN ?2 ELSE NULL END
                 WHERE id = ?3 AND workspace_id = ?4",
                params![s, now, conv, ws],
            )?;
            f.status = s.to_string();
            out.resolved = s == "resolved";
            sys(c, ws, conv, rule, json!({"event": "status", "status": s, "snooze_until": null}), out)?;
        }
        "reply" => {
            let Some(text) = c
                .query_row_cached("SELECT body FROM sp_canned WHERE id = ?1 AND workspace_id = ?2", params![a["canned"].as_i64(), ws], |r| r.get::<_, String>(0))
                .optional()?
            else {
                return Ok(Some("no_canned"));
            };
            let text = super::more::fill(c, ws, conv, None, &text)?;
            let (inbox, kind, contact): (i64, String, i64) = c.query_row_cached(
                "SELECT v.inbox_id, i.kind, v.contact_id FROM sp_conversations v JOIN sp_inboxes i ON i.id = v.inbox_id WHERE v.id = ?1 AND v.workspace_id = ?2",
                params![conv, ws],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
            let widget = kind == "widget";
            // Sent by the workspace itself, like the out-of-hours reply: not an agent's reply.
            c.execute(
                "INSERT INTO sp_messages (workspace_id, conversation_id, inbox_id, kind, body, delivery, created, auto) VALUES (?1, ?2, ?3, 'out', ?4, ?5, ?6, 1)",
                params![ws, conv, inbox, text, if widget { "sent" } else { "queued" }, now],
            )?;
            let mid = c.last_insert_rowid();
            out.messages.push(mid);
            if widget {
                out.widget.push((contact, mid, text));
            }
        }
        "note" => {
            let inbox: i64 = c.query_row_cached("SELECT inbox_id FROM sp_conversations WHERE id = ?1 AND workspace_id = ?2", params![conv, ws], |r| r.get(0))?;
            let text = super::more::fill(c, ws, conv, None, a["text"].as_str().unwrap_or(""))?;
            c.execute(
                "INSERT INTO sp_messages (workspace_id, conversation_id, inbox_id, kind, body, created) VALUES (?1, ?2, ?3, 'note', ?4, ?5)",
                params![ws, conv, inbox, text, now],
            )?;
            out.messages.push(c.last_insert_rowid());
        }
        // Answers later (`sorted`): the model must not hold up the customer's message.
        "ai" => {
            out.sort.push((rule.to_string(), a["options"].clone()));
            return Ok(if super::ai::on(app, c, ws) { None } else { Some("ai_off") });
        }
        "webhook" => return super::hooks::from_rule(app, c, ws, conv, a["webhook"].as_i64().unwrap_or(0), rule),
        "email" => {
            let Some(u) = a["user_id"].as_i64() else { return Ok(Some("not_member")) };
            if role_of(c, ws, u)?.is_none() {
                return Ok(Some("not_member"));
            }
            let Some(u) = db::user_by_id(c, u)?.filter(|u| u.verified && !u.email.is_empty()) else { return Ok(Some("no_mail")) };
            if app.mailer().logs_only() {
                return Ok(Some("no_mail"));
            }
            if !app.support_hooks.mail_allowed(ws, now) {
                return Ok(Some("mail_limit"));
            }
            out.mails.push((u.email, a["text"].as_str().unwrap_or("").to_string(), rule.to_string()));
            // Nothing in the conversation changed.
            return Ok(None);
        }
        _ => return Ok(Some("unknown")),
    }
    out.changed = true;
    Ok(None)
}

/// Runs the workspace's enabled rules for these triggers on a conversation, in order, and
/// tells the workspace what changed. `text`: the customer's message, for `msg.in` and
/// `conv.created`. Never fails its caller: errors are logged and kept in the rule's runs.
pub fn run(app: &App, c: &Connection, ws: i64, conv: i64, triggers: &[&str], text: &str) {
    if let Err(e) = run_inner(app, c, ws, conv, triggers, text, None) {
        tracing::warn!(ws, conv, "support rules: {}", e.msg);
    }
}

/// `conv.waiting` rules (every 30 s): conversations whose customer has waited as long as the
/// rule says, once for each wait.
pub fn waiting_tick(app: &App) {
    let c = app.db.lock().unwrap();
    if let Err(e) = waiting_run(app, &c, now_ms()) {
        tracing::warn!("support waiting rules: {}", e.msg);
    }
}

pub(super) fn waiting_run(app: &App, c: &Connection, now: i64) -> Result<(), ApiError> {
    let rules: Vec<(i64, i64, i64)> = c
        .prepare_cached("SELECT id, workspace_id, after_min FROM sp_rules WHERE trigger = 'conv.waiting' AND enabled = 1 AND after_min IS NOT NULL ORDER BY workspace_id, position, id")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (rule, ws, after) in rules {
        // Waiting since their first message after the last answer (the bot's count, the
        // workspace's automatic ones do not), as the SLA sees it.
        let due: Vec<(i64, i64)> = c
            .prepare_cached(
                "SELECT t.id, t.since FROM (
                     SELECT v.id, (SELECT MIN(m.created) FROM sp_messages m WHERE m.conversation_id = v.id AND m.kind = 'in'
                         AND m.id > COALESCE((SELECT MAX(o.id) FROM sp_messages o WHERE o.conversation_id = v.id AND o.kind = 'out' AND (o.auto = 0 OR o.bot = 1)), 0)) AS since
                     FROM sp_conversations v WHERE v.workspace_id = ?1 AND v.status = 'open') t
                 WHERE t.since IS NOT NULL AND t.since <= ?2
                   AND NOT EXISTS (SELECT 1 FROM sp_rule_waits w WHERE w.rule_id = ?3 AND w.conversation_id = t.id AND w.since >= t.since)
                 LIMIT 200",
            )?
            .query_map(params![ws, now - after * 60_000, rule], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (conv, since) in due {
            // Counted before it runs: a rule that fails is not tried for ever.
            c.execute("INSERT INTO sp_rule_waits (rule_id, conversation_id, since) VALUES (?1, ?2, ?3) ON CONFLICT DO UPDATE SET since = excluded.since", params![rule, conv, since])?;
            if let Err(e) = run_inner(app, c, ws, conv, &["conv.waiting"], "", Some(rule)) {
                tracing::warn!(ws, conv, rule, "support waiting rule: {}", e.msg);
            }
        }
    }
    Ok(())
}

fn run_inner(app: &App, c: &Connection, ws: i64, conv: i64, triggers: &[&str], text: &str, only: Option<i64>) -> Result<(), ApiError> {
    let mut out = Out::default();
    let mut facts_now: Option<Facts> = None;
    'triggers: for trig in triggers {
        let rules: Vec<(i64, String, bool, String, String, bool)> = c
            .prepare_cached("SELECT id, name, match_any, conditions, actions, stop FROM sp_rules WHERE workspace_id = ?1 AND trigger = ?2 AND enabled = 1 ORDER BY position, id")?
            .query_map(params![ws, trig], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?
            .collect::<rusqlite::Result<_>>()?;
        if rules.is_empty() {
            continue;
        }
        if facts_now.is_none() {
            facts_now = facts(c, ws, conv, text)?;
        }
        let Some(f) = facts_now.as_mut() else { return Ok(()) };
        for (rid, name, any, conds, actions, stop) in rules {
            let conds: Value = serde_json::from_str(&conds).unwrap_or_else(|_| json!([]));
            let list = conds.as_array().map(Vec::as_slice).unwrap_or(&[]);
            let matched = list.is_empty() || if any { list.iter().any(|x| holds(x, f)) } else { list.iter().all(|x| holds(x, f)) };
            if !matched || only.is_some_and(|o| o != rid) {
                continue;
            }
            let now = now_ms();
            let recent: i64 = c.query_row_cached(
                "SELECT COUNT(*) FROM sp_rule_runs WHERE rule_id = ?1 AND conversation_id = ?2 AND at > ?3",
                params![rid, conv, now - 3_600_000],
                |r| r.get(0),
            )?;
            let tx = c.unchecked_transaction()?;
            let result = if recent >= RUNS_PER_HOUR {
                json!({"trigger": trig, "limited": true})
            } else {
                let actions: Value = serde_json::from_str(&actions).unwrap_or_else(|_| json!([]));
                let mut done = Vec::new();
                for a in actions.as_array().into_iter().flatten() {
                    let r = act(app, &tx, &On { ws, conv, rule: &name }, a, f, &mut out)?;
                    done.push(json!({"type": a["type"], "skipped": r}));
                }
                json!({"trigger": trig, "actions": done})
            };
            tx.execute("INSERT INTO sp_rule_runs (rule_id, conversation_id, at, result) VALUES (?1, ?2, ?3, ?4)", params![rid, conv, now, result.to_string()])?;
            tx.execute(
                "DELETE FROM sp_rule_runs WHERE rule_id = ?1 AND id <= (SELECT id FROM sp_rule_runs WHERE rule_id = ?1 ORDER BY id DESC LIMIT 1 OFFSET ?2)",
                params![rid, KEEP_RUNS],
            )?;
            tx.execute("UPDATE sp_rules SET runs = runs + 1, last_run = ?1 WHERE id = ?2", params![now, rid])?;
            if result["limited"] != true {
                crate::support_sla::recompute(&tx, ws, conv)?;
            }
            tx.commit()?;
            if stop {
                break 'triggers;
            }
        }
    }
    for (rule, options) in std::mem::take(&mut out.sort) {
        super::ai::sort(app, c, ws, conv, &rule, &options);
    }
    if !out.mails.is_empty() {
        send_mails(app, c, ws, conv, std::mem::take(&mut out.mails))?;
    }
    if !out.changed {
        return Ok(());
    }
    let (inbox_name,): (String,) = c.query_row_cached(
        "SELECT i.name FROM sp_conversations v JOIN sp_inboxes i ON i.id = v.inbox_id WHERE v.id = ?1 AND v.workspace_id = ?2",
        params![conv, ws],
        |r| Ok((r.get(0)?,)),
    )?;
    for m in &out.messages {
        send_msg_event(app, c, ws, &msg_row(c, ws, *m)?)?;
    }
    for (contact, mid, text) in &out.widget {
        crate::widget::deliver(app, c, *contact, *mid, None, &inbox_name, text, now_ms());
    }
    let cv = conv_row(c, ws, conv)?;
    conv_event(app, c, ws, &cv)?;
    if out.resolved && cv["status"] == "resolved" {
        super::csat::on_resolved(app, c, ws, conv);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f() -> Facts {
        Facts {
            inbox: 3,
            channel: "whatsapp".into(),
            text: fold("Merhaba, İADE etmek istiyorum"),
            subject: String::new(),
            email: "ayse@dukkan.com".into(),
            open_hours: false,
            priority: "none".into(),
            status: "open".into(),
            labels: vec!["VIP".into()],
            assignee: None,
            team: Some(2),
            attrs: (json!({"uye": "Altın", "no": 12}), json!({})),
        }
    }

    fn c(field: &str, op: &str, value: Value) -> Value {
        json!({"field": field, "op": op, "value": value})
    }

    #[test]
    fn conditions() {
        let f = f();
        assert!(holds(&c("text", "contains", json!(["iade"])), &f), "Turkish İ folds to i");
        assert!(holds(&c("text", "not_contains", json!(["fatura"])), &f));
        assert!(holds(&c("text", "matches", json!(r"\bmerhaba\b")), &f));
        assert!(!holds(&c("text", "matches", json!("^iade")), &f));
        assert!(holds(&c("channel", "in", json!(["whatsapp", "telegram"])), &f));
        assert!(holds(&c("inbox", "not_in", json!([1, 2])), &f));
        assert!(holds(&c("team", "in", json!([2])), &f));
        assert!(holds(&c("team", "is", json!("any")), &f));
        assert!(holds(&c("assignee", "is", json!("none")), &f));
        assert!(holds(&c("hours", "is", json!("closed")), &f));
        assert!(holds(&c("label", "has", json!("vip")), &f));
        assert!(holds(&c("email", "ends_with", json!(["@dukkan.com"])), &f));
        assert!(!holds(&c("priority", "in", json!(["urgent"])), &f));
        assert!(!holds(&c("bogus", "in", json!([])), &f), "unknown conditions never hold");
        assert_eq!(fold("IADE"), "iade");
        assert_eq!(fold("ıade"), "iade");
        assert!(pattern("İADE").unwrap().is_match(&fold("iade")));
    }

    #[test]
    fn patterns_are_bounded() {
        assert!(pattern("(a+)+$").is_some(), "no backtracking: a classic ReDoS pattern is harmless");
        assert!(pattern("a{1000}{1000}").is_none(), "too big to compile");
        let re = pattern("(a+)+$").unwrap();
        let s = "a".repeat(20_000) + "!";
        let t = std::time::Instant::now();
        assert!(!re.is_match(&s));
        assert!(t.elapsed().as_millis() < 500);
    }
}
