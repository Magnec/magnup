//! A small TURN server (RFC 5766 / RFC 8656 subset) for networks where clients cannot
//! reach the media port directly.
//!
//! * Listens on UDP and TCP (`voice.turn_port`, 3478 by default).
//! * Credentials are short-lived: the username is `EXPIRY:USER_ID:SESSION_ID`, the
//!   password `base64(HMAC-SHA1(turn_secret, username))` ("TURN REST API" style).
//!   `voice.join` hands them out. Since 4.1 they stop working when their login session
//!   ends or the account is suspended or deleted: every authenticated request checks it
//!   (cached for a few seconds), and allocations of ended credentials are removed.
//! * It relays only to this server's own SFU (its public IP and media port), so it
//!   cannot be used as an open relay to the rest of the internet.
//! * One relayed UDP socket per allocation; permissions and channel bindings are
//!   honoured, ChannelData and Send/Data indications are both supported.

use crate::App;
use base64::Engine;
use hmac::{Hmac, Mac};
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr, TcpListener, UdpSocket};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type HmacSha1 = Hmac<sha1::Sha1>;

const MAGIC: u32 = 0x2112_A442;
const REALM: &str = "magnup";
/// Each allocation is a UDP socket (a file descriptor) and, since 4.0, a task instead of a
/// thread, so the ceiling is the descriptor limit rather than threads. Every participant
/// relayed through TURN holds about two (the app's UDP and TCP candidates), so 2 000
/// allocations serve roughly 1 000 relayed people.
const MAX_ALLOCATIONS: usize = 2000;
/// Allocations one user's credentials may hold at once (an app uses about two per call or
/// room; a few devices fit), and from one address (IPv6: one /64; many people may share an
/// office or carrier address).
const MAX_PER_USER: usize = 8;
const MAX_PER_ADDRESS: usize = 64;
/// TCP connections from one address, and how long a new one may take to get an allocation
/// (before that it is closed).
const TCP_PER_ADDRESS: usize = 16;
const TCP_FIRST_ALLOCATION: Duration = Duration::from_secs(15);
const TCP_IDLE: Duration = Duration::from_secs(120);
/// Answers to unauthenticated UDP requests (Binding, 401) per second, from one address and
/// in all: the source of a UDP packet can be forged, so these replies must not make the
/// server a reflector.
const UNAUTH_PER_ADDRESS: u32 = 20;
const UNAUTH_TOTAL: u32 = 2000;
const DEFAULT_LIFETIME: u32 = 600;
const MAX_LIFETIME: u32 = 3600;
/// How long handed-out credentials stay valid (if their session lives that long).
pub const CREDENTIAL_SECONDS: i64 = 12 * 3600;
/// How long a credential's "session still alive" answer is kept, and how often the
/// allocations are checked again: a revoked session loses its relays within about this.
const ALIVE_TTL: Duration = Duration::from_secs(10);

/// Is the login session (or, for credentials without one, the account) of a credential
/// still allowed to use the relay? None: could not tell right now (busy database).
pub type AliveCheck = Arc<dyn Fn(i64, Option<i64>, bool) -> Option<bool> + Send + Sync>;

// Methods and classes.
const BINDING: u16 = 0x001;
const ALLOCATE: u16 = 0x003;
const REFRESH: u16 = 0x004;
const SEND: u16 = 0x006;
const DATA: u16 = 0x007;
const CREATE_PERMISSION: u16 = 0x008;
const CHANNEL_BIND: u16 = 0x009;
const REQUEST: u16 = 0x000;
const INDICATION: u16 = 0x010;
const SUCCESS: u16 = 0x100;
const ERROR: u16 = 0x110;

// Attributes.
const A_USERNAME: u16 = 0x0006;
const A_INTEGRITY: u16 = 0x0008;
const A_ERROR: u16 = 0x0009;
const A_CHANNEL: u16 = 0x000C;
const A_LIFETIME: u16 = 0x000D;
const A_PEER: u16 = 0x0012;
const A_DATA: u16 = 0x0013;
const A_REALM: u16 = 0x0014;
const A_NONCE: u16 = 0x0015;
const A_RELAYED: u16 = 0x0016;
const A_TRANSPORT: u16 = 0x0019;
const A_XOR_MAPPED: u16 = 0x0020;
const A_SOFTWARE: u16 = 0x8022;
const A_FINGERPRINT: u16 = 0x8028;

/// Credentials for `user` on login `session`, valid for `CREDENTIAL_SECONDS` while the
/// session lasts.
pub fn credentials(secret: &str, user: i64, session: Option<i64>, now_secs: i64) -> (String, String) {
    let username = match session {
        Some(sid) => format!("{}:{user}:{sid}", now_secs + CREDENTIAL_SECONDS),
        None => format!("{}:{user}", now_secs + CREDENTIAL_SECONDS),
    };
    (username.clone(), password_for(secret, &username))
}

fn password_for(secret: &str, username: &str) -> String {
    let mut mac = HmacSha1::new_from_slice(secret.as_bytes()).expect("any key length");
    mac.update(username.as_bytes());
    base64::engine::general_purpose::STANDARD.encode(mac.finalize().into_bytes())
}

/// The long-term key of RFC 5389: MD5(username ":" realm ":" password).
fn long_term_key(username: &str, password: &str) -> [u8; 16] {
    use md5::Digest;
    let mut h = md5::Md5::new();
    h.update(format!("{username}:{REALM}:{password}").as_bytes());
    h.finalize().into()
}

// ------------------------------------------------------------------ messages

#[derive(Debug)]
struct Msg {
    method: u16,
    class: u16,
    tid: [u8; 12],
    /// (type, value, offset of the attribute header in the raw message)
    attrs: Vec<(u16, Vec<u8>, usize)>,
}

impl Msg {
    fn parse(b: &[u8]) -> Option<Msg> {
        if b.len() < 20 || b[0] & 0xC0 != 0 {
            return None;
        }
        let t = u16::from_be_bytes([b[0], b[1]]);
        let len = u16::from_be_bytes([b[2], b[3]]) as usize;
        if u32::from_be_bytes([b[4], b[5], b[6], b[7]]) != MAGIC || 20 + len > b.len() || !len.is_multiple_of(4) {
            return None;
        }
        let method = (t & 0x000F) | ((t & 0x00E0) >> 1) | ((t & 0x3E00) >> 2);
        let class = t & 0x0110;
        let mut tid = [0u8; 12];
        tid.copy_from_slice(&b[8..20]);
        let mut attrs = Vec::new();
        let mut i = 20;
        while i + 4 <= 20 + len {
            let at = u16::from_be_bytes([b[i], b[i + 1]]);
            let al = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
            if i + 4 + al > 20 + len {
                return None;
            }
            attrs.push((at, b[i + 4..i + 4 + al].to_vec(), i));
            i += 4 + al.div_ceil(4) * 4;
        }
        Some(Msg { method, class, tid, attrs })
    }

    fn attr(&self, t: u16) -> Option<&[u8]> {
        self.attrs.iter().find(|a| a.0 == t).map(|a| a.1.as_slice())
    }

    fn text(&self, t: u16) -> Option<String> {
        self.attr(t).and_then(|v| String::from_utf8(v.to_vec()).ok())
    }
}

fn msg_type(method: u16, class: u16) -> u16 {
    (method & 0x000F) | ((method & 0x0070) << 1) | ((method & 0x0F80) << 2) | class
}

struct Builder {
    buf: Vec<u8>,
}

