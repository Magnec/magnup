//! Connection to a Magnup server (`magnup/1`, see protokol/PROTOCOL.md).
//!
//! The core is the transport: it keeps the WebSocket open, says `hello`, resumes the
//! session with the stored token, reconnects with backoff, and uploads files over HTTPS.
//! Protocol events and replies are passed to the UI as they are (`MagnupEvent`), so the
//! Flutter apps interpret `magnup/1` in one place.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{mpsc, watch};
use tokio_tungstenite::tungstenite::Message as WsMessage;

/// The language the app shows (BCP 47, e.g. `tr`, `en`), sent in `hello` and
/// `auth.resume` of every Magnup connection made after it is set (see `set_locale`).
static LOCALE: std::sync::RwLock<Option<String>> = std::sync::RwLock::new(None);

/// Sets the language for Magnup connections (the FFI `set_locale` command). Connections
/// already open are told by the app itself (`account.update {locale}`).
pub fn set_locale(tag: Option<String>) {
    let tag = tag.map(|t| t.trim().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(35).collect::<String>()).filter(|t| !t.is_empty());
    *LOCALE.write().unwrap() = tag;
}

fn locale() -> Option<String> {
    LOCALE.read().unwrap().clone()
}

/// Where a Magnup account lives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MagnupConfig {
    /// `https://chat.magnup.com` (or `http://127.0.0.1:8080` for development).
    pub server: String,
    /// Filled in after login; empty while registering.
    #[serde(default)]
    pub username: String,
}

impl MagnupConfig {
    /// `https://x/` → (`wss://x/ws`, host, port, tls)
    fn endpoint(&self) -> Result<Endpoint, String> {
        let s = self.server.trim().trim_end_matches('/');
        let (tls, rest) = if let Some(r) = s.strip_prefix("https://") {
            (true, r)
        } else if let Some(r) = s.strip_prefix("http://") {
            (false, r)
        } else {
            (true, s)
        };
        let host_port = rest.split('/').next().unwrap_or("");
        if host_port.is_empty() {
            return Err("sunucu adresi boş".into());
        }
        let (host, port) = match host_port.rsplit_once(':') {
            Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) && !h.is_empty() => {
                (h.to_string(), p.parse().map_err(|_| "geçersiz port".to_string())?)
            }
            _ => (host_port.to_string(), if tls { 443 } else { 80 }),
        };
        Ok(Endpoint { tls, host, port })
    }
}

#[derive(Debug, Clone)]
struct Endpoint {
    tls: bool,
    host: String,
    port: u16,
}

impl Endpoint {
    fn host_header(&self) -> String {
        if (self.tls && self.port == 443) || (!self.tls && self.port == 80) {
            self.host.clone()
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }
}

/// What the UI receives.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type")]
pub enum MagnupEvent {
    /// A protocol event from the server (`ready`, `message.new`, ...). `hello` carries the
    /// server info right after connecting.
    Server { ev: String, d: Value },
    /// Answer to a request the UI made with id `req`.
    Reply { req: u64, ok: bool, r: Value, err: Value },
    /// A new session token to store (after login/verification), or `None` when the session
    /// ended (logout, password reset, revoked from another device).
    Token { token: Option<String> },
    /// Connected but not logged in: show the login screen.
    AuthRequired { reason: String },
}

pub(crate) type Emit = Arc<dyn Fn(MagnupEvent) + Send + Sync>;
pub(crate) type StatusEmit = Arc<dyn Fn(crate::manager::ConnStatus) + Send + Sync>;

enum Out {
    Request { req: Option<u64>, m: String, p: Value },
}

/// Handle to a running connection.
#[derive(Clone)]
pub struct MagnupHandle {
    tx: mpsc::UnboundedSender<Out>,
}

impl MagnupHandle {
    pub fn request(&self, req: Option<u64>, m: &str, p: Value) -> bool {
        self.tx.send(Out::Request { req, m: m.to_string(), p }).is_ok()
    }
}

pub(crate) struct Shared {
    pub handle: Mutex<Option<MagnupHandle>>,
    pub token: Mutex<Option<String>>,
    pub config: Mutex<MagnupConfig>,
}

trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}

