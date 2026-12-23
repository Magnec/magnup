//! Pişti (karar 0048): two players, or four in two partnerships (seats 0 & 2, 1 & 3).
//! Four cards go to the middle (three face down, the top one face up; a vale on top goes
//! back into the deck) and four to everyone; when the hands are empty four more each,
//! until the deck is out. Play goes to the right (seat + 1). A card of the same rank as
//! the top card takes the pile, a vale (J) takes any pile. Taking a single card with its
//! twin is a pişti: 10 points, two vales 20. When the deck is out the last pile goes to
//! whoever took last. Each as and vale is 1 point, sinek ikilisi (2♣) 2, karo onlusu
//! (10♦) 3, the most cards 3 (none on a tie). Hands are dealt until a side reaches the
//! target (101 or 151) with the highest score.
//!
//! Moves: `{"card": id}`, `{"next": true}` (ready for the next hand).

use super::cards::{self, Card, Log, Pause, CLUBS, DIAMONDS, JACK};
use super::{Game, Outcome};
use rand::rngs::StdRng;
use rand::Rng;
use serde_json::{json, Value};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase {
    Play,
    Scored,
}

pub struct Pisti {
    n: usize,
    target: i64,
    deck: Vec<Card>,
    hands: Vec<Vec<Card>>,
    pile: Vec<Card>,
    /// How many of the pile's bottom cards are still face down.
    hidden: usize,
    /// Cards taken this hand and pişti points, by side.
    taken: Vec<Vec<Card>>,
    pisti: Vec<i64>,
    pisti_count: Vec<u32>,
    last_taker: Option<usize>,
    dealer: usize,
    turn: usize,
    phase: Phase,
    pause: Pause,
    scores: Vec<i64>,
    hand_no: u32,
    /// Each finished hand: points by side and the breakdown.
    history: Vec<Value>,
    /// Face-up cards played this hand (the computer players remember them).
    seen: Vec<Card>,
    log: Log,
    result: Option<Outcome>,
    bots: Vec<bool>,
}

/// The points of a card: as 1, vale 1, sinek ikilisi 2, karo onlusu 3.
pub fn card_points(c: Card) -> i64 {
    match (c.suit(), c.rank()) {
        (_, 14) | (_, JACK) => 1,
        (CLUBS, 2) => 2,
        (DIAMONDS, 10) => 3,
        _ => 0,
    }
}

impl Pisti {
    pub fn new(players: usize, options: &Value, rng: &mut StdRng) -> Pisti {
        let n = if players >= 4 { 4 } else { 2 };
        let target = match options["target"].as_i64() {
            Some(151) => 151,
            _ => 101,
        };
        let sides = if n == 4 { 2 } else { n };
        let dealer = rng.random_range(0..n);
        let mut g = Pisti {
            n,
            target,
            deck: vec![],
            hands: vec![vec![]; n],
            pile: vec![],
            hidden: 0,
            taken: vec![vec![]; sides],
            pisti: vec![0; sides],
            pisti_count: vec![0; sides],
            last_taker: None,
            dealer,
            turn: 0,
            phase: Phase::Play,
            pause: Pause::default(),
            scores: vec![0; sides],
            hand_no: 0,
            history: vec![],
            seen: vec![],
            log: Log::default(),
            result: None,
            bots: vec![false; n],
        };
        g.deal_hand(rng);
        g
    }

    fn sides(&self) -> usize {
        self.scores.len()
    }

    fn side(&self, seat: usize) -> usize {
        if self.n == 4 {
            seat % 2
        } else {
            seat
        }
    }

