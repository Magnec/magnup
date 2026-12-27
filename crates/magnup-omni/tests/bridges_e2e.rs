//! The bridges (K7) with a real magnupd and fake networks: signing in, what is said there
//! arriving here and the other way round, breaks in the connection, wrong secrets, signing out.

use axum::extract::ws::{Message as AxMsg, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::{Form, Json, Router};
use futures_util::{SinkExt, StreamExt};
use magnupd::{App, Config};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::broadcast;
use tokio_tungstenite::tungstenite::Message;

const OMNI: &str = "omni-test-token-0123456789abcdefghij";

async fn serve(r: Router) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let a = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, r).await.unwrap() });
    format!("http://{a}")
}

struct World {
    app: Arc<App>,
    base: String,
    settings: magnup_omni::Settings,
    dir: tempfile::TempDir,
}

async fn world(networks: &[&str]) -> World {
    let dir = tempfile::tempdir().unwrap();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let mut cfg = Config { name: "Test".into(), public_url: base.clone(), data_dir: dir.path().to_path_buf(), registration: "invite".into(), skip_setup: true, ..Default::default() };
    cfg.support.omni_token = OMNI.into();
    cfg.bridges.networks = networks.iter().map(|n| n.to_string()).collect();
    cfg.bots.allow_private_hosts = true;
    cfg.limits.requests_per_second = 1000;
    cfg.limits.burst = 1000;
    let app = App::open(cfg).unwrap();
    let router = magnupd::router(app.clone());
    tokio::spawn(async move { axum::serve(l, router).await.unwrap() });
    let omni = serve(magnupd::omni::router(app.clone())).await;
    let mut s = magnup_omni::Settings::new(omni, OMNI);
    s.bridge_refresh = Duration::from_millis(400);
    s.bridge_every = Duration::from_millis(50);
    s.bridge_insecure = true;
    s.data_dir = dir.path().join("omni");
    World { app, base, settings: s, dir }
}

impl World {
    fn run(&self) -> tokio::task::JoinHandle<()> {
        tokio::spawn(magnup_omni::run(self.settings.clone(), std::future::pending::<()>()))
    }

    async fn user(&self, name: &str) -> Client {
        let code = magnupd::util::new_invite_code();
        let now = magnupd::util::now_ms();
        magnupd::db::insert_invite(&self.app.db.lock().unwrap(), &code, None, 1, now + 3_600_000, now).unwrap();
        let (ws, _) = tokio_tungstenite::connect_async(self.base.replace("http://", "ws://") + "/ws").await.unwrap();
        let mut c = Client { ws, next: 0, events: vec![] };
        c.ok("hello", json!({"protocol": "magnup/1", "client": "test"})).await;
        let email = format!("{}@test.dev", name.to_lowercase());
        c.ok("auth.register", json!({"username": name, "email": email, "password": "parola123", "invite": code})).await;
        let code = self.app.mailer().last_code(&email).unwrap();
        c.ok("auth.verify", json!({"username": name, "code": code, "device": "test"})).await;
        c
    }
}

struct Client {
    ws: tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
    next: u64,
    events: Vec<Value>,
}

impl Client {
    async fn recv(&mut self, what: &str) -> Value {
        loop {
            let m = tokio::time::timeout(Duration::from_secs(20), self.ws.next()).await.unwrap_or_else(|_| panic!("timed out: {what}; {:?}", self.events)).unwrap().unwrap();
            if let Message::Text(t) = m {
                return serde_json::from_str(&t).unwrap();
            }
        }
    }

    async fn call(&mut self, m: &str, p: Value) -> Value {
        self.next += 1;
        let id = self.next;
        self.ws.send(Message::Text(json!({"id": id, "m": m, "p": p}).to_string().into())).await.unwrap();
        loop {
            let f = self.recv(m).await;
            if f["re"] == id {
                return f;
            }
            self.events.push(f);
        }
    }

    async fn ok(&mut self, m: &str, p: Value) -> Value {
        let r = self.call(m, p).await;
        assert_eq!(r["ok"], true, "{m}: {r}");
        r["r"].clone()
    }

    /// The first event of this name that is so.
    async fn until(&mut self, ev: &str, f: impl Fn(&Value) -> bool) -> Value {
        if let Some(i) = self.events.iter().position(|e| e["ev"] == ev && f(&e["d"])) {
            return self.events.remove(i)["d"].clone();
        }
        loop {
            let e = self.recv(ev).await;
            if e["ev"] == ev && f(&e["d"]) {
                return e["d"].clone();
            }
            self.events.push(e);
        }
    }

