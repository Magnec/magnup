//! Security and privacy (karar 0048 §G, docs/GUVENLIK.md): disappearing messages, message
//! retention and the relay that repairs encrypted sessions. A child module of `api`.
//!
//! * `conv.settings` / `conv.disappear` — a conversation's timer and retention
//! * `e2ee.repair` / `e2ee.resend` — "this envelope did not open, send it again"
//! * [`run_due`] — every minute: expired messages and history chunks, then retention

use super::*;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The timers offered (seconds): off, 5 minutes, 1 hour, 1 day, 1 week.
pub(crate) const DISAPPEAR: &[i64] = &[0, 300, 3_600, 86_400, 604_800];

/// Envelopes resent for one message, at most (one per device of the conversation).
const MAX_RESENT: usize = 20;

// ------------------------------------------------------------------ small rate limits

/// A sliding window per key: at most `max` times in `window`. Keys are forgotten once
/// their window is over, so the map stays small.
fn allow(key: String, max: usize, window: Duration) -> bool {
    static SEEN: Mutex<Option<HashMap<String, Vec<Instant>>>> = Mutex::new(None);
    let mut g = SEEN.lock().unwrap();
    let map = g.get_or_insert_with(HashMap::new);
    let now = Instant::now();
    if map.len() > 10_000 {
        map.retain(|_, v| v.last().is_some_and(|t| now.duration_since(*t) < Duration::from_secs(86_400)));
    }
    let v = map.entry(key).or_default();
    v.retain(|t| now.duration_since(*t) < window);
    if v.len() >= max {
        return false;
    }
    v.push(now);
    true
}

// ------------------------------------------------------------------ settings of a conversation

/// The disappearing-message timer of a conversation in seconds (0: off).
pub(crate) fn disappear_of(c: &Connection, conv: Conv) -> rusqlite::Result<i64> {
    let v: Option<i64> = match conv {
        Conv::Channel(id) => c.query_row_cached("SELECT disappear FROM channel_privacy WHERE channel_id = ?1", [id], |r| r.get(0)).optional()?,
        Conv::Dm(id) => c.query_row_cached("SELECT disappear FROM dm_privacy WHERE dm_id = ?1", [id], |r| r.get(0)).optional()?,
    };
    Ok(v.unwrap_or(0))
}

fn set_disappear(c: &Connection, conv: Conv, secs: i64) -> rusqlite::Result<()> {
    match conv {
        Conv::Channel(id) => c.execute(
            "INSERT INTO channel_privacy (channel_id, disappear) VALUES (?1, ?2) ON CONFLICT(channel_id) DO UPDATE SET disappear = excluded.disappear",
            rusqlite::params![id, secs],
        )?,
        Conv::Dm(id) => c.execute(
            "INSERT INTO dm_privacy (dm_id, disappear) VALUES (?1, ?2) ON CONFLICT(dm_id) DO UPDATE SET disappear = excluded.disappear",
            rusqlite::params![id, secs],
        )?,
    };
    Ok(())
}

/// A new message in a conversation with a timer gets its expiry.
pub(crate) fn on_insert(c: &Connection, conv: Conv, id: i64, now: i64) -> Result<(), ApiError> {
    let secs = disappear_of(c, conv)?;
    if secs > 0 {
        c.execute("UPDATE messages SET expires = ?2 WHERE id = ?1", rusqlite::params![id, now + secs * 1000])?;
    }
    Ok(())
}

/// A channel's own retention (days, 0 = forever), or None when it follows the server.
pub(crate) fn channel_retention(c: &Connection, ch: i64) -> rusqlite::Result<Option<i64>> {
    Ok(c.query_row_cached("SELECT retention_days FROM channel_privacy WHERE channel_id = ?1", [ch], |r| r.get(0)).optional()?.flatten())
}

pub(crate) fn set_channel_retention(c: &Connection, ch: i64, days: Option<i64>) -> rusqlite::Result<()> {
    c.execute(
        "INSERT INTO channel_privacy (channel_id, retention_days) VALUES (?1, ?2) ON CONFLICT(channel_id) DO UPDATE SET retention_days = excluded.retention_days",
        rusqlite::params![ch, days],
    )?;
    Ok(())
}