fn tls_connector() -> tokio_rustls::TlsConnector {
    // ring, like magnup-irc (cross-compiles to mobile without CMake); see client.rs there.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("tls versions")
        .with_root_certificates(roots)
        .with_no_client_auth();
    tokio_rustls::TlsConnector::from(Arc::new(config))
}

async fn open(ep: &Endpoint) -> Result<Box<dyn Io>, String> {
    let tcp = tokio::time::timeout(Duration::from_secs(15), tokio::net::TcpStream::connect((ep.host.as_str(), ep.port)))
        .await
        .map_err(|_| "bağlantı zaman aşımına uğradı".to_string())?
        .map_err(|e| e.to_string())?;
    let _ = tcp.set_nodelay(true);
    if !ep.tls {
        return Ok(Box::new(tcp));
    }
    let name = rustls::pki_types::ServerName::try_from(ep.host.clone()).map_err(|e| e.to_string())?;
    let tls = tls_connector().connect(name, tcp).await.map_err(|e| format!("TLS: {e}"))?;
    Ok(Box::new(tls))
}

const BACKOFF_START: u64 = 2;
const BACKOFF_MAX: u64 = 60;
/// The server pings every 30 s; silence longer than this means the link is dead.
const IDLE_LIMIT: Duration = Duration::from_secs(75);

pub(crate) async fn supervise(shared: Arc<Shared>, emit: Emit, status: StatusEmit, mut stop: watch::Receiver<bool>) {
    use crate::manager::ConnStatus;
    let mut backoff = BACKOFF_START;
    loop {
        if *stop.borrow() {
            break;
        }
        status(ConnStatus::Connecting);
        let (tx, rx) = mpsc::unbounded_channel();
        *shared.handle.lock().unwrap() = Some(MagnupHandle { tx });
        let started = std::time::Instant::now();
        let result = session(&shared, &emit, &status, rx, &mut stop).await;
        *shared.handle.lock().unwrap() = None;
        if let Err(e) = result {
            emit(MagnupEvent::Server { ev: "client.error".into(), d: json!({ "message": e }) });
        }
        if *stop.borrow() {
            break;
        }
        if started.elapsed() > Duration::from_secs(60) {
            backoff = BACKOFF_START;
        }
        status(ConnStatus::Reconnecting { in_secs: backoff });
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(backoff)) => {}
            _ = stop.changed() => break,
        }
        backoff = (backoff * 2).min(BACKOFF_MAX);
    }
    status(ConnStatus::Disconnected);
}

