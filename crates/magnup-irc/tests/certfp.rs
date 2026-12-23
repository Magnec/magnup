//! Client certificates (CertFP): SASL EXTERNAL and certificate-based `/oper` against a
//! small scripted TLS server that asks for a client certificate and checks its SHA-256
//! fingerprint the way UnrealIRCd, InspIRCd, Ergo and Solanum do.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use magnup_irc::{certfp, connect, Event, Message, SaslConfig, ServerConfig};
use rustls::pki_types::{CertificateDer, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{DigitallySignedStruct, DistinguishedName, SignatureScheme};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

#[derive(Clone, Default)]
struct Script {
    tls: bool,
    /// Value of the `sasl` capability, e.g. "PLAIN,EXTERNAL".
    mechs: String,
    /// Fingerprint NickServ knows (SASL EXTERNAL succeeds with it).
    account_fp: Option<String>,
    /// Fingerprint of the oper block "yonetici".
    oper_fp: Option<String>,
    /// The oper block also wants a password (Solanum, InspIRCd 3).
    oper_password: Option<String>,
}

struct Fake {
    port: u16,
    /// Every line the client sent.
    lines: Arc<Mutex<Vec<String>>>,
}

impl Fake {
    fn saw(&self, pred: impl Fn(&str) -> bool) -> bool {
        self.lines.lock().unwrap().iter().any(|l| pred(l))
    }
}

async fn start(script: Script) -> Fake {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let lines = Arc::new(Mutex::new(Vec::new()));
    let acceptor = script.tls.then(acceptor);
    let seen = lines.clone();
    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else { break };
            let (script, seen, acceptor) = (script.clone(), seen.clone(), acceptor.clone());
            tokio::spawn(async move {
                match acceptor {
                    Some(a) => {
                        let Ok(tls) = a.accept(tcp).await else { return };
                        let fp = tls
                            .get_ref()
                            .1
                            .peer_certificates()
                            .and_then(|c| c.first())
                            .map(|c| certfp::fingerprints_der(c.as_ref()).sha256);
                        serve(tls, script, fp, seen).await;
                    }
                    None => serve(tcp, script, None, seen).await,
                }
            });
        }
    });
    Fake { port, lines }
}

async fn serve<S: AsyncRead + AsyncWrite + Unpin>(
    stream: S,
    script: Script,
    fp: Option<String>,
    seen: Arc<Mutex<Vec<String>>>,
) {
    let (r, mut w) = tokio::io::split(stream);
    let mut lines = BufReader::new(r).lines();
    let mut nick = String::from("*");
    while let Ok(Some(line)) = lines.next_line().await {
        seen.lock().unwrap().push(line.clone());
        let msg = Message::parse(&line).unwrap();
        let p = |i: usize| msg.param(i).unwrap_or("").to_string();
        let mut out: Vec<String> = Vec::new();
        match msg.command.as_str() {
            "CAP" if p(0) == "LS" => out.push(format!(":fake CAP * LS :sasl={} server-time", script.mechs)),
            "CAP" if p(0) == "REQ" => out.push(format!(":fake CAP * ACK :{}", p(1))),
            "CAP" if p(0) == "END" => {
                out.push(format!(":fake 001 {nick} :Welcome to the Fake IRC Network {nick}!kullanici@fake.host"));
                out.push(format!(":fake 376 {nick} :End of /MOTD command."));
            }
            "NICK" => nick = p(0),
            "AUTHENTICATE" if p(0) == "EXTERNAL" || p(0) == "PLAIN" => {
                if script.mechs.split(',').any(|m| m == p(0)) {
                    out.push("AUTHENTICATE +".into());
                } else {
                    out.push(format!(":fake 908 {nick} {} :are available SASL mechanisms", script.mechs));
                    out.push(format!(":fake 904 {nick} :SASL authentication failed"));
                }
            }
            "AUTHENTICATE" if p(0) == "+" => {
                if fp.is_some() && fp == script.account_fp {
                    out.push(format!(":fake 900 {nick} {nick}!kullanici@fake.host hesabim :You are now logged in as hesabim"));
                    out.push(format!(":fake 903 {nick} :SASL authentication successful"));
                } else {
                    out.push(format!(":fake 904 {nick} :SASL authentication failed"));
                }
            }
            "OPER" => {
                let cert_ok = p(0) == "yonetici" && fp.is_some() && fp == script.oper_fp;
                let pass_ok = script.oper_password.as_ref().is_none_or(|pw| *pw == p(1));
                if !cert_ok {
                    out.push(format!(":fake 491 {nick} :No O-lines for your host"));
                } else if !pass_ok {
                    out.push(format!(":fake 464 {nick} :Password incorrect"));
                } else {
                    out.push(format!(":fake 381 {nick} :You are now an IRC operator"));
                    out.push(format!(":{nick} MODE {nick} :+o"));
                }
            }
            "PING" => out.push(format!(":fake PONG fake :{}", p(0))),
            "QUIT" => break,
            _ => {}
        }
        for l in out {
            if w.write_all(format!("{l}\r\n").as_bytes()).await.is_err() {
                return;
            }
        }
    }
}

