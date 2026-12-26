//! `magnupd` command line: run the server and manage it.

use clap::{Parser, Subcommand};
use magnupd::{api, db, util, App, Config};
use std::io::Write;
use std::net::SocketAddr;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "magnupd", version, about = "Magnup sunucusu")]
struct Cli {
    /// Ayar dosyası
    #[arg(short, long, global = true, default_value = "/etc/magnupd/magnupd.toml")]
    config: PathBuf,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Sunucuyu çalıştır
    Serve,
    /// Örnek ayar dosyasını yaz (varsa dokunmaz)
    Init,
    /// Davet kodları
    Invite {
        #[command(subcommand)]
        cmd: InviteCmd,
    },
    /// Kurulum ekranının adresini yaz (kurulum bittiyse yönetim paneli adresini)
    SetupUrl,
    /// Veritabanının tutarlı bir kopyasını al (sunucu çalışırken de olur)
    Backup {
        /// Hedef dosya, ör. /var/backups/magnupd/magnupd-2026-12-18.db
        target: PathBuf,
    },
    /// Kullanıcılar
    User {
        #[command(subcommand)]
        cmd: UserCmd,
    },
}

#[derive(Subcommand)]
enum InviteCmd {
    /// Yeni davet kodu
    Create {
        /// Kaç kez kullanılabilir
        #[arg(long, default_value_t = 1)]
        uses: i64,
        /// Kaç saat geçerli
        #[arg(long, default_value_t = 168)]
        hours: i64,
    },
    /// Davetleri listele
    List,
    /// Daveti iptal et
    Revoke { code: String },
}

#[derive(Subcommand)]
enum UserCmd {
    /// Kullanıcıları listele
    List,
    /// Sunucu rolü ver: owner, admin, member
    SetRole { username: String, role: String },
    /// Parolayı sıfırla (yeni parola standart girdiden okunur) ve oturumları kapat
    ResetPassword { username: String },
    /// E-postayı elle doğrulanmış say (SMTP yokken)
    Verify { username: String },
}

fn main() {
    let cli = Cli::parse();
    if let Err(e) = run(cli) {
        eprintln!("hata: {e}");
        std::process::exit(1);
    }
}

fn load(path: &std::path::Path) -> Result<Config, String> {
    Config::load(path)
}

fn open_db(cfg: &Config) -> Result<rusqlite::Connection, String> {
    std::fs::create_dir_all(&cfg.data_dir).map_err(|e| format!("{}: {e}", cfg.data_dir.display()))?;
    db::open(&cfg.data_dir.join("magnupd.db")).map_err(|e| format!("veritabanı: {e}"))
}

