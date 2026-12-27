//! Oyunlar over the protocol (karar 0043): tables in a channel, a private chat, a voice
//! room or the lobby; invitations as message cards; seats, spectators, moves, rematches,
//! results and a leaderboard. The referee for built-in games is `crate::games`; for
//! external games it is the developer's bot (see docs/OYUN-API.md).

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

use super::*;
use crate::games::{self, External, Seat, Status, Table};
use super::tourney_api;

const TICKET_MS: i64 = 6 * 3_600_000;

/// Seconds per turn a table may choose (karar 0044).
const MOVE_TIMES: &[u32] = &[0, 15, 20, 30, 45, 60, 90, 120];

/// A game kind, built in or registered by a bot: (key, name, min, max, bots allowed,
/// about, external (bot id, ui url)).
struct KindInfo {
    key: String,
    name: String,
    min: usize,
    max: usize,
    bots: bool,
    external: Option<(i64, String)>,
}

fn kind_info(c: &Connection, key: &str) -> Result<Option<KindInfo>, ApiError> {
    if let Some(k) = games::kind(key) {
        return Ok(Some(KindInfo { key: k.key.into(), name: k.name(), min: k.min, max: k.max, bots: k.bots, external: None }));
    }
    Ok(c.query_row("SELECT key, name, min, max, bot_id, ui FROM game_external WHERE key = ?1 AND approved = 1", [key], |r| {
        Ok(KindInfo {
            key: r.get(0)?,
            name: r.get(1)?,
            min: r.get::<_, i64>(2)? as usize,
            max: r.get::<_, i64>(3)? as usize,
            bots: false,
            external: Some((r.get(4)?, r.get(5)?)),
        })
    })
    .optional()?)
}

fn kinds_json(app: &App, c: &Connection) -> Result<Value, ApiError> {
    let gs = app.settings().games;
    let mut v: Vec<Value> = games::KINDS
        .iter()
        .filter(|k| !gs.disabled.iter().any(|d| d == k.key))
        .map(|k| {
            let (times, default) = if let Some(clock) = gs.clock_of(k.key) {
                (json!(crate::settings::CHESS_CLOCKS.iter().map(|c| c.0).chain(["none"]).collect::<Vec<_>>()), json!(clock))
            } else if let Some(t) = gs.move_time_of(k.key) {
                (json!(MOVE_TIMES), json!(t))
            } else {
                (Value::Null, Value::Null)
            };
            json!({"key": k.key, "name": k.name(), "min": k.min, "max": k.max, "bots": k.bots && gs.bots, "about": k.about(), "external": false, "times": times, "default_time": default, "options": option_spec(k.key, &gs.cards)})
        })
        .collect();
    let mut st = c.prepare("SELECT e.key, e.name, e.min, e.max, e.about, e.ui, u.username FROM game_external e JOIN users u ON u.id = e.bot_id WHERE e.approved = 1 ORDER BY e.name")?;
    for row in st.query_map([], |r| {
        Ok(json!({"key": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)?, "min": r.get::<_, i64>(2)?, "max": r.get::<_, i64>(3)?,
                  "about": r.get::<_, String>(4)?, "ui": r.get::<_, String>(5)?, "by": r.get::<_, String>(6)?, "bots": false, "external": true}))
    })? {
        let row = row?;
        if gs.external != "off" && !gs.disabled.iter().any(|d| Some(d.as_str()) == row["key"].as_str()) {
            v.push(row);
        }
    }
    let cats: Vec<String> = c.prepare("SELECT DISTINCT category FROM quiz_questions WHERE active = 1 ORDER BY category")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    // [label, from rating, key]
    let ranks: Vec<Value> = RANKS.iter().map(|(k, from)| json!([tx!(&format!("game.rank.{k}")), from, k])).collect();
    Ok(json!({ "kinds": v, "quiz_categories": if cats.is_empty() { games::quiz::categories() } else { cats }, "reactions": games::REACTIONS, "ranks": ranks }))
}

/// The choices a card table is opened with (karar 0048), for the "open a table" window:
/// `[{key, label, choices: [{v, label, sub}], default}]`; null for other games.
fn option_spec(kind: &str, d: &crate::settings::CardDefaults) -> Value {
    let ch = |v: Value, label: String, sub: String| json!({"v": v, "label": label, "sub": sub});
    match kind {
        "pisti" => json!([
            {"key": "players", "label": tx!("game.opt.players"), "default": d.pisti_players, "choices": [ch(json!(2), tx!("game.opt.players_2"), tx!("game.opt.one_on_one")), ch(json!(4), tx!("game.opt.players_4"), tx!("game.opt.partners"))]},
            {"key": "target", "label": tx!("game.opt.target"), "default": d.pisti_target, "choices": [ch(json!(101), "101".into(), tx!("game.opt.short_game")), ch(json!(151), "151".into(), tx!("game.opt.long_game"))]},
        ]),
        "batak" => json!([
            {"key": "mode", "label": tx!("game.opt.game"), "default": d.batak_mode, "choices": [ch(json!("ihaleli"), tx!("game.opt.batak_bidding"), tx!("game.opt.batak_bidding_sub")), ch(json!("koz"), tx!("game.opt.batak_spades"), tx!("game.opt.batak_spades_sub"))]},
            {"key": "pairs", "label": tx!("game.opt.team"), "default": d.batak_pairs, "choices": [ch(json!(false), tx!("game.opt.solo"), tx!("game.opt.each_own")), ch(json!(true), tx!("game.opt.pairs"), tx!("game.opt.with_partner"))]},
            {"key": "hands", "label": tx!("game.opt.hands"), "default": d.batak_hands, "choices": [ch(json!(4), tx!("game.opt.hands_4"), tx!("game.opt.short")), ch(json!(8), tx!("game.opt.hands_8"), tx!("game.opt.medium")), ch(json!(12), tx!("game.opt.hands_12"), tx!("game.opt.long"))]},
        ]),
        // 101 okey (karar 0048 §E): how many hands; the lowest total wins.
        "okey101" => {
            // The table rules (karar 0050 §D): off is pagat.com's rules.
            let rule = |key: &str, label: String, on: String, off: String| json!({"key": key, "label": label, "default": false, "choices": [ch(json!(false), tx!("game.opt.off"), off), ch(json!(true), tx!("game.opt.on"), on)]});
            json!([
                {"key": "hands", "label": tx!("game.opt.hands"), "default": 3, "choices": games::okey101::HANDS.iter().map(|h| ch(json!(h), tx!("game.opt.hands_n", n = h), if *h == 1 { tx!("game.opt.single_hand") } else { tx!("game.opt.lowest_wins") })).collect::<Vec<_>>()},
                rule("team", tx!("game.opt.okey101_team"), tx!("game.opt.okey101_team_on"), tx!("game.opt.each_own")),
                rule("swap", tx!("game.opt.okey101_swap"), tx!("game.opt.okey101_swap_on"), tx!("game.opt.okey101_swap_off")),
                rule("katlama", tx!("game.opt.okey101_katlama"), tx!("game.opt.okey101_katlama_on"), tx!("game.opt.okey101_katlama_off")),
                rule("indicator", tx!("game.opt.okey101_indicator"), tx!("game.opt.okey101_indicator_on"), tx!("game.opt.okey101_indicator_off")),
            ])
        }
        "okey" => json!([
            {"key": "hands", "label": tx!("game.opt.hands"), "default": 1, "choices": games::okey::HANDS.iter().map(|h| ch(json!(h), tx!("game.opt.hands_n", n = h), if *h == 1 { tx!("game.opt.single_hand") } else { tx!("game.opt.highest_wins") })).collect::<Vec<_>>()},
        ]),
        _ => Value::Null,
    }
}