fn acceptor() -> tokio_rustls::TlsAcceptor {
    let ck = rcgen::generate_simple_self_signed(vec!["localhost".to_string()]).unwrap();
    let key = rustls::pki_types::PrivateKeyDer::Pkcs8(rustls::pki_types::PrivatePkcs8KeyDer::from(
        ck.signing_key.serialize_der(),
    ));
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_client_cert_verifier(Arc::new(AnyClientCert(provider)))
        .with_single_cert(vec![ck.cert.der().clone()], key)
        .unwrap();
    tokio_rustls::TlsAcceptor::from(Arc::new(config))
}

/// Asks for a client certificate and accepts any (self-signed included), like ircds do:
/// they only compare its fingerprint afterwards.
#[derive(Debug)]
struct AnyClientCert(Arc<rustls::crypto::CryptoProvider>);

impl ClientCertVerifier for AnyClientCert {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }
    fn client_auth_mandatory(&self) -> bool {
        false
    }
    fn verify_client_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        Ok(ClientCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.0.signature_verification_algorithms)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

fn config(fake: &Fake, tls: bool, cert: Option<&certfp::ClientCert>) -> ServerConfig {
    let mut c = ServerConfig::new("localhost", "Sertifikali");
    c.port = fake.port;
    c.tls = tls;
    c.tls_insecure = tls;
    c.client_cert = cert.map(|c| c.cert_pem.clone());
    c.client_key = cert.map(|c| c.key_pem.clone());
    c
}

fn sha256(cert: &certfp::ClientCert) -> String {
    certfp::fingerprints(&cert.cert_pem).unwrap().sha256
}

