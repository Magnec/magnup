//! Yönetim → Mağaza (hazır botlar ve topluluk kataloğu), Betikler (Lua) and bot scopes
//! (karar 0048 §F).
//!
//! * `GET /api/admin/store`, `POST /api/admin/store/{slug}` `{enabled?, config?}`,
//!   `POST /api/admin/store/{slug}/action` `{action, …}`
//! * `POST /api/admin/bots/{id}/scopes` `{scopes, read_channels}`
//! * `GET /api/admin/catalog?q=` (from the directory), `POST /api/admin/catalog/install`
//!   `{slug, channels}`; directory mode: `GET /api/admin/catalog/review`,
//!   `POST /api/admin/catalog/review` `{slug, status, note?, delete?}`
//! * scripts, owner only: `GET|POST /api/admin/scripts`, `GET|DELETE /api/admin/scripts/{id}`,
//!   `POST /api/admin/scripts/{id}/enabled` `{enabled}`, `POST /api/admin/scripts/{id}/test`
//!   `{event, sample, code?}`, `DELETE /api/admin/scripts/{id}/logs`
//!
//! Every change goes to the audit log.

use super::*;
use crate::api::scripts_api as sc;
use crate::api::store::{self, SCOPES, STORE};
use rusqlite::{params, Connection, OptionalExtension};

fn api_err(e: crate::api::ApiError) -> Response {
    let status = match e.code {
        c if c == magnup_proto::code::NOT_FOUND => StatusCode::NOT_FOUND,
        c if c == magnup_proto::code::FORBIDDEN => StatusCode::FORBIDDEN,
        c if c == magnup_proto::code::CONFLICT => StatusCode::CONFLICT,
        c if c == magnup_proto::code::INTERNAL => StatusCode::INTERNAL_SERVER_ERROR,
        _ => StatusCode::BAD_REQUEST,
    };
    fail(status, &e.msg)
}

fn scopes_json() -> Value {
    Value::Array(
        SCOPES
            .iter()
            .map(|(k, n, d)| json!({"key": k, "name": tx!(n), "description": tx!(d)}))
            .collect(),
    )
}

fn roles_for(c: &Connection, actor: i64) -> Result<Vec<Value>, Response> {
    let mut out = Vec::new();
    for r in crate::perms::roles(c).map_err(internal)? {
        if r.id == crate::perms::EVERYONE {
            continue;
        }
        let ok = store::role_ok_for(c, actor, r.id).map_err(|e| internal(e.msg))?;
        out.push(json!({"id": r.id, "name": r.name, "color": r.color, "position": r.position, "allowed": ok}));
    }
    Ok(out)
}

fn text_channels(c: &Connection) -> Result<Vec<Value>, Response> {
    Ok(db::all_channels(c)
        .map_err(internal)?
        .into_iter()
        .filter(|(ch, _)| ch.kind != "voice" && ch.kind != "ptt")
        .map(|(ch, _)| json!({"id": ch.id, "name": ch.name}))
        .collect())
}

// ------------------------------------------------------------------ store

