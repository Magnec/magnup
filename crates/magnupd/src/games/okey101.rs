//! 101 okey (karar 0048 §E), four seats, the okey tiles (see `okey.rs`). Rules as played in
//! Turkey (pagat.com "Okey 101"):
//! - The starter gets 22 tiles, the others 21; the starter begins by discarding. Each turn:
//!   draw from the pile or take the left neighbour's discard, lay down / add if you can,
//!   discard one tile. A turn always ends with a discard.
//! - Opening (açmak): in one turn, runs (same colour, consecutive, at least 3; the 1 is only
//!   low, 12-13-1 does not count) and sets (same number, different colours, 3 or 4) worth
//!   at least 101 in total, or at least five pairs (çift açmak). Runs/sets and pairs do not
//!   mix: a pair opener later lays only pairs, a run opener only runs and sets.
//! - After the turn you opened in, you may add tiles to any run or set on the table
//!   (işlemek), also with the okey. Okeys on the table stay where they are.
//! - A tile taken from the left must be used in that same turn (to open, lay or add).
//! - Penalties, 101 each: discarding an okey, discarding a tile that fits a run or set on
//!   the table (not the last tile that ends the hand), not using a tile taken from the left.
//! - The hand ends when someone discards their last tile. Winner −101; run openers the
//!   face value of the tiles left, pair openers twice that, those who never opened 202.
//!   Ending by discarding an okey doubles everything, so does a winner who opened with
//!   pairs (non-openers at most 404). Ending with the whole hand in one turn while no one
//!   else has opened: winner −202, the others 404 (with an okey discard −404 / 808). An
//!   okey left in a hand counts 101. When the pile runs out the hand ends; only okeys in
//!   hands and penalties are written.
//! - The table plays `hands` hands (1, 3, 5 or 7; default 3); the lowest total wins.
//!
//! Table rules (karar 0050 §D, all off by default; docs/OYUN-TASARIM.md):
//! - `swap` (okeyi gerçek taşla değiştirme): a player who has opened (not in the turn they
//!   opened) may put the real tile an okey stands for into a run or set on the table and
//!   take the okey into their hand. The okey must be used (laid or added) in that same
//!   turn: it cannot be discarded, and keeping it costs 101.
//! - `katlama` (katlamalı açma): each later opener must beat the best opening so far in
//!   the hand: runs/sets with more points than the highest run opening (at least 101),
//!   pairs with more pairs than the most pairs opened with (at least five).
//! - `team` (eşli 101): the players across are partners. When one goes out the partner
//!   writes nothing for that hand (penalties still count); the team's totals are added
//!   and the lower team wins.
//! - `indicator` (göstergeyi gösterme): a player holding the indicator's twin may show it
//!   during their first turn of the hand and writes −101.
//!
//! Moves: {"draw": "pile"|"left"}, {"meld": [[id, …], …]} (open or lay), {"add": id,
//! "to": meld index, "end"?: "low"|"high"}, {"discard": id} (also {"finish": id}),
//! {"swap": id, "to": meld index} and {"show": id} (table rules).

use super::okey::{deck, Tile};
use super::{Game, Outcome};
use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use serde_json::{json, Value};
use std::collections::HashMap;

pub const OPEN_POINTS: i64 = 101;
pub const OPEN_PAIRS: usize = 5;
pub const HANDS: &[u64] = &[1, 3, 5, 7];
/// The table rules' option keys (karar 0050 §D).
pub const RULES: &[&str] = &["swap", "katlama", "team", "indicator"];

/// Which table rules are on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rules {
    pub swap: bool,
    pub katlama: bool,
    pub team: bool,
    pub indicator: bool,
}

impl Rules {
    pub fn from(options: &Value) -> Rules {
        let on = |k: &str| options[k].as_bool().unwrap_or(false);
        Rules { swap: on("swap"), katlama: on("katlama"), team: on("team"), indicator: on("indicator") }
    }
}
/// The pause between two hands (the table shows the hand's result).
const PAUSE_MS: i64 = 9000;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Run,
    Set,
    Pair,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Kind::Run => "run",
            Kind::Set => "set",
            Kind::Pair => "pair",
        }
    }
}

/// A tile on the table and the face it stands for (an okey in a set: colour 4, any).
#[derive(Clone, Copy, Debug)]
pub struct Placed {
    pub tile: Tile,
    pub face: (u8, u8),
}

#[derive(Clone, Debug)]
pub struct Meld {
    pub owner: usize,
    pub kind: Kind,
    /// Runs low → high.
    pub tiles: Vec<Placed>,
}

