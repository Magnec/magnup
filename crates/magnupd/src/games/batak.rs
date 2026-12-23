//! Batak (karar 0048): four players, 13 cards each; alone (tekli) or in two partnerships
//! (eşli: seats 0 & 2 against 1 & 3). Two ways to play:
//!
//! - **İhaleli:** an auction from the seat right of the dealer: each bids more tricks
//!   than the last bid (at least 4 alone, 7 in partnerships) or passes for the rest of the
//!   auction. If everyone passes the dealer must play the minimum. The highest bidder
//!   names the trump (koz) and leads. Making the bid scores the tricks taken, falling
//!   short costs the bid. The others score their tricks; one who takes none is "batak"
//!   and loses the bid's value.
//! - **Koz batak:** spades (maça) are always trump; there is no auction, instead everyone
//!   says (söz) how many tricks they will take, 1–13, and the seat right of the dealer
//!   leads. Keeping the word scores ten per trick promised and one per extra trick;
//!   falling short costs ten per trick promised.
//!
//! Play goes to the right. Rules, checked here: follow suit and beat the best card of
//! that suit when able (unless the trick is trumped); unable to follow, trump, over the
//! trumps already played when able; trumps may not be led until one has been played on
//! another suit (or nothing else is left). The game is a set number of hands (4, 8, 12).
//!
//! Moves: `{"bid": n}`, `{"pass": true}`, `{"trump": suit}`, `{"card": id}`,
//! `{"next": true}`.

use super::cards::{self, Card, Log, Pause, Rules, SPADES};
use super::{Game, Outcome};
use rand::rngs::StdRng;
use rand::Rng;
use serde_json::{json, Value};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase {
    Bid,
    Trump,
    Play,
    Scored,
}

pub struct Batak {
    koz: bool,
    pairs: bool,
    hands_total: u32,
    hands: Vec<Vec<Card>>,
    dealer: usize,
    turn: usize,
    phase: Phase,
    /// The auction: each seat's last call (None: not yet, Some(0): pass), the best bid.
    calls: Vec<Option<u8>>,
    high: Option<(usize, u8)>,
    declarer: Option<usize>,
    contract: u8,
    /// Koz batak: each seat's word.
    says: Vec<Option<u8>>,
    trump: Option<u8>,
    trick: Vec<(usize, Card)>,
    leader: usize,
    tricks: Vec<u8>,
    last: Option<(Vec<(usize, Card)>, usize)>,
    broken: bool,
    played: Vec<Card>,
    scores: Vec<i64>,
    hand_no: u32,
    history: Vec<Value>,
    pause: Pause,
    log: Log,
    result: Option<Outcome>,
    bots: Vec<bool>,
}

impl Batak {
    pub fn new(options: &Value, rng: &mut StdRng) -> Batak {
        let koz = options["mode"].as_str() == Some("koz");
        let pairs = options["pairs"].as_bool() == Some(true);
        let hands_total = match options["hands"].as_u64() {
            Some(4) => 4,
            Some(12) => 12,
            _ => 8,
        };
        let mut g = Batak {
            koz,
            pairs,
            hands_total,
            hands: vec![vec![]; 4],
            dealer: rng.random_range(0..4),
            turn: 0,
            phase: Phase::Bid,
            calls: vec![None; 4],
            high: None,
            declarer: None,
            contract: 0,
            says: vec![None; 4],
            trump: None,
            trick: vec![],
            leader: 0,
            tricks: vec![0; 4],
            last: None,
            broken: false,
            played: vec![],
            scores: vec![0; if pairs { 2 } else { 4 }],
            hand_no: 0,
            history: vec![],
            pause: Pause::default(),
            log: Log::default(),
            result: None,
            bots: vec![false; 4],
        };
        g.deal(rng);
        g
    }

    pub fn min_bid(&self) -> u8 {
        if self.pairs {
            7
        } else {
            4
        }
    }