fn store_item(app: &App, c: &Connection, slug: &str) -> Result<Value, Response> {
    let def = store::store_bot(slug).ok_or_else(|| fail(StatusCode::NOT_FOUND, tx!("admin.store.err.no_bot")))?;
    let row = store::row(c, slug).map_err(internal)?;
    let (bot, enabled, state) = match &row {
        Some((b, e, _, st)) => (*b, *e, st.clone()),
        None => (None, false, json!({})),
    };
    let bot_json = bot
        .and_then(|id| db::user_by_id(c, id).ok().flatten())
        .map(|u| json!({"id": u.id, "username": u.username, "display_name": u.display_name}));
    let commands: Vec<Value> = store::commands_of(slug)
        .iter()
        .map(|x| {
            let usage = std::iter::once(format!("/{}", x["name"].as_str().unwrap_or("")))
                .chain(x["options"].as_array().into_iter().flatten().map(|o| if o["required"] == json!(true) { o["name"].as_str().unwrap_or("").to_string() } else { format!("[{}]", o["name"].as_str().unwrap_or("")) }))
                .collect::<Vec<_>>()
                .join(" ");
            json!({"name": x["name"], "description": x["description"], "usage": usage, "who": if x["permission"] == "moderator" { tx!("admin.store.who_mods") } else { tx!("admin.store.who_all") }})
        })
        .collect();
    let scopes: Vec<Value> = def
        .scopes
        .iter()
        .filter_map(|k| SCOPES.iter().find(|s| s.0 == *k))
        .map(|(k, n, d)| json!({"key": k, "name": tx!(n), "description": tx!(d)}))
        .collect();
    // A few numbers for the card.
    let stats = match slug {
        "seviye" => {
            let people: i64 = c
                .query_row("SELECT COUNT(*) FROM store_xp WHERE xp > 0", [], |r| r.get(0))
                .unwrap_or(0);
            let top: Vec<Value> = c
                .prepare("SELECT u.username, u.display_name, x.xp FROM store_xp x JOIN users u ON u.id = x.user_id WHERE x.xp > 0 ORDER BY x.xp DESC LIMIT 10")
                .map_err(internal)?
                .query_map([], |r| {
                    let xp: i64 = r.get(2)?;
                    Ok(json!({"username": r.get::<_, String>(0)?, "display_name": r.get::<_, String>(1)?, "xp": xp, "level": store::level_of(xp).0}))
                })
                .map_err(internal)?
                .flatten()
                .collect();
            json!({"people": people, "top": top})
        }
        "besleme" => json!({"feeds": state["feeds"]}),
        "zamanlayici" => {
            let cfg = store::config(c, slug);
            let tz = cfg["tz"].as_i64().unwrap_or(180);
            let next: Vec<Value> = cfg["items"].as_array().into_iter().flatten().map(|it| json!({"id": it["id"], "next": store::next_time(it, now_ms(), tz, state["last"][it["id"].as_str().unwrap_or("")].as_i64())})).collect();
            json!({"next": next, "last": state["last"]})
        }
        "cekilis" => {
            let active: Vec<Value> = c
                .prepare("SELECT g.id, g.prize, g.ends, g.entrants, ch.name FROM store_giveaways g JOIN channels ch ON ch.id = g.channel_id WHERE g.done = 0 ORDER BY g.ends")
                .map_err(internal)?
                .query_map([], |r| {
                    let e: String = r.get(3)?;
                    Ok(json!({"id": r.get::<_, i64>(0)?, "prize": r.get::<_, String>(1)?, "ends": r.get::<_, i64>(2)?, "entrants": serde_json::from_str::<Vec<String>>(&e).map(|v| v.len()).unwrap_or(0), "channel": r.get::<_, String>(4)?}))
                })
                .map_err(internal)?
                .flatten()
                .collect();
            let done: i64 = c
                .query_row("SELECT COUNT(*) FROM store_giveaways WHERE done = 1", [], |r| r.get(0))
                .unwrap_or(0);
            json!({"active": active, "done": done})
        }
        "uyari" => {
            let list: Vec<Value> = c
                .prepare("SELECT w.id, u.username, b.username, w.reason, w.ts FROM store_warnings w JOIN users u ON u.id = w.user_id LEFT JOIN users b ON b.id = w.by_id ORDER BY w.id DESC LIMIT 50")
                .map_err(internal)?
                .query_map([], |r| Ok(json!({"id": r.get::<_, i64>(0)?, "user": r.get::<_, String>(1)?, "by": r.get::<_, Option<String>>(2)?, "reason": r.get::<_, String>(3)?, "ts": r.get::<_, i64>(4)?})))
                .map_err(internal)?
                .flatten()
                .collect();
            json!({"warnings": list})
        }
        _ => json!({}),
    };
    Ok(json!({
        "slug": def.slug, "display": tx!(def.display), "icon": def.icon, "color": def.color, "summary": tx!(def.summary), "about": tx!(def.about),
        "scopes": scopes, "commands": commands, "enabled": enabled, "installed": bot_json.is_some(), "bot": bot_json,
        "config": store::config(c, slug), "schema": store::schema_of(slug), "stats": stats, "online": enabled && app.bots.app().is_some(),
    }))
}

/// Features that already exist without a store bot (shown under the store).
/// (translation key of the name, of the description, page, icon)
const ALREADY: &[(&str, &str, &str, &str)] = &[
    (
        "admin.store.already.poll",
        "admin.store.already.poll_about",
        "commands",
        "chart",
    ),
    (
        "admin.store.already.reminder",
        "admin.store.already.reminder_about",
        "commands",
        "clock",
    ),
    (
        "admin.store.already.dice",
        "admin.store.already.dice_about",
        "commands",
        "zap",
    ),
    (
        "admin.store.already.welcome",
        "admin.store.already.welcome_about",
        "welcome",
        "wave",
    ),
    (
        "admin.store.already.rewards",
        "admin.store.already.rewards_about",
        "rewards",
        "award",
    ),
    (
        "admin.store.already.automod",
        "admin.store.already.automod_about",
        "automod",
        "shieldcheck",
    ),
];

pub async fn store_list(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    let me = admin_user(&app, &headers)?;
    let c = app.db.lock().unwrap();
    let mut bots = Vec::new();
    for b in STORE {
        bots.push(store_item(&app, &c, b.slug)?);
    }
    Ok(Json(json!({
        "bots": bots, "channels": text_channels(&c)?, "roles": roles_for(&c, me.id)?,
        "already": ALREADY.iter().map(|(n, d, page, icon)| json!({"name": tx!(n), "description": tx!(d), "page": page, "icon": icon})).collect::<Vec<_>>(),
        "directory": app.cfg.directory.enabled,
    })))
}

