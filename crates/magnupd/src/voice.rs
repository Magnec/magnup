//! Voice and video rooms: a small WebRTC SFU built on str0m.
//!
//! * Each participant has one peer connection to the server. The client offers one
//!   audio line (its microphone) and, from 0.9, two video lines (camera and screen) that
//!   carry pictures only while they are switched on.
//! * When someone else's line appears, the server adds a send-only line of the same kind
//!   to every other participant's connection in the room and renegotiates with a
//!   `voice.offer` event. The client replies with `voice.answer`.
//! * Opus and VP8 packets are forwarded as they are; nothing is decoded or mixed. Video
//!   keyframe requests (PLI/FIR) travel back to the sender.
//! * Simulcast (1.3, karar 0043): a camera arrives in three qualities (rid l/m/h), a
//!   screen in two (l/h). For each viewer the server forwards one of them, chosen from
//!   the viewer's bandwidth estimate (TWCC, `str0m` BWE), the measured bitrate of each
//!   layer and the size the viewer shows the picture at (`voice.layers`). A switch waits
//!   for a keyframe of the new layer and keeps the RTP timestamps continuous. Audio comes
//!   first (4.0, karar 0053): when the estimate cannot carry even the lowest layers,
//!   pictures are paused for that viewer.
//! * All media uses one port: UDP, and TCP for networks that block UDP (ICE-TCP, RFC 6544
//!   with RFC 4571 framing). The server runs ICE-lite: it has a public address, so
//!   clients behind NAT reach it directly.
//! * One media thread (`magnupd-sfu`) owns every peer connection. It never waits on the
//!   database or on a socket: TCP packets go through a bounded queue per connection, and
//!   what the rest of the server must hear about (speaking, dead connections) goes to the
//!   `magnupd-voice-ev` thread (4.0).
//! * A participant whose WebSocket closes is kept for `voice.resume_seconds` (30 s) so a
//!   reconnecting app can take its place back with `voice.resume` (4.0).
//!
//! Lock order: never hold `rooms` while taking the database lock.

use crate::api::{ApiError, Conn, R};
use crate::hub::event;
use crate::{db, App};
use magnup_proto::code;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::net::{IpAddr, SocketAddr, TcpListener, UdpSocket};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use str0m::bwe::{Bitrate, BweKind};
use str0m::change::{SdpAnswer, SdpOffer, SdpPendingOffer};
use str0m::format::{Codec, CodecExtra, FormatParams};
use str0m::media::{Direction, Frequency, KeyframeRequestKind, MediaData, MediaKind, MediaTime, Mid, Rid};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc};
use crate::voice_diag::Diag;
use tokio::sync::oneshot;

#[path = "voice_guest.rs"]
pub mod guest;

/// Redundant audio (RED) is offered (`voice.red`, on by default); set once at start.
static RED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
/// How long a muted microphone's audio is still forwarded (its closing silence).
const MUTE_GRACE: Duration = Duration::from_millis(300);
/// The payload type the SFU gives RED (Chrome uses 63 too).
const RED_PT: u8 = 63;

/// One-to-one calls one person may start per minute (no ringing or push spam).
const CALLS_PER_MINUTE: usize = 5;

#[derive(Clone, Debug)]
struct Part {
    user: i64,
    username: String,
    conn: u64,
    gen: u64,
    muted: bool,
    speaking: bool,
    camera: bool,
    screen: bool,
    /// Stage rooms (karar 0039): on stage, and asking to speak.
    speaker: bool,
    hand: bool,
    /// Muted by a moderator: they cannot unmute themselves.
    forced: bool,
    /// When they joined (ms), for the voice time statistics (karar 0047).
    since: i64,
    /// The login session of the connection in the room: only it may `voice.resume`.
    session: Option<i64>,
    /// The client understands `voice.speaking` (4.0): speaking changes reach it only that way.
    speaking_events: bool,
    /// The connection closed: kept until the grace timer with this number runs out.
    detached: Option<u64>,
    /// The client queues signalling (`caps: ["queue"]`, 4.0): the server may send its
    /// offers before the connection is up.
    early: bool,
    /// How well its link works, as the server measures it (4.2): see [`Quality`].
    quality: Option<Quality>,
}

/// A participant's connection quality (4.2, PROTOCOL §10.4), from what the server measures
/// on its peer connection: round trip, packet loss both ways, and ICE.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Quality {
    Good,
    Medium,
    Poor,
}

impl Quality {
    fn as_str(self) -> &'static str {
        match self {
            Quality::Good => "good",
            Quality::Medium => "medium",
            Quality::Poor => "poor",
        }
    }

    /// From smoothed loss (0..1, the worse of the two directions) and round trip (ms).
    /// Opus stays clean up to a few per cent loss and conversation stays natural below
    /// about 300 ms round trip (ITU-T G.114: 150 ms one way).
    fn of(loss: f32, rtt_ms: f32) -> Quality {
        if loss >= 0.08 || rtt_ms >= 500.0 {
            Quality::Poor
        } else if loss >= 0.02 || rtt_ms >= 250.0 {
            Quality::Medium
        } else {
            Quality::Good
        }
    }
}

impl Part {
    fn to_json(&self) -> Value {
        let mut v = json!({"user": self.username, "muted": self.muted, "speaking": self.speaking, "camera": self.camera, "screen": self.screen,
            "speaker": self.speaker, "hand": self.hand, "forced": self.forced});
        if self.detached.is_some() {
            v["reconnecting"] = json!(true);
        }
        if let Some(q) = self.quality {
            v["quality"] = json!(q.as_str());
        }
        v
    }
}

struct Room {
    name: String,
    parts: Vec<Part>,
}

enum Cmd {
    Offer {
        muted: bool,
        user: i64,
        username: String,
        gen: u64,
        conn: u64,
        room: String,
        sdp: String,
        /// What each of the client's lines carries: mid -> "audio" | "camera" | "screen".
        labels: HashMap<String, String>,
        /// The client queues signalling (`caps: ["queue"]`): the server may offer its
        /// lines before the connection is up.
        early: bool,
        /// What the person may send here, checked on the lines that are actually opened
        /// (not only on the labels the client declares).
        allow: Allow,
        reply: oneshot::Sender<Result<String, String>>,
    },
    /// The right to send sound changed (stage speaker, server mute).
    Allow { user: i64, speak: bool },
    Answer { user: i64, sdp: String },
    Candidate { user: i64, candidate: String },
    Mute { user: i64, muted: bool },
    /// The largest quality a viewer wants of each picture: (sender, "camera"|"screen") ->
    /// 0 l, 1 m, 2 h, [`LAYER_OFF`].
    Layers { user: i64, caps: HashMap<(String, String), u8> },
    /// Leaves; with `gen`, only that stay (a newer join of the same person is kept).
    Leave { user: i64, gen: Option<u64> },
    /// The reply to `voice.offer` went out: server offers may follow it.
    Replied { user: i64 },
    /// The WebSocket closed (no server offers until it is back) or came back on `conn`.
    Detach { user: i64 },
    Resume { user: i64, conn: u64 },
    /// A packet from the UDP socket or one of the TCP connections.
    Packet { proto: Protocol, source: SocketAddr, data: Vec<u8> },
    /// `voice.diag` (4.2.3): the counters of the person's own connection and counts of the
    /// others in the room (None: no peer connection).
    Diag { user: i64, reply: oneshot::Sender<Option<Value>> },
}

/// What a participant may send in its room (4.1): pictures need VIDEO / SCREEN, and sound
/// (microphone or screen sound) needs SPEAK, no server mute and, on a stage, the speaker
/// role.
#[derive(Clone, Copy, Debug)]
struct Allow {
    speak: bool,
    video: bool,
    screen: bool,
}

/// What the media thread tells the rest of the server (handled on `magnupd-voice-ev`, so
/// the media thread never waits on the database or the room lock).
enum Note {
    Speaking { user: i64, gen: u64, on: bool },
    /// The participant's connection quality changed (4.2).
    Quality { user: i64, gen: u64, quality: Quality },
    /// The peer connection died (ICE gave up, never came up, an error).
    Dead { user: i64, gen: u64 },
}

/// `voice.layers` level "off": not forwarded, not counted in the budget.
const LAYER_OFF: u8 = 255;

pub struct Voice {
    enabled: bool,
    cfg: crate::config::VoiceConfig,
    rooms: Mutex<HashMap<String, Room>>,
    cmd: Mutex<Option<mpsc::Sender<Cmd>>>,
    /// The address announced to clients (public IP + media port).
    pub media_addr: Mutex<Option<SocketAddr>>,
    gen: AtomicU64,
    /// One-to-one calls, ringing or in progress.
    calls: Mutex<HashMap<u64, Call>>,
    call_seq: AtomicU64,
    /// Recent `call.start`s per caller (ms), for [`CALLS_PER_MINUTE`].
    call_starts: Mutex<HashMap<i64, Vec<i64>>>,
    /// Finished stays in rooms (user, room, start, end), written to `voice_sessions` by the
    /// minute job.
    ended: Mutex<Vec<(i64, String, i64, i64)>>,
    /// Counts for the measurement harness and the admin panel.
    pub stats: VoiceStats,
}

/// Running totals of the media thread (relaxed counters).
#[derive(Default)]
pub struct VoiceStats {
    /// Media frames forwarded to a viewer.
    pub forwarded: AtomicU64,
    /// TCP packets dropped because a client's queue was full.
    pub tcp_dropped: AtomicU64,
}

/// A one-to-one call. Its media goes through a private room named `call:ID`.
#[derive(Clone, Debug)]
struct Call {
    id: u64,
    caller: i64,
    callee: i64,
    caller_name: String,
    callee_name: String,
    video: bool,
    /// When the callee picked up (ms), None while ringing.
    answered: Option<i64>,
    /// The device (login session, and connection for one without a session) each side
    /// talks on (4.2.1): the caller's is the one that started the call, the callee's the
    /// one that answered. The person's other devices may not take the call's room over:
    /// a second device of the caller joined on `active` and pushed the first one out.
    caller_session: Option<i64>,
    caller_conn: u64,
    callee_session: Option<i64>,
    callee_conn: u64,
    /// Phones that were sent a call notification; they get `call_end` when it stops ringing.
    pushed: Vec<crate::api::push::Phone>,
    /// The callee is a visitor of a site, not an account (5.0): see [`guest`].
    guest: Option<guest::Guest>,
}

impl Voice {
    pub fn new(cfg: &crate::config::VoiceConfig) -> Voice {
        Voice {
            enabled: cfg.enabled,
            cfg: cfg.clone(),
            rooms: Mutex::new(HashMap::new()),
            cmd: Mutex::new(None),
            media_addr: Mutex::new(None),
            gen: AtomicU64::new(0),
            calls: Mutex::new(HashMap::new()),
            call_seq: AtomicU64::new(0),
            call_starts: Mutex::new(HashMap::new()),
            ended: Mutex::new(Vec::new()),
            stats: VoiceStats::default(),
        }
    }

    pub fn running(&self) -> bool {
        self.cmd.lock().unwrap().is_some()
    }

    fn send(&self, cmd: Cmd) -> bool {
        match self.cmd.lock().unwrap().as_ref() {
            Some(tx) => tx.send(cmd).is_ok(),
            None => false,
        }
    }

    fn room_of(&self, user: i64) -> Option<(String, Part)> {
        let rooms = self.rooms.lock().unwrap();
        rooms.values().find_map(|r| r.parts.iter().find(|p| p.user == user).map(|p| (r.name.clone(), p.clone())))
    }

    /// Removes a participant; returns the room name if they were in one.
    fn remove(&self, user: i64, only_gen: Option<u64>, only_conn: Option<u64>) -> Option<String> {
        let mut rooms = self.rooms.lock().unwrap();
        let mut found = None;
        let now = crate::util::now_ms();
        let mut ended = self.ended.lock().unwrap();
        for r in rooms.values_mut() {
            let before = r.parts.len();
            let name = r.name.clone();
            r.parts.retain(|p| {
                let gone = p.user == user && only_gen.is_none_or(|g| g == p.gen) && only_conn.is_none_or(|c| c == p.conn);
                if gone {
                    ended.push((p.user, name.clone(), p.since, now));
                }
                !gone
            });
            if r.parts.len() != before {
                found = Some(r.name.clone());
            }
        }
        rooms.retain(|_, r| !r.parts.is_empty());
        found
    }

    pub(crate) fn participants_json(&self, room: &str) -> Value {
        let rooms = self.rooms.lock().unwrap();
        let list: Vec<Value> = rooms.get(&room.to_lowercase()).map(|r| r.parts.iter().map(Part::to_json).collect()).unwrap_or_default();
        Value::Array(list)
    }

    fn update_part(&self, room: &str, user: i64, f: impl Fn(&mut Part)) {
        let mut rooms = self.rooms.lock().unwrap();
        if let Some(r) = rooms.get_mut(&room.to_lowercase()) {
            for part in r.parts.iter_mut().filter(|x| x.user == user) {
                f(part);
            }
        }
    }
}

/// Picks the address to announce: the configured one, or the address the system would
/// use to reach the internet (no packet is sent).
pub fn detect_ip(cfg: &crate::config::VoiceConfig) -> IpAddr {
    if let Ok(ip) = cfg.public_ip.parse::<IpAddr>() {
        return ip;
    }
    UdpSocket::bind("0.0.0.0:0")
        .and_then(|s| {
            s.connect("8.8.8.8:80")?;
            s.local_addr()
        })
        .map(|a| a.ip())
        .unwrap_or(IpAddr::from([127, 0, 0, 1]))
}

/// Open TCP media connections, by the client's address: each has its own writer task
/// behind a bounded queue (see [`tcp_writer`]).
type TcpOut = Arc<Mutex<HashMap<SocketAddr, tokio::sync::mpsc::Sender<Vec<u8>>>>>;

/// Packets waiting for one TCP connection. About 0.5 s of a busy room's audio and a
/// picture; beyond that the client cannot keep up and packets are dropped, as a congested
/// UDP path would (RTP copes, TCP head-of-line blocking would not).
const TCP_QUEUE: usize = 256;

/// A writer task for one TCP connection (4.1: a task on the runtime, not a thread), fed
/// through a bounded queue: whoever sends never waits on the socket. A write that does not
/// finish in 5 s closes the connection; `dead` then tells the reader to stop as well.
pub(crate) fn tcp_writer<W: tokio::io::AsyncWrite + Unpin + Send + 'static>(mut w: W, dead: Arc<tokio::sync::Notify>) -> tokio::sync::mpsc::Sender<Vec<u8>> {
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Vec<u8>>(TCP_QUEUE);
    tokio::spawn(async move {
        use tokio::io::AsyncWriteExt;
        while let Some(frame) = rx.recv().await {
            if !matches!(tokio::time::timeout(Duration::from_secs(5), w.write_all(&frame)).await, Ok(Ok(()))) {
                break;
            }
        }
        let _ = tokio::time::timeout(Duration::from_secs(1), w.shutdown()).await;
        dead.notify_one();
    });
    tx
}

/// Open connections per address (IPv6: one /64), released by dropping the guard.
#[derive(Default)]
pub(crate) struct PerAddress(Mutex<HashMap<IpAddr, usize>>);

pub(crate) struct AddressSlot {
    per: Arc<PerAddress>,
    addr: IpAddr,
}

impl PerAddress {
    /// A slot for `ip`, or None when its address already has `max`.
    pub(crate) fn take(self: &Arc<Self>, ip: IpAddr, max: usize) -> Option<AddressSlot> {
        let addr = crate::util::addr_net(ip);
        let mut g = self.0.lock().unwrap();
        let n = g.entry(addr).or_insert(0);
        if *n >= max {
            return None;
        }
        *n += 1;
        Some(AddressSlot { per: self.clone(), addr })
    }
}

impl Drop for AddressSlot {
    fn drop(&mut self) {
        let mut g = self.per.0.lock().unwrap();
        if let Some(n) = g.get_mut(&self.addr) {
            *n -= 1;
            if *n == 0 {
                g.remove(&self.addr);
            }
        }
    }
}

/// Opens the media sockets and starts the media threads.
pub async fn start(app: &Arc<App>) {
    let v = &app.voice;
    if !v.enabled {
        return;
    }
    RED.store(v.cfg.red, Ordering::Relaxed);
    let ip = detect_ip(&v.cfg);
    let bind_ip: IpAddr = if ip.is_loopback() { ip } else { IpAddr::from([0, 0, 0, 0]) };
    let socket = match UdpSocket::bind(SocketAddr::new(bind_ip, v.cfg.udp_port)) {
        Ok(s) => s,
        Err(e) => {
            tracing::error!("ses: UDP {} açılamadı: {e} — sesli odalar kapalı", v.cfg.udp_port);
            return;
        }
    };
    let port = socket.local_addr().map(|a| a.port()).unwrap_or(v.cfg.udp_port);
    let addr = SocketAddr::new(ip, port);
    let (tx, rx) = mpsc::channel();
    let tcp_out: TcpOut = Arc::new(Mutex::new(HashMap::new()));
    let tcp = if v.cfg.tcp {
        match TcpListener::bind(SocketAddr::new(bind_ip, port)) {
            Ok(l) => Some(l),
            Err(e) => {
                tracing::warn!("ses: TCP {port} açılamadı: {e} — yalnızca UDP");
                None
            }
        }
    } else {
        None
    };
    let with_tcp = tcp.is_some();
    *v.media_addr.lock().unwrap() = Some(addr);
    *v.cmd.lock().unwrap() = Some(tx.clone());

    let udp_in = socket.try_clone().expect("udp clone");
    let udp_tx = tx.clone();
    std::thread::Builder::new().name("magnupd-udp".into()).spawn(move || udp_reader(udp_in, udp_tx)).expect("udp thread");
    if let Some(listener) = tcp.and_then(|l| l.set_nonblocking(true).and_then(|_| tokio::net::TcpListener::from_std(l)).ok()) {
        // Every TCP media connection is a pair of tasks on the runtime (4.1), not threads.
        let out = tcp_out.clone();
        let tcp_tx = tx.clone();
        tokio::spawn(tcp_acceptor(listener, out, tcp_tx));
    }
    let (note_tx, note_rx) = mpsc::channel();
    let weak = Arc::downgrade(app);
    std::thread::Builder::new().name("magnupd-voice-ev".into()).spawn(move || notes(weak, note_rx)).expect("voice events thread");
    let weak = Arc::downgrade(app);
    std::thread::Builder::new()
        .name("magnupd-sfu".into())
        .spawn(move || run(weak, socket, tcp_out, with_tcp, addr, rx, note_tx))
        .expect("sfu thread");
    tracing::info!("ses ve görüntü: {addr} (UDP{})", if with_tcp { " + TCP" } else { "" });
}

/// Packets waiting for the media thread, from the UDP socket and the TCP connections
/// together. Beyond [`MAX_QUEUED_PACKETS`] new ones are dropped (as a congested path would),
/// so a flood cannot grow memory without bound or delay commands for long.
static PACKETS_QUEUED: AtomicUsize = AtomicUsize::new(0);
const MAX_QUEUED_PACKETS: usize = 20_000;

/// Queues a packet for the media thread unless the queue is full. Err when the media
/// thread is gone.
fn queue_packet(tx: &mpsc::Sender<Cmd>, proto: Protocol, source: SocketAddr, data: Vec<u8>) -> Result<(), ()> {
    if PACKETS_QUEUED.load(Ordering::Relaxed) >= MAX_QUEUED_PACKETS {
        return Ok(());
    }
    PACKETS_QUEUED.fetch_add(1, Ordering::Relaxed);
    tx.send(Cmd::Packet { proto, source, data }).map_err(|_| ())
}

