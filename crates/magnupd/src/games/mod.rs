//! Oyunlar (karar 0043): the referee lives here. Every built-in game implements [`Game`]:
//! the server keeps the true state (hidden tiles, dice, the deck), checks every move and
//! sends each seat only what that seat may see. Tables live in memory; finished games
//! are written to `game_results` / `game_stats`.
//!
//! External games (made by other developers) use the same tables, but their referee is a
//! bot of the developer: see `api_games.rs` and docs/OYUN-API.md.

pub mod batak;
pub mod cards;
pub mod chess;
pub mod dama;
pub mod dice;
pub mod king;
pub mod okey;
pub mod okey101;
pub mod pisti;
pub mod quiz;
pub mod rps;
pub mod tavla;
pub mod tourney;
pub mod xox;

use rand::rngs::StdRng;
use rand::SeedableRng;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

/// The reactions a player may send (karar 0044): eight emoji and eight short phrases (the
/// apps show the phrases in Turkish).
pub const REACTIONS: &[&str] = &[
    "😀", "👏", "😂", "😮", "😡", "🤝", "🔥", "😢", "nice", "hurry", "oops", "wow", "gg", "rematch", "thanks", "think",
];

/// A game's time limits (karar 0044).
#[derive(Debug, Clone, PartialEq)]
pub enum Clock {
    None,
    /// Chess clock: time left per seat (ms) as of `since`, the increment, whose clock runs.
    Chess { left: Vec<i64>, inc: i64, running: Option<usize>, since: i64 },
    /// A limit per turn for the seats that have to act; past `deadline` the computer moves.
    Move { per: i64, deadline: i64 },
}

/// The time rule a table was opened with.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ClockSpec {
    /// Chess: (base ms, increment ms).
    pub chess: Option<(i64, i64)>,
    /// Other games: ms per turn (0: none).
    pub per_move: i64,
}

fn strip_view(mut v: Value) -> Value {
    if let Some(o) = v.as_object_mut() {
        o.remove("moves");
        o.remove("legal");
    }
    v
}

/// How a game ended. `winners` are seat numbers; empty with `draw` for a draw.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub winners: Vec<usize>,
    pub draw: bool,
    /// Points per seat when the game counts them (quiz, okey); empty otherwise.
    pub scores: Vec<i64>,
    /// A short Turkish line: "Şah mat", "Mars!", "Okey bitti", …
    pub reason: String,
}

pub trait Game: Send {
    /// What is visible to `seat` (None: a spectator). Hidden information must not leak.
    fn view(&self, seat: Option<usize>) -> Value;
    /// A move by `seat`. Err with a Turkish explanation when it is not allowed.
    fn play(&mut self, seat: usize, mv: &Value, rng: &mut StdRng) -> Result<(), String>;
    /// Whose turn it is; None when everyone moves at once (taş-kağıt-makas, quiz) or done.
    fn turn(&self) -> Option<usize>;
    /// Seats that still have to act now (for simultaneous games); defaults to the turn.
    fn waiting(&self) -> Vec<usize> {
        self.turn().into_iter().collect()
    }
    fn outcome(&self) -> Option<Outcome>;
    /// The seat gives up (resigns or leaves while playing).
    fn resign(&mut self, seat: usize);
    /// Called about once a second: timed games (quiz) move on by themselves. Returns true
    /// when something changed.
    fn tick(&mut self, _now_ms: i64, _rng: &mut StdRng) -> bool {
        false
    }
    /// A computer player in this seat makes its move, if it is its turn (okey).
    fn bot_move(&mut self, _seat: usize, _rng: &mut StdRng) -> bool {
        false
    }
    /// Which seats are computer players (told once the game starts).
    fn set_bots(&mut self, _bots: &[bool]) {}
    /// A move any seated player may make whatever the turn ("Devam" between two hands of
    /// a card game).
    fn anytime(&self, _seat: usize, _mv: &Value) -> bool {
        false
    }
    /// What the replay records after each change, when it is more than the spectator's
    /// view: the card games show every hand once the game is over.
    fn replay_view(&self) -> Option<Value> {
        None
    }
}

/// A built-in game: key, Turkish name, seats (min, max), whether computer players may fill
/// empty seats, short description.
pub struct Kind {
    pub key: &'static str,
    pub min: usize,
    pub max: usize,
    pub bots: bool,
}

impl Kind {
    /// The game's name (a deferred text: `game.name.<key>`).
    pub fn name(&self) -> String {
        kind_name(self.key)
    }

    /// One line about the game (`game.about.<key>`).
    pub fn about(&self) -> String {
        tx!(&format!("game.about.{}", self.key))
    }
}

/// The name of a game kind (a deferred text); an unknown kind is shown as its key.
pub fn kind_name(key: &str) -> String {
    if kind(key).is_some() {
        tx!(&format!("game.name.{key}"))
    } else {
        key.to_string()
    }
}

pub const KINDS: &[Kind] = &[
    Kind { key: "tavla", min: 2, max: 2, bots: false },
    Kind { key: "chess", min: 2, max: 2, bots: false },
    Kind { key: "okey", min: 2, max: 4, bots: true },
    Kind { key: "okey101", min: 2, max: 4, bots: true },
    Kind { key: "dama", min: 2, max: 2, bots: true },
    Kind { key: "xox", min: 2, max: 2, bots: false },
    Kind { key: "rps", min: 2, max: 2, bots: false },
    Kind { key: "dice", min: 2, max: 8, bots: false },
    Kind { key: "quiz", min: 1, max: 8, bots: false },
    Kind { key: "pisti", min: 2, max: 4, bots: true },
    Kind { key: "batak", min: 4, max: 4, bots: true },
    Kind { key: "king", min: 4, max: 4, bots: true },
];

/// The options a card table may be opened with, checked: pişti `players` (2, 4) and
/// `target` (101, 151); batak `mode` (ihaleli, koz), `pairs`, `hands` (4, 8, 12).
/// Missing ones come from `defaults` (the server's settings).
pub fn card_options(kind: &str, given: &Value, defaults: &crate::settings::CardDefaults) -> Value {
    match kind {
        "pisti" => json!({
            "players": given["players"].as_u64().filter(|x| [2, 4].contains(x)).unwrap_or(defaults.pisti_players as u64),
            "target": given["target"].as_u64().filter(|x| [101, 151].contains(x)).unwrap_or(defaults.pisti_target as u64),
        }),
        "batak" => json!({
            "mode": given["mode"].as_str().filter(|x| ["ihaleli", "koz"].contains(x)).unwrap_or(&defaults.batak_mode),
            "pairs": given["pairs"].as_bool().unwrap_or(defaults.batak_pairs),
            "hands": given["hands"].as_u64().filter(|x| [4, 8, 12].contains(x)).unwrap_or(defaults.batak_hands as u64),
        }),
        _ => json!({}),
    }
}

