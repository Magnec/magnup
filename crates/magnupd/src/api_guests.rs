//! Guests over the protocol (5.2, karar 0064, PROTOCOL §43): coming in, waiting to be let
//! in, invitations and links, letting in, removing. What a guest may do and see is decided
//! in `crate::guests`; [`gate`] here is the first of the four gates described there.
//! A child module of `api`.

use super::*;
use crate::games::{Status, Table};
use crate::guests::{self as g, Guest};
use crate::settings::GuestSettings;
use rusqlite::params;
use std::collections::HashMap;
use std::sync::Mutex;

const HOUR: i64 = 3_600_000;
/// Someone waiting this long without an answer is no longer waiting.
const WAIT_MS: i64 = 30 * 60_000;
/// A guest by the button who has not been here for this long is gone.
const OPEN_IDLE_MS: i64 = 24 * HOUR;
/// Addresses are kept this long at most.
const IP_KEEP_MS: i64 = 24 * HOUR;
/// Unused or full links are listed this long after they ended.
const LINK_KEEP_MS: i64 = 7 * 24 * HOUR;
const MAX_HOURS: i64 = 24 * 30;
const MAX_USES: i64 = 500;
/// Live links one person may have.
const MAX_LINKS: i64 = 50;
/// Names on a guest's home page: channels, people.
const MAX_HOME: usize = 60;
const MAILS_PER_DAY: usize = 20;
/// Leading zero bits of the button's puzzle: about 65 000 hashes, a second in a browser.
const PUZZLE_BITS: u32 = 16;
const PUZZLE_MS: i64 = 10 * 60_000;
const PUZZLES_MAX: usize = 10_000;

/// What lives only while the server runs.
#[derive(Default)]
pub struct State {
    /// Guests waiting to be let in → the connection they wait on.
    waiting: Mutex<HashMap<i64, u64>>,
    /// The button's puzzles given out → until when.
    puzzles: Mutex<HashMap<String, i64>>,
}

fn no(key: &str) -> ApiError {
    ApiError::new(code::FORBIDDEN, tx!(key))
}

// ------------------------------------------------------------------ gate 1: methods

/// The methods a guest may call, each with what it needs. Closed unless listed: a method
/// added to the server later is refused here until someone decides otherwise.
pub(super) fn gate(app: &App, me: &AuthUser, m: &str, p: &Value) -> Result<(), ApiError> {
    let c = app.db.lock().unwrap();
    let Some(guest) = g::get(&c, me.id)? else {
        return Err(ApiError::new(code::UNAUTHORIZED, tx!("error.session_ended")));
    };
    if guest.state != "in" {
        return Err(ApiError::new(code::UNAUTHORIZED, tx!("guest.err.over")));
    }
    let denied = || no("guest.err.not_allowed");
    let hidden = guest.hidden_to();
    let in_channel = |key: &str| -> Result<(), ApiError> { os(p, key).filter(|t| t.starts_with('#')).map(|_| ()).ok_or_else(denied) };
    // A message from before they came is not there for them.
    let visible = |key: &str| -> Result<(), ApiError> {
        match p.get(key) {
            None | Some(Value::Null) => Ok(()),
            Some(v) if v.as_i64().is_some_and(|id| id > hidden) => Ok(()),
            _ => Err(ApiError::new(code::NOT_FOUND, tx!("error.no_such_message"))),
        }
    };
    // A channel they only read: with what was written before they came, and nothing to say.
    let reads = |key: &str| -> Result<bool, ApiError> {
        match os(p, key).map(|t| db::channel_by_name(&c, t)).transpose()?.flatten() {
            Some(ch) => Ok(g::reads(&c, ch.id, me.id)?),
            None => Ok(false),
        }
    };
    let links = || -> Result<(), ApiError> {
        if !guest.can(g::LINKS) && ["text", "title"].iter().any(|k| os(p, k).is_some_and(g::has_link)) {
            return Err(no("guest.err.no_links"));
        }
        Ok(())
    };
    match m {
        "msg.send" => {
            in_channel("target")?;
            visible("reply_to")?;
            visible("thread")?;
            links()?;
            if ["forward", "poll", "embeds", "components", "e2ee", "silent"].iter().any(|k| p.get(*k).is_some_and(|v| !v.is_null())) {
                return Err(denied());
            }
            // Those who came by the button write slowly everywhere.
            let slow = app.settings().guests.open_slow;
            if guest.via == "open" && slow > 0 {
                let last: Option<i64> = c.query_row_cached("SELECT MAX(ts) FROM messages WHERE from_id = ?1", [me.id], |r| r.get(0))?;
                let wait = last.map_or(0, |t| t + slow * 1000 - now_ms());
                if wait > 0 {
                    return Err(ApiError::new(code::RATE_LIMITED, tx!("error.slowmode_wait", seconds = (wait + 999) / 1000)));
                }
            }
            Ok(())
        }
        "msg.edit" => {
            if !guest.can(g::WRITE) {
                return Err(denied());
            }
            visible("id")?;
            links()
        }
        "msg.delete" | "msg.react" | "msg.unreact" => visible("id"),
        "msg.history" => {
            in_channel("target")?;
            if reads("target")? {
                return Ok(());
            }
            visible("thread")
        }
        "typing" => {
            in_channel("target")?;
            if !guest.can(g::WRITE) || reads("target")? {
                return Err(denied());
            }
            Ok(())
        }
        "read.mark" => in_channel("target"),
        "guest.home" => {
            // Someone called to a table sees that table.
            if guest.can(g::HOME) && guest.table.is_none() {
                Ok(())
            } else {
                Err(denied())
            }
        }
        "channel.part" => in_channel("name"),
        "profile.get" => {
            let who = user_arg(&c, p)?;
            if knows(app, &c, &guest, &who)? {
                Ok(())
            } else {
                Err(ApiError::new(code::NOT_FOUND, tx!("error.no_such_user")))
            }
        }
        "account.update" if p.as_object().is_some_and(|o| o.keys().all(|k| k == "locale")) => Ok(()),
        "emoji.list" | "ping" => Ok(()),
        "voice.join" | "voice.resume" | "voice.offer" | "voice.answer" | "voice.candidate" | "voice.layers" | "voice.mute" | "voice.media" | "voice.hand" | "voice.leave" | "voice.diag" => {
            // A room is a channel they are in or a table they are at (`room_arg`).
            if os(p, "room").is_some_and(|r| r.starts_with('#') || r.starts_with("game:")) && (guest.can(g::VOICE) || m == "voice.leave") {
                Ok(())
            } else {
                Err(denied())
            }
        }
        "game.kinds" | "game.list" => {
            if guest.table.is_some() || guest.can(g::PLAY) || guest.can(g::WATCH) {
                Ok(())
            } else {
                Err(denied())
            }
        }
        "game.create" => {
            if !guest.can(g::PLAY | g::TABLES) || !game_allowed(&app.settings().guests, &guest, os(p, "kind").unwrap_or("")) {
                return Err(denied());
            }
            // In the lobby for those by the button, else in their channel.
            let place = os(p, "place").unwrap_or("");
            if place.starts_with('#') || (place.is_empty() && guest.via == "open") {
                Ok(())
            } else {
                Err(denied())
            }
        }
        "game.get" | "game.join" | "game.start" | "game.leave" | "game.watch" | "game.move" | "game.rematch" | "game.chat" | "game.react" | "game.spectator_chat" | "game.kick" | "game.close" => {
            if m == "game.join" && !guest.can(g::PLAY) {
                return Err(denied());
            }
            if m == "game.watch" && p.get("on").and_then(Value::as_bool).unwrap_or(true) && !guest.can(g::WATCH) {
                return Err(denied());
            }
            if m == "game.chat" && !guest.can(g::WATCH) && !guest.can(g::WRITE) {
                return Err(denied());
            }
            if m == "game.chat" {
                links()?;
            }
            let id = i(p, "id")?;
            // `handle` checks that they may see the table; a tournament's or another
            // developer's game is never one of theirs.
            let ok = app.games.map.lock().unwrap().get(&id).is_some_and(|t| can_see_table(&app.settings().guests, &c, &guest, t).unwrap_or(false));
            if ok {
                Ok(())
            } else {
                Err(ApiError::new(code::NOT_FOUND, tx!("game.err.no_such_table")))
            }
        }
        _ => Err(denied()),
    }
}

