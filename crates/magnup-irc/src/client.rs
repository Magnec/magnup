//! Async IRC connection: TCP/TLS (optionally with a client certificate), registration, CAP
//! negotiation, SASL PLAIN and EXTERNAL, keep-alive.
//!
//! [`connect`] opens one session. It returns a [`ClientHandle`] for sending and a receiver
//! of [`Event`]s. When the session ends, a final [`Event::Disconnected`] is sent and the
//! receiver closes. Reconnecting is the caller's job (see `magnup-core`).

use std::collections::HashSet;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use base64::Engine;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::time::{interval, timeout, Instant, MissedTickBehavior};

use crate::config::{SaslMechanism, ServerConfig};
use crate::encoding::{decode_line, encode_line};
use crate::event::{Event, MessageKind};
use crate::message::Message;
use crate::state::{now_ms, NetworkState};

/// Capabilities we ask for when the server offers them.
const WANTED_CAPS: &[&str] = &[
    "server-time",
    "message-tags",
    "multi-prefix",
    "away-notify",
    "echo-message",
    "account-tag",
    "userhost-in-names",
];

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const PING_EVERY: Duration = Duration::from_secs(60);
/// No data at all for this long means the connection is dead.
const READ_TIMEOUT: Duration = Duration::from_secs(240);
/// Longest line we accept (512 bytes for the message + 8191 for IRCv3 tags).
const MAX_LINE: usize = 8191 + 512;

/// Automatic CTCP replies: at most [ReplyBudget::MAX] in any [ReplyBudget::WINDOW].
#[derive(Default)]
struct ReplyBudget {
    start: Option<Instant>,
    used: u32,
}

impl ReplyBudget {
    const MAX: u32 = 4;
    const WINDOW: Duration = Duration::from_secs(10);

    fn allow(&mut self, now: Instant) -> bool {
        match self.start {
            Some(t) if now.duration_since(t) < Self::WINDOW => {
                if self.used >= Self::MAX {
                    return false;
                }
                self.used += 1;
            }
            _ => {
                self.start = Some(now);
                self.used = 1;
            }
        }
        true
    }
}

/// One step of reading a line of at most [MAX_LINE] bytes into `buf` (never more is held).
/// `Ok(true)`: `buf` holds a whole line. `Ok(false)`: more is to come, or an overlong line
/// was dropped; the rest of a dropped line, up to its newline, is dropped too (`skipping`)
/// rather than read as a line of its own. Partial reads stay in `buf`, so it can be used
/// in `select!`.
async fn read_line_step<R: AsyncBufRead + Unpin>(r: &mut R, buf: &mut Vec<u8>, skipping: &mut bool) -> Result<bool, String> {
    let room = (MAX_LINE + 1).saturating_sub(buf.len()).max(1) as u64;
    let n = (&mut *r).take(room).read_until(b'\n', buf).await.map_err(|e| e.to_string())?;
    if n == 0 {
        return Err("connection closed by server".into());
    }
    if buf.ends_with(b"\n") {
        if *skipping {
            *skipping = false;
            buf.clear();
            return Ok(false);
        }
        return Ok(true);
    }
    if buf.len() > MAX_LINE {
        buf.clear();
        *skipping = true;
    }
    Ok(false)
}
/// Bytes of text per PRIVMSG before we split, leaving room for the prefix the server adds.
const MAX_TEXT_BYTES: usize = 400;

#[derive(Debug, thiserror::Error)]
pub enum ConnectError {
    #[error("could not resolve or reach {0}: {1}")]
    Io(String, std::io::Error),
    #[error("connection to {0} timed out")]
    Timeout(String),
    #[error("TLS error: {0}")]
    Tls(String),
}

enum Command {
    Send(Message),
    Quit(Option<String>),
    /// Our Magnup profile picture id, shared with other Magnup users (karar 0043).
    SetAvatar(Option<String>),
}

