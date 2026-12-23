//! magnup-push: the push.magnup.com gateway (karar 0040).
//!
//! Android phones with Google services receive wake-ups through Firebase Cloud Messaging.
//! Only the app's publisher (magnup.com) holds the Firebase key, so every Magnup server
//! sends its FCM wake-ups here and this service passes them on.
//!
//! A message wake-up carries **no content**: the request is `{"token": "..."}` and the
//! FCM message is just "wake up". The phone then fetches the messages from its own server.
//! Since 4.0 (karar 0053 §B.5) an incoming call may also pass: `{"token", "call": {...}}`
//! with what the phone's incoming-call screen shows (who calls, voice or video, which
//! server), sent as a high-priority data message that lives as long as the call rings.
//! Nothing is stored; tokens are kept in memory only for rate limiting.
//!
//! Since 4.2 (karar 0058) the Windows app's wake-ups pass here too, to the Windows Push
//! Notification Service: `{"token": <channel URI>, "kind": "wns", ...}` (see [`wns`]).
//!
//! Usage:
//!   magnup-push --listen 127.0.0.1:8090 --key /etc/magnup-push/firebase.json \
//!               [--wns /etc/magnup-push/wns.json]
//!
//! `--key` is the Firebase service account file (Project settings → Service accounts →
//! Generate new private key). See docs/ANDROID.md. `--wns` holds the Windows app's WNS
//! credentials (Package SID and client secret from Partner Center, docs/WINDOWS.md); when
//! the file is not there, WNS requests are refused with 503.

use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use rsa::pkcs1v15::SigningKey;
use rsa::pkcs8::DecodePrivateKey;
use rsa::signature::{SignatureEncoding, Signer};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

mod wns;

/// One wake-up per phone in this window (servers already space theirs 10 s apart).
const TOKEN_GAP: Duration = Duration::from_secs(5);
/// Requests per minute from one address (one Magnup server).
const PER_IP_PER_MIN: u32 = 600;
/// Call messages (rings and ends) per phone per minute.
const CALLS_PER_TOKEN_PER_MIN: u32 = 20;
/// Keys a call message may carry, and their longest value.
/// `mac` (4.1) is the server's HMAC under the phone's own call key, checked by the app.
const CALL_KEYS: &[&str] = &["type", "call_id", "from", "from_name", "video", "server", "server_name", "reason", "mac"];
const CALL_VALUE_MAX: usize = 200;
/// What a WNS wake-up may carry besides the channel: the account's language and the
/// server's address and name (for the toast's words, its tag and its link).
const WNS_LANG_MAX: usize = 16;
/// Most phones (and addresses) the rate limits remember at once. When a table is full of
/// recent entries, new ones are refused (429) instead of growing memory.
const MAX_TRACKED: usize = 200_000;
/// A full table is swept for old entries at most this often.
const SWEEP_GAP: Duration = Duration::from_secs(1);

struct Account {
    project: String,
    email: String,
    token_uri: String,
    key: SigningKey<sha2::Sha256>,
}

struct Gate {
    account: Option<Account>,
    /// Base URL of the FCM API; tests point it elsewhere.
    fcm_base: String,
    http: reqwest::Client,
    access: tokio::sync::Mutex<Option<(String, Instant)>>,
    /// WNS credentials; None: WNS is off.
    wns: Option<wns::WnsAccount>,
    /// Tests only: WNS requests go to this base URL instead of the channel's host.
    wns_base: Option<String>,
    wns_access: tokio::sync::Mutex<wns::Access>,
    tokens: Mutex<Tracked<Instant>>,
    ips: Mutex<Tracked<(Instant, u32)>>,
    calls: Mutex<Tracked<(Instant, u32)>>,
}

/// Phones are remembered by a hash of their token (32 bytes, whatever the token's length),
/// addresses by their IPv6 /64 or IPv4 address.
type Key = [u8; 32];

fn token_key(token: &str) -> Key {
    use sha2::Digest;
    sha2::Sha256::digest(token.as_bytes()).into()
}

fn ip_key(ip: IpAddr) -> Key {
    let mut k = [0u8; 32];
    match ip {
        IpAddr::V4(v) => k[..4].copy_from_slice(&v.octets()),
        IpAddr::V6(v) => match v.to_ipv4_mapped() {
            Some(v4) => k[..4].copy_from_slice(&v4.octets()),
            None => {
                k[0] = 6;
                k[1..9].copy_from_slice(&v.octets()[..8]);
            }
        },
    }
    k
}

/// A bounded table for one rate limit.
struct Tracked<V> {
    map: HashMap<Key, V>,
    swept: Option<Instant>,
}

impl<V> Default for Tracked<V> {
    fn default() -> Self {
        Tracked { map: HashMap::new(), swept: None }
    }
}

