//! Dama (Türk daması, karar 0048 §E): 8×8, 16 men each on the second and third rows from
//! each side (rows 1 and 8 empty). White (seat 0) starts. Men move one square forward or
//! sideways; kings (dama) move any distance in the four straight directions. Capturing is
//! by jumping straight over an enemy piece (a man forward or sideways, a king from any
//! distance, landing on any empty square beyond) and is compulsory; the sequence that
//! captures the most pieces must be chosen (ties: the player chooses). Captured pieces are
//! taken off at once, so their squares can be crossed again in the same move; a king may
//! not turn back 180° between two jumps. A man that ends its move on the last row becomes
//! a king (a man reaching it in the middle of a capture goes on capturing as a man).
//! The side with no legal move loses (no pieces, or blocked).
//! Draws: one king each and nothing else, 50 moves each without a capture or a man move,
//! the same position three times, or by agreement.
//! Moves: {"path": ["c3", "c4"]} (every landing square of a capture in order), or
//! {"from": "c3", "to": "c4"} when only one legal move goes there; {"draw": "offer"|
//! "accept"|"decline"}.

use super::{Game, Outcome};
use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use serde_json::{json, Value};
use std::collections::HashMap;

/// A square's content: 0 empty, 1 white man, 2 white king, -1 black man, -2 black king.
type Board = [i8; 64];

pub fn name(s: usize) -> String {
    format!("{}{}", (b'a' + (s % 8) as u8) as char, s / 8 + 1)
}

fn parse(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    if b.len() != 2 || !(b'a'..=b'h').contains(&b[0]) || !(b'1'..=b'8').contains(&b[1]) {
        return None;
    }
    Some(((b[1] - b'1') * 8 + (b[0] - b'a')) as usize)
}

/// One legal move: the squares it passes (from, landings…) and the pieces it takes.
#[derive(Debug, Clone, PartialEq)]
pub struct Mv {
    pub path: Vec<usize>,
    pub taken: Vec<usize>,
}

const DIRS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

fn at(r: i32, c: i32) -> Option<usize> {
    ((0..8).contains(&r) && (0..8).contains(&c)).then(|| (r * 8 + c) as usize)
}

fn side_of(p: i8) -> Option<usize> {
    match p {
        1 | 2 => Some(0),
        -1 | -2 => Some(1),
        _ => None,
    }
}

pub fn start_board() -> Board {
    let mut b = [0i8; 64];
    for c in 0..8 {
        for r in [1, 2] {
            b[r * 8 + c] = 1;
        }
        for r in [5, 6] {
            b[r * 8 + c] = -1;
        }
    }
    b
}

/// Every legal move of `side` (maximum capture applied).
pub fn legal(b: &Board, side: usize) -> Vec<Mv> {
    // Flying kings can make the number of capture sequences explode (a constructed
    // position with two kings and 16 men has about 900 000 search nodes and 58 000
    // sequences that all take 16), so the search is memoised on (square, pieces taken,
    // last direction), only the sequences that take the most are enumerated, and both
    // the remembered states and the moves returned are capped. Normal games stay far
    // below the caps, where the result is exactly the full rule.
    let mut ctx = CapCtx { memo: HashMap::new() };
    let mut best: Vec<(usize, u8)> = Vec::new();
    for s in 0..64 {
        if side_of(b[s]) == Some(side) {
            let mut bb = *b;
            let piece = bb[s];
            bb[s] = 0;
            let v = ctx.best(&mut bb, piece, s, None, 0);
            if v > 0 {
                best.push((s, v));
            }
        }
    }
    if let Some(max) = best.iter().map(|x| x.1).max() {
        let mut caps = Vec::new();
        for (s, v) in best {
            if v == max {
                let mut bb = *b;
                let piece = bb[s];
                bb[s] = 0;
                ctx.enumerate(&mut bb, piece, s, None, 0, max, &mut vec![s], &mut vec![], &mut caps);
            }
        }
        caps.dedup();
        return caps;
    }
    let mut out = Vec::new();
    let fwd = if side == 0 { 1 } else { -1 };
    for s in 0..64 {
        if side_of(b[s]) != Some(side) {
            continue;
        }
        let (r, c) = ((s / 8) as i32, (s % 8) as i32);
        if b[s].abs() == 1 {
            for (dr, dc) in [(fwd, 0), (0, 1), (0, -1)] {
                if let Some(t) = at(r + dr, c + dc) {
                    if b[t] == 0 {
                        out.push(Mv { path: vec![s, t], taken: vec![] });
                    }
                }
            }
        } else {
            for (dr, dc) in DIRS {
                let (mut rr, mut cc) = (r + dr, c + dc);
                while let Some(t) = at(rr, cc) {
                    if b[t] != 0 {
                        break;
                    }
                    out.push(Mv { path: vec![s, t], taken: vec![] });
                    rr += dr;
                    cc += dc;
                }
            }
        }
    }
    out
}