/// One connection, from TCP connect until it closes.
async fn session(
    shared: &Arc<Shared>,
    emit: &Emit,
    status: &StatusEmit,
    mut rx: mpsc::UnboundedReceiver<Out>,
    stop: &mut watch::Receiver<bool>,
) -> Result<(), String> {
    let ep = shared.config.lock().unwrap().endpoint()?;
    let io = open(&ep).await?;
    let scheme = if ep.tls { "wss" } else { "ws" };
    let url = format!("{scheme}://{}/ws", ep.host_header());
    let (mut ws, _) = tokio_tungstenite::client_async(url, io).await.map_err(|e| e.to_string())?;

    // Wire id → (UI request id, method)
    let mut pending: HashMap<u64, (Option<u64>, String)> = HashMap::new();
    let mut next: u64 = 0;
    let mut send = |ws_pending: &mut HashMap<u64, (Option<u64>, String)>, req: Option<u64>, m: &str, p: Value| {
        next += 1;
        ws_pending.insert(next, (req, m.to_string()));
        WsMessage::Text(json!({"id": next, "m": m, "p": p}).to_string().into())
    };

    let mut hp = json!({"protocol": "magnup/1", "client": concat!("Magnup ", env!("CARGO_PKG_VERSION"))});
    // The app's language (docs/COK-DIL.md §4): the server words its texts in it.
    if let Some(l) = locale() {
        hp["locale"] = l.into();
    }
    let hello = send(&mut pending, None, "hello", hp);
    ws.send(hello).await.map_err(|e| e.to_string())?;
    let token = shared.token.lock().unwrap().clone();
    if let Some(t) = &token {
        let mut p = json!({ "token": t });
        if let Some(l) = locale() {
            p["locale"] = l.into();
        }
        let f = send(&mut pending, None, "auth.resume", p);
        ws.send(f).await.map_err(|e| e.to_string())?;
    }

    let mut last_seen = tokio::time::Instant::now();
    // Signal quality: a `ping` every 20 s, its round trip shown like IRC's lag.
    let mut probe = tokio::time::interval(Duration::from_secs(20));
    probe.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut ping_sent: Option<tokio::time::Instant> = None;
    let result = loop {
        tokio::select! {
            frame = ws.next() => {
                let Some(frame) = frame else { break Ok(()) };
                let frame = match frame {
                    Ok(f) => f,
                    Err(e) => break Err(e.to_string()),
                };
                last_seen = tokio::time::Instant::now();
                let text = match frame {
                    WsMessage::Text(t) => t.to_string(),
                    WsMessage::Close(_) => break Ok(()),
                    _ => continue,
                };
                let Ok(v) = serde_json::from_str::<Value>(&text) else { continue };
                if let Some(ev) = v.get("ev").and_then(Value::as_str) {
                    emit(MagnupEvent::Server { ev: ev.to_string(), d: v.get("d").cloned().unwrap_or(Value::Null) });
                    continue;
                }
                let Some(re) = v.get("re").and_then(Value::as_u64) else { continue };
                let Some((req, m)) = pending.remove(&re) else { continue };
                let ok = v.get("ok").and_then(Value::as_bool).unwrap_or(false);
                let r = v.get("r").cloned().unwrap_or(Value::Null);
                let err = v.get("err").cloned().unwrap_or(Value::Null);
                match m.as_str() {
                    "hello" if ok => {
                        emit(MagnupEvent::Server { ev: "hello".into(), d: r.clone() });
                        if token.is_none() {
                            emit(MagnupEvent::AuthRequired { reason: "login".into() });
                        }
                    }
                    "auth.resume" => {
                        if ok {
                            status(crate::manager::ConnStatus::Connected);
                        } else if err.get("code").and_then(Value::as_str) == Some("unauthorized") {
                            *shared.token.lock().unwrap() = None;
                            emit(MagnupEvent::Token { token: None });
                            emit(MagnupEvent::AuthRequired { reason: err.get("msg").and_then(Value::as_str).unwrap_or("").to_string() });
                        } else {
                            break Err(format!("oturum açılamadı: {err}"));
                        }
                    }
                    "auth.verify" | "auth.login" | "auth.register" if ok => {
                        if let Some(t) = r.get("token").and_then(Value::as_str) {
                            *shared.token.lock().unwrap() = Some(t.to_string());
                            if let Some(u) = r.pointer("/user/username").and_then(Value::as_str) {
                                shared.config.lock().unwrap().username = u.to_string();
                            }
                            emit(MagnupEvent::Token { token: Some(t.to_string()) });
                            status(crate::manager::ConnStatus::Connected);
                        }
                    }
                    "ping" => {
                        if let Some(t) = ping_sent.take() {
                            let ms = t.elapsed().as_millis() as u64;
                            emit(MagnupEvent::Server { ev: "client.latency".into(), d: json!({ "ms": ms }) });
                        }
                    }
                    "auth.logout" if ok => {
                        *shared.token.lock().unwrap() = None;
                        emit(MagnupEvent::Token { token: None });
                        emit(MagnupEvent::AuthRequired { reason: "logout".into() });
                    }
                    _ => {}
                }
                if let Some(req) = req {
                    emit(MagnupEvent::Reply { req, ok, r, err });
                }
            }
            out = rx.recv() => {
                let Some(Out::Request { req, m, p }) = out else { break Ok(()) };
                let f = send(&mut pending, req, &m, p);
                if let Err(e) = ws.send(f).await {
                    break Err(e.to_string());
                }
            }
            _ = probe.tick() => {
                // Older servers answer "unknown method": still a round trip.
                let f = send(&mut pending, None, "ping", json!({}));
                ping_sent = Some(tokio::time::Instant::now());
                if let Err(e) = ws.send(f).await {
                    break Err(e.to_string());
                }
            }
            _ = tokio::time::sleep_until(last_seen + IDLE_LIMIT) => break Err("sunucu yanıt vermiyor".into()),
            _ = stop.changed() => {
                let _ = ws.close(None).await;
                break Ok(());
            }
        }
    };
    // Requests still waiting will never be answered on this connection.
    for (_, (req, _)) in pending {
        if let Some(req) = req {
            emit(MagnupEvent::Reply { req, ok: false, r: Value::Null, err: json!({"code": "offline", "msg": "Bağlantı koptu"}) });
        }
    }
    // Anything queued but not sent.
    while let Ok(Out::Request { req: Some(req), .. }) = rx.try_recv() {
        emit(MagnupEvent::Reply { req, ok: false, r: Value::Null, err: json!({"code": "offline", "msg": "Bağlantı koptu"}) });
    }
    result
}

