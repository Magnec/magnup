//! Tournaments (karar 0048 §E), the pure part: brackets, round-robin schedules, Swiss
//! pairings and standings with tie-breaks. Storage, tables and the protocol are in
//! `api_tourney.rs`; docs/TURNUVA.md describes the rules for people.
//!
//! Points are kept in halves: a win (also a bye in Swiss, a forfeit win) is 2, a draw 1.
//!
//! Four-player games (okey, 101 okey; karar 0050 §B) play at tables of four: masa elemesi
//! (the best two of each table go on), puan ligi (tables reshuffled every round, as few
//! repeat table-mates as possible) and İsviçre usulü masalar (players with similar points
//! at one table). Empty seats get computer players. A place at a table brings placement
//! points: 1st 6, 2nd 4, 3rd 2, 4th 0 in halves (3, 2, 1, 0); tied places share them.

use rand::{Rng, SeedableRng};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    /// Single elimination (eleme): byes for the top seeds when the field is not a power of two.
    Elim,
    /// Round robin (lig): everyone plays everyone (twice with `double`).
    League,
    /// Swiss (İsviçre usulü): a fixed number of rounds, opponents with the same score.
    Swiss,
}

impl Format {
    pub fn parse(s: &str) -> Option<Format> {
        match s {
            "elim" => Some(Format::Elim),
            "league" => Some(Format::League),
            "swiss" => Some(Format::Swiss),
            _ => None,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Format::Elim => "elim",
            Format::League => "league",
            Format::Swiss => "swiss",
        }
    }
}

/// A finished (or bye) game between `a` and `b` (b None: a bye for a).
#[derive(Clone, Debug, PartialEq)]
pub struct Game {
    pub round: u32,
    pub a: i64,
    pub b: Option<i64>,
    /// "a", "b", "draw", "bye", "none" (double forfeit).
    pub result: String,
}

impl Game {
    /// Half points for `p` from this game.
    pub fn points(&self, p: i64, format: Format) -> i64 {
        match (self.result.as_str(), p == self.a) {
            ("bye", true) => {
                if format == Format::Swiss {
                    2
                } else {
                    0
                }
            }
            ("a", true) | ("b", false) => 2,
            ("draw", _) => 1,
            _ => 0,
        }
    }
    pub fn opponent(&self, p: i64) -> Option<i64> {
        if p == self.a {
            self.b
        } else if Some(p) == self.b {
            Some(self.a)
        } else {
            None
        }
    }
}

/// Seed order for a bracket of `size` (a power of two): seed 1 and 2 meet only in the
/// final, 1 plays the last seed, and so on.
pub fn seed_order(size: usize) -> Vec<usize> {
    let mut order = vec![1usize];
    while order.len() < size {
        let n = order.len() * 2;
        order = order.iter().flat_map(|s| [*s, n + 1 - *s]).collect();
    }
    order
}

/// The first round of an elimination bracket for players in seed order (best first):
/// pairs (a, b), b None for a bye.
pub fn elim_first_round(seeded: &[i64]) -> Vec<(i64, Option<i64>)> {
    let size = seeded.len().next_power_of_two().max(2);
    let order = seed_order(size);
    order
        .chunks(2)
        .map(|c| {
            let a = seeded.get(c[0] - 1).copied();
            let b = seeded.get(c[1] - 1).copied();
            match (a, b) {
                (Some(a), b) => (a, b),
                (None, Some(b)) => (b, None),
                (None, None) => unreachable!("a bracket slot with two byes"),
            }
        })
        .collect()
}

/// Rounds in an elimination bracket.
pub fn elim_rounds(players: usize) -> u32 {
    players.max(2).next_power_of_two().trailing_zeros()
}

/// A round-robin schedule (circle method): rounds of pairs by index; with an odd count one
/// player rests each round (b None). `double` plays it twice with sides swapped.
pub fn round_robin(n: usize, double: bool) -> Vec<Vec<(usize, Option<usize>)>> {
    let mut ids: Vec<Option<usize>> = (0..n).map(Some).collect();
    if n % 2 == 1 {
        ids.push(None);
    }
    let m = ids.len();
    let mut rounds = Vec::new();
    for r in 0..m.saturating_sub(1) {
        let mut pairs = Vec::new();
        for i in 0..m / 2 {
            let (x, y) = (ids[i], ids[m - 1 - i]);
            // Alternate sides so nobody is always first (white).
            let (x, y) = if (r + i) % 2 == 0 { (x, y) } else { (y, x) };
            match (x, y) {
                (Some(a), Some(b)) => pairs.push((a, Some(b))),
                (Some(a), None) | (None, Some(a)) => pairs.push((a, None)),
                _ => {}
            }
        }
        rounds.push(pairs);
        // Rotate all but the first.
        let last = ids.pop().unwrap();
        ids.insert(1, last);
    }
    if double {
        let back: Vec<Vec<(usize, Option<usize>)>> = rounds.iter().map(|r| r.iter().map(|(a, b)| if let Some(b) = b { (*b, Some(*a)) } else { (*a, None) }).collect()).collect();
        rounds.extend(back);
    }
    rounds
}

/// Rounds a Swiss tournament plays by default: enough to find a clear winner.
pub fn swiss_rounds(players: usize) -> u32 {
    let mut r = 0;
    while (1usize << r) < players {
        r += 1;
    }
    r.clamp(1, players.saturating_sub(1).max(1) as u32)
}