/// A picture id: 16–64 lowercase hex characters (the server's content hash).
pub fn valid_avatar_id(id: &str) -> bool {
    (16..=64).contains(&id.len()) && id.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

/// The IRCv3 client tag that carries a Magnup profile picture id (karar 0043).
pub const AVATAR_TAG: &str = "+magnup.com/avatar";

/// Handle for sending to a live connection. Cheap to clone.
#[derive(Clone)]
pub struct ClientHandle {
    tx: mpsc::UnboundedSender<Command>,
    state: Arc<RwLock<NetworkState>>,
}

impl ClientHandle {
    /// Sends a raw message. Returns false if the connection is gone.
    pub fn send(&self, msg: Message) -> bool {
        self.tx.send(Command::Send(msg)).is_ok()
    }

    /// Sends a chat message, split into several lines if it is long.
    pub fn privmsg(&self, target: &str, text: &str) -> bool {
        split_text(text)
            .into_iter()
            .all(|part| self.send(Message::new("PRIVMSG", vec![target.into(), part])))
    }

    pub fn notice(&self, target: &str, text: &str) -> bool {
        split_text(text)
            .into_iter()
            .all(|part| self.send(Message::new("NOTICE", vec![target.into(), part])))
    }

    pub fn action(&self, target: &str, text: &str) -> bool {
        self.send(Message::new(
            "PRIVMSG",
            vec![target.into(), format!("\x01ACTION {text}\x01")],
        ))
    }

    pub fn join(&self, channel: &str, key: Option<&str>) -> bool {
        let mut params = vec![channel.to_string()];
        if let Some(k) = key {
            params.push(k.to_string());
        }
        self.send(Message::new("JOIN", params))
    }

    pub fn part(&self, channel: &str, reason: Option<&str>) -> bool {
        let mut params = vec![channel.to_string()];
        if let Some(r) = reason {
            params.push(r.to_string());
        }
        self.send(Message::new("PART", params))
    }

    /// Shares this profile picture id with other Magnup users on the network: as a tag on
    /// our messages where the server has message-tags, otherwise when asked (CTCP
    /// MAGNUPPROFILE). None stops sharing.
    pub fn set_avatar(&self, id: Option<String>) -> bool {
        self.tx.send(Command::SetAvatar(id)).is_ok()
    }

    pub fn quit(&self, reason: Option<&str>) {
        let _ = self.tx.send(Command::Quit(reason.map(str::to_string)));
    }

    /// A snapshot of the current network state (nick, channels, members).
    pub fn state(&self) -> NetworkState {
        self.state.read().expect("state lock poisoned").clone()
    }

    pub fn is_connected(&self) -> bool {
        !self.tx.is_closed()
    }
}

trait Stream: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Stream for T {}

/// Opens a connection and starts registration in a background task.
pub async fn connect(config: ServerConfig) -> Result<(ClientHandle, mpsc::UnboundedReceiver<Event>), ConnectError> {
    let addr = format!("{}:{}", config.host, config.port);
    let tcp = match timeout(CONNECT_TIMEOUT, TcpStream::connect(&addr)).await {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => return Err(ConnectError::Io(addr, e)),
        Err(_) => return Err(ConnectError::Timeout(addr)),
    };
    let _ = tcp.set_nodelay(true);

    let stream: Box<dyn Stream> = if config.tls {
        Box::new(tls_wrap(tcp, &config).await?)
    } else {
        Box::new(tcp)
    };

    let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
    let (ev_tx, ev_rx) = mpsc::unbounded_channel();
    let state = Arc::new(RwLock::new(NetworkState::new(&config.nick)));
    let handle = ClientHandle {
        tx: cmd_tx,
        state: state.clone(),
    };

    tokio::spawn(async move {
        let mut session = Session::new(config, state, ev_tx.clone());
        let error = session.run(stream, cmd_rx).await.err();
        let _ = ev_tx.send(Event::Disconnected { error });
    });

    Ok((handle, ev_rx))
}

async fn tls_wrap(
    tcp: TcpStream,
    config: &ServerConfig,
) -> Result<tokio_rustls::client::TlsStream<TcpStream>, ConnectError> {
    // `ring` is used instead of `aws-lc-rs` because it cross-compiles to Android, iOS and
    // Windows without CMake/NASM. rustls marks it deprecated only for lacking post-quantum
    // key exchange; revisit when building the mobile apps (see docs/ILK-TUR.md).
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let builder = rustls::ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .map_err(|e| ConnectError::Tls(e.to_string()))?;
    let wants_cert = if config.tls_insecure {
        builder
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(insecure::NoVerifier(provider)))
    } else {
        let roots = rustls::RootCertStore {
            roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
        };
        builder.with_root_certificates(roots)
    };
    // CertFP: present the client certificate when we have both halves of it.
    let tls_config = match (&config.client_cert, &config.client_key) {
        (Some(cert), Some(key)) => {
            let (chain, key) = crate::certfp::load(cert, key)
                .map_err(|e| ConnectError::Tls(format!("istemci sertifikası kullanılamadı: {e}")))?;
            wants_cert
                .with_client_auth_cert(chain, key)
                .map_err(|e| ConnectError::Tls(format!("istemci sertifikası kullanılamadı: {e}")))?
        }
        _ => wants_cert.with_no_client_auth(),
    };
    let name = rustls::pki_types::ServerName::try_from(config.host.clone())
        .map_err(|e| ConnectError::Tls(format!("invalid server name: {e}")))?;
    let connector = tokio_rustls::TlsConnector::from(Arc::new(tls_config));
    match timeout(CONNECT_TIMEOUT, connector.connect(name, tcp)).await {
        Ok(Ok(s)) => Ok(s),
        Ok(Err(e)) => Err(ConnectError::Tls(e.to_string())),
        Err(_) => Err(ConnectError::Timeout(config.host.clone())),
    }
}