impl Builder {
    fn new(method: u16, class: u16, tid: &[u8; 12]) -> Builder {
        let mut buf = Vec::with_capacity(128);
        buf.extend_from_slice(&msg_type(method, class).to_be_bytes());
        buf.extend_from_slice(&[0, 0]);
        buf.extend_from_slice(&MAGIC.to_be_bytes());
        buf.extend_from_slice(tid);
        Builder { buf }
    }

    fn attr(&mut self, t: u16, v: &[u8]) -> &mut Self {
        self.buf.extend_from_slice(&t.to_be_bytes());
        self.buf.extend_from_slice(&(v.len() as u16).to_be_bytes());
        self.buf.extend_from_slice(v);
        while !self.buf.len().is_multiple_of(4) {
            self.buf.push(0);
        }
        self.set_len();
        self
    }

    fn set_len(&mut self) {
        let len = (self.buf.len() - 20) as u16;
        self.buf[2..4].copy_from_slice(&len.to_be_bytes());
    }

    fn xor_addr(&mut self, t: u16, a: SocketAddr) -> &mut Self {
        let tid: [u8; 12] = self.buf[8..20].try_into().unwrap();
        let v = encode_xor_addr(a, &tid);
        self.attr(t, &v)
    }

    fn error(&mut self, code: u16, reason: &str) -> &mut Self {
        let mut v = vec![0, 0, (code / 100) as u8, (code % 100) as u8];
        v.extend_from_slice(reason.as_bytes());
        self.attr(A_ERROR, &v)
    }

    /// MESSAGE-INTEGRITY and FINGERPRINT, then the bytes.
    fn finish(mut self, key: Option<&[u8]>) -> Vec<u8> {
        if let Some(key) = key {
            // The length must already count the integrity attribute (24 bytes).
            let len = (self.buf.len() - 20 + 24) as u16;
            self.buf[2..4].copy_from_slice(&len.to_be_bytes());
            let mut mac = HmacSha1::new_from_slice(key).expect("key");
            mac.update(&self.buf);
            let tag = mac.finalize().into_bytes();
            self.attr(A_INTEGRITY, &tag);
        }
        let len = (self.buf.len() - 20 + 8) as u16;
        self.buf[2..4].copy_from_slice(&len.to_be_bytes());
        let crc = crc32fast::hash(&self.buf) ^ 0x5354_554E;
        self.attr(A_FINGERPRINT, &crc.to_be_bytes());
        self.buf
    }
}

fn encode_xor_addr(a: SocketAddr, tid: &[u8; 12]) -> Vec<u8> {
    let port = a.port() ^ (MAGIC >> 16) as u16;
    match a.ip() {
        IpAddr::V4(ip) => {
            let x = u32::from(ip) ^ MAGIC;
            let mut v = vec![0, 1];
            v.extend_from_slice(&port.to_be_bytes());
            v.extend_from_slice(&x.to_be_bytes());
            v
        }
        IpAddr::V6(ip) => {
            let mut key = [0u8; 16];
            key[..4].copy_from_slice(&MAGIC.to_be_bytes());
            key[4..].copy_from_slice(tid);
            let o = ip.octets();
            let mut v = vec![0, 2];
            v.extend_from_slice(&port.to_be_bytes());
            v.extend((0..16).map(|i| o[i] ^ key[i]));
            v
        }
    }
}

fn decode_xor_addr(v: &[u8], tid: &[u8; 12]) -> Option<SocketAddr> {
    if v.len() < 8 {
        return None;
    }
    let port = u16::from_be_bytes([v[2], v[3]]) ^ (MAGIC >> 16) as u16;
    match v[1] {
        1 => {
            let x = u32::from_be_bytes([v[4], v[5], v[6], v[7]]) ^ MAGIC;
            Some(SocketAddr::new(IpAddr::from(x.to_be_bytes()), port))
        }
        2 if v.len() >= 20 => {
            let mut key = [0u8; 16];
            key[..4].copy_from_slice(&MAGIC.to_be_bytes());
            key[4..].copy_from_slice(tid);
            let o: [u8; 16] = std::array::from_fn(|i| v[4 + i] ^ key[i]);
            Some(SocketAddr::new(IpAddr::from(o), port))
        }
        _ => None,
    }
}

/// Checks MESSAGE-INTEGRITY of a raw request with `key`.
fn integrity_ok(raw: &[u8], m: &Msg, key: &[u8]) -> bool {
    let Some((_, tag, off)) = m.attrs.iter().find(|a| a.0 == A_INTEGRITY) else { return false };
    let mut head = raw[..*off].to_vec();
    let len = (*off - 20 + 24) as u16;
    head[2..4].copy_from_slice(&len.to_be_bytes());
    let mut mac = HmacSha1::new_from_slice(key).expect("key");
    mac.update(&head);
    mac.verify_slice(tag).is_ok()
}

// ------------------------------------------------------------------ server

/// Where a client talks to us from.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Via {
    Udp(SocketAddr),
    Tcp(SocketAddr),
}

struct Allocation {
    relay: Arc<UdpSocket>,
    relayed: SocketAddr,
    username: String,
    expires: Instant,
    permissions: HashMap<IpAddr, Instant>,
    channels: HashMap<u16, SocketAddr>,
}

pub(crate) struct Turn {
    secret: String,
    /// The only peer we relay to: the SFU.
    sfu: SocketAddr,
    public_ip: IpAddr,
    udp: Arc<UdpSocket>,
    /// TCP clients: a bounded queue per connection, drained by its own writer task, so
    /// one slow client never holds up the others (4.0; tasks instead of threads in 4.1).
    tcp: Mutex<HashMap<SocketAddr, tokio::sync::mpsc::Sender<Vec<u8>>>>,
    allocs: Mutex<HashMap<Via, Allocation>>,
    /// Replies to unauthenticated UDP requests in the current second: per address, in all.
    unauth: Mutex<(Instant, HashMap<IpAddr, u32>, u32)>,
    /// Open TCP connections per address.
    tcp_per: Arc<crate::voice::PerAddress>,
    nonce: String,
    /// Where the relay tasks run.
    rt: Option<tokio::runtime::Handle>,
    /// Whether a credential's session still lives (None in unit tests: always).
    alive: Option<AliveCheck>,
    /// Answers of `alive` per credential identity ("user:session"), with when.
    alive_cache: Mutex<HashMap<String, (Instant, bool)>>,
}

static TCP_CONNS: AtomicUsize = AtomicUsize::new(0);

