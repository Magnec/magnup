//! End-to-end encrypted private messages (karar 0043, docs/SIFRELEME.md).
//!
//! The server only keeps what it cannot read: each person's public key, their private
//! key locked with a key derived from their recovery passphrase (Argon2id on the device),
//! and the ciphertext of messages. Encryption and decryption happen in the apps.

use serde_json::{json, Value};

use super::*;

/// A public key: 32 bytes, base64.
fn key_ok(k: &str) -> bool {
    k.len() == 44 && k.ends_with('=') && k.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '='))
}

fn b64ish(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=' | '-' | '_'))
}

/// A device id: 16 to 32 characters of base64url (the app makes 16 random bytes).
fn device_ok(d: &str) -> bool {
    (16..=32).contains(&d.len()) && d.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

/// An Ed25519 signature: 64 bytes, base64.
fn sig_ok(s: &str) -> bool {
    s.len() == 88 && s.ends_with("==") && b64ish(s, 88)
}

/// Whether `ksig` is the account signing key `sign`'s signature over the first-stage key
/// `key` (`"magnup-key-v1" ‖ key`, 4.1): apps check it so that the server cannot hand out a
/// key of its own for someone; the server checks it only to refuse garbage.
fn key_sig_ok(key: &str, sign: &str, ksig: &str) -> bool {
    use base64::Engine;
    let std = &base64::engine::general_purpose::STANDARD;
    let (Ok(k), Ok(pk), Ok(sg)) = (std.decode(key), std.decode(sign), std.decode(ksig)) else { return false };
    let mut msg = b"magnup-key-v1".to_vec();
    msg.extend_from_slice(&k);
    magnup_proto::nearby::verify(&magnup_proto::nearby::b64(&pk), &msg, &magnup_proto::nearby::b64(&sg))
}

/// Upper bounds (karar 0047 §7, docs/SIFRELEME.md "Sınırlar").
pub(crate) const MAX_DEVICES: i64 = 10;
const MAX_OTKS: i64 = 100;
const OTKS_LOW: i64 = 10;
const MAX_ENVELOPES: usize = 2 * MAX_DEVICES as usize;
const HISTORY_CHUNK: usize = 48_000;
const HISTORY_CHUNKS: i64 = 2000;
const HISTORY_BYTES: i64 = 32 * 1024 * 1024;
/// A session that ran an app without per-device keys (1.3–1.5) within this time keeps
/// its user on the first-stage scheme.
const LEGACY_DAYS: i64 = 60;

/// The encrypted part of a message, after a shape check. Version 1 (karar 0043):
/// `{v: 1, n, c, k, r, a?}`; version 2 (karar 0047): `{v: 2, d, n, c, e: {device:
/// {k, p, i, c, x?}}}`, one envelope per receiving device.
pub(crate) fn device_id_ok(d: &str) -> bool {
    device_ok(d)
}

pub(crate) fn check_payload(e: &Value) -> Result<Value, ApiError> {
    match e.get("v").and_then(Value::as_i64).unwrap_or(0) {
        1 => check_v1(e),
        2 => check_v2(e),
        _ => Err(bad("e2ee: version 1 or 2 expected")),
    }
}

fn check_v1(e: &Value) -> Result<Value, ApiError> {
    let n = e.get("n").and_then(Value::as_str).unwrap_or("");
    let c = e.get("c").and_then(Value::as_str).unwrap_or("");
    let k = e.get("k").and_then(Value::as_str).unwrap_or("");
    let r = e.get("r").and_then(Value::as_str).unwrap_or("");
    if !b64ish(n, 32) || !b64ish(c, 24_000) || !key_ok(k) || !key_ok(r) {
        return Err(bad("e2ee: {v: 1, n, c, k, r} expected"));
    }
    let mut out = json!({"v": 1, "n": n, "c": c, "k": k, "r": r});
    // Encrypted attachment details (1.6), next to the text old apps still read.
    if let Some(a) = e.get("a").filter(|a| !a.is_null()) {
        let an = a.get("n").and_then(Value::as_str).unwrap_or("");
        let ac = a.get("c").and_then(Value::as_str).unwrap_or("");
        if !b64ish(an, 32) || !b64ish(ac, 56_000) {
            return Err(bad("e2ee.a: {n, c} expected"));
        }
        out["a"] = json!({"n": an, "c": ac});
    }
    Ok(out)
}

fn check_v2(e: &Value) -> Result<Value, ApiError> {
    let d = e.get("d").and_then(Value::as_str).unwrap_or("");
    let n = e.get("n").and_then(Value::as_str).unwrap_or("");
    let c = e.get("c").and_then(Value::as_str).unwrap_or("");
    let env = e.get("e").and_then(Value::as_object);
    let Some(env) = env.filter(|m| !m.is_empty() && m.len() <= MAX_ENVELOPES) else {
        return Err(bad("e2ee.e: 1 to 20 envelopes expected"));
    };
    if !device_ok(d) || !b64ish(n, 32) || !b64ish(c, 56_000) {
        return Err(bad("e2ee: {v: 2, d, n, c, e} expected"));
    }
    let mut out = serde_json::Map::new();
    for (dev, x) in env {
        let k = x.get("k").and_then(Value::as_str).unwrap_or("");
        let pn = x.get("p").and_then(Value::as_i64).unwrap_or(-1);
        let i = x.get("i").and_then(Value::as_i64).unwrap_or(-1);
        let ec = x.get("c").and_then(Value::as_str).unwrap_or("");
        if !device_ok(dev) || !key_ok(k) || !(0..=1 << 31).contains(&pn) || !(0..=1 << 31).contains(&i) || !b64ish(ec, 512) {
            return Err(bad("e2ee.e: {k, p, i, c, x?} expected"));
        }
        let mut o = json!({"k": k, "p": pn, "i": i, "c": ec});
        if let Some(h) = x.get("x").filter(|h| !h.is_null()) {
            let ik = h.get("ik").and_then(Value::as_str).unwrap_or("");
            let ek = h.get("ek").and_then(Value::as_str).unwrap_or("");
            let spk = h.get("s").and_then(Value::as_i64).unwrap_or(-1);
            if !key_ok(ik) || !key_ok(ek) || !(0..=1 << 31).contains(&spk) {
                return Err(bad("e2ee.e.x: {ik, ek, s, o?} expected"));
            }
            let mut xo = json!({"ik": ik, "ek": ek, "s": spk});
            if let Some(otk) = h.get("o").and_then(Value::as_i64) {
                xo["o"] = json!(otk);
            }
            o["x"] = xo;
        }
        out.insert(dev.clone(), o);
    }
    Ok(json!({"v": 2, "d": d, "n": n, "c": c, "e": out}))
}

/// A version-2 payload may only name the sender's and the recipient's devices, and must
/// come from one of the sender's.
pub(crate) fn check_devices(c: &Connection, from: i64, to: i64, payload: &Value) -> Result<(), ApiError> {
    if payload.get("v").and_then(Value::as_i64) != Some(2) {
        return Ok(());
    }
    let owner = |d: &str| -> rusqlite::Result<Option<i64>> {
        c.query_row("SELECT user_id FROM e2ee_devices WHERE id = ?1", [d], |r| r.get(0)).optional()
    };
    if owner(payload["d"].as_str().unwrap_or(""))? != Some(from) {
        return Err(bad("e2ee.d: not one of your devices"));
    }
    for dev in payload["e"].as_object().map(|m| m.keys().cloned().collect::<Vec<_>>()).unwrap_or_default() {
        match owner(&dev)? {
            Some(u) if u == from || u == to => {}
            _ => return Err(bad(format!("e2ee.e: unknown device {dev}"))),
        }
    }
    Ok(())
}

/// Edits an encrypted message: new ciphertext replaces the old.
pub(crate) fn edit(app: &App, conn: &Conn, id: i64, e: &Value) -> R {
    let me = conn.me()?.clone();
    let now = now_ms();
    let c = app.db.lock().unwrap();
    let m = db::message_by_id(&c, id)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_message")))?;
    if m.from_id != me.id || m.deleted {
        return Err(ApiError::new(code::FORBIDDEN, tx!("error.edit_own_only")));
    }
    let mut extra = m.extra.clone().unwrap_or_else(|| json!({}));
    // An encrypted channel's message (4.2, §39): new ciphertext under the sender key.
    if extra.get("e2ee_ch").is_some() || e.get("v").and_then(Value::as_i64) == Some(3) {
        let info = super::e2ee_ch::of(&c, m.conv)?.ok_or_else(|| bad(tx!("error.e2ee_channel_not")))?;
        if extra.get("e2ee_ch").is_none() {
            return Err(bad(tx!("error.not_encrypted")));
        }
        // Only while still a member (as `msg.edit` without `e2ee`).
        if !super::can_see(&c, &me, m.conv)? {
            return Err(ApiError::new(code::NOT_MEMBER, tx!("error.not_in_conversation")));
        }
        let payload = super::e2ee_ch::check_payload(e, &info)?;
        super::e2ee_ch::check_device(&c, me.id, payload["d"].as_str().unwrap_or(""))?;
        extra["e2ee_ch"] = payload;
        db::edit_message_extra(&c, id, &extra, now)?;
        let text = crate::i18n::message_text(Some(&extra)).unwrap_or_default();
        broadcast_conv(app, &c, m.conv, None, |t| event("message.edited", json!({"id": id, "target": t, "text": text, "edited": now, "extra": extra})))?;
        return Ok(json!({}));
    }
    let payload = check_payload(e)?;
    if extra.get("e2ee").is_none() {
        return Err(bad(tx!("error.not_encrypted")));
    }
    if let Conv::Dm(_) = m.conv {
        let other = participants(&c, m.conv)?.into_iter().find(|u| *u != me.id).unwrap_or(me.id);
        check_devices(&c, me.id, other, &payload)?;
    }
    extra["e2ee"] = payload;
    db::edit_message_extra(&c, id, &extra, now)?;
    broadcast_conv(app, &c, m.conv, None, |t| event("message.edited", json!({"id": id, "target": t, "text": "", "edited": now, "extra": extra})))?;
    Ok(json!({}))
}

/// Whether a user still has a session running an app from before per-device keys.
fn legacy(c: &Connection, user: i64) -> rusqlite::Result<bool> {
    let since = now_ms() - LEGACY_DAYS * 86_400_000;
    c.query_row("SELECT EXISTS(SELECT 1 FROM sessions WHERE user_id = ?1 AND e2ee_v = 1 AND last_seen >= ?2)", rusqlite::params![user, since], |r| r.get(0))
}

fn device_json(r: &rusqlite::Row) -> rusqlite::Result<Value> {
    Ok(json!({
        "id": r.get::<_, String>(0)?,
        "ik": r.get::<_, String>(1)?,
        "sk": r.get::<_, String>(2)?,
        "cert": r.get::<_, String>(3)?,
        "spk": {"id": r.get::<_, i64>(4)?, "pub": r.get::<_, String>(5)?, "sig": r.get::<_, String>(6)?},
        "updated": r.get::<_, i64>(7)?,
    }))
}

/// `{sign, ksig, legacy, devices}` of one user, as `e2ee.devices` and `e2ee.channel` give it.
pub(crate) fn user_devices(c: &Connection, user: i64) -> Result<Value, ApiError> {
    let (sign, ksig): (Option<String>, Option<String>) =
        c.query_row("SELECT e2ee_sign, e2ee_ksig FROM users WHERE id = ?1", [user], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let mut st = c.prepare_cached("SELECT id, ik, sk, cert, spk_id, spk, spk_sig, updated FROM e2ee_devices WHERE user_id = ?1 ORDER BY created")?;
    let devices = st.query_map([user], device_json)?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!({"sign": sign, "ksig": ksig, "legacy": legacy(c, user)?, "devices": devices}))
}

fn otk_count(c: &Connection, device: &str) -> rusqlite::Result<i64> {
    c.query_row("SELECT COUNT(*) FROM e2ee_otks WHERE device = ?1", [device], |r| r.get(0))
}

/// `e2ee.setup` {key, backup, sign?, ksig?, replace?, password?}: publish my key and its
/// locked copy, and (1.6) the account's signing key that vouches for each device, and
/// (4.1) its signature over the key. Replacing an existing key makes earlier encrypted
/// messages unreadable, so it must be asked for; it also drops every device, whose
/// certificates the old signing key made. Since 4.1 a replacement also needs the account
/// password: a stolen session alone must not put someone else's keys on the account.
pub(super) async fn setup(app: &App, conn: &Conn, p: &Value) -> R {
    if let Some(v) = setup_now(app, conn, p, false)? {
        return Ok(v);
    }
    let me = conn.me()?.clone();
    account::require_password(app, me.id, p).await?;
    setup_now(app, conn, p, true)?.ok_or_else(|| ApiError::new(code::INTERNAL, tx!("error.internal")))
}

/// None: the key would change and the password has not been checked yet.
fn setup_now(app: &App, conn: &Conn, p: &Value, password_checked: bool) -> Result<Option<Value>, ApiError> {
    let me = conn.me()?.clone();
    let key = s(p, "key")?;
    let backup = s(p, "backup")?;
    let sign = os(p, "sign");
    let ksig = os(p, "ksig");
    if !key_ok(key) || sign.is_some_and(|k| !key_ok(k)) || ksig.is_some_and(|k| !sig_ok(k)) {
        return Err(bad("key, sign: 32 bytes, base64; ksig: 64 bytes, base64"));
    }
    if backup.len() > 4096 || serde_json::from_str::<Value>(backup).map(|v| !v.is_object()).unwrap_or(true) {
        return Err(bad("backup: a JSON object, at most 4 KiB"));
    }
    let replace = p.get("replace").and_then(Value::as_bool).unwrap_or(false);
    let c = app.db.lock().unwrap();
    let (old, old_sign, old_ksig): (Option<String>, Option<String>, Option<String>) =
        c.query_row("SELECT e2ee_key, e2ee_sign, e2ee_ksig FROM users WHERE id = ?1", [me.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    let key_changes = old.as_deref().is_some_and(|o| o != key);
    let sign_changes = sign.is_some() && old_sign.is_some() && old_sign.as_deref() != sign;
    if (key_changes || sign_changes) && !replace {
        return Err(ApiError::new(code::CONFLICT, tx!("error.e2ee_key_exists")));
    }
    if (key_changes || sign_changes) && !password_checked {
        return Ok(None);
    }
    let new_sign = if key_changes { sign.map(str::to_string) } else { sign.map(str::to_string).or(old_sign.clone()) };
    if let Some(k) = ksig {
        if !new_sign.as_deref().is_some_and(|sg| key_sig_ok(key, sg, k)) {
            return Err(bad("ksig: not the signing key's signature over key"));
        }
    }
    // A signature over another key, or by another signing key, goes.
    let new_ksig = match ksig {
        Some(k) => Some(k.to_string()),
        None if old.as_deref() == Some(key) && old_sign == new_sign => old_ksig.clone(),
        None => None,
    };
    c.execute(
        "UPDATE users SET e2ee_key = ?2, e2ee_backup = ?3, e2ee_sign = ?4, e2ee_ksig = ?5 WHERE id = ?1",
        rusqlite::params![me.id, key, backup, new_sign, new_ksig],
    )?;
    let dropped = if key_changes || sign_changes { c.execute("DELETE FROM e2ee_devices WHERE user_id = ?1", [me.id])? } else { 0 };
    drop(c);
    if old.as_deref() != Some(key) || old_sign != new_sign || old_ksig != new_ksig {
        app.hub.send_all(&event("e2ee.key", json!({"user": me.username, "key": key, "sign": new_sign, "ksig": new_ksig})));
    }
    if dropped > 0 {
        app.hub.send_all(&event("e2ee.devices", json!({"user": me.username})));
    }
    Ok(Some(json!({})))
}

pub(super) fn handle(app: &App, conn: &Conn, m: &str, p: &Value) -> R {
    let me = conn.me()?.clone();
    match m {
        // My key and its locked copy, for a new device. `v: 2` says this app keeps
        // per-device keys; without it the session counts as an older app (see `legacy`).
        "e2ee.backup" => {
            let v2 = p.get("v").and_then(Value::as_i64) == Some(2);
            let c = app.db.lock().unwrap();
            if let Some(sid) = conn.session {
                c.execute("UPDATE sessions SET e2ee_v = ?2 WHERE id = ?1", rusqlite::params![sid, if v2 { 2 } else { 1 }])?;
            }
            let (key, backup, sign, ksig): (Option<String>, Option<String>, Option<String>, Option<String>) = c.query_row(
                "SELECT e2ee_key, e2ee_backup, e2ee_sign, e2ee_ksig FROM users WHERE id = ?1",
                [me.id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )?;
            let backup = backup.and_then(|b| serde_json::from_str::<Value>(&b).ok());
            let mut out = json!({"key": key, "backup": backup});
            if v2 {
                out["sign"] = json!(sign);
                out["ksig"] = json!(ksig);
                out["legacy"] = json!(legacy(&c, me.id)?);
                let mine: Option<String> = match conn.session {
                    Some(sid) => c.query_row("SELECT id FROM e2ee_devices WHERE session_id = ?1", [sid], |r| r.get(0)).optional()?,
                    None => None,
                };
                if let Some(d) = mine {
                    out["otks"] = json!(otk_count(&c, &d)?);
                    out["device"] = json!(d);
                }
            }
            Ok(out)
        }
        // {users: [name]} -> {keys: {name: key | null}, sign: {name: key | null},
        // ksig: {name: signature | null}}
        "e2ee.keys" => {
            let names: Vec<String> = p.get("users").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).take(100).map(str::to_string).collect()).unwrap_or_default();
            let c = app.db.lock().unwrap();
            let mut keys = serde_json::Map::new();
            let mut signs = serde_json::Map::new();
            let mut ksigs = serde_json::Map::new();
            for n in names {
                let (k, sg, ks): (Option<String>, Option<String>, Option<String>) = c
                    .query_row("SELECT e2ee_key, e2ee_sign, e2ee_ksig FROM users WHERE uname = ?1", [n.to_lowercase()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                    .optional()?
                    .unwrap_or((None, None, None));
                keys.insert(n.clone(), json!(k));
                signs.insert(n.clone(), json!(sg));
                ksigs.insert(n, json!(ks));
            }
            Ok(json!({"keys": keys, "sign": signs, "ksig": ksigs}))
        }
        // {id, ik, sk, cert, spk: {id, pub, sig}, otks?: [{id, pub}]}: this session's
        // device and its public keys (docs/SIFRELEME.md). Publishing again with the same
        // keys updates the signed prekey and adds one-time prekeys.
        "e2ee.device.publish" => {
            let Some(sid) = conn.session else { return Err(ApiError::new(code::FORBIDDEN, tx!("error.session_login_first"))) };
            let id = s(p, "id")?;
            let ik = s(p, "ik")?;
            let sk = s(p, "sk")?;
            let cert = s(p, "cert")?;
            let spk = p.get("spk").cloned().unwrap_or(Value::Null);
            let spk_id = spk.get("id").and_then(Value::as_i64).unwrap_or(-1);
            let spk_pub = spk.get("pub").and_then(Value::as_str).unwrap_or("");
            let spk_sig = spk.get("sig").and_then(Value::as_str).unwrap_or("");
            if !device_ok(id) || !key_ok(ik) || !key_ok(sk) || !sig_ok(cert) || !(0..=1 << 31).contains(&spk_id) || !key_ok(spk_pub) || !sig_ok(spk_sig) {
                return Err(bad("device: {id, ik, sk, cert, spk: {id, pub, sig}} expected"));
            }
            let mut otks = Vec::new();
            for o in p.get("otks").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default() {
                let oid = o.get("id").and_then(Value::as_i64).unwrap_or(-1);
                let pk = o.get("pub").and_then(Value::as_str).unwrap_or("");
                if !(0..=1 << 31).contains(&oid) || !key_ok(pk) {
                    return Err(bad("otks: [{id, pub}] expected"));
                }
                otks.push((oid, pk.to_string()));
            }
            if otks.len() as i64 > MAX_OTKS {
                return Err(bad("otks: at most 100"));
            }
            let now = now_ms();
            let mut c = app.db.lock().unwrap();
            let sign: Option<String> = c.query_row("SELECT e2ee_sign FROM users WHERE id = ?1", [me.id], |r| r.get(0))?;
            if sign.is_none() {
                return Err(bad(tx!("error.e2ee_sign_first")));
            }
            let tx = c.transaction()?;
            let existing: Option<(i64, String, String)> =
                tx.query_row("SELECT user_id, ik, sk FROM e2ee_devices WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?;
            let mut changed = false;
            match existing {
                Some((u, _, _)) if u != me.id => return Err(ApiError::new(code::CONFLICT, tx!("error.device_id_taken"))),
                Some((_, eik, esk)) if eik == ik && esk == sk => {
                    tx.execute(
                        "UPDATE e2ee_devices SET session_id = ?2, cert = ?3, spk_id = ?4, spk = ?5, spk_sig = ?6, updated = ?7 WHERE id = ?1",
                        rusqlite::params![id, sid, cert, spk_id, spk_pub, spk_sig, now],
                    )?;
                }
                Some(_) => return Err(ApiError::new(code::CONFLICT, tx!("error.device_keeps_keys"))),
                None => {
                    // One device per session: a reinstalled app replaces its old device.
                    tx.execute("DELETE FROM e2ee_devices WHERE session_id = ?1", [sid])?;
                    tx.execute(
                        "INSERT INTO e2ee_devices (id, user_id, session_id, ik, sk, cert, spk_id, spk, spk_sig, created, updated)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
                        rusqlite::params![id, me.id, sid, ik, sk, cert, spk_id, spk_pub, spk_sig, now],
                    )?;
                    // At most MAX_DEVICES: the one used longest ago goes.
                    tx.execute(
                        "DELETE FROM e2ee_devices WHERE user_id = ?1 AND id NOT IN
                         (SELECT id FROM e2ee_devices WHERE user_id = ?1 ORDER BY updated DESC LIMIT ?2)",
                        rusqlite::params![me.id, MAX_DEVICES],
                    )?;
                    changed = true;
                }
            }
            for (oid, pk) in &otks {
                tx.execute("INSERT OR IGNORE INTO e2ee_otks (device, id, pub) VALUES (?1, ?2, ?3)", rusqlite::params![id, oid, pk])?;
            }
            let n = otk_count(&tx, id)?;
            if n > MAX_OTKS {
                tx.execute(
                    "DELETE FROM e2ee_otks WHERE device = ?1 AND id NOT IN (SELECT id FROM e2ee_otks WHERE device = ?1 ORDER BY id DESC LIMIT ?2)",
                    rusqlite::params![id, MAX_OTKS],
                )?;
            }
            let n = otk_count(&tx, id)?;
            tx.commit()?;
            drop(c);
            if changed {
                app.hub.send_all(&event("e2ee.devices", json!({"user": me.username})));
            }
            Ok(json!({"otks": n}))
        }
        // {id}: forget one of my devices (signing out of it, a lost phone).
        "e2ee.device.remove" => {
            let id = s(p, "id")?;
            let n = app.db.lock().unwrap().execute("DELETE FROM e2ee_devices WHERE id = ?1 AND user_id = ?2", rusqlite::params![id, me.id])?;
            if n > 0 {
                app.hub.send_all(&event("e2ee.devices", json!({"user": me.username})));
            }
            Ok(json!({}))
        }
        // {users: [name]} -> {users: {name: {sign, ksig, legacy, devices: [...]}}}
        "e2ee.devices" => {
            let names: Vec<String> = p.get("users").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).take(20).map(str::to_string).collect()).unwrap_or_default();
            let c = app.db.lock().unwrap();
            let mut out = serde_json::Map::new();
            for n in names {
                let Some(u) = db::user_by_name(&c, &n)? else {
                    out.insert(n, Value::Null);
                    continue;
                };
                out.insert(n, user_devices(&c, u.id)?);
            }
            Ok(json!({"users": out}))
        }
        // {devices: [id]} -> {otks: {id: {id, pub} | null}}: hands out one one-time prekey
        // per device, each only once. Owners hear when theirs run low.
        "e2ee.claim" => {
            let ids: Vec<String> = p.get("devices").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).take(MAX_ENVELOPES).map(str::to_string).collect()).unwrap_or_default();
            let mut low = Vec::new();
            let mut out = serde_json::Map::new();
            {
                let mut c = app.db.lock().unwrap();
                let tx = c.transaction()?;
                for d in ids {
                    let got: Option<(i64, String)> =
                        tx.query_row("SELECT id, pub FROM e2ee_otks WHERE device = ?1 ORDER BY id LIMIT 1", [&d], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
                    match got {
                        Some((oid, pk)) => {
                            tx.execute("DELETE FROM e2ee_otks WHERE device = ?1 AND id = ?2", rusqlite::params![d, oid])?;
                            if otk_count(&tx, &d)? < OTKS_LOW {
                                if let Some(owner) = tx.query_row("SELECT user_id FROM e2ee_devices WHERE id = ?1", [&d], |r| r.get::<_, i64>(0)).optional()? {
                                    low.push((owner, d.clone()));
                                }
                            }
                            out.insert(d, json!({"id": oid, "pub": pk}));
                        }
                        None => {
                            out.insert(d, Value::Null);
                        }
                    }
                }
                tx.commit()?;
            }
            for (owner, d) in low {
                app.hub.send_user(owner, &event("e2ee.otks", json!({"device": d})), None);
            }
            Ok(json!({"otks": out}))
        }
        // {id, data}: one chunk of my encrypted history backup (the server cannot open it).
        "e2ee.history.put" => {
            let id = s(p, "id")?;
            let data = s(p, "data")?;
            if !device_ok(id) || !b64ish(data, HISTORY_CHUNK) {
                return Err(bad("history: {id, data} with data at most 48000 base64 characters"));
            }
            // A chunk of disappearing messages (karar 0048 §G) names when the last of them
            // expires; the server deletes the chunk then.
            let expires = p.get("expires").and_then(Value::as_i64).filter(|t| *t > 0);
            let c = app.db.lock().unwrap();
            c.execute(
                "INSERT OR REPLACE INTO e2ee_history (user_id, id, data, size, created, expires) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                rusqlite::params![me.id, id, data, data.len() as i64, now_ms(), expires],
            )?;
            // Bounded: the oldest chunks go first.
            c.execute(
                "DELETE FROM e2ee_history WHERE user_id = ?1 AND id NOT IN
                 (SELECT id FROM e2ee_history WHERE user_id = ?1 ORDER BY created DESC, id DESC LIMIT ?2)",
                rusqlite::params![me.id, HISTORY_CHUNKS],
            )?;
            loop {
                let total: i64 = c.query_row("SELECT COALESCE(SUM(size), 0) FROM e2ee_history WHERE user_id = ?1", [me.id], |r| r.get(0))?;
                if total <= HISTORY_BYTES {
                    break;
                }
                c.execute(
                    "DELETE FROM e2ee_history WHERE user_id = ?1 AND id = (SELECT id FROM e2ee_history WHERE user_id = ?1 ORDER BY created, id LIMIT 1)",
                    [me.id],
                )?;
            }
            Ok(json!({}))
        }
        // -> {chunks: [{id, size, created}]}, oldest first.
        "e2ee.history.list" => {
            let c = app.db.lock().unwrap();
            let mut st = c.prepare("SELECT id, size, created FROM e2ee_history WHERE user_id = ?1 ORDER BY created, id")?;
            let chunks = st
                .query_map([me.id], |r| Ok(json!({"id": r.get::<_, String>(0)?, "size": r.get::<_, i64>(1)?, "created": r.get::<_, i64>(2)?})))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(json!({"chunks": chunks}))
        }
        // {ids: [id]} (at most 40) -> {chunks: [{id, data}]}
        "e2ee.history.get" => {
            let ids: Vec<String> = p.get("ids").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).take(40).map(str::to_string).collect()).unwrap_or_default();
            let c = app.db.lock().unwrap();
            let mut chunks = Vec::new();
            for id in ids {
                if let Some(data) = c.query_row("SELECT data FROM e2ee_history WHERE user_id = ?1 AND id = ?2", rusqlite::params![me.id, id], |r| r.get::<_, String>(0)).optional()? {
                    chunks.push(json!({"id": id, "data": data}));
                }
            }
            Ok(json!({"chunks": chunks}))
        }
        "e2ee.history.clear" => {
            app.db.lock().unwrap().execute("DELETE FROM e2ee_history WHERE user_id = ?1", [me.id])?;
            Ok(json!({}))
        }
        _ => Err(bad(tx!("error.unknown_method", method = m))),
    }
}
