//! Server discovery (karar 0048 §D): the central list of public Magnup servers, and how a
//! server gets on it.
//!
//! **Directory side** — a magnupd with `[directory] enabled = true` (chat.magnup.com):
//!
//! * `GET  /api/directory` — the list: `q`, `category`, `lang`, `sort` (`popular` | `members`
//!   | `new`), `page`, `per`; open to everyone (CORS `*`)
//! * `POST /api/directory/challenge {host}` — a one-time token for proving the address
//! * `POST /api/directory/announce {host, token, listing}` — the directory reads
//!   `https://<host>/api/directory-proof`; when it shows sha256(token), the entry is created
//!   (or taken over) and a secret key returned
//! * `POST /api/directory/heartbeat` and `/remove` — signed with the key:
//!   `X-Magnup-Signature: t=<ms>,s=<hex HMAC-SHA256(key, "<t>.<body>")>`
//! * `POST /api/directory/report {host, reason, note}` — anyone, ten an hour per address
//!
//! Entries not heard from for three hours drop out of the list; after 30 days they are
//! deleted. Directory admins hide or ban entries in the panel (Keşif).
//!
//! **Listing side** — every server: Yönetim → Keşif turns it on; [`sync`] runs at once and
//! hourly from the minute jobs.

use crate::util::now_ms;
use crate::App;
use axum::body::Bytes;
use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use hmac::{Hmac, Mac};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::Sha256;
use std::sync::Arc;

use super::{load, save, CATEGORIES, LANGUAGES};

/// Missing heartbeats for this long: out of the list.
pub const STALE_MS: i64 = 3 * 3_600_000;
/// Not heard from for this long: deleted.
const FORGET_MS: i64 = 30 * 86_400_000;
const CHALLENGE_MS: i64 = 10 * 60_000;
/// Outstanding registration tokens kept per host (the newest ones).
const CHALLENGES_PER_HOST: i64 = 8;
/// Reports waiting for the directory operator, in all.
const MAX_OPEN_REPORTS: i64 = 5000;
/// Reports about one server per hour, from everyone.
const REPORTS_PER_HOST_HOUR: i64 = 50;
const MAX_TAGS: usize = 8;

/// `msg` is a deferred text (crate::i18n): `error` is rendered in the asker's language, and
/// `key`/`args` let another Magnup server (the panel of a listed server) word it in its own.
fn fail(status: StatusCode, code: &str, msg: &str) -> Response {
    let (key, args) = crate::i18n::decode(msg).map(|(k, a)| (Some(k), a)).unwrap_or((None, None));
    let mut r = (status, Json(json!({"error": msg, "code": code, "key": key, "args": args}))).into_response();
    open_cors(r.headers_mut());
    r
}

fn ok(v: Value) -> Response {
    let mut r = Json(v).into_response();
    open_cors(r.headers_mut());
    r
}

fn open_cors(h: &mut HeaderMap) {
    h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    h.insert(header::ACCESS_CONTROL_ALLOW_METHODS, HeaderValue::from_static("GET, POST, OPTIONS"));
    h.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, HeaderValue::from_static("content-type, x-magnup-signature"));
}

fn enabled(app: &App) -> Result<(), Response> {
    if app.cfg.directory.enabled {
        Ok(())
    } else {
        Err(fail(StatusCode::NOT_FOUND, "not_directory", &tx!("directory.err.not_directory")))
    }
}

/// `chat.ornek.com` or `chat.ornek.com:8443` (lower case), or None.
pub fn clean_host(h: &str) -> Option<String> {
    let h = h.trim().trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/').to_lowercase();
    let (name, port) = match h.rsplit_once(':') {
        Some((n, p)) if p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty() && p.len() <= 5 => (n.to_string(), Some(p.to_string())),
        _ => (h.clone(), None),
    };
    let ok_name = name.len() <= 253
        && !name.is_empty()
        && name.split('.').all(|p| !p.is_empty() && p.len() <= 63 && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
    // The default port is not part of the name: "host:443" is "host".
    let port = port.filter(|p| p.trim_start_matches('0') != "443");
    ok_name.then(|| match port {
        Some(p) => format!("{name}:{p}"),
        None => name,
    })
}

/// The name part of a cleaned host (without its port).
fn host_name(host: &str) -> &str {
    host.rsplit_once(':').map(|(n, _)| n).unwrap_or(host)
}

fn base_of(app: &App, host: &str) -> String {
    format!("{}://{host}", if app.cfg.directory.allow_http { "http" } else { "https" })
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("magnupd/", env!("CARGO_PKG_VERSION"), " (directory)"))
        .build()
        .unwrap_or_default()
}

