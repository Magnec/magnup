//! Commands (karar 0047 §3): the `/` menu's catalogue, the built-in commands the server
//! runs itself, bots' application commands and the interactions that carry a command or a
//! button click to a bot and its answer back. A child module of `api`.
//!
//! * people: `command.list {channel}`, `command.run {channel, name, options|text, bot?}`,
//!   `interaction.click {message|ephemeral, component, values?}`
//! * bots: `command.register {commands}`, `interaction.reply|defer|followup|update`
//!
//! Errors of `command.run` and `interaction.click` carry a ready-to-show Turkish `msg`;
//! the bots' methods answer in English, for developers.

use super::*;
use rand::Rng;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const UNKNOWN_COMMAND: &str = "unknown_command";
pub const BOT_OFFLINE: &str = "bot_offline";
pub const UNKNOWN_INTERACTION: &str = "unknown_interaction";
pub const ALREADY_ANSWERED: &str = "already_answered";

/// A bot answers (reply, defer or update) within this time…
pub const ANSWER: Duration = Duration::from_secs(3);
/// …and may follow up for this long.
pub const FOLLOW_UP: Duration = Duration::from_secs(15 * 60);
pub const MAX_BOT_COMMANDS: usize = 50;
pub const MAX_OPTIONS: usize = 25;
const TYPES: &[&str] = &["string", "integer", "number", "boolean", "user", "channel", "role"];

pub(crate) fn handles(m: &str) -> bool {
    matches!(
        m,
        "command.list" | "command.run" | "command.register" | "interaction.click" | "interaction.reply" | "interaction.defer" | "interaction.followup" | "interaction.update"
    )
}

// ------------------------------------------------------------------ live interactions

#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
    /// Sent to the bot; no answer yet.
    Waiting,
    /// The bot said it is working on it (`interaction.defer`).
    Deferred { ephemeral: bool },
    /// Answered; follow-ups may still come.
    Answered,
}

#[derive(Clone, Debug)]
enum Source {
    Command { name: String },
    /// A click on a stored message or on an ephemeral one.
    Component { message: Option<i64>, ephemeral: Option<i64> },
}

#[derive(Clone, Debug)]
struct Pending {
    bot: i64,
    bot_name: String,
    user: i64,
    username: String,
    conv: Conv,
    source: Source,
    created: Instant,
    state: State,
}

/// An ephemeral message with buttons, so that a click on it can reach its bot.
#[derive(Clone, Debug)]
struct Ephemeral {
    bot: i64,
    user: i64,
    conv: Conv,
    message: Value,
    created: Instant,
}

#[derive(Default)]
struct LiveInner {
    next: i64,
    pending: HashMap<i64, Pending>,
    ephemeral: HashMap<i64, Ephemeral>,
}

/// Interactions waiting for an answer, and recent ephemeral messages (in memory only).
#[derive(Default)]
pub struct Live {
    inner: Mutex<LiveInner>,
}

impl Live {
    fn next_id(g: &mut LiveInner) -> i64 {
        if g.next == 0 {
            g.next = rand::rng().random_range(1_000_000..9_000_000);
        }
        g.next += 1;
        g.next
    }

    fn tidy(g: &mut LiveInner) {
        g.pending.retain(|_, p| p.created.elapsed() < FOLLOW_UP + ANSWER);
        g.ephemeral.retain(|_, e| e.created.elapsed() < FOLLOW_UP);
    }
}

// ------------------------------------------------------------------ the catalogue

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Opt {
    name: String,
    kind: String,
    description: String,
    required: bool,
    choices: Vec<(String, Value)>,
    min: Option<f64>,
    max: Option<f64>,
    hint: String,
}

fn opt(name: &str, kind: &str, description: &str, required: bool) -> Opt {
    Opt { name: name.into(), kind: kind.into(), description: description.into(), required, choices: vec![], min: None, max: None, hint: String::new() }
}

impl Opt {
    fn range(mut self, min: f64, max: f64) -> Opt {
        self.min = Some(min);
        self.max = Some(max);
        self
    }
    fn hint(mut self, h: &str) -> Opt {
        self.hint = h.into();
        self
    }
    /// Choices of a built-in: (translation key of the name, value).
    fn choices(mut self, list: &[(&str, &str)]) -> Opt {
        self.choices = list.iter().map(|(n, v)| (tx!(n), json!(v))).collect();
        self
    }

    fn to_json(&self) -> Value {
        let mut o = json!({"name": self.name, "type": self.kind, "description": self.description, "required": self.required});
        if !self.choices.is_empty() {
            o["choices"] = self.choices.iter().map(|(n, v)| json!({"name": n, "value": v})).collect();
        }
        if let Some(m) = self.min {
            o["min"] = num(m);
        }
        if let Some(m) = self.max {
            o["max"] = num(m);
        }
        if !self.hint.is_empty() {
            o["hint"] = self.hint.clone().into();
        }
        o
    }
}

fn num(x: f64) -> Value {
    if x.fract() == 0.0 && x.abs() < 1e15 {
        json!(x as i64)
    } else {
        json!(x)
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Kind {
    /// Run by the server. `perm`: bits needed in the channel; `dm`: also in private chats.
    Builtin { perm: u64, dm: bool },
    Bot { bot: i64, bot_name: String, bot_display: String },
}

#[derive(Clone, Debug)]
pub(crate) struct Cmd {
    pub key: String,
    pub name: String,
    /// A deferred text (rendered in the reader's language) for built-ins; the bot's own text
    /// for bots' commands.
    pub description: String,
    /// A bot's descriptions by language (`{"en": "...", "de": "..."}`), if it gave any.
    pub description_i18n: Option<Value>,
    pub(crate) options: Vec<Opt>,
    /// `general`, `moderation` or `bot`.
    pub group: &'static str,
    pub kind: Kind,
    /// What the bot asked for at registration (the panel may override it).
    pub(crate) default_min_role: Option<i64>,
    pub(crate) default_channels: Vec<i64>,
}

fn builtin(name: &str, group: &'static str, perm: u64, dm: bool, options: Vec<Opt>) -> Cmd {
    Cmd {
        key: format!("b:{name}"),
        name: name.into(),
        description: tx!(&format!("cmd.{name}.description")),
        description_i18n: None,
        options,
        group,
        kind: Kind::Builtin { perm, dm },
        default_min_role: None,
        default_channels: vec![],
    }
}

/// The game choices of `/game`: (translation key of the name, value).
const GAMES: &[(&str, &str)] = &[
    ("game.name.tavla", "tavla"),
    ("game.name.chess", "chess"),
    ("game.name.okey", "okey"),
    ("game.name.xox", "xox"),
    ("game.name.rps", "rps"),
    ("game.name.dice", "dice"),
    ("game.name.quiz", "quiz"),
];
const DURATION_HINT: &str = "10m, 2h, 1d, 1w";

/// A built-in command's option: name, type, required. Its description is
/// `cmd.<command>.opt.<option>` in the catalogue.
fn bopt(cmd: &str, name: &str, kind: &str, required: bool) -> Opt {
    opt(name, kind, &tx!(&format!("cmd.{cmd}.opt.{name}")), required)
}

/// The group a command is listed under: (stable key, label).
pub(crate) fn group_label(key: &str) -> String {
    tx!(&format!("cmd.group.{key}"))
}

/// The built-in commands, in menu order (docs/COK-DIL.md §3: English names, the same in
/// every language; descriptions come from the catalogue).
pub(crate) fn builtins() -> Vec<Cmd> {
    const G: &str = "general";
    const Y: &str = "moderation";
    vec![
        builtin("dice", G, 0, true, vec![bopt("dice", "sides", "integer", false).range(2.0, 1000.0).hint("6")]),
        builtin("coinflip", G, 0, true, vec![]),
        builtin(
            "poll",
            G,
            perms::POLLS,
            true,
            vec![bopt("poll", "question", "string", true).hint(&tx!("cmd.poll.hint.question")), bopt("poll", "options", "string", true).hint(&tx!("cmd.poll.hint.options"))],
        ),
        builtin("game", G, perms::GAMES, true, vec![bopt("game", "game", "string", true).choices(GAMES), bopt("game", "user", "user", false)]),
        builtin("radio", G, 0, true, vec![]),
        builtin("events", G, 0, true, vec![]),
        builtin("remind", G, 0, true, vec![bopt("remind", "in", "duration", true).hint(DURATION_HINT), bopt("remind", "text", "string", true).hint(&tx!("cmd.remind.hint.text"))]),
        builtin("status", G, 0, true, vec![bopt("status", "text", "string", false).hint(&tx!("cmd.status.hint.text"))]),
        builtin("me", G, perms::SEND, true, vec![bopt("me", "action", "string", true).hint(&tx!("cmd.me.hint.action"))]),
        builtin("shrug", G, perms::SEND, true, vec![bopt("shrug", "text", "string", false)]),
        builtin("tableflip", G, perms::SEND, true, vec![]),
        builtin("rules", G, 0, true, vec![]),
        builtin("snippet", G, perms::SEND, true, vec![bopt("snippet", "name", "string", false).hint(&tx!("cmd.snippet.hint.name"))]),
        builtin("help", G, 0, true, vec![bopt("help", "command", "string", false).hint("dice")]),
        builtin("kick", Y, perms::KICK, false, vec![bopt("kick", "user", "user", true), bopt("kick", "reason", "string", false)]),
        builtin(
            "ban",
            Y,
            perms::BAN,
            false,
            vec![bopt("ban", "user", "user", true), bopt("ban", "duration", "duration", false).hint(DURATION_HINT), bopt("ban", "reason", "string", false)],
        ),
        builtin("mute", Y, perms::MUTE, false, vec![bopt("mute", "user", "user", true), bopt("mute", "duration", "duration", true).hint(DURATION_HINT)]),
        builtin("slowmode", Y, perms::MANAGE_CHANNEL, false, vec![bopt("slowmode", "seconds", "integer", true).range(0.0, 21600.0).hint("10")]),
        builtin("clear", Y, perms::MANAGE_MESSAGES, false, vec![bopt("clear", "count", "integer", true).range(1.0, 100.0).hint("10")]),
        builtin("topic", Y, perms::MANAGE_CHANNEL, false, vec![bopt("topic", "text", "string", true)]),
        builtin("announce", Y, perms::ADMIN, true, vec![bopt("announce", "text", "string", true)]),
    ]
}

/// The 3.x Turkish names of the built-ins (karar 0053: removed, no aliases); the panel's
/// settings stored under them move to the new names (schema 33).
pub const RENAMED: &[(&str, &str)] = &[
    ("zar", "dice"),
    ("yazıtura", "coinflip"),
    ("anket", "poll"),
    ("oyun", "game"),
    ("radyo", "radio"),
    ("etkinlik", "events"),
    ("hatırlat", "remind"),
    ("durum", "status"),
    ("kurallar", "rules"),
    ("kalıp", "snippet"),
    ("yardım", "help"),
    ("at", "kick"),
    ("yasakla", "ban"),
    ("sustur", "mute"),
    ("yavaşmod", "slowmode"),
    ("temizle", "clear"),
    ("konu", "topic"),
    ("duyuru", "announce"),
];

/// Turkish-insensitive form for matching typed names (`yazitura` finds `yazıtura`).
pub fn fold(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'ı' | 'İ' | 'I' => 'i',
            'ş' | 'Ş' => 's',
            'ğ' | 'Ğ' => 'g',
            'ü' | 'Ü' => 'u',
            'ö' | 'Ö' => 'o',
            'ç' | 'Ç' => 'c',
            c => c.to_ascii_lowercase(),
        })
        .collect()
}

