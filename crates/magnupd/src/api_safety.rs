//! Güvendeyim (karar 0051 §A): a server-wide "are you safe?" poll.
//!
//! The owner and administrators (`ADMIN`) start one (`safety.start {title, note?,
//! minutes?}`); one runs at a time. Every member answers `ok` ("Güvendeyim") or `help`
//! ("Yardım lazım"), with an optional short note and an optional location
//! (`safety.answer`). Answers may also arrive later through Yakındakiler (`nearby.upload`,
//! `via: "nearby"`); the newer answer of a person wins. A poll ends by hand
//! (`safety.end`) or when its time is up (`ends`; checked when read, no timer).
//!
//! Who sees what: everyone sees the poll, the counts, each person's answer and note, and
//! who has not answered; a location only the person, the one who started the poll and
//! administrators see. Events: `safety.poll {poll}` (started, ended), `safety.answer
//! {poll, answer, counts}` to everyone online (without the location).

use super::*;

pub const TITLE_MAX: usize = 100;
pub const NOTE_MAX: usize = 140;
/// Names of people who have not answered, at most (the count is always exact).
const UNANSWERED_MAX: usize = 300;

pub(super) fn handle(app: &App, conn: &Conn, m: &str, p: &Value) -> R {
    let me = conn.me()?.clone();
    match m {
        "safety.start" => start(app, &me, p),
        "safety.end" => end(app, &me, p),
        "safety.answer" => answer(app, &me, p),
        "safety.get" => get(app, &me, p),
        "safety.list" => list(app, &me),
        "safety.active" => active(app, &me),
        _ => Err(bad(tx!("error.unknown_method", method = m))),
    }
}

struct Poll {
    id: i64,
    title: String,
    note: String,
    by: Option<i64>,
    created: i64,
    ends: Option<i64>,
    ended: Option<i64>,
}

impl Poll {
    fn active(&self, now: i64) -> bool {
        self.ended.is_none() && self.ends.is_none_or(|e| e > now)
    }

    /// When it ended or will end (None: open until someone ends it).
    fn closed_at(&self) -> Option<i64> {
        match (self.ended, self.ends) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }
}

const POLL_COLS: &str = "id, title, note, by_id, created, ends, ended";

fn poll_row(r: &rusqlite::Row) -> rusqlite::Result<Poll> {
    Ok(Poll { id: r.get(0)?, title: r.get(1)?, note: r.get(2)?, by: r.get(3)?, created: r.get(4)?, ends: r.get(5)?, ended: r.get(6)? })
}

fn poll_by_id(c: &Connection, id: i64) -> Result<Option<Poll>, ApiError> {
    Ok(c.query_row_cached(&format!("SELECT {POLL_COLS} FROM safety_polls WHERE id = ?1"), [id], poll_row).optional()?)
}

fn current(c: &Connection, now: i64) -> Result<Option<Poll>, ApiError> {
    Ok(c
        .query_row_cached(
            &format!("SELECT {POLL_COLS} FROM safety_polls WHERE ended IS NULL AND (ends IS NULL OR ends > ?1) ORDER BY id DESC LIMIT 1"),
            [now],
            poll_row,
        )
        .optional()?)
}

fn is_admin(c: &Connection, user: i64) -> Result<bool, ApiError> {
    Ok(perms::base(c, user)? & perms::ADMIN != 0)
}

fn members_count(c: &Connection) -> Result<i64, ApiError> {
    Ok(c.query_row_cached("SELECT COUNT(*) FROM users WHERE verified = 1 AND kind = 'user' AND suspended_at IS NULL", [], |r| r.get(0))?)
}