#[derive(Deserialize)]
pub struct StoreReq {
    #[serde(default)]
    enabled: Option<bool>,
    #[serde(default)]
    config: Option<Value>,
}

pub async fn store_save(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(slug): Path<String>,
    Json(req): Json<StoreReq>,
) -> Res {
    let me = admin_user(&app, &headers)?;
    store::store_bot(&slug).ok_or_else(|| fail(StatusCode::NOT_FOUND, tx!("admin.store.err.no_bot")))?;
    if let Some(cfg) = &req.config {
        let c = app.db.lock().unwrap();
        let clean = store::clean_config(&c, &slug, cfg, me.id).map_err(|e| bad(&e))?;
        let now = now_ms();
        c.execute(
            "INSERT INTO store_bots (slug, enabled, config, state, installed_by, created, updated) VALUES (?1, 0, ?2, '{}', ?3, ?4, ?4)
             ON CONFLICT(slug) DO UPDATE SET config = excluded.config, updated = excluded.updated",
            params![slug, clean.to_string(), me.id, now],
        )
        .map_err(internal)?;
        crate::audit::log(
            &c,
            me.id,
            "store.settings",
            Some(&store::store_bot(&slug).map(|b| tx!(b.display)).unwrap_or_default()),
            json!({"slug": slug}),
        )
        .map_err(internal)?;
    }
    match req.enabled {
        Some(true) => {
            store::enable(&app, &slug, me.id).map_err(api_err)?;
        }
        Some(false) => store::disable(&app, &slug, me.id).map_err(api_err)?,
        None => {}
    }
    let c = app.db.lock().unwrap();
    Ok(Json(store_item(&app, &c, &slug)?))
}

