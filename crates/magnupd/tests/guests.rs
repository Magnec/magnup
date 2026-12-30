//! Guests (5.2, karar 0064): the ways in, and that nothing but what they were let into is
//! ever within their reach.

use futures_util::{SinkExt, StreamExt};
use magnupd::settings::GuestSettings;
use magnupd::{App, Config};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

struct Srv {
    app: Arc<App>,
    base: String,
    _dir: tempfile::TempDir,
}

async fn start(f: impl FnOnce(&mut GuestSettings)) -> Srv {
    let dir = tempfile::tempdir().unwrap();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let mut cfg = Config { name: "Kahvehane".into(), public_url: base.clone(), data_dir: dir.path().to_path_buf(), registration: "open".into(), skip_setup: true, ..Config::default() };
    cfg.limits.requests_per_second = 5000;
    cfg.limits.burst = 5000;
    cfg.limits.messages_per_second = 500;
    let app = App::open(cfg).unwrap();
    let mut st = app.settings();
    st.guests.enabled = true;
    st.guests.approve = false;
    f(&mut st.guests);
    app.save_settings(st).unwrap();
    let router = magnupd::router(app.clone());
    tokio::spawn(async move { axum::serve(l, router).await.unwrap() });
    Srv { app, base, _dir: dir }
}

struct Client {
    ws: Ws,
    next: u64,
    events: Vec<Value>,
    /// Every frame's event name, kept for the whole test.
    seen: Vec<Value>,
    token: String,
    name: String,
}

impl Srv {
    async fn client(&self) -> Client {
        let (ws, _) = tokio_tungstenite::connect_async(self.base.replace("http://", "ws://") + "/ws").await.unwrap();
        let mut c = Client { ws, next: 0, events: vec![], seen: vec![], token: String::new(), name: String::new() };
        c.ok("hello", json!({"protocol": "magnup/1", "client": "test"})).await;
        c
    }

    async fn user(&self, name: &str) -> Client {
        let mut c = self.client().await;
        let email = format!("{}@test.dev", name.to_lowercase());
        c.ok("auth.register", json!({"username": name, "email": email, "password": "parola123"})).await;
        let code = self.app.mailer().last_code(&email).unwrap();
        c.logged(c_verify(name, &code), "auth.verify").await;
        c
    }

    /// Comes in with a link's key and waits for `ready`.
    async fn guest(&self, key: &str, name: &str) -> (Client, Value) {
        let mut c = self.client().await;
        let r = c.logged(json!({"key": key, "name": name}), "auth.guest").await;
        (c, r)
    }

    fn one<T: rusqlite::types::FromSql>(&self, sql: &str) -> T {
        self.app.db.lock().unwrap().query_row(sql, [], |r| r.get(0)).unwrap()
    }
}

fn c_verify(name: &str, code: &str) -> Value {
    json!({"username": name, "code": code, "device": "test"})
}

fn key(link: &Value) -> String {
    link["url"].as_str().unwrap().split_once('#').unwrap().1.to_string()
}

impl Client {
    async fn logged(&mut self, p: Value, m: &str) -> Value {
        let r = self.ok(m, p).await;
        self.token = r["token"].as_str().unwrap_or("").to_string();
        self.name = r["user"]["username"].as_str().unwrap_or("").to_string();
        self.event("ready").await
    }

    async fn recv(&mut self) -> Option<Value> {
        loop {
            match tokio::time::timeout(Duration::from_secs(10), self.ws.next()).await.unwrap_or_else(|_| panic!("timed out; {:?}", self.events)) {
                Some(Ok(Message::Text(t))) => {
                    let v: Value = serde_json::from_str(t.as_str()).unwrap();
                    if v.get("ev").is_some() {
                        self.seen.push(v.clone());
                    }
                    return Some(v);
                }
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => return None,
                _ => {}
            }
        }
    }

    async fn call(&mut self, m: &str, p: Value) -> Value {
        self.next += 1;
        let id = self.next;
        self.ws.send(Message::Text(json!({"id": id, "m": m, "p": p}).to_string().into())).await.unwrap();
        loop {
            let f = self.recv().await.unwrap_or_else(|| panic!("closed during {m}"));
            if f["re"] == id {
                return f;
            }
            self.events.push(f);
        }
    }

    async fn ok(&mut self, m: &str, p: Value) -> Value {
        let r = self.call(m, p.clone()).await;
        assert_eq!(r["ok"], true, "{m} {p}: {r}");
        r["r"].clone()
    }

    async fn err(&mut self, m: &str, p: Value) -> String {
        let r = self.call(m, p.clone()).await;
        assert_eq!(r["ok"], false, "{m} {p} should fail: {r}");
        r["err"]["code"].as_str().unwrap().to_string()
    }

    async fn event(&mut self, name: &str) -> Value {
        if let Some(i) = self.events.iter().position(|e| e["ev"] == name) {
            return self.events.remove(i)["d"].clone();
        }
        loop {
            let f = self.recv().await.unwrap_or_else(|| panic!("closed waiting for {name}"));
            if f["ev"] == name {
                return f["d"].clone();
            }
            self.events.push(f);
        }
    }

    /// Takes in what has arrived.
    async fn settle(&mut self) {
        tokio::time::sleep(Duration::from_millis(150)).await;
        self.call("ping", json!({})).await;
    }

    /// Until the server closes the connection; what it said last.
    async fn closed(&mut self) -> Vec<Value> {
        while let Some(f) = self.recv().await {
            self.events.push(f);
        }
        std::mem::take(&mut self.events)
    }

    fn saw(&self, text: &str) -> bool {
        self.seen.iter().any(|e| e.to_string().contains(text))
    }
}

/// What a guest may call, written down here a second time on purpose: a method added to the
/// server is not in this list, and one opened to guests has to be added in both places.
const OPEN: &[&str] = &[
    "ping", "emoji.list", "msg.send", "msg.edit", "msg.delete", "msg.react", "msg.unreact", "msg.history", "typing", "read.mark", "channel.part", "profile.get",
    "account.update", "voice.join", "voice.resume", "voice.offer", "voice.answer", "voice.candidate", "voice.layers", "voice.mute", "voice.media", "voice.hand",
    "voice.leave", "voice.diag", "game.kinds", "game.list", "game.create", "game.get", "game.join", "game.start", "game.leave", "game.watch", "game.move",
    "game.rematch", "game.chat", "game.react", "game.spectator_chat", "game.kick", "game.close", "guest.home",
];

const OPEN_EVENTS: &[&str] = &[
    "ready", "message.new", "message.edited", "message.deleted", "reaction.updated", "thread.updated", "channel.updated", "channel.renamed", "channel.write",
    "channel.purged", "channel.left", "kicked", "banned", "typing", "read.updated", "account.updated", "voice.state", "voice.speaking", "voice.quality", "voice.offer",
    "voice.answer", "voice.kicked", "game.table", "game.summary", "game.chat", "game.react", "game.alert", "game.kicked", "guest.ended", "guest.perms", "channel.joined", "voice.moved",
];

