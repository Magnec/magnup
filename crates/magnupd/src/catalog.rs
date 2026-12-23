//! The community bot catalog (karar 0048 §F), directory side: a magnupd with
//! `[directory] enabled = true` (chat.magnup.com) keeps a list of bots that developers
//! submit; directory admins approve them in the panel (Mağaza → Katalog); every server's
//! panel browses the approved ones and installs them (`admin_store.rs`).
//!
//! * `GET  /api/directory/bots?q=&page=` — approved entries (anyone, CORS `*`)
//! * `GET  /api/directory/bots/{slug}` — one approved entry
//! * `POST /api/directory/bots` — submit `{name, description, homepage, source, author,
//!   permissions, manifest}` → `{slug, status: "pending", edit_key}`; five an hour per address
//! * `POST /api/directory/bots/{slug}` with `X-Magnup-Edit-Key` — change an entry (it goes
//!   back to review)
//!
//! Catalog bots are third-party software: the catalog checks the shape of an entry, not
//! what the bot does.

use crate::api::store::scope_known;
use crate::util::now_ms;
use crate::App;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

/// Entries waiting for review, in all: further submissions wait until some are handled.
const MAX_PENDING: i64 = 1000;

pub const STATUSES: &[(&str, &str)] = &[
    ("pending", "catalog.status.pending"),
    ("approved", "catalog.status.approved"),
    ("rejected", "catalog.status.rejected"),
    ("hidden", "catalog.status.hidden"),
];

fn cors(h: &mut HeaderMap) {
    h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    h.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, OPTIONS"),
    );
    h.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("content-type, x-magnup-edit-key"),
    );
}

/// `msg` is a deferred text (crate::i18n), rendered in the asker's language; `key`/`args`
/// for other Magnup servers (see directory::fail).
fn fail(status: StatusCode, code: &str, msg: &str) -> Response {
    let (key, args) = crate::i18n::decode(msg).map(|(k, a)| (Some(k), a)).unwrap_or((None, None));
    let mut r = (status, Json(json!({"error": msg, "code": code, "key": key, "args": args}))).into_response();
    cors(r.headers_mut());
    r
}

fn ok(v: Value) -> Response {
    let mut r = Json(v).into_response();
    cors(r.headers_mut());
    r
}

fn enabled(app: &App) -> Result<(), Response> {
    if app.cfg.directory.enabled {
        Ok(())
    } else {
        Err(fail(
            StatusCode::NOT_FOUND,
            "not_directory",
            &tx!("directory.err.not_directory"),
        ))
    }
}

fn https_url(s: &str, required: bool, what: &str, allow_http: bool) -> Result<String, String> {
    let s = s.trim();
    if s.is_empty() {
        return if required {
            Err(tx!("catalog.err.required", what = tx!(what)))
        } else {
            Ok(String::new())
        };
    }
    let u = url::Url::parse(s).map_err(|_| tx!("catalog.err.not_url", what = tx!(what)))?;
    if u.scheme() != "https" && !(allow_http && u.scheme() == "http") {
        return Err(tx!("catalog.err.https", what = tx!(what)));
    }
    if u.host_str().is_none() || s.len() > 300 {
        return Err(tx!("catalog.err.invalid", what = tx!(what)));
    }
    Ok(s.to_string())
}

/// `hava-durumu` from a name.
pub fn slug_of(name: &str) -> String {
    let folded = crate::api::commands::fold(name);
    let mut out = String::new();
    for ch in folded.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').chars().take(40).collect()
}

