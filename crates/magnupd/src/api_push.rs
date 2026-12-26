//! Phone notifications (karar 0040). A child module of `api`.
//!
//! A phone registers a *wake-up address*: an FCM token (sent through the push.magnup.com
//! gateway, which holds the Firebase key) or a UnifiedPush endpoint (sent to directly).
//! When a private message, a mention or a reply reaches a user with no open connection
//! (and the conversation is not muted in their inbox),
//! the server queues the message for each of their phones and sends a wake-up **without
//! content**. The phone then asks `/api/push/pending` over TLS, with a key only it has,
//! and builds the notification itself. Google and UnifiedPush distributors never see who
//! wrote what.
//!
//! Since 4.2.3 the web app registers a browser's Web Push subscription (`kind: "webpush"`,
//! docs/BILDIRIMLER-4-2-3.md): a browser cannot fetch with the tab closed, so the push
//! itself carries what the notification shows, encrypted for that browser (RFC 8291), and
//! the server signs it with its VAPID key (RFC 8292, `push.vapid`).
//!
//! Since 4.2 (karar 0058) the Windows app registers a WNS channel URI (`kind: "wns"`).
//! Its wake-ups go through the same gateway, which turns them into toasts Windows shows
//! by itself (a closed Windows app cannot fetch): "New message" without content, in the
//! account's language, and incoming-call toasts carrying the call's `mac`.

use super::*;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};

/// At most one wake-up per phone in this window; the queue collects the rest.
const WAKE_GAP_MS: i64 = 10_000;
/// Queued items older than this are dropped (the phone will see them when it opens).
const PENDING_TTL_MS: i64 = 24 * 3_600_000;
const MAX_DEVICES: i64 = 10;

pub fn handle(app: &App, conn: &Conn, m: &str, p: &Value) -> R {
    let me = conn.me()?;
    let c = app.db.lock().unwrap();
    match m {
        "push.register" => {
            let kind = s(p, "kind")?;
            let target = s(p, "target")?.trim();
            if target.is_empty() || target.len() > 4096 {
                return Err(bad(tx!("push.err.target")));
            }
            match kind {
                "fcm" => {}
                // 4.2: the Windows app's channel; only WNS addresses (the gateway checks too).
                "wns" => {
                    if !wns_channel_ok(target) {
                        return Err(bad(tx!("push.err.wns")));
                    }
                }
                // 4.2.3: a browser's subscription; its keys are required (the push carries the
                // notification's text, always encrypted).
                "webpush" => {
                    if !endpoint_ok(target, dev_targets(app)) {
                        return Err(bad(tx!("push.err.https")));
                    }
                    match (os(p, "p256dh"), os(p, "auth")) {
                        (Some(k), Some(a)) if crate::webpush::keys_ok(k, a) => {}
                        _ => return Err(bad(tx!("push.err.keys"))),
                    }
                }
                "unifiedpush" => {
                    if !endpoint_ok(target, dev_targets(app)) {
                        return Err(bad(tx!("push.err.https")));
                    }
                    // Web Push keys, when the phone sends them: then bodies are encrypted.
                    if let (Some(k), Some(a)) = (os(p, "p256dh"), os(p, "auth")) {
                        if !crate::webpush::keys_ok(k, a) {
                            return Err(bad(tx!("push.err.keys")));
                        }
                    }
                }
                _ => return Err(bad(tx!("push.err.kind"))),
            }
            let session = conn.session.ok_or_else(|| bad(tx!("push.err.login")))?;
            let label = os(p, "device").unwrap_or("").chars().take(60).collect::<String>();
            // One address per session: a re-register replaces the old one.
            // Only this user's rows: the same phone address is known to every server the
            // phone uses, so it must not let one account remove another's registration.
            c.execute("DELETE FROM push_devices WHERE session_id = ?1 OR (target = ?2 AND user_id = ?3)", rusqlite::params![session, target, me.id])?;
            let n: i64 = c.query_row_cached("SELECT COUNT(*) FROM push_devices WHERE user_id = ?1", [me.id], |r| r.get(0))?;
            if n >= MAX_DEVICES {
                c.execute(
                    "DELETE FROM push_devices WHERE id = (SELECT id FROM push_devices WHERE user_id = ?1 ORDER BY created LIMIT 1)",
                    [me.id],
                )?;
            }
            // 4.1: the phone's own key for this registration; call pushes carry an HMAC
            // under it, so the phone can tell this server's calls from another server's.
            let call_key = match os(p, "call_key") {
                Some(k) if call_key_ok(k) => Some(k.to_string()),
                Some(_) => return Err(bad(tx!("push.err.keys"))),
                None => None,
            };
            let key = util::new_token();
            let keys = match (os(p, "p256dh"), os(p, "auth")) {
                (Some(k), Some(a)) if kind == "unifiedpush" || kind == "webpush" => Some(json!({"p256dh": k, "auth": a}).to_string()),
                _ => None,
            };
            c.execute(
                "INSERT INTO push_devices (user_id, session_id, kind, target, key_hash, label, created, last_push, keys, call_key) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8, ?9)",
                rusqlite::params![me.id, session, kind, target, util::sha256_hex(&key), label, now_ms(), keys, call_key],
            )?;
            let id = c.last_insert_rowid();
            let mut out = json!({ "device": id, "key": key });
            if call_key.is_some() {
                out["call_mac"] = json!(true);
            }
            // 4.2: can a call ring this phone while the app is closed (PROTOCOL §13)?
            out["call_push"] = json!(call_push_status(app, kind));
            Ok(out)
        }
        // 4.2.3: the key browsers subscribe to (`applicationServerKey`).
        "push.vapid" => {
            let key = crate::webpush::vapid_key(&c).ok_or_else(|| bad(tx!("push.err.keys")))?;
            Ok(json!({ "key": crate::webpush::vapid_public(&key) }))
        }
        // 4.2: the same answer without registering (the app's settings page asks).
        "push.status" => {
            let kind = c
                .query_row_cached("SELECT kind FROM push_devices WHERE session_id = ?1", [conn.session.unwrap_or(-1)], |r| r.get::<_, String>(0))
                .optional()?;
            Ok(json!({
                "registered": kind.is_some(),
                "call_push": kind.as_deref().map(|k| call_push_status(app, k)).unwrap_or("none"),
                "gateway": !app.settings().push_gateway.trim().is_empty(),
            }))
        }
        "push.unregister" => {
            match p.get("device").and_then(Value::as_i64) {
                Some(id) => c.execute("DELETE FROM push_devices WHERE id = ?1 AND user_id = ?2", rusqlite::params![id, me.id])?,
                None => match conn.session {
                    Some(sess) => c.execute("DELETE FROM push_devices WHERE session_id = ?1", [sess])?,
                    None => 0,
                },
            };
            Ok(json!({}))
        }
        _ => Err(bad(tx!("error.unknown_method", method = m))),
    }
}

