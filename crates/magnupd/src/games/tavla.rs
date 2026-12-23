//! Tavla: seat 0 moves from point 24 towards 1 (home 1–6), seat 1 from 1 towards 24
//! (home 19–24). The server rolls. Rules: a checker on the bar enters first; a point with
//! two or more of the other side is closed; landing on a single one sends it to the bar;
//! doubles are played four times; as many dice as possible must be used, and when only
//! one can be, the higher one; bearing off once all 15 are home. Winning with the other
//! side having borne off none is a mars and counts 2.
//! Moves: {"roll": true} at the start of a turn, then {"from": p, "to": q} per die, where
//! the bar is 25 (seat 0) or 0 (seat 1) and borne off is 0 (seat 0) or 25 (seat 1).
//! Since 1.6 a whole turn can be sent at once, after the player confirmed it:
//! {"steps": [[p, q], …]}. It is all or nothing: every step must be legal in order and the
//! turn must be over afterwards (every usable die used). The view says `"turn_moves": true`
//! so apps know the server accepts it.

use super::{Game, Outcome};
use rand::rngs::StdRng;
use rand::Rng;
use serde_json::{json, Value};

#[derive(Clone)]
struct Board {
    /// pts[1..=24]: positive = seat 0's checkers, negative = seat 1's.
    pts: [i8; 26],
    bar: [u8; 2],
    off: [u8; 2],
}

/// One checker step: from, to, die used.
type Step = (usize, usize, u8);

impl Board {
    fn start() -> Board {
        let mut pts = [0i8; 26];
        pts[24] = 2;
        pts[13] = 5;
        pts[8] = 3;
        pts[6] = 5;
        pts[1] = -2;
        pts[12] = -5;
        pts[17] = -3;
        pts[19] = -5;
        Board { pts, bar: [0; 2], off: [0; 2] }
    }

    fn mine(&self, s: usize, p: usize) -> u8 {
        let v = self.pts[p];
        if s == 0 {
            v.max(0) as u8
        } else {
            (-v).max(0) as u8
        }
    }

    fn theirs(&self, s: usize, p: usize) -> u8 {
        self.mine(1 - s, p)
    }

    fn all_home(&self, s: usize) -> bool {
        self.bar[s] == 0 && (1..=24).filter(|p| if s == 0 { *p > 6 } else { *p < 19 }).all(|p| self.mine(s, p) == 0)
    }

    fn steps(&self, s: usize, d: u8) -> Vec<Step> {
        let d = d as i32;
        let mut out = Vec::new();
        let open = |p: usize| self.theirs(s, p) <= 1;
        if self.bar[s] > 0 {
            let to = if s == 0 { 25 - d } else { d } as usize;
            if open(to) {
                out.push((if s == 0 { 25 } else { 0 }, to, d as u8));
            }
            return out;
        }
        let home = self.all_home(s);
        for p in 1..=24usize {
            if self.mine(s, p) == 0 {
                continue;
            }
            let t = if s == 0 { p as i32 - d } else { p as i32 + d };
            if (1..=24).contains(&t) {
                if open(t as usize) {
                    out.push((p, t as usize, d as u8));
                }
            } else if home {
                let exact = t == 0 || t == 25;
                // A bigger die bears off the farthest checker only.
                let farthest = if s == 0 { (p + 1..=6).all(|q| self.mine(s, q) == 0) } else { (19..p).all(|q| self.mine(s, q) == 0) };
                if exact || farthest {
                    out.push((p, if s == 0 { 0 } else { 25 }, d as u8));
                }
            }
        }
        out
    }

    /// Plays a step; true if it hit.
    fn apply(&mut self, s: usize, (from, to, _): Step) -> bool {
        let one: i8 = if s == 0 { 1 } else { -1 };
        if from == 25 || from == 0 {
            self.bar[s] -= 1;
        } else {
            self.pts[from] -= one;
        }
        if to == 0 || to == 25 {
            self.off[s] += 1;
            return false;
        }
        let hit = self.theirs(s, to) == 1;
        if hit {
            self.pts[to] = 0;
            self.bar[1 - s] += 1;
        }
        self.pts[to] += one;
        hit
    }

