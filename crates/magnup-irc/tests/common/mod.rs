//! A small fake IRC server for integration tests.
//!
//! It speaks just enough IRC to exercise the client: CAP LS/REQ/END, SASL PLAIN,
//! NICK collisions, registration (001/005), JOIN with NAMES, PRIVMSG relay with
//! echo-message and server-time, PING/PONG, QUIT. Optionally over TLS with a
//! self-signed certificate. Shared between the magnup-irc and magnup-core tests.

#![allow(dead_code)]

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, Notify};

pub const SASL_ACCOUNT: &str = "testacc";
pub const SASL_PASSWORD: &str = "dogru-parola";

#[derive(Default)]
struct Hub {
    next_id: u64,
    clients: HashMap<u64, ClientInfo>,
    /// Channel name (lowercase) -> member ids in join order. First joiner gets op.
    channels: HashMap<String, Vec<u64>>,
    /// Channel name (lowercase) -> mode letters without lists, e.g. "nt".
    modes: HashMap<String, String>,
    bans: HashMap<String, Vec<String>>,
    topics: HashMap<String, String>,
}

struct ClientInfo {
    nick: String,
    caps: HashSet<String>,
    tx: mpsc::UnboundedSender<String>,
    kill: Arc<Notify>,
}

#[derive(Clone)]
pub struct MockServer {
    pub addr: SocketAddr,
    hub: Arc<Mutex<Hub>>,
}

impl MockServer {
    pub async fn start(tls: bool) -> MockServer {
        Self::start_at("127.0.0.1:0", tls).await
    }

    pub async fn start_at(addr: &str, tls: bool) -> MockServer {
        let listener = TcpListener::bind(addr).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let hub = Arc::new(Mutex::new(Hub::default()));
        let acceptor = if tls { Some(tls_acceptor()) } else { None };
        let h = hub.clone();
        tokio::spawn(async move {
            loop {
                let Ok((tcp, _)) = listener.accept().await else { break };
                let hub = h.clone();
                let acceptor = acceptor.clone();
                tokio::spawn(async move {
                    match acceptor {
                        Some(a) => {
                            if let Ok(s) = a.accept(tcp).await {
                                serve(s, hub).await;
                            }
                        }
                        None => serve(tcp, hub).await,
                    }
                });
            }
        });
        MockServer { addr, hub }
    }

    /// Closes every client connection (simulates a server restart or network drop).
    pub fn drop_all(&self) {
        let mut hub = self.hub.lock().unwrap();
        for c in hub.clients.values() {
            c.kill.notify_one();
        }
        hub.clients.clear();
        hub.channels.clear();
    }

    pub fn client_count(&self) -> usize {
        self.hub.lock().unwrap().clients.len()
    }
}

fn tls_acceptor() -> tokio_rustls::TlsAcceptor {
    let ck = rcgen::generate_simple_self_signed(vec!["localhost".to_string()]).unwrap();
    let cert = ck.cert.der().clone();
    let key = rustls::pki_types::PrivateKeyDer::Pkcs8(rustls::pki_types::PrivatePkcs8KeyDer::from(
        ck.signing_key.serialize_der(),
    ));
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert], key)
        .unwrap();
    tokio_rustls::TlsAcceptor::from(Arc::new(config))
}

