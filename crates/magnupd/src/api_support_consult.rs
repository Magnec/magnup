//! Asking the team (5.1, karar 0063, PROTOCOL §41 "Asking the team"): an agent puts a
//! question about a conversation in a chat channel, and what is answered there comes back to
//! the conversation as private notes.
//!
//! * The question is an ordinary channel message of the agent's own: the channel's permissions,
//!   slow mode and moderation hold, and only a member can ask there.
//! * Nothing about the customer is added. The channel sees what the agent wrote, and the files
//!   they picked.
//! * Notes are never sent to the customer, the bot, webhooks or the API.
//! * The channel's message carries `support_ask`, so that whoever answers can see that the
//!   answer is kept in the support centre.
//! * An answer edited or deleted in the channel changes here too (triggers in `db.rs`).

use super::*;

/// Questions about one conversation, answers kept for one question.
const MAX_ASKS: i64 = 50;
const MAX_ANSWERS: i64 = 200;
/// The customer's files that may go with a question, and how much of an answer's files is kept.
const MAX_ASK_FILES: usize = 4;
const MAX_ANSWER_BYTES: u64 = 25 * 1024 * 1024;

/// What a note says about where it comes from: `{channel, chat, root, answer, gone, files_left}`
/// (`root`: the question in the channel; both null once the channel is gone).
pub(super) fn of(c: &Connection, message: i64) -> rusqlite::Result<Option<Value>> {
    c.query_row_cached(
        "SELECT COALESCE(ch.name, a.channel), a.chat_id, a.question <> a.message_id, a.gone, a.files_left, ch.id IS NOT NULL,
                (SELECT q.chat_id FROM sp_asks q WHERE q.message_id = a.question)
         FROM sp_asks a LEFT JOIN channels ch ON ch.id = a.channel_id WHERE a.message_id = ?1",
        [message],
        |r| {
            let there = r.get::<_, bool>(5)?;
            Ok(json!({"channel": r.get::<_, String>(0)?, "chat": there.then_some(r.get::<_, i64>(1)?), "root": if there { r.get::<_, Option<i64>>(6)? } else { None },
                      "answer": r.get::<_, bool>(2)?, "gone": r.get::<_, bool>(3)?, "files_left": r.get::<_, i64>(4)?}))
        },
    )
    .optional()
}

/// `support.conv.ask {ws, conversation, channel, text, files?}` → `{message, chat}`.
pub(super) fn ask(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = id_of(p, "conversation")?;
    let text = body(p)?;
    let channel = p.get("channel").and_then(Value::as_str).filter(|n| n.starts_with('#')).ok_or_else(|| bad(tx!("error.support_bad_field", key = "channel")))?;
    let files = crate::support_files::ids(p.get("files")).filter(|f| f.len() <= MAX_ASK_FILES).ok_or_else(|| bad(tx!("error.support_bad_field", key = "files")))?;
    let (ws, ch) = {
        let c = app.db.lock().unwrap();
        let ws = access(&c, me.id, p, Role::Agent)?;
        conv_of(&c, &ws, id)?;
        let Some(Conv::Channel(ch)) = resolve(&c, me, channel, false)? else { return Err(not_found()) };
        // The server could not read the answers.
        if e2ee_ch::of(&c, Conv::Channel(ch))?.is_some() {
            return Err(bad(tx!("error.support_ask_encrypted")));
        }
        // A question is about a customer: not for people from outside (karar 0064).
        let guests: bool = c.query_row_cached("SELECT EXISTS(SELECT 1 FROM members m JOIN guests g ON g.user_id = m.user_id WHERE m.channel_id = ?1 AND g.state = 'in')", [ch], |r| r.get(0))?;
        if guests {
            return Err(bad(tx!("error.support_ask_guests")));
        }
        let n: i64 = c.query_row_cached("SELECT COUNT(*) FROM sp_asks WHERE conversation_id = ?1 AND question = message_id", [id], |r| r.get(0))?;
        if n >= MAX_ASKS {
            return Err(ApiError::new(code::TOO_LARGE, tx!("error.support_ask_many", max = MAX_ASKS)));
        }
        for f in &files {
            let ours = c
                .query_row_cached("SELECT 1 FROM sp_files f JOIN sp_messages m ON m.id = f.message_id WHERE f.id = ?1 AND m.conversation_id = ?2 AND m.workspace_id = ?3", params![f, id, ws.id], |_| Ok(()))
                .optional()?;
            ours.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.support_file_gone")))?;
        }
        (ws, db::channel_by_id(&c, ch)?.ok_or_else(not_found)?)
    };
    let mut up = Vec::new();
    for f in &files {
        match to_chat(app, me.id, f) {
            Ok(a) => up.push(a),
            Err(e) => {
                forget(app, &up);
                return Err(e);
            }
        }
    }
    let mut msg = json!({"target": ch.name, "text": text, "attachments": up});
    if ch.kind == "forum" {
        msg["title"] = json!(text.lines().next().unwrap_or("").chars().take(100).collect::<String>().trim());
    }
    let mut add = serde_json::Map::new();
    add.insert("support_ask".into(), json!({"ws": ws.id, "conversation": id}));
    let sent = match send_message_ext(app, me, &msg, None, Some(add)) {
        Ok(v) => v,
        Err(e) => {
            forget(app, &up);
            return Err(e);
        }
    };
    let chat = sent["message"]["id"].as_i64().ok_or_else(not_found)?;
    let c = app.db.lock().unwrap();
    let tx = c.unchecked_transaction()?;
    let mid = note(&tx, ws.id, id, me.id, &text)?;
    tx.execute(
        "INSERT INTO sp_asks (message_id, workspace_id, conversation_id, question, chat_id, channel_id, channel) VALUES (?1, ?2, ?3, ?1, ?4, ?5, ?6)",
        params![mid, ws.id, id, chat, ch.id, ch.name],
    )?;
    audit(&tx, ws.id, me.id, "conv.asked", json!({"conversation": id, "channel": ch.name, "files": files.len()}))?;
    tx.commit()?;
    let msg = msg_row(&c, ws.id, mid)?;
    send_msg_event(app, &c, ws.id, &msg)?;
    conv_event(app, &c, ws.id, &conv_row(&c, ws.id, id)?)?;
    Ok(json!({"message": msg, "chat": chat}))
}