impl<V> Tracked<V> {
    /// The entry for `key`, or None when the table is full of entries that are still live
    /// (`live` says which are). A full table is swept at most once per [`SWEEP_GAP`].
    fn entry(&mut self, key: Key, now: Instant, live: impl Fn(&V) -> bool, new: impl FnOnce() -> V) -> Option<&mut V> {
        if !self.map.contains_key(&key) && self.map.len() >= MAX_TRACKED {
            if self.swept.is_none_or(|t| now.duration_since(t) >= SWEEP_GAP) {
                self.swept = Some(now);
                self.map.retain(|_, v| live(v));
            }
            if self.map.len() >= MAX_TRACKED {
                return None;
            }
        }
        Some(self.map.entry(key).or_insert_with(new))
    }
}

fn b64(b: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

fn load_account(path: &str) -> Result<Account, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let v: Value = serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
    let get = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string).ok_or(format!("{path}: '{k}' yok"));
    let pem = get("private_key")?;
    let key = rsa::RsaPrivateKey::from_pkcs8_pem(&pem).map_err(|e| format!("{path}: anahtar okunamadı: {e}"))?;
    Ok(Account {
        project: get("project_id")?,
        email: get("client_email")?,
        token_uri: get("token_uri").unwrap_or_else(|_| "https://oauth2.googleapis.com/token".into()),
        key: SigningKey::<sha2::Sha256>::new(key),
    })
}

impl Gate {
    /// An OAuth access token for FCM, refreshed five minutes before it runs out.
    async fn access_token(&self) -> Result<String, String> {
        let acc = self.account.as_ref().ok_or("Firebase anahtarı yüklenmedi")?;
        let mut cache = self.access.lock().await;
        if let Some((t, until)) = cache.as_ref() {
            if Instant::now() < *until {
                return Ok(t.clone());
            }
        }
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        let header = b64(br#"{"alg":"RS256","typ":"JWT"}"#);
        let claims = b64(
            json!({"iss": acc.email, "scope": "https://www.googleapis.com/auth/firebase.messaging", "aud": acc.token_uri, "iat": now, "exp": now + 3600})
                .to_string()
                .as_bytes(),
        );
        let signing_input = format!("{header}.{claims}");
        let sig = acc.key.sign(signing_input.as_bytes()).to_bytes();
        let jwt = format!("{signing_input}.{}", b64(&sig));
        let r = self
            .http
            .post(&acc.token_uri)
            .form(&[("grant_type", "urn:ietf:params:oauth:grant-type:jwt-bearer"), ("assertion", jwt.as_str())])
            .send()
            .await
            .map_err(|e| format!("token: {e}"))?;
        let status = r.status();
        let v: Value = r.json().await.map_err(|e| format!("token: {e}"))?;
        let t = v.get("access_token").and_then(Value::as_str).ok_or(format!("token {status}: {v}"))?.to_string();
        let life = v.get("expires_in").and_then(Value::as_u64).unwrap_or(3600).saturating_sub(300).max(60);
        *cache = Some((t.clone(), Instant::now() + Duration::from_secs(life)));
        Ok(t)
    }

    fn allow_ip(&self, ip: IpAddr) -> bool {
        let mut m = self.ips.lock().unwrap();
        let now = Instant::now();
        let minute = Duration::from_secs(60);
        let Some(e) = m.entry(ip_key(ip), now, |(t, _)| now.duration_since(*t) < minute, || (now, 0)) else { return false };
        if now.duration_since(e.0) >= minute {
            *e = (now, 0);
        }
        e.1 += 1;
        e.1 <= PER_IP_PER_MIN
    }

    fn allow_call(&self, token: &str) -> bool {
        let mut m = self.calls.lock().unwrap();
        let now = Instant::now();
        let minute = Duration::from_secs(60);
        let Some(e) = m.entry(token_key(token), now, |(t, _)| now.duration_since(*t) < minute, || (now, 0)) else { return false };
        if now.duration_since(e.0) >= minute {
            *e = (now, 0);
        }
        e.1 += 1;
        e.1 <= CALLS_PER_TOKEN_PER_MIN
    }

    fn allow_token(&self, token: &str) -> bool {
        let mut m = self.tokens.lock().unwrap();
        let now = Instant::now();
        let mut fresh = false;
        let Some(t) = m.entry(token_key(token), now, |t| now.duration_since(*t) < TOKEN_GAP, || {
            fresh = true;
            now
        }) else {
            return false;
        };
        if fresh {
            return true;
        }
        if now.duration_since(*t) < TOKEN_GAP {
            return false;
        }
        *t = now;
        true
    }
}

/// The caller's address; behind Caddy on the same machine, the forwarded one: the entry
/// the proxy appended (the rightmost), not one the caller wrote itself.
fn client_ip(peer: SocketAddr, headers: &HeaderMap) -> IpAddr {
    if peer.ip().is_loopback() {
        if let Some(ip) = headers
            .get_all("x-forwarded-for")
            .iter()
            .next_back()
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit(',').next())
            .and_then(|v| v.trim().parse().ok())
        {
            return ip;
        }
    }
    peer.ip()
}