/// Remembered capture-search states per [`legal`] call, at most this many.
const CAP_STATES: usize = 200_000;
/// Capture moves returned by [`legal`], at most this many (all of them take the most).
pub const MAX_CAPTURE_MOVES: usize = 256;

/// The jumps open to `piece` (lifted off the board, now at `s`): (square jumped, landing
/// square, direction). A man jumps forward or sideways over a neighbour; a king from any
/// distance, landing on any empty square beyond, never turning back 180°.
fn jumps(b: &mut Board, piece: i8, s: usize, last: Option<(i32, i32)>) -> Vec<(usize, usize, (i32, i32))> {
    let side = side_of(piece).unwrap();
    let (r, c) = ((s / 8) as i32, (s % 8) as i32);
    let mut out = Vec::new();
    if piece.abs() == 1 {
        let fwd = if side == 0 { 1 } else { -1 };
        for (dr, dc) in [(fwd, 0), (0, 1), (0, -1)] {
            let (Some(over), Some(land)) = (at(r + dr, c + dc), at(r + 2 * dr, c + 2 * dc)) else { continue };
            if side_of(b[over]) == Some(1 - side) && b[land] == 0 {
                out.push((over, land, (dr, dc)));
            }
        }
    } else {
        for (dr, dc) in DIRS {
            if last == Some((-dr, -dc)) {
                continue; // no 180° turn
            }
            let (mut rr, mut cc) = (r + dr, c + dc);
            while let Some(t) = at(rr, cc) {
                if b[t] == 0 {
                    rr += dr;
                    cc += dc;
                    continue;
                }
                if side_of(b[t]) == Some(1 - side) {
                    let was = b[t];
                    b[t] = 0;
                    let (mut lr, mut lc) = (rr + dr, cc + dc);
                    while let Some(land) = at(lr, lc) {
                        if b[land] != 0 {
                            break;
                        }
                        out.push((t, land, (dr, dc)));
                        lr += dr;
                        lc += dc;
                    }
                    b[t] = was;
                }
                break;
            }
        }
    }
    out
}

fn dir_key(last: Option<(i32, i32)>) -> u8 {
    last.and_then(|d| DIRS.iter().position(|x| *x == d)).map_or(4, |i| i as u8)
}

/// Memoised capture search: the most pieces the lifted `piece` can still take from a
/// state. A state is (square, pieces taken so far as a bit set, last direction); taken
/// pieces are already off the board.
struct CapCtx {
    memo: HashMap<(u8, u64, u8), u8>,
}

