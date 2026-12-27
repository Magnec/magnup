//! Sending verification and reset codes.
//!
//! Four ways, chosen on the setup screen / admin panel (karar 0035):
//! * `none`    — codes go to the server log (and the admin can verify accounts by hand)
//! * `direct`  — magnupd looks up the recipient's mail server (MX) and delivers itself
//! * `postfix` — handed to the local Postfix on 127.0.0.1:25, which queues and retries
//! * `smtp`    — an outside service (Brevo, Zoho, a mail host...)
//!
//! For `direct` and `postfix` magnupd signs the mail with DKIM itself.

use crate::config::SmtpConfig;
use crate::settings::Settings;
use lettre::message::dkim::{DkimConfig, DkimSigningAlgorithm, DkimSigningKey};
use crate::letters::{Letter, Mail};
use lettre::message::header::ContentType;
use lettre::message::{Attachment, Mailbox, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::client::{Tls, TlsParameters};
use lettre::transport::smtp::extension::ClientId;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

pub const DKIM_SELECTOR: &str = "magnup";

enum Transport {
    Log,
    /// Postfix or an outside service.
    Relay(Box<AsyncSmtpTransport<Tokio1Executor>>),
    /// Deliver straight to the recipient's MX.
    Direct { hostname: String },
}

/// Outcome of the last send, shown in the admin panel.
#[derive(Debug, Clone, serde::Serialize)]
pub struct MailStatus {
    pub ok: bool,
    pub to: String,
    pub message: String,
    pub at: i64,
}

pub struct Mailer {
    transport: Transport,
    from: Mailbox,
    dkim: Option<DkimConfig>,
    /// Codes written to the log, newest last (tests, admin "show code").
    last: Mutex<Vec<(String, String)>>,
    pub status: Mutex<Option<MailStatus>>,
    retry_after: Mutex<Vec<Duration>>,
}

/// A code mail that was not taken is tried again after these waits (from the previous
/// try): greylisting mail servers (postgrey: 5 minutes) turn away the first try from a
/// sender they have not seen, and a code is valid for 30 minutes.
const RETRY_AFTER: [Duration; 4] = [Duration::from_secs(60), Duration::from_secs(180), Duration::from_secs(360), Duration::from_secs(600)];

/// The longest one try may take (direct delivery tries several mail servers).
const TRY_LIMIT: Duration = Duration::from_secs(150);

/// Code mails in their own task at once, per server (TUR-24). A task lives up to ~30
/// minutes while it retries; with open registration many sign-ups could otherwise pile
/// them up. Beyond this a code mail gets its first try only (the code is in the log).
pub const MAX_MAIL_TASKS: usize = 200;

/// Counts a code mail task while it lives.
struct TaskSlot(std::sync::Arc<crate::App>);

impl Drop for TaskSlot {
    fn drop(&mut self) {
        self.0.mail_tasks.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// Why a send failed, and whether trying again later can help: a 4xx reply (greylisting,
/// "too many connections"), a timeout or a refused connection can; a 5xx reply cannot.
#[derive(Debug)]
struct Failure {
    msg: String,
    temporary: bool,
}

impl Failure {
    fn temporary(msg: String) -> Failure {
        Failure { msg, temporary: true }
    }

    fn permanent(msg: String) -> Failure {
        Failure { msg, temporary: false }
    }

    fn smtp(e: &lettre::transport::smtp::Error) -> Failure {
        Failure { msg: e.to_string(), temporary: !e.is_permanent() }
    }
}

/// The DKIM private key, created on first use (`data_dir/dkim.pem`, PKCS#1).
pub fn dkim_key(data_dir: &Path) -> Result<String, String> {
    use rsa::pkcs1::{EncodeRsaPrivateKey, LineEnding};
    let path = data_dir.join("dkim.pem");
    if let Ok(pem) = std::fs::read_to_string(&path) {
        return Ok(pem);
    }
    let key = rsa::RsaPrivateKey::new(&mut rsa::rand_core::OsRng, 2048).map_err(|e| e.to_string())?;
    let pem = key.to_pkcs1_pem(LineEnding::LF).map_err(|e| e.to_string())?.to_string();
    std::fs::write(&path, &pem).map_err(|e| format!("{}: {e}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(pem)
}

/// The TXT value to publish at `magnup._domainkey.<domain>`.
pub fn dkim_record(pem: &str) -> Result<String, String> {
    use base64::Engine;
    use rsa::pkcs1::DecodeRsaPrivateKey;
    use rsa::pkcs8::EncodePublicKey;
    let key = rsa::RsaPrivateKey::from_pkcs1_pem(pem).map_err(|e| e.to_string())?;
    let der = key.to_public_key().to_public_key_der().map_err(|e| e.to_string())?;
    Ok(format!("v=DKIM1; k=rsa; p={}", base64::engine::general_purpose::STANDARD.encode(der.as_bytes())))
}

fn relay(s: &SmtpConfig) -> Result<AsyncSmtpTransport<Tokio1Executor>, String> {
    let builder = match s.security.as_str() {
        "tls" => AsyncSmtpTransport::<Tokio1Executor>::relay(&s.host).map_err(|e| e.to_string())?,
        "none" => AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&s.host),
        _ => AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&s.host).map_err(|e| e.to_string())?,
    };
    let mut builder = builder.port(s.port).timeout(Some(Duration::from_secs(30)));
    if !s.username.is_empty() {
        builder = builder.credentials(Credentials::new(s.username.clone(), s.password.clone()));
    }
    Ok(builder.build())
}

impl Mailer {
    pub fn log_only() -> Mailer {
        Mailer {
            transport: Transport::Log,
            from: "Magnup <noreply@localhost>".parse().expect("mailbox"),
            dkim: None,
            last: Mutex::new(Vec::new()),
            status: Mutex::new(None),
            retry_after: Mutex::new(RETRY_AFTER.to_vec()),
        }
    }

    pub fn from_settings(s: &Settings, data_dir: &Path) -> Result<Mailer, String> {
        let m = &s.mail;
        let from_text = format!("{} <{}>", if m.from_name.trim().is_empty() { "Magnup" } else { m.from_name.trim() }, s.from_address());
        let from: Mailbox = from_text.parse().map_err(|e| format!("gönderen adresi: {e}"))?;
        let hostname = s.domain.clone().unwrap_or_else(|| "localhost".into());
        let sign = || -> Result<Option<DkimConfig>, String> {
            let pem = dkim_key(data_dir)?;
            let key = DkimSigningKey::new(&pem, DkimSigningAlgorithm::Rsa).map_err(|e| format!("DKIM: {e}"))?;
            Ok(Some(DkimConfig::default_config(DKIM_SELECTOR.into(), from.email.domain().to_string(), key)))
        };
        let (transport, dkim) = match m.mode.as_str() {
            "direct" => (Transport::Direct { hostname }, sign()?),
            "postfix" => {
                let local = SmtpConfig {
                    host: "127.0.0.1".into(),
                    port: 25,
                    username: String::new(),
                    password: String::new(),
                    from: String::new(),
                    security: "none".into(),
                };
                (Transport::Relay(Box::new(relay(&local)?)), sign()?)
            }
            "smtp" => {
                let smtp = m.smtp.as_ref().ok_or("SMTP bilgileri eksik")?;
                (Transport::Relay(Box::new(relay(smtp)?)), None)
            }
            _ => (Transport::Log, None),
        };
        Ok(Mailer { transport, from, dkim, last: Mutex::new(Vec::new()), status: Mutex::new(None), retry_after: Mutex::new(RETRY_AFTER.to_vec()) })
    }

    /// Codes logged so far are kept when the mail settings change.
    pub fn take_log_from(&self, old: &Mailer) {
        if let (Ok(mut mine), Ok(theirs)) = (self.last.lock(), old.last.lock()) {
            mine.extend(theirs.iter().cloned());
        }
    }

    /// Remembers the newest code for an address (tests, admin "show code").
    fn remember(&self, to: &str, code: &str) {
        if let Ok(mut l) = self.last.lock() {
            l.push((to.to_string(), code.to_string()));
            if l.len() > 200 {
                l.remove(0);
            }
        }
    }

    /// Waits between the tries of a code mail (shortened by tests).
    pub fn set_retry_delays(&self, delays: Vec<Duration>) {
        if let Ok(mut d) = self.retry_after.lock() {
            *d = delays;
        }
    }

    fn retry_delays(&self) -> Vec<Duration> {
        self.retry_after.lock().map(|d| d.clone()).unwrap_or_default()
    }

    pub(crate) fn logs_only(&self) -> bool {
        matches!(self.transport, Transport::Log)
    }

    /// Sends one mail and records the outcome.
    pub async fn send(&self, to: &str, mail: &Mail) -> Result<(), String> {
        self.try_send(to, mail).await.map_err(|f| f.msg)
    }

    /// [`Mailer::send`], telling whether trying again later can help.
    async fn try_send(&self, to: &str, mail: &Mail) -> Result<(), Failure> {
        // A try that hangs (a mail server that never answers) must end: the next one waits.
        let result = match tokio::time::timeout(TRY_LIMIT, self.send_inner(to, mail)).await {
            Ok(r) => r,
            Err(_) => Err(Failure::temporary(tx!("mail.status.timeout"))),
        };
        if let Ok(mut st) = self.status.lock() {
            *st = Some(MailStatus {
                ok: result.is_ok(),
                to: to.to_string(),
                message: match &result {
                    Ok(()) => tx!("mail.status.sent"),
                    Err(f) => f.msg.clone(),
                },
                at: crate::util::now_ms(),
            });
        }
        result
    }

    async fn send_inner(&self, to: &str, mail: &Mail) -> Result<(), Failure> {
        let to_box: Mailbox = to.parse().map_err(|_| Failure::permanent(format!("geçersiz adres: {to}")))?;
        let mut msg = Message::builder()
            .from(self.from.clone())
            .to(to_box.clone())
            .subject(mail.subject.clone())
            .multipart(parts(mail)?)
            .map_err(|e| Failure::permanent(e.to_string()))?;
        if let Some(d) = &self.dkim {
            msg.sign(d);
        }
        match &self.transport {
            Transport::Log => Err(Failure::permanent("e-posta kapalı".into())),
            Transport::Relay(t) => t.send(msg).await.map(|_| ()).map_err(|e| Failure::smtp(&e)),
            Transport::Direct { hostname } => deliver_direct(hostname, to_box.email.domain(), msg).await,
        }
    }

    /// Last logged code for an address (tests, admin panel).
    pub fn last_code(&self, to: &str) -> Option<String> {
        self.last.lock().ok()?.iter().rev().find(|(t, _)| t.eq_ignore_ascii_case(to)).map(|x| x.1.clone())
    }
}

/// The same letter twice: plain text, and HTML with its pictures. Programs show the last
/// one they can.
fn parts(m: &Mail) -> Result<MultiPart, Failure> {
    let mut html = MultiPart::related().singlepart(SinglePart::html(m.html.clone()));
    for p in &m.pictures {
        let kind = ContentType::parse(p.mime).map_err(|e| Failure::permanent(e.to_string()))?;
        html = html.singlepart(Attachment::new_inline(p.cid.to_string()).body(p.bytes.to_vec(), kind));
    }
    Ok(MultiPart::alternative().singlepart(SinglePart::plain(m.text.clone())).multipart(html))
}

/// A verification or password reset code for one account, to be mailed.
pub struct CodeMail {
    pub user: i64,
    pub to: String,
    pub username: String,
    /// "verify" or "reset"
    pub purpose: &'static str,
    pub code: String,
    /// The language the mail is written in.
    pub lang: crate::i18n::Lang,
}

/// What became of the first try of a code mail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirstTry {
    Sent,
    /// No mail on this server: the code is in the log.
    Logged,
    /// Turned away for now (greylisting, a server that cannot be reached): tried again.
    Retrying,
    /// Refused for good (or the settings are broken): the code is in the log.
    Failed,
}

impl FirstTry {
    pub fn as_str(self) -> &'static str {
        match self {
            FirstTry::Sent => "sent",
            FirstTry::Logged => "log",
            FirstTry::Retrying => "retrying",
            FirstTry::Failed => "failed",
        }
    }
}

/// Mails a code in its own task (docs/EPOSTA.md): the reply to the app or the panel does not
/// wait for slow mail servers, nothing that ends the request (a closed connection, a
/// cancelled HTTP request) ends the mail, and a temporary refusal is tried again (see
/// [`RETRY_AFTER`]) while the code is still the one waiting. The receiver tells the first
/// try's outcome; [`first_try`] waits for it a little.
pub fn send_code(app: &std::sync::Arc<crate::App>, mail: CodeMail) -> tokio::sync::oneshot::Receiver<FirstTry> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mailer = app.mailer();
    mailer.remember(&mail.to, &mail.code);
    let CodeMail { user, to, username, purpose, code, lang } = mail;
    if mailer.logs_only() {
        tracing::warn!("e-posta ayarlı değil — {username} <{to}> için {purpose} kodu: {code}");
        let _ = tx.send(FirstTry::Logged);
        return rx;
    }
    let letter = Letter::code(lang, purpose == "reset", &app.name(), &username, &code).draw(lang, &app.letter_sender());
    let busy = app.mail_tasks.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let slot = TaskSlot(app.clone());
    let delays = if busy >= app.mail_task_limit() {
        tracing::warn!("çok sayıda e-posta görevi var ({busy}): {to} için yalnız bir deneme yapılacak");
        Vec::new()
    } else {
        mailer.retry_delays()
    };
    let app = app.clone();
    tokio::spawn(async move {
        let _slot = slot;
        let mut tx = Some(tx);
        let mut report = |r: FirstTry| {
            if let Some(tx) = tx.take() {
                let _ = tx.send(r);
            }
        };
        for attempt in 0..=delays.len() {
            if attempt > 0 {
                tokio::time::sleep(delays[attempt - 1]).await;
                let now = crate::util::now_ms();
                let pending = crate::db::code_pending(&app.db.lock().unwrap(), user, purpose, &code, now).unwrap_or(false);
                if !pending {
                    tracing::info!("e-posta yeniden denenmeyecek ({to}): {purpose} kodu kullanıldı, yenilendi ya da süresi doldu");
                    return;
                }
            }
            // The settings may have been fixed in the meantime.
            let mailer = app.mailer();
            if mailer.logs_only() {
                tracing::warn!("e-posta ayarlı değil — {username} <{to}> için {purpose} kodu: {code}");
                report(FirstTry::Logged);
                return;
            }
            let n = attempt + 1;
            match mailer.try_send(&to, &letter).await {
                Ok(()) => {
                    tracing::info!("e-posta gönderildi ({to}): {purpose} kodu, {n}. deneme");
                    report(FirstTry::Sent);
                    return;
                }
                Err(f) if f.temporary && attempt < delays.len() => {
                    let wait = delays[attempt].as_secs();
                    tracing::error!(
                        "e-posta gönderilemedi ({to}, {n}. deneme): {} — {wait} sn sonra yeniden denenecek; {username} için {purpose} kodu: {code}",
                        f.msg
                    );
                    report(FirstTry::Retrying);
                }
                Err(f) => {
                    // The admin can still read the code from the log.
                    tracing::error!("e-posta gönderilemedi ({to}, {n}. deneme, vazgeçildi): {} — {username} için {purpose} kodu: {code}", f.msg);
                    report(FirstTry::Failed);
                    return;
                }
            }
        }
    });
    rx
}