/// Someone a guest has met: wrote where they are since they came (or in a channel they
/// read), is in a voice room or at a table with them, or is a guest or themselves. Where
/// the panel shows who is online (PEOPLE), those too.
fn knows(app: &App, c: &Connection, guest: &Guest, who: &db::UserRow) -> Result<bool, ApiError> {
    if who.id == guest.id || who.kind == "guest" {
        return Ok(true);
    }
    if guest.can(g::HOME | g::PEOPLE) && guest.table.is_none() && who.kind == "user" && app.hub.is_online(who.id) {
        return Ok(true);
    }
    let wrote: bool = c.query_row_cached(
        "SELECT EXISTS(SELECT 1 FROM messages m JOIN members b ON b.channel_id = m.channel_id AND b.user_id = ?1 WHERE m.from_id = ?2 AND (m.id > ?3 OR b.role = 'reader'))",
        params![guest.id, who.id, guest.hidden_to()],
        |r| r.get(0),
    )?;
    if wrote || crate::voice::same_room(app, guest.id, who.id) {
        return Ok(true);
    }
    let set = app.settings().guests;
    let tables = app.games.map.lock().unwrap();
    for t in tables.values().filter(|t| t.audience().contains(&who.id)) {
        if can_see_table(&set, c, guest, t)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// What a guest sees of someone: name and picture.
pub(super) fn card(u: &db::UserRow, public_url: &str) -> proto::User {
    card_with(u, public_url, false)
}

/// The same, with what they wrote about themselves where the panel shows it (CARDS).
pub(super) fn card_with(u: &db::UserRow, public_url: &str, about: bool) -> proto::User {
    let mut u = u.to_proto(public_url);
    if !about {
        u.about = String::new();
    }
    u.roles = Vec::new();
    u.role = "member".into();
    u
}

/// May a guest play this game?
pub(crate) fn game_allowed(s: &GuestSettings, guest: &Guest, kind: &str) -> bool {
    crate::games::kind(kind).is_some() && if guest.via == "open" { s.open_games.iter().any(|k| k == kind) } else { !s.games_off.iter().any(|k| k == kind) }
}

/// Gate 4 for tables: the one they were called to; otherwise tables opened to guests, in
/// their channels, and in the lobby for those who came by the button.
pub(crate) fn can_see_table(s: &GuestSettings, c: &Connection, guest: &Guest, t: &Table) -> Result<bool, ApiError> {
    if !t.guests || t.external.is_some() || t.tourney.is_some() || guest.state != "in" {
        return Ok(false);
    }
    if let Some(id) = guest.table {
        return Ok(id == t.id);
    }
    if !(guest.can(g::PLAY) || guest.can(g::WATCH)) || !game_allowed(s, guest, &t.kind) {
        return Ok(false);
    }
    if t.place.is_empty() {
        return Ok(guest.via == "open");
    }
    if !t.place.starts_with('#') {
        return Ok(false);
    }
    let Some(ch) = db::channel_by_name(c, &t.place)? else { return Ok(false) };
    Ok(perms::channel(c, &ch, guest.id)? & perms::VIEW != 0)
}

// ------------------------------------------------------------------ coming in

struct Link {
    id: i64,
    kind: String,
    name: String,
    channel: Option<i64>,
    table: Option<i64>,
    mask: u32,
    approve: bool,
    by: i64,
    expires: i64,
}

/// The link of a key, when it still lets someone in: in time, not full, its way in still
/// open, and whoever made it still allowed to.
fn usable(app: &App, c: &Connection, key: &str, now: i64) -> Result<Option<Link>, ApiError> {
    let l: Option<Link> = c
        .query_row_cached(
            "SELECT id, kind, name, channel_id, table_id, mask, approve, created_by, expires FROM guest_links WHERE hash = ?1 AND expires > ?2 AND uses < max_uses",
            params![util::sha256_hex(key), now],
            |r| {
                Ok(Link {
                    id: r.get(0)?,
                    kind: r.get(1)?,
                    name: r.get(2)?,
                    channel: r.get(3)?,
                    table: r.get(4)?,
                    mask: r.get::<_, i64>(5)? as u32,
                    approve: r.get::<_, i64>(6)? != 0,
                    by: r.get(7)?,
                    expires: r.get(8)?,
                })
            },
        )
        .optional()?;
    let Some(l) = l else { return Ok(None) };
    let s = app.settings().guests;
    let on = s.enabled && if l.kind == "invite" { s.invites } else { s.links };
    if !on || !may_call(c, &s, l.by)? {
        return Ok(None);
    }
    if let Some(id) = l.table {
        let ok = app.games.map.lock().unwrap().get(&id).is_some_and(|t| t.guests);
        return Ok(ok.then_some(l));
    }
    match l.channel {
        Some(ch) => {
            let ok = db::channel_by_id(c, ch)?.is_some_and(|x| suits(&x)) && db::membership(c, ch, l.by)?.is_some();
            Ok(ok.then_some(l))
        }
        None => Ok(None),
    }
}

/// Channels a guest can be let into.
fn suits(ch: &db::ChannelRow) -> bool {
    ch.e2ee.is_none() && matches!(ch.kind.as_str(), "text" | "voice" | "forum" | "stage")
}

/// May `user` call guests in?
fn may_call(c: &Connection, s: &GuestSettings, user: i64) -> Result<bool, ApiError> {
    let Some(u) = db::user_by_id(c, user)?.filter(|u| u.kind == "user" && u.verified) else { return Ok(false) };
    if db::active_suspension(c, user, now_ms())?.is_some() {
        return Ok(false);
    }
    Ok(perms::base(c, user)? & perms::ADMIN != 0 || u.roles.iter().any(|r| s.roles.contains(r)))
}

/// Can this person call guests in now (`ready.guests`)?
pub(super) fn may_invite(app: &App, c: &Connection, user: i64) -> Result<bool, ApiError> {
    let s = app.settings().guests;
    Ok(s.enabled && (s.invites || s.links) && may_call(c, &s, user)?)
}

fn wrong_key(app: &App, ip: &str) -> ApiError {
    app.throttle.fail(&format!("guest:{ip}"));
    ApiError::new(code::NOT_FOUND, tx!("guest.err.link"))
}

fn address(conn: &Conn) -> String {
    util::addr_key(conn.ip.as_deref().unwrap_or("local"))
}

fn check_tries(app: &App, ip: &str) -> Result<(), ApiError> {
    if app.throttle.blocked(&format!("guest:{ip}"), 20, HOUR) {
        return Err(ApiError::new(code::RATE_LIMITED, tx!("guest.err.many")));
    }
    Ok(())
}

/// `auth.guest.info {key?}`: what is behind a link (or the button), before coming in.
fn info(app: &App, conn: &Conn, p: &Value) -> R {
    let s = app.settings();
    if !s.guests.enabled {
        return Err(no("guest.err.off"));
    }
    let ip = address(conn);
    check_tries(app, &ip)?;
    if !util::ip_allow("guest.info", &ip, 120, HOUR) {
        return Err(ApiError::new(code::RATE_LIMITED, tx!("guest.err.many")));
    }
    let rules = Some(s.rules.trim().to_string()).filter(|r| !r.is_empty());
    let Some(key) = os(p, "key").filter(|k| !k.is_empty()) else {
        if !s.guests.button() {
            return Err(no("guest.err.off"));
        }
        return Ok(json!({"via": "open", "rules": rules, "can": g::mask_json(s.guests.open_can), "puzzle": puzzle(app)}));
    };
    let c = app.db.lock().unwrap();
    let Some(l) = usable(app, &c, key, now_ms())? else {
        drop(c);
        return Err(wrong_key(app, &ip));
    };
    let by = db::user_by_id(&c, l.by)?.map(|u| if u.display_name.is_empty() { u.username } else { u.display_name }).unwrap_or_default();
    let place = match (l.channel, l.table) {
        (_, Some(id)) => app.games.map.lock().unwrap().get(&id).map(|t| json!({"kind": "table", "id": id, "name": t.name, "game": t.kind})),
        (Some(ch), _) => db::channel_by_id(&c, ch)?.map(|x| json!({"kind": x.kind, "name": x.name})),
        _ => None,
    };
    Ok(json!({"via": l.kind, "name": l.name, "by": by, "place": place, "approve": l.approve, "rules": rules, "can": g::mask_json(l.mask & s.guests.called), "expires": l.expires}))
}

/// `auth.table {key}` (5.3): the table behind a link, for someone not logged in: they may
/// have an account, or come in as a guest where the table is open to them.
fn table_info(app: &App, conn: &Conn, p: &Value) -> R {
    let ip = address(conn);
    check_tries(app, &ip)?;
    if !util::ip_allow("guest.info", &ip, 120, HOUR) {
        return Err(ApiError::new(code::RATE_LIMITED, tx!("guest.err.many")));
    }
    let key = s(p, "key")?;
    let c = app.db.lock().unwrap();
    let found = games_api::by_link(&mut app.games.map.lock().unwrap(), key).map(|t| (t.host, json!({"name": t.name, "game": t.kind, "status": t.summary()["status"], "filled": t.filled(), "seats": t.seats.len()})));
    let Some((host, mut out)) = found else {
        drop(c);
        app.throttle.fail(&format!("guest:{ip}"));
        return Err(ApiError::new(code::NOT_FOUND, tx!("game.err.link")));
    };
    out["by"] = json!(db::user_by_id(&c, host)?.map(|u| if u.display_name.is_empty() { u.username } else { u.display_name }).unwrap_or_default());
    out["guests"] = json!(usable(app, &c, key, now_ms())?.is_some());
    Ok(out)
}

/// `game.link {id, guests?}` → `{url, guests, may_guests}` (5.3): the table's one address,
/// for whoever sits at it. Members sit down (or watch) with it. When the table is open to
/// guests, or its host opens it now with `guests: true`, people without an account come in
/// with the same address, within what the panel allows.
pub(super) fn table_link(app: &App, me: &AuthUser, p: &Value) -> R {
    let (id, open) = (i(p, "id")?, p.get("guests").and_then(Value::as_bool) == Some(true));
    let set = app.settings();
    let gs = &set.guests;
    let now = now_ms();
    let no_table = || ApiError::new(code::NOT_FOUND, tx!("game.err.no_such_table"));
    let (key, live, may, opened) = {
        let c = app.db.lock().unwrap();
        if db::user_by_id(&c, me.id)?.is_none_or(|u| u.kind != "user") {
            return Err(no("game.err.link_who"));
        }
        let calls = gs.enabled && gs.links && may_call(&c, gs, me.id)?;
        let (key, host, was) = {
            let mut tables = app.games.map.lock().unwrap();
            let t = tables.get_mut(&id).filter(|t| !games_api::closed(t)).ok_or_else(no_table)?;
            if t.tourney.is_some() || t.host != me.id && t.seat_of(me.id).is_none() {
                return Err(no("game.err.link_who"));
            }
            (t.link.get_or_insert_with(util::new_token).clone(), t.host == me.id, t.guests)
        };
        if open && !was {
            if !calls {
                return Err(no("guest.err.may_not"));
            }
            open_table(app, &c, me.id, id, true)?;
        }
        let mut live = usable(app, &c, &key, now)?.is_some();
        if (was || open) && !live && host && calls {
            check_live(&c, me.id, now)?;
            let name = app.games.map.lock().unwrap().get(&id).map(|t| t.name.clone()).unwrap_or_default();
            let (hours, uses) = (gs.hours.clamp(1, MAX_HOURS), gs.uses.clamp(1, MAX_USES));
            c.execute(
                "INSERT INTO guest_links (hash, kind, name, table_id, mask, approve, created_by, created, expires, max_uses) VALUES (?1, 'link', '', ?2, ?3, 0, ?4, ?5, ?6, ?7)
                 ON CONFLICT (hash) DO UPDATE SET expires = excluded.expires, max_uses = uses + excluded.max_uses",
                params![util::sha256_hex(&key), id, gs.called as i64, me.id, now, now + hours * HOUR, uses],
            )?;
            crate::audit::log(&c, me.id, "guest.link", Some(&name), json!({"kind": "link", "hours": hours, "uses": uses}))?;
            live = usable(app, &c, &key, now)?.is_some();
        }
        // Can the host still open it to guests? Only before the game, and for some games.
        let may = !was && !open && host && calls && app.games.map.lock().unwrap().get(&id).is_some_and(|t| t.status == Status::Waiting && t.external.is_none() && !gs.games_off.contains(&t.kind));
        (key, live, may, open && !was)
    };
    if opened {
        games_api::refresh_table(app, id);
    }
    Ok(json!({"url": format!("{}/table#{key}", app.public_url().trim_end_matches('/')), "guests": live, "may_guests": may}))
}

/// Nobody keeps more than so many links that work.
fn check_live(c: &Connection, me: i64, now: i64) -> Result<(), ApiError> {
    let live: i64 = c.query_row_cached("SELECT COUNT(*) FROM guest_links WHERE created_by = ?1 AND expires > ?2 AND uses < max_uses", params![me, now], |r| r.get(0))?;
    if live >= MAX_LINKS {
        return Err(ApiError::new(code::TOO_LARGE, tx!("guest.err.links_max", max = MAX_LINKS)));
    }
    Ok(())
}

/// A puzzle for the button: find `n` so that SHA-256("salt:n") starts with `bits` zero bits.
/// No outside "I am not a robot" service sees the visitor; this only makes coming in by the
/// thousand expensive. The limits per address and in all are what holds.
fn puzzle(app: &App) -> Value {
    let now = now_ms();
    let salt = util::new_token();
    let mut all = app.guests.puzzles.lock().unwrap();
    if all.len() >= PUZZLES_MAX {
        all.retain(|_, until| *until > now);
        if all.len() >= PUZZLES_MAX {
            all.clear();
        }
    }
    all.insert(salt.clone(), now + PUZZLE_MS);
    json!({"salt": salt, "bits": PUZZLE_BITS})
}

/// Each puzzle counts once.
fn solved(app: &App, p: &Value) -> bool {
    let (Some(salt), Some(n)) = (p["puzzle"]["salt"].as_str(), p["puzzle"]["n"].as_i64()) else { return false };
    let fresh = app.guests.puzzles.lock().unwrap().remove(salt).is_some_and(|until| until > now_ms());
    fresh && puzzle_ok(salt, n, PUZZLE_BITS)
}

fn puzzle_ok(salt: &str, n: i64, bits: u32) -> bool {
    let h = util::sha256_hex(&format!("{salt}:{n}"));
    u32::from_str_radix(&h[..8], 16).is_ok_and(|x| x.leading_zeros() >= bits.min(32))
}

/// `auth.guest {key?, name, rules?: true, puzzle?: {salt, n}, device?}` → `{token, user}`,
/// or `{token, user, waiting: true}` until someone lets them in.
/// `auth.guest {token}`: back on a new connection while waiting, or once let in.
fn enter(app: &App, conn: &mut Conn, p: &Value) -> R {
    if conn.user.is_some() {
        return Err(ApiError::new(code::CONFLICT, tx!("error.already_logged_in")));
    }
    if let Some(token) = os(p, "token") {
        return wait_again(app, conn, token);
    }
    let all = app.settings();
    let s = &all.guests;
    if !s.enabled {
        return Err(no("guest.err.off"));
    }
    let ip = address(conn);
    check_tries(app, &ip)?;
    if !util::ip_allow("guest.try", &ip, 60, HOUR) {
        return Err(ApiError::new(code::RATE_LIMITED, tx!("guest.err.many")));
    }
    let name = g::clean_name(os(p, "name").unwrap_or("")).ok_or_else(|| bad(tx!("guest.err.name")))?;
    if !all.rules.trim().is_empty() && p.get("rules").and_then(Value::as_bool) != Some(true) {
        return Err(ApiError::new(code::VERIFICATION, tx!("error.accept_rules")));
    }
    let key = os(p, "key").filter(|k| !k.is_empty());
    if key.is_none() {
        if !s.button() {
            return Err(no("guest.err.off"));
        }
        if !solved(app, p) {
            return Err(ApiError::new(code::EXPIRED, tx!("guest.err.puzzle")));
        }
    }
    let now = now_ms();
    let (user, guest, waiting) = {
        let c = app.db.lock().unwrap();
        if g::banned(&c, &ip, now)? {
            return Err(ApiError::new(code::BANNED, tx!("guest.err.banned")));
        }
        let link = match key {
            Some(k) => match usable(app, &c, k, now)? {
                Some(l) => Some(l),
                None => {
                    drop(c);
                    return Err(wrong_key(app, &ip));
                }
            },
            None => None,
        };
        if g::name_taken(&c, &name, &all.name)? {
            return Err(ApiError::new(code::CONFLICT, tx!("guest.err.name_taken")));
        }
        // The limits come last, so that a mistyped name costs nothing.
        if link.is_none() {
            let here: i64 = c.query_row_cached("SELECT COUNT(*) FROM guests WHERE state = 'in' AND via = 'open'", [], |r| r.get(0))?;
            if here >= s.open_max {
                return Err(ApiError::new(code::RATE_LIMITED, tx!("guest.err.full")));
            }
            if !util::ip_allow("guest.open", &ip, s.per_address.max(1) as usize, HOUR) {
                return Err(ApiError::new(code::RATE_LIMITED, tx!("guest.err.address")));
            }
        }
        let tx_ = c.unchecked_transaction()?;
        if let Some(l) = &link {
            if tx_.execute("UPDATE guest_links SET uses = uses + 1 WHERE id = ?1 AND uses < max_uses AND expires > ?2", params![l.id, now])? == 0 {
                return Err(ApiError::new(code::NOT_FOUND, tx!("guest.err.link")));
            }
        }
        let id = new_user(&tx_, &name, now)?;
        let waiting = link.as_ref().is_some_and(|l| l.approve && l.channel.is_some());
        let (via, mask) = link.as_ref().map_or(("open", s.open_can), |l| (l.kind.as_str(), l.mask));
        let perms = mask & if link.is_some() { s.called } else { s.open_can };
        tx_.execute(
            "INSERT INTO guests (user_id, via, link_id, by_id, channel_id, table_id, mask, perms, since, state, created, expires, seen, ip)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, (SELECT COALESCE(MAX(id), 0) FROM messages), ?9, ?10, ?11, ?10, ?12)",
            params![
                id,
                via,
                link.as_ref().map(|l| l.id),
                link.as_ref().map(|l| l.by),
                link.as_ref().and_then(|l| l.channel),
                link.as_ref().and_then(|l| l.table),
                mask as i64,
                perms as i64,
                if waiting { "waiting" } else { "in" },
                now,
                link.as_ref().map(|l| l.expires),
                conn.ip
            ],
        )?;
        tx_.commit()?;
        let u = db::user_by_id(&c, id)?.expect("just made");
        let guest = g::get(&c, id)?.expect("just made");
        crate::audit::log(&c, guest.by.unwrap_or(0), "guest.in", Some(&u.username), json!({"via": via, "waiting": waiting}))?;
        (u, guest, waiting)
    };
    let device = os(p, "device").unwrap_or("").chars().take(64).collect::<String>();
    if waiting {
        let token = util::new_token();
        db::insert_session(&app.db.lock().unwrap(), user.id, &util::sha256_hex(&token), &device, now)?;
        app.guests.waiting.lock().unwrap().insert(user.id, conn.id);
        conn.waiting = Some(user.id);
        tell_waiting(app, &guest, &user);
        return Ok(json!({"token": token, "user": card(&user, &app.public_url()), "waiting": true}));
    }
    place(app, &guest)?;
    changed(app, &guest);
    login_session(app, conn, &user, &device, now)
}

/// The account behind a guest: no password, no address, a name nobody can register.
fn new_user(c: &Connection, name: &str, now: i64) -> Result<i64, ApiError> {
    use rand::Rng;
    for n in 0..40 {
        // Longer numbers when short ones keep being taken.
        let top = if n < 20 { 9_999 } else { 99_999_999 };
        let user = g::username(name, rand::rng().random_range(100..=top));
        if db::user_by_name(c, &user)?.is_some() {
            continue;
        }
        let id = db::insert_user(c, &user, &format!("{}@guest.invalid", util::new_token().to_lowercase()), "!", "member", None, now)?;
        c.execute("UPDATE users SET verified = 1, kind = 'guest', display_name = ?2 WHERE id = ?1", params![id, name])?;
        return Ok(id);
    }
    Err(ApiError::new(code::CONFLICT, tx!("guest.err.name_taken")))
}

fn wait_again(app: &App, conn: &mut Conn, token: &str) -> R {
    let c = app.db.lock().unwrap();
    let over = || ApiError::new(code::UNAUTHORIZED, tx!("guest.err.over"));
    let (sid, uid) = db::session_by_token(&c, &util::sha256_hex(token), now_ms())?.ok_or_else(over)?;
    let guest = g::get(&c, uid)?.ok_or_else(over)?;
    match guest.state.as_str() {
        "waiting" => {
            let u = db::user_by_id(&c, uid)?.ok_or_else(over)?;
            drop(c);
            app.guests.waiting.lock().unwrap().insert(uid, conn.id);
            conn.waiting = Some(uid);
            // Not a second ring at the door.
            changed(app, &guest);
            Ok(json!({"user": card(&u, &app.public_url()), "waiting": true}))
        }
        // Let in meanwhile: logged in, as `auth.resume` would.
        "in" => {
            let u = db::user_by_id(&c, uid)?.ok_or_else(over)?;
            drop(c);
            bind(app, conn, &u, sid)?;
            Ok(json!({"token": token, "user": card(&u, &app.public_url())}))
        }
        _ => Err(over()),
    }
}

/// Puts them where they were let in: the link's channel, or the button's channels.
fn place(app: &App, guest: &Guest) -> Result<(), ApiError> {
    let ids: Vec<i64> = match (guest.table, guest.channel) {
        (Some(_), _) => vec![],
        (None, Some(ch)) => vec![ch],
        _ => app.settings().guests.open_channels,
    };
    for id in ids {
        add_to(app, guest.id, id, "member")?;
    }
    give_reading(app, guest)
}

/// The channels a guest reads along are the panel's, now: added, or taken away again.
fn give_reading(app: &App, guest: &Guest) -> Result<(), ApiError> {
    let want = if guest.can(g::READ) && guest.table.is_none() { app.settings().guests.read_channels } else { Vec::new() };
    let have: Vec<(i64, String)> = {
        let c = app.db.lock().unwrap();
        let mut out = Vec::new();
        for ch in db::channels_of_user(&c, guest.id)? {
            if g::reads(&c, ch.id, guest.id)? {
                out.push((ch.id, ch.name));
            }
        }
        out
    };
    for (_, name) in have.iter().filter(|(id, _)| !want.contains(id)) {
        take_out(app, guest.id, name);
    }
    for id in want {
        add_to(app, guest.id, id, g::READER)?;
    }
    Ok(())
}

/// What is around the place a guest was let into (5.4, karar 0066): only what the panel
/// shows them, and never more than anyone with an account could see on their first day —
/// channels open to everyone, by name; events; how many are online, or who.
fn home(app: &App, me: &AuthUser) -> R {
    let pu = app.public_url();
    let online: Vec<i64> = app.hub.online_users();
    let c = app.db.lock().unwrap();
    let guest = g::get(&c, me.id)?.ok_or_else(|| ApiError::new(code::UNAUTHORIZED, tx!("guest.err.over")))?;
    let mut here = Vec::new();
    for id in online {
        if let Some(u) = db::user_by_id(&c, id)?.filter(|u| u.kind == "user" && u.verified) {
            here.push(u);
        }
    }
    let mut out = json!({"online": here.len(), "channels": [], "people": [], "events": []});
    // Names a stranger may know: open to everyone, or theirs already.
    let mut known = std::collections::HashSet::new();
    let mut locked = Vec::new();
    for (ch, _) in db::all_channels(&c)? {
        if db::membership(&c, ch.id, me.id)?.is_some() {
            known.insert(ch.name.to_lowercase());
        } else if ch.e2ee.is_none() && !perms::is_private(&c, &ch)? {
            known.insert(ch.name.to_lowercase());
            locked.push(json!({"name": ch.name, "kind": ch.kind, "topic": ch.topic}));
        }
    }
    if guest.can(g::SHOP) {
        locked.truncate(MAX_HOME);
        out["channels"] = json!(locked);
    }
    if guest.can(g::PEOPLE) {
        here.sort_by_key(|u| u.username.to_lowercase());
        out["people"] = here.iter().take(MAX_HOME).map(|u| json!(card(u, &pu))).collect();
    }
    if guest.can(g::EVENTS) {
        let now = now_ms();
        let mut st = c.prepare_cached("SELECT id, title, starts, ends, place FROM events WHERE cancelled = 0 AND COALESCE(ends, starts + 7200000) >= ?1 ORDER BY starts LIMIT 40")?;
        let rows = st.query_map([now], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, Option<i64>>(3)?, r.get::<_, Option<String>>(4)?)))?;
        let mut events = Vec::new();
        for row in rows {
            let (id, title, starts, ends, place) = row?;
            // An event in a channel they may not know of does not exist for them.
            if place.as_deref().is_some_and(|x| x.starts_with('#') && !known.contains(&x.to_lowercase())) {
                continue;
            }
            events.push(json!({"id": id, "title": title, "starts": starts, "ends": ends, "place": place}));
            if events.len() == 5 {
                break;
            }
        }
        out["events"] = json!(events);
    }
    Ok(out)
}