struct Session {
    config: ServerConfig,
    state: Arc<RwLock<NetworkState>>,
    events: mpsc::UnboundedSender<Event>,
    caps_available: HashSet<String>,
    caps_enabled: HashSet<String>,
    cap_ls_done: bool,
    cap_ended: bool,
    nick_attempt: usize,
    outbox: Vec<Message>,
    last_ping: Option<(String, Instant)>,
    /// Our profile picture id (karar 0043).
    avatar: Option<String>,
    /// People asked for their picture this session (folded), and when we last asked.
    profile_asked: HashSet<String>,
    last_profile_ask: Option<Instant>,
    ctcp_budget: ReplyBudget,
    /// SASL mechanisms the server offers (`sasl=PLAIN,EXTERNAL` in CAP LS, or 908).
    sasl_mechs: Option<Vec<String>>,
    /// SHA-256 fingerprint of the configured client certificate, for hints.
    cert_fp: Option<String>,
    /// When we last sent OPER, and whether we added a placeholder password to it.
    oper_sent: Option<(Instant, bool)>,
    /// Our `nick!user@host` as the welcome (001) line gave it.
    own_mask: Option<String>,
}

impl Session {
    fn new(config: ServerConfig, state: Arc<RwLock<NetworkState>>, events: mpsc::UnboundedSender<Event>) -> Session {
        Session {
            state,
            events,
            caps_available: HashSet::new(),
            caps_enabled: HashSet::new(),
            cap_ls_done: false,
            cap_ended: false,
            nick_attempt: 0,
            outbox: Vec::new(),
            last_ping: None,
            avatar: None,
            profile_asked: HashSet::new(),
            last_profile_ask: None,
            ctcp_budget: ReplyBudget::default(),
            sasl_mechs: None,
            cert_fp: config
                .client_cert
                .as_deref()
                .and_then(|c| crate::certfp::fingerprints(c).ok())
                .map(|f| f.sha256),
            oper_sent: None,
            own_mask: None,
            config,
        }
    }

    fn emit(&self, e: Event) {
        let _ = self.events.send(e);
    }

    fn queue(&mut self, command: &str, params: &[&str]) {
        self.outbox
            .push(Message::new(command, params.iter().map(|s| s.to_string()).collect()));
    }

    async fn flush<W: AsyncWrite + Unpin>(&mut self, w: &mut W) -> std::io::Result<()> {
        for msg in std::mem::take(&mut self.outbox) {
            let mut bytes = encode_line(&msg.to_line(), self.config.encoding);
            bytes.extend_from_slice(b"\r\n");
            w.write_all(&bytes).await?;
        }
        w.flush().await
    }

    async fn run(
        &mut self,
        stream: Box<dyn Stream>,
        mut commands: mpsc::UnboundedReceiver<Command>,
    ) -> Result<(), String> {
        let (read_half, mut writer) = tokio::io::split(stream);
        let mut reader = BufReader::new(read_half);
        self.emit(Event::Connected);
        self.warn_about_cert();

        // Registration. CAP LS first so the server waits for CAP END before finishing.
        self.queue("CAP", &["LS", "302"]);
        if let Some(pass) = self.config.password.clone() {
            self.queue("PASS", &[&pass]);
        }
        let nick = self.config.nick.clone();
        let (user, real) = (self.config.username.clone(), self.config.realname.clone());
        self.queue("NICK", &[&nick]);
        self.queue("USER", &[&user, "0", "*", &real]);
        self.flush(&mut writer).await.map_err(|e| e.to_string())?;

        let mut ping_timer = interval(PING_EVERY);
        ping_timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
        ping_timer.tick().await; // first tick fires immediately
        let mut buf: Vec<u8> = Vec::with_capacity(1024);
        let mut skipping = false;
        let mut last_read = Instant::now();

        loop {
            tokio::select! {
                read = read_line_step(&mut reader, &mut buf, &mut skipping) => {
                    match read {
                        Ok(false) => last_read = Instant::now(),
                        Ok(true) => {
                            last_read = Instant::now();
                            let line = decode_line(trim_crlf(&buf), self.config.encoding);
                            buf.clear();
                            if let Ok(msg) = Message::parse(&line) {
                                if self.handle(&msg) {
                                    self.flush(&mut writer).await.map_err(|e| e.to_string())?;
                                    return Err(format!("server error: {}", msg.param(0).unwrap_or("")));
                                }
                            }
                            self.flush(&mut writer).await.map_err(|e| e.to_string())?;
                        }
                        Err(e) => return Err(e),
                    }
                }
                cmd = commands.recv() => {
                    match cmd {
                        Some(Command::Send(mut msg)) => {
                            self.prepare_oper(&mut msg);
                            self.local_echo(&msg);
                            self.tag_avatar(&mut msg);
                            self.outbox.push(msg);
                            self.flush(&mut writer).await.map_err(|e| e.to_string())?;
                        }
                        Some(Command::SetAvatar(id)) => {
                            self.avatar = id.filter(|i| valid_avatar_id(i));
                        }
                        Some(Command::Quit(reason)) => {
                            let reason = reason.unwrap_or_else(|| "Magnup".to_string());
                            self.queue("QUIT", &[&reason]);
                            let _ = self.flush(&mut writer).await;
                            let _ = writer.shutdown().await;
                            return Ok(());
                        }
                        // Every handle was dropped: close quietly.
                        None => {
                            self.queue("QUIT", &["Magnup"]);
                            let _ = self.flush(&mut writer).await;
                            return Ok(());
                        }
                    }
                }
                _ = ping_timer.tick() => {
                    if last_read.elapsed() > READ_TIMEOUT {
                        return Err("ping timeout".into());
                    }
                    let token = format!("magnup-{}", now_ms());
                    self.queue("PING", &[&token]);
                    self.last_ping = Some((token, Instant::now()));
                    self.flush(&mut writer).await.map_err(|e| e.to_string())?;
                }
            }
        }
    }