/// How long a conversation's messages are kept: (days, 0 = forever; "channel" | "server").
pub(crate) fn retention_of(app: &App, c: &Connection, conv: Conv) -> rusqlite::Result<(i64, &'static str)> {
    let st = app.settings().privacy;
    Ok(match conv {
        Conv::Channel(id) => match channel_retention(c, id)? {
            Some(d) => (d, "channel"),
            None => (st.retention_days, "server"),
        },
        Conv::Dm(_) if st.retention_dms => (st.retention_days, "server"),
        Conv::Dm(_) => (0, "server"),
    })
}

fn settings_json(app: &App, c: &Connection, conv: Option<Conv>, target: &str) -> Result<Value, ApiError> {
    let (disappear, (days, source)) = match conv {
        Some(cv) => (disappear_of(c, cv)?, retention_of(app, c, cv)?),
        None => {
            let st = app.settings().privacy;
            (0, (if st.retention_dms { st.retention_days } else { 0 }, "server"))
        }
    };
    Ok(json!({"target": target, "disappear": disappear, "retention_days": days, "retention_source": source}))
}

/// The label of a timer in the system line (a deferred text).
fn disappear_label(secs: i64) -> String {
    match secs {
        300 | 3_600 | 86_400 | 604_800 => crate::api::commands::duration_text(secs * 1000),
        _ => tx!("privacy.timer_off"),
    }
}

/// Writes a line the server makes (the timer changed) into a conversation as `me`.
/// `extra.system` tells new apps to draw it as a system line; old apps show the text.
fn post_system(app: &App, c: &Connection, conv: Conv, me: &AuthUser, text: &str, system: Value) -> Result<(), ApiError> {
    let extra = json!({"system": system});
    let now = now_ms();
    let id = db::insert_message_extra(c, conv, me.id, text, None, None, Some(&extra), now)?;
    db::set_read(c, me.id, conv, id)?;
    let row = db::message_by_id(c, id)?.expect("just inserted");
    let users = store::readers(app, c, conv, participants(c, conv)?);
    send_new(app, c, &row, &users, me.id, None, None)?;
    Ok(())
}

// ------------------------------------------------------------------ requests

pub(super) fn handle(app: &App, conn: &Conn, m: &str, p: &Value) -> R {
    let me = conn.me()?.clone();
    match m {
        // {target} -> {target, disappear, retention_days, retention_source}
        "conv.settings" => {
            let target = s(p, "target")?;
            let c = app.db.lock().unwrap();
            let conv = resolve(&c, &me, target, false)?;
            settings_json(app, &c, conv, target)
        }
        // {target, seconds}: either person in a private conversation, people who manage
        // the channel in a channel.
        "conv.disappear" => {
            let target = s(p, "target")?;
            let secs = i(p, "seconds")?;
            if !DISAPPEAR.contains(&secs) {
                return Err(bad(tx!("error.disappear_values")));
            }
            let c = app.db.lock().unwrap();
            if let Some(name) = target.strip_prefix('@') {
                if let Some(other) = db::user_by_name(&c, name)? {
                    check_block(&c, me.id, other.id)?;
                }
            }
            let conv = resolve(&c, &me, target, true)?.expect("created");
            if let Conv::Channel(ch) = conv {
                let row = db::channel_by_id(&c, ch)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_channel")))?;
                need(&c, &row, me.id, perms::MANAGE_CHANNEL, &tx!("error.timer_managers_only"))?;
            }
            if disappear_of(&c, conv)? == secs {
                return settings_json(app, &c, Some(conv), target);
            }
            set_disappear(&c, conv, secs)?;
            let text = if secs == 0 {
                tx!("system.disappear_off", user = me.username)
            } else {
                tx!("system.disappear_on", user = me.username, time = disappear_label(secs))
            };
            post_system(app, &c, conv, &me, &text, json!({"kind": "disappear", "seconds": secs}))?;
            if let Conv::Channel(ch) = conv {
                let name = db::channel_by_id(&c, ch)?.map(|x| x.name).unwrap_or_default();
                crate::audit::log(&c, me.id, "channel.disappear", Some(&name), json!({"seconds": secs}))?;
            }
            let (days, source) = retention_of(app, &c, conv)?;
            broadcast_conv(app, &c, conv, None, |t| {
                event("conv.settings", json!({"target": t, "disappear": secs, "retention_days": days, "retention_source": source, "by": me.username}))
            })?;
            settings_json(app, &c, Some(conv), target)
        }
        "e2ee.repair" => repair(app, &me, p),
        "e2ee.resend" => resend(app, &me, p),
        _ => Err(bad(tx!("error.unknown_method", method = m))),
    }
}

