//! Telsiz (push-to-talk) channels (karar 0051 §B, docs/TELSIZ.md, PROTOCOL §33). A child
//! module of `api`.
//!
//! * One person talks at a time: `ptt.talk` asks for the floor, which the server keeps in
//!   memory per channel ([`Floors`]). While someone holds it, everyone else is refused.
//! * The speaker records while holding the button, then uploads the recording (a normal
//!   `/api/upload`) and posts it with `ptt.send`, which also frees the floor. The clip is
//!   a channel message with `extra.voice` and `extra.ptt`, so history, unread counts,
//!   deletion and notifications work as for any message.
//! * Clips carry an expiry (`messages.expires`, the disappearing-message machinery):
//!   5 minutes unless the channel says otherwise (`ptt_channels.ttl`). The minute job
//!   deletes them in batches of 200 together with their files.
//! * The floor is freed when the clip is posted, when the speaker lets go without a clip,
//!   when their connection closes, when a moderator cuts them off, and by [`sweep`]
//!   (every second) when the speaker overstays: 60 s of talking (+3 s slack), then 20 s
//!   to upload.
//!
//! Lock order: database, then the floors map. Every change of the map and the `ptt.floor`
//! event that tells it happen under one database lock, so events go out in the order the
//! changes were made (otherwise a late "free" of the last speaker could arrive after the
//! next speaker's "talking" and unlock everyone's button).

use super::*;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

/// The longest clip (ms).
pub const MAX_CLIP_MS: i64 = 60_000;
/// Time after letting go of the button to upload and post the clip (ms).
pub const SEND_GRACE_MS: i64 = 20_000;
/// Network slack on top of [`MAX_CLIP_MS`] before the server stops waiting for the speaker.
const SLACK_MS: i64 = 3_000;
/// How long clips are kept when the channel says nothing (seconds).
/// 5 minutes: only people there at the time hear it, like a real walkie-talkie (karar 0051,
/// proje sahibi: telsizde kayıt beklemiyordu). Longer lifetimes are a channel setting.
pub const DEFAULT_TTL: i64 = 300;
/// Lifetimes a channel may choose (seconds; 0 = forever): 5 min, 1 h, 6 h, 1 day, 3 days, 7 days.
pub const TTLS: &[i64] = &[300, 3_600, 21_600, 86_400, 259_200, 604_800, 0];

/// Who holds the floor of one channel.
#[derive(Clone, Debug)]
pub struct Floor {
    pub user: i64,
    pub username: String,
    /// The connection that asked: closing it frees the floor.
    pub conn: u64,
    /// When the floor was given (ms).
    pub since: i64,
    /// The button was let go; the clip is on its way.
    pub sending: bool,
    /// When the server stops waiting (ms): see the module notes.
    pub deadline: i64,
}

/// After a long floor (at least `LONG_MS`) ends, the same person waits `TURN_MS` before
/// taking it again, so that others get a turn and nobody holds the channel for good.
const TURN_MS: i64 = 3_000;
const LONG_MS: i64 = 30_000;

/// Floors by channel id. Small: one entry per channel where someone is talking now.
#[derive(Default)]
pub struct Floors {
    pub map: Mutex<HashMap<i64, Floor>>,
    /// The last speaker of each channel and when their floor ended (lock after `map`).
    last: Mutex<HashMap<i64, (i64, i64)>>,
}

impl Floors {
    fn ended(&self, channel: i64, f: &Floor) {
        let now = now_ms();
        if now - f.since < LONG_MS {
            return;
        }
        let mut last = self.last.lock().unwrap();
        if last.len() > 10_000 {
            last.retain(|_, (_, at)| now - *at < TURN_MS);
        }
        last.insert(channel, (f.user, now));
    }

    fn must_wait(&self, channel: i64, user: i64) -> bool {
        self.last.lock().unwrap().get(&channel).is_some_and(|(u, at)| *u == user && now_ms() - *at < TURN_MS)
    }
}

