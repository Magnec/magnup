//! What the user typed into the message box.

use serde_json::Value;

/// A parsed input line. `buffer` given to [`parse_input`] is the open window
/// (a channel, a nick, or empty for the server window).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "type")]
pub enum Input {
    Say {
        target: String,
        text: String,
    },
    Action {
        target: String,
        text: String,
    },
    Notice {
        target: String,
        text: String,
    },
    Join {
        channel: String,
        key: Option<String>,
    },
    Part {
        channel: String,
        reason: Option<String>,
    },
    /// Open a private window, optionally sending a first message.
    Query {
        nick: String,
        text: Option<String>,
    },
    Nick {
        nick: String,
    },
    Topic {
        channel: String,
        topic: Option<String>,
    },
    Away {
        reason: Option<String>,
    },
    Quit {
        reason: Option<String>,
    },
    /// Ask the server for its channel list, optionally filtered (`/list *magnup*`).
    List {
        mask: Option<String>,
    },
    /// Add a nick pattern to the ignore list; `None` shows the list.
    Ignore {
        mask: Option<String>,
    },
    Unignore {
        mask: String,
    },
    Whois {
        nick: String,
    },
    /// Give or take a channel rank: `mode` is `o`, `h` or `v`.
    Rank {
        channel: String,
        add: bool,
        mode: char,
        nicks: Vec<String>,
    },
    Kick {
        channel: String,
        nick: String,
        reason: Option<String>,
    },
    /// Ban a nick (the mask is built from its known host) or a mask; `kick` also kicks.
    Ban {
        channel: String,
        target: String,
        kick: bool,
        reason: Option<String>,
    },
    Unban {
        channel: String,
        mask: String,
    },
    /// `/mode [hedef] değişiklik`; without a target the current channel is used.
    Mode {
        target: String,
        args: Vec<String>,
    },
    BanList {
        channel: String,
    },
    Invite {
        nick: String,
        channel: String,
    },
    /// A message to a network service: ChanServ, NickServ, ...
    Service {
        service: String,
        text: String,
    },
    /// A raw IRC line, sent as is.
    Raw {
        line: String,
    },
    /// Something the user should be told about instead of sending: a key and arguments of
    /// `notice.rs` (the app words it in its language).
    Error {
        key: &'static str,
        args: Value,
    },
}

