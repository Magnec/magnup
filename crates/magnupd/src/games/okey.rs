//! Okey: 106 tiles — four colours (0 sarı, 1 mavi, 2 siyah, 3 kırmızı) × 1–13, twice,
//! and two false jokers (sahte okey). A face-up indicator (gösterge) decides the okey:
//! same colour, one higher (13 → 1). The two okey tiles are wild; a false joker stands
//! for the okey tile itself. The dealer gets 15 tiles and starts by discarding; then each
//! turn draws (from the pile or the left neighbour's discard) and discards to the right.
//! A hand wins when, with one tile discarded, the other 14 form runs (same colour, in a
//! row, at least 3; 12-13-1 allowed) and sets (same number, different colours, 3 or 4),
//! or seven pairs. Finishing by discarding an okey counts double, seven pairs too.
//! Nobody sees another hand; the pile is hidden.
//! With `hands` above 1 (karar 0050 §B: tournament tables play 4) the table plays that many
//! hands, the deal moving one seat on each time; a hand's winner scores its points (1, 2
//! for pairs or an okey discard, 4 for both) and the highest total wins.
//! Moves: {"draw": "pile"|"left"}, {"discard": id}, {"finish": id}.

use super::{Game, Outcome};
use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use serde_json::{json, Value};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tile {
    pub id: u8,
    /// None for a false joker.
    pub face: Option<(u8, u8)>,
}

pub(crate) fn deck() -> Vec<Tile> {
    let mut v = Vec::with_capacity(106);
    let mut id = 0;
    for _ in 0..2 {
        for c in 0..4 {
            for n in 1..=13 {
                v.push(Tile { id, face: Some((c, n)) });
                id += 1;
            }
        }
    }
    v.push(Tile { id, face: None });
    v.push(Tile { id: id + 1, face: None });
    v
}

/// Do these 14 tiles form a winning hand? `okey` is the wild tile's face.
/// Returns Some(true) for seven pairs, Some(false) for runs and sets, None if not.
pub fn winning(tiles: &[Tile], okey: (u8, u8)) -> Option<bool> {
    if tiles.len() != 14 {
        return None;
    }
    let mut counts = [[0u8; 15]; 4];
    let mut wild = 0u8;
    for t in tiles {
        match t.face {
            Some(f) if f == okey => wild += 1,
            Some((c, n)) => counts[c as usize][n as usize] += 1,
            // A false joker is the okey tile's own face.
            None => counts[okey.0 as usize][okey.1 as usize] += 1,
        }
    }
    // Seven pairs.
    let mut singles = 0u8;
    let mut pair_ok = true;
    for row in counts.iter() {
        for v in row.iter().skip(1).take(13) {
            match *v {
                0 | 2 => {}
                1 => singles += 1,
                _ => pair_ok = false,
            }
        }
    }
    if pair_ok && singles <= wild && (wild - singles).is_multiple_of(2) {
        return Some(true);
    }
    groups(&mut counts, wild, false).then_some(false)
}