/// A call message's data: only known keys with short string values, `type` "call" or
/// "call_end", and a `call_id`. Returns the data and the call id.
fn call_data(v: &Value) -> Option<(serde_json::Map<String, Value>, String)> {
    let o = v.as_object()?;
    let mut out = serde_json::Map::new();
    for (k, val) in o {
        let s = val.as_str()?;
        if !CALL_KEYS.contains(&k.as_str()) || s.len() > CALL_VALUE_MAX {
            return None;
        }
        out.insert(k.clone(), Value::String(s.to_string()));
    }
    let ty = out.get("type")?.as_str()?;
    if ty != "call" && ty != "call_end" {
        return None;
    }
    let id = out.get("call_id")?.as_str()?.to_string();
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    Some((out, id))
}

/// `POST /v1/wake {"token": "..."}` → 200 sent, 410 the phone is gone (forget it),
/// 429 too often, 502 Firebase did not take it. With `"call": {...}` (4.0) the call
/// message is passed on instead of a bare wake-up. With `"kind": "wns"` (4.2) the token
/// is a Windows channel URI and the message goes to WNS as a toast ([`wns`]); 503 when
/// WNS is not set up here.
async fn wake(State(g): State<Arc<Gate>>, ConnectInfo(peer): ConnectInfo<SocketAddr>, headers: HeaderMap, body: Json<Value>) -> (StatusCode, Json<Value>) {
    let token = body.get("token").and_then(Value::as_str).unwrap_or("");
    if token.is_empty() || token.len() > 4096 || token.contains(char::is_whitespace) {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": "token"})));
    }
    let is_wns = match body.get("kind").and_then(Value::as_str) {
        None | Some("fcm") => false,
        Some("wns") => true,
        Some(_) => return (StatusCode::BAD_REQUEST, Json(json!({"error": "kind"}))),
    };
    // A WNS channel must point at WNS: the gateway never sends requests elsewhere.
    if is_wns && !wns::channel_ok(token) {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": "token"})));
    }
    let call = match body.get("call") {
        Some(c) => match call_data(c) {
            Some(x) => Some(x),
            None => return (StatusCode::BAD_REQUEST, Json(json!({"error": "call"}))),
        },
        None => None,
    };
    let text = |k: &str, max: usize| -> Result<String, ()> {
        match body.get(k) {
            None | Some(Value::Null) => Ok(String::new()),
            Some(Value::String(s)) if s.len() <= max => Ok(s.clone()),
            Some(_) => Err(()),
        }
    };
    let (Ok(lang), Ok(server), Ok(server_name)) = (text("lang", WNS_LANG_MAX), text("server", CALL_VALUE_MAX), text("server_name", CALL_VALUE_MAX)) else {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": "fields"})));
    };
    if !lang.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') || !(server.is_empty() || server.starts_with("https://") || server.starts_with("http://")) {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": "fields"})));
    }
    // The address limit first: a refused caller leaves nothing behind in the per-phone
    // tables. Calls have their own allowance: a ring and its end come seconds apart.
    if !g.allow_ip(client_ip(peer, &headers)) {
        return (StatusCode::TOO_MANY_REQUESTS, Json(json!({"error": "rate"})));
    }
    let allowed = match call {
        Some(_) => g.allow_call(token),
        None => g.allow_token(token),
    };
    if !allowed {
        return (StatusCode::TOO_MANY_REQUESTS, Json(json!({"error": "rate"})));
    }
    if is_wns {
        return wake_wns(&g, token, call, &lang, &server, &server_name).await;
    }
    // 4.2: without a Firebase key the gateway cannot reach any phone; 503 tells the server
    // (and through it the apps) that call pushes cannot ring, instead of a passing error.
    if g.account.is_none() {
        return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({"error": "fcm"})));
    }
    let access = match g.access_token().await {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("{e}");
            return (StatusCode::BAD_GATEWAY, Json(json!({"error": "fcm"})));
        }
    };
    let project = g.account.as_ref().map(|a| a.project.as_str()).unwrap_or("");
    let msg = match call {
        // An incoming call: lives as long as it rings; its end replaces it if undelivered.
        Some((data, id)) => json!({"message": {
            "token": token,
            "data": data,
            "android": {"priority": "HIGH", "ttl": "60s", "collapse_key": format!("call{id}")}
        }}),
        None => json!({"message": {
            "token": token,
            "data": {"w": "1"},
            "android": {"priority": "HIGH", "ttl": "3600s", "collapse_key": "magnup"}
        }}),
    };
    let r = g.http.post(format!("{}/v1/projects/{project}/messages:send", g.fcm_base)).bearer_auth(access).json(&msg).send().await;
    match r {
        Ok(r) if r.status().is_success() => (StatusCode::OK, Json(json!({}))),
        Ok(r) => {
            let status = r.status();
            let v: Value = r.json().await.unwrap_or(Value::Null);
            let detail = v.pointer("/error/details/0/errorCode").and_then(Value::as_str).unwrap_or("");
            let gone = status == reqwest::StatusCode::NOT_FOUND || detail == "UNREGISTERED" || (status == reqwest::StatusCode::BAD_REQUEST && detail == "INVALID_ARGUMENT");
            if gone {
                (StatusCode::GONE, Json(json!({"error": "gone"})))
            } else {
                tracing::warn!("fcm {status}: {v}");
                if status == reqwest::StatusCode::UNAUTHORIZED {
                    *g.access.lock().await = None;
                }
                (StatusCode::BAD_GATEWAY, Json(json!({"error": "fcm"})))
            }
        }
        Err(e) => {
            tracing::warn!("fcm: {e}");
            (StatusCode::BAD_GATEWAY, Json(json!({"error": "fcm"})))
        }
    }
}