/// Starts the TURN server if voice is running and a port is configured.
pub fn start(app: &Arc<App>) {
    let port = app.voice_cfg().turn_port;
    if port == 0 {
        return;
    }
    let Some(sfu) = *app.voice.media_addr.lock().unwrap() else { return };
    let bind_ip: IpAddr = if sfu.ip().is_loopback() { sfu.ip() } else { IpAddr::from([0, 0, 0, 0]) };
    let udp = match UdpSocket::bind(SocketAddr::new(bind_ip, port)) {
        Ok(s) => Arc::new(s),
        Err(e) => {
            tracing::warn!("TURN: UDP {port} açılamadı: {e}");
            return;
        }
    };
    let tcp = TcpListener::bind(SocketAddr::new(bind_ip, port)).map_err(|e| tracing::warn!("TURN: TCP {port} açılamadı: {e}")).ok();
    let nonce: String = (0..16).map(|_| format!("{:x}", rand::random::<u8>() & 0xF)).collect();
    let turn = Arc::new(Turn {
        secret: app.turn_secret.clone(),
        sfu,
        public_ip: sfu.ip(),
        udp: udp.clone(),
        tcp: Mutex::new(HashMap::new()),
        allocs: Mutex::new(HashMap::new()),
        unauth: Mutex::new((Instant::now(), HashMap::new(), 0)),
        tcp_per: Arc::default(),
        nonce,
        rt: tokio::runtime::Handle::try_current().ok(),
        alive: Some({
            let weak = Arc::downgrade(app);
            Arc::new(move |user, session, wait| weak.upgrade().and_then(|app| crate::voice::credential_alive(&app, user, session, wait)))
        }),
        alive_cache: Mutex::new(HashMap::new()),
    });
    *app.turn_port.lock().unwrap() = Some(port);
    *app.turn.lock().unwrap() = Some(turn.clone());
    {
        let t = turn.clone();
        std::thread::Builder::new().name("magnupd-turn".into()).spawn(move || udp_loop(t)).expect("turn thread");
    }
    // TCP connections are tasks on the runtime (4.1), not threads.
    let tcp = match (&turn.rt, tcp) {
        (Some(rt), Some(l)) => {
            let _g = rt.enter();
            l.set_nonblocking(true).and_then(|_| tokio::net::TcpListener::from_std(l)).ok()
        }
        _ => None,
    };
    let tcp_on = tcp.is_some();
    if let (Some(rt), Some(listener)) = (turn.rt.clone(), tcp) {
        rt.spawn(tcp_accept(turn.clone(), listener));
    }
    {
        let t = turn.clone();
        std::thread::Builder::new()
            .name("magnupd-turn-gc".into())
            .spawn(move || loop {
                std::thread::sleep(ALIVE_TTL);
                let now = Instant::now();
                t.allocs.lock().unwrap().retain(|_, a| a.expires > now);
                t.sweep_revoked();
            })
            .expect("turn gc");
    }
    tracing::info!("TURN: {port} (UDP{})", if tcp_on { " + TCP" } else { "" });
}

