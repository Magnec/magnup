//! End-to-end tests of the IRC client against the fake server in `common`.

mod common;

use std::time::Duration;

use common::{MockServer, SASL_ACCOUNT, SASL_PASSWORD};
use magnup_irc::{connect, ConnectError, Event, MessageKind, Role, SaslConfig, ServerConfig};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;

fn config(server: &MockServer, nick: &str, tls: bool) -> ServerConfig {
    let mut c = ServerConfig::new("localhost", nick);
    c.port = server.addr.port();
    c.tls = tls;
    c.tls_insecure = tls;
    c
}

/// Waits for the first event matching `pred`, failing after 5 seconds.
async fn wait_for(rx: &mut UnboundedReceiver<Event>, what: &str, pred: impl Fn(&Event) -> bool) -> Event {
    let deadline = Duration::from_secs(5);
    timeout(deadline, async {
        loop {
            match rx.recv().await {
                Some(e) if pred(&e) => return e,
                Some(_) => continue,
                None => panic!("event stream closed while waiting for: {what}"),
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timed out waiting for: {what}"))
}

#[tokio::test]
async fn two_clients_chat_in_a_channel() {
    let server = MockServer::start(false).await;

    let mut a_cfg = config(&server, "Kaptan", false);
    a_cfg.autojoin = vec!["#test".into()];
    a_cfg.sasl = Some(SaslConfig::plain(SASL_ACCOUNT, SASL_PASSWORD));
    let (a, mut a_rx) = connect(a_cfg).await.unwrap();
    let reg = wait_for(&mut a_rx, "A registered", |e| matches!(e, Event::Registered { .. })).await;
    assert_eq!(
        reg,
        Event::Registered {
            nick: "Kaptan".into(),
            network: None
        }
    );
    wait_for(&mut a_rx, "A joined", |e| {
        matches!(e, Event::Join { is_self: true, .. })
    })
    .await;
    wait_for(
        &mut a_rx,
        "A topic",
        |e| matches!(e, Event::Topic { topic: Some(t), .. } if t == "Test kanalı"),
    )
    .await;

    let mut b_cfg = config(&server, "Ruzgar", false);
    b_cfg.autojoin = vec!["#test".into()];
    let (b, mut b_rx) = connect(b_cfg).await.unwrap();
    wait_for(&mut b_rx, "B joined", |e| {
        matches!(e, Event::Join { is_self: true, .. })
    })
    .await;
    let members = wait_for(&mut b_rx, "B member list", |e| matches!(e, Event::Members { .. })).await;
    let Event::Members { members, .. } = members else {
        unreachable!()
    };
    assert_eq!(members.len(), 2);
    assert_eq!(members[0].nick, "Kaptan");
    assert_eq!(members[0].role, Role::Aop);

    wait_for(
        &mut a_rx,
        "A sees B join",
        |e| matches!(e, Event::Join { nick, is_self: false, .. } if nick == "Ruzgar"),
    )
    .await;

    // B speaks, A hears it; B gets its own message back through echo-message.
    assert!(b.privmsg("#test", "Selam herkese! ğüşıöç"));
    let got = wait_for(&mut a_rx, "A gets message", |e| matches!(e, Event::Message { .. })).await;
    match got {
        Event::Message {
            buffer,
            from,
            text,
            kind,
            is_self,
            ..
        } => {
            assert_eq!(buffer, "#test");
            assert_eq!(from, "Ruzgar");
            assert_eq!(text, "Selam herkese! ğüşıöç");
            assert_eq!(kind, MessageKind::Privmsg);
            assert!(!is_self);
        }
        _ => unreachable!(),
    }
    let echo = wait_for(&mut b_rx, "B echo", |e| {
        matches!(e, Event::Message { is_self: true, .. })
    })
    .await;
    assert!(matches!(
        echo,
        Event::Message {
            server_time: Some(_),
            ..
        }
    ));

    // Private message and /me.
    assert!(a.privmsg("Ruzgar", "özel mesaj"));
    let pm = wait_for(&mut b_rx, "B gets PM", |e| {
        matches!(e, Event::Message { is_self: false, .. })
    })
    .await;
    assert!(matches!(pm, Event::Message { buffer, .. } if buffer == "Kaptan"));
    assert!(a.action("#test", "el sallar"));
    let act = wait_for(&mut b_rx, "B gets action", |e| {
        matches!(
            e,
            Event::Message {
                kind: MessageKind::Action,
                ..
            }
        )
    })
    .await;
    assert!(matches!(act, Event::Message { text, .. } if text == "el sallar"));

    // State snapshot is consistent.
    let st = a.state();
    assert_eq!(st.member_list("#test").len(), 2);

    // Clean quit: B's stream ends with Disconnected and no error; A sees the QUIT.
    b.quit(Some("hoşça kalın"));
    let d = wait_for(&mut b_rx, "B disconnected", |e| matches!(e, Event::Disconnected { .. })).await;
    assert_eq!(d, Event::Disconnected { error: None });
    wait_for(
        &mut a_rx,
        "A sees quit",
        |e| matches!(e, Event::Quit { nick, .. } if nick == "Ruzgar"),
    )
    .await;
}

#[tokio::test]
async fn nick_in_use_falls_back_to_alternative() {
    let server = MockServer::start(false).await;
    let (_a, mut a_rx) = connect(config(&server, "MaviS", false)).await.unwrap();
    wait_for(&mut a_rx, "A registered", |e| matches!(e, Event::Registered { .. })).await;

    let (_b, mut b_rx) = connect(config(&server, "MaviS", false)).await.unwrap();
    let reg = wait_for(&mut b_rx, "B registered", |e| matches!(e, Event::Registered { .. })).await;
    assert!(matches!(reg, Event::Registered { nick, .. } if nick == "MaviS_"));
}

#[tokio::test]
async fn wrong_sasl_password_reports_error_and_continues() {
    let server = MockServer::start(false).await;
    let mut cfg = config(&server, "Ayisigi", false);
    cfg.sasl = Some(SaslConfig::plain(SASL_ACCOUNT, "yanlis"));
    let (_c, mut rx) = connect(cfg).await.unwrap();
    wait_for(&mut rx, "SASL error", |e| matches!(e, Event::Error { .. })).await;
    wait_for(&mut rx, "still registered", |e| matches!(e, Event::Registered { .. })).await;
}

#[tokio::test]
async fn tls_with_self_signed_certificate() {
    let server = MockServer::start(true).await;
    let (c, mut rx) = connect(config(&server, "Serseri", true)).await.unwrap();
    wait_for(&mut rx, "registered over TLS", |e| {
        matches!(e, Event::Registered { .. })
    })
    .await;
    wait_for(&mut rx, "MOTD received", |e| matches!(e, Event::ServerText { .. })).await;
    assert!(c.is_connected());

    // Without tls_insecure, a self-signed certificate must be rejected.
    let mut strict = config(&server, "Serseri2", true);
    strict.tls_insecure = false;
    match connect(strict).await {
        Err(ConnectError::Tls(_)) => {}
        Err(e) => panic!("expected TLS error, got {e}"),
        Ok(_) => panic!("self-signed certificate was accepted"),
    }
}

#[tokio::test]
async fn server_drop_ends_session_with_error() {
    let server = MockServer::start(false).await;
    let (_c, mut rx) = connect(config(&server, "Delta", false)).await.unwrap();
    wait_for(&mut rx, "registered", |e| matches!(e, Event::Registered { .. })).await;
    server.drop_all();
    let d = wait_for(&mut rx, "disconnected", |e| matches!(e, Event::Disconnected { .. })).await;
    assert!(matches!(d, Event::Disconnected { error: Some(_) }));
}

#[tokio::test]
async fn unreachable_server_is_a_connect_error() {
    let mut cfg = ServerConfig::new("127.0.0.1", "x");
    cfg.port = 1; // nothing listens here
    cfg.tls = false;
    assert!(matches!(connect(cfg).await, Err(ConnectError::Io(..))));
}

#[tokio::test]
async fn magnup_profile_picture_travels_as_a_message_tag() {
    let server = MockServer::start(false).await;
    let mut a_cfg = config(&server, "Kaptan", false);
    a_cfg.autojoin = vec!["#test".into()];
    let (a, mut a_rx) = connect(a_cfg).await.unwrap();
    wait_for(&mut a_rx, "A joined", |e| matches!(e, Event::Join { is_self: true, .. })).await;
    let mut b_cfg = config(&server, "Ruzgar", false);
    b_cfg.autojoin = vec!["#test".into()];
    let (_b, mut b_rx) = connect(b_cfg).await.unwrap();
    wait_for(&mut b_rx, "B joined", |e| matches!(e, Event::Join { is_self: true, .. })).await;

    let id = "00112233445566778899aabbccddeeff";
    assert!(a.set_avatar(Some(id.into())));
    a.privmsg("#test", "resmim geldi mi?");
    let ev = wait_for(&mut b_rx, "B sees the picture id", |e| matches!(e, Event::Profile { .. })).await;
    assert_eq!(ev, Event::Profile { nick: "Kaptan".into(), avatar: id.into() });
    wait_for(&mut b_rx, "B gets the line", |e| matches!(e, Event::Message { text, .. } if text == "resmim geldi mi?")).await;
}