pub fn parse_input(line: &str, buffer: &str) -> Option<Input> {
    let line = line.trim_end_matches(['\r', '\n']);
    if line.trim().is_empty() {
        return None;
    }
    // "//text" sends "/text" literally.
    if let Some(rest) = line.strip_prefix("//") {
        return Some(say(buffer, &format!("/{rest}")));
    }
    let Some(cmdline) = line.strip_prefix('/') else {
        return Some(say(buffer, line));
    };

    let (cmd, args) = cmdline.split_once(' ').unwrap_or((cmdline, ""));
    let args = args.trim();
    let (first, rest) = split_first(args);
    let opt = |s: &str| if s.is_empty() { None } else { Some(s.to_string()) };

    Some(match cmd.to_ascii_lowercase().as_str() {
        "me" => {
            if buffer.is_empty() {
                return Some(no_window());
            }
            Input::Action {
                target: buffer.to_string(),
                text: args.to_string(),
            }
        }
        "join" | "j" => {
            if first.is_empty() {
                return Some(usage("/join #channel [key]"));
            }
            let channel = if first.starts_with(['#', '&']) {
                first.to_string()
            } else {
                format!("#{first}")
            };
            Input::Join {
                channel,
                key: opt(rest),
            }
        }
        "part" | "leave" => {
            // "/part" leaves the current channel; "/part #x sebep" leaves #x.
            if first.starts_with(['#', '&']) {
                Input::Part {
                    channel: first.to_string(),
                    reason: opt(rest),
                }
            } else if buffer.starts_with(['#', '&']) {
                Input::Part {
                    channel: buffer.to_string(),
                    reason: opt(args),
                }
            } else {
                return Some(usage("/part #channel [reason]"));
            }
        }
        "msg" | "privmsg" => {
            if first.is_empty() || rest.is_empty() {
                return Some(usage("/msg target message"));
            }
            Input::Say {
                target: first.to_string(),
                text: rest.to_string(),
            }
        }
        "notice" => {
            if first.is_empty() || rest.is_empty() {
                return Some(usage("/notice target message"));
            }
            Input::Notice {
                target: first.to_string(),
                text: rest.to_string(),
            }
        }
        "query" | "q" => {
            if first.is_empty() {
                return Some(usage("/query nick [message]"));
            }
            Input::Query {
                nick: first.to_string(),
                text: opt(rest),
            }
        }
        "nick" => {
            if first.is_empty() {
                return Some(usage("/nick newNick"));
            }
            Input::Nick {
                nick: first.to_string(),
            }
        }
        "topic" => {
            if first.starts_with(['#', '&']) {
                Input::Topic {
                    channel: first.to_string(),
                    topic: opt(rest),
                }
            } else if buffer.starts_with(['#', '&']) {
                Input::Topic {
                    channel: buffer.to_string(),
                    topic: opt(args),
                }
            } else {
                return Some(usage("/topic #channel [new topic]"));
            }
        }
        "away" => Input::Away { reason: opt(args) },
        "back" => Input::Away { reason: None },
        "quit" | "exit" => Input::Quit { reason: opt(args) },
        "list" => Input::List { mask: opt(args) },
        "ignore" => Input::Ignore { mask: opt(first) },
        "unignore" => {
            if first.is_empty() {
                return Some(usage("/unignore nick"));
            }
            Input::Unignore {
                mask: first.to_string(),
            }
        }
        "whois" | "wi" => {
            if first.is_empty() {
                return Some(usage("/whois nick"));
            }
            Input::Whois {
                nick: first.to_string(),
            }
        }
        "op" | "deop" | "hop" | "dehop" | "voice" | "devoice" => {
            let Some(channel) = channel_of(buffer) else {
                return Some(need_channel());
            };
            let lc = cmd.to_ascii_lowercase();
            let add = !lc.starts_with("de");
            let mode = match lc.trim_start_matches("de") {
                "op" => 'o',
                "hop" => 'h',
                _ => 'v',
            };
            let nicks: Vec<String> = args.split_whitespace().map(str::to_string).collect();
            if nicks.is_empty() {
                return Some(usage(&format!("/{lc} nick [nick...]")));
            }
            Input::Rank {
                channel,
                add,
                mode,
                nicks,
            }
        }
        "kick" | "k" => {
            let Some(channel) = channel_of(buffer) else {
                return Some(need_channel());
            };
            if first.is_empty() {
                return Some(usage("/kick nick [reason]"));
            }
            Input::Kick {
                channel,
                nick: first.to_string(),
                reason: opt(rest),
            }
        }
        "ban" | "b" | "kb" | "kickban" => {
            let Some(channel) = channel_of(buffer) else {
                return Some(need_channel());
            };
            if first.is_empty() {
                return Some(usage("/ban nick|mask"));
            }
            let kick = matches!(cmd.to_ascii_lowercase().as_str(), "kb" | "kickban");
            Input::Ban {
                channel,
                target: first.to_string(),
                kick,
                reason: opt(rest),
            }
        }
        "unban" => {
            let Some(channel) = channel_of(buffer) else {
                return Some(need_channel());
            };
            if first.is_empty() {
                return Some(usage("/unban mask"));
            }
            Input::Unban {
                channel,
                mask: first.to_string(),
            }
        }
        "banlist" => {
            let channel = if first.starts_with(['#', '&']) {
                Some(first.to_string())
            } else {
                channel_of(buffer)
            };
            let Some(channel) = channel else {
                return Some(need_channel());
            };
            Input::BanList { channel }
        }
        "mode" | "m" => {
            let mut parts: Vec<String> = args.split_whitespace().map(str::to_string).collect();
            let target = match parts.first() {
                Some(p) if !p.starts_with(['+', '-']) => parts.remove(0),
                _ => match channel_of(buffer) {
                    Some(c) => c,
                    None => return Some(need_channel()),
                },
            };
            Input::Mode { target, args: parts }
        }
        "invite" => {
            let channel = if rest.starts_with(['#', '&']) {
                Some(rest.to_string())
            } else {
                channel_of(buffer)
            };
            let (true, Some(channel)) = (!first.is_empty(), channel) else {
                return Some(usage("/invite nick [#channel]"));
            };
            Input::Invite {
                nick: first.to_string(),
                channel,
            }
        }
        "cs" | "chanserv" | "ns" | "nickserv" | "ms" | "memoserv" | "bs" | "botserv" | "hs" | "hostserv" | "os"
        | "operserv" => {
            if args.is_empty() {
                return Some(usage(&format!("/{} command", cmd.to_ascii_lowercase())));
            }
            let service = match &cmd.to_ascii_lowercase()[..1] {
                "c" => "ChanServ",
                "n" => "NickServ",
                "m" => "MemoServ",
                "b" => "BotServ",
                "h" => "HostServ",
                _ => "OperServ",
            };
            Input::Service {
                service: service.to_string(),
                text: args.to_string(),
            }
        }
        // IRC operator commands. /oper logs in; the rest go to the server as they are.
        "oper" => {
            // Some networks let operators in by name alone (host/certificate checks): /oper ad
            let mut it = args.split_whitespace();
            match (it.next(), it.next()) {
                (Some(name), Some(pass)) => Input::Raw { line: format!("OPER {name} {pass}") },
                (Some(name), None) => Input::Raw { line: format!("OPER {name}") },
                _ => return Some(usage("/oper name [password]")),
            }
        }
        "kill" | "kline" | "unkline" | "gline" | "ungline" | "zline" | "unzline" | "gzline" | "shun" | "unshun" | "dline" | "undline"
        | "eline" | "qline" | "unqline" | "spamfilter" | "tkl" | "wallops" | "globops" | "locops" | "operwall" | "rehash" | "restart"
        | "die" | "sajoin" | "sapart" | "sanick" | "samode" | "satopic" | "saquit" | "chghost" | "chgident" | "chgname" | "sethost"
        | "setident" | "setname" | "connect" | "squit" | "trace" | "etrace" | "stats" | "links" | "map" | "lusers" | "motd"
        | "opermotd" | "admin" | "info" | "version" | "time" | "who" | "whowas" | "userhost" | "ison" | "knock" | "silence"
        | "close" | "userip" | "testline" | "dccdeny" | "undccdeny" => {
            let cmd = cmd.to_ascii_uppercase();
            Input::Raw { line: if args.is_empty() { cmd } else { format!("{cmd} {args}") } }
        }
        "raw" | "quote" => {
            if args.is_empty() {
                return Some(usage("/raw IRC line"));
            }
            Input::Raw { line: args.to_string() }
        }
        other => Input::Error {
            key: "unknown_command",
            args: crate::notice::args(&[("command", other)]),
        },
    })
}

