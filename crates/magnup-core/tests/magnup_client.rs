//! The core's Magnup transport against a real magnupd.

use magnup_core::{CoreEvent, CoreEventKind, MagnupConfig, MagnupEvent, Manager, Secrets};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedReceiver;

async fn server() -> (std::sync::Arc<magnupd::App>, String, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let cfg = magnupd::Config {
        public_url: format!("http://{addr}"),
        data_dir: dir.path().to_path_buf(),
        registration: "invite".into(),
        skip_setup: true,
        ..magnupd::Config::default()
    };
    let app = magnupd::App::open(cfg).unwrap();
    let router = magnupd::router(app.clone());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (app, format!("http://{addr}"), dir)
}

/// Next Magnup event matching `pred`.
async fn wait(rx: &mut UnboundedReceiver<CoreEvent>, pred: impl Fn(&MagnupEvent) -> bool) -> MagnupEvent {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let ev = rx.recv().await.expect("events");
            if let CoreEventKind::Magnup(m) = ev.kind {
                if pred(&m) {
                    return m;
                }
            }
        }
    })
    .await
    .expect("timed out")
}

async fn reply(rx: &mut UnboundedReceiver<CoreEvent>, req: u64) -> (bool, Value, Value) {
    match wait(rx, |e| matches!(e, MagnupEvent::Reply { req: r, .. } if *r == req)).await {
        MagnupEvent::Reply { ok, r, err, .. } => (ok, r, err),
        _ => unreachable!(),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn register_chat_upload_and_resume() {
    let (app, base, _dir) = server().await;
    let invite = {
        let code = magnupd::util::new_invite_code();
        let now = magnupd::util::now_ms();
        magnupd::db::insert_invite(&app.db.lock().unwrap(), &code, None, 1, now + 3_600_000, now).unwrap();
        code
    };

    let (mut m, mut rx) = Manager::new(None).unwrap();
    let id = m.add_magnup_account("Test", MagnupConfig { server: base.clone(), username: String::new() }, true).unwrap();
    m.connect(id, Secrets::default());

    // No token yet: the server info arrives, then the app is told to show the login screen.
    let hello = wait(&mut rx, |e| matches!(e, MagnupEvent::Server { ev, .. } if ev == "hello")).await;
    let MagnupEvent::Server { d, .. } = hello else { unreachable!() };
    assert_eq!(d["server"]["registration"], "invite");
    wait(&mut rx, |e| matches!(e, MagnupEvent::AuthRequired { .. })).await;

    m.magnup_request(id, 1, "auth.register", json!({"username": "Mavis", "email": "m@t.dev", "password": "parola123", "invite": invite}));
    assert!(reply(&mut rx, 1).await.0);
    let code = app.mailer().last_code("m@t.dev").unwrap();
    m.magnup_request(id, 2, "auth.verify", json!({"username": "Mavis", "code": code, "device": "test"}));
    let token = match wait(&mut rx, |e| matches!(e, MagnupEvent::Token { .. })).await {
        MagnupEvent::Token { token: Some(t) } => t,
        other => panic!("{other:?}"),
    };
    let (ok, r, _) = reply(&mut rx, 2).await;
    assert!(ok);
    assert_eq!(r["user"]["username"], "Mavis");
    wait(&mut rx, |e| matches!(e, MagnupEvent::Server { ev, .. } if ev == "ready")).await;

    m.magnup_request(id, 3, "msg.send", json!({"target": "#genel", "text": "merhaba"}));
    let (ok, r, _) = reply(&mut rx, 3).await;
    assert!(ok);
    assert_eq!(r["message"]["text"], "merhaba");

    // Upload over the core's own HTTP client.
    let file = std::env::temp_dir().join(format!("magnup-test-{}.txt", std::process::id()));
    std::fs::write(&file, "dosya içeriği").unwrap();
    m.magnup_upload(id, 4, file.to_str().unwrap(), "file");
    let (ok, r, err) = reply(&mut rx, 4).await;
    assert!(ok, "{err}");
    assert_eq!(r["attachment"]["size"], "dosya içeriği".len());
    assert_eq!(r["attachment"]["mime"], "text/plain");
    let _ = std::fs::remove_file(&file);

    // Errors come back as replies too.
    m.magnup_request(id, 5, "channel.join", json!({"name": "geçersiz"}));
    let (ok, _, err) = reply(&mut rx, 5).await;
    assert!(!ok);
    assert_eq!(err["code"], "bad_request");

    // A second manager resumes with the token: no login screen, straight to ready.
    m.disconnect(id);
    let (mut m2, mut rx2) = Manager::new(None).unwrap();
    let id2 = m2.add_magnup_account("Test", MagnupConfig { server: base.clone(), username: "Mavis".into() }, true).unwrap();
    m2.connect(id2, Secrets { token: Some(token.clone()), ..Default::default() });
    let ready = wait(&mut rx2, |e| matches!(e, MagnupEvent::Server { ev, .. } if ev == "ready" ) || matches!(e, MagnupEvent::AuthRequired { .. })).await;
    let MagnupEvent::Server { d, .. } = ready else { panic!("resume failed: {ready:?}") };
    assert_eq!(d["user"]["username"], "Mavis");
    m2.magnup_request(id2, 1, "msg.history", json!({"target": "#genel"}));
    let (_, r, _) = reply(&mut rx2, 1).await;
    assert_eq!(r["messages"][0]["text"], "merhaba");

    // Logout clears the token.
    m2.magnup_request(id2, 2, "auth.logout", json!({}));
    assert!(matches!(wait(&mut rx2, |e| matches!(e, MagnupEvent::Token { .. })).await, MagnupEvent::Token { token: None }));

    // Offline requests fail at once.
    m2.disconnect(id2);
    m2.magnup_request(id2, 3, "msg.send", json!({}));
    let (ok, _, err) = reply(&mut rx2, 3).await;
    assert!(!ok);
    assert_eq!(err["code"], "offline");
}