/// A player as the Swiss pairing sees them.
#[derive(Clone, Debug)]
pub struct SwissPlayer {
    pub id: i64,
    /// Half points so far.
    pub points: i64,
    /// 1 is the best seed (rating at registration).
    pub seed: usize,
    pub opponents: HashSet<i64>,
    pub had_bye: bool,
    /// Games as first (white) minus games as second.
    pub colour: i32,
}

/// Pairs the next Swiss round: players sorted by points then seed; within each score
/// group the top half meets the bottom half; nobody meets the same opponent twice when it
/// can be avoided (backtracking), and with an odd count the lowest-ranked player without
/// a bye so far gets one. Returns (pairs with the first player as white, bye).
pub fn swiss_pair(players: &[SwissPlayer]) -> (Vec<(i64, i64)>, Option<i64>) {
    let mut list: Vec<&SwissPlayer> = players.iter().collect();
    list.sort_by(|a, b| b.points.cmp(&a.points).then(a.seed.cmp(&b.seed)));
    let mut bye = None;
    if list.len() % 2 == 1 {
        let pos = list.iter().rposition(|p| !p.had_bye).unwrap_or(list.len() - 1);
        bye = Some(list.remove(pos).id);
    }
    // Preferred order of opponents for each player: same score group, the player half a
    // group below first (Dutch system), then by closeness in the ranking.
    let n = list.len();
    let mut prefs: Vec<Vec<usize>> = Vec::with_capacity(n);
    for i in 0..n {
        let group: Vec<usize> = (0..n).filter(|j| list[*j].points == list[i].points).collect();
        let pos = group.iter().position(|j| *j == i).unwrap();
        let half = group.len() / 2;
        let ideal = if pos < half { group.get(pos + half).copied() } else { group.get(pos - half).copied() };
        let mut order: Vec<usize> = (0..n).filter(|j| *j != i).collect();
        order.sort_by_key(|j| {
            let same = list[*j].points == list[i].points;
            let d = (list[*j].points - list[i].points).abs();
            (Some(*j) != ideal, !same, d, (*j as i64 - i as i64).abs())
        });
        prefs.push(order);
    }
    let mut partner = vec![usize::MAX; n];
    let mut budget = 200_000u32;
    let ok = pair_from(&list, &prefs, &mut partner, true, &mut budget) || {
        partner = vec![usize::MAX; n];
        let mut budget = 200_000u32;
        // No pairing avoids every rematch: allow them.
        pair_from(&list, &prefs, &mut partner, false, &mut budget)
    };
    debug_assert!(ok);
    let mut pairs = Vec::new();
    for i in 0..n {
        let j = partner[i];
        if j == usize::MAX || j < i {
            continue;
        }
        let (a, b) = (list[i], list[j]);
        // The one who has been white less often is white; ties: the higher ranked.
        if b.colour < a.colour {
            pairs.push((b.id, a.id));
        } else {
            pairs.push((a.id, b.id));
        }
    }
    (pairs, bye)
}

fn pair_from(list: &[&SwissPlayer], prefs: &[Vec<usize>], partner: &mut [usize], strict: bool, budget: &mut u32) -> bool {
    let Some(i) = partner.iter().position(|p| *p == usize::MAX) else { return true };
    if *budget == 0 {
        return false;
    }
    *budget -= 1;
    for &j in &prefs[i] {
        if partner[j] != usize::MAX || (strict && list[i].opponents.contains(&list[j].id)) {
            continue;
        }
        partner[i] = j;
        partner[j] = i;
        if pair_from(list, prefs, partner, strict, budget) {
            return true;
        }
        partner[i] = usize::MAX;
        partner[j] = usize::MAX;
    }
    false
}

/// A line of the standings.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: i64,
    pub points: i64,
    pub played: u32,
    pub won: u32,
    pub drawn: u32,
    pub lost: u32,
    /// Buchholz (sum of opponents' points) and Sonneborn-Berger, in halves.
    pub buchholz: i64,
    pub sb: i64,
    /// Elimination: the last round reached.
    pub reached: u32,
    pub seed: usize,
}