/// The encrypted payload of a version-2 private message, with the message.
fn v2_message(c: &Connection, id: i64) -> Result<(db::MessageRow, Value), ApiError> {
    let m = db::message_by_id(c, id)?.filter(|m| !m.deleted).ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_message")))?;
    let e = m.extra.as_ref().and_then(|x| x.get("e2ee")).filter(|e| e.get("v").and_then(Value::as_i64) == Some(2)).cloned();
    match (m.conv, e) {
        (Conv::Dm(_), Some(e)) => Ok((m, e)),
        _ => Err(bad(tx!("error.repair_v2_only"))),
    }
}

fn device_owner(c: &Connection, d: &str) -> rusqlite::Result<Option<i64>> {
    c.query_row_cached("SELECT user_id FROM e2ee_devices WHERE id = ?1", [d], |r| r.get(0)).optional()
}

/// {id, device}: my `device` could not open its envelope of message `id`. The sender's
/// devices are told; the one that sent it answers with `e2ee.resend`. Only for envelopes
/// that were made for this device, at most three times per message and device and 30
/// times an hour per person.
fn repair(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = i(p, "id")?;
    let device = s(p, "device")?;
    if !e2ee::device_id_ok(device) {
        return Err(bad("device: a device id"));
    }
    let c = app.db.lock().unwrap();
    let (m, e) = v2_message(&c, id)?;
    if !can_see(&c, me, m.conv)? {
        return Err(ApiError::new(code::NOT_FOUND, tx!("error.no_such_message")));
    }
    if device_owner(&c, device)? != Some(me.id) {
        return Err(bad("device: not one of your devices"));
    }
    let sender = e.get("d").and_then(Value::as_str).unwrap_or("");
    if sender == device || e.get("e").and_then(|x| x.get(device)).is_none() {
        return Err(bad(tx!("error.no_envelope")));
    }
    // The person's hourly limit first, so a refused request does not use up this message's quota.
    if !allow(format!("ru:{}", me.id), 30, Duration::from_secs(3_600)) || !allow(format!("rp:{id}:{device}"), 3, Duration::from_secs(86_400)) {
        return Err(ApiError::new(code::RATE_LIMITED, tx!("error.repair_too_many")));
    }
    let target = target_for(&c, m.conv, m.from_id)?;
    app.hub.send_user(
        m.from_id,
        &event("e2ee.repair", json!({"id": id, "target": target, "device": device, "user": me.username, "sender": sender})),
        None,
    );
    Ok(json!({}))
}

