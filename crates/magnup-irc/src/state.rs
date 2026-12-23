//! Per-network state: our nick, server capabilities (ISUPPORT), channels and members.
//!
//! [`NetworkState::apply`] takes each incoming message, updates the state and returns the
//! typed events the UI should show. It has no I/O, so it is fully unit-tested.

use std::collections::{BTreeMap, HashMap};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::event::{BanEntry, Event, ListEntry, MemberInfo, MessageKind, ModeEntry, WhoisInfo};

/// Most channels kept from one `/list` reply (big networks have tens of thousands).
pub const MAX_LIST: usize = 2000;
use crate::message::Message;

/// Magnup roles, mapped from IRC channel prefixes.
///
/// Mapping (see docs/ILK-TUR.md): `~` Founder, `&` SOP, `@` AOP, `%` OP, `+` Voice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Role {
    Founder,
    Sop,
    Aop,
    Op,
    Voice,
    Member,
}

impl Role {
    pub fn from_prefix(c: Option<char>) -> Role {
        match c {
            Some('~') => Role::Founder,
            Some('&') => Role::Sop,
            Some('@') => Role::Aop,
            Some('%') => Role::Op,
            Some('+') => Role::Voice,
            _ => Role::Member,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub nick: String,
    /// Prefix characters held, kept sorted from highest to lowest rank.
    pub prefixes: String,
}

#[derive(Debug, Clone, Default)]
pub struct Channel {
    pub name: String,
    pub topic: Option<String>,
    pub members: BTreeMap<String, Member>,
    /// Channel modes like `n`, `t`, `k` (with its key), `l` (with its limit).
    pub modes: BTreeMap<char, Option<String>>,
    /// NAMES replies arrive in several lines; we collect them until 366.
    names_in_progress: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CaseMapping {
    Ascii,
    Rfc1459,
}

#[derive(Debug, Clone)]
pub struct NetworkState {
    pub me: String,
    /// Our user modes without the sign, e.g. "iwxo".
    pub user_modes: String,
    pub network: Option<String>,
    pub registered: bool,
    pub channels: BTreeMap<String, Channel>,
    /// (mode letter, prefix char), highest rank first. From ISUPPORT PREFIX.
    prefix_modes: Vec<(char, char)>,
    chantypes: String,
    /// Channel modes that always take a parameter (CHANMODES groups A and B).
    modes_with_param: String,
    /// List modes (CHANMODES group A: bans, exceptions); not kept in `Channel::modes`.
    list_modes: String,
    /// Channel modes that take a parameter only when set (CHANMODES group C).
    modes_with_param_when_set: String,
    casemapping: CaseMapping,
    /// `/list` replies collected until 323 (end of list).
    list_buf: Vec<ListEntry>,
    /// Last known `user@host` per folded nick, for ban masks.
    hosts: HashMap<String, String>,
    /// `/whois` reply being collected until 318.
    whois_buf: Option<WhoisInfo>,
    /// Ban list replies per folded channel, until 368.
    ban_buf: HashMap<String, Vec<BanEntry>>,
    /// Away users by folded nick, with their away message (may be empty).
    away: HashMap<String, String>,
    /// Magnup profile picture ids seen, by folded nick (karar 0043).
    avatars: HashMap<String, String>,
}

impl NetworkState {
    pub fn new(nick: &str) -> NetworkState {
        NetworkState {
            me: nick.to_string(),
            user_modes: String::new(),
            network: None,
            registered: false,
            channels: BTreeMap::new(),
            prefix_modes: vec![('q', '~'), ('a', '&'), ('o', '@'), ('h', '%'), ('v', '+')],
            chantypes: "#&".to_string(),
            modes_with_param: "beIk".to_string(),
            list_modes: "beI".to_string(),
            modes_with_param_when_set: "l".to_string(),
            casemapping: CaseMapping::Rfc1459,
            list_buf: Vec::new(),
            hosts: HashMap::new(),
            whois_buf: None,
            ban_buf: HashMap::new(),
            away: HashMap::new(),
            avatars: HashMap::new(),
        }
    }

    pub fn is_away(&self, nick: &str) -> bool {
        self.away.contains_key(&self.fold(nick))
    }

    /// Members-changed events for every channel the nick is in.
    fn member_events_for(&self, nick: &str) -> Vec<Event> {
        let key = self.fold(nick);
        self.channels
            .values()
            .filter(|c| c.members.contains_key(&key))
            .map(|c| self.members_event(&c.name))
            .collect()
    }

    /// The window a message to `target` from `from` belongs to.
    fn buffer_for(&self, target: &str, from: &str) -> String {
        if self.is_channel(target) {
            self.display_channel(target)
        } else if self.is_me(from) {
            target.to_string()
        } else {
            from.to_string()
        }
    }

    /// Last known `user@host` of a nick, if we have seen it.
    pub fn host_of(&self, nick: &str) -> Option<&str> {
        self.hosts.get(&self.fold(nick)).map(String::as_str)
    }

    /// Current modes of a channel, sorted by letter.
    pub fn channel_modes(&self, channel: &str) -> Vec<ModeEntry> {
        self.channel(channel)
            .map(|c| {
                c.modes
                    .iter()
                    .map(|(m, p)| ModeEntry {
                        mode: m.to_string(),
                        param: p.clone(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Our own prefixes in a channel (e.g. `"@"`).
    pub fn my_prefixes(&self, channel: &str) -> String {
        let me = self.fold(&self.me);
        self.channel(channel)
            .and_then(|c| c.members.get(&me))
            .map(|m| m.prefixes.clone())
            .unwrap_or_default()
    }

    fn modes_event(&self, channel: &str) -> Event {
        Event::ChannelModes {
            channel: self.display_channel(channel),
            modes: self.channel_modes(channel),
        }
    }

    /// Case-folds a nick or channel name according to the server's CASEMAPPING.
    pub fn fold(&self, s: &str) -> String {
        s.chars()
            .map(|c| match (self.casemapping, c) {
                (CaseMapping::Rfc1459, '[') => '{',
                (CaseMapping::Rfc1459, ']') => '}',
                (CaseMapping::Rfc1459, '\\') => '|',
                (CaseMapping::Rfc1459, '~') => '^',
                _ => c.to_ascii_lowercase(),
            })
            .collect()
    }

    /// True if a `/whois` reply for this nick is being collected.
    fn whois_for(&self, nick: Option<&str>) -> bool {
        match (&self.whois_buf, nick) {
            (Some(w), Some(n)) => self.fold(&w.nick) == self.fold(n),
            _ => false,
        }
    }

    pub fn is_channel(&self, target: &str) -> bool {
        target.chars().next().is_some_and(|c| self.chantypes.contains(c))
    }

    fn user_modes_event(&self) -> Event {
        Event::UserModes {
            modes: self.user_modes.clone(),
            oper: self.user_modes.contains('o') || self.user_modes.contains('O'),
        }
    }

    pub fn is_me(&self, nick: &str) -> bool {
        self.fold(nick) == self.fold(&self.me)
    }

    pub fn channel(&self, name: &str) -> Option<&Channel> {
        self.channels.get(&self.fold(name))
    }

    /// Members of a channel sorted by role, then nick.
    pub fn member_list(&self, channel: &str) -> Vec<MemberInfo> {
        let Some(ch) = self.channel(channel) else {
            return Vec::new();
        };
        let mut list: Vec<MemberInfo> = ch
            .members
            .values()
            .map(|m| MemberInfo {
                nick: m.nick.clone(),
                role: Role::from_prefix(m.prefixes.chars().next()),
                prefixes: m.prefixes.clone(),
                away: self.away.contains_key(&self.fold(&m.nick)),
            })
            .collect();
        list.sort_by(|a, b| {
            a.role
                .cmp(&b.role)
                .then_with(|| a.nick.to_lowercase().cmp(&b.nick.to_lowercase()))
        });
        list
    }

    fn is_prefix_char(&self, c: char) -> bool {
        self.prefix_modes.iter().any(|(_, p)| *p == c)
    }

    fn rank(&self, prefix: char) -> usize {
        self.prefix_modes
            .iter()
            .position(|(_, p)| *p == prefix)
            .unwrap_or(usize::MAX)
    }

    fn sort_prefixes(&self, s: &str) -> String {
        let mut v: Vec<char> = s.chars().collect();
        v.sort_by_key(|c| self.rank(*c));
        v.dedup();
        v.into_iter().collect()
    }

    fn members_event(&self, channel: &str) -> Event {
        Event::Members {
            channel: self.display_channel(channel),
            members: self.member_list(channel),
        }
    }

    fn display_channel(&self, name: &str) -> String {
        self.channel(name)
            .map(|c| c.name.clone())
            .unwrap_or_else(|| name.to_string())
    }

    /// Updates the state with one incoming message and returns the events to show.
    pub fn apply(&mut self, msg: &Message) -> Vec<Event> {
        let nick = msg.source_nick().unwrap_or("").to_string();
        if let Some(p) = &msg.prefix {
            if let (Some(u), Some(h)) = (&p.user, &p.host) {
                self.hosts.insert(self.fold(&p.nick), format!("{u}@{h}"));
            }
        }
        match msg.command.as_str() {
            "001" => {
                if let Some(me) = msg.param(0) {
                    self.me = me.to_string();
                }
                self.registered = true;
                vec![Event::Registered {
                    nick: self.me.clone(),
                    network: self.network.clone(),
                }]
            }
            "005" => {
                self.apply_isupport(msg);
                Vec::new()
            }
            "JOIN" => {
                let Some(chan) = msg.param(0) else { return Vec::new() };
                let key = self.fold(chan);
                let is_self = self.is_me(&nick);
                if is_self {
                    self.channels.insert(
                        key.clone(),
                        Channel {
                            name: chan.to_string(),
                            ..Default::default()
                        },
                    );
                }
                if let Some(ch) = self.channels.get_mut(&key) {
                    let nkey = fold_with(self.casemapping, &nick);
                    ch.members.insert(
                        nkey,
                        Member {
                            nick: nick.clone(),
                            prefixes: String::new(),
                        },
                    );
                }
                let mut ev = vec![Event::Join {
                    channel: chan.to_string(),
                    nick,
                    is_self,
                }];
                if !is_self {
                    ev.push(self.members_event(chan));
                }
                ev
            }
            "PART" => {
                let Some(chan) = msg.param(0) else { return Vec::new() };
                let key = self.fold(chan);
                let is_self = self.is_me(&nick);
                let name = self.display_channel(chan);
                if is_self {
                    self.channels.remove(&key);
                } else if let Some(ch) = self.channels.get_mut(&key) {
                    ch.members.remove(&fold_with(self.casemapping, &nick));
                }
                let mut ev = vec![Event::Part {
                    channel: name.clone(),
                    nick,
                    reason: msg.param(1).map(str::to_string),
                    is_self,
                }];
                if !is_self {
                    ev.push(self.members_event(&name));
                }
                ev
            }
            "QUIT" => {
                let nkey = self.fold(&nick);
                let mut channels = Vec::new();
                for ch in self.channels.values_mut() {
                    if ch.members.remove(&nkey).is_some() {
                        channels.push(ch.name.clone());
                    }
                }
                let mut ev = vec![Event::Quit {
                    nick,
                    reason: msg.param(0).map(str::to_string),
                    channels: channels.clone(),
                }];
                for c in &channels {
                    ev.push(self.members_event(c));
                }
                ev
            }
            "NICK" => {
                let Some(new) = msg.param(0) else { return Vec::new() };
                let is_self = self.is_me(&nick);
                if is_self {
                    self.me = new.to_string();
                }
                let old_key = self.fold(&nick);
                let new_key = self.fold(new);
                if let Some(h) = self.hosts.remove(&old_key) {
                    self.hosts.insert(new_key.clone(), h);
                }
                let mut channels = Vec::new();
                for ch in self.channels.values_mut() {
                    if let Some(mut m) = ch.members.remove(&old_key) {
                        m.nick = new.to_string();
                        ch.members.insert(new_key.clone(), m);
                        channels.push(ch.name.clone());
                    }
                }
                let mut ev = vec![Event::NickChange {
                    old: nick,
                    new: new.to_string(),
                    is_self,
                    channels: channels.clone(),
                }];
                for c in &channels {
                    ev.push(self.members_event(c));
                }
                ev
            }
            "KICK" => {
                let (Some(chan), Some(target)) = (msg.param(0), msg.param(1)) else {
                    return Vec::new();
                };
                let key = self.fold(chan);
                let is_self = self.is_me(target);
                let name = self.display_channel(chan);
                if is_self {
                    self.channels.remove(&key);
                } else if let Some(ch) = self.channels.get_mut(&key) {
                    ch.members.remove(&fold_with(self.casemapping, target));
                }
                let mut ev = vec![Event::Kick {
                    channel: name.clone(),
                    nick: target.to_string(),
                    by: nick,
                    reason: msg.param(2).map(str::to_string),
                    is_self,
                }];
                if !is_self {
                    ev.push(self.members_event(&name));
                }
                ev
            }
            "TOPIC" => {
                let Some(chan) = msg.param(0) else { return Vec::new() };
                let topic = msg.param(1).filter(|t| !t.is_empty()).map(str::to_string);
                if let Some(ch) = self.channels.get_mut(&fold_with(self.casemapping, chan)) {
                    ch.topic = topic.clone();
                }
                vec![Event::Topic {
                    channel: self.display_channel(chan),
                    topic,
                    set_by: Some(nick),
                }]
            }
            "332" => {
                let Some(chan) = msg.param(1) else { return Vec::new() };
                let topic = msg.param(2).filter(|t| !t.is_empty()).map(str::to_string);
                if let Some(ch) = self.channels.get_mut(&fold_with(self.casemapping, chan)) {
                    ch.topic = topic.clone();
                }
                vec![Event::Topic {
                    channel: self.display_channel(chan),
                    topic,
                    set_by: None,
                }]
            }
            "353" => {
                // :server 353 me = #chan :@op +voice nick!user@host
                let (Some(chan), Some(names)) = (msg.param(2), msg.param(3)) else {
                    return Vec::new();
                };
                let key = self.fold(chan);
                let parsed: Vec<(String, String)> = names
                    .split(' ')
                    .filter(|s| !s.is_empty())
                    .map(|entry| {
                        let split = entry.find(|c: char| !self.is_prefix_char(c)).unwrap_or(entry.len());
                        let (prefixes, rest) = entry.split_at(split);
                        let nick = rest.split('!').next().unwrap_or(rest).to_string();
                        (self.sort_prefixes(prefixes), nick)
                    })
                    .collect();
                let cm = self.casemapping;
                if let Some(ch) = self.channels.get_mut(&key) {
                    if !ch.names_in_progress {
                        ch.members.clear();
                        ch.names_in_progress = true;
                    }
                    for (prefixes, nick) in parsed {
                        ch.members.insert(fold_with(cm, &nick), Member { nick, prefixes });
                    }
                }
                Vec::new()
            }
            "366" => {
                let Some(chan) = msg.param(1) else { return Vec::new() };
                if let Some(ch) = self.channels.get_mut(&fold_with(self.casemapping, chan)) {
                    ch.names_in_progress = false;
                }
                vec![self.members_event(chan)]
            }
            "AWAY" => {
                // away-notify: AWAY :message (away) or AWAY (back)
                let key = self.fold(&nick);
                let message = msg.param(0).map(str::to_string);
                match &message {
                    Some(m) => self.away.insert(key, m.clone()),
                    None => self.away.remove(&key),
                };
                let mut ev = vec![Event::Away {
                    nick: nick.clone(),
                    message,
                }];
                ev.extend(self.member_events_for(&nick));
                ev
            }
            "352" => {
                // :server 352 me #chan user host server nick flags :hops realname
                let (Some(u), Some(h), Some(n), Some(flags)) = (msg.param(2), msg.param(3), msg.param(5), msg.param(6))
                else {
                    return Vec::new();
                };
                let key = self.fold(n);
                self.hosts.insert(key.clone(), format!("{u}@{h}"));
                if flags.starts_with('G') {
                    self.away.entry(key).or_default();
                } else {
                    self.away.remove(&key);
                }
                Vec::new()
            }
            "315" => match msg.param(1) {
                Some(chan) if self.is_channel(chan) => vec![self.members_event(chan)],
                _ => Vec::new(),
            },
            "305" => vec![Event::SelfAway { away: false }],
            "306" => vec![Event::SelfAway { away: true }],
            "TAGMSG" => {
                let Some(target) = msg.param(0) else { return Vec::new() };
                let buffer = self.buffer_for(target, &nick);
                let is_self = self.is_me(&nick);
                if let (Some(emoji), Some(id)) = (msg.tag("+draft/react"), msg.tag("+draft/reply")) {
                    if !emoji.is_empty() && !id.is_empty() {
                        return vec![Event::Reaction {
                            buffer,
                            from: nick,
                            msgid: id.to_string(),
                            emoji: emoji.to_string(),
                            is_self,
                        }];
                    }
                }
                match msg.tag("+typing") {
                    Some(state) if !is_self => vec![Event::Typing {
                        buffer,
                        nick,
                        state: state.to_string(),
                    }],
                    _ => Vec::new(),
                }
            }
            "324" => {
                // :server 324 me #chan +ntkl key 50
                let Some(chan) = msg.param(1) else { return Vec::new() };
                let key = self.fold(chan);
                let modestr = msg.param(2).unwrap_or("").to_string();
                let mut args = msg.params.iter().skip(3);
                let mut modes = BTreeMap::new();
                for c in modestr.chars().filter(|c| *c != '+') {
                    let takes = self.modes_with_param.contains(c) || self.modes_with_param_when_set.contains(c);
                    let param = if takes { args.next().cloned() } else { None };
                    if !self.list_modes.contains(c) {
                        modes.insert(c, param);
                    }
                }
                if let Some(ch) = self.channels.get_mut(&key) {
                    ch.modes = modes;
                }
                vec![self.modes_event(chan)]
            }
            "311" => {
                // :server 311 me nick user host * :realname
                let (Some(n), Some(u), Some(h)) = (msg.param(1), msg.param(2), msg.param(3)) else {
                    return Vec::new();
                };
                self.hosts.insert(self.fold(n), format!("{u}@{h}"));
                self.whois_buf = Some(WhoisInfo {
                    nick: n.to_string(),
                    user: u.to_string(),
                    host: h.to_string(),
                    realname: msg.params.last().cloned().unwrap_or_default(),
                    ..Default::default()
                });
                Vec::new()
            }
            "312" | "313" | "317" | "319" | "330" | "671" | "307" | "320" | "338" | "378" | "379" | "276" | "301"
                if self.whois_for(msg.param(1)) =>
            {
                let w = self.whois_buf.as_mut().expect("checked by whois_for");
                let last = msg.params.last().cloned().unwrap_or_default();
                match msg.command.as_str() {
                    "312" => {
                        w.server = msg.param(2).map(str::to_string);
                        w.server_info = Some(last);
                    }
                    "313" => w.operator = true,
                    "317" => {
                        w.idle_secs = msg.param(2).and_then(|v| v.parse().ok());
                        w.signon = msg.param(3).and_then(|v| v.parse().ok());
                    }
                    "319" => w
                        .channels
                        .extend(last.split(' ').filter(|c| !c.is_empty()).map(str::to_string)),
                    "330" => w.account = msg.param(2).map(str::to_string),
                    "671" => w.secure = true,
                    "301" => w.away = Some(last),
                    _ => w.extra.push(last),
                }
                Vec::new()
            }
            "318" => match self.whois_buf.take() {
                Some(info) => vec![Event::Whois { info: Box::new(info) }],
                None => Vec::new(),
            },
            "401" => vec![Event::NoSuchNick {
                nick: msg.param(1).unwrap_or("").to_string(),
            }],
            "367" => {
                // :server 367 me #chan mask [setter [time]]
                let (Some(chan), Some(mask)) = (msg.param(1), msg.param(2)) else {
                    return Vec::new();
                };
                let entry = BanEntry {
                    mask: mask.to_string(),
                    set_by: msg.param(3).map(|s| s.split('!').next().unwrap_or(s).to_string()),
                    set_at: msg.param(4).and_then(|t| t.parse().ok()),
                };
                self.ban_buf.entry(self.fold(chan)).or_default().push(entry);
                Vec::new()
            }
            "368" => {
                let Some(chan) = msg.param(1) else { return Vec::new() };
                let bans = self.ban_buf.remove(&self.fold(chan)).unwrap_or_default();
                vec![Event::BanList {
                    channel: self.display_channel(chan),
                    bans,
                }]
            }
            "329" => Vec::new(), // channel creation time
            "321" => {
                self.list_buf.clear();
                Vec::new()
            }
            "322" => {
                // :server 322 me #channel users :topic
                if let Some(name) = msg.param(1) {
                    self.list_buf.push(ListEntry {
                        name: name.to_string(),
                        users: msg.param(2).and_then(|u| u.parse().ok()).unwrap_or(0),
                        topic: crate::format::strip(msg.param(3).unwrap_or("")),
                    });
                }
                Vec::new()
            }
            "323" => {
                let mut channels = std::mem::take(&mut self.list_buf);
                let total = channels.len();
                channels.sort_by(|a, b| b.users.cmp(&a.users).then_with(|| a.name.cmp(&b.name)));
                channels.truncate(MAX_LIST);
                vec![Event::ChannelList { channels, total }]
            }
            "MODE" => self.apply_mode(msg, nick),
            // RPL_UMODEIS: "+iwx"
            "221" => {
                let m = msg.param(1).unwrap_or("").trim_start_matches('+').to_string();
                self.user_modes = m;
                vec![self.user_modes_event()]
            }
            // RPL_YOUREOPER: some servers send the +o MODE only after this, some never.
            "381" => {
                if !self.user_modes.contains('o') {
                    self.user_modes.push('o');
                }
                vec![Event::ServerText { text: msg.params.iter().skip(1).cloned().collect::<Vec<_>>().join(" ") }, self.user_modes_event()]
            }
            "PRIVMSG" | "NOTICE" => self.apply_message(msg, nick),
            "ERROR" => vec![Event::ServerText {
                text: msg.param(0).unwrap_or("").to_string(),
            }],
            // Numerics and anything else worth showing in the server buffer.
            cmd if cmd.len() == 3 && cmd.chars().all(|c| c.is_ascii_digit()) => {
                let text = msg.params.iter().skip(1).cloned().collect::<Vec<_>>().join(" ");
                if text.is_empty() {
                    Vec::new()
                } else {
                    vec![Event::ServerText { text }]
                }
            }
            _ => Vec::new(),
        }
    }

    fn apply_isupport(&mut self, msg: &Message) {
        // :server 005 me TOKEN=value TOKEN ... :are supported by this server
        let last = msg.params.len().saturating_sub(1);
        for token in msg.params.iter().take(last).skip(1) {
            let (key, value) = token.split_once('=').unwrap_or((token.as_str(), ""));
            match key {
                "PREFIX" => {
                    // (qaohv)~&@%+
                    if let Some((modes, prefixes)) = value.strip_prefix('(').and_then(|v| v.split_once(')')) {
                        let pairs: Vec<(char, char)> = modes.chars().zip(prefixes.chars()).collect();
                        if !pairs.is_empty() {
                            self.prefix_modes = pairs;
                        }
                    }
                }
                "CHANTYPES" if !value.is_empty() => self.chantypes = value.to_string(),
                "CHANMODES" => {
                    let groups: Vec<&str> = value.split(',').collect();
                    if groups.len() >= 3 {
                        self.modes_with_param = format!("{}{}", groups[0], groups[1]);
                        self.list_modes = groups[0].to_string();
                        self.modes_with_param_when_set = groups[2].to_string();
                    }
                }
                "CASEMAPPING" => {
                    self.casemapping = if value == "ascii" {
                        CaseMapping::Ascii
                    } else {
                        CaseMapping::Rfc1459
                    };
                }
                "NETWORK" if !value.is_empty() => self.network = Some(value.to_string()),
                _ => {}
            }
        }
    }

    fn apply_mode(&mut self, msg: &Message, by: String) -> Vec<Event> {
        let Some(target) = msg.param(0) else { return Vec::new() };
        if !self.is_channel(target) {
            if !self.is_me(target) {
                return Vec::new();
            }
            // Our own user modes.
            let mut adding = true;
            for c in msg.param(1).unwrap_or("").chars() {
                match c {
                    '+' => adding = true,
                    '-' => adding = false,
                    c if adding => {
                        if !self.user_modes.contains(c) {
                            self.user_modes.push(c);
                        }
                    }
                    c => self.user_modes = self.user_modes.replace(c, ""),
                }
            }
            return vec![self.user_modes_event()];
        }
        let Some(modestr) = msg.param(1) else { return Vec::new() };
        let mut args = msg.params.iter().skip(2);
        let mut adding = true;
        let mut roles_changed = false;
        let mut modes_changed = false;
        let key = self.fold(target);
        for c in modestr.chars() {
            match c {
                '+' => adding = true,
                '-' => adding = false,
                _ => {
                    if let Some(&(_, prefix)) = self.prefix_modes.iter().find(|(m, _)| *m == c) {
                        let Some(nick) = args.next() else { continue };
                        let nkey = self.fold(nick);
                        let sorted = |s: &str| self.sort_prefixes(s);
                        let new_prefixes = self.channels.get(&key).and_then(|ch| ch.members.get(&nkey)).map(|m| {
                            if adding {
                                sorted(&format!("{}{}", m.prefixes, prefix))
                            } else {
                                m.prefixes.replace(prefix, "")
                            }
                        });
                        if let (Some(p), Some(ch)) = (new_prefixes, self.channels.get_mut(&key)) {
                            if let Some(m) = ch.members.get_mut(&nkey) {
                                m.prefixes = p;
                                roles_changed = true;
                            }
                        }
                    } else if self.list_modes.contains(c) {
                        args.next(); // ban/exception lists are not kept as modes
                    } else {
                        let takes =
                            self.modes_with_param.contains(c) || (adding && self.modes_with_param_when_set.contains(c));
                        let param = if takes { args.next().cloned() } else { None };
                        if let Some(ch) = self.channels.get_mut(&key) {
                            if adding {
                                ch.modes.insert(c, param);
                            } else {
                                ch.modes.remove(&c);
                            }
                            modes_changed = true;
                        }
                    }
                }
            }
        }
        let modes = msg.params.iter().skip(1).cloned().collect::<Vec<_>>().join(" ");
        let mut ev = vec![Event::Mode {
            channel: self.display_channel(target),
            by,
            modes,
        }];
        if roles_changed {
            ev.push(self.members_event(target));
        }
        if modes_changed {
            ev.push(self.modes_event(target));
        }
        ev
    }

    /// Notes a Magnup picture id; an event only when it is new or changed.
    fn note_avatar(&mut self, nick: &str, id: &str) -> Option<Event> {
        if !crate::client::valid_avatar_id(id) || nick.is_empty() || self.is_me(nick) {
            return None;
        }
        let key = self.fold(nick);
        if self.avatars.get(&key).is_some_and(|x| x == id) {
            return None;
        }
        self.avatars.insert(key, id.to_string());
        Some(Event::Profile { nick: nick.to_string(), avatar: id.to_string() })
    }

    fn apply_message(&mut self, msg: &Message, from: String) -> Vec<Event> {
        let mut out: Vec<Event> = msg.tag(crate::client::AVATAR_TAG).and_then(|id| self.note_avatar(&from, id)).into_iter().collect();
        out.extend(self.apply_message_inner(msg, from));
        out
    }

    fn apply_message_inner(&mut self, msg: &Message, from: String) -> Vec<Event> {
        let (Some(target), Some(text)) = (msg.param(0), msg.param(1)) else {
            return Vec::new();
        };
        let mut kind = if msg.command == "NOTICE" {
            MessageKind::Notice
        } else {
            MessageKind::Privmsg
        };
        let mut text = text.to_string();

        // CTCP: \x01COMMAND args\x01
        if let Some(inner) = text.strip_prefix('\x01') {
            let inner = inner.strip_suffix('\x01').unwrap_or(inner);
            let (cmd, rest) = inner.split_once(' ').unwrap_or((inner, ""));
            if cmd.eq_ignore_ascii_case("ACTION") {
                kind = MessageKind::Action;
                text = rest.to_string();
            } else if msg.command == "PRIVMSG" && cmd.eq_ignore_ascii_case("NUDGE") {
                let is_self = self.is_me(&from);
                return vec![Event::Nudge {
                    buffer: self.buffer_for(target, &from),
                    from,
                    is_self,
                }];
            } else if msg.command == "PRIVMSG" && cmd.eq_ignore_ascii_case("MAGNUPWINK") {
                let is_self = self.is_me(&from);
                let name = rest.split_whitespace().next().unwrap_or("").to_string();
                return vec![Event::Wink {
                    buffer: self.buffer_for(target, &from),
                    from,
                    name,
                    is_self,
                }];
            } else if msg.command == "NOTICE" && cmd.eq_ignore_ascii_case("MAGNUPPROFILE") {
                // The answer to our question: "avatar=<id>".
                let id = rest.split_whitespace().find_map(|kv| kv.strip_prefix("avatar=")).unwrap_or("");
                return self.note_avatar(&from, id).into_iter().collect();
            } else {
                // Other CTCP requests (VERSION, PING) are answered by the client, not shown.
                return Vec::new();
            }
        }

        let is_self = self.is_me(&from);
        // Messages before registration or from the server itself go to the server buffer.
        if from.is_empty()
            || from.contains('.') && !self.is_channel(target) && msg.prefix.as_ref().is_some_and(|p| p.user.is_none())
        {
            return vec![Event::ServerText { text }];
        }
        let buffer = if self.is_channel(target) {
            self.display_channel(target)
        } else if is_self {
            target.to_string()
        } else {
            from.clone()
        };
        vec![Event::Message {
            buffer,
            from,
            text,
            kind,
            is_self,
            server_time: msg.tag("time").map(str::to_string),
            received_ms: now_ms(),
            msgid: msg.tag("msgid").filter(|m| !m.is_empty()).map(str::to_string),
            reply_to: msg.tag("+draft/reply").filter(|m| !m.is_empty()).map(str::to_string),
        }]
    }
}

fn fold_with(cm: CaseMapping, s: &str) -> String {
    let mut st = NetworkState::new("");
    st.casemapping = cm;
    st.fold(s)
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(st: &mut NetworkState, lines: &[&str]) -> Vec<Event> {
        lines
            .iter()
            .flat_map(|l| st.apply(&Message::parse(l).unwrap()))
            .collect()
    }

    #[test]
    fn own_user_modes_and_oper() {
        let mut st = NetworkState::new("MaviS");
        feed(&mut st, &[":srv 001 MaviS :Hoş geldin"]);
        let ev = feed(&mut st, &[":MaviS MODE MaviS :+iwx"]);
        assert_eq!(ev, vec![Event::UserModes { modes: "iwx".into(), oper: false }]);
        let ev = feed(&mut st, &[":srv 381 MaviS :You are now an IRC operator"]);
        assert!(ev.contains(&Event::UserModes { modes: "iwxo".into(), oper: true }));
        let ev = feed(&mut st, &[":MaviS MODE MaviS :-o"]);
        assert_eq!(ev, vec![Event::UserModes { modes: "iwx".into(), oper: false }]);
        // Someone else's modes are not ours.
        assert!(feed(&mut st, &[":srv MODE Baska :+o"]).is_empty());
    }

    fn joined() -> NetworkState {
        let mut st = NetworkState::new("MaviS");
        feed(
            &mut st,
            &[
                ":srv 001 MaviS :Welcome",
                ":srv 005 MaviS PREFIX=(qaohv)~&@%+ CHANTYPES=# NETWORK=TestNet CASEMAPPING=rfc1459 :are supported",
                ":MaviS!m@h JOIN #Genel",
                ":srv 353 MaviS = #Genel :~Iris &Kaptan @Ayisigi %Serseri +Ruzgar MaviS",
                ":srv 366 MaviS #Genel :End of /NAMES list.",
            ],
        );
        st
    }

    #[test]
    fn registration_and_isupport() {
        let st = joined();
        assert!(st.registered);
        assert_eq!(st.network.as_deref(), Some("TestNet"));
    }

    #[test]
    fn names_map_to_roles_in_order() {
        let st = joined();
        let roles: Vec<(String, Role)> = st.member_list("#genel").into_iter().map(|m| (m.nick, m.role)).collect();
        assert_eq!(
            roles,
            vec![
                ("Iris".into(), Role::Founder),
                ("Kaptan".into(), Role::Sop),
                ("Ayisigi".into(), Role::Aop),
                ("Serseri".into(), Role::Op),
                ("Ruzgar".into(), Role::Voice),
                ("MaviS".into(), Role::Member),
            ]
        );
    }

    #[test]
    fn multi_prefix_and_userhost_in_names() {
        let mut st = NetworkState::new("me");
        feed(
            &mut st,
            &[
                ":me!u@h JOIN #a",
                ":srv 353 me = #a :+@op!u@h me",
                ":srv 366 me #a :End",
            ],
        );
        let m = st.member_list("#a");
        assert_eq!(m[0].nick, "op");
        assert_eq!(m[0].prefixes, "@+");
        assert_eq!(m[0].role, Role::Aop);
    }

    #[test]
    fn mode_changes_role() {
        let mut st = joined();
        let ev = feed(&mut st, &[":Iris!i@h MODE #Genel +o-v Ruzgar Ruzgar"]);
        assert!(ev.iter().any(|e| matches!(e, Event::Mode { .. })));
        let r = st
            .member_list("#Genel")
            .into_iter()
            .find(|m| m.nick == "Ruzgar")
            .unwrap();
        assert_eq!(r.role, Role::Aop);
        assert_eq!(r.prefixes, "@");
    }

    #[test]
    fn mode_with_other_params_keeps_alignment() {
        let mut st = joined();
        feed(&mut st, &[":Iris!i@h MODE #Genel +kv secret Ruzgar"]);
        let r = st
            .member_list("#Genel")
            .into_iter()
            .find(|m| m.nick == "Ruzgar")
            .unwrap();
        assert_eq!(r.prefixes, "+");
    }

    #[test]
    fn join_part_quit_nick() {
        let mut st = joined();
        feed(&mut st, &[":Delta!d@h JOIN #Genel"]);
        assert!(st.channel("#genel").unwrap().members.contains_key("delta"));
        feed(&mut st, &[":Delta!d@h PART #Genel :bye"]);
        assert!(!st.channel("#genel").unwrap().members.contains_key("delta"));
        let ev = feed(&mut st, &[":Kaptan!k@h NICK Kaptan2"]);
        assert!(matches!(&ev[0], Event::NickChange { channels, .. } if channels == &vec!["#Genel".to_string()]));
        let ev = feed(&mut st, &[":Kaptan2!k@h QUIT :gitti"]);
        assert!(matches!(&ev[0], Event::Quit { channels, .. } if channels.len() == 1));
    }

    #[test]
    fn rfc1459_casefolding() {
        let mut st = joined();
        feed(&mut st, &[":Nick[1]!u@h JOIN #Genel"]);
        assert!(st.channel("#GENEL").unwrap().members.contains_key("nick{1}"));
    }

    #[test]
    fn self_part_and_kick_remove_channel() {
        let mut st = joined();
        feed(&mut st, &[":Iris!i@h KICK #Genel MaviS :kural ihlali"]);
        assert!(st.channel("#Genel").is_none());
    }

    #[test]
    fn messages_route_to_buffers() {
        let mut st = joined();
        let ev = feed(
            &mut st,
            &[":Kaptan!k@h PRIVMSG #Genel :Selam", ":Kaptan!k@h PRIVMSG MaviS :özel"],
        );
        assert!(matches!(&ev[0], Event::Message { buffer, .. } if buffer == "#Genel"));
        assert!(matches!(&ev[1], Event::Message { buffer, .. } if buffer == "Kaptan"));
        // Echoed own private message goes to the recipient's buffer.
        let ev = feed(&mut st, &[":MaviS!m@h PRIVMSG Kaptan :cevap"]);
        assert!(matches!(&ev[0], Event::Message { buffer, is_self: true, .. } if buffer == "Kaptan"));
    }

    #[test]
    fn action_and_ctcp() {
        let mut st = joined();
        let ev = feed(
            &mut st,
            &[
                ":Kaptan!k@h PRIVMSG #Genel :\x01ACTION el sallar\x01",
                ":Kaptan!k@h PRIVMSG MaviS :\x01VERSION\x01",
            ],
        );
        assert_eq!(ev.len(), 1);
        assert!(matches!(&ev[0], Event::Message { kind: MessageKind::Action, text, .. } if text == "el sallar"));
    }

    #[test]
    fn server_notice_goes_to_server_buffer() {
        let mut st = NetworkState::new("me");
        let ev = feed(&mut st, &[":irc.example.net NOTICE * :*** Looking up your hostname"]);
        assert!(matches!(&ev[0], Event::ServerText { .. }));
    }

    #[test]
    fn channel_list_is_collected_and_sorted() {
        let mut st = joined();
        let ev = feed(
            &mut st,
            &[
                ":srv 321 MaviS Channel :Users Name",
                ":srv 322 MaviS #kucuk 3 :az kişi",
                ":srv 322 MaviS #buyuk 120 :\x02çok\x02 kişi",
                ":srv 323 MaviS :End of /LIST",
            ],
        );
        assert_eq!(ev.len(), 1);
        let Event::ChannelList { channels, total } = &ev[0] else {
            panic!("expected list")
        };
        assert_eq!(*total, 2);
        assert_eq!(channels[0].name, "#buyuk");
        assert_eq!(channels[0].users, 120);
        assert_eq!(channels[1].topic, "az kişi");
    }

    #[test]
    fn channel_modes_from_324_and_mode_changes() {
        let mut st = joined();
        let ev = feed(&mut st, &[":srv 324 MaviS #Genel +ntkl gizli 50"]);
        assert!(matches!(&ev[0], Event::ChannelModes { modes, .. } if modes.len() == 4));
        let m: Vec<(String, Option<String>)> = st
            .channel_modes("#genel")
            .into_iter()
            .map(|e| (e.mode, e.param))
            .collect();
        assert!(m.contains(&("k".into(), Some("gizli".into()))));
        assert!(m.contains(&("l".into(), Some("50".into()))));
        // -k needs a parameter on some servers, -l does not; +m adds; +b is a list and is ignored.
        feed(&mut st, &[":Iris!i@h MODE #Genel +mb-l *!*@spam"]);
        let letters: String = st.channel_modes("#genel").into_iter().map(|e| e.mode).collect();
        assert_eq!(letters, "kmnt");
        assert_eq!(
            st.channel("#genel").unwrap().members.len(),
            6,
            "ban must not touch members"
        );
    }

    #[test]
    fn whois_is_collected() {
        let mut st = joined();
        let ev = feed(
            &mut st,
            &[
                ":srv 311 MaviS Kaptan kaptan host.example * :Kaptan Bey",
                ":srv 319 MaviS Kaptan :&#Genel #teknoloji",
                ":srv 312 MaviS Kaptan irc.example :Test sunucusu",
                ":srv 317 MaviS Kaptan 120 1797500000 :seconds idle, signon time",
                ":srv 330 MaviS Kaptan kaptanacc :is logged in as",
                ":srv 671 MaviS Kaptan :is using a secure connection",
                ":srv 318 MaviS Kaptan :End of /WHOIS list.",
            ],
        );
        assert_eq!(ev.len(), 1);
        let Event::Whois { info } = &ev[0] else {
            panic!("expected whois")
        };
        assert_eq!(info.realname, "Kaptan Bey");
        assert_eq!(info.channels, vec!["&#Genel", "#teknoloji"]);
        assert_eq!(info.idle_secs, Some(120));
        assert_eq!(info.account.as_deref(), Some("kaptanacc"));
        assert!(info.secure);
        assert_eq!(st.host_of("kaptan"), Some("kaptan@host.example"));
    }

    #[test]
    fn no_such_nick_and_ban_list() {
        let mut st = joined();
        let ev = feed(&mut st, &[":srv 401 MaviS Yok :No such nick/channel"]);
        assert_eq!(ev, vec![Event::NoSuchNick { nick: "Yok".into() }]);
        let ev = feed(
            &mut st,
            &[
                ":srv 367 MaviS #Genel *!*@spam.host Iris!i@h 1797500000",
                ":srv 367 MaviS #Genel troll!*@*",
                ":srv 368 MaviS #Genel :End of Channel Ban List",
            ],
        );
        let Event::BanList { channel, bans } = &ev[0] else {
            panic!("expected ban list")
        };
        assert_eq!(channel, "#Genel");
        assert_eq!(bans.len(), 2);
        assert_eq!(bans[0].set_by.as_deref(), Some("Iris"));
        assert_eq!(bans[1].set_at, None);
    }

    #[test]
    fn hosts_are_learned_from_prefixes() {
        let mut st = joined();
        feed(
            &mut st,
            &[":Delta!delta@1.2.3.4 JOIN #Genel", ":Delta!delta@1.2.3.4 NICK Delta2"],
        );
        assert_eq!(st.host_of("delta2"), Some("delta@1.2.3.4"));
    }

    #[test]
    fn magnup_profile_pictures_from_tags_and_ctcp() {
        let mut st = joined();
        let id = "0123456789abcdef0123456789abcdef";
        let ev = feed(&mut st, &[&format!("@+magnup.com/avatar={id} :Kaptan!k@h PRIVMSG #Genel :selam")]);
        assert!(matches!(&ev[0], Event::Profile { nick, avatar } if nick == "Kaptan" && avatar == id));
        assert!(matches!(&ev[1], Event::Message { .. }));
        // The same id again: no new event.
        let ev = feed(&mut st, &[&format!("@+magnup.com/avatar={id} :Kaptan!k@h PRIVMSG #Genel :yine")]);
        assert_eq!(ev.len(), 1);
        // A CTCP answer, and junk ignored.
        let other = "fedcba9876543210fedcba9876543210";
        let ev = feed(&mut st, &[&format!(":Ruzgar!r@h NOTICE MaviS :\x01MAGNUPPROFILE avatar={other}\x01")]);
        assert!(matches!(&ev[..], [Event::Profile { nick, avatar }] if nick == "Ruzgar" && avatar == other));
        let ev = feed(&mut st, &["@+magnup.com/avatar=../../etc :Kaptan!k@h PRIVMSG #Genel :x"]);
        assert_eq!(ev.len(), 1);
    }

    #[test]
    fn msgid_reply_reaction_typing() {
        let mut st = joined();
        let ev = feed(
            &mut st,
            &["@msgid=abc;+draft/reply=xyz :Kaptan!k@h PRIVMSG #Genel :cevap"],
        );
        assert!(matches!(&ev[0], Event::Message { msgid: Some(m), reply_to: Some(r), .. } if m == "abc" && r == "xyz"));
        let ev = feed(
            &mut st,
            &["@+draft/react=👍;+draft/reply=abc :Ruzgar!r@h TAGMSG #Genel"],
        );
        assert_eq!(
            ev,
            vec![Event::Reaction {
                buffer: "#Genel".into(),
                from: "Ruzgar".into(),
                msgid: "abc".into(),
                emoji: "👍".into(),
                is_self: false
            }]
        );
        let ev = feed(&mut st, &["@+typing=active :Ruzgar!r@h TAGMSG MaviS"]);
        assert_eq!(
            ev,
            vec![Event::Typing {
                buffer: "Ruzgar".into(),
                nick: "Ruzgar".into(),
                state: "active".into()
            }]
        );
    }

    #[test]
    fn away_from_notify_and_who() {
        let mut st = joined();
        let ev = feed(&mut st, &[":Kaptan!k@h AWAY :yemekteyim"]);
        assert!(matches!(&ev[0], Event::Away { message: Some(m), .. } if m == "yemekteyim"));
        assert!(st.member_list("#genel").iter().any(|m| m.nick == "Kaptan" && m.away));
        feed(&mut st, &[":Kaptan!k@h AWAY"]);
        assert!(!st.is_away("Kaptan"));
        feed(
            &mut st,
            &[
                ":srv 352 MaviS #Genel ruz host srv Ruzgar G :0 Rüzgar",
                ":srv 315 MaviS #Genel :End of WHO",
            ],
        );
        assert!(st.is_away("ruzgar"));
        assert_eq!(st.host_of("Ruzgar"), Some("ruz@host"));
    }

    #[test]
    fn nudge_and_wink() {
        let mut st = joined();
        let ev = feed(
            &mut st,
            &[
                ":Kaptan!k@h PRIVMSG MaviS :\x01NUDGE\x01",
                ":Kaptan!k@h PRIVMSG #Genel :\x01MAGNUPWINK confetti\x01",
            ],
        );
        assert_eq!(
            ev[0],
            Event::Nudge {
                buffer: "Kaptan".into(),
                from: "Kaptan".into(),
                is_self: false
            }
        );
        assert_eq!(
            ev[1],
            Event::Wink {
                buffer: "#Genel".into(),
                from: "Kaptan".into(),
                name: "confetti".into(),
                is_self: false
            }
        );
    }

    #[test]
    fn topic_numeric_and_change() {
        let mut st = joined();
        feed(&mut st, &[":srv 332 MaviS #Genel :Hoş geldiniz"]);
        assert_eq!(st.channel("#Genel").unwrap().topic.as_deref(), Some("Hoş geldiniz"));
        feed(&mut st, &[":Iris!i@h TOPIC #Genel :Yeni konu"]);
        assert_eq!(st.channel("#Genel").unwrap().topic.as_deref(), Some("Yeni konu"));
    }
}