fn add_to(app: &App, user: i64, channel: i64, role: &str) -> Result<(), ApiError> {
    let name = {
        let c = app.db.lock().unwrap();
        let Some(ch) = db::channel_by_id(&c, channel)?.filter(suits) else { return Ok(()) };
        if db::membership(&c, ch.id, user)?.is_some() {
            return Ok(());
        }
        if role == g::READER && !matches!(ch.kind.as_str(), "text" | "forum") {
            return Ok(());
        }
        db::add_member(&c, ch.id, user, role, now_ms())?;
        if let Some(last) = db::last_message_id(&c, Conv::Channel(ch.id))? {
            db::set_read(&c, user, Conv::Channel(ch.id), last)?;
        }
        ch.name
    };
    notify_member_joined(app, &name, user);
    // Someone who is already inside finds it in their list.
    if app.hub.is_online(user) {
        let c = app.db.lock().unwrap();
        if let (Some(ch), Some(u)) = (db::channel_by_name(&c, &name)?, db::user_by_id(&c, user)?) {
            let st = for_guest(channel_state(&c, &ch, &AuthUser { id: u.id, username: u.username.clone() })?, &u.username);
            app.hub.send_user(user, &event("channel.joined", json!({"guest": true, "state": st, "presence": [], "users": []})), None);
        }
    }
    Ok(())
}