// ------------------------------------------------------------------ HTTP

/// A minimal HTTP/1.1 POST (one request per connection). Returns (status, JSON body).
async fn http_post(cfg: &MagnupConfig, path: &str, headers: &[(&str, String)], body: &[u8]) -> Result<(u16, Value), String> {
    let ep = cfg.endpoint()?;
    let mut io = open(&ep).await?;
    let mut head = format!("POST {path} HTTP/1.1\r\nHost: {}\r\nContent-Length: {}\r\nConnection: close\r\nUser-Agent: Magnup/{}\r\n", ep.host_header(), body.len(), env!("CARGO_PKG_VERSION"));
    for (k, v) in headers {
        if v.contains(['\r', '\n']) {
            return Err("geçersiz başlık".into());
        }
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    io.write_all(head.as_bytes()).await.map_err(|e| e.to_string())?;
    io.write_all(body).await.map_err(|e| e.to_string())?;
    io.flush().await.map_err(|e| e.to_string())?;
    let mut raw = Vec::new();
    read_reply(&mut io, &mut raw).await?;
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").ok_or("bozuk yanıt")?;
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    let mut body = raw[split + 4..].to_vec();
    let status: u16 = head.split_whitespace().nth(1).and_then(|s| s.parse().ok()).ok_or("bozuk yanıt")?;
    if head.lines().any(|l| l.to_ascii_lowercase().starts_with("transfer-encoding:") && l.to_ascii_lowercase().contains("chunked")) {
        body = dechunk(&body);
    }
    let v = serde_json::from_slice(&body).unwrap_or(Value::Null);
    Ok((status, v))
}

/// The most an HTTP reply (a small JSON object about the upload) may hold.
const HTTP_REPLY_MAX: u64 = 1024 * 1024;

/// Reads a whole HTTP reply into `raw`: at most [HTTP_REPLY_MAX] bytes within 120 s.
async fn read_reply<R: AsyncRead + Unpin>(io: &mut R, raw: &mut Vec<u8>) -> Result<(), String> {
    tokio::time::timeout(Duration::from_secs(120), io.take(HTTP_REPLY_MAX + 1).read_to_end(raw))
        .await
        .map_err(|_| "sunucu yanıt vermedi".to_string())?
        .or_else(|e| if raw.is_empty() { Err(e.to_string()) } else { Ok(0) })?;
    if raw.len() as u64 > HTTP_REPLY_MAX {
        return Err("sunucunun yanıtı çok büyük".into());
    }
    Ok(())
}

fn dechunk(mut data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(pos) = data.windows(2).position(|w| w == b"\r\n") {
        let size = usize::from_str_radix(String::from_utf8_lossy(&data[..pos]).split(';').next().unwrap_or("0").trim(), 16).unwrap_or(0);
        data = &data[pos + 2..];
        if size == 0 || data.len() < size {
            break;
        }
        out.extend_from_slice(&data[..size]);
        data = &data[(size + 2).min(data.len())..];
    }
    out
}

fn mime_for(path: &std::path::Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("mp4") => "video/mp4",
        Some("webm") => "video/webm",
        Some("mp3") => "audio/mpeg",
        Some("ogg" | "opus") => "audio/ogg",
        Some("wav") => "audio/wav",
        Some("m4a" | "aac") => "audio/mp4",
        Some("pdf") => "application/pdf",
        Some("txt" | "log" | "md") => "text/plain",
        Some("zip") => "application/zip",
        _ => "application/octet-stream",
    }
}