/// {id, device, e2ee}: the sender answers a repair request with the message sealed again
/// for that one device (a fresh session). Kept with the message in `extra.e2ee.r`, so
/// the device finds it in the history too.
fn resend(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = i(p, "id")?;
    let device = s(p, "device")?;
    let payload = e2ee::check_payload(p.get("e2ee").unwrap_or(&Value::Null))?;
    let c = app.db.lock().unwrap();
    let (m, e) = v2_message(&c, id)?;
    if m.from_id != me.id {
        return Err(ApiError::new(code::FORBIDDEN, tx!("error.resend_sender_only")));
    }
    if e.get("e").and_then(|x| x.get(device)).is_none() {
        return Err(bad(tx!("error.no_envelope_had")));
    }
    let env = payload.get("e").and_then(Value::as_object);
    if payload.get("v").and_then(Value::as_i64) != Some(2) || env.map(|x| x.len()) != Some(1) || env.and_then(|x| x.get(device)).is_none() {
        return Err(bad("e2ee: one version-2 envelope for that device expected"));
    }
    let owner = device_owner(&c, device)?.ok_or_else(|| bad(tx!("error.unknown_device")))?;
    if !participants(&c, m.conv)?.contains(&owner) {
        return Err(bad(tx!("error.unknown_device")));
    }
    let other = participants(&c, m.conv)?.into_iter().find(|u| *u != me.id).unwrap_or(me.id);
    e2ee::check_devices(&c, me.id, other, &payload)?;
    if !allow(format!("rsu:{}", me.id), 60, Duration::from_secs(3_600)) || !allow(format!("rs:{id}:{device}"), 3, Duration::from_secs(86_400)) {
        return Err(ApiError::new(code::RATE_LIMITED, tx!("error.resend_too_many")));
    }
    let mut extra = m.extra.clone().unwrap_or_else(|| json!({}));
    let r = extra["e2ee"].as_object_mut().expect("checked").entry("r").or_insert_with(|| json!({}));
    if let Some(map) = r.as_object_mut() {
        if !map.contains_key(device) && map.len() >= MAX_RESENT {
            return Err(ApiError::new(code::TOO_LARGE, tx!("error.resend_envelopes_max")));
        }
        map.insert(device.to_string(), payload.clone());
    }
    c.execute("UPDATE messages SET extra = ?2 WHERE id = ?1", rusqlite::params![id, extra.to_string()])?;
    let target = target_for(&c, m.conv, owner)?;
    app.hub.send_user(owner, &event("e2ee.resent", json!({"id": id, "target": target, "device": device, "e2ee": payload})), None);
    Ok(json!({}))
}

// ------------------------------------------------------------------ the minute job
//
// Expiry and retention delete in small batches (`BATCH` rows): the database lock is taken
// for one batch, released, and the thread pauses briefly so waiting requests get it
// first. A pass stops when `PASS_BUDGET` is used up and goes on in the next minute.
// Retention finds old rows through the `(channel_id, ts)` index and the partial `ts`
// index of private messages (schema 28), and remembers per conversation up to where the
// rows it keeps (pinned messages, roots of active threads) were already looked at, so a
// steady-state pass is one short indexed query per conversation (docs/PERFORMANS.md).

/// Rows deleted while the lock is held once (about 20–40 ms of work).
const BATCH: usize = 200;
/// Time one minute-job pass may spend on expiry and retention together.
const PASS_BUDGET: Duration = Duration::from_secs(2);
/// The pause between two batches (others take the lock meanwhile).
const BATCH_PAUSE: Duration = Duration::from_millis(3);
/// How often the remembered positions are forgotten (unpinned messages and threads that
/// went quiet are looked at again).
const CURSOR_RESET: Duration = Duration::from_secs(3_600);

/// Deletes messages for good: search entries, reactions and votes (by cascade), file
/// records. Returns the stored files, to delete from disk once the lock is released.
pub(crate) fn purge_rows(c: &Connection, ids: &[i64]) -> rusqlite::Result<Vec<String>> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let mut paths = Vec::new();
    let tx = c.unchecked_transaction()?;
    for id in ids {
        let mut st = tx.prepare_cached("SELECT path FROM attachments WHERE message_id = ?1")?;
        let files: Vec<String> = st.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        paths.extend(files);
        tx.prepare_cached("DELETE FROM attachments WHERE message_id = ?1")?.execute([id])?;
        tx.prepare_cached("DELETE FROM msg_fts WHERE rowid = ?1")?.execute([id])?;
        // Its copy in a support conversation says no more either (sp_asks, triggers in `db.rs`).
        tx.prepare_cached("UPDATE messages SET text = '', deleted = 1 WHERE id = ?1 AND id IN (SELECT chat_id FROM sp_asks WHERE chat_id = ?1)")?.execute([id])?;
        tx.prepare_cached("DELETE FROM messages WHERE id = ?1")?.execute([id])?;
    }
    tx.commit()?;
    Ok(paths)
}

pub(crate) fn remove_files(app: &App, paths: &[String]) {
    for p in paths {
        let _ = std::fs::remove_file(app.files_dir().join(p));
    }
}

/// Retention runs the job deleted since the last audit entry: (messages, files, since).
static PRUNED: Mutex<(usize, usize, Option<Instant>)> = Mutex::new((0, 0, None));

