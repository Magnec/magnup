//! Tournaments (karar 0048 §E, docs/TURNUVA.md): elimination, round robin and Swiss for
//! two-player games. Admins (and members, when the server allows it) open one with a
//! registration window; at the start time the server seeds the players by rating, opens a
//! table for every match, gives the game to whoever came when the other did not, moves
//! on round by round, gives the prize role to the winner and announces in a channel.
//! The pairing and standings rules are in `games::tourney`.
//!
//! Okey and 101 okey (karar 0050 §B) play at tables of four: a match is then a table
//! (`seats`: the people, computer players in the other seats) and its result is each
//! one's place and game score (`places`, `scores`).

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

use super::games_api::{broadcast, clock_spec, rating_of};
use super::*;
use crate::games::tourney::{self as rules, Format};
use crate::games::{self, Seat, Status, Table, TourneyLink};

/// A tournament table that ended (collected by the games tick, handled with no locks held).
pub struct Finished {
    pub tourney: i64,
    pub match_id: i64,
    pub table: i64,
    /// The person each seat was given to (None: a computer player).
    pub seats: Vec<Option<i64>>,
    /// Seats whose person did not come or left (placed last at a four-player table).
    pub absent: Vec<usize>,
    pub outcome: Option<games::Outcome>,
    pub forfeit: bool,
    pub result_id: Option<i64>,
}

pub const MAX_PLAYERS: i64 = 64;
/// Drawn elimination games are replayed (colours swapped) this many times; then the
/// higher seed goes through.
const ELIM_GAMES: i64 = 3;

/// Built-in games a tournament may use: those for exactly two players, and okey and 101
/// okey at tables of four (karar 0050 §B).
pub fn kinds() -> Vec<&'static games::Kind> {
    games::KINDS.iter().filter(|k| (k.min <= 2 && k.max == 2) || group(k.key)).collect()
}

/// Games played at tables of four in tournaments.
pub fn group(kind: &str) -> bool {
    matches!(kind, "okey" | "okey101")
}

#[derive(Debug, Clone)]
pub struct T {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub format: Format,
    pub options: Value,
    pub about: String,
    pub created_by: Option<i64>,
    pub created: i64,
    pub starts: i64,
    pub max_players: i64,
    pub prize_role: Option<i64>,
    pub channel: Option<String>,
    pub forfeit_s: i64,
    pub rounds: i64,
    pub round: i64,
    pub status: String,
    pub winner: Option<i64>,
    pub ended: Option<i64>,
}

const T_COLS: &str = "id, name, kind, format, options, about, created_by, created, starts, max_players, prize_role, channel, forfeit_s, rounds, round, status, winner, ended";

fn t_row(r: &rusqlite::Row) -> rusqlite::Result<T> {
    Ok(T {
        id: r.get(0)?,
        name: r.get(1)?,
        kind: r.get(2)?,
        format: Format::parse(&r.get::<_, String>(3)?).unwrap_or(Format::Elim),
        options: serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or(json!({})),
        about: r.get(5)?,
        created_by: r.get(6)?,
        created: r.get(7)?,
        starts: r.get(8)?,
        max_players: r.get(9)?,
        prize_role: r.get(10)?,
        channel: r.get(11)?,
        forfeit_s: r.get(12)?,
        rounds: r.get(13)?,
        round: r.get(14)?,
        status: r.get(15)?,
        winner: r.get(16)?,
        ended: r.get(17)?,
    })
}

fn load(c: &Connection, id: i64) -> Result<Option<T>, ApiError> {
    Ok(c.query_row(&format!("SELECT {T_COLS} FROM tournaments WHERE id = ?1"), [id], t_row).optional()?)
}

#[derive(Debug, Clone)]
pub struct P {
    pub user: i64,
    pub name: String,
    pub seed: i64,
    pub rating: i64,
    pub withdrawn: bool,
    pub joined: i64,
}

fn players(c: &Connection, id: i64) -> Result<Vec<P>, ApiError> {
    Ok(c.prepare(
        "SELECT p.user_id, u.username, p.seed, p.rating, p.withdrawn, p.joined FROM tournament_players p JOIN users u ON u.id = p.user_id
         WHERE p.tournament_id = ?1 ORDER BY CASE WHEN p.seed > 0 THEN p.seed ELSE 100000 END, p.joined",
    )?
    .query_map([id], |r| Ok(P { user: r.get(0)?, name: r.get(1)?, seed: r.get(2)?, rating: r.get(3)?, withdrawn: r.get::<_, i64>(4)? == 1, joined: r.get(5)? }))?
    .collect::<rusqlite::Result<_>>()?)
}

#[derive(Debug, Clone)]
pub struct M {
    pub id: i64,
    pub round: i64,
    pub slot: i64,
    pub a: Option<i64>,
    pub b: Option<i64>,
    pub table_id: Option<i64>,
    pub result: Option<String>,
    pub reason: String,
    pub games: i64,
    pub game_id: Option<i64>,
    /// A four-player table: the people in seat order, their places and game scores.
    pub seats: Vec<i64>,
    pub places: Vec<u32>,
    pub scores: Vec<i64>,
}

impl M {
    /// Does `u` play in this match?
    pub fn has(&self, u: i64) -> bool {
        self.a == Some(u) || self.b == Some(u) || self.seats.contains(&u)
    }
}

fn json_list<T: serde::de::DeserializeOwned>(s: String) -> Vec<T> {
    serde_json::from_str(&s).unwrap_or_default()
}

fn matches(c: &Connection, id: i64) -> Result<Vec<M>, ApiError> {
    Ok(c.prepare("SELECT id, round, slot, a, b, table_id, result, reason, games, game_id, seats, places, scores FROM tournament_matches WHERE tournament_id = ?1 ORDER BY round, slot")?
        .query_map([id], |r| {
            Ok(M {
                id: r.get(0)?,
                round: r.get(1)?,
                slot: r.get(2)?,
                a: r.get(3)?,
                b: r.get(4)?,
                table_id: r.get(5)?,
                result: r.get(6)?,
                reason: r.get(7)?,
                games: r.get(8)?,
                game_id: r.get(9)?,
                seats: json_list(r.get(10)?),
                places: json_list(r.get(11)?),
                scores: json_list(r.get(12)?),
            })
        })?
        .collect::<rusqlite::Result<_>>()?)
}

fn insert_match(c: &Connection, tid: i64, round: i64, slot: i64, a: i64, b: Option<i64>) -> Result<(), ApiError> {
    let (result, reason) = if b.is_none() { (Some("bye"), tx!("tourney.reason.bye")) } else { (None, String::new()) };
    c.execute(
        "INSERT INTO tournament_matches (tournament_id, round, slot, a, b, result, reason) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![tid, round, slot, a, b, result, reason],
    )?;
    Ok(())
}

/// A table of four (or a bye: one person going through) in masa elemesi, puan ligi or
/// İsviçre usulü masalar.
fn insert_group(c: &Connection, tid: i64, round: i64, slot: i64, people: &[i64], bye: bool) -> Result<(), ApiError> {
    let (result, reason) = if bye { (Some("bye"), tx!("tourney.reason.bye")) } else { (None, String::new()) };
    c.execute(
        "INSERT INTO tournament_matches (tournament_id, round, slot, a, b, result, reason, seats) VALUES (?1, ?2, ?3, ?4, NULL, ?5, ?6, ?7)",
        params![tid, round, slot, people.first().copied(), result, reason, json!(people).to_string()],
    )?;
    Ok(())
}

/// Four-player results as the standings see them.
fn group_results(ms: &[M]) -> Vec<rules::GResult> {
    ms.iter()
        .filter(|m| m.result.is_some())
        .map(|m| rules::GResult {
            round: m.round as u32,
            people: m.seats.clone(),
            places: m.places.clone(),
            points: rules::place_points(&m.places),
            scores: m.scores.clone(),
            bye: m.result.as_deref() == Some("bye"),
        })
        .collect()
}

/// Placement points of each person at a four-player table (ties shared among them).
fn group_points(m: &M) -> Vec<i64> {
    rules::place_points(&m.places)
}

fn games_of(ms: &[M]) -> Vec<rules::Game> {
    ms.iter()
        .filter_map(|m| Some(rules::Game { round: m.round as u32, a: m.a?, b: m.b, result: m.result.clone()? }))
        .collect()
}

fn format_name(f: Format) -> String {
    match f {
        Format::Elim => tx!("tourney.format.elim"),
        Format::League => tx!("tourney.format.league"),
        Format::Swiss => tx!("tourney.format.swiss"),
    }
}