pub async fn store_action(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(slug): Path<String>,
    Json(req): Json<Value>,
) -> Res {
    let me = admin_user(&app, &headers)?;
    let action = req["action"].as_str().unwrap_or("");
    let enabled = store::row(&app.db.lock().unwrap(), &slug)
        .map_err(internal)?
        .is_some_and(|r| r.1);
    let mut out = json!({});
    match (slug.as_str(), action) {
        ("besleme", "check") => {
            if !enabled {
                return Err(bad(tx!("admin.store.err.enable_first")));
            }
            let (posted, errors) = store::check_feeds(app.clone(), true).await;
            out = json!({"posted": posted, "errors": errors});
        }
        ("seviye", "seed") => {
            let c = app.db.lock().unwrap();
            let n = store::seed_xp(&c).map_err(api_err)?;
            crate::audit::log(&c, me.id, "store.seed_xp", Some("Seviye"), json!({"people": n})).map_err(internal)?;
            out = json!({"people": n});
        }
        ("seviye", "reset") => {
            let c = app.db.lock().unwrap();
            let n = c.execute("DELETE FROM store_xp", []).map_err(internal)?;
            crate::audit::log(&c, me.id, "store.reset_xp", Some("Seviye"), json!({"people": n})).map_err(internal)?;
            out = json!({"people": n});
        }
        ("zamanlayici", "send") => {
            if !enabled {
                return Err(bad(tx!("admin.store.err.enable_first")));
            }
            let id = req["id"].as_str().unwrap_or("").to_string();
            let (cfg, bot) = {
                let c = app.db.lock().unwrap();
                (
                    store::config(&c, &slug),
                    store::row(&c, &slug).map_err(internal)?.and_then(|r| r.0),
                )
            };
            let item = cfg["items"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|x| x["id"] == id.as_str())
                .cloned()
                .ok_or_else(|| fail(StatusCode::NOT_FOUND, tx!("admin.store.err.no_announcement")))?;
            let bot = bot
                .and_then(|b| db::user_by_id(&app.db.lock().unwrap(), b).ok().flatten())
                .ok_or_else(|| bad(tx!("admin.err.no_bot")))?;
            let a = app.clone();
            let tz = cfg["tz"].as_i64().unwrap_or(180);
            tokio::task::spawn_blocking(move || {
                store::announce_now(
                    &a,
                    &crate::api::AuthUser {
                        id: bot.id,
                        username: bot.username,
                    },
                    &item,
                    tz,
                )
            })
            .await
            .map_err(internal)?
            .map_err(api_err)?;
            crate::audit::log(
                &app.db.lock().unwrap(),
                me.id,
                "store.announce",
                Some(&tx!("admin.store.scheduler_name")),
                json!({"id": id}),
            )
            .map_err(internal)?;
        }
        ("uyari", "delete") => {
            let id = req["id"].as_i64().unwrap_or(0);
            let c = app.db.lock().unwrap();
            let who: Option<String> = c
                .query_row(
                    "SELECT u.username FROM store_warnings w JOIN users u ON u.id = w.user_id WHERE w.id = ?1",
                    [id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(internal)?;
            c.execute("DELETE FROM store_warnings WHERE id = ?1", [id])
                .map_err(internal)?;
            crate::audit::log(&c, me.id, "store.warn_delete", who.as_deref(), json!({"count": 1})).map_err(internal)?;
        }
        ("cekilis", "end") => {
            let id = req["id"].as_i64().unwrap_or(0);
            app.db
                .lock()
                .unwrap()
                .execute(
                    "UPDATE store_giveaways SET ends = ?2 WHERE id = ?1 AND done = 0",
                    params![id, now_ms()],
                )
                .map_err(internal)?;
            let a = app.clone();
            tokio::task::spawn_blocking(move || store::tick(&a, 1))
                .await
                .map_err(internal)?;
        }
        _ => return Err(bad(tx!("admin.err.unknown_action"))),
    }
    let c = app.db.lock().unwrap();
    let mut item = store_item(&app, &c, &slug)?;
    item["result"] = out;
    Ok(Json(item))
}

// ------------------------------------------------------------------ scopes

#[derive(Deserialize)]
pub struct ScopesReq {
    scopes: Vec<String>,
    #[serde(default)]
    read_channels: Vec<i64>,
}

pub async fn bot_scopes(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(req): Json<ScopesReq>,
) -> Res {
    let me = admin_user(&app, &headers)?;
    let c = app.db.lock().unwrap();
    let u = db::user_by_id(&c, id)
        .map_err(internal)?
        .filter(|u| u.kind == "bot")
        .ok_or_else(|| fail(StatusCode::NOT_FOUND, tx!("admin.err.no_bot")))?;
    bot_below(&c, &me, &u)?;
    if store::bot_managed(&c, id) {
        return Err(bad(
            tx!("admin.store.err.internal_scopes"),
        ));
    }
    for s in &req.scopes {
        if !store::scope_known(s) {
            return Err(bad(tx!("admin.store.err.unknown_scope", s = s)));
        }
    }
    let chans: Vec<i64> = req
        .read_channels
        .iter()
        .copied()
        .filter(|ch| db::channel_by_id(&c, *ch).ok().flatten().is_some())
        .collect();
    store::set_scopes(&c, id, &req.scopes, &chans).map_err(internal)?;
    crate::audit::log(
        &c,
        me.id,
        "bot.scopes",
        Some(&u.username),
        json!({"scopes": req.scopes, "read_channels": chans}),
    )
    .map_err(internal)?;
    drop(c);
    app.bots.reload();
    Ok(Json(json!({"scopes": req.scopes, "read_channels": chans})))
}

/// Extra fields for the Bots page: scopes, and where a bot comes from.
pub fn bot_extra(app: &App, c: &Connection, id: i64) -> Value {
    let sc = store::scopes_of_c(app, c, id);
    let origin = if let Some(slug) = c
        .query_row("SELECT slug FROM store_bots WHERE bot_id = ?1", [id], |r| {
            r.get::<_, String>(0)
        })
        .optional()
        .ok()
        .flatten()
    {
        json!({"kind": "store", "slug": slug})
    } else if let Some(sid) = c
        .query_row("SELECT id FROM scripts WHERE bot_id = ?1", [id], |r| r.get::<_, i64>(0))
        .optional()
        .ok()
        .flatten()
    {
        json!({"kind": "script", "id": sid})
    } else if let Some((slug, name, homepage, source, author, dir)) = c
        .query_row(
            "SELECT slug, name, homepage, source, author, directory FROM catalog_installs WHERE bot_id = ?1",
            [id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                ))
            },
        )
        .optional()
        .ok()
        .flatten()
    {
        json!({"kind": "catalog", "slug": slug, "name": name, "homepage": homepage, "source": source, "author": author, "directory": dir})
    } else {
        json!({"kind": "own"})
    };
    json!({
        "scopes": sc.as_ref().map(|s| { let mut v: Vec<&String> = s.set.iter().collect(); v.sort(); v }),
        "read_channels": sc.as_ref().map(|s| s.read_channels.clone()).unwrap_or_default(),
        "legacy": sc.is_none(),
        "origin": origin,
    })
}

pub fn scopes_catalog() -> Value {
    scopes_json()
}

// ------------------------------------------------------------------ catalog (every server)

fn directory_url(c: &Connection) -> String {
    crate::community::load(c)
        .discovery
        .directory_url
        .trim_end_matches('/')
        .to_string()
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("magnupd/", env!("CARGO_PKG_VERSION"), " (catalog)"))
        .build()
        .unwrap_or_default()
}

