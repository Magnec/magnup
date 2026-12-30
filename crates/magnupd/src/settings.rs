//! Settings chosen on the setup screen and in the admin panel, kept in the database.
//! `magnupd.toml` only holds how the process starts (ports, data folder).

use crate::config::{Config, SmtpConfig};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    /// The setup screen was completed (an owner exists).
    pub setup_done: bool,
    pub name: String,
    /// "invite" | "open" | "closed"
    pub registration: String,
    pub default_channels: Vec<String>,
    /// The chat address, e.g. "chat.magnup.com". None until chosen.
    pub domain: Option<String>,
    /// For Let's Encrypt notices.
    pub acme_email: String,
    pub mail: MailSettings,
    /// Who may open new channels and voice rooms: "everyone" | "moderators".
    pub channel_create: String,
    /// Before writing (karar 0039): "none" | "rules" (accept the rules) | "age" (be a member
    /// for `verify_minutes`) | "both".
    pub verification: String,
    pub verify_minutes: i64,
    /// New accounts confirm their e-mail with a code. Off: they are in at once (karar 0041).
    #[serde(default = "yes")]
    pub email_verify: bool,
    /// Radio stations everyone can listen to in the app (karar 0043).
    pub radio: Vec<Station>,
    /// Server rules shown to newcomers; required reading when `verification` asks for it.
    pub rules: String,
    /// People with the Yönetici permission must turn on two-step login.
    pub require_2fa_admins: bool,
    /// Days to keep the audit log.
    pub audit_days: i64,
    /// Web apps on other addresses that may use this server (karar 0039). The server's own
    /// address is always allowed; desktop and phone apps send no origin and are not affected.
    pub web_origins: Vec<String>,
    /// Where FCM wake-ups go (karar 0040). Empty: no FCM (UnifiedPush still works).
    #[serde(default = "default_push_gateway")]
    pub push_gateway: String,
    /// Keep profile pictures for Magnup users on IRC networks (karar 0043): anyone may
    /// upload one, it is shared on IRC only as a short id. On for chat.magnup.com.
    #[serde(default)]
    pub irc_avatars: bool,
    /// IRC pictures not uploaded again for this many days are removed (4.1).
    #[serde(default = "default_irc_avatar_days")]
    pub irc_avatar_days: u32,
    /// Games (karar 0044).
    #[serde(default)]
    pub games: GameSettings,
    /// The server's identity: logo, banner, colour, texts (karar 0046).
    #[serde(default)]
    pub brand: Brand,
    /// Database backups made from the panel or on a schedule (karar 0046).
    #[serde(default)]
    pub backups: BackupSettings,
    /// Message retention and passkeys (karar 0048 §G).
    #[serde(default)]
    pub privacy: PrivacySettings,
    /// People without an account (5.2, karar 0064).
    #[serde(default)]
    pub guests: GuestSettings,
}

/// Yönetim → Misafirler. Everything a guest may do is a mask of `crate::guests` (WRITE, …);
/// what a link allows is cut down to these.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct GuestSettings {
    pub enabled: bool,
    /// The three ways in.
    pub invites: bool,
    pub links: bool,
    pub open: bool,
    /// What people called in (invitation, link) may do, and those who came by the button.
    pub called: u32,
    pub open_can: u32,
    /// Built-in games people called in may not play.
    pub games_off: Vec<String>,
    /// The channels and games of the button. None of either: the button is not shown.
    pub open_channels: Vec<i64>,
    pub open_games: Vec<String>,
    /// Channels every guest with READ reads along (5.4): announcements, say.
    pub read_channels: Vec<i64>,
    /// Someone inside lets them in (channels; never at a game table).
    pub approve: bool,
    /// The longest a link lives and the most people it lets in.
    pub hours: i64,
    pub uses: i64,
    /// By the button: at once, new ones an hour from one address, seconds between messages.
    pub open_max: i64,
    pub per_address: i64,
    pub open_slow: i64,
    /// Roles whose members may call guests in, besides administrators.
    pub roles: Vec<i64>,
}

impl Default for GuestSettings {
    fn default() -> Self {
        use crate::guests as g;
        GuestSettings {
            enabled: false,
            invites: true,
            links: true,
            open: false,
            called: g::level(1, false),
            open_can: g::level(1, true),
            games_off: Vec::new(),
            open_channels: Vec::new(),
            open_games: Vec::new(),
            read_channels: Vec::new(),
            approve: true,
            hours: 24,
            uses: 20,
            open_max: 50,
            per_address: 5,
            open_slow: 10,
            roles: Vec::new(),
        }
    }
}