/// The format's name for a game: four-player games play at tables.
fn format_label(t_kind: &str, f: Format) -> String {
    if !group(t_kind) {
        return format_name(f);
    }
    match f {
        Format::Elim => tx!("tourney.format.table_elim"),
        Format::League => tx!("tourney.format.points_league"),
        Format::Swiss => tx!("tourney.format.swiss_tables"),
    }
}

/// "Final", "Yarı final", "Çeyrek final", "3. tur".
fn round_name(t: &T, round: i64) -> String {
    if t.format == Format::Elim && t.rounds > 0 {
        match t.rounds - round {
            0 => return tx!("tourney.round.final"),
            1 => return tx!("tourney.round.semi"),
            2 => return tx!("tourney.round.quarter"),
            _ => {}
        }
    }
    tx!("tourney.round.n", round = round)
}

fn kind_name(kind: &str) -> String {
    games::kind(kind).map(|k| k.name()).unwrap_or_else(|| kind.to_string())
}

fn summary(c: &Connection, t: &T) -> Result<Value, ApiError> {
    let ps = players(c, t.id)?;
    let name_of = |id: Option<i64>| id.and_then(|u| db::user_by_id(c, u).ok().flatten()).map(|u| u.username);
    let role = match t.prize_role {
        Some(r) => perms::role(c, r)?.map(|r| json!({"id": r.id, "name": r.name, "color": r.color})),
        None => None,
    };
    Ok(json!({
        "id": t.id,
        "name": t.name,
        "kind": t.kind,
        "kind_name": kind_name(&t.kind),
        "format": t.format.as_str(),
        "format_name": format_label(&t.kind, t.format),
        "group": group(&t.kind),
        "options": t.options,
        "time": games::time_label(&clock_spec(&crate::settings::GameSettings::default(), &t.kind, &t.options)),
        "about": t.about,
        "by": name_of(t.created_by),
        "created": t.created,
        "starts": t.starts,
        "max_players": t.max_players,
        "players": ps.iter().filter(|p| !p.withdrawn).map(|p| p.name.clone()).collect::<Vec<_>>(),
        "prize_role": role,
        "channel": t.channel,
        "forfeit": t.forfeit_s,
        "rounds": t.rounds,
        "round": t.round,
        "round_name": if t.round > 0 { json!(round_name(t, t.round)) } else { Value::Null },
        "status": t.status,
        "winner": name_of(t.winner),
        "ended": t.ended,
    }))
}

/// Everything about one tournament: players, standings, rounds and live tables.
fn detail(app: &App, c: &Connection, t: &T, me: Option<i64>) -> Result<Value, ApiError> {
    let mut v = summary(c, t)?;
    let ps = players(c, t.id)?;
    let ms = matches(c, t.id)?;
    let name = |id: Option<i64>| id.and_then(|u| ps.iter().find(|p| p.user == u)).map(|p| p.name.clone());
    let live: std::collections::HashMap<i64, Value> = {
        let tables = app.games.map.lock().unwrap();
        ms.iter()
            .filter_map(|m| m.table_id.and_then(|id| tables.get(&id)).map(|tb| (m.id, json!({"id": tb.id, "status": tb.status.as_str(), "turn": tb.turn(), "watchers": tb.spectators.len(), "ready": tb.tourney.as_ref().map(|l| l.ready.clone()), "deadline": tb.tourney.as_ref().map(|l| l.deadline)}))))
            .collect()
    };
    let seeds: Vec<(i64, usize)> = ps.iter().map(|p| (p.user, p.seed.max(1) as usize)).collect();
    if group(&t.kind) {
        return group_detail(t, v, &ps, &ms, &seeds, &live, me, c);
    }
    let rows = rules::standings(t.format, &seeds, &games_of(&ms));
    let standings: Vec<Value> = rows
        .iter()
        .map(|r| {
            let p = ps.iter().find(|p| p.user == r.id);
            json!({"user": p.map(|p| p.name.clone()), "seed": r.seed, "rating": p.map(|p| p.rating), "withdrawn": p.is_some_and(|p| p.withdrawn),
                   "points": r.points as f64 / 2.0, "played": r.played, "won": r.won, "drawn": r.drawn, "lost": r.lost,
                   "buchholz": r.buchholz as f64 / 2.0, "sb": r.sb as f64 / 2.0, "reached": r.reached})
        })
        .collect();
    let mut rounds: Vec<Value> = Vec::new();
    let last = ms.iter().map(|m| m.round).max().unwrap_or(0);
    for r in 1..=last {
        let list: Vec<Value> = ms
            .iter()
            .filter(|m| m.round == r)
            .map(|m| {
                json!({"id": m.id, "slot": m.slot, "a": name(m.a), "b": name(m.b), "result": m.result, "reason": m.reason, "games": m.games,
                       "game": m.game_id, "table": live.get(&m.id).cloned()})
            })
            .collect();
        rounds.push(json!({"round": r, "name": round_name(t, r), "matches": list}));
    }
    v["players_detail"] = json!(ps.iter().map(|p| json!({"user": p.name, "seed": p.seed, "rating": p.rating, "withdrawn": p.withdrawn})).collect::<Vec<_>>());
    v["standings"] = json!(standings);
    v["rounds_detail"] = json!(rounds);
    if let Some(me) = me {
        v["joined"] = json!(ps.iter().any(|p| p.user == me && !p.withdrawn));
        let mine = ms.iter().filter(|m| m.result.is_none() && m.has(me)).filter_map(|m| live.get(&m.id).cloned()).next();
        v["my_table"] = mine.unwrap_or(Value::Null);
        v["can_manage"] = json!(can_manage(c, me, t)?);
    }
    Ok(v)
}

/// `detail` for four-player games: standings with placement points, rounds of tables.
#[allow(clippy::too_many_arguments)]
fn group_detail(t: &T, mut v: Value, ps: &[P], ms: &[M], seeds: &[(i64, usize)], live: &std::collections::HashMap<i64, Value>, me: Option<i64>, c: &Connection) -> Result<Value, ApiError> {
    let name = |id: i64| ps.iter().find(|p| p.user == id).map(|p| p.name.clone());
    let rows = rules::group_standings(t.format, seeds, &group_results(ms));
    let standings: Vec<Value> = rows
        .iter()
        .map(|r| {
            let p = ps.iter().find(|p| p.user == r.id);
            json!({"user": p.map(|p| p.name.clone()), "seed": r.seed, "rating": p.map(|p| p.rating), "withdrawn": p.is_some_and(|p| p.withdrawn),
                   "points": r.points as f64 / 2.0, "played": r.played, "firsts": r.firsts, "score": r.score,
                   "buchholz": r.buchholz as f64 / 2.0, "reached": r.reached, "place": r.last_place})
        })
        .collect();
    let last = ms.iter().map(|m| m.round).max().unwrap_or(0);
    let all_results = group_results(ms);
    let mut rounds: Vec<Value> = Vec::new();
    for r in 1..=last {
        let list: Vec<Value> = ms
            .iter()
            .filter(|m| m.round == r)
            .map(|m| {
                let points = group_points(m);
                let through: Vec<i64> = if t.format == Format::Elim && m.result.as_deref() == Some("done") {
                    rules::elim_through(&group_results(std::slice::from_ref(m))[0], seeds, rules::is_final(&all_results, m.round as u32))
                } else {
                    vec![]
                };
                let players: Vec<Value> = m
                    .seats
                    .iter()
                    .enumerate()
                    .map(|(i, u)| {
                        json!({"user": name(*u), "place": m.places.get(i), "points": points.get(i).map(|x| *x as f64 / 2.0), "score": m.scores.get(i),
                               "through": through.contains(u) || m.result.as_deref() == Some("bye")})
                    })
                    .collect();
                json!({"id": m.id, "slot": m.slot, "players": players, "bots": if m.result.as_deref() == Some("bye") { 0 } else { rules::TABLE.saturating_sub(m.seats.len()) },
                       "result": m.result, "reason": m.reason, "games": m.games, "game": m.game_id, "table": live.get(&m.id).cloned()})
            })
            .collect();
        rounds.push(json!({"round": r, "name": round_name(t, r), "matches": list}));
    }
    v["players_detail"] = json!(ps.iter().map(|p| json!({"user": p.name, "seed": p.seed, "rating": p.rating, "withdrawn": p.withdrawn})).collect::<Vec<_>>());
    v["standings"] = json!(standings);
    v["rounds_detail"] = json!(rounds);
    if let Some(me) = me {
        v["joined"] = json!(ps.iter().any(|p| p.user == me && !p.withdrawn));
        let mine = ms.iter().filter(|m| m.result.is_none() && m.has(me)).filter_map(|m| live.get(&m.id).cloned()).next();
        v["my_table"] = mine.unwrap_or(Value::Null);
        v["can_manage"] = json!(can_manage(c, me, t)?);
    }
    Ok(v)
}

