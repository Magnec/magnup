//! magnup-omni sending through a fake Meta Graph API with a real magnupd: the right address,
//! token in the header, the right body per channel, Meta's id recorded, the 24-hour window
//! and a bad token reported.

use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::Json;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const OMNI: &str = "omni-test-token-0123456789abcdefghij";
type Calls = Arc<Mutex<Vec<(String, String, Value)>>>;

async fn graph(State(c): State<Calls>, Path(path): Path<String>, headers: HeaderMap, body: Option<Json<Value>>) -> (axum::http::StatusCode, Json<Value>) {
    use axum::http::StatusCode;
    let auth = headers.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let body = body.map(|b| b.0).unwrap_or(Value::Null);
    c.lock().unwrap().push((path.clone(), auth.clone(), body.clone()));
    if auth != "Bearer GOOD" {
        return (StatusCode::UNAUTHORIZED, Json(json!({"error": {"message": "Invalid OAuth access token.", "code": 190}})));
    }
    if body["to"] == "905550000000" {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": {"message": "Re-engagement message", "code": 131047}})));
    }
    if path.ends_with("/message_templates") {
        return (StatusCode::OK, Json(json!({"data": [
            {"name": "siparis_durumu", "language": "tr", "status": "APPROVED", "components": [{"type": "HEADER", "text": "Dükkan"}, {"type": "BODY", "text": "Merhaba {{1}}, siparişiniz yolda."}]},
            {"name": "reddedilen", "language": "tr", "status": "REJECTED", "components": [{"type": "BODY", "text": "x"}]}
        ]})));
    }
    if path.ends_with("/messages") {
        return (StatusCode::OK, Json(json!({"messaging_product": "whatsapp", "messages": [{"id": "wamid.SENT"}], "message_id": "mid.SENT", "recipient_id": "x"})));
    }
    (StatusCode::OK, Json(json!({"display_phone_number": "+90 555 000 00 00", "name": "Dükkan", "username": "dukkan"})))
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

#[tokio::test]
async fn meta_sending() {
    let dir = tempfile::tempdir().unwrap();
    let mut cfg = magnupd::Config { name: "Test".into(), data_dir: dir.path().to_path_buf(), skip_setup: true, ..Default::default() };
    cfg.support.enabled = true;
    cfg.support.omni_token = OMNI.into();
    let app = magnupd::App::open(cfg).unwrap();
    let base = serve(magnupd::omni::router(app.clone())).await;
    let calls: Calls = Default::default();
    let fake = serve(axum::Router::new().route("/{*path}", axum::routing::post(graph).get(graph)).with_state(calls.clone())).await;

    let key = magnupd::support_secrets::key(dir.path()).unwrap();
    // (kind, config, secrets, customer id)
    let setups = [
        ("whatsapp", json!({"phone_number_id": "111", "waba_id": "999"}), json!({"access_token": "GOOD", "app_secret": "s"}), "905551112233"),
        ("messenger", json!({"page_id": "222"}), json!({"page_token": "GOOD", "app_secret": "s"}), "PSID1"),
        ("instagram", json!({"ig_id": "333"}), json!({"access_token": "GOOD", "app_secret": "s"}), "IGSID1"),
        ("whatsapp", json!({"phone_number_id": "444"}), json!({"access_token": "BAD", "app_secret": "s"}), "905559999999"),
        ("whatsapp", json!({"phone_number_id": "111"}), json!({"access_token": "GOOD", "app_secret": "s"}), "905550000000"),
    ];
    let mut replies = vec![];
    {
        let c = app.db.lock().unwrap();
        c.execute("INSERT INTO sp_workspaces (name, created) VALUES ('Dükkan', 1)", []).unwrap();
        for (kind, config, secrets, customer) in &setups {
            c.execute("INSERT INTO sp_inboxes (workspace_id, kind, name, settings, created) VALUES (1, ?1, ?1, ?2, 1)", rusqlite::params![kind, config.to_string()]).unwrap();
            let inbox = c.last_insert_rowid();
            c.execute("UPDATE sp_inboxes SET secrets = ?1 WHERE id = ?2", rusqlite::params![magnupd::support_secrets::seal(&key, inbox, secrets), inbox]).unwrap();
            c.execute("INSERT INTO sp_contacts (workspace_id, name, created, updated) VALUES (1, 'M', 1, 1)", []).unwrap();
            let contact = c.last_insert_rowid();
            c.execute("INSERT INTO sp_contact_ids (workspace_id, contact_id, inbox_id, external_id) VALUES (1, ?1, ?2, ?3)", rusqlite::params![contact, inbox, customer]).unwrap();
            c.execute("INSERT INTO sp_conversations (workspace_id, inbox_id, contact_id, created, updated) VALUES (1, ?1, ?2, 1, 1)", rusqlite::params![inbox, contact]).unwrap();
            let conv = c.last_insert_rowid();
            let text = if *kind == "instagram" { "ş".repeat(600) } else { "Merhaba".to_string() };
            c.execute("INSERT INTO sp_messages (workspace_id, conversation_id, inbox_id, kind, body, delivery, created) VALUES (1, ?1, ?2, 'out', ?3, 'queued', 1)", rusqlite::params![conv, inbox, text]).unwrap();
            replies.push(c.last_insert_rowid());
            if replies.len() == 1 {
                // A template reply in the first WhatsApp conversation too.
                c.execute(
                    "INSERT INTO sp_messages (workspace_id, conversation_id, inbox_id, kind, body, delivery, created, template) VALUES (1, ?1, ?2, 'out', 'Merhaba Ayşe, siparişiniz yolda.', 'queued', 1, ?3)",
                    rusqlite::params![conv, inbox, json!({"name": "siparis_durumu", "language": "tr", "params": ["Ayşe"]}).to_string()],
                )
                .unwrap();
            }
        }
    }
    let mut s = magnup_omni::Settings::new(base, OMNI);
    s.graph_api = fake.clone();
    s.instagram_api = format!("{fake}/ig");
    s.inbox_refresh = Duration::from_millis(300);
    s.outbox_every = Duration::from_millis(100);
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let runner = tokio::spawn(magnup_omni::run(s, async move {
        let _ = stop_rx.await;
    }));

    let state = |id: i64| -> (Option<String>, Option<String>, Option<String>) {
        app.db.lock().unwrap().query_row("SELECT delivery, external_id, error FROM sp_messages WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap()
    };
    until("all reported", || replies.iter().all(|id| matches!(state(*id).0.as_deref(), Some("sent") | Some("failed")))).await;
    assert_eq!(state(replies[0]), (Some("sent".into()), Some("wamid.SENT".into()), None));
    assert_eq!(state(replies[1]).1.as_deref(), Some("mid.SENT"));
    assert_eq!(state(replies[2]).0.as_deref(), Some("sent"));
    assert_eq!(state(replies[3]).0.as_deref(), Some("failed"));
    assert!(state(replies[3]).2.unwrap().contains("Invalid OAuth"));
    assert_eq!(state(replies[4]), (Some("failed".into()), None, Some("window_closed".into())));

    let calls = calls.lock().unwrap().clone();
    let sends: Vec<&(String, String, Value)> = calls.iter().filter(|c| c.0.ends_with("/messages")).collect();
    let wa = sends.iter().find(|c| c.0 == "v26.0/111/messages" && c.2["to"] == "905551112233").unwrap();
    assert_eq!(wa.2, json!({"messaging_product": "whatsapp", "recipient_type": "individual", "to": "905551112233", "type": "text", "text": {"body": "Merhaba"}}));
    let ms = sends.iter().find(|c| c.0 == "v26.0/me/messages").unwrap();
    assert_eq!(ms.2, json!({"recipient": {"id": "PSID1"}, "messaging_type": "RESPONSE", "message": {"text": "Merhaba"}}));
    // Instagram: 600 two-byte characters go in two messages of at most 1000 bytes.
    let ig: Vec<_> = sends.iter().filter(|c| c.0 == "ig/v26.0/333/messages").collect();
    assert_eq!(ig.len(), 2);
    assert!(ig.iter().all(|c| c.2["message"]["text"].as_str().unwrap().len() <= 1000));
    // Tokens only in the header, never in an address.
    assert!(calls.iter().all(|c| !c.0.contains("GOOD") && !c.0.contains("BAD")));
    // The template went in Meta's form.
    let tpl = sends.iter().find(|c| c.2["type"] == "template").expect("a template was sent");
    assert_eq!(tpl.2, json!({"messaging_product": "whatsapp", "recipient_type": "individual", "to": "905551112233", "type": "template",
        "template": {"name": "siparis_durumu", "language": {"code": "tr"}, "components": [{"type": "body", "parameters": [{"type": "text", "text": "Ayşe"}]}]}}));
    // Only the approved template is kept.
    until("templates stored", || {
        app.db.lock().unwrap().query_row("SELECT templates FROM sp_inboxes WHERE id = 1", [], |r| r.get::<_, String>(0)).unwrap().contains("siparis_durumu")
    })
    .await;
    let stored: String = app.db.lock().unwrap().query_row("SELECT templates FROM sp_inboxes WHERE id = 1", [], |r| r.get(0)).unwrap();
    assert!(!stored.contains("reddedilen"), "{stored}");
    assert!(stored.contains("\"params\":1"), "{stored}");
    // The bad token is reported to the admins.
    until("bad token status", || {
        app.db.lock().unwrap().query_row("SELECT status FROM sp_inboxes WHERE id = 4", [], |r| r.get::<_, String>(0)).unwrap().contains("Invalid OAuth")
    })
    .await;

    let _ = stop_tx.send(());
    runner.await.unwrap();
}