/// Up to 60 active questions (of a category) for a quiz table, from the server's own list.
fn quiz_pool(c: &Connection, category: Option<&str>) -> Result<Value, ApiError> {
    let mut st = c.prepare("SELECT category, question, answers, correct FROM quiz_questions WHERE active = 1 AND (?1 IS NULL OR category = ?1) ORDER BY random() LIMIT 60")?;
    let v: Vec<Value> = st
        .query_map(params![category], |r| {
            let answers: String = r.get(2)?;
            Ok(json!({"c": r.get::<_, String>(0)?, "q": r.get::<_, String>(1)?, "a": serde_json::from_str::<Value>(&answers).unwrap_or(json!([])), "d": r.get::<_, i64>(3)?}))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(json!(v))
}

/// The table's time rule from its options and the server's settings.
pub(crate) fn clock_spec(gs: &crate::settings::GameSettings, kind: &str, options: &Value) -> games::ClockSpec {
    if let Some(default) = gs.clock_of(kind) {
        let key = options["time"].as_str().unwrap_or(default).to_string();
        let chess = crate::settings::CHESS_CLOCKS.iter().find(|c| c.0 == key).map(|c| (c.1 * 1000, c.2 * 1000));
        return games::ClockSpec { chess, per_move: 0 };
    }
    let Some(default) = gs.move_time_of(kind) else { return games::ClockSpec::default() };
    let secs = options["move_time"].as_u64().map(|x| x as u32).filter(|x| MOVE_TIMES.contains(x)).unwrap_or(default);
    games::ClockSpec { chess: None, per_move: secs as i64 * 1000 }
}

/// May `user` see (and join) a table at `place`?
pub(crate) fn can_see(c: &Connection, user: i64, place: &str, host: i64) -> Result<bool, ApiError> {
    if place.is_empty() {
        return Ok(true);
    }
    if let Some(name) = place.strip_prefix('@') {
        // A private table: the host and the one invited.
        let other = db::user_by_name(c, name)?.map(|u| u.id);
        return Ok(user == host || Some(user) == other);
    }
    let Some(ch) = db::channel_by_name(c, place)? else { return Ok(false) };
    Ok(db::membership(c, ch.id, user)?.is_some() && perms::channel(c, &ch, user)? & perms::VIEW != 0)
}

/// [`can_see`], and for a guest the tables that are open to them.
pub(crate) fn sees(app: &App, c: &Connection, user: i64, t: &Table) -> Result<bool, ApiError> {
    match crate::guests::get(c, user)? {
        Some(guest) => guests::can_see_table(&app.settings().guests, c, &guest, t),
        // Whoever came by the table's link sees it wherever it is.
        None => Ok(t.invited.contains(&user) || can_see(c, user, &t.place, t.host)?),
    }
}

/// The table a link's key opens, unless it was closed.
pub(super) fn by_link<'a>(tables: &'a mut std::collections::HashMap<i64, Table>, key: &str) -> Option<&'a mut Table> {
    tables.values_mut().find(|t| t.link.as_deref() == Some(key) && !closed(t))
}

pub(super) fn closed(t: &Table) -> bool {
    t.status == Status::Done && t.outcome.as_ref().is_none_or(|o| o.reason == tx!("game.reason.table_closed"))
}

/// The table for one person. A guest, or someone who came by its link, is not told the name
/// of a channel they are not in.
pub(super) fn view(app: &App, c: &Connection, t: &Table, user: i64) -> Value {
    let mut v = t.view_for(user);
    trim(app, c, t, user, &mut v);
    v
}

fn trim(app: &App, c: &Connection, t: &Table, user: i64, table: &mut Value) {
    if !t.guests && !t.invited.contains(&user) {
        return;
    }
    let guest = t.invited.contains(&user) || app.hub.guests_online().contains(&user) || crate::guests::is_guest(c, user).unwrap_or(true);
    let place = table["place"].as_str().unwrap_or("").to_string();
    if guest && !place.is_empty() && !can_see(c, user, &place, 0).unwrap_or(false) {
        table["place"] = json!("");
        table["voice"] = json!(format!("game:{}", table["id"]));
    }
}

/// Who hears about a table's seats and status (cards, lobby).
fn place_audience(app: &App, c: &Connection, t: &Table) -> Vec<i64> {
    let guests = app.hub.guests_online();
    let mut to = place_people(app, c, t);
    to.retain(|u| !guests.contains(u));
    // Guests called to this very table are in no channel.
    to.extend(guests.into_iter().filter(|u| sees(app, c, *u, t).unwrap_or(false)));
    for u in &t.invited {
        if !to.contains(u) {
            to.push(*u);
        }
    }
    to
}

fn place_people(app: &App, c: &Connection, t: &Table) -> Vec<i64> {
    if t.place.is_empty() {
        return app.hub.online_users();
    }
    if let Some(name) = t.place.strip_prefix('@') {
        let mut v = vec![t.host];
        if let Ok(Some(u)) = db::user_by_name(c, name) {
            v.push(u.id);
        }
        return v;
    }
    db::channel_by_name(c, &t.place).ok().flatten().and_then(|ch| db::member_ids(c, ch.id).ok()).unwrap_or_default()
}

/// Sends the table to everyone concerned: the full view to players and spectators, the
/// summary to the place. Also writes the result once a game ends.
pub(crate) fn broadcast(app: &App, c: &Connection, t: &mut Table, summary: bool) {
    // Ratings on the plates (people only).
    t.seat_ratings = t.seats.iter().map(|s| s.user().filter(|_| !t.guests).map(|u| rating_of(c, u, &t.kind).0)).collect();
    t.rev += 1;
    alerts(app, c, t);
    for u in t.audience() {
        app.hub.send_user(u, &event("game.table", json!({ "table": view(app, c, t, u) })), None);
    }
    // Web pages of external games, each seeing what its person sees, as long as that
    // person may still see the table.
    for (page, u) in &t.pages {
        if t.seat_of(*u).is_none() && !sees(app, c, *u, t).unwrap_or(false) {
            continue;
        }
        app.hub.send_user(*page, &event("game.table", json!({ "table": t.view_for(*u) })), None);
    }
    if summary {
        let frame = event("game.summary", json!({ "table": t.summary() }));
        let mut to = place_audience(app, c, t);
        to.retain(|u| !t.audience().contains(u));
        if t.guests || !t.invited.is_empty() {
            let guests = app.hub.guests_online();
            let theirs: Vec<i64> = to.iter().copied().filter(|u| guests.contains(u) || t.invited.contains(u)).collect();
            for u in theirs {
                let mut s = t.summary();
                trim(app, c, t, u, &mut s);
                app.hub.send_user(u, &event("game.summary", json!({ "table": s })), None);
                to.retain(|x| *x != u);
            }
        }
        app.hub.send_users(&to, &frame, None);
    }
    if let Some((bot, _)) = t.external.as_ref().map(|e| (e.bot, ())) {
        app.hub.send_user(bot, &event("game.table", json!({ "table": t.summary() })), None);
    }
}

/// Offline notes about one table go out at most this often per person (moves in a slow
/// game should not fill the private chat).
const ALERT_DM_MS: i64 = 10 * 60_000;