    /// Handles one incoming message. Returns true if the server sent ERROR (session over).
    fn handle(&mut self, msg: &Message) -> bool {
        match msg.command.as_str() {
            "PING" => {
                let token = msg.param(0).unwrap_or("").to_string();
                self.queue("PONG", &[&token]);
                return false;
            }
            "PONG" => {
                let token = msg.params.last().map(String::as_str).unwrap_or("");
                if let Some((expected, sent)) = &self.last_ping {
                    if token == expected {
                        self.emit(Event::Latency {
                            ms: sent.elapsed().as_millis() as u64,
                        });
                        self.last_ping = None;
                    }
                }
                return false;
            }
            "CAP" => {
                self.handle_cap(msg);
                return false;
            }
            "AUTHENTICATE" => {
                if msg.param(0) == Some("+") {
                    match self.sasl_mechanism() {
                        // EXTERNAL: the certificate says who we are; an empty authzid.
                        Some(SaslMechanism::External) => self.queue("AUTHENTICATE", &["+"]),
                        _ => self.send_sasl_plain(),
                    }
                }
                return false;
            }
            "900" => {
                // :server 900 me nick!user@host account :You are now logged in as account
                let account = msg.param(2).unwrap_or("").to_string();
                let how = self.sasl_mechanism().unwrap_or_default().name();
                self.emit(Event::ServerText {
                    text: format!("SASL ({how}): \u{201c}{account}\u{201d} hesabıyla giriş yapıldı."),
                });
                return false;
            }
            "903" => {
                self.end_cap();
                return false;
            }
            "908" => {
                // RPL_SASLMECHS comes before 904; remember the list for the error text.
                let list = msg.param(1).unwrap_or("");
                self.sasl_mechs = Some(list.split(',').map(|m| m.trim().to_ascii_uppercase()).filter(|m| !m.is_empty()).collect());
                return false;
            }
            "902" | "904" | "905" | "906" | "907" => {
                if msg.command == "907" {
                    self.emit(Event::ServerText {
                        text: "SASL: bu bağlantıda zaten giriş yapılmış.".into(),
                    });
                } else {
                    let message = self.sasl_failure_text(&msg.command);
                    self.emit(Event::Error { message });
                }
                self.end_cap();
                return false;
            }
            "432" | "433" | "436" if !self.is_registered() => {
                self.try_next_nick();
                return false;
            }
            "PRIVMSG" => {
                self.answer_ctcp(msg);
                self.ask_profile(msg);
            }
            _ => {}
        }

        let hint = self.numeric_hint(msg);
        let was_registered = self.is_registered();
        let events = self.state.write().expect("state lock poisoned").apply(msg);
        if !was_registered && self.is_registered() {
            // A server that ignores CAP never sends CAP replies; make sure we are not stuck.
            self.cap_ended = true;
            if !self.config.autojoin.is_empty() {
                let list = self.config.autojoin.join(",");
                self.queue("JOIN", &[&list]);
            }
            let mut enabled: Vec<String> = self.caps_enabled.iter().cloned().collect();
            enabled.sort();
            self.emit(Event::Caps { enabled });
            // Measure latency right away instead of waiting for the first timer tick.
            let token = format!("magnup-{}", now_ms());
            self.queue("PING", &[&token]);
            self.last_ping = Some((token, Instant::now()));
        }
        for e in events {
            // Ask for the channel's modes (324) right after we join it.
            if let Event::Join {
                channel, is_self: true, ..
            } = &e
            {
                let c = channel.clone();
                self.queue("MODE", &[&c]);
            }
            self.emit(e);
        }
        if let Some(message) = hint {
            self.emit(Event::Error { message });
        }
        msg.command == "ERROR"
    }

    fn is_registered(&self) -> bool {
        self.state.read().expect("state lock poisoned").registered
    }

