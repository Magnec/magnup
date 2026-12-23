//! Passkeys and security keys (WebAuthn, karar 0048 §G, docs/GUVENLIK.md).
//!
//! Verification is done by `webauthn-rs` (no cryptography of our own). A passkey always
//! asks for user verification (fingerprint, face, PIN), so it can stand in for both the
//! password and the second step. FIDO2 security keys with a PIN work the same way.
//!
//! The relying party id is the server's own domain. WebAuthn does not work on bare IP
//! addresses, so a server without a domain offers no passkeys (`localhost` is allowed
//! for development). The Android app's origin (`android:apk-key-hash:…`) is allowed for
//! the official app's signing certificate and any the owner adds; Android also needs the
//! server's `/.well-known/assetlinks.json`, served from here.
//!
//! Logins come in two kinds: for a named account (`login_begin`, the passkeys of that
//! account are listed), or without a name (`login_begin_discoverable`, karar 0050 §F):
//! the authenticator offers whatever passkey it holds for this domain and tells us the
//! account through the WebAuthn user handle. New passkeys are asked to be discoverable
//! ("resident") where the authenticator can; older ones still work the first way.

use crate::api::ApiError;
use crate::util::now_ms;
use crate::App;
use base64::Engine;
use magnup_proto::code;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use webauthn_rs::prelude::*;

/// SHA-256 fingerprints of the official Magnup Android app's signing certificates
/// (release key from `android-sign.sh`). Empty until the release key's fingerprint is
/// written here; owners can add theirs in Yönetim → Güvenlik meanwhile.
pub const MAGNUP_ANDROID_CERTS: &[&str] = &[];

/// The Android app's package name, for assetlinks.json.
pub const ANDROID_PACKAGE: &str = "com.magnup.app";

/// Passkeys per account, at most.
const MAX_PER_USER: i64 = 10;

/// How long a started ceremony waits for the authenticator.
const CEREMONY: Duration = Duration::from_secs(300);

/// Open nameless logins on the whole server, at most (oldest dropped first).
const MAX_DISCOVERABLE: usize = 1000;

enum Flow {
    Register { user: i64, state: PasskeyRegistration },
    /// `ip`: who asked (anyone may start a login for a named account).
    Login { user: i64, ip: String, state: PasskeyAuthentication },
    /// A login without a name: the account is known only from the answer.
    Discover { ip: String, state: DiscoverableAuthentication },
}

/// Who a ceremony belongs to, for the caps: an account (adding a passkey), an account
/// and the address that asked (a named login: a stranger asking for someone's account
/// replaces only their own ceremonies), or for nameless logins the address that asked.
#[derive(PartialEq)]
enum Owner<'a> {
    User(i64),
    UserIp(i64, String),
    Ip(&'a str),
}

fn owner(f: &Flow) -> Owner<'_> {
    match f {
        Flow::Register { user, .. } => Owner::User(*user),
        Flow::Login { user, ip, .. } => Owner::UserIp(*user, crate::util::addr_key(ip)),
        Flow::Discover { ip, .. } => Owner::Ip(ip),
    }
}

struct Pending {
    flow: Flow,
    at: Instant,
}

static PENDING: Mutex<Option<HashMap<String, Pending>>> = Mutex::new(None);