/// game.alert (karar 0046): compares the table with what the last broadcast saw and tells
/// the people concerned — the host when someone sits down or the table is full, everyone
/// seated when the game starts, the one whose turn it now is. The app shows it unless that
/// table is on screen. Someone with no open connection gets a short private note from the
/// system account and a phone wake-up instead (for turns only in games without a clock).
fn alerts(app: &App, c: &Connection, t: &mut Table) {
    let now = games::AlertSnap::of(t);
    let Some(old) = t.alert.replace(now.clone()) else { return };
    if old == now {
        return;
    }
    let mut out: Vec<(i64, &'static str, Option<String>)> = Vec::new();
    let newcomer = now.people.iter().enumerate().find_map(|(i, u)| {
        let u = (*u)?;
        (old.people.get(i).copied().flatten() != Some(u) && !old.people.contains(&Some(u)) && u != t.host).then(|| t.seats[i].name().map(str::to_string)).flatten()
    });
    match (old.status, now.status) {
        (Status::Waiting, Status::Waiting) => {
            if let Some(by) = &newcomer {
                out.push((t.host, "joined", Some(by.clone())));
            }
            if now.full && !old.full && t.seats.len() > 2 {
                out.push((t.host, "ready", None));
            }
        }
        (a, Status::Playing) if a != Status::Playing => {
            for u in now.people.iter().flatten() {
                out.push((*u, "started", newcomer.clone()));
            }
        }
        (Status::Playing, Status::Playing) => {
            if let Some(u) = now.turn.filter(|u| Some(*u) != old.turn) {
                out.push((u, "turn", None));
            }
        }
        _ => {}
    }
    if out.is_empty() {
        return;
    }
    let untimed = t.spec.chess.is_none() && t.spec.per_move == 0;
    let ms = now_ms();
    let summary = t.summary();
    for (u, kind, by) in out {
        if app.hub.is_online(u) {
            let mut table = summary.clone();
            trim(app, c, t, u, &mut table);
            app.hub.send_user(u, &event("game.alert", json!({"id": t.id, "kind": kind, "by": by, "table": table})), None);
            continue;
        }
        if (kind == "turn" && !untimed) || (t.guests && crate::guests::is_guest(c, u).unwrap_or(true)) {
            continue;
        }
        if t.alert_dm.get(&u).is_some_and(|last| ms - last < ALERT_DM_MS) {
            continue;
        }
        t.alert_dm.insert(u, ms);
        let (filled, all) = (t.filled(), t.seats.len());
        let text = match kind {
            "joined" => tx!("game.alert.joined", user = by.unwrap_or_default(), table = t.name, filled = filled, all = all),
            "ready" => tx!("game.alert.ready", table = t.name),
            "started" => tx!("game.alert.started", table = t.name),
            _ => tx!("game.alert.turn", table = t.name),
        };
        app.games.notices.lock().unwrap().push(games::Notice { user: u, table: t.id, kind: kind.into(), game: t.kind.clone(), name: t.name.clone(), text });
    }
}

/// Writes the queued offline notes (called with no locks held).
fn send_notices(app: &App) {
    let list: Vec<games::Notice> = std::mem::take(&mut *app.games.notices.lock().unwrap());
    if list.is_empty() {
        return;
    }
    let Ok(sys) = later::system_account(&app.db.lock().unwrap()) else { return };
    for n in list {
        if let Ok(mid) = post_dm_notice(app, sys, n.user, &n.text) {
            let c = app.db.lock().unwrap();
            let extra = json!({"game": {"id": n.table, "kind": n.game, "name": n.name, "alert": n.kind}});
            let _ = c.execute("UPDATE messages SET extra = json_patch(COALESCE(extra, '{}'), ?2) WHERE id = ?1", params![mid, extra.to_string()]);
            if let Ok(Some(row)) = db::message_by_id(&c, mid) {
                push::on_message(app, &c, &row, &[n.user]);
            }
        }
    }
}

/// Ranks by rating (karar 0044): key and the lowest rating.
const RANKS: &[(&str, i64)] = &[("rookie", 0), ("bronze", 1000), ("silver", 1150), ("gold", 1300), ("platinum", 1450), ("diamond", 1600), ("master", 1800)];

/// A rating's rank (karar 0044), as a deferred text.
pub fn rank(rating: i64) -> String {
    let key = RANKS.iter().rev().find(|(_, from)| rating >= *from).map_or("rookie", |(k, _)| k);
    tx!(&format!("game.rank.{key}"))
}

/// New ratings for the seats of a finished game (Elo; pairwise for more than two):
/// score 1 / ½ / 0 against each other seat, from the scores when the game counts them,
/// otherwise from who won. K is 32 for the first 30 rated games, then 16.
pub fn elo(ratings: &[i64], rated_games: &[i64], o: &games::Outcome) -> Vec<i64> {
    let n = ratings.len();
    if n < 2 {
        return ratings.to_vec();
    }
    let score = |i: usize, j: usize| -> f64 {
        if o.draw {
            return 0.5;
        }
        if o.scores.len() == n && o.winners.is_empty() {
            return match o.scores[i].cmp(&o.scores[j]) {
                std::cmp::Ordering::Greater => 1.0,
                std::cmp::Ordering::Equal => 0.5,
                std::cmp::Ordering::Less => 0.0,
            };
        }
        match (o.winners.contains(&i), o.winners.contains(&j)) {
            (true, false) => 1.0,
            (false, true) => 0.0,
            _ => 0.5,
        }
    };
    (0..n)
        .map(|i| {
            let k = if rated_games[i] < 30 { 32.0 } else { 16.0 };
            let mut d = 0.0;
            for j in (0..n).filter(|j| *j != i) {
                let expected = 1.0 / (1.0 + 10f64.powf((ratings[j] - ratings[i]) as f64 / 400.0));
                d += score(i, j) - expected;
            }
            ratings[i] + (k * d / (n - 1) as f64).round() as i64
        })
        .collect()
}

pub(crate) fn rating_of(c: &Connection, user: i64, kind: &str) -> (i64, i64) {
    c.query_row("SELECT rating, rated FROM game_stats WHERE user_id = ?1 AND kind = ?2", params![user, kind], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap_or((1200, 0))
}

/// Writes a finished game: the result with its recording, each player's line, the
/// leaderboard, and new ratings when everyone at the table was a person (once).
fn record(c: &Connection, t: &mut Table) -> Result<(), ApiError> {
    let Some(o) = t.outcome.clone() else { return Ok(()) };
    if o.reason == tx!("game.reason.table_closed") || !t.ratings.is_empty() || t.tourney.as_ref().is_some_and(|l| l.forfeit) {
        return Ok(());
    }
    let people: Vec<i64> = t.seats.iter().filter_map(Seat::user).collect();
    // A table open to guests counts for nothing: no rating, no statistics, no league.
    let rated = people.len() >= 2 && people.len() == t.seats.len() && !t.guests && t.late.is_empty();
    let now = now_ms();
    let names: Vec<Option<&str>> = t.seats.iter().map(Seat::name).collect();
    c.execute(
        "INSERT INTO game_results (kind, players, winners, reason, ts, name, place, started, options, frames, rated, guests) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        params![
            t.kind,
            json!(names).to_string(),
            json!(o.winners).to_string(),
            o.reason,
            now,
            t.name,
            t.place,
            t.started,
            {
                // The card games' rules too (pişti target, batak variant) for the replay.
                let mut o = json!({"time": games::time_label(&t.spec)});
                for k in ["players", "target", "mode", "pairs", "hands", "swap", "katlama", "team", "indicator"] {
                    if !t.options[k].is_null() {
                        o[k] = t.options[k].clone();
                    }
                }
                o.to_string()
            },
            json!(t.frames).to_string(),
            rated as i64,
            t.guests as i64
        ],
    )?;
    let result = c.last_insert_rowid();
    if let Some(l) = t.tourney.as_mut() {
        l.result_id = Some(result);
    }
    let before: Vec<(i64, i64)> = t.seats.iter().map(|s| s.user().map(|u| rating_of(c, u, &t.kind)).unwrap_or((1200, 0))).collect();
    // 101 okey counts penalty points: the lowest total is the best.
    let for_elo = if t.kind == "okey101" && !o.draw { games::Outcome { winners: vec![], draw: false, scores: o.scores.iter().map(|x| -x).collect(), reason: String::new() } } else { o.clone() };
    let after = if rated { elo(&before.iter().map(|b| b.0).collect::<Vec<_>>(), &before.iter().map(|b| b.1).collect::<Vec<_>>(), &for_elo) } else { before.iter().map(|b| b.0).collect() };
    t.ratings = (0..t.seats.len()).map(|i| (rated && t.seats[i].user().is_some()).then_some((before[i].0, after[i]))).collect();
    for (i, s) in t.seats.iter().enumerate() {
        let won = o.winners.contains(&i) && !o.draw;
        let score = o.scores.get(i).copied().unwrap_or(0);
        let (b, a) = match t.ratings[i] {
            Some((b, a)) => (Some(b), Some(a)),
            None => (None, None),
        };
        c.execute(
            "INSERT INTO game_players (result_id, user_id, name, seat, won, drawn, score, before, after) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![result, s.user().filter(|u| !t.late.contains(u)), s.name().unwrap_or(""), i as i64, won as i64, o.draw as i64, score, b, a],
        )?;
        let Some(u) = s.user().filter(|u| !t.guests && !t.late.contains(u)) else { continue };
        let points = o.scores.get(i).copied().unwrap_or(if won { 1 } else { 0 });
        let rating = after[i];
        c.execute(
            "INSERT INTO game_stats (user_id, kind, played, won, drawn, points, rating, best, streak, rated) VALUES (?1, ?2, 1, ?3, ?4, ?5, ?6, ?6, ?7, ?8)
             ON CONFLICT (user_id, kind) DO UPDATE SET played = played + 1, won = won + excluded.won, drawn = drawn + excluded.drawn,
               points = points + excluded.points, rating = excluded.rating, best = MAX(best, excluded.rating),
               streak = CASE WHEN excluded.won = 1 THEN streak + 1 ELSE 0 END, rated = rated + excluded.rated",
            params![u, t.kind, won as i64, o.draw as i64, if won { points.max(1) } else { 0 }, rating, won as i64, rated as i64],
        )?;
    }
    Ok(())
}

/// Posts the invitation card into a channel or private chat.
/// Called with no locks held.
fn invite(app: &App, me: &AuthUser, place: &str, table: i64, kind: &str, name: &str) -> Option<i64> {
    if place.is_empty() {
        return None;
    }
    let r = send_message(app, me, &json!({"target": place, "text": tx!("game.invite_text", game = name)}), None).ok()?;
    let id = r["message"]["id"].as_i64()?;
    let c = app.db.lock().unwrap();
    let extra = json!({"game": {"id": table, "kind": kind, "name": name}});
    c.execute("UPDATE messages SET extra = ?2 WHERE id = ?1", params![id, extra.to_string()]).ok()?;
    if let Ok(Some(row)) = db::message_by_id(&c, id) {
        // The same for everyone but the private chat's name: built once in a channel.
        let extra = if row.deleted { None } else { row.extra.clone() };
        let _ = broadcast_conv(app, &c, row.conv, None, |t| event("message.edited", json!({"id": id, "target": t, "text": row.text, "edited": null, "extra": extra})));
    }
    Some(id)
}

fn table_err(e: String) -> ApiError {
    ApiError::new(code::BAD_REQUEST, e)
}

pub(super) fn handle(app: &App, conn: &Conn, m: &str, p: &Value) -> R {
    let me = conn.me()?.clone();
    match m {
        "game.kinds" => kinds_json(app, &app.db.lock().unwrap()),
        "game.history" => history(app, &me, p),
        "game.replay" => replay(app, p),
        "game.profile" => profile(app, p),
        "game.create" => {
            let key = s(p, "kind")?.to_string();
            let place = os(p, "place").unwrap_or("").trim().to_string();
            let gs = app.settings().games;
            if gs.disabled.contains(&key) {
                return Err(ApiError::new(code::FORBIDDEN, tx!("game.err.disabled")));
            }
            let mut options = p.get("options").cloned().unwrap_or(json!({}));
            if !options.is_object() {
                options = json!({});
            }
            let (info, name, pool, open, room) = {
                let c = app.db.lock().unwrap();
                // A guest's own table is for guests; a member opens theirs to them if they may
                // call guests in.
                let open = crate::guests::is_guest(&c, me.id)? || p.get("guests").and_then(Value::as_bool) == Some(true) && guests::may_invite(app, &c, me.id)? && games::kind(&key).is_some();
                if perms::base(&c, me.id)? & perms::GAMES == 0 {
                    return Err(ApiError::new(code::FORBIDDEN, tx!("game.err.no_permission")));
                }
                let info = kind_info(&c, &key)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("game.err.no_such_game")))?;
                if let Some(other) = place.strip_prefix('@') {
                    let o = db::user_by_name(&c, other)?.filter(|u| u.kind != "guest").ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_user_named", user = other)))?;
                    check_block(&c, me.id, o.id)?;
                } else if !place.is_empty() && !can_see(&c, me.id, &place, me.id)? {
                    return Err(ApiError::new(code::FORBIDDEN, tx!("game.err.not_in_channel")));
                }
                let name = info.name.clone();
                let pool = if key == "quiz" { Some(quiz_pool(&c, options["category"].as_str())?) } else { None };
                // Looked up here: the database lock always comes before the tables'.
                let room = if place.starts_with('#') { db::channel_by_name(&c, &place)?.filter(|ch| ch.kind == "voice" || ch.kind == "stage").map(|ch| ch.name) } else { None };
                (info, name, pool, open, room)
            };
            let mut tables = app.games.map.lock().unwrap();
            let mine = tables.values().filter(|t| t.host == me.id && t.status != Status::Done).count();
            if mine >= gs.max_tables as usize {
                return Err(ApiError::new(code::TOO_LARGE, tx!("game.err.max_tables", max = gs.max_tables)));
            }
            let id = app.games.next_id();
            // Keep only the options people choose (time, category, the card games' rules);
            // the time label is added.
            let card = games::card_options(&info.key, &options, &gs.cards);
            let options_in = options.clone();
            let mut options = json!({
                "time": options["time"].as_str(),
                "move_time": options["move_time"].as_u64(),
                "category": options["category"].as_str(),
                "hands": options["hands"].as_u64().filter(|h| match info.key.as_str() {
                    "okey101" => games::okey101::HANDS.contains(h),
                    "okey" => games::okey::HANDS.contains(h),
                    _ => false,
                }),
            });
            // 101 okey's table rules (karar 0050 §D): all off unless chosen.
            if info.key == "okey101" {
                for k in games::okey101::RULES {
                    if options_in[*k].as_bool() == Some(true) {
                        options[*k] = json!(true);
                    }
                }
            }
            if let (Some(o), Some(c)) = (options.as_object_mut(), card.as_object()) {
                o.extend(c.clone());
            }
            // Pişti is two players or four (partners), as chosen.
            let (min, max) = match card["players"].as_u64() {
                Some(n) => (n as usize, n as usize),
                None => (info.min, info.max),
            };
            let mut t = Table::new(id, &info.key, &name, min, max, &place, (me.id, me.username.clone()), options.clone(), now_ms());
            t.spec = clock_spec(&gs, &info.key, &options);
            t.voice = room;
            t.max_timeouts = gs.max_timeouts.max(1);
            t.guests = open;
            if let Some(pool) = pool {
                t.secret = json!({ "pool": pool });
            }
            if let Some((bot, ui)) = &info.external {
                t.external = Some(External { bot: *bot, ui: ui.clone(), views: vec![], spectator: Value::Null, turn: None });
            }
            // One-person games (quiz alone) start at once.
            let solo = info.max == 1;
            tables.insert(id, t);
            drop(tables);
            let msg = invite(app, &me, &place, id, &info.key, &name);
            let c = app.db.lock().unwrap();
            let mut tables = app.games.map.lock().unwrap();
            let t = tables.get_mut(&id).expect("just made");
            t.message = msg;
            if solo {
                t.start(false, now_ms()).map_err(table_err)?;
            }
            broadcast(app, &c, t, true);
            // A private table: the one invited hears it as an alert too (karar 0046).
            if let Some(other) = t.place.strip_prefix('@').and_then(|n| db::user_by_name(&c, n).ok().flatten()) {
                app.hub.send_user(other.id, &event("game.alert", json!({"id": id, "kind": "invited", "by": me.username, "table": t.summary()})), None);
            }
            Ok(json!({ "table": t.view_for(me.id) }))
        }
        "game.list" => {
            let c = app.db.lock().unwrap();
            let tables = app.games.map.lock().unwrap();
            let mut v: Vec<Value> = Vec::new();
            for t in tables.values() {
                if t.status != Status::Done && sees(app, &c, me.id, t)? {
                    let mut s = t.summary();
                    trim(app, &c, t, me.id, &mut s);
                    v.push(s);
                }
            }
            v.sort_by_key(|t| std::cmp::Reverse(t["id"].as_i64()));
            Ok(json!({ "tables": v }))
        }
        "game.link" => guests::table_link(app, &me, p),
        // Opened with a table's link: from now on they see it, wherever it is.
        "game.open" => {
            if !crate::util::ip_allow("game.open", &format!("u{}", me.id), 120, 3_600_000) {
                return Err(ApiError::new(code::RATE_LIMITED, tx!("game.err.slow")));
            }
            let key = s(p, "key")?;
            let c = app.db.lock().unwrap();
            let person = db::user_by_id(&c, me.id)?.is_some_and(|u| u.kind == "user");
            let mut tables = app.games.map.lock().unwrap();
            let t = by_link(&mut tables, key).filter(|_| person).ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("game.err.link")))?;
            if t.host != me.id {
                check_block(&c, me.id, t.host)?;
            }
            if t.sent_away.contains(&me.id) {
                return Err(ApiError::new(code::FORBIDDEN, tx!("game.err.sent_away")));
            }
            if t.host != me.id && !t.invited.contains(&me.id) {
                t.invited.push(me.id);
            }
            Ok(json!({ "table": view(app, &c, t, me.id) }))
        }
        "game.stats" => stats(app, &me, p),
        "game.register" => register(app, &me, p),
        "game.state" => bot_state(app, &me, p),
        "game.reject" => bot_reject(app, &me, p),
        _ => {
            let id = i(p, "id")?;
            let c = app.db.lock().unwrap();
            let mut tables = app.games.map.lock().unwrap();
            let t = tables.get_mut(&id).ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("game.err.no_such_table")))?;
            if !sees(app, &c, me.id, t)? && t.seat_of(me.id).is_none() {
                return Err(ApiError::new(code::FORBIDDEN, tx!("game.err.cannot_see")));
            }
            let now = now_ms();
            let mut summary = false;
            // Someone who should leave the table's voice room (karar 0044) once the locks
            // are released.
            let mut voice_out: Option<i64> = None;
            match m {
                "game.get" => {}
                "game.join" if t.tourney.is_some() => {
                    // A tournament table: the players are seated already; joining says
                    // "ready". When everyone is, the game starts (computer seats are ready).
                    let seat = t.seat_of(me.id).ok_or_else(|| ApiError::new(code::FORBIDDEN, tx!("game.err.tourney_no_seat")))?;
                    if t.status == Status::Waiting {
                        let l = t.tourney.as_mut().expect("tourney");
                        l.ready[seat] = true;
                        if l.ready.iter().all(|r| *r) {
                            let bots = t.seats.len() > 2;
                            t.start(bots, now).map_err(table_err)?;
                        }
                    }
                    summary = true;
                }
                "game.join" => {
                    if perms::base(&c, me.id)? & perms::GAMES == 0 {
                        return Err(ApiError::new(code::FORBIDDEN, tx!("game.err.no_permission")));
                    }
                    // Called to this table while its game is on: a computer's place, if any.
                    let called = t.invited.contains(&me.id) || t.guests && crate::guests::get(&c, me.id)?.is_some_and(|g| g.table == Some(t.id));
                    let took = called && t.take_bot_seat(me.id, &me.username, now);
                    if t.status != Status::Waiting && !took {
                        return Err(ApiError::new(code::CONFLICT, tx!("game.err.started_watch")));
                    }
                    if t.seat_of(me.id).is_none() {
                        let want = p.get("seat").and_then(Value::as_u64).map(|x| x as usize);
                        let free = match want {
                            Some(w) if w < t.seats.len() && t.seats[w] == Seat::Empty => Some(w),
                            Some(_) => return Err(ApiError::new(code::CONFLICT, tx!("game.err.seat_taken"))),
                            None => t.seats.iter().position(|s| *s == Seat::Empty),
                        };
                        let free = free.ok_or_else(|| ApiError::new(code::CONFLICT, tx!("game.err.full")))?;
                        t.seats[free] = Seat::Person(me.id, me.username.clone());
                        t.spectators.retain(|x| *x != me.id);
                    }
                    summary = true;
                    // Two-seat games start as soon as both are seated.
                    if t.status == Status::Waiting && t.filled() == t.seats.len() && t.seats.len() == 2 {
                        t.start(false, now).map_err(table_err)?;
                        start_external(app, t);
                    }
                }
                "game.start" => {
                    if t.host != me.id {
                        return Err(ApiError::new(code::FORBIDDEN, tx!("game.err.only_opener_starts")));
                    }
                    if t.status != Status::Waiting {
                        return Err(ApiError::new(code::CONFLICT, tx!("game.err.already_started")));
                    }
                    let bots = p.get("bots").and_then(Value::as_bool).unwrap_or(true) && app.settings().games.bots && kind_info(&c, &t.kind)?.is_some_and(|k| k.bots);
                    t.start(bots, now).map_err(table_err)?;
                    start_external(app, t);
                    summary = true;
                }
                "game.leave" if t.tourney.is_some() && t.status == Status::Waiting => {
                    t.spectators.retain(|x| *x != me.id);
                    if let (Some(seat), Some(l)) = (t.seat_of(me.id), t.tourney.as_mut()) {
                        l.ready[seat] = false;
                        summary = true;
                    }
                }
                "game.leave" => {
                    t.spectators.retain(|x| *x != me.id);
                    voice_out = Some(me.id);
                    if t.seat_of(me.id).is_some() {
                        let was = t.status;
                        t.resign(me.id, now).map_err(table_err)?;
                        if t.external.is_some() && was == Status::Playing {
                            if let (Some(e), Some(seat)) = (&t.external, t.seat_of(me.id)) {
                                app.hub.send_user(e.bot, &event("game.move", json!({"id": t.id, "seat": seat, "move": {"resign": true}, "user": me.username})), None);
                            }
                        }
                        summary = true;
                    }
                }
                "game.watch" => {
                    let on = p.get("on").and_then(Value::as_bool).unwrap_or(true);
                    t.spectators.retain(|x| *x != me.id);
                    if on && t.seat_of(me.id).is_none() {
                        t.spectators.push(me.id);
                    }
                    if !on && t.seat_of(me.id).is_none() {
                        voice_out = Some(me.id);
                    }
                }
                "game.move" => {
                    let mv = p.get("move").cloned().unwrap_or(Value::Null);
                    if let Some(e) = &t.external {
                        // External referee: forward; the bot answers with game.state.
                        let seat = t.seat_of(me.id).ok_or_else(|| ApiError::new(code::FORBIDDEN, tx!("game.err.not_playing")))?;
                        if t.status != Status::Playing {
                            return Err(ApiError::new(code::CONFLICT, tx!("game.err.not_running")));
                        }
                        app.hub.send_user(e.bot, &event("game.move", json!({"id": t.id, "seat": seat, "move": mv, "user": me.username})), None);
                        return Ok(json!({ "forwarded": true }));
                    }
                    let mut mv = mv;
                    if mv.is_object() {
                        mv["_now"] = json!(now);
                    }
                    t.play(me.id, &mv, now).map_err(table_err)?;
                    summary = t.status == Status::Done;
                }
                "game.rematch" if t.tourney.is_some() => {
                    return Err(ApiError::new(code::CONFLICT, tx!("game.err.tourney_no_rematch")));
                }
                "game.rematch" => {
                    if t.status != Status::Done || t.outcome.as_ref().is_some_and(|o| o.reason == tx!("game.reason.table_closed")) {
                        return Err(ApiError::new(code::CONFLICT, tx!("game.err.rematch_after_finish")));
                    }
                    let seat = t.seat_of(me.id).ok_or_else(|| ApiError::new(code::FORBIDDEN, tx!("game.err.did_not_play")))?;
                    if !t.rematch.contains(&seat) {
                        t.rematch.push(seat);
                    }
                    let people: Vec<usize> = (0..t.seats.len()).filter(|i| matches!(t.seats[*i], Seat::Person(..))).collect();
                    if people.iter().all(|i| t.rematch.contains(i)) {
                        // Swap colours/seats for two-player games, keep order otherwise.
                        if t.seats.len() == 2 {
                            t.seats.swap(0, 1);
                        }
                        let bots = t.seats.iter().any(|s| matches!(s, Seat::Bot(_)));
                        t.start(bots, now).map_err(table_err)?;
                        start_external(app, t);
                        summary = true;
                    }
                }
                "game.chat" => {
                    let line = t.say(me.id, &me.username, s(p, "text")?, now).map_err(table_err)?;
                    let frame = event("game.chat", json!({"id": t.id, "line": line}));
                    app.hub.send_users(&t.chat_audience(&line), &frame, None);
                    return Ok(json!({ "line": line }));
                }
                "game.spectator_chat" => {
                    // A player shows or hides the spectators' chat (karar 0048 §E).
                    let on = p.get("on").and_then(Value::as_bool).unwrap_or(true);
                    t.see_spectators.retain(|x| *x != me.id);
                    if on && t.seat_of(me.id).is_some() {
                        t.see_spectators.push(me.id);
                    }
                    return Ok(json!({ "table": view(app, &c, t, me.id) }));
                }
                "game.react" => {
                    let key = s(p, "key")?;
                    let seat = t.react(me.id, key, now).map_err(table_err)?;
                    let frame = event("game.react", json!({"id": t.id, "seat": seat, "user": me.username, "key": key}));
                    app.hub.send_users(&t.audience(), &frame, None);
                    return Ok(json!({}));
                }
                "game.close" => {
                    // The host closes a table that has not started; a games moderator any.
                    let moderator = perms::base(&c, me.id)? & perms::MANAGE_GAMES != 0;
                    if !(moderator || (t.host == me.id && t.status == Status::Waiting && t.tourney.is_none())) {
                        return Err(ApiError::new(code::FORBIDDEN, tx!("game.err.cannot_close")));
                    }
                    if t.status != Status::Done {
                        t.status = Status::Done;
                        t.outcome = Some(games::Outcome { winners: vec![], draw: false, scores: vec![], reason: tx!("game.reason.table_closed") });
                        t.last = now;
                        if moderator && t.host != me.id {
                            let _ = crate::audit::log(&c, me.id, "game.close", Some(&t.id.to_string()), json!({"kind": t.kind}));
                        }
                    }
                    summary = true;
                }
                "game.kick" => {
                    if perms::base(&c, me.id)? & perms::MANAGE_GAMES == 0 && !(t.host == me.id && t.status == Status::Waiting && t.tourney.is_none()) {
                        return Err(ApiError::new(code::FORBIDDEN, tx!("game.err.cannot_remove")));
                    }
                    let who = s(p, "user")?.to_lowercase();
                    let uid = t.seats.iter().find(|x| x.name().is_some_and(|n| n.to_lowercase() == who)).and_then(Seat::user);
                    let uid = uid.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("game.err.no_such_player")))?;
                    if uid == me.id {
                        return Err(bad(tx!("game.err.remove_self")));
                    }
                    t.resign(uid, now).map_err(table_err)?;
                    t.invited.retain(|x| *x != uid);
                    t.sent_away.push(uid);
                    if let Some(seat) = t.seat_of(uid) {
                        if t.status == Status::Waiting {
                            t.seats[seat] = Seat::Empty;
                        }
                    }
                    app.hub.send_user(uid, &event("game.kicked", json!({"id": t.id, "by": me.username})), None);
                    voice_out = Some(uid);
                    let _ = crate::audit::log(&c, me.id, "game.kick", Some(&who), json!({"table": t.id}));
                    summary = true;
                }
                "game.ticket" => {
                    // For an external game's web page: a key that only opens this table.
                    // The ticket list is handled after the database lock is released; the
                    // ticket is bound to the session that asked for it.
                    let tid = t.id;
                    drop(tables);
                    drop(c);
                    let ticket = issue_ticket(app, me.id, tid, now, conn.session);
                    let server = app.public_url().trim_end_matches('/').to_string();
                    let ws = format!("{}/ws/game", server.replacen("https://", "wss://", 1).replacen("http://", "ws://", 1));
                    return Ok(json!({ "ticket": ticket, "server": server, "ws": ws, "id": tid }));
                }
                _ => return Err(ApiError::new(code::BAD_REQUEST, tx!("error.unknown_method", method = m))),
            }
            if t.status == Status::Done && summary {
                record(&c, t)?;
            }
            broadcast(app, &c, t, summary);
            let out = json!({ "table": view(app, &c, t, me.id) });
            let tid = t.id;
            let gone = voice_out.filter(|u| t.seat_of(*u).is_none() || m == "game.kick");
            drop(tables);
            drop(c);
            if let Some(u) = gone {
                crate::voice::leave_game_room(app, tid, u);
            }
            Ok(out)
        }
    }
}