/// Command and option names: 1–32 lower-case letters (Turkish ones too), digits, `-`, `_`.
pub fn valid_name(s: &str) -> bool {
    let n = s.chars().count();
    (1..=32).contains(&n) && s.chars().all(|c| c.is_lowercase() || c.is_ascii_digit() || c == '-' || c == '_') && s == s.to_lowercase()
}

fn parse_opts(v: &Value) -> Vec<Opt> {
    let mut out = Vec::new();
    for o in v.as_array().into_iter().flatten() {
        let mut x = opt(o["name"].as_str().unwrap_or(""), o["type"].as_str().unwrap_or("string"), o["description"].as_str().unwrap_or(""), o["required"].as_bool().unwrap_or(false));
        x.choices = o["choices"].as_array().into_iter().flatten().map(|c| (c["name"].as_str().unwrap_or("").to_string(), c["value"].clone())).collect();
        x.min = o["min"].as_f64();
        x.max = o["max"].as_f64();
        x.hint = o["hint"].as_str().unwrap_or("").to_string();
        out.push(x);
    }
    out
}

fn ids_json(s: &str) -> Vec<i64> {
    serde_json::from_str::<Vec<i64>>(s).unwrap_or_default()
}

/// Built-ins and every bot's commands.
pub(crate) fn all(c: &Connection) -> Result<Vec<Cmd>, ApiError> {
    let mut out = builtins();
    let mut st = c.prepare(
        "SELECT b.bot_id, u.username, u.display_name, b.name, b.description, b.options, b.min_role, b.channels, b.description_i18n
         FROM bot_commands b JOIN users u ON u.id = b.bot_id ORDER BY b.id",
    )?;
    let rows = st.query_map([], |r| {
        Ok((
            (r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, String>(4)?),
            (r.get::<_, String>(5)?, r.get::<_, Option<i64>>(6)?, r.get::<_, String>(7)?, r.get::<_, Option<String>>(8)?),
        ))
    })?;
    for row in rows {
        let ((bot, bot_name, display, name, description), (options, min_role, channels, i18n)) = row?;
        out.push(Cmd {
            key: format!("c:{bot}:{name}"),
            name,
            description,
            description_i18n: i18n.and_then(|x| serde_json::from_str(&x).ok()),
            options: parse_opts(&serde_json::from_str(&options).unwrap_or(json!([]))),
            group: "bot",
            kind: Kind::Bot { bot, bot_display: if display.is_empty() { bot_name.clone() } else { display }, bot_name },
            default_min_role: min_role,
            default_channels: ids_json(&channels),
        });
    }
    Ok(out)
}

/// The panel's choices for one command.
#[derive(Clone, Debug, Default)]
pub(crate) struct Setting {
    pub enabled: bool,
    pub min_role: Option<i64>,
    pub channels: Option<Vec<i64>>,
}

pub(crate) fn settings(c: &Connection) -> Result<HashMap<String, Setting>, ApiError> {
    let mut st = c.prepare("SELECT key, enabled, min_role, channels FROM command_settings")?;
    let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, Option<i64>>(2)?, r.get::<_, Option<String>>(3)?)))?;
    let mut out = HashMap::new();
    for row in rows {
        let (k, en, mr, ch) = row?;
        out.insert(k, Setting { enabled: en != 0, min_role: mr, channels: ch.map(|x| ids_json(&x)) });
    }
    Ok(out)
}

impl Cmd {
    pub(crate) fn setting(&self, all: &HashMap<String, Setting>) -> Setting {
        let s = all.get(&self.key);
        Setting {
            enabled: s.is_none_or(|s| s.enabled),
            min_role: s.and_then(|s| s.min_role).or(self.default_min_role),
            channels: Some(s.and_then(|s| s.channels.clone()).unwrap_or_else(|| self.default_channels.clone())),
        }
    }

    pub(crate) fn usage(&self) -> String {
        let mut u = format!("/{}", self.name);
        for o in &self.options {
            u.push(' ');
            u.push_str(&if o.required { o.name.clone() } else { format!("[{}]", o.name) });
        }
        u
    }

    pub(crate) fn bot_id(&self) -> Option<i64> {
        match &self.kind {
            Kind::Bot { bot, .. } => Some(*bot),
            Kind::Builtin { .. } => None,
        }
    }

    /// The description for a reader who asked for `locale`: a bot's text in that language
    /// if it gave one, else its default text; built-ins render from the catalogue.
    pub(crate) fn description_for(&self, locale: Option<&str>) -> String {
        if let (Some(m), Some(l)) = (self.description_i18n.as_ref().and_then(Value::as_object), locale) {
            let primary = l.split('-').next().unwrap_or(l);
            if let Some(t) = m.get(l).or_else(|| m.get(primary)).and_then(Value::as_str) {
                return t.to_string();
            }
        }
        self.description.clone()
    }

    pub(crate) fn to_json(&self, display: &str) -> Value {
        let builtin = self.bot_id().is_none();
        let mut v = json!({
            "name": self.name, "display": display, "description": self.description,
            "description_key": if builtin { json!(format!("cmd.{}.description", self.name)) } else { Value::Null },
            "group": group_label(self.group), "group_key": self.group,
            "kind": if builtin { "builtin" } else { "bot" },
            "options": self.options.iter().map(Opt::to_json).collect::<Vec<_>>(),
            "usage": self.usage(),
        });
        if builtin {
            if let Some(list) = v["options"].as_array_mut() {
                for o in list {
                    o["description_key"] = json!(format!("cmd.{}.opt.{}", self.name, o["name"].as_str().unwrap_or("")));
                }
            }
        }
        if let Kind::Bot { bot_name, bot_display, .. } = &self.kind {
            v["bot"] = bot_name.clone().into();
            v["bot_display"] = bot_display.clone().into();
        }
        v
    }
}

fn role_ok(c: &Connection, user: i64, min_role: Option<i64>) -> Result<bool, ApiError> {
    let Some(r) = min_role else { return Ok(true) };
    let Some(role) = perms::role(c, r)? else { return Ok(true) };
    if role.id == perms::EVERYONE {
        return Ok(true);
    }
    Ok(perms::rank(c, user)? >= role.position)
}

/// May `user` write in this channel: VIEW and SEND, and not muted there.
fn may_write(c: &Connection, channel: i64, user: i64) -> Result<bool, ApiError> {
    let p = ch_perms_id(c, channel, user)?;
    if p & (perms::VIEW | perms::SEND) != perms::VIEW | perms::SEND {
        return Ok(false);
    }
    let muted = db::membership(c, channel, user)?.and_then(|(_, m)| m).is_some_and(|t| t > now_ms());
    Ok(!muted)
}

/// Why `user` may not use `cmd` in `conv` (Turkish), or `None` when they may.
fn refusal(c: &Connection, cmd: &Cmd, st: &Setting, user: i64, conv: Conv) -> Result<Option<String>, ApiError> {
    if !st.enabled {
        return Ok(Some(tx!("cmd.refuse.disabled")));
    }
    if !role_ok(c, user, st.min_role)? {
        return Ok(Some(tx!("cmd.refuse.rank")));
    }
    let chans = st.channels.clone().unwrap_or_default();
    match (conv, &cmd.kind) {
        (Conv::Channel(id), _) if !chans.is_empty() && !chans.contains(&id) => Ok(Some(tx!("cmd.refuse.channel"))),
        (Conv::Dm(_), _) if !chans.is_empty() => Ok(Some(tx!("cmd.refuse.dm"))),
        (Conv::Channel(id), Kind::Builtin { perm, .. }) => {
            let p = ch_perms_id(c, id, user)?;
            let need = *perm;
            if need == perms::ADMIN {
                Ok((perms::base(c, user)? & perms::ADMIN == 0).then(|| tx!("cmd.refuse.admins")))
            } else {
                Ok((p & need != need).then(|| tx!("cmd.refuse.perm")))
            }
        }
        (Conv::Dm(_), Kind::Builtin { perm, dm }) => {
            if !dm {
                return Ok(Some(tx!("cmd.refuse.channels_only")));
            }
            if *perm == perms::ADMIN && perms::base(c, user)? & perms::ADMIN == 0 {
                return Ok(Some(tx!("cmd.refuse.admins")));
            }
            Ok(None)
        }
        // The bot answers in the channel on the caller's behalf: only for people who may
        // write there themselves (not read-only, not muted).
        (Conv::Channel(id), Kind::Bot { .. }) if !may_write(c, id, user)? => Ok(Some(tx!("cmd.refuse.perm"))),
        // Store bots and scripts (karar 0048 §F) work in every channel; they join when they answer.
        (Conv::Channel(_), Kind::Bot { bot, .. }) if store::is_internal_db(c, *bot) => Ok(None),
        (Conv::Channel(id), Kind::Bot { bot, .. }) => Ok(db::membership(c, id, *bot)?.is_none().then(|| tx!("cmd.refuse.bot_not_here"))),
        (Conv::Dm(id), Kind::Bot { bot, .. }) => {
            let (a, b) = db::dm_members(c, id)?;
            Ok((a != *bot && b != *bot).then(|| tx!("cmd.refuse.bot_dm")))
        }
    }
}