/// Reads the directory's catalog. The directory address is set in the panel: it must not
/// lead into the server's own network (unless development switches allow it), and the
/// connection goes to the addresses that were checked.
async fn fetch_json(app: &App, url: &str) -> Result<Value, String> {
    let http = if crate::community::directory::private_ok(app) {
        client()
    } else {
        crate::api::store::public_client(url, std::time::Duration::from_secs(8)).await?
    };
    let r = http
        .get(url)
        .header(reqwest::header::USER_AGENT, concat!("magnupd/", env!("CARGO_PKG_VERSION"), " (catalog)"))
        .send()
        .await
        .map_err(|_| tx!("admin.catalog.err.connect").to_string())?;
    let status = r.status();
    // At most 1 MiB from the directory: the owner chose it, but it is still someone else's server.
    if r.content_length().is_some_and(|n| n > 1 << 20) {
        return Err(tx!("admin.catalog.err.too_big").to_string());
    }
    let mut body = Vec::new();
    let mut r = r;
    while let Some(chunk) = r.chunk().await.map_err(|_| tx!("admin.catalog.err.read").to_string())? {
        body.extend_from_slice(&chunk);
        if body.len() > 1 << 20 {
            return Err(tx!("admin.catalog.err.too_big").to_string());
        }
    }
    let mut v: Value = serde_json::from_slice(&body).map_err(|_| tx!("admin.catalog.err.read").to_string())?;
    // Someone else's words: never taken for this server's texts (crate::i18n).
    crate::i18n::sanitize_value(&mut v);
    if !status.is_success() {
        return Err(v["error"].as_str().unwrap_or(&tx!("admin.catalog.err.failed")).to_string());
    }
    Ok(v)
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct CatalogQuery {
    q: String,
    page: i64,
}

pub async fn catalog_list(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<CatalogQuery>,
) -> Res {
    admin_user(&app, &headers)?;
    let (dir, installed) = {
        let c = app.db.lock().unwrap();
        let installed: Vec<Value> = c
            .prepare("SELECT i.bot_id, i.slug, i.name, i.homepage, i.source, i.author, i.installed, u.username FROM catalog_installs i JOIN users u ON u.id = i.bot_id ORDER BY i.installed DESC")
            .map_err(internal)?
            .query_map([], |r| {
                Ok(json!({"bot_id": r.get::<_, i64>(0)?, "slug": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?, "homepage": r.get::<_, String>(3)?,
                    "source": r.get::<_, String>(4)?, "author": r.get::<_, String>(5)?, "installed": r.get::<_, i64>(6)?, "username": r.get::<_, String>(7)?}))
            })
            .map_err(internal)?
            .flatten()
            .map(|mut v: Value| {
                let id = v["bot_id"].as_i64().unwrap_or(0);
                v["online"] = app.hub.is_online(id).into();
                v
            })
            .collect();
        (directory_url(&c), installed)
    };
    let url = format!(
        "{dir}/api/directory/bots?q={}&page={}",
        percent_encoding::utf8_percent_encode(&q.q, percent_encoding::NON_ALPHANUMERIC),
        q.page.max(1)
    );
    let (list, error) = match fetch_json(&app, &url).await {
        Ok(v) => (v, None),
        Err(e) => (json!({"bots": [], "total": 0}), Some(e)),
    };
    let c = app.db.lock().unwrap();
    Ok(Json(
        json!({"directory": dir, "catalog": list, "error": error, "installed": installed, "scopes": scopes_json(), "channels": text_channels(&c)?, "review": app.cfg.directory.enabled}),
    ))
}

#[derive(Deserialize)]
pub struct InstallReq {
    slug: String,
    #[serde(default)]
    channels: Vec<String>,
}

pub async fn catalog_install(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<InstallReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    let dir = directory_url(&app.db.lock().unwrap());
    let slug = crate::community::catalog::slug_of(&req.slug);
    // The entry comes from the directory, not from the browser.
    let entry = fetch_json(&app, &format!("{dir}/api/directory/bots/{slug}"))
        .await
        .map_err(|e| bad(&e))?;
    let entry = crate::community::catalog::clean_entry(&entry, true)
        .map_err(|e| bad(tx!("admin.catalog.err.entry", e = e.to_string())))?;
    let m = &entry["manifest"];
    let (bot, username, token, joined) = {
        let c = app.db.lock().unwrap();
        let mut channels = Vec::new();
        for ch in req.channels.iter().map(|x| x.trim()).filter(|x| !x.is_empty()) {
            let name = if ch.starts_with('#') {
                ch.to_string()
            } else {
                format!("#{ch}")
            };
            channels.push(
                db::channel_by_name(&c, &name)
                    .map_err(internal)?
                    .ok_or_else(|| bad(tx!("admin.err.no_channel_named", channel = name)))?,
            );
        }
        let base = m["username"].as_str().unwrap_or("bot").to_string();
        let mut username = base.clone();
        let mut n = 2;
        while db::user_by_name(&c, &username).map_err(internal)?.is_some() {
            username = format!("{}-{n}", base.chars().take(20).collect::<String>());
            n += 1;
        }
        let now = now_ms();
        let bot =
            db::insert_bot(&c, &username, m["display_name"].as_str().unwrap_or(""), "bot", now).map_err(internal)?;
        c.execute(
            "UPDATE users SET about = ?2 WHERE id = ?1",
            params![
                bot,
                tx!("admin.catalog.bot_about", author = entry["author"].as_str().unwrap_or(""))
            ],
        )
        .map_err(internal)?;
        let scopes: Vec<String> = entry["permissions"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect();
        store::set_scopes(&c, bot, &scopes, &[]).map_err(internal)?;
        for ch in &channels {
            db::add_member(&c, ch.id, bot, "member", now).map_err(internal)?;
        }
        c.execute(
            "INSERT INTO catalog_installs (bot_id, slug, directory, name, homepage, source, author, installed, installed_by) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![bot, slug, dir, entry["name"].as_str(), entry["homepage"].as_str(), entry["source"].as_str(), entry["author"].as_str(), now, me.id],
        )
        .map_err(internal)?;
        let token = new_bot_session(&c, bot)?;
        crate::audit::log(
            &c,
            me.id,
            "catalog.install",
            Some(&username),
            json!({"slug": slug, "directory": dir, "scopes": scopes}),
        )
        .map_err(internal)?;
        (
            bot,
            username,
            token,
            channels.into_iter().map(|c| c.name).collect::<Vec<_>>(),
        )
    };
    app.bots.reload();
    for ch in &joined {
        crate::api::announce_join(&app, ch, bot);
    }
    // The commands show in the menu at once ("not connected" until the bot connects).
    let cmds = m["commands"].as_array().cloned().unwrap_or_default();
    let mut warning = None;
    if !cmds.is_empty() {
        if let Err(e) = crate::api::commands::register_specs(&app, bot, &cmds, false) {
            warning = Some(tx!("admin.catalog.commands_later", detail = e.msg));
        }
    }
    // A webhook when the bot asks for one.
    let mut hook = None;
    if m["webhook"].as_bool().unwrap_or(false) {
        if let Some(chname) = joined.first() {
            let c = app.db.lock().unwrap();
            if let Ok(Some(ch)) = db::channel_by_name(&c, chname) {
                let now = now_ms();
                let mut hname = format!("{}-hook", username.chars().take(18).collect::<String>());
                let mut n = 2;
                while db::user_by_name(&c, &hname).ok().flatten().is_some() {
                    hname = format!("{}-hook{n}", username.chars().take(16).collect::<String>());
                    n += 1;
                }
                let user = db::insert_bot(&c, &hname, m["display_name"].as_str().unwrap_or(""), "webhook", now)
                    .map_err(internal)?;
                db::add_member(&c, ch.id, user, "member", now).map_err(internal)?;
                let t = util::new_token();
                let id = db::insert_webhook(&c, user, ch.id, &util::sha256_hex(&t), me.id, now).map_err(internal)?;
                // Remembered so that deleting the bot deletes its webhook too.
                c.execute("UPDATE catalog_installs SET hook_user = ?2 WHERE bot_id = ?1", params![bot, user]).map_err(internal)?;
                hook = Some(hook_url(&app, id, &t));
            }
        }
    }
    Ok(Json(
        json!({"id": bot, "username": username, "token": token, "webhook": hook, "setup": m["setup"], "endpoint": m["endpoint"], "warning": warning, "url": app.public_url()}),
    ))
}

fn review_admin(app: &App) -> Result<(), Response> {
    if app.cfg.directory.enabled {
        Ok(())
    } else {
        Err(fail(StatusCode::NOT_FOUND, tx!("admin.err.not_directory_short")))
    }
}

pub async fn catalog_review(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    admin_user(&app, &headers)?;
    review_admin(&app)?;
    let c = app.db.lock().unwrap();
    let list = crate::community::catalog::review_list(&c).map_err(internal)?;
    Ok(Json(
        json!({"entries": list, "statuses": crate::community::catalog::STATUSES.iter().map(|(k, n)| json!({"key": k, "name": tx!(n)})).collect::<Vec<_>>(), "scopes": scopes_json()}),
    ))
}

#[derive(Deserialize)]
pub struct ReviewReq {
    slug: String,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    delete: bool,
    /// The entry's `updated` as the reviewer saw it: a decision applies only to that
    /// version (an edit in between is not approved unseen).
    #[serde(default)]
    updated: Option<i64>,
}

pub async fn catalog_review_save(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<ReviewReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    review_admin(&app)?;
    {
        let c = app.db.lock().unwrap();
        let updated: Option<i64> = c
            .query_row("SELECT updated FROM catalog_bots WHERE slug = ?1", [&req.slug], |r| r.get(0))
            .optional()
            .map_err(internal)?;
        let Some(updated) = updated else {
            return Err(fail(StatusCode::NOT_FOUND, tx!("admin.catalog.err.no_bot")));
        };
        if req.status.as_deref() == Some("approved") && req.updated != Some(updated) {
            return Err(fail(StatusCode::CONFLICT, tx!("admin.catalog.err.changed")));
        }
        if req.delete {
            c.execute("DELETE FROM catalog_bots WHERE slug = ?1", [&req.slug])
                .map_err(internal)?;
        } else {
            if let Some(s) = &req.status {
                if !crate::community::catalog::STATUSES.iter().any(|x| x.0 == s) {
                    return Err(bad(tx!("admin.err.status_short")));
                }
                let n = c
                    .execute(
                        "UPDATE catalog_bots SET status = ?2 WHERE slug = ?1 AND updated = ?3",
                        params![req.slug, s, req.updated.unwrap_or(updated)],
                    )
                    .map_err(internal)?;
                if n == 0 {
                    return Err(fail(StatusCode::CONFLICT, tx!("admin.catalog.err.changed")));
                }
            }
            if let Some(n) = &req.note {
                c.execute(
                    "UPDATE catalog_bots SET note = ?2 WHERE slug = ?1",
                    params![req.slug, n.chars().take(500).collect::<String>()],
                )
                .map_err(internal)?;
            }
        }
        crate::audit::log(
            &c,
            me.id,
            "catalog.review",
            Some(&req.slug),
            json!({"status": req.status, "delete": req.delete}),
        )
        .map_err(internal)?;
    }
    catalog_review(State(app), headers).await
}

// ------------------------------------------------------------------ scripts (owner only)

fn owner_only(me: &db::UserRow) -> Result<(), Response> {
    if me.role == "owner" {
        Ok(())
    } else {
        Err(fail(
            StatusCode::FORBIDDEN,
            tx!("admin.err.scripts_owner"),
        ))
    }
}

fn script_json(app: &App, c: &Connection, id: i64, full: bool) -> Result<Value, Response> {
    let s = sc::load(c, id)
        .map_err(api_err)?
        .ok_or_else(|| fail(StatusCode::NOT_FOUND, tx!("script.err.not_found")))?;
    let (errors, last_error, last_run, runs, updated, by): (i64, Option<String>, Option<i64>, i64, i64, Option<String>) = c
        .query_row("SELECT s.errors, s.last_error, s.last_run, s.runs, s.updated, u.username FROM scripts s LEFT JOIN users u ON u.id = s.updated_by WHERE s.id = ?1", [id], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))
        })
        .map_err(internal)?;
    let bot = s
        .bot
        .and_then(|b| db::user_by_id(c, b).ok().flatten())
        .map(|u| u.username);
    let mut v = json!({"id": s.id, "name": s.name, "enabled": s.enabled, "bot": bot, "roles": s.roles, "hosts": s.hosts, "meta": s.meta,
        "errors": errors, "last_error": last_error, "last_run": last_run, "runs": runs, "updated": updated, "updated_by": by, "lines": s.code.lines().count()});
    if full {
        v["code"] = s.code.into();
        let logs: Vec<Value> = c
            .prepare("SELECT ts, level, event, text FROM script_logs WHERE script_id = ?1 ORDER BY id DESC LIMIT 200")
            .map_err(internal)?
            .query_map([id], |r| Ok(json!({"ts": r.get::<_, i64>(0)?, "level": r.get::<_, String>(1)?, "event": r.get::<_, String>(2)?, "text": r.get::<_, String>(3)?})))
            .map_err(internal)?
            .flatten()
            .collect();
        v["logs"] = Value::Array(logs);
        let keys: i64 = c
            .query_row("SELECT COUNT(*) FROM script_kv WHERE script_id = ?1", [id], |r| {
                r.get(0)
            })
            .unwrap_or(0);
        v["keys"] = keys.into();
    }
    let _ = app;
    Ok(v)
}