fn keep(flow: Flow) -> String {
    let id = crate::util::new_token();
    let mut g = PENDING.lock().unwrap();
    let map = g.get_or_insert_with(HashMap::new);
    map.retain(|_, p| p.at.elapsed() < CEREMONY);
    // At most 3 open ceremonies per account (or, without a name, per address): someone
    // asking again and again only replaces their own, and cannot push other people's
    // logins out.
    let me = owner(&flow);
    let mut mine: Vec<(String, Instant)> = map.iter().filter(|(_, p)| owner(&p.flow) == me).map(|(k, p)| (k.clone(), p.at)).collect();
    if mine.len() >= 3 {
        mine.sort_by_key(|x| x.1);
        for (k, _) in mine.iter().take(mine.len() - 2) {
            map.remove(k);
        }
    }
    if matches!(flow, Flow::Discover { .. }) {
        // Nameless logins have a smaller share of their own, so many addresses asking
        // cannot crowd out the logins for named accounts.
        let open: Vec<(String, Instant)> = map.iter().filter(|(_, p)| matches!(p.flow, Flow::Discover { .. })).map(|(k, p)| (k.clone(), p.at)).collect();
        if open.len() >= MAX_DISCOVERABLE {
            if let Some((k, _)) = open.iter().min_by_key(|x| x.1) {
                map.remove(k);
            }
        }
    }
    if map.len() >= 5000 {
        // Far more ceremonies than people: drop the oldest rather than grow.
        if let Some(k) = map.iter().min_by_key(|(_, p)| p.at).map(|(k, _)| k.clone()) {
            map.remove(&k);
        }
    }
    map.insert(id.clone(), Pending { flow, at: Instant::now() });
    id
}

fn take(id: &str) -> Option<Flow> {
    let mut g = PENDING.lock().unwrap();
    let p = g.as_mut()?.remove(id)?;
    (p.at.elapsed() < CEREMONY).then_some(p.flow)
}

fn err(msg: &str) -> ApiError {
    ApiError::new(code::BAD_REQUEST, msg)
}

fn denied() -> ApiError {
    ApiError::new(code::UNAUTHORIZED, tx!("error.passkey_failed"))
}

/// The relying party: (id, origin), or None when the server has no domain.
pub fn relying_party(app: &App) -> Option<(String, Url)> {
    let url = Url::parse(&app.public_url()).ok()?;
    let host = url.domain()?.to_string();
    if host != "localhost" && !host.contains('.') {
        return None;
    }
    if host != "localhost" && url.scheme() != "https" {
        return None;
    }
    Some((host, url))
}

