//! Terminal test client for the Magnup core.
//!
//! Usage:
//!   magnup-cli <host> <nick> [--port N] [--no-tls] [--insecure] [--join #a,#b]
//!              [--sasl ACCOUNT] (password from MAGNUP_SASL_PASSWORD)
//!
//! Type messages to send them to the current window. Commands: /join, /part, /msg,
//! /me, /query, /nick, /topic, /raw, /quit, plus /win <name> to switch windows.

use std::io::Write;

use magnup_core::{ConnStatus, CoreEventKind, Manager, Secrets};
use magnup_irc::format::strip;
use magnup_irc::{Event, MessageKind, SaslConfig, ServerConfig};
use tokio::io::{AsyncBufReadExt, BufReader};

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!(
            "kullanım: magnup-cli <sunucu> <nick> [--port N] [--no-tls] [--insecure] [--join #a,#b] [--sasl HESAP]"
        );
        std::process::exit(2);
    }
    let mut config = ServerConfig::new(&args[0], &args[1]);
    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--port" => {
                i += 1;
                config.port = args.get(i).and_then(|p| p.parse().ok()).unwrap_or(6697);
            }
            "--no-tls" => {
                config.tls = false;
                if config.port == 6697 {
                    config.port = 6667;
                }
            }
            "--insecure" => config.tls_insecure = true,
            "--join" => {
                i += 1;
                config.autojoin = args
                    .get(i)
                    .map(|s| s.split(',').map(str::to_string).collect())
                    .unwrap_or_default();
            }
            "--sasl" => {
                i += 1;
                config.sasl = args.get(i).map(|a| SaslConfig::plain(a, ""));
            }
            other => eprintln!("bilinmeyen seçenek: {other}"),
        }
        i += 1;
    }

    let (mut manager, mut events) = Manager::new(None).expect("memory store");
    let id = manager
        .add_irc_account(&config.host.clone(), config)
        .expect("memory store");
    let secrets = Secrets {
        sasl_password: std::env::var("MAGNUP_SASL_PASSWORD").ok(),
        ..Default::default()
    };
    manager.connect(id, secrets);

    let mut current = String::new();
    let mut stdin = BufReader::new(tokio::io::stdin()).lines();

    loop {
        tokio::select! {
            line = stdin.next_line() => {
                let Ok(Some(line)) = line else {
                    manager.disconnect(id);
                    break;
                };
                if let Some(name) = line.strip_prefix("/win ") {
                    current = name.trim().to_string();
                    println!("-- pencere: {}", if current.is_empty() { "(sunucu)" } else { &current });
                    continue;
                }
                manager.input(id, &current, &line);
            }
            ev = events.recv() => {
                let Some(ev) = ev else { break };
                match ev.kind {
                    CoreEventKind::Status(ConnStatus::Disconnected) => {
                        println!("-- bağlantı kapandı");
                        break;
                    }
                    CoreEventKind::Status(s) => println!("-- durum: {s:?}"),
                    CoreEventKind::Notice { text, .. } => println!("!! {text}"),
                    CoreEventKind::OpenBuffer { buffer } => {
                        current = buffer;
                        println!("-- pencere: {current}");
                    }
                    CoreEventKind::Irc(e) => print_event(&e, &mut current),
                    CoreEventKind::Magnup(e) => println!("-- magnup: {e:?}"),
                }
                let _ = std::io::stdout().flush();
            }
        }
    }
}

fn print_event(e: &Event, current: &mut String) {
    match e {
        Event::Connected => println!("-- bağlandı, kayıt yapılıyor"),
        Event::Registered { nick, network } => {
            println!("-- giriş yapıldı: {nick} ({})", network.as_deref().unwrap_or("?"))
        }
        Event::Disconnected { error } => println!("-- koptu: {}", error.as_deref().unwrap_or("temiz çıkış")),
        Event::UserModes { modes, oper } => println!("-- kullanıcı kipleri: +{modes}{}", if *oper { " (oper)" } else { "" }),
        Event::Message {
            buffer,
            from,
            text,
            kind,
            ..
        } => {
            let text = strip(text);
            match kind {
                MessageKind::Privmsg => println!("[{buffer}] <{from}> {text}"),
                MessageKind::Notice => println!("[{buffer}] -{from}- {text}"),
                MessageKind::Action => println!("[{buffer}] * {from} {text}"),
            }
        }
        Event::Join { channel, nick, is_self } => {
            if *is_self {
                *current = channel.clone();
                println!("-- {channel} kanalına girdiniz (aktif pencere)");
            } else {
                println!("[{channel}] → {nick} katıldı");
            }
        }
        Event::Part { channel, nick, .. } => println!("[{channel}] ← {nick} ayrıldı"),
        Event::Quit { nick, reason, .. } => println!("← {nick} çıktı ({})", reason.as_deref().unwrap_or("")),
        Event::Kick {
            channel,
            nick,
            by,
            reason,
            ..
        } => println!(
            "[{channel}] {by}, {nick} kullanıcısını attı ({})",
            reason.as_deref().unwrap_or("")
        ),
        Event::NickChange { old, new, .. } => println!("-- {old} artık {new}"),
        Event::Topic { channel, topic, .. } => println!("[{channel}] konu: {}", topic.as_deref().unwrap_or("(yok)")),
        Event::Mode { channel, by, modes } => println!("[{channel}] {by} modu değiştirdi: {modes}"),
        Event::Members { channel, members } => {
            let list: Vec<String> = members.iter().map(|m| format!("{}{}", m.prefixes, m.nick)).collect();
            println!("[{channel}] kullanıcılar ({}): {}", members.len(), list.join(" "));
        }
        Event::ChannelList { channels, total } => {
            println!("-- kanal listesi ({} / {total}):", channels.len());
            for c in channels.iter().take(50) {
                println!("   {:<24} {:>5}  {}", c.name, c.users, c.topic);
            }
        }
        Event::Whois { info } => {
            println!(
                "-- whois {}: {}@{} ({})",
                info.nick, info.user, info.host, info.realname
            );
            if !info.channels.is_empty() {
                println!("   kanallar: {}", info.channels.join(" "));
            }
            if let Some(a) = &info.account {
                println!("   hesap: {a}");
            }
        }
        Event::NoSuchNick { nick } => println!("!! {nick} adında biri yok"),
        Event::BanList { channel, bans } => {
            println!("[{channel}] ban listesi ({}):", bans.len());
            for b in bans {
                println!("   {}", b.mask);
            }
        }
        Event::ChannelModes { channel, modes } => {
            let m: String = modes.iter().map(|x| x.mode.as_str()).collect();
            println!("[{channel}] modlar: +{m}");
        }
        Event::Reaction {
            buffer, from, emoji, ..
        } => println!("[{buffer}] {from} tepki verdi: {emoji}"),
        Event::Typing { .. } | Event::Caps { .. } | Event::Profile { .. } => {}
        Event::Away { nick, message } => match message {
            Some(m) => println!("-- {nick} uzakta: {m}"),
            None => println!("-- {nick} geri döndü"),
        },
        Event::SelfAway { away } => println!("-- {}", if *away { "uzaktasınız" } else { "geri döndünüz" }),
        Event::Nudge { from, .. } => println!("!! {from} sizi titretti"),
        Event::Wink { from, name, .. } => println!("!! {from} animasyon gönderdi: {name}"),
        Event::ServerText { text } => println!("* {}", strip(text)),
        Event::Latency { ms } => println!("-- ping: {ms} ms"),
        Event::Error { message } => println!("!! {message}"),
    }
}