pub(super) fn auth_method(app: &App, conn: &mut Conn, m: &str, p: &Value) -> R {
    match m {
        "guest" => enter(app, conn, p),
        "guest.info" => info(app, conn, p),
        "table" => table_info(app, conn, p),
        _ => Err(bad(tx!("error.unknown_method", method = m))),
    }
}

/// The connection closed while its person waited.
pub(super) fn gone(app: &App, conn: &mut Conn) {
    let Some(user) = conn.waiting.take() else { return };
    {
        let mut w = app.guests.waiting.lock().unwrap();
        if w.get(&user) != Some(&conn.id) {
            return;
        }
        w.remove(&user);
    }
    let guest = g::get(&app.db.lock().unwrap(), user).ok().flatten();
    if let Some(guest) = guest {
        changed(app, &guest);
    }
}

/// For `bind`: a guest logs in only while they are in; what they see of older messages.
pub(super) fn on_bind(app: &App, user: &db::UserRow) -> Result<Option<i64>, ApiError> {
    if user.kind != "guest" {
        return Ok(None);
    }
    let c = app.db.lock().unwrap();
    let guest = g::get(&c, user.id)?.filter(|x| x.state == "in" && x.expires.is_none_or(|e| e > now_ms()));
    let guest = guest.ok_or_else(|| ApiError::new(code::UNAUTHORIZED, tx!("guest.err.over")))?;
    c.execute("UPDATE guests SET seen = ?2 WHERE user_id = ?1", params![user.id, now_ms()])?;
    Ok(Some(guest.hidden_to()))
}

