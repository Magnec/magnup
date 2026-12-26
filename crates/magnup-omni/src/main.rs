//! magnup-omni: the support centre's channels (karar 0062, docs/OMNI-IC-PROTOKOL.md).
//!
//! Usage:
//!   magnup-omni --magnupd http://127.0.0.1:8092 --token-file /etc/magnup-omni/token
//!
//! The token is magnupd's `[support] omni_token`. It is read from a file (or the
//! `MAGNUP_OMNI_TOKEN` environment variable), never from the command line, where every
//! user of the machine could see it.

fn main() {
    tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into())).with_target(false).init();
    let mut magnupd = String::from("http://127.0.0.1:8092");
    let mut token_file: Option<String> = None;
    let (mut wa_helper, mut data_dir): (Option<String>, Option<String>) = (None, None);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--magnupd" => magnupd = args.next().unwrap_or_default(),
            "--token-file" => token_file = args.next(),
            "--wa-helper" => wa_helper = args.next(),
            "--data-dir" => data_dir = args.next(),
            "--version" => {
                println!("magnup-omni {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "-h" | "--help" => {
                println!("magnup-omni --magnupd http://127.0.0.1:8092 --token-file /etc/magnup-omni/token [--wa-helper /usr/local/bin/magnup-wa-bridge] [--data-dir /var/lib/magnup-omni]");
                return;
            }
            other => {
                eprintln!("unknown argument: {other} (--help)");
                std::process::exit(2);
            }
        }
    }
    let token = match token_file {
        Some(f) => match std::fs::read_to_string(&f) {
            Ok(t) => t.trim().to_string(),
            Err(e) => {
                eprintln!("{f}: {e}");
                std::process::exit(1);
            }
        },
        None => std::env::var("MAGNUP_OMNI_TOKEN").unwrap_or_default(),
    };
    if token.chars().count() < 32 {
        eprintln!("the token (magnupd's [support] omni_token) must be at least 32 characters");
        std::process::exit(1);
    }
    let mut s = magnup_omni::Settings::new(magnupd, token);
    if let Some(h) = wa_helper {
        s.wa_helper = h.into();
    }
    // systemd's StateDirectory= gives it.
    if let Some(d) = data_dir.or_else(|| std::env::var("STATE_DIRECTORY").ok()) {
        s.data_dir = d.into();
    }
    let rt = tokio::runtime::Runtime::new().expect("tokio");
    rt.block_on(async {
        tracing::info!("magnup-omni {} → {}", env!("CARGO_PKG_VERSION"), s.magnupd);
        magnup_omni::run(s, async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await;
    });
}
