//! Roles and permissions (karar 0039), modelled on Discord.
//!
//! Every person has the implied @herkes role plus any roles given to them. Their server
//! permissions are the union of those roles' permissions; the owner and anyone with
//! `ADMIN` have all of them. In a channel the category's and then the channel's own
//! overrides apply in order: @herkes, the person's roles (all denies, then all allows),
//! then the person themselves. A channel manager (karar 0038) gets `MANAGER` on top.
//! Without `VIEW` a channel grants nothing.
//!
//! Acting on someone (moderation, roles) also needs a higher rank: the position of one's
//! highest role, the owner above everyone. In a channel a manager ranks just above
//! people of the same role position.

use crate::db::CachedQuery;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

pub const VIEW: u64 = 1 << 0;
pub const SEND: u64 = 1 << 1;
pub const THREADS: u64 = 1 << 2;
pub const ATTACH: u64 = 1 << 3;
pub const EMBED: u64 = 1 << 4;
pub const REACT: u64 = 1 << 5;
pub const EMOJI: u64 = 1 << 6;
pub const MENTION_ALL: u64 = 1 << 7;
pub const MANAGE_MESSAGES: u64 = 1 << 8;
pub const MUTE: u64 = 1 << 9;
pub const KICK: u64 = 1 << 10;
pub const BAN: u64 = 1 << 11;
pub const MANAGE_CHANNEL: u64 = 1 << 12;
pub const MANAGE_ROLES: u64 = 1 << 13;
pub const CONNECT: u64 = 1 << 14;
pub const SPEAK: u64 = 1 << 15;
pub const VIDEO: u64 = 1 << 16;
pub const SCREEN: u64 = 1 << 17;
pub const VOICE_MODERATE: u64 = 1 << 18;
pub const INVITE: u64 = 1 << 19;
pub const AUDIT: u64 = 1 << 20;
pub const MANAGE_SERVER: u64 = 1 << 21;
pub const CREATE_CHANNELS: u64 = 1 << 22;
pub const POLLS: u64 = 1 << 23;
pub const VOICE_MESSAGES: u64 = 1 << 24;
pub const REPORTS: u64 = 1 << 25;
pub const ADMIN: u64 = 1 << 26;
/// Etkinlik oluştur (karar 0043).
pub const EVENTS: u64 = 1 << 27;
/// Etkinlikleri yönet: başkalarının etkinliğini düzenle, iptal et.
pub const MANAGE_EVENTS: u64 = 1 << 28;

/// Oyun oyna, masa aç (karar 0044).
pub const GAMES: u64 = 1 << 29;
/// Oyunları yönet: masayı kapat, oyuncu çıkar (karar 0044).
pub const MANAGE_GAMES: u64 = 1 << 30;
/// Toplu mesaj silme: a whole channel, the last N messages or hours, one person's messages,
/// a date range (karar 0050 §L). Off for everyone but administrators by default.
pub const PURGE: u64 = 1 << 31;

pub const ALL: u64 = (1 << 32) - 1;

/// What everyone may do on a new server.
pub const EVERYONE_DEFAULT: u64 =
    VIEW | SEND | THREADS | ATTACH | EMBED | REACT | EMOJI | CONNECT | SPEAK | VIDEO | SCREEN | CREATE_CHANNELS | POLLS | VOICE_MESSAGES | EVENTS | GAMES;

/// The built-in Moderatör role.
pub const MODERATOR_DEFAULT: u64 = MENTION_ALL | MANAGE_MESSAGES | MUTE | KICK | BAN | MANAGE_CHANNEL | VOICE_MODERATE | AUDIT | REPORTS | MANAGE_EVENTS | MANAGE_GAMES;

/// What a channel manager may do in their channel (karar 0038).
pub const MANAGER: u64 = MENTION_ALL | MANAGE_MESSAGES | MUTE | KICK | BAN | MANAGE_CHANNEL | VOICE_MODERATE;

/// Permissions that make sense per channel and may be overridden there.
pub const CHANNEL_SCOPED: u64 = VIEW
    | SEND
    | THREADS
    | ATTACH
    | EMBED
    | REACT
    | EMOJI
    | MENTION_ALL
    | MANAGE_MESSAGES
    | MUTE
    | KICK
    | BAN
    | MANAGE_CHANNEL
    | CONNECT
    | SPEAK
    | VIDEO
    | SCREEN
    | VOICE_MODERATE
    | POLLS
    | VOICE_MESSAGES
    | PURGE;

