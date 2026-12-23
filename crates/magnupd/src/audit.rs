//! Audit log (karar 0039): who did what to whom, for moderators and the panel.

use rusqlite::{params, Connection};
use serde_json::{json, Value};

/// How long entries are kept unless the panel says otherwise.
pub const DEFAULT_DAYS: i64 = 90;

pub fn log(c: &Connection, actor: i64, action: &str, target: Option<&str>, data: Value) -> rusqlite::Result<()> {
    c.execute(
        "INSERT INTO audit (ts, actor, action, target, data) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![crate::util::now_ms(), actor, action, target, data.to_string()],
    )?;
    Ok(())
}

/// Drops entries older than `days` days.
pub fn prune(c: &Connection, days: i64) -> rusqlite::Result<usize> {
    c.execute("DELETE FROM audit WHERE ts < ?1", [crate::util::now_ms() - days.max(1) * 86_400_000])
}

/// Newest first; `before` is an entry id for paging.
pub fn list(c: &Connection, before: Option<i64>, actor: Option<i64>, action: Option<&str>, limit: i64) -> rusqlite::Result<Vec<Value>> {
    let mut st = c.prepare(
        "SELECT a.id, a.ts, COALESCE(u.username, '?'), a.action, a.target, a.data FROM audit a LEFT JOIN users u ON u.id = a.actor
         WHERE (?1 IS NULL OR a.id < ?1) AND (?2 IS NULL OR a.actor = ?2) AND (?3 IS NULL OR a.action LIKE ?3 || '%')
         ORDER BY a.id DESC LIMIT ?4",
    )?;
    let rows = st.query_map(params![before, actor, action, limit.clamp(1, 200)], |r| {
        let data: String = r.get(5)?;
        Ok(json!({
            "id": r.get::<_, i64>(0)?,
            "ts": r.get::<_, i64>(1)?,
            "actor": r.get::<_, String>(2)?,
            "action": r.get::<_, String>(3)?,
            "target": r.get::<_, Option<String>>(4)?,
            "data": serde_json::from_str::<Value>(&data).unwrap_or(Value::Null),
        }))
    })?;
    rows.collect()
}
