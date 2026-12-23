//! Typed events emitted by a connection, ready for the UI.

use serde::Serialize;

use crate::state::Role;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum MessageKind {
    Privmsg,
    Notice,
    /// CTCP ACTION (`/me`).
    Action,
}

/// Serialized with a `type` field naming the variant, e.g. `{"type":"Join","channel":"#genel",...}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "type")]
pub enum Event {
    /// TCP/TLS connection established, registration starting.
    Connected,
    /// Registration complete (`001`). `nick` is the nick the server gave us.
    Registered { nick: String, network: Option<String> },
    /// The connection ended. `error` is set when it was not a clean quit.
    Disconnected { error: Option<String> },
    /// Our own user modes changed (`MODE me ...`, `221`, `381`). `oper` is true while we are
    /// an IRC operator (`+o` or `+O`).
    UserModes { modes: String, oper: bool },

    /// A chat message. `buffer` is the channel, or the other person's nick for a private message.
    Message {
        buffer: String,
        from: String,
        text: String,
        kind: MessageKind,
        is_self: bool,
        /// IRCv3 `server-time` tag, if the server sent one (ISO 8601).
        server_time: Option<String>,
        /// Local receive time, Unix milliseconds.
        received_ms: u64,
        /// IRCv3 message id (`msgid` tag), needed to react or reply to this message.
        msgid: Option<String>,
        /// `msgid` of the message this one replies to (`+draft/reply`).
        reply_to: Option<String>,
    },
    /// An emoji reaction (`TAGMSG` with `+draft/react`) to the message `msgid`.
    Reaction {
        buffer: String,
        from: String,
        msgid: String,
        emoji: String,
        is_self: bool,
    },
    /// Someone is typing (`+typing`): `state` is `active`, `paused` or `done`.
    Typing {
        buffer: String,
        nick: String,
        state: String,
    },
    /// A user went away (`message` set) or came back (away-notify, WHO).
    Away { nick: String, message: Option<String> },
    /// The server confirmed our own away state (305/306).
    SelfAway { away: bool },
    /// A Magnup nudge ("titret") from someone, via CTCP NUDGE.
    Nudge {
        buffer: String,
        from: String,
        is_self: bool,
    },
    /// A Magnup animation (su balonu, konfeti...), via CTCP MAGNUPWINK.
    Wink {
        buffer: String,
        from: String,
        name: String,
        is_self: bool,
    },
    /// Another Magnup user's profile picture id (karar 0043), from a message tag or a
    /// CTCP MAGNUPPROFILE answer. Sent when it is first seen or changes.
    Profile { nick: String, avatar: String },
    /// IRCv3 capabilities enabled for this connection, sent once after registration.
    Caps { enabled: Vec<String> },

    Join {
        channel: String,
        nick: String,
        is_self: bool,
    },
    Part {
        channel: String,
        nick: String,
        reason: Option<String>,
        is_self: bool,
    },
    Quit {
        nick: String,
        reason: Option<String>,
        channels: Vec<String>,
    },
    Kick {
        channel: String,
        nick: String,
        by: String,
        reason: Option<String>,
        is_self: bool,
    },
    NickChange {
        old: String,
        new: String,
        is_self: bool,
        channels: Vec<String>,
    },
    Topic {
        channel: String,
        topic: Option<String>,
        set_by: Option<String>,
    },
    /// Raw channel mode change, e.g. `+o Kaptan`.
    Mode { channel: String, by: String, modes: String },
    /// Full member list of a channel after NAMES or a role change.
    Members { channel: String, members: Vec<MemberInfo> },

    /// Result of `/whois`, sent when the server ends the reply (318).
    Whois { info: Box<WhoisInfo> },
    /// The server says this nick does not exist (401), e.g. after `/whois` or a message.
    NoSuchNick { nick: String },
    /// Ban list of a channel (367/368), after `MODE #kanal +b`.
    BanList { channel: String, bans: Vec<BanEntry> },
    /// Current channel modes other than user ranks and lists (from 324 and MODE changes),
    /// e.g. `n`, `t`, `m`, `k` with its key, `l` with its limit.
    ChannelModes { channel: String, modes: Vec<ModeEntry> },

    /// Result of `/list`: channels sorted by user count (at most [`crate::state::MAX_LIST`]).
    /// `total` is how many the server sent before truncation.
    ChannelList { channels: Vec<ListEntry>, total: usize },

    /// Text for the server buffer: MOTD, numerics, errors from the server.
    ServerText { text: String },
    /// Round-trip time measured with our own PING.
    Latency { ms: u64 },
    /// Something went wrong but the connection is still up (e.g. SASL failed).
    Error { message: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MemberInfo {
    pub nick: String,
    pub role: Role,
    /// IRC prefix characters held, highest first (e.g. `"@+"`).
    pub prefixes: String,
    pub away: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ListEntry {
    pub name: String,
    pub users: u32,
    pub topic: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct WhoisInfo {
    pub nick: String,
    pub user: String,
    pub host: String,
    pub realname: String,
    pub server: Option<String>,
    pub server_info: Option<String>,
    /// Services account the user is logged in to (330).
    pub account: Option<String>,
    /// Channels with their prefix, e.g. `@#genel`.
    pub channels: Vec<String>,
    pub idle_secs: Option<u64>,
    /// Unix seconds when the user connected.
    pub signon: Option<u64>,
    pub operator: bool,
    pub secure: bool,
    pub away: Option<String>,
    /// Other lines of the reply (registered nick, real host, ...).
    pub extra: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BanEntry {
    pub mask: String,
    pub set_by: Option<String>,
    /// Unix seconds.
    pub set_at: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModeEntry {
    pub mode: String,
    pub param: Option<String>,
}