/// Standings: points, then (Swiss) Buchholz, Sonneborn-Berger, wins, seed; (league)
/// Sonneborn-Berger, wins, seed; (elimination) the round reached, then seed.
pub fn standings(format: Format, seeds: &[(i64, usize)], games: &[Game]) -> Vec<Row> {
    let mut rows: HashMap<i64, Row> = seeds.iter().map(|(id, seed)| (*id, Row { id: *id, points: 0, played: 0, won: 0, drawn: 0, lost: 0, buchholz: 0, sb: 0, reached: 0, seed: *seed })).collect();
    for g in games {
        for p in [Some(g.a), g.b].into_iter().flatten() {
            let pts = g.points(p, format);
            let Some(r) = rows.get_mut(&p) else { continue };
            r.points += pts;
            r.reached = r.reached.max(g.round);
            if g.b.is_none() {
                continue;
            }
            r.played += 1;
            match pts {
                2 => r.won += 1,
                1 => r.drawn += 1,
                _ => r.lost += 1,
            }
        }
    }
    let points: HashMap<i64, i64> = rows.iter().map(|(k, v)| (*k, v.points)).collect();
    for g in games {
        let Some(b) = g.b else { continue };
        for (p, o) in [(g.a, b), (b, g.a)] {
            let op = points.get(&o).copied().unwrap_or(0);
            let mine = g.points(p, format);
            if let Some(r) = rows.get_mut(&p) {
                r.buchholz += op;
                r.sb += match mine {
                    2 => op,
                    1 => op / 2,
                    _ => 0,
                };
            }
        }
    }
    // Elimination: everyone starts in round 1; a winner (or a bye) goes on to the next.
    if format == Format::Elim {
        for r in rows.values_mut() {
            r.reached = r.reached.max(1);
        }
        for g in games {
            let w = match g.result.as_str() {
                "a" | "bye" => Some(g.a),
                "b" => g.b,
                _ => None,
            };
            if let Some(r) = w.and_then(|w| rows.get_mut(&w)) {
                r.reached = r.reached.max(g.round + 1);
            }
        }
    }
    let mut v: Vec<Row> = rows.into_values().collect();
    v.sort_by(|a, b| match format {
        Format::Elim => b.reached.cmp(&a.reached).then(b.won.cmp(&a.won)).then(a.seed.cmp(&b.seed)),
        Format::League => b.points.cmp(&a.points).then(b.sb.cmp(&a.sb)).then(b.won.cmp(&a.won)).then(a.seed.cmp(&b.seed)),
        Format::Swiss => b.points.cmp(&a.points).then(b.buchholz.cmp(&a.buchholz)).then(b.sb.cmp(&a.sb)).then(b.won.cmp(&a.won)).then(a.seed.cmp(&b.seed)),
    });
    v
}

// ------------------------------------------------------------------ four-player tables

/// Seats at one table.
pub const TABLE: usize = 4;
/// Placement points in halves by place (1st…4th).
pub const PLACE_POINTS: [i64; TABLE] = [6, 4, 2, 0];

/// Table sizes for `n` players: as few tables as possible, sizes as even as possible,
/// the larger ones first (the rest of the seats get computer players).
pub fn table_sizes(n: usize) -> Vec<usize> {
    if n == 0 {
        return vec![];
    }
    let k = n.div_ceil(TABLE);
    (0..k).map(|i| n / k + usize::from(i < n % k)).collect()
}

/// One round of masa elemesi for players in seed order (best first): who goes through
/// without playing (byes) and the tables. Four or fewer play the final at one table. A
/// table has three or four people; only five players cannot be split so, and then the
/// first seed gets a bye. Seeds are dealt round the tables like a snake, so each table
/// is about as strong as the others.
pub fn group_elim_round(seeded: &[i64]) -> (Vec<i64>, Vec<Vec<i64>>) {
    if seeded.len() <= TABLE {
        return (vec![], if seeded.is_empty() { vec![] } else { vec![seeded.to_vec()] });
    }
    let byes = usize::from(seeded.len() == 5);
    let rest = &seeded[byes..];
    let sizes = table_sizes(rest.len());
    (seeded[..byes].to_vec(), snake(rest, &sizes))
}

/// How many go on from a round of masa elemesi with `n` players.
pub fn group_elim_next(n: usize) -> usize {
    if n <= TABLE {
        return 1;
    }
    let byes = usize::from(n == 5);
    byes + 2 * table_sizes(n - byes).len()
}

/// Rounds of masa elemesi for `n` players (the last is the final table).
pub fn group_elim_rounds(n: usize) -> u32 {
    let mut n = n.max(2);
    let mut r = 1;
    while n > TABLE {
        n = group_elim_next(n);
        r += 1;
    }
    r
}

/// Deals players (in order) to tables of the given sizes: 1→A, 2→B, 3→C, 4→C, 5→B…
fn snake(order: &[i64], sizes: &[usize]) -> Vec<Vec<i64>> {
    let k = sizes.len();
    let mut tables: Vec<Vec<i64>> = vec![Vec::new(); k];
    let mut i = 0usize;
    let mut forward = true;
    for p in order {
        // Skip full tables.
        let mut guard = 0;
        while tables[i].len() >= sizes[i] && guard < 2 * k {
            step(&mut i, &mut forward, k);
            guard += 1;
        }
        tables[i].push(*p);
        step(&mut i, &mut forward, k);
    }
    tables
}

fn step(i: &mut usize, forward: &mut bool, k: usize) {
    if k == 1 {
        return;
    }
    if *forward {
        if *i + 1 == k {
            *forward = false;
        } else {
            *i += 1;
        }
    } else if *i == 0 {
        *forward = true;
    } else {
        *i -= 1;
    }
}

/// A player as the seating of puan ligi and İsviçre usulü sees them.
#[derive(Clone, Debug, Default)]
pub struct GPlayer {
    pub id: i64,
    /// Placement points so far (halves).
    pub points: i64,
    /// 1 is the best seed.
    pub seed: usize,
    /// How many times they sat at a table with each other player.
    pub met: HashMap<i64, u32>,
}