pub fn kind(key: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|k| k.key == key)
}

/// A fresh game for `players` seats.
pub fn new_game(key: &str, players: usize, options: &Value, rng: &mut StdRng, now_ms: i64) -> Option<Box<dyn Game>> {
    Some(match key {
        "xox" => Box::new(xox::Xox::new()),
        "rps" => Box::new(rps::Rps::new()),
        "dice" => Box::new(dice::Dice::new(players)),
        "quiz" => Box::new(quiz::Quiz::new(players, options, rng, now_ms)),
        "chess" => Box::new(chess::Chess::new()),
        "tavla" => Box::new(tavla::Tavla::new(rng)),
        "okey" => Box::new(okey::Okey::new(players.max(4), options, rng)),
        "okey101" => Box::new(okey101::Okey101::new(players.max(4), options, rng)),
        "dama" => Box::new(dama::Dama::new()),
        "pisti" => Box::new(pisti::Pisti::new(players, options, rng)),
        "batak" => Box::new(batak::Batak::new(options, rng)),
        "king" => Box::new(king::King::new(rng)),
        _ => return None,
    })
}

/// "waiting" (seats being filled), "playing", "done".
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Status {
    Waiting,
    Playing,
    Done,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Waiting => "waiting",
            Status::Playing => "playing",
            Status::Done => "done",
        }
    }
}

/// A seat: a person (user id and name) or a computer player.
#[derive(Debug, Clone, PartialEq)]
pub enum Seat {
    Empty,
    Person(i64, String),
    Bot(String),
}

impl Seat {
    pub fn user(&self) -> Option<i64> {
        match self {
            Seat::Person(id, _) => Some(*id),
            _ => None,
        }
    }
    pub fn name(&self) -> Option<&str> {
        match self {
            Seat::Person(_, n) | Seat::Bot(n) => Some(n),
            Seat::Empty => None,
        }
    }
}

pub struct Table {
    pub id: i64,
    pub kind: String,
    pub name: String,
    /// "#channel", "@user" (a private chat between host and user), "~room" (voice room
    /// "#room"), or "" (lobby only).
    pub place: String,
    pub host: i64,
    pub seats: Vec<Seat>,
    pub min: usize,
    pub status: Status,
    pub game: Option<Box<dyn Game>>,
    /// External game: the bot that referees it, and its state as the bot last sent it.
    pub external: Option<External>,
    pub spectators: Vec<i64>,
    pub options: Value,
    pub created: i64,
    pub last: i64,
    /// The invitation message, so its card can be updated.
    pub message: Option<i64>,
    pub rng: StdRng,
    pub outcome: Option<Outcome>,
    /// Seats that asked for a rematch.
    pub rematch: Vec<usize>,
    /// Web pages logged in with a game ticket: (page connection's id in the hub, person).
    pub pages: Vec<(i64, i64)>,
    /// Time rule and the running clock (karar 0044).
    pub spec: ClockSpec,
    pub clock: Clock,
    /// Timeouts in a row per seat, and how many make a resignation.
    pub timeouts: Vec<u32>,
    pub max_timeouts: u32,
    /// When the current game started, and its recording (the spectator's view after each
    /// change), for the replay.
    pub started: i64,
    pub frames: Vec<Value>,
    /// The table's chat (last 100) and the next line's number.
    pub chat: VecDeque<Value>,
    chat_next: i64,
    /// When each person last wrote / reacted (rate limits).
    said: HashMap<i64, i64>,
    reacted: HashMap<i64, i64>,
    /// Rating before → after for each seat of the finished game (None: unrated seat).
    pub ratings: Vec<Option<(i64, i64)>>,
    /// Each seat's rating when seated (for the plates), by seat.
    pub seat_ratings: Vec<Option<i64>>,
    /// Options the game gets but nobody sees (the quiz's question pool).
    pub secret: Value,
    /// The voice room the table was opened in, if any (else it has its own).
    pub voice: Option<String>,
    /// What the last game.alert pass saw (karar 0046), the waiting reminders sent so far
    /// (0, 1 at 10 min, 2 at 30 min), and when each offline person last got a note.
    pub alert: Option<AlertSnap>,
    /// Goes up with every broadcast: apps keep the newest view of a table even when a reply
    /// overtakes an event on the way.
    pub rev: u64,
    pub reminded: u8,
    pub alert_dm: HashMap<i64, i64>,
    /// A tournament's table (karar 0048 §E).
    pub tourney: Option<TourneyLink>,
    /// Spectators' own chat (karar 0048 §E): players see it only when they ask to.
    pub spec_chat: VecDeque<Value>,
    pub see_spectators: Vec<i64>,
    /// Open to guests (5.2, karar 0064): played without points, whoever sits down.
    pub guests: bool,
    /// The table's link (5.3): the key of its address once someone shared it, who came by it,
    /// and who was sent away and cannot come back by it.
    pub link: Option<String>,
    pub invited: Vec<i64>,
    pub sent_away: Vec<i64>,
    /// People who took a computer's seat while this game was on: it does not count for them.
    pub late: Vec<i64>,
    /// Set during a move: the mover's turn ended (even if a computer handed it back).
    moved_on: bool,
}

/// What ties a table to a tournament match: the players are seated when it is made; the
/// game starts when all of them said they are ready. In a two-player game whoever is not
/// ready by `deadline` loses; at a four-player table (karar 0050 §B) the game starts at the
/// deadline with computer players in the empty seats when at least two people came.
#[derive(Debug, Clone)]
pub struct TourneyLink {
    pub id: i64,
    pub match_id: i64,
    pub name: String,
    pub round: u32,
    /// Per seat; computer seats count as ready.
    pub ready: Vec<bool>,
    pub deadline: i64,
    /// The person each seat was given to (None: a computer seat from the start). Seats of
    /// people who did not come or withdrew become computer seats; this keeps who they were.
    pub users: Vec<Option<i64>>,
    /// Seats whose person did not come or withdrew (placed last).
    pub absent: Vec<usize>,
    /// Decided without a game (no rating, no recording).
    pub forfeit: bool,
    /// The tournament has taken the result.
    pub reported: bool,
    /// The recorded game (`game_results`), for the replay link.
    pub result_id: Option<i64>,
}

/// A table as game.alert compares it between two broadcasts: status, who sits where,
/// whose turn it is (a person), whether every seat is taken.
#[derive(Debug, Clone, PartialEq)]
pub struct AlertSnap {
    pub status: Status,
    pub people: Vec<Option<i64>>,
    pub turn: Option<i64>,
    pub full: bool,
}