    fn handle_cap(&mut self, msg: &Message) {
        // :server CAP * LS [*] :cap1 cap2=value ...
        let sub = msg.param(1).unwrap_or("").to_ascii_uppercase();
        let list = msg.params.last().cloned().unwrap_or_default();
        match sub.as_str() {
            "LS" => {
                for item in list.split(' ').filter(|s| !s.is_empty()) {
                    let (name, value) = item.split_once('=').unwrap_or((item, ""));
                    self.caps_available.insert(name.to_string());
                    if name == "sasl" && !value.is_empty() {
                        self.sasl_mechs = Some(value.split(',').map(|m| m.to_ascii_uppercase()).collect());
                    }
                }
                let more = msg.params.len() >= 4 && msg.param(2) == Some("*");
                if !more && !self.cap_ls_done {
                    self.cap_ls_done = true;
                    let mut req: Vec<&str> = WANTED_CAPS
                        .iter()
                        .copied()
                        .filter(|c| self.caps_available.contains(*c))
                        .collect();
                    if self.sasl_usable() {
                        req.push("sasl");
                    }
                    if req.is_empty() {
                        self.end_cap();
                    } else {
                        let joined = req.join(" ");
                        self.queue("CAP", &["REQ", &joined]);
                    }
                }
            }
            "ACK" => {
                for c in list.split(' ').filter(|s| !s.is_empty()) {
                    if let Some(removed) = c.strip_prefix('-') {
                        self.caps_enabled.remove(removed);
                    } else {
                        self.caps_enabled.insert(c.to_string());
                    }
                }
                if self.caps_enabled.contains("sasl") && !self.cap_ended {
                    if let Some(m) = self.sasl_mechanism() {
                        self.queue("AUTHENTICATE", &[m.name()]);
                    } else {
                        self.end_cap();
                    }
                } else {
                    self.end_cap();
                }
            }
            "NAK" => self.end_cap(),
            _ => {}
        }
    }

    fn sasl_mechanism(&self) -> Option<SaslMechanism> {
        self.config.sasl.as_ref().map(|s| s.mechanism)
    }

    /// Whether to ask for SASL after CAP LS. Explains in the server window why not when
    /// SASL is set up but cannot work on this connection.
    fn sasl_usable(&mut self) -> bool {
        let Some(mech) = self.sasl_mechanism() else { return false };
        let why_not = if !self.caps_available.contains("sasl") {
            Some("Sunucu SASL desteklemiyor; hesapsız devam ediliyor.".to_string())
        } else if mech == SaslMechanism::External && !self.config.uses_client_cert() {
            Some(if !self.config.tls {
                "SASL EXTERNAL için TLS gerekir (sertifika yalnız güvenli bağlantıda gönderilir); hesapsız devam ediliyor.".to_string()
            } else if self.config.client_cert.is_none() {
                "SASL EXTERNAL için bir istemci sertifikası gerekir (ağ ayarları → İstemci sertifikası); hesapsız devam ediliyor.".to_string()
            } else {
                "SASL EXTERNAL: sertifikanın özel anahtarı bulunamadı; hesapsız devam ediliyor.".to_string()
            })
        } else if self.sasl_mechs.as_ref().is_some_and(|m| !m.iter().any(|x| x == mech.name())) {
            Some(format!(
                "Sunucu SASL {} yöntemini desteklemiyor (desteklenenler: {}); hesapsız devam ediliyor.",
                mech.name(),
                self.sasl_mechs.as_ref().map(|m| m.join(", ")).unwrap_or_default()
            ))
        } else {
            None
        };
        match why_not {
            Some(message) => {
                self.emit(Event::Error { message });
                false
            }
            None => true,
        }
    }

    /// Turkish text for SASL failure numerics 902–906.
    fn sasl_failure_text(&self, numeric: &str) -> String {
        let external = self.sasl_mechanism() == Some(SaslMechanism::External);
        let rest = "hesapsız devam ediliyor.";
        match numeric {
            "902" => format!("SASL: bu hesap kilitli ya da şu an kullanılamıyor (902); {rest}"),
            "904" if external => {
                let mut t = "SASL EXTERNAL girişi başarısız (904): sertifikan bu ağda bir hesaba kayıtlı değil. \
                             Bir kez parolayla giriş yapıp /msg NickServ CERT ADD yaz"
                    .to_string();
                if let Some(fp) = &self.cert_fp {
                    t.push_str(&format!(" (parmak izin: {fp})"));
                }
                if let Some(m) = &self.sasl_mechs {
                    t.push_str(&format!("; sunucunun desteklediği yöntemler: {}", m.join(", ")));
                }
                format!("{t}. {}", capitalize(rest))
            }
            "904" => {
                let mut t = "SASL girişi başarısız (904): hesap adı ya da parola yanlış".to_string();
                if let Some(m) = &self.sasl_mechs {
                    t.push_str(&format!(" ya da yöntem desteklenmiyor (desteklenenler: {})", m.join(", ")));
                }
                format!("{t}; {rest}")
            }
            "905" => format!("SASL: gönderilen giriş bilgisi çok uzun (905); {rest}"),
            "906" => format!("SASL girişi yarıda kesildi (906); {rest}"),
            _ => format!("SASL girişi başarısız ({numeric}); {rest}"),
        }
    }

    /// Says once, at the start, when a configured client certificate will not be sent.
    fn warn_about_cert(&self) {
        if self.config.client_cert.is_none() {
            return;
        }
        let message = if !self.config.tls {
            "İstemci sertifikası yalnız TLS bağlantıda gönderilir; bu ağda TLS kapalı olduğu için sertifikasız bağlanıldı."
        } else if self.config.client_key.is_none() {
            "İstemci sertifikasının özel anahtarı anahtarlıkta bulunamadı; sertifikasız bağlanıldı. Ağ ayarlarından sertifikayı yeniden içe aktar ya da yenisini oluştur."
        } else {
            return;
        };
        self.emit(Event::Error { message: message.into() });
    }