impl CapCtx {
    fn best(&mut self, b: &mut Board, piece: i8, s: usize, last: Option<(i32, i32)>, taken: u64) -> u8 {
        let key = (s as u8, taken, dir_key(last));
        if let Some(v) = self.memo.get(&key) {
            return *v;
        }
        if self.memo.len() >= CAP_STATES {
            // Over the cap no new state is opened (it counts as "no more captures"); the
            // ones already open finish and are remembered, so enumerate sees the same values.
            return 0;
        }
        let mut most = 0;
        for (over, land, d) in jumps(b, piece, s, last) {
            let was = b[over];
            b[over] = 0;
            most = most.max(1 + self.best(b, piece, land, Some(d), taken | 1 << over));
            b[over] = was;
        }
        self.memo.insert(key, most);
        most
    }

    /// Every sequence from this state that takes `need` more pieces (until the cap).
    #[allow(clippy::too_many_arguments)]
    fn enumerate(&mut self, b: &mut Board, piece: i8, s: usize, last: Option<(i32, i32)>, taken: u64, need: u8, path: &mut Vec<usize>, took: &mut Vec<usize>, out: &mut Vec<Mv>) {
        if need == 0 {
            if !took.is_empty() && out.len() < MAX_CAPTURE_MOVES {
                out.push(Mv { path: path.clone(), taken: took.clone() });
            }
            return;
        }
        for (over, land, d) in jumps(b, piece, s, last) {
            if out.len() >= MAX_CAPTURE_MOVES {
                return;
            }
            let was = b[over];
            b[over] = 0;
            if 1 + self.best(b, piece, land, Some(d), taken | 1 << over) == need {
                path.push(land);
                took.push(over);
                self.enumerate(b, piece, land, Some(d), taken | 1 << over, need - 1, path, took, out);
                took.pop();
                path.pop();
            }
            b[over] = was;
        }
    }
}

/// Plays a legal move on the board; returns whether a man was crowned.
pub fn apply(b: &mut Board, m: &Mv) -> bool {
    let from = m.path[0];
    let to = *m.path.last().unwrap();
    let piece = b[from];
    b[from] = 0;
    for t in &m.taken {
        b[*t] = 0;
    }
    let last_row = if piece > 0 { 7 } else { 0 };
    if piece.abs() == 1 && to / 8 == last_row {
        b[to] = piece * 2;
        return true;
    }
    b[to] = piece;
    false
}

fn notation(m: &Mv) -> String {
    let sep = if m.taken.is_empty() { "-" } else { "x" };
    m.path.iter().map(|s| name(*s)).collect::<Vec<_>>().join(sep)
}

/// Material and position from white's side (for the computer player).
fn eval(b: &Board) -> i32 {
    let mut v = 0;
    for (s, p) in b.iter().enumerate() {
        let r = (s / 8) as i32;
        let c = (s % 8) as i32;
        let centre = 3 - (c - 3).abs().min((c - 4).abs());
        v += match *p {
            1 => 100 + r * 6 + centre,
            2 => 330,
            -1 => -(100 + (7 - r) * 6 + centre),
            -2 => -330,
            _ => 0,
        };
    }
    v
}

fn search(b: &Board, side: usize, depth: u32, mut alpha: i32, beta: i32, nodes: &mut u32) -> i32 {
    *nodes += 1;
    let moves = legal(b, side);
    if moves.is_empty() {
        return -100_000 - depth as i32;
    }
    if depth == 0 || *nodes > 30_000 {
        let e = eval(b);
        return if side == 0 { e } else { -e };
    }
    let mut best = i32::MIN + 1;
    for m in &moves {
        let mut nb = *b;
        apply(&mut nb, m);
        let v = -search(&nb, 1 - side, depth - 1, -beta, -alpha, nodes);
        if v > best {
            best = v;
        }
        if best > alpha {
            alpha = best;
        }
        if alpha >= beta {
            break;
        }
    }
    best
}