impl AlertSnap {
    pub fn of(t: &Table) -> AlertSnap {
        let turn = if t.status == Status::Playing { t.turn().and_then(|i| t.seats.get(i)).and_then(Seat::user) } else { None };
        AlertSnap { status: t.status, people: t.seats.iter().map(Seat::user).collect(), turn, full: t.filled() == t.seats.len() }
    }
}

/// A note for someone with no open connection, written after the locks are let go.
pub struct Notice {
    pub user: i64,
    pub table: i64,
    /// The alert's kind, and the table's game and name (for the message card).
    pub kind: String,
    pub game: String,
    pub name: String,
    pub text: String,
}

pub struct External {
    pub bot: i64,
    pub ui: String,
    /// Per seat views (index = seat) and the spectator view, as the bot sent them.
    pub views: Vec<Value>,
    pub spectator: Value,
    pub turn: Option<usize>,
}

impl Table {
    #[allow(clippy::too_many_arguments)]
    pub fn new(id: i64, kind: &str, name: &str, min: usize, max: usize, place: &str, host: (i64, String), options: Value, now: i64) -> Table {
        let mut seats = vec![Seat::Empty; max];
        seats[0] = Seat::Person(host.0, host.1);
        Table {
            id,
            kind: kind.to_string(),
            name: name.to_string(),
            place: place.to_string(),
            host: host.0,
            seats,
            min,
            status: Status::Waiting,
            game: None,
            external: None,
            spectators: Vec::new(),
            options,
            created: now,
            last: now,
            message: None,
            rng: StdRng::from_os_rng(),
            outcome: None,
            rematch: Vec::new(),
            pages: Vec::new(),
            spec: ClockSpec::default(),
            clock: Clock::None,
            timeouts: Vec::new(),
            max_timeouts: 3,
            started: now,
            frames: Vec::new(),
            chat: VecDeque::new(),
            chat_next: 1,
            said: HashMap::new(),
            reacted: HashMap::new(),
            ratings: Vec::new(),
            seat_ratings: Vec::new(),
            secret: Value::Null,
            voice: None,
            alert: None,
            rev: 0,
            reminded: 0,
            alert_dm: HashMap::new(),
            tourney: None,
            spec_chat: VecDeque::new(),
            see_spectators: Vec::new(),
            guests: false,
            link: None,
            invited: Vec::new(),
            sent_away: Vec::new(),
            late: Vec::new(),
            moved_on: false,
        }
    }

    /// A tournament table still waiting: past its deadline the one who is ready wins (or
    /// nobody, when neither came). At a four-player table the game starts with computer
    /// players for those who did not come, when at least two people are ready; otherwise
    /// it ends without a game. Returns true when it changed.
    pub fn tourney_tick(&mut self, now: i64) -> bool {
        let Some(l) = self.tourney.as_mut() else { return false };
        if self.status != Status::Waiting || now < l.deadline {
            return false;
        }
        if self.seats.len() > 2 {
            let people: Vec<usize> = (0..self.seats.len()).filter(|i| l.users.get(*i).copied().flatten().is_some()).collect();
            // Someone who left while it waited has a computer's (ready) seat: not "came".
            let came: Vec<usize> = people.iter().copied().filter(|i| l.ready[*i] && !l.absent.contains(i)).collect();
            for i in &people {
                if !l.ready[*i] && !l.absent.contains(i) {
                    l.absent.push(*i);
                }
            }
            if came.len() >= 2 {
                for i in l.absent.clone() {
                    self.seats[i] = Seat::Bot(tx!("game.bot_name", n = i + 1));
                }
                let _ = self.start(true, now);
                return true;
            }
            l.forfeit = true;
            self.status = Status::Done;
            self.outcome = Some(Outcome { winners: came, draw: false, scores: vec![], reason: tx!("game.reason.no_players") });
            self.last = now;
            return true;
        }
        l.forfeit = true;
        let ready = [l.ready[0], l.ready.get(1).copied().unwrap_or(false)];
        let names: Vec<String> = self.seats.iter().map(|s| s.name().unwrap_or("Oyuncu").to_string()).collect();
        let (winners, reason) = match ready {
            [true, false] => (vec![0], tx!("game.reason.no_show", user = names.get(1).cloned().unwrap_or_default())),
            [false, true] => (vec![1], tx!("game.reason.no_show", user = names[0])),
            _ => (vec![], tx!("game.reason.both_no_show").to_string()),
        };
        self.status = Status::Done;
        self.outcome = Some(Outcome { winners, draw: false, scores: vec![], reason });
        self.last = now;
        true
    }

    /// A four-player tournament table: a person who leaves (withdraws, or misses the turn
    /// too often) is replaced by a computer player instead of ending the game for all.
    pub fn bot_takes_over(&mut self, seat: usize) -> bool {
        let Some(l) = self.tourney.as_mut() else { return false };
        if self.seats.len() <= 2 || self.status != Status::Playing || !matches!(self.seats.get(seat), Some(Seat::Person(..))) {
            return false;
        }
        if !l.absent.contains(&seat) {
            l.absent.push(seat);
        }
        self.seats[seat] = Seat::Bot(tx!("game.bot_name", n = seat + 1));
        let bots: Vec<bool> = self.seats.iter().map(|s| matches!(s, Seat::Bot(_))).collect();
        if let Some(g) = self.game.as_mut() {
            g.set_bots(&bots);
        }
        self.run_bots();
        self.check_end();
        true
    }

    /// A game is on and a computer plays in it: someone sits in its place and goes on with
    /// what it had (5.3).
    pub fn take_bot_seat(&mut self, user: i64, name: &str, now: i64) -> bool {
        if self.status != Status::Playing || self.external.is_some() || self.tourney.is_some() || self.seat_of(user).is_some() {
            return false;
        }
        let Some(seat) = self.seats.iter().position(|s| matches!(s, Seat::Bot(_))) else { return false };
        self.seats[seat] = Seat::Person(user, name.to_string());
        self.spectators.retain(|x| *x != user);
        self.late.push(user);
        if let Some(t) = self.timeouts.get_mut(seat) {
            *t = 0;
        }
        let bots: Vec<bool> = self.seats.iter().map(|s| matches!(s, Seat::Bot(_))).collect();
        if let Some(g) = self.game.as_mut() {
            g.set_bots(&bots);
        }
        self.last = now;
        true
    }

    /// The voice room of this table: its own, or the voice room it was opened in.
    pub fn voice_room(&self) -> String {
        self.voice.clone().unwrap_or_else(|| format!("game:{}", self.id))
    }

