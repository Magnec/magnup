//! King (karar 0048): four players, 13 cards each, twenty hands. Before each hand the
//! chooser (in turn, to the right) picks the contract; everyone chooses five times: two
//! trump games (koz) and three penalties (ceza), and each penalty may be played at most
//! twice in a game. The chooser leads; play goes to the right; follow suit.
//!
//! Penalties (points for each card or trick taken):
//! - El almaz: −50 a trick · Kupa almaz: −30 a kupa · Erkek almaz: −60 a papaz or vale
//! - Kız almaz: −100 a kız · Rıfkı: −320 for the kupa papazı · Son iki: −180 for each of
//!   the last two tricks.
//!
//! A trump game scores +50 a trick; unable to follow, a player must trump; trumps are not
//! led before one has been played on another suit. In kupa almaz and rıfkı kupa is not
//! led before a kupa has been played (unless nothing else is left). Unable to follow, a
//! player holding a penalty card of the game must play one (kupa, kız, papaz/vale, the
//! kupa papazı); following, a penalty card the trick already beats must be dropped
//! (rıfkı, kız almaz, erkek almaz). A penalty hand ends as soon as its penalty cards are
//! all taken. The twenty contracts add up to zero.
//!
//! Moves: `{"contract": "el"|"kupa"|"erkek"|"kiz"|"rifki"|"soniki"}`,
//! `{"contract": "koz", "trump": suit}`, `{"card": id}`, `{"next": true}`.

use super::cards::{self, Card, Log, Pause, Rules, HEARTS, JACK, KING as PAPAZ, QUEEN};
use super::{Game, Outcome};
use rand::rngs::StdRng;
use rand::Rng;
use serde_json::{json, Value};

