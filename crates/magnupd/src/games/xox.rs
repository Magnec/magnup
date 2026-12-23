//! XOX: 3×3, seat 0 is X and starts. Move: {"cell": 0..8}.

use super::{Game, Outcome};
use rand::rngs::StdRng;
use serde_json::{json, Value};

const LINES: [[usize; 3]; 8] = [[0, 1, 2], [3, 4, 5], [6, 7, 8], [0, 3, 6], [1, 4, 7], [2, 5, 8], [0, 4, 8], [2, 4, 6]];

pub struct Xox {
    cells: [Option<usize>; 9],
    turn: usize,
    resigned: Option<usize>,
}

impl Default for Xox {
    fn default() -> Self {
        Self::new()
    }
}

impl Xox {
    pub fn new() -> Xox {
        Xox { cells: [None; 9], turn: 0, resigned: None }
    }

    fn line(&self) -> Option<(usize, [usize; 3])> {
        LINES.iter().find_map(|l| {
            let a = self.cells[l[0]]?;
            (self.cells[l[1]] == Some(a) && self.cells[l[2]] == Some(a)).then_some((a, *l))
        })
    }
}

impl Game for Xox {
    fn view(&self, _seat: Option<usize>) -> Value {
        json!({
            "cells": self.cells.iter().map(|c| c.map(|s| if s == 0 { "X" } else { "O" })).collect::<Vec<_>>(),
            "line": self.line().map(|(_, l)| l),
        })
    }

    fn play(&mut self, seat: usize, mv: &Value, _rng: &mut StdRng) -> Result<(), String> {
        let cell = mv["cell"].as_u64().filter(|c| *c < 9).ok_or(tx!("game.err.bad_square"))? as usize;
        if self.cells[cell].is_some() {
            return Err(tx!("game.err.square_taken"));
        }
        self.cells[cell] = Some(seat);
        self.turn = 1 - seat;
        Ok(())
    }

    fn turn(&self) -> Option<usize> {
        self.outcome().is_none().then_some(self.turn)
    }

    /// Time ran out: a random free square.
    fn bot_move(&mut self, seat: usize, rng: &mut StdRng) -> bool {
        use rand::seq::IndexedRandom;
        let free: Vec<usize> = (0..9).filter(|i| self.cells[*i].is_none()).collect();
        match free.choose(rng) {
            Some(c) if self.turn == seat => self.play(seat, &json!({"cell": c}), rng).is_ok(),
            _ => false,
        }
    }

    fn outcome(&self) -> Option<Outcome> {
        if let Some(r) = self.resigned {
            return Some(Outcome { winners: vec![1 - r], draw: false, scores: vec![], reason: tx!("game.reason.opponent_left") });
        }
        if let Some((w, _)) = self.line() {
            return Some(Outcome { winners: vec![w], draw: false, scores: vec![], reason: tx!("game.reason.three_in_row") });
        }
        self.cells.iter().all(Option::is_some).then(|| Outcome { winners: vec![], draw: true, scores: vec![], reason: "Berabere".into() })
    }

    fn resign(&mut self, seat: usize) {
        self.resigned = Some(seat);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_in_a_row_wins_and_full_board_draws() {
        let mut r = crate::games::test_rng(1);
        let mut g = Xox::new();
        for (s, c) in [(0, 0), (1, 3), (0, 1), (1, 4)] {
            g.play(s, &json!({"cell": c}), &mut r).unwrap();
        }
        assert!(g.play(0, &json!({"cell": 3}), &mut r).is_err());
        g.play(0, &json!({"cell": 2}), &mut r).unwrap();
        assert_eq!(g.outcome().unwrap().winners, vec![0]);
        assert_eq!(g.turn(), None);

        let mut g = Xox::new();
        for (i, c) in [0, 1, 2, 4, 3, 5, 7, 6, 8].iter().enumerate() {
            g.play(i % 2, &json!({"cell": c}), &mut r).unwrap();
        }
        assert!(g.outcome().unwrap().draw);
    }
}
