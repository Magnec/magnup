//! 4.2.3 (docs/BILDIRIMLER-4-2-3.md, PROTOCOL §40): a browser registers a Web Push
//! subscription; messages and calls reach it while its tab is closed, encrypted for it
//! (RFC 8291) and signed with the server's VAPID key (RFC 8292).

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes128Gcm, Nonce};
use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use hkdf::Hkdf;
use magnupd::{App, Config};
use p256::elliptic_curve::sec1::ToEncodedPoint;
use p256::{PublicKey, SecretKey};
use serde_json::{json, Value};
use sha2::Sha256;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

struct Srv {
    app: Arc<App>,
    base: String,
    _dir: tempfile::TempDir,
}

async fn start() -> Srv {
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
    // Local push targets need the development switch.
    cfg.bots.allow_private_hosts = true;
    cfg.voice.public_ip = "127.0.0.1".into();
    cfg.voice.udp_port = 0;
    let app = App::open(cfg).unwrap();
    magnupd::voice::start(&app).await;
    let router = magnupd::router(app.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    Srv { app, base: format!("http://{addr}"), _dir: dir }
}

struct Peer {
    ws: Ws,
    next: u64,
}

impl Peer {
    async fn call(&mut self, m: &str, p: Value) -> Value {
        self.next += 1;
        let id = self.next;
        self.ws.send(Message::Text(json!({"id": id, "m": m, "p": p}).to_string().into())).await.unwrap();
        loop {
            let msg = tokio::time::timeout(Duration::from_secs(10), self.ws.next()).await.expect("timeout").expect("closed").unwrap();
            if let Message::Text(t) = msg {
                let f: Value = serde_json::from_str(t.as_str()).unwrap();
                if f["re"] == id {
                    return f;
                }
            }
        }
    }
    async fn ok(&mut self, m: &str, p: Value) -> Value {
        let r = self.call(m, p.clone()).await;
        assert_eq!(r["ok"], true, "{m} {p}: {r}");
        r["r"].clone()
    }
    async fn code(&mut self, m: &str, p: Value) -> String {
        let r = self.call(m, p.clone()).await;
        assert_eq!(r["ok"], false, "{m} {p}: {r}");
        r["err"]["code"].as_str().unwrap().to_string()
    }
}

async fn login(s: &Srv, name: &str) -> Peer {
    let (ws, _) = tokio_tungstenite::connect_async(s.base.replace("http://", "ws://") + "/ws").await.unwrap();
    let mut p = Peer { ws, next: 0 };
    p.ok("hello", json!({"protocol": "magnup/1"})).await;
    let email = format!("{name}@t.dev");
    p.ok("auth.register", json!({"username": name, "email": email, "password": "parola123"})).await;
    let code = s.app.mailer().last_code(&email).unwrap();
    p.ok("auth.verify", json!({"username": name, "code": code})).await;
    p
}

/// What reached the fake push service: path, headers, raw body.
type Hits = Arc<Mutex<Vec<(String, axum::http::HeaderMap, Vec<u8>)>>>;

async fn fake_push_service() -> (String, Hits) {
    use axum::{extract::State, http::Uri, routing::post};
    let hits: Hits = Default::default();
    async fn hit(State(h): State<Hits>, uri: Uri, headers: axum::http::HeaderMap, body: axum::body::Bytes) -> axum::http::StatusCode {
        h.lock().unwrap().push((uri.path().to_string(), headers, body.to_vec()));
        axum::http::StatusCode::CREATED
    }
    let r = axum::Router::new().route("/{*p}", post(hit)).with_state(hits.clone());
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, r).await.unwrap() });
    (format!("http://{addr}"), hits)
}