/// Seats one round. `by_score` (İsviçre usulü): players sorted by points sit with those
/// nearest in the ranking; otherwise (puan ligi) tables start balanced by seed. Then
/// players are swapped between tables while that lowers the cost: a repeat table-mate
/// costs far more than any score difference, so repeats happen only when they cannot be
/// avoided.
pub fn group_tables(players: &[GPlayer], by_score: bool) -> Vec<Vec<i64>> {
    let mut order: Vec<&GPlayer> = players.iter().collect();
    if by_score {
        order.sort_by(|a, b| b.points.cmp(&a.points).then(a.seed.cmp(&b.seed)));
    } else {
        order.sort_by_key(|p| p.seed);
    }
    let sizes = table_sizes(order.len());
    let ids: Vec<i64> = order.iter().map(|p| p.id).collect();
    let tables: Vec<Vec<i64>> = if by_score {
        let mut out = Vec::new();
        let mut at = 0;
        for sz in &sizes {
            out.push(ids[at..at + sz].to_vec());
            at += sz;
        }
        out
    } else {
        snake(&ids, &sizes)
    };
    let idx: HashMap<i64, usize> = players.iter().enumerate().map(|(i, p)| (p.id, i)).collect();
    let n = players.len();
    // Pair costs, computed once: a repeat costs far more than any score difference.
    let rank: HashMap<i64, i64> = ids.iter().enumerate().map(|(i, id)| (*id, i as i64)).collect();
    let mut pair = vec![0i64; n * n];
    for a in players {
        for b in players {
            if a.id == b.id {
                continue;
            }
            let m = a.met.get(&b.id).copied().unwrap_or(0) as i64;
            let mut c = m * m * 1_000_000;
            if by_score {
                c += (a.points - b.points).abs() * 100 + (rank[&a.id] - rank[&b.id]).abs();
            }
            pair[idx[&a.id] * n + idx[&b.id]] = c;
        }
    }
    let mut t: Vec<Vec<usize>> = tables.iter().map(|x| x.iter().map(|id| idx[id]).collect()).collect();
    // Cost of `who` sitting at table `x` (without `skip`).
    let at = |t: &[usize], who: usize, skip: usize| -> i64 { t.iter().filter(|o| **o != skip && **o != who).map(|o| pair[who * n + o]).sum() };
    let total = |t: &[Vec<usize>]| -> i64 { t.iter().map(|x| x.iter().map(|a| at(x, *a, usize::MAX)).sum::<i64>() / 2).sum() };
    let mut budget: i64 = 3_000_000;
    let climb = |t: &mut Vec<Vec<usize>>, budget: &mut i64| loop {
        let mut best: Option<(i64, usize, usize, usize, usize)> = None;
        for x in 0..t.len() {
            for y in x + 1..t.len() {
                for i in 0..t[x].len() {
                    for j in 0..t[y].len() {
                        *budget -= 8;
                        let (a, b) = (t[x][i], t[y][j]);
                        let d = at(&t[x], b, a) + at(&t[y], a, b) - at(&t[x], a, usize::MAX) - at(&t[y], b, usize::MAX);
                        if d < 0 && best.is_none_or(|v| d < v.0) {
                            best = Some((d, x, i, y, j));
                        }
                    }
                }
            }
        }
        let Some((_, x, i, y, j)) = best else { break };
        let v = t[x][i];
        t[x][i] = t[y][j];
        t[y][j] = v;
        if *budget <= 0 {
            break;
        }
    };
    climb(&mut t, &mut budget);
    let mut best_t = t.clone();
    let mut best_cost = total(&t);
    // Still repeats: shake (deterministically) and climb again while time allows.
    let mut rng = rand::rngs::StdRng::seed_from_u64(n as u64 * 7919 + best_cost as u64 % 1000);
    let mut tries = 0;
    while best_cost >= 1_000_000 && budget > 0 && tries < 60 && t.len() > 1 {
        tries += 1;
        t = best_t.clone();
        for _ in 0..(n / 2).max(2) {
            let x = rng.random_range(0..t.len());
            let y = rng.random_range(0..t.len());
            if x == y {
                continue;
            }
            let i = rng.random_range(0..t[x].len());
            let j = rng.random_range(0..t[y].len());
            let v = t[x][i];
            t[x][i] = t[y][j];
            t[y][j] = v;
        }
        climb(&mut t, &mut budget);
        let c = total(&t);
        if c < best_cost {
            best_cost = c;
            best_t = t.clone();
        }
    }
    let mut tables: Vec<Vec<i64>> = best_t.iter().map(|x| x.iter().map(|i| players[*i].id).collect()).collect();
    if by_score {
        for t in tables.iter_mut() {
            t.sort_by_key(|id| rank[id]);
        }
    }
    tables
}

/// Places at a table (1 = best; tied seats share a place) from the game's scores.
/// `lower_better`: 101 okey counts penalty points. Seats in `absent` (did not come,
/// withdrew) come last whatever they scored. Without scores everyone present shares 1st.
pub fn places_from(scores: &[i64], seats: usize, lower_better: bool, absent: &[usize]) -> Vec<u32> {
    let key = |s: usize| -> (bool, i64) {
        let v = scores.get(s).copied().unwrap_or(0);
        (absent.contains(&s), if lower_better { v } else { -v })
    };
    (0..seats).map(|s| 1 + (0..seats).filter(|o| key(*o) < key(s)).count() as u32).collect()
}

/// Placement points (halves) for each seat; tied places share the points of the places
/// they cover.
pub fn place_points(places: &[u32]) -> Vec<i64> {
    places
        .iter()
        .map(|p| {
            let tied = places.iter().filter(|q| *q == p).count();
            let from = (*p as usize - 1).min(TABLE);
            let sum: i64 = (from..from + tied).map(|i| PLACE_POINTS.get(i).copied().unwrap_or(0)).sum();
            sum / tied as i64
        })
        .collect()
}