/// The commands `user` can use in `conv`, with the name shown in the menu
/// (`ad (BotAdı)` when two bots use the same name).
fn visible(c: &Connection, user: i64, conv: Conv) -> Result<Vec<(Cmd, String)>, ApiError> {
    let st = settings(c)?;
    let mut list = Vec::new();
    for cmd in all(c)? {
        if refusal(c, &cmd, &cmd.setting(&st), user, conv)?.is_none() {
            list.push(cmd);
        }
    }
    let mut out = Vec::new();
    for cmd in &list {
        let twins = list.iter().filter(|x| x.name == cmd.name).count();
        let display = match &cmd.kind {
            Kind::Bot { bot_display, .. } if twins > 1 => format!("{} ({bot_display})", cmd.name),
            _ => cmd.name.clone(),
        };
        out.push((cmd.clone(), display));
    }
    Ok(out)
}

/// `#channel` or `@user` (the private chat) for the caller.
fn conv_arg(c: &Connection, me: &AuthUser, p: &Value) -> Result<(Conv, String), ApiError> {
    let t = os(p, "channel").or(os(p, "target")).ok_or_else(|| bad(tx!("error.field_channel_required")))?;
    let conv = resolve(c, me, t, true)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_conversation")))?;
    Ok((conv, target_for(c, conv, me.id)?))
}

// ------------------------------------------------------------------ options

/// `10dk`, `2sa`, `1g`, `1hf`, `30sn`, `10m`, `2h`, `1d`, `1w`; a bare number is minutes.
pub fn parse_duration(s: &str) -> Option<i64> {
    let s = fold(s.trim()).replace(' ', "");
    let digits: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
    let n: i64 = digits.parse().ok()?;
    let unit = &s[digits.len()..];
    let ms = match unit {
        "" | "dk" | "dak" | "dakika" | "m" | "min" => 60_000,
        "sn" | "s" | "saniye" | "sec" => 1000,
        "sa" | "saat" | "h" => 3_600_000,
        "g" | "gun" | "d" => 86_400_000,
        "hf" | "hafta" | "w" => 7 * 86_400_000,
        _ => return None,
    };
    (n > 0).then(|| n.saturating_mul(ms)).filter(|x| *x <= 366 * 86_400_000)
}

/// "2 hours 30 minutes" for a duration (a deferred text).
pub fn duration_text(ms: i64) -> String {
    let m = ms / 60_000;
    let (d, h, mm) = (m / 1440, m % 1440 / 60, m % 60);
    if m == 0 {
        return tx!("time.seconds", n = (ms / 1000).max(1));
    }
    tx!("time.duration", d = d, h = h, m = mm)
}

/// The next word (or "quoted words") of `rest`; moves `rest` past it.
fn next_token(rest: &mut &str) -> Option<String> {
    let t = rest.trim_start();
    if t.is_empty() {
        *rest = t;
        return None;
    }
    let (close, body) = match t.chars().next() {
        Some('"') => (Some('"'), &t[1..]),
        Some('“') => (Some('”'), &t['“'.len_utf8()..]),
        _ => (None, t),
    };
    if let Some(cl) = close {
        if let Some(i) = body.find(cl) {
            *rest = &body[i + cl.len_utf8()..];
            return Some(body[..i].to_string());
        }
    }
    let end = t.find(char::is_whitespace).unwrap_or(t.len());
    *rest = &t[end..];
    Some(t[..end].to_string())
}

fn usage_err(cmd: &Cmd, why: &str) -> ApiError {
    bad(tx!("cmd.err.usage", why = why, usage = cmd.usage()))
}

/// One value of an option, checked; Turkish errors for the person who typed it.
fn convert(c: &Connection, cmd: &Cmd, o: &Opt, v: &Value) -> Result<Value, ApiError> {
    let txt = match v {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => return Err(usage_err(cmd, &tx!("cmd.err.invalid", name = o.name))),
    };
    if !o.choices.is_empty() {
        let hit = o.choices.iter().find(|(n, val)| {
            (match val {
                Value::String(v) => v.clone(),
                v => v.to_string(),
            }) == txt
                || crate::i18n::Lang::all().any(|l| fold(&crate::i18n::render_text(n, l)) == fold(&txt))
        });
        return match hit {
            Some((_, val)) => Ok(val.clone()),
            None => Err(bad(tx!("cmd.err.choices", name = o.name, choices = o.choices.iter().map(|x| x.0.as_str()).collect::<Vec<_>>().join(", ")))),
        };
    }
    let range = |x: f64, what: &str| -> Result<(), ApiError> {
        if o.min.is_some_and(|m| x < m) || o.max.is_some_and(|m| x > m) {
            let (a, b) = (o.min.map(|m| num(m).to_string()).unwrap_or("…".into()), o.max.map(|m| num(m).to_string()).unwrap_or("…".into()));
            return Err(bad(tx!("cmd.err.range", name = o.name, what = what, a = a, b = b)));
        }
        Ok(())
    };
    match o.kind.as_str() {
        "string" => {
            let n = txt.chars().count() as f64;
            range(n, "length")?;
            if n > 2000.0 {
                return Err(bad(tx!("cmd.err.too_long_named", name = o.name)));
            }
            Ok(json!(txt))
        }
        "integer" => {
            let x: i64 = txt.parse().map_err(|_| usage_err(cmd, &tx!("cmd.err.integer", name = o.name)))?;
            range(x as f64, "value")?;
            Ok(json!(x))
        }
        "number" => {
            let x: f64 = txt.replace(',', ".").parse().map_err(|_| usage_err(cmd, &tx!("cmd.err.number", name = o.name)))?;
            range(x, "value")?;
            Ok(json!(x))
        }
        "boolean" => match fold(&txt).as_str() {
            "evet" | "true" | "1" | "acik" | "on" | "e" | "yes" | "y" => Ok(json!(true)),
            "hayir" | "false" | "0" | "kapali" | "off" | "h" | "no" | "n" => Ok(json!(false)),
            _ => Err(usage_err(cmd, &tx!("cmd.err.boolean", name = o.name))),
        },
        "user" => {
            let name = txt.trim_start_matches('@');
            let u = db::user_by_name(c, name)?.filter(|u| u.verified).ok_or_else(|| bad(tx!("cmd.err.no_user", name = name)))?;
            Ok(json!(u.username))
        }
        "channel" => {
            let name = if txt.starts_with('#') { txt.clone() } else { format!("#{txt}") };
            let ch = db::channel_by_name(c, &name)?.ok_or_else(|| bad(tx!("cmd.err.no_channel", name = name)))?;
            Ok(json!(ch.name))
        }
        "role" => {
            let want = txt.trim_start_matches('@');
            let r = perms::roles(c)?
                .into_iter()
                .find(|r| fold(&r.name) == fold(want) || r.id.to_string() == want)
                .ok_or_else(|| bad(tx!("cmd.err.no_role", role = want)))?;
            Ok(json!(r.name))
        }
        "duration" => Ok(json!(parse_duration(&txt).ok_or_else(|| usage_err(cmd, &tx!("cmd.err.duration", examples = DURATION_HINT)))?)),
        _ => Ok(json!(txt)),
    }
}

/// The options of a call, from `options` (the menu) or `text` (typed after the name).
fn read_options(c: &Connection, cmd: &Cmd, p: &Value) -> Result<serde_json::Map<String, Value>, ApiError> {
    let mut out = serde_json::Map::new();
    if let Some(given) = p.get("options").and_then(Value::as_object) {
        for o in &cmd.options {
            if let Some(v) = given.get(&o.name).filter(|v| !v.is_null() && v.as_str() != Some("")) {
                out.insert(o.name.clone(), convert(c, cmd, o, v)?);
            }
        }
    } else {
        let text = os(p, "text").unwrap_or("").trim();
        let mut rest = text;
        // `/poll Question? | One | Two` — the pipe form.
        let split;
        if cmd.name == "poll" && cmd.bot_id().is_none() && text.contains('|') {
            split = text.split_once('|').map(|(a, b)| (a.trim().to_string(), b.trim().to_string()));
            if let Some((q, opts)) = &split {
                out.insert("question".into(), json!(q.trim_matches(['"', '“', '”'])));
                out.insert("options".into(), json!(opts));
                rest = "";
            }
        }
        let n = cmd.options.len();
        for (idx, o) in cmd.options.iter().enumerate() {
            if rest.trim().is_empty() || out.contains_key(&o.name) {
                continue;
            }
            if o.kind == "duration" && !o.required {
                let mut peek = rest;
                if let Some(t) = next_token(&mut peek) {
                    if let Some(ms) = parse_duration(&t) {
                        out.insert(o.name.clone(), json!(ms));
                        rest = peek;
                    }
                }
                continue;
            }
            // The last text option takes the rest of the line.
            let last_text = o.kind == "string" && o.choices.is_empty() && cmd.options[idx + 1..].iter().all(|x| x.kind == "string" && !x.required) && idx + 1 == n;
            let raw = if last_text {
                let r = rest.trim().to_string();
                rest = "";
                r
            } else {
                next_token(&mut rest).unwrap_or_default()
            };
            out.insert(o.name.clone(), convert(c, cmd, o, &json!(raw))?);
        }
        if !rest.trim().is_empty() {
            return Err(usage_err(cmd, &tx!("cmd.err.extra")));
        }
    }
    for o in &cmd.options {
        if o.required && !out.contains_key(&o.name) {
            return Err(usage_err(cmd, &format!("“{}” gerekli.", o.name)));
        }
    }
    Ok(out)
}