/// Monday 00:00 UTC of this week, in ms.
fn week_start(now: i64) -> i64 {
    let day = 86_400_000;
    let days = now.div_euclid(day);
    // 1970-01-01 was a Thursday: Monday is 3 days earlier in the cycle.
    let since_monday = (days + 3).rem_euclid(7);
    (days - since_monday) * day
}

/// {kind?} → {top: by rating (one game) or league points (all), week: this week's league,
/// mine: my line per game}. League: 3 for a win, 1 for a draw.
fn stats(app: &App, me: &AuthUser, p: &Value) -> R {
    let c = app.db.lock().unwrap();
    let kind = os(p, "kind");
    let line = |r: &rusqlite::Row| -> rusqlite::Result<Value> {
        let rating: i64 = r.get(5)?;
        Ok(json!({"user": r.get::<_, String>(0)?, "played": r.get::<_, i64>(1)?, "won": r.get::<_, i64>(2)?, "drawn": r.get::<_, i64>(3)?,
                  "points": r.get::<_, i64>(4)?, "rating": rating, "rank": rank(rating), "best": r.get::<_, i64>(6)?, "streak": r.get::<_, i64>(7)?}))
    };
    let top: Vec<Value> = if let Some(k) = kind {
        c.prepare("SELECT u.username, s.played, s.won, s.drawn, s.points, s.rating, s.best, s.streak FROM game_stats s JOIN users u ON u.id = s.user_id
                   WHERE s.kind = ?1 AND s.played > 0 ORDER BY s.rating DESC, s.won DESC LIMIT 50")?
            .query_map([k], line)?
            .collect::<rusqlite::Result<_>>()?
    } else {
        c.prepare("SELECT u.username, SUM(s.played), SUM(s.won), SUM(s.drawn), SUM(s.won) * 3 + SUM(s.drawn), MAX(s.rating), MAX(s.best), MAX(s.streak) FROM game_stats s JOIN users u ON u.id = s.user_id
                   GROUP BY s.user_id HAVING SUM(s.played) > 0 ORDER BY SUM(s.won) * 3 + SUM(s.drawn) DESC LIMIT 50")?
            .query_map([], line)?
            .collect::<rusqlite::Result<_>>()?
    };
    let week: Vec<Value> = c
        .prepare(
            "SELECT u.username, SUM(p.won) * 3 + SUM(p.drawn) AS pts, SUM(p.won), COUNT(*) FROM game_players p
             JOIN game_results r ON r.id = p.result_id JOIN users u ON u.id = p.user_id
             WHERE r.ts >= ?1 AND r.guests = 0 AND (?2 IS NULL OR r.kind = ?2) GROUP BY p.user_id ORDER BY pts DESC, SUM(p.won) DESC LIMIT 50",
        )?
        .query_map(params![week_start(now_ms()), kind], |r| Ok(json!({"user": r.get::<_, String>(0)?, "points": r.get::<_, i64>(1)?, "won": r.get::<_, i64>(2)?, "played": r.get::<_, i64>(3)?})))?
        .collect::<rusqlite::Result<_>>()?;
    let mine: Vec<Value> = c
        .prepare("SELECT kind, played, won, drawn, points, rating, best, streak FROM game_stats WHERE user_id = ?1 ORDER BY played DESC")?
        .query_map([me.id], |r| {
            let rating: i64 = r.get(5)?;
            Ok(json!({"kind": r.get::<_, String>(0)?, "played": r.get::<_, i64>(1)?, "won": r.get::<_, i64>(2)?, "drawn": r.get::<_, i64>(3)?,
                      "points": r.get::<_, i64>(4)?, "rating": rating, "rank": rank(rating), "best": r.get::<_, i64>(6)?, "streak": r.get::<_, i64>(7)?}))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(json!({ "top": top, "week": week, "week_start": week_start(now_ms()), "mine": mine }))
}

fn result_players(c: &Connection, id: i64) -> Result<Vec<Value>, ApiError> {
    Ok(c.prepare("SELECT name, seat, won, drawn, score, before, after, user_id IS NULL FROM game_players WHERE result_id = ?1 ORDER BY seat")?
        .query_map([id], |r| {
            let after: Option<i64> = r.get(6)?;
            Ok(json!({"name": r.get::<_, String>(0)?, "seat": r.get::<_, i64>(1)?, "won": r.get::<_, i64>(2)? == 1, "drawn": r.get::<_, i64>(3)? == 1,
                      "score": r.get::<_, i64>(4)?, "before": r.get::<_, Option<i64>>(5)?, "after": after, "rank": after.map(rank), "bot": r.get::<_, bool>(7)?}))
        })?
        .collect::<rusqlite::Result<_>>()?)
}

/// {user?, kind?, before?, limit?} → {games: [{id, kind, name, place, ts, duration, reason, players}], more}
fn history(app: &App, me: &AuthUser, p: &Value) -> R {
    let c = app.db.lock().unwrap();
    let user = match os(p, "user") {
        Some(n) => db::user_by_name(&c, n)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_user")))?.id,
        None => me.id,
    };
    let limit = p.get("limit").and_then(Value::as_i64).unwrap_or(20).clamp(1, 50);
    let before = p.get("before").and_then(Value::as_i64).unwrap_or(i64::MAX);
    let rows: Vec<(i64, String, String, String, i64, i64, String)> = c
        .prepare(
            "SELECT r.id, r.kind, r.name, r.place, r.ts, r.started, r.reason FROM game_results r JOIN game_players p ON p.result_id = r.id
             WHERE p.user_id = ?1 AND r.id < ?2 AND (?3 IS NULL OR r.kind = ?3) ORDER BY r.id DESC LIMIT ?4",
        )?
        .query_map(params![user, before, os(p, "kind"), limit + 1], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let more = rows.len() as i64 > limit;
    let mut out = Vec::new();
    for (id, kind, name, place, ts, started, reason) in rows.into_iter().take(limit as usize) {
        // Private tables show no place to others.
        let hidden = if place.starts_with('@') { user != me.id } else { !can_see(&c, me.id, &place, 0)? };
        let place = if hidden { String::new() } else { place };
        out.push(json!({"id": id, "kind": kind, "name": name, "place": place, "ts": ts, "duration": if started > 0 { ts - started } else { 0 },
                        "reason": reason, "players": result_players(&c, id)?}));
    }
    Ok(json!({ "games": out, "more": more }))
}

/// {id} → a finished game with its recording.
fn replay(app: &App, p: &Value) -> R {
    let id = i(p, "id")?;
    let c = app.db.lock().unwrap();
    let row: Option<(String, String, i64, i64, String, String, String)> = c
        .query_row("SELECT kind, name, ts, started, reason, frames, options FROM game_results WHERE id = ?1", [id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))
        })
        .optional()?;
    let (kind, name, ts, started, reason, frames, options) = row.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("game.err.no_such_game")))?;
    Ok(json!({
        "id": id, "kind": kind, "name": name, "ts": ts, "started": started, "reason": reason,
        "players": result_players(&c, id)?,
        "options": serde_json::from_str::<Value>(&options).unwrap_or(json!({})),
        "frames": serde_json::from_str::<Value>(&frames).unwrap_or(json!([])),
    }))
}

/// {user} → that person's ratings per game and last games (for profile cards).
fn profile(app: &App, p: &Value) -> R {
    let c = app.db.lock().unwrap();
    let u = db::user_by_name(&c, s(p, "user")?)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_user")))?;
    let games: Vec<Value> = c
        .prepare("SELECT kind, played, won, drawn, rating, best, streak FROM game_stats WHERE user_id = ?1 AND played > 0 ORDER BY played DESC")?
        .query_map([u.id], |r| {
            let rating: i64 = r.get(4)?;
            Ok(json!({"kind": r.get::<_, String>(0)?, "played": r.get::<_, i64>(1)?, "won": r.get::<_, i64>(2)?, "drawn": r.get::<_, i64>(3)?,
                      "rating": rating, "rank": rank(rating), "best": r.get::<_, i64>(5)?, "streak": r.get::<_, i64>(6)?}))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(json!({ "user": u.username, "games": games }))
}

/// An external game starts: its bot hears who sits where and sends the first state.
fn start_external(app: &App, t: &Table) {
    if let Some(e) = &t.external {
        let seats: Vec<Option<&str>> = t.seats.iter().map(Seat::name).collect();
        app.hub.send_user(e.bot, &event("game.started", json!({"id": t.id, "kind": t.kind, "seats": seats, "options": t.options})), None);
    }
}

/// A bot registers (or updates) a game it referees.
fn register(app: &App, me: &AuthUser, p: &Value) -> R {
    let c = app.db.lock().unwrap();
    let u = db::user_by_id(&c, me.id)?.ok_or_else(|| ApiError::new(code::UNAUTHORIZED, tx!("game.err.no_account")))?;
    if u.kind != "bot" {
        return Err(ApiError::new(code::FORBIDDEN, tx!("game.err.bots_only")));
    }
    let short = s(p, "key")?;
    if short.is_empty() || short.len() > 32 || !short.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-') {
        return Err(bad(tx!("game.err.key_rules")));
    }
    let name = s(p, "name")?.trim().to_string();
    if name.is_empty() || name.chars().count() > 40 {
        return Err(bad(tx!("game.err.name_rules")));
    }
    let min = p.get("min").and_then(Value::as_u64).unwrap_or(2).clamp(1, 16) as i64;
    let max = p.get("max").and_then(Value::as_u64).unwrap_or(min as u64).clamp(min as u64, 16) as i64;
    let ui = s(p, "ui")?.to_string();
    if !push::endpoint_ok(&ui, app.public_url().starts_with("http://")) {
        return Err(bad(tx!("game.err.ui_https")));
    }
    let about = os(p, "about").unwrap_or("").chars().take(200).collect::<String>();
    let key = format!("ext:{}:{}", u.username.to_lowercase(), short);
    // New games wait for an admin's approval unless the server lets them in at once
    // (karar 0044); updating a registered game keeps its approval.
    let policy = app.settings().games.external;
    if policy == "off" {
        return Err(ApiError::new(code::FORBIDDEN, tx!("game.err.no_external")));
    }
    c.execute(
        "INSERT INTO game_external (key, bot_id, name, min, max, ui, about, created, approved) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT (key) DO UPDATE SET name = excluded.name, min = excluded.min, max = excluded.max, ui = excluded.ui, about = excluded.about",
        params![key, me.id, name, min, max, ui, about, now_ms(), (policy == "open") as i64],
    )?;
    let approved: bool = c.query_row("SELECT approved FROM game_external WHERE key = ?1", [&key], |r| r.get::<_, i64>(0)).map(|x| x == 1)?;
    Ok(json!({ "key": key, "approved": approved }))
}

/// The bot of an external game sends the state after each move:
/// {id, views: [per seat], spectator, turn?, outcome?: {winners, draw, scores, reason}}.
fn bot_state(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = i(p, "id")?;
    let c = app.db.lock().unwrap();
    let mut tables = app.games.map.lock().unwrap();
    let t = tables.get_mut(&id).ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("game.err.no_such_table")))?;
    let Some(e) = t.external.as_mut() else { return Err(ApiError::new(code::FORBIDDEN, tx!("game.err.not_external"))) };
    if e.bot != me.id {
        return Err(ApiError::new(code::FORBIDDEN, tx!("game.err.not_yours")));
    }
    if let Some(v) = p.get("views").and_then(Value::as_array) {
        e.views = v.clone();
    }
    if let Some(v) = p.get("spectator") {
        e.spectator = v.clone();
    }
    e.turn = p.get("turn").and_then(Value::as_u64).map(|x| x as usize);
    let mut summary = false;
    if let Some(o) = p.get("outcome").filter(|o| o.is_object()) {
        t.outcome = Some(games::Outcome {
            winners: o["winners"].as_array().map(|w| w.iter().filter_map(Value::as_u64).map(|x| x as usize).collect()).unwrap_or_default(),
            draw: o["draw"].as_bool().unwrap_or(false),
            scores: o["scores"].as_array().map(|w| w.iter().filter_map(Value::as_i64).collect()).unwrap_or_default(),
            reason: o["reason"].as_str().unwrap_or(&tx!("game.reason.over")).chars().take(80).collect(),
        });
        t.status = Status::Done;
        record(&c, t)?;
        summary = true;
    }
    t.last = now_ms();
    broadcast(app, &c, t, summary);
    Ok(json!({}))
}