fn groups(counts: &mut [[u8; 15]; 4], wild: u8, made: bool) -> bool {
    // The first tile in colour-major order must belong to some group.
    let first = (0..4).flat_map(|c| (1..=13).map(move |n| (c, n))).find(|(c, n)| counts[*c][*n] > 0);
    let Some((c, n)) = first else {
        // Leftover okeys join a group (or make one of their own).
        return wild == 0 || (made && wild <= 2) || wild >= 3;
    };
    // A set: n in colour c plus some other colours, filled with wild.
    let others: Vec<usize> = (0..4).filter(|x| *x != c && counts[*x][n] > 0).collect();
    for mask in 0..(1u32 << others.len()) {
        let pick: Vec<usize> = others.iter().enumerate().filter(|(i, _)| mask & (1 << i) != 0).map(|(_, x)| *x).collect();
        for size in [3usize, 4] {
            let have = 1 + pick.len();
            if have > size || (size - have) as u8 > wild {
                continue;
            }
            let need = (size - have) as u8;
            counts[c][n] -= 1;
            for x in &pick {
                counts[*x][n] -= 1;
            }
            let ok = groups(counts, wild - need, true);
            counts[c][n] += 1;
            for x in &pick {
                counts[*x][n] += 1;
            }
            if ok {
                return true;
            }
        }
    }
    // A run in colour c containing n: positions a..=b (14 stands for the 1 after 13).
    // Lower positions in colour c hold no tiles (n is the first), so they are wild.
    for a in (1..=n).rev() {
        let lead = (n - a) as u8;
        if lead > wild {
            break;
        }
        for b in n..=14 {
            if b - a + 1 < 3 {
                continue;
            }
            let mut need = lead;
            let mut used = Vec::new();
            let mut ok = true;
            for p in n..=b {
                let real = if p == 14 { 1 } else { p };
                if p > n && p == 14 && n == 1 {
                    ok = false; // 1 cannot be used twice in one run
                    break;
                }
                if counts[c][real] > 0 && !(p == 14 && used.contains(&1)) {
                    counts[c][real] -= 1;
                    used.push(real);
                } else {
                    need += 1;
                }
            }
            if ok && need <= wild && groups(counts, wild - need, true) {
                for r in &used {
                    counts[c][*r] += 1;
                }
                return true;
            }
            for r in &used {
                counts[c][*r] += 1;
            }
        }
    }
    // A 1 may also close a run as the 1 after 13 (…12-13-1).
    if n == 1 {
        for a in (2..=12).rev() {
            let mut need = 0u8;
            let mut used = vec![1usize];
            counts[c][1] -= 1;
            for (p, cnt) in counts[c].iter_mut().enumerate().take(14).skip(a) {
                if *cnt > 0 {
                    *cnt -= 1;
                    used.push(p);
                } else {
                    need += 1;
                }
            }
            let ok = need <= wild && groups(counts, wild - need, true);
            for r in &used {
                counts[c][*r] += 1;
            }
            if ok {
                return true;
            }
        }
    }
    false
}

pub struct Okey {
    hands: Vec<Vec<Tile>>,
    pile: Vec<Tile>,
    /// Discards by seat; a seat's discards are taken by the next seat.
    discards: Vec<Vec<Tile>>,
    indicator: Tile,
    okey: (u8, u8),
    turn: usize,
    /// True when the seat to move has drawn (or is the dealer at the start).
    drawn: bool,
    result: Option<Outcome>,
    gone: Vec<usize>,
    /// Hands to play (1: a single hand, the classic table), the hand now (1…), totals and
    /// each finished hand's scores, and the pause between two hands.
    hands_total: u32,
    hand_no: u32,
    totals: Vec<i64>,
    past: Vec<Vec<i64>>,
    last_hand: Option<Value>,
    pause: bool,
    next_at: Option<i64>,
}

/// The pause between two hands of a multi-hand table.
const PAUSE_MS: i64 = 8000;
/// Hand counts a table may choose.
pub const HANDS: &[u64] = &[1, 2, 4, 6, 8];

impl Okey {
    pub fn new(players: usize, options: &Value, rng: &mut StdRng) -> Okey {
        let hands_total = options["hands"].as_u64().filter(|h| HANDS.contains(h)).unwrap_or(1) as u32;
        let mut g = Okey {
            hands: vec![],
            pile: vec![],
            discards: vec![],
            indicator: Tile { id: 0, face: Some((0, 1)) },
            okey: (0, 2),
            turn: 0,
            drawn: true,
            result: None,
            gone: vec![],
            hands_total,
            hand_no: 0,
            totals: vec![0; players],
            past: vec![],
            last_hand: None,
            pause: false,
            next_at: None,
        };
        g.deal(players, rng);
        g
    }

    fn deal(&mut self, players: usize, rng: &mut StdRng) {
        let mut d = deck();
        d.shuffle(rng);
        // The indicator is a real tile.
        let pos = d.iter().position(|t| t.face.is_some()).unwrap();
        let indicator = d.remove(pos);
        let (c, n) = indicator.face.unwrap();
        self.okey = (c, if n == 13 { 1 } else { n + 1 });
        self.indicator = indicator;
        let start = self.hand_no as usize % players;
        let mut hands = vec![Vec::new(); players];
        for (s, h) in hands.iter_mut().enumerate() {
            for _ in 0..(if s == start { 15 } else { 14 }) {
                h.push(d.pop().unwrap());
            }
        }
        self.hands = hands;
        self.pile = d;
        self.discards = vec![Vec::new(); players];
        self.turn = start;
        self.drawn = true;
        self.hand_no += 1;
        self.pause = false;
        self.next_at = None;
    }