/// Development and tests only (`[bots] allow_private_hosts`): UnifiedPush targets may be
/// local addresses. A server without a domain (plain http) is not a development server.
fn dev_targets(app: &App) -> bool {
    app.cfg.bots.allow_private_hosts
}

/// UnifiedPush endpoints are https. A plain-http local address is accepted only on a
/// development server ([`dev_targets`]): otherwise anyone could make the server send
/// requests to services on its own machine.
pub(crate) fn endpoint_ok(url: &str, dev: bool) -> bool {
    let Some(rest) = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://").filter(|_| dev)) else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit_once('@').map(|(_, h)| h).unwrap_or(host);
    let name = if host.starts_with('[') { host.split(']').next().unwrap_or("").trim_start_matches('[') } else { host.split(':').next().unwrap_or("") };
    if name.is_empty() {
        return false;
    }
    if dev {
        return url.starts_with("https://") || name == "127.0.0.1" || name == "localhost";
    }
    // No addresses inside the server's own network.
    match name.parse::<std::net::IpAddr>() {
        Ok(ip) => !crate::api::store::private_ip(ip),
        Err(_) => !(name.eq_ignore_ascii_case("localhost") || name.ends_with(".localhost") || name.ends_with(".internal") || name.ends_with(".local")),
    }
}

/// A WNS channel URI (PROTOCOL §13): https, a host name under `notify.windows.com`, no
/// user info or port.
pub(crate) fn wns_channel_ok(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.contains(['@', ':', '[']) || host.len() > 253 {
        return false;
    }
    let h = host.to_ascii_lowercase();
    h.len() > ".notify.windows.com".len() && h.ends_with(".notify.windows.com") && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
}

/// Does `text` call out to `username`? @name, or @herkes/@everyone/@here when allowed.
fn mentions(text: &str, username: &str, all_allowed: bool) -> bool {
    let lower = text.to_lowercase();
    let name = format!("@{}", username.to_lowercase());
    let hit = |needle: &str| {
        lower.match_indices(needle).any(|(i, _)| {
            let mut rest = lower[i + needle.len()..].chars();
            match rest.next() {
                None => true,
                Some(c) if c.is_alphanumeric() || c == '_' || c == '-' => false,
                // A dot can be part of a name ("@ece.k") or end the sentence ("@ece.").
                Some('.') => !rest.next().is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '-'),
                Some(_) => true,
            }
        })
    };
    hit(&name) || (all_allowed && (hit("@herkes") || hit("@everyone") || hit("@here")))
}

