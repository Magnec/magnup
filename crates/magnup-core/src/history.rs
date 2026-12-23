//! Local message history in SQLite.
//!
//! Each row is one line in one window: the IRC event as JSON plus a timestamp. Events that
//! touch several channels (QUIT, NICK) are stored once per channel.
//!
//! Since 1.3 (karar 0043) the events are encrypted with AES-256-GCM when the app gives a
//! key (`set_key`; the app keeps it in the system keyring). A stored event is then
//! `e1:` + base64(nonce ‖ ciphertext ‖ tag); plain JSON rows from before are encrypted
//! when the key arrives. Without a keyring the history stays plain, as before.

use std::path::Path;
use std::sync::Mutex;

use base64::Engine;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use ring::rand::{SecureRandom, SystemRandom};

use magnup_irc::Event;
use rusqlite::{params, Connection};
use serde_json::Value;
use uuid::Uuid;

/// Lines kept per window; older ones are pruned.
pub const MAX_PER_BUFFER: i64 = 10_000;

pub struct History {
    conn: Mutex<Connection>,
    key: Mutex<Option<LessSafeKey>>,
    /// Rows written since the last prune: history is pruned while the app runs too.
    written: std::sync::atomic::AtomicU64,
}

/// Windows kept per account; the least recently written ones go first.
pub const MAX_BUFFERS: i64 = 2_000;

/// Rows written between two prunes while the app runs.
const PRUNE_EVERY: u64 = 5_000;

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;

fn seal(key: &LessSafeKey, plain: &str) -> String {
    let mut nonce = [0u8; 12];
    SystemRandom::new().fill(&mut nonce).expect("random");
    let mut buf = plain.as_bytes().to_vec();
    key.seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::from(b"magnup-history-v1"), &mut buf).expect("seal");
    let mut out = nonce.to_vec();
    out.extend_from_slice(&buf);
    format!("e1:{}", B64.encode(out))
}

fn open_sealed(key: &LessSafeKey, stored: &str) -> Option<String> {
    let raw = B64.decode(stored.strip_prefix("e1:")?).ok()?;
    if raw.len() < 12 + 16 {
        return None;
    }
    let (nonce, rest) = raw.split_at(12);
    let mut buf = rest.to_vec();
    let plain = key
        .open_in_place(Nonce::try_assume_unique_for_key(nonce).ok()?, Aad::from(b"magnup-history-v1"), &mut buf)
        .ok()?;
    String::from_utf8(plain.to_vec()).ok()
}

/// What happened when a key was given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyOutcome {
    /// The history was already encrypted with this key (or is new).
    Ready,
    /// Plain rows from before were encrypted now.
    Encrypted,
    /// The history was encrypted with another key (the keyring was reset): it cannot be
    /// read, so it was cleared.
    Reset,
}

/// A stored line: the window it belongs to, when it happened, and the event.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct StoredLine {
    pub buffer: String,
    pub ts: i64,
    pub event: Value,
}

