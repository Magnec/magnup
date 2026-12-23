//! Yakındakiler (karar 0051 §A): the server side of messaging without internet.
//!
//! - `nearby.cert {key, e2ee?}`: the server vouches for this device's nearby key (an
//!   Ed25519 public key): a certificate signed with the server's own key, valid 30 days.
//!   When `e2ee` names one of the caller's end-to-end encryption devices, the key must be
//!   that device's signing key (the app reuses it; see docs/YAKINDAKILER.md).
//! - `nearby.roster`: the members (id, name, end-to-end key) the app keeps for offline use.
//! - `nearby.upload {items}`: items that travelled between phones; any member may hand in
//!   anyone's items. Each is checked (server signature on the certificate, device
//!   signature, lifetime) and stored once by id: room messages go to the `#yakındakiler`
//!   channel, private messages (always end-to-end encrypted) to the private chat,
//!   Güvendeyim answers to the poll (see api_safety.rs) and as a line in the channel.
//!
//! Work per call is bounded: at most 100 items, each at most 4 KiB, 30 calls a minute per
//! person; the database lock is taken per item.
//!
//! Handing items in is not a way around the server's spam rules: the author (not the one
//! who hands in) must pass the verification level (`verification`), must not be muted in
//! `#yakındakiler` (`muted`) and is held to the channel's slow mode by the time the items
//! were written (`slow`) and to a limit per author ([`AUTHOR_LIMITS`], `limit`).

use super::*;
use magnup_proto::nearby::{self as nb, Cert, Item};
use std::collections::HashMap;
use std::sync::Mutex;

/// The channel where room messages and Güvendeyim answers from Yakındakiler land.
pub const CHANNEL: &str = "#yakındakiler";
const MAX_ITEMS: usize = 100;
/// Handed-in ids are remembered this long (longer than an item may travel).
const KEEP_MS: i64 = 8 * 86_400_000;
const CALLS_PER_MINUTE: u32 = 30;
/// Items one author may have written within five minutes either side of an item (by `ts`),
/// per kind: room
/// messages, private messages, Güvendeyim lines. Over it: `limit` (a Güvendeyim answer still
/// counts in the poll; only its line in the channel is left out).
pub const AUTHOR_LIMITS: [(&str, i64); 3] = [("room", 30), ("dm", 60), ("safe", 10)];
const AUTHOR_HALF_WINDOW_MS: i64 = 300_000;

static CALLS: Mutex<Option<HashMap<i64, (Instant, u32)>>> = Mutex::new(None);

fn allow_call(user: i64) -> bool {
    let mut g = CALLS.lock().unwrap_or_else(|e| e.into_inner());
    let map = g.get_or_insert_with(HashMap::new);
    let now = Instant::now();
    if map.len() > 10_000 {
        map.retain(|_, (t, _)| now.duration_since(*t).as_secs() < 60);
    }
    let e = map.entry(user).or_insert((now, 0));
    if now.duration_since(e.0).as_secs() >= 60 {
        *e = (now, 0);
    }
    e.1 += 1;
    e.1 <= CALLS_PER_MINUTE
}

/// The server's nearby key seed, made on first use.
pub fn server_seed(c: &Connection) -> Result<Vec<u8>, ApiError> {
    if let Some(s) = c.query_row("SELECT seed FROM nearby_server WHERE id = 1", [], |r| r.get::<_, Vec<u8>>(0)).optional()? {
        return Ok(s);
    }
    let seed = nb::random::<32>().to_vec();
    c.execute("INSERT OR IGNORE INTO nearby_server (id, seed, created) VALUES (1, ?1, ?2)", rusqlite::params![seed, now_ms()])?;
    Ok(c.query_row("SELECT seed FROM nearby_server WHERE id = 1", [], |r| r.get(0))?)
}

/// The server id: the public half of its nearby key.
pub fn server_id(c: &Connection) -> Result<String, ApiError> {
    nb::public_of(&server_seed(c)?).ok_or_else(|| ApiError::new(code::INTERNAL, "nearby key"))
}