fn can_create(app: &App, c: &Connection, user: i64) -> Result<bool, ApiError> {
    let base = perms::base(c, user)?;
    if base & (perms::ADMIN | perms::MANAGE_GAMES) != 0 {
        return Ok(true);
    }
    Ok(app.settings().games.tourney_members && base & perms::GAMES != 0)
}

/// May `by` give `role` as a prize? Not @everyone, nothing with moderation or administration
/// rights, and (unless the owner) a role below their rank whose permissions they hold
/// themselves. Checked at creation and again when the prize is given.
fn prize_ok(c: &Connection, by: i64, role: &perms::Role) -> Result<(), ApiError> {
    if role.id == perms::EVERYONE || role.perms & crate::community::POWERFUL != 0 || role.builtin.as_deref() == Some("admin") {
        return Err(bad(tx!("tourney.err.prize_role")));
    }
    if perms::is_owner(c, by)? {
        return Ok(());
    }
    // Nobody hands out a role above their own, or permissions they lack.
    if role.position >= perms::rank(c, by)? || role.perms & !perms::base(c, by)? != 0 {
        return Err(ApiError::new(code::FORBIDDEN, tx!("tourney.err.prize_above")));
    }
    Ok(())
}

fn can_manage(c: &Connection, user: i64, t: &T) -> Result<bool, ApiError> {
    Ok(t.created_by == Some(user) || perms::base(c, user)? & (perms::ADMIN | perms::MANAGE_GAMES) != 0)
}

/// Tells everyone online that a tournament changed (the summary; apps fetch the rest).
fn changed(app: &App, c: &Connection, id: i64) {
    if let Ok(Some(t)) = load(c, id) {
        if let Ok(s) = summary(c, &t) {
            app.hub.send_users(&app.hub.online_users(), &event("tourney.updated", json!({ "tournament": s })), None);
        }
    }
}

/// A line in the tournament's channel, from the server's own account (no locks held).
fn announce(app: &App, channel: Option<&str>, tid: i64, text: &str) {
    let Some(name) = channel.filter(|c| !c.is_empty()) else { return };
    let ch = { db::channel_by_name(&app.db.lock().unwrap(), name).ok().flatten() };
    if let Some(ch) = ch {
        let _ = super::post_system_channel(app, ch.id, text, Some(&json!({"tourney": {"id": tid}})));
    }
}

// ------------------------------------------------------------------ actions

/// Opens a tournament. `p`: {name, kind, format, starts (ms), max_players?, options?
/// ({time} / {move_time}), rounds? (Swiss), double? (league), prize_role?, channel?,
/// forfeit? (seconds), about?}.
pub fn create(app: &App, by: i64, p: &Value) -> R {
    let name: String = os(p, "name").unwrap_or("").trim().chars().collect();
    if name.is_empty() || name.chars().count() > 60 {
        return Err(bad(tx!("tourney.err.name")));
    }
    let kind = s(p, "kind")?.to_string();
    if !kinds().iter().any(|k| k.key == kind) {
        return Err(bad(tx!("tourney.err.kind")));
    }
    let four = group(&kind);
    let gs = app.settings().games;
    if gs.disabled.contains(&kind) {
        return Err(ApiError::new(code::FORBIDDEN, tx!("game.err.disabled")));
    }
    let format = Format::parse(os(p, "format").unwrap_or("elim")).ok_or_else(|| bad(tx!("tourney.err.format")))?;
    let now = now_ms();
    let starts = p.get("starts").and_then(Value::as_i64).unwrap_or(now + 15 * 60_000);
    if starts > now + 30 * 86_400_000 {
        return Err(bad(tx!("tourney.err.start_max")));
    }
    let starts = starts.max(now + 60_000);
    let cap = if format == Format::League && !four { 16 } else { MAX_PLAYERS };
    let max_players = p.get("max_players").and_then(Value::as_i64).unwrap_or(16).clamp(2, cap);
    let forfeit = p.get("forfeit").and_then(Value::as_i64).unwrap_or(300).clamp(60, 1200);
    let rounds = match (four, format) {
        // Puan ligi and İsviçre usulü masalar: 3 rounds unless chosen.
        (true, Format::League | Format::Swiss) => p.get("rounds").and_then(Value::as_i64).unwrap_or(3).clamp(1, 10),
        (false, Format::Swiss) => p.get("rounds").and_then(Value::as_i64).unwrap_or(0).clamp(0, 15),
        _ => 0,
    };
    let o = p.get("options").cloned().unwrap_or(json!({}));
    // The time rule is fixed when the tournament is made (later settings do not change it).
    let clock = gs.clock_of(&kind).map(str::to_string);
    let mut options = json!({
        "time": match &clock { Some(d) => json!(o["time"].as_str().unwrap_or(d)), None => Value::Null },
        "move_time": if clock.is_some() { Value::Null } else { json!(o["move_time"].as_u64().or(gs.move_time_of(&kind).map(u64::from))) },
        "double": format == Format::League && !four && p.get("double").and_then(Value::as_bool).unwrap_or(false),
    });
    // The game's own options at the tables: okey plays 4 hands so every seat deals once,
    // 101 okey one hand (each hand already ranks all four); 101's table rules as chosen
    // (eşli 101 is not for tournaments: places are per person).
    match kind.as_str() {
        "okey" => options["hands"] = json!(o["hands"].as_u64().filter(|h| games::okey::HANDS.contains(h) && *h > 1).unwrap_or(4)),
        "okey101" => {
            options["hands"] = json!(o["hands"].as_u64().filter(|h| games::okey101::HANDS.contains(h)).unwrap_or(1));
            for k in ["swap", "katlama", "indicator"] {
                if o[k].as_bool() == Some(true) {
                    options[k] = json!(true);
                }
            }
        }
        _ => {}
    }
    let about: String = os(p, "about").unwrap_or("").trim().chars().take(300).collect();
    let c = app.db.lock().unwrap();
    if !can_create(app, &c, by)? {
        return Err(ApiError::new(code::FORBIDDEN, tx!("tourney.err.admins_only")));
    }
    let prize = match p.get("prize_role").and_then(Value::as_i64) {
        Some(r) => {
            let role = perms::role(&c, r)?.ok_or_else(|| bad(tx!("error.unknown_role_short")))?;
            prize_ok(&c, by, &role)?;
            Some(role.id)
        }
        None => None,
    };
    let channel = match os(p, "channel").map(str::trim).filter(|x| !x.is_empty()) {
        Some(ch) => {
            // The server's account writes there on the creator's behalf: only where they
            // could write themselves (the same answer for a channel they cannot see).
            let row = db::channel_by_name(&c, ch)?.filter(|row| row.kind != "ptt").ok_or_else(|| bad(tx!("error.no_such_channel")))?;
            if perms::channel(&c, &row, by)? & (perms::VIEW | perms::SEND) != perms::VIEW | perms::SEND {
                return Err(bad(tx!("error.no_such_channel")));
            }
            Some(row.name)
        }
        None => None,
    };
    c.execute(
        "INSERT INTO tournaments (name, kind, format, options, about, created_by, created, starts, max_players, prize_role, channel, forfeit_s, rounds)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
        params![name, kind, format.as_str(), options.to_string(), about, by, now, starts, max_players, prize, channel, forfeit, rounds],
    )?;
    let id = c.last_insert_rowid();
    let _ = crate::audit::log(&c, by, "tourney.create", Some(&name), json!({"id": id, "kind": kind, "format": format.as_str()}));
    let t = load(&c, id)?.expect("just made");
    changed(app, &c, id);
    let out = detail(app, &c, &t, Some(by))?;
    drop(c);
    let when = chrono_like(starts);
    announce(app, channel.as_deref(), id, &tx!("tourney.announce.new", name = name, game = kind_name(&kind), format = format_label(&kind, format), when = when));
    Ok(json!({ "tournament": out }))
}

/// "21.12 20:00" in UTC+3 (Türkiye); the apps show their own local time.
fn chrono_like(ms: i64) -> String {
    let secs = ms / 1000 + 3 * 3600;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{d:02}.{m:02} {:02}:{:02}", rem / 3600, rem % 3600 / 60)
}

