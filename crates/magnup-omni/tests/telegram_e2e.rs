//! magnup-omni with a real magnupd (its internal API) and a fake Telegram: a customer's
//! message reaches the conversation, the agent's reply reaches the customer's chat, groups
//! and bots are ignored, a blocked bot fails the reply with Telegram's reason, a wrong
//! token is reported to the admins without the token in it.

use axum::extract::{Path, State};
use axum::Json;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const GOOD: &str = "123456789:AAEhBP0av28gGizcwRkPZbBy7S2x1yV6FqA";
const WRONG: &str = "987654321:ZZZhBP0av28gGizcwRkPZbBy7S2x1yV6Fzz";
const OMNI: &str = "omni-test-token-0123456789abcdefghij";

#[derive(Default)]
struct Fake {
    updates: Vec<Value>,
    sent: Vec<(String, String)>,
    paths: Vec<String>,
}

type F = Arc<Mutex<Fake>>;

async fn tg(State(f): State<F>, Path((bot, method)): Path<(String, String)>, Json(p): Json<Value>) -> (axum::http::StatusCode, Json<Value>) {
    use axum::http::StatusCode;
    f.lock().unwrap().paths.push(method.clone());
    if bot != format!("bot{GOOD}") {
        return (StatusCode::UNAUTHORIZED, Json(json!({"ok": false, "error_code": 401, "description": "Unauthorized"})));
    }
    match method.as_str() {
        "getMe" => (StatusCode::OK, Json(json!({"ok": true, "result": {"id": 1, "is_bot": true, "username": "dukkan_bot"}}))),
        "getUpdates" => {
            let offset = p["offset"].as_i64().unwrap_or(0);
            let ups: Vec<Value> = f.lock().unwrap().updates.iter().filter(|u| u["update_id"].as_i64().unwrap() >= offset).cloned().collect();
            if ups.is_empty() {
                tokio::time::sleep(Duration::from_millis(150)).await;
            }
            (StatusCode::OK, Json(json!({"ok": true, "result": ups})))
        }
        "sendMessage" => {
            let chat = p["chat_id"].as_str().map(str::to_string).unwrap_or_else(|| p["chat_id"].to_string());
            if chat == "43" {
                return (StatusCode::FORBIDDEN, Json(json!({"ok": false, "error_code": 403, "description": "Forbidden: bot was blocked by the user"})));
            }
            let mut g = f.lock().unwrap();
            g.sent.push((chat, p["text"].as_str().unwrap_or("").to_string()));
            let id = 100 + g.sent.len() as i64;
            (StatusCode::OK, Json(json!({"ok": true, "result": {"message_id": id}})))
        }
        _ => (StatusCode::NOT_FOUND, Json(json!({"ok": false, "description": "Not Found"}))),
    }
}

async fn serve(r: axum::Router) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let a = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, r).await.unwrap() });
    format!("http://{a}")
}

