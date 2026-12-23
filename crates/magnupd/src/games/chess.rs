//! Satranç: seat 0 is white. Full rules: castling, en passant, promotion, check, mate,
//! stalemate, insufficient material, the 50-move rule and threefold repetition (both end
//! the game as a draw by themselves), draw offers.
//! Move: {"from": "e2", "to": "e4", "promo"?: "q"|"r"|"b"|"n"} or {"draw": "offer"|"accept"}.

use super::{Game, Outcome};
use rand::rngs::StdRng;
use serde_json::{json, Value};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum K {
    P,
    N,
    B,
    R,
    Q,
    King,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Pc {
    white: bool,
    k: K,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Mv {
    from: usize,
    to: usize,
    promo: Option<K>,
}

#[derive(Clone)]
struct Pos {
    sq: [Option<Pc>; 64],
    white: bool,
    /// White king side, white queen side, black king side, black queen side.
    castle: [bool; 4],
    ep: Option<usize>,
    half: u32,
}

fn file(s: usize) -> i32 {
    (s % 8) as i32
}
fn rank(s: usize) -> i32 {
    (s / 8) as i32
}
fn at(f: i32, r: i32) -> Option<usize> {
    ((0..8).contains(&f) && (0..8).contains(&r)).then(|| (r * 8 + f) as usize)
}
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

impl Pos {
    fn start() -> Pos {
        let mut sq = [None; 64];
        let back = [K::R, K::N, K::B, K::Q, K::King, K::B, K::N, K::R];
        for f in 0..8 {
            sq[f] = Some(Pc { white: true, k: back[f] });
            sq[8 + f] = Some(Pc { white: true, k: K::P });
            sq[48 + f] = Some(Pc { white: false, k: K::P });
            sq[56 + f] = Some(Pc { white: false, k: back[f] });
        }
        Pos { sq, white: true, castle: [true; 4], ep: None, half: 0 }
    }

    fn king(&self, white: bool) -> Option<usize> {
        (0..64).find(|s| self.sq[*s] == Some(Pc { white, k: K::King }))
    }

    /// Is square `s` attacked by the side `by_white`?
    fn attacked(&self, s: usize, by_white: bool) -> bool {
        let (f, r) = (file(s), rank(s));
        // Pawns.
        let pr = if by_white { r - 1 } else { r + 1 };
        for df in [-1, 1] {
            if let Some(x) = at(f + df, pr) {
                if self.sq[x] == Some(Pc { white: by_white, k: K::P }) {
                    return true;
                }
            }
        }
        for (df, dr) in [(1, 2), (2, 1), (2, -1), (1, -2), (-1, -2), (-2, -1), (-2, 1), (-1, 2)] {
            if let Some(x) = at(f + df, r + dr) {
                if self.sq[x] == Some(Pc { white: by_white, k: K::N }) {
                    return true;
                }
            }
        }
        for df in -1..=1 {
            for dr in -1..=1 {
                if (df, dr) == (0, 0) {
                    continue;
                }
                if let Some(x) = at(f + df, r + dr) {
                    if self.sq[x] == Some(Pc { white: by_white, k: K::King }) {
                        return true;
                    }
                }
                // Sliders.
                let diag = df != 0 && dr != 0;
                let (mut cf, mut cr) = (f + df, r + dr);
                while let Some(x) = at(cf, cr) {
                    if let Some(p) = self.sq[x] {
                        if p.white == by_white && (p.k == K::Q || (diag && p.k == K::B) || (!diag && p.k == K::R)) {
                            return true;
                        }
                        break;
                    }
                    cf += df;
                    cr += dr;
                }
            }
        }
        false
    }

    fn in_check(&self, white: bool) -> bool {
        self.king(white).is_some_and(|k| self.attacked(k, !white))
    }

    fn pseudo(&self) -> Vec<Mv> {
        let mut out = Vec::new();
        let w = self.white;
        for s in 0..64 {
            let Some(p) = self.sq[s] else { continue };
            if p.white != w {
                continue;
            }
            let (f, r) = (file(s), rank(s));
            let push = |to: usize, out: &mut Vec<Mv>| {
                if p.k == K::P && (rank(to) == 7 || rank(to) == 0) {
                    for k in [K::Q, K::R, K::B, K::N] {
                        out.push(Mv { from: s, to, promo: Some(k) });
                    }
                } else {
                    out.push(Mv { from: s, to, promo: None });
                }
            };
            match p.k {
                K::P => {
                    let d = if w { 1 } else { -1 };
                    if let Some(x) = at(f, r + d) {
                        if self.sq[x].is_none() {
                            push(x, &mut out);
                            let home = if w { 1 } else { 6 };
                            if r == home {
                                if let Some(y) = at(f, r + 2 * d) {
                                    if self.sq[y].is_none() {
                                        push(y, &mut out);
                                    }
                                }
                            }
                        }
                    }
                    for df in [-1, 1] {
                        if let Some(x) = at(f + df, r + d) {
                            if self.sq[x].is_some_and(|q| q.white != w) || self.ep == Some(x) {
                                push(x, &mut out);
                            }
                        }
                    }
                }
                K::N | K::King => {
                    let steps: &[(i32, i32)] = if p.k == K::N {
                        &[(1, 2), (2, 1), (2, -1), (1, -2), (-1, -2), (-2, -1), (-2, 1), (-1, 2)]
                    } else {
                        &[(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)]
                    };
                    for (df, dr) in steps {
                        if let Some(x) = at(f + df, r + dr) {
                            if self.sq[x].is_none_or(|q| q.white != w) {
                                push(x, &mut out);
                            }
                        }
                    }
                    if p.k == K::King {
                        // Castling: rights, empty squares, not through or out of check.
                        let (ks, qs, home) = if w { (0, 1, 0) } else { (2, 3, 56) };
                        if s == home + 4 && !self.attacked(s, !w) {
                            if self.castle[ks] && self.sq[home + 5].is_none() && self.sq[home + 6].is_none() && !self.attacked(home + 5, !w) && !self.attacked(home + 6, !w) && self.sq[home + 7] == Some(Pc { white: w, k: K::R }) {
                                out.push(Mv { from: s, to: home + 6, promo: None });
                            }
                            if self.castle[qs] && self.sq[home + 3].is_none() && self.sq[home + 2].is_none() && self.sq[home + 1].is_none() && !self.attacked(home + 3, !w) && !self.attacked(home + 2, !w) && self.sq[home] == Some(Pc { white: w, k: K::R }) {
                                out.push(Mv { from: s, to: home + 2, promo: None });
                            }
                        }
                    }
                }
                K::B | K::R | K::Q => {
                    let dirs: &[(i32, i32)] = match p.k {
                        K::B => &[(1, 1), (1, -1), (-1, 1), (-1, -1)],
                        K::R => &[(1, 0), (-1, 0), (0, 1), (0, -1)],
                        _ => &[(1, 1), (1, -1), (-1, 1), (-1, -1), (1, 0), (-1, 0), (0, 1), (0, -1)],
                    };
                    for (df, dr) in dirs {
                        let (mut cf, mut cr) = (f + df, r + dr);
                        while let Some(x) = at(cf, cr) {
                            match self.sq[x] {
                                None => push(x, &mut out),
                                Some(q) => {
                                    if q.white != w {
                                        push(x, &mut out);
                                    }
                                    break;
                                }
                            }
                            cf += df;
                            cr += dr;
                        }
                    }
                }
            }
        }
        out
    }

    /// Plays a (pseudo-legal) move; returns the captured piece.
    fn apply(&mut self, m: Mv) -> Option<Pc> {
        let p = self.sq[m.from].expect("piece");
        let mut captured = self.sq[m.to];
        // En passant capture.
        if p.k == K::P && Some(m.to) == self.ep && captured.is_none() {
            let victim = if p.white { m.to - 8 } else { m.to + 8 };
            captured = self.sq[victim].take();
        }
        // Castling moves the rook too.
        if p.k == K::King && (file(m.from) - file(m.to)).abs() == 2 {
            let home = if p.white { 0 } else { 56 };
            if file(m.to) == 6 {
                self.sq[home + 5] = self.sq[home + 7].take();
            } else {
                self.sq[home + 3] = self.sq[home].take();
            }
        }
        self.sq[m.to] = Some(match m.promo {
            Some(k) => Pc { white: p.white, k },
            None => p,
        });
        self.sq[m.from] = None;
        // Rights lost when the king or a rook moves, or a rook is taken.
        for (i, sq) in [(0, 7), (1, 0), (2, 63), (3, 56)] {
            if m.from == sq || m.to == sq {
                self.castle[i] = false;
            }
        }
        if p.k == K::King {
            if p.white {
                self.castle[0] = false;
                self.castle[1] = false;
            } else {
                self.castle[2] = false;
                self.castle[3] = false;
            }
        }
        self.ep = (p.k == K::P && (rank(m.from) - rank(m.to)).abs() == 2).then(|| (m.from + m.to) / 2);
        self.half = if p.k == K::P || captured.is_some() { 0 } else { self.half + 1 };
        self.white = !self.white;
        captured
    }

    fn legal(&self) -> Vec<Mv> {
        self.pseudo()
            .into_iter()
            .filter(|m| {
                let mut n = self.clone();
                n.apply(*m);
                !n.in_check(self.white)
            })
            .collect()
    }

    fn key(&self) -> String {
        let mut s = String::with_capacity(80);
        for p in self.sq.iter() {
            s.push(match p {
                None => '.',
                Some(p) => {
                    let c = match p.k {
                        K::P => 'p',
                        K::N => 'n',
                        K::B => 'b',
                        K::R => 'r',
                        K::Q => 'q',
                        K::King => 'k',
                    };
                    if p.white {
                        c.to_ascii_uppercase()
                    } else {
                        c
                    }
                }
            });
        }
        format!("{s}{}{:?}{:?}", self.white, self.castle, self.ep)
    }

    fn insufficient(&self) -> bool {
        let pieces: Vec<(usize, Pc)> = (0..64).filter_map(|s| self.sq[s].map(|p| (s, p))).filter(|(_, p)| p.k != K::King).collect();
        match pieces.as_slice() {
            [] => true,
            [(_, p)] => matches!(p.k, K::B | K::N),
            // Bishops only, all on squares of one colour.
            _ => pieces.iter().all(|(_, p)| p.k == K::B) && {
                let c = |s: usize| (file(s) + rank(s)) % 2;
                pieces.iter().all(|(s, _)| c(*s) == c(pieces[0].0))
            },
        }
    }
}

/// Standard algebraic notation (Nf3, exd5, O-O, e8=Q), without the check sign, for a
/// legal move in `pos` (karar 0044). The apps show it with piece figures.
fn san(pos: &Pos, m: Mv, legal: &[Mv]) -> String {
    let Some(p) = pos.sq[m.from] else { return String::new() };
    if p.k == K::King && (file(m.from) - file(m.to)).abs() == 2 {
        return if file(m.to) > file(m.from) { "O-O".into() } else { "O-O-O".into() };
    }
    let capture = pos.sq[m.to].is_some() || (p.k == K::P && file(m.from) != file(m.to));
    let mut out = String::new();
    if p.k == K::P {
        if capture {
            out.push((b'a' + file(m.from) as u8) as char);
        }
    } else {
        out.push_str(kchar(p.k));
        let rivals: Vec<&Mv> = legal.iter().filter(|o| o.to == m.to && o.from != m.from && pos.sq[o.from].map(|q| q.k) == Some(p.k)).collect();
        if !rivals.is_empty() {
            let f = (b'a' + file(m.from) as u8) as char;
            let r = (b'1' + rank(m.from) as u8) as char;
            if rivals.iter().all(|o| file(o.from) != file(m.from)) {
                out.push(f);
            } else if rivals.iter().all(|o| rank(o.from) != rank(m.from)) {
                out.push(r);
            } else {
                out.push(f);
                out.push(r);
            }
        }
    }
    if capture {
        out.push('x');
    }
    out.push_str(&name(m.to));
    if let Some(k) = m.promo {
        out.push('=');
        out.push_str(kchar(k));
    }
    out
}

fn kchar(k: K) -> &'static str {
    match k {
        K::P => "P",
        K::N => "N",
        K::B => "B",
        K::R => "R",
        K::Q => "Q",
        K::King => "K",
    }
}

pub struct Chess {
    pos: Pos,
    history: Vec<String>,
    keys: Vec<String>,
    last: Option<Mv>,
    captured: [Vec<&'static str>; 2],
    draw_offer: Option<usize>,
    result: Option<Outcome>,
}

impl Default for Chess {
    fn default() -> Self {
        Self::new()
    }
}

impl Chess {
    pub fn new() -> Chess {
        let pos = Pos::start();
        let keys = vec![pos.key()];
        Chess { pos, history: Vec::new(), keys, last: None, captured: [Vec::new(), Vec::new()], draw_offer: None, result: None }
    }

    fn mover(&self) -> usize {
        if self.pos.white {
            0
        } else {
            1
        }
    }

    fn settle(&mut self) {
        let legal = self.pos.legal();
        let side = self.mover();
        if legal.is_empty() {
            self.result = Some(if self.pos.in_check(self.pos.white) {
                Outcome { winners: vec![1 - side], draw: false, scores: vec![], reason: tx!("game.chess.checkmate") }
            } else {
                Outcome { winners: vec![], draw: true, scores: vec![], reason: "Pat".into() }
            });
        } else if self.pos.insufficient() {
            self.result = Some(Outcome { winners: vec![], draw: true, scores: vec![], reason: tx!("game.chess.insufficient") });
        } else if self.pos.half >= 100 {
            self.result = Some(Outcome { winners: vec![], draw: true, scores: vec![], reason: tx!("game.chess.fifty_moves") });
        } else if self.keys.iter().filter(|k| **k == self.pos.key()).count() >= 3 {
            self.result = Some(Outcome { winners: vec![], draw: true, scores: vec![], reason: tx!("game.chess.threefold") });
        }
    }
}

impl Game for Chess {
    fn view(&self, seat: Option<usize>) -> Value {
        let board: Vec<Option<String>> = self.pos.sq.iter().map(|p| p.map(|p| format!("{}{}", if p.white { "w" } else { "b" }, kchar(p.k)))).collect();
        let mine = seat == Some(self.mover()) && self.result.is_none();
        let moves: Vec<String> = if mine {
            self.pos.legal().iter().map(|m| format!("{}{}{}", name(m.from), name(m.to), m.promo.map(|k| kchar(k).to_lowercase()).unwrap_or_default())).collect()
        } else {
            vec![]
        };
        json!({
            "board": board,
            "white": self.pos.white,
            "check": self.pos.in_check(self.pos.white),
            "last": self.last.map(|m| [name(m.from), name(m.to)]),
            "history": self.history,
            "moves": moves,
            "captured": self.captured,
            "draw_offer": self.draw_offer,
        })
    }

    fn play(&mut self, seat: usize, mv: &Value, _rng: &mut StdRng) -> Result<(), String> {
        if let Some(d) = mv["draw"].as_str() {
            match d {
                "offer" => {
                    self.draw_offer = Some(seat);
                    return Ok(());
                }
                "accept" if self.draw_offer == Some(1 - seat) => {
                    self.result = Some(Outcome { winners: vec![], draw: true, scores: vec![], reason: tx!("game.chess.agreed_draw") });
                    return Ok(());
                }
                _ => return Err(tx!("game.chess.err.no_offer")),
            }
        }
        // Only the side to move moves (a pending draw offer lets both seats answer, not
        // play the other's pieces).
        if seat != self.mover() {
            return Err(tx!("game.err.not_your_turn"));
        }
        let from = mv["from"].as_str().and_then(parse).ok_or(tx!("game.err.bad_square"))?;
        let to = mv["to"].as_str().and_then(parse).ok_or(tx!("game.err.bad_square"))?;
        let promo = match mv["promo"].as_str() {
            Some("q") | None => K::Q,
            Some("r") => K::R,
            Some("b") => K::B,
            Some("n") => K::N,
            _ => return Err(tx!("game.chess.err.promotion")),
        };
        let legal = self.pos.legal();
        let m = legal
            .iter()
            .copied()
            .find(|m| m.from == from && m.to == to && (m.promo.is_none() || m.promo == Some(promo)))
            .ok_or(tx!("game.err.illegal_move"))?;
        let side = self.mover();
        let mut note = san(&self.pos, m, &legal);
        if let Some(c) = self.pos.apply(m) {
            self.captured[side].push(kchar(c.k));
        }
        if self.pos.in_check(self.pos.white) {
            note.push(if self.pos.legal().is_empty() { '#' } else { '+' });
        }
        self.history.push(note);
        self.keys.push(self.pos.key());
        self.last = Some(m);
        // Moving declines a standing offer from the other side.
        self.draw_offer = None;
        self.settle();
        Ok(())
    }

    fn turn(&self) -> Option<usize> {
        self.result.is_none().then(|| self.mover())
    }

    fn waiting(&self) -> Vec<usize> {
        // Answering a draw offer is possible on either side's turn.
        match (self.result.is_none(), self.draw_offer) {
            (true, Some(s)) => vec![self.mover(), 1 - s],
            (true, None) => vec![self.mover()],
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
}

#[cfg(test)]
mod tests {
    use crate::i18n::PipeTr;
    use super::*;

    fn mv(g: &mut Chess, seat: usize, from: &str, to: &str) -> Result<(), String> {
        g.play(seat, &json!({"from": from, "to": to}), &mut crate::games::test_rng(1))
    }

    /// Counts leaf positions to a depth: the standard check that move generation is right.
    fn perft(p: &Pos, d: u32) -> u64 {
        if d == 0 {
            return 1;
        }
        p.legal()
            .iter()
            .map(|m| {
                let mut n = p.clone();
                n.apply(*m);
                perft(&n, d - 1)
            })
            .sum()
    }

    #[test]
    fn move_generation_matches_known_counts() {
        let p = Pos::start();
        assert_eq!(perft(&p, 1), 20);
        assert_eq!(perft(&p, 2), 400);
        assert_eq!(perft(&p, 3), 8902);
    }

    #[test]
    fn fools_mate() {
        let mut g = Chess::new();
        for (s, a, b) in [(0, "f2", "f3"), (1, "e7", "e5"), (0, "g2", "g4"), (1, "d8", "h4")] {
            mv(&mut g, s, a, b).unwrap();
        }
        let o = g.outcome().unwrap();
        assert_eq!(o.winners, vec![1]);
        assert_eq!(o.reason.pipe_tr(), "Şah mat");
        assert_eq!(g.history, vec!["f3", "e5", "g4", "Qh4#"]);
    }

    #[test]
    fn san_captures_disambiguation_castling_promotion() {
        let mut g = Chess::new();
        for (s, a, b) in [(0, "e2", "e4"), (1, "d7", "d5"), (0, "e4", "d5"), (1, "g8", "f6"), (0, "g1", "f3"), (1, "b8", "d7"), (0, "f1", "e2"), (1, "e7", "e6"), (0, "e1", "g1")] {
            mv(&mut g, s, a, b).unwrap();
        }
        assert_eq!(g.history, vec!["e4", "d5", "exd5", "Nf6", "Nf3", "Nbd7", "Be2", "e6", "O-O"]);
    }

    #[test]
    fn castling_en_passant_and_illegal_moves() {
        let mut g = Chess::new();
        assert!(mv(&mut g, 0, "e2", "e5").is_err());
        for (s, a, b) in [(0, "e2", "e4"), (1, "a7", "a6"), (0, "e4", "e5"), (1, "d7", "d5")] {
            mv(&mut g, s, a, b).unwrap();
        }
        // En passant: e5xd6 removes the d5 pawn.
        mv(&mut g, 0, "e5", "d6").unwrap();
        assert!(g.pos.sq[parse("d5").unwrap()].is_none());
        for (s, a, b) in [(1, "a6", "a5"), (0, "g1", "f3"), (1, "a5", "a4"), (0, "f1", "e2"), (1, "a4", "a3")] {
            mv(&mut g, s, a, b).unwrap();
        }
        mv(&mut g, 0, "e1", "g1").unwrap();
        assert_eq!(g.pos.sq[parse("f1").unwrap()], Some(Pc { white: true, k: K::R }));
        assert_eq!(g.pos.sq[parse("g1").unwrap()], Some(Pc { white: true, k: K::King }));
    }

    #[test]
    fn draw_by_agreement_and_insufficient_material() {
        let mut g = Chess::new();
        g.play(0, &json!({"draw": "offer"}), &mut crate::games::test_rng(1)).unwrap();
        g.play(1, &json!({"draw": "accept"}), &mut crate::games::test_rng(1)).unwrap();
        assert!(g.outcome().unwrap().draw);
        let mut p = Pos::start();
        p.sq = [None; 64];
        p.sq[4] = Some(Pc { white: true, k: K::King });
        p.sq[60] = Some(Pc { white: false, k: K::King });
        p.sq[10] = Some(Pc { white: true, k: K::N });
        assert!(p.insufficient());
    }

    #[test]
    fn only_the_side_to_move_plays_during_a_draw_offer() {
        let mut g = Chess::new();
        mv(&mut g, 0, "e2", "e4").unwrap();
        g.play(1, &json!({"draw": "offer"}), &mut crate::games::test_rng(1)).unwrap();
        // White may answer the offer, but not move Black's pieces.
        assert!(mv(&mut g, 0, "e7", "e5").is_err());
        assert!(mv(&mut g, 1, "e7", "e5").is_ok());
    }
}