/// The computer's choice: a short alpha-beta search, ties broken at random.
pub fn best_move(b: &Board, side: usize, depth: u32, rng: &mut StdRng) -> Option<Mv> {
    let mut moves = legal(b, side);
    moves.shuffle(rng);
    if moves.len() <= 1 {
        return moves.pop();
    }
    let mut nodes = 0;
    let mut best: Option<(i32, Mv)> = None;
    for m in moves {
        let mut nb = *b;
        apply(&mut nb, &m);
        let v = -search(&nb, 1 - side, depth, -1_000_000, 1_000_000, &mut nodes);
        if best.as_ref().is_none_or(|(bv, _)| v > *bv) {
            best = Some((v, m));
        }
    }
    best.map(|(_, m)| m)
}

pub struct Dama {
    board: Board,
    /// 0: white to move.
    side: usize,
    history: Vec<String>,
    last: Option<Mv>,
    /// Positions seen (board + side), for the threefold repetition.
    keys: Vec<(Board, usize)>,
    /// Plies since the last capture or man move.
    quiet: u32,
    draw_offer: Option<usize>,
    result: Option<Outcome>,
    /// How far the computer looks ahead (plies after its own move).
    pub depth: u32,
}

impl Default for Dama {
    fn default() -> Self {
        Self::new()
    }
}

impl Dama {
    pub fn new() -> Dama {
        let board = start_board();
        Dama { board, side: 0, history: Vec::new(), last: None, keys: vec![(board, 0)], quiet: 0, draw_offer: None, result: None, depth: 3 }
    }

    #[cfg(test)]
    pub fn from_board(board: Board, side: usize) -> Dama {
        Dama { board, side, history: Vec::new(), last: None, keys: vec![(board, side)], quiet: 0, draw_offer: None, result: None, depth: 3 }
    }

    fn count(&self, side: usize) -> (usize, usize) {
        let men = self.board.iter().filter(|p| side_of(**p) == Some(side) && p.abs() == 1).count();
        let kings = self.board.iter().filter(|p| side_of(**p) == Some(side) && p.abs() == 2).count();
        (men, kings)
    }

    fn settle(&mut self) {
        let side = self.side;
        if legal(&self.board, side).is_empty() {
            let (m, k) = self.count(side);
            let reason = if m + k == 0 { tx!("game.dama.all_taken") } else { tx!("game.dama.no_moves") };
            self.result = Some(Outcome { winners: vec![1 - side], draw: false, scores: vec![], reason });
            return;
        }
        let (wm, wk) = self.count(0);
        let (bm, bk) = self.count(1);
        let draw = if wm == 0 && bm == 0 && wk == 1 && bk == 1 {
            Some(tx!("game.dama.two_kings"))
        } else if self.quiet >= 100 {
            Some(tx!("game.chess.fifty_moves"))
        } else if self.keys.iter().filter(|k| **k == (self.board, side)).count() >= 3 {
            Some(tx!("game.chess.threefold"))
        } else {
            None
        };
        if let Some(r) = draw {
            self.result = Some(Outcome { winners: vec![], draw: true, scores: vec![], reason: r });
        }
    }

    fn play_move(&mut self, m: Mv) {
        let man = self.board[m.path[0]].abs() == 1;
        let crowned = apply(&mut self.board, &m);
        let mut note = notation(&m);
        if crowned {
            note.push('D');
        }
        self.quiet = if man || !m.taken.is_empty() { 0 } else { self.quiet + 1 };
        self.history.push(note);
        self.last = Some(m);
        self.side = 1 - self.side;
        self.keys.push((self.board, self.side));
        self.draw_offer = None;
        self.settle();
    }
}

fn mv_json(m: &Mv) -> Value {
    json!({"path": m.path.iter().map(|s| name(*s)).collect::<Vec<_>>(), "taken": m.taken.iter().map(|s| name(*s)).collect::<Vec<_>>()})
}

