//! The e-mail channel (docs/OMNICHANNEL.md §6.2, karar 0062: IMAP only, app passwords;
//! OAuth for Gmail/Microsoft 365 in 5.1).
//!
//! * In: every `email_poll` the inbox's mailbox is read over IMAP (TLS on connect, port 993
//!   usually); unseen messages become customers' messages and are marked seen. Auto-replies,
//!   bounces, mailing lists and our own address are marked seen and not handed over (no
//!   loops).
//! * Out: replies go over SMTP (TLS on connect on 465, STARTTLS otherwise) from the inbox's
//!   address, in the customer's thread (`In-Reply-To`, `References`, "Re: subject").
//! * The mail servers are the workspace admin's choice: a name that leads into the server's
//!   own network (loopback, private, link-local addresses) is refused, so the official
//!   server cannot be used to probe its own network.

use crate::{Attached, Magnupd, Sent, Settings};
use futures_util::StreamExt;
use lettre::message::header::{HeaderName as LHeaderName, HeaderValue as LHeaderValue};
use lettre::message::{header::ContentType, Attachment, Mailbox, Message, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::client::{Tls, TlsParameters};
use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor};
use serde_json::{json, Value};
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::task::JoinHandle;

/// Of a message larger than this only the beginning is read: its text comes, its files do not.
pub const MAX_SIZE: usize = 40 * 1024 * 1024;
/// The most a reply's files may weigh together (mail servers rarely take more).
pub const MAX_FILES_SIZE: usize = 20 * 1024 * 1024;
/// Unseen messages handed over per round.
const PER_ROUND: usize = 50;

#[derive(Clone, Debug)]
pub struct Account {
    pub address: String,
    pub imap_host: String,
    pub imap_port: u16,
    pub imap_user: String,
    pub imap_pass: String,
    pub smtp_host: String,
    pub smtp_port: u16,
    pub smtp_user: String,
    pub smtp_pass: String,
}

impl Account {
    pub fn from_inbox(inbox: &Value) -> Option<Account> {
        let s = &inbox["secrets"];
        let t = |k: &str| s[k].as_str().map(str::to_string);
        let p = |k: &str| s[k].as_u64().and_then(|n| u16::try_from(n).ok());
        Some(Account {
            address: inbox["config"]["address"].as_str().filter(|a| !a.is_empty()).map(str::to_string).or_else(|| t("smtp_user"))?,
            imap_host: t("imap_host")?,
            imap_port: p("imap_port")?,
            imap_user: t("imap_user")?,
            imap_pass: t("imap_pass")?,
            smtp_host: t("smtp_host")?,
            smtp_port: p("smtp_port")?,
            smtp_user: t("smtp_user")?,
            smtp_pass: t("smtp_pass")?,
        })
    }
}

/// Addresses a connection must not go to (the server's own network).
pub fn private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => v.is_loopback() || v.is_private() || v.is_link_local() || v.is_unspecified() || v.is_broadcast() || v.is_multicast() || v.octets()[0] == 100 && (v.octets()[1] & 0xc0) == 64 || v.octets()[0] == 0,
        IpAddr::V6(v) => {
            v.is_loopback() || v.is_unspecified() || v.is_multicast() || (v.segments()[0] & 0xfe00) == 0xfc00 || (v.segments()[0] & 0xffc0) == 0xfe80 || v.to_ipv4_mapped().is_some_and(|m| private(IpAddr::V4(m)))
        }
    }
}

/// The first public address of `host:port` (or any, with `allow_private` for tests).
pub async fn resolve(host: &str, port: u16, allow_private: bool) -> Result<SocketAddr, String> {
    let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host, port)).await.map_err(|e| format!("{host}: {e}"))?.collect();
    addrs.into_iter().find(|a| allow_private || !private(a.ip())).ok_or_else(|| format!("{host}: not a public address"))
}