fn counts(c: &Connection, poll: i64) -> Result<Value, ApiError> {
    let (mut ok, mut help) = (0i64, 0i64);
    let mut st = c.prepare_cached("SELECT status, COUNT(*) FROM safety_answers WHERE poll_id = ?1 GROUP BY status")?;
    for row in st.query_map([poll], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
        let (s, n) = row?;
        if s == "ok" {
            ok = n;
        } else {
            help = n;
        }
    }
    let members = members_count(c)?;
    Ok(json!({"ok": ok, "help": help, "members": members, "none": (members - ok - help).max(0)}))
}

fn summary(c: &Connection, p: &Poll, now: i64) -> Result<Value, ApiError> {
    let by = match p.by {
        Some(u) => db::user_by_id(c, u)?.map(|u| u.username),
        None => None,
    };
    Ok(json!({
        "id": p.id, "title": p.title, "note": p.note, "by": by, "created": p.created,
        "ends": p.ends, "ended": p.ended, "active": p.active(now), "counts": counts(c, p.id)?,
    }))
}

fn answer_json(r: &rusqlite::Row, with_loc: bool) -> rusqlite::Result<Value> {
    let mut v = json!({
        "user": r.get::<_, String>(0)?, "status": r.get::<_, String>(1)?, "note": r.get::<_, String>(2)?,
        "ts": r.get::<_, i64>(6)?, "via": r.get::<_, String>(7)?, "hops": r.get::<_, i64>(8)?,
    });
    if with_loc {
        if let (Some(lat), Some(lon)) = (r.get::<_, Option<f64>>(3)?, r.get::<_, Option<f64>>(4)?) {
            v["loc"] = json!({"lat": lat, "lon": lon, "acc": r.get::<_, Option<i64>>(5)?});
        }
    }
    Ok(v)
}

const ANSWER_COLS: &str = "u.username, a.status, a.note, a.lat, a.lon, a.acc, a.ts, a.via, a.hops";

/// A location the person chose to share: `{lat, lon, acc?}` (acc in metres).
pub fn location(v: Option<&Value>) -> Option<(f64, f64, Option<i64>)> {
    let v = v?;
    let lat = v.get("lat")?.as_f64()?;
    let lon = v.get("lon")?.as_f64()?;
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) || !lat.is_finite() || !lon.is_finite() {
        return None;
    }
    let round = |x: f64| (x * 100_000.0).round() / 100_000.0;
    let acc = v.get("acc").and_then(Value::as_i64).map(|a| a.clamp(0, 100_000));
    Some((round(lat), round(lon), acc))
}

/// The poll an answer made at `ts` belongs to: the named one if it ran then, otherwise the
/// one running then (an answer through Yakındakiler may not know the poll's id).
pub fn poll_for(c: &Connection, named: Option<i64>, ts: i64) -> Result<Option<i64>, ApiError> {
    let skew = magnup_proto::nearby::CLOCK_SKEW_MS;
    let ran_then = |p: &Poll| p.created <= ts + skew && p.closed_at().is_none_or(|e| ts <= e + skew);
    if let Some(id) = named {
        if let Some(p) = poll_by_id(c, id)? {
            if ran_then(&p) {
                return Ok(Some(p.id));
            }
        }
    }
    let mut st = c.prepare_cached(&format!("SELECT {POLL_COLS} FROM safety_polls WHERE created <= ?1 ORDER BY id DESC LIMIT 5"))?;
    let recent: Vec<Poll> = st.query_map([ts + skew], poll_row)?.collect::<rusqlite::Result<_>>()?;
    Ok(recent.into_iter().find(|p| ran_then(p)).map(|p| p.id))
}

