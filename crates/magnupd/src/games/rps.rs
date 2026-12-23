//! Taş-kağıt-makas: both choose at once; the first to win 2 rounds wins. A choice is
//! hidden from the other until both have chosen. Move: {"pick": "tas"|"kagit"|"makas"}.

use super::{Game, Outcome};
use rand::rngs::StdRng;
use serde_json::{json, Value};

const PICKS: [&str; 3] = ["tas", "kagit", "makas"];

pub struct Rps {
    picks: [Option<usize>; 2],
    /// Finished rounds: (pick of seat 0, pick of seat 1, winner or None for a tie).
    rounds: Vec<(usize, usize, Option<usize>)>,
    wins: [u8; 2],
    resigned: Option<usize>,
}

impl Default for Rps {
    fn default() -> Self {
        Self::new()
    }
}

impl Rps {
    pub fn new() -> Rps {
        Rps { picks: [None; 2], rounds: Vec::new(), wins: [0; 2], resigned: None }
    }
}

/// 0 taş beats 2 makas, 1 kağıt beats 0 taş, 2 makas beats 1 kağıt.
fn beats(a: usize, b: usize) -> bool {
    (a + 3 - b) % 3 == 1
}

impl Game for Rps {
    fn view(&self, seat: Option<usize>) -> Value {
        json!({
            "rounds": self.rounds.iter().map(|(a, b, w)| json!({"picks": [PICKS[*a], PICKS[*b]], "winner": w})).collect::<Vec<_>>(),
            "wins": self.wins,
            // Only your own choice of the current round; for the other, whether they chose.
            "mine": seat.and_then(|s| self.picks[s]).map(|p| PICKS[p]),
            "chosen": [self.picks[0].is_some(), self.picks[1].is_some()],
        })
    }

    fn play(&mut self, seat: usize, mv: &Value, _rng: &mut StdRng) -> Result<(), String> {
        let p = PICKS.iter().position(|x| Some(*x) == mv["pick"].as_str()).ok_or(tx!("game.rps.err.pick"))?;
        if self.picks[seat].is_some() {
            return Err(tx!("game.rps.err.picked"));
        }
        self.picks[seat] = Some(p);
        if let [Some(a), Some(b)] = self.picks {
            let w = if a == b { None } else if beats(a, b) { Some(0) } else { Some(1) };
            if let Some(w) = w {
                self.wins[w] += 1;
            }
            self.rounds.push((a, b, w));
            self.picks = [None; 2];
        }
        Ok(())
    }

    /// Time ran out: a random choice.
    fn bot_move(&mut self, seat: usize, rng: &mut StdRng) -> bool {
        use rand::seq::IndexedRandom;
        let pick = *PICKS.choose(rng).unwrap_or(&PICKS[0]);
        self.picks[seat].is_none() && self.play(seat, &json!({"pick": pick}), rng).is_ok()
    }

    fn turn(&self) -> Option<usize> {
        None
    }

    fn waiting(&self) -> Vec<usize> {
        if self.outcome().is_some() {
            return vec![];
        }
        (0..2).filter(|s| self.picks[*s].is_none()).collect()
    }

    fn outcome(&self) -> Option<Outcome> {
        if let Some(r) = self.resigned {
            return Some(Outcome { winners: vec![1 - r], draw: false, scores: vec![], reason: tx!("game.reason.opponent_left") });
        }
        (0..2).find(|s| self.wins[*s] >= 2).map(|w| Outcome {
            winners: vec![w],
            draw: false,
            scores: self.wins.iter().map(|x| *x as i64).collect(),
            reason: format!("{}-{}", self.wins[w], self.wins[1 - w]),
        })
    }

    fn resign(&mut self, seat: usize) {
        self.resigned = Some(seat);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn best_of_three_with_hidden_choices() {
        let mut r = crate::games::test_rng(1);
        let mut g = Rps::new();
        g.play(0, &json!({"pick": "tas"}), &mut r).unwrap();
        // The other side only knows that a choice was made.
        let v = g.view(Some(1));
        assert!(v["mine"].is_null());
        assert_eq!(v["chosen"], json!([true, false]));
        assert!(g.play(0, &json!({"pick": "kagit"}), &mut r).is_err());
        g.play(1, &json!({"pick": "makas"}), &mut r).unwrap(); // taş beats makas
        g.play(0, &json!({"pick": "kagit"}), &mut r).unwrap();
        g.play(1, &json!({"pick": "kagit"}), &mut r).unwrap(); // tie
        assert!(g.outcome().is_none());
        g.play(1, &json!({"pick": "kagit"}), &mut r).unwrap();
        g.play(0, &json!({"pick": "makas"}), &mut r).unwrap();
        let o = g.outcome().unwrap();
        assert_eq!(o.winners, vec![0]);
        assert_eq!(o.reason, "2-0");
    }
}
