//! Playing cards shared by pişti, batak and King (karar 0048): a 52-card French deck,
//! trick rules (follow suit, beat, trump, overtrump, suits that may not be led yet), the
//! public event log the apps animate from, and the bits the computer players share.
//!
//! A card is one byte: `suit * 13 + rank - 2`. Suits: 0 maça (♠), 1 kupa (♥), 2 karo (♦),
//! 3 sinek (♣). Ranks 2–14 (11 vale, 12 kız, 13 papaz, 14 as). On the wire a card is
//! `{"id", "s", "r"}`; moves name a card by its `id`.

use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use serde_json::{json, Value};
use std::collections::VecDeque;

pub const SPADES: u8 = 0;
pub const HEARTS: u8 = 1;
pub const DIAMONDS: u8 = 2;
pub const CLUBS: u8 = 3;
pub const JACK: u8 = 11;
pub const QUEEN: u8 = 12;
pub const KING: u8 = 13;
pub const ACE: u8 = 14;

/// Suit keys, by suit number (`game.suit.<key>` in the catalogue).
pub const SUITS: [&str; 4] = ["spades", "hearts", "diamonds", "clubs"];

/// A suit's name, lower case, as a deferred text.
pub fn suit_name(suit: u8) -> String {
    tx!(&format!("game.suit.{}", SUITS[suit as usize % 4]))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub struct Card(pub u8);

impl Card {
    pub fn new(suit: u8, rank: u8) -> Card {
        debug_assert!(suit < 4 && (2..=14).contains(&rank));
        Card(suit * 13 + rank - 2)
    }
    pub fn suit(self) -> u8 {
        self.0 / 13
    }
    pub fn rank(self) -> u8 {
        self.0 % 13 + 2
    }
    pub fn json(self) -> Value {
        json!({"id": self.0, "s": self.suit(), "r": self.rank()})
    }
}

/// The 52 cards in order.
pub fn deck() -> Vec<Card> {
    (0..52).map(Card).collect()
}

pub fn shuffled(rng: &mut StdRng) -> Vec<Card> {
    let mut d = deck();
    d.shuffle(rng);
    d
}

/// The card a move names (`{"card": id}`), if it is one.
pub fn card_of(mv: &Value) -> Option<Card> {
    mv["card"].as_u64().filter(|x| *x < 52).map(|x| Card(x as u8))
}

/// Hands sorted the way people hold them: suits alternating in colour (♠ ♥ ♣ ♦), high
/// to low inside a suit.
pub fn sort_hand(h: &mut [Card]) {
    const ORDER: [u8; 4] = [0, 1, 3, 2];
    h.sort_by_key(|c| (ORDER.iter().position(|s| *s == c.suit()).unwrap_or(0), std::cmp::Reverse(c.rank())));
}

pub fn cards_json(v: &[Card]) -> Value {
    json!(v.iter().map(|c| c.json()).collect::<Vec<_>>())
}

/// The seat whose card takes the trick: the highest trump, else the highest card of the
/// suit that was led.
pub fn trick_winner(trick: &[(usize, Card)], trump: Option<u8>) -> usize {
    let led = trick[0].1.suit();
    let mut best = trick[0];
    for &(s, c) in &trick[1..] {
        let b = best.1;
        let beats = if Some(c.suit()) == trump && Some(b.suit()) != trump {
            true
        } else if c.suit() == b.suit() {
            c.rank() > b.rank()
        } else {
            false
        };
        if beats && (c.suit() == led || Some(c.suit()) == trump) {
            best = (s, c);
        }
    }
    best.0
}

/// What a trick game asks of the cards played.
#[derive(Clone, Copy, Debug, Default)]
pub struct Rules {
    pub trump: Option<u8>,
    /// Following suit, play higher than the best card of that suit when able (batak),
    /// unless the trick has been trumped.
    pub must_beat: bool,
    /// Unable to follow, play a trump when holding one.
    pub must_trump: bool,
    /// Trumping, beat the trumps already in the trick when able.
    pub overtrump: bool,
    /// A suit that may not be led yet (trumps before they are broken; hearts in kupa
    /// almaz and rıfkı) unless the hand holds nothing else.
    pub no_lead: Option<u8>,
}

/// The cards of `hand` that may be played on `trick` under `r`.
pub fn legal(hand: &[Card], trick: &[(usize, Card)], r: &Rules) -> Vec<Card> {
    let Some(&(_, first)) = trick.first() else {
        if let Some(s) = r.no_lead {
            let v: Vec<Card> = hand.iter().copied().filter(|c| c.suit() != s).collect();
            if !v.is_empty() {
                return v;
            }
        }
        return hand.to_vec();
    };
    let led = first.suit();
    let follow: Vec<Card> = hand.iter().copied().filter(|c| c.suit() == led).collect();
    if !follow.is_empty() {
        if r.must_beat {
            let trumped = r.trump.is_some_and(|t| t != led && trick.iter().any(|(_, c)| c.suit() == t));
            if !trumped {
                let best = trick.iter().filter(|(_, c)| c.suit() == led).map(|(_, c)| c.rank()).max().unwrap_or(0);
                let higher: Vec<Card> = follow.iter().copied().filter(|c| c.rank() > best).collect();
                if !higher.is_empty() {
                    return higher;
                }
            }
        }
        return follow;
    }
    if let (true, Some(t)) = (r.must_trump, r.trump) {
        let trumps: Vec<Card> = hand.iter().copied().filter(|c| c.suit() == t).collect();
        if !trumps.is_empty() {
            if r.overtrump {
                let best = trick.iter().filter(|(_, c)| c.suit() == t).map(|(_, c)| c.rank()).max().unwrap_or(0);
                let higher: Vec<Card> = trumps.iter().copied().filter(|c| c.rank() > best).collect();
                if !higher.is_empty() {
                    return higher;
                }
            }
            return trumps;
        }
    }
    hand.to_vec()
}

/// The public record of what happened, newest last. Every entry has a running number
/// `n`; the apps animate the entries they have not seen yet (a card flying from a seat,
/// a trick being swept up, a bid balloon) and the replay lists them.
#[derive(Default)]
pub struct Log {
    pub n: u64,
    items: VecDeque<Value>,
}

impl Log {
    const KEEP: usize = 28;

    pub fn push(&mut self, mut e: Value) {
        debug_assert!(e.get("n").is_none(), "a log entry's n is its number");
        self.n += 1;
        e["n"] = json!(self.n);
        self.items.push_back(e);
        while self.items.len() > Self::KEEP {
            self.items.pop_front();
        }
    }

    pub fn json(&self) -> Value {
        json!(self.items)
    }
}

/// Is `c` the highest card left in its suit: every higher card is in `mine` or was played
/// face up (the computer players only count what everyone saw)?
pub fn is_boss(c: Card, mine: &[Card], played: &[Card]) -> bool {
    (c.rank() + 1..=ACE).all(|r| {
        let x = Card::new(c.suit(), r);
        mine.contains(&x) || played.contains(&x)
    })
}

/// Tricks a hand should take with `trump` (None: no trump): a rough count for the
/// computer players' bids and contract choices.
pub fn estimate(hand: &[Card], trump: Option<u8>) -> f64 {
    let mut e = 0.0;
    let tlen = trump.map(|t| hand.iter().filter(|c| c.suit() == t).count()).unwrap_or(0);
    for s in 0..4u8 {
        let suit: Vec<u8> = hand.iter().filter(|c| c.suit() == s).map(|c| c.rank()).collect();
        let len = suit.len();
        let has = |r: u8| suit.contains(&r);
        if Some(s) == trump {
            e += if has(ACE) { 1.0 } else { 0.0 };
            e += if has(KING) && len >= 2 { 0.9 } else { 0.0 };
            e += if has(QUEEN) && len >= 3 { 0.6 } else { 0.0 };
            e += if has(JACK) && len >= 4 { 0.3 } else { 0.0 };
            e += (len as f64 - 3.0).max(0.0) * 0.85;
        } else {
            e += if has(ACE) { 0.95 } else { 0.0 };
            e += if has(KING) && len >= 2 { 0.65 } else { 0.0 };
            e += if has(QUEEN) && len >= 3 { 0.25 } else { 0.0 };
            if trump.is_none() {
                e += (len as f64 - 4.0).max(0.0) * 0.5;
            } else if tlen >= 3 {
                // Short side suits let the trumps ruff.
                e += match len {
                    0 => 0.9,
                    1 => 0.45,
                    2 => 0.15,
                    _ => 0.0,
                };
            }
        }
    }
    e
}

/// The best trump suit for a hand and the tricks it should take with it.
pub fn best_trump(hand: &[Card]) -> (u8, f64) {
    (0..4u8)
        .map(|s| (s, estimate(hand, Some(s)) + hand.iter().filter(|c| c.suit() == s).count() as f64 * 0.01))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap_or((SPADES, 0.0))
}

/// A trick game's computer player who wants tricks (batak, King's trump games): wins
/// cheaply when it can, gives the lowest card when it cannot or when its partner already
/// holds the trick.
#[allow(clippy::too_many_arguments)]
pub fn play_for_tricks(hand: &[Card], legal: &[Card], trick: &[(usize, Card)], trump: Option<u8>, seat: usize, partner: Option<usize>, players: usize, played: &[Card]) -> Card {
    if legal.len() == 1 {
        return legal[0];
    }
    let low = |v: &[Card]| -> Card {
        // Lowest, and a side card before a trump.
        *v.iter().min_by_key(|c| (Some(c.suit()) == trump, c.rank())).unwrap()
    };
    if trick.is_empty() {
        // A boss card of a side suit, then trumps when long in them, then low from the longest suit.
        if let Some(c) = legal.iter().filter(|c| Some(c.suit()) != trump && is_boss(**c, hand, played)).max_by_key(|c| c.rank()) {
            return *c;
        }
        if let Some(t) = trump {
            let trumps: Vec<Card> = legal.iter().copied().filter(|c| c.suit() == t).collect();
            if trumps.len() >= 4 || trumps.len() == legal.len() {
                if let Some(c) = trumps.iter().find(|c| is_boss(**c, hand, played)) {
                    return *c;
                }
            }
        }
        let side: Vec<Card> = legal.iter().copied().filter(|c| Some(c.suit()) != trump).collect();
        let pool = if side.is_empty() { legal.to_vec() } else { side };
        let longest = (0..4u8).max_by_key(|s| pool.iter().filter(|c| c.suit() == *s).count()).unwrap();
        let v: Vec<Card> = pool.iter().copied().filter(|c| c.suit() == longest).collect();
        return low(&v);
    }
    let now = trick_winner(trick, trump);
    let last = trick.len() + 1 == players;
    let partner_holds = partner == Some(now) && {
        let (_, c) = trick.iter().find(|(s, _)| *s == now).copied().unwrap();
        last || is_boss(c, hand, played)
    };
    if partner_holds {
        return low(legal);
    }
    let winners: Vec<Card> = legal
        .iter()
        .copied()
        .filter(|c| {
            let mut t = trick.to_vec();
            t.push((seat, *c));
            trick_winner(&t, trump) == seat
        })
        .collect();
    if winners.is_empty() {
        return low(legal);
    }
    if last {
        return *winners.iter().min_by_key(|c| (Some(c.suit()) == trump, c.rank())).unwrap();
    }
    // Not last: a card the others cannot beat, else the lowest winner when it is a trump
    // over a side suit, else give low.
    let led = trick[0].1.suit();
    if let Some(c) = winners.iter().filter(|c| is_boss(**c, hand, played) && (c.suit() == led || Some(c.suit()) == trump)).min_by_key(|c| c.rank()) {
        return *c;
    }
    if let Some(c) = winners.iter().filter(|c| Some(c.suit()) == trump && Some(led) != trump).min_by_key(|c| c.rank()) {
        return *c;
    }
    let w = *winners.iter().min_by_key(|c| c.rank()).unwrap();
    if w.rank() >= QUEEN {
        w
    } else {
        low(legal)
    }
}

/// How long the score of a finished hand stays on the table before the next deal, unless
/// every person at the table says "Devam" sooner.
pub const PAUSE_MS: i64 = 8000;

/// The pause between two hands.
#[derive(Default, Clone)]
pub struct Pause {
    /// When the pause began (the first tick that saw it).
    pub at: Option<i64>,
    /// Seats that pressed "Devam".
    pub ready: Vec<usize>,
}

impl Pause {
    /// Called every tick: true once the pause is over.
    pub fn tick(&mut self, now: i64) -> bool {
        match self.at {
            None => {
                self.at = Some(now);
                false
            }
            Some(a) => now - a >= PAUSE_MS,
        }
    }

    /// A seat is ready; true when every person (`people`) is.
    pub fn ready(&mut self, seat: usize, people: &[usize]) -> bool {
        if !self.ready.contains(&seat) {
            self.ready.push(seat);
        }
        people.iter().all(|p| self.ready.contains(p))
    }
}

/// Seats with people in them, from the table's computer flags (all seats when unknown).
pub fn people(bots: &[bool], n: usize) -> Vec<usize> {
    (0..n).filter(|i| !bots.get(*i).copied().unwrap_or(false)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(s: u8, r: u8) -> Card {
        Card::new(s, r)
    }

    #[test]
    fn cards_and_tricks() {
        assert_eq!(c(HEARTS, ACE).suit(), HEARTS);
        assert_eq!(c(HEARTS, ACE).rank(), ACE);
        assert_eq!(deck().len(), 52);
        // Highest of the led suit wins; an off-suit card never does; a trump does.
        let t = [(0, c(SPADES, 9)), (1, c(SPADES, KING)), (2, c(HEARTS, ACE)), (3, c(SPADES, 2))];
        assert_eq!(trick_winner(&t, None), 1);
        assert_eq!(trick_winner(&t, Some(HEARTS)), 2);
        let t = [(0, c(SPADES, 9)), (1, c(CLUBS, 3)), (2, c(CLUBS, ACE)), (3, c(SPADES, 2))];
        assert_eq!(trick_winner(&t, Some(CLUBS)), 2);
        assert_eq!(trick_winner(&t, Some(DIAMONDS)), 0);
    }

    #[test]
    fn legal_moves_follow_beat_trump() {
        let batak = Rules { trump: Some(HEARTS), must_beat: true, must_trump: true, overtrump: true, no_lead: Some(HEARTS) };
        let hand = vec![c(SPADES, 5), c(SPADES, QUEEN), c(HEARTS, 3), c(HEARTS, 10), c(CLUBS, 4)];
        // Leading: no trump before it is broken.
        assert_eq!(legal(&hand, &[], &batak), vec![c(SPADES, 5), c(SPADES, QUEEN), c(CLUBS, 4)]);
        // Must beat the jack of spades.
        assert_eq!(legal(&hand, &[(1, c(SPADES, JACK))], &batak), vec![c(SPADES, QUEEN)]);
        // Cannot beat the ace: any spade.
        assert_eq!(legal(&hand, &[(1, c(SPADES, ACE))], &batak).len(), 2);
        // Spades were trumped: any spade will do.
        assert_eq!(legal(&hand, &[(1, c(SPADES, 2)), (2, c(HEARTS, 2))], &batak).len(), 2);
        // Void in diamonds: trump, and over the 5 of hearts.
        assert_eq!(legal(&hand, &[(1, c(DIAMONDS, 2)), (2, c(HEARTS, 5))], &batak), vec![c(HEARTS, 10)]);
        assert_eq!(legal(&hand, &[(1, c(DIAMONDS, 2)), (2, c(HEARTS, ACE))], &batak).len(), 2);
        // Only follow, nothing more (King's penalty games).
        let plain = Rules::default();
        assert_eq!(legal(&hand, &[(1, c(SPADES, ACE))], &plain).len(), 2);
        assert_eq!(legal(&hand, &[(1, c(DIAMONDS, ACE))], &plain).len(), 5);
        // Only trumps left: they may be led.
        let trumps = vec![c(HEARTS, 3), c(HEARTS, 10)];
        assert_eq!(legal(&trumps, &[], &batak).len(), 2);
    }

    #[test]
    fn log_keeps_the_newest() {
        let mut l = Log::default();
        for i in 0..40 {
            l.push(json!({"t": "play", "i": i}));
        }
        let v = l.json();
        assert_eq!(v.as_array().unwrap().len(), Log::KEEP);
        assert_eq!(v[Log::KEEP - 1]["n"], 40);
    }

    #[test]
    fn estimates_like_strong_hands() {
        let strong: Vec<Card> = [ACE, KING, QUEEN, JACK, 10, 9].iter().map(|r| c(SPADES, *r)).chain([c(HEARTS, ACE), c(CLUBS, ACE), c(DIAMONDS, ACE), c(HEARTS, KING), c(CLUBS, 2), c(DIAMONDS, 2), c(HEARTS, 2)]).collect();
        let (t, e) = best_trump(&strong);
        assert_eq!(t, SPADES);
        assert!(e >= 8.0, "{e}");
        let weak: Vec<Card> = (2..=8).map(|r| c(HEARTS, r)).chain((2..=7).map(|r| c(CLUBS, r))).collect();
        assert!(estimate(&weak, Some(SPADES)) < 2.0);
    }
}