    fn side(&self, seat: usize) -> usize {
        if self.pairs {
            seat % 2
        } else {
            seat
        }
    }

    fn deal(&mut self, rng: &mut StdRng) {
        self.hand_no += 1;
        let d = cards::shuffled(rng);
        for s in 0..4 {
            let mut h: Vec<Card> = d[s * 13..(s + 1) * 13].to_vec();
            cards::sort_hand(&mut h);
            self.hands[s] = h;
        }
        self.calls = vec![None; 4];
        self.says = vec![None; 4];
        self.high = None;
        self.declarer = None;
        self.contract = 0;
        self.trump = if self.koz { Some(SPADES) } else { None };
        self.trick.clear();
        self.tricks = vec![0; 4];
        self.last = None;
        self.broken = false;
        self.played.clear();
        self.pause = Pause::default();
        self.phase = Phase::Bid;
        self.turn = (self.dealer + 1) % 4;
        self.log.push(json!({"t": "hand", "hand": self.hand_no, "dealer": self.dealer}));
        self.log.push(json!({"t": "deal", "counts": [13, 13, 13, 13]}));
    }

    fn rules(&self) -> Rules {
        Rules { trump: self.trump, must_beat: true, must_trump: true, overtrump: true, no_lead: if self.broken { None } else { self.trump } }
    }

    pub fn legal(&self, seat: usize) -> Vec<Card> {
        if self.phase != Phase::Play || self.turn != seat || self.result.is_some() {
            return vec![];
        }
        cards::legal(&self.hands[seat], &self.trick, &self.rules())
    }

    fn next_active(&self, from: usize) -> usize {
        let mut s = (from + 1) % 4;
        while self.calls[s] == Some(0) {
            s = (s + 1) % 4;
        }
        s
    }

    fn bid(&mut self, seat: usize, n: Option<u8>) -> Result<(), String> {
        if self.koz {
            let n = n.ok_or(tx!("game.batak.err.no_pass"))?;
            if !(1..=13).contains(&n) {
                return Err(tx!("game.batak.err.bid_range"));
            }
            self.says[seat] = Some(n);
            self.log.push(json!({"t": "say", "seat": seat, "bid": n}));
            if self.says.iter().all(Option::is_some) {
                self.phase = Phase::Play;
                self.leader = (self.dealer + 1) % 4;
                self.turn = self.leader;
            } else {
                self.turn = (seat + 1) % 4;
            }
            return Ok(());
        }
        match n {
            Some(n) => {
                let need = self.high.map(|h| h.1 + 1).unwrap_or(self.min_bid());
                if n < need || n > 13 {
                    return Err(if need > 13 { tx!("game.batak.err.no_higher") } else { tx!("game.batak.err.min_bid", n = need) });
                }
                self.calls[seat] = Some(n);
                self.high = Some((seat, n));
                self.log.push(json!({"t": "bid", "seat": seat, "bid": n}));
            }
            None => {
                self.calls[seat] = Some(0);
                self.log.push(json!({"t": "pass", "seat": seat}));
            }
        }
        let active: Vec<usize> = (0..4).filter(|s| self.calls[*s] != Some(0)).collect();
        match (self.high, active.len()) {
            (Some((h, n)), 1) if active[0] == h => self.won_auction(h, n, false),
            (None, 0) => {
                let d = self.dealer;
                let m = self.min_bid();
                self.won_auction(d, m, true);
            }
            _ => self.turn = self.next_active(seat),
        }
        Ok(())
    }

    fn won_auction(&mut self, seat: usize, n: u8, forced: bool) {
        self.declarer = Some(seat);
        self.contract = n;
        self.phase = Phase::Trump;
        self.turn = seat;
        self.log.push(json!({"t": "won", "seat": seat, "bid": n, "forced": forced}));
    }

