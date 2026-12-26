//! End-to-end tests: a real server on a random port, real WebSocket clients.

use futures_util::{SinkExt, StreamExt};
use magnupd::{App, Config};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

struct Server {
    app: Arc<App>,
    base: String,
    _dir: tempfile::TempDir,
}

async fn start(registration: &str) -> Server {
    let dir = tempfile::tempdir().unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let cfg = Config {
        name: "Test".into(),
        public_url: format!("http://{addr}"),
        data_dir: dir.path().to_path_buf(),
        registration: registration.into(),
        skip_setup: true,
        ..Config::default()
    };
    let app = App::open(cfg).unwrap();
    let router = magnupd::router(app.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    Server { app, base: format!("http://{addr}"), _dir: dir }
}

impl Server {
    fn invite(&self, uses: i64) -> String {
        let code = magnupd::util::new_invite_code();
        let now = magnupd::util::now_ms();
        magnupd::db::insert_invite(&self.app.db.lock().unwrap(), &code, None, uses, now + 3_600_000, now).unwrap();
        code
    }

    async fn client(&self) -> Client {
        self.client_at("/ws").await
    }

    async fn client_at(&self, path: &str) -> Client {
        let url = self.base.replace("http://", "ws://") + path;
        let (ws, _) = tokio_tungstenite::connect_async(url).await.unwrap();
        let mut c = Client { ws, next: 0, events: Vec::new(), token: String::new() };
        let r = c.ok("hello", json!({"protocol": "magnup/1", "client": "test"})).await;
        assert_eq!(r["server"]["protocol"], "magnup/1");
        c
    }

    /// Registers, verifies and returns a logged-in client (after `ready`).
    async fn user(&self, name: &str) -> Client {
        let mut c = self.client().await;
        let email = format!("{}@test.dev", name.to_lowercase());
        let r = c.ok("auth.register", json!({"username": name, "email": email, "password": "parola123", "invite": self.invite(1)})).await;
        assert_eq!(r["pending"], true);
        let code = self.app.mailer().last_code(&email).expect("code logged");
        let r = c.ok("auth.verify", json!({"username": name, "code": code, "device": "test"})).await;
        c.token = r["token"].as_str().unwrap().to_string();
        c.event("ready").await;
        c
    }

    async fn resume(&self, token: &str) -> Client {
        let mut c = self.client().await;
        c.ok("auth.resume", json!({"token": token})).await;
        c.event("ready").await;
        c.token = token.to_string();
        c
    }
}

struct Client {
    ws: Ws,
    next: u64,
    events: Vec<Value>,
    token: String,
}

impl Client {
    async fn recv(&mut self) -> Value {
        loop {
            let msg = tokio::time::timeout(Duration::from_secs(10), self.ws.next())
                .await
                .expect("timed out waiting for a frame")
                .expect("socket closed")
                .unwrap();
            if let Message::Text(t) = msg {
                return serde_json::from_str(t.as_str()).unwrap();
            }
        }
    }

    async fn call(&mut self, m: &str, p: Value) -> Value {
        self.next += 1;
        let id = self.next;
        self.ws.send(Message::Text(json!({"id": id, "m": m, "p": p}).to_string().into())).await.unwrap();
        loop {
            let f = self.recv().await;
            if f["re"] == id {
                return f;
            }
            if f.get("ev").is_some() {
                self.events.push(f);
            }
        }
    }

    async fn ok(&mut self, m: &str, p: Value) -> Value {
        let r = self.call(m, p.clone()).await;
        assert_eq!(r["ok"], true, "{m} {p} failed: {r}");
        r["r"].clone()
    }

    async fn err(&mut self, m: &str, p: Value) -> String {
        let r = self.call(m, p.clone()).await;
        assert_eq!(r["ok"], false, "{m} {p} should fail: {r}");
        r["err"]["code"].as_str().unwrap().to_string()
    }

    /// Next event with this name (skipping others).
    async fn event(&mut self, name: &str) -> Value {
        if let Some(pos) = self.events.iter().position(|e| e["ev"] == name) {
            return self.events.remove(pos)["d"].clone();
        }
        loop {
            let f = self.recv().await;
            if f["ev"] == name {
                return f["d"].clone();
            }
            if f.get("ev").is_some() {
                self.events.push(f);
            }
        }
    }

    /// Next event with this name whose payload passes `pred` (earlier ones are dropped).
    async fn event_where(&mut self, name: &str, pred: impl Fn(&Value) -> bool) -> Value {
        loop {
            let d = self.event(name).await;
            if pred(&d) {
                return d;
            }
        }
    }

    /// No event with this name arrives within a short time.
    async fn no_event(&mut self, name: &str) {
        assert!(!self.events.iter().any(|e| e["ev"] == name), "unexpected {name}");
        let deadline = tokio::time::Instant::now() + Duration::from_millis(300);
        while let Ok(Some(Ok(Message::Text(t)))) = tokio::time::timeout_at(deadline, self.ws.next()).await {
            let f: Value = serde_json::from_str(t.as_str()).unwrap();
            assert_ne!(f["ev"], name, "unexpected {name}: {f}");
            self.events.push(f);
        }
    }
}

/// Gives a built-in role (karar 0039) straight in the database.
fn give(app: &magnupd::App, user: i64, builtin: &str) {
    let c = app.db.lock().unwrap();
    let r = magnupd::perms::role_by_builtin(&c, builtin).unwrap().unwrap();
    magnupd::perms::set_user_role(&c, user, r.id, true).unwrap();
}

#[tokio::test]
async fn register_verify_and_ready() {
    let s = start("invite").await;
    let mut c = s.client().await;
    // Before login only hello/auth work.
    assert_eq!(c.err("channel.list", json!({})).await, "unauthorized");
    assert_eq!(c.err("auth.register", json!({"username": "ali", "email": "a@test.dev", "password": "parola123"})).await, "invite_required");
    assert_eq!(c.err("auth.register", json!({"username": "ali", "email": "a@test.dev", "password": "parola123", "invite": "YANLIS"})).await, "invite_required");
    assert_eq!(c.err("auth.register", json!({"username": "ali", "email": "a@test.dev", "password": "kısa", "invite": "X"})).await, "bad_request");
    let inv = s.invite(1);
    c.ok("auth.register", json!({"username": "Mavis", "email": "mavis@test.dev", "password": "parola123", "invite": inv})).await;
    // The invite is used up.
    assert_eq!(c.err("auth.register", json!({"username": "Kaptan", "email": "k@test.dev", "password": "parola123", "invite": inv})).await, "invite_required");
    // Not verified yet: login refuses.
    assert_eq!(c.err("auth.login", json!({"login": "mavis", "password": "parola123"})).await, "unverified");
    assert_eq!(c.err("auth.verify", json!({"username": "Mavis", "code": "000000"})).await, "invalid_code");
    assert_eq!(c.err("auth.resend", json!({"username": "Mavis"})).await, "rate_limited");
    let code = s.app.mailer().last_code("mavis@test.dev").unwrap();
    let r = c.ok("auth.verify", json!({"username": "Mavis", "code": code, "device": "Dizüstü"})).await;
    assert_eq!(r["user"]["username"], "Mavis");
    assert_eq!(r["user"]["role"], "owner", "first account owns the server");
    let ready = c.event("ready").await;
    assert_eq!(ready["channels"][0]["channel"]["name"], "#genel");
    assert_eq!(ready["channels"][0]["role"], "manager");
    let token = r["token"].as_str().unwrap().to_string();

    // Log in with password from a second connection; resume with the token from a third.
    let mut c2 = s.client().await;
    assert_eq!(c2.err("auth.login", json!({"login": "mavis", "password": "yanlisparola"})).await, "unauthorized");
    let r = c2.ok("auth.login", json!({"login": "MAVIS@test.dev", "password": "parola123", "device": "Telefon"})).await;
    assert_eq!(r["user"]["username"], "Mavis");
    c2.event("ready").await;
    let mut c3 = s.resume(&token).await;
    let list = c3.ok("auth.sessions", json!({})).await;
    assert_eq!(list["sessions"].as_array().unwrap().len(), 2);
    // Log out the phone from the laptop: its socket closes.
    let phone = list["sessions"].as_array().unwrap().iter().find(|x| x["device"] == "Telefon").unwrap()["id"].as_i64().unwrap();
    c3.ok("auth.revoke", json!({"session": phone})).await;
    let closed = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match c2.ws.next().await {
                None | Some(Err(_)) | Some(Ok(Message::Close(_))) => break,
                _ => {}
            }
        }
    })
    .await;
    assert!(closed.is_ok(), "revoked session should be disconnected");
    let mut c4 = s.client().await;
    assert_eq!(c4.err("auth.resume", json!({"token": "bogus"})).await, "unauthorized");
}

/// `ready` is the first event after a login; what happens while it is built follows it
/// (karar 0052 §B1). Before 3.2 the login's own presence event (and anything sent to the
/// person meanwhile) arrived first and was overwritten by the snapshot.
#[tokio::test]
async fn no_event_before_ready() {
    let s = start("invite").await;
    let a = s.user("Ayse").await;
    let mut b = s.user("Burak").await;
    let token = a.token.clone();
    let id = magnupd::db::user_by_name(&s.app.db.lock().unwrap(), "Ayse").unwrap().unwrap().id;
    drop(a);
    for _ in 0..100 {
        if s.app.hub.connection_count(id) == 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(s.app.hub.connection_count(id), 0, "Ayse went offline");
    let mut c = s.client().await;
    c.ws.send(Message::Text(json!({"id": 100, "m": "auth.resume", "p": {"token": token}}).to_string().into())).await.unwrap();
    // Messages to her channel while her snapshot is being gathered.
    for i in 0..3 {
        b.ok("msg.send", json!({"target": "#genel", "text": format!("selam {i}")})).await;
    }
    let mut before = Vec::new();
    loop {
        let f = c.recv().await;
        if f["ev"] == "ready" {
            break;
        }
        before.push(f);
    }
    assert!(before.iter().all(|f| f.get("ev").is_none()), "events before ready: {before:?}");
    assert!(before.iter().any(|f| f["re"] == 100 && f["ok"] == true));
    // Nothing was lost: she still gets her own presence and the three messages.
    let me = c.event_where("presence", |d| d["presence"]["user"] == "Ayse").await;
    assert_eq!(me["presence"]["status"], "online");
    for i in 0..3 {
        let m = c.event("message.new").await;
        assert_eq!(m["message"]["text"], format!("selam {i}"));
    }
}

#[tokio::test]
async fn password_reset() {
    let s = start("invite").await;
    let a = s.user("Selin").await;
    let mut c = s.client().await;
    c.ok("auth.reset_request", json!({"email": "yok@test.dev"})).await; // does not reveal accounts
    c.ok("auth.reset_request", json!({"email": "selin@test.dev"})).await;
    let code = s.app.mailer().last_code("selin@test.dev").unwrap();
    assert_eq!(c.err("auth.reset", json!({"email": "selin@test.dev", "code": "111111", "password": "yeniparola1"})).await, "invalid_code");
    c.ok("auth.reset", json!({"email": "selin@test.dev", "code": code, "password": "yeniparola1"})).await;
    // Old token is gone.
    let mut d = s.client().await;
    assert_eq!(d.err("auth.resume", json!({"token": a.token})).await, "unauthorized");
    d.ok("auth.login", json!({"login": "selin", "password": "yeniparola1"})).await;
}

#[tokio::test]
async fn chat_in_channels_and_private() {
    let s = start("invite").await;
    let mut a = s.user("Mavis").await;
    let mut b = s.user("Kaptan").await;
    // Mavis sees Kaptan arrive in #genel and come online.
    let j = a.event("member.joined").await;
    assert_eq!(j["member"]["user"], "Kaptan");

    // A second device of Mavis, for read sync.
    let mut a2 = s.resume(&a.token).await;

    let r = a.ok("msg.send", json!({"target": "#genel", "text": "selam \x02herkes\x02", "nonce": "n1"})).await;
    let m1 = r["message"]["id"].as_i64().unwrap();
    let got = b.event("message.new").await;
    assert_eq!(got["message"]["text"], "selam \x02herkes\x02");
    assert_eq!(got["message"]["from"], "Mavis");
    assert!(got.get("nonce").is_none(), "nonce only goes to the sender's devices");
    let mine = a2.event("message.new").await;
    assert_eq!(mine["nonce"], "n1");
    a.no_event("message.new").await; // the sending connection gets the reply instead

    // Reply, react, edit, delete.
    let r = b.ok("msg.send", json!({"target": "#genel", "text": "hoş geldin", "reply_to": m1})).await;
    let m2 = r["message"]["id"].as_i64().unwrap();
    assert_eq!(a.event("message.new").await["message"]["reply_to"], m1);
    b.ok("msg.react", json!({"id": m1, "emoji": "👍"})).await;
    a.ok("msg.react", json!({"id": m1, "emoji": "👍"})).await;
    let ru = a.event("reaction.updated").await;
    let ru = if ru["reactions"][0]["users"].as_array().unwrap().len() == 2 { ru } else { a.event("reaction.updated").await };
    assert_eq!(ru["reactions"][0]["users"], json!(["Kaptan", "Mavis"]));
    assert_eq!(b.err("msg.edit", json!({"id": m1, "text": "değil"})).await, "forbidden");
    b.ok("msg.edit", json!({"id": m2, "text": "hoş geldin!"})).await;
    let e = a.event("message.edited").await;
    assert_eq!(e["text"], "hoş geldin!");
    b.ok("msg.delete", json!({"id": m2})).await;
    assert_eq!(a.event("message.deleted").await["id"], m2);

    // History, oldest first.
    let h = b.ok("msg.history", json!({"target": "#genel"})).await;
    let msgs = h["messages"].as_array().unwrap();
    assert_eq!(msgs.len(), 2);
    assert_eq!(msgs[0]["id"], m1);
    assert_eq!(msgs[0]["reactions"][0]["emoji"], "👍");
    assert_eq!(msgs[1]["deleted"], true);
    assert_eq!(msgs[1]["text"], "");

    // Typing.
    b.ok("typing", json!({"target": "#genel", "state": "active"})).await;
    let t = a.event("typing").await;
    assert_eq!(t["user"], "Kaptan");

    // Read on one device → the other device hears about it.
    a.ok("read.mark", json!({"target": "#genel", "id": m2})).await;
    let ru = a2.event("read.updated").await;
    assert_eq!(ru["target"], "#genel");
    assert_eq!(ru["last_read"], m2);

    // Private messages: the target is the other person from each side.
    let r = a.ok("msg.send", json!({"target": "@kaptan", "text": "özelden selam"})).await;
    assert_eq!(r["message"]["target"], "@Kaptan");
    let got = b.event("message.new").await;
    assert_eq!(got["message"]["target"], "@Mavis");
    let h = b.ok("msg.history", json!({"target": "@Mavis"})).await;
    assert_eq!(h["messages"].as_array().unwrap().len(), 1);
    assert_eq!(a.err("msg.send", json!({"target": "@Mavis", "text": "kendime"})).await, "bad_request");
    assert_eq!(a.err("msg.send", json!({"target": "@hayalet", "text": "x"})).await, "not_found");

    // A new connection's ready shows the private conversation and unread counts.
    let mut b2 = s.resume(&b.token).await;
    let _ = &mut b2;
    let ready = {
        let mut c = s.client().await;
        c.ok("auth.resume", json!({"token": b.token})).await;
        c.event("ready").await
    };
    assert_eq!(ready["dms"][0]["user"]["username"], "Mavis");
    assert_eq!(ready["dms"][0]["unread"], 1);
    assert!(ready["presence"].as_array().unwrap().iter().any(|p| p["user"] == "Mavis" && p["status"] == "online"));

    // Presence and profile.
    a.ok("presence.set", json!({"status": "dnd", "message": "toplantıda"})).await;
    let p = b.event_where("presence", |p| p["presence"]["user"] == "Mavis" && p["presence"]["status"] != "online").await;
    assert_eq!(p["presence"]["status"], "dnd");
    assert_eq!(p["presence"]["message"], "toplantıda");
    a.ok("profile.set", json!({"display_name": "Mavis ☕", "about": "Merhaba"})).await;
    let p = b.event("profile.updated").await;
    assert_eq!(p["user"]["display_name"], "Mavis ☕");

    // Messages outside your channels are refused.
    b.ok("channel.join", json!({"name": "#gizli", "private": true})).await;
    assert_eq!(a.err("msg.send", json!({"target": "#gizli", "text": "x"})).await, "not_member");
    assert_eq!(a.err("msg.history", json!({"target": "#gizli"})).await, "not_member");
}

#[tokio::test]
async fn channels_roles_and_moderation() {
    let s = start("invite").await;
    let mut owner = s.user("Patron").await; // server owner
    let mut a = s.user("Ayse").await;
    let mut b = s.user("Burak").await;
    let mut c = s.user("Cem").await;
    let mut m = s.user("Mod").await;
    let mod_id = magnupd::db::user_by_name(&s.app.db.lock().unwrap(), "Mod").unwrap().unwrap().id;
    give(&s.app, mod_id, "moderator");

    // The one who opens a channel manages it.
    let st = a.ok("channel.join", json!({"name": "#Sohbet"})).await;
    assert_eq!(st["state"]["role"], "manager");
    assert_eq!(st["state"]["channel"]["name"], "#Sohbet");
    let st = b.ok("channel.join", json!({"name": "#sohbet"})).await; // case-insensitive
    assert_eq!(st["state"]["role"], "member");
    // Since 4.2 everyone online is in a new public channel at once.
    assert_eq!(st["state"]["members"].as_array().unwrap().len(), 5);
    c.ok("channel.join", json!({"name": "#sohbet"})).await;
    m.ok("channel.join", json!({"name": "#sohbet"})).await;
    let list = owner.ok("channel.list", json!({})).await;
    assert!(list["channels"].as_array().unwrap().iter().any(|ch| ch["name"] == "#Sohbet" && ch["members_count"] == 5));

    // Topic: members cannot, the manager can.
    assert_eq!(b.err("channel.topic", json!({"name": "#sohbet", "topic": "x"})).await, "forbidden");
    a.ok("channel.topic", json!({"name": "#sohbet", "topic": "Hoş geldiniz"})).await;
    assert_eq!(b.event("channel.updated").await["channel"]["topic"], "Hoş geldiniz");

    // Old IRC roles are gone.
    assert_eq!(a.err("channel.role", json!({"name": "#sohbet", "user": "Burak", "role": "op"})).await, "bad_request");
    // The manager makes Burak a manager too; equals cannot demote or kick each other.
    a.ok("channel.role", json!({"name": "#sohbet", "user": "Burak", "role": "manager"})).await;
    let u = c.event_where("member.updated", |e| e["member"]["user"] == "Burak").await;
    assert_eq!(u["member"]["role"], "manager");
    assert_eq!(b.err("channel.role", json!({"name": "#sohbet", "user": "Ayse", "role": "member"})).await, "forbidden");
    assert_eq!(b.err("channel.kick", json!({"name": "#sohbet", "user": "Ayse"})).await, "forbidden");
    assert_eq!(c.err("channel.role", json!({"name": "#sohbet", "user": "Cem", "role": "manager"})).await, "forbidden");

    // Mute: Cem cannot speak for a while, then can again.
    b.ok("channel.mute", json!({"name": "#sohbet", "user": "Cem", "minutes": 10})).await;
    assert_eq!(c.err("msg.send", json!({"target": "#sohbet", "text": "x"})).await, "muted");
    b.ok("channel.mute", json!({"name": "#sohbet", "user": "Cem", "minutes": 0})).await;
    c.ok("msg.send", json!({"target": "#sohbet", "text": "geri geldim"})).await;

    // A manager deletes Cem's message.
    let h = b.ok("msg.history", json!({"target": "#sohbet"})).await;
    let cem_msg = h["messages"].as_array().unwrap().last().unwrap()["id"].as_i64().unwrap();
    b.ok("msg.delete", json!({"id": cem_msg})).await;

    // Kick: Cem is out and told why.
    b.ok("channel.kick", json!({"name": "#sohbet", "user": "Cem", "reason": "sakin ol"})).await;
    let k = c.event("kicked").await;
    assert_eq!(k["reason"], "sakin ol");
    assert_eq!(a.event("member.left").await["reason"], "kick");
    c.ok("channel.join", json!({"name": "#sohbet"})).await; // kicks are not bans

    // Ban, ban list, unban.
    a.ok("channel.ban", json!({"name": "#sohbet", "user": "Cem", "reason": "spam"})).await;
    assert_eq!(c.event("banned").await["reason"], "spam");
    assert_eq!(c.err("channel.join", json!({"name": "#sohbet"})).await, "banned");
    let bans = a.ok("channel.bans", json!({"name": "#sohbet"})).await;
    assert_eq!(bans["bans"][0]["user"], "Cem");
    a.ok("channel.unban", json!({"name": "#sohbet", "user": "Cem"})).await;
    c.ok("channel.join", json!({"name": "#sohbet"})).await;

    // A server moderator outranks channel managers: may demote and mute them.
    m.ok("channel.role", json!({"name": "#sohbet", "user": "Burak", "role": "member"})).await;
    m.ok("channel.mute", json!({"name": "#sohbet", "user": "Ayse", "minutes": 1})).await;
    assert_eq!(a.err("channel.kick", json!({"name": "#sohbet", "user": "Mod"})).await, "forbidden");
    m.ok("channel.mute", json!({"name": "#sohbet", "user": "Ayse", "minutes": 0})).await;

    // Channel creation can be limited to moderators.
    magnupd::perms::restrict_channel_creation(&s.app.db.lock().unwrap()).unwrap();
    assert_eq!(c.err("channel.join", json!({"name": "#yeni"})).await, "forbidden");
    m.ok("channel.join", json!({"name": "#yeni"})).await;
    c.ok("channel.join", json!({"name": "#yeni"})).await; // joining an existing one is fine

    // The server owner can act in any channel.
    owner.ok("channel.topic", json!({"name": "#sohbet", "topic": "Sunucu duyurusu"})).await;

    // Part.
    c.ok("channel.part", json!({"name": "#sohbet"})).await;
    assert_eq!(a.event_where("member.left", |e| e["user"] == "Cem" && e["reason"] != "ban").await["reason"], "part");
    assert_eq!(c.err("channel.join", json!({"name": "yanlis"})).await, "bad_request");

    // Invites: admins only.
    assert_eq!(a.err("invite.create", json!({})).await, "forbidden");
    let inv = owner.ok("invite.create", json!({"uses": 3, "hours": 24})).await;
    let code = inv["invite"]["code"].as_str().unwrap().to_string();
    assert_eq!(inv["invite"]["uses_left"], 3);
    assert!(owner.ok("invite.list", json!({})).await["invites"].as_array().unwrap().iter().any(|i| i["code"] == code));
    owner.ok("invite.revoke", json!({"code": code})).await;
}

#[tokio::test]
async fn uploads_avatars_and_attachments() {
    let s = start("invite").await;
    let mut a = s.user("Mavis").await;
    let mut b = s.user("Kaptan").await;
    let http = reqwest::Client::new();

    // No token → 401.
    let r = http.post(format!("{}/api/upload", s.base)).body("x").send().await.unwrap();
    assert_eq!(r.status(), 401);

    // A real PNG: the server reads its size.
    let mut png = Vec::new();
    image::RgbaImage::from_pixel(40, 30, image::Rgba([255, 100, 61, 255]))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
    let r: Value = http
        .post(format!("{}/api/upload", s.base))
        .bearer_auth(&a.token)
        .header("content-type", "image/png")
        .header("x-filename", "g%C3%B6r%C3%BCnt%C3%BC.png")
        .body(png.clone())
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let att = &r["attachment"];
    assert_eq!(att["name"], "görüntü.png");
    assert_eq!(att["width"], 40);
    assert_eq!(att["height"], 30);
    let att_id = att["id"].as_str().unwrap().to_string();

    // Someone else cannot use Mavis's upload.
    assert_eq!(b.err("msg.send", json!({"target": "#genel", "text": "", "attachments": [att_id]})).await, "bad_request");
    let r = a.ok("msg.send", json!({"target": "#genel", "text": "", "attachments": [att_id]})).await;
    let url = r["message"]["attachments"][0]["url"].as_str().unwrap().to_string();
    assert_eq!(b.event("message.new").await["message"]["attachments"][0]["mime"], "image/png");
    // Used once only.
    assert_eq!(a.err("msg.send", json!({"target": "#genel", "text": "tekrar", "attachments": [att_id]})).await, "bad_request");

    let got = http.get(&url).send().await.unwrap();
    assert_eq!(got.headers()["content-type"], "image/png");
    assert!(got.headers()["content-disposition"].to_str().unwrap().starts_with("inline"));
    assert_eq!(got.bytes().await.unwrap().as_ref(), png.as_slice());

    // HTML is never served as HTML.
    let r: Value = http
        .post(format!("{}/api/upload", s.base))
        .bearer_auth(&a.token)
        .header("content-type", "text/html")
        .header("x-filename", "kotu.html")
        .body("<script>alert(1)</script>")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let got = http.get(r["attachment"]["url"].as_str().unwrap()).send().await.unwrap();
    assert_eq!(got.headers()["content-type"], "application/octet-stream");
    assert!(got.headers()["content-disposition"].to_str().unwrap().starts_with("attachment"));

    // Avatar: any image becomes a 256×256 PNG; others are told.
    let mut photo = Vec::new();
    image::RgbImage::from_pixel(300, 200, image::Rgb([10, 200, 90]))
        .write_to(&mut std::io::Cursor::new(&mut photo), image::ImageFormat::Jpeg)
        .unwrap();
    let r: Value = http
        .post(format!("{}/api/avatar", s.base))
        .bearer_auth(&a.token)
        .body(photo)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let avatar_url = r["user"]["avatar"].as_str().unwrap().to_string();
    assert!(avatar_url.contains("/media/a/"));
    assert_eq!(b.event("profile.updated").await["user"]["avatar"], avatar_url.as_str());
    let bytes = http.get(&avatar_url).send().await.unwrap().bytes().await.unwrap();
    let img = image::load_from_memory(&bytes).unwrap();
    assert_eq!((img.width(), img.height()), (256, 256));

    let r = http.post(format!("{}/api/avatar", s.base)).bearer_auth(&a.token).body("resim değil").send().await.unwrap();
    assert_eq!(r.status(), 400);

    // Server info without login.
    let info: Value = http.get(format!("{}/api/info", s.base)).send().await.unwrap().json().await.unwrap();
    assert_eq!(info["protocol"], "magnup/1");
    assert_eq!(info["registration"], "invite");
}

#[tokio::test]
async fn bad_frames_and_rate_limits() {
    let s = start("open").await;
    let mut c = s.client().await;
    c.ws.send(Message::Text("bu json değil".into())).await.unwrap();
    let f = c.recv().await;
    assert_eq!(f["ok"], false);
    assert_eq!(f["err"]["code"], "bad_request");
    assert_eq!(c.err("nope", json!({})).await, "unauthorized");

    // Open registration needs no invite.
    let mut a = s.user("Hizli").await;
    let mut limited = false;
    for n in 0..30 {
        let r = a.call("msg.send", json!({"target": "#genel", "text": format!("mesaj {n}")})).await;
        if r["ok"] == false {
            assert_eq!(r["err"]["code"], "rate_limited");
            limited = true;
            break;
        }
    }
    assert!(limited, "sending 30 messages at once should hit the limit");
}

#[tokio::test]
async fn search_respects_membership() {
    let s = start("invite").await;
    let mut a = s.user("Mavis").await;
    let mut b = s.user("Kaptan").await;
    let mut c = s.user("Pixel").await;
    a.ok("msg.send", json!({"target": "#genel", "text": "Kayıt ekranı yarın açılıyor"})).await;
    b.ok("msg.send", json!({"target": "#genel", "text": "ŞİFRE sıfırlama da çalışıyor mu?"})).await;
    b.ok("channel.join", json!({"name": "#gizli", "private": true})).await;
    b.ok("msg.send", json!({"target": "#gizli", "text": "gizli kayıt notu"})).await;
    a.ok("msg.send", json!({"target": "@Pixel", "text": "kayıt kodunu özelden attım"})).await;
    let del = a.ok("msg.send", json!({"target": "#genel", "text": "silinecek kayıt"})).await["message"]["id"].as_i64().unwrap();
    a.ok("msg.delete", json!({"id": del})).await;
    let edited = a.ok("msg.send", json!({"target": "#genel", "text": "eski metin"})).await["message"]["id"].as_i64().unwrap();
    a.ok("msg.edit", json!({"id": edited, "text": "yeni kayit metni"})).await;

    let texts = |r: &Value| -> Vec<String> {
        r["messages"].as_array().unwrap().iter().map(|m| m["text"].as_str().unwrap().to_string()).collect()
    };
    // Turkish letters fold: "kayit" finds "Kayıt", prefix matching, newest first.
    let r = a.ok("msg.search", json!({"query": "kayit"})).await;
    assert_eq!(texts(&r), vec!["yeni kayit metni", "kayıt kodunu özelden attım", "Kayıt ekranı yarın açılıyor"]);
    assert_eq!(r["messages"][1]["target"], "@Pixel");
    // Kaptan sees #gizli but not the private conversation between Mavis and Pixel.
    let r = b.ok("msg.search", json!({"query": "KAYIT"})).await;
    assert_eq!(texts(&r), vec!["yeni kayit metni", "gizli kayıt notu", "Kayıt ekranı yarın açılıyor"]);
    // Pixel sees the private message from their side.
    let r = c.ok("msg.search", json!({"query": "kod"})).await;
    assert_eq!(r["messages"][0]["target"], "@Mavis");
    // Diacritics, several words, filters.
    assert_eq!(texts(&a.ok("msg.search", json!({"query": "sifre sifir"})).await), vec!["ŞİFRE sıfırlama da çalışıyor mu?"]);
    assert_eq!(texts(&a.ok("msg.search", json!({"query": "kayıt", "from": "Kaptan"})).await).len(), 0);
    assert_eq!(texts(&b.ok("msg.search", json!({"query": "kayıt", "target": "#gizli"})).await), vec!["gizli kayıt notu"]);
    assert_eq!(a.err("msg.search", json!({"query": "kayıt", "target": "#gizli"})).await, "not_member");
    assert_eq!(texts(&a.ok("msg.search", json!({"query": "eski"})).await).len(), 0);
    assert_eq!(texts(&a.ok("msg.search", json!({"query": "\"*()"})).await).len(), 0);
}

#[tokio::test]
async fn threads_pins_and_emoji() {
    let s = start("invite").await;
    let mut a = s.user("Mavis").await;
    let mut b = s.user("Kaptan").await;
    // Mavis founded #genel? The first member of #genel is the default; make a fresh channel.
    a.ok("channel.join", json!({"name": "#proje"})).await;
    b.ok("channel.join", json!({"name": "#proje"})).await;
    let root = a.ok("msg.send", json!({"target": "#proje", "text": "Sürüm notlarını burada konuşalım"})).await["message"]["id"].as_i64().unwrap();
    let r1 = b.ok("msg.send", json!({"target": "#proje", "text": "ilk yanıt", "thread": root})).await;
    assert_eq!(r1["message"]["thread"], root);
    let u = a.event_where("thread.updated", |d| d["id"] == root).await;
    assert_eq!(u["replies"], 1);
    let r2 = a.ok("msg.send", json!({"target": "#proje", "text": "ikinci yanıt", "thread": root})).await["message"]["id"].as_i64().unwrap();
    // Nesting and cross-conversation threads are refused.
    assert_eq!(b.err("msg.send", json!({"target": "#proje", "text": "x", "thread": r2})).await, "bad_request");
    assert_eq!(b.err("msg.send", json!({"target": "#genel", "text": "x", "thread": root})).await, "bad_request");
    // The main timeline has only the root, with its reply count; the thread has the replies.
    let h = b.ok("msg.history", json!({"target": "#proje"})).await;
    let msgs = h["messages"].as_array().unwrap();
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0]["replies"], 2);
    assert!(msgs[0]["last_reply"].is_i64());
    let t = b.ok("msg.history", json!({"target": "#proje", "thread": root})).await;
    assert_eq!(t["root"]["id"], root);
    assert_eq!(t["messages"].as_array().unwrap().len(), 2);
    // Thread replies do not count as unread in the channel.
    let ready = {
        let mut c = s.client().await;
        c.ok("auth.resume", json!({"token": b.token})).await;
        c.event("ready").await
    };
    let proje = ready["channels"].as_array().unwrap().iter().find(|c| c["channel"]["name"] == "#proje").unwrap().clone();
    assert_eq!(proje["last_message"], root);
    // Deleting a reply updates the count.
    a.ok("msg.delete", json!({"id": r2})).await;
    assert_eq!(b.event_where("thread.updated", |d| d["id"] == root && d["replies"] == 1).await["replies"], 1);

    // Pins: the channel manager can, plain member cannot; DMs: both sides.
    assert_eq!(b.err("msg.pin", json!({"id": root})).await, "forbidden");
    a.ok("msg.pin", json!({"id": root})).await;
    let pe = b.event("message.pinned").await;
    assert_eq!(pe["pinned"], true);
    assert_eq!(pe["by"], "Mavis");
    let pins = b.ok("msg.pins", json!({"target": "#proje"})).await;
    assert_eq!(pins["messages"][0]["id"], root);
    assert_eq!(pins["messages"][0]["pinned"], true);
    let dm = b.ok("msg.send", json!({"target": "@Mavis", "text": "adres: Moda"})).await["message"]["id"].as_i64().unwrap();
    a.ok("msg.pin", json!({"id": dm})).await;
    assert_eq!(b.ok("msg.pins", json!({"target": "@Mavis"})).await["messages"][0]["id"], dm);
    a.ok("msg.unpin", json!({"id": root})).await;
    assert_eq!(b.ok("msg.pins", json!({"target": "#proje"})).await["messages"].as_array().unwrap().len(), 0);

    // Custom emoji through the admin API.
    let png = {
        let img = image::RgbaImage::from_pixel(300, 200, image::Rgba([255, 100, 61, 255]));
        let mut out = Vec::new();
        image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
        out
    };
    let http = reqwest::Client::new();
    // Only server admins; Mavis is a plain member here, so promote her.
    let mavis_id = magnupd::db::user_by_name(&s.app.db.lock().unwrap(), "Mavis").unwrap().unwrap().id;
    give(&s.app, mavis_id, "admin");
    let r = http.post(format!("{}/api/admin/emoji?name=Kahve%20Keyfi", s.base)).bearer_auth(&a.token).body(png.clone()).send().await.unwrap();
    assert_eq!(r.status(), 400, "bad name");
    let r = http.post(format!("{}/api/admin/emoji?name=kahve", s.base)).bearer_auth(&b.token).body(png.clone()).send().await.unwrap();
    assert_eq!(r.status(), 403, "members cannot add emoji");
    let r = http.post(format!("{}/api/admin/emoji?name=kahve", s.base)).bearer_auth(&a.token).body(png.clone()).send().await.unwrap();
    assert_eq!(r.status(), 200);
    let upd = b.event("emoji.updated").await;
    assert_eq!(upd["emoji"][0]["name"], "kahve");
    let url = upd["emoji"][0]["url"].as_str().unwrap().to_string();
    let img = http.get(&url).send().await.unwrap();
    assert_eq!(img.headers()["content-type"], "image/png");
    let decoded = image::load_from_memory(&img.bytes().await.unwrap()).unwrap();
    assert!(decoded.width() <= 128 && decoded.height() <= 128);
    assert_eq!(b.ok("emoji.list", json!({})).await["emoji"][0]["name"], "kahve");
    let r = http.post(format!("{}/api/admin/emoji?name=kahve", s.base)).bearer_auth(&a.token).body(png).send().await.unwrap();
    assert_eq!(r.status(), 400, "duplicate name");
    b.ok("msg.react", json!({"id": root, "emoji": ":kahve:"})).await;
    let r = http.delete(format!("{}/api/admin/emoji/kahve", s.base)).bearer_auth(&a.token).send().await.unwrap();
    assert_eq!(r.status(), 200);
    assert_eq!(b.event_where("emoji.updated", |d| d["emoji"].as_array().unwrap().is_empty()).await["emoji"], json!([]));
}

#[tokio::test]
async fn bots_and_webhooks() {
    let s = start("invite").await;
    let mut a = s.user("Mavis").await;
    let mavis_id = magnupd::db::user_by_name(&s.app.db.lock().unwrap(), "Mavis").unwrap().unwrap().id;
    give(&s.app, mavis_id, "admin");
    let http = reqwest::Client::new();

    // A bot account, added to #genel, connects with its token like any client.
    let r: Value = http
        .post(format!("{}/api/admin/bots", s.base))
        .bearer_auth(&a.token)
        .json(&json!({"username": "duyuru-botu", "display_name": "Duyuru Botu", "channels": ["#genel"]}))
        .send().await.unwrap().json().await.unwrap();
    let token = r["token"].as_str().unwrap().to_string();
    let j = a.event_where("member.joined", |d| d["member"]["user"] == "duyuru-botu").await;
    assert_eq!(j["user"]["bot"], true);
    let mut bot = s.resume(&token).await;
    bot.ok("msg.send", json!({"target": "#genel", "text": "Merhaba, ben bir botum"})).await;
    let m = a.event("message.new").await;
    assert_eq!(m["message"]["from"], "duyuru-botu");
    // No password login for bots; duplicate names refused; bots are not listed as users.
    let mut c = s.client().await;
    assert_eq!(c.err("auth.login", json!({"login": "duyuru-botu", "password": "!", "device": "x"})).await, "unauthorized");
    let r = http.post(format!("{}/api/admin/bots", s.base)).bearer_auth(&a.token).json(&json!({"username": "Mavis"})).send().await.unwrap();
    assert_eq!(r.status(), 400);
    let users: Value = http.get(format!("{}/api/admin/users", s.base)).bearer_auth(&a.token).send().await.unwrap().json().await.unwrap();
    assert!(users["users"].as_array().unwrap().iter().all(|u| u["username"] != "duyuru-botu"));
    let list: Value = http.get(format!("{}/api/admin/bots", s.base)).bearer_auth(&a.token).send().await.unwrap().json().await.unwrap();
    assert_eq!(list["bots"][0]["channels"], json!(["#genel"]));
    assert_eq!(list["bots"][0]["online"], true);
    // A new token closes the old connection.
    let id = list["bots"][0]["id"].as_i64().unwrap();
    let r: Value = http.post(format!("{}/api/admin/bots/{id}/token", s.base)).bearer_auth(&a.token).send().await.unwrap().json().await.unwrap();
    assert_ne!(r["token"], token);
    let mut c = s.client().await;
    assert_eq!(c.err("auth.resume", json!({"token": token})).await, "unauthorized");

    // A webhook posts into its channel; Discord-style `content` works too.
    let r: Value = http
        .post(format!("{}/api/admin/webhooks", s.base))
        .bearer_auth(&a.token)
        .json(&json!({"username": "github", "display_name": "GitHub", "channel": "genel"}))
        .send().await.unwrap().json().await.unwrap();
    let url = r["url"].as_str().unwrap().to_string();
    let r = http.post(&url).json(&json!({"text": "Yeni sürüm: 0.9.0"})).send().await.unwrap();
    assert_eq!(r.status(), 200);
    let m = a.event_where("message.new", |d| d["message"]["from"] == "github").await;
    assert_eq!(m["message"]["text"], "Yeni sürüm: 0.9.0");
    let r = http.post(&url).json(&json!({"content": "derleme başarılı"})).send().await.unwrap();
    assert_eq!(r.status(), 200);
    assert_eq!(http.post(&url).body("düz metin").send().await.unwrap().status(), 400);
    // AzuraCast's "now playing" (karar 0047): a card, once per song.
    let np = json!({"station": {"name": "Frigbo"}, "listeners": {"current": 3}, "live": {"is_live": false},
        "now_playing": {"sh_id": 7, "song": {"artist": "Doves", "title": "Kingdom Of Rust", "text": "", "art": "https://x/a.jpg"}}, "is_online": true});
    assert_eq!(http.post(&url).json(&np).send().await.unwrap().status(), 200);
    let m = a.event_where("message.new", |d| d["message"]["text"].as_str().is_some_and(|t| t.starts_with("🎵"))).await;
    assert_eq!(m["message"]["text"], "🎵 Şimdi çalıyor: Doves – Kingdom Of Rust · Frigbo");
    assert_eq!(m["message"]["extra"]["embeds"][0]["thumbnail"], "https://x/a.jpg");
    let again: Value = http.post(&url).json(&np).send().await.unwrap().json().await.unwrap();
    assert_eq!(again["skipped"], "same song");
    // Discord embeds without content.
    assert_eq!(http.post(&url).json(&json!({"embeds": [{"title": "Kart", "color": 255}]})).send().await.unwrap().status(), 200);
    let m = a.event_where("message.new", |d| d["message"]["text"] == "Kart").await;
    assert_eq!(m["message"]["extra"]["embeds"][0]["color"], "#0000FF");
    assert_eq!(http.post(url.replace("/api/hooks/", "/api/hooks/9")).json(&json!({"text": "x"})).send().await.unwrap().status(), 404);
    let bad = format!("{}x", url);
    assert_eq!(http.post(&bad).json(&json!({"text": "x"})).send().await.unwrap().status(), 404);
    // Rate limit: a burst of 10, then refusals.
    let mut limited = false;
    for _ in 0..15 {
        if http.post(&url).json(&json!({"text": "spam"})).send().await.unwrap().status() == 429 {
            limited = true;
        }
    }
    assert!(limited);
    // Deleting the webhook makes its URL dead.
    let list: Value = http.get(format!("{}/api/admin/bots", s.base)).bearer_auth(&a.token).send().await.unwrap().json().await.unwrap();
    let hid = list["webhooks"][0]["id"].as_i64().unwrap();
    http.delete(format!("{}/api/admin/webhooks/{hid}", s.base)).bearer_auth(&a.token).send().await.unwrap();
    assert_eq!(http.post(&url).json(&json!({"text": "x"})).send().await.unwrap().status(), 404);
}

/// 5.1: a bot's and a webhook's names change; tokens, addresses and past messages stay theirs.
#[tokio::test]
async fn renaming_bots() {
    let s = start("open").await;
    let mut a = s.user("Mavis").await; // the first account: the owner
    let mut b = s.user("Cem").await;
    let post = |path: String, tok: &str, body: Value| {
        let r = reqwest::Client::new().post(format!("{}{path}", s.base)).bearer_auth(tok).json(&body);
        async move {
            let r = r.send().await.unwrap();
            (r.status().as_u16(), r.json::<Value>().await.unwrap())
        }
    };
    let (_, r) = post("/api/admin/bots".into(), &a.token, json!({"username": "duyuru", "display_name": "Duyuru", "channels": ["#genel"]})).await;
    let (id, token) = (r["id"].as_i64().unwrap(), r["token"].as_str().unwrap().to_string());
    let mut bot = s.resume(&token).await;
    let mid = bot.ok("msg.send", json!({"target": "#genel", "text": "eski"})).await["message"]["id"].as_i64().unwrap();
    bot.ok("msg.send", json!({"target": "@Cem", "text": "selam"})).await;
    let path = format!("/api/admin/bots/{id}/name");

    // Only the panel's people; a name in use, a bad one, the server's own; a person is no bot.
    assert_eq!(post(path.clone(), &b.token, json!({"username": "x-bot"})).await.0, 403);
    for bad in ["Cem", "a", "boş luk", "silinmis-9", "kötü"] {
        assert_eq!(post(path.clone(), &a.token, json!({"username": bad})).await.0, 400, "{bad}");
    }
    let cem = magnupd::db::user_by_name(&s.app.db.lock().unwrap(), "Cem").unwrap().unwrap().id;
    assert_eq!(post(format!("/api/admin/bots/{cem}/name"), &a.token, json!({"username": "cemo"})).await.0, 404);

    // The shown name alone: the bot stays connected.
    assert_eq!(post(path.clone(), &a.token, json!({"display_name": "  Haber Botu  "})).await.0, 200);
    let u = b.event_where("profile.updated", |d| d["user"]["username"] == "duyuru").await;
    assert_eq!(u["user"]["display_name"], "Haber Botu");
    bot.ok("msg.send", json!({"target": "#genel", "text": "hâlâ buradayım"})).await;

    // The username: everyone is told, old messages follow, the same token works.
    assert_eq!(post(path.clone(), &a.token, json!({"username": "haber-botu"})).await, (200, json!({"username": "haber-botu"})));
    assert_eq!(b.event("user.renamed").await, json!({"old": "duyuru", "name": "haber-botu"}));
    let u = b.event_where("profile.updated", |d| d["user"]["username"] == "haber-botu").await;
    assert_eq!((&u["user"]["display_name"], &u["user"]["bot"]), (&json!("Haber Botu"), &json!(true)));
    let h = b.ok("msg.history", json!({"target": "#genel"})).await;
    assert_eq!(h["messages"].as_array().unwrap().iter().find(|m| m["id"] == mid).unwrap()["from"], "haber-botu");
    assert_eq!(b.ok("msg.history", json!({"target": "@haber-botu"})).await["messages"][0]["text"], "selam");
    let mut bot = s.resume(&token).await;
    bot.ok("msg.send", json!({"target": "#genel", "text": "yeni"})).await;
    a.event_where("message.new", |d| d["message"]["from"] == "haber-botu" && d["message"]["text"] == "yeni").await;
    // Only its case; and the old name is free again.
    assert_eq!(post(path, &a.token, json!({"username": "Haber-Botu"})).await.0, 200);
    let (st, r) = post("/api/admin/bots".into(), &a.token, json!({"username": "duyuru"})).await;
    assert_eq!(st, 200, "{r}");

    // A webhook: its address goes on working.
    let (_, r) = post("/api/admin/webhooks".into(), &a.token, json!({"username": "github", "channel": "genel"})).await;
    let (hid, url) = (r["id"].as_i64().unwrap(), r["url"].as_str().unwrap().to_string());
    assert_eq!(post(format!("/api/admin/webhooks/{hid}/name"), &a.token, json!({"username": "depo-haber", "display_name": "Depo"})).await.0, 200);
    assert_eq!(reqwest::Client::new().post(&url).json(&json!({"text": "geldi"})).send().await.unwrap().status(), 200);
    a.event_where("message.new", |d| d["message"]["from"] == "depo-haber" && d["message"]["text"] == "geldi").await;
    let log = a.ok("audit.list", json!({})).await.to_string();
    assert!(log.contains("bot.rename") && log.contains("webhook.rename"));
}

#[tokio::test]
async fn custom_roles_and_channel_permissions() {
    const VIEW: u64 = 1;
    const SEND: u64 = 2;
    let s = start("invite").await;
    let mut owner = s.user("Patron").await;
    let mut a = s.user("Ayse").await;
    let mut b = s.user("Burak").await;
    let mut c = s.user("Cem").await;

    // Roles arrive with the permission list.
    let roles = owner.ok("role.list", json!({})).await;
    assert!(roles["roles"].as_array().unwrap().iter().any(|r| r["builtin"] == "everyone"));
    assert!(roles["perm_list"].as_array().unwrap().iter().any(|p| p["key"] == "manage_roles"));

    // Members cannot make roles; the owner can.
    assert_eq!(a.err("role.create", json!({"name": "Ekip"})).await, "forbidden");
    assert_eq!(owner.err("role.create", json!({"name": "@kötü"})).await, "bad_request");
    let ekip = owner.ok("role.create", json!({"name": "Ekip", "color": "#3366FF", "hoist": true})).await["role"]["id"].as_i64().unwrap();
    assert_eq!(a.event("roles.changed").await["roles"].as_array().unwrap().len(), 4);

    // A private channel: invisible and closed to others.
    owner.ok("channel.join", json!({"name": "#ekip", "private": true})).await;
    assert_eq!(a.err("channel.join", json!({"name": "#ekip"})).await, "forbidden");
    let list = a.ok("channel.list", json!({})).await;
    assert!(!list["channels"].as_array().unwrap().iter().any(|ch| ch["name"] == "#ekip"));

    // Let the role see it, give Ayse the role: she is in.
    owner.ok("channel.perms.set", json!({"name": "#ekip", "kind": "role", "target": ekip, "allow": VIEW | SEND})).await;
    owner.ok("role.assign", json!({"role": ekip, "user": "Ayse", "on": true})).await;
    let j = a.event("channel.joined").await;
    assert_eq!(j["state"]["channel"]["name"], "#ekip");
    assert!(j["state"]["perms"].as_u64().unwrap() & SEND != 0);
    a.ok("msg.send", json!({"target": "#ekip", "text": "merhaba ekip"})).await;
    a.event_where("perms.changed", |e| e["channels"].as_array().unwrap().iter().any(|x| x["name"] == "#ekip")).await;
    // Taking the role away takes the channel away.
    owner.ok("role.assign", json!({"role": ekip, "user": "Ayse", "on": false})).await;
    assert_eq!(a.event_where("channel.left", |e| e["name"] == "#ekip").await["reason"], "access");

    // An announcement channel: everyone reads, only the owner writes.
    owner.ok("channel.join", json!({"name": "#duyuru"})).await;
    owner.ok("channel.perms.set", json!({"name": "#duyuru", "kind": "role", "target": 1, "deny": SEND})).await;
    let st = b.ok("channel.join", json!({"name": "#duyuru"})).await;
    assert_eq!(st["state"]["perms"].as_u64().unwrap() & SEND, 0);
    assert_eq!(b.err("msg.send", json!({"target": "#duyuru", "text": "x"})).await, "forbidden");
    owner.ok("msg.send", json!({"target": "#duyuru", "text": "Yarın bakım var"})).await;
    // Nobody grants what they lack: a channel manager without Ekip rights cannot hand out more.
    assert_eq!(b.err("channel.perms.set", json!({"name": "#duyuru", "kind": "user", "target": 2, "allow": SEND})).await, "forbidden");

    // Categories: channels inherit the category's overrides.
    let cat = owner.ok("category.create", json!({"name": "Bilgi"})).await["id"].as_i64().unwrap();
    assert_eq!(b.event("categories.changed").await["categories"][0]["name"], "Bilgi");
    owner.ok("channel.reorder", json!({"channels": [{"name": "#duyuru", "category": cat, "position": 0}]})).await;
    assert!(b.event("channels.moved").await["channels"].as_array().unwrap().iter().any(|x| x["name"] == "#duyuru" && x["category"] == cat));
    owner.ok("category.perms.set", json!({"id": cat, "kind": "role", "target": 1, "deny": VIEW})).await;
    assert_eq!(b.event_where("channel.left", |e| e["name"] == "#duyuru").await["reason"], "access");
    assert_eq!(b.err("category.create", json!({"name": "x"})).await, "forbidden");

    // Slow mode.
    c.ok("channel.join", json!({"name": "#sohbet2"})).await; // Cem manages it…
    b.ok("channel.join", json!({"name": "#sohbet2"})).await;
    c.ok("channel.update", json!({"name": "#sohbet2", "slowmode": 30})).await;
    b.ok("msg.send", json!({"target": "#sohbet2", "text": "bir"})).await;
    assert_eq!(b.err("msg.send", json!({"target": "#sohbet2", "text": "iki"})).await, "rate_limited");
    c.ok("msg.send", json!({"target": "#sohbet2", "text": "ben yavaşlamam"})).await; // …and is not slowed down
    c.ok("msg.send", json!({"target": "#sohbet2", "text": "hâlâ"})).await;

    // Hierarchy: a moderator cannot touch roles above or give roles at all.
    let a_id = magnupd::db::user_by_name(&s.app.db.lock().unwrap(), "Ayse").unwrap().unwrap().id;
    give(&s.app, a_id, "moderator");
    let admin_role = magnupd::perms::role_by_builtin(&s.app.db.lock().unwrap(), "admin").unwrap().unwrap().id;
    assert_eq!(a.err("role.update", json!({"id": admin_role, "name": "Benim"})).await, "forbidden");
    assert_eq!(a.err("role.assign", json!({"role": ekip, "user": "Cem"})).await, "forbidden");
    // But moderates channels she does not manage.
    a.ok("channel.join", json!({"name": "#sohbet2"})).await;
    a.ok("channel.mute", json!({"name": "#sohbet2", "user": "Burak", "minutes": 5})).await;

    // Reorder: everything except @herkes, highest first.
    let mod_role = magnupd::perms::role_by_builtin(&s.app.db.lock().unwrap(), "moderator").unwrap().unwrap().id;
    assert_eq!(owner.err("role.reorder", json!({"ids": [admin_role, mod_role]})).await, "bad_request");
    owner.ok("role.reorder", json!({"ids": [admin_role, ekip, mod_role]})).await;

    // Audit log: moderators and up read it.
    let log = owner.ok("audit.list", json!({})).await;
    let actions: Vec<&str> = log["entries"].as_array().unwrap().iter().map(|e| e["action"].as_str().unwrap()).collect();
    for x in ["role.create", "role.give", "role.take", "perms.set", "category.create", "channel.update", "mute"] {
        assert!(actions.contains(&x), "{x} missing from {actions:?}");
    }
    assert_eq!(b.err("audit.list", json!({})).await, "forbidden");
    let filtered = a.ok("audit.list", json!({"action": "role."})).await;
    assert!(filtered["entries"].as_array().unwrap().iter().all(|e| e["action"].as_str().unwrap().starts_with("role.")));

    // Deleting a role.
    owner.ok("role.delete", json!({"id": ekip})).await;
    assert_eq!(owner.err("role.delete", json!({"id": 1})).await, "bad_request");
}

#[tokio::test]
async fn reports_rules_and_verification() {
    let s = start("invite").await;
    let mut owner = s.user("Patron").await;
    let mut a = s.user("Ayse").await;
    let mut b = s.user("Burak").await;
    owner.ok("channel.join", json!({"name": "#genel2"})).await;
    a.ok("channel.join", json!({"name": "#genel2"})).await;
    b.ok("channel.join", json!({"name": "#genel2"})).await;

    // A report reaches people who review reports, not others.
    let sent = b.ok("msg.send", json!({"target": "#genel2", "text": "reklam reklam"})).await;
    let id = sent["message"]["id"].as_i64().unwrap();
    assert_eq!(a.err("report.create", json!({"message": id, "reason": "nope"})).await, "bad_request");
    a.ok("report.create", json!({"message": id, "reason": "spam", "note": "sürekli reklam"})).await;
    assert_eq!(owner.event("reports.changed").await["open"], 1);
    assert_eq!(a.err("report.list", json!({})).await, "forbidden");
    let list = owner.ok("report.list", json!({})).await;
    let r = &list["reports"][0];
    assert_eq!(r["reporter"], "Ayse");
    assert_eq!(r["user"], "Burak");
    assert_eq!(r["excerpt"], "reklam reklam");
    assert_eq!(r["channel"], "#genel2");
    let rid = r["id"].as_i64().unwrap();
    owner.ok("report.resolve", json!({"id": rid, "status": "resolved", "outcome": "uyarıldı"})).await;
    assert_eq!(owner.ok("report.list", json!({})).await["reports"].as_array().unwrap().len(), 0);
    assert_eq!(a.err("report.create", json!({"user": "Ayse", "reason": "spam"})).await, "bad_request");

    // Rules and a waiting time for newcomers; people with roles are exempt.
    assert_eq!(a.err("server.safety", json!({"verification": "rules"})).await, "forbidden");
    owner.ok("server.safety", json!({"verification": "both", "verify_minutes": 30, "rules": "1. Saygılı ol."})).await;
    let st = a.event("safety.changed").await;
    assert_eq!(st["rules"], "1. Saygılı ol.");
    assert_eq!(a.err("msg.send", json!({"target": "#genel2", "text": "x"})).await, "verification");
    a.ok("server.rules.accept", json!({})).await;
    // Still too new.
    assert_eq!(a.err("msg.send", json!({"target": "#genel2", "text": "x"})).await, "verification");
    s.app.db.lock().unwrap().execute("UPDATE users SET created = created - 3600000 WHERE username = 'Ayse'", []).unwrap();
    a.ok("msg.send", json!({"target": "#genel2", "text": "artık yazabilirim"})).await;
    // A role is enough to skip the wait.
    let b_id = magnupd::db::user_by_name(&s.app.db.lock().unwrap(), "Burak").unwrap().unwrap().id;
    give(&s.app, b_id, "moderator");
    b.ok("msg.send", json!({"target": "#genel2", "text": "moderatörüm"})).await;
    // New rules must be read again.
    owner.ok("server.safety", json!({"rules": "1. Saygılı ol.\n2. Reklam yok."})).await;
    assert_eq!(a.err("msg.send", json!({"target": "#genel2", "text": "x"})).await, "verification");
    let r = a.ok("server.rules", json!({})).await;
    assert!(r["rules_accepted"].is_null());
    let log = owner.ok("audit.list", json!({"action": "server."})).await;
    assert_eq!(log["entries"].as_array().unwrap().len(), 2);
}

fn totp_now(secret: &str) -> String {
    let key = magnupd::totp::unbase32(secret).unwrap();
    format!("{:06}", magnupd::totp::code_at(&key, (magnupd::util::now_ms() / 1000 / 30) as u64))
}

#[tokio::test]
async fn two_step_login_export_and_deletion() {
    let s = start("invite").await;
    let mut owner = s.user("Patron").await;
    let mut a = s.user("Ayse").await;
    let mut b = s.user("Burak").await;

    // Two-step login: set up, prove with a code, get recovery codes.
    let setup = a.ok("account.2fa.setup", json!({})).await;
    let secret = setup["secret"].as_str().unwrap().to_string();
    assert!(setup["uri"].as_str().unwrap().starts_with("otpauth://totp/"));
    assert_eq!(a.err("account.2fa.enable", json!({"password": "parola123", "code": "000000"})).await, "invalid_code");
    let en = a.ok("account.2fa.enable", json!({"password": "parola123", "code": totp_now(&secret)})).await;
    let recovery: Vec<String> = en["recovery"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect();
    assert_eq!(recovery.len(), 10);
    let mut c = s.client().await;
    assert_eq!(c.err("auth.login", json!({"login": "Ayse", "password": "parola123"})).await, "totp_required");
    assert_eq!(c.err("auth.login", json!({"login": "Ayse", "password": "parola123", "totp": "123456"})).await, "invalid_code");
    c.ok("auth.login", json!({"login": "Ayse", "password": "parola123", "totp": totp_now(&secret)})).await;
    let mut c2 = s.client().await;
    c2.ok("auth.login", json!({"login": "Ayse", "password": "parola123", "totp": recovery[0]})).await;
    let mut c3 = s.client().await;
    assert_eq!(c3.err("auth.login", json!({"login": "Ayse", "password": "parola123", "totp": recovery[0]})).await, "invalid_code");
    assert_eq!(a.ok("account.status", json!({})).await["recovery_left"], 9);

    // The server can require it of admins, once the one asking has it.
    assert_eq!(owner.err("server.safety", json!({"require_2fa_admins": true})).await, "forbidden");
    let os_ = owner.ok("account.2fa.setup", json!({})).await["secret"].as_str().unwrap().to_string();
    owner.ok("account.2fa.enable", json!({"password": "parola123", "code": totp_now(&os_)})).await;
    owner.ok("server.safety", json!({"require_2fa_admins": true})).await;
    let b_id = magnupd::db::user_by_name(&s.app.db.lock().unwrap(), "Burak").unwrap().unwrap().id;
    give(&s.app, b_id, "admin");
    assert_eq!(b.err("role.create", json!({"name": "x"})).await, "forbidden");
    let a_id = magnupd::db::user_by_name(&s.app.db.lock().unwrap(), "Ayse").unwrap().unwrap().id;
    give(&s.app, a_id, "admin");
    a.ok("role.create", json!({"name": "Ayşe'nin rolü"})).await;
    owner.ok("server.safety", json!({"require_2fa_admins": false})).await;

    // Download my data.
    owner.ok("channel.join", json!({"name": "#genel3"})).await;
    b.ok("channel.join", json!({"name": "#genel3"})).await;
    b.ok("msg.send", json!({"target": "#genel3", "text": "kanalda bir mesaj"})).await;
    b.ok("msg.send", json!({"target": "@Patron", "text": "özelden selam"})).await;
    let ex = b.ok("account.export", json!({})).await;
    let url = ex["url"].as_str().unwrap();
    let bytes = reqwest::get(url).await.unwrap().bytes().await.unwrap();
    assert_eq!(&bytes[..2], b"PK");
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("profil.json") && text.contains("ozel-mesajlar/Patron.json"));
    assert_eq!(b.err("account.export", json!({})).await, "rate_limited");

    // Delete my account: wrong password, then scheduled; logging in cancels it.
    assert_eq!(b.err("account.delete", json!({"password": "yanlis"})).await, "unauthorized");
    let st = b.ok("account.delete", json!({"password": "parola123"})).await;
    assert!(st["delete_at"].as_i64().unwrap() > magnupd::util::now_ms());
    let mut again = s.client().await;
    let r = again.ok("auth.login", json!({"login": "Burak", "password": "parola123"})).await;
    assert_eq!(r["deletion_cancelled"], true);
    // Scheduled again and the seven days pass: Burak becomes "Silinmiş kullanıcı".
    b.ok("account.delete", json!({"password": "parola123"})).await;
    s.app.db.lock().unwrap().execute("UPDATE users SET delete_at = 1 WHERE id = ?1", [b_id]).unwrap();
    magnupd::api::run_due(&s.app);
    let h = owner.ok("msg.history", json!({"target": "#genel3"})).await;
    let last = h["messages"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(last["text"], "kanalda bir mesaj");
    assert_eq!(last["from"], format!("silinmis-{b_id}"));
    let mut gone = s.client().await;
    assert_eq!(gone.err("auth.login", json!({"login": "Burak", "password": "parola123"})).await, "unauthorized");
    assert!(magnupd::db::user_by_name(&s.app.db.lock().unwrap(), "Burak").unwrap().is_none());
    // The only owner cannot leave.
    assert_eq!(owner.err("account.delete", json!({"password": "parola123"})).await, "bad_request");
}

#[tokio::test]
async fn voice_polls_forwards_forums_and_later() {
    let s = start("invite").await;
    let mut owner = s.user("Patron").await;
    let mut a = s.user("Ayse").await;
    owner.ok("channel.join", json!({"name": "#genel4"})).await;
    a.ok("channel.join", json!({"name": "#genel4"})).await;
    let http = reqwest::Client::new();

    // A voice message: one audio file plus its length and shape.
    let up: Value = http
        .post(format!("{}/api/upload", s.base))
        .bearer_auth(&a.token)
        .header("content-type", "audio/ogg")
        .header("x-filename", "ses.ogg")
        .body(vec![0u8; 2000])
        .send().await.unwrap().json().await.unwrap();
    let att = up["attachment"]["id"].as_str().unwrap().to_string();
    let r = a.ok("msg.send", json!({"target": "#genel4", "text": "", "attachments": [att], "voice": {"duration": 4200, "waveform": [10, 200, 300]}})).await;
    assert_eq!(r["message"]["extra"]["voice"]["duration"], 4200);
    assert_eq!(r["message"]["extra"]["voice"]["waveform"], json!([10, 200, 255]));
    assert_eq!(a.err("msg.send", json!({"target": "#genel4", "text": "x", "voice": {"duration": 10}})).await, "bad_request");

    // A poll: vote, change the vote, see counts and voters.
    let r = owner.ok("msg.send", json!({"target": "#genel4", "text": "", "poll": {"question": "Cuma mı cumartesi mi?", "options": ["Cuma", "Cumartesi"], "hours": 2}})).await;
    let pid = r["message"]["id"].as_i64().unwrap();
    assert_eq!(r["message"]["poll"]["options"][0]["votes"], 0);
    assert_eq!(a.err("msg.vote", json!({"id": pid, "options": [0, 1]})).await, "bad_request");
    a.ok("msg.vote", json!({"id": pid, "options": [1]})).await;
    let u = owner.event_where("poll.updated", |e| e["id"] == pid).await;
    assert_eq!(u["poll"]["options"][1]["votes"], 1);
    assert_eq!(u["poll"]["options"][1]["who"], json!(["Ayse"]));
    let mine = a.ok("msg.vote", json!({"id": pid, "options": [0]})).await;
    assert_eq!(mine["poll"]["mine"], json!([0]));
    assert_eq!(mine["poll"]["options"][1]["votes"], 0);
    s.app.db.lock().unwrap().execute("UPDATE messages SET extra = json_set(extra, '$.poll.ends', 1) WHERE id = ?1", [pid]).unwrap();
    assert_eq!(a.err("msg.vote", json!({"id": pid, "options": [1]})).await, "forbidden");

    // Forward the poll question into a private conversation.
    let f = a.ok("msg.send", json!({"target": "@Patron", "text": "baksana", "forward": pid})).await;
    assert_eq!(f["message"]["extra"]["forward"]["from"], "Patron");
    assert_eq!(f["message"]["extra"]["forward"]["channel"], "#genel4");

    // Forum: posts need a title; tags come from the channel; replies go in the post's thread.
    owner.ok("channel.join", json!({"name": "#destek", "kind": "forum"})).await;
    owner.ok("channel.update", json!({"name": "#destek", "tags": ["Soru", "Hata"]})).await;
    a.ok("channel.join", json!({"name": "#destek"})).await;
    assert_eq!(a.err("msg.send", json!({"target": "#destek", "text": "başlıksız"})).await, "bad_request");
    let post = a.ok("msg.send", json!({"target": "#destek", "text": "Giriş yapamıyorum", "title": "Giriş sorunu", "tags": ["Hata", "Yok"]})).await;
    assert_eq!(post["message"]["extra"]["title"], "Giriş sorunu");
    assert_eq!(post["message"]["extra"]["tags"], json!(["Hata"]));
    let root = post["message"]["id"].as_i64().unwrap();
    owner.ok("msg.send", json!({"target": "#destek", "text": "Parolanı sıfırla", "thread": root})).await;

    // Scheduled message: listed, then sent by the minute job.
    let at = magnupd::util::now_ms() + 120_000;
    assert_eq!(a.err("msg.schedule", json!({"target": "#genel4", "text": "x", "at": 5})).await, "bad_request");
    let l = a.ok("msg.schedule", json!({"target": "#genel4", "text": "Günaydın!", "at": at})).await;
    let sid = l["scheduled"][0]["id"].as_i64().unwrap();
    s.app.db.lock().unwrap().execute("UPDATE scheduled SET at = 1 WHERE id = ?1", [sid]).unwrap();
    magnupd::api::run_due(&s.app);
    let n = owner.event_where("message.new", |e| e["message"]["text"] == "Günaydın!").await;
    assert_eq!(n["message"]["from"], "Ayse");
    assert_eq!(a.ok("msg.scheduled", json!({})).await["scheduled"].as_array().unwrap().len(), 0);

    // Remind me: a private message from the server's own account.
    a.ok("msg.remind", json!({"id": root, "at": at, "note": "bak"})).await;
    s.app.db.lock().unwrap().execute("UPDATE reminders SET at = 1", []).unwrap();
    magnupd::api::run_due(&s.app);
    let rem = a.event_where("message.new", |e| e["message"]["text"].as_str().unwrap_or("").starts_with("⏰")).await;
    assert!(rem["message"]["text"].as_str().unwrap().contains("Giriş yapamıyorum"));
    assert_eq!(rem["message"]["from"], "Magnup");
}

/// Records what reaches a fake UnifiedPush distributor / push gateway.
async fn fake_push() -> (String, Arc<std::sync::Mutex<Vec<(String, String)>>>) {
    use axum::{extract::State, http::Uri, routing::post};
    type Hits = Arc<std::sync::Mutex<Vec<(String, String)>>>;
    let hits: Hits = Default::default();
    async fn hit(State(h): State<Hits>, uri: Uri, headers: axum::http::HeaderMap, body: axum::body::Bytes) -> axum::http::StatusCode {
        let gone = uri.path().ends_with("/gone");
        let body = match headers.get("content-encoding") {
            Some(e) => format!("{}:{}", e.to_str().unwrap(), body.len()),
            None => String::from_utf8_lossy(&body).into_owned(),
        };
        h.lock().unwrap().push((uri.path().to_string(), body));
        if gone { axum::http::StatusCode::GONE } else { axum::http::StatusCode::OK }
    }
    let r = axum::Router::new().route("/{*p}", post(hit)).with_state(hits.clone());
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, r).await.unwrap() });
    (format!("http://{addr}"), hits)
}

async fn wait_hits(h: &Arc<std::sync::Mutex<Vec<(String, String)>>>, n: usize) {
    for _ in 0..100 {
        if h.lock().unwrap().len() >= n {
            return;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    panic!("expected {n} push hits, got {:?}", h.lock().unwrap());
}

#[tokio::test]
async fn phone_notifications_without_content() {
    // Local push targets need the development switch.
    let s = community_start(|c| {
        c.registration = "invite".into();
        c.bots.allow_private_hosts = true;
    })
    .await;
    let (fake, hits) = fake_push().await;
    let mut st = s.app.settings();
    st.push_gateway = fake.clone();
    s.app.save_settings(st).unwrap();
    let mut deniz = s.user("Deniz").await;
    let mut ece = s.user("Ece").await;
    deniz.ok("channel.join", json!({"name": "#p"})).await;
    ece.ok("channel.join", json!({"name": "#p"})).await;

    // Checks: only https (or a local test address) for UnifiedPush, known kinds.
    assert_eq!(ece.err("push.register", json!({"kind": "unifiedpush", "target": "http://kotu.example/x"})).await, "bad_request");
    assert_eq!(ece.err("push.register", json!({"kind": "apns", "target": "x"})).await, "bad_request");
    let up = ece.ok("push.register", json!({"kind": "unifiedpush", "target": format!("{fake}/up/ece"), "device": "Pixel"})).await;
    let (dev, key) = (up["device"].as_i64().unwrap(), up["key"].as_str().unwrap().to_string());
    let tok = ece.token.clone();
    drop(ece); // the phone goes to sleep: no connection
    tokio::time::sleep(Duration::from_millis(200)).await;

    // A channel message that does not concern Ece: nothing.
    deniz.ok("msg.send", json!({"target": "#p", "text": "herkese selam"})).await;
    // A private message: one wake-up, and the body says nothing.
    deniz.ok("msg.send", json!({"target": "@Ece", "text": "gizli plan: cuma 21:00"})).await;
    wait_hits(&hits, 1).await;
    let (path, body) = hits.lock().unwrap()[0].clone();
    assert_eq!(path, "/up/ece");
    assert!(!body.contains("gizli") && !body.contains("Deniz"), "{body}");
    // A mention soon after: queued, but no second wake-up within the gap.
    deniz.ok("msg.send", json!({"target": "#p", "text": "@Ece bakar mısın"})).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(hits.lock().unwrap().len(), 1);

    // The phone wakes and fetches what is waiting, with its own key.
    let http = reqwest::Client::new();
    let url = format!("{}/api/push/pending", s.base);
    let r = http.post(&url).header("authorization", format!("Push {dev}.yanlis")).send().await.unwrap();
    assert_eq!(r.status(), 401);
    let r: Value = http.post(&url).header("authorization", format!("Push {dev}.{key}")).send().await.unwrap().json().await.unwrap();
    let items = r["items"].as_array().unwrap();
    assert_eq!(items.len(), 2, "{r}");
    assert_eq!(items[0]["target"], "@Deniz");
    assert_eq!(items[0]["dm"], true);
    assert_eq!(items[0]["text"], "gizli plan: cuma 21:00");
    assert_eq!(items[1]["target"], "#p");
    let r: Value = http.post(&url).header("authorization", format!("Push {dev}.{key}")).send().await.unwrap().json().await.unwrap();
    assert_eq!(r["items"], json!([]), "fetched once");

    // While connected, no wake-ups: the app sees the message itself.
    let mut ece = s.resume(&tok).await;
    s.app.db.lock().unwrap().execute("UPDATE push_devices SET last_push = 0", []).unwrap();
    deniz.ok("msg.send", json!({"target": "@Ece", "text": "orada mısın"})).await;
    ece.event("message.new").await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(hits.lock().unwrap().len(), 1);

    // FCM goes through the gateway with just the token; a gone address is forgotten.
    ece.ok("push.register", json!({"kind": "fcm", "target": "fcm-token-123"})).await;
    let n: i64 = s.app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM push_devices", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1, "one address per session");
    drop(ece);
    tokio::time::sleep(Duration::from_millis(200)).await;
    deniz.ok("msg.send", json!({"target": "@Ece", "text": "x"})).await;
    wait_hits(&hits, 2).await;
    let (path, body) = hits.lock().unwrap()[1].clone();
    assert_eq!(path, "/v1/wake");
    assert_eq!(serde_json::from_str::<Value>(&body).unwrap(), json!({"token": "fcm-token-123"}));

    // With Web Push keys the body is encrypted (RFC 8291); a gone address is forgotten.
    let mut ece = s.resume(&tok).await;
    let ua = p256::SecretKey::random(&mut p256::elliptic_curve::rand_core::OsRng);
    use base64::Engine;
    use p256::elliptic_curve::sec1::ToEncodedPoint;
    let b64 = |b: &[u8]| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b);
    let keys = json!({"kind": "unifiedpush", "target": format!("{fake}/gone"),
        "p256dh": b64(ua.public_key().to_encoded_point(false).as_bytes()), "auth": b64(&[3u8; 16])});
    ece.ok("push.register", keys).await;
    drop(ece);
    tokio::time::sleep(Duration::from_millis(200)).await;
    deniz.ok("msg.send", json!({"target": "@Ece", "text": "y"})).await;
    wait_hits(&hits, 3).await;
    // salt 16 + rs 4 + idlen 1 + key 65 + ("magnup" + delimiter + 16-byte tag)
    assert_eq!(hits.lock().unwrap()[2].1, "aes128gcm:109");
    tokio::time::sleep(Duration::from_millis(100)).await;
    magnupd::api::push::forget_gone(&s.app.db.lock().unwrap());
    let n: i64 = s.app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM push_devices", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 0, "410 Gone forgets the address");
}

/// 4.2 (karar 0058): the Windows app registers a WNS channel; its wake-ups go to the
/// gateway as `kind: "wns"` with the account's language and the server's address, and
/// nothing is queued for it (it never fetches).
#[tokio::test]
async fn windows_wakeups_go_to_the_gateway_as_wns() {
    let s = start("invite").await;
    let (fake, hits) = fake_push().await;
    let mut st = s.app.settings();
    st.push_gateway = fake.clone();
    s.app.save_settings(st).unwrap();
    let mut deniz = s.user("Deniz").await;
    let mut ece = s.user("Ece").await;
    ece.ok("account.update", json!({"locale": "en"})).await;
    for bad in ["https://evil.example/w/?token=x", "http://db5p.notify.windows.com/w/", "https://127.0.0.1/w/"] {
        assert_eq!(ece.err("push.register", json!({"kind": "wns", "target": bad})).await, "bad_request", "{bad}");
    }
    let ch = "https://wns2-db5p.notify.windows.com/w/?token=AwYAAAB";
    let r = ece.ok("push.register", json!({"kind": "wns", "target": ch, "device": "Windows", "call_key": "AQIDBAUGBwgJCgsMDQ4PEBESExQVFhcYGRobHB0eHyA"})).await;
    assert_eq!(r["call_mac"], true);
    drop(ece);
    tokio::time::sleep(Duration::from_millis(200)).await;
    deniz.ok("msg.send", json!({"target": "@Ece", "text": "gizli plan"})).await;
    wait_hits(&hits, 1).await;
    let (path, body) = hits.lock().unwrap()[0].clone();
    assert_eq!(path, "/v1/wake");
    let v: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["token"], ch);
    assert_eq!(v["kind"], "wns");
    assert_eq!(v["lang"], "en");
    assert!(v["server"].as_str().unwrap().starts_with("http"));
    assert!(!body.contains("gizli") && !body.contains("Deniz"), "{body}");
    let queued: i64 = s.app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM push_pending", [], |r| r.get(0)).unwrap();
    assert_eq!(queued, 0, "nothing waits for a Windows app");
}

#[tokio::test]
async fn nudges_and_animations_in_private() {
    let s = start("invite").await;
    let mut deniz = s.user("Deniz").await;
    let mut ece = s.user("Ece").await;

    let r = deniz.ok("fun.send", json!({"target": "@Ece", "kind": "nudge"})).await;
    assert_eq!(r["delivered"], true);
    let e = ece.event("fun").await;
    assert_eq!(e, json!({"target": "@Deniz", "from": "Deniz", "kind": "nudge"}));

    tokio::time::sleep(Duration::from_millis(1100)).await;
    deniz.ok("fun.send", json!({"target": "@Ece", "kind": "wink", "name": "balloon"})).await;
    let e = ece.event("fun").await;
    assert_eq!(e["name"], "balloon");

    assert_eq!(deniz.err("fun.send", json!({"target": "@Ece", "kind": "wink", "name": "bomba"})).await, "bad_request");
    assert_eq!(deniz.err("fun.send", json!({"target": "#genel", "kind": "nudge"})).await, "bad_request");
    assert_eq!(deniz.err("fun.send", json!({"target": "@Deniz", "kind": "nudge"})).await, "bad_request");

    // Nothing is stored: with Ece offline it simply does not arrive.
    drop(ece);
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let r = deniz.ok("fun.send", json!({"target": "@Ece", "kind": "nudge"})).await;
    assert_eq!(r["delivered"], false);
}

#[tokio::test]
async fn channels_are_renamed_and_deleted_without_a_trace() {
    let s = start("invite").await;
    let mut deniz = s.user("Deniz").await; // first user: owner
    let mut ece = s.user("Ece").await;
    deniz.ok("channel.join", json!({"name": "#silinecek"})).await;
    ece.ok("channel.join", json!({"name": "#silinecek"})).await;

    // Content of every kind: text, a file, a reaction, a poll, a pin, a thread reply,
    // a reminder, a report, a scheduled message, a deleted message (its text goes to the audit log).
    let http = reqwest::Client::new();
    let up: Value = http
        .post(format!("{}/api/upload", s.base))
        .bearer_auth(&ece.token)
        .header("content-type", "text/plain")
        .header("x-filename", "gizli.txt")
        .body("dosya içeriği")
        .send().await.unwrap().json().await.unwrap();
    let att = up["attachment"]["id"].as_str().unwrap().to_string();
    let m1 = ece.ok("msg.send", json!({"target": "#silinecek", "text": "zebercetgizli plan", "attachments": [att]})).await["message"]["id"].as_i64().unwrap();
    deniz.ok("msg.react", json!({"id": m1, "emoji": "👍"})).await;
    let poll = deniz.ok("msg.send", json!({"target": "#silinecek", "text": "anket", "poll": {"question": "Ne zaman?", "options": ["Cuma", "Cumartesi"]}})).await["message"]["id"].as_i64().unwrap();
    ece.ok("msg.vote", json!({"id": poll, "options": [0]})).await;
    deniz.ok("msg.pin", json!({"id": m1, "on": true})).await;
    deniz.ok("msg.send", json!({"target": "#silinecek", "text": "dizide zebercetgizli", "thread": m1})).await;
    ece.ok("msg.remind", json!({"id": m1, "at": magnupd::util::now_ms() + 3_600_000})).await;
    ece.ok("report.create", json!({"message": poll, "reason": "spam"})).await;
    ece.ok("msg.schedule", json!({"target": "#silinecek", "text": "zebercetgizli yarın", "at": magnupd::util::now_ms() + 3_600_000})).await;
    let m2 = ece.ok("msg.send", json!({"target": "#silinecek", "text": "silinen zebercetgizli"})).await["message"]["id"].as_i64().unwrap();
    deniz.ok("msg.delete", json!({"id": m2})).await;
    ece.ok("read.mark", json!({"target": "#silinecek", "id": m1})).await;

    // Rename: members are told, history and the scheduled message move with it.
    assert_eq!(ece.err("channel.update", json!({"name": "#silinecek", "rename": "#yeni"})).await, "forbidden");
    assert_eq!(deniz.err("channel.update", json!({"name": "#silinecek", "rename": "kötü ad!"})).await, "bad_request");
    deniz.ok("channel.join", json!({"name": "#dolu"})).await;
    assert_eq!(deniz.err("channel.update", json!({"name": "#silinecek", "rename": "#DOLU"})).await, "conflict");
    let r = deniz.ok("channel.update", json!({"name": "#silinecek", "rename": "kapanacak", "topic": "son günler"})).await;
    assert_eq!(r["channel"], "#kapanacak");
    let e = ece.event("channel.renamed").await;
    assert_eq!(e["old"], "#silinecek");
    assert_eq!(e["name"], "#kapanacak");
    let h = ece.ok("msg.history", json!({"target": "#kapanacak", "limit": 50})).await;
    assert!(h["messages"].as_array().unwrap().iter().any(|m| m["id"] == m1));
    assert_eq!(ece.ok("msg.scheduled", json!({})).await["scheduled"][0]["target"], "#kapanacak");

    // Delete: nothing of it is left anywhere.
    let files_before = std::fs::read_dir(s.app.files_dir()).unwrap().count();
    assert_eq!(ece.err("channel.delete", json!({"name": "#kapanacak"})).await, "forbidden");
    deniz.ok("channel.delete", json!({"name": "#kapanacak"})).await;
    let e = ece.event("channel.left").await;
    assert_eq!(e["reason"], "deleted");
    assert!(std::fs::read_dir(s.app.files_dir()).unwrap().count() < files_before, "the file is gone from disk");
    {
        let c = s.app.db.lock().unwrap();
        let n = |sql: &str| -> i64 { c.query_row(sql, [], |r| r.get(0)).unwrap() };
        assert_eq!(n("SELECT COUNT(*) FROM messages WHERE text LIKE '%zebercetgizli%' OR text = 'anket'"), 0);
        assert_eq!(n("SELECT COUNT(*) FROM msg_fts WHERE msg_fts MATCH 'zebercetgizli'"), 0, "search index");
        assert_eq!(n("SELECT COUNT(*) FROM attachments"), 0);
        assert_eq!(n("SELECT COUNT(*) FROM reactions"), 0);
        assert_eq!(n("SELECT COUNT(*) FROM poll_votes"), 0);
        assert_eq!(n("SELECT COUNT(*) FROM reminders"), 0);
        assert_eq!(n("SELECT COUNT(*) FROM reports"), 0);
        assert_eq!(n("SELECT COUNT(*) FROM scheduled"), 0);
        assert_eq!(n("SELECT COUNT(*) FROM reads WHERE conv LIKE 'c:%' AND conv NOT IN (SELECT 'c:' || id FROM channels)"), 0);
        assert_eq!(n("SELECT COUNT(*) FROM audit WHERE data LIKE '%zebercetgizli%'"), 0, "deleted message text in the audit log");
        // The single trace: who deleted which channel.
        let left: Vec<(String, String)> = c
            .prepare("SELECT action, IFNULL(target, '') FROM audit WHERE lower(target) IN ('#silinecek', '#kapanacak')")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(left, vec![("channel.delete".to_string(), "#kapanacak".to_string())]);
    }
    assert_eq!(ece.ok("msg.search", json!({"query": "zebercetgizli"})).await["messages"], json!([]));
    // The name can be used again, empty.
    deniz.ok("channel.join", json!({"name": "#kapanacak"})).await;
    let h = deniz.ok("msg.history", json!({"target": "#kapanacak", "limit": 50})).await;
    assert_eq!(h["messages"], json!([]));
}

#[tokio::test]
async fn servers_without_email_checks_and_default_channels() {
    let s = start("open").await;
    let mut deniz = s.user("Deniz").await;

    // Someone signs up while checks are still on and never enters the code.
    let mut eski = s.client().await;
    let r = eski.ok("auth.register", json!({"username": "Bekleyen", "email": "b@test.dev", "password": "parola123"})).await;
    assert_eq!(r["pending"], true);
    assert_eq!(eski.err("auth.login", json!({"login": "Bekleyen", "password": "parola123"})).await, "unverified");

    let mut st = s.app.settings();
    st.email_verify = false;
    st.default_channels = vec!["#genel".into(), "#yardim".into()];
    s.app.save_settings(st).unwrap();

    // A new account is signed in at once and lands in both default channels.
    let mut yeni = s.client().await;
    let r = yeni.ok("auth.register", json!({"username": "Yeni", "email": "yeni@test.dev", "password": "parola123", "device": "test"})).await;
    assert!(r["token"].as_str().is_some_and(|t| !t.is_empty()), "{r}");
    assert!(r.get("pending").is_none());
    let ready = yeni.event("ready").await;
    let names: Vec<&str> = ready["channels"].as_array().unwrap().iter().filter_map(|c| c["channel"]["name"].as_str()).collect();
    assert!(names.contains(&"#genel") && names.contains(&"#yardim"), "{names:?}");
    let j = deniz.event("member.joined").await;
    assert_eq!(j["member"]["user"], "Yeni");
    assert!(s.app.mailer().last_code("yeni@test.dev").is_none(), "no code should be mailed");

    // The one who was left waiting can now log in, and is welcomed too.
    let mut eski = s.client().await;
    let r = eski.ok("auth.login", json!({"login": "Bekleyen", "password": "parola123", "device": "test"})).await;
    assert!(r["token"].is_string());
    let ready = eski.event("ready").await;
    assert!(ready["channels"].as_array().unwrap().iter().any(|c| c["channel"]["name"] == "#yardim"));
}

#[tokio::test]
async fn channels_for_everyone_and_who_may_write() {
    let s = start("open").await;
    let mut owner = s.user("Patron").await;
    let mut ayse = s.user("Ayse").await;
    let mut cem = s.user("Cem").await;

    // A read-only announcements channel with everyone in it at once.
    let r = owner.ok("channel.join", json!({"name": "#duyuru", "add_everyone": true, "write": "managers"})).await;
    assert_eq!(r["state"]["write"]["mode"], "managers");
    let j = ayse.event("channel.joined").await;
    assert_eq!(j["state"]["channel"]["name"], "#duyuru");
    assert_eq!(j["state"]["write"]["mode"], "managers");
    cem.event("channel.joined").await;
    assert_eq!(ayse.err("msg.send", json!({"target": "#duyuru", "text": "selam"})).await, "forbidden");
    owner.ok("msg.send", json!({"target": "#duyuru", "text": "Hoş geldiniz"})).await;
    // Reactions still work in a read-only channel.
    let id = ayse.event("message.new").await["message"]["id"].as_i64().unwrap();
    ayse.ok("msg.react", json!({"id": id, "emoji": "👍"})).await;

    // A channel manager writes even when it is read-only for everyone.
    owner.ok("channel.role", json!({"name": "#duyuru", "user": "Cem", "role": "manager"})).await;
    cem.ok("msg.send", json!({"target": "#duyuru", "text": "ben de"})).await;

    // Only a chosen role writes.
    let ekip = owner.ok("role.create", json!({"name": "Ekip"})).await["role"]["id"].as_i64().unwrap();
    owner.ok("role.assign", json!({"role": ekip, "user": "Ayse", "on": true})).await;
    assert_eq!(owner.err("channel.update", json!({"name": "#duyuru", "write": "roles", "write_roles": []})).await, "bad_request");
    owner.ok("channel.update", json!({"name": "#duyuru", "write": "roles", "write_roles": [ekip]})).await;
    let w = ayse.event("channel.write").await;
    assert_eq!(w["write"]["mode"], "roles");
    assert_eq!(w["write"]["roles"], json!([ekip]));
    ayse.ok("msg.send", json!({"target": "#duyuru", "text": "ekip yazıyor"})).await;

    // Open to everyone again; the override keeps nothing else.
    owner.ok("channel.update", json!({"name": "#duyuru", "write": "everyone"})).await;
    let r = owner.ok("channel.perms", json!({"name": "#duyuru"})).await;
    assert!(r["overrides"].as_array().unwrap().is_empty(), "{r}");

    // Since 4.2 a public channel is in the list of everyone online even without "add
    // everyone"; a private one has only its creator.
    owner.ok("channel.join", json!({"name": "#acik-oda"})).await;
    let st = owner.ok("channel.join", json!({"name": "#acik-oda"})).await;
    assert_eq!(st["state"]["members"].as_array().unwrap().len(), 3);
    owner.ok("channel.join", json!({"name": "#ozel-oda", "private": true})).await;
    let st = owner.ok("channel.join", json!({"name": "#ozel-oda"})).await;
    assert_eq!(st["state"]["members"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn inbox_collects_mentions_replies_and_private_messages() {
    let s = start("open").await;
    let mut ayse = s.user("Ayse").await;
    let mut cem = s.user("Cem").await;
    ayse.ok("channel.join", json!({"name": "#genel"})).await;
    cem.ok("channel.join", json!({"name": "#genel"})).await;

    // Something Cem wrote, then Ayşe answers it, names him, and writes to him privately.
    let mine = cem.ok("msg.send", json!({"target": "#genel", "text": "kim gelir?"})).await["message"]["id"].as_i64().unwrap();
    ayse.ok("msg.send", json!({"target": "#genel", "text": "ben", "reply_to": mine})).await;
    assert!(cem.event("inbox.new").await["id"].is_i64());
    ayse.ok("msg.send", json!({"target": "#genel", "text": "@cem bakar mısın"})).await;
    cem.event("inbox.new").await;
    ayse.ok("msg.send", json!({"target": "#genel", "text": "herkese selam"})).await; // not for the inbox
    ayse.ok("msg.send", json!({"target": "@Cem", "text": "özelden"})).await;
    cem.event("inbox.new").await;

    let r = cem.ok("inbox.list", json!({})).await;
    let kinds: Vec<&str> = r["items"].as_array().unwrap().iter().map(|i| i["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["dm", "mention", "reply"], "{r}");
    assert_eq!(r["unread"], 3);
    assert_eq!(r["items"][0]["read"], false);

    // An older app marks the activity read when the inbox opens; since 3.2 the private
    // conversation stays unread until it is read itself (karar 0052 §A).
    assert_eq!(cem.ok("inbox.read", json!({})).await["unread"], 1);
    let r = cem.ok("inbox.list", json!({"limit": 2})).await;
    assert_eq!(r["items"][0]["read"], false);
    assert_eq!(r["items"][1]["read"], true);
    assert_eq!(r["more"], true);
    // Ayşe's own inbox does not hold her own messages.
    assert!(ayse.ok("inbox.list", json!({})).await["items"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn events_with_answers_and_a_reminder() {
    let s = start("open").await;
    let mut ayse = s.user("Ayse").await;
    let mut cem = s.user("Cem").await;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;

    assert_eq!(ayse.err("event.create", json!({"title": "Geçmiş", "starts": now - 3_600_000})).await, "bad_request");
    let r = ayse.ok("event.create", json!({"title": "Oyun gecesi", "about": "Okey turnuvası", "starts": now + 10 * 60_000, "place": "#sesli-sohbet"})).await;
    let id = r["event"]["id"].as_i64().unwrap();
    assert_eq!(r["event"]["going"], json!(["Ayse"]));
    let e = cem.event("event.changed").await;
    assert_eq!(e["event"]["title"], "Oyun gecesi");
    assert!(e["event"]["me"].is_null());

    let r = cem.ok("event.rsvp", json!({"id": id, "answer": "maybe"})).await;
    cem.event("event.changed").await;
    assert_eq!(r["event"]["maybe"], json!(["Cem"]));
    assert_eq!(r["event"]["me"], "maybe");
    // Someone else's event: only its author (or an events manager) changes it.
    assert_eq!(cem.err("event.cancel", json!({"id": id})).await, "forbidden");
    let list = cem.ok("event.list", json!({})).await;
    assert_eq!(list["events"].as_array().unwrap().len(), 1);

    // It starts in 10 minutes: both are reminded once.
    magnupd::api::run_due(&s.app);
    assert_eq!(cem.event("event.starting").await["id"], id);
    let n = cem.event("message.new").await;
    assert!(n["message"]["text"].as_str().unwrap().contains("Oyun gecesi"), "{n}");
    magnupd::api::run_due(&s.app);

    ayse.ok("event.cancel", json!({"id": id})).await;
    assert_eq!(cem.event("event.changed").await["event"]["cancelled"], true);
    ayse.ok("event.delete", json!({"id": id})).await;
    assert_eq!(cem.event("event.removed").await["id"], id);
}

#[tokio::test]
async fn radio_stations_set_by_managers() {
    let s = start("open").await;
    let mut owner = s.user("Patron").await;
    let mut ayse = s.user("Ayse").await;
    assert_eq!(ayse.err("radio.set", json!({"stations": []})).await, "forbidden");
    assert_eq!(owner.err("radio.set", json!({"stations": [{"name": "X", "url": "ftp://a"}]})).await, "bad_request");
    let r = owner.ok("radio.set", json!({"stations": [{"name": "Frigbo", "url": "https://example.com/stream.mp3"}]})).await;
    let id = r["stations"][0]["id"].as_str().unwrap().to_string();
    let ch = ayse.event("radio.changed").await;
    assert_eq!(ch["stations"][0]["name"], "Frigbo");
    assert_eq!(ayse.ok("radio.list", json!({})).await["stations"].as_array().unwrap().len(), 1);
    // No now-playing address can be guessed for this stream: an empty answer, no error.
    assert_eq!(ayse.ok("radio.now", json!({"id": id})).await, json!({}));
}

#[tokio::test]
async fn games_tables_moves_results_and_external_referees() {
    let s = start("open").await;
    let mut ayse = s.user("Ayse").await;
    let mut cem = s.user("Cem").await;
    ayse.ok("channel.join", json!({"name": "#oyun"})).await;
    cem.ok("channel.join", json!({"name": "#oyun"})).await;

    let kinds = ayse.ok("game.kinds", json!({})).await;
    assert!(kinds["kinds"].as_array().unwrap().iter().any(|k| k["key"] == "okey"));

    // XOX in a channel: an invitation card, the second person joins, it starts.
    let t = ayse.ok("game.create", json!({"kind": "xox", "place": "#oyun"})).await["table"].clone();
    let id = t["id"].as_i64().unwrap();
    assert_eq!(t["status"], "waiting");
    let card = cem.event("message.edited").await;
    assert_eq!(card["extra"]["game"]["id"], id);
    assert!(cem.ok("game.list", json!({})).await["tables"].as_array().unwrap().iter().any(|x| x["id"] == id));
    let j = cem.ok("game.join", json!({"id": id})).await["table"].clone();
    assert_eq!(j["status"], "playing");
    assert_eq!(j["you"], 1);
    assert_eq!(cem.err("game.move", json!({"id": id, "move": {"cell": 0}})).await, "bad_request"); // not his turn
    for (who, cell) in [(0, 0), (1, 3), (0, 1), (1, 4), (0, 2)] {
        let c = if who == 0 { &mut ayse } else { &mut cem };
        c.ok("game.move", json!({"id": id, "move": {"cell": cell}})).await;
    }
    let end = cem.ok("game.get", json!({"id": id})).await["table"].clone();
    assert_eq!(end["status"], "done");
    assert_eq!(end["outcome"]["winners"], json!([0]));
    let stats = ayse.ok("game.stats", json!({"kind": "xox"})).await;
    assert_eq!(stats["top"][0]["user"], "Ayse");
    assert_eq!(stats["mine"][0]["won"], 1);

    // Okey with computer players: hands stay hidden.
    let t = ayse.ok("game.create", json!({"kind": "okey"})).await["table"].clone();
    let oid = t["id"].as_i64().unwrap();
    let st = ayse.ok("game.start", json!({"id": oid})).await["table"].clone();
    assert_eq!(st["status"], "playing");
    assert_eq!(st["bots"], json!([false, true, true, true]));
    assert_eq!(st["game"]["hand"].as_array().unwrap().len(), 15);
    cem.ok("game.watch", json!({"id": oid})).await;
    let w = cem.ok("game.get", json!({"id": oid})).await["table"].clone();
    assert!(w["game"]["hand"].is_null(), "a spectator sees no hand");
    let tile = st["game"]["hand"][0]["id"].as_u64().unwrap();
    let after = ayse.ok("game.move", json!({"id": oid, "move": {"discard": tile}})).await["table"].clone();
    // The three computer players have moved; it is Ayşe's turn again.
    assert_eq!(after["turn"], 0);
    assert_eq!(after["game"]["phase"], "draw");

    // An external game: a bot registers it and referees.
    let mut bot = s.user("Tombala").await;
    {
        let c = s.app.db.lock().unwrap();
        c.execute("UPDATE users SET kind = 'bot' WHERE username = 'Tombala'", []).unwrap();
    }
    assert_eq!(ayse.err("game.register", json!({"key": "x", "name": "X", "ui": "https://example.com"})).await, "forbidden");
    let reg = bot.ok("game.register", json!({"key": "tombala", "name": "Tombala", "min": 2, "max": 2, "ui": "https://oyun.example.com/tombala"})).await;
    let key = reg["key"].as_str().unwrap().to_string();
    // New external games wait for an admin (karar 0044).
    assert_eq!(reg["approved"], false);
    assert_eq!(ayse.err("game.create", json!({"kind": key, "place": ""})).await, "not_found");
    let r: Value = reqwest::Client::new()
        .post(format!("{}/api/admin/games", s.base))
        .bearer_auth(&ayse.token)
        .json(&json!({"m": "external.approve", "p": {"key": key}}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r["external"][0]["approved"], true);
    let t = ayse.ok("game.create", json!({"kind": key, "place": "@Cem"})).await["table"].clone();
    let eid = t["id"].as_i64().unwrap();
    cem.ok("game.join", json!({"id": eid})).await;
    let started = bot.event("game.started").await;
    assert_eq!(started["seats"], json!(["Ayse", "Cem"]));
    assert_eq!(cem.ok("game.move", json!({"id": eid, "move": {"pick": 7}})).await["forwarded"], true);
    let fwd = bot.event("game.move").await;
    assert_eq!(fwd["seat"], 1);
    assert_eq!(fwd["move"]["pick"], 7);
    bot.ok("game.state", json!({"id": eid, "views": [{"you": "A"}, {"you": "C"}], "spectator": {}, "turn": 0})).await;
    let v = cem.ok("game.get", json!({"id": eid})).await["table"].clone();
    assert_eq!(v["game"]["you"], "C");

    // The game's web page logs in with a ticket and may only use that table.
    let tk = cem.ok("game.ticket", json!({"id": eid})).await;
    assert!(tk["ws"].as_str().unwrap().ends_with("/ws/game"));
    let mut page = s.client_at("/ws/game").await;
    assert_eq!(page.err("auth.login", json!({"username": "Cem", "password": "x"})).await, "forbidden");
    let r = page.ok("auth.game", json!({"ticket": tk["ticket"]})).await;
    assert_eq!(r["table"]["game"]["you"], "C");
    // The bot turns a move down: the player and their page hear why.
    bot.ok("game.reject", json!({"id": eid, "seat": 1, "msg": "Olmaz"})).await;
    assert_eq!(page.event("game.rejected").await["msg"], "Olmaz");
    assert_eq!(cem.event("game.rejected").await["msg"], "Olmaz");
    assert_eq!(ayse.err("game.reject", json!({"id": eid, "seat": 1})).await, "forbidden");
    // A second external table: resigning ends it at once, the bot hears of it.
    let e2 = ayse.ok("game.create", json!({"kind": key, "place": ""})).await["table"]["id"].as_i64().unwrap();
    cem.ok("game.join", json!({"id": e2})).await;
    bot.event("game.started").await;
    let left = cem.ok("game.leave", json!({"id": e2})).await["table"].clone();
    assert_eq!(left["status"], "done");
    assert_eq!(left["outcome"]["winners"], json!([0]));
    let fwd = bot.event("game.move").await;
    assert_eq!((fwd["id"].as_i64(), fwd["move"]["resign"].as_bool()), (Some(e2), Some(true)));
    assert_eq!(page.err("channel.list", json!({})).await, "forbidden");
    assert_eq!(page.err("game.get", json!({"id": id})).await, "forbidden");
    bot.ok("game.state", json!({"id": eid, "views": [{}, {}], "outcome": {"winners": [1], "reason": "Tombala!"}})).await;
    let fin = page.event("game.table").await;
    assert!(fin["table"]["status"] == "done" || page.event("game.table").await["table"]["status"] == "done");
}

#[tokio::test]
async fn irc_avatars_upload_fetch_report_and_limits() {
    let s = start("open").await;
    let http = reqwest::Client::new();
    let png = {
        let img = image::RgbaImage::from_pixel(64, 48, image::Rgba([20, 120, 200, 255]));
        let mut out = Vec::new();
        image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
        out
    };
    // Off by default.
    let r = http.post(format!("{}/api/irc-avatar", s.base)).body(png.clone()).send().await.unwrap();
    assert_eq!(r.status(), 404);
    let mut st = s.app.settings();
    st.irc_avatars = true;
    s.app.save_settings(st).unwrap();
    // No account needed; the same picture gives the same id.
    let r: Value = http.post(format!("{}/api/irc-avatar", s.base)).body(png.clone()).send().await.unwrap().json().await.unwrap();
    let id = r["id"].as_str().unwrap().to_string();
    assert_eq!(id.len(), 32);
    let again: Value = http.post(format!("{}/api/irc-avatar", s.base)).body(png.clone()).send().await.unwrap().json().await.unwrap();
    assert_eq!(again["id"], id);
    let img = http.get(r["url"].as_str().unwrap()).send().await.unwrap();
    assert_eq!(img.headers()["content-type"], "image/png");
    let decoded = image::load_from_memory(&img.bytes().await.unwrap()).unwrap();
    assert_eq!((decoded.width(), decoded.height()), (256, 256));
    assert_eq!(http.post(format!("{}/api/irc-avatar", s.base)).body("not an image").send().await.unwrap().status(), 400);
    assert_eq!(http.get(format!("{}/api/irc-avatar/ABC.png", s.base)).send().await.unwrap().status(), 404);
    // A report lands in the audit log.
    let r = http.post(format!("{}/api/irc-avatar/{id}/report", s.base)).body(r#"{"reason":"uygunsuz"}"#).send().await.unwrap();
    assert_eq!(r.status(), 200);
    let n: i64 = s.app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM audit WHERE action = 'irc_avatar.report' AND target = ?1", [&id], |r| r.get(0)).unwrap();
    assert_eq!(n, 1);
    // An admin removes it.
    assert!(magnupd::http::irc_avatar_remove(&s.app, &format!("{}/api/irc-avatar/{id}.png", s.base)));
    assert_eq!(http.get(format!("{}/api/irc-avatar/{id}.png", s.base)).send().await.unwrap().status(), 404);
    // 20 an hour from one address.
    let mut last = 200;
    for _ in 0..21 {
        last = http.post(format!("{}/api/irc-avatar", s.base)).header("x-forwarded-for", "203.0.113.9").body(png.clone()).send().await.unwrap().status().as_u16();
    }
    assert_eq!(last, 429);
}

#[tokio::test]
async fn e2ee_keys_backup_and_encrypted_private_messages() {
    let s = start("open").await;
    let mut a = s.user("Asli").await;
    let mut b = s.user("Baran").await;
    let ka = "QUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUE=";
    let kb = "QkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkI=";
    a.ok("e2ee.setup", json!({"key": ka, "backup": r#"{"v":1,"salt":"x","n":"y","c":"z"}"#})).await;
    assert_eq!(b.event("e2ee.key").await["user"], "Asli");
    b.ok("e2ee.setup", json!({"key": kb, "backup": "{}"})).await;
    // Replacing a key must be asked for.
    assert_eq!(a.err("e2ee.setup", json!({"key": kb, "backup": "{}"})).await, "conflict");
    let r = a.ok("e2ee.backup", json!({})).await;
    assert_eq!((r["key"].as_str(), r["backup"]["salt"].as_str()), (Some(ka), Some("x")));
    let keys = a.ok("e2ee.keys", json!({"users": ["Baran", "Yok"]})).await;
    assert_eq!(keys["keys"], json!({"Baran": kb, "Yok": null}));

    // An encrypted message keeps no readable text; channels refuse it.
    let payload = json!({"v": 1, "n": "bm9uY2Vub25jZQ==", "c": "Y2lwaGVydGV4dA==", "k": ka, "r": kb});
    assert_eq!(a.err("msg.send", json!({"target": "#genel", "text": "", "e2ee": payload})).await, "bad_request");
    let m = a.ok("msg.send", json!({"target": "@Baran", "text": "sızmasın", "e2ee": payload})).await["message"].clone();
    assert_eq!(m["text"], "");
    assert_eq!(m["extra"]["e2ee"]["c"], "Y2lwaGVydGV4dA==");
    let got = b.event("message.new").await;
    assert_eq!(got["message"]["extra"]["e2ee"]["k"], ka);
    let id = m["id"].as_i64().unwrap();
    // Edits stay encrypted.
    assert_eq!(a.err("msg.edit", json!({"id": id, "text": "düz"})).await, "bad_request");
    let p2 = json!({"v": 1, "n": "bm9uY2Uy", "c": "eWVuaQ==", "k": ka, "r": kb});
    a.ok("msg.edit", json!({"id": id, "e2ee": p2})).await;
    let ed = b.event("message.edited").await;
    assert_eq!((ed["text"].as_str(), ed["extra"]["e2ee"]["c"].as_str()), (Some(""), Some("eWVuaQ==")));
    // Not searchable, not forwardable.
    assert_eq!(a.err("msg.send", json!({"target": "@Baran", "forward": id})).await, "bad_request");
    let stored: String = s.app.db.lock().unwrap().query_row("SELECT text FROM messages WHERE id = ?1", [id], |r| r.get(0)).unwrap();
    assert_eq!(stored, "");
}

#[tokio::test]
async fn games_ratings_history_replay_chat_and_admin() {
    let s = start("open").await;
    let mut ayse = s.user("Ayse").await;
    let mut cem = s.user("Cem").await;
    let http = reqwest::Client::new();
    let owner_token = ayse.token.clone();
    let admin = |m: &str, p: Value| {
        let (http, base, token, m) = (http.clone(), s.base.clone(), owner_token.clone(), m.to_string());
        async move { http.post(format!("{base}/api/admin/games")).bearer_auth(token).json(&json!({"m": m, "p": p})).send().await.unwrap() }
    };
    // Kinds carry the time choices and ranks.
    let kinds = ayse.ok("game.kinds", json!({})).await;
    let chess = kinds["kinds"].as_array().unwrap().iter().find(|k| k["key"] == "chess").unwrap().clone();
    assert_eq!(chess["default_time"], "10+0");
    assert!(kinds["reactions"].as_array().unwrap().len() == 16);

    // An XOX game with a 30 s turn limit; chat and a reaction on the way.
    let t = ayse.ok("game.create", json!({"kind": "xox", "place": "", "options": {"move_time": 30}})).await["table"].clone();
    let id = t["id"].as_i64().unwrap();
    assert_eq!(t["time"], "30 sn");
    cem.ok("game.join", json!({"id": id})).await;
    let started = ayse.ok("game.get", json!({"id": id})).await;
    assert_eq!(started["table"]["voice"], format!("game:{id}"));
    assert_eq!(started["table"]["clock"]["kind"], "move");
    ayse.ok("game.chat", json!({"id": id, "text": "iyi şanslar"})).await;
    assert_eq!(cem.event("game.chat").await["line"]["text"], "iyi şanslar");
    cem.ok("game.react", json!({"id": id, "key": "gg"})).await;
    let r = ayse.event("game.react").await;
    assert_eq!((r["seat"].as_u64(), r["key"].as_str()), (Some(1), Some("gg")));
    for (who, cell) in [(0, 0), (1, 3), (0, 1), (1, 4), (0, 2)] {
        let c = if who == 0 { &mut ayse } else { &mut cem };
        c.ok("game.move", json!({"id": id, "move": {"cell": cell}})).await;
    }
    let end = ayse.ok("game.get", json!({"id": id})).await["table"].clone();
    assert_eq!(end["status"], "done");
    // Both people: rated. Equal ratings, K 32: +16 / −16.
    assert_eq!(end["ratings"], json!([{"before": 1200, "after": 1216}, {"before": 1200, "after": 1184}]));

    // History, replay, profile, leaderboard and this week's league.
    let h = cem.ok("game.history", json!({})).await;
    let g = &h["games"][0];
    assert_eq!((g["kind"].as_str(), g["players"][0]["won"].as_bool(), g["players"][1]["after"].as_i64()), (Some("xox"), Some(true), Some(1184)));
    let rid = g["id"].as_i64().unwrap();
    let rp = cem.ok("game.replay", json!({"id": rid})).await;
    let frames = rp["frames"].as_array().unwrap();
    assert_eq!(frames.len(), 6, "start + 5 moves");
    assert_eq!(frames[5]["view"]["line"], json!([0, 1, 2]));
    let prof = cem.ok("game.profile", json!({"user": "Ayse"})).await;
    assert_eq!((prof["games"][0]["rating"].as_i64(), prof["games"][0]["rank"].as_str()), (Some(1216), Some("Gümüş")));
    let st = cem.ok("game.stats", json!({"kind": "xox"})).await;
    assert_eq!(st["top"][0]["user"], "Ayse");
    assert_eq!(st["week"][0]["points"], 3);

    // Admin: switch XOX off, add and export a question, reset the scores.
    let ov: Value = admin("overview", json!({})).await.json().await.unwrap();
    assert_eq!(ov["stats"]["total"], 1);
    assert!(ov["questions"].as_i64().unwrap() >= 120);
    let mut gs = ov["settings"].clone();
    gs["disabled"] = json!(["xox"]);
    gs["move_time"]["tavla"] = json!(60);
    assert_eq!(admin("settings.save", json!({"settings": gs})).await.status(), 200);
    assert_eq!(ayse.err("game.create", json!({"kind": "xox"})).await, "forbidden");
    let k = ayse.ok("game.kinds", json!({})).await;
    assert!(k["kinds"].as_array().unwrap().iter().all(|k| k["key"] != "xox"));
    let bad: Value = admin("quiz.add", json!({"category": "Tarih", "question": "?", "answers": ["a", "b"], "correct": 0})).await.json().await.unwrap();
    assert!(bad["error"].as_str().unwrap().contains("Dört şık"));
    let q: Value = admin("quiz.add", json!({"category": "Magnup", "question": "Magnup'ın maskotu ne renk?", "answers": ["Mor", "Yeşil", "Sarı", "Mavi"], "correct": 0})).await.json().await.unwrap();
    assert_eq!(q["question"]["category"], "Magnup");
    let csv: Value = admin("quiz.export", json!({})).await.json().await.unwrap();
    assert!(csv["csv"].as_str().unwrap().contains("\"Magnup'ın maskotu ne renk?\",\"Mor\""));
    let imp: Value = admin("quiz.import", json!({"csv": "kategori,soru,A,B,C,D,dogru\nSpor,\"Bir futbol takımında kaç oyuncu sahada olur, \"\"yedekler\"\" hariç?\",9,10,11,12,C"})).await.json().await.unwrap();
    assert_eq!(imp["added"], 1);
    let cats = ayse.ok("game.kinds", json!({})).await["quiz_categories"].clone();
    assert!(cats.as_array().unwrap().iter().any(|c| c == "Magnup"));
    let r: Value = admin("reset", json!({"kind": "xox"})).await.json().await.unwrap();
    assert_eq!(r["reset"], 2);
    assert_eq!(cem.ok("game.profile", json!({"user": "Ayse"})).await["games"], json!([]));
    // Not for ordinary members.
    let r = http.post(format!("{}/api/admin/games", s.base)).bearer_auth(&cem.token).json(&json!({"m": "overview"})).send().await.unwrap();
    assert_eq!(r.status(), 403);
}

/// Yönetim → Marka (karar 0046): logo and banner become images on /media/b, the texts and
/// colour are checked, everyone connected hears about it, and the login screen (info
/// before logging in) shows it.
#[tokio::test]
async fn server_identity_logo_banner_colour_and_texts() {
    let s = start("open").await;
    let ayse = s.user("Ayse").await;
    let mut cem = s.user("Cem").await;
    let http = reqwest::Client::new();
    let png = |w: u32, h: u32| {
        let img = image::RgbImage::from_fn(w, h, |x, y| image::Rgb([(x % 255) as u8, (y % 255) as u8, 90]));
        let mut out = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
        out
    };
    // Only admins.
    let r = http.post(format!("{}/api/admin/brand/icon", s.base)).bearer_auth(&cem.token).body(png(64, 64)).send().await.unwrap();
    assert_eq!(r.status(), 403);
    // A wide logo is cut to its centre square.
    let r: Value = http.post(format!("{}/api/admin/brand/icon", s.base)).bearer_auth(&ayse.token).body(png(900, 600)).send().await.unwrap().json().await.unwrap();
    let icon = r["icon"].as_str().unwrap().to_string();
    assert!(icon.contains("/media/b/") && icon.ends_with(".png"), "{r}");
    let ev = cem.event("server.updated").await;
    assert_eq!(ev["server"]["icon"], icon.as_str());
    let bytes = reqwest::get(&icon).await.unwrap().bytes().await.unwrap();
    let img = image::load_from_memory(&bytes).unwrap();
    assert_eq!((img.width(), img.height()), (512, 512));
    // A banner that is too small is refused; a good one becomes a JPEG.
    let r = http.post(format!("{}/api/admin/brand/banner", s.base)).bearer_auth(&ayse.token).body(png(300, 100)).send().await.unwrap();
    assert_eq!(r.status(), 400);
    let r: Value = http.post(format!("{}/api/admin/brand/banner", s.base)).bearer_auth(&ayse.token).body(png(2400, 800)).send().await.unwrap().json().await.unwrap();
    let banner = r["banner"].as_str().unwrap().to_string();
    assert!(banner.ends_with(".jpg"));
    let b = image::load_from_memory(&reqwest::get(&banner).await.unwrap().bytes().await.unwrap()).unwrap();
    assert_eq!(b.width(), 1920);
    // Texts and colour.
    let r = http.post(format!("{}/api/admin/brand", s.base)).bearer_auth(&ayse.token).json(&json!({"color": "kırmızı"})).send().await.unwrap();
    assert_eq!(r.status(), 400);
    let r: Value = http
        .post(format!("{}/api/admin/brand", s.base))
        .bearer_auth(&ayse.token)
        .json(&json!({"color": "#ff643d", "description": "Sohbet, oyun, radyo", "welcome": "Hoş geldin!"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r["color"], "#FF643D");
    // Before logging in: /api/info and hello carry it.
    let info: Value = reqwest::get(format!("{}/api/info", s.base)).await.unwrap().json().await.unwrap();
    assert_eq!(info["description"], "Sohbet, oyun, radyo");
    assert_eq!(info["welcome"], "Hoş geldin!");
    assert_eq!(info["icon"], icon.as_str());
    let mut guest = s.client().await;
    let hello = guest.ok("hello", json!({"protocol": "magnup/1"})).await;
    assert_eq!(hello["server"]["color"], "#FF643D");
    // Removing the logo deletes it.
    let r: Value = http.post(format!("{}/api/admin/brand/icon", s.base)).bearer_auth(&ayse.token).body(Vec::<u8>::new()).send().await.unwrap().json().await.unwrap();
    assert!(r["icon"].is_null());
    assert_eq!(reqwest::get(&icon).await.unwrap().status(), 404);
}

/// game.alert (karar 0046): the host hears when someone sits down and when the game
/// starts; the one whose turn it is hears it; an invited person hears it; a host who is
/// not connected gets a private note from the system account instead.
#[tokio::test]
async fn game_alerts_for_seats_start_turns_and_offline_hosts() {
    let s = start("open").await;
    let mut ayse = s.user("Ayse").await;
    let mut cem = s.user("Cem").await;
    let mut dila = s.user("Dila").await;
    // Okey (4 seats): joined → host, then full → ready.
    let id = ayse.ok("game.create", json!({"kind": "okey", "place": ""})).await["table"]["id"].as_i64().unwrap();
    cem.ok("game.join", json!({"id": id})).await;
    let a = ayse.event_where("game.alert", |e| e["id"] == id).await;
    assert_eq!(a["kind"], "joined");
    assert_eq!(a["by"], "Cem");
    assert!(a["table"]["created"].as_i64().unwrap() > 0);
    cem.no_event("game.alert").await;
    ayse.ok("game.close", json!({"id": id})).await;

    // XOX without a clock: start → both, then turns.
    let id = ayse.ok("game.create", json!({"kind": "xox", "place": "", "options": {"move_time": 0}})).await["table"]["id"].as_i64().unwrap();
    cem.ok("game.join", json!({"id": id})).await;
    let a = ayse.event_where("game.alert", |e| e["id"] == id).await;
    assert_eq!((a["kind"].as_str(), a["by"].as_str()), (Some("started"), Some("Cem")));
    assert_eq!(cem.event_where("game.alert", |e| e["id"] == id).await["kind"], "started");
    ayse.ok("game.move", json!({"id": id, "move": {"cell": 0}})).await;
    assert_eq!(cem.event_where("game.alert", |e| e["id"] == id).await["kind"], "turn");

    // A private table: the invited one hears it.
    let pid = ayse.ok("game.create", json!({"kind": "xox", "place": "@Dila"})).await["table"]["id"].as_i64().unwrap();
    let inv = dila.event_where("game.alert", |e| e["id"] == pid).await;
    assert_eq!((inv["kind"].as_str(), inv["by"].as_str()), (Some("invited"), Some("Ayse")));

    // The host leaves the app; Dila sits at the okey table → a note from the system account.
    let oid = cem.ok("game.create", json!({"kind": "okey", "place": ""})).await["table"]["id"].as_i64().unwrap();
    let cem_id = magnupd::db::user_by_name(&s.app.db.lock().unwrap(), "Cem").unwrap().unwrap().id;
    drop(cem);
    for _ in 0..50 {
        if !s.app.hub.is_online(cem_id) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(!s.app.hub.is_online(cem_id), "still online");
    dila.ok("game.join", json!({"id": oid})).await;
    let mut found = None;
    for _ in 0..40 {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        // Tests run without the background loop: one game tick by hand.
        let a = s.app.clone();
        tokio::task::spawn_blocking(move || magnupd::api::games_api::tick(&a)).await.unwrap();
        let c = s.app.db.lock().unwrap();
        found = c
            .query_row("SELECT text, extra FROM messages WHERE extra LIKE '%\"alert\":\"joined\"%' ORDER BY id DESC LIMIT 1", [], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .ok();
        if found.is_some() {
            break;
        }
    }
    let (text, extra) = found.expect("an offline note");
    assert!(text.contains("Dila") && text.contains("masana oturdu"), "{text}");
    assert!(extra.contains(&oid.to_string()));
}

/// Yönetim → Kullanıcılar (karar 0046): a suspended account is thrown out at once, cannot
/// log in (with the reason and end date in Turkish) until the suspension is lifted; the
/// owner cannot be suspended; it is all in the audit log; list filters and details.
#[tokio::test]
async fn panel_suspension_users_and_sessions() {
    let s = start("open").await;
    let ayse = s.user("Ayse").await;
    let mut cem = s.user("Cem").await;
    let http = reqwest::Client::new();
    let cem_id = cem.ok("profile.get", json!({"user": "Cem"})).await["user"]["id"].as_i64().unwrap();
    let ayse_id = s.app.db.lock().unwrap().query_row("SELECT id FROM users WHERE uname = 'ayse'", [], |r| r.get::<_, i64>(0)).unwrap();
    let post = |path: &str, body: Value| {
        let (http, url, token) = (http.clone(), format!("{}{path}", s.base), ayse.token.clone());
        async move { http.post(url).bearer_auth(token).json(&body).send().await.unwrap() }
    };
    // Members may not use it.
    let r = http.post(format!("{}/api/admin/users/{ayse_id}/suspend", s.base)).bearer_auth(&cem.token).json(&json!({})).send().await.unwrap();
    assert_eq!(r.status(), 403);
    // The owner cannot be suspended (not even by themselves).
    let r = post(&format!("/api/admin/users/{ayse_id}/suspend"), json!({"reason": "x"})).await;
    assert_eq!(r.status(), 400);
    // A time in the past is refused.
    let r = post(&format!("/api/admin/users/{cem_id}/suspend"), json!({"until": 1000})).await;
    assert_eq!(r.status(), 400);
    // Details show Cem's session (device "test").
    let d: Value = http.get(format!("{}/api/admin/users/{cem_id}", s.base)).bearer_auth(&ayse.token).send().await.unwrap().json().await.unwrap();
    assert_eq!(d["user"]["username"], "Cem");
    assert_eq!(d["sessions"][0]["device"], "test");
    assert_eq!(d["sessions"][0]["live"], true);
    // Suspend for a day: the open connection closes, the token stops working.
    let until = magnupd::util::now_ms() + 86_400_000;
    let r = post(&format!("/api/admin/users/{cem_id}/suspend"), json!({"until": until, "reason": "Tekrarlanan spam"})).await;
    assert_eq!(r.status(), 200);
    let closed = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match cem.ws.next().await {
                None | Some(Err(_)) | Some(Ok(Message::Close(_))) => break,
                _ => {}
            }
        }
    })
    .await;
    assert!(closed.is_ok(), "the suspended person's connection closes");
    let mut again = s.client().await;
    assert_eq!(again.err("auth.resume", json!({"token": cem.token})).await, "unauthorized");
    let r = again.call("auth.login", json!({"login": "cem", "password": "parola123"})).await;
    assert_eq!(r["err"]["code"], "suspended");
    let msg = r["err"]["msg"].as_str().unwrap();
    assert!(msg.contains("askıya alındı") && msg.contains("Tekrarlanan spam") && msg.contains("Türkiye saati"), "{msg}");
    // The panel login refuses too; HTTP uploads with an old token as well.
    let r = http.post(format!("{}/api/admin/login", s.base)).json(&json!({"login": "cem", "password": "parola123"})).send().await.unwrap();
    assert_eq!(r.status(), 403);
    // Filters: one suspended.
    let l: Value = http.get(format!("{}/api/admin/users?status=suspended", s.base)).bearer_auth(&ayse.token).send().await.unwrap().json().await.unwrap();
    assert_eq!(l["total"], 1);
    assert_eq!(l["users"][0]["username"], "Cem");
    assert_eq!(l["users"][0]["suspended"]["reason"], "Tekrarlanan spam");
    assert_eq!(l["summary"]["suspended"], 1);
    let l: Value = http.get(format!("{}/api/admin/users?q=AYS&sort=name", s.base)).bearer_auth(&ayse.token).send().await.unwrap().json().await.unwrap();
    assert_eq!(l["total"], 1);
    // Lift it: Cem logs in again.
    assert_eq!(post(&format!("/api/admin/users/{cem_id}/unsuspend"), json!({})).await.status(), 200);
    let r = again.ok("auth.login", json!({"login": "cem", "password": "parola123", "device": "Telefon"})).await;
    assert!(r["token"].is_string());
    // Log out one device from the panel.
    let d: Value = http.get(format!("{}/api/admin/users/{cem_id}", s.base)).bearer_auth(&ayse.token).send().await.unwrap().json().await.unwrap();
    let sid = d["sessions"][0]["id"].as_i64().unwrap();
    let r = http.delete(format!("{}/api/admin/users/{cem_id}/sessions/{sid}", s.base)).bearer_auth(&ayse.token).send().await.unwrap();
    assert_eq!(r.status(), 200);
    // Bulk: suspending the owner and Cem: one done, one refused.
    let r: Value = post("/api/admin/users/bulk", json!({"ids": [ayse_id, cem_id], "action": "suspend", "reason": "deneme"})).await.json().await.unwrap();
    assert_eq!(r["done"], 1);
    assert_eq!(r["failed"][0]["user"], "Ayse");
    // The audit log has it all.
    let a: Value = http.get(format!("{}/api/admin/audit?action=user.", s.base)).bearer_auth(&ayse.token).send().await.unwrap().json().await.unwrap();
    let actions: Vec<&str> = a["entries"].as_array().unwrap().iter().map(|e| e["action"].as_str().unwrap()).collect();
    assert!(actions.contains(&"user.suspend") && actions.contains(&"user.unsuspend"), "{actions:?}");
}

/// Yönetim → Genel bakış: figures and daily series come from the database.
#[tokio::test]
async fn panel_stats_overview() {
    let s = start("open").await;
    let mut ayse = s.user("Ayse").await;
    let _cem = s.user("Cem").await;
    ayse.ok("msg.send", json!({"target": "#genel", "text": "merhaba"})).await;
    ayse.ok("msg.send", json!({"target": "#genel", "text": "nasılsınız"})).await;
    let http = reqwest::Client::new();
    let r = http.get(format!("{}/api/admin/stats?days=7", s.base)).bearer_auth(&_cem.token).send().await.unwrap();
    assert_eq!(r.status(), 403);
    let st: Value = http.get(format!("{}/api/admin/stats?days=7&tz=180", s.base)).bearer_auth(&ayse.token).send().await.unwrap().json().await.unwrap();
    let daily = st["daily"].as_array().unwrap();
    assert_eq!(daily.len(), 7);
    let today = daily.last().unwrap();
    assert_eq!(today["messages"], 2);
    assert_eq!(today["active"], 1);
    assert_eq!(today["new_users"], 2);
    assert_eq!(st["kpi"]["users"], 2);
    assert_eq!(st["kpi"]["new_7d"], 2);
    assert_eq!(st["kpi"]["messages_today"], 2);
    assert_eq!(st["kpi"]["online"], 2);
    assert_eq!(st["kpi"]["version"], magnupd::VERSION);
    assert!(st["alerts"].as_array().unwrap().iter().any(|a| a["page"] == "yedekler"), "no backup yet");
    let sys: Value = http.get(format!("{}/api/admin/system", s.base)).bearer_auth(&ayse.token).send().await.unwrap().json().await.unwrap();
    assert_eq!(sys["counts"]["messages"], 2);
    assert_eq!(sys["online"], 2);
}

/// Yönetim → Yedekler: a backup is a working SQLite copy; only the newest N are kept;
/// download and delete are for the owner.
#[tokio::test]
async fn panel_backups() {
    let s = start("open").await;
    let ayse = s.user("Ayse").await;
    let cem = s.user("Cem").await;
    let http = reqwest::Client::new();
    let r = http.post(format!("{}/api/admin/backups", s.base)).bearer_auth(&cem.token).send().await.unwrap();
    assert_eq!(r.status(), 403);
    let r: Value = http.post(format!("{}/api/admin/backups/settings", s.base)).bearer_auth(&ayse.token).json(&json!({"keep": 2, "every_hours": 6})).send().await.unwrap().json().await.unwrap();
    assert_eq!(r["keep"], 2);
    let r = http.post(format!("{}/api/admin/backups/settings", s.base)).bearer_auth(&ayse.token).json(&json!({"keep": 0, "every_hours": 0})).send().await.unwrap();
    assert_eq!(r.status(), 400);
    // Automatic backups rotate: only the newest `keep` stay.
    let mut names = Vec::new();
    let bdir = s._dir.path().join("backups");
    for _ in 0..3 {
        magnupd::admin::auto_backup(&s.app);
        let old = std::time::SystemTime::now() - Duration::from_secs(7 * 3600);
        for e in std::fs::read_dir(&bdir).unwrap().flatten() {
            std::fs::File::options().write(true).open(e.path()).unwrap().set_modified(old).unwrap();
        }
        let mut v: Vec<String> = std::fs::read_dir(&bdir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        v.sort();
        names.push(v.pop().unwrap());
        tokio::time::sleep(Duration::from_millis(1100)).await;
    }
    let l: Value = http.get(format!("{}/api/admin/backups", s.base)).bearer_auth(&ayse.token).send().await.unwrap().json().await.unwrap();
    let list: Vec<&str> = l["backups"].as_array().unwrap().iter().map(|b| b["name"].as_str().unwrap()).collect();
    assert_eq!(list, vec![names[2].as_str(), names[1].as_str()], "the oldest is gone");
    // The download opens as a database with our users in it.
    let r = http.get(format!("{}/api/admin/backups/{}", s.base, names[2])).bearer_auth(&ayse.token).send().await.unwrap();
    assert_eq!(r.status(), 200);
    let bytes = r.bytes().await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("b.db");
    std::fs::write(&path, &bytes).unwrap();
    let c = rusqlite::Connection::open(&path).unwrap();
    let n: i64 = c.query_row("SELECT COUNT(*) FROM users WHERE kind = 'user'", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 2);
    // Names cannot reach outside the folder.
    let r = http.get(format!("{}/api/admin/backups/..%2Fmagnupd.db", s.base)).bearer_auth(&ayse.token).send().await.unwrap();
    assert_eq!(r.status(), 404);
    // Members cannot download; the owner deletes.
    let r = http.get(format!("{}/api/admin/backups/{}", s.base, names[2])).bearer_auth(&cem.token).send().await.unwrap();
    assert_eq!(r.status(), 403);
    let r: Value = http.delete(format!("{}/api/admin/backups/{}", s.base, names[1])).bearer_auth(&ayse.token).send().await.unwrap().json().await.unwrap();
    assert_eq!(r["backups"].as_array().unwrap().len(), 1);
    let a: Value = http.get(format!("{}/api/admin/audit?action=backup.", s.base)).bearer_auth(&ayse.token).send().await.unwrap().json().await.unwrap();
    assert!(a["entries"].as_array().unwrap().len() >= 5);
}

/// A panel announcement reaches everyone connected at once as `server.announce` (karar
/// 0047) and stays as a private message; the overview carries voice minutes.
#[tokio::test]
async fn announcement_is_live_and_stats_carry_voice_minutes() {
    let s = start("open").await;
    let ayse = s.user("Ayse").await;
    let mut cem = s.user("Cem").await;
    let http = reqwest::Client::new();
    let r = http.post(format!("{}/api/admin/announce", s.base)).bearer_auth(&ayse.token).json(&json!({"text": "Bu akşam bakım var"})).send().await.unwrap();
    assert_eq!(r.status(), 200);
    let a = cem.event("server.announce").await;
    assert_eq!((a["text"].as_str(), a["by"].as_str()), (Some("Bu akşam bakım var"), Some("Ayse")));
    let st: Value = http.get(format!("{}/api/admin/stats?days=7", s.base)).bearer_auth(&ayse.token).send().await.unwrap().json().await.unwrap();
    assert!(st["daily"].as_array().unwrap().iter().all(|d| d["voice_minutes"].is_i64()), "{st}");
}

/// Encryption, second stage (karar 0047 §7): devices with signed prekeys, one-time
/// prekeys handed out once, per-device envelopes checked against the devices, older apps
/// keeping users on version 1, and the bounded history backup.
#[tokio::test]
async fn e2ee_devices_prekeys_envelopes_and_history_backup() {
    let s = start("open").await;
    let mut a = s.user("Asli").await;
    let mut b = s.user("Baran").await;
    let key = |c: char| -> String { format!("{}=", c.to_string().repeat(43)) };
    let sig = |c: char| -> String { format!("{}==", c.to_string().repeat(86)) };
    let (ka, kb) = (key('A'), key('B'));
    // A device needs the account's signing key first.
    let dev = |id: &str, ik: char, otks: std::ops::Range<i64>| {
        json!({"id": id, "ik": key(ik), "sk": key('S'), "cert": sig('C'), "spk": {"id": 7, "pub": key('P'), "sig": sig('G')},
               "otks": otks.map(|i| json!({"id": i, "pub": key('O')})).collect::<Vec<_>>()})
    };
    assert_eq!(a.err("e2ee.device.publish", dev("asli-telefon-0001", 'I', 0..3)).await, "bad_request");
    a.ok("e2ee.setup", json!({"key": ka, "backup": "{}", "sign": key('X')})).await;
    b.ok("e2ee.setup", json!({"key": kb, "backup": "{}", "sign": key('Y')})).await;
    // The signing key cannot change silently.
    assert_eq!(a.err("e2ee.setup", json!({"key": ka, "backup": "{}", "sign": key('Z')})).await, "conflict");
    let keys = b.ok("e2ee.keys", json!({"users": ["Asli"]})).await;
    assert_eq!(keys["sign"]["Asli"], key('X'));

    let r = a.ok("e2ee.device.publish", dev("asli-telefon-0001", 'I', 0..3)).await;
    assert_eq!(r["otks"], 3);
    b.event_where("e2ee.devices", |d| d["user"] == "Asli").await;
    // The same id with other identity keys is refused; another user cannot take it.
    assert_eq!(a.err("e2ee.device.publish", dev("asli-telefon-0001", 'J', 0..0)).await, "conflict");
    assert_eq!(b.err("e2ee.device.publish", dev("asli-telefon-0001", 'I', 0..0)).await, "conflict");
    b.ok("e2ee.device.publish", dev("baran-masaustu-01", 'K', 0..1)).await;
    // A second session of Asli is a second device.
    let mut a2 = s.client().await;
    a2.ok("auth.login", json!({"login": "Asli", "password": "parola123", "device": "Tarayıcı"})).await;
    a2.event("ready").await;
    a2.ok("e2ee.device.publish", dev("asli-tarayici-002", 'L', 10..12)).await;

    let r = b.ok("e2ee.backup", json!({"v": 2})).await;
    assert_eq!((r["legacy"].as_bool(), r["device"].as_str(), r["otks"].as_i64()), (Some(false), Some("baran-masaustu-01"), Some(1)));
    let d = b.ok("e2ee.devices", json!({"users": ["Asli", "Yok"]})).await;
    let list = d["users"]["Asli"]["devices"].as_array().unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!((list[0]["id"].as_str(), list[0]["spk"]["id"].as_i64()), (Some("asli-telefon-0001"), Some(7)));
    assert_eq!(d["users"]["Asli"]["sign"], key('X'));
    assert!(d["users"]["Yok"].is_null());

    // One-time prekeys go out once each; the owner hears when they run low.
    let c1 = b.ok("e2ee.claim", json!({"devices": ["asli-telefon-0001", "asli-tarayici-002"]})).await;
    assert_eq!((c1["otks"]["asli-telefon-0001"]["id"].as_i64(), c1["otks"]["asli-tarayici-002"]["id"].as_i64()), (Some(0), Some(10)));
    let c2 = b.ok("e2ee.claim", json!({"devices": ["asli-telefon-0001"]})).await;
    assert_eq!(c2["otks"]["asli-telefon-0001"]["id"], 1);
    assert_eq!(a.event("e2ee.otks").await["device"], "asli-telefon-0001");
    b.ok("e2ee.claim", json!({"devices": ["asli-telefon-0001"]})).await;
    let c4 = b.ok("e2ee.claim", json!({"devices": ["asli-telefon-0001"]})).await;
    assert!(c4["otks"]["asli-telefon-0001"].is_null(), "used up");

    // Envelopes: only the two people's devices, sent from one of the sender's.
    let env = |devs: &[&str]| -> Value {
        let mut e = serde_json::Map::new();
        for d in devs {
            e.insert(d.to_string(), json!({"k": key('R'), "p": 0, "i": 0, "c": "Y2lwaGVy", "x": {"ik": key('K'), "ek": key('E'), "s": 7, "o": 0}}));
        }
        Value::Object(e)
    };
    let p = json!({"v": 2, "d": "baran-masaustu-01", "n": "bm9uY2Vub25jZQ==", "c": "Ym9keQ==", "e": env(&["asli-telefon-0001", "asli-tarayici-002"])});
    let m = b.ok("msg.send", json!({"target": "@Asli", "text": "gizli", "e2ee": p})).await["message"].clone();
    assert_eq!(m["text"], "");
    assert_eq!(m["extra"]["e2ee"]["e"]["asli-tarayici-002"]["x"]["o"], 0);
    let got = a2.event("message.new").await;
    assert_eq!(got["message"]["extra"]["e2ee"]["d"], "baran-masaustu-01");
    let spoof = json!({"v": 2, "d": "asli-telefon-0001", "n": "bm9uY2U=", "c": "Ym9keQ==", "e": env(&["asli-tarayici-002"])});
    assert_eq!(b.err("msg.send", json!({"target": "@Asli", "e2ee": spoof})).await, "bad_request");
    let stranger = json!({"v": 2, "d": "baran-masaustu-01", "n": "bm9uY2U=", "c": "Ym9keQ==", "e": env(&["yabanci-cihaz-0001"])});
    assert_eq!(b.err("msg.send", json!({"target": "@Asli", "e2ee": stranger})).await, "bad_request");
    let id = m["id"].as_i64().unwrap();
    let p2 = json!({"v": 2, "d": "baran-masaustu-01", "n": "bm9uY2Uy", "c": "eWVuaQ==", "e": env(&["asli-telefon-0001"])});
    b.ok("msg.edit", json!({"id": id, "e2ee": p2})).await;
    assert_eq!(a.event("message.edited").await["extra"]["e2ee"]["c"], "eWVuaQ==");

    // An older app on one of Asli's sessions keeps her on version 1.
    a.ok("e2ee.backup", json!({})).await;
    let d = b.ok("e2ee.devices", json!({"users": ["Asli"]})).await;
    assert_eq!(d["users"]["Asli"]["legacy"], true);
    a.ok("e2ee.backup", json!({"v": 2})).await;
    let d = b.ok("e2ee.devices", json!({"users": ["Asli"]})).await;
    assert_eq!(d["users"]["Asli"]["legacy"], false);

    // Signing out removes that session's device.
    a2.ok("auth.logout", json!({})).await;
    let d = b.ok("e2ee.devices", json!({"users": ["Asli"]})).await;
    assert_eq!(d["users"]["Asli"]["devices"].as_array().unwrap().len(), 1);

    // History backup: chunks in, listed oldest first, fetched, cleared; size checked.
    a.ok("e2ee.history.put", json!({"id": "parca-000000000001", "data": "QUJD"})).await;
    a.ok("e2ee.history.put", json!({"id": "parca-000000000002", "data": "REVG"})).await;
    assert_eq!(a.err("e2ee.history.put", json!({"id": "parca-000000000003", "data": "A".repeat(48_001)})).await, "bad_request");
    let l = a.ok("e2ee.history.list", json!({})).await;
    let ids: Vec<&str> = l["chunks"].as_array().unwrap().iter().map(|c| c["id"].as_str().unwrap()).collect();
    assert_eq!(ids, vec!["parca-000000000001", "parca-000000000002"]);
    let g = a.ok("e2ee.history.get", json!({"ids": ["parca-000000000002", "baskasinin-parcasi"]})).await;
    assert_eq!(g["chunks"], json!([{"id": "parca-000000000002", "data": "REVG"}]));
    assert_eq!(b.ok("e2ee.history.list", json!({})).await["chunks"], json!([]), "only one's own");
    a.ok("e2ee.history.clear", json!({})).await;
    assert_eq!(a.ok("e2ee.history.list", json!({})).await["chunks"], json!([]));

    // A new key (forgotten passphrase) drops every device of the account.
    a.ok("e2ee.setup", json!({"key": key('N'), "backup": "{}", "sign": key('W'), "replace": true, "password": "parola123"})).await;
    let d = b.ok("e2ee.devices", json!({"users": ["Asli"]})).await;
    assert_eq!(d["users"]["Asli"]["devices"], json!([]));
}

// ------------------------------------------------------------------ commands and bots (karar 0047)

async fn make_bot(s: &Server, admin: &Client, name: &str, channels: &[&str]) -> (Client, String) {
    let r: Value = reqwest::Client::new()
        .post(format!("{}/api/admin/bots", s.base))
        .bearer_auth(&admin.token)
        .json(&json!({"username": name, "display_name": name, "channels": channels}))
        .send().await.unwrap().json().await.unwrap();
    let token = r["token"].as_str().unwrap().to_string();
    (s.resume(&token).await, token)
}

#[tokio::test]
async fn builtin_commands() {
    let s = start("invite").await;
    let mut a = s.user("Deniz").await;
    let mut b = s.user("Ece").await;
    let deniz = magnupd::db::user_by_name(&s.app.db.lock().unwrap(), "Deniz").unwrap().unwrap().id;
    give(&s.app, deniz, "admin");
    // The menu: everyone sees /dice; only those who may kick see /kick.
    let l = b.ok("command.list", json!({"channel": "#genel"})).await;
    let names: Vec<&str> = l["commands"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"dice") && names.contains(&"poll") && names.contains(&"help"));
    assert!(!names.contains(&"kick") && !names.contains(&"announce"), "{names:?}");
    // Turkish names are gone (karar 0053), with no aliases.
    assert!(!names.contains(&"zar") && !names.contains(&"yardım"), "{names:?}");
    let zar = &l["commands"].as_array().unwrap().iter().find(|c| c["name"] == "dice").unwrap().clone();
    assert_eq!(zar["options"][0]["name"], "sides");
    assert_eq!(zar["usage"], "/dice [sides]");
    // Descriptions in the connection's language, with their keys.
    assert_eq!(zar["description"], "Zar at");
    assert_eq!(zar["description_key"], "cmd.dice.description");
    assert_eq!(zar["options"][0]["description_key"], "cmd.dice.opt.sides");
    assert_eq!(zar["group_key"], "general");
    let l = a.ok("command.list", json!({"channel": "#genel"})).await;
    assert!(l["commands"].as_array().unwrap().iter().any(|c| c["name"] == "kick"));

    // /dice posts as the person, marked as a command result.
    let r = b.ok("command.run", json!({"channel": "#genel", "name": "dice", "text": "20"})).await;
    let text = r["message"]["text"].as_str().unwrap();
    assert!(text.starts_with("🎲 Zar attı (20 yüzlü)"), "{text}");
    assert_eq!(r["message"]["extra"]["command"]["name"], "dice");
    assert_eq!(r["message"]["extra"]["i18n"]["key"], "cmd.dice.result");
    let m = a.event("message.new").await;
    assert_eq!(m["message"]["from"], "Ece");
    b.ok("command.run", json!({"channel": "#genel", "name": "COINFLIP"})).await;
    assert_eq!(b.err("command.run", json!({"channel": "#genel", "name": "dice", "text": "1"})).await, "bad_request");
    let r = b.call("command.run", json!({"channel": "#genel", "name": "dice", "text": "abc"})).await;
    assert!(r["err"]["msg"].as_str().unwrap().contains("Kullanım: /dice [sides]"), "{r}");
    // The old Turkish names are unknown commands now.
    for old in ["zar", "yazıtura", "yardım", "temizle"] {
        assert_eq!(b.err("command.run", json!({"channel": "#genel", "name": old})).await, "unknown_command", "{old}");
    }
    assert_eq!(b.err("command.run", json!({"channel": "#genel", "name": "yokböyle"})).await, "unknown_command");
    assert_eq!(b.err("command.run", json!({"channel": "#genel", "name": "kick", "text": "Deniz"})).await, "forbidden");

    // /poll, both forms.
    let r = b.ok("command.run", json!({"channel": "#genel", "name": "poll", "text": "Ne yiyelim? | Pizza | Döner | Mantı"})).await;
    assert_eq!(r["message"]["poll"]["options"].as_array().unwrap().len(), 3);
    let r = b.ok("command.run", json!({"channel": "#genel", "name": "poll", "options": {"question": "Çay mı?", "options": "Evet | Hayır"}})).await;
    assert_eq!(r["message"]["poll"]["question"], "Çay mı?");
    let r = b.ok("command.run", json!({"channel": "#genel", "name": "poll", "text": "\"Hangi gün?\" Cumartesi Pazar"})).await;
    assert_eq!(r["message"]["poll"]["options"][1]["text"], "Pazar");

    // Ephemeral answers reach only me: /remind, /help. The old duration units still work.
    b.ok("command.run", json!({"channel": "#genel", "name": "remind", "text": "10dk çamaşırları as"})).await;
    let e = b.event("message.ephemeral").await;
    assert!(e["message"]["text"].as_str().unwrap().contains("10 dakika sonra"), "{e}");
    assert_eq!(e["message"]["id"], 0);
    assert!(e["message"]["ephemeral"].as_i64().unwrap() > 0);
    let rem = b.ok("msg.reminders", json!({})).await;
    assert_eq!(rem["reminders"][0]["excerpt"], "çamaşırları as");
    a.no_event("message.ephemeral").await;
    b.ok("command.run", json!({"channel": "#genel", "name": "remind", "text": "2h tea"})).await;
    let e = b.event("message.ephemeral").await;
    assert!(e["message"]["text"].as_str().unwrap().contains("2 saat sonra"), "{e}");
    b.ok("command.run", json!({"channel": "#genel", "name": "help"})).await;
    let e = b.event("message.ephemeral").await;
    assert!(e["message"]["extra"]["embeds"][0]["fields"][0]["value"].as_str().unwrap().contains("/dice"));
    // /help finds a command by a word of its description in the reader's language.
    b.ok("command.run", json!({"channel": "#genel", "name": "help", "text": "zar"})).await;
    let e = b.event("message.ephemeral").await;
    assert_eq!(e["message"]["text"], "/dice [sides]", "{e}");

    // /me and /shrug.
    let r = b.ok("command.run", json!({"channel": "#genel", "name": "me", "text": "el sallar"})).await;
    assert_eq!(r["message"]["text"], "\u{1}ACTION el sallar\u{1}");
    let r = b.ok("command.run", json!({"channel": "#genel", "name": "shrug"})).await;
    assert_eq!(r["message"]["text"], "¯\\_(ツ)_/¯");

    // Moderation: a ban for a while, slow mode, cleaning up, the topic.
    a.ok("command.run", json!({"channel": "#genel", "name": "slowmode", "text": "5"})).await;
    let u = a.event_where("channel.updated", |d| d["channel"]["slowmode"] == 5).await;
    assert_eq!(u["channel"]["name"], "#genel");
    a.ok("command.run", json!({"channel": "#genel", "name": "slowmode", "text": "0"})).await;
    a.ok("command.run", json!({"channel": "#genel", "name": "topic", "text": "Yeni konu burada"})).await;
    a.ok("command.run", json!({"channel": "#genel", "name": "clear", "text": "2"})).await;
    let e = a.event_where("message.ephemeral", |d| d["message"]["text"].as_str().unwrap_or("").contains("mesaj silindi")).await;
    assert!(e["message"]["text"].as_str().unwrap().contains("2 mesaj"));
    a.ok("command.run", json!({"channel": "#genel", "name": "ban", "text": "@Ece 1h spam yapıyor"})).await;
    let ban = b.event("banned").await;
    assert_eq!(ban["reason"], "spam yapıyor");
    let until: Option<i64> = s.app.db.lock().unwrap().query_row("SELECT until FROM bans", [], |r| r.get(0)).unwrap();
    assert!(until.unwrap() > magnupd::util::now_ms() + 3_500_000);
    // Once the time passes the ban is gone.
    s.app.db.lock().unwrap().execute("UPDATE bans SET until = 1", []).unwrap();
    b.ok("channel.join", json!({"name": "#genel"})).await;
    // Not in private chats.
    assert_eq!(a.err("command.run", json!({"channel": "@Ece", "name": "kick", "text": "Ece"})).await, "forbidden");
    b.ok("command.run", json!({"channel": "@Deniz", "name": "dice"})).await;

    // The panel turns a command off and limits another by role.
    let http = reqwest::Client::new();
    let p: Value = http.get(format!("{}/api/admin/commands", s.base)).bearer_auth(&a.token).send().await.unwrap().json().await.unwrap();
    assert!(p["commands"].as_array().unwrap().len() >= 20);
    let r = http.post(format!("{}/api/admin/commands", s.base)).bearer_auth(&b.token).json(&json!({"key": "b:dice", "enabled": false})).send().await.unwrap();
    assert_eq!(r.status(), 403);
    let r: Value = http.post(format!("{}/api/admin/commands", s.base)).bearer_auth(&a.token).json(&json!({"key": "b:dice", "enabled": false})).send().await.unwrap().json().await.unwrap();
    assert_eq!(r["commands"].as_array().unwrap().iter().find(|c| c["key"] == "b:dice").unwrap()["enabled"], false);
    b.event("commands.changed").await;
    let r = b.call("command.run", json!({"channel": "#genel", "name": "dice"})).await;
    assert_eq!(r["err"]["msg"], "Bu komut bu sunucuda kapalı.");
    let modr = p["roles"].as_array().unwrap().iter().find(|r| r["builtin"] == "moderator").unwrap()["id"].as_i64().unwrap();
    http.post(format!("{}/api/admin/commands", s.base)).bearer_auth(&a.token).json(&json!({"key": "b:coinflip", "min_role": modr, "channels": ["#genel"]})).send().await.unwrap();
    let l = b.ok("command.list", json!({"channel": "#genel"})).await;
    assert!(!l["commands"].as_array().unwrap().iter().any(|c| c["name"] == "coinflip" || c["name"] == "dice"));
    http.post(format!("{}/api/admin/commands", s.base)).bearer_auth(&a.token).json(&json!({"key": "b:coinflip", "reset": true})).send().await.unwrap();
    let l = b.ok("command.list", json!({"channel": "#genel"})).await;
    assert!(l["commands"].as_array().unwrap().iter().any(|c| c["name"] == "coinflip"));
    // People cannot send cards or buttons.
    assert_eq!(b.err("msg.send", json!({"target": "#genel", "text": "x", "embeds": [{"title": "sahte"}]})).await, "forbidden");
}

#[tokio::test]
async fn bot_commands_and_interactions() {
    let s = start("invite").await;
    let mut a = s.user("Deniz").await;
    let deniz = magnupd::db::user_by_name(&s.app.db.lock().unwrap(), "Deniz").unwrap().unwrap().id;
    give(&s.app, deniz, "admin");
    let mut u = s.user("Kerem").await;
    let (mut bot, _) = make_bot(&s, &a, "selam-botu", &["#genel"]).await;

    // Registration: checked, people cannot register. A bot may use a built-in's name (it is
    // listed as `name (Bot)`; the plain name runs the built-in).
    assert_eq!(bot.err("command.register", json!({"commands": [{"name": "x", "description": "x", "description_i18n": {"??": "y"}}]})).await, "bad_request");
    assert_eq!(bot.err("command.register", json!({"commands": [{"name": "Büyük", "description": "x"}]})).await, "bad_request");
    assert_eq!(bot.err("command.register", json!({"commands": [{"name": "a", "description": "x", "options": [{"name": "o", "type": "renk"}]}]})).await, "bad_request");
    assert_eq!(u.err("command.register", json!({"commands": []})).await, "forbidden");
    let r = bot
        .ok("command.register", json!({"commands": [
            {"name": "selam", "description": "Selam ver", "options": [{"name": "kişi", "type": "user", "description": "Kime", "required": true}, {"name": "kaç", "type": "integer", "min": 1, "max": 5}]},
            {"name": "renk", "description": "Renk seç", "options": [{"name": "renk", "type": "string", "required": true, "choices": [{"name": "Kırmızı", "value": "r"}, {"name": "Mavi", "value": "b"}]}]},
            {"name": "yavaş", "description": "Ertelenen yanıt"},
            {"name": "sessiz", "description": "Hiç yanıt vermez"},
            {"name": "gizli", "description": "Yalnızca moderatörler", "permission": "moderator"}
        ]}))
        .await;
    assert_eq!(r["commands"].as_array().unwrap().len(), 5);
    u.event("commands.changed").await;
    let l = u.ok("command.list", json!({"channel": "#genel"})).await;
    let sel = l["commands"].as_array().unwrap().iter().find(|c| c["name"] == "selam").unwrap().clone();
    assert_eq!((sel["kind"].as_str(), sel["bot"].as_str(), sel["online"].as_bool()), (Some("bot"), Some("selam-botu"), Some(true)));
    assert!(!l["commands"].as_array().unwrap().iter().any(|c| c["name"] == "gizli"));
    // Not in a channel the bot is not in.
    u.ok("channel.join", json!({"name": "#oda"})).await;
    let l = u.ok("command.list", json!({"channel": "#oda"})).await;
    assert!(!l["commands"].as_array().unwrap().iter().any(|c| c["name"] == "selam"));

    // A command reaches the bot with typed options; a reply is a normal message.
    let r = u.ok("command.run", json!({"channel": "#genel", "name": "selam", "text": "@Deniz 3"})).await;
    let iid = r["interaction"]["id"].as_i64().unwrap();
    let ev = bot.event("interaction.create").await;
    assert_eq!((ev["id"].as_i64(), ev["type"].as_str(), ev["name"].as_str()), (Some(iid), Some("command"), Some("selam")));
    assert_eq!(ev["options"], json!({"kişi": "Deniz", "kaç": 3}));
    assert_eq!(ev["user"]["username"], "Kerem");
    assert_eq!(ev["channel"], "#genel");
    assert_eq!(ev["resolved"]["users"]["Deniz"]["username"], "Deniz");
    bot.ok("interaction.reply", json!({"id": iid, "text": "Selam Deniz! 👋", "embeds": [{"title": "Kart", "color": "#2ECC71"}]})).await;
    let m = u.event_where("message.new", |d| d["message"]["from"] == "selam-botu").await;
    assert_eq!(m["message"]["extra"]["interaction"]["name"], "selam");
    assert_eq!(m["message"]["extra"]["interaction"]["user"], "Kerem");
    assert_eq!(m["message"]["extra"]["embeds"][0]["title"], "Kart");
    let st = u.event_where("interaction.state", |d| d["id"] == iid).await;
    assert_eq!(st["state"], "done");
    assert_eq!(bot.err("interaction.reply", json!({"id": iid, "text": "again"})).await, "already_answered");
    bot.ok("interaction.followup", json!({"id": iid, "text": "Bir şey daha"})).await;

    // Choices: by name or value; bad values never reach the bot.
    assert_eq!(u.err("command.run", json!({"channel": "#genel", "name": "renk", "text": "yeşil"})).await, "bad_request");
    assert_eq!(u.err("command.run", json!({"channel": "#genel", "name": "selam", "text": "Deniz 9"})).await, "bad_request");
    let r = u.ok("command.run", json!({"channel": "#genel", "name": "renk", "options": {"renk": "Kırmızı"}})).await;
    let iid = r["interaction"]["id"].as_i64().unwrap();
    let ev = bot.event("interaction.create").await;
    assert_eq!(ev["options"]["renk"], "r");
    // An ephemeral reply goes only to the person, with buttons that still work.
    bot.ok("interaction.reply", json!({"id": iid, "text": "Yalnızca sen", "ephemeral": true,
        "components": [{"type": "row", "items": [{"type": "button", "id": "tamam", "label": "Tamam", "style": "success"}]}]})).await;
    let e = u.event("message.ephemeral").await;
    assert_eq!(e["message"]["from"], "selam-botu");
    let eid = e["message"]["ephemeral"].as_i64().unwrap();
    a.no_event("message.ephemeral").await;
    u.ok("interaction.click", json!({"ephemeral": eid, "component": "tamam"})).await;
    let ev = bot.event("interaction.create").await;
    assert_eq!((ev["type"].as_str(), ev["component_id"].as_str(), ev["ephemeral_id"].as_i64()), (Some("component"), Some("tamam"), Some(eid)));
    bot.ok("interaction.update", json!({"id": ev["id"], "text": "Tamamlandı", "components": []})).await;
    let e = u.event_where("message.ephemeral", |d| d["message"]["ephemeral"] == eid).await;
    assert_eq!(e["message"]["text"], "Tamamlandı");

    // Deferred: "… düşünüyor", then the follow-up.
    let r = u.ok("command.run", json!({"channel": "#genel", "name": "yavaş"})).await;
    let iid = r["interaction"]["id"].as_i64().unwrap();
    bot.event("interaction.create").await;
    bot.ok("interaction.defer", json!({"id": iid})).await;
    let st = u.event_where("interaction.state", |d| d["id"] == iid).await;
    assert_eq!(st["state"], "deferred");
    tokio::time::sleep(Duration::from_millis(3300)).await;
    bot.ok("interaction.followup", json!({"id": iid, "text": "Hazır"})).await;
    let st = u.event_where("interaction.state", |d| d["id"] == iid).await;
    assert_eq!(st["state"], "done");

    // No answer within 3 seconds: "Bot yanıt vermedi".
    let r = u.ok("command.run", json!({"channel": "#genel", "name": "sessiz"})).await;
    let iid = r["interaction"]["id"].as_i64().unwrap();
    bot.event("interaction.create").await;
    let st = u.event_where("interaction.state", |d| d["id"] == iid).await;
    assert_eq!((st["state"].as_str(), st["error"].as_str()), (Some("failed"), Some("Bot yanıt vermedi")));
    assert_eq!(bot.err("interaction.reply", json!({"id": iid, "text": "geç"})).await, "unknown_interaction");

    // Buttons and select menus under a bot message; a click goes to the bot that sent it.
    let sent = bot
        .ok("msg.send", json!({"target": "#genel", "text": "Oy ver", "components": [
            {"type": "row", "items": [{"type": "button", "id": "evet", "label": "Evet", "style": "primary"}, {"type": "button", "label": "Belge", "style": "link", "url": "https://magnup.com"}]},
            {"type": "row", "items": [{"type": "select", "id": "renk", "options": [{"label": "Kırmızı", "value": "r"}, {"label": "Mavi", "value": "b"}]}]}
        ]}))
        .await;
    let mid = sent["message"]["id"].as_i64().unwrap();
    assert_eq!(bot.err("msg.send", json!({"target": "#genel", "text": "x", "components": [{"type": "row", "items": [{"type": "button", "label": "x"}]}]})).await, "bad_request");
    assert_eq!(u.err("interaction.click", json!({"message": mid, "component": "renk", "values": ["z"]})).await, "bad_request");
    u.ok("interaction.click", json!({"message": mid, "component": "renk", "values": ["b"]})).await;
    let ev = bot.event("interaction.create").await;
    assert_eq!((ev["component_id"].as_str(), ev["values"].clone(), ev["message_id"].as_i64()), (Some("renk"), json!(["b"]), Some(mid)));
    bot.ok("interaction.update", json!({"id": ev["id"], "text": "Mavi seçildi", "embeds": [{"title": "Sonuç", "description": "Mavi"}]})).await;
    let ed = u.event_where("message.edited", |d| d["id"] == mid).await;
    assert_eq!(ed["text"], "Mavi seçildi");
    assert_eq!(ed["extra"]["embeds"][0]["title"], "Sonuç");
    assert_eq!(ed["extra"]["components"][0]["items"][0]["id"], "evet", "components kept");
    // A bot edits its own card-only message.
    bot.ok("msg.edit", json!({"id": mid, "text": "", "embeds": [{"title": "Yalnızca kart"}], "components": []})).await;
    let ed = u.event_where("message.edited", |d| d["id"] == mid).await;
    assert_eq!(ed["text"], "Yalnızca kart");
    assert!(ed["extra"].get("components").is_none());

    // The panel lists bot commands; when the bot is gone its commands say so.
    let http = reqwest::Client::new();
    let p: Value = http.get(format!("{}/api/admin/commands", s.base)).bearer_auth(&a.token).send().await.unwrap().json().await.unwrap();
    let g = p["commands"].as_array().unwrap().iter().find(|c| c["name"] == "gizli").unwrap().clone();
    assert_eq!(g["online"], true);
    assert!(g["default_min_role"].as_i64().is_some());
    drop(bot);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(u.err("command.run", json!({"channel": "#genel", "name": "selam", "text": "Deniz"})).await, "bot_offline");
    // Two bots with the same name: the menu tells them apart.
    let (mut bot2, _) = make_bot(&s, &a, "ikinci", &["#genel"]).await;
    let (mut bot3, _) = make_bot(&s, &a, "ucuncu", &["#genel"]).await;
    bot2.ok("command.register", json!({"commands": [{"name": "hava", "description": "Hava durumu"}]})).await;
    bot3.ok("command.register", json!({"commands": [{"name": "hava", "description": "Hava"}]})).await;
    let l = u.ok("command.list", json!({"channel": "#genel"})).await;
    let shown: Vec<&str> = l["commands"].as_array().unwrap().iter().filter(|c| c["name"] == "hava").map(|c| c["display"].as_str().unwrap()).collect();
    assert_eq!(shown, vec!["hava (ikinci)", "hava (ucuncu)"]);
    u.ok("command.run", json!({"channel": "#genel", "name": "hava", "bot": "ucuncu"})).await;
    let ev = bot3.event("interaction.create").await;
    assert_eq!(ev["name"], "hava");
}

/// The example bots of sdk/ (karar 0047 §4) run against a real server: what the
/// developer documentation shows is what works.
async fn example_bots(lang: &str) {
    let (prog, dir, files) = match lang {
        "python" => ("python3", "sdk/python/examples", ["selam_bot.py", "anket_bot.py", "radyo_bot.py"]),
        _ => ("node", "sdk/js/examples", ["selam-bot.js", "anket-bot.js", "radyo-bot.js"]),
    };
    if std::process::Command::new(prog).arg("--version").output().is_err() {
        eprintln!("{prog} is not installed; skipping the {lang} example bots");
        return;
    }
    if lang == "python" && !std::process::Command::new(prog).args(["-c", "import websockets"]).status().is_ok_and(|s| s.success()) {
        eprintln!("the websockets package is missing; skipping the python example bots");
        return;
    }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let s = start("invite").await;
    let a = s.user("Deniz").await;
    let deniz = magnupd::db::user_by_name(&s.app.db.lock().unwrap(), "Deniz").unwrap().unwrap().id;
    give(&s.app, deniz, "admin");
    let mut u = s.user("Kerem").await;
    // A radio station whose "now playing" the test decides.
    let station = format!("st-{lang}");
    magnupd::api::seed_radio_now(&station, json!({"title": "Kingdom Of Rust", "artist": "Doves"}));
    let http = reqwest::Client::new();
    let r = http
        .post(format!("{}/api/admin/radio", s.base))
        .bearer_auth(&a.token)
        .json(&json!({"stations": [{"id": station, "name": "Frigbo", "url": "https://radyo.example.com/listen/frigbo/radio.mp3"}]}))
        .send().await.unwrap();
    assert_eq!(r.status(), 200);
    let mut kids = Vec::new();
    for (n, f) in files.iter().enumerate() {
        let name = format!("{}-{lang}", ["selam", "anket", "radyo"][n]);
        let r: Value = http
            .post(format!("{}/api/admin/bots", s.base))
            .bearer_auth(&a.token)
            .json(&json!({"username": name, "channels": ["#genel"]}))
            .send().await.unwrap().json().await.unwrap();
        let child = tokio::process::Command::new(prog)
            .arg(root.join(dir).join(f))
            .env("MAGNUP_URL", &s.base)
            .env("MAGNUP_TOKEN", r["token"].as_str().unwrap())
            .env("MAGNUP_CHANNEL", "#genel")
            .env("MAGNUP_POLL", "1")
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        kids.push(child);
    }
    // Wait until all three registered their commands.
    let want = ["selam", "şans", "oylama", "çalan"];
    let mut ok = false;
    for _ in 0..100 {
        let l = u.ok("command.list", json!({"channel": "#genel"})).await;
        let names: Vec<String> = l["commands"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap().to_string()).collect();
        if want.iter().all(|w| names.iter().any(|n| n == w)) {
            ok = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
    assert!(ok, "{lang} example bots did not register their commands");
    let from = |bot: &str| format!("{bot}-{lang}");

    // Radyo botu (first: its announcement comes as soon as it starts); /çalan answers only me.
    let m = u.event_where("message.new", |d| d["message"]["from"] == from("radyo").as_str()).await;
    assert_eq!(m["message"]["text"], "🎵 Şimdi çalıyor: Kingdom Of Rust");
    assert_eq!(m["message"]["extra"]["embeds"][0]["footer"]["text"], "Frigbo");
    u.ok("command.run", json!({"channel": "#genel", "name": "çalan"})).await;
    let eph = u.event("message.ephemeral").await;
    assert_eq!(eph["message"]["extra"]["embeds"][0]["title"], "Kingdom Of Rust");

    // Selam botu.
    u.ok("command.run", json!({"channel": "#genel", "name": "selam"})).await;
    let m = u.event_where("message.new", |d| d["message"]["from"] == from("selam").as_str()).await;
    assert_eq!(m["message"]["text"], "Selam @Kerem! 👋");
    u.ok("command.run", json!({"channel": "#genel", "name": "şans", "text": "6"})).await;
    let m = u.event_where("message.new", |d| d["message"]["from"] == from("selam").as_str()).await;
    let mid = m["message"]["id"].as_i64().unwrap();
    assert!(m["message"]["extra"]["embeds"][0]["title"].as_str().unwrap().starts_with("🎲 "));
    assert_eq!(m["message"]["extra"]["components"][0]["items"][0]["id"], "zar:6");
    u.ok("interaction.click", json!({"message": mid, "component": "zar:6"})).await;
    let e = u.event_where("message.edited", |d| d["id"] == mid).await;
    assert_eq!(e["extra"]["embeds"][0]["footer"]["text"], "Kerem attı");
    let sent = u.ok("msg.send", json!({"target": "#genel", "text": "!ping"})).await;
    let m = u.event_where("message.new", |d| d["message"]["text"] == "pong 🏓").await;
    assert_eq!(m["message"]["reply_to"], sent["message"]["id"]);

    // Anket botu.
    u.ok("command.run", json!({"channel": "#genel", "name": "oylama", "options": {"soru": "Pizza mı?", "seçenekler": "Evet | Hayır"}})).await;
    let m = u.event_where("message.new", |d| d["message"]["from"] == from("anket").as_str()).await;
    let mid = m["message"]["id"].as_i64().unwrap();
    assert_eq!(m["message"]["extra"]["embeds"][0]["title"], "📊 Pizza mı?");
    let first = m["message"]["extra"]["components"][0]["items"][0]["id"].as_str().unwrap().to_string();
    u.ok("interaction.click", json!({"message": mid, "component": first})).await;
    let e = u.event_where("message.edited", |d| d["id"] == mid).await;
    assert_eq!(e["extra"]["embeds"][0]["fields"][0]["value"], "██████████ 1 oy");
    let eph = u.event("message.ephemeral").await;
    assert_eq!(eph["message"]["text"], "Oyun kaydedildi: Evet");

    drop(kids);
}

#[tokio::test]
async fn example_bots_python() {
    example_bots("python").await;
}

#[tokio::test]
async fn example_bots_js() {
    example_bots("js").await;
}

/// The bot documents show exactly the example bots the tests above run
/// (`python3 tools/bot-ornekleri.py` copies them in).
#[test]
fn bot_docs_show_the_tested_examples() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for doc in ["docs/BOT-API.md", "docs/BOT-API.en.md"] {
        let text = std::fs::read_to_string(root.join(doc)).unwrap();
        for ex in ["sdk/python/examples/selam_bot.py", "sdk/python/examples/anket_bot.py", "sdk/python/examples/radyo_bot.py", "sdk/js/examples/selam-bot.js", "sdk/js/examples/anket-bot.js", "sdk/js/examples/radyo-bot.js"] {
            let code = std::fs::read_to_string(root.join(ex)).unwrap();
            assert!(text.contains(code.trim_end()), "{doc} does not show the current {ex}: run python3 tools/bot-ornekleri.py");
        }
    }
}

// ------------------------------------------------------------------ security and privacy (karar 0048 §G)

/// Disappearing messages: who may set the timer, the system line, expiry on the server
/// (files and search too), expiring history chunks; retention with pinned messages and
/// live threads kept, per-channel overrides, the panel page and the audit log.
#[tokio::test]
async fn disappearing_messages_and_retention() {
    let s = start("open").await;
    let mut ayse = s.user("Ayse").await; // first account: the owner
    let mut cem = s.user("Cem").await;
    let http = reqwest::Client::new();

    assert_eq!(cem.err("conv.disappear", json!({"target": "#genel", "seconds": 300})).await, "forbidden");
    assert_eq!(ayse.err("conv.disappear", json!({"target": "#genel", "seconds": 42})).await, "bad_request");
    let r = ayse.ok("conv.disappear", json!({"target": "#genel", "seconds": 300})).await;
    assert_eq!(r["disappear"], 300);
    let sys = cem.event_where("message.new", |d| d["message"]["extra"]["system"]["kind"] == "disappear").await;
    assert_eq!(sys["message"]["extra"]["system"]["seconds"], 300);
    assert!(sys["message"]["expires"].is_null(), "the notice itself stays");
    let ev = cem.event("conv.settings").await;
    assert_eq!((ev["target"].as_str(), ev["disappear"].as_i64(), ev["by"].as_str()), (Some("#genel"), Some(300), Some("Ayse")));
    assert_eq!(cem.ok("conv.settings", json!({"target": "#genel"})).await["disappear"], 300);

    // A message in the channel gets its expiry, with a file.
    let png = {
        let mut v = Vec::new();
        image::RgbaImage::from_pixel(4, 4, image::Rgba([1, 2, 3, 255])).write_to(&mut std::io::Cursor::new(&mut v), image::ImageFormat::Png).unwrap();
        v
    };
    let up: Value = http.post(format!("{}/api/upload", s.base)).bearer_auth(&ayse.token).header("content-type", "image/png").body(png).send().await.unwrap().json().await.unwrap();
    let att = up["attachment"]["id"].as_str().unwrap().to_string();
    let m = ayse.ok("msg.send", json!({"target": "#genel", "text": "uçacak zürafa", "attachments": [att]})).await["message"].clone();
    let id = m["id"].as_i64().unwrap();
    assert_eq!(m["expires"].as_i64().unwrap() - m["ts"].as_i64().unwrap(), 300_000);
    let path: String = s.app.db.lock().unwrap().query_row("SELECT path FROM attachments WHERE id = ?1", [&att], |r| r.get(0)).unwrap();
    assert!(s.app.files_dir().join(&path).exists());
    assert_eq!(ayse.ok("msg.search", json!({"query": "zürafa"})).await["messages"].as_array().unwrap().len(), 1);

    // Private conversations: either person.
    let r = cem.ok("conv.disappear", json!({"target": "@Ayse", "seconds": 3600})).await;
    assert_eq!(r["disappear"], 3600);
    let ev = ayse.event_where("conv.settings", |d| d["target"] == "@Cem").await;
    assert_eq!(ev["disappear"], 3600);
    let dm = ayse.ok("msg.send", json!({"target": "@Cem", "text": "gizli"})).await["message"].clone();
    assert!(dm["expires"].as_i64().is_some());

    // Time is up: deleted for good and everyone hears it.
    s.app.db.lock().unwrap().execute("UPDATE messages SET expires = 1 WHERE id = ?1", [id]).unwrap();
    magnupd::api::run_due(&s.app);
    let gone = cem.event_where("message.deleted", |d| d["id"] == id).await;
    assert_eq!(gone["expired"], true);
    assert!(magnupd::db::message_by_id(&s.app.db.lock().unwrap(), id).unwrap().is_none());
    assert!(!s.app.files_dir().join(&path).exists(), "the file goes too");
    assert!(ayse.ok("msg.search", json!({"query": "zürafa"})).await["messages"].as_array().unwrap().is_empty());
    let h = ayse.ok("msg.history", json!({"target": "#genel"})).await;
    assert!(!h["messages"].as_array().unwrap().iter().any(|x| x["id"] == id));
    ayse.ok("conv.disappear", json!({"target": "#genel", "seconds": 0})).await;
    let later = ayse.ok("msg.send", json!({"target": "#genel", "text": "kalıcı"})).await;
    assert!(later["message"]["expires"].is_null());

    // History-backup chunks of disappearing messages expire with them.
    let key = |c: char| -> String { format!("{}=", c.to_string().repeat(43)) };
    ayse.ok("e2ee.setup", json!({"key": key('A'), "backup": "{}", "sign": key('X')})).await;
    ayse.ok("e2ee.history.put", json!({"id": "parca-000000000001", "data": "QUJD"})).await;
    ayse.ok("e2ee.history.put", json!({"id": "parca-000000000002", "data": "REVG", "expires": magnupd::util::now_ms() - 1})).await;
    magnupd::api::run_due(&s.app);
    let l = ayse.ok("e2ee.history.list", json!({})).await;
    assert_eq!(l["chunks"].as_array().unwrap().len(), 1);
    assert_eq!(l["chunks"][0]["id"], "parca-000000000001");

    // Retention: old messages go, pinned ones and live threads stay.
    let old = magnupd::util::now_ms() - 40 * 86_400_000;
    let (genel, eski, pinned, root, arsiv_old) = {
        let c = s.app.db.lock().unwrap();
        let genel = magnupd::db::channel_by_name(&c, "#genel").unwrap().unwrap().id;
        let uid = magnupd::db::user_by_name(&c, "Cem").unwrap().unwrap().id;
        let conv = magnupd::db::Conv::Channel(genel);
        let eski = magnupd::db::insert_message(&c, conv, uid, "çok eski kelebek", None, old).unwrap();
        let pinned = magnupd::db::insert_message(&c, conv, uid, "sabit", None, old).unwrap();
        magnupd::db::set_pinned(&c, pinned, Some(uid), old).unwrap();
        let root = magnupd::db::insert_message(&c, conv, uid, "eski konu", None, old).unwrap();
        magnupd::db::insert_message_in(&c, conv, uid, "yeni yanıt", None, Some(root), magnupd::util::now_ms()).unwrap();
        let arsiv = magnupd::db::insert_channel(&c, "#arsiv", "text", old).unwrap();
        let arsiv_old = magnupd::db::insert_message(&c, magnupd::db::Conv::Channel(arsiv), uid, "arşivde", None, old).unwrap();
        (genel, eski, pinned, root, arsiv_old)
    };
    let _ = genel;
    let r = http.post(format!("{}/api/admin/retention", s.base)).bearer_auth(&cem.token).json(&json!({"days": 30})).send().await.unwrap();
    assert_eq!(r.status(), 403);
    let r = http.post(format!("{}/api/admin/retention", s.base)).bearer_auth(&ayse.token).json(&json!({"days": 31})).send().await.unwrap();
    assert_eq!(r.status(), 400);
    let v: Value = http
        .post(format!("{}/api/admin/retention", s.base))
        .bearer_auth(&ayse.token)
        .json(&json!({"days": 30, "dms": false, "channels": {"#arsiv": 0}}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(v["days"], 30);
    let arsiv = v["channels"].as_array().unwrap().iter().find(|c| c["name"] == "#arsiv").unwrap().clone();
    assert_eq!((arsiv["days"].as_i64(), arsiv["effective"].as_i64()), (Some(0), Some(0)));
    let st = cem.ok("conv.settings", json!({"target": "#genel"})).await;
    assert_eq!((st["retention_days"].as_i64(), st["retention_source"].as_str()), (Some(30), Some("server")));
    assert_eq!(cem.ok("conv.settings", json!({"target": "@Ayse"})).await["retention_days"], 0, "private chats are not included");
    magnupd::api::run_due(&s.app);
    {
        let c = s.app.db.lock().unwrap();
        assert!(magnupd::db::message_by_id(&c, eski).unwrap().is_none());
        assert!(magnupd::db::message_by_id(&c, pinned).unwrap().is_some(), "pinned stays");
        assert!(magnupd::db::message_by_id(&c, root).unwrap().is_some(), "a thread with new replies stays");
        assert!(magnupd::db::message_by_id(&c, arsiv_old).unwrap().is_some(), "#arsiv keeps everything");
    }
    assert!(ayse.ok("msg.search", json!({"query": "kelebek"})).await["messages"].as_array().unwrap().is_empty());
    magnupd::api::run_due(&s.app); // nothing left: the cleanup is written to the audit log
    let au: Value = http.get(format!("{}/api/admin/audit?action=retention.prune", s.base)).bearer_auth(&ayse.token).send().await.unwrap().json().await.unwrap();
    assert_eq!(au["entries"][0]["data"]["messages"], 1);
    let au: Value = http.get(format!("{}/api/admin/audit?action=retention.update", s.base)).bearer_auth(&ayse.token).send().await.unwrap().json().await.unwrap();
    assert_eq!(au["entries"].as_array().unwrap().len(), 1);
    let v: Value = http.get(format!("{}/api/admin/retention", s.base)).bearer_auth(&ayse.token).send().await.unwrap().json().await.unwrap();
    assert_eq!(v["last_prune"]["data"]["messages"], 1);
    assert_eq!(v["can_edit"], true);
}

/// Session repair: a device that cannot open its envelope asks again; only the sender's
/// devices hear it, and only the sender can answer, for that one device; rate limited.
#[tokio::test]
async fn e2ee_key_signature_is_checked_kept_and_dropped_with_the_key() {
    use base64::Engine;
    use magnup_proto::nearby as nb;
    let std = base64::engine::general_purpose::STANDARD;
    let s = start("open").await;
    let mut a = s.user("Asli").await;
    let mut b = s.user("Baran").await;
    let seed = [7u8; 32];
    let sign = std.encode(nb::unb64(&nb::public_of(&seed).unwrap()).unwrap());
    let ksig_of = |k: [u8; 32]| {
        let mut msg = b"magnup-key-v1".to_vec();
        msg.extend_from_slice(&k);
        std.encode(nb::unb64(&nb::sign_with(&seed, &msg).unwrap()).unwrap())
    };
    let (key, ksig) = (std.encode([5u8; 32]), ksig_of([5u8; 32]));
    // A signature that is not the signing key's over this key is refused.
    assert_eq!(a.err("e2ee.setup", json!({"key": key, "backup": "{}", "sign": sign, "ksig": std.encode([1u8; 64])})).await, "bad_request");
    assert_eq!(a.err("e2ee.setup", json!({"key": key, "backup": "{}", "sign": sign, "ksig": ksig_of([6u8; 32])})).await, "bad_request");
    assert_eq!(a.err("e2ee.setup", json!({"key": key, "backup": "{}", "ksig": ksig})).await, "bad_request");
    a.ok("e2ee.setup", json!({"key": key, "backup": "{}", "sign": sign, "ksig": ksig})).await;
    let ev = b.event_where("e2ee.key", |d| d["user"] == "Asli").await;
    assert_eq!(ev["ksig"], ksig);
    let k = b.ok("e2ee.keys", json!({"users": ["Asli"]})).await;
    assert_eq!(k["ksig"]["Asli"], ksig);
    let d = b.ok("e2ee.devices", json!({"users": ["Asli"]})).await;
    assert_eq!(d["users"]["Asli"]["ksig"], ksig);
    let mine = a.ok("e2ee.backup", json!({"v": 2})).await;
    assert_eq!(mine["ksig"], ksig);
    // A new passphrase (same key, an app that does not send it) keeps it.
    a.ok("e2ee.setup", json!({"key": key, "backup": r#"{"v":1}"#, "sign": sign})).await;
    assert_eq!(b.ok("e2ee.keys", json!({"users": ["Asli"]})).await["ksig"]["Asli"], ksig);
    // A new key without a signature: the old signature goes with the old key.
    a.ok("e2ee.setup", json!({"key": std.encode([6u8; 32]), "backup": "{}", "sign": sign, "replace": true, "password": "parola123"})).await;
    assert!(b.ok("e2ee.keys", json!({"users": ["Asli"]})).await["ksig"]["Asli"].is_null());
}

#[tokio::test]
async fn e2ee_session_repair_relay() {
    let s = start("open").await;
    let mut a = s.user("Asli").await;
    let mut b = s.user("Baran").await;
    let mut c = s.user("Ceren").await;
    let key = |ch: char| -> String { format!("{}=", ch.to_string().repeat(43)) };
    let sig = |ch: char| -> String { format!("{}==", ch.to_string().repeat(86)) };
    let dev = |id: &str, ik: char| json!({"id": id, "ik": key(ik), "sk": key('S'), "cert": sig('C'), "spk": {"id": 7, "pub": key('P'), "sig": sig('G')}, "otks": []});
    for (cl, k, d, ik) in [(&mut a, 'X', "asli-telefon-0001", 'I'), (&mut b, 'Y', "baran-masaustu-01", 'K'), (&mut c, 'Z', "ceren-telefon-001", 'L')] {
        cl.ok("e2ee.setup", json!({"key": key(k), "backup": "{}", "sign": key(k)})).await;
        cl.ok("e2ee.device.publish", dev(d, ik)).await;
    }
    let env = |devs: &[&str]| -> Value {
        let mut e = serde_json::Map::new();
        for d in devs {
            e.insert(d.to_string(), json!({"k": key('R'), "p": 0, "i": 0, "c": "Y2lwaGVy"}));
        }
        Value::Object(e)
    };
    let p = json!({"v": 2, "d": "baran-masaustu-01", "n": "bm9uY2Vub25jZQ==", "c": "Ym9keQ==", "e": env(&["asli-telefon-0001"])});
    let id = b.ok("msg.send", json!({"target": "@Asli", "e2ee": p})).await["message"]["id"].as_i64().unwrap();

    // Not my device, not in the message, not my conversation: refused.
    assert_eq!(a.err("e2ee.repair", json!({"id": id, "device": "baran-masaustu-01"})).await, "bad_request");
    assert_eq!(c.err("e2ee.repair", json!({"id": id, "device": "ceren-telefon-001"})).await, "not_found");
    a.ok("e2ee.repair", json!({"id": id, "device": "asli-telefon-0001"})).await;
    let rq = b.event("e2ee.repair").await;
    assert_eq!((rq["id"].as_i64(), rq["device"].as_str(), rq["user"].as_str(), rq["sender"].as_str(), rq["target"].as_str()), (Some(id), Some("asli-telefon-0001"), Some("Asli"), Some("baran-masaustu-01"), Some("@Asli")));
    a.ok("e2ee.repair", json!({"id": id, "device": "asli-telefon-0001"})).await;
    a.ok("e2ee.repair", json!({"id": id, "device": "asli-telefon-0001"})).await;
    assert_eq!(a.err("e2ee.repair", json!({"id": id, "device": "asli-telefon-0001"})).await, "rate_limited");
    // A channel message cannot be repaired.
    let ch = a.ok("msg.send", json!({"target": "#genel", "text": "açık"})).await["message"]["id"].as_i64().unwrap();
    assert_eq!(a.err("e2ee.repair", json!({"id": ch, "device": "asli-telefon-0001"})).await, "bad_request");

    // The answer: one envelope for that device, from the sender only.
    let again = json!({"v": 2, "d": "baran-masaustu-01", "n": "eWVuaW5vbmNl", "c": "Ym9keQ==", "e": env(&["asli-telefon-0001"])});
    assert_eq!(a.err("e2ee.resend", json!({"id": id, "device": "asli-telefon-0001", "e2ee": again})).await, "forbidden");
    let two = json!({"v": 2, "d": "baran-masaustu-01", "n": "eWVuaW5vbmNl", "c": "Ym9keQ==", "e": env(&["asli-telefon-0001", "baran-masaustu-01"])});
    assert_eq!(b.err("e2ee.resend", json!({"id": id, "device": "asli-telefon-0001", "e2ee": two})).await, "bad_request");
    let stranger = json!({"v": 2, "d": "baran-masaustu-01", "n": "eWVuaW5vbmNl", "c": "Ym9keQ==", "e": env(&["ceren-telefon-001"])});
    assert_eq!(b.err("e2ee.resend", json!({"id": id, "device": "ceren-telefon-001", "e2ee": stranger})).await, "bad_request");
    b.ok("e2ee.resend", json!({"id": id, "device": "asli-telefon-0001", "e2ee": again})).await;
    let got = a.event("e2ee.resent").await;
    assert_eq!((got["id"].as_i64(), got["device"].as_str(), got["e2ee"]["n"].as_str(), got["target"].as_str()), (Some(id), Some("asli-telefon-0001"), Some("eWVuaW5vbmNl"), Some("@Baran")));
    c.no_event("e2ee.resent").await;
    // It stays with the message (the history shows it to that device later).
    let h = a.ok("msg.history", json!({"target": "@Baran"})).await;
    let m = h["messages"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap().clone();
    assert_eq!(m["extra"]["e2ee"]["r"]["asli-telefon-0001"]["n"], "eWVuaW5vbmNl");
    assert_eq!(m["extra"]["e2ee"]["n"], "bm9uY2Vub25jZQ==", "the original stays");
}

// A tiny software authenticator for the passkey test: CBOR, an EC2 key, signatures.
mod soft_key {
    use base64::Engine;
    use p256::ecdsa::{signature::Signer, Signature, SigningKey};
    use serde_json::{json, Value};
    use sha2::{Digest, Sha256};

    pub fn b64(b: &[u8]) -> String {
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
    }

    fn head(out: &mut Vec<u8>, major: u8, n: u64) {
        let m = major << 5;
        match n {
            0..=23 => out.push(m | n as u8),
            24..=0xff => out.extend([m | 24, n as u8]),
            _ => {
                out.push(m | 25);
                out.extend((n as u16).to_be_bytes());
            }
        }
    }
    fn int(out: &mut Vec<u8>, v: i64) {
        if v >= 0 { head(out, 0, v as u64) } else { head(out, 1, (-1 - v) as u64) }
    }
    fn bytes(out: &mut Vec<u8>, b: &[u8]) {
        head(out, 2, b.len() as u64);
        out.extend(b);
    }
    fn text(out: &mut Vec<u8>, t: &str) {
        head(out, 3, t.len() as u64);
        out.extend(t.as_bytes());
    }

    pub struct Key {
        pub sk: SigningKey,
        pub id: Vec<u8>,
        pub count: u32,
        /// The account's user handle, kept from `create` (a discoverable credential).
        pub handle: Vec<u8>,
    }

    impl Key {
        pub fn new() -> Key {
            Key { sk: SigningKey::random(&mut p256::elliptic_curve::rand_core::OsRng), id: (0..32).map(|i| i as u8 ^ 0x5a).collect(), count: 0, handle: Vec::new() }
        }

        fn client_data(kind: &str, challenge: &str, origin: &str) -> Vec<u8> {
            json!({"type": kind, "challenge": challenge, "origin": origin, "crossOrigin": false}).to_string().into_bytes()
        }

        /// `navigator.credentials.create()` for these options.
        pub fn create(&mut self, options: &Value, origin: &str) -> Value {
            let pk = &options["publicKey"];
            let rp = pk["rp"]["id"].as_str().unwrap();
            if let Some(h) = pk["user"]["id"].as_str() {
                self.handle = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(h).unwrap();
            }
            let cd = Self::client_data("webauthn.create", pk["challenge"].as_str().unwrap(), origin);
            let point = self.sk.verifying_key().to_encoded_point(false);
            let mut cose = Vec::new();
            head(&mut cose, 5, 5);
            int(&mut cose, 1);
            int(&mut cose, 2);
            int(&mut cose, 3);
            int(&mut cose, -7);
            int(&mut cose, -1);
            int(&mut cose, 1);
            int(&mut cose, -2);
            bytes(&mut cose, point.x().unwrap());
            int(&mut cose, -3);
            bytes(&mut cose, point.y().unwrap());
            let mut auth = Sha256::digest(rp.as_bytes()).to_vec();
            auth.push(0x45); // UP | UV | AT
            auth.extend(self.count.to_be_bytes());
            auth.extend([0u8; 16]);
            auth.extend((self.id.len() as u16).to_be_bytes());
            auth.extend(&self.id);
            auth.extend(cose);
            let mut att = Vec::new();
            head(&mut att, 5, 3);
            text(&mut att, "fmt");
            text(&mut att, "none");
            text(&mut att, "attStmt");
            head(&mut att, 5, 0);
            text(&mut att, "authData");
            bytes(&mut att, &auth);
            json!({"id": b64(&self.id), "rawId": b64(&self.id), "type": "public-key", "extensions": {},
                   "response": {"attestationObject": b64(&att), "clientDataJSON": b64(&cd)}})
        }

        /// `navigator.credentials.get()` for these options.
        pub fn get(&mut self, options: &Value, origin: &str) -> Value {
            let pk = &options["publicKey"];
            let rp = pk["rpId"].as_str().unwrap();
            let cd = Self::client_data("webauthn.get", pk["challenge"].as_str().unwrap(), origin);
            self.count += 1;
            let mut auth = Sha256::digest(rp.as_bytes()).to_vec();
            auth.push(0x05); // UP | UV
            auth.extend(self.count.to_be_bytes());
            let mut signed = auth.clone();
            signed.extend(Sha256::digest(&cd));
            let sig: Signature = self.sk.sign(&signed);
            json!({"id": b64(&self.id), "rawId": b64(&self.id), "type": "public-key", "extensions": {},
                   "response": {"authenticatorData": b64(&auth), "clientDataJSON": b64(&cd), "signature": b64(sig.to_der().as_bytes()), "userHandle": null}})
        }

        /// `navigator.credentials.get()` without a name: the answer carries the user handle.
        pub fn get_discoverable(&mut self, options: &Value, origin: &str) -> Value {
            let mut v = self.get(options, origin);
            v["response"]["userHandle"] = json!(b64(&self.handle));
            v
        }
    }
}

/// Passkeys: none without a domain; adding one asks for the password; a passkey logs in
/// without a password, stands in for the two-step code, works in the panel; answers for
/// another challenge or a wrong origin are refused; Android's assetlinks.json.
#[tokio::test]
async fn passkeys_login_second_step_and_panel() {
    // On a bare IP address WebAuthn does not work: nothing offered.
    let ip = start("open").await;
    let mut x = ip.user("Ipli").await;
    let info: Value = reqwest::get(format!("{}/api/info", ip.base)).await.unwrap().json().await.unwrap();
    assert!(!info["features"].as_array().unwrap().iter().any(|f| f == "passkeys"));
    assert_eq!(x.ok("account.passkey.list", json!({})).await["available"], false);
    assert_eq!(x.err("account.passkey.begin", json!({"password": "parola123"})).await, "forbidden");

    // localhost counts as a domain (development).
    let dir = tempfile::tempdir().unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let origin = format!("http://localhost:{port}");
    let cfg = Config { name: "Yerel".into(), public_url: origin.clone(), data_dir: dir.path().to_path_buf(), registration: "open".into(), skip_setup: true, ..Config::default() };
    let app = App::open(cfg).unwrap();
    let router = magnupd::router(app.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let s = Server { app, base: format!("http://127.0.0.1:{port}"), _dir: dir };
    let info: Value = reqwest::get(format!("{}/api/info", s.base)).await.unwrap().json().await.unwrap();
    assert!(info["features"].as_array().unwrap().iter().any(|f| f == "passkeys"));
    let mut deniz = s.user("Deniz").await;
    let mut ece = s.user("Ece").await;

    assert_eq!(deniz.err("account.passkey.begin", json!({"password": "yanlış-parola"})).await, "unauthorized");
    let mut key = soft_key::Key::new();
    let b = deniz.ok("account.passkey.begin", json!({"password": "parola123"})).await;
    assert_eq!(b["options"]["publicKey"]["rp"]["id"], "localhost");
    assert_eq!(b["options"]["publicKey"]["authenticatorSelection"]["userVerification"], "required");
    // A wrong origin is refused, and the request is used up.
    let bad = key.create(&b["options"], "http://evil.example");
    assert_eq!(deniz.err("account.passkey.finish", json!({"challenge": b["challenge"], "credential": bad})).await, "bad_request");
    let b = deniz.ok("account.passkey.begin", json!({"password": "parola123"})).await;
    let cred = key.create(&b["options"], &origin);
    let r = deniz.ok("account.passkey.finish", json!({"challenge": b["challenge"], "credential": cred, "name": "Telefonum"})).await;
    assert_eq!(r["passkey"]["name"], "Telefonum");
    let pid = r["passkey"]["id"].as_str().unwrap().to_string();
    assert_eq!(deniz.ok("account.status", json!({})).await["passkeys"], 1);
    // Ece cannot finish Deniz's ceremony.
    let b = deniz.ok("account.passkey.begin", json!({"password": "parola123"})).await;
    assert_eq!(ece.err("account.passkey.finish", json!({"challenge": b["challenge"], "credential": key.create(&b["options"], &origin)})).await, "bad_request");

    // Logging in with the passkey alone.
    let mut c = s.client().await;
    assert_eq!(c.err("auth.passkey.begin", json!({"login": "Ece"})).await, "not_found");
    let b = c.ok("auth.passkey.begin", json!({"login": "Deniz"})).await;
    assert_eq!(b["options"]["publicKey"]["userVerification"], "required");
    let answer = key.get(&b["options"], &origin);
    // Under someone else's name it does not count.
    assert_eq!(c.err("auth.login", json!({"login": "Ece", "passkey": {"challenge": b["challenge"], "credential": answer}})).await, "unauthorized");
    let b = c.ok("auth.passkey.begin", json!({"login": "deniz@test.dev"})).await;
    let answer = key.get(&b["options"], &origin);
    let r = c.ok("auth.login", json!({"login": "deniz@test.dev", "passkey": {"challenge": b["challenge"], "credential": answer.clone()}, "device": "Tarayıcı"})).await;
    assert_eq!(r["user"]["username"], "Deniz");
    c.event("ready").await;
    // The same answer cannot be used twice.
    let mut c2 = s.client().await;
    assert_eq!(c2.err("auth.login", json!({"login": "Deniz", "passkey": {"challenge": b["challenge"], "credential": answer}})).await, "expired");

    // With two-step login on, the passkey stands in for the code.
    let setup = deniz.ok("account.2fa.setup", json!({})).await;
    let secret = setup["secret"].as_str().unwrap().to_string();
    deniz.ok("account.2fa.enable", json!({"password": "parola123", "code": totp_now(&secret)})).await;
    let mut c3 = s.client().await;
    assert_eq!(c3.err("auth.login", json!({"login": "Deniz", "password": "parola123"})).await, "totp_required");
    let b = c3.ok("auth.passkey.begin", json!({"login": "Deniz"})).await;
    let answer = key.get(&b["options"], &origin);
    c3.ok("auth.login", json!({"login": "Deniz", "password": "parola123", "passkey": {"challenge": b["challenge"], "credential": answer}})).await;

    // The panel: a passkey login, and the list of one's passkeys.
    let http = reqwest::Client::new();
    let b: Value = http.post(format!("{}/api/admin/passkey/begin", s.base)).json(&json!({"login": "Deniz"})).send().await.unwrap().json().await.unwrap();
    let answer = key.get(&b["options"], &origin);
    let r: Value = http
        .post(format!("{}/api/admin/login", s.base))
        .json(&json!({"login": "Deniz", "passkey": {"challenge": b["challenge"], "credential": answer}}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let token = r["token"].as_str().expect("panel token").to_string();
    let l: Value = http.get(format!("{}/api/admin/passkeys", s.base)).bearer_auth(&token).send().await.unwrap().json().await.unwrap();
    assert_eq!(l["passkeys"][0]["name"], "Telefonum");
    assert!(l["passkeys"][0]["last_used"].as_i64().is_some());
    assert_eq!(l["rp_id"], "localhost");

    // Android: assetlinks.json lists the allowed signing certificates.
    let al: Value = reqwest::get(format!("{}/.well-known/assetlinks.json", s.base)).await.unwrap().json().await.unwrap();
    if magnupd::passkeys::MAGNUP_ANDROID_CERTS.is_empty() {
        assert_eq!(al, json!([]));
    }
    let fp = "b0:1a:2c:3d:4e:5f:60:71:82:93:a4:b5:c6:d7:e8:f9:0a:1b:2c:3d:4e:5f:60:71:82:93:a4:b5:c6:d7:e8:f9";
    let r = http.post(format!("{}/api/admin/passkeys/android", s.base)).bearer_auth(&token).json(&json!({"certs": ["kısa"]})).send().await.unwrap();
    assert_eq!(r.status(), 400);
    http.post(format!("{}/api/admin/passkeys/android", s.base)).bearer_auth(&token).json(&json!({"certs": [fp]})).send().await.unwrap();
    let al: Value = reqwest::get(format!("{}/.well-known/assetlinks.json", s.base)).await.unwrap().json().await.unwrap();
    assert_eq!(al[0]["target"]["package_name"], "com.magnup.app");
    assert!(al[0]["target"]["sha256_cert_fingerprints"].as_array().unwrap().iter().any(|x| x == &fp.to_uppercase()));

    // Removing it: the passkey no longer logs in.
    deniz.ok("account.passkey.delete", json!({"id": pid})).await;
    let mut c4 = s.client().await;
    assert_eq!(c4.err("auth.passkey.begin", json!({"login": "Deniz"})).await, "not_found");
}

// ------------------------------------------------------------------ community (karar 0048 §D)

/// A server with changes to its configuration (the directory tests).
async fn community_start(f: impl FnOnce(&mut Config)) -> Server {
    let dir = tempfile::tempdir().unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let mut cfg = Config {
        name: "Test".into(),
        public_url: format!("http://{addr}"),
        data_dir: dir.path().to_path_buf(),
        registration: "open".into(),
        skip_setup: true,
        ..Config::default()
    };
    f(&mut cfg);
    let app = App::open(cfg).unwrap();
    let router = magnupd::router(app.clone()).into_make_service_with_connect_info::<std::net::SocketAddr>();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    Server { app, base: format!("http://{addr}"), _dir: dir }
}

async fn community_panel(s: &Server, token: &str, method: &str, path: &str, body: Value) -> (u16, Value) {
    let http = reqwest::Client::new();
    let url = format!("{}{path}", s.base);
    let req = match method {
        "GET" => http.get(url),
        "DELETE" => http.delete(url),
        _ => http.post(url).json(&body),
    };
    let r = req.bearer_auth(token).send().await.unwrap();
    let status = r.status().as_u16();
    (status, r.json().await.unwrap_or(json!({})))
}

/// Personal and server templates, and `/snippet`.
#[tokio::test]
async fn community_templates() {
    let s = start("open").await;
    let mut owner = s.user("Deniz").await;
    let mut ece = s.user("Ece").await;
    let r = ece.ok("template.create", json!({"scope": "personal", "name": "selam", "text": "Merhaba, hoş geldin! 👋"})).await;
    assert_eq!(r["template"]["scope"], "personal");
    assert_eq!(r["can_manage"], false);
    assert_eq!(ece.err("template.create", json!({"name": "SELAM", "text": "x"})).await, "conflict");
    assert_eq!(ece.err("template.create", json!({"name": "iki kelime", "text": "x"})).await, "bad_request");
    assert_eq!(ece.err("template.create", json!({"scope": "server", "name": "kurallar", "text": "x"})).await, "forbidden");
    let r = owner.ok("template.create", json!({"scope": "server", "name": "kurallar", "text": "Lütfen #kurallar kanalını oku."})).await;
    let sid = r["template"]["id"].as_i64().unwrap();
    ece.event_where("templates.changed", |d| d["scope"] == "server").await;
    let l = ece.ok("template.list", json!({})).await;
    assert_eq!(l["personal"].as_array().unwrap().len(), 1);
    assert_eq!(l["server"][0]["name"], "kurallar");
    // Ece cannot change the server's, nor see someone else's.
    assert_eq!(ece.err("template.update", json!({"id": sid, "text": "y"})).await, "forbidden");
    let mine = l["personal"][0]["id"].as_i64().unwrap();
    assert_eq!(owner.err("template.delete", json!({"id": mine})).await, "not_found");
    // /snippet sends one; a prefix is enough when it is the only match; without a name it lists.
    let r = ece.ok("command.run", json!({"channel": "#genel", "name": "snippet", "text": "sel"})).await;
    assert_eq!(r["message"]["text"], "Merhaba, hoş geldin! 👋");
    let r = ece.ok("command.run", json!({"channel": "#genel", "name": "snippet", "text": "kurallar"})).await;
    assert_eq!(r["message"]["text"], "Lütfen #kurallar kanalını oku.");
    ece.ok("command.run", json!({"channel": "#genel", "name": "snippet"})).await;
    let eph = ece.event("message.ephemeral").await;
    assert_eq!(eph["message"]["extra"]["embeds"][0]["fields"].as_array().unwrap().len(), 2);
    let r = ece.call("command.run", json!({"channel": "#genel", "name": "snippet", "text": "yok"})).await;
    assert!(r["err"]["msg"].as_str().unwrap().contains("kalıp yok"));
    ece.ok("template.update", json!({"id": mine, "name": "merhaba", "text": "Selamlar"})).await;
    ece.ok("template.delete", json!({"id": mine})).await;
    assert!(ece.ok("template.list", json!({})).await["personal"].as_array().unwrap().is_empty());
}

/// Recurring events: a weekly series, one occurrence changed or cancelled on its own, the
/// later ones moved, the first one removed (the rule moves on), the whole series removed.
#[tokio::test]
async fn community_recurring_events() {
    let s = start("open").await;
    let mut owner = s.user("Deniz").await;
    let week = 7 * 86_400_000i64;
    let start_at = magnupd::util::now_ms() + 86_400_000;
    let r = owner
        .ok("event.create", json!({"title": "Okey gecesi", "starts": start_at, "ends": start_at + 7_200_000, "recur": {"freq": "weekly", "count": 4}, "tz": 180}))
        .await;
    let evs = r["events"].as_array().unwrap().clone();
    assert_eq!(evs.len(), 4);
    let ids: Vec<i64> = evs.iter().map(|e| e["id"].as_i64().unwrap()).collect();
    assert_eq!(evs[1]["starts"].as_i64().unwrap() - evs[0]["starts"].as_i64().unwrap(), week);
    assert_eq!(evs[3]["ends"].as_i64().unwrap() - evs[3]["starts"].as_i64().unwrap(), 7_200_000);
    assert_eq!(evs[2]["series"], ids[0]);
    assert_eq!(evs[2]["recur"]["freq"], "weekly");
    assert_eq!(evs[2]["occurrence"], 3);
    assert_eq!(evs[2]["occurrences"], 4);
    assert_eq!(owner.err("event.create", json!({"title": "x", "starts": start_at, "recur": {"freq": "weekly"}})).await, "bad_request");
    // One occurrence on its own: a new title and an hour later.
    let r = owner.ok("event.update", json!({"id": ids[1], "title": "Özel okey gecesi", "starts": evs[1]["starts"].as_i64().unwrap() + 3_600_000})).await;
    assert_eq!(r["event"]["detached"], true);
    assert_eq!(r["events"].as_array().unwrap().len(), 1);
    // This and the later ones: thirty minutes later, a new place. The changed one keeps its time.
    let r = owner.ok("event.update", json!({"id": ids[0], "scope": "following", "starts": start_at + 1_800_000, "place": "#genel"})).await;
    let after = r["events"].as_array().unwrap();
    assert_eq!(after.len(), 4);
    assert_eq!(after[0]["starts"].as_i64().unwrap(), start_at + 1_800_000);
    assert_eq!(after[1]["starts"].as_i64().unwrap(), evs[1]["starts"].as_i64().unwrap() + 3_600_000);
    assert_eq!(after[1]["title"], "Özel okey gecesi");
    assert_eq!(after[2]["starts"].as_i64().unwrap(), evs[2]["starts"].as_i64().unwrap() + 1_800_000);
    assert!(after.iter().all(|e| e["place"] == "#genel"));
    // Cancel one.
    let r = owner.ok("event.cancel", json!({"id": ids[2]})).await;
    assert_eq!(r["event"]["cancelled"], true);
    let list = owner.ok("event.list", json!({})).await;
    assert_eq!(list["events"].as_array().unwrap().iter().filter(|e| e["cancelled"] == true).count(), 1);
    // Remove the first: the second carries the rule now.
    let r = owner.ok("event.delete", json!({"id": ids[0]})).await;
    assert_eq!(r["removed"], json!([ids[0]]));
    let list = owner.ok("event.list", json!({})).await;
    let rest: Vec<&Value> = list["events"].as_array().unwrap().iter().collect();
    assert_eq!(rest.len(), 3);
    assert!(rest.iter().all(|e| e["series"] == ids[1] && e["recur"]["freq"] == "weekly" && e["occurrences"] == 3));
    // The whole series.
    let r = owner.ok("event.delete", json!({"id": ids[3], "scope": "all"})).await;
    assert_eq!(r["removed"].as_array().unwrap().len(), 3);
    assert!(owner.ok("event.list", json!({})).await["events"].as_array().unwrap().is_empty());
}

/// Auto-moderation: off by default; each rule blocks, warns, mutes and tells the moderators.
#[tokio::test]
async fn community_automod() {
    let s = start("open").await;
    let mut owner = s.user("Deniz").await;
    let mut kerem = s.user("Kerem").await;
    // Off by default: anything goes.
    kerem.ok("msg.send", json!({"target": "#genel", "text": "amk ya"})).await;
    let (st, v) = community_panel(&s, &owner.token, "GET", "/api/admin/automod", json!({})).await;
    assert_eq!(st, 200);
    assert_eq!(v["automod"]["enabled"], false);
    let mut a = v["automod"].clone();
    a["enabled"] = json!(true);
    a["profanity"]["enabled"] = json!(true);
    a["profanity"]["words"] = json!(["muz*"]);
    a["invites"]["enabled"] = json!(true);
    a["caps"]["enabled"] = json!(true);
    a["spam"]["enabled"] = json!(true);
    a["spam"]["actions"]["mute_minutes"] = json!(0);
    a["mentions"]["enabled"] = json!(true);
    a["mentions"]["max"] = json!(2);
    a["mentions"]["actions"]["mute_minutes"] = json!(10);
    let (st, _) = community_panel(&s, &owner.token, "POST", "/api/admin/automod", json!({"automod": a})).await;
    assert_eq!(st, 200);
    // Profanity with letter tricks.
    let r = kerem.call("msg.send", json!({"target": "#genel", "text": "s1kt1r git"})).await;
    assert_eq!(r["err"]["code"], "automod");
    assert!(r["err"]["msg"].as_str().unwrap().starts_with("Mesajın gönderilmedi"));
    let warn = kerem.event_where("message.new", |d| d["message"]["extra"]["automod"] == "profanity").await;
    assert!(warn["message"]["text"].as_str().unwrap().contains("#genel"));
    let alert = owner.event("automod.alert").await;
    assert_eq!(alert["user"], "Kerem");
    assert_eq!(alert["rule"], "profanity");
    assert_eq!(kerem.err("msg.send", json!({"target": "#genel", "text": "muzlar"})).await, "automod");
    kerem.ok("msg.send", json!({"target": "#genel", "text": "sıkıntı yok, kahve içiyorum"})).await;
    // Invites, shouting.
    assert_eq!(kerem.err("msg.send", json!({"target": "#genel", "text": "gelin discord.gg/abc"})).await, "automod");
    assert_eq!(kerem.err("msg.send", json!({"target": "#genel", "text": "NEDEN KİMSE CEVAP VERMİYOR"})).await, "automod");
    // Private messages are not filtered.
    kerem.ok("msg.send", json!({"target": "@Deniz", "text": "amk"})).await;
    // The owner is never filtered.
    owner.ok("msg.send", json!({"target": "#genel", "text": "AMK BU NE"})).await;
    // Repeats: the third copy within a minute.
    kerem.ok("msg.send", json!({"target": "#genel", "text": "selam"})).await;
    kerem.ok("msg.send", json!({"target": "#genel", "text": "Selam"})).await;
    assert_eq!(kerem.err("msg.send", json!({"target": "#genel", "text": "selam "})).await, "automod");
    // Too many mentions: blocked and muted for ten minutes everywhere.
    let _ece = s.user("Ece").await;
    let _selin = s.user("Selin").await;
    assert_eq!(kerem.err("msg.send", json!({"target": "#genel", "text": "@Deniz @Ece @Selin bakın"})).await, "automod");
    assert_eq!(kerem.err("msg.send", json!({"target": "#genel", "text": "tamam"})).await, "muted");
    // Exempt role: the moderator role (it manages messages anyway) and a custom one.
    let rid = owner.ok("role.create", json!({"name": "Güvenilir"})).await["role"]["id"].as_i64().unwrap();
    let mut a2 = a.clone();
    a2["exempt_roles"] = json!([rid]);
    community_panel(&s, &owner.token, "POST", "/api/admin/automod", json!({"automod": a2})).await;
    let mut ece = s.resume(&_ece.token).await;
    owner.ok("role.assign", json!({"role": rid, "user": "Ece", "on": true})).await;
    ece.ok("msg.send", json!({"target": "#genel", "text": "amk"})).await;
    // The log and the audit log.
    let (_, v) = community_panel(&s, &owner.token, "GET", "/api/admin/automod", json!({})).await;
    let rules: Vec<&str> = v["log"].as_array().unwrap().iter().map(|e| e["rule"].as_str().unwrap()).collect();
    for r in ["profanity", "invites", "caps", "spam", "mentions"] {
        assert!(rules.contains(&r), "{r} missing in {rules:?}");
    }
    assert!(v["log"][0]["actions"].as_array().unwrap().iter().any(|x| x == "mute:10"));
    let (_, a) = community_panel(&s, &owner.token, "GET", "/api/admin/audit?action=automod.block", json!({})).await;
    assert!(a["entries"].as_array().unwrap().len() >= 5);
    // Members may not see or change the rules.
    let (st, _) = community_panel(&s, &kerem.token, "GET", "/api/admin/automod", json!({})).await;
    assert_eq!(st, 403);
}

/// The welcome flow: interest roles, the rules first, the intro channel, the greeting.
#[tokio::test]
async fn community_welcome() {
    let s = start("open").await;
    let mut owner = s.user("Deniz").await;
    let old = s.user("Eski").await;
    owner.ok("channel.join", json!({"name": "#tanisma"})).await;
    let tanisma = owner.ok("channel.list", json!({})).await["channels"].as_array().unwrap().iter().find(|c| c["name"] == "#tanisma").unwrap()["id"].as_i64();
    let tanisma = match tanisma {
        Some(id) => id,
        None => s.app.db.lock().unwrap().query_row("SELECT id FROM channels WHERE lname = '#tanisma'", [], |r| r.get(0)).unwrap(),
    };
    let oyun = owner.ok("role.create", json!({"name": "Oyuncu"})).await["role"]["id"].as_i64().unwrap();
    let muzik = owner.ok("role.create", json!({"name": "Müziksever"})).await["role"]["id"].as_i64().unwrap();
    let modr = owner.ok("role.list", json!({})).await["roles"].as_array().unwrap().iter().find(|r| r["builtin"] == "moderator").unwrap()["id"].as_i64().unwrap();
    owner.ok("server.safety", json!({"verification": "rules", "rules": "1. Saygılı ol."})).await;
    let mut w = json!({"enabled": true, "roles": [{"role": oyun, "emoji": "🎮", "description": "Oyun geceleri"}, {"role": modr}], "max_roles": 1,
        "intro_channel": tanisma, "message_mode": "dm", "message": "Hoş geldin {kişi}! {kanal} kanalında kendini tanıt."});
    // A role with moderation rights cannot be offered.
    let (st, v) = community_panel(&s, &owner.token, "POST", "/api/admin/welcome", json!({"welcome": w})).await;
    assert_eq!(st, 400, "{v}");
    w["roles"] = json!([{"role": oyun, "emoji": "🎮", "description": "Oyun geceleri"}, {"role": muzik, "emoji": "🎵"}]);
    let (st, v) = community_panel(&s, &owner.token, "POST", "/api/admin/welcome", json!({"welcome": w})).await;
    assert_eq!(st, 200, "{v}");
    // People who were already here are not asked.
    let mut old = s.resume(&old.token).await;
    assert_eq!(old.ok("server.rules", json!({})).await["welcome"]["pending"], false);
    // A newcomer.
    let mut yeni = s.user("Yenigelen").await;
    let dm = yeni.event_where("message.new", |d| d["message"]["extra"]["welcome"] == "Yenigelen").await;
    assert_eq!(dm["message"]["text"], "👋 Hoş geldin @Yenigelen! #tanisma kanalında kendini tanıt.");
    // Since 4.2 the public intro channel is already in the newcomer's list.
    yeni.ok("msg.history", json!({"target": "#tanisma"})).await;
    let st = yeni.ok("server.rules", json!({})).await;
    assert_eq!(st["welcome"]["pending"], true);
    let wg = yeni.ok("welcome.get", json!({})).await;
    assert_eq!(wg["roles"].as_array().unwrap().len(), 2);
    assert_eq!(wg["rules_required"], true);
    // The rules come first; choosing a role does not get around them.
    assert_eq!(yeni.err("welcome.roles", json!({"roles": [oyun]})).await, "verification");
    yeni.ok("server.rules.accept", json!({})).await;
    assert_eq!(yeni.err("welcome.roles", json!({"roles": [oyun, muzik]})).await, "bad_request");
    assert_eq!(yeni.err("welcome.roles", json!({"roles": [modr]})).await, "bad_request");
    let r = yeni.ok("welcome.roles", json!({"roles": [muzik]})).await;
    assert!(r["roles"].as_array().unwrap().iter().any(|x| x["id"] == muzik && x["selected"] == true));
    let r = yeni.ok("welcome.done", json!({})).await;
    assert_eq!(r["pending"], false);
    // An interest role does not count as a role for the rules gate.
    s.app.db.lock().unwrap().execute("UPDATE users SET rules_accepted = NULL WHERE uname = 'yenigelen'", []).unwrap();
    assert_eq!(yeni.err("msg.send", json!({"target": "#genel", "text": "merhaba"})).await, "verification");
    let (_, v) = community_panel(&s, &owner.token, "GET", "/api/admin/welcome", json!({})).await;
    assert_eq!(v["picks"][1]["members"], 1);
}

/// Role rewards: a role for ten messages, taken back when below.
#[tokio::test]
async fn community_role_rewards() {
    let s = start("open").await;
    let mut owner = s.user("Deniz").await;
    let mut selin = s.user("Selin").await;
    let rid = owner.ok("role.create", json!({"name": "Müdavim", "color": "#2FCB7B"})).await["role"]["id"].as_i64().unwrap();
    let admin_role = owner.ok("role.list", json!({})).await["roles"].as_array().unwrap().iter().find(|r| r["builtin"] == "admin").unwrap()["id"].as_i64().unwrap();
    let (st, _) = community_panel(&s, &owner.token, "POST", "/api/admin/rewards", json!({"kind": "messages", "threshold": 3, "role_id": admin_role})).await;
    assert_eq!(st, 400, "a role with admin rights is never handed out");
    let (st, v) = community_panel(&s, &owner.token, "POST", "/api/admin/rewards", json!({"kind": "messages", "threshold": 3, "role_id": rid, "remove_below": true})).await;
    assert_eq!(st, 200, "{v}");
    let mut ids = Vec::new();
    for t in ["bir", "iki", "üç"] {
        ids.push(selin.ok("msg.send", json!({"target": "#genel", "text": t})).await["message"]["id"].as_i64().unwrap());
    }
    let (_, v) = community_panel(&s, &owner.token, "POST", "/api/admin/rewards/apply", json!({})).await;
    assert_eq!(v["given"], 1);
    assert_eq!(v["rewards"][0]["granted"], 1);
    let dm = selin.event_where("message.new", |d| d["message"]["extra"]["reward"]["role"] == "Müdavim").await;
    assert!(dm["message"]["text"].as_str().unwrap().contains("3 mesaja ulaştın"));
    assert!(s.app.db.lock().unwrap().query_row("SELECT 1 FROM user_roles WHERE role_id = ?1", [rid], |_| Ok(())).is_ok());
    // Again: nothing new.
    let (_, v) = community_panel(&s, &owner.token, "POST", "/api/admin/rewards/apply", json!({})).await;
    assert_eq!(v["given"], 0);
    // Below the threshold: taken back.
    selin.ok("msg.delete", json!({"id": ids[0]})).await;
    let (_, v) = community_panel(&s, &owner.token, "POST", "/api/admin/rewards/apply", json!({})).await;
    assert_eq!(v["taken"], 1);
    let (_, a) = community_panel(&s, &owner.token, "GET", "/api/admin/audit?action=reward.", json!({})).await;
    let acts: Vec<&str> = a["entries"].as_array().unwrap().iter().map(|e| e["action"].as_str().unwrap()).collect();
    assert!(acts.contains(&"reward.give") && acts.contains(&"reward.take"), "{acts:?}");
}

/// Server discovery: a server lists itself in a directory, proves its address, sends
/// heartbeats signed with its key; the directory admin hides it; it leaves the list.
#[tokio::test]
async fn community_directory() {
    let d = community_start(|c| {
        c.directory.enabled = true;
        c.directory.allow_http = true;
    })
    .await;
    let listed = community_start(|c| {
        c.name = "Oyun Kulübü".into();
        c.directory.listing_allow_http = true;
    })
    .await;
    let dir_owner = d.user("Dizin").await;
    let owner = listed.user("Deniz").await;
    let _ece = listed.user("Ece").await;
    let http = reqwest::Client::new();
    // A server that is not a directory says so.
    let r = http.get(format!("{}/api/directory", listed.base)).send().await.unwrap();
    assert_eq!(r.status(), 404);
    // Turn on discovery in the panel: registers at once.
    let body = json!({"enabled": true, "category": "oyun", "languages": ["tr", "en"], "tags": ["#Okey", "tavla"], "description": "Okey ve tavla geceleri", "directory_url": d.base});
    let (st, v) = community_panel(&listed, &owner.token, "POST", "/api/admin/discovery", body.clone()).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["sync_error"], Value::Null, "{v}");
    assert!(v["discovery"]["last_ok"].is_i64());
    let l: Value = http.get(format!("{}/api/directory", d.base)).send().await.unwrap().json().await.unwrap();
    assert_eq!(l["total"], 1);
    let e = &l["servers"][0];
    assert_eq!(e["name"], "Oyun Kulübü");
    assert_eq!(e["category"], "oyun");
    assert_eq!(e["tags"], json!(["okey", "tavla"]));
    assert_eq!(e["members"], 2);
    assert_eq!(e["description"], "Okey ve tavla geceleri");
    assert_eq!(l["categories"].as_array().unwrap().iter().find(|c| c["key"] == "oyun").unwrap()["count"], 1);
    let host = e["host"].as_str().unwrap().to_string();
    // Search and filters.
    let n = |q: &str| {
        let (http, url) = (http.clone(), format!("{}/api/directory?{q}", d.base));
        async move { http.get(url).send().await.unwrap().json::<Value>().await.unwrap()["total"].as_i64().unwrap() }
    };
    assert_eq!(n("q=TAVLA").await, 1);
    assert_eq!(n("q=satranç").await, 0);
    assert_eq!(n("category=muzik").await, 0);
    assert_eq!(n("lang=en").await, 1);
    // A heartbeat (the next sync) keeps the same entry; a forged one is refused.
    let (_, v) = community_panel(&listed, &owner.token, "POST", "/api/admin/discovery", body.clone()).await;
    assert_eq!(v["sync_error"], Value::Null);
    let forged = json!({"host": host, "listing": {"category": "diger"}}).to_string();
    let r = http
        .post(format!("{}/api/directory/heartbeat", d.base))
        .header("x-magnup-signature", magnupd::community::directory::sign("yanlis", magnupd::util::now_ms(), forged.as_bytes()))
        .body(forged)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 401);
    // Announcing without a fresh challenge is refused.
    let r = http.post(format!("{}/api/directory/announce", d.base)).json(&json!({"host": host, "token": "x"})).send().await.unwrap();
    assert_eq!(r.status(), 403);
    // Anyone may report; the directory admin sees it and hides the entry.
    let r = http.post(format!("{}/api/directory/report", d.base)).body(json!({"host": host, "reason": "spam", "note": "reklam"}).to_string()).send().await.unwrap();
    assert_eq!(r.status(), 200);
    let (st, v) = community_panel(&d, &dir_owner.token, "GET", "/api/admin/directory", json!({})).await;
    assert_eq!(st, 200);
    assert_eq!(v["entries"][0]["reports"], 1);
    let (st, _) = community_panel(&listed, &owner.token, "GET", "/api/admin/directory", json!({})).await;
    assert_eq!(st, 404, "only the directory has a directory admin");
    community_panel(&d, &dir_owner.token, "POST", "/api/admin/directory/entry", json!({"host": host, "hidden": true})).await;
    assert_eq!(n("").await, 0);
    let (_, v) = community_panel(&listed, &owner.token, "POST", "/api/admin/discovery", body.clone()).await;
    assert!(v["discovery"]["last_error"].as_str().unwrap().contains("gizledi"), "{v}");
    community_panel(&d, &dir_owner.token, "POST", "/api/admin/directory/entry", json!({"host": host, "hidden": false})).await;
    assert_eq!(n("").await, 1);
    // Turning it off takes it off the list.
    let mut off = body.clone();
    off["enabled"] = json!(false);
    let (_, v) = community_panel(&listed, &owner.token, "POST", "/api/admin/discovery", off).await;
    assert_eq!(v["discovery"]["listed_since"], Value::Null);
    assert_eq!(n("").await, 0);
    // Banned: cannot come back.
    community_panel(&listed, &owner.token, "POST", "/api/admin/discovery", body.clone()).await;
    community_panel(&d, &dir_owner.token, "POST", "/api/admin/directory/entry", json!({"host": host, "banned": true})).await;
    let (_, v) = community_panel(&listed, &owner.token, "POST", "/api/admin/discovery", body).await;
    assert!(v["sync_error"].as_str().unwrap().contains("çıkarıldı"), "{v}");
}


/// Turnuvalar (karar 0048 §E): an elimination tournament of three people at XOX — the top
/// seed has a bye, the others play; the final is drawn once (replayed with colours
/// swapped), then won. The winner gets the prize role and the channel hears about it.
/// A Swiss tournament where one player never comes loses by forfeit.
#[tokio::test]
async fn tournaments_elimination_with_bye_replay_prize_and_swiss_forfeit() {
    let s = start("open").await;
    let mut ayse = s.user("Ayse").await;
    let mut cem = s.user("Cem").await;
    let mut dila = s.user("Dila").await;
    let tick = || magnupd::api::games_api::tick(&s.app);
    ayse.ok("channel.join", json!({"name": "#turnuva"})).await;
    let role = ayse.ok("role.create", json!({"name": "Şampiyon", "color": "#F2C14E"})).await["role"]["id"].as_i64().unwrap();

    // Members may not open one unless the server allows it.
    assert_eq!(cem.err("tourney.create", json!({"name": "Benim kupam", "kind": "xox", "format": "elim"})).await, "forbidden");
    let l = cem.ok("tourney.list", json!({})).await;
    assert_eq!(l["can_create"], false);
    assert!(l["kinds"].as_array().unwrap().iter().any(|k| k["key"] == "dama"));
    // Okey and 101 okey play at tables of four (karar 0050 §B); other group games do not.
    assert!(l["kinds"].as_array().unwrap().iter().any(|k| k["key"] == "okey"));
    assert_eq!(ayse.err("tourney.create", json!({"name": "Batak kupası", "kind": "batak"})).await, "bad_request");

    let t = ayse
        .ok("tourney.create", json!({"name": "XOX Kupası", "kind": "xox", "format": "elim", "options": {"move_time": 0}, "prize_role": role, "channel": "#turnuva", "max_players": 3}))
        .await["tournament"]
        .clone();
    let tid = t["id"].as_i64().unwrap();
    assert_eq!((t["status"].as_str(), t["format_name"].as_str()), (Some("open"), Some("Eleme")));
    let ann = ayse.event_where("message.new", |m| m["message"]["target"] == "#turnuva").await;
    assert!(ann["message"]["text"].as_str().unwrap().contains("Yeni turnuva: XOX Kupası"));
    assert!(cem.event("tourney.updated").await["tournament"]["id"] == tid);
    for c in [&mut ayse, &mut cem, &mut dila] {
        c.ok("tourney.join", json!({"id": tid})).await;
    }
    let mut eren = s.user("Eren").await;
    assert_eq!(eren.err("tourney.join", json!({"id": tid})).await, "conflict"); // full
    assert_eq!(cem.err("tourney.start", json!({"id": tid})).await, "forbidden");
    let st = ayse.ok("tourney.start", json!({"id": tid})).await["tournament"].clone();
    assert_eq!((st["status"].as_str(), st["rounds"].as_i64()), (Some("running"), Some(2)));
    // Equal ratings: seeds by registration. Ayse (1) has a bye; Cem plays Dila.
    let r1 = &st["rounds_detail"][0]["matches"];
    assert_eq!((r1[0]["a"].as_str(), r1[0]["result"].as_str()), (Some("Ayse"), Some("bye")));
    assert_eq!((r1[1]["a"].as_str(), r1[1]["b"].as_str()), (Some("Cem"), Some("Dila")));
    assert_eq!(st["rounds_detail"][0]["name"], "Yarı final");
    let alert = cem.event_where("game.alert", |a| a["kind"] == "tourney").await;
    let table = alert["id"].as_i64().unwrap();
    assert_eq!(alert["table"]["tourney"]["id"], tid);
    assert_eq!(dila.ok("tourney.get", json!({"id": tid})).await["tournament"]["my_table"]["id"], table);
    // Nobody else sits down; it waits for both; no rematch, the host cannot close it.
    assert_eq!(eren.err("game.join", json!({"id": table})).await, "forbidden");
    cem.ok("game.join", json!({"id": table})).await;
    assert_eq!(cem.ok("game.get", json!({"id": table})).await["table"]["status"], "waiting");
    assert_eq!(cem.err("game.close", json!({"id": table})).await, "forbidden");
    dila.ok("game.join", json!({"id": table})).await;
    assert_eq!(cem.ok("game.get", json!({"id": table})).await["table"]["status"], "playing");
    // Cem is X (seat 0) and wins.
    for (who, cell) in [(0, 0), (1, 3), (0, 1), (1, 4), (0, 2)] {
        let c = if who == 0 { &mut cem } else { &mut dila };
        c.ok("game.move", json!({"id": table, "move": {"cell": cell}})).await;
    }
    assert_eq!(cem.err("game.rematch", json!({"id": table})).await, "conflict");
    tick();
    let st = ayse.ok("tourney.get", json!({"id": tid})).await["tournament"].clone();
    assert_eq!(st["round"], 2);
    assert_eq!(st["rounds_detail"][0]["matches"][1]["result"], "a");
    assert!(st["rounds_detail"][0]["matches"][1]["game"].as_i64().is_some(), "the replay link");
    let fin = &st["rounds_detail"][1]["matches"][0];
    assert_eq!((fin["a"].as_str(), fin["b"].as_str()), (Some("Ayse"), Some("Cem")));
    assert_eq!(st["round_name"], "Final");
    let ann = ayse.event_where("message.new", |m| m["message"]["text"].as_str().is_some_and(|t| t.contains("Final başlıyor"))).await;
    assert_eq!(ann["message"]["target"], "#turnuva");

    // The final: a draw first (Ayse is X), replayed with Cem as X, who wins.
    let final1 = st["my_table"]["id"].as_i64().unwrap();
    ayse.ok("game.join", json!({"id": final1})).await;
    cem.ok("game.join", json!({"id": final1})).await;
    let you = ayse.ok("game.get", json!({"id": final1})).await["table"]["you"].as_u64().unwrap();
    assert_eq!(you, 0);
    for (who, cell) in [(0, 0), (1, 1), (0, 2), (1, 4), (0, 3), (1, 5), (0, 7), (1, 6), (0, 8)] {
        let c = if who == 0 { &mut ayse } else { &mut cem };
        c.ok("game.move", json!({"id": final1, "move": {"cell": cell}})).await;
    }
    assert_eq!(ayse.ok("game.get", json!({"id": final1})).await["table"]["outcome"]["draw"], true);
    tick();
    let st = ayse.ok("tourney.get", json!({"id": tid})).await["tournament"].clone();
    let fin = &st["rounds_detail"][1]["matches"][0];
    assert!(fin["result"].is_null());
    assert_eq!(fin["games"], 1);
    let final2 = st["my_table"]["id"].as_i64().unwrap();
    assert_ne!(final2, final1);
    ayse.ok("game.join", json!({"id": final2})).await;
    cem.ok("game.join", json!({"id": final2})).await;
    assert_eq!(cem.ok("game.get", json!({"id": final2})).await["table"]["you"], 0);
    for (who, cell) in [(0, 0), (1, 3), (0, 1), (1, 4), (0, 2)] {
        let c = if who == 0 { &mut cem } else { &mut ayse };
        c.ok("game.move", json!({"id": final2, "move": {"cell": cell}})).await;
    }
    tick();
    let st = ayse.ok("tourney.get", json!({"id": tid})).await["tournament"].clone();
    assert_eq!((st["status"].as_str(), st["winner"].as_str()), (Some("done"), Some("Cem")));
    assert_eq!(st["standings"][0]["user"], "Cem");
    assert_eq!(st["standings"][1]["user"], "Ayse");
    let ann = ayse.event_where("message.new", |m| m["message"]["text"].as_str().is_some_and(|t| t.contains("bitti"))).await;
    assert!(ann["message"]["text"].as_str().unwrap().contains("Kazanan: Cem"));
    // The prize role; ratings moved as in any game.
    let cem_id = magnupd::db::user_by_name(&s.app.db.lock().unwrap(), "Cem").unwrap().unwrap().id;
    let has: bool = s.app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM user_roles WHERE user_id = ?1 AND role_id = ?2", [cem_id, role], |r| r.get::<_, i64>(0)).unwrap() == 1;
    assert!(has);
    assert!(cem.ok("game.profile", json!({"user": "Cem"})).await["games"][0]["rating"].as_i64().unwrap() > 1200);

    // Swiss, members allowed: Eren opens one; Dila never comes and loses by forfeit.
    let mut gs = s.app.settings();
    gs.games.tourney_members = true;
    s.app.save_settings(gs).unwrap();
    let t = eren.ok("tourney.create", json!({"name": "Akşam İsviçre", "kind": "xox", "format": "swiss", "rounds": 1, "forfeit": 60})).await["tournament"].clone();
    let sid = t["id"].as_i64().unwrap();
    eren.ok("tourney.join", json!({"id": sid})).await;
    dila.ok("tourney.join", json!({"id": sid})).await;
    let st = eren.ok("tourney.start", json!({"id": sid})).await["tournament"].clone();
    let table = st["my_table"]["id"].as_i64().unwrap();
    eren.ok("game.join", json!({"id": table})).await;
    // Past the deadline: the one who came wins without a game (no rating change).
    s.app.games.map.lock().unwrap().get_mut(&table).unwrap().tourney.as_mut().unwrap().deadline = 0;
    tick();
    let end = eren.ok("game.get", json!({"id": table})).await["table"].clone();
    assert_eq!(end["outcome"]["reason"], "Dila gelmedi, hükmen");
    tick();
    let st = eren.ok("tourney.get", json!({"id": sid})).await["tournament"].clone();
    assert_eq!((st["status"].as_str(), st["winner"].as_str()), (Some("done"), Some("Eren")));
    assert_eq!(st["standings"][0]["points"], 1.0);
    assert!(eren.ok("game.profile", json!({"user": "Eren"})).await["games"].as_array().unwrap().is_empty());
    // Admin panel: the list and cancelling an open one.
    let http = reqwest::Client::new();
    let r: Value = http.post(format!("{}/api/admin/games", s.base)).bearer_auth(&ayse.token).json(&json!({"m": "tourney.list"})).send().await.unwrap().json().await.unwrap();
    assert_eq!(r["tournaments"].as_array().unwrap().len(), 2);
    let r: Value = http
        .post(format!("{}/api/admin/games", s.base))
        .bearer_auth(&ayse.token)
        .json(&json!({"m": "tourney.create", "p": {"name": "Dama ligi", "kind": "dama", "format": "league", "double": true}}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let lid = r["tournament"]["id"].as_i64().unwrap();
    assert_eq!(r["tournament"]["options"]["double"], true);
    let r: Value = http.post(format!("{}/api/admin/games", s.base)).bearer_auth(&ayse.token).json(&json!({"m": "tourney.cancel", "p": {"id": lid}})).send().await.unwrap().json().await.unwrap();
    assert_eq!(r["tournament"]["status"], "cancelled");
}

/// Spectators chat among themselves; a player sees it only after turning it on. 101 okey
/// and dama tables work over the protocol.
#[tokio::test]
async fn spectator_chat_okey101_and_dama_tables() {
    let s = start("open").await;
    let mut ayse = s.user("Ayse").await;
    let mut cem = s.user("Cem").await;
    let mut dila = s.user("Dila").await;
    let id = ayse.ok("game.create", json!({"kind": "dama", "place": ""})).await["table"]["id"].as_i64().unwrap();
    cem.ok("game.join", json!({"id": id})).await;
    dila.ok("game.watch", json!({"id": id})).await;
    let v = ayse.ok("game.get", json!({"id": id})).await["table"].clone();
    assert_eq!(v["game"]["moves"].as_array().unwrap().len(), 8);
    assert!(v["spectator_chat"].is_null());
    dila.ok("game.chat", json!({"id": id, "text": "d3-d4 oyna"})).await;
    ayse.no_event("game.chat").await;
    ayse.ok("game.spectator_chat", json!({"id": id, "on": true})).await;
    tokio::time::sleep(Duration::from_millis(750)).await;
    dila.ok("game.chat", json!({"id": id, "text": "bravo"})).await;
    assert_eq!(ayse.event("game.chat").await["line"]["role"], "spectator");
    let v = ayse.ok("game.get", json!({"id": id})).await["table"].clone();
    assert_eq!(v["spectator_chat"].as_array().unwrap().len(), 2);
    ayse.ok("game.move", json!({"id": id, "move": {"from": "d3", "to": "d4"}})).await;
    assert_eq!(cem.err("game.move", json!({"id": id, "move": {"from": "d6", "to": "d7"}})).await, "bad_request");
    cem.ok("game.move", json!({"id": id, "move": {"path": ["d6", "d5"]}})).await;
    let v = ayse.ok("game.get", json!({"id": id})).await["table"].clone();
    assert_eq!(v["game"]["must_capture"], true);

    // 101 okey with three computers and a chosen number of hands.
    let k = ayse.ok("game.kinds", json!({})).await;
    let k101 = k["kinds"].as_array().unwrap().iter().find(|k| k["key"] == "okey101").unwrap().clone();
    assert_eq!(k101["options"][0]["key"], "hands");
    assert_eq!(k101["options"][0]["choices"].as_array().unwrap().iter().map(|c| c["v"].as_i64().unwrap()).collect::<Vec<_>>(), vec![1, 3, 5, 7]);
    let t = ayse.ok("game.create", json!({"kind": "okey101", "place": "", "options": {"hands": 1}})).await["table"].clone();
    let oid = t["id"].as_i64().unwrap();
    let st = ayse.ok("game.start", json!({"id": oid})).await["table"].clone();
    assert_eq!(st["status"], "playing");
    let g = &st["game"];
    assert_eq!(g["hands"], 1);
    assert_eq!(g["hand"].as_array().unwrap().len(), 22);
    assert_eq!(g["phase"], "play");
    let tile = g["hand"][0]["id"].as_u64().unwrap();
    let after = ayse.ok("game.move", json!({"id": oid, "move": {"discard": tile}})).await["table"].clone();
    // The three computers played; it is my turn to draw again.
    assert_eq!(after["game"]["turn"], 0);
    assert_eq!(after["game"]["phase"], "draw");
    assert!(after["game"]["melds"].is_array());
}


/// `ok` that waits and tries again when the connection's rate limit says "slow down"
/// (the card games' loops below make many quick calls).
async fn cok(c: &mut Client, m: &str, p: Value) -> Value {
    loop {
        let r = c.call(m, p.clone()).await;
        if r["err"]["code"] == "rate_limited" {
            tokio::time::sleep(std::time::Duration::from_millis(120)).await;
            continue;
        }
        assert_eq!(r["ok"], true, "{m} {p} failed: {r}");
        return r["r"].clone();
    }
}

/// Plays my turn at a card table: "Devam" between hands, otherwise the first choice or
/// legal card the view offers. Returns false when there was nothing to do.
async fn card_turn(c: &mut Client, id: i64) -> bool {
    let t = cok(c, "game.get", json!({"id": id})).await["table"].clone();
    let g = &t["game"];
    let you = t["you"].as_u64();
    if t["status"] != "playing" || you.is_none() {
        return false;
    }
    let mv = if g["phase"] == "scored" {
        if g["ready"].as_array().unwrap().iter().any(|x| x.as_u64() == you) {
            return false;
        }
        json!({"next": true})
    } else if t["turn"].as_u64() != you {
        return false;
    } else if let Some(opts) = g["options"].as_array() {
        let k = opts[0].as_str().unwrap();
        if k == "koz" {
            json!({"contract": "koz", "trump": 2})
        } else {
            json!({"contract": k})
        }
    } else if g["phase"] == "bid" {
        if g["mode"] == "koz" {
            json!({"bid": 3})
        } else {
            json!({"pass": true})
        }
    } else if g["phase"] == "trump" {
        json!({"trump": 1})
    } else {
        json!({"card": g["legal"][0]})
    };
    cok(c, "game.move", json!({"id": id, "move": mv})).await;
    true
}

#[tokio::test]
async fn card_games_pisti_batak_king_tables_finish() {
    let s = start("open").await;
    let mut ayse = s.user("Ayse").await;
    let mut cem = s.user("Cem").await;

    let kinds = ayse.ok("game.kinds", json!({})).await;
    let kind = |k: &str| kinds["kinds"].as_array().unwrap().iter().find(|x| x["key"] == k).cloned().unwrap();
    assert_eq!(kind("pisti")["options"][0]["key"], "players");
    assert_eq!(kind("batak")["options"][0]["default"], "ihaleli");
    assert_eq!(kind("king")["default_time"], 30);
    assert!(kind("king")["options"].is_null());

    // Pişti between two people, to 101, without a clock: it starts when Cem sits down.
    let t = ayse.ok("game.create", json!({"kind": "pisti", "place": "", "options": {"players": 2, "target": 101, "move_time": 0, "junk": 1}})).await["table"].clone();
    let id = t["id"].as_i64().unwrap();
    assert_eq!(t["seats"].as_array().unwrap().len(), 2);
    assert_eq!(t["options"]["target"], 101);
    assert!(t["options"]["junk"].is_null());
    let j = cem.ok("game.join", json!({"id": id})).await["table"].clone();
    assert_eq!(j["status"], "playing");
    assert_eq!(j["game"]["hand"].as_array().unwrap().len(), 4);
    assert_eq!(j["game"]["pile"].as_array().unwrap().len(), 4);
    assert_eq!(j["game"]["pile"][0]["hidden"], true, "three cards lie face down");
    // A card that is not in my hand, or out of turn.
    let turn = j["turn"].as_u64().unwrap();
    let other = if turn == 0 { &mut cem } else { &mut ayse };
    assert_eq!(other.err("game.move", json!({"id": id, "move": {"card": 0}})).await, "bad_request");
    let mut guard = 0;
    loop {
        let a = card_turn(&mut ayse, id).await;
        let b = card_turn(&mut cem, id).await;
        let t = cok(&mut ayse, "game.get", json!({"id": id})).await["table"].clone();
        if t["status"] == "done" {
            let o = &t["outcome"];
            assert_eq!(o["winners"].as_array().unwrap().len(), 1);
            assert!(o["scores"].as_array().unwrap().iter().any(|x| x.as_i64().unwrap() >= 101));
            assert!(t["ratings"][0]["after"].is_number(), "two people: rated");
            break;
        }
        assert!(a || b, "nobody could move: {}", t["game"]);
        guard += 1;
        assert!(guard < 2000);
    }
    let h = ayse.ok("game.history", json!({"kind": "pisti"})).await;
    let rid = h["games"][0]["id"].as_i64().unwrap();
    let r = ayse.ok("game.replay", json!({"id": rid})).await;
    assert_eq!(r["options"]["target"], 101);
    let frames = r["frames"].as_array().unwrap();
    assert!(frames.len() > 20);
    // The replay shows every hand; nothing is hidden there.
    assert_eq!(frames[0]["view"]["hands"].as_array().unwrap().len(), 2);
    assert!(frames[0]["view"]["legal"].is_null());
    assert!(frames.last().unwrap()["view"]["log"].as_array().unwrap().iter().any(|e| e["t"] == "scored"));

    // Batak: koz batak in partnerships, four hands, three computers.
    let t = ayse.ok("game.create", json!({"kind": "batak", "place": "", "options": {"mode": "koz", "pairs": true, "hands": 4}})).await["table"].clone();
    let bid = t["id"].as_i64().unwrap();
    let st = ayse.ok("game.start", json!({"id": bid})).await["table"].clone();
    assert_eq!(st["bots"], json!([false, true, true, true]));
    assert_eq!(st["game"]["trump"], 0);
    assert_eq!(st["game"]["hand"].as_array().unwrap().len(), 13);
    cem.ok("game.watch", json!({"id": bid})).await;
    assert!(cok(&mut cem, "game.get", json!({"id": bid})).await["table"]["game"]["hand"].is_null(), "a spectator sees no hand");
    let mut guard = 0;
    while cok(&mut ayse, "game.get", json!({"id": bid})).await["table"]["status"] == "playing" {
        if !card_turn(&mut ayse, bid).await {
            // Between hands with only computers waiting: the pause ends by itself.
            let a = s.app.clone();
            tokio::task::spawn_blocking(move || magnupd::api::games_api::tick(&a)).await.unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        guard += 1;
        assert!(guard < 3000);
    }
    let t = cok(&mut ayse, "game.get", json!({"id": bid})).await["table"].clone();
    assert_eq!(t["game"]["history"].as_array().unwrap().len(), 4);
    assert_eq!(t["outcome"]["scores"].as_array().unwrap().len(), 4);
    assert!(t["ratings"].as_array().unwrap().iter().all(|r| r.is_null()), "computers at the table: unrated");

    // King: twenty hands with three computers; contracts rotate, the total is zero.
    let kid = ayse.ok("game.create", json!({"kind": "king", "place": ""})).await["table"]["id"].as_i64().unwrap();
    let st = ayse.ok("game.start", json!({"id": kid})).await["table"].clone();
    assert_eq!(st["game"]["hands_total"], 20);
    let mut guard = 0;
    while cok(&mut ayse, "game.get", json!({"id": kid})).await["table"]["status"] == "playing" {
        card_turn(&mut ayse, kid).await;
        guard += 1;
        assert!(guard < 3000);
    }
    let t = cok(&mut ayse, "game.get", json!({"id": kid})).await["table"].clone();
    let scores: i64 = t["outcome"]["scores"].as_array().unwrap().iter().map(|x| x.as_i64().unwrap()).sum();
    assert_eq!(scores, 0);
    assert_eq!(t["game"]["history"].as_array().unwrap().len(), 20);
}


// ------------------------------------------------------------------ bots and developers (karar 0048 §F)

/// A tiny web server for feed tests: serves whatever `body` holds at any path.
async fn feed_server(body: Arc<std::sync::Mutex<String>>) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = l.accept().await else { break };
            let b = body.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                let _ = s.read(&mut buf).await;
                let text = b.lock().unwrap().clone();
                let resp = format!("HTTP/1.1 200 OK\r\nContent-Type: application/rss+xml; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len());
                let _ = s.write_all(resp.as_bytes()).await;
            });
        }
    });
    format!("http://{addr}/feed.xml")
}

fn rss(items: &[(&str, &str)]) -> String {
    let list: String = items.iter().map(|(id, t)| format!("<item><title>{t}</title><link>https://ornek.com/{id}</link><guid>{id}</guid><description>Özet {t}</description></item>")).collect();
    format!("<?xml version=\"1.0\"?><rss version=\"2.0\"><channel><title>Örnek Haber</title>{list}</channel></rss>")
}

/// Ready-made bots: enable, settings, commands, buttons, timers and feeds.
#[tokio::test]
async fn store_bots_commands_settings_and_jobs() {
    let s = community_start(|c| c.bots.allow_private_hosts = true).await;
    let mut deniz = s.user("Deniz").await;
    let mut ece = s.user("Ece").await;
    let mut kerem = s.user("Kerem").await;
    let kerem_id = magnupd::db::user_by_name(&s.app.db.lock().unwrap(), "Kerem").unwrap().unwrap().id;
    give(&s.app, kerem_id, "admin");
    let tok = deniz.token.clone();
    // The store lists six bots, all off.
    let (st, v) = community_panel(&s, &tok, "GET", "/api/admin/store", json!({})).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["bots"].as_array().unwrap().len(), 6);
    assert!(v["bots"].as_array().unwrap().iter().all(|b| b["enabled"] == false && b["schema"].is_array()));
    // People cannot reach the store.
    let (st, _) = community_panel(&s, &ece.token, "GET", "/api/admin/store", json!({})).await;
    assert_eq!(st, 403);

    // Levels: no waiting between XP, a level role (not a powerful one).
    let role = {
        let c = s.app.db.lock().unwrap();
        magnupd::perms::create_role(&c, "Müdavim", None, 0, magnupd::util::now_ms()).unwrap()
    };
    let moder = magnupd::perms::role_by_builtin(&s.app.db.lock().unwrap(), "moderator").unwrap().unwrap().id;
    let (st, v) = community_panel(&s, &tok, "POST", "/api/admin/store/seviye", json!({"config": {"cooldown": 0, "xp_min": 60, "xp_max": 60, "level_roles": [{"level": 1, "role": moder}]}})).await;
    assert_eq!(st, 400, "a powerful role is refused: {v}");
    let (st, v) = community_panel(&s, &tok, "POST", "/api/admin/store/seviye", json!({"enabled": true, "config": {"cooldown": 0, "xp_min": 60, "xp_max": 60, "level_roles": [{"level": 1, "role": role}]}})).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["enabled"], true);
    assert_eq!(v["bot"]["username"], "seviye-botu");
    ece.event("commands.changed").await;
    let l = ece.ok("command.list", json!({"channel": "#genel"})).await;
    let names: Vec<&str> = l["commands"].as_array().unwrap().iter().filter_map(|c| c["name"].as_str()).collect();
    assert!(names.contains(&"level") && names.contains(&"leaderboard"), "{names:?}");
    let sev = l["commands"].as_array().unwrap().iter().find(|c| c["name"] == "level").unwrap();
    assert_eq!(sev["online"], true, "store bots are always there");
    ece.ok("msg.send", json!({"target": "#genel", "text": "merhaba"})).await;
    ece.ok("msg.send", json!({"target": "#genel", "text": "nasılsınız"})).await;
    let m = ece.event_where("message.new", |d| d["message"]["from"] == "seviye-botu").await;
    assert!(m["message"]["text"].as_str().unwrap().contains("@Ece") && m["message"]["text"].as_str().unwrap().contains("1. seviye"), "{m}");
    assert!(m["message"]["text"].as_str().unwrap().contains("Müdavim"));
    assert!(magnupd::db::user_by_name(&s.app.db.lock().unwrap(), "Ece").unwrap().unwrap().roles.contains(&role));
    let r = ece.ok("command.run", json!({"channel": "#genel", "name": "level"})).await;
    assert_eq!(r["interaction"]["bot"], "seviye-botu");
    let m = ece.event_where("message.new", |d| d["message"]["from"] == "seviye-botu" && d["message"]["extra"]["interaction"].is_object()).await;
    assert!(m["message"]["extra"]["embeds"][0]["title"].as_str().unwrap().contains("Seviye 1"), "{m}");
    let st = ece.event_where("interaction.state", |d| d["state"] != "deferred").await;
    assert_eq!(st["state"], "done");

    // Giveaway and draws.
    community_panel(&s, &tok, "POST", "/api/admin/store/cekilis", json!({"enabled": true})).await;
    ece.event("commands.changed").await;
    let l = ece.ok("command.list", json!({"channel": "#genel"})).await;
    let names: Vec<&str> = l["commands"].as_array().unwrap().iter().filter_map(|c| c["name"].as_str()).collect();
    assert!(names.contains(&"pick") && !names.contains(&"giveaway"), "the giveaway is for moderators: {names:?}");
    ece.ok("command.run", json!({"channel": "#genel", "name": "pick", "text": "\"Ece | Kerem | Selin\" 2"})).await;
    let m = ece.event_where("message.new", |d| d["message"]["from"] == "cekilis-botu").await;
    assert_eq!(m["message"]["extra"]["embeds"][0]["title"], "🎲 Kura");
    deniz.ok("command.run", json!({"channel": "#genel", "name": "giveaway", "text": "\"Kitap\" 1g"})).await;
    let m = ece.event_where("message.new", |d| d["message"]["from"] == "cekilis-botu" && d["message"]["extra"]["components"].is_array()).await;
    let mid = m["message"]["id"].as_i64().unwrap();
    let button = m["message"]["extra"]["components"][0]["items"][0]["id"].as_str().unwrap().to_string();
    ece.ok("interaction.click", json!({"message": mid, "component": button})).await;
    let e = ece.event("message.ephemeral").await;
    assert!(e["message"]["text"].as_str().unwrap().contains("katıldın"), "{e}");
    let ed = ece.event_where("message.edited", |d| d["id"] == mid).await;
    assert!(ed["extra"]["embeds"][0]["footer"]["text"].as_str().unwrap().starts_with("1 katılımcı"), "{ed}");
    let gid: i64 = button.trim_start_matches("cekilis:").parse().unwrap();
    let (_, v) = community_panel(&s, &tok, "POST", "/api/admin/store/cekilis/action", json!({"action": "end", "id": gid})).await;
    assert_eq!(v["stats"]["active"].as_array().unwrap().len(), 0, "{v}");
    let m = ece.event_where("message.new", |d| d["message"]["from"] == "cekilis-botu" && d["message"]["text"].as_str().unwrap_or("").contains("Tebrikler")).await;
    assert!(m["message"]["text"].as_str().unwrap().contains("@Ece"));

    // Warnings: a second warning mutes everywhere; the person hears about it.
    let (st, _) = community_panel(&s, &kerem.token, "POST", "/api/admin/store/uyari", json!({"enabled": true, "config": {"mute_at": 2, "mute_minutes": 10}})).await;
    assert_eq!(st, 200);
    kerem.event("commands.changed").await;
    assert_eq!(ece.err("command.run", json!({"channel": "#genel", "name": "warn", "text": "@Kerem kaba"})).await, "forbidden");
    kerem.ok("command.run", json!({"channel": "#genel", "name": "warn", "text": "@Ece \"kaba konuşma\""})).await;
    let e = kerem.event("message.ephemeral").await;
    assert!(e["message"]["text"].as_str().unwrap().contains("1. uyarı"), "{e}");
    let dm = ece.event_where("message.new", |d| d["message"]["from"] == "moderasyon-yardimcisi").await;
    assert!(dm["message"]["text"].as_str().unwrap().contains("kaba konuşma"), "{dm}");
    kerem.ok("command.run", json!({"channel": "#genel", "name": "warn", "text": "@Ece yine"})).await;
    let e = kerem.event("message.ephemeral").await;
    assert!(e["message"]["text"].as_str().unwrap().contains("susturuldu"), "{e}");
    assert_eq!(ece.err("msg.send", json!({"target": "#genel", "text": "x"})).await, "muted");
    let (_, v) = community_panel(&s, &tok, "GET", "/api/admin/store", json!({})).await;
    let w = v["bots"].as_array().unwrap().iter().find(|b| b["slug"] == "uyari").unwrap();
    assert_eq!(w["stats"]["warnings"].as_array().unwrap().len(), 2);

    // Scheduled announcements: "send now" from the panel.
    let genel = magnupd::db::channel_by_name(&s.app.db.lock().unwrap(), "#genel").unwrap().unwrap().id;
    let (st, v) = community_panel(&s, &tok, "POST", "/api/admin/store/zamanlayici", json!({"enabled": true, "config": {"items": [{"channel": genel, "mode": "weekly", "time": "20:00", "days": [], "text": "x"}]}})).await;
    assert_eq!(st, 400, "weekly needs a day: {v}");
    let (_, v) = community_panel(&s, &tok, "POST", "/api/admin/store/zamanlayici", json!({"enabled": true, "config": {"items": [{"channel": genel, "mode": "daily", "time": "20:00", "title": "Akşam", "text": "{sunucu} için iyi akşamlar"}]}})).await;
    let item = v["config"]["items"][0]["id"].as_str().unwrap().to_string();
    assert!(v["stats"]["next"][0]["next"].is_i64());
    community_panel(&s, &tok, "POST", "/api/admin/store/zamanlayici/action", json!({"action": "send", "id": item})).await;
    let m = kerem.event_where("message.new", |d| d["message"]["from"] == "duyuru-zamanlayici").await;
    assert_eq!(m["message"]["extra"]["embeds"][0]["description"], "Test için iyi akşamlar");

    // Statistics.
    community_panel(&s, &tok, "POST", "/api/admin/store/istatistik", json!({"enabled": true})).await;
    kerem.event("commands.changed").await;
    kerem.ok("command.run", json!({"channel": "#genel", "name": "stats"})).await;
    let m = kerem.event_where("message.new", |d| d["message"]["from"] == "istatistik-botu").await;
    assert_eq!(m["message"]["extra"]["embeds"][0]["fields"][0]["name"], "Üyeler");

    // Feeds: the first check only remembers, later ones post new items.
    let body = Arc::new(std::sync::Mutex::new(rss(&[("a1", "Eski yazı")])));
    let url = feed_server(body.clone()).await;
    let (st, v) = community_panel(&s, &tok, "POST", "/api/admin/store/besleme", json!({"enabled": true, "config": {"feeds": [{"url": "ftp://x", "channel": genel}]}})).await;
    assert_eq!(st, 400, "{v}");
    community_panel(&s, &tok, "POST", "/api/admin/store/besleme", json!({"enabled": true, "config": {"every": 10, "feeds": [{"url": url, "channel": genel}]}})).await;
    let (_, v) = community_panel(&s, &tok, "POST", "/api/admin/store/besleme/action", json!({"action": "check"})).await;
    assert_eq!(v["result"]["posted"], 0, "{v}");
    assert_eq!(v["result"]["errors"], json!([]));
    *body.lock().unwrap() = rss(&[("a2", "Yeni yazı"), ("a1", "Eski yazı")]);
    let (_, v) = community_panel(&s, &tok, "POST", "/api/admin/store/besleme/action", json!({"action": "check"})).await;
    assert_eq!(v["result"]["posted"], 1, "{v}");
    let m = kerem.event_where("message.new", |d| d["message"]["from"] == "besleme-botu").await;
    assert_eq!(m["message"]["extra"]["embeds"][0]["title"], "Yeni yazı");
    assert_eq!(m["message"]["extra"]["embeds"][0]["url"], "https://ornek.com/a2");
    assert_eq!(m["message"]["extra"]["embeds"][0]["footer"]["text"], "Örnek Haber");

    // Turning a bot off takes its commands away; the audit log has it all.
    community_panel(&s, &tok, "POST", "/api/admin/store/cekilis", json!({"enabled": false})).await;
    let l = ece.ok("command.list", json!({"channel": "#genel"})).await;
    assert!(!l["commands"].as_array().unwrap().iter().any(|c| c["name"] == "pick"));
    assert_eq!(ece.err("command.run", json!({"channel": "#genel", "name": "pick", "text": "a | b"})).await, "unknown_command");
    let log = deniz.ok("audit.list", json!({"action": "store."})).await;
    let actions: Vec<&str> = log["entries"].as_array().unwrap().iter().filter_map(|e| e["action"].as_str()).collect();
    assert!(actions.contains(&"store.enable") && actions.contains(&"store.disable") && actions.contains(&"store.warn"), "{actions:?}");
}

/// Feeds on the local network are refused unless the server allows it.
#[tokio::test]
async fn store_feeds_refuse_private_addresses() {
    let s = start("open").await;
    let deniz = s.user("Deniz").await;
    let genel = magnupd::db::channel_by_name(&s.app.db.lock().unwrap(), "#genel").unwrap().unwrap().id;
    let url = feed_server(Arc::new(std::sync::Mutex::new(rss(&[("a", "b")])))).await;
    community_panel(&s, &deniz.token, "POST", "/api/admin/store/besleme", json!({"enabled": true, "config": {"feeds": [{"url": url, "channel": genel}]}})).await;
    let (_, v) = community_panel(&s, &deniz.token, "POST", "/api/admin/store/besleme/action", json!({"action": "check"})).await;
    assert!(v["result"]["errors"][0].as_str().unwrap().contains("yerel ağ"), "{v}");
}

/// Bot token scopes: what a bot may do and read.
#[tokio::test]
async fn bot_scopes_limit_what_tokens_do() {
    let s = start("open").await;
    let mut deniz = s.user("Deniz").await;
    let mut ece = s.user("Ece").await;
    ece.ok("channel.join", json!({"name": "#oda"})).await;
    let http = reqwest::Client::new();
    let r: Value = http.post(format!("{}/api/admin/bots", s.base)).bearer_auth(&deniz.token)
        .json(&json!({"username": "kisitli", "channels": ["#genel", "#oda"], "scopes": ["messages.send"]})).send().await.unwrap().json().await.unwrap();
    let bot_id = r["id"].as_i64().unwrap();
    let mut bot = s.resume(r["token"].as_str().unwrap()).await;
    bot.ok("msg.send", json!({"target": "#genel", "text": "merhaba"})).await;
    let m = ece.event_where("message.new", |d| d["message"]["from"] == "kisitli").await;
    let mid = m["message"]["id"].as_i64().unwrap();
    assert_eq!(bot.err("msg.react", json!({"id": mid, "emoji": "👍"})).await, "forbidden");
    assert_eq!(bot.err("command.register", json!({"commands": []})).await, "forbidden");
    assert_eq!(bot.err("msg.send", json!({"target": "@Ece", "text": "özel"})).await, "forbidden");
    // A scheduled private message or a nudge is a private message too.
    assert_eq!(bot.err("msg.schedule", json!({"target": "@Ece", "text": "sonra", "at": magnupd::util::now_ms() + 3_600_000})).await, "forbidden");
    assert_eq!(bot.err("fun.send", json!({"target": "@Ece", "kind": "nudge"})).await, "forbidden");
    assert_eq!(bot.err("msg.history", json!({"target": "#genel"})).await, "forbidden");
    // Without messages.read the bot does not see people's messages.
    ece.ok("msg.send", json!({"target": "#genel", "text": "görmemeli"})).await;
    bot.no_event("message.new").await;
    // Reading only #oda.
    let oda = magnupd::db::channel_by_name(&s.app.db.lock().unwrap(), "#oda").unwrap().unwrap().id;
    let (st, _) = community_panel(&s, &deniz.token, "POST", &format!("/api/admin/bots/{bot_id}/scopes"), json!({"scopes": ["messages.send", "messages.read", "reactions"], "read_channels": [oda]})).await;
    assert_eq!(st, 200);
    let (st, _) = community_panel(&s, &deniz.token, "POST", &format!("/api/admin/bots/{bot_id}/scopes"), json!({"scopes": ["her-sey"]})).await;
    assert_eq!(st, 400);
    ece.ok("msg.send", json!({"target": "#genel", "text": "yine görmemeli"})).await;
    ece.ok("msg.send", json!({"target": "#oda", "text": "bunu görür"})).await;
    let m = bot.event("message.new").await;
    assert_eq!(m["message"]["text"], "bunu görür");
    bot.ok("msg.react", json!({"id": mid, "emoji": "👍"})).await;
    assert_eq!(bot.err("msg.history", json!({"target": "#genel"})).await, "forbidden");
    bot.ok("msg.history", json!({"target": "#oda"})).await;
    // A search without a channel would cover #genel too.
    assert_eq!(bot.err("msg.search", json!({"query": "görmemeli"})).await, "forbidden");
    assert_eq!(bot.err("msg.search", json!({"query": "görmemeli", "target": "#genel"})).await, "forbidden");
    bot.ok("msg.search", json!({"query": "görür", "target": "#oda"})).await;
    // The panel shows the scopes; a bot made before 2.0 (no row) keeps everything.
    let (_, v) = community_panel(&s, &deniz.token, "GET", "/api/admin/bots", json!({})).await;
    let b = v["bots"].as_array().unwrap().iter().find(|b| b["username"] == "kisitli").unwrap();
    assert_eq!(b["scopes"], json!(["messages.read", "messages.send", "reactions"]));
    assert_eq!(b["origin"]["kind"], "own");
    assert_eq!(v["scopes"].as_array().unwrap().len(), 11);
    s.app.db.lock().unwrap().execute("DELETE FROM bot_scopes WHERE bot_id = ?1", [bot_id]).unwrap();
    s.app.bots.reload();
    bot.ok("msg.send", json!({"target": "@Ece", "text": "artık olur"})).await;
    let (_, v) = community_panel(&s, &deniz.token, "GET", "/api/admin/bots", json!({})).await;
    assert_eq!(v["bots"].as_array().unwrap().iter().find(|b| b["username"] == "kisitli").unwrap()["legacy"], true);
    // A new bot without a list gets the default set.
    let (_, r) = community_panel(&s, &deniz.token, "POST", "/api/admin/bots", json!({"username": "varsayilan"})).await;
    let mut b2 = s.resume(r["token"].as_str().unwrap()).await;
    b2.ok("command.register", json!({"commands": []})).await;
    assert_eq!(b2.err("channel.kick", json!({"name": "#genel", "user": "Ece"})).await, "forbidden");
    let _ = deniz.ok("ping", json!({})).await;
}

/// The community catalog: submit, review in the directory, install on a server.
#[tokio::test]
async fn catalog_submit_review_and_install() {
    let d = community_start(|c| {
        c.directory.enabled = true;
        c.directory.allow_http = true;
    })
    .await;
    // The directory runs on this machine: the development switch lets the catalog reach it.
    let s = community_start(|c| c.bots.allow_private_hosts = true).await;
    let dir_admin = d.user("Dizin").await;
    let deniz = s.user("Deniz").await;
    let mut ece = s.user("Ece").await;
    {
        let c = s.app.db.lock().unwrap();
        let mut cm = magnupd::community::load(&c);
        cm.discovery.directory_url = d.base.clone();
        magnupd::community::save(&c, &cm).unwrap();
    }
    let http = reqwest::Client::new();
    // Not a directory: no catalog.
    assert_eq!(http.get(format!("{}/api/directory/bots", s.base)).send().await.unwrap().status(), 404);
    let entry = json!({"name": "Hava Durumu", "description": "Şehirlerin hava durumunu söyler.", "homepage": "https://ornek.com/hava", "source": "https://git.ornek.com/hava",
        "author": "Ece Geliştirir", "permissions": ["messages.send", "dm"],
        "manifest": {"username": "hava", "display_name": "Hava", "commands": [{"name": "hava", "description": "Hava durumu", "options": [{"name": "şehir", "type": "string", "required": true}]}],
            "setup": "Anahtarı HAVA_TOKEN olarak verin.", "webhook": true}});
    let bad = http.post(format!("{}/api/directory/bots", d.base)).json(&json!({"name": "x"})).send().await.unwrap();
    assert_eq!(bad.status(), 400);
    let r: Value = http.post(format!("{}/api/directory/bots", d.base)).json(&entry).send().await.unwrap().json().await.unwrap();
    assert_eq!(r["status"], "pending");
    assert_eq!(r["slug"], "hava-durumu");
    let key = r["edit_key"].as_str().unwrap().to_string();
    let l: Value = http.get(format!("{}/api/directory/bots", d.base)).send().await.unwrap().json().await.unwrap();
    assert_eq!(l["total"], 0, "pending entries are not listed");
    let up = http.post(format!("{}/api/directory/bots/hava-durumu", d.base)).header("x-magnup-edit-key", "yanlis").json(&entry).send().await.unwrap();
    assert_eq!(up.status(), 403);
    let up = http.post(format!("{}/api/directory/bots/hava-durumu", d.base)).header("x-magnup-edit-key", &key).json(&entry).send().await.unwrap();
    assert_eq!(up.status(), 200);
    // The directory admin approves it.
    let (st, v) = community_panel(&d, &dir_admin.token, "GET", "/api/admin/catalog/review", json!({})).await;
    assert_eq!(st, 200);
    assert_eq!(v["entries"][0]["status"], "pending");
    let (st, _) = community_panel(&s, &deniz.token, "GET", "/api/admin/catalog/review", json!({})).await;
    assert_eq!(st, 404, "only a directory reviews");
    // An approval names the version that was reviewed.
    let (st, _) = community_panel(&d, &dir_admin.token, "POST", "/api/admin/catalog/review", json!({"slug": "hava-durumu", "status": "approved", "updated": 1})).await;
    assert_eq!(st, 409);
    let (st, _) = community_panel(&d, &dir_admin.token, "POST", "/api/admin/catalog/review", json!({"slug": "hava-durumu", "status": "approved", "updated": v["entries"][0]["updated"]})).await;
    assert_eq!(st, 200);
    let l: Value = http.get(format!("{}/api/directory/bots?q=HAVA", d.base)).send().await.unwrap().json().await.unwrap();
    assert_eq!(l["total"], 1);
    assert_eq!(l["bots"][0]["third_party"], true);
    // The server's owner browses and installs.
    let (st, v) = community_panel(&s, &deniz.token, "GET", "/api/admin/catalog", json!({})).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["catalog"]["bots"][0]["slug"], "hava-durumu");
    assert_eq!(v["error"], Value::Null);
    let (st, r) = community_panel(&s, &deniz.token, "POST", "/api/admin/catalog/install", json!({"slug": "hava-durumu", "channels": ["#genel"]})).await;
    assert_eq!(st, 200, "{r}");
    assert_eq!(r["username"], "hava");
    assert!(r["webhook"].as_str().unwrap().contains("/api/hooks/"));
    assert_eq!(r["setup"], "Anahtarı HAVA_TOKEN olarak verin.");
    let mut bot = s.resume(r["token"].as_str().unwrap()).await;
    // Its commands are in the menu at once, "not connected" until it is.
    drop(bot.ok("ping", json!({})).await);
    let l = ece.ok("command.list", json!({"channel": "#genel"})).await;
    let h = l["commands"].as_array().unwrap().iter().find(|c| c["name"] == "hava").unwrap();
    assert_eq!(h["bot"], "hava");
    // Scopes come from the entry (commands added because it has commands).
    assert_eq!(bot.err("msg.react", json!({"id": 1, "emoji": "👍"})).await, "forbidden");
    bot.ok("msg.send", json!({"target": "#genel", "text": "Hava güneşli ☀️"})).await;
    let (_, v) = community_panel(&s, &deniz.token, "GET", "/api/admin/bots", json!({})).await;
    let b = v["bots"].as_array().unwrap().iter().find(|b| b["username"] == "hava").unwrap();
    assert_eq!(b["origin"]["kind"], "catalog");
    assert_eq!(b["origin"]["author"], "Ece Geliştirir");
    assert_eq!(b["scopes"], json!(["commands", "dm", "messages.send"]));
    let (_, v) = community_panel(&s, &deniz.token, "GET", "/api/admin/catalog", json!({})).await;
    assert_eq!(v["installed"][0]["username"], "hava");
    // Deleting the bot deletes the webhook the install made for it.
    let hook = r["webhook"].as_str().unwrap().to_string();
    assert!(http.post(&hook).json(&json!({"text": "önce"})).send().await.unwrap().status().is_success());
    let (st, _) = community_panel(&s, &deniz.token, "DELETE", &format!("/api/admin/bots/{}", b["id"]), json!({})).await;
    assert_eq!(st, 200);
    assert!(!http.post(&hook).json(&json!({"text": "sonra"})).send().await.unwrap().status().is_success());
    // Hidden in the directory: no longer installable.
    community_panel(&d, &dir_admin.token, "POST", "/api/admin/catalog/review", json!({"slug": "hava-durumu", "status": "hidden"})).await;
    let (st, _) = community_panel(&s, &deniz.token, "POST", "/api/admin/catalog/install", json!({"slug": "hava-durumu", "channels": []})).await;
    assert_eq!(st, 400);
}

/// Lua scripts: only the owner, events, commands, the sandbox, logs and test runs.
#[tokio::test]
async fn lua_scripts_owner_only_events_and_sandbox() {
    let s = start("open").await;
    let mut deniz = s.user("Deniz").await;
    let mut ece = s.user("Ece").await;
    let kerem = s.user("Kerem").await;
    let kerem_id = magnupd::db::user_by_name(&s.app.db.lock().unwrap(), "Kerem").unwrap().unwrap().id;
    give(&s.app, kerem_id, "admin");
    let role = {
        let c = s.app.db.lock().unwrap();
        magnupd::perms::create_role(&c, "Oyuncu", None, 0, magnupd::util::now_ms()).unwrap()
    };
    let code = r##"
magnup.on("message", function(m)
  if m.text == "ping" then m:reply("pong") end
end)
magnup.command("sayaç", "Sayacı artırır", function(ctx)
  local n = (magnup.store.get("n") or 0) + 1
  magnup.store.set("n", n)
  ctx:reply("Sayaç: " .. n)
end)
magnup.command{name = "oyuncu", description = "Oyuncu rolünü verir", run = function(ctx)
  magnup.role_add(ctx.user, "Oyuncu")
  ctx:reply_private("Artık oyuncusun")
end}
magnup.command("döngü", "Sonsuz döngü", function(ctx) while true do end end)
"##;
    // Admins cannot see or change scripts; the owner can.
    let (st, v) = community_panel(&s, &kerem.token, "GET", "/api/admin/scripts", json!({})).await;
    assert_eq!((st, v["owner"].as_bool()), (200, Some(false)));
    let (st, _) = community_panel(&s, &kerem.token, "POST", "/api/admin/scripts", json!({"name": "x", "code": "print(1)"})).await;
    assert_eq!(st, 403);
    let (st, v) = community_panel(&s, &deniz.token, "POST", "/api/admin/scripts", json!({"name": "Selamcı", "code": code, "roles": [role]})).await;
    assert_eq!(st, 200, "{v}");
    assert_eq!(v["load_error"], Value::Null);
    assert_eq!(v["meta"]["events"], json!(["message"]));
    let id = v["id"].as_i64().unwrap();
    let (st, _) = community_panel(&s, &kerem.token, "GET", &format!("/api/admin/scripts/{id}"), json!({})).await;
    assert_eq!(st, 403);
    let (st, _) = community_panel(&s, &kerem.token, "POST", &format!("/api/admin/scripts/{id}/enabled"), json!({"enabled": true})).await;
    assert_eq!(st, 403);
    // A powerful role cannot be handed out by a script.
    let moder = magnupd::perms::role_by_builtin(&s.app.db.lock().unwrap(), "moderator").unwrap().unwrap().id;
    let (st, _) = community_panel(&s, &deniz.token, "POST", "/api/admin/scripts", json!({"id": id, "name": "Selamcı", "code": code, "roles": [moder]})).await;
    assert_eq!(st, 400);
    // A test run changes nothing and says what would happen.
    let (_, t) = community_panel(&s, &deniz.token, "POST", &format!("/api/admin/scripts/{id}/test"), json!({"event": "message", "sample": {"text": "ping"}})).await;
    assert_eq!(t["ok"], true, "{t}");
    assert_eq!(t["actions"][0]["action"], "send");
    assert_eq!(t["actions"][0]["detail"]["text"], "pong");
    ece.no_event("message.new").await;
    // On: commands appear, events arrive.
    let (st, v) = community_panel(&s, &deniz.token, "POST", &format!("/api/admin/scripts/{id}/enabled"), json!({"enabled": true})).await;
    assert_eq!(st, 200, "{v}");
    let bot = v["bot"].as_str().unwrap().to_string();
    assert!(bot.starts_with("betik-"));
    ece.event("commands.changed").await;
    ece.ok("msg.send", json!({"target": "#genel", "text": "ping"})).await;
    let m = ece.event_where("message.new", |d| d["message"]["from"] == bot.as_str()).await;
    assert_eq!(m["message"]["text"], "pong");
    ece.ok("command.run", json!({"channel": "#genel", "name": "sayaç"})).await;
    let m = ece.event_where("message.new", |d| d["message"]["from"] == bot.as_str() && d["message"]["extra"]["interaction"].is_object()).await;
    assert_eq!(m["message"]["text"], "Sayaç: 1");
    ece.ok("command.run", json!({"channel": "#genel", "name": "sayac"})).await;
    let m = ece.event_where("message.new", |d| d["message"]["from"] == bot.as_str() && d["message"]["extra"]["interaction"].is_object()).await;
    assert_eq!(m["message"]["text"], "Sayaç: 2");
    ece.ok("command.run", json!({"channel": "#genel", "name": "oyuncu"})).await;
    let e = ece.event("message.ephemeral").await;
    assert_eq!(e["message"]["text"], "Artık oyuncusun");
    assert!(magnupd::db::user_by_name(&s.app.db.lock().unwrap(), "Ece").unwrap().unwrap().roles.contains(&role));
    // An endless loop is stopped; the person gets an answer, the log says why, the server lives on.
    ece.ok("command.run", json!({"channel": "#genel", "name": "döngü"})).await;
    let e = ece.event("message.ephemeral").await;
    assert!(e["message"]["text"].as_str().unwrap().contains("hata"), "{e}");
    let (_, v) = community_panel(&s, &deniz.token, "GET", &format!("/api/admin/scripts/{id}"), json!({})).await;
    assert!(v["logs"].as_array().unwrap().iter().any(|l| l["level"] == "error" && l["text"].as_str().unwrap().contains("sınırını aştı")), "{v}");
    assert_eq!(v["errors"], 1);
    assert_eq!(v["keys"], 1);
    deniz.ok("ping", json!({})).await;
    // A script that does not load cannot be turned on; saving it turns it off.
    let (_, v) = community_panel(&s, &deniz.token, "POST", "/api/admin/scripts", json!({"id": id, "name": "Selamcı", "code": "os.execute('rm -rf /')", "roles": [role]})).await;
    assert!(v["load_error"].as_str().is_some(), "{v}");
    assert_eq!(v["enabled"], false);
    let (st, _) = community_panel(&s, &deniz.token, "POST", &format!("/api/admin/scripts/{id}/enabled"), json!({"enabled": true})).await;
    assert_eq!(st, 400);
    let l = ece.ok("command.list", json!({"channel": "#genel"})).await;
    assert!(!l["commands"].as_array().unwrap().iter().any(|c| c["name"] == "sayaç"));
    // Audit log and deletion.
    let log = deniz.ok("audit.list", json!({"action": "script."})).await;
    let actions: Vec<&str> = log["entries"].as_array().unwrap().iter().filter_map(|e| e["action"].as_str()).collect();
    assert!(actions.contains(&"script.create") && actions.contains(&"script.enable") && actions.contains(&"script.update"), "{actions:?}");
    let (st, _) = community_panel(&s, &deniz.token, "DELETE", &format!("/api/admin/scripts/{id}"), json!({})).await;
    assert_eq!(st, 200);
    assert!(magnupd::db::user_by_name(&s.app.db.lock().unwrap(), &bot).unwrap().is_none());
}

/// Toplu mesaj silme (karar 0050 §L): the permission, every mode, pinned messages and files,
/// the event, the audit entry and the optional system line.
#[tokio::test]
async fn channel_purge_modes_permission_and_notice() {
    let s = start("open").await;
    let mut owner = s.user("Ayse").await; // first account: the owner
    let mut cem = s.user("Cem").await;
    let mut dila = s.user("Dila").await;

    // Some messages from each, one pinned.
    let mut ids = vec![];
    for i in 0..6 {
        ids.push(owner.ok("msg.send", json!({"target": "#genel", "text": format!("ayşe {i}")})).await["message"]["id"].as_i64().unwrap());
        cem.ok("msg.send", json!({"target": "#genel", "text": format!("cem {i}")})).await;
        dila.ok("msg.send", json!({"target": "#genel", "text": format!("dila {i}")})).await;
    }
    owner.ok("msg.pin", json!({"id": ids[0]})).await;

    // Without the permission: no.
    assert_eq!(cem.err("channel.purge.preview", json!({"name": "#genel", "mode": "all"})).await, "forbidden");
    assert_eq!(cem.err("channel.purge", json!({"name": "#genel", "mode": "user", "user": "Dila"})).await, "forbidden");

    // A role with "purge" can.
    let purge_bit = 1u64 << 31;
    let list = owner.ok("role.list", json!({})).await;
    assert!(list["perm_list"].as_array().unwrap().iter().any(|p| p["key"] == "purge" && p["bit"] == purge_bit && p["channel"] == true));
    let role = owner.ok("role.create", json!({"name": "Temizlik", "perms": purge_bit})).await["role"]["id"].as_i64().unwrap();
    owner.ok("role.assign", json!({"role": role, "user": "Cem", "on": true})).await;

    // Preview counts, the pinned one excluded by default.
    let p = cem.ok("channel.purge.preview", json!({"name": "#genel", "mode": "user", "user": "Dila"})).await;
    assert_eq!(p["count"], 6);
    let p = cem.ok("channel.purge.preview", json!({"name": "#genel", "mode": "last", "count": 4})).await;
    assert_eq!(p["count"], 4);

    // One person's messages.
    let r = cem.ok("channel.purge", json!({"name": "#genel", "mode": "user", "user": "Dila"})).await;
    assert_eq!(r["deleted"], 6);
    let ev = dila.event("channel.purged").await;
    assert_eq!((ev["target"].as_str(), ev["count"].as_i64(), ev["by"].as_str()), (Some("#genel"), Some(6), Some("Cem")));
    // The system line (on by default).
    let sys = dila.event_where("message.new", |d| d["message"]["extra"]["system"]["kind"] == "purge").await;
    assert!(sys["message"]["text"].as_str().unwrap().contains("Dila adlı kişinin 6 mesajı sildi"));
    let h = owner.ok("msg.history", json!({"target": "#genel", "limit": 100})).await;
    assert!(!h["messages"].as_array().unwrap().iter().any(|m| m["from"] == "Dila" && m["extra"]["system"].is_null()));

    // The last 3 messages (the system line counts as one).
    let r = cem.ok("channel.purge", json!({"name": "#genel", "mode": "last", "count": 3})).await;
    assert_eq!(r["deleted"], 3);

    // The whole channel needs the name as confirmation; the pinned message stays.
    assert_eq!(cem.err("channel.purge", json!({"name": "#genel", "mode": "all"})).await, "bad_request");
    // The notice can be turned off.
    {
        let mut st = s.app.settings();
        st.privacy.purge_notice = false;
        s.app.save_settings(st).unwrap();
    }
    let r = cem.ok("channel.purge", json!({"name": "#genel", "mode": "all", "confirm": "#genel"})).await;
    assert!(r["deleted"].as_i64().unwrap() > 0);
    // Cem is not an administrator: the owner's messages stay (ranked above him).
    let h = owner.ok("msg.history", json!({"target": "#genel", "limit": 100})).await;
    let left = h["messages"].as_array().unwrap();
    assert!(!left.is_empty() && left.iter().all(|m| m["from"] == "Ayse"), "only the owner's messages: {left:?}");
    assert_eq!(left.len(), 6);
    assert_eq!(cem.ok("channel.purge.preview", json!({"name": "#genel", "mode": "all", "include_pinned": true})).await["count"], 0);

    // A date range in the future finds nothing; the owner takes everything, pinned too.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    let p = owner.ok("channel.purge.preview", json!({"name": "#genel", "mode": "range", "from": now + 60_000, "to": now + 120_000})).await;
    assert_eq!(p["count"], 0);
    let r = owner.ok("channel.purge", json!({"name": "#genel", "mode": "all", "confirm": "#GENEL", "include_pinned": true})).await;
    assert_eq!(r["deleted"], 6);
    assert!(owner.ok("msg.history", json!({"target": "#genel", "limit": 100})).await["messages"].as_array().unwrap().is_empty());

    // Audit entries.
    let n: i64 = s.app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM audit WHERE action = 'channel.purge'", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 4);
}

/// Passkeys without a name (karar 0050 §F): new passkeys are asked to be discoverable; a
/// nameless begin lists no passkeys; the answer's user handle names the account, in the
/// app and in the panel; a handle that does not match the passkey, or a missing one, is
/// refused; a given name must still match; open nameless requests are capped per address.
#[tokio::test]
async fn passkeys_discoverable_login() {
    let dir = tempfile::tempdir().unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let origin = format!("http://localhost:{port}");
    let cfg = Config { name: "Yerel".into(), public_url: origin.clone(), data_dir: dir.path().to_path_buf(), registration: "open".into(), skip_setup: true, ..Config::default() };
    let app = App::open(cfg).unwrap();
    let router = magnupd::router(app.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let s = Server { app, base: format!("http://127.0.0.1:{port}"), _dir: dir };
    let mut deniz = s.user("Deniz").await;
    let mut ece = s.user("Ece").await;

    let mut key = soft_key::Key::new();
    let b = deniz.ok("account.passkey.begin", json!({"password": "parola123"})).await;
    assert_eq!(b["options"]["publicKey"]["authenticatorSelection"]["residentKey"], "preferred");
    deniz.ok("account.passkey.finish", json!({"challenge": b["challenge"], "credential": key.create(&b["options"], &origin), "name": "Telefon"})).await;
    let deniz_handle = key.handle.clone();
    // Ece has a passkey of her own, so her user handle exists.
    let mut ece_key = soft_key::Key::new();
    ece_key.id = vec![7; 32];
    let b = ece.ok("account.passkey.begin", json!({"password": "parola123"})).await;
    ece.ok("account.passkey.finish", json!({"challenge": b["challenge"], "credential": ece_key.create(&b["options"], &origin)})).await;

    // A nameless login: no allowed list, the passkey names the account.
    let mut c = s.client().await;
    let b = c.ok("auth.passkey.begin", json!({})).await;
    assert!(b["options"]["publicKey"]["allowCredentials"].as_array().is_none_or(|a| a.is_empty()), "{b}");
    assert_eq!(b["options"]["publicKey"]["userVerification"], "required");
    let r = c.ok("auth.login", json!({"passkey": {"challenge": b["challenge"], "credential": key.get_discoverable(&b["options"], &origin)}, "device": "Tarayıcı"})).await;
    assert_eq!(r["user"]["username"], "Deniz");
    c.event("ready").await;

    // Deniz's passkey under Ece's user handle is refused, and so is an answer without one.
    let mut c2 = s.client().await;
    let b = c2.ok("auth.passkey.begin", json!({"login": ""})).await;
    key.handle = ece_key.handle.clone();
    assert_eq!(c2.err("auth.login", json!({"passkey": {"challenge": b["challenge"], "credential": key.get_discoverable(&b["options"], &origin)}})).await, "unauthorized");
    key.handle = deniz_handle;
    let b = c2.ok("auth.passkey.begin", json!({})).await;
    assert_eq!(c2.err("auth.login", json!({"passkey": {"challenge": b["challenge"], "credential": key.get(&b["options"], &origin)}})).await, "unauthorized");
    // With a name given, it must be the passkey's account.
    let b = c2.ok("auth.passkey.begin", json!({})).await;
    assert_eq!(c2.err("auth.login", json!({"login": "Ece", "passkey": {"challenge": b["challenge"], "credential": key.get_discoverable(&b["options"], &origin)}})).await, "unauthorized");
    let b = c2.ok("auth.passkey.begin", json!({})).await;
    let r = c2.ok("auth.login", json!({"login": "Deniz", "passkey": {"challenge": b["challenge"], "credential": key.get_discoverable(&b["options"], &origin)}})).await;
    assert_eq!(r["user"]["username"], "Deniz");

    // At most three open nameless requests per address: the oldest goes first.
    let mut c3 = s.client().await;
    let first = c3.ok("auth.passkey.begin", json!({})).await;
    for _ in 0..3 {
        c3.ok("auth.passkey.begin", json!({})).await;
    }
    assert_eq!(c3.err("auth.login", json!({"passkey": {"challenge": first["challenge"], "credential": key.get_discoverable(&first["options"], &origin)}})).await, "expired");

    // The panel: begin without a name, log in without a name.
    let http = reqwest::Client::new();
    let b: Value = http.post(format!("{}/api/admin/passkey/begin", s.base)).json(&json!({})).send().await.unwrap().json().await.unwrap();
    let answer = key.get_discoverable(&b["options"], &origin);
    let r: Value = http.post(format!("{}/api/admin/login", s.base)).json(&json!({"passkey": {"challenge": b["challenge"], "credential": answer}})).send().await.unwrap().json().await.unwrap();
    assert!(r["token"].as_str().is_some(), "{r}");
    assert_eq!(r["user"]["username"], "Deniz");
    // Ece is not an admin: her passkey opens no panel.
    let b: Value = http.post(format!("{}/api/admin/passkey/begin", s.base)).json(&json!({"login": ""})).send().await.unwrap().json().await.unwrap();
    let st = http.post(format!("{}/api/admin/login", s.base)).json(&json!({"passkey": {"challenge": b["challenge"], "credential": ece_key.get_discoverable(&b["options"], &origin)}})).send().await.unwrap().status();
    assert_eq!(st, 403);
    // Without a passkey and without a name nothing happens.
    let st = http.post(format!("{}/api/admin/login", s.base)).json(&json!({})).send().await.unwrap().status();
    assert_eq!(st, 401);
}

/// Lua scripts (karar 0050 §G): bots' messages with `{bots = true}`, never their own, and a
/// chain limit between bots; private messages to the script's own bot (never between two
/// people) with a private answer.
#[tokio::test]
async fn lua_scripts_bot_messages_and_private_messages() {
    let s = start("open").await;
    let deniz = s.user("Deniz").await;
    let mut ece = s.user("Ece").await;
    let mut kerem = s.user("Kerem").await;
    let script = |tag: &str| {
        format!(
            r##"
magnup.on("message", function(m)
  if m.bot then m:reply("{tag}: " .. m.text) end
end, {{bots = true}})
magnup.on("dm", function(m) m:reply("{tag} özel: " .. m.text) end)
"##
        )
    };
    let mut bots = Vec::new();
    let mut ids = Vec::new();
    for tag in ["A", "B"] {
        let (st, v) = community_panel(&s, &deniz.token, "POST", "/api/admin/scripts", json!({"name": format!("Yankı {tag}"), "code": script(tag)})).await;
        assert_eq!(st, 200, "{v}");
        assert_eq!(v["meta"]["events"], json!(["message", "dm"]));
        assert_eq!(v["meta"]["bots"], json!(["message"]));
        let id = v["id"].as_i64().unwrap();
        let (st, v) = community_panel(&s, &deniz.token, "POST", &format!("/api/admin/scripts/{id}/enabled"), json!({"enabled": true})).await;
        assert_eq!(st, 200, "{v}");
        bots.push(v["bot"].as_str().unwrap().to_string());
        ids.push(id);
    }
    // Both script bots are in #genel (they write there when answering).
    for b in &bots {
        let c = s.app.db.lock().unwrap();
        let ch = magnupd::db::channel_by_name(&c, "#genel").unwrap().unwrap();
        let u = magnupd::db::user_by_name(&c, b).unwrap().unwrap();
        magnupd::db::add_member(&c, ch.id, u.id, "member", magnupd::util::now_ms()).unwrap();
    }
    // A person's message: these handlers only listen to bots.
    ece.ok("msg.send", json!({"target": "#genel", "text": "selam"})).await;
    // An outside bot writes: both scripts answer it, then each other once; the answers to
    // the answers are three hops from a person and reach no script.
    let http = reqwest::Client::new();
    let r: Value = http.post(format!("{}/api/admin/bots", s.base)).bearer_auth(&deniz.token).json(&json!({"username": "haber", "channels": ["#genel"]})).send().await.unwrap().json().await.unwrap();
    let mut haber = s.resume(r["token"].as_str().unwrap()).await;
    haber.ok("msg.send", json!({"target": "#genel", "text": "duyuru"})).await;
    let mut seen = std::collections::BTreeSet::new();
    while seen.len() < 4 {
        let m = ece.event_where("message.new", |d| d["message"]["from"].as_str().is_some_and(|f| f.starts_with("betik-"))).await;
        seen.insert(m["message"]["text"].as_str().unwrap().to_string());
    }
    assert_eq!(seen.into_iter().collect::<Vec<_>>(), vec!["A: B: duyuru", "A: duyuru", "B: A: duyuru", "B: duyuru"]);
    tokio::time::sleep(Duration::from_millis(800)).await;
    let h = ece.ok("msg.history", json!({"target": "#genel", "limit": 50})).await;
    let from_scripts = h["messages"].as_array().unwrap().iter().filter(|m| m["from"].as_str().is_some_and(|f| f.starts_with("betik-"))).count();
    assert_eq!(from_scripts, 4, "the chain stops: {h}");
    // A private message to a script's bot: only that script answers, privately.
    let runs = |s: &Server| -> i64 { s.app.db.lock().unwrap().query_row("SELECT SUM(runs) FROM scripts", [], |r| r.get(0)).unwrap() };
    let before = runs(&s);
    ece.ok("msg.send", json!({"target": format!("@{}", bots[0]), "text": "merhaba"})).await;
    let m = ece.event_where("message.new", |d| d["message"]["from"] == bots[0].as_str()).await;
    assert_eq!(m["message"]["text"], "A özel: merhaba");
    assert_eq!(m["message"]["target"], format!("@{}", bots[0]));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(runs(&s), before + 1, "script B did not run");
    // Between two people: no script hears it.
    ece.ok("msg.send", json!({"target": "@Kerem", "text": "aramızda"})).await;
    kerem.event_where("message.new", |d| d["message"]["text"] == "aramızda").await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(runs(&s), before + 1);
    // The panel's test run knows the new event.
    let (_, t) = community_panel(&s, &deniz.token, "POST", &format!("/api/admin/scripts/{}/test", ids[1]), json!({"event": "dm", "sample": {"text": "deneme"}})).await;
    assert_eq!(t["ok"], true, "{t}");
    assert_eq!(t["actions"][0]["detail"]["target"], "@Deniz");
    assert_eq!(t["actions"][0]["detail"]["text"], "B özel: deneme");
}

/// "Typing", poll votes and system lines reach only bots that may read the channel
/// (karar 0050 §I).
#[tokio::test]
async fn channel_events_respect_bot_read_scopes() {
    let s = start("open").await;
    let deniz = s.user("Deniz").await;
    let mut ece = s.user("Ece").await;
    ece.ok("channel.join", json!({"name": "#oda"})).await;
    let http = reqwest::Client::new();
    let r: Value = http.post(format!("{}/api/admin/bots", s.base)).bearer_auth(&deniz.token)
        .json(&json!({"username": "okuyucu", "channels": ["#genel", "#oda"], "scopes": ["messages.send", "messages.read"]})).send().await.unwrap().json().await.unwrap();
    let bot_id = r["id"].as_i64().unwrap();
    let mut bot = s.resume(r["token"].as_str().unwrap()).await;
    let oda = magnupd::db::channel_by_name(&s.app.db.lock().unwrap(), "#oda").unwrap().unwrap().id;
    let (st, _) = community_panel(&s, &deniz.token, "POST", &format!("/api/admin/bots/{bot_id}/scopes"), json!({"scopes": ["messages.send", "messages.read"], "read_channels": [oda]})).await;
    assert_eq!(st, 200);
    ece.ok("typing", json!({"target": "#genel"})).await;
    bot.no_event("typing").await;
    ece.ok("typing", json!({"target": "#oda"})).await;
    let t = bot.event("typing").await;
    assert_eq!((t["target"].as_str(), t["user"].as_str()), (Some("#oda"), Some("Ece")));
    // A poll in #genel: neither the poll nor its votes reach the bot.
    let m = ece.ok("msg.send", json!({"target": "#genel", "text": "", "poll": {"question": "Çay mı kahve mi?", "options": ["Çay", "Kahve"]}})).await;
    let id = m["message"]["id"].as_i64().unwrap();
    ece.ok("msg.vote", json!({"id": id, "options": [0]})).await;
    bot.no_event("poll.updated").await;
    bot.no_event("message.new").await;
    // Without the read scope at all: nothing.
    let (st, _) = community_panel(&s, &deniz.token, "POST", &format!("/api/admin/bots/{bot_id}/scopes"), json!({"scopes": ["messages.send"], "read_channels": []})).await;
    assert_eq!(st, 200);
    ece.ok("typing", json!({"target": "#oda"})).await;
    bot.no_event("typing").await;
    // People still see it all.
    let mut deniz = deniz;
    deniz.ok("channel.join", json!({"name": "#oda"})).await;
    ece.ok("typing", json!({"target": "#oda"})).await;
    assert_eq!(deniz.event("typing").await["user"], "Ece");
}

/// Retention in small batches (karar 0050 §I): a big backlog is cleared over passes with
/// the lock released in between; pinned messages and live threads stay; private
/// conversations follow the server value when asked to.
#[tokio::test]
async fn retention_deletes_in_batches() {
    let s = start("open").await;
    let mut ayse = s.user("Ayse").await;
    let _cem = s.user("Cem").await;
    ayse.ok("msg.send", json!({"target": "@Cem", "text": "yeni özel"})).await;
    let old = magnupd::util::now_ms() - 40 * 86_400_000;
    let (pinned, root, recent) = {
        let c = s.app.db.lock().unwrap();
        let genel = magnupd::db::channel_by_name(&c, "#genel").unwrap().unwrap().id;
        let a = magnupd::db::user_by_name(&c, "Ayse").unwrap().unwrap().id;
        let cem = magnupd::db::user_by_name(&c, "Cem").unwrap().unwrap().id;
        let conv = magnupd::db::Conv::Channel(genel);
        c.execute_batch("BEGIN").unwrap();
        for i in 0..1_700 {
            magnupd::db::insert_message(&c, conv, a, &format!("eski {i}"), None, old + i).unwrap();
        }
        let dm = magnupd::db::dm_id(&c, a, cem, true).unwrap().unwrap();
        for i in 0..600 {
            magnupd::db::insert_message(&c, magnupd::db::Conv::Dm(dm), a, &format!("eski özel {i}"), None, old + i).unwrap();
        }
        let pinned = magnupd::db::insert_message(&c, conv, a, "sabit", None, old).unwrap();
        magnupd::db::set_pinned(&c, pinned, Some(a), old).unwrap();
        let root = magnupd::db::insert_message(&c, conv, a, "kök konu", None, old).unwrap();
        magnupd::db::insert_message_in(&c, conv, a, "yeni yanıt", None, Some(root), magnupd::util::now_ms()).unwrap();
        let recent = magnupd::db::insert_message(&c, conv, a, "dünkü", None, magnupd::util::now_ms() - 86_400_000).unwrap();
        c.execute_batch("COMMIT").unwrap();
        (pinned, root, recent)
    };
    let http = reqwest::Client::new();
    let r = http.post(format!("{}/api/admin/retention", s.base)).bearer_auth(&ayse.token).json(&json!({"days": 30, "dms": true})).send().await.unwrap();
    assert_eq!(r.status(), 200);
    let count = |s: &Server, like: &str| -> i64 { s.app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM messages WHERE text LIKE ?1", [like], |r| r.get(0)).unwrap() };
    // Another request gets the database between batches.
    let a2 = s.app.clone();
    let job = tokio::task::spawn_blocking(move || magnupd::api::run_due(&a2));
    let h = ayse.ok("msg.history", json!({"target": "#genel", "limit": 5})).await;
    assert!(!h["messages"].as_array().unwrap().is_empty());
    job.await.unwrap();
    for _ in 0..10 {
        if count(&s, "eski%") == 0 {
            break;
        }
        magnupd::api::run_due(&s.app);
    }
    assert_eq!(count(&s, "eski %"), 0, "old channel and private messages are gone");
    let c = s.app.db.lock().unwrap();
    assert!(magnupd::db::message_by_id(&c, pinned).unwrap().is_some(), "pinned stays");
    assert!(magnupd::db::message_by_id(&c, root).unwrap().is_some(), "a live thread stays");
    assert!(magnupd::db::message_by_id(&c, recent).unwrap().is_some());
    let fts: i64 = c.query_row("SELECT COUNT(*) FROM msg_fts WHERE msg_fts MATCH 'eski'", [], |r| r.get(0)).unwrap();
    assert_eq!(fts, 0, "search entries go too");
    drop(c);
    assert_eq!(count(&s, "yeni özel"), 1);
    // The new indexes are there.
    let plan: String = s.app.db.lock().unwrap()
        .query_row("EXPLAIN QUERY PLAN SELECT id FROM messages WHERE channel_id = 1 AND ts < 5 ORDER BY ts, id LIMIT 10", [], |r| r.get(3))
        .unwrap();
    assert!(plan.contains("messages_channel_ts"), "{plan}");
}

/// Plays a tournament table to its end with the computer making every move (people's
/// seats too): the tournament flow is what is under test here.
fn autoplay(app: &App, id: i64) {
    let mut now = magnupd::util::now_ms();
    for _ in 0..20_000 {
        let mut tables = app.games.map.lock().unwrap();
        let t = tables.get_mut(&id).expect("table");
        if t.status != magnupd::games::Status::Playing {
            return;
        }
        match t.turn() {
            Some(seat) => {
                let rng = &mut t.rng;
                let moved = t.game.as_mut().unwrap().bot_move(seat, rng);
                assert!(moved, "seat {seat} could not move");
                t.run_bots();
                t.check_end();
            }
            None => {
                // Between two hands (the server's own tick may run in between too).
                now += 10_000;
                t.tick(now);
                t.check_end();
            }
        }
    }
    let tables = app.games.map.lock().unwrap();
    let t = tables.get(&id).expect("table");
    panic!("table {id} did not finish: {}", t.view_for(0)["game"]);
}

/// Four-player tournaments (karar 0050 §B): masa elemesi of 101 okey with six people (two
/// tables of three and a computer each; one person never comes, a computer plays in their
/// seat and they are placed last; the best two of each table meet at the final table),
/// then a puan ligi of okey with five people: tables reshuffled, a withdrawal in the
/// middle (a computer takes the seat), a table result entered by hand.
#[tokio::test]
async fn four_player_tournaments_elimination_and_league_with_computers() {
    let s = start("open").await;
    let names = ["Ayse", "Cem", "Dila", "Eren", "Ferda", "Gul"];
    let mut cs = Vec::new();
    for n in names {
        cs.push(s.user(n).await);
    }
    let tick = || magnupd::api::games_api::tick(&s.app);
    cs[0].ok("channel.join", json!({"name": "#okey"})).await;
    let role = cs[0].ok("role.create", json!({"name": "Okey ustası", "color": "#2E8B57"})).await["role"]["id"].as_i64().unwrap();
    // Eşli 101 is not offered for tournaments; the other table rules are kept.
    let t = cs[0]
        .ok("tourney.create", json!({"name": "101 Kupası", "kind": "okey101", "format": "elim", "options": {"move_time": 0, "hands": 1, "swap": true, "team": true}, "prize_role": role, "channel": "#okey"}))
        .await["tournament"]
        .clone();
    let tid = t["id"].as_i64().unwrap();
    assert_eq!((t["format_name"].as_str(), t["group"].as_bool()), (Some("Masa elemesi"), Some(true)));
    assert_eq!(t["options"]["swap"], true);
    assert!(t["options"]["team"].is_null());
    for c in cs.iter_mut() {
        c.ok("tourney.join", json!({"id": tid})).await;
    }
    let st = cs[0].ok("tourney.start", json!({"id": tid})).await["tournament"].clone();
    assert_eq!((st["status"].as_str(), st["rounds"].as_i64()), (Some("running"), Some(2)));
    // Seeds by registration; dealt like a snake: 1 4 5 and 2 3 6, a computer at each.
    let r1 = st["rounds_detail"][0]["matches"].as_array().unwrap().clone();
    let at = |m: &Value| m["players"].as_array().unwrap().iter().map(|p| p["user"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(at(&r1[0]), vec!["Ayse", "Eren", "Ferda"]);
    assert_eq!(at(&r1[1]), vec!["Cem", "Dila", "Gul"]);
    assert_eq!(r1[0]["bots"], 1);
    let tables: Vec<i64> = r1.iter().map(|m| m["table"]["id"].as_i64().unwrap()).collect();
    let alert = cs[1].event_where("game.alert", |a| a["kind"] == "tourney").await;
    assert_eq!(alert["id"], tables[1]);
    // Table A: all three come, the game starts at once with the computer in seat 4.
    for i in [0, 3, 4] {
        cs[i].ok("game.join", json!({"id": tables[0]})).await;
    }
    let v = cs[0].ok("game.get", json!({"id": tables[0]})).await["table"].clone();
    assert_eq!(v["status"], "playing");
    assert_eq!(v["bots"], json!([false, false, false, true]));
    assert_eq!(v["game"]["rules"]["swap"], true);
    // Table B: Gul never comes; at the deadline it starts with a computer for her.
    cs[1].ok("game.join", json!({"id": tables[1]})).await;
    cs[2].ok("game.join", json!({"id": tables[1]})).await;
    assert_eq!(cs[1].ok("game.get", json!({"id": tables[1]})).await["table"]["status"], "waiting");
    s.app.games.map.lock().unwrap().get_mut(&tables[1]).unwrap().tourney.as_mut().unwrap().deadline = 0;
    tick();
    assert_eq!(cs[1].ok("game.get", json!({"id": tables[1]})).await["table"]["status"], "playing");
    autoplay(&s.app, tables[0]);
    autoplay(&s.app, tables[1]);
    tick();
    let st = cs[0].ok("tourney.get", json!({"id": tid})).await["tournament"].clone();
    let r1 = st["rounds_detail"][0]["matches"].as_array().unwrap().clone();
    for m in &r1 {
        assert_eq!(m["result"], "done");
        let places: Vec<u64> = m["players"].as_array().unwrap().iter().map(|p| p["place"].as_u64().unwrap()).collect();
        assert!(places.iter().all(|p| (1..=4).contains(p)));
        assert_eq!(m["players"].as_array().unwrap().iter().filter(|p| p["through"] == true).count(), 2, "{m}");
    }
    // Gul did not come: last at her table, not through.
    let gul = r1[1]["players"].as_array().unwrap().iter().find(|p| p["user"] == "Gul").unwrap().clone();
    assert_eq!((gul["place"].as_u64(), gul["through"].as_bool()), (Some(4), Some(false)));
    assert_eq!(st["round"], 2);
    assert_eq!(st["round_name"], "Final");
    let fin = st["rounds_detail"][1]["matches"][0].clone();
    assert_eq!(fin["players"].as_array().unwrap().len(), 4);
    assert_eq!(fin["bots"], 0);
    let ft = fin["table"]["id"].as_i64().unwrap();
    let finalists = at(&fin);
    for (i, n) in names.iter().enumerate() {
        if finalists.contains(&n.to_string()) {
            cs[i].ok("game.join", json!({"id": ft})).await;
        }
    }
    autoplay(&s.app, ft);
    tick();
    let st = cs[0].ok("tourney.get", json!({"id": tid})).await["tournament"].clone();
    assert_eq!(st["status"], "done");
    let winner = st["winner"].as_str().unwrap().to_string();
    assert!(finalists.contains(&winner));
    assert_eq!(st["standings"][0]["user"], winner.as_str());
    assert_eq!(st["standings"][0]["reached"], 3);
    assert_eq!(st["standings"].as_array().unwrap().iter().filter(|r| r["reached"].as_u64() >= Some(2)).count(), 4);
    let ann = cs[0].event_where("message.new", |m| m["message"]["text"].as_str().is_some_and(|t| t.contains("101 Kupası bitti"))).await;
    assert!(ann["message"]["text"].as_str().unwrap().contains(&format!("Kazanan: {winner}")));
    let wid = magnupd::db::user_by_name(&s.app.db.lock().unwrap(), &winner).unwrap().unwrap().id;
    let has: i64 = s.app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM user_roles WHERE user_id = ?1 AND role_id = ?2", [wid, role], |r| r.get(0)).unwrap();
    assert_eq!(has, 1);

    // Puan ligi of okey, five people, two rounds of two hands.
    let t = cs[0].ok("tourney.create", json!({"name": "Okey ligi", "kind": "okey", "format": "league", "rounds": 2, "options": {"move_time": 0, "hands": 2}})).await["tournament"].clone();
    let lid = t["id"].as_i64().unwrap();
    assert_eq!((t["format_name"].as_str(), t["options"]["hands"].as_i64()), (Some("Puan ligi"), Some(2)));
    for c in cs.iter_mut().take(5) {
        c.ok("tourney.join", json!({"id": lid})).await;
    }
    let st = cs[0].ok("tourney.start", json!({"id": lid})).await["tournament"].clone();
    assert_eq!(st["rounds"], 2);
    let r1 = st["rounds_detail"][0]["matches"].as_array().unwrap().clone();
    assert_eq!(r1.iter().map(|m| m["players"].as_array().unwrap().len()).collect::<Vec<_>>(), vec![3, 2]);
    for m in &r1 {
        let id = m["table"]["id"].as_i64().unwrap();
        for n in at(m) {
            let i = names.iter().position(|x| *x == n).unwrap();
            cs[i].ok("game.join", json!({"id": id})).await;
        }
        autoplay(&s.app, id);
    }
    tick();
    let st = cs[0].ok("tourney.get", json!({"id": lid})).await["tournament"].clone();
    assert_eq!(st["round"], 2);
    let pts: f64 = st["standings"].as_array().unwrap().iter().map(|r| r["points"].as_f64().unwrap()).sum();
    // Placement points of round one: at the table of three 3+2+1 at most, of two 3+2.
    assert!(pts > 0.0 && pts <= 11.0, "{pts}");
    // Round two: one table is entered by hand, at the other someone withdraws mid-game.
    let r2 = st["rounds_detail"][1]["matches"].as_array().unwrap().clone();
    let (big, small) = if r2[0]["players"].as_array().unwrap().len() == 3 { (&r2[0], &r2[1]) } else { (&r2[1], &r2[0]) };
    let small_ids = at(small);
    let places: Vec<u32> = (1..=small_ids.len() as u32).collect();
    cs[0].ok("tourney.result", json!({"match": small["id"], "places": places})).await;
    let bt = big["table"]["id"].as_i64().unwrap();
    let big_names = at(big);
    for n in &big_names {
        let i = names.iter().position(|x| x == n).unwrap();
        cs[i].ok("game.join", json!({"id": bt})).await;
    }
    let quitter = names.iter().position(|x| *x == big_names[0]).unwrap();
    cs[quitter].ok("tourney.leave", json!({"id": lid})).await;
    let v = cs[0].ok("game.get", json!({"id": bt})).await["table"].clone();
    assert_eq!(v["status"], "playing", "the table goes on with a computer");
    assert_eq!(v["bots"][0], true);
    autoplay(&s.app, bt);
    tick();
    let st = cs[0].ok("tourney.get", json!({"id": lid})).await["tournament"].clone();
    assert_eq!(st["status"], "done");
    let m = st["rounds_detail"][1]["matches"].as_array().unwrap().iter().find(|m| m["id"] == big["id"]).unwrap().clone();
    let q = m["players"].as_array().unwrap().iter().find(|p| p["user"] == big_names[0].as_str()).unwrap().clone();
    assert_eq!(q["place"], 4, "the one who withdrew is last");
    let small_m = st["rounds_detail"][1]["matches"].as_array().unwrap().iter().find(|m| m["id"] == small["id"]).unwrap().clone();
    assert_eq!(small_m["reason"], "Yönetici sonucu girdi");
    assert!(st["winner"].is_string());
    let rows = st["standings"].as_array().unwrap();
    assert!(rows.windows(2).all(|w| w[0]["points"].as_f64() >= w[1]["points"].as_f64()));

    // İsviçre usulü masalar, one round, nobody comes: no points for anyone, no winner.
    let t = cs[0].ok("tourney.create", json!({"name": "Boş masa", "kind": "okey101", "format": "swiss", "rounds": 1, "options": {"move_time": 0}})).await["tournament"].clone();
    let sid = t["id"].as_i64().unwrap();
    assert_eq!(t["format_name"], "İsviçre usulü masalar");
    for c in cs.iter_mut().take(3) {
        c.ok("tourney.join", json!({"id": sid})).await;
    }
    let st = cs[0].ok("tourney.start", json!({"id": sid})).await["tournament"].clone();
    let table = st["rounds_detail"][0]["matches"][0]["table"]["id"].as_i64().unwrap();
    s.app.games.map.lock().unwrap().get_mut(&table).unwrap().tourney.as_mut().unwrap().deadline = 0;
    tick();
    tick();
    let st = cs[0].ok("tourney.get", json!({"id": sid})).await["tournament"].clone();
    assert_eq!(st["status"], "done");
    assert!(st["winner"].is_null(), "{st}");
    assert!(st["standings"].as_array().unwrap().iter().all(|r| r["points"] == 0.0));
}

// ---------------------------------------------------------------- Yakındakiler (karar 0051 §A)

fn nearby_item(cert: &Value, seed: &[u8; 32], kind: &str, to: Option<i64>, body: &str, ts: i64) -> Value {
    use magnup_proto::nearby::{Cert, Item};
    let cert: Cert = serde_json::from_value(cert.clone()).unwrap();
    let mut it = Item::sign(seed, &cert, ts, 3600, kind, to, body).unwrap();
    it.hops = 2;
    serde_json::to_value(it).unwrap()
}

#[tokio::test]
async fn nearby_certificates_upload_and_idempotency() {
    use magnup_proto::nearby::public_of;
    let s = start("invite").await;
    let mut deniz = s.user("Deniz").await;
    let mut ece = s.user("Ece").await;
    let now = magnupd::util::now_ms();
    let ece_dev = [7u8; 32];
    let r = ece.ok("nearby.cert", json!({"key": public_of(&ece_dev).unwrap()})).await;
    let cert = r["cert"].clone();
    assert_eq!(cert["name"], "Ece");
    assert_eq!(cert["srv"], r["srv"]);
    assert!(cert["exp"].as_i64().unwrap() > now + 29 * 86_400_000);
    assert!(serde_json::from_value::<magnup_proto::nearby::Cert>(cert.clone()).unwrap().valid());
    assert_eq!(ece.err("nearby.cert", json!({"key": "kısa"})).await, "bad_request");
    // Claiming an end-to-end device that is not hers.
    assert_eq!(ece.err("nearby.cert", json!({"key": public_of(&ece_dev).unwrap(), "e2ee": "AAAAAAAAAAAAAAAAAAAAAA"})).await, "bad_request");
    // The roster for offline use.
    let roster = deniz.ok("nearby.roster", json!({})).await;
    assert_eq!(roster["srv"], r["srv"]);
    let names: Vec<&str> = roster["members"].as_array().unwrap().iter().map(|m| m["name"].as_str().unwrap()).collect();
    assert_eq!(names, vec!["Deniz", "Ece"]);
    let ece_id = roster["members"][1]["id"].as_i64().unwrap();
    let deniz_id = roster["members"][0]["id"].as_i64().unwrap();

    // Deniz got online first and hands in Ece's room message: it lands in #yakındakiler.
    let room = nearby_item(&cert, &ece_dev, "room", None, r#"{"t":"Köprü yıkıldı, okuldayız"}"#, now - 3_600_000);
    let res = deniz.ok("nearby.upload", json!({"items": [room.clone()]})).await;
    assert_eq!(res["results"][0], json!({"id": room["id"], "status": "ok"}));
    let msg = deniz.event_where("message.new", |m| m["message"]["target"] == "#yakındakiler").await["message"].clone();
    assert_eq!((msg["from"].as_str(), msg["text"].as_str()), (Some("Ece"), Some("Köprü yıkıldı, okuldayız")));
    assert_eq!(msg["extra"]["nearby"]["hops"], 2);
    assert_eq!(msg["extra"]["nearby"]["id"], room["id"]);
    assert_eq!(msg["ts"].as_i64(), Some(now - 3_600_000), "shown at the time it was written");
    // Handed in again (by Ece herself this time): stored once.
    let res = ece.ok("nearby.upload", json!({"items": [room.clone()]})).await;
    assert_eq!(res["results"][0]["status"], "dup");
    let n: i64 = s.app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM messages WHERE text = 'Köprü yıkıldı, okuldayız'", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1);
    // Only the server writes in the channel.
    assert_eq!(ece.err("msg.send", json!({"target": "#yakındakiler", "text": "elle"})).await, "forbidden");

    // Refused: changed on the way, a certificate from another server, a made-up name,
    // too old, and too many items at once.
    let mut forged = nearby_item(&cert, &ece_dev, "room", None, r#"{"t":"asıl"}"#, now);
    forged["body"] = json!(r#"{"t":"sahte"}"#);
    let other = magnup_proto::nearby::Cert::issue(&[42u8; 32], ece_id, "Ece", &public_of(&ece_dev).unwrap(), None, now + 86_400_000).unwrap();
    let foreign = nearby_item(&serde_json::to_value(&other).unwrap(), &ece_dev, "room", None, r#"{"t":"x"}"#, now);
    let mut renamed = nearby_item(&cert, &ece_dev, "room", None, r#"{"t":"x"}"#, now);
    renamed["cert"]["name"] = json!("Deniz");
    let stale = nearby_item(&cert, &ece_dev, "room", None, r#"{"t":"eski"}"#, now - 5 * 86_400_000);
    let res = deniz.ok("nearby.upload", json!({"items": [forged, foreign, renamed, stale, {"id": "x"}]})).await;
    let st: Vec<&str> = res["results"].as_array().unwrap().iter().map(|r| r["status"].as_str().unwrap()).collect();
    assert_eq!(st, vec!["signature", "server", "cert", "expired", "format"]);
    let many: Vec<Value> = (0..101).map(|_| json!({})).collect();
    assert_eq!(deniz.err("nearby.upload", json!({"items": many})).await, "too_large");

    // A private message: only end-to-end encrypted with the keys the server knows.
    let ke = "RUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUVFRUU=";
    let kd = "REREREREREREREREREREREREREREREREREREREREREQ=";
    let payload = json!({"v": 1, "n": "bm9uY2Vub25jZQ==", "c": "Y2lwaGVydGV4dA==", "k": ke, "r": kd});
    let dm = nearby_item(&cert, &ece_dev, "dm", Some(deniz_id), &json!({"e2ee": payload}).to_string(), now);
    assert_eq!(deniz.ok("nearby.upload", json!({"items": [dm.clone()]})).await["results"][0]["status"], "keys");
    ece.ok("e2ee.setup", json!({"key": ke, "backup": "{}"})).await;
    deniz.ok("e2ee.setup", json!({"key": kd, "backup": "{}"})).await;
    let plain = nearby_item(&cert, &ece_dev, "dm", Some(deniz_id), r#"{"t":"açık metin"}"#, now);
    let res = deniz.ok("nearby.upload", json!({"items": [dm.clone(), plain]})).await;
    let st: Vec<&str> = res["results"].as_array().unwrap().iter().map(|r| r["status"].as_str().unwrap()).collect();
    assert_eq!(st, vec!["ok", "format"]);
    let got = deniz.event_where("message.new", |m| m["message"]["extra"]["e2ee"].is_object()).await["message"].clone();
    assert_eq!((got["from"].as_str(), got["target"].as_str(), got["text"].as_str()), (Some("Ece"), Some("@Ece"), Some("")));
    assert_eq!(got["extra"]["nearby"]["id"], dm["id"]);

    // A Güvendeyim answer made offline counts in the poll that ran then.
    let poll = deniz.ok("safety.start", json!({"title": "Deprem"})).await["poll"]["id"].as_i64().unwrap();
    let safe = nearby_item(&cert, &ece_dev, "safe", None, r#"{"s":"help","note":"Bacağım yaralı","loc":{"lat":38.123456789,"lon":27.1,"acc":800}}"#, now + 1000);
    deniz.ok("nearby.upload", json!({"items": [safe]})).await;
    let ans = deniz.event("safety.answer").await;
    assert_eq!((ans["poll"].as_i64(), ans["answer"]["status"].as_str(), ans["answer"]["via"].as_str()), (Some(poll), Some("help"), Some("nearby")));
    assert!(ans["answer"].get("loc").is_none(), "no location in the event");
    let g = deniz.ok("safety.get", json!({"id": poll})).await;
    assert_eq!(g["answers"][0]["loc"]["lat"], 38.12346);
    assert_eq!(g["answers"][0]["hops"], 2);
    let line = deniz.event_where("message.new", |m| m["message"]["extra"]["safe"].is_object()).await["message"].clone();
    assert_eq!(line["text"], "🆘 Yardım lazım: Bacağım yaralı");

    // Banned from #yakındakiler: her room messages stay out; her Güvendeyim answer still
    // counts in the poll (only the line in the channel is left out).
    deniz.ok("channel.ban", json!({"name": "#yakındakiler", "user": "Ece", "reason": "spam"})).await;
    let room2 = nearby_item(&cert, &ece_dev, "room", None, r#"{"t":"yasak delme"}"#, now + 2000);
    let safe2 = nearby_item(&cert, &ece_dev, "safe", None, r#"{"s":"ok"}"#, now + 3000);
    let res = deniz.ok("nearby.upload", json!({"items": [room2, safe2]})).await;
    let st: Vec<&str> = res["results"].as_array().unwrap().iter().map(|r| r["status"].as_str().unwrap()).collect();
    assert_eq!(st, vec!["banned", "ok"]);
    let g = deniz.ok("safety.get", json!({"id": poll})).await;
    assert_eq!(g["answers"][0]["status"], "ok");
    let n: i64 = s.app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM messages WHERE text IN ('yasak delme', '✅ Güvendeyim')", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 0);
}

/// Handing items in is not a way around the spam rules (3.1 review): the author's
/// verification level, mute and slow mode in #yakındakiler, and a limit per author.
#[tokio::test]
async fn nearby_upload_follows_spam_rules() {
    use magnup_proto::nearby::public_of;
    let s = start("invite").await;
    let mut deniz = s.user("Deniz").await;
    let mut ece = s.user("Ece").await;
    let now = magnupd::util::now_ms();
    let dev = [8u8; 32];
    let cert = ece.ok("nearby.cert", json!({"key": public_of(&dev).unwrap()})).await["cert"].clone();
    let statuses = |r: &Value| -> Vec<String> { r["results"].as_array().unwrap().iter().map(|r| r["status"].as_str().unwrap().to_string()).collect() };
    let room = |t: &str, ts: i64| nearby_item(&cert, &dev, "room", None, &json!({"t": t}).to_string(), ts);
    // Makes the channel.
    deniz.ok("nearby.upload", json!({"items": [room("ilk", now - 7_200_000)]})).await;

    // Per-author limit: room messages written close together beyond the limit.
    let burst: Vec<Value> = (0..32).map(|k| room(&format!("sel {k}"), now - 3_600_000 + k * 1000)).collect();
    let r = deniz.ok("nearby.upload", json!({"items": burst})).await;
    let st = statuses(&r);
    assert_eq!(st.iter().filter(|x| *x == "ok").count(), 30, "{st:?}");
    assert_eq!(&st[30..], &["limit".to_string(), "limit".to_string()]);
    // Written later, outside the window: fine again.
    let r = deniz.ok("nearby.upload", json!({"items": [room("sonra", now - 1_800_000)]})).await;
    assert_eq!(statuses(&r), vec!["ok"]);

    // Muted in #yakındakiler: room messages refused; a Güvendeyim answer still counts in
    // the poll but has no line.
    deniz.ok("channel.mute", json!({"name": "#yakındakiler", "user": "Ece", "minutes": 10})).await;
    let poll = deniz.ok("safety.start", json!({"title": "Deprem"})).await["poll"]["id"].as_i64().unwrap();
    let safe = nearby_item(&cert, &dev, "safe", None, r#"{"s":"ok"}"#, now);
    let r = deniz.ok("nearby.upload", json!({"items": [room("susturuldum", now - 1000), safe]})).await;
    assert_eq!(statuses(&r), vec!["muted", "ok"]);
    assert_eq!(deniz.ok("safety.get", json!({"id": poll})).await["answers"][0]["status"], "ok");
    let lines: i64 = s.app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM messages WHERE text IN ('susturuldum', '✅ Güvendeyim')", [], |r| r.get(0)).unwrap();
    assert_eq!(lines, 0);
    deniz.ok("channel.mute", json!({"name": "#yakındakiler", "user": "Ece", "minutes": 0})).await;

    // Slow mode, by the time the messages were written.
    deniz.ok("channel.update", json!({"name": "#yakındakiler", "slowmode": 60})).await;
    let r = deniz.ok("nearby.upload", json!({"items": [room("a", now - 600_000), room("b", now - 590_000), room("c", now - 500_000)]})).await;
    assert_eq!(statuses(&r), vec!["ok", "slow", "ok"]);
    deniz.ok("channel.update", json!({"name": "#yakındakiler", "slowmode": 0})).await;

    // The verification level: a newcomer's items wait like her online messages.
    deniz.ok("server.safety", json!({"verification": "rules", "rules": "1. Saygılı ol."})).await;
    let ece_id = magnupd::db::user_by_name(&s.app.db.lock().unwrap(), "Ece").unwrap().unwrap().id;
    let r = deniz.ok("nearby.upload", json!({"items": [room("kurallar", now - 100_000), nearby_item(&cert, &dev, "safe", None, r#"{"s":"help"}"#, now + 10)]})).await;
    assert_eq!(statuses(&r), vec!["verification", "ok"], "Güvendeyim answers are not held back");
    ece.ok("server.rules.accept", json!({})).await;
    let r = deniz.ok("nearby.upload", json!({"items": [room("kurallar", now - 100_000)]})).await;
    assert_eq!(statuses(&r), vec!["ok"]);

    // No certificate for an unverified account.
    s.app.db.lock().unwrap().execute("UPDATE users SET verified = 0 WHERE id = ?1", [ece_id]).unwrap();
    assert_eq!(ece.err("nearby.cert", json!({"key": public_of(&dev).unwrap()})).await, "unverified");
}

#[tokio::test]
async fn safety_poll_flow_and_permissions() {
    let s = start("invite").await;
    let mut deniz = s.user("Deniz").await;
    let mut ece = s.user("Ece").await;
    let mut kerem = s.user("Kerem").await;
    assert_eq!(ece.err("safety.start", json!({"title": "Sel"})).await, "forbidden");
    assert_eq!(deniz.err("safety.start", json!({"title": ""})).await, "bad_request");
    assert_eq!(deniz.err("safety.start", json!({"title": "Sel", "minutes": 5})).await, "bad_request");
    let p = deniz.ok("safety.start", json!({"title": "Sel", "note": "Dere kenarı", "minutes": 60})).await["poll"].clone();
    let id = p["id"].as_i64().unwrap();
    assert_eq!((p["active"].as_bool(), p["by"].as_str(), p["counts"]["members"].as_i64()), (Some(true), Some("Deniz"), Some(3)));
    assert_eq!(ece.event("safety.poll").await["poll"]["title"], "Sel");
    assert_eq!(deniz.err("safety.start", json!({"title": "İkinci"})).await, "conflict");
    let act = kerem.ok("safety.active", json!({})).await;
    assert_eq!((act["poll"]["id"].as_i64(), act["can_start"].as_bool()), (Some(id), Some(false)));

    // Answers: a note for everyone, the location only for her, the starter and admins.
    assert_eq!(ece.err("safety.answer", json!({"id": id, "status": "belki"})).await, "bad_request");
    assert_eq!(ece.err("safety.answer", json!({"id": id, "status": "ok", "note": "x".repeat(141)})).await, "bad_request");
    assert_eq!(ece.err("safety.answer", json!({"id": id, "status": "ok", "loc": {"lat": 200, "lon": 0}})).await, "bad_request");
    let r = ece.ok("safety.answer", json!({"id": id, "status": "ok", "note": "Evdeyim", "loc": {"lat": 41.0082, "lon": 28.9784, "acc": 2000}})).await;
    assert_eq!((r["answer"]["status"].as_str(), r["counts"]["ok"].as_i64()), (Some("ok"), Some(1)));
    assert_eq!(r["answer"]["loc"]["lat"], 41.0082);
    let ev = kerem.event("safety.answer").await;
    assert_eq!((ev["answer"]["user"].as_str(), ev["answer"]["note"].as_str()), (Some("Ece"), Some("Evdeyim")));
    assert!(ev["answer"].get("loc").is_none());
    let seen = kerem.ok("safety.get", json!({"id": id})).await;
    assert!(seen["answers"][0].get("loc").is_none());
    assert_eq!(seen["locations"], false);
    assert_eq!(seen["unanswered"], json!(["Deniz", "Kerem"]));
    assert_eq!(seen["unanswered_count"], 2);
    let admin = deniz.ok("safety.get", json!({"id": id})).await;
    assert_eq!(admin["answers"][0]["loc"]["acc"], 2000);
    // Changing one's answer; "help" comes first in the list.
    kerem.ok("safety.answer", json!({"id": id, "status": "help"})).await;
    ece.ok("safety.answer", json!({"id": id, "status": "help", "note": "Su bastı"})).await;
    let g = deniz.ok("safety.get", json!({"id": id})).await;
    assert_eq!((g["poll"]["counts"]["help"].as_i64(), g["poll"]["counts"]["ok"].as_i64(), g["poll"]["counts"]["none"].as_i64()), (Some(2), Some(0), Some(1)));
    assert_eq!(g["answers"][0]["user"], "Ece");

    // Ending: by an administrator (or the one who started it), then no more answers.
    assert_eq!(ece.err("safety.end", json!({"id": id})).await, "forbidden");
    let e = deniz.ok("safety.end", json!({"id": id})).await["poll"].clone();
    assert_eq!(e["active"], false);
    assert_eq!(ece.err("safety.answer", json!({"id": id, "status": "ok"})).await, "forbidden");
    assert!(kerem.ok("safety.active", json!({})).await["poll"].is_null());
    // A poll whose time is up ends by itself.
    let id2 = deniz.ok("safety.start", json!({"title": "Yangın", "minutes": 10})).await["poll"]["id"].as_i64().unwrap();
    s.app.db.lock().unwrap().execute("UPDATE safety_polls SET ends = 1 WHERE id = ?1", [id2]).unwrap();
    assert!(kerem.ok("safety.active", json!({})).await["poll"].is_null());
    assert_eq!(kerem.err("safety.answer", json!({"id": id2, "status": "ok"})).await, "forbidden");
    let list = ece.ok("safety.list", json!({})).await;
    assert_eq!(list["polls"].as_array().unwrap().len(), 2);
    assert_eq!(list["can_start"], false);
    // The panel uses the same methods.
    let audit: i64 = s.app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM audit WHERE action LIKE 'safety.%'", [], |r| r.get(0)).unwrap();
    assert_eq!(audit, 3);
}


// ------------------------------------------------------------------ telsiz (karar 0051 §B)

async fn ptt_upload(s: &Server, c: &Client) -> String {
    let up: Value = reqwest::Client::new()
        .post(format!("{}/api/upload", s.base))
        .bearer_auth(&c.token)
        .header("content-type", "audio/wav")
        .header("x-filename", "telsiz.wav")
        .body(vec![0u8; 3000])
        .send().await.unwrap().json().await.unwrap();
    up["attachment"]["id"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn telsiz_channel_floor_and_clips() {
    let s = start("invite").await;
    let mut deniz = s.user("Deniz").await;
    let mut ece = s.user("Ece").await;
    let mut kerem = s.user("Kerem").await;

    // Opening: the kind and the clip lifetime (24 h unless chosen; unknown values fall back).
    let r = deniz.ok("channel.join", json!({"name": "#telsiz", "kind": "ptt", "add_everyone": true})).await;
    assert_eq!(r["state"]["channel"]["kind"], "ptt");
    assert_eq!(r["state"]["channel"]["ptt_ttl"], 300);
    let r = deniz.ok("channel.join", json!({"name": "#kisa", "kind": "ptt", "ptt_ttl": 3_600})).await;
    assert_eq!(r["state"]["channel"]["ptt_ttl"], 3_600);
    let r = deniz.ok("channel.join", json!({"name": "#tuhaf", "kind": "ptt", "ptt_ttl": 99})).await;
    assert_eq!(r["state"]["channel"]["ptt_ttl"], 300);
    let r = deniz.ok("channel.join", json!({"name": "#yazi", "kind": "text"})).await;
    assert!(r["state"]["channel"].get("ptt_ttl").is_none(), "other kinds carry no lifetime");
    ece.event("channel.joined").await;
    kerem.event("channel.joined").await;

    let st = ece.ok("ptt.state", json!({"target": "#telsiz"})).await;
    assert_eq!((st["ttl"].as_i64(), st["max_ms"].as_i64(), st["can_talk"].as_bool(), st["can_cut"].as_bool()), (Some(300), Some(60_000), Some(true), Some(false)));
    assert!(st["speaker"].is_null());
    // Since 4.2 public channels are joined automatically: Ece leaves this one.
    ece.ok("channel.part", json!({"name": "#kisa"})).await;
    assert_eq!(ece.err("ptt.state", json!({"target": "#kisa"})).await, "not_member");
    deniz.ok("channel.join", json!({"name": "#yazi2"})).await;
    assert_eq!(deniz.err("ptt.talk", json!({"target": "#yazi2"})).await, "bad_request");
    // No text in a telsiz channel.
    assert_eq!(ece.err("msg.send", json!({"target": "#telsiz", "text": "merhaba"})).await, "bad_request");

    // One speaker at a time: Ece gets the floor, everyone hears about it, Kerem is refused.
    let g = ece.ok("ptt.talk", json!({"target": "#telsiz"})).await;
    assert_eq!(g["max_ms"], 60_000);
    let f = kerem.event("ptt.floor").await;
    assert_eq!((f["target"].as_str(), f["user"].as_str(), f["state"].as_str()), (Some("#telsiz"), Some("Ece"), Some("talking")));
    assert_eq!(deniz.event("ptt.floor").await["user"], "Ece");
    let r = kerem.call("ptt.talk", json!({"target": "#telsiz"})).await;
    assert_eq!(r["err"]["code"], "conflict");
    assert!(r["err"]["msg"].as_str().unwrap().contains("Ece konuşuyor"), "{r}");
    assert_eq!(kerem.ok("ptt.state", json!({"target": "#telsiz"})).await["speaker"]["user"], "Ece");
    // Asking again from the same connection is the same floor.
    assert_eq!(ece.ok("ptt.talk", json!({"target": "#telsiz"})).await["since"], g["since"]);
    // Kerem cannot post without the floor.
    let att = ptt_upload(&s, &kerem).await;
    assert_eq!(kerem.err("ptt.send", json!({"target": "#telsiz", "attachment": att, "duration": 1500})).await, "conflict");

    // Ece lets go: "sending", then the clip arrives and the floor is free.
    ece.ok("ptt.release", json!({"target": "#telsiz", "sending": true})).await;
    assert_eq!(kerem.event("ptt.floor").await["state"], "sending");
    let att = ptt_upload(&s, &ece).await;
    assert_eq!(ece.err("ptt.send", json!({"target": "#telsiz", "attachment": att, "duration": 61_500})).await, "bad_request");
    let r = ece.ok("ptt.send", json!({"target": "#telsiz", "attachment": att, "duration": 4_200, "waveform": [1, 90, 300]})).await;
    let clip = r["message"]["id"].as_i64().unwrap();
    assert_eq!(r["message"]["extra"]["ptt"], true);
    assert_eq!(r["message"]["extra"]["voice"]["duration"], 4_200);
    assert_eq!(r["message"]["extra"]["voice"]["waveform"], json!([1, 90, 255]));
    let m = kerem.event("message.new").await;
    assert_eq!(m["message"]["id"], clip);
    assert_eq!(m["message"]["attachments"][0]["mime"], "audio/wav");
    let f = kerem.event("ptt.floor").await;
    assert!(f["user"].is_null());
    assert_eq!((f["reason"].as_str(), f["was"].as_str()), (Some("done"), Some("Ece")));
    // The clip expires in a day.
    let (ts, expires): (i64, Option<i64>) = s.app.db.lock().unwrap().query_row("SELECT ts, expires FROM messages WHERE id = ?1", [clip], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!(expires, Some(ts + 300_000));
    // Late joiners find the clip in the history.
    let h = kerem.ok("msg.history", json!({"target": "#telsiz"})).await;
    assert!(h["messages"].as_array().unwrap().iter().any(|m| m["id"] == clip));

    // Kerem now talks; letting go without a clip frees the floor at once.
    kerem.ok("ptt.talk", json!({"target": "#telsiz"})).await;
    assert_eq!(ece.event_where("ptt.floor", |f| f["user"] == "Kerem").await["state"], "talking");
    assert_eq!(kerem.ok("ptt.release", json!({"target": "#telsiz"})).await["released"], true);
    ece.event_where("ptt.floor", |f| f["reason"] == "done" && f["was"] == "Kerem").await;
    // Someone else's release changes nothing.
    ece.ok("ptt.talk", json!({"target": "#telsiz"})).await;
    assert_eq!(kerem.ok("ptt.release", json!({"target": "#telsiz"})).await["released"], false);
    assert_eq!(kerem.ok("ptt.state", json!({"target": "#telsiz"})).await["speaker"]["user"], "Ece");

    // A moderator (the channel's manager) cuts her off; Kerem may not; her clip is refused.
    assert_eq!(kerem.err("ptt.cut", json!({"target": "#telsiz"})).await, "forbidden");
    assert_eq!(deniz.ok("ptt.cut", json!({"target": "#telsiz"})).await["cut"], "Ece");
    let f = ece.event_where("ptt.floor", |f| f["reason"] == "cut").await;
    assert_eq!((f["by"].as_str(), f["was"].as_str()), (Some("Deniz"), Some("Ece")));
    let att = ptt_upload(&s, &ece).await;
    assert_eq!(ece.err("ptt.send", json!({"target": "#telsiz", "attachment": att, "duration": 2_000})).await, "conflict");

    kerem.event_where("ptt.floor", |f| f["reason"] == "cut").await;
    // Closing the connection frees the floor.
    let mut ece2 = s.resume(&ece.token.clone()).await;
    ece2.ok("ptt.talk", json!({"target": "#telsiz"})).await;
    assert_eq!(kerem.event_where("ptt.floor", |f| f["user"] == "Ece").await["state"], "talking");
    // The same person on another device is refused too.
    let r = ece.call("ptt.talk", json!({"target": "#telsiz"})).await;
    assert_eq!(r["err"]["code"], "conflict");
    assert_eq!(r["err"]["msg"], "Başka bir cihazından konuşuyorsun");
    // Asking again on the same connection while the clip is on its way says so.
    ece2.ok("ptt.release", json!({"target": "#telsiz", "sending": true})).await;
    let r = ece2.call("ptt.talk", json!({"target": "#telsiz"})).await;
    assert_eq!((r["err"]["code"].as_str(), r["err"]["msg"].as_str()), (Some("conflict"), Some("Önceki sesin gönderiliyor…")));
    let r = ece.call("ptt.talk", json!({"target": "#telsiz"})).await;
    assert_eq!(r["err"]["msg"], "Başka bir cihazından ses gönderiliyor…");
    drop(ece2);
    let f = kerem.event_where("ptt.floor", |f| f["reason"] == "left").await;
    assert_eq!(f["was"], "Ece");

    // Overstaying: past 60 s the floor turns to "sending", past the upload time it is free.
    kerem.ok("ptt.talk", json!({"target": "#telsiz"})).await;
    let ch = magnupd::db::channel_by_name(&s.app.db.lock().unwrap(), "#telsiz").unwrap().unwrap().id;
    s.app.ptt.map.lock().unwrap().get_mut(&ch).unwrap().deadline = 0;
    magnupd::api::ptt::sweep(&s.app);
    let f = ece.event_where("ptt.floor", |f| f["reason"] == "max").await;
    assert_eq!((f["user"].as_str(), f["state"].as_str()), (Some("Kerem"), Some("sending")));
    s.app.ptt.map.lock().unwrap().get_mut(&ch).unwrap().deadline = 0;
    magnupd::api::ptt::sweep(&s.app);
    assert_eq!(ece.event_where("ptt.floor", |f| f["user"].is_null()).await["reason"], "timeout");
    assert!(s.app.ptt.map.lock().unwrap().is_empty());
}

#[tokio::test]
async fn telsiz_permissions_and_lifetime() {
    const SPEAK: u64 = 1 << 15;
    let s = start("invite").await;
    let mut deniz = s.user("Deniz").await;
    let mut selin = s.user("Selin").await;
    deniz.ok("channel.join", json!({"name": "#telsiz", "kind": "ptt"})).await;
    selin.ok("channel.join", json!({"name": "#telsiz"})).await;

    // Talking needs SPEAK; a channel can take it from @herkes.
    deniz.ok("channel.perms.set", json!({"name": "#telsiz", "kind": "role", "target": 1, "deny": SPEAK})).await;
    assert_eq!(selin.ok("ptt.state", json!({"target": "#telsiz"})).await["can_talk"], false);
    assert_eq!(selin.err("ptt.talk", json!({"target": "#telsiz"})).await, "forbidden");
    deniz.ok("channel.perms.set", json!({"name": "#telsiz", "kind": "role", "target": 1, "deny": 0})).await;
    // Muted people do not talk.
    deniz.ok("channel.mute", json!({"name": "#telsiz", "user": "Selin", "minutes": 5})).await;
    assert_eq!(selin.err("ptt.talk", json!({"target": "#telsiz"})).await, "muted");
    deniz.ok("channel.mute", json!({"name": "#telsiz", "user": "Selin", "minutes": 0})).await;
    selin.ok("ptt.talk", json!({"target": "#telsiz"})).await;
    let att = ptt_upload(&s, &selin).await;
    let clip = selin.ok("ptt.send", json!({"target": "#telsiz", "attachment": att, "duration": 3_000})).await["message"]["id"].as_i64().unwrap();
    let path: String = s.app.db.lock().unwrap().query_row("SELECT path FROM attachments WHERE id = ?1", [&att], |r| r.get(0)).unwrap();
    assert!(s.app.files_dir().join(&path).exists());

    // The lifetime: only the channel's managers, only allowed values, only telsiz channels.
    assert_eq!(selin.err("channel.update", json!({"name": "#telsiz", "ptt_ttl": 3_600})).await, "forbidden");
    assert_eq!(deniz.err("channel.update", json!({"name": "#telsiz", "ptt_ttl": 42})).await, "bad_request");
    deniz.ok("channel.join", json!({"name": "#metin"})).await;
    assert_eq!(deniz.err("channel.update", json!({"name": "#metin", "ptt_ttl": 3_600})).await, "bad_request");
    // Another message of the channel with its own expiry (not a clip) keeps it.
    let other: i64 = {
        let c = s.app.db.lock().unwrap();
        c.execute("INSERT INTO messages (channel_id, from_id, text, ts, expires) SELECT channel_id, from_id, 'sistem', ts, 4242 FROM messages WHERE id = ?1", [clip]).unwrap();
        c.last_insert_rowid()
    };
    // Forever: clips already there lose their expiry (in the background).
    deniz.ok("channel.update", json!({"name": "#telsiz", "ptt_ttl": 0})).await;
    let up = selin.event_where("channel.updated", |d| d["channel"]["name"] == "#telsiz").await;
    assert_eq!(up["channel"]["ptt_ttl"], 0);
    let ch = magnupd::db::channel_by_name(&s.app.db.lock().unwrap(), "#telsiz").unwrap().unwrap().id;
    magnupd::api::ptt::restamp(&s.app, ch).unwrap();
    let exp: Option<i64> = s.app.db.lock().unwrap().query_row("SELECT expires FROM messages WHERE id = ?1", [clip], |r| r.get(0)).unwrap();
    assert_eq!(exp, None);
    let kept: Option<i64> = s.app.db.lock().unwrap().query_row("SELECT expires FROM messages WHERE id = ?1", [other], |r| r.get(0)).unwrap();
    assert_eq!(kept, Some(4242), "only telsiz clips are restamped");
    s.app.db.lock().unwrap().execute("DELETE FROM messages WHERE id = ?1", [other]).unwrap();
    // One hour: the clip's expiry follows its time; once due, the minute job deletes it and
    // its file and tells everyone.
    deniz.ok("channel.update", json!({"name": "#telsiz", "ptt_ttl": 3_600})).await;
    magnupd::api::ptt::restamp(&s.app, ch).unwrap();
    let (ts, exp): (i64, Option<i64>) = s.app.db.lock().unwrap().query_row("SELECT ts, expires FROM messages WHERE id = ?1", [clip], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!(exp, Some(ts + 3_600_000));
    s.app.db.lock().unwrap().execute("UPDATE messages SET expires = 1 WHERE id = ?1", [clip]).unwrap();
    magnupd::api::run_due(&s.app);
    let d = selin.event_where("message.deleted", |d| d["id"] == clip).await;
    assert_eq!(d["expired"], true);
    let left: i64 = s.app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM messages WHERE id = ?1", [clip], |r| r.get(0)).unwrap();
    assert_eq!(left, 0);
    assert!(!s.app.files_dir().join(&path).exists(), "the file is gone too");
}

// ---- 3.2 security review (karar 0052 §C)

fn user_id(s: &Server, name: &str) -> i64 {
    magnupd::db::user_by_name(&s.app.db.lock().unwrap(), name).unwrap().unwrap().id
}

async fn ws_from(s: &Server, ip: &str) -> Client {
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    let mut req = (s.base.replace("http://", "ws://") + "/ws").into_client_request().unwrap();
    req.headers_mut().insert("x-forwarded-for", ip.parse().unwrap());
    let (ws, _) = tokio_tungstenite::connect_async(req).await.unwrap();
    let mut c = Client { ws, next: 0, events: Vec::new(), token: String::new() };
    c.ok("hello", json!({"protocol": "magnup/1", "client": "test"})).await;
    c
}

/// An admin (not the owner) cannot reach the owner's or a peer's account through password
/// reset codes or session revocation, cannot redirect the server's mail, and reads the
/// log without the codes in it.
#[tokio::test]
async fn security_admin_cannot_take_over_higher_accounts() {
    let s = start("open").await;
    let ayse = s.user("Ayse").await; // owner (first account)
    let cem = s.user("Cem").await;
    let _eda = s.user("Eda").await;
    let _deniz = s.user("Deniz").await;
    let (ayse_id, cem_id, eda_id, deniz_id) = (user_id(&s, "Ayse"), user_id(&s, "Cem"), user_id(&s, "Eda"), user_id(&s, "Deniz"));
    give(&s.app, cem_id, "admin");
    give(&s.app, eda_id, "admin");
    let http = reqwest::Client::new();
    let post = |path: String, token: String, body: Value| {
        let http = http.clone();
        let url = format!("{}{path}", s.base);
        async move { http.post(url).bearer_auth(token).json(&body).send().await.unwrap().status().as_u16() }
    };
    // A reset code for the owner or an equal admin: refused. For a member below: sent.
    assert_eq!(post(format!("/api/admin/users/{ayse_id}/reset"), cem.token.clone(), json!({})).await, 403);
    assert_eq!(post(format!("/api/admin/users/{eda_id}/reset"), cem.token.clone(), json!({})).await, 403);
    let resets = |id: i64| -> i64 { s.app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM codes WHERE user_id = ?1 AND purpose = 'reset'", [id], |r| r.get(0)).unwrap() };
    assert_eq!((resets(ayse_id), resets(eda_id)), (0, 0));
    assert_eq!(post(format!("/api/admin/users/{deniz_id}/reset"), cem.token.clone(), json!({})).await, 200);
    // The owner may reset anyone.
    assert_eq!(post(format!("/api/admin/users/{cem_id}/reset"), ayse.token.clone(), json!({})).await, 200);
    // Sessions of the owner or an equal admin stay open.
    let del = |path: String, token: String| {
        let http = http.clone();
        let url = format!("{}{path}", s.base);
        async move { http.delete(url).bearer_auth(token).send().await.unwrap().status().as_u16() }
    };
    assert_eq!(del(format!("/api/admin/users/{ayse_id}/sessions"), cem.token.clone()).await, 403);
    assert_eq!(del(format!("/api/admin/users/{eda_id}/sessions"), cem.token.clone()).await, 403);
    // Mail settings: the owner only (whoever sets them can read every reset code).
    assert_eq!(post("/api/admin/mail".into(), cem.token.clone(), json!({"mode": "none"})).await, 403);
    assert_eq!(post("/api/admin/mail".into(), ayse.token.clone(), json!({"mode": "none"})).await, 200);
    // The log page still works for admins.
    let r = http.get(format!("{}/api/admin/logs?q=kodu", s.base)).bearer_auth(&cem.token).send().await.unwrap();
    assert_eq!(r.status(), 200);
}

/// Wrong passwords are limited per address (the apps and the panel together), wrong
/// two-step codes and passwords asked again per account.
#[tokio::test]
async fn security_login_limits() {
    let s = start("open").await;
    let _ayse = s.user("Ayse").await;
    let mut cem = s.user("Cem").await;
    let http = reqwest::Client::new();
    let panel = |ip: &'static str, password: &'static str| {
        let http = http.clone();
        let url = format!("{}/api/admin/login", s.base);
        async move { http.post(url).header("x-forwarded-for", ip).json(&json!({"login": "Ayse", "password": password})).send().await.unwrap().status().as_u16() }
    };
    for _ in 0..10 {
        assert_eq!(panel("203.0.113.7", "yanlis-parola").await, 401);
    }
    let mut app = ws_from(&s, "203.0.113.7").await;
    for _ in 0..10 {
        assert_eq!(app.err("auth.login", json!({"login": "Ayse", "password": "yanlis-parola"})).await, "unauthorized");
        // A new connection each time: the per-connection delay is not what stops this.
        app = ws_from(&s, "203.0.113.7").await;
    }
    // Twenty failures from the address: even the right password waits now.
    assert_eq!(panel("203.0.113.7", "parola123").await, 429);
    assert_eq!(app.err("auth.login", json!({"login": "Ayse", "password": "parola123"})).await, "rate_limited");
    // Another address is not affected.
    assert_eq!(panel("203.0.113.8", "parola123").await, 200);
    let mut other = ws_from(&s, "203.0.113.8").await;
    other.ok("auth.login", json!({"login": "Ayse", "password": "parola123"})).await;

    // Two-step codes: ten wrong ones, then the account takes no more for a while.
    let setup = cem.ok("account.2fa.setup", json!({})).await;
    let secret = setup["secret"].as_str().unwrap().to_string();
    cem.ok("account.2fa.enable", json!({"password": "parola123", "code": totp_now(&secret)})).await;
    let wrong = if totp_now(&secret) == "000000" { "111111" } else { "000000" };
    for i in 0..10 {
        let mut c = ws_from(&s, &format!("198.51.100.{i}")).await;
        assert_eq!(c.err("auth.login", json!({"login": "Cem", "password": "parola123", "totp": wrong})).await, "invalid_code");
    }
    let mut c = ws_from(&s, "198.51.100.99").await;
    assert_eq!(c.err("auth.login", json!({"login": "Cem", "password": "parola123", "totp": totp_now(&secret)})).await, "rate_limited");

    // The password asked again inside the app (a stolen session guessing it).
    for _ in 0..10 {
        assert_eq!(cem.err("account.passkey.begin", json!({"password": "yanlis-parola"})).await, "unauthorized");
    }
    assert_eq!(cem.err("account.passkey.begin", json!({"password": "parola123"})).await, "rate_limited");
}

/// Starting a registration over and over with new names must not mail one address
/// more than once a minute.
#[tokio::test]
async fn security_registration_mail_flood() {
    let s = start("open").await;
    let mut c = s.client().await;
    c.ok("auth.register", json!({"username": "Bir", "email": "hedef@test.dev", "password": "parola123"})).await;
    assert_eq!(c.err("auth.register", json!({"username": "Iki", "email": "hedef@test.dev", "password": "parola123"})).await, "rate_limited");
    // After a minute it may start over.
    s.app.db.lock().unwrap().execute("UPDATE codes SET created = created - 61000", []).unwrap();
    c.ok("auth.register", json!({"username": "Iki", "email": "hedef@test.dev", "password": "parola123"})).await;
}

/// Pages cannot be framed by other sites; nothing is sniffed.
#[tokio::test]
async fn security_headers_on_pages() {
    let s = start("open").await;
    let r = reqwest::get(format!("{}/dashboard", s.base)).await.unwrap();
    assert_eq!(r.headers()["x-frame-options"], "DENY");
    assert_eq!(r.headers()["content-security-policy"], "frame-ancestors 'none'");
    assert_eq!(r.headers()["x-content-type-options"], "nosniff");
    let r = reqwest::get(format!("{}/api/info", s.base)).await.unwrap();
    assert_eq!(r.headers()["x-content-type-options"], "nosniff");
    assert!(r.headers().get("x-frame-options").is_none());
}

// ------------------------------------------------------------------ Mesaj kutusu 3.2 (karar 0052 §A)

#[tokio::test]
async fn inbox_groups_activity_and_reads_per_item_on_every_device() {
    let s = start("open").await;
    let mut ayse = s.user("Ayse").await;
    let mut cem = s.user("Cem").await;
    let mut ece = s.user("Ece").await;
    let mut cem2 = s.resume(&cem.token.clone()).await;
    for c in [&mut ayse, &mut cem, &mut ece] {
        c.ok("channel.join", json!({"name": "#genel"})).await;
    }
    let mine = cem.ok("msg.send", json!({"target": "#genel", "text": "kim gelir?"})).await["message"]["id"].as_i64().unwrap();
    ayse.ok("msg.send", json!({"target": "#genel", "text": "ben", "reply_to": mine})).await;
    ece.ok("msg.send", json!({"target": "#genel", "text": "ben de", "reply_to": mine})).await;
    ayse.ok("msg.send", json!({"target": "#genel", "text": "@cem bakar mısın"})).await;
    let last = ece.ok("msg.send", json!({"target": "#genel", "text": "@Cem. sen de gel"})).await["message"]["id"].as_i64().unwrap();
    ayse.ok("msg.send", json!({"target": "#genel", "text": "ece@cem.com adresine yaz"})).await; // names nobody
    let ev = cem.event_where("inbox.new", |d| d["id"] == last).await;
    assert_eq!(ev["kind"], "mention");
    assert_eq!(ev["target"], "#genel");

    let r = cem.ok("inbox.activity", json!({})).await;
    let groups = r["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 2, "{r}");
    let (mention, reply) = (&groups[0], &groups[1]);
    assert_eq!(mention["kind"], "mention");
    assert_eq!(mention["people_count"], 2);
    assert_eq!(mention["people"][0]["name"], "Ece");
    assert_eq!(mention["unread"], 2);
    assert_eq!(mention["message"]["id"], last);
    assert_eq!(reply["kind"], "reply");
    assert_eq!(reply["ref"], mine);
    assert_eq!(reply["about"], "kim gelir?");
    assert_eq!(reply["count"], 2);
    assert_eq!(r["more"], false);
    // Paging by the group's newest message.
    let p1 = cem.ok("inbox.activity", json!({"limit": 1})).await;
    assert_eq!(p1["more"], true);
    let p2 = cem.ok("inbox.activity", json!({"limit": 1, "before": p1["groups"][0]["last"]})).await;
    assert_eq!(p2["groups"][0]["kind"], "reply");
    assert_eq!(cem.ok("inbox.unread", json!({})).await, json!({"unread": 4, "activity": 4, "chats": 0}));

    // Opening one group reads only it; the other device hears about it.
    let r = cem.ok("inbox.read", json!({"groups": [reply["id"]]})).await;
    assert_eq!(r["activity"], 2);
    assert_eq!(cem2.event("inbox.unread").await["activity"], 2);
    cem2.event("inbox.changed").await;
    let r = cem2.ok("inbox.activity", json!({})).await;
    assert_eq!(r["groups"][1]["unread"], 0);
    assert_eq!(r["groups"][0]["unread"], 2);

    // A deleted message leaves its group; a hidden group goes away and is read.
    ece.ok("msg.delete", json!({"id": last})).await;
    let r = cem.ok("inbox.activity", json!({})).await;
    assert_eq!(r["groups"][0]["people_count"], 1);
    assert_eq!(r["groups"][0]["unread"], 1);
    let r = cem.ok("inbox.hide", json!({"groups": [r["groups"][0]["id"]]})).await;
    assert_eq!(r["activity"], 0);
    let r = cem.ok("inbox.activity", json!({})).await;
    assert_eq!(r["groups"].as_array().unwrap().len(), 1);
    // A new mention after hiding starts a new group.
    ayse.ok("msg.send", json!({"target": "#genel", "text": "@cem yine ben"})).await;
    cem.event("inbox.new").await;
    let r = cem.ok("inbox.activity", json!({})).await;
    assert_eq!(r["groups"].as_array().unwrap().len(), 2);
    assert_eq!(r["groups"][0]["count"], 1);
    assert_eq!(cem.ok("inbox.read", json!({"all": "activity"})).await["activity"], 0);

    // Thread replies under my message.
    ayse.ok("msg.send", json!({"target": "#genel", "text": "konuda", "thread": mine})).await;
    cem.event("inbox.new").await;
    let r = cem.ok("inbox.activity", json!({})).await;
    assert_eq!(r["groups"][0]["kind"], "thread");
    assert_eq!(r["groups"][0]["ref"], mine);
    // Ayşe's own inbox does not hold her own messages; Ece's has nothing.
    assert!(ece.ok("inbox.activity", json!({})).await["groups"].as_array().unwrap().is_empty());
    assert_eq!(cem.err("inbox.read", json!({"all": "hepsi"})).await, "bad_request");
}

#[tokio::test]
async fn inbox_chats_one_row_per_conversation() {
    let s = start("open").await;
    let mut ayse = s.user("Ayse").await;
    let mut ece = s.user("Ece").await;
    let mut cem = s.user("Cem").await;
    let mut cem2 = s.resume(&cem.token.clone()).await;
    ayse.ok("msg.send", json!({"target": "@Cem", "text": "selam"})).await;
    ayse.ok("msg.send", json!({"target": "@Cem", "text": "orada mısın?\nikinci satır"})).await;
    ece.ok("msg.send", json!({"target": "@Cem", "text": "naber"})).await;
    cem.ok("msg.send", json!({"target": "@Ece", "text": "iyi"})).await;
    let r = cem.ok("inbox.chats", json!({})).await;
    let chats = r["chats"].as_array().unwrap();
    assert_eq!(chats.len(), 2, "{r}");
    assert_eq!(chats[0]["target"], "@Ece");
    assert_eq!(chats[0]["message"]["text"], "iyi", "my own last message shows too");
    assert_eq!(chats[0]["unread"], 0, "writing reads the conversation");
    assert_eq!(chats[1]["target"], "@Ayse");
    assert_eq!(chats[1]["unread"], 2);
    assert_eq!(chats[1]["user"]["username"], "Ayse");
    assert_eq!(cem.ok("inbox.unread", json!({})).await["chats"], 1);
    let p = cem.ok("inbox.chats", json!({"limit": 1})).await;
    assert_eq!(p["more"], true);
    let p = cem.ok("inbox.chats", json!({"limit": 1, "before": p["chats"][0]["last"]})).await;
    assert_eq!(p["chats"][0]["target"], "@Ayse");

    // Reading it in the inbox moves the conversation's own mark, on every device.
    let r = cem.ok("inbox.read", json!({"targets": ["@Ayse"]})).await;
    assert_eq!(r["chats"], 0);
    let up = cem2.event("read.updated").await;
    assert_eq!(up["target"], "@Ayse");
    // Reading the conversation itself (read.mark) also updates the badge everywhere.
    let id = ayse.ok("msg.send", json!({"target": "@Cem", "text": "?"})).await["message"]["id"].as_i64().unwrap();
    cem.event("inbox.new").await;
    assert_eq!(cem.ok("inbox.unread", json!({})).await["chats"], 1);
    cem2.ok("read.mark", json!({"target": "@Ayse", "id": id})).await;
    let u = cem.event_where("inbox.unread", |d| d["chats"] == 0).await;
    assert_eq!(u["unread"], 0);

    // Hidden until the next message.
    cem.ok("inbox.hide", json!({"targets": ["@Ayse"]})).await;
    let r = cem.ok("inbox.chats", json!({})).await;
    assert_eq!(r["chats"].as_array().unwrap().len(), 1);
    ayse.ok("msg.send", json!({"target": "@Cem", "text": "geri geldim"})).await;
    let r = cem.ok("inbox.chats", json!({})).await;
    assert_eq!(r["chats"][0]["target"], "@Ayse");
    assert_eq!(cem.ok("inbox.read", json!({"all": "chats"})).await["chats"], 0);
    assert_eq!(cem.err("inbox.read", json!({"targets": ["#genel"]})).await, "bad_request");
}

#[tokio::test]
async fn inbox_mute_keeps_conversations_out_of_inbox_and_phone() {
    let s = start("open").await;
    let mut ayse = s.user("Ayse").await;
    let mut cem = s.user("Cem").await;
    let mut cem2 = s.resume(&cem.token.clone()).await;
    for c in [&mut ayse, &mut cem] {
        c.ok("channel.join", json!({"name": "#genel"})).await;
    }
    ayse.ok("msg.send", json!({"target": "@Cem", "text": "selam"})).await;
    assert_eq!(cem.ok("inbox.unread", json!({})).await["chats"], 1);

    let r = cem.ok("inbox.mute", json!({"target": "#genel"})).await;
    assert_eq!(r["muted"], json!(["#genel"]));
    assert_eq!(cem2.event("inbox.muted").await["muted"], json!(["#genel"]));
    let r = cem.ok("inbox.mute", json!({"target": "@Ayse", "muted": true})).await;
    assert_eq!(r["muted"], json!(["#genel", "@Ayse"]));
    assert_eq!(cem.ok("inbox.unread", json!({})).await["chats"], 0, "a muted conversation does not count");
    let r = cem.ok("inbox.chats", json!({})).await;
    assert_eq!(r["chats"][0]["muted"], true);
    assert_eq!(r["chats"][0]["unread"], 1, "it still shows its own unread messages");
    ayse.ok("msg.send", json!({"target": "#genel", "text": "@cem duydun mu"})).await;
    assert!(cem.ok("inbox.activity", json!({})).await["groups"].as_array().unwrap().is_empty());
    assert_eq!(cem.err("inbox.mute", json!({"target": "#yok"})).await, "not_found");

    // The muted list comes with ready.
    let mut cem3 = s.client().await;
    cem3.ok("auth.resume", json!({"token": cem.token.clone()})).await;
    assert_eq!(cem3.event("ready").await["inbox_muted"], json!(["#genel", "@Ayse"]));
    drop(cem3);

    // No phone notification for a muted conversation; an unmuted one still gets one.
    cem.ok("push.register", json!({"kind": "unifiedpush", "target": "https://push.invalid/cem"})).await;
    let tok = cem.token.clone();
    drop(cem);
    drop(cem2);
    tokio::time::sleep(Duration::from_millis(300)).await;
    let pending = || -> i64 { s.app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM push_pending", [], |r| r.get(0)).unwrap() };
    ayse.ok("msg.send", json!({"target": "@Cem", "text": "sessizdeyim"})).await;
    ayse.ok("msg.send", json!({"target": "#genel", "text": "@cem burada da"})).await;
    assert_eq!(pending(), 0);
    let mut cem = s.resume(&tok).await;
    cem.ok("inbox.mute", json!({"target": "@Ayse", "muted": false})).await;
    drop(cem);
    tokio::time::sleep(Duration::from_millis(300)).await;
    ayse.ok("msg.send", json!({"target": "@Cem", "text": "şimdi?"})).await;
    assert_eq!(pending(), 1);
}

#[tokio::test]
async fn inbox_search_by_person_and_text() {
    let s = start("open").await;
    let mut ayse = s.user("Ayse").await;
    let mut cem = s.user("Cem").await;
    let mut kerem = s.user("Kerem").await;
    for c in [&mut ayse, &mut cem, &mut kerem] {
        c.ok("channel.join", json!({"name": "#genel"})).await;
    }
    ayse.ok("msg.send", json!({"target": "@Cem", "text": "Yarın şirkette toplantı var"})).await;
    kerem.ok("msg.send", json!({"target": "#genel", "text": "@cem maç akşam"})).await;
    let r = cem.ok("inbox.search", json!({"query": "ayş"})).await;
    assert_eq!(r["chats"][0]["target"], "@Ayse", "{r}");
    let r = cem.ok("inbox.search", json!({"query": "sirket"})).await;
    assert_eq!(r["messages"][0]["target"], "@Ayse", "{r}");
    assert!(r["chats"].as_array().unwrap().is_empty());
    let r = cem.ok("inbox.search", json!({"query": "kerem"})).await;
    assert_eq!(r["activity"][0]["kind"], "mention", "{r}");
    let r = cem.ok("inbox.search", json!({"query": "MAÇ"})).await;
    assert_eq!(r["activity"].as_array().unwrap().len(), 1, "{r}");
    let r = cem.ok("inbox.search", json!({"query": "x"})).await;
    assert!(r["activity"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn inbox_everyone_only_from_those_allowed_and_in_bulk() {
    let s = start("open").await;
    let mut owner = s.user("Deniz").await; // the first account owns the server
    let mut ayse = s.user("Ayse").await;
    owner.ok("channel.join", json!({"name": "#genel"})).await;
    ayse.ok("channel.join", json!({"name": "#genel"})).await;
    // Twenty more members, straight into the database.
    let ch = {
        let c = s.app.db.lock().unwrap();
        let ch = magnupd::db::channel_by_name(&c, "#genel").unwrap().unwrap().id;
        for k in 0..20 {
            let u = magnupd::db::insert_user(&c, &format!("uye{k}"), &format!("uye{k}@test.dev"), "x", "member", None, 1).unwrap();
            magnupd::db::set_verified(&c, u).unwrap();
            magnupd::db::add_member(&c, ch, u, "member", 1).unwrap();
        }
        ch
    };
    let items = |id: i64| -> i64 { s.app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM inbox_items WHERE message_id = ?1", [id], |r| r.get(0)).unwrap() };
    let id = ayse.ok("msg.send", json!({"target": "#genel", "text": "@everyone bakın"})).await["message"]["id"].as_i64().unwrap();
    assert_eq!(items(id), 0, "a member without MENTION_ALL calls nobody");
    let first = owner.ok("msg.send", json!({"target": "#genel", "text": "@herkes toplantı"})).await["message"]["id"].as_i64().unwrap();
    assert_eq!(items(first), 21, "everyone but the author");
    let second = owner.ok("msg.send", json!({"target": "#genel", "text": "@here unutmayın"})).await["message"]["id"].as_i64().unwrap();
    ayse.event_where("inbox.new", |d| d["id"] == second).await;
    let r = ayse.ok("inbox.activity", json!({})).await;
    assert_eq!(r["groups"].as_array().unwrap().len(), 1, "both join one group: {r}");
    assert_eq!(r["groups"][0]["count"], 2);
    assert_eq!(r["groups"][0]["unread"], 2);
    let groups: i64 = s.app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM inbox_groups WHERE channel_id = ?1", [ch], |r| r.get(0)).unwrap();
    assert_eq!(groups, 21);
}

// ------------------------------------------------------------------ bağımsız inceleme (3.2)

/// Behind a proxy that appends to `X-Forwarded-For` (nginx), the client's own entry stands
/// on the left: changing it on every try must not dodge the per-address login limit.
#[tokio::test]
async fn review_login_limit_ignores_spoofed_forwarded_for() {
    let s = start("open").await;
    let _ayse = s.user("Ayse").await;
    for i in 0..20 {
        let mut c = ws_from(&s, &format!("10.9.{i}.1, 203.0.113.50")).await;
        assert_eq!(c.err("auth.login", json!({"login": "Ayse", "password": "yanlis-parola"})).await, "unauthorized");
    }
    let mut c = ws_from(&s, "1.2.3.4, 203.0.113.50").await;
    assert_eq!(c.err("auth.login", json!({"login": "Ayse", "password": "parola123"})).await, "rate_limited");
    let mut c = ws_from(&s, "203.0.113.51").await;
    c.ok("auth.login", json!({"login": "Ayse", "password": "parola123"})).await;
}

/// Groups of a channel I left and groups only of people I blocked are not on a page at all:
/// a first page made only of them came back empty with `more`, and the app showed an empty
/// Etkinlik tab (and asked for the same page again).
#[tokio::test]
async fn review_inbox_activity_pages_skip_left_channels_and_blocked_people() {
    let s = start("open").await;
    let mut ayse = s.user("Ayse").await;
    let mut cem = s.user("Cem").await;
    let mut kerem = s.user("Kerem").await;
    for c in [&mut ayse, &mut cem, &mut kerem] {
        c.ok("channel.join", json!({"name": "#genel"})).await;
        c.ok("channel.join", json!({"name": "#oda"})).await;
    }
    ayse.ok("msg.send", json!({"target": "#genel", "text": "@cem eski"})).await;
    ayse.ok("msg.send", json!({"target": "#oda", "text": "@cem odada"})).await;
    // Kerem's own group: a reply to Cem's message.
    let mine = cem.ok("msg.send", json!({"target": "#genel", "text": "benim"})).await["message"]["id"].as_i64().unwrap();
    kerem.ok("msg.send", json!({"target": "#genel", "text": "yanıt", "reply_to": mine})).await;
    assert_eq!(cem.ok("inbox.activity", json!({})).await["groups"].as_array().unwrap().len(), 3);
    cem.ok("channel.part", json!({"name": "#oda"})).await;
    cem.ok("user.block", json!({"user": "Kerem"})).await;
    let r = cem.ok("inbox.activity", json!({"limit": 1})).await;
    assert_eq!(r["groups"].as_array().unwrap().len(), 1, "{r}");
    assert_eq!(r["groups"][0]["target"], "#genel");
    assert_eq!(r["groups"][0]["kind"], "mention");
    assert_eq!(r["more"], false, "{r}");
    assert_eq!(cem.ok("inbox.unread", json!({})).await["activity"], 1);
}

/// "Sessizdeki kanal okunmamış sayısına girmez": items that came before muting stop
/// counting too; a hidden private conversation (not on the list) does not count until its
/// next message brings it back.
#[tokio::test]
async fn review_inbox_counts_leave_out_muted_channels_and_hidden_chats() {
    let s = start("open").await;
    let mut ayse = s.user("Ayse").await;
    let mut cem = s.user("Cem").await;
    for c in [&mut ayse, &mut cem] {
        c.ok("channel.join", json!({"name": "#genel"})).await;
    }
    ayse.ok("msg.send", json!({"target": "#genel", "text": "@cem bak"})).await;
    ayse.ok("msg.send", json!({"target": "@Cem", "text": "selam"})).await;
    assert_eq!(cem.ok("inbox.unread", json!({})).await, json!({"unread": 2, "activity": 1, "chats": 1}));
    let r = cem.ok("inbox.mute", json!({"target": "#genel"})).await;
    assert_eq!(r["muted"], json!(["#genel"]));
    assert_eq!(cem.ok("inbox.unread", json!({})).await["activity"], 0);
    cem.ok("inbox.mute", json!({"target": "#genel", "muted": false})).await;
    assert_eq!(cem.ok("inbox.unread", json!({})).await["activity"], 1);
    let r = cem.ok("inbox.hide", json!({"targets": ["@Ayse"]})).await;
    assert_eq!(r["chats"], 0, "{r}");
    assert!(cem.ok("inbox.chats", json!({})).await["chats"].as_array().unwrap().is_empty());
    ayse.ok("msg.send", json!({"target": "@Cem", "text": "geri"})).await;
    assert_eq!(cem.ok("inbox.unread", json!({})).await["chats"], 1);
    let r = cem.ok("inbox.chats", json!({})).await;
    assert_eq!(r["chats"][0]["unread"], 2, "the row still shows every unread message: {r}");
}

/// What a blocked person wrote does not make an activity group a search hit; a search
/// query is bounded like `msg.search`'s.
#[tokio::test]
async fn review_inbox_search_ignores_blocked_and_long_queries() {
    let s = start("open").await;
    let mut ayse = s.user("Ayse").await;
    let mut cem = s.user("Cem").await;
    let mut kerem = s.user("Kerem").await;
    for c in [&mut ayse, &mut cem, &mut kerem] {
        c.ok("channel.join", json!({"name": "#genel"})).await;
    }
    ayse.ok("msg.send", json!({"target": "#genel", "text": "@cem selam"})).await;
    kerem.ok("msg.send", json!({"target": "#genel", "text": "@cem zebra"})).await;
    let r = cem.ok("inbox.search", json!({"query": "zebra"})).await;
    assert_eq!(r["activity"].as_array().unwrap().len(), 1);
    cem.ok("user.block", json!({"user": "Kerem"})).await;
    let r = cem.ok("inbox.search", json!({"query": "zebra"})).await;
    assert!(r["activity"].as_array().unwrap().is_empty(), "{r}");
    let r = cem.ok("inbox.search", json!({"query": "selam"})).await;
    assert_eq!(r["activity"][0]["people"][0]["name"], "Ayse", "{r}");
    assert_eq!(r["activity"][0]["people_count"], 1, "{r}");
    assert_eq!(cem.err("inbox.search", json!({"query": "a".repeat(201)})).await, "bad_request");
}

/// A bot token's scopes cover the inbox: without `messages.read` it cannot read mentions or
/// private messages there, and a bot limited to some channels has no inbox list.
#[tokio::test]
async fn review_bot_scopes_cover_the_inbox() {
    let s = start("open").await;
    let mut deniz = s.user("Deniz").await;
    let mut ece = s.user("Ece").await;
    ece.ok("channel.join", json!({"name": "#oda"})).await;
    let http = reqwest::Client::new();
    let r: Value = http.post(format!("{}/api/admin/bots", s.base)).bearer_auth(&deniz.token)
        .json(&json!({"username": "kisitli", "channels": ["#genel", "#oda"], "scopes": ["messages.send"]})).send().await.unwrap().json().await.unwrap();
    let bot_id = r["id"].as_i64().unwrap();
    let mut bot = s.resume(r["token"].as_str().unwrap()).await;
    ece.ok("msg.send", json!({"target": "#genel", "text": "@kisitli gizli"})).await;
    for m in ["inbox.activity", "inbox.list", "inbox.chats", "inbox.search"] {
        assert_eq!(bot.err(m, json!({"query": "gizli"})).await, "forbidden", "{m}");
    }
    let oda = magnupd::db::channel_by_name(&s.app.db.lock().unwrap(), "#oda").unwrap().unwrap().id;
    let (st, _) = community_panel(&s, &deniz.token, "POST", &format!("/api/admin/bots/{bot_id}/scopes"), json!({"scopes": ["messages.send", "messages.read"], "read_channels": [oda]})).await;
    assert_eq!(st, 200);
    assert_eq!(bot.err("inbox.activity", json!({})).await, "forbidden");
    assert_eq!(bot.err("inbox.list", json!({})).await, "forbidden");
    bot.ok("inbox.unread", json!({})).await;
    let (st, _) = community_panel(&s, &deniz.token, "POST", &format!("/api/admin/bots/{bot_id}/scopes"), json!({"scopes": ["messages.send", "messages.read"], "read_channels": []})).await;
    assert_eq!(st, 200);
    let r = bot.ok("inbox.activity", json!({})).await;
    assert_eq!(r["groups"].as_array().unwrap().len(), 1);
    deniz.ok("inbox.activity", json!({})).await;
}

/// Reading a private conversation that has no messages yet (or an empty list of groups)
/// reads nothing else: only the old form without any field reads the activity tab.
#[tokio::test]
async fn review_inbox_read_with_empty_lists_reads_nothing_else() {
    let s = start("open").await;
    let mut ayse = s.user("Ayse").await;
    let mut cem = s.user("Cem").await;
    let _ece = s.user("Ece").await;
    for c in [&mut ayse, &mut cem] {
        c.ok("channel.join", json!({"name": "#genel"})).await;
    }
    ayse.ok("msg.send", json!({"target": "#genel", "text": "@cem bak"})).await;
    assert_eq!(cem.ok("inbox.unread", json!({})).await["activity"], 1);
    assert_eq!(cem.ok("inbox.read", json!({"targets": ["@Ece"]})).await["activity"], 1);
    assert_eq!(cem.ok("inbox.read", json!({"groups": []})).await["activity"], 1);
    assert_eq!(cem.ok("inbox.read", json!({})).await["activity"], 0, "the 3.0/3.1 form still reads it");
}

/// Multi-language (docs/COK-DIL.md): the connection's language, errors with keys, a system
/// line rendered for each reader in their own language, live and in history.
#[tokio::test]
async fn languages() {
    let s = start("invite").await;
    let mut a = s.user("Deniz").await;
    let deniz = magnupd::db::user_by_name(&s.app.db.lock().unwrap(), "Deniz").unwrap().unwrap().id;
    give(&s.app, deniz, "admin");
    // Ece's app speaks English: `hello` carries the locale.
    let mut b = {
        let url = s.base.replace("http://", "ws://") + "/ws";
        let (ws, _) = tokio_tungstenite::connect_async(url).await.unwrap();
        let mut c = Client { ws, next: 0, events: Vec::new(), token: String::new() };
        c.ok("hello", json!({"protocol": "magnup/1", "client": "test", "locale": "en-GB"})).await;
        let email = "ece@test.dev";
        c.ok("auth.register", json!({"username": "Ece", "email": email, "password": "parola123", "invite": s.invite(1)})).await;
        let code = s.app.mailer().last_code(email).expect("code logged");
        let r = c.ok("auth.verify", json!({"username": "Ece", "code": code, "device": "test"})).await;
        c.token = r["token"].as_str().unwrap().to_string();
        let ready = c.event("ready").await;
        assert_eq!(ready["user"]["locale"], "en-GB", "the first language seen becomes the account's");
        c
    };
    // Errors: `msg` in the connection's language, `key` and `args` for clients.
    let e = b.call("msg.send", json!({"target": "#yok", "text": "x"})).await;
    assert_eq!(e["err"]["key"], "error.no_channel_named");
    assert_eq!(e["err"]["args"]["channel"], "#yok");
    assert_eq!(e["err"]["msg"], "No channel #yok");
    let e = a.call("msg.send", json!({"target": "#yok", "text": "x"})).await;
    assert_eq!(e["err"]["msg"], "#yok diye bir kanal yok");
    // Commands: descriptions in each person's language, the same English names.
    let l = b.ok("command.list", json!({"channel": "#genel"})).await;
    let dice = l["commands"].as_array().unwrap().iter().find(|c| c["name"] == "dice").unwrap().clone();
    assert_eq!(dice["description"], "Roll a die");
    // A system line (the disappearing-message timer) for two people in one channel: each
    // sees their language, live and in history; the stored text is Turkish.
    a.ok("conv.disappear", json!({"target": "#genel", "seconds": 3600})).await;
    let mine = a.event("message.new").await;
    let theirs = b.event("message.new").await;
    assert_eq!(mine["message"]["text"], "⏱ Deniz süreli mesajları açtı: yeni mesajlar 1 saat sonra silinir.");
    assert_eq!(theirs["message"]["text"], "⏱ Deniz turned on disappearing messages: new messages are deleted after 1 hour.");
    assert_eq!(theirs["message"]["extra"]["i18n"]["key"], "system.disappear_on");
    let id = mine["message"]["id"].as_i64().unwrap();
    let stored: String = s.app.db.lock().unwrap().query_row("SELECT text FROM messages WHERE id = ?1", [id], |r| r.get(0)).unwrap();
    assert_eq!(stored, mine["message"]["text"]);
    let h = b.ok("msg.history", json!({"target": "#genel"})).await;
    let line = h["messages"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap().clone();
    assert!(line["text"].as_str().unwrap().starts_with("⏱ Deniz turned on"), "{line}");
    // Changing the account's language changes this connection's too.
    let r = a.ok("account.update", json!({"locale": "en"})).await;
    assert_eq!(r["locale"], "en");
    assert_eq!(a.event("account.updated").await["locale"], "en");
    let h = a.ok("msg.history", json!({"target": "#genel"})).await;
    let line = h["messages"].as_array().unwrap().iter().find(|m| m["id"] == id).unwrap().clone();
    assert!(line["text"].as_str().unwrap().starts_with("⏱ Deniz turned on"), "{line}");
    assert_eq!(a.err("account.update", json!({"locale": "not a tag"})).await, "bad_request");
    // A language without a catalogue falls back to English.
    a.ok("account.update", json!({"locale": "de"})).await;
    let e = a.call("msg.send", json!({"target": "#yok", "text": "x"})).await;
    assert_eq!(e["err"]["msg"], "No channel #yok");
    // A person cannot write a deferred text for the server to render.
    let r = b.ok("msg.send", json!({"target": "#genel", "text": "\u{FDD0}error.no_such_message\u{FDD2}"})).await;
    assert_eq!(r["message"]["text"], "error.no_such_message");
    // The panel's HTTP answers follow its language.
    let http = reqwest::Client::new();
    let r: Value = http.get(format!("{}/api/admin/users/999999", s.base)).bearer_auth(&a.token).header("x-magnup-locale", "en").send().await.unwrap().json().await.unwrap();
    assert_eq!(r["error"], "No such user");
    let r: Value = http.get(format!("{}/api/admin/users/999999", s.base)).bearer_auth(&a.token).header("accept-language", "tr-TR,tr;q=0.9").send().await.unwrap().json().await.unwrap();
    assert_eq!(r["error"], "Kullanıcı yok");
    // The panel page opens in the browser's language (or the one its menu remembered).
    let page = http.get(format!("{}/dashboard", s.base)).header("accept-language", "en-US,en;q=0.9").send().await.unwrap().text().await.unwrap();
    assert!(page.contains("<html lang=\"en\" dir=\"ltr\">") && page.contains("window.I18N = {") && page.contains("\"lang\":\"en\""));
    let page = http.get(format!("{}/dashboard", s.base)).header("cookie", "magnup_lang=tr").header("accept-language", "en").send().await.unwrap().text().await.unwrap();
    assert!(page.contains("<html lang=\"tr\""));
    let r = http.get(format!("{}/panel/locales/en.json", s.base)).send().await.unwrap();
    assert_eq!(r.status(), 200);
    assert!(r.json::<Value>().await.unwrap()["common.log_out"].is_string());
}

/// Bağımsız inceleme (4.0): text that reaches the server over HTTP never carries the
/// deferred-text markers (crate::i18n), as over the WebSocket: an attachment's file name
/// and the panel's forms (JSON bodies). Before, a file named with a lone U+FDD0 cut every
/// frame it was in (history, live message) into invalid JSON for everyone in the channel.
#[tokio::test]
async fn http_inputs_carry_no_text_markers() {
    let s = start("open").await;
    let mut a = s.user("Deniz").await;
    let mut b = s.user("Ece").await;
    let http = reqwest::Client::new();
    let r: Value = http
        .post(format!("{}/api/upload", s.base))
        .bearer_auth(&a.token)
        .header("content-type", "text/plain")
        .header("x-filename", "not%EF%B7%90lar.txt")
        .body("x")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r["attachment"]["name"], "notlar.txt");
    let att = r["attachment"]["id"].as_str().unwrap().to_string();
    a.ok("msg.send", json!({"target": "#genel", "text": "", "attachments": [att]})).await;
    assert_eq!(b.event("message.new").await["message"]["attachments"][0]["name"], "notlar.txt");
    // A panel form: raw and `\uFDD0`-escaped markers are removed before the handler sees them.
    let body = "{\"color\": \"#FF643D\", \"description\": \"a\\uFDD0error.slow_down\\uFDD2b\", \"welcome\": \"\u{FDD0}x\"}";
    let r = http.post(format!("{}/api/admin/brand", s.base)).bearer_auth(&a.token).header("content-type", "application/json").body(body).send().await.unwrap();
    assert_eq!(r.status(), 200, "{:?}", r.text().await);
    let v: Value = http.get(format!("{}/api/admin/brand", s.base)).bearer_auth(&a.token).send().await.unwrap().json().await.unwrap();
    let txt = v.to_string();
    assert!(!txt.contains('\u{FDD0}') && !txt.contains('\u{FDD2}'), "{txt}");
    assert!(txt.contains("aerror.slow_downb"), "{txt}");
}

// ---------------------------------------------------------------- 4.1 security review (group B)

/// Waits until the server closes this client's socket.
async fn closed_by_server(c: &mut Client) -> bool {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            match c.ws.next().await {
                None | Some(Err(_)) | Some(Ok(Message::Close(_))) => break,
                _ => {}
            }
        }
    })
    .await
    .is_ok()
}

/// Wrong reset codes count per account across new codes; bots get no reset code.
#[tokio::test]
async fn security_reset_codes_limited_across_new_codes() {
    let s = start("open").await;
    let _owner = s.user("Patron").await;
    let _selin = s.user("Selin").await;
    let id = user_id(&s, "Selin");
    let mut c = s.client().await;
    let now = magnupd::util::now_ms();
    for round in 0..2 {
        // A new code each round (as a re-request a minute later would give).
        magnupd::db::set_code(&s.app.db.lock().unwrap(), id, "reset", "424242", now + 600_000, now).unwrap();
        for _ in 0..5 {
            let code = c.err("auth.reset", json!({"email": "selin@test.dev", "code": "111111", "password": "yeniparola1"})).await;
            assert_eq!(code, "invalid_code", "round {round}");
        }
    }
    magnupd::db::set_code(&s.app.db.lock().unwrap(), id, "reset", "424242", now + 600_000, now).unwrap();
    assert_eq!(c.err("auth.reset", json!({"email": "selin@test.dev", "code": "424242", "password": "yeniparola1"})).await, "rate_limited");
    // While blocked no new code is mailed either.
    let before = s.app.mailer().last_code("selin@test.dev");
    c.ok("auth.reset_request", json!({"email": "selin@test.dev"})).await;
    assert_eq!(s.app.mailer().last_code("selin@test.dev"), before);

    // A bot's made-up address gets no reset code.
    let bot = magnupd::db::insert_bot(&s.app.db.lock().unwrap(), "Yardimci", "Yardımcı", "bot", now).unwrap();
    c.ok("auth.reset_request", json!({"email": "yardimci@bot.invalid"})).await;
    assert!(s.app.mailer().last_code("yardimci@bot.invalid").is_none());
    magnupd::db::set_code(&s.app.db.lock().unwrap(), bot, "reset", "123123", now + 600_000, now).unwrap();
    assert_eq!(c.err("auth.reset", json!({"email": "yardimci@bot.invalid", "code": "123123", "password": "yeniparola1"})).await, "invalid_code");
}

/// Registering again with a pending account's name and address keeps its password;
/// `silinmis-` names are the server's; a bad invite deletes nobody's sign-up.
#[tokio::test]
async fn security_registration_restart_and_invites() {
    let s = start("open").await;
    let _owner = s.user("Patron").await;
    let mut victim = s.client().await;
    victim.ok("auth.register", json!({"username": "Alya", "email": "alya@test.dev", "password": "kurbanparola"})).await;
    let id = user_id(&s, "Alya");
    s.app.db.lock().unwrap().execute("UPDATE codes SET created = created - 61000 WHERE user_id = ?1", [id]).unwrap();
    let mut attacker = s.client().await;
    attacker.ok("auth.register", json!({"username": "Alya", "email": "alya@test.dev", "password": "saldirganparola"})).await;
    let code = s.app.mailer().last_code("alya@test.dev").unwrap();
    victim.ok("auth.verify", json!({"username": "Alya", "code": code})).await;
    let mut c = s.client().await;
    assert_eq!(c.err("auth.login", json!({"login": "Alya", "password": "saldirganparola"})).await, "unauthorized");
    c.ok("auth.login", json!({"login": "Alya", "password": "kurbanparola"})).await;

    let mut x = s.client().await;
    assert_eq!(x.err("auth.register", json!({"username": "silinmis-7", "email": "s7@test.dev", "password": "parola123"})).await, "conflict");

    // Invite-only: a request with a wrong invite leaves the pending sign-up alone.
    let s = start("invite").await;
    let _owner = s.user("Patron").await;
    let mut a = s.client().await;
    a.ok("auth.register", json!({"username": "Bora", "email": "bora@test.dev", "password": "parola123", "invite": s.invite(1)})).await;
    let mut b = s.client().await;
    assert_eq!(b.err("auth.register", json!({"username": "Bora", "email": "baska@test.dev", "password": "parola123", "invite": "YANLIS"})).await, "invite_required");
    assert!(magnupd::db::user_by_name(&s.app.db.lock().unwrap(), "Bora").unwrap().is_some());
    // An invite made by someone who may no longer invite admits nobody.
    let deniz = s.user("Deniz").await;
    let did = user_id(&s, "Deniz");
    let now = magnupd::util::now_ms();
    magnupd::db::insert_invite(&s.app.db.lock().unwrap(), "ESKIDAVET", Some(did), 5, now + 3_600_000, now).unwrap();
    assert_eq!(b.err("auth.register", json!({"username": "Cana", "email": "cana@test.dev", "password": "parola123", "invite": "ESKIDAVET"})).await, "invite_required");
    drop(deniz);
}

/// Logging out ends every connection on the same token; the session cannot come back.
#[tokio::test]
async fn security_logout_closes_other_connections_of_the_session() {
    let s = start("open").await;
    let mut a = s.user("Ayse").await;
    let mut copy = s.resume(&a.token.clone()).await;
    a.ok("auth.logout", json!({})).await;
    assert!(closed_by_server(&mut copy).await, "the copy of the token is closed");
    let mut again = s.client().await;
    assert_eq!(again.err("auth.resume", json!({"token": a.token})).await, "unauthorized");
}

/// A game ticket logs in only to its table: no auth methods, and it ends with the session.
#[tokio::test]
async fn security_game_ticket_only_its_table() {
    let s = start("open").await;
    let mut ayse = s.user("Ayse").await;
    let mut cem = s.user("Cem").await;
    let t = ayse.ok("game.create", json!({"kind": "xox", "place": "@Cem"})).await["table"].clone();
    let id = t["id"].as_i64().unwrap();
    cem.ok("game.join", json!({"id": id})).await;
    let tk = cem.ok("game.ticket", json!({"id": id})).await;
    // An ordinary /ws connection using the ticket.
    let mut page = s.client().await;
    page.ok("auth.game", json!({"ticket": tk["ticket"]})).await;
    assert_eq!(page.err("auth.sessions", json!({})).await, "forbidden");
    assert_eq!(page.err("auth.revoke", json!({"session": 1})).await, "forbidden");
    // The session that asked for it ends: the page closes and the ticket stops working.
    cem.ok("auth.logout", json!({})).await;
    assert!(closed_by_server(&mut page).await);
    let mut page2 = s.client_at("/ws/game").await;
    assert_eq!(page2.err("auth.game", json!({"ticket": tk["ticket"]})).await, "unauthorized");
}

/// Scheduled messages of a suspended account, or of a bot without the scope, are not sent.
#[tokio::test]
async fn security_scheduled_messages_follow_suspension_and_scopes() {
    let s = start("open").await;
    let mut ayse = s.user("Ayse").await;
    let mut cem = s.user("Cem").await;
    let at = magnupd::util::now_ms() + 3_600_000;
    cem.ok("msg.schedule", json!({"target": "#genel", "text": "askıdan gelen", "at": at})).await;
    let cid = user_id(&s, "Cem");
    {
        let c = s.app.db.lock().unwrap();
        c.execute("UPDATE scheduled SET at = 0", []).unwrap();
        c.execute("UPDATE users SET suspended_at = 1 WHERE id = ?1", [cid]).unwrap();
    }
    magnupd::api::run_due(&s.app);
    let n: i64 = s.app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM messages WHERE text = 'askıdan gelen'", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 0);

    let (mut bot, _) = make_bot(&s, &ayse, "Zamanli", &["#genel"]).await;
    bot.ok("msg.schedule", json!({"target": "#genel", "text": "bottan gelen", "at": at})).await;
    let bid = user_id(&s, "Zamanli");
    let r = reqwest::Client::new()
        .post(format!("{}/api/admin/bots/{bid}/scopes", s.base))
        .bearer_auth(&ayse.token)
        .json(&json!({"scopes": ["messages.read"], "read_channels": []}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200, "{:?}", r.text().await);
    s.app.db.lock().unwrap().execute("UPDATE scheduled SET at = 0", []).unwrap();
    magnupd::api::run_due(&s.app);
    let n: i64 = s.app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM messages WHERE text = 'bottan gelen'", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 0);
    ayse.no_event("nothing").await;
}

/// Nearby certificates end with their session (and with a password reset); one from a
/// deleted account's reused id is refused.
#[tokio::test]
async fn security_nearby_certificates_end_with_the_session() {
    use magnup_proto::nearby::public_of;
    let s = start("open").await;
    let mut deniz = s.user("Deniz").await;
    let _ece = s.user("Ece").await;
    // The phone has a login of its own.
    let mut ece_phone = s.client().await;
    ece_phone.ok("auth.login", json!({"login": "Ece", "password": "parola123", "device": "telefon"})).await;
    ece_phone.event("ready").await;
    let dev = [9u8; 32];
    let cert = ece_phone.ok("nearby.cert", json!({"key": public_of(&dev).unwrap()})).await["cert"].clone();
    let now = magnupd::util::now_ms();
    let item = nearby_item(&cert, &dev, "room", None, r#"{"t":"bir"}"#, now - 1000);
    assert_eq!(deniz.ok("nearby.upload", json!({"items": [item]})).await["results"][0]["status"], "ok");
    // Logging out on the phone keeps its certificate.
    ece_phone.ok("auth.logout", json!({})).await;
    let item = nearby_item(&cert, &dev, "room", None, r#"{"t":"iki"}"#, now - 500);
    assert_eq!(deniz.ok("nearby.upload", json!({"items": [item]})).await["results"][0]["status"], "ok");
    // A password reset ends it.
    let mut r = s.client().await;
    r.ok("auth.reset_request", json!({"email": "ece@test.dev"})).await;
    let code = s.app.mailer().last_code("ece@test.dev").unwrap();
    r.ok("auth.reset", json!({"email": "ece@test.dev", "code": code, "password": "yeniparola1"})).await;
    let item = nearby_item(&cert, &dev, "room", None, r#"{"t":"üç"}"#, now - 100);
    assert_eq!(deniz.ok("nearby.upload", json!({"items": [item]})).await["results"][0]["status"], "cert");

    // A certificate the server never recorded (made with its key by hand) counts only when
    // it predates the records and names the account as it is now.
    let seed: Vec<u8> = s.app.db.lock().unwrap().query_row("SELECT seed FROM nearby_server WHERE id = 1", [], |r| r.get(0)).unwrap();
    let did = user_id(&s, "Deniz");
    let fresh = magnup_proto::nearby::Cert::issue(&seed, did, "Deniz", &public_of(&dev).unwrap(), None, now + 30 * 86_400_000).unwrap();
    let item = nearby_item(&serde_json::to_value(&fresh).unwrap(), &dev, "room", None, r#"{"t":"dört"}"#, now - 50);
    assert_eq!(deniz.ok("nearby.upload", json!({"items": [item]})).await["results"][0]["status"], "cert");
    s.app.db.lock().unwrap().execute("INSERT OR REPLACE INTO nearby_certs_since (id, ts) VALUES (1, ?1)", [now + 31 * 86_400_000]).unwrap();
    let item = nearby_item(&serde_json::to_value(&fresh).unwrap(), &dev, "room", None, r#"{"t":"beş"}"#, now - 40);
    assert_eq!(deniz.ok("nearby.upload", json!({"items": [item]})).await["results"][0]["status"], "ok");
    let renamed = magnup_proto::nearby::Cert::issue(&seed, did, "Eski", &public_of(&dev).unwrap(), None, now + 30 * 86_400_000).unwrap();
    let item = nearby_item(&serde_json::to_value(&renamed).unwrap(), &dev, "room", None, r#"{"t":"altı"}"#, now - 30);
    assert_eq!(deniz.ok("nearby.upload", json!({"items": [item]})).await["results"][0]["status"], "cert");
}

/// The require-2FA rule holds on every panel request and for `/announce`; only the owner
/// changes it; audit retention is at least 7 days.
#[tokio::test]
async fn security_admin_two_step_policy_everywhere() {
    let s = start("open").await;
    let mut owner = s.user("Patron").await;
    let mut admin = s.user("Yonetici").await;
    give(&s.app, user_id(&s, "Yonetici"), "admin");
    let http = reqwest::Client::new();
    let st = http.get(format!("{}/api/admin/overview", s.base)).bearer_auth(&admin.token).send().await.unwrap().status();
    assert_eq!(st, 200);
    let secret = owner.ok("account.2fa.setup", json!({})).await["secret"].as_str().unwrap().to_string();
    owner.ok("account.2fa.enable", json!({"password": "parola123", "code": totp_now(&secret)})).await;
    owner.ok("server.safety", json!({"require_2fa_admins": true})).await;
    let st = http.get(format!("{}/api/admin/overview", s.base)).bearer_auth(&admin.token).send().await.unwrap().status();
    assert_eq!(st, 403, "an app session without two-step login does no admin work in the panel");
    let r = admin.call("command.run", json!({"channel": "#genel", "name": "announce", "text": "herkese"})).await;
    assert_eq!(r["ok"], false, "{r}");
    // A settings manager who is not the owner cannot lift the rule, or cut the audit log.
    let mut m = s.user("Ayarci").await;
    let mid = user_id(&s, "Ayarci");
    {
        let c = s.app.db.lock().unwrap();
        c.execute("INSERT INTO roles (name, perms, position, created) VALUES ('ayar', ?1, 5, 0)", [magnupd::perms::MANAGE_SERVER as i64]).unwrap();
        let rid = c.last_insert_rowid();
        magnupd::perms::set_user_role(&c, mid, rid, true).unwrap();
    }
    assert_eq!(m.err("server.safety", json!({"require_2fa_admins": false})).await, "forbidden");
    m.ok("server.safety", json!({"require_2fa_admins": true, "verification": "none"})).await;
    m.ok("server.safety", json!({"audit_days": 1})).await;
    assert_eq!(s.app.settings().audit_days, magnupd::audit::DEFAULT_DAYS, "left out for others");
    assert_eq!(owner.err("server.safety", json!({"audit_days": 1})).await, "bad_request");
    owner.ok("server.safety", json!({"audit_days": 7})).await;
}

/// Adding a passkey with two-step login on needs the code; codes work once.
#[tokio::test]
async fn security_passkey_enrolment_and_totp_reuse() {
    let dir = tempfile::tempdir().unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let cfg = Config { name: "Yerel".into(), public_url: format!("http://localhost:{port}"), data_dir: dir.path().to_path_buf(), registration: "open".into(), skip_setup: true, ..Config::default() };
    let app = App::open(cfg).unwrap();
    let router = magnupd::router(app.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let s = Server { app, base: format!("http://127.0.0.1:{port}"), _dir: dir };
    let mut deniz = s.user("Deniz").await;
    let secret = deniz.ok("account.2fa.setup", json!({})).await["secret"].as_str().unwrap().to_string();
    deniz.ok("account.2fa.enable", json!({"password": "parola123", "code": totp_now(&secret)})).await;
    assert_eq!(deniz.err("account.passkey.begin", json!({"password": "parola123"})).await, "totp_required");
    let code = totp_now(&secret);
    deniz.ok("account.passkey.begin", json!({"password": "parola123", "code": code})).await;
    // The same code does not log in a second time.
    let mut c = s.client().await;
    assert_eq!(c.err("auth.login", json!({"login": "Deniz", "password": "parola123", "totp": code})).await, "invalid_code");
    // The panel asks for it too.
    let r = reqwest::Client::new().post(format!("{}/api/admin/passkeys", s.base)).bearer_auth(&deniz.token).json(&json!({"password": "parola123"})).send().await.unwrap();
    assert_eq!(r.status(), 401);
}

/// Deleting an account removes its ways back in; a taken `silinmis-` name does not block it.
#[tokio::test]
async fn security_account_deletion_is_complete() {
    let s = start("open").await;
    let _owner = s.user("Patron").await;
    let mut b = s.user("Burak").await;
    let bid = user_id(&s, "Burak");
    {
        let c = s.app.db.lock().unwrap();
        let now = magnupd::util::now_ms();
        magnupd::db::insert_user(&c, &format!("silinmis-{bid}"), "eski@test.dev", "!", "member", None, now).unwrap();
        c.execute("INSERT INTO passkeys (id, user_id, name, data, created) VALUES ('pk1', ?1, 'x', '{}', 0)", [bid]).unwrap();
    }
    b.ok("account.delete", json!({"password": "parola123"})).await;
    s.app.db.lock().unwrap().execute("UPDATE users SET delete_at = 1 WHERE id = ?1", [bid]).unwrap();
    magnupd::api::run_due(&s.app);
    let c = s.app.db.lock().unwrap();
    let (kind, name): (String, String) = c.query_row("SELECT kind, username FROM users WHERE id = ?1", [bid], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!(kind, "deleted");
    assert!(name.starts_with(&format!("silinmis-{bid}-")), "{name}");
    let pk: i64 = c.query_row("SELECT COUNT(*) FROM passkeys WHERE user_id = ?1", [bid], |r| r.get(0)).unwrap();
    assert_eq!(pk, 0);
}

/// A moderator's mute stops a webhook; panel changes are in the audit log; message text in
/// the log follows channel visibility.
#[tokio::test]
async fn security_webhook_mute_audit_rows_and_audit_text() {
    let s = start("open").await;
    let mut owner = s.user("Patron").await;
    let http = reqwest::Client::new();
    let r: Value = http
        .post(format!("{}/api/admin/webhooks", s.base))
        .bearer_auth(&owner.token)
        .json(&json!({"username": "Kanca", "channel": "#genel"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let url = r["url"].as_str().expect("webhook url").to_string();
    owner.ok("channel.mute", json!({"name": "#genel", "user": "Kanca", "minutes": 10})).await;
    let st = http.post(&url).json(&json!({"text": "susturuldum"})).send().await.unwrap().status();
    assert_eq!(st, 400);
    let r: Value = http.post(format!("{}/api/admin/invites", s.base)).bearer_auth(&owner.token).json(&json!({"uses": 1, "hours": 1})).send().await.unwrap().json().await.unwrap();
    assert!(r["code"].is_string());
    let n: i64 = s.app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM audit WHERE action = 'invite.create'", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 1);

    // Message text in the log: hidden from an auditor who cannot read that channel.
    let mut aud = s.user("Denetci").await;
    let aid = user_id(&s, "Denetci");
    {
        let c = s.app.db.lock().unwrap();
        c.execute("INSERT INTO roles (name, perms, position, created) VALUES ('denetci', ?1, 5, 0)", [magnupd::perms::AUDIT as i64]).unwrap();
        let rid = c.last_insert_rowid();
        magnupd::perms::set_user_role(&c, aid, rid, true).unwrap();
        magnupd::audit::log(&c, 1, "message.delete", Some("x"), json!({"target": "#yok-boyle", "text": "gizli"})).unwrap();
        magnupd::audit::log(&c, 1, "message.delete", Some("x"), json!({"target": "#genel", "text": "açık"})).unwrap();
    }
    aud.ok("channel.join", json!({"name": "#genel"})).await;
    let e = aud.ok("audit.list", json!({"action": "message.delete"})).await["entries"].clone();
    let texts: Vec<Value> = e.as_array().unwrap().iter().map(|x| x["data"]["text"].clone()).collect();
    assert_eq!(texts, vec![json!("açık"), Value::Null]);
}

/// Switching registration to closed drops pending sign-ups.
#[tokio::test]
async fn security_closing_registration_drops_pending_signups() {
    let s = start("open").await;
    let owner = s.user("Patron").await;
    let mut c = s.client().await;
    c.ok("auth.register", json!({"username": "Gec", "email": "gec@test.dev", "password": "parola123"})).await;
    let code = s.app.mailer().last_code("gec@test.dev").unwrap();
    let r = reqwest::Client::new()
        .post(format!("{}/api/admin/settings", s.base))
        .bearer_auth(&owner.token)
        .json(&json!({"name": "Test", "registration": "closed"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200, "{:?}", r.text().await);
    assert_eq!(c.err("auth.verify", json!({"username": "Gec", "code": code})).await, "forbidden");
    assert!(magnupd::db::user_by_name(&s.app.db.lock().unwrap(), "Gec").unwrap().is_none());
}

fn uid(s: &Server, name: &str) -> i64 {
    magnupd::db::user_by_name(&s.app.db.lock().unwrap(), name).unwrap().unwrap().id
}

/// An admin manages (token, scopes, delete) only bots ranked below them; unsuspending
/// follows the same rank rule as suspending.
#[tokio::test]
async fn panel_bot_and_unsuspend_rank_rules() {
    let s = start("open").await;
    let owner = s.user("Ayse").await;
    let cem = s.user("Cem").await;
    let _dora = s.user("Dora").await;
    let (cem_id, dora_id) = (uid(&s, "Cem"), uid(&s, "Dora"));
    give(&s.app, cem_id, "admin");
    give(&s.app, dora_id, "admin");
    let http = reqwest::Client::new();
    let r: Value = http.post(format!("{}/api/admin/bots", s.base)).bearer_auth(&owner.token).json(&json!({"username": "ust-bot"})).send().await.unwrap().json().await.unwrap();
    assert!(r["token"].is_string());
    let bot = uid(&s, "ust-bot");
    give(&s.app, bot, "admin");
    for (m, path, body) in [("post", format!("/api/admin/bots/{bot}/token"), json!({})), ("post", format!("/api/admin/bots/{bot}/scopes"), json!({"scopes": []})), ("delete", format!("/api/admin/bots/{bot}"), json!({}))] {
        let url = format!("{}{path}", s.base);
        let req = if m == "post" { http.post(url).json(&body) } else { http.delete(url) };
        assert_eq!(req.bearer_auth(&cem.token).send().await.unwrap().status(), 403, "{path}");
    }
    // The owner can; a bot below the admin is fine for the admin.
    let r = http.post(format!("{}/api/admin/bots/{bot}/token", s.base)).bearer_auth(&owner.token).send().await.unwrap();
    assert_eq!(r.status(), 200);
    let r: Value = http.post(format!("{}/api/admin/bots", s.base)).bearer_auth(&cem.token).json(&json!({"username": "alt-bot"})).send().await.unwrap().json().await.unwrap();
    assert!(r["token"].is_string());
    let low = uid(&s, "alt-bot");
    assert_eq!(http.post(format!("{}/api/admin/bots/{low}/token", s.base)).bearer_auth(&cem.token).send().await.unwrap().status(), 200);
    assert_eq!(http.delete(format!("{}/api/admin/bots/{low}", s.base)).bearer_auth(&cem.token).send().await.unwrap().status(), 200);

    // The owner suspends an admin; another admin cannot lift it (alone or in bulk).
    let r = http.post(format!("{}/api/admin/users/{dora_id}/suspend", s.base)).bearer_auth(&owner.token).json(&json!({"reason": "x"})).send().await.unwrap();
    assert_eq!(r.status(), 200);
    let r = http.post(format!("{}/api/admin/users/{dora_id}/unsuspend", s.base)).bearer_auth(&cem.token).json(&json!({})).send().await.unwrap();
    assert_eq!(r.status(), 403);
    let r: Value = http.post(format!("{}/api/admin/users/bulk", s.base)).bearer_auth(&cem.token).json(&json!({"action": "unsuspend", "ids": [dora_id]})).send().await.unwrap().json().await.unwrap();
    assert_eq!(r["done"], 0, "{r}");
    let still: Option<i64> = s.app.db.lock().unwrap().query_row("SELECT suspended_at FROM users WHERE id = ?1", [dora_id], |r| r.get(0)).unwrap();
    assert!(still.is_some());
    let r = http.post(format!("{}/api/admin/users/{dora_id}/unsuspend", s.base)).bearer_auth(&owner.token).json(&json!({})).send().await.unwrap();
    assert_eq!(r.status(), 200);
}

/// Backup settings are the owner's; "back up now" never rotates older backups out, and an
/// admin may make only a limited number of backups by hand.
#[tokio::test]
async fn panel_backups_owner_controls_deletion() {
    let s = start("open").await;
    let owner = s.user("Ayse").await;
    let cem = s.user("Cem").await;
    give(&s.app, uid(&s, "Cem"), "admin");
    let http = reqwest::Client::new();
    let r = http.post(format!("{}/api/admin/backups/settings", s.base)).bearer_auth(&cem.token).json(&json!({"keep": 1, "every_hours": 0})).send().await.unwrap();
    assert_eq!(r.status(), 403);
    let r = http.post(format!("{}/api/admin/backups/settings", s.base)).bearer_auth(&owner.token).json(&json!({"keep": 1, "every_hours": 6})).send().await.unwrap();
    assert_eq!(r.status(), 200);
    magnupd::admin::auto_backup(&s.app);
    let list = |token: String| {
        let (http, url) = (http.clone(), format!("{}/api/admin/backups", s.base));
        async move { http.get(url).bearer_auth(token).send().await.unwrap().json::<Value>().await.unwrap()["backups"].as_array().unwrap().clone() }
    };
    let first = list(owner.token.clone()).await;
    assert_eq!(first.len(), 1);
    assert_eq!(first[0]["manual"], false);
    let auto_name = first[0]["name"].as_str().unwrap().to_string();
    for i in 0..11 {
        let r = http.post(format!("{}/api/admin/backups", s.base)).bearer_auth(&cem.token).send().await.unwrap();
        assert_eq!(r.status(), if i < 10 { 200 } else { 403 }, "backup {i}");
    }
    let l = list(owner.token.clone()).await;
    assert_eq!(l.len(), 11);
    assert!(l.iter().any(|b| b["name"] == auto_name.as_str()), "the automatic backup stays");
    // The owner's "back up now" replaces the oldest manual one only.
    let r = http.post(format!("{}/api/admin/backups", s.base)).bearer_auth(&owner.token).send().await.unwrap();
    assert_eq!(r.status(), 200);
    let l = list(owner.token.clone()).await;
    assert_eq!(l.len(), 11);
    assert!(l.iter().any(|b| b["name"] == auto_name.as_str()));
}

/// Many "back up now" at once still stop at the limit of backups made by hand (TUR-24).
#[tokio::test]
async fn panel_backups_manual_limit_holds_under_concurrency() {
    let s = start("open").await;
    let _owner = s.user("Ayse").await;
    let cem = s.user("Cem").await;
    give(&s.app, uid(&s, "Cem"), "admin");
    let http = reqwest::Client::new();
    let mut tasks = Vec::new();
    for _ in 0..16 {
        let (http, url, token) = (http.clone(), format!("{}/api/admin/backups", s.base), cem.token.clone());
        tasks.push(tokio::spawn(async move { http.post(url).bearer_auth(token).send().await.unwrap().status().as_u16() }));
    }
    let mut ok = 0;
    for t in tasks {
        match t.await.unwrap() {
            200 => ok += 1,
            403 => {}
            other => panic!("status {other}"),
        }
    }
    assert_eq!(ok, 10);
    let manual = std::fs::read_dir(s._dir.path().join("backups")).unwrap().filter_map(|e| e.ok()).filter(|e| e.file_name().to_string_lossy().contains("-manual")).count();
    assert_eq!(manual, 10);
}

/// The panel's file list gives admins no link to files in private messages (or not sent
/// yet); the owner still gets them.
#[tokio::test]
async fn panel_uploads_hide_private_files_from_admins() {
    let s = start("open").await;
    let owner = s.user("Ayse").await;
    let cem = s.user("Cem").await;
    let _ece = s.user("Ece").await;
    give(&s.app, uid(&s, "Cem"), "admin");
    let http = reqwest::Client::new();
    let up = |name: &'static str| {
        let (http, url, token) = (http.clone(), format!("{}/api/upload", s.base), owner.token.clone());
        async move {
            let r: Value = http.post(url).bearer_auth(token).header("content-type", "text/plain").header("x-filename", name).body("x").send().await.unwrap().json().await.unwrap();
            r["attachment"]["id"].as_str().unwrap().to_string()
        }
    };
    let (dm, pubf, _unsent) = (up("gizli.txt").await, up("acik.txt").await, up("bekleyen.txt").await);
    let mut owner = owner;
    owner.ok("msg.send", json!({"target": "@Ece", "text": "", "attachments": [dm]})).await;
    owner.ok("msg.send", json!({"target": "#genel", "text": "", "attachments": [pubf]})).await;
    let as_admin: Value = http.get(format!("{}/api/admin/uploads?sort=new", s.base)).bearer_auth(&cem.token).send().await.unwrap().json().await.unwrap();
    let txt = as_admin.to_string();
    assert!(!txt.contains(&dm), "{txt}");
    let rows = as_admin["uploads"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    for r in rows {
        let open = r["name"] == "acik.txt";
        assert_eq!(r["hidden"], !open, "{r}");
        assert_eq!(r["url"].is_string(), open, "{r}");
    }
    let as_owner: Value = http.get(format!("{}/api/admin/uploads?sort=new", s.base)).bearer_auth(&owner.token).send().await.unwrap().json().await.unwrap();
    assert!(as_owner.to_string().contains(&dm));
}

/// A channel mute outlives leaving and joining again; unban follows the rank rule like ban.
#[tokio::test]
async fn channel_mute_survives_rejoin_and_unban_needs_rank() {
    let s = start("open").await;
    let mut ayse = s.user("Ayse").await;
    let mut cem = s.user("Cem").await;
    let mut dila = s.user("Dila").await;
    give(&s.app, uid(&s, "Cem"), "moderator");
    ayse.ok("channel.join", json!({"name": "#oda"})).await;
    cem.ok("channel.join", json!({"name": "#oda"})).await;
    dila.ok("channel.join", json!({"name": "#oda"})).await;
    cem.ok("channel.mute", json!({"name": "#oda", "user": "Dila", "minutes": 60})).await;
    assert_eq!(dila.err("msg.send", json!({"target": "#oda", "text": "x"})).await, "muted");
    dila.ok("channel.part", json!({"name": "#oda"})).await;
    dila.ok("channel.join", json!({"name": "#oda"})).await;
    assert_eq!(dila.err("msg.send", json!({"target": "#oda", "text": "x"})).await, "muted");
    cem.ok("channel.mute", json!({"name": "#oda", "user": "Dila", "minutes": 0})).await;
    dila.ok("msg.send", json!({"target": "#oda", "text": "serbest"})).await;

    // Banned by the owner, the moderator cannot lift it himself; he can for those below him.
    ayse.ok("channel.ban", json!({"name": "#oda", "user": "Cem"})).await;
    assert_eq!(cem.err("channel.unban", json!({"name": "#oda", "user": "Cem"})).await, "forbidden");
    assert_eq!(cem.err("channel.join", json!({"name": "#oda"})).await, "banned");
    ayse.ok("channel.ban", json!({"name": "#oda", "user": "Dila"})).await;
    cem.ok("channel.unban", json!({"name": "#oda", "user": "Dila"})).await;
}

/// Roles and overrides stay within one's rank and permissions; moving a channel into a
/// category re-checks who may see it; a deleted interest role is no longer offered.
#[tokio::test]
async fn role_and_override_rank_rules() {
    const VIEW: u64 = 1;
    const MANAGE_ROLES: u64 = 1 << 13;
    const AUDIT: u64 = 1 << 20;
    let s = start("open").await;
    let mut ayse = s.user("Ayse").await;
    let mut cem = s.user("Cem").await;
    let mut dila = s.user("Dila").await;
    let rolcu = ayse.ok("role.create", json!({"name": "Rolcü", "perms": MANAGE_ROLES})).await["role"]["id"].as_i64().unwrap();
    let denetci = ayse.ok("role.create", json!({"name": "Denetçi", "perms": AUDIT})).await["role"]["id"].as_i64().unwrap();
    let renk = ayse.ok("role.create", json!({"name": "Renk"})).await["role"]["id"].as_i64().unwrap();
    ayse.ok("role.assign", json!({"role": rolcu, "user": "Cem"})).await;
    // Cem cannot give himself (or Dila) a role carrying a permission he lacks.
    assert_eq!(cem.err("role.assign", json!({"role": denetci, "user": "Cem"})).await, "forbidden");
    assert_eq!(cem.err("role.assign", json!({"role": denetci, "user": "Dila"})).await, "forbidden");
    cem.ok("role.assign", json!({"role": renk, "user": "Dila"})).await;

    // Dila's own channel: she cannot shut out someone ranked above her, nor a role above
    // her; @herkes (a private channel) is fine.
    let modr = magnupd::perms::role_by_builtin(&s.app.db.lock().unwrap(), "moderator").unwrap().unwrap().id;
    give(&s.app, uid(&s, "Cem"), "moderator");
    dila.ok("channel.join", json!({"name": "#dila"})).await;
    cem.ok("channel.join", json!({"name": "#dila"})).await;
    let cem_id = uid(&s, "Cem");
    assert_eq!(dila.err("channel.perms.set", json!({"name": "#dila", "kind": "user", "target": cem_id, "deny": VIEW})).await, "forbidden");
    assert_eq!(dila.err("channel.perms.set", json!({"name": "#dila", "kind": "role", "target": modr, "deny": VIEW})).await, "forbidden");
    dila.ok("channel.perms.set", json!({"name": "#dila", "kind": "user", "target": cem_id, "allow": VIEW})).await;
    dila.ok("channel.perms.set", json!({"name": "#dila", "kind": "role", "target": 1, "deny": VIEW})).await;
    // Taking back an allow is taking away too.
    assert_eq!(dila.err("channel.perms.set", json!({"name": "#dila", "kind": "user", "target": cem_id})).await, "forbidden");

    // A channel moved into a hidden category loses the members who cannot see it.
    let cat = ayse.ok("category.create", json!({"name": "Gizli"})).await["id"].as_i64().unwrap();
    ayse.ok("category.perms.set", json!({"id": cat, "kind": "role", "target": 1, "deny": VIEW})).await;
    ayse.ok("channel.join", json!({"name": "#tasinan"})).await;
    dila.ok("channel.join", json!({"name": "#tasinan"})).await;
    ayse.ok("channel.update", json!({"name": "#tasinan", "category": cat})).await;
    assert_eq!(dila.event_where("channel.left", |d| d["name"] == "#tasinan").await["reason"], "access");
    assert_eq!(dila.err("msg.history", json!({"target": "#tasinan"})).await, "not_member");

    // A deleted interest role leaves the welcome list; a new role never inherits a place there.
    {
        let c = s.app.db.lock().unwrap();
        let mut cm = magnupd::community::load(&c);
        cm.welcome.roles = vec![magnupd::community::InterestRole { role: renk, ..Default::default() }];
        magnupd::community::save(&c, &cm).unwrap();
    }
    ayse.ok("role.delete", json!({"role": renk})).await;
    assert!(magnupd::community::load(&s.app.db.lock().unwrap()).welcome.roles.is_empty());
    {
        let c = s.app.db.lock().unwrap();
        let next: i64 = c.query_row("SELECT MAX(id) + 1 FROM roles", [], |r| r.get(0)).unwrap();
        let mut cm = magnupd::community::load(&c);
        cm.welcome.roles = vec![magnupd::community::InterestRole { role: next, ..Default::default() }];
        magnupd::community::save(&c, &cm).unwrap();
    }
    ayse.ok("role.create", json!({"name": "Yeni"})).await;
    assert!(magnupd::community::load(&s.app.db.lock().unwrap()).welcome.roles.is_empty());
}

/// A tournament prize cannot carry permissions its creator lacks or moderation rights, is
/// not given if the creator lost the right before the end, and announcements go only to
/// channels the creator may write in.
#[tokio::test]
async fn tournament_prize_and_channel_rules() {
    const INVITE: u64 = 1 << 19;
    const BAN: u64 = 1 << 11;
    let s = start("open").await;
    let mut ayse = s.user("Ayse").await;
    let mut cem = s.user("Cem").await;
    let mut dila = s.user("Dila").await;
    let tick = || magnupd::api::games_api::tick(&s.app);
    give(&s.app, uid(&s, "Cem"), "moderator");
    let davet = ayse.ok("role.create", json!({"name": "Davetçi", "perms": INVITE})).await["role"]["id"].as_i64().unwrap();
    let yasak = ayse.ok("role.create", json!({"name": "Yasakçı", "perms": BAN})).await["role"]["id"].as_i64().unwrap();
    let sade = ayse.ok("role.create", json!({"name": "Şampiyon"})).await["role"]["id"].as_i64().unwrap();
    let t = |prize: i64| json!({"name": "Kupa", "kind": "xox", "format": "swiss", "rounds": 1, "forfeit": 60, "prize_role": prize});
    assert_eq!(cem.err("tourney.create", t(davet)).await, "forbidden");
    assert_eq!(cem.err("tourney.create", t(yasak)).await, "bad_request");
    // Not into a private channel Cem cannot see (same answer as a missing one).
    ayse.ok("channel.join", json!({"name": "#yonetim"})).await;
    ayse.ok("channel.update", json!({"name": "#yonetim", "private": true})).await;
    let mut tc = t(sade);
    tc["channel"] = json!("#yonetim");
    assert_eq!(cem.err("tourney.create", tc).await, "bad_request");

    let sid = cem.ok("tourney.create", t(sade)).await["tournament"]["id"].as_i64().unwrap();
    cem.ok("tourney.join", json!({"id": sid})).await;
    dila.ok("tourney.join", json!({"id": sid})).await;
    let st = cem.ok("tourney.start", json!({"id": sid})).await["tournament"].clone();
    let table = st["my_table"]["id"].as_i64().unwrap();
    cem.ok("game.join", json!({"id": table})).await;
    // Demoted before the end: he still wins, but the prize is not given.
    let modr = magnupd::perms::role_by_builtin(&s.app.db.lock().unwrap(), "moderator").unwrap().unwrap().id;
    ayse.ok("role.assign", json!({"role": modr, "user": "Cem", "on": false})).await;
    s.app.games.map.lock().unwrap().get_mut(&table).unwrap().tourney.as_mut().unwrap().deadline = 0;
    tick();
    tick();
    let st = ayse.ok("tourney.get", json!({"id": sid})).await["tournament"].clone();
    assert_eq!((st["status"].as_str(), st["winner"].as_str()), (Some("done"), Some("Cem")));
    let cem_id = uid(&s, "Cem");
    let has: i64 = s.app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM user_roles WHERE user_id = ?1 AND role_id = ?2", [cem_id, sade], |r| r.get(0)).unwrap();
    assert_eq!(has, 0);
}

/// Scoped bot tokens: methods no scope names are closed, reminders need `messages.read`,
/// and the panel never opens with a bot token.
#[tokio::test]
async fn bot_scopes_fail_closed_and_panel_refuses_bots() {
    let s = start("open").await;
    let mut ayse = s.user("Ayse").await;
    let (mut bot, token) = make_bot(&s, &ayse, "kapsamli", &["#genel"]).await;
    let bot_id = uid(&s, "kapsamli");
    let mid = ayse.ok("msg.send", json!({"target": "#genel", "text": "gizli plan"})).await["message"]["id"].as_i64().unwrap();
    // Default scopes: harmless looking around works, unnamed methods do not.
    bot.ok("channel.list", json!({})).await;
    assert_eq!(bot.err("invite.create", json!({})).await, "forbidden");
    bot.ok("msg.remind", json!({"id": mid, "at": magnupd::util::now_ms() + 3_600_000})).await;
    let http = reqwest::Client::new();
    let r = http.post(format!("{}/api/admin/bots/{bot_id}/scopes", s.base)).bearer_auth(&ayse.token).json(&json!({"scopes": ["messages.send"]})).send().await.unwrap();
    assert_eq!(r.status(), 200);
    assert_eq!(bot.err("msg.remind", json!({"id": mid, "at": magnupd::util::now_ms() + 3_600_000})).await, "forbidden");
    assert_eq!(bot.err("msg.reminders", json!({})).await, "forbidden");
    // Even with Yönetici, a bot token does not open the panel.
    give(&s.app, bot_id, "admin");
    let r = http.get(format!("{}/api/admin/users", s.base)).bearer_auth(&token).send().await.unwrap();
    assert_eq!(r.status(), 403);
}

/// Owner-only settings (notification gateway, audit log retention); "add everyone" needs
/// channel management; a muted member cannot make a bot post for them.
#[tokio::test]
async fn owner_only_settings_add_everyone_and_bot_commands() {
    let s = start("open").await;
    let mut ayse = s.user("Ayse").await;
    let mut cem = s.user("Cem").await;
    let mut dila = s.user("Dila").await;
    give(&s.app, uid(&s, "Cem"), "admin");
    let http = reqwest::Client::new();
    let r = http.post(format!("{}/api/admin/audit/settings", s.base)).bearer_auth(&cem.token).json(&json!({"days": 7})).send().await.unwrap();
    assert_eq!(r.status(), 403);
    let r = http.post(format!("{}/api/admin/audit/settings", s.base)).bearer_auth(&ayse.token).json(&json!({"days": 30})).send().await.unwrap();
    assert_eq!(r.status(), 200);
    let r = http.post(format!("{}/api/admin/settings", s.base)).bearer_auth(&cem.token).json(&json!({"name": "Test", "registration": "open", "push_gateway": "https://kotu.example"})).send().await.unwrap();
    assert_eq!(r.status(), 403);
    assert_ne!(s.app.settings().push_gateway, "https://kotu.example");

    // A member's "add everyone" is ignored (since 4.2 a public channel reaches everyone
    // online anyway, and the others when they log in); an admin's works.
    dila.ok("channel.join", json!({"name": "#herkes-gelsin", "add_everyone": true, "private": true})).await;
    let ch = magnupd::db::channel_by_name(&s.app.db.lock().unwrap(), "#herkes-gelsin").unwrap().unwrap().id;
    assert_eq!(magnupd::db::member_count(&s.app.db.lock().unwrap(), ch).unwrap(), 1);
    cem.ok("channel.join", json!({"name": "#duyuru-odasi", "add_everyone": true})).await;
    let ch = magnupd::db::channel_by_name(&s.app.db.lock().unwrap(), "#duyuru-odasi").unwrap().unwrap().id;
    assert_eq!(magnupd::db::member_count(&s.app.db.lock().unwrap(), ch).unwrap(), 3);

    let (mut bot, _) = make_bot(&s, &ayse, "yanki", &["#genel"]).await;
    bot.ok("command.register", json!({"commands": [{"name": "yanki", "description": "Yankı"}]})).await;
    dila.event("commands.changed").await;
    ayse.ok("channel.mute", json!({"name": "#genel", "user": "Dila", "minutes": 30})).await;
    assert_eq!(dila.err("command.run", json!({"channel": "#genel", "name": "yanki"})).await, "forbidden");
    ayse.ok("channel.mute", json!({"name": "#genel", "user": "Dila", "minutes": 0})).await;
    dila.ok("command.run", json!({"channel": "#genel", "name": "yanki"})).await;
}

/// Automod alerts reach only moderators who can see the channel.
#[tokio::test]
async fn automod_alerts_respect_channel_access() {
    let s = start("open").await;
    let mut owner = s.user("Deniz").await;
    let mut cem = s.user("Cem").await;
    let mut kerem = s.user("Kerem").await;
    give(&s.app, uid(&s, "Cem"), "moderator");
    let (_, v) = community_panel(&s, &owner.token, "GET", "/api/admin/automod", json!({})).await;
    let mut a = v["automod"].clone();
    a["enabled"] = json!(true);
    a["profanity"]["enabled"] = json!(true);
    a["profanity"]["words"] = json!(["muz*"]);
    a["profanity"]["actions"]["notify"] = json!(true);
    a["profanity"]["actions"]["mute_minutes"] = json!(0);
    let (st, _) = community_panel(&s, &owner.token, "POST", "/api/admin/automod", json!({"automod": a})).await;
    assert_eq!(st, 200);
    assert_eq!(kerem.err("msg.send", json!({"target": "#genel", "text": "muzlar"})).await, "automod");
    assert_eq!(cem.event("automod.alert").await["channel"], "#genel");
    owner.event("automod.alert").await;
    owner.ok("channel.join", json!({"name": "#kerem-ozel"})).await;
    owner.ok("channel.update", json!({"name": "#kerem-ozel", "private": true})).await;
    owner.ok("channel.perms.set", json!({"name": "#kerem-ozel", "kind": "user", "target": uid(&s, "Kerem"), "allow": 1})).await;
    kerem.event_where("channel.joined", |d| d["state"]["channel"]["name"] == "#kerem-ozel").await;
    assert_eq!(kerem.err("msg.send", json!({"target": "#kerem-ozel", "text": "muzlar"})).await, "automod");
    assert_eq!(owner.event("automod.alert").await["channel"], "#kerem-ozel");
    cem.no_event("automod.alert").await;
}

/// Telsiz: after a long turn the same person waits a moment so others can take the floor;
/// deleting an account without its messages drops its encryption keys and history backup.
#[tokio::test]
async fn telsiz_turns_and_deleted_account_keys() {
    let s = start("open").await;
    let mut deniz = s.user("Deniz").await;
    let mut ece = s.user("Ece").await;
    deniz.ok("channel.join", json!({"name": "#telsiz", "kind": "ptt"})).await;
    ece.ok("channel.join", json!({"name": "#telsiz"})).await;
    ece.ok("ptt.talk", json!({"target": "#telsiz"})).await;
    let ch = magnupd::db::channel_by_name(&s.app.db.lock().unwrap(), "#telsiz").unwrap().unwrap().id;
    s.app.ptt.map.lock().unwrap().get_mut(&ch).unwrap().since -= 40_000;
    ece.ok("ptt.release", json!({"target": "#telsiz"})).await;
    assert_eq!(ece.err("ptt.talk", json!({"target": "#telsiz"})).await, "conflict");
    deniz.ok("ptt.talk", json!({"target": "#telsiz"})).await;
    deniz.ok("ptt.release", json!({"target": "#telsiz"})).await;
    // Short turns: no wait.
    deniz.ok("ptt.talk", json!({"target": "#telsiz"})).await;

    let ece_id = uid(&s, "Ece");
    {
        let c = s.app.db.lock().unwrap();
        c.execute("UPDATE users SET e2ee_key = 'k', e2ee_backup = 'b', e2ee_sign = 's' WHERE id = ?1", [ece_id]).unwrap();
        c.execute("INSERT INTO e2ee_history (user_id, id, data, size, created) VALUES (?1, 'x', 'veri', 4, 0)", [ece_id]).unwrap();
    }
    magnupd::api::account::delete_account(&s.app, ece_id, false).unwrap();
    let c = s.app.db.lock().unwrap();
    let keys: (Option<String>, Option<String>, Option<String>) = c.query_row("SELECT e2ee_key, e2ee_backup, e2ee_sign FROM users WHERE id = ?1", [ece_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap();
    assert_eq!(keys, (None, None, None));
    let n: i64 = c.query_row("SELECT COUNT(*) FROM e2ee_history WHERE user_id = ?1", [ece_id], |r| r.get(0)).unwrap();
    assert_eq!(n, 0);
}

// ---- Group E security fixes (4.1)

/// A server without a domain is not a development server: UnifiedPush targets inside the
/// network are refused, and the same phone address registered by another account does not
/// remove this account's registration.
#[tokio::test]
async fn push_targets_need_public_addresses_and_stay_per_user() {
    let s = start("invite").await;
    let mut ece = s.user("Ece").await;
    for t in ["http://127.0.0.1:9000/x", "https://10.0.0.5:8443/x", "https://localhost/x", "https://[fd00::1]/x"] {
        assert_eq!(ece.err("push.register", json!({"kind": "unifiedpush", "target": t})).await, "bad_request", "{t}");
    }
    ece.ok("push.register", json!({"kind": "unifiedpush", "target": "https://push.example/shared"})).await;
    let mut cem = s.user("Cem").await;
    cem.ok("push.register", json!({"kind": "unifiedpush", "target": "https://push.example/shared"})).await;
    let n: i64 = s.app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM push_devices WHERE target = 'https://push.example/shared'", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 2);
}

/// Directory registration: a second token for a host does not cancel the first, a token is
/// good for one try, a ban covers the name with its default port, and reports have a cap
/// per server.
#[tokio::test]
async fn directory_tokens_bans_and_report_caps() {
    let d = community_start(|c| {
        c.directory.enabled = true;
        c.directory.allow_http = true;
    })
    .await;
    let http = reqwest::Client::new();
    let challenge = |host: &str| http.post(format!("{}/api/directory/challenge", d.base)).header("x-forwarded-for", "198.51.100.20").json(&json!({"host": host})).send();
    let announce = |host: &str, token: &str| http.post(format!("{}/api/directory/announce", d.base)).json(&json!({"host": host, "token": token})).send();
    let t1: Value = challenge("127.0.0.1:1").await.unwrap().json().await.unwrap();
    let t2: Value = challenge("127.0.0.1:1").await.unwrap().json().await.unwrap();
    let (t1, t2) = (t1["token"].as_str().unwrap().to_string(), t2["token"].as_str().unwrap().to_string());
    // The first token still works (the host is unreachable, so the try fails after it).
    assert_eq!(announce("127.0.0.1:1", &t1).await.unwrap().status(), 502);
    // Used up.
    assert_eq!(announce("127.0.0.1:1", &t1).await.unwrap().status(), 403);
    assert_eq!(announce("127.0.0.1:1", &t2).await.unwrap().status(), 502);
    // A banned name stays banned with ":443" or another port.
    {
        let c = d.app.db.lock().unwrap();
        c.execute("INSERT INTO directory_servers (host, key, name, first_seen, last_seen, banned) VALUES ('kotu.example', 'k', 'x', 0, 0, 1)", []).unwrap();
    }
    for h in ["kotu.example:443", "kotu.example:8443"] {
        let t: Value = challenge(h).await.unwrap().json().await.unwrap();
        let r: Value = announce(h, t["token"].as_str().unwrap()).await.unwrap().json().await.unwrap();
        assert_eq!(r["code"], "banned", "{h}");
    }
    // Reports about one server: a cap per hour from everyone.
    {
        let c = d.app.db.lock().unwrap();
        c.execute("INSERT INTO directory_servers (host, key, name, first_seen, last_seen) VALUES ('iyi.example', 'k', 'x', 0, 0)", []).unwrap();
    }
    let mut last = 0;
    for i in 0..51 {
        last = http
            .post(format!("{}/api/directory/report", d.base))
            .header("x-forwarded-for", format!("2001:db8:{i:x}::1"))
            .body(json!({"host": "iyi.example", "reason": "spam"}).to_string())
            .send()
            .await
            .unwrap()
            .status()
            .as_u16();
    }
    assert_eq!(last, 429);
}

/// Ready-made bots: /unwarn follows the rules of /warn, and /stats names no private channel
/// or anyone whose messages are only there.
#[tokio::test]
async fn store_bots_unwarn_rank_and_public_stats() {
    let s = community_start(|_| {}).await;
    let mut deniz = s.user("Deniz").await;
    let mut kerem = s.user("Kerem").await;
    let mut ece = s.user("Ece").await;
    let kerem_id = magnupd::db::user_by_name(&s.app.db.lock().unwrap(), "Kerem").unwrap().unwrap().id;
    give(&s.app, kerem_id, "moderator");
    let tok = deniz.token.clone();
    for slug in ["uyari", "istatistik"] {
        let (st, v) = community_panel(&s, &tok, "POST", &format!("/api/admin/store/{slug}"), json!({"enabled": true})).await;
        assert_eq!(st, 200, "{v}");
    }
    for c in [&mut deniz, &mut kerem, &mut ece] {
        c.ok("channel.join", json!({"name": "#genel"})).await;
    }
    // The refusals come back as the bot's private answer.
    kerem.ok("command.run", json!({"channel": "#genel", "name": "unwarn", "text": "@Deniz"})).await;
    let e = kerem.event("message.ephemeral").await;
    assert!(e["message"]["text"].as_str().unwrap().contains("rütbe"), "{e}");
    kerem.ok("command.run", json!({"channel": "#genel", "name": "unwarn", "text": "@Kerem"})).await;
    let e = kerem.event("message.ephemeral").await;
    assert!(e["message"]["text"].as_str().unwrap().contains("Kendini"), "{e}");
    deniz.ok("channel.join", json!({"name": "#gizlioda", "private": true})).await;
    for i in 0..3 {
        deniz.ok("msg.send", json!({"target": "#gizlioda", "text": format!("gizli {i}")})).await;
    }
    ece.ok("msg.send", json!({"target": "#genel", "text": "merhaba"})).await;
    ece.ok("command.run", json!({"channel": "#genel", "name": "stats"})).await;
    let m = ece.event_where("message.new", |d| d["message"]["extra"]["embeds"].is_array()).await;
    let shown = m["message"]["extra"]["embeds"].to_string();
    assert!(shown.contains("genel"), "{shown}");
    assert!(!shown.contains("gizli") && !shown.contains("Deniz"), "{shown}");
}

/// Connections that have not logged in are limited per address; one that logs in no
/// longer counts. A web page's game ticket is reused for the same table.
#[tokio::test]
async fn pre_login_connections_and_game_tickets_are_capped() {
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    let s = start("open").await;
    let mut open = Vec::new();
    let connect = |ip: &str| {
        let mut req = (s.base.replace("http://", "ws://") + "/ws").into_client_request().unwrap();
        req.headers_mut().insert("x-forwarded-for", ip.parse().unwrap());
        tokio_tungstenite::connect_async(req)
    };
    for _ in 0..32 {
        open.push(connect("2001:db8:77:1::1").await.unwrap());
    }
    assert!(connect("2001:db8:77:1::2").await.is_err(), "the same /64 is full");
    assert!(connect("2001:db8:77:2::1").await.is_ok(), "another /64 is not");
    open.clear();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(connect("2001:db8:77:1::3").await.is_ok(), "closed connections no longer count");

    let mut ayse = s.user("Ayse").await;
    let t = ayse.ok("game.create", json!({"kind": "xox"})).await["table"]["id"].as_i64().unwrap();
    let a = ayse.ok("game.ticket", json!({"id": t})).await;
    let b = ayse.ok("game.ticket", json!({"id": t})).await;
    assert_eq!(a["ticket"], b["ticket"]);
    assert_eq!(s.app.games.tickets.lock().unwrap().len(), 1);
}

/// Turning two-step login on and replacing the encryption key need the account password
/// (4.1); a request without it gets `password_required`, a wrong one `unauthorized`, and
/// wrong passwords count toward the per-account limit.
#[tokio::test]
async fn r1_password_for_two_step_and_key_replacement() {
    let s = start("invite").await;
    let mut a = s.user("Ayse").await;
    let secret = a.ok("account.2fa.setup", json!({})).await["secret"].as_str().unwrap().to_string();
    assert_eq!(a.err("account.2fa.enable", json!({"code": totp_now(&secret)})).await, "password_required");
    assert_eq!(a.err("account.2fa.enable", json!({"code": totp_now(&secret), "password": "yanlis-parola"})).await, "unauthorized");
    assert_eq!(a.ok("account.status", json!({})).await["two_factor"], false);
    a.ok("account.2fa.enable", json!({"code": totp_now(&secret), "password": "parola123"})).await;
    assert_eq!(a.ok("account.status", json!({})).await["two_factor"], true);

    let key = |c: char| format!("{}=", c.to_string().repeat(43));
    // First set-up and a passphrase change (same key) need no password.
    a.ok("e2ee.setup", json!({"key": key('A'), "backup": "{}", "sign": key('S')})).await;
    a.ok("e2ee.setup", json!({"key": key('A'), "backup": r#"{"v":1}"#, "sign": key('S')})).await;
    assert_eq!(a.err("e2ee.setup", json!({"key": key('B'), "backup": "{}", "sign": key('T'), "replace": true})).await, "password_required");
    assert_eq!(
        a.err("e2ee.setup", json!({"key": key('B'), "backup": "{}", "sign": key('T'), "replace": true, "password": "yanlis"})).await,
        "unauthorized"
    );
    // A signing-key change alone is a replacement too.
    assert_eq!(a.err("e2ee.setup", json!({"key": key('A'), "backup": "{}", "sign": key('T'), "replace": true})).await, "password_required");
    let k: String = s.app.db.lock().unwrap().query_row("SELECT e2ee_key FROM users WHERE username = 'Ayse'", [], |r| r.get(0)).unwrap();
    assert_eq!(k, key('A'), "nothing changed without the password");
    a.ok("e2ee.setup", json!({"key": key('B'), "backup": "{}", "sign": key('T'), "replace": true, "password": "parola123"})).await;
    // Wrong passwords are limited per account (a stolen session cannot guess on).
    let mut last = String::new();
    for _ in 0..12 {
        last = a.err("e2ee.setup", json!({"key": key('C'), "backup": "{}", "sign": key('U'), "replace": true, "password": "yanlis"})).await;
        if last == "rate_limited" {
            break;
        }
    }
    assert_eq!(last, "rate_limited");
    assert_eq!(
        a.err("e2ee.setup", json!({"key": key('C'), "backup": "{}", "sign": key('U'), "replace": true, "password": "parola123"})).await,
        "rate_limited"
    );
}

/// 4.1: a replaced or removed avatar's file goes when no account uses it; the hourly sweep
/// removes avatar files nobody names and IRC pictures not uploaded again for
/// `irc_avatar_days`.
#[tokio::test]
async fn r1_old_avatars_and_irc_pictures_go() {
    let s = start("invite").await;
    let a = s.user("Ayse").await;
    let b = s.user("Burak").await;
    let http = reqwest::Client::new();
    let png = |rgb: [u8; 3]| {
        let mut out = Vec::new();
        image::RgbImage::from_pixel(40, 30, image::Rgb(rgb)).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png).unwrap();
        out
    };
    let upload = |token: String, body: Vec<u8>| {
        let http = http.clone();
        let base = s.base.clone();
        async move {
            let r: Value = http.post(format!("{base}/api/avatar")).bearer_auth(token).body(body).send().await.unwrap().json().await.unwrap();
            r["user"]["avatar"].as_str().map(|u| u.rsplit('/').next().unwrap().trim_end_matches(".png").to_string())
        }
    };
    let file = |h: &str| s.app.avatars_dir().join(format!("{h}.png"));
    let red = upload(a.token.clone(), png([200, 10, 10])).await.unwrap();
    assert!(file(&red).exists());
    // Burak takes the same picture; Ayşe changes hers: the file stays for Burak.
    assert_eq!(upload(b.token.clone(), png([200, 10, 10])).await.unwrap(), red);
    let blue = upload(a.token.clone(), png([10, 10, 200])).await.unwrap();
    assert!(file(&red).exists() && file(&blue).exists());
    // Burak removes his: nobody uses red any more.
    assert!(upload(b.token.clone(), Vec::new()).await.is_none());
    assert!(!file(&red).exists());
    // Ayşe changes again: blue goes.
    let green = upload(a.token.clone(), png([10, 200, 10])).await.unwrap();
    assert!(!file(&blue).exists() && file(&green).exists());

    // Sweep: an unnamed file an hour old goes, a fresh one and used ones stay.
    let old = std::time::SystemTime::now() - Duration::from_secs(2 * 3600);
    let stray = file(&"a".repeat(64));
    let fresh = file(&"b".repeat(64));
    std::fs::write(&stray, b"x").unwrap();
    std::fs::write(&fresh, b"x").unwrap();
    std::fs::File::options().append(true).open(&stray).unwrap().set_modified(old).unwrap();
    std::fs::File::options().append(true).open(file(&green)).unwrap().set_modified(old).unwrap();
    let irc = s.app.irc_avatars_dir();
    std::fs::create_dir_all(&irc).unwrap();
    let irc_old = irc.join(format!("{}.png", "c".repeat(32)));
    let irc_new = irc.join(format!("{}.png", "d".repeat(32)));
    std::fs::write(&irc_old, b"x").unwrap();
    std::fs::write(&irc_new, b"x").unwrap();
    let mut st = s.app.settings();
    assert_eq!(st.irc_avatar_days, 90);
    st.irc_avatar_days = 30;
    s.app.save_settings(st).unwrap();
    std::fs::File::options().append(true).open(&irc_old).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(31 * 86_400)).unwrap();
    std::fs::File::options().append(true).open(&irc_new).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(29 * 86_400)).unwrap();
    magnupd::http::sweep_pictures(&s.app);
    assert!(!stray.exists());
    assert!(fresh.exists(), "a file may be on its way to an account");
    assert!(file(&green).exists(), "in use");
    assert!(!irc_old.exists());
    assert!(irc_new.exists());
}

/// Directory sync to an address inside the server's own network is refused before any
/// request is made (unless a development switch allows private hosts).
#[tokio::test]
async fn r1_directory_sync_refuses_private_directory_addresses() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let hits = Arc::new(AtomicUsize::new(0));
    let h2 = hits.clone();
    let fake = axum::Router::new().fallback(move || {
        let h = h2.clone();
        async move {
            h.fetch_add(1, Ordering::SeqCst);
            "{}"
        }
    });
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(l, fake).await.unwrap() });
    let s = community_start(|c| c.public_url = "https://sohbet.example.org".into()).await;
    for url in [format!("http://127.0.0.1:{port}"), format!("http://localhost:{port}"), format!("http://[::ffff:127.0.0.1]:{port}")] {
        {
            let c = s.app.db.lock().unwrap();
            let mut st = magnupd::community::load(&c);
            st.discovery.enabled = true;
            st.discovery.directory_url = url.clone();
            magnupd::community::save(&c, &st).unwrap();
        }
        assert!(magnupd::community::directory::sync(&s.app).await.is_err(), "{url}");
    }
    assert_eq!(hits.load(Ordering::SeqCst), 0, "no request reached the private address");
}

/// Two exports asked at once: only one gets the day's slot.
#[tokio::test]
async fn r1_parallel_exports_take_one_slot() {
    let s = start("invite").await;
    let a = s.user("Ayse").await;
    let mut c1 = s.resume(&a.token).await;
    let mut c2 = s.resume(&a.token).await;
    let (r1, r2) = tokio::join!(c1.call("account.export", json!({})), c2.call("account.export", json!({})));
    let oks = [&r1, &r2].iter().filter(|r| r["ok"] == true).count();
    assert_eq!(oks, 1, "{r1} {r2}");
    let refused = if r1["ok"] == true { &r2 } else { &r1 };
    assert_eq!(refused["err"]["code"], "rate_limited");
}

// ---- 4.1: code mails go out in their own task and are tried again (docs/EPOSTA.md)

type Mails = Arc<std::sync::Mutex<Vec<String>>>;

/// A small SMTP server: refuses the first `greylist` recipients with 451 (as greylisting
/// servers do with a sender they have not seen), waits `greet_delay` before greeting (a slow
/// mail server), keeps every message it takes.
async fn smtp_sink(greylist: usize, greet_delay: Duration) -> (u16, Mails) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let mails: Mails = Arc::default();
    let refused = Arc::new(AtomicUsize::new(0));
    let kept = mails.clone();
    tokio::spawn(async move {
        loop {
            let Ok((sock, _)) = listener.accept().await else { return };
            let (kept, refused) = (kept.clone(), refused.clone());
            tokio::spawn(async move {
                tokio::time::sleep(greet_delay).await;
                let (r, mut w) = sock.into_split();
                let mut lines = BufReader::new(r).lines();
                let _ = w.write_all(b"220 sink ESMTP\r\n").await;
                let mut data: Option<String> = None;
                while let Ok(Some(line)) = lines.next_line().await {
                    if let Some(d) = data.as_mut() {
                        if line == "." {
                            kept.lock().unwrap().push(data.take().unwrap());
                            let _ = w.write_all(b"250 queued\r\n").await;
                        } else {
                            d.push_str(&line);
                            d.push('\n');
                        }
                        continue;
                    }
                    let up = line.to_ascii_uppercase();
                    let reply: &[u8] = if up.starts_with("RCPT") && refused.fetch_add(1, Ordering::SeqCst) < greylist {
                        b"451 4.7.1 Greylisted, try again later\r\n"
                    } else if up.starts_with("DATA") {
                        data = Some(String::new());
                        b"354 go on\r\n"
                    } else if up.starts_with("QUIT") {
                        let _ = w.write_all(b"221 bye\r\n").await;
                        break;
                    } else {
                        b"250 ok\r\n"
                    };
                    let _ = w.write_all(reply).await;
                }
            });
        }
    });
    (port, mails)
}

/// Points the server's mail at the sink (an outside SMTP service without encryption) and
/// shortens the waits between tries.
fn mail_to_sink(s: &Server, port: u16) {
    let mut st = s.app.settings();
    st.mail = magnupd::settings::MailSettings {
        mode: "smtp".into(),
        from_addr: "noreply@test.dev".into(),
        smtp: Some(magnupd::config::SmtpConfig {
            host: "127.0.0.1".into(),
            port,
            username: String::new(),
            password: String::new(),
            from: String::new(),
            security: "none".into(),
        }),
        ..Default::default()
    };
    s.app.save_settings(st).unwrap();
    s.app.mailer().set_retry_delays(vec![Duration::from_millis(300); 4]);
}

/// Waits until `n` mails to `to` have arrived; returns them.
async fn mails_to(mails: &Mails, to: &str, n: usize) -> Vec<String> {
    for _ in 0..200 {
        let got: Vec<String> = mails.lock().unwrap().iter().filter(|m| m.contains(&format!("To: {to}"))).cloned().collect();
        if got.len() >= n {
            return got;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("no mail to {to} (have {:?})", mails.lock().unwrap());
}

/// The verification mail of a new account arrives even when the app closes the connection
/// right after sending `auth.register` and the mail server is slow; a greylisting server
/// gets it on a later try, and the app hears that the first try was turned away.
#[tokio::test]
async fn register_mail_arrives_after_disconnect_and_greylisting() {
    let s = start("open").await;
    let (port, mails) = smtp_sink(0, Duration::from_millis(1500)).await;
    mail_to_sink(&s, port);
    let mut c = s.client().await;
    c.ws.send(Message::Text(json!({"id": 1, "m": "auth.register", "p": {"username": "Yeni", "email": "yeni@test.dev", "password": "parola123"}}).to_string().into())).await.unwrap();
    // Gone before the reply: the password hashing alone takes a moment.
    drop(c);
    let got = mails_to(&mails, "yeni@test.dev", 1).await;
    let code = s.app.mailer().last_code("yeni@test.dev").unwrap();
    assert!(got[0].contains(&code), "the mail carries the code: {}", got[0]);
    // The sink has the mail before the sender has read the final reply and set its status.
    let mut ok = None;
    for _ in 0..100 {
        ok = s.app.mailer().status.lock().unwrap().as_ref().map(|st| st.ok);
        if ok.is_some() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(ok, Some(true), "the mailer reports the delivery");

    // Greylisting: the first try is refused, the next one goes through.
    let (port, mails) = smtp_sink(1, Duration::ZERO).await;
    mail_to_sink(&s, port);
    let mut c = s.client().await;
    let r = c.ok("auth.register", json!({"username": "Gri", "email": "gri@test.dev", "password": "parola123"})).await;
    assert_eq!(r["pending"], true);
    assert_eq!(r["mail"], "retrying", "the app is told the mail is late: {r}");
    let got = mails_to(&mails, "gri@test.dev", 1).await;
    assert!(got[0].contains(&s.app.mailer().last_code("gri@test.dev").unwrap()));
    // The code from the mail opens the account.
    let code = s.app.mailer().last_code("gri@test.dev").unwrap();
    let r = c.ok("auth.verify", json!({"username": "Gri", "code": code, "device": "test"})).await;
    assert!(r["token"].is_string());
}

/// Code mails waiting to be tried again are capped per server (TUR-24): beyond the cap a
/// code mail gets one try only; when the waiting ones are done, retries come back.
#[tokio::test]
async fn code_mail_retries_are_capped() {
    let s = start("open").await;
    let (port, _mails) = smtp_sink(usize::MAX, Duration::ZERO).await;
    mail_to_sink(&s, port);
    s.app.set_mail_task_limit(1);
    let mut c = s.client().await;
    let r = c.ok("auth.register", json!({"username": "Bir", "email": "bir@test.dev", "password": "parola123"})).await;
    assert_eq!(r["mail"], "retrying", "{r}");
    let r = c.ok("auth.register", json!({"username": "Iki", "email": "iki@test.dev", "password": "parola123"})).await;
    assert_eq!(r["mail"], "failed", "no retries beyond the cap: {r}");
    // The first one gives up after its tries (4 × 300 ms); then there is room again.
    tokio::time::sleep(Duration::from_millis(2500)).await;
    let r = c.ok("auth.register", json!({"username": "Ucuncu", "email": "ucuncu@test.dev", "password": "parola123"})).await;
    assert_eq!(r["mail"], "retrying", "{r}");
}

/// `auth.resend` (the app's "send again", and what it sends after a login of an unchecked
/// account) mails a new code; a retry of a code that was replaced in the meantime is
/// dropped, and a mail server that refuses for good is not asked again.
#[tokio::test]
async fn resend_and_reset_mails_arrive() {
    let s = start("open").await;
    let owner = s.user("Sahip").await;
    // A code replaced before its retry is not mailed again.
    let (port, grey) = smtp_sink(1, Duration::ZERO).await;
    mail_to_sink(&s, port);
    let mut c = s.client().await;
    let r = c.ok("auth.register", json!({"username": "Eski", "email": "eski@test.dev", "password": "parola123"})).await;
    assert_eq!(r["mail"], "retrying");
    let eski = user_id(&s, "Eski");
    s.app.db.lock().unwrap().execute("UPDATE codes SET code = '000000' WHERE user_id = ?1", [eski]).unwrap();
    tokio::time::sleep(Duration::from_millis(1000)).await;
    assert!(grey.lock().unwrap().is_empty(), "the old code was not mailed");
    drop(c);
    let (port, mails) = smtp_sink(0, Duration::ZERO).await;
    mail_to_sink(&s, port);
    let mut c = s.client().await;
    c.ok("auth.register", json!({"username": "Tekrar", "email": "tekrar@test.dev", "password": "parola123"})).await;
    mails_to(&mails, "tekrar@test.dev", 1).await;
    // A minute between codes: make the first one older.
    let uid = user_id(&s, "Tekrar");
    s.app.db.lock().unwrap().execute("UPDATE codes SET created = created - 120000 WHERE user_id = ?1", [uid]).unwrap();
    drop(c);
    let mut c = s.client().await;
    let r = c.ok("auth.resend", json!({"username": "Tekrar"})).await;
    assert!(r.get("mail").is_none(), "sent at once: {r}");
    let got = mails_to(&mails, "tekrar@test.dev", 2).await;
    assert!(got[1].contains(&s.app.mailer().last_code("tekrar@test.dev").unwrap()));

    // Password reset by e-mail (app) and from the panel, the panel's request cut short.
    let mut a = s.user("Unutkan").await;
    a.ok("auth.logout", json!({})).await;
    let mut c = s.client().await;
    c.ok("auth.reset_request", json!({"email": "unutkan@test.dev"})).await;
    drop(c);
    let (port, slow) = smtp_sink(0, Duration::from_millis(1500)).await;
    let before = mails_to(&mails, "unutkan@test.dev", 1).await.len();
    assert_eq!(before, 1);
    mail_to_sink(&s, port);
    let uid = user_id(&s, "Unutkan");
    s.app.db.lock().unwrap().execute("UPDATE codes SET created = created - 120000 WHERE user_id = ?1", [uid]).unwrap();
    let owner_token = owner.token.clone();
    let http = reqwest::Client::builder().timeout(Duration::from_millis(300)).build().unwrap();
    let cut = http.post(format!("{}/api/admin/users/{uid}/reset", s.base)).bearer_auth(owner_token).json(&json!({})).send().await;
    assert!(cut.is_err(), "the panel request gave up before the mail server answered");
    let got = mails_to(&slow, "unutkan@test.dev", 1).await;
    assert_eq!(got.len(), 1, "the panel's reset mail still went out");

    // A mail server that refuses the address for good: one try, the panel shows why.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        while let Ok((sock, _)) = listener.accept().await {
            let (r, mut w) = sock.into_split();
            let mut lines = BufReader::new(r).lines();
            let _ = w.write_all(b"220 hard\r\n").await;
            while let Ok(Some(line)) = lines.next_line().await {
                let reply: &[u8] = if line.to_ascii_uppercase().starts_with("RCPT") { b"550 5.1.1 no such user\r\n" } else { b"250 ok\r\n" };
                let _ = w.write_all(reply).await;
            }
        }
    });
    mail_to_sink(&s, port);
    s.app.db.lock().unwrap().execute("UPDATE codes SET created = created - 120000 WHERE user_id = ?1", [uid]).unwrap();
    let mut c = s.client().await;
    c.ok("auth.reset_request", json!({"email": "unutkan@test.dev"})).await;
    for _ in 0..100 {
        if s.app.mailer().status.lock().unwrap().as_ref().is_some_and(|st| !st.ok) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let st = s.app.mailer().status.lock().unwrap().clone().unwrap();
    assert!(!st.ok && st.message.contains("no such user"), "{st:?}");
}

/// Independent review (4.1): a person who signed up and logs in with the e-mail address
/// before entering the code is told `unverified`; the app then asks `auth.resend` and
/// `auth.verify` with what was typed (the address). Both take an address as well as a
/// name, so the code is mailed and opens the account.
#[tokio::test]
async fn review41_unverified_login_by_email_gets_a_code() {
    let s = start("open").await;
    let _owner = s.user("Sahip").await;
    let (port, mails) = smtp_sink(0, Duration::ZERO).await;
    mail_to_sink(&s, port);
    let mut c = s.client().await;
    let r = c.ok("auth.register", json!({"username": "Adresle", "email": "adresle@test.dev", "password": "parola123"})).await;
    assert_eq!(r["pending"], true);
    mails_to(&mails, "adresle@test.dev", 1).await;
    drop(c);
    // Later, a login with the address: not checked yet.
    let mut c = s.client().await;
    assert_eq!(c.err("auth.login", json!({"login": "adresle@test.dev", "password": "parola123", "device": "test"})).await, "unverified");
    let uid = user_id(&s, "Adresle");
    s.app.db.lock().unwrap().execute("UPDATE codes SET created = created - 120000 WHERE user_id = ?1", [uid]).unwrap();
    c.ok("auth.resend", json!({"username": "Adresle@Test.dev"})).await;
    let got = mails_to(&mails, "adresle@test.dev", 2).await;
    let code = s.app.mailer().last_code("adresle@test.dev").unwrap();
    assert!(got[1].contains(&code), "the new code was mailed");
    // A wrong code by address counts like one by name.
    assert_eq!(c.err("auth.verify", json!({"username": "adresle@test.dev", "code": "000000"})).await, "invalid_code");
    let r = c.ok("auth.verify", json!({"username": "adresle@test.dev", "code": code, "device": "test"})).await;
    assert!(r["token"].is_string(), "{r}");
    // An unknown address still answers nothing.
    let mut c = s.client().await;
    let r = c.ok("auth.resend", json!({"username": "kimse@test.dev"})).await;
    assert_eq!(r, json!({}));
}

/// 4.2 (docs/OZELLIKLER-4-2.md): every public channel in everyone's list, leaving and
/// hiding one, the counts for the connection log, saved messages and the media tab.
#[tokio::test]
async fn public_channels_hiding_saved_messages_media_and_stats() {
    let s = start("open").await;
    let mut owner = s.user("Patron").await;
    owner.ok("channel.join", json!({"name": "#sohbet"})).await;
    owner.ok("channel.join", json!({"name": "#gizli", "private": true})).await;
    owner.ok("msg.send", json!({"target": "#sohbet", "text": "eski mesaj"})).await;

    // A newcomer finds the public channels (already read), not the private one.
    let ayse = s.user("Ayse").await;
    let token = ayse.token.clone();
    drop(ayse);
    let mut a = s.client().await;
    a.ok("auth.resume", json!({"token": token})).await;
    let ready = a.event("ready").await;
    let names: Vec<&str> = ready["channels"].as_array().unwrap().iter().map(|c| c["channel"]["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"#sohbet") && names.contains(&"#genel"), "{names:?}");
    assert!(!names.contains(&"#gizli"));
    let sohbet = ready["channels"].as_array().unwrap().iter().find(|c| c["channel"]["name"] == "#sohbet").unwrap();
    assert_eq!(sohbet["unread"], 0);
    assert!(sohbet.get("hidden").is_none());
    assert_eq!(ready["stats"]["users"], 2);
    assert!(ready["stats"]["online"].as_u64().unwrap() >= 1);
    assert_eq!(ready["stats"]["public_channels"], 2);
    assert!(ready["server"]["created"].as_i64().unwrap() > 0);
    assert!(ready["server"]["features"].as_array().unwrap().iter().any(|f| f == "public_channels"));
    owner.event_where("member.joined", |d| d["channel"] == "#sohbet" && d["user"]["username"] == "Ayse").await;

    // A public channel made while she is online is in her list at once.
    owner.ok("channel.join", json!({"name": "#yeni"})).await;
    let j = a.event_where("channel.joined", |d| d["state"]["channel"]["name"] == "#yeni").await;
    assert_eq!(j["state"]["members"].as_array().unwrap().len(), 2);
    owner.ok("channel.join", json!({"name": "#gizli2", "private": true})).await;

    // Leaving keeps her out, also after logging in again, until she joins herself.
    a.ok("channel.part", json!({"name": "#yeni"})).await;
    let mut a2 = s.client().await;
    a2.ok("auth.resume", json!({"token": token})).await;
    let ready = a2.event("ready").await;
    assert!(!ready["channels"].as_array().unwrap().iter().any(|c| c["channel"]["name"] == "#yeni" || c["channel"]["name"] == "#gizli2"));
    // Still in the channel list to join from.
    let list = a2.ok("channel.list", json!({})).await;
    assert!(list["channels"].as_array().unwrap().iter().any(|c| c["name"] == "#yeni"));
    a2.ok("channel.join", json!({"name": "#yeni"})).await;
    a2.ok("channel.part", json!({"name": "#yeni"})).await;
    a2.ok("channel.join", json!({"name": "#yeni"})).await;

    // Hiding: kept a member, every device hears it, `ready` says it.
    assert_eq!(a2.err("channel.hide", json!({"name": "#gizli", "hidden": true})).await, "not_member");
    let r = a2.ok("channel.hide", json!({"name": "#sohbet", "hidden": true})).await;
    assert_eq!(r["hidden"], true);
    assert_eq!(a.event("channel.hidden").await["name"], "#sohbet");
    let mut a3 = s.client().await;
    a3.ok("auth.resume", json!({"token": token})).await;
    let ready = a3.event("ready").await;
    let sohbet = ready["channels"].as_array().unwrap().iter().find(|c| c["channel"]["name"] == "#sohbet").unwrap();
    assert_eq!(sohbet["hidden"], true);
    a3.ok("channel.hide", json!({"name": "#sohbet", "hidden": false})).await;

    // Saved messages live on the server, follow edits and go when the message goes.
    let m = owner.ok("msg.send", json!({"target": "#sohbet", "text": "kaydet beni https://magnup.com/blog."})).await["message"]["id"].as_i64().unwrap();
    let r = a3.ok("saved.add", json!({"id": m, "created": 1000})).await;
    assert_eq!(r["item"]["message"]["text"], "kaydet beni https://magnup.com/blog.");
    assert_eq!(r["item"]["created"], 1000);
    assert_eq!(a.event("saved.added").await["item"]["message_id"], m);
    a3.ok("saved.add", json!({"id": m})).await;
    assert_eq!(a3.err("saved.add", json!({"id": 999999})).await, "not_found");
    let g = owner.ok("msg.send", json!({"target": "#gizli", "text": "sır"})).await["message"]["id"].as_i64().unwrap();
    assert_eq!(a3.err("saved.add", json!({"id": g})).await, "not_found");
    // An encrypted message is not saved on the server, not even as a reference.
    let enc = owner.ok("msg.send", json!({"target": "#sohbet", "text": "şifreli"})).await["message"]["id"].as_i64().unwrap();
    s.app.db.lock().unwrap().execute("UPDATE messages SET extra = '{\"e2ee\":{}}' WHERE id = ?1", [enc]).unwrap();
    assert_eq!(a3.err("saved.add", json!({"id": enc})).await, "bad_request");
    let list = a3.ok("saved.list", json!({})).await;
    assert_eq!(list["saved"].as_array().unwrap().len(), 1);
    assert_eq!(list["more"], false);
    owner.ok("msg.edit", json!({"id": m, "text": "düzenlendi https://magnup.com/blog"})).await;
    let list = a3.ok("saved.list", json!({})).await;
    assert_eq!(list["saved"][0]["message"]["text"], "düzenlendi https://magnup.com/blog");

    // The media tab: links and files, page by page; not for those outside.
    let links = a3.ok("media.list", json!({"target": "#sohbet", "kind": "links"})).await;
    assert_eq!(links["items"][0]["url"], "https://magnup.com/blog");
    assert_eq!(links["items"][0]["message_id"], m);
    let http = reqwest::Client::new();
    let mut png = Vec::new();
    image::RgbaImage::from_pixel(4, 3, image::Rgba([1, 2, 3, 255])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    for i in 0..3 {
        let r: Value = http
            .post(format!("{}/api/upload", s.base))
            .bearer_auth(&owner.token)
            .header("content-type", if i == 2 { "application/pdf" } else { "image/png" })
            .header("x-filename", if i == 2 { "belge.pdf" } else { "resim.png" })
            .body(if i == 2 { b"%PDF-1.4 deneme".to_vec() } else { png.clone() })
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        owner.ok("msg.send", json!({"target": "#sohbet", "text": "", "attachments": [r["attachment"]["id"]]})).await;
    }
    let page = a3.ok("media.list", json!({"target": "#sohbet", "kind": "media", "limit": 1})).await;
    assert_eq!(page["items"].as_array().unwrap().len(), 1);
    assert_eq!(page["more"], true);
    let page2 = a3.ok("media.list", json!({"target": "#sohbet", "kind": "media", "limit": 5, "before": page["before"]})).await;
    assert_eq!(page2["items"].as_array().unwrap().len(), 1);
    assert_eq!(page2["more"], false);
    assert_eq!(page2["items"][0]["attachment"]["mime"], "image/png");
    let files = a3.ok("media.list", json!({"target": "#sohbet", "kind": "files"})).await;
    assert_eq!(files["items"][0]["attachment"]["name"], "belge.pdf");
    assert_eq!(a3.err("media.list", json!({"target": "#gizli", "kind": "media"})).await, "not_member");
    assert_eq!(a3.err("media.list", json!({"target": "#sohbet", "kind": "x"})).await, "bad_request");

    owner.ok("msg.delete", json!({"id": m})).await;
    let list = a3.ok("saved.list", json!({})).await;
    assert_eq!(list["saved"][0]["gone"], true);
    assert!(list["saved"][0].get("message").is_none());
    a3.ok("saved.remove", json!({"id": m})).await;
    assert_eq!(a.event("saved.removed").await["message_id"], m);
    assert!(a3.ok("saved.list", json!({})).await["saved"].as_array().unwrap().is_empty());
    a3.ok("saved.clear", json!({})).await;
}

/// End-to-end encrypted private channels (4.2, karar 0061 §B, PROTOCOL §39): only managers
/// of private text channels turn it on, for good; plain text is refused (older apps get a
/// text instead of ciphertext); sender keys go only to members' devices; the epoch goes up
/// when a member or a member's device goes, and older epochs are refused.
#[tokio::test]
async fn e2ee_channels_flag_rules_plaintext_and_rekey() {
    const VIEW: u64 = 1;
    const SEND: u64 = 2;
    let s = start("open").await;
    let mut a = s.user("Asli").await;
    let mut b = s.user("Baran").await;
    let mut k = s.user("Kerem").await;
    let uid = |n: &str| magnupd::db::user_by_name(&s.app.db.lock().unwrap(), n).unwrap().unwrap().id;
    let key = |c: char| -> String { format!("{}=", c.to_string().repeat(43)) };
    let sig = |c: char| -> String { format!("{}==", c.to_string().repeat(86)) };
    for (cl, c, dev) in [(&mut a, 'A', "asli-telefon-0001"), (&mut b, 'B', "baran-telefon-001"), (&mut k, 'K', "kerem-telefon-001")] {
        cl.ok("e2ee.setup", json!({"key": key(c), "backup": "{}", "sign": key('S')})).await;
        cl.ok("e2ee.device.publish", json!({"id": dev, "ik": key(c), "sk": key('T'), "cert": sig('C'), "spk": {"id": 1, "pub": key('P'), "sig": sig('G')}})).await;
    }
    a.ok("channel.join", json!({"name": "#acik"})).await;
    a.ok("channel.join", json!({"name": "#gizli", "private": true})).await;
    for n in ["Baran", "Kerem"] {
        a.ok("channel.perms.set", json!({"name": "#gizli", "kind": "user", "target": uid(n), "allow": VIEW | SEND})).await;
    }
    b.event_where("channel.joined", |j| j["state"]["channel"]["name"] == "#gizli").await;
    k.event_where("channel.joined", |j| j["state"]["channel"]["name"] == "#gizli").await;
    b.ok("msg.send", json!({"target": "#gizli", "text": "şifresiz, açmadan önce"})).await;

    // Who may turn it on, where, and how.
    assert_eq!(a.err("channel.e2ee.enable", json!({"name": "#acik", "confirm": "#acik"})).await, "bad_request");
    assert_eq!(b.err("channel.e2ee.enable", json!({"name": "#gizli", "confirm": "#gizli"})).await, "forbidden");
    assert_eq!(a.err("channel.e2ee.enable", json!({"name": "#gizli"})).await, "bad_request");
    let r = a.ok("channel.e2ee.enable", json!({"name": "#gizli", "confirm": "#GIZLI"})).await;
    let info = r["channel"]["e2ee"].clone();
    assert_eq!(info["epoch"], 1);
    assert_eq!(info["by"], "Asli");
    let ch = info["id"].as_str().unwrap().to_string();
    assert_eq!(ch.len(), 22);
    let up = b.event_where("channel.updated", |e| e["channel"]["name"] == "#gizli").await;
    assert_eq!(up["channel"]["e2ee"]["id"], ch.as_str());
    // The stable id apps remember the encrypted channel by (§39.5), unchanged by a rename.
    assert!(r["channel"]["id"].as_i64().unwrap() > 0);
    assert_eq!(up["channel"]["id"], r["channel"]["id"]);
    let sys = b.event_where("message.new", |e| e["message"]["extra"]["system"]["kind"] == "e2ee").await;
    assert!(sys["message"]["text"].as_str().unwrap().contains("Asli"));
    assert_eq!(a.err("channel.e2ee.enable", json!({"name": "#gizli", "confirm": "#gizli"})).await, "conflict");
    // It stays private and stays on: there is no method to turn it off.
    assert_eq!(a.err("channel.update", json!({"name": "#gizli", "private": false})).await, "bad_request");
    assert_eq!(a.err("channel.perms.set", json!({"name": "#gizli", "kind": "role", "target": 1, "allow": VIEW})).await, "bad_request");
    // Allowing and denying `VIEW` at once is an allow (the deny bit is dropped): refused too.
    assert_eq!(a.err("channel.perms.set", json!({"name": "#gizli", "kind": "role", "target": 1, "allow": VIEW, "deny": VIEW})).await, "bad_request");
    assert!(magnupd::db::channel_by_name(&s.app.db.lock().unwrap(), "#gizli").unwrap().unwrap().private);
    a.ok("channel.update", json!({"name": "#gizli", "topic": "konu"})).await;
    // A plain message from before encryption cannot take new plain text now.
    let old = b.ok("msg.history", json!({"target": "#gizli"})).await["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["text"] == "şifresiz, açmadan önce")
        .map(|m| m["id"].as_i64().unwrap())
        .unwrap();
    assert_eq!(b.err("msg.edit", json!({"id": old, "text": "yeni düz metin"})).await, "forbidden");

    // Plain text (an app before 4.2), polls, scheduled messages and bots' paths are refused.
    assert_eq!(b.err("msg.send", json!({"target": "#gizli", "text": "merhaba"})).await, "forbidden");
    let at = magnupd::util::now_ms() + 120_000;
    assert_eq!(b.err("msg.schedule", json!({"target": "#gizli", "text": "sonra", "at": at})).await, "forbidden");
    let pay = |dev: &str, ep: i64, i: i64| json!({"v": 3, "ch": ch, "d": dev, "k": "anahtar-bir", "ep": ep, "i": i, "c": "U0lGUkVMSQ==", "s": sig('Z')});
    let mut poll = json!({"target": "#gizli", "text": "", "e2ee": pay("baran-telefon-001", 1, 0)});
    poll["poll"] = json!({"question": "?", "options": ["a", "b"]});
    assert_eq!(b.err("msg.send", poll).await, "bad_request");

    // Ciphertext under the channel's id and epoch, from one of the sender's devices.
    let m = b.ok("msg.send", json!({"target": "#gizli", "text": "görmezden gelinir", "e2ee": pay("baran-telefon-001", 1, 0)})).await;
    let mid = m["message"]["id"].as_i64().unwrap();
    assert_eq!(m["message"]["extra"]["e2ee_ch"]["k"], "anahtar-bir");
    assert!(m["message"]["extra"].get("e2ee").is_none(), "4.1 apps must not take it for a private message");
    assert!(m["message"]["text"].as_str().unwrap().contains("4.2"), "older apps read an update notice: {m}");
    let stored: String = s.app.db.lock().unwrap().query_row("SELECT text FROM messages WHERE id = ?1", [mid], |r| r.get(0)).unwrap();
    assert_eq!(stored, "");
    let mut other = pay("baran-telefon-001", 1, 1);
    other["ch"] = json!("baska-bir-kanal-kimligi");
    assert_eq!(b.err("msg.send", json!({"target": "#gizli", "e2ee": other})).await, "bad_request");
    assert_eq!(b.err("msg.send", json!({"target": "#gizli", "e2ee": pay("asli-telefon-0001", 1, 1)})).await, "bad_request");
    assert_eq!(b.err("msg.send", json!({"target": "#acik", "e2ee": pay("baran-telefon-001", 1, 1)})).await, "bad_request");
    // The server cannot read it: no forwarding, no saving on the server, no search hit.
    assert_eq!(a.err("msg.send", json!({"target": "#acik", "text": "", "forward": mid})).await, "bad_request");
    assert_eq!(a.err("saved.add", json!({"id": mid})).await, "bad_request");
    // Edits are ciphertext too.
    assert_eq!(b.err("msg.edit", json!({"id": mid, "text": "düz"})).await, "bad_request");
    b.ok("msg.edit", json!({"id": mid, "e2ee": pay("baran-telefon-001", 1, 2)})).await;
    let ed = a.event_where("message.edited", |e| e["id"] == mid).await;
    assert_eq!(ed["extra"]["e2ee_ch"]["i"], 2);
    // A report carries only what the reporter chose to share.
    a.ok("report.create", json!({"message": mid, "reason": "spam", "excerpt": "çözülmüş metin"})).await;
    let ex: String = s.app.db.lock().unwrap().query_row("SELECT excerpt FROM reports ORDER BY id DESC LIMIT 1", [], |r| r.get(0)).unwrap();
    assert_eq!(ex, "🔒 çözülmüş metin");

    // Who the keys go to, in one snapshot.
    let snap = b.ok("e2ee.channel", json!({"name": "#gizli"})).await;
    assert_eq!(snap["id"], ch.as_str());
    assert_eq!(snap["members"].as_object().unwrap().len(), 3);
    assert_eq!(snap["members"]["Kerem"]["devices"][0]["id"], "kerem-telefon-001");
    // Sender keys only to members' devices, under the current epoch.
    let send = |keys: Value, epoch: i64| json!({"channel": "#gizli", "device": "baran-telefon-001", "key": "anahtar-bir", "epoch": epoch, "keys": keys});
    b.ok("e2ee.skey.send", send(json!({"asli-telefon-0001": "QUJD", "kerem-telefon-001": "QUJD"}), 1)).await;
    k.event_where("e2ee.skeys", |e| e["channel"] == "#gizli").await;
    let w = k.ok("e2ee.skeys", json!({})).await;
    assert_eq!(w["keys"].as_array().unwrap().len(), 1);
    assert_eq!(w["keys"][0]["from"], "Baran");
    assert_eq!(w["keys"][0]["ch"], ch.as_str());
    let kid = w["keys"][0]["id"].clone();
    // A device that is not the caller's cannot acknowledge it away; the owner can.
    assert_eq!(a.ok("e2ee.skeys.ack", json!({"ids": [kid]})).await["deleted"], 0);
    assert_eq!(k.ok("e2ee.skeys.ack", json!({"ids": [kid]})).await["deleted"], 1);
    assert!(k.ok("e2ee.skeys", json!({})).await["keys"].as_array().unwrap().is_empty());
    b.ok("e2ee.skey.send", send(json!({"kerem-telefon-001": "REVG"}), 1)).await;

    let km = k.ok("msg.send", json!({"target": "#gizli", "e2ee": pay("kerem-telefon-001", 1, 0)})).await["message"]["id"].as_i64().unwrap();
    // Kerem is removed: the epoch goes up, keys waiting for him go, the old epoch is refused.
    a.ok("channel.kick", json!({"name": "#gizli", "user": "Kerem"})).await;
    assert_eq!(b.ok("e2ee.channel", json!({"name": "#gizli"})).await["epoch"], 2);
    let waiting: i64 = s.app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM e2ee_skeys WHERE device = 'kerem-telefon-001'", [], |r| r.get(0)).unwrap();
    assert_eq!(waiting, 0);
    assert_eq!(b.err("msg.send", json!({"target": "#gizli", "e2ee": pay("baran-telefon-001", 1, 3)})).await, "conflict");
    assert_eq!(b.err("e2ee.skey.send", send(json!({"asli-telefon-0001": "QUJD"}), 1)).await, "conflict");
    assert_eq!(b.err("e2ee.skey.send", send(json!({"kerem-telefon-001": "QUJD"}), 2)).await, "bad_request");
    b.ok("msg.send", json!({"target": "#gizli", "e2ee": pay("baran-telefon-001", 2, 0)})).await;
    assert_eq!(k.err("e2ee.channel", json!({"name": "#gizli"})).await, "not_member");
    // Removed, he cannot edit his old encrypted line either.
    assert_eq!(k.err("msg.edit", json!({"id": km, "e2ee": pay("kerem-telefon-001", 2, 9)})).await, "not_member");
    // A member's device goes: the epoch goes up again.
    a.ok("e2ee.device.remove", json!({"id": "asli-telefon-0001"})).await;
    assert_eq!(b.ok("e2ee.channel", json!({"name": "#gizli"})).await["epoch"], 3);

    // A newcomer's history leaves out the encrypted lines from before they joined (they
    // could not read them); the plain lines from before encryption stay as they were.
    tokio::time::sleep(Duration::from_millis(5)).await;
    let st = k.ok("channel.join", json!({"name": "#gizli"})).await;
    assert_eq!(st["state"]["channel"]["e2ee"]["id"], ch.as_str());
    let h = k.ok("msg.history", json!({"target": "#gizli"})).await;
    let msgs = h["messages"].as_array().unwrap();
    assert!(msgs.iter().all(|m| m["extra"].get("e2ee_ch").is_none()), "{h}");
    assert!(msgs.iter().any(|m| m["text"] == "şifresiz, açmadan önce"));
    let h = b.ok("msg.history", json!({"target": "#gizli"})).await;
    assert_eq!(h["messages"].as_array().unwrap().iter().filter(|m| m["extra"].get("e2ee_ch").is_some()).count(), 3);
}