    /// The most dice that can be used from here with `dice` (order free).
    fn best(&self, s: usize, dice: &[u8]) -> usize {
        if dice.is_empty() {
            return 0;
        }
        let mut best = 0;
        let mut tried = Vec::new();
        for (i, d) in dice.iter().enumerate() {
            if tried.contains(d) {
                continue;
            }
            tried.push(*d);
            let rest: Vec<u8> = dice.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, x)| *x).collect();
            for st in self.steps(s, *d) {
                let mut b = self.clone();
                b.apply(s, st);
                best = best.max(1 + b.best(s, &rest));
                if best == dice.len() {
                    return best;
                }
            }
        }
        best
    }

    fn pips(&self, s: usize) -> u32 {
        let mut n = self.bar[s] as u32 * 25;
        for p in 1..=24 {
            let dist = if s == 0 { p } else { 25 - p } as u32;
            n += self.mine(s, p) as u32 * dist;
        }
        n
    }
}

#[derive(Clone)]
pub struct Tavla {
    b: Board,
    turn: usize,
    rolled: Option<[u8; 2]>,
    dice: Vec<u8>,
    /// The opening roll: one die each.
    opening: [u8; 2],
    last: Vec<(usize, usize)>,
    note: Option<String>,
    resigned: Option<usize>,
}

impl Tavla {
    pub fn new(rng: &mut StdRng) -> Tavla {
        // Each rolls one die; the higher starts and plays those two dice.
        let (a, b) = loop {
            let a = rng.random_range(1..=6u8);
            let b = rng.random_range(1..=6u8);
            if a != b {
                break (a, b);
            }
        };
        let turn = if a > b { 0 } else { 1 };
        let mut t = Tavla { b: Board::start(), turn, rolled: Some([a, b]), dice: vec![a, b], opening: [a, b], last: vec![], note: None, resigned: None };
        t.skip_if_stuck();
        t
    }

    /// Legal next steps for the side to move, honouring "use as many dice as possible"
    /// and "the higher one when only one can be used".
    fn legal(&self) -> Vec<Step> {
        if self.rolled.is_none() || self.dice.is_empty() {
            return vec![];
        }
        let s = self.turn;
        let best = self.b.best(s, &self.dice);
        if best == 0 {
            return vec![];
        }
        let mut out = Vec::new();
        let mut seen = Vec::new();
        for (i, d) in self.dice.iter().enumerate() {
            if seen.contains(d) {
                continue;
            }
            seen.push(*d);
            let rest: Vec<u8> = self.dice.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, x)| *x).collect();
            for st in self.b.steps(s, *d) {
                let mut b = self.b.clone();
                b.apply(s, st);
                if 1 + b.best(s, &rest) == best {
                    out.push(st);
                }
            }
        }
        if best == 1 && self.dice.len() == 2 && self.dice[0] != self.dice[1] {
            let hi = *self.dice.iter().max().unwrap();
            if out.iter().any(|st| st.2 == hi) {
                out.retain(|st| st.2 == hi);
            }
        }
        out
    }

    fn skip_if_stuck(&mut self) {
        if self.rolled.is_some() && !self.dice.is_empty() && self.legal().is_empty() {
            let r = self.rolled.unwrap();
            self.note = Some(tx!("game.tavla.no_moves", a = r[0], b = r[1]));
            self.end_turn();
        }
    }

    /// One step by the side to move; the turn ends when no die is left or none can be used.
    fn step(&mut self, seat: usize, from: usize, to: usize) -> Result<(), String> {
        let legal = self.legal();
        // When several dice reach the same place (bearing off), use the smallest.
        let st = legal.iter().filter(|st| st.0 == from && st.1 == to).min_by_key(|st| st.2).copied().ok_or(tx!("game.err.illegal_move"))?;
        self.b.apply(seat, st);
        if let Some(i) = self.dice.iter().position(|d| *d == st.2) {
            self.dice.remove(i);
        }
        self.last.push((from, to));
        if self.b.off[seat] == 15 {
            self.dice.clear();
            return Ok(());
        }
        if self.dice.is_empty() || self.legal().is_empty() {
            self.end_turn();
        }
        Ok(())
    }

    /// A whole confirmed turn: all steps or none.
    fn play_turn(&mut self, seat: usize, steps: &[Value]) -> Result<(), String> {
        if steps.is_empty() || steps.len() > 4 {
            return Err(tx!("game.err.bad_move_short"));
        }
        let mut next = self.clone();
        for st in steps {
            let a = st.as_array().filter(|a| a.len() == 2).ok_or(tx!("game.err.bad_move_short"))?;
            let from = a[0].as_u64().ok_or(tx!("game.err.bad_move_short"))? as usize;
            let to = a[1].as_u64().ok_or(tx!("game.err.bad_move_short"))? as usize;
            if next.turn != seat || next.rolled.is_none() || next.b.off[seat] == 15 {
                return Err(tx!("game.tavla.err.too_many"));
            }
            next.step(seat, from, to)?;
        }
        if next.turn == seat && next.b.off[seat] < 15 {
            return Err(tx!("game.tavla.err.not_all_dice"));
        }
        *self = next;
        Ok(())
    }

    fn end_turn(&mut self) {
        self.turn = 1 - self.turn;
        self.rolled = None;
        self.dice.clear();
    }
}

