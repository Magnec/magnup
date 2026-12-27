//! 5.3 (karar 0065): administrators edit accounts, mails have a design, channels have VIPs.

use futures_util::{SinkExt, StreamExt};
use magnupd::{App, Config};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio_tungstenite::tungstenite::Message;

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

struct Srv {
    app: Arc<App>,
    base: String,
    _dir: tempfile::TempDir,
}

async fn start() -> Srv {
    let dir = tempfile::tempdir().unwrap();
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let cfg = Config { name: "Kahvehane".into(), public_url: base.clone(), data_dir: dir.path().to_path_buf(), registration: "open".into(), skip_setup: true, ..Config::default() };
    let app = App::open(cfg).unwrap();
    let router = magnupd::router(app.clone());
    tokio::spawn(async move { axum::serve(l, router).await.unwrap() });
    Srv { app, base, _dir: dir }
}

struct Client {
    ws: Ws,
    next: u64,
    events: Vec<Value>,
    token: String,
    id: i64,
}

impl Srv {
    async fn client(&self) -> Client {
        let (ws, _) = tokio_tungstenite::connect_async(self.base.replace("http://", "ws://") + "/ws").await.unwrap();
        let mut c = Client { ws, next: 0, events: vec![], token: String::new(), id: 0 };
        c.ok("hello", json!({"protocol": "magnup/1", "client": "test"})).await;
        c
    }

    async fn user(&self, name: &str) -> Client {
        let mut c = self.client().await;
        let email = format!("{}@test.dev", name.to_lowercase());
        c.ok("auth.register", json!({"username": name, "email": email, "password": "parola123"})).await;
        let code = self.app.mailer().last_code(&email).unwrap();
        let r = c.ok("auth.verify", json!({"username": name, "code": code, "device": "test"})).await;
        c.token = r["token"].as_str().unwrap().into();
        c.event("ready").await;
        c.id = magnupd::db::user_by_name(&self.app.db.lock().unwrap(), name).unwrap().unwrap().id;
        c
    }

    async fn post(&self, who: &Client, path: &str, body: Value) -> (u16, Value) {
        let r = reqwest::Client::new().post(format!("{}{path}", self.base)).bearer_auth(&who.token).json(&body).send().await.unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }

    async fn get(&self, who: &Client, path: &str) -> (u16, Value) {
        let r = reqwest::Client::new().get(format!("{}{path}", self.base)).bearer_auth(&who.token).send().await.unwrap();
        (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
    }

    async fn edit(&self, who: &Client, id: i64, body: Value) -> u16 {
        self.post(who, &format!("/api/admin/users/{id}/edit"), body).await.0
    }

    fn give(&self, id: i64, builtin: &str) {
        let c = self.app.db.lock().unwrap();
        let r = magnupd::perms::role_by_builtin(&c, builtin).unwrap().unwrap();
        magnupd::perms::set_user_role(&c, id, r.id, true).unwrap();
    }

    fn audit(&self, action: &str) -> Vec<Value> {
        let c = self.app.db.lock().unwrap();
        let mut st = c.prepare("SELECT data FROM audit WHERE action = ?1 ORDER BY id").unwrap();
        let v = st.query_map([action], |r| r.get::<_, String>(0)).unwrap().map(|d| serde_json::from_str(&d.unwrap()).unwrap()).collect();
        v
    }
}

impl Client {
    async fn recv(&mut self) -> Option<Value> {
        loop {
            match tokio::time::timeout(Duration::from_secs(10), self.ws.next()).await.unwrap_or_else(|_| panic!("timed out; {:?}", self.events)) {
                Some(Ok(Message::Text(t))) => return Some(serde_json::from_str(t.as_str()).unwrap()),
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
        self.event_where(name, |_| true).await
    }

    async fn event_where(&mut self, name: &str, f: impl Fn(&Value) -> bool) -> Value {
        if let Some(i) = self.events.iter().position(|e| e["ev"] == name && f(&e["d"])) {
            return self.events.remove(i)["d"].clone();
        }
        loop {
            let e = self.recv().await.unwrap_or_else(|| panic!("closed waiting for {name}"));
            if e["ev"] == name && f(&e["d"]) {
                return e["d"].clone();
            }
            self.events.push(e);
        }
    }

    /// The server closed this connection.
    async fn closed(&mut self) {
        while self.recv().await.is_some() {}
    }
}

#[tokio::test]
async fn administrators_edit_accounts() {
    let s = start().await;
    let owner = s.user("Mavis").await; // the first account
    let admin = s.user("Ayse").await;
    let admin2 = s.user("Veli").await;
    let mut cem = s.user("Cem").await;
    let mut ece = s.user("Ece").await;
    s.give(admin.id, "admin");
    s.give(admin2.id, "admin");

    // Who may: not a member, not over an equal or the owner.
    let name = |n: &str| json!({ "username": n });
    assert_eq!(s.edit(&ece, cem.id, name("Kaan")).await, 403);
    assert_eq!(s.edit(&admin, admin2.id, name("Kaan")).await, 403);
    assert_eq!(s.edit(&admin, owner.id, json!({"display_name": "x"})).await, 403);
    assert_eq!(s.edit(&admin, 99_999, name("Kaan")).await, 404);
    // The address: the owner only, and nothing else of that request goes through.
    assert_eq!(s.edit(&admin, cem.id, json!({"display_name": "Yarım", "email": "x@test.dev"})).await, 403);
    // Bad values.
    for n in ["a", "boş luk", "silinmis-9", "kötü"] {
        assert_eq!(s.edit(&admin, cem.id, name(n)).await, 400, "{n}");
    }
    assert_eq!(s.edit(&admin, cem.id, name("eCe")).await, 409);
    assert_eq!(s.edit(&admin, cem.id, json!({"display_name": "x".repeat(65)})).await, 400);
    assert_eq!(s.edit(&admin, cem.id, json!({"about": "x".repeat(301)})).await, 400);
    assert_eq!(s.edit(&owner, cem.id, json!({"email": "adres değil"})).await, 400);
    assert_eq!(s.edit(&owner, cem.id, json!({"email": "ece@test.dev"})).await, 409);
    assert!(s.audit("user.edit").is_empty());

    // The shown name and the text: everyone sees them, Cem stays connected.
    assert_eq!(s.edit(&admin, cem.id, json!({"display_name": " Cem\nYılmaz ", "about": "Merhaba"})).await, 200);
    let u = ece.event_where("profile.updated", |d| d["user"]["username"] == "Cem").await;
    assert_eq!(u["user"]["display_name"], "CemYılmaz");
    let mid = cem.ok("msg.send", json!({"target": "#genel", "text": "eski"})).await["message"]["id"].as_i64().unwrap();

    // The username: people and Cem's own app are told, his connection closes, the same login
    // comes back under the new name and his messages follow him.
    assert_eq!(s.edit(&admin, cem.id, name("Cemal")).await, 200);
    assert_eq!(ece.event("user.renamed").await, json!({"old": "Cem", "name": "Cemal"}));
    cem.closed().await;
    let mut back = s.client().await;
    back.ok("auth.resume", json!({"token": cem.token})).await;
    assert_eq!(back.event("ready").await["user"]["username"], "Cemal");
    let h = ece.ok("msg.history", json!({"target": "#genel"})).await;
    assert!(h["messages"].as_array().unwrap().iter().any(|m| m["id"] == mid && m["from"] == "Cemal"), "{h}");
    let mut c = s.client().await;
    assert_eq!(c.err("auth.login", json!({"login": "Cem", "password": "parola123"})).await, "unauthorized");
    c.ok("auth.login", json!({"login": "Cemal", "password": "parola123"})).await;

    // The address, by the owner: codes that went to the old one are worth nothing now.
    c.ok("auth.reset_request", json!({"email": "cem@test.dev"})).await;
    let code = s.app.mailer().last_code("cem@test.dev").unwrap();
    assert_eq!(s.edit(&owner, cem.id, json!({"email": "cemal@test.dev"})).await, 200);
    c.err("auth.reset", json!({"email": "cem@test.dev", "code": code, "password": "yeniparola1"})).await;
    c.err("auth.reset", json!({"email": "cemal@test.dev", "code": code, "password": "yeniparola1"})).await;

    // Every change is in the log, addresses only in part; the same values change nothing.
    let log = s.audit("user.edit");
    assert_eq!(log.len(), 3, "{log:?}");
    assert_eq!(log[1]["changed"]["username"], json!(["Cem", "Cemal"]));
    assert!(!log[2].to_string().contains("cemal@test.dev"), "{}", log[2]);
    assert_eq!(s.edit(&owner, cem.id, json!({"username": "Cemal", "email": "cemal@test.dev", "about": "Merhaba"})).await, 200);
    assert_eq!(s.audit("user.edit").len(), 3);

    // Encrypted messages are bound to the name: it stays, the rest may change.
    s.app.db.lock().unwrap().execute("UPDATE users SET e2ee_key = 'QUJD' WHERE id = ?1", [ece.id]).unwrap();
    assert_eq!(s.get(&admin, &format!("/api/admin/users/{}", ece.id)).await.1["user"]["e2ee"], true);
    assert_eq!(s.edit(&admin, ece.id, name("Eceli")).await, 409);
    assert_eq!(s.edit(&admin, ece.id, json!({"about": "olur"})).await, 200);
}

/// A mail server that takes everything and keeps it.
async fn inbox() -> (u16, Arc<Mutex<Vec<(String, String)>>>) {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    let got: Arc<Mutex<Vec<(String, String)>>> = Default::default();
    let g = got.clone();
    tokio::spawn(async move {
        while let Ok((s, _)) = l.accept().await {
            let g = g.clone();
            tokio::spawn(async move {
                let (r, mut w) = s.into_split();
                let mut r = BufReader::new(r);
                let _ = w.write_all(b"220 test ESMTP\r\n").await;
                let (mut to, mut line) = (String::new(), String::new());
                while r.read_line(&mut line).await.unwrap_or(0) > 0 {
                    let up = line.trim_end().to_ascii_uppercase();
                    let say: &[u8] = if up.starts_with("RCPT TO:") {
                        to = line.trim_end()[8..].trim_matches(['<', '>', ' ']).to_string();
                        b"250 ok\r\n"
                    } else if up == "DATA" {
                        w.write_all(b"354 go\r\n").await.unwrap();
                        let mut body = Vec::new();
                        while !body.ends_with(b"\r\n.\r\n") {
                            body.push(r.read_u8().await.unwrap());
                        }
                        g.lock().unwrap().push((to.clone(), String::from_utf8(body).unwrap()));
                        b"250 taken\r\n"
                    } else if up == "QUIT" {
                        let _ = w.write_all(b"221 bye\r\n").await;
                        return;
                    } else {
                        b"250 ok\r\n"
                    };
                    let _ = w.write_all(say).await;
                    line.clear();
                }
            });
        }
    });
    (port, got)
}

async fn wait(got: &Arc<Mutex<Vec<(String, String)>>>, n: usize) -> Vec<(String, String)> {
    for _ in 0..200 {
        if got.lock().unwrap().len() >= n {
            return got.lock().unwrap().clone();
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{} mails, not {n}", got.lock().unwrap().len());
}

#[tokio::test]
async fn mails_go_out_in_the_chosen_design() {
    let s = start().await;
    let owner = s.user("Mavis").await;
    let admin = s.user("Ayse").await;
    let cem = s.user("Cem").await;
    s.give(admin.id, "admin");

    // Seen, then chosen; only by those who run the server, only what exists.
    let look = s.get(&admin, "/api/admin/mail").await.1["look"].clone();
    assert_eq!(look["design"], "peek");
    assert_eq!(look["designs"], json!(["peek", "night", "chat"]));
    for d in ["peek", "night", "chat"] {
        for k in look["samples"].as_array().unwrap() {
            let (st, r) = s.get(&admin, &format!("/api/admin/mail/preview?design={d}&kind={}", k.as_str().unwrap())).await;
            let html = r["html"].as_str().unwrap();
            assert_eq!(st, 200);
            assert!(!r["subject"].as_str().unwrap().is_empty());
            assert!(!html.contains("cid:") && html.contains("data:image/"), "{d} {k}");
            assert!(!html.contains("<script") && !html.contains("src=\"http"), "{d} {k}");
        }
    }
    assert_eq!(s.get(&cem, "/api/admin/mail/preview?design=peek").await.0, 403);
    assert_eq!(s.post(&cem, "/api/admin/mail/design", json!({"design": "night"})).await.0, 403);
    assert_eq!(s.post(&admin, "/api/admin/mail/design", json!({"design": "../night"})).await.0, 400);
    assert_eq!(s.post(&admin, "/api/admin/mail/design", json!({"design": "night"})).await.0, 200);
    assert_eq!(s.audit("mail.design"), [json!({"design": "night"})]);

    // Sending settings are the owner's; saving them keeps the design.
    let (port, got) = inbox().await;
    let smtp = json!({"mode": "smtp", "from_addr": "noreply@test.dev", "from_name": "Kahvehane", "smtp": {"host": "127.0.0.1", "port": port, "username": "", "password": "", "security": "none", "from": ""}});
    assert_eq!(s.post(&admin, "/api/admin/mail", smtp.clone()).await.0, 403);
    assert_eq!(s.post(&owner, "/api/admin/mail", smtp).await.0, 200);
    assert_eq!(s.app.settings().mail.design, "night");

    // One real mail: plain text and HTML of the same letter, its pictures inside it.
    let (st, r) = s.post(&admin, "/api/admin/mail/test", json!({"to": "biri@test.dev"})).await;
    assert_eq!((st, r["ok"].as_bool().unwrap_or(true)), (200, true), "{r}");
    let (to, m) = wait(&got, 1).await[0].clone();
    assert_eq!(to, "biri@test.dev");
    for part in ["multipart/alternative", "multipart/related", "text/plain", "text/html", "Content-ID: <", "Content-Disposition: inline"] {
        assert!(m.contains(part), "{part}\n{}", &m[..1500.min(m.len())]);
    }
    assert!(m.find("text/plain").unwrap() < m.find("text/html").unwrap());
    assert!(m.len() < 400_000, "{}", m.len());

    // Someone's name and address changed: both addresses hear of it, neither in full.
    assert_eq!(s.edit(&owner, cem.id, json!({"username": "Cemal", "email": "cemal@baska.dev"})).await, 200);
    let mut to: Vec<String> = wait(&got, 3).await[1..].iter().map(|m| m.0.clone()).collect();
    to.sort();
    assert_eq!(to, ["cem@test.dev", "cemal@baska.dev"]);
}

#[tokio::test]
async fn vips_of_a_channel() {
    let s = start().await;
    let mut owner = s.user("Mavis").await;
    let mut a = s.user("Ayse").await;
    let mut b = s.user("Burak").await;
    let mut c = s.user("Cem").await;
    a.ok("channel.join", json!({"name": "#sohbet"})).await; // she opens it: its manager
    b.ok("channel.join", json!({"name": "#sohbet"})).await;
    c.ok("channel.join", json!({"name": "#sohbet"})).await;
    let vip = |user: &str, on: bool| json!({"name": "#sohbet", "user": user, "on": on});
    let of = |st: &Value, n: &str| st["state"]["members"].as_array().unwrap().iter().find(|m| m["user"] == n).cloned().unwrap();

    assert_eq!(b.err("channel.vip", vip("Burak", true)).await, "forbidden");
    assert_eq!(a.err("channel.vip", vip("Yok", true)).await, "not_found");
    a.ok("channel.vip", vip("Burak", true)).await;
    let m = c.event_where("member.updated", |d| d["member"]["user"] == "Burak").await["member"].clone();
    assert_eq!((m["vip"].clone(), m["role"].clone()), (json!(true), json!("member")));
    a.ok("channel.vip", vip("Burak", true)).await; // again: nothing new
    assert_eq!(s.audit("vip.give").len(), 1);

    // Those who are not VIPs look as they always did to older apps; the mark opens nothing.
    let st = c.ok("channel.join", json!({"name": "#sohbet"})).await;
    assert!(of(&st, "Cem").get("vip").is_none(), "{st}");
    assert_eq!(of(&st, "Burak")["vip"], true);
    assert_eq!(b.err("channel.topic", json!({"name": "#sohbet", "topic": "x"})).await, "forbidden");
    // A mute, a role and the mark do not undo each other; a manager may wear it too.
    a.ok("channel.role", json!({"name": "#sohbet", "user": "Burak", "role": "manager"})).await;
    let st = c.ok("channel.join", json!({"name": "#sohbet"})).await;
    assert_eq!((of(&st, "Burak")["vip"].clone(), of(&st, "Burak")["role"].clone()), (json!(true), json!("manager")));
    owner.ok("channel.vip", vip("Burak", false)).await;
    c.event_where("member.updated", |d| d["member"]["user"] == "Burak" && d["member"].get("vip").is_none()).await;
    assert_eq!(s.audit("vip.take").len(), 1);
}