/// Checks a submitted entry; returns the cleaned one. Errors are deferred texts (crate::i18n).
pub fn clean_entry(v: &Value, allow_http: bool) -> Result<Value, String> {
    let name: String = v["name"].as_str().unwrap_or("").trim().chars().take(61).collect();
    if !(2..=60).contains(&name.chars().count()) {
        return Err(tx!("catalog.err.name"));
    }
    let description: String = v["description"].as_str().unwrap_or("").trim().to_string();
    if !(10..=500).contains(&description.chars().count()) {
        return Err(tx!("catalog.err.description"));
    }
    let homepage = https_url(v["homepage"].as_str().unwrap_or(""), true, "catalog.field.homepage", allow_http)?;
    let source = https_url(
        v["source"].as_str().unwrap_or(""),
        false,
        "catalog.field.source",
        allow_http,
    )?;
    let author: String = v["author"].as_str().unwrap_or("").trim().chars().take(60).collect();
    if author.is_empty() {
        return Err(tx!("catalog.err.author"));
    }
    let mut permissions: Vec<String> = Vec::new();
    for p in v["permissions"].as_array().into_iter().flatten() {
        let p = p.as_str().unwrap_or("");
        if !scope_known(p) {
            return Err(tx!("catalog.err.scope", scope = p));
        }
        if !permissions.iter().any(|x| x == p) {
            permissions.push(p.to_string());
        }
    }
    let m = &v["manifest"];
    let username = m["username"].as_str().unwrap_or("").trim().to_string();
    if !crate::util::valid_username(&username) {
        return Err(tx!("catalog.err.username"));
    }
    let display: String = m["display_name"]
        .as_str()
        .unwrap_or(&name)
        .trim()
        .chars()
        .take(40)
        .collect();
    let commands = m["commands"].as_array().cloned().unwrap_or_default();
    if commands.len() > crate::api::commands::MAX_BOT_COMMANDS {
        return Err(tx!("catalog.err.commands_max"));
    }
    let mut cmds = Vec::new();
    for c in &commands {
        let n = c["name"].as_str().unwrap_or("");
        if !crate::api::commands::valid_name(n) {
            return Err(tx!("catalog.err.command_name", name = n));
        }
        let d = c["description"].as_str().unwrap_or("").trim();
        if d.is_empty() || d.chars().count() > 100 {
            return Err(tx!("catalog.err.command_description", name = n));
        }
        let opts = c["options"].as_array().cloned().unwrap_or_default();
        if opts.len() > crate::api::commands::MAX_OPTIONS {
            return Err(tx!("catalog.err.options_max", name = n));
        }
        let mut x = json!({"name": n, "description": d, "options": opts});
        if let Some(p) = c.get("permission").filter(|p| p.is_string()) {
            x["permission"] = p.clone();
        }
        cmds.push(x);
    }
    if !cmds.is_empty() && !permissions.iter().any(|p| p == "commands") {
        permissions.push("commands".into());
    }
    let endpoint = https_url(
        m["endpoint"].as_str().unwrap_or(""),
        false,
        "manifest.endpoint",
        allow_http,
    )?;
    let setup: String = m["setup"].as_str().unwrap_or("").trim().chars().take(1000).collect();
    let webhook = m["webhook"].as_bool().unwrap_or(false);
    Ok(
        json!({"name": name, "description": description, "homepage": homepage, "source": source, "author": author, "permissions": permissions,
        "manifest": {"username": username, "display_name": display, "commands": cmds, "endpoint": endpoint, "setup": setup, "webhook": webhook}}),
    )
}

pub fn entry_json(c: &Connection, slug: &str, admin: bool) -> rusqlite::Result<Option<Value>> {
    c.query_row(
        "SELECT slug, name, description, homepage, source, author, permissions, manifest, status, note, submitted, updated FROM catalog_bots WHERE slug = ?1",
        [slug],
        |r| {
            let mut v = json!({
                "slug": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)?, "description": r.get::<_, String>(2)?,
                "homepage": r.get::<_, String>(3)?, "source": r.get::<_, String>(4)?, "author": r.get::<_, String>(5)?,
                "permissions": serde_json::from_str::<Value>(&r.get::<_, String>(6)?).unwrap_or(json!([])),
                "manifest": serde_json::from_str::<Value>(&r.get::<_, String>(7)?).unwrap_or(json!({})),
                "submitted": r.get::<_, i64>(10)?, "updated": r.get::<_, i64>(11)?, "third_party": true,
            });
            if admin {
                v["status"] = r.get::<_, String>(8)?.into();
                v["note"] = r.get::<_, String>(9)?.into();
            }
            Ok(v)
        },
    )
    .optional()
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct ListQuery {
    q: String,
    page: i64,
}

pub async fn list(State(app): State<Arc<App>>, Query(q): Query<ListQuery>) -> Response {
    if let Err(e) = enabled(&app) {
        return e;
    }
    let c = app.db.lock().unwrap();
    let slugs: Vec<String> =
        match c.prepare("SELECT slug FROM catalog_bots WHERE status = 'approved' ORDER BY updated DESC") {
            Ok(mut st) => st
                .query_map([], |r| r.get(0))
                .map(|rows| rows.flatten().collect())
                .unwrap_or_default(),
            Err(_) => vec![],
        };
    let needle = crate::api::commands::fold(q.q.trim());
    let mut all = Vec::new();
    for s in slugs {
        if let Ok(Some(e)) = entry_json(&c, &s, false) {
            let hay = crate::api::commands::fold(&format!("{} {} {}", e["name"], e["description"], e["author"]));
            if needle.is_empty() || hay.contains(&needle) {
                all.push(e);
            }
        }
    }
    let per = 24;
    let page = q.page.max(1);
    let total = all.len();
    let items: Vec<Value> = all
        .into_iter()
        .skip(((page - 1) * per) as usize)
        .take(per as usize)
        .collect();
    ok(json!({"bots": items, "total": total, "page": page, "per": per}))
}

