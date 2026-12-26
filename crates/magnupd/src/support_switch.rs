//! What the server's owner chose in the panel about the support centre and the bridges
//! (`/dashboard` → Destek): on or off, who opens workspaces, which networks. Kept in the
//! database and laid over `magnupd.toml` when the server starts; until something is saved
//! there, the file alone counts. A change restarts the server, so that every part starts (or
//! does not) from the same settings.

use crate::config::Config;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Map, Value};

const KEY: &str = "support_switch";
pub const NETWORKS: &[&str] = &["telegram", "matrix", "slack", "discord", "whatsapp"];

fn saved(c: &Connection) -> rusqlite::Result<Map<String, Value>> {
    let s: Option<String> = c.query_row("SELECT value FROM settings WHERE key = ?1", [KEY], |r| r.get(0)).optional()?;
    Ok(s.and_then(|s| serde_json::from_str::<Value>(&s).ok()).and_then(|v| v.as_object().cloned()).unwrap_or_default())
}

/// Lays the saved choices over the file's.
pub fn apply(c: &Connection, cfg: &mut Config) -> rusqlite::Result<()> {
    let v = saved(c)?;
    if let Some(on) = v.get("enabled").and_then(Value::as_bool) {
        cfg.support.enabled = on;
    }
    if let Some(w) = v.get("create").and_then(Value::as_str) {
        cfg.support.create = w.to_string();
    }
    if let Some(n) = v.get("networks").and_then(Value::as_array) {
        cfg.bridges.networks = n.iter().filter_map(Value::as_str).map(str::to_string).collect();
    }
    if let Some(id) = v.get("telegram_api_id").and_then(Value::as_i64) {
        cfg.bridges.telegram_api_id = id;
    }
    if let Some(h) = v.get("telegram_api_hash").and_then(Value::as_str) {
        cfg.bridges.telegram_api_hash = h.to_string();
    }
    Ok(())
}

/// Checks and keeps `{enabled?, create?, networks?, telegram_api_id?, telegram_api_hash?}`.
/// `Ok(true)`: something is different from how the server runs now. `Err`: the field that is
/// wrong.
pub fn save(c: &Connection, cfg: &Config, p: &Value) -> Result<rusqlite::Result<bool>, &'static str> {
    let p = p.as_object().filter(|o| !o.is_empty()).ok_or("enabled")?;
    let mut new = Map::new();
    for (k, v) in p {
        let clean = match k.as_str() {
            "enabled" => json!(v.as_bool().ok_or("enabled")?),
            "create" => json!(v.as_str().filter(|w| matches!(*w, "admins" | "everyone")).ok_or("create")?),
            "networks" => {
                let list: Vec<&str> = v.as_array().and_then(|a| a.iter().map(|n| n.as_str().filter(|n| NETWORKS.contains(n))).collect()).ok_or("networks")?;
                json!(NETWORKS.iter().filter(|n| list.contains(n)).collect::<Vec<_>>())
            }
            "telegram_api_id" => json!(v.as_i64().filter(|n| (1..=i64::from(i32::MAX)).contains(n)).ok_or("telegram_api_id")?),
            "telegram_api_hash" => json!(v.as_str().map(str::trim).filter(|h| h.len() == 32 && h.chars().all(|c| c.is_ascii_hexdigit())).ok_or("telegram_api_hash")?),
            _ => return Err("enabled"),
        };
        new.insert(k.clone(), clean);
    }
    let (id, hash) = (
        new.get("telegram_api_id").and_then(Value::as_i64).unwrap_or(cfg.bridges.telegram_api_id),
        new.get("telegram_api_hash").and_then(Value::as_str).unwrap_or(&cfg.bridges.telegram_api_hash),
    );
    if new.get("networks").is_some_and(|n| n.as_array().is_some_and(|a| a.iter().any(|n| n == "telegram"))) && (id <= 0 || hash.is_empty()) {
        return Err(if id <= 0 { "telegram_api_id" } else { "telegram_api_hash" });
    }
    Ok((|| {
        let mut all = saved(c)?;
        all.extend(new);
        c.execute("INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)", rusqlite::params![KEY, Value::Object(all).to_string()])?;
        let mut then = cfg.clone();
        apply(c, &mut then)?;
        let (a, b) = (&cfg.bridges, &then.bridges);
        Ok(cfg.support.enabled != then.support.enabled
            || cfg.support.create != then.support.create
            || a.networks != b.networks
            || a.telegram_api_id != b.telegram_api_id
            || a.telegram_api_hash != b.telegram_api_hash)
    })())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_over_the_file() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL)").unwrap();
        let mut cfg = Config::default();
        cfg.support.enabled = true;
        cfg.support.create = "everyone".into();
        cfg.bridges.networks = vec!["matrix".into()];
        let then = |c: &Connection| {
            let mut x = cfg.clone();
            apply(c, &mut x).unwrap();
            x
        };
        assert!(then(&c).support.enabled && then(&c).bridges.networks == ["matrix"], "nothing saved: the file");
        assert!(!save(&c, &cfg, &json!({"enabled": true})).unwrap().unwrap(), "as it runs already");
        assert!(save(&c, &cfg, &json!({"enabled": false})).unwrap().unwrap());
        assert!(!then(&c).support.enabled && then(&c).support.create == "everyone", "only what was said changes");
        assert_eq!(save(&c, &cfg, &json!({"networks": ["telegram"]})).err(), Some("telegram_api_id"));
        assert_eq!(save(&c, &cfg, &json!({"networks": ["telegram"], "telegram_api_id": 5})).err(), Some("telegram_api_hash"));
        for (bad, k) in [(json!({"create": "x"}), "create"), (json!({"networks": ["irc"]}), "networks"), (json!({"telegram_api_hash": "kisa"}), "telegram_api_hash"), (json!({"omni_token": "x"}), "enabled"), (json!({}), "enabled")] {
            assert_eq!(save(&c, &cfg, &bad).err(), Some(k), "{bad}");
        }
        assert!(save(&c, &cfg, &json!({"networks": ["slack", "telegram"], "telegram_api_id": 5, "telegram_api_hash": "0123456789abcdef0123456789abcdef"})).unwrap().unwrap());
        assert_eq!(then(&c).bridges.networks, ["telegram", "slack"]);
        assert!(save(&c, &cfg, &json!({"networks": []})).unwrap().unwrap());
        assert!(!then(&c).bridges.on() && then(&c).bridges.telegram_api_id == 5);
    }
}