    async fn state(&mut self, st: &str) -> Value {
        self.until("bridge.account", |d| d["account"]["state"] == st).await["account"].clone()
    }

    async fn said(&mut self, text: &str) -> Value {
        self.until("bridge.msg", |d| d["message"]["text"] == text).await
    }

    async fn texts(&mut self, room: &Value) -> Vec<String> {
        self.ok("bridge.messages", json!({"room": room})).await["messages"].as_array().unwrap().iter().map(|m| m["text"].as_str().unwrap().to_string()).collect()
    }
}

async fn until(what: &str, mut f: impl FnMut() -> bool) {
    for _ in 0..300 {
        if f() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("timed out: {what}");
}

// ------------------------------------------------------------------ Matrix

#[derive(Default)]
struct Hs {
    syncs: Vec<Value>,
    sent: Vec<(String, Value)>,
    calls: Vec<String>,
    dead: bool,
}

type H = Arc<Mutex<Hs>>;

async fn matrix(State(h): State<H>, method: Method, uri: Uri, Query(q): Query<HashMap<String, String>>, hd: HeaderMap, body: axum::body::Bytes) -> Response {
    let p = uri.path().to_string();
    let b: Value = serde_json::from_slice(&body).unwrap_or_default();
    h.lock().unwrap().calls.push(format!("{method} {p}"));
    let no = |s: u16, c: &str, e: &str| (StatusCode::from_u16(s).unwrap(), Json(json!({"errcode": c, "error": e}))).into_response();
    match p.as_str() {
        "/_matrix/client/v3/login" if method == Method::GET => return Json(json!({"flows": [{"type": "m.login.password"}]})).into_response(),
        "/_matrix/client/v3/login" => {
            if b["identifier"]["user"] != "ayse" || b["password"] != "doğru parola" {
                return no(403, "M_FORBIDDEN", "Invalid username or password");
            }
            return Json(json!({"user_id": "@ayse:ev", "access_token": "JETON", "device_id": "D"})).into_response();
        }
        _ => {}
    }
    if hd.get("authorization").and_then(|h| h.to_str().ok()) != Some("Bearer JETON") || h.lock().unwrap().dead {
        return no(401, "M_UNKNOWN_TOKEN", "Unknown token");
    }
    if p == "/_matrix/client/v3/sync" {
        let at: usize = q.get("since").and_then(|s| s.parse().ok()).unwrap_or(0);
        for _ in 0..10 {
            let ready = {
                let g = h.lock().unwrap();
                at < g.syncs.len() || g.dead
            };
            if ready {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let g = h.lock().unwrap();
        let mut v = g.syncs.get(at).cloned().unwrap_or_else(|| json!({}));
        v["next_batch"] = json!((at + 1).min(g.syncs.len().max(1)).to_string());
        return Json(v).into_response();
    }
    if p.contains("/send/m.room.message/") {
        let mut g = h.lock().unwrap();
        g.sent.push((p.clone(), b));
        let n = g.sent.len();
        return Json(json!({"event_id": format!("$gonderilen{n}")})).into_response();
    }
    if p.ends_with("/read_markers") || p.ends_with("/logout") {
        return Json(json!({})).into_response();
    }
    no(404, "M_NOT_FOUND", "?")
}

fn line(room: &str, events: Value) -> Value {
    json!({"rooms": {"join": {room: {"timeline": {"events": events}}}}})
}

#[tokio::test]
async fn matrix_account() {
    let mut w = world(&["matrix"]).await;
    let h: H = Default::default();
    let now = magnupd::util::now_ms();
    h.lock().unwrap().syncs.push(json!({"account_data": {"events": [{"type": "m.direct", "content": {"@ali:ev": ["!oda:ev"]}}]}, "rooms": {"join": {
        "!oda:ev": {"summary": {"m.heroes": ["@ali:ev"], "m.joined_member_count": 2}, "state": {"events": [{"type": "m.room.member", "state_key": "@ali:ev", "content": {"displayname": "Ali"}}]},
            "timeline": {"events": [{"type": "m.room.message", "event_id": "$eski", "sender": "@ali:ev", "origin_server_ts": now - 60_000, "content": {"msgtype": "m.text", "body": "geçmişten"}}]}},
        "!gizli:ev": {"state": {"events": [{"type": "m.room.name", "state_key": "", "content": {"name": "Şifreli oda"}}, {"type": "m.room.encryption", "state_key": "", "content": {}}]}}
    }}}));
    let hs = serve(Router::new().fallback(matrix).with_state(h.clone())).await;
    let run = w.run();
    let mut a = w.user("Mavis").await;

    // A wrong password is told as the server says it, and nothing is kept.
    let bad = a.ok("bridge.account.add", json!({"network": "matrix", "homeserver": hs, "user": "ayse", "password": "yanlış"})).await["account"]["id"].clone();
    assert_eq!(a.state("error").await["error"], "Invalid username or password");
    a.ok("bridge.account.remove", json!({"account": bad})).await;

    a.ok("bridge.account.add", json!({"network": "matrix", "homeserver": hs, "user": "ayse", "password": "doğru parola"})).await;
    let acc = a.state("on").await;
    assert_eq!(acc["name"], "@ayse:ev");
    let rooms = a.ok("bridge.rooms", json!({})).await["rooms"].clone();
    let find = |n: &str| rooms.as_array().unwrap().iter().find(|r| r["name"] == n).cloned().unwrap_or_else(|| panic!("{rooms}"));
    let room = find("Ali");
    assert_eq!((&room["kind"], &room["unread"], &room["last"]["text"]), (&json!("dm"), &json!(0), &json!("geçmişten")));
    assert_eq!(find("Şifreli oda")["locked"], true);

    // Said there.
    h.lock().unwrap().syncs.push(line("!oda:ev", json!([{"type": "m.room.message", "event_id": "$1", "sender": "@ali:ev", "origin_server_ts": now, "content": {"msgtype": "m.text", "body": "selam"}}])));
    let e = a.said("selam").await;
    assert_eq!((&e["message"]["author"], &e["notify"], &e["room"]["unread"]), (&json!("Ali"), &json!(true), &json!(1)));
    // Said here; its echo is the same message.
    let m = a.ok("bridge.send", json!({"room": room["id"], "text": "sana da"})).await["message"]["id"].clone();
    a.until("bridge.msg", |d| d["message"]["id"] == m && d["message"]["delivery"] == "sent").await;
    {
        let g = h.lock().unwrap();
        assert_eq!((g.sent.len(), &g.sent[0].1["body"]), (1, &json!("sana da")));
        assert!(g.sent[0].0.contains("/rooms/%21oda%3Aev/send/") || g.sent[0].0.contains("/rooms/!oda:ev/send/"), "{}", g.sent[0].0);
    }
    h.lock().unwrap().syncs.push(line("!oda:ev", json!([{"type": "m.room.message", "event_id": "$gonderilen1", "sender": "@ayse:ev", "origin_server_ts": now, "content": {"msgtype": "m.text", "body": "sana da"}}, {"type": "m.room.redaction", "event_id": "$2", "sender": "@ali:ev", "origin_server_ts": now, "redacts": "$1", "content": {}}])));
    a.until("bridge.msg", |d| d["message"]["deleted"] == true).await;
    assert_eq!(a.texts(&room["id"]).await, ["geçmişten", "", "sana da"]);
    // Read here: read there.
    a.ok("bridge.read", json!({"room": room["id"]})).await;
    let hh = h.clone();
    until("read there", || hh.lock().unwrap().calls.iter().any(|c| c.ends_with("/read_markers"))).await;

    // magnup-omni started again: goes on by itself, brings nothing twice.
    run.abort();
    let _ = run.await;
    // Stopped is stopped: nothing of the old one goes on beside the new one.
    tokio::time::sleep(Duration::from_millis(300)).await;
    let before = h.lock().unwrap().calls.len();
    tokio::time::sleep(Duration::from_millis(900)).await;
    assert_eq!(h.lock().unwrap().calls.len(), before, "still running after it was stopped");
    let run = w.run();
    h.lock().unwrap().syncs.push(line("!oda:ev", json!([{"type": "m.room.message", "event_id": "$7", "sender": "@ali:ev", "origin_server_ts": now, "content": {"msgtype": "m.text", "body": "devam"}}])));
    a.said("devam").await;
    assert_eq!(a.texts(&room["id"]).await.len(), 4);
    assert_eq!(h.lock().unwrap().calls.iter().filter(|c| *c == "POST /_matrix/client/v3/login").count(), 2, "not signed in again");

    // Removed here: signed out there.
    let logins = |h: &H| h.lock().unwrap().calls.iter().filter(|c| c.ends_with("/logout")).count();
    a.ok("bridge.account.remove", json!({"account": acc["id"]})).await;
    let hh = h.clone();
    until("signed out there", || logins(&hh) == 1).await;
    let before = h.lock().unwrap().calls.len();
    tokio::time::sleep(Duration::from_millis(900)).await;
    assert_eq!(h.lock().unwrap().calls.len(), before, "nothing more is asked");

    // Signed out from there: said, and its token is gone here.
    a.events.clear();
    a.ok("bridge.account.add", json!({"network": "matrix", "homeserver": hs, "user": "ayse", "password": "doğru parola"})).await;
    a.state("on").await;
    h.lock().unwrap().dead = true;
    a.state("signed_out").await;
    let kept: i64 = w.app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM br_accounts WHERE session IS NOT NULL", [], |r| r.get(0)).unwrap();
    assert_eq!(kept, 0);
    run.abort();
    let _ = run.await;

    // For real, the server's own network is out of reach.
    w.settings.bridge_insecure = false;
    h.lock().unwrap().dead = false;
    let run = w.run();
    let calls = h.lock().unwrap().calls.len();
    a.events.clear();
    a.ok("bridge.account.add", json!({"network": "matrix", "homeserver": hs.replace("127.0.0.1", "localhost"), "user": "ayse", "password": "doğru parola"})).await;
    a.state("error").await;
    assert_eq!(h.lock().unwrap().calls.len(), calls);
    run.abort();
}

// ------------------------------------------------------------------ Slack

struct Sl {
    calls: Vec<(String, HashMap<String, String>)>,
    tx: broadcast::Sender<Value>,
    acks: Vec<Value>,
    base: String,
    opened: usize,
}

type S = Arc<Mutex<Sl>>;

async fn slack(State(s): State<S>, Path(m): Path<String>, hd: HeaderMap, Form(p): Form<HashMap<String, String>>) -> Response {
    let token = hd.get("authorization").and_then(|h| h.to_str().ok()).unwrap_or("").trim_start_matches("Bearer ").to_string();
    let mut g = s.lock().unwrap();
    g.calls.push((m.clone(), p.clone()));
    let n = g.calls.len();
    let bot = token.starts_with("xoxb-");
    if token.ends_with("kotu") {
        return Json(json!({"ok": false, "error": "invalid_auth"})).into_response();
    }
    let v = match m.as_str() {
        "auth.test" if bot => json!({"ok": true, "user_id": "UBOT", "bot_id": "BBOT", "user": "kopru", "team": "Ofis"}),
        "auth.test" => json!({"ok": true, "user_id": "UBEN", "user": "ben", "team": "Ofis"}),
        "apps.connections.open" => {
            assert!(token.starts_with("xapp-"));
            g.opened += 1;
            json!({"ok": true, "url": g.base.replace("http://", "ws://") + "/socket"})
        }
        "users.conversations" if bot => json!({"ok": true, "channels": [{"id": "CGENEL", "name": "genel"}]}),
        "users.conversations" => json!({"ok": true, "channels": [{"id": "DALI", "is_im": true, "user": "UALI"}, {"id": "CGENEL", "name": "genel"}]}),
        "users.info" => json!({"ok": true, "user": {"name": p["user"], "real_name": if p["user"] == "UALI" { "Ali Kaya" } else { "Ben" }}}),
        "conversations.history" if p["channel"] == "DALI" => json!({"ok": true, "messages": [{"type": "message", "user": "UALI", "text": "ikinci", "ts": format!("{}.0002", magnupd::util::now_ms() / 1000 - 50)}, {"type": "message", "user": "UALI", "text": "ilk &amp; <@UBEN>", "ts": format!("{}.0001", magnupd::util::now_ms() / 1000 - 60)}]}),
        "conversations.history" => json!({"ok": true, "messages": []}),
        "chat.postMessage" | "chat.update" | "chat.delete" => json!({"ok": true, "ts": format!("1800000000.{n:04}")}),
        "conversations.mark" => json!({"ok": true}),
        _ => json!({"ok": false, "error": "unknown_method"}),
    };
    let scopes = if bot { "chat:write,chat:write.customize" } else { "chat:write" };
    ([("x-oauth-scopes", scopes)], Json(v)).into_response()
}

async fn socket(State(s): State<S>, up: WebSocketUpgrade) -> Response {
    let mut rx = s.lock().unwrap().tx.subscribe();
    up.on_upgrade(move |mut ws: WebSocket| async move {
        let _ = ws.send(AxMsg::Text(json!({"type": "hello"}).to_string().into())).await;
        loop {
            tokio::select! {
                v = rx.recv() => {
                    let Ok(v) = v else { return };
                    let bye = v["type"] == "disconnect";
                    let _ = ws.send(AxMsg::Text(v.to_string().into())).await;
                    if bye { return; }
                }
                m = ws.recv() => match m {
                    Some(Ok(AxMsg::Text(t))) => s.lock().unwrap().acks.push(serde_json::from_str(&t).unwrap()),
                    Some(Ok(_)) => {}
                    _ => return,
                }
            }
        }
    })
}

fn envelope(n: u32, e: Value) -> Value {
    json!({"type": "events_api", "envelope_id": format!("e{n}"), "payload": {"event": e}})
}

async fn fake_slack() -> (S, String) {
    let s: S = Arc::new(Mutex::new(Sl { calls: vec![], tx: broadcast::channel(64).0, acks: vec![], base: String::new(), opened: 0 }));
    let base = serve(Router::new().route("/socket", axum::routing::get(socket)).route("/api/{m}", axum::routing::post(slack)).with_state(s.clone())).await;
    s.lock().unwrap().base = base.clone();
    (s, format!("{base}/api"))
}

#[tokio::test]
async fn slack_account() {
    let mut w = world(&["slack"]).await;
    let (s, base) = fake_slack().await;
    w.settings.slack_api = base;
    let run = w.run();
    let mut a = w.user("Mavis").await;
    let bad = a.ok("bridge.account.add", json!({"network": "slack", "token": "xoxp-kotu", "app_token": "xapp-1"})).await["account"]["id"].clone();
    assert_eq!(a.state("error").await["error"], "Slack: invalid_auth");
    a.ok("bridge.account.remove", json!({"account": bad})).await;
    a.ok("bridge.account.add", json!({"network": "slack", "token": "xoxp-iyi", "app_token": "xapp-1"})).await;
    assert_eq!(a.state("on").await["name"], "Ben · Ofis");
    let ss = s.clone();
    until("history asked", || ss.lock().unwrap().calls.iter().filter(|c| c.0 == "conversations.history").count() == 2).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let rooms = a.ok("bridge.rooms", json!({})).await["rooms"].clone();
    assert_eq!((&rooms[0]["name"], &rooms[0]["unread"], &rooms[1]["name"], &rooms[1]["muted"]), (&json!("Ali Kaya"), &json!(0), &json!("#genel"), &json!(true)));
    assert_eq!(a.texts(&rooms[0]["id"]).await, ["ilk & @Ben", "ikinci"]);

    let tx = s.lock().unwrap().tx.clone();
    tx.send(envelope(1, json!({"type": "message", "channel": "DALI", "channel_type": "im", "user": "UALI", "text": "bak: <https://x.com|site> &lt;3", "ts": "1800000001.0001"}))).unwrap();
    let e = a.said("bak: site (https://x.com) <3").await;
    assert_eq!((&e["message"]["author"], &e["notify"]), (&json!("Ali Kaya"), &json!(true)));
    let ss = s.clone();
    until("told Slack it was taken", || ss.lock().unwrap().acks.iter().any(|a| a["envelope_id"] == "e1")).await;
    // Slack wants a new connection: nothing is lost.
    tx.send(json!({"type": "disconnect", "reason": "refresh_requested"})).unwrap();
    let ss = s.clone();
    until("connected again", || ss.lock().unwrap().opened == 2 && ss.lock().unwrap().tx.receiver_count() >= 1).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    tx.send(envelope(2, json!({"type": "message", "subtype": "message_changed", "channel": "DALI", "message": {"ts": "1800000001.0001", "user": "UALI", "text": "düzeldi"}, "previous_message": {"text": "x"}}))).unwrap();
    assert_eq!(a.said("düzeldi").await["message"]["edited"], true);
    tx.send(envelope(3, json!({"type": "message", "subtype": "channel_join", "channel": "CGENEL", "user": "UALI", "text": "katıldı", "ts": "1800000002.0001"}))).unwrap();

    a.ok("bridge.send", json!({"room": rooms[0]["id"], "text": "<!channel> & selam"})).await;
    a.until("bridge.msg", |d| d["message"]["delivery"] == "sent").await;
    let sent = s.lock().unwrap().calls.iter().find(|c| c.0 == "chat.postMessage").unwrap().1.clone();
    assert_eq!((sent["channel"].as_str(), sent["text"].as_str()), ("DALI", "&lt;!channel&gt; &amp; selam"));
    assert!(!a.texts(&rooms[1]["id"]).await.iter().any(|t| t == "katıldı"));
    run.abort();
}

#[tokio::test]
async fn slack_channel_link() {
    let mut w = world(&["slack"]).await;
    let (s, base) = fake_slack().await;
    w.settings.slack_api = base;
    let run = w.run();
    let mut a = w.user("Mavis").await;
    a.ok("channel.join", json!({"name": "#ofis"})).await;
    let bot = a.ok("bridge.bot.add", json!({"network": "slack", "token": "xoxb-1", "app_token": "xapp-1"})).await["id"].clone();
    a.until("bridge.bots", |d| d["bots"][0]["state"] == "on" && d["bots"][0]["channels"][0]["name"] == "#genel").await;
    a.ok("bridge.link.add", json!({"bot": bot, "channel": "#ofis", "external": "CGENEL"})).await;
    a.ok("msg.send", json!({"target": "#ofis", "text": "merhaba <!here>"})).await;
    let ss = s.clone();
    let post = move || ss.lock().unwrap().calls.iter().find(|c| c.0 == "chat.postMessage").map(|c| c.1.clone());
    until("sent there", || post().is_some()).await;
    let p = post().unwrap();
    assert_eq!((p["username"].as_str(), p["text"].as_str()), ("Mavis", "merhaba &lt;!here&gt;"));
    tokio::time::sleep(Duration::from_millis(500)).await;
    let tx = s.lock().unwrap().tx.clone();
    // Its own words and threads do not come; somebody's do.
    tx.send(envelope(1, json!({"type": "message", "channel": "CGENEL", "subtype": "bot_message", "bot_id": "BBOT", "text": "merhaba", "ts": "1.1"}))).unwrap();
    tx.send(envelope(2, json!({"type": "message", "channel": "CGENEL", "user": "UALI", "thread_ts": "1.1", "text": "dizide", "ts": "1.2"}))).unwrap();
    tx.send(envelope(3, json!({"type": "message", "channel": "CGENEL", "user": "UALI", "text": "hoş geldin", "ts": "1.3"}))).unwrap();
    let e = a.until("message.new", |d| d["message"]["extra"]["bridge"].is_object()).await;
    assert_eq!((&e["message"]["text"], &e["message"]["extra"]["bridge"]["name"]), (&json!("hoş geldin"), &json!("Ali Kaya")));
    run.abort();
}

// ------------------------------------------------------------------ Discord

struct Dc {
    calls: Vec<(String, Value)>,
    tx: broadcast::Sender<Value>,
    identified: Vec<Value>,
    base: String,
    hooks: Vec<Value>,
}

type D = Arc<Mutex<Dc>>;

async fn discord(State(d): State<D>, method: Method, uri: Uri, hd: HeaderMap, body: axum::body::Bytes) -> Response {
    let p = uri.path().to_string();
    let b: Value = serde_json::from_slice(&body).unwrap_or_default();
    let mut g = d.lock().unwrap();
    g.calls.push((format!("{method} {p}"), b.clone()));
    let n = g.calls.len();
    let auth = hd.get("authorization").and_then(|h| h.to_str().ok()).unwrap_or("");
    if !p.starts_with("/webhooks/") && !auth.contains("iyi") {
        return (StatusCode::UNAUTHORIZED, Json(json!({"message": "401: Unauthorized", "code": 0}))).into_response();
    }
    let v = match (method.as_str(), p.as_str()) {
        ("GET", "/users/@me") => json!({"id": "99", "username": "Köprü"}),
        ("GET", "/gateway/bot") => json!({"url": g.base.replace("http://", "ws://") + "/gw"}),
        ("GET", "/channels/10/webhooks") => json!(g.hooks),
        ("POST", "/channels/10/webhooks") => {
            let h = json!({"id": "77", "token": "HOOK", "user": {"id": "99"}});
            g.hooks.push(h.clone());
            h
        }
        ("POST", "/webhooks/77/HOOK") => {
            if g.calls.iter().filter(|c| c.0 == "POST /webhooks/77/HOOK").count() == 1 {
                return (StatusCode::TOO_MANY_REQUESTS, Json(json!({"message": "slow", "retry_after": 0.1}))).into_response();
            }
            json!({"id": format!("9{n:03}")})
        }
        ("PATCH", _) => json!({}),
        ("DELETE", _) => return StatusCode::NO_CONTENT.into_response(),
        _ => return (StatusCode::NOT_FOUND, Json(json!({"message": "Unknown"}))).into_response(),
    };
    Json(v).into_response()
}

async fn gateway(State(d): State<D>, up: WebSocketUpgrade) -> Response {
    let mut rx = d.lock().unwrap().tx.subscribe();
    up.on_upgrade(move |mut ws: WebSocket| async move {
        let _ = ws.send(AxMsg::Text(json!({"op": 10, "d": {"heartbeat_interval": 300}}).to_string().into())).await;
        loop {
            tokio::select! {
                v = rx.recv() => {
                    let Ok(v) = v else { return };
                    if v["op"] == "drop" { return; }
                    let _ = ws.send(AxMsg::Text(v.to_string().into())).await;
                }
                m = ws.recv() => {
                    let Some(Ok(AxMsg::Text(t))) = m else { return };
                    let v: Value = serde_json::from_str(&t).unwrap();
                    let out = match v["op"].as_i64().unwrap() {
                        1 => vec![json!({"op": 11})],
                        2 => vec![json!({"op": 0, "s": 1, "t": "READY", "d": {"session_id": "OTURUM", "resume_gateway_url": "wss://x"}}),
                                  json!({"op": 0, "s": 2, "t": "GUILD_CREATE", "d": {"id": "1", "name": "Oyun", "channels": [{"id": "10", "type": 0, "name": "genel"}, {"id": "12", "type": 2, "name": "ses"}]}})],
                        6 => vec![json!({"op": 0, "s": 9, "t": "RESUMED", "d": {}}),
                                  json!({"op": 0, "s": 10, "t": "MESSAGE_CREATE", "d": {"id": "502", "type": 0, "channel_id": "10", "content": "kaçan mesaj", "author": {"id": "5", "username": "zoe"}}})],
                        _ => vec![],
                    };
                    if matches!(v["op"].as_i64(), Some(2 | 6)) { d.lock().unwrap().identified.push(v); }
                    for o in out { let _ = ws.send(AxMsg::Text(o.to_string().into())).await; }
                }
            }
        }
    })
}

#[tokio::test]
async fn discord_channel_link() {
    let mut w = world(&["discord"]).await;
    let d: D = Arc::new(Mutex::new(Dc { calls: vec![], tx: broadcast::channel(64).0, identified: vec![], base: String::new(), hooks: vec![] }));
    let base = serve(Router::new().route("/gw/", axum::routing::get(gateway)).fallback(discord).with_state(d.clone())).await;
    d.lock().unwrap().base = base.clone();
    w.settings.discord_api = base;
    let run = w.run();
    let mut a = w.user("Mavis").await;
    a.ok("channel.join", json!({"name": "#oyun"})).await;
    let token = |x: &str| format!("{}.abcdef.{}{x}", "M".repeat(26), "x".repeat(34));
    let bad = a.ok("bridge.bot.add", json!({"network": "discord", "token": token("kotu")})).await["id"].clone();
    let e = a.until("bridge.bots", |d| d["bots"][0]["state"] == "error").await;
    assert_eq!(e["bots"][0]["error"], "@bad_token");
    a.ok("bridge.bot.remove", json!({"bot": bad})).await;
    let bot = a.ok("bridge.bot.add", json!({"network": "discord", "token": token("iyi")})).await["id"].clone();
    let e = a.until("bridge.bots", |d| d["bots"][0]["state"] == "on" && d["bots"][0]["channels"][0].is_object()).await;
    assert_eq!(e["bots"][0]["channels"], json!([{"id": "10", "name": "#genel", "group": "Oyun"}]), "text channels only");
    assert!(e["bots"][0]["url"].as_str().unwrap().contains("client_id=99&"));
    a.ok("bridge.link.add", json!({"bot": bot, "channel": "#oyun", "external": "10"})).await;

    // From here: as Mavis, nobody called, in parts when long; edited and deleted there too.
    let long = format!("@everyone {}", "ş".repeat(2500));
    let m = a.ok("msg.send", json!({"target": "#oyun", "text": long})).await["message"]["id"].clone();
    let calls = |d: &D, what: &str| d.lock().unwrap().calls.iter().filter(|c| c.0.starts_with(what)).cloned().collect::<Vec<_>>();
    until("sent there", || calls(&d, "POST /webhooks").len() == 3).await;
    let p = calls(&d, "POST /webhooks");
    assert_eq!((&p[1].1["username"], &p[1].1["allowed_mentions"]["parse"], p[1].1["content"].as_str().unwrap().chars().count(), p[2].1["content"].as_str().unwrap().chars().count()), (&json!("Mavis"), &json!([]), 2000, 510));
    tokio::time::sleep(Duration::from_millis(300)).await;
    a.ok("msg.edit", json!({"id": m, "text": "kısa"})).await;
    until("edited there", || calls(&d, "PATCH").len() == 1).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    a.ok("msg.delete", json!({"id": m})).await;
    until("deleted there", || calls(&d, "DELETE").len() >= 3).await;

    // From there; not what our webhook said.
    let tx = d.lock().unwrap().tx.clone();
    let said = |id: &str, x: Value| {
        let mut m = json!({"id": id, "type": 0, "channel_id": "10", "content": "selam <@99>", "author": {"id": "5", "username": "zoe", "global_name": "Zoe"}, "mentions": [{"id": "99", "username": "Köprü"}]});
        x.as_object().unwrap().iter().for_each(|(k, v)| m[k] = v.clone());
        json!({"op": 0, "s": 5, "t": "MESSAGE_CREATE", "d": m})
    };
    tx.send(said("500", json!({"webhook_id": "77", "content": "yankı"}))).unwrap();
    tx.send(said("501", json!({}))).unwrap();
    let e = a.until("message.new", |d| d["message"]["extra"]["bridge"].is_object()).await;
    assert_eq!((&e["message"]["text"], &e["message"]["extra"]["bridge"]["name"], &e["message"]["extra"]["bridge"]["network"]), (&json!("selam @Köprü"), &json!("Zoe"), &json!("discord")));
    tx.send(json!({"op": 0, "s": 6, "t": "MESSAGE_DELETE", "d": {"id": "501", "channel_id": "10"}})).unwrap();
    a.until("message.deleted", |x| x["id"] == e["message"]["id"]).await;

    // The connection breaks: goes on where it was, with what was said meanwhile.
    tx.send(json!({"op": "drop"})).unwrap();
    let e = a.until("message.new", |d| d["message"]["text"] == "kaçan mesaj").await;
    assert_eq!(e["message"]["extra"]["bridge"]["name"], "zoe");
    let g = d.lock().unwrap();
    assert_eq!((g.identified.len(), &g.identified[1]["op"], &g.identified[1]["d"]["session_id"], &g.identified[1]["d"]["seq"]), (2, &json!(6), &json!("OTURUM"), &json!(6)));
    drop(g);
    run.abort();
}

// ------------------------------------------------------------------ WhatsApp

/// A helper that behaves as magnup-wa-bridge does.
const HELPER: &str = r#"#!/usr/bin/env python3
import json, sys
db = sys.argv[sys.argv.index("--db") + 1]
def say(**v): print(json.dumps(v), flush=True)
for l in sys.stdin:
    v = json.loads(l)
    c = v["cmd"]
    if c == "login":
        open(db, "w").write("anahtar")
        say(ev="qr", code="2@abc")
        say(ev="on", jid="90555:1@s.whatsapp.net", name="+90 555")
        say(ev="rooms", rooms=[{"id": "90532@s.whatsapp.net", "name": "Ali", "kind": "dm"}])
        say(ev="messages", messages=[{"room": "90532@s.whatsapp.net", "id": "A1", "author": "Ali", "text": "selam"}])
    elif c == "open":
        assert open(db).read() == "anahtar"
        say(ev="on", jid="90555:1@s.whatsapp.net", name="+90 555 yeniden")
    elif c == "send":
        if v["text"] == "olmaz": say(ev="sent", message=v["message"], error="WhatsApp: refused")
        else: say(ev="sent", message=v["message"], id="B1")
    elif c == "logout":
        open(db + ".logout", "w").write("1")
        say(ev="signed_out", error="")
"#;

#[tokio::test]
async fn whatsapp_account() {
    use std::os::unix::fs::PermissionsExt;
    let mut w = world(&["whatsapp"]).await;
    let helper = w.dir.path().join("helper.py");
    std::fs::write(&helper, HELPER).unwrap();
    std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();
    w.settings.wa_helper = helper;
    let run = w.run();
    let mut a = w.user("Mavis").await;
    let r = a.call("bridge.account.add", json!({"network": "whatsapp"})).await;
    assert_eq!(r["ok"], false, "the risk is accepted first");
    let id = a.ok("bridge.account.add", json!({"network": "whatsapp", "accept": true})).await["account"]["id"].as_i64().unwrap();
    assert_eq!(a.state("login").await["step"]["qr"], "2@abc");
    assert_eq!(a.state("on").await["name"], "+90 555");
    let room = a.said("selam").await["room"]["id"].clone();
    a.ok("bridge.send", json!({"room": room, "text": "olmaz"})).await;
    let e = a.until("bridge.msg", |d| d["message"]["delivery"] == "failed").await;
    assert_eq!(e["message"]["error"], "WhatsApp: refused");
    a.ok("bridge.send", json!({"room": room, "text": "tamam"})).await;
    a.until("bridge.msg", |d| d["message"]["delivery"] == "sent").await;

    let db = w.dir.path().join(format!("omni/whatsapp/{id}.db"));
    assert_eq!(std::fs::metadata(db.parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
    run.abort();
    let _ = run.await;
    let run = w.run();
    a.until("bridge.account", |d| d["account"]["name"] == "+90 555 yeniden").await;
    a.ok("bridge.account.remove", json!({"account": id})).await;
    until("unlinked and forgotten", || db.with_file_name(format!("{id}.db.logout")).exists() && !db.exists()).await;
    run.abort();
}