    /// Records the spectator's view now (at most 800 frames a game).
    fn frame(&mut self, now: i64, seat: Option<usize>) {
        if self.frames.len() >= 800 {
            return;
        }
        let Some(g) = self.game.as_ref() else { return };
        let mut view = strip_view(g.view(None));
        if let Some(v) = g.replay_view() {
            view = strip_view(v);
        } else if let Some(o) = g.outcome() {
            // The last frame of a won game shows the winner's own view (an okey hand).
            if let [w] = o.winners[..] {
                view = strip_view(g.view(Some(w)));
                view["reveal"] = json!(w);
            }
        }
        self.frames.push(json!({ "t": now - self.started, "seat": seat, "view": view }));
    }

    fn start_clock(&mut self, now: i64) {
        let n = self.seats.len();
        self.timeouts = vec![0; n];
        self.clock = match (self.spec.chess, self.game.as_ref()) {
            (Some((base, inc)), Some(g)) => Clock::Chess { left: vec![base; n], inc, running: g.turn(), since: now },
            _ if self.spec.per_move > 0 && self.game.is_some() => Clock::Move { per: self.spec.per_move, deadline: now + self.spec.per_move },
            _ => Clock::None,
        };
    }

    /// After a move by `seat` (waiting seats were `before`): the clocks move on.
    fn after_move(&mut self, seat: Option<usize>, before: &[usize], now: i64) {
        if let Some(s) = seat {
            if let Some(t) = self.timeouts.get_mut(s) {
                *t = 0;
            }
        }
        let after: Vec<usize> = self.game.as_ref().map(|g| g.waiting()).unwrap_or_default();
        let turn = self.game.as_ref().and_then(|g| g.turn());
        match &mut self.clock {
            Clock::Chess { left, inc, running, since } => {
                if let Some(r) = *running {
                    if seat == Some(r) && (turn != Some(r) || self.moved_on) {
                        left[r] = (left[r] - (now - *since)).max(0) + *inc;
                    } else if seat == Some(r) {
                        // A draw offer: the clock keeps running.
                        return self.frame(now, seat);
                    } else {
                        left[r] = (left[r] - (now - *since)).max(0);
                    }
                }
                *running = turn;
                *since = now;
            }
            Clock::Move { per, deadline } => {
                // A new turn starts when someone new has to act, and after every move of a
                // person: computer players may have gone round the table and handed the turn
                // back to the same person within one call (okey), which looks unchanged.
                if seat.is_some() || after.iter().any(|s| !before.contains(s)) {
                    *deadline = now + *per;
                }
            }
            Clock::None => {}
        }
        self.frame(now, seat);
    }

    /// Milliseconds a seat has left now (chess), or until the turn ends (others).
    fn clock_json(&self, now: i64) -> Value {
        match &self.clock {
            Clock::Chess { left, inc, running, since } => {
                let left: Vec<i64> = left.iter().enumerate().map(|(i, l)| if Some(i) == *running && self.status == Status::Playing { (l - (now - since)).max(0) } else { *l }).collect();
                json!({"kind": "chess", "left": left, "inc": inc, "running": if self.status == Status::Playing { *running } else { None }})
            }
            Clock::Move { per, deadline } if self.status == Status::Playing => {
                json!({"kind": "move", "per": per, "left": (deadline - now).max(0), "seats": self.game.as_ref().map(|g| g.waiting()).unwrap_or_default()})
            }
            _ => Value::Null,
        }
    }

    /// A chat line from someone at the table (player or spectator).
    pub fn say(&mut self, user: i64, name: &str, text: &str, now: i64) -> Result<Value, String> {
        let seat = self.seat_of(user);
        if seat.is_none() && !self.spectators.contains(&user) {
            return Err(tx!("game.err.not_at_table"));
        }
        let text: String = text.trim().chars().take(300).collect();
        if text.is_empty() {
            return Err(tx!("game.err.empty_message"));
        }
        if self.said.get(&user).is_some_and(|t| now - t < 700) {
            return Err(tx!("game.err.slow"));
        }
        self.said.insert(user, now);
        let line = json!({"id": self.chat_next, "from": name, "text": text, "ts": now, "seat": seat, "role": if seat.is_some() { "player" } else { "spectator" }});
        self.chat_next += 1;
        // Spectators talk among themselves (karar 0048 §E); players hear them only when
        // they turned it on, so nobody whispers moves to a player who did not ask.
        let list = if seat.is_some() { &mut self.chat } else { &mut self.spec_chat };
        list.push_back(line.clone());
        while list.len() > 100 {
            list.pop_front();
        }
        Ok(line)
    }

    /// Who receives a chat line: the players' lines go to everyone at the table, the
    /// spectators' to spectators and the players who asked for them.
    pub fn chat_audience(&self, line: &Value) -> Vec<i64> {
        if line["role"] == "player" {
            return self.audience();
        }
        self.audience().into_iter().filter(|u| self.seat_of(*u).is_none() || self.see_spectators.contains(u)).collect()
    }

    /// A reaction from a player: an emoji or a phrase key, at most every 1.5 s.
    pub fn react(&mut self, user: i64, key: &str, now: i64) -> Result<usize, String> {
        let seat = self.seat_of(user).ok_or(tx!("game.err.reaction_players"))?;
        if !REACTIONS.contains(&key) {
            return Err(tx!("game.err.unknown_reaction"));
        }
        if self.reacted.get(&user).is_some_and(|t| now - t < 1500) {
            return Err(tx!("game.err.slow"));
        }
        self.reacted.insert(user, now);
        Ok(seat)
    }

    /// Ends the game from outside (clock, moderator): `winners` win.
    pub fn force_end(&mut self, winners: Vec<usize>, reason: String, now: i64) {
        self.status = Status::Done;
        self.outcome = Some(Outcome { winners, draw: false, scores: vec![], reason });
        self.last = now;
        self.frame(now, None);
    }

    pub fn seat_of(&self, user: i64) -> Option<usize> {
        self.seats.iter().position(|s| s.user() == Some(user))
    }

    pub fn filled(&self) -> usize {
        self.seats.iter().filter(|s| !matches!(s, Seat::Empty)).count()
    }

    /// People (not bots) at the table and those watching.
    pub fn audience(&self) -> Vec<i64> {
        let mut v: Vec<i64> = self.seats.iter().filter_map(Seat::user).collect();
        for s in &self.spectators {
            if !v.contains(s) {
                v.push(*s);
            }
        }
        v
    }