impl Turn {
    fn send(&self, via: Via, data: &[u8]) {
        match via {
            Via::Udp(a) => {
                let _ = self.udp.send_to(data, a);
            }
            Via::Tcp(a) => {
                let mut map = self.tcp.lock().unwrap();
                if let Some(q) = map.get(&a) {
                    // Full: the client is not keeping up; drop like a congested UDP path.
                    if let Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) = q.try_send(data.to_vec()) {
                        map.remove(&a);
                    }
                }
            }
        }
    }

    /// May an unauthenticated request from `via` get an answer? TCP always (its source
    /// cannot be forged); UDP within the per-address and total budgets of this second.
    fn unauth_reply_ok(&self, via: Via) -> bool {
        let Via::Udp(from) = via else { return true };
        let mut g = self.unauth.lock().unwrap();
        let now = Instant::now();
        if now.duration_since(g.0) >= Duration::from_secs(1) {
            g.0 = now;
            g.1.clear();
            g.2 = 0;
        }
        if g.2 >= UNAUTH_TOTAL {
            return false;
        }
        let n = g.1.entry(crate::util::addr_net(from.ip())).or_insert(0);
        if *n >= UNAUTH_PER_ADDRESS {
            return false;
        }
        *n += 1;
        g.2 += 1;
        true
    }

    /// The only peer data may go to: the SFU's exact address (IP and port).
    fn peer_allowed(&self, peer: SocketAddr) -> bool {
        peer == self.sfu
    }

    /// Does the credential's session still live? Asked here at most every ALIVE_TTL per
    /// credential; on the packet threads (`wait` false) a busy database is not waited for
    /// (the last answer, or yes, stands until the sweep asks again).
    fn credential_alive(&self, username: &str, wait: bool) -> bool {
        let Some(check) = &self.alive else { return true };
        let Some(user) = user_of(username).parse::<i64>().ok() else { return false };
        let session = session_of(username);
        let id = format!("{user}:{}", session.map(|s| s.to_string()).unwrap_or_default());
        let now = Instant::now();
        let last = self.alive_cache.lock().unwrap().get(&id).copied();
        if let Some((at, ok)) = last {
            if now.duration_since(at) < ALIVE_TTL || (!ok && !wait) {
                return ok;
            }
        }
        match check(user, session, wait) {
            Some(ok) => {
                let mut cache = self.alive_cache.lock().unwrap();
                if cache.len() > 20_000 {
                    cache.retain(|_, (at, _)| now.duration_since(*at) < ALIVE_TTL);
                }
                cache.insert(id, (now, ok));
                ok
            }
            None => last.is_none_or(|(_, ok)| ok),
        }
    }

    /// Removes the allocations whose credentials' session ended (revoked, logged out,
    /// account suspended or deleted).
    fn sweep_revoked(&self) {
        let names: Vec<String> = {
            let allocs = self.allocs.lock().unwrap();
            let mut v: Vec<String> = allocs.values().map(|a| a.username.clone()).collect();
            v.sort();
            v.dedup();
            v
        };
        let gone: Vec<String> = names.into_iter().filter(|u| !self.credential_alive(u, true)).collect();
        if !gone.is_empty() {
            self.allocs.lock().unwrap().retain(|_, a| !gone.contains(&a.username));
        }
    }

    fn user_key(&self, username: &str) -> Option<[u8; 16]> {
        let expiry: i64 = username.split(':').next()?.parse().ok()?;
        if expiry < crate::util::now_ms() / 1000 {
            return None;
        }
        Some(long_term_key(username, &password_for(&self.secret, username)))
    }

    /// One packet from a client: STUN/TURN message or ChannelData.
    fn handle(self: &Arc<Self>, via: Via, data: &[u8]) {
        if data.len() >= 4 && (0x40..0x80).contains(&data[0]) {
            self.channel_data(via, data);
            return;
        }
        let Some(m) = Msg::parse(data) else { return };
        let from = match via {
            Via::Udp(a) | Via::Tcp(a) => a,
        };
        if m.class == INDICATION && m.method == SEND {
            self.send_indication(via, &m);
            return;
        }
        if m.class != REQUEST {
            return;
        }
        if m.method == BINDING {
            if !self.unauth_reply_ok(via) {
                return;
            }
            let mut b = Builder::new(BINDING, SUCCESS, &m.tid);
            b.xor_addr(A_XOR_MAPPED, from);
            self.send(via, &b.finish(None));
            return;
        }
        // Everything else needs the long-term credentials.
        let username = m.text(A_USERNAME);
        let key = username.as_deref().and_then(|u| self.user_key(u));
        let authed = match (&key, m.attr(A_INTEGRITY), m.text(A_NONCE)) {
            (Some(k), Some(_), Some(n)) if n == self.nonce => integrity_ok(data, &m, k),
            _ => false,
        };
        if !authed {
            if !self.unauth_reply_ok(via) {
                return;
            }
            let mut b = Builder::new(m.method, ERROR, &m.tid);
            b.error(401, "Unauthorized").attr(A_REALM, REALM.as_bytes()).attr(A_NONCE, self.nonce.as_bytes());
            self.send(via, &b.finish(None));
            return;
        }
        let key = key.unwrap();
        let username = username.unwrap();
        // The credentials are good but their session ended: no more relaying for them.
        if !self.credential_alive(&username, false) {
            self.allocs.lock().unwrap().remove(&via);
            return self.reply_error(via, &m, 403, "Forbidden", &key);
        }
        match m.method {
            ALLOCATE => self.allocate(via, &m, key, username),
            REFRESH => {
                let want = m.attr(A_LIFETIME).filter(|v| v.len() == 4).map(|v| u32::from_be_bytes([v[0], v[1], v[2], v[3]])).unwrap_or(DEFAULT_LIFETIME);
                let mut allocs = self.allocs.lock().unwrap();
                let Some(a) = allocs.get_mut(&via) else {
                    drop(allocs);
                    return self.reply_error(via, &m, 437, "Allocation Mismatch", &key);
                };
                let life = want.min(MAX_LIFETIME);
                if life == 0 {
                    allocs.remove(&via);
                } else {
                    a.expires = Instant::now() + Duration::from_secs(life as u64);
                }
                drop(allocs);
                let mut b = Builder::new(REFRESH, SUCCESS, &m.tid);
                b.attr(A_LIFETIME, &life.to_be_bytes());
                self.send(via, &b.finish(Some(&key)));
            }
            CREATE_PERMISSION => {
                let peers: Vec<SocketAddr> = m.attrs.iter().filter(|a| a.0 == A_PEER).filter_map(|a| decode_xor_addr(&a.1, &m.tid)).collect();
                // Permissions are per IP (RFC 5766 §9); sending is still limited to the SFU's port.
                if peers.is_empty() || !peers.iter().all(|p| p.ip() == self.sfu.ip()) {
                    return self.reply_error(via, &m, 403, "Forbidden", &key);
                }
                let mut allocs = self.allocs.lock().unwrap();
                let Some(a) = allocs.get_mut(&via) else {
                    drop(allocs);
                    return self.reply_error(via, &m, 437, "Allocation Mismatch", &key);
                };
                for p in peers {
                    a.permissions.insert(p.ip(), Instant::now() + Duration::from_secs(300));
                }
                drop(allocs);
                self.send(via, &Builder::new(CREATE_PERMISSION, SUCCESS, &m.tid).finish(Some(&key)));
            }
            CHANNEL_BIND => {
                let ch = m.attr(A_CHANNEL).filter(|v| v.len() >= 2).map(|v| u16::from_be_bytes([v[0], v[1]]));
                let peer = m.attr(A_PEER).and_then(|v| decode_xor_addr(v, &m.tid));
                let (Some(ch), Some(peer)) = (ch, peer) else {
                    return self.reply_error(via, &m, 400, "Bad Request", &key);
                };
                if !(0x4000..=0x7FFF).contains(&ch) || !self.peer_allowed(peer) {
                    return self.reply_error(via, &m, 403, "Forbidden", &key);
                }
                let mut allocs = self.allocs.lock().unwrap();
                let Some(a) = allocs.get_mut(&via) else {
                    drop(allocs);
                    return self.reply_error(via, &m, 437, "Allocation Mismatch", &key);
                };
                a.channels.retain(|c, p| *c != ch && *p != peer);
                a.channels.insert(ch, peer);
                a.permissions.insert(peer.ip(), Instant::now() + Duration::from_secs(300));
                drop(allocs);
                self.send(via, &Builder::new(CHANNEL_BIND, SUCCESS, &m.tid).finish(Some(&key)));
            }
            _ => self.reply_error(via, &m, 400, "Bad Request", &key),
        }
    }

    fn reply_error(&self, via: Via, m: &Msg, code: u16, reason: &str, key: &[u8]) {
        let mut b = Builder::new(m.method, ERROR, &m.tid);
        b.error(code, reason);
        self.send(via, &b.finish(Some(key)));
    }

    fn allocate(self: &Arc<Self>, via: Via, m: &Msg, key: [u8; 16], username: String) {
        let from = match via {
            Via::Udp(a) | Via::Tcp(a) => a,
        };
        if m.attr(A_TRANSPORT).is_none_or(|v| v.first() != Some(&17)) {
            return self.reply_error(via, m, 442, "Unsupported Transport Protocol", &key);
        }
        let mut allocs = self.allocs.lock().unwrap();
        if let Some(a) = allocs.get(&via) {
            // A retransmitted Allocate gets the same answer; a new one is a mismatch.
            if a.username == username {
                let relayed = a.relayed;
                drop(allocs);
                let mut b = Builder::new(ALLOCATE, SUCCESS, &m.tid);
                b.xor_addr(A_RELAYED, relayed).xor_addr(A_XOR_MAPPED, from).attr(A_LIFETIME, &DEFAULT_LIFETIME.to_be_bytes());
                self.send(via, &b.finish(Some(&key)));
                return;
            }
            drop(allocs);
            return self.reply_error(via, m, 437, "Allocation Mismatch", &key);
        }
        // Per user (the id in the credentials) and per address, then in all: one member's
        // credentials cannot take every relay.
        let user = user_of(&username);
        let addr = crate::util::addr_net(from.ip());
        let (mut mine, mut here) = (0, 0);
        for (v, a) in allocs.iter() {
            if user_of(&a.username) == user {
                mine += 1;
            }
            if crate::util::addr_net(via_addr(*v).ip()) == addr {
                here += 1;
            }
        }
        if allocs.len() >= MAX_ALLOCATIONS || mine >= MAX_PER_USER || here >= MAX_PER_ADDRESS {
            drop(allocs);
            return self.reply_error(via, m, 486, "Allocation Quota Reached", &key);
        }
        let bind_ip: IpAddr = if self.public_ip.is_loopback() { self.public_ip } else { IpAddr::from([0, 0, 0, 0]) };
        let (Some(rt), Ok(sock)) = (self.rt.clone(), UdpSocket::bind(SocketAddr::new(bind_ip, 0))) else {
            drop(allocs);
            return self.reply_error(via, m, 508, "Insufficient Capacity", &key);
        };
        let Ok(recv) = sock.try_clone().and_then(|r| r.set_nonblocking(true).map(|_| r)) else {
            drop(allocs);
            return self.reply_error(via, m, 508, "Insufficient Capacity", &key);
        };
        let port = sock.local_addr().map(|a| a.port()).unwrap_or(0);
        let relayed = SocketAddr::new(self.public_ip, port);
        let relay = Arc::new(sock);
        allocs.insert(
            via,
            Allocation {
                relay: relay.clone(),
                relayed,
                username,
                expires: Instant::now() + Duration::from_secs(DEFAULT_LIFETIME as u64),
                permissions: HashMap::new(),
                channels: HashMap::new(),
            },
        );
        drop(allocs);
        // Packets from the peer back to the client: a task on the runtime, not a thread.
        let t = self.clone();
        rt.spawn(async move {
            if let Ok(s) = tokio::net::UdpSocket::from_std(recv) {
                t.relay_loop(via, relay, s).await;
            }
        });
        let mut b = Builder::new(ALLOCATE, SUCCESS, &m.tid);
        b.xor_addr(A_RELAYED, relayed)
            .xor_addr(A_XOR_MAPPED, from)
            .attr(A_LIFETIME, &DEFAULT_LIFETIME.to_be_bytes())
            .attr(A_SOFTWARE, b"magnupd");
        self.send(via, &b.finish(Some(&key)));
    }

    async fn relay_loop(self: Arc<Self>, via: Via, sock: Arc<UdpSocket>, recv: tokio::net::UdpSocket) {
        let mut buf = vec![0u8; 2048];
        loop {
            let alive = self.allocs.lock().unwrap().get(&via).is_some_and(|a| Arc::ptr_eq(&a.relay, &sock));
            if !alive {
                return;
            }
            let Ok(Ok((n, peer))) = tokio::time::timeout(Duration::from_secs(5), recv.recv_from(&mut buf)).await else { continue };
            let out = {
                let allocs = self.allocs.lock().unwrap();
                let Some(a) = allocs.get(&via) else { return };
                if a.permissions.get(&peer.ip()).is_none_or(|t| *t < Instant::now()) {
                    continue;
                }
                match a.channels.iter().find(|(_, p)| **p == peer) {
                    Some((ch, _)) => {
                        let mut v = Vec::with_capacity(n + 8);
                        v.extend_from_slice(&ch.to_be_bytes());
                        v.extend_from_slice(&(n as u16).to_be_bytes());
                        v.extend_from_slice(&buf[..n]);
                        if matches!(via, Via::Tcp(_)) {
                            while !v.len().is_multiple_of(4) {
                                v.push(0);
                            }
                        }
                        v
                    }
                    None => {
                        let tid: [u8; 12] = std::array::from_fn(|_| rand::random());
                        let mut b = Builder::new(DATA, INDICATION, &tid);
                        b.xor_addr(A_PEER, peer).attr(A_DATA, &buf[..n]);
                        b.buf
                    }
                }
            };
            self.send(via, &out);
        }
    }

    fn send_indication(&self, via: Via, m: &Msg) {
        let (Some(peer), Some(data)) = (m.attr(A_PEER).and_then(|v| decode_xor_addr(v, &m.tid)), m.attr(A_DATA)) else { return };
        let allocs = self.allocs.lock().unwrap();
        let Some(a) = allocs.get(&via) else { return };
        if self.peer_allowed(peer) && a.permissions.get(&peer.ip()).is_some_and(|t| *t > Instant::now()) {
            let _ = a.relay.send_to(data, peer);
        }
    }

    fn channel_data(&self, via: Via, data: &[u8]) {
        let ch = u16::from_be_bytes([data[0], data[1]]);
        let len = u16::from_be_bytes([data[2], data[3]]) as usize;
        if data.len() < 4 + len {
            return;
        }
        let allocs = self.allocs.lock().unwrap();
        let Some(a) = allocs.get(&via) else { return };
        if let Some(peer) = a.channels.get(&ch) {
            let _ = a.relay.send_to(&data[4..4 + len], *peer);
        }
    }
}