/// Called after a new message reached `users`: queues it and wakes the phones of anyone
/// it concerns who is not connected right now.
pub fn on_message(app: &App, c: &Connection, row: &db::MessageRow, users: &[i64]) {
    if row.deleted {
        return;
    }
    let mut wake: Vec<(i64, String, String, Option<String>)> = Vec::new();
    let mut web: Vec<(i64, String, Option<String>, Value)> = Vec::new();
    let reply_author = row.reply_to.and_then(|r| db::message_by_id(c, r).ok().flatten()).map(|m| m.from_id);
    let all_allowed = match row.conv {
        Conv::Channel(ch) => ch_perms_id(c, ch, row.from_id).map(|p| p & perms::MENTION_ALL != 0).unwrap_or(false),
        Conv::Dm(_) => false,
    };
    let now = now_ms();
    // Without an "@" only a reply can concern someone in a channel: no lookup per member.
    let has_at = row.text.contains('@');
    // @herkes / @everyone / @here concerns every member: no name lookup either.
    let everyone = has_at && all_allowed && inbox::called(&row.text).1;
    for &u in users {
        if u == row.from_id || app.hub.is_online(u) {
            continue;
        }
        let concerns = match row.conv {
            Conv::Dm(_) => true,
            Conv::Channel(_) => {
                reply_author == Some(u)
                    || everyone
                    || (has_at && db::user_by_id(c, u).ok().flatten().is_some_and(|me| mentions(&row.text, &me.username, all_allowed)))
            }
        };
        // Muted in the inbox (karar 0052 §A): no phone notification either.
        if !concerns || db::has_blocked(c, u, row.from_id).unwrap_or(false) || inbox::is_muted(c, u, row.conv) {
            continue;
        }
        let Ok(mut st) = c.prepare_cached("SELECT id, kind, target, last_push, keys FROM push_devices WHERE user_id = ?1") else { continue };
        let devices: Vec<(i64, String, String, i64, Option<String>)> = st
            .query_map([u], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
            .map(|rows| rows.filter_map(Result::ok).collect())
            .unwrap_or_default();
        for (id, kind, target, last, keys) in devices {
            // A browser cannot fetch with its tab closed: each message goes in its own push,
            // encrypted for that browser (the same fields /api/push/pending gives a phone).
            if kind == "webpush" {
                if let Some(item) = pending_item(c, row, u) {
                    let _ = c.execute("UPDATE push_devices SET last_push = ?1 WHERE id = ?2", rusqlite::params![now, id]);
                    web.push((id, target, keys, item));
                }
                continue;
            }
            // A Windows app never fetches (its toast says only "new message"; the app
            // reads the inbox when it opens): nothing to queue for it.
            if kind != "wns" {
                let _ = c.execute("INSERT OR IGNORE INTO push_pending (device_id, message_id, ts) VALUES (?1, ?2, ?3)", rusqlite::params![id, row.id, now]);
            }
            if now - last >= WAKE_GAP_MS {
                let _ = c.execute("UPDATE push_devices SET last_push = ?1 WHERE id = ?2", rusqlite::params![now, id]);
                let keys = if kind == "wns" { Some(db::user_lang(c, u).code().to_string()) } else { keys };
                wake.push((id, kind, target, keys));
            }
        }
    }
    if !web.is_empty() {
        let vapid = crate::webpush::vapid_key(c).map(std::sync::Arc::new);
        let (server, server_name) = (app.public_url(), fit(&app.settings().name));
        for (id, target, keys, mut item) in web {
            item["type"] = json!("msg");
            item["server"] = json!(server);
            item["server_name"] = json!(server_name);
            // A newer message of the same conversation replaces one not delivered yet.
            let topic = format!("m{}", util::sha256_hex(item["target"].as_str().unwrap_or("")).get(..24).unwrap_or(""));
            send_web(app, id, target, keys, vapid.clone(), item, 86_400, topic);
        }
    }
    send_wakes(app, wake);
}

/// Wakes phones (FCM, Windows, UnifiedPush) so they fetch `/api/push/pending`.
/// `(device id, kind, target, keys)`; for Windows `keys` holds the account's language.
fn send_wakes(app: &App, wake: Vec<(i64, String, String, Option<String>)>) {
    if wake.is_empty() {
        return;
    }
    let gateway = app.settings().push_gateway.trim_end_matches('/').to_string();
    let (server, server_name) = (app.public_url(), fit(&app.settings().name));
    // A development server (`[bots] allow_private_hosts`) may wake a distributor on its own machine.
    let dev = dev_targets(app);
    let Ok(rt) = tokio::runtime::Handle::try_current() else { return };
    rt.spawn(async move {
        // No redirects: an outside address must not be able to send us to an inside one.
        let client = match reqwest::Client::builder().timeout(std::time::Duration::from_secs(10)).redirect(reqwest::redirect::Policy::none()).build() {
            Ok(c) => c,
            Err(_) => return,
        };
        for (id, kind, target, keys) in wake {
            let res = if kind == "fcm" {
                if gateway.is_empty() {
                    continue;
                }
                client.post(format!("{gateway}/v1/wake")).json(&json!({ "token": target })).send().await
            } else if kind == "wns" {
                if gateway.is_empty() {
                    continue;
                }
                // `keys` holds the account's language here (see above).
                let lang = keys.as_deref().unwrap_or("");
                client
                    .post(format!("{gateway}/v1/wake"))
                    .json(&json!({ "token": target, "kind": "wns", "lang": lang, "server": server, "server_name": server_name }))
                    .send()
                    .await
            } else {
                // UnifiedPush: the body says nothing; encrypted when the phone gave keys.
                // The endpoint is the phone's choice: its name must not lead into the
                // server's own network (checked when it registered only by its text).
                let pinned = match dev {
                    true => None,
                    false => match crate::api::store::public_client(&target, std::time::Duration::from_secs(10)).await {
                        Ok(c) => Some(c),
                        Err(e) => {
                            tracing::debug!("push {kind} {id}: {e}");
                            continue;
                        }
                    },
                };
                let req = pinned.as_ref().unwrap_or(&client).post(&target).header("TTL", "86400").header("Urgency", "high");
                let k: Option<Value> = keys.as_deref().and_then(|k| serde_json::from_str(k).ok());
                let enc = k.as_ref().and_then(|k| crate::webpush::encrypt(k["p256dh"].as_str()?, k["auth"].as_str()?, b"magnup"));
                match enc {
                    Some(body) => req.header("Content-Encoding", "aes128gcm").header("Content-Type", "application/octet-stream").body(body).send().await,
                    None => req.body("magnup").send().await,
                }
            };
            if let (Ok(r), true) = (&res, kind != "unifiedpush") {
                note_wake(&gateway, &kind, r.status());
            }
            match res {
                // The address is gone (app removed, token expired): forget the phone.
                Ok(r) if r.status() == reqwest::StatusCode::NOT_FOUND || r.status() == reqwest::StatusCode::GONE => {
                    GONE.lock().unwrap().push(id);
                }
                Ok(r) if !r.status().is_success() => tracing::debug!("push {kind} {id}: {}", r.status()),
                Ok(_) => {}
                Err(e) => tracing::debug!("push {kind} {id}: {e}"),
            }
        }
    });
}

// ------------------------------------------------------------------ support centre (5.0)

/// A customer's message in a support workspace (karar 0062, docs/OMNICHANNEL.md §8.10):
/// the phones and browsers of `users` who are not connected now. Phones fetch it from
/// `/api/push/pending` like a chat message; a browser gets it in its push.
pub fn on_support(app: &App, c: &Connection, msg: i64, users: &[i64]) {
    let now = now_ms();
    let mut wake: Vec<(i64, String, String, Option<String>)> = Vec::new();
    let mut web: Vec<(i64, String, Option<String>, Value)> = Vec::new();
    for &u in users {
        if app.hub.is_online(u) {
            continue;
        }
        let Ok(mut st) = c.prepare_cached("SELECT id, kind, target, last_push, keys FROM push_devices WHERE user_id = ?1") else { continue };
        let devices: Vec<(i64, String, String, i64, Option<String>)> = st
            .query_map([u], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))
            .map(|rows| rows.filter_map(Result::ok).collect())
            .unwrap_or_default();
        for (id, kind, target, last, keys) in devices {
            if kind == "webpush" {
                if let Some(item) = support_item(c, msg, u) {
                    let _ = c.execute("UPDATE push_devices SET last_push = ?1 WHERE id = ?2", rusqlite::params![now, id]);
                    web.push((id, target, keys, item));
                }
                continue;
            }
            if kind != "wns" {
                let _ = c.execute("INSERT OR IGNORE INTO sp_push_pending (device_id, message_id, ts) VALUES (?1, ?2, ?3)", rusqlite::params![id, msg, now]);
            }
            if now - last >= WAKE_GAP_MS {
                let _ = c.execute("UPDATE push_devices SET last_push = ?1 WHERE id = ?2", rusqlite::params![now, id]);
                let keys = if kind == "wns" { Some(db::user_lang(c, u).code().to_string()) } else { keys };
                wake.push((id, kind, target, keys));
            }
        }
    }
    if !web.is_empty() {
        let vapid = crate::webpush::vapid_key(c).map(std::sync::Arc::new);
        let (server, server_name) = (app.public_url(), fit(&app.settings().name));
        for (id, target, keys, mut item) in web {
            item["server"] = json!(server);
            item["server_name"] = json!(server_name);
            // A newer message of the same conversation replaces one not delivered yet.
            let topic = format!("s{}", item["conversation"].as_i64().unwrap_or(0));
            send_web(app, id, target, keys, vapid.clone(), item, 86_400, topic);
        }
    }
    send_wakes(app, wake);
}

