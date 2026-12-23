//! Setup screen and admin panel APIs (karar 0035).

use magnupd::{App, Config};
use serde_json::{json, Value};
use std::sync::Arc;

async fn start() -> (Arc<App>, String, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let cfg = Config { public_url: format!("http://{addr}"), data_dir: dir.path().to_path_buf(), ..Config::default() };
    let app = App::open(cfg).unwrap();
    let router = magnupd::router(app.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (app, format!("http://{addr}"), dir)
}

struct Http {
    c: reqwest::Client,
    base: String,
}

impl Http {
    async fn req(&self, method: &str, path: &str, headers: &[(&str, &str)], body: Option<Value>) -> (u16, Value) {
        let mut r = self.c.request(method.parse().unwrap(), format!("{}{path}", self.base));
        for (k, v) in headers {
            r = r.header(*k, *v);
        }
        if let Some(b) = body {
            r = r.json(&b);
        }
        let resp = r.send().await.unwrap();
        let status = resp.status().as_u16();
        (status, resp.json().await.unwrap_or(Value::Null))
    }
}

fn finish_body() -> Value {
    json!({
        "name": "Test Sunucusu",
        "domain": "",
        "admin": {"username": "Patron", "email": "patron@test.dev", "password": "parola123"},
        "registration": "invite",
        "default_channels": ["#genel", "duyurular"],
        "mail": {"mode": "none"}
    })
}

#[tokio::test]
async fn setup_then_admin_panel() {
    let (app, base, dir) = start().await;
    let h = Http { c: reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).build().unwrap(), base };
    let token = app.setup_token.lock().unwrap().clone().expect("setup key");
    assert_eq!(std::fs::read_to_string(dir.path().join("setup-token")).unwrap().trim(), token);

    // Before setup: the root goes to the setup screen, the key is required, nobody can register.
    let (st, _) = h.req("GET", "/", &[], None).await;
    assert_eq!(st, 307);
    let (st, _) = h.req("GET", "/api/setup/status", &[("x-setup-token", "yanlis")], None).await;
    assert_eq!(st, 403);
    let (st, s) = h.req("GET", "/api/setup/status", &[("x-setup-token", &token)], None).await;
    assert_eq!(st, 200);
    assert_eq!(s["done"], false);
    let (_, info) = h.req("GET", "/api/info", &[], None).await;
    assert_eq!(info["registration"], "closed");
    let (st, _) = h.req("GET", "/setup", &[], None).await;
    assert_eq!(st, 200);

    // Bad input is refused.
    let mut bad = finish_body();
    bad["admin"]["password"] = json!("kisa");
    let (st, e) = h.req("POST", "/api/setup/finish", &[("x-setup-token", &token)], Some(bad)).await;
    assert_eq!(st, 400, "{e}");

    let (st, r) = h.req("POST", "/api/setup/finish", &[("x-setup-token", &token)], Some(finish_body())).await;
    assert_eq!(st, 200, "{r}");
    assert_eq!(r["restart"], false);
    let admin = r["token"].as_str().unwrap().to_string();
    let auth = format!("Bearer {admin}");
    assert!(!dir.path().join("setup-token").exists());
    assert!(app.setup_done());
    assert_eq!(app.name(), "Test Sunucusu");
    assert_eq!(app.default_channels(), vec!["#genel".to_string(), "#duyurular".to_string()]);

    // The key cannot be used twice.
    let (st, _) = h.req("POST", "/api/setup/finish", &[("x-setup-token", &token)], Some(finish_body())).await;
    assert_eq!(st, 409);

    // Admin panel.
    let (st, o) = h.req("GET", "/api/admin/overview", &[("authorization", &auth)], None).await;
    assert_eq!(st, 200, "{o}");
    assert_eq!(o["me"]["role"], "owner");
    assert_eq!(o["users"], 1);
    assert_eq!(o["channels"], 2);
    let (st, _) = h.req("GET", "/api/admin/overview", &[], None).await;
    assert_eq!(st, 401);

    // Login with the password gives a panel session too.
    let (st, l) = h.req("POST", "/api/admin/login", &[], Some(json!({"login": "patron", "password": "parola123"}))).await;
    assert_eq!(st, 200, "{l}");
    let (st, _) = h.req("POST", "/api/admin/login", &[], Some(json!({"login": "patron", "password": "yanlis123"}))).await;
    assert_eq!(st, 401);

    // Invites: create, someone registers with it, they are not an admin.
    let (_, inv) = h.req("POST", "/api/admin/invites", &[("authorization", &auth)], Some(json!({"uses": 2, "hours": 24}))).await;
    let code = inv["code"].as_str().unwrap().to_string();
    let (_, list) = h.req("GET", "/api/admin/invites", &[("authorization", &auth)], None).await;
    assert_eq!(list["invites"][0]["uses_left"], 2);
    let member = {
        use futures_util::{SinkExt, StreamExt};
        use tokio_tungstenite::tungstenite::Message;
        let (mut ws, _) = tokio_tungstenite::connect_async(h.base.replace("http://", "ws://") + "/ws").await.unwrap();
        let call = |id: u64, m: &str, p: Value| Message::Text(json!({"id": id, "m": m, "p": p}).to_string().into());
        ws.send(call(1, "hello", json!({"protocol": "magnup/1"}))).await.unwrap();
        ws.send(call(2, "auth.register", json!({"username": "Uye", "email": "uye@test.dev", "password": "parola123", "invite": code}))).await.unwrap();
        let mut ok = false;
        while let Some(Ok(Message::Text(t))) = ws.next().await {
            let v: Value = serde_json::from_str(t.as_str()).unwrap();
            if v["re"] == 2 {
                ok = v["ok"] == true;
                break;
            }
        }
        assert!(ok, "registration with the invite works after setup");
        magnupd::db::user_by_name(&app.db.lock().unwrap(), "Uye").unwrap().unwrap()
    };
    assert!(!member.verified);

    // The panel can verify the account (no mail configured) and change its role.
    let (_, users) = h.req("GET", "/api/admin/users", &[("authorization", &auth)], None).await;
    assert_eq!(users["users"].as_array().unwrap().len(), 2);
    let (st, _) = h.req("POST", &format!("/api/admin/users/{}", member.id), &[("authorization", &auth)], Some(json!({"verified": true}))).await;
    assert_eq!(st, 200);
    assert!(magnupd::db::user_by_id(&app.db.lock().unwrap(), member.id).unwrap().unwrap().verified);

    // A member's session is refused by the panel.
    let member_token = magnupd::util::new_token();
    magnupd::db::insert_session(&app.db.lock().unwrap(), member.id, &magnupd::util::sha256_hex(&member_token), "t", 0).unwrap();
    let mauth = format!("Bearer {member_token}");
    let (st, _) = h.req("GET", "/api/admin/overview", &[("authorization", &mauth)], None).await;
    assert_eq!(st, 403);

    // Owner cannot demote themself while being the only owner.
    let owner_id = magnupd::db::user_by_name(&app.db.lock().unwrap(), "Patron").unwrap().unwrap().id;
    let (st, _) = h.req("POST", &format!("/api/admin/users/{owner_id}"), &[("authorization", &auth)], Some(json!({"role": "member"}))).await;
    assert_eq!(st, 400);
    // Ranks are roles now (karar 0039): the panel gives the built-in Yönetici role.
    let (st, _) = h.req("POST", &format!("/api/admin/users/{}", member.id), &[("authorization", &auth)], Some(json!({"role": "admin"}))).await;
    assert_eq!(st, 400);
    let admin_role = magnupd::perms::role_by_builtin(&app.db.lock().unwrap(), "admin").unwrap().unwrap().id;
    let (st, body) = h
        .req("POST", "/api/admin/rpc", &[("authorization", &auth)], Some(json!({"m": "role.assign", "p": {"role": admin_role, "user": member.username, "on": true}})))
        .await;
    assert_eq!(st, 200, "{body}");
    let (st, _) = h.req("POST", "/api/admin/rpc", &[("authorization", &auth)], Some(json!({"m": "msg.send", "p": {}}))).await;
    assert_eq!(st, 400, "only panel methods");
    let (st, _) = h.req("GET", "/api/admin/overview", &[("authorization", &mauth)], None).await;
    assert_eq!(st, 200, "an admin may use the panel");

    // Settings: name and registration change without a restart.
    let (st, r) = h
        .req("POST", "/api/admin/settings", &[("authorization", &auth)], Some(json!({"name": "Yeni Ad", "registration": "open", "default_channels": ["#genel"]})))
        .await;
    assert_eq!(st, 200, "{r}");
    assert_eq!(r["restart"], false);
    assert_eq!(app.registration(), "open");
    let (_, info) = h.req("GET", "/api/info", &[], None).await;
    assert_eq!(info["name"], "Yeni Ad");
    assert_eq!(app.settings().web_origins, vec!["https://app.magnup.com".to_string()], "left out: kept");

    // Web app addresses: cleaned and checked.
    let body = |o: Value| json!({"name": "Yeni Ad", "registration": "open", "web_origins": o});
    let (st, _) = h.req("POST", "/api/admin/settings", &[("authorization", &auth)], Some(body(json!(["https://web.ornek.com/", "https://web.ornek.com", "http://10.0.0.5:8080"])))).await;
    assert_eq!(st, 200);
    assert_eq!(app.settings().web_origins, vec!["https://web.ornek.com".to_string(), "http://10.0.0.5:8080".to_string()]);
    for bad in ["web.ornek.com", "https://*.ornek.com", "https://ornek.com/yol"] {
        let (st, _) = h.req("POST", "/api/admin/settings", &[("authorization", &auth)], Some(body(json!([bad])))).await;
        assert_eq!(st, 400, "{bad}");
    }

    // Mail: an outside service; the password is not sent back, and an empty one keeps it.
    let smtp = json!({"mode": "smtp", "from_addr": "noreply@test.dev", "smtp": {"host": "127.0.0.1", "port": 2525, "username": "u", "password": "gizli", "security": "none", "from": ""}});
    let (st, e) = h.req("POST", "/api/admin/mail", &[("authorization", &auth)], Some(smtp.clone())).await;
    assert_eq!(st, 200, "{e}");
    let (_, m) = h.req("GET", "/api/admin/mail", &[("authorization", &auth)], None).await;
    assert_eq!(m["mail"]["smtp"]["password"], "");
    assert_eq!(m["mail"]["smtp"]["has_password"], true);
    let mut again = smtp.clone();
    again["smtp"]["password"] = json!("");
    h.req("POST", "/api/admin/mail", &[("authorization", &auth)], Some(again)).await;
    assert_eq!(app.settings().mail.smtp.unwrap().password, "gizli");
    // Nothing listens on 2525: the test mail fails and says why.
    let (_, t) = h.req("POST", "/api/admin/mail/test", &[("authorization", &auth)], Some(json!({"to": "x@test.dev"}))).await;
    assert_eq!(t["ok"], false);
    assert!(!t["error"].as_str().unwrap().is_empty());

    // Channels: delete one.
    let (st, _) = h.req("DELETE", "/api/admin/channels/%23duyurular", &[("authorization", &auth)], None).await;
    assert_eq!(st, 200);
    let (_, ch) = h.req("GET", "/api/admin/channels", &[("authorization", &auth)], None).await;
    assert_eq!(ch["channels"].as_array().unwrap().len(), 1);

    // The member can be removed; the owner cannot.
    let (st, _) = h.req("DELETE", &format!("/api/admin/users/{owner_id}"), &[("authorization", &auth)], None).await;
    assert_eq!(st, 400);
    let (st, _) = h.req("DELETE", &format!("/api/admin/users/{}", member.id), &[("authorization", &auth)], None).await;
    assert_eq!(st, 200);

    // After setup the root shows the public page.
    let (st, _) = h.req("GET", "/", &[], None).await;
    assert_eq!(st, 200);
}