// ------------------------------------------------------------------ dispatch

pub(super) fn handle(app: &Arc<App>, conn: &mut Conn, m: &str, p: &Value) -> R {
    match m {
        "command.list" => {
            let me = conn.me()?.clone();
            let c = app.db.lock().unwrap();
            let (conv, _) = conv_arg(&c, &me, p)?;
            let list: Vec<Value> = visible(&c, me.id, conv)?
                .into_iter()
                .map(|(cmd, display)| {
                    let mut v = cmd.to_json(&display);
                    if cmd.description_i18n.is_some() {
                        v["description"] = cmd.description_for(conn.locale.as_deref().or(Some(conn.lang.code()))).into();
                    }
                    if let Some(b) = cmd.bot_id() {
                        v["online"] = (app.hub.is_online(b) || store::is_internal_db(&c, b)).into();
                    }
                    v
                })
                .collect();
            Ok(json!({ "commands": list }))
        }
        "command.run" => {
            if !conn.commands.take() {
                return Err(ApiError::new(code::RATE_LIMITED, tx!("cmd.err.too_fast")));
            }
            run(app, conn, p)
        }
        "interaction.click" => {
            if !conn.commands.take() {
                return Err(ApiError::new(code::RATE_LIMITED, tx!("cmd.err.slow_down_short")));
            }
            click(app, conn, p)
        }
        "command.register" => register(app, conn, p),
        "interaction.reply" | "interaction.defer" | "interaction.followup" | "interaction.update" => respond(app, conn, &m["interaction.".len()..], p),
        _ => Err(bad(tx!("error.unknown_method", method = m))),
    }
}

fn run(app: &Arc<App>, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let name = fold(s(p, "name")?.trim().trim_start_matches('/'));
    let want_bot = os(p, "bot").map(|b| b.to_lowercase());
    let (conv, target, cmd, options) = {
        let c = app.db.lock().unwrap();
        let (conv, target) = conv_arg(&c, &me, p)?;
        let st = settings(&c)?;
        let mut found: Vec<Cmd> = all(&c)?
            .into_iter()
            .filter(|x| fold(&x.name) == name)
            .filter(|x| match (&want_bot, &x.kind) {
                (Some(b), Kind::Bot { bot_name, .. }) => bot_name.to_lowercase() == *b,
                (Some(_), Kind::Builtin { .. }) => false,
                _ => true,
            })
            .collect();
        if found.is_empty() {
            return Err(ApiError::new(UNKNOWN_COMMAND, tx!("cmd.err.unknown", name = name)));
        }
        // The first one this person may use here; otherwise say why not.
        let pick = found.iter().position(|x| refusal(&c, x, &x.setting(&st), me.id, conv).ok().flatten().is_none());
        let cmd = match pick {
            Some(i) => found.swap_remove(i),
            None => {
                let why = refusal(&c, &found[0], &found[0].setting(&st), me.id, conv)?.unwrap_or_else(|| tx!("cmd.refuse.here"));
                return Err(ApiError::new(code::FORBIDDEN, why));
            }
        };
        let options = read_options(&c, &cmd, p)?;
        // A bot's command would hand what was typed to the bot: not in an encrypted channel,
        // whose messages the bot cannot read either (4.2, PROTOCOL §39).
        if matches!(cmd.kind, Kind::Bot { .. }) && super::e2ee_ch::of(&c, conv)?.is_some() {
            return Err(ApiError::new(code::FORBIDDEN, tx!("error.e2ee_channel_bots")));
        }
        (conv, target, cmd, options)
    };
    match &cmd.kind {
        Kind::Builtin { .. } => run_builtin(app, conn, &me, &cmd, conv, &target, options),
        Kind::Bot { bot, bot_name, .. } => start(app, &me, *bot, bot_name, conv, Source::Command { name: cmd.name.clone() }, |id, token, c| {
            let mut resolved = serde_json::Map::new();
            for o in cmd.options.iter().filter(|o| o.kind == "user") {
                if let Some(Value::String(u)) = options.get(&o.name) {
                    if let Some(row) = db::user_by_name(c, u)? {
                        resolved.insert(u.clone(), serde_json::to_value(row.to_proto(&app.public_url())).unwrap_or_default());
                    }
                }
            }
            Ok(json!({"id": id, "token": token, "type": "command", "name": cmd.name, "options": options, "resolved": {"users": resolved}}))
        }),
    }
}

// ------------------------------------------------------------------ built-ins

fn system_name(c: &Connection) -> String {
    later::system_account(c).ok().and_then(|id| db::user_by_id(c, id).ok().flatten()).map(|u| u.username).unwrap_or_else(|| "Magnup".into())
}

/// An ephemeral message: shown only to `user`, not stored.
fn ephemeral_msg(app: &App, user: i64, target: &str, from: &str, text: &str, extra: Value) -> i64 {
    let id = {
        let mut g = app.interactions.inner.lock().unwrap();
        Live::next_id(&mut g)
    };
    let msg = json!({
        "id": 0, "ephemeral": id, "target": target, "from": from, "text": text, "ts": now_ms(),
        "edited": null, "deleted": false, "reply_to": null, "attachments": [], "reactions": [], "extra": extra,
    });
    app.hub.send_user(user, &event("message.ephemeral", json!({ "message": msg })), None);
    id
}

fn note(app: &App, me: &AuthUser, target: &str, text: &str, embeds: Option<Value>) -> R {
    let from = system_name(&app.db.lock().unwrap());
    let mut extra = json!({"command": true});
    if let Some(e) = embeds {
        extra["embeds"] = e;
    }
    ephemeral_msg(app, me.id, target, &from, text, extra);
    Ok(json!({ "done": true }))
}

/// Errors of the methods built-ins reuse, worded for the person who typed the command.
fn tr(e: ApiError) -> ApiError {
    let key = crate::i18n::decode(&e.msg).map(|(k, _)| k).unwrap_or_default();
    if matches!(key.as_str(), "error.only_below_you" | "error.user_not_in_channel" | "error.not_banned" | "error.muted_here") {
        return e;
    }
    let msg = match e.code {
        c if c == code::FORBIDDEN => tx!("cmd.err.forbidden"),
        c if c == code::RATE_LIMITED => tx!("cmd.err.slow_down", detail = e.msg),
        c if c == code::MUTED => tx!("error.muted_here"),
        c if c == code::VERIFICATION => tx!("cmd.err.accept_rules"),
        c if c == code::TOO_LARGE => tx!("cmd.err.too_long"),
        _ => return e,
    };
    ApiError::new(e.code, msg)
}

fn post(app: &App, me: &AuthUser, conn: &Conn, target: &str, text: &str, name: &str, extra: Option<Value>) -> R {
    let mut add = serde_json::Map::new();
    add.insert("command".into(), json!({"name": name}));
    let mut p = json!({"target": target, "text": text});
    if let Some(x) = extra {
        if let Some(o) = x.as_object() {
            for (k, v) in o {
                p[k] = v.clone();
            }
        }
    }
    let r = send_message_ext(app, me, &p, Some(conn.id), Some(add)).map_err(tr)?;
    Ok(json!({ "done": true, "message": r["message"] }))
}

fn channel_of(c: &Connection, conv: Conv) -> Result<db::ChannelRow, ApiError> {
    match conv {
        Conv::Channel(id) => db::channel_by_id(c, id)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("cmd.err.no_channel_here"))),
        Conv::Dm(_) => Err(bad(tx!("cmd.refuse.channels_only"))),
    }
}

/// [`md`] for other modules.
pub(crate) fn md_text(s: &str) -> String {
    md(s)
}

/// Text shown as is inside a card's markdown (`¯\\_(ツ)_/¯`).
fn md(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '\\' | '*' | '_' | '~' | '`' | '|' | '[' | ']') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn opt_s<'a>(o: &'a serde_json::Map<String, Value>, k: &str) -> &'a str {
    o.get(k).and_then(Value::as_str).unwrap_or("")
}