impl Gate {
    /// A WNS access token, cached until five minutes before it runs out.
    async fn wns_token(&self, fresh: bool) -> Result<String, String> {
        let acc = self.wns.as_ref().ok_or("WNS kimlik bilgileri yüklenmedi")?;
        let mut cache = self.wns_access.lock().await;
        if !fresh {
            if let Some((t, until)) = cache.as_ref() {
                if Instant::now() < *until {
                    return Ok(t.clone());
                }
            }
        }
        let (t, until) = wns::fetch_token(&self.http, acc).await?;
        *cache = Some((t.clone(), until));
        Ok(t)
    }
}

/// Sends one WNS request (a toast, or the removal of a call's toast); on 401 the token is
/// fetched again and the request tried once more.
async fn wake_wns(g: &Gate, channel: &str, call: Option<(serde_json::Map<String, Value>, String)>, lang: &str, server: &str, server_name: &str) -> (StatusCode, Json<Value>) {
    if g.wns.is_none() {
        return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({"error": "wns"})));
    }
    let Some(url) = wns::target(channel, g.wns_base.as_deref()) else {
        return (StatusCode::BAD_REQUEST, Json(json!({"error": "token"})));
    };
    // The call's own `server` names its toast (the same for the ring and its end).
    enum Req {
        Toast { xml: String, tag: String, group: &'static str, ttl: u32 },
        Remove { tag: String },
    }
    let req = match &call {
        Some((data, id)) => {
            let srv = data.get("server").and_then(Value::as_str).unwrap_or(server);
            let tag = wns::tag("c", &[srv, id]);
            if data.get("type").and_then(Value::as_str) == Some("call_end") {
                Req::Remove { tag }
            } else {
                Req::Toast { xml: wns::call_toast(lang, data), tag, group: "call", ttl: 60 }
            }
        }
        None => Req::Toast { xml: wns::message_toast(lang, server, server_name), tag: wns::tag("m", &[server]), group: "msg", ttl: 3600 },
    };
    let mut fresh = false;
    loop {
        let access = match g.wns_token(fresh).await {
            Ok(t) => t,
            Err(e) => {
                tracing::error!("{e}");
                return (StatusCode::BAD_GATEWAY, Json(json!({"error": "wns"})));
            }
        };
        let r = match &req {
            Req::Toast { xml, tag, group, ttl } => g
                .http
                .post(url.clone())
                .bearer_auth(&access)
                .header("Content-Type", "text/xml")
                .header("X-WNS-Type", "wns/toast")
                .header("X-WNS-Tag", tag.as_str())
                .header("X-WNS-Group", *group)
                .header("X-WNS-TTL", ttl.to_string())
                .body(xml.clone())
                .send()
                .await,
            Req::Remove { tag } => g.http.delete(url.clone()).bearer_auth(&access).header("X-WNS-Match", format!("type:wns/toast;group=call;tag={tag}")).send().await,
        };
        let r = match r {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("wns {}: {}", wns::redact(channel), e.without_url());
                return (StatusCode::BAD_GATEWAY, Json(json!({"error": "wns"})));
            }
        };
        let status = r.status();
        if status.is_success() {
            return (StatusCode::OK, Json(json!({})));
        }
        match status.as_u16() {
            401 if !fresh => {
                fresh = true;
                continue;
            }
            // The channel expired or the app was removed: the server forgets it.
            404 | 410 => return (StatusCode::GONE, Json(json!({"error": "gone"}))),
            // WNS throttles this channel.
            406 => return (StatusCode::TOO_MANY_REQUESTS, Json(json!({"error": "rate"}))),
            _ => {
                let desc = r.headers().get("x-wns-error-description").and_then(|v| v.to_str().ok()).unwrap_or("").chars().take(200).collect::<String>();
                tracing::warn!("wns {} {status} {desc}", wns::redact(channel));
                if status == reqwest::StatusCode::UNAUTHORIZED {
                    *g.wns_access.lock().await = None;
                }
                return (StatusCode::BAD_GATEWAY, Json(json!({"error": "wns"})));
            }
        }
    }
}

