//! magnup-omni's e-mail channel with a real magnupd and fake IMAP and SMTP servers: a
//! customer's mail becomes a conversation (auto-replies do not), is marked seen, and the
//! agent's reply goes out by SMTP in the customer's thread; a note never does.

use serde_json::json;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

const OMNI: &str = "omni-test-token-0123456789abcdefghij";

#[derive(Default)]
struct Box_ {
    mails: Vec<(u32, Vec<u8>, bool)>,
    logins: Vec<String>,
}

/// Just enough IMAP for async-imap: LOGIN, SELECT, UID SEARCH UNSEEN, UID FETCH, UID STORE, LOGOUT.
async fn fake_imap(state: Arc<Mutex<Box_>>) -> u16 {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let (s, _) = l.accept().await.unwrap();
            let st = state.clone();
            tokio::spawn(async move {
                let (r, mut w) = s.into_split();
                let mut r = BufReader::new(r);
                w.write_all(b"* OK fake IMAP ready\r\n").await.unwrap();
                let mut line = String::new();
                loop {
                    line.clear();
                    if r.read_line(&mut line).await.unwrap_or(0) == 0 {
                        return;
                    }
                    let mut parts = line.trim_end().splitn(3, ' ');
                    let tag = parts.next().unwrap_or("").to_string();
                    let cmd = parts.next().unwrap_or("").to_ascii_uppercase();
                    let rest = parts.next().unwrap_or("").to_string();
                    let out = match cmd.as_str() {
                        "LOGIN" => {
                            st.lock().unwrap().logins.push(rest.clone());
                            format!("{tag} OK LOGIN completed\r\n")
                        }
                        "SELECT" => {
                            let n = st.lock().unwrap().mails.len();
                            format!("* {n} EXISTS\r\n* OK [UIDVALIDITY 7] ok\r\n{tag} OK [READ-WRITE] SELECT completed\r\n")
                        }
                        "UID" if rest.to_ascii_uppercase().starts_with("SEARCH") => {
                            let ids: Vec<String> = st.lock().unwrap().mails.iter().filter(|m| !m.2).map(|m| m.0.to_string()).collect();
                            format!("* SEARCH {}\r\n{tag} OK SEARCH completed\r\n", ids.join(" "))
                        }
                        "UID" if rest.to_ascii_uppercase().starts_with("FETCH") => {
                            let uid: u32 = rest.split_whitespace().nth(1).unwrap().parse().unwrap();
                            let (seq, m) = {
                                let g = st.lock().unwrap();
                                g.mails.iter().enumerate().find(|(_, m)| m.0 == uid).map(|(i, m)| (i + 1, m.1.clone())).unwrap()
                            };
                            let mut out = format!("* {seq} FETCH (UID {uid} RFC822.SIZE {} BODY[] {{{}}}\r\n", m.len(), m.len()).into_bytes();
                            out.extend_from_slice(&m);
                            out.extend_from_slice(format!(")\r\n{tag} OK FETCH completed\r\n").as_bytes());
                            w.write_all(&out).await.unwrap();
                            continue;
                        }
                        "UID" if rest.to_ascii_uppercase().starts_with("STORE") => {
                            let uid: u32 = rest.split_whitespace().nth(1).unwrap().parse().unwrap();
                            let seq = {
                                let mut g = st.lock().unwrap();
                                let seq = g.mails.iter().position(|m| m.0 == uid).unwrap() + 1;
                                g.mails[seq - 1].2 = true;
                                seq
                            };
                            format!("* {seq} FETCH (UID {uid} FLAGS (\\Seen))\r\n{tag} OK STORE completed\r\n")
                        }
                        "LOGOUT" => format!("* BYE\r\n{tag} OK LOGOUT completed\r\n"),
                        _ => format!("{tag} OK\r\n"),
                    };
                    if w.write_all(out.as_bytes()).await.is_err() {
                        return;
                    }
                }
            });
        }
    });
    port
}