fn run_builtin(app: &Arc<App>, conn: &Conn, me: &AuthUser, cmd: &Cmd, conv: Conv, target: &str, o: serde_json::Map<String, Value>) -> R {
    let card = |title: &str, description: &str| json!([{"title": title, "description": description, "color": "#FF643D"}]);
    match cmd.name.as_str() {
        "dice" => {
            let n = o.get("sides").and_then(Value::as_i64).unwrap_or(6);
            let r = rand::rng().random_range(1..=n);
            post(app, me, conn, target, &tx!("cmd.dice.result", n = n, r = r), "dice", None)
        }
        "coinflip" => {
            let side = if rand::rng().random_bool(0.5) { "heads" } else { "tails" };
            post(app, me, conn, target, &tx!("cmd.coinflip.result", side = side), "coinflip", None)
        }
        "poll" => {
            let q = opt_s(&o, "question").to_string();
            let raw = opt_s(&o, "options");
            let mut opts: Vec<String> = if raw.contains('|') {
                raw.split('|').map(|x| x.trim().to_string()).collect()
            } else {
                let mut rest = raw;
                std::iter::from_fn(|| next_token(&mut rest)).collect()
            };
            opts.retain(|x| !x.is_empty());
            if !(2..=10).contains(&opts.len()) {
                return Err(usage_err(cmd, &tx!("cmd.poll.err.options")));
            }
            post(app, me, conn, target, &q, "poll", Some(json!({"poll": {"question": q, "options": opts}})))
        }
        "game" => {
            let place = match o.get("user").and_then(Value::as_str) {
                Some(u) => format!("@{u}"),
                None => target.to_string(),
            };
            let r = games_api::handle(app, conn, "game.create", &json!({"kind": o.get("game"), "place": place})).map_err(tr)?;
            Ok(json!({"done": true, "table": r["table"]}))
        }
        "radio" => {
            let st = radio::stations_json(app);
            let list = st.as_array().cloned().unwrap_or_default();
            if list.is_empty() {
                return note(app, me, target, &tx!("cmd.radio.none"), None);
            }
            let lines: Vec<String> = list.iter().map(|x| format!("• {}", x["name"].as_str().unwrap_or(""))).collect();
            note(app, me, target, &tx!("cmd.radio.short"), Some(card(&tx!("cmd.radio.title"), &tx!("cmd.radio.body", list = lines.join("\n")))))
                .map(|mut r| {
                    r["action"] = "radio".into();
                    r
                })
        }
        "events" => {
            let list = events::list(&app.db.lock().unwrap(), me.id)?;
            let now = now_ms();
            let up: Vec<&Value> = list.iter().filter(|e| e["cancelled"] != json!(true) && e["starts"].as_i64().unwrap_or(0) + 7_200_000 > now).take(10).collect();
            if up.is_empty() {
                return note(app, me, target, &tx!("cmd.events.none"), None);
            }
            let embeds: Vec<Value> = up
                .iter()
                .map(|e| {
                    let place = e["place"].as_str().filter(|x| !x.is_empty()).map(|p| format!("{p} · ")).unwrap_or_default();
                    json!({"title": e["title"], "description": e["about"].as_str().unwrap_or("").chars().take(300).collect::<String>(), "color": "#FF643D", "ts": e["starts"],
                        "footer": {"text": tx!("cmd.events.going", place = place, count = e["going"].as_array().map_or(0, Vec::len))}})
                })
                .collect();
            let embeds = Value::Array(embeds);
            note(app, me, target, &tx!("cmd.events.title"), Some(embeds)).map(|mut r| {
                r["action"] = "events".into();
                r
            })
        }
        "remind" => {
            let ms = o.get("in").and_then(Value::as_i64).unwrap_or(0);
            if ms < 60_000 {
                return Err(bad(tx!("cmd.remind.err.min")));
            }
            let text: String = opt_s(&o, "text").chars().take(300).collect();
            {
                let c = app.db.lock().unwrap();
                let n: i64 = c.query_row("SELECT COUNT(*) FROM reminders WHERE user_id = ?1", [me.id], |r| r.get(0))?;
                if n >= 200 {
                    return Err(ApiError::new(code::TOO_LARGE, tx!("cmd.remind.err.max")));
                }
                c.execute(
                    "INSERT INTO reminders (user_id, message_id, note, excerpt, place, at, created) VALUES (?1, NULL, '', ?2, ?3, ?4, ?5)",
                    rusqlite::params![me.id, text, target, now_ms() + ms, now_ms()],
                )?;
            }
            note(app, me, target, &tx!("cmd.remind.done", time = duration_text(ms), text = text), None)
        }
        "status" => {
            let (status, _) = app.hub.status(me.id);
            let status = if status == "offline" { "online".to_string() } else { status };
            let text = opt_s(&o, "text");
            presence_set(app, conn, &json!({"status": status, "message": text}))?;
            note(app, me, target, &if text.is_empty() { tx!("cmd.status.cleared").to_string() } else { format!("Durumun: {text}") }, None)
        }
        "me" => post(app, me, conn, target, &format!("\x01ACTION {}\x01", opt_s(&o, "action")), "me", None),
        "shrug" => post(app, me, conn, target, format!("{} ¯\\_(ツ)_/¯", opt_s(&o, "text")).trim(), "shrug", None),
        "tableflip" => post(app, me, conn, target, "(╯°□°)╯︵ ┻━┻", "tableflip", None),
        "snippet" => {
            let want = opt_s(&o, "name").trim().to_string();
            if want.is_empty() {
                let list = community_api::templates_json(&app.db.lock().unwrap(), me.id)?;
                let line = |t: &Value| format!("**{}** — {}", md(t["name"].as_str().unwrap_or("")), md(&t["text"].as_str().unwrap_or("").replace('\n', " ").chars().take(60).collect::<String>()));
                let mut fields = Vec::new();
                for (k, label) in [("personal", tx!("cmd.snippet.personal")), ("server", tx!("cmd.snippet.server"))] {
                    let items: Vec<String> = list[k].as_array().into_iter().flatten().take(25).map(line).collect();
                    if !items.is_empty() {
                        fields.push(json!({"name": label, "value": items.join("\n")}));
                    }
                }
                if fields.is_empty() {
                    return note(app, me, target, &tx!("cmd.snippet.none"), None);
                }
                return note(app, me, target, &tx!("cmd.snippet.title"), Some(json!([{"title": tx!("cmd.snippet.title"), "description": tx!("cmd.snippet.how"), "color": "#FF643D", "fields": fields}])))
                    .map(|mut r| {
                        r["action"] = "templates".into();
                        r
                    });
            }
            let found = community_api::find_template(&app.db.lock().unwrap(), me.id, &want)?;
            let Some((_, text)) = found else { return Err(ApiError::new(code::NOT_FOUND, tx!("cmd.snippet.unknown", want = want))) };
            post(app, me, conn, target, &text, "snippet", None)
        }
        "rules" => {
            let rules = app.settings().rules;
            if rules.trim().is_empty() {
                return note(app, me, target, &tx!("cmd.rules.none"), None);
            }
            note(app, me, target, &tx!("cmd.rules.title"), Some(card(&tx!("cmd.rules.title"), &rules.chars().take(4000).collect::<String>())))
        }
        "help" => {
            let list = visible(&app.db.lock().unwrap(), me.id, conv)?;
            let want = fold(opt_s(&o, "command").trim_start_matches('/'));
            if !want.is_empty() {
                // By name, else by a word of the description in the reader's language
                // (`/help zar` finds `/dice`, whose Turkish description is "Zar at").
                let by_desc = |c: &Cmd| fold(&crate::i18n::render_text(&c.description_for(conn.locale.as_deref()), conn.lang)).contains(&want);
                let (c, _) = list
                    .iter()
                    .find(|(c, _)| fold(&c.name) == want)
                    .or_else(|| list.iter().find(|(c, _)| by_desc(c)))
                    .ok_or_else(|| ApiError::new(UNKNOWN_COMMAND, tx!("cmd.err.unknown_short", name = want)))?;
                let fields: Vec<Value> = c
                    .options
                    .iter()
                    .map(|x| {
                        let name = if x.required { x.name.clone() } else { tx!("cmd.help.optional", name = x.name) };
                        json!({"name": name, "value": if x.description.is_empty() { "—".to_string() } else { x.description.clone() }})
                    })
                    .collect();
                return note(app, me, target, &c.usage(), Some(json!([{"title": c.usage(), "description": md(&c.description_for(conn.locale.as_deref())), "color": "#FF643D", "fields": fields}])));
            }
            let mut fields = Vec::new();
            for g in ["general", "moderation", "bot"] {
                let lines: Vec<String> = list
                    .iter()
                    .filter(|(c, _)| c.group == g)
                    .map(|(c, d)| format!("**/{}** — {}", md(d), md(&crate::i18n::render_text(&c.description_for(conn.locale.as_deref()), conn.lang))))
                    .collect();
                if !lines.is_empty() {
                    let mut v = lines.join("\n");
                    if v.chars().count() > 1000 {
                        v = v.chars().take(999).collect::<String>() + "…";
                    }
                    fields.push(json!({"name": tx!(&format!("cmd.help.group.{g}")), "value": v}));
                }
            }
            note(app, me, target, &tx!("cmd.help.title"), Some(json!([{"title": tx!("cmd.help.title"), "description": tx!("cmd.help.more"), "color": "#FF643D", "fields": fields}])))
        }
        "kick" | "ban" => {
            let ch = channel_of(&app.db.lock().unwrap(), conv)?;
            let who = opt_s(&o, "user").to_string();
            let ban = cmd.name == "ban";
            channel_kick(app, conn, &json!({"name": ch.name, "user": who, "reason": opt_s(&o, "reason")}), ban).map_err(tr)?;
            let mut msg = if ban { tx!("cmd.ban.done", user = who, channel = ch.name) } else { tx!("cmd.kick.done", user = who, channel = ch.name) };
            if let (true, Some(ms)) = (ban, o.get("duration").and_then(Value::as_i64)) {
                let c = app.db.lock().unwrap();
                if let Some(u) = db::user_by_name(&c, &who)? {
                    c.execute("UPDATE bans SET until = ?3 WHERE channel_id = ?1 AND user_id = ?2", rusqlite::params![ch.id, u.id, now_ms() + ms])?;
                }
                msg = tx!("cmd.ban.done_for", user = who, channel = ch.name, time = duration_text(ms));
            }
            note(app, me, target, &msg, None)
        }
        "mute" => {
            let ch = channel_of(&app.db.lock().unwrap(), conv)?;
            let who = opt_s(&o, "user").to_string();
            let ms = o.get("duration").and_then(Value::as_i64).unwrap_or(0);
            let minutes = ((ms + 59_999) / 60_000).max(1);
            channel_mute(app, conn, &json!({"name": ch.name, "user": who, "minutes": minutes})).map_err(tr)?;
            note(app, me, target, &tx!("cmd.mute.done", user = who, time = duration_text(minutes * 60_000)), None)
        }
        "slowmode" => {
            let ch = channel_of(&app.db.lock().unwrap(), conv)?;
            let secs = o.get("seconds").and_then(Value::as_i64).unwrap_or(0);
            account::check_admin_policy(app, &app.db.lock().unwrap(), me.id)?;
            roles::handle(app, conn, "channel.update", &json!({"name": ch.name, "slowmode": secs})).map_err(tr)?;
            note(app, me, target, &if secs == 0 { tx!("cmd.slowmode.off", channel = ch.name) } else { tx!("cmd.slowmode.on", channel = ch.name, secs = secs) }, None)
        }
        "clear" => {
            let ch = channel_of(&app.db.lock().unwrap(), conv)?;
            let n = o.get("count").and_then(Value::as_i64).unwrap_or(0);
            let ids: Vec<i64> = {
                let c = app.db.lock().unwrap();
                let mut st = c.prepare("SELECT id FROM messages WHERE channel_id = ?1 AND thread IS NULL AND deleted = 0 ORDER BY id DESC LIMIT ?2")?;
                let v = st.query_map(rusqlite::params![ch.id, n], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
                v
            };
            let mut done = 0;
            for id in ids {
                if msg_delete(app, conn, &json!({"id": id})).is_ok() {
                    done += 1;
                }
            }
            note(app, me, target, &tx!("cmd.clear.done", n = done), None)
        }
        "topic" => {
            let ch = channel_of(&app.db.lock().unwrap(), conv)?;
            channel_topic(app, conn, &json!({"name": ch.name, "topic": opt_s(&o, "text")})).map_err(tr)?;
            note(app, me, target, &tx!("cmd.topic.done"), None)
        }
        "announce" => {
            account::check_admin_policy(app, &app.db.lock().unwrap(), me.id)?;
            let text = opt_s(&o, "text").trim().to_string();
            if text.chars().count() > 2000 {
                return Err(bad(tx!("cmd.announce.err.long")));
            }
            let a = app.clone();
            let t = text.clone();
            let who = me.id;
            let by = me.username.clone();
            tokio::task::spawn_blocking(move || {
                let sent = crate::admin::send_announcement(&a, &t, false, &by).unwrap_or(0);
                let _ = crate::audit::log(&a.db.lock().unwrap(), who, "announce.send", None, json!({"text": t, "sent": sent, "online_only": false, "via": "/announce"}));
            });
            note(app, me, target, &tx!("cmd.announce.sending"), None)
        }
        other => Err(ApiError::new(UNKNOWN_COMMAND, tx!("cmd.err.unknown_short", name = other))),
    }
}

// ------------------------------------------------------------------ interactions

fn state_event(app: &App, p: &Pending, id: i64, state: &str, ephemeral: bool) {
    let c = app.db.lock().unwrap();
    let target = target_for(&c, p.conv, p.user).unwrap_or_default();
    drop(c);
    let mut d = json!({"id": id, "target": target, "bot": p.bot_name, "state": state});
    match &p.source {
        Source::Command { name } => d["name"] = name.clone().into(),
        Source::Component { message, ephemeral: e } => {
            d["message"] = json!(message);
            d["ephemeral_id"] = json!(e);
        }
    }
    if ephemeral {
        d["ephemeral"] = true.into();
    }
    if state == "failed" {
        d["error"] = tx!("cmd.bot.no_answer").into();
    }
    app.hub.send_user(p.user, &event("interaction.state", d), None);
}

/// Creates an interaction, sends it to the bot and waits (in the background) for its answer.
fn start(
    app: &Arc<App>,
    me: &AuthUser,
    bot: i64,
    bot_name: &str,
    conv: Conv,
    source: Source,
    body: impl FnOnce(i64, &str, &Connection) -> Result<Value, ApiError>,
) -> R {
    // Store bots and Lua scripts run inside the server (karar 0048 §F).
    let internal = store::is_internal(app, bot);
    if !internal && !app.hub.is_online(bot) {
        return Err(ApiError::new(BOT_OFFLINE, tx!("cmd.bot.offline", bot = bot_name)));
    }
    let token = util::new_token();
    let id = {
        let mut g = app.interactions.inner.lock().unwrap();
        Live::tidy(&mut g);
        let mine = g.pending.values().filter(|p| p.bot == bot && p.state == State::Waiting).count();
        if mine >= 50 {
            return Err(ApiError::new(code::RATE_LIMITED, tx!("cmd.bot.busy", bot = bot_name)));
        }
        let id = Live::next_id(&mut g);
        g.pending.insert(
            id,
            Pending { bot, bot_name: bot_name.into(), user: me.id, username: me.username.clone(), conv, source: source.clone(), created: Instant::now(), state: State::Waiting },
        );
        id
    };
    let frame = {
        let c = app.db.lock().unwrap();
        let mut d = body(id, &token, &c)?;
        let user = db::user_by_id(&c, me.id)?.map(|u| u.to_proto(&app.public_url()));
        let target = target_for(&c, conv, bot)?;
        d["user"] = serde_json::to_value(user).unwrap_or_default();
        d["channel"] = target.clone().into();
        d["target"] = target.into();
        d["ts"] = now_ms().into();
        event("interaction.create", d)
    };
    if internal {
        let a = app.clone();
        let d: Value = serde_json::from_str::<Value>(&frame).map(|f| f["d"].clone()).unwrap_or_default();
        tokio::task::spawn_blocking(move || store::interaction(&a, bot, d));
    } else {
        app.hub.send_user(bot, &frame, None);
    }
    let a = app.clone();
    tokio::spawn(async move {
        tokio::time::sleep(ANSWER).await;
        let gone = {
            let mut g = a.interactions.inner.lock().unwrap();
            match g.pending.get(&id) {
                Some(p) if p.state == State::Waiting => g.pending.remove(&id),
                _ => None,
            }
        };
        if let Some(p) = gone {
            state_event(&a, &p, id, "failed", false);
            return;
        }
        // A deferred answer that never comes.
        tokio::time::sleep(FOLLOW_UP - ANSWER).await;
        let gone = {
            let mut g = a.interactions.inner.lock().unwrap();
            match g.pending.get(&id) {
                Some(p) if matches!(p.state, State::Deferred { .. }) => g.pending.remove(&id),
                _ => None,
            }
        };
        if let Some(p) = gone {
            state_event(&a, &p, id, "failed", false);
        }
    });
    Ok(json!({ "interaction": {"id": id, "bot": bot_name, "state": "pending", "name": match &source { Source::Command { name } => Some(name.clone()), _ => None }} }))
}

/// A click on a button or a choice in a select menu under a bot's message.
fn click(app: &Arc<App>, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let cid = s(p, "component")?.to_string();
    let values: Vec<String> = p.get("values").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default();
    let (bot, bot_name, conv, comps, message, eph, msg_json) = if let Some(eid) = p.get("ephemeral").and_then(Value::as_i64) {
        let e = app.interactions.inner.lock().unwrap().ephemeral.get(&eid).cloned().filter(|e| e.user == me.id).ok_or_else(|| ApiError::new(code::EXPIRED, tx!("cmd.click.expired")))?;
        let name = db::user_by_id(&app.db.lock().unwrap(), e.bot)?.map(|u| u.username).unwrap_or_default();
        (e.bot, name, e.conv, e.message["extra"]["components"].clone(), None, Some(eid), e.message.clone())
    } else {
        let mid = i(p, "message")?;
        let c = app.db.lock().unwrap();
        let m = db::message_by_id(&c, mid)?.filter(|m| !m.deleted).ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("cmd.click.no_message")))?;
        if !can_see(&c, &me, m.conv)? {
            return Err(ApiError::new(code::NOT_FOUND, tx!("cmd.click.no_message")));
        }
        let author = db::user_by_id(&c, m.from_id)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("cmd.click.no_message")))?;
        if author.kind != "bot" {
            return Err(bad(tx!("cmd.click.no_bot")));
        }
        let comps = m.extra.as_ref().map(|x| x["components"].clone()).unwrap_or(Value::Null);
        let mj = serde_json::to_value(message_proto(app, &c, &m, m.from_id)?).unwrap_or_default();
        (author.id, author.username, m.conv, comps, Some(mid), None, mj)
    };
    let comp = crate::components::find(&comps, &cid).ok_or_else(|| bad(tx!("cmd.click.gone")))?.clone();
    if comp["disabled"] == json!(true) {
        return Err(bad(tx!("cmd.click.disabled")));
    }
    let ctype = comp["type"].as_str().unwrap_or("button").to_string();
    if ctype == "select" {
        let allowed: Vec<&str> = comp["options"].as_array().into_iter().flatten().filter_map(|o| o["value"].as_str()).collect();
        let (min, max) = (comp["min"].as_u64().unwrap_or(1) as usize, comp["max"].as_u64().unwrap_or(1) as usize);
        if values.iter().any(|v| !allowed.contains(&v.as_str())) || values.len() < min || values.len() > max {
            return Err(bad(tx!("cmd.click.bad_choice")));
        }
    }
    let r = start(app, &me, bot, &bot_name, conv, Source::Component { message, ephemeral: eph }, |id, token, _c| {
        let mut d = json!({"id": id, "token": token, "type": "component", "component_id": cid, "component_type": ctype, "message_id": message, "message": msg_json});
        if ctype == "select" {
            d["values"] = json!(values);
        }
        if let Some(e) = eph {
            d["ephemeral_id"] = e.into();
        }
        Ok(d)
    })?;
    Ok(r)
}

