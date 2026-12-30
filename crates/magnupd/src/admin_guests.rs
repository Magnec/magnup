//! Yönetim → Misafirler (5.2, karar 0064): what guests may do, the three ways in, who is
//! here now, links; for the owner and admins. One endpoint, `POST /api/admin/guests` with
//! `{m, p}`.

use super::*;
use crate::api::guests as live;
use crate::guests as g;
use crate::settings::GuestSettings;

#[derive(Deserialize)]
pub struct GuestsReq {
    m: String,
    #[serde(default)]
    p: Value,
}

fn api_err(e: crate::api::ApiError) -> Response {
    let status = match e.code {
        magnup_proto::code::NOT_FOUND => StatusCode::NOT_FOUND,
        magnup_proto::code::FORBIDDEN => StatusCode::FORBIDDEN,
        magnup_proto::code::INTERNAL => StatusCode::INTERNAL_SERVER_ERROR,
        _ => StatusCode::BAD_REQUEST,
    };
    fail(status, e.msg)
}

fn settings_json(s: &GuestSettings) -> Value {
    json!({
        "read_channels": s.read_channels, "enabled": s.enabled, "invites": s.invites, "links": s.links, "open": s.open, "called": g::mask_json(s.called), "open_can": g::mask_json(s.open_can),
        "games_off": s.games_off, "open_channels": s.open_channels, "open_games": s.open_games, "approve": s.approve, "hours": s.hours, "uses": s.uses,
        "open_max": s.open_max, "per_address": s.per_address, "open_slow": s.open_slow, "roles": s.roles, "button": s.button(),
    })
}

fn page(app: &App) -> Result<Value, Response> {
    let (channels, roles) = {
        let c = app.db.lock().unwrap();
        // Encrypted and telsiz channels take no guests; a private one says so.
        let channels: Vec<Value> = db::all_channels(&c)
            .map_err(internal)?
            .into_iter()
            .filter(|(ch, _)| ch.e2ee.is_none() && ch.kind != "ptt")
            .map(|(ch, n)| json!({"id": ch.id, "name": ch.name, "kind": ch.kind, "private": ch.private, "members": n}))
            .collect();
        let roles: Vec<Value> = crate::perms::roles(&c).map_err(internal)?.into_iter().filter(|r| r.id != crate::perms::EVERYONE && r.perms & crate::perms::ADMIN == 0).map(|r| json!({"id": r.id, "name": r.name, "color": r.color})).collect();
        (channels, roles)
    };
    let games: Vec<Value> = crate::games::KINDS.iter().map(|k| json!({"key": k.key, "name": k.name()})).collect();
    let st = app.settings();
    let mut out = json!({"settings": settings_json(&st.guests), "channels": channels, "roles": roles, "games": games, "rules": !st.rules.trim().is_empty(), "games_disabled": st.games.disabled});
    let here = live::list(app, None).map_err(api_err)?;
    out["waiting"] = here["waiting"].clone();
    out["inside"] = here["inside"].clone();
    out["levels"] = json!({
        "called": g::LEVELS.iter().enumerate().map(|(i, k)| (k.to_string(), g::mask_json(g::level(i as u8, false)))).collect::<serde_json::Map<_, _>>(),
        "open_can": g::LEVELS.iter().enumerate().map(|(i, k)| (k.to_string(), g::mask_json(g::level(i as u8, true)))).collect::<serde_json::Map<_, _>>(),
    });
    out["links_list"] = live::links(app, None).map_err(api_err)?["links"].clone();
    Ok(out)
}

/// Settings from the panel, each within its limits; what it does not name stays.
fn read(app: &App, p: &Value) -> Result<GuestSettings, Response> {
    let mut s = app.settings().guests;
    let flag = |k: &str, old: bool| p[k].as_bool().unwrap_or(old);
    let num = |k: &str, old: i64, lo: i64, hi: i64| p[k].as_i64().unwrap_or(old).clamp(lo, hi);
    s.enabled = flag("enabled", s.enabled);
    s.invites = flag("invites", s.invites);
    s.links = flag("links", s.links);
    s.open = flag("open", s.open);
    s.approve = flag("approve", s.approve);
    s.called = g::mask_from(&p["called"], s.called);
    s.open_can = g::mask_from(&p["open_can"], s.open_can);
    s.hours = num("hours", s.hours, 1, 24 * 30);
    s.uses = num("uses", s.uses, 1, 500);
    s.open_max = num("open_max", s.open_max, 1, 1000);
    s.per_address = num("per_address", s.per_address, 1, 100);
    s.open_slow = num("open_slow", s.open_slow, 0, 600);
    let keys = |k: &str| -> Option<Vec<String>> { p[k].as_array().map(|a| crate::games::KINDS.iter().filter(|x| a.iter().any(|v| v.as_str() == Some(x.key))).map(|x| x.key.to_string()).collect()) };
    if let Some(v) = keys("games_off") {
        s.games_off = v;
    }
    if let Some(v) = keys("open_games") {
        s.open_games = v;
    }
    let ids = |k: &str| -> Option<Vec<i64>> { p[k].as_array().map(|a| a.iter().filter_map(Value::as_i64).collect()) };
    let c = app.db.lock().unwrap();
    if let Some(v) = ids("open_channels") {
        s.open_channels.clear();
        for id in v {
            match db::channel_by_id(&c, id).map_err(internal)? {
                Some(ch) if ch.e2ee.is_none() && ch.kind != "ptt" && !s.open_channels.contains(&id) => s.open_channels.push(id),
                _ => {}
            }
        }
    }
    if let Some(v) = ids("read_channels") {
        s.read_channels.clear();
        for id in v {
            match db::channel_by_id(&c, id).map_err(internal)? {
                Some(ch) if ch.e2ee.is_none() && matches!(ch.kind.as_str(), "text" | "forum") && !s.read_channels.contains(&id) => s.read_channels.push(id),
                _ => {}
            }
        }
    }
    if let Some(v) = ids("roles") {
        s.roles.clear();
        for id in v {
            if id != crate::perms::EVERYONE && crate::perms::role(&c, id).map_err(internal)?.is_some() && !s.roles.contains(&id) {
                s.roles.push(id);
            }
        }
    }
    if s.open && s.enabled && s.open_channels.is_empty() && s.open_games.is_empty() {
        return Err(bad(tx!("admin.guests.err.nowhere")));
    }
    Ok(s)
}

