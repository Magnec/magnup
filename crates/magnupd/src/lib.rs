//! magnupd — the Magnup server.
//!
//! * `/ws` — the `magnup/1` protocol (see `protokol/PROTOCOL.md`)
//! * `/api/*`, `/media/*` — uploads, avatars, server info
//! * voice rooms — WebRTC SFU (see `voice.rs`)

// First, so that `tx!` is in scope everywhere.
#[macro_use]
pub mod i18n;
pub mod admin;
pub mod api;
pub mod audit;
pub mod community;
pub mod config;
pub mod db;
pub mod dns;
pub mod components;
pub mod embeds;
pub mod http;
pub mod jobs;
pub mod hooks;
pub mod hub;
pub mod letters;
pub mod mail;
pub mod passkeys;
pub mod perms;
pub mod scripts;
pub mod settings;
pub mod totp;
pub mod util;
pub mod turn;
pub mod voice;
pub(crate) mod voice_diag;
pub mod games;
pub mod guests;
pub mod webapp;
pub mod webpush;
pub mod support_files;
pub mod support_secrets;
pub mod omni;
pub mod widget;
pub mod meta_hooks;
pub mod omni_bridges;
pub mod support_sla;
pub mod support_switch;
pub mod ws;

use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};

pub use config::Config;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub struct App {
    /// How the process started (`magnupd.toml`).
    pub cfg: Config,
    pub db: db::Db,
    pub hub: hub::Hub,
    /// Site-widget visitors connected now (support centre, 5.0).
    pub widget: widget::Hub,
    /// The support centre's webhooks going out, and its API keys' limits (5.0 K5e).
    pub support_hooks: api::support::hooks::State,
    pub support_api: api::support::rest::State,
    /// What the support centre's assistant is doing now (5.0 K6).
    pub support_ai: api::support::ai::State,
    /// What waits for magnup-omni to do on other networks (5.0 K7).
    pub bridges: api::bridges::State,
    /// Guests waiting to be let in, the button's puzzles (5.2, karar 0064).
    pub guests: api::guests::State,
    pub voice: voice::Voice,
    /// Secret for TURN credentials; random per data directory.
    pub turn_secret: String,
    /// Chosen on the setup screen / admin panel (karar 0035).
    settings: RwLock<settings::Settings>,
    mailer: RwLock<Arc<mail::Mailer>>,
    /// "https://chat.magnup.com" — fixed for the life of the process (a domain change restarts it).
    public_url: String,
    /// This server's address as seen from the internet.
    pub public_ip: IpAddr,
    /// One-time key for the setup screen, while setup is not done.
    pub setup_token: Mutex<Option<String>>,
    /// 0 unknown, 1 open, 2 blocked.
    port25: AtomicU8,
    /// Rate limits for incoming webhooks, by webhook id.
    hooks: Mutex<std::collections::HashMap<i64, api::Bucket>>,
    /// The TURN port once the TURN server runs.
    pub turn_port: Mutex<Option<u16>>,
    /// The running TURN server (TURN over TLS hands its connections to it, 4.2) and the
    /// port TURN over TLS is reached on (the HTTPS port, or `voice.turn_tls_port`).
    pub(crate) turn: Mutex<Option<Arc<turn::Turn>>>,
    pub turn_tls_port: Mutex<Option<u16>>,
    /// Game tables (karar 0043).
    pub games: games::Tables,
    /// Bot interactions waiting for an answer (karar 0047).
    pub interactions: api::commands::Live,
    /// Store bots, Lua scripts and bot token scopes (karar 0048 §F).
    pub bots: api::store::State,
    /// IRC avatar uploads per address in the current hour, and in all (karar 0043).
    pub irc_avatar_uploads: Mutex<(std::time::Instant, std::collections::HashMap<String, u32>, u32)>,
    /// Periodic jobs: overlap guards and retention positions (karar 0050 §I).
    pub jobs: jobs::JobState,
    /// Who talks in each telsiz channel right now (karar 0051 §B).
    pub ptt: api::ptt::Floors,
    /// Recent failed logins and codes (per address, per account), for login limits.
    pub throttle: util::Throttle,
    /// When the server was set up (ms), shown in the apps' connection log (4.2).
    pub created: Option<i64>,
    /// Code mails being sent or waiting to be tried again, and how many may be (TUR-24):
    /// beyond the limit a code mail gets one try and no retries.
    pub(crate) mail_tasks: AtomicUsize,
    mail_task_limit: AtomicUsize,
}

