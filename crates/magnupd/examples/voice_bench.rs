//! Measurement harness for the voice SFU (docs/PERFORMANS.md §7, docs/GORUSMELER-4-0.md).
//!
//! Starts a real server in this process and drives it with fake WebRTC participants (str0m
//! peers on their own threads, logged in over WebSocket like the apps). Every audio packet
//! carries its sender, a sequence number and the time it was written, so receivers measure
//! one-way delay, jitter and stalls directly (one clock: same process).
//!
//! ```text
//! cargo run --release -p magnupd --example voice_bench -- load    [peers] [video senders] [secs]
//! cargo run --release -p magnupd --example voice_bench -- loss    [loss %] [secs]
//! cargo run --release -p magnupd --example voice_bench -- setup   [rounds]
//! cargo run --release -p magnupd --example voice_bench -- slowtcp [peers] [secs]
//! cargo run --release -p magnupd --example voice_bench -- all
//! ```
//!
//! * `load`: N people talk at once (Opus-sized packets every 20 ms, no DTX); K of them also
//!   send a three-layer VP8 simulcast camera. Reports forwarded packets/s, the media
//!   thread's CPU, one-way delay (p50/p99), jitter and the longest gap.
//! * `loss`: two people; a small UDP proxy drops a share of one sender's RTP packets on
//!   the way to the server. Reports how long the listener's audio stops (longest gap,
//!   number of gaps over 100 ms).
//! * `setup`: one person already talking; another joins again and again. Reports the time
//!   from `voice.join` to the first audio frame heard.
//! * `slowtcp`: N people over UDP and one over ICE-TCP who reads its socket slowly. Reports
//!   the longest gaps the UDP people hear: one slow reader must not stall the others.

use futures_util::{SinkExt, StreamExt};
use magnupd::{App, Config};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use str0m::change::{SdpAnswer, SdpOffer};
use str0m::format::Codec;
use str0m::media::{Direction, Frequency, MediaKind, MediaTime, Rid, Simulcast};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, Input, Output, Rtc};
use tokio_tungstenite::tungstenite::Message;

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

static EPOCH: OnceLock<Instant> = OnceLock::new();
fn epoch() -> Instant {
    *EPOCH.get_or_init(Instant::now)
}
fn now_ns() -> u64 {
    epoch().elapsed().as_nanos() as u64
}

// ------------------------------------------------------------------ server and signalling

struct Server {
    app: Arc<App>,
    base: String,
    _dir: tempfile::TempDir,
}