pub async fn one(State(app): State<Arc<App>>, Path(slug): Path<String>) -> Response {
    if let Err(e) = enabled(&app) {
        return e;
    }
    let c = app.db.lock().unwrap();
    let approved: bool = c
        .query_row(
            "SELECT status = 'approved' FROM catalog_bots WHERE slug = ?1",
            [&slug],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten()
        .unwrap_or(false);
    match entry_json(&c, &slug, false) {
        Ok(Some(e)) if approved => ok(e),
        _ => fail(StatusCode::NOT_FOUND, "unknown", &tx!("catalog.err.unknown")),
    }
}

pub async fn preflight() -> Response {
    let mut r = StatusCode::NO_CONTENT.into_response();
    cors(r.headers_mut());
    r
}

pub async fn submit(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    ext: axum::http::Extensions,
    Json(body): Json<Value>,
) -> Response {
    if let Err(e) = enabled(&app) {
        return e;
    }
    let entry = match clean_entry(&body, app.cfg.directory.allow_http) {
        Ok(e) => e,
        Err(m) => return fail(StatusCode::BAD_REQUEST, "bad_entry", &m),
    };
    // IPv6 addresses count per /64.
    let ip = crate::util::addr_key(&crate::util::client_ip(&headers, &ext).unwrap_or_default());
    let c = app.db.lock().unwrap();
    let pending: i64 = c.query_row("SELECT COUNT(*) FROM catalog_bots WHERE status = 'pending'", [], |r| r.get(0)).unwrap_or(0);
    if pending >= MAX_PENDING {
        return fail(StatusCode::TOO_MANY_REQUESTS, "busy", &tx!("catalog.err.rate_limited"));
    }
    let hour: i64 = c
        .query_row(
            "SELECT COUNT(*) FROM catalog_bots WHERE ip = ?1 AND submitted > ?2",
            params![ip, now_ms() - 3_600_000],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if hour >= 5 {
        return fail(
            StatusCode::TOO_MANY_REQUESTS,
            "rate_limited",
            &tx!("catalog.err.rate_limited"),
        );
    }
    let base = {
        let s = slug_of(
            body["slug"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(entry["name"].as_str().unwrap_or("")),
        );
        if s.len() < 2 {
            "bot".to_string()
        } else {
            s
        }
    };
    let slug = free_slug(&c, &base);
    let key = crate::util::new_token();
    let now = now_ms();
    let r = c.execute(
        "INSERT INTO catalog_bots (slug, name, description, homepage, source, author, permissions, manifest, status, edit_key, ip, submitted, updated)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'pending', ?9, ?10, ?11, ?11)",
        params![slug, entry["name"].as_str(), entry["description"].as_str(), entry["homepage"].as_str(), entry["source"].as_str(), entry["author"].as_str(),
            entry["permissions"].to_string(), entry["manifest"].to_string(), crate::util::sha256_hex(&key), ip, now],
    );
    if let Err(e) = r {
        tracing::error!("katalog: {e}");
        return fail(StatusCode::INTERNAL_SERVER_ERROR, "internal", &tx!("catalog.err.save"));
    }
    let _ = crate::audit::log(
        &c,
        0,
        "catalog.submit",
        Some(&slug),
        json!({"name": entry["name"], "author": entry["author"]}),
    );
    ok(
        json!({"slug": slug, "status": "pending", "edit_key": key, "note": tx!("catalog.submitted")}),
    )
}

pub async fn update(
    State(app): State<Arc<App>>,
    Path(slug): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Err(e) = enabled(&app) {
        return e;
    }
    let key = headers
        .get("x-magnup-edit-key")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let entry = match clean_entry(&body, app.cfg.directory.allow_http) {
        Ok(e) => e,
        Err(m) => return fail(StatusCode::BAD_REQUEST, "bad_entry", &m),
    };
    let c = app.db.lock().unwrap();
    let stored: Option<(String, String)> = c
        .query_row(
            "SELECT edit_key, status FROM catalog_bots WHERE slug = ?1",
            [&slug],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .ok()
        .flatten();
    let Some((hash, status)) = stored else {
        return fail(StatusCode::NOT_FOUND, "unknown", &tx!("catalog.err.unknown"));
    };
    if key.is_empty() || crate::util::sha256_hex(key) != hash {
        return fail(StatusCode::FORBIDDEN, "bad_key", &tx!("catalog.err.bad_key"));
    }
    if status == "hidden" {
        return fail(
            StatusCode::FORBIDDEN,
            "hidden",
            &tx!("catalog.err.hidden"),
        );
    }
    let r = c.execute(
        "UPDATE catalog_bots SET name = ?2, description = ?3, homepage = ?4, source = ?5, author = ?6, permissions = ?7, manifest = ?8, status = 'pending', updated = ?9 WHERE slug = ?1",
        params![slug, entry["name"].as_str(), entry["description"].as_str(), entry["homepage"].as_str(), entry["source"].as_str(), entry["author"].as_str(),
            entry["permissions"].to_string(), entry["manifest"].to_string(), now_ms()],
    );
    if r.is_err() {
        return fail(StatusCode::INTERNAL_SERVER_ERROR, "internal", &tx!("catalog.err.save"));
    }
    ok(json!({"slug": slug, "status": "pending"}))
}

/// Every entry, for the directory admins.
/// `base`, or `base-N` with the next free number, found with one indexed range query
/// (not one lookup per taken name).
fn free_slug(c: &Connection, base: &str) -> String {
    let taken: Vec<String> = c
        .prepare_cached("SELECT slug FROM catalog_bots WHERE slug = ?1 OR (slug >= ?1 || '-' AND slug < ?1 || '.')")
        .and_then(|mut st| st.query_map([base], |r| r.get(0))?.collect())
        .unwrap_or_default();
    if !taken.iter().any(|t| t == base) {
        return base.to_string();
    }
    let max = taken.iter().filter_map(|t| t.strip_prefix(base)?.strip_prefix('-')?.parse::<u64>().ok()).max().unwrap_or(1);
    format!("{base}-{}", max.max(1) + 1)
}

pub fn review_list(c: &Connection) -> rusqlite::Result<Vec<Value>> {
    let slugs: Vec<String> = c
        .prepare("SELECT slug FROM catalog_bots ORDER BY status = 'pending' DESC, updated DESC LIMIT 500")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut out = Vec::new();
    for s in slugs {
        if let Some(e) = entry_json(c, &s, true)? {
            out.push(e);
        }
    }
    Ok(out)
}

pub fn routes() -> axum::Router<Arc<App>> {
    use axum::routing::get;
    axum::Router::new()
        .route("/api/directory/bots", get(list).post(submit).options(preflight))
        .route("/api/directory/bots/{slug}", get(one).post(update).options(preflight))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn good() -> Value {
        json!({"name": "Hava Durumu", "description": "Şehrin hava durumunu gösterir.", "homepage": "https://ornek.com/hava", "source": "https://git.ornek.com/hava",
            "author": "Ece", "permissions": ["messages.send"], "manifest": {"username": "hava-botu", "commands": [{"name": "hava", "description": "Hava durumu", "options": []}]}})
    }

    #[test]
    fn entries_are_checked() {
        let e = clean_entry(&good(), false).unwrap();
        assert_eq!(e["manifest"]["display_name"], "Hava Durumu");
        // Commands imply the commands scope.
        assert!(e["permissions"].as_array().unwrap().iter().any(|p| p == "commands"));
        let mut bad = good();
        bad["homepage"] = json!("http://ornek.com");
        assert!(clean_entry(&bad, false).unwrap_err().contains("https"));
        let mut bad = good();
        bad["permissions"] = json!(["root"]);
        assert!(clean_entry(&bad, false).is_err());
        let mut bad = good();
        bad["manifest"]["username"] = json!("a b");
        assert!(clean_entry(&bad, false).is_err());
        assert_eq!(slug_of("Hava Durumu Şimdi!"), "hava-durumu-simdi");
    }

    #[test]
    fn free_slugs_in_one_query() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE catalog_bots (slug TEXT PRIMARY KEY)").unwrap();
        assert_eq!(free_slug(&c, "hava"), "hava");
        c.execute("INSERT INTO catalog_bots VALUES ('hava')", []).unwrap();
        assert_eq!(free_slug(&c, "hava"), "hava-2");
        c.execute_batch("INSERT INTO catalog_bots VALUES ('hava-2'), ('hava-7'), ('hava-durumu'), ('havax')").unwrap();
        assert_eq!(free_slug(&c, "hava"), "hava-8");
        assert_eq!(free_slug(&c, "hava-durumu"), "hava-durumu-2");
    }
}