pub async fn admin_guests(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<GuestsReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    // Ending visits touches voice, tables and many connections: off the async threads.
    tokio::task::spawn_blocking(move || run(&app, &me, &req)).await.map_err(internal)?.map(Json)
}

fn run(app: &Arc<App>, me: &db::UserRow, req: &GuestsReq) -> Result<Value, Response> {
    let p = &req.p;
    let id = || p["id"].as_i64().ok_or_else(|| bad(tx!("admin.err.id_required")));
    match req.m.as_str() {
        "get" => {}
        "save" => {
            let new = read(app, p)?;
            let mut st = app.settings();
            let before = settings_json(&st.guests);
            let after = settings_json(&new);
            st.guests = new;
            app.save_settings(st).map_err(internal)?;
            live::rules_changed(app);
            // What changed, by name.
            let what: Vec<&String> = after.as_object().map(|o| o.keys().filter(|k| before[k.as_str()] != after[k.as_str()]).collect()).unwrap_or_default();
            let _ = crate::audit::log(&app.db.lock().unwrap(), me.id, "guests.settings", None, json!({"changed": what, "enabled": after["enabled"], "open": after["open"]}));
            app.hub.send_all(&crate::hub::event("server.updated", json!({ "server": app.info() })));
        }
        "admit" => {
            live::admit(app, me.id, id()?).map_err(api_err)?;
        }
        "remove" => {
            live::remove(app, me.id, id()?, p["ban"].as_bool() == Some(true), "removed").map_err(api_err)?;
        }
        "revoke" => {
            live::revoke(app, me.id, id()?).map_err(api_err)?;
        }
        // A guest with everything they wrote, also after they left.
        "erase" => {
            let id = id()?;
            let name = {
                let c = app.db.lock().unwrap();
                db::user_by_id(&c, id).map_err(internal)?.filter(|u| u.kind == "guest").map(|u| u.username).ok_or_else(|| fail(StatusCode::NOT_FOUND, tx!("admin.err.no_user")))?
            };
            live::erase(app, me.id, id, &name).map_err(api_err)?;
        }
        "close" => {
            let mut st = app.settings();
            st.guests.enabled = false;
            app.save_settings(st).map_err(internal)?;
            let n = live::close_all(app).map_err(api_err)?;
            live::rules_changed(app);
            let _ = crate::audit::log(&app.db.lock().unwrap(), me.id, "guests.close", None, json!({"ended": n}));
            app.hub.send_all(&crate::hub::event("server.updated", json!({ "server": app.info() })));
        }
        "past" => {
            let c = app.db.lock().unwrap();
            let mut st = c
                .prepare("SELECT u.id, u.username, u.display_name, g.via, g.created, g.ended, (SELECT COUNT(*) FROM messages m WHERE m.from_id = u.id AND m.deleted = 0), b.username FROM guests g JOIN users u ON u.id = g.user_id LEFT JOIN users b ON b.id = g.by_id WHERE g.state = 'ended' ORDER BY g.ended DESC LIMIT 200")
                .map_err(internal)?;
            let rows: Vec<Value> = st
                .query_map([], |r| {
                    Ok(json!({"id": r.get::<_, i64>(0)?, "user": r.get::<_, String>(1)?, "name": r.get::<_, String>(2)?, "via": r.get::<_, String>(3)?, "since": r.get::<_, i64>(4)?,
                              "ended": r.get::<_, Option<i64>>(5)?, "messages": r.get::<_, i64>(6)?, "by": r.get::<_, Option<String>>(7)?}))
                })
                .map_err(internal)?
                .collect::<rusqlite::Result<_>>()
                .map_err(internal)?;
            return Ok(json!({ "past": rows }));
        }
        _ => return Err(bad(tx!("error.unknown_method", method = req.m.as_str()))),
    }
    page(app)
}