pub(crate) fn run_due(app: &Arc<App>) {
    // One pass at a time, even if a pass ever took longer than a minute.
    let Some(_running) = app.jobs.due.start() else { return };
    let deadline = Instant::now() + PASS_BUDGET;
    let now = now_ms();
    if let Err(e) = expire(app, now, deadline) {
        tracing::warn!("süreli mesajlar silinemedi: {}", e.msg);
    }
    if let Err(e) = app.db.lock().unwrap().execute("DELETE FROM e2ee_history WHERE expires IS NOT NULL AND expires <= ?1", [now]) {
        tracing::warn!("süresi dolan geçmiş parçaları silinemedi: {e}");
    }
    match retention(app, now, deadline) {
        Ok((n, files, done)) => note_pruned(&app.db.lock().unwrap(), n, files, done),
        Err(e) => tracing::warn!("saklama süresi uygulanamadı: {e}"),
    }
}

/// Disappearing messages whose time is up: deleted, and everyone in the conversation is
/// told (`message.deleted` with `expired: true`).
fn expire(app: &App, now: i64, deadline: Instant) -> Result<(), ApiError> {
    loop {
        let (n, paths) = {
            let c = app.db.lock().unwrap();
            let mut st = c.prepare_cached("SELECT id, channel_id, dm_id FROM messages WHERE expires IS NOT NULL AND expires <= ?1 ORDER BY expires LIMIT ?2")?;
            let rows: Vec<(i64, Option<i64>, Option<i64>)> =
                st.query_map(rusqlite::params![now, BATCH as i64], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
            drop(st);
            // One list of receivers per conversation, not per message.
            let mut by_conv: Vec<(Conv, Vec<i64>)> = Vec::new();
            for (id, ch, dm) in &rows {
                let conv = match (ch, dm) {
                    (Some(c), _) => Conv::Channel(*c),
                    (_, Some(d)) => Conv::Dm(*d),
                    _ => continue,
                };
                match by_conv.iter_mut().find(|x| x.0 == conv) {
                    Some(x) => x.1.push(*id),
                    None => by_conv.push((conv, vec![*id])),
                }
            }
            for (conv, ids) in &by_conv {
                let _ = broadcast_many(app, &c, *conv, ids.len(), |t, i| event("message.deleted", json!({"id": ids[i], "target": t, "by": "", "expired": true})));
            }
            let ids: Vec<i64> = rows.iter().map(|r| r.0).collect();
            (ids.len(), purge_rows(&c, &ids)?)
        };
        remove_files(app, &paths);
        if n < BATCH || Instant::now() >= deadline {
            return Ok(());
        }
        std::thread::sleep(BATCH_PAUSE);
    }
}

/// [`broadcast_conv`] for several events of one conversation: the receivers and the
/// target names are worked out once.
fn broadcast_many(app: &App, c: &Connection, conv: Conv, n: usize, make: impl Fn(&str, usize) -> String) -> Result<(), ApiError> {
    let users = store::readers(app, c, conv, participants(c, conv)?);
    match conv {
        Conv::Channel(_) => {
            let t = target_for(c, conv, 0)?;
            for i in 0..n {
                app.hub.send_users(&users, &make(&t, i), None);
            }
        }
        Conv::Dm(_) => {
            for u in users {
                let t = target_for(c, conv, u)?;
                for i in 0..n {
                    app.hub.send_user(u, &make(&t, i), None);
                }
            }
        }
    }
    Ok(())
}

/// Messages older than their conversation keeps them. Pinned messages stay, and so does a
/// thread's first message while the thread has newer replies. Returns (messages, files,
/// finished: nothing more was due).
fn retention(app: &App, now: i64, deadline: Instant) -> rusqlite::Result<(usize, usize, bool)> {
    let st = app.settings().privacy;
    {
        let mut g = app.jobs.retention.lock().unwrap();
        if g.0.is_none_or(|t| t.elapsed() >= CURSOR_RESET) {
            g.1.clear();
            g.0 = Some(Instant::now());
        }
    }
    let mut work: Vec<(Option<i64>, i64)> = {
        let c = app.db.lock().unwrap();
        let mut q = c.prepare_cached("SELECT ch.id, p.retention_days FROM channels ch LEFT JOIN channel_privacy p ON p.channel_id = ch.id ORDER BY ch.id")?;
        let rows = q.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?)))?;
        let mut v = Vec::new();
        for row in rows {
            let (ch, own) = row?;
            let days = own.unwrap_or(st.retention_days);
            if days > 0 {
                v.push((Some(ch), now - days * 86_400_000));
            }
        }
        v
    };
    if st.retention_dms && st.retention_days > 0 {
        work.push((None, now - st.retention_days * 86_400_000));
    }
    let mut total = (0, 0);
    for (conv, cutoff) in work {
        loop {
            if Instant::now() >= deadline {
                return Ok((total.0, total.1, false));
            }
            let from = app.jobs.retention.lock().unwrap().1.get(&conv).copied().unwrap_or((i64::MIN, i64::MIN));
            let (seen, last, paths) = {
                let c = app.db.lock().unwrap();
                // `keep`: pinned, or the root of a thread with a reply newer than the cutoff.
                // INDEXED BY: with statistics (ANALYZE, `PRAGMA optimize`) SQLite thinks
                // `thread = ?` matches half the table (most rows are NULL) and scans it
                // once per row instead.
                let sql = match conv {
                    Some(_) => "SELECT m.id, m.ts, (m.pinned_at IS NOT NULL OR EXISTS (SELECT 1 FROM messages r INDEXED BY messages_thread WHERE r.thread = m.id AND r.ts >= ?2))
                                FROM messages m WHERE m.channel_id = ?1 AND m.ts < ?2 AND m.ts >= ?3 AND (m.ts > ?3 OR m.id > ?4)
                                ORDER BY m.ts, m.id LIMIT ?5",
                    None => "SELECT m.id, m.ts, (m.pinned_at IS NOT NULL OR EXISTS (SELECT 1 FROM messages r INDEXED BY messages_thread WHERE r.thread = m.id AND r.ts >= ?2))
                             FROM messages m WHERE m.dm_id IS NOT NULL AND m.ts < ?2 AND m.ts >= ?3 AND (m.ts > ?3 OR m.id > ?4)
                             ORDER BY m.ts, m.id LIMIT ?5",
                };
                let mut q = c.prepare_cached(sql)?;
                let rows: Vec<(i64, i64, bool)> = q
                    .query_map(rusqlite::params![conv, cutoff, from.0, from.1, BATCH as i64], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                    .collect::<rusqlite::Result<_>>()?;
                drop(q);
                let ids: Vec<i64> = rows.iter().filter(|r| !r.2).map(|r| r.0).collect();
                let paths = purge_rows(&c, &ids)?;
                total.0 += ids.len();
                (rows.len(), rows.last().map(|r| (r.1, r.0)), paths)
            };
            total.1 += paths.len();
            remove_files(app, &paths);
            if let Some(last) = last {
                app.jobs.retention.lock().unwrap().1.insert(conv, last);
            }
            if seen < BATCH {
                break;
            }
            std::thread::sleep(BATCH_PAUSE);
        }
    }
    Ok((total.0, total.1, true))
}