impl Game for Tavla {
    fn view(&self, seat: Option<usize>) -> Value {
        let legal: Vec<[usize; 2]> = if seat == Some(self.turn) && self.resigned.is_none() { self.legal().iter().map(|st| [st.0, st.1]).collect() } else { vec![] };
        json!({
            "points": &self.b.pts[1..=24],
            "bar": self.b.bar,
            "off": self.b.off,
            "turn": self.turn,
            "rolled": self.rolled,
            "dice": self.dice,
            "opening": self.opening,
            "need_roll": self.rolled.is_none() && self.outcome().is_none(),
            "legal": legal,
            "last": self.last,
            "note": self.note,
            "pips": [self.b.pips(0), self.b.pips(1)],
            "turn_moves": true,
        })
    }

    fn play(&mut self, seat: usize, mv: &Value, rng: &mut StdRng) -> Result<(), String> {
        if seat != self.turn {
            return Err(tx!("game.err.not_your_turn"));
        }
        if mv["roll"].as_bool() == Some(true) {
            if self.rolled.is_some() {
                return Err(tx!("game.tavla.err.rolled"));
            }
            let a = rng.random_range(1..=6u8);
            let b = rng.random_range(1..=6u8);
            self.rolled = Some([a, b]);
            self.dice = if a == b { vec![a; 4] } else { vec![a, b] };
            self.last.clear();
            self.note = None;
            self.skip_if_stuck();
            return Ok(());
        }
        if self.rolled.is_none() {
            return Err(tx!("game.tavla.err.roll_first"));
        }
        if let Some(steps) = mv["steps"].as_array() {
            return self.play_turn(seat, steps);
        }
        let from = mv["from"].as_u64().ok_or(tx!("game.err.bad_move_short"))? as usize;
        let to = mv["to"].as_u64().ok_or(tx!("game.err.bad_move_short"))? as usize;
        self.step(seat, from, to)
    }

    fn turn(&self) -> Option<usize> {
        self.outcome().is_none().then_some(self.turn)
    }

    fn outcome(&self) -> Option<Outcome> {
        if let Some(r) = self.resigned {
            return Some(Outcome { winners: vec![1 - r], draw: false, scores: vec![], reason: tx!("game.reason.opponent_left") });
        }
        let w = (0..2).find(|s| self.b.off[*s] == 15)?;
        let mars = self.b.off[1 - w] == 0;
        let mut scores = vec![0, 0];
        scores[w] = if mars { 2 } else { 1 };
        Some(Outcome { winners: vec![w], draw: false, scores, reason: if mars { tx!("game.tavla.gammon") } else { tx!("game.reason.over") } })
    }

    fn resign(&mut self, seat: usize) {
        self.resigned = Some(seat);
    }