fn udp_reader(socket: UdpSocket, tx: mpsc::Sender<Cmd>) {
    let mut buf = vec![0u8; 2000];
    loop {
        match socket.recv_from(&mut buf) {
            Ok((n, source)) => {
                if queue_packet(&tx, Protocol::Udp, source, buf[..n].to_vec()).is_err() {
                    return;
                }
            }
            Err(e) => {
                tracing::debug!("ses: UDP okuma hatası: {e}");
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    }
}

const MAX_TCP: usize = 1000;
/// TCP media connections from one address (IPv6: one /64). A participant needs one per
/// peer connection; a few people behind one address still fit.
pub(crate) const TCP_PER_ADDRESS: usize = 8;
/// A new TCP connection must send its first ICE check within this time; after that a
/// frame must come at least every TCP_IDLE.
const TCP_FIRST_CHECK: Duration = Duration::from_secs(10);
const TCP_IDLE: Duration = Duration::from_secs(45);
static TCP_OPEN: AtomicUsize = AtomicUsize::new(0);

async fn tcp_acceptor(listener: tokio::net::TcpListener, out: TcpOut, tx: mpsc::Sender<Cmd>) {
    let per: Arc<PerAddress> = Arc::default();
    loop {
        let (stream, source) = match listener.accept().await {
            Ok(x) => x,
            Err(_) => {
                // Out of descriptors or similar: do not spin.
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        if TCP_OPEN.load(Ordering::Relaxed) >= MAX_TCP {
            continue;
        }
        let Some(slot) = per.take(source.ip(), TCP_PER_ADDRESS) else { continue };
        let _ = stream.set_nodelay(true);
        let (rd, wr) = stream.into_split();
        let dead = Arc::new(tokio::sync::Notify::new());
        out.lock().unwrap().insert(source, tcp_writer(wr, dead.clone()));
        TCP_OPEN.fetch_add(1, Ordering::Relaxed);
        let out = out.clone();
        let tx = tx.clone();
        tokio::spawn(async move {
            tcp_reader(rd, source, &tx, &dead).await;
            // Dropping the queue ends the writer task.
            out.lock().unwrap().remove(&source);
            TCP_OPEN.fetch_sub(1, Ordering::Relaxed);
            drop(slot);
        });
    }
}

/// The receiver's username fragment of a STUN binding request (`USERNAME` is
/// "<receiver ufrag>:<sender ufrag>"), or None for anything else. Cheap: no integrity
/// check, used only to pick which peer connection may check the packet.
fn stun_local_ufrag(b: &[u8]) -> Option<&str> {
    if b.len() < 20 || b[0] != 0x00 || b[1] != 0x01 || b[4..8] != [0x21, 0x12, 0xA4, 0x42] {
        return None;
    }
    let len = u16::from_be_bytes([b[2], b[3]]) as usize;
    let end = (20 + len).min(b.len());
    let mut i = 20;
    while i + 4 <= end {
        let at = u16::from_be_bytes([b[i], b[i + 1]]);
        let al = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
        if i + 4 + al > end {
            return None;
        }
        if at == 0x0006 {
            let name = std::str::from_utf8(&b[i + 4..i + 4 + al]).ok()?;
            return name.split_once(':').map(|(local, _)| local).filter(|l| !l.is_empty());
        }
        i += 4 + al.div_ceil(4) * 4;
    }
    None
}

/// One RFC 4571 frame: the packet after its length as two big-endian bytes.
async fn read_frame(rd: &mut tokio::net::tcp::OwnedReadHalf) -> Option<Vec<u8>> {
    use tokio::io::AsyncReadExt;
    let mut len = [0u8; 2];
    rd.read_exact(&mut len).await.ok()?;
    let n = u16::from_be_bytes(len) as usize;
    if n == 0 || n > 4096 {
        return None;
    }
    let mut data = vec![0u8; n];
    rd.read_exact(&mut data).await.ok()?;
    Some(data)
}

/// RFC 4571 frames from one TCP media connection, to the media thread.
async fn tcp_reader(mut rd: tokio::net::tcp::OwnedReadHalf, source: SocketAddr, tx: &mpsc::Sender<Cmd>, dead: &tokio::sync::Notify) {
    let mut first = true;
    loop {
        let limit = if first { TCP_FIRST_CHECK } else { TCP_IDLE };
        let data = tokio::select! {
            r = tokio::time::timeout(limit, read_frame(&mut rd)) => match r {
                Ok(Some(d)) => d,
                _ => break,
            },
            _ = dead.notified() => break,
        };
        // The first frame of a connection must be an ICE check (a STUN binding request
        // naming a username): anything else is not a client of ours.
        if first {
            if stun_local_ufrag(&data).is_none() {
                break;
            }
            first = false;
        }
        if queue_packet(tx, Protocol::Tcp, source, data).is_err() {
            break;
        }
    }
}

/// Queues a packet for a TCP client; never waits. Returns false when it was dropped.
fn tcp_send(out: &TcpOut, dest: SocketAddr, data: &[u8]) -> bool {
    let mut frame = Vec::with_capacity(data.len() + 2);
    frame.extend_from_slice(&(data.len() as u16).to_be_bytes());
    frame.extend_from_slice(data);
    let mut map = out.lock().unwrap();
    let Some(q) = map.get(&dest) else { return false };
    match q.try_send(frame) {
        Ok(()) => true,
        Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => false,
        Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => {
            map.remove(&dest);
            false
        }
    }
}

/// The SDP the server sends: TCP candidates fixed, RED made usable.
fn outgoing_sdp(sdp: String) -> String {
    with_red(fix_tcp_candidates(sdp))
}

/// RED (RFC 2198) on audio lines, as libwebrtc wants it: `a=fmtp:63 111/111` (str0m does
/// not write it; without it Chrome receives RED but never sends it) and RED first among
/// the formats, so the client's encoder sends redundant audio on its microphone line.
/// Lines without RED (the client did not offer it) are left alone.
fn with_red(sdp: String) -> String {
    let red_map = format!("a=rtpmap:{RED_PT} red/48000/2");
    if !sdp.contains(&red_map) {
        return sdp;
    }
    let mut out: Vec<String> = Vec::new();
    // Per audio section: the index of its m= line, whether it has RED, its Opus PT and
    // whether a RED fmtp is there already.
    struct Sec {
        m: usize,
        red: bool,
        opus: Option<String>,
        fmtp: bool,
        after_red_map: usize,
    }
    let mut secs: Vec<Sec> = Vec::new();
    for l in sdp.split("\r\n") {
        if l.starts_with("m=") {
            secs.push(Sec { m: out.len(), red: false, opus: None, fmtp: !l.starts_with("m=audio"), after_red_map: 0 });
        } else if let Some(sec) = secs.last_mut() {
            if l == red_map {
                sec.red = true;
                sec.after_red_map = out.len() + 1;
            } else if let Some(rest) = l.strip_prefix("a=rtpmap:") {
                if let Some((pt, name)) = rest.split_once(' ') {
                    if name.to_ascii_lowercase().starts_with("opus/48000") {
                        sec.opus = Some(pt.to_string());
                    }
                }
            } else if l.starts_with(&format!("a=fmtp:{RED_PT} ")) {
                sec.fmtp = true;
            }
        }
        out.push(l.to_string());
    }
    // Back to front, so the indexes stay right while lines are inserted.
    for sec in secs.iter().rev() {
        if !sec.red || !out[sec.m].starts_with("m=audio") {
            continue;
        }
        let Some(opus) = &sec.opus else { continue };
        if !sec.fmtp {
            out.insert(sec.after_red_map, format!("a=fmtp:{RED_PT} {opus}/{opus}"));
        }
        // m=audio PORT PROTO PT PT …: RED first.
        let parts: Vec<&str> = out[sec.m].split(' ').collect();
        if parts.len() > 3 {
            let red = RED_PT.to_string();
            let mut pts: Vec<&str> = parts[3..].iter().copied().filter(|p| *p != red).collect();
            pts.insert(0, &red);
            out[sec.m] = format!("{} {}", parts[..3].join(" "), pts.join(" "));
        }
    }
    out.join("\r\n")
}

/// A RED payload: its redundant blocks (offset back from the packet's timestamp, data)
/// and the primary frame. None when it does not parse.
type RedParts<'a> = (Vec<(u16, &'a [u8])>, &'a [u8]);

fn red_parse(p: &[u8]) -> Option<RedParts<'_>> {
    let mut i = 0;
    let mut heads: Vec<(u16, usize)> = Vec::new();
    loop {
        let b0 = *p.get(i)?;
        if b0 & 0x80 == 0 {
            i += 1;
            break;
        }
        let h = p.get(i..i + 4)?;
        let off = ((h[1] as u16) << 6) | ((h[2] as u16) >> 2);
        let len = (((h[2] & 0x03) as usize) << 8) | h[3] as usize;
        heads.push((off, len));
        i += 4;
    }
    let mut blocks = Vec::with_capacity(heads.len());
    for (off, len) in heads {
        blocks.push((off, p.get(i..i + len)?));
        i += len;
    }
    Some((blocks, p.get(i..)?))
}

/// Builds a RED payload with Opus payload type `pt` for every block.
fn red_build(pt: u8, redundant: &[(u16, &[u8])], primary: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(1 + primary.len() + redundant.iter().map(|r| 4 + r.1.len()).sum::<usize>());
    for (off, data) in redundant {
        let len = data.len();
        out.extend_from_slice(&[0x80 | (pt & 0x7f), (off >> 6) as u8, (((off & 0x3f) as u8) << 2) | ((len >> 8) as u8 & 0x03), (len & 0xff) as u8]);
    }
    out.push(pt & 0x7f);
    for (_, data) in redundant {
        out.extend_from_slice(data);
    }
    out.extend_from_slice(primary);
    out
}

/// How many earlier frames each RED packet carries: two, so a loss of two packets in a
/// row (common on mobile links) is still not heard. Chrome's own RED carries one.
const RED_DEPTH: usize = 2;
/// Earlier frames further back than this (RTP time at 48 kHz, 60 ms) are not sent again:
/// across a DTX pause they would be useless.
const RED_MAX_BACK: u64 = 2880;

/// A RED payload for `primary` at RTP time `ts`: the sender's own redundant blocks
/// (`given`, offsets back from `ts`) and this viewer's history of forwarded frames merged,
/// the newest [`RED_DEPTH`] distinct earlier frames, oldest first.
fn red_with_history(pt: u8, ts: u64, given: &[(u16, &[u8])], primary: &[u8], history: &std::collections::VecDeque<(u64, Vec<u8>)>) -> Vec<u8> {
    let mut pick: Vec<(u16, &[u8])> = Vec::with_capacity(RED_DEPTH);
    let mut cands: Vec<(u64, &[u8])> = given.iter().map(|(o, d)| (*o as u64, *d)).collect();
    for (t, data) in history.iter() {
        if ts > *t {
            cands.push((ts - *t, data.as_slice()));
        }
    }
    cands.retain(|(off, data)| *off > 0 && *off <= RED_MAX_BACK && data.len() < 1024);
    cands.sort_by_key(|c| c.0);
    cands.dedup_by_key(|c| c.0);
    // The packet stays within one datagram: the oldest blocks give way first (only large
    // frames, a high-bitrate sender's, reach this; plain voice is ~100 bytes a frame).
    let mut size = primary.len() + 1;
    for (off, data) in cands.into_iter().take(RED_DEPTH) {
        if size + 4 + data.len() > RED_MAX_PAYLOAD {
            break;
        }
        size += 4 + data.len();
        pick.push((off as u16, data));
    }
    pick.reverse();
    red_build(pt, &pick, primary)
}

/// The largest RED payload built (bytes): with SRTP and RTP headers and extensions it still
/// fits a 1280-byte datagram, so it is never split into IP fragments (a lost fragment loses
/// the whole packet, the opposite of what RED is for).
const RED_MAX_PAYLOAD: usize = 1100;

/// Keeps the last [`RED_DEPTH`] forwarded frames of an audio line.
fn remember_audio(history: &mut std::collections::VecDeque<(u64, Vec<u8>)>, ts: u64, data: &[u8]) {
    history.push_back((ts, data.to_vec()));
    while history.len() > RED_DEPTH {
        history.pop_front();
    }
}

/// str0m writes TCP host candidates without `tcptype`; browsers need `tcptype passive`
/// to know they should connect to us.
fn fix_tcp_candidates(sdp: String) -> String {
    if !sdp.contains(" tcp ") {
        return sdp;
    }
    sdp.split("\r\n")
        .map(|l| {
            if l.starts_with("a=candidate:") && l.contains(" tcp ") && !l.contains("tcptype") {
                format!("{l} tcptype passive")
            } else {
                l.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\r\n")
}

/// The DTLS fingerprint in an SDP: the same one in a later offer means the same peer
/// connection (an ICE restart or a renegotiation), a new one a new peer connection.
fn sdp_fingerprint(sdp: &str) -> Option<String> {
    sdp.lines().find_map(|l| l.trim().strip_prefix("a=fingerprint:")).map(|f| f.trim().to_ascii_lowercase())
}

// ------------------------------------------------------------------ protocol side

struct RoomArg {
    room: String,
    user: i64,
    username: String,
    perms: u64,
    stage: bool,
}

fn room_arg(app: &App, conn: &Conn, p: &Value) -> Result<RoomArg, ApiError> {
    let me = conn.user.as_ref().ok_or_else(|| ApiError::new(code::UNAUTHORIZED, tx!("error.login_first")))?;
    let room = p.get("room").and_then(Value::as_str).ok_or_else(|| ApiError::new(code::BAD_REQUEST, tx!("error.field_required", key = "room")))?;
    let arg = |room: String, perms: u64, stage: bool| RoomArg { room, user: me.id, username: me.username.clone(), perms, stage };
    if let Some(id) = room.strip_prefix("call:") {
        let id: u64 = id.parse().map_err(|_| ApiError::new(code::NOT_FOUND, tx!("error.no_such_call")))?;
        let calls = app.voice.calls.lock().unwrap();
        // Both people once it is answered; the caller already while it rings (4.0: the
        // connection is ready when the other picks up; nothing is forwarded before, as
        // nobody else can be in the room).
        let ok = calls.get(&id).is_some_and(|c| (c.answered.is_some() && (c.caller == me.id || c.callee == me.id)) || c.caller == me.id);
        // Only the device each side talks on (4.2.1): another device of the same person
        // joining would push that one out of the call.
        let device = calls.get(&id).is_some_and(|c| {
            if c.caller == me.id {
                side_device(c.caller_session, c.caller_conn, conn.id, conn.session)
            } else {
                side_device(c.callee_session, c.callee_conn, conn.id, conn.session)
            }
        });
        if !ok || !device {
            return Err(ApiError::new(code::NOT_FOUND, tx!("error.no_such_call")));
        }
        return Ok(arg(format!("call:{id}"), crate::perms::ALL, false));
    }
    if let Some(id) = room.strip_prefix("game:") {
        // A game table's own voice room (karar 0044): players speak, spectators listen.
        // A spectator must still see the table's place (as for game.*): someone removed
        // from the table's channel no longer listens in.
        let id: i64 = id.parse().map_err(|_| ApiError::new(code::NOT_FOUND, tx!("error.no_such_table")))?;
        let c = app.db.lock().unwrap();
        let tables = app.games.map.lock().unwrap();
        let t = tables.get(&id).ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_table")))?;
        let mut perms = if t.seat_of(me.id).is_some() {
            crate::perms::CONNECT | crate::perms::SPEAK
        } else if t.spectators.contains(&me.id) && crate::api::games_api::sees(app, &c, me.id, t)? {
            crate::perms::CONNECT
        } else {
            return Err(ApiError::new(code::FORBIDDEN, tx!("error.not_at_table")));
        };
        if let Some(p) = crate::guests::perms_of(&c, me.id)? {
            perms &= crate::guests::bits(p);
        }
        return Ok(arg(format!("game:{id}"), perms, false));
    }
    let c = app.db.lock().unwrap();
    let ch = db::channel_by_name(&c, room)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_channel_named", channel = room)))?;
    if db::membership(&c, ch.id, me.id)?.is_none() {
        return Err(ApiError::new(code::NOT_MEMBER, tx!("error.not_in_channel", channel = ch.name)));
    }
    let perms = crate::perms::channel(&c, &ch, me.id)?;
    let stage = ch.kind == "stage";
    Ok(arg(ch.name, perms, stage))
}

/// May TURN credentials of `user` made for login `session` still be used (4.1)? The
/// session must exist and the account must be a person or bot that is not suspended.
/// Without `wait`, a busy database gives None instead of blocking a packet thread.
pub fn credential_alive(app: &App, user: i64, session: Option<i64>, wait: bool) -> Option<bool> {
    use crate::db::CachedQuery;
    if user < 0 {
        return Some(guest::alive(app, user));
    }
    let c = if wait {
        app.db.lock().unwrap_or_else(|e| e.into_inner())
    } else {
        match app.db.try_lock() {
            Ok(c) => c,
            Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => return None,
        }
    };
    let kind_ok = c
        .query_row_cached("SELECT kind FROM users WHERE id = ?1", [user], |r| r.get::<_, String>(0))
        .is_ok_and(|k| k == "user" || k == "bot" || k == "guest");
    let session_ok = match session {
        Some(sid) => c.query_row_cached("SELECT 1 FROM sessions WHERE id = ?1 AND user_id = ?2", rusqlite::params![sid, user], |_| Ok(())).is_ok(),
        None => true,
    };
    Some(kind_ok && session_ok && db::active_suspension(&c, user, crate::util::now_ms()).ok().flatten().is_none())
}

/// The TURN server with fresh credentials for `user` (empty when TURN is off).
fn ice_servers(app: &App, user: i64, session: Option<i64>) -> Value {
    let Some(port) = *app.turn_port.lock().unwrap() else { return json!([]) };
    let host = app
        .settings()
        .domain
        .filter(|d| !d.is_empty())
        .or_else(|| app.voice.media_addr.lock().unwrap().map(|a| a.ip().to_string()))
        .unwrap_or_default();
    if host.is_empty() {
        return json!([]);
    }
    let (username, credential) = crate::turn::credentials(&app.turn_secret, user, session, crate::util::now_ms() / 1000);
    let mut urls = vec![format!("turn:{host}:{port}?transport=udp"), format!("turn:{host}:{port}?transport=tcp")];
    // 4.2: TURN over TLS, for networks that let only HTTPS through. The certificate names
    // the domain, so only with one.
    if let (Some(tls), Some(domain)) = (*app.turn_tls_port.lock().unwrap(), app.settings().domain.filter(|d| !d.is_empty())) {
        urls.push(format!("turns:{domain}:{tls}?transport=tcp"));
    }
    json!([{
        "urls": urls,
        "username": username,
        "credential": credential,
    }])
}

fn call_id_of(room: &str) -> Option<u64> {
    room.strip_prefix("call:").and_then(|x| x.parse::<u64>().ok())
}

/// `voice.state` to everyone who sees the room: the two people of a call, a game table's
/// audience, a channel's members. Sent on joins, leaves, mute and media changes; speaking
/// changes go as `voice.speaking` to the people in the room only (4.0).
fn broadcast_state(app: &App, room: &str) {
    let participants = app.voice.participants_json(room);
    let frame = event("voice.state", json!({"room": room, "participants": participants}));
    if let Some(id) = call_id_of(room) {
        let people = app.voice.calls.lock().unwrap().get(&id).map(|c| vec![c.caller, c.callee]).unwrap_or_default();
        guest::send_users(app, &people, &frame);
        return;
    }
    if let Some(id) = room.strip_prefix("game:").and_then(|x| x.parse::<i64>().ok()) {
        let people = app.games.map.lock().unwrap().get(&id).map(|t| t.audience()).unwrap_or_default();
        app.hub.send_users(&people, &frame, None);
        return;
    }
    let members = {
        let c = app.db.lock().unwrap();
        match db::channel_by_name(&c, room) {
            Ok(Some(ch)) => db::member_ids(&c, ch.id).unwrap_or_default(),
            _ => vec![],
        }
    };
    app.hub.send_users(&members, &frame, None);
}

/// The reply to a `voice.offer` was sent (called by the API after it queued the reply):
/// from now on the server's own offers cannot overtake it.
pub fn replied(app: &App, user: i64) {
    app.voice.send(Cmd::Replied { user });
}

pub async fn handle(app: &App, conn: &mut Conn, m: &str, p: &Value) -> R {
    let v = &app.voice;
    if !v.running() {
        return Err(ApiError::new(code::BAD_REQUEST, tx!("error.voice_off")));
    }
    // Signalling that only concerns the caller's own peer connection: checked against the
    // room list in memory, no database (an app may send a dozen candidates at once).
    if matches!(m, "voice.candidate" | "voice.answer" | "voice.layers" | "voice.diag") {
        let me = conn.user.as_ref().ok_or_else(|| ApiError::new(code::UNAUTHORIZED, tx!("error.login_first")))?.id;
        let room = p.get("room").and_then(Value::as_str).unwrap_or("");
        let here = v.room_of(me).is_some_and(|(r, part)| r.eq_ignore_ascii_case(room) && part.conn == conn.id);
        return match m {
            "voice.candidate" => {
                if !here {
                    return Err(ApiError::new(code::BAD_REQUEST, tx!("error.voice_join_first")));
                }
                // The server is ICE-lite: it learns the client's addresses from its checks,
                // so candidates are optional (4.0 apps may stop sending them).
                let cand = p.get("candidate").and_then(Value::as_str).unwrap_or("");
                if !cand.is_empty() {
                    v.send(Cmd::Candidate { user: me, candidate: cand.to_string() });
                }
                Ok(json!({}))
            }
            "voice.answer" => {
                if !here {
                    return Err(ApiError::new(code::BAD_REQUEST, tx!("error.voice_join_first")));
                }
                let sdp = p.get("sdp").and_then(Value::as_str).ok_or_else(|| ApiError::new(code::BAD_REQUEST, tx!("error.field_required", key = "sdp")))?;
                v.send(Cmd::Answer { user: me, sdp: sdp.to_string() });
                Ok(json!({}))
            }
            "voice.diag" => {
                // 4.2.3 (PROTOCOL §10.6): only from the connection in the room; one's own
                // details, the others as counts (no addresses).
                if !here {
                    return Err(ApiError::new(code::BAD_REQUEST, tx!("error.voice_join_first")));
                }
                let (tx, rx) = oneshot::channel();
                v.send(Cmd::Diag { user: me, reply: tx });
                let peer = match tokio::time::timeout(Duration::from_secs(5), rx).await {
                    Ok(Ok(x)) => x,
                    _ => return Err(ApiError::new(code::INTERNAL, tx!("error.voice_no_answer"))),
                };
                let mut r = json!({"room": room, "server_version": crate::VERSION, "peer": peer.is_some()});
                if let Some(Value::Object(m)) = peer {
                    for (k, val) in m {
                        r[k] = val;
                    }
                }
                Ok(r)
            }
            _ => {
                // {room, caps: {"ayse|camera": "off"|"l"|"m"|"h", ...}}
                let mut caps = HashMap::new();
                if let Some(m) = p.get("caps").and_then(Value::as_object) {
                    for (k, val) in m.iter().take(64) {
                        let Some((who, kind)) = k.split_once('|') else { continue };
                        let level = match val.as_str() {
                            Some("off") => LAYER_OFF,
                            Some("l") => 0,
                            Some("m") => 1,
                            _ => 2,
                        };
                        caps.insert((who.to_lowercase(), kind.to_string()), level);
                    }
                }
                v.send(Cmd::Layers { user: me, caps });
                Ok(json!({}))
            }
        };
    }
    let RoomArg { room, user, username, perms, stage } = room_arg(app, conn, p)?;
    let can = |bit: u64| perms & bit == bit;
    let in_room = || v.room_of(user).filter(|(r, part)| r.eq_ignore_ascii_case(&room) && part.conn == conn.id);
    match m {
        "voice.join" => {
            if !can(crate::perms::CONNECT) {
                return Err(ApiError::new(code::FORBIDDEN, tx!("error.voice_cannot_join")));
            }
            let (speaking_events, early) = client_caps(p);
            // One room at a time: leave the current one first.
            if let Some((old, part)) = v.room_of(user) {
                // Another device (or tab) of theirs was in: it is told, or it would show a room that
                // nobody hears it in (5.4).
                if part.conn != conn.id && part.detached.is_none() {
                    app.hub.send_conn(part.conn, &event("voice.moved", json!({"room": old})));
                }
                v.remove(user, None, None);
                v.send(Cmd::Leave { user, gen: None });
                broadcast_state(app, &old);
                if !old.eq_ignore_ascii_case(&room) {
                    room_emptied(app, &old);
                }
            }
            let gen = v.gen.fetch_add(1, Ordering::SeqCst) + 1;
            {
                let mut rooms = v.rooms.lock().unwrap();
                let r = rooms.entry(room.to_lowercase()).or_insert_with(|| Room { name: room.clone(), parts: vec![] });
                // Without the right to speak you join muted; on a stage only its moderators
                // start as speakers (karar 0039).
                let speaker = !stage || can(crate::perms::VOICE_MODERATE);
                r.parts.push(Part {
                    user,
                    username,
                    conn: conn.id,
                    gen,
                    muted: !can(crate::perms::SPEAK) || !speaker,
                    speaking: false,
                    camera: false,
                    screen: false,
                    speaker,
                    hand: false,
                    forced: false,
                    since: crate::util::now_ms(),
                    session: conn.session,
                    speaking_events,
                    detached: None,
                    early,
                    quality: None,
                });
            }
            broadcast_state(app, &room);
            // `trickle: false`: the server is ICE-lite, candidates are not needed.
            Ok(json!({"ice_servers": ice_servers(app, user, conn.session), "participants": v.participants_json(&room), "trickle": false}))
        }
        "voice.resume" => {
            // The same login session, back on a new connection (karar 0053 §B.2): it takes
            // its place in the room back; its peer connection was kept. The app then sends
            // a full `voice.offer` (ICE restart).
            let session = conn.session.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.voice_nothing_to_resume")))?;
            {
                let mut rooms = v.rooms.lock().unwrap();
                let part = rooms
                    .get_mut(&room.to_lowercase())
                    .and_then(|r| r.parts.iter_mut().find(|x| x.user == user && x.session == Some(session)))
                    .ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.voice_nothing_to_resume_room")))?;
                part.conn = conn.id;
                part.detached = None;
                (part.speaking_events, part.early) = client_caps(p);
            }
            v.send(Cmd::Resume { user, conn: conn.id });
            broadcast_state(app, &room);
            let mut r = json!({"room": room, "ice_servers": ice_servers(app, user, conn.session), "participants": v.participants_json(&room), "trickle": false});
            if let Some(id) = call_id_of(&room) {
                r["call_id"] = json!(id);
            }
            Ok(r)
        }
        "voice.offer" => {
            let (_, part) = in_room().ok_or_else(|| ApiError::new(code::BAD_REQUEST, tx!("error.voice_join_first")))?;
            let sdp = p.get("sdp").and_then(Value::as_str).ok_or_else(|| ApiError::new(code::BAD_REQUEST, tx!("error.field_required", key = "sdp")))?;
            let labels: HashMap<String, String> = p
                .get("tracks")
                .and_then(Value::as_object)
                .map(|o| {
                    o.iter()
                        .filter_map(|(k, v)| v.as_str().filter(|x| matches!(*x, "audio" | "camera" | "screen" | "screenaudio")).map(|x| (k.clone(), x.to_string())))
                        .collect()
                })
                .unwrap_or_default();
            // The apps name all their lines in the first offer, also those they never use:
            // someone who may not show a camera or a screen still joins and talks. What such
            // a line sends goes nowhere (`allow`), and `voice.media` refuses to turn it on.
            let early = part.early;
            let allow = Allow { speak: can(crate::perms::SPEAK) && part.speaker && !part.forced, video: can(crate::perms::VIDEO), screen: can(crate::perms::SCREEN) };
            let (tx, rx) = oneshot::channel();
            v.send(Cmd::Offer { user, username: part.username, gen: part.gen, conn: conn.id, room: room.clone(), sdp: sdp.to_string(), labels, muted: part.muted, early, allow, reply: tx });
            match tokio::time::timeout(Duration::from_secs(10), rx).await {
                Ok(Ok(Ok(answer))) => {
                    conn.voice_replied = Some(user);
                    Ok(json!({"sdp": answer}))
                }
                Ok(Ok(Err(e))) => Err(ApiError::new(code::BAD_REQUEST, tx!("error.voice_offer_rejected", detail = e.to_string()))),
                _ => {
                    // The media thread did not answer: it is stuck or overloaded (4.0.0
                    // could hang for good; karar 0054).
                    tracing::warn!("ses: medya iş parçacığı voice.offer'a 10 saniyede cevap vermedi (oda {room})");
                    Err(ApiError::new(code::INTERNAL, tx!("error.voice_no_answer")))
                }
            }
        }
        "voice.mute" => {
            in_room().ok_or_else(|| ApiError::new(code::BAD_REQUEST, tx!("error.voice_join_first")))?;
            let muted = p.get("muted").and_then(Value::as_bool).unwrap_or(true);
            if !muted && !can(crate::perms::SPEAK) {
                return Err(ApiError::new(code::FORBIDDEN, tx!("error.voice_cannot_speak")));
            }
            if !muted {
                let (_, part) = in_room().expect("checked");
                if part.forced {
                    return Err(ApiError::new(code::FORBIDDEN, tx!("error.voice_muted_by_mod")));
                }
                if stage && !part.speaker {
                    return Err(ApiError::new(code::FORBIDDEN, tx!("error.voice_ask_first")));
                }
            }
            v.update_part(&room, user, |part| {
                part.muted = muted;
                if muted {
                    part.speaking = false;
                }
            });
            v.send(Cmd::Mute { user, muted });
            broadcast_state(app, &room);
            Ok(json!({}))
        }
        "voice.media" => {
            in_room().ok_or_else(|| ApiError::new(code::BAD_REQUEST, tx!("error.voice_join_first")))?;
            let camera = p.get("camera").and_then(Value::as_bool);
            let screen = p.get("screen").and_then(Value::as_bool);
            if (camera == Some(true) && !can(crate::perms::VIDEO)) || (screen == Some(true) && !can(crate::perms::SCREEN)) {
                return Err(ApiError::new(code::FORBIDDEN, tx!("error.voice_cannot_here")));
            }
            v.update_part(&room, user, |part| {
                if let Some(c) = camera {
                    part.camera = c;
                }
                if let Some(s) = screen {
                    part.screen = s;
                }
            });
            broadcast_state(app, &room);
            Ok(json!({}))
        }
        "voice.hand" => {
            in_room().ok_or_else(|| ApiError::new(code::BAD_REQUEST, tx!("error.voice_join_first")))?;
            if !stage {
                return Err(ApiError::new(code::BAD_REQUEST, tx!("error.voice_stage_hands")));
            }
            let up = p.get("up").and_then(Value::as_bool).unwrap_or(true);
            v.update_part(&room, user, |part| part.hand = up && !part.speaker);
            broadcast_state(app, &room);
            Ok(json!({}))
        }
        "voice.moderate" => {
            // Stage invitations, server mute and removal by people who moderate voice.
            if !can(crate::perms::VOICE_MODERATE) {
                return Err(ApiError::new(code::FORBIDDEN, tx!("error.voice_cannot_moderate")));
            }
            let action = p.get("action").and_then(Value::as_str).unwrap_or("");
            let name = p.get("user").and_then(Value::as_str).ok_or_else(|| ApiError::new(code::BAD_REQUEST, tx!("error.field_required", key = "user")))?;
            let (target, ok) = {
                let c = app.db.lock().unwrap();
                let t = db::user_by_name(&c, name)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_user")))?;
                let ch = db::channel_by_name(&c, &room)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_room")))?;
                // Inviting to the stage works on anyone, stepping down oneself too; sending
                // someone to the audience, muting, unmuting and removing need a higher rank.
                let ok = action == "speaker"
                    || (action == "audience" && t.id == user)
                    || (crate::perms::channel_rank(&c, ch.id, user)? > crate::perms::channel_rank(&c, ch.id, t.id)? && t.id != user);
                (t, ok)
            };
            if !ok {
                return Err(ApiError::new(code::FORBIDDEN, tx!("error.only_below_you")));
            }
            if !v.room_of(target.id).is_some_and(|(r, _)| r.eq_ignore_ascii_case(&room)) {
                return Err(ApiError::new(code::NOT_FOUND, tx!("error.voice_user_not_in_room", user = target.username)));
            }
            match action {
                "speaker" | "audience" => {
                    if !stage {
                        return Err(ApiError::new(code::BAD_REQUEST, tx!("error.voice_stage_speakers")));
                    }
                    let on = action == "speaker";
                    v.update_part(&room, target.id, |part| {
                        part.speaker = on;
                        part.hand = false;
                        if !on {
                            part.muted = true;
                            part.speaking = false;
                        }
                    });
                    if !on {
                        v.send(Cmd::Mute { user: target.id, muted: true });
                    }
                    send_allow(app, &room, target.id);
                }
                "mute" | "unmute" => {
                    let on = action == "mute";
                    v.update_part(&room, target.id, |part| {
                        part.forced = on;
                        if on {
                            part.muted = true;
                            part.speaking = false;
                        }
                    });
                    if on {
                        v.send(Cmd::Mute { user: target.id, muted: true });
                    }
                    send_allow(app, &room, target.id);
                }
                "kick" => {
                    v.remove(target.id, None, None);
                    v.send(Cmd::Leave { user: target.id, gen: None });
                    app.hub.send_user(target.id, &event("voice.kicked", json!({"room": room, "by": username})), None);
                }
                _ => return Err(ApiError::new(code::BAD_REQUEST, tx!("error.voice_action_values"))),
            }
            {
                let c = app.db.lock().unwrap();
                let what = match action {
                    "speaker" => "stage.speaker",
                    "audience" => "stage.audience",
                    "kick" => "voice.kick",
                    "mute" => "voice.mute",
                    _ => "voice.unmute",
                };
                crate::audit::log(&c, user, what, Some(&target.username), json!({"channel": room}))?;
            }
            broadcast_state(app, &room);
            Ok(json!({}))
        }
        "voice.leave" => {
            if v.remove(user, None, None).is_some() {
                v.send(Cmd::Leave { user, gen: None });
                broadcast_state(app, &room);
            }
            room_emptied(app, &room);
            Ok(json!({}))
        }
        _ => Err(ApiError::new(code::BAD_REQUEST, tx!("error.unknown_method", method = m))),
    }
}

/// Tells the media thread whether `user` may send sound in `room` now (after a stage or
/// server-mute change). The channel permission is read again.
fn send_allow(app: &App, room: &str, user: i64) {
    let Some((r, part)) = app.voice.room_of(user) else { return };
    if !r.eq_ignore_ascii_case(room) {
        return;
    }
    let speak_perm = {
        let c = app.db.lock().unwrap();
        db::channel_by_name(&c, room).ok().flatten().and_then(|ch| crate::perms::channel(&c, &ch, user).ok()).is_some_and(|p| p & crate::perms::SPEAK != 0)
    };
    app.voice.send(Cmd::Allow { user, speak: speak_perm && part.speaker && !part.forced });
}

/// What a client declares in `voice.join` / `voice.resume` (4.0): `caps: ["queue"]` (the
/// Magnup apps) or `features: ["early", "speaking"]`. Returns (understands
/// `voice.speaking`, queues signalling). Any 4.0 declaration implies `voice.speaking`.
fn client_caps(p: &Value) -> (bool, bool) {
    let list: Vec<&str> = ["caps", "features"]
        .iter()
        .filter_map(|k| p.get(*k).and_then(Value::as_array))
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let early = list.iter().any(|x| matches!(*x, "queue" | "early"));
    (early || list.contains(&"speaking"), early)
}

/// The WebSocket dropped: the participant (and a call it rings) is kept for
/// `voice.resume_seconds` in case the same session comes back with `voice.resume`; then
/// it is removed as before.
pub fn detach_all(app: &Arc<App>, user: i64, conn: u64) {
    let Ok(rt) = tokio::runtime::Handle::try_current() else {
        return leave_all(app, user, conn);
    };
    // A session that was ended (signed out elsewhere, revoked, the account suspended or
    // deleted) cannot come back: its participant leaves at once.
    let session = {
        let rooms = app.voice.rooms.lock().unwrap();
        rooms.values().flat_map(|r| r.parts.iter()).find(|x| x.user == user && x.conn == conn).map(|x| x.session)
    };
    if let Some(session) = session {
        let now = crate::util::now_ms();
        let alive = session.is_some_and(|sid| {
            use crate::db::CachedQuery;
            let c = app.db.lock().unwrap();
            let exists = c.query_row_cached("SELECT 1 FROM sessions WHERE id = ?1 AND user_id = ?2", rusqlite::params![sid, user], |_| Ok(())).is_ok();
            exists && db::active_suspension(&c, user, now).ok().flatten().is_none()
        });
        if !alive {
            return leave_all(app, user, conn);
        }
    }
    let token = app.voice.gen.fetch_add(1, Ordering::SeqCst) + 1;
    let mut held = None;
    {
        let mut rooms = app.voice.rooms.lock().unwrap();
        for r in rooms.values_mut() {
            for part in r.parts.iter_mut().filter(|x| x.user == user && x.conn == conn) {
                part.detached = Some(token);
                held = Some((r.name.clone(), part.gen));
            }
        }
    }
    let ringing: Vec<u64> = app.voice.calls.lock().unwrap().values().filter(|c| c.caller == user && c.answered.is_none()).map(|c| c.id).collect();
    if held.is_none() && ringing.is_empty() {
        return;
    }
    if let Some((room, _)) = &held {
        app.voice.send(Cmd::Detach { user });
        broadcast_state(app, room);
    }
    let weak = Arc::downgrade(app);
    let grace = Duration::from_secs(app.voice.cfg.resume_seconds);
    rt.spawn(async move {
        tokio::time::sleep(grace).await;
        let Some(app) = weak.upgrade() else { return };
        if let Some((room, gen)) = held {
            let still = {
                let rooms = app.voice.rooms.lock().unwrap();
                rooms.get(&room.to_lowercase()).is_some_and(|r| r.parts.iter().any(|x| x.user == user && x.gen == gen && x.detached == Some(token)))
            };
            if still && app.voice.remove(user, Some(gen), None).is_some() {
                app.voice.send(Cmd::Leave { user, gen: Some(gen) });
                broadcast_state(&app, &room);
                room_emptied(&app, &room);
            }
        }
        // Someone who calls and does not come back is no longer calling.
        if !app.hub.is_online(user) {
            for id in ringing {
                end_call(&app, id, "cancelled");
            }
        }
    });
}

/// Logged out (or no runtime to wait with): leaves at once.
pub fn leave_all(app: &App, user: i64, conn: u64) {
    if let Some(room) = app.voice.remove(user, None, Some(conn)) {
        app.voice.send(Cmd::Leave { user, gen: None });
        broadcast_state(app, &room);
        room_emptied(app, &room);
    }
    // Someone who calls and then goes offline is no longer calling.
    if !app.hub.is_online(user) {
        let ringing: Vec<u64> =
            app.voice.calls.lock().unwrap().values().filter(|c| c.caller == user && c.answered.is_none()).map(|c| c.id).collect();
        for id in ringing {
            end_call(app, id, "cancelled");
        }
    }
}

/// For `ready`: the room this session is (still) in, so a reconnecting app can resume.
pub fn active_for(app: &App, user: i64, session: Option<i64>) -> Option<Value> {
    let session = session?;
    let rooms = app.voice.rooms.lock().unwrap();
    let name = rooms.values().find(|r| r.parts.iter().any(|x| x.user == user && x.session == Some(session))).map(|r| r.name.clone())?;
    let mut v = json!({"room": name});
    if let Some(id) = call_id_of(&name) {
        v["call_id"] = json!(id);
    }
    Some(v)
}

/// A connection just logged in: tell it about calls that are ringing for (or from) this
/// person, so an app opened from a call notification (or by hand) can answer. The events
/// are held until `ready` like everything else.
pub fn on_login(app: &App, user: i64, conn: u64) {
    let all: Vec<Call> = app.voice.calls.lock().unwrap().values().filter(|c| c.callee == user || c.caller == user).cloned().collect();
    let session = app.hub.conns_of(user).into_iter().find(|x| x.0 == conn).and_then(|x| x.1);
    let (calls, answered): (Vec<Call>, Vec<Call>) = all.into_iter().partition(|c| c.answered.is_none());
    // 4.2.1: a call answered while this device (the one the call is on) was away, and it is
    // not in the call's room: it was not told `active` (or did not get to join). It joins
    // now; the room is kept for it for the resume time.
    for c in answered {
        let room = format!("call:{}", c.id);
        let mine = if c.caller == user { side_device(c.caller_session, c.caller_conn, conn, session) } else { side_device(c.callee_session, c.callee_conn, conn, session) };
        if mine && app.voice.room_of(user).is_none_or(|(r, _)| r != room) {
            app.hub.send_conns(&[conn], &event("call.state", json!({"id": c.id, "room": room, "state": "active", "video": c.video})));
        }
    }
    for c in calls {
        let frame = if c.callee == user {
            event("call.ringing", call_json(&c))
        } else {
            event("call.state", json!({"id": c.id, "room": format!("call:{}", c.id), "state": "ringing", "to": c.callee_name, "video": c.video, "guest": c.guest.as_ref().map(guest::guest_json)}))
        };
        app.hub.send_conns(&[conn], &frame);
    }
}

/// Left (or was removed from) the channel, or lost the right to see it. Also stops
/// watching the game tables placed in that channel and leaves their voice room (players
/// keep their seats, as game.* does).
pub fn leave_room(app: &App, room: &str, user: i64) {
    if app.voice.room_of(user).is_some_and(|(r, _)| r.eq_ignore_ascii_case(room)) {
        app.voice.remove(user, None, None);
        app.voice.send(Cmd::Leave { user, gen: None });
        broadcast_state(app, room);
    }
    let in_game = app.voice.room_of(user).and_then(|(r, _)| r.strip_prefix("game:").and_then(|x| x.parse::<i64>().ok()));
    let drop_from = {
        let mut tables = app.games.map.lock().unwrap();
        for t in tables.values_mut().filter(|t| t.place.eq_ignore_ascii_case(room)) {
            t.spectators.retain(|x| *x != user);
        }
        in_game.filter(|id| tables.get(id).is_some_and(|t| t.place.eq_ignore_ascii_case(room) && t.seat_of(user).is_none()))
    };
    if let Some(id) = drop_from {
        leave_game_room(app, id, user);
    }
}

/// Takes `user` out of a game table's voice room (kicked, left, stopped watching).
pub fn leave_game_room(app: &App, table: i64, user: i64) {
    let room = format!("game:{table}");
    if let Some((_, part)) = app.voice.room_of(user).filter(|(r, _)| *r == room) {
        if app.voice.remove(user, Some(part.gen), None).is_some() {
            app.voice.send(Cmd::Leave { user, gen: Some(part.gen) });
            broadcast_state(app, &room);
        }
    }
}

/// Are these two in one room right now?
pub fn same_room(app: &App, a: i64, b: i64) -> bool {
    app.voice.rooms.lock().unwrap().values().any(|r| r.parts.iter().any(|x| x.user == a) && r.parts.iter().any(|x| x.user == b))
}

/// Out of whatever room they are in (a guest whose visit ended, or whose rights changed).
pub fn leave_everything(app: &App, user: i64) {
    if let Some(room) = app.voice.remove(user, None, None) {
        app.voice.send(Cmd::Leave { user, gen: None });
        broadcast_state(app, &room);
        room_emptied(app, &room);
        app.hub.send_user(user, &event("voice.kicked", json!({"room": room, "by": ""})), None);
    }
}

/// A new username (5.3): the room someone is in, and their call, show it at once.
pub fn renamed(app: &App, user: i64, name: &str) {
    for c in app.voice.calls.lock().unwrap().values_mut() {
        if c.caller == user {
            c.caller_name = name.into();
        }
        if c.callee == user {
            c.callee_name = name.into();
        }
    }
    let rooms: Vec<String> = {
        let mut rooms = app.voice.rooms.lock().unwrap();
        let mut hit = Vec::new();
        for (key, r) in rooms.iter_mut() {
            for part in r.parts.iter_mut().filter(|p| p.user == user) {
                part.username = name.into();
                hit.push(key.clone());
            }
        }
        hit
    };
    for r in rooms {
        broadcast_state(app, &r);
    }
}

/// Writes finished stays to `voice_sessions` (minute job; karar 0047). Calls (`call:…`)
/// are not counted.
pub fn flush_sessions(app: &App) {
    let list: Vec<_> = std::mem::take(&mut *app.voice.ended.lock().unwrap());
    let list: Vec<_> = list.into_iter().filter(|(_, room, s, e)| !room.starts_with("call:") && e > s).collect();
    if list.is_empty() {
        return;
    }
    let c = app.db.lock().unwrap();
    for (u, room, s, e) in list {
        let _ = c.execute("INSERT INTO voice_sessions (user_id, room, start, end) VALUES (?1, ?2, ?3, ?4)", rusqlite::params![u, room, s, e]);
    }
}

/// Seconds people are in voice rooms right now (not yet written), per user.
pub fn live_seconds(app: &App) -> HashMap<i64, i64> {
    let now = crate::util::now_ms();
    let mut out = HashMap::new();
    for r in app.voice.rooms.lock().unwrap().values().filter(|r| !r.name.starts_with("call:")) {
        for p in &r.parts {
            *out.entry(p.user).or_insert(0) += (now - p.since) / 1000;
        }
    }
    out
}

/// Is anyone in this voice room right now?
pub fn room_occupied(app: &App, room: &str) -> bool {
    app.voice.rooms.lock().unwrap().values().any(|r| r.name.eq_ignore_ascii_case(room) && !r.parts.is_empty())
}

pub fn rooms_snapshot(app: &App) -> Value {
    let rooms = app.voice.rooms.lock().unwrap();
    Value::Array(
        rooms
            .values()
            .map(|r| {
                json!({"room": r.name, "participants": r.parts.iter().map(Part::to_json).collect::<Vec<_>>()})
            })
            .collect(),
    )
}

/// After permissions change: people in channel rooms who lost CONNECT (or VIEW) leave, and
/// people who lost SPEAK are muted by the server (they cannot unmute themselves, as after a
/// moderator's mute). Takes the database lock itself: call with it released.
pub fn recheck_perms(app: &App) {
    let parts: Vec<(String, i64, bool)> = {
        let rooms = app.voice.rooms.lock().unwrap();
        rooms
            .values()
            .filter(|r| call_id_of(&r.name).is_none() && !r.name.starts_with("game:"))
            .flat_map(|r| r.parts.iter().map(|p| (r.name.clone(), p.user, p.forced)))
            .collect()
    };
    if parts.is_empty() {
        return;
    }
    let verdicts: Vec<(String, i64, bool, bool, bool)> = {
        let c = app.db.lock().unwrap();
        parts
            .into_iter()
            .filter_map(|(room, user, forced)| {
                let ch = db::channel_by_name(&c, &room).ok().flatten()?;
                let p = crate::perms::channel(&c, &ch, user).ok()?;
                let connect = p & (crate::perms::VIEW | crate::perms::CONNECT) == crate::perms::VIEW | crate::perms::CONNECT;
                Some((room, user, connect, p & crate::perms::SPEAK != 0, forced))
            })
            .collect()
    };
    for (room, user, connect, speak, forced) in verdicts {
        if !connect {
            leave_room(app, &room, user);
        } else if !speak && !forced {
            app.voice.update_part(&room, user, |part| {
                part.forced = true;
                part.muted = true;
                part.speaking = false;
            });
            app.voice.send(Cmd::Mute { user, muted: true });
            broadcast_state(app, &room);
        }
    }
}

/// [`rooms_snapshot`] as `viewer` may see it (for `ready`), with the audience rule of
/// `broadcast_state`: a call's two people, a game table's audience, a channel's members
/// (`channels`: the names of the viewer's channels). Takes no database lock.
pub fn rooms_snapshot_for(app: &App, viewer: i64, channels: &std::collections::HashSet<String>) -> Value {
    let rooms: Vec<(String, Vec<Value>)> = {
        let rooms = app.voice.rooms.lock().unwrap();
        rooms.values().map(|r| (r.name.clone(), r.parts.iter().map(Part::to_json).collect())).collect()
    };
    let sees = |room: &str| -> bool {
        if let Some(id) = call_id_of(room) {
            return app.voice.calls.lock().unwrap().get(&id).is_some_and(|c| c.caller == viewer || c.callee == viewer);
        }
        if let Some(id) = room.strip_prefix("game:").and_then(|x| x.parse::<i64>().ok()) {
            return app.games.map.lock().unwrap().get(&id).is_some_and(|t| t.audience().contains(&viewer));
        }
        channels.contains(room)
    };
    Value::Array(rooms.into_iter().filter(|(name, _)| sees(name)).map(|(name, parts)| json!({"room": name, "participants": parts})).collect())
}

// ------------------------------------------------------------------ speaking, dead peers

/// The `magnupd-voice-ev` thread: everything the media thread reports that needs the room
/// list, the database or the connections.
fn notes(app: std::sync::Weak<App>, rx: mpsc::Receiver<Note>) {
    for note in rx {
        let Some(app) = app.upgrade() else { return };
        match note {
            Note::Speaking { user, gen, on } => {
                // Only the people in the room hear about it (4.0): `voice.speaking` to
                // those who understand it, the whole room state to older apps in the room.
                let found = {
                    let mut rooms = app.voice.rooms.lock().unwrap();
                    rooms.values_mut().find_map(|r| {
                        let p = r.parts.iter_mut().find(|p| p.user == user && p.gen == gen)?;
                        if p.speaking == on {
                            return None;
                        }
                        p.speaking = on;
                        let name = p.username.clone();
                        let live: Vec<&Part> = r.parts.iter().filter(|p| p.detached.is_none()).collect();
                        let new: Vec<u64> = live.iter().filter(|p| p.speaking_events).map(|p| p.conn).collect();
                        let old: Vec<u64> = live.iter().filter(|p| !p.speaking_events).map(|p| p.conn).collect();
                        let state = (!old.is_empty()).then(|| Value::Array(r.parts.iter().map(Part::to_json).collect()));
                        Some((r.name.clone(), name, new, old, state))
                    })
                };
                let Some((room, name, new, old, state)) = found else { continue };
                guest::send_conns(&app, &new, &event("voice.speaking", json!({"room": room, "user": name, "on": on})));
                if let Some(participants) = state {
                    app.hub.send_conns(&old, &event("voice.state", json!({"room": room, "participants": participants})));
                }
            }
            Note::Quality { user, gen, quality } => {
                // To the people in the room (4.2 `voice.quality`); older apps ignore it, and
                // `voice.state` carries the level from then on.
                let found = {
                    let mut rooms = app.voice.rooms.lock().unwrap();
                    rooms.values_mut().find_map(|r| {
                        let p = r.parts.iter_mut().find(|p| p.user == user && p.gen == gen)?;
                        if p.quality == Some(quality) {
                            return None;
                        }
                        p.quality = Some(quality);
                        let name = p.username.clone();
                        let to: Vec<u64> = r.parts.iter().filter(|p| p.detached.is_none()).map(|p| p.conn).collect();
                        Some((r.name.clone(), name, to))
                    })
                };
                let Some((room, name, to)) = found else { continue };
                guest::send_conns(&app, &to, &event("voice.quality", json!({"room": room, "user": name, "quality": quality.as_str()})));
            }
            Note::Dead { user, gen } => {
                // A participant waiting to resume keeps its place until its grace timer.
                let waiting = {
                    let rooms = app.voice.rooms.lock().unwrap();
                    rooms.values().any(|r| r.parts.iter().any(|p| p.user == user && p.gen == gen && p.detached.is_some()))
                };
                if waiting {
                    continue;
                }
                if let Some(room) = app.voice.remove(user, Some(gen), None) {
                    broadcast_state(&app, &room);
                    room_emptied(&app, &room);
                }
            }
        }
    }
}

// ------------------------------------------------------------------ one-to-one calls

/// Is connection `conn` (of login `session`) the device a side of a call talks on? The
/// side's session when it has one, else its connection.
fn side_device(side_session: Option<i64>, side_conn: u64, conn: u64, session: Option<i64>) -> bool {
    match side_session {
        Some(s) => session == Some(s),
        None => side_conn == conn,
    }
}

/// An answered call whose two people are not both in its room after the resume time is
/// over (4.2.1): the one who answered closed the app before joining, or the caller's
/// device that started it went away. Before, the other person waited alone for ever.
fn watch_answered(app: &Arc<App>, id: u64, at: i64) {
    let weak = Arc::downgrade(app);
    let wait = Duration::from_secs(app.voice.cfg.resume_seconds.max(1));
    tokio::spawn(async move {
        tokio::time::sleep(wait).await;
        let Some(app) = weak.upgrade() else { return };
        let Some((caller, callee)) = app.voice.calls.lock().unwrap().get(&id).filter(|c| c.answered == Some(at)).map(|c| (c.caller, c.callee)) else { return };
        let room = format!("call:{id}");
        let both = {
            let rooms = app.voice.rooms.lock().unwrap();
            rooms.get(&room).is_some_and(|r| r.parts.iter().any(|p| p.user == caller) && r.parts.iter().any(|p| p.user == callee))
        };
        if !both {
            tracing::info!("arama {id}: cevaplandı ama iki taraf odaya gelmedi");
            end_call(&app, id, "ended");
        }
    });
}

/// A call ends as soon as one of the two leaves its room.
fn room_emptied(app: &App, room: &str) {
    let Some(id) = call_id_of(room) else { return };
    let answered = app.voice.calls.lock().unwrap().get(&id).map(|c| c.answered.is_some());
    if answered.is_some() {
        tracing::info!("arama {id}: bir taraf odadan çıktı (ayrıldı, bağlantısı düştü ya da süresi doldu)");
    }
    match answered {
        Some(true) => end_call(app, id, "ended"),
        // The caller left the room while it was still ringing: they stopped calling.
        Some(false) => end_call(app, id, "cancelled"),
        None => {}
    }
}

fn call_json(c: &Call) -> Value {
    let mut v = json!({"id": c.id, "room": format!("call:{}", c.id), "from": c.caller_name, "to": c.callee_name, "video": c.video});
    if let Some(g) = &c.guest {
        v["guest"] = guest::guest_json(g);
    }
    v
}

/// Ends a call (if it still exists): tells both sides, takes them out of the room and
/// writes a short record into their private conversation.
fn end_call(app: &App, id: u64, reason: &str) {
    let Some(call) = app.voice.calls.lock().unwrap().remove(&id) else { return };
    let secs = call.answered.map(|at| (crate::util::now_ms() - at).max(0) / 1000);
    tracing::info!("arama {id} bitti: {reason}{}", secs.map(|s| format!(", {s} s konuşuldu")).unwrap_or_default());
    let room = format!("call:{id}");
    // Only the call's own room: someone who is in another voice room stays there.
    for u in [call.caller, call.callee] {
        if let Some((_, part)) = app.voice.room_of(u).filter(|(r, _)| *r == room) {
            if app.voice.remove(u, Some(part.gen), None).is_some() {
                app.voice.send(Cmd::Leave { user: u, gen: Some(part.gen) });
            }
        }
    }
    let frame = event("call.state", json!({"id": id, "room": room, "state": "ended", "reason": reason}));
    guest::send_users(app, &[call.caller, call.callee], &frame);
    if let Some(g) = &call.guest {
        guest::log(app, &call, g, reason);
        return;
    }
    if call.answered.is_none() {
        // 4.2.2: also the callee's phones that were online when it started ringing (they
        // rang over their connection, so no push went to them) and are not online now: the
        // connection dropped or was put to sleep while it rang, and this `call.state` above
        // cannot reach them. Without the push their notification kept ringing until it
        // timed out, as if the call went on. A phone that never rang drops it quietly.
        let mut phones = call.pushed.clone();
        for ph in crate::api::push::call_targets(app, call.callee, call.caller) {
            if !phones.iter().any(|x| x.id == ph.id) {
                phones.push(ph);
            }
        }
        crate::api::push::call_end(app, id, reason, &phones);
    }
    // Rendered in each reader's language (crate::i18n); every translation starts with 📞
    // (db::has_written_to skips these lines by that prefix).
    let video = if call.video { "true" } else { "false" };
    let text = match (reason, call.answered) {
        (_, Some(at)) => {
            let secs = ((crate::util::now_ms() - at).max(0) / 1000) as u64;
            tx!("call.log.ended", video = video, duration = format!("{}:{:02}", secs / 60, secs % 60))
        }
        ("declined", None) => tx!("call.log.declined", video = video),
        _ => tx!("call.log.missed", video = video),
    };
    if let Err(e) = crate::api::post_dm_notice(app, call.caller, call.callee, &text) {
        tracing::debug!("arama kaydı yazılamadı: {}", e.msg);
    }
}

pub async fn call(app: &Arc<App>, conn: &mut Conn, m: &str, p: &Value) -> R {
    let v = &app.voice;
    if !v.running() {
        return Err(ApiError::new(code::BAD_REQUEST, tx!("error.calls_off")));
    }
    let me = conn.user.clone().ok_or_else(|| ApiError::new(code::UNAUTHORIZED, tx!("error.login_first")))?;
    let busy = |user: i64| v.calls.lock().unwrap().values().any(|c| c.caller == user || c.callee == user);
    match m {
        // An agent and the visitor of a conversation (5.0).
        "call.start" if p.get("conversation").is_some() => guest::start(app, conn, &me, p),
        "call.start" => {
            let name = p.get("user").and_then(Value::as_str).unwrap_or("").trim_start_matches('@').to_string();
            let video = p.get("video").and_then(Value::as_bool).unwrap_or(false);
            let other = {
                let c = app.db.lock().unwrap();
                db::user_by_name(&c, &name)?.filter(|u| u.verified && u.kind == "user")
            }
            .ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_user_named", user = name)))?;
            if other.id == me.id {
                return Err(ApiError::new(code::BAD_REQUEST, tx!("error.cannot_call_self")));
            }
            {
                // Blocks and the other person's call setting (karar 0042). Someone who is
                // blocked hears the same as for "nobody".
                let c = app.db.lock().unwrap();
                if db::has_blocked(&c, me.id, other.id)? {
                    return Err(ApiError::new(code::FORBIDDEN, tx!("error.you_blocked")));
                }
                let allowed = !db::has_blocked(&c, other.id, me.id)?
                    && match db::call_policy(&c, other.id)?.as_str() {
                        "nobody" => false,
                        "contacts" => db::has_written_to(&c, other.id, me.id)?,
                        _ => true,
                    };
                if !allowed {
                    return Err(ApiError::new(code::FORBIDDEN, tx!("error.not_taking_calls", user = other.username)));
                }
            }
            if busy(me.id) {
                return Err(ApiError::new(code::CONFLICT, tx!("error.already_in_call")));
            }
            if busy(other.id) {
                return Err(ApiError::new(code::CONFLICT, tx!("error.in_another_call", user = other.username)));
            }
            // 4.0: the other person need not be online; their phones get a call
            // notification. Someone with neither a connection nor a phone cannot be reached.
            let online = app.hub.is_online(other.id);
            let phones = crate::api::push::call_targets(app, other.id, me.id);
            if !online && phones.is_empty() {
                return Err(ApiError::new(code::NOT_FOUND, tx!("error.not_online", user = other.username)));
            }
            {
                let now = crate::util::now_ms();
                let mut starts = v.call_starts.lock().unwrap();
                starts.retain(|_, l| l.last().is_some_and(|t| now - t < 60_000));
                let list = starts.entry(me.id).or_default();
                list.retain(|t| now - t < 60_000);
                if list.len() >= CALLS_PER_MINUTE {
                    return Err(ApiError::new(code::RATE_LIMITED, tx!("error.calling_too_often")));
                }
                list.push(now);
            }
            let call_phones = phones.clone();
            let id = v.call_seq.fetch_add(1, Ordering::SeqCst) + 1;
            let mut call = Call {
                id,
                caller: me.id,
                callee: other.id,
                caller_name: me.username.clone(),
                callee_name: other.username.clone(),
                video,
                answered: None,
                caller_session: conn.session,
                caller_conn: conn.id,
                callee_session: None,
                callee_conn: 0,
                pushed: vec![],
                guest: None,
            };
            let j = call_json(&call);
            if !phones.is_empty() {
                let from_name = {
                    let c = app.db.lock().unwrap();
                    db::user_by_id(&c, me.id).ok().flatten().map(|u| u.display_name).filter(|d| !d.is_empty()).unwrap_or_else(|| me.username.clone())
                };
                crate::api::push::call_ring(app, id, &me.username, &from_name, video, &phones);
                call.pushed = phones;
            }
            v.calls.lock().unwrap().insert(id, call);
            app.hub.send_user(other.id, &event("call.ringing", j.clone()), None);
            // Mine on other devices: show "calling…" there too.
            app.hub.send_user(me.id, &event("call.state", json!({"id": id, "room": format!("call:{id}"), "state": "ringing", "to": other.username, "video": video})), Some(conn.id));
            let weak = Arc::downgrade(app);
            let ring = Duration::from_secs(v.cfg.ring_seconds.max(1));
            tokio::spawn(async move {
                tokio::time::sleep(ring).await;
                let Some(app) = weak.upgrade() else { return };
                let ringing = app.voice.calls.lock().unwrap().get(&id).is_some_and(|c| c.answered.is_none());
                if ringing {
                    end_call(&app, id, "missed");
                }
            });
            let mut j = j;
            j["online"] = json!(online);
            // 4.2: can any of their phones be rung while the app is closed? False when they
            // have none, or when every one of them is known to be out of reach (the push
            // gateway has no Firebase key, …): the caller's app can say so.
            let reachable = |ph: &crate::api::push::Phone| !matches!(crate::api::push::call_push_status(app, &ph.kind), "no_gateway" | "no_fcm" | "no_wns" | "unreachable");
            j["push"] = json!(call_phones.iter().any(reachable));
            Ok(j)
        }
        "call.accept" | "call.decline" | "call.end" => {
            let id = p.get("id").and_then(Value::as_u64).ok_or_else(|| ApiError::new(code::BAD_REQUEST, tx!("error.field_required", key = "id")))?;
            let call = v.calls.lock().unwrap().get(&id).cloned().ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_call")))?;
            if call.caller != me.id && call.callee != me.id {
                return Err(ApiError::new(code::NOT_FOUND, tx!("error.no_such_call")));
            }
            match m {
                "call.accept" => {
                    // Checked and set under one lock: two devices answering at once must not
                    // both get the call.
                    let took = match v.calls.lock().unwrap().get_mut(&id) {
                        Some(c) if c.callee == me.id && c.answered.is_none() => {
                            let at = crate::util::now_ms();
                            c.answered = Some(at);
                            c.callee_session = conn.session;
                            c.callee_conn = conn.id;
                            Some(at)
                        }
                        // The same device asking again (a second tap, or its reply was lost
                        // with the connection and it asks again from the new one): it has
                        // the call already. Another connection of the session that is still
                        // open (a second browser tab) does not.
                        Some(c)
                            if c.callee == me.id
                                && c.answered.is_some()
                                && (c.callee_conn == conn.id || (c.callee_session.is_some() && c.callee_session == conn.session && !app.hub.conn_open(c.callee_conn))) =>
                        {
                            c.callee_conn = conn.id;
                            return Ok(json!({"room": format!("call:{id}"), "video": c.video}));
                        }
                        _ => None,
                    };
                    let Some(at) = took else {
                        return Err(ApiError::new(code::CONFLICT, tx!("error.call_cannot_answer")));
                    };
                    // The caller's device that started the call goes on with it; the caller's
                    // other devices stop showing "calling…" (4.2.1: they joined the room on
                    // `active` and pushed the first device out of the call).
                    let st = event("call.state", json!({"id": id, "room": format!("call:{id}"), "state": "active"}));
                    let elsewhere = event("call.state", json!({"id": id, "room": format!("call:{id}"), "state": "answered_elsewhere"}));
                    let (mine, others): (Vec<_>, Vec<_>) =
                        app.hub.conns_of(call.caller).into_iter().partition(|(c, s)| side_device(call.caller_session, call.caller_conn, *c, *s));
                    app.hub.send_conns(&mine.iter().map(|x| x.0).collect::<Vec<_>>(), &st);
                    app.hub.send_conns(&others.iter().map(|x| x.0).collect::<Vec<_>>(), &elsewhere);
                    watch_answered(app, id, at);
                    // The callee's other devices stop ringing, phones included.
                    app.hub.send_user(me.id, &event("call.state", json!({"id": id, "room": format!("call:{id}"), "state": "answered_elsewhere"})), Some(conn.id));
                    let mut others: Vec<_> = call.pushed.iter().filter(|ph| ph.session != conn.session).cloned().collect();
                    // Also the phones that rang over a connection which has dropped since
                    // (as in `end_call`): `answered_elsewhere` above cannot reach them, and
                    // without the push their notification rang on after the answer.
                    for ph in crate::api::push::call_targets(app, me.id, call.caller) {
                        if ph.session != conn.session && !others.iter().any(|x| x.id == ph.id) {
                            others.push(ph);
                        }
                    }
                    if !others.is_empty() {
                        crate::api::push::call_end(app, id, "answered_elsewhere", &others);
                    }
                    // The caller may already be in the room (joined while it rang).
                    broadcast_state(app, &format!("call:{id}"));
                    Ok(json!({"room": format!("call:{id}"), "video": call.video}))
                }
                "call.decline" => {
                    end_call(app, id, if call.answered.is_none() && call.callee == me.id { "declined" } else { "ended" });
                    Ok(json!({}))
                }
                _ => {
                    end_call(app, id, if call.answered.is_none() { "cancelled" } else { "ended" });
                    Ok(json!({}))
                }
            }
        }
        _ => Err(ApiError::new(code::BAD_REQUEST, tx!("error.unknown_method", method = m))),
    }
}

// ------------------------------------------------------------------ media side

/// What one layer of an incoming picture (or the one stream without simulcast) delivers.
#[derive(Clone, Copy, Default)]
struct LayerStat {
    /// When it last delivered a frame.
    seen: Option<Instant>,
    /// Bytes since `since`, and the smoothed bitrate measured over about a second.
    bytes: u64,
    since: Option<Instant>,
    bps: Option<u64>,
    /// Frames the layers below it delivered since its last one: the sender stopped it.
    behind: u32,
}

struct TrackIn {
    /// The sending client (its key) and person.
    origin: u64,
    origin_name: String,
    mid: Mid,
    kind: MediaKind,
    /// "audio", "camera" or "screen".
    label: String,
    /// Simulcast layers, lowest first (empty: one stream).
    rids: Vec<Rid>,
    /// One per layer (one entry without simulcast).
    layers: RefCell<Vec<LayerStat>>,
}

impl TrackIn {
    fn screen(&self) -> bool {
        self.label == "screen"
    }

    fn note(&self, layer: usize, bytes: usize, now: Instant) {
        let mut l = self.layers.borrow_mut();
        for s in l.iter_mut().skip(layer + 1) {
            s.behind = s.behind.saturating_add(1);
        }
        let Some(s) = l.get_mut(layer) else { return };
        // A camera layer that paused starts a fresh measurement. A shared screen sends a frame
        // when something on it changes (large ones, seconds apart): there the pauses count
        // (5.1.1; each frame alone, taken for a second's worth, looked like megabits).
        if !self.screen() && s.seen.is_none_or(|t| now.duration_since(t) > Duration::from_millis(500)) {
            s.since = None;
        }
        s.seen = Some(now);
        s.behind = 0;
        let start = *s.since.get_or_insert_with(|| {
            s.bytes = 0;
            now
        });
        let span = now.duration_since(start);
        if span >= Duration::from_secs(1) {
            // What came from `start` until before this frame; plus about 5 % for RTP headers
            // and extensions.
            let bps = s.bytes * 8 * 1050 / span.as_millis().max(1) as u64;
            s.bps = Some(match s.bps {
                Some(old) if span < Duration::from_secs(3) => (old * 3 + bps) / 4,
                _ => bps,
            });
            s.bytes = 0;
            s.since = Some(now);
        }
        s.bytes += bytes as u64;
    }

    /// Bitrate of a layer: measured, or the nominal value until a measurement exists. A
    /// screen's is never taken for less than [`SCREEN_LOW`] or [`SCREEN_HIGH`]: what moves
    /// next has to get through in reasonable time.
    fn bps(&self, layer: usize) -> u64 {
        let measured = self.layers.borrow().get(layer).and_then(|s| s.bps);
        let of = self.rids.len();
        if self.screen() {
            let floor = if of > 1 && layer == 0 { SCREEN_LOW } else { SCREEN_HIGH };
            return measured.map_or(floor, |b| b.max(floor));
        }
        match measured {
            Some(b) if b >= 20_000 => b,
            _ => layer_bps(&self.label, layer, of),
        }
    }

    /// The layers arriving now, lowest first. A camera's delivered within two seconds. A
    /// screen where nothing moves delivers nothing at all, so its layers are measured against
    /// each other: one the sender stopped falls behind while a lower one goes on.
    fn arriving(&self, now: Instant) -> Vec<usize> {
        let l = self.layers.borrow();
        (0..l.len())
            .filter(|k| {
                l[*k].seen.is_some_and(|t| match self.screen() {
                    true => l[*k].behind < 5 || now.duration_since(t) < Duration::from_millis(700),
                    false => now.duration_since(t) < Duration::from_secs(2),
                })
            })
            .collect()
    }
}

/// What a shared screen's layers need at least, however little they send while nothing moves:
/// a new page of text is 50–100 KB in the small layer and 150–250 KB in the full one.
const SCREEN_LOW: u64 = 200_000;
const SCREEN_HIGH: u64 = 1_000_000;
/// Where the estimate of a viewer's link starts.
const START_BITRATE: u64 = 800_000;
/// The estimate at which a screen viewer's link needs no more probing, and what a screen is
/// sent at, at least, while nothing says that the link is full.
const SCREEN_ENOUGH: u64 = 2_500_000;
const SCREEN_START: u64 = 1_000_000;
/// A screen is paused for a viewer only when its link is full (`Client::tight`) and was too
/// small for it this long without a break. The estimate is low after every quiet stretch, not because the link is slow but
/// because little was sent; sending the picture is what raises it (5.1.1).
const SCREEN_SHORT: Duration = Duration::from_secs(4);

/// Nominal bitrate of a layer (bps), used until it is measured. Matches the encodings the
/// Magnup apps ask for (voice.dart); `of` 0 or 1 is a single stream.
fn layer_bps(label: &str, level: usize, of: usize) -> u64 {
    match (label, of, level) {
        ("screen", 0 | 1, _) => 2_000_000,
        ("screen", _, 0) => 500_000,
        ("screen", _, _) => 2_000_000,
        (_, 0 | 1, _) => 1_200_000,
        (_, 3, 0) | (_, 2, 0) => 150_000,
        (_, 3, 1) => 450_000,
        _ => 1_200_000,
    }
}

/// Opus at the apps' settings with headers, per audio line, for the budget: 40 kbit/s,
/// 64 with RED (a talking line then carries about 85, a silent one almost nothing).
fn audio_bps() -> u64 {
    if RED.load(Ordering::Relaxed) {
        64_000
    } else {
        40_000
    }
}

/// l < m < h; others after, by name.
fn rid_rank(r: &Rid) -> (u8, String) {
    let s = r.to_string();
    (match s.as_str() { "l" | "q" | "low" => 0, "m" | "medium" => 1, "h" | "f" | "high" => 2, _ => 3 }, s)
}

fn is_keyframe(d: &MediaData) -> bool {
    matches!(&d.codec_extra, CodecExtra::Vp8(e) if e.is_keyframe)
}

#[derive(Clone, Copy, PartialEq)]
enum OutState {
    ToOpen,
    Negotiating(Mid),
    Open(Mid),
}

struct TrackOut {
    track_in: Weak<TrackIn>,
    /// The sender and its line, copied so forwarding finds the line without upgrading.
    origin: u64,
    src_mid: Mid,
    video: bool,
    state: OutState,
    /// Video just opened: ask the sender for a keyframe so the picture starts at once.
    need_keyframe: bool,
    /// The layer being forwarded (index into `rids`; 0 without simulcast) and the one
    /// wanted. `None`: waiting for a keyframe.
    layer: Option<usize>,
    target: usize,
    /// When the wanted layer was last asked for a keyframe.
    target_asked: Option<Instant>,
    /// Keeps the timestamps continuous across layer switches: added to the sender's time.
    ts_offset: i64,
    last_ts: Option<u64>,
    /// Not forwarded: the viewer does not show it (`voice.layers` "off") / its link cannot
    /// carry it next to the audio (since when).
    off: bool,
    paused: Option<Instant>,
    /// A screen: since when its viewer's link has been too small for it ([`SCREEN_SHORT`]).
    short: Option<Instant>,
    /// A screen: how long the next pause lasts before it is tried again.
    rest: Duration,
    /// Audio: the last frames forwarded (RTP time, payload), newest last, sent again inside
    /// the next packets for a viewer that gets RED ([`RED_DEPTH`]).
    prev_audio: std::collections::VecDeque<(u64, Vec<u8>)>,
    /// Video: when the layer choice first saw it, and whether it was ever paused (the
    /// first seconds' grace, [`PICTURE_GRACE`], is once).
    started: Option<Instant>,
    ever_paused: bool,
}

impl TrackOut {
    fn new(t: &Rc<TrackIn>) -> TrackOut {
        TrackOut {
            track_in: Rc::downgrade(t),
            origin: t.origin,
            src_mid: t.mid,
            video: t.kind == MediaKind::Video,
            state: OutState::ToOpen,
            need_keyframe: false,
            layer: t.rids.is_empty().then_some(0),
            target: 0,
            target_asked: None,
            ts_offset: 0,
            last_ts: None,
            off: false,
            paused: None,
            short: None,
            rest: Duration::ZERO,
            prev_audio: std::collections::VecDeque::new(),
            started: None,
            ever_paused: false,
        }
    }

    fn mid(&self) -> Option<Mid> {
        match self.state {
            OutState::ToOpen => None,
            OutState::Negotiating(m) | OutState::Open(m) => Some(m),
        }
    }
}

struct Client {
    /// The stay's number (`Part::gen`): the key of this client.
    key: u64,
    user: i64,
    username: String,
    conn: u64,
    room: String,
    /// Interned room, for the room index.
    room_id: u32,
    rtc: Rtc,
    labels: HashMap<String, String>,
    allow: Allow,
    /// DTLS fingerprint of the client's peer connection.
    remote_fp: Option<String>,
    connected: bool,
    pending: Option<SdpPendingOffer>,
    muted: bool,
    /// When the microphone was muted (its audio still goes out for [`MUTE_GRACE`]).
    muted_at: Option<Instant>,
    tracks_in: Vec<Rc<TrackIn>>,
    tracks_out: Vec<TrackOut>,
    last_voice: Option<Instant>,
    speaking: bool,
    created: Instant,
    ice_lost: Option<Instant>,
    /// Last keyframe request sent upstream, per incoming video line and layer.
    keyframe_asked: HashMap<(Mid, Option<Rid>), Instant>,
    /// Requests that came too soon after the last one: sent when their time comes, unless a
    /// keyframe arrives first.
    keyframe_due: HashMap<(Mid, Option<Rid>), Instant>,
    /// What this viewer's link can take (TWCC estimate).
    estimate: Option<u64>,
    /// Its link was really too full lately: packets lost or held up on the way. The estimate
    /// alone does not say so; it also falls when little was sent, or on a hiccup (5.1.1).
    tight: Option<Instant>,
    /// Every other report only counts for `tight` ([`STATS_EVERY`]).
    odd: bool,
    /// The shortest round trip seen (ms).
    rtt_min: f32,
    /// What its link is known to have carried, and when the estimate was last put back to it.
    carried: u64,
    reset: Option<Instant>,
    /// Since when the estimate has been far below that.
    fell: Option<Instant>,
    /// When the layers were last chosen, and last moved up.
    allocated: Option<Instant>,
    upgraded: Option<Instant>,
    /// The viewer's wishes from `voice.layers`.
    caps: HashMap<(String, String), u8>,
    /// Queues signalling (4.0): may get offers before it is connected.
    early: bool,
    /// The reply to its latest `voice.offer` went out (offers must not overtake it).
    replied: bool,
    /// Its WebSocket is gone for now: no offers, no ICE timeout.
    detached: bool,
    /// The earliest timer of this client in the heap.
    scheduled: Option<Instant>,
    /// In the list of clients to drive.
    dirty: bool,
    /// Connection quality (4.2): smoothed loss (0..1) and round trip (ms), the level last
    /// reported, and a different level seen once (reported when seen twice in a row).
    link: Option<(f32, f32)>,
    quality: Option<Quality>,
    quality_next: Option<Quality>,
    quality_changed: bool,
    /// Diagnostics counters (4.2.3, `voice.diag`, the `voice:` log lines).
    diag: Diag,
}

impl Client {
    /// Whether this person's microphone should be heard now: may speak, not muted, connected.
    fn expects_audio(&self) -> bool {
        self.allow.speak && !self.muted && !self.detached && self.rtc.is_alive()
    }

    /// `voice.diag` "you": the counters plus what the server knows of the lines.
    fn diag_json(&self, now: Instant) -> Value {
        let mut v = self.diag.own_json(now);
        v["muted"] = json!(self.muted);
        v["may_speak"] = json!(self.allow.speak);
        v["lines_in"] = json!(self.tracks_in.iter().map(|t| json!({"mid": t.mid.to_string(), "label": t.label})).collect::<Vec<_>>());
        v["lines_out"] = json!(self
            .tracks_out
            .iter()
            .filter_map(|t| {
                let tin = t.track_in.upgrade()?;
                let state = match t.state {
                    OutState::ToOpen => "to_open",
                    OutState::Negotiating(_) => "negotiating",
                    OutState::Open(_) => "open",
                };
                Some(json!({"mid": t.mid().map(|m| m.to_string()), "user": tin.origin_name, "label": tin.label, "state": state}))
            })
            .collect::<Vec<_>>());
        v["pending_offer"] = json!(self.pending.is_some());
        v
    }

    /// The one-line log summary ("voice: user X in room R: …").
    fn log_line(&self, what: &str) -> String {
        format!("voice: user {} in room {}: {what}, muted={} may_speak={} {}", self.username, self.room, self.muted, self.allow.speak, self.diag.summary(Instant::now()))
    }

    /// A stats report of the peer connection (every [`STATS_EVERY`]).
    fn note_stats(&mut self, st: &str0m::stats::PeerStats) {
        let loss = st.ingress_loss_fraction.unwrap_or(0.0).max(st.egress_loss_fraction.unwrap_or(0.0)).clamp(0.0, 1.0);
        let rtt = st.rtt.map(|d| d.as_secs_f32() * 1000.0);
        if let Some(r) = rtt {
            self.rtt_min = self.rtt_min.min(r);
        }
        if st.egress_loss_fraction.unwrap_or(0.0) > 0.08 || rtt.is_some_and(|r| r > self.rtt_min + 120.0) {
            self.tight = Some(Instant::now());
        }
        // The level shown to people looks at every other report ([`STATS_EVERY`]).
        self.odd = !self.odd;
        if self.odd {
            return;
        }
        let (l, r) = match self.link {
            // Smoothed over about three reports: one bad second does not flip the level.
            Some((l0, r0)) => (l0 * 0.6 + loss * 0.4, rtt.map_or(r0, |r| r0 * 0.6 + r * 0.4)),
            None => (loss, rtt.unwrap_or(0.0)),
        };
        self.link = Some((l, r));
        // ICE lost: poor at once, whatever the numbers said.
        let level = if self.ice_lost.is_some() { Quality::Poor } else { Quality::of(l, r) };
        self.set_quality(level);
    }

    fn set_quality(&mut self, level: Quality) {
        if Some(level) == self.quality {
            self.quality_next = None;
            return;
        }
        // The first level, and a fall to poor, are told at once; other changes when seen twice.
        if self.quality.is_none() || level == Quality::Poor || self.quality_next == Some(level) {
            self.quality = Some(level);
            self.quality_next = None;
            self.quality_changed = true;
        } else {
            self.quality_next = Some(level);
        }
    }

    /// Asks this client's camera or screen encoder for a keyframe. A screen's keyframe is
    /// large (a whole sharp 1080p picture), so it is asked at most every 1.5 s; a camera's
    /// every 0.8 s (karar 0042).
    fn request_keyframe(&mut self, mid: Mid, rid: Option<Rid>, kind: KeyframeRequestKind) {
        let Some(t) = self.tracks_in.iter().find(|t| t.mid == mid) else { return };
        let screen = t.label == "screen";
        // A layer the sender does not have: ask its top one.
        let rid = if t.rids.is_empty() { None } else { rid.filter(|r| t.rids.contains(r)).or_else(|| t.rids.last().copied()) };
        let gap = Duration::from_millis(if screen { 1500 } else { 800 });
        if let Some(asked) = self.keyframe_asked.get(&(mid, rid)).filter(|t| t.elapsed() < gap) {
            tracing::debug!("ses: {} anahtar kare isteği bekliyor ({rid:?}, az önce istendi)", self.username);
            self.keyframe_due.insert((mid, rid), *asked + gap);
            return;
        }
        self.keyframe_due.remove(&(mid, rid));
        if let Some(mut w) = self.rtc.writer(mid) {
            if w.request_keyframe(rid, kind).is_ok() {
                tracing::debug!("ses: {} kişisinden anahtar kare istendi ({rid:?})", self.username);
                self.keyframe_asked.insert((mid, rid), Instant::now());
            }
        }
    }

    /// Chooses, for each picture this viewer receives, whether it is forwarded and which
    /// layer, from the viewer's link (TWCC estimate), the measured bitrate of each layer
    /// and the size the viewer shows the picture at (`voice.layers`).
    ///
    /// Audio first (karar 0012, 0053): the audio lines are taken off the budget, then every
    /// picture gets its lowest layer while the budget lasts, screens before cameras; a
    /// picture that does not fit is paused for this viewer. The rest goes up in the same
    /// order. Only layers actually arriving count (a sender's encoder drops its top layers
    /// when its own link or CPU is short). Returns the keyframe requests the changes need:
    /// (sender, line, layer).
    fn allocate(&mut self, now: Instant) -> Vec<(u64, Mid, Option<Rid>)> {
        if self.allocated.is_some_and(|t| now.duration_since(t) < Duration::from_millis(1000)) {
            return vec![];
        }
        self.allocated = Some(now);
        struct Pick {
            out: usize,
            t: Rc<TrackIn>,
            /// Layers arriving now (indices into `t.layers`), lowest first.
            avail: Vec<usize>,
            /// Highest position in `avail` the viewer wants.
            cap: usize,
            /// Chosen position in `avail`; None: paused.
            at: Option<usize>,
        }
        let tight = self.tight.is_some_and(|t| now.duration_since(t) < Duration::from_secs(5));
        let mut audio = 0u64;
        let mut picks: Vec<Pick> = Vec::new();
        for (i, o) in self.tracks_out.iter_mut().enumerate() {
            if !matches!(o.state, OutState::Open(_)) {
                continue;
            }
            let Some(t) = o.track_in.upgrade() else { continue };
            if t.kind == MediaKind::Audio {
                audio += 1;
                continue;
            }
            let wish = self.caps.get(&(t.origin_name.to_lowercase(), t.label.clone())).copied();
            if wish == Some(LAYER_OFF) {
                if !o.off {
                    o.off = true;
                    o.layer = None;
                }
                continue;
            }
            o.off = false;
            let avail = t.arriving(now);
            if avail.is_empty() {
                continue;
            }
            let top = t.layers.borrow().len() - 1;
            let wish = match wish {
                // Caps are l/m/h; a screen has only l/h.
                Some(c) if t.rids.len() == 2 => usize::from(c >= 2),
                Some(c) => (c as usize).min(top),
                None => top,
            };
            let cap = avail.iter().rposition(|x| *x <= wish).unwrap_or(0);
            picks.push(Pick { out: i, t, avail, cap, at: Some(0) });
        }
        if picks.is_empty() {
            // Sound only: nothing to probe for. str0m pads up to the desired rate with
            // filler packets; at the audio budget that was ~70 kbit/s of padding to every
            // listener of a voice call (more than the voice itself, and all of it in DTX
            // silence), extra load on exactly the weak links where calls break up.
            let mut bwe = self.rtc.bwe();
            bwe.set_current_bitrate(Bitrate::bps(audio * audio_bps()));
            bwe.set_desired_bitrate(Bitrate::ZERO);
            return vec![];
        }
        picks.sort_by_key(|p| if p.t.label == "screen" { 0 } else { 1 });
        let bps = |p: &Pick, at: usize| p.t.bps(p.avail[at]);
        // A screen's viewer: an estimate that fell far below what the link carried, with
        // nothing lost or held up, is a mistake (long quiet stretches and bursts mislead it)
        // that would take it half a minute to grow out of. It starts again from there.
        if let Some(est) = self.estimate.filter(|_| picks.iter().any(|p| p.t.screen())) {
            let low = est * 2 < self.carried;
            if !low || tight {
                self.fell = None;
            }
            // A link that really shrank says so (losses, delay) within two reports.
            let sure = self.reset.is_none() || now.duration_since(*self.fell.get_or_insert(now)) > STATS_EVERY * 2;
            if tight {
                self.carried = self.carried.min(est);
            } else if low && !sure {
                // Wait and see.
            } else if low && self.reset.is_none_or(|t| now.duration_since(t) > Duration::from_secs(8)) {
                tracing::debug!("ses: {} hat tahmini {est} → {}", self.username, self.carried);
                self.rtc.bwe().reset(Bitrate::bps(self.carried));
                self.estimate = Some(self.carried);
                self.reset = Some(now);
            } else {
                self.carried = self.carried.max(est.min(SCREEN_ENOUGH));
            }
        }
        match self.estimate {
            None => {
                // No estimate yet: start low (pictures appear at once), and if the
                // viewer never reports one (no TWCC), give the full quality after 4 s.
                if now.duration_since(self.created) > Duration::from_secs(4) {
                    for p in &mut picks {
                        p.at = Some(p.cap);
                    }
                }
            }
            Some(est) => {
                let mut budget = (est as f64 * 0.9) as i64 - (audio * audio_bps()) as i64;
                // Lowest layers first, while they fit. A paused picture comes back with
                // 15 % headroom and not sooner than 3 s after it was paused.
                for p in picks.iter_mut() {
                    let need = bps(p, 0) as i64;
                    let o = &mut self.tracks_out[p.out];
                    let paused = o.paused;
                    let fresh = !o.ever_paused && now.duration_since(*o.started.get_or_insert(now)) < PICTURE_GRACE;
                    let mut fits = match paused {
                        Some(t) => budget >= need + need * 15 / 100 && now.duration_since(t) > Duration::from_secs(3),
                        None => fresh || budget >= need,
                    };
                    if p.t.screen() {
                        if (fits && paused.is_none()) || !tight {
                            // Paused, and the link is quiet again: tried again, after a longer
                            // rest each time it did not fit.
                            o.short = None;
                            fits |= paused.is_none_or(|t| {
                                let rested = now.duration_since(t);
                                rested > o.rest * 3 || (rested > o.rest && budget * 3 >= need * 2)
                            });
                        } else if paused.is_none() {
                            // Full, and not even two thirds of it fit: the voice suffers.
                            let hold = if budget * 3 < need * 2 { SCREEN_SHORT / 4 } else { SCREEN_SHORT };
                            fits = now.duration_since(*o.short.get_or_insert(now)) < hold;
                        }
                    }
                    if fits {
                        budget -= need;
                    } else {
                        p.at = None;
                    }
                }
                let may_upgrade = self.upgraded.is_none_or(|t| now.duration_since(t) > Duration::from_secs(3));
                let mut moved_up = false;
                loop {
                    let mut changed = false;
                    for p in picks.iter_mut() {
                        let Some(at) = p.at else { continue };
                        if at >= p.cap {
                            continue;
                        }
                        let next = at + 1;
                        let extra = bps(p, next) as i64 - bps(p, at) as i64;
                        // (A step up that waits for its keyframe counts as made: taken back
                        // after a second and tried again later, it never happened with a
                        // sender that was slow to answer; 5.1.1.)
                        let o = &self.tracks_out[p.out];
                        let current = o.layer.map(|l| l.max(o.target)).and_then(|l| p.avail.iter().position(|x| *x == l)).unwrap_or(0);
                        // Going above what is sent now needs 15 % headroom and a pause
                        // since the last step up, so the picture does not flap.
                        let up = next > current;
                        let needed = if up { extra + extra * 15 / 100 } else { extra };
                        if budget >= needed && (!up || may_upgrade) {
                            budget -= extra;
                            p.at = Some(next);
                            changed = true;
                            moved_up |= up;
                        }
                    }
                    if !changed {
                        break;
                    }
                }
                if moved_up {
                    self.upgraded = Some(now);
                }
                for p in picks.iter_mut().filter(|p| p.t.screen()) {
                    let Some(at) = p.at else { continue };
                    let o = &self.tracks_out[p.out];
                    let sent = o.layer.map(|l| l.max(o.target)).and_then(|l| p.avail.iter().position(|x| *x == l)).unwrap_or(0).min(p.cap);
                    if at >= sent {
                        continue;
                    }
                    // Only a link that is really full takes the full layer away: every change
                    // costs a whole picture.
                    if !tight {
                        p.at = Some(sent);
                    }
                }
            }
        }
        let mut asks = Vec::new();
        let (mut current_bps, mut desired_bps) = (audio * audio_bps(), audio * audio_bps());
        for p in &picks {
            desired_bps += bps(p, p.cap);
            let o = &mut self.tracks_out[p.out];
            let Some(at) = p.at else {
                if o.paused.is_none() {
                    tracing::debug!("ses: {} için {}|{} duraklatıldı (tahmin {:?})", self.username, p.t.origin_name, p.t.label, self.estimate);
                    o.ever_paused = true;
                    o.paused = Some(now);
                    o.short = None;
                    o.rest = (o.rest * 2).clamp(Duration::from_secs(10), Duration::from_secs(40));
                    o.layer = None;
                }
                continue;
            };
            if o.paused.is_some() {
                tracing::debug!("ses: {} için {}|{} sürüyor (tahmin {:?})", self.username, p.t.origin_name, p.t.label, self.estimate);
            }
            o.paused = None;
            let want = p.avail[at];
            if o.target != want {
                tracing::debug!("ses: {} için {}|{} katman {} → {} (tahmin {:?})", self.username, p.t.origin_name, p.t.label, o.target, want, self.estimate);
            }
            current_bps += p.t.bps(o.layer.unwrap_or(want));
            let waiting = o.layer != Some(want);
            let ask_again = o.target_asked.is_none_or(|a| now.duration_since(a) > Duration::from_millis(1200));
            if o.target != want || (waiting && ask_again) {
                o.target = want;
                o.target_asked = Some(now);
                asks.push((p.t.origin, p.t.mid, p.t.rids.get(want).copied()));
            }
        }
        let mut bwe = self.rtc.bwe();
        bwe.set_current_bitrate(Bitrate::bps(current_bps));
        // str0m pads (probes) up to min(estimate, desired). Padding up to the whole estimate
        // kept a link full to its limit: on a 1 Mbit/s link the padding (~400 kbit/s) and the
        // picture together overflowed the router's queue at every keyframe (freezes of 3–4 s,
        // docs/MEDYA-TESTLERI.md). Probing stays below 85 % of the estimate; the estimate still
        // grows from there and the picture still steps up.
        let mut wanted = desired_bps + desired_bps / 10;
        // A screen (5.1.1): a new page goes out at the speed of the link, not at the screen's
        // average (almost nothing while it stands still). The link is probed until it is known
        // to carry that, then left alone.
        let mut least = current_bps;
        if let Some(p) = picks.iter().find(|p| p.t.screen()) {
            let est = self.estimate.unwrap_or(0);
            let age = self.tracks_out[p.out].started.map_or(Duration::ZERO, |t| now.duration_since(t));
            let start = if age < PICTURE_GRACE || !tight { SCREEN_START } else { 0 };
            least = current_bps.max(start);
            bwe.set_current_bitrate(Bitrate::bps(least.max(est * 90 / 100)));
            wanted = if est < SCREEN_ENOUGH { wanted.max(SCREEN_ENOUGH) } else { 0 };
        }
        let probe_cap = self.estimate.map_or(wanted, |e| (e * 85 / 100).max(least));
        bwe.set_desired_bitrate(Bitrate::bps(wanted.min(probe_cap)));
        asks
    }

    /// Should the server offer its new lines now?
    fn wants_negotiation(&self) -> bool {
        (self.connected || self.early)
            && self.replied
            && !self.detached
            && self.pending.is_none()
            && self.rtc.is_alive()
            && self.tracks_out.iter().any(|t| t.state == OutState::ToOpen && t.track_in.strong_count() > 0)
    }
}

/// What a client's output means for the others.
enum Prop {
    TrackOpen(Rc<TrackIn>),
    Media(Box<MediaData>),
    /// Someone needs a keyframe from `origin`'s line `mid` (layer `rid`).
    Keyframe { origin: u64, mid: Mid, rid: Option<Rid>, kind: KeyframeRequestKind },
}

/// Audio packets held back to put reordered packets in order: none (4.2). str0m's default
/// (15) stopped a voice for about 300 ms after one lost packet and then played the held
/// packets at once; 4.0's 3 still held 60 ms after every loss, a burst the listener's
/// jitter buffer answered by growing (more delay, and time-stretched, "robotic" sound).
/// Measured with `voice_bench loss` (docs/GORUSMELER-4-2.md): at 10 % loss delay p99
/// 60 → 3 ms, jitter 4.3 → 0.2 ms, gaps over 100 ms 7 → 0. Opus packets stand alone and
/// the listener's jitter buffer orders by timestamp, so a late packet is passed on late
/// (0 lets str0m emit it) rather than waited for.
const REORDER_AUDIO: usize = 0;
/// Video waits longer: a lost packet is retransmitted (NACK/RTX), and giving up early
/// breaks the picture until the next keyframe, which costs far more.
const REORDER_VIDEO: usize = 30;
/// A simulcast layer that delivered nothing for this long counts as stopped.
const LAYER_STALE: Duration = Duration::from_millis(400);
/// A picture that just opened for a viewer gets its lowest layer for this long whatever the
/// bandwidth estimate says (the estimate starts near the audio rate: pictures came 3 s late).
const PICTURE_GRACE: Duration = Duration::from_secs(5);
/// How old a forwarded video packet may be and still be sent again on a NACK.
const RTX_MAX_AGE: Duration = Duration::from_millis(1000);
/// How often a peer connection's round trip and loss are looked at for the connection quality
/// shown (str0m reports them twice as often, see `Client::tight`).
const STATS_EVERY: Duration = Duration::from_secs(2);

fn new_rtc(addr: SocketAddr, tcp: bool) -> Rtc {
    // BWE: the estimate of what each viewer's link can take chooses its simulcast layers.
    let mut b = Rtc::builder()
        .set_ice_lite(true)
        .clear_codecs()
        .enable_vp8(true)
        .enable_bwe(Some(Bitrate::bps(START_BITRATE)))
        .set_reordering_size_audio(REORDER_AUDIO)
        .set_reordering_size_video(REORDER_VIDEO)
        // Round trip and loss for the connection quality (4.2).
        .set_stats_interval(Some(STATS_EVERY / 2));
    // Opus as str0m's default, plus `usedtx=1`: we ask senders for discontinuous
    // transmission, so a silent microphone sends a packet every 400 ms instead of 50 a
    // second (browsers and libwebrtc honour the receiver's usedtx).
    b.codec_config().add_config(
        111.into(),
        None,
        Codec::Opus,
        Frequency::FORTY_EIGHT_KHZ,
        Some(2),
        FormatParams { min_p_time: Some(10), use_inband_fec: Some(true), use_dtx: Some(true), ..Default::default() },
    );
    // 4.2.1: redundant audio (RFC 2198). Browsers and libwebrtc send and play it; the SDP
    // text gets its `fmtp` and the first place on audio lines in `with_red`.
    if RED.load(Ordering::Relaxed) {
        b.codec_config().add_config(RED_PT.into(), None, Codec::Red, Frequency::FORTY_EIGHT_KHZ, Some(2), FormatParams::default());
    }
    let mut rtc = b.build();
    // For testing the TCP path: announce no UDP candidate.
    let tcp_only = tcp && std::env::var_os("MAGNUPD_ICE_TCP_ONLY").is_some();
    if !tcp_only {
        if let Ok(c) = Candidate::host(addr, "udp") {
            rtc.add_local_candidate(c);
        }
    }
    if tcp {
        if let Ok(c) = Candidate::host(addr, "tcp") {
            rtc.add_local_candidate(c);
        }
    }
    rtc
}

/// The media thread's state: every peer connection, with indexes so that a packet or a
/// timer touches only the clients it concerns.
struct Sfu {
    clients: HashMap<u64, Client>,
    by_user: HashMap<i64, u64>,
    /// Where packets come from (TCP?, address) → client; checked with `Rtc::accepts`.
    by_addr: HashMap<(bool, SocketAddr), u64>,
    /// The server's ICE username fragment of each peer connection → client: a packet from
    /// a new address is checked only by the client its ICE check names (no scan over all).
    by_ufrag: HashMap<String, u64>,
    room_ids: HashMap<String, u32>,
    next_room: u32,
    members: HashMap<u32, Vec<u64>>,
    /// Timers of the clients (lazy: an entry is stale unless it matches `scheduled`).
    timers: BinaryHeap<Reverse<(Instant, u64)>>,
    dirty: Vec<u64>,
    props: Vec<(u64, Prop)>,
    udp: UdpSocket,
    tcp: TcpOut,
    addr: SocketAddr,
    with_tcp: bool,
    notes: mpsc::Sender<Note>,
}

fn run(app: std::sync::Weak<App>, udp: UdpSocket, tcp: TcpOut, with_tcp: bool, addr: SocketAddr, rx: mpsc::Receiver<Cmd>, notes: mpsc::Sender<Note>) {
    let mut s = Sfu {
        clients: HashMap::new(),
        by_user: HashMap::new(),
        by_addr: HashMap::new(),
        by_ufrag: HashMap::new(),
        room_ids: HashMap::new(),
        next_room: 0,
        members: HashMap::new(),
        timers: BinaryHeap::new(),
        dirty: Vec::new(),
        props: Vec::new(),
        udp,
        tcp,
        addr,
        with_tcp,
        notes,
    };
    let mut house = Instant::now();
    let mut batch: Vec<Cmd> = Vec::with_capacity(256);
    loop {
        // Wait for a packet or command, or until a client's timer or the housekeeping is due.
        let due = s.timers.peek().map(|r| r.0 .0).unwrap_or(house).min(house);
        let wait = due.saturating_duration_since(Instant::now());
        let first = if wait.is_zero() {
            match rx.try_recv() {
                Ok(c) => Some(c),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => return,
            }
        } else {
            match rx.recv_timeout(wait) {
                Ok(c) => Some(c),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        };
        let Some(app) = app.upgrade() else { return };
        batch.extend(first);
        while batch.len() < 256 {
            match rx.try_recv() {
                Ok(c) => batch.push(c),
                Err(_) => break,
            }
        }
        for cmd in batch.drain(..) {
            match cmd {
                Cmd::Packet { proto, source, data } => {
                    PACKETS_QUEUED.fetch_sub(1, Ordering::Relaxed);
                    s.packet(proto, source, &data)
                }
                other => s.command(other),
            }
        }
        let now = Instant::now();
        s.fire_timers(now);
        if now >= house {
            s.housekeeping(now);
            house = now + Duration::from_millis(50);
        }
        s.flush(&app);
    }
}

impl Sfu {
    fn mark(&mut self, key: u64) {
        if let Some(c) = self.clients.get_mut(&key) {
            if !c.dirty {
                c.dirty = true;
                self.dirty.push(key);
            }
        }
    }

    fn packet(&mut self, proto: Protocol, source: SocketAddr, data: &[u8]) {
        let Ok(contents) = data.try_into() else { return };
        let input = Input::Receive(Instant::now(), Receive { proto, source, destination: self.addr, contents });
        let tcp = proto == Protocol::Tcp;
        let hit = self.by_addr.get(&(tcp, source)).copied().filter(|k| self.clients.get(k).is_some_and(|c| c.rtc.accepts(&input)));
        let key = match hit {
            Some(k) => k,
            None => {
                // A new address (the first ICE check, a network change): only an ICE check
                // can introduce it, and only the client whose username it names is asked.
                let Some(k) = stun_local_ufrag(data).and_then(|u| self.by_ufrag.get(u)).copied().filter(|k| self.clients.get(k).is_some_and(|c| c.rtc.accepts(&input))) else { return };
                if self.by_addr.len() > 4 * self.clients.len() + 64 {
                    let clients = &self.clients;
                    self.by_addr.retain(|_, k| clients.contains_key(k));
                }
                self.by_addr.insert((tcp, source), k);
                k
            }
        };
        let Some(c) = self.clients.get_mut(&key) else { return };
        c.diag.note_packet(tcp, source, data);
        if let Err(e) = c.rtc.handle_input(input) {
            tracing::debug!("ses: girdi hatası: {e:?}");
            c.rtc.disconnect();
        }
        // Let ICE/DTLS state move on before the next packet (a DTLS hello right after the
        // STUN check is only accepted once ICE has seen it).
        drive(c, &self.udp, &self.tcp, &mut self.props, &mut self.timers);
    }

    /// Runs the timers that were due when the pass started (4.0.1). str0m answers with its
    /// last time ("now") when something has to wait for the clock to move on, e.g. its
    /// pacer holding packets for a peer whose DTLS is not up yet. 4.0.0 fired such a timer
    /// again and again with the same `now`: the media thread never left this loop, no
    /// packet or command was handled any more, and every call and room on the server froze
    /// (a call ended as soon as the other side answered). A timer set during the pass waits
    /// for the next one, and one that asks for "now" again waits a millisecond.
    fn fire_timers(&mut self, now: Instant) {
        let mut due = Vec::new();
        while let Some(Reverse((t, key))) = self.timers.peek().copied() {
            if t > now {
                break;
            }
            self.timers.pop();
            due.push((t, key));
        }
        for (t, key) in due {
            let Some(c) = self.clients.get_mut(&key) else { continue };
            if c.scheduled != Some(t) {
                continue; // stale: a newer timer of this client is in the heap
            }
            c.scheduled = None;
            if c.rtc.handle_input(Input::Timeout(now)).is_err() {
                c.rtc.disconnect();
            }
            drive(c, &self.udp, &self.tcp, &mut self.props, &mut self.timers);
            if c.scheduled.is_some_and(|s| s <= now) {
                let later = now + Duration::from_millis(1);
                c.scheduled = Some(later);
                self.timers.push(Reverse((later, key)));
            }
        }
    }

    /// Every 50 ms: dead and lost connections, speaking indicators, layer choices, offers
    /// for new lines. Cheap checks over all clients; the work goes to the few concerned.
    fn housekeeping(&mut self, now: Instant) {
        let mut dead = Vec::new();
        let mut keyframes = Vec::new();
        let mut negotiate = Vec::new();
        for (key, c) in self.clients.iter_mut() {
            // ICE-lite reports Disconnected until the client's checks arrive, and briefly
            // on network changes: give it time (an app restarts ICE within it) before
            // dropping the peer. A participant waiting to resume keeps its peer until the
            // grace time decides.
            let never = !c.connected && now.duration_since(c.created) > Duration::from_secs(30);
            let lost = c.connected && c.ice_lost.is_some_and(|t| now.duration_since(t) > Duration::from_secs(20));
            if (never || lost) && !c.detached {
                c.rtc.disconnect();
            }
            if !c.rtc.is_alive() {
                dead.push(*key);
                continue;
            }
            // 4.2.3: a microphone that should be heard but brought no audio for 30 s is
            // logged (docs/SES-SORUNU-4-2-3.md "Tanılama").
            let expect = c.expects_audio();
            if let Some(rtp) = c.diag.silent_window(now, expect) {
                tracing::info!("{}", c.log_line(&format!("audio 0 frames in 30 s (not muted), rtp {rtp} pkts in 30 s")));
            }
            let speaking = !c.muted && c.last_voice.is_some_and(|t| now.duration_since(t) < Duration::from_millis(400));
            if speaking != c.speaking {
                c.speaking = speaking;
                let _ = self.notes.send(Note::Speaking { user: c.user, gen: c.key, on: speaking });
            }
            if c.quality_changed {
                c.quality_changed = false;
                if let Some(q) = c.quality {
                    let _ = self.notes.send(Note::Quality { user: c.user, gen: c.key, quality: q });
                }
            }
            for t in c.tracks_out.iter_mut().filter(|t| t.need_keyframe) {
                t.need_keyframe = false;
                if let Some(tin) = t.track_in.upgrade() {
                    keyframes.push((tin.origin, tin.mid, tin.rids.get(t.target).copied()));
                }
            }
            for ((mid, rid), at) in &c.keyframe_due {
                if *at <= now {
                    keyframes.push((*key, *mid, *rid));
                }
            }
            keyframes.extend(c.allocate(now));
            if c.wants_negotiation() {
                negotiate.push(*key);
            }
        }
        for key in dead {
            if let Some(c) = self.remove(key) {
                let _ = self.notes.send(Note::Dead { user: c.user, gen: c.key });
            }
        }
        for (origin, mid, rid) in keyframes {
            self.props.push((origin, Prop::Keyframe { origin, mid, rid, kind: KeyframeRequestKind::Pli }));
        }
        for key in negotiate {
            self.mark(key);
        }
    }

    /// Hands what clients produced to the others and drives everyone who has something
    /// to send, until nothing is left.
    fn flush(&mut self, app: &App) {
        for _ in 0..8 {
            if self.props.is_empty() && self.dirty.is_empty() {
                return;
            }
            let props = std::mem::take(&mut self.props);
            for (origin, prop) in props {
                match prop {
                    Prop::Keyframe { origin, mid, rid, kind } => {
                        if let Some(c) = self.clients.get_mut(&origin) {
                            c.request_keyframe(mid, rid, kind);
                            self.mark(origin);
                        }
                    }
                    Prop::TrackOpen(t) => {
                        let Some(room) = self.clients.get(&origin).map(|c| c.room_id) else { continue };
                        let others: Vec<u64> = self.members.get(&room).map(|m| m.iter().copied().filter(|k| *k != origin).collect()).unwrap_or_default();
                        for k in others {
                            if let Some(c) = self.clients.get_mut(&k) {
                                c.tracks_out.push(TrackOut::new(&t));
                            }
                            self.mark(k);
                        }
                    }
                    Prop::Media(d) => {
                        let Some(room) = self.clients.get(&origin).map(|c| c.room_id) else { continue };
                        let Some(members) = self.members.get(&room) else { continue };
                        let audio = matches!(d.params.spec().codec, Codec::Opus | Codec::Red);
                        let mut sent = 0u64;
                        let mut to: Vec<String> = Vec::new();
                        for k in members {
                            if *k == origin {
                                continue;
                            }
                            let Some(c) = self.clients.get_mut(k) else { continue };
                            if forward(c, origin, &d) {
                                sent += 1;
                                c.diag.received_forward(audio);
                                to.push(c.username.clone());
                                if !c.dirty {
                                    c.dirty = true;
                                    self.dirty.push(*k);
                                }
                            }
                        }
                        if let Some(o) = self.clients.get_mut(&origin) {
                            for name in &to {
                                o.diag.forwarded_to(name, audio);
                            }
                        }
                        app.voice.stats.forwarded.fetch_add(sent, Ordering::Relaxed);
                    }
                }
            }
            let dirty = std::mem::take(&mut self.dirty);
            for key in dirty {
                let Some(c) = self.clients.get_mut(&key) else { continue };
                c.dirty = false;
                if c.wants_negotiation() {
                    negotiate(app, c);
                }
                drive(c, &self.udp, &self.tcp, &mut self.props, &mut self.timers);
            }
        }
    }

    fn room_id(&mut self, room: &str) -> u32 {
        let key = room.to_lowercase();
        if let Some(id) = self.room_ids.get(&key) {
            return *id;
        }
        self.next_room += 1;
        self.room_ids.insert(key, self.next_room);
        self.next_room
    }

    /// Takes a client out of every index.
    fn remove(&mut self, key: u64) -> Option<Client> {
        let mut c = self.clients.remove(&key)?;
        tracing::info!("{}", c.log_line("left"));
        c.rtc.disconnect();
        if self.by_user.get(&c.user) == Some(&key) {
            self.by_user.remove(&c.user);
        }
        self.by_addr.retain(|_, k| *k != key);
        self.by_ufrag.retain(|_, k| *k != key);
        if let Some(m) = self.members.get_mut(&c.room_id) {
            m.retain(|k| *k != key);
            if m.is_empty() {
                self.members.remove(&c.room_id);
                self.room_ids.retain(|_, id| *id != c.room_id);
            }
        }
        Some(c)
    }

    /// Records the client's current ICE username fragment (it changes on an ICE restart).
    fn index_ufrag(&mut self, key: u64) {
        let Some(c) = self.clients.get_mut(&key) else { return };
        let ufrag = c.rtc.direct_api().local_ice_credentials().ufrag;
        self.by_ufrag.retain(|_, k| *k != key);
        self.by_ufrag.insert(ufrag, key);
    }

    fn user_client(&mut self, user: i64) -> Option<&mut Client> {
        let key = *self.by_user.get(&user)?;
        self.clients.get_mut(&key)
    }

    fn command(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Offer { user, username, gen, conn, room, sdp, labels, muted, early, allow, reply } => {
                let fp = sdp_fingerprint(&sdp);
                let offer = match SdpOffer::from_sdp_string(&sdp) {
                    Ok(o) => o,
                    Err(e) => {
                        let _ = reply.send(Err(e.to_string()));
                        return;
                    }
                };
                // The same peer connection offering again (an ICE restart after a network
                // change, or new lines): answered by the same Rtc, so DTLS, the server's
                // lines and the bandwidth estimate all carry on.
                let same = self.by_user.get(&user).copied().filter(|k| *k == gen).and_then(|k| self.clients.get_mut(&k)).filter(|c| c.rtc.is_alive() && fp.is_some() && c.remote_fp == fp);
                if let Some(c) = same {
                    // An offer of ours the client never answered is dropped (glare): its
                    // lines are offered again afterwards.
                    if c.pending.take().is_some() {
                        for t in &mut c.tracks_out {
                            if let OutState::Negotiating(_) = t.state {
                                t.state = OutState::ToOpen;
                            }
                        }
                    }
                    match c.rtc.sdp_api().accept_offer(offer) {
                        Ok(answer) => {
                            let answer = outgoing_sdp(answer.to_sdp_string());
                            c.diag.note_sdp(&answer);
                            c.labels.extend(labels);
                            c.conn = conn;
                            c.replied = false;
                            c.early = early;
                            c.ice_lost = None;
                            c.allow = allow;
                            let _ = reply.send(Ok(answer));
                            self.index_ufrag(gen);
                            self.mark(gen);
                        }
                        Err(e) => {
                            let _ = reply.send(Err(e.to_string()));
                        }
                    }
                    return;
                }
                // A new peer connection replaces any earlier one of this user.
                if let Some(old) = self.by_user.get(&user).copied() {
                    self.remove(old);
                }
                let mut rtc = new_rtc(self.addr, self.with_tcp);
                let answer = match rtc.sdp_api().accept_offer(offer) {
                    Ok(a) => a,
                    Err(e) => {
                        let _ = reply.send(Err(e.to_string()));
                        return;
                    }
                };
                let room_id = self.room_id(&room);
                let answer = outgoing_sdp(answer.to_sdp_string());
                let mut diag = Diag::new(Instant::now());
                diag.note_sdp(&answer);
                let mut client = Client {
                    key: gen,
                    user,
                    username,
                    conn,
                    room,
                    room_id,
                    rtc,
                    labels,
                    allow,
                    remote_fp: fp,
                    connected: false,
                    pending: None,
                    muted,
                    muted_at: None,
                    tracks_in: vec![],
                    tracks_out: vec![],
                    last_voice: None,
                    speaking: false,
                    created: Instant::now(),
                    ice_lost: None,
                    keyframe_asked: HashMap::new(),
                    keyframe_due: HashMap::new(),
                    tight: None,
                    odd: true,
                    rtt_min: f32::MAX,
                    carried: START_BITRATE,
                    reset: None,
                    fell: None,
                    estimate: None,
                    allocated: None,
                    upgraded: None,
                    caps: HashMap::new(),
                    early,
                    replied: false,
                    detached: false,
                    scheduled: None,
                    dirty: false,
                    link: None,
                    quality: None,
                    quality_next: None,
                    quality_changed: false,
                    diag,
                };
                // Everyone already in this room.
                let members = self.members.entry(room_id).or_default();
                for k in members.iter() {
                    if let Some(other) = self.clients.get(k) {
                        for t in &other.tracks_in {
                            client.tracks_out.push(TrackOut::new(t));
                        }
                    }
                }
                members.push(gen);
                self.clients.insert(gen, client);
                self.by_user.insert(user, gen);
                let _ = reply.send(Ok(answer));
                self.index_ufrag(gen);
                self.mark(gen);
            }
            Cmd::Answer { user, sdp } => {
                let Some(c) = self.user_client(user) else { return };
                let Some(pending) = c.pending.take() else { return };
                let key = c.key;
                match SdpAnswer::from_sdp_string(&sdp) {
                    Ok(answer) => {
                        if let Err(e) = c.rtc.sdp_api().accept_answer(pending, answer) {
                            tracing::debug!("ses: yanıt kabul edilmedi: {e:?}");
                            for t in &mut c.tracks_out {
                                if let OutState::Negotiating(_) = t.state {
                                    t.state = OutState::ToOpen;
                                }
                            }
                            return;
                        }
                        c.diag.note_sdp(&sdp);
                        for t in &mut c.tracks_out {
                            if let OutState::Negotiating(m) = t.state {
                                t.state = OutState::Open(m);
                                t.need_keyframe = t.video;
                                // Resends only while they can still be shown: a packet more
                                // than a second old is past its frame (after a dropout the
                                // viewer asked for whole seconds of stale video, which queued
                                // ahead of the fresh keyframe; docs/MEDYA-TESTLERI.md).
                                if t.video {
                                    let mut api = c.rtc.direct_api();
                                    if let Some(tx) = api.stream_tx_by_mid(m, None) {
                                        tx.set_rtx_cache(1024, RTX_MAX_AGE, Some(0.15));
                                    }
                                }
                            }
                        }
                        self.mark(key);
                    }
                    Err(e) => tracing::debug!("ses: bozuk yanıt: {e}"),
                }
            }
            Cmd::Candidate { user, candidate } => {
                let Some(c) = self.user_client(user) else { return };
                let line = candidate.strip_prefix("a=").unwrap_or(&candidate);
                if let Ok(cand) = Candidate::from_sdp_string(line) {
                    c.rtc.add_remote_candidate(cand);
                    let key = c.key;
                    self.mark(key);
                }
            }
            Cmd::Mute { user, muted } => {
                if let Some(c) = self.user_client(user) {
                    if muted && !c.muted {
                        c.muted_at = Some(Instant::now());
                    }
                    c.muted = muted;
                }
            }
            Cmd::Allow { user, speak } => {
                if let Some(c) = self.user_client(user) {
                    c.allow.speak = speak;
                }
            }
            Cmd::Layers { user, caps } => {
                if let Some(c) = self.user_client(user) {
                    c.caps = caps;
                    c.allocated = None;
                    // A wish for less is honoured at once; for more, the estimate decides.
                    c.upgraded = None;
                }
            }
            Cmd::Replied { user } => {
                if let Some(c) = self.user_client(user) {
                    c.replied = true;
                }
            }
            Cmd::Detach { user } => {
                if let Some(c) = self.user_client(user) {
                    c.detached = true;
                }
            }
            Cmd::Resume { user, conn } => {
                if let Some(c) = self.user_client(user) {
                    c.detached = false;
                    c.conn = conn;
                    // An offer of ours sent to the old connection was lost: offer again
                    // after the app's own offer (ICE restart) is answered.
                    if c.pending.take().is_some() {
                        for t in &mut c.tracks_out {
                            if let OutState::Negotiating(_) = t.state {
                                t.state = OutState::ToOpen;
                            }
                        }
                    }
                    c.replied = false;
                }
            }
            Cmd::Leave { user, gen } => {
                if let Some(key) = self.by_user.get(&user).copied().filter(|k| gen.is_none_or(|g| g == *k)) {
                    self.remove(key);
                }
            }
            Cmd::Diag { user, reply } => {
                let now = Instant::now();
                let Some(key) = self.by_user.get(&user).copied() else {
                    let _ = reply.send(None);
                    return;
                };
                let Some(me) = self.clients.get(&key) else {
                    let _ = reply.send(None);
                    return;
                };
                let mut others: Vec<Value> = self
                    .members
                    .get(&me.room_id)
                    .map(|m| m.iter().filter(|k| **k != key).filter_map(|k| self.clients.get(k)).collect::<Vec<_>>())
                    .unwrap_or_default()
                    .into_iter()
                    .map(|o| {
                        let mut v = o.diag.other_json(&me.username);
                        v["user"] = json!(o.username);
                        v["muted"] = json!(o.muted);
                        v
                    })
                    .collect();
                others.sort_by(|a, b| a["user"].as_str().cmp(&b["user"].as_str()));
                let _ = reply.send(Some(json!({"you": me.diag_json(now), "others": others})));
            }
            Cmd::Packet { .. } => {}
        }
    }
}

/// Runs one client until it wants to wait: sends its packets, collects what the others
/// need to hear about, and files its next timer.
fn drive(client: &mut Client, udp: &UdpSocket, tcp: &TcpOut, props: &mut Vec<(u64, Prop)>, timers: &mut BinaryHeap<Reverse<(Instant, u64)>>) {
    let key = client.key;
    loop {
        if !client.rtc.is_alive() {
            break;
        }
        match client.rtc.poll_output() {
            Ok(Output::Transmit(t)) => {
                client.diag.sent.add(t.contents.len());
                match t.proto {
                    Protocol::Tcp => {
                        tcp_send(tcp, t.destination, &t.contents);
                    }
                    _ => {
                        let _ = udp.send_to(&t.contents, t.destination);
                    }
                }
            }
            Ok(Output::Timeout(t)) => {
                if client.scheduled.is_none_or(|s| t < s) {
                    client.scheduled = Some(t);
                    timers.push(Reverse((t, key)));
                }
                break;
            }
            Ok(Output::Event(e)) => match e {
                Event::Connected => {
                    client.connected = true;
                    client.diag.note_dtls(Instant::now());
                    tracing::info!("{}", client.log_line("connected"));
                    // Nothing was forwarded before (see `forward`): pictures start on a
                    // fresh keyframe.
                    for t in client.tracks_out.iter_mut().filter(|t| t.video && matches!(t.state, OutState::Open(_))) {
                        t.need_keyframe = true;
                    }
                }
                Event::IceConnectionStateChange(st) => {
                    client.diag.note_ice(&format!("{st:?}").to_lowercase(), Instant::now());
                    client.ice_lost = match st {
                        IceConnectionState::Disconnected => Some(client.ice_lost.unwrap_or_else(Instant::now)),
                        _ => None,
                    };
                    if client.ice_lost.is_some() && client.connected {
                        client.set_quality(Quality::Poor);
                    }
                }
                Event::PeerStats(st) => {
                    if client.connected {
                        client.note_stats(&st);
                    }
                }
                Event::EgressBitrateEstimate(BweKind::Twcc(b)) => {
                    client.estimate = Some(b.as_u64());
                }
                Event::MediaAdded(m) if m.direction != Direction::SendOnly => {
                    // The client's label must fit the kind of line and be unused: two
                    // lines with one label give the others duplicate track ids and their
                    // browsers refuse the whole offer ("Duplicate a=msid").
                    if client.tracks_in.iter().any(|t| t.mid == m.mid) {
                        continue;
                    }
                    let fits: &[&str] = if m.kind == MediaKind::Audio { &["audio", "screenaudio"] } else { &["camera", "screen"] };
                    let used = |l: &str| client.tracks_in.iter().any(|t| t.label == l);
                    // At most one line per label (microphone, screen sound, camera, screen):
                    // further lines are not forwarded (each would go to every viewer).
                    let label = match client.labels.get(&m.mid.to_string()) {
                        Some(l) if fits.contains(&l.as_str()) && !used(l) => l.clone(),
                        _ => match fits.iter().find(|l| !used(l)) {
                            Some(l) => l.to_string(),
                            None => continue,
                        },
                    };
                    // The rights are checked on the line as it is labelled here, whatever the
                    // client declared: a picture without VIDEO / SCREEN is not forwarded.
                    let allowed = match label.as_str() {
                        "camera" => client.allow.video,
                        "screen" | "screenaudio" => client.allow.screen,
                        _ => true,
                    };
                    if !allowed {
                        continue;
                    }
                    let mut rids: Vec<Rid> = m.simulcast.map(|s| if s.recv.is_empty() { s.send } else { s.recv }).unwrap_or_default();
                    rids.sort_by_key(rid_rank);
                    let layers = RefCell::new(vec![LayerStat::default(); rids.len().max(1)]);
                    let t = Rc::new(TrackIn { origin: key, origin_name: client.username.clone(), mid: m.mid, kind: m.kind, label, rids, layers });
                    props.push((key, Prop::TrackOpen(t.clone())));
                    client.tracks_in.push(t);
                }
                Event::MediaData(d) => {
                    let Some(tin) = client.tracks_in.iter().find(|t| t.mid == d.mid) else { continue };
                    client.diag.note_media(tin.kind == MediaKind::Audio, d.data.len());
                    if tin.kind == MediaKind::Audio {
                        // Sound needs the right to speak (SPEAK, no server mute, a stage speaker);
                        // screen-share sound keeps flowing while the microphone is muted.
                        if !client.allow.speak {
                            client.diag.audio_dropped += 1;
                            continue;
                        }
                        if tin.label == "audio" {
                            // A muted microphone stops being forwarded after a short grace:
                            // the app first sends a few frames of silence, so the listener's
                            // decoder ends the sound cleanly instead of stretching the last
                            // syllable into a buzz (4.2.1, docs/MEDYA-TESTLERI.md).
                            if client.muted && client.muted_at.is_none_or(|t| t.elapsed() > MUTE_GRACE) {
                                client.diag.audio_dropped += 1;
                                continue;
                            }
                            // RFC 6464: level is -dBov (0 loudest, 127 silence). The VAD flag
                            // is only a fallback; some senders set it on silence.
                            let loud = match d.ext_vals.audio_level {
                                Some(l) => -(l as i32).abs() > -45,
                                None => d.ext_vals.voice_activity.unwrap_or(false),
                            };
                            if loud {
                                client.last_voice = Some(Instant::now());
                            }
                        }
                    } else {
                        let layer = if tin.rids.is_empty() { Some(0) } else { d.rid.and_then(|r| tin.rids.iter().position(|x| *x == r)) };
                        if is_keyframe(&d) {
                            tracing::trace!("ses: {} anahtar kare gönderdi ({:?})", client.username, d.rid);
                            client.keyframe_due.remove(&(d.mid, d.rid));
                        }
                        if let Some(k) = layer {
                            tin.note(k, d.data.len(), Instant::now());
                        }
                        if !d.contiguous {
                            // Lost packets (retransmission did not help): the picture would
                            // break until the next keyframe. PLI, not FIR: the encoder may
                            // answer with a cheaper picture.
                            let (mid, rid) = (d.mid, d.rid);
                            client.request_keyframe(mid, rid, KeyframeRequestKind::Pli);
                        }
                    }
                    props.push((key, Prop::Media(Box::new(d))));
                }
                Event::KeyframeRequest(req) => {
                    tracing::debug!("ses: {} anahtar kare istiyor ({:?})", client.username, req.kind);
                    // A viewer lost the picture: pass the request to whoever sends it.
                    if let Some(o) = client.tracks_out.iter().find(|t| t.mid() == Some(req.mid)) {
                        if let Some(tin) = o.track_in.upgrade() {
                            let rid = tin.rids.get(o.layer.unwrap_or(o.target)).copied();
                            props.push((key, Prop::Keyframe { origin: tin.origin, mid: tin.mid, rid, kind: req.kind }));
                        }
                    }
                }
                _ => {}
            },
            Err(e) => {
                tracing::debug!("ses: istemci koptu: {e:?}");
                client.rtc.disconnect();
            }
        }
    }
}

/// Offers new send-only lines for tracks that appeared since the last negotiation.
fn negotiate(app: &App, c: &mut Client) {
    c.tracks_out.retain(|t| t.track_in.strong_count() > 0 || matches!(t.state, OutState::Open(_)));
    if !c.tracks_out.iter().any(|t| t.state == OutState::ToOpen && t.track_in.strong_count() > 0) {
        return;
    }
    let visitor = guest::is_guest(c.conn);
    let shown = |t: &TrackIn| if visitor { "agent".to_string() } else { t.origin_name.clone() };
    let mut change = c.rtc.sdp_api();
    for t in &mut c.tracks_out {
        if t.state == OutState::ToOpen {
            if let Some(tin) = t.track_in.upgrade() {
                let mid = change.add_media(tin.kind, Direction::SendOnly, Some(shown(&tin)), Some(format!("{}-{}", shown(&tin), tin.label)), None);
                t.state = OutState::Negotiating(mid);
            }
        }
    }
    let Some((offer, pending)) = change.apply() else { return };
    c.pending = Some(pending);
    let live: Vec<(String, Rc<TrackIn>)> =
        c.tracks_out.iter().filter_map(|t| Some((t.mid()?.to_string(), t.track_in.upgrade()?))).collect();
    let streams: serde_json::Map<String, Value> = live.iter().map(|(m, t)| (m.clone(), Value::String(shown(t)))).collect();
    let tracks: serde_json::Map<String, Value> =
        live.iter().map(|(m, t)| (m.clone(), json!({"user": shown(t), "kind": t.label}))).collect();
    let sdp = outgoing_sdp(offer.to_sdp_string());
    guest::send_conns(app, &[c.conn], &event("voice.offer", json!({"room": c.room, "sdp": sdp, "streams": streams, "tracks": tracks})));
}

/// Writes one frame from `origin` to viewer `c`, if it receives that line and the frame
/// belongs to the layer it gets. Returns whether something was written.
fn forward(c: &mut Client, origin: u64, d: &MediaData) -> bool {
    // A viewer whose connection is not up yet (joined with `caps: ["queue"]`, its lines
    // negotiated before ICE and DTLS) gets nothing: str0m could only queue it.
    if !c.connected {
        return false;
    }
    let Some(o) = c.tracks_out.iter_mut().find(|o| o.origin == origin && o.src_mid == d.mid) else { return false };
    let OutState::Open(mid) = o.state else { return false };
    if o.off || o.paused.is_some() {
        return false;
    }
    let mut time = d.time;
    let video_line = o.video;
    if o.video {
        let Some(tin) = o.track_in.upgrade() else { return false };
        if tin.rids.is_empty() {
            // One stream: after a pause it starts again on a keyframe.
            if o.layer.is_none() {
                if !is_keyframe(d) {
                    return false;
                }
                o.layer = Some(0);
            }
        } else {
            // Simulcast: only the chosen layer goes through. A switch happens on a keyframe
            // of the wanted layer; until then the old layer keeps playing.
            let Some(idx) = d.rid.and_then(|r| tin.rids.iter().position(|x| *x == r)) else { return false };
            if o.layer != Some(idx) {
                // The layer being forwarded stopped (the sender's encoder dropped it after
                // a dropout or when its link shrank): a lower layer's keyframe is taken at
                // once instead of waiting for the wanted one (it kept the picture frozen for
                // a second or more after every dropout; docs/MEDYA-TESTLERI.md).
                let stale = o.layer.is_some_and(|cur| tin.layers.borrow().get(cur).and_then(|l| l.seen).is_none_or(|t| t.elapsed() > LAYER_STALE));
                let wanted = idx == o.target || (stale && idx < o.target);
                if !wanted || !is_keyframe(d) {
                    return false;
                }
                // Continue the timestamps from the last frame sent (one frame later).
                let ts = d.time.rebase(Frequency::NINETY_KHZ).numer() as i64;
                o.ts_offset = match o.last_ts {
                    Some(last) => last as i64 + 3000 - ts,
                    None => 0,
                };
                o.layer = Some(idx);
            }
            let ts = (d.time.rebase(Frequency::NINETY_KHZ).numer() as i64 + o.ts_offset).max(0) as u64;
            o.last_ts = Some(ts);
            time = MediaTime::from_90khz(ts);
        }
    }
    let Some(writer) = c.rtc.writer(mid) else { return false };
    // Audio: RED (4.2.1) where this viewer takes it. A sender's RED is passed on (its
    // redundancy covers this viewer's link too) or unwrapped for a viewer without RED; a
    // plain Opus sender's frames get the previous frame added for viewers with RED.
    let mut payload: Option<Vec<u8>> = None;
    let pt = if video_line {
        let Some(pt) = writer.match_params(d.params) else { return false };
        pt
    } else {
        let codec_in = d.params.spec().codec;
        let (mut red_out, mut opus_out) = (None, None);
        for p in writer.payload_params() {
            match p.spec().codec {
                Codec::Red => red_out = Some(p.pt()),
                Codec::Opus => opus_out = Some(p.pt()),
                _ => {}
            }
        }
        match (codec_in, red_out, opus_out) {
            (Codec::Red, Some(red), Some(opus)) => {
                let Some((blocks, primary)) = red_parse(&d.data) else { return false };
                let ts = d.time.numer();
                payload = Some(red_with_history(*opus, ts, &blocks, primary, &o.prev_audio));
                remember_audio(&mut o.prev_audio, ts, primary);
                red
            }
            (Codec::Red, None, Some(opus)) => {
                let Some((_, primary)) = red_parse(&d.data) else { return false };
                payload = Some(primary.to_vec());
                opus
            }
            (Codec::Opus, Some(red), Some(opus)) => {
                let ts = d.time.numer();
                payload = Some(red_with_history(*opus, ts, &[], &d.data, &o.prev_audio));
                remember_audio(&mut o.prev_audio, ts, &d.data);
                red
            }
            _ => {
                let Some(pt) = writer.match_params(d.params) else { return false };
                pt
            }
        }
    };
    let writer = match (d.ext_vals.audio_level, d.ext_vals.voice_activity) {
        (Some(level), va) => writer.audio_level(level, va.unwrap_or(false)),
        _ => writer,
    };
    // 4.2: the sender's rotation (RTP urn:3gpp:video-orientation, "CVO"). A phone that sees
    // the extension negotiated does not turn its pictures itself, it only tags them; without
    // this the viewers got a portrait camera lying on its side. str0m reads the value from a
    // frame's last packet and writes it on every packet of the forwarded frame.
    let writer = match d.ext_vals.video_orientation {
        Some(o) if video_line => writer.video_orientation(o),
        _ => writer,
    };
    if let Err(e) = writer.write(pt, d.network_time, time, payload.unwrap_or_else(|| d.data.clone())) {
        tracing::debug!("ses: iletilemedi: {e:?}");
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{TrackIn, LayerStat, SCREEN_HIGH, SCREEN_LOW};
    use std::time::{Duration, Instant};

    fn line(label: &str, rids: &[&str]) -> TrackIn {
        TrackIn {
            origin: 1,
            origin_name: "a".into(),
            mid: "2".into(),
            kind: str0m::media::MediaKind::Video,
            label: label.into(),
            rids: rids.iter().map(|r| (*r).into()).collect(),
            layers: std::cell::RefCell::new(vec![LayerStat::default(); rids.len().max(1)]),
        }
    }

    /// 5.1.1: a shared screen sends a large frame when something on it changes. Each one,
    /// taken for a second's worth, made the screen look too much for the viewer's link, and
    /// it was paused.
    #[test]
    fn a_screen_is_measured_with_its_pauses() {
        let t0 = Instant::now();
        let t = line("screen", &["l", "h"]);
        for i in 0..5 {
            t.note(0, 70_000, t0 + Duration::from_secs(4 * i));
            t.note(1, 1_000_000, t0 + Duration::from_secs(4 * i));
        }
        assert_eq!(t.bps(0), SCREEN_LOW, "70 KB every 4 s is 147 kbit/s: the least kept free for a page");
        assert!((2_000_000..2_200_000).contains(&t.bps(1)), "{}", t.bps(1));
        assert_eq!(line("screen", &["l", "h"]).bps(1), SCREEN_HIGH, "not measured yet");
        // A camera as before: steady frames, and a pause starts the measurement again.
        let c = line("camera", &["l", "m", "h"]);
        for i in 0..100 {
            c.note(0, 1_000, t0 + Duration::from_millis(50 * i));
        }
        let steady = c.bps(0);
        assert!((160_000..176_000).contains(&steady), "{steady}");
        c.note(0, 1_000, t0 + Duration::from_secs(60));
        assert_eq!(c.bps(0), steady);
    }

    /// A screen where nothing moves is still there for whoever starts to watch; a layer the
    /// sender stopped is not.
    #[test]
    fn a_still_screen_is_there_and_a_stopped_layer_is_not() {
        let t0 = Instant::now();
        let t = line("screen", &["l", "h"]);
        assert!(t.arriving(t0).is_empty(), "nothing yet");
        t.note(0, 10, t0);
        t.note(1, 10, t0);
        let later = t0 + Duration::from_secs(600);
        assert_eq!(t.arriving(later), [0, 1]);
        for i in 0..6 {
            t.note(0, 10, later + Duration::from_millis(125 * i));
        }
        assert_eq!(t.arriving(later + Duration::from_secs(1)), [0]);
        t.note(1, 10, later + Duration::from_secs(2));
        assert_eq!(t.arriving(later + Duration::from_secs(2)), [0, 1], "back again");
        let c = line("camera", &["l"]);
        c.note(0, 10, t0);
        assert!(c.arriving(t0 + Duration::from_secs(3)).is_empty(), "a camera that stopped");
    }

    /// Only a binding request with a USERNAME names a client; anything else is not looked
    /// up at all.
    #[test]
    fn ice_checks_name_their_client() {
        let user = b"srvfrag:clifrag";
        let mut m = vec![0x00, 0x01, 0, 0, 0x21, 0x12, 0xA4, 0x42];
        m.extend_from_slice(&[7u8; 12]);
        m.extend_from_slice(&0x0006u16.to_be_bytes());
        m.extend_from_slice(&(user.len() as u16).to_be_bytes());
        m.extend_from_slice(user);
        while m.len() % 4 != 0 {
            m.push(0);
        }
        let len = (m.len() - 20) as u16;
        m[2..4].copy_from_slice(&len.to_be_bytes());
        assert_eq!(super::stun_local_ufrag(&m), Some("srvfrag"));
        let mut resp = m.clone();
        resp[1] = 0x01;
        resp[0] = 0x01;
        assert_eq!(super::stun_local_ufrag(&resp), None, "a response");
        assert_eq!(super::stun_local_ufrag(&[0x80, 0x60, 0, 0]), None, "RTP");
        assert_eq!(super::stun_local_ufrag(&m[..24]), None, "cut short");
        let a: std::net::IpAddr = "2001:db8:1:2::5".parse().unwrap();
        let b: std::net::IpAddr = "2001:db8:1:2:ffff::".parse().unwrap();
        assert_eq!(crate::util::addr_net(a), crate::util::addr_net(b));
    }

    /// RED (4.2.1): the server's SDP gets the fmtp libwebrtc needs to send RED and puts RED
    /// first on audio lines; video lines and lines without RED stay as they were.
    #[test]
    fn red_is_made_usable_in_the_sdp() {
        let sdp = [
            "v=0",
            "m=audio 9 UDP/TLS/RTP/SAVPF 111 63",
            "a=mid:0",
            "a=rtpmap:111 opus/48000/2",
            "a=fmtp:111 minptime=10;useinbandfec=1",
            "a=rtpmap:63 red/48000/2",
            "m=video 9 UDP/TLS/RTP/SAVPF 96 97",
            "a=rtpmap:96 VP8/90000",
            "m=audio 9 UDP/TLS/RTP/SAVPF 111",
            "a=rtpmap:111 opus/48000/2",
            "",
        ]
        .join("\r\n");
        let out = super::with_red(sdp);
        let lines: Vec<&str> = out.split("\r\n").collect();
        assert_eq!(lines[1], "m=audio 9 UDP/TLS/RTP/SAVPF 63 111");
        assert!(lines.contains(&"a=fmtp:63 111/111"), "{out}");
        assert_eq!(lines.iter().position(|l| *l == "a=fmtp:63 111/111"), Some(6), "fmtp right after the rtpmap");
        assert!(lines.contains(&"m=video 9 UDP/TLS/RTP/SAVPF 96 97"));
        assert!(lines.contains(&"m=audio 9 UDP/TLS/RTP/SAVPF 111"), "a line without RED is left alone");
        // Already there: not added twice.
        let again = super::with_red(out.clone());
        assert_eq!(again.matches("a=fmtp:63").count(), 1);
        // No RED anywhere: unchanged.
        let plain = "v=0\r\nm=audio 9 X 111\r\na=rtpmap:111 opus/48000/2\r\n".to_string();
        assert_eq!(super::with_red(plain.clone()), plain);
    }

    /// RED from the server carries the two newest earlier frames, from the sender's own
    /// blocks and the viewer's history together, oldest first, never across a DTX pause.
    #[test]
    fn red_keeps_two_earlier_frames() {
        let mut h = std::collections::VecDeque::new();
        super::remember_audio(&mut h, 1000, &[1]);
        super::remember_audio(&mut h, 1960, &[2]);
        super::remember_audio(&mut h, 2920, &[3]);
        assert_eq!(h.len(), 2);
        // Plain Opus in: the two remembered frames.
        let p = super::red_with_history(111, 3880, &[], &[4], &h);
        let (blocks, prim) = super::red_parse(&p).unwrap();
        assert_eq!(prim, &[4]);
        assert_eq!(blocks, vec![(1920, &[2u8][..]), (960, &[3u8][..])]);
        // The sender's RED filled a frame the server never got (960 back): used, with the
        // newest remembered one before it.
        let mut h2 = std::collections::VecDeque::new();
        super::remember_audio(&mut h2, 1960, &[2]);
        let p = super::red_with_history(111, 3880, &[(960, &[9])], &[4], &h2);
        let (blocks, _) = super::red_parse(&p).unwrap();
        assert_eq!(blocks, vec![(1920, &[2u8][..]), (960, &[9u8][..])]);
        // Large frames: the payload stays within one datagram, the newest block kept first.
        let mut big = std::collections::VecDeque::new();
        super::remember_audio(&mut big, 1960, &[2u8; 600]);
        super::remember_audio(&mut big, 2920, &[3u8; 400]);
        let p = super::red_with_history(111, 3880, &[], &[4u8; 300], &big);
        assert!(p.len() <= super::RED_MAX_PAYLOAD, "{}", p.len());
        let (blocks, prim) = super::red_parse(&p).unwrap();
        assert_eq!(prim.len(), 300);
        assert_eq!(blocks.iter().map(|b| (b.0, b.1.len())).collect::<Vec<_>>(), vec![(960, 400)]);
        // After a pause (DTX) nothing old is sent again.
        let p = super::red_with_history(111, 100_000, &[], &[4], &h);
        assert_eq!(p, vec![111, 4]);
    }

    /// RED payloads (RFC 2198) are built and read back: blocks, offsets, primary.
    #[test]
    fn red_payloads_round_trip() {
        let prev = vec![7u8; 300];
        let older = vec![9u8; 5];
        let primary = vec![1u8, 2, 3];
        let p = super::red_build(111, &[(1920, &older), (960, &prev)], &primary);
        assert_eq!(p[0], 0x80 | 111);
        let (blocks, prim) = super::red_parse(&p).unwrap();
        assert_eq!(prim, &primary[..]);
        assert_eq!(blocks.len(), 2);
        assert_eq!((blocks[0].0, blocks[0].1), (1920, &older[..]));
        assert_eq!((blocks[1].0, blocks[1].1), (960, &prev[..]));
        // No redundancy: one header byte, then the frame.
        let p = super::red_build(111, &[], &primary);
        assert_eq!(p, vec![111, 1, 2, 3]);
        assert_eq!(super::red_parse(&p).unwrap().1, &primary[..]);
        // Cut short: refused, not read past the end.
        assert!(super::red_parse(&[0x80 | 111, 0, 0]).is_none());
        assert!(super::red_parse(&[0x80 | 111, 0x0f, 0x00, 0x10, 1, 2]).is_none());
        assert!(super::red_parse(&[]).is_none());
    }

    #[test]
    fn tcp_candidates_get_tcptype() {
        let sdp = "v=0\r\na=candidate:1 1 udp 2130706175 1.2.3.4 50000 typ host\r\na=candidate:2 1 tcp 2105458943 1.2.3.4 50000 typ host\r\n".to_string();
        let out = super::fix_tcp_candidates(sdp);
        assert!(out.contains("tcp 2105458943 1.2.3.4 50000 typ host tcptype passive\r\n"));
        assert!(out.contains("udp 2130706175 1.2.3.4 50000 typ host\r\n"));
    }

    #[test]
    fn fingerprint_is_read() {
        let sdp = "v=0\r\na=fingerprint:sha-256 AB:CD\r\n";
        assert_eq!(super::sdp_fingerprint(sdp).as_deref(), Some("sha-256 ab:cd"));
    }

    /// 4.2 connection quality: thresholds, and a level changes only when seen twice (a fall
    /// to poor at once).
    #[test]
    fn connection_quality_levels() {
        use super::Quality;
        assert_eq!(Quality::of(0.0, 40.0), Quality::Good);
        assert_eq!(Quality::of(0.03, 40.0), Quality::Medium);
        assert_eq!(Quality::of(0.0, 300.0), Quality::Medium);
        assert_eq!(Quality::of(0.10, 40.0), Quality::Poor);
        assert_eq!(Quality::of(0.0, 600.0), Quality::Poor);
    }

    #[test]
    fn layer_rates_fall_back_to_nominal() {
        assert_eq!(super::layer_bps("camera", 0, 3), 150_000);
        assert_eq!(super::layer_bps("camera", 2, 3), 1_200_000);
        assert_eq!(super::layer_bps("screen", 1, 2), 2_000_000);
        assert_eq!(super::layer_bps("camera", 0, 0), 1_200_000);
    }
}