async fn serve<S: AsyncRead + AsyncWrite + Unpin + Send + 'static>(stream: S, hub: Arc<Mutex<Hub>>) {
    let (r, mut w) = tokio::io::split(stream);
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    let kill = Arc::new(Notify::new());
    let id = {
        let mut h = hub.lock().unwrap();
        h.next_id += 1;
        let id = h.next_id;
        h.clients.insert(
            id,
            ClientInfo {
                nick: String::new(),
                caps: HashSet::new(),
                tx: tx.clone(),
                kill: kill.clone(),
            },
        );
        id
    };
    let writer = tokio::spawn(async move {
        while let Some(line) = rx.recv().await {
            if w.write_all(format!("{line}\r\n").as_bytes()).await.is_err() {
                break;
            }
        }
        let _ = w.shutdown().await;
    });

    let mut lines = BufReader::new(r).lines();
    let mut c = Conn {
        id,
        hub: hub.clone(),
        tx,
        nick: None,
        user: false,
        cap_negotiating: false,
        registered: false,
    };
    loop {
        tokio::select! {
            line = lines.next_line() => {
                let Ok(Some(line)) = line else { break };
                if !c.alive() || !c.handle(&line) {
                    break;
                }
            }
            _ = kill.notified() => break,
        }
    }
    c.leave_all("Connection closed");
    hub.lock().unwrap().clients.remove(&id);
    writer.abort();
}

struct Conn {
    id: u64,
    hub: Arc<Mutex<Hub>>,
    tx: mpsc::UnboundedSender<String>,
    nick: Option<String>,
    user: bool,
    cap_negotiating: bool,
    registered: bool,
}

impl Conn {
    fn alive(&self) -> bool {
        self.hub.lock().unwrap().clients.contains_key(&self.id)
    }

    fn send(&self, line: &str) {
        let _ = self.tx.send(line.to_string());
    }

    fn me(&self) -> String {
        self.nick.clone().unwrap_or_else(|| "*".into())
    }

    fn mask(&self) -> String {
        format!("{}!user@mock.host", self.me())
    }

    fn has_cap(&self, cap: &str) -> bool {
        self.hub
            .lock()
            .unwrap()
            .clients
            .get(&self.id)
            .is_some_and(|c| c.caps.contains(cap))
    }

    fn try_register(&mut self) {
        if self.registered || self.cap_negotiating || !self.user || self.nick.is_none() {
            return;
        }
        self.registered = true;
        let me = self.me();
        self.send(&format!(":mock.server 001 {me} :Welcome to MockNet {me}"));
        self.send(&format!(":mock.server 005 {me} PREFIX=(qaohv)~&@%+ CHANTYPES=# NETWORK=MockNet CASEMAPPING=rfc1459 :are supported by this server"));
        self.send(&format!(":mock.server 375 {me} :- mock.server Message of the day -"));
        self.send(&format!(":mock.server 376 {me} :End of /MOTD command."));
    }