    /// A new hand: shuffle, four to the middle (no vale on top), four each.
    fn deal_hand(&mut self, rng: &mut StdRng) {
        self.hand_no += 1;
        self.deck = cards::shuffled(rng);
        self.pile = self.deck.split_off(self.deck.len() - 4);
        // A vale may not lie face up: it goes back into the deck and another card turns.
        while self.pile[3].rank() == JACK {
            let j = self.pile.pop().unwrap();
            let at = rng.random_range(0..self.deck.len());
            self.deck.insert(at, j);
            self.pile.push(self.deck.remove(0));
        }
        self.hidden = 3;
        for t in self.taken.iter_mut() {
            t.clear();
        }
        self.pisti = vec![0; self.sides()];
        self.pisti_count = vec![0; self.sides()];
        self.last_taker = None;
        self.seen = vec![self.pile[3]];
        self.phase = Phase::Play;
        self.pause = Pause::default();
        self.turn = (self.dealer + 1) % self.n;
        self.log.push(json!({"t": "hand", "hand": self.hand_no, "dealer": self.dealer, "pile": self.pile_json()}));
        self.deal_round();
    }

    /// Four more cards each, starting right of the dealer.
    fn deal_round(&mut self) {
        for k in 0..self.n {
            let s = (self.dealer + 1 + k) % self.n;
            let cut = self.deck.len().saturating_sub(4);
            let mut h = self.deck.split_off(cut);
            h.reverse();
            self.hands[s] = h;
        }
        self.log.push(json!({"t": "deal", "deck": self.deck.len(), "counts": self.hands.iter().map(Vec::len).collect::<Vec<_>>()}));
    }

    fn pile_json(&self) -> Value {
        json!(self.pile.iter().enumerate().map(|(i, c)| if i < self.hidden { json!({"hidden": true}) } else { c.json() }).collect::<Vec<_>>())
    }

    /// Scores the hand just played; ends the game or pauses before the next.
    fn score_hand(&mut self) {
        let sides = self.sides();
        let counts: Vec<usize> = self.taken.iter().map(Vec::len).collect();
        let max = *counts.iter().max().unwrap();
        let unique = counts.iter().filter(|c| **c == max).count() == 1;
        let mut rows = Vec::new();
        let mut pts = vec![0i64; sides];
        for s in 0..sides {
            let t = &self.taken[s];
            let aces = t.iter().filter(|c| c.rank() == 14).count() as i64;
            let jacks = t.iter().filter(|c| c.rank() == JACK).count() as i64;
            let two = if t.contains(&Card::new(CLUBS, 2)) { 2 } else { 0 };
            let ten = if t.contains(&Card::new(DIAMONDS, 10)) { 3 } else { 0 };
            let most = if unique && counts[s] == max { 3 } else { 0 };
            let total = aces + jacks + two + ten + most + self.pisti[s];
            pts[s] = total;
            self.scores[s] += total;
            rows.push(json!({"cards": counts[s], "aces": aces, "jacks": jacks, "two_clubs": two, "ten_diamonds": ten, "most": most,
                             "pisti": self.pisti[s], "pisti_count": self.pisti_count[s], "total": total}));
        }
        self.history.push(json!({"hand": self.hand_no, "points": pts, "rows": rows}));
        self.log.push(json!({"t": "scored", "hand": self.hand_no, "points": pts, "scores": self.scores}));
        let best = *self.scores.iter().max().unwrap();
        let leaders: Vec<usize> = (0..sides).filter(|s| self.scores[*s] == best).collect();
        if best >= self.target && leaders.len() == 1 {
            let side = leaders[0];
            let winners: Vec<usize> = (0..self.n).filter(|s| self.side(*s) == side).collect();
            self.result = Some(Outcome { winners, draw: false, scores: self.seat_scores(), reason: tx!("game.reason.target_reached", n = self.target) });
        } else {
            self.phase = Phase::Scored;
            self.pause = Pause::default();
        }
    }

    fn seat_scores(&self) -> Vec<i64> {
        (0..self.n).map(|s| self.scores[self.side(s)]).collect()
    }

    fn next_hand(&mut self, rng: &mut StdRng) {
        self.dealer = (self.dealer + 1) % self.n;
        self.deal_hand(rng);
    }