/// What a device is told about a customer's message, checked again for `user` at the time
/// it is fetched (still a member of that workspace). `dm` and `target` let an app older than
/// 5.0 show it too: titled by the customer, opening the Support page.
fn support_item(c: &Connection, msg: i64, user: i64) -> Option<Value> {
    let (ws, conv, body, ts, who, ws_name): (i64, i64, String, i64, String, String) = c
        .query_row_cached(
            "SELECT m.workspace_id, m.conversation_id, m.body, m.created,
                    CASE WHEN k.name <> '' THEN k.name WHEN k.email <> '' THEN k.email ELSE k.phone END, w.name
             FROM sp_messages m JOIN sp_conversations v ON v.id = m.conversation_id
             JOIN sp_contacts k ON k.id = v.contact_id JOIN sp_workspaces w ON w.id = m.workspace_id
             WHERE m.id = ?1 AND (m.kind = 'in' OR EXISTS (SELECT 1 FROM sp_mentions n WHERE n.message_id = m.id AND n.user_id = ?2))
               AND EXISTS (SELECT 1 FROM sp_members s WHERE s.workspace_id = m.workspace_id AND s.user_id = ?2)",
            rusqlite::params![msg, user],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .optional()
        .ok()
        .flatten()?;
    if !crate::api::support::may_see(c, ws, conv, user) {
        return None;
    }
    let body = if body.is_empty() { crate::support_files::title(c, msg).ok().flatten().unwrap_or_default() } else { body };
    let text: String = plain(&body).chars().take(300).collect();
    Some(json!({
        "type": "support", "id": msg, "dm": true, "target": "~support", "ws": ws, "conversation": conv,
        "from": format!("{} · {}", fit(&who), fit(&ws_name)), "text": text, "ts": ts,
    }))
}

// ------------------------------------------------------------------ call notifications

/// A phone that is sent a call notification (and later its `call_end`).
#[derive(Clone, Debug)]
pub struct Phone {
    pub id: i64,
    pub kind: String,
    pub target: String,
    pub keys: Option<String>,
    /// The login session the phone registered with: the one that answers needs no
    /// `call_end`.
    pub session: Option<i64>,
    /// The phone's call key (4.1): its call pushes carry `mac`.
    pub call_key: Option<String>,
    /// The account's language (4.2): a Windows toast's words, a browser's notification.
    pub lang: String,
    /// This server's VAPID key, for a browser (4.2.3).
    pub vapid: Option<std::sync::Arc<p256::SecretKey>>,
}

/// A call key: 32 bytes, unpadded base64url (43 characters).
fn call_key_ok(k: &str) -> bool {
    use base64::Engine;
    k.len() == 43 && base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(k).is_ok_and(|b| b.len() == 32)
}

/// The authenticated field of a call push (PROTOCOL §36): HMAC-SHA256 under the phone's
/// call key over `magnup-call-v1|type|call_id|from|video|server` (empty `from` and
/// `video` for `call_end`), unpadded base64url.
pub fn call_mac(call_key: &str, body: &Value) -> Option<String> {
    use base64::Engine;
    use hmac::{Hmac, Mac};
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let key = b64.decode(call_key).ok()?;
    let f = |k: &str| body.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let msg = format!("magnup-call-v1|{}|{}|{}|{}|{}", f("type"), f("call_id"), f("from"), f("video"), f("server"));
    let mut mac = Hmac::<sha2::Sha256>::new_from_slice(&key).ok()?;
    mac.update(msg.as_bytes());
    Some(b64.encode(mac.finalize().into_bytes()))
}

/// How long a call notification is worth delivering: the ring time and a little.
const CALL_TTL_S: u64 = 60;

/// The phones of `callee` that should ring for a call from `caller` (karar 0053 §B.5):
/// every phone whose session has no open connection right now (a closed or sleeping
/// app), unless the person is on "do not disturb" on a connected device or muted the
/// private conversation with the caller in their inbox. Blocks and the call setting are
/// checked before (`call.start`).
pub fn call_targets(app: &App, callee: i64, caller: i64) -> Vec<Phone> {
    if app.hub.status(callee).0 == "dnd" {
        return vec![];
    }
    let phones: Vec<Phone> = {
        let c = app.db.lock().unwrap();
        let muted = db::dm_id(&c, callee, caller, false).ok().flatten().is_some_and(|dm| inbox::is_muted(&c, callee, Conv::Dm(dm)));
        if muted {
            return vec![];
        }
        let lang = db::user_lang(&c, callee).code().to_string();
        let Ok(mut st) = c.prepare_cached("SELECT id, kind, target, keys, session_id, call_key FROM push_devices WHERE user_id = ?1") else { return vec![] };
        let mut phones: Vec<Phone> = st
            .query_map([callee], |r| {
                Ok(Phone { id: r.get(0)?, kind: r.get(1)?, target: r.get(2)?, keys: r.get(3)?, session: r.get(4)?, call_key: r.get(5)?, lang: lang.clone(), vapid: None })
            })
            .map(|rows| rows.filter_map(Result::ok).collect())
            .unwrap_or_default();
        if phones.iter().any(|p| p.kind == "webpush") {
            let key = crate::webpush::vapid_key(&c).map(std::sync::Arc::new);
            for p in phones.iter_mut().filter(|p| p.kind == "webpush") {
                p.vapid = key.clone();
            }
        }
        phones
    };
    phones.into_iter().filter(|p| p.session.is_none_or(|s| !app.hub.session_online(s))).collect()
}

/// Rings the phones: a high-priority data message with what the incoming-call screen
/// shows. All values are strings (FCM data messages carry only strings).
pub fn call_ring(app: &App, id: u64, from: &str, from_name: &str, video: bool, phones: &[Phone]) {
    // The push gateway refuses a call whose values are longer than 200 bytes (60 emoji in
    // a server name are 240): the names are shortened instead of the call not ringing.
    let body = json!({
        "type": "call", "call_id": id.to_string(), "from": fit(from), "from_name": fit(from_name),
        "video": if video { "true" } else { "false" }, "server": app.public_url(), "server_name": fit(&app.settings().name),
    });
    send_call(app, id, body, phones);
}

/// At most [`CALL_VALUE_MAX`] bytes, cut at a character boundary.
fn fit(s: &str) -> String {
    let mut end = s.len().min(CALL_VALUE_MAX);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_string()
}

/// The longest value the push gateway passes on in a call message (magnup-push).
const CALL_VALUE_MAX: usize = 200;

/// The call stopped ringing (cancelled, missed, declined, answered on another device).
pub fn call_end(app: &App, id: u64, reason: &str, phones: &[Phone]) {
    let body = json!({"type": "call_end", "call_id": id.to_string(), "reason": reason, "server": app.public_url()});
    send_call(app, id, body, phones);
}

fn send_call(app: &App, id: u64, body: Value, phones: &[Phone]) {
    if phones.is_empty() {
        return;
    }
    let gateway = app.settings().push_gateway.trim_end_matches('/').to_string();
    let dev = dev_targets(app);
    let Ok(rt) = tokio::runtime::Handle::try_current() else { return };
    let phones = phones.to_vec();
    rt.spawn(async move {
        let client = match reqwest::Client::builder().timeout(std::time::Duration::from_secs(10)).redirect(reqwest::redirect::Policy::none()).build() {
            Ok(c) => c,
            Err(_) => return,
        };
        // The same topic / collapse key for the call and its end: a `call_end` replaces a
        // ring that was not delivered yet.
        let topic = format!("call{id}");
        for ph in phones {
            // Each phone's copy carries the HMAC under its own call key (4.1 apps).
            let mut body = body.clone();
            if let Some(m) = ph.call_key.as_deref().and_then(|k| call_mac(k, &body)) {
                body["mac"] = json!(m);
            }
            if ph.kind == "webpush" {
                // The browser's service worker shows it as it comes: its words in the
                // account's language.
                body["l"] = call_words(&body, &ph.lang);
                let res = web_request(&client, dev, &ph.target, ph.keys.as_deref(), ph.vapid.as_deref(), &body, CALL_TTL_S, &topic).await;
                web_result(ph.id, res);
                continue;
            }
            let res = if ph.kind == "fcm" {
                if gateway.is_empty() {
                    continue;
                }
                client.post(format!("{gateway}/v1/wake")).json(&json!({ "token": ph.target, "call": body })).send().await
            } else if ph.kind == "wns" {
                // 4.2: the gateway shows an incoming-call toast (or removes it at the end).
                if gateway.is_empty() {
                    continue;
                }
                client.post(format!("{gateway}/v1/wake")).json(&json!({ "token": ph.target, "kind": "wns", "lang": ph.lang, "call": body })).send().await
            } else {
                let pinned = match dev {
                    true => None,
                    false => match crate::api::store::public_client(&ph.target, std::time::Duration::from_secs(10)).await {
                        Ok(c) => Some(c),
                        Err(e) => {
                            tracing::debug!("push call {}: {e}", ph.id);
                            continue;
                        }
                    },
                };
                let req = pinned
                    .as_ref()
                    .unwrap_or(&client)
                    .post(&ph.target)
                    .header("TTL", CALL_TTL_S.to_string())
                    .header("Urgency", "high")
                    .header("Topic", topic.as_str());
                let plain = body.to_string();
                let k: Option<Value> = ph.keys.as_deref().and_then(|k| serde_json::from_str(k).ok());
                let enc = k.as_ref().and_then(|k| crate::webpush::encrypt(k["p256dh"].as_str()?, k["auth"].as_str()?, plain.as_bytes()));
                match enc {
                    Some(b) => req.header("Content-Encoding", "aes128gcm").header("Content-Type", "application/octet-stream").body(b).send().await,
                    None => req.header("Content-Type", "application/json").body(plain).send().await,
                }
            };
            if let (Ok(r), true) = (&res, ph.kind != "unifiedpush") {
                note_wake(&gateway, &ph.kind, r.status());
            }
            match res {
                Ok(r) if r.status() == reqwest::StatusCode::NOT_FOUND || r.status() == reqwest::StatusCode::GONE => GONE.lock().unwrap().push(ph.id),
                Ok(r) if !r.status().is_success() => tracing::debug!("push call {}: {}", ph.id, r.status()),
                Ok(_) => {}
                Err(e) => tracing::debug!("push call {}: {e}", ph.id),
            }
        }
    });
}

/// A call notification's words for a browser (4.2.3), in the account's language.
fn call_words(body: &Value, lang: &str) -> Value {
    let lang = crate::i18n::Lang::from_tag(lang);
    let f = |k: &str| body.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    if f("type") != "call" {
        return json!({});
    }
    let who = if f("from_name").trim().is_empty() { f("from") } else { f("from_name").trim().to_string() };
    let kind = if f("video") == "true" { crate::i18n::t(lang, "push.call.video", None) } else { crate::i18n::t(lang, "push.call.voice", None) };
    let server = f("server_name");
    json!({
        "title": crate::i18n::t(lang, "push.call.title", Some(&json!({"user": who}))),
        "body": if server.is_empty() { kind } else { format!("{kind} · {server}") },
        "answer": crate::i18n::t(lang, "push.call.answer", None),
        "decline": crate::i18n::t(lang, "push.call.decline", None),
        "missed": crate::i18n::t(lang, "push.call.missed", Some(&json!({"user": who}))),
    })
}

/// What a queued message shows (the phone's `/api/push/pending` item, a browser's push):
/// None when `user` may not read it any more.
fn pending_item(c: &Connection, m: &db::MessageRow, user: i64) -> Option<Value> {
    if m.deleted {
        return None;
    }
    // Still allowed to read it? (left the channel, lost access…)
    let visible = match m.conv {
        Conv::Channel(ch) => db::membership(c, ch, user).ok().flatten().is_some(),
        Conv::Dm(_) => true,
    };
    if !visible {
        return None;
    }
    let target = target_for(c, m.conv, user).ok()?;
    let lang = db::user_lang(c, user);
    // In the account's language (docs/COK-DIL.md §4): server-written lines too.
    let raw = if db::is_encrypted(m.extra.as_ref()) {
        String::new()
    } else {
        crate::i18n::message_text(m.extra.as_ref()).map(|t| crate::i18n::render_text(&t, lang).into_owned()).unwrap_or_else(|| m.text.clone())
    };
    let mut text: String = plain(&raw).chars().take(300).collect();
    if text.trim().is_empty() {
        let key = match m.extra.as_ref() {
            Some(e) if e.get("e2ee").is_some() || e.get("e2ee_ch").is_some() => "push.encrypted",
            Some(e) if e.get("ptt").is_some() => "push.ptt",
            Some(e) if e.get("voice").is_some() => "push.voice",
            Some(e) if e.get("poll").is_some() => "push.poll",
            _ => "push.file",
        };
        text = crate::i18n::t(lang, key, None);
    }
    Some(json!({ "id": m.id, "target": target, "dm": matches!(m.conv, Conv::Dm(_)), "from": m.from, "text": text, "ts": m.ts }))
}

/// Sends one Web Push to a browser (4.2.3): encrypted for it, signed with VAPID.
#[allow(clippy::too_many_arguments)]
fn send_web(app: &App, id: i64, target: String, keys: Option<String>, vapid: Option<std::sync::Arc<p256::SecretKey>>, body: Value, ttl: u64, topic: String) {
    let dev = dev_targets(app);
    let Ok(rt) = tokio::runtime::Handle::try_current() else { return };
    rt.spawn(async move {
        let Ok(client) = reqwest::Client::builder().timeout(std::time::Duration::from_secs(10)).redirect(reqwest::redirect::Policy::none()).build() else { return };
        let res = web_request(&client, dev, &target, keys.as_deref(), vapid.as_deref(), &body, ttl, &topic).await;
        web_result(id, res);
    });
}

/// The request itself. `dev`: a development server may push to its own machine.
#[allow(clippy::too_many_arguments)]
async fn web_request(
    client: &reqwest::Client,
    dev: bool,
    target: &str,
    keys: Option<&str>,
    vapid: Option<&p256::SecretKey>,
    body: &Value,
    ttl: u64,
    topic: &str,
) -> Result<reqwest::Response, String> {
    let k: Value = keys.and_then(|k| serde_json::from_str(k).ok()).ok_or("no keys")?;
    let enc = crate::webpush::encrypt(k["p256dh"].as_str().unwrap_or(""), k["auth"].as_str().unwrap_or(""), body.to_string().as_bytes()).ok_or("encrypt")?;
    let vapid = vapid.ok_or("no vapid key")?;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let sub = web_push_sub(body["server"].as_str().unwrap_or(""));
    let auth = crate::webpush::vapid_header(vapid, target, &sub, now).ok_or("vapid")?;
    // The address is the browser's choice: its name must not lead into the server's own
    // network (checked when it registered only by its text).
    let pinned = match dev {
        true => None,
        false => Some(crate::api::store::public_client(target, std::time::Duration::from_secs(10)).await.map_err(|e| e.to_string())?),
    };
    pinned
        .as_ref()
        .unwrap_or(client)
        .post(target)
        .header("TTL", ttl.to_string())
        .header("Urgency", "high")
        .header("Topic", topic)
        .header("Authorization", auth)
        .header("Content-Encoding", "aes128gcm")
        .header("Content-Type", "application/octet-stream")
        .body(enc)
        .send()
        .await
        .map_err(|e| e.to_string())
}

fn web_result(id: i64, res: Result<reqwest::Response, String>) {
    match res {
        // The subscription is gone (the browser unsubscribed, its data was cleared).
        Ok(r) if r.status() == reqwest::StatusCode::NOT_FOUND || r.status() == reqwest::StatusCode::GONE => GONE.lock().unwrap().push(id),
        Ok(r) if !r.status().is_success() => tracing::debug!("push webpush {id}: {}", r.status()),
        Ok(_) => {}
        Err(e) => tracing::debug!("push webpush {id}: {e}"),
    }
}

/// VAPID's `sub`: the server's https address, else a mailto (RFC 8292 §2.1).
fn web_push_sub(server: &str) -> String {
    if server.starts_with("https://") {
        server.to_string()
    } else {
        "mailto:push@magnup.com".to_string()
    }
}

/// Text without IRC formatting codes, for a notification line.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\x03' => {
                // \x03FG[,BG]
                for _ in 0..2 {
                    if chars.peek().is_some_and(char::is_ascii_digit) { chars.next(); }
                }
                if chars.peek() == Some(&',') {
                    chars.next();
                    for _ in 0..2 {
                        if chars.peek().is_some_and(char::is_ascii_digit) { chars.next(); }
                    }
                }
            }
            '\n' | '\r' => out.push(' '),
            c if (c as u32) < 0x20 => {}
            c => out.push(c),
        }
    }
    out
}