impl Game for Dama {
    fn view(&self, seat: Option<usize>) -> Value {
        let board: Vec<Option<&str>> = self
            .board
            .iter()
            .map(|p| match *p {
                1 => Some("w"),
                2 => Some("W"),
                -1 => Some("b"),
                -2 => Some("B"),
                _ => None,
            })
            .collect();
        let mine = seat == Some(self.side) && self.result.is_none();
        let moves: Vec<Value> = if mine { legal(&self.board, self.side).iter().map(mv_json).collect() } else { vec![] };
        let (wm, wk) = self.count(0);
        let (bm, bk) = self.count(1);
        json!({
            "board": board,
            "white": self.side == 0,
            "last": self.last.as_ref().map(mv_json),
            "history": self.history,
            "moves": moves,
            "must_capture": legal(&self.board, self.side).first().is_some_and(|m| !m.taken.is_empty()),
            "pieces": [[wm, wk], [bm, bk]],
            "quiet": self.quiet,
            "draw_offer": self.draw_offer,
        })
    }

    fn play(&mut self, seat: usize, mv: &Value, _rng: &mut StdRng) -> Result<(), String> {
        if let Some(d) = mv["draw"].as_str() {
            return match d {
                "offer" if self.draw_offer.is_none() => {
                    self.draw_offer = Some(seat);
                    Ok(())
                }
                "offer" => Err(tx!("game.dama.err.offered")),
                "accept" if self.draw_offer == Some(1 - seat) => {
                    self.result = Some(Outcome { winners: vec![], draw: true, scores: vec![], reason: tx!("game.chess.agreed_draw") });
                    Ok(())
                }
                "decline" if self.draw_offer == Some(1 - seat) => {
                    self.draw_offer = None;
                    Ok(())
                }
                _ => Err(tx!("game.chess.err.no_offer")),
            };
        }
        if seat != self.side {
            return Err(tx!("game.err.not_your_turn"));
        }
        let legal = legal(&self.board, self.side);
        let m = if let Some(p) = mv["path"].as_array() {
            let path: Vec<usize> = p.iter().map(|x| x.as_str().and_then(parse)).collect::<Option<_>>().ok_or(tx!("game.err.bad_square"))?;
            legal.into_iter().find(|m| m.path == path)
        } else {
            let from = mv["from"].as_str().and_then(parse).ok_or(tx!("game.err.bad_square"))?;
            let to = mv["to"].as_str().and_then(parse).ok_or(tx!("game.err.bad_square"))?;
            let fits: Vec<Mv> = legal.iter().filter(|m| m.path[0] == from && m.path.last() == Some(&to)).cloned().collect();
            if fits.len() > 1 {
                return Err(tx!("game.dama.err.ambiguous"));
            }
            if fits.is_empty() && legal.first().is_some_and(|m| !m.taken.is_empty()) {
                let n = legal[0].taken.len();
                return Err(if n == 1 { tx!("game.dama.err.must_capture") } else { tx!("game.dama.err.max_capture", n = n) });
            }
            fits.into_iter().next()
        };
        let m = m.ok_or(tx!("game.err.illegal_move"))?;
        self.play_move(m);
        Ok(())
    }

    fn turn(&self) -> Option<usize> {
        self.result.is_none().then_some(self.side)
    }

    fn waiting(&self) -> Vec<usize> {
        match (self.result.is_none(), self.draw_offer) {
            (true, Some(s)) if s == self.side => vec![self.side, 1 - s],
            (true, _) => vec![self.side],
            _ => vec![],
        }
    }

    fn outcome(&self) -> Option<Outcome> {
        self.result.clone()
    }

    fn resign(&mut self, seat: usize) {
        if self.result.is_none() {
            self.result = Some(Outcome { winners: vec![1 - seat], draw: false, scores: vec![], reason: if seat == 0 { tx!("game.chess.white_resigned") } else { tx!("game.chess.black_resigned") } });
        }
    }