/// Every `"word.word"` in the server's source: all methods and events are among them.
fn dotted() -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for e in std::fs::read_dir(src).unwrap().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "rs")) {
        for part in std::fs::read_to_string(e.path()).unwrap().split('"') {
            let ok = part.contains('.') && !part.starts_with('.') && !part.ends_with('.') && part.len() < 40 && part.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_'));
            if ok {
                out.insert(part.to_string());
            }
        }
    }
    out
}

#[tokio::test]
async fn every_method_is_refused_unless_listed() {
    let s = start(|g| g.called = magnupd::guests::ALL).await;
    let mut a = s.user("Ayse").await;
    a.ok("channel.join", json!({"name": "#toplanti"})).await;
    let link = a.ok("guest.link.create", json!({"kind": "link", "channel": "#toplanti"})).await;
    let (mut g, _) = s.guest(&key(&link), "Deniz Kaya").await;
    let all = dotted();
    assert!(all.len() > 400 && all.contains("support.conv.ask") && all.contains("channel.delete"), "{}", all.len());
    let mut tried = 0;
    for m in all.iter().filter(|m| !m.starts_with("auth.") && !OPEN.contains(&m.as_str())) {
        // With everything a method might ask for, so that no refusal is about a missing field.
        let p = json!({"name": "#toplanti", "target": "#toplanti", "user": "Ayse", "id": 1, "channel": "#toplanti", "text": "x", "query": "x", "room": "#toplanti", "ws": 1, "role": "manager", "on": true, "kind": "xox"});
        let r = g.call(m, p).await;
        assert_eq!((&r["ok"], &r["err"]["code"]), (&json!(false), &json!("forbidden")), "{m}: {r}");
        tried += 1;
    }
    assert!(tried > 400);
    // And the events, by name.
    for ev in all.iter().filter(|m| !OPEN_EVENTS.contains(&m.as_str())) {
        assert!(!magnupd::guests::event_ok(&json!({"ev": ev, "d": {"id": 9, "target": "#x"}}), 0), "{ev}");
    }
    // The HTTP side.
    let http = reqwest::Client::new();
    for (path, code) in [("/api/avatar", 403), ("/api/admin/guests", 403), ("/api/admin/games", 403)] {
        let r = http.post(format!("{}{path}", s.base)).bearer_auth(&g.token).header("content-type", "application/json").body("{\"m\": \"get\"}").send().await.unwrap();
        assert_eq!(r.status().as_u16(), code, "{path}");
    }
}

#[tokio::test]
async fn a_guest_sees_their_channel_from_now_on_and_nothing_else() {
    let s = start(|_| {}).await;
    let mut a = s.user("Ayse").await;
    let mut b = s.user("Burak").await;
    for ch in ["#toplanti", "#yonetim"] {
        a.ok("channel.join", json!({"name": ch})).await;
        b.call("channel.join", json!({"name": ch})).await;
    }
    let old = a.ok("msg.send", json!({"target": "#toplanti", "text": "eski sır"})).await["message"]["id"].clone();
    let link = a.ok("guest.link.create", json!({"kind": "link", "channel": "#toplanti"})).await;
    let mut c = s.client().await;
    let info = c.ok("auth.guest.info", json!({"key": key(&link)})).await;
    assert_eq!((&info["place"]["name"], &info["by"], &info["via"]), (&json!("#toplanti"), &json!("Ayse"), &json!("link")));
    let ready = c.logged(json!({"key": key(&link), "name": "Deniz Kaya"}), "auth.guest").await;
    assert!(c.name.starts_with("Deniz_Kaya~"), "{}", c.name);
    assert_eq!(ready["user"]["guest"], true);
    assert_eq!(ready["channels"].as_array().unwrap().iter().map(|x| x["channel"]["name"].as_str().unwrap()).collect::<Vec<_>>(), ["#toplanti"]);
    assert_eq!(ready["channels"][0]["members"].as_array().unwrap().len(), 1, "themselves only");
    for k in ["dms", "presence", "roles", "categories", "events", "stations", "blocks"] {
        assert_eq!(ready[k], json!([]), "{k}");
    }
    assert!(!ready.to_string().contains("Burak") && !ready.to_string().contains("yonetim"));
    // Members see who came.
    let j = loop {
        let j = a.event("member.joined").await;
        if j["user"]["guest"] == true {
            break j;
        }
    };
    assert_eq!((&j["user"]["guest"], &j["user"]["display_name"]), (&json!(true), &json!("Deniz Kaya")));

    // Nothing from before: not in the history, not through an edit, a reaction or a reply.
    assert_eq!(c.ok("msg.history", json!({"target": "#toplanti"})).await["messages"], json!([]));
    assert_eq!(c.err("msg.react", json!({"id": old, "emoji": "👍"})).await, "not_found");
    assert_eq!(c.err("msg.send", json!({"target": "#toplanti", "text": "x", "reply_to": old})).await, "not_found");
    assert_eq!(c.err("msg.history", json!({"target": "#toplanti", "thread": old})).await, "not_found");
    a.ok("msg.edit", json!({"id": old, "text": "eski sır, düzeltildi"})).await;
    a.ok("msg.react", json!({"id": old, "emoji": "👍"})).await;
    a.ok("msg.send", json!({"target": "#yonetim", "text": "yalnız bize"})).await;
    a.ok("msg.send", json!({"target": "@Burak", "text": "özel"})).await;
    a.ok("presence.set", json!({"status": "away", "message": "yemekte"})).await;
    a.ok("profile.set", json!({"about": "gizli bilgi"})).await;
    b.ok("channel.join", json!({"name": "#yeni-kanal"})).await;
    let new = a.ok("msg.send", json!({"target": "#toplanti", "text": "hoş geldiniz"})).await["message"]["id"].clone();
    c.settle().await;
    assert!(c.saw("hoş geldiniz"));
    for no in ["eski sır", "yalnız bize", "özel", "yemekte", "gizli bilgi", "yeni-kanal", "Burak"] {
        assert!(!c.saw(no), "{no} reached the guest");
    }
    for e in &c.seen {
        assert!(OPEN_EVENTS.contains(&e["ev"].as_str().unwrap()), "{e}");
    }

    // Someone who has written is known by name and picture; the others do not exist.
    let u = c.ok("profile.get", json!({"user": "Ayse"})).await;
    assert_eq!((&u["user"]["about"], &u["presence"]["status"]), (&json!(""), &json!("offline")));
    assert_eq!(c.err("profile.get", json!({"user": "Burak"})).await, "not_found");
    // They take part.
    c.ok("msg.react", json!({"id": new, "emoji": "👋"})).await;
    let mine = c.ok("msg.send", json!({"target": "#toplanti", "text": "merhaba", "reply_to": new})).await["message"].clone();
    assert_eq!(mine["from"], json!(c.name));
    assert_eq!(b.event("message.new").await["message"]["target"], "#toplanti");
    // Not elsewhere, and not in private, from either side.
    assert_eq!(c.err("msg.send", json!({"target": "#yonetim", "text": "x"})).await, "not_member");
    assert_eq!(c.err("msg.send", json!({"target": "@Ayse", "text": "x"})).await, "forbidden");
    assert_eq!(c.err("msg.history", json!({"target": "@Ayse"})).await, "forbidden");
    let at = format!("@{}", c.name);
    assert_eq!(a.err("msg.send", json!({"target": at, "text": "x"})).await, "forbidden");
    assert_eq!(a.call("call.start", json!({"user": c.name})).await["ok"], false);
    assert_eq!(a.err("game.create", json!({"kind": "xox", "place": at})).await, "not_found");
    assert_eq!(s.one::<i64>("SELECT COUNT(*) FROM dms"), 1, "Ayse and Burak's");
    // Forwarding an old message, a poll, mentioning everyone, files: not theirs.
    for p in [json!({"forward": old}), json!({"poll": {"question": "?", "options": ["a", "b"]}}), json!({"attachments": ["x"]})] {
        let mut m = json!({"target": "#toplanti", "text": "x"});
        m.as_object_mut().unwrap().extend(p.as_object().unwrap().clone());
        assert_ne!(c.call("msg.send", m.clone()).await["ok"], json!(true), "{m}");
    }
    let http = reqwest::Client::new();
    let r = http.post(format!("{}/api/upload", s.base)).bearer_auth(&c.token).body("dosya").send().await.unwrap();
    assert_eq!(r.status().as_u16(), 403);
    // No role helps, and none is given.
    assert_eq!(a.err("channel.role", json!({"name": "#toplanti", "user": c.name, "role": "manager"})).await, "forbidden");
    let role = a.ok("role.create", json!({"name": "Yetkili"})).await;
    let rid = role["role"]["id"].clone();
    assert_eq!(a.err("role.assign", json!({"role": rid, "id": rid, "user": c.name})).await, "forbidden");
    let gid: i64 = s.one("SELECT user_id FROM guests");
    {
        let c = s.app.db.lock().unwrap();
        let admin = magnupd::perms::role_by_builtin(&c, "admin").unwrap().unwrap();
        magnupd::perms::set_user_role(&c, gid, admin.id, true).unwrap();
        assert_eq!(magnupd::perms::base(&c, gid).unwrap() & magnupd::perms::ADMIN, 0);
    }
}

