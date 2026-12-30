//! Voice rooms end to end: two str0m peers talk through the server's SFU.

use futures_util::{SinkExt, StreamExt};
use magnupd::{App, Config};
use serde_json::{json, Value};
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};
use str0m::change::{SdpAnswer, SdpOffer};
use str0m::media::{Direction, Frequency, MediaKind, MediaTime};
use str0m::net::{Protocol, Receive};
use str0m::rtp::VideoOrientation;
use str0m::{Candidate, Event, Input, Output, Rtc};
use tokio_tungstenite::tungstenite::Message;

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

struct Peer {
    ws: Ws,
    next: u64,
    events: Vec<Value>,
}

impl Peer {
    async fn recv(&mut self) -> Value {
        loop {
            let m = tokio::time::timeout(Duration::from_secs(10), self.ws.next()).await.expect("timeout").unwrap().unwrap();
            if let Message::Text(t) = m {
                return serde_json::from_str(t.as_str()).unwrap();
            }
        }
    }
    async fn ok(&mut self, m: &str, p: Value) -> Value {
        self.next += 1;
        let id = self.next;
        self.ws.send(Message::Text(json!({"id": id, "m": m, "p": p}).to_string().into())).await.unwrap();
        loop {
            let f = self.recv().await;
            if f["re"] == id {
                assert_eq!(f["ok"], true, "{m}: {f}");
                return f["r"].clone();
            }
            self.events.push(f);
        }
    }
    async fn code(&mut self, m: &str, p: Value) -> String {
        self.next += 1;
        let id = self.next;
        self.ws.send(Message::Text(json!({"id": id, "m": m, "p": p}).to_string().into())).await.unwrap();
        loop {
            let f = self.recv().await;
            if f["re"] == id {
                assert_eq!(f["ok"], false, "{m} should fail: {f}");
                return f["err"]["code"].as_str().unwrap().to_string();
            }
            self.events.push(f);
        }
    }
    /// Pending events of a name, without blocking long.
    async fn take_events(&mut self, name: &str) -> Vec<Value> {
        while let Ok(Some(Ok(Message::Text(t)))) = tokio::time::timeout(Duration::from_millis(20), self.ws.next()).await {
            self.events.push(serde_json::from_str(t.as_str()).unwrap());
        }
        let (hit, rest): (Vec<Value>, Vec<Value>) = self.events.drain(..).partition(|e| e["ev"] == name);
        self.events = rest;
        hit.into_iter().map(|e| e["d"].clone()).collect()
    }
}

async fn login(base: &str, app: &App, name: &str) -> Peer {
    let (ws, _) = tokio_tungstenite::connect_async(base.replace("http://", "ws://") + "/ws").await.unwrap();
    let mut p = Peer { ws, next: 0, events: vec![] };
    p.ok("hello", json!({"protocol": "magnup/1"})).await;
    let email = format!("{name}@t.dev");
    p.ok("auth.register", json!({"username": name, "email": email, "password": "parola123"})).await;
    let code = app.mailer().last_code(&email).unwrap();
    p.ok("auth.verify", json!({"username": name, "code": code})).await;
    p
}

/// A WebRTC peer on its own thread. Sends a silent Opus frame every 20 ms and counts
/// the audio it receives. Offers from the server come in on `offers`, answers go out.
struct RtcPeer {
    offers: mpsc::Sender<String>,
    answers: mpsc::Receiver<String>,
    received: Arc<AtomicUsize>,
    /// Asks the peer for an ICE restart: its new offer comes out of `reoffers`, the
    /// server's answer goes into `reanswers`.
    restart: mpsc::Sender<()>,
    reoffers: mpsc::Receiver<String>,
    reanswers: mpsc::Sender<String>,
    /// Camera frames received, and how many of them carried a 90° rotation (CVO).
    video: Arc<AtomicUsize>,
    rotated: Arc<AtomicUsize>,
}

