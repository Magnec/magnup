//! The bounded store of Yakındakiler items on one device ("elden ele": what it carries).
//!
//! SQLite (`nearby.db` in the app folder; in memory in tests). Limits: [`MAX_ITEMS`]
//! items, [`MAX_BYTES`] bytes, [`MAX_PER_AUTHOR`] items per author per server. When full,
//! expired items go first, then items already handed to the server, then the oldest
//! carried items of others; the device's own items leave only when they expire.

use magnup_proto::nearby::Item;
use rusqlite::{params, Connection, OptionalExtension};

pub const MAX_ITEMS: i64 = 5000;
pub const MAX_BYTES: i64 = 16 * 1024 * 1024;
pub const MAX_PER_AUTHOR: i64 = 300;
/// Hand-in attempts that the server answered with `error` before an item is given up
/// (it is still carried to others; one of them may hand it in).
pub const MAX_UPLOAD_TRIES: i64 = 8;
/// The first wait after a failed hand-in; it doubles with every try, up to [`MAX_RETRY_MS`].
pub const FIRST_RETRY_MS: i64 = 60_000;
pub const MAX_RETRY_MS: i64 = 6 * 3_600_000;

pub struct Store {
    db: Connection,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Added {
    New,
    Known,
    /// The author already has [`MAX_PER_AUTHOR`] newer items here.
    Full,
}

#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct Stats {
    pub items: i64,
    pub bytes: i64,
    pub own: i64,
    pub carried: i64,
    pub pending: i64,
    /// Not yet handed in because the server failed on them; tried again later.
    pub retrying: i64,
    /// Given up after [`MAX_UPLOAD_TRIES`] failed hand-ins.
    pub failed: i64,
}

impl Store {
    pub fn open(path: Option<&std::path::Path>) -> rusqlite::Result<Store> {
        let db = match path {
            Some(p) => Connection::open(p)?,
            None => Connection::open_in_memory()?,
        };
        db.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             CREATE TABLE IF NOT EXISTS items (
                 id TEXT PRIMARY KEY,
                 srv TEXT NOT NULL,
                 kind TEXT NOT NULL,
                 author INTEGER NOT NULL,
                 recipient INTEGER,
                 ts INTEGER NOT NULL,
                 expires INTEGER NOT NULL,
                 hops INTEGER NOT NULL,
                 size INTEGER NOT NULL,
                 own INTEGER NOT NULL DEFAULT 0,
                 uploaded INTEGER NOT NULL DEFAULT 0,
                 received INTEGER NOT NULL,
                 json TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS items_srv ON items (srv, kind, ts);
             CREATE INDEX IF NOT EXISTS items_expires ON items (expires);
             CREATE INDEX IF NOT EXISTS items_author ON items (srv, author, ts);",
        )?;
        // Hand-in retries (3.1 review): `uploaded` 0 = to hand in, 1 = handed in, 2 = given
        // up; `tries` failed attempts so far; `retry_at` not before this time.
        let has: bool = db.prepare("SELECT 1 FROM pragma_table_info('items') WHERE name = 'tries'")?.exists([])?;
        if !has {
            db.execute_batch("ALTER TABLE items ADD COLUMN tries INTEGER NOT NULL DEFAULT 0; ALTER TABLE items ADD COLUMN retry_at INTEGER NOT NULL DEFAULT 0;")?;
        }
        Ok(Store { db })
    }

    pub fn has(&self, id: &str) -> rusqlite::Result<bool> {
        Ok(self.db.query_row("SELECT 1 FROM items WHERE id = ?1", [id], |_| Ok(())).optional()?.is_some())
    }

    /// Keeps a checked item. `own`: made on this device.
    pub fn add(&self, item: &Item, own: bool, now: i64) -> rusqlite::Result<Added> {
        let r = self.insert(item, own, now)?;
        if r == Added::New {
            self.trim(now)?;
        }
        Ok(r)
    }

