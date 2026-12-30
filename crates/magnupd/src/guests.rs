//! Guests (5.2, karar 0064): people without an account who are let into one place — a
//! channel, a voice room or a game table — by an invitation, a link or the "come in as a
//! guest" button.
//!
//! A guest is a `users` row of kind `guest` plus a `guests` row. Four gates keep them where
//! they were let in, and each is closed unless something is listed:
//!
//! 1. methods: [`crate::api::guests::gate`], from the one place requests are dispatched;
//! 2. events: [`event_ok`], in the hub, for every frame a guest's connection would get;
//! 3. permissions: [`perms_of`], instead of @everyone's, in `perms::base` / `perms::channel`;
//! 4. place: a membership row for each channel, one table id for a table.
//!
//! This file is the part that needs only the database; the protocol is `api_guests.rs`.

use crate::db::CachedQuery;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

// ------------------------------------------------------------------ what a guest may do

pub const WRITE: u32 = 1;
pub const VOICE: u32 = 1 << 1;
pub const SPEAK: u32 = 1 << 2;
pub const VIDEO: u32 = 1 << 3;
pub const SCREEN: u32 = 1 << 4;
pub const FILES: u32 = 1 << 5;
pub const LINKS: u32 = 1 << 6;
pub const PLAY: u32 = 1 << 7;
pub const WATCH: u32 = 1 << 8;
pub const TABLES: u32 = 1 << 9;
pub const HISTORY: u32 = 1 << 10;
// What they see of the community around the place they were let into (5.4, karar 0066).
pub const HOME: u32 = 1 << 11;
pub const SHOP: u32 = 1 << 12;
pub const READ: u32 = 1 << 13;
pub const PEOPLE: u32 = 1 << 14;
pub const CARDS: u32 = 1 << 15;
pub const EVENTS: u32 = 1 << 16;
pub const ALL: u32 = (1 << 17) - 1;

/// The role in `members` of a guest who only reads a channel (READ): they see it, with what
/// was written before they came, and nothing else is theirs there.
pub const READER: &str = "reader";

/// The panel's ready-made levels. People called in are known to someone; those who came by
/// the button are not, and get less of the same level.
pub const LEVELS: &[&str] = &["low", "mid", "high"];

pub const fn level(name: u8, open: bool) -> u32 {
    let low = WRITE | PLAY | WATCH;
    let mid = low | HOME | SHOP | READ | EVENTS | VOICE;
    match (name, open) {
        (0, false) => low | VOICE | SPEAK,
        (0, true) => low,
        (1, false) => mid | SPEAK | VIDEO | LINKS,
        (1, true) => mid,
        (_, false) => ALL & !HISTORY,
        (_, true) => ALL & !(HISTORY | SCREEN | FILES),
    }
}

/// Names in the protocol and the panel.
pub const NAMES: &[(&str, u32)] = &[
    ("write", WRITE),
    ("voice", VOICE),
    ("speak", SPEAK),
    ("video", VIDEO),
    ("screen", SCREEN),
    ("files", FILES),
    ("links", LINKS),
    ("play", PLAY),
    ("watch", WATCH),
    ("tables", TABLES),
    ("history", HISTORY),
    ("home", HOME),
    ("shop", SHOP),
    ("read", READ),
    ("people", PEOPLE),
    ("cards", CARDS),
    ("events", EVENTS),
];

/// `{"write": true, …}` → a mask; what is not there keeps its value from `base`.
pub fn mask_from(v: &Value, base: u32) -> u32 {
    NAMES.iter().fold(base & ALL, |m, (k, bit)| match v.get(*k).and_then(Value::as_bool) {
        Some(true) => m | bit,
        Some(false) => m & !bit,
        None => m,
    })
}

pub fn mask_json(m: u32) -> Value {
    Value::Object(NAMES.iter().map(|(k, bit)| (k.to_string(), json!(m & bit != 0))).collect())
}