impl Floor {
    fn to_json(&self) -> Value {
        json!({"user": self.username, "since": self.since, "state": if self.sending { "sending" } else { "talking" }, "max_ms": MAX_CLIP_MS})
    }
}

/// The clip lifetime of a telsiz channel (seconds, 0 = forever).
pub(crate) fn ttl_of(ch: &db::ChannelRow) -> i64 {
    ch.ptt_ttl.unwrap_or(DEFAULT_TTL)
}

pub(crate) fn valid_ttl(v: i64) -> bool {
    TTLS.contains(&v)
}

/// A new telsiz channel: its clip lifetime (the default when `ttl` is missing or not one
/// of [`TTLS`]).
pub(crate) fn on_create(c: &Connection, ch: i64, ttl: Option<i64>) -> rusqlite::Result<()> {
    let ttl = ttl.filter(|t| valid_ttl(*t)).unwrap_or(DEFAULT_TTL);
    c.execute("INSERT OR REPLACE INTO ptt_channels (channel_id, ttl) VALUES (?1, ?2)", rusqlite::params![ch, ttl])?;
    Ok(())
}

/// A new lifetime from the channel settings: stored now; clips already there get their new
/// expiry in the background, 200 at a time ([`restamp`]).
pub(crate) fn set_ttl(app: &App, c: &Connection, ch: i64, ttl: i64) -> Result<(), ApiError> {
    if !valid_ttl(ttl) {
        return Err(bad(tx!("ptt.err.ttl")));
    }
    c.execute("INSERT OR REPLACE INTO ptt_channels (channel_id, ttl) VALUES (?1, ?2)", rusqlite::params![ch, ttl])?;
    if let Some(arc) = app.bots.app() {
        if tokio::runtime::Handle::try_current().is_ok() {
            tokio::task::spawn_blocking(move || {
                if let Err(e) = restamp(&arc, ch) {
                    tracing::warn!("telsiz seslerinin süresi güncellenemedi: {e}");
                }
            });
        }
    }
    Ok(())
}