/// A finished four-player match as the standings see it: the people at the table, with
/// their place, placement points and game score (higher is better: 101 okey's penalty
/// points are turned round). `bye`: went through without playing (masa elemesi).
#[derive(Clone, Debug, PartialEq)]
pub struct GResult {
    pub round: u32,
    pub people: Vec<i64>,
    pub places: Vec<u32>,
    pub points: Vec<i64>,
    pub scores: Vec<i64>,
    pub bye: bool,
}

/// A line of the four-player standings.
#[derive(Clone, Debug, PartialEq)]
pub struct GRow {
    pub id: i64,
    pub points: i64,
    pub played: u32,
    pub firsts: u32,
    pub score: i64,
    /// Sum of the points of everyone they sat with (İsviçre usulü).
    pub buchholz: i64,
    /// Masa elemesi: the last round reached and the place in it.
    pub reached: u32,
    pub last_place: u32,
    pub seed: usize,
}

/// Four-player standings. Masa elemesi: the round reached, the place at that table, the
/// game score, seed. Puan ligi: placement points, firsts, game score, seed. İsviçre usulü:
/// placement points, Buchholz, game score, seed.
pub fn group_standings(format: Format, seeds: &[(i64, usize)], results: &[GResult]) -> Vec<GRow> {
    let mut rows: HashMap<i64, GRow> =
        seeds.iter().map(|(id, seed)| (*id, GRow { id: *id, points: 0, played: 0, firsts: 0, score: 0, buchholz: 0, reached: 1, last_place: 0, seed: *seed })).collect();
    let mut sorted: Vec<&GResult> = results.iter().collect();
    sorted.sort_by_key(|r| r.round);
    for r in &sorted {
        for (i, p) in r.people.iter().enumerate() {
            let Some(row) = rows.get_mut(p) else { continue };
            if r.bye {
                row.reached = row.reached.max(r.round + 1);
                row.last_place = 0;
                continue;
            }
            row.reached = row.reached.max(r.round);
            row.played += 1;
            row.points += r.points.get(i).copied().unwrap_or(0);
            row.score += r.scores.get(i).copied().unwrap_or(0);
            let place = r.places.get(i).copied().unwrap_or(TABLE as u32);
            row.last_place = place;
            if place == 1 {
                row.firsts += 1;
            }
        }
    }
    // Masa elemesi: the two best people of a table (place, then seed) go on; at the final
    // table only the winner "goes on" (becomes the champion).
    if format == Format::Elim {
        for r in &sorted {
            if r.bye {
                continue;
            }
            for p in elim_through(r, seeds, is_final(results, r.round)) {
                if let Some(row) = rows.get_mut(&p) {
                    row.reached = row.reached.max(r.round + 1);
                }
            }
        }
    }
    let points: HashMap<i64, i64> = rows.iter().map(|(k, v)| (*k, v.points)).collect();
    for r in results.iter().filter(|r| !r.bye) {
        for p in &r.people {
            let mates: i64 = r.people.iter().filter(|o| *o != p).map(|o| points.get(o).copied().unwrap_or(0)).sum();
            if let Some(row) = rows.get_mut(p) {
                row.buchholz += mates;
            }
        }
    }
    let mut v: Vec<GRow> = rows.into_values().collect();
    v.sort_by(|a, b| match format {
        Format::Elim => b.reached.cmp(&a.reached).then(a.last_place.cmp(&b.last_place)).then(b.score.cmp(&a.score)).then(a.seed.cmp(&b.seed)),
        Format::League => b.points.cmp(&a.points).then(b.firsts.cmp(&a.firsts)).then(b.score.cmp(&a.score)).then(a.seed.cmp(&b.seed)),
        Format::Swiss => b.points.cmp(&a.points).then(b.buchholz.cmp(&a.buchholz)).then(b.score.cmp(&a.score)).then(a.seed.cmp(&b.seed)),
    });
    v
}

/// Is this round of masa elemesi the final table (one table, nobody waiting with a bye)?
pub fn is_final(results: &[GResult], round: u32) -> bool {
    let this: Vec<&GResult> = results.iter().filter(|r| r.round == round).collect();
    this.len() == 1 && !this[0].bye
}