fn limits_json() -> Value {
    let l = crate::scripts::Limits::default();
    json!({"memory_mb": l.memory / 1024 / 1024, "instructions_m": l.instructions / 1_000_000, "wall_ms": l.wall.as_millis() as i64, "sends": l.sends, "reactions": l.reactions,
        "roles": l.roles, "store": l.store, "http": l.http, "runs_per_minute": sc::RUNS_PER_MINUTE, "sends_per_minute": sc::SENDS_PER_MINUTE,
        "max_keys": sc::MAX_KEYS, "max_errors": sc::MAX_ERRORS, "max_scripts": sc::MAX_SCRIPTS, "max_kib": crate::scripts::MAX_CODE / 1024})
}

pub async fn scripts_list(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    let me = admin_user(&app, &headers)?;
    if me.role != "owner" {
        return Ok(Json(json!({"owner": false, "scripts": [], "limits": limits_json()})));
    }
    let c = app.db.lock().unwrap();
    let ids: Vec<i64> = c
        .prepare("SELECT id FROM scripts ORDER BY name")
        .map_err(internal)?
        .query_map([], |r| r.get(0))
        .map_err(internal)?
        .flatten()
        .collect();
    let mut list = Vec::new();
    for id in ids {
        list.push(script_json(&app, &c, id, false)?);
    }
    Ok(Json(
        json!({"owner": true, "scripts": list, "roles": roles_for(&c, me.id)?, "channels": text_channels(&c)?, "limits": limits_json()}),
    ))
}