#[tokio::test]
async fn links_live_within_the_panels_limits() {
    let s = start(|g| {
        g.hours = 2;
        g.uses = 3;
        g.called = magnupd::guests::WRITE | magnupd::guests::VOICE;
    })
    .await;
    let mut a = s.user("Ayse").await;
    let mut b = s.user("Burak").await;
    a.ok("channel.join", json!({"name": "#toplanti"})).await;
    a.ok("channel.join", json!({"name": "#gizli"})).await;
    a.ok("channel.update", json!({"name": "#gizli", "private": true})).await;
    // A member without the right to.
    b.call("channel.join", json!({"name": "#toplanti"})).await;
    assert_eq!(b.ok("guest.options", json!({})).await["may"], false);
    assert_eq!(b.err("guest.link.create", json!({"kind": "link", "channel": "#toplanti"})).await, "forbidden");
    // More than the panel allows is cut down.
    let l = a.ok("guest.link.create", json!({"kind": "link", "channel": "#toplanti", "hours": 900, "uses": 900, "can": {"files": true, "write": false}})).await;
    assert!(l["expires"].as_i64().unwrap() <= magnupd::util::now_ms() + 2 * 3_600_000);
    let row = a.ok("guest.links", json!({})).await["links"][0].clone();
    assert_eq!((&row["max_uses"], &row["can"]["files"], &row["can"]["write"], &row["can"]["voice"]), (&json!(3), &json!(false), &json!(false), &json!(true)));
    assert!(!a.ok("guest.links", json!({})).await.to_string().contains(&key(&l)), "the key is told once");
    assert_eq!(b.ok("guest.links", json!({})).await["links"], json!([]));
    let (mut g1, _) = s.guest(&key(&l), "Ali Bir").await;
    assert_eq!(g1.err("msg.send", json!({"target": "#toplanti", "text": "x"})).await, "forbidden", "this link: no writing");
    let _g2 = s.guest(&key(&l), "Ali İki").await;
    let _g3 = s.guest(&key(&l), "Ali Üç").await;
    let mut c = s.client().await;
    assert_eq!(c.err("auth.guest", json!({"key": key(&l), "name": "Ali Dört"})).await, "not_found", "full");
    assert_eq!(c.err("auth.guest.info", json!({"key": "yanlis"})).await, "not_found");

    // An invitation: one person, their name on it; also into a private channel.
    let i = a.ok("guest.link.create", json!({"kind": "invite", "channel": "#gizli", "name": "Selin", "uses": 50})).await;
    assert_eq!(c.ok("auth.guest.info", json!({"key": key(&i)})).await["name"], "Selin");
    let (mut g, _) = s.guest(&key(&i), "Selin").await;
    g.ok("msg.send", json!({"target": "#gizli", "text": "geldim"})).await;
    assert_eq!(c.err("auth.guest", json!({"key": key(&i), "name": "Başkası"})).await, "not_found", "used");
    // Cancelled: whoever came by it is out, at once.
    let id = i["id"].clone();
    assert_eq!(b.err("guest.link.revoke", json!({"id": id})).await, "not_found");
    a.ok("guest.link.revoke", json!({"id": id})).await;
    let last = g.closed().await;
    assert!(last.iter().any(|e| e["ev"] == "guest.ended" && e["d"]["reason"] == "revoked"), "{last:?}");
    let mut again = s.client().await;
    assert_eq!(again.err("auth.resume", json!({"token": g.token})).await, "unauthorized");
    assert_eq!(s.one::<i64>("SELECT COUNT(*) FROM guests g JOIN members m ON m.user_id = g.user_id WHERE g.state = 'ended'"), 0);

    // Whoever made a link and may no longer call guests in: it stops working.
    let l = a.ok("guest.link.create", json!({"kind": "link", "channel": "#toplanti"})).await;
    s.app.db.lock().unwrap().execute("UPDATE users SET role = 'member' WHERE username = 'Ayse'", []).unwrap();
    assert_eq!(c.err("auth.guest", json!({"key": key(&l), "name": "Cemre"})).await, "not_found");
}