#[derive(Debug, thiserror::Error)]
#[error("mesaj geçmişi veritabanı hatası: {0}")]
pub struct HistoryError(#[from] rusqlite::Error);

impl History {
    pub fn open(path: &Path) -> Result<History, HistoryError> {
        Self::init(Connection::open(path)?)
    }

    pub fn memory() -> Result<History, HistoryError> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<History, HistoryError> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             CREATE TABLE IF NOT EXISTS lines (
                 id      INTEGER PRIMARY KEY,
                 account TEXT NOT NULL,
                 bkey    TEXT NOT NULL,   -- lowercased window name, for lookups
                 buffer  TEXT NOT NULL,   -- window name as displayed
                 ts      INTEGER NOT NULL,-- Unix milliseconds
                 event   TEXT NOT NULL    -- magnup_irc::Event as JSON
             );
             CREATE INDEX IF NOT EXISTS lines_by_buffer ON lines(account, bkey, id);
             CREATE TABLE IF NOT EXISTS meta (k TEXT PRIMARY KEY, v TEXT NOT NULL);",
        )?;
        Ok(History { conn: Mutex::new(conn), key: Mutex::new(None), written: Default::default() })
    }

    /// Encrypts the history from now on with this 32-byte key, and the plain rows
    /// already there. A key that does not open the history clears it.
    pub fn set_key(&self, key: &[u8]) -> Result<KeyOutcome, HistoryError> {
        let Some(k) = UnboundKey::new(&AES_256_GCM, key).ok().map(LessSafeKey::new) else {
            return Ok(KeyOutcome::Ready);
        };
        let mut conn = self.conn.lock().expect("history lock");
        let check: Option<String> = conn.query_row("SELECT v FROM meta WHERE k = 'keycheck'", [], |r| r.get(0)).ok();
        let mut outcome = KeyOutcome::Ready;
        if let Some(c) = check {
            if open_sealed(&k, &c).as_deref() != Some("magnup") {
                conn.execute_batch("DELETE FROM lines; DELETE FROM meta;")?;
                outcome = KeyOutcome::Reset;
            }
        }
        let tx = conn.transaction()?;
        tx.execute("INSERT OR REPLACE INTO meta (k, v) VALUES ('keycheck', ?1)", [seal(&k, "magnup")])?;
        let plain: Vec<(i64, String)> = {
            let mut st = tx.prepare("SELECT id, event FROM lines WHERE event NOT LIKE 'e1:%'")?;
            let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
            rows.collect::<Result<_, _>>()?
        };
        for (id, ev) in &plain {
            tx.execute("UPDATE lines SET event = ?2 WHERE id = ?1", params![id, seal(&k, ev)])?;
        }
        tx.commit()?;
        if !plain.is_empty() {
            // Leave no plain copies behind in the free pages or the write-ahead log.
            let _ = conn.execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);");
            if outcome == KeyOutcome::Ready {
                outcome = KeyOutcome::Encrypted;
            }
        }
        *self.key.lock().expect("key lock") = Some(k);
        Ok(outcome)
    }

    pub fn encrypted(&self) -> bool {
        self.key.lock().expect("key lock").is_some()
    }

    /// Windows an event belongs to; empty if it is not worth keeping.
    fn targets(event: &Event) -> Vec<String> {
        match event {
            Event::Message { buffer, .. } if !buffer.is_empty() => vec![buffer.clone()],
            Event::Reaction { buffer, .. } => vec![buffer.clone()],
            Event::Join { channel, .. }
            | Event::Part { channel, .. }
            | Event::Kick { channel, .. }
            | Event::Mode { channel, .. } => vec![channel.clone()],
            Event::Topic {
                channel,
                set_by: Some(_),
                ..
            } => vec![channel.clone()],
            Event::Quit { channels, .. } | Event::NickChange { channels, .. } => channels.clone(),
            _ => Vec::new(),
        }
    }

    pub fn record(&self, account: Uuid, event: &Event, ts: i64) -> Result<(), HistoryError> {
        let targets = Self::targets(event);
        if targets.is_empty() {
            return Ok(());
        }
        let mut json = serde_json::to_string(event).unwrap_or_default();
        if let Some(k) = self.key.lock().expect("key lock").as_ref() {
            json = seal(k, &json);
        }
        let conn = self.conn.lock().expect("history lock");
        let mut stmt =
            conn.prepare_cached("INSERT INTO lines (account, bkey, buffer, ts, event) VALUES (?1, ?2, ?3, ?4, ?5)")?;
        let n = targets.len() as u64;
        for t in targets {
            stmt.execute(params![account.to_string(), t.to_lowercase(), t, ts, json])?;
        }
        drop(stmt);
        drop(conn);
        // A network that sends a lot (many windows, many lines) cannot fill the device's
        // storage while the app stays connected.
        use std::sync::atomic::Ordering;
        if self.written.fetch_add(n, Ordering::Relaxed) + n >= PRUNE_EVERY {
            self.written.store(0, Ordering::Relaxed);
            self.prune()?;
        }
        Ok(())
    }

    /// Windows with history for an account, in the order they first appeared.
    pub fn buffers(&self, account: Uuid) -> Result<Vec<String>, HistoryError> {
        let conn = self.conn.lock().expect("history lock");
        // With MAX() in an aggregate, SQLite takes the bare `buffer` column from the row that
        // has the max id, i.e. the window's most recent spelling.
        let mut stmt =
            conn.prepare("SELECT buffer, MAX(id) FROM lines WHERE account = ?1 GROUP BY bkey ORDER BY MIN(id)")?;
        let rows = stmt.query_map(params![account.to_string()], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The last `limit` lines of a window, oldest first.
    pub fn load(&self, account: Uuid, buffer: &str, limit: u32) -> Result<Vec<StoredLine>, HistoryError> {
        self.load_before(account, buffer, i64::MAX, limit)
    }

    /// The last `limit` lines written before `before_ts` (ms), oldest first: scrolling up
    /// past what is on screen (karar 0048).
    pub fn load_before(&self, account: Uuid, buffer: &str, before_ts: i64, limit: u32) -> Result<Vec<StoredLine>, HistoryError> {
        let conn = self.conn.lock().expect("history lock");
        let mut stmt = conn.prepare(
            "SELECT buffer, ts, event FROM (
                 SELECT id, buffer, ts, event FROM lines
                 WHERE account = ?1 AND bkey = ?2 AND ts < ?4 ORDER BY id DESC LIMIT ?3
             ) ORDER BY id ASC",
        )?;
        let key = self.key.lock().expect("key lock");
        let rows = stmt.query_map(params![account.to_string(), buffer.to_lowercase(), limit, before_ts], |r| {
            let raw: String = r.get(2)?;
            let json = if raw.starts_with("e1:") { key.as_ref().and_then(|k| open_sealed(k, &raw)) } else { Some(raw) };
            Ok(StoredLine {
                buffer: r.get(0)?,
                ts: r.get(1)?,
                event: json.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or(Value::Null),
            })
        })?;
        // Lines that cannot be opened (no key yet) are left out.
        Ok(rows.filter(|l| !matches!(l, Ok(StoredLine { event: Value::Null, .. }))).collect::<Result<_, _>>()?)
    }

    /// Keeps at most [`MAX_PER_BUFFER`] lines per window and [`MAX_BUFFERS`] windows per
    /// account.
    pub fn prune(&self) -> Result<usize, HistoryError> {
        let conn = self.conn.lock().expect("history lock");
        let windows = conn.execute(
            "DELETE FROM lines WHERE (account, bkey) IN (
                 SELECT account, bkey FROM (
                     SELECT account, bkey, ROW_NUMBER() OVER (PARTITION BY account ORDER BY MAX(id) DESC) AS rn
                     FROM lines GROUP BY account, bkey
                 ) WHERE rn > ?1
             )",
            params![MAX_BUFFERS],
        )?;
        let n = windows + conn.execute(
            "DELETE FROM lines WHERE id IN (
                 SELECT id FROM (
                     SELECT id, ROW_NUMBER() OVER (PARTITION BY account, bkey ORDER BY id DESC) AS rn FROM lines
                 ) WHERE rn > ?1
             )",
            params![MAX_PER_BUFFER],
        )?;
        Ok(n)
    }

    /// Deletes one window's history ("Konuşmayı sil").
    pub fn delete_buffer(&self, account: Uuid, buffer: &str) -> Result<usize, HistoryError> {
        let conn = self.conn.lock().expect("history lock");
        let n = conn.execute(
            "DELETE FROM lines WHERE account = ?1 AND bkey = ?2",
            params![account.to_string(), buffer.to_lowercase()],
        )?;
        Ok(n)
    }

    pub fn delete_account(&self, account: Uuid) -> Result<(), HistoryError> {
        let conn = self.conn.lock().expect("history lock");
        conn.execute("DELETE FROM lines WHERE account = ?1", params![account.to_string()])?;
        Ok(())
    }

    pub fn clear(&self) -> Result<(), HistoryError> {
        let conn = self.conn.lock().expect("history lock");
        conn.execute_batch("DELETE FROM lines; VACUUM; PRAGMA wal_checkpoint(TRUNCATE);")?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use magnup_irc::MessageKind;

    fn msg(buffer: &str, text: &str) -> Event {
        Event::Message {
            buffer: buffer.into(),
            from: "Kaptan".into(),
            text: text.into(),
            kind: MessageKind::Privmsg,
            is_self: false,
            server_time: None,
            received_ms: 1,
            msgid: None,
            reply_to: None,
        }
    }

    #[test]
    fn records_and_loads_in_order() {
        let h = History::memory().unwrap();
        let a = Uuid::new_v4();
        for i in 0..5 {
            h.record(a, &msg("#Genel", &format!("mesaj {i}")), i).unwrap();
        }
        h.record(a, &msg("Kaptan", "özel"), 10).unwrap();
        assert_eq!(h.buffers(a).unwrap(), vec!["#Genel", "Kaptan"]);
        let lines = h.load(a, "#genel", 3).unwrap();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].event["text"], "mesaj 2");
        assert_eq!(lines[2].event["text"], "mesaj 4");
        assert_eq!(lines[2].ts, 4);
    }

    #[test]
    fn loads_older_pages() {
        let h = History::memory().unwrap();
        let a = Uuid::new_v4();
        for i in 0..10 {
            h.record(a, &msg("#genel", &format!("m{i}")), i * 100).unwrap();
        }
        let page = h.load_before(a, "#genel", 500, 3).unwrap();
        let texts: Vec<_> = page.iter().map(|l| l.event["text"].as_str().unwrap().to_string()).collect();
        assert_eq!(texts, vec!["m2", "m3", "m4"]);
        assert!(h.load_before(a, "#genel", 0, 3).unwrap().is_empty());
    }

    #[test]
    fn quit_is_stored_per_channel_and_server_text_is_skipped() {
        let h = History::memory().unwrap();
        let a = Uuid::new_v4();
        h.record(
            a,
            &Event::Quit {
                nick: "x".into(),
                reason: None,
                channels: vec!["#a".into(), "#b".into()],
            },
            1,
        )
        .unwrap();
        h.record(a, &Event::ServerText { text: "motd".into() }, 2).unwrap();
        assert_eq!(h.buffers(a).unwrap(), vec!["#a", "#b"]);
    }

    #[test]
    fn accounts_are_separate_and_deletable() {
        let h = History::memory().unwrap();
        let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
        h.record(a, &msg("#x", "a"), 1).unwrap();
        h.record(b, &msg("#x", "b"), 1).unwrap();
        h.delete_account(a).unwrap();
        assert!(h.buffers(a).unwrap().is_empty());
        assert_eq!(h.load(b, "#x", 10).unwrap().len(), 1);
        h.clear().unwrap();
        assert!(h.buffers(b).unwrap().is_empty());
    }

    #[test]
    fn one_window_can_be_deleted() {
        let h = History::memory().unwrap();
        let a = Uuid::new_v4();
        h.record(a, &msg("Delta", "selam"), 1).unwrap();
        h.record(a, &msg("#genel", "merhaba"), 2).unwrap();
        assert_eq!(h.delete_buffer(a, "delta").unwrap(), 1);
        assert_eq!(h.buffers(a).unwrap(), vec!["#genel"]);
    }

    #[test]
    fn history_is_pruned_while_running() {
        let h = History::memory().unwrap();
        let a = Uuid::new_v4();
        // Many windows, one line each: only the newest MAX_BUFFERS stay.
        for i in 0..(MAX_BUFFERS + 10) {
            h.record(a, &msg(&format!("nick{i}"), "x"), i).unwrap();
        }
        h.prune().unwrap();
        assert_eq!(h.buffers(a).unwrap().len() as i64, MAX_BUFFERS);
        assert!(h.buffers(a).unwrap().contains(&format!("nick{}", MAX_BUFFERS + 9)));
        // Writing keeps pruning by itself.
        let before = h.written.load(std::sync::atomic::Ordering::Relaxed);
        for i in 0..(PRUNE_EVERY - before) {
            h.record(a, &msg(&format!("other{i}"), "x"), i as i64).unwrap();
        }
        assert!((h.buffers(a).unwrap().len() as i64) <= MAX_BUFFERS);
    }

    #[test]
    fn prune_keeps_the_newest() {
        let h = History::memory().unwrap();
        let a = Uuid::new_v4();
        let conn = h.conn.lock().unwrap();
        for i in 0..(MAX_PER_BUFFER + 5) {
            conn.execute(
                "INSERT INTO lines (account, bkey, buffer, ts, event) VALUES (?1, '#x', '#x', ?2, '{}')",
                params![a.to_string(), i],
            )
            .unwrap();
        }
        drop(conn);
        assert_eq!(h.prune().unwrap(), 5);
        let lines = h.load(a, "#x", 1).unwrap();
        assert_eq!(lines[0].ts, MAX_PER_BUFFER + 4);
    }

    #[test]
    fn history_is_encrypted_once_a_key_is_given() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("h.db");
        let a = Uuid::new_v4();
        let h = History::open(&path).unwrap();
        h.record(a, &msg("#genel", "eski düz satır"), 1).unwrap();
        assert_eq!(h.set_key(&[7u8; 32]).unwrap(), KeyOutcome::Encrypted);
        h.record(a, &msg("#genel", "yeni gizli satır"), 2).unwrap();
        let lines = h.load(a, "#genel", 10).unwrap();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1].event["text"], "yeni gizli satır");
        drop(h);
        // Nothing readable in the file.
        let bytes = std::fs::read(&path).unwrap();
        let hay = String::from_utf8_lossy(&bytes);
        assert!(!hay.contains("gizli") && !hay.contains("eski"));
        // Without the key nothing loads; with it, everything; with another key it is reset.
        let h = History::open(&path).unwrap();
        assert!(h.load(a, "#genel", 10).unwrap().is_empty());
        assert_eq!(h.set_key(&[7u8; 32]).unwrap(), KeyOutcome::Ready);
        assert_eq!(h.load(a, "#genel", 10).unwrap().len(), 2);
        let h2 = History::open(&path).unwrap();
        assert_eq!(h2.set_key(&[9u8; 32]).unwrap(), KeyOutcome::Reset);
        assert!(h2.load(a, "#genel", 10).unwrap().is_empty());
    }
}