fn spawn_rtc() -> (RtcPeer, String) {
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    let local: SocketAddr = socket.local_addr().unwrap();
    let mut rtc = Rtc::builder().clear_codecs().enable_opus(true).build();
    rtc.add_local_candidate(Candidate::host(local, "udp").unwrap());
    let mut change = rtc.sdp_api();
    let mid = change.add_media(MediaKind::Audio, Direction::SendOnly, None, None, None);
    let (offer, pending) = change.apply().unwrap();
    let (offer_tx, offer_rx) = mpsc::channel::<String>();
    let (ans_tx, ans_rx) = mpsc::channel::<String>();
    let received = Arc::new(AtomicUsize::new(0));
    let got = received.clone();
    let offer_sdp = offer.to_sdp_string();
    let (restart_tx, restart_rx) = mpsc::channel::<()>();
    let (reoffer_tx, reoffer_rx) = mpsc::channel::<String>();
    let (reans_tx, reans_rx) = mpsc::channel::<String>();
    // The first message on offer_rx is the server's answer to our offer.
    std::thread::spawn(move || {
        let first = offer_rx.recv().unwrap();
        rtc.sdp_api().accept_answer(pending, SdpAnswer::from_sdp_string(&first).unwrap()).unwrap();
        let mut buf = vec![0u8; 2000];
        let mut connected = false;
        let mut next_send = Instant::now();
        let mut ts: u64 = 0;
        let started = Instant::now();
        let mut restarting = None;
        while started.elapsed() < Duration::from_secs(20) {
            if restart_rx.try_recv().is_ok() {
                let mut change = rtc.sdp_api();
                change.ice_restart(true);
                let (offer, pending) = change.apply().unwrap();
                reoffer_tx.send(offer.to_sdp_string()).unwrap();
                restarting = Some(pending);
            }
            if let Some(pending) = restarting.take() {
                match reans_rx.try_recv() {
                    Ok(sdp) => rtc.sdp_api().accept_answer(pending, SdpAnswer::from_sdp_string(&sdp).unwrap()).unwrap(),
                    Err(_) => restarting = Some(pending),
                }
            }
            while let Ok(sdp) = offer_rx.try_recv() {
                let ans = rtc.sdp_api().accept_offer(SdpOffer::from_sdp_string(&sdp).unwrap()).unwrap();
                ans_tx.send(ans.to_sdp_string()).unwrap();
            }
            if connected && Instant::now() >= next_send {
                if let Some(w) = rtc.writer(mid) {
                    let pt = w.payload_params().next().unwrap().pt();
                    let _ = w.audio_level(-20, true).write(pt, Instant::now(), MediaTime::new(ts, Frequency::FORTY_EIGHT_KHZ), vec![0xF8, 0xFF, 0xFE]);
                }
                ts += 960;
                next_send += Duration::from_millis(20);
            }
            let timeout = loop {
                match rtc.poll_output().unwrap() {
                    Output::Transmit(t) => {
                        socket.send_to(&t.contents, t.destination).unwrap();
                    }
                    Output::Timeout(t) => break t,
                    Output::Event(Event::Connected) => connected = true,
                    Output::Event(Event::MediaData(_)) => {
                        got.fetch_add(1, Ordering::SeqCst);
                    }
                    Output::Event(_) => {}
                }
            };
            let wait = timeout.min(next_send).saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
            socket.set_read_timeout(Some(wait.min(Duration::from_millis(20)))).unwrap();
            if let Ok((n, source)) = socket.recv_from(&mut buf) {
                if let Ok(contents) = buf[..n].try_into() {
                    let _ = rtc.handle_input(Input::Receive(Instant::now(), Receive { proto: Protocol::Udp, source, destination: local, contents }));
                }
            }
            let _ = rtc.handle_input(Input::Timeout(Instant::now()));
        }
    });
    (RtcPeer { offers: offer_tx, answers: ans_rx, received, restart: restart_tx, reoffers: reoffer_rx, reanswers: reans_tx, video: Default::default(), rotated: Default::default() }, offer_sdp)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_people_hear_each_other() {
    let dir = tempfile::tempdir().unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let mut cfg = Config {
        public_url: format!("http://{addr}"),
        data_dir: dir.path().to_path_buf(),
        registration: "open".into(),
        skip_setup: true,
        ..Config::default()
    };
    cfg.voice.public_ip = "127.0.0.1".into();
    cfg.voice.udp_port = 0;
    cfg.voice.tcp = std::env::var("NO_TCP").is_err();
    let app = App::open(cfg).unwrap();
    magnupd::voice::start(&app).await;
    assert!(app.voice.running());
    let router = magnupd::router(app.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let base = format!("http://{addr}");

    let mut a = login(&base, &app, "ayse").await;
    let mut b = login(&base, &app, "burak").await;
    a.ok("channel.join", json!({"name": "#oda", "kind": "voice"})).await;
    b.ok("channel.join", json!({"name": "#oda"})).await;

    let r = a.ok("voice.join", json!({"room": "#oda"})).await;
    assert_eq!(r["participants"][0]["user"], "ayse");
    let (ra, offer_a) = spawn_rtc();
    let ans = a.ok("voice.offer", json!({"room": "#oda", "sdp": offer_a})).await;
    ra.offers.send(ans["sdp"].as_str().unwrap().to_string()).unwrap();

    b.ok("voice.join", json!({"room": "#oda"})).await;
    let (rb, offer_b) = spawn_rtc();
    let ans = b.ok("voice.offer", json!({"room": "#oda", "sdp": offer_b})).await;
    rb.offers.send(ans["sdp"].as_str().unwrap().to_string()).unwrap();

    // Relay server offers to the peers and their answers back, until both hear audio.
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut saw_streams = false;
    while Instant::now() < deadline {
        for (peer, rtc) in [(&mut a, &ra), (&mut b, &rb)] {
            for off in peer.take_events("voice.offer").await {
                if off["streams"].as_object().is_some_and(|m| !m.is_empty()) {
                    saw_streams = true;
                }
                rtc.offers.send(off["sdp"].as_str().unwrap().to_string()).unwrap();
            }
            while let Ok(ans) = rtc.answers.try_recv() {
                peer.ok("voice.answer", json!({"room": "#oda", "sdp": ans})).await;
            }
        }
        if ra.received.load(Ordering::SeqCst) > 5 && rb.received.load(Ordering::SeqCst) > 5 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    assert!(saw_streams, "server offers name whose stream each line carries");
    assert!(rb.received.load(Ordering::SeqCst) > 5, "Burak should hear Ayşe");
    assert!(ra.received.load(Ordering::SeqCst) > 5, "Ayşe should hear Burak");

    // Room state reached members, including speaking.
    let states = a.take_events("voice.state").await;
    assert!(states.iter().any(|s| s["participants"].as_array().unwrap().len() == 2));
    assert!(states.iter().any(|s| s["participants"].as_array().unwrap().iter().any(|p| p["speaking"] == true)), "speaking indicator");

    b.ok("voice.mute", json!({"room": "#oda", "muted": true})).await;
    b.ok("voice.leave", json!({"room": "#oda"})).await;
    let states = a.take_events("voice.state").await;
    assert_eq!(states.last().unwrap()["participants"].as_array().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn one_to_one_calls() {
    let dir = tempfile::tempdir().unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let mut cfg = Config {
        public_url: format!("http://{addr}"),
        data_dir: dir.path().to_path_buf(),
        registration: "open".into(),
        skip_setup: true,
        ..Config::default()
    };
    cfg.voice.public_ip = "127.0.0.1".into();
    cfg.voice.udp_port = 0;
    cfg.voice.ring_seconds = 1;
    let app = App::open(cfg).unwrap();
    magnupd::voice::start(&app).await;
    let router = magnupd::router(app.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let base = format!("http://{addr}");
    let mut a = login(&base, &app, "ayse").await;
    let mut b = login(&base, &app, "burak").await;

    // Ringing, then accepted: both may join the private room.
    let r = a.ok("call.start", json!({"user": "burak", "video": true})).await;
    let id = r["id"].as_u64().unwrap();
    let room = r["room"].as_str().unwrap().to_string();
    let ring = wait_event(&mut b, "call.ringing").await;
    assert_eq!(ring["from"], "ayse");
    assert_eq!(ring["video"], true);
    let acc = b.ok("call.accept", json!({"id": id})).await;
    assert_eq!(acc["room"], room);
    let st = wait_event(&mut a, "call.state").await;
    assert_eq!(st["state"], "active");
    a.ok("voice.join", json!({"room": room})).await;
    b.ok("voice.join", json!({"room": room})).await;
    let vs = wait_event(&mut a, "voice.state").await;
    assert_eq!(vs["room"], room);
    // A third person cannot join someone else's call.
    let mut c = login(&base, &app, "cem").await;
    c.next += 1;
    let f = {
        c.ws.send(Message::Text(json!({"id": c.next, "m": "voice.join", "p": {"room": room}}).to_string().into())).await.unwrap();
        loop {
            let f = c.recv().await;
            if f["re"] == c.next {
                break f;
            }
        }
    };
    assert_eq!(f["ok"], false);
    // Leaving ends the call for both and leaves a record in the private conversation.
    b.ok("voice.leave", json!({"room": room})).await;
    let end = wait_event(&mut a, "call.state").await;
    assert_eq!(end["state"], "ended");
    let rec = wait_event(&mut a, "message.new").await;
    assert!(rec["message"]["text"].as_str().unwrap().starts_with("📞 Görüntülü arama · 0:0"), "{rec}");

    // Declined.
    let id = a.ok("call.start", json!({"user": "burak"})).await["id"].as_u64().unwrap();
    wait_event(&mut b, "call.ringing").await;
    b.ok("call.decline", json!({"id": id})).await;
    assert_eq!(wait_event(&mut a, "call.state").await["reason"], "declined");
    assert_eq!(wait_event(&mut a, "message.new").await["message"]["text"], "📞 Sesli arama reddedildi");

    // Not answered within the ring time: missed.
    a.ok("call.start", json!({"user": "burak"})).await;
    wait_event(&mut b, "call.ringing").await;
    loop {
        let st = wait_event(&mut b, "call.state").await;
        if st["reason"] == "missed" {
            break;
        }
    }
    loop {
        let m = wait_event(&mut b, "message.new").await;
        if m["message"]["text"] == "📞 Cevapsız sesli arama" {
            break;
        }
    }
}

async fn wait_event(p: &mut Peer, name: &str) -> Value {
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        if let Some(pos) = p.events.iter().position(|e| e["ev"] == name) {
            return p.events.remove(pos)["d"].clone();
        }
        assert!(Instant::now() < deadline, "no {name}");
        let f = p.recv().await;
        p.events.push(f);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stage_rooms_and_voice_moderation() {
    let dir = tempfile::tempdir().unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let mut cfg = Config { public_url: format!("http://{addr}"), data_dir: dir.path().to_path_buf(), registration: "open".into(), skip_setup: true, ..Config::default() };
    cfg.voice.public_ip = "127.0.0.1".into();
    cfg.voice.udp_port = 0;
    let app = App::open(cfg).unwrap();
    magnupd::voice::start(&app).await;
    let router = magnupd::router(app.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let base = format!("http://{addr}");
    let mut a = login(&base, &app, "ayse").await;
    let mut b = login(&base, &app, "burak").await;

    // Whoever opens a stage manages it and starts on stage; others listen.
    a.ok("channel.join", json!({"name": "#sahne", "kind": "stage"})).await;
    b.ok("channel.join", json!({"name": "#sahne"})).await;
    let r = a.ok("voice.join", json!({"room": "#sahne"})).await;
    assert_eq!(r["participants"][0]["speaker"], true);
    let r = b.ok("voice.join", json!({"room": "#sahne"})).await;
    let me = r["participants"].as_array().unwrap().iter().find(|x| x["user"] == "burak").unwrap().clone();
    assert_eq!(me["speaker"], false);
    assert_eq!(me["muted"], true);
    assert_eq!(b.code("voice.mute", json!({"room": "#sahne", "muted": false})).await, "forbidden");
    b.ok("voice.hand", json!({"room": "#sahne", "up": true})).await;
    let st = loop {
        let st = wait_event(&mut a, "voice.state").await;
        if st["participants"].as_array().unwrap().iter().any(|x| x["user"] == "burak" && x["hand"] == true) {
            break st;
        }
    };
    assert_eq!(st["room"], "#sahne");
    // Invited on stage, Burak may speak.
    a.ok("voice.moderate", json!({"room": "#sahne", "user": "burak", "action": "speaker"})).await;
    b.ok("voice.mute", json!({"room": "#sahne", "muted": false})).await;
    // Muted by the moderator, he cannot unmute himself until released.
    a.ok("voice.moderate", json!({"room": "#sahne", "user": "burak", "action": "mute"})).await;
    assert_eq!(b.code("voice.mute", json!({"room": "#sahne", "muted": false})).await, "forbidden");
    a.ok("voice.moderate", json!({"room": "#sahne", "user": "burak", "action": "unmute"})).await;
    b.ok("voice.mute", json!({"room": "#sahne", "muted": false})).await;
    // Listeners cannot moderate; the moderator can remove someone.
    assert_eq!(b.code("voice.moderate", json!({"room": "#sahne", "user": "ayse", "action": "kick"})).await, "forbidden");
    a.ok("voice.moderate", json!({"room": "#sahne", "user": "burak", "action": "kick"})).await;
    assert_eq!(wait_event(&mut b, "voice.kicked").await["room"], "#sahne");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn who_may_call_and_blocking() {
    let dir = tempfile::tempdir().unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let mut cfg = Config { public_url: format!("http://{addr}"), data_dir: dir.path().to_path_buf(), registration: "open".into(), skip_setup: true, ..Config::default() };
    cfg.voice.public_ip = "127.0.0.1".into();
    cfg.voice.udp_port = 0;
    let app = App::open(cfg).unwrap();
    magnupd::voice::start(&app).await;
    let router = magnupd::router(app.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let base = format!("http://{addr}");
    let mut a = login(&base, &app, "ayse").await;
    let mut b = login(&base, &app, "burak").await;

    // Nobody may call Burak.
    let r = b.ok("privacy.set", json!({"calls": "nobody"})).await;
    assert_eq!(r["privacy"]["calls"], "nobody");
    assert_eq!(a.code("call.start", json!({"user": "burak"})).await, "forbidden");

    // Only people he wrote to: Ayşe is not one yet, a call record does not count.
    b.ok("privacy.set", json!({"calls": "contacts"})).await;
    assert_eq!(a.code("call.start", json!({"user": "burak"})).await, "forbidden");
    a.ok("msg.send", json!({"target": "@burak", "text": "merhaba"})).await;
    assert_eq!(a.code("call.start", json!({"user": "burak"})).await, "forbidden");
    b.ok("msg.send", json!({"target": "@ayse", "text": "selam"})).await;
    let id = a.ok("call.start", json!({"user": "burak"})).await["id"].as_u64().unwrap();
    a.ok("call.end", json!({"id": id})).await;

    // Burak blocks Ayşe: no messages, calls or nudges; she is not told why.
    b.ok("privacy.set", json!({"calls": "everyone"})).await;
    let r = b.ok("user.block", json!({"user": "ayse"})).await;
    assert_eq!(r["blocks"], json!(["ayse"]));
    assert_eq!(a.code("msg.send", json!({"target": "@burak", "text": "neden?"})).await, "forbidden");
    assert_eq!(a.code("call.start", json!({"user": "burak"})).await, "forbidden");
    assert_eq!(a.ok("fun.send", json!({"target": "@burak", "kind": "nudge"})).await["delivered"], false);
    // He cannot write to her either until he unblocks.
    assert_eq!(b.code("msg.send", json!({"target": "@ayse", "text": "x"})).await, "forbidden");

    b.ok("user.unblock", json!({"user": "ayse"})).await;
    a.ok("msg.send", json!({"target": "@burak", "text": "tamam"})).await;
}

// ------------------------------------------------------------------ 4.0 (karar 0053)

struct Srv {
    app: Arc<App>,
    base: String,
    _dir: tempfile::TempDir,
}

async fn start_voice(f: impl FnOnce(&mut Config)) -> Srv {
    let dir = tempfile::tempdir().unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let mut cfg = Config { public_url: format!("http://{addr}"), data_dir: dir.path().to_path_buf(), registration: "open".into(), skip_setup: true, ..Config::default() };
    cfg.voice.public_ip = "127.0.0.1".into();
    cfg.voice.udp_port = 0;
    f(&mut cfg);
    let app = App::open(cfg).unwrap();
    magnupd::voice::start(&app).await;
    let router = magnupd::router(app.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    Srv { app, base: format!("http://{addr}"), _dir: dir }
}

/// Registers and logs in; returns the connection and its session token.
async fn login_token(s: &Srv, name: &str) -> (Peer, String) {
    let (ws, _) = tokio_tungstenite::connect_async(s.base.replace("http://", "ws://") + "/ws").await.unwrap();
    let mut p = Peer { ws, next: 0, events: vec![] };
    p.ok("hello", json!({"protocol": "magnup/1"})).await;
    let email = format!("{name}@t.dev");
    p.ok("auth.register", json!({"username": name, "email": email, "password": "parola123"})).await;
    let code = s.app.mailer().last_code(&email).unwrap();
    let r = p.ok("auth.verify", json!({"username": name, "code": code})).await;
    (p, r["token"].as_str().unwrap().to_string())
}

/// A new connection of an existing session.
async fn resume(s: &Srv, token: &str) -> Peer {
    let (ws, _) = tokio_tungstenite::connect_async(s.base.replace("http://", "ws://") + "/ws").await.unwrap();
    let mut p = Peer { ws, next: 0, events: vec![] };
    p.ok("hello", json!({"protocol": "magnup/1"})).await;
    p.ok("auth.resume", json!({"token": token})).await;
    p
}

/// Relays server offers and peer answers until `done` says stop (or 15 s pass).
async fn relay_until(pairs: &mut [(&mut Peer, &RtcPeer, &str)], done: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline && !done() {
        for (peer, rtc, room) in pairs.iter_mut() {
            for off in peer.take_events("voice.offer").await {
                rtc.offers.send(off["sdp"].as_str().unwrap().to_string()).unwrap();
            }
            while let Ok(ans) = rtc.answers.try_recv() {
                peer.ok("voice.answer", json!({"room": *room, "sdp": ans})).await;
            }
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn speaking_goes_to_the_room_only_and_dtx_is_asked() {
    let s = start_voice(|_| {}).await;
    let (mut a, _) = login_token(&s, "ayse").await;
    let (mut b, _) = login_token(&s, "burak").await;
    let (mut c, _) = login_token(&s, "cem").await;
    a.ok("channel.join", json!({"name": "#oda", "kind": "voice"})).await;
    b.ok("channel.join", json!({"name": "#oda"})).await;
    c.ok("channel.join", json!({"name": "#oda"})).await;
    // Ayşe's app understands voice.speaking; Burak's is an older one.
    a.ok("voice.join", json!({"room": "#oda", "features": ["speaking"]})).await;
    let (ra, offer_a) = spawn_rtc();
    let ans = a.ok("voice.offer", json!({"room": "#oda", "sdp": offer_a})).await;
    let sdp = ans["sdp"].as_str().unwrap().to_string();
    assert!(sdp.contains("usedtx=1"), "the server asks senders for Opus DTX: {sdp}");
    ra.offers.send(sdp).unwrap();
    b.ok("voice.join", json!({"room": "#oda"})).await;
    let (rb, offer_b) = spawn_rtc();
    let ans = b.ok("voice.offer", json!({"room": "#oda", "sdp": offer_b})).await;
    rb.offers.send(ans["sdp"].as_str().unwrap().to_string()).unwrap();
    {
        let (ga, gb) = (ra.received.clone(), rb.received.clone());
        let mut pairs = [(&mut a, &ra, "#oda"), (&mut b, &rb, "#oda")];
        relay_until(&mut pairs, || ga.load(Ordering::SeqCst) > 20 && gb.load(Ordering::SeqCst) > 20).await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    let sp = a.take_events("voice.speaking").await;
    assert!(sp.iter().any(|e| e["room"] == "#oda" && e["user"] == "burak" && e["on"] == true), "{sp:?}");
    // The older app in the room still sees speaking in the room state.
    let st = b.take_events("voice.state").await;
    assert!(st.iter().any(|s| s["participants"].as_array().unwrap().iter().any(|p| p["user"] == "ayse" && p["speaking"] == true)));
    assert!(b.take_events("voice.speaking").await.is_empty(), "older apps get no voice.speaking");
    // A channel member outside the room hears joins, not speaking changes.
    let st = c.take_events("voice.state").await;
    assert!(!st.is_empty());
    assert!(st.iter().all(|s| s["participants"].as_array().unwrap().iter().all(|p| p["speaking"] == false)), "{st:?}");
    assert!(c.take_events("voice.speaking").await.is_empty());
    assert!(s.app.voice.stats.forwarded.load(Ordering::Relaxed) > 40);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ice_restart_keeps_the_connection() {
    let s = start_voice(|_| {}).await;
    let (mut a, _) = login_token(&s, "ayse").await;
    let (mut b, _) = login_token(&s, "burak").await;
    a.ok("channel.join", json!({"name": "#oda", "kind": "voice"})).await;
    b.ok("channel.join", json!({"name": "#oda"})).await;
    a.ok("voice.join", json!({"room": "#oda"})).await;
    let (ra, offer_a) = spawn_rtc();
    let ans = a.ok("voice.offer", json!({"room": "#oda", "sdp": offer_a})).await;
    ra.offers.send(ans["sdp"].as_str().unwrap().to_string()).unwrap();
    b.ok("voice.join", json!({"room": "#oda"})).await;
    let (rb, offer_b) = spawn_rtc();
    let ans = b.ok("voice.offer", json!({"room": "#oda", "sdp": offer_b})).await;
    rb.offers.send(ans["sdp"].as_str().unwrap().to_string()).unwrap();
    let (ga, gb) = (ra.received.clone(), rb.received.clone());
    {
        let mut pairs = [(&mut a, &ra, "#oda"), (&mut b, &rb, "#oda")];
        relay_until(&mut pairs, || ga.load(Ordering::SeqCst) > 10 && gb.load(Ordering::SeqCst) > 10).await;
    }
    assert!(gb.load(Ordering::SeqCst) > 10 && ga.load(Ordering::SeqCst) > 10);
    // Ayşe's network changes: the same peer connection restarts ICE with a full offer.
    ra.restart.send(()).unwrap();
    let re = ra.reoffers.recv_timeout(Duration::from_secs(5)).unwrap();
    let ans = a.ok("voice.offer", json!({"room": "#oda", "sdp": re})).await;
    ra.reanswers.send(ans["sdp"].as_str().unwrap().to_string()).unwrap();
    let (a0, b0) = (ga.load(Ordering::SeqCst), gb.load(Ordering::SeqCst));
    {
        let mut pairs = [(&mut a, &ra, "#oda"), (&mut b, &rb, "#oda")];
        relay_until(&mut pairs, || ga.load(Ordering::SeqCst) > a0 + 25 && gb.load(Ordering::SeqCst) > b0 + 25).await;
    }
    assert!(gb.load(Ordering::SeqCst) > b0 + 25, "Burak still hears Ayşe after her ICE restart");
    assert!(ga.load(Ordering::SeqCst) > a0 + 25, "Ayşe still hears Burak after her ICE restart");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_dropped_connection_resumes_its_place() {
    let s = start_voice(|c| c.voice.resume_seconds = 2).await;
    let (mut a, token) = login_token(&s, "ayse").await;
    let (mut b, _) = login_token(&s, "burak").await;
    a.ok("channel.join", json!({"name": "#oda", "kind": "voice"})).await;
    b.ok("channel.join", json!({"name": "#oda"})).await;
    let r = a.ok("voice.join", json!({"room": "#oda", "caps": ["queue"]})).await;
    assert_eq!(r["trickle"], false);
    b.ok("voice.join", json!({"room": "#oda"})).await;
    b.take_events("voice.state").await;
    // Ayşe's connection drops: she is kept, shown as reconnecting.
    drop(a);
    let st = wait_event(&mut b, "voice.state").await;
    let me = st["participants"].as_array().unwrap().iter().find(|p| p["user"] == "ayse").unwrap().clone();
    assert_eq!(me["reconnecting"], true);
    // Back with the same session: `ready` names the room, `voice.resume` takes it back.
    let mut a2 = resume(&s, &token).await;
    let ready = wait_event(&mut a2, "ready").await;
    assert_eq!(ready["voice_active"]["room"], "#oda");
    let r = a2.ok("voice.resume", json!({"room": "#oda", "caps": ["queue"]})).await;
    assert_eq!(r["room"], "#oda");
    assert!(r["ice_servers"].is_array());
    let st = wait_event(&mut b, "voice.state").await;
    let me = st["participants"].as_array().unwrap().iter().find(|p| p["user"] == "ayse").unwrap().clone();
    assert!(me.get("reconnecting").is_none(), "{me}");
    // Another session of hers cannot take the place.
    let mut other = Peer { ws: tokio_tungstenite::connect_async(s.base.replace("http://", "ws://") + "/ws").await.unwrap().0, next: 0, events: vec![] };
    other.ok("hello", json!({"protocol": "magnup/1"})).await;
    other.ok("auth.login", json!({"login": "ayse", "password": "parola123", "device": "ikinci"})).await;
    assert_eq!(other.code("voice.resume", json!({"room": "#oda"})).await, "not_found");
    drop(other);
    // Gone for longer than the grace time: removed as before.
    drop(a2);
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        let st = wait_event(&mut b, "voice.state").await;
        if st["participants"].as_array().unwrap().iter().all(|p| p["user"] != "ayse") {
            break;
        }
        assert!(Instant::now() < deadline, "Ayşe should be removed after the grace time");
    }
}

/// A push gateway / UnifiedPush endpoint that records what it is sent.
async fn fake_gateway() -> (String, Arc<std::sync::Mutex<Vec<Value>>>) {
    use axum::{extract::State, routing::post};
    type Hits = Arc<std::sync::Mutex<Vec<Value>>>;
    let hits: Hits = Default::default();
    async fn hit(State(h): State<Hits>, body: axum::body::Bytes) -> axum::http::StatusCode {
        h.lock().unwrap().push(serde_json::from_slice(&body).unwrap_or(Value::Null));
        axum::http::StatusCode::OK
    }
    let r = axum::Router::new().route("/{*p}", post(hit)).with_state(hits.clone());
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, r).await.unwrap() });
    (format!("http://{addr}"), hits)
}

async fn wait_hit(h: &Arc<std::sync::Mutex<Vec<Value>>>, ty: &str) -> Value {
    for _ in 0..100 {
        if let Some(v) = h.lock().unwrap().iter().find(|v| v["call"]["type"] == ty).cloned() {
            return v;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    panic!("no {ty} push: {:?}", h.lock().unwrap());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn calls_reach_closed_apps_and_the_caller_joins_early() {
    let s = start_voice(|c| c.voice.ring_seconds = 3).await;
    let (gw, hits) = fake_gateway().await;
    let mut st = s.app.settings();
    st.push_gateway = gw;
    s.app.save_settings(st).unwrap();
    let (mut a, _) = login_token(&s, "ayse").await;
    let (mut b, btoken) = login_token(&s, "burak").await;
    let (c, _) = login_token(&s, "cem").await;
    drop(c);
    b.ok("push.register", json!({"kind": "fcm", "target": "fcm-burak"})).await;
    drop(b);
    tokio::time::sleep(Duration::from_millis(200)).await;

    // Burak's app is closed: his phone rings.
    let r = a.ok("call.start", json!({"user": "burak", "video": true})).await;
    assert_eq!(r["online"], false);
    let id = r["id"].as_u64().unwrap();
    let room = r["room"].as_str().unwrap().to_string();
    let ring = wait_hit(&hits, "call").await;
    assert_eq!(ring["token"], "fcm-burak");
    assert_eq!(ring["call"]["call_id"], id.to_string());
    assert_eq!(ring["call"]["from"], "ayse");
    assert_eq!(ring["call"]["video"], "true");
    assert!(ring["call"]["server"].as_str().unwrap().starts_with("http://127.0.0.1"));
    // The caller gets her connection ready while it rings.
    a.ok("voice.join", json!({"room": room})).await;
    // Burak opens the app from the notification: the ringing call reaches him after `ready`.
    let mut b = resume(&s, &btoken).await;
    wait_event(&mut b, "ready").await;
    let ringing = wait_event(&mut b, "call.ringing").await;
    assert_eq!(ringing["id"], id);
    // He cannot join before answering; after answering he can.
    assert_eq!(b.code("voice.join", json!({"room": room})).await, "not_found");
    b.ok("call.accept", json!({"id": id})).await;
    b.ok("voice.join", json!({"room": room})).await;
    a.ok("voice.leave", json!({"room": room})).await;
    assert_eq!(wait_event(&mut b, "call.state").await["state"], "ended");

    // Ringing a closed app and then giving up: the phone gets call_end.
    drop(b);
    tokio::time::sleep(Duration::from_millis(200)).await;
    hits.lock().unwrap().clear();
    let id = a.ok("call.start", json!({"user": "burak"})).await["id"].as_u64().unwrap();
    wait_hit(&hits, "call").await;
    a.ok("call.end", json!({"id": id})).await;
    let end = wait_hit(&hits, "call_end").await;
    assert_eq!(end["call"]["call_id"], id.to_string());
    assert_eq!(end["call"]["reason"], "cancelled");
    // Nobody to ring: neither a connection nor a phone.
    assert_eq!(a.code("call.start", json!({"user": "cem"})).await, "not_found");
}

/// 4.2.2: the callee's app rang over its connection (online, so no push), then the
/// connection dropped (put to sleep, network lost) and the caller hung up: the phone still
/// gets the `call_end` push, or its notification rings on as if the call went on.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_cancel_reaches_the_callee_phone_that_went_offline_while_ringing() {
    let s = start_voice(|_| {}).await;
    let (gw, hits) = fake_gateway().await;
    let mut st = s.app.settings();
    st.push_gateway = gw;
    s.app.save_settings(st).unwrap();
    let (mut a, _) = login_token(&s, "ayse").await;
    let (mut b, btoken) = login_token(&s, "burak").await;
    b.ok("push.register", json!({"kind": "fcm", "target": "fcm-burak"})).await;

    let r = a.ok("call.start", json!({"user": "burak"})).await;
    assert_eq!(r["online"], true);
    let id = r["id"].as_u64().unwrap();
    assert_eq!(wait_event(&mut b, "call.ringing").await["id"], id);
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert!(hits.lock().unwrap().is_empty(), "online: rung over the connection, no push");
    // The phone's connection goes while it rings.
    drop(b);
    tokio::time::sleep(Duration::from_millis(300)).await;
    a.ok("call.end", json!({"id": id})).await;
    let end = wait_hit(&hits, "call_end").await;
    assert_eq!(end["token"], "fcm-burak");
    assert_eq!(end["call"]["call_id"], id.to_string());
    assert_eq!(end["call"]["reason"], "cancelled");

    // Still online when it is cancelled: the event reaches it, no push needed.
    let mut b = resume(&s, &btoken).await;
    wait_event(&mut b, "ready").await;
    hits.lock().unwrap().clear();
    let id = a.ok("call.start", json!({"user": "burak"})).await["id"].as_u64().unwrap();
    wait_event(&mut b, "call.ringing").await;
    a.ok("call.end", json!({"id": id})).await;
    let st = wait_event(&mut b, "call.state").await;
    assert_eq!((st["state"].as_str(), st["reason"].as_str()), (Some("ended"), Some("cancelled")));
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(hits.lock().unwrap().iter().all(|h| h["call"]["type"] != "call_end"), "{:?}", hits.lock().unwrap());
}

/// The same gap when the call is answered: the callee's phone rang over its connection,
/// the connection dropped while it rang, and the call was answered on the callee's
/// computer. The phone gets `call_end` (answered_elsewhere) by push, or it rings on.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_answer_elsewhere_reaches_the_callee_phone_that_went_offline_while_ringing() {
    let s = start_voice(|_| {}).await;
    let (gw, hits) = fake_gateway().await;
    let mut st = s.app.settings();
    st.push_gateway = gw;
    s.app.save_settings(st).unwrap();
    let (mut a, _) = login_token(&s, "ayse").await;
    let (mut phone, _) = login_token(&s, "burak").await;
    phone.ok("push.register", json!({"kind": "fcm", "target": "fcm-burak"})).await;
    // Burak's computer: a second login session.
    let (ws, _) = tokio_tungstenite::connect_async(s.base.replace("http://", "ws://") + "/ws").await.unwrap();
    let mut pc = Peer { ws, next: 0, events: vec![] };
    pc.ok("hello", json!({"protocol": "magnup/1"})).await;
    pc.ok("auth.login", json!({"login": "burak", "password": "parola123", "device": "PC"})).await;

    let id = a.ok("call.start", json!({"user": "burak"})).await["id"].as_u64().unwrap();
    wait_event(&mut phone, "call.ringing").await;
    wait_event(&mut pc, "call.ringing").await;
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert!(hits.lock().unwrap().is_empty(), "online: rung over the connection, no push");
    drop(phone);
    tokio::time::sleep(Duration::from_millis(300)).await;
    pc.ok("call.accept", json!({"id": id})).await;
    let end = wait_hit(&hits, "call_end").await;
    assert_eq!(end["token"], "fcm-burak");
    assert_eq!(end["call"]["call_id"], id.to_string());
    assert_eq!(end["call"]["reason"], "answered_elsewhere");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn calling_too_often_is_limited() {
    let s = start_voice(|_| {}).await;
    let (mut a, _) = login_token(&s, "ayse").await;
    let (_b, _) = login_token(&s, "burak").await;
    for _ in 0..5 {
        let id = a.ok("call.start", json!({"user": "burak"})).await["id"].as_u64().unwrap();
        a.ok("call.end", json!({"id": id})).await;
    }
    assert_eq!(a.code("call.start", json!({"user": "burak"})).await, "rate_limited");
}

/// Bağımsız inceleme (4.0): a call push never carries a value longer than the push
/// gateway takes (200 bytes): a 60-emoji server name made the gateway refuse the call, so
/// the phone did not ring. And two devices answering the same call: only one gets it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn call_push_values_fit_the_gateway_and_one_device_answers() {
    let s = start_voice(|_| {}).await;
    let (gw, hits) = fake_gateway().await;
    let mut st = s.app.settings();
    st.push_gateway = gw;
    st.name = "🎉".repeat(60);
    s.app.save_settings(st).unwrap();
    let (mut a, _) = login_token(&s, "ayse").await;
    let (mut b, btoken) = login_token(&s, "burak").await;
    b.ok("push.register", json!({"kind": "fcm", "target": "fcm-burak"})).await;
    drop(b);
    tokio::time::sleep(Duration::from_millis(200)).await;
    let id = a.ok("call.start", json!({"user": "burak"})).await["id"].as_u64().unwrap();
    let ring = wait_hit(&hits, "call").await;
    for (k, v) in ring["call"].as_object().unwrap() {
        assert!(v.as_str().unwrap().len() <= 200, "{k} is {} bytes", v.as_str().unwrap().len());
    }
    assert!(ring["call"]["server_name"].as_str().unwrap().starts_with("🎉🎉"));
    // Two of Burak's devices answer: one gets the call, the other hears it is taken.
    let mut b1 = resume(&s, &btoken).await;
    let mut b2 = resume(&s, &btoken).await;
    wait_event(&mut b1, "ready").await;
    wait_event(&mut b2, "ready").await;
    b1.ok("call.accept", json!({"id": id})).await;
    assert_eq!(b2.code("call.accept", json!({"id": id})).await, "conflict");
}

// ------------------------------------------------------------------ 4.0.1 (karar 0054)

/// A peer shaped like the Magnup app's (voice.dart): four send-only lines in its first
/// offer (microphone, camera, screen, screen sound), audio every 20 ms and, with
/// `video`, a camera picture every 33 ms. `hold`: its network starts only that much
/// later (signalling runs at once), like a phone whose ICE and DTLS take a moment while
/// the server, which knows the app queues signalling, already negotiates its lines.
/// Returns the peer, its offer and the `tracks` labels the app sends with it.
fn spawn_app_peer(video: bool, hold: Duration) -> (RtcPeer, String, Value) {
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    let local: SocketAddr = socket.local_addr().unwrap();
    let mut rtc = Rtc::builder().clear_codecs().enable_opus(true).enable_vp8(true).build();
    rtc.add_local_candidate(Candidate::host(local, "udp").unwrap());
    let mut change = rtc.sdp_api();
    let mic = change.add_media(MediaKind::Audio, Direction::SendOnly, None, None, None);
    let cam = change.add_media(MediaKind::Video, Direction::SendOnly, None, None, None);
    let screen = change.add_media(MediaKind::Video, Direction::SendOnly, None, None, None);
    let screen_audio = change.add_media(MediaKind::Audio, Direction::SendOnly, None, None, None);
    let (offer, pending) = change.apply().unwrap();
    let labels = json!({mic.to_string(): "audio", cam.to_string(): "camera", screen.to_string(): "screen", screen_audio.to_string(): "screenaudio"});
    let (offer_tx, offer_rx) = mpsc::channel::<String>();
    let (ans_tx, ans_rx) = mpsc::channel::<String>();
    let received = Arc::new(AtomicUsize::new(0));
    let got = received.clone();
    let (video_in, rotated) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let (got_video, got_rotated) = (video_in.clone(), rotated.clone());
    let (restart_tx, _restart_rx) = mpsc::channel::<()>();
    let (_reoffer_tx, reoffer_rx) = mpsc::channel::<String>();
    let (reans_tx, _reans_rx) = mpsc::channel::<String>();
    let offer_sdp = offer.to_sdp_string();
    std::thread::spawn(move || {
        let first = offer_rx.recv().unwrap();
        rtc.sdp_api().accept_answer(pending, SdpAnswer::from_sdp_string(&first).unwrap()).unwrap();
        let started = Instant::now();
        let mut buf = vec![0u8; 2000];
        let mut connected = false;
        let (mut next_audio, mut next_video) = (Instant::now(), Instant::now());
        let (mut ts, mut vts, mut frame) = (0u64, 0u64, 0u64);
        while started.elapsed() < Duration::from_secs(25) {
            while let Ok(sdp) = offer_rx.try_recv() {
                let ans = rtc.sdp_api().accept_offer(SdpOffer::from_sdp_string(&sdp).unwrap()).unwrap();
                ans_tx.send(ans.to_sdp_string()).unwrap();
            }
            if started.elapsed() < hold {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            }
            let now = Instant::now();
            if connected && now >= next_audio {
                if let Some(w) = rtc.writer(mic) {
                    let pt = w.payload_params().next().unwrap().pt();
                    let _ = w.audio_level(-20, true).write(pt, now, MediaTime::new(ts, Frequency::FORTY_EIGHT_KHZ), vec![0xF8, 0xFF, 0xFE]);
                }
                ts += 960;
                next_audio += Duration::from_millis(20);
            }
            if video && connected && now >= next_video {
                if let Some(w) = rtc.writer(cam) {
                    let pt = w.payload_params().find(|p| p.spec().codec == str0m::format::Codec::Vp8).unwrap().pt();
                    // A VP8 frame: a keyframe every 30, the rest deltas; 3 kB, so it
                    // spans packets and goes through the pacer.
                    let mut data = vec![0u8; 3000];
                    data[0] = if frame % 30 == 0 { 0x10 } else { 0x11 };
                    // A phone held upright: its camera tags the pictures as turned 90°.
                    let _ = w.video_orientation(VideoOrientation::Deg90).write(pt, now, MediaTime::new(vts, Frequency::NINETY_KHZ), data);
                }
                vts += 3000;
                frame += 1;
                next_video += Duration::from_millis(33);
            }
            let timeout = loop {
                match rtc.poll_output().unwrap() {
                    Output::Transmit(t) => {
                        socket.send_to(&t.contents, t.destination).unwrap();
                    }
                    Output::Timeout(t) => break t,
                    Output::Event(Event::Connected) => connected = true,
                    Output::Event(Event::MediaData(d)) => {
                        if d.params.spec().codec == str0m::format::Codec::Opus {
                            got.fetch_add(1, Ordering::SeqCst);
                        } else {
                            got_video.fetch_add(1, Ordering::SeqCst);
                            if d.ext_vals.video_orientation == Some(VideoOrientation::Deg90) {
                                got_rotated.fetch_add(1, Ordering::SeqCst);
                            }
                        }
                    }
                    Output::Event(_) => {}
                }
            };
            let wait = timeout.min(next_audio).saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
            socket.set_read_timeout(Some(wait.min(Duration::from_millis(10)))).unwrap();
            if let Ok((n, source)) = socket.recv_from(&mut buf) {
                if let Ok(contents) = buf[..n].try_into() {
                    let _ = rtc.handle_input(Input::Receive(Instant::now(), Receive { proto: Protocol::Udp, source, destination: local, contents }));
                }
            }
            let _ = rtc.handle_input(Input::Timeout(Instant::now()));
        }
    });
    (RtcPeer { offers: offer_tx, answers: ans_rx, received, restart: restart_tx, reoffers: reoffer_rx, reanswers: reans_tx, video: video_in, rotated }, offer_sdp, labels)
}

/// 4.0.1 (karar 0054 §2): "a call ends as soon as the other side answers", voice and
/// video alike. The exact sequence of the 4.0 apps: the caller joins `call:<id>` while it
/// rings (`caps: ["queue"]`, four lines) and sends her microphone (and camera); the callee
/// answers, joins, and the server negotiates the caller's lines with him before his
/// connection is up. In 4.0.0 the server's pacer for the callee asked to be woken "now"
/// and the media thread spun on that timer for ever: no packet or command was handled
/// again, the callee never connected, every `voice.offer` timed out (the apps then left,
/// which ended the call), and every other call and room on the server froze with it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_answered_voice_call_stays_up_while_the_callee_connects() {
    answered_call_stays_up(false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_answered_video_call_stays_up_while_the_callee_connects() {
    answered_call_stays_up(true).await;
}

async fn answered_call_stays_up(video: bool) {
    let s = start_voice(|_| {}).await;
    let (mut a, _) = login_token(&s, "ayse").await;
    let (mut b, _) = login_token(&s, "burak").await;
    let r = a.ok("call.start", json!({"user": "burak", "video": video})).await;
    let id = r["id"].as_u64().unwrap();
    let room = r["room"].as_str().unwrap().to_string();
    // The caller connects while it rings (camera on in a video call).
    a.ok("voice.join", json!({"room": room, "caps": ["queue"]})).await;
    let (ra, offer, labels) = spawn_app_peer(video, Duration::ZERO);
    let ans = a.ok("voice.offer", json!({"room": room, "sdp": offer, "tracks": labels})).await;
    ra.offers.send(ans["sdp"].as_str().unwrap().to_string()).unwrap();
    if video {
        a.ok("voice.media", json!({"room": room, "camera": true})).await;
    }
    wait_event(&mut b, "call.ringing").await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    // He answers; his connection comes up a moment after his lines are negotiated.
    b.ok("call.accept", json!({"id": id})).await;
    assert_eq!(wait_event(&mut a, "call.state").await["state"], "active");
    b.ok("voice.join", json!({"room": room, "caps": ["queue"]})).await;
    let (rb, offer, labels) = spawn_app_peer(video, Duration::from_millis(1500));
    let ans = b.ok("voice.offer", json!({"room": room, "sdp": offer, "tracks": labels})).await;
    rb.offers.send(ans["sdp"].as_str().unwrap().to_string()).unwrap();
    relay_until(&mut [(&mut a, &ra, &room), (&mut b, &rb, &room)], || ra.received.load(Ordering::SeqCst) > 50 && rb.received.load(Ordering::SeqCst) > 50).await;
    assert!(rb.received.load(Ordering::SeqCst) > 50, "Burak should hear Ayşe");
    assert!(ra.received.load(Ordering::SeqCst) > 50, "Ayşe should hear Burak");
    // The media thread still answers: an offer is answered at once.
    let (_rc, offer, labels) = spawn_app_peer(false, Duration::from_secs(60));
    let t = Instant::now();
    let (mut c, _) = login_token(&s, "cem").await;
    c.ok("channel.join", json!({"name": "#oda", "kind": "voice"})).await;
    c.ok("voice.join", json!({"room": "#oda", "caps": ["queue"]})).await;
    c.ok("voice.offer", json!({"room": "#oda", "sdp": offer, "tracks": labels})).await;
    assert!(t.elapsed() < Duration::from_secs(3), "the media thread is stuck");
    for p in [&mut a, &mut b] {
        assert!(!p.take_events("call.state").await.iter().any(|st| st["state"] == "ended"), "the call ended");
    }
}

/// `ready` lists only the voice rooms one may see; losing CONNECT takes people out of the
/// room, losing SPEAK mutes them (they cannot unmute themselves).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn voice_rooms_follow_permissions() {
    const CONNECT: u64 = 1 << 14;
    const SPEAK: u64 = 1 << 15;
    let dir = tempfile::tempdir().unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let mut cfg = Config { public_url: format!("http://{addr}"), data_dir: dir.path().to_path_buf(), registration: "open".into(), skip_setup: true, ..Config::default() };
    cfg.voice.public_ip = "127.0.0.1".into();
    cfg.voice.udp_port = 0;
    let app = App::open(cfg).unwrap();
    magnupd::voice::start(&app).await;
    let router = magnupd::router(app.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let base = format!("http://{addr}");
    let mut a = login(&base, &app, "ayse").await;
    let mut b = login(&base, &app, "burak").await;
    a.ok("channel.join", json!({"name": "#gizli-oda", "kind": "voice"})).await;
    a.ok("channel.update", json!({"name": "#gizli-oda", "private": true})).await;
    a.ok("voice.join", json!({"room": "#gizli-oda"})).await;
    a.ok("channel.join", json!({"name": "#acik-oda", "kind": "voice"})).await;
    b.ok("channel.join", json!({"name": "#acik-oda"})).await;
    // A newcomer's `ready` does not show the private room or who is in it; Ayse's does.
    let mut c = login(&base, &app, "cem").await;
    let ready = wait_event(&mut c, "ready").await;
    assert!(ready["voice"].is_array());
    assert!(!ready["voice"].to_string().contains("gizli-oda"), "{}", ready["voice"]);
    let (ws, _) = tokio_tungstenite::connect_async(base.replace("http://", "ws://") + "/ws").await.unwrap();
    let mut a2 = Peer { ws, next: 0, events: vec![] };
    a2.ok("hello", json!({"protocol": "magnup/1"})).await;
    a2.ok("auth.login", json!({"login": "ayse", "password": "parola123"})).await;
    let ready = wait_event(&mut a2, "ready").await;
    assert!(ready["voice"].to_string().contains("gizli-oda"), "{}", ready["voice"]);

    // SPEAK taken from @herkes in the open room: Burak is muted and stays muted.
    b.ok("voice.join", json!({"room": "#acik-oda"})).await;
    b.ok("voice.mute", json!({"room": "#acik-oda", "muted": false})).await;
    a.ok("channel.perms.set", json!({"name": "#acik-oda", "kind": "role", "target": 1, "deny": SPEAK})).await;
    loop {
        let st = wait_event(&mut a, "voice.state").await;
        if st["participants"].as_array().unwrap().iter().any(|x| x["user"] == "burak" && x["muted"] == true) {
            break;
        }
    }
    assert_eq!(b.code("voice.mute", json!({"room": "#acik-oda", "muted": false})).await, "forbidden");
    // CONNECT taken: he is out of the room.
    a.ok("channel.perms.set", json!({"name": "#acik-oda", "kind": "role", "target": 1, "deny": SPEAK | CONNECT})).await;
    loop {
        let st = wait_event(&mut a, "voice.state").await;
        if st["room"] == "#acik-oda" && !st["participants"].as_array().unwrap().iter().any(|x| x["user"] == "burak") {
            break;
        }
    }
}

// ------------------------------------------------------------------ 4.1 security fixes

/// The line a client calls "screenaudio" carries sound like the microphone: on a stage, a
/// listener's sound reaches nobody, whatever label the client gives its line; promoted to
/// speaker, it flows.
/// The apps name a camera and a screen line in every offer; a role that may show neither
/// still gets into the room and talks (up to 5.1 the whole offer was refused).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn no_camera_permission_is_no_reason_to_stay_out() {
    use magnupd::perms::{SCREEN, VIDEO};
    let s = start_voice(|_| {}).await;
    let (mut a, _) = login_token(&s, "ayse").await;
    let (mut b, _) = login_token(&s, "burak").await;
    a.ok("channel.join", json!({"name": "#oda", "kind": "voice"})).await;
    b.ok("channel.join", json!({"name": "#oda"})).await;
    a.ok("channel.perms.set", json!({"name": "#oda", "kind": "role", "target": 1, "deny": VIDEO | SCREEN})).await;
    b.ok("voice.join", json!({"room": "#oda"})).await;
    let (_rtc, offer) = spawn_rtc();
    let lines = json!({"0": "audio", "1": "camera", "2": "screen", "3": "screenaudio"});
    assert!(b.ok("voice.offer", json!({"room": "#oda", "sdp": offer, "tracks": lines})).await["sdp"].is_string());
    assert_eq!(b.code("voice.media", json!({"room": "#oda", "camera": true})).await, "forbidden");
    assert_eq!(b.code("voice.media", json!({"room": "#oda", "screen": true})).await, "forbidden");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sound_needs_the_right_to_speak_whatever_the_label() {
    let s = start_voice(|_| {}).await;
    let (mut a, _) = login_token(&s, "ayse").await;
    let (mut b, _) = login_token(&s, "burak").await;
    a.ok("channel.join", json!({"name": "#sahne", "kind": "stage"})).await;
    b.ok("channel.join", json!({"name": "#sahne"})).await;
    a.ok("voice.join", json!({"room": "#sahne"})).await;
    let (ra, offer_a) = spawn_rtc();
    let ans = a.ok("voice.offer", json!({"room": "#sahne", "sdp": offer_a})).await;
    ra.offers.send(ans["sdp"].as_str().unwrap().to_string()).unwrap();
    b.ok("voice.join", json!({"room": "#sahne"})).await;
    let (rb, offer_b) = spawn_rtc();
    let mid = offer_b.lines().find_map(|l| l.strip_prefix("a=mid:")).unwrap().trim().to_string();
    let ans = b.ok("voice.offer", json!({"room": "#sahne", "sdp": offer_b, "tracks": {mid: "screenaudio"}})).await;
    rb.offers.send(ans["sdp"].as_str().unwrap().to_string()).unwrap();
    {
        let gb = rb.received.clone();
        let mut pairs = [(&mut a, &ra, "#sahne"), (&mut b, &rb, "#sahne")];
        relay_until(&mut pairs, || gb.load(Ordering::SeqCst) > 20).await;
    }
    assert!(rb.received.load(Ordering::SeqCst) > 20, "the listener hears the speaker");
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(ra.received.load(Ordering::SeqCst), 0, "a listener's sound is not forwarded");
    a.ok("voice.moderate", json!({"room": "#sahne", "user": "burak", "action": "speaker"})).await;
    {
        let ga = ra.received.clone();
        let mut pairs = [(&mut a, &ra, "#sahne"), (&mut b, &rb, "#sahne")];
        relay_until(&mut pairs, || ga.load(Ordering::SeqCst) > 10).await;
    }
    assert!(ra.received.load(Ordering::SeqCst) > 10, "a speaker's screen sound flows");
}

/// Ending a call takes its two people out of the call's room only: someone rung while in a
/// channel's voice room stays there.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ending_a_call_leaves_other_rooms_alone() {
    let s = start_voice(|_| {}).await;
    let (mut a, _) = login_token(&s, "ayse").await;
    let (mut b, _) = login_token(&s, "burak").await;
    a.ok("channel.join", json!({"name": "#oda", "kind": "voice"})).await;
    a.ok("voice.join", json!({"room": "#oda"})).await;
    let id = b.ok("call.start", json!({"user": "ayse"})).await["id"].as_u64().unwrap();
    b.ok("call.end", json!({"id": id})).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let rooms = magnupd::voice::rooms_snapshot(&s.app);
    let oda = rooms.as_array().unwrap().iter().find(|r| r["room"] == "#oda").expect("room still there");
    assert!(oda["participants"].as_array().unwrap().iter().any(|p| p["user"] == "ayse"), "{rooms}");
}

/// Sending someone to the audience or lifting a server mute needs a higher rank than the
/// target's, like muting and removing.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stage_moderation_respects_rank() {
    let s = start_voice(|_| {}).await;
    let (mut a, _) = login_token(&s, "ayse").await;
    let (mut b, _) = login_token(&s, "burak").await;
    a.ok("channel.join", json!({"name": "#sahne", "kind": "stage"})).await;
    b.ok("channel.join", json!({"name": "#sahne"})).await;
    a.ok("channel.role", json!({"name": "#sahne", "user": "burak", "role": "manager"})).await;
    a.ok("voice.join", json!({"room": "#sahne"})).await;
    b.ok("voice.join", json!({"room": "#sahne"})).await;
    assert_eq!(b.code("voice.moderate", json!({"room": "#sahne", "user": "ayse", "action": "audience"})).await, "forbidden");
    assert_eq!(b.code("voice.moderate", json!({"room": "#sahne", "user": "ayse", "action": "unmute"})).await, "forbidden");
    // Stepping down oneself is fine; the higher rank may act on the lower.
    b.ok("voice.moderate", json!({"room": "#sahne", "user": "burak", "action": "audience"})).await;
    a.ok("voice.moderate", json!({"room": "#sahne", "user": "burak", "action": "mute"})).await;
    a.ok("voice.moderate", json!({"room": "#sahne", "user": "burak", "action": "unmute"})).await;
}

/// A game table's voice room: a spectator removed from the table's channel leaves the room
/// and cannot come back; a kicked player is taken out.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn game_voice_rooms_follow_channel_access() {
    let s = start_voice(|_| {}).await;
    let (mut a, _) = login_token(&s, "ayse").await;
    let (mut b, _) = login_token(&s, "burak").await;
    a.ok("channel.join", json!({"name": "#oyun"})).await;
    b.ok("channel.join", json!({"name": "#oyun"})).await;
    let t = a.ok("game.create", json!({"kind": "xox", "place": "#oyun"})).await;
    let id = t["table"]["id"].as_i64().unwrap();
    let room = format!("game:{id}");
    b.ok("game.watch", json!({"id": id})).await;
    b.ok("voice.join", json!({"room": room})).await;
    a.ok("channel.kick", json!({"name": "#oyun", "user": "burak"})).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let rooms = magnupd::voice::rooms_snapshot(&s.app);
    assert!(!rooms.to_string().contains("burak"), "{rooms}");
    assert_eq!(b.code("voice.join", json!({"room": room})).await, "forbidden");
}

/// A session that was ended (here: removed, as revoking does) leaves its voice room at once
/// when its connection drops, instead of being held for `voice.resume`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_ended_session_leaves_voice_at_once() {
    let s = start_voice(|_| {}).await;
    let (mut a, token) = login_token(&s, "ayse").await;
    a.ok("channel.join", json!({"name": "#oda", "kind": "voice"})).await;
    a.ok("voice.join", json!({"room": "#oda", "caps": ["queue"]})).await;
    {
        let hash = magnupd::util::sha256_hex(&token);
        s.app.db.lock().unwrap().execute("DELETE FROM sessions WHERE token_hash = ?1", [hash]).unwrap();
    }
    drop(a);
    tokio::time::sleep(Duration::from_millis(500)).await;
    let rooms = magnupd::voice::rooms_snapshot(&s.app);
    assert!(!rooms.to_string().contains("ayse"), "{rooms}");
}

/// 4.1: a phone that gave a call key gets call pushes with `mac` (HMAC-SHA256 under that
/// key, PROTOCOL §36), the ring and its end; a phone without one gets none.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn r1_call_pushes_carry_the_phones_mac() {
    use base64::Engine;
    use hmac::{Hmac, Mac};
    let s = start_voice(|c| c.voice.ring_seconds = 3).await;
    let (gw, hits) = fake_gateway().await;
    let mut st = s.app.settings();
    st.push_gateway = gw;
    s.app.save_settings(st).unwrap();
    let (mut a, _) = login_token(&s, "ayse").await;
    let (mut b, _) = login_token(&s, "burak").await;
    let (mut c, _) = login_token(&s, "cem").await;
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let key = b64.encode([7u8; 32]);
    assert_eq!(b.code("push.register", json!({"kind": "fcm", "target": "fcm-burak", "call_key": "kisa"})).await, "bad_request");
    let r = b.ok("push.register", json!({"kind": "fcm", "target": "fcm-burak", "call_key": key})).await;
    assert_eq!(r["call_mac"], true);
    let r = c.ok("push.register", json!({"kind": "fcm", "target": "fcm-cem"})).await;
    assert!(r.get("call_mac").is_none());
    drop(b);
    drop(c);
    tokio::time::sleep(Duration::from_millis(200)).await;
    let mac_of = |v: &Value| {
        let f = |k: &str| v["call"][k].as_str().unwrap_or("").to_string();
        let msg = format!("magnup-call-v1|{}|{}|{}|{}|{}", f("type"), f("call_id"), f("from"), f("video"), f("server"));
        let mut m = Hmac::<sha2::Sha256>::new_from_slice(&[7u8; 32]).unwrap();
        m.update(msg.as_bytes());
        b64.encode(m.finalize().into_bytes())
    };
    let id = a.ok("call.start", json!({"user": "burak"})).await["id"].as_u64().unwrap();
    let ring = wait_hit(&hits, "call").await;
    assert_eq!(ring["token"], "fcm-burak");
    assert_eq!(ring["call"]["mac"], mac_of(&ring));
    a.ok("call.end", json!({"id": id})).await;
    let end = wait_hit(&hits, "call_end").await;
    assert_eq!(end["call"]["mac"], mac_of(&end));
    hits.lock().unwrap().clear();
    a.ok("call.start", json!({"user": "cem"})).await;
    let ring = wait_hit(&hits, "call").await;
    assert_eq!(ring["token"], "fcm-cem");
    assert!(ring["call"].get("mac").is_none());
}

/// 4.2: a Windows app's channel gets the call (with its mac and the account's language)
/// through the gateway as `kind: "wns"`, and the end of the call too.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn windows_calls_go_to_the_gateway_as_wns() {
    let s = start_voice(|c| c.voice.ring_seconds = 3).await;
    let (gw, hits) = fake_gateway().await;
    let mut st = s.app.settings();
    st.push_gateway = gw;
    s.app.save_settings(st).unwrap();
    let (mut a, _) = login_token(&s, "ayse").await;
    let (mut b, _) = login_token(&s, "burak").await;
    let ch = "https://wns2-db5p.notify.windows.com/w/?token=AwYAAAB";
    let r = b.ok("push.register", json!({"kind": "wns", "target": ch, "call_key": "AQIDBAUGBwgJCgsMDQ4PEBESExQVFhcYGRobHB0eHyA"})).await;
    assert_eq!(r["call_mac"], true);
    drop(b);
    tokio::time::sleep(Duration::from_millis(200)).await;
    let id = a.ok("call.start", json!({"user": "burak", "video": true})).await["id"].as_u64().unwrap();
    let ring = wait_hit(&hits, "call").await;
    assert_eq!(ring["token"], ch);
    assert_eq!(ring["kind"], "wns");
    assert!(ring["lang"].as_str().is_some_and(|l| !l.is_empty()));
    assert_eq!(ring["call"]["call_id"], id.to_string());
    assert_eq!(ring["call"]["mac"].as_str().unwrap().len(), 43);
    a.ok("call.end", json!({"id": id})).await;
    let end = wait_hit(&hits, "call_end").await;
    assert_eq!(end["kind"], "wns");
    assert_eq!(end["call"]["reason"], "cancelled");
}

/// 4.1: TCP media connections are tasks; a connection whose first frame is not an ICE
/// check is closed, and one address holds at most eight.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn r1_ice_tcp_first_frame_and_address_cap() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let s = start_voice(|c| c.voice.tcp = true).await;
    let media = s.app.voice.media_addr.lock().unwrap().unwrap();
    let mut buf = [0u8; 1];
    // Not a STUN binding request: closed.
    let mut junk = tokio::net::TcpStream::connect(media).await.unwrap();
    junk.write_all(&[0, 4, 1, 2, 3, 4]).await.unwrap();
    let n = tokio::time::timeout(Duration::from_secs(3), junk.read(&mut buf)).await.expect("closed");
    assert!(matches!(n, Ok(0) | Err(_)));
    tokio::time::sleep(Duration::from_millis(200)).await;
    // Eight from one address stay (until their first-check time); the ninth is refused.
    let mut open = Vec::new();
    for _ in 0..8 {
        open.push(tokio::net::TcpStream::connect(media).await.unwrap());
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    let mut ninth = tokio::net::TcpStream::connect(media).await.unwrap();
    let n = tokio::time::timeout(Duration::from_secs(3), ninth.read(&mut buf)).await.expect("closed at once");
    assert!(matches!(n, Ok(0) | Err(_)));
    assert!(tokio::time::timeout(Duration::from_millis(300), open[0].read(&mut buf)).await.is_err(), "the first eight stay open");
    drop(open);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let mut again = tokio::net::TcpStream::connect(media).await.unwrap();
    assert!(tokio::time::timeout(Duration::from_millis(300), again.read(&mut buf)).await.is_err(), "closed ones free their place");
}

// ------------------------------------------------------------------ 4.2 (karar 0061 §A)

/// A phone camera showed sideways on the desktop: libwebrtc on a phone does not turn its
/// pictures when the other side accepts the video-orientation extension, it tags them
/// (CVO), and the SFU forwarded the frames without the tag. The extension is offered on
/// the viewer's lines and the tag reaches the viewer.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_phone_cameras_rotation_reaches_the_viewer() {
    let s = start_voice(|_| {}).await;
    let (mut a, _) = login_token(&s, "ayse").await;
    let (mut b, _) = login_token(&s, "burak").await;
    a.ok("channel.join", json!({"name": "#oda", "kind": "voice"})).await;
    b.ok("channel.join", json!({"name": "#oda"})).await;
    a.ok("voice.join", json!({"room": "#oda", "caps": ["queue"]})).await;
    let (ra, offer, labels) = spawn_app_peer(true, Duration::ZERO);
    let ans = a.ok("voice.offer", json!({"room": "#oda", "sdp": offer, "tracks": labels})).await;
    let sdp = ans["sdp"].as_str().unwrap().to_string();
    assert!(sdp.contains("urn:3gpp:video-orientation"), "the server accepts the rotation tag: {sdp}");
    // Lost video packets are asked for again (NACK) and resent on their own stream (RTX);
    // Opus may carry in-band FEC; both directions estimate bandwidth (transport-cc).
    for want in ["nack", "rtx/90000", "useinbandfec=1", "transport-cc"] {
        assert!(sdp.contains(want), "{want}: {sdp}");
    }
    ra.offers.send(sdp).unwrap();
    a.ok("voice.media", json!({"room": "#oda", "camera": true})).await;
    b.ok("voice.join", json!({"room": "#oda", "caps": ["queue"]})).await;
    let (rb, offer, labels) = spawn_app_peer(false, Duration::ZERO);
    let ans = b.ok("voice.offer", json!({"room": "#oda", "sdp": offer, "tracks": labels})).await;
    rb.offers.send(ans["sdp"].as_str().unwrap().to_string()).unwrap();
    // The server's offer of Ayşe's lines to Burak carries the extension too.
    let mut offered = false;
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline && rb.rotated.load(Ordering::SeqCst) < 10 {
        for (peer, rtc) in [(&mut a, &ra), (&mut b, &rb)] {
            for off in peer.take_events("voice.offer").await {
                let sdp = off["sdp"].as_str().unwrap();
                if sdp.contains("m=video") && sdp.contains("urn:3gpp:video-orientation") {
                    offered = true;
                }
                rtc.offers.send(sdp.to_string()).unwrap();
            }
            while let Ok(ans) = rtc.answers.try_recv() {
                peer.ok("voice.answer", json!({"room": "#oda", "sdp": ans})).await;
            }
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    assert!(offered, "the viewer's video lines offer the rotation extension");
    let (got, rot) = (rb.video.load(Ordering::SeqCst), rb.rotated.load(Ordering::SeqCst));
    assert!(rot >= 10, "Burak gets Ayşe's camera with its rotation: {rot} of {got} frames");
    assert_eq!(got, rot, "every forwarded frame keeps the tag");
}

/// A push gateway without a Firebase key (4.2 gateway: `/v1/status` says `fcm: false`,
/// wake-ups are 503): the apps hear that a call cannot ring their phone while it is
/// closed, and the caller hears that the callee's phone cannot be rung.
async fn gateway_without_fcm() -> (String, Arc<std::sync::Mutex<Vec<Value>>>) {
    use axum::{extract::State, routing::{get, post}};
    type Hits = Arc<std::sync::Mutex<Vec<Value>>>;
    let hits: Hits = Default::default();
    async fn wake(State(h): State<Hits>, body: axum::body::Bytes) -> (axum::http::StatusCode, axum::Json<Value>) {
        h.lock().unwrap().push(serde_json::from_slice(&body).unwrap_or(Value::Null));
        (axum::http::StatusCode::SERVICE_UNAVAILABLE, axum::Json(json!({"error": "fcm"})))
    }
    let r = axum::Router::new()
        .route("/v1/wake", post(wake))
        .route("/v1/status", get(|| async { axum::Json(json!({"fcm": false, "wns": false, "version": "4.2.0"})) }))
        .with_state(hits.clone());
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, r).await.unwrap() });
    (format!("http://{addr}"), hits)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn apps_hear_when_call_pushes_cannot_ring() {
    let s = start_voice(|_| {}).await;
    let (gw, _hits) = gateway_without_fcm().await;
    let mut st = s.app.settings();
    st.push_gateway = gw;
    s.app.save_settings(st).unwrap();
    let (mut a, _) = login_token(&s, "ayse").await;
    let (mut b, btoken) = login_token(&s, "burak").await;
    assert_eq!(b.ok("push.status", json!({})).await["call_push"], "none");
    let r = b.ok("push.register", json!({"kind": "fcm", "target": "fcm-burak"})).await;
    assert!(r["call_push"].is_string(), "{r}");
    let mut seen = Value::Null;
    for _ in 0..100 {
        seen = b.ok("push.status", json!({})).await;
        if seen["call_push"] == "no_fcm" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    assert_eq!(seen["call_push"], "no_fcm", "{seen}");
    assert_eq!(seen["registered"], true);
    drop(b);
    tokio::time::sleep(Duration::from_millis(200)).await;
    // Burak's app is closed and his only phone cannot be woken: the call still starts
    // (it rings his other devices if any come online), but the caller is told.
    let r = a.ok("call.start", json!({"user": "burak"})).await;
    assert_eq!(r["online"], false);
    assert_eq!(r["push"], false, "{r}");
    a.ok("call.end", json!({"id": r["id"]})).await;
    // With the app open the call rings over the connection as always.
    let mut b = resume(&s, &btoken).await;
    wait_event(&mut b, "ready").await;
    let r = a.ok("call.start", json!({"user": "burak"})).await;
    assert_eq!(r["online"], true);
    assert_eq!(wait_event(&mut b, "call.ringing").await["id"], r["id"]);
}

/// 4.2: everyone in a room hears how well each participant's link works (`voice.quality`),
/// and `voice.state` carries it from then on.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_room_hears_each_connections_quality() {
    let s = start_voice(|_| {}).await;
    let (mut a, _) = login_token(&s, "ayse").await;
    let (mut b, _) = login_token(&s, "burak").await;
    a.ok("channel.join", json!({"name": "#oda", "kind": "voice"})).await;
    b.ok("channel.join", json!({"name": "#oda"})).await;
    a.ok("voice.join", json!({"room": "#oda", "caps": ["queue"]})).await;
    let (ra, offer_a) = spawn_rtc();
    let ans = a.ok("voice.offer", json!({"room": "#oda", "sdp": offer_a})).await;
    ra.offers.send(ans["sdp"].as_str().unwrap().to_string()).unwrap();
    b.ok("voice.join", json!({"room": "#oda", "caps": ["queue"]})).await;
    let (rb, offer_b) = spawn_rtc();
    let ans = b.ok("voice.offer", json!({"room": "#oda", "sdp": offer_b})).await;
    rb.offers.send(ans["sdp"].as_str().unwrap().to_string()).unwrap();
    let started = Instant::now();
    {
        let mut pairs = [(&mut a, &ra, "#oda"), (&mut b, &rb, "#oda")];
        relay_until(&mut pairs, || started.elapsed() > Duration::from_secs(5)).await;
    }
    let q = a.take_events("voice.quality").await;
    assert!(q.iter().any(|e| e["room"] == "#oda" && e["user"] == "burak" && e["quality"] == "good"), "{q:?}");
    assert!(q.iter().any(|e| e["user"] == "ayse"), "one's own link too: {q:?}");
    // A state sent after that carries the level.
    a.take_events("voice.state").await;
    b.ok("voice.mute", json!({"room": "#oda", "muted": true})).await;
    let st = wait_event(&mut a, "voice.state").await;
    let burak = st["participants"].as_array().unwrap().iter().find(|p| p["user"] == "burak").unwrap().clone();
    assert_eq!(burak["quality"], "good", "{st}");
}

// ------------------------------------------------------------------ 4.2.1: call flow scenarios
// docs/ARAMA-AKISI.md lists them; each test names its scenario numbers.

/// Another device (its own login session) of someone who already has an account.
async fn device(s: &Srv, name: &str, label: &str) -> Peer {
    let (ws, _) = tokio_tungstenite::connect_async(s.base.replace("http://", "ws://") + "/ws").await.unwrap();
    let mut p = Peer { ws, next: 0, events: vec![] };
    p.ok("hello", json!({"protocol": "magnup/1"})).await;
    p.ok("auth.login", json!({"login": name, "password": "parola123", "device": label})).await;
    wait_event(&mut p, "ready").await;
    p
}

/// The `call.state` events of a call, waiting a moment for them.
async fn states_of(p: &mut Peer, id: u64) -> Vec<String> {
    tokio::time::sleep(Duration::from_millis(150)).await;
    p.take_events("call.state").await.into_iter().filter(|e| e["id"] == id).map(|e| e["state"].as_str().unwrap_or("").to_string()).collect()
}

/// S1 the caller cancels, S2 the callee declines, S3 answering a video call without the
/// camera (the server does not care), S17 answering twice on the same device, S19 declining
/// after answering, S20 a client without caps (3.x/4.1 shape) on both ends.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn s_cancel_decline_answer_twice_decline_after_answer() {
    let s = start_voice(|_| {}).await;
    let (mut a, _) = login_token(&s, "ayse").await;
    let (mut b, _) = login_token(&s, "burak").await;

    // S1: cancelled while it rings: the callee stops ringing, both read a missed call.
    let id = a.ok("call.start", json!({"user": "burak"})).await["id"].as_u64().unwrap();
    assert_eq!(wait_event(&mut b, "call.ringing").await["id"], id);
    a.ok("call.end", json!({"id": id})).await;
    let st = wait_event(&mut b, "call.state").await;
    assert_eq!((st["state"].as_str(), st["reason"].as_str()), (Some("ended"), Some("cancelled")));
    assert_eq!(wait_event(&mut b, "message.new").await["message"]["text"], "📞 Cevapsız sesli arama");
    // Gone: answering it now is refused, a new call can be made.
    assert_eq!(b.code("call.accept", json!({"id": id})).await, "not_found");

    // S2: declined.
    a.take_events("call.state").await;
    let id = a.ok("call.start", json!({"user": "burak", "video": true})).await["id"].as_u64().unwrap();
    wait_event(&mut b, "call.ringing").await;
    b.ok("call.decline", json!({"id": id})).await;
    let st = wait_event(&mut a, "call.state").await;
    assert_eq!(st["reason"], "declined");
    a.take_events("message.new").await;

    // S3 + S17: answered (a video call; the callee may keep the camera off), then the same
    // device asks again (a second tap, a lost reply): it still has the call.
    let id = a.ok("call.start", json!({"user": "burak", "video": true})).await["id"].as_u64().unwrap();
    wait_event(&mut b, "call.ringing").await;
    let r = b.ok("call.accept", json!({"id": id})).await;
    assert_eq!(r["video"], true);
    let again = b.ok("call.accept", json!({"id": id})).await;
    assert_eq!(again["room"], format!("call:{id}"));
    assert_eq!(states_of(&mut a, id).await, ["active"], "one `active`, not two");
    a.ok("voice.join", json!({"room": format!("call:{id}")})).await;
    b.ok("voice.join", json!({"room": format!("call:{id}")})).await;

    // S19: "decline" pressed after answering: it ends the call for both, not "declined".
    b.ok("call.decline", json!({"id": id})).await;
    let st = wait_event(&mut a, "call.state").await;
    assert_eq!((st["state"].as_str(), st["reason"].as_str()), (Some("ended"), Some("ended")));
    let rec = wait_event(&mut a, "message.new").await;
    assert!(rec["message"]["text"].as_str().unwrap().starts_with("📞 Görüntülü arama · 0:0"), "{rec}");
    // Both are out of the room.
    assert_eq!(a.code("voice.offer", json!({"room": format!("call:{id}"), "sdp": "v=0"})).await, "not_found");
}

/// S5 the callee is in another call or in a voice room, S6 both call each other at once.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn s_busy_and_calling_each_other() {
    let s = start_voice(|_| {}).await;
    let (mut a, _) = login_token(&s, "ayse").await;
    let (mut b, _) = login_token(&s, "burak").await;
    let (mut c, _) = login_token(&s, "cem").await;

    // S6: Ayşe calls Burak; Burak's own call to Ayşe a moment later is refused (she is in
    // a call: hers to him), and hers still rings for him: he answers it.
    let id = a.ok("call.start", json!({"user": "burak"})).await["id"].as_u64().unwrap();
    assert_eq!(b.code("call.start", json!({"user": "ayse"})).await, "conflict");
    assert_eq!(wait_event(&mut b, "call.ringing").await["id"], id);
    assert!(states_of(&mut a, id).await.is_empty(), "her call is not touched");
    b.ok("call.accept", json!({"id": id})).await;
    assert_eq!(wait_event(&mut a, "call.state").await["state"], "active");

    // S5: Cem calls Burak, who is in a call: refused at once, nothing rings.
    assert_eq!(c.code("call.start", json!({"user": "burak"})).await, "conflict");
    assert_eq!(c.code("call.start", json!({"user": "ayse"})).await, "conflict");
    assert!(b.take_events("call.ringing").await.is_empty());
    a.ok("call.end", json!({"id": id})).await;
    wait_event(&mut b, "call.state").await;

    // S5: in a voice room is not "busy": it rings; answering and joining the call takes
    // him out of the room (one room at a time), the room carries on without him.
    c.ok("channel.join", json!({"name": "#oda", "kind": "voice"})).await;
    b.ok("channel.join", json!({"name": "#oda"})).await;
    b.ok("voice.join", json!({"room": "#oda"})).await;
    c.ok("voice.join", json!({"room": "#oda"})).await;
    let id = a.ok("call.start", json!({"user": "burak"})).await["id"].as_u64().unwrap();
    wait_event(&mut b, "call.ringing").await;
    b.ok("call.accept", json!({"id": id})).await;
    b.ok("voice.join", json!({"room": format!("call:{id}")})).await;
    c.take_events("voice.state").await;
    b.take_events("voice.state").await;
    a.ok("voice.join", json!({"room": format!("call:{id}")})).await;
    let st = wait_event(&mut b, "voice.state").await;
    assert_eq!(st["room"], format!("call:{id}"));
    assert_eq!(st["participants"].as_array().unwrap().len(), 2, "{st}");
    assert!(states_of(&mut a, id).await.iter().all(|s| s != "ended"), "the call is up");
}

/// S7 the callee has two devices, S8 the caller has two devices. Before 4.2.1 the caller's
/// second device joined the call's room on `active` and pushed the first one out.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn s_two_devices_on_either_side() {
    let s = start_voice(|_| {}).await;
    let (mut a1, _) = login_token(&s, "ayse").await;
    let (mut b1, _) = login_token(&s, "burak").await;
    let mut a2 = device(&s, "ayse", "telefon").await;
    let mut b2 = device(&s, "burak", "telefon").await;

    let id = a1.ok("call.start", json!({"user": "burak", "video": true})).await["id"].as_u64().unwrap();
    let room = format!("call:{id}");
    // Both of Burak's devices ring; Ayşe's other device shows "calling…".
    assert_eq!(wait_event(&mut b1, "call.ringing").await["id"], id);
    assert_eq!(wait_event(&mut b2, "call.ringing").await["id"], id);
    let st = wait_event(&mut a2, "call.state").await;
    assert_eq!((st["state"].as_str(), st["to"].as_str()), (Some("ringing"), Some("burak")));
    // The device that called joins early; her other device may not.
    a1.ok("voice.join", json!({"room": room, "caps": ["queue"]})).await;
    assert_eq!(a2.code("voice.join", json!({"room": room})).await, "not_found");

    // S7: answered on the phone: the computer stops ringing, may not answer or join.
    b2.ok("call.accept", json!({"id": id})).await;
    assert_eq!(states_of(&mut b1, id).await, ["answered_elsewhere"]);
    assert_eq!(b1.code("call.accept", json!({"id": id})).await, "conflict");
    assert_eq!(b1.code("voice.join", json!({"room": room})).await, "not_found");
    // S8: the calling device hears `active`; her other device stops showing the call.
    assert_eq!(states_of(&mut a1, id).await, ["active"]);
    assert_eq!(states_of(&mut a2, id).await, ["answered_elsewhere"]);
    assert_eq!(a2.code("voice.join", json!({"room": room})).await, "not_found");
    b2.ok("voice.join", json!({"room": room, "caps": ["queue"]})).await;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let st = wait_event(&mut a1, "voice.state").await;
        if st["participants"].as_array().unwrap().len() == 2 {
            break;
        }
        assert!(Instant::now() < deadline, "Burak never joined: {st}");
    }
    // Hanging up on the device in the call ends it everywhere.
    a1.ok("call.end", json!({"id": id})).await;
    for p in [&mut a2, &mut b1, &mut b2] {
        assert_eq!(states_of(p, id).await.last().map(String::as_str), Some("ended"));
    }
}

/// S9 a dropped connection while it rings (either side), S10 during the call (back in
/// time, and too late), S12 answered while the caller's device was away.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn s_dropped_connections_around_a_call() {
    let s = start_voice(|c| {
        c.voice.resume_seconds = 2;
        c.voice.ring_seconds = 20;
    })
    .await;
    let (mut a, atoken) = login_token(&s, "ayse").await;
    let (mut b, btoken) = login_token(&s, "burak").await;

    // S9, callee: Burak's connection drops while it rings; back, it rings again for him.
    let id = a.ok("call.start", json!({"user": "burak"})).await["id"].as_u64().unwrap();
    wait_event(&mut b, "call.ringing").await;
    drop(b);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let mut b = resume(&s, &btoken).await;
    wait_event(&mut b, "ready").await;
    assert_eq!(wait_event(&mut b, "call.ringing").await["id"], id);

    // S9, caller: Ayşe's drops and comes back within the grace time: still ringing, she
    // hears so after `ready`.
    drop(a);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let mut a = resume(&s, &atoken).await;
    wait_event(&mut a, "ready").await;
    let st = wait_event(&mut a, "call.state").await;
    assert_eq!((st["id"].as_u64(), st["state"].as_str()), (Some(id), Some("ringing")));
    assert!(states_of(&mut b, id).await.is_empty(), "still ringing for him");

    // S12: answered while her connection is down (she had not joined early): her device
    // is told `active` when it is back, and joins.
    drop(a);
    tokio::time::sleep(Duration::from_millis(200)).await;
    b.ok("call.accept", json!({"id": id})).await;
    b.ok("voice.join", json!({"room": format!("call:{id}")})).await;
    let mut a = resume(&s, &atoken).await;
    wait_event(&mut a, "ready").await;
    let st = wait_event(&mut a, "call.state").await;
    assert_eq!((st["id"].as_u64(), st["state"].as_str()), (Some(id), Some("active")));
    a.ok("voice.join", json!({"room": format!("call:{id}"), "caps": ["queue"]})).await;

    // S10: her connection drops during the call and comes back in time: `ready` names the
    // call, `voice.resume` takes her place back, the call goes on.
    drop(a);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let mut a = resume(&s, &atoken).await;
    let ready = wait_event(&mut a, "ready").await;
    assert_eq!(ready["voice_active"]["call_id"], id);
    a.ok("voice.resume", json!({"room": format!("call:{id}"), "caps": ["queue"]})).await;
    assert!(states_of(&mut b, id).await.is_empty(), "the call goes on");
    // … and drops for longer than the grace time: the call ends for him.
    drop(a);
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        let st = wait_event(&mut b, "call.state").await;
        if st["id"] == id && st["state"] == "ended" {
            break;
        }
        assert!(Instant::now() < deadline);
    }
    // Back later: nothing about the call is left for her.
    let mut a = resume(&s, &atoken).await;
    let ready = wait_event(&mut a, "ready").await;
    assert!(ready["voice_active"].is_null(), "{}", ready["voice_active"]);
    assert!(states_of(&mut a, id).await.is_empty());
    // S9: the caller goes away for longer than the grace time while it rings: cancelled.
    let id = a.ok("call.start", json!({"user": "burak"})).await["id"].as_u64().unwrap();
    wait_event(&mut b, "call.ringing").await;
    drop(a);
    let st = wait_event(&mut b, "call.state").await;
    assert_eq!((st["id"].as_u64(), st["reason"].as_str()), (Some(id), Some("cancelled")));
}

/// S11 answered, but the one who answered never comes into the room (the app was closed
/// right after): before 4.2.1 the caller waited alone in the call for ever.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn s_an_answered_call_nobody_joins_ends() {
    let s = start_voice(|c| c.voice.resume_seconds = 1).await;
    let (mut a, _) = login_token(&s, "ayse").await;
    let (mut b, _) = login_token(&s, "burak").await;
    let id = a.ok("call.start", json!({"user": "burak"})).await["id"].as_u64().unwrap();
    a.ok("voice.join", json!({"room": format!("call:{id}")})).await;
    wait_event(&mut b, "call.ringing").await;
    b.ok("call.accept", json!({"id": id})).await;
    assert_eq!(wait_event(&mut a, "call.state").await["state"], "active");
    let st = wait_event(&mut a, "call.state").await;
    assert_eq!((st["state"].as_str(), st["reason"].as_str()), (Some("ended"), Some("ended")));
    // One that both join stays up past that time.
    let id = a.ok("call.start", json!({"user": "burak"})).await["id"].as_u64().unwrap();
    wait_event(&mut b, "call.ringing").await;
    b.ok("call.accept", json!({"id": id})).await;
    a.ok("voice.join", json!({"room": format!("call:{id}")})).await;
    b.ok("voice.join", json!({"room": format!("call:{id}")})).await;
    tokio::time::sleep(Duration::from_millis(1600)).await;
    assert!(states_of(&mut a, id).await.iter().all(|s| s != "ended"));
}

/// S9/S17: the answer's reply is lost with the connection: the same device asks again from
/// its new connection and still has the call (it is told `active` after `ready` too); a
/// second open tab of the same login does not get it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn s_answer_again_after_a_lost_reply() {
    let s = start_voice(|c| c.voice.resume_seconds = 5).await;
    let (mut a, _) = login_token(&s, "ayse").await;
    let (mut b, btoken) = login_token(&s, "burak").await;
    let id = a.ok("call.start", json!({"user": "burak"})).await["id"].as_u64().unwrap();
    wait_event(&mut b, "call.ringing").await;
    b.ok("call.accept", json!({"id": id})).await;
    drop(b);
    tokio::time::sleep(Duration::from_millis(200)).await;
    let mut b = resume(&s, &btoken).await;
    wait_event(&mut b, "ready").await;
    let st = wait_event(&mut b, "call.state").await;
    assert_eq!((st["id"].as_u64(), st["state"].as_str()), (Some(id), Some("active")));
    assert_eq!(b.ok("call.accept", json!({"id": id})).await["room"], format!("call:{id}"));
    b.ok("voice.join", json!({"room": format!("call:{id}")})).await;
    let mut tab = resume(&s, &btoken).await;
    wait_event(&mut tab, "ready").await;
    assert_eq!(tab.code("call.accept", json!({"id": id})).await, "conflict");
    assert!(states_of(&mut a, id).await.iter().all(|s| s != "ended"));
}