#[tokio::test]
async fn someone_inside_lets_them_in() {
    let s = start(|g| g.approve = true).await;
    let mut a = s.user("Ayse").await;
    let mut b = s.user("Burak").await;
    a.ok("channel.join", json!({"name": "#toplanti"})).await;
    b.call("channel.join", json!({"name": "#toplanti"})).await;
    let l = a.ok("guest.link.create", json!({"kind": "link", "channel": "#toplanti"})).await;
    let mut c = s.client().await;
    let r = c.ok("auth.guest", json!({"key": key(&l), "name": "Deniz"})).await;
    assert_eq!(r["waiting"], true);
    let token = r["token"].as_str().unwrap().to_string();
    // While waiting: nothing, on this connection or another.
    assert_eq!(c.err("msg.history", json!({"target": "#toplanti"})).await, "unauthorized");
    let mut c2 = s.client().await;
    assert_eq!(c2.err("auth.resume", json!({"token": token})).await, "unauthorized");
    let http = reqwest::Client::new();
    assert_ne!(http.post(format!("{}/api/upload", s.base)).bearer_auth(&token).body("x").send().await.unwrap().status().as_u16(), 200);
    a.ok("msg.send", json!({"target": "#toplanti", "text": "kapıda biri var"})).await;
    let w = a.event("guest.waiting").await["guest"].clone();
    assert_eq!((&w["name"], &w["places"][0]), (&json!("Deniz"), &json!("#toplanti")));
    assert_eq!(b.ok("guest.list", json!({})).await["waiting"], json!([]), "an ordinary member does not decide");
    assert_eq!(b.err("guest.admit", json!({"id": w["id"]})).await, "forbidden");
    // The page loses its connection and comes back to the same place in the line.
    drop(c);
    let r = c2.ok("auth.guest", json!({"token": token})).await;
    assert_eq!(r["waiting"], true);
    a.ok("guest.admit", json!({"id": w["id"]})).await;
    c2.event("guest.admitted").await;
    assert_eq!(c2.logged(json!({"token": token}), "auth.guest").await["guest"]["via"], "link");
    assert_eq!(c2.ok("msg.history", json!({"target": "#toplanti"})).await["messages"], json!([]), "what was said while they waited is not theirs");

    // Turned down.
    let mut d = s.client().await;
    d.ok("auth.guest", json!({"key": key(&l), "name": "Kerem"})).await;
    let w = a.event("guest.waiting").await["guest"]["id"].clone();
    a.ok("guest.refuse", json!({"id": w})).await;
    assert_eq!(d.event("guest.refused").await["reason"], "refused");
    assert_eq!(s.one::<i64>("SELECT COUNT(*) FROM users WHERE display_name = 'Kerem'"), 0, "nothing is left of them");

    // Removed with a ban: the address stays out for a day.
    let id = a.ok("guest.list", json!({})).await["inside"][0]["id"].clone();
    s.app.db.lock().unwrap().execute("UPDATE guests SET ip = 'local'", []).unwrap();
    a.ok("guest.remove", json!({"id": id, "ban": true})).await;
    c2.closed().await;
    assert_eq!(d.err("auth.guest", json!({"key": key(&l), "name": "Yine Ben"})).await, "banned");
}

#[tokio::test]
async fn names_cannot_pass_for_a_member() {
    let s = start(|_| {}).await;
    let mut a = s.user("Ayse").await;
    a.ok("profile.set", json!({"display_name": "Ayşe Yılmaz"})).await;
    a.ok("channel.join", json!({"name": "#toplanti"})).await;
    let l = a.ok("guest.link.create", json!({"kind": "link", "channel": "#toplanti"})).await;
    let mut c = s.client().await;
    for no in ["Ayse", "ayşe", "AYŞE YILMAZ", "аyse", "Ayse.", "Yönetici", "Kahvehane", "Admin"] {
        assert_eq!(c.err("auth.guest", json!({"key": key(&l), "name": no})).await, "conflict", "{no}");
    }
    for no in ["", "x", "a\u{202e}li", "Deniz~12", "@deniz"] {
        assert_eq!(c.err("auth.guest", json!({"key": key(&l), "name": no})).await, "bad_request", "{no}");
    }
    assert_eq!(s.one::<i64>("SELECT uses FROM guest_links"), 0, "a refused name costs no place");
    let (_g, _) = s.guest(&key(&l), "Ayşegül").await;
    assert_eq!(c.err("auth.guest", json!({"key": key(&l), "name": "aysegul"})).await, "conflict", "another guest here now");
    // Rules are accepted on the way in.
    let mut st = s.app.settings();
    st.rules = "Kibar olun".into();
    s.app.save_settings(st).unwrap();
    assert_eq!(c.err("auth.guest", json!({"key": key(&l), "name": "Mert"})).await, "verification");
    assert_eq!(c.ok("auth.guest.info", json!({"key": key(&l)})).await["rules"], "Kibar olun");
    c.ok("auth.guest", json!({"key": key(&l), "name": "Mert", "rules": true})).await;
}

fn solve(p: &Value) -> Value {
    let (salt, bits) = (p["salt"].as_str().unwrap(), p["bits"].as_u64().unwrap() as u32);
    let n = (0i64..).find(|n| u32::from_str_radix(&magnupd::util::sha256_hex(&format!("{salt}:{n}"))[..8], 16).unwrap().leading_zeros() >= bits).unwrap();
    json!({"salt": salt, "n": n})
}