// ------------------------------------------------------------------ the gateway's state (4.2)

/// What the push gateway can deliver, as last seen: from its `/v1/status` (checked every
/// ten minutes by the minute job) and from its answers to wake-ups. `None`: not known (an
/// older gateway without `/v1/status`, or not asked yet).
#[derive(Clone, Debug, Default)]
struct GatewaySeen {
    fcm: Option<bool>,
    wns: Option<bool>,
    reachable: Option<bool>,
    checked: Option<std::time::Instant>,
}

/// By gateway address (one in practice; tests run several servers in one process).
static GATEWAY: std::sync::Mutex<Option<std::collections::HashMap<String, GatewaySeen>>> = std::sync::Mutex::new(None);
const GATEWAY_CHECK: std::time::Duration = std::time::Duration::from_secs(600);

fn gateway_seen(url: &str) -> GatewaySeen {
    GATEWAY.lock().unwrap().as_ref().and_then(|m| m.get(url).cloned()).unwrap_or_default()
}

fn note_gateway(url: &str, f: impl FnOnce(&mut GatewaySeen)) {
    let mut g = GATEWAY.lock().unwrap();
    let m = g.get_or_insert_with(std::collections::HashMap::new);
    if m.len() > 16 && !m.contains_key(url) {
        m.clear();
    }
    f(m.entry(url.to_string()).or_default());
}