impl App {
    /// Opens (and creates) the data directory and the database.
    pub fn open(mut cfg: Config) -> Result<Arc<App>, String> {
        std::fs::create_dir_all(cfg.data_dir.join("files")).map_err(|e| format!("{}: {e}", cfg.data_dir.display()))?;
        std::fs::create_dir_all(cfg.data_dir.join("avatars")).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(cfg.data_dir.join("emoji")).map_err(|e| e.to_string())?;
        std::fs::create_dir_all(cfg.data_dir.join("irc-avatars")).map_err(|e| e.to_string())?;
        let conn = db::open(&cfg.data_dir.join("magnupd.db")).map_err(|e| format!("veritabanı: {e}"))?;
        let has_owner = db::has_verified_owner(&conn).map_err(|e| e.to_string())?;
        let created = db::server_created(&conn).map_err(|e| e.to_string())?;
        let mut st = match settings::load(&conn).map_err(|e| e.to_string())? {
            Some(s) => s,
            None => {
                let s = settings::Settings::from_config(&cfg, has_owner);
                settings::save(&conn, &s).map_err(|e| e.to_string())?;
                s
            }
        };
        // What the owner chose in the panel comes over the file (support centre, bridges).
        support_switch::apply(&conn, &mut cfg).map_err(|e| e.to_string())?;
        if st.channel_create == "moderators" {
            // 0.9.1's setting becomes permissions (karar 0039): only moderators open channels.
            perms::restrict_channel_creation(&conn).map_err(|e| e.to_string())?;
            st.channel_create = "roles".into();
            settings::save(&conn, &st).map_err(|e| e.to_string())?;
        }
        if cfg.skip_setup && !st.setup_done {
            st.setup_done = true;
        }
        let mailer = mail::Mailer::from_settings(&st, &cfg.data_dir).unwrap_or_else(|e| {
            tracing::error!("e-posta ayarı kullanılamadı ({e}); kodlar kayda yazılacak");
            mail::Mailer::log_only()
        });
        let turn_secret = load_or_create_secret(&cfg.data_dir.join("turn.secret"))?;
        let voice = voice::Voice::new(&cfg.voice);
        let public_ip = voice::detect_ip(&cfg.voice);
        let public_url = match (cfg.tls.mode.as_str(), &st.domain) {
            ("auto" | "acme" | "proxy", Some(d)) => format!("https://{d}"),
            ("auto", None) => match cfg.http.http_listen.rsplit(':').next() {
                Some("80") | None => format!("http://{public_ip}"),
                Some(port) => format!("http://{public_ip}:{port}"),
            },
            _ => cfg.public_url(),
        };
        let setup_token = if st.setup_done {
            let _ = std::fs::remove_file(cfg.data_dir.join("setup-token"));
            None
        } else {
            let path = cfg.data_dir.join("setup-token");
            let token = load_or_create_secret(&path)?;
            Some(token)
        };
        let app = Arc::new(App {
            cfg,
            db: std::sync::Mutex::new(conn),
            hub: hub::Hub::default(),
            widget: widget::Hub::default(),
            support_hooks: Default::default(),
            support_api: Default::default(),
            support_ai: Default::default(),
            bridges: Default::default(),
            guests: Default::default(),
            voice,
            turn_secret,
            settings: RwLock::new(st),
            mailer: RwLock::new(Arc::new(mailer)),
            public_url,
            public_ip,
            setup_token: Mutex::new(setup_token),
            port25: AtomicU8::new(0),
            hooks: Mutex::new(Default::default()),
            irc_avatar_uploads: Mutex::new((std::time::Instant::now(), Default::default(), 0)),
            turn_port: Mutex::new(None),
            turn: Mutex::new(None),
            turn_tls_port: Mutex::new(None),
            games: games::Tables::default(),
            interactions: Default::default(),
            bots: Default::default(),
            jobs: Default::default(),
            ptt: Default::default(),
            throttle: Default::default(),
            created,
            mail_tasks: AtomicUsize::new(0),
            mail_task_limit: AtomicUsize::new(mail::MAX_MAIL_TASKS),
        });
        app.bots.set_app(&app);
        Ok(app)
    }