/// A client for reading a listed server: its address must not be on a private network
/// (unless `allow_http`, which is for tests and closed networks), and the connection goes
/// to the addresses that were checked. Without this anyone could make the directory probe
/// its own network (`host: "127.0.0.1:6379"`).
async fn listed_client(app: &App, host: &str) -> Result<reqwest::Client, String> {
    if app.cfg.directory.allow_http {
        return Ok(client());
    }
    let (name, port) = match host.rsplit_once(':') {
        Some((n, p)) => (n, p.parse::<u16>().map_err(|_| tx!("directory.err.host_invalid", host = host))?),
        None => (host, 443),
    };
    let addrs: Vec<std::net::SocketAddr> = tokio::net::lookup_host((name, port))
        .await
        .map_err(|_| tx!("directory.err.host_not_found", host = host))?
        .collect();
    if addrs.is_empty() || addrs.iter().any(|a| crate::api::store::private_ip(a.ip())) {
        return Err(tx!("directory.err.host_private", host = host));
    }
    let mut b = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("magnupd/", env!("CARGO_PKG_VERSION"), " (directory)"));
    if name.parse::<std::net::IpAddr>().is_err() {
        b = b.resolve_to_addrs(name, &addrs);
    }
    b.build().map_err(|e| e.to_string())
}

/// Reads a JSON answer of a listed server, at most 256 KiB (it is someone else's server).
async fn small_json(mut r: reqwest::Response) -> Option<Value> {
    let mut body = Vec::new();
    while let Some(chunk) = r.chunk().await.ok()? {
        body.extend_from_slice(&chunk);
        if body.len() > 256 * 1024 {
            return None;
        }
    }
    clean(serde_json::from_slice(&body).ok()?)
}

/// JSON from another server, without server-text markers (crate::i18n): its words are
/// shown as they are, never rendered as this server's texts.
fn clean(mut v: Value) -> Option<Value> {
    crate::i18n::sanitize_value(&mut v);
    Some(v)
}

/// The text fields a listing sends.
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
pub struct Listing {
    pub category: String,
    pub languages: Vec<String>,
    pub tags: Vec<String>,
    pub description: String,
    pub members: i64,
    pub online: i64,
}

impl Listing {
    fn clean(mut self) -> Listing {
        if !CATEGORIES.iter().any(|c| c.0 == self.category) {
            self.category = "diger".into();
        }
        self.languages.retain(|l| LANGUAGES.iter().any(|x| x.0 == l));
        self.languages.dedup();
        self.languages.truncate(5);
        self.tags = self
            .tags
            .iter()
            .map(|t| t.trim().trim_start_matches('#').chars().take(24).collect::<String>().to_lowercase())
            .filter(|t| !t.is_empty())
            .fold(Vec::<String>::new(), |mut v, t| {
                if !v.contains(&t) {
                    v.push(t);
                }
                v
            });
        self.tags.truncate(MAX_TAGS);
        self.description = self.description.trim().chars().take(300).collect();
        self.members = self.members.clamp(0, 10_000_000);
        self.online = self.online.clamp(0, self.members.max(0));
        self
    }
}

// ------------------------------------------------------------------ directory: the list

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct ListQuery {
    q: String,
    category: String,
    lang: String,
    sort: String,
    page: i64,
    per: i64,
}