async fn start_server() -> Server {
    let dir = tempfile::tempdir().unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let mut cfg = Config { public_url: format!("http://{addr}"), data_dir: dir.path().to_path_buf(), registration: "open".into(), skip_setup: true, ..Config::default() };
    cfg.voice.public_ip = "127.0.0.1".into();
    cfg.voice.udp_port = 0;
    cfg.voice.tcp = true;
    cfg.limits.requests_per_second = 1000;
    cfg.limits.burst = 2000;
    let app = App::open(cfg).unwrap();
    magnupd::voice::start(&app).await;
    assert!(app.voice.running());
    let router = magnupd::router(app.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    Server { app, base: format!("http://{addr}"), _dir: dir }
}

struct Sig {
    ws: Ws,
    next: u64,
    events: Vec<Value>,
}

impl Sig {
    async fn recv(&mut self, wait: Duration) -> Option<Value> {
        loop {
            match tokio::time::timeout(wait, self.ws.next()).await {
                Ok(Some(Ok(Message::Text(t)))) => return Some(serde_json::from_str(t.as_str()).unwrap()),
                Ok(Some(Ok(_))) => continue,
                Ok(_) => panic!("websocket closed"),
                Err(_) => return None,
            }
        }
    }
    async fn ok(&mut self, m: &str, p: Value) -> Value {
        self.next += 1;
        let id = self.next;
        self.ws.send(Message::Text(json!({"id": id, "m": m, "p": p}).to_string().into())).await.unwrap();
        loop {
            let f = self.recv(Duration::from_secs(20)).await.expect("reply timeout");
            if f["re"] == id {
                assert_eq!(f["ok"], true, "{m}: {f}");
                return f["r"].clone();
            }
            self.events.push(f);
        }
    }
    /// Pending events of a name (waits at most `wait` for new frames).
    async fn take(&mut self, name: &str, wait: Duration) -> Vec<Value> {
        let mut first = true;
        while let Some(f) = self.recv(if first { wait } else { Duration::from_millis(1) }).await {
            self.events.push(f);
            first = false;
        }
        let (hit, rest): (Vec<Value>, Vec<Value>) = self.events.drain(..).partition(|e| e["ev"] == name);
        self.events = rest;
        hit.into_iter().map(|e| e["d"].clone()).collect()
    }
}

async fn login(s: &Server, name: &str) -> Sig {
    let (ws, _) = tokio_tungstenite::connect_async(s.base.replace("http://", "ws://") + "/ws").await.unwrap();
    let mut p = Sig { ws, next: 0, events: vec![] };
    p.ok("hello", json!({"protocol": "magnup/1"})).await;
    let email = format!("{name}@t.dev");
    p.ok("auth.register", json!({"username": name, "email": email, "password": "parola123"})).await;
    let code = s.app.mailer().last_code(&email).unwrap();
    p.ok("auth.verify", json!({"username": name, "code": code})).await;
    p
}

// ------------------------------------------------------------------ fake participants

#[derive(Clone, Copy, PartialEq)]
enum Via {
    Udp,
    /// Through a proxy that drops this share of our RTP on the way to the server.
    Lossy(f64),
    /// ICE-TCP; with `slow`, the socket is read at about 20 frames a second after 3 s.
    Tcp { slow: bool },
}

#[derive(Default)]
struct Origin {
    last_arrival: Option<Instant>,
    last_transit: Option<i64>,
    jitter_ns: f64,
    max_gap: Duration,
    gaps_over_100: u64,
    count: u64,
}

#[derive(Default)]
struct Stats {
    audio: u64,
    video_frames: u64,
    video_bytes: u64,
    lat_us: Vec<u32>,
    origins: HashMap<u16, Origin>,
}

struct Shared {
    stop: AtomicBool,
    /// Measuring: before this (ns since epoch) arrivals only count, no gaps.
    measure_from: AtomicU64,
    first_audio: Mutex<Option<Instant>>,
    stats: Mutex<Stats>,
}

struct RtcPeer {
    offers: mpsc::Sender<String>,
    answers: Mutex<mpsc::Receiver<String>>,
    shared: Arc<Shared>,
}

const AUDIO_BYTES: usize = 80;

fn spawn_rtc(idx: u16, video: bool, via: Via) -> (RtcPeer, String) {
    let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
    let (local, tcp_local) = (udp.local_addr().unwrap(), matches!(via, Via::Tcp { .. }));
    let mut rtc = Rtc::builder().clear_codecs().enable_opus(true).enable_vp8(true).build();
    let (in_tx, in_rx) = mpsc::channel::<(Protocol, SocketAddr, Vec<u8>)>();
    let mut tcp_out: Option<TcpStream> = None;
    let mut tcp_pending: Option<(TcpStream, SocketAddr)> = None;
    if !tcp_local {
        rtc.add_local_candidate(Candidate::host(local, "udp").unwrap());
    }
    let mut change = rtc.sdp_api();
    let amid = change.add_media(MediaKind::Audio, Direction::SendOnly, None, None, None);
    let vmid = video.then(|| {
        let sim = Simulcast { send: vec!["l".into(), "m".into(), "h".into()], recv: vec![] };
        change.add_media(MediaKind::Video, Direction::SendOnly, None, None, Some(sim))
    });
    let (mut offer, pending) = change.apply().unwrap();
    let (offer_tx, offer_rx) = mpsc::channel::<String>();
    let (ans_tx, ans_rx) = mpsc::channel::<String>();
    let shared = Arc::new(Shared { stop: AtomicBool::new(false), measure_from: AtomicU64::new(u64::MAX), first_audio: Mutex::new(None), stats: Mutex::new(Stats::default()) });
    let sh = shared.clone();
    if tcp_local {
        // The TCP connection is opened once we know the server's address (from its answer);
        // offer a placeholder candidate now. str0m pairs it by protocol.
        let _ = &mut offer;
    }
    let offer_sdp = offer.to_sdp_string();
    std::thread::spawn(move || {
        let first = offer_rx.recv().unwrap();
        let server = server_addr(&first);
        // Where our packets go: the server, or a lossy proxy in front of it.
        let mut dest_override = None;
        match via {
            Via::Udp => {}
            Via::Lossy(p) => dest_override = Some(spawn_proxy(server, local, p, sh.clone())),
            Via::Tcp { slow } => {
                // A small receive buffer, so a slow reader backs up the server quickly.
                let sock = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::STREAM, None).unwrap();
                if slow {
                    sock.set_recv_buffer_size(8 * 1024).unwrap();
                }
                sock.connect(&server.into()).unwrap();
                let s: TcpStream = sock.into();
                s.set_nodelay(true).unwrap();
                let la = s.local_addr().unwrap();
                rtc.add_local_candidate(Candidate::host(la, "tcp").unwrap());
                let r = s.try_clone().unwrap();
                tcp_pending = Some((r, la));
                tcp_out = Some(s);
            }
        }
        rtc.sdp_api().accept_answer(pending, SdpAnswer::from_sdp_string(&first).unwrap()).unwrap();
        if tcp_local {
            // str0m skips candidates with `tcptype` when parsing; add the server's by hand.
            rtc.add_remote_candidate(Candidate::host(server, "tcp").unwrap());
        }
        if let Some((mut r, la)) = tcp_pending.take() {
            let tx = in_tx.clone();
            let slow = matches!(via, Via::Tcp { slow: true });
            std::thread::spawn(move || {
                let started = Instant::now();
                let mut len = [0u8; 2];
                loop {
                    if slow && started.elapsed() > Duration::from_secs(3) {
                        // A reader on a bad link: about 20 kB/s.
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    if r.read_exact(&mut len).is_err() {
                        return;
                    }
                    let mut data = vec![0u8; u16::from_be_bytes(len) as usize];
                    if r.read_exact(&mut data).is_err() {
                        return;
                    }
                    if tx.send((Protocol::Tcp, server, data)).is_err() {
                        return;
                    }
                }
            });
            let _ = la;
        } else {
            let tx = in_tx.clone();
            let sock = udp.try_clone().unwrap();
            std::thread::spawn(move || {
                let mut buf = vec![0u8; 2000];
                loop {
                    let Ok((n, src)) = sock.recv_from(&mut buf) else { return };
                    let src = if dest_override.is_some() { server } else { src };
                    if tx.send((Protocol::Udp, src, buf[..n].to_vec())).is_err() {
                        return;
                    }
                }
            });
        }
        let mut connected = false;
        let mut next_audio = Instant::now();
        let mut next_video = Instant::now();
        let (mut ats, mut vts, mut seq, mut frame) = (0u64, 0u64, 0u32, 0u64);
        let tcp_local_addr = tcp_out.as_ref().map(|s| s.local_addr().unwrap());
        while !sh.stop.load(Ordering::Relaxed) {
            while let Ok(sdp) = offer_rx.try_recv() {
                let ans = rtc.sdp_api().accept_offer(SdpOffer::from_sdp_string(&sdp).unwrap()).unwrap();
                ans_tx.send(ans.to_sdp_string()).unwrap();
            }
            let now = Instant::now();
            if connected && now >= next_audio {
                if let Some(w) = rtc.writer(amid) {
                    let pt = w.payload_params().find(|p| p.spec().codec == Codec::Opus).unwrap().pt();
                    let mut data = vec![0u8; AUDIO_BYTES];
                    data[0] = 0xF8;
                    data[1..3].copy_from_slice(&idx.to_be_bytes());
                    data[3..7].copy_from_slice(&seq.to_be_bytes());
                    data[7..15].copy_from_slice(&now_ns().to_be_bytes());
                    let _ = w.audio_level(-20, true).write(pt, now, MediaTime::new(ats, Frequency::FORTY_EIGHT_KHZ), data);
                }
                seq += 1;
                ats += 960;
                next_audio += Duration::from_millis(20);
            }
            if let (true, Some(vmid)) = (connected, vmid) {
                if now >= next_video {
                    let key = frame % 60 == 0;
                    for (rid, size) in [("l", 625usize), ("m", 1875), ("h", 5000)] {
                        let Some(w) = rtc.writer(vmid) else { break };
                        let pt = w.payload_params().find(|p| p.spec().codec == Codec::Vp8).unwrap().pt();
                        let mut data = vec![0x55u8; size];
                        // VP8 frame tag: bit 0 clear = keyframe; show_frame set.
                        let hdr: [u8; 10] = if key { [0x10, 0, 0, 0x9d, 0x01, 0x2a, 0x40, 0x01, 0xb4, 0x00] } else { [0x11, 0, 0, 0, 0, 0, 0, 0, 0, 0] };
                        data[..10].copy_from_slice(&hdr);
                        let _ = w.rid(Rid::from(rid)).write(pt, now, MediaTime::new(vts, Frequency::NINETY_KHZ), data);
                    }
                    frame += 1;
                    vts += 3000;
                    next_video += Duration::from_micros(33_333);
                }
            }
            let timeout = loop {
                match rtc.poll_output() {
                    Ok(Output::Transmit(t)) => {
                        if t.proto == Protocol::Tcp {
                            if let Some(s) = tcp_out.as_mut() {
                                let mut f = Vec::with_capacity(t.contents.len() + 2);
                                f.extend_from_slice(&(t.contents.len() as u16).to_be_bytes());
                                f.extend_from_slice(&t.contents);
                                let _ = s.write_all(&f);
                            }
                        } else {
                            let _ = udp.send_to(&t.contents, dest_override.unwrap_or(t.destination));
                        }
                    }
                    Ok(Output::Timeout(t)) => break t,
                    Ok(Output::Event(Event::Connected)) => connected = true,
                    Ok(Output::Event(Event::MediaData(d))) => {
                        let at = Instant::now();
                        let mut st = sh.stats.lock().unwrap();
                        if d.data.len() == AUDIO_BYTES && d.data[0] == 0xF8 {
                            st.audio += 1;
                            sh.first_audio.lock().unwrap().get_or_insert(at);
                            let origin = u16::from_be_bytes([d.data[1], d.data[2]]);
                            let sent = u64::from_be_bytes(d.data[7..15].try_into().unwrap());
                            let arrival = now_ns();
                            if arrival < sh.measure_from.load(Ordering::Relaxed) {
                                continue;
                            }
                            let transit = arrival as i64 - sent as i64;
                            if st.lat_us.len() < 2_000_000 {
                                st.lat_us.push((transit / 1000).max(0) as u32);
                            }
                            let o = st.origins.entry(origin).or_default();
                            o.count += 1;
                            if let Some(prev) = o.last_arrival {
                                let gap = at.duration_since(prev);
                                o.max_gap = o.max_gap.max(gap);
                                if gap > Duration::from_millis(100) {
                                    o.gaps_over_100 += 1;
                                }
                            }
                            if let Some(pt) = o.last_transit {
                                let dd = (transit - pt).abs() as f64;
                                o.jitter_ns += (dd - o.jitter_ns) / 16.0;
                            }
                            o.last_arrival = Some(at);
                            o.last_transit = Some(transit);
                        } else if d.data.len() > 100 {
                            st.video_frames += 1;
                            st.video_bytes += d.data.len() as u64;
                        }
                    }
                    Ok(Output::Event(_)) => {}
                    Err(_) => break Instant::now() + Duration::from_millis(5),
                }
            };
            let wait = timeout.min(next_audio).saturating_duration_since(Instant::now()).min(Duration::from_millis(20));
            match in_rx.recv_timeout(wait) {
                Ok((proto, source, data)) => {
                    let destination = if proto == Protocol::Tcp { tcp_local_addr.unwrap() } else { local };
                    if let Ok(contents) = data.as_slice().try_into() {
                        let _ = rtc.handle_input(Input::Receive(Instant::now(), Receive { proto, source, destination, contents }));
                    }
                    // Take whatever else is waiting before the next timeout round.
                    while let Ok((proto, source, data)) = in_rx.try_recv() {
                        let destination = if proto == Protocol::Tcp { tcp_local_addr.unwrap() } else { local };
                        if let Ok(contents) = data.as_slice().try_into() {
                            let _ = rtc.handle_input(Input::Receive(Instant::now(), Receive { proto, source, destination, contents }));
                        }
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => return,
            }
            let _ = rtc.handle_input(Input::Timeout(Instant::now()));
        }
    });
    (RtcPeer { offers: offer_tx, answers: Mutex::new(ans_rx), shared }, offer_sdp)
}

/// The server's host address in its answer (UDP and TCP use the same port).
fn server_addr(sdp: &str) -> SocketAddr {
    for l in sdp.lines() {
        if let Some(c) = l.strip_prefix("a=candidate:") {
            let f: Vec<&str> = c.split_whitespace().collect();
            if f.len() > 5 {
                return format!("{}:{}", f[4], f[5]).parse().unwrap();
            }
        }
    }
    panic!("no candidate in answer");
}

/// A UDP proxy between one peer and the server. Drops `loss` of the peer's RTP (not STUN,
/// DTLS or RTCP) after a 2 s warm-up. Returns the address the peer sends to.
fn spawn_proxy(server: SocketAddr, peer: SocketAddr, loss: f64, sh: Arc<Shared>) -> SocketAddr {
    let front = UdpSocket::bind("127.0.0.1:0").unwrap();
    let back = UdpSocket::bind("127.0.0.1:0").unwrap();
    let front_addr = front.local_addr().unwrap();
    let (f2, b2) = (front.try_clone().unwrap(), back.try_clone().unwrap());
    let started = Instant::now();
    std::thread::spawn(move || {
        let mut buf = vec![0u8; 2000];
        let mut rng: u64 = 0x9E37_79B9_7F4A_7C15;
        loop {
            let Ok((n, _)) = front.recv_from(&mut buf) else { return };
            if sh.stop.load(Ordering::Relaxed) {
                return;
            }
            let rtp = n > 12 && (128..192).contains(&buf[0]) && !(192..224).contains(&buf[1]);
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            let drop = rtp && started.elapsed() > Duration::from_secs(2) && (rng % 10_000) as f64 / 10_000.0 < loss;
            if !drop {
                let _ = back.send_to(&buf[..n], server);
            }
        }
    });
    std::thread::spawn(move || {
        let mut buf = vec![0u8; 2000];
        loop {
            let Ok((n, _)) = b2.recv_from(&mut buf) else { return };
            let _ = f2.send_to(&buf[..n], peer);
        }
    });
    front_addr
}

/// Relays the server's offers to the peer and its answers back, until `stop`.
async fn relay(mut sig: Sig, peer: Arc<RtcPeer>, room: String, stop: Arc<AtomicBool>) -> Sig {
    while !stop.load(Ordering::Relaxed) {
        for off in sig.take("voice.offer", Duration::from_millis(15)).await {
            peer.offers.send(off["sdp"].as_str().unwrap().to_string()).unwrap();
        }
        let answers: Vec<String> = {
            let rx = peer.answers.lock().unwrap();
            std::iter::from_fn(|| rx.try_recv().ok()).collect()
        };
        for ans in answers {
            sig.ok("voice.answer", json!({"room": room, "sdp": ans})).await;
        }
    }
    sig
}

async fn join(sig: &mut Sig, room: &str, idx: u16, video: bool, via: Via) -> Arc<RtcPeer> {
    sig.ok("voice.join", json!({"room": room})).await;
    let (peer, offer) = spawn_rtc(idx, video, via);
    let mut tracks = json!({"0": "audio"});
    if video {
        tracks["1"] = json!("camera");
    }
    let ans = sig.ok("voice.offer", json!({"room": room, "sdp": offer, "tracks": tracks})).await;
    peer.offers.send(ans["sdp"].as_str().unwrap().to_string()).unwrap();
    Arc::new(peer)
}

// ------------------------------------------------------------------ measurements

/// CPU time (ms) of this process's threads whose name starts with `prefix`.
fn thread_cpu_ms(prefix: &str) -> f64 {
    let tick = 100.0; // USER_HZ on Linux
    let mut total = 0.0;
    let Ok(dir) = std::fs::read_dir("/proc/self/task") else { return 0.0 };
    for t in dir.flatten() {
        let comm = std::fs::read_to_string(t.path().join("comm")).unwrap_or_default();
        if !comm.trim().starts_with(prefix) {
            continue;
        }
        let stat = std::fs::read_to_string(t.path().join("stat")).unwrap_or_default();
        let after = stat.rsplit_once(')').map(|x| x.1).unwrap_or("");
        let f: Vec<&str> = after.split_whitespace().collect();
        if f.len() > 13 {
            let ut: f64 = f[11].parse().unwrap_or(0.0);
            let st: f64 = f[12].parse().unwrap_or(0.0);
            total += (ut + st) * 1000.0 / tick;
        }
    }
    total
}

fn pct(v: &mut [u32], p: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_unstable();
    v[((v.len() as f64 - 1.0) * p) as usize] as f64 / 1000.0
}

struct Summary {
    audio_pps: f64,
    video_fps: f64,
    video_kbps: f64,
    p50: f64,
    p99: f64,
    jitter_ms: f64,
    max_gap_ms: f64,
    gaps_over_100: u64,
}

fn summarize(peers: &[Arc<RtcPeer>], secs: f64, only_origin: Option<u16>) -> Summary {
    let mut lat = Vec::new();
    let (mut audio, mut vf, mut vb, mut jit, mut jn, mut gap, mut g100) = (0u64, 0u64, 0u64, 0.0, 0.0, Duration::ZERO, 0u64);
    for p in peers {
        let st = p.shared.stats.lock().unwrap();
        lat.extend_from_slice(&st.lat_us);
        vf += st.video_frames;
        vb += st.video_bytes;
        for (o, s) in &st.origins {
            if only_origin.is_some_and(|x| x != *o) {
                continue;
            }
            audio += s.count;
            jit += s.jitter_ns;
            jn += 1.0;
            gap = gap.max(s.max_gap);
            g100 += s.gaps_over_100;
        }
    }
    Summary {
        audio_pps: audio as f64 / secs,
        video_fps: vf as f64 / secs,
        video_kbps: vb as f64 * 8.0 / 1000.0 / secs,
        p50: pct(&mut lat, 0.5),
        p99: pct(&mut lat, 0.99),
        jitter_ms: if jn > 0.0 { jit / jn / 1e6 } else { 0.0 },
        max_gap_ms: gap.as_secs_f64() * 1000.0,
        gaps_over_100: g100,
    }
}

fn reset(peers: &[Arc<RtcPeer>]) {
    let from = now_ns();
    for p in peers {
        p.shared.measure_from.store(from, Ordering::Relaxed);
        *p.shared.stats.lock().unwrap() = Stats::default();
    }
}

/// Everyone in one room; returns the peers once all hear each other.
async fn room_of(s: &Server, n: usize, video: usize, vias: &[Via]) -> (Vec<Arc<RtcPeer>>, Arc<AtomicBool>, Vec<tokio::task::JoinHandle<Sig>>) {
    let stop = Arc::new(AtomicBool::new(false));
    let mut peers = Vec::new();
    let mut tasks = Vec::new();
    for i in 0..n {
        let mut sig = login(s, &format!("kisi{i}")).await;
        sig.ok("channel.join", json!({"name": "#oda", "kind": "voice"})).await;
        let via = vias.get(i).copied().unwrap_or(Via::Udp);
        let peer = join(&mut sig, "#oda", i as u16, i < video, via).await;
        peers.push(peer.clone());
        tasks.push(tokio::spawn(relay(sig, peer, "#oda".into(), stop.clone())));
    }
    // Wait until every peer hears every other.
    let deadline = Instant::now() + Duration::from_secs(30);
    while n > 1 && Instant::now() <= deadline + Duration::from_secs(1) {
        let ok = peers.iter().all(|p| p.shared.stats.lock().unwrap().audio > 0) && {
            reset(&peers);
            tokio::time::sleep(Duration::from_millis(500)).await;
            peers.iter().all(|p| p.shared.stats.lock().unwrap().origins.len() >= n - 1)
        };
        if ok || Instant::now() > deadline {
            if !ok {
                eprintln!("uyarı: herkes herkesi duymuyor");
            }
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    (peers, stop, tasks)
}

async fn stop_all(peers: &[Arc<RtcPeer>], stop: Arc<AtomicBool>, tasks: Vec<tokio::task::JoinHandle<Sig>>) {
    stop.store(true, Ordering::Relaxed);
    for t in tasks {
        let _ = t.await;
    }
    for p in peers {
        p.shared.stop.store(true, Ordering::Relaxed);
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
}

async fn bench_load(n: usize, video: usize, secs: u64) {
    let s = start_server().await;
    let (peers, stop, tasks) = room_of(&s, n, video, &[]).await;
    // Let the bandwidth estimates settle, then measure.
    tokio::time::sleep(Duration::from_secs(if video > 0 { 5 } else { 1 })).await;
    reset(&peers);
    let cpu0 = thread_cpu_ms("magnupd-sfu");
    let all0 = thread_cpu_ms("");
    let t0 = Instant::now();
    tokio::time::sleep(Duration::from_secs(secs)).await;
    let el = t0.elapsed().as_secs_f64();
    let cpu = (thread_cpu_ms("magnupd-sfu") - cpu0) / el / 10.0;
    let all = (thread_cpu_ms("") - all0) / el / 10.0;
    let ev = thread_cpu_ms("magnupd-voice");
    let sm = summarize(&peers, el, None);
    let expected = (n * (n - 1)) as f64 * 50.0;
    println!(
        "load peers={n} video={video} secs={secs}: audio {:.0} pkt/s heard (expected {:.0}), video {:.0} frames/s {:.0} kbps; media thread CPU {cpu:.1}% (process {all:.0}%, voice-events {:.1} ms total); delay p50 {:.2} ms p99 {:.2} ms; jitter {:.2} ms; longest gap {:.0} ms; gaps>100ms {}",
        sm.audio_pps, expected, sm.video_fps, sm.video_kbps, ev, sm.p50, sm.p99, sm.jitter_ms, sm.max_gap_ms, sm.gaps_over_100
    );
    stop_all(&peers, stop, tasks).await;
}

async fn bench_loss(loss: f64, secs: u64) {
    let s = start_server().await;
    let (peers, stop, tasks) = room_of(&s, 2, 0, &[Via::Lossy(loss / 100.0), Via::Udp]).await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    reset(&peers);
    let t0 = Instant::now();
    tokio::time::sleep(Duration::from_secs(secs)).await;
    let sm = summarize(&peers[1..], t0.elapsed().as_secs_f64(), Some(0));
    println!(
        "loss {loss}% secs={secs}: heard {:.1} pkt/s of 50 sent; longest gap {:.0} ms; gaps>100ms {}; delay p50 {:.2} ms p99 {:.2} ms; jitter {:.2} ms",
        sm.audio_pps, sm.max_gap_ms, sm.gaps_over_100, sm.p50, sm.p99, sm.jitter_ms
    );
    stop_all(&peers, stop, tasks).await;
}

async fn bench_setup(rounds: usize) {
    let s = start_server().await;
    let (peers, stop, tasks) = room_of(&s, 1, 0, &[]).await;
    let mut sig = login(&s, "gelen").await;
    sig.ok("channel.join", json!({"name": "#oda"})).await;
    let mut times = Vec::new();
    for i in 0..rounds {
        let t0 = Instant::now();
        let peer = join(&mut sig, "#oda", 100 + i as u16, false, Via::Udp).await;
        let lstop = Arc::new(AtomicBool::new(false));
        let task = tokio::spawn(relay(sig, peer.clone(), "#oda".into(), lstop.clone()));
        let deadline = Instant::now() + Duration::from_secs(10);
        let first = loop {
            if let Some(t) = *peer.shared.first_audio.lock().unwrap() {
                break Some(t);
            }
            if Instant::now() > deadline {
                break None;
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        };
        lstop.store(true, Ordering::Relaxed);
        sig = task.await.unwrap();
        if let Some(t) = first {
            times.push(t.duration_since(t0).as_secs_f64() * 1000.0);
        }
        sig.ok("voice.leave", json!({"room": "#oda"})).await;
        peer.shared.stop.store(true, Ordering::Relaxed);
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let med = times.get(times.len() / 2).copied().unwrap_or(f64::NAN);
    println!("setup rounds={rounds}: voice.join → first audio heard: median {med:.0} ms, min {:.0}, max {:.0} ({} of {rounds} succeeded)", times.first().unwrap_or(&f64::NAN), times.last().unwrap_or(&f64::NAN), times.len());
    stop_all(&peers, stop, tasks).await;
}

async fn bench_slowtcp(n: usize, secs: u64) {
    let s = start_server().await;
    let mut vias = vec![Via::Udp; n];
    vias.push(Via::Tcp { slow: true });
    // Two of the UDP people send a camera too: enough to fill the slow reader's buffers.
    let (peers, stop, tasks) = room_of(&s, n + 1, 2.min(n), &vias).await;
    // The slow reader starts lagging 3 s after it connected: measure from before that.
    reset(&peers);
    let t0 = Instant::now();
    tokio::time::sleep(Duration::from_secs(secs)).await;
    let sm = summarize(&peers[..n], t0.elapsed().as_secs_f64(), None);
    let slow = summarize(&peers[n..], t0.elapsed().as_secs_f64(), None);
    println!("  (the slow TCP reader itself: {:.0} audio pkt/s, {:.0} video frames/s, longest gap {:.0} ms)", slow.audio_pps, slow.video_fps, slow.max_gap_ms);
    let expected = (n * n) as f64 * 50.0;
    println!(
        "slowtcp udp peers={n} + 1 slow TCP reader, secs={secs}: UDP people heard {:.0} pkt/s (expected {expected:.0}); longest gap {:.0} ms; gaps>100ms {}; delay p50 {:.2} ms p99 {:.2} ms",
        sm.audio_pps, sm.max_gap_ms, sm.gaps_over_100, sm.p50, sm.p99
    );
    stop_all(&peers, stop, tasks).await;
}

fn main() {
    let _ = epoch();
    if std::env::var_os("RUST_LOG").is_some() {
        tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::from_default_env()).init();
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize, d: f64| args.get(i).and_then(|x| x.parse::<f64>().ok()).unwrap_or(d);
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    rt.block_on(async {
        match args.first().map(String::as_str).unwrap_or("all") {
            "load" => bench_load(arg(1, 10.0) as usize, arg(2, 0.0) as usize, arg(3, 10.0) as u64).await,
            "loss" => bench_loss(arg(1, 3.0), arg(2, 15.0) as u64).await,
            "setup" => bench_setup(arg(1, 10.0) as usize).await,
            "slowtcp" => bench_slowtcp(arg(1, 4.0) as usize, arg(2, 10.0) as u64).await,
            _ => {
                bench_load(10, 0, 10).await;
                bench_load(4, 2, 10).await;
                bench_loss(3.0, 15).await;
                bench_setup(10).await;
                bench_slowtcp(4, 10).await;
            }
        }
    });
    std::process::exit(0);
}