/// Uploads a file (`kind` = "file") or a new avatar (`kind` = "avatar") and reports the
/// result as a `Reply` for request `req`.
pub(crate) async fn upload(cfg: MagnupConfig, token: Option<String>, req: u64, path: String, kind: String, emit: Emit) {
    let fail = |msg: String| MagnupEvent::Reply { req, ok: false, r: Value::Null, err: json!({"code": "upload", "msg": msg}) };
    let Some(token) = token else {
        emit(fail("Giriş yapılmamış".into()));
        return;
    };
    let p = std::path::PathBuf::from(&path);
    let data = match tokio::fs::read(&p).await {
        Ok(d) => d,
        Err(e) => {
            emit(fail(format!("{path}: {e}")));
            return;
        }
    };
    let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("dosya").to_string();
    let enc: String = percent_encode(&name);
    let endpoint = if kind == "avatar" { "/api/avatar" } else { "/api/upload" };
    let headers = vec![
        ("Authorization", format!("Bearer {token}")),
        ("Content-Type", mime_for(&p).to_string()),
        ("X-Filename", enc),
    ];
    match http_post(&cfg, endpoint, &headers, &data).await {
        Ok((200, v)) => emit(MagnupEvent::Reply { req, ok: true, r: v, err: Value::Null }),
        Ok((413, _)) => emit(fail("Dosya çok büyük".into())),
        Ok((_, v)) => emit(fail(v.pointer("/err/msg").and_then(Value::as_str).unwrap_or("Yüklenemedi").to_string())),
        Err(e) => emit(fail(e)),
    }
}

fn percent_encode(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

#[cfg(test)]
mod tests {

    #[tokio::test]
    async fn an_endless_http_reply_is_cut_off() {
        let big = vec![b'x'; (HTTP_REPLY_MAX + 10) as usize];
        let mut raw = Vec::new();
        assert!(read_reply(&mut &big[..], &mut raw).await.is_err());
        assert!(raw.len() as u64 <= HTTP_REPLY_MAX + 1);
        let small = b"HTTP/1.1 200 OK\r\n\r\n{}".to_vec();
        let mut raw = Vec::new();
        read_reply(&mut &small[..], &mut raw).await.unwrap();
        assert_eq!(raw, small);
    }

    use super::*;

    #[test]
    fn endpoints() {
        let c = |s: &str| MagnupConfig { server: s.into(), username: String::new() }.endpoint().unwrap();
        let e = c("https://chat.magnup.com/");
        assert!(e.tls && e.host == "chat.magnup.com" && e.port == 443);
        assert_eq!(e.host_header(), "chat.magnup.com");
        let e = c("chat.magnup.com");
        assert!(e.tls && e.port == 443);
        let e = c("http://127.0.0.1:18080");
        assert!(!e.tls && e.host == "127.0.0.1" && e.port == 18080);
        assert_eq!(e.host_header(), "127.0.0.1:18080");
        assert_eq!(percent_encode("görüntü 1.png"), "g%C3%B6r%C3%BCnt%C3%BC%201.png");
        assert_eq!(dechunk(b"5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n"), b"hello world");
    }
}