/// A wake-up's answer from the gateway says something about what it can deliver.
fn note_wake(gateway: &str, kind: &str, status: reqwest::StatusCode) {
    let ok = if status.is_success() || status == reqwest::StatusCode::GONE || status == reqwest::StatusCode::NOT_FOUND {
        Some(true)
    } else if status == reqwest::StatusCode::SERVICE_UNAVAILABLE {
        // 4.2 gateways: 503 = no Firebase key (fcm) or no WNS credentials (wns).
        Some(false)
    } else {
        None
    };
    if let Some(ok) = ok {
        note_gateway(gateway, |g| {
            g.reachable = Some(true);
            match kind {
                "wns" => g.wns = Some(ok),
                _ => g.fcm = Some(ok),
            }
        });
    }
}

/// Whether a call can ring a phone of this kind while its app is closed: "ok", "no_gateway"
/// (the server has no push gateway), "no_fcm" / "no_wns" (the gateway has no Firebase key
/// / WNS credentials), "unreachable", or "unknown" (an older gateway, or not checked yet).
/// UnifiedPush goes straight to the phone's distributor: "ok".
pub fn call_push_status(app: &App, kind: &str) -> &'static str {
    if kind == "unifiedpush" || kind == "webpush" {
        return "ok";
    }
    let url = app.settings().push_gateway.trim().trim_end_matches('/').to_string();
    if url.is_empty() {
        return "no_gateway";
    }
    let g = gateway_seen(&url);
    if g.checked.is_none() {
        spawn_gateway_check(url);
    }
    let can = if kind == "wns" { g.wns } else { g.fcm };
    match (can, g.reachable) {
        (Some(true), _) => "ok",
        (Some(false), _) if kind == "wns" => "no_wns",
        (Some(false), _) => "no_fcm",
        (None, Some(false)) => "unreachable",
        _ => "unknown",
    }
}