async fn wait_for(h: &Hits, n: usize) {
    for _ in 0..200 {
        if h.lock().unwrap().len() >= n {
            return;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    panic!("expected {n} pushes, got {}", h.lock().unwrap().len());
}

fn b64(b: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

fn unb64(s: &str) -> Vec<u8> {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(s.trim_end_matches('=')).unwrap()
}

/// Decrypts as the browser does (RFC 8291).
fn decrypt(ua: &SecretKey, auth: &[u8], body: &[u8]) -> Value {
    let salt = &body[..16];
    let idlen = body[20] as usize;
    let as_pub = PublicKey::from_sec1_bytes(&body[21..21 + idlen]).unwrap();
    let ct = &body[21 + idlen..];
    let shared = p256::ecdh::diffie_hellman(ua.to_nonzero_scalar(), as_pub.as_affine());
    let mut info = b"WebPush: info\0".to_vec();
    info.extend_from_slice(ua.public_key().to_encoded_point(false).as_bytes());
    info.extend_from_slice(as_pub.to_encoded_point(false).as_bytes());
    let mut ikm = [0u8; 32];
    Hkdf::<Sha256>::new(Some(auth), shared.raw_secret_bytes()).expand(&info, &mut ikm).unwrap();
    let hk = Hkdf::<Sha256>::new(Some(salt), &ikm);
    let (mut cek, mut nonce) = ([0u8; 16], [0u8; 12]);
    hk.expand(b"Content-Encoding: aes128gcm\0", &mut cek).unwrap();
    hk.expand(b"Content-Encoding: nonce\0", &mut nonce).unwrap();
    let mut p = Aes128Gcm::new_from_slice(&cek).unwrap().decrypt(Nonce::from_slice(&nonce), ct).unwrap();
    assert_eq!(p.pop(), Some(2));
    serde_json::from_slice(&p).unwrap()
}

/// The VAPID header checks under the key `push.vapid` gave, for the push service's origin.
fn check_vapid(h: &axum::http::HeaderMap, vapid_pub: &str, origin: &str) {
    use p256::ecdsa::signature::Verifier;
    let a = h.get("authorization").unwrap().to_str().unwrap();
    let rest = a.strip_prefix("vapid t=").unwrap();
    let (jwt, k) = rest.split_once(", k=").unwrap();
    assert_eq!(k, vapid_pub);
    let parts: Vec<&str> = jwt.split('.').collect();
    let claims: Value = serde_json::from_slice(&unb64(parts[1])).unwrap();
    assert_eq!(claims["aud"], origin);
    let vk = p256::ecdsa::VerifyingKey::from_sec1_bytes(&unb64(vapid_pub)).unwrap();
    let sig = p256::ecdsa::Signature::from_slice(&unb64(parts[2])).unwrap();
    vk.verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &sig).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn browsers_get_messages_and_calls_by_web_push() {
    let s = start().await;
    let (fake, hits) = fake_push_service().await;
    let mut ayse = login(&s, "ayse").await;
    let mut burak = login(&s, "burak").await;

    let vapid = burak.ok("push.vapid", json!({})).await["key"].as_str().unwrap().to_string();
    assert_eq!(unb64(&vapid).len(), 65, "an uncompressed P-256 point");
    assert_eq!(burak.ok("push.vapid", json!({})).await["key"], vapid.as_str(), "the same key every time");

    let ua = SecretKey::random(&mut p256::elliptic_curve::rand_core::OsRng);
    let auth = [9u8; 16];
    let p256dh = b64(ua.public_key().to_encoded_point(false).as_bytes());
    // Keys are required for a browser.
    assert_eq!(burak.code("push.register", json!({"kind": "webpush", "target": format!("{fake}/wp/burak")})).await, "bad_request");
    assert_eq!(burak.code("push.register", json!({"kind": "webpush", "target": "http://kotu.example/x", "p256dh": p256dh, "auth": b64(&auth)})).await, "bad_request");
    let call_key = b64(&[5u8; 32]);
    let r = burak
        .ok("push.register", json!({"kind": "webpush", "target": format!("{fake}/wp/burak"), "p256dh": p256dh, "auth": b64(&auth), "device": "Web", "call_key": call_key}))
        .await;
    assert_eq!(r["call_push"], "ok");
    assert_eq!(r["call_mac"], true);
    drop(burak); // the tab is closed
    tokio::time::sleep(Duration::from_millis(200)).await;

    // A private message: its own push with the text, encrypted for the browser.
    ayse.ok("msg.send", json!({"target": "@burak", "text": "akşam 8'de?"})).await;
    wait_for(&hits, 1).await;
    let (path, h, body) = hits.lock().unwrap()[0].clone();
    assert_eq!(path, "/wp/burak");
    assert_eq!(h.get("content-encoding").unwrap(), "aes128gcm");
    assert_eq!(h.get("urgency").unwrap(), "high");
    assert!(h.get("topic").is_some());
    assert!(!String::from_utf8_lossy(&body).contains("akşam"));
    check_vapid(&h, &vapid, &fake);
    let m = decrypt(&ua, &auth, &body);
    assert_eq!(m["type"], "msg");
    assert_eq!(m["target"], "@ayse");
    assert_eq!(m["dm"], true);
    assert_eq!(m["from"], "ayse");
    assert_eq!(m["text"], "akşam 8'de?");
    assert!(m["id"].as_i64().is_some());
    assert_eq!(m["server_name"], "Test");

    // A second one right away is not held back (each push carries its message).
    ayse.ok("msg.send", json!({"target": "@burak", "text": "cevap ver"})).await;
    wait_for(&hits, 2).await;
    let m = decrypt(&ua, &auth, &hits.lock().unwrap()[1].2);
    assert_eq!(m["text"], "cevap ver");
    // Nothing is queued for a browser: it never fetches.
    let queued: i64 = s.app.db.lock().unwrap().query_row("SELECT COUNT(*) FROM push_pending", [], |r| r.get(0)).unwrap();
    assert_eq!(queued, 0);

    // A call rings the browser, with its mac and its words; the end follows.
    let r = ayse.ok("call.start", json!({"user": "burak", "video": true})).await;
    assert_eq!(r["push"], true);
    let id = r["id"].as_u64().unwrap();
    wait_for(&hits, 3).await;
    let (_, h, body) = hits.lock().unwrap()[2].clone();
    assert_eq!(h.get("ttl").unwrap(), "60");
    assert_eq!(h.get("topic").unwrap().to_str().unwrap(), format!("call{id}"));
    let c = decrypt(&ua, &auth, &body);
    assert_eq!(c["type"], "call");
    assert_eq!(c["call_id"], id.to_string());
    assert_eq!(c["from"], "ayse");
    assert_eq!(c["video"], "true");
    let want = magnupd::api::push::call_mac(&call_key, &c).unwrap();
    assert_eq!(c["mac"], want.as_str());
    // The words in the account's language (Turkish by default).
    assert_eq!(c["l"]["title"], "ayse arıyor");
    assert!(c["l"]["body"].as_str().unwrap().starts_with("Görüntülü arama"));
    assert_eq!(c["l"]["answer"], "Cevapla");
    assert_eq!(c["l"]["missed"], "Cevapsız arama: ayse");
    ayse.ok("call.end", json!({"id": id})).await;
    wait_for(&hits, 4).await;
    let e = decrypt(&ua, &auth, &hits.lock().unwrap()[3].2);
    assert_eq!(e["type"], "call_end");
    assert_eq!(e["reason"], "cancelled");
    assert_eq!(e["call_id"], id.to_string());
}