impl GuestSettings {
    /// Settings written before 5.4 by a server that never opened its door to guests start
    /// from today's level. Where guests are in use nothing opens by itself.
    fn renew(&mut self) {
        use crate::guests as g;
        let before = g::WRITE | g::VOICE | g::PLAY | g::WATCH;
        if !self.enabled && self.called == before | g::SPEAK | g::VIDEO | g::LINKS && self.open_can == before {
            self.called = g::level(1, false);
            self.open_can = g::level(1, true);
        }
    }

    /// Is the "come in as a guest" button there?
    pub fn button(&self) -> bool {
        use crate::guests as g;
        self.enabled && self.open && (!self.open_channels.is_empty() || (!self.open_games.is_empty() && self.open_can & (g::PLAY | g::WATCH) != 0))
    }
}

/// Yönetim → Saklama and the passkey details for the Android app.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PrivacySettings {
    /// Days messages are kept server-wide (30, 90, 365); 0 = forever (the default).
    /// Channels may override it; pinned messages are always kept.
    pub retention_days: i64,
    /// The server-wide value applies to private conversations too.
    pub retention_dms: bool,
    /// SHA-256 fingerprints (`AA:BB:…`) of the signing certificates of Android apps that
    /// may use passkeys for this server, besides the official Magnup app's.
    pub android_certs: Vec<String>,
    /// After a bulk delete (karar 0050 §L) a short system line says who deleted how many
    /// messages. Off: nothing is left in the channel; the audit log always records it.
    #[serde(default = "yes")]
    pub purge_notice: bool,
}

impl Default for PrivacySettings {
    fn default() -> Self {
        PrivacySettings { retention_days: 0, retention_dms: false, android_certs: Vec::new(), purge_notice: true }
    }
}

/// The retention choices offered (days; 0 = forever).
pub const RETENTION_DAYS: &[i64] = &[0, 30, 90, 365];

/// Yönetim → Yedekler: how many copies to keep and how often to make one.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct BackupSettings {
    /// The newest this many backups are kept; older ones are deleted.
    pub keep: u32,
    /// Hours between automatic backups; 0 = only by hand.
    pub every_hours: u32,
}

impl Default for BackupSettings {
    fn default() -> Self {
        BackupSettings { keep: 7, every_hours: 0 }
    }
}

/// Edited in Yönetim → Marka. Image fields hold file names under `<data>/brand/`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Brand {
    pub icon: Option<String>,
    pub banner: Option<String>,
    /// `#RRGGBB` or empty.
    pub color: String,
    /// One line, at most 160 characters.
    pub description: String,
    /// Shown on the login and invite screens, at most 600 characters.
    pub welcome: String,
}

impl Brand {
    pub fn color_ok(c: &str) -> bool {
        c.is_empty() || (c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|x| x.is_ascii_hexdigit()))
    }
}

/// How games run on this server; edited in Yönetim → Oyunlar.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GameSettings {
    /// Built-in or external game keys that are switched off.
    #[serde(default)]
    pub disabled: Vec<String>,
    /// Seconds per move, by game (tavla, okey, xox, rps, dice, pisti, batak, king);
    /// 0 = no limit. Games added later get their default when a stored map lacks them.
    #[serde(default = "default_move_time", deserialize_with = "move_time_with_defaults")]
    pub move_time: std::collections::BTreeMap<String, u32>,
    /// The chess clock new tables get unless they choose: "1+0", "3+2", "5+0", "10+0",
    /// "15+10" or "none".
    #[serde(default = "default_chess_clock")]
    pub chess_clock: String,
    /// Dama's clock (karar 0050 §C): the same choices as chess, "5+3" unless changed.
    #[serde(default = "default_dama_clock")]
    pub dama_clock: String,
    /// Computer players may fill empty seats (okey).
    #[serde(default = "yes")]
    pub bots: bool,
    /// Open tables one person may have at once.
    #[serde(default = "default_max_tables")]
    pub max_tables: u32,
    /// External games: "approve" (an admin approves each), "open" or "off".
    #[serde(default = "default_external")]
    pub external: String,
    /// Timeouts in a row after which a player counts as having resigned.
    #[serde(default = "default_timeouts")]
    pub max_timeouts: u32,
    /// Members (not only admins) may open tournaments (karar 0048 §E).
    #[serde(default)]
    pub tourney_members: bool,
    /// What new card tables get unless the one opening them chooses (karar 0048).
    #[serde(default)]
    pub cards: CardDefaults,
}