    /// `/oper ad` without a password: when we present a client certificate, add a
    /// placeholder password. InspIRCd 3 refuses OPER with one parameter, and UnrealIRCd,
    /// Ergo and InspIRCd 4 (`nopassword`) ignore the password of a certificate-only oper
    /// block, so `OPER ad *` works everywhere `OPER ad` does (docs/IRC-SERTIFIKA.md).
    fn prepare_oper(&mut self, msg: &mut Message) {
        if !msg.command.eq_ignore_ascii_case("OPER") {
            return;
        }
        let placeholder = msg.params.len() == 1 && self.config.uses_client_cert();
        if placeholder {
            msg.params.push("*".into());
        }
        self.oper_sent = Some((Instant::now(), placeholder));
    }

    /// A Turkish explanation to show after some numerics (491, 464).
    fn numeric_hint(&mut self, msg: &Message) -> Option<String> {
        match msg.command.as_str() {
            "001" => {
                // "Welcome to the X Network nick!user@host" (UnrealIRCd, InspIRCd, Ergo).
                let last = msg.params.last().and_then(|t| t.split(' ').next_back()).unwrap_or("");
                if last.contains('!') && last.contains('@') {
                    self.own_mask = Some(last.to_string());
                }
                None
            }
            "491" => Some(self.no_oper_host_text()),
            "464" if !self.is_registered() => Some(
                "Sunucu parolası yanlış ya da eksik (464). Ağ ayarlarındaki \u{201c}Sunucu parolası\u{201d} alanını kontrol et."
                    .into(),
            ),
            "464" => {
                let recent = self.oper_sent.is_some_and(|(t, _)| t.elapsed() < Duration::from_secs(60));
                let placeholder = self.oper_sent.is_some_and(|(_, p)| p);
                if !recent {
                    return None;
                }
                let fp = match (&self.cert_fp, self.config.uses_client_cert()) {
                    (Some(fp), true) => format!(" (SHA-256: {fp})"),
                    _ => String::new(),
                };
                Some(if placeholder {
                    // Ergo answers a wrong certificate with 464 too.
                    format!(
                        "Oper girişi reddedildi (464): sertifikan bu oper kaydındakiyle eşleşmiyor ya da kayıt \
                         sertifikaya ek olarak parola da istiyor (Solanum ve InspIRCd 3 böyledir). Parmak izinin{fp} \
                         yöneticinin yazdığıyla aynı olduğunu kontrol et; kayıt parola istiyorsa /oper ad parola yaz."
                    )
                } else if !fp.is_empty() {
                    format!(
                        "Oper girişi reddedildi (464): parola yanlış ya da sertifikan bu oper kaydındakiyle eşleşmiyor. \
                         Adı, parolayı ve parmak izini{fp} kontrol et."
                    )
                } else {
                    "Oper parolası yanlış (464). Adı ve parolayı kontrol et: /oper ad parola.".into()
                })
            }
            _ => None,
        }
    }

    fn no_oper_host_text(&self) -> String {
        let st = self.state.read().expect("state lock poisoned");
        let me = st.me.clone();
        let host = st
            .host_of(&me)
            .map(str::to_string)
            .or_else(|| self.own_mask.as_ref().and_then(|m| m.split_once('!')).map(|(_, uh)| uh.to_string()));
        drop(st);
        let mut t = String::from(
            "Oper girişi reddedildi (491): sunucuda adresin ya da sertifikan için bir oper kaydı yok. \
             Ağ yöneticisinin oper bloğuna",
        );
        match &host {
            Some(h) => t.push_str(&format!(" adresini ({h})")),
            None => t.push_str(" adresini"),
        }
        match (&self.cert_fp, self.config.uses_client_cert()) {
            (Some(fp), true) => t.push_str(&format!(" ya da sertifika parmak izini (SHA-256: {fp})")),
            _ => t.push_str(" ya da sertifika parmak izini"),
        }
        t.push_str(" ekleyip yapılandırmayı yeniden yüklemesi (/rehash) gerekir.");
        if host.is_none() {
            t.push_str(&format!(" Sunucunun gördüğü adresi öğrenmek için /whois {me} yaz."));
        } else {
            t.push_str(" Gizlenmiş (cloak) bir adres görüyorsan gerçek adresin /whois ile çıkar.");
        }
        if self.cert_fp.is_none() {
            t.push_str(" Parolasız, sertifikayla oper olmak için ağ ayarlarında bir istemci sertifikası oluşturabilirsin.");
        } else if !self.config.tls {
            t.push_str(" Sertifikan var ama bu bağlantıda TLS kapalı olduğu için gönderilmedi.");
        } else if !self.config.uses_client_cert() {
            t.push_str(" Sertifikanın özel anahtarı bulunamadığı için sertifika gönderilmedi.");
        }
        t
    }

    fn end_cap(&mut self) {
        if !self.cap_ended {
            self.cap_ended = true;
            self.queue("CAP", &["END"]);
        }
    }

