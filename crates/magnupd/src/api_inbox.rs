//! Mesaj kutusu (karar 0043, redesigned in 3.2 by karar 0052 §A, docs/GELEN-KUTUSU.md).
//!
//! Two parts:
//! - **Activity**: mentions, replies to my messages and replies in threads I started. Each
//!   one is stored when the message is sent (`inbox_items`, one row per person and
//!   message) and joins a group (`inbox_groups`): the same kind, channel and target
//!   message within [`GROUP_WINDOW_MS`] of the group's newest item. Read state and hiding
//!   are per item / per group, on the server, so every device of a person agrees.
//! - **Chats**: private conversations, one row each, built from `dms` and the read marks
//!   of `reads` (the same marks the conversation itself uses).
//!
//! Muting a channel or a private conversation (`inbox_prefs.muted`) keeps it out of the
//! activity list, the unread count and phone notifications.
//!
//! Every query here goes through an index and is bounded (docs/PERFORMANS.md §6).

use std::collections::{HashMap, HashSet};

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

use super::*;

/// A new item joins the newest group of the same kind, channel and target message when
/// that group's newest item is at most this old (otherwise a new group starts).
const GROUP_WINDOW_MS: i64 = 24 * 3_600_000;
/// Unread counts stop here (apps show "99+").
const UNREAD_MAX: i64 = 99;
/// Items of one group looked at for its people and counts.
const GROUP_PEEK: i64 = 50;
/// Activity items a search looks through (the newest ones).
const SEARCH_ITEMS: i64 = 2_000;
/// Messages the upgrade to schema 32 looks back over to fill the activity list.
const BACKFILL_WINDOW: i64 = 20_000;

// ------------------------------------------------------------------ what a message calls out