    /// A hand is over (`scores` per seat, None winner when the tiles ran out): the game's
    /// result, or the pause before the next hand.
    fn end_hand(&mut self, winner: Option<usize>, scores: Vec<i64>, reason: &str) {
        if self.hands_total <= 1 {
            self.result = Some(match winner {
                Some(w) => Outcome { winners: vec![w], draw: false, scores, reason: reason.into() },
                None => Outcome { winners: vec![], draw: true, scores: vec![], reason: reason.into() },
            });
            return;
        }
        for (t, s) in self.totals.iter_mut().zip(&scores) {
            *t += s;
        }
        self.past.push(scores.clone());
        self.last_hand = Some(json!({"hand": self.hand_no, "winner": winner, "reason": reason, "scores": scores, "hands": self.hands.iter().map(|h| h.iter().map(Self::tile_json).collect::<Vec<_>>()).collect::<Vec<_>>()}));
        if self.hand_no >= self.hands_total {
            let best = *self.totals.iter().max().unwrap_or(&0);
            let n = self.n();
            let winners: Vec<usize> = (0..n).filter(|s| self.totals[*s] == best).collect();
            self.result = Some(Outcome { draw: winners.len() == n, winners, scores: self.totals.clone(), reason: tx!("game.reason.highest_after_hands", n = self.hands_total) });
        } else {
            self.pause = true;
            self.next_at = None;
        }
    }

    fn n(&self) -> usize {
        self.hands.len()
    }

    fn left(&self, s: usize) -> usize {
        (s + self.n() - 1) % self.n()
    }

    fn is_okey(&self, t: &Tile) -> bool {
        t.face == Some(self.okey)
    }

    fn tile_json(t: &Tile) -> Value {
        match t.face {
            Some((c, n)) => json!({"id": t.id, "c": c, "n": n}),
            None => json!({"id": t.id, "fake": true}),
        }
    }

    fn next_turn(&mut self) {
        self.turn = (self.turn + 1) % self.n();
        self.drawn = false;
        if self.pile.is_empty() {
            let n = self.n();
            self.end_hand(None, vec![0; n], &tx!("game.okey.tiles_out"));
        }
    }

    fn take(&mut self, s: usize, id: u8) -> Result<Tile, String> {
        let i = self.hands[s].iter().position(|t| t.id == id).ok_or(tx!("game.err.tile_not_in_hand"))?;
        Ok(self.hands[s].remove(i))
    }

    /// How much a tile helps the rest of the hand (for the computer player).
    fn worth(&self, hand: &[Tile], t: &Tile) -> i32 {
        if self.is_okey(t) {
            return 1000;
        }
        let face = t.face.unwrap_or(self.okey);
        let mut w = 0;
        for o in hand {
            if o.id == t.id {
                continue;
            }
            let Some(of) = (if self.is_okey(o) { None } else { Some(o.face.unwrap_or(self.okey)) }) else { continue };
            if of.0 == face.0 && (of.1 as i32 - face.1 as i32).abs() == 1 {
                w += 3;
            }
            if of.0 == face.0 && (of.1 as i32 - face.1 as i32).abs() == 2 {
                w += 1;
            }
            if of.1 == face.1 && of.0 != face.0 {
                w += 3;
            }
            if of == face {
                w += 1;
            }
        }
        w
    }
}