// ------------------------------------------------------------------ Android-shaped senders

/// How a test sender's offer and media look (4.2.1: "audio from the Android app never
/// reaches the other side" had to be ruled out on the server's side).
#[derive(Clone, Copy)]
struct Shape {
    opus_pt: u8,
    /// RED offered (libwebrtc on Android and in browsers offers `red/48000/2` with
    /// `111/111`).
    red_pt: Option<u8>,
    /// Sends RED payloads (once the server's answer puts RED first, libwebrtc does).
    send_red: bool,
    /// Extension ids: Chrome/Android standard (1 audio level, 2 abs-send-time, 3 TWCC, 4
    /// mid…), shuffled ids, or only mid + TWCC (no audio level, no abs-send-time).
    exts: u8,
    /// Four lines in the app's order (mic, camera, screen, screen sound) with their
    /// labels, or the microphone alone without `tracks`.
    four_lines: bool,
}

/// A str0m peer shaped as `shape`. Sends a numbered Opus frame (or RED around it) every
/// 20 ms on its first audio line; counts the audio it receives and checks that what
/// arrives carries the sender's frames (`ok`: the primary frame read back correctly).
struct ShapedPeer {
    offers: mpsc::Sender<String>,
    answers: mpsc::Receiver<String>,
    received: Arc<AtomicUsize>,
    red_in: Arc<AtomicUsize>,
    bad: Arc<AtomicUsize>,
}