/// Gives the clips of a channel the expiry its current lifetime says, in batches of 200 by
/// id, releasing the lock between batches (docs/PERFORMANS.md §6).
pub fn restamp(app: &App, ch: i64) -> rusqlite::Result<()> {
    let mut after = 0i64;
    loop {
        let last = {
            let c = app.db.lock().unwrap();
            let ttl: i64 = c.query_row("SELECT ttl FROM ptt_channels WHERE channel_id = ?1", [ch], |r| r.get(0)).optional()?.unwrap_or(DEFAULT_TTL);
            // The slice is read by id (index), then only telsiz clips are touched: other
            // messages of the channel (bot or system lines, disappearing messages) keep
            // their own expiry.
            let rows: Vec<(i64, bool)> = c
                .prepare_cached(
                    "SELECT id, COALESCE(json_extract(extra, '$.ptt'), 0) = 1 FROM messages INDEXED BY messages_channel
                     WHERE channel_id = ?1 AND id > ?2 ORDER BY id LIMIT 200",
                )?
                .query_map(rusqlite::params![ch, after], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
            let tx = c.unchecked_transaction()?;
            for (id, _) in rows.iter().filter(|(_, clip)| *clip) {
                if ttl > 0 {
                    tx.prepare_cached("UPDATE messages SET expires = ts + ?2 WHERE id = ?1")?.execute(rusqlite::params![id, ttl * 1000])?;
                } else {
                    tx.prepare_cached("UPDATE messages SET expires = NULL WHERE id = ?1")?.execute([id])?;
                }
            }
            tx.commit()?;
            if rows.len() < 200 {
                None
            } else {
                rows.last().map(|r| r.0)
            }
        };
        match last {
            Some(id) => after = id,
            None => return Ok(()),
        }
        std::thread::sleep(Duration::from_millis(3));
    }
}

/// The telsiz channel named in `p.target` (I must be a member and see it).
fn channel(c: &Connection, me: &AuthUser, p: &Value) -> Result<(db::ChannelRow, u64), ApiError> {
    let target = s(p, "target")?;
    let ch = db::channel_by_name(c, target)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_channel_named", channel = target)))?;
    let mine = ch_perms(c, &ch, me.id)?;
    if mine & perms::VIEW == 0 {
        return Err(ApiError::new(code::NOT_FOUND, tx!("error.no_channel_named", channel = target)));
    }
    if ch.kind != "ptt" {
        return Err(bad(tx!("ptt.err.not_ptt", channel = ch.name)));
    }
    if db::membership(c, ch.id, me.id)?.is_none() {
        return Err(ApiError::new(code::NOT_MEMBER, tx!("error.not_in_channel", channel = ch.name)));
    }
    Ok((ch, mine))
}

/// Refuses people who may not talk here: no `SPEAK`, muted, not yet verified.
fn check_talk(app: &App, c: &Connection, me: &AuthUser, ch: &db::ChannelRow, mine: u64) -> Result<(), ApiError> {
    if mine & perms::SPEAK == 0 {
        return Err(ApiError::new(code::FORBIDDEN, tx!("ptt.err.no_talk")));
    }
    if let Some((_, Some(until))) = db::membership(c, ch.id, me.id)? {
        if until > now_ms() {
            return Err(ApiError::new(code::MUTED, tx!("error.muted_here")));
        }
    }
    moderation::check_verification(app, c, me.id)
}

/// Tells everyone in the channel who can read it where the floor is.
fn tell(app: &App, c: &Connection, ch: &db::ChannelRow, d: Value) -> Result<(), ApiError> {
    let conv = Conv::Channel(ch.id);
    let users = store::readers(app, c, conv, participants(c, conv)?);
    let mut d = d;
    d["target"] = json!(ch.name);
    app.hub.send_users(&users, &event("ptt.floor", d), None);
    Ok(())
}

fn free_json(reason: &str, was: &str) -> Value {
    json!({"user": null, "reason": reason, "was": was})
}

pub(super) fn handle(app: &App, conn: &Conn, m: &str, p: &Value) -> R {
    let me = conn.me()?.clone();
    match m {
        // {target} -> {ttl, max_ms, grace_ms, speaker, can_talk, can_cut}
        "ptt.state" => {
            let c = app.db.lock().unwrap();
            let (ch, mine) = channel(&c, &me, p)?;
            let can_talk = check_talk(app, &c, &me, &ch, mine).is_ok();
            drop(c);
            let speaker = app.ptt.map.lock().unwrap().get(&ch.id).map(Floor::to_json);
            Ok(json!({
                "ttl": ttl_of(&ch), "max_ms": MAX_CLIP_MS, "grace_ms": SEND_GRACE_MS, "speaker": speaker,
                "can_talk": can_talk, "can_cut": mine & perms::VOICE_MODERATE != 0, "ttls": TTLS,
            }))
        }
        // {target} -> {since, max_ms}; conflict while someone else talks.
        "ptt.talk" => {
            let c = app.db.lock().unwrap();
            let (ch, mine) = channel(&c, &me, p)?;
            check_talk(app, &c, &me, &ch, mine)?;
            let now = now_ms();
            let floor = {
                let mut map = app.ptt.map.lock().unwrap();
                if let Some(f) = map.get(&ch.id) {
                    if f.user == me.id && f.conn == conn.id && !f.sending {
                        // Asked twice (a retry): the same floor.
                        return Ok(json!({"since": f.since, "max_ms": MAX_CLIP_MS}));
                    }
                    let msg = match (f.user == me.id, f.conn == conn.id, f.sending) {
                        (true, true, _) => tx!("ptt.busy.sending_previous").to_string(),
                        (true, false, true) => tx!("ptt.busy.other_device_sending").to_string(),
                        (true, false, false) => tx!("ptt.busy.other_device_talking").to_string(),
                        (false, ..) => tx!("ptt.busy.talking", user = f.username),
                    };
                    return Err(ApiError::new(code::CONFLICT, msg));
                }
                if app.ptt.must_wait(ch.id, me.id) {
                    return Err(ApiError::new(code::CONFLICT, tx!("ptt.busy.turn")));
                }
                let f = Floor { user: me.id, username: me.username.clone(), conn: conn.id, since: now, sending: false, deadline: now + MAX_CLIP_MS + SLACK_MS };
                map.insert(ch.id, f.clone());
                f
            };
            tell(app, &c, &ch, floor.to_json())?;
            Ok(json!({"since": floor.since, "max_ms": MAX_CLIP_MS}))
        }
        // {target, sending?} -> {released}. With `sending: true` the floor stays mine for
        // SEND_GRACE_MS while the clip uploads; without it the floor is free at once.
        "ptt.release" => {
            let c = app.db.lock().unwrap();
            let (ch, _) = channel(&c, &me, p)?;
            let sending = p.get("sending").and_then(Value::as_bool).unwrap_or(false);
            let now = now_ms();
            let out = {
                let mut map = app.ptt.map.lock().unwrap();
                let Some(f) = map.get_mut(&ch.id).filter(|f| f.user == me.id && f.conn == conn.id) else {
                    return Ok(json!({"released": false}));
                };
                if sending && !f.sending {
                    f.sending = true;
                    f.deadline = now + SEND_GRACE_MS;
                    Some(f.to_json())
                } else if sending {
                    None
                } else {
                    let f = map.remove(&ch.id).expect("present");
                    app.ptt.ended(ch.id, &f);
                    Some(free_json("done", &f.username))
                }
            };
            if let Some(d) = out {
                tell(app, &c, &ch, d)?;
            }
            Ok(json!({"released": !sending}))
        }
        // {target} -> {}: a moderator stops whoever is talking; their clip is not posted.
        "ptt.cut" => {
            let c = app.db.lock().unwrap();
            let (ch, mine) = channel(&c, &me, p)?;
            if mine & perms::VOICE_MODERATE == 0 {
                return Err(ApiError::new(code::FORBIDDEN, tx!("ptt.err.cannot_mute")));
            }
            let Some(f) = app.ptt.map.lock().unwrap().remove(&ch.id) else { return Ok(json!({"cut": null})) };
            let mut d = free_json("cut", &f.username);
            d["by"] = json!(me.username);
            tell(app, &c, &ch, d)?;
            crate::audit::log(&c, me.id, "ptt.cut", Some(&ch.name), json!({"user": f.username}))?;
            Ok(json!({"cut": f.username}))
        }
        // {target, attachment, duration, waveform?} -> {message}
        "ptt.send" => send(app, conn, &me, p),
        _ => Err(bad(tx!("error.unknown_method", method = m))),
    }
}

/// Posts the clip of the person holding the floor, and frees the floor.
fn send(app: &App, conn: &Conn, me: &AuthUser, p: &Value) -> R {
    let att = s(p, "attachment")?.to_string();
    let duration = i(p, "duration")?;
    if !(1..=MAX_CLIP_MS + 1_000).contains(&duration) {
        return Err(bad(tx!("ptt.err.max_len")));
    }
    let wave: Vec<u8> = p
        .get("waveform")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_u64).take(64).map(|x| x.min(255) as u8).collect())
        .unwrap_or_default();
    let c = app.db.lock().unwrap();
    let (ch, mine) = channel(&c, me, p)?;
    check_talk(app, &c, me, &ch, mine)?;
    {
        let map = app.ptt.map.lock().unwrap();
        match map.get(&ch.id) {
            Some(f) if f.user == me.id && f.conn == conn.id => {}
            _ => return Err(ApiError::new(code::CONFLICT, tx!("ptt.err.floor_over"))),
        }
    }
    match db::attachment_owner_unattached(&c, &att)? {
        Some((owner, true)) if owner == me.id => {}
        _ => return Err(bad(tx!("error.attachment_not_yours", id = att))),
    }
    let mime: Option<String> = c.query_row("SELECT mime FROM attachments WHERE id = ?1", [&att], |r| r.get(0)).optional()?;
    if !mime.is_some_and(|m| m.starts_with("audio/")) {
        return Err(bad(tx!("ptt.err.audio")));
    }
    let now = now_ms();
    let conv = Conv::Channel(ch.id);
    let extra = json!({"voice": {"duration": duration, "waveform": wave}, "ptt": true});
    let id = db::insert_message_extra(&c, conv, me.id, "", None, None, Some(&extra), now)?;
    let ttl = ttl_of(&ch);
    if ttl > 0 {
        c.execute("UPDATE messages SET expires = ?2 WHERE id = ?1", rusqlite::params![id, now + ttl * 1000])?;
    }
    db::attach(&c, &att, id)?;
    db::set_read(&c, me.id, conv, id)?;
    let row = db::message_by_id(&c, id)?.expect("just inserted");
    let users = participants(&c, conv)?;
    let readers = store::readers(app, &c, conv, users.clone());
    send_new(app, &c, &row, &readers, me.id, None, Some(conn.id))?;
    push::on_message(app, &c, &row, &users);
    inbox::on_message(app, &c, &row, &users);
    let freed = {
        let mut map = app.ptt.map.lock().unwrap();
        match map.get(&ch.id) {
            Some(f) if f.user == me.id && f.conn == conn.id => map.remove(&ch.id),
            _ => None,
        }
    };
    if let Some(f) = freed {
        app.ptt.ended(ch.id, &f);
        tell(app, &c, &ch, free_json("done", &f.username))?;
    }
    let mine = message_proto(app, &c, &row, me.id)?;
    Ok(json!({ "message": mine }))
}