impl Game for Okey {
    fn view(&self, seat: Option<usize>) -> Value {
        json!({
            "hand": seat.map(|s| self.hands[s].iter().map(Self::tile_json).collect::<Vec<_>>()),
            "counts": self.hands.iter().map(Vec::len).collect::<Vec<_>>(),
            "indicator": Self::tile_json(&self.indicator),
            "okey": {"c": self.okey.0, "n": self.okey.1},
            "pile": self.pile.len(),
            "discards": self.discards.iter().map(|d| d.iter().map(Self::tile_json).collect::<Vec<_>>()).collect::<Vec<_>>(),
            "turn": self.turn,
            "phase": if self.pause { "hand_end" } else if self.drawn { "discard" } else { "draw" },
            "hand_no": self.hand_no,
            "hands": self.hands_total,
            "totals": self.totals,
            "past": self.past,
            "last_hand": if self.pause || (self.result.is_some() && self.hands_total > 1) { self.last_hand.clone() } else { None },
            "next_in": PAUSE_MS,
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
                return Err(tx!("game.okey.err.drew"));
            }
            let t = match from {
                "pile" => self.pile.pop().ok_or(tx!("game.okey.err.pile_empty"))?,
                "left" => {
                    let l = self.left(seat);
                    self.discards[l].pop().ok_or(tx!("game.okey.err.no_left_discard"))?
                }
                _ => return Err(tx!("game.okey.err.draw_where")),
            };
            self.hands[seat].push(t);
            self.drawn = true;
            return Ok(());
        }
        if !self.drawn {
            return Err(tx!("game.okey.err.draw_first"));
        }
        if let Some(id) = mv["finish"].as_u64() {
            let id = id as u8;
            let rest: Vec<Tile> = self.hands[seat].iter().copied().filter(|t| t.id != id).collect();
            if rest.len() != 14 {
                return Err(tx!("game.err.tile_not_in_hand"));
            }
            let Some(pairs) = winning(&rest, self.okey) else {
                return Err(tx!("game.okey.err.not_finished"));
            };
            let t = self.take(seat, id)?;
            let by_okey = self.is_okey(&t);
            self.discards[seat].push(t);
            let points = if pairs { 2 } else { 1 } * if by_okey { 2 } else { 1 };
            let mut scores = vec![0; self.n()];
            scores[seat] = points;
            let reason = match (pairs, by_okey) {
                (true, true) => tx!("game.okey.won_pairs_okey"),
                (true, false) => tx!("game.okey.won_pairs"),
                (false, true) => tx!("game.okey.won_okey"),
                _ => tx!("game.okey.won"),
            };
            self.end_hand(Some(seat), scores, &reason);
            return Ok(());
        }
        if let Some(id) = mv["discard"].as_u64() {
            let t = self.take(seat, id as u8)?;
            self.discards[seat].push(t);
            self.next_turn();
            return Ok(());
        }
        Err(tx!("game.err.bad_move_short"))
    }