fn red_primary(p: &[u8]) -> Option<&[u8]> {
    let mut i = 0;
    let mut lens = 0usize;
    loop {
        let b = *p.get(i)?;
        if b & 0x80 == 0 {
            i += 1;
            break;
        }
        let h = p.get(i..i + 4)?;
        lens += (((h[2] & 3) as usize) << 8) | h[3] as usize;
        i += 4;
    }
    p.get(i + lens..)
}

fn spawn_shaped(shape: Shape, send: bool) -> (ShapedPeer, String, Value) {
    use str0m::format::{Codec, FormatParams};
    use str0m::rtp::{Extension, ExtensionMap};
    let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    let local: SocketAddr = socket.local_addr().unwrap();
    let mut exts = ExtensionMap::empty();
    match shape.exts {
        0 => exts = ExtensionMap::standard(),
        1 => {
            exts.set(5, Extension::AudioLevel);
            exts.set(12, Extension::AbsoluteSendTime);
            exts.set(7, Extension::TransportSequenceNumber);
            exts.set(9, Extension::RtpMid);
            exts.set(10, Extension::RtpStreamId);
            exts.set(13, Extension::VideoOrientation);
        }
        _ => {
            exts.set(3, Extension::TransportSequenceNumber);
            exts.set(4, Extension::RtpMid);
        }
    }
    let mut b = Rtc::builder().clear_codecs().set_extension_map(exts);
    b.codec_config().add_config(shape.opus_pt.into(), None, Codec::Opus, Frequency::FORTY_EIGHT_KHZ, Some(2), FormatParams { min_p_time: Some(10), use_inband_fec: Some(true), ..Default::default() });
    if let Some(red) = shape.red_pt {
        b.codec_config().add_config(red.into(), None, Codec::Red, Frequency::FORTY_EIGHT_KHZ, Some(2), FormatParams::default());
    }
    let mut rtc = b.enable_vp8(true).build();
    rtc.add_local_candidate(Candidate::host(local, "udp").unwrap());
    let mut change = rtc.sdp_api();
    let mic = change.add_media(MediaKind::Audio, Direction::SendOnly, None, None, None);
    let labels = if shape.four_lines {
        let cam = change.add_media(MediaKind::Video, Direction::SendOnly, None, None, None);
        let screen = change.add_media(MediaKind::Video, Direction::SendOnly, None, None, None);
        let sa = change.add_media(MediaKind::Audio, Direction::SendOnly, None, None, None);
        json!({mic.to_string(): "audio", cam.to_string(): "camera", screen.to_string(): "screen", sa.to_string(): "screenaudio"})
    } else {
        json!({})
    };
    let (offer, pending) = change.apply().unwrap();
    let mut offer_sdp = offer.to_sdp_string();
    if let Some(red) = shape.red_pt {
        // As libwebrtc writes it.
        offer_sdp = offer_sdp.replace(&format!("a=rtpmap:{red} red/48000/2\r\n"), &format!("a=rtpmap:{red} red/48000/2\r\na=fmtp:{red} {0}/{0}\r\n", shape.opus_pt));
    }
    let (offer_tx, offer_rx) = mpsc::channel::<String>();
    let (ans_tx, ans_rx) = mpsc::channel::<String>();
    let (received, red_in, bad) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let (got, got_red, got_bad) = (received.clone(), red_in.clone(), bad.clone());
    std::thread::spawn(move || {
        let first = offer_rx.recv().unwrap();
        rtc.sdp_api().accept_answer(pending, SdpAnswer::from_sdp_string(&first).unwrap()).unwrap();
        let started = Instant::now();
        let mut buf = vec![0u8; 2000];
        let mut connected = false;
        let mut next_audio = Instant::now();
        let (mut ts, mut n) = (0u64, 0u16);
        let mut last: Option<Vec<u8>> = None;
        while started.elapsed() < Duration::from_secs(20) {
            while let Ok(sdp) = offer_rx.try_recv() {
                let ans = rtc.sdp_api().accept_offer(SdpOffer::from_sdp_string(&sdp).unwrap()).unwrap();
                ans_tx.send(ans.to_sdp_string()).unwrap();
            }
            let now = Instant::now();
            if send && connected && now >= next_audio {
                if let Some(w) = rtc.writer(mic) {
                    let frame = vec![0xF8, (n >> 8) as u8, n as u8];
                    let red_pt = w.payload_params().find(|p| p.spec().codec == Codec::Red).map(|p| p.pt());
                    let opus_pt = w.payload_params().find(|p| p.spec().codec == Codec::Opus).map(|p| p.pt()).unwrap();
                    let (pt, data) = match (shape.send_red, red_pt) {
                        (true, Some(red)) => {
                            // RED with the previous frame, as libwebrtc sends it.
                            let mut d = Vec::new();
                            if let Some(prev) = &last {
                                d.extend_from_slice(&[0x80 | *opus_pt, (960u16 >> 6) as u8, ((960u16 & 0x3f) << 2) as u8, prev.len() as u8]);
                            }
                            d.push(*opus_pt);
                            if let Some(prev) = &last {
                                d.extend_from_slice(prev);
                            }
                            d.extend_from_slice(&frame);
                            (red, d)
                        }
                        _ => (opus_pt, frame.clone()),
                    };
                    let w = if shape.exts == 2 { w } else { w.audio_level(-20, true) };
                    let _ = w.write(pt, now, MediaTime::new(ts, Frequency::FORTY_EIGHT_KHZ), data);
                    last = Some(frame);
                }
                ts += 960;
                n = n.wrapping_add(1);
                next_audio += Duration::from_millis(20);
            }
            let timeout = loop {
                match rtc.poll_output().unwrap() {
                    Output::Transmit(t) => {
                        socket.send_to(&t.contents, t.destination).unwrap();
                    }
                    Output::Timeout(t) => break t,
                    Output::Event(Event::Connected) => connected = true,
                    Output::Event(Event::MediaData(d)) => {
                        let frame = match d.params.spec().codec {
                            Codec::Opus => Some(&d.data[..]),
                            Codec::Red => {
                                got_red.fetch_add(1, Ordering::SeqCst);
                                red_primary(&d.data)
                            }
                            _ => None,
                        };
                        match frame {
                            Some(f) if f.len() == 3 && f[0] == 0xF8 => {
                                got.fetch_add(1, Ordering::SeqCst);
                            }
                            Some(_) => {
                                got_bad.fetch_add(1, Ordering::SeqCst);
                            }
                            None => {}
                        }
                    }
                    Output::Event(_) => {}
                }
            };
            let wait = timeout.min(next_audio).saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
            socket.set_read_timeout(Some(wait.min(Duration::from_millis(10)))).unwrap();
            if let Ok((n, source)) = socket.recv_from(&mut buf) {
                if let Ok(contents) = buf[..n].try_into() {
                    let _ = rtc.handle_input(Input::Receive(Instant::now(), Receive { proto: Protocol::Udp, source, destination: local, contents }));
                }
            }
            let _ = rtc.handle_input(Input::Timeout(Instant::now()));
        }
    });
    (ShapedPeer { offers: offer_tx, answers: ans_rx, received, red_in, bad }, offer_sdp, labels)
}