pub const HANDS: u32 = 20;
pub const PENALTIES: [&str; 6] = ["el", "kupa", "erkek", "kiz", "rifki", "soniki"];
/// The penalty games' names: `game.king.penalty.<key>` in the catalogue.
fn penalty_name(p: usize) -> String {
    tx!(&format!("game.king.penalty.{}", PENALTIES[p]))
}
const EL: usize = 0;
const KUPA: usize = 1;
const ERKEK: usize = 2;
const KIZ: usize = 3;
const RIFKI: usize = 4;
const SONIKI: usize = 5;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Contract {
    Penalty(usize),
    Trump(u8),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase {
    Choose,
    Play,
    Scored,
}

pub struct King {
    hands: Vec<Vec<Card>>,
    chooser: usize,
    turn: usize,
    phase: Phase,
    contract: Option<Contract>,
    /// Times each penalty was played; trump and penalty games chosen per seat.
    used: [u8; 6],
    koz_used: Vec<u8>,
    ceza_used: Vec<u8>,
    trick: Vec<(usize, Card)>,
    leader: usize,
    tricks: Vec<u8>,
    trick_no: u8,
    last: Option<(Vec<(usize, Card)>, usize)>,
    broken: bool,
    played: Vec<Card>,
    /// Penalty cards each seat took this hand.
    taken: Vec<Vec<Card>>,
    hand_points: Vec<i64>,
    scores: Vec<i64>,
    hand_no: u32,
    history: Vec<Value>,
    pause: Pause,
    log: Log,
    result: Option<Outcome>,
    bots: Vec<bool>,
}

/// Is `c` a card this penalty game punishes?
fn penalty_card(p: usize, c: Card) -> bool {
    match p {
        KUPA => c.suit() == HEARTS,
        ERKEK => c.rank() == PAPAZ || c.rank() == JACK,
        KIZ => c.rank() == QUEEN,
        RIFKI => c == Card::new(HEARTS, PAPAZ),
        _ => false,
    }
}

impl King {
    pub fn new(rng: &mut StdRng) -> King {
        let mut g = King {
            hands: vec![vec![]; 4],
            chooser: rng.random_range(0..4),
            turn: 0,
            phase: Phase::Choose,
            contract: None,
            used: [0; 6],
            koz_used: vec![0; 4],
            ceza_used: vec![0; 4],
            trick: vec![],
            leader: 0,
            tricks: vec![0; 4],
            trick_no: 0,
            last: None,
            broken: false,
            played: vec![],
            taken: vec![vec![]; 4],
            hand_points: vec![0; 4],
            scores: vec![0; 4],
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

    fn deal(&mut self, rng: &mut StdRng) {
        self.hand_no += 1;
        let d = cards::shuffled(rng);
        for s in 0..4 {
            let mut h: Vec<Card> = d[s * 13..(s + 1) * 13].to_vec();
            cards::sort_hand(&mut h);
            self.hands[s] = h;
        }
        self.contract = None;
        self.trick.clear();
        self.tricks = vec![0; 4];
        self.trick_no = 0;
        self.last = None;
        self.broken = false;
        self.played.clear();
        self.taken = vec![vec![]; 4];
        self.hand_points = vec![0; 4];
        self.pause = Pause::default();
        self.phase = Phase::Choose;
        self.turn = self.chooser;
        self.log.push(json!({"t": "hand", "hand": self.hand_no, "chooser": self.chooser}));
        self.log.push(json!({"t": "deal", "counts": [13, 13, 13, 13]}));
    }

    /// What `seat` may choose now: "koz" and the penalty keys.
    pub fn options(&self, seat: usize) -> Vec<&'static str> {
        let mut v = Vec::new();
        if self.koz_used[seat] < 2 {
            v.push("koz");
        }
        if self.ceza_used[seat] < 3 {
            for (i, k) in PENALTIES.iter().enumerate() {
                if self.used[i] < 2 {
                    v.push(*k);
                }
            }
        }
        v
    }

    fn trump(&self) -> Option<u8> {
        match self.contract {
            Some(Contract::Trump(t)) => Some(t),
            _ => None,
        }
    }

    fn penalty(&self) -> Option<usize> {
        match self.contract {
            Some(Contract::Penalty(p)) => Some(p),
            _ => None,
        }
    }

    pub fn legal(&self, seat: usize) -> Vec<Card> {
        if self.phase != Phase::Play || self.turn != seat || self.result.is_some() {
            return vec![];
        }
        let hand = &self.hands[seat];
        let trump = self.trump();
        let no_lead = match self.contract {
            Some(Contract::Trump(t)) if !self.broken => Some(t),
            Some(Contract::Penalty(KUPA | RIFKI)) if !self.broken => Some(HEARTS),
            _ => None,
        };
        let r = Rules { trump, must_beat: false, must_trump: trump.is_some(), overtrump: false, no_lead };
        let cands = cards::legal(hand, &self.trick, &r);
        let Some(p) = self.penalty() else { return cands };
        let Some(&(_, first)) = self.trick.first() else { return cands };
        let led = first.suit();
        let forced: Vec<Card> = if cands.iter().all(|c| c.suit() == led) && hand.iter().any(|c| c.suit() == led) {
            if matches!(p, ERKEK | KIZ | RIFKI) {
                let best = self.trick.iter().filter(|(_, c)| c.suit() == led).map(|(_, c)| c.rank()).max().unwrap_or(0);
                cands.iter().copied().filter(|c| penalty_card(p, *c) && c.rank() < best).collect()
            } else {
                vec![]
            }
        } else {
            cands.iter().copied().filter(|c| penalty_card(p, *c)).collect()
        };
        if forced.is_empty() {
            cands
        } else {
            forced
        }
    }

    fn choose(&mut self, seat: usize, mv: &Value) -> Result<(), String> {
        let key = mv["contract"].as_str().ok_or(tx!("game.king.err.pick"))?;
        if !self.options(seat).contains(&key) {
            return Err(if key == "koz" {
                tx!("game.king.err.two_trumps")
            } else if self.ceza_used[seat] >= 3 {
                tx!("game.king.err.three_penalties")
            } else if PENALTIES.contains(&key) {
                tx!("game.king.err.played_twice")
            } else {
                tx!("game.err.unknown_kind")
            });
        }
        let c = if key == "koz" {
            let t = mv["trump"].as_u64().filter(|s| *s < 4).ok_or(tx!("game.cards.err.pick_trump"))? as u8;
            self.koz_used[seat] += 1;
            Contract::Trump(t)
        } else {
            let p = PENALTIES.iter().position(|k| *k == key).unwrap();
            self.used[p] += 1;
            self.ceza_used[seat] += 1;
            Contract::Penalty(p)
        };
        self.contract = Some(c);
        self.phase = Phase::Play;
        self.leader = seat;
        self.turn = seat;
        self.log.push(json!({"t": "contract", "seat": seat, "contract": key, "trump": self.trump()}));
        Ok(())
    }

    fn why_not(&self, seat: usize, c: Card) -> String {
        let hand = &self.hands[seat];
        let Some(&(_, first)) = self.trick.first() else {
            return if self.trump().is_some() { tx!("game.cards.err.trump_not_broken") } else { tx!("game.king.err.hearts_not_broken") };
        };
        let led = first.suit();
        if c.suit() != led && hand.iter().any(|x| x.suit() == led) {
            return tx!("game.cards.err.follow_suit", suit = cards::suit_name(led));
        }
        if let Some(t) = self.trump() {
            if c.suit() != t {
                return tx!("game.cards.err.must_trump");
            }
        }
        match self.penalty() {
            Some(RIFKI) => tx!("game.king.err.must_rifki"),
            Some(KUPA) => tx!("game.king.err.must_heart"),
            Some(KIZ) => tx!("game.king.err.must_queen"),
            Some(ERKEK) => tx!("game.king.err.must_king_jack"),
            _ => tx!("game.king.err.not_now"),
        }
    }

    /// Points the trick just taken costs (or brings) its taker.
    fn trick_points(&self, trick: &[(usize, Card)]) -> i64 {
        let count = |f: &dyn Fn(Card) -> bool| trick.iter().filter(|(_, c)| f(*c)).count() as i64;
        match self.contract {
            Some(Contract::Trump(_)) => 50,
            Some(Contract::Penalty(EL)) => -50,
            Some(Contract::Penalty(KUPA)) => -30 * count(&|c| c.suit() == HEARTS),
            Some(Contract::Penalty(ERKEK)) => -60 * count(&|c| c.rank() == PAPAZ || c.rank() == JACK),
            Some(Contract::Penalty(KIZ)) => -100 * count(&|c| c.rank() == QUEEN),
            Some(Contract::Penalty(RIFKI)) => -320 * count(&|c| c == Card::new(HEARTS, PAPAZ)),
            Some(Contract::Penalty(SONIKI)) if self.trick_no >= 12 => -180,
            _ => 0,
        }
    }

    fn play_card(&mut self, seat: usize, c: Card) -> Result<(), String> {
        if !self.hands[seat].contains(&c) {
            return Err(tx!("game.err.card_not_in_hand"));
        }
        if !self.legal(seat).contains(&c) {
            return Err(self.why_not(seat, c));
        }
        self.hands[seat].retain(|x| *x != c);
        let led = self.trick.first().map(|(_, f)| f.suit());
        match self.contract {
            Some(Contract::Trump(t)) if c.suit() == t && led != Some(t) => self.broken = true,
            Some(Contract::Penalty(KUPA | RIFKI)) if c.suit() == HEARTS => self.broken = true,
            _ => {}
        }
        self.trick.push((seat, c));
        self.played.push(c);
        self.log.push(json!({"t": "play", "seat": seat, "card": c.json()}));
        if self.trick.len() < 4 {
            self.turn = (seat + 1) % 4;
            return Ok(());
        }
        self.trick_no += 1;
        let w = cards::trick_winner(&self.trick, self.trump());
        let pts = self.trick_points(&self.trick);
        self.tricks[w] += 1;
        self.hand_points[w] += pts;
        if let Some(p) = self.penalty() {
            let pen: Vec<Card> = self.trick.iter().map(|(_, c)| *c).filter(|c| penalty_card(p, *c)).collect();
            self.taken[w].extend(pen);
        }
        self.last = Some((std::mem::take(&mut self.trick), w));
        self.log.push(json!({"t": "trick", "seat": w, "points": pts, "tricks": self.tricks}));
        self.leader = w;
        self.turn = w;
        // A penalty game ends once its cards are all taken.
        let over = match self.penalty() {
            Some(p @ (KUPA | ERKEK | KIZ | RIFKI)) => !self.hands.iter().flatten().any(|c| penalty_card(p, *c)),
            _ => false,
        };
        if over || self.hands.iter().all(Vec::is_empty) {
            self.score_hand(over && !self.hands.iter().all(Vec::is_empty));
        }
        Ok(())
    }

    fn score_hand(&mut self, early: bool) {
        for s in 0..4 {
            self.scores[s] += self.hand_points[s];
        }
        let (key, trump) = match self.contract {
            Some(Contract::Trump(t)) => ("koz", Some(t)),
            Some(Contract::Penalty(p)) => (PENALTIES[p], None),
            None => ("", None),
        };
        self.history.push(json!({"hand": self.hand_no, "chooser": self.chooser, "contract": key, "trump": trump, "points": self.hand_points, "tricks": self.tricks, "trick_no": self.trick_no}));
        self.log.push(json!({"t": "scored", "hand": self.hand_no, "points": self.hand_points, "scores": self.scores, "early": early}));
        if self.hand_no >= HANDS {
            let best = *self.scores.iter().max().unwrap();
            let winners: Vec<usize> = (0..4).filter(|s| self.scores[*s] == best).collect();
            self.result = Some(Outcome { winners, draw: false, scores: self.scores.clone(), reason: tx!("game.king.twenty_hands") });
        } else {
            self.phase = Phase::Scored;
            self.pause = Pause::default();
        }
    }

    fn next_hand(&mut self, rng: &mut StdRng) {
        self.chooser = (self.chooser + 1) % 4;
        self.deal(rng);
    }

    /// How much a penalty game should cost this hand (computer player's choice).
    fn danger(&self, seat: usize, p: usize) -> f64 {
        let hand = &self.hands[seat];
        let len = |s: u8| hand.iter().filter(|c| c.suit() == s).count();
        let lows = |s: u8| hand.iter().filter(|c| c.suit() == s && c.rank() <= 7).count();
        match p {
            EL => hand.iter().map(|c| (c.rank() as f64 - 9.0).max(0.0) * 14.0).sum(),
            KUPA => {
                let h: f64 = hand.iter().filter(|c| c.suit() == HEARTS).map(|c| (c.rank() as f64 - 7.0).max(0.0) * 11.0).sum();
                h + if lows(HEARTS) == 0 && len(HEARTS) > 0 { 40.0 } else { 0.0 }
            }
            ERKEK => hand
                .iter()
                .filter(|c| c.rank() == PAPAZ || c.rank() == JACK)
                .map(|c| {
                    let short = len(c.suit()) <= 3 && lows(c.suit()) < 2;
                    60.0 * if short { 0.8 } else { 0.35 }
                })
                .sum::<f64>()
                + hand.iter().filter(|c| c.rank() == 14).count() as f64 * 25.0,
            KIZ => hand
                .iter()
                .filter(|c| c.rank() == QUEEN)
                .map(|c| 100.0 * if len(c.suit()) <= 3 && lows(c.suit()) < 2 { 0.75 } else { 0.3 })
                .sum::<f64>()
                + hand.iter().filter(|c| c.rank() >= PAPAZ).count() as f64 * 18.0,
            RIFKI => {
                let k = hand.contains(&Card::new(HEARTS, PAPAZ));
                let a = hand.contains(&Card::new(HEARTS, 14));
                320.0
                    * match (k, len(HEARTS)) {
                        (true, 0..=2) => 0.85,
                        (true, 3..=4) => 0.45,
                        (true, _) => 0.25,
                        (false, _) if a => 0.3,
                        (false, 0) => 0.2,
                        _ => 0.1,
                    }
            }
            _ => hand.iter().filter(|c| c.rank() >= PAPAZ).count() as f64 * 35.0 + 40.0,
        }
    }

    fn bot_contract(&self, seat: usize) -> Value {
        let opts = self.options(seat);
        let (t, e) = cards::best_trump(&self.hands[seat]);
        let picks_left = 5 - self.koz_used[seat] - self.ceza_used[seat];
        let koz_left = 2 - self.koz_used[seat];
        let pens: Vec<usize> = (0..6).filter(|p| opts.contains(&PENALTIES[*p])).collect();
        if opts.contains(&"koz") && (e >= 5.0 || koz_left >= picks_left || pens.is_empty()) {
            return json!({"contract": "koz", "trump": t});
        }
        let p = *pens.iter().min_by(|a, b| self.danger(seat, **a).total_cmp(&self.danger(seat, **b))).unwrap();
        json!({"contract": PENALTIES[p]})
    }

    fn bot_card(&self, seat: usize) -> Option<Card> {
        let legal = self.legal(seat);
        if legal.len() <= 1 {
            return legal.first().copied();
        }
        let hand = &self.hands[seat];
        let Some(p) = self.penalty() else {
            return Some(cards::play_for_tricks(hand, &legal, &self.trick, self.trump(), seat, None, 4, &self.played));
        };
        let pen = |c: &Card| penalty_card(p, *c);
        let early_soniki = p == SONIKI && self.trick_no < 10;
        if self.trick.is_empty() {
            if early_soniki {
                return legal.iter().max_by_key(|c| c.rank()).copied();
            }
            return legal.iter().min_by_key(|c| (pen(c), c.rank(), std::cmp::Reverse(hand.iter().filter(|x| x.suit() == c.suit()).count()))).copied();
        }
        let led = self.trick[0].1.suit();
        let wins = |c: &Card| {
            let mut t = self.trick.clone();
            t.push((seat, *c));
            cards::trick_winner(&t, None) == seat
        };
        if legal.iter().all(|c| c.suit() == led) {
            if early_soniki {
                return legal.iter().max_by_key(|c| c.rank()).copied();
            }
            let losers: Vec<Card> = legal.iter().copied().filter(|c| !wins(c)).collect();
            if !losers.is_empty() {
                return losers.iter().max_by_key(|c| (pen(c), c.rank())).copied();
            }
            // It takes the trick anyway: with the highest harmless card, or the lowest.
            let safe: Vec<Card> = legal.iter().copied().filter(|c| !pen(c)).collect();
            return if safe.is_empty() { legal.iter().min_by_key(|c| c.rank()).copied() } else { safe.iter().max_by_key(|c| c.rank()).copied() };
        }
        // Void: shed a penalty card, else the highest card of the shortest suit.
        let len = |s: u8| hand.iter().filter(|c| c.suit() == s).count();
        legal.iter().max_by_key(|c| (pen(c), c.rank() >= QUEEN, std::cmp::Reverse(len(c.suit())), c.rank())).copied()
    }
}

impl Game for King {
    fn view(&self, seat: Option<usize>) -> Value {
        let phase = match (self.result.is_some(), self.phase) {
            (true, _) => "done",
            (_, Phase::Choose) => "choose",
            (_, Phase::Play) => "play",
            (_, Phase::Scored) => "scored",
        };
        let pair = |t: &[(usize, Card)]| json!(t.iter().map(|(s, c)| json!({"seat": s, "card": c.json()})).collect::<Vec<_>>());
        let contract = self.contract.map(|c| match c {
            Contract::Trump(t) => json!({"key": "koz", "name": tx!("game.king.trump", suit = cards::suit_name(t)), "trump": t}),
            Contract::Penalty(p) => json!({"key": PENALTIES[p], "name": penalty_name(p), "trump": null}),
        });
        let mut v = json!({
            "phase": phase,
            "hand": seat.map(|s| cards::cards_json(&self.hands[s])),
            "counts": self.hands.iter().map(Vec::len).collect::<Vec<_>>(),
            "chooser": self.chooser,
            "contract": contract,
            "trump": self.trump(),
            "used": PENALTIES.iter().enumerate().map(|(i, k)| (k.to_string(), json!(self.used[i]))).collect::<serde_json::Map<_, _>>(),
            "koz_used": self.koz_used,
            "ceza_used": self.ceza_used,
            "trick": pair(&self.trick),
            "leader": self.leader,
            "tricks": self.tricks,
            "trick_no": self.trick_no,
            "last_trick": self.last.as_ref().map(|(t, w)| json!({"cards": pair(t), "winner": w})),
            "broken": self.broken,
            "taken": self.taken.iter().map(|t| cards::cards_json(t)).collect::<Vec<_>>(),
            "hand_points": self.hand_points,
            "scores": self.scores,
            "hand_no": self.hand_no,
            "hands_total": HANDS,
            "turn": self.turn,
            "history": self.history,
            "ready": self.pause.ready,
            "log": self.log.json(),
            "seq": self.log.n,
        });
        if let Some(s) = seat {
            if self.phase == Phase::Choose && self.turn == s && self.result.is_none() {
                v["options"] = json!(self.options(s));
            }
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
        if seat != self.turn || self.phase == Phase::Scored {
            return Err(tx!("game.err.not_your_turn"));
        }
        match self.phase {
            Phase::Choose => self.choose(seat, mv),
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
            let winners = (0..4).filter(|s| *s != seat).collect();
            self.result = Some(Outcome { winners, draw: false, scores: self.scores.clone(), reason: tx!("game.reason.player_left") });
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
            Phase::Choose => self.bot_contract(seat),
            Phase::Play => match self.bot_card(seat) {
                Some(c) => json!({"card": c.0}),
                None => return false,
            },
            Phase::Scored => return false,
        };
        self.play(seat, &mv, rng).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use crate::i18n::PipeTr;
    use super::*;
    use crate::games::cards::{ACE, CLUBS, DIAMONDS, SPADES};

    fn c(s: u8, r: u8) -> Card {
        Card::new(s, r)
    }

    fn game() -> (King, StdRng) {
        let mut r = crate::games::test_rng(3);
        let g = King::new(&mut r);
        (g, r)
    }

    #[test]
    fn contract_choice_rules() {
        let (mut g, mut r) = game();
        let s = g.chooser;
        assert_eq!(g.options(s).len(), 7);
        assert!(g.play(s, &json!({"contract": "koz"}), &mut r).unwrap_err().pipe_tr().contains("Kozu seç"));
        g.play(s, &json!({"contract": "rifki"}), &mut r).unwrap();
        assert_eq!(g.phase, Phase::Play);
        assert_eq!(g.turn, s, "the chooser leads");
        // Rıfkı twice, then no more.
        g.used[RIFKI] = 2;
        assert!(!g.options((s + 1) % 4).contains(&"rifki"));
        // Three penalties chosen: only koz.
        g.ceza_used[1] = 3;
        assert_eq!(g.options(1), vec!["koz"]);
        g.koz_used[2] = 2;
        assert!(!g.options(2).contains(&"koz"));
    }

    fn setup(contract: Contract, hands: [Vec<Card>; 4]) -> King {
        let (mut g, _) = game();
        g.contract = Some(contract);
        g.phase = Phase::Play;
        g.turn = 0;
        g.leader = 0;
        g.hands = hands.to_vec();
        g
    }

    #[test]
    fn rifki_rules_and_early_end() {
        let mut r = crate::games::test_rng(1);
        let mut g = setup(
            Contract::Penalty(RIFKI),
            [vec![c(HEARTS, ACE), c(SPADES, 2)], vec![c(HEARTS, PAPAZ), c(HEARTS, 3), c(SPADES, 3)], vec![c(CLUBS, 4), c(HEARTS, PAPAZ - 1)], vec![c(DIAMONDS, 5), c(CLUBS, 6)]],
        );
        // Kupa cannot be led before it is broken.
        assert!(g.play(0, &json!({"card": c(HEARTS, ACE).0}), &mut r).unwrap_err().pipe_tr().contains("Kupa"));
        g.play(0, &json!({"card": c(SPADES, 2).0}), &mut r).unwrap();
        g.play(1, &json!({"card": c(SPADES, 3).0}), &mut r).unwrap();
        // Void in spades holding the rıfkı… seat 2 has no rıfkı, any card.
        g.play(2, &json!({"card": c(CLUBS, 4).0}), &mut r).unwrap();
        g.play(3, &json!({"card": c(CLUBS, 6).0}), &mut r).unwrap();
        assert_eq!(g.turn, 1);
        // Seat 1 leads (hearts still not broken, but it holds spades no more: only hearts).
        g.play(1, &json!({"card": c(HEARTS, 3).0}), &mut r).unwrap();
        assert!(g.broken);
        g.play(2, &json!({"card": c(HEARTS, PAPAZ - 1).0}), &mut r).unwrap();
        g.play(3, &json!({"card": c(DIAMONDS, 5).0}), &mut r).unwrap();
        // Seat 0 takes with the ace.
        g.play(0, &json!({"card": c(HEARTS, ACE).0}), &mut r).unwrap();
        assert_eq!(g.turn, 0);
        // Seat 0 is out of cards in this rigged test; make the rıfkı forced: ace on the table.
        let mut g = setup(Contract::Penalty(RIFKI), [vec![c(HEARTS, ACE)], vec![c(HEARTS, PAPAZ), c(HEARTS, 3)], vec![c(CLUBS, 4)], vec![c(DIAMONDS, 5)]]);
        g.broken = true;
        g.play(0, &json!({"card": c(HEARTS, ACE).0}), &mut r).unwrap();
        assert_eq!(g.legal(1), vec![c(HEARTS, PAPAZ)], "the ace beats the papaz: drop it");
        g.play(1, &json!({"card": c(HEARTS, PAPAZ).0}), &mut r).unwrap();
        g.play(2, &json!({"card": c(CLUBS, 4).0}), &mut r).unwrap();
        g.play(3, &json!({"card": c(DIAMONDS, 5).0}), &mut r).unwrap();
        // The rıfkı is taken: the hand is over at once.
        assert_eq!(g.hand_points, vec![-320, 0, 0, 0]);
        assert_eq!(g.phase, Phase::Scored);
        assert_eq!(g.history[0]["contract"], "rifki");
    }

    #[test]
    fn void_must_shed_penalty_cards_and_trump() {
        let g = {
            let mut g = setup(Contract::Penalty(KIZ), [vec![c(SPADES, 2)], vec![c(HEARTS, QUEEN), c(CLUBS, 9), c(CLUBS, QUEEN)], vec![], vec![]]);
            g.trick = vec![(0, c(SPADES, 2))];
            g.turn = 1;
            g
        };
        assert_eq!(g.legal(1), vec![c(HEARTS, QUEEN), c(CLUBS, QUEEN)]);
        let mut g = setup(Contract::Penalty(KUPA), [vec![], vec![c(HEARTS, 4), c(CLUBS, 9)], vec![], vec![]]);
        g.trick = vec![(0, c(SPADES, 2))];
        g.turn = 1;
        assert_eq!(g.legal(1), vec![c(HEARTS, 4)]);
        let mut g = setup(Contract::Trump(DIAMONDS), [vec![], vec![c(DIAMONDS, 4), c(CLUBS, 9)], vec![], vec![]]);
        g.trick = vec![(0, c(SPADES, 2))];
        g.turn = 1;
        assert_eq!(g.legal(1), vec![c(DIAMONDS, 4)]);
        // Erkek almaz: a papaz beaten by the ace must drop.
        let mut g = setup(Contract::Penalty(ERKEK), [vec![], vec![c(SPADES, PAPAZ), c(SPADES, 3)], vec![], vec![]]);
        g.trick = vec![(0, c(SPADES, ACE))];
        g.turn = 1;
        assert_eq!(g.legal(1), vec![c(SPADES, PAPAZ)]);
        assert!(g.why_not(1, c(SPADES, 3)).pipe_tr().contains("Papaz"));
    }

    #[test]
    fn trick_points() {
        let (mut g, _) = game();
        let t = [(0, c(HEARTS, QUEEN)), (1, c(HEARTS, PAPAZ)), (2, c(SPADES, JACK)), (3, c(HEARTS, 2))];
        for (cn, pts) in [(Contract::Penalty(EL), -50), (Contract::Penalty(KUPA), -90), (Contract::Penalty(ERKEK), -120), (Contract::Penalty(KIZ), -100), (Contract::Penalty(RIFKI), -320), (Contract::Trump(SPADES), 50)] {
            g.contract = Some(cn);
            assert_eq!(g.trick_points(&t), pts, "{cn:?}");
        }
        g.contract = Some(Contract::Penalty(SONIKI));
        g.trick_no = 11;
        assert_eq!(g.trick_points(&t), 0);
        g.trick_no = 12;
        assert_eq!(g.trick_points(&t), -180);
    }

    #[test]
    fn bots_play_twenty_hands_that_add_up_to_zero() {
        for seed in 0..4u64 {
            let mut r = crate::games::test_rng(100 + seed);
            let mut g = King::new(&mut r);
            g.set_bots(&[true; 4]);
            let mut now = 0;
            let mut guard = 0;
            while g.outcome().is_none() {
                match g.turn() {
                    Some(s) => assert!(g.bot_move(s, &mut r), "stuck in {:?} hand {}", g.phase, g.hand_no),
                    None => {
                        // The first tick starts the pause, a later one ends it.
                        assert!(!g.tick(now, &mut r));
                        now += cards::PAUSE_MS;
                        assert!(g.tick(now, &mut r));
                    }
                }
                guard += 1;
                assert!(guard < 5000);
            }
            assert_eq!(g.history.len(), 20);
            assert_eq!(g.scores.iter().sum::<i64>(), 0, "{:?}", g.scores);
            assert_eq!(g.used, [2; 6]);
            assert_eq!(g.koz_used, vec![2; 4]);
            assert_eq!(g.ceza_used, vec![3; 4]);
            let o = g.outcome().unwrap();
            assert_eq!(o.scores, g.scores);
        }
    }
}