/// Yönetim → Oyunlar: the card games' defaults.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CardDefaults {
    /// Pişti: 2 or 4 players (4 = partners), played to 101 or 151.
    pub pisti_players: u32,
    pub pisti_target: u32,
    /// Batak: "ihaleli" or "koz", in partnerships or not, 4, 8 or 12 hands.
    pub batak_mode: String,
    pub batak_pairs: bool,
    pub batak_hands: u32,
}

impl Default for CardDefaults {
    fn default() -> Self {
        CardDefaults { pisti_players: 2, pisti_target: 101, batak_mode: "ihaleli".into(), batak_pairs: false, batak_hands: 8 }
    }
}

impl CardDefaults {
    /// Brings values from the panel within what the games accept.
    pub fn checked(mut self) -> Self {
        let d = CardDefaults::default();
        if ![2, 4].contains(&self.pisti_players) {
            self.pisti_players = d.pisti_players;
        }
        if ![101, 151].contains(&self.pisti_target) {
            self.pisti_target = d.pisti_target;
        }
        if !["ihaleli", "koz"].contains(&self.batak_mode.as_str()) {
            self.batak_mode = d.batak_mode;
        }
        if ![4, 8, 12].contains(&self.batak_hands) {
            self.batak_hands = d.batak_hands;
        }
        self
    }
}

fn move_time_with_defaults<'de, D: serde::Deserializer<'de>>(d: D) -> Result<std::collections::BTreeMap<String, u32>, D::Error> {
    let mut m: std::collections::BTreeMap<String, u32> = Deserialize::deserialize(d)?;
    for (k, v) in default_move_time() {
        m.entry(k).or_insert(v);
    }
    Ok(m)
}


impl GameSettings {
    /// Games played with a chess clock (karar 0050 §C: dama too).
    pub fn clock_of(&self, kind: &str) -> Option<&str> {
        match kind {
            "chess" => Some(&self.chess_clock),
            "dama" => Some(&self.dama_clock),
            _ => None,
        }
    }

    /// Seconds per move for a game; games added after the settings were saved get their
    /// default.
    pub fn move_time_of(&self, kind: &str) -> Option<u32> {
        if self.clock_of(kind).is_some() {
            return None;
        }
        self.move_time.get(kind).copied().or_else(|| default_move_time().get(kind).copied())
    }

    /// The settings with every game's move time filled in (for the panel).
    pub fn with_defaults(mut self) -> Self {
        for (k, v) in default_move_time() {
            self.move_time.entry(k).or_insert(v);
        }
        self
    }
}

fn default_move_time() -> std::collections::BTreeMap<String, u32> {
    [("tavla", 45), ("okey", 30), ("okey101", 45), ("xox", 20), ("rps", 20), ("dice", 20), ("pisti", 20), ("batak", 30), ("king", 30)].into_iter().map(|(k, v)| (k.to_string(), v)).collect()
}
fn default_chess_clock() -> String {
    "10+0".into()
}
fn default_dama_clock() -> String {
    "5+3".into()
}
fn default_max_tables() -> u32 {
    5
}
fn default_external() -> String {
    "approve".into()
}
fn default_timeouts() -> u32 {
    3
}

impl Default for GameSettings {
    fn default() -> Self {
        GameSettings {
            disabled: vec![],
            move_time: default_move_time(),
            chess_clock: default_chess_clock(),
            dama_clock: default_dama_clock(),
            bots: true,
            max_tables: default_max_tables(),
            external: default_external(),
            max_timeouts: default_timeouts(),
            tourney_members: false,
            cards: CardDefaults::default(),
        }
    }
}

/// The chess (and dama) clocks offered: (key, base seconds, increment seconds).
pub const CHESS_CLOCKS: &[(&str, i64, i64)] = &[("1+0", 60, 0), ("3+2", 180, 2), ("5+0", 300, 0), ("5+3", 300, 3), ("10+0", 600, 0), ("15+10", 900, 10), ("30+0", 1800, 0)];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct MailSettings {
    /// "none" | "direct" | "postfix" | "smtp"
    pub mode: String,
    /// "noreply@chat.magnup.com"; empty = noreply@<domain>
    pub from_addr: String,
    pub from_name: String,
    pub smtp: Option<SmtpConfig>,
    /// How the mails look (5.3, [`crate::letters::DESIGNS`]).
    pub design: String,
}