/// `AA:BB:…` (or plain hex) → the origin Android's Credential Manager reports.
pub fn android_origin(fingerprint: &str) -> Option<String> {
    let hex: String = fingerprint.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if hex.len() != 64 {
        return None;
    }
    let bytes: Vec<u8> = (0..32).map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16)).collect::<Result<_, _>>().ok()?;
    Some(format!("android:apk-key-hash:{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)))
}

/// Every Android signing certificate allowed (official ones first), as `AA:BB:…`.
pub fn android_certs(app: &App) -> Vec<String> {
    let mut out: Vec<String> = MAGNUP_ANDROID_CERTS.iter().map(|s| s.to_string()).collect();
    for c in app.settings().privacy.android_certs {
        if android_origin(&c).is_some() && !out.iter().any(|x| x.eq_ignore_ascii_case(&c)) {
            out.push(c.to_uppercase());
        }
    }
    out
}

fn webauthn(app: &App) -> Result<Webauthn, ApiError> {
    let (rp_id, origin) = relying_party(app).ok_or_else(|| ApiError::new(code::FORBIDDEN, tx!("passkey.err.domain")))?;
    let name = app.name();
    let mut b = WebauthnBuilder::new(&rp_id, &origin).map_err(|_| err(&tx!("passkey.err.setup")))?.rp_name(&name);
    let extra: Vec<Url> = android_certs(app).iter().filter_map(|c| android_origin(c)).filter_map(|o| Url::parse(&o).ok()).collect();
    for u in &extra {
        b = b.append_allowed_origin(u);
    }
    b.build().map_err(|_| err(&tx!("passkey.err.setup")))
}

/// Can people use passkeys on this server?
pub fn available(app: &App) -> bool {
    relying_party(app).is_some()
}

fn b64url(b: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

/// The account's WebAuthn user handle (a random UUID, made once).
fn user_handle(c: &Connection, user: i64) -> rusqlite::Result<Uuid> {
    let have: Option<String> = c.query_row("SELECT webauthn_id FROM users WHERE id = ?1", [user], |r| r.get(0))?;
    if let Some(u) = have.and_then(|s| Uuid::parse_str(&s).ok()) {
        return Ok(u);
    }
    let u = Uuid::new_v4();
    c.execute("UPDATE users SET webauthn_id = ?2 WHERE id = ?1", params![user, u.to_string()])?;
    Ok(u)
}

fn stored(c: &Connection, user: i64) -> rusqlite::Result<Vec<(String, Passkey)>> {
    let mut st = c.prepare("SELECT id, data FROM passkeys WHERE user_id = ?1 ORDER BY created")?;
    let rows = st.query_map([user], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let mut out = Vec::new();
    for row in rows {
        let (id, data) = row?;
        if let Ok(pk) = serde_json::from_str::<Passkey>(&data) {
            out.push((id, pk));
        }
    }
    Ok(out)
}

/// How many passkeys an account has.
pub fn count(c: &Connection, user: i64) -> rusqlite::Result<i64> {
    c.query_row("SELECT COUNT(*) FROM passkeys WHERE user_id = ?1", [user], |r| r.get(0))
}

/// `[{id, name, created, last_used}]`, oldest first.
pub fn list(c: &Connection, user: i64) -> rusqlite::Result<Vec<Value>> {
    let mut st = c.prepare("SELECT id, name, created, last_used FROM passkeys WHERE user_id = ?1 ORDER BY created")?;
    let rows = st.query_map([user], |r| {
        Ok(json!({"id": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)?, "created": r.get::<_, i64>(2)?, "last_used": r.get::<_, Option<i64>>(3)?}))
    })?;
    rows.collect()
}

pub fn delete(c: &Connection, user: i64, id: &str) -> rusqlite::Result<bool> {
    Ok(c.execute("DELETE FROM passkeys WHERE user_id = ?1 AND id = ?2", params![user, id])? > 0)
}

/// Starts adding a passkey: `{challenge, options}`; `options` goes to
/// `navigator.credentials.create()` (or Android's Credential Manager) as it is.
pub fn register_begin(app: &App, user: i64) -> Result<Value, ApiError> {
    let wa = webauthn(app)?;
    let c = app.db.lock().unwrap();
    if count(&c, user)? >= MAX_PER_USER {
        return Err(ApiError::new(code::TOO_LARGE, tx!("passkey.err.max")));
    }
    let u = crate::db::user_by_id(&c, user)?.ok_or_else(|| err(&tx!("passkey.err.no_account")))?;
    let handle = user_handle(&c, user)?;
    let exclude: Vec<CredentialID> = stored(&c, user)?.into_iter().map(|(_, pk)| pk.cred_id().clone()).collect();
    drop(c);
    let display = if u.display_name.trim().is_empty() { u.username.clone() } else { u.display_name.clone() };
    let (ccr, state) = wa.start_passkey_registration(handle, &u.username, &display, Some(exclude)).map_err(|_| err(&tx!("passkey.err.start")))?;
    // Ask for a discoverable credential so the passkey can log in without a name
    // (karar 0050 §F). "preferred", not "required": a security key without room for one
    // still makes an ordinary passkey, which works after typing the name.
    // The server-side state does not depend on it, so it is set in the options sent out.
    let mut options = serde_json::to_value(&ccr).map_err(|_| err(&tx!("passkey.err.start")))?;
    if let Some(sel) = options.pointer_mut("/publicKey/authenticatorSelection").and_then(Value::as_object_mut) {
        sel.insert("residentKey".into(), json!("preferred"));
        sel.insert("requireResidentKey".into(), json!(false));
    }
    let id = keep(Flow::Register { user, state });
    Ok(json!({"challenge": id, "options": options}))
}

/// Finishes adding a passkey with what the authenticator answered.
pub fn register_finish(app: &App, user: i64, challenge: &str, credential: &Value, name: &str) -> Result<Value, ApiError> {
    let wa = webauthn(app)?;
    let Some(Flow::Register { user: who, state }) = take(challenge) else { return Err(err(&tx!("passkey.err.expired"))) };
    if who != user {
        return Err(err(&tx!("passkey.err.expired")));
    }
    let cred: RegisterPublicKeyCredential = serde_json::from_value(credential.clone()).map_err(|_| err("credential: a PublicKeyCredential expected"))?;
    let pk = wa.finish_passkey_registration(&cred, &state).map_err(|e| {
        tracing::info!("passkey kaydı reddedildi: {e:?}");
        err(&tx!("passkey.err.add"))
    })?;
    let id = b64url(pk.cred_id().as_ref());
    let name: String = name.trim().chars().take(60).collect();
    let name = if name.is_empty() { "Passkey".to_string() } else { name };
    let now = now_ms();
    let c = app.db.lock().unwrap();
    let data = serde_json::to_string(&pk).map_err(|_| err(&tx!("passkey.err.store")))?;
    let added = c.execute(
        "INSERT OR IGNORE INTO passkeys (id, user_id, name, data, created) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, user, name, data, now],
    )?;
    if added == 0 {
        return Err(ApiError::new(code::CONFLICT, tx!("passkey.err.exists")));
    }
    Ok(json!({"passkey": {"id": id, "name": name, "created": now, "last_used": null}}))
}

/// Starts a login with a passkey for `user`: `{challenge, options}` for
/// `navigator.credentials.get()`. Fails with `not_found` when the account has none.
pub fn login_begin(app: &App, user: i64, ip: &str) -> Result<Value, ApiError> {
    let wa = webauthn(app)?;
    let keys: Vec<Passkey> = stored(&app.db.lock().unwrap(), user)?.into_iter().map(|(_, pk)| pk).collect();
    if keys.is_empty() {
        return Err(ApiError::new(code::NOT_FOUND, tx!("error.passkey_none")));
    }
    let (rcr, state) = wa.start_passkey_authentication(&keys).map_err(|_| err(&tx!("passkey.err.start")))?;
    let id = keep(Flow::Login { user, ip: ip.chars().take(64).collect(), state });
    Ok(json!({"challenge": id, "options": rcr}))
}

/// Starts a login without a name (karar 0050 §F): `{challenge, options}`; `options` has
/// an empty `allowCredentials`, so the authenticator offers the passkeys it holds for this
/// domain. `options.mediation` is `conditional`; a client that shows its own button
/// leaves it out and asks in a window. `ip` is who asked, for the caps.
pub fn login_begin_discoverable(app: &App, ip: &str) -> Result<Value, ApiError> {
    let wa = webauthn(app)?;
    let (rcr, state) = wa.start_discoverable_authentication().map_err(|_| err(&tx!("passkey.err.start")))?;
    let id = keep(Flow::Discover { ip: discover_owner(ip), state });
    Ok(json!({"challenge": id, "options": rcr}))
}

/// Whom a nameless login counts against: the asking address, an IPv6 address by its /64
/// (one host holds a whole /64, so per-address it could open any number).
fn discover_owner(ip: &str) -> String {
    crate::util::addr_key(ip).chars().take(64).collect()
}

/// Checks a login answer: `{challenge, credential}`. Returns the account it is for.
pub fn login_finish(app: &App, answer: &Value) -> Result<i64, ApiError> {
    let wa = webauthn(app)?;
    let challenge = answer.get("challenge").and_then(Value::as_str).unwrap_or("");
    let Some(flow) = take(challenge) else { return Err(ApiError::new(code::EXPIRED, tx!("passkey.err.request_expired"))) };
    let cred: PublicKeyCredential = serde_json::from_value(answer.get("credential").cloned().unwrap_or(Value::Null)).map_err(|_| denied())?;
    let (user, res) = match flow {
        Flow::Login { user, state, .. } => {
            let res = wa.finish_passkey_authentication(&cred, &state).map_err(|e| {
                tracing::info!("passkey girişi reddedildi: {e:?}");
                denied()
            })?;
            (user, res)
        }
        Flow::Discover { state, .. } => {
            // The answer names the account (user handle) and the passkey; both must match
            // one stored passkey before its public key checks the signature.
            let (handle, cred_id) = wa.identify_discoverable_authentication(&cred).map_err(|_| denied())?;
            let id = b64url(cred_id);
            let row: Option<(i64, String)> = app
                .db
                .lock()
                .unwrap()
                .query_row(
                    "SELECT p.user_id, p.data FROM passkeys p JOIN users u ON u.id = p.user_id WHERE p.id = ?1 AND u.webauthn_id = ?2",
                    params![id, handle.to_string()],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let Some((user, data)) = row else { return Err(denied()) };
            let pk: Passkey = serde_json::from_str(&data).map_err(|_| denied())?;
            #[allow(deprecated)] // the _v2 call needs a type webauthn-rs keeps private
            let res = wa.finish_discoverable_authentication(&cred, state, &[DiscoverableKey::from(&pk)]).map_err(|e| {
                tracing::info!("passkey girişi reddedildi: {e:?}");
                denied()
            })?;
            (user, res)
        }
        Flow::Register { .. } => return Err(ApiError::new(code::EXPIRED, tx!("passkey.err.request_expired"))),
    };
    let id = b64url(res.cred_id().as_ref());
    let c = app.db.lock().unwrap();
    let row: Option<String> = c.query_row("SELECT data FROM passkeys WHERE id = ?1 AND user_id = ?2", params![id, user], |r| r.get(0)).optional()?;
    let Some(data) = row else { return Err(denied()) };
    let mut pk: Passkey = serde_json::from_str(&data).map_err(|_| denied())?;
    if pk.update_credential(&res) == Some(true) {
        let data = serde_json::to_string(&pk).unwrap_or(data);
        c.execute("UPDATE passkeys SET data = ?2 WHERE id = ?1", params![id, data])?;
    }
    c.execute("UPDATE passkeys SET last_used = ?2 WHERE id = ?1", params![id, now_ms()])?;
    Ok(user)
}

/// `/.well-known/assetlinks.json`: lets the Android app use passkeys for this domain.
pub async fn assetlinks(axum::extract::State(app): axum::extract::State<std::sync::Arc<App>>) -> axum::Json<Value> {
    let certs = android_certs(&app);
    let body = if certs.is_empty() {
        json!([])
    } else {
        json!([{
            "relation": ["delegate_permission/common.handle_all_urls", "delegate_permission/common.get_login_creds"],
            "target": {"namespace": "android_app", "package_name": ANDROID_PACKAGE, "sha256_cert_fingerprints": certs},
        }])
    };
    axum::Json(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nameless_logins_count_per_ipv6_64() {
        assert_eq!(discover_owner("2001:db8:1:2::1"), discover_owner("2001:db8:1:2:ffff::9"));
        assert_ne!(discover_owner("2001:db8:1:2::1"), discover_owner("2001:db8:1:3::1"));
        assert_eq!(discover_owner("::ffff:198.51.100.7"), "198.51.100.7");
        assert!(discover_owner(&"x".repeat(200)).len() <= 64);
    }

    #[test]
    fn android_origins() {
        let fp = "B0:1A:2C:3D:4E:5F:60:71:82:93:A4:B5:C6:D7:E8:F9:0A:1B:2C:3D:4E:5F:60:71:82:93:A4:B5:C6:D7:E8:F9";
        let o = android_origin(fp).unwrap();
        assert!(o.starts_with("android:apk-key-hash:"));
        assert_eq!(o.len(), "android:apk-key-hash:".len() + 43);
        assert!(android_origin("AB:CD").is_none());
        assert!(Url::parse(&o).is_ok());
    }
}