/// 4.2.1: audio from senders shaped like the Android app (flutter_webrtc/libwebrtc offers)
/// reaches every listener, whatever the payload types, RED, the extension ids and the
/// lines: listeners with RED get RED (carrying the sender's frames), listeners without it
/// plain Opus. Also checks the server's answer asks for RED where it was offered.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn android_shaped_senders_are_heard() {
    let s = start_voice(|_| {}).await;
    let shapes = [
        ("android 111/63, plain Opus, standard ids, four lines", Shape { opus_pt: 111, red_pt: Some(63), send_red: false, exts: 0, four_lines: true }),
        ("android 111/63, sends RED", Shape { opus_pt: 111, red_pt: Some(63), send_red: true, exts: 0, four_lines: true }),
        ("other payload types 109/100, sends RED, shuffled ids", Shape { opus_pt: 109, red_pt: Some(100), send_red: true, exts: 1, four_lines: true }),
        ("no RED, no audio level / abs-send-time, mic line only, no labels", Shape { opus_pt: 111, red_pt: None, send_red: false, exts: 2, four_lines: false }),
    ];
    let mut i = 0;
    for (what, shape) in shapes {
        i += 1;
        let room = format!("#and{i}");
        let (mut a, _) = login_token(&s, &format!("tel{i}")).await;
        let (mut b, _) = login_token(&s, &format!("web{i}")).await;
        let (mut c, _) = login_token(&s, &format!("eski{i}")).await;
        a.ok("channel.join", json!({"name": room, "kind": "voice"})).await;
        b.ok("channel.join", json!({"name": room})).await;
        c.ok("channel.join", json!({"name": room})).await;
        // The listener with RED (a browser), the listener without (an Opus-only peer).
        let mut peers = Vec::new();
        for (p, sh, send) in [
            (&mut a, shape, true),
            (&mut b, Shape { opus_pt: 111, red_pt: Some(63), send_red: false, exts: 0, four_lines: true }, false),
            (&mut c, Shape { opus_pt: 111, red_pt: None, send_red: false, exts: 0, four_lines: true }, false),
        ] {
            p.ok("voice.join", json!({"room": room, "caps": ["queue"]})).await;
            let (peer, offer, labels) = spawn_shaped(sh, send);
            let mut params = json!({"room": room, "sdp": offer});
            if labels.as_object().is_some_and(|m| !m.is_empty()) {
                params["tracks"] = labels;
            }
            let ans = p.ok("voice.offer", params).await;
            let sdp = ans["sdp"].as_str().unwrap().to_string();
            if let Some(red) = sh.red_pt {
                // The server answers RED first, with libwebrtc's fmtp, on the mic line.
                let mline = sdp.split("\r\n").find(|l| l.starts_with("m=audio")).unwrap().to_string();
                assert!(mline.split(' ').nth(3) == Some(&red.to_string()) || red != 63, "{what}: RED first in {mline}");
                if red == 63 {
                    assert!(sdp.contains(&format!("a=fmtp:63 {0}/{0}", sh.opus_pt)), "{what}: RED fmtp in the answer");
                }
            }
            peer.offers.send(sdp).unwrap();
            peers.push(peer);
        }
        let deadline = Instant::now() + Duration::from_secs(12);
        while Instant::now() < deadline && (peers[1].received.load(Ordering::SeqCst) < 50 || peers[2].received.load(Ordering::SeqCst) < 50) {
            for (p, peer) in [(&mut a, &peers[0]), (&mut b, &peers[1]), (&mut c, &peers[2])] {
                for off in p.take_events("voice.offer").await {
                    peer.offers.send(off["sdp"].as_str().unwrap().to_string()).unwrap();
                }
                while let Ok(ans) = peer.answers.try_recv() {
                    p.ok("voice.answer", json!({"room": room, "sdp": ans})).await;
                }
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        let (rb, rc) = (peers[1].received.load(Ordering::SeqCst), peers[2].received.load(Ordering::SeqCst));
        assert!(rb >= 50, "{what}: the RED listener heard {rb} frames");
        assert!(rc >= 50, "{what}: the Opus-only listener heard {rc} frames");
        assert!(peers[1].red_in.load(Ordering::SeqCst) >= 50, "{what}: the RED listener gets RED");
        assert_eq!(peers[2].red_in.load(Ordering::SeqCst), 0, "{what}: no RED to a listener without it");
        for p in &peers {
            assert_eq!(p.bad.load(Ordering::SeqCst), 0, "{what}: a frame came out changed");
        }
        for p in [&mut a, &mut b, &mut c] {
            p.ok("voice.leave", json!({"room": room})).await;
        }
    }
}

/// 4.2.3 (PROTOCOL §10.6): `voice.diag` tells a participant what the server received from
/// them and forwarded to them; the others appear as counts only (no addresses), and only
/// the connection in the room may ask.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn voice_diag_counts_and_keeps_others_private() {
    let s = start_voice(|_| {}).await;
    let (mut a, token_a) = login_token(&s, "ayse").await;
    let (mut b, _) = login_token(&s, "burak").await;
    let (mut c, _) = login_token(&s, "cem").await;
    a.ok("channel.join", json!({"name": "#oda", "kind": "voice"})).await;
    b.ok("channel.join", json!({"name": "#oda"})).await;
    c.ok("channel.join", json!({"name": "#oda"})).await;
    // Not in the room yet.
    assert_eq!(a.code("voice.diag", json!({"room": "#oda"})).await, "bad_request");
    a.ok("voice.join", json!({"room": "#oda"})).await;
    // In the room, no peer connection yet.
    let r = a.ok("voice.diag", json!({"room": "#oda"})).await;
    assert_eq!(r["peer"], false);
    assert!(r["server_version"].as_str().is_some_and(|v| !v.is_empty()));
    let (ra, offer_a) = spawn_rtc();
    let ans = a.ok("voice.offer", json!({"room": "#oda", "sdp": offer_a})).await;
    ra.offers.send(ans["sdp"].as_str().unwrap().to_string()).unwrap();
    b.ok("voice.join", json!({"room": "#oda"})).await;
    let (rb, offer_b) = spawn_rtc();
    let ans = b.ok("voice.offer", json!({"room": "#oda", "sdp": offer_b})).await;
    rb.offers.send(ans["sdp"].as_str().unwrap().to_string()).unwrap();
    {
        let (ga, gb) = (ra.received.clone(), rb.received.clone());
        let mut pairs = [(&mut a, &ra, "#oda"), (&mut b, &rb, "#oda")];
        relay_until(&mut pairs, || ga.load(Ordering::SeqCst) > 20 && gb.load(Ordering::SeqCst) > 20).await;
    }
    let r = a.ok("voice.diag", json!({"room": "#oda"})).await;
    assert_eq!(r["peer"], true, "{r}");
    let you = &r["you"];
    assert_eq!(you["dtls"], true, "{you}");
    assert!(you["packets"]["rtp"].as_u64().unwrap() > 20, "{you}");
    assert!(you["packets"]["stun"].as_u64().unwrap() > 0);
    assert!(you["audio"]["frames"].as_u64().unwrap() > 20, "{you}");
    assert!(you["to_you"]["audio"].as_u64().unwrap() > 20, "Burak's audio forwarded to Ayşe: {you}");
    assert!(you["to_others"].as_array().unwrap().iter().any(|t| t["user"] == "burak" && t["audio"].as_u64().unwrap() > 20), "{you}");
    assert_eq!(you["candidate"]["protocol"], "udp");
    assert!(you["candidate"]["address"].as_str().unwrap().starts_with("127.0.0.x:"), "masked: {you}");
    assert!(!you["rtp_streams"].as_array().unwrap().is_empty());
    assert!(you["codecs"].as_str().unwrap().contains("opus"), "{you}");
    assert_eq!(you["lines_in"][0]["label"], "audio");
    let others = r["others"].as_array().unwrap();
    assert_eq!(others.len(), 1);
    let o = &others[0];
    assert_eq!(o["user"], "burak");
    assert!(o["audio_frames"].as_u64().unwrap() > 20);
    assert!(o["to_you"]["audio"].as_u64().unwrap() > 20);
    assert!(o.get("candidate").is_none() && o.get("rtp_streams").is_none() && !o.to_string().contains("127.0.0"), "no details of others: {o}");
    // A channel member outside the room, and another connection of a participant, may not ask.
    assert_eq!(c.code("voice.diag", json!({"room": "#oda"})).await, "bad_request");
    let mut a2 = resume(&s, &token_a).await;
    assert_eq!(a2.code("voice.diag", json!({"room": "#oda"})).await, "bad_request");
    // Nor about another room.
    assert_eq!(a.code("voice.diag", json!({"room": "#baska"})).await, "bad_request");
}