/// (bit, key, label key, group key) for the panel, the app and PROTOCOL.md; the labels
/// are in the catalogue (`perm.<key>`, `perm.group.<group>`).
pub const LIST: &[(u64, &str, &str, &str)] = &[
    (VIEW, "view", "perm.view", "perm.group.general"),
    (INVITE, "invite", "perm.invite", "perm.group.general"),
    (CREATE_CHANNELS, "create_channels", "perm.create_channels", "perm.group.general"),
    (EVENTS, "events", "perm.events", "perm.group.general"),
    (GAMES, "games", "perm.games", "perm.group.general"),
    (SEND, "send", "perm.send", "perm.group.messages"),
    (THREADS, "threads", "perm.threads", "perm.group.messages"),
    (ATTACH, "attach", "perm.attach", "perm.group.messages"),
    (EMBED, "embed", "perm.embed", "perm.group.messages"),
    (REACT, "react", "perm.react", "perm.group.messages"),
    (EMOJI, "emoji", "perm.emoji", "perm.group.messages"),
    (POLLS, "polls", "perm.polls", "perm.group.messages"),
    (VOICE_MESSAGES, "voice_messages", "perm.voice_messages", "perm.group.messages"),
    (MENTION_ALL, "mention_all", "perm.mention_all", "perm.group.messages"),
    (CONNECT, "connect", "perm.connect", "perm.group.voice"),
    (SPEAK, "speak", "perm.speak", "perm.group.voice"),
    (VIDEO, "video", "perm.video", "perm.group.voice"),
    (SCREEN, "screen", "perm.screen", "perm.group.voice"),
    (MANAGE_MESSAGES, "manage_messages", "perm.manage_messages", "perm.group.moderation"),
    (PURGE, "purge", "perm.purge", "perm.group.moderation"),
    (MUTE, "mute", "perm.mute", "perm.group.moderation"),
    (KICK, "kick", "perm.kick", "perm.group.moderation"),
    (BAN, "ban", "perm.ban", "perm.group.moderation"),
    (VOICE_MODERATE, "voice_moderate", "perm.voice_moderate", "perm.group.moderation"),
    (REPORTS, "reports", "perm.reports", "perm.group.moderation"),
    (AUDIT, "audit", "perm.audit", "perm.group.moderation"),
    (MANAGE_EVENTS, "manage_events", "perm.manage_events", "perm.group.moderation"),
    (MANAGE_GAMES, "manage_games", "perm.manage_games", "perm.group.moderation"),
    (MANAGE_CHANNEL, "manage_channel", "perm.manage_channel", "perm.group.management"),
    (MANAGE_ROLES, "manage_roles", "perm.manage_roles", "perm.group.management"),
    (MANAGE_SERVER, "manage_server", "perm.manage_server", "perm.group.management"),
    (ADMIN, "admin", "perm.admin", "perm.group.management"),
];

