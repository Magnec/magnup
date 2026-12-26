//! Server configuration (`/etc/magnupd/magnupd.toml`).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Shown to clients.
    pub name: String,
    /// Public address, e.g. "https://chat.magnup.com". Used for media URLs.
    pub public_url: String,
    pub data_dir: PathBuf,
    /// "invite" | "open" | "closed"
    pub registration: String,
    /// Channels every new account joins (created on first use).
    pub default_channels: Vec<String>,
    pub http: HttpConfig,
    pub tls: TlsConfig,
    pub smtp: Option<SmtpConfig>,
    pub limits: Limits,
    pub voice: VoiceConfig,
    /// Development and tests: no setup screen; the first account becomes the owner.
    pub skip_setup: bool,
    /// The web app (karar 0039): a folder with the Flutter web build, served at `/`.
    /// Empty: `/usr/share/magnupd/web` if it exists.
    #[serde(default)]
    pub web_dir: String,
    /// Server discovery (karar 0048): this server keeps the central list of public servers.
    #[serde(default)]
    pub directory: DirectoryConfig,
    /// Store bots and Lua scripts (karar 0048 §F).
    #[serde(default)]
    pub bots: BotsConfig,
    /// Where users can get this server's source code (AGPL-3.0 §13, karar 0049). Shown by the
    /// dashboard, the web app and the apps. **Running a modified magnupd? Point this at your
    /// modified source.**
    #[serde(default = "default_source_url")]
    pub source_url: String,
    /// The support centre (5.0, karar 0062, docs/OMNICHANNEL.md).
    #[serde(default)]
    pub support: SupportConfig,
    /// Bridges to other networks (5.0, karar 0062, docs/KOPRULER.md).
    #[serde(default)]
    pub bridges: BridgesConfig,
}

/// `[bridges]`: none unless the server's owner names them. They are run by magnup-omni
/// (`[support] omni_listen`, `omni_token`).
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct BridgesConfig {
    /// Any of `telegram`, `matrix`, `slack`, `discord`, `whatsapp`. WhatsApp allows no bridge:
    /// numbers can be banned; each person confirms that before connecting.
    pub networks: Vec<String>,
    /// From https://my.telegram.org: Telegram needs them of every app.
    pub telegram_api_id: i64,
    pub telegram_api_hash: String,
    /// How much history is brought when an account is connected.
    pub history_days: i64,
}

impl Default for BridgesConfig {
    fn default() -> Self {
        BridgesConfig { networks: vec![], telegram_api_id: 0, telegram_api_hash: String::new(), history_days: 7 }
    }
}

impl BridgesConfig {
    pub fn on(&self) -> bool {
        !self.networks.is_empty()
    }
}

/// `[support]`: off unless the server's owner turns it on.
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct SupportConfig {
    pub enabled: bool,
    /// Who may open a workspace: "admins" (people with the Admin permission and the owner)
    /// or "everyone" (any verified account; the official server).
    pub create: String,
    /// With `create = "everyone"`: the most workspaces one account may own.
    pub max_owned: i64,
    /// The internal API for magnup-omni (src/omni.rs): its own listener, empty = off.
    /// A loopback address unless `omni_remote`.
    pub omni_listen: String,
    pub omni_token: String,
    pub omni_remote: bool,
    /// May workspaces connect an assistant (an OpenAI-compatible service, with a key of their
    /// own)? Off here: nobody can.
    pub ai: bool,
    /// Addresses inside the network workspaces may use for it, as written in their settings: a
    /// model on this machine, e.g. `["http://127.0.0.1:11434/v1"]`. Others must be public https.
    pub ai_private_urls: Vec<String>,
    /// What every workspace may use unless the owner gives it another number in the panel
    /// (0: no limit).
    pub quota: SupportQuota,
}

/// `[support.quota]`
#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct SupportQuota {
    /// People who answer (viewers are not counted).
    pub agents: i64,
    pub inboxes: i64,
    /// Customers' and agents' files, in MB.
    pub files_mb: i64,
    /// New conversations a month. Going over stops nothing (customers are not turned away):
    /// the panel and the workspace's admins see it.
    pub conversations: i64,
    pub ai_calls: i64,
}

