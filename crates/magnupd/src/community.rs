//! Community features of 2.0 (karar 0048 §D): settings for auto-moderation, role rewards,
//! the welcome flow and server discovery, and the text matching auto-moderation uses.
//!
//! The settings live in the `settings` table under the key `community` (not inside the
//! main `Settings`), so they can grow without touching the rest of the server.
//! The WebSocket side is `api_community.rs`, the panel side `admin_community.rs`, the
//! central server directory `directory.rs`.

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

#[path = "directory.rs"]
pub mod directory;
#[path = "catalog.rs"]
pub mod catalog;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Community {
    pub automod: Automod,
    pub welcome: Welcome,
    pub discovery: Discovery,
}

// ------------------------------------------------------------------ auto-moderation

/// What happens besides blocking the message.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Actions {
    /// A private message from the server account explains why.
    pub warn: bool,
    /// Muted in every channel for this many minutes (0 = no).
    pub mute_minutes: i64,
    /// Moderators online get an alert, and the log channel a line.
    pub notify: bool,
}

impl Default for Actions {
    fn default() -> Self {
        Actions { warn: true, mute_minutes: 0, notify: true }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Profanity {
    pub enabled: bool,
    /// The built-in Turkish (and a few English) words.
    pub builtin: bool,
    /// The server's own words; `kelime*` also matches words that start with it.
    pub words: Vec<String>,
    /// Words never blocked (e.g. a place name the list catches).
    pub allow: Vec<String>,
    pub actions: Actions,
}

impl Default for Profanity {
    fn default() -> Self {
        Profanity { enabled: false, builtin: true, words: vec![], allow: vec![], actions: Actions::default() }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Invites {
    pub enabled: bool,
    /// Hosts whose invites are fine (this server's own always are).
    pub allow_hosts: Vec<String>,
    pub actions: Actions,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Links {
    pub enabled: bool,
    /// Channel ids where links are not allowed.
    pub channels: Vec<i64>,
    pub allow_hosts: Vec<String>,
    pub actions: Actions,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct NewMembers {
    pub enabled: bool,
    /// Accounts younger than this send no links, files or mentions.
    pub minutes: i64,
    pub actions: Actions,
}

impl Default for NewMembers {
    fn default() -> Self {
        NewMembers { enabled: false, minutes: 30, actions: Actions { warn: false, mute_minutes: 0, notify: false } }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Mentions {
    pub enabled: bool,
    /// Most people (and @herkes) one message may mention.
    pub max: i64,
    pub actions: Actions,
}

impl Default for Mentions {
    fn default() -> Self {
        Mentions { enabled: false, max: 5, actions: Actions { warn: true, mute_minutes: 10, notify: true } }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Spam {
    pub enabled: bool,
    /// The same text this many times within a minute.
    pub repeats: i64,
    /// More than this many messages within ten seconds.
    pub burst: i64,
    pub actions: Actions,
}

impl Default for Spam {
    fn default() -> Self {
        Spam { enabled: false, repeats: 3, burst: 6, actions: Actions { warn: true, mute_minutes: 5, notify: true } }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Caps {
    pub enabled: bool,
    /// Only messages with at least this many letters count.
    pub min_letters: i64,
    /// Share of capital letters (percent) from which a message is shouting.
    pub percent: i64,
    pub actions: Actions,
}

impl Default for Caps {
    fn default() -> Self {
        Caps { enabled: false, min_letters: 12, percent: 70, actions: Actions { warn: true, mute_minutes: 0, notify: false } }
    }
}

/// Yönetim → Otomatik moderasyon. Off by default (karar 0048).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Automod {
    pub enabled: bool,
    pub profanity: Profanity,
    pub invites: Invites,
    pub links: Links,
    pub new_members: NewMembers,
    pub mentions: Mentions,
    pub spam: Spam,
    pub caps: Caps,
    /// Roles and channels the rules do not apply to.
    pub exempt_roles: Vec<i64>,
    pub exempt_channels: Vec<i64>,
    /// Where the server account writes a line for each action (None: nowhere).
    pub log_channel: Option<i64>,
}

// ------------------------------------------------------------------ welcome

/// An interest role newcomers (and anyone) may pick for themselves.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct InterestRole {
    pub role: i64,
    pub emoji: String,
    pub description: String,
}

/// Yönetim → Karşılama.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Welcome {
    /// Newcomers see the welcome steps in the app.
    pub enabled: bool,
    /// When it was turned on: only accounts made since then are greeted.
    pub enabled_at: Option<i64>,
    pub roles: Vec<InterestRole>,
    /// At most this many interest roles per person (0 = any number).
    pub max_roles: i64,
    /// The "introduce yourself" channel newcomers join.
    pub intro_channel: Option<i64>,
    /// "off" | "channel" | "dm"
    pub message_mode: String,
    pub message_channel: Option<i64>,
    /// `{kişi}`, `{sunucu}` and `{kanal}` are filled in.
    pub message: String,
}

impl Default for Welcome {
    fn default() -> Self {
        Welcome {
            enabled: false,
            enabled_at: None,
            roles: vec![],
            max_roles: 0,
            intro_channel: None,
            message_mode: "off".into(),
            message_channel: None,
            message: "Hoş geldin {kişi}! {sunucu} sunucusuna katıldığın için teşekkürler. {kanal} kanalında kendini tanıtabilirsin.".into(),
        }
    }
}

// ------------------------------------------------------------------ discovery

/// Yönetim → Keşif: listed in the central server directory.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Discovery {
    pub enabled: bool,
    pub category: String,
    pub languages: Vec<String>,
    pub tags: Vec<String>,
    /// Shown in the directory; empty: the brand's short description.
    pub description: String,
    /// The directory (another magnupd in directory mode).
    pub directory_url: String,
    /// What the last report to the directory said (shown in the panel).
    pub last_ok: Option<i64>,
    pub last_error: String,
    pub listed_since: Option<i64>,
}

impl Default for Discovery {
    fn default() -> Self {
        Discovery {
            enabled: false,
            category: "genel".into(),
            languages: vec!["tr".into()],
            tags: vec![],
            description: String::new(),
            directory_url: DEFAULT_DIRECTORY.into(),
            last_ok: None,
            last_error: String::new(),
            listed_since: None,
        }
    }
}

pub const DEFAULT_DIRECTORY: &str = "https://chat.magnup.com";

/// Directory categories: (key, translation key of the name).
pub const CATEGORIES: &[(&str, &str)] = &[
    ("genel", "directory.category.genel"),
    ("oyun", "directory.category.oyun"),
    ("teknoloji", "directory.category.teknoloji"),
    ("muzik", "directory.category.muzik"),
    ("egitim", "directory.category.egitim"),
    ("bilim", "directory.category.bilim"),
    ("sanat", "directory.category.sanat"),
    ("film", "directory.category.film"),
    ("kitap", "directory.category.kitap"),
    ("anime", "directory.category.anime"),
    ("spor", "directory.category.spor"),
    ("yerel", "directory.category.yerel"),
    ("topluluk", "directory.category.topluluk"),
    ("diger", "directory.category.diger"),
];

/// Languages a listing may name: (ISO code, translation key of the name).
pub const LANGUAGES: &[(&str, &str)] = &[
    ("tr", "directory.language.tr"),
    ("en", "directory.language.en"),
    ("de", "directory.language.de"),
    ("az", "directory.language.az"),
    ("ku", "directory.language.ku"),
    ("ar", "directory.language.ar"),
    ("ru", "directory.language.ru"),
    ("fr", "directory.language.fr"),
    ("es", "directory.language.es"),
    ("nl", "directory.language.nl"),
];

// ------------------------------------------------------------------ storage

pub fn load(c: &Connection) -> Community {
    let _ = crate::settings::ensure_table(c);
    let raw: Option<String> = c.query_row("SELECT value FROM settings WHERE key = 'community'", [], |r| r.get(0)).optional().ok().flatten();
    raw.and_then(|r| serde_json::from_str(&r).ok()).unwrap_or_default()
}

pub fn save(c: &Connection, s: &Community) -> rusqlite::Result<()> {
    crate::settings::ensure_table(c)?;
    c.execute(
        "INSERT INTO settings (key, value) VALUES ('community', ?1) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![serde_json::to_string(s).unwrap_or_default()],
    )?;
    Ok(())
}

/// Roles that may not be handed out by themselves (interest roles, rewards): anything
/// with moderation or administration rights.
pub const POWERFUL: u64 = crate::perms::ADMIN
    | crate::perms::MANAGE_MESSAGES
    | crate::perms::MANAGE_ROLES
    | crate::perms::MANAGE_SERVER
    | crate::perms::MANAGE_CHANNEL
    | crate::perms::KICK
    | crate::perms::BAN
    | crate::perms::MUTE
    | crate::perms::AUDIT
    | crate::perms::REPORTS
    | crate::perms::VOICE_MODERATE
    | crate::perms::MANAGE_EVENTS
    | crate::perms::MANAGE_GAMES;

/// Drops a role id from the settings that list roles (interest roles, automod exemptions):
/// on delete, and for a new role in case its id was used by a deleted one before.
pub fn forget_role(c: &Connection, role: i64) -> rusqlite::Result<()> {
    let mut cm = load(c);
    let before = (cm.welcome.roles.len(), cm.automod.exempt_roles.len());
    cm.welcome.roles.retain(|r| r.role != role);
    cm.automod.exempt_roles.retain(|r| *r != role);
    if (cm.welcome.roles.len(), cm.automod.exempt_roles.len()) != before {
        save(c, &cm)?;
    }
    Ok(())
}

/// Interest role ids (they do not exempt anyone from the rules gate).
pub fn interest_roles(c: &Connection) -> Vec<i64> {
    load(c).welcome.roles.iter().map(|r| r.role).collect()
}

// ------------------------------------------------------------------ routes and jobs

/// The directory's HTTP side and the proof every server shows while registering.
pub fn routes() -> axum::Router<std::sync::Arc<crate::App>> {
    use axum::routing::{get, post};
    axum::Router::new()
        .route("/api/directory", get(directory::list).options(directory::preflight))
        .route("/api/directory/challenge", post(directory::challenge))
        .route("/api/directory/announce", post(directory::announce))
        .route("/api/directory/heartbeat", post(directory::heartbeat))
        .route("/api/directory/remove", post(directory::remove))
        .route("/api/directory/report", post(directory::report).options(directory::preflight))
        .route("/api/directory-proof", get(directory::proof))
        .merge(catalog::routes())
}

/// From the minute jobs: role rewards every ten minutes, the directory hourly, and the
/// auto-moderation log kept as long as the audit log.
pub fn tick(app: &std::sync::Arc<crate::App>, minute: u64) {
    if minute % 10 == 5 {
        if let Err(e) = crate::api::community_api::rewards_apply(app, None) {
            tracing::warn!("rol ödülleri: {}", e.msg);
        }
    }
    if minute % 60 == 7 {
        let days = app.settings().audit_days.max(1);
        let _ = app.db.lock().unwrap().execute("DELETE FROM automod_log WHERE ts < ?1", [crate::util::now_ms() - days * 86_400_000]);
    }
    directory::tick(app, minute);
}

// ------------------------------------------------------------------ text matching

/// Lower case for matching: Turkish letters folded to ASCII, look-alike digits and
/// symbols turned into the letters they stand for (`s1kt1r`, `@mk`, `$`), everything else
/// a space.
pub fn fold_leet(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        let m = match ch {
            'ı' | 'İ' | 'I' | 'i' | 'î' | 'Î' | 'ì' | 'í' | '1' | '!' | '|' => 'i',
            'ş' | 'Ş' | 's' | 'S' | '$' | '5' => 's',
            'ğ' | 'Ğ' | 'g' | 'G' | '9' => 'g',
            'ü' | 'Ü' | 'û' | 'ù' | 'ú' => 'u',
            'ö' | 'Ö' | 'ò' | 'ó' | '0' => 'o',
            'ç' | 'Ç' => 'c',
            'â' | 'Â' | 'à' | 'á' | '@' | '4' => 'a',
            '3' | '€' | 'é' | 'è' | 'ê' => 'e',
            '7' => 't',
            '8' => 'b',
            c if c.is_ascii_alphabetic() => c.to_ascii_lowercase(),
            c if c.is_alphabetic() => c.to_lowercase().next().unwrap_or(' '),
            '*' | '.' | '-' | '_' | '+' | '~' | '\'' | '`' | '^' => '\u{1}',
            _ => ' ',
        };
        out.push(m);
    }
    out
}

/// Same letters in a row become one (`siiiiktir` → `siktir`, `yarrak` → `yarak`).
fn squeeze(word: &str) -> String {
    let mut out = String::with_capacity(word.len());
    let mut last = None;
    for c in word.chars() {
        if Some(c) != last {
            out.push(c);
        }
        last = Some(c);
    }
    out
}

/// The words of a message as the filter sees them. Letters split by dots, dashes or
/// spaces one by one (`s.i.k.t.i.r`, `a m k`) are joined into one word.
pub fn words(text: &str) -> Vec<String> {
    let folded = fold_leet(text);
    // Inside a word, separators like `.` and `*` are dropped (`or*spu` stays one word);
    // between words they act as spaces.
    let mut raw: Vec<String> = Vec::new();
    for part in folded.split(' ') {
        let pieces: Vec<&str> = part.split('\u{1}').filter(|x| !x.is_empty()).collect();
        if pieces.len() > 1 && pieces.iter().all(|x| x.chars().count() == 1) {
            raw.push(pieces.concat());
        } else if pieces.len() > 1 {
            raw.push(pieces.concat());
            for x in &pieces {
                raw.push((*x).to_string());
            }
        } else if let Some(x) = pieces.first() {
            raw.push((*x).to_string());
        }
    }
    // Single letters in a row: "s i k t i r".
    let mut out = Vec::new();
    let mut run = String::new();
    for w in raw {
        if w.chars().count() == 1 {
            run.push_str(&w);
            continue;
        }
        if run.chars().count() >= 3 {
            out.push(squeeze(&run));
        }
        run.clear();
        out.push(squeeze(&w));
    }
    if run.chars().count() >= 3 {
        out.push(squeeze(&run));
    }
    out
}

/// The built-in list. `x*` matches words starting with `x`. Short words that are also
/// ordinary words once folded (`göt`/got, `piç`/pic, `sik`/sık) are left out on purpose.
pub const BUILTIN_WORDS: &[&str] = &[
    "amk", "amq", "aq", "aminakoy*", "aminako", "amcik*", "amcig*", "siktir*", "sikerim*", "sikeyim*", "sikik", "sikim", "yarak*", "yarrak*",
    "dalyarak*", "orospu*", "orosbu*", "kahpe*", "pezevenk*", "pezo", "gavat*", "ibne*", "pust", "pustu", "pustlar*", "yavsak*", "serefsiz*",
    "gotveren*", "anani*sik*", "ananisik*", "fuck*", "motherfuck*", "shit", "bitch*", "asshole*", "cunt*", "dick*head",
];

/// A list entry, folded like messages: (pattern, prefix match). A `*` inside the entry
/// separates parts that must come in order within one word.
fn pattern(entry: &str) -> Option<(String, bool)> {
    let e = entry.trim();
    let prefix = e.ends_with('*');
    let parts: Vec<String> = e.trim_end_matches('*').split('*').map(|p| squeeze(&fold_leet(p).chars().filter(|c| c.is_alphanumeric()).collect::<String>())).collect();
    let w = parts.join("*");
    (!w.replace('*', "").is_empty()).then_some((w, prefix))
}

fn word_matches(word: &str, pat: &str, prefix: bool) -> bool {
    if pat.contains('*') {
        // Parts in order, the first at the start.
        let mut rest = word;
        for (i, part) in pat.split('*').filter(|p| !p.is_empty()).enumerate() {
            match rest.find(part) {
                Some(0) => rest = &rest[part.len()..],
                Some(pos) if i > 0 => rest = &rest[pos + part.len()..],
                _ => return false,
            }
        }
        return true;
    }
    if prefix {
        word.starts_with(pat)
    } else {
        word == pat
    }
}

/// The first blocked word in `text`, as written in the list.
pub fn find_profanity(text: &str, rule: &Profanity) -> Option<String> {
    let ws = words(text);
    if ws.is_empty() {
        return None;
    }
    let allow: Vec<String> = rule.allow.iter().filter_map(|a| pattern(a).map(|p| p.0)).collect();
    let list: Vec<&str> = rule.builtin.then_some(BUILTIN_WORDS).into_iter().flatten().copied().chain(rule.words.iter().map(String::as_str)).collect();
    for entry in list {
        let Some((pat, prefix)) = pattern(entry) else { continue };
        for w in &ws {
            if allow.iter().any(|a| a == w) {
                continue;
            }
            if word_matches(w, &pat, prefix) {
                return Some(entry.trim().to_string());
            }
        }
    }
    None
}

/// Web addresses in a message: (host, whole link).
pub fn links(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for raw in text.split(|c: char| c.is_whitespace() || c == '<' || c == '>' || c == '(' || c == ')') {
        let t = raw.trim_matches(|c: char| matches!(c, '"' | '\'' | ',' | '.' | ';' | '!' | '?' | '“' | '”'));
        let lower = t.to_lowercase();
        let rest = if let Some(r) = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://")) {
            r
        } else if lower.starts_with("www.") || looks_like_bare_link(&lower) {
            lower.as_str()
        } else {
            continue;
        };
        let host = rest.split(['/', '?', '#']).next().unwrap_or("").split('@').next_back().unwrap_or("").to_string();
        let host = host.trim_start_matches("www.").to_string();
        if host.contains('.') && host.len() > 3 {
            out.push((host, lower.clone()));
        }
    }
    out
}

/// `discord.gg/abc`, `t.me/kanal`: no scheme, but a known short-link host and a path.
fn looks_like_bare_link(s: &str) -> bool {
    const SHORT: &[&str] = &["discord.gg/", "discord.com/invite/", "discordapp.com/invite/", "t.me/", "chat.whatsapp.com/", "bit.ly/", "invite.gg/", "guilded.gg/"];
    SHORT.iter().any(|x| s.starts_with(x))
}

/// Is `host` (or a parent of it) in `list`?
pub fn host_in(host: &str, list: &[String]) -> bool {
    list.iter().map(|h| h.trim().trim_start_matches("www.").to_lowercase()).filter(|h| !h.is_empty()).any(|h| host == h || host.ends_with(&format!(".{h}")))
}

/// An invitation to another community: Discord, Telegram, WhatsApp groups, Guilded, or
/// another Magnup server's `/invite/…` page.
pub fn find_invite(text: &str, own_host: &str, allow: &[String]) -> Option<String> {
    for (host, link) in links(text) {
        if host == own_host || host_in(&host, allow) {
            continue;
        }
        let path = link.split_once(&host).map(|x| x.1).unwrap_or("");
        let invite = matches!(host.as_str(), "discord.gg" | "invite.gg" | "guilded.gg" | "chat.whatsapp.com")
            || (matches!(host.as_str(), "discord.com" | "discordapp.com") && path.starts_with("/invite"))
            || (host == "t.me" && path.len() > 1)
            || path.starts_with("/invite/");
        if invite {
            return Some(link);
        }
    }
    None
}

/// Capital letters among the letters, in percent, and the number of letters.
pub fn caps_share(text: &str) -> (i64, i64) {
    let mut letters = 0i64;
    let mut upper = 0i64;
    for c in text.chars().filter(|c| c.is_alphabetic()) {
        letters += 1;
        if c.is_uppercase() {
            upper += 1;
        }
    }
    (if letters == 0 { 0 } else { upper * 100 / letters }, letters)
}

/// People a message mentions (`@ad`), and whether it calls everyone (`@herkes`, `@everyone`).
pub fn mention_count(text: &str) -> (usize, bool) {
    let mut names = std::collections::HashSet::new();
    let mut all = false;
    for w in text.split(|c: char| c.is_whitespace()) {
        if let Some(n) = w.strip_prefix('@') {
            let n: String = n.chars().take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.')).collect::<String>().trim_end_matches('.').to_lowercase();
            if n.is_empty() {
                continue;
            }
            if matches!(n.as_str(), "herkes" | "everyone" | "here" | "burada") {
                all = true;
            } else {
                names.insert(n);
            }
        }
    }
    (names.len(), all)
}

/// The text for comparing repeats: folded, spaces squeezed.
pub fn repeat_key(text: &str) -> String {
    fold_leet(text).split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule() -> Profanity {
        Profanity { enabled: true, ..Default::default() }
    }

    #[test]
    fn profanity_catches_letter_tricks() {
        let r = rule();
        for bad in ["amk", "AMK ya", "s1kt1r git", "s.i.k.t.i.r", "s i k t i r", "siiiiiktir", "0r0spu", "orospunun", "o.r.o.s.p.u", "yarrrrak", "Ş€REFSİZ", "@mk", "a m k"] {
            assert!(find_profanity(bad, &r).is_some(), "{bad} should be caught");
        }
    }

    #[test]
    fn profanity_leaves_ordinary_words() {
        let r = rule();
        for ok in ["sıkıntı yok", "sikke koleksiyonu", "got it", "Amasya'ya gidiyorum", "kaşar peyniri", "yarın görüşürüz", "piknik", "amaç bu", "ambulans", "şerefe", "sıkı çalış", "Siirt", "dama oynayalım", "trafik sıkıştı", "elimi sıktım", "Amina geldi"] {
            assert!(find_profanity(ok, &r).is_none(), "{ok} should pass, got {:?}", find_profanity(ok, &r));
        }
    }

    #[test]
    fn server_words_and_allow_list() {
        let r = Profanity { enabled: true, builtin: false, words: vec!["muz*".into(), "elma".into()], allow: vec!["muzik".into()], ..Default::default() };
        assert!(find_profanity("muzlar geldi", &r).is_some());
        assert!(find_profanity("ELMA", &r).is_some());
        assert!(find_profanity("elmalı turta", &r).is_none());
        assert!(find_profanity("müzik dinle", &r).is_none());
        assert!(find_profanity("amk", &r).is_none());
    }

    #[test]
    fn invites_and_links() {
        assert!(find_invite("gel discord.gg/abc", "chat.ornek.com", &[]).is_some());
        assert!(find_invite("https://discord.com/invite/xyz", "chat.ornek.com", &[]).is_some());
        assert!(find_invite("https://t.me/kanalim", "chat.ornek.com", &[]).is_some());
        assert!(find_invite("https://baska.com/invite/K0D", "chat.ornek.com", &[]).is_some());
        assert!(find_invite("https://chat.ornek.com/invite/K0D", "chat.ornek.com", &[]).is_none());
        assert!(find_invite("https://discord.com/channels/1", "chat.ornek.com", &[]).is_none());
        assert!(find_invite("https://dost.com/invite/a", "x.com", &["dost.com".into()]).is_none());
        assert_eq!(links("bak: https://www.Ornek.com/a?b, ve www.iki.org.").len(), 2);
        assert!(links("3.5 puan aldı").is_empty());
        assert!(host_in("a.b.com", &["b.com".into()]));
        assert!(!host_in("ab.com", &["b.com".into()]));
    }

    #[test]
    fn caps_mentions_repeats() {
        assert_eq!(caps_share("NEDEN BÖYLE OLDU").0, 100);
        assert!(caps_share("Merhaba Dünya").0 < 30);
        assert_eq!(mention_count("@ece @Ece @kerem @herkes selam"), (2, true));
        assert_eq!(repeat_key("  Selam   ARKADAŞLAR "), "selam arkadaslar");
    }
}