    /// The computer player's card: a pişti, a worthwhile pile, else the safest throw.
    fn choose(&self, seat: usize) -> Card {
        let hand = &self.hands[seat];
        let top = self.pile.last().copied();
        if let Some(t) = top {
            if self.pile.len() == 1 && self.hidden == 0 {
                if let Some(c) = hand.iter().find(|c| c.rank() == t.rank()) {
                    return *c;
                }
            }
            let value: f64 = self.pile.iter().enumerate().map(|(i, c)| if i < self.hidden { 0.35 } else { card_points(*c) as f64 + 0.2 }).sum();
            if let Some(c) = hand.iter().filter(|c| c.rank() == t.rank() && c.rank() != JACK).max_by_key(|c| card_points(**c)) {
                return *c;
            }
            let last_round = self.deck.is_empty();
            if let Some(j) = hand.iter().find(|c| c.rank() == JACK) {
                if value >= 2.0 || self.pile.len() >= 5 || (last_round && hand.len() <= 2) {
                    return *j;
                }
            }
        }
        // Throw: the card the others are least likely to take, worth little.
        let unseen = |r: u8| -> i64 { 4 - self.seen.iter().filter(|c| c.rank() == r).count() as i64 - hand.iter().filter(|c| c.rank() == r).count() as i64 };
        *hand
            .iter()
            .min_by_key(|c| {
                let risk = unseen(c.rank()).max(0) * if self.pile.is_empty() { 4 } else { 1 };
                let jack = if c.rank() == JACK && hand.len() > 1 { 30 } else { 0 };
                card_points(**c) * 6 + risk + jack
            })
            .unwrap()
    }

    fn play_card(&mut self, seat: usize, c: Card, _rng: &mut StdRng) -> Result<(), String> {
        let i = self.hands[seat].iter().position(|x| *x == c).ok_or(tx!("game.err.card_not_in_hand"))?;
        self.hands[seat].remove(i);
        self.seen.push(c);
        let side = self.side(seat);
        let mut entry = json!({"t": "play", "seat": seat, "card": c.json()});
        let takes = self.pile.last().is_some_and(|t| t.rank() == c.rank() || c.rank() == JACK);
        if takes {
            let top = *self.pile.last().unwrap();
            let pisti = if self.pile.len() == 1 && self.hidden == 0 && top.rank() == c.rank() {
                if c.rank() == JACK {
                    20
                } else {
                    10
                }
            } else {
                0
            };
            // The face-down cards are seen once taken.
            let hidden: Vec<Value> = self.pile[..self.hidden].iter().map(|c| c.json()).collect();
            let n = self.pile.len() + 1;
            self.taken[side].append(&mut self.pile);
            self.taken[side].push(c);
            self.hidden = 0;
            self.last_taker = Some(seat);
            if pisti > 0 {
                self.pisti[side] += pisti;
                self.pisti_count[side] += 1;
            }
            entry["take"] = json!({"cards": n, "pisti": pisti, "hidden": hidden});
        } else {
            self.pile.push(c);
        }
        self.log.push(entry);
        self.turn = (seat + 1) % self.n;
        if self.hands.iter().all(Vec::is_empty) {
            if !self.deck.is_empty() {
                self.deal_round();
            } else {
                // The last pile goes to whoever took last.
                if let (Some(t), false) = (self.last_taker, self.pile.is_empty()) {
                    let s = self.side(t);
                    let n = self.pile.len();
                    self.taken[s].append(&mut self.pile);
                    self.log.push(json!({"t": "sweep", "seat": t, "cards": n}));
                }
                self.score_hand();
            }
        }
        Ok(())
    }
}