#[tokio::test]
async fn the_button_opens_only_what_was_chosen() {
    let s = start(|_| {}).await;
    let mut a = s.user("Ayse").await;
    a.ok("channel.join", json!({"name": "#salon"})).await;
    a.ok("channel.join", json!({"name": "#ofis"})).await;
    let http = reqwest::Client::new();
    let token = a.token.clone();
    let panel = |p: Value| {
        let (http, url, t) = (http.clone(), format!("{}/api/admin/guests", s.base), token.clone());
        async move {
            let r = http.post(url).bearer_auth(t).json(&p).send().await.unwrap();
            (r.status().as_u16(), r.json::<Value>().await.unwrap())
        }
    };
    let features = |c: &Value| c["server"]["features"].as_array().unwrap().iter().any(|f| f == "guest_button");
    let mut c = s.client().await;
    assert_eq!(c.err("auth.guest.info", json!({})).await, "forbidden", "the button is off");
    assert_eq!(panel(json!({"m": "save", "p": {"open": true}})).await.0, 400, "nowhere to go");
    let (_, page) = panel(json!({"m": "get"})).await;
    let salon = page["channels"].as_array().unwrap().iter().find(|x| x["name"] == "#salon").unwrap()["id"].clone();
    let (code, page) = panel(json!({"m": "save", "p": {"open": true, "open_channels": [salon], "open_games": ["xox"], "open_slow": 1, "per_address": 3}})).await;
    assert_eq!((code, &page["settings"]["button"]), (200, &json!(true)));
    let hello = s.client().await.ok("hello", json!({"protocol": "magnup/1"})).await;
    assert!(features(&hello));

    let info = c.ok("auth.guest.info", json!({})).await;
    assert_eq!(c.err("auth.guest", json!({"name": "Mert"})).await, "expired", "no puzzle solved");
    let p = solve(&info["puzzle"]);
    let ready = c.logged(json!({"name": "Mert", "puzzle": p}), "auth.guest").await;
    assert_eq!(ready["channels"].as_array().unwrap().len(), 1);
    assert_eq!(ready["channels"][0]["channel"]["name"], "#salon");
    let mut d = s.client().await;
    assert_eq!(d.err("auth.guest", json!({"name": "Can", "puzzle": p})).await, "expired", "a puzzle counts once");
    // Slower, and without links; a link cannot be slipped in by an edit either.
    let m = c.ok("msg.send", json!({"target": "#salon", "text": "selam"})).await["message"]["id"].clone();
    assert_eq!(c.err("msg.send", json!({"target": "#salon", "text": "bir daha"})).await, "rate_limited");
    tokio::time::sleep(Duration::from_millis(1100)).await;
    assert_eq!(c.err("msg.send", json!({"target": "#salon", "text": "bak: ornek.com/x"})).await, "forbidden");
    assert_eq!(c.err("msg.edit", json!({"id": m, "text": "https://ornek.com"})).await, "forbidden");
    // The lobby's tables are theirs only when opened to guests, and only the chosen games.
    let closed = a.ok("game.create", json!({"kind": "xox"})).await["table"]["id"].clone();
    let other = a.ok("game.create", json!({"kind": "rps", "guests": true})).await["table"]["id"].clone();
    let open = a.ok("game.create", json!({"kind": "xox", "guests": true})).await["table"]["id"].clone();
    let list = c.ok("game.list", json!({})).await["tables"].clone();
    assert_eq!(list.as_array().unwrap().iter().map(|t| t["id"].clone()).collect::<Vec<_>>(), std::slice::from_ref(&open));
    for id in [&closed, &other] {
        assert_eq!(c.err("game.join", json!({"id": id})).await, "not_found");
        assert_eq!(c.err("game.get", json!({"id": id})).await, "not_found");
    }
    assert_eq!(c.err("game.create", json!({"kind": "xox"})).await, "forbidden", "not allowed to open tables");
    c.ok("game.join", json!({"id": open})).await;
    // The limit per address.
    for n in ["Can", "Ece"] {
        let i = d.ok("auth.guest.info", json!({})).await;
        s.client().await.ok("auth.guest", json!({"name": n, "puzzle": solve(&i["puzzle"])})).await;
    }
    let i = d.ok("auth.guest.info", json!({})).await;
    assert_eq!(d.err("auth.guest", json!({"name": "Fazla", "puzzle": solve(&i["puzzle"])})).await, "rate_limited");

    // Rules change for those inside at once.
    c.settle().await;
    panel(json!({"m": "save", "p": {"open_can": {"write": false}}})).await;
    assert_eq!(c.event("guest.perms").await["can"]["write"], false);
    assert_eq!(c.err("msg.send", json!({"target": "#salon", "text": "hâlâ?"})).await, "forbidden");
    // Everybody out, and the door shut.
    let (_, page) = panel(json!({"m": "close"})).await;
    assert_eq!((&page["settings"]["enabled"], &page["inside"]), (&json!(false), &json!([])));
    let last = c.closed().await;
    assert!(last.iter().any(|e| e["ev"] == "guest.ended"), "{last:?}");
    assert_eq!(d.err("auth.guest.info", json!({})).await, "forbidden");
    // What they wrote stays under their name, until the panel erases it.
    let (_, past) = panel(json!({"m": "past"})).await;
    let mert = past["past"].as_array().unwrap().iter().find(|x| x["name"] == "Mert").unwrap().clone();
    assert_eq!(mert["messages"], 1);
    assert_eq!(panel(json!({"m": "erase", "p": {"id": mert["id"]}})).await.0, 200);
    assert_eq!(s.one::<i64>("SELECT COUNT(*) FROM messages WHERE text = 'selam'"), 0);
    // A member's account is not erased through here.
    let ayse: i64 = s.one("SELECT id FROM users WHERE username = 'Ayse'");
    assert_eq!(panel(json!({"m": "erase", "p": {"id": ayse}})).await.0, 404);
}

#[tokio::test]
async fn a_table_for_guests_counts_for_nothing() {
    let s = start(|_| {}).await;
    let mut a = s.user("Ayse").await;
    a.ok("channel.join", json!({"name": "#gizli-oda"})).await;
    a.ok("channel.update", json!({"name": "#gizli-oda", "private": true})).await;
    let t = a.ok("game.create", json!({"kind": "xox", "place": "#gizli-oda"})).await["table"].clone();
    assert_eq!(t["guests"], false);
    let id = t["id"].clone();
    let l = a.ok("guest.link.create", json!({"kind": "link", "table": id})).await;
    assert_eq!(a.ok("game.get", json!({"id": id})).await["table"]["guests"], true, "said before it starts");
    let (mut g, ready) = s.guest(&key(&l), "Deniz").await;
    assert_eq!((&ready["guest"]["table"], &ready["channels"]), (&id, &json!([])), "no waiting at a table, no channel");
    let t = g.ok("game.join", json!({"id": id})).await["table"].clone();
    assert_eq!(t["status"], "playing");
    assert_eq!(t["place"], "", "the channel's name is not told");
    a.ok("game.chat", json!({"id": id, "text": "kolay gelsin"})).await;
    // The connection drops: the seat is theirs when they come back.
    let token = g.token.clone();
    drop(g);
    let mut g = s.client().await;
    g.logged(json!({"token": token}), "auth.resume").await;
    let t = g.ok("game.get", json!({"id": id})).await["table"].clone();
    assert!(t["you"].is_i64());
    let first = if t["turn"] == t["you"] { 1 } else { 0 };
    // Whoever begins wins a column.
    for (i, cell) in [0, 1, 3, 4, 6].iter().enumerate() {
        let r = if (i + first) % 2 == 0 { a.call("game.move", json!({"id": id, "move": {"cell": cell}})).await } else { g.call("game.move", json!({"id": id, "move": {"cell": cell}})).await };
        assert_eq!(r["ok"], true, "{i} {r}");
    }
    let t = a.ok("game.get", json!({"id": id})).await["table"].clone();
    assert_eq!(t["status"], "done");
    assert_eq!(s.one::<i64>("SELECT COUNT(*) FROM game_results WHERE guests = 1 AND rated = 0"), 1);
    assert_eq!(s.one::<i64>("SELECT COUNT(*) FROM game_stats"), 0);
    let st = a.ok("game.stats", json!({})).await;
    assert_eq!((&st["top"], &st["week"]), (&json!([]), &json!([])));
    assert!(!g.seen.iter().any(|e| e.to_string().contains("gizli-oda")), "nor in any event");
    // Again at the same table, with the same visit.
    a.ok("game.rematch", json!({"id": id})).await;
    g.ok("game.rematch", json!({"id": id})).await;
    assert_eq!(g.ok("game.get", json!({"id": id})).await["table"]["status"], "playing");
    // Other tables are not theirs, nor is a rated table ever opened mid-game.
    let t2 = a.ok("game.create", json!({"kind": "xox"})).await["table"]["id"].clone();
    assert_eq!(g.err("game.join", json!({"id": t2})).await, "not_found");
    let mut b = s.user("Burak").await;
    b.ok("game.join", json!({"id": t2})).await;
    assert_eq!(a.err("guest.link.create", json!({"kind": "link", "table": t2})).await, "conflict");
    assert_eq!(b.err("guest.table", json!({"id": t2})).await, "forbidden");
    // They leave: the game ends for the other one, and the visit with it.
    g.ok("auth.logout", json!({})).await;
    assert_eq!(a.ok("game.get", json!({"id": id})).await["table"]["status"], "done");
    assert_eq!(s.one::<i64>("SELECT COUNT(*) FROM users WHERE kind = 'guest'"), 0);
}