/// A site visitor's widget socket.
struct Tab(tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>, Vec<Value>, Vec<String>);

impl Tab {
    async fn open(s: &Srv, key: &str, token: Option<&str>) -> (Tab, Value) {
        use tokio_tungstenite::tungstenite::client::IntoClientRequest;
        let mut req = format!("{}/support/widget/ws?key={key}", s.base.replace("http://", "ws://")).into_client_request().unwrap();
        req.headers_mut().insert("origin", "https://dukkan.example.com".parse().unwrap());
        let mut t = Tab(tokio_tungstenite::connect_async(req).await.unwrap().0, vec![], vec![]);
        t.send(json!({"t": "hello", "visitor": token, "calls": true, "name": "Ziyaretçi Ayşe"})).await;
        let w = t.until("welcome", |_| true).await;
        (t, w)
    }

    async fn send(&mut self, v: Value) {
        self.0.send(Message::Text(v.to_string().into())).await.unwrap();
    }

    async fn until(&mut self, t: &str, f: impl Fn(&Value) -> bool) -> Value {
        if let Some(i) = self.1.iter().position(|v| v["t"] == t && f(v)) {
            return self.1.remove(i);
        }
        loop {
            let m = tokio::time::timeout(Duration::from_secs(10), self.0.next()).await.unwrap_or_else(|_| panic!("no {t}: {:?}", self.1)).unwrap().unwrap();
            let Message::Text(x) = m else { continue };
            self.2.push(x.to_string());
            let v: Value = serde_json::from_str(&x).unwrap();
            if v["t"] == t && f(&v) {
                return v;
            }
            self.1.push(v);
        }
    }