/// Stores an answer (the newer one of a person wins) and tells everyone online.
#[allow(clippy::too_many_arguments)]
pub fn record(app: &App, c: &Connection, poll: i64, user: i64, status: &str, note: &str, loc: Option<(f64, f64, Option<i64>)>, ts: i64, via: &str, hops: u32) -> Result<(), ApiError> {
    let (lat, lon, acc) = match loc {
        Some((a, b, c)) => (Some(a), Some(b), c),
        None => (None, None, None),
    };
    let n = c.execute(
        "INSERT INTO safety_answers (poll_id, user_id, status, note, lat, lon, acc, ts, via, hops) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT (poll_id, user_id) DO UPDATE SET status = excluded.status, note = excluded.note, lat = excluded.lat, lon = excluded.lon,
           acc = excluded.acc, ts = excluded.ts, via = excluded.via, hops = excluded.hops
         WHERE excluded.ts >= safety_answers.ts",
        rusqlite::params![poll, user, status, note, lat, lon, acc, ts, via, hops],
    )?;
    if n == 0 {
        return Ok(());
    }
    let a = c.query_row_cached(
        &format!("SELECT {ANSWER_COLS} FROM safety_answers a JOIN users u ON u.id = a.user_id WHERE a.poll_id = ?1 AND a.user_id = ?2"),
        rusqlite::params![poll, user],
        |r| answer_json(r, false),
    )?;
    app.hub.send_all(&event("safety.answer", json!({"poll": poll, "answer": a, "counts": counts(c, poll)?})));
    Ok(())
}

fn start(app: &App, me: &AuthUser, p: &Value) -> R {
    let title = os(p, "title").unwrap_or("").trim();
    let note = os(p, "note").unwrap_or("").trim();
    if title.is_empty() || title.chars().count() > TITLE_MAX {
        return Err(bad(tx!("safety.err.title", max = TITLE_MAX)));
    }
    if note.chars().count() > 300 {
        return Err(bad(tx!("safety.err.note_short")));
    }
    let minutes = p.get("minutes").and_then(Value::as_i64);
    if minutes.is_some_and(|m| !(10..=7 * 24 * 60).contains(&m)) {
        return Err(bad(tx!("safety.err.minutes")));
    }
    let now = now_ms();
    let c = app.db.lock().unwrap();
    if !is_admin(&c, me.id)? {
        return Err(ApiError::new(code::FORBIDDEN, tx!("safety.err.admins_start")));
    }
    if current(&c, now)?.is_some() {
        return Err(ApiError::new(code::CONFLICT, tx!("safety.err.running")));
    }
    c.execute(
        "INSERT INTO safety_polls (title, note, by_id, created, ends) VALUES (?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![title, note, me.id, now, minutes.map(|m| now + m * 60_000)],
    )?;
    let id = c.last_insert_rowid();
    crate::audit::log(&c, me.id, "safety.start", Some(title), json!({"poll": id, "minutes": minutes}))?;
    let poll = summary(&c, &poll_by_id(&c, id)?.expect("just inserted"), now)?;
    app.hub.send_all(&event("safety.poll", json!({"poll": poll})));
    Ok(json!({"poll": poll}))
}

fn end(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = i(p, "id")?;
    let now = now_ms();
    let c = app.db.lock().unwrap();
    let poll = poll_by_id(&c, id)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("safety.err.no_poll")))?;
    if poll.by != Some(me.id) && !is_admin(&c, me.id)? {
        return Err(ApiError::new(code::FORBIDDEN, tx!("safety.err.admins_end")));
    }
    if poll.active(now) {
        c.execute("UPDATE safety_polls SET ended = ?2 WHERE id = ?1", rusqlite::params![id, now])?;
        crate::audit::log(&c, me.id, "safety.end", Some(&poll.title), json!({"poll": id}))?;
    }
    let poll = summary(&c, &poll_by_id(&c, id)?.expect("exists"), now)?;
    app.hub.send_all(&event("safety.poll", json!({"poll": poll})));
    Ok(json!({"poll": poll}))
}