fn fold(s: &str) -> String {
    super::fold_leet(s).split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn entry_json(c: &Connection, host: &str, admin: bool) -> rusqlite::Result<Option<Value>> {
    c.query_row(
        "SELECT host, name, description, category, languages, tags, icon, banner, color, members, online, version, registration,
                first_seen, last_seen, hidden, banned, note, featured FROM directory_servers WHERE host = ?1",
        [host],
        |r| {
            let category: String = r.get(3)?;
            let mut v = json!({
                "host": r.get::<_, String>(0)?,
                "name": r.get::<_, String>(1)?,
                "description": r.get::<_, String>(2)?,
                "category": category,
                "category_name": CATEGORIES.iter().find(|x| x.0 == category).map(|x| tx!(x.1)).unwrap_or_else(|| tx!("directory.category.diger")),
                "languages": serde_json::from_str::<Value>(&r.get::<_, String>(4)?).unwrap_or(json!([])),
                "tags": serde_json::from_str::<Value>(&r.get::<_, String>(5)?).unwrap_or(json!([])),
                "icon": r.get::<_, Option<String>>(6)?,
                "banner": r.get::<_, Option<String>>(7)?,
                "color": r.get::<_, Option<String>>(8)?,
                "members": r.get::<_, i64>(9)?,
                "online": r.get::<_, i64>(10)?,
                "version": r.get::<_, String>(11)?,
                "registration": r.get::<_, String>(12)?,
                "listed_since": r.get::<_, i64>(13)?,
                "last_seen": r.get::<_, i64>(14)?,
                "featured": r.get::<_, i64>(18)? != 0,
            });
            if admin {
                v["hidden"] = json!(r.get::<_, i64>(15)? != 0);
                v["banned"] = json!(r.get::<_, i64>(16)? != 0);
                v["note"] = json!(r.get::<_, String>(17)?);
                v["stale"] = json!(r.get::<_, i64>(14)? < now_ms() - STALE_MS);
            }
            Ok(v)
        },
    )
    .optional()
}

/// host, name, description, category, languages, tags, members, online, first_seen, featured
type Row = (String, String, String, String, String, String, i64, i64, i64, i64);

pub async fn list(State(app): State<Arc<App>>, Query(q): Query<ListQuery>) -> Response {
    if let Err(e) = enabled(&app) {
        return e;
    }
    let per = if q.per <= 0 { 24 } else { q.per.min(60) };
    let page = q.page.max(1);
    let c = app.db.lock().unwrap();
    let since = now_ms() - STALE_MS;
    let rows: Vec<Row> = match c
        .prepare(
            "SELECT host, name, description, category, languages, tags, members, online, first_seen, featured
             FROM directory_servers WHERE hidden = 0 AND banned = 0 AND last_seen >= ?1",
        )
        .and_then(|mut st| st.query_map([since], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?)))?.collect())
    {
        Ok(v) => v,
        Err(e) => {
            tracing::error!("dizin: {e}");
            return fail(StatusCode::INTERNAL_SERVER_ERROR, "internal", &tx!("directory.err.read"));
        }
    };
    let mut counts: std::collections::BTreeMap<String, i64> = Default::default();
    for r in &rows {
        *counts.entry(r.3.clone()).or_default() += 1;
    }
    let needle = fold(&q.q);
    let mut hits: Vec<_> = rows
        .into_iter()
        .filter(|r| q.category.is_empty() || r.3 == q.category)
        .filter(|r| q.lang.is_empty() || r.4.contains(&format!("\"{}\"", q.lang)))
        .filter(|r| needle.is_empty() || fold(&format!("{} {} {} {}", r.0, r.1, r.2, r.5)).contains(&needle))
        .collect();
    match q.sort.as_str() {
        "members" => hits.sort_by(|a, b| b.6.cmp(&a.6).then(b.7.cmp(&a.7))),
        "new" => hits.sort_by_key(|r| std::cmp::Reverse(r.8)),
        _ => hits.sort_by(|a, b| b.9.cmp(&a.9).then(b.7.cmp(&a.7)).then(b.6.cmp(&a.6))),
    }
    let total = hits.len() as i64;
    let mut servers = Vec::new();
    for r in hits.iter().skip(((page - 1) * per) as usize).take(per as usize) {
        if let Ok(Some(v)) = entry_json(&c, &r.0, false) {
            servers.push(v);
        }
    }
    ok(json!({
        "servers": servers, "total": total, "page": page, "per": per,
        "categories": CATEGORIES.iter().map(|(k, n)| json!({"key": k, "name": tx!(n), "count": counts.get(*k).copied().unwrap_or(0)})).collect::<Vec<_>>(),
        "languages": LANGUAGES.iter().map(|(k, n)| json!({"key": k, "name": tx!(n)})).collect::<Vec<_>>(),
    }))
}

pub async fn preflight() -> Response {
    let mut r = StatusCode::NO_CONTENT.into_response();
    open_cors(r.headers_mut());
    r
}

// ------------------------------------------------------------------ directory: registration

#[derive(Deserialize)]
pub struct ChallengeReq {
    host: String,
}

pub async fn challenge(State(app): State<Arc<App>>, headers: HeaderMap, ext: axum::http::Extensions, Json(req): Json<ChallengeReq>) -> Response {
    if let Err(e) = enabled(&app) {
        return e;
    }
    // Registration is rare: 20 tokens an hour per address is plenty, and stops anyone
    // from filling the table or overwriting other hosts' tokens over and over.
    let ip = crate::util::addr_key(&crate::util::client_ip(&headers, &ext).unwrap_or_default());
    if !crate::util::ip_allow("dir-challenge", &ip, 20, 3_600_000) {
        return fail(StatusCode::TOO_MANY_REQUESTS, "rate_limited", &tx!("directory.err.rate_limited"));
    }
    let Some(host) = clean_host(&req.host) else { return fail(StatusCode::BAD_REQUEST, "bad_host", &tx!("directory.err.bad_host")) };
    let token = crate::util::new_token();
    let c = app.db.lock().unwrap();
    let _ = c.execute("DELETE FROM directory_challenges WHERE expires < ?1", [now_ms()]);
    let n: i64 = c.query_row("SELECT COUNT(*) FROM directory_challenges", [], |r| r.get(0)).unwrap_or(0);
    if n > 5000 {
        return fail(StatusCode::TOO_MANY_REQUESTS, "busy", &tx!("directory.err.busy"));
    }
    // Several tokens may be outstanding for one host (rows are keyed "<host> <token>"): a
    // new request does not cancel the one the real server is answering. Only the newest
    // CHALLENGES_PER_HOST are kept.
    let _ = c.execute(
        "DELETE FROM directory_challenges WHERE substr(host, 1, length(?1) + 1) = ?1 || ' ' AND host NOT IN
             (SELECT host FROM directory_challenges WHERE substr(host, 1, length(?1) + 1) = ?1 || ' ' ORDER BY expires DESC LIMIT ?2)",
        params![host, CHALLENGES_PER_HOST - 1],
    );
    if let Err(e) = c.execute(
        "INSERT INTO directory_challenges (host, token, expires) VALUES (?1, ?2, ?3)",
        params![format!("{host} {token}"), token, now_ms() + CHALLENGE_MS],
    ) {
        tracing::error!("dizin: {e}");
        return fail(StatusCode::INTERNAL_SERVER_ERROR, "internal", &tx!("directory.err.write", detail = e.to_string()));
    }
    ok(json!({"token": token, "expires": now_ms() + CHALLENGE_MS}))
}