    /// Background checks that need the runtime.
    pub fn start_background(self: &Arc<Self>) {
        let app = self.clone();
        tokio::spawn(async move {
            let open = mail::port25_open().await;
            app.port25.store(if open { 1 } else { 2 }, Ordering::Relaxed);
        });
        let app = self.clone();
        tokio::spawn(async move {
            let mut every = tokio::time::interval(std::time::Duration::from_secs(60));
            // A late tick is not made up for with a burst of ticks.
            every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let mut minute = 0u64;
            loop {
                every.tick().await;
                let a = app.clone();
                let m = minute;
                // Database work off the async threads.
                let _ = tokio::task::spawn_blocking(move || jobs::tick(&a, m)).await;
                minute += 1;
            }
        });
        // Support centre (5.0): missed SLA deadlines, every 30 s.
        if self.cfg.support.enabled {
            tokio::spawn(api::support::hooks::run(self.clone()));
            let app = self.clone();
            tokio::spawn(async move {
                let mut every = tokio::time::interval(std::time::Duration::from_secs(30));
                every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                loop {
                    every.tick().await;
                    let a = app.clone();
                    let _ = tokio::task::spawn_blocking(move || {
                        support_sla::tick(&a);
                        api::support::ai::tick(&a);
                        api::support::more::tick(&a);
                    })
                    .await;
                }
            });
        }
        // Game timers (quiz) and tidying, every second.
        let app = self.clone();
        tokio::spawn(async move {
            let mut every = tokio::time::interval(std::time::Duration::from_secs(1));
            every.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                every.tick().await;
                let a = app.clone();
                let _ = tokio::task::spawn_blocking(move || {
                    api::ptt::sweep(&a);
                    api::games_api::tick(&a);
                })
                .await;
            }
        });
    }

    pub fn port25(&self) -> Option<bool> {
        match self.port25.load(Ordering::Relaxed) {
            1 => Some(true),
            2 => Some(false),
            _ => None,
        }
    }

    pub fn settings(&self) -> settings::Settings {
        self.settings.read().unwrap().clone()
    }

    /// Stores new settings and rebuilds the mailer when the mail part changed.
    pub fn save_settings(&self, new: settings::Settings) -> Result<(), String> {
        settings::save(&self.db.lock().unwrap(), &new).map_err(|e| e.to_string())?;
        let mail_changed = {
            let old = self.settings.read().unwrap();
            old.mail != new.mail || old.domain != new.domain
        };
        if mail_changed {
            let m = mail::Mailer::from_settings(&new, &self.cfg.data_dir)?;
            m.take_log_from(&self.mailer());
            *self.mailer.write().unwrap() = Arc::new(m);
        }
        *self.settings.write().unwrap() = new;
        Ok(())
    }

    pub fn name(&self) -> String {
        self.settings.read().unwrap().name.clone()
    }

    pub fn registration(&self) -> String {
        self.settings.read().unwrap().registration.clone()
    }

    pub fn default_channels(&self) -> Vec<String> {
        self.settings.read().unwrap().default_channels.clone()
    }

    pub fn setup_done(&self) -> bool {
        self.settings.read().unwrap().setup_done
    }

    /// How many code mails may be in their own task at once (tests lower it).
    pub fn set_mail_task_limit(&self, n: usize) {
        self.mail_task_limit.store(n, Ordering::SeqCst);
    }

    pub(crate) fn mail_task_limit(&self) -> usize {
        self.mail_task_limit.load(Ordering::SeqCst)
    }

    pub fn mailer(&self) -> Arc<mail::Mailer> {
        self.mailer.read().unwrap().clone()
    }

    /// Whose letters the server's e-mails are, and how they look (5.3).
    pub fn letter_sender(&self) -> letters::Sender {
        let st = self.settings();
        let icon = st.brand.icon.as_deref().filter(|f| !f.contains(['/', '\\'])).and_then(|f| {
            let mime = if f.ends_with(".png") { "image/png" } else { "image/jpeg" };
            std::fs::read(self.brand_dir().join(f)).ok().map(|b| (mime, b))
        });
        letters::Sender { design: letters::design_or_default(&st.mail.design), name: st.name.clone(), url: self.public_url(), icon }
    }

    pub fn public_url(&self) -> String {
        self.public_url.clone()
    }

    pub fn files_dir(&self) -> PathBuf {
        self.cfg.data_dir.join("files")
    }

    pub fn data_dir(&self) -> PathBuf {
        self.cfg.data_dir.clone()
    }

    pub fn irc_avatars_dir(&self) -> PathBuf {
        self.cfg.data_dir.join("irc-avatars")
    }

    pub fn avatars_dir(&self) -> PathBuf {
        self.cfg.data_dir.join("avatars")
    }

    /// Logo and banner (karar 0046).
    pub fn brand_dir(&self) -> PathBuf {
        self.cfg.data_dir.join("brand")
    }

    pub fn voice_cfg(&self) -> &config::VoiceConfig {
        &self.cfg.voice
    }

    /// Five messages a second per webhook, with a small burst.
    pub fn hook_allowed(&self, id: i64) -> bool {
        let mut g = self.hooks.lock().unwrap();
        if g.len() > 10_000 {
            g.clear();
        }
        g.entry(id).or_insert_with(|| api::Bucket::new(5, 10)).take()
    }

    pub fn emoji_dir(&self) -> PathBuf {
        self.cfg.data_dir.join("emoji")
    }

    pub fn info(&self) -> magnup_proto::ServerInfo {
        let mut features = vec!["files".to_string(), "avatars".into(), "reactions".into(), "replies".into(), "edits".into(), "typing".into(), "read_sync".into()];
        if self.cfg.voice.enabled {
            features.push("voice".into());
        }
        // Disappearing messages, retention, session repair (karar 0048 §G); passkeys
        // only where the server has a domain.
        features.push("privacy".into());
        if passkeys::available(self) {
            features.push("passkeys".into());
        }
        // 4.2 (docs/OZELLIKLER-4-2.md): every public channel in everyone's list,
        // `channel.hide`, saved messages on the server, the media tab, `ready.stats`.
        // End-to-end encrypted private channels (karar 0061 §B, PROTOCOL §39).
        for f in ["public_channels", "channel_hide", "saved", "media", "stats", "e2ee_channels", "vip", "table_links"] {
            features.push(f.into());
        }
        // The support centre (5.0, karar 0062, PROTOCOL §41), only where it is turned on.
        if self.cfg.support.enabled {
            features.push("support".into());
        }
        // Bridges to other networks (5.0 K7, PROTOCOL §42), where the owner named any.
        if !api::bridges::networks(self).is_empty() {
            features.push("bridges".into());
        }
        let st = self.settings.read().unwrap();
        // Guests (5.2, PROTOCOL §43): links work; the button is there too.
        if st.setup_done && st.guests.enabled {
            features.push("guests".into());
            if st.guests.button() {
                features.push("guest_button".into());
            }
        }
        let base = self.public_url();
        let media = |f: &Option<String>| f.as_ref().map(|f| format!("{base}/media/b/{f}"));
        let text = |t: &str| (!t.trim().is_empty()).then(|| t.trim().to_string());
        magnup_proto::ServerInfo {
            name: st.name.clone(),
            version: VERSION.into(),
            protocol: magnup_proto::PROTOCOL.into(),
            registration: if st.setup_done { st.registration.clone() } else { "closed".into() },
            max_upload_bytes: self.cfg.max_upload_bytes(),
            features,
            icon: media(&st.brand.icon),
            banner: media(&st.brand.banner),
            color: text(&st.brand.color),
            description: text(&st.brand.description),
            welcome: text(&st.brand.welcome),
            source_url: text(&self.cfg.source_url).or_else(|| Some(config::DEFAULT_SOURCE_URL.into())),
            license: Some("AGPL-3.0-or-later".into()),
            created: self.created,
        }
    }

    /// Exits so systemd starts the process again (new domain → new certificate).
    pub fn restart_soon(&self) {
        tracing::info!("ayarlar değişti, yeniden başlatılıyor");
        tokio::spawn(async {
            tokio::time::sleep(std::time::Duration::from_millis(800)).await;
            std::process::exit(0);
        });
    }
}

