//! Bilgi yarışması: 10 questions from `quiz_tr.json` (optionally one category). Everyone
//! answers at once within 15 s; a right answer gives 100 points plus up to 50 for speed.
//! After each question the answer is shown for 4 s. Move: {"answer": 0..3}.
//! The right answer is never sent before the question closes.

use super::{Game, Outcome};
use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::OnceLock;

const QUESTION_MS: i64 = 15_000;
const REVEAL_MS: i64 = 4_000;
const COUNT: usize = 10;

#[derive(Deserialize, Clone)]
pub struct Question {
    pub c: String,
    pub q: String,
    pub a: Vec<String>,
    pub d: usize,
}

pub fn bank() -> &'static [Question] {
    static BANK: OnceLock<Vec<Question>> = OnceLock::new();
    BANK.get_or_init(|| serde_json::from_str(include_str!("quiz_tr.json")).expect("quiz_tr.json"))
}

pub fn categories() -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for q in bank() {
        if !v.contains(&q.c) {
            v.push(q.c.clone());
        }
    }
    v
}

pub struct Quiz {
    questions: Vec<Question>,
    index: usize,
    /// "question" until the deadline (or everyone answered), then "reveal".
    reveal: bool,
    deadline: i64,
    opened: i64,
    answers: Vec<Option<(usize, i64)>>,
    scores: Vec<i64>,
    gone: Vec<usize>,
    done: bool,
}

impl Quiz {
    pub fn new(players: usize, options: &Value, rng: &mut StdRng, now: i64) -> Quiz {
        let cat = options["category"].as_str();
        // The server's own questions (Yönetim → Oyunlar), else the built-in ones.
        let pool: Vec<Question> = options["pool"].as_array().map(|a| a.iter().filter_map(|q| serde_json::from_value(q.clone()).ok()).collect()).unwrap_or_default();
        let mut qs: Vec<Question> = if pool.len() >= COUNT { pool } else { bank().iter().filter(|q| cat.is_none_or(|c| q.c == c)).cloned().collect() };
        if qs.len() < COUNT {
            qs = bank().to_vec();
        }
        qs.shuffle(rng);
        qs.truncate(COUNT);
        Quiz {
            questions: qs,
            index: 0,
            reveal: false,
            deadline: now + QUESTION_MS,
            opened: now,
            answers: vec![None; players],
            scores: vec![0; players],
            gone: Vec::new(),
            done: false,
        }
    }

    fn everyone_answered(&self) -> bool {
        (0..self.answers.len()).all(|s| self.answers[s].is_some() || self.gone.contains(&s))
    }

    fn close(&mut self, now: i64) {
        let right = self.questions[self.index].d;
        for (s, a) in self.answers.iter().enumerate() {
            if let Some((pick, at)) = a {
                if *pick == right {
                    let left = (self.deadline - at).clamp(0, QUESTION_MS);
                    self.scores[s] += 100 + 50 * left / QUESTION_MS;
                }
            }
        }
        self.reveal = true;
        self.deadline = now + REVEAL_MS;
    }
}

impl Game for Quiz {
    fn view(&self, seat: Option<usize>) -> Value {
        let q = &self.questions[self.index.min(self.questions.len() - 1)];
        json!({
            "index": self.index,
            "count": self.questions.len(),
            "category": q.c,
            "question": q.q,
            "options": q.a,
            "phase": if self.done { "done" } else if self.reveal { "reveal" } else { "question" },
            "deadline": self.deadline,
            "scores": self.scores,
            "answered": self.answers.iter().map(Option::is_some).collect::<Vec<_>>(),
            "mine": seat.and_then(|s| self.answers.get(s).copied().flatten()).map(|a| a.0),
            // Only once the question is closed.
            "right": (self.reveal || self.done).then_some(q.d),
            "answers": (self.reveal || self.done).then(|| self.answers.iter().map(|a| a.map(|x| x.0)).collect::<Vec<_>>()),
        })
    }

    fn play(&mut self, seat: usize, mv: &Value, _rng: &mut StdRng) -> Result<(), String> {
        if self.reveal || self.done {
            return Err(tx!("game.quiz.err.closed"));
        }
        let a = mv["answer"].as_u64().filter(|a| *a < 4).ok_or(tx!("game.quiz.err.pick"))? as usize;
        if self.answers[seat].is_some() {
            return Err(tx!("game.quiz.err.answered"));
        }
        // The time the answer arrived, as the server saw it.
        let now = mv["_now"].as_i64().unwrap_or(self.opened);
        self.answers[seat] = Some((a, now));
        if self.everyone_answered() {
            self.close(now);
        }
        Ok(())
    }

    fn turn(&self) -> Option<usize> {
        None
    }

    fn waiting(&self) -> Vec<usize> {
        if self.reveal || self.done {
            return vec![];
        }
        (0..self.answers.len()).filter(|s| self.answers[*s].is_none() && !self.gone.contains(s)).collect()
    }

    fn tick(&mut self, now: i64, _rng: &mut StdRng) -> bool {
        if self.done || now < self.deadline {
            return false;
        }
        if !self.reveal {
            self.close(now);
        } else if self.index + 1 >= self.questions.len() {
            self.done = true;
        } else {
            self.index += 1;
            self.reveal = false;
            self.answers = vec![None; self.answers.len()];
            self.opened = now;
            self.deadline = now + QUESTION_MS;
        }
        true
    }

    fn outcome(&self) -> Option<Outcome> {
        if !self.done {
            return None;
        }
        let best = *self.scores.iter().max().unwrap_or(&0);
        let winners: Vec<usize> = (0..self.scores.len()).filter(|s| self.scores[*s] == best && !self.gone.contains(s)).collect();
        Some(Outcome {
            draw: winners.len() > 1,
            winners: if winners.len() > 1 { winners } else { winners.into_iter().take(1).collect() },
            scores: self.scores.clone(),
            reason: tx!("game.reason.highest_score", n = best),
        })
    }

    fn resign(&mut self, seat: usize) {
        if !self.gone.contains(&seat) {
            self.gone.push(seat);
        }
        if self.gone.len() >= self.answers.len() {
            self.done = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bank_loads_and_answers_stay_hidden_until_reveal() {
        assert!(bank().len() >= 100);
        assert!(categories().len() >= 5);
        let mut r = crate::games::test_rng(3);
        let mut g = Quiz::new(2, &json!({"category": "Tarih"}), &mut r, 0);
        assert!(g.questions.iter().all(|q| q.c == "Tarih"));
        assert!(g.view(Some(0))["right"].is_null());
        let right = g.questions[0].d;
        g.play(0, &json!({"answer": right, "_now": 1000}), &mut r).unwrap();
        assert!(g.view(Some(1))["right"].is_null());
        assert!(g.view(Some(1))["mine"].is_null());
        g.play(1, &json!({"answer": (right + 1) % 4, "_now": 2000}), &mut r).unwrap();
        // Both answered: closed at once.
        let v = g.view(None);
        assert_eq!(v["phase"], "reveal");
        assert_eq!(v["right"], right);
        assert!(g.scores[0] > 140 && g.scores[1] == 0);
        // Ten questions on the clock.
        let mut now = 2000;
        while g.outcome().is_none() {
            now += 20_000;
            g.tick(now, &mut r);
        }
        assert_eq!(g.outcome().unwrap().winners, vec![0]);
    }
}