fn join(app: &App, me: &AuthUser, id: i64) -> R {
    let c = app.db.lock().unwrap();
    let t = load(&c, id)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("tourney.err.not_found")))?;
    if t.status != "open" {
        return Err(ApiError::new(code::CONFLICT, tx!("tourney.err.closed")));
    }
    if perms::base(&c, me.id)? & perms::GAMES == 0 {
        return Err(ApiError::new(code::FORBIDDEN, tx!("game.err.no_permission")));
    }
    let ps = players(&c, id)?;
    if ps.iter().any(|p| p.user == me.id && !p.withdrawn) {
        return Ok(json!({ "tournament": detail(app, &c, &t, Some(me.id))? }));
    }
    if ps.iter().filter(|p| !p.withdrawn).count() as i64 >= t.max_players {
        return Err(ApiError::new(code::CONFLICT, tx!("tourney.err.full")));
    }
    let rating = rating_of(&c, me.id, &t.kind).0;
    c.execute(
        "INSERT INTO tournament_players (tournament_id, user_id, joined, rating) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (tournament_id, user_id) DO UPDATE SET withdrawn = 0, joined = excluded.joined, rating = excluded.rating",
        params![id, me.id, now_ms(), rating],
    )?;
    changed(app, &c, id);
    Ok(json!({ "tournament": detail(app, &c, &t, Some(me.id))? }))
}

/// Leaving: before the start the place is freed; while it runs the player withdraws and
/// loses the games left (a game being played counts as resigned).
fn leave(app: &App, me: &AuthUser, id: i64) -> R {
    let c = app.db.lock().unwrap();
    let t = load(&c, id)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("tourney.err.not_found")))?;
    match t.status.as_str() {
        "open" => {
            c.execute("DELETE FROM tournament_players WHERE tournament_id = ?1 AND user_id = ?2", params![id, me.id])?;
        }
        "running" => {
            c.execute("UPDATE tournament_players SET withdrawn = 1 WHERE tournament_id = ?1 AND user_id = ?2", params![id, me.id])?;
            let live: Vec<i64> = matches(&c, id)?.iter().filter(|m| m.result.is_none() && m.has(me.id)).filter_map(|m| m.table_id).collect();
            let mut tables = app.games.map.lock().unwrap();
            for tid in live {
                if let Some(tb) = tables.get_mut(&tid) {
                    if tb.seats.len() > 2 {
                        // A table of four goes on: a computer takes the seat, the one who
                        // left is placed last.
                        leave_group_table(tb, me.id, now_ms());
                        broadcast(app, &c, tb, true);
                        continue;
                    }
                    match tb.status {
                        Status::Playing => {
                            let _ = tb.resign(me.id, now_ms());
                            broadcast(app, &c, tb, true);
                        }
                        Status::Waiting => {
                            if let (Some(seat), Some(l)) = (tb.seat_of(me.id), tb.tourney.as_mut()) {
                                l.ready[seat] = false;
                                l.deadline = now_ms();
                            }
                        }
                        Status::Done => {}
                    }
                }
            }
        }
        _ => return Err(ApiError::new(code::CONFLICT, tx!("tourney.err.over"))),
    }
    changed(app, &c, id);
    Ok(json!({ "tournament": detail(app, &c, &t, Some(me.id))? }))
}

/// Someone leaves a four-player tournament table: while it waits their seat becomes a
/// computer's (and the game starts if everyone else is ready); while it plays a computer
/// takes over.
fn leave_group_table(tb: &mut Table, user: i64, now: i64) {
    let Some(seat) = tb.seat_of(user) else { return };
    match tb.status {
        Status::Playing => {
            tb.bot_takes_over(seat);
        }
        Status::Waiting => {
            if let Some(l) = tb.tourney.as_mut() {
                if !l.absent.contains(&seat) {
                    l.absent.push(seat);
                }
                l.ready[seat] = true;
                tb.seats[seat] = Seat::Bot(tx!("game.bot_name", n = seat + 1));
                let people = tb.seats.iter().filter(|s| matches!(s, Seat::Person(..))).count();
                let all = tb.tourney.as_ref().is_some_and(|l| l.ready.iter().all(|r| *r));
                if all && people >= 2 {
                    let _ = tb.start(true, now);
                } else if people < 2 {
                    // Fewer than two people left: decided at the deadline, now.
                    if let Some(l) = tb.tourney.as_mut() {
                        l.deadline = now;
                    }
                }
            }
        }
        Status::Done => {}
    }
}

pub fn cancel(app: &App, by: i64, id: i64) -> R {
    let (t, live) = {
        let c = app.db.lock().unwrap();
        let t = load(&c, id)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("tourney.err.not_found")))?;
        if !can_manage(&c, by, &t)? {
            return Err(ApiError::new(code::FORBIDDEN, tx!("tourney.err.cannot_manage")));
        }
        if t.status == "done" || t.status == "cancelled" {
            return Err(ApiError::new(code::CONFLICT, tx!("tourney.err.already_over")));
        }
        c.execute("UPDATE tournaments SET status = 'cancelled', ended = ?2 WHERE id = ?1", params![id, now_ms()])?;
        let live: Vec<i64> = matches(&c, id)?.iter().filter(|m| m.result.is_none()).filter_map(|m| m.table_id).collect();
        let _ = crate::audit::log(&c, by, "tourney.cancel", Some(&t.name), json!({"id": id}));
        (t, live)
    };
    {
        let c = app.db.lock().unwrap();
        let mut tables = app.games.map.lock().unwrap();
        for tid in live {
            if let Some(tb) = tables.get_mut(&tid) {
                if tb.status != Status::Done {
                    tb.status = Status::Done;
                    tb.outcome = Some(games::Outcome { winners: vec![], draw: false, scores: vec![], reason: tx!("game.reason.table_closed") });
                    tb.last = now_ms();
                    if let Some(l) = tb.tourney.as_mut() {
                        l.reported = true;
                    }
                    broadcast(app, &c, tb, true);
                }
            }
        }
        drop(tables);
        changed(app, &c, id);
    }
    announce(app, t.channel.as_deref(), id, &tx!("tourney.announce.cancelled", name = t.name));
    let c = app.db.lock().unwrap();
    let t = load(&c, id)?.expect("exists");
    Ok(json!({ "tournament": detail(app, &c, &t, Some(by))? }))
}

/// Starts now instead of waiting for the start time.
pub fn start_now(app: &App, by: i64, id: i64) -> R {
    {
        let c = app.db.lock().unwrap();
        let t = load(&c, id)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("tourney.err.not_found")))?;
        if !can_manage(&c, by, &t)? {
            return Err(ApiError::new(code::FORBIDDEN, tx!("tourney.err.cannot_manage")));
        }
        if t.status != "open" {
            return Err(ApiError::new(code::CONFLICT, tx!("tourney.err.not_registering")));
        }
        if players(&c, id)?.iter().filter(|p| !p.withdrawn).count() < 2 {
            return Err(bad(tx!("tourney.err.min_two")));
        }
        c.execute("UPDATE tournaments SET starts = ?2 WHERE id = ?1", params![id, now_ms()])?;
    }
    begin(app, id);
    run(app, id);
    let c = app.db.lock().unwrap();
    let t = load(&c, id)?.expect("exists");
    Ok(json!({ "tournament": detail(app, &c, &t, Some(by))? }))
}