fn note(c: &Connection, ws: i64, conv: i64, author: i64, text: &str) -> rusqlite::Result<i64> {
    let now = now_ms();
    c.execute(
        "INSERT INTO sp_messages (workspace_id, conversation_id, inbox_id, kind, author_id, body, created) SELECT workspace_id, id, inbox_id, 'note', ?3, ?4, ?5 FROM sp_conversations WHERE id = ?1 AND workspace_id = ?2",
        params![conv, ws, author, text, now],
    )?;
    let id = c.last_insert_rowid();
    c.execute("UPDATE sp_conversations SET updated = ?1 WHERE id = ?2", params![now, conv])?;
    Ok(id)
}

/// A copy of a customer's file as the agent's own upload to the chat.
fn to_chat(app: &App, user: i64, file: &str) -> Result<String, ApiError> {
    let gone = || ApiError::new(code::NOT_FOUND, tx!("error.support_file_gone"));
    let (name, mime, bytes) = crate::support_files::read(app, file).ok_or_else(gone)?;
    let size = bytes.len() as u64;
    if size > app.cfg.max_upload_bytes() {
        return Err(ApiError::new(code::TOO_LARGE, tx!("upload.err.too_large")));
    }
    let dims = crate::http::picture(&bytes).map(|(_, d)| d);
    let id: String = crate::util::new_token().chars().take(22).collect();
    let path = app.files_dir().join(&id);
    std::fs::write(&path, &bytes).map_err(|e| {
        tracing::error!("support question's file: {e}");
        ApiError::new(code::INTERNAL, tx!("upload.err.store"))
    })?;
    let stored = (|| {
        let c = app.db.lock().unwrap();
        if db::user_upload_total(&c, user)? + size > app.cfg.limits.user_quota_mb * 1024 * 1024 {
            return Err(ApiError::new(code::TOO_LARGE, tx!("upload.err.quota")));
        }
        db::insert_attachment(&c, &id, user, &name, size, &mime, dims, &id, now_ms())?;
        Ok(())
    })();
    if let Err(e) = stored {
        let _ = std::fs::remove_file(&path);
        return Err(e);
    }
    Ok(id)
}

/// The question did not go: neither do its files.
fn forget(app: &App, ids: &[String]) {
    let c = app.db.lock().unwrap();
    for id in ids {
        if c.execute("DELETE FROM attachments WHERE id = ?1 AND message_id IS NULL", [id]).is_ok_and(|n| n == 1) {
            let _ = std::fs::remove_file(app.files_dir().join(id));
        }
    }
}

/// A channel message was stored: if it answers a question (in its thread, or replying to it or
/// to an answer), it is a note in the conversation too. Called without the database lock.
pub(crate) fn answered(app: &App, row: &db::MessageRow) {
    let Some(to) = row.thread.or(row.reply_to) else { return };
    if !app.cfg.support.enabled || !matches!(row.conv, Conv::Channel(_)) || db::is_encrypted(row.extra.as_ref()) {
        return;
    }
    if let Err(e) = take(app, row, to) {
        tracing::warn!("support answer: {}", e.msg);
    }
}