/// A connection closed: floors it held are free.
pub fn on_disconnect(app: &App, conn: u64) {
    if !app.ptt.map.lock().unwrap().values().any(|f| f.conn == conn) {
        return;
    }
    let c = app.db.lock().unwrap();
    let gone: Vec<(i64, Floor)> = {
        let mut map = app.ptt.map.lock().unwrap();
        let ids: Vec<i64> = map.iter().filter(|(_, f)| f.conn == conn).map(|(id, _)| *id).collect();
        ids.into_iter().filter_map(|id| map.remove(&id).map(|f| (id, f))).collect()
    };
    announce(app, &c, gone.into_iter().map(|(id, f)| (id, free_json("left", &f.username))).collect());
}

/// Every second: speakers who overstay. Past the talking limit the floor turns to
/// "sending" (the app may still post what it recorded); past the upload time it is free.
pub fn sweep(app: &App) {
    if !app.ptt.map.lock().unwrap().values().any(|f| f.deadline <= now_ms()) {
        return;
    }
    let c = app.db.lock().unwrap();
    let now = now_ms();
    let changes: Vec<(i64, Value)> = {
        let mut map = app.ptt.map.lock().unwrap();
        let mut out = Vec::new();
        let due: Vec<i64> = map.iter().filter(|(_, f)| f.deadline <= now).map(|(id, _)| *id).collect();
        for id in due {
            let f = map.get_mut(&id).expect("present");
            if !f.sending {
                f.sending = true;
                f.deadline = now + SEND_GRACE_MS;
                let mut d = f.to_json();
                d["reason"] = json!("max");
                out.push((id, d));
            } else {
                let f = map.remove(&id).expect("present");
                app.ptt.ended(id, &f);
                out.push((id, free_json("timeout", &f.username)));
            }
        }
        out
    };
    announce(app, &c, changes);
}

fn announce(app: &App, c: &Connection, changes: Vec<(i64, Value)>) {
    for (id, d) in changes {
        if let Ok(Some(ch)) = db::channel_by_id(c, id) {
            let _ = tell(app, c, &ch, d);
        }
    }
}