/// The server permissions a guest's mask stands for. Nothing that moderates, invites,
/// mentions everyone or starts polls is ever among them.
pub fn bits(m: u32) -> u64 {
    use crate::perms as p;
    let mut out = 0;
    for (bit, to) in [
        (WRITE, p::SEND | p::THREADS | p::REACT | p::EMOJI),
        (VOICE, p::CONNECT),
        (SPEAK, p::SPEAK),
        (VIDEO, p::VIDEO),
        (SCREEN, p::SCREEN),
        (FILES, p::ATTACH | p::VOICE_MESSAGES),
        (LINKS, p::EMBED),
        (PLAY, p::GAMES),
    ] {
        if m & bit != 0 {
            out |= to;
        }
    }
    // Without the room there is nothing to say, show or share.
    if m & VOICE == 0 {
        out &= !(p::SPEAK | p::VIDEO | p::SCREEN);
    }
    out
}

// ------------------------------------------------------------------ rows

#[derive(Debug, Clone, PartialEq)]
pub struct Guest {
    pub id: i64,
    /// "invite", "link" or "open" (the button).
    pub via: String,
    pub link: Option<i64>,
    pub by: Option<i64>,
    pub channel: Option<i64>,
    pub table: Option<i64>,
    pub mask: u32,
    /// `mask` cut down to what the panel allows now.
    pub perms: u32,
    /// The newest message there was when they came in.
    pub since: i64,
    /// "waiting", "in" or "ended".
    pub state: String,
    pub created: i64,
    pub expires: Option<i64>,
    pub ip: Option<String>,
}

const COLS: &str = "user_id, via, link_id, by_id, channel_id, table_id, mask, perms, since, state, created, expires, ip";

fn from_row(r: &rusqlite::Row) -> rusqlite::Result<Guest> {
    Ok(Guest {
        id: r.get(0)?,
        via: r.get(1)?,
        link: r.get(2)?,
        by: r.get(3)?,
        channel: r.get(4)?,
        table: r.get(5)?,
        mask: r.get::<_, i64>(6)? as u32,
        perms: r.get::<_, i64>(7)? as u32,
        since: r.get(8)?,
        state: r.get(9)?,
        created: r.get(10)?,
        expires: r.get(11)?,
        ip: r.get(12)?,
    })
}

impl Guest {
    pub fn can(&self, bit: u32) -> bool {
        self.state == "in" && self.perms & bit == bit
    }

    /// Messages up to this id are not for them.
    pub fn hidden_to(&self) -> i64 {
        if self.can(HISTORY) {
            0
        } else {
            self.since
        }
    }
}

/// Does this guest only read the channel?
pub fn reads(c: &Connection, channel: i64, user: i64) -> rusqlite::Result<bool> {
    c.query_row_cached("SELECT EXISTS(SELECT 1 FROM members WHERE channel_id = ?1 AND user_id = ?2 AND role = ?3)", params![channel, user, READER], |r| r.get(0))
}

pub fn get(c: &Connection, user: i64) -> rusqlite::Result<Option<Guest>> {
    c.query_row_cached(&format!("SELECT {COLS} FROM guests WHERE user_id = ?1"), [user], from_row).optional()
}

/// Everyone in `state`.
pub fn all(c: &Connection, state: &str) -> rusqlite::Result<Vec<Guest>> {
    let mut st = c.prepare_cached(&format!("SELECT {COLS} FROM guests WHERE state = ?1 ORDER BY created"))?;
    let rows = st.query_map([state], from_row)?;
    rows.collect()
}

pub fn is_guest(c: &Connection, user: i64) -> rusqlite::Result<bool> {
    Ok(perms_of(c, user)?.is_some())
}

/// None for everyone else; a guest's mask, empty before they are let in and after they left.
pub fn perms_of(c: &Connection, user: i64) -> rusqlite::Result<Option<u32>> {
    c.query_row_cached("SELECT CASE WHEN state = 'in' THEN perms ELSE 0 END FROM guests WHERE user_id = ?1", [user], |r| r.get::<_, i64>(0))
        .optional()
        .map(|p| p.map(|p| p as u32))
}