    fn play_card(&mut self, seat: usize, c: Card) -> Result<(), String> {
        if !self.hands[seat].contains(&c) {
            return Err(tx!("game.err.card_not_in_hand"));
        }
        let legal = self.legal(seat);
        if !legal.contains(&c) {
            return Err(self.why_not(seat, c));
        }
        self.hands[seat].retain(|x| *x != c);
        if Some(c.suit()) == self.trump && self.trick.first().is_none_or(|(_, f)| f.suit() != c.suit()) {
            self.broken = true;
        }
        self.trick.push((seat, c));
        self.played.push(c);
        self.log.push(json!({"t": "play", "seat": seat, "card": c.json()}));
        if self.trick.len() < 4 {
            self.turn = (seat + 1) % 4;
            return Ok(());
        }
        let w = cards::trick_winner(&self.trick, self.trump);
        self.tricks[w] += 1;
        self.last = Some((std::mem::take(&mut self.trick), w));
        self.log.push(json!({"t": "trick", "seat": w, "tricks": self.tricks}));
        self.leader = w;
        self.turn = w;
        if self.hands.iter().all(Vec::is_empty) {
            self.score_hand();
        }
        Ok(())
    }

    /// Why a card in the hand may not be played now (a Turkish sentence).
    fn why_not(&self, seat: usize, c: Card) -> String {
        let hand = &self.hands[seat];
        let Some(&(_, first)) = self.trick.first() else {
            return tx!("game.cards.err.trump_not_broken");
        };
        let led = first.suit();
        if c.suit() != led && hand.iter().any(|x| x.suit() == led) {
            return tx!("game.cards.err.follow_suit", suit = cards::suit_name(led));
        }
        if c.suit() == led {
            return tx!("game.batak.err.beat_card");
        }
        if self.trump.is_some_and(|t| c.suit() != t && hand.iter().any(|x| x.suit() == t)) {
            return tx!("game.cards.err.must_trump");
        }
        tx!("game.batak.err.beat_trump")
    }

    fn score_hand(&mut self) {
        let sides = self.scores.len();
        let side_tricks: Vec<i64> = (0..sides).map(|sd| (0..4).filter(|s| self.side(*s) == sd).map(|s| self.tricks[s] as i64).sum()).collect();
        let mut pts = vec![0i64; sides];
        if self.koz {
            for sd in 0..sides {
                let say: i64 = (0..4).filter(|s| self.side(*s) == sd).map(|s| self.says[s].unwrap_or(0) as i64).sum();
                let t = side_tricks[sd];
                pts[sd] = if t >= say { say * 10 + (t - say) } else { -say * 10 };
            }
        } else {
            let d = self.side(self.declarer.unwrap_or(0));
            let bid = self.contract as i64;
            for sd in 0..sides {
                let t = side_tricks[sd];
                pts[sd] = if sd == d {
                    if t >= bid {
                        t
                    } else {
                        -bid
                    }
                } else if t == 0 {
                    -bid
                } else {
                    t
                };
            }
        }
        for (score, p) in self.scores.iter_mut().zip(&pts) {
            *score += p;
        }
        self.history.push(json!({
            "hand": self.hand_no, "dealer": self.dealer, "declarer": self.declarer, "contract": self.contract, "trump": self.trump,
            "says": self.says, "tricks": self.tricks, "points": pts,
        }));
        self.log.push(json!({"t": "scored", "hand": self.hand_no, "points": pts, "scores": self.scores}));
        if self.hand_no >= self.hands_total {
            let best = *self.scores.iter().max().unwrap();
            let top: Vec<usize> = (0..sides).filter(|s| self.scores[*s] == best).collect();
            let winners: Vec<usize> = (0..4).filter(|s| top.contains(&self.side(*s))).collect();
            let draw = top.len() == sides;
            self.result = Some(Outcome { winners: if draw { vec![] } else { winners }, draw, scores: self.seat_scores(), reason: tx!("game.reason.hands_played", n = self.hands_total) });
        } else {
            self.phase = Phase::Scored;
            self.pause = Pause::default();
        }
    }