pub fn list_json() -> serde_json::Value {
    serde_json::Value::Array(
        LIST.iter()
            .map(|(bit, key, label, group)| {
                serde_json::json!({"bit": bit, "key": key, "label": tx!(label), "group": tx!(group), "group_key": group.trim_start_matches("perm.group."), "channel": bit & CHANNEL_SCOPED != 0})
            })
            .collect(),
    )
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Role {
    pub id: i64,
    pub name: String,
    pub color: Option<String>,
    pub icon: Option<String>,
    pub position: i64,
    pub perms: u64,
    pub hoist: bool,
    pub mentionable: bool,
    /// "everyone", "moderator" or "admin" for the built-in ones.
    pub builtin: Option<String>,
}

pub const EVERYONE: i64 = 1;

fn role_from_row(r: &rusqlite::Row) -> rusqlite::Result<Role> {
    Ok(Role {
        id: r.get(0)?,
        name: r.get(1)?,
        color: r.get(2)?,
        icon: r.get(3)?,
        position: r.get(4)?,
        perms: r.get::<_, i64>(5)? as u64,
        hoist: r.get::<_, i64>(6)? != 0,
        mentionable: r.get::<_, i64>(7)? != 0,
        builtin: r.get(8)?,
    })
}

const ROLE_COLS: &str = "id, name, color, icon, position, perms, hoist, mentionable, builtin";

/// All roles, highest first (@herkes last).
pub fn roles(c: &Connection) -> rusqlite::Result<Vec<Role>> {
    let mut st = c.prepare_cached(&format!("SELECT {ROLE_COLS} FROM roles ORDER BY position DESC, id"))?;
    let rows = st.query_map([], role_from_row)?;
    rows.collect()
}

pub fn role(c: &Connection, id: i64) -> rusqlite::Result<Option<Role>> {
    c.query_row_cached(&format!("SELECT {ROLE_COLS} FROM roles WHERE id = ?1"), [id], role_from_row).optional()
}

pub fn role_by_builtin(c: &Connection, builtin: &str) -> rusqlite::Result<Option<Role>> {
    c.query_row_cached(&format!("SELECT {ROLE_COLS} FROM roles WHERE builtin = ?1"), [builtin], role_from_row).optional()
}

pub fn user_roles(c: &Connection, user: i64) -> rusqlite::Result<Vec<i64>> {
    let mut st = c.prepare_cached("SELECT role_id FROM user_roles WHERE user_id = ?1")?;
    let rows = st.query_map([user], |r| r.get(0))?;
    rows.collect()
}

pub fn role_members(c: &Connection, role: i64) -> rusqlite::Result<Vec<i64>> {
    let mut st = c.prepare_cached("SELECT user_id FROM user_roles WHERE role_id = ?1")?;
    let rows = st.query_map([role], |r| r.get(0))?;
    rows.collect()
}

pub fn set_user_role(c: &Connection, user: i64, role: i64, on: bool) -> rusqlite::Result<bool> {
    let n = if on {
        c.execute("INSERT OR IGNORE INTO user_roles (user_id, role_id) VALUES (?1, ?2)", params![user, role])?
    } else {
        c.execute("DELETE FROM user_roles WHERE user_id = ?1 AND role_id = ?2", params![user, role])?
    };
    Ok(n > 0)
}

pub fn is_owner(c: &Connection, user: i64) -> rusqlite::Result<bool> {
    Ok(c.query_row_cached("SELECT role FROM users WHERE id = ?1", [user], |r| r.get::<_, String>(0)).optional()?.as_deref() == Some("owner"))
}

/// Server-wide permissions.
pub fn base(c: &Connection, user: i64) -> rusqlite::Result<u64> {
    // A guest has what the panel and their link allow, never @everyone's (karar 0064).
    if let Some(p) = crate::guests::perms_of(c, user)? {
        return Ok(crate::guests::bits(p));
    }
    if is_owner(c, user)? {
        return Ok(ALL);
    }
    let p: i64 = c.query_row_cached("SELECT COALESCE((SELECT perms FROM roles WHERE id = 1), 0)", [], |r| r.get(0))?;
    let mut perms = p as u64;
    let mut st = c.prepare_cached("SELECT r.perms FROM roles r JOIN user_roles u ON u.role_id = r.id WHERE u.user_id = ?1")?;
    for x in st.query_map([user], |r| r.get::<_, i64>(0))? {
        perms |= x? as u64;
    }
    Ok(if perms & ADMIN != 0 { ALL } else { perms })
}

/// Rank for acting on others: the owner is above everyone, then the highest role position.
pub fn rank(c: &Connection, user: i64) -> rusqlite::Result<i64> {
    if is_owner(c, user)? {
        return Ok(i64::MAX / 4);
    }
    c.query_row_cached(
        "SELECT COALESCE(MAX(r.position), 0) FROM roles r JOIN user_roles u ON u.role_id = r.id WHERE u.user_id = ?1",
        [user],
        |r| r.get(0),
    )
}

/// Rank inside a channel: role rank doubled, plus one for a channel manager.
pub fn channel_rank(c: &Connection, channel: i64, user: i64) -> rusqlite::Result<i64> {
    let manager: bool = c
        .query_row_cached("SELECT role = 'manager' FROM members WHERE channel_id = ?1 AND user_id = ?2", params![channel, user], |r| r.get(0))
        .optional()?
        .unwrap_or(false);
    Ok(rank(c, user)? * 2 + manager as i64)
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Override {
    /// "role" or "user".
    pub kind: String,
    pub target: i64,
    pub allow: u64,
    pub deny: u64,
}

/// Overrides of a channel ("channel") or a category ("category").
pub fn overrides(c: &Connection, scope: &str, id: i64) -> rusqlite::Result<Vec<Override>> {
    let mut st = c.prepare_cached("SELECT kind, target, allow, deny FROM overrides WHERE scope = ?1 AND scope_id = ?2 ORDER BY kind, target")?;
    let rows = st.query_map(params![scope, id], |r| {
        Ok(Override { kind: r.get(0)?, target: r.get(1)?, allow: r.get::<_, i64>(2)? as u64, deny: r.get::<_, i64>(3)? as u64 })
    })?;
    rows.collect()
}

/// Sets one override; an empty one is removed.
pub fn set_override(c: &Connection, scope: &str, id: i64, kind: &str, target: i64, allow: u64, deny: u64) -> rusqlite::Result<()> {
    let allow = allow & CHANNEL_SCOPED;
    let deny = deny & CHANNEL_SCOPED & !allow;
    if allow == 0 && deny == 0 {
        c.execute("DELETE FROM overrides WHERE scope = ?1 AND scope_id = ?2 AND kind = ?3 AND target = ?4", params![scope, id, kind, target])?;
    } else {
        c.execute(
            "INSERT INTO overrides (scope, scope_id, kind, target, allow, deny) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT (scope, scope_id, kind, target) DO UPDATE SET allow = excluded.allow, deny = excluded.deny",
            params![scope, id, kind, target, allow as i64, deny as i64],
        )?;
    }
    Ok(())
}

fn apply(mut perms: u64, list: &[Override], user: i64, roles: &[i64]) -> u64 {
    if let Some(o) = list.iter().find(|o| o.kind == "role" && o.target == EVERYONE) {
        perms = (perms & !o.deny) | o.allow;
    }
    let (mut allow, mut deny) = (0, 0);
    for o in list.iter().filter(|o| o.kind == "role" && o.target != EVERYONE && roles.contains(&o.target)) {
        allow |= o.allow;
        deny |= o.deny;
    }
    perms = (perms & !deny) | allow;
    if let Some(o) = list.iter().find(|o| o.kind == "user" && o.target == user) {
        perms = (perms & !o.deny) | o.allow;
    }
    perms
}

fn everyone_only(mut list: Vec<Override>) -> Vec<Override> {
    list.retain(|o| o.kind == "role" && o.target == EVERYONE);
    list
}

/// Effective permissions of `user` in a channel.
pub fn channel(c: &Connection, ch: &crate::db::ChannelRow, user: i64) -> rusqlite::Result<u64> {
    if let Some(p) = crate::guests::perms_of(c, user)? {
        // Only where they were let in, and there no more than everyone: a read-only channel
        // is read-only for them too. (Being let in is what makes a private channel visible.)
        if ch.e2ee.is_some() || crate::db::membership(c, ch.id, user)?.is_none() {
            return Ok(0);
        }
        // A channel they only read: they see it.
        if crate::guests::reads(c, ch.id, user)? {
            return Ok(if p & crate::guests::READ != 0 { VIEW } else { 0 });
        }
        let mine = crate::guests::bits(p);
        let mut left = mine;
        if let Some(cat) = ch.category {
            left = apply(left, &everyone_only(overrides(c, "category", cat)?), user, &[]);
        }
        left = apply(left, &everyone_only(overrides(c, "channel", ch.id)?), user, &[]);
        return Ok((left & mine) | VIEW);
    }
    let base = base(c, user)?;
    if base & ADMIN != 0 {
        return Ok(ALL);
    }
    let roles = user_roles(c, user)?;
    let mut perms = base;
    if let Some(cat) = ch.category {
        perms = apply(perms, &overrides(c, "category", cat)?, user, &roles);
    }
    perms = apply(perms, &overrides(c, "channel", ch.id)?, user, &roles);
    let manager: bool = c
        .query_row_cached("SELECT role = 'manager' FROM members WHERE channel_id = ?1 AND user_id = ?2", params![ch.id, user], |r| r.get(0))
        .optional()?
        .unwrap_or(false);
    if manager {
        perms |= MANAGER | VIEW;
    }
    if perms & VIEW == 0 {
        return Ok(0);
    }
    // Whoever manages a channel can always write in it, also when it is read-only
    // for everyone else (karar 0042).
    if perms & MANAGE_CHANNEL != 0 {
        perms |= SEND | THREADS | ATTACH;
    }
    Ok(perms)
}

/// Who may write in a channel, read from its overrides (karar 0042):
/// "everyone", "managers" (read-only) or "roles" with the role ids allowed.
pub fn write_rule(c: &Connection, ch: i64) -> rusqlite::Result<(String, Vec<i64>)> {
    let ov = overrides(c, "channel", ch)?;
    let closed = ov.iter().any(|o| o.kind == "role" && o.target == EVERYONE && o.deny & SEND != 0);
    if !closed {
        return Ok(("everyone".into(), vec![]));
    }
    let roles: Vec<i64> = ov.iter().filter(|o| o.kind == "role" && o.target != EVERYONE && o.allow & SEND != 0).map(|o| o.target).collect();
    Ok((if roles.is_empty() { "managers" } else { "roles" }.into(), roles))
}

/// Sets who may write, by writing only the SEND and THREADS bits of the role overrides
/// (everything else in them stays).
pub fn set_write_rule(c: &Connection, ch: i64, mode: &str, roles: &[i64]) -> rusqlite::Result<()> {
    const W: u64 = SEND | THREADS;
    for o in overrides(c, "channel", ch)?.into_iter().filter(|o| o.kind == "role") {
        set_override(c, "channel", ch, "role", o.target, o.allow & !W, o.deny & !W)?;
    }
    let now = overrides(c, "channel", ch)?;
    let get = |t: i64| now.iter().find(|o| o.kind == "role" && o.target == t).map(|o| (o.allow, o.deny)).unwrap_or((0, 0));
    if mode != "everyone" {
        let (a, d) = get(EVERYONE);
        set_override(c, "channel", ch, "role", EVERYONE, a, d | W)?;
    }
    if mode == "roles" {
        for &r in roles.iter().filter(|r| **r != EVERYONE) {
            let (a, d) = get(r);
            set_override(c, "channel", ch, "role", r, a | W, d)?;
        }
    }
    Ok(())
}

/// Is the channel hidden from @herkes (a private channel)?
pub fn is_private(c: &Connection, ch: &crate::db::ChannelRow) -> rusqlite::Result<bool> {
    let everyone = role(c, EVERYONE)?.map(|r| r.perms).unwrap_or(0);
    let mut p = everyone;
    if let Some(cat) = ch.category {
        p = apply(p, &overrides(c, "category", cat)?, 0, &[]);
    }
    p = apply(p, &overrides(c, "channel", ch.id)?, 0, &[]);
    Ok(p & VIEW == 0)
}

/// @herkes may no longer open channels; Moderatör may.
pub fn restrict_channel_creation(c: &Connection) -> rusqlite::Result<()> {
    c.execute("UPDATE roles SET perms = perms & ~?1 WHERE id = 1", [CREATE_CHANNELS as i64])?;
    c.execute("UPDATE roles SET perms = perms | ?1 WHERE builtin = 'moderator'", [CREATE_CHANNELS as i64])?;
    Ok(())
}

pub fn create_role(c: &Connection, name: &str, color: Option<&str>, perms: u64, now: i64) -> rusqlite::Result<i64> {
    // New roles go just above @herkes and below everything else.
    c.execute("UPDATE roles SET position = position + 1 WHERE id <> 1", [])?;
    c.execute(
        "INSERT INTO roles (name, color, position, perms, created) VALUES (?1, ?2, 1, ?3, ?4)",
        params![name, color, (perms & ALL) as i64, now],
    )?;
    let id = c.last_insert_rowid();
    // SQLite may hand out a deleted role's id again: no list may still offer it.
    crate::community::forget_role(c, id)?;
    Ok(id)
}

/// Renumbers role positions from the given order (highest first); @herkes stays at 0.
pub fn reorder_roles(c: &Connection, highest_first: &[i64]) -> rusqlite::Result<()> {
    let n = highest_first.len() as i64;
    for (i, id) in highest_first.iter().enumerate() {
        if *id != EVERYONE {
            c.execute("UPDATE roles SET position = ?2 WHERE id = ?1", params![id, n - i as i64])?;
        }
    }
    Ok(())
}

pub fn delete_role(c: &Connection, id: i64) -> rusqlite::Result<()> {
    c.execute("DELETE FROM overrides WHERE kind = 'role' AND target = ?1", [id])?;
    c.execute("DELETE FROM roles WHERE id = ?1", [id])?;
    crate::community::forget_role(c, id)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overrides_apply_in_order() {
        let list = vec![
            Override { kind: "role".into(), target: EVERYONE, allow: 0, deny: VIEW | SEND },
            Override { kind: "role".into(), target: 5, allow: VIEW, deny: 0 },
            Override { kind: "role".into(), target: 6, allow: SEND, deny: VIEW },
            Override { kind: "user".into(), target: 9, allow: 0, deny: SEND },
        ];
        // @herkes only: hidden.
        assert_eq!(apply(VIEW | SEND | REACT, &list, 1, &[]) & (VIEW | SEND), 0);
        // Role allows win over role denies.
        let p = apply(VIEW | SEND | REACT, &list, 1, &[5, 6]);
        assert_eq!(p & (VIEW | SEND | REACT), VIEW | SEND | REACT);
        // The person's own override comes last.
        let p = apply(VIEW | SEND | REACT, &list, 9, &[5, 6]);
        assert_eq!(p & SEND, 0);
    }

    #[test]
    fn list_covers_all_bits() {
        let all = LIST.iter().fold(0, |a, (b, ..)| a | b);
        assert_eq!(all, ALL);
    }
}