fn run(cli: Cli) -> Result<(), String> {
    match cli.cmd {
        Cmd::Init => {
            if cli.config.exists() {
                println!("{} zaten var, dokunulmadı.", cli.config.display());
                return Ok(());
            }
            if let Some(dir) = cli.config.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            std::fs::write(&cli.config, magnupd::config::EXAMPLE).map_err(|e| e.to_string())?;
            println!("{} yazıldı. Düzenleyip `magnupd serve` ile başlatın.", cli.config.display());
            Ok(())
        }
        Cmd::Serve => {
            let cfg = load(&cli.config)?;
            init_logging();
            let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
            rt.block_on(serve(cfg))
        }
        Cmd::SetupUrl => {
            let cfg = load(&cli.config)?;
            let app = App::open(cfg)?;
            let token = app.setup_token.lock().unwrap().clone();
            match token {
                Some(t) => println!("{}/setup#{t}", app.public_url()),
                None => println!("{}/dashboard", app.public_url()),
            }
            Ok(())
        }
        Cmd::Backup { target } => {
            let cfg = load(&cli.config)?;
            let c = open_db(&cfg)?;
            if let Some(dir) = target.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            let mut dst = rusqlite::Connection::open(&target).map_err(|e| e.to_string())?;
            let backup = rusqlite::backup::Backup::new(&c, &mut dst).map_err(|e| e.to_string())?;
            backup.run_to_completion(256, std::time::Duration::from_millis(20), None).map_err(|e| e.to_string())?;
            println!("yedek: {}", target.display());
            Ok(())
        }
        Cmd::Invite { cmd } => {
            let cfg = load(&cli.config)?;
            let c = open_db(&cfg)?;
            let now = util::now_ms();
            match cmd {
                InviteCmd::Create { uses, hours } => {
                    let code = util::new_invite_code();
                    db::insert_invite(&c, &code, None, uses, now + hours * 3_600_000, now).map_err(|e| e.to_string())?;
                    println!("{code}");
                    eprintln!("({uses} kullanım, {hours} saat geçerli)");
                }
                InviteCmd::List => {
                    for (code, by, uses, expires, _) in db::invites(&c).map_err(|e| e.to_string())? {
                        let left_h = (expires - now) / 3_600_000;
                        let state = if expires < now { "süresi doldu".to_string() } else { format!("{left_h} saat kaldı") };
                        println!("{code}  {uses} kullanım  {state}  {}", by.unwrap_or_else(|| "(komut satırı)".into()));
                    }
                }
                InviteCmd::Revoke { code } => {
                    if !db::delete_invite(&c, &code).map_err(|e| e.to_string())? {
                        return Err("böyle bir davet yok".into());
                    }
                    println!("iptal edildi");
                }
            }
            Ok(())
        }
        Cmd::User { cmd } => {
            let cfg = load(&cli.config)?;
            let c = open_db(&cfg)?;
            let find = |name: &str| -> Result<db::UserRow, String> {
                db::user_by_name(&c, name).map_err(|e| e.to_string())?.ok_or_else(|| format!("{name} adında kullanıcı yok"))
            };
            match cmd {
                UserCmd::List => {
                    for u in db::user_list(&c).map_err(|e| e.to_string())? {
                        println!("{:<24} {:<7} {}{}", u.username, u.role, u.email, if u.verified { "" } else { "  (doğrulanmadı)" });
                    }
                }
                UserCmd::SetRole { username, role } => {
                    if !matches!(role.as_str(), "owner" | "admin" | "moderator" | "member") {
                        return Err("rol owner, admin, moderator veya member olmalı".into());
                    }
                    let u = find(&username)?;
                    let e = |e: rusqlite::Error| e.to_string();
                    // owner is a flag on the account; admin and moderator are the built-in roles.
                    db::set_user_role(&c, u.id, if role == "owner" { "owner" } else { "member" }).map_err(e)?;
                    for b in ["admin", "moderator"] {
                        if let Some(r) = magnupd::perms::role_by_builtin(&c, b).map_err(e)? {
                            magnupd::perms::set_user_role(&c, u.id, r.id, role == b).map_err(e)?;
                        }
                    }
                    println!("{} artık {role}", u.username);
                }
                UserCmd::ResetPassword { username } => {
                    let u = find(&username)?;
                    eprint!("Yeni parola: ");
                    let _ = std::io::stderr().flush();
                    let mut pw = String::new();
                    std::io::stdin().read_line(&mut pw).map_err(|e| e.to_string())?;
                    let pw = pw.trim_end_matches(['\r', '\n']);
                    if pw.chars().count() < 8 {
                        return Err("parola en az 8 karakter olmalı".into());
                    }
                    db::set_password(&c, u.id, &api::hash_password_for_cli(pw)).map_err(|e| e.to_string())?;
                    db::delete_sessions(&c, u.id).map_err(|e| e.to_string())?;
                    println!("parola değişti, açık oturumlar kapatıldı (sunucu çalışıyorsa bağlı cihazlar yeniden bağlanınca düşer)");
                }
                UserCmd::Verify { username } => {
                    let u = find(&username)?;
                    db::set_verified(&c, u.id).map_err(|e| e.to_string())?;
                    println!("{} doğrulandı; artık giriş yapabilir", u.username);
                }
            }
            Ok(())
        }
    }
}

fn init_logging() {
    use tracing_subscriber::EnvFilter;
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,magnupd=info"));
    use tracing_subscriber::layer::SubscriberExt;
    use tracing_subscriber::util::SubscriberInitExt;
    let sub = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .with_ansi(std::io::IsTerminal::is_terminal(&std::io::stderr()))
        .finish()
        // The last lines stay in memory for Yönetim → Sistem.
        .with(magnupd::admin::LogRing);
    let _ = sub.try_init();
}