pub(super) fn handle(app: &Arc<App>, conn: &Conn, m: &str, p: &Value) -> R {
    match m {
        "nearby.cert" => cert(app, conn, p),
        "nearby.roster" => roster(app, conn),
        "nearby.upload" => upload(app, conn, p),
        _ => Err(bad(tx!("error.unknown_method", method = m))),
    }
}

fn cert(app: &App, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let key = s(p, "key")?;
    if nb::unb64(key).is_none_or(|k| k.len() != 32) {
        return Err(bad("key: an Ed25519 public key, base64url"));
    }
    let c = app.db.lock().unwrap();
    let user = db::user_by_id(&c, me.id)?.ok_or_else(|| ApiError::new(code::UNAUTHORIZED, tx!("error.login_first")))?;
    if user.kind != "user" {
        return Err(ApiError::new(code::FORBIDDEN, tx!("nearby.err.people_only")));
    }
    // Items of unverified or suspended people are refused at hand-in anyway; no
    // certificate that would let them travel between phones meanwhile.
    if !user.verified {
        return Err(ApiError::new(code::UNVERIFIED, tx!("error.verify_email_first")));
    }
    if db::active_suspension(&c, me.id, now_ms())?.is_some() {
        return Err(ApiError::new(code::SUSPENDED, tx!("error.suspended")));
    }
    let e2ee = os(p, "e2ee").filter(|d| !d.is_empty());
    if let Some(dev) = e2ee {
        // The device's end-to-end signing key, as the account published it.
        let sk: Option<String> = c.query_row("SELECT sk FROM e2ee_devices WHERE id = ?1 AND user_id = ?2", rusqlite::params![dev, me.id], |r| r.get(0)).optional()?;
        let same = sk.as_deref().and_then(|s| base64::Engine::decode(&base64::engine::general_purpose::STANDARD, s).ok()) == nb::unb64(key);
        if !same {
            return Err(bad("e2ee: the key is not this device's signing key"));
        }
    }
    // Recorded with this login session: revoking it (or a password reset, suspension or
    // deletion) ends the certificate too; a hand-in accepts only recorded certificates.
    let Some(session) = conn.session else { return Err(ApiError::new(code::UNAUTHORIZED, tx!("error.login_first"))) };
    let seed = server_seed(&c)?;
    let exp = now_ms() + nb::CERT_DAYS * 86_400_000;
    let cert = Cert::issue(&seed, me.id, &user.username, key, e2ee, exp).ok_or_else(|| ApiError::new(code::INTERNAL, "nearby key"))?;
    c.execute(
        "INSERT INTO nearby_certs (key, user_id, session_id, exp) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(key, user_id) DO UPDATE SET session_id = excluded.session_id, exp = MAX(exp, excluded.exp)",
        rusqlite::params![key, me.id, session, exp],
    )?;
    c.execute("DELETE FROM nearby_certs WHERE user_id = ?1 AND exp < ?2", rusqlite::params![me.id, now_ms()])?;
    Ok(json!({"cert": cert, "srv": cert.srv, "name": app.settings().name}))
}

/// Is this certificate one the server still stands behind? Recorded ones end with their
/// session; ones from before records were kept count until they expire, if the account
/// still has the name they were made for (a deleted account's id can be given again).
fn cert_on_record(c: &Connection, cert: &Cert) -> Result<bool, ApiError> {
    let recorded: bool = c.query_row(
        "SELECT EXISTS(SELECT 1 FROM nearby_certs WHERE key = ?1 AND user_id = ?2)",
        rusqlite::params![cert.key, cert.uid],
        |r| r.get(0),
    )?;
    if recorded {
        return Ok(true);
    }
    let since: Option<i64> = c.query_row("SELECT ts FROM nearby_certs_since WHERE id = 1", [], |r| r.get(0)).optional()?;
    let issued = cert.exp - nb::CERT_DAYS * 86_400_000;
    if since.is_none_or(|t| issued >= t) {
        return Ok(false);
    }
    Ok(db::user_by_id(c, cert.uid)?.is_some_and(|u| u.username == cert.name))
}

