//! Things that happen later (karar 0039): scheduled messages and "remind me" on a
//! message. The minute job in `jobs.rs` sends what is due. A child module of `api`.

use super::*;

fn scheduled_list(c: &Connection, user: i64) -> Result<Value, ApiError> {
    let mut st = c.prepare("SELECT id, target, text, at, created FROM scheduled WHERE user_id = ?1 ORDER BY at")?;
    let rows: Vec<Value> = st
        .query_map([user], |r| Ok(json!({"id": r.get::<_, i64>(0)?, "target": r.get::<_, String>(1)?, "text": r.get::<_, String>(2)?, "at": r.get::<_, i64>(3)?, "created": r.get::<_, i64>(4)?})))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(json!({ "scheduled": rows }))
}

fn reminder_list(c: &Connection, user: i64) -> Result<Value, ApiError> {
    let mut st = c.prepare("SELECT id, message_id, note, excerpt, place, at FROM reminders WHERE user_id = ?1 ORDER BY at")?;
    let rows: Vec<Value> = st
        .query_map([user], |r| {
            Ok(json!({"id": r.get::<_, i64>(0)?, "message": r.get::<_, Option<i64>>(1)?, "note": r.get::<_, String>(2)?,
                "excerpt": r.get::<_, String>(3)?, "target": r.get::<_, String>(4)?, "at": r.get::<_, i64>(5)?}))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(json!({ "reminders": rows }))
}

fn check_at(at: i64) -> Result<(), ApiError> {
    let now = now_ms();
    if at < now + 30_000 || at > now + 366 * 86_400_000 {
        return Err(bad(tx!("later.err.time")));
    }
    Ok(())
}

pub(super) fn handle(app: &App, conn: &Conn, m: &str, p: &Value) -> R {
    let me = conn.me()?.clone();
    let c = app.db.lock().unwrap();
    match m {
        "msg.schedule" => {
            let target = s(p, "target")?;
            let text = s(p, "text")?;
            check_text(text, false)?;
            let at = i(p, "at")?;
            check_at(at)?;
            // The target must exist and accept my messages now; it is checked again when sent.
            let conv = resolve(&c, &me, target, false)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_conversation")))?;
            // The server would send it as plain text: not into an encrypted channel (4.2).
            super::e2ee_ch::plain_refused(&c, conv, None)?;
            let n: i64 = c.query_row("SELECT COUNT(*) FROM scheduled WHERE user_id = ?1", [me.id], |r| r.get(0))?;
            if n >= 100 {
                return Err(ApiError::new(code::TOO_LARGE, tx!("later.err.max")));
            }
            c.execute("INSERT INTO scheduled (user_id, target, text, at, created) VALUES (?1, ?2, ?3, ?4, ?5)", rusqlite::params![me.id, target, text, at, now_ms()])?;
            let list = scheduled_list(&c, me.id)?;
            app.hub.send_user(me.id, &event("scheduled.changed", list.clone()), Some(conn.id));
            Ok(list)
        }
        "msg.scheduled" => scheduled_list(&c, me.id),
        "msg.scheduled.cancel" => {
            c.execute("DELETE FROM scheduled WHERE id = ?1 AND user_id = ?2", rusqlite::params![i(p, "id")?, me.id])?;
            let list = scheduled_list(&c, me.id)?;
            app.hub.send_user(me.id, &event("scheduled.changed", list.clone()), Some(conn.id));
            Ok(list)
        }
        "msg.scheduled.edit" => {
            let id = i(p, "id")?;
            if let Some(text) = os(p, "text") {
                check_text(text, false)?;
                c.execute("UPDATE scheduled SET text = ?3 WHERE id = ?1 AND user_id = ?2", rusqlite::params![id, me.id, text])?;
            }
            if let Some(at) = p.get("at").and_then(Value::as_i64) {
                check_at(at)?;
                c.execute("UPDATE scheduled SET at = ?3 WHERE id = ?1 AND user_id = ?2", rusqlite::params![id, me.id, at])?;
            }
            let list = scheduled_list(&c, me.id)?;
            app.hub.send_user(me.id, &event("scheduled.changed", list.clone()), Some(conn.id));
            Ok(list)
        }
        "msg.remind" => {
            let id = i(p, "id")?;
            let at = i(p, "at")?;
            check_at(at)?;
            let msg = db::message_by_id(&c, id)?.filter(|m| !m.deleted).ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_message")))?;
            if !can_see(&c, &me, msg.conv)? {
                return Err(ApiError::new(code::NOT_FOUND, tx!("error.no_such_message")));
            }
            let n: i64 = c.query_row("SELECT COUNT(*) FROM reminders WHERE user_id = ?1", [me.id], |r| r.get(0))?;
            if n >= 200 {
                return Err(ApiError::new(code::TOO_LARGE, tx!("later.err.reminders_max")));
            }
            let note: String = os(p, "note").unwrap_or("").trim().chars().take(200).collect();
            let excerpt: String = format!("{}: {}", msg.from, msg.text.chars().take(200).collect::<String>());
            let place = target_for(&c, msg.conv, me.id)?;
            c.execute(
                "INSERT INTO reminders (user_id, message_id, note, excerpt, place, at, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                rusqlite::params![me.id, id, note, excerpt, place, at, now_ms()],
            )?;
            reminder_list(&c, me.id)
        }
        "msg.reminders" => reminder_list(&c, me.id),
        "msg.reminder.cancel" => {
            c.execute("DELETE FROM reminders WHERE id = ?1 AND user_id = ?2", rusqlite::params![i(p, "id")?, me.id])?;
            reminder_list(&c, me.id)
        }
        _ => Err(bad(tx!("error.unknown_method", method = m))),
    }
}

/// The server's own account that writes reminders and notices; made on first use.
pub(crate) fn system_account(c: &Connection) -> Result<i64, ApiError> {
    if let Some(id) = c.query_row("SELECT id FROM users WHERE kind = 'system'", [], |r| r.get(0)).optional()? {
        return Ok(id);
    }
    let name = if db::user_by_name(c, "Magnup")?.is_some() { "Magnup-Sistem" } else { "Magnup" };
    c.execute(
        "INSERT INTO users (username, uname, email, email_l, pass, verified, display_name, role, created, kind)
         VALUES (?1, ?2, ?3, ?3, '!', 1, 'Magnup', 'member', ?4, 'system')",
        rusqlite::params![name, name.to_lowercase(), format!("{}@sistem.invalid", name.to_lowercase()), now_ms()],
    )?;
    Ok(c.last_insert_rowid())
}

pub(super) fn run_due(app: &Arc<App>) {
    let now = now_ms();
    // Scheduled messages.
    let due: Vec<(i64, i64, String, String)> = {
        let c = app.db.lock().unwrap();
        let Ok(mut st) = c.prepare("SELECT id, user_id, target, text FROM scheduled WHERE at <= ?1 ORDER BY at LIMIT 200") else { return };
        st.query_map([now], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).map(|x| x.filter_map(Result::ok).collect()).unwrap_or_default()
    };
    for (id, user, target, text) in due {
        let me = {
            let c = app.db.lock().unwrap();
            let _ = c.execute("DELETE FROM scheduled WHERE id = ?1", [id]);
            // Only an account that could still send now: not suspended, not deleted, and a
            // bot only within the scopes its token has now.
            match db::user_by_id(&c, user) {
                Ok(Some(u)) if u.verified && matches!(u.kind.as_str(), "user" | "bot") && db::active_suspension(&c, u.id, now).ok().flatten().is_none() => {
                    AuthUser { id: u.id, username: u.username }
                }
                _ => continue,
            }
        };
        let params = json!({"target": target, "text": text});
        if store::check_scope(app, &me, "msg.send", &params).is_err() {
            continue;
        }
        if let Err(e) = send_message(app, &me, &params, None) {
            // Tell them, quietly, from the server's own account.
            let sys = system_account(&app.db.lock().unwrap());
            if let Ok(sys) = sys {
                let _ = post_dm_notice(app, sys, user, &tx!("later.failed", target = target, reason = e.msg, text = text));
            }
        }
        let c = app.db.lock().unwrap();
        if let Ok(list) = scheduled_list(&c, user) {
            app.hub.send_user(user, &event("scheduled.changed", list), None);
        }
    }
    // Reminders.
    let due: Vec<(i64, i64, Option<i64>, String, String, String)> = {
        let c = app.db.lock().unwrap();
        let Ok(mut st) = c.prepare("SELECT id, user_id, message_id, note, excerpt, place FROM reminders WHERE at <= ?1 ORDER BY at LIMIT 200") else { return };
        st.query_map([now], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))).map(|x| x.filter_map(Result::ok).collect()).unwrap_or_default()
    };
    for (id, user, msg, note, excerpt, place) in due {
        let sys = {
            let c = app.db.lock().unwrap();
            let _ = c.execute("DELETE FROM reminders WHERE id = ?1", [id]);
            system_account(&c)
        };
        let Ok(sys) = sys else { continue };
        let text = if note.is_empty() { tx!("later.reminder", place = place, excerpt = excerpt) } else { tx!("later.reminder_note", place = place, excerpt = excerpt, note = note) };
        if let Ok(mid) = post_dm_notice(app, sys, user, &text) {
            let c = app.db.lock().unwrap();
            let extra = json!({"reminder": {"message": msg, "target": place}});
            let _ = c.execute("UPDATE messages SET extra = json_patch(COALESCE(extra, '{}'), ?2) WHERE id = ?1", rusqlite::params![mid, extra.to_string()]);
            // The event above went out before the link; send the finished message again.
            if let Ok(Some(row)) = db::message_by_id(&c, mid) {
                if let Ok(m) = message_proto(app, &c, &row, user) {
                    app.hub.send_user(user, &event("message.edited", json!({"id": mid, "target": m.target, "text": m.text, "edited": null, "extra": m.extra})), None);
                }
            }
        }
    }
}