    /// Starts with the people seated now. Empty seats are dropped, or filled with
    /// computer players when the game allows it.
    pub fn start(&mut self, bots: bool, now: i64) -> Result<(), String> {
        if bots {
            let mut n = 0;
            for s in self.seats.iter_mut() {
                if *s == Seat::Empty {
                    n += 1;
                    *s = Seat::Bot(tx!("game.bot_name", n = n));
                }
            }
        } else {
            self.seats.retain(|s| *s != Seat::Empty);
        }
        if self.filled() < self.min {
            return Err(tx!("game.err.min_players", n = self.min));
        }
        if self.external.is_none() {
            let mut opts = self.options.clone();
            if let (Some(o), Some(sec)) = (opts.as_object_mut(), self.secret.as_object()) {
                for (k, v) in sec {
                    o.insert(k.clone(), v.clone());
                }
            }
            let mut g = new_game(&self.kind, self.seats.len(), &opts, &mut self.rng, now).ok_or(tx!("game.err.unknown_kind"))?;
            g.set_bots(&self.seats.iter().map(|s| matches!(s, Seat::Bot(_))).collect::<Vec<_>>());
            self.game = Some(g);
        }
        self.status = Status::Playing;
        self.outcome = None;
        self.rematch.clear();
        self.ratings.clear();
        self.late.clear();
        self.last = now;
        self.started = now;
        self.frames.clear();
        self.start_clock(now);
        self.run_bots();
        let before = vec![];
        if self.game.is_some() {
            self.after_move(None, &before, now);
        }
        Ok(())
    }

    /// Lets computer players move until it is a person's turn.
    pub fn run_bots(&mut self) {
        let Some(g) = self.game.as_mut() else { return };
        for _ in 0..64 {
            if g.outcome().is_some() {
                break;
            }
            let Some(t) = g.turn() else { break };
            if !matches!(self.seats.get(t), Some(Seat::Bot(_))) {
                break;
            }
            if !g.bot_move(t, &mut self.rng) {
                break;
            }
        }
    }

    pub fn play(&mut self, user: i64, mv: &Value, now: i64) -> Result<(), String> {
        if self.status != Status::Playing {
            return Err(tx!("game.err.not_running"));
        }
        let seat = self.seat_of(user).ok_or(tx!("game.err.not_player"))?;
        let g = self.game.as_mut().ok_or(tx!("game.err.bot_referee"))?;
        if g.anytime(seat, mv) {
            // Not a turn: no clock or timeout bookkeeping.
            let before = g.waiting();
            g.play(seat, mv, &mut self.rng)?;
            self.last = now;
            self.run_bots();
            self.check_end();
            self.after_move(None, &before, now);
            return Ok(());
        }
        if let Some(t) = g.turn() {
            if t != seat && !g.waiting().contains(&seat) {
                return Err(tx!("game.err.not_your_turn"));
            }
        } else if !g.waiting().contains(&seat) {
            return Err(tx!("game.err.cannot_move_now"));
        }
        let before = g.waiting();
        g.play(seat, mv, &mut self.rng)?;
        // Did the move hand the turn on? (A computer may hand it straight back: dama.)
        self.moved_on = g.turn() != Some(seat);
        self.last = now;
        self.run_bots();
        self.check_end();
        self.after_move(Some(seat), &before, now);
        self.moved_on = false;
        Ok(())
    }

    pub fn resign(&mut self, user: i64, now: i64) -> Result<(), String> {
        let seat = self.seat_of(user).ok_or(tx!("game.err.not_player"))?;
        match self.status {
            Status::Playing if self.tourney.is_some() && self.seats.len() > 2 => {
                self.bot_takes_over(seat);
                self.last = now;
            }
            Status::Playing => {
                if let Some(g) = self.game.as_mut() {
                    g.resign(seat);
                } else if self.external.is_some() {
                    // An external referee is told (game.move resign); the table ends here,
                    // the others win.
                    let name = self.seats[seat].name().unwrap_or(&tx!("game.a_player")).to_string();
                    let winners = (0..self.seats.len()).filter(|i| *i != seat).collect();
                    self.status = Status::Done;
                    self.outcome = Some(Outcome { winners, draw: false, scores: vec![], reason: tx!("game.reason.withdrew", user = name) });
                }
                self.last = now;
                self.run_bots();
                self.check_end();
            }
            Status::Waiting => {
                if seat == 0 {
                    // The host leaves: the table closes.
                    self.status = Status::Done;
                    self.outcome = Some(Outcome { winners: vec![], draw: false, scores: vec![], reason: tx!("game.reason.table_closed") });
                } else {
                    self.seats[seat] = Seat::Empty;
                }
            }
            Status::Done => {}
        }
        Ok(())
    }

    pub fn tick(&mut self, now: i64) -> bool {
        if self.status != Status::Playing {
            return false;
        }
        let Some(g) = self.game.as_mut() else { return false };
        let before = g.waiting();
        let mut changed = g.tick(now, &mut self.rng);
        if changed {
            self.last = now;
            self.run_bots();
            self.check_end();
            self.after_move(None, &before, now);
        }
        if self.status != Status::Playing {
            return changed;
        }
        match self.clock.clone() {
            Clock::Chess { left, running: Some(r), since, .. } if left[r] - (now - since) <= 0 => {
                if let Clock::Chess { left, .. } = &mut self.clock {
                    left[r] = 0;
                }
                let name = self.seats[r].name().unwrap_or("Oyuncu").to_string();
                let winners = (0..self.seats.len()).filter(|i| *i != r).collect();
                self.force_end(winners, tx!("game.reason.timeout", user = name), now);
                changed = true;
            }
            Clock::Move { deadline, .. } if now >= deadline => {
                let late: Vec<usize> = self.game.as_ref().map(|g| g.waiting()).unwrap_or_default();
                let before = late.clone();
                for seat in late {
                    if !matches!(self.seats.get(seat), Some(Seat::Person(..))) {
                        continue;
                    }
                    let n = self.timeouts.get(seat).copied().unwrap_or(0) + 1;
                    if let Some(t) = self.timeouts.get_mut(seat) {
                        *t = n;
                    }
                    let name = self.seats[seat].name().unwrap_or("Oyuncu").to_string();
                    let g = self.game.as_mut().expect("game");
                    let mut moved = false;
                    if n < self.max_timeouts {
                        // The computer plays this turn for them.
                        for _ in 0..8 {
                            if !g.waiting().contains(&seat) || g.outcome().is_some() {
                                break;
                            }
                            if !g.bot_move(seat, &mut self.rng) {
                                break;
                            }
                            moved = true;
                        }
                    }
                    if !moved || n >= self.max_timeouts {
                        if self.tourney.is_some() && self.seats.len() > 2 {
                            // A four-player tournament table goes on with a computer.
                            self.bot_takes_over(seat);
                            continue;
                        }
                        g.resign(seat);
                        self.check_end();
                        if let Some(o) = self.outcome.as_mut() {
                            o.reason = tx!("game.reason.missed", user = name, n = n);
                        }
                        break;
                    }
                }
                self.last = now;
                self.run_bots();
                self.check_end();
                if let Clock::Move { per, deadline } = &mut self.clock {
                    *deadline = now + *per;
                }
                self.after_move(None, &before, now);
                changed = true;
            }
            _ => {}
        }
        changed
    }