/// Just enough SMTP for lettre (no TLS, no login: the tests' insecure mode).
async fn fake_smtp(sent: Arc<Mutex<Vec<String>>>) -> u16 {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let (s, _) = l.accept().await.unwrap();
            let sent = sent.clone();
            tokio::spawn(async move {
                let (r, mut w) = s.into_split();
                let mut r = BufReader::new(r);
                w.write_all(b"220 fake ESMTP\r\n").await.unwrap();
                let mut line = String::new();
                loop {
                    line.clear();
                    if r.read_line(&mut line).await.unwrap_or(0) == 0 {
                        return;
                    }
                    let up = line.to_ascii_uppercase();
                    if up.starts_with("EHLO") || up.starts_with("HELO") {
                        w.write_all(b"250-fake\r\n250 8BITMIME\r\n").await.unwrap();
                    } else if up.starts_with("DATA") {
                        w.write_all(b"354 go\r\n").await.unwrap();
                        let mut data = Vec::new();
                        loop {
                            let mut b = [0u8; 1];
                            if r.read_exact(&mut b).await.is_err() {
                                return;
                            }
                            data.push(b[0]);
                            if data.ends_with(b"\r\n.\r\n") {
                                break;
                            }
                        }
                        sent.lock().unwrap().push(String::from_utf8_lossy(&data).into_owned());
                        w.write_all(b"250 queued\r\n").await.unwrap();
                    } else if up.starts_with("QUIT") {
                        let _ = w.write_all(b"221 bye\r\n").await;
                        return;
                    } else {
                        w.write_all(b"250 ok\r\n").await.unwrap();
                    }
                }
            });
        }
    });
    port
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
async fn email_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let mut cfg = magnupd::Config { name: "Test".into(), data_dir: dir.path().to_path_buf(), skip_setup: true, ..Default::default() };
    cfg.support.enabled = true;
    cfg.support.omni_token = OMNI.into();
    let app = magnupd::App::open(cfg).unwrap();
    let base = serve(magnupd::omni::router(app.clone())).await;

    let mbox: Arc<Mutex<Box_>> = Default::default();
    mbox.lock().unwrap().mails.push((
        11,
        b"From: Ayse Kaya <ayse@example.com>\r\nTo: destek@dukkan.example.com\r\nSubject: Siparis 1042\r\nMessage-ID: <m1@example.com>\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nSiparisim nerede?\r\n\r\nOn Mon, 1 Jan 2026, Dukkan wrote:\r\n> eski mesaj\r\n".to_vec(),
        false,
    ));
    mbox.lock().unwrap().mails.push((12, b"From: ayse@example.com\r\nSubject: Out of office\r\nAuto-Submitted: auto-replied\r\nMessage-ID: <m2@example.com>\r\n\r\nizindeyim\r\n".to_vec(), false));
    let sent: Arc<Mutex<Vec<String>>> = Default::default();
    let imap = fake_imap(mbox.clone()).await;
    let smtp = fake_smtp(sent.clone()).await;

    let key = magnupd::support_secrets::key(dir.path()).unwrap();
    {
        let c = app.db.lock().unwrap();
        c.execute("INSERT INTO sp_workspaces (name, created) VALUES ('Dükkan', 1)", []).unwrap();
        c.execute("INSERT INTO sp_inboxes (workspace_id, kind, name, settings, created) VALUES (1, 'email', 'Dükkan Destek', '{\"address\":\"destek@dukkan.example.com\"}', 1)", []).unwrap();
        let id = c.last_insert_rowid();
        let sec = json!({"imap_host": "127.0.0.1", "imap_port": imap, "imap_user": "destek", "imap_pass": "parola 1",
                         "smtp_host": "127.0.0.1", "smtp_port": smtp, "smtp_user": "destek", "smtp_pass": "parola 2"});
        c.execute("UPDATE sp_inboxes SET secrets = ?1 WHERE id = ?2", rusqlite::params![magnupd::support_secrets::seal(&key, id, &sec), id]).unwrap();
    }
    let mut s = magnup_omni::Settings::new(base, OMNI);
    s.inbox_refresh = Duration::from_millis(300);
    s.outbox_every = Duration::from_millis(100);
    s.email_poll = Duration::from_millis(300);
    s.email_insecure = true;
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let runner = tokio::spawn(magnup_omni::run(s, async move {
        let _ = stop_rx.await;
    }));

    let q = |sql: &str| -> i64 { app.db.lock().unwrap().query_row(sql, [], |r| r.get(0)).unwrap() };
    until("both mails seen", || mbox.lock().unwrap().mails.iter().all(|m| m.2)).await;
    until("customer mail in", || q("SELECT COUNT(*) FROM sp_messages WHERE kind = 'in'") == 1).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(q("SELECT COUNT(*) FROM sp_messages WHERE kind = 'in'"), 1, "the auto-reply is not a customer");
    let (body, subject, ext): (String, String, String) = app
        .db
        .lock()
        .unwrap()
        .query_row("SELECT m.body, v.subject, m.external_id FROM sp_messages m JOIN sp_conversations v ON v.id = m.conversation_id", [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap();
    assert_eq!(body, "Siparisim nerede?", "the quoted history is cut");
    assert_eq!(subject, "Siparis 1042");
    assert_eq!(ext, "<m1@example.com>");
    assert!(mbox.lock().unwrap().logins[0].contains("destek"));
    let status: String = app.db.lock().unwrap().query_row("SELECT status FROM sp_inboxes", [], |r| r.get(0)).unwrap();
    assert!(status.contains("\"ok\":true") && status.contains("destek@dukkan.example.com"), "{status}");

    // A note, then a reply: only the reply is mailed, in the thread.
    {
        let c = app.db.lock().unwrap();
        c.execute("INSERT INTO sp_messages (workspace_id, conversation_id, inbox_id, kind, body, created) SELECT workspace_id, id, inbox_id, 'note', 'gizli iç not', 1 FROM sp_conversations", []).unwrap();
        c.execute("INSERT INTO sp_messages (workspace_id, conversation_id, inbox_id, kind, body, delivery, created) SELECT workspace_id, id, inbox_id, 'out', 'Kargoda, yarin sizde.', 'queued', 1 FROM sp_conversations", []).unwrap();
    }
    until("reply mailed", || !sent.lock().unwrap().is_empty()).await;
    let m = sent.lock().unwrap()[0].clone();
    assert!(m.contains("To: \"Ayse Kaya\" <ayse@example.com>") || m.contains("To: Ayse Kaya <ayse@example.com>"), "{m}");
    assert!(m.contains("Subject: Re: Siparis 1042"), "{m}");
    assert!(m.contains("In-Reply-To: <m1@example.com>") && m.contains("References: <m1@example.com>"), "{m}");
    assert!(m.contains("Kargoda, yarin sizde."), "{m}");
    assert!(!m.contains("parola"), "no secret in a mail");
    until("delivery recorded", || q("SELECT COUNT(*) FROM sp_messages WHERE kind = 'out' AND delivery = 'sent' AND external_id LIKE '<magnup.%@dukkan.example.com>'") == 1).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(sent.lock().unwrap().len(), 1, "the note was not mailed");

    let _ = stop_tx.send(());
    runner.await.unwrap();
}