    async fn call(&mut self, state: &str) -> Value {
        self.until("call", |v| v["state"] == state).await
    }
}

/// K3e: an agent calls a site's visitor, who has no account: both hear each other; the visitor
/// can ask for it; it ends when either leaves; the visitor learns nothing of the agent's
/// account, and only the workspace's agents can do it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_agent_and_a_site_visitor() {
    let s = start_voice(|c| {
        c.support.enabled = true;
        c.voice.resume_seconds = 1;
    })
    .await;
    let mut a = login(&s.base, &s.app, "deniz_gizli").await;
    let mut other = login(&s.base, &s.app, "yabanci").await;
    let ws = a.ok("support.ws.create", json!({"name": "Dükkan"})).await["workspace"]["id"].as_i64().unwrap();
    let inbox = a.ok("support.inbox.create", json!({"ws": ws, "kind": "widget", "name": "Site", "config": {"origins": ["https://dukkan.example.com"]}})).await["id"].as_i64().unwrap();
    let list = a.ok("support.inbox.list", json!({"ws": ws})).await;
    let key = list["inboxes"][0]["config"]["key"].as_str().unwrap().to_string();
    let (mut v, w) = Tab::open(&s, &key, None).await;
    assert_eq!(w["config"]["calls"], false, "off until turned on");
    let token = w["visitor"].as_str().unwrap().to_string();
    v.send(json!({"t": "msg", "id": 1, "text": "merhaba"})).await;
    v.until("ack", |_| true).await;
    let conv = a.ok("support.conv.list", json!({"ws": ws, "status": "open"})).await["conversations"][0]["id"].as_i64().unwrap();
    let to = json!({"ws": ws, "conversation": conv, "video": false});
    assert_eq!(a.code("call.start", to.clone()).await, "bad_request");
    drop(v);
    a.ok("support.inbox.update", json!({"ws": ws, "inbox": inbox, "config": {"origins": ["https://dukkan.example.com"], "calls": true}})).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(a.code("call.start", to.clone()).await, "not_found", "nobody is there");
    let (mut v, w) = Tab::open(&s, &key, Some(&token)).await;
    assert_eq!(w["config"]["calls"], true);
    let (mut v2, _) = Tab::open(&s, &key, Some(&token)).await;
    assert_eq!(other.code("call.start", to.clone()).await, "not_found", "not a member");

    // Rings in both tabs; one answers, the other stops.
    let c = a.ok("call.start", to.clone()).await;
    assert_eq!((&c["guest"]["name"], &c["guest"]["conversation"]), (&json!("Ziyaretçi Ayşe"), &json!(conv)));
    let (id, room) = (c["id"].as_u64().unwrap(), c["room"].as_str().unwrap().to_string());
    assert_eq!(v.call("ringing").await["name"], "Site");
    v2.call("ringing").await;
    assert_eq!(a.code("call.start", to.clone()).await, "conflict");
    // Not another call's number, and not before it is answered.
    v.send(json!({"t": "call.accept", "id": id + 7})).await;
    assert_eq!(v.call("ended").await["reason"], "gone");
    let (rtc_a, offer_a) = spawn_rtc();
    let (rtc_v, offer_v) = spawn_rtc();
    a.ok("voice.join", json!({"room": room})).await;
    v.send(json!({"t": "call.accept", "id": id})).await;
    v.call("active").await;
    assert_eq!(v2.call("ended").await["reason"], "elsewhere");
    let st = a.take_events("call.state").await;
    assert!(st.iter().any(|x| x["state"] == "active"));
    let ans = a.ok("voice.offer", json!({"room": room, "sdp": offer_a})).await;
    rtc_a.offers.send(ans["sdp"].as_str().unwrap().to_string()).unwrap();
    // The tab that did not answer cannot take part.
    v2.send(json!({"t": "rtc.join", "id": id})).await;
    assert_eq!(v2.call("ended").await["reason"], "gone");
    v.send(json!({"t": "rtc.join", "id": id})).await;
    v.until("rtc.join", |_| true).await;
    v.send(json!({"t": "rtc.offer", "id": id, "sdp": offer_v, "tracks": {}})).await;
    let ans = v.until("rtc.answer", |_| true).await;
    rtc_v.offers.send(ans["sdp"].as_str().unwrap().to_string()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    let heard = || rtc_a.received.load(Ordering::SeqCst) > 20 && rtc_v.received.load(Ordering::SeqCst) > 20;
    while Instant::now() < deadline && !heard() {
        for off in a.take_events("voice.offer").await {
            assert_eq!(off["tracks"].as_object().unwrap().values().next().unwrap()["user"], format!("visitor~{id}"));
            rtc_a.offers.send(off["sdp"].as_str().unwrap().to_string()).unwrap();
        }
        while let Ok(x) = rtc_a.answers.try_recv() {
            a.ok("voice.answer", json!({"room": room, "sdp": x})).await;
        }
        while let Ok(Some(Ok(Message::Text(t)))) = tokio::time::timeout(Duration::from_millis(20), v.0.next()).await {
            v.2.push(t.to_string());
            let f: Value = serde_json::from_str(&t).unwrap();
            if f["t"] == "rtc.offer" {
                rtc_v.offers.send(f["sdp"].as_str().unwrap().to_string()).unwrap();
            }
            v.1.push(f);
        }
        while let Ok(x) = rtc_v.answers.try_recv() {
            v.send(json!({"t": "rtc.answer", "id": id, "sdp": x})).await;
        }
    }
    assert!(heard(), "agent {} visitor {}", rtc_a.received.load(Ordering::SeqCst), rtc_v.received.load(Ordering::SeqCst));

    // The visitor's page loses its socket and comes back: the call goes on.
    v.0.close(None).await.unwrap();
    let mut old = std::mem::take(&mut v.2);
    let (mut v, _) = Tab::open(&s, &key, Some(&token)).await;
    v.send(json!({"t": "call.back", "id": id})).await;
    v.until("call.agent", |_| true).await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(a.take_events("call.state").await.iter().filter(|x| x["state"] == "ended").count(), 0);
    v.send(json!({"t": "rtc.media", "id": id, "muted": true, "camera": false})).await;
    // The visitor hangs up: over for the agent, and a line in the conversation.
    v.send(json!({"t": "call.end", "id": id})).await;
    v.call("ended").await;
    let end = wait_event(&mut a, "call.state").await;
    assert_eq!((&end["state"], &end["reason"]), (&json!("ended"), &json!("ended")));
    let line = |s: &Srv| -> Value {
        let t: String = s.app.db.lock().unwrap().query_row("SELECT body FROM sp_messages WHERE kind = 'system' ORDER BY id DESC LIMIT 1", [], |r| r.get(0)).unwrap();
        serde_json::from_str(&t).unwrap()
    };
    assert_eq!((&line(&s)["event"], &line(&s)["state"], &line(&s)["by"]), (&json!("call"), &json!("ended"), &json!("deniz_gizli")));

    // The visitor asks; the agent answers, and it is on at once.
    v.send(json!({"t": "call.ask", "video": true})).await;
    v.call("waiting").await;
    let ask = wait_event(&mut a, "support.call.asked").await;
    // The end of the last call's request is told of too.
    let ask = if ask["over"] == true { wait_event(&mut a, "support.call.asked").await } else { ask };
    assert_eq!((&ask["conversation"], &ask["name"], &ask["video"]), (&json!(conv), &json!("Ziyaretçi Ayşe"), &json!(true)));
    let id = a.ok("call.start", json!({"ws": ws, "conversation": conv, "video": true})).await["id"].as_u64().unwrap();
    v.call("active").await;
    // Closing the page ends it after a moment.
    old.append(&mut v.2);
    v.0.close(None).await.unwrap();
    drop(v);
    loop {
        let e = wait_event(&mut a, "call.state").await;
        if e["id"] == id && e["state"] == "ended" {
            break;
        }
    }

    // With no agent here, a visitor hears so.
    drop(a);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let (mut v, _) = Tab::open(&s, &key, Some(&token)).await;
    v.send(json!({"t": "call.ask"})).await;
    v.call("nobody").await;
    old.append(&mut v.2);
    assert!(!old.iter().any(|f| f.contains("deniz_gizli")), "the agent's username reached the visitor");
    let used: i64 = s.app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM voice_sessions", [], |r| r.get(0)).unwrap();
    assert_eq!(used, 0);
}

/// 5.4: going into a room with a second device takes the first one out, and it is told.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_device_left_behind_is_told() {
    let s = start_voice(|_| {}).await;
    let (mut a, token) = login_token(&s, "ayse").await;
    a.ok("channel.join", json!({"name": "#oda", "kind": "voice"})).await;
    a.ok("voice.join", json!({"room": "#oda"})).await;
    // The same connection again (its audio starts afresh): nothing to tell.
    a.ok("voice.join", json!({"room": "#oda"})).await;
    let mut b = resume(&s, &token).await;
    let r = b.ok("voice.join", json!({"room": "#oda"})).await;
    assert_eq!(r["participants"].as_array().unwrap().len(), 1);
    assert_eq!(wait_event(&mut a, "voice.moved").await["room"], "#oda");
    a.ok("ping", json!({})).await;
    b.ok("ping", json!({})).await;
    assert!(a.take_events("voice.moved").await.is_empty(), "told once");
    assert!(b.take_events("voice.moved").await.is_empty(), "the new one is not");
}