/// An admin writes a four-player table's result by hand: each person's place (1–4), in
/// the order of the table's `players`.
pub fn set_places(app: &App, by: i64, match_id: i64, places: &[u32]) -> R {
    let (tid, table) = {
        let c = app.db.lock().unwrap();
        type Row = (i64, Option<i64>, String);
        let (tid, table, seats): Row = c
            .query_row("SELECT tournament_id, table_id, seats FROM tournament_matches WHERE id = ?1 AND result IS NULL", [match_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()?
            .ok_or_else(|| bad(tx!("tourney.err.table_decided")))?;
        let seats: Vec<i64> = json_list(seats);
        let t = load(&c, tid)?.expect("exists");
        if !can_manage(&c, by, &t)? {
            return Err(ApiError::new(code::FORBIDDEN, tx!("tourney.err.cannot_manage")));
        }
        if t.status != "running" || seats.is_empty() {
            return Err(bad(tx!("tourney.err.table_no_result")));
        }
        if seats.contains(&by) && perms::base(&c, by)? & (perms::ADMIN | perms::MANAGE_GAMES) == 0 {
            return Err(ApiError::new(code::FORBIDDEN, tx!("tourney.err.own_table")));
        }
        if places.len() != seats.len() || places.iter().any(|p| *p < 1 || *p as usize > rules::TABLE) {
            return Err(bad(tx!("tourney.err.places")));
        }
        let scores = vec![0i64; seats.len()];
        c.execute(
            "UPDATE tournament_matches SET result = 'done', places = ?2, scores = ?3, reason = ?5, ended = ?4 WHERE id = ?1",
            params![match_id, json!(places).to_string(), json!(scores).to_string(), now_ms(), tx!("tourney.reason.admin")],
        )?;
        let _ = crate::audit::log(&c, by, "tourney.result", Some(&t.name), json!({"match": match_id, "places": places}));
        (tid, table)
    };
    close_table(app, table);
    run(app, tid);
    let c = app.db.lock().unwrap();
    let t = load(&c, tid)?.expect("exists");
    Ok(json!({ "tournament": detail(app, &c, &t, Some(by))? }))
}

/// A match's table closes (its result was given by hand).
fn close_table(app: &App, table: Option<i64>) {
    let Some(table) = table else { return };
    let c = app.db.lock().unwrap();
    let mut tables = app.games.map.lock().unwrap();
    if let Some(tb) = tables.get_mut(&table) {
        if let Some(l) = tb.tourney.as_mut() {
            l.reported = true;
        }
        if tb.status != Status::Done {
            tb.status = Status::Done;
            tb.outcome = Some(games::Outcome { winners: vec![], draw: false, scores: vec![], reason: tx!("tourney.reason.admin_result") });
            tb.last = now_ms();
            broadcast(app, &c, tb, true);
        }
    }
}

/// An admin writes a match's result by hand: "a", "b" or "draw" (not in elimination).
pub fn set_result(app: &App, by: i64, match_id: i64, result: &str) -> R {
    let (tid, table) = {
        let c = app.db.lock().unwrap();
        type Row = (i64, Option<i64>, Option<i64>, Option<i64>);
        let (tid, table, a, b): Row = c
            .query_row("SELECT tournament_id, table_id, a, b FROM tournament_matches WHERE id = ?1 AND result IS NULL", [match_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .optional()?
            .ok_or_else(|| bad(tx!("tourney.err.match_decided")))?;
        let t = load(&c, tid)?.expect("exists");
        if !can_manage(&c, by, &t)? {
            return Err(ApiError::new(code::FORBIDDEN, tx!("tourney.err.cannot_manage")));
        }
        if t.status != "running" || b.is_none() {
            return Err(bad(tx!("tourney.err.match_no_result")));
        }
        // A member who opened the tournament does not decide their own games.
        if (a == Some(by) || b == Some(by)) && perms::base(&c, by)? & (perms::ADMIN | perms::MANAGE_GAMES) == 0 {
            return Err(ApiError::new(code::FORBIDDEN, tx!("tourney.err.own_match")));
        }
        if !matches!(result, "a" | "b") && !(result == "draw" && t.format != Format::Elim) {
            return Err(bad(tx!("tourney.err.result")));
        }
        c.execute("UPDATE tournament_matches SET result = ?2, reason = ?4, ended = ?3 WHERE id = ?1", params![match_id, result, now_ms(), tx!("tourney.reason.admin")])?;
        let _ = crate::audit::log(&c, by, "tourney.result", Some(&t.name), json!({"match": match_id, "result": result}));
        (tid, table)
    };
    close_table(app, table);
    run(app, tid);
    let c = app.db.lock().unwrap();
    let t = load(&c, tid)?.expect("exists");
    Ok(json!({ "tournament": detail(app, &c, &t, Some(by))? }))
}

pub fn list(app: &App, c: &Connection, all: bool) -> Result<Vec<Value>, ApiError> {
    let mut out = Vec::new();
    let rows: Vec<T> = c
        .prepare(&format!(
            "SELECT {T_COLS} FROM tournaments WHERE status IN ('open', 'running') OR (?1 = 1) OR ended > ?2 ORDER BY CASE status WHEN 'running' THEN 0 WHEN 'open' THEN 1 ELSE 2 END, starts DESC LIMIT 60"
        ))?
        .query_map(params![all as i64, now_ms() - 14 * 86_400_000], t_row)?
        .collect::<rusqlite::Result<_>>()?;
    let _ = app;
    for t in rows {
        out.push(summary(c, &t)?);
    }
    Ok(out)
}

pub fn get(app: &App, me: i64, id: i64) -> R {
    let c = app.db.lock().unwrap();
    let t = load(&c, id)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("tourney.err.not_found")))?;
    Ok(json!({ "tournament": detail(app, &c, &t, Some(me))? }))
}

pub(super) fn handle(app: &App, conn: &Conn, m: &str, p: &Value) -> R {
    let me = conn.me()?.clone();
    match m {
        "tourney.list" => {
            let c = app.db.lock().unwrap();
            let kinds: Vec<Value> = kinds().iter().filter(|k| !app.settings().games.disabled.iter().any(|d| d == k.key)).map(|k| json!({"key": k.key, "name": k.name(), "group": group(k.key)})).collect();
            Ok(json!({ "tournaments": list(app, &c, false)?, "can_create": can_create(app, &c, me.id)?, "kinds": kinds }))
        }
        "tourney.get" => get(app, me.id, i(p, "id")?),
        "tourney.create" => create(app, me.id, p),
        "tourney.join" => join(app, &me, i(p, "id")?),
        "tourney.leave" => leave(app, &me, i(p, "id")?),
        "tourney.cancel" => cancel(app, me.id, i(p, "id")?),
        "tourney.start" => start_now(app, me.id, i(p, "id")?),
        "tourney.result" => match p.get("places").and_then(Value::as_array) {
            Some(pl) => set_places(app, me.id, i(p, "match")?, &pl.iter().map(|x| x.as_u64().unwrap_or(0) as u32).collect::<Vec<_>>()),
            None => set_result(app, me.id, i(p, "match")?, s(p, "result")?),
        },
        _ => Err(bad(tx!("error.unknown_method", method = m))),
    }
}

// ------------------------------------------------------------------ running

/// Every second (from the games tick, no locks held): results of finished tables, due
/// starts, tables for the current round, the next round.
pub fn tick(app: &App, finished: Vec<Finished>) {
    for f in finished {
        let _ = take_result(app, f);
    }
    let now = now_ms();
    let (due, running): (Vec<i64>, Vec<i64>) = {
        let c = app.db.lock().unwrap();
        let due = c.prepare("SELECT id FROM tournaments WHERE status = 'open' AND starts <= ?1").and_then(|mut st| st.query_map([now], |r| r.get(0))?.collect());
        let running = c.prepare("SELECT id FROM tournaments WHERE status = 'running'").and_then(|mut st| st.query_map([], |r| r.get(0))?.collect());
        (due.unwrap_or_default(), running.unwrap_or_default())
    };
    for id in due {
        begin(app, id);
    }
    for id in running {
        run(app, id);
    }
}

/// The start: seeds by rating, the first round (or the whole schedule of a league).
fn begin(app: &App, id: i64) {
    let msg = {
        let c = app.db.lock().unwrap();
        let Ok(Some(t)) = load(&c, id) else { return };
        if t.status != "open" {
            return;
        }
        let Ok(ps) = players(&c, id) else { return };
        let mut ps: Vec<P> = ps.into_iter().filter(|p| !p.withdrawn).collect();
        if ps.len() < 2 {
            let _ = c.execute("UPDATE tournaments SET status = 'cancelled', ended = ?2 WHERE id = ?1", params![id, now_ms()]);
            changed(app, &c, id);
            (t.channel.clone(), tx!("tourney.announce.no_players", name = t.name))
        } else {
            ps.sort_by(|a, b| b.rating.cmp(&a.rating).then(a.joined.cmp(&b.joined)));
            for (i, p) in ps.iter().enumerate() {
                let _ = c.execute("UPDATE tournament_players SET seed = ?3 WHERE tournament_id = ?1 AND user_id = ?2", params![id, p.user, i as i64 + 1]);
            }
            let ids: Vec<i64> = ps.iter().map(|p| p.user).collect();
            let rounds = if group(&t.kind) {
                begin_group(&c, &t, &ids)
            } else {
                match t.format {
                Format::Elim => {
                    for (slot, (a, b)) in rules::elim_first_round(&ids).into_iter().enumerate() {
                        let _ = insert_match(&c, id, 1, slot as i64, a, b);
                    }
                    rules::elim_rounds(ids.len()) as i64
                }
                Format::League => {
                    let sched = rules::round_robin(ids.len(), t.options["double"].as_bool().unwrap_or(false));
                    for (r, pairs) in sched.iter().enumerate() {
                        for (slot, (a, b)) in pairs.iter().enumerate() {
                            let _ = insert_match(&c, id, r as i64 + 1, slot as i64, ids[*a], b.map(|b| ids[b]));
                        }
                    }
                    sched.len() as i64
                }
                Format::Swiss => {
                    let rounds = if t.rounds > 0 { t.rounds.min(ids.len() as i64 - 1).max(1) } else { rules::swiss_rounds(ids.len()) as i64 };
                    let sp: Vec<rules::SwissPlayer> = ps.iter().enumerate().map(|(i, p)| rules::SwissPlayer { id: p.user, points: 0, seed: i + 1, opponents: Default::default(), had_bye: false, colour: 0 }).collect();
                    let (pairs, bye) = rules::swiss_pair(&sp);
                    for (slot, (a, b)) in pairs.iter().enumerate() {
                        let _ = insert_match(&c, id, 1, slot as i64, *a, Some(*b));
                    }
                    if let Some(b) = bye {
                        let _ = insert_match(&c, id, 1, pairs.len() as i64, b, None);
                    }
                    rounds
                }
                }
            };
            let _ = c.execute("UPDATE tournaments SET status = 'running', round = 1, rounds = ?2 WHERE id = ?1", params![id, rounds]);
            changed(app, &c, id);
            (t.channel.clone(), tx!("tourney.announce.started", name = t.name, players = ids.len(), format = format_label(&t.kind, t.format), rounds = rounds))
        }
    };
    announce(app, msg.0.as_deref(), id, &msg.1);
}

/// The first round of a four-player tournament; returns the number of rounds.
fn begin_group(c: &Connection, t: &T, ids: &[i64]) -> i64 {
    match t.format {
        Format::Elim => {
            insert_elim_round(c, t.id, 1, ids);
            rules::group_elim_rounds(ids.len()) as i64
        }
        Format::League | Format::Swiss => {
            let ps: Vec<rules::GPlayer> = ids.iter().enumerate().map(|(i, id)| rules::GPlayer { id: *id, seed: i + 1, ..Default::default() }).collect();
            for (slot, table) in rules::group_tables(&ps, t.format == Format::Swiss).iter().enumerate() {
                let _ = insert_group(c, t.id, 1, slot as i64, table, false);
            }
            t.rounds.max(1)
        }
    }
}

/// A round of masa elemesi for players in seed order: byes, then the tables.
fn insert_elim_round(c: &Connection, tid: i64, round: i64, seeded: &[i64]) {
    let (byes, tables) = rules::group_elim_round(seeded);
    let mut slot = 0;
    for table in &tables {
        let _ = insert_group(c, tid, round, slot, table, false);
        slot += 1;
    }
    for b in byes {
        let _ = insert_group(c, tid, round, slot, &[b], true);
        slot += 1;
    }
}

/// Opens the missing tables of the current round, or moves on when it is complete.
fn run(app: &App, id: i64) {
    for _ in 0..4 {
        let next = {
            let c = app.db.lock().unwrap();
            let Ok(Some(t)) = load(&c, id) else { return };
            if t.status != "running" {
                return;
            }
            let Ok(ms) = matches(&c, id) else { return };
            let open: Vec<&M> = ms.iter().filter(|m| m.round == t.round && m.result.is_none()).collect();
            if open.is_empty() {
                Some(t)
            } else {
                let ps = players(&c, id).unwrap_or_default();
                let mut tables = app.games.map.lock().unwrap();
                for m in open {
                    if m.table_id.is_some_and(|tid| tables.contains_key(&tid)) {
                        continue;
                    }
                    let _ = if group(&t.kind) { open_group_table(app, &c, &mut tables, &t, m, &ps) } else { open_table(app, &c, &mut tables, &t, m, &ps) };
                }
                None
            }
        };
        let Some(t) = next else { return };
        if !advance(app, t) {
            return;
        }
    }
}

/// A table for one match, both players seated; or a decision when someone withdrew.
fn open_table(app: &App, c: &Connection, tables: &mut std::collections::HashMap<i64, Table>, t: &T, m: &M, ps: &[P]) -> Result<(), ApiError> {
    let (Some(a), Some(b)) = (m.a, m.b) else { return Ok(()) };
    let pa = ps.iter().find(|p| p.user == a);
    let pb = ps.iter().find(|p| p.user == b);
    let gone_a = pa.is_none_or(|p| p.withdrawn);
    let gone_b = pb.is_none_or(|p| p.withdrawn);
    if gone_a || gone_b {
        let (result, reason) = match (gone_a, gone_b) {
            (true, true) => (if t.format == Format::Elim { higher_seed(ps, a, b) } else { "none" }, tx!("tourney.reason.both_withdrew").to_string()),
            (true, false) => ("b", tx!("tourney.reason.withdrew", user = pa.map(|p| p.name.as_str()).map(str::to_string).unwrap_or_else(|| tx!("game.player")))),
            _ => ("a", tx!("tourney.reason.withdrew", user = pb.map(|p| p.name.as_str()).map(str::to_string).unwrap_or_else(|| tx!("game.player")))),
        };
        c.execute("UPDATE tournament_matches SET result = ?2, reason = ?3, ended = ?4 WHERE id = ?1", params![m.id, result, reason, now_ms()])?;
        changed(app, c, t.id);
        return Ok(());
    }
    let kind = games::kind(&t.kind).ok_or_else(|| bad(tx!("game.err.unknown_kind")))?;
    let gs = app.settings().games;
    // Elimination replays after a draw swap the colours.
    let (first, second) = if m.games % 2 == 1 { (b, a) } else { (a, b) };
    let name_of = |u: i64| ps.iter().find(|p| p.user == u).map(|p| p.name.clone()).unwrap_or_default();
    let tid = app.games.next_id();
    let now = now_ms();
    let title = format!("{} · {}", t.name, round_name(t, m.round));
    let options = json!({"time": t.options["time"], "move_time": t.options["move_time"]});
    let mut tb = Table::new(tid, kind.key, &title, 2, 2, "", (first, name_of(first)), options.clone(), now);
    tb.seats[1] = Seat::Person(second, name_of(second));
    tb.spec = clock_spec(&gs, kind.key, &options);
    tb.max_timeouts = gs.max_timeouts.max(1);
    tb.tourney = Some(TourneyLink {
        id: t.id,
        match_id: m.id,
        name: t.name.clone(),
        round: m.round as u32,
        ready: vec![false, false],
        deadline: now + t.forfeit_s * 1000,
        users: vec![Some(first), Some(second)],
        absent: vec![],
        forfeit: false,
        reported: false,
        result_id: None,
    });
    tables.insert(tid, tb);
    c.execute("UPDATE tournament_matches SET table_id = ?2, started = COALESCE(started, ?3) WHERE id = ?1", params![m.id, tid, now])?;
    let tb = tables.get_mut(&tid).expect("just made");
    broadcast(app, c, tb, true);
    let summary = tb.summary();
    let mins = t.forfeit_s / 60;
    for u in [first, second] {
        if app.hub.is_online(u) {
            app.hub.send_user(u, &event("game.alert", json!({"id": tid, "kind": "tourney", "by": t.name, "table": summary})), None);
        } else {
            app.games.notices.lock().unwrap().push(games::Notice {
                user: u,
                table: tid,
                kind: "tourney".into(),
                game: t.kind.clone(),
                name: title.clone(),
                text: tx!("tourney.notice.table_ready", name = t.name, round = round_name(t, m.round), mins = mins),
            });
        }
    }
    changed(app, c, t.id);
    Ok(())
}

/// A table of four for one match: its people seated, computer players in the other seats.
/// People who withdrew are placed last; with fewer than two people left there is no game.
fn open_group_table(app: &App, c: &Connection, tables: &mut std::collections::HashMap<i64, Table>, t: &T, m: &M, ps: &[P]) -> Result<(), ApiError> {
    let people = &m.seats;
    let present: Vec<i64> = people.iter().copied().filter(|u| ps.iter().any(|p| p.user == *u && !p.withdrawn)).collect();
    let name_of = |u: i64| ps.iter().find(|p| p.user == u).map(|p| p.name.clone()).unwrap_or_default();
    if present.len() < 2 {
        let last = if present.is_empty() { rules::TABLE as u32 } else { present.len() as u32 + 1 };
        let places: Vec<u32> = people.iter().map(|u| if present.contains(u) { 1 } else { last }).collect();
        c.execute(
            "UPDATE tournament_matches SET result = 'done', places = ?2, scores = ?3, reason = ?5, ended = ?4 WHERE id = ?1",
            params![m.id, json!(places).to_string(), json!(vec![0; people.len()]).to_string(), now_ms(), tx!("tourney.reason.not_enough")],
        )?;
        changed(app, c, t.id);
        return Ok(());
    }
    let kind = games::kind(&t.kind).ok_or_else(|| bad(tx!("game.err.unknown_kind")))?;
    let gs = app.settings().games;
    let tid = app.games.next_id();
    let now = now_ms();
    let title = format!("{} · {} · Masa {}", t.name, round_name(t, m.round), m.slot + 1);
    let mut options = json!({"move_time": t.options["move_time"], "hands": t.options["hands"]});
    for k in ["swap", "katlama", "indicator"] {
        if t.options[k].as_bool() == Some(true) {
            options[k] = json!(true);
        }
    }
    let host = present[0];
    let mut tb = Table::new(tid, kind.key, &title, rules::TABLE, rules::TABLE, "", (host, name_of(host)), options.clone(), now);
    let mut users = vec![None; rules::TABLE];
    let mut absent = vec![];
    let mut ready = vec![true; rules::TABLE];
    for i in 0..rules::TABLE {
        match people.get(i) {
            Some(u) if present.contains(u) => {
                tb.seats[i] = Seat::Person(*u, name_of(*u));
                users[i] = Some(*u);
                ready[i] = false;
            }
            Some(u) => {
                tb.seats[i] = Seat::Bot(tx!("game.bot_name", n = i + 1));
                users[i] = Some(*u);
                absent.push(i);
            }
            None => tb.seats[i] = Seat::Bot(tx!("game.bot_name", n = i + 1)),
        }
    }
    tb.spec = clock_spec(&gs, kind.key, &options);
    tb.max_timeouts = gs.max_timeouts.max(1);
    tb.tourney = Some(TourneyLink { id: t.id, match_id: m.id, name: t.name.clone(), round: m.round as u32, ready, deadline: now + t.forfeit_s * 1000, users, absent, forfeit: false, reported: false, result_id: None });
    tables.insert(tid, tb);
    c.execute("UPDATE tournament_matches SET table_id = ?2, started = COALESCE(started, ?3) WHERE id = ?1", params![m.id, tid, now])?;
    let tb = tables.get_mut(&tid).expect("just made");
    broadcast(app, c, tb, true);
    let summary = tb.summary();
    let mins = t.forfeit_s / 60;
    for u in present {
        if app.hub.is_online(u) {
            app.hub.send_user(u, &event("game.alert", json!({"id": tid, "kind": "tourney", "by": t.name, "table": summary})), None);
        } else {
            app.games.notices.lock().unwrap().push(games::Notice {
                user: u,
                table: tid,
                kind: "tourney".into(),
                game: t.kind.clone(),
                name: title.clone(),
                text: tx!("tourney.notice.table_ready_group", name = t.name, round = round_name(t, m.round), mins = mins),
            });
        }
    }
    changed(app, c, t.id);
    Ok(())
}

fn higher_seed(ps: &[P], a: i64, b: i64) -> &'static str {
    let seed = |u: i64| ps.iter().find(|p| p.user == u).map(|p| p.seed).unwrap_or(i64::MAX);
    if seed(a) <= seed(b) {
        "a"
    } else {
        "b"
    }
}

/// A finished table's result into its match.
fn take_result(app: &App, f: Finished) -> Result<(), ApiError> {
    let c = app.db.lock().unwrap();
    let Some(t) = load(&c, f.tourney)? else { return Ok(()) };
    if t.status != "running" {
        return Ok(());
    }
    if group(&t.kind) {
        return take_group_result(app, c, &t, f);
    }
    type Row = (Option<i64>, Option<i64>, Option<String>, i64, Option<i64>);
    let row: Option<Row> = c
        .query_row("SELECT a, b, result, games, table_id FROM tournament_matches WHERE id = ?1", [f.match_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
        .optional()?;
    let Some((Some(a), Some(b), None, games_played, table)) = row else { return Ok(()) };
    if table != Some(f.table) {
        return Ok(());
    }
    let ps = players(&c, t.id)?;
    let o = f.outcome.clone();
    let winner = o.as_ref().and_then(|o| if o.winners.len() == 1 { f.seats.get(o.winners[0]).copied().flatten() } else { None });
    let reason = o.as_ref().map(|o| o.reason.clone()).unwrap_or_default();
    let played = !f.forfeit && o.is_some();
    let decided: Option<(&str, String)> = match (&o, winner) {
        (Some(_), Some(w)) => Some((if w == a { "a" } else { "b" }, reason.clone())),
        (Some(o), None) if o.draw => {
            if t.format == Format::Elim {
                if games_played + 1 >= ELIM_GAMES {
                    Some((higher_seed(&ps, a, b), tx!("tourney.reason.draws_seed", n = ELIM_GAMES)))
                } else {
                    None
                }
            } else {
                Some(("draw", reason.clone()))
            }
        }
        (Some(o), None) if f.forfeit && o.winners.is_empty() => {
            Some((if t.format == Format::Elim { higher_seed(&ps, a, b) } else { "none" }, if t.format == Format::Elim { tx!("tourney.reason.seed", reason = reason) } else { reason.clone() }))
        }
        // Closed without a result: a new table is opened.
        _ => None,
    };
    let games_now = games_played + played as i64;
    match decided {
        Some((result, why)) => {
            c.execute(
                "UPDATE tournament_matches SET result = ?2, reason = ?3, games = ?4, game_id = COALESCE(?5, game_id), ended = ?6 WHERE id = ?1",
                params![f.match_id, result, why, games_now, f.result_id, now_ms()],
            )?;
        }
        None => {
            let why = if o.as_ref().is_some_and(|o| o.draw) { tx!("tourney.reason.draw_replay").to_string() } else { tx!("tourney.reason.closed_reopen").to_string() };
            c.execute(
                "UPDATE tournament_matches SET table_id = NULL, reason = ?2, games = ?3, game_id = COALESCE(?4, game_id) WHERE id = ?1",
                params![f.match_id, why, games_now, f.result_id],
            )?;
        }
    }
    changed(app, &c, t.id);
    drop(c);
    run(app, t.id);
    Ok(())
}

/// A finished table of four: each person's place and game score.
fn take_group_result(app: &App, c: std::sync::MutexGuard<'_, Connection>, t: &T, f: Finished) -> Result<(), ApiError> {
    type Row = (String, Option<String>, Option<i64>, i64);
    let row: Option<Row> = c.query_row("SELECT seats, result, table_id, games FROM tournament_matches WHERE id = ?1", [f.match_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()?;
    let Some((seats, None, table, games_played)) = row else { return Ok(()) };
    if table != Some(f.table) {
        return Ok(());
    }
    let people: Vec<i64> = json_list(seats);
    let closed = f.outcome.as_ref().is_none_or(|o| o.reason == tx!("game.reason.table_closed"));
    if closed {
        // Closed without a result: a new table is opened.
        c.execute("UPDATE tournament_matches SET table_id = NULL, reason = ?2 WHERE id = ?1", params![f.match_id, tx!("tourney.reason.reopening")])?;
    } else {
        let o = f.outcome.clone().expect("checked");
        let lower = t.kind == "okey101";
        let seat_of = |u: i64| f.seats.iter().position(|s| *s == Some(u));
        let (places, scores): (Vec<u32>, Vec<i64>) = if f.forfeit || o.scores.len() != f.seats.len() {
            // No game (or no scores): the seats that came (or the winners) share the top.
            let top: Vec<usize> = if o.winners.is_empty() && !f.forfeit { (0..f.seats.len()).filter(|s| !f.absent.contains(s)).collect() } else { o.winners.clone() };
            let n_top = people.iter().filter(|u| seat_of(**u).is_some_and(|s| top.contains(&s))).count() as u32;
            // Nobody came: everyone is last (no points), as a double forfeit.
            let last = if n_top == 0 { rules::TABLE as u32 } else { n_top + 1 };
            (people.iter().map(|u| if seat_of(*u).is_some_and(|s| top.contains(&s)) { 1 } else { last }).collect(), vec![0; people.len()])
        } else {
            let all = rules::places_from(&o.scores, f.seats.len(), lower, &f.absent);
            let sign = if lower { -1 } else { 1 };
            (
                people.iter().map(|u| seat_of(*u).map(|s| all[s]).unwrap_or(rules::TABLE as u32)).collect(),
                people.iter().map(|u| seat_of(*u).map(|s| o.scores[s] * sign).unwrap_or(0)).collect(),
            )
        };
        let played = !f.forfeit;
        c.execute(
            "UPDATE tournament_matches SET result = 'done', places = ?2, scores = ?3, reason = ?4, games = ?5, game_id = COALESCE(?6, game_id), ended = ?7 WHERE id = ?1",
            params![f.match_id, json!(places).to_string(), json!(scores).to_string(), o.reason, games_played + played as i64, f.result_id, now_ms()],
        )?;
    }
    changed(app, &c, t.id);
    drop(c);
    run(app, t.id);
    Ok(())
}

/// The next round of a four-player tournament, if there is one (returns true).
fn advance_group(c: &Connection, t: &T, ms: &[M], ps: &[P]) -> bool {
    let next_round = t.round + 1;
    let seeds: Vec<(i64, usize)> = ps.iter().map(|p| (p.user, p.seed.max(1) as usize)).collect();
    let seed = |u: i64| ps.iter().find(|p| p.user == u).map(|p| p.seed).unwrap_or(i64::MAX);
    let current: Vec<&M> = ms.iter().filter(|m| m.round == t.round).collect();
    match t.format {
        Format::Elim => {
            let tables = current.iter().filter(|m| m.result.as_deref() != Some("bye")).count();
            let byes = current.len() - tables;
            if tables <= 1 && byes == 0 {
                return false;
            }
            let mut through: Vec<i64> = Vec::new();
            for m in &current {
                if m.result.as_deref() == Some("bye") {
                    through.extend(m.seats.iter().copied());
                } else if let Some(r) = group_results(std::slice::from_ref(*m)).first() {
                    through.extend(rules::elim_through(r, &seeds, false));
                }
            }
            through.sort_by_key(|u| seed(*u));
            through.dedup();
            if through.len() < 2 {
                return false;
            }
            insert_elim_round(c, t.id, next_round, &through);
            true
        }
        Format::League | Format::Swiss => {
            if next_round > t.rounds {
                return false;
            }
            let results = group_results(ms);
            let active: Vec<&P> = ps.iter().filter(|p| !p.withdrawn).collect();
            if active.len() < 2 {
                return false;
            }
            let gp: Vec<rules::GPlayer> = active
                .iter()
                .map(|p| {
                    let mut met = std::collections::HashMap::new();
                    let mut points = 0;
                    for r in results.iter().filter(|r| !r.bye) {
                        if let Some(i) = r.people.iter().position(|u| *u == p.user) {
                            points += r.points.get(i).copied().unwrap_or(0);
                            for o in r.people.iter().filter(|o| **o != p.user) {
                                *met.entry(*o).or_insert(0) += 1;
                            }
                        }
                    }
                    rules::GPlayer { id: p.user, points, seed: p.seed.max(1) as usize, met }
                })
                .collect();
            for (slot, table) in rules::group_tables(&gp, t.format == Format::Swiss).iter().enumerate() {
                let _ = insert_group(c, t.id, next_round, slot as i64, table, false);
            }
            true
        }
    }
}

/// The round is complete: the next one, or the end. Returns true when a new round began.
fn advance(app: &App, t: T) -> bool {
    let (announce_text, finished) = {
        let c = app.db.lock().unwrap();
        // Two callers (the tick and a request) may both have seen the round complete: only
        // the first moves on.
        match load(&c, t.id) {
            Ok(Some(now)) if now.status == "running" && now.round == t.round => {}
            _ => return false,
        }
        let Ok(ms) = matches(&c, t.id) else { return false };
        let ps = players(&c, t.id).unwrap_or_default();
        let current: Vec<&M> = ms.iter().filter(|m| m.round == t.round).collect();
        let next_round = t.round + 1;
        let more = if group(&t.kind) {
            advance_group(&c, &t, &ms, &ps)
        } else {
            match t.format {
            Format::Elim => {
                let winners: Vec<i64> = current
                    .iter()
                    .filter_map(|m| match m.result.as_deref() {
                        Some("a") | Some("bye") => m.a,
                        Some("b") => m.b,
                        _ => None,
                    })
                    .collect();
                if winners.len() >= 2 {
                    for (slot, pair) in winners.chunks(2).enumerate() {
                        let _ = insert_match(&c, t.id, next_round, slot as i64, pair[0], pair.get(1).copied());
                    }
                    true
                } else {
                    false
                }
            }
            Format::League => ms.iter().any(|m| m.round == next_round),
            Format::Swiss => {
                if next_round > t.rounds {
                    false
                } else {
                    let games = games_of(&ms);
                    let sp: Vec<rules::SwissPlayer> = ps
                        .iter()
                        .filter(|p| !p.withdrawn)
                        .map(|p| rules::SwissPlayer {
                            id: p.user,
                            points: games.iter().map(|g| if g.a == p.user || g.b == Some(p.user) { g.points(p.user, Format::Swiss) } else { 0 }).sum(),
                            seed: p.seed.max(1) as usize,
                            opponents: games.iter().filter_map(|g| g.opponent(p.user)).collect(),
                            had_bye: games.iter().any(|g| g.a == p.user && g.b.is_none()),
                            colour: games.iter().map(|g| if g.b.is_none() { 0 } else if g.a == p.user { 1 } else if g.b == Some(p.user) { -1 } else { 0 }).sum(),
                        })
                        .collect();
                    if sp.len() < 2 {
                        false
                    } else {
                        let (pairs, bye) = rules::swiss_pair(&sp);
                        for (slot, (a, b)) in pairs.iter().enumerate() {
                            let _ = insert_match(&c, t.id, next_round, slot as i64, *a, Some(*b));
                        }
                        if let Some(b) = bye {
                            let _ = insert_match(&c, t.id, next_round, pairs.len() as i64, b, None);
                        }
                        true
                    }
                }
            }
            }
        };
        if more {
            let _ = c.execute("UPDATE tournaments SET round = ?2 WHERE id = ?1", params![t.id, next_round]);
            changed(app, &c, t.id);
            let t2 = T { round: next_round, ..t.clone() };
            (Some(tx!("tourney.announce.round", name = t.name, round = round_name(&t2, next_round))), None)
        } else {
            let seeds: Vec<(i64, usize)> = ps.iter().map(|p| (p.user, p.seed.max(1) as usize)).collect();
            let (order, winner): (Vec<i64>, Option<i64>) = if group(&t.kind) {
                let rows = rules::group_standings(t.format, &seeds, &group_results(&ms));
                let w = rows.first().filter(|r| t.format == Format::Elim || r.points > 0).map(|r| r.id);
                (rows.iter().map(|r| r.id).collect(), w)
            } else {
                let rows = rules::standings(t.format, &seeds, &games_of(&ms));
                // Nobody wins a league or Swiss tournament in which no game gave a point.
                let w = rows.first().filter(|r| t.format == Format::Elim || r.points > 0).map(|r| r.id);
                (rows.iter().map(|r| r.id).collect(), w)
            };
            let _ = c.execute("UPDATE tournaments SET status = 'done', winner = ?2, ended = ?3 WHERE id = ?1", params![t.id, winner, now_ms()]);
            changed(app, &c, t.id);
            let name = |u: i64| ps.iter().find(|p| p.user == u).map(|p| p.name.clone()).unwrap_or_default();
            let podium: Vec<String> = order.iter().take(3).enumerate().map(|(i, r)| format!("{}. {}", i + 1, name(*r))).collect();
            let text = match winner {
                Some(w) => tx!("tourney.announce.winner", name = t.name, winner = name(w), podium = podium.join(" · ")),
                None => tx!("tourney.announce.no_winner", name = t.name),
            };
            (Some(text), winner)
        }
    };
    let began = finished.is_none() && announce_text.as_deref().is_some_and(|x| x.contains("tourney.announce.round"));
    if let Some(w) = finished {
        // The creator must still be allowed to give this role (they may have been demoted,
        // or the role changed, since the tournament was made).
        let allowed = t.prize_role.filter(|role| {
            let c = app.db.lock().unwrap();
            let Some(by) = t.created_by else { return false };
            let Ok(Some(r)) = perms::role(&c, *role) else { return false };
            can_create(app, &c, by).unwrap_or(false) && prize_ok(&c, by, &r).is_ok()
        });
        if let Some(role) = allowed {
            if let Ok(true) = super::roles::grant_from_server(app, w, role) {
                let c = app.db.lock().unwrap();
                let who = db::user_by_id(&c, w).ok().flatten().map(|u| u.username).unwrap_or_default();
                let _ = crate::audit::log(&c, t.created_by.unwrap_or(w), "tourney.prize", Some(&who), json!({"tournament": t.id, "role": role}));
            }
        }
    }
    if let Some(text) = announce_text {
        announce(app, t.channel.as_deref(), t.id, &text);
    }
    began
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates_for_announcements() {
        // 2026-12-21 17:00 UTC is 20:00 in Türkiye.
        assert_eq!(super::chrono_like(1_797_872_400_000), "21.12 20:00");
    }
}
