//! Photos and files through magnup-omni, with a real magnupd and stand-ins for Telegram and
//! Meta: what customers send arrives in the conversation, what agents send reaches the
//! channel in its own form, and nothing is fetched from an address Meta does not own.

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const OMNI: &str = "omni-test-token-0123456789abcdefghij";
const TG: &str = "123456789:AAEhBP0av28gGizcwRkPZbBy7S2x1yV6FqA";
/// (path, authorization, body as text)
type Calls = Arc<Mutex<Vec<(String, String, String)>>>;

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

async fn fake(State(c): State<Calls>, Path(path): Path<String>, h: HeaderMap, body: Bytes) -> (StatusCode, Json<Value>) {
    let auth = h.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let text = String::from_utf8_lossy(&body).to_string();
    c.lock().unwrap().push((path.clone(), auth, text.clone()));
    let host = format!("http://{}", h["host"].to_str().unwrap());
    let ok = |v: Value| (StatusCode::OK, Json(v));
    match path.as_str() {
        p if p.ends_with("/getMe") => ok(json!({"ok": true, "result": {"username": "dukkan_bot"}})),
        p if p.ends_with("/getUpdates") => {
            let from = serde_json::from_str::<Value>(&text).unwrap()["offset"].as_i64().unwrap_or(0);
            if from > 1 {
                tokio::time::sleep(Duration::from_millis(150)).await;
                return ok(json!({"ok": true, "result": []}));
            }
            ok(json!({"ok": true, "result": [{"update_id": 1, "message": {"message_id": 5, "chat": {"id": 42, "type": "private"}, "from": {"first_name": "Ali"},
                "document": {"file_id": "DOC1", "file_name": "dekont.pdf", "mime_type": "application/pdf"}}}]}))
        }
        p if p.ends_with("/getFile") => ok(json!({"ok": true, "result": {"file_path": "documents/file_1.pdf"}})),
        p if p.contains("/sendDocument") || p.contains("/sendPhoto") || p.contains("/sendMessage") => ok(json!({"ok": true, "result": {"message_id": 77}})),
        "v26.0/9988" => ok(json!({"url": format!("{host}/lookaside/9988"), "mime_type": "image/jpeg"})),
        "v26.0/6666" => ok(json!({"url": "http://169.254.169.254/latest/meta-data", "mime_type": "image/jpeg"})),
        p if p.ends_with("/media") => ok(json!({"id": "MEDIA7"})),
        p if p.ends_with("/messages") => ok(json!({"messages": [{"id": "wamid.OUT"}], "message_id": "mid.OUT"})),
        _ => ok(json!({"display_phone_number": "+90", "name": "Dükkan", "username": "dukkan"})),
    }
}

async fn bytes(State(c): State<Calls>, h: HeaderMap, uri: axum::http::Uri) -> &'static [u8] {
    c.lock().unwrap().push((uri.path().trim_start_matches('/').into(), h.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("").into(), String::new()));
    b"%PDF-1.4 icerik"
}

