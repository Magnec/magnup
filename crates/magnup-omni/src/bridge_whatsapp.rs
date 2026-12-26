//! A person's WhatsApp account (docs/KOPRULER.md). WhatsApp permits no such thing: numbers can
//! be banned, so it is off unless the server's owner names it, and each person confirms the risk.
//!
//! The protocol is spoken by a helper of its own (`magnup-wa-bridge`, Go), one process for each
//! account, over its standard input and output, one JSON object a line. Its keys are in one
//! file for each account under `--data-dir`, readable by this service only.

use crate::bridges::{Cmd, Ctx, Did, End, Start};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::mpsc;

struct Helper {
    _child: Child,
    to: ChildStdin,
    from: tokio::io::Lines<BufReader<ChildStdout>>,
}

fn dir(ctx: &Ctx) -> Result<PathBuf, String> {
    let d = ctx.s.data_dir.join("whatsapp");
    std::fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700)).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    Ok(d)
}

fn files(ctx: &Ctx) -> Result<Vec<PathBuf>, String> {
    let d = dir(ctx)?;
    Ok(["db", "db-wal", "db-shm"].iter().map(|x| d.join(format!("{}.{x}", ctx.id))).collect())
}

impl Helper {
    async fn start(ctx: &Ctx) -> Result<Helper, String> {
        let db = files(ctx)?[0].clone();
        let mut child = Command::new(&ctx.s.wa_helper)
            .arg("--db")
            .arg(db)
            .arg("--history-days")
            .arg(ctx.history_days.to_string())
            // Nothing of ours (the token) goes along.
            .env_clear()
            .envs(std::env::vars().filter(|(k, _)| matches!(k.as_str(), "PATH" | "HTTPS_PROXY" | "SSL_CERT_FILE" | "SSL_CERT_DIR" | "TZ")))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| {
                tracing::warn!("{}: {e}", ctx.s.wa_helper.display());
                "@helper".to_string()
            })?;
        let (to, from) = (child.stdin.take().expect("piped"), child.stdout.take().expect("piped"));
        Ok(Helper { _child: child, to, from: BufReader::new(from).lines() })
    }

    async fn say(&mut self, v: Value) -> bool {
        let mut line = v.to_string();
        line.push('\n');
        self.to.write_all(line.as_bytes()).await.is_ok() && self.to.flush().await.is_ok()
    }
}

pub async fn run(ctx: &Ctx, start: &mut Start, rx: &mut mpsc::Receiver<Cmd>) -> End {
    let new = matches!(start, Start::Login(_));
    if new {
        // A sign-in that was not finished leaves nothing behind.
        for f in files(ctx).unwrap_or_default() {
            let _ = std::fs::remove_file(f);
        }
    }
    let mut h = match Helper::start(ctx).await {
        Ok(h) => h,
        Err(e) => return if new { End::Login(e) } else { End::Later(e) },
    };
    if !h.say(json!({"cmd": if new { "login" } else { "open" }})).await {
        return End::Later("@helper".into());
    }
    loop {
        tokio::select! {
            l = h.from.next_line() => {
                let Ok(Some(l)) = l else { return End::Later("@helper".into()) };
                let Ok(v) = serde_json::from_str::<Value>(&l) else { continue };
                let error = v["error"].as_str().unwrap_or("WhatsApp").to_string();
                match v["ev"].as_str().unwrap_or("") {
                    "qr" => ctx.state("login", None, Some(json!({"kind": "qr", "qr": v["code"]})), None).await,
                    "on" => {
                        if matches!(start, Start::Login(_)) {
                            let s = json!({"jid": v["jid"]});
                            if let Err(e) = ctx.session(&s).await {
                                return End::Later(e);
                            }
                            *start = Start::Session(s);
                        }
                        ctx.state("on", v["name"].as_str(), None, None).await;
                    }
                    "off" => return End::Later(error),
                    "signed_out" => return End::SignedOut(error),
                    "failed" => return End::Login(error),
                    "rooms" => {
                        if let Err(e) = ctx.rooms(v["rooms"].as_array().cloned().unwrap_or_default()).await {
                            return End::Later(e);
                        }
                    }
                    "messages" => {
                        if let Err(e) = ctx.messages(v["messages"].as_array().cloned().unwrap_or_default()).await {
                            return End::Later(e);
                        }
                    }
                    "sent" => {
                        let did = match v["error"].as_str() {
                            Some(e) => Did::Failed(e.to_string()),
                            None => Did::Sent(v["id"].as_str().map(str::to_string)),
                        };
                        ctx.done(v["message"].as_i64().unwrap_or(0), did).await;
                    }
                    _ => {}
                }
            }
            c = rx.recv() => {
                let ok = match c {
                    Some(Cmd::Send { message, room, text }) => h.say(json!({"cmd": "send", "message": message, "room": room, "text": text})).await,
                    Some(Cmd::Read { room, message }) => h.say(json!({"cmd": "read", "room": room, "id": message})).await,
                    // A code that ran out: another, by starting over.
                    Some(Cmd::Retry) if new => return End::Later("again".into()),
                    Some(_) => true,
                    None => return End::Later("stopped".into()),
                };
                if !ok {
                    return End::Later("@helper".into());
                }
            }
        }
    }
}

/// Unlinks this device at WhatsApp and removes its keys.
pub async fn logout(ctx: &Ctx, session: &Value) {
    if !session.is_null() {
        if let Ok(mut h) = Helper::start(ctx).await {
            if h.say(json!({"cmd": "logout"})).await {
                let _ = tokio::time::timeout(Duration::from_secs(30), async {
                    while let Ok(Some(l)) = h.from.next_line().await {
                        if l.contains("\"signed_out\"") {
                            break;
                        }
                    }
                })
                .await;
            }
        }
    }
    for f in files(ctx).unwrap_or_default() {
        let _ = std::fs::remove_file(f);
    }
}