fn load_or_create_secret(path: &std::path::Path) -> Result<String, String> {
    if let Ok(s) = std::fs::read_to_string(path) {
        if !s.trim().is_empty() {
            return Ok(s.trim().to_string());
        }
    }
    let s = util::new_token();
    std::fs::write(path, &s).map_err(|e| format!("{}: {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(s)
}

/// All HTTP routes.
pub fn router(app: Arc<App>) -> axum::Router {
    use axum::routing::{get, post};
    let max = app.cfg.max_upload_bytes() as usize;
    axum::Router::new()
        .route("/ws", get(ws::handler))
        .route("/ws/game", get(ws::game_handler))
        .route("/support/widget.js", get(widget::script))
        .route("/support/widget/ws", get(widget::handler))
        .route(
            "/support/widget/files",
            post(support_files::visitor_upload).options(support_files::visitor_ask).layer(axum::extract::DefaultBodyLimit::max(support_files::MAX_VISITOR + 1024)),
        )
        .route("/support/files/{id}/{name}", get(support_files::serve))
        .route("/api/support/files/{ws}", post(support_files::agent_upload))
        .route("/support/hooks/meta/{key}", get(meta_hooks::verify).post(meta_hooks::receive))
        .route(
            "/support/csat/{token}",
            get(api::support::csat::page).post(api::support::csat::submit).layer(axum::extract::DefaultBodyLimit::max(8 * 1024)),
        )
        .merge(api::support::rest::router())
        .route("/api/info", get(http::info))
        .route("/sdk/magnup-oyun.js", get(http::game_sdk))
        .route("/sdk/magnup.js", get(http::bot_sdk_js))
        .route("/sdk/magnup.py", get(http::bot_sdk_py))
        .route("/api/irc-avatar", post(http::irc_avatar_upload).options(http::irc_avatar_preflight))
        .route("/api/irc-avatar/{file}", get(http::irc_avatar_get))
        .route("/api/irc-avatar/{id}/report", post(http::irc_avatar_report))
        .route("/api/upload", post(http::upload))
        .route("/api/avatar", post(http::avatar))
        .route("/media/f/{id}/{name}", get(http::media_file))
        .route("/media/a/{file}", get(http::media_avatar))
        .route("/media/b/{file}", get(http::media_brand))
        .route("/media/e/{file}", get(http::media_emoji))
        .route("/media/x/{file}", get(http::media_export))
        .route("/api/hooks/{id}/{token}", post(http::webhook))
        .route("/api/push/pending", post(api::push::pending))
        .merge(admin::routes())
        .merge(community::routes())
        .merge(admin::community_routes())
        .merge(admin::store_routes())
        .merge(admin::support_routes())
        .fallback(webapp::serve)
        .layer(axum::middleware::from_fn(i18n::http_layer))
        .layer(axum::middleware::from_fn_with_state(app.clone(), webapp::cors))
        .layer(axum::middleware::map_response(webapp::security_headers))
        .layer(axum::extract::DefaultBodyLimit::max(max + 64 * 1024))
        .with_state(app)
}
