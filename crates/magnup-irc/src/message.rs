//! Parsing and serializing IRC protocol lines (RFC 1459 / 2812 with IRCv3 message tags).

use std::fmt;

/// The source of a message: `nick!user@host` or a server name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prefix {
    pub nick: String,
    pub user: Option<String>,
    pub host: Option<String>,
}

impl Prefix {
    pub fn parse(s: &str) -> Prefix {
        let (nick_user, host) = match s.split_once('@') {
            Some((a, b)) => (a, Some(b.to_string())),
            None => (s, None),
        };
        let (nick, user) = match nick_user.split_once('!') {
            Some((a, b)) => (a.to_string(), Some(b.to_string())),
            None => (nick_user.to_string(), None),
        };
        Prefix { nick, user, host }
    }
}

impl fmt::Display for Prefix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.nick)?;
        if let Some(u) = &self.user {
            write!(f, "!{u}")?;
        }
        if let Some(h) = &self.host {
            write!(f, "@{h}")?;
        }
        Ok(())
    }
}

/// One IRC line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// IRCv3 tags, in the order received. Values are unescaped.
    pub tags: Vec<(String, Option<String>)>,
    pub prefix: Option<Prefix>,
    /// Command in upper case (`PRIVMSG`) or a three-digit numeric (`001`).
    pub command: String,
    pub params: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ParseError {
    #[error("empty line")]
    Empty,
    #[error("missing command")]
    MissingCommand,
}

impl Message {
    /// Builds an outgoing message without tags or prefix.
    pub fn new(command: &str, params: Vec<String>) -> Message {
        Message {
            tags: Vec::new(),
            prefix: None,
            command: command.to_ascii_uppercase(),
            params,
        }
    }

    /// Looks up a tag value. Returns `Some("")` for a tag present without a value.
    pub fn tag(&self, key: &str) -> Option<&str> {
        self.tags
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_deref().unwrap_or(""))
    }

    /// Nick of the sender, if the prefix exists.
    pub fn source_nick(&self) -> Option<&str> {
        self.prefix.as_ref().map(|p| p.nick.as_str())
    }

    pub fn param(&self, i: usize) -> Option<&str> {
        self.params.get(i).map(String::as_str)
    }

    /// Parses one line. Trailing `\r\n` is tolerated.
    pub fn parse(line: &str) -> Result<Message, ParseError> {
        let mut rest = line.trim_end_matches(['\r', '\n']);
        if rest.trim().is_empty() {
            return Err(ParseError::Empty);
        }

        let mut tags = Vec::new();
        if let Some(stripped) = rest.strip_prefix('@') {
            let (raw_tags, after) = stripped.split_once(' ').unwrap_or((stripped, ""));
            for item in raw_tags.split(';').filter(|s| !s.is_empty()) {
                match item.split_once('=') {
                    Some((k, v)) => tags.push((k.to_string(), Some(unescape_tag_value(v)))),
                    None => tags.push((item.to_string(), None)),
                }
            }
            rest = after.trim_start_matches(' ');
        }

        let mut prefix = None;
        if let Some(stripped) = rest.strip_prefix(':') {
            let (p, after) = stripped.split_once(' ').unwrap_or((stripped, ""));
            prefix = Some(Prefix::parse(p));
            rest = after.trim_start_matches(' ');
        }

        let (command, mut rest) = match rest.split_once(' ') {
            Some((c, r)) => (c, r),
            None => (rest, ""),
        };
        if command.is_empty() {
            return Err(ParseError::MissingCommand);
        }

        let mut params = Vec::new();
        loop {
            rest = rest.trim_start_matches(' ');
            if rest.is_empty() {
                break;
            }
            if let Some(trailing) = rest.strip_prefix(':') {
                params.push(trailing.to_string());
                break;
            }
            match rest.split_once(' ') {
                Some((p, r)) => {
                    params.push(p.to_string());
                    rest = r;
                }
                None => {
                    params.push(rest.to_string());
                    break;
                }
            }
        }

        Ok(Message {
            tags,
            prefix,
            command: command.to_ascii_uppercase(),
            params,
        })
    }

    /// Serializes to a line without the trailing CRLF.
    pub fn to_line(&self) -> String {
        let mut out = String::new();
        if !self.tags.is_empty() {
            out.push('@');
            for (i, (k, v)) in self.tags.iter().enumerate() {
                if i > 0 {
                    out.push(';');
                }
                out.push_str(k);
                if let Some(v) = v {
                    out.push('=');
                    out.push_str(&escape_tag_value(v));
                }
            }
            out.push(' ');
        }
        if let Some(p) = &self.prefix {
            out.push(':');
            out.push_str(&p.to_string());
            out.push(' ');
        }
        out.push_str(&self.command);
        let last = self.params.len().saturating_sub(1);
        for (i, p) in self.params.iter().enumerate() {
            out.push(' ');
            let needs_trailing = p.is_empty() || p.starts_with(':') || p.contains(' ');
            if i == last && needs_trailing {
                out.push(':');
            }
            out.push_str(p);
        }
        out
    }
}

