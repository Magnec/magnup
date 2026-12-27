//! End-to-end encrypted private channels (4.2, karar 0061 §B, PROTOCOL §39,
//! docs/SIFRELEME.md "Kanallarda uçtan uca şifreleme").
//!
//! The server never sees a channel key. Each member device has its own *sender key* per
//! channel and hands it to the other member devices inside the existing pairwise
//! encrypted sessions (Double Ratchet); this module only stores and relays those opaque
//! envelopes, keeps the channel's encryption id and epoch, and refuses plain text in an
//! encrypted channel. The epoch goes up (a database trigger, schema 37) whenever a member
//! or one of a member's devices goes away; messages and sender keys under an older epoch
//! are refused, so senders make new keys that the one who left never gets.

use serde_json::{json, Value};

use super::*;

/// A channel with more members than this cannot be encrypted (every rotation sends one
/// envelope to each member device).
pub(crate) const MAX_MEMBERS: u32 = 500;
/// Envelopes in one `e2ee.skey.send`.
const MAX_KEYS_PER_CALL: usize = 100;
/// Sender keys kept for one (sender device, receiving device) pair: a device that was
/// away for a while still finds the keys of a few rotations.
const KEPT_PER_PAIR: i64 = 4;
/// One envelope (a sender key under a ratchet session), base64.
const SKEY_DATA: usize = 4096;
/// Pending sender keys returned at once.
const PENDING_PAGE: i64 = 500;

pub(crate) fn handles(m: &str) -> bool {
    matches!(m, "channel.e2ee.enable" | "e2ee.channel" | "e2ee.skey.send" | "e2ee.skeys" | "e2ee.skeys.ack")
}

fn b64ish(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=' | '-' | '_'))
}