/// The bot turns a move down: only that player (and their game pages) hear why.
/// {id, seat, msg}
fn bot_reject(app: &App, me: &AuthUser, p: &Value) -> R {
    let id = i(p, "id")?;
    let seat = p.get("seat").and_then(Value::as_u64).ok_or_else(|| bad(tx!("game.err.seat_required")))? as usize;
    let msg: String = os(p, "msg").unwrap_or(&tx!("game.err.bad_move")).chars().take(200).collect();
    let tables = app.games.map.lock().unwrap();
    let t = tables.get(&id).ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("game.err.no_such_table")))?;
    if t.external.as_ref().map(|e| e.bot) != Some(me.id) {
        return Err(ApiError::new(code::FORBIDDEN, tx!("game.err.not_yours")));
    }
    let Some(user) = t.seats.get(seat).and_then(Seat::user) else { return Err(bad(tx!("game.err.nobody_there"))) };
    let frame = event("game.rejected", json!({"id": id, "msg": msg}));
    app.hub.send_user(user, &frame, None);
    for (page, u) in &t.pages {
        if *u == user {
            app.hub.send_user(*page, &frame, None);
        }
    }
    Ok(json!({}))
}

/// A new username (5.3): the tables someone sits at show it.
pub(crate) fn person_renamed(app: &App, user: i64, name: &str) {
    let c = app.db.lock().unwrap();
    let mut tables = app.games.map.lock().unwrap();
    for t in tables.values_mut() {
        let mut here = false;
        for s in t.seats.iter_mut() {
            if s.user() == Some(user) {
                *s = Seat::Person(user, name.into());
                here = true;
            }
        }
        if here {
            broadcast(app, &c, t, true);
        }
    }
}