fn unescape_tag_value(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut chars = v.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some(':') => out.push(';'),
            Some('s') => out.push(' '),
            Some('\\') => out.push('\\'),
            Some('r') => out.push('\r'),
            Some('n') => out.push('\n'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

fn escape_tag_value(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    for c in v.chars() {
        match c {
            ';' => out.push_str("\\:"),
            ' ' => out.push_str("\\s"),
            '\\' => out.push_str("\\\\"),
            '\r' => out.push_str("\\r"),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_simple_privmsg() {
        let m = Message::parse(":Kaptan!k@host PRIVMSG #genel :Herkese iyi akşamlar!\r\n").unwrap();
        assert_eq!(m.source_nick(), Some("Kaptan"));
        assert_eq!(m.command, "PRIVMSG");
        assert_eq!(m.params, vec!["#genel", "Herkese iyi akşamlar!"]);
    }

    #[test]
    fn parses_tags_and_escapes() {
        let m = Message::parse("@time=2026-12-17T20:14:00.000Z;msgid=abc;note=a\\sb\\:c;flag :n!u@h PRIVMSG #x :hi")
            .unwrap();
        assert_eq!(m.tag("time"), Some("2026-12-17T20:14:00.000Z"));
        assert_eq!(m.tag("note"), Some("a b;c"));
        assert_eq!(m.tag("flag"), Some(""));
        assert_eq!(m.tag("missing"), None);
    }

    #[test]
    fn parses_numeric_without_trailing_colon() {
        let m = Message::parse(":irc.example 001 Kaptan Welcome").unwrap();
        assert_eq!(m.command, "001");
        assert_eq!(m.params, vec!["Kaptan", "Welcome"]);
    }

    #[test]
    fn parses_no_prefix_and_lowercase_command() {
        let m = Message::parse("ping :12345").unwrap();
        assert_eq!(m.command, "PING");
        assert_eq!(m.params, vec!["12345"]);
    }

    #[test]
    fn empty_trailing_is_kept() {
        let m = Message::parse(":n!u@h TOPIC #x :").unwrap();
        assert_eq!(m.params, vec!["#x", ""]);
    }

    #[test]
    fn rejects_empty() {
        assert_eq!(Message::parse("\r\n"), Err(ParseError::Empty));
    }

    #[test]
    fn roundtrip() {
        let lines = [
            "@a=b\\sc;d :nick!user@host PRIVMSG #chan :hello world",
            "PING :token",
            "JOIN #a",
            ":srv 353 me = #c :@op +voice plain",
        ];
        // Serializing may drop a ':' that is not needed; re-parsing must give the same message.
        for l in lines {
            let m = Message::parse(l).unwrap();
            assert_eq!(Message::parse(&m.to_line()).unwrap(), m, "line: {l}");
        }
        assert_eq!(Message::parse("PING :token").unwrap().to_line(), "PING token");
    }

    #[test]
    fn serializes_trailing_when_needed() {
        let m = Message::new("privmsg", vec!["#x".into(), ":)".into()]);
        assert_eq!(m.to_line(), "PRIVMSG #x ::)");
        let m = Message::new("PRIVMSG", vec!["#x".into(), "tek".into()]);
        assert_eq!(m.to_line(), "PRIVMSG #x tek");
    }
}