#[tokio::test]
async fn files_through_the_channels() {
    let dir = tempfile::tempdir().unwrap();
    let mut cfg = magnupd::Config { name: "Test".into(), data_dir: dir.path().to_path_buf(), skip_setup: true, ..Default::default() };
    cfg.support.enabled = true;
    cfg.support.omni_token = OMNI.into();
    let app = magnupd::App::open(cfg).unwrap();
    let base = serve(magnupd::omni::router(app.clone())).await;
    let calls: Calls = Default::default();
    let outside = serve(
        axum::Router::new()
            .route("/file/{bot}/documents/file_1.pdf", axum::routing::get(bytes))
            .route("/lookaside/{id}", axum::routing::get(bytes))
            .route("/{*path}", axum::routing::post(fake).get(fake))
            .with_state(calls.clone()),
    )
    .await;
    let key = magnupd::support_secrets::key(dir.path()).unwrap();
    let mut ids = vec![];
    {
        let c = app.db.lock().unwrap();
        c.execute("INSERT INTO sp_workspaces (name, created) VALUES ('Dükkan', 1)", []).unwrap();
        for (kind, cfg, sec) in [
            ("telegram", json!({}), json!({"token": TG})),
            ("whatsapp", json!({"phone_number_id": "111"}), json!({"access_token": "GOOD", "app_secret": "s"})),
            ("messenger", json!({"page_id": "222"}), json!({"page_token": "GOOD", "app_secret": "s"})),
        ] {
            c.execute("INSERT INTO sp_inboxes (workspace_id, kind, name, settings, created) VALUES (1, ?1, ?1, ?2, 1)", rusqlite::params![kind, cfg.to_string()]).unwrap();
            let id = c.last_insert_rowid();
            c.execute("UPDATE sp_inboxes SET secrets = ?1 WHERE id = ?2", rusqlite::params![magnupd::support_secrets::seal(&key, id, &sec), id]).unwrap();
            ids.push(id);
        }
    }
    let mut s = magnup_omni::Settings::new(base, OMNI);
    s.telegram_api = outside.clone();
    s.graph_api = outside.clone();
    s.instagram_api = outside.clone();
    s.inbox_refresh = Duration::from_millis(300);
    s.outbox_every = Duration::from_millis(100);
    s.poll_wait = 1;
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let runner = tokio::spawn(magnup_omni::run(s, async move {
        let _ = stopped.await;
    }));
    let q = |sql: &str| -> i64 { app.db.lock().unwrap().query_row(sql, [], |r| r.get(0)).unwrap() };

    // Telegram: the document is in the customer's message.
    until("telegram's file", || q("SELECT COUNT(*) FROM sp_files WHERE message_id IS NOT NULL") == 1).await;
    let (name, body): (String, String) = app.db.lock().unwrap().query_row("SELECT f.name, m.body FROM sp_files f JOIN sp_messages m ON m.id = f.message_id", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!((name.as_str(), body.as_str()), ("dekont.pdf", ""));

    // Meta: media named in a webhook are fetched, with the token; an address that is not
    // Meta's never is.
    use magnupd::api::support::{ingest, Inbound};
    for (ext, media) in [("w1", "9988"), ("w2", "6666")] {
        ingest(&app, &Inbound { inbox: ids[1], sender: "905551112233", external_id: Some(ext), text: "📎 [image]", media: vec![json!({"media": media, "kind": "image"})], ..Default::default() }).unwrap();
    }
    ingest(&app, &Inbound { inbox: ids[2], sender: "PSID1", external_id: Some("m1"), text: "bakın", media: vec![json!({"url": format!("{outside}/lookaside/5"), "kind": "file"})], ..Default::default() }).unwrap();
    until("meta's files", || q("SELECT COUNT(*) FROM sp_files WHERE message_id IS NOT NULL") == 3 && q("SELECT COUNT(*) FROM sp_media") == 0).await;
    assert_eq!(q("SELECT COUNT(*) FROM sp_messages WHERE external_id = 'w2' AND body = '📎 [image]'"), 1, "the stand-in stays for what was not fetched");
    {
        let g = calls.lock().unwrap();
        assert_eq!(g.iter().find(|c| c.0 == "lookaside/9988").unwrap().1, "Bearer GOOD");
        assert_eq!(g.iter().find(|c| c.0 == "lookaside/5").unwrap().1, "", "no token to an address from a webhook");
    }

    // Out: each channel's own form, after the words.
    let mut sent = vec![];
    for (i, inbox) in ids.iter().enumerate() {
        let f = magnupd::support_files::store(&app, &magnupd::support_files::New { ws: 1, inbox: None, owner: "u:1", name: "katalog.pdf", mime: "application/pdf" }, format!("%PDF {i}").as_bytes()).ok().unwrap();
        let c = app.db.lock().unwrap();
        c.execute(
            "INSERT INTO sp_messages (workspace_id, conversation_id, inbox_id, kind, body, delivery, created) SELECT 1, id, inbox_id, 'out', 'Buyurun', NULL, 1 FROM sp_conversations WHERE inbox_id = ?1 ORDER BY id LIMIT 1",
            [inbox],
        )
        .unwrap();
        let m = c.last_insert_rowid();
        assert!(magnupd::support_files::attach(&c, 1, *inbox, "u:1", &[f["id"].as_str().unwrap().to_string()], m).unwrap());
        c.execute("UPDATE sp_messages SET delivery = 'queued' WHERE id = ?1", [m]).unwrap();
        sent.push(m);
    }
    until("replies sent", || q("SELECT COUNT(*) FROM sp_messages WHERE kind = 'out' AND delivery = 'sent'") == 3).await;
    let g = calls.lock().unwrap().clone();
    let tg: Vec<_> = g.iter().filter(|c| c.0.contains("/send")).collect();
    assert!(tg[0].0.ends_with("sendMessage") && tg[1].0.ends_with("sendDocument"));
    assert!(tg[1].2.contains("katalog.pdf") && tg[1].2.contains("%PDF 0") && tg[1].2.contains("42"));
    let up = g.iter().find(|c| c.0 == "v26.0/111/media").unwrap();
    assert!(up.1 == "Bearer GOOD" && up.2.contains("%PDF 1") && up.2.contains("application/pdf"));
    let wa: Vec<Value> = g.iter().filter(|c| c.0 == "v26.0/111/messages").map(|c| serde_json::from_str(&c.2).unwrap()).collect();
    assert_eq!((&wa[0]["text"]["body"], &wa[1]["type"], &wa[1]["document"]), (&json!("Buyurun"), &json!("document"), &json!({"id": "MEDIA7", "filename": "katalog.pdf"})));
    let me: Vec<_> = g.iter().filter(|c| c.0 == "v26.0/me/messages").collect();
    assert!(me[1].2.contains("filedata") && me[1].2.contains("PSID1") && me[1].2.contains("%PDF 2"));
    let _ = stop.send(());
    runner.await.unwrap();
}