    fn bot_move(&mut self, seat: usize, rng: &mut StdRng) -> bool {
        if seat != self.side || self.result.is_some() {
            return false;
        }
        match best_move(&self.board, seat, self.depth, rng) {
            Some(m) => {
                self.play_move(m);
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::i18n::PipeTr;
    use super::*;

    /// The exhaustive search that `legal` replaced (every capture sequence), as the
    /// reference for small positions.
    #[allow(clippy::too_many_arguments)]
    fn captures_naive(b: &mut Board, piece: i8, s: usize, last: Option<(i32, i32)>, path: &mut Vec<usize>, taken: &mut Vec<usize>, out: &mut Vec<Mv>, nodes: &mut usize) {
        *nodes += 1;
        let js = jumps(b, piece, s, last);
        for (over, land, d) in &js {
            let was = b[*over];
            b[*over] = 0;
            path.push(*land);
            taken.push(*over);
            captures_naive(b, piece, *land, Some(*d), path, taken, out, nodes);
            taken.pop();
            path.pop();
            b[*over] = was;
        }
        if js.is_empty() && !taken.is_empty() {
            out.push(Mv { path: path.clone(), taken: taken.clone() });
        }
    }

    fn naive_legal_captures(b: &Board, side: usize, nodes: &mut usize) -> Vec<Mv> {
        let mut caps = Vec::new();
        for s in 0..64 {
            if side_of(b[s]) == Some(side) {
                let mut bb = *b;
                let piece = bb[s];
                bb[s] = 0;
                captures_naive(&mut bb, piece, s, None, &mut vec![s], &mut vec![], &mut caps, nodes);
            }
        }
        if let Some(max) = caps.iter().map(|m| m.taken.len()).max() {
            caps.retain(|m| m.taken.len() == max);
        }
        caps
    }

    fn board(rows: [&str; 8]) -> Board {
        let mut b = [0i8; 64];
        for (i, row) in rows.iter().enumerate() {
            for (c, ch) in row.bytes().enumerate() {
                b[(7 - i) * 8 + c] = match ch {
                    b'o' => 1,
                    b'K' => 2,
                    b'x' => -1,
                    b'X' => -2,
                    _ => 0,
                };
            }
        }
        b
    }

    #[test]
    fn capture_search_matches_the_full_rule() {
        use rand::{Rng, SeedableRng};
        let mut r = StdRng::seed_from_u64(7);
        let mut compared = 0;
        for _ in 0..600 {
            let mut b = [0i8; 64];
            for _ in 0..r.random_range(2..14) {
                let s = r.random_range(0..64);
                b[s] = [1, 2, -1, -2, -1, 1][r.random_range(0..6)];
            }
            for side in 0..2 {
                let mut nodes = 0;
                let mut want = naive_legal_captures(&b, side, &mut nodes);
                if want.len() > MAX_CAPTURE_MOVES {
                    continue;
                }
                let mut got: Vec<Mv> = legal(&b, side).into_iter().filter(|m| !m.taken.is_empty()).collect();
                let key = |m: &Mv| (m.path.clone(), m.taken.clone());
                want.sort_by_key(key);
                got.sort_by_key(key);
                assert_eq!(got, want, "{b:?}");
                compared += usize::from(!want.is_empty());
            }
        }
        assert!(compared > 50, "{compared}");
    }

    #[test]
    fn many_flying_kings_stay_bounded() {
        // Two white kings facing 16 black men: the exhaustive search needs ~900 000 nodes
        // and finds ~58 000 sequences that each take all 16.
        let b = board(["...x..x.", "..x..x..", ".x..x.Kx", "..x...xK", "...x....", "xx..x..x", "..x.....", "...x...."]);
        let t = std::time::Instant::now();
        let m = legal(&b, 0);
        let took = t.elapsed();
        assert!(!m.is_empty() && m.len() <= MAX_CAPTURE_MOVES, "{}", m.len());
        assert!(m.iter().all(|m| m.taken.len() == 16));
        for mv in &m {
            let mut bb = b;
            apply(&mut bb, mv);
            assert!(bb.iter().all(|p| *p >= 0), "every black man is taken");
        }
        assert!(took < std::time::Duration::from_secs(2), "{took:?}");
        // Four kings among men on every other square: still bounded.
        let b = board(["K.x.x.x.", ".x.x.x.x", "x.K.x.x.", ".x.x.x.x", "x.x.K.x.", ".x.x.x.x", "x.x.x.K.", "........"]);
        let t = std::time::Instant::now();
        let m = legal(&b, 0);
        assert!(m.len() <= MAX_CAPTURE_MOVES);
        assert!(t.elapsed() < std::time::Duration::from_secs(5), "{:?}", t.elapsed());
        // The computer player still answers in such a position.
        let t = std::time::Instant::now();
        let r = &mut crate::games::test_rng(1);
        assert!(best_move(&b, 0, 2, r).is_some());
        assert!(t.elapsed() < std::time::Duration::from_secs(20), "{:?}", t.elapsed());
    }

    fn sq(s: &str) -> usize {
        parse(s).unwrap()
    }

    fn empty() -> Board {
        [0; 64]
    }

    #[test]
    fn opening_moves_and_sideways() {
        let b = start_board();
        let m = legal(&b, 0);
        // Only the third-row men can step forward (8); nobody can go sideways at the start.
        assert_eq!(m.len(), 8);
        assert!(m.iter().all(|m| m.path[1] / 8 == 3));
        let mut g = Dama::new();
        let r = &mut crate::games::test_rng(1);
        assert!(g.play(1, &json!({"from": "a6", "to": "a5"}), r).is_err());
        g.play(0, &json!({"from": "d3", "to": "d4"}), r).unwrap();
        assert!(g.play(1, &json!({"from": "d6", "to": "d7"}), r).is_err(), "no backwards");
        g.play(1, &json!({"from": "d6", "to": "d5"}), r).unwrap();
        // White must take d5 and then d7 (d6 is empty now): two pieces, the most.
        assert!(g.view(Some(0))["must_capture"].as_bool().unwrap());
        assert!(g.play(0, &json!({"from": "a3", "to": "a4"}), r).unwrap_err().pipe_tr().contains("2 taş"));
        assert!(g.play(0, &json!({"path": ["d4", "d6"]}), r).is_err());
        g.play(0, &json!({"path": ["d4", "d6", "d8"]}), r).unwrap();
        assert_eq!(g.history, vec!["d3-d4", "d6-d5", "d4xd6xd8D"]);
        assert_eq!(g.count(1), (14, 0));
        assert_eq!(g.count(0), (15, 1));
    }

    #[test]
    fn maximum_capture_is_compulsory() {
        let mut b = empty();
        // The man on c3 can take one forward (c4) or two going right then up (d3, e4).
        b[sq("c3")] = 1;
        b[sq("c4")] = -1; // forward: one
        b[sq("d3")] = -1; // right: d3 then f3→ f4? sideways chain
        b[sq("e4")] = -1;
        b[sq("h8")] = -1;
        let m = legal(&b, 0);
        assert!(m.iter().all(|m| m.taken.len() == 2), "{m:?}");
        assert_eq!(m[0].path, vec![sq("c3"), sq("e3"), sq("e5")]);
    }

    #[test]
    fn kings_fly_and_do_not_turn_back() {
        let mut b = empty();
        b[sq("a1")] = 2;
        b[sq("a5")] = -1;
        b[sq("h8")] = -1;
        let m = legal(&b, 0);
        // Lands on a6, a7 or a8.
        assert_eq!(m.len(), 3);
        assert!(m.iter().all(|m| m.taken == vec![sq("a5")]));
        // A king cannot capture back over the square it came from: a1 takes a3, and a
        // piece behind on a? Turning back would need the 180° turn.
        let mut b = empty();
        b[sq("d4")] = 2;
        b[sq("d6")] = -1;
        b[sq("d2")] = -1;
        b[sq("h8")] = -1;
        let m = legal(&b, 0);
        assert!(m.iter().all(|m| m.taken.len() == 1), "{m:?}");
        // Removed at once: crossing a taken piece's square again opens another jump.
        let mut b = empty();
        b[sq("a1")] = 2;
        b[sq("a3")] = -1;
        b[sq("c5")] = -1;
        b[sq("e4")] = -1;
        b[sq("h8")] = -1;
        let m = legal(&b, 0);
        assert!(m.iter().any(|m| m.taken.len() >= 2), "{m:?}");
    }

    #[test]
    fn crowning_and_the_end() {
        let mut b = empty();
        b[sq("c7")] = 1;
        b[sq("h1")] = -1;
        b[sq("a1")] = -1;
        let mut g = Dama::from_board(b, 0);
        let r = &mut crate::games::test_rng(2);
        g.play(0, &json!({"from": "c7", "to": "c8"}), r).unwrap();
        assert_eq!(g.board[sq("c8")], 2);
        assert_eq!(g.history[0], "c7-c8D");
        assert!(g.outcome().is_none());
        // Taking the last piece wins.
        let mut b = empty();
        b[sq("a2")] = 1;
        b[sq("a3")] = -1;
        let mut g = Dama::from_board(b, 0);
        g.play(0, &json!({"from": "a2", "to": "a4"}), r).unwrap();
        let o = g.outcome().unwrap();
        assert_eq!((o.winners.clone(), o.reason.pipe_tr().as_str()), (vec![0], "Bütün taşlar alındı"));
        // A blocked side loses: black's man on a1 cannot move (row 1 is its last row, b1
        // is taken and a man never goes back).
        let mut b = empty();
        b[sq("a1")] = -1;
        b[sq("b1")] = 1;
        b[sq("c1")] = 1;
        b[sq("h5")] = 1;
        let mut g = Dama::from_board(b, 0);
        g.play(0, &json!({"from": "h5", "to": "h6"}), r).unwrap();
        assert_eq!(g.outcome().unwrap().reason.pipe_tr(), "Oynayacak hamle kalmadı");
    }

    #[test]
    fn draws() {
        let mut b = empty();
        b[sq("a1")] = 2;
        b[sq("h8")] = -2;
        b[sq("b7")] = -1;
        let mut g = Dama::from_board(b, 0);
        let r = &mut crate::games::test_rng(3);
        // The king takes the last man: one king each is a draw.
        g.play(0, &json!({"from": "a1", "to": "a1"}), r).unwrap_err();
        let mut b2 = empty();
        b2[sq("b1")] = 2;
        b2[sq("b5")] = -1;
        b2[sq("h8")] = -2;
        let mut g2 = Dama::from_board(b2, 0);
        g2.play(0, &json!({"from": "b1", "to": "b6"}), r).unwrap();
        assert_eq!(g2.outcome().unwrap().reason.pipe_tr(), "İki dama kaldı");
        // Agreement.
        g.play(1, &json!({"draw": "offer"}), r).unwrap();
        assert_eq!(g.waiting(), vec![0]);
        g.play(0, &json!({"draw": "accept"}), r).unwrap();
        assert!(g.outcome().unwrap().draw);
    }

    #[test]
    fn computers_play_full_games() {
        for seed in 0..3 {
            let r = &mut crate::games::test_rng(seed);
            let mut g = Dama::new();
            g.depth = 1;
            let mut n = 0;
            while g.outcome().is_none() {
                let s = g.side;
                assert!(g.bot_move(s, r));
                n += 1;
                assert!(n < 2000, "too long");
            }
            // Every recorded move is in the history; the view never shows the other's moves.
            assert_eq!(g.history.len(), n);
            assert!(g.view(None)["moves"].as_array().unwrap().is_empty());
        }
    }
}