/// The first try's outcome if it comes within `wait` (None: still trying, a slow server).
pub async fn first_try(rx: tokio::sync::oneshot::Receiver<FirstTry>, wait: Duration) -> Option<FirstTry> {
    match tokio::time::timeout(wait, rx).await {
        Ok(Ok(r)) => Some(r),
        Ok(Err(_)) => Some(FirstTry::Failed),
        Err(_) => None,
    }
}

/// Looks up the recipient domain's mail servers and hands the message to the first that takes it.
async fn deliver_direct(hostname: &str, domain: &str, msg: Message) -> Result<(), Failure> {
    let resolver = hickory_resolver::Resolver::builder_tokio().map_err(|e| Failure::temporary(e.to_string()))?.build();
    let mut hosts: Vec<(u16, String)> = match resolver.mx_lookup(domain).await {
        Ok(mx) => mx.iter().map(|r| (r.preference(), r.exchange().to_utf8().trim_end_matches('.').to_string())).collect(),
        Err(_) => vec![],
    };
    if hosts.is_empty() {
        hosts.push((0, domain.to_string())); // RFC 5321: no MX → the domain itself
    }
    hosts.sort();
    let mut last = Failure::temporary(String::from("posta sunucusu bulunamadı"));
    for (_, host) in hosts.iter().take(3) {
        // The domain comes from whoever typed the address: only public mail servers, and
        // the connection goes to the address that was checked (no second lookup).
        let addrs = match crate::api::store::public_addrs(host, 25).await {
            Ok(a) => a,
            Err(e) => {
                last = Failure::temporary(format!("{host}: {}", crate::i18n::render_text(&e, crate::i18n::DEFAULT)));
                continue;
            }
        };
        match deliver_to(hostname, host, &addrs, &msg).await {
            Ok(()) => return Ok(()),
            // "No such user" and the like: another server of the same domain says the same.
            Err(f) if !f.temporary => return Err(f),
            Err(f) => last = f,
        }
    }
    Err(last)
}