#[tokio::test]
async fn web_app_and_cross_origin() {
    let dir = tempfile::tempdir().unwrap();
    let web = dir.path().join("web");
    std::fs::create_dir_all(web.join("assets")).unwrap();
    std::fs::write(web.join("index.html"), "<html>magnup web</html>").unwrap();
    std::fs::write(web.join("main.dart.js"), "console.log(1)").unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let cfg = Config {
        public_url: format!("http://{addr}"),
        data_dir: dir.path().to_path_buf(),
        skip_setup: true,
        web_dir: web.to_string_lossy().to_string(),
        ..Config::default()
    };
    let app = App::open(cfg).unwrap();
    let router = magnupd::router(app.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let c = reqwest::Client::new();
    let base = format!("http://{addr}");

    // The app at the root, its files, and app paths like invites fall back to it.
    let r = c.get(format!("{base}/")).send().await.unwrap();
    assert_eq!(r.headers()["cache-control"], "no-cache");
    assert_eq!(r.text().await.unwrap(), "<html>magnup web</html>");
    let r = c.get(format!("{base}/main.dart.js")).send().await.unwrap();
    assert_eq!(r.headers()["content-type"], "text/javascript");
    // Same file name every release: checked on every load, unchanged → 304.
    assert_eq!(r.headers()["cache-control"], "no-cache");
    let tag = r.headers()["etag"].to_str().unwrap().to_string();
    let r = c.get(format!("{base}/main.dart.js")).header("if-none-match", &tag).send().await.unwrap();
    assert_eq!(r.status(), 304);
    let r = c.get(format!("{base}/invite/ABC123")).send().await.unwrap();
    assert_eq!(r.text().await.unwrap(), "<html>magnup web</html>");
    let r = c.get(format!("{base}/../../etc/passwd")).send().await.unwrap();
    assert_eq!(r.text().await.unwrap(), "<html>magnup web</html>");
    // The panel lives at /dashboard.
    assert!(c.get(format!("{base}/dashboard")).send().await.unwrap().text().await.unwrap().contains("<html"));

    // app.magnup.com may upload (preflight), other sites get no CORS headers.
    let r = c.request(reqwest::Method::OPTIONS, format!("{base}/api/upload")).header("origin", "https://app.magnup.com").send().await.unwrap();
    assert_eq!(r.status(), 204);
    assert_eq!(r.headers()["access-control-allow-origin"], "https://app.magnup.com");
    let r = c.request(reqwest::Method::OPTIONS, format!("{base}/api/upload")).header("origin", "https://kotu.example").send().await.unwrap();
    assert!(r.headers().get("access-control-allow-origin").is_none());
    // A WebSocket from an unknown site is refused; without an origin (apps) it works.
    let r = c.get(format!("{base}/ws")).header("origin", "https://kotu.example").send().await.unwrap();
    assert_eq!(r.status(), 403);
    let ws = tokio_tungstenite::connect_async(format!("ws://{addr}/ws")).await;
    assert!(ws.is_ok());
}