    fn seat_scores(&self) -> Vec<i64> {
        (0..4).map(|s| self.scores[self.side(s)]).collect()
    }

    fn next_hand(&mut self, rng: &mut StdRng) {
        self.dealer = (self.dealer + 1) % 4;
        self.deal(rng);
    }

    /// The computer player's call in the auction.
    fn bot_bid(&self, seat: usize) -> Option<u8> {
        let hand = &self.hands[seat];
        if self.koz {
            let e = cards::estimate(hand, Some(SPADES));
            return Some(((e + 0.3).round() as u8).clamp(1, 13));
        }
        let partner = (seat + 2) % 4;
        if self.pairs && self.high.is_some_and(|h| h.0 == partner) {
            return None;
        }
        let (_, e) = cards::best_trump(hand);
        let est = (e + 0.7 + if self.pairs { 3.0 } else { 0.0 }).floor() as u8;
        let need = self.high.map(|h| h.1 + 1).unwrap_or(self.min_bid());
        (est >= need && need <= 13).then_some(need)
    }
}

impl Game for Batak {
    fn view(&self, seat: Option<usize>) -> Value {
        let phase = match (self.result.is_some(), self.phase) {
            (true, _) => "done",
            (_, Phase::Bid) => "bid",
            (_, Phase::Trump) => "trump",
            (_, Phase::Play) => "play",
            (_, Phase::Scored) => "scored",
        };
        let pair = |t: &[(usize, Card)]| json!(t.iter().map(|(s, c)| json!({"seat": s, "card": c.json()})).collect::<Vec<_>>());
        let mut v = json!({
            "phase": phase,
            "mode": if self.koz { "koz" } else { "ihaleli" },
            "pairs": self.pairs,
            "teams": self.pairs,
            "hands_total": self.hands_total,
            "hand_no": self.hand_no,
            "hand": seat.map(|s| cards::cards_json(&self.hands[s])),
            "counts": self.hands.iter().map(Vec::len).collect::<Vec<_>>(),
            "calls": self.calls.iter().map(|c| match c { None => Value::Null, Some(0) => json!("pass"), Some(n) => json!(n) }).collect::<Vec<_>>(),
            "high": self.high.map(|(s, n)| json!({"seat": s, "bid": n})),
            "min_bid": self.min_bid(),
            "declarer": self.declarer,
            "contract": self.contract,
            "says": self.says,
            "trump": self.trump,
            "trick": pair(&self.trick),
            "leader": self.leader,
            "tricks": self.tricks,
            "last_trick": self.last.as_ref().map(|(t, w)| json!({"cards": pair(t), "winner": w})),
            "broken": self.broken,
            "scores": self.scores,
            "turn": self.turn,
            "dealer": self.dealer,
            "history": self.history,
            "ready": self.pause.ready,
            "log": self.log.json(),
            "seq": self.log.n,
        });
        if let Some(s) = seat {
            let l = self.legal(s);
            if !l.is_empty() {
                v["legal"] = json!(l.iter().map(|c| c.0).collect::<Vec<_>>());
            }
        }
        v
    }

    fn replay_view(&self) -> Option<Value> {
        let mut v = self.view(None);
        v["hands"] = json!(self.hands.iter().map(|h| cards::cards_json(h)).collect::<Vec<_>>());
        Some(v)
    }

    fn set_bots(&mut self, bots: &[bool]) {
        self.bots = bots.to_vec();
    }

    fn anytime(&self, _seat: usize, mv: &Value) -> bool {
        self.phase == Phase::Scored && mv["next"].as_bool() == Some(true)
    }