/// A channel as a guest sees it: nobody else in it, no category, no writing rule.
fn for_guest(mut st: proto::ChannelState, name: &str) -> proto::ChannelState {
    st.members.retain(|m| m.user == name);
    st.channel.category = None;
    st.write = None;
    st
}

/// What `ready` holds for a guest: their places and themselves, nothing about the server's
/// people, roles or other channels.
pub(super) fn ready(app: &App, user: &db::UserRow, session: Option<i64>) -> R {
    let pu = app.public_url();
    let me = AuthUser { id: user.id, username: user.username.clone() };
    let names: std::collections::HashSet<String> = db::channels_of_user(&app.db.lock().unwrap(), user.id)?.into_iter().map(|c| c.name).collect();
    let voice = crate::voice::rooms_snapshot_for(app, user.id, &names);
    let c = app.db.lock().unwrap();
    let guest = g::get(&c, user.id)?.ok_or_else(|| ApiError::new(code::UNAUTHORIZED, tx!("guest.err.over")))?;
    let mut channels = Vec::new();
    for ch in db::channels_of_user(&c, user.id)? {
        if perms::channel(&c, &ch, user.id)? & perms::VIEW == 0 {
            continue;
        }
        let st = channel_state(&c, &ch, &me)?;
        channels.push(for_guest(st, &user.username));
    }
    let by = guest.by.and_then(|b| db::user_by_id(&c, b).ok().flatten()).map(|u| if u.display_name.is_empty() { u.username } else { u.display_name });
    Ok(json!({
        "user": card(user, &pu),
        "server": app.info(),
        "channels": channels,
        "dms": [],
        "presence": [],
        "users": [card(user, &pu)],
        "voice": voice,
        "emoji": emoji_proto(app, &c)?,
        "roles": [],
        "categories": [],
        "perms": perms::base(&c, user.id)?,
        "perm_list": perms::list_json(),
        // The rules were accepted on the way in.
        "safety": {"verification": "none", "verify_minutes": 0, "rules": "", "rules_accepted": guest.created, "joined": guest.created, "exempt": true, "require_2fa_admins": false, "email_verify": false, "default_channels": [], "open_reports": 0, "welcome": null},
        "blocks": [],
        "inbox_unread": 0,
        "inbox_muted": [],
        "events": [],
        "stations": [],
        "privacy": {"calls": "nobody"},
        "voice_active": crate::voice::active_for(app, user.id, session),
        "stats": {"users": 0, "online": 0, "channels": channels.len(), "public_channels": 0},
        "guest": {"via": guest.via, "by": by, "table": guest.table, "can": g::mask_json(guest.perms), "expires": guest.expires, "since": guest.hidden_to()},
    }))
}

// ------------------------------------------------------------------ those who call them in