    fn bot_move(&mut self, seat: usize, rng: &mut StdRng) -> bool {
        if self.turn != seat {
            return false;
        }
        if self.rolled.is_none() {
            return self.play(seat, &json!({"roll": true}), rng).is_ok();
        }
        let legal = self.legal();
        let Some(st) = legal.first().copied() else { return false };
        self.play(seat, &json!({"from": st.0, "to": st.1}), rng).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_bar_hits_and_closed_points() {
        let mut r = crate::games::test_rng(5);
        let mut t = Tavla::new(&mut r);
        let s = t.turn;
        assert!(t.rolled.is_some());
        assert!(!t.legal().is_empty());
        assert!(t.play(1 - s, &json!({"roll": true}), &mut r).is_err());
        // A hit sends the checker to the bar, which must enter first.
        let mut b = Board::start();
        b.pts = [0; 26];
        b.pts[10] = 1;
        b.pts[7] = -1;
        assert!(b.apply(0, (10, 7, 3)));
        assert_eq!(b.bar[1], 1);
        let st = b.steps(1, 4);
        assert!(st.iter().all(|x| x.0 == 0));
        // Closed point: two of the other side. Seat 1 enters on point = die.
        b.pts[3] = 2;
        assert!(b.steps(1, 3).is_empty());
        assert_eq!(b.steps(1, 4), vec![(0, 4, 4)]);
    }

    #[test]
    fn higher_die_rule_and_bearing_off_and_mars() {
        let mut t = Tavla::new(&mut crate::games::test_rng(1));
        t.b.pts = [0; 26];
        t.b.bar = [0; 2];
        t.b.off = [13, 0];
        t.b.pts[2] = 1;
        t.b.pts[1] = 1;
        t.b.pts[20] = -15;
        t.turn = 0;
        t.rolled = Some([6, 1]);
        t.dice = vec![6, 1];
        // 6 bears off from the 2 point (farthest), 1 from the 1 point: both dice used.
        let legal = t.legal();
        assert!(legal.contains(&(2, 0, 6)));
        t.play(0, &json!({"from": 2, "to": 0}), &mut crate::games::test_rng(1)).unwrap();
        t.play(0, &json!({"from": 1, "to": 0}), &mut crate::games::test_rng(1)).unwrap();
        let o = t.outcome().unwrap();
        assert_eq!(o.winners, vec![0]);
        assert_eq!(crate::i18n::render_text(&o.reason, crate::i18n::TR), "Mars!");
        assert_eq!(o.scores, vec![2, 0]);

        // Only one die usable: the higher must be played.
        let mut t = Tavla::new(&mut crate::games::test_rng(2));
        t.b.pts = [0; 26];
        t.b.bar = [0; 2];
        t.b.pts[13] = 1;
        t.b.pts[8] = -2; // 13-5 closed
        t.b.pts[2] = -2; // 13-6-5: 7 → 2 closed
        t.b.pts[12] = -2; // 13-1 closed
        t.b.pts[1] = -9;
        t.turn = 0;
        t.rolled = Some([6, 5]);
        t.dice = vec![6, 5];
        let legal = t.legal();
        assert_eq!(legal, vec![(13, 7, 6)]);
    }

    #[test]
    fn a_whole_game_ends() {
        let mut r = crate::games::test_rng(9);
        let mut t = Tavla::new(&mut r);
        let mut guard = 0;
        while t.outcome().is_none() {
            let s = t.turn;
            assert!(t.bot_move(s, &mut r) || t.outcome().is_some(), "stuck at move {guard}");
            guard += 1;
            assert!(guard < 5000);
        }
        let total: u8 = t.b.off.iter().sum();
        assert!(total >= 15);
    }

    #[test]
    fn a_whole_turn_at_once() {
        let mut r = crate::games::test_rng(3);
        let mut t = Tavla::new(&mut r);
        t.b = Board::start();
        t.turn = 0;
        t.rolled = Some([3, 1]);
        t.dice = vec![3, 1];
        t.last.clear();
        assert_eq!(t.view(Some(0))["turn_moves"], true);
        // Half a turn is refused and changes nothing.
        let before = t.b.pts;
        assert!(t.play(0, &json!({"steps": [[8, 5]]}), &mut r).is_err());
        assert_eq!(t.b.pts, before);
        assert_eq!(t.dice, vec![3, 1]);
        // An illegal step in the middle is refused as a whole.
        assert!(t.play(0, &json!({"steps": [[8, 5], [24, 20]]}), &mut r).is_err());
        assert_eq!(t.b.pts, before);
        // Too many steps.
        assert!(t.play(0, &json!({"steps": [[8, 5], [6, 5], [6, 5]]}), &mut r).is_err());
        // The classic 3-1: make the 5 point.
        t.play(0, &json!({"steps": [[8, 5], [6, 5]]}), &mut r).unwrap();
        assert_eq!(t.b.pts[5], 2);
        assert_eq!(t.turn, 1);
        assert!(t.rolled.is_none());
        assert_eq!(t.last, vec![(8, 5), (6, 5)]);
        // The other side cannot send a turn before rolling; single steps still work.
        assert!(t.play(1, &json!({"steps": [[1, 2]]}), &mut r).is_err());
        t.play(1, &json!({"roll": true}), &mut r).unwrap();
        let st = t.legal()[0];
        t.play(1, &json!({"from": st.0, "to": st.1}), &mut r).unwrap();
    }
}
