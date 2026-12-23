//! Yönetim → Komutlar (karar 0047 §3): every command (built-in and the bots'), on or off,
//! the lowest role that may use it and the channels it works in.
//!
//! * `GET  /api/admin/commands` — `{commands, roles, channels}`
//! * `POST /api/admin/commands` — `{key, enabled?, min_role?: id|null, channels?: [name]}`;
//!   `reset: true` goes back to the defaults (the bot's own choices for bot commands)
//!
//! Changes go to everyone connected as `commands.changed`, so the apps refresh their menus.

use super::*;
use crate::api::commands::{self as cmds, Kind};

fn channel_names(c: &rusqlite::Connection, ids: &[i64]) -> Vec<String> {
    ids.iter().filter_map(|id| db::channel_by_id(c, *id).ok().flatten().map(|ch| ch.name)).collect()
}

fn perm_label(bit: u64) -> Option<String> {
    crate::perms::LIST.iter().find(|x| x.0 == bit).map(|x| tx!(x.2))
}

fn list_json(app: &App) -> Result<Value, Response> {
    let c = app.db.lock().unwrap();
    let all = cmds::all(&c).map_err(|e| internal(e.msg))?;
    let st = cmds::settings(&c).map_err(|e| internal(e.msg))?;
    let mut out = Vec::new();
    for cmd in &all {
        let s = cmd.setting(&st);
        let mut v = cmd.to_json(&cmd.name);
        v["key"] = cmd.key.clone().into();
        v["enabled"] = s.enabled.into();
        v["min_role"] = json!(s.min_role);
        v["channels"] = json!(channel_names(&c, &s.channels.unwrap_or_default()));
        v["custom"] = st.contains_key(&cmd.key).into();
        match &cmd.kind {
            Kind::Builtin { perm, dm } => {
                v["needs"] = json!(if *perm == 0 { None } else { perm_label(*perm) });
                v["dm"] = (*dm).into();
            }
            Kind::Bot { bot, .. } => {
                v["online"] = app.hub.is_online(*bot).into();
                v["default_min_role"] = json!(cmd.default_min_role);
                v["default_channels"] = json!(channel_names(&c, &cmd.default_channels));
            }
        }
        out.push(v);
    }
    let roles: Vec<Value> = crate::perms::roles(&c)
        .map_err(internal)?
        .into_iter()
        .map(|r| json!({"id": r.id, "name": r.name, "color": r.color, "position": r.position, "builtin": r.builtin}))
        .collect();
    let channels: Vec<String> = db::all_channels(&c).map_err(internal)?.into_iter().filter(|(ch, _)| ch.kind != "voice" && ch.kind != "ptt").map(|(ch, _)| ch.name).collect();
    Ok(json!({ "commands": out, "roles": roles, "channels": channels }))
}

pub async fn list(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    admin_user(&app, &headers)?;
    Ok(Json(list_json(&app)?))
}

#[derive(Deserialize)]
pub struct SaveReq {
    key: String,
    #[serde(default)]
    enabled: Option<bool>,
    #[serde(default, deserialize_with = "double_option")]
    min_role: Option<Option<i64>>,
    #[serde(default)]
    channels: Option<Vec<String>>,
    #[serde(default)]
    reset: bool,
}

/// `"min_role": null` (everyone) differs from leaving `min_role` out (no change).
fn double_option<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Option<i64>>, D::Error> {
    Ok(Some(Option::deserialize(d)?))
}

pub async fn save(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<SaveReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    {
        let c = app.db.lock().unwrap();
        let all = cmds::all(&c).map_err(|e| internal(e.msg))?;
        let cmd = all.iter().find(|x| x.key == req.key).ok_or_else(|| fail(StatusCode::NOT_FOUND, tx!("admin.err.no_command")))?;
        if req.reset {
            c.execute("DELETE FROM command_settings WHERE key = ?1", [&cmd.key]).map_err(internal)?;
        } else {
            let st = cmds::settings(&c).map_err(|e| internal(e.msg))?;
            let cur = st.get(&cmd.key).cloned().unwrap_or(cmds::Setting { enabled: true, min_role: None, channels: None });
            let enabled = req.enabled.unwrap_or(cur.enabled);
            let min_role = match req.min_role {
                Some(Some(id)) => {
                    crate::perms::role(&c, id).map_err(internal)?.ok_or_else(|| bad(tx!("admin.err.no_role")))?;
                    Some(id).filter(|id| *id != crate::perms::EVERYONE)
                }
                Some(None) => None,
                None => cur.min_role,
            };
            let channels = match &req.channels {
                Some(list) => {
                    let mut ids = Vec::new();
                    for n in list.iter().map(|x| x.trim()).filter(|x| !x.is_empty()) {
                        let n = if n.starts_with('#') { n.to_string() } else { format!("#{n}") };
                        ids.push(db::channel_by_name(&c, &n).map_err(internal)?.ok_or_else(|| bad(tx!("admin.err.no_channel_named", channel = n)))?.id);
                    }
                    Some(ids)
                }
                None => cur.channels,
            };
            c.execute(
                "INSERT OR REPLACE INTO command_settings (key, enabled, min_role, channels) VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![cmd.key, enabled as i64, min_role, channels.map(|x| json!(x).to_string())],
            )
            .map_err(internal)?;
        }
        let _ = crate::audit::log(&c, me.id, "command.update", Some(&format!("/{}", cmd.name)), json!({"key": cmd.key, "enabled": req.enabled, "min_role": req.min_role, "channels": req.channels, "reset": req.reset}));
    }
    app.hub.send_all(&crate::hub::event("commands.changed", json!({})));
    Ok(Json(list_json(&app)?))
}