#[tokio::test]
async fn a_guest_becomes_a_member_with_what_they_wrote() {
    let s = start(|_| {}).await;
    let mut a = s.user("Ayse").await;
    a.ok("channel.join", json!({"name": "#toplanti"})).await;
    let l = a.ok("guest.link.create", json!({"kind": "link", "channel": "#toplanti"})).await;
    let (mut g, _) = s.guest(&key(&l), "Deniz").await;
    let m = g.ok("msg.send", json!({"target": "#toplanti", "text": "misafirken yazdım"})).await["message"]["id"].clone();
    g.ok("auth.register", json!({"username": "Denizci", "email": "d@test.dev", "password": "parola123"})).await;
    assert_eq!(s.one::<i64>("SELECT COUNT(*) FROM guests WHERE state = 'in'"), 1, "not before the address is confirmed");
    let code = s.app.mailer().last_code("d@test.dev").unwrap();
    let old = g.name.clone();
    // The same connection goes on, now as the account.
    let ready = g.logged(c_verify("Denizci", &code), "auth.verify").await;
    assert_eq!((&ready["user"]["username"], &ready["guest"]), (&json!("Denizci"), &json!(null)));
    let r = a.event("user.renamed").await;
    assert_eq!((&r["old"], &r["name"]), (&json!(old), &json!("Denizci")));
    let h = a.ok("msg.history", json!({"target": "#toplanti"})).await;
    let mine = h["messages"].as_array().unwrap().iter().find(|x| x["id"] == m).unwrap().clone();
    assert_eq!(mine["from"], "Denizci");
    assert_eq!(s.one::<i64>("SELECT COUNT(*) FROM users WHERE kind = 'guest'"), 0);
    // An ordinary member from here on.
    g.ok("msg.search", json!({"query": "yazdım"})).await;
}

#[tokio::test]
async fn visits_end_by_themselves() {
    let s = start(|_| {}).await;
    let mut a = s.user("Ayse").await;
    a.ok("channel.join", json!({"name": "#toplanti"})).await;
    a.ok("channel.join", json!({"name": "#sir"})).await;
    a.ok("channel.update", json!({"name": "#sir", "private": true})).await;
    let l = a.ok("guest.link.create", json!({"kind": "link", "channel": "#toplanti"})).await;
    let l2 = a.ok("guest.link.create", json!({"kind": "link", "channel": "#sir"})).await;
    // Time is up.
    let (mut g, _) = s.guest(&key(&l), "Deniz").await;
    s.app.db.lock().unwrap().execute("UPDATE guests SET expires = 1", []).unwrap();
    magnupd::api::run_due(&s.app);
    assert!(g.closed().await.iter().any(|e| e["d"]["reason"] == "expired"));
    // Kicked out of the only place they were in.
    let (mut g, _) = s.guest(&key(&l), "Deniz").await;
    a.ok("channel.kick", json!({"name": "#toplanti", "user": g.name})).await;
    assert!(g.closed().await.iter().any(|e| e["ev"] == "guest.ended"));
    // The channel is encrypted from now on: guests out, its links gone, no new ones.
    let (mut g, _) = s.guest(&key(&l2), "Deniz").await;
    a.ok("channel.e2ee.enable", json!({"name": "#sir", "confirm": "#sir"})).await;
    assert!(g.closed().await.iter().any(|e| e["ev"] == "guest.ended"));
    assert_eq!(s.client().await.err("auth.guest", json!({"key": key(&l2), "name": "Deniz"})).await, "not_found");
    assert_eq!(a.err("guest.link.create", json!({"kind": "link", "channel": "#sir"})).await, "forbidden");
    // The channel is deleted.
    let (mut g, _) = s.guest(&key(&l), "Deniz").await;
    a.ok("channel.delete", json!({"name": "#toplanti", "confirm": "#toplanti"})).await;
    magnupd::api::run_due(&s.app);
    assert!(g.closed().await.iter().any(|e| e["ev"] == "guest.ended"), "nowhere left to be");
    // Addresses are not kept.
    assert_eq!(s.one::<i64>("SELECT COUNT(*) FROM guests WHERE state = 'ended' AND ip IS NOT NULL"), 0);
}

/// Off (the default): the server is as it was before 5.2.
#[tokio::test]
async fn off_means_off() {
    let s = start(|g| *g = GuestSettings::default()).await;
    let mut a = s.user("Ayse").await;
    a.ok("channel.join", json!({"name": "#genel"})).await;
    let hello = s.client().await.ok("hello", json!({"protocol": "magnup/1"})).await;
    assert!(!hello["server"]["features"].as_array().unwrap().iter().any(|f| f.as_str().unwrap().starts_with("guest")));
    assert_eq!(a.err("guest.link.create", json!({"kind": "link", "channel": "#genel"})).await, "forbidden");
    assert_eq!(a.ok("guest.options", json!({})).await["enabled"], false);
    let mut c = s.client().await;
    assert_eq!(c.err("auth.guest", json!({"name": "Deniz"})).await, "forbidden");
    assert_eq!(c.err("auth.guest.info", json!({"key": "x"})).await, "forbidden");
}

fn table_key(r: &Value) -> String {
    let url = r["url"].as_str().unwrap();
    assert!(url.contains("/table#"), "{url}");
    url.split_once('#').unwrap().1.to_string()
}

