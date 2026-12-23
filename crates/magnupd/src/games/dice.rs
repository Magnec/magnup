//! Zar: everyone rolls two dice once, in seat order; the highest total wins. A tie at the
//! top is rolled again among those tied. The server rolls. Move: {"roll": true}.

use super::{Game, Outcome};
use rand::rngs::StdRng;
use rand::Rng;
use serde_json::{json, Value};

pub struct Dice {
    /// The players still in (first round: everyone; after a tie: those tied).
    alive: Vec<usize>,
    /// Rolls of the current round, by seat.
    rolls: Vec<Option<[u8; 2]>>,
    /// Earlier rounds, for showing.
    history: Vec<Vec<Option<[u8; 2]>>>,
    resigned: Vec<usize>,
    winner: Option<usize>,
}

impl Dice {
    pub fn new(players: usize) -> Dice {
        Dice { alive: (0..players).collect(), rolls: vec![None; players], history: Vec::new(), resigned: Vec::new(), winner: None }
    }

    fn next(&self) -> Option<usize> {
        self.alive.iter().copied().find(|s| self.rolls[*s].is_none() && !self.resigned.contains(s))
    }

    fn settle(&mut self) {
        if self.next().is_some() {
            return;
        }
        let total = |s: usize| self.rolls[s].map(|r| (r[0] + r[1]) as i32).unwrap_or(-1);
        let best = self.alive.iter().map(|s| total(*s)).max().unwrap_or(-1);
        let top: Vec<usize> = self.alive.iter().copied().filter(|s| total(*s) == best && !self.resigned.contains(s)).collect();
        if top.len() == 1 {
            self.winner = Some(top[0]);
        } else if !top.is_empty() {
            let n = self.rolls.len();
            self.history.push(std::mem::replace(&mut self.rolls, vec![None; n]));
            self.alive = top;
        }
    }
}

impl Game for Dice {
    fn view(&self, _seat: Option<usize>) -> Value {
        json!({"rolls": self.rolls, "alive": self.alive, "history": self.history})
    }

    fn play(&mut self, seat: usize, _mv: &Value, rng: &mut StdRng) -> Result<(), String> {
        if self.next() != Some(seat) {
            return Err(tx!("game.err.not_your_turn"));
        }
        self.rolls[seat] = Some([rng.random_range(1..=6), rng.random_range(1..=6)]);
        self.settle();
        Ok(())
    }

    /// Time ran out: roll for them.
    fn bot_move(&mut self, seat: usize, rng: &mut StdRng) -> bool {
        self.turn() == Some(seat) && self.play(seat, &json!({}), rng).is_ok()
    }

    fn turn(&self) -> Option<usize> {
        if self.winner.is_some() {
            None
        } else {
            self.next()
        }
    }

    fn outcome(&self) -> Option<Outcome> {
        let w = self.winner?;
        let total = self.rolls[w].map(|r| r[0] + r[1]).unwrap_or(0);
        Some(Outcome { winners: vec![w], draw: false, scores: vec![], reason: tx!("game.reason.highest", n = total) })
    }

    fn resign(&mut self, seat: usize) {
        if !self.resigned.contains(&seat) {
            self.resigned.push(seat);
        }
        let left: Vec<usize> = self.alive.iter().copied().filter(|s| !self.resigned.contains(s)).collect();
        if left.len() == 1 {
            self.winner = Some(left[0]);
        } else {
            self.settle();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everyone_rolls_and_one_wins() {
        let mut r = crate::games::test_rng(7);
        let mut g = Dice::new(3);
        assert!(g.play(1, &json!({}), &mut r).is_err());
        let mut guard = 0;
        while let Some(t) = g.turn() {
            g.play(t, &json!({}), &mut r).unwrap();
            guard += 1;
            assert!(guard < 100);
        }
        let o = g.outcome().unwrap();
        assert_eq!(o.winners.len(), 1);
    }
}