/// Forgets the remembered retention positions (settings that changed).
pub(crate) fn retention_reset(app: &App) {
    app.jobs.retention.lock().unwrap().0 = None;
}

/// One audit entry per cleanup instead of one per minute: written when a run finds
/// nothing more to delete, or hourly during a long cleanup.
fn note_pruned(c: &Connection, n: usize, files: usize, done: bool) {
    let mut g = PRUNED.lock().unwrap();
    if n > 0 {
        g.0 += n;
        g.1 += files;
        g.2.get_or_insert_with(Instant::now);
    }
    let due = g.0 > 0 && (done || g.2.is_some_and(|t| t.elapsed() >= Duration::from_secs(3_600)));
    if !due {
        return;
    }
    let data = json!({"messages": g.0, "files": g.1});
    if let Err(e) = c.execute("INSERT INTO audit (ts, actor, action, target, data) VALUES (?1, NULL, 'retention.prune', NULL, ?2)", rusqlite::params![now_ms(), data.to_string()]) {
        tracing::warn!("denetim kaydı yazılamadı: {e}");
        return;
    }
    *g = (0, 0, None);
}

// ------------------------------------------------------------------ the panel

/// Yönetim → Saklama: the server-wide value and each channel's.
pub(crate) fn retention_view(app: &App) -> Result<Value, ApiError> {
    let st = app.settings().privacy;
    let c = app.db.lock().unwrap();
    let mut channels = Vec::new();
    for (ch, members) in db::all_channels(&c)? {
        let own = channel_retention(&c, ch.id)?;
        let pinned: i64 = c.query_row_cached("SELECT COUNT(*) FROM messages WHERE channel_id = ?1 AND pinned_at IS NOT NULL AND deleted = 0", [ch.id], |r| r.get(0))?;
        let count: i64 = c.query_row_cached("SELECT COUNT(*) FROM messages WHERE channel_id = ?1", [ch.id], |r| r.get(0))?;
        let oldest: Option<i64> = c.query_row_cached("SELECT MIN(ts) FROM messages WHERE channel_id = ?1", [ch.id], |r| r.get(0))?;
        channels.push(json!({
            "name": ch.name, "kind": ch.kind, "members": members, "days": own,
            "effective": own.unwrap_or(st.retention_days), "messages": count, "pinned": pinned, "oldest": oldest,
            "disappear": disappear_of(&c, Conv::Channel(ch.id))?,
        }));
    }
    let dms: i64 = c.query_row_cached("SELECT COUNT(*) FROM messages WHERE dm_id IS NOT NULL", [], |r| r.get(0))?;
    let last: Option<(i64, String)> = c
        .query_row_cached("SELECT ts, data FROM audit WHERE action = 'retention.prune' ORDER BY id DESC LIMIT 1", [], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?;
    Ok(json!({
        "days": st.retention_days, "dms": st.retention_dms, "choices": crate::settings::RETENTION_DAYS,
        "purge_notice": st.purge_notice,
        "channels": channels, "dm_messages": dms,
        "last_prune": last.map(|(ts, d)| json!({"ts": ts, "data": serde_json::from_str::<Value>(&d).unwrap_or(Value::Null)})),
    }))
}

/// Saves Yönetim → Saklama: {days, dms, channels: {name: days | null}}.
pub(crate) fn retention_save(app: &App, me: i64, p: &Value) -> Result<Value, ApiError> {
    let days = i(p, "days")?;
    if !crate::settings::RETENTION_DAYS.contains(&days) {
        return Err(bad(tx!("error.retention_days")));
    }
    let dms = p.get("dms").and_then(Value::as_bool).unwrap_or(false);
    let mut changes = serde_json::Map::new();
    {
        let c = app.db.lock().unwrap();
        if let Some(map) = p.get("channels").and_then(Value::as_object) {
            for (name, v) in map {
                let Some(ch) = db::channel_by_name(&c, name)? else { continue };
                let want = match v {
                    Value::Null => None,
                    v => match v.as_i64().filter(|d| crate::settings::RETENTION_DAYS.contains(d)) {
                        Some(d) => Some(d),
                        None => return Err(bad(tx!("error.retention_values", name = name))),
                    },
                };
                if channel_retention(&c, ch.id)? != want {
                    set_channel_retention(&c, ch.id, want)?;
                    changes.insert(ch.name.clone(), json!(want));
                }
            }
        }
    }
    let mut st = app.settings();
    // The bulk-delete line (karar 0050 §L) lives on the same page.
    let notice = p.get("purge_notice").and_then(Value::as_bool).unwrap_or(st.privacy.purge_notice);
    let server_changed = st.privacy.retention_days != days || st.privacy.retention_dms != dms || st.privacy.purge_notice != notice;
    st.privacy.retention_days = days;
    st.privacy.retention_dms = dms;
    st.privacy.purge_notice = notice;
    if server_changed {
        app.save_settings(st).map_err(|e| ApiError::new(code::INTERNAL, e))?;
    }
    if server_changed || !changes.is_empty() {
        retention_reset(app);
        let c = app.db.lock().unwrap();
        crate::audit::log(&c, me, "retention.update", None, json!({"days": days, "dms": dms, "purge_notice": notice, "channels": changes}))?;
    }
    retention_view(app)
}