    /// Keeps several checked items from others (one `items` frame) in one transaction with
    /// one trim: a frame of 100 items is one disk sync, not 100 (on a phone those add up to
    /// a visible stall, and the Bluetooth path runs on the app's main thread).
    pub fn add_many(&self, items: &[Item], now: i64) -> rusqlite::Result<Vec<Added>> {
        let tx = self.db.unchecked_transaction()?;
        let mut out = Vec::with_capacity(items.len());
        for it in items {
            out.push(self.insert(it, false, now)?);
        }
        if out.contains(&Added::New) {
            self.trim(now)?;
        }
        tx.commit()?;
        Ok(out)
    }

    fn insert(&self, item: &Item, own: bool, now: i64) -> rusqlite::Result<Added> {
        if self.has(&item.id)? {
            return Ok(Added::Known);
        }
        if !own {
            let (n, oldest): (i64, Option<i64>) = self.db.query_row(
                "SELECT COUNT(*), MIN(ts) FROM items WHERE srv = ?1 AND author = ?2",
                params![item.srv(), item.cert.uid],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            if n >= MAX_PER_AUTHOR {
                if oldest.is_some_and(|o| o >= item.ts) {
                    return Ok(Added::Full);
                }
                self.db.execute(
                    "DELETE FROM items WHERE id = (SELECT id FROM items WHERE srv = ?1 AND author = ?2 AND own = 0 ORDER BY ts LIMIT 1)",
                    params![item.srv(), item.cert.uid],
                )?;
            }
        }
        let json = serde_json::to_string(item).unwrap_or_default();
        self.db.execute(
            "INSERT INTO items (id, srv, kind, author, recipient, ts, expires, hops, size, own, received, json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![item.id, item.srv(), item.kind, item.cert.uid, item.to, item.ts, item.expires(), item.hops, json.len() as i64, own, now, json],
        )?;
        Ok(Added::New)
    }

    /// Applies the limits.
    pub fn trim(&self, now: i64) -> rusqlite::Result<()> {
        self.db.execute("DELETE FROM items WHERE expires < ?1", [now])?;
        loop {
            let (n, bytes): (i64, i64) = self.db.query_row("SELECT COUNT(*), COALESCE(SUM(size), 0) FROM items", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
            if n <= MAX_ITEMS && bytes <= MAX_BYTES {
                return Ok(());
            }
            let over = ((n - MAX_ITEMS).max(0)).max(if bytes > MAX_BYTES { 50 } else { 0 }).clamp(1, 500);
            let gone = self.db.execute(
                "DELETE FROM items WHERE id IN (SELECT id FROM items WHERE own = 0 ORDER BY uploaded DESC, received LIMIT ?1)",
                [over],
            )?;
            if gone == 0 {
                return Ok(());
            }
        }
    }

    pub fn get(&self, id: &str) -> rusqlite::Result<Option<Item>> {
        let j: Option<String> = self.db.query_row("SELECT json FROM items WHERE id = ?1", [id], |r| r.get(0)).optional()?;
        Ok(j.and_then(|j| serde_json::from_str(&j).ok()))
    }

    /// Ids of live items of a server, sorted.
    pub fn ids(&self, srv: &str, now: i64) -> rusqlite::Result<Vec<String>> {
        let mut st = self.db.prepare("SELECT id FROM items WHERE srv = ?1 AND expires >= ?2 ORDER BY id")?;
        let rows = st.query_map(params![srv, now], |r| r.get(0))?;
        rows.collect()
    }

    /// A digest of [`Store::ids`]: two devices with the same digest have the same items.
    pub fn digest(&self, srv: &str, now: i64) -> rusqlite::Result<(String, usize)> {
        let ids = self.ids(srv, now)?;
        let mut ctx = ring::digest::Context::new(&ring::digest::SHA256);
        for id in &ids {
            ctx.update(id.as_bytes());
            ctx.update(b"\n");
        }
        let d = ctx.finish();
        Ok((magnup_proto::nearby::b64(&d.as_ref()[..16]), ids.len()))
    }

    /// Items for the screen: one server, optionally one kind and the private chat with one
    /// person (`me` and `peer`), newest last.
    pub fn list(&self, srv: &str, kind: Option<&str>, chat: Option<(i64, i64)>, limit: i64) -> rusqlite::Result<Vec<(Item, bool, bool)>> {
        let mut sql = String::from("SELECT json, own, uploaded = 1 FROM items WHERE srv = ?1");
        if kind.is_some() {
            sql.push_str(" AND kind = ?2");
        } else {
            sql.push_str(" AND ?2 IS NULL");
        }
        if chat.is_some() {
            sql.push_str(" AND ((author = ?3 AND recipient = ?4) OR (author = ?4 AND recipient = ?3))");
        } else {
            sql.push_str(" AND ?3 IS NULL AND ?4 IS NULL");
        }
        sql.push_str(" ORDER BY ts DESC LIMIT ?5");
        let mut st = self.db.prepare(&sql)?;
        let rows = st.query_map(params![srv, kind, chat.map(|c| c.0), chat.map(|c| c.1), limit], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, bool>(1)?, r.get::<_, bool>(2)?))
        })?;
        let mut out = Vec::new();
        for r in rows {
            let (j, own, up) = r?;
            if let Ok(it) = serde_json::from_str::<Item>(&j) {
                out.push((it, own, up));
            }
        }
        out.reverse();
        Ok(out)
    }

    /// Items of a server not yet handed to it and due (not waiting after a failure),
    /// oldest first.
    pub fn pending(&self, srv: &str, limit: i64, now: i64) -> rusqlite::Result<Vec<Item>> {
        let mut st = self.db.prepare("SELECT json FROM items WHERE srv = ?1 AND uploaded = 0 AND retry_at <= ?3 ORDER BY ts LIMIT ?2")?;
        let rows = st.query_map(params![srv, limit, now], |r| r.get::<_, String>(0))?;
        Ok(rows.filter_map(|r| r.ok()).filter_map(|j| serde_json::from_str(&j).ok()).collect())
    }

    /// The server failed on these items (`error`): they wait (1 min, doubling, at most 6 h)
    /// so newer items go first; after [`MAX_UPLOAD_TRIES`] they are given up.
    pub fn mark_failed(&self, ids: &[String], now: i64) -> rusqlite::Result<usize> {
        let tx = self.db.unchecked_transaction()?;
        let mut n = 0;
        for id in ids {
            n += tx.execute(
                "UPDATE items SET tries = tries + 1,
                     retry_at = ?2 + MIN(?3 * (1 << MIN(tries, 20)), ?4),
                     uploaded = CASE WHEN tries + 1 >= ?5 THEN 2 ELSE uploaded END
                 WHERE id = ?1 AND uploaded = 0",
                params![id, now, FIRST_RETRY_MS, MAX_RETRY_MS, MAX_UPLOAD_TRIES],
            )?;
        }
        tx.commit()?;
        Ok(n)
    }

    pub fn mark_uploaded(&self, ids: &[String]) -> rusqlite::Result<usize> {
        let mut n = 0;
        for id in ids {
            n += self.db.execute("UPDATE items SET uploaded = 1, retry_at = 0 WHERE id = ?1", [id])?;
        }
        Ok(n)
    }

    pub fn stats(&self, now: i64) -> rusqlite::Result<Stats> {
        self.db.execute("DELETE FROM items WHERE expires < ?1", [now])?;
        self.db.query_row(
            "SELECT COUNT(*), COALESCE(SUM(size), 0), COALESCE(SUM(own), 0), COALESCE(SUM(1 - own), 0), COALESCE(SUM(uploaded = 0), 0),
                    COALESCE(SUM(uploaded = 0 AND tries > 0), 0), COALESCE(SUM(uploaded = 2), 0) FROM items",
            [],
            |r| {
                Ok(Stats { items: r.get(0)?, bytes: r.get(1)?, own: r.get(2)?, carried: r.get(3)?, pending: r.get(4)?, retrying: r.get(5)?, failed: r.get(6)? })
            },
        )
    }

    /// Deletes carried items (others' items); with `all` the device's own too.
    pub fn clear(&self, all: bool) -> rusqlite::Result<usize> {
        self.db.execute(if all { "DELETE FROM items" } else { "DELETE FROM items WHERE own = 0" }, [])
    }
}