fn via_addr(v: Via) -> SocketAddr {
    match v {
        Via::Udp(a) | Via::Tcp(a) => a,
    }
}

/// The user id in a credential username (`EXPIRY:USER_ID[:SESSION_ID]`).
fn user_of(username: &str) -> &str {
    username.split(':').nth(1).unwrap_or(username)
}

/// The login session in a credential username (none in credentials made before 4.1).
fn session_of(username: &str) -> Option<i64> {
    username.split(':').nth(2).and_then(|s| s.parse().ok())
}

fn udp_loop(t: Arc<Turn>) {
    let mut buf = vec![0u8; 2048];
    loop {
        match t.udp.recv_from(&mut buf) {
            Ok((n, from)) => t.handle(Via::Udp(from), &buf[..n]),
            Err(_) => std::thread::sleep(Duration::from_millis(5)),
        }
    }
}

async fn tcp_accept(t: Arc<Turn>, listener: tokio::net::TcpListener) {
    loop {
        let (stream, peer) = match listener.accept().await {
            Ok(x) => x,
            Err(_) => {
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let _ = stream.set_nodelay(true);
        serve_stream(&t, stream, peer);
    }
}

/// One TURN client over a byte stream: plain TCP, or TLS (4.2).
fn serve_stream<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static>(t: &Arc<Turn>, stream: S, peer: SocketAddr) {
    if TCP_CONNS.load(Ordering::Relaxed) >= MAX_ALLOCATIONS * 2 {
        return;
    }
    let Some(slot) = t.tcp_per.take(peer.ip(), TCP_PER_ADDRESS) else { return };
    let (rd, wr) = tokio::io::split(stream);
    let dead = Arc::new(tokio::sync::Notify::new());
    t.tcp.lock().unwrap().insert(peer, crate::voice::tcp_writer(wr, dead.clone()));
    TCP_CONNS.fetch_add(1, Ordering::Relaxed);
    let t2 = t.clone();
    tokio::spawn(async move {
        tcp_conn(&t2, rd, peer, &dead).await;
        t2.tcp.lock().unwrap().remove(&peer);
        t2.allocs.lock().unwrap().remove(&Via::Tcp(peer));
        TCP_CONNS.fetch_sub(1, Ordering::Relaxed);
        drop(slot);
    });
}

/// One frame of TURN over TCP: a STUN message or a ChannelData frame (padded).
async fn read_turn_frame<R: tokio::io::AsyncRead + Unpin>(rd: &mut R) -> Option<Vec<u8>> {
    use tokio::io::AsyncReadExt;
    let mut head = [0u8; 4];
    rd.read_exact(&mut head).await.ok()?;
    let total = if (0x40..0x80).contains(&head[0]) {
        let len = u16::from_be_bytes([head[2], head[3]]) as usize;
        4 + len.div_ceil(4) * 4
    } else if head[0] & 0xC0 == 0 {
        20 + u16::from_be_bytes([head[2], head[3]]) as usize
    } else {
        return None;
    };
    if total > 4096 {
        return None;
    }
    let mut frame = vec![0u8; total];
    frame[..4].copy_from_slice(&head);
    rd.read_exact(&mut frame[4..]).await.ok()?;
    Some(frame)
}

/// TURN over TCP: STUN messages and ChannelData frames back to back (RFC 5766 §11.5).
async fn tcp_conn<R: tokio::io::AsyncRead + Unpin>(t: &Arc<Turn>, mut rd: R, peer: SocketAddr, dead: &tokio::sync::Notify) {
    // Until it holds an allocation the connection has TCP_FIRST_ALLOCATION in all; after
    // that a frame must come at least every TCP_IDLE.
    let deadline = Instant::now() + TCP_FIRST_ALLOCATION;
    let mut settled = false;
    loop {
        if !settled && t.allocs.lock().unwrap().contains_key(&Via::Tcp(peer)) {
            settled = true;
        }
        let limit = if settled { TCP_IDLE } else { deadline.saturating_duration_since(Instant::now()) };
        if limit.is_zero() {
            return;
        }
        let frame = tokio::select! {
            r = tokio::time::timeout(limit, read_turn_frame(&mut rd)) => match r {
                Ok(Some(f)) => f,
                _ => return,
            },
            _ = dead.notified() => return,
        };
        t.handle(Via::Tcp(peer), &frame);
    }
}

// ------------------------------------------------------------------ TURN over TLS (4.2)
//
// Some networks (offices, hotels, some mobile carriers) let through nothing but HTTPS on
// port 443. libwebrtc and browsers then still reach a `turns:` server there (RFC 5766 over
// TLS), which relays to the SFU. Two ways (docs/GORUSMELER-4-2.md):
//
// * magnupd holds port 443 itself (`tls.mode = "auto"`): the HTTPS listener looks at the
//   first byte the client sends after the TLS handshake. A TURN message starts with 0x00
//   or 0x01 (STUN), HTTP with a letter: TURN connections go to the TURN server, the rest
//   to the web server ([`SniffAcceptor`]).
// * behind a proxy that holds 443 (`tls.mode = "proxy"`): `voice.turn_tls_port` opens a
//   TLS listener of its own with the certificate files `voice.turn_tls_cert` /
//   `voice.turn_tls_key` (PEM; read again when they change).

/// A stream with bytes already read from it put back in front.
pub struct Prefixed<S> {
    head: Vec<u8>,
    inner: S,
}

impl<S: tokio::io::AsyncRead + Unpin> tokio::io::AsyncRead for Prefixed<S> {
    fn poll_read(mut self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>, buf: &mut tokio::io::ReadBuf<'_>) -> std::task::Poll<std::io::Result<()>> {
        if !self.head.is_empty() {
            let n = self.head.len().min(buf.remaining());
            buf.put_slice(&self.head[..n]);
            self.head.drain(..n);
            return std::task::Poll::Ready(Ok(()));
        }
        std::pin::Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl<S: tokio::io::AsyncWrite + Unpin> tokio::io::AsyncWrite for Prefixed<S> {
    fn poll_write(mut self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>, buf: &[u8]) -> std::task::Poll<std::io::Result<usize>> {
        std::pin::Pin::new(&mut self.inner).poll_write(cx, buf)
    }
    fn poll_flush(mut self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.inner).poll_flush(cx)
    }
    fn poll_shutdown(mut self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.inner).poll_shutdown(cx)
    }
    fn poll_write_vectored(mut self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>, bufs: &[std::io::IoSlice<'_>]) -> std::task::Poll<std::io::Result<usize>> {
        std::pin::Pin::new(&mut self.inner).poll_write_vectored(cx, bufs)
    }
    fn is_write_vectored(&self) -> bool {
        self.inner.is_write_vectored()
    }
}

/// Is this the first byte of a TURN (STUN) message? STUN's two top bits are zero and its
/// message types are below 0x0200; HTTP starts with a letter, an HTTP/2 preface with "P".
fn is_turn_start(b: u8) -> bool {
    b < 0x02
}

/// Reads the first byte after the TLS handshake and decides: TURN goes to the TURN server
/// (and the web server gets an error, so it lets the connection go), anything else to the
/// web server with that byte put back.
async fn sniff<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static>(app: &std::sync::Weak<App>, tls: S, peer: Option<SocketAddr>) -> std::io::Result<Prefixed<S>> {
    let turn = app.upgrade().and_then(|a| a.turn.lock().unwrap().clone());
    sniff_to(turn, tls, peer).await
}

async fn sniff_to<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static>(turn: Option<Arc<Turn>>, mut tls: S, peer: Option<SocketAddr>) -> std::io::Result<Prefixed<S>> {
    use tokio::io::AsyncReadExt;
    let mut first = [0u8; 1];
    let n = match tokio::time::timeout(Duration::from_secs(15), tls.read(&mut first)).await {
        Ok(r) => r?,
        Err(_) => return Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "nothing sent")),
    };
    if n == 1 && is_turn_start(first[0]) {
        if let (Some(t), Some(peer)) = (turn, peer) {
            serve_stream(&t, Prefixed { head: vec![first[0]], inner: tls }, peer);
        }
        return Err(std::io::Error::other("TURN over TLS"));
    }
    Ok(Prefixed { head: first[..n].to_vec(), inner: tls })
}

/// The HTTPS listener's acceptor with TURN over TLS on the same port (see above).
#[derive(Clone)]
pub struct SniffAcceptor<A> {
    inner: A,
    app: std::sync::Weak<App>,
}

impl<A> SniffAcceptor<A> {
    pub fn new(inner: A, app: &Arc<App>) -> Self {
        SniffAcceptor { inner, app: Arc::downgrade(app) }
    }
}

impl<A, Svc> axum_server::accept::Accept<tokio::net::TcpStream, Svc> for SniffAcceptor<A>
where
    A: axum_server::accept::Accept<tokio::net::TcpStream, Svc>,
    A::Stream: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send + 'static,
    A::Service: Send + 'static,
    A::Future: Send + 'static,
{
    type Stream = Prefixed<A::Stream>;
    type Service = A::Service;
    type Future = std::pin::Pin<Box<dyn std::future::Future<Output = std::io::Result<(Self::Stream, Self::Service)>> + Send>>;

    fn accept(&self, stream: tokio::net::TcpStream, service: Svc) -> Self::Future {
        let peer = stream.peer_addr().ok();
        let inner = self.inner.accept(stream, service);
        let app = self.app.clone();
        Box::pin(async move {
            let (tls, svc) = inner.await?;
            let s = sniff(&app, tls, peer).await?;
            Ok((s, svc))
        })
    }
}

/// The certificate of the TURN-over-TLS listener, read from PEM files and read again when
/// a file changes (a proxy renews its certificates every few weeks).
#[derive(Debug)]
struct FileCert {
    cert: PathBuf,
    key: PathBuf,
    loaded: Mutex<(Option<std::time::SystemTime>, Option<Arc<rustls::sign::CertifiedKey>>, Instant)>,
}

use std::path::PathBuf;

impl FileCert {
    fn load(&self) -> Result<Arc<rustls::sign::CertifiedKey>, String> {
        use rustls::pki_types::pem::PemObject;
        use rustls::pki_types::{CertificateDer, PrivateKeyDer};
        let certs: Vec<CertificateDer<'static>> = CertificateDer::pem_file_iter(&self.cert)
            .map_err(|e| format!("{}: {e}", self.cert.display()))?
            .collect::<Result<_, _>>()
            .map_err(|e| format!("{}: {e}", self.cert.display()))?;
        if certs.is_empty() {
            return Err(format!("{}: sertifika yok", self.cert.display()));
        }
        let key = PrivateKeyDer::from_pem_file(&self.key).map_err(|e| format!("{}: {e}", self.key.display()))?;
        let signer = rustls::crypto::ring::sign::any_supported_type(&key).map_err(|e| format!("{}: {e}", self.key.display()))?;
        Ok(Arc::new(rustls::sign::CertifiedKey::new(certs, signer)))
    }

    fn current(&self) -> Option<Arc<rustls::sign::CertifiedKey>> {
        let mut g = self.loaded.lock().unwrap();
        // Checked at most every 30 s.
        if g.1.is_some() && g.2.elapsed() < Duration::from_secs(30) {
            return g.1.clone();
        }
        g.2 = Instant::now();
        let mtime = std::fs::metadata(&self.cert).and_then(|m| m.modified()).ok();
        if g.1.is_none() || mtime != g.0 {
            match self.load() {
                Ok(k) => {
                    g.0 = mtime;
                    g.1 = Some(k);
                }
                Err(e) => tracing::warn!("TURN-TLS: {e}"),
            }
        }
        g.1.clone()
    }
}

impl rustls::server::ResolvesServerCert for FileCert {
    fn resolve(&self, _hello: rustls::server::ClientHello<'_>) -> Option<Arc<rustls::sign::CertifiedKey>> {
        self.current()
    }
}

/// `voice.turn_tls_port`: a TLS listener of its own for TURN (behind a proxy that holds
/// 443, on another address or port).
pub fn start_tls(app: &Arc<App>) {
    let cfg = app.voice_cfg();
    let port = cfg.turn_tls_port;
    if port == 0 {
        return;
    }
    let Some(turn) = app.turn.lock().unwrap().clone() else {
        tracing::warn!("TURN-TLS: TURN kapalı (voice.turn_port = 0)");
        return;
    };
    if cfg.turn_tls_cert.is_empty() || cfg.turn_tls_key.is_empty() {
        tracing::warn!("TURN-TLS: voice.turn_tls_cert ve voice.turn_tls_key gerekli");
        return;
    }
    let certs = Arc::new(FileCert { cert: PathBuf::from(&cfg.turn_tls_cert), key: PathBuf::from(&cfg.turn_tls_key), loaded: Mutex::new((None, None, Instant::now())) });
    if let Err(e) = certs.load() {
        tracing::warn!("TURN-TLS: {e}");
        return;
    }
    // ring, as everywhere else in magnupd (rustls-acme, reqwest). Its key exchange has no
    // post-quantum group, which rustls marks as deprecated; TURN carries media that SRTP
    // already encrypts end to end between app and server.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let Ok(provider) = rustls::ServerConfig::builder_with_provider(provider).with_safe_default_protocol_versions() else { return };
    let tls = Arc::new(provider.with_no_client_auth().with_cert_resolver(certs));
    let acceptor = tokio_rustls::TlsAcceptor::from(tls);
    let Some(rt) = turn.rt.clone() else { return };
    let bind_ip: IpAddr = if turn.sfu.ip().is_loopback() { turn.sfu.ip() } else { IpAddr::from([0, 0, 0, 0]) };
    let listener = match TcpListener::bind(SocketAddr::new(bind_ip, port)) {
        Ok(l) => l,
        Err(e) => {
            tracing::warn!("TURN-TLS: {port} açılamadı: {e}");
            return;
        }
    };
    let _g = rt.enter();
    let Ok(listener) = listener.set_nonblocking(true).and_then(|_| tokio::net::TcpListener::from_std(listener)) else { return };
    *app.turn_tls_port.lock().unwrap() = Some(port);
    tracing::info!("TURN-TLS: {port}");
    rt.spawn(async move {
        loop {
            let (stream, peer) = match listener.accept().await {
                Ok(x) => x,
                Err(_) => {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                }
            };
            let _ = stream.set_nodelay(true);
            let (acceptor, turn) = (acceptor.clone(), turn.clone());
            tokio::spawn(async move {
                if let Ok(Ok(tls)) = tokio::time::timeout(Duration::from_secs(10), acceptor.accept(stream)).await {
                    serve_stream(&turn, tls, peer);
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xor_addresses_round_trip() {
        let tid = [7u8; 12];
        for a in ["203.0.113.10:50000", "[2001:db8::1]:3478"] {
            let a: SocketAddr = a.parse().unwrap();
            assert_eq!(decode_xor_addr(&encode_xor_addr(a, &tid), &tid), Some(a));
        }
    }

    #[test]
    fn messages_round_trip_with_integrity() {
        let tid = [1u8; 12];
        let key = long_term_key("1:2", "pw");
        let mut b = Builder::new(ALLOCATE, SUCCESS, &tid);
        b.attr(A_LIFETIME, &600u32.to_be_bytes());
        let raw = b.finish(Some(&key));
        let m = Msg::parse(&raw).unwrap();
        assert_eq!((m.method, m.class), (ALLOCATE, SUCCESS));
        assert!(integrity_ok(&raw, &m, &key));
        assert!(!integrity_ok(&raw, &m, &long_term_key("1:2", "other")));
    }

    #[test]
    fn relays_only_to_the_sfu() {
        let sfu: SocketAddr = "203.0.113.10:50000".parse().unwrap();
        let t = Turn {
            secret: "s".into(),
            sfu,
            public_ip: sfu.ip(),
            udp: Arc::new(UdpSocket::bind("127.0.0.1:0").unwrap()),
            tcp: Mutex::new(HashMap::new()),
            allocs: Mutex::new(HashMap::new()),
            unauth: Mutex::new((Instant::now(), HashMap::new(), 0)),
            tcp_per: Arc::default(),
            nonce: "n".into(),
            rt: None,
            alive: None,
            alive_cache: Mutex::new(HashMap::new()),
        };
        assert!(t.peer_allowed(sfu));
        assert!(!t.peer_allowed("203.0.113.10:53".parse().unwrap()));
        assert!(!t.peer_allowed("8.8.8.8:50000".parse().unwrap()));
        // Expired or forged credentials give no key.
        assert!(t.user_key("100:5").is_none());
        let (u, _) = credentials("s", 5, Some(9), crate::util::now_ms() / 1000);
        assert!(t.user_key(&u).is_some());
    }

    #[test]
    fn credentials_check_out() {
        let (u, p) = credentials("gizli", 42, Some(7), 1000);
        assert!(u.ends_with(":42:7"));
        assert_eq!((user_of(&u), session_of(&u)), ("42", Some(7)));
        assert_eq!(p, password_for("gizli", &u));
    }

    fn test_turn() -> Arc<Turn> {
        let sfu: SocketAddr = "127.0.0.1:50000".parse().unwrap();
        Arc::new(Turn {
            secret: "s".into(),
            sfu,
            public_ip: sfu.ip(),
            udp: Arc::new(UdpSocket::bind("127.0.0.1:0").unwrap()),
            tcp: Mutex::new(HashMap::new()),
            allocs: Mutex::new(HashMap::new()),
            unauth: Mutex::new((Instant::now(), HashMap::new(), 0)),
            tcp_per: Arc::default(),
            nonce: "n".into(),
            rt: None,
            alive: None,
            alive_cache: Mutex::new(HashMap::new()),
        })
    }

    /// One user's credentials hold at most MAX_PER_USER allocations, whatever the number of
    /// source ports they come from.
    #[test]
    fn allocations_are_capped_per_user() {
        let t = test_turn();
        let (user, _) = credentials("s", 5, Some(1), crate::util::now_ms() / 1000);
        let relay = Arc::new(UdpSocket::bind("127.0.0.1:0").unwrap());
        {
            let mut a = t.allocs.lock().unwrap();
            for port in 0..MAX_PER_USER as u16 {
                a.insert(
                    Via::Udp(SocketAddr::new([198, 51, 100, port as u8].into(), 4000)),
                    Allocation { relay: relay.clone(), relayed: relay.local_addr().unwrap(), username: user.clone(), expires: Instant::now() + Duration::from_secs(60), permissions: HashMap::new(), channels: HashMap::new() },
                );
            }
        }
        let client = UdpSocket::bind("127.0.0.1:0").unwrap();
        client.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let tid = [3u8; 12];
        let mut b = Builder::new(ALLOCATE, REQUEST, &tid);
        b.attr(A_TRANSPORT, &[17, 0, 0, 0]);
        let raw = b.finish(None);
        let m = Msg::parse(&raw).unwrap();
        let key = t.user_key(&user).unwrap();
        t.allocate(Via::Udp(client.local_addr().unwrap()), &m, key, user.clone());
        let mut buf = [0u8; 512];
        let n = client.recv(&mut buf).unwrap();
        let r = Msg::parse(&buf[..n]).unwrap();
        assert_eq!(r.class, ERROR);
        let e = r.attr(A_ERROR).unwrap();
        assert_eq!(u16::from(e[2]) * 100 + u16::from(e[3]), 486);
        assert_eq!(t.allocs.lock().unwrap().len(), MAX_PER_USER);
    }

    /// Unauthenticated UDP requests get a bounded number of answers per address.
    #[test]
    fn unauthenticated_replies_are_budgeted() {
        let t = test_turn();
        let a = Via::Udp("203.0.113.5:1000".parse().unwrap());
        let same64 = Via::Udp("[2001:db8:1:2::1]:1000".parse().unwrap());
        let other64 = Via::Udp("[2001:db8:1:2::ffff]:2000".parse().unwrap());
        for _ in 0..UNAUTH_PER_ADDRESS {
            assert!(t.unauth_reply_ok(a));
            assert!(t.unauth_reply_ok(same64));
        }
        assert!(!t.unauth_reply_ok(a));
        assert!(!t.unauth_reply_ok(other64), "an IPv6 /64 counts as one address");
        assert!(t.unauth_reply_ok(Via::Tcp("203.0.113.5:1000".parse().unwrap())));
        assert_eq!(user_of("1700000000:42"), "42");
    }

    /// 4.1: credentials whose login session ended stop working: their requests are
    /// refused and the sweep removes their allocations.
    #[test]
    fn ended_sessions_lose_their_relays() {
        use std::sync::atomic::AtomicBool;
        let t = test_turn();
        let live = Arc::new(AtomicBool::new(true));
        let l2 = live.clone();
        let t = Arc::new(Turn {
            alive: Some(Arc::new(move |user, session, _| Some(user == 5 && session == Some(1) && l2.load(Ordering::SeqCst)))),
            ..Arc::try_unwrap(t).ok().unwrap()
        });
        let (user, _) = credentials("s", 5, Some(1), crate::util::now_ms() / 1000);
        let (other, _) = credentials("s", 5, Some(2), crate::util::now_ms() / 1000);
        assert!(t.credential_alive(&user, false));
        assert!(!t.credential_alive(&other, false), "another (ended) session of the same user");
        let relay = Arc::new(UdpSocket::bind("127.0.0.1:0").unwrap());
        let via = Via::Udp("198.51.100.7:4000".parse().unwrap());
        t.allocs.lock().unwrap().insert(
            via,
            Allocation { relay: relay.clone(), relayed: relay.local_addr().unwrap(), username: user.clone(), expires: Instant::now() + Duration::from_secs(60), permissions: HashMap::new(), channels: HashMap::new() },
        );
        t.sweep_revoked();
        assert_eq!(t.allocs.lock().unwrap().len(), 1, "a live session keeps its relay");
        live.store(false, Ordering::SeqCst);
        // Within the cache time the old answer stands; the sweep asks again after it.
        t.alive_cache.lock().unwrap().values_mut().for_each(|(at, _)| *at -= ALIVE_TTL);
        t.sweep_revoked();
        assert!(t.allocs.lock().unwrap().is_empty(), "the ended session's relay is gone");
        assert!(!t.credential_alive(&user, false));
        // A request with the (still unexpired, correctly signed) credentials is refused.
        let client = UdpSocket::bind("127.0.0.1:0").unwrap();
        client.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let key = t.user_key(&user).unwrap();
        let tid = [4u8; 12];
        let mut b = Builder::new(ALLOCATE, REQUEST, &tid);
        b.attr(A_TRANSPORT, &[17, 0, 0, 0]).attr(A_USERNAME, user.as_bytes()).attr(A_REALM, REALM.as_bytes()).attr(A_NONCE, b"n");
        let raw = b.finish(Some(&key));
        t.handle(Via::Udp(client.local_addr().unwrap()), &raw);
        let mut buf = [0u8; 512];
        let n = client.recv(&mut buf).unwrap();
        let r = Msg::parse(&buf[..n]).unwrap();
        assert_eq!(r.class, ERROR);
        let e = r.attr(A_ERROR).unwrap();
        assert_eq!(u16::from(e[2]) * 100 + u16::from(e[3]), 403);
    }

    /// 4.1: TURN over TCP runs as tasks: a request over TCP is answered through the
    /// connection's writer task; one address holds at most TCP_PER_ADDRESS connections.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn tcp_connections_are_tasks_with_a_cap() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let t = test_turn();
        let t = Arc::new(Turn { rt: Some(tokio::runtime::Handle::current()), ..Arc::try_unwrap(t).ok().unwrap() });
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(tcp_accept(t.clone(), l));
        let mut c = tokio::net::TcpStream::connect(addr).await.unwrap();
        let tid = [5u8; 12];
        let mut b = Builder::new(ALLOCATE, REQUEST, &tid);
        b.attr(A_TRANSPORT, &[17, 0, 0, 0]);
        c.write_all(&b.finish(None)).await.unwrap();
        let mut head = [0u8; 20];
        tokio::time::timeout(Duration::from_secs(5), c.read_exact(&mut head)).await.unwrap().unwrap();
        let len = u16::from_be_bytes([head[2], head[3]]) as usize;
        let mut rest = vec![0u8; len];
        c.read_exact(&mut rest).await.unwrap();
        let mut raw = head.to_vec();
        raw.extend_from_slice(&rest);
        let r = Msg::parse(&raw).unwrap();
        assert_eq!(r.class, ERROR);
        let e = r.attr(A_ERROR).unwrap();
        assert_eq!(u16::from(e[2]) * 100 + u16::from(e[3]), 401, "unauthenticated: asked for credentials");
        let mut open = vec![c];
        for _ in 1..TCP_PER_ADDRESS {
            open.push(tokio::net::TcpStream::connect(addr).await.unwrap());
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
        let mut extra = tokio::net::TcpStream::connect(addr).await.unwrap();
        let mut buf = [0u8; 1];
        let n = tokio::time::timeout(Duration::from_secs(3), extra.read(&mut buf)).await.expect("closed at once");
        assert!(matches!(n, Ok(0) | Err(_)), "over the per-address cap");
        assert!(tokio::time::timeout(Duration::from_millis(300), open[1].read(&mut buf)).await.is_err(), "earlier ones stay open");
        drop(open);
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(t.tcp.lock().unwrap().is_empty(), "closed connections leave");
    }

    /// 4.2: on the shared HTTPS port, a TURN client (its first byte is STUN's) is served by
    /// the TURN server; an HTTP request goes on to the web server with nothing lost.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_https_port_tells_turn_from_http() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let t = test_turn();
        let t = Arc::new(Turn { rt: Some(tokio::runtime::Handle::current()), ..Arc::try_unwrap(t).ok().unwrap() });
        // TURN: an Allocate without credentials is answered 401 over the same stream.
        let (mut client, server) = tokio::io::duplex(4096);
        let tid = [6u8; 12];
        let mut b = Builder::new(ALLOCATE, REQUEST, &tid);
        b.attr(A_TRANSPORT, &[17, 0, 0, 0]);
        client.write_all(&b.finish(None)).await.unwrap();
        let peer: SocketAddr = "203.0.113.9:40000".parse().unwrap();
        assert!(sniff_to(Some(t.clone()), server, Some(peer)).await.is_err(), "not for the web server");
        let mut head = [0u8; 20];
        tokio::time::timeout(Duration::from_secs(5), client.read_exact(&mut head)).await.unwrap().unwrap();
        let len = u16::from_be_bytes([head[2], head[3]]) as usize;
        let mut raw = head.to_vec();
        let mut rest = vec![0u8; len];
        client.read_exact(&mut rest).await.unwrap();
        raw.extend_from_slice(&rest);
        let r = Msg::parse(&raw).unwrap();
        assert_eq!(r.class, ERROR);
        let e = r.attr(A_ERROR).unwrap();
        assert_eq!(u16::from(e[2]) * 100 + u16::from(e[3]), 401);
        // HTTP: the byte read to decide is given back.
        let (mut client, server) = tokio::io::duplex(4096);
        client.write_all(b"GET / HTTP/1.1\r\n\r\n").await.unwrap();
        let mut s = sniff_to(Some(t), server, Some(peer)).await.unwrap();
        let mut got = vec![0u8; 18];
        s.read_exact(&mut got).await.unwrap();
        assert_eq!(&got, b"GET / HTTP/1.1\r\n\r\n");
        assert!(is_turn_start(0x00) && is_turn_start(0x01) && !is_turn_start(b'G') && !is_turn_start(b'P') && !is_turn_start(0x16));
    }
}