impl Default for SupportQuota {
    fn default() -> Self {
        SupportQuota { agents: 0, inboxes: 0, files_mb: 5120, conversations: 0, ai_calls: 0 }
    }
}

impl Default for SupportConfig {
    fn default() -> Self {
        SupportConfig { enabled: false, create: "admins".into(), max_owned: 3, omni_listen: String::new(), omni_token: String::new(), omni_remote: false, ai: true, ai_private_urls: vec![], quota: SupportQuota::default() }
    }
}

pub const DEFAULT_SOURCE_URL: &str = "https://github.com/Magnec/magnup";

fn default_source_url() -> String {
    DEFAULT_SOURCE_URL.into()
}

/// `[bots]`
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct BotsConfig {
    /// Development and tests: feeds, scripts, the radio's now-playing fetch, the directory
    /// sync and UnifiedPush targets may reach addresses on the local network.
    pub allow_private_hosts: bool,
}

/// `[directory]`: only chat.magnup.com (or another central list) turns this on.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct DirectoryConfig {
    /// Serve `/api/directory` and accept registrations.
    pub enabled: bool,
    /// Development and tests: read listed servers over plain HTTP.
    pub allow_http: bool,
    /// Development and tests: list this server even without HTTPS.
    pub listing_allow_http: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct HttpConfig {
    /// `tls.mode = "none"`: where the plain HTTP server listens (development, reverse proxy).
    /// `tls.mode = "acme"` (old configs): the HTTPS address.
    pub listen: String,
    /// Old configs: plain-HTTP listener that redirects to HTTPS.
    pub redirect_listen: Option<String>,
    /// `tls.mode = "auto"`: HTTPS address once a domain is set.
    pub https_listen: String,
    /// `tls.mode = "auto"`: HTTP address (setup screen before a domain is set, then redirect).
    pub http_listen: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct TlsConfig {
    /// "auto" (setup screen on HTTP, then Let's Encrypt for the domain chosen there) |
    /// "proxy" (behind Caddy/nginx: plain HTTP on `http.listen`, public address https://<domain>) |
    /// "acme" (old configs: Let's Encrypt for `domains`) | "none" (development).
    pub mode: String,
    pub domains: Vec<String>,
    pub email: String,
    /// Use Let's Encrypt's staging environment (for testing the setup).
    pub staging: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct SmtpConfig {
    pub host: String,
    #[serde(default = "default_smtp_port")]
    pub port: u16,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    /// "Magnup <noreply@magnup.com>"
    pub from: String,
    /// "starttls" | "tls" | "none"
    #[serde(default = "default_security")]
    pub security: String,
}

fn default_smtp_port() -> u16 {
    587
}
fn default_security() -> String {
    "starttls".into()
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Limits {
    pub max_upload_mb: u64,
    pub user_quota_mb: u64,
    pub requests_per_second: u32,
    pub burst: u32,
    pub messages_per_second: u32,
    pub connections_per_user: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct VoiceConfig {
    pub enabled: bool,
    /// UDP port of the SFU (one port for all media).
    pub udp_port: u16,
    /// Public IP announced in ICE candidates; empty = detect from the local address.
    pub public_ip: String,
    /// Embedded TURN server port (UDP); 0 disables TURN.
    pub turn_port: u16,
    /// Also accept media over TCP on `udp_port` (ICE-TCP), for networks that block UDP.
    #[serde(default = "yes")]
    pub tcp: bool,
    /// How long a one-to-one call rings before it counts as missed (45 s since 4.0: a
    /// phone woken by a call notification needs time to connect).
    #[serde(default = "ring_seconds")]
    pub ring_seconds: u64,
    /// How long a participant whose connection dropped keeps its place (and a call stays
    /// up) for the same session to come back with `voice.resume` (4.0, karar 0053).
    #[serde(default = "resume_seconds")]
    pub resume_seconds: u64,
    /// TURN over TLS on a port of its own (4.2), for servers behind a proxy that holds 443
    /// (with `tls.mode = "auto"` magnupd already answers TURN over TLS on its HTTPS port).
    /// 0: off. Needs the certificate of the server's domain as PEM files.
    #[serde(default)]
    pub turn_tls_port: u16,
    #[serde(default)]
    pub turn_tls_cert: String,
    #[serde(default)]
    pub turn_tls_key: String,
    /// Redundant audio (RED, RFC 2198; 4.2.1): every audio packet also carries the one
    /// before it, so a single lost packet is not heard. On by default.
    #[serde(default = "yes")]
    pub red: bool,
}

fn resume_seconds() -> u64 {
    30
}

fn ring_seconds() -> u64 {
    45
}

fn yes() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Config {
            name: "Magnup".into(),
            public_url: "http://127.0.0.1:8080".into(),
            data_dir: PathBuf::from("./magnupd-data"),
            registration: "invite".into(),
            default_channels: vec!["#genel".into()],
            http: HttpConfig::default(),
            tls: TlsConfig::default(),
            smtp: None,
            limits: Limits::default(),
            voice: VoiceConfig::default(),
            skip_setup: false,
            web_dir: String::new(),
            directory: DirectoryConfig::default(),
            bots: BotsConfig::default(),
            source_url: default_source_url(),
            support: SupportConfig::default(),
            bridges: BridgesConfig::default(),
        }
    }
}

impl Default for HttpConfig {
    fn default() -> Self {
        HttpConfig {
            listen: "127.0.0.1:8080".into(),
            redirect_listen: None,
            https_listen: "0.0.0.0:443".into(),
            http_listen: "0.0.0.0:80".into(),
        }
    }
}

impl Default for TlsConfig {
    fn default() -> Self {
        TlsConfig { mode: "none".into(), domains: vec![], email: String::new(), staging: false }
    }
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_upload_mb: 25,
            user_quota_mb: 1024,
            requests_per_second: 20,
            burst: 40,
            messages_per_second: 5,
            connections_per_user: 10,
        }
    }
}