impl Game for Pisti {
    fn view(&self, seat: Option<usize>) -> Value {
        let mut v = json!({
            "phase": if self.result.is_some() { "done" } else if self.phase == Phase::Scored { "scored" } else { "play" },
            "hand": seat.map(|s| cards::cards_json(&self.hands[s])),
            "counts": self.hands.iter().map(Vec::len).collect::<Vec<_>>(),
            "deck": self.deck.len(),
            "pile": self.pile_json(),
            "taken": self.taken.iter().map(Vec::len).collect::<Vec<_>>(),
            "pisti": self.pisti,
            "pisti_count": self.pisti_count,
            "scores": self.scores,
            "teams": self.n == 4,
            "target": self.target,
            "turn": self.turn,
            "dealer": self.dealer,
            "hand_no": self.hand_no,
            "history": self.history,
            "ready": self.pause.ready,
            "log": self.log.json(),
            "seq": self.log.n,
        });
        if let Some(s) = seat {
            if self.turn == s && self.phase == Phase::Play && self.result.is_none() {
                v["legal"] = json!(self.hands[s].iter().map(|c| c.0).collect::<Vec<_>>());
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
            if self.pause.ready(seat, &cards::people(&self.bots, self.n)) {
                self.next_hand(rng);
            }
            return Ok(());
        }
        if self.phase != Phase::Play {
            return Err(tx!("game.err.dealing"));
        }
        if seat != self.turn {
            return Err(tx!("game.err.not_your_turn"));
        }
        let c = cards::card_of(mv).ok_or(tx!("game.err.pick_card"))?;
        self.play_card(seat, c, rng)
    }

    fn turn(&self) -> Option<usize> {
        (self.result.is_none() && self.phase == Phase::Play).then_some(self.turn)
    }

    fn outcome(&self) -> Option<Outcome> {
        self.result.clone()
    }

    fn resign(&mut self, seat: usize) {
        if self.result.is_none() {
            let side = self.side(seat);
            let winners = (0..self.n).filter(|s| self.side(*s) != side).collect();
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
        let c = self.choose(seat);
        self.play_card(seat, c, rng).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::cards::{ACE, HEARTS, SPADES};

    fn c(s: u8, r: u8) -> Card {
        Card::new(s, r)
    }

    fn game(n: usize) -> Pisti {
        let mut r = crate::games::test_rng(5);
        Pisti::new(n, &json!({}), &mut r)
    }

    #[test]
    fn deal_and_hidden_cards() {
        let g = game(2);
        assert_eq!(g.hands[0].len(), 4);
        assert_eq!(g.hands[1].len(), 4);
        assert_eq!(g.pile.len(), 4);
        assert_ne!(g.pile[3].rank(), JACK);
        assert_eq!(g.deck.len(), 52 - 12);
        let v = g.view(None);
        assert_eq!(v["pile"][0]["hidden"], true);
        assert!(v["pile"][3]["r"].is_number());
        assert!(v["hand"].is_null());
        // Seat 1 sees its own four cards only.
        assert_eq!(g.view(Some(1))["hand"].as_array().unwrap().len(), 4);
        assert!(g.view(Some(1))["hands"].is_null());
    }

    #[test]
    fn pisti_and_jack_pisti_and_takes() {
        let mut r = crate::games::test_rng(1);
        let mut g = game(2);
        g.pile = vec![c(SPADES, 7)];
        g.hidden = 0;
        g.turn = 0;
        g.hands[0] = vec![c(HEARTS, 7), c(CLUBS, 3)];
        g.hands[1] = vec![c(SPADES, JACK), c(HEARTS, JACK)];
        g.play_card(0, c(HEARTS, 7), &mut r).unwrap();
        assert_eq!(g.pisti, vec![10, 0]);
        assert!(g.pile.is_empty());
        // A vale on a single non-vale card takes it but is no pişti.
        g.play_card(1, c(SPADES, JACK), &mut r).unwrap();
        assert!(g.pile == vec![c(SPADES, JACK)]);
        g.play_card(0, c(CLUBS, 3), &mut r).unwrap();
        g.play_card(1, c(HEARTS, JACK), &mut r).unwrap();
        assert_eq!(g.pisti, vec![10, 0], "a vale on two cards is a plain take");
        // Two vales: 20.
        g.pile = vec![c(DIAMONDS, JACK)];
        g.hands[0] = vec![c(CLUBS, JACK)];
        g.turn = 0;
        g.play_card(0, c(CLUBS, JACK), &mut r).unwrap();
        assert_eq!(g.pisti[0], 30);
        assert_eq!(g.pisti_count[0], 2);
    }

    #[test]
    fn scoring_a_hand() {
        let mut g = game(2);
        g.taken = vec![
            vec![c(SPADES, ACE), c(HEARTS, ACE), c(CLUBS, 2), c(DIAMONDS, 10), c(SPADES, JACK), c(SPADES, 4), c(SPADES, 5)],
            vec![c(CLUBS, ACE), c(HEARTS, 3)],
        ];
        g.pisti = vec![10, 0];
        g.score_hand();
        // 2 aces + 1 vale + 2 + 3 + 3 (most cards) + 10 pişti.
        assert_eq!(g.scores, vec![21, 1]);
        assert_eq!(g.phase, Phase::Scored);
        assert_eq!(g.history[0]["rows"][0]["most"], 3);
        // Reaching the target with the best score ends it.
        g.scores = vec![95, 40];
        g.taken = vec![vec![c(SPADES, ACE), c(HEARTS, ACE), c(CLUBS, ACE), c(DIAMONDS, ACE), c(SPADES, JACK), c(SPADES, 2)], vec![]];
        g.pisti = vec![0, 0];
        g.score_hand();
        assert_eq!(g.result.as_ref().unwrap().winners, vec![0]);
        assert_eq!(g.result.as_ref().unwrap().scores, vec![103, 40]);
    }

    #[test]
    fn partners_share_and_the_pause_waits_for_people() {
        let mut r = crate::games::test_rng(2);
        let mut g = game(4);
        g.set_bots(&[false, true, false, true]);
        assert_eq!(g.sides(), 2);
        assert_eq!(g.side(2), 0);
        g.phase = Phase::Scored;
        assert!(g.anytime(0, &json!({"next": true})));
        g.play(0, &json!({"next": true}), &mut r).unwrap();
        assert_eq!(g.phase, Phase::Scored, "seat 2 is a person too");
        g.play(2, &json!({"next": true}), &mut r).unwrap();
        assert_eq!(g.phase, Phase::Play);
        // Or the pause runs out.
        g.phase = Phase::Scored;
        g.pause = Pause::default();
        assert!(!g.tick(1000, &mut r));
        assert!(!g.tick(1000 + cards::PAUSE_MS - 1, &mut r));
        assert!(g.tick(1000 + cards::PAUSE_MS, &mut r));
        assert_eq!(g.phase, Phase::Play);
    }

    #[test]
    fn bots_finish_whole_games() {
        for (seed, n) in [(1u64, 2usize), (2, 4), (3, 2), (4, 4), (5, 2), (6, 4)] {
            let mut r = crate::games::test_rng(seed);
            let mut g = Pisti::new(n, &json!({"target": if seed % 2 == 0 { 151 } else { 101 }}), &mut r);
            g.set_bots(&vec![true; n]);
            let mut now = 0;
            let mut guard = 0;
            while g.outcome().is_none() {
                match g.turn() {
                    Some(s) => {
                        let before: usize = g.hands.iter().map(Vec::len).sum::<usize>() + g.deck.len();
                        assert!(g.bot_move(s, &mut r));
                        let after: usize = g.hands.iter().map(Vec::len).sum::<usize>() + g.deck.len();
                        assert!(after < before || g.phase == Phase::Scored || g.hand_no > 1);
                    }
                    None => {
                        now += cards::PAUSE_MS;
                        g.tick(now, &mut r);
                    }
                }
                // Every card is somewhere, once.
                if g.phase == Phase::Play {
                    let total = g.deck.len() + g.pile.len() + g.hands.iter().map(Vec::len).sum::<usize>() + g.taken.iter().map(Vec::len).sum::<usize>();
                    assert_eq!(total, 52);
                }
                guard += 1;
                assert!(guard < 20_000);
            }
            let o = g.outcome().unwrap();
            assert!(o.scores.iter().any(|s| *s >= g.target));
            assert_eq!(o.scores.len(), n);
            assert!(!o.winners.is_empty());
        }
    }
}