impl Default for MailSettings {
    fn default() -> Self {
        MailSettings { mode: "none".into(), from_addr: String::new(), from_name: "Magnup".into(), smtp: None, design: crate::letters::DESIGNS[0].into() }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            setup_done: false,
            name: "Magnup".into(),
            registration: "invite".into(),
            default_channels: vec!["#genel".into()],
            domain: None,
            acme_email: String::new(),
            mail: MailSettings::default(),
            channel_create: "everyone".into(),
            verification: "none".into(),
            verify_minutes: 10,
            email_verify: true,
            radio: Vec::new(),
            rules: String::new(),
            require_2fa_admins: false,
            audit_days: crate::audit::DEFAULT_DAYS,
            web_origins: vec!["https://app.magnup.com".into()],
            irc_avatars: false,
            irc_avatar_days: default_irc_avatar_days(),
            games: GameSettings::default(),
            brand: Brand::default(),
            backups: BackupSettings::default(),
            privacy: PrivacySettings::default(),
            guests: GuestSettings::default(),
            push_gateway: default_push_gateway(),
        }
    }
}

impl Settings {
    /// First start: take what an older `magnupd.toml` said.
    pub fn from_config(cfg: &Config, has_owner: bool) -> Settings {
        let mut s = Settings {
            setup_done: cfg.skip_setup || has_owner,
            name: cfg.name.clone(),
            registration: cfg.registration.clone(),
            default_channels: cfg.default_channels.clone(),
            ..Settings::default()
        };
        if cfg.tls.mode == "proxy" {
            s.domain = cfg.public_url.strip_prefix("https://").and_then(clean_domain);
        }
        if cfg.tls.mode == "acme" {
            s.domain = cfg.tls.domains.first().cloned();
            s.acme_email = cfg.tls.email.clone();
        }
        if let Some(smtp) = &cfg.smtp {
            s.mail.mode = "smtp".into();
            s.mail.smtp = Some(smtp.clone());
        }
        s
    }

    /// The names the certificate must cover.
    pub fn domains(&self) -> Vec<String> {
        self.domain.iter().cloned().collect()
    }

    pub fn from_address(&self) -> String {
        if !self.mail.from_addr.trim().is_empty() {
            return self.mail.from_addr.trim().to_string();
        }
        format!("noreply@{}", self.domain.clone().unwrap_or_else(|| "localhost".into()))
    }
}

pub fn ensure_table(c: &Connection) -> rusqlite::Result<()> {
    c.execute_batch("CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)")
}

pub fn load(c: &Connection) -> rusqlite::Result<Option<Settings>> {
    ensure_table(c)?;
    let raw: Option<String> =
        c.query_row("SELECT value FROM settings WHERE key = 'server'", [], |r| r.get(0)).optional()?;
    let mut st: Option<Settings> = raw.and_then(|r| serde_json::from_str(&r).ok());
    if let Some(s) = &mut st {
        s.guests.renew();
    }
    Ok(st)
}

pub fn save(c: &Connection, s: &Settings) -> rusqlite::Result<()> {
    ensure_table(c)?;
    c.execute(
        "INSERT INTO settings (key, value) VALUES ('server', ?1) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![serde_json::to_string(s).unwrap_or_default()],
    )?;
    Ok(())
}

/// A domain name as typed: lower case, no scheme, no path, no trailing dot.
pub fn clean_domain(input: &str) -> Option<String> {
    let s = input.trim().trim_start_matches("https://").trim_start_matches("http://");
    let s = s.split('/').next().unwrap_or("").trim_end_matches('.').to_lowercase();
    let ok = s.len() <= 253
        && s.contains('.')
        && s.split('.').all(|p| !p.is_empty() && p.len() <= 63 && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') && !p.starts_with('-'));
    ok.then_some(s)
}

fn default_irc_avatar_days() -> u32 {
    90
}

fn default_push_gateway() -> String {
    "https://push.magnup.com".into()
}

/// A live stream: its name, the stream address, and optionally where "now playing" is
/// read (an AzuraCast API address; guessed from AzuraCast stream addresses).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Station {
    pub id: String,
    pub name: String,
    pub url: String,
    pub info: String,
}

fn yes() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domains_are_cleaned() {
        assert_eq!(clean_domain(" https://Chat.Magnup.com/ ").as_deref(), Some("chat.magnup.com"));
        assert_eq!(clean_domain("magnup"), None);
        assert_eq!(clean_domain("a..b"), None);
        assert_eq!(clean_domain("-a.com"), None);
    }

    #[test]
    fn roundtrip() {
        let c = Connection::open_in_memory().unwrap();
        assert!(load(&c).unwrap().is_none());
        let s = Settings {
            domain: Some("chat.example.com".into()),
            ..Default::default()
        };
        save(&c, &s).unwrap();
        let back = load(&c).unwrap().unwrap();
        assert_eq!(back, s);
        assert_eq!(back.domains(), vec!["chat.example.com".to_string()]);
        assert_eq!(back.from_address(), "noreply@chat.example.com");
    }
}