fn roster(app: &App, conn: &Conn) -> R {
    conn.me()?;
    let c = app.db.lock().unwrap();
    let srv = server_id(&c)?;
    let mut st = c.prepare(
        "SELECT id, username, display_name, e2ee_key, e2ee_sign, e2ee_ksig FROM users
         WHERE verified = 1 AND kind = 'user' AND suspended_at IS NULL ORDER BY lower(username) LIMIT 20000",
    )?;
    let members: Vec<Value> = st
        .query_map([], |r| {
            let key: Option<String> = r.get(3)?;
            // The account signing key and its signature over `key` (4.1): apps check the key.
            let (sign, ksig): (Option<String>, Option<String>) = (r.get(4)?, r.get(5)?);
            Ok(json!({"id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "display": r.get::<_, String>(2)?, "key": key, "sign": sign, "ksig": ksig}))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(json!({"srv": srv, "members": members}))
}

fn upload(app: &Arc<App>, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    if !allow_call(me.id) {
        return Err(ApiError::new(code::RATE_LIMITED, tx!("nearby.err.uploads")));
    }
    let list = p.get("items").and_then(Value::as_array).ok_or_else(|| bad(tx!("nearby.err.items_required")))?;
    if list.len() > MAX_ITEMS {
        return Err(ApiError::new(code::TOO_LARGE, tx!("nearby.err.items_max", max = MAX_ITEMS)));
    }
    let srv = server_id(&app.db.lock().unwrap())?;
    let now = now_ms();
    {
        // Forget old ids, a slice at a time.
        let c = app.db.lock().unwrap();
        c.execute("DELETE FROM nearby_items WHERE id IN (SELECT id FROM nearby_items WHERE received < ?1 LIMIT 200)", [now - KEEP_MS])?;
    }
    let mut results = Vec::with_capacity(list.len());
    for raw in list {
        let id = raw.get("id").and_then(Value::as_str).unwrap_or("").to_string();
        let status = match serde_json::from_value::<Item>(raw.clone()) {
            Err(_) => "format".to_string(),
            Ok(item) => match take(app, &srv, &item, me.id, now) {
                Ok(s) => s.to_string(),
                Err(e) => {
                    tracing::warn!("yakındakiler öğesi kaydedilemedi: {}", e.msg);
                    "error".into()
                }
            },
        };
        results.push(json!({"id": id, "status": status}));
    }
    Ok(json!({"results": results}))
}

/// Checks and stores one item. Ok("ok" | "dup" | reason).
fn take(app: &App, srv: &str, item: &Item, uploader: i64, now: i64) -> Result<&'static str, ApiError> {
    if item.srv() != srv {
        return Ok("server");
    }
    // The server is the last stop: an item that expired on the way still counts when it
    // was valid when made; only its signature and age (72 h + a day) matter here.
    match item.check(now) {
        Ok(()) => {}
        Err(nb::Reject::Expired) => {}
        Err(e) => return Ok(e.as_str()),
    }
    if item.ts < now - nb::MAX_TTL_S * 1000 - 86_400_000 {
        return Ok("expired");
    }
    if item.ts > now + nb::CLOCK_SKEW_MS {
        return Ok("future");
    }
    let body: Value = serde_json::from_str(&item.body).unwrap_or(Value::Null);
    let c = app.db.lock().unwrap();
    if c.query_row("SELECT 1 FROM nearby_items WHERE id = ?1", [&item.id], |_| Ok(())).optional()?.is_some() {
        return Ok("dup");
    }
    let from = item.cert.uid;
    let ok_user: bool = c
        .query_row(
            "SELECT 1 FROM users WHERE id = ?1 AND kind = 'user' AND verified = 1
             AND (suspended_at IS NULL OR (suspended_until IS NOT NULL AND suspended_until < ?2))",
            rusqlite::params![from, now],
            |_| Ok(()),
        )
        .optional()?
        .is_some();
    if !ok_user {
        return Ok("user");
    }
    if !cert_on_record(&c, &item.cert)? {
        return Ok("cert");
    }
    // The same rules as a message sent online (karar 0039, 3.1 review): verification level,
    // then a limit per author by the time the items were written.
    if item.kind != "safe" && moderation::check_verification(app, &c, from).is_err() {
        return Ok("verification");
    }
    let limit = AUTHOR_LIMITS.iter().find(|(k, _)| *k == item.kind).map(|(_, n)| *n).unwrap_or(0);
    let written: i64 = c.query_row(
        "SELECT COUNT(*) FROM nearby_items INDEXED BY nearby_items_from WHERE from_id = ?1 AND kind = ?2 AND created > ?3 AND created < ?4",
        rusqlite::params![from, item.kind, item.ts - AUTHOR_HALF_WINDOW_MS, item.ts + AUTHOR_HALF_WINDOW_MS],
        |r| r.get(0),
    )?;
    let over = written >= limit;
    if over && item.kind != "safe" {
        return Ok("limit");
    }
    let ts = item.ts.min(now);
    let mark = json!({"id": item.id, "hops": item.hops, "created": item.ts, "received": now});
    let message = match item.kind.as_str() {
        "room" => {
            let text = body.get("t").and_then(Value::as_str).unwrap_or("").trim();
            if text.is_empty() || text.chars().count() > 1000 {
                return Ok("format");
            }
            match room_gate(app, &c, from, item.ts, now)? {
                Gate::Open => {}
                Gate::Banned => return Ok("banned"),
                Gate::Muted => return Ok("muted"),
                Gate::Slow => return Ok("slow"),
            }
            match post_room(app, &c, from, text, json!({"nearby": mark}), ts, uploader)? {
                Some(id) => Some(id),
                None => return Ok("banned"),
            }
        }
        "dm" => {
            let to = item.to.unwrap_or(0);
            let Some(e) = body.get("e2ee") else { return Ok("format") };
            let Ok(payload) = e2ee::check_payload(e) else { return Ok("format") };
            if payload["v"] != 1 {
                return Ok("format");
            }
            // The sender's and recipient's end-to-end keys as the server knows them.
            let key_of = |u: i64| -> rusqlite::Result<Option<String>> {
                c.query_row("SELECT e2ee_key FROM users WHERE id = ?1 AND kind = 'user'", [u], |r| r.get(0)).optional().map(Option::flatten)
            };
            if to == from || key_of(from)?.as_deref() != payload["k"].as_str() || key_of(to)?.as_deref() != payload["r"].as_str() {
                return Ok("keys");
            }
            if check_block(&c, from, to).is_err() {
                return Ok("blocked");
            }
            Some(post_dm(app, &c, from, to, json!({"e2ee": payload, "nearby": mark}), ts)?)
        }
        "safe" => {
            let status = body.get("s").and_then(Value::as_str).unwrap_or("");
            if !matches!(status, "ok" | "help") {
                return Ok("format");
            }
            let note: String = body.get("note").and_then(Value::as_str).unwrap_or("").trim().chars().take(super::safety::NOTE_MAX).collect();
            let loc = super::safety::location(body.get("loc"));
            let poll = super::safety::poll_for(&c, body.get("poll").and_then(Value::as_i64), item.ts)?;
            if let Some(pid) = poll {
                super::safety::record(app, &c, pid, from, status, &note, loc, ts, "nearby", item.hops)?;
            }
            let text = format!("{}{}", if status == "ok" { tx!("safety.status_ok") } else { tx!("safety.status_help") }, if note.is_empty() { String::new() } else { format!(": {note}") });
            let safe = json!({"status": status, "poll": poll});
            // Someone banned or muted in the channel, or over the limit, still counts in the
            // poll; only the line is left out.
            if over || room_gate(app, &c, from, item.ts, now)? != Gate::Open {
                None
            } else {
                post_room(app, &c, from, &text, json!({"nearby": mark, "safe": safe}), ts, uploader)?
            }
        }
        _ => return Ok("format"),
    };
    c.execute(
        "INSERT INTO nearby_items (id, from_id, kind, created, received, uploader, hops, message_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        rusqlite::params![item.id, from, item.kind, item.ts, now, uploader, item.hops, message],
    )?;
    Ok("ok")
}

/// The `#yakındakiler` channel, made the first time something arrives: only the server
/// writes in it (everyone else may read and react).
fn channel(app: &App, c: &Connection) -> Result<db::ChannelRow, ApiError> {
    if let Some(ch) = db::channel_by_name(c, CHANNEL)? {
        return Ok(ch);
    }
    let now = now_ms();
    let id = db::insert_channel(c, CHANNEL, "text", now)?;
    c.execute("UPDATE channels SET topic = ?2 WHERE id = ?1", rusqlite::params![id, "İnternet yokken Yakındakiler ile yazılan mesajlar ve Güvendeyim yanıtları"])?;
    perms::set_override(c, "channel", id, "role", perms::EVERYONE, 0, perms::SEND | perms::THREADS)?;
    crate::audit::log(c, later::system_account(c)?, "channel.create", Some(CHANNEL), json!({"kind": "text", "nearby": true}))?;
    let _ = app;
    Ok(db::channel_by_id(c, id)?.expect("just inserted"))
}

#[derive(Debug, PartialEq, Eq)]
enum Gate {
    Open,
    Banned,
    Muted,
    Slow,
}

/// May `from` have a line in `#yakındakiler` written at `written`? Ban, mute (now) and the
/// channel's slow mode, measured between the times the messages were written (they may
/// arrive out of order, much later). People who manage the channel or its messages are not
/// slowed down, as online.
fn room_gate(app: &App, c: &Connection, from: i64, written: i64, now: i64) -> Result<Gate, ApiError> {
    let ch = channel(app, c)?;
    if db::is_banned(c, ch.id, from)? {
        return Ok(Gate::Banned);
    }
    if let Some((_, Some(until))) = db::membership(c, ch.id, from)? {
        if until > now {
            return Ok(Gate::Muted);
        }
    }
    if ch.slowmode > 0 && ch_perms(c, &ch, from)? & (perms::MANAGE_CHANNEL | perms::MANAGE_MESSAGES) == 0 {
        let gap = ch.slowmode * 1000;
        let near: Option<i64> = c
            .query_row(
                "SELECT 1 FROM messages INDEXED BY messages_channel_ts WHERE channel_id = ?1 AND ts > ?2 AND ts < ?3 AND from_id = ?4 AND thread IS NULL LIMIT 1",
                rusqlite::params![ch.id, written - gap, written + gap, from],
                |r| r.get(0),
            )
            .optional()?;
        if near.is_some() {
            return Ok(Gate::Slow);
        }
    }
    Ok(Gate::Open)
}

/// None: the author is banned from the channel (nothing is posted).
fn post_room(app: &App, c: &Connection, from: i64, text: &str, extra: Value, ts: i64, uploader: i64) -> Result<Option<i64>, ApiError> {
    let ch = channel(app, c)?;
    if db::is_banned(c, ch.id, from)? {
        return Ok(None);
    }
    for u in [from, uploader] {
        if db::membership(c, ch.id, u)?.is_none() && !db::is_banned(c, ch.id, u)? {
            roles::join_and_tell(app, c, &ch, u)?;
        }
    }
    let conv = Conv::Channel(ch.id);
    let id = db::insert_message_extra(c, conv, from, text, None, None, Some(&extra), ts)?;
    privacy::on_insert(c, conv, id, ts)?;
    let row = db::message_by_id(c, id)?.expect("just inserted");
    let m = message_proto(app, c, &row, 0)?;
    let frame = event("message.new", json!({ "message": m }));
    let users = participants(c, conv)?;
    app.hub.send_users(&store::readers(app, c, conv, users.clone()), &frame, None);
    inbox::on_message(app, c, &row, &users);
    Ok(Some(id))
}

fn post_dm(app: &App, c: &Connection, from: i64, to: i64, extra: Value, ts: i64) -> Result<i64, ApiError> {
    let dm = db::dm_id(c, from, to, true)?.expect("created");
    let conv = Conv::Dm(dm);
    let id = db::insert_message_extra(c, conv, from, "", None, None, Some(&extra), ts)?;
    privacy::on_insert(c, conv, id, ts)?;
    let row = db::message_by_id(c, id)?.expect("just inserted");
    for u in [from, to] {
        let m = message_proto(app, c, &row, u)?;
        app.hub.send_user(u, &event("message.new", json!({ "message": m })), None);
    }
    push::on_message(app, c, &row, &[from, to]);
    inbox::on_message(app, c, &row, &[from, to]);
    Ok(id)
}