pub trait Io: AsyncRead + AsyncWrite + Unpin + Send + std::fmt::Debug {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send + std::fmt::Debug> Io for T {}

pub(crate) fn tls_config() -> Arc<rustls::ClientConfig> {
    // ring, like magnup-core and magnup-irc (the same reason: no CMake to build it).
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
    Arc::new(rustls::ClientConfig::builder_with_provider(provider).with_safe_default_protocol_versions().expect("tls").with_root_certificates(roots).with_no_client_auth())
}

async fn imap_connect(a: &Account, insecure: bool) -> Result<async_imap::Session<Box<dyn Io>>, String> {
    let addr = resolve(&a.imap_host, a.imap_port, insecure).await?;
    let tcp = tokio::time::timeout(Duration::from_secs(15), tokio::net::TcpStream::connect(addr)).await.map_err(|_| "IMAP: timed out".to_string())?.map_err(|e| format!("IMAP: {e}"))?;
    let io: Box<dyn Io> = if insecure {
        Box::new(tcp)
    } else {
        let name = rustls::pki_types::ServerName::try_from(a.imap_host.clone()).map_err(|_| "IMAP: bad host name".to_string())?;
        let tls = tokio_rustls::TlsConnector::from(tls_config()).connect(name, tcp).await.map_err(|e| format!("IMAP TLS: {e}"))?;
        Box::new(tls)
    };
    let mut client = async_imap::Client::new(io);
    match tokio::time::timeout(Duration::from_secs(15), client.read_response()).await {
        Ok(Some(Ok(_))) => {}
        _ => return Err("IMAP: no greeting".into()),
    }
    client.login(&a.imap_user, &a.imap_pass).await.map_err(|(e, _)| format!("IMAP login: {e}"))
}

/// The text to hand over: plain text (or HTML made plain), without the quoted history.
pub fn body_text(m: &mail_parser::Message) -> String {
    let raw = match m.body_text(0) {
        Some(t) => t.into_owned(),
        None => m.body_html(0).map(|h| strip_html(&h)).unwrap_or_default(),
    };
    strip_quoted(&raw)
}

fn strip_html(h: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    let lower = h.to_ascii_lowercase();
    let mut skip_until: Option<&str> = None;
    let mut i = 0;
    let b = h.as_bytes();
    while i < b.len() {
        if let Some(end) = skip_until {
            if lower[i..].starts_with(end) {
                i += end.len();
                skip_until = None;
            } else {
                i += 1;
            }
            continue;
        }
        if lower[i..].starts_with("<script") {
            skip_until = Some("</script>");
            continue;
        }
        if lower[i..].starts_with("<style") {
            skip_until = Some("</style>");
            continue;
        }
        let c = h[i..].chars().next().unwrap_or(' ');
        if c == '<' {
            tag = true;
            if lower[i..].starts_with("<br") || lower[i..].starts_with("<p") || lower[i..].starts_with("</p") || lower[i..].starts_with("<div") || lower[i..].starts_with("</div") {
                out.push('\n');
            }
        } else if c == '>' {
            tag = false;
        } else if !tag {
            out.push(c);
        }
        i += c.len_utf8();
    }
    out.replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&")
}

/// Cuts the quoted earlier messages: lines starting with `>` and what follows a "… wrote:"
/// line (several mail clients and languages).
pub fn strip_quoted(t: &str) -> String {
    let mut out = Vec::new();
    for line in t.lines() {
        let l = line.trim();
        let wrote = (l.starts_with("On ") && l.ends_with("wrote:")) || l.ends_with("yazdı:") || l.ends_with("schrieb:") || l == "-----Original Message-----" || l.starts_with("-----Özgün ileti");
        if wrote {
            break;
        }
        if l.starts_with('>') {
            continue;
        }
        out.push(line);
    }
    out.join("\n").trim().to_string()
}

/// An auto-reply, bounce or list mail: not a customer writing.
pub fn automatic(m: &mail_parser::Message) -> bool {
    let h = |n: &str| m.header_raw(n).map(|v| v.trim().to_ascii_lowercase());
    h("Auto-Submitted").is_some_and(|v| v != "no")
        || h("Precedence").is_some_and(|v| v.contains("bulk") || v.contains("junk") || v.contains("list") || v.contains("auto_reply"))
        || m.header_raw("X-Autoreply").is_some()
        || m.header_raw("X-Autorespond").is_some()
        || m.header_raw("List-Id").is_some()
        || m.from().and_then(|f| f.first()).and_then(|a| a.address()).is_some_and(|a| {
            let a = a.to_ascii_lowercase();
            a.starts_with("mailer-daemon@") || a.starts_with("postmaster@") || a.starts_with("noreply@") || a.starts_with("no-reply@")
        })
}

/// What a fetched message becomes (None: not handed over).
pub fn inbound_of(inbox: i64, own: &str, raw: &[u8], fallback_id: &str) -> Option<Value> {
    let m = mail_parser::MessageParser::default().parse(raw)?;
    if automatic(&m) {
        return None;
    }
    let from = m.from()?.first()?;
    let addr = from.address()?.trim().to_ascii_lowercase();
    if addr.is_empty() || addr == own.to_ascii_lowercase() {
        return None;
    }
    let mut text = body_text(&m);
    if text.is_empty() && files_of(raw).is_empty() {
        text = "📎 [e-mail]".into();
    }
    let id = m.message_id().map(|i| format!("<{}>", i.trim_matches(|c| c == '<' || c == '>'))).unwrap_or_else(|| fallback_id.to_string());
    Some(json!({
        "inbox": inbox, "sender": addr, "email": addr, "name": from.name().unwrap_or(""),
        "external_id": id, "subject": m.subject().unwrap_or(""), "text": text,
    }))
}

/// A message's files: (name, type, bytes), at most ten. Pictures inside a signature or a
/// newsletter (inline and small) are left out.
pub fn files_of(raw: &[u8]) -> Vec<(String, String, Vec<u8>)> {
    use mail_parser::MimeHeaders;
    let Some(m) = mail_parser::MessageParser::default().parse(raw) else { return vec![] };
    m.attachments()
        .filter(|a| !a.is_message())
        .filter_map(|a| {
            let mime = a.content_type().map(|t| format!("{}/{}", t.ctype(), t.subtype().unwrap_or("octet-stream"))).unwrap_or_else(|| "application/octet-stream".into()).to_ascii_lowercase();
            let bytes = a.contents().to_vec();
            let inline = a.content_disposition().is_none_or(|d| d.is_inline()) && a.content_id().is_some();
            if bytes.is_empty() || (inline && mime.starts_with("image/") && bytes.len() < 20 * 1024) {
                return None;
            }
            let kind = mime.split('/').next().unwrap_or("file").to_string();
            let name = a.attachment_name().filter(|n| !n.is_empty()).map(str::to_string).unwrap_or_else(|| crate::name_for(&kind, &mime));
            Some((name, mime, bytes))
        })
        .take(10)
        .collect()
}

/// One round: unseen messages handed over, then marked seen.
async fn round(inbox: i64, a: &Account, insecure: bool, api: &Magnupd) -> Result<(), String> {
    let mut s = imap_connect(a, insecure).await?;
    let mb = s.select("INBOX").await.map_err(|e| format!("IMAP: {e}"))?;
    let validity = mb.uid_validity.unwrap_or(0);
    let mut uids: Vec<u32> = s.uid_search("UNSEEN").await.map_err(|e| format!("IMAP: {e}"))?.into_iter().collect();
    uids.sort_unstable();
    uids.truncate(PER_ROUND);
    for uid in uids {
        let mut raw: Option<Vec<u8>> = None;
        let mut too_big = false;
        {
            let mut st = s.uid_fetch(uid.to_string(), "(UID RFC822.SIZE BODY.PEEK[])").await.map_err(|e| format!("IMAP: {e}"))?;
            while let Some(f) = st.next().await {
                let f = f.map_err(|e| format!("IMAP: {e}"))?;
                if let Some(b) = f.body() {
                    too_big = b.len() > MAX_SIZE || f.size.is_some_and(|n| n as usize > MAX_SIZE);
                    raw = Some(b[..if too_big { b.len().min(1024 * 1024) } else { b.len() }].to_vec());
                }
            }
        }
        let fallback = format!("imap:{validity}:{uid}");
        let msg = raw.as_ref().and_then(|r| inbound_of(inbox, &a.address, r, &fallback));
        if let Some(mut m) = msg {
            let mut kept = Vec::new();
            let mut lost = Vec::new();
            if !too_big {
                for (name, mime, bytes) in raw.as_deref().map(files_of).unwrap_or_default() {
                    match api.put_file(inbox, &name, &mime, bytes, None).await? {
                        Some(id) => kept.push(id),
                        // Not taken (a program, too big, no room): the agent sees there was one.
                        None => lost.push(format!("📎 [{name}]")),
                    }
                }
            }
            if !lost.is_empty() || (kept.is_empty() && m["text"] == "") {
                let t = m["text"].as_str().unwrap_or("").to_string();
                m["text"] = json!([vec![t], if lost.is_empty() { vec!["📎 [e-mail]".to_string()] } else { lost }].concat().join("\n").trim());
            }
            m["files"] = json!(kept);
            // Not handed over (magnupd down): left unseen for the next round.
            api.inbound(m).await?;
        }
        let st = s.uid_store(uid.to_string(), "+FLAGS (\\Seen)").await.map_err(|e| format!("IMAP: {e}"))?;
        let _: Vec<_> = st.collect().await;
    }
    let _ = s.logout().await;
    Ok(())
}

pub struct Mailer {
    account: Account,
    insecure: bool,
    name: String,
}

impl Mailer {
    /// Sends a reply in the customer's thread.
    pub async fn send(&self, item: &Value, files: Vec<Attached>) -> Sent {
        let a = &self.account;
        // The address they wrote from, whatever the customer's record says by now.
        let to = item["to"]["external_id"].as_str().filter(|e| e.contains('@')).or(item["to"]["email"].as_str()).unwrap_or("");
        if files.iter().map(|f| f.bytes.len()).sum::<usize>() > MAX_FILES_SIZE {
            return Sent::Failed("the files are too big for an e-mail (20 MB)".into());
        }
        let Ok(to_box) = to.parse::<lettre::Address>() else { return Sent::Failed("no e-mail address for this customer".into()) };
        let to_name = item["to"]["name"].as_str().filter(|n| !n.is_empty()).map(str::to_string);
        let Ok(from_addr) = a.address.parse::<lettre::Address>() else { return Sent::Failed("the inbox's address is not valid".into()) };
        let subject: String = item["subject"].as_str().unwrap_or("").chars().filter(|c| !c.is_control()).collect();
        let subject = if subject.is_empty() {
            self.name.clone()
        } else if subject.to_ascii_lowercase().starts_with("re:") {
            subject
        } else {
            format!("Re: {subject}")
        };
        let domain = a.address.rsplit('@').next().unwrap_or("magnup.invalid");
        let mid = format!("<magnup.{}.{}@{}>", item["id"].as_i64().unwrap_or(0), crate::now_nanos(), domain);
        let mut b = Message::builder()
            .from(Mailbox::new(Some(self.name.clone()), from_addr))
            .to(Mailbox::new(to_name, to_box))
            .subject(subject)
            .message_id(Some(mid.clone()));
        if let Some(r) = item["reply_to"].as_str().filter(|r| r.starts_with('<') && r.ends_with('>') && !r.contains(['\r', '\n'])) {
            b = b.in_reply_to(r.to_string()).references(r.to_string());
        }
        let b = b.raw_header(LHeaderValue::new(LHeaderName::new_from_ascii_str("X-Mailer"), "Magnup".into()));
        let text = item["text"].as_str().unwrap_or("").to_string();
        let msg = if files.is_empty() {
            b.body(text)
        } else {
            let mut parts = MultiPart::mixed().singlepart(SinglePart::plain(text));
            for f in files {
                let kind = ContentType::parse(&f.mime).unwrap_or(ContentType::parse("application/octet-stream").expect("a type"));
                parts = parts.singlepart(Attachment::new(f.name).body(f.bytes, kind));
            }
            b.multipart(parts)
        };
        let msg = match msg {
            Ok(m) => m,
            Err(e) => return Sent::Failed(format!("message: {e}")),
        };
        // Connect to the address that was checked, not to the name again: a name that answers
        // a public address first and a private one next (DNS rebinding) cannot lead inside.
        // The certificate is still checked against the name.
        let addr = match resolve(&a.smtp_host, a.smtp_port, self.insecure).await {
            Ok(addr) => addr,
            Err(e) => return Sent::Failed(e),
        };
        let builder = if self.insecure {
            AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(addr.ip().to_string()).port(a.smtp_port)
        } else {
            let tls = match TlsParameters::new(a.smtp_host.clone()) {
                Ok(t) => t,
                Err(e) => return Sent::Failed(format!("SMTP TLS: {e}")),
            };
            let mode = if a.smtp_port == 465 { Tls::Wrapper(tls) } else { Tls::Required(tls) };
            AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(addr.ip().to_string())
                .port(a.smtp_port)
                .hello_name(lettre::transport::smtp::extension::ClientId::Domain(domain.to_string()))
                .tls(mode)
                .credentials(Credentials::new(a.smtp_user.clone(), a.smtp_pass.clone()))
        };
        let mailer = builder.timeout(Some(Duration::from_secs(30))).build();
        match mailer.send(msg).await {
            Ok(_) => Sent::Ok { external_id: Some(mid) },
            Err(e) if e.is_permanent() => Sent::Failed(format!("SMTP: {e}")),
            Err(e) => Sent::Later(format!("SMTP: {e}")),
        }
    }
}

/// Starts an inbox's mailbox reader.
pub fn start(s: &Settings, api: Magnupd, inbox: &Value) -> Option<(Arc<Mailer>, JoinHandle<()>)> {
    let id = inbox["id"].as_i64()?;
    let account = Account::from_inbox(inbox)?;
    let insecure = s.email_insecure;
    let every = s.email_poll;
    let name = inbox["name"].as_str().unwrap_or("Destek").to_string();
    let mailer = Arc::new(Mailer { account: account.clone(), insecure, name });
    let task = tokio::spawn(async move {
        let mut ok: Option<bool> = None;
        loop {
            match round(id, &account, insecure, &api).await {
                Ok(()) => {
                    if ok != Some(true) {
                        api.status(id, true, None, json!({"address": account.address})).await;
                        ok = Some(true);
                    }
                }
                Err(e) => {
                    tracing::debug!("kutu {id}: {e}");
                    if ok != Some(false) {
                        api.status(id, false, Some(&e), json!({"address": account.address})).await;
                        ok = Some(false);
                    }
                }
            }
            tokio::time::sleep(every).await;
        }
    });
    Some((mailer, task))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_addresses_refused() {
        for ip in ["127.0.0.1", "10.1.2.3", "192.168.1.1", "172.16.0.1", "169.254.169.254", "100.64.0.1", "0.0.0.0", "::1", "fd00::1", "fe80::1", "::ffff:127.0.0.1"] {
            assert!(private(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["1.1.1.1", "49.12.17.0", "2606:4700::1111"] {
            assert!(!private(ip.parse().unwrap()), "{ip}");
        }
    }

    #[test]
    fn quoted_history_and_html() {
        assert_eq!(strip_quoted("Teşekkürler!\n\nOn Mon, 1 Jan 2026, Destek <d@x.com> wrote:\n> eski"), "Teşekkürler!");
        assert_eq!(strip_quoted("Tamam\n> alıntı\nsonra"), "Tamam\nsonra");
        assert_eq!(strip_quoted("Evet\n1 Oca 2026 Pzt, Destek şunu yazdı:\n> x"), "Evet");
        assert_eq!(strip_html("<p>Merhaba&nbsp;<b>dünya</b></p><script>alert(1)</script><style>p{}</style>son").trim(), "Merhaba dünya\nson".trim());
    }

    fn mail(headers: &str, body: &str) -> Vec<u8> {
        format!("From: Ayşe <ayse@example.com>\r\nTo: destek@dukkan.com\r\nSubject: Sipariş\r\nMessage-ID: <abc@example.com>\r\n{headers}\r\n{body}").into_bytes()
    }

    #[test]
    fn files_in_mail() {
        let raw = b"From: a@b.com\r\nSubject: Fatura\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=X\r\n\r\n--X\r\nContent-Type: text/plain\r\n\r\nEkte.\r\n--X\r\nContent-Type: application/pdf; name=\"fatura.pdf\"\r\nContent-Disposition: attachment; filename=\"fatura.pdf\"\r\nContent-Transfer-Encoding: base64\r\n\r\nJVBERi0xLjQ=\r\n--X\r\nContent-Type: image/png\r\nContent-Disposition: inline\r\nContent-ID: <logo>\r\nContent-Transfer-Encoding: base64\r\n\r\niVBORw0KGgo=\r\n--X--\r\n";
        let f = files_of(raw);
        assert_eq!(f.len(), 1, "not the signature's logo");
        assert_eq!((f[0].0.as_str(), f[0].1.as_str(), f[0].2.as_slice()), ("fatura.pdf", "application/pdf", b"%PDF-1.4".as_slice()));
        assert_eq!(inbound_of(3, "x@y.com", raw, "i").unwrap()["text"], "Ekte.");
    }

    #[test]
    fn customers_mail_and_automatic_mail() {
        let m = inbound_of(3, "destek@dukkan.com", &mail("", "Siparişim nerede?\r\n"), "imap:1:1").unwrap();
        assert_eq!(m["sender"], "ayse@example.com");
        assert_eq!(m["name"], "Ayşe");
        assert_eq!(m["external_id"], "<abc@example.com>");
        assert_eq!(m["subject"], "Sipariş");
        assert_eq!(m["text"], "Siparişim nerede?");
        assert!(inbound_of(3, "destek@dukkan.com", &mail("Auto-Submitted: auto-replied\r\n", "izindeyim"), "x").is_none());
        assert!(inbound_of(3, "destek@dukkan.com", &mail("Precedence: bulk\r\n", "x"), "x").is_none());
        assert!(inbound_of(3, "destek@dukkan.com", &mail("List-Id: <l.example.com>\r\n", "x"), "x").is_none());
        assert!(inbound_of(3, "ayse@example.com", &mail("", "kendimden"), "x").is_none(), "our own address");
        let bounce = b"From: MAILER-DAEMON@mx.example.com\r\nSubject: Undelivered\r\n\r\nx".to_vec();
        assert!(inbound_of(3, "destek@dukkan.com", &bounce, "x").is_none());
        let no_id = b"From: a@b.com\r\nSubject: x\r\n\r\nmerhaba".to_vec();
        assert_eq!(inbound_of(3, "destek@dukkan.com", &no_id, "imap:7:9").unwrap()["external_id"], "imap:7:9");
    }
}
