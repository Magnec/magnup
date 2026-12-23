//! Saved messages kept per account (4.2, karar 0061 §D.2, docs/OZELLIKLER-4-2.md), so
//! that "Kaydedilenler" is the same on every device. A child module of `api`.
//!
//! Only a reference is stored (account, message id, when): the text is the message's own,
//! read when listing, so an edit shows, a deleted message or one the person can no longer
//! read comes back as `gone`, and nothing of an end-to-end encrypted message is copied to
//! the server (the apps keep those on the device).

use super::*;
use rusqlite::params;

/// The most saved messages one account keeps.
pub const MAX_SAVED: i64 = 1000;

pub(super) fn handle(app: &App, conn: &Conn, m: &str, p: &Value) -> R {
    let me = conn.me()?.clone();
    match m {
        "saved.list" => list(app, &me, p),
        "saved.add" => add(app, &me, p),
        "saved.remove" => remove(app, &me, p),
        "saved.clear" => {
            app.db.lock().unwrap().prepare_cached("DELETE FROM saved_messages WHERE user_id = ?1")?.execute([me.id])?;
            app.hub.send_user(me.id, &event("saved.cleared", json!({})), None);
            Ok(json!({}))
        }
        _ => Err(bad(tx!("error.unknown_method", method = m))),
    }
}

/// Can `me` still read the message's conversation?
fn readable(c: &Connection, me: &AuthUser, conv: Conv) -> Result<bool, ApiError> {
    Ok(match conv {
        Conv::Channel(id) => db::membership(c, id, me.id)?.is_some(),
        Conv::Dm(id) => {
            let (a, b) = db::dm_members(c, id)?;
            a == me.id || b == me.id
        }
    })
}

/// `{message_id, created, message}` or, when it cannot be shown, `{message_id, created, gone: true}`.
fn item(app: &App, c: &Connection, me: &AuthUser, id: i64, created: i64) -> Result<Value, ApiError> {
    if let Some(row) = db::message_by_id(c, id)? {
        if !row.deleted && readable(c, me, row.conv)? {
            return Ok(json!({"message_id": id, "created": created, "message": message_proto(app, c, &row, me.id)?}));
        }
    }
    Ok(json!({"message_id": id, "created": created, "gone": true}))
}

/// `saved.list {before?: created, limit?}`: newest first, at most 100 a page.
fn list(app: &App, me: &AuthUser, p: &Value) -> R {
    let before = p.get("before").and_then(Value::as_i64).unwrap_or(i64::MAX);
    let limit = p.get("limit").and_then(Value::as_i64).unwrap_or(100).clamp(1, 100);
    let c = app.db.lock().unwrap();
    let rows: Vec<(i64, i64)> = c
        .prepare_cached("SELECT message_id, created FROM saved_messages WHERE user_id = ?1 AND created < ?2 ORDER BY created DESC, message_id DESC LIMIT ?3")?
        .query_map(params![me.id, before, limit + 1], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let more = rows.len() as i64 > limit;
    let mut out = Vec::new();
    for (id, created) in rows.into_iter().take(limit as usize) {
        out.push(item(app, &c, me, id, created)?);
    }
    Ok(json!({"saved": out, "more": more}))
}

/// `saved.add {id, created?}`: `created` (ms, not in the future) keeps the date of a
/// message saved earlier on a device (moving the device's list to the server).
fn add(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = p.get("id").and_then(Value::as_i64).ok_or_else(|| bad(tx!("error.field_required", key = "id")))?;
    let now = now_ms();
    let created = p.get("created").and_then(Value::as_i64).filter(|t| *t > 0 && *t <= now).unwrap_or(now);
    let c = app.db.lock().unwrap();
    let row = db::message_by_id(&c, id)?.filter(|m| !m.deleted).ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_message")))?;
    if !readable(&c, me, row.conv)? {
        return Err(ApiError::new(code::NOT_FOUND, tx!("error.no_such_message")));
    }
    // Encrypted messages stay on the devices (not even a reference goes to the server).
    if db::is_encrypted(row.extra.as_ref()) {
        return Err(bad(tx!("error.saved_e2ee")));
    }
    let count: i64 = c.prepare_cached("SELECT COUNT(*) FROM saved_messages WHERE user_id = ?1")?.query_row([me.id], |r| r.get(0))?;
    if count >= MAX_SAVED {
        return Err(ApiError::new(code::TOO_LARGE, tx!("error.saved_full", max = MAX_SAVED)));
    }
    c.prepare_cached("INSERT OR IGNORE INTO saved_messages (user_id, message_id, created) VALUES (?1, ?2, ?3)")?.execute(params![me.id, id, created])?;
    let created: i64 = c
        .prepare_cached("SELECT created FROM saved_messages WHERE user_id = ?1 AND message_id = ?2")?
        .query_row(params![me.id, id], |r| r.get(0))?;
    let it = item(app, &c, me, id, created)?;
    drop(c);
    app.hub.send_user(me.id, &event("saved.added", json!({"item": it})), None);
    Ok(json!({"item": it}))
}

fn remove(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = p.get("id").and_then(Value::as_i64).ok_or_else(|| bad(tx!("error.field_required", key = "id")))?;
    app.db.lock().unwrap().prepare_cached("DELETE FROM saved_messages WHERE user_id = ?1 AND message_id = ?2")?.execute(params![me.id, id])?;
    app.hub.send_user(me.id, &event("saved.removed", json!({"message_id": id})), None);
    Ok(json!({}))
}
