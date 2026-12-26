//! magnup-omni's side of the bridges (5.0 K7, docs/OMNI-IC-PROTOKOL.md §Köprüler): which accounts
//! and bots to run, their sessions, rooms and messages coming in, what is to be sent. Served on
//! the internal listener only, with the same token as the rest of `/omni/v1`.
//!
//! What comes in is another network's: cut to size, cleaned, never trusted to name a row that is
//! not the account's own.

use crate::api::bridges::{self as br, clean, clean_name};
use crate::db::CachedQuery;
use crate::hub::event;
use crate::omni::{authorized, bad, internal, CLAIM_TIMEOUT_MS};
use crate::util::now_ms;
use crate::App;
use axum::extract::{DefaultBodyLimit, Json, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use std::sync::Arc;

const MAX_NAME: usize = 120;
const MAX_ID: usize = 300;

pub fn router() -> axum::Router<Arc<App>> {
    axum::Router::new()
        .route("/omni/v1/bridges", post(running))
        .route("/omni/v1/bridges/account", post(account))
        .route("/omni/v1/bridges/rooms", post(rooms))
        .route("/omni/v1/bridges/messages", post(messages))
        .route("/omni/v1/bridges/work", post(work))
        .route("/omni/v1/bridges/done", post(done))
        .route("/omni/v1/bridges/bot", post(bot))
        .route("/omni/v1/bridges/link", post(link))
        .layer(DefaultBodyLimit::max(8 * 1024 * 1024))
}

type S = State<Arc<App>>;

/// Runs database work and turns its errors into answers.
fn with(app: &App, h: &HeaderMap, f: impl FnOnce(&App, &Connection) -> rusqlite::Result<Result<Value, &'static str>>) -> Response {
    if let Err(r) = authorized(app, h) {
        return r;
    }
    if br::networks(app).is_empty() {
        return (StatusCode::NOT_FOUND, "bridges are off").into_response();
    }
    let c = app.db.lock().unwrap();
    match f(app, &c) {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err("gone")) => (StatusCode::NOT_FOUND, "gone").into_response(),
        Ok(Err(e)) => bad(e),
        Err(e) => internal(e),
    }
}