    fn play(&mut self, seat: usize, mv: &Value, rng: &mut StdRng) -> Result<(), String> {
        if self.result.is_some() {
            return Err(tx!("game.reason.over"));
        }
        if mv["next"].as_bool() == Some(true) {
            if self.phase != Phase::Scored {
                return Err(tx!("game.err.hand_running"));
            }
            if self.pause.ready(seat, &cards::people(&self.bots, 4)) {
                self.next_hand(rng);
            }
            return Ok(());
        }
        if self.phase == Phase::Scored {
            return Err(tx!("game.err.dealing"));
        }
        if seat != self.turn {
            return Err(tx!("game.err.not_your_turn"));
        }
        match self.phase {
            Phase::Bid => {
                if mv["pass"].as_bool() == Some(true) {
                    self.bid(seat, None)
                } else {
                    let n = mv["bid"].as_u64().ok_or(tx!("game.batak.err.pick_bid"))?;
                    self.bid(seat, Some(n.min(99) as u8))
                }
            }
            Phase::Trump => {
                let s = mv["trump"].as_u64().filter(|s| *s < 4).ok_or(tx!("game.cards.err.pick_trump"))? as u8;
                self.trump = Some(s);
                self.phase = Phase::Play;
                self.leader = seat;
                self.log.push(json!({"t": "trump", "seat": seat, "suit": s}));
                Ok(())
            }
            Phase::Play => {
                let c = cards::card_of(mv).ok_or(tx!("game.err.pick_card"))?;
                self.play_card(seat, c)
            }
            Phase::Scored => unreachable!(),
        }
    }

    fn turn(&self) -> Option<usize> {
        (self.result.is_none() && self.phase != Phase::Scored).then_some(self.turn)
    }

    fn outcome(&self) -> Option<Outcome> {
        self.result.clone()
    }

    fn resign(&mut self, seat: usize) {
        if self.result.is_none() {
            let side = self.side(seat);
            let winners = (0..4).filter(|s| self.side(*s) != side).collect();
            self.result = Some(Outcome { winners, draw: false, scores: self.seat_scores(), reason: tx!("game.reason.player_left") });
        }
    }

    fn tick(&mut self, now_ms: i64, rng: &mut StdRng) -> bool {
        if self.result.is_none() && self.phase == Phase::Scored && self.pause.tick(now_ms) {
            self.next_hand(rng);
            return true;
        }
        false
    }