    /// Marks the table done when its game has ended.
    pub fn check_end(&mut self) -> bool {
        if self.status != Status::Playing {
            return false;
        }
        if let Some(o) = self.game.as_ref().and_then(|g| g.outcome()) {
            self.status = Status::Done;
            self.outcome = Some(o);
            return true;
        }
        false
    }

    pub fn turn(&self) -> Option<usize> {
        match (&self.game, &self.external) {
            (Some(g), _) => g.turn(),
            (None, Some(e)) => e.turn,
            _ => None,
        }
    }

    /// The short form for invitation cards and the lobby (nothing hidden).
    pub fn summary(&self) -> Value {
        json!({
            "id": self.id,
            "kind": self.kind,
            "name": self.name,
            "place": self.place,
            "status": self.status.as_str(),
            "seats": self.seats.iter().map(|s| s.name()).collect::<Vec<_>>(),
            "bots": self.seats.iter().map(|s| matches!(s, Seat::Bot(_))).collect::<Vec<_>>(),
            "min": self.min,
            "host": self.host,
            "spectators": self.spectators.len(),
            "turn": self.turn(),
            "options": self.options,
            "elo": self.seat_ratings,
            "time": time_label(&self.spec),
            "outcome": self.outcome.as_ref().map(outcome_json),
            "external": self.external.as_ref().map(|e| json!({"ui": e.ui})),
            "created": self.created,
            "rev": self.rev,
            "guests": self.guests,
            "tourney": self.tourney.as_ref().map(|l| json!({"id": l.id, "match": l.match_id, "name": l.name, "round": l.round, "ready": l.ready, "deadline": l.deadline})),
        })
    }

    /// The full table for one person: their seat's view of the game.
    pub fn view_for(&self, user: i64) -> Value {
        let seat = self.seat_of(user);
        let game = match (&self.game, &self.external) {
            (Some(g), _) => g.view(seat),
            (None, Some(e)) => seat.and_then(|s| e.views.get(s).cloned()).unwrap_or_else(|| e.spectator.clone()),
            _ => Value::Null,
        };
        let waiting: Vec<usize> = self.game.as_ref().map(|g| g.waiting()).unwrap_or_default();
        let now = crate::util::now_ms();
        let mut v = self.summary();
        v["you"] = json!(seat);
        v["game"] = game;
        v["waiting"] = json!(waiting);
        v["rematch"] = json!(self.rematch);
        v["clock"] = self.clock_json(now);
        v["timeouts"] = json!(self.timeouts);
        v["chat"] = json!(self.chat.iter().rev().take(50).rev().collect::<Vec<_>>());
        let sees = seat.is_none() || self.see_spectators.contains(&user);
        v["spectator_chat"] = if sees { json!(self.spec_chat.iter().rev().take(50).rev().collect::<Vec<_>>()) } else { Value::Null };
        v["see_spectators"] = json!(sees);
        v["started"] = json!(self.started);
        v["now"] = json!(now);
        v["voice"] = json!(self.voice_room());
        v["ratings"] = json!(self.ratings.iter().map(|r| r.map(|(b, a)| json!({"before": b, "after": a}))).collect::<Vec<_>>());
        v["watchers"] = json!(self.spectators.len());
        v
    }
}

/// "10+0", "45 sn" or null.
pub fn time_label(spec: &ClockSpec) -> Value {
    match (spec.chess, spec.per_move) {
        (Some((b, i)), _) => json!(format!("{}+{}", b / 60_000, i / 1000)),
        (None, ms) if ms > 0 => json!(format!("{} sn", ms / 1000)),
        _ => Value::Null,
    }
}

pub fn outcome_json(o: &Outcome) -> Value {
    json!({"winners": o.winners, "draw": o.draw, "scores": o.scores, "reason": o.reason})
}

/// A game ticket: (user, table, expires, the login session that asked for it).
pub type Ticket = (i64, i64, i64, Option<i64>);

/// All tables of the server.
#[derive(Default)]
pub struct Tables {
    pub map: Mutex<HashMap<i64, Table>>,
    next: Mutex<i64>,
    /// Game tickets for the web pages of external games: ticket → (user, table, expires,
    /// the login session that asked for it; the ticket ends with it).
    pub tickets: Mutex<HashMap<String, Ticket>>,
    /// game.alert notes for people who are not connected (karar 0046).
    pub notices: Mutex<Vec<Notice>>,
}

impl Tables {
    pub fn next_id(&self) -> i64 {
        let mut n = self.next.lock().unwrap();
        if *n == 0 {
            // Unique across restarts without storing a counter.
            *n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(1) % 1_000_000_000 * 10;
        }
        *n += 1;
        *n
    }
}

#[cfg(test)]
pub(crate) fn test_rng(seed: u64) -> StdRng {
    StdRng::seed_from_u64(seed)
}

#[cfg(test)]
mod table_tests {
    use crate::i18n::PipeTr;
    use super::*;

    fn table(kind: &str, spec: ClockSpec) -> Table {
        let mut t = Table::new(1, kind, kind, 2, 2, "", (10, "Ayse".into()), json!({}), 0);
        t.seats[1] = Seat::Person(11, "Cem".into());
        t.spec = spec;
        t.max_timeouts = 2;
        t.start(false, 0).unwrap();
        t
    }

    #[test]
    fn chess_clock_runs_out() {
        let mut t = table("chess", ClockSpec { chess: Some((1000, 500)), per_move: 0 });
        t.play(10, &json!({"from": "e2", "to": "e4"}), 400).unwrap();
        // White used 400 ms and got 500 back.
        assert_eq!(t.clock_json(400)["left"], json!([1100, 1000]));
        assert!(!t.tick(1300));
        assert!(t.tick(1500));
        assert_eq!(t.status, Status::Done);
        let o = t.outcome.clone().unwrap();
        assert_eq!(o.winners, vec![0]);
        assert_eq!(o.reason.pipe_tr(), "Cem için süre doldu");
    }