    fn send_sasl_plain(&mut self) {
        let Some(sasl) = self.config.sasl.clone() else {
            self.queue("AUTHENTICATE", &["*"]);
            return;
        };
        let payload = format!("{0}\0{0}\0{1}", sasl.account, sasl.password);
        let encoded = base64::engine::general_purpose::STANDARD.encode(payload.as_bytes());
        // AUTHENTICATE payloads are sent in 400-byte chunks; an exact multiple ends with "+".
        let bytes = encoded.as_bytes();
        for chunk in bytes.chunks(400) {
            let s = String::from_utf8_lossy(chunk).to_string();
            self.queue("AUTHENTICATE", &[&s]);
        }
        if bytes.len() % 400 == 0 {
            self.queue("AUTHENTICATE", &["+"]);
        }
    }

    fn try_next_nick(&mut self) {
        let next = match self.config.alt_nicks.get(self.nick_attempt) {
            Some(n) => n.clone(),
            None => format!("{}{}", self.config.nick, (now_ms() % 1000) as u16),
        };
        self.nick_attempt += 1;
        self.state.write().expect("state lock poisoned").me = next.clone();
        self.queue("NICK", &[&next]);
    }

    fn answer_ctcp(&mut self, msg: &Message) {
        let (Some(from), Some(target), Some(text)) = (msg.source_nick(), msg.param(0), msg.param(1)) else {
            return;
        };
        let Some(inner) = text.strip_prefix('\x01') else { return };
        // Only requests sent to us, not to a channel (one channel CTCP would make every
        // Magnup user there reply at once), and only a few replies at a time, so others
        // cannot get us thrown off the network for flooding.
        if self.state.read().expect("state lock poisoned").is_channel(target) {
            return;
        }

        let inner = inner.strip_suffix('\x01').unwrap_or(inner);
        let (cmd, rest) = inner.split_once(' ').unwrap_or((inner, ""));
        let reply = match cmd.to_ascii_uppercase().as_str() {
            "VERSION" => format!("\x01VERSION Magnup {}\x01", env!("CARGO_PKG_VERSION")),
            "PING" => format!("\x01PING {rest}\x01"),
            "MAGNUPPROFILE" => match &self.avatar {
                Some(id) => format!("\x01MAGNUPPROFILE avatar={id}\x01"),
                None => return,
            },
            _ => return,
        };
        if !self.ctcp_budget.allow(Instant::now()) {
            return;
        }
        let from = from.to_string();
        self.queue("NOTICE", &[&from, &reply]);
    }

    /// Our chat lines carry our picture id where the server passes client tags.
    fn tag_avatar(&self, msg: &mut Message) {
        let Some(id) = &self.avatar else { return };
        if msg.command != "PRIVMSG" || !self.caps_enabled.contains("message-tags") {
            return;
        }
        if msg.param(1).is_some_and(|t| t.starts_with('\x01') && !t.starts_with("\x01ACTION")) {
            return;
        }
        if !msg.tags.iter().any(|(k, _)| k == AVATAR_TAG) {
            msg.tags.push((AVATAR_TAG.to_string(), Some(id.clone())));
        }
    }

    /// Without message-tags nobody's lines carry a picture id, so when someone writes to
    /// us privately we ask them once (a Magnup app answers, others ignore it). At most
    /// one question every 5 seconds; channels are not asked, to keep them quiet.
    fn ask_profile(&mut self, msg: &Message) {
        if self.caps_enabled.contains("message-tags") || !self.is_registered() {
            return;
        }
        let (Some(from), Some(target), Some(text)) = (msg.source_nick(), msg.param(0), msg.param(1)) else { return };
        if text.starts_with('\x01') && !text.starts_with("\x01ACTION") {
            return;
        }
        let st = self.state.read().expect("state lock poisoned");
        if st.is_channel(target) || st.fold(from) == st.fold(&st.me) {
            return;
        }
        let key = st.fold(from);
        drop(st);
        if self.profile_asked.contains(&key) || self.last_profile_ask.is_some_and(|t| t.elapsed() < Duration::from_secs(5)) {
            return;
        }
        self.profile_asked.insert(key);
        self.last_profile_ask = Some(Instant::now());
        let from = from.to_string();
        self.queue("PRIVMSG", &[&from, "\x01MAGNUPPROFILE\x01"]);
    }