fn answer(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = i(p, "id")?;
    let status = s(p, "status")?;
    if !matches!(status, "ok" | "help") {
        return Err(bad(tx!("safety.err.status")));
    }
    let note = os(p, "note").unwrap_or("").trim();
    if note.chars().count() > NOTE_MAX {
        return Err(bad(tx!("safety.err.note", max = NOTE_MAX)));
    }
    let loc = location(p.get("loc"));
    if p.get("loc").is_some_and(|v| !v.is_null()) && loc.is_none() {
        return Err(bad(tx!("safety.err.loc")));
    }
    let now = now_ms();
    let c = app.db.lock().unwrap();
    let poll = poll_by_id(&c, id)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("safety.err.no_poll")))?;
    if !poll.active(now) {
        return Err(ApiError::new(code::FORBIDDEN, tx!("safety.err.ended")));
    }
    if db::user_by_id(&c, me.id)?.is_none_or(|u| u.kind != "user") {
        return Err(ApiError::new(code::FORBIDDEN, tx!("safety.err.people_only")));
    }
    record(app, &c, id, me.id, status, note, loc, now, "online", 0)?;
    mine(&c, id, me.id).map(|a| json!({"answer": a, "counts": counts(&c, id).unwrap_or(Value::Null)}))
}

fn mine(c: &Connection, poll: i64, user: i64) -> R {
    Ok(c
        .query_row_cached(
            &format!("SELECT {ANSWER_COLS} FROM safety_answers a JOIN users u ON u.id = a.user_id WHERE a.poll_id = ?1 AND a.user_id = ?2"),
            rusqlite::params![poll, user],
            |r| answer_json(r, true),
        )
        .optional()?
        .unwrap_or(Value::Null))
}

fn get(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = i(p, "id")?;
    let now = now_ms();
    let c = app.db.lock().unwrap();
    let poll = poll_by_id(&c, id)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("safety.err.no_poll")))?;
    let sees_loc = poll.by == Some(me.id) || is_admin(&c, me.id)?;
    // Help first, then the newest.
    let mut st = c.prepare_cached(&format!(
        "SELECT {ANSWER_COLS}, a.user_id FROM safety_answers a JOIN users u ON u.id = a.user_id WHERE a.poll_id = ?1
         ORDER BY a.status = 'ok', a.ts DESC LIMIT 5000"
    ))?;
    let answers: Vec<Value> = st
        .query_map([id], |r| {
            let uid: i64 = r.get(9)?;
            answer_json(r, sees_loc || uid == me.id)
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut st = c.prepare_cached(
        "SELECT username FROM users WHERE verified = 1 AND kind = 'user' AND suspended_at IS NULL
         AND id NOT IN (SELECT user_id FROM safety_answers WHERE poll_id = ?1) ORDER BY lower(username) LIMIT ?2",
    )?;
    let unanswered: Vec<String> = st.query_map(rusqlite::params![id, UNANSWERED_MAX as i64], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let summary = summary(&c, &poll, now)?;
    let none = summary["counts"]["none"].clone();
    Ok(json!({
        "poll": summary, "answers": answers, "unanswered": unanswered, "unanswered_count": none,
        "mine": mine(&c, id, me.id)?, "locations": sees_loc,
    }))
}

fn list(app: &App, me: &AuthUser) -> R {
    let now = now_ms();
    let c = app.db.lock().unwrap();
    let mut st = c.prepare_cached(&format!("SELECT {POLL_COLS} FROM safety_polls ORDER BY id DESC LIMIT 20"))?;
    let polls: Vec<Poll> = st.query_map([], poll_row)?.collect::<rusqlite::Result<_>>()?;
    let mut out = Vec::with_capacity(polls.len());
    for p in &polls {
        out.push(summary(&c, p, now)?);
    }
    Ok(json!({"polls": out, "can_start": is_admin(&c, me.id)?}))
}

fn active(app: &App, me: &AuthUser) -> R {
    let now = now_ms();
    let c = app.db.lock().unwrap();
    let can = is_admin(&c, me.id)?;
    match current(&c, now)? {
        Some(p) => Ok(json!({"poll": summary(&c, &p, now)?, "mine": mine(&c, p.id, me.id)?, "can_start": can})),
        None => Ok(json!({"poll": null, "mine": null, "can_start": can})),
    }
}