    #[test]
    fn dama_clock_counts_with_a_computer_answering_at_once() {
        // Dama has a chess clock (karar 0050 §C). Against the computer the turn comes back
        // within the same move: the mover still gets the increment and the clock keeps
        // running for them.
        let mut t = Table::new(1, "dama", "dama", 2, 2, "", (10, "Ayse".into()), json!({}), 0);
        t.spec = ClockSpec { chess: Some((1000, 500)), per_move: 0 };
        t.start(true, 0).unwrap();
        t.play(10, &json!({"from": "d3", "to": "d4"}), 400).unwrap();
        assert_eq!(t.turn(), Some(0), "the computer has answered");
        assert_eq!(t.clock_json(400)["left"], json!([1100, 1000]));
        assert_eq!(t.clock_json(400)["running"], json!(0));
        assert!(!t.tick(1400));
        // Flag fall: the one whose time ran out loses.
        assert!(t.tick(1500));
        let o = t.outcome.clone().unwrap();
        assert_eq!((o.winners, o.reason.pipe_tr().as_str()), (vec![1], "Ayse için süre doldu"));
        // Between two people the clock passes as in chess.
        let mut t = table("dama", ClockSpec { chess: Some((2000, 0)), per_move: 0 });
        t.play(10, &json!({"from": "d3", "to": "d4"}), 300).unwrap();
        assert_eq!(t.clock_json(300)["running"], json!(1));
        assert!(t.tick(2300));
        assert_eq!(t.outcome.clone().unwrap().winners, vec![0]);
    }

    #[test]
    fn four_player_tournament_tables_start_with_computers_for_the_absent() {
        let link = |ready: Vec<bool>| TourneyLink { id: 1, match_id: 2, name: "Kupa".into(), round: 1, ready, deadline: 1000, users: vec![Some(10), Some(11), Some(12), None], absent: vec![], forfeit: false, reported: false, result_id: None };
        let mk = |ready: Vec<bool>| {
            let mut t = Table::new(1, "okey101", "Kupa · 1. tur", 4, 4, "", (10, "Ayse".into()), json!({"hands": 1}), 0);
            t.seats[1] = Seat::Person(11, "Cem".into());
            t.seats[2] = Seat::Person(12, "Deniz".into());
            t.seats[3] = Seat::Bot("Bilgisayar 4".into());
            t.tourney = Some(link(ready));
            t
        };
        // Two came, one did not: at the deadline the game starts, a computer in seat 2.
        let mut t = mk(vec![true, true, false, true]);
        assert!(!t.tourney_tick(999));
        assert!(t.tourney_tick(1000));
        assert_eq!(t.status, Status::Playing);
        assert!(matches!(t.seats[2], Seat::Bot(_)));
        assert_eq!(t.tourney.as_ref().unwrap().absent, vec![2]);
        // A person leaving the game is replaced, the game goes on.
        let before = t.status;
        t.resign(11, 1100).unwrap();
        assert_eq!(before, Status::Playing);
        assert!(matches!(t.seats[1], Seat::Bot(_)) || t.status == Status::Done);
        assert_eq!(t.tourney.as_ref().unwrap().absent, vec![2, 1]);
        // Only one came: no game; the one who came is on top.
        let mut t = mk(vec![true, false, false, true]);
        assert!(t.tourney_tick(1000));
        assert_eq!(t.status, Status::Done);
        let l = t.tourney.as_ref().unwrap();
        assert!(l.forfeit);
        assert_eq!(l.absent, vec![1, 2]);
        assert_eq!(t.outcome.as_ref().unwrap().winners, vec![0]);
    }

    #[test]
    fn turn_time_plays_for_you_then_counts_as_resigning() {
        let mut t = table("xox", ClockSpec { chess: None, per_move: 1000 });
        assert!(!t.tick(900));
        // Seat 0 is late: the computer plays a square, the turn passes.
        assert!(t.tick(1000));
        assert_eq!(t.timeouts, vec![1, 0]);
        assert_eq!(t.turn(), Some(1));
        t.play(11, &json!({"cell": if t.view_for(10)["game"]["cells"][4].is_null() { 4 } else { 0 }}), 1200).unwrap();
        // Late again: the second timeout in a row ends it.
        assert!(t.tick(2300));
        assert_eq!(t.status, Status::Done);
        let o = t.outcome.clone().unwrap();
        assert_eq!(o.winners, vec![1]);
        assert_eq!(o.reason.pipe_tr(), "Ayse süreyi 2 kez kaçırdı");
        // Recorded: start, the computer's square, Cem's square, the end.
        assert!(t.frames.len() >= 4, "{}", t.frames.len());
        assert!(t.frames.iter().all(|f| f["view"].is_object()));
    }

    #[test]
    fn move_time_restarts_when_computers_hand_the_turn_back() {
        // One person and three computers at okey: after the person's discard the computers
        // play round and it is the person's turn again within the same call.
        let mut t = Table::new(1, "okey", "okey", 2, 4, "", (10, "Ayse".into()), json!({}), 0);
        t.spec = ClockSpec { chess: None, per_move: 1000 };
        t.start(true, 0).unwrap();
        assert_eq!(t.view_for(10)["waiting"], json!([0]));
        let mut now = 800;
        if t.view_for(10)["game"]["phase"] == "draw" {
            t.play(10, &json!({"draw": "pile"}), now).unwrap();
            now += 800;
        }
        let id = t.view_for(10)["game"]["hand"][0]["id"].as_u64().unwrap();
        t.play(10, &json!({"discard": id}), now).unwrap();
        if t.status == Status::Playing {
            // The old deadline (1000) has passed, but a new turn has a new one.
            assert!(!t.tick(now + 500));
            assert_eq!(t.timeouts[0], 0);
        }
    }

    #[test]
    fn tournament_tables_wait_for_both_and_forfeit() {
        let mut t = Table::new(1, "chess", "Kupa · 1. tur", 2, 2, "", (10, "Ayse".into()), json!({}), 0);
        t.seats[1] = Seat::Person(11, "Cem".into());
        t.tourney = Some(TourneyLink { id: 5, match_id: 9, name: "Kupa".into(), round: 1, ready: vec![true, false], deadline: 1000, users: vec![Some(10), Some(11)], absent: vec![], forfeit: false, reported: false, result_id: None });
        assert!(!t.tourney_tick(999));
        assert!(t.tourney_tick(1000));
        let o = t.outcome.clone().unwrap();
        assert_eq!((o.winners, o.reason.pipe_tr().as_str()), (vec![0], "Cem gelmedi, hükmen"));
        assert!(t.tourney.as_ref().unwrap().forfeit);
        assert_eq!(t.summary()["tourney"]["match"], 9);
    }