fn take(app: &App, row: &db::MessageRow, to: i64) -> Result<(), ApiError> {
    let (ws, conv, question, channel_id, channel, files) = {
        let c = app.db.lock().unwrap();
        if crate::guests::is_guest(&c, row.from_id)? {
            return Ok(());
        }
        let found: Option<(i64, i64, i64, Option<i64>, String)> = c
            .query_row_cached("SELECT workspace_id, conversation_id, question, channel_id, channel FROM sp_asks WHERE chat_id = ?1", [to], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
            .optional()?;
        let Some((ws, conv, question, channel_id, channel)) = found else { return Ok(()) };
        if suspended(&c, ws)? {
            return Ok(());
        }
        let n: i64 = c.query_row_cached("SELECT COUNT(*) FROM sp_asks WHERE question = ?1", [question], |r| r.get(0))?;
        if n > MAX_ANSWERS {
            return Ok(());
        }
        (ws, conv, question, channel_id, channel, db::attachments_of(&c, row.id, "")?)
    };
    // The answer's files, while they fit; what does not stays in the channel, and is said so.
    let owner = format!("ask:{}", row.id);
    let (mut kept, mut room, mut left) = (Vec::new(), MAX_ANSWER_BYTES, 0);
    for f in &files {
        let stored = (f.size <= room)
            .then(|| {
                let path = db::attachment_file(&app.db.lock().unwrap(), &f.id).ok().flatten()?.0;
                let bytes = std::fs::read(app.files_dir().join(path)).ok()?;
                let name = crate::support_files::clean_name(&f.name);
                let v = crate::support_files::store(app, &crate::support_files::New { ws, inbox: None, owner: &owner, name: &name, mime: &f.mime }, &bytes).ok()?;
                v["id"].as_str().map(str::to_string)
            })
            .flatten();
        match stored {
            Some(id) => {
                room -= f.size;
                kept.push(id);
            }
            None => left += 1,
        }
    }
    let c = app.db.lock().unwrap();
    // Changed or deleted meanwhile: as it is now.
    let Some(now) = db::message_by_id(&c, row.id)?.filter(|m| !m.deleted) else { return Ok(()) };
    let tx = c.unchecked_transaction()?;
    let mid = note(&tx, ws, conv, row.from_id, &now.text)?;
    let inbox: i64 = tx.query_row_cached("SELECT inbox_id FROM sp_messages WHERE id = ?1", [mid], |r| r.get(0))?;
    if !crate::support_files::attach(&tx, ws, inbox, &owner, &kept, mid)? {
        return Err(not_found());
    }
    tx.execute(
        "INSERT INTO sp_asks (message_id, workspace_id, conversation_id, question, chat_id, channel_id, channel, files_left) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![mid, ws, conv, question, row.id, channel_id, channel, left],
    )?;
    // Whoever asked, and whoever has the conversation now, are told — the asker only where the
    // chat itself did not (a muted channel; for a phone also a thread).
    let (asker, assignee): (Option<i64>, Option<i64>) =
        tx.query_row_cached("SELECT (SELECT author_id FROM sp_messages WHERE id = ?1), (SELECT assignee_id FROM sp_conversations WHERE id = ?2)", [question, conv], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let mut told: Vec<i64> = [asker, assignee].into_iter().flatten().filter(|u| *u != row.from_id).collect();
    told.dedup();
    told.retain(|u| sees(&tx, ws, inbox, *u).unwrap_or(false) && more::wants(&tx, ws, *u, "mention").unwrap_or(true));
    for u in &told {
        tx.execute("INSERT OR IGNORE INTO sp_mentions (message_id, user_id, workspace_id, conversation_id) VALUES (?1, ?2, ?3, ?4)", params![mid, u, ws, conv])?;
    }
    tx.commit()?;
    let msg = msg_row(&c, ws, mid)?;
    send_msg_event(app, &c, ws, &msg)?;
    conv_event(app, &c, ws, &conv_row(&c, ws, conv)?)?;
    let replied = match row.reply_to {
        Some(r) => db::message_by_id(&c, r)?.map(|m| m.from_id),
        None => None,
    };
    let muted = |u: i64| inbox::is_muted(&c, u, row.conv);
    let (here, phone): (Vec<i64>, Vec<i64>) = (
        told.iter().copied().filter(|u| Some(*u) != asker || muted(*u) || (row.thread.is_none() && replied != Some(*u))).collect(),
        told.iter().copied().filter(|u| Some(*u) != asker || muted(*u) || replied != Some(*u)).collect(),
    );
    if !here.is_empty() {
        app.hub.send_users(&here, &event("support.answered", json!({"ws": ws, "conversation": conv, "message": mid, "by": row.from, "channel": msg["ask"]["channel"], "text": now.text.chars().take(200).collect::<String>()})), None);
    }
    push::on_support(app, &c, mid, &phone);
    Ok(())
}

/// A channel message was edited or deleted; the note already follows it (triggers): tell the apps.
pub(crate) fn changed(app: &App, c: &Connection, chat: i64) {
    if !app.cfg.support.enabled {
        return;
    }
    let found: Option<(i64, i64)> = c.query_row_cached("SELECT workspace_id, message_id FROM sp_asks WHERE chat_id = ?1", [chat], |r| Ok((r.get(0)?, r.get(1)?))).optional().ok().flatten();
    if let Some((ws, m)) = found {
        let _ = message_changed(app, c, ws, m);
    }
}