async fn until(what: &str, mut f: impl FnMut() -> bool) {
    for _ in 0..150 {
        if f() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("timed out: {what}");
}

fn update(id: i64, chat: i64, chat_type: &str, is_bot: bool, text: &str) -> Value {
    json!({"update_id": id, "message": {"message_id": id, "chat": {"id": chat, "type": chat_type}, "from": {"is_bot": is_bot, "first_name": "Ali"}, "text": text}})
}

#[tokio::test]
async fn telegram_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let mut cfg = magnupd::Config { name: "Test".into(), data_dir: dir.path().to_path_buf(), skip_setup: true, ..Default::default() };
    cfg.support.enabled = true;
    cfg.support.omni_token = OMNI.into();
    let app = magnupd::App::open(cfg).unwrap();
    let omni_base = serve(magnupd::omni::router(app.clone())).await;

    let fake: F = Default::default();
    {
        let mut g = fake.lock().unwrap();
        g.updates.push(update(1, 42, "private", false, "Merhaba, siparişim nerede?"));
        g.updates.push(update(2, -500, "group", false, "grup mesajı"));
        g.updates.push(update(3, 44, "private", true, "başka bir bot"));
    }
    let tg_base = serve(axum::Router::new().route("/{bot}/{method}", axum::routing::post(tg)).with_state(fake.clone())).await;

    // A workspace with a good and a wrong Telegram inbox (as the app's admin would make them).
    let key = magnupd::support_secrets::key(dir.path()).unwrap();
    let (good, wrong) = {
        let c = app.db.lock().unwrap();
        let now = magnupd::util::now_ms();
        c.execute("INSERT INTO sp_workspaces (name, created) VALUES ('Dükkan', ?1)", [now]).unwrap();
        let ws = c.last_insert_rowid();
        let mut ids = vec![];
        for (name, token) in [("TG", GOOD), ("Yanlış", WRONG)] {
            c.execute("INSERT INTO sp_inboxes (workspace_id, kind, name, created) VALUES (?1, 'telegram', ?2, ?3)", rusqlite::params![ws, name, now]).unwrap();
            let id = c.last_insert_rowid();
            let sealed = magnupd::support_secrets::seal(&key, id, &json!({"token": token}));
            c.execute("UPDATE sp_inboxes SET secrets = ?1 WHERE id = ?2", rusqlite::params![sealed, id]).unwrap();
            ids.push(id);
        }
        (ids[0], ids[1])
    };

    let mut s = magnup_omni::Settings::new(omni_base, OMNI);
    s.telegram_api = tg_base;
    s.inbox_refresh = Duration::from_millis(300);
    s.outbox_every = Duration::from_millis(100);
    s.poll_wait = 1;
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let runner = tokio::spawn(magnup_omni::run(s, async move {
        let _ = stop_rx.await;
    }));

    let q = |sql: &str| -> i64 { app.db.lock().unwrap().query_row(sql, [], |r| r.get(0)).unwrap() };
    // The customer's message arrives once; the group's and the bot's never.
    until("customer message", || q("SELECT COUNT(*) FROM sp_messages WHERE kind = 'in'") >= 1).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(q("SELECT COUNT(*) FROM sp_messages WHERE kind = 'in'"), 1);
    let (body, sender): (String, String) = app
        .db
        .lock()
        .unwrap()
        .query_row("SELECT m.body, i.external_id FROM sp_messages m JOIN sp_contact_ids i ON i.inbox_id = m.inbox_id WHERE m.kind = 'in'", [], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap();
    assert_eq!(body, "Merhaba, siparişim nerede?");
    assert_eq!(sender, "42");
    let status: String = app.db.lock().unwrap().query_row("SELECT status FROM sp_inboxes WHERE id = ?1", [good], |r| r.get(0)).unwrap();
    assert!(status.contains("dukkan_bot") && status.contains("\"ok\":true"), "{status}");

    // The wrong token: the admins see why, never the token.
    until("wrong token reported", || {
        let st: String = app.db.lock().unwrap().query_row("SELECT status FROM sp_inboxes WHERE id = ?1", [wrong], |r| r.get(0)).unwrap();
        st.contains("Unauthorized")
    })
    .await;
    let all: String = app.db.lock().unwrap().query_row("SELECT group_concat(status, '|') FROM sp_inboxes", [], |r| r.get(0)).unwrap();
    assert!(!all.contains("AAEhBP0av28") && !all.contains("ZZZhBP0av28"), "{all}");

    // The agent replies: it reaches chat 42, and the reply is marked sent with its id.
    let conv: i64 = q("SELECT id FROM sp_conversations");
    let reply = {
        let c = app.db.lock().unwrap();
        c.execute(
            "INSERT INTO sp_messages (workspace_id, conversation_id, inbox_id, kind, body, delivery, created) SELECT workspace_id, id, inbox_id, 'out', 'Kargoda, yarın sizde.', 'queued', 1 FROM sp_conversations WHERE id = ?1",
            [conv],
        )
        .unwrap();
        c.last_insert_rowid()
    };
    until("reply sent", || fake.lock().unwrap().sent.iter().any(|(c, t)| c == "42" && t == "Kargoda, yarın sizde.")).await;
    until("delivery recorded", || {
        app.db.lock().unwrap().query_row("SELECT delivery = 'sent' AND external_id = '42:101' FROM sp_messages WHERE id = ?1", [reply], |r| r.get::<_, bool>(0)).unwrap()
    })
    .await;

    // A note is never sent.
    app.db
        .lock()
        .unwrap()
        .execute("INSERT INTO sp_messages (workspace_id, conversation_id, inbox_id, kind, body, created) SELECT workspace_id, id, inbox_id, 'note', 'gizli iç not', 1 FROM sp_conversations WHERE id = ?1", [conv])
        .unwrap();

    // A customer who blocked the bot: the reply fails with Telegram's reason.
    {
        let mut g = fake.lock().unwrap();
        g.updates.push(update(4, 43, "private", false, "ben de yazdım"));
    }
    until("second customer", || q("SELECT COUNT(*) FROM sp_conversations") == 2).await;
    let conv2: i64 = q("SELECT MAX(id) FROM sp_conversations");
    let blocked = {
        let c = app.db.lock().unwrap();
        c.execute("INSERT INTO sp_messages (workspace_id, conversation_id, inbox_id, kind, body, delivery, created) SELECT workspace_id, id, inbox_id, 'out', 'Merhaba', 'queued', 1 FROM sp_conversations WHERE id = ?1", [conv2]).unwrap();
        c.last_insert_rowid()
    };
    until("failed with the reason", || {
        app.db
            .lock()
            .unwrap()
            .query_row("SELECT delivery = 'failed' AND error LIKE '%blocked by the user%' FROM sp_messages WHERE id = ?1", [blocked], |r| r.get::<_, bool>(0))
            .unwrap()
    })
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!fake.lock().unwrap().sent.iter().any(|(_, t)| t.contains("gizli iç not")), "a note went out");

    // The inbox turned off: its bot stops polling.
    app.db.lock().unwrap().execute("UPDATE sp_inboxes SET enabled = 0", []).unwrap();
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let before = fake.lock().unwrap().paths.len();
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(fake.lock().unwrap().paths.len(), before, "still polling a turned-off inbox");

    let _ = stop_tx.send(());
    runner.await.unwrap();
}