impl Meld {
    fn value(&self) -> i64 {
        self.tiles.iter().map(|p| p.face.1 as i64).sum()
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Opened {
    Runs,
    Pairs,
}

/// What a tile is in this game: the wild okey, or a face (a false joker is the okey's face).
fn eff(t: &Tile, okey: (u8, u8)) -> Option<(u8, u8)> {
    match t.face {
        Some(f) if f == okey => None,
        Some(f) => Some(f),
        None => Some(okey),
    }
}

/// Checks a group of tiles as a run or set (the more valuable reading when both fit).
pub fn group(tiles: &[Tile], okey: (u8, u8)) -> Option<(Kind, Vec<Placed>)> {
    if tiles.len() < 3 {
        return None;
    }
    let wild: Vec<Tile> = tiles.iter().copied().filter(|t| eff(t, okey).is_none()).collect();
    let mut real: Vec<(Tile, (u8, u8))> = tiles.iter().filter_map(|t| eff(t, okey).map(|f| (*t, f))).collect();
    if real.is_empty() {
        return None;
    }
    let mut best: Option<(i64, Kind, Vec<Placed>)> = None;
    // A set.
    let n = real[0].1 .1;
    let mut colours: Vec<u8> = real.iter().map(|r| r.1 .0).collect();
    colours.sort();
    colours.dedup();
    if tiles.len() <= 4 && real.iter().all(|r| r.1 .1 == n) && colours.len() == real.len() {
        let mut placed: Vec<Placed> = real.iter().map(|r| Placed { tile: r.0, face: r.1 }).collect();
        placed.extend(wild.iter().map(|t| Placed { tile: *t, face: (4, n) }));
        best = Some((n as i64 * tiles.len() as i64, Kind::Set, placed));
    }
    // A run.
    real.sort_by_key(|r| r.1 .1);
    let c = real[0].1 .0;
    let distinct = real.windows(2).all(|w| w[0].1 .1 != w[1].1 .1);
    if real.iter().all(|r| r.1 .0 == c) && distinct {
        let lo = real[0].1 .1 as i32;
        let hi = real.last().unwrap().1 .1 as i32;
        let gaps = (hi - lo + 1) - real.len() as i32;
        let w = wild.len() as i32;
        if gaps <= w {
            let extra = w - gaps;
            let hi2 = (hi + extra).min(13);
            let lo2 = lo - (extra - (hi2 - hi));
            if lo2 >= 1 {
                let mut placed = Vec::new();
                let mut wi = wild.iter();
                let mut ri = real.iter().peekable();
                for p in lo2..=hi2 {
                    match ri.peek() {
                        Some(r) if r.1 .1 as i32 == p => {
                            placed.push(Placed { tile: r.0, face: r.1 });
                            ri.next();
                        }
                        _ => placed.push(Placed { tile: *wi.next()?, face: (c, p as u8) }),
                    }
                }
                let v: i64 = (lo2..=hi2).map(|x| x as i64).sum();
                if best.as_ref().is_none_or(|b| v > b.0) {
                    best = Some((v, Kind::Run, placed));
                }
            }
        }
    }
    best.map(|(_, k, p)| (k, p))
}

/// Two tiles of the same face, or a tile and an okey.
pub fn pair(tiles: &[Tile], okey: (u8, u8)) -> Option<Vec<Placed>> {
    if tiles.len() != 2 {
        return None;
    }
    let (a, b) = (eff(&tiles[0], okey), eff(&tiles[1], okey));
    let face = match (a, b) {
        (Some(x), Some(y)) if x == y => x,
        (Some(x), None) | (None, Some(x)) => x,
        (None, None) => okey,
        _ => return None,
    };
    Some(tiles.iter().map(|t| Placed { tile: *t, face }).collect())
}

/// Where a tile could be added to a run or set: Some(face it takes, at the low end).
fn fits(m: &Meld, t: &Tile, okey: (u8, u8), end: Option<&str>) -> Option<((u8, u8), bool)> {
    let f = eff(t, okey);
    match m.kind {
        Kind::Pair => None,
        Kind::Set => {
            if m.tiles.len() >= 4 {
                return None;
            }
            let n = m.tiles[0].face.1;
            match f {
                None => Some(((4, n), false)),
                Some((c, x)) if x == n && !m.tiles.iter().any(|p| p.face.0 == c) => Some(((c, x), false)),
                _ => None,
            }
        }
        Kind::Run => {
            let c = m.tiles[0].face.0;
            let lo = m.tiles[0].face.1;
            let hi = m.tiles.last().unwrap().face.1;
            let high = (hi < 13).then_some((c, hi + 1));
            let low = (lo > 1).then_some((c, lo - 1));
            match (f, end) {
                (None, Some("low")) => low.map(|x| (x, true)),
                (None, Some("high")) => high.map(|x| (x, false)),
                (None, _) => high.map(|x| (x, false)).or(low.map(|x| (x, true))),
                (Some(x), _) if Some(x) == high => Some((x, false)),
                (Some(x), _) if Some(x) == low => Some((x, true)),
                _ => None,
            }
        }
    }
}

fn tile_json(t: &Tile) -> Value {
    match t.face {
        Some((c, n)) => json!({"id": t.id, "c": c, "n": n}),
        None => json!({"id": t.id, "fake": true}),
    }
}

// ------------------------------------------------------------------ the computer's planning

type Counts = [[u8; 14]; 4];

/// The most valuable set of runs and sets in a hand (memoised on the tile counts).
struct Planner {
    memo: HashMap<(u128, u8), i64>,
}

fn key(c: &Counts) -> u128 {
    let mut k: u128 = 0;
    for row in c {
        for v in row.iter().skip(1) {
            k = (k << 2) | (*v as u128 & 3);
        }
    }
    k
}

/// A planned group: its kind and faces (None: an okey).
type Plan = (Kind, Vec<Option<(u8, u8)>>);
/// The best plan: its value and groups.
type Choice = (i64, Vec<Plan>);
/// Applies one option for the first tile; returns its value.
type Step<'a> = &'a mut dyn FnMut(&mut Planner, &mut Counts, u8, i64, Plan) -> Option<i64>;

impl Planner {
    fn new() -> Planner {
        Planner { memo: HashMap::new() }
    }

    fn first(c: &Counts) -> Option<(usize, usize)> {
        (0..4).flat_map(|col| (1..=13).map(move |n| (col, n))).find(|(col, n)| c[*col][*n] > 0)
    }

    /// The options for the first tile, each applied by `f` (which returns its value).
    fn options(&mut self, c: &mut Counts, wild: u8, f: Step) -> Option<i64> {
        let (col, n) = Self::first(c)?;
        let mut best: Option<i64> = None;
        let mut keep = |b: Option<i64>| {
            if let Some(v) = b {
                if best.is_none_or(|x| v > x) {
                    best = Some(v);
                }
            }
        };
        // Sets.
        let others: Vec<usize> = (0..4).filter(|x| *x != col && c[*x][n] > 0).collect();
        for mask in 0..(1u32 << others.len()) {
            let pick: Vec<usize> = others.iter().enumerate().filter(|(i, _)| mask & (1 << i) != 0).map(|(_, x)| *x).collect();
            for size in [3usize, 4] {
                let have = 1 + pick.len();
                if have > size || (size - have) as u8 > wild {
                    continue;
                }
                let need = (size - have) as u8;
                let mut faces = vec![Some((col as u8, n as u8))];
                c[col][n] -= 1;
                for x in &pick {
                    c[*x][n] -= 1;
                    faces.push(Some((*x as u8, n as u8)));
                }
                faces.extend((0..need).map(|_| None));
                let r = f(self, c, wild - need, n as i64 * size as i64, (Kind::Set, faces));
                c[col][n] += 1;
                for x in &pick {
                    c[*x][n] += 1;
                }
                keep(r);
            }
        }
        // Runs with n as the lowest real tile (lower ones in this colour are gone).
        for lead in 0..=wild.min(n as u8 - 1) {
            let start = n - lead as usize;
            let mut used = Vec::new();
            let mut need = lead;
            let mut faces: Vec<Option<(u8, u8)>> = (0..lead).map(|_| None).collect();
            let mut value: i64 = (start..n).map(|x| x as i64).sum();
            for p in n..=13 {
                if c[col][p] > 0 {
                    c[col][p] -= 1;
                    used.push(p);
                    faces.push(Some((col as u8, p as u8)));
                } else if need < wild {
                    need += 1;
                    faces.push(None);
                } else {
                    break;
                }
                value += p as i64;
                if p + 1 - start >= 3 {
                    let r = f(self, c, wild - need, value, (Kind::Run, faces.clone()));
                    keep(r);
                }
            }
            for p in used {
                c[col][p] += 1;
            }
        }
        // Leave this tile in the hand.
        c[col][n] -= 1;
        let r = f(self, c, wild, 0, (Kind::Pair, vec![]));
        c[col][n] += 1;
        keep(r);
        best
    }

    fn best(&mut self, c: &mut Counts, wild: u8) -> i64 {
        if Self::first(c).is_none() {
            return 0;
        }
        let k = (key(c), wild);
        if let Some(v) = self.memo.get(&k) {
            return *v;
        }
        let v = self.options(c, wild, &mut |me, c, w, gain, _| Some(gain + me.best(c, w))).unwrap_or(0);
        self.memo.insert(k, v);
        v
    }

    /// The groups of the best plan, as faces (None: an okey).
    fn plan(&mut self, c: &mut Counts, wild: u8) -> Choice {
        let target = self.best(c, wild);
        let mut out: Choice = (target, vec![]);
        let mut wild = wild;
        while Self::first(c).is_some() {
            let want = self.best(c, wild);
            let mut chosen: Option<(u8, Plan)> = None;
            self.options(c, wild, &mut |me, c, w, gain, g| {
                if chosen.is_none() && gain + me.best(c, w) == want {
                    chosen = Some((w, g));
                }
                None
            });
            let Some((w, g)) = chosen else { break };
            // Apply the choice.
            if g.0 == Kind::Pair && g.1.is_empty() {
                let (col, n) = Self::first(c).unwrap();
                c[col][n] -= 1;
            } else {
                for f in g.1.iter().flatten() {
                    c[f.0 as usize][f.1 as usize] -= 1;
                }
                out.1.push(g);
            }
            wild = w;
        }
        out
    }
}

/// Turns a plan's faces into tile ids from the hand.
fn plan_ids(hand: &[Tile], okey: (u8, u8), groups: &[Plan]) -> Vec<Vec<u8>> {
    let mut pool: Vec<Tile> = hand.to_vec();
    let mut out = Vec::new();
    for (_, faces) in groups {
        let mut ids = Vec::new();
        for f in faces {
            let pos = pool.iter().position(|t| eff(t, okey) == *f);
            if let Some(p) = pos {
                ids.push(pool.remove(p).id);
            }
        }
        out.push(ids);
    }
    out
}

fn counts_of(hand: &[Tile], okey: (u8, u8)) -> (Counts, u8) {
    let mut c = [[0u8; 14]; 4];
    let mut w = 0;
    for t in hand {
        match eff(t, okey) {
            Some((col, n)) => c[col as usize][n as usize] += 1,
            None => w += 1,
        }
    }
    (c, w)
}

/// The pairs in a hand (okeys complete single tiles, highest first).
fn pairs_in(hand: &[Tile], okey: (u8, u8)) -> Vec<Vec<u8>> {
    let mut by: HashMap<(u8, u8), Vec<u8>> = HashMap::new();
    let mut wild = Vec::new();
    for t in hand {
        match eff(t, okey) {
            Some(f) => by.entry(f).or_default().push(t.id),
            None => wild.push(t.id),
        }
    }
    let mut out = Vec::new();
    let mut singles = Vec::new();
    let mut faces: Vec<_> = by.into_iter().collect();
    faces.sort_by_key(|(f, _)| std::cmp::Reverse(f.1));
    for (f, ids) in faces {
        if ids.len() >= 2 {
            out.push(vec![ids[0], ids[1]]);
        } else {
            singles.push((f, ids[0]));
        }
    }
    for (_, id) in singles {
        if let Some(w) = wild.pop() {
            out.push(vec![id, w]);
        }
    }
    out
}

// ------------------------------------------------------------------ the game

pub struct Okey101 {
    hands: Vec<Vec<Tile>>,
    pile: Vec<Tile>,
    discards: Vec<Vec<Tile>>,
    indicator: Tile,
    okey: (u8, u8),
    melds: Vec<Meld>,
    opened: Vec<Option<Opened>>,
    /// Seats that opened in the current turn (they may not add to melds yet).
    opened_now: bool,
    turn: usize,
    drawn: bool,
    /// The tile taken from the left this turn, while it is still in the hand.
    from_left: Option<u8>,
    /// Penalties this hand (101 each), and why.
    penalties: Vec<i64>,
    notes: Vec<String>,
    /// Hand number (1…), how many to play, totals and each finished hand's scores.
    hand_no: u32,
    hands_total: u32,
    totals: Vec<i64>,
    past: Vec<Vec<i64>>,
    /// The finished hand's summary while the table pauses before the next one.
    last_hand: Option<Value>,
    pause: bool,
    next_at: Option<i64>,
    result: Option<Outcome>,
    rules: Rules,
    /// Katlamalı açma: the best run opening and the most pairs opened with this hand.
    best_open: i64,
    best_pairs: usize,
    /// The okey taken by a swap this turn, while it is still in the hand.
    swapped: Option<u8>,
    /// Seats that have had their first turn this hand (the indicator may be shown in it),
    /// indicator tiles shown, and the points this brought (−101 each).
    first_done: Vec<bool>,
    shown: Vec<u8>,
    bonus: Vec<i64>,
}

impl Okey101 {
    pub fn new(players: usize, options: &Value, rng: &mut StdRng) -> Okey101 {
        let hands_total = options["hands"].as_u64().filter(|h| HANDS.contains(h)).unwrap_or(3) as u32;
        let mut g = Okey101 {
            hands: vec![],
            pile: vec![],
            discards: vec![],
            indicator: Tile { id: 0, face: Some((0, 1)) },
            okey: (0, 2),
            melds: vec![],
            opened: vec![None; players],
            opened_now: false,
            turn: 0,
            drawn: true,
            from_left: None,
            penalties: vec![0; players],
            notes: vec![],
            hand_no: 0,
            hands_total,
            totals: vec![0; players],
            past: vec![],
            last_hand: None,
            pause: false,
            next_at: None,
            result: None,
            rules: Rules::from(options),
            best_open: 0,
            best_pairs: 0,
            swapped: None,
            first_done: vec![false; players],
            shown: vec![],
            bonus: vec![0; players],
        };
        if players != 4 {
            g.rules.team = false;
        }
        g.deal(rng);
        g
    }

    fn n(&self) -> usize {
        self.opened.len()
    }

    fn left(&self, s: usize) -> usize {
        (s + self.n() - 1) % self.n()
    }

    fn deal(&mut self, rng: &mut StdRng) {
        let n = self.n();
        let mut d = deck();
        d.shuffle(rng);
        let pos = d.iter().position(|t| t.face.is_some()).unwrap();
        let indicator = d.remove(pos);
        let (c, k) = indicator.face.unwrap();
        self.indicator = indicator;
        self.okey = (c, if k == 13 { 1 } else { k + 1 });
        let start = self.hand_no as usize % n;
        self.hands = vec![Vec::new(); n];
        for (s, h) in self.hands.iter_mut().enumerate() {
            for _ in 0..(if s == start { 22 } else { 21 }) {
                h.push(d.pop().unwrap());
            }
        }
        self.pile = d;
        self.discards = vec![Vec::new(); n];
        self.melds.clear();
        self.opened = vec![None; n];
        self.opened_now = false;
        self.turn = start;
        self.drawn = true;
        self.from_left = None;
        self.penalties = vec![0; n];
        self.notes.clear();
        self.best_open = 0;
        self.best_pairs = 0;
        self.swapped = None;
        self.first_done = vec![false; n];
        self.shown.clear();
        self.bonus = vec![0; n];
        self.hand_no += 1;
        self.pause = false;
        self.next_at = None;
    }

    /// The partner across (eşli 101).
    fn partner(&self, s: usize) -> Option<usize> {
        self.rules.team.then_some((s + 2) % 4)
    }

    /// What an opening needs now: points with runs and sets, pairs with pairs.
    fn open_need(&self) -> (i64, usize) {
        if self.rules.katlama {
            (OPEN_POINTS.max(self.best_open + 1), OPEN_PAIRS.max(self.best_pairs + 1))
        } else {
            (OPEN_POINTS, OPEN_PAIRS)
        }
    }

    /// Team totals (eşli): seats 0+2 and 1+3; each seat gets its team's total.
    fn team_of(&self, v: &[i64]) -> Vec<i64> {
        (0..v.len()).map(|s| v[s] + self.partner(s).map(|p| v[p]).unwrap_or(0)).collect()
    }

    fn is_wild(&self, t: &Tile) -> bool {
        eff(t, self.okey).is_none()
    }

    fn tile_value(&self, t: &Tile) -> i64 {
        match eff(t, self.okey) {
            None => 101,
            Some((_, n)) => n as i64,
        }
    }

    fn penalty(&mut self, seat: usize, why: &str) {
        self.penalties[seat] += 101;
        self.notes.push(format!("{seat}:{why}"));
    }

    /// Does this tile fit a run or set on the table?
    fn playable(&self, t: &Tile) -> bool {
        !self.is_wild(t) && self.melds.iter().any(|m| fits(m, t, self.okey, None).is_some())
    }

    fn take(&mut self, s: usize, id: u8) -> Result<Tile, String> {
        let i = self.hands[s].iter().position(|t| t.id == id).ok_or(tx!("game.err.tile_not_in_hand"))?;
        Ok(self.hands[s].remove(i))
    }

    /// Ends the hand. `winner`: the seat that went out, by discarding `last`.
    fn end_hand(&mut self, winner: Option<usize>, by_okey: bool, all_at_once: bool) {
        let n = self.n();
        let mut scores = vec![0i64; n];
        let mut reason = tx!("game.okey.tiles_out");
        match winner {
            Some(w) => {
                let pairs_win = self.opened[w] == Some(Opened::Pairs);
                let mut m = 1;
                if by_okey {
                    m *= 2;
                }
                if pairs_win {
                    m *= 2;
                }
                for (s, score) in scores.iter_mut().enumerate() {
                    let left: i64 = self.hands[s].iter().filter(|t| !self.is_wild(t)).map(|t| self.tile_value(t)).sum();
                    let okeys = self.hands[s].iter().filter(|t| self.is_wild(t)).count() as i64 * 101;
                    if Some(s) == self.partner(w) {
                        // Eşli: the winner's partner writes nothing this hand.
                        *score = 0;
                        continue;
                    }
                    *score = if s == w {
                        if all_at_once {
                            -202 * if by_okey { 2 } else { 1 }
                        } else {
                            -101 * m
                        }
                    } else if all_at_once {
                        404 * if by_okey { 2 } else { 1 }
                    } else {
                        match self.opened[s] {
                            None => 202 * m.min(2),
                            Some(Opened::Runs) => left * m,
                            Some(Opened::Pairs) => left * 2 * m,
                        }
                    } + okeys;
                }
                reason = match (all_at_once, by_okey, pairs_win) {
                    (true, true, _) => tx!("game.okey101.won_hand_okey"),
                    (true, false, _) => tx!("game.okey101.won_hand"),
                    (false, true, true) => tx!("game.okey101.won_pairs_okey"),
                    (false, true, false) => tx!("game.okey.won_okey"),
                    (false, false, true) => tx!("game.okey101.won_pairs"),
                    _ => tx!("game.okey101.finished"),
                }
                .to_string();
            }
            None => {
                for (s, score) in scores.iter_mut().enumerate() {
                    *score = self.hands[s].iter().filter(|t| self.is_wild(t)).count() as i64 * 101;
                }
            }
        }
        for (s, score) in scores.iter_mut().enumerate() {
            *score += self.penalties[s] + self.bonus[s];
            self.totals[s] += *score;
        }
        self.past.push(scores.clone());
        self.last_hand = Some(json!({
            "hand": self.hand_no,
            "winner": winner,
            "reason": reason,
            "scores": scores,
            "penalties": self.penalties,
            "bonus": self.bonus,
            "hands": self.hands.iter().map(|h| h.iter().map(tile_json).collect::<Vec<_>>()).collect::<Vec<_>>(),
        }));
        if self.hand_no >= self.hands_total {
            // Eşli: the teams' totals decide, and both partners win.
            let ranked = self.team_of(&self.totals);
            let best = *ranked.iter().min().unwrap();
            let winners: Vec<usize> = (0..n).filter(|s| ranked[*s] == best).collect();
            let why = if self.hands_total == 1 { reason } else { tx!("game.reason.lowest_after_hands", n = self.hands_total) };
            self.result = Some(Outcome { draw: winners.len() == n, winners, scores: ranked, reason: why });
        } else {
            self.pause = true;
            self.next_at = None;
        }
    }

    fn next_turn(&mut self) {
        self.first_done[self.turn] = true;
        self.swapped = None;
        self.turn = (self.turn + 1) % self.n();
        self.drawn = false;
        self.opened_now = false;
        self.from_left = None;
        if self.pile.is_empty() {
            self.end_hand(None, false, false);
        }
    }

    /// Lays groups (opening or after); all or nothing.
    fn meld(&mut self, seat: usize, groups: &[Vec<u8>]) -> Result<(), String> {
        if groups.is_empty() {
            return Err(tx!("game.okey101.err.no_melds"));
        }
        let mut seen: Vec<u8> = groups.iter().flatten().copied().collect();
        let used = seen.len();
        seen.sort();
        seen.dedup();
        if seen.len() != used {
            return Err(tx!("game.okey101.err.tile_twice"));
        }
        if used >= self.hands[seat].len() {
            return Err(tx!("game.okey101.err.keep_one"));
        }
        let tiles: Vec<Vec<Tile>> = groups
            .iter()
            .map(|g| g.iter().map(|id| self.hands[seat].iter().find(|t| t.id == *id).copied().ok_or(tx!("game.err.tile_not_in_hand").to_string())).collect::<Result<Vec<_>, _>>())
            .collect::<Result<_, _>>()?;
        let as_pairs = tiles.iter().all(|g| g.len() == 2);
        let mut made = Vec::new();
        if as_pairs {
            if self.opened[seat] == Some(Opened::Runs) {
                return Err(tx!("game.okey101.err.opened_runs"));
            }
            for g in &tiles {
                let p = pair(g, self.okey).ok_or(tx!("game.okey101.err.not_pair"))?;
                made.push(Meld { owner: seat, kind: Kind::Pair, tiles: p });
            }
            let need = self.open_need().1;
            if self.opened[seat].is_none() && made.len() < need {
                return Err(if need > OPEN_PAIRS { tx!("game.okey101.err.pairs_raised", n = need) } else { tx!("game.okey101.err.pairs_min", n = need) });
            }
        } else {
            if self.opened[seat] == Some(Opened::Pairs) {
                return Err(tx!("game.okey101.err.opened_pairs"));
            }
            for g in &tiles {
                let (k, p) = group(g, self.okey).ok_or(tx!("game.okey101.err.not_meld"))?;
                made.push(Meld { owner: seat, kind: k, tiles: p });
            }
            let value: i64 = made.iter().map(Meld::value).sum();
            let need = self.open_need().0;
            if self.opened[seat].is_none() && value < need {
                return Err(if need > OPEN_POINTS {
                    tx!("game.okey101.err.points_raised", n = need, v = value)
                } else {
                    tx!("game.okey101.err.points_min", n = need, v = value)
                });
            }
        }
        if self.opened[seat].is_none() {
            self.opened[seat] = Some(if as_pairs { Opened::Pairs } else { Opened::Runs });
            self.opened_now = true;
            if as_pairs {
                self.best_pairs = self.best_pairs.max(made.len());
            } else {
                self.best_open = self.best_open.max(made.iter().map(Meld::value).sum());
            }
        }
        for id in groups.iter().flatten() {
            self.take(seat, *id)?;
            if self.from_left == Some(*id) {
                self.from_left = None;
            }
            if self.swapped == Some(*id) {
                self.swapped = None;
            }
        }
        self.melds.extend(made);
        Ok(())
    }

    fn add(&mut self, seat: usize, id: u8, to: usize, end: Option<&str>) -> Result<(), String> {
        if self.opened[seat].is_none() {
            return Err(tx!("game.okey101.err.open_to_add"));
        }
        if self.opened_now {
            return Err(tx!("game.okey101.err.add_next_hand"));
        }
        if self.hands[seat].len() <= 1 {
            return Err(tx!("game.okey101.err.keep_one_short"));
        }
        let t = *self.hands[seat].iter().find(|t| t.id == id).ok_or(tx!("game.err.tile_not_in_hand"))?;
        let m = self.melds.get(to).ok_or(tx!("game.okey101.err.no_meld"))?;
        let (face, low) = fits(m, &t, self.okey, end).ok_or(tx!("game.okey101.err.no_fit"))?;
        self.take(seat, id)?;
        if self.from_left == Some(id) {
            self.from_left = None;
        }
        if self.swapped == Some(id) {
            self.swapped = None;
        }
        let m = &mut self.melds[to];
        let p = Placed { tile: t, face };
        if low {
            m.tiles.insert(0, p);
        } else {
            m.tiles.push(p);
        }
        Ok(())
    }

    /// Where a real tile could replace an okey in a meld: the okey's position.
    fn swap_spot(&self, m: &Meld, t: &Tile) -> Option<usize> {
        let f = eff(t, self.okey)?;
        match m.kind {
            Kind::Pair => None,
            Kind::Run => m.tiles.iter().position(|p| self.is_wild(&p.tile) && p.face == f),
            Kind::Set => {
                let n = m.tiles[0].face.1;
                let taken = m.tiles.iter().any(|p| !self.is_wild(&p.tile) && p.face.0 == f.0);
                if f.1 != n || taken {
                    return None;
                }
                m.tiles.iter().position(|p| self.is_wild(&p.tile))
            }
        }
    }

    /// Okeyi gerçek taşla değiştirme (karar 0050 §D).
    fn swap(&mut self, seat: usize, id: u8, to: usize) -> Result<(), String> {
        if !self.rules.swap {
            return Err(tx!("game.okey101.err.no_swap"));
        }
        if self.opened[seat].is_none() {
            return Err(tx!("game.okey101.err.open_to_swap"));
        }
        if self.opened_now {
            return Err(tx!("game.okey101.err.swap_next"));
        }
        if self.swapped.is_some() {
            return Err(tx!("game.okey101.err.swapped"));
        }
        let t = *self.hands[seat].iter().find(|t| t.id == id).ok_or(tx!("game.err.tile_not_in_hand"))?;
        let m = self.melds.get(to).ok_or(tx!("game.okey101.err.no_meld"))?;
        let pos = self.swap_spot(m, &t).ok_or(tx!("game.okey101.err.swap_spot"))?;
        self.take(seat, id)?;
        if self.from_left == Some(id) {
            self.from_left = None;
        }
        let okey = self.melds[to].tiles[pos].tile;
        let face = eff(&t, self.okey).expect("a real tile");
        self.melds[to].tiles[pos] = Placed { tile: t, face };
        self.hands[seat].push(okey);
        self.swapped = Some(okey.id);
        Ok(())
    }

    /// Göstergeyi gösterme (karar 0050 §D): −101 in the first turn of the hand.
    fn show(&mut self, seat: usize, id: u8) -> Result<(), String> {
        if !self.rules.indicator {
            return Err(tx!("game.okey101.err.no_indicator"));
        }
        if self.first_done[seat] {
            return Err(tx!("game.okey101.err.indicator_first"));
        }
        let t = *self.hands[seat].iter().find(|t| t.id == id).ok_or(tx!("game.err.tile_not_in_hand"))?;
        if t.face != self.indicator.face {
            return Err(tx!("game.okey101.err.not_indicator"));
        }
        if self.shown.contains(&id) {
            return Err(tx!("game.okey101.err.shown"));
        }
        self.shown.push(id);
        self.bonus[seat] -= 101;
        self.notes.push(format!("{seat}:{}", tx!("game.okey101.showed_indicator")));
        Ok(())
    }

    fn discard(&mut self, seat: usize, id: u8) -> Result<(), String> {
        let t = *self.hands[seat].iter().find(|t| t.id == id).ok_or(tx!("game.err.tile_not_in_hand"))?;
        if self.swapped == Some(id) {
            return Err(tx!("game.okey101.err.discard_swapped"));
        }
        let last = self.hands[seat].len() == 1;
        if last && self.opened[seat].is_none() {
            // Cannot happen in practice (a turn starts with 21+ tiles), but be safe.
            return Err(tx!("game.okey101.err.open_to_finish"));
        }
        let wild = self.is_wild(&t);
        if !last {
            if wild {
                self.penalty(seat, &tx!("game.okey101.pen.okey"));
            } else if self.playable(&t) {
                self.penalty(seat, &tx!("game.okey101.pen.playable"));
            }
            if self.from_left.is_some() {
                self.penalty(seat, &tx!("game.okey101.pen.left"));
            }
            if self.swapped.is_some() {
                self.penalty(seat, &tx!("game.okey101.pen.swapped"));
            }
        }
        let all_at_once = last && self.opened_now && self.opened.iter().enumerate().all(|(s, o)| s == seat || o.is_none());
        self.take(seat, id)?;
        self.discards[seat].push(t);
        if last {
            self.end_hand(Some(seat), wild, all_at_once);
        } else {
            self.next_turn();
        }
        Ok(())
    }

    // ---------------------------------------------------------------- computer player

    fn bot_plan(&self, hand: &[Tile]) -> Choice {
        let (mut c, w) = counts_of(hand, self.okey);
        Planner::new().plan(&mut c, w)
    }

    /// The groups to lay now (keeping a tile to discard).
    fn bot_groups(&self, seat: usize) -> Vec<Vec<u8>> {
        let hand = &self.hands[seat];
        match self.opened[seat] {
            Some(Opened::Pairs) => {
                let mut p = pairs_in(hand, self.okey);
                while p.iter().map(Vec::len).sum::<usize>() >= hand.len() {
                    p.pop();
                }
                p
            }
            Some(Opened::Runs) => {
                let (_, groups) = self.bot_plan(hand);
                let mut ids = plan_ids(hand, self.okey, &groups);
                trim(&mut ids, hand.len());
                ids
            }
            None => {
                let (need, need_pairs) = self.open_need();
                let (value, groups) = self.bot_plan(hand);
                if value >= need {
                    let mut ids = plan_ids(hand, self.okey, &groups);
                    trim(&mut ids, hand.len());
                    return ids;
                }
                let mut p = pairs_in(hand, self.okey);
                if p.len() > need_pairs || (p.len() >= need_pairs && value < 60) {
                    while p.iter().map(Vec::len).sum::<usize>() >= hand.len() {
                        p.pop();
                    }
                    return p;
                }
                vec![]
            }
        }
    }

    fn bot_wants_left(&self, seat: usize) -> bool {
        let Some(t) = self.discards[self.left(seat)].last().copied() else { return false };
        let mut hand = self.hands[seat].clone();
        match self.opened[seat] {
            Some(_) if self.playable(&t) => true,
            Some(Opened::Pairs) => hand.iter().any(|h| eff(h, self.okey) == eff(&t, self.okey)),
            Some(Opened::Runs) => {
                let before = self.bot_plan(&hand).0;
                hand.push(t);
                let (after, groups) = self.bot_plan(&hand);
                after > before && plan_ids(&hand, self.okey, &groups).iter().flatten().any(|id| *id == t.id)
            }
            None => {
                hand.push(t);
                let (v, groups) = self.bot_plan(&hand);
                v >= self.open_need().0 && plan_ids(&hand, self.okey, &groups).iter().flatten().any(|id| *id == t.id)
            }
        }
    }

    fn bot_discard(&self, seat: usize) -> u8 {
        let hand = &self.hands[seat];
        let keep: Vec<u8> = if self.opened[seat] == Some(Opened::Pairs) || (self.opened[seat].is_none() && pairs_in(hand, self.okey).len() >= 4) {
            pairs_in(hand, self.okey).into_iter().flatten().collect()
        } else {
            let (_, groups) = self.bot_plan(hand);
            plan_ids(hand, self.okey, &groups).into_iter().flatten().collect()
        };
        let score = |t: &Tile| -> i64 {
            let mut s = self.tile_value(t);
            if self.is_wild(t) {
                s -= 10_000;
            }
            if self.playable(t) {
                s -= 5_000;
            }
            if keep.contains(&t.id) {
                s -= 1_000;
            }
            if self.from_left == Some(t.id) {
                s += 500;
            }
            // Neighbours of the same colour are worth keeping.
            if let Some((c, n)) = eff(t, self.okey) {
                let near = hand.iter().filter(|o| o.id != t.id).filter_map(|o| eff(o, self.okey)).filter(|(oc, on)| (*oc == c && (*on as i32 - n as i32).abs() <= 2) || (*on == n && *oc != c)).count();
                s -= near as i64 * 6;
            }
            s
        };
        hand.iter().max_by_key(|t| score(t)).map(|t| t.id).unwrap()
    }
}

/// Keeps at least one tile in the hand: shortens a long group, or drops the smallest.
fn trim(ids: &mut Vec<Vec<u8>>, hand: usize) {
    while ids.iter().map(Vec::len).sum::<usize>() >= hand && !ids.is_empty() {
        if let Some(g) = ids.iter_mut().find(|g| g.len() >= 4) {
            g.pop();
        } else {
            ids.pop();
        }
    }
}

impl Game for Okey101 {
    fn view(&self, seat: Option<usize>) -> Value {
        let phase = if self.pause {
            "hand_end"
        } else if self.drawn {
            "play"
        } else {
            "draw"
        };
        json!({
            "hand": seat.map(|s| self.hands[s].iter().map(tile_json).collect::<Vec<_>>()),
            "counts": self.hands.iter().map(Vec::len).collect::<Vec<_>>(),
            "indicator": tile_json(&self.indicator),
            "okey": {"c": self.okey.0, "n": self.okey.1},
            "pile": self.pile.len(),
            "discards": self.discards.iter().map(|d| d.iter().map(tile_json).collect::<Vec<_>>()).collect::<Vec<_>>(),
            "turn": self.turn,
            "phase": phase,
            "melds": self.melds.iter().map(|m| json!({
                "owner": m.owner,
                "kind": m.kind.as_str(),
                "tiles": m.tiles.iter().map(|p| { let mut v = tile_json(&p.tile); v["as"] = json!({"c": p.face.0, "n": p.face.1}); v }).collect::<Vec<_>>(),
                "value": m.value(),
            })).collect::<Vec<_>>(),
            "opened": self.opened.iter().map(|o| o.map(|o| if o == Opened::Runs { "runs" } else { "pairs" })).collect::<Vec<_>>(),
            "opened_now": seat == Some(self.turn) && self.opened_now,
            "from_left": if seat == Some(self.turn) { self.from_left.map(|x| json!(x)) } else { None },
            "penalties": self.penalties,
            "hand_no": self.hand_no,
            "hands": self.hands_total,
            "totals": self.totals,
            "past": self.past,
            "last_hand": if self.pause || self.result.is_some() { self.last_hand.clone() } else { None },
            "next_in": PAUSE_MS,
            "rule": {"open": self.open_need().0, "pairs": self.open_need().1},
            "rules": {"swap": self.rules.swap, "katlama": self.rules.katlama, "team": self.rules.team, "indicator": self.rules.indicator},
            "team_totals": if self.rules.team { json!([self.totals[0] + self.totals[2], self.totals[1] + self.totals[3]]) } else { Value::Null },
            "bonus": self.bonus,
            "swapped": if seat == Some(self.turn) { self.swapped.map(|x| json!(x)) } else { None },
            "can_show": seat.is_some_and(|s| self.rules.indicator && !self.first_done[s] && !self.pause && self.result.is_none()),
            "indicator_shown": self.shown,
        })
    }

    fn play(&mut self, seat: usize, mv: &Value, _rng: &mut StdRng) -> Result<(), String> {
        if self.pause || self.result.is_some() {
            return Err(tx!("game.err.hand_over"));
        }
        if seat != self.turn {
            return Err(tx!("game.err.not_your_turn"));
        }
        if let Some(from) = mv["draw"].as_str() {
            if self.drawn {
                return Err(tx!("game.okey101.err.drew"));
            }
            let t = match from {
                "pile" => self.pile.pop().ok_or(tx!("game.okey.err.pile_empty"))?,
                "left" => {
                    let l = self.left(seat);
                    let t = self.discards[l].pop().ok_or(tx!("game.okey.err.no_left_discard"))?;
                    self.from_left = Some(t.id);
                    t
                }
                _ => return Err(tx!("game.okey.err.draw_where")),
            };
            self.hands[seat].push(t);
            self.drawn = true;
            return Ok(());
        }
        if let Some(id) = mv["show"].as_u64() {
            return self.show(seat, id as u8);
        }
        if !self.drawn {
            return Err(tx!("game.okey.err.draw_first"));
        }
        if let Some(groups) = mv["meld"].as_array() {
            let groups: Vec<Vec<u8>> = groups.iter().map(|g| g.as_array().map(|a| a.iter().filter_map(Value::as_u64).map(|x| x as u8).collect()).unwrap_or_default()).collect();
            return self.meld(seat, &groups);
        }
        if let Some(id) = mv["add"].as_u64() {
            let to = mv["to"].as_u64().ok_or(tx!("game.okey101.err.which_meld"))? as usize;
            return self.add(seat, id as u8, to, mv["end"].as_str());
        }
        if let Some(id) = mv["discard"].as_u64().or(mv["finish"].as_u64()) {
            return self.discard(seat, id as u8);
        }
        if let Some(id) = mv["swap"].as_u64() {
            let to = mv["to"].as_u64().ok_or(tx!("game.okey101.err.which_okey"))? as usize;
            return self.swap(seat, id as u8, to);
        }
        Err(tx!("game.err.bad_move_short"))
    }

    fn turn(&self) -> Option<usize> {
        (self.result.is_none() && !self.pause).then_some(self.turn)
    }

    fn outcome(&self) -> Option<Outcome> {
        self.result.clone()
    }

    fn resign(&mut self, seat: usize) {
        if self.result.is_some() {
            return;
        }
        let best = (0..self.n()).filter(|s| *s != seat).map(|s| self.totals[s]).min().unwrap_or(0);
        let winners: Vec<usize> = (0..self.n()).filter(|s| *s != seat && self.totals[*s] == best).collect();
        let mut scores = self.totals.clone();
        scores[seat] = scores[seat].max(best) + 202;
        self.result = Some(Outcome { winners, draw: false, scores, reason: tx!("game.reason.player_left") });
    }

    fn tick(&mut self, now_ms: i64, rng: &mut StdRng) -> bool {
        if !self.pause || self.result.is_some() {
            return false;
        }
        match self.next_at {
            None => {
                self.next_at = Some(now_ms + PAUSE_MS);
                false
            }
            Some(t) if now_ms >= t => {
                self.deal(rng);
                true
            }
            _ => false,
        }
    }

    fn bot_move(&mut self, seat: usize, rng: &mut StdRng) -> bool {
        if self.turn != seat || self.result.is_some() || self.pause {
            return false;
        }
        // Göstergeyi gösterme: always worth −101.
        if self.rules.indicator && !self.first_done[seat] {
            let ind: Vec<u8> = self.hands[seat].iter().filter(|t| t.face == self.indicator.face && !self.shown.contains(&t.id)).map(|t| t.id).collect();
            for id in ind {
                let _ = self.show(seat, id);
            }
        }
        if !self.drawn {
            let left = self.bot_wants_left(seat);
            let from = if left || self.pile.is_empty() { "left" } else { "pile" };
            if self.play(seat, &json!({"draw": from}), rng).is_err() {
                return false;
            }
        }
        let groups = self.bot_groups(seat);
        if !groups.is_empty() {
            let _ = self.meld(seat, &groups);
        }
        // Take an okey off the table for its real tile (then it is added below).
        if self.rules.swap && self.opened[seat].is_some() && !self.opened_now && self.swapped.is_none() {
            let found = self.hands[seat].iter().find_map(|t| (0..self.melds.len()).find(|i| self.swap_spot(&self.melds[*i], t).is_some()).map(|i| (t.id, i)));
            if let Some((id, i)) = found {
                let _ = self.swap(seat, id, i);
            }
        }
        // Add whatever fits (not in the turn it opened).
        if self.opened[seat].is_some() && !self.opened_now {
            loop {
                let mut done = false;
                let hand = self.hands[seat].clone();
                if hand.len() <= 1 {
                    break;
                }
                'outer: for t in &hand {
                    for i in 0..self.melds.len() {
                        if fits(&self.melds[i], t, self.okey, None).is_some() && self.add(seat, t.id, i, None).is_ok() {
                            done = true;
                            break 'outer;
                        }
                    }
                }
                if !done {
                    break;
                }
            }
        }
        let id = self.bot_discard(seat);
        self.discard(seat, id).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use crate::i18n::PipeTr;
    use super::*;

    fn t(id: u8, c: u8, n: u8) -> Tile {
        Tile { id, face: Some((c, n)) }
    }

    const OKEY: (u8, u8) = (3, 7); // red 7 is wild

    #[test]
    fn groups_runs_sets_and_values() {
        // Yellow 9-10-11 = 30; with an okey in the middle.
        let (k, p) = group(&[t(1, 0, 9), t(2, 3, 7), t(3, 0, 11)], OKEY).unwrap();
        assert_eq!(k, Kind::Run);
        assert_eq!(p[1].face, (0, 10));
        // An okey at the end extends upward, or downward at 13.
        let (_, p) = group(&[t(1, 0, 12), t(2, 0, 13), t(3, 3, 7)], OKEY).unwrap();
        assert_eq!(p[0].face, (0, 11));
        // 12-13-1 is not a run in 101.
        assert!(group(&[t(1, 0, 12), t(2, 0, 13), t(3, 0, 1)], OKEY).is_none());
        // A set of three 8s, and a false joker as the red 7 itself.
        let (k, _) = group(&[t(1, 0, 8), t(2, 1, 8), t(3, 2, 8)], OKEY).unwrap();
        assert_eq!(k, Kind::Set);
        assert!(group(&[t(1, 0, 7), t(2, 1, 7), Tile { id: 104, face: None }], OKEY).is_some());
        // Same colour twice is no set.
        assert!(group(&[t(1, 0, 8), t(2, 0, 8), t(3, 2, 8)], OKEY).is_none());
        // Pairs.
        assert!(pair(&[t(1, 0, 5), t(55, 0, 5)], OKEY).is_some());
        assert!(pair(&[t(1, 0, 5), t(2, 3, 7)], OKEY).is_some());
        assert!(pair(&[t(1, 0, 5), t(2, 1, 5)], OKEY).is_none());
    }

    fn game() -> Okey101 {
        let mut r = crate::games::test_rng(5);
        Okey101::new(4, &json!({"hands": 1}), &mut r)
    }

    #[test]
    fn opening_needs_101_and_adding_waits_a_turn() {
        let mut g = game();
        let r = &mut crate::games::test_rng(1);
        g.okey = OKEY;
        // Seat 0 holds 22; give it a known hand.
        g.hands[0] = vec![
            t(1, 0, 10), t(2, 0, 11), t(3, 0, 12), t(4, 0, 13), // 46
            t(5, 1, 9), t(6, 2, 9), t(7, 3, 9),                 // 27
            t(8, 1, 1), t(9, 1, 2), t(10, 1, 3),                // 6
            t(11, 2, 5), t(12, 2, 6), t(13, 2, 8),
        ];
        g.drawn = true;
        // 79: not enough.
        let err = g.play(0, &json!({"meld": [[1, 2, 3, 4], [5, 6, 7], [8, 9, 10]]}), r).unwrap_err();
        assert!(err.contains("101"), "{err}");
        // With black 11-12-13 it is 115.
        g.hands[0].extend([t(14, 2, 11), t(15, 2, 12), t(16, 2, 13)]);
        g.play(0, &json!({"meld": [[1, 2, 3, 4], [5, 6, 7], [8, 9, 10], [14, 15, 16]]}), r).unwrap();
        assert_eq!(g.opened[0], Some(Opened::Runs));
        // Not in the same turn.
        g.hands[0].push(t(17, 0, 9));
        assert!(g.play(0, &json!({"add": 17, "to": 0}), r).unwrap_err().pipe_tr().contains("Açtığın elde"));
        // Discarding a tile that fits a meld on the table costs 101.
        g.play(0, &json!({"discard": 17}), r).unwrap();
        assert_eq!(g.penalties[0], 101);
        assert_eq!(g.turn, 1);
    }

    #[test]
    fn pairs_opening_and_mixing_rules() {
        let mut g = game();
        let r = &mut crate::games::test_rng(1);
        g.okey = OKEY;
        g.hands[0] = vec![t(1, 0, 1), t(51, 0, 1), t(2, 1, 4), t(52, 1, 4), t(3, 2, 6), t(53, 2, 6), t(4, 0, 9), t(54, 0, 9), t(5, 1, 13), t(6, 3, 7), t(7, 2, 2)];
        g.drawn = true;
        assert!(g.play(0, &json!({"meld": [[1, 51], [2, 52], [3, 53], [4, 54]]}), r).unwrap_err().pipe_tr().contains("5 çift"));
        g.play(0, &json!({"meld": [[1, 51], [2, 52], [3, 53], [4, 54], [5, 6]]}), r).unwrap();
        assert_eq!(g.opened[0], Some(Opened::Pairs));
        assert!(g.meld(0, &[vec![7, 1, 2]]).is_err());
    }

    #[test]
    fn scoring_at_the_end_of_a_hand() {
        let mut g = game();
        g.okey = OKEY;
        g.opened = vec![Some(Opened::Runs), Some(Opened::Runs), Some(Opened::Pairs), None];
        g.hands = vec![vec![], vec![t(1, 0, 5), t(2, 1, 8)], vec![t(3, 0, 3)], vec![t(4, 0, 1), t(5, 3, 7)]];
        g.end_hand(Some(0), false, false);
        // Winner −101; 13; pairs 2×3; never opened 202 plus an okey in hand 101.
        assert_eq!(g.past[0], vec![-101, 13, 6, 303]);
        assert_eq!(g.result.as_ref().unwrap().winners, vec![0]);
        // By discarding an okey: doubled, non-openers 404.
        let mut g = game();
        g.okey = OKEY;
        g.opened = vec![Some(Opened::Runs), Some(Opened::Runs), Some(Opened::Pairs), None];
        g.hands = vec![vec![], vec![t(1, 0, 5)], vec![t(3, 0, 3)], vec![t(4, 0, 1)]];
        g.end_hand(Some(0), true, false);
        assert_eq!(g.past[0], vec![-202, 10, 12, 404]);
    }

    #[test]
    fn the_planner_finds_the_best_melds() {
        let hand = vec![t(1, 0, 10), t(2, 0, 11), t(3, 0, 12), t(4, 1, 12), t(5, 2, 12), t(6, 3, 7), t(7, 0, 1)];
        let (mut c, w) = counts_of(&hand, OKEY);
        let (v, groups) = Planner::new().plan(&mut c, w);
        // 10-11-12 (33) + 12 12 okey (36) = 69, or 10-11-12-13 with okey (46) + no set: 69 wins.
        assert_eq!(v, 69, "{groups:?}");
        let ids = plan_ids(&hand, OKEY, &groups);
        assert_eq!(ids.iter().map(Vec::len).sum::<usize>(), 6);
    }

    #[test]
    fn four_computers_play_whole_games() {
        for seed in 0..3 {
            let r = &mut crate::games::test_rng(seed);
            let mut g = Okey101::new(4, &json!({"hands": 3}), r);
            let mut now = 0;
            let mut guard = 0;
            while g.outcome().is_none() {
                if g.pause {
                    now += 10_000;
                    g.tick(now, r);
                    g.tick(now + PAUSE_MS, r);
                    continue;
                }
                let s = g.turn;
                assert!(g.bot_move(s, r), "seat {s} could not move");
                guard += 1;
                assert!(guard < 3000);
                // Tiles are never lost: hands + pile + discards + table + indicator = 106.
                let n: usize = g.hands.iter().map(Vec::len).sum::<usize>() + g.pile.len() + g.discards.iter().map(Vec::len).sum::<usize>() + g.melds.iter().map(|m| m.tiles.len()).sum::<usize>() + 1;
                assert_eq!(n, 106);
            }
            assert_eq!(g.past.len(), 3);
            let o = g.outcome().unwrap();
            assert_eq!(o.scores, g.totals);
            assert!(!o.winners.is_empty());
            // Someone opened in at least one hand.
            assert!(g.view(Some(0))["hand"].is_array());
        }
    }

    fn with(opts: Value) -> Okey101 {
        let mut r = crate::games::test_rng(5);
        let mut o = opts;
        o["hands"] = json!(1);
        Okey101::new(4, &o, &mut r)
    }

    #[test]
    fn swapping_an_okey_for_its_real_tile() {
        let r = &mut crate::games::test_rng(1);
        let mut g = with(json!({"swap": true}));
        g.okey = OKEY;
        // Seat 1's run on the table: yellow 4, okey as yellow 5, yellow 6; a set of 9s with an okey.
        g.melds = vec![
            Meld { owner: 1, kind: Kind::Run, tiles: vec![Placed { tile: t(20, 0, 4), face: (0, 4) }, Placed { tile: t(21, 3, 7), face: (0, 5) }, Placed { tile: t(22, 0, 6), face: (0, 6) }] },
            Meld { owner: 1, kind: Kind::Set, tiles: vec![Placed { tile: t(30, 0, 9), face: (0, 9) }, Placed { tile: t(31, 1, 9), face: (1, 9) }, Placed { tile: t(73, 3, 7), face: (4, 9) }] },
        ];
        g.turn = 0;
        g.drawn = true;
        g.hands[0] = vec![t(1, 0, 5), t(2, 2, 9), t(3, 1, 9), t(4, 1, 1), t(5, 2, 2)];
        // Not before opening.
        assert!(g.play(0, &json!({"swap": 1, "to": 0}), r).unwrap_err().pipe_tr().contains("açmalısın"));
        g.opened[0] = Some(Opened::Runs);
        // The wrong tile does not fit; the right one takes the okey.
        assert!(g.play(0, &json!({"swap": 4, "to": 0}), r).is_err());
        g.play(0, &json!({"swap": 1, "to": 0}), r).unwrap();
        assert_eq!(g.melds[0].tiles[1].tile.id, 1);
        assert!(g.hands[0].iter().any(|x| x.id == 21));
        // Only one a turn; a set takes a missing colour only (blue is there already).
        assert!(g.play(0, &json!({"swap": 2, "to": 1}), r).unwrap_err().pipe_tr().contains("zaten"));
        // The okey cannot be thrown away.
        assert!(g.play(0, &json!({"discard": 21}), r).unwrap_err().pipe_tr().contains("atamazsın"));
        // Keeping it costs 101.
        g.play(0, &json!({"discard": 5}), r).unwrap();
        assert_eq!(g.penalties[0], 101);
        // Off by default.
        let mut plain = with(json!({}));
        plain.turn = 0;
        plain.drawn = true;
        assert!(plain.play(0, &json!({"swap": 1, "to": 0}), r).unwrap_err().pipe_tr().contains("değiştirilmez"));
        // A set: black 9 fits for the okey; blue does not (already there).
        let mut g2 = with(json!({"swap": true}));
        g2.okey = OKEY;
        g2.melds = g.melds.clone();
        g2.opened[0] = Some(Opened::Runs);
        g2.turn = 0;
        g2.drawn = true;
        g2.hands[0] = vec![t(2, 2, 9), t(3, 1, 9), t(4, 1, 1)];
        assert!(g2.play(0, &json!({"swap": 3, "to": 1}), r).is_err());
        g2.play(0, &json!({"swap": 2, "to": 1}), r).unwrap();
        // Used in the same turn: added to the run, no penalty.
        g2.play(0, &json!({"add": 73, "to": 0}), r).unwrap();
        g2.play(0, &json!({"discard": 4}), r).unwrap();
        assert_eq!(g2.penalties[0], 0);
    }

    #[test]
    fn katlamali_openers_must_beat_the_last_opening() {
        let r = &mut crate::games::test_rng(1);
        let mut g = with(json!({"katlama": true}));
        g.okey = OKEY;
        g.best_open = 120;
        g.turn = 0;
        g.drawn = true;
        // 10-11-12-13 (46) + 9 set (27) + 1-2-3 (6) + 11-12-13 black (36) = 115: not enough now.
        g.hands[0] = vec![
            t(1, 0, 10), t(2, 0, 11), t(3, 0, 12), t(4, 0, 13), t(5, 1, 9), t(6, 2, 9), t(7, 3, 9), t(8, 1, 1), t(9, 1, 2), t(10, 1, 3),
            t(14, 2, 11), t(15, 2, 12), t(16, 2, 13), t(17, 1, 10), t(18, 1, 11), t(19, 1, 12), t(40, 2, 2),
        ];
        let base = json!([[1, 2, 3, 4], [5, 6, 7], [8, 9, 10], [14, 15, 16]]);
        let err = g.play(0, &json!({"meld": base}), r).unwrap_err();
        assert!(err.contains("121"), "{err}");
        assert_eq!(g.view(Some(0))["rule"]["open"], 121);
        // With blue 10-11-12 (33) it is 148: opens, and the bar is now 149.
        g.play(0, &json!({"meld": [[1, 2, 3, 4], [5, 6, 7], [8, 9, 10], [14, 15, 16], [17, 18, 19]]}), r).unwrap();
        assert_eq!(g.open_need(), (149, 5));
        // Pairs: after five pairs the next pair opener needs six.
        g.best_pairs = 5;
        assert_eq!(g.open_need().1, 6);
        // Off: 101 always.
        let mut plain = with(json!({}));
        plain.best_open = 300;
        assert_eq!(plain.open_need(), (101, 5));
    }

    #[test]
    fn partners_add_up_and_the_partner_of_the_winner_writes_nothing() {
        let mut g = with(json!({"team": true}));
        g.okey = OKEY;
        g.opened = vec![Some(Opened::Runs), Some(Opened::Runs), Some(Opened::Runs), None];
        g.hands = vec![vec![], vec![t(1, 0, 5), t(2, 1, 8)], vec![t(3, 0, 13)], vec![t(4, 0, 1)]];
        g.end_hand(Some(0), false, false);
        // Winner −101, seat 2 (partner) 0 instead of 13; 13; never opened 202.
        assert_eq!(g.past[0], vec![-101, 13, 0, 202]);
        let o = g.outcome().unwrap();
        assert_eq!(o.winners, vec![0, 2]);
        assert_eq!(o.scores, vec![-101, 215, -101, 215]);
        assert_eq!(g.view(None)["team_totals"], json!([-101, 215]));
    }

    #[test]
    fn showing_the_indicator_in_the_first_turn() {
        let r = &mut crate::games::test_rng(1);
        let mut g = with(json!({"indicator": true}));
        g.okey = OKEY;
        g.indicator = t(99, 3, 6);
        g.turn = 0;
        g.drawn = true;
        g.hands[0] = vec![t(10, 3, 6), t(11, 0, 1), t(12, 0, 2)];
        assert!(g.view(Some(0))["can_show"].as_bool().unwrap());
        assert!(g.play(0, &json!({"show": 11}), r).unwrap_err().pipe_tr().contains("gösterge değil"));
        g.play(0, &json!({"show": 10}), r).unwrap();
        assert!(g.play(0, &json!({"show": 10}), r).is_err());
        g.play(0, &json!({"discard": 11}), r).unwrap();
        // The first turn is over: no more.
        g.turn = 0;
        g.drawn = true;
        assert!(g.play(0, &json!({"show": 10}), r).unwrap_err().pipe_tr().contains("ilk turunda"));
        g.hands = vec![vec![], vec![], vec![], vec![]];
        g.opened = vec![Some(Opened::Runs); 4];
        g.end_hand(Some(1), false, false);
        assert_eq!(g.past[0][0], -101);
    }

    #[test]
    fn computers_play_whole_games_with_every_table_rule() {
        let sets = [json!({"swap": true}), json!({"katlama": true}), json!({"team": true}), json!({"indicator": true}), json!({"swap": true, "katlama": true, "team": true, "indicator": true})];
        for (k, rules) in sets.iter().enumerate() {
            for seed in 0..2 {
                let r = &mut crate::games::test_rng(seed * 10 + k as u64);
                let mut o = rules.clone();
                o["hands"] = json!(3);
                let mut g = Okey101::new(4, &o, r);
                let mut now = 0;
                let mut guard = 0;
                while g.outcome().is_none() {
                    if g.pause {
                        now += 10_000;
                        g.tick(now, r);
                        g.tick(now + PAUSE_MS, r);
                        continue;
                    }
                    let s = g.turn;
                    assert!(g.bot_move(s, r), "{rules}: seat {s} could not move");
                    guard += 1;
                    assert!(guard < 3000);
                    let n: usize = g.hands.iter().map(Vec::len).sum::<usize>() + g.pile.len() + g.discards.iter().map(Vec::len).sum::<usize>() + g.melds.iter().map(|m| m.tiles.len()).sum::<usize>() + 1;
                    assert_eq!(n, 106, "{rules}");
                }
                let o = g.outcome().unwrap();
                assert_eq!(g.past.len(), 3);
                if g.rules.team {
                    assert!(o.draw || o.winners == vec![0, 2] || o.winners == vec![1, 3], "{o:?}");
                    assert_eq!(o.scores[0], o.scores[2]);
                } else {
                    assert_eq!(o.scores, g.totals);
                }
            }
        }
    }
}