    fn turn(&self) -> Option<usize> {
        (self.result.is_none() && !self.pause).then_some(self.turn)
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
                let n = self.n();
                self.deal(n, rng);
                true
            }
            _ => false,
        }
    }

    fn outcome(&self) -> Option<Outcome> {
        self.result.clone()
    }

    fn resign(&mut self, seat: usize) {
        // A person who leaves okey is replaced by nobody: the game ends without a winner
        // unless only one person remains.
        if !self.gone.contains(&seat) {
            self.gone.push(seat);
        }
        if self.result.is_none() {
            self.result = Some(Outcome { winners: vec![], draw: true, scores: vec![], reason: tx!("game.reason.player_left") });
        }
    }

    fn bot_move(&mut self, seat: usize, rng: &mut StdRng) -> bool {
        if self.turn != seat || self.result.is_some() || self.pause {
            return false;
        }
        if !self.drawn {
            // Take the left discard if it helps more than an average tile would.
            let l = self.left(seat);
            let take_left = self.discards[l].last().is_some_and(|t| self.is_okey(t) || self.worth(&self.hands[seat], t) >= 3);
            let ok = self.play(seat, &json!({"draw": if take_left { "left" } else { "pile" }}), rng).is_ok();
            if !ok || self.result.is_some() {
                return ok;
            }
        }
        // Finish when possible.
        let hand = self.hands[seat].clone();
        for t in &hand {
            let rest: Vec<Tile> = hand.iter().copied().filter(|x| x.id != t.id).collect();
            if winning(&rest, self.okey).is_some() {
                return self.play(seat, &json!({"finish": t.id}), rng).is_ok();
            }
        }
        let worst = hand.iter().min_by_key(|t| self.worth(&hand, t)).copied().unwrap();
        self.play(seat, &json!({"discard": worst.id}), rng).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(id: u8, c: u8, n: u8) -> Tile {
        Tile { id, face: Some((c, n)) }
    }

    #[test]
    fn winning_hands() {
        let okey = (3, 7); // red 7 is wild
        // Runs and sets: Y1-2-3, B5-6-7-8, K9-9(+wild)… build a clear one.
        let hand = vec![
            t(0, 0, 1), t(1, 0, 2), t(2, 0, 3),          // sarı 1-2-3
            t(3, 1, 5), t(4, 1, 6), t(5, 1, 7), t(6, 1, 8), // mavi 5-8
            t(7, 0, 9), t(8, 1, 9), t(9, 2, 9),          // 9 set
            t(10, 2, 12), t(11, 2, 13), t(12, 2, 1),     // siyah 12-13-1
            t(13, 3, 7),                                 // okey (wild) joins a group
        ];
        assert_eq!(winning(&hand, okey), Some(false));
        // 13-1-2 is not a run.
        let mut bad = hand.clone();
        bad[10] = t(10, 2, 2);
        bad[13] = t(13, 0, 13);
        assert_eq!(winning(&bad, okey), None);
        // Seven pairs with one wild filling a single.
        let pairs = vec![
            t(0, 0, 1), t(50, 0, 1), t(1, 1, 4), t(51, 1, 4), t(2, 2, 6), t(52, 2, 6), t(3, 3, 9), t(53, 3, 9),
            t(4, 0, 11), t(54, 0, 11), t(5, 1, 13), t(55, 1, 13), t(6, 2, 2), t(7, 3, 7),
        ];
        assert_eq!(winning(&pairs, okey), Some(true));
        // A false joker stands for the okey face (red 7) as a real tile: a set of four 7s.
        let fj = vec![
            t(0, 0, 1), t(1, 0, 2), t(2, 0, 3),
            t(3, 1, 10), t(4, 1, 11), t(5, 1, 12),
            t(6, 2, 3), t(7, 2, 4), t(8, 2, 5), t(9, 2, 6),
            t(10, 0, 7), t(11, 1, 7), t(12, 2, 7), Tile { id: 104, face: None },
        ];
        assert_eq!(winning(&fj, okey), Some(false));
        // …but it is not wild: as a stray tile it does not fit.
        let mut stray = fj.clone();
        stray[10] = t(10, 0, 13);
        assert_eq!(winning(&stray, okey), None);
    }

    #[test]
    fn deal_hidden_hands_and_a_game_with_bots_ends() {
        let mut r = crate::games::test_rng(11);
        let mut g = Okey::new(4, &json!({}), &mut r);
        assert_eq!(g.hands[0].len(), 15);
        assert_eq!(g.hands[1].len(), 14);
        assert_eq!(g.pile.len(), 106 - 1 - 15 - 14 * 3);
        // Seat 1 sees only its own hand.
        let v = g.view(Some(1));
        assert_eq!(v["hand"].as_array().unwrap().len(), 14);
        assert!(g.view(None)["hand"].is_null());
        assert!(g.play(1, &json!({"draw": "pile"}), &mut r).is_err());
        // Dealer must discard first, not draw.
        assert!(g.play(0, &json!({"draw": "pile"}), &mut r).is_err());
        let mut guard = 0;
        while g.outcome().is_none() {
            let s = g.turn;
            assert!(g.bot_move(s, &mut r));
            guard += 1;
            assert!(guard < 1000);
        }
    }

    #[test]
    fn several_hands_add_up_and_the_deal_moves_on() {
        let mut r = crate::games::test_rng(4);
        let mut g = Okey::new(4, &json!({"hands": 4}), &mut r);
        let mut now = 0;
        let mut guard = 0;
        let mut starters = vec![];
        let mut last_hand = 0;
        while g.outcome().is_none() {
            if g.hand_no != last_hand {
                last_hand = g.hand_no;
                starters.push(g.hands.iter().position(|h| h.len() == 15).unwrap());
            }
            if g.pause {
                assert!(g.turn().is_none());
                assert!(g.play(0, &json!({"draw": "pile"}), &mut r).is_err());
                now += 10_000;
                g.tick(now, &mut r);
                g.tick(now + PAUSE_MS, &mut r);
                continue;
            }
            let s = g.turn;
            assert!(g.bot_move(s, &mut r));
            guard += 1;
            assert!(guard < 5000);
        }
        assert_eq!(g.past.len(), 4);
        assert_eq!(starters, vec![0, 1, 2, 3]);
        let o = g.outcome().unwrap();
        assert_eq!(o.scores, g.totals);
        let best = *g.totals.iter().max().unwrap();
        assert!(o.winners.iter().all(|w| g.totals[*w] == best));
        assert!(g.view(Some(0))["last_hand"].is_object());
    }
}