/// May `me` let in, see and remove this guest: whoever called them, an administrator, or
/// someone who may remove people from a channel they are in (or asked to be in).
fn over(c: &Connection, me: i64, guest: &Guest) -> Result<bool, ApiError> {
    if guest.by == Some(me) || perms::base(c, me)? & perms::ADMIN != 0 {
        return Ok(true);
    }
    let mut places: Vec<i64> = db::channels_of_user(c, guest.id)?.into_iter().map(|x| x.id).collect();
    places.extend(guest.channel);
    for id in places {
        if ch_perms_id(c, id, me)? & perms::KICK != 0 && db::membership(c, id, me)?.is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Those online who may decide about this guest.
fn keepers(app: &App, c: &Connection, guest: &Guest) -> Vec<i64> {
    let mut near: std::collections::HashSet<i64> = guest.channel.into_iter().chain(db::channels_of_user(c, guest.id).unwrap_or_default().into_iter().map(|x| x.id)).flat_map(|ch| db::member_ids(c, ch).unwrap_or_default()).collect();
    near.extend(guest.by);
    let guests = app.hub.guests_online();
    app.hub
        .online_users()
        .into_iter()
        .filter(|u| *u > 0 && !guests.contains(u))
        .filter(|u| if near.contains(u) { over(c, *u, guest).unwrap_or(false) } else { perms::base(c, *u).is_ok_and(|p| p & perms::ADMIN != 0) })
        .collect()
}

fn tell_waiting(app: &App, guest: &Guest, user: &db::UserRow) {
    let c = app.db.lock().unwrap();
    let to = keepers(app, &c, guest);
    let v = guest_json(app, &c, guest, user);
    drop(c);
    if let Ok(v) = v {
        app.hub.send_users(&to, &event("guest.waiting", json!({"guest": v})), None);
    }
}

/// Lists on screen are old now: apps ask again.
fn changed(app: &App, guest: &Guest) {
    let c = app.db.lock().unwrap();
    let to = keepers(app, &c, guest);
    drop(c);
    app.hub.send_users(&to, &event("guest.changed", json!({})), None);
}

fn guest_json(app: &App, c: &Connection, guest: &Guest, u: &db::UserRow) -> R {
    let by = guest.by.and_then(|b| db::user_by_id(c, b).ok().flatten()).map(|u| u.username);
    let places: Vec<String> = match (&guest.table, guest.state.as_str(), guest.channel) {
        (Some(id), ..) => vec![app.games.map.lock().unwrap().get(id).map(|t| t.name.clone()).unwrap_or_default()],
        (_, "waiting", Some(ch)) => db::channel_by_id(c, ch)?.map(|x| x.name).into_iter().collect(),
        _ => db::channels_of_user(c, guest.id)?.into_iter().map(|x| x.name).collect(),
    };
    Ok(json!({
        "id": guest.id, "user": u.username, "name": u.display_name, "via": guest.via, "by": by, "places": places, "table": guest.table,
        "state": guest.state, "since": guest.created, "expires": guest.expires, "online": app.hub.is_online(guest.id),
    }))
}

/// Guests here and waiting that `me` may decide about (all of them for the panel).
pub(crate) fn list(app: &App, me: Option<i64>) -> R {
    let attached: std::collections::HashSet<i64> = app.guests.waiting.lock().unwrap().keys().copied().collect();
    let c = app.db.lock().unwrap();
    let mut out = [Vec::new(), Vec::new()];
    for (i, state) in ["waiting", "in"].into_iter().enumerate() {
        for guest in g::all(&c, state)? {
            if (i == 0 && !attached.contains(&guest.id)) || me.is_some_and(|m| !over(&c, m, &guest).unwrap_or(false)) {
                continue;
            }
            if let Some(u) = db::user_by_id(&c, guest.id)? {
                out[i].push(guest_json(app, &c, &guest, &u)?);
            }
        }
    }
    let [waiting, inside] = out;
    Ok(json!({"waiting": waiting, "inside": inside}))
}

/// Links that still work, or ended lately: `me`'s own (all of them for the panel).
pub(crate) fn links(app: &App, me: Option<i64>) -> R {
    let c = app.db.lock().unwrap();
    let now = now_ms();
    let mut st = c.prepare_cached(
        "SELECT l.id, l.kind, l.name, ch.name, l.table_id, l.mask, l.approve, u.username, l.created, l.expires, l.max_uses, l.uses,
                (SELECT COUNT(*) FROM guests x WHERE x.link_id = l.id AND x.state = 'in')
         FROM guest_links l JOIN users u ON u.id = l.created_by LEFT JOIN channels ch ON ch.id = l.channel_id
         WHERE ?1 IS NULL OR l.created_by = ?1 ORDER BY l.id DESC LIMIT 200",
    )?;
    let called = app.settings().guests.called;
    let rows: Vec<Value> = st
        .query_map([me], |r| {
            let (table, expires): (Option<i64>, i64) = (r.get(4)?, r.get(9)?);
            let live = expires > now && r.get::<_, i64>(11)? < r.get::<_, i64>(10)?;
            Ok(json!({
                "id": r.get::<_, i64>(0)?, "kind": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?, "channel": r.get::<_, Option<String>>(3)?, "table": table,
                "can": g::mask_json(r.get::<_, i64>(5)? as u32 & called), "approve": r.get::<_, i64>(6)? != 0, "by": r.get::<_, String>(7)?, "created": r.get::<_, i64>(8)?,
                "expires": expires, "max_uses": r.get::<_, i64>(10)?, "uses": r.get::<_, i64>(11)?, "inside": r.get::<_, i64>(12)?, "live": live,
            }))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(json!({ "links": rows }))
}

/// `guest.*` for members.
pub(super) fn handle(app: &Arc<App>, conn: &Conn, m: &str, p: &Value) -> R {
    let me = conn.me()?.clone();
    match m {
        "guest.home" if conn.guest => home(app, &me),
        "guest.options" => {
            let s = app.settings().guests;
            let c = app.db.lock().unwrap();
            let may = may_call(&c, &s, me.id)?;
            Ok(json!({
                "enabled": s.enabled, "may": s.enabled && may, "invites": s.enabled && s.invites, "links": s.enabled && s.links, "can": g::mask_json(s.called),
                "approve": s.approve, "hours": s.hours, "uses": s.uses, "games_off": s.games_off, "mail": !app.mailer().logs_only(),
            }))
        }
        "guest.link.create" => create(app, conn, &me, p),
        "guest.links" => links(app, Some(me.id)),
        "guest.link.revoke" => {
            let id = i(p, "id")?;
            let mine: bool = app.db.lock().unwrap().query_row_cached("SELECT EXISTS(SELECT 1 FROM guest_links WHERE id = ?1 AND created_by = ?2)", [id, me.id], |r| r.get(0))?;
            if !mine {
                return Err(ApiError::new(code::NOT_FOUND, tx!("guest.err.link")));
            }
            revoke(app, me.id, id)
        }
        "guest.list" => list(app, Some(me.id)),
        "guest.admit" | "guest.refuse" | "guest.remove" => {
            let id = i(p, "id")?;
            {
                let c = app.db.lock().unwrap();
                // Letting in and turning down are for those who wait; removing for those inside.
                let state = if m == "guest.remove" { "in" } else { "waiting" };
                let guest = g::get(&c, id)?.filter(|x| x.state == state).ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("guest.err.gone")))?;
                if !over(&c, me.id, &guest)? {
                    return Err(no("guest.err.not_yours"));
                }
            }
            match m {
                "guest.admit" => admit(app, me.id, id),
                "guest.refuse" => remove(app, me.id, id, false, "refused"),
                _ => remove(app, me.id, id, p.get("ban").and_then(Value::as_bool) == Some(true), "removed"),
            }
        }
        // A table's host opens it to guests (no points then) or closes it again.
        "guest.table" => {
            let (id, on) = (i(p, "id")?, p.get("on").and_then(Value::as_bool).unwrap_or(true));
            {
                let c = app.db.lock().unwrap();
                if on && !may_call(&c, &app.settings().guests, me.id)? {
                    return Err(no("guest.err.may_not"));
                }
                open_table(app, &c, me.id, id, on)?;
            }
            games_api::refresh_table(app, id);
            Ok(json!({}))
        }
        _ => Err(bad(tx!("error.unknown_method", method = m))),
    }
}

/// A waiting table, its host only: guests may sit here from now on, and it is played
/// without points — everyone at it sees that before it starts.
fn open_table(app: &App, c: &Connection, me: i64, id: i64, on: bool) -> Result<(), ApiError> {
    let mut tables = app.games.map.lock().unwrap();
    let t = tables.get_mut(&id).ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("game.err.no_such_table")))?;
    if t.host != me {
        return Err(no("guest.err.host_only"));
    }
    if t.guests == on {
        return Ok(());
    }
    if t.external.is_some() || t.tourney.is_some() || app.settings().guests.games_off.contains(&t.kind) || crate::games::kind(&t.kind).is_none() {
        return Err(no("guest.err.game"));
    }
    if t.status != Status::Waiting {
        return Err(ApiError::new(code::CONFLICT, tx!("game.err.already_started")));
    }
    let seated = t.seats.iter().filter_map(crate::games::Seat::user).any(|u| g::is_guest(c, u).unwrap_or(true));
    if !on && seated {
        return Err(ApiError::new(code::CONFLICT, tx!("guest.err.seated")));
    }
    t.guests = on;
    Ok(())
}

/// `guest.link.create {kind, channel | table, name?, email?, can?, approve?, hours?, uses?}`
/// → `{link, url, mailed?}`. The address is told once: only its hash is kept.
fn create(app: &Arc<App>, conn: &Conn, me: &AuthUser, p: &Value) -> R {
    let kind = s(p, "kind")?;
    let set = app.settings();
    let gs = &set.guests;
    let on = gs.enabled
        && match kind {
            "invite" => gs.invites,
            "link" => gs.links,
            _ => return Err(bad(tx!("error.bad_target"))),
        };
    if !on {
        return Err(no("guest.err.off"));
    }
    let name = match os(p, "name").map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) if kind == "invite" => g::clean_name(n).ok_or_else(|| bad(tx!("guest.err.name")))?,
        _ => String::new(),
    };
    let email = os(p, "email").map(str::trim).filter(|e| !e.is_empty() && kind == "invite").map(str::to_string);
    if email.as_deref().is_some_and(|e| !util::valid_email(e)) {
        return Err(bad(tx!("error.email_invalid")));
    }
    // The panel is the ceiling: a link may allow less, never more, and live no longer.
    let mask = p.get("can").map_or(gs.called, |v| g::mask_from(v, gs.called)) & gs.called;
    let hours = p.get("hours").and_then(Value::as_i64).unwrap_or(gs.hours).clamp(1, gs.hours.clamp(1, MAX_HOURS));
    let uses = if kind == "invite" { 1 } else { p.get("uses").and_then(Value::as_i64).unwrap_or(gs.uses).clamp(1, gs.uses.clamp(1, MAX_USES)) };
    let approve = gs.approve || p.get("approve").and_then(Value::as_bool) == Some(true);
    let table = p.get("table").and_then(Value::as_i64);
    let now = now_ms();
    let key = util::new_token();
    let (id, place) = {
        let c = app.db.lock().unwrap();
        if !may_call(&c, gs, me.id)? {
            return Err(no("guest.err.may_not"));
        }
        check_live(&c, me.id, now)?;
        let (channel, place) = match table {
            Some(t) => {
                open_table(app, &c, me.id, t, true)?;
                (None, app.games.map.lock().unwrap().get(&t).map(|t| t.name.clone()).unwrap_or_default())
            }
            None => {
                let ch = db::channel_by_name(&c, s(p, "channel")?)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_channel")))?;
                if db::membership(&c, ch.id, me.id)?.is_none() || ch_perms(&c, &ch, me.id)? & perms::VIEW == 0 {
                    return Err(ApiError::new(code::NOT_FOUND, tx!("error.no_such_channel")));
                }
                if ch.e2ee.is_some() {
                    return Err(no("guest.err.encrypted"));
                }
                if !suits(&ch) {
                    return Err(no("guest.err.channel_kind"));
                }
                (Some(ch.id), ch.name)
            }
        };
        c.execute(
            "INSERT INTO guest_links (hash, kind, name, channel_id, table_id, mask, approve, created_by, created, expires, max_uses) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![util::sha256_hex(&key), kind, name, channel, table, mask as i64, (approve && table.is_none()) as i64, me.id, now, now + hours * HOUR, uses],
        )?;
        let id = c.last_insert_rowid();
        crate::audit::log(&c, me.id, "guest.link", Some(&place), json!({"kind": kind, "hours": hours, "uses": uses}))?;
        (id, place)
    };
    if let Some(t) = table {
        games_api::refresh_table(app, t);
    }
    // After `#`: browsers keep it to themselves, so no proxy or access log sees the key.
    let url = format!("{}/guest#{key}", app.public_url().trim_end_matches('/'));
    let mut out = json!({"url": url, "id": id, "expires": now + hours * HOUR});
    if let Some(to) = email {
        out["mailed"] = json!(mail(app, conn, me, &to, &place, table.is_some(), &url));
    }
    Ok(out)
}