#[derive(Deserialize)]
pub struct AnnounceReq {
    host: String,
    token: String,
    #[serde(default)]
    listing: Listing,
}

/// Reads the listed server's `/api/info`: name, images, colour, version, registration.
async fn fetch_info(app: &App, host: &str) -> Result<Value, String> {
    let base = base_of(app, host);
    let r = listed_client(app, host).await?.get(format!("{base}/api/info")).send().await.map_err(|_| tx!("directory.err.unreachable_host", host = host))?;
    if !r.status().is_success() {
        return Err(tx!("directory.err.info_status", host = host, status = r.status().to_string()));
    }
    let v: Value = small_json(r).await.ok_or_else(|| tx!("directory.err.info_bad", host = host))?;
    if v.get("protocol").and_then(Value::as_str).is_none() {
        return Err(tx!("directory.err.not_magnup", host = host));
    }
    Ok(v)
}

/// Stores what a listing and its `/api/info` say.
fn store(app: &App, c: &Connection, host: &str, info: &Value, l: &Listing, key: Option<&str>) -> rusqlite::Result<()> {
    let base = base_of(app, host);
    let own = |k: &str| info.get(k).and_then(Value::as_str).filter(|u| u.starts_with(&format!("{base}/"))).map(str::to_string);
    let text = |k: &str, max: usize| info.get(k).and_then(Value::as_str).unwrap_or("").trim().chars().take(max).collect::<String>();
    let name = {
        let n = text("name", 60);
        if n.is_empty() { host.to_string() } else { n }
    };
    let description = if l.description.is_empty() { text("description", 300) } else { l.description.clone() };
    let color = info.get("color").and_then(Value::as_str).filter(|c| crate::settings::Brand::color_ok(c)).map(str::to_string);
    let now = now_ms();
    let langs = serde_json::to_string(&l.languages).unwrap_or_default();
    let tags = serde_json::to_string(&l.tags).unwrap_or_default();
    let (version, registration) = (text("version", 20), text("registration", 10));
    match key {
        // A new or taken-over entry gets a new key. Whoever registers again starts afresh:
        // the directory's own marks (featured, note, listed since) are not passed on.
        Some(key) => c.execute(
            "INSERT INTO directory_servers (host, key, name, description, category, languages, tags, icon, banner, color, members, online,
                 version, registration, first_seen, last_seen)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?15)
             ON CONFLICT(host) DO UPDATE SET key = ?2, name = ?3, description = ?4, category = ?5, languages = ?6, tags = ?7,
                 icon = ?8, banner = ?9, color = ?10, members = ?11, online = ?12, version = ?13, registration = ?14, last_seen = ?15,
                 featured = 0, note = '', first_seen = ?15",
            params![host, key, name, description, l.category, langs, tags, own("icon"), own("banner"), color, l.members, l.online, version, registration, now],
        )?,
        None => c.execute(
            "UPDATE directory_servers SET name = ?2, description = ?3, category = ?4, languages = ?5, tags = ?6, icon = ?7, banner = ?8, color = ?9,
                 members = ?10, online = ?11, version = ?12, registration = ?13, last_seen = ?14 WHERE host = ?1",
            params![host, name, description, l.category, langs, tags, own("icon"), own("banner"), color, l.members, l.online, version, registration, now],
        )?,
    };
    Ok(())
}

