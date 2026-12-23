//! Local demo: the test IRC server on 127.0.0.1:6667 with a few bots chatting in #genel.
//! Used to try the app and take screenshots without a real network.
//!
//!   cargo run -p magnup-irc --example demo_server

#[path = "../tests/common/mod.rs"]
mod common;

use std::time::Duration;

use magnup_irc::{connect, Event, Message, ServerConfig};

async fn bot(nick: &str, lines: &'static [&'static str], delay_ms: u64) {
    let mut cfg = ServerConfig::new("127.0.0.1", nick);
    cfg.port = 6667;
    cfg.tls = false;
    cfg.autojoin = vec!["#genel".into(), "#teknoloji".into()];
    let (h, mut rx) = connect(cfg).await.expect("bot connect");
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    tokio::time::sleep(Duration::from_millis(delay_ms)).await;
    loop {
        for line in lines {
            if let Some(action) = line.strip_prefix("/me ") {
                h.action("#genel", action);
            } else {
                h.privmsg("#genel", line);
            }
            tokio::time::sleep(Duration::from_millis(6000)).await;
        }
    }
}

/// Joins, says hello and leaves again: shows the join/leave boxes in the app.
async fn visitor() {
    tokio::time::sleep(Duration::from_millis(5000)).await;
    let mut cfg = ServerConfig::new("127.0.0.1", "Delta");
    cfg.port = 6667;
    cfg.tls = false;
    cfg.autojoin = vec!["#genel".into()];
    let (h, mut rx) = connect(cfg).await.expect("visitor connect");
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    tokio::time::sleep(Duration::from_millis(2500)).await;
    h.privmsg("#genel", "Selam, hemen çıkıyorum! MaviS sen de burada mısın?");
    h.privmsg("MaviS", "Selam MaviS, özelden yazıyorum 👋");
    tokio::time::sleep(Duration::from_millis(2500)).await;
    h.part("#genel", Some("görüşürüz"));
}

/// Shows the 0.4 features: reacts to and replies to other people's messages with
/// "typing..." first, shares an image and a YouTube link, nudges back in private.
async fn pixel(delay_ms: u64) {
    let mut cfg = ServerConfig::new("127.0.0.1", "Pixel");
    cfg.port = 6667;
    cfg.tls = false;
    cfg.autojoin = vec!["#genel".into()];
    let (h, mut rx) = connect(cfg).await.expect("pixel connect");
    let h2 = h.clone();
    tokio::spawn(async move {
        let mut replied = false;
        while let Some(ev) = rx.recv().await {
            match ev {
                Event::Message { buffer, from, msgid: Some(id), is_self: false, text, .. }
                    if buffer == "#genel" && !["Kaptan", "MaviLale", "Serseri", "Ruzgar", "Delta"].contains(&from.as_str()) =>
                {
                    let mut r = Message::new("TAGMSG", vec![buffer.clone()]);
                    r.tags = vec![("+draft/react".into(), Some("👍".into())), ("+draft/reply".into(), Some(id.clone()))];
                    h2.send(r);
                    if !replied || text.contains("Pixel") {
                        replied = true;
                        let mut t = Message::new("TAGMSG", vec![buffer.clone()]);
                        t.tags = vec![("+typing".into(), Some("active".into()))];
                        h2.send(t);
                        tokio::time::sleep(Duration::from_millis(2500)).await;
                        let mut m = Message::new("PRIVMSG", vec![buffer.clone(), format!("{from}, çok iyi fikir! 🎉")]);
                        m.tags = vec![("+draft/reply".into(), Some(id))];
                        h2.send(m);
                    }
                }
                Event::Message { buffer, from, is_self: false, .. } if !buffer.starts_with('#') => {
                    tokio::time::sleep(Duration::from_millis(1500)).await;
                    h2.privmsg(&from, "\u{1}NUDGE\u{1}");
                    tokio::time::sleep(Duration::from_millis(2000)).await;
                    h2.privmsg(&from, "\u{1}MAGNUPWINK balloon\u{1}");
                }
                _ => {}
            }
        }
    });
    tokio::time::sleep(Duration::from_millis(delay_ms)).await;
    h.privmsg("#genel", "Dün çektiğim fotoğraf: http://127.0.0.1:8099/manzara.jpg");
    tokio::time::sleep(Duration::from_millis(4000)).await;
    h.privmsg("#genel", "Bu şarkıyı dinleyin: https://www.youtube.com/watch?v=jfKfPfyJRdk");
    tokio::time::sleep(Duration::from_millis(4000)).await;
    h.privmsg(
        "#genel",
        "Yeni temamı deneyin: magnup-tema:1:TW9yIMOWdGVzaQ:d120A241A103024173F352452B05CFFF1E8FFA898C4FF5C7A4ADE80FFB547D6A6FFFFD166FFD166E0B0FFFF8FA37EE0B88EC5FF",
    );
    std::future::pending::<()>().await;
}

#[tokio::main]
async fn main() {
    let _server = common::MockServer::start_at("127.0.0.1:6667", false).await;
    println!("demo IRC server on 127.0.0.1:6667");
    // Optional delay so an app connected first sees the bots join (screenshots).
    let delay: u64 = std::env::var("DEMO_BOT_DELAY")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    tokio::time::sleep(Duration::from_secs(delay)).await;
    tokio::join!(
        visitor(),
        pixel(9000),
        bot(
            "Kaptan",
            &[
                "Herkese iyi akşamlar! 👋",
                "Bu hafta sonu \u{2}çevrimiçi buluşma\u{2} var, detaylar #etkinlikler kanalında."
            ],
            3000
        ),
        bot(
            "MaviLale",
            &["İyi akşamlar, nasılsınız? 😊", "/me çayını tazeliyor"],
            4500
        ),
        bot("Serseri", &["Sohbet epey canlı bugün \u{3}04ğüşıöç\u{3} 😄"], 6000),
        bot(
            "Ruzgar",
            &["Selam herkese!", "Magnup ilk sürüm \u{3}09yolda\u{3}!"],
            7500
        ),
    );
}