/// Sends an invitation in the background; false when it is not going to be sent.
fn mail(app: &Arc<App>, conn: &Conn, me: &AuthUser, to: &str, place: &str, table: bool, url: &str) -> bool {
    let mailer = app.mailer();
    if mailer.logs_only() || !util::ip_allow("guest.mail", &format!("u{}", me.id), MAILS_PER_DAY, 24 * HOUR) {
        return false;
    }
    let by = db::user_by_id(&app.db.lock().unwrap(), me.id).ok().flatten().map(|u| if u.display_name.is_empty() { u.username } else { u.display_name }).unwrap_or_default();
    // A display name is one line in a letter to a stranger, and holds no address.
    let by: String = by.chars().filter(|c| !c.is_control()).take(64).collect();
    let by = if g::has_link(&by) { me.username.clone() } else { by };
    let place = crate::i18n::render_text(place, conn.lang).to_string();
    let letter = crate::letters::Letter::guest(conn.lang, &app.name(), &by, &place, table, url).draw(conn.lang, &app.letter_sender());
    let to = to.to_string();
    tokio::spawn(async move {
        if let Err(e) = mailer.send(&to, &letter).await {
            tracing::warn!("misafir daveti gönderilemedi: {e}");
        }
    });
    true
}

// ------------------------------------------------------------------ letting in, ending

pub(crate) fn admit(app: &App, by: i64, id: i64) -> R {
    let guest = {
        let c = app.db.lock().unwrap();
        // The messages said while they waited are not for them either.
        let n = c.execute("UPDATE guests SET state = 'in', since = (SELECT COALESCE(MAX(id), 0) FROM messages) WHERE user_id = ?1 AND state = 'waiting'", [id])?;
        if n == 0 {
            return Err(ApiError::new(code::NOT_FOUND, tx!("guest.err.gone")));
        }
        let u = db::user_by_id(&c, id)?;
        crate::audit::log(&c, by, "guest.admit", u.as_ref().map(|u| u.username.as_str()), json!({}))?;
        g::get(&c, id)?.expect("just changed")
    };
    place(app, &guest)?;
    let conn = app.guests.waiting.lock().unwrap().remove(&id);
    if let Some(conn) = conn {
        app.hub.send_conn(conn, &event("guest.admitted", json!({})));
    }
    changed(app, &guest);
    Ok(json!({}))
}

/// `reason`: "removed", "refused".
pub(crate) fn remove(app: &App, by: i64, id: i64, ban: bool, reason: &str) -> R {
    {
        let c = app.db.lock().unwrap();
        let guest = g::get(&c, id)?.filter(|x| x.state != "ended").ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("guest.err.gone")))?;
        let u = db::user_by_id(&c, id)?;
        if let (true, Some(ip)) = (ban, &guest.ip) {
            g::ban(&c, ip, now_ms() + 24 * HOUR)?;
        }
        crate::audit::log(&c, by, if ban { "guest.ban" } else { "guest.remove" }, u.as_ref().map(|u| u.username.as_str()), json!({"via": guest.via}))?;
    }
    end(app, id, if ban { "banned" } else { reason })?;
    Ok(json!({}))
}

/// The link stops working and those who came by it leave.
pub(crate) fn revoke(app: &App, by: i64, id: i64) -> R {
    let ids: Vec<i64> = {
        let c = app.db.lock().unwrap();
        if c.execute("DELETE FROM guest_links WHERE id = ?1", [id])? == 0 {
            return Err(ApiError::new(code::NOT_FOUND, tx!("guest.err.link")));
        }
        crate::audit::log(&c, by, "guest.link.revoke", None, json!({"id": id}))?;
        let mut st = c.prepare_cached("SELECT user_id FROM guests WHERE link_id = ?1 AND state != 'ended'")?;
        let rows = st.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        rows
    };
    for u in &ids {
        end(app, *u, "revoked")?;
    }
    Ok(json!({ "ended": ids.len() }))
}

/// A guest's visit is over: out of voice, tables and channels, their login gone. The name
/// stays on what they wrote; without anything written the account goes too.
pub(crate) fn end(app: &App, user: i64, reason: &str) -> Result<(), ApiError> {
    let (guest, name, channels, sessions) = {
        let c = app.db.lock().unwrap();
        let Some(guest) = g::get(&c, user)?.filter(|x| x.state != "ended") else { return Ok(()) };
        // First of all: from here on nothing is allowed (gates 1 and 3).
        c.execute("UPDATE guests SET state = 'ended', ended = ?2, ip = NULL WHERE user_id = ?1", params![user, now_ms()])?;
        let name = db::user_by_id(&c, user)?.map(|u| u.username).unwrap_or_default();
        let channels = db::channels_of_user(&c, user)?;
        for ch in &channels {
            db::remove_member(&c, ch.id, user)?;
        }
        let sessions = db::session_ids(&c, user)?;
        db::delete_sessions(&c, user)?;
        (guest, name, channels, sessions)
    };
    if let Some(conn) = app.guests.waiting.lock().unwrap().remove(&user) {
        app.hub.send_conn(conn, &event("guest.refused", json!({"reason": reason})));
    }
    for ch in &channels {
        crate::voice::leave_room(app, &ch.name, user);
        let rest = db::member_ids(&app.db.lock().unwrap(), ch.id)?;
        app.hub.send_users(&rest, &event("member.left", json!({"channel": ch.name, "user": name, "reason": "part"})), None);
    }
    games_api::drop_person(app, user);
    crate::voice::leave_everything(app, user);
    app.hub.send_user(user, &event("guest.ended", json!({"reason": reason})), None);
    app.hub.close_sessions(&sessions);
    {
        let c = app.db.lock().unwrap();
        c.execute("DELETE FROM users WHERE id = ?1 AND kind = 'guest' AND NOT EXISTS (SELECT 1 FROM messages WHERE from_id = ?1)", [user])?;
    }
    changed(app, &guest);
    Ok(())
}

/// After a kick, a ban or leaving: a guest with nowhere left to be is gone.
pub(crate) fn check_place(app: &App, user: i64, reason: &str) {
    let over = {
        let c = app.db.lock().unwrap();
        match g::get(&c, user) {
            Ok(Some(x)) if x.state == "in" && x.table.is_none() && (x.via != "open" || app.settings().guests.open_games.is_empty()) => {
                // What they only read along is no place to stay in.
                c.query_row_cached("SELECT NOT EXISTS(SELECT 1 FROM members WHERE user_id = ?1 AND role <> 'reader')", [user], |r| r.get(0)).unwrap_or(false)
            }
            _ => false,
        }
    };
    if over {
        let _ = end(app, user, reason);
    }
}

/// Guests leave a channel that is encrypted from now on.
pub(crate) fn clear_channel(app: &App, channel: &str) {
    let ids: Vec<i64> = {
        let c = app.db.lock().unwrap();
        let Ok(Some(ch)) = db::channel_by_name(&c, channel) else { return };
        let _ = c.execute("DELETE FROM guest_links WHERE channel_id = ?1", [ch.id]);
        db::member_ids(&c, ch.id).unwrap_or_default().into_iter().filter(|u| g::is_guest(&c, *u).unwrap_or(false)).collect()
    };
    for u in ids {
        take_out(app, u, channel);
        check_place(app, u, "encrypted");
    }
}

fn take_out(app: &App, user: i64, channel: &str) {
    let (rest, name) = {
        let c = app.db.lock().unwrap();
        let Ok(Some(ch)) = db::channel_by_name(&c, channel) else { return };
        if !db::remove_member(&c, ch.id, user).unwrap_or(false) {
            return;
        }
        (db::member_ids(&c, ch.id).unwrap_or_default(), db::user_by_id(&c, user).ok().flatten().map(|u| u.username).unwrap_or_default())
    };
    crate::voice::leave_room(app, channel, user);
    app.hub.send_user(user, &event("channel.left", json!({"name": channel, "reason": "part"})), None);
    app.hub.send_users(&rest, &event("member.left", json!({"channel": channel, "user": name, "reason": "part"})), None);
}