    /// Without `echo-message` the server does not send our own messages back,
    /// so we show them ourselves.
    fn local_echo(&self, msg: &Message) {
        if self.caps_enabled.contains("echo-message") || !matches!(msg.command.as_str(), "PRIVMSG" | "NOTICE") {
            return;
        }
        let (Some(target), Some(text)) = (msg.param(0), msg.param(1)) else {
            return;
        };
        let mut kind = if msg.command == "NOTICE" {
            MessageKind::Notice
        } else {
            MessageKind::Privmsg
        };
        let mut text = text.to_string();
        if let Some(rest) = text.strip_prefix("\x01ACTION ") {
            kind = MessageKind::Action;
            text = rest.trim_end_matches('\x01').to_string();
        } else if text.starts_with('\x01') {
            return;
        }
        let st = self.state.read().expect("state lock poisoned");
        let buffer = st
            .channel(target)
            .map(|c| c.name.clone())
            .unwrap_or_else(|| target.to_string());
        self.emit(Event::Message {
            buffer,
            from: st.me.clone(),
            text,
            kind,
            is_self: true,
            server_time: None,
            received_ms: now_ms(),
            msgid: None,
            reply_to: msg.tag("+draft/reply").map(str::to_string),
        });
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

fn trim_crlf(buf: &[u8]) -> &[u8] {
    let mut end = buf.len();
    while end > 0 && (buf[end - 1] == b'\n' || buf[end - 1] == b'\r') {
        end -= 1;
    }
    &buf[..end]
}

/// Splits long text into parts of at most [`MAX_TEXT_BYTES`] bytes, preferring spaces
/// and never cutting inside a UTF-8 character. Newlines also start a new part.
pub(crate) fn split_text(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    for line in text
        .split('\n')
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.is_empty())
    {
        let mut rest = line;
        while rest.len() > MAX_TEXT_BYTES {
            let mut cut = MAX_TEXT_BYTES;
            while !rest.is_char_boundary(cut) {
                cut -= 1;
            }
            if let Some(space) = rest[..cut].rfind(' ').filter(|&i| i > MAX_TEXT_BYTES / 2) {
                cut = space;
            }
            parts.push(rest[..cut].to_string());
            rest = rest[cut..].trim_start_matches(' ');
        }
        if !rest.is_empty() {
            parts.push(rest.to_string());
        }
    }
    parts
}

mod insecure {
    //! Certificate verifier that accepts anything. Only reachable when
    //! `ServerConfig::tls_insecure` is set, for local test servers with self-signed certs.

    use std::sync::Arc;

    use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
    use rustls::crypto::{verify_tls12_signature, verify_tls13_signature, CryptoProvider};
    use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
    use rustls::{DigitallySignedStruct, Error, SignatureScheme};

    #[derive(Debug)]
    pub struct NoVerifier(pub Arc<CryptoProvider>);

    impl ServerCertVerifier for NoVerifier {
        fn verify_server_cert(
            &self,
            _end_entity: &CertificateDer<'_>,
            _intermediates: &[CertificateDer<'_>],
            _server_name: &ServerName<'_>,
            _ocsp: &[u8],
            _now: UnixTime,
        ) -> Result<ServerCertVerified, Error> {
            Ok(ServerCertVerified::assertion())
        }

        fn verify_tls12_signature(
            &self,
            message: &[u8],
            cert: &CertificateDer<'_>,
            dss: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, Error> {
            verify_tls12_signature(message, cert, dss, &self.0.signature_verification_algorithms)
        }

        fn verify_tls13_signature(
            &self,
            message: &[u8],
            cert: &CertificateDer<'_>,
            dss: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, Error> {
            verify_tls13_signature(message, cert, dss, &self.0.signature_verification_algorithms)
        }

        fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
            self.0.signature_verification_algorithms.supported_schemes()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctcp_replies_are_limited() {
        let mut b = ReplyBudget::default();
        let t = Instant::now();
        for _ in 0..ReplyBudget::MAX {
            assert!(b.allow(t));
        }
        assert!(!b.allow(t + Duration::from_secs(1)));
        assert!(b.allow(t + ReplyBudget::WINDOW));
    }

    #[tokio::test]
    async fn an_endless_line_is_dropped_with_its_tail() {
        let mut data = vec![b'a'; MAX_LINE * 3];
        data.extend_from_slice(b"PRIVMSG #x :injected\r\nPING :ok\r\n");
        let mut r = BufReader::with_capacity(512, &data[..]);
        let (mut buf, mut skipping) = (Vec::new(), false);
        let mut lines = Vec::new();
        let mut most = 0;
        loop {
            match read_line_step(&mut r, &mut buf, &mut skipping).await {
                Ok(true) => {
                    lines.push(String::from_utf8_lossy(trim_crlf(&buf)).to_string());
                    buf.clear();
                }
                Ok(false) => {}
                Err(_) => break,
            }
            most = most.max(buf.len());
        }
        assert!(most <= MAX_LINE + 1, "buffer grew to {most}");
        assert_eq!(lines, vec!["PING :ok".to_string()]);
    }

    #[test]
    fn short_text_is_one_part() {
        assert_eq!(split_text("merhaba"), vec!["merhaba"]);
    }

    #[test]
    fn newlines_split() {
        assert_eq!(split_text("bir\r\niki\n\nüç"), vec!["bir", "iki", "üç"]);
    }

    #[test]
    fn long_text_splits_on_space_and_char_boundary() {
        let word = "ğüşıöç "; // multi-byte characters
        let text = word.repeat(100);
        let parts = split_text(&text);
        assert!(parts.len() > 1);
        for p in &parts {
            assert!(p.len() <= MAX_TEXT_BYTES);
        }
        assert_eq!(parts.join(" ").split_whitespace().count(), 100);
    }
}