pub async fn announce(State(app): State<Arc<App>>, headers: HeaderMap, ext: axum::http::Extensions, Json(req): Json<AnnounceReq>) -> Response {
    if let Err(e) = enabled(&app) {
        return e;
    }
    // Each try makes two requests to the host: 30 tries an hour per address.
    let ip = crate::util::addr_key(&crate::util::client_ip(&headers, &ext).unwrap_or_default());
    if !crate::util::ip_allow("dir-announce", &ip, 30, 3_600_000) {
        return fail(StatusCode::TOO_MANY_REQUESTS, "rate_limited", &tx!("directory.err.rate_limited"));
    }
    let Some(host) = clean_host(&req.host) else { return fail(StatusCode::BAD_REQUEST, "bad_host", &tx!("directory.err.bad_host")) };
    {
        let c = app.db.lock().unwrap();
        // A ban covers the name with any port.
        let banned: bool = c
            .query_row(
                "SELECT 1 FROM directory_servers WHERE banned <> 0 AND (host = ?1 OR host = ?2 OR substr(host, 1, length(?2) + 1) = ?2 || ':') LIMIT 1",
                params![host, host_name(&host)],
                |_| Ok(()),
            )
            .optional()
            .ok()
            .flatten()
            .is_some();
        if banned {
            return fail(StatusCode::FORBIDDEN, "banned", &tx!("directory.err.banned"));
        }
        // A token is good for one try: it is used up here, whatever the outcome.
        let used = !req.token.is_empty()
            && c.execute("DELETE FROM directory_challenges WHERE host = ?1 AND token = ?2 AND expires >= ?3", params![format!("{} {}", host, req.token), req.token, now_ms()]).unwrap_or(0) == 1;
        if !used {
            return fail(StatusCode::FORBIDDEN, "bad_token", &tx!("directory.err.bad_token"));
        }
    }
    // The address must show the token: whoever controls it is the server.
    let proof = async {
        let r = listed_client(&app, &host)
            .await?
            .get(format!("{}/api/directory-proof", base_of(&app, &host)))
            .send()
            .await
            .map_err(|_| tx!("directory.err.unreachable_host", host = host))?;
        let v: Value = small_json(r).await.ok_or_else(|| tx!("directory.err.proof_unreadable", host = host))?;
        Ok::<_, String>(v.get("proof").and_then(Value::as_str).unwrap_or("").to_string())
    }
    .await;
    match proof {
        // The server shows sha256(token), not the token: someone reading the proof page
        // while a server registers cannot announce in its place.
        Ok(t) if t == crate::util::sha256_hex(&req.token) => {}
        Ok(_) => return fail(StatusCode::FORBIDDEN, "proof", &tx!("directory.err.proof")),
        Err(e) => return fail(StatusCode::BAD_GATEWAY, "unreachable", &e),
    }
    let info = match fetch_info(&app, &host).await {
        Ok(v) => v,
        Err(e) => return fail(StatusCode::BAD_GATEWAY, "unreachable", &e),
    };
    let key = crate::util::new_token();
    let c = app.db.lock().unwrap();
    let _ = c.execute("DELETE FROM directory_challenges WHERE substr(host, 1, length(?1) + 1) = ?1 || ' '", [&host]);
    if let Err(e) = store(&app, &c, &host, &info, &req.listing.clone().clean(), Some(&key)) {
        tracing::error!("dizin: {e}");
        return fail(StatusCode::INTERNAL_SERVER_ERROR, "internal", &tx!("directory.err.write", detail = e.to_string()));
    }
    let hidden = c.query_row("SELECT hidden FROM directory_servers WHERE host = ?1", [&host], |r| r.get::<_, i64>(0)).unwrap_or(0) != 0;
    tracing::info!("dizin: {host} listeye eklendi");
    ok(json!({"key": key, "hidden": hidden, "entry": entry_json(&c, &host, false).ok().flatten()}))
}

/// `t=<ms>,s=<hex>` over `"<t>.<body>"` with the entry's key.
pub fn sign(key: &str, t: i64, body: &[u8]) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).expect("any key length");
    mac.update(format!("{t}.").as_bytes());
    mac.update(body);
    let out = mac.finalize().into_bytes();
    format!("t={t},s={}", out.iter().map(|b| format!("{b:02x}")).collect::<String>())
}

/// The host of a correctly signed request, after checking the signature against its key.
fn verify(app: &App, headers: &HeaderMap, body: &[u8]) -> Result<(String, Value), Response> {
    let v: Value = serde_json::from_slice(body).ok().and_then(clean).ok_or_else(|| fail(StatusCode::BAD_REQUEST, "bad_json", &tx!("directory.err.bad_json")))?;
    let host = v.get("host").and_then(Value::as_str).and_then(clean_host).ok_or_else(|| fail(StatusCode::BAD_REQUEST, "bad_host", &tx!("directory.err.bad_host")))?;
    let sig = headers.get("x-magnup-signature").and_then(|h| h.to_str().ok()).unwrap_or("");
    let t: i64 = sig.split(',').find_map(|p| p.strip_prefix("t=")).and_then(|x| x.parse().ok()).unwrap_or(0);
    if (now_ms() - t).abs() > 10 * 60_000 {
        return Err(fail(StatusCode::UNAUTHORIZED, "bad_signature", &tx!("directory.err.signature_time")));
    }
    let key: Option<String> = app.db.lock().unwrap().query_row("SELECT key FROM directory_servers WHERE host = ?1", [&host], |r| r.get(0)).optional().ok().flatten();
    let Some(key) = key else { return Err(fail(StatusCode::NOT_FOUND, "unknown", &tx!("directory.err.unknown"))) };
    // Constant-time comparison through the MAC type.
    let want = sign(&key, t, body);
    let given = sig.as_bytes();
    if want.len() != given.len() || want.bytes().zip(given.iter()).fold(0u8, |a, (x, y)| a | (x ^ y)) != 0 {
        return Err(fail(StatusCode::UNAUTHORIZED, "bad_signature", &tx!("directory.err.bad_signature")));
    }
    Ok((host, v))
}

pub async fn heartbeat(State(app): State<Arc<App>>, headers: HeaderMap, body: Bytes) -> Response {
    if let Err(e) = enabled(&app) {
        return e;
    }
    let (host, v) = match verify(&app, &headers, &body) {
        Ok(x) => x,
        Err(e) => return e,
    };
    let listing: Listing = serde_json::from_value(v.get("listing").cloned().unwrap_or(json!({}))).unwrap_or_default();
    let info = match fetch_info(&app, &host).await {
        Ok(v) => v,
        Err(e) => return fail(StatusCode::BAD_GATEWAY, "unreachable", &e),
    };
    let c = app.db.lock().unwrap();
    if c.query_row("SELECT banned FROM directory_servers WHERE host = ?1", [&host], |r| r.get::<_, i64>(0)).unwrap_or(0) != 0 {
        return fail(StatusCode::FORBIDDEN, "banned", &tx!("directory.err.banned"));
    }
    if let Err(e) = store(&app, &c, &host, &info, &listing.clean(), None) {
        tracing::error!("dizin: {e}");
        return fail(StatusCode::INTERNAL_SERVER_ERROR, "internal", &tx!("directory.err.write", detail = e.to_string()));
    }
    let hidden = c.query_row("SELECT hidden FROM directory_servers WHERE host = ?1", [&host], |r| r.get::<_, i64>(0)).unwrap_or(0) != 0;
    ok(json!({"ok": true, "hidden": hidden, "entry": entry_json(&c, &host, false).ok().flatten()}))
}