async fn status(State(g): State<Arc<Gate>>) -> Json<Value> {
    Json(json!({"fcm": g.account.is_some(), "wns": g.wns.is_some(), "version": env!("CARGO_PKG_VERSION")}))
}

fn app(g: Arc<Gate>) -> Router {
    Router::new()
        .route("/v1/wake", post(wake))
        .route("/", get(|| async { "magnup-push: Magnup telefon ve Windows bildirimleri için ağ geçidi (mesaj içeriği taşımaz; gelen aramada yalnızca arayanın adı geçer). https://magnup.com\n" }))
        // The status page on magnup.com checks this from the visitor's browser (karar 0060).
        .route("/health", get(|| async { ([(axum::http::header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")], "ok") }))
        // 4.2: what the gateway can deliver; servers show it to the apps ("calls cannot
        // ring on this server's phones": no Firebase key).
        .route("/v1/status", get(status))
        .with_state(g)
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into())).init();
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("magnup-push {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let listen = arg("--listen").unwrap_or_else(|| "127.0.0.1:8090".into());
    let key = arg("--key").unwrap_or_else(|| "/etc/magnup-push/firebase.json".into());
    let account = match load_account(&key) {
        Ok(a) => {
            tracing::info!("Firebase projesi: {}", a.project);
            Some(a)
        }
        Err(e) => {
            eprintln!("magnup-push: {e}");
            std::process::exit(1);
        }
    };
    let wns_path = arg("--wns").unwrap_or_else(|| "/etc/magnup-push/wns.json".into());
    let wns = match wns::load(&wns_path) {
        Ok(Some(a)) => {
            tracing::info!("WNS açık: {}", a.sid);
            Some(a)
        }
        Ok(None) => {
            tracing::info!("WNS kapalı ({wns_path} yok)");
            None
        }
        Err(e) => {
            eprintln!("magnup-push: {e}");
            std::process::exit(1);
        }
    };
    let g = Arc::new(Gate {
        account,
        fcm_base: std::env::var("MAGNUP_PUSH_FCM").unwrap_or_else(|_| "https://fcm.googleapis.com".into()),
        // No redirects: a WNS channel (or an answer from Google) must not send the gateway
        // somewhere else.
        http: reqwest::Client::builder().timeout(Duration::from_secs(10)).redirect(reqwest::redirect::Policy::none()).build().unwrap(),
        access: Default::default(),
        wns,
        wns_base: None,
        wns_access: Default::default(),
        tokens: Default::default(),
        ips: Default::default(),
        calls: Default::default(),
    });
    let l = tokio::net::TcpListener::bind(&listen).await.unwrap_or_else(|e| {
        eprintln!("magnup-push: {listen}: {e}");
        std::process::exit(1);
    });
    tracing::info!("dinliyor: {listen}");
    axum::serve(l, app(g).into_make_service_with_connect_info::<SocketAddr>()).await.unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::extract::Form;

    /// A fake Google: an OAuth endpoint and an FCM endpoint that records messages.
    async fn fake_google() -> (String, Arc<Mutex<Vec<Value>>>) {
        let seen: Arc<Mutex<Vec<Value>>> = Default::default();
        let s2 = seen.clone();
        let r = Router::new()
            .route(
                "/token",
                post(|Form(f): Form<HashMap<String, String>>| async move {
                    assert_eq!(f["grant_type"], "urn:ietf:params:oauth:grant-type:jwt-bearer");
                    assert_eq!(f["assertion"].split('.').count(), 3);
                    Json(json!({"access_token": "erisim-anahtari", "expires_in": 3600}))
                }),
            )
            .route(
                "/v1/projects/{p}/messages:send",
                post(move |headers: HeaderMap, Json(v): Json<Value>| {
                    let seen = s2.clone();
                    async move {
                        assert_eq!(headers["authorization"], "Bearer erisim-anahtari");
                        let tok = v.pointer("/message/token").and_then(Value::as_str).unwrap_or("").to_string();
                        seen.lock().unwrap().push(v);
                        if tok == "silinmis" {
                            (StatusCode::NOT_FOUND, Json(json!({"error": {"details": [{"errorCode": "UNREGISTERED"}]}})))
                        } else {
                            (StatusCode::OK, Json(json!({"name": "ok"})))
                        }
                    }
                }),
            );
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(l, r).await.unwrap() });
        (format!("http://{addr}"), seen)
    }

    #[tokio::test]
    async fn passes_contentless_wakeups_to_fcm() {
        let (google, seen) = fake_google().await;
        let key = rsa::RsaPrivateKey::new(&mut rsa::rand_core::OsRng, 1024).unwrap();
        let g = Arc::new(Gate {
            account: Some(Account { project: "magnup-test".into(), email: "x@y".into(), token_uri: format!("{google}/token"), key: SigningKey::new(key) }),
            fcm_base: google,
            http: reqwest::Client::new(),
            access: Default::default(),
            wns: None,
            wns_base: None,
            wns_access: Default::default(),
            tokens: Default::default(),
            ips: Default::default(),
            calls: Default::default(),
        });
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(l, app(g).into_make_service_with_connect_info::<SocketAddr>()).await.unwrap() });
        let c = reqwest::Client::new();
        let url = format!("http://{addr}/v1/wake");
        let send = |t: &str| c.post(&url).json(&json!({"token": t})).send();

        assert_eq!(send("tel-1").await.unwrap().status(), 200);
        let m = seen.lock().unwrap()[0].clone();
        assert_eq!(m["message"]["data"], json!({"w": "1"}), "no content");
        assert!(m["message"].get("notification").is_none());
        assert_eq!(send("tel-1").await.unwrap().status(), 429, "too soon for the same phone");
        assert_eq!(send("silinmis").await.unwrap().status(), 410);
        assert_eq!(send("").await.unwrap().status(), 400);

        // A call (4.0): passed on with its data, even right after a wake-up, then its end.
        let ring = json!({"type": "call", "call_id": "7", "from": "ayse", "from_name": "Ayşe", "video": "false", "server": "https://ornek.com"});
        let r = c.post(&url).json(&json!({"token": "tel-1", "call": ring})).send().await.unwrap();
        assert_eq!(r.status(), 200);
        let m = seen.lock().unwrap().last().unwrap().clone();
        assert_eq!(m["message"]["data"]["from"], "ayse");
        assert_eq!(m["message"]["android"]["collapse_key"], "call7");
        assert_eq!(m["message"]["android"]["ttl"], "60s");
        let end = json!({"type": "call_end", "call_id": "7", "reason": "cancelled"});
        assert_eq!(c.post(&url).json(&json!({"token": "tel-1", "call": end})).send().await.unwrap().status(), 200);
        // Unknown keys, other types and non-string values are refused.
        let bad = json!({"type": "call", "call_id": "7", "text": "merhaba"});
        assert_eq!(c.post(&url).json(&json!({"token": "tel-1", "call": bad})).send().await.unwrap().status(), 400);
        let bad = json!({"type": "message", "call_id": "7"});
        assert_eq!(c.post(&url).json(&json!({"token": "tel-1", "call": bad})).send().await.unwrap().status(), 400);
        let bad = json!({"type": "call", "call_id": 7});
        assert_eq!(c.post(&url).json(&json!({"token": "tel-1", "call": bad})).send().await.unwrap().status(), 400);
        // 4.1: the authenticated field passes on unchanged.
        let ring = json!({"type": "call", "call_id": "8", "from": "ayse", "video": "false", "server": "https://ornek.com", "mac": "fUA-yBLZ5WuUnk8nmSBCRkI3vCldkj7pnaROXoQBrew"});
        assert_eq!(c.post(&url).json(&json!({"token": "tel-1", "call": ring})).send().await.unwrap().status(), 200);
        let m = seen.lock().unwrap().last().unwrap().clone();
        assert_eq!(m["message"]["data"]["mac"], "fUA-yBLZ5WuUnk8nmSBCRkI3vCldkj7pnaROXoQBrew");
    }

    /// A fake WNS: the OAuth endpoint (client credentials) and channels that record what
    /// they get. `/gone` answers 410, `/expired` answers 401 once (a stale token).
    async fn fake_wns() -> (String, Arc<Mutex<Vec<(String, HeaderMap, String)>>>, Arc<Mutex<u32>>) {
        use axum::http::Method;
        let seen: Arc<Mutex<Vec<(String, HeaderMap, String)>>> = Default::default();
        let tokens: Arc<Mutex<u32>> = Default::default();
        let (s2, t2) = (seen.clone(), tokens.clone());
        let r = Router::new()
            .route(
                "/accesstoken.srf",
                post(move |Form(f): Form<HashMap<String, String>>| {
                    let t2 = t2.clone();
                    async move {
                        assert_eq!(f["grant_type"], "client_credentials");
                        assert_eq!(f["client_id"], "ms-app://S-1-15-2-9");
                        assert_eq!(f["scope"], "notify.windows.com");
                        if f["client_secret"] != "wns-gizli" {
                            return (StatusCode::BAD_REQUEST, Json(json!({"error": "invalid_client"})));
                        }
                        let mut n = t2.lock().unwrap();
                        *n += 1;
                        (StatusCode::OK, Json(json!({"access_token": format!("wns-erisim-{n}"), "token_type": "bearer", "expires_in": 86400})))
                    }
                }),
            )
            .fallback(move |method: Method, uri: axum::http::Uri, headers: HeaderMap, body: String| {
                let s2 = s2.clone();
                async move {
                    let auth = headers.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
                    let path = uri.path().to_string();
                    let first = !s2.lock().unwrap().iter().any(|(p, _, _)| p.ends_with("/expired"));
                    s2.lock().unwrap().push((format!("{method} {path}"), headers, body));
                    if path == "/gone" {
                        StatusCode::GONE
                    } else if (path == "/expired" && first) || !auth.starts_with("Bearer wns-erisim-") {
                        StatusCode::UNAUTHORIZED
                    } else {
                        StatusCode::OK
                    }
                }
            });
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(l, r).await.unwrap() });
        (format!("http://{addr}"), seen, tokens)
    }

    #[tokio::test]
    async fn windows_toasts_through_wns() {
        let (wns_url, seen, tokens) = fake_wns().await;
        let mut g = gate();
        g.wns = Some(wns::WnsAccount { sid: "ms-app://S-1-15-2-9".into(), secret: "wns-gizli".into(), token_uri: format!("{wns_url}/accesstoken.srf"), scope: wns::DEFAULT_SCOPE.into() });
        g.wns_base = Some(wns_url.clone());
        let g = Arc::new(g);
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(l, app(g).into_make_service_with_connect_info::<SocketAddr>()).await.unwrap() });
        let c = reqwest::Client::new();
        let url = format!("http://{addr}/v1/wake");
        let ch = "https://wns2-db5p.notify.windows.com/w/?token=AwYAAAB";

        // A message: a content-free toast in the account's language, tagged per server.
        let r = c.post(&url).json(&json!({"token": ch, "kind": "wns", "lang": "tr", "server": "https://ornek.com", "server_name": "Örnek"})).send().await.unwrap();
        assert_eq!(r.status(), 200);
        {
            let s = seen.lock().unwrap();
            let (what, h, body) = s.last().unwrap();
            assert_eq!(what, "POST /w/");
            assert_eq!(h["x-wns-type"], "wns/toast");
            assert_eq!(h["content-type"], "text/xml");
            assert_eq!(h["x-wns-group"], "msg");
            assert_eq!(h["x-wns-tag"].to_str().unwrap(), wns::tag("m", &["https://ornek.com"]));
            assert_eq!(h["authorization"], "Bearer wns-erisim-1");
            assert!(body.contains("<text>Yeni mesaj</text>") && body.contains("<text>Örnek</text>"), "{body}");
        }
        assert_eq!(c.post(&url).json(&json!({"token": ch, "kind": "wns"})).send().await.unwrap().status(), 429, "same gap as FCM");

        // Only WNS hosts; other kinds and odd fields are refused before anything is sent.
        let n = seen.lock().unwrap().len();
        for bad in [
            json!({"token": "https://evil.example/w/?token=x", "kind": "wns"}),
            json!({"token": "http://db5p.notify.windows.com/w/", "kind": "wns"}),
            json!({"token": ch, "kind": "apns"}),
            json!({"token": ch, "kind": "wns", "lang": "tr\"><x"}),
            json!({"token": ch, "kind": "wns", "server": "file:///etc/passwd"}),
            json!({"token": ch, "kind": "wns", "server_name": 5}),
        ] {
            assert_eq!(c.post(&url).json(&bad).send().await.unwrap().status(), 400, "{bad}");
        }
        assert_eq!(seen.lock().unwrap().len(), n);

        // A call: an incoming-call toast whose buttons carry the call and its mac.
        let ring = json!({"type": "call", "call_id": "7", "from": "ayse", "from_name": "Ayşe", "video": "false", "server": "https://ornek.com", "mac": "fUA-yBLZ5WuUnk8nmSBCRkI3vCldkj7pnaROXoQBrew"});
        assert_eq!(c.post(&url).json(&json!({"token": ch, "kind": "wns", "lang": "en", "call": ring})).send().await.unwrap().status(), 200);
        let call_tag = wns::tag("c", &["https://ornek.com", "7"]);
        {
            let s = seen.lock().unwrap();
            let (_, h, body) = s.last().unwrap();
            assert_eq!(h["x-wns-group"], "call");
            assert_eq!(h["x-wns-tag"].to_str().unwrap(), call_tag);
            assert_eq!(h["x-wns-ttl"], "60");
            assert!(body.contains(r#"scenario="incomingCall""#) && body.contains("<text>Ayşe</text>") && body.contains("Voice call"), "{body}");
            assert!(body.contains("mac=fUA-yBLZ5WuUnk8nmSBCRkI3vCldkj7pnaROXoQBrew&amp;action=answer"), "{body}");
        }
        // Its end takes the toast away.
        let end = json!({"type": "call_end", "call_id": "7", "reason": "cancelled", "server": "https://ornek.com", "mac": "4aMDNuF_twM9lRJApA8Q2BtzxCz672gSwLeJfcxVlHU"});
        assert_eq!(c.post(&url).json(&json!({"token": ch, "kind": "wns", "call": end})).send().await.unwrap().status(), 200);
        {
            let s = seen.lock().unwrap();
            let (what, h, _) = s.last().unwrap();
            assert_eq!(what, "DELETE /w/");
            assert_eq!(h["x-wns-match"].to_str().unwrap(), format!("type:wns/toast;group=call;tag={call_tag}"));
        }
        assert_eq!(*tokens.lock().unwrap(), 1, "the token is cached");

        // A stale token: fetched again and the toast sent once more.
        let expired = "https://db5p.notify.windows.com/expired";
        assert_eq!(c.post(&url).json(&json!({"token": expired, "kind": "wns"})).send().await.unwrap().status(), 200);
        assert_eq!(*tokens.lock().unwrap(), 2);
        // A channel that is gone: 410, the server forgets it.
        assert_eq!(c.post(&url).json(&json!({"token": "https://db5p.notify.windows.com/gone", "kind": "wns"})).send().await.unwrap().status(), 410);
    }

    #[tokio::test]
    async fn wns_off_without_credentials() {
        let g = Arc::new(gate());
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(l, app(g).into_make_service_with_connect_info::<SocketAddr>()).await.unwrap() });
        let r = reqwest::Client::new().post(format!("http://{addr}/v1/wake")).json(&json!({"token": "https://a.notify.windows.com/?t=1", "kind": "wns"})).send().await.unwrap();
        assert_eq!(r.status(), 503);
    }

    /// 4.2: without a Firebase key a phone wake-up is 503 `fcm` (the server tells the apps
    /// that call pushes cannot ring), and `/v1/status` says what the gateway can deliver.
    #[tokio::test]
    async fn status_and_fcm_off_without_a_key() {
        let g = Arc::new(gate());
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(l, app(g).into_make_service_with_connect_info::<SocketAddr>()).await.unwrap() });
        let c = reqwest::Client::new();
        let r = c.post(format!("http://{addr}/v1/wake")).json(&json!({"token": "fcm-telefon"})).send().await.unwrap();
        assert_eq!(r.status(), 503);
        assert_eq!(r.json::<Value>().await.unwrap()["error"], "fcm");
        let st: Value = c.get(format!("http://{addr}/v1/status")).send().await.unwrap().json().await.unwrap();
        assert_eq!(st["fcm"], false);
        assert_eq!(st["wns"], false);
        assert!(st["version"].is_string());
    }

    fn gate() -> Gate {
        Gate {
            account: None,
            fcm_base: String::new(),
            http: reqwest::Client::new(),
            access: Default::default(),
            wns: None,
            wns_base: None,
            wns_access: Default::default(),
            tokens: Default::default(),
            ips: Default::default(),
            calls: Default::default(),
        }
    }

    /// The tables stay bounded: tokens are kept as hashes, and a table full of live entries
    /// refuses new ones instead of growing.
    #[test]
    fn rate_tables_are_bounded() {
        let g = gate();
        let long = "x".repeat(4000);
        assert!(g.allow_token(&long));
        assert!(!g.allow_token(&long));
        {
            let mut t = g.tokens.lock().unwrap();
            let now = Instant::now();
            for i in 0..MAX_TRACKED as u32 {
                let mut k = [1u8; 32];
                k[..4].copy_from_slice(&i.to_be_bytes());
                t.map.insert(k, now);
            }
        }
        assert!(!g.allow_token("yeni-telefon"), "full of live entries");
        assert!(g.tokens.lock().unwrap().map.len() <= MAX_TRACKED + 1);
        // An IPv6 /64 counts as one address.
        let a: IpAddr = "2001:db8:1:2::1".parse().unwrap();
        let b: IpAddr = "2001:db8:1:2:ffff::9".parse().unwrap();
        assert_eq!(ip_key(a), ip_key(b));
        for _ in 0..PER_IP_PER_MIN {
            assert!(g.allow_ip(a));
        }
        assert!(!g.allow_ip(b));
    }

    /// Behind the local proxy the address it appended counts, not the caller's own entry.
    #[test]
    fn forwarded_address_from_the_right() {
        let mut h = HeaderMap::new();
        h.insert("x-forwarded-for", "1.2.3.4, 203.0.113.7".parse().unwrap());
        let local: SocketAddr = "127.0.0.1:5000".parse().unwrap();
        assert_eq!(client_ip(local, &h), "203.0.113.7".parse::<IpAddr>().unwrap());
        let outside: SocketAddr = "198.51.100.1:5000".parse().unwrap();
        assert_eq!(client_ip(outside, &h), "198.51.100.1".parse::<IpAddr>().unwrap());
    }
}