pub async fn script_get(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Res {
    let me = admin_user(&app, &headers)?;
    owner_only(&me)?;
    let c = app.db.lock().unwrap();
    Ok(Json(script_json(&app, &c, id, true)?))
}

#[derive(Deserialize)]
pub struct ScriptReq {
    #[serde(default)]
    id: Option<i64>,
    name: String,
    #[serde(default)]
    code: String,
    #[serde(default)]
    roles: Vec<i64>,
    #[serde(default)]
    hosts: Vec<String>,
}

pub async fn script_save(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<ScriptReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    owner_only(&me)?;
    let a = app.clone();
    let (id, err) =
        tokio::task::spawn_blocking(move || sc::save(&a, me.id, req.id, &req.name, &req.code, &req.roles, &req.hosts))
            .await
            .map_err(internal)?
            .map_err(api_err)?;
    let c = app.db.lock().unwrap();
    let mut v = script_json(&app, &c, id, true)?;
    v["load_error"] = json!(err);
    Ok(Json(v))
}

#[derive(Deserialize)]
pub struct EnabledReq {
    enabled: bool,
}

pub async fn script_enabled(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(req): Json<EnabledReq>,
) -> Res {
    let me = admin_user(&app, &headers)?;
    owner_only(&me)?;
    let a = app.clone();
    tokio::task::spawn_blocking(move || sc::set_enabled(&a, id, req.enabled, me.id))
        .await
        .map_err(internal)?
        .map_err(api_err)?;
    let c = app.db.lock().unwrap();
    Ok(Json(script_json(&app, &c, id, true)?))
}

pub async fn script_delete(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Res {
    let me = admin_user(&app, &headers)?;
    owner_only(&me)?;
    let a = app.clone();
    tokio::task::spawn_blocking(move || sc::delete(&a, id, me.id))
        .await
        .map_err(internal)?
        .map_err(api_err)?;
    Ok(Json(json!({})))
}

pub async fn script_logs_clear(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Res {
    let me = admin_user(&app, &headers)?;
    owner_only(&me)?;
    let c = app.db.lock().unwrap();
    c.execute("DELETE FROM script_logs WHERE script_id = ?1", [id])
        .map_err(internal)?;
    Ok(Json(script_json(&app, &c, id, true)?))
}

#[derive(Deserialize)]
pub struct TestReq {
    event: String,
    #[serde(default)]
    sample: Value,
    #[serde(default)]
    code: Option<String>,
}

pub async fn script_test(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(req): Json<TestReq>,
) -> Res {
    let me = admin_user(&app, &headers)?;
    owner_only(&me)?;
    let a = app.clone();
    let v = tokio::task::spawn_blocking(move || {
        sc::test_run(&a, id, req.code.as_deref(), &req.event, &req.sample, &me.username)
    })
    .await
    .map_err(internal)?
    .map_err(api_err)?;
    Ok(Json(v))
}

pub fn routes() -> axum::Router<Arc<App>> {
    use axum::routing::{delete, get, post};
    axum::Router::new()
        .route("/api/admin/store", get(store_list))
        .route("/api/admin/store/{slug}", post(store_save))
        .route("/api/admin/store/{slug}/action", post(store_action))
        .route("/api/admin/bots/{id}/scopes", post(bot_scopes))
        .route("/api/admin/catalog", get(catalog_list))
        .route("/api/admin/catalog/install", post(catalog_install))
        .route(
            "/api/admin/catalog/review",
            get(catalog_review).post(catalog_review_save),
        )
        .route("/api/admin/scripts", get(scripts_list).post(script_save))
        .route("/api/admin/scripts/{id}", get(script_get).delete(script_delete))
        .route("/api/admin/scripts/{id}/enabled", post(script_enabled))
        .route("/api/admin/scripts/{id}/test", post(script_test))
        .route("/api/admin/scripts/{id}/logs", delete(script_logs_clear))
}
