//! Magnup protocol `magnup/1` — frame envelopes and shared objects.
//!
//! See `protokol/PROTOCOL.md`. Unknown fields are ignored on both sides
//! (serde's default), so new fields can be added without breaking peers.

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub mod nearby;

pub const PROTOCOL: &str = "magnup/1";

/// Client → server request.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Request {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<u64>,
    pub m: String,
    #[serde(default)]
    pub p: Value,
}

/// Server → client reply to a request.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reply {
    pub re: u64,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub err: Option<ErrorBody>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ErrorBody {
    pub code: String,
    pub msg: String,
}

/// Server → client event.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Event {
    pub ev: String,
    #[serde(default)]
    pub d: Value,
}

/// Anything the server sends.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum ServerFrame {
    Reply(Reply),
    Event(Event),
}

/// Error codes (PROTOCOL.md §2.1).
pub mod code {
    pub const BAD_REQUEST: &str = "bad_request";
    pub const UNAUTHORIZED: &str = "unauthorized";
    pub const FORBIDDEN: &str = "forbidden";
    pub const NOT_FOUND: &str = "not_found";
    pub const CONFLICT: &str = "conflict";
    pub const RATE_LIMITED: &str = "rate_limited";
    pub const INVALID_CODE: &str = "invalid_code";
    pub const EXPIRED: &str = "expired";
    pub const UNVERIFIED: &str = "unverified";
    pub const INVITE_REQUIRED: &str = "invite_required";
    pub const BANNED: &str = "banned";
    pub const MUTED: &str = "muted";
    pub const NOT_MEMBER: &str = "not_member";
    pub const TOO_LARGE: &str = "too_large";
    /// The server's verification level does not let you do this yet (karar 0039).
    pub const VERIFICATION: &str = "verification";
    /// Two-step login: send the code from your authenticator app.
    pub const TOTP_REQUIRED: &str = "totp_required";
    /// Since 4.1: this change needs the account password (`password`), which the request
    /// did not carry. Older apps that never send it get a text asking them to update.
    pub const PASSWORD_REQUIRED: &str = "password_required";
    pub const INTERNAL: &str = "internal";
    /// The account is suspended by the server's admins; `msg` says why and until when
    /// (in Turkish, ready to show).
    pub const SUSPENDED: &str = "suspended";
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ServerInfo {
    pub name: String,
    pub version: String,
    pub protocol: String,
    pub registration: String,
    pub max_upload_bytes: u64,
    #[serde(default)]
    pub features: Vec<String>,
    /// The server's identity (karar 0046): logo and banner addresses, accent colour
    /// (`#RRGGBB`), a one-line description and a welcome text. Shown before logging in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub banner: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub welcome: Option<String>,
    /// Where this server's source code is (AGPL-3.0 §13, karar 0049) and its license.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    /// When the server was set up, ms since the epoch (since 4.2; the connection log).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct User {
    pub id: i64,
    pub username: String,
    pub display_name: String,
    pub about: String,
    pub avatar: Option<String>,
    /// "owner" for the server owner, otherwise "member". Other ranks are roles (karar 0039).
    pub role: String,
    /// A bot account or a webhook, not a person.
    #[serde(default, skip_serializing_if = "is_false")]
    pub bot: bool,
    /// Someone without an account, let into one place (5.2, PROTOCOL §43).
    #[serde(default, skip_serializing_if = "is_false")]
    pub guest: bool,
    /// Role ids; @herkes is implied and not listed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Channel {
    /// The channel's stable id (since 4.2): it does not change with a rename. Apps use it
    /// to remember that a channel is end-to-end encrypted (PROTOCOL §39.5). 0: not sent.
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub id: i64,
    pub name: String,
    /// "text" | "voice" | "forum" | "stage" | "ptt" (telsiz, since 3.1)
    pub kind: String,
    pub topic: String,
    pub created: i64,
    pub members_count: u32,
    /// Category id, if the channel is in one.
    #[serde(default)]
    pub category: Option<i64>,
    /// Order in the server's channel list (lower first).
    #[serde(default)]
    pub position: i64,
    /// Seconds between two messages from one person, 0 for none.
    #[serde(default)]
    pub slowmode: i64,
    /// Hidden from @herkes: only people given access see it.
    #[serde(default)]
    pub private: bool,
    /// Forum channels: the tags posts may carry.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// Telsiz channels (since 3.1): how long clips are kept, in seconds (0: forever).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ptt_ttl: Option<i64>,
    /// End-to-end encryption of a private channel (since 4.2, PROTOCOL §39): set once a
    /// manager turned it on; it is never turned off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub e2ee: Option<ChannelE2ee>,
}

/// An end-to-end encrypted channel (since 4.2, PROTOCOL §39).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChannelE2ee {
    /// The channel's encryption id (random, 22 characters of base64url): what messages
    /// and sender keys are bound to, so that a rename changes nothing.
    pub id: String,
    /// Goes up whenever a member or one of a member's devices leaves: senders then make
    /// new sender keys (the server refuses messages under an older epoch).
    pub epoch: i64,
    /// When it was turned on (ms) and by whom.
    pub since: i64,
    #[serde(default)]
    pub by: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Member {
    pub user: String,
    pub role: String,
    pub muted_until: Option<i64>,
    /// VIP in this channel (5.3), like IRC's +v: listed above everyone else online. A mark
    /// only; it opens nothing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub vip: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Attachment {
    pub id: String,
    pub url: String,
    pub name: String,
    pub size: u64,
    pub mime: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Reaction {
    pub emoji: String,
    pub users: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Message {
    pub id: i64,
    pub target: String,
    pub from: String,
    pub text: String,
    pub ts: i64,
    pub edited: Option<i64>,
    pub deleted: bool,
    pub reply_to: Option<i64>,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
    #[serde(default)]
    pub reactions: Vec<Reaction>,
    /// The thread root this message replies in; absent for messages in the main timeline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<i64>,
    /// Thread roots only: number of replies and the time of the latest one.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub replies: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_reply: Option<i64>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub pinned: bool,
    /// Voice message {duration, waveform}, forward {…}, forum post {title, tags} (karar 0039).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra: Option<serde_json::Value>,
    /// A poll as the viewer sees it: options with counts, their own votes, whether it ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poll: Option<serde_json::Value>,
    /// Disappearing messages (karar 0048 §G): when the server deletes this message (ms).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires: Option<i64>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

fn is_zero_i64(n: &i64) -> bool {
    *n == 0
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// A server's own emoji, used as `:name:` in messages and reactions.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Emoji {
    pub name: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ChannelState {
    pub channel: Channel,
    pub role: String,
    /// The viewer's effective permissions in this channel (bit set, see PROTOCOL.md).
    #[serde(default)]
    pub perms: u64,
    pub members: Vec<Member>,
    pub unread: u32,
    pub mentions: u32,
    pub last_read: Option<i64>,
    pub last_message: Option<i64>,
    /// Who may write here (since 1.2, karar 0042).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub write: Option<WriteRule>,
    /// The member hid the channel from their list (since 4.2, `channel.hide`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub hidden: bool,
}

/// "everyone", "managers" (read-only: only those who manage the channel) or "roles".
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WriteRule {
    pub mode: String,
    #[serde(default)]
    pub roles: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DmState {
    pub user: User,
    pub unread: u32,
    pub last_read: Option<i64>,
    pub last_message: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Presence {
    pub user: String,
    /// "online" | "away" | "dnd" | "offline"
    pub status: String,
    pub message: Option<String>,
}

/// Channel roles from highest to lowest.
/// Channel roles (karar 0038). Server roles are on `User.role`:
/// "owner" | "admin" | "moderator" | "member".
pub const ROLES: [&str; 2] = ["manager", "member"];

/// Higher number = more power. Unknown roles count as member.
pub fn role_rank(role: &str) -> u8 {
    match role {
        "manager" => 1,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn frames_roundtrip_and_ignore_unknown_fields() {
        let r: Request = serde_json::from_value(json!({"id": 3, "m": "hello", "p": {"protocol": "magnup/1"}, "x": 1})).unwrap();
        assert_eq!(r.id, Some(3));
        assert_eq!(r.m, "hello");
        let f: ServerFrame = serde_json::from_value(json!({"re": 3, "ok": true, "r": {}})).unwrap();
        assert!(matches!(f, ServerFrame::Reply(Reply { re: 3, ok: true, .. })));
        let f: ServerFrame = serde_json::from_value(json!({"ev": "ready", "d": {}})).unwrap();
        assert!(matches!(f, ServerFrame::Event(Event { ref ev, .. }) if ev == "ready"));
    }

    #[test]
    fn role_order() {
        assert!(role_rank("manager") > role_rank("member"));
        assert_eq!(role_rank("member"), 0);
        assert_eq!(role_rank("bogus"), 0);
        assert!(ROLES.iter().all(|r| *r == "manager" || *r == "member"));
    }
}