    /// Returns false to close the connection.
    fn handle(&mut self, line: &str) -> bool {
        // Client-only tags (+draft/react, +typing...) are relayed; others are dropped.
        let (client_tags, line) = match line.strip_prefix('@') {
            Some(rest) => {
                let (tags, after) = rest.split_once(' ').unwrap_or((rest, ""));
                let kept: Vec<&str> = tags.split(';').filter(|t| t.starts_with('+')).collect();
                (kept.join(";"), after)
            }
            None => (String::new(), line),
        };
        let (cmd, rest) = line.split_once(' ').unwrap_or((line, ""));
        // A leading ':' (e.g. "AWAY :msg") starts the trailing parameter too.
        let spaced = format!(" {rest}");
        let args: Vec<&str> = spaced.splitn(2, " :").map(str::trim_start).collect();
        let words: Vec<&str> = args
            .first()
            .map(|a| a.split(' ').filter(|s| !s.is_empty()).collect())
            .unwrap_or_default();
        let trailing = args.get(1).copied();
        match cmd.to_ascii_uppercase().as_str() {
            "CAP" => {
                match words.first().copied() {
                    Some("LS") => {
                        self.cap_negotiating = true;
                        self.send(":mock.server CAP * LS :sasl server-time echo-message multi-prefix message-tags away-notify");
                    }
                    Some("REQ") => {
                        let caps = trailing.unwrap_or("").to_string();
                        if let Some(c) = self.hub.lock().unwrap().clients.get_mut(&self.id) {
                            c.caps.extend(caps.split(' ').map(str::to_string));
                        }
                        self.send(&format!(":mock.server CAP * ACK :{caps}"));
                    }
                    Some("END") => {
                        self.cap_negotiating = false;
                        self.try_register();
                    }
                    _ => {}
                }
            }
            "AUTHENTICATE" => {
                let arg = words.first().copied().unwrap_or("");
                if arg == "PLAIN" {
                    self.send("AUTHENTICATE +");
                } else {
                    use base64::Engine;
                    let ok = base64::engine::general_purpose::STANDARD
                        .decode(arg)
                        .ok()
                        .and_then(|b| String::from_utf8(b).ok())
                        .is_some_and(|s| s == format!("{SASL_ACCOUNT}\0{SASL_ACCOUNT}\0{SASL_PASSWORD}"));
                    let me = self.me();
                    if ok {
                        self.send(&format!(
                            ":mock.server 900 {me} {} {SASL_ACCOUNT} :You are now logged in",
                            self.mask()
                        ));
                        self.send(&format!(":mock.server 903 {me} :SASL authentication successful"));
                    } else {
                        self.send(&format!(":mock.server 904 {me} :SASL authentication failed"));
                    }
                }
            }
            "NICK" => {
                let want = words.first().copied().or(trailing).unwrap_or("").to_string();
                let taken = self
                    .hub
                    .lock()
                    .unwrap()
                    .clients
                    .iter()
                    .any(|(id, c)| *id != self.id && c.nick.eq_ignore_ascii_case(&want));
                if taken {
                    self.send(&format!(
                        ":mock.server 433 {} {want} :Nickname is already in use",
                        self.me()
                    ));
                } else {
                    if self.registered {
                        let line = format!(":{} NICK {want}", self.mask());
                        self.broadcast_to_peers(&line, true);
                    }
                    self.nick = Some(want.clone());
                    if let Some(c) = self.hub.lock().unwrap().clients.get_mut(&self.id) {
                        c.nick = want;
                    }
                    self.try_register();
                }
            }
            "USER" => {
                self.user = true;
                self.try_register();
            }
            "PING" => {
                let token = trailing.or(words.first().copied()).unwrap_or("");
                self.send(&format!(":mock.server PONG mock.server :{token}"));
            }
            "JOIN" if self.registered => {
                for chan in words
                    .first()
                    .copied()
                    .unwrap_or("")
                    .split(',')
                    .filter(|s| !s.is_empty())
                {
                    self.join(chan);
                }
            }
            "PART" if self.registered => {
                let chan = words.first().copied().unwrap_or("");
                let line = format!(":{} PART {chan} :{}", self.mask(), trailing.unwrap_or(""));
                self.to_channel(chan, &line, true);
                let mut hub = self.hub.lock().unwrap();
                if let Some(m) = hub.channels.get_mut(&chan.to_lowercase()) {
                    m.retain(|id| *id != self.id);
                }
            }
            "PRIVMSG" | "NOTICE" if self.registered => {
                let target = words.first().copied().unwrap_or("");
                let text = trailing.or(words.get(1).copied()).unwrap_or("");
                let msgid = {
                    let mut hub = self.hub.lock().unwrap();
                    hub.next_id += 1;
                    format!("m{}", hub.next_id)
                };
                let mut tags = format!("msgid={msgid}");
                if !client_tags.is_empty() {
                    tags = format!("{tags};{client_tags}");
                }
                let plain = format!(":{} {} {target} :{text}", self.mask(), cmd.to_ascii_uppercase());
                let line = format!("@{tags} {plain}");
                if target.eq_ignore_ascii_case("ChanServ") {
                    // A tiny ChanServ: INFO and xOP commands, Anope-style replies.
                    let me = self.me();
                    let parts: Vec<&str> = text.split_whitespace().collect();
                    let reply = |t: &str| format!(":ChanServ!service@services.mock NOTICE {me} :{t}");
                    match parts.first().map(|p| p.to_ascii_uppercase()).as_deref() {
                        Some("INFO") => {
                            let chan = parts.get(1).copied().unwrap_or("#?");
                            for l in [
                                format!("Information for channel {chan}:"),
                                "        Founder: MaviS".to_string(),
                                "     Registered: Dec 17 2026 20:00:00 UTC".to_string(),
                                "    Description: Magnup test kanalı".to_string(),
                            ] {
                                self.send(&reply(&l));
                            }
                        }
                        Some(lvl @ ("AOP" | "SOP" | "VOP")) => {
                            let chan = parts.get(1).copied().unwrap_or("#?");
                            match parts.get(2).map(|p| p.to_ascii_uppercase()).as_deref() {
                                Some("LIST") => {
                                    self.send(&reply(&format!("{lvl} list for {chan}:")));
                                    self.send(&reply("  Num  Nick"));
                                    self.send(&reply("    1  Kaptan"));
                                    self.send(&reply(&format!("End of {lvl} list.")));
                                }
                                Some("ADD") => self.send(&reply(&format!(
                                    "{} added to {chan} {lvl} list.",
                                    parts.get(3).unwrap_or(&"?")
                                ))),
                                Some("DEL") => self.send(&reply(&format!(
                                    "{} deleted from {chan} {lvl} list.",
                                    parts.get(3).unwrap_or(&"?")
                                ))),
                                _ => self.send(&reply("Syntax error.")),
                            }
                        }
                        _ => self.send(&reply("Unknown command.")),
                    }
                    return true;
                }
                if target.starts_with('#') {
                    self.to_channel(target, &line, false);
                } else {
                    let hub = self.hub.lock().unwrap();
                    if let Some(c) = hub.clients.values().find(|c| c.nick.eq_ignore_ascii_case(target)) {
                        let _ = c.tx.send(line.clone());
                    }
                }
                if self.has_cap("echo-message") {
                    self.send(&format!("@time={};{tags} {plain}", now_iso()));
                }
            }
            "TAGMSG" if self.registered => {
                let target = words.first().copied().unwrap_or("");
                if client_tags.is_empty() {
                    return true;
                }
                let line = format!("@{client_tags} :{} TAGMSG {target}", self.mask());
                if target.starts_with('#') {
                    self.to_channel(target, &line, self.has_cap("echo-message"));
                } else {
                    let hub = self.hub.lock().unwrap();
                    if let Some(c) = hub.clients.values().find(|c| c.nick.eq_ignore_ascii_case(target)) {
                        let _ = c.tx.send(line.clone());
                    }
                }
            }
            "AWAY" if self.registered => {
                let me = self.me();
                let line = match trailing.or(words.first().copied()) {
                    Some(m) if !m.is_empty() => {
                        self.send(&format!(":mock.server 306 {me} :You have been marked as being away"));
                        format!(":{} AWAY :{m}", self.mask())
                    }
                    _ => {
                        self.send(&format!(
                            ":mock.server 305 {me} :You are no longer marked as being away"
                        ));
                        format!(":{} AWAY", self.mask())
                    }
                };
                self.broadcast_to_peers(&line, false);
            }
            "WHO" if self.registered => {
                let chan = words.first().copied().unwrap_or("");
                let me = self.me();
                let nicks: Vec<String> = {
                    let hub = self.hub.lock().unwrap();
                    hub.channels
                        .get(&chan.to_lowercase())
                        .map(|m| {
                            m.iter()
                                .filter_map(|id| hub.clients.get(id).map(|c| c.nick.clone()))
                                .collect()
                        })
                        .unwrap_or_default()
                };
                for n in nicks {
                    self.send(&format!(
                        ":mock.server 352 {me} {chan} user mock.host mock.server {n} H :0 Tester"
                    ));
                }
                self.send(&format!(":mock.server 315 {me} {chan} :End of /WHO list."));
            }
            "WHOIS" if self.registered => {
                let target = words.last().copied().unwrap_or("");
                let me = self.me();
                let found = {
                    let hub = self.hub.lock().unwrap();
                    hub.clients
                        .iter()
                        .find(|(_, c)| c.nick.eq_ignore_ascii_case(target))
                        .map(|(id, c)| {
                            let chans: Vec<String> = hub
                                .channels
                                .iter()
                                .filter(|(_, m)| m.contains(id))
                                .map(|(n, _)| n.clone())
                                .collect();
                            (c.nick.clone(), chans)
                        })
                };
                match found {
                    Some((nick, chans)) => {
                        self.send(&format!(":mock.server 311 {me} {nick} user mock.host * :Magnup Tester"));
                        self.send(&format!(":mock.server 319 {me} {nick} :{}", chans.join(" ")));
                        self.send(&format!(":mock.server 312 {me} {nick} mock.server :Mock IRC"));
                        self.send(&format!(
                            ":mock.server 317 {me} {nick} 42 1797500000 :seconds idle, signon time"
                        ));
                        self.send(&format!(":mock.server 318 {me} {nick} :End of /WHOIS list."));
                    }
                    None => {
                        self.send(&format!(":mock.server 401 {me} {target} :No such nick/channel"));
                        self.send(&format!(":mock.server 318 {me} {target} :End of /WHOIS list."));
                    }
                }
            }
            "MODE" if self.registered && words.first().is_some_and(|w| w.starts_with('#')) => {
                let chan = words[0].to_string();
                let key = chan.to_lowercase();
                let me = self.me();
                if words.len() == 1 {
                    let m = self
                        .hub
                        .lock()
                        .unwrap()
                        .modes
                        .get(&key)
                        .cloned()
                        .unwrap_or_else(|| "nt".into());
                    self.send(&format!(":mock.server 324 {me} {chan} +{m}"));
                } else if words.len() == 2 && words[1] == "+b" {
                    let bans = self.hub.lock().unwrap().bans.get(&key).cloned().unwrap_or_default();
                    for b in bans {
                        self.send(&format!(":mock.server 367 {me} {chan} {b} {} 1797500000", self.mask()));
                    }
                    self.send(&format!(":mock.server 368 {me} {chan} :End of Channel Ban List"));
                } else {
                    let change = words[1];
                    let arg = words.get(2).copied();
                    {
                        let mut hub = self.hub.lock().unwrap();
                        let adding = change.starts_with('+');
                        for c in change.chars().filter(|c| *c != '+' && *c != '-') {
                            match c {
                                'b' => {
                                    let list = hub.bans.entry(key.clone()).or_default();
                                    let mask = arg.unwrap_or("").to_string();
                                    if adding {
                                        list.push(mask)
                                    } else {
                                        list.retain(|m| *m != mask)
                                    }
                                }
                                'o' | 'h' | 'v' => {}
                                _ => {
                                    let m = hub.modes.entry(key.clone()).or_insert_with(|| "nt".into());
                                    if adding && !m.contains(c) {
                                        m.push(c)
                                    }
                                    if !adding {
                                        *m = m.replace(c, "")
                                    }
                                }
                            }
                        }
                    }
                    let line = format!(
                        ":{} MODE {chan} {change}{}",
                        self.mask(),
                        arg.map(|a| format!(" {a}")).unwrap_or_default()
                    );
                    self.to_channel(&chan, &line, true);
                }
            }
            "KICK" if self.registered => {
                let (Some(chan), Some(target)) = (words.first().copied(), words.get(1).copied()) else {
                    return true;
                };
                // The reason may arrive without ':' when it is a single word.
                let reason = trailing
                    .map(str::to_string)
                    .unwrap_or_else(|| words.get(2..).map(|w| w.join(" ")).unwrap_or_default());
                let line = format!(":{} KICK {chan} {target} :{reason}", self.mask());
                self.to_channel(chan, &line, true);
                let mut hub = self.hub.lock().unwrap();
                let id = hub
                    .clients
                    .iter()
                    .find(|(_, c)| c.nick.eq_ignore_ascii_case(target))
                    .map(|(id, _)| *id);
                if let (Some(id), Some(m)) = (id, hub.channels.get_mut(&chan.to_lowercase())) {
                    m.retain(|x| *x != id);
                }
            }
            "TOPIC" if self.registered => {
                let chan = words.first().copied().unwrap_or("");
                if let Some(t) = trailing {
                    self.hub
                        .lock()
                        .unwrap()
                        .topics
                        .insert(chan.to_lowercase(), t.to_string());
                    let line = format!(":{} TOPIC {chan} :{t}", self.mask());
                    self.to_channel(chan, &line, true);
                }
            }
            "LIST" if self.registered => {
                let me = self.me();
                self.send(&format!(":mock.server 321 {me} Channel :Users  Name"));
                let rows: Vec<(String, usize)> = {
                    let hub = self.hub.lock().unwrap();
                    hub.channels.iter().map(|(name, m)| (name.clone(), m.len())).collect()
                };
                for (name, users) in rows {
                    self.send(&format!(":mock.server 322 {me} {name} {users} :Test kanalı"));
                }
                self.send(&format!(":mock.server 323 {me} :End of /LIST"));
            }
            "QUIT" => {
                let line = format!(":{} QUIT :Quit: {}", self.mask(), trailing.unwrap_or(""));
                self.broadcast_to_peers(&line, false);
                self.send("ERROR :Closing Link: mock.server (Quit)");
                return false;
            }
            _ => {}
        }
        true
    }