fn need_bot(app: &App, me: &AuthUser) -> Result<(), ApiError> {
    let kind = db::user_by_id(&app.db.lock().unwrap(), me.id)?.map(|u| u.kind).unwrap_or_default();
    if kind != "bot" {
        return Err(ApiError::new(code::FORBIDDEN, "Only bot accounts can do this"));
    }
    Ok(())
}

/// The text, cards and buttons of an answer.
fn answer_parts(p: &Value) -> Result<(String, Vec<Value>, Vec<Value>), ApiError> {
    let text = os(p, "text").unwrap_or("").to_string();
    let embeds = crate::embeds::sanitize(p.get("embeds").unwrap_or(&Value::Null)).map_err(bad)?;
    let comps = crate::components::sanitize(p.get("components").unwrap_or(&Value::Null), false).map_err(bad)?;
    check_text(&text, !embeds.is_empty())?;
    Ok((text, embeds, comps))
}

fn respond(app: &Arc<App>, conn: &Conn, what: &str, p: &Value) -> R {
    let me = conn.me()?.clone();
    respond_as(app, &me, what, p)
}

/// An answer to an interaction from the bot `me` (a connected bot, a store bot or a script).
pub(crate) fn respond_as(app: &Arc<App>, me: &AuthUser, what: &str, p: &Value) -> R {
    let me = me.clone();
    need_bot(app, &me)?;
    let id = i(p, "id")?;
    let pend = {
        let g = app.interactions.inner.lock().unwrap();
        g.pending.get(&id).cloned().filter(|x| x.bot == me.id).ok_or_else(|| {
            ApiError::new(UNKNOWN_INTERACTION, "Unknown or expired interaction: answer within 3 seconds (reply, defer or update); follow-ups are accepted for 15 minutes")
        })?
    };
    if pend.created.elapsed() > FOLLOW_UP {
        app.interactions.inner.lock().unwrap().pending.remove(&id);
        return Err(ApiError::new(UNKNOWN_INTERACTION, "The interaction expired (15 minutes)"));
    }
    let set = |st: State| {
        if let Some(x) = app.interactions.inner.lock().unwrap().pending.get_mut(&id) {
            x.state = st;
        }
    };
    match what {
        "defer" => {
            if pend.state != State::Waiting {
                return Err(ApiError::new(ALREADY_ANSWERED, "This interaction was already answered or deferred"));
            }
            let ephemeral = p.get("ephemeral").and_then(Value::as_bool).unwrap_or(false);
            set(State::Deferred { ephemeral });
            state_event(app, &pend, id, "deferred", ephemeral);
            Ok(json!({}))
        }
        "reply" | "followup" => {
            if what == "reply" && pend.state == State::Answered {
                return Err(ApiError::new(ALREADY_ANSWERED, "This interaction was already answered; use interaction.followup"));
            }
            if what == "followup" && pend.state == State::Waiting {
                return Err(bad("Answer first (interaction.reply or interaction.defer), then follow up"));
            }
            let deferred_eph = matches!(pend.state, State::Deferred { ephemeral: true });
            let ephemeral = p.get("ephemeral").and_then(Value::as_bool).unwrap_or(deferred_eph);
            let r = deliver(app, &me, &pend, id, p, ephemeral)?;
            if pend.state != State::Answered {
                set(State::Answered);
                state_event(app, &pend, id, "done", ephemeral);
            }
            Ok(r)
        }
        "update" => {
            let Source::Component { message, ephemeral } = pend.source else {
                return Err(bad("interaction.update is for component interactions; use interaction.reply for commands"));
            };
            let text = os(p, "text");
            let embeds = match p.get("embeds") {
                Some(v) => Some(crate::embeds::sanitize(v).map_err(bad)?),
                None => None,
            };
            let comps = match p.get("components") {
                Some(v) => Some(crate::components::sanitize(v, false).map_err(bad)?),
                None => None,
            };
            if let Some(t) = text {
                check_text(t, embeds.as_ref().is_some_and(|e| !e.is_empty()))?;
            }
            if let Some(mid) = message {
                let c = app.db.lock().unwrap();
                let m = db::message_by_id(&c, mid)?.filter(|m| !m.deleted).ok_or_else(|| ApiError::new(code::NOT_FOUND, "The message is gone"))?;
                edit_rich(app, &c, &m, text, embeds, comps)?;
            } else if let Some(eid) = ephemeral {
                let msg = {
                    let mut g = app.interactions.inner.lock().unwrap();
                    let e = g.ephemeral.get_mut(&eid).ok_or_else(|| ApiError::new(UNKNOWN_INTERACTION, "The ephemeral message expired"))?;
                    if let Some(t) = text {
                        e.message["text"] = t.into();
                    }
                    if let Some(x) = embeds {
                        e.message["extra"]["embeds"] = Value::Array(x);
                    }
                    if let Some(x) = comps {
                        e.message["extra"]["components"] = Value::Array(x);
                    }
                    e.message["edited"] = now_ms().into();
                    e.message.clone()
                };
                app.hub.send_user(pend.user, &event("message.ephemeral", json!({ "message": msg })), None);
            }
            if pend.state != State::Answered {
                set(State::Answered);
                state_event(app, &pend, id, "done", false);
            }
            Ok(json!({}))
        }
        _ => Err(bad("Unknown interaction method")),
    }
}