/// Hands `msg` to the mail server `host` at one of its addresses: IPv4 first (many servers
/// have an IPv6 address but no IPv6 route, and big providers are stricter over IPv6), the
/// next address when one cannot be reached. Encryption is used when offered; a server whose
/// certificate does not check out still gets the mail encrypted (as Postfix does by
/// default: mail servers rarely have certificates for their MX names).
async fn deliver_to(hostname: &str, host: &str, addrs: &[std::net::SocketAddr], msg: &Message) -> Result<(), Failure> {
    let mut addrs = addrs.to_vec();
    addrs.sort_by_key(|a| a.is_ipv6());
    addrs.dedup();
    let mut last = Failure::temporary(format!("{host}: adres yok"));
    for addr in addrs.iter().take(4) {
        for strict in [true, false] {
            let tls = TlsParameters::builder(host.to_string())
                .dangerous_accept_invalid_certs(!strict)
                .dangerous_accept_invalid_hostnames(!strict)
                .build()
                .map_err(|e| Failure::temporary(e.to_string()))?;
            let t = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(addr.ip().to_string())
                .port(addr.port())
                .hello_name(ClientId::Domain(hostname.to_string()))
                .tls(Tls::Opportunistic(tls))
                .timeout(Some(Duration::from_secs(25)))
                .build();
            match t.send(msg.clone()).await {
                Ok(_) => return Ok(()),
                Err(e) => {
                    let tls_failed = e.is_tls();
                    last = Failure { msg: format!("{host} ({}): {e}", addr.ip()), temporary: !e.is_permanent() };
                    if e.is_permanent() {
                        return Err(last);
                    }
                    if !(strict && tls_failed) {
                        break;
                    }
                }
            }
        }
    }
    Err(last)
}