impl Default for VoiceConfig {
    fn default() -> Self {
        VoiceConfig {
            enabled: true,
            udp_port: 50000,
            public_ip: String::new(),
            turn_port: 3478,
            tcp: true,
            ring_seconds: 45,
            resume_seconds: 30,
            turn_tls_port: 0,
            turn_tls_cert: String::new(),
            turn_tls_key: String::new(),
            red: true,
        }
    }
}

impl Config {
    pub fn load(path: &std::path::Path) -> Result<Config, String> {
        let raw = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        toml::from_str(&raw).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn max_upload_bytes(&self) -> u64 {
        self.limits.max_upload_mb * 1024 * 1024
    }

    pub fn public_url(&self) -> String {
        self.public_url.trim_end_matches('/').to_string()
    }
}

/// The file written by the installer and `magnupd init`. Everything else (server name,
/// domain, e-mail, registration) is chosen on the setup screen and kept in the database.
pub const EXAMPLE: &str = r##"# Magnup sunucusu — başlangıç ayarları.
# Sunucu adı, alan adı, e-posta ve kayıt kuralları kurulum ekranından/yönetim panelinden
# değiştirilir ve veritabanında tutulur; burayı düzenlemeniz gerekmez.
data_dir = "/var/lib/magnupd"

[http]
http_listen = "0.0.0.0:80"
https_listen = "0.0.0.0:443"

[tls]
mode = "auto"

[voice]
enabled = true
# Ses ve görüntü: UDP, kapalı ağlar için aynı portta TCP de.
udp_port = 50000
tcp = true
# Yerleşik TURN (UDP ve TCP); 0 kapatır.
turn_port = 3478
# TURN'ün TLS hâli (4.2): tls.mode = "auto" iken HTTPS portunda (443) kendiliğinden açıktır.
# Caddy/nginx 443'ü tutuyorsa ayrı bir port ve alan adının sertifika dosyaları verilir:
# turn_tls_port = 5349
# turn_tls_cert = "/etc/magnupd/tls/cert.pem"
# turn_tls_key = "/etc/magnupd/tls/key.pem"
"##;