/// A sender key id: 8 to 32 characters of base64url (the app makes 12 random bytes).
fn key_id_ok(k: &str) -> bool {
    (8..=32).contains(&k.len()) && k.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

fn sig_ok(s: &str) -> bool {
    s.len() == 88 && s.ends_with("==") && b64ish(s, 88)
}

/// A new channel encryption id: 16 random bytes, base64url without padding.
fn new_id() -> String {
    use base64::Engine;
    use rand::RngCore;
    let mut b = [0u8; 16];
    rand::rng().fill_bytes(&mut b);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

/// What apps before 4.2 show for an encrypted channel's message (they do not know
/// `extra.e2ee_ch`): see `i18n::message_text`.
pub(crate) fn old_app_text() -> String {
    tx!("message.e2ee_channel")
}

fn epoch_error(now: i64) -> ApiError {
    ApiError::new(code::CONFLICT, tx!("error.e2ee_channel_epoch", epoch = now))
}

/// The encryption of a channel, if it has any.
pub(crate) fn of(c: &Connection, conv: Conv) -> Result<Option<proto::ChannelE2ee>, ApiError> {
    match conv {
        Conv::Channel(ch) => Ok(db::channel_by_id(c, ch)?.and_then(|r| r.e2ee)),
        Conv::Dm(_) => Ok(None),
    }
}

/// Server-side senders (webhooks, announcements, welcome lines, bots' scheduled posts)
/// cannot write into an encrypted channel: they have no member device. Lines the server
/// writes about the channel itself (`extra.system`) are allowed.
pub(crate) fn plain_refused(c: &Connection, conv: Conv, extra: Option<&Value>) -> Result<(), ApiError> {
    if extra.is_some_and(|x| x.get("system").is_some()) {
        return Ok(());
    }
    if of(c, conv)?.is_some() {
        return Err(ApiError::new(code::FORBIDDEN, tx!("error.e2ee_channel_plain")));
    }
    Ok(())
}

/// The shape of a channel message (`e2ee` with `v: 3`), bound to this channel and epoch:
/// `{v: 3, ch, d, k, ep, i, c, s}`.
pub(crate) fn check_payload(e: &Value, info: &proto::ChannelE2ee) -> Result<Value, ApiError> {
    let st = |k: &str| e.get(k).and_then(Value::as_str).unwrap_or("");
    let ch = st("ch");
    let d = st("d");
    let k = st("k");
    let c = st("c");
    let sg = st("s");
    let ep = e.get("ep").and_then(Value::as_i64).unwrap_or(-1);
    let i = e.get("i").and_then(Value::as_i64).unwrap_or(-1);
    if e.get("v").and_then(Value::as_i64) != Some(3)
        || !super::e2ee::device_id_ok(d)
        || !key_id_ok(k)
        || !b64ish(c, 56_000)
        || !sig_ok(sg)
        || !(0..=1 << 31).contains(&i)
        || ep < 0
    {
        return Err(bad("e2ee: {v: 3, ch, d, k, ep, i, c, s} expected"));
    }
    if ch != info.id {
        return Err(bad(tx!("error.e2ee_channel_other")));
    }
    if ep != info.epoch {
        return Err(epoch_error(info.epoch));
    }
    Ok(json!({"v": 3, "ch": ch, "d": d, "k": k, "ep": ep, "i": i, "c": c, "s": sg}))
}

/// `d` must be one of the sender's own devices.
pub(crate) fn check_device(c: &Connection, me: i64, device: &str) -> Result<(), ApiError> {
    let owner: Option<i64> = c.query_row_cached("SELECT user_id FROM e2ee_devices WHERE id = ?1", [device], |r| r.get(0)).optional()?;
    if owner != Some(me) {
        return Err(bad("e2ee.d: not one of your devices"));
    }
    Ok(())
}

/// When `user` joined `channel` (ms), for hiding what they cannot read.
pub(crate) fn joined(c: &Connection, channel: i64, user: i64) -> Result<i64, ApiError> {
    Ok(c.query_row_cached("SELECT joined FROM members WHERE channel_id = ?1 AND user_id = ?2", rusqlite::params![channel, user], |r| r.get(0)).optional()?.unwrap_or(0))
}

fn my_device(c: &Connection, conn: &Conn) -> Result<String, ApiError> {
    let Some(sid) = conn.session else { return Err(ApiError::new(code::FORBIDDEN, tx!("error.session_login_first"))) };
    c.query_row_cached("SELECT id FROM e2ee_devices WHERE session_id = ?1", [sid], |r| r.get(0))
        .optional()?
        .ok_or_else(|| bad(tx!("error.e2ee_no_device")))
}

/// An encrypted channel the caller is a member of.
fn member_channel(c: &Connection, me: i64, name: &str) -> Result<(db::ChannelRow, proto::ChannelE2ee), ApiError> {
    let row = db::channel_by_name(c, name)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_channel")))?;
    if db::membership(c, row.id, me)?.is_none() {
        return Err(ApiError::new(code::NOT_MEMBER, tx!("error.not_in_channel", channel = row.name)));
    }
    let info = row.e2ee.clone().ok_or_else(|| bad(tx!("error.e2ee_channel_not")))?;
    Ok((row, info))
}

pub(crate) fn handle(app: &App, conn: &Conn, m: &str, p: &Value) -> R {
    let me = conn.me()?.clone();
    match m {
        // {name, confirm: name}: a manager turns encryption on for a private text channel.
        // There is no way back (karar 0061 §B; docs/SIFRELEME.md explains why).
        "channel.e2ee.enable" => {
            let name = s(p, "name")?;
            let (row, n) = {
                let c = app.db.lock().unwrap();
                let row = db::channel_by_name(&c, name)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_channel")))?;
                if ch_perms(&c, &row, me.id)? & perms::MANAGE_CHANNEL == 0 {
                    return Err(ApiError::new(code::FORBIDDEN, tx!("error.cannot_manage_channel")));
                }
                if row.e2ee.is_some() {
                    return Err(ApiError::new(code::CONFLICT, tx!("error.e2ee_channel_already")));
                }
                if !row.private {
                    return Err(bad(tx!("error.e2ee_channel_private")));
                }
                if row.kind != "text" {
                    return Err(bad(tx!("error.e2ee_channel_kind")));
                }
                let n = db::member_count(&c, row.id)?;
                if n > MAX_MEMBERS {
                    return Err(ApiError::new(code::TOO_LARGE, tx!("error.e2ee_channel_large", max = MAX_MEMBERS)));
                }
                if !os(p, "confirm").is_some_and(|x| x.eq_ignore_ascii_case(&row.name)) {
                    return Err(bad(tx!("error.e2ee_channel_confirm")));
                }
                // Private by its own override, so that no category change can open it up.
                let ev = perms::overrides(&c, "channel", row.id)?.into_iter().find(|o| o.kind == "role" && o.target == perms::EVERYONE);
                let (allow, deny) = ev.map(|o| (o.allow, o.deny)).unwrap_or((0, 0));
                if deny & perms::VIEW == 0 {
                    perms::set_override(&c, "channel", row.id, "role", perms::EVERYONE, allow & !perms::VIEW, deny | perms::VIEW)?;
                }
                c.execute(
                    "UPDATE channels SET e2ee_id = ?2, e2ee_epoch = 1, e2ee_since = ?3, e2ee_by = ?4 WHERE id = ?1",
                    rusqlite::params![row.id, new_id(), now_ms(), me.username],
                )?;
                super::bridges::unlink_channel(app, &c, row.id)?;
                crate::audit::log(&c, me.id, "channel.e2ee", Some(&row.name), json!({}))?;
                (db::channel_by_id(&c, row.id)?.expect("exists"), n)
            };
            // Guests have no keys, and are not to be among those who read it (karar 0064).
            super::guests::clear_channel(app, &row.name);
            let extra = json!({"system": {"kind": "e2ee", "by": me.username}});
            let _ = post_system_channel(app, row.id, &tx!("system.e2ee_on", user = me.username), Some(&extra));
            let c = app.db.lock().unwrap();
            let proto = row.to_proto(n);
            app.hub.send_users(&db::member_ids(&c, row.id)?, &event("channel.updated", json!({"channel": proto, "by": me.username})), None);
            Ok(json!({"channel": proto}))
        }
        // {name} -> {id, epoch, members: {name: {sign, ksig, legacy, devices}}}: who the
        // sender keys go to, as one snapshot. Apps check every device's certificate.
        "e2ee.channel" => {
            let c = app.db.lock().unwrap();
            let (row, info) = member_channel(&c, me.id, s(p, "name")?)?;
            let mut out = serde_json::Map::new();
            for (uid, uname, _, _) in db::members(&c, row.id)? {
                out.insert(uname, super::e2ee::user_devices(&c, uid)?);
            }
            Ok(json!({"id": info.id, "epoch": info.epoch, "members": out}))
        }
        // {channel, device, key, epoch, keys: {device: data}}: my device's sender key for
        // the channel, sealed for each receiving device in our pairwise session.
        "e2ee.skey.send" => {
            let name = s(p, "channel")?;
            let device = s(p, "device")?;
            let key = s(p, "key")?;
            let epoch = p.get("epoch").and_then(Value::as_i64).unwrap_or(-1);
            let keys = p.get("keys").and_then(Value::as_object).ok_or_else(|| bad("keys: {device: data} expected"))?;
            if keys.is_empty() || keys.len() > MAX_KEYS_PER_CALL || !key_id_ok(key) {
                return Err(bad("keys: 1 to 100 envelopes; key: a sender key id"));
            }
            let now = now_ms();
            let mut c = app.db.lock().unwrap();
            let (row, info) = member_channel(&c, me.id, name)?;
            check_device(&c, me.id, device)?;
            if epoch != info.epoch {
                return Err(epoch_error(info.epoch));
            }
            let tx = c.transaction()?;
            let mut to = Vec::new();
            for (dev, data) in keys {
                let data = data.as_str().unwrap_or("");
                if !super::e2ee::device_id_ok(dev) || !b64ish(data, SKEY_DATA) {
                    return Err(bad("keys: {device: data} with data at most 4096 base64 characters"));
                }
                // Only to devices of the channel's members.
                let owner: Option<i64> = tx
                    .query_row(
                        "SELECT d.user_id FROM e2ee_devices d JOIN members m ON m.user_id = d.user_id AND m.channel_id = ?2 WHERE d.id = ?1",
                        rusqlite::params![dev, row.id],
                        |r| r.get(0),
                    )
                    .optional()?;
                let Some(owner) = owner else {
                    return Err(bad(tx!("error.e2ee_channel_device", device = dev)));
                };
                tx.execute(
                    "INSERT INTO e2ee_skeys (channel_id, sender_id, sender_device, recipient_id, device, key_id, epoch, data, created)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    rusqlite::params![row.id, me.id, device, owner, dev, key, epoch, data, now],
                )?;
                tx.execute(
                    "DELETE FROM e2ee_skeys WHERE channel_id = ?1 AND sender_device = ?2 AND device = ?3 AND id NOT IN
                     (SELECT id FROM e2ee_skeys WHERE channel_id = ?1 AND sender_device = ?2 AND device = ?3 ORDER BY id DESC LIMIT ?4)",
                    rusqlite::params![row.id, device, dev, KEPT_PER_PAIR],
                )?;
                if !to.contains(&owner) {
                    to.push(owner);
                }
            }
            tx.commit()?;
            drop(c);
            app.hub.send_users(&to, &event("e2ee.skeys", json!({"channel": row.name})), None);
            Ok(json!({"sent": keys.len()}))
        }
        // -> {keys: [{id, channel, ch, from, device, key, epoch, data, created}], more}:
        // sender keys waiting for this session's device, oldest first.
        "e2ee.skeys" => {
            let c = app.db.lock().unwrap();
            let mine = my_device(&c, conn)?;
            let mut st = c.prepare_cached(
                "SELECT k.id, ch.name, ch.e2ee_id, u.username, k.sender_device, k.key_id, k.epoch, k.data, k.created
                 FROM e2ee_skeys k JOIN channels ch ON ch.id = k.channel_id JOIN users u ON u.id = k.sender_id
                 WHERE k.device = ?1 ORDER BY k.id LIMIT ?2",
            )?;
            let keys = st
                .query_map(rusqlite::params![mine, PENDING_PAGE + 1], |r| {
                    Ok(json!({
                        "id": r.get::<_, i64>(0)?, "channel": r.get::<_, String>(1)?, "ch": r.get::<_, Option<String>>(2)?,
                        "from": r.get::<_, String>(3)?, "device": r.get::<_, String>(4)?, "key": r.get::<_, String>(5)?,
                        "epoch": r.get::<_, i64>(6)?, "data": r.get::<_, String>(7)?, "created": r.get::<_, i64>(8)?,
                    }))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let more = keys.len() as i64 > PENDING_PAGE;
            let keys: Vec<Value> = keys.into_iter().take(PENDING_PAGE as usize).collect();
            Ok(json!({"keys": keys, "more": more}))
        }
        // {ids}: this device stored these sender keys; the server forgets them.
        "e2ee.skeys.ack" => {
            let ids: Vec<i64> = p.get("ids").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_i64).take(PENDING_PAGE as usize).collect()).unwrap_or_default();
            let c = app.db.lock().unwrap();
            let mine = my_device(&c, conn)?;
            let mut st = c.prepare_cached("DELETE FROM e2ee_skeys WHERE id = ?1 AND device = ?2")?;
            let mut n = 0;
            for id in ids {
                n += st.execute(rusqlite::params![id, mine])?;
            }
            Ok(json!({"deleted": n}))
        }
        _ => Err(bad(tx!("error.unknown_method", method = m))),
    }
}