/// After the panel's rules changed: everyone's `perms` again. Returns who lost something.
pub fn recount(c: &Connection, called: u32, open: u32) -> rusqlite::Result<Vec<(i64, u32)>> {
    let mut lost = Vec::new();
    for g in all(c, "in")?.into_iter().chain(all(c, "waiting")?) {
        let now = g.mask & if g.via == "open" { open } else { called };
        if now != g.perms {
            c.execute("UPDATE guests SET perms = ?2 WHERE user_id = ?1", params![g.id, now as i64])?;
            if g.perms & !now != 0 {
                lost.push((g.id, g.perms & !now));
            }
        }
    }
    Ok(lost)
}

pub fn banned(c: &Connection, ip: &str, now: i64) -> rusqlite::Result<bool> {
    c.query_row_cached("SELECT EXISTS(SELECT 1 FROM guest_bans WHERE ip = ?1 AND until > ?2)", params![crate::util::addr_key(ip), now], |r| r.get(0))
}

pub fn ban(c: &Connection, ip: &str, until: i64) -> rusqlite::Result<()> {
    c.execute(
        "INSERT INTO guest_bans (ip, until) VALUES (?1, ?2) ON CONFLICT (ip) DO UPDATE SET until = MAX(until, excluded.until)",
        params![crate::util::addr_key(ip), until],
    )?;
    Ok(())
}

// ------------------------------------------------------------------ names

/// A guest's name as they typed it, tidied: 2–24 letters (any script), digits, spaces,
/// `.`, `-` and `'`, at least two of them letters. None when it is not one.
pub fn clean_name(s: &str) -> Option<String> {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let n = s.chars().count();
    let ok = (2..=24).contains(&n)
        && s.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '.' | '-' | '\''))
        && s.chars().filter(|c| c.is_alphabetic()).count() >= 2;
    ok.then_some(s)
}

/// The username a guest gets: the name with `_` for spaces, `~` and a number. No account
/// name can hold a `~`, so it is nobody else's, and the apps read the name back from it
/// ("Ayşe_Yılmaz~4821" → "Ayşe Yılmaz", with a guest mark), also after the guest has left.
pub fn username(name: &str, n: u32) -> String {
    format!("{}~{n}", name.replace(' ', "_"))
}

/// Two names that look the same have the same skeleton: case, spaces, punctuation, accents
/// and look-alike letters of other alphabets do not count.
pub fn skeleton(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'ı' | 'i' | 'í' | 'ì' | 'î' | 'ï' | 'l' | '1' | '|' | 'і' | 'ι' | 'ӏ' | 'ł' => 'l',
            'o' | '0' | 'ö' | 'ó' | 'ò' | 'ô' | 'õ' | 'ø' | 'о' | 'ο' | 'ő' => 'o',
            'ç' | 'с' | 'ć' | 'č' => 'c',
            'ş' | 'ѕ' | 'ś' | 'š' | '5' | '$' => 's',
            'ğ' => 'g',
            'ü' | 'ú' | 'ù' | 'û' | 'ű' | 'υ' => 'u',
            'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'а' | 'α' | '4' => 'a',
            'é' | 'è' | 'ê' | 'ë' | 'е' | 'ё' | 'ε' | '3' => 'e',
            'ñ' | 'ń' | 'η' => 'n',
            'р' | 'ρ' => 'p',
            'х' | 'χ' => 'x',
            'у' | 'γ' | 'ý' => 'y',
            'к' | 'κ' => 'k',
            'м' => 'm',
            'т' | 'τ' => 't',
            'н' => 'h',
            'в' | 'β' => 'b',
            'ѵ' | 'ν' => 'v',
            'ј' => 'j',
            c => c,
        };
        if c.is_alphanumeric() {
            out.push(c);
        }
    }
    out
}

/// Names nobody without an account may use here.
const NOT_FOR_GUESTS: &[&str] = &["admin", "administrator", "yönetici", "yetkili", "moderatör", "moderator", "sistem", "system", "magnup", "destek", "support", "owner", "sahip", "root", "visitor", "misafir", "guest"];

