//! Tests of the account manager: input commands, multiple accounts, automatic reconnect.

#[path = "../../magnup-irc/tests/common/mod.rs"]
mod common;

use std::time::Duration;

use common::MockServer;
use magnup_core::{ConnStatus, CoreEvent, CoreEventKind, Manager, Secrets};
use magnup_irc::{Event, ServerConfig};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::time::timeout;
use uuid::Uuid;

fn config(server: &MockServer, nick: &str) -> ServerConfig {
    let mut c = ServerConfig::new("127.0.0.1", nick);
    c.port = server.addr.port();
    c.tls = false;
    c
}

async fn wait_for(
    rx: &mut UnboundedReceiver<CoreEvent>,
    what: &str,
    secs: u64,
    pred: impl Fn(&CoreEvent) -> bool,
) -> CoreEvent {
    timeout(Duration::from_secs(secs), async {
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

fn is_irc(e: &CoreEvent, id: Uuid, pred: impl Fn(&Event) -> bool) -> bool {
    e.account == id && matches!(&e.kind, CoreEventKind::Irc(ev) if pred(ev))
}

#[tokio::test]
async fn two_accounts_and_typed_commands() {
    let net1 = MockServer::start(false).await;
    let net2 = MockServer::start(false).await;
    let (mut m, mut rx) = Manager::new(None).unwrap();
    let a = m.add_irc_account("Ağ 1", config(&net1, "MaviS")).unwrap();
    let b = m.add_irc_account("Ağ 2", config(&net2, "MaviS")).unwrap();
    assert_eq!(m.accounts().len(), 2);

    m.connect(a, Secrets::default());
    m.connect(b, Secrets::default());
    wait_for(&mut rx, "A connected", 5, |e| {
        e.account == a && e.kind == CoreEventKind::Status(ConnStatus::Connected)
    })
    .await;
    wait_for(&mut rx, "B connected", 5, |e| {
        e.account == b && e.kind == CoreEventKind::Status(ConnStatus::Connected)
    })
    .await;

    // Typing in the server window is refused with a notice (key `no_window`).
    m.input(a, "", "merhaba");
    wait_for(
        &mut rx,
        "notice",
        5,
        |e| matches!(&e.kind, CoreEventKind::Notice { text, .. } if text.contains("/join")),
    )
    .await;

    // /join without '#' works and only affects account A.
    m.input(a, "", "/join genel");
    wait_for(&mut rx, "A joined #genel", 5, |e| {
        is_irc(
            e,
            a,
            |ev| matches!(ev, Event::Join { channel, is_self: true, .. } if channel == "#genel"),
        )
    })
    .await;
    assert!(m.state(a).unwrap().channel("#genel").is_some());
    assert!(m.state(b).unwrap().channel("#genel").is_none());

    // Text in a channel window is echoed back (mock supports echo-message).
    m.input(a, "#genel", "Herkese iyi akşamlar!");
    wait_for(&mut rx, "echo", 5, |e| {
        is_irc(
            e,
            a,
            |ev| matches!(ev, Event::Message { text, is_self: true, .. } if text == "Herkese iyi akşamlar!"),
        )
    })
    .await;

    // /query opens a window.
    m.input(a, "#genel", "/query Kaptan");
    wait_for(
        &mut rx,
        "open buffer",
        5,
        |e| matches!(&e.kind, CoreEventKind::OpenBuffer { buffer } if buffer == "Kaptan"),
    )
    .await;

    m.disconnect(a);
    wait_for(&mut rx, "A disconnected", 5, |e| {
        e.account == a && e.kind == CoreEventKind::Status(ConnStatus::Disconnected)
    })
    .await;
    assert!(!m.is_running(a));
    assert!(m.is_running(b));
}

#[tokio::test]
async fn reconnects_and_rejoins_after_drop() {
    let net = MockServer::start(false).await;
    let (mut m, mut rx) = Manager::new(None).unwrap();
    let mut cfg = config(&net, "Ruzgar");
    cfg.autojoin = vec!["#test".into()];
    let id = m.add_irc_account("Test", cfg).unwrap();
    m.connect(id, Secrets::default());
    wait_for(&mut rx, "joined", 5, |e| {
        is_irc(e, id, |ev| matches!(ev, Event::Join { is_self: true, .. }))
    })
    .await;

    net.drop_all();
    wait_for(&mut rx, "reconnect scheduled", 5, |e| {
        matches!(e.kind, CoreEventKind::Status(ConnStatus::Reconnecting { in_secs: 2 }))
    })
    .await;
    // First backoff is 2 seconds; after that we are back and autojoin runs again.
    wait_for(&mut rx, "rejoined", 8, |e| {
        is_irc(e, id, |ev| matches!(ev, Event::Join { is_self: true, .. }))
    })
    .await;
    assert_eq!(net.client_count(), 1);
}

#[tokio::test]
async fn unreachable_server_keeps_retrying_until_disconnect() {
    let (mut m, mut rx) = Manager::new(None).unwrap();
    let mut cfg = ServerConfig::new("127.0.0.1", "x");
    cfg.port = 1;
    cfg.tls = false;
    let id = m.add_irc_account("Kapalı", cfg).unwrap();
    m.connect(id, Secrets::default());
    wait_for(
        &mut rx,
        "connect error",
        5,
        |e| matches!(&e.kind, CoreEventKind::Notice { key, error: true, .. } if key.as_deref() == Some("connect_failed")),
    )
    .await;
    wait_for(&mut rx, "retry scheduled", 5, |e| {
        matches!(e.kind, CoreEventKind::Status(ConnStatus::Reconnecting { .. }))
    })
    .await;
    m.disconnect(id);
    wait_for(&mut rx, "stopped", 5, |e| {
        e.kind == CoreEventKind::Status(ConnStatus::Disconnected)
    })
    .await;
}

#[tokio::test]
async fn ignore_list_and_history_survive_restart() {
    let net = MockServer::start(false).await;
    let dir = std::env::temp_dir().join(format!("magnup-mgr-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();

    // A second client that will talk in the channel.
    let mut talker_cfg = config(&net, "Spammer");
    talker_cfg.autojoin = vec!["#genel".into()];
    let (talker, mut talker_rx) = magnup_irc::connect(talker_cfg).await.unwrap();
    tokio::spawn(async move { while talker_rx.recv().await.is_some() {} });

    let id = {
        let (mut m, mut rx) = Manager::new(Some(&dir)).unwrap();
        assert!(m.history_enabled());
        let mut cfg = config(&net, "MaviS");
        cfg.autojoin = vec!["#genel".into()];
        let id = m.add_irc_account("Test", cfg).unwrap();
        m.connect(id, Secrets::default());
        wait_for(&mut rx, "joined", 5, |e| {
            is_irc(e, id, |ev| matches!(ev, Event::Join { is_self: true, .. }))
        })
        .await;

        // /list works through the manager.
        m.input(id, "", "/list");
        let list = wait_for(&mut rx, "channel list", 5, |e| {
            is_irc(e, id, |ev| matches!(ev, Event::ChannelList { .. }))
        })
        .await;
        let CoreEventKind::Irc(Event::ChannelList { channels, .. }) = list.kind else {
            unreachable!()
        };
        assert_eq!(channels[0].name, "#genel");
        assert_eq!(channels[0].users, 2);

        // Ignore "spam*": the next message from Spammer is dropped, our own is kept.
        m.input(id, "#genel", "/ignore spam*");
        wait_for(
            &mut rx,
            "ignore notice",
            5,
            |e| matches!(&e.kind, CoreEventKind::Notice { key, .. } if key.as_deref() == Some("ignored")),
        )
        .await;
        assert_eq!(m.ignore_list(id), vec!["spam*"]);
        talker.privmsg("#genel", "satın al!!!");
        m.input(id, "#genel", "kendi mesajım");
        let got = wait_for(&mut rx, "own message", 5, |e| {
            is_irc(e, id, |ev| matches!(ev, Event::Message { .. }))
        })
        .await;
        assert!(matches!(got.kind, CoreEventKind::Irc(Event::Message { ref text, .. }) if text == "kendi mesajım"));

        m.disconnect(id);
        wait_for(&mut rx, "stopped", 5, |e| {
            e.kind == CoreEventKind::Status(ConnStatus::Disconnected)
        })
        .await;
        id
    };

    // A new manager on the same folder sees the account, its ignore list and the history.
    let (mut m, _rx) = Manager::new(Some(&dir)).unwrap();
    assert_eq!(m.ignore_list(id), vec!["spam*"]);
    assert_eq!(m.history_buffers(id), vec!["#genel"]);
    let lines = m.history_load(id, "#genel", 100);
    assert!(lines.iter().any(|l| l.event["text"] == "kendi mesajım"));
    assert!(!lines.iter().any(|l| l.event["text"] == "satın al!!!"));

    // Turning history off is remembered.
    m.set_history_enabled(false);
    drop(m);
    let (m, _rx) = Manager::new(Some(&dir)).unwrap();
    assert!(!m.history_enabled());
    drop(m);
    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn channel_management_commands() {
    let net = MockServer::start(false).await;
    let (mut m, mut rx) = Manager::new(None).unwrap();
    let mut cfg = config(&net, "MaviS");
    cfg.autojoin = vec!["#genel".into()];
    let id = m.add_irc_account("Test", cfg).unwrap();
    m.connect(id, Secrets::default());
    // Joining asks for the channel modes automatically.
    wait_for(&mut rx, "modes after join", 5, |e| {
        is_irc(
            e,
            id,
            |ev| matches!(ev, Event::ChannelModes { modes, .. } if modes.len() == 2),
        )
    })
    .await;

    let mut other = config(&net, "Ruzgar");
    other.autojoin = vec!["#genel".into()];
    let (_o, mut orx) = magnup_irc::connect(other).await.unwrap();
    tokio::spawn(async move { while orx.recv().await.is_some() {} });
    wait_for(&mut rx, "Ruzgar joins", 5, |e| {
        is_irc(e, id, |ev| matches!(ev, Event::Join { nick, .. } if nick == "Ruzgar"))
    })
    .await;

    // +o through /op updates the member list.
    m.input(id, "#genel", "/op Ruzgar");
    wait_for(&mut rx, "Ruzgar opped", 5, |e| {
        is_irc(e, id, |ev| {
            matches!(ev, Event::Members { members, .. }
        if members.iter().any(|mm| mm.nick == "Ruzgar" && mm.prefixes == "@"))
        })
    })
    .await;

    // Channel mode +m is tracked.
    m.input(id, "#genel", "/mode +m");
    wait_for(&mut rx, "+m", 5, |e| {
        is_irc(
            e,
            id,
            |ev| matches!(ev, Event::ChannelModes { modes, .. } if modes.iter().any(|x| x.mode == "m")),
        )
    })
    .await;

    // /ban builds the mask from the host learned from Ruzgar's JOIN; /banlist shows it.
    m.input(id, "#genel", "/ban Ruzgar");
    m.input(id, "#genel", "/banlist");
    let bl = wait_for(&mut rx, "ban list", 5, |e| {
        is_irc(e, id, |ev| matches!(ev, Event::BanList { .. }))
    })
    .await;
    let CoreEventKind::Irc(Event::BanList { bans, .. }) = bl.kind else {
        unreachable!()
    };
    assert_eq!(bans.len(), 1);
    assert_eq!(bans[0].mask, "*!*@mock.host");

    // Whois.
    m.input(id, "", "/whois Ruzgar");
    let w = wait_for(&mut rx, "whois", 5, |e| {
        is_irc(e, id, |ev| matches!(ev, Event::Whois { .. }))
    })
    .await;
    let CoreEventKind::Irc(Event::Whois { info }) = w.kind else {
        unreachable!()
    };
    assert_eq!(info.realname, "Magnup Tester");
    assert_eq!(info.idle_secs, Some(42));
    assert!(info.channels.contains(&"#genel".to_string()));
    m.input(id, "", "/whois Yok");
    wait_for(&mut rx, "no such nick", 5, |e| {
        is_irc(e, id, |ev| matches!(ev, Event::NoSuchNick { nick } if nick == "Yok"))
    })
    .await;

    // Topic and kick.
    m.input(id, "#genel", "/topic Yeni konu");
    wait_for(&mut rx, "topic", 5, |e| {
        is_irc(
            e,
            id,
            |ev| matches!(ev, Event::Topic { topic: Some(t), .. } if t == "Yeni konu"),
        )
    })
    .await;
    m.input(id, "#genel", "/kick Ruzgar test");
    wait_for(&mut rx, "kick", 5, |e| {
        is_irc(
            e,
            id,
            |ev| matches!(ev, Event::Kick { nick, reason: Some(r), .. } if nick == "Ruzgar" && r == "test"),
        )
    })
    .await;
}

#[tokio::test]
async fn reactions_replies_typing_away_nudge() {
    let net = MockServer::start(false).await;
    let (mut m, mut rx) = Manager::new(None).unwrap();
    let mut cfg = config(&net, "MaviS");
    cfg.autojoin = vec!["#genel".into()];
    let id = m.add_irc_account("Test", cfg).unwrap();
    m.connect(id, Secrets::default());
    let caps = wait_for(&mut rx, "caps", 5, |e| {
        is_irc(e, id, |ev| matches!(ev, Event::Caps { .. }))
    })
    .await;
    let CoreEventKind::Irc(Event::Caps { enabled }) = caps.kind else {
        unreachable!()
    };
    assert!(enabled.contains(&"message-tags".to_string()));
    wait_for(&mut rx, "joined", 5, |e| {
        is_irc(e, id, |ev| matches!(ev, Event::Join { is_self: true, .. }))
    })
    .await;

    let mut other_cfg = config(&net, "Ruzgar");
    other_cfg.autojoin = vec!["#genel".into()];
    let (other, mut orx) = magnup_irc::connect(other_cfg).await.unwrap();
    // Wait until Ruzgar is in the channel.
    loop {
        if let Some(Event::Join { is_self: true, .. }) = orx.recv().await {
            break;
        }
    }

    // Ruzgar writes; we get a msgid.
    other.privmsg("#genel", "selam");
    let got = wait_for(&mut rx, "message with msgid", 5, |e| {
        is_irc(e, id, |ev| {
            matches!(
                ev,
                Event::Message {
                    msgid: Some(_),
                    is_self: false,
                    ..
                }
            )
        })
    })
    .await;
    let CoreEventKind::Irc(Event::Message { msgid: Some(msgid), .. }) = got.kind else {
        unreachable!()
    };

    // We react; Ruzgar receives the reaction.
    let mut react = magnup_irc::Message::new("TAGMSG", vec!["#genel".into()]);
    react.tags = vec![
        ("+draft/react".into(), Some("👍".into())),
        ("+draft/reply".into(), Some(msgid.clone())),
    ];
    assert!(m.send_message(id, react));
    let r = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Some(Event::Reaction {
                emoji,
                msgid: target,
                from,
                ..
            }) = orx.recv().await
            {
                return (emoji, target, from);
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(r, ("👍".to_string(), msgid.clone(), "MaviS".to_string()));

    // Ruzgar replies and types; we see both.
    let mut reply = magnup_irc::Message::new("PRIVMSG", vec!["#genel".into(), "cevabım".into()]);
    reply.tags = vec![("+draft/reply".into(), Some(msgid.clone()))];
    other.send(reply);
    wait_for(&mut rx, "reply", 5, |e| {
        is_irc(
            e,
            id,
            |ev| matches!(ev, Event::Message { reply_to: Some(r), .. } if *r == msgid),
        )
    })
    .await;
    let mut typing = magnup_irc::Message::new("TAGMSG", vec!["#genel".into()]);
    typing.tags = vec![("+typing".into(), Some("active".into()))];
    other.send(typing);
    wait_for(&mut rx, "typing", 5, |e| {
        is_irc(e, id, |ev| matches!(ev, Event::Typing { nick, .. } if nick == "Ruzgar"))
    })
    .await;

    // Away is reflected in the member list.
    other.send(magnup_irc::Message::new("AWAY", vec!["yemekte".into()]));
    wait_for(&mut rx, "away", 5, |e| is_irc(e, id, |ev| matches!(ev, Event::Members { members, .. } if members.iter().any(|mm| mm.nick == "Ruzgar" && mm.away)))).await;

    // Nudge in a private message.
    other.privmsg("MaviS", "\u{1}NUDGE\u{1}");
    wait_for(&mut rx, "nudge", 5, |e| {
        is_irc(
            e,
            id,
            |ev| matches!(ev, Event::Nudge { from, buffer, .. } if from == "Ruzgar" && buffer == "Ruzgar"),
        )
    })
    .await;
}