/// 5.3 (karar 0065): one address for a table. Members sit down with it wherever the table is,
/// also in the middle of a game; guests only where the panel and the host allow it.
#[tokio::test]
async fn a_tables_link() {
    let s = start(|_| {}).await;
    let mut a = s.user("Ayse").await;
    let mut b = s.user("Burak").await;
    let mut c = s.user("Cem").await;
    let mut d = s.user("Derya").await;
    a.ok("channel.join", json!({"name": "#gizli-oda"})).await;
    a.ok("channel.update", json!({"name": "#gizli-oda", "private": true})).await;
    let t = a.ok("game.create", json!({"kind": "batak", "place": "#gizli-oda"})).await["table"].clone();
    let id = t["id"].clone();

    // Whoever sits there shares it; always the same address.
    assert_eq!(b.err("game.link", json!({"id": id})).await, "forbidden");
    let r = a.ok("game.link", json!({"id": id})).await;
    let k = table_key(&r);
    assert_eq!((&r["guests"], &r["may_guests"]), (&json!(false), &json!(true)));
    assert_eq!(table_key(&a.ok("game.link", json!({"id": id})).await), k);

    // Someone not logged in sees what it is, and that they need an account.
    let mut out = s.client().await;
    let i = out.ok("auth.table", json!({"key": k})).await;
    assert_eq!((&i["by"], &i["game"], &i["filled"], &i["guests"]), (&json!("Ayse"), &json!("batak"), &json!(1), &json!(false)));
    assert!(!i.to_string().contains("gizli"), "{i}");
    assert_eq!(out.err("auth.guest", json!({"key": k, "name": "Yabancı"})).await, "not_found");
    assert_eq!(out.err("auth.table", json!({"key": "yanlis"})).await, "not_found");

    // A member who is not in that channel: not without the link; with it they sit down, and
    // are not told the channel's name anywhere.
    assert_eq!(b.err("game.join", json!({"id": id})).await, "forbidden");
    assert_eq!(b.err("game.open", json!({"key": "yanlis"})).await, "not_found");
    let v = b.ok("game.open", json!({"key": k})).await;
    assert_eq!(v["table"]["id"], id);
    let t = b.ok("game.join", json!({"id": id})).await["table"].clone();
    assert_eq!((&t["you"], &t["place"], &t["voice"]), (&json!(1), &json!(""), &json!(format!("game:{id}"))));
    assert!(!b.ok("game.list", json!({})).await.to_string().contains("gizli"));
    assert_eq!(a.ok("game.get", json!({"id": id})).await["table"]["place"], "#gizli-oda");
    // Seated, he may share it on; he does not open it to guests.
    assert_eq!(table_key(&b.ok("game.link", json!({"id": id})).await), k);
    assert_eq!(b.err("game.link", json!({"id": id, "guests": true})).await, "forbidden");
    // Sent away: not back in by the link.
    a.ok("game.kick", json!({"id": id, "user": "Burak"})).await;
    assert_eq!(b.err("game.open", json!({"key": k})).await, "forbidden");
    assert_eq!(b.err("game.join", json!({"id": id})).await, "forbidden");

    // The game is on, computers in three seats: the link gives one of them; without it, no.
    a.ok("game.start", json!({"id": id})).await;
    c.ok("game.open", json!({"key": k})).await;
    let t = c.ok("game.join", json!({"id": id})).await["table"].clone();
    assert_eq!((&t["status"], &t["seats"][1], &t["bots"][1]), (&json!("playing"), &json!("Cem"), &json!(false)));
    assert!(t["you"] == 1 && t["state"].to_string().len() > 2, "{t}");
    assert_eq!(d.err("game.join", json!({"id": id})).await, "forbidden");
    // The host cannot open a running, rated table to guests.
    assert_eq!(a.err("game.link", json!({"id": id, "guests": true})).await, "conflict");
    // No bot place left: watching is what remains.
    d.ok("game.open", json!({"key": k})).await;
    d.ok("game.join", json!({"id": id})).await;
    let mut e = s.user("Ece").await;
    let mut f = s.user("Fuat").await;
    e.ok("game.open", json!({"key": k})).await;
    e.ok("game.join", json!({"id": id})).await;
    f.ok("game.open", json!({"key": k})).await;
    assert_eq!(f.err("game.join", json!({"id": id})).await, "conflict");
    let t = f.ok("game.watch", json!({"id": id, "on": true})).await["table"].clone();
    assert!(t["you"].is_null() && t["place"] == "", "{t}");
    // It ends: nothing counts for those who came late, and nobody's rating moves.
    for x in [&mut c, &mut d, &mut e] {
        x.ok("game.leave", json!({"id": id})).await;
    }
    a.ok("game.leave", json!({"id": id})).await;
    assert_eq!(s.one::<i64>("SELECT COUNT(*) FROM game_stats s JOIN users u ON u.id = s.user_id WHERE u.username != 'Ayse'"), 0);
    assert_eq!(s.one::<i64>("SELECT COUNT(*) FROM game_results WHERE rated = 1"), 0);
    assert_eq!(s.one::<i64>("SELECT COUNT(*) FROM game_players WHERE user_id IS NOT NULL"), 1);
}

#[tokio::test]
async fn guests_come_by_the_tables_link() {
    let s = start(|_| {}).await;
    let mut a = s.user("Ayse").await;
    let mut b = s.user("Burak").await;
    let id = a.ok("game.create", json!({"kind": "xox"})).await["table"]["id"].clone();
    // The host opens it to guests while sharing it: one address for both.
    let r = a.ok("game.link", json!({"id": id, "guests": true})).await;
    let k = table_key(&r);
    assert_eq!((&r["guests"], &r["may_guests"]), (&json!(true), &json!(false)));
    let mut out = s.client().await;
    assert_eq!(out.ok("auth.table", json!({"key": k})).await["guests"], true);
    assert_eq!(out.ok("auth.guest.info", json!({"key": k})).await["place"]["id"], id);
    let (mut g, ready) = s.guest(&k, "Deniz").await;
    assert_eq!(ready["guest"]["table"], id);
    let t = g.ok("game.join", json!({"id": id})).await["table"].clone();
    assert_eq!((&t["status"], &t["guests"]), (&json!("playing"), &json!(true)));
    assert_eq!(g.err("game.link", json!({"id": id})).await, "forbidden", "a guest calls nobody in");
    // A member with the same address: both seats are taken, so they watch.
    b.ok("game.open", json!({"key": k})).await;
    assert_eq!(b.err("game.join", json!({"id": id})).await, "conflict");
    // The administrator closes guest links: members keep the address, guests lose it.
    let mut st = s.app.settings();
    st.guests.links = false;
    s.app.save_settings(st).unwrap();
    assert_eq!(out.ok("auth.table", json!({"key": k})).await["guests"], false);
    assert_eq!(out.err("auth.guest", json!({"key": k, "name": "Biri"})).await, "not_found");
    b.ok("game.open", json!({"key": k})).await;

    // Someone who may not call guests in still shares with members.
    let mine = b.ok("game.create", json!({"kind": "xox"})).await["table"]["id"].clone();
    let r = b.ok("game.link", json!({"id": mine})).await;
    assert_eq!(r["may_guests"], false);
    assert_eq!(b.err("game.link", json!({"id": mine, "guests": true})).await, "forbidden");
    // Closed: its address says so.
    b.ok("game.close", json!({"id": mine})).await;
    assert_eq!(a.err("game.open", json!({"key": table_key(&r)})).await, "not_found");

    // A guest takes a computer's seat too, at a table opened to guests before it started.
    let mut st = s.app.settings();
    st.guests.links = true;
    s.app.save_settings(st).unwrap();
    let id = a.ok("game.create", json!({"kind": "pisti", "guests": true})).await["table"]["id"].clone();
    a.ok("game.start", json!({"id": id})).await;
    let r = a.ok("game.link", json!({"id": id})).await;
    assert_eq!(r["guests"], true);
    let (mut g, _) = s.guest(&table_key(&r), "Selin").await;
    let t = g.ok("game.join", json!({"id": id})).await["table"].clone();
    assert_eq!((&t["status"], &t["you"]), (&json!("playing"), &json!(1)));
}