async fn wait_for(rx: &mut UnboundedReceiver<Event>, what: &str, pred: impl Fn(&Event) -> bool) -> Event {
    timeout(Duration::from_secs(5), async {
        loop {
            match rx.recv().await {
                Some(e) if pred(&e) => return e,
                Some(_) => continue,
                None => panic!("event stream closed while waiting for: {what}"),
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for: {what}"))
}

fn error_text(e: &Event) -> &str {
    match e {
        Event::Error { message } => message,
        _ => "",
    }
}

#[tokio::test]
async fn sasl_external_logs_in_with_a_registered_certificate() {
    let cert = certfp::generate("Sertifikali").unwrap();
    let fake = start(Script { tls: true, mechs: "PLAIN,EXTERNAL".into(), account_fp: Some(sha256(&cert)), ..Default::default() }).await;
    let mut cfg = config(&fake, true, Some(&cert));
    cfg.sasl = Some(SaslConfig::external());
    let (_c, mut rx) = connect(cfg).await.unwrap();
    let ok = wait_for(&mut rx, "logged in", |e| matches!(e, Event::ServerText { text } if text.contains("giriş yapıldı"))).await;
    assert!(matches!(ok, Event::ServerText { text } if text.contains("EXTERNAL") && text.contains("hesabim")));
    wait_for(&mut rx, "registered", |e| matches!(e, Event::Registered { .. })).await;
    assert!(fake.saw(|l| l == "CAP REQ :server-time sasl" || l == "CAP REQ sasl" || l.starts_with("CAP REQ") && l.contains("sasl")));
    assert!(fake.saw(|l| l == "AUTHENTICATE EXTERNAL"));
    assert!(fake.saw(|l| l == "AUTHENTICATE +"));
    assert!(!fake.saw(|l| l.contains("PLAIN")));
}

#[tokio::test]
async fn sasl_external_with_an_unknown_certificate_explains_in_turkish() {
    let cert = certfp::generate("Sertifikali").unwrap();
    let fake = start(Script { tls: true, mechs: "PLAIN,EXTERNAL".into(), account_fp: Some("baska".into()), ..Default::default() }).await;
    let mut cfg = config(&fake, true, Some(&cert));
    cfg.sasl = Some(SaslConfig::external());
    let (_c, mut rx) = connect(cfg).await.unwrap();
    let e = wait_for(&mut rx, "SASL error", |e| matches!(e, Event::Error { .. })).await;
    let text = error_text(&e);
    assert!(text.contains("904") && text.contains("CERT ADD") && text.contains(&sha256(&cert)), "{text}");
    wait_for(&mut rx, "registered anyway", |e| matches!(e, Event::Registered { .. })).await;
}

#[tokio::test]
async fn sasl_external_is_not_tried_without_a_certificate_or_server_support() {
    // No certificate configured.
    let fake = start(Script { tls: true, mechs: "PLAIN,EXTERNAL".into(), ..Default::default() }).await;
    let mut cfg = config(&fake, true, None);
    cfg.sasl = Some(SaslConfig::external());
    let (_c, mut rx) = connect(cfg).await.unwrap();
    let e = wait_for(&mut rx, "explanation", |e| matches!(e, Event::Error { .. })).await;
    assert!(error_text(&e).contains("istemci sertifikası gerekir"), "{}", error_text(&e));
    wait_for(&mut rx, "registered", |e| matches!(e, Event::Registered { .. })).await;
    assert!(!fake.saw(|l| l.starts_with("AUTHENTICATE")));

    // The server offers only PLAIN.
    let cert = certfp::generate("x").unwrap();
    let fake = start(Script { tls: true, mechs: "PLAIN".into(), ..Default::default() }).await;
    let mut cfg = config(&fake, true, Some(&cert));
    cfg.sasl = Some(SaslConfig::external());
    let (_c, mut rx) = connect(cfg).await.unwrap();
    let e = wait_for(&mut rx, "explanation", |e| matches!(e, Event::Error { .. })).await;
    assert!(error_text(&e).contains("desteklemiyor") && error_text(&e).contains("PLAIN"), "{}", error_text(&e));
    wait_for(&mut rx, "registered", |e| matches!(e, Event::Registered { .. })).await;
    assert!(!fake.saw(|l| l.starts_with("AUTHENTICATE")));
}

#[tokio::test]
async fn oper_by_certificate_needs_no_password() {
    let cert = certfp::generate("Sertifikali").unwrap();
    let fake = start(Script { tls: true, mechs: "PLAIN".into(), oper_fp: Some(sha256(&cert)), ..Default::default() }).await;
    let (c, mut rx) = connect(config(&fake, true, Some(&cert))).await.unwrap();
    wait_for(&mut rx, "registered", |e| matches!(e, Event::Registered { .. })).await;
    c.send(Message::parse("OPER yonetici").unwrap());
    wait_for(&mut rx, "oper", |e| matches!(e, Event::UserModes { oper: true, .. })).await;
    // A placeholder password, for servers that want two parameters (InspIRCd 3).
    assert!(fake.saw(|l| l == "OPER yonetici *"), "{:?}", fake.lines.lock().unwrap());
}

#[tokio::test]
async fn no_oper_host_shows_address_and_fingerprint() {
    let cert = certfp::generate("Sertifikali").unwrap();
    let fake = start(Script { tls: true, mechs: "PLAIN".into(), oper_fp: Some("kayitli-degil".into()), ..Default::default() }).await;
    let (c, mut rx) = connect(config(&fake, true, Some(&cert))).await.unwrap();
    wait_for(&mut rx, "registered", |e| matches!(e, Event::Registered { .. })).await;
    c.send(Message::parse("OPER yonetici").unwrap());
    wait_for(&mut rx, "raw server text", |e| matches!(e, Event::ServerText { text } if text.contains("No O-lines"))).await;
    let e = wait_for(&mut rx, "hint", |e| matches!(e, Event::Error { .. })).await;
    let text = error_text(&e);
    assert!(text.contains("491"), "{text}");
    assert!(text.contains("kullanici@fake.host"), "{text}");
    assert!(text.contains(&sha256(&cert)), "{text}");
    assert!(text.contains("/rehash"), "{text}");
}

#[tokio::test]
async fn oper_block_that_also_wants_a_password_is_explained() {
    let cert = certfp::generate("Sertifikali").unwrap();
    let fake = start(Script {
        tls: true,
        mechs: "PLAIN".into(),
        oper_fp: Some(sha256(&cert)),
        oper_password: Some("gizli".into()),
        ..Default::default()
    })
    .await;
    let (c, mut rx) = connect(config(&fake, true, Some(&cert))).await.unwrap();
    wait_for(&mut rx, "registered", |e| matches!(e, Event::Registered { .. })).await;
    c.send(Message::parse("OPER yonetici").unwrap());
    let e = wait_for(&mut rx, "hint", |e| matches!(e, Event::Error { .. })).await;
    assert!(error_text(&e).contains("464") && error_text(&e).contains("parola da istiyor"), "{}", error_text(&e));
    c.send(Message::parse("OPER yonetici gizli").unwrap());
    wait_for(&mut rx, "oper", |e| matches!(e, Event::UserModes { oper: true, .. })).await;
}

#[tokio::test]
async fn certificate_is_not_sent_without_tls() {
    let cert = certfp::generate("Sertifikali").unwrap();
    let fake = start(Script { tls: false, mechs: "PLAIN".into(), ..Default::default() }).await;
    let (c, mut rx) = connect(config(&fake, false, Some(&cert))).await.unwrap();
    let e = wait_for(&mut rx, "warning", |e| matches!(e, Event::Error { .. })).await;
    assert!(error_text(&e).contains("TLS kapalı"), "{}", error_text(&e));
    wait_for(&mut rx, "registered", |e| matches!(e, Event::Registered { .. })).await;
    c.send(Message::parse("OPER yonetici").unwrap());
    let e = wait_for(&mut rx, "hint", |e| matches!(e, Event::Error { .. })).await;
    assert!(error_text(&e).contains("TLS kapalı olduğu için gönderilmedi"), "{}", error_text(&e));
    // Without a certificate in use the line goes out as typed.
    assert!(fake.saw(|l| l == "OPER yonetici"));
}

#[tokio::test]
async fn a_broken_key_is_a_clear_connect_error() {
    let a = certfp::generate("a").unwrap();
    let b = certfp::generate("b").unwrap();
    let fake = start(Script { tls: true, mechs: "PLAIN".into(), ..Default::default() }).await;
    let mut cfg = config(&fake, true, Some(&a));
    cfg.client_key = Some(b.key_pem);
    match connect(cfg).await {
        Err(magnup_irc::ConnectError::Tls(e)) => assert!(e.contains("birbirine ait değil"), "{e}"),
        Err(e) => panic!("unexpected error {e}"),
        Ok(_) => panic!("mismatched key accepted"),
    }
}

/// Like `wait_for`, with a longer wait and every event printed.
async fn long(rx: &mut UnboundedReceiver<Event>, what: &str, pred: impl Fn(&Event) -> bool) -> Event {
    timeout(Duration::from_secs(20), async {
        loop {
            match rx.recv().await {
                Some(e) => {
                    println!("{e:?}");
                    if pred(&e) {
                        return e;
                    }
                }
                None => panic!("closed while waiting for {what}"),
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out: {what}"))
}

/// Against a real ircd on this machine (docs/IRC-SERTIFIKA.md, "Yerel deneme"): run once
/// with `MAGNUP_TEST_CERT_DIR` alone to write `cert.pem` and `key.pem` and print the
/// fingerprint for the ircd's oper block (name `yonetici`, certificate only); then with
/// `MAGNUP_TEST_IRCD=127.0.0.1:6697` too. Checks password-less OPER, NickServ
/// `CERT ADD` and SASL EXTERNAL (Ergo's NickServ commands).
#[tokio::test]
#[ignore]
async fn real_ircd() {
    let dir = std::path::PathBuf::from(std::env::var("MAGNUP_TEST_CERT_DIR").expect("MAGNUP_TEST_CERT_DIR"));
    let (cert_path, key_path) = (dir.join("cert.pem"), dir.join("key.pem"));
    if !cert_path.exists() {
        let c = certfp::generate("MagnupTest").unwrap();
        std::fs::write(&cert_path, &c.cert_pem).unwrap();
        std::fs::write(&key_path, &c.key_pem).unwrap();
        println!("SHA-256: {}", sha256(&c));
        return;
    }
    let cert = certfp::ClientCert {
        cert_pem: std::fs::read_to_string(&cert_path).unwrap(),
        key_pem: std::fs::read_to_string(&key_path).unwrap(),
    };
    let Ok(addr) = std::env::var("MAGNUP_TEST_IRCD") else { return };
    let (host, port) = addr.rsplit_once(':').unwrap();
    let base = |nick: &str, cert: Option<&certfp::ClientCert>| {
        let mut c = ServerConfig::new(host, nick);
        c.port = port.parse().unwrap();
        c.tls_insecure = true;
        c.client_cert = cert.map(|c| c.cert_pem.clone());
        c.client_key = cert.map(|c| c.key_pem.clone());
        c
    };
    // 1. Password-less OPER with the certificate; register the account and its certificate.
    let (c, mut rx) = connect(base("CertTest", Some(&cert))).await.unwrap();
    long(&mut rx, "registered", |e| matches!(e, Event::Registered { .. })).await;
    c.send(Message::parse("OPER yonetici").unwrap());
    long(&mut rx, "oper", |e| matches!(e, Event::UserModes { oper: true, .. })).await;
    c.send(Message::parse("PRIVMSG NickServ :REGISTER Parola.12345").unwrap());
    tokio::time::sleep(Duration::from_secs(1)).await;
    c.send(Message::parse("PRIVMSG NickServ :CERT ADD").unwrap());
    tokio::time::sleep(Duration::from_secs(1)).await;
    c.quit(None);
    tokio::time::sleep(Duration::from_millis(500)).await;

    // 2. SASL EXTERNAL with the same certificate.
    let mut cfg = base("CertTest2", Some(&cert));
    cfg.sasl = Some(SaslConfig::external());
    let (c, mut rx) = connect(cfg).await.unwrap();
    long(&mut rx, "SASL ok", |e| matches!(e, Event::ServerText { text } if text.contains("giriş yapıldı"))).await;
    c.quit(None);

    // 3. Another certificate: OPER refused with the Turkish hint.
    let other = certfp::generate("Baska").unwrap();
    let (c, mut rx) = connect(base("CertTest3", Some(&other))).await.unwrap();
    long(&mut rx, "registered", |e| matches!(e, Event::Registered { .. })).await;
    c.send(Message::parse("OPER yonetici").unwrap());
    // Ergo answers 464, UnrealIRCd and Solanum 491; both get an explanation.
    let e = long(&mut rx, "refusal hint", |e| matches!(e, Event::Error { message } if message.contains("Oper girişi reddedildi"))).await;
    println!("hint: {}", error_text(&e));
    c.quit(None);
}