/// The people who go on from a masa elemesi table: the best two by place, then seed;
/// at the final table (`final_table`) only its winner.
pub fn elim_through(r: &GResult, seeds: &[(i64, usize)], final_table: bool) -> Vec<i64> {
    let seed = |p: i64| seeds.iter().find(|s| s.0 == p).map(|s| s.1).unwrap_or(usize::MAX);
    let mut order: Vec<(u32, usize, i64)> = r.people.iter().enumerate().map(|(i, p)| (r.places.get(i).copied().unwrap_or(9), seed(*p), *p)).collect();
    order.sort();
    order.into_iter().take(if final_table { 1 } else { 2 }).map(|x| x.2).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brackets_put_byes_on_top_seeds() {
        assert_eq!(seed_order(8), vec![1, 8, 4, 5, 2, 7, 3, 6]);
        let r = elim_first_round(&[10, 20, 30, 40, 50]);
        // Eight slots: seeds 1, 2, 3 get byes; 4 plays 5.
        assert_eq!(r, vec![(10, None), (40, Some(50)), (20, None), (30, None)]);
        assert_eq!(elim_rounds(5), 3);
        assert_eq!(elim_rounds(2), 1);
        assert_eq!(elim_first_round(&[1, 2]), vec![(1, Some(2))]);
    }

    #[test]
    fn round_robin_everyone_meets_everyone_once() {
        for n in 2..=9 {
            let rounds = round_robin(n, false);
            let mut met = HashSet::new();
            for r in &rounds {
                let mut seen = HashSet::new();
                for (a, b) in r {
                    assert!(seen.insert(*a));
                    if let Some(b) = b {
                        assert!(seen.insert(*b));
                        assert!(met.insert((*a.min(b), *a.max(b))), "{n}: {a}-{b} twice");
                    }
                }
                assert_eq!(seen.len(), n, "everyone is in every round (or rests)");
            }
            assert_eq!(met.len(), n * (n - 1) / 2);
            assert_eq!(rounds.len(), if n % 2 == 0 { n - 1 } else { n });
        }
        assert_eq!(round_robin(4, true).len(), 6);
    }

    fn sp(id: i64, points: i64, seed: usize, opp: &[i64]) -> SwissPlayer {
        SwissPlayer { id, points, seed, opponents: opp.iter().copied().collect(), had_bye: false, colour: 0 }
    }

    #[test]
    fn swiss_pairs_by_score_without_rematches() {
        // Round one: 1–5, 2–6, 3–7, 4–8 (top half against bottom half); 9 gets the bye.
        let ps: Vec<SwissPlayer> = (1..=9).map(|i| sp(i, 0, i as usize, &[])).collect();
        let (pairs, bye) = swiss_pair(&ps);
        assert_eq!(bye, Some(9));
        assert_eq!(pairs, vec![(1, 5), (2, 6), (3, 7), (4, 8)]);
        // Round two: winners meet winners; 1 and 2 already met? No: 1–2 is fine. But 1 met
        // 5, so 1 does not get 5 again.
        let ps = vec![sp(1, 2, 1, &[5]), sp(2, 2, 2, &[6]), sp(5, 0, 5, &[1]), sp(6, 0, 6, &[2])];
        let (pairs, _) = swiss_pair(&ps);
        assert!(pairs.contains(&(1, 2)) || pairs.contains(&(2, 1)));
        assert!(pairs.iter().all(|(a, b)| !(a.min(b) == &1 && a.max(b) == &5)));
        // A forced situation: only rematches are left; still pairs everyone.
        let ps = vec![sp(1, 2, 1, &[2]), sp(2, 2, 2, &[1])];
        assert_eq!(swiss_pair(&ps).0.len(), 1);
        // The bye goes to the lowest ranked player who has not had one.
        let mut ps: Vec<SwissPlayer> = (1..=3).map(|i| sp(i, 0, i as usize, &[])).collect();
        ps[2].had_bye = true;
        assert_eq!(swiss_pair(&ps).1, Some(2));
        assert_eq!(swiss_rounds(8), 3);
        assert_eq!(swiss_rounds(5), 3);
        assert_eq!(swiss_rounds(2), 1);
    }

    #[test]
    fn standings_and_tie_breaks() {
        let g = |round, a, b: Option<i64>, r: &str| Game { round, a, b, result: r.into() };
        // Swiss: 1 beats 2, 3 beats 4; round 2: 1 draws 3, 2 beats 4.
        let games = vec![g(1, 1, Some(2), "a"), g(1, 3, Some(4), "a"), g(2, 1, Some(3), "draw"), g(2, 4, Some(2), "b")];
        let seeds = [(1, 1), (2, 2), (3, 3), (4, 4)];
        let s = standings(Format::Swiss, &seeds, &games);
        assert_eq!(s.iter().map(|r| r.id).collect::<Vec<_>>(), vec![1, 3, 2, 4]);
        assert_eq!((s[0].points, s[1].points), (3, 3));
        // 1's opponents: 2 (2 pts) and 3 (3) = 5; 3's: 4 (0) and 1 (3) = 3.
        assert_eq!((s[0].buchholz, s[1].buchholz), (5, 3));
        // A Swiss bye is a win's points; a league rest is nothing.
        let bye = vec![g(1, 5, None, "bye")];
        assert_eq!(standings(Format::Swiss, &[(5, 1)], &bye)[0].points, 2);
        assert_eq!(standings(Format::League, &[(5, 1)], &bye)[0].points, 0);
        // Elimination: the final's winner is first, the loser second.
        let el = vec![g(1, 1, Some(4), "a"), g(1, 2, Some(3), "b"), g(2, 1, Some(3), "b")];
        let s = standings(Format::Elim, &seeds, &el);
        assert_eq!(s.iter().map(|r| r.id).collect::<Vec<_>>(), vec![3, 1, 2, 4]);
        assert_eq!(s.iter().map(|r| r.reached).collect::<Vec<_>>(), vec![3, 2, 1, 1]);
        // Mid-way: a bye and a winner are through to round 2, the rest still in round 1.
        let mid = vec![g(1, 1, None, "bye"), g(1, 2, Some(3), "a")];
        let s = standings(Format::Elim, &[(1, 1), (2, 2), (3, 3), (4, 4)], &mid);
        assert_eq!(s.iter().map(|r| (r.id, r.reached)).collect::<Vec<_>>(), vec![(2, 2), (1, 2), (3, 1), (4, 1)]);
    }

    #[test]
    fn table_sizes_and_elimination_tables() {
        assert_eq!(table_sizes(4), vec![4]);
        assert_eq!(table_sizes(5), vec![3, 2]);
        assert_eq!(table_sizes(6), vec![3, 3]);
        assert_eq!(table_sizes(9), vec![3, 3, 3]);
        assert_eq!(table_sizes(13), vec![4, 3, 3, 3]);
        assert_eq!(table_sizes(16), vec![4, 4, 4, 4]);
        // Four or fewer: one final table.
        assert_eq!(group_elim_round(&[1, 2, 3]), (vec![], vec![vec![1, 2, 3]]));
        // Five: the first seed waits, four play.
        assert_eq!(group_elim_round(&[1, 2, 3, 4, 5]), (vec![1], vec![vec![2, 3, 4, 5]]));
        // Eight: two balanced tables (1 4 5 8 and 2 3 6 7), no byes.
        let (byes, t) = group_elim_round(&[1, 2, 3, 4, 5, 6, 7, 8]);
        assert!(byes.is_empty());
        assert_eq!(t, vec![vec![1, 4, 5, 8], vec![2, 3, 6, 7]]);
        // Every table has three or four people, for every field size.
        for n in 5..=64 {
            let ids: Vec<i64> = (1..=n as i64).collect();
            let (byes, t) = group_elim_round(&ids);
            assert!(t.iter().all(|x| (3..=4).contains(&x.len())), "{n}: {t:?}");
            assert_eq!(byes.len() + t.iter().map(Vec::len).sum::<usize>(), n);
            assert_eq!(group_elim_next(n), byes.len() + 2 * t.len());
        }
        assert_eq!(group_elim_rounds(4), 1);
        assert_eq!(group_elim_rounds(5), 2); // 5 → 3 (final)
        assert_eq!(group_elim_rounds(8), 2);
        assert_eq!(group_elim_rounds(16), 3); // 16 → 8 → 4
        assert_eq!(group_elim_rounds(2), 1);
    }

    fn gp(id: i64, points: i64, met: &[(i64, u32)]) -> GPlayer {
        GPlayer { id, points, seed: id as usize, met: met.iter().copied().collect() }
    }

    /// Plays `rounds` rounds of seating, counting table-mates.
    fn league(n: i64, rounds: usize, by_score: bool) -> (Vec<Vec<Vec<i64>>>, u32) {
        let mut ps: Vec<GPlayer> = (1..=n).map(|i| gp(i, 0, &[])).collect();
        let mut all = vec![];
        let mut worst = 0;
        for r in 0..rounds {
            let t = group_tables(&ps, by_score);
            assert_eq!(t.iter().map(Vec::len).sum::<usize>(), n as usize);
            for table in &t {
                for a in table {
                    for b in table {
                        if a != b {
                            let p = ps.iter_mut().find(|p| p.id == *a).unwrap();
                            let m = p.met.entry(*b).or_insert(0);
                            *m += 1;
                            worst = worst.max(*m);
                        }
                    }
                }
                // Fake results: the first listed wins.
                for (i, a) in table.iter().enumerate() {
                    ps.iter_mut().find(|p| p.id == *a).unwrap().points += PLACE_POINTS[i.min(3)] + r as i64 % 2;
                }
            }
            all.push(t);
        }
        (all, worst)
    }

    #[test]
    fn league_tables_avoid_repeat_table_mates() {
        // 16 players, 5 rounds: a perfect schedule exists (an affine plane), and at least
        // in the first rounds nobody meets anyone twice.
        let (_, worst) = league(16, 3, false);
        assert_eq!(worst, 1, "16 players, 3 rounds: no repeats");
        let (_, worst) = league(20, 3, false);
        assert_eq!(worst, 1, "20 players, 3 rounds: no repeats");
        // 12 players at three tables: a table of four takes two people from one earlier
        // table (only three tables), so one repeat per table is unavoidable, never more.
        let (_, worst) = league(12, 3, false);
        assert_eq!(worst, 2);
        // 8 players: two tables of four; after round one each table splits evenly.
        let (rounds, _) = league(8, 2, false);
        for t in &rounds[1] {
            let from_a = t.iter().filter(|p| rounds[0][0].contains(p)).count();
            assert_eq!(from_a, 2, "{rounds:?}");
        }
        // Four players can only sit together: repeats are allowed then.
        let (_, worst) = league(4, 3, false);
        assert_eq!(worst, 3);
        // Large fields stay quick (the seating runs in the games tick).
        let t0 = std::time::Instant::now();
        let _ = league(64, 6, false);
        let _ = league(64, 6, true);
        assert!(t0.elapsed().as_secs() < 20, "{:?}", t0.elapsed());
        // Odd fields: 7 players → tables of 4 and 3.
        let (rounds, _) = league(7, 2, false);
        assert_eq!(rounds[0].iter().map(Vec::len).collect::<Vec<_>>(), vec![4, 3]);
    }

    #[test]
    fn swiss_tables_seat_similar_scores_without_repeats() {
        // Round one: by seed, top four together.
        let ps: Vec<GPlayer> = (1..=8).map(|i| gp(i, 0, &[])).collect();
        assert_eq!(group_tables(&ps, true), vec![vec![1, 2, 3, 4], vec![5, 6, 7, 8]]);
        // Round two: the two winners and two runners-up sit together; nobody repeats a
        // table-mate when it can be avoided.
        let met_a: Vec<(i64, u32)> = [1, 2, 3, 4].iter().map(|x| (*x, 1)).collect();
        let met_b: Vec<(i64, u32)> = [5, 6, 7, 8].iter().map(|x| (*x, 1)).collect();
        let ps = vec![gp(1, 6, &met_a), gp(2, 4, &met_a), gp(3, 2, &met_a), gp(4, 0, &met_a), gp(5, 6, &met_b), gp(6, 4, &met_b), gp(7, 2, &met_b), gp(8, 0, &met_b)];
        let t = group_tables(&ps, true);
        assert_eq!(t, vec![vec![1, 5, 2, 6], vec![3, 7, 4, 8]]);
        // Over several rounds of 16 players: no repeats in three rounds.
        let (_, worst) = league(16, 3, true);
        assert_eq!(worst, 1);
    }

    #[test]
    fn places_points_and_group_standings() {
        // 101 okey: lower is better; seat 3 did not come and is last whatever it scored.
        assert_eq!(places_from(&[120, -101, 40, -500], 4, true, &[3]), vec![3, 1, 2, 4]);
        // Okey: higher is better; ties share a place.
        assert_eq!(places_from(&[2, 0, 0, 1], 4, false, &[]), vec![1, 3, 3, 2]);
        assert_eq!(places_from(&[], 4, false, &[2, 3]), vec![1, 1, 3, 3]);
        assert_eq!(place_points(&[1, 2, 3, 4]), vec![6, 4, 2, 0]);
        assert_eq!(place_points(&[1, 3, 3, 2]), vec![6, 1, 1, 4]);
        assert_eq!(place_points(&[1, 1, 1, 1]), vec![3, 3, 3, 3]);
        assert_eq!(place_points(&[1, 2, 2, 2]), vec![6, 2, 2, 2]);
        let seeds: Vec<(i64, usize)> = (1..=8).map(|i| (i, i as usize)).collect();
        let res = |round, people: &[i64], places: &[u32], scores: &[i64]| GResult { round, people: people.to_vec(), places: places.to_vec(), points: place_points(places), scores: scores.to_vec(), bye: false };
        // League: two rounds.
        let rs = vec![
            res(1, &[1, 2, 3, 4], &[2, 1, 3, 4], &[10, 20, 0, -5]),
            res(1, &[5, 6, 7, 8], &[1, 2, 3, 4], &[9, 5, 1, 0]),
            res(2, &[1, 5, 2, 6], &[1, 2, 3, 4], &[8, 7, 0, 0]),
            res(2, &[3, 7, 4, 8], &[4, 3, 2, 1], &[0, 0, 0, 3]),
        ];
        let s = group_standings(Format::League, &seeds, &rs);
        // 1: 4+6 = 10; 5: 6+4 = 10, both one first; score 18 vs 16 → 1 first.
        assert_eq!((s[0].id, s[0].points, s[1].id, s[1].points), (1, 10, 5, 10));
        assert_eq!(s[0].firsts, 1);
        // Masa elemesi: round 1 two tables, final with the four who went through.
        let rs = vec![
            res(1, &[1, 4, 5, 8], &[3, 1, 2, 4], &[0, 3, 1, 0]),
            res(1, &[2, 3, 6, 7], &[1, 1, 3, 4], &[2, 2, 0, 0]),
            res(2, &[4, 5, 2, 3], &[2, 4, 1, 3], &[1, 0, 4, 0]),
        ];
        assert_eq!(elim_through(&rs[0], &seeds, false), vec![4, 5]);
        // A tie for first: both go on.
        assert_eq!(elim_through(&rs[1], &seeds, false), vec![2, 3]);
        assert!(!is_final(&rs, 1) && is_final(&rs, 2));
        let s = group_standings(Format::Elim, &seeds, &rs);
        assert_eq!(s.iter().take(4).map(|r| r.id).collect::<Vec<_>>(), vec![2, 4, 3, 5]);
        // Only the final table's winner is the champion; a tie at the top goes to the seed.
        assert_eq!(s.iter().take(4).map(|r| r.reached).collect::<Vec<_>>(), vec![3, 2, 2, 2]);
        let tie = vec![res(1, &[3, 4, 5, 6], &[2, 2, 1, 4], &[0, 0, 0, 0])];
        let s2 = group_standings(Format::Elim, &seeds, &tie);
        assert_eq!((s2[0].id, s2[0].reached), (5, 2));
        let tie = [res(1, &[3, 4, 5, 6], &[1, 1, 3, 4], &[0, 0, 0, 0])];
        assert_eq!(elim_through(&tie[0], &seeds, true), vec![3]);
        // Then the ones out in round 1, by their place there.
        assert_eq!(s.iter().skip(4).map(|r| r.id).collect::<Vec<_>>(), vec![1, 6, 7, 8]);
        // A bye goes on without points.
        let rs = vec![GResult { round: 1, people: vec![1], places: vec![], points: vec![], scores: vec![], bye: true }];
        let s = group_standings(Format::Elim, &[(1, 1), (2, 2)], &rs);
        assert_eq!((s[0].id, s[0].reached, s[0].points), (1, 2, 0));
    }
}