    #[test]
    fn chat_and_reactions_have_rules() {
        let mut t = table("xox", ClockSpec::default());
        assert!(t.say(99, "Yabanci", "selam", 0).is_err());
        let line = t.say(10, "Ayse", "  iyi oyunlar  ", 0).unwrap();
        assert_eq!((line["text"].as_str(), line["role"].as_str(), line["seat"].as_u64()), (Some("iyi oyunlar"), Some("player"), Some(0)));
        assert!(t.say(10, "Ayse", "hemen", 100).is_err());
        t.spectators.push(12);
        assert_eq!(t.say(12, "Deniz", "izliyorum", 200).unwrap()["role"], "spectator");
        assert_eq!(t.react(10, "gg", 0), Ok(0));
        assert!(t.react(10, "👏", 500).is_err());
        assert!(t.react(11, "küfür", 0).is_err());
        assert!(t.react(12, "👏", 0).is_err());
        // Spectators have their own chat; players see it only when they turn it on.
        assert_eq!(t.view_for(12)["chat"].as_array().unwrap().len(), 1);
        assert_eq!(t.view_for(12)["spectator_chat"].as_array().unwrap().len(), 1);
        assert!(t.view_for(10)["spectator_chat"].is_null());
        let line = t.spec_chat.back().cloned().unwrap();
        assert_eq!(t.chat_audience(&line), vec![12]);
        t.see_spectators.push(10);
        assert_eq!(t.chat_audience(&line), vec![10, 12]);
        assert_eq!(t.view_for(10)["spectator_chat"].as_array().unwrap().len(), 1);
        assert_eq!(t.voice_room(), "game:1");
    }
}


/// Real tables for the app's screen tests (app/test/ui_sweep_games_test.dart): every built-in
/// game waiting, in the middle and over, as the people at the table see it. Run by hand when
/// a game's view changes:
///   cargo test -p magnupd --lib games_for_the_app -- --ignored
#[cfg(test)]
mod app_fixtures {
    use super::*;

    /// One table with people in every seat; `steps` moves by the computer's rules, then on
    /// until it is seat 0's turn, or until the game is in the phase `until`.
    fn play(kind: &str, seats: usize, spec: ClockSpec, options: Value, steps: Option<usize>, until: Option<&str>) -> Table {
        let now = crate::util::now_ms();
        let k = super::kind(kind).unwrap();
        let mut t = Table::new(7, kind, &k.name(), k.min, seats, "#oyun", (10, "deniz".into()), options, now);
        for (i, n) in ["ece_yilmaz", "mert", "zeynep_uzun_isim"].iter().enumerate().take(seats - 1) {
            t.seats[i + 1] = Seat::Person(11 + i as i64, n.to_string());
        }
        t.spec = spec;
        t.seat_ratings = vec![1284.0, 1251.0, 1198.0, 1320.0][..seats].iter().map(|r| Some(*r as i64 as _)).collect();
        t.rng = test_rng(5);
        t.say(11, "ece_yilmaz", "iyi oyunlar", now).unwrap();
        t.say(10, "deniz", "iyi oyunlar, kolay gelsin", now).unwrap();
        let Some(steps) = steps else {
            t.seats[1] = Seat::Empty;
            return t;
        };
        t.start(false, now).unwrap();
        let opening = ["e2e4", "e7e5", "g1f3", "b8c6", "f1c4", "f8c5", "c2c3", "g8f6", "d2d4", "e5d4", "c3d4", "c5b4", "c1d2", "b4d2", "b1d2", "d7d5", "e4d5", "f6d5"];
        for i in 0..steps + 60 {
            let g = t.game.as_mut().unwrap();
            let here = match until {
                Some(p) => g.view(Some(0))["phase"] == p,
                // Everyone rolls once: seat 0's turn does not come again.
                None => i >= steps && (g.waiting().contains(&0) || kind == "dice"),
            };
            if here || g.outcome().is_some() {
                break;
            }
            let Some(s) = g.waiting().into_iter().next_back() else {
                g.tick(now + 60_000 * (i as i64 + 1), &mut t.rng);
                continue;
            };
            match kind {
                "chess" => {
                    let Some(m) = opening.get(i) else { break };
                    g.play(s, &json!({"from": &m[..2], "to": &m[2..]}), &mut t.rng).unwrap();
                }
                "quiz" => g.play(s, &json!({"answer": (s + i) % 4}), &mut t.rng).unwrap(),
                _ => {
                    if !g.bot_move(s, &mut t.rng) {
                        // Between two hands of a card game everyone says "go on".
                        let _ = g.play(s, &json!({"next": true}), &mut t.rng);
                    }
                }
            }
        }
        t.check_end();
        let turn = t.turn();
        t.start_clock(now);
        if let Clock::Chess { left, running, .. } = &mut t.clock {
            (left[0], left[1], *running) = (412_000, 367_000, turn);
        }
        t
    }

    #[test]
    #[ignore = "writes the app's test data"]
    fn games_for_the_app() {
        let turn = ClockSpec { chess: None, per_move: 45_000 };
        let clock = ClockSpec { chess: Some((600_000, 5_000)), per_move: 0 };
        let mut out = serde_json::Map::new();
        for (kind, seats, spec, options, mid) in [
            ("xox", 2, turn, json!({}), 4),
            ("rps", 2, turn, json!({}), 3),
            ("dice", 4, turn, json!({}), 2),
            ("quiz", 4, ClockSpec::default(), json!({"count": 5}), 5),
            ("chess", 2, clock, json!({}), 18),
            ("tavla", 2, turn, json!({}), 30),
            ("okey", 4, turn, json!({}), 22),
            ("okey101", 4, turn, json!({}), 26),
            ("dama", 2, turn, json!({}), 24),
            ("pisti", 4, turn, json!({}), 22),
            ("batak", 4, turn, json!({}), 24),
            ("king", 4, turn, json!({}), 14),
        ] {
            let mut moments = vec![("waiting", None, None), ("start", Some(0), None), ("playing", Some(mid), None), ("done", Some(4000), None)];
            if matches!(kind, "pisti" | "batak" | "king") {
                moments.push(("scored", Some(400), Some("scored")));
            }
            for (name, steps, until) in moments {
                let mut t = play(kind, seats, spec, options.clone(), steps, until);
                if name == "done" && t.status != Status::Done {
                    t.force_end(vec![0], tx!("game.reason.withdrew", user = "ece_yilmaz"), crate::util::now_ms());
                }
                let frame = t.view_for(10).to_string();
                let text = crate::i18n::render_frame(&frame, crate::i18n::Lang::from_tag("tr"));
                out.insert(format!("{kind}/{name}"), serde_json::from_str(&text).unwrap());
            }
        }
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../app/test/fixtures/game_tables.json");
        std::fs::create_dir_all(std::path::Path::new(path).parent().unwrap()).unwrap();
        std::fs::write(path, serde_json::to_string(&Value::Object(out)).unwrap() + "\n").unwrap();
    }
}