    fn join(&mut self, chan: &str) {
        let key = chan.to_lowercase();
        let names = {
            let mut hub = self.hub.lock().unwrap();
            let members = hub.channels.entry(key.clone()).or_default();
            if !members.contains(&self.id) {
                members.push(self.id);
            }
            let ids = members.clone();
            ids.iter()
                .enumerate()
                .filter_map(|(i, id)| {
                    hub.clients
                        .get(id)
                        .map(|c| format!("{}{}", if i == 0 { "@" } else { "" }, c.nick))
                })
                .collect::<Vec<_>>()
                .join(" ")
        };
        let line = format!(":{} JOIN {chan}", self.mask());
        self.to_channel(chan, &line, true);
        let me = self.me();
        self.send(&format!(":mock.server 332 {me} {chan} :Test kanalı"));
        self.send(&format!(":mock.server 353 {me} = {chan} :{names}"));
        self.send(&format!(":mock.server 366 {me} {chan} :End of /NAMES list."));
    }

    fn to_channel(&self, chan: &str, line: &str, include_self: bool) {
        let hub = self.hub.lock().unwrap();
        if let Some(members) = hub.channels.get(&chan.to_lowercase()) {
            for id in members {
                if *id == self.id && !include_self {
                    continue;
                }
                if let Some(c) = hub.clients.get(id) {
                    let _ = c.tx.send(line.to_string());
                }
            }
        }
    }

    /// Sends to everyone sharing a channel with us.
    fn broadcast_to_peers(&self, line: &str, include_self: bool) {
        let hub = self.hub.lock().unwrap();
        let mut sent = HashSet::new();
        for members in hub.channels.values().filter(|m| m.contains(&self.id)) {
            for id in members {
                if (*id == self.id && !include_self) || !sent.insert(*id) {
                    continue;
                }
                if let Some(c) = hub.clients.get(id) {
                    let _ = c.tx.send(line.to_string());
                }
            }
        }
        if include_self && sent.is_empty() {
            self.send(line);
        }
    }

    fn leave_all(&self, _reason: &str) {
        let mut hub = self.hub.lock().unwrap();
        for m in hub.channels.values_mut() {
            m.retain(|id| *id != self.id);
        }
    }
}

/// Current UTC time as an IRCv3 server-time value (no date library needed).
fn now_iso() -> String {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let secs = d.as_secs();
    let (days, rem) = (secs / 86_400, secs % 86_400);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60,
        d.subsec_millis()
    )
}