pub async fn remove(State(app): State<Arc<App>>, headers: HeaderMap, body: Bytes) -> Response {
    if let Err(e) = enabled(&app) {
        return e;
    }
    let (host, _) = match verify(&app, &headers, &body) {
        Ok(x) => x,
        Err(e) => return e,
    };
    let c = app.db.lock().unwrap();
    // A banned entry stays, so that it cannot come back.
    let _ = c.execute("DELETE FROM directory_servers WHERE host = ?1 AND banned = 0", [&host]);
    tracing::info!("dizin: {host} listeden çıktı");
    ok(json!({"ok": true}))
}

#[derive(Deserialize)]
pub struct ReportReq {
    host: String,
    reason: String,
    #[serde(default)]
    note: String,
}

pub const REPORT_REASONS: &[(&str, &str)] = &[
    ("spam", "directory.reason.spam"),
    ("illegal", "directory.reason.illegal"),
    ("hate", "directory.reason.hate"),
    ("nsfw", "directory.reason.nsfw"),
    ("scam", "directory.reason.scam"),
    ("other", "directory.reason.other"),
];

pub async fn report(State(app): State<Arc<App>>, headers: HeaderMap, ext: axum::http::Extensions, body: Bytes) -> Response {
    if let Err(e) = enabled(&app) {
        return e;
    }
    // A text/plain body too: browsers send that without asking first (no preflight).
    let Some(Ok(req)) = serde_json::from_slice::<Value>(&body).ok().and_then(clean).map(serde_json::from_value::<ReportReq>) else { return fail(StatusCode::BAD_REQUEST, "bad_json", &tx!("directory.err.bad_json")) };
    let Some(host) = clean_host(&req.host) else { return fail(StatusCode::BAD_REQUEST, "bad_host", &tx!("directory.err.bad_host")) };
    if !REPORT_REASONS.iter().any(|r| r.0 == req.reason) {
        return fail(StatusCode::BAD_REQUEST, "bad_reason", &tx!("directory.err.bad_reason"));
    }
    // IPv6 addresses count per /64.
    let ip = crate::util::addr_key(&crate::util::client_ip(&headers, &ext).unwrap_or_default());
    let c = app.db.lock().unwrap();
    let exists: bool = c.query_row("SELECT 1 FROM directory_servers WHERE host = ?1", [&host], |_| Ok(())).optional().ok().flatten().is_some();
    if !exists {
        return fail(StatusCode::NOT_FOUND, "unknown", &tx!("directory.err.unknown"));
    }
    let hour: i64 = c.query_row("SELECT COUNT(*) FROM directory_reports WHERE ip = ?1 AND ts > ?2", params![ip, now_ms() - 3_600_000], |r| r.get(0)).unwrap_or(0);
    if hour >= 10 {
        return fail(StatusCode::TOO_MANY_REQUESTS, "rate_limited", &tx!("directory.err.reports_too_many"));
    }
    // In all: at most MAX_OPEN_REPORTS waiting for the operator, and REPORTS_PER_HOST_HOUR
    // an hour about one server.
    let open: i64 = c.query_row("SELECT COUNT(*) FROM directory_reports WHERE status = 'open'", [], |r| r.get(0)).unwrap_or(0);
    let about: i64 = c.query_row("SELECT COUNT(*) FROM directory_reports WHERE host = ?1 AND ts > ?2", params![host, now_ms() - 3_600_000], |r| r.get(0)).unwrap_or(0);
    if open >= MAX_OPEN_REPORTS || about >= REPORTS_PER_HOST_HOUR {
        return fail(StatusCode::TOO_MANY_REQUESTS, "rate_limited", &tx!("directory.err.reports_too_many"));
    }
    let note: String = req.note.trim().chars().take(1000).collect();
    if let Err(e) = c.execute("INSERT INTO directory_reports (host, reason, note, ip, ts) VALUES (?1, ?2, ?3, ?4, ?5)", params![host, req.reason, note, ip, now_ms()]) {
        tracing::error!("dizin: {e}");
        return fail(StatusCode::INTERNAL_SERVER_ERROR, "internal", &tx!("directory.err.report_save"));
    }
    ok(json!({"ok": true}))
}

/// Hourly: forget old entries, challenges and handled reports.
pub fn prune(c: &Connection) {
    let now = now_ms();
    let _ = c.execute("DELETE FROM directory_servers WHERE last_seen < ?1 AND banned = 0", [now - FORGET_MS]);
    let _ = c.execute("DELETE FROM directory_challenges WHERE expires < ?1", [now]);
    let _ = c.execute("DELETE FROM directory_reports WHERE ts < ?1 AND status <> 'open'", [now - 180 * 86_400_000]);
}