/// Minute job: asks the gateway what it can deliver, at most every ten minutes.
pub fn check_gateway(app: &App) {
    let url = app.settings().push_gateway.trim().trim_end_matches('/').to_string();
    if url.is_empty() {
        return;
    }
    if gateway_seen(&url).checked.is_some_and(|t| t.elapsed() < GATEWAY_CHECK) {
        return;
    }
    spawn_gateway_check(url);
}

fn spawn_gateway_check(url: String) {
    let Ok(rt) = tokio::runtime::Handle::try_current() else { return };
    // Marked at once: one check at a time.
    note_gateway(&url, |g| g.checked = Some(std::time::Instant::now()));
    rt.spawn(async move {
        let client = match reqwest::Client::builder().timeout(std::time::Duration::from_secs(10)).redirect(reqwest::redirect::Policy::none()).build() {
            Ok(c) => c,
            Err(_) => return,
        };
        let r = client.get(format!("{url}/v1/status")).send().await;
        let seen = match r {
            Ok(r) if r.status().is_success() => {
                let v: Value = r.json().await.unwrap_or(Value::Null);
                (Some(true), v.get("fcm").and_then(Value::as_bool), v.get("wns").and_then(Value::as_bool))
            }
            // A gateway before 4.2: it answers, but does not say what it can deliver.
            Ok(_) => (Some(true), None, None),
            Err(e) => {
                tracing::debug!("push ağ geçidi {url}: {e}");
                (Some(false), None, None)
            }
        };
        if seen.1 == Some(false) {
            tracing::warn!("push ağ geçidi {url}: Firebase anahtarı yok; uygulaması kapalı Android telefonlarda arama çalamaz");
        }
        note_gateway(&url, |g| {
            g.reachable = seen.0;
            if seen.1.is_some() {
                g.fcm = seen.1;
            }
            if seen.2.is_some() {
                g.wns = seen.2;
            }
        });
    });
}

/// Phones whose address stopped working; removed by the minute job.
static GONE: std::sync::Mutex<Vec<i64>> = std::sync::Mutex::new(Vec::new());

/// Forgets dead addresses (minute job).
pub fn forget_gone(c: &Connection) {
    let ids = std::mem::take(&mut *GONE.lock().unwrap());
    for id in ids {
        let _ = c.execute("DELETE FROM push_devices WHERE id = ?1", [id]);
    }
}