/// Someone is gone for good (a guest's visit ended): their waiting tables close, games they
/// are in go on as if they had left.
pub(crate) fn drop_person(app: &App, user: i64) {
    let c = app.db.lock().unwrap();
    let mut tables = app.games.map.lock().unwrap();
    let now = now_ms();
    for t in tables.values_mut() {
        let watched = t.spectators.contains(&user);
        t.spectators.retain(|x| *x != user);
        if t.status == Status::Done || t.seat_of(user).is_none() {
            if watched {
                broadcast(app, &c, t, false);
            }
            continue;
        }
        if t.host == user && t.status == Status::Waiting {
            t.status = Status::Done;
            t.outcome = Some(games::Outcome { winners: vec![], draw: false, scores: vec![], reason: tx!("game.reason.table_closed") });
            t.last = now;
        } else if t.resign(user, now).is_ok() && t.status == Status::Done {
            let _ = record(&c, t);
        }
        broadcast(app, &c, t, true);
    }
}

/// After a change made from outside the protocol (the admin panel): send the table out,
/// and write the result if it ended.
pub fn refresh_table(app: &App, id: i64) {
    let c = app.db.lock().unwrap();
    let mut tables = app.games.map.lock().unwrap();
    if let Some(t) = tables.get_mut(&id) {
        if t.status == Status::Done {
            let _ = record(&c, t);
        }
        broadcast(app, &c, t, true);
    }
}