/// `POST /omni/v1/bridges` → `{accounts: [{id, network, config, session}], bots: [{id, network,
/// secrets, links: [{id, external}]}], telegram: {api_id, api_hash}}`: what should be running.
/// An account signing in for the first time has no session yet and is not here; a suspended
/// person's are not run.
async fn running(State(app): S, h: HeaderMap) -> Response {
    with(&app, &h, |app, c| {
        let on = br::networks(app);
        let mut accounts = Vec::new();
        let rows: Vec<(i64, String)> = c.prepare_cached("SELECT a.id, a.network FROM br_accounts a JOIN users u ON u.id = a.user_id AND u.kind = 'user' AND (u.suspended_at IS NULL OR u.suspended_until <= ?1) WHERE a.session IS NOT NULL AND a.state <> 'signed_out' ORDER BY a.id")?.query_map([now_ms()], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        for (id, net) in rows {
            if on.contains(&net.as_str()) {
                accounts.push(json!({"id": id, "network": net, "config": br::account_config(c, id)?, "session": br::session_of(app, c, id)}));
            }
        }
        let key = crate::support_secrets::key(&app.cfg.data_dir).ok();
        let mut bots = Vec::new();
        let rows: Vec<(i64, String, String)> = c.prepare_cached("SELECT b.id, b.network, b.secret FROM br_bots b JOIN users u ON u.id = b.user_id AND u.kind = 'user' AND (u.suspended_at IS NULL OR u.suspended_until <= ?1) ORDER BY b.id")?.query_map([now_ms()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
        for (id, net, secret) in rows {
            let secrets = key.as_ref().and_then(|k| crate::support_secrets::open_as(k, &br::bot_owner(id), &secret));
            let Some(secrets) = secrets.filter(|_| on.contains(&net.as_str())) else { continue };
            let links: Vec<Value> = c.prepare_cached("SELECT id, external_id FROM br_links WHERE bot_id = ?1")?.query_map([id], |r| Ok(json!({"id": r.get::<_, i64>(0)?, "external": r.get::<_, String>(1)?})))?.collect::<rusqlite::Result<_>>()?;
            bots.push(json!({"id": id, "network": net, "secrets": secrets, "links": links}));
        }
        let b = &app.cfg.bridges;
        Ok(Ok(json!({"accounts": accounts, "bots": bots, "telegram": {"api_id": b.telegram_api_id, "api_hash": b.telegram_api_hash}, "history_days": b.history_days})))
    })
}

fn owner_of(c: &Connection, account: i64) -> rusqlite::Result<Option<i64>> {
    c.query_row_cached("SELECT user_id FROM br_accounts WHERE id = ?1", [account], |r| r.get(0)).optional()
}

/// `POST …/account {account, state?: connecting | login | on | error | signed_out, step?, name?,
/// error?, session?}`.
async fn account(State(app): S, h: HeaderMap, Json(p): Json<Value>) -> Response {
    with(&app, &h, |app, c| {
        let Some(id) = p["account"].as_i64() else { return Ok(Err("account")) };
        let Some(user) = owner_of(c, id)? else { return Ok(Err("gone")) };
        if let Some(s) = p.get("session").filter(|s| !s.is_null()) {
            let Ok(sealed) = br::seal(app, &br::account_owner(id), s) else { return Ok(Err("session")) };
            c.execute("UPDATE br_accounts SET session = ?1 WHERE id = ?2", params![sealed, id])?;
        }
        if let Some(n) = p["name"].as_str() {
            c.execute("UPDATE br_accounts SET name = ?1 WHERE id = ?2", params![clean_name(n, MAX_NAME), id])?;
        }
        if let Some(st) = p["state"].as_str() {
            if !matches!(st, "connecting" | "login" | "on" | "error" | "signed_out") {
                return Ok(Err("state"));
            }
            // A step: what the person must do next. Only what the apps know how to show.
            let step = p.get("step").filter(|s| matches!(s["kind"].as_str(), Some("code" | "password" | "qr"))).map(|s| {
                json!({"kind": s["kind"], "hint": s["hint"].as_str().map(|h| clean(h, 200)), "qr": s["qr"].as_str().filter(|q| q.len() <= 1_000), "wrong": s["wrong"] == true}).to_string()
            });
            let err = p["error"].as_str().map(|e| clean(e, 300)).filter(|e| !e.is_empty());
            c.execute("UPDATE br_accounts SET state = ?1, step = ?2, error = ?3 WHERE id = ?4", params![st, step, err, id])?;
            if st == "signed_out" {
                c.execute("UPDATE br_accounts SET session = NULL WHERE id = ?1", [id])?;
            }
        }
        if p.get("state").is_some() || p.get("name").is_some() {
            br::tell_account(app, c, user, id);
        }
        Ok(Ok(json!({})))
    })
}

struct Room {
    id: i64,
    new: bool,
}

fn room(c: &Connection, account: i64, ext: &str, name: Option<&str>, kind: Option<&str>, locked: Option<bool>) -> rusqlite::Result<Room> {
    let ext = clean(ext, MAX_ID);
    let had: Option<i64> = c.query_row_cached("SELECT id FROM br_rooms WHERE account_id = ?1 AND external_id = ?2", params![account, ext], |r| r.get(0)).optional()?;
    let name = name.map(|n| clean_name(n, MAX_NAME)).filter(|n| !n.is_empty());
    let kind = kind.filter(|k| matches!(*k, "dm" | "group"));
    if let Some(id) = had {
        c.prepare_cached("UPDATE br_rooms SET name = COALESCE(?1, name), kind = COALESCE(?2, kind), locked = COALESCE(?3, locked) WHERE id = ?4")?.execute(params![name, kind, locked, id])?;
        return Ok(Room { id, new: false });
    }
    let kind = kind.unwrap_or("dm");
    // A group is quiet until its owner says otherwise: its app on the phone rings already.
    c.prepare_cached("INSERT INTO br_rooms (account_id, external_id, name, kind, muted, locked) VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?.execute(params![
        account,
        ext,
        name.unwrap_or_else(|| ext.clone()),
        kind,
        kind == "group",
        locked.unwrap_or(false)
    ])?;
    Ok(Room { id: c.last_insert_rowid(), new: true })
}

/// `POST …/rooms {account, rooms: [{id, name, kind: dm | group, locked?}]}`.
async fn rooms(State(app): S, h: HeaderMap, Json(p): Json<Value>) -> Response {
    with(&app, &h, |app, c| {
        let Some(id) = p["account"].as_i64() else { return Ok(Err("account")) };
        let Some(user) = owner_of(c, id)? else { return Ok(Err("gone")) };
        let tx = c.unchecked_transaction()?;
        for r in p["rooms"].as_array().into_iter().flatten().take(2_000) {
            if let Some(ext) = r["id"].as_str().filter(|e| !e.is_empty()) {
                room(&tx, id, ext, r["name"].as_str(), r["kind"].as_str(), r["locked"].as_bool())?;
            }
        }
        tx.commit()?;
        app.hub.send_user(user, &event("bridge.rooms", json!({"account": id})), None);
        Ok(Ok(json!({})))
    })
}

/// `POST …/messages {account, messages: [{room, room_name?, kind?, id, author?, mine?, text, at?,
/// op?: new | edit | delete, old?}]}`. `old`: history, already read.
async fn messages(State(app): S, h: HeaderMap, Json(p): Json<Value>) -> Response {
    with(&app, &h, |app, c| {
        let Some(id) = p["account"].as_i64() else { return Ok(Err("account")) };
        let Some(user) = owner_of(c, id)? else { return Ok(Err("gone")) };
        let now = now_ms();
        let tx = c.unchecked_transaction()?;
        let mut say: Vec<(i64, i64, bool)> = Vec::new();
        let mut history = false;
        for m in p["messages"].as_array().into_iter().flatten().take(2_000) {
            let Some(mx) = m["id"].as_str().filter(|x| !x.is_empty()).map(|x| clean(x, MAX_ID)) else { continue };
            let Some(rx) = m["room"].as_str().filter(|x| !x.is_empty()) else {
                // Telegram does not say where: the number is this account's own.
                if m["op"] == "delete" {
                    let found: Option<(i64, i64)> = tx
                        .query_row_cached("SELECT m.id, m.room_id FROM br_rooms r JOIN br_messages m ON m.room_id = r.id AND m.external_id = ?2 WHERE r.account_id = ?1 LIMIT 1", params![id, mx], |x| Ok((x.get(0)?, x.get(1)?)))
                        .optional()?;
                    if let Some((x, r)) = found {
                        tx.execute("UPDATE br_messages SET deleted = 1, body = '' WHERE id = ?1", [x])?;
                        say.push((r, x, false));
                    }
                }
                continue;
            };
            let r = room(&tx, id, rx, m["room_name"].as_str(), m["kind"].as_str(), None)?;
            let had: Option<i64> = tx.query_row_cached("SELECT id FROM br_messages WHERE room_id = ?1 AND external_id = ?2", params![r.id, mx], |x| x.get(0)).optional()?;
            match (m["op"].as_str().unwrap_or("new"), had) {
                ("delete", Some(x)) => {
                    tx.execute("UPDATE br_messages SET deleted = 1, body = '' WHERE id = ?1", [x])?;
                    say.push((r.id, x, false));
                }
                ("edit", Some(x)) => {
                    tx.execute("UPDATE br_messages SET body = ?1, edited = 1 WHERE id = ?2 AND deleted = 0", params![clean(m["text"].as_str().unwrap_or(""), br::MAX_BODY), x])?;
                    say.push((r.id, x, false));
                }
                ("new", None) => {
                    let text = clean(m["text"].as_str().unwrap_or(""), br::MAX_BODY);
                    if text.is_empty() {
                        continue;
                    }
                    // Another network's clock: never in the future.
                    let ts = m["at"].as_i64().unwrap_or(now).clamp(0, now);
                    let (mine, old) = (m["mine"] == true, m["old"] == true);
                    // The network tells of what was just sent from here before `done` does.
                    let sent: Option<i64> = if mine && !old {
                        tx.query_row_cached("SELECT id FROM br_messages WHERE room_id = ?1 AND delivery = 'sending' AND external_id IS NULL AND body = ?2 ORDER BY id LIMIT 1", params![r.id, text], |x| x.get(0)).optional()?
                    } else {
                        None
                    };
                    if let Some(x) = sent {
                        tx.execute("UPDATE br_messages SET external_id = ?1, delivery = 'sent', claimed_at = NULL WHERE id = ?2", params![mx, x])?;
                        say.push((r.id, x, false));
                        continue;
                    }
                    tx.prepare_cached("INSERT INTO br_messages (room_id, external_id, author, mine, body, delivery, ts) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?.execute(params![
                        r.id,
                        mx,
                        clean_name(m["author"].as_str().unwrap_or(""), MAX_NAME),
                        mine,
                        text,
                        mine.then_some("sent"),
                        ts
                    ])?;
                    let x = tx.last_insert_rowid();
                    tx.prepare_cached("UPDATE br_rooms SET last_at = MAX(COALESCE(last_at, 0), ?1), last_read = CASE WHEN ?2 THEN ?3 ELSE last_read END WHERE id = ?4")?.execute(params![ts, mine || old, x, r.id])?;
                    if old {
                        history = true;
                    } else {
                        say.push((r.id, x, !mine));
                    }
                }
                _ => {}
            }
            history |= r.new;
        }
        tx.commit()?;
        // History comes in bulk: the app asks for its list once.
        if history {
            app.hub.send_user(user, &event("bridge.rooms", json!({"account": id})), None);
        }
        for (r, x, notify) in say {
            let (Some(room), Some(msg)) = (br::room_json(c, r)?, br::msg_json(c, x)?) else { continue };
            let notify = notify && room["muted"] == false;
            app.hub.send_user(user, &event("bridge.msg", json!({"message": msg, "room": room, "notify": notify})), None);
        }
        Ok(Ok(json!({})))
    })
}

/// `POST …/work` → `{work: [...], changed}` (`changed`: ask what should be running again):
/// sign-ins, answers and read marks from memory; accounts to sign out (`logout`),
/// messages to send (`send`) and what linked channels said (`link`), claimed until `done`.
async fn work(State(app): S, h: HeaderMap) -> Response {
    let mut first = Vec::new();
    if authorized(&app, &h).is_ok() {
        first = app.bridges.take();
    }
    with(&app, &h, |app, c| {
        let now = now_ms();
        let mut out = first;
        let tx = c.unchecked_transaction()?;
        tx.execute("UPDATE br_messages SET delivery = 'queued', claimed_at = NULL WHERE delivery = 'sending' AND claimed_at < ?1", [now - CLAIM_TIMEOUT_MS])?;
        let sends: Vec<Value> = tx
            .prepare_cached(
                "SELECT m.id, r.account_id, r.external_id, m.body FROM br_messages m JOIN br_rooms r ON r.id = m.room_id JOIN br_accounts a ON a.id = r.account_id
                 WHERE m.delivery = 'queued' AND a.state = 'on' ORDER BY m.id LIMIT 50",
            )?
            .query_map([], |r| Ok(json!({"type": "send", "message": r.get::<_, i64>(0)?, "account": r.get::<_, i64>(1)?, "room": r.get::<_, String>(2)?, "text": r.get::<_, String>(3)?})))?
            .collect::<rusqlite::Result<_>>()?;
        for s in &sends {
            tx.execute("UPDATE br_messages SET delivery = 'sending', claimed_at = ?1 WHERE id = ?2", params![now, s["message"].as_i64()])?;
        }
        out.extend(sends);
        let gone: Vec<(i64, String, String, Option<String>)> = tx
            .prepare_cached("SELECT account_id, network, config, session FROM br_gone WHERE claimed_at IS NULL OR claimed_at < ?1 LIMIT 20")?
            .query_map([now - CLAIM_TIMEOUT_MS], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (id, net, config, session) in gone {
            tx.execute("UPDATE br_gone SET claimed_at = ?1 WHERE account_id = ?2", params![now, id])?;
            out.push(json!({"type": "logout", "account": id, "network": net, "config": serde_json::from_str::<Value>(&config).unwrap_or_default(), "session": br::opened(app, id, session)}));
        }
        let base = app.public_url();
        let rows: Vec<(i64, i64, i64, String, String, i64)> = tx
            .prepare_cached(
                "SELECT o.id, l.bot_id, l.id, l.external_id, o.op, o.message_id FROM br_link_out o JOIN br_links l ON l.id = o.link_id
                 WHERE o.claimed_at IS NULL OR o.claimed_at < ?1 ORDER BY o.id LIMIT 50",
            )?
            .query_map([now - CLAIM_TIMEOUT_MS], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?
            .collect::<rusqlite::Result<_>>()?;
        for (oid, bot, link, ext, op, mid) in rows {
            let there: Option<String> = tx.query_row_cached("SELECT external_id FROM br_link_map WHERE link_id = ?1 AND message_id = ?2", params![link, mid], |r| r.get(0)).optional()?;
            let said = if op == "delete" { None } else { spoken(&tx, &base, mid)? };
            // Nothing to say (only a card), or nothing there to change: done already.
            if op != "new" && there.is_none() || op != "delete" && said.is_none() {
                tx.execute("DELETE FROM br_link_out WHERE id = ?1", [oid])?;
                continue;
            }
            tx.execute("UPDATE br_link_out SET claimed_at = ?1 WHERE id = ?2", params![now, oid])?;
            let (author, avatar, text) = said.unwrap_or_default();
            out.push(json!({"type": "link", "out": oid, "bot": bot, "link": link, "external": ext, "op": op, "message": there, "author": author, "avatar": avatar, "text": text}));
        }
        tx.commit()?;
        Ok(Ok(json!({"work": out, "changed": app.bridges.take_changed()})))
    })
}

/// Username, display name, avatar, text, deleted, extra.
type SpokenRow = (String, String, Option<String>, String, bool, Option<String>);

/// A channel message as it is told elsewhere: (who, their picture, what). Files by name.
fn spoken(c: &Connection, base: &str, id: i64) -> rusqlite::Result<Option<(String, Option<String>, String)>> {
    let row: Option<SpokenRow> = c
        .query_row_cached(
            "SELECT u.username, u.display_name, u.avatar, m.text, m.deleted, m.extra FROM messages m JOIN users u ON u.id = m.from_id WHERE m.id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .optional()?;
    let Some((user, display, avatar, mut text, false, extra)) = row else { return Ok(None) };
    let extra: Value = extra.and_then(|e| serde_json::from_str(&e).ok()).unwrap_or_default();
    // Encrypted since (the channel was turned end-to-end encrypted): nothing goes out.
    if extra.get("e2ee_ch").is_some() || extra.get("e2ee").is_some() {
        return Ok(None);
    }
    let files: Vec<String> = c.prepare_cached("SELECT name FROM attachments WHERE message_id = ?1")?.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    for f in files {
        text.push_str(&format!("{}📎 {f}", if text.is_empty() { "" } else { "\n" }));
    }
    if text.trim().is_empty() {
        return Ok(None);
    }
    // Somebody from a third network, through another link: under their own name.
    let who = extra["bridge"]["name"].as_str().map(str::to_string).unwrap_or(if display.is_empty() { user } else { display });
    Ok(Some((who, avatar.map(|a| format!("{base}/media/a/{a}.png")), crate::i18n::render_text(&text, crate::i18n::DEFAULT).into_owned())))
}

/// `POST …/done {message | out | gone (an account signed out), status: sent | failed, external_id?, error?}`.
async fn done(State(app): S, h: HeaderMap, Json(p): Json<Value>) -> Response {
    with(&app, &h, |app, c| {
        let ext = p["external_id"].as_str().map(|e| clean(e, MAX_ID)).filter(|e| !e.is_empty());
        if let Some(o) = p["out"].as_i64() {
            let row: Option<(i64, i64)> = c.query_row_cached("SELECT link_id, message_id FROM br_link_out WHERE id = ?1", [o], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
            if let (Some((link, m)), Some(e)) = (row, &ext) {
                c.execute("INSERT OR IGNORE INTO br_link_map (link_id, message_id, external_id, created) VALUES (?1, ?2, ?3, ?4)", params![link, m, e, now_ms()])?;
            }
            c.execute("DELETE FROM br_link_out WHERE id = ?1", [o])?;
            return Ok(Ok(json!({})));
        }
        if let Some(g) = p["gone"].as_i64() {
            c.execute("DELETE FROM br_gone WHERE account_id = ?1", [g])?;
            return Ok(Ok(json!({})));
        }
        let Some(id) = p["message"].as_i64() else { return Ok(Err("message")) };
        let st = match p["status"].as_str() {
            Some(s @ ("sent" | "failed")) => s,
            _ => return Ok(Err("status")),
        };
        let row: Option<(i64, i64)> =
            c.query_row_cached("SELECT m.room_id, a.user_id FROM br_messages m JOIN br_rooms r ON r.id = m.room_id JOIN br_accounts a ON a.id = r.account_id WHERE m.id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        let Some((room, user)) = row else { return Ok(Err("gone")) };
        let tx = c.unchecked_transaction()?;
        if let Some(e) = &ext {
            // The network told of it before this did, in other words: one of the two stays.
            let twin: Option<i64> = tx.query_row_cached("SELECT id FROM br_messages WHERE room_id = ?1 AND external_id = ?2 AND id <> ?3", params![room, e, id], |r| r.get(0)).optional()?;
            if let Some(t) = twin {
                tx.execute("DELETE FROM br_messages WHERE id = ?1", [t])?;
                app.hub.send_user(user, &event("bridge.msg.gone", json!({"room": room, "id": t})), None);
            }
        }
        tx.execute(
            "UPDATE br_messages SET delivery = ?1, external_id = COALESCE(?2, external_id), error = ?3, claimed_at = NULL WHERE id = ?4",
            params![st, ext, p["error"].as_str().map(|e| clean(e, 300)), id],
        )?;
        tx.commit()?;
        if let (Some(r), Some(m)) = (br::room_json(c, room)?, br::msg_json(c, id)?) {
            app.hub.send_user(user, &event("bridge.msg", json!({"message": m, "room": r, "notify": false})), None);
        }
        Ok(Ok(json!({})))
    })
}

/// `POST …/bot {bot, state: on | error, name?, error?, url?, channels?: [{id, name, group?}]}`.
async fn bot(State(app): S, h: HeaderMap, Json(p): Json<Value>) -> Response {
    with(&app, &h, |app, c| {
        let Some(id) = p["bot"].as_i64() else { return Ok(Err("bot")) };
        let Some(user): Option<i64> = c.query_row_cached("SELECT user_id FROM br_bots WHERE id = ?1", [id], |r| r.get(0)).optional()? else { return Ok(Err("gone")) };
        let st = if p["state"] == "on" { "on" } else { "error" };
        c.execute("UPDATE br_bots SET state = ?1, error = ?2, name = COALESCE(?3, name) WHERE id = ?4", params![st, p["error"].as_str().map(|e| clean(e, 300)), p["name"].as_str().map(|n| clean_name(n, MAX_NAME)), id])?;
        if let Some(u) = p["url"].as_str().filter(|u| u.starts_with("https://") && u.len() <= 500) {
            c.execute("UPDATE br_bots SET url = ?1 WHERE id = ?2", params![u, id])?;
        }
        if let Some(list) = p["channels"].as_array() {
            let list: Vec<Value> = list
                .iter()
                .take(1_000)
                .filter_map(|x| Some(json!({"id": clean(x["id"].as_str()?, MAX_ID), "name": clean_name(x["name"].as_str()?, MAX_NAME), "group": x["group"].as_str().map(|g| clean_name(g, MAX_NAME))})))
                .collect();
            c.execute("UPDATE br_bots SET channels = ?1 WHERE id = ?2", params![json!(list).to_string(), id])?;
        }
        br::tell_bots(app, c, user);
        Ok(Ok(json!({})))
    })
}

/// `POST …/link {link, id, op?: new | edit | delete, author, text}`: said in a linked channel
/// elsewhere.
async fn link(State(app): S, h: HeaderMap, Json(p): Json<Value>) -> Response {
    if let Err(r) = authorized(&app, &h) {
        return r;
    }
    let Some(id) = p["link"].as_i64() else { return bad("link") };
    let Some(ext) = p["id"].as_str().map(|e| clean(e, MAX_ID)).filter(|e| !e.is_empty()) else { return bad("id") };
    // Somebody there cannot call everyone here, whatever this channel's members may do.
    let mut text = clean(p["text"].as_str().unwrap_or(""), crate::api::MAX_TEXT - 100);
    if crate::api::inbox::called(&text).1 {
        text = text.replace('@', "@\u{2060}");
    }
    let text = clean(&text, crate::api::MAX_TEXT);
    let found = {
        let c = app.db.lock().unwrap();
        let l = c
            .query_row_cached("SELECT l.webhook_user, l.channel_id, b.network FROM br_links l JOIN br_bots b ON b.id = l.bot_id WHERE l.id = ?1", [id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?)))
            .optional();
        let l = match l {
            Ok(Some(l)) => l,
            Ok(None) => return (StatusCode::NOT_FOUND, "gone").into_response(),
            Err(e) => return internal(e),
        };
        let had: Option<i64> = c.query_row_cached("SELECT message_id FROM br_link_map WHERE link_id = ?1 AND external_id = ?2", params![id, ext], |r| r.get(0)).optional().ok().flatten();
        (l, had)
    };
    let ((user, channel, net), had) = found;
    let r = match (p["op"].as_str().unwrap_or("new"), had) {
        ("new", None) if !text.is_empty() => {
            let name = clean_name(p["author"].as_str().unwrap_or(""), 60);
            let extra = json!({"bridge": {"network": net, "name": if name.is_empty() { net.clone() } else { name }}});
            crate::api::post_from_server_extra(&app, user, channel, &text, Some(&extra)).map(|m| {
                let c = app.db.lock().unwrap();
                let _ = c.execute("INSERT OR IGNORE INTO br_link_map (link_id, message_id, external_id, created) VALUES (?1, ?2, ?3, ?4)", params![id, m, ext, now_ms()]);
            })
        }
        ("edit", Some(m)) if !text.is_empty() => crate::api::bridge_edit(&app, m, user, &text),
        ("delete", Some(m)) => crate::api::bridge_delete(&app, m, user),
        _ => Ok(()),
    };
    match r {
        Ok(()) => Json(json!({})).into_response(),
        // The channel is gone, encrypted now, or the bridge was muted: not to be tried again.
        Err(e) => Json(json!({"refused": e.code})).into_response(),
    }
}