/// Posts a bot's answer: a stored message in the conversation, or an ephemeral one only
/// the person who asked sees.
fn deliver(app: &Arc<App>, me: &AuthUser, pend: &Pending, id: i64, p: &Value, ephemeral: bool) -> R {
    let (text, embeds, comps) = answer_parts(p)?;
    let mut info = json!({"id": id, "user": pend.username});
    if let Source::Command { name } = &pend.source {
        info["name"] = name.clone().into();
    }
    if ephemeral {
        let (target, from) = {
            let c = app.db.lock().unwrap();
            (target_for(&c, pend.conv, pend.user)?, me.username.clone())
        };
        let mut extra = json!({"interaction": info});
        if !embeds.is_empty() {
            extra["embeds"] = Value::Array(embeds.clone());
        }
        if !comps.is_empty() {
            extra["components"] = Value::Array(comps);
        }
        let shown = if text.trim().is_empty() { crate::embeds::summary(&embeds) } else { text };
        let eid = ephemeral_msg(app, pend.user, &target, &from, &shown, extra.clone());
        let msg = json!({"id": 0, "ephemeral": eid, "target": target, "from": from, "text": shown, "ts": now_ms(), "edited": null, "deleted": false, "reply_to": null, "attachments": [], "reactions": [], "extra": extra});
        app.interactions.inner.lock().unwrap().ephemeral.insert(eid, Ephemeral { bot: me.id, user: pend.user, conv: pend.conv, message: msg, created: Instant::now() });
        return Ok(json!({ "ephemeral": eid }));
    }
    let target = target_for(&app.db.lock().unwrap(), pend.conv, me.id)?;
    let mut add = serde_json::Map::new();
    add.insert("interaction".into(), info);
    let body = json!({"target": target, "text": text, "embeds": embeds, "components": comps});
    let r = send_message_ext(app, me, &body, None, Some(add))?;
    Ok(json!({ "message": r["message"] }))
}

/// Changes a bot message's text, cards or buttons (`None` keeps them) and tells everyone.
pub(super) fn edit_rich(app: &App, c: &Connection, m: &db::MessageRow, text: Option<&str>, embeds: Option<Vec<Value>>, comps: Option<Vec<Value>>) -> Result<(), ApiError> {
    let now = now_ms();
    let mut extra = m.extra.clone().unwrap_or_else(|| json!({}));
    if let Some(e) = embeds {
        if e.is_empty() {
            extra.as_object_mut().map(|o| o.remove("embeds"));
        } else {
            extra["embeds"] = Value::Array(e);
        }
    }
    if let Some(k) = comps {
        if k.is_empty() {
            extra.as_object_mut().map(|o| o.remove("components"));
        } else {
            extra["components"] = Value::Array(k);
        }
    }
    let mut new_text = text.map(str::to_string).unwrap_or_else(|| m.text.clone());
    if new_text.trim().is_empty() {
        let e: Vec<Value> = extra["embeds"].as_array().cloned().unwrap_or_default();
        new_text = crate::embeds::summary(&e);
    }
    if new_text != m.text {
        db::edit_message(c, m.id, &new_text, now)?;
    }
    db::edit_message_extra(c, m.id, &extra, now)?;
    support::consult::changed(app, c, m.id);
    let ex = extra.clone();
    let t = new_text.clone();
    broadcast_conv(app, c, m.conv, None, |target| event("message.edited", json!({"id": m.id, "target": target, "text": t, "edited": now, "extra": ex})))?;
    Ok(())
}

// ------------------------------------------------------------------ registration