/// Is it a member's name or display name, a guest's who is here now, or one of the
/// server's own ([`skeleton`])?
pub fn name_taken(c: &Connection, name: &str, server: &str) -> rusqlite::Result<bool> {
    let want = skeleton(name);
    if want.is_empty() || skeleton(server) == want || NOT_FOR_GUESTS.iter().any(|n| skeleton(n) == want) {
        return Ok(true);
    }
    let mut st = c.prepare_cached(
        "SELECT u.username, u.display_name FROM users u LEFT JOIN guests g ON g.user_id = u.id
         WHERE (u.kind IN ('user', 'bot', 'webhook') AND u.verified = 1) OR g.state = 'in'",
    )?;
    let mut rows = st.query([])?;
    while let Some(r) = rows.next()? {
        let (user, display): (String, String) = (r.get(0)?, r.get(1)?);
        let user = user.split('~').next().unwrap_or("");
        if skeleton(user) == want || (!display.is_empty() && skeleton(&display) == want) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Does the text hold something apps turn into a link? Stricter than the apps: `www.`, any
/// `scheme://`, and `name.tld/…` or a bare `name.com`-like word.
pub fn has_link(text: &str) -> bool {
    let low = text.to_lowercase();
    if low.contains("://") || low.contains("www.") || low.contains("mailto:") {
        return true;
    }
    low.split(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | '<' | '>' | '[' | ']' | '"' | ',' | ';')).any(|w| {
        let host = w.split(['/', '?', '#', ':']).next().unwrap_or("").trim_matches('.');
        let Some((name, tld)) = host.rsplit_once('.') else { return false };
        let known = matches!(tld, "com" | "net" | "org" | "tr" | "io" | "co" | "me" | "gg" | "xyz" | "info" | "biz" | "site" | "online" | "top" | "link" | "live" | "app" | "dev" | "ru" | "cn" | "de" | "uk" | "eu" | "tk" | "ml" | "ga" | "cf" | "gq" | "club" | "shop" | "store" | "vip" | "bet" | "ly" | "to" | "cc" | "ws" | "tv" | "ai");
        let path = w.contains('/') && tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic());
        !name.is_empty() && name.chars().any(|c| c.is_alphabetic()) && (known || path)
    })
}

// ------------------------------------------------------------------ events

/// Events a guest's connection may get. Everything else — also whatever is added to the
/// server later — stays away from them until it is listed here.
const FRAMES: &[&str] = &[
    "ready",
    "message.new",
    "message.edited",
    "message.deleted",
    "reaction.updated",
    "thread.updated",
    "channel.updated",
    "channel.renamed",
    "channel.write",
    "channel.purged",
    "channel.left",
    "channel.joined",
    "kicked",
    "banned",
    "typing",
    "read.updated",
    "account.updated",
    "voice.state",
    "voice.speaking",
    "voice.quality",
    "voice.offer",
    "voice.answer",
    "voice.kicked",
    "voice.moved",
    "game.table",
    "game.summary",
    "game.chat",
    "game.react",
    "game.alert",
    "game.kicked",
    "guest.ended",
    "guest.perms",
];