/// Whether this machine may talk to other mail servers (many clouds block port 25).
pub async fn port25_open() -> bool {
    let probe = tokio::net::TcpStream::connect(("gmail-smtp-in.l.google.com", 25));
    matches!(tokio::time::timeout(Duration::from_secs(6), probe).await, Ok(Ok(_)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A mail server on 127.0.0.1 that answers RCPT with `rcpt` and records who connected.
    async fn sink(rcpt: &'static str) -> (std::net::SocketAddr, std::sync::Arc<Mutex<Vec<std::net::IpAddr>>>) {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        let seen = std::sync::Arc::new(Mutex::new(Vec::new()));
        let kept = seen.clone();
        tokio::spawn(async move {
            while let Ok((sock, peer)) = l.accept().await {
                kept.lock().unwrap().push(peer.ip());
                let (r, mut w) = sock.into_split();
                let mut lines = BufReader::new(r).lines();
                let _ = w.write_all(b"220 sink\r\n").await;
                let mut data = false;
                while let Ok(Some(line)) = lines.next_line().await {
                    let up = line.to_ascii_uppercase();
                    let reply = if data {
                        if line != "." {
                            continue;
                        }
                        data = false;
                        "250 queued"
                    } else if up.starts_with("RCPT") {
                        rcpt
                    } else if up.starts_with("DATA") {
                        data = true;
                        "354 go on"
                    } else {
                        "250 ok"
                    };
                    let _ = w.write_all(format!("{reply}\r\n").as_bytes()).await;
                }
            }
        });
        (addr, seen)
    }

    fn message() -> Message {
        Message::builder().from("a@test.dev".parse().unwrap()).to("b@test.dev".parse().unwrap()).subject("x").body("y".to_string()).unwrap()
    }

    /// Direct delivery tries a server's next address when one cannot be reached, IPv4 first,
    /// and tells a temporary refusal (tried again later) from a permanent one.
    #[tokio::test]
    async fn direct_delivery_addresses_and_refusals() {
        let (ok, seen) = sink("250 ok").await;
        let closed = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap()
        };
        // An IPv6 server listed first is not asked while an IPv4 one takes the mail.
        let v6 = std::net::TcpListener::bind("[::1]:0").ok();
        let mut addrs: Vec<std::net::SocketAddr> = v6.iter().map(|l| l.local_addr().unwrap()).collect();
        addrs.extend([closed, ok]);
        deliver_to("chat.test.dev", "mx.test.dev", &addrs, &message()).await.unwrap();
        assert_eq!(seen.lock().unwrap().len(), 1, "IPv4, past the closed one");
        if let Some(l) = v6 {
            l.set_nonblocking(true).unwrap();
            assert!(l.accept().is_err(), "the IPv6 address was not tried");
        }

        let (grey, _) = sink("451 4.7.1 greylisted").await;
        let f = deliver_to("chat.test.dev", "mx.test.dev", &[grey], &message()).await.unwrap_err();
        assert!(f.temporary && f.msg.contains("greylisted"), "{f:?}");
        let (hard, _) = sink("550 5.1.1 no such user").await;
        let f = deliver_to("chat.test.dev", "mx.test.dev", &[hard], &message()).await.unwrap_err();
        assert!(!f.temporary, "{f:?}");
        let f = deliver_to("chat.test.dev", "mx.test.dev", &[closed], &message()).await.unwrap_err();
        assert!(f.temporary, "a server that cannot be reached is tried again later: {f:?}");
    }

    #[test]
    fn dkim_key_and_record() {
        let dir = tempfile::tempdir().unwrap();
        let pem = dkim_key(dir.path()).unwrap();
        assert!(pem.contains("BEGIN RSA PRIVATE KEY"));
        assert_eq!(dkim_key(dir.path()).unwrap(), pem, "created once");
        let rec = dkim_record(&pem).unwrap();
        assert!(rec.starts_with("v=DKIM1; k=rsa; p=MII"));
        let s = Settings {
            domain: Some("chat.example.com".into()),
            mail: crate::settings::MailSettings { mode: "direct".into(), ..Default::default() },
            ..Default::default()
        };
        let m = Mailer::from_settings(&s, dir.path()).unwrap();
        assert!(m.dkim.is_some());
        assert_eq!(m.from.email.to_string(), "noreply@chat.example.com");
    }
}