// ------------------------------------------------------------------ listing side

/// `GET /api/directory-proof` on every server: the token the directory asked for, while a
/// registration is under way.
pub async fn proof(State(app): State<Arc<App>>) -> Response {
    let c = app.db.lock().unwrap();
    let v: Option<String> = c.query_row("SELECT value FROM settings WHERE key = 'directory_proof'", [], |r| r.get(0)).optional().ok().flatten();
    let tok = v.and_then(|v| serde_json::from_str::<Value>(&v).ok()).filter(|v| v["expires"].as_i64().unwrap_or(0) > now_ms()).and_then(|v| v["token"].as_str().map(str::to_string));
    Json(json!({"proof": tok.map(|t| crate::util::sha256_hex(&t))})).into_response()
}

fn kv_get(c: &Connection, key: &str) -> Option<Value> {
    c.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get::<_, String>(0)).optional().ok().flatten().and_then(|v| serde_json::from_str(&v).ok())
}

fn kv_set(c: &Connection, key: &str, v: Option<&Value>) {
    let _ = crate::settings::ensure_table(c);
    match v {
        Some(v) => {
            let _ = c.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, v.to_string()],
            );
        }
        None => {
            let _ = c.execute("DELETE FROM settings WHERE key = ?1", [key]);
        }
    }
}

/// This server's address as the directory knows it (no scheme), or why it cannot be listed.
pub fn own_host(app: &App) -> Result<String, String> {
    let url = app.public_url();
    let https = url.starts_with("https://");
    if !https && !app.cfg.directory.listing_allow_http {
        return Err(tx!("directory.err.needs_https"));
    }
    clean_host(&url).ok_or_else(|| tx!("directory.err.own_address"))
}

fn listing_of(app: &App) -> Value {
    let c = app.db.lock().unwrap();
    let d = load(&c).discovery;
    let members: i64 = c
        .query_row("SELECT COUNT(*) FROM users WHERE verified = 1 AND kind = 'user' AND (suspended_until IS NULL OR suspended_until < ?1)", [now_ms()], |r| r.get(0))
        .unwrap_or(0);
    let online = app.hub.online_users().into_iter().filter(|u| crate::db::user_by_id(&c, *u).ok().flatten().is_some_and(|x| x.kind == "user")).count() as i64;
    json!({"category": d.category, "languages": d.languages, "tags": d.tags, "description": d.description, "members": members, "online": online})
}

fn note_result(app: &App, ok: Result<Option<bool>, String>) {
    let c = app.db.lock().unwrap();
    let mut s = load(&c);
    match ok {
        Ok(hidden) => {
            s.discovery.last_ok = Some(now_ms());
            s.discovery.last_error = if hidden == Some(true) { tx!("directory.err.hidden") } else { String::new() };
            if s.discovery.listed_since.is_none() {
                s.discovery.listed_since = Some(now_ms());
            }
        }
        Err(e) => s.discovery.last_error = e,
    }
    let _ = save(&c, &s);
}

/// May the directory sync and the catalog reach addresses on the local network? Development and tests only
/// (`[directory] listing_allow_http` or `[bots] allow_private_hosts`): the directory address
/// is set in the panel, and must not lead into the server's own network.
pub(crate) fn private_ok(app: &App) -> bool {
    app.cfg.directory.listing_allow_http || app.cfg.bots.allow_private_hosts
}

async fn post_json(app: &App, url: &str, body: &Value, sig_key: Option<&str>) -> Result<Value, (u16, String, String)> {
    let raw = body.to_string();
    let http = if private_ok(app) {
        client()
    } else {
        crate::api::store::public_client(url, std::time::Duration::from_secs(8)).await.map_err(|e| (0, "unreachable".to_string(), e))?
    };
    let mut req = http.post(url).header(header::USER_AGENT, concat!("magnupd/", env!("CARGO_PKG_VERSION"), " (directory)")).header(header::CONTENT_TYPE, "application/json").body(raw.clone());
    if let Some(k) = sig_key {
        req = req.header("x-magnup-signature", sign(k, now_ms(), raw.as_bytes()));
    }
    let r = req.send().await.map_err(|e| (0, "unreachable".to_string(), tx!("directory.err.unreachable", detail = e.to_string())))?;
    let status = r.status().as_u16();
    let v: Value = r.json().await.ok().and_then(clean).unwrap_or(json!({}));
    if (200..300).contains(&status) {
        Ok(v)
    } else {
        // A key this server knows: kept as a deferred text, so the panel shows it in its
        // own language; otherwise the directory's words.
        let msg = match v["key"].as_str().filter(|k| crate::i18n::has(k)) {
            Some(k) => crate::i18n::mark(k, v.get("args").filter(|a| a.is_object()).cloned()),
            None => v["error"].as_str().map(str::to_string).unwrap_or_else(|| tx!("directory.err.refused")),
        };
        Err((status, v["code"].as_str().unwrap_or("").to_string(), msg))
    }
}