/// Every second: timers (quiz), and tidying tables nobody uses.
pub fn tick(app: &App) {
    send_notices(app);
    let now = now_ms();
    let c = app.db.lock().unwrap();
    let mut tables = app.games.map.lock().unwrap();
    let mut gone = Vec::new();
    let mut finished: Vec<tourney_api::Finished> = Vec::new();
    for t in tables.values_mut() {
        let was = t.status;
        if t.tourney_tick(now) {
            broadcast(app, &c, t, true);
        }
        if t.tick(now) {
            if t.status == Status::Done && was == Status::Playing {
                let _ = record(&c, t);
                broadcast(app, &c, t, true);
            } else {
                broadcast(app, &c, t, false);
            }
        }
        // A waiting table reminds its host at 10 and 30 minutes (karar 0046).
        if t.status == Status::Waiting && t.filled() < t.seats.len() {
            let age = now - t.created;
            let due = if age >= 30 * 60_000 { 2 } else if age >= 10 * 60_000 { 1 } else { 0 };
            if due > t.reminded {
                t.reminded = due;
                if app.hub.is_online(t.host) {
                    app.hub.send_user(t.host, &event("game.alert", json!({"id": t.id, "kind": "waiting", "minutes": age / 60_000, "table": t.summary()})), None);
                }
            }
        }
        if t.status == Status::Done {
            if let Some(l) = t.tourney.as_mut().filter(|l| !l.reported) {
                l.reported = true;
                finished.push(tourney_api::Finished {
                    tourney: l.id,
                    match_id: l.match_id,
                    table: t.id,
                    seats: if l.users.is_empty() { t.seats.iter().map(Seat::user).collect() } else { l.users.clone() },
                    absent: l.absent.clone(),
                    outcome: t.outcome.clone(),
                    forfeit: l.forfeit,
                    result_id: l.result_id,
                });
            }
        }
        let idle = now - t.last;
        let stale = match t.status {
            Status::Done => idle > 10 * 60_000,
            // Not closed while its host is around; once they are gone, after 30 minutes.
            Status::Waiting => idle > 30 * 60_000 && !app.hub.is_online(t.host),
            Status::Playing => idle > 60 * 60_000,
        };
        if stale {
            gone.push(t.id);
        }
    }
    for id in gone {
        if let Some(mut t) = tables.remove(&id) {
            if t.status != Status::Done {
                t.status = Status::Done;
                t.outcome = Some(games::Outcome { winners: vec![], draw: false, scores: vec![], reason: tx!("game.reason.table_closed") });
                broadcast(app, &c, &mut t, true);
            }
        }
    }
    drop(tables);
    drop(c);
    tourney_api::tick(app, finished);
}