fn say(buffer: &str, text: &str) -> Input {
    if buffer.is_empty() {
        no_window()
    } else {
        Input::Say {
            target: buffer.to_string(),
            text: text.to_string(),
        }
    }
}

fn no_window() -> Input {
    Input::Error {
        key: "no_window",
        args: Value::Null,
    }
}

fn usage(u: &str) -> Input {
    Input::Error {
        key: "usage",
        args: crate::notice::args(&[("usage", u)]),
    }
}

fn channel_of(buffer: &str) -> Option<String> {
    buffer.starts_with(['#', '&']).then(|| buffer.to_string())
}

fn need_channel() -> Input {
    Input::Error {
        key: "need_channel",
        args: Value::Null,
    }
}

fn split_first(s: &str) -> (&str, &str) {
    match s.split_once(' ') {
        Some((a, b)) => (a, b.trim()),
        None => (s, ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oper_commands() {
        assert_eq!(parse_input("/oper ali gizli", "#genel"), Some(Input::Raw { line: "OPER ali gizli".into() }));
        assert_eq!(parse_input("/oper ali", "#genel"), Some(Input::Raw { line: "OPER ali".into() }));
        assert!(matches!(parse_input("/oper", "#genel"), Some(Input::Error { .. })));
        assert_eq!(parse_input("/kill Kötü spam", ""), Some(Input::Raw { line: "KILL Kötü spam".into() }));
        assert_eq!(parse_input("/rehash", ""), Some(Input::Raw { line: "REHASH".into() }));
    }

    #[test]
    fn plain_text_goes_to_buffer() {
        assert_eq!(
            parse_input("selam", "#genel"),
            Some(Input::Say {
                target: "#genel".into(),
                text: "selam".into()
            })
        );
    }

    #[test]
    fn empty_is_none() {
        assert_eq!(parse_input("   ", "#genel"), None);
    }

    #[test]
    fn server_window_rejects_text() {
        assert!(matches!(parse_input("selam", ""), Some(Input::Error { .. })));
    }

    #[test]
    fn double_slash_is_literal() {
        assert_eq!(
            parse_input("//join", "#x"),
            Some(Input::Say {
                target: "#x".into(),
                text: "/join".into()
            })
        );
    }

    #[test]
    fn join_adds_hash() {
        assert_eq!(
            parse_input("/join genel", ""),
            Some(Input::Join {
                channel: "#genel".into(),
                key: None
            })
        );
        assert_eq!(
            parse_input("/j #a key", ""),
            Some(Input::Join {
                channel: "#a".into(),
                key: Some("key".into())
            })
        );
    }

    #[test]
    fn part_defaults_to_current() {
        assert_eq!(
            parse_input("/part gidiyorum", "#genel"),
            Some(Input::Part {
                channel: "#genel".into(),
                reason: Some("gidiyorum".into())
            })
        );
        assert_eq!(
            parse_input("/part #b", "#genel"),
            Some(Input::Part {
                channel: "#b".into(),
                reason: None
            })
        );
    }

    #[test]
    fn me_msg_query() {
        assert_eq!(
            parse_input("/me el sallar", "#g"),
            Some(Input::Action {
                target: "#g".into(),
                text: "el sallar".into()
            })
        );
        assert_eq!(
            parse_input("/msg Kaptan naber", ""),
            Some(Input::Say {
                target: "Kaptan".into(),
                text: "naber".into()
            })
        );
        assert_eq!(
            parse_input("/query Kaptan", ""),
            Some(Input::Query {
                nick: "Kaptan".into(),
                text: None
            })
        );
    }

    #[test]
    fn list_and_ignore() {
        assert_eq!(parse_input("/list", ""), Some(Input::List { mask: None }));
        assert_eq!(
            parse_input("/list *tr*", ""),
            Some(Input::List {
                mask: Some("*tr*".into())
            })
        );
        assert_eq!(
            parse_input("/ignore spam*", "#g"),
            Some(Input::Ignore {
                mask: Some("spam*".into())
            })
        );
        assert_eq!(parse_input("/ignore", "#g"), Some(Input::Ignore { mask: None }));
        assert!(matches!(parse_input("/unignore", "#g"), Some(Input::Error { .. })));
    }

    #[test]
    fn management_commands() {
        assert_eq!(
            parse_input("/whois Kaptan", ""),
            Some(Input::Whois { nick: "Kaptan".into() })
        );
        assert_eq!(
            parse_input("/op Kaptan Ruzgar", "#g"),
            Some(Input::Rank {
                channel: "#g".into(),
                add: true,
                mode: 'o',
                nicks: vec!["Kaptan".into(), "Ruzgar".into()]
            })
        );
        assert_eq!(
            parse_input("/devoice x", "#g"),
            Some(Input::Rank {
                channel: "#g".into(),
                add: false,
                mode: 'v',
                nicks: vec!["x".into()]
            })
        );
        assert_eq!(
            parse_input("/dehop x", "#g"),
            Some(Input::Rank {
                channel: "#g".into(),
                add: false,
                mode: 'h',
                nicks: vec!["x".into()]
            })
        );
        assert!(matches!(parse_input("/op x", "Kaptan"), Some(Input::Error { .. })));
        assert_eq!(
            parse_input("/kb Troll kural ihlali", "#g"),
            Some(Input::Ban {
                channel: "#g".into(),
                target: "Troll".into(),
                kick: true,
                reason: Some("kural ihlali".into())
            })
        );
        assert_eq!(
            parse_input("/mode +m", "#g"),
            Some(Input::Mode {
                target: "#g".into(),
                args: vec!["+m".into()]
            })
        );
        assert_eq!(
            parse_input("/mode #x +k anahtar", ""),
            Some(Input::Mode {
                target: "#x".into(),
                args: vec!["+k".into(), "anahtar".into()]
            })
        );
        assert_eq!(
            parse_input("/invite Ali", "#g"),
            Some(Input::Invite {
                nick: "Ali".into(),
                channel: "#g".into()
            })
        );
        assert_eq!(
            parse_input("/cs info #g", ""),
            Some(Input::Service {
                service: "ChanServ".into(),
                text: "info #g".into()
            })
        );
        assert_eq!(
            parse_input("/ns identify x", ""),
            Some(Input::Service {
                service: "NickServ".into(),
                text: "identify x".into()
            })
        );
        assert_eq!(
            parse_input("/banlist", "#g"),
            Some(Input::BanList { channel: "#g".into() })
        );
    }

    #[test]
    fn topic_and_unknown() {
        assert_eq!(
            parse_input("/topic Yeni konu", "#g"),
            Some(Input::Topic {
                channel: "#g".into(),
                topic: Some("Yeni konu".into())
            })
        );
        assert!(matches!(parse_input("/foo", "#g"), Some(Input::Error { .. })));
    }
}