/// Drops old queued items (hourly job).
pub fn prune(c: &Connection) {
    let _ = c.execute("DELETE FROM push_pending WHERE ts < ?1", [now_ms() - PENDING_TTL_MS]);
    let _ = c.execute("DELETE FROM sp_push_pending WHERE ts < ?1", [now_ms() - PENDING_TTL_MS]);
}

/// `POST /api/push/pending` with `Authorization: Push <device>.<key>`: the queued
/// messages for this phone, oldest first; returning them empties the queue.
pub async fn pending(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    let auth = headers.get("authorization").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Push ")).unwrap_or("");
    let Some((dev, key)) = auth.split_once('.') else {
        return (StatusCode::UNAUTHORIZED, "push key required").into_response();
    };
    let Ok(dev) = dev.parse::<i64>() else {
        return (StatusCode::UNAUTHORIZED, "push key required").into_response();
    };
    let c = app.db.lock().unwrap();
    let found: Option<(i64, String)> = c
        .query_row_cached("SELECT user_id, key_hash FROM push_devices WHERE id = ?1", [dev], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()
        .unwrap_or(None);
    let Some((user, hash)) = found else {
        // Unknown phone: tell it to register again (404 = forget this address).
        return (StatusCode::NOT_FOUND, "unknown device").into_response();
    };
    if hash != util::sha256_hex(key) {
        return (StatusCode::UNAUTHORIZED, "wrong key").into_response();
    }
    let ids: Vec<i64> = match c.prepare_cached("SELECT message_id FROM push_pending WHERE device_id = ?1 ORDER BY message_id LIMIT 50") {
        Ok(mut st) => st.query_map([dev], |r| r.get(0)).map(|r| r.filter_map(Result::ok).collect()).unwrap_or_default(),
        Err(_) => vec![],
    };
    let _ = c.execute("DELETE FROM push_pending WHERE device_id = ?1", [dev]);
    let mut items = Vec::new();
    for id in ids {
        let Ok(Some(m)) = db::message_by_id(&c, id) else { continue };
        if let Some(item) = pending_item(&c, &m, user) {
            items.push(item);
        }
    }
    // Customers' messages in support workspaces (5.0).
    let support: Vec<i64> = match c.prepare_cached("SELECT message_id FROM sp_push_pending WHERE device_id = ?1 ORDER BY message_id LIMIT 50") {
        Ok(mut st) => st.query_map([dev], |r| r.get(0)).map(|r| r.filter_map(Result::ok).collect()).unwrap_or_default(),
        Err(_) => vec![],
    };
    let _ = c.execute("DELETE FROM sp_push_pending WHERE device_id = ?1", [dev]);
    items.extend(support.into_iter().filter_map(|id| support_item(&c, id, user)));
    let server = app.settings().name.clone();
    axum::Json(json!({ "server": server, "items": items })).into_response()
}

#[cfg(test)]
mod tests {
    use super::{call_key_ok, call_mac, endpoint_ok, mentions, wns_channel_ok};
    use serde_json::json;

    /// The same vector is checked by the app (call_push_test.dart) and stated in
    /// PROTOCOL §36, so the server, the Dart and the Android checks agree.
    #[test]
    fn call_push_mac_vector() {
        let key = "AQIDBAUGBwgJCgsMDQ4PEBESExQVFhcYGRobHB0eHyA";
        assert!(call_key_ok(key));
        assert!(!call_key_ok("AQID"));
        assert!(!call_key_ok(&format!("{}=", &key[..42])));
        let ring = json!({"type": "call", "call_id": "42", "from": "ayse", "from_name": "Ayşe", "video": "true", "server": "https://chat.example.org", "server_name": "x"});
        assert_eq!(call_mac(key, &ring).unwrap(), "fUA-yBLZ5WuUnk8nmSBCRkI3vCldkj7pnaROXoQBrew");
        let end = json!({"type": "call_end", "call_id": "42", "reason": "cancelled", "server": "https://chat.example.org"});
        assert_eq!(call_mac(key, &end).unwrap(), "4aMDNuF_twM9lRJApA8Q2BtzxCz672gSwLeJfcxVlHU");
    }

    #[test]
    fn endpoint_rules() {
        assert!(endpoint_ok("https://ntfy.sh/upAbc", false));
        assert!(!endpoint_ok("http://ntfy.sh/upAbc", false));
        assert!(!endpoint_ok("http://127.0.0.1:8080/x", false));
        assert!(!endpoint_ok("https://127.0.0.1/x", false));
        assert!(!endpoint_ok("https://10.0.0.5/x", false));
        assert!(!endpoint_ok("https://[::1]/x", false));
        assert!(!endpoint_ok("https://localhost/x", false));
        assert!(!endpoint_ok("https://x@192.168.1.1/y", false));
        assert!(endpoint_ok("http://127.0.0.1:9000/x", true));
        assert!(!endpoint_ok("http://kotu.example/x", true));
    }

    #[test]
    fn wns_channel_rules() {
        assert!(wns_channel_ok("https://wns2-db5p.notify.windows.com/w/?token=AwYAAAB%2bx"));
        for bad in [
            "http://db5p.notify.windows.com/w/",
            "https://notify.windows.com/w/",
            "https://db5p.notify.windows.com.evil.example/w/",
            "https://x@db5p.notify.windows.com/w/",
            "https://db5p.notify.windows.com:444/w/",
            "https://127.0.0.1/w/",
            "https://evilnotify.windows.com/",
        ] {
            assert!(!wns_channel_ok(bad), "{bad}");
        }
    }

    #[test]
    fn mention_rules() {
        assert!(mentions("selam @Ece nasılsın", "ece", false));
        assert!(mentions("@ece", "Ece", false));
        assert!(!mentions("@ecem geldi", "ece", false));
        assert!(mentions("@herkes toplantı", "ece", true));
        assert!(!mentions("@herkes toplantı", "ece", false));
        assert!(mentions("bak @ece.", "ece", false));
    }
}