/// May a guest who sees nothing up to message `hidden_to` get this frame?
pub fn event_ok(frame: &Value, hidden_to: i64) -> bool {
    let Some(ev) = frame.get("ev").and_then(Value::as_str) else { return false };
    if !FRAMES.contains(&ev) {
        return false;
    }
    let d = &frame["d"];
    match ev {
        // Changes to messages from before they came: an edit carries the text.
        "message.edited" | "message.deleted" | "reaction.updated" | "thread.updated" => d["id"].as_i64().is_some_and(|id| id > hidden_to),
        "message.new" => d["message"]["id"].as_i64().is_some_and(|id| id > hidden_to) && d["message"]["target"].as_str().is_some_and(|t| t.starts_with('#')),
        // Only the one made for a guest: a member's names everyone in the channel.
        "channel.joined" => d["guest"] == true,
        "typing" => d["target"].as_str().is_some_and(|t| t.starts_with('#')),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(clean_name("  Ayşe   Yılmaz "), Some("Ayşe Yılmaz".into()));
        assert_eq!(username("Ayşe Yılmaz", 48), "Ayşe_Yılmaz~48");
        for bad in ["", "a", "12", "a~b", "ali@veli", "<b>x</b>", "çok uzun bir misafir adı olur mu", "ali_veli", "a\u{202e}li", "ali\u{200b}ye"] {
            assert_eq!(clean_name(bad), None, "{bad}");
        }
        for (a, b) in [("Ümit Altun", "umıt.altun"), ("Admin", "аdmin"), ("Ali", "AlI"), ("ÖZGÜR", "0zgur")] {
            assert_eq!(skeleton(a), skeleton(b), "{a} {b}");
        }
        assert_ne!(skeleton("Ali"), skeleton("Veli"));
        assert!(!crate::util::valid_username("Ali~48"));
    }

    #[test]
    fn links_in_text() {
        for t in ["https://x.y", "bak www.ornek", "ornek.com", "gel t.me/kanal", "(bit.ly/3x)", "HTTP://A.B", "site.berlin/x"] {
            assert!(has_link(t), "{t}");
        }
        for t in ["merhaba.nasılsın", "saat 10.30", "tamam...", "3.5 kg", "ve/veya", "Dr. Ali", "v1.2.3"] {
            assert!(!has_link(t), "{t}");
        }
    }

    #[test]
    fn a_mask_never_gives_more_than_it_says() {
        use crate::perms as p;
        let all = bits(ALL);
        for no in [p::MENTION_ALL, p::MANAGE_MESSAGES, p::MUTE, p::KICK, p::BAN, p::MANAGE_CHANNEL, p::MANAGE_ROLES, p::VOICE_MODERATE, p::INVITE, p::AUDIT, p::MANAGE_SERVER, p::CREATE_CHANNELS, p::POLLS, p::REPORTS, p::ADMIN, p::EVENTS, p::MANAGE_EVENTS, p::MANAGE_GAMES, p::PURGE] {
            assert_eq!(all & no, 0, "{no}");
        }
        assert_eq!(bits(0), 0);
        assert_eq!(bits(HOME | SHOP | READ | PEOPLE | CARDS | EVENTS), 0, "seeing is no permission in a channel");
        for (i, _) in LEVELS.iter().enumerate() {
            assert_eq!(level(i as u8, true) & !level(i as u8, false), 0, "the button never gives more");
            assert_eq!(level(i as u8, false) & HISTORY, 0, "old messages are always chosen by hand");
        }
        assert_eq!(bits(SPEAK | VIDEO), 0, "no room, no voice");
        assert_eq!(mask_from(&json!({"write": false, "files": true, "nope": true}), WRITE | PLAY), PLAY | FILES);
        assert_eq!(mask_from(&mask_json(ALL), 0), ALL);
    }

    #[test]
    fn events_are_closed_unless_listed() {
        let ev = |ev: &str, d: Value| event_ok(&json!({"ev": ev, "d": d}), 100);
        for no in ["presence", "member.joined", "profile.updated", "inbox.new", "support.msg.new", "something.new", "server.announce", "e2ee.key"] {
            assert!(!ev(no, json!({})), "{no}");
        }
        assert!(ev("message.new", json!({"message": {"id": 101, "target": "#genel"}})));
        assert!(!ev("message.new", json!({"message": {"id": 101, "target": "@ali"}})));
        assert!(!ev("message.edited", json!({"id": 100, "text": "eski"})), "an old message's text");
        assert!(!ev("message.edited", json!({"text": "kimliksiz"})));
        assert!(ev("message.edited", json!({"id": 101, "text": "yeni"})));
        assert!(!event_ok(&json!({"d": {}}), 0));
        assert!(!ev("channel.joined", json!({"state": {}, "users": []})) && ev("channel.joined", json!({"guest": true, "state": {}})));
    }
}