fn check_option(o: &Value, idx: usize, internal: bool) -> Result<Value, String> {
    let name = o["name"].as_str().unwrap_or("").trim().to_string();
    if !valid_name(&name) {
        return Err(format!("option {idx}: `name` must be 1–32 lower-case letters, digits, `-` or `_`"));
    }
    let kind = o["type"].as_str().unwrap_or("string");
    if !TYPES.contains(&kind) && !(internal && kind == "duration") {
        return Err(format!("option `{name}`: type must be one of {}", TYPES.join(", ")));
    }
    let description = o["description"].as_str().unwrap_or("").trim().to_string();
    if description.chars().count() > 100 {
        return Err(format!("option `{name}`: description is at most 100 characters"));
    }
    let mut out = json!({"name": name, "type": kind, "description": description, "required": o["required"].as_bool().unwrap_or(false)});
    if let Some(ch) = o.get("choices").filter(|c| !c.is_null()) {
        let ch = ch.as_array().ok_or(format!("option `{name}`: choices must be a list"))?;
        if ch.len() > 25 {
            return Err(format!("option `{name}`: at most 25 choices"));
        }
        if !matches!(kind, "string" | "integer" | "number") {
            return Err(format!("option `{name}`: only string, integer and number options have choices"));
        }
        let mut list = Vec::new();
        for c in ch {
            let n = c["name"].as_str().unwrap_or("").trim();
            if n.is_empty() || n.chars().count() > 100 {
                return Err(format!("option `{name}`: each choice needs a `name` of 1–100 characters"));
            }
            let v = &c["value"];
            let ok = match kind {
                "string" => v.as_str().is_some_and(|s| !s.is_empty() && s.chars().count() <= 100),
                "integer" => v.as_i64().is_some(),
                _ => v.as_f64().is_some(),
            };
            if !ok {
                return Err(format!("option `{name}`: choice `{n}` needs a {kind} `value`"));
            }
            list.push(json!({"name": n, "value": v}));
        }
        out["choices"] = Value::Array(list);
    }
    for k in ["min", "max"] {
        if let Some(x) = o.get(k).filter(|x| !x.is_null()) {
            let x = x.as_f64().ok_or(format!("option `{name}`: {k} must be a number"))?;
            if !matches!(kind, "string" | "integer" | "number") {
                return Err(format!("option `{name}`: {k} is for string (length), integer and number options"));
            }
            out[k] = num(x);
        }
    }
    if let Some(h) = o["hint"].as_str() {
        out["hint"] = h.chars().take(50).collect::<String>().into();
    }
    if let Some(v) = o.get("description_i18n").filter(|v| !v.is_null()) {
        out["description_i18n"] = check_i18n(v).map_err(|e| format!("option `{name}`: {e}"))?;
    }
    Ok(out)
}

/// `description_i18n`: `{"en": "...", "de": "..."}`, language tags to 1–100 characters,
/// at most 30 languages.
fn check_i18n(v: &Value) -> Result<Value, String> {
    let m = v.as_object().ok_or("description_i18n must be an object of language tag → text")?;
    if m.len() > 30 {
        return Err("description_i18n: at most 30 languages".into());
    }
    let mut out = serde_json::Map::new();
    for (k, t) in m {
        let tag = crate::i18n::normalize_tag(k).ok_or(format!("description_i18n: `{k}` is not a language tag"))?;
        let t = t.as_str().map(str::trim).unwrap_or("");
        if t.is_empty() || t.chars().count() > 100 {
            return Err(format!("description_i18n `{k}`: 1–100 characters"));
        }
        out.insert(tag, json!(t));
    }
    Ok(Value::Object(out))
}

fn min_role_of(c: &Connection, v: Option<&Value>) -> Result<Option<i64>, String> {
    Ok(match v {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if s == "everyone" || s.is_empty() => None,
        Some(Value::String(s)) if s == "moderator" || s == "admin" => perms::role_by_builtin(c, s).map_err(|e| e.to_string())?.map(|r| r.id),
        Some(Value::String(s)) => Some(perms::roles(c).map_err(|e| e.to_string())?.into_iter().find(|r| fold(&r.name) == fold(s)).ok_or(format!("no role `{s}`"))?.id),
        Some(Value::Number(n)) => Some(perms::role(c, n.as_i64().unwrap_or(0)).map_err(|e| e.to_string())?.ok_or("no such role id")?.id),
        _ => return Err("permission must be \"everyone\", \"moderator\", \"admin\", a role name or a role id".into()),
    })
}

fn register(app: &Arc<App>, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    need_bot(app, &me)?;
    let list = p.get("commands").and_then(Value::as_array).ok_or_else(|| bad("`commands` must be a list (an empty list removes them all)"))?;
    let out = register_specs(app, me.id, list, false)?;
    Ok(json!({ "commands": out }))
}

/// Replaces a bot's commands. `internal`: a store bot or a script (may use `duration`).
pub(crate) fn register_specs(app: &App, bot: i64, list: &[Value], internal: bool) -> Result<Vec<Value>, ApiError> {
    let me = AuthUser { id: bot, username: String::new() };
    if list.len() > MAX_BOT_COMMANDS {
        return Err(bad(format!("at most {MAX_BOT_COMMANDS} commands per bot")));
    }
    let c = app.db.lock().unwrap();
    let mut rows = Vec::new();
    let mut names = Vec::new();
    for (i, x) in list.iter().enumerate() {
        let name = x["name"].as_str().unwrap_or("").trim().to_string();
        if !valid_name(&name) {
            return Err(bad(format!("command {i}: `name` must be 1–32 lower-case letters (Turkish letters are fine), digits, `-` or `_`")));
        }
        if names.contains(&name) {
            return Err(bad(format!("`{name}` is listed twice")));
        }
        names.push(name.clone());
        let description = x["description"].as_str().unwrap_or("").trim().to_string();
        if description.is_empty() || description.chars().count() > 100 {
            return Err(bad(format!("`{name}`: description must be 1–100 characters")));
        }
        let i18n = match x.get("description_i18n").filter(|v| !v.is_null()) {
            None => None,
            Some(v) => Some(check_i18n(v).map_err(|e| bad(format!("`{name}`: {e}")))?),
        };
        let opts = x.get("options").and_then(Value::as_array).cloned().unwrap_or_default();
        if opts.len() > MAX_OPTIONS {
            return Err(bad(format!("`{name}`: at most {MAX_OPTIONS} options")));
        }
        let mut checked = Vec::new();
        let mut optional_seen = false;
        for (j, o) in opts.iter().enumerate() {
            let o = check_option(o, j, internal).map_err(|e| bad(format!("`{name}`: {e}")))?;
            let req = o["required"].as_bool().unwrap_or(false);
            if req && optional_seen {
                return Err(bad(format!("`{name}`: required options come before optional ones")));
            }
            optional_seen |= !req;
            if checked.iter().any(|x: &Value| x["name"] == o["name"]) {
                return Err(bad(format!("`{name}`: option `{}` is listed twice", o["name"].as_str().unwrap_or(""))));
            }
            checked.push(o);
        }
        let min_role = min_role_of(&c, x.get("permission").or(x.get("min_role"))).map_err(|e| bad(format!("`{name}`: {e}")))?;
        let mut chans = Vec::new();
        for ch in x.get("channels").and_then(Value::as_array).into_iter().flatten() {
            let n = ch.as_str().unwrap_or("");
            let n = if n.starts_with('#') { n.to_string() } else { format!("#{n}") };
            let row = db::channel_by_name(&c, &n)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, format!("`{name}`: no channel {n}")))?;
            chans.push(row.id);
        }
        rows.push((name, description, Value::Array(checked), min_role, chans, i18n));
    }
    c.execute("DELETE FROM bot_commands WHERE bot_id = ?1", [me.id])?;
    let now = now_ms();
    for (name, description, opts, min_role, chans, i18n) in &rows {
        c.execute(
            "INSERT INTO bot_commands (bot_id, name, description, options, min_role, channels, created, description_i18n) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            rusqlite::params![me.id, name, description, opts.to_string(), min_role, json!(chans).to_string(), now, i18n.as_ref().map(|v| v.to_string())],
        )?;
    }
    let out: Vec<Value> = all(&c)?.into_iter().filter(|x| x.bot_id() == Some(me.id)).map(|x| x.to_json(&x.name)).collect();
    drop(c);
    app.hub.send_all(&event("commands.changed", json!({})));
    Ok(out)
}

/// Bans that were given for a time end (minute job).
pub(super) fn run_due(app: &App) {
    let c = app.db.lock().unwrap();
    let _ = c.execute("DELETE FROM bans WHERE until IS NOT NULL AND until <= ?1", [now_ms()]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_and_names() {
        assert_eq!(parse_duration("10dk"), Some(600_000));
        assert_eq!(parse_duration("2sa"), Some(7_200_000));
        assert_eq!(parse_duration("1g"), Some(86_400_000));
        assert_eq!(parse_duration("1hf"), Some(7 * 86_400_000));
        assert_eq!(parse_duration("30sn"), Some(30_000));
        assert_eq!(parse_duration("5"), Some(300_000));
        assert_eq!(parse_duration("gerekçe"), None);
        let tr = |ms| crate::i18n::render_text(&duration_text(ms), crate::i18n::TR).into_owned();
        let en = |ms| crate::i18n::render_text(&duration_text(ms), crate::i18n::EN).into_owned();
        assert_eq!(tr(9_000_000), "2 saat 30 dakika");
        assert_eq!(en(9_000_000), "2 hours 30 minutes");
        assert_eq!(en(60_000), "1 minute");
        assert_eq!(en(90_000_000), "1 day 1 hour");
        assert_eq!(tr(86_400_000 + 60_000), "1 gün 1 dakika");
        assert_eq!(en(30_000), "30 seconds");
        // English units, and the old Turkish ones (karar 0053).
        assert_eq!(parse_duration("10m"), Some(600_000));
        assert_eq!(parse_duration("2h"), Some(7_200_000));
        assert_eq!(parse_duration("1d"), Some(86_400_000));
        assert_eq!(parse_duration("1w"), Some(7 * 86_400_000));
        assert!(valid_name("hava-durumu") && valid_name("şarkı") && !valid_name("Büyük") && !valid_name("a b") && !valid_name(""));
        assert_eq!(fold("Yazıtura"), "yazitura");
    }

    #[test]
    fn tokens() {
        let mut r = "\"Ne yiyelim?\" pizza “döner kebap” mantı";
        let all: Vec<String> = std::iter::from_fn(|| next_token(&mut r)).collect();
        assert_eq!(all, vec!["Ne yiyelim?", "pizza", "döner kebap", "mantı"]);
    }
}