/// Brings this server's entry in the directory up to date: registers it, sends a
/// heartbeat, or takes it off the list when discovery is off. Returns the outcome for the
/// panel.
pub async fn sync(app: &Arc<App>) -> Result<(), String> {
    let d = load(&app.db.lock().unwrap()).discovery;
    let dir = d.directory_url.trim().trim_end_matches('/').to_string();
    let saved = kv_get(&app.db.lock().unwrap(), "directory_key");
    if !d.enabled {
        if let Some(k) = saved {
            let url = format!("{}/api/directory/remove", k["directory"].as_str().unwrap_or(""));
            let _ = post_json(app, &url, &json!({"host": k["host"]}), k["key"].as_str()).await;
            let c = app.db.lock().unwrap();
            kv_set(&c, "directory_key", None);
            let mut s = load(&c);
            s.discovery.listed_since = None;
            s.discovery.last_error.clear();
            let _ = save(&c, &s);
        }
        return Ok(());
    }
    let result = async {
        let host = own_host(app)?;
        if !dir.starts_with("https://") && !dir.starts_with("http://") {
            return Err(tx!("directory.err.directory_url"));
        }
        let listing = listing_of(app);
        // A key for this directory and address: a heartbeat is enough.
        if let Some(k) = saved.as_ref().filter(|k| k["directory"].as_str() == Some(dir.as_str()) && k["host"].as_str() == Some(host.as_str())) {
            match post_json(app, &format!("{dir}/api/directory/heartbeat"), &json!({"host": host, "listing": listing}), k["key"].as_str()).await {
                Ok(v) => return Ok(v["hidden"].as_bool()),
                Err((_, code, msg)) if code != "unknown" && code != "bad_signature" => return Err(msg),
                Err(_) => {} // Lost: register again.
            }
        }
        let ch = post_json(app, &format!("{dir}/api/directory/challenge"), &json!({"host": host}), None).await.map_err(|e| e.2)?;
        let token = ch["token"].as_str().unwrap_or("").to_string();
        kv_set(&app.db.lock().unwrap(), "directory_proof", Some(&json!({"token": token, "expires": now_ms() + CHALLENGE_MS})));
        let r = post_json(app, &format!("{dir}/api/directory/announce"), &json!({"host": host, "token": token, "listing": listing}), None).await;
        let c = app.db.lock().unwrap();
        kv_set(&c, "directory_proof", None);
        let v = r.map_err(|e| e.2)?;
        kv_set(&c, "directory_key", Some(&json!({"directory": dir, "host": host, "key": v["key"]})));
        Ok(v["hidden"].as_bool())
    }
    .await;
    let out = result.as_ref().map(|_| ()).map_err(Clone::clone);
    if let Err(e) = &out {
        tracing::warn!("dizin: kayıt güncellenemedi: {e}");
    }
    note_result(app, result);
    out
}

/// From the minute jobs (on a blocking thread): hourly sync, and the directory's tidying.
pub fn tick(app: &Arc<App>, minute: u64) {
    if minute % 60 == 2 {
        if app.cfg.directory.enabled {
            prune(&app.db.lock().unwrap());
        }
        let listed = { load(&app.db.lock().unwrap()).discovery.enabled || kv_get(&app.db.lock().unwrap(), "directory_key").is_some() };
        if listed {
            if let (Ok(h), Some(running)) = (tokio::runtime::Handle::try_current(), app.jobs.directory.start()) {
                let a = app.clone();
                h.spawn(async move {
                    let _running = running;
                    // A directory that does not answer must not hold the flag for ever.
                    let _ = tokio::time::timeout(std::time::Duration::from_secs(120), sync(&a)).await;
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_are_cleaned() {
        assert_eq!(clean_host("https://Chat.Ornek.com/").as_deref(), Some("chat.ornek.com"));
        assert_eq!(clean_host("127.0.0.1:18101").as_deref(), Some("127.0.0.1:18101"));
        assert_eq!(clean_host("Chat.Ornek.com:443").as_deref(), Some("chat.ornek.com"));
        assert_eq!(clean_host("chat.ornek.com:0443").as_deref(), Some("chat.ornek.com"));
        assert_eq!(host_name("chat.ornek.com:8443"), "chat.ornek.com");
        assert_eq!(clean_host("a b.com"), None);
        assert_eq!(clean_host("x.com/../y"), None);
        assert_eq!(clean_host(""), None);
    }

    #[test]
    fn signatures() {
        let a = sign("k", 5, b"{}");
        assert!(a.starts_with("t=5,s="));
        assert_ne!(a, sign("k2", 5, b"{}"));
        assert_ne!(a, sign("k", 6, b"{}"));
    }

    #[test]
    fn listings_are_cleaned() {
        let l = Listing { category: "yok".into(), languages: vec!["tr".into(), "xx".into()], tags: vec![" #Oyun ".into(), "oyun".into()], members: 5, online: 9, ..Default::default() }.clean();
        assert_eq!(l.category, "diger");
        assert_eq!(l.languages, vec!["tr"]);
        assert_eq!(l.tags, vec!["oyun"]);
        assert_eq!(l.online, 5);
    }
}