async fn serve(cfg: Config) -> Result<(), String> {
    let mode = cfg.tls.mode.clone();
    let staging = cfg.tls.staging;
    let app = App::open(cfg)?;
    app.start_background();
    magnupd::voice::start(&app).await;
    magnupd::turn::start(&app);
    magnupd::turn::start_tls(&app);
    // The support centre's internal API for magnup-omni (karar 0062): its own listener.
    if (app.cfg.support.enabled || app.cfg.bridges.on()) && !app.cfg.support.omni_listen.is_empty() {
        match magnupd::omni::listen_addr(&app.cfg.support) {
            Ok(addr) => {
                tokio::spawn(magnupd::omni::serve(app.clone(), addr));
            }
            Err(e) => tracing::error!("omni iç API'si açılmadı: {e}"),
        }
    }
    let router = magnupd::router(app.clone());
    let st = app.settings();
    tracing::info!("magnupd {} — {} ({})", magnupd::VERSION, app.public_url(), magnup_proto::PROTOCOL);
    let shutdown = async {
        let _ = tokio::signal::ctrl_c().await;
        tracing::info!("kapanıyor");
    };
    if let Some(token) = app.setup_token.lock().unwrap().clone() {
        tracing::warn!("kurulum bekleniyor: {}/setup#{token}", app.public_url());
    }
    let domains = st.domains();
    let (https, http) = match mode.as_str() {
        "acme" => (app.cfg.http.listen.clone(), app.cfg.http.redirect_listen.clone().unwrap_or_else(|| "0.0.0.0:80".into())),
        _ => (app.cfg.http.https_listen.clone(), app.cfg.http.http_listen.clone()),
    };
    match mode.as_str() {
        "auto" | "acme" if !domains.is_empty() => {
            use futures_util::StreamExt;
            let addr: SocketAddr = https.parse().map_err(|e| format!("https adresi: {e}"))?;
            let raddr: SocketAddr = http.parse().map_err(|e| format!("http adresi: {e}"))?;
            tokio::spawn(redirect_server(raddr, app.public_url()));
            let mut acme = rustls_acme::AcmeConfig::new(domains.clone())
                .cache(rustls_acme::caches::DirCache::new(app.cfg.data_dir.join("acme")))
                .directory_lets_encrypt(!staging);
            if !st.acme_email.trim().is_empty() {
                acme = acme.contact_push(format!("mailto:{}", st.acme_email.trim()));
            }
            let mut state = acme.state();
            // TURN over TLS shares the HTTPS port (4.2): see magnupd::turn::SniffAcceptor.
            let acceptor = magnupd::turn::SniffAcceptor::new(state.axum_acceptor(state.default_rustls_config()), &app);
            if app.turn_port.lock().unwrap().is_some() {
                *app.turn_tls_port.lock().unwrap() = Some(addr.port());
            }
            tokio::spawn(async move {
                while let Some(ev) = state.next().await {
                    match ev {
                        Ok(ok) => tracing::info!("sertifika: {ok:?}"),
                        Err(err) => tracing::error!("sertifika hatası: {err:?}"),
                    }
                }
            });
            tracing::info!("HTTPS dinleniyor: {addr} (Let's Encrypt: {})", domains.join(", "));
            let handle = axum_server::Handle::new();
            let h2 = handle.clone();
            tokio::spawn(async move {
                shutdown.await;
                h2.graceful_shutdown(Some(std::time::Duration::from_secs(5)));
            });
            axum_server::bind(addr)
                .handle(handle)
                .acceptor(acceptor)
                .serve(router.into_make_service_with_connect_info::<SocketAddr>())
                .await
                .map_err(|e| e.to_string())
        }
        "auto" | "acme" => {
            // No domain yet: the setup screen over plain HTTP.
            let listener = tokio::net::TcpListener::bind(&http).await.map_err(|e| format!("{http}: {e}"))?;
            tracing::info!("HTTP dinleniyor: {http} (alan adı henüz yok)");
            axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>()).with_graceful_shutdown(shutdown).await.map_err(|e| e.to_string())
        }
        _ => {
            let addr = app.cfg.http.listen.clone();
            let listener = tokio::net::TcpListener::bind(&addr).await.map_err(|e| format!("{addr}: {e}"))?;
            tracing::info!("HTTP dinleniyor: {addr} ({})", if mode == "proxy" { "ters vekil arkasında; HTTPS'i vekil yapıyor" } else { "TLS yok — geliştirme" });
            axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>()).with_graceful_shutdown(shutdown).await.map_err(|e| e.to_string())
        }
    }
}

/// Plain HTTP → HTTPS.
async fn redirect_server(addr: SocketAddr, public_url: String) {
    use axum::http::{header, StatusCode, Uri};
    use axum::response::IntoResponse;
    let base = public_url.clone();
    let app = axum::Router::new().fallback(move |uri: Uri| {
        let base = base.clone();
        async move {
            let path = uri.path_and_query().map(|p| p.as_str()).unwrap_or("/");
            (StatusCode::PERMANENT_REDIRECT, [(header::LOCATION, format!("{base}{path}"))]).into_response()
        }
    });
    match tokio::net::TcpListener::bind(addr).await {
        Ok(l) => {
            tracing::info!("HTTP→HTTPS yönlendirme: {addr}");
            let _ = axum::serve(l, app).await;
        }
        Err(e) => tracing::warn!("yönlendirme portu açılamadı {addr}: {e}"),
    }
}