/// Live tickets one person may hold (one per table they open a page for).
const TICKETS_PER_USER: usize = 20;

/// A ticket for `user`'s page of table `table`, bound to `session`: the live one they
/// already have for it from the same session, or a new one (their oldest goes beyond
/// [`TICKETS_PER_USER`]). Never under the database lock.
fn issue_ticket(app: &App, user: i64, table: i64, now: i64, session: Option<i64>) -> String {
    let mut tk = app.games.tickets.lock().unwrap();
    tk.retain(|_, v| v.2 > now);
    if let Some((k, _)) = tk.iter().find(|(_, v)| v.0 == user && v.1 == table && v.3 == session) {
        return k.clone();
    }
    let mut mine: Vec<(String, i64)> = tk.iter().filter(|(_, v)| v.0 == user).map(|(k, v)| (k.clone(), v.2)).collect();
    if mine.len() >= TICKETS_PER_USER {
        mine.sort_by_key(|x| x.1);
        for (k, _) in mine.iter().take(mine.len() + 1 - TICKETS_PER_USER) {
            tk.remove(k);
        }
    }
    let ticket = crate::util::new_token();
    tk.insert(ticket.clone(), (user, table, now + TICKET_MS, session));
    ticket
}

/// The web page of an external game logs in with a ticket: the connection may only use
/// game.get / game.move / game.leave for that one table, and only while its person may
/// still see the table (or sits at it).
/// Returns (user, table, session that asked for the ticket).
pub(super) fn redeem_ticket(app: &App, ticket: &str) -> Option<(i64, i64, Option<i64>)> {
    let now = now_ms();
    let (user, table, session) = {
        let tk = app.games.tickets.lock().unwrap();
        tk.get(ticket).filter(|v| v.2 > now).map(|v| (v.0, v.1, v.3))?
    };
    let c = app.db.lock().unwrap();
    let tables = app.games.map.lock().unwrap();
    // A closed table: the caller says so.
    let Some(t) = tables.get(&table) else { return Some((user, table, session)) };
    (t.seat_of(user).is_some() || can_see(&c, user, &t.place, t.host).unwrap_or(false)).then_some((user, table, session))
}