/// The names a text calls out with "@" (lower case, at most 20) and whether it calls
/// everyone (@herkes, @everyone, @here). "ece@site.com" names nobody.
pub(crate) fn called(text: &str) -> (Vec<String>, bool) {
    let chars: Vec<char> = text.chars().collect();
    let name_char = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.');
    let (mut names, mut all) = (Vec::new(), false);
    let mut i = 0;
    while i < chars.len() {
        if chars[i] != '@' || (i > 0 && (chars[i - 1].is_alphanumeric() || chars[i - 1] == '_')) {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < chars.len() && name_char(chars[j]) {
            j += 1;
        }
        // "@ceméz" is not "@cem".
        let whole = j >= chars.len() || !chars[j].is_alphanumeric();
        let mut name: String = chars[i + 1..j].iter().collect::<String>().to_lowercase();
        while name.ends_with('.') {
            name.pop();
        }
        if whole {
            match name.as_str() {
                "herkes" | "everyone" | "here" => all = true,
                n if util::valid_username(n) && names.len() < 20 && !names.iter().any(|x| x == n) => names.push(name),
                _ => {}
            }
        }
        i = j.max(i + 1);
    }
    (names, all)
}

/// Is this conversation muted by `user`?
pub(crate) fn is_muted(c: &Connection, user: i64, conv: Conv) -> bool {
    c.prepare_cached("SELECT 1 FROM inbox_prefs WHERE user_id = ?1 AND conv = ?2 AND muted = 1")
        .and_then(|mut st| st.exists(params![user, conv.key()]))
        .unwrap_or(false)
}

fn muted_in(c: &Connection, conv: Conv) -> rusqlite::Result<HashSet<i64>> {
    let mut st = c.prepare_cached("SELECT user_id FROM inbox_prefs WHERE conv = ?1 AND muted = 1")?;
    let rows = st.query_map([conv.key()], |r| r.get(0))?;
    rows.collect()
}

fn blocked_set(c: &Connection, user: i64) -> rusqlite::Result<HashSet<i64>> {
    let mut st = c.prepare_cached("SELECT blocked_id FROM blocks WHERE user_id = ?1")?;
    let rows = st.query_map([user], |r| r.get(0))?;
    rows.collect()
}

// ------------------------------------------------------------------ storing items

/// Stores one activity item for `user` and puts it in its group. `kind`: mention, reply
/// or thread; `target`: the message replied to / the thread root (0 for a mention).
#[allow(clippy::too_many_arguments)]
fn add_item(c: &Connection, user: i64, msg: i64, ts: i64, kind: &str, channel: i64, target: i64, read: bool) -> rusqlite::Result<()> {
    let open: Option<(i64, i64)> = c
        .prepare_cached(
            "SELECT g.grp, m.ts FROM inbox_groups g JOIN messages m ON m.id = g.last_id
             WHERE g.user_id = ?1 AND g.channel_id = ?2 AND g.kind = ?3 AND g.ref = ?4 AND g.hidden = 0
             ORDER BY g.last_id DESC LIMIT 1",
        )?
        .query_row(params![user, channel, kind, target], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?;
    let grp = match open {
        Some((g, t)) if ts - t <= GROUP_WINDOW_MS => g,
        _ => msg,
    };
    let added = c
        .prepare_cached("INSERT OR IGNORE INTO inbox_items (user_id, message_id, grp, read) VALUES (?1, ?2, ?3, ?4)")?
        .execute(params![user, msg, grp, read as i64])?;
    if added > 0 {
        c.prepare_cached(
            "INSERT INTO inbox_groups (user_id, grp, kind, channel_id, ref, last_id, hidden) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0)
             ON CONFLICT (user_id, grp) DO UPDATE SET last_id = max(last_id, excluded.last_id)",
        )?
        .execute(params![user, grp, kind, channel, target, msg])?;
    }
    Ok(())
}

/// [`add_item`] for many people at once (an @everyone in a big channel): two statements
/// instead of three per person.
fn add_items(c: &Connection, users: &[i64], msg: i64, ts: i64, kind: &str, channel: i64, target: i64) -> rusqlite::Result<()> {
    let ids = serde_json::to_string(users).unwrap_or_else(|_| "[]".into());
    c.prepare_cached(
        "INSERT OR IGNORE INTO inbox_items (user_id, message_id, grp, read)
         SELECT t.value, ?2, COALESCE(
             (SELECT CASE WHEN m.ts >= ?6 THEN g.grp END FROM inbox_groups g INDEXED BY inbox_groups_open JOIN messages m ON m.id = g.last_id
              WHERE g.user_id = t.value AND g.channel_id = ?3 AND g.kind = ?4 AND g.ref = ?5 AND g.hidden = 0
              ORDER BY g.last_id DESC LIMIT 1), ?2), 0
         FROM json_each(?1) t",
    )?
    .execute(params![ids, msg, channel, kind, target, ts - GROUP_WINDOW_MS])?;
    c.prepare_cached(
        "INSERT INTO inbox_groups (user_id, grp, kind, channel_id, ref, last_id, hidden)
         SELECT i.user_id, i.grp, ?3, ?4, ?5, ?2, 0 FROM inbox_items i INDEXED BY inbox_items_message
         WHERE i.message_id = ?2 AND i.user_id IN (SELECT value FROM json_each(?1))
         ON CONFLICT (user_id, grp) DO UPDATE SET last_id = max(last_id, excluded.last_id)",
    )?
    .execute(params![ids, msg, kind, channel, target])?;
    Ok(())
}

/// Who a channel message is for, and as what: (user, kind, target message). Mentions of
/// everyone count only from people allowed to use them (as for phone notifications).
fn concerned(c: &Connection, row: &db::MessageRow, channel: i64, recipients: &[i64]) -> rusqlite::Result<Vec<(i64, &'static str, i64)>> {
    let author = |id: Option<i64>| -> rusqlite::Result<Option<(i64, i64)>> {
        let Some(id) = id else { return Ok(None) };
        c.prepare_cached("SELECT from_id FROM messages WHERE id = ?1")?.query_row([id], |r| r.get(0)).optional().map(|a| a.map(|a| (a, id)))
    };
    let reply = author(row.reply_to)?;
    let root = author(row.thread)?;
    let (names, all) = if row.text.contains('@') { called(&row.text) } else { (vec![], false) };
    let all = all && ch_perms_id(c, channel, row.from_id).map(|p| p & perms::MENTION_ALL != 0).unwrap_or(false);
    let mut named = HashSet::new();
    for n in &names {
        if let Some(id) = c.prepare_cached("SELECT id FROM users WHERE uname = ?1")?.query_row([n], |r| r.get::<_, i64>(0)).optional()? {
            named.insert(id);
        }
    }
    if reply.is_none() && root.is_none() && named.is_empty() && !all {
        return Ok(vec![]);
    }
    let mut out = Vec::new();
    for &u in recipients {
        if u == row.from_id {
            continue;
        }
        let item = match (reply, root) {
            (Some((a, id)), _) if a == u => (u, "reply", id),
            (_, Some((a, id))) if a == u => (u, "thread", id),
            _ if all || named.contains(&u) => (u, "mention", 0),
            _ => continue,
        };
        out.push(item);
    }
    Ok(out)
}

/// After a new message: store the activity items it makes and tell the people whose
/// inbox it lands in (`inbox.new`), so their badge moves without reloading.
pub(crate) fn on_message(app: &App, c: &Connection, row: &db::MessageRow, recipients: &[i64]) {
    if row.deleted {
        return;
    }
    let to: Vec<(i64, &str)> = match row.conv {
        Conv::Dm(_) => recipients
            .iter()
            .filter(|u| **u != row.from_id && !is_muted(c, **u, row.conv) && !db::has_blocked(c, **u, row.from_id).unwrap_or(false))
            .map(|u| (*u, "dm"))
            .collect(),
        Conv::Channel(ch) => {
            let res: rusqlite::Result<Vec<(i64, &str)>> = (|| {
                let items = concerned(c, row, ch, recipients)?;
                if items.is_empty() {
                    return Ok(vec![]);
                }
                let muted = muted_in(c, row.conv)?;
                let blockers: HashSet<i64> = db::blocked_by(c, row.from_id)?.into_iter().collect();
                let items: Vec<_> = items.into_iter().filter(|(u, _, _)| !muted.contains(u) && !blockers.contains(u)).collect();
                // One savepoint: an @everyone in a big channel is one write, not one per person.
                c.execute_batch("SAVEPOINT inbox_add")?;
                let res = (|| {
                    let (many, few): (Vec<_>, Vec<_>) = items.iter().partition(|(_, kind, _)| *kind == "mention");
                    if many.len() > 16 {
                        add_items(c, &many.iter().map(|(u, _, _)| *u).collect::<Vec<_>>(), row.id, row.ts, "mention", ch, 0)?;
                    } else {
                        many.iter().try_for_each(|(u, kind, target)| add_item(c, *u, row.id, row.ts, kind, ch, *target, false))?;
                    }
                    few.iter().try_for_each(|(u, kind, target)| add_item(c, *u, row.id, row.ts, kind, ch, *target, false))
                })();
                if res.is_err() {
                    let _ = c.execute_batch("ROLLBACK TO inbox_add");
                }
                c.execute_batch("RELEASE inbox_add")?;
                res?;
                Ok(items.into_iter().map(|(u, k, _)| (u, k)).collect())
            })();
            res.unwrap_or_else(|e| {
                tracing::warn!("gelen kutusu: {e}");
                vec![]
            })
        }
    };
    if to.is_empty() {
        return;
    }
    let target = match row.conv {
        Conv::Channel(_) => target_for(c, row.conv, 0).unwrap_or_default(),
        Conv::Dm(_) => format!("@{}", row.from),
    };
    for (u, kind) in to {
        app.hub.send_user(u, &event("inbox.new", json!({"id": row.id, "kind": kind, "target": target})), None);
    }
}

/// Fills the activity list from the newest messages when a server moves to schema 32:
/// mentions by name, replies and thread replies (not @everyone). Items up to what the
/// person had read in the old inbox (`users.inbox_read`) start read.
pub(crate) fn backfill(c: &Connection) -> rusqlite::Result<()> {
    let newest: i64 = c.query_row_cached("SELECT COALESCE(MAX(id), 0) FROM messages", [], |r| r.get(0))?;
    let mut st = c.prepare_cached(&format!(
        "SELECT {} FROM messages m JOIN users u ON u.id = m.from_id
         WHERE m.id > ?1 AND m.channel_id IS NOT NULL AND m.deleted = 0 ORDER BY m.id",
        db::MSG_COLS
    ))?;
    let rows: Vec<db::MessageRow> = st.query_map([newest - BACKFILL_WINDOW], db::message_from_row)?.collect::<rusqlite::Result<_>>()?;
    let mut marks: HashMap<i64, i64> = HashMap::new();
    for row in rows {
        let Conv::Channel(ch) = row.conv else { continue };
        // Only named mentions here: permissions for @everyone are not worked out at upgrade.
        let mut row = row;
        if row.text.contains('@') {
            row.text = called(&row.text).0.iter().map(|n| format!("@{n} ")).collect();
        }
        let mut cand = Vec::new();
        let author = |id: Option<i64>| -> rusqlite::Result<Option<i64>> {
            let Some(id) = id else { return Ok(None) };
            c.prepare_cached("SELECT from_id FROM messages WHERE id = ?1")?.query_row([id], |r| r.get(0)).optional()
        };
        cand.extend(author(row.reply_to)?);
        cand.extend(author(row.thread)?);
        for n in called(&row.text).0 {
            cand.extend(c.prepare_cached("SELECT id FROM users WHERE uname = ?1")?.query_row([n], |r| r.get::<_, i64>(0)).optional()?);
        }
        cand.retain(|u| *u != row.from_id);
        cand.sort_unstable();
        cand.dedup();
        let mut members = Vec::new();
        for u in cand {
            if c.prepare_cached("SELECT 1 FROM members WHERE channel_id = ?1 AND user_id = ?2")?.exists(params![ch, u])? {
                members.push(u);
            }
        }
        for (u, kind, target) in concerned(c, &row, ch, &members)? {
            let mark = match marks.get(&u) {
                Some(m) => *m,
                None => {
                    let m: i64 = c.query_row_cached("SELECT inbox_read FROM users WHERE id = ?1", [u], |r| r.get(0))?;
                    marks.insert(u, m);
                    m
                }
            };
            add_item(c, u, row.id, row.ts, kind, ch, target, row.id <= mark)?;
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ counts

/// (activity, chats): unread activity items (at most 99) and private conversations with
/// something unread, muted ones and people I blocked left out.
pub(crate) fn counts(c: &Connection, user: i64) -> rusqlite::Result<(i64, i64)> {
    let activity: i64 = c.prepare_cached(
        "SELECT COUNT(*) FROM (
             SELECT 1 FROM inbox_items i INDEXED BY inbox_items_unread
             JOIN inbox_groups g ON g.user_id = i.user_id AND g.grp = i.grp
             JOIN messages m ON m.id = i.message_id
             WHERE i.user_id = ?1 AND i.read = 0 AND g.hidden = 0
               AND NOT EXISTS (SELECT 1 FROM blocks WHERE user_id = ?1 AND blocked_id = m.from_id)
               AND EXISTS (SELECT 1 FROM members WHERE channel_id = g.channel_id AND user_id = ?1)
               AND NOT EXISTS (SELECT 1 FROM inbox_prefs p WHERE p.user_id = ?1 AND p.conv = 'c:' || g.channel_id AND p.muted = 1)
             LIMIT ?2)",
    )?
    .query_row(params![user, UNREAD_MAX], |r| r.get(0))?;
    // Private conversations: one statement, each conversation an index seek past its read mark.
    let chats: i64 = c.prepare_cached(&format!(
        "SELECT COUNT(*) FROM ({MY_DMS}) x
         WHERE NOT EXISTS (SELECT 1 FROM inbox_prefs p WHERE p.user_id = ?1 AND p.conv = 'd:' || x.id AND p.muted = 1)
           AND NOT EXISTS (SELECT 1 FROM blocks WHERE user_id = ?1 AND blocked_id = x.other)
           AND EXISTS (SELECT 1 FROM messages m INDEXED BY messages_dm
                       WHERE m.dm_id = x.id AND m.from_id = x.other AND m.deleted = 0 AND m.thread IS NULL
                         AND m.id > COALESCE((SELECT last_read FROM reads r WHERE r.user_id = ?1 AND r.conv = 'd:' || x.id), 0)
                         AND m.id > COALESCE((SELECT hidden_upto FROM inbox_prefs p WHERE p.user_id = ?1 AND p.conv = 'd:' || x.id), 0))"
    ))?
    .query_row([user], |r| r.get(0))?;
    Ok((activity, chats))
}

/// My private conversations as (id, other) for ?1 = me, through the indexes on `a` and `b`.
const MY_DMS: &str = "SELECT id, b AS other FROM dms WHERE a = ?1 UNION ALL SELECT id, a AS other FROM dms WHERE b = ?1";

/// The badge: activity + chats, at most 99.
pub(crate) fn unread(c: &Connection, user: i64) -> rusqlite::Result<i64> {
    let (a, b) = counts(c, user)?;
    Ok((a + b).min(UNREAD_MAX))
}

fn counts_json(c: &Connection, user: i64) -> rusqlite::Result<Value> {
    let (a, b) = counts(c, user)?;
    Ok(json!({"unread": (a + b).min(UNREAD_MAX), "activity": a, "chats": b}))
}

/// Sends the counts to the person's sessions (all of them, or all but `skip`).
pub(crate) fn send_counts(app: &App, c: &Connection, user: i64, skip: Option<u64>) {
    if let Ok(v) = counts_json(c, user) {
        app.hub.send_user(user, &event("inbox.unread", v), skip);
    }
}

/// The targets (`#kanal`, `@kisi`) the person muted.
pub(crate) fn muted_targets(c: &Connection, user: i64) -> Result<Vec<String>, ApiError> {
    let mut st = c.prepare_cached("SELECT conv FROM inbox_prefs WHERE user_id = ?1 AND muted = 1")?;
    let keys: Vec<String> = st.query_map([user], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let mut out = Vec::new();
    for k in keys {
        if let Some(conv) = conv_of_key(&k) {
            let t = target_for(c, conv, user)?;
            if t.len() > 1 {
                out.push(t);
            }
        }
    }
    out.sort();
    Ok(out)
}

fn conv_of_key(k: &str) -> Option<Conv> {
    let (kind, id) = k.split_once(':')?;
    let id = id.parse().ok()?;
    match kind {
        "c" => Some(Conv::Channel(id)),
        "d" => Some(Conv::Dm(id)),
        _ => None,
    }
}

// ------------------------------------------------------------------ requests

pub(super) fn handle(app: &App, conn: &Conn, m: &str, p: &Value) -> R {
    let me = conn.me()?.clone();
    let c = app.db.lock().unwrap();
    let limit = |max: i64, def: i64| p.get("limit").and_then(Value::as_i64).unwrap_or(def).clamp(1, max);
    let before = p.get("before").and_then(Value::as_i64).unwrap_or(i64::MAX);
    match m {
        // Since 1.3, kept for 3.0/3.1 apps: every item one by one (private messages too).
        "inbox.list" => legacy_list(app, &c, &me, before, limit(100, 50)),
        "inbox.unread" => Ok(counts_json(&c, me.id)?),
        "inbox.activity" => {
            let (groups, more) = activity(app, &c, me.id, before, limit(50, 30))?;
            Ok(json!({"groups": groups, "more": more}))
        }
        "inbox.chats" => {
            let (chats, more) = chats(app, &c, me.id, before, limit(100, 50))?;
            Ok(json!({"chats": chats, "more": more}))
        }
        "inbox.read" => read(app, conn, &c, &me, p),
        "inbox.hide" => hide(app, conn, &c, &me, p),
        "inbox.mute" => {
            let target = s(p, "target")?;
            let on = p.get("muted").and_then(Value::as_bool).unwrap_or(true);
            let conv = resolve(&c, &me, target, false)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_conversation")))?;
            c.execute(
                "INSERT INTO inbox_prefs (user_id, conv, muted) VALUES (?1, ?2, ?3)
                 ON CONFLICT (user_id, conv) DO UPDATE SET muted = excluded.muted",
                params![me.id, conv.key(), on as i64],
            )?;
            let muted = muted_targets(&c, me.id)?;
            app.hub.send_user(me.id, &event("inbox.muted", json!({"muted": muted})), Some(conn.id));
            send_counts(app, &c, me.id, None);
            Ok(json!({"muted": muted}))
        }
        "inbox.search" => search(app, &c, me.id, s(p, "query")?),
        _ => Err(ApiError::new(code::BAD_REQUEST, tx!("error.unknown_method", method = m))),
    }
}

/// `inbox.list` as 1.3–3.1 apps know it: activity items and private messages from the
/// other side, newest first, one by one.
fn legacy_list(app: &App, c: &Connection, me: &AuthUser, before: i64, limit: i64) -> R {
    let mut ids: Vec<(i64, String, bool)> = Vec::new();
    let mut st = c.prepare_cached(
        "SELECT i.message_id, g.kind, i.read FROM inbox_items i
         JOIN inbox_groups g ON g.user_id = i.user_id AND g.grp = i.grp
         WHERE i.user_id = ?1 AND i.message_id < ?2 AND g.hidden = 0
           AND EXISTS (SELECT 1 FROM members WHERE channel_id = g.channel_id AND user_id = ?1)
         ORDER BY i.message_id DESC LIMIT ?3",
    )?;
    let rows = st.query_map(params![me.id, before, limit + 1], |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? != 0)))?;
    ids.extend(rows.collect::<rusqlite::Result<Vec<_>>>()?);
    for (dm, other) in db::dms_of_user(c, me.id)? {
        let read = db::last_read(c, me.id, Conv::Dm(dm))?.unwrap_or(0);
        let mut st = c.prepare_cached(
            "SELECT id FROM messages INDEXED BY messages_dm WHERE dm_id = ?1 AND id < ?2 AND from_id = ?3 AND deleted = 0 AND thread IS NULL
             ORDER BY id DESC LIMIT ?4",
        )?;
        let rows = st.query_map(params![dm, before, other, limit + 1], |r| r.get::<_, i64>(0))?;
        for id in rows {
            let id = id?;
            ids.push((id, "dm".into(), id <= read));
        }
    }
    ids.sort_unstable_by_key(|x| std::cmp::Reverse(x.0));
    let more = ids.len() as i64 > limit;
    let blocked = blocked_set(c, me.id)?;
    let mut items = Vec::new();
    for (id, kind, read) in ids.into_iter().take(limit as usize) {
        let Some(row) = db::message_by_id(c, id)? else { continue };
        if row.deleted || blocked.contains(&row.from_id) {
            continue;
        }
        let target = target_for(c, row.conv, me.id)?;
        items.push(json!({"kind": kind, "message": message_proto(app, c, &row, me.id)?, "target": target, "read": read}));
    }
    Ok(json!({"items": items, "unread": unread(c, me.id)?, "more": more}))
}

/// Activity groups, newest first, `before` a group's `last` id.
fn activity(app: &App, c: &Connection, user: i64, before: i64, limit: i64) -> Result<(Vec<Value>, bool), ApiError> {
    let mut st = c.prepare_cached(
        "SELECT g.grp, g.kind, g.channel_id, g.ref, g.last_id FROM inbox_groups g INDEXED BY inbox_groups_list
         WHERE g.user_id = ?1 AND g.hidden = 0 AND g.last_id < ?2
           AND EXISTS (SELECT 1 FROM members WHERE channel_id = g.channel_id AND user_id = ?1)
           AND EXISTS (SELECT 1 FROM inbox_items i INDEXED BY inbox_items_grp JOIN messages m ON m.id = i.message_id
                       WHERE i.user_id = ?1 AND i.grp = g.grp
                         AND NOT EXISTS (SELECT 1 FROM blocks WHERE user_id = ?1 AND blocked_id = m.from_id))
         ORDER BY g.last_id DESC LIMIT ?3",
    )?;
    let rows: Vec<(i64, String, i64, i64, i64)> =
        st.query_map(params![user, before, limit + 1], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect::<rusqlite::Result<_>>()?;
    let more = rows.len() as i64 > limit;
    let blocked = blocked_set(c, user)?;
    let mut out = Vec::new();
    // Groups of channels I left and groups only of people I blocked are skipped by the
    // query itself: a page of them must not come back empty with `more` (the app would
    // show nothing and ask for the same page again).
    for (grp, kind, channel, target, last) in rows.into_iter().take(limit as usize) {
        if let Some(g) = group_json(app, c, user, &blocked, grp, &kind, channel, target, last)? {
            out.push(g);
        }
    }
    Ok((out, more))
}

/// One group as the app shows it: who (newest first, distinct), how many, how many unread,
/// the newest message and, for replies, a line of the message they answer.
#[allow(clippy::too_many_arguments)]
fn group_json(app: &App, c: &Connection, user: i64, blocked: &HashSet<i64>, grp: i64, kind: &str, channel: i64, target: i64, last: i64) -> Result<Option<Value>, ApiError> {
    let mut st = c.prepare_cached(
        "SELECT i.message_id, i.read, m.from_id, u.username, u.display_name FROM inbox_items i INDEXED BY inbox_items_grp
         JOIN messages m ON m.id = i.message_id JOIN users u ON u.id = m.from_id
         WHERE i.user_id = ?1 AND i.grp = ?2 AND m.deleted = 0 ORDER BY i.message_id DESC LIMIT ?3",
    )?;
    let rows: Vec<(i64, bool, i64, String, String)> = st
        .query_map(params![user, grp, GROUP_PEEK], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? != 0, r.get(2)?, r.get(3)?, r.get(4)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let rows: Vec<_> = rows.into_iter().filter(|r| !blocked.contains(&r.2)).collect();
    let Some(newest) = rows.first() else { return Ok(None) };
    let Some(msg) = db::message_by_id(c, newest.0)? else { return Ok(None) };
    let mut people: Vec<Value> = Vec::new();
    let mut seen = HashSet::new();
    for r in &rows {
        if seen.insert(r.2) && people.len() < 3 {
            people.push(json!({"name": r.3, "display": r.4}));
        }
    }
    let about = if target > 0 {
        db::message_by_id(c, target)?.filter(|m| !m.deleted).map(|m| m.text.chars().take(120).collect::<String>())
    } else {
        None
    };
    Ok(Some(json!({
        "id": grp,
        "kind": kind,
        "target": target_for(c, Conv::Channel(channel), user)?,
        "ref": if target > 0 { Some(target) } else { None },
        "about": about,
        "people": people,
        "people_count": seen.len(),
        "count": rows.len(),
        "unread": rows.iter().filter(|r| !r.1).count(),
        "last": last,
        "message": message_proto(app, c, &msg, user)?,
    })))
}

/// Private conversations with at least one message, newest first; `before` is a chat's
/// `last` id. Conversations hidden since their last message are left out.
fn chats(app: &App, c: &Connection, user: i64, before: i64, limit: i64) -> Result<(Vec<Value>, bool), ApiError> {
    let mut st = c.prepare_cached(&format!(
        "SELECT last, id, other FROM (
             SELECT x.id, x.other,
                    (SELECT id FROM messages INDEXED BY messages_dm WHERE dm_id = x.id AND thread IS NULL ORDER BY id DESC LIMIT 1) AS last,
                    COALESCE((SELECT hidden_upto FROM inbox_prefs WHERE user_id = ?1 AND conv = 'd:' || x.id), 0) AS hidden
             FROM ({MY_DMS}) x)
         WHERE last IS NOT NULL AND last < ?2 AND last > hidden ORDER BY last DESC LIMIT ?3"
    ))?;
    let all: Vec<(i64, i64, i64)> = st.query_map(params![user, before, limit + 1], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
    let more = all.len() as i64 > limit;
    let mut out = Vec::new();
    for (last, dm, other) in all.into_iter().take(limit as usize) {
        out.extend(chat_json(app, c, user, dm, other, last)?);
    }
    Ok((out, more))
}

fn chat_json(app: &App, c: &Connection, user: i64, dm: i64, other: i64, last: i64) -> Result<Option<Value>, ApiError> {
    let Some(o) = db::user_by_id(c, other)? else { return Ok(None) };
    let Some(row) = db::message_by_id(c, last)? else { return Ok(None) };
    let conv = Conv::Dm(dm);
    let blocked = db::has_blocked(c, user, other)?;
    let unread = if blocked { 0 } else { db::unread(c, user, &o.username, conv)?.0 };
    Ok(Some(json!({
        "target": format!("@{}", o.username),
        "user": o.to_proto(&app.public_url()),
        "message": message_proto(app, c, &row, user)?,
        "last": last,
        "unread": unread,
        "muted": is_muted(c, user, conv),
        "blocked": blocked,
    })))
}

/// The ids in `p[key]` (a list of numbers), at most 200.
fn id_list(p: &Value, key: &str) -> Vec<i64> {
    p.get(key).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_i64).take(200).collect()).unwrap_or_default()
}

/// The private conversations named in `p.targets` (`@kisi`), at most 200.
fn chat_targets(c: &Connection, me: &AuthUser, p: &Value) -> Result<Vec<Conv>, ApiError> {
    let mut out = Vec::new();
    for t in p.get("targets").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default().iter().take(200) {
        let t = t.as_str().ok_or_else(|| bad(tx!("inbox.err.targets")))?;
        if !t.starts_with('@') {
            return Err(bad(tx!("inbox.err.targets")));
        }
        out.extend(resolve(c, me, t, false)?);
    }
    Ok(out)
}

/// `inbox.read`: `{groups?: [id], targets?: ["@kisi"], all?: "activity"|"chats"|"everything"}`.
/// Without any of them (and with `upto`, as 1.3–3.1 apps send it) the activity items up
/// to that message are marked read.
fn read(app: &App, conn: &Conn, c: &Connection, me: &AuthUser, p: &Value) -> R {
    let groups = id_list(p, "groups");
    let mut targets = chat_targets(c, me, p)?;
    let all = os(p, "all");
    if !matches!(all, None | Some("activity" | "chats" | "everything")) {
        return Err(bad(tx!("inbox.err.all")));
    }
    let tx = c.unchecked_transaction()?;
    for g in &groups {
        tx.prepare_cached("UPDATE inbox_items INDEXED BY inbox_items_grp SET read = 1 WHERE user_id = ?1 AND grp = ?2 AND read = 0")?.execute(params![me.id, g])?;
    }
    // The 1.3–3.1 form is the one without any of the new fields (not one whose lists came
    // out empty: a conversation with no messages yet must not read the whole activity tab).
    let legacy = all.is_none() && p.get("groups").is_none() && p.get("targets").is_none();
    if matches!(all, Some("activity" | "everything")) || legacy {
        let upto = p.get("upto").and_then(Value::as_i64).unwrap_or(i64::MAX);
        tx.prepare_cached("UPDATE inbox_items SET read = 1 WHERE user_id = ?1 AND read = 0 AND message_id <= ?2")?.execute(params![me.id, upto])?;
    }
    if matches!(all, Some("chats" | "everything")) {
        targets = db::dms_of_user(&tx, me.id)?.into_iter().map(|(dm, _)| Conv::Dm(dm)).collect();
    }
    let mut moved = Vec::new();
    for conv in targets {
        let Some(last) = db::last_message_id(&tx, conv)? else { continue };
        if db::last_read(&tx, me.id, conv)?.unwrap_or(0) < last {
            moved.push((conv, db::set_read(&tx, me.id, conv, last)?));
        }
    }
    tx.commit()?;
    // Other devices: the conversation's own read mark, then the inbox.
    for (conv, last) in moved {
        let t = target_for(c, conv, me.id)?;
        app.hub.send_user(me.id, &event("read.updated", json!({"target": t, "last_read": last})), None);
    }
    app.hub.send_user(me.id, &event("inbox.changed", json!({})), Some(conn.id));
    let v = counts_json(c, me.id)?;
    app.hub.send_user(me.id, &event("inbox.unread", v.clone()), Some(conn.id));
    Ok(v)
}

/// `inbox.hide`: `{groups?: [id], targets?: ["@kisi"]}`. A hidden group is read and
/// stays away; a hidden conversation comes back with its next message.
fn hide(app: &App, conn: &Conn, c: &Connection, me: &AuthUser, p: &Value) -> R {
    let groups = id_list(p, "groups");
    let targets = chat_targets(c, me, p)?;
    let tx = c.unchecked_transaction()?;
    for g in &groups {
        tx.prepare_cached("UPDATE inbox_groups SET hidden = 1 WHERE user_id = ?1 AND grp = ?2")?.execute(params![me.id, g])?;
        tx.prepare_cached("UPDATE inbox_items INDEXED BY inbox_items_grp SET read = 1 WHERE user_id = ?1 AND grp = ?2 AND read = 0")?.execute(params![me.id, g])?;
    }
    for conv in targets {
        let last = db::last_message_id(&tx, conv)?.unwrap_or(0);
        tx.prepare_cached(
            "INSERT INTO inbox_prefs (user_id, conv, hidden_upto) VALUES (?1, ?2, ?3)
             ON CONFLICT (user_id, conv) DO UPDATE SET hidden_upto = excluded.hidden_upto",
        )?
        .execute(params![me.id, conv.key(), last])?;
    }
    tx.commit()?;
    app.hub.send_user(me.id, &event("inbox.changed", json!({})), Some(conn.id));
    let v = counts_json(c, me.id)?;
    app.hub.send_user(me.id, &event("inbox.unread", v.clone()), Some(conn.id));
    Ok(v)
}

/// Lower case without Turkish accents, for matching what someone typed.
fn fold(s: &str) -> String {
    db::search_norm(s)
        .chars()
        .map(|c| match c {
            'ç' => 'c',
            'ğ' => 'g',
            'ö' => 'o',
            'ş' => 's',
            'ü' => 'u',
            'â' => 'a',
            'î' => 'i',
            'û' => 'u',
            c => c,
        })
        .collect()
}

/// `inbox.search {query}`: private conversations whose person matches, private messages
/// whose text matches (full-text index) and activity groups whose people or text match.
fn search(app: &App, c: &Connection, user: i64, query: &str) -> R {
    // As for `msg.search`: a long query is a lot of work under the database lock.
    if query.trim().chars().count() > 200 {
        return Err(bad(tx!("error.query_long")));
    }
    let q = fold(query.trim());
    if q.chars().count() < 2 {
        return Ok(json!({"chats": [], "messages": [], "activity": []}));
    }
    let dms = db::dms_of_user(c, user)?;
    // People.
    let mut chats = Vec::new();
    for (dm, other) in &dms {
        let Some(o) = db::user_by_id(c, *other)? else { continue };
        if !fold(&o.username).contains(&q) && !fold(&o.display_name).contains(&q) {
            continue;
        }
        if let Some(last) = db::last_message_id(c, Conv::Dm(*dm))? {
            chats.extend(chat_json(app, c, user, *dm, *other, last)?);
        }
        if chats.len() >= 20 {
            break;
        }
    }
    chats.sort_by_key(|x| -x["last"].as_i64().unwrap_or(0));
    // Private messages.
    let mut messages = Vec::new();
    if let Some(fq) = db::search_query(query) {
        let mut st = c.prepare_cached(&format!(
            "SELECT {} FROM msg_fts f JOIN messages m ON m.id = f.rowid JOIN users u ON u.id = m.from_id
             WHERE msg_fts MATCH ?1 AND m.deleted = 0 AND m.dm_id IN (SELECT id FROM dms WHERE a = ?2 UNION SELECT id FROM dms WHERE b = ?2)
               AND NOT EXISTS (SELECT 1 FROM blocks WHERE user_id = ?2 AND blocked_id = m.from_id)
             ORDER BY f.rowid DESC LIMIT 20",
            db::MSG_COLS
        ))?;
        let rows: Vec<db::MessageRow> = st.query_map(params![fq, user], db::message_from_row)?.collect::<rusqlite::Result<_>>()?;
        for row in rows {
            messages.push(json!({"target": target_for(c, row.conv, user)?, "message": message_proto(app, c, &row, user)?}));
        }
    }
    // Activity: the newest items, matched on the author's names and the text.
    let blocked = blocked_set(c, user)?;
    let mut st = c.prepare_cached(
        "SELECT i.grp, m.text, u.username, u.display_name, m.from_id FROM inbox_items i
         JOIN messages m ON m.id = i.message_id JOIN users u ON u.id = m.from_id
         WHERE i.user_id = ?1 AND m.deleted = 0 ORDER BY i.message_id DESC LIMIT ?2",
    )?;
    let rows: Vec<(i64, String, String, String, i64)> =
        st.query_map(params![user, SEARCH_ITEMS], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect::<rusqlite::Result<_>>()?;
    let mut hits: Vec<i64> = Vec::new();
    for (grp, text, name, display, from) in rows {
        // What people I blocked wrote does not make a group a hit (the group shows without them).
        if blocked.contains(&from) {
            continue;
        }
        if !hits.contains(&grp) && (fold(&name).contains(&q) || fold(&display).contains(&q) || fold(&text).contains(&q)) {
            hits.push(grp);
            if hits.len() >= 20 {
                break;
            }
        }
    }
    let mut activity = Vec::new();
    for grp in hits {
        let g: Option<(String, i64, i64, i64, bool)> = c
            .prepare_cached("SELECT kind, channel_id, ref, last_id, hidden FROM inbox_groups WHERE user_id = ?1 AND grp = ?2")?
            .query_row(params![user, grp], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get::<_, i64>(4)? != 0)))
            .optional()?;
        let Some((kind, channel, target, last, hidden)) = g else { continue };
        if hidden || db::membership(c, channel, user)?.is_none() {
            continue;
        }
        activity.extend(group_json(app, c, user, &blocked, grp, &kind, channel, target, last)?);
    }
    Ok(json!({"chats": chats, "messages": messages, "activity": activity}))
}

#[cfg(test)]
mod tests {
    #[test]
    fn called_names() {
        let (n, all) = super::called("@Ece bak, @kerem. ve @ece; mail@site.com @herkes @ceméz");
        assert_eq!(n, ["ece", "kerem"]);
        assert!(all);
        let (n, all) = super::called("@a.b.c. selam @x");
        assert_eq!(n, ["a.b.c"]);
        assert!(!all);
    }
}