/// The panel saved new rules: they hold for those inside at once.
pub(crate) fn rules_changed(app: &App) {
    let s = app.settings().guests;
    let everyone = |c: &Connection| -> Vec<Guest> { ["in", "waiting"].iter().flat_map(|x| g::all(c, x).unwrap_or_default()).collect() };
    let gone: Vec<i64> = {
        let c = app.db.lock().unwrap();
        everyone(&c)
            .into_iter()
            .filter(|x| {
                !s.enabled
                    || match x.via.as_str() {
                        "open" => !s.button(),
                        "invite" => !s.invites,
                        _ => !s.links,
                    }
            })
            .map(|x| x.id)
            .collect()
    };
    for u in gone {
        let _ = end(app, u, "closed");
    }
    let (lost, inside) = {
        let c = app.db.lock().unwrap();
        (g::recount(&c, s.called, s.open_can).unwrap_or_default(), everyone(&c))
    };
    // Someone in a voice room who may no longer speak or show there leaves it; they can come
    // back with what is left.
    for (u, bits) in &lost {
        if bits & (g::VOICE | g::SPEAK | g::VIDEO | g::SCREEN) != 0 {
            crate::voice::leave_everything(app, *u);
        }
    }
    for x in inside.iter().filter(|x| x.state == "in") {
        app.hub.guest_hidden_to(x.id, x.hidden_to());
        // What is left to them channel by channel: one they only read stays that.
        let each: serde_json::Map<String, Value> = {
            let c = app.db.lock().unwrap();
            db::channels_of_user(&c, x.id).unwrap_or_default().into_iter().filter_map(|ch| perms::channel(&c, &ch, x.id).ok().map(|p| (ch.name, json!(p)))).collect()
        };
        app.hub.send_user(x.id, &event("guest.perms", json!({"can": g::mask_json(x.perms), "perms": g::bits(x.perms), "channels": each, "since": x.hidden_to()})), None);
        if x.via == "open" {
            let have: Vec<(i64, String)> = db::channels_of_user(&app.db.lock().unwrap(), x.id).unwrap_or_default().into_iter().map(|c| (c.id, c.name)).collect();
            for (id, name) in &have {
                if !s.open_channels.contains(id) && !g::reads(&app.db.lock().unwrap(), *id, x.id).unwrap_or(false) {
                    take_out(app, x.id, name);
                }
            }
        }
        let _ = give_reading(app, x);
    }
    let c = app.db.lock().unwrap();
    for u in app.hub.online_users() {
        if u > 0 && may_call(&c, &s, u).unwrap_or(false) {
            app.hub.send_user(u, &event("guest.changed", json!({"may": s.enabled && (s.invites || s.links)})), None);
        }
    }
}

/// A guest and everything they wrote, gone for good.
pub(crate) fn erase(app: &App, by: i64, id: i64, name: &str) -> Result<(), ApiError> {
    end(app, id, "removed")?;
    let gone: Vec<(i64, Conv)> = {
        let c = app.db.lock().unwrap();
        let mut st = c.prepare("SELECT id, channel_id FROM messages WHERE from_id = ?1 AND channel_id IS NOT NULL")?;
        let rows = st.query_map([id], |r| Ok((r.get(0)?, Conv::Channel(r.get(1)?))))?.collect::<rusqlite::Result<_>>()?;
        rows
    };
    // `end` removes the account of someone who wrote nothing.
    if db::user_by_id(&app.db.lock().unwrap(), id)?.is_some() {
        account::delete_account(app, id, true)?;
    }
    let c = app.db.lock().unwrap();
    for (m, conv) in gone {
        broadcast_conv(app, &c, conv, None, |t| event("message.deleted", json!({"id": m, "target": t, "by": ""})))?;
    }
    crate::audit::log(&c, by, "guest.erase", Some(name), json!({}))?;
    Ok(())
}

/// Everyone out, and nobody new: for when it gets out of hand.
pub(crate) fn close_all(app: &App) -> Result<usize, ApiError> {
    let ids: Vec<i64> = {
        let c = app.db.lock().unwrap();
        let mut v = g::all(&c, "in")?;
        v.extend(g::all(&c, "waiting")?);
        c.execute("DELETE FROM guest_links", [])?;
        v.into_iter().map(|x| x.id).collect()
    };
    for u in &ids {
        end(app, *u, "closed")?;
    }
    Ok(ids.len())
}

/// Every minute: whoever's time is up, and what need not be kept any longer.
pub(super) fn run_due(app: &App) {
    let now = now_ms();
    let attached: std::collections::HashSet<i64> = app.guests.waiting.lock().unwrap().keys().copied().collect();
    let live: std::collections::HashSet<i64> = app.games.map.lock().unwrap().keys().copied().collect();
    let mut over: Vec<(i64, &str)> = Vec::new();
    {
        let c = app.db.lock().unwrap();
        for x in g::all(&c, "in").unwrap_or_default() {
            let online = app.hub.is_online(x.id);
            if online {
                let _ = c.execute("UPDATE guests SET seen = ?2 WHERE user_id = ?1", params![x.id, now]);
            }
            let seen: i64 = c.query_row_cached("SELECT seen FROM guests WHERE user_id = ?1", [x.id], |r| r.get(0)).unwrap_or(0);
            if x.expires.is_some_and(|e| e <= now) || (x.via == "open" && !online && seen < now - OPEN_IDLE_MS) {
                over.push((x.id, "expired"));
            } else if x.table.is_some_and(|t| !live.contains(&t)) {
                over.push((x.id, "table"));
            }
        }
        for x in g::all(&c, "waiting").unwrap_or_default() {
            // Also those who closed the page and did not come back.
            let left = !attached.contains(&x.id) && x.created < now - 5 * 60_000;
            if left || x.created < now - WAIT_MS || x.expires.is_some_and(|e| e <= now) {
                over.push((x.id, "expired"));
            }
        }
        let _ = c.execute("UPDATE guests SET ip = NULL WHERE ip IS NOT NULL AND created < ?1", [now - IP_KEEP_MS]);
        let _ = c.execute("UPDATE sessions SET ip = NULL WHERE ip IS NOT NULL AND created < ?1 AND user_id IN (SELECT user_id FROM guests)", [now - IP_KEEP_MS]);
        let _ = c.execute("DELETE FROM guest_bans WHERE until <= ?1", [now]);
        let _ = c.execute("DELETE FROM guest_links WHERE expires < ?1", [now - LINK_KEEP_MS]);
    }
    for (u, reason) in over {
        let _ = end(app, u, reason);
    }
    // Their channel was deleted or taken away in some other way.
    let here: Vec<i64> = g::all(&app.db.lock().unwrap(), "in").unwrap_or_default().into_iter().map(|x| x.id).collect();
    for u in here {
        check_place(app, u, "place");
    }
}

// ------------------------------------------------------------------ becoming a member

/// An account opened from a guest's own connection takes over what they wrote; the visit
/// ends. Only there, never by naming a guest: nobody can put their words in another's mouth.
pub(super) fn become_member(app: &App, guest: i64, account: i64) {
    let names: Option<(String, String)> = {
        let c = app.db.lock().unwrap();
        c.query_row_cached(
            "SELECT u.username, n.username FROM guests g JOIN users u ON u.id = g.user_id JOIN users n ON n.id = ?2 WHERE g.user_id = ?1 AND g.state = 'in'",
            [guest, account],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .ok()
        .flatten()
    };
    let Some((old, new)) = names else { return };
    let readers: Vec<i64> = {
        let c = app.db.lock().unwrap();
        let mut to = db::peers(&c, guest).unwrap_or_default();
        to.retain(|u| *u != account);
        to
    };
    let moved = (|| -> rusqlite::Result<()> {
        let c = app.db.lock().unwrap();
        let t = c.unchecked_transaction()?;
        t.execute("UPDATE messages SET from_id = ?2 WHERE from_id = ?1", [guest, account])?;
        t.execute("UPDATE attachments SET uploader = ?2 WHERE uploader = ?1", [guest, account])?;
        t.execute("UPDATE OR IGNORE reactions SET user_id = ?2 WHERE user_id = ?1", [guest, account])?;
        t.commit()
    })();
    if let Err(e) = moved {
        tracing::warn!("misafirin mesajları hesaba geçirilemedi: {e}");
        return;
    }
    // Nothing is theirs any more: the guest and their login go.
    let _ = end(app, guest, "member");
    app.hub.send_users(&readers, &event("user.renamed", json!({"old": old, "name": new})), None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn puzzles() {
        let n = (0..).find(|n| puzzle_ok("tuz", *n, 12)).unwrap();
        assert!(puzzle_ok("tuz", n, 12));
        assert!(!puzzle_ok("baska", n, 32));
        assert!(puzzle_ok("tuz", 0, 0));
    }
}