/// 5.4 (karar 0066): the community around their place, only as far as the panel shows it.
#[tokio::test]
async fn a_guest_sees_the_home_the_panel_gives_them() {
    use magnupd::guests as g;
    let s = start(|x| x.called = g::level(0, false)).await;
    let mut a = s.user("Ayse").await;
    let mut b = s.user("Burak").await;
    for ch in ["#tanisma", "#duyurular", "#muzik"] {
        a.ok("channel.join", json!({"name": ch})).await;
    }
    a.ok("channel.join", json!({"name": "#yonetim", "private": true})).await;
    a.ok("profile.set", json!({"about": "Kaptan"})).await;
    a.ok("msg.send", json!({"target": "#duyurular", "text": "Cuma toplanıyoruz"})).await;
    let quoted = a.ok("msg.send", json!({"target": "#tanisma", "text": "önceki konuşma"})).await["message"]["id"].clone();
    let at = magnupd::util::now_ms() + 86_400_000;
    for (title, place) in [("Bilgi yarışması", "#tanisma"), ("Gizli toplantı", "#yonetim"), ("Buluşma", "Kadıköy")] {
        a.ok("event.create", json!({"title": title, "starts": at, "place": place})).await;
    }
    let link = a.ok("guest.link.create", json!({"kind": "link", "channel": "#tanisma"})).await;

    // The narrow level: their place, no home.
    let (mut c, ready) = s.guest(&key(&link), "Deniz").await;
    assert_eq!(ready["guest"]["can"]["home"], false);
    assert_eq!(c.err("guest.home", json!({})).await, "forbidden");
    // Members have no such page.
    assert_ne!(b.call("guest.home", json!({})).await["ok"], json!(true));

    // The panel opens more. A link never gives more than when it was made.
    let duyuru: i64 = s.one("SELECT id FROM channels WHERE name = '#duyurular'");
    // As the panel saves it.
    let (http, url, token) = (reqwest::Client::new(), format!("{}/api/admin/guests", s.base), a.token.clone());
    let save = |p: Value| {
        let r = http.post(&url).bearer_auth(&token).json(&json!({"m": "save", "p": p}));
        async move { r.send().await.unwrap().error_for_status().unwrap().json::<Value>().await.unwrap() }
    };
    let page = save(json!({"called": g::mask_json(g::level(1, false)), "read_channels": [duyuru]})).await;
    assert_eq!(page["settings"]["read_channels"], json!([duyuru]));
    assert_eq!(page["settings"]["called"], page["levels"]["called"]["mid"]);
    c.settle().await;
    assert_eq!(c.err("guest.home", json!({})).await, "forbidden", "an old link");
    let link = a.ok("guest.link.create", json!({"kind": "link", "channel": "#tanisma"})).await;
    let (mut d, ready) = s.guest(&key(&link), "Ege").await;
    let mut names: Vec<&str> = ready["channels"].as_array().unwrap().iter().map(|x| x["channel"]["name"].as_str().unwrap()).collect();
    names.sort();
    assert_eq!(names, ["#duyurular", "#tanisma"]);
    let h = d.ok("guest.home", json!({})).await;
    assert_eq!(h["online"], 2);
    assert_eq!(h["people"], json!([]), "a number, no names");
    let locked: Vec<&str> = h["channels"].as_array().unwrap().iter().map(|x| x["name"].as_str().unwrap()).collect();
    assert!(locked.contains(&"#muzik") && !locked.contains(&"#yonetim") && !locked.contains(&"#duyurular"), "{locked:?}");
    let events: Vec<&str> = h["events"].as_array().unwrap().iter().map(|x| x["title"].as_str().unwrap()).collect();
    assert_eq!(events, ["Bilgi yarışması", "Buluşma"], "one in a private channel does not exist");
    for no in ["Ayse", "Burak", "Kaptan", "yonetim", "Gizli"] {
        assert!(!h.to_string().contains(no), "{no} in {h}");
    }

    // The channel they read: with what was there, nothing of theirs in it.
    let old = d.ok("msg.history", json!({"target": "#duyurular"})).await["messages"].clone();
    assert_eq!(old[0]["text"], "Cuma toplanıyoruz");
    assert_eq!(d.ok("msg.history", json!({"target": "#tanisma"})).await["messages"], json!([]), "elsewhere from now on");
    assert_ne!(d.call("msg.send", json!({"target": "#duyurular", "text": "x"})).await["ok"], json!(true));
    assert_ne!(d.call("msg.react", json!({"id": old[0]["id"], "emoji": "👍"})).await["ok"], json!(true));
    assert_ne!(d.call("typing", json!({"target": "#duyurular"})).await["ok"], json!(true));
    assert_ne!(d.call("voice.join", json!({"room": "#duyurular"})).await["ok"], json!(true));
    assert_ne!(d.call("game.create", json!({"kind": "xox", "place": "#duyurular"})).await["ok"], json!(true));
    assert_ne!(d.call("msg.history", json!({"target": "#muzik"})).await["ok"], json!(true));
    assert_eq!(d.err("msg.history", json!({"target": "#tanisma", "thread": quoted})).await, "not_found");
    a.ok("msg.send", json!({"target": "#duyurular", "text": "Saat yedide"})).await;
    assert_eq!(d.event("message.new").await["message"]["text"], "Saat yedide");
    // Who wrote there is known by name; what they say of themselves is not.
    assert_eq!(d.ok("profile.get", json!({"user": "Ayse"})).await["user"]["about"], "");
    assert_eq!(d.err("profile.get", json!({"user": "Burak"})).await, "not_found");

    // Names and cards where the panel shows them.
    save(json!({"called": g::mask_json(g::level(2, false))})).await;
    let link = a.ok("guest.link.create", json!({"kind": "link", "channel": "#tanisma"})).await;
    let (mut e, _) = s.guest(&key(&link), "Mira").await;
    let h = e.ok("guest.home", json!({})).await;
    assert_eq!(h["people"].as_array().unwrap().iter().map(|x| x["username"].as_str().unwrap()).collect::<Vec<_>>(), ["Ayse", "Burak"]);
    assert!(!h.to_string().contains("Kaptan"), "{h}");
    assert_eq!(e.ok("profile.get", json!({"user": "Ayse"})).await["user"]["about"], "Kaptan");
    assert_eq!(e.ok("profile.get", json!({"user": "Burak"})).await["user"]["username"], "Burak");
    assert_eq!(e.err("msg.send", json!({"target": "@Burak", "text": "x"})).await, "forbidden", "seen, not written to");

    // Taken away again: at once, for those inside.
    let muzik: i64 = s.one("SELECT id FROM channels WHERE name = '#muzik'");
    save(json!({"read_channels": [muzik]})).await;
    assert_eq!(d.event("channel.left").await["name"], "#duyurular");
    let j = d.event("channel.joined").await;
    assert_eq!((&j["state"]["channel"]["name"], j["state"]["members"].as_array().unwrap().len(), &j["users"]), (&json!("#muzik"), 1, &json!([])));
    assert_ne!(d.call("msg.history", json!({"target": "#duyurular"})).await["ok"], json!(true));
    // Out of the place they came for: a channel to read does not keep them.
    a.ok("channel.kick", json!({"name": "#tanisma", "user": d.name})).await;
    assert_eq!(d.event("guest.ended").await["reason"], "removed");
}

#[test]
fn a_door_that_was_never_opened_starts_from_todays_level() {
    use magnupd::guests as g;
    let dir = tempfile::tempdir().unwrap();
    let c = rusqlite::Connection::open(dir.path().join("x.db")).unwrap();
    let old = |enabled: bool, write: bool| {
        let mut st = magnupd::settings::Settings::from_config(&Config::default(), false);
        st.guests.enabled = enabled;
        st.guests.called = g::WRITE | g::VOICE | g::SPEAK | g::VIDEO | g::LINKS | g::PLAY | g::WATCH;
        st.guests.open_can = if write { g::WRITE } else { 0 } | g::VOICE | g::PLAY | g::WATCH;
        magnupd::settings::save(&c, &st).unwrap();
        magnupd::settings::load(&c).unwrap().unwrap().guests.called & g::HOME != 0
    };
    assert!(old(false, true));
    assert!(!old(true, true), "in use: nothing opens by itself");
    assert!(!old(false, false), "someone chose it");
}