    fn bot_move(&mut self, seat: usize, rng: &mut StdRng) -> bool {
        if self.turn() != Some(seat) {
            return false;
        }
        let mv = match self.phase {
            Phase::Bid => match self.bot_bid(seat) {
                Some(n) => json!({"bid": n}),
                None => json!({"pass": true}),
            },
            Phase::Trump => json!({"trump": cards::best_trump(&self.hands[seat]).0}),
            Phase::Play => {
                let legal = self.legal(seat);
                if legal.is_empty() {
                    return false;
                }
                let partner = self.pairs.then_some((seat + 2) % 4);
                let c = cards::play_for_tricks(&self.hands[seat], &legal, &self.trick, self.trump, seat, partner, 4, &self.played);
                json!({"card": c.0})
            }
            Phase::Scored => return false,
        };
        self.play(seat, &mv, rng).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use crate::i18n::PipeTr;
    use super::*;
    use crate::games::cards::{ACE, CLUBS, DIAMONDS, HEARTS, KING, QUEEN};

    fn c(s: u8, r: u8) -> Card {
        Card::new(s, r)
    }

    fn game(opts: Value) -> (Batak, StdRng) {
        let mut r = crate::games::test_rng(9);
        let g = Batak::new(&opts, &mut r);
        (g, r)
    }

    #[test]
    fn auction_passes_and_the_forced_dealer() {
        let (mut g, mut r) = game(json!({}));
        g.dealer = 3;
        g.turn = 0;
        assert!(g.play(0, &json!({"bid": 3}), &mut r).is_err(), "below the minimum");
        g.play(0, &json!({"bid": 5}), &mut r).unwrap();
        assert!(g.play(1, &json!({"bid": 5}), &mut r).is_err());
        g.play(1, &json!({"pass": true}), &mut r).unwrap();
        g.play(2, &json!({"bid": 6}), &mut r).unwrap();
        g.play(3, &json!({"pass": true}), &mut r).unwrap();
        assert_eq!(g.turn, 0, "passed seats are skipped");
        g.play(0, &json!({"pass": true}), &mut r).unwrap();
        assert_eq!(g.phase, Phase::Trump);
        assert_eq!((g.declarer, g.contract, g.turn), (Some(2), 6, 2));
        assert!(g.play(2, &json!({"trump": 7}), &mut r).is_err());
        g.play(2, &json!({"trump": HEARTS}), &mut r).unwrap();
        assert_eq!((g.phase, g.turn, g.trump), (Phase::Play, 2, Some(HEARTS)));
        // Everyone passes: the dealer plays the minimum.
        let (mut g, mut r) = game(json!({"pairs": true}));
        g.dealer = 1;
        g.turn = 2;
        for s in [2, 3, 0, 1] {
            g.play(s, &json!({"pass": true}), &mut r).unwrap();
        }
        assert_eq!((g.declarer, g.contract), (Some(1), 7));
    }

    #[test]
    fn rules_are_enforced_in_play() {
        let (mut g, mut r) = game(json!({}));
        g.phase = Phase::Play;
        g.trump = Some(HEARTS);
        g.turn = 0;
        g.hands[0] = vec![c(SPADES, 5), c(HEARTS, 3)];
        g.hands[1] = vec![c(SPADES, 9), c(SPADES, KING), c(CLUBS, 2)];
        g.hands[2] = vec![c(DIAMONDS, 4), c(HEARTS, 10), c(HEARTS, ACE)];
        g.hands[3] = vec![c(DIAMONDS, 5), c(CLUBS, 3)];
        assert_eq!(g.play(0, &json!({"card": c(HEARTS, 3).0}), &mut r).unwrap_err().pipe_tr(), "Koz henüz kırılmadı; kozla başlayamazsın");
        g.play(0, &json!({"card": c(SPADES, 5).0}), &mut r).unwrap();
        assert!(g.play(1, &json!({"card": c(CLUBS, 2).0}), &mut r).unwrap_err().pipe_tr().contains("uymalısın"));
        // The 9 beats the 5, but the king must be… either is higher: both allowed.
        assert_eq!(g.legal(1).len(), 2);
        g.play(1, &json!({"card": c(SPADES, 9).0}), &mut r).unwrap();
        assert!(g.play(2, &json!({"card": c(DIAMONDS, 4).0}), &mut r).unwrap_err().pipe_tr().contains("koz atmalısın"));
        g.play(2, &json!({"card": c(HEARTS, 10).0}), &mut r).unwrap();
        assert!(g.broken);
        g.play(3, &json!({"card": c(CLUBS, 3).0}), &mut r).unwrap();
        assert_eq!(g.tricks[2], 1);
        assert_eq!(g.turn, 2);
        assert_eq!(g.last.as_ref().unwrap().1, 2);
        let v = g.view(Some(2));
        assert_eq!(v["last_trick"]["winner"], 2);
        assert_eq!(v["legal"].as_array().unwrap().len(), 2);
        assert!(g.view(Some(1))["legal"].is_null());
    }

    #[test]
    fn scoring_ihaleli_and_koz() {
        let (mut g, _) = game(json!({}));
        g.declarer = Some(1);
        g.contract = 6;
        g.tricks = vec![3, 7, 3, 0];
        g.score_hand();
        assert_eq!(g.scores, vec![3, 7, 3, -6]);
        g.tricks = vec![4, 5, 2, 2];
        g.score_hand();
        assert_eq!(g.scores, vec![7, 1, 5, -4]);
        // Partnerships: 0+2 against 1+3.
        let (mut g, _) = game(json!({"pairs": true}));
        g.declarer = Some(0);
        g.contract = 8;
        g.tricks = vec![5, 2, 4, 2];
        g.score_hand();
        assert_eq!(g.scores, vec![9, 4]);
        // Koz batak: ten per promised trick, one per extra, minus ten each when short.
        let (mut g, _) = game(json!({"mode": "koz"}));
        g.says = vec![Some(3), Some(4), Some(2), Some(4)];
        g.tricks = vec![5, 4, 1, 3];
        g.score_hand();
        assert_eq!(g.scores, vec![32, 40, -20, -40]);
    }

    #[test]
    fn koz_batak_words_then_play() {
        let (mut g, mut r) = game(json!({"mode": "koz"}));
        assert_eq!(g.trump, Some(SPADES));
        assert!(g.play(g.turn, &json!({"pass": true}), &mut r).is_err());
        for _ in 0..4 {
            let s = g.turn;
            g.play(s, &json!({"bid": 3}), &mut r).unwrap();
        }
        assert_eq!(g.phase, Phase::Play);
        assert_eq!(g.turn, (g.dealer + 1) % 4);
    }

    #[test]
    fn bots_finish_every_variant() {
        for (i, opts) in [json!({}), json!({"pairs": true}), json!({"mode": "koz"}), json!({"mode": "koz", "pairs": true, "hands": 4})].into_iter().enumerate() {
            for seed in 0..3u64 {
                let mut r = crate::games::test_rng(seed * 7 + i as u64);
                let mut g = Batak::new(&opts, &mut r);
                g.set_bots(&[true; 4]);
                let mut now = 0;
                let mut guard = 0;
                while g.outcome().is_none() {
                    match g.turn() {
                        Some(s) => {
                            // A computer never plays an illegal card.
                            if g.phase == Phase::Play {
                                let legal = g.legal(s);
                                assert!(!legal.is_empty());
                            }
                            assert!(g.bot_move(s, &mut r), "stuck in {:?}", g.phase);
                        }
                        None => {
                            assert!(!g.tick(now, &mut r));
                            now += cards::PAUSE_MS;
                            assert!(g.tick(now, &mut r));
                        }
                    }
                    if g.phase == Phase::Play {
                        let n: usize = g.hands.iter().map(Vec::len).sum::<usize>() + g.played.len();
                        assert_eq!(n, 52);
                    }
                    guard += 1;
                    assert!(guard < 5000);
                }
                let total: u32 = g.history.iter().map(|h| h["tricks"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u32).sum::<u32>()).sum();
                assert_eq!(total, 13 * g.hands_total);
                assert_eq!(g.history.len() as u32, g.hands_total);
            }
        }
    }

    #[test]
    fn bots_bid_sensibly() {
        let (mut g, _) = game(json!({}));
        g.hands[0] = [ACE, KING, QUEEN, 10, 9, 8].iter().map(|r| c(SPADES, *r)).chain([c(HEARTS, ACE), c(HEARTS, KING), c(CLUBS, ACE), c(DIAMONDS, ACE), c(CLUBS, 2), c(DIAMONDS, 3), c(HEARTS, 4)]).collect();
        g.hands[1] = (2..=5).map(|r| c(HEARTS, r)).chain((2..=5).map(|r| c(SPADES, r))).chain((2..=4).map(|r| c(CLUBS, r))).chain([c(DIAMONDS, 2), c(DIAMONDS, 3)]).collect();
        assert_eq!(g.bot_bid(0), Some(4));
        assert_eq!(g.bot_bid(1), None);
        g.high = Some((3, 8));
        assert_eq!(g.bot_bid(0), Some(9), "a strong hand raises");
        g.high = Some((3, 11));
        assert_eq!(g.bot_bid(0), None, "but not past what it can take");
        assert_eq!(cards::best_trump(&g.hands[0]).0, SPADES);
    }
}
