//! SQLite storage. One connection behind a mutex: queries are short, and SQLite
//! (WAL mode) easily handles a small community's load.

use magnup_proto as proto;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;

pub type Db = std::sync::Mutex<Connection>;

/// (user id, username, role, muted_until, vip)
pub type MemberRow = (i64, String, String, Option<i64>, bool);
/// (code, created_by username, uses_left, expires, created)
pub type InviteRow = (String, Option<String>, i64, i64, i64);

const SCHEMA_VERSION: i64 = 42;

/// Prepared statements kept by the connection (rusqlite keeps 16 by default). Requests
/// run their queries through this cache (`prepare_cached`, [`CachedQuery`]): a `ready`
/// or `msg.history` runs the same few dozen queries hundreds of times, and compiling the
/// SQL again each time cost more than running it (docs/PERFORMANS.md).
const STATEMENT_CACHE: usize = 256;

/// `query_row` through the connection's statement cache.
pub trait CachedQuery {
    fn query_row_cached<T, P: rusqlite::Params, F: FnOnce(&rusqlite::Row<'_>) -> rusqlite::Result<T>>(&self, sql: &str, params: P, f: F) -> rusqlite::Result<T>;
}

impl CachedQuery for Connection {
    fn query_row_cached<T, P: rusqlite::Params, F: FnOnce(&rusqlite::Row<'_>) -> rusqlite::Result<T>>(&self, sql: &str, params: P, f: F) -> rusqlite::Result<T> {
        self.prepare_cached(sql)?.query_row(params, f)
    }
}

pub fn open(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    conn.set_prepared_statement_cache_capacity(STATEMENT_CACHE);
    init(&conn)?;
    Ok(conn)
}

pub fn open_memory() -> rusqlite::Result<Connection> {
    let conn = Connection::open_in_memory()?;
    conn.set_prepared_statement_cache_capacity(STATEMENT_CACHE);
    init(&conn)?;
    Ok(conn)
}

fn init(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;")?;
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version < 1 {
        conn.execute_batch(
            r#"
            CREATE TABLE users (
                id INTEGER PRIMARY KEY,
                username TEXT NOT NULL,
                uname TEXT NOT NULL UNIQUE,
                email TEXT NOT NULL,
                email_l TEXT NOT NULL UNIQUE,
                pass TEXT NOT NULL,
                verified INTEGER NOT NULL DEFAULT 0,
                display_name TEXT NOT NULL DEFAULT '',
                about TEXT NOT NULL DEFAULT '',
                avatar TEXT,
                role TEXT NOT NULL DEFAULT 'member',
                created INTEGER NOT NULL,
                invited_by INTEGER
            );
            CREATE TABLE codes (
                user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                purpose TEXT NOT NULL,
                code TEXT NOT NULL,
                expires INTEGER NOT NULL,
                attempts INTEGER NOT NULL DEFAULT 0,
                created INTEGER NOT NULL,
                PRIMARY KEY (user_id, purpose)
            );
            CREATE TABLE sessions (
                id INTEGER PRIMARY KEY,
                user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                token_hash TEXT NOT NULL UNIQUE,
                device TEXT NOT NULL DEFAULT '',
                created INTEGER NOT NULL,
                last_seen INTEGER NOT NULL
            );
            CREATE TABLE invites (
                code TEXT PRIMARY KEY,
                created_by INTEGER,
                uses_left INTEGER NOT NULL,
                expires INTEGER NOT NULL,
                created INTEGER NOT NULL
            );
            CREATE TABLE channels (
                id INTEGER PRIMARY KEY,
                name TEXT NOT NULL,
                lname TEXT NOT NULL UNIQUE,
                kind TEXT NOT NULL DEFAULT 'text',
                topic TEXT NOT NULL DEFAULT '',
                created INTEGER NOT NULL
            );
            CREATE TABLE members (
                channel_id INTEGER NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
                user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                role TEXT NOT NULL DEFAULT 'member',
                muted_until INTEGER,
                joined INTEGER NOT NULL,
                PRIMARY KEY (channel_id, user_id)
            );
            CREATE TABLE bans (
                channel_id INTEGER NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
                user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                by_user INTEGER,
                reason TEXT NOT NULL DEFAULT '',
                ts INTEGER NOT NULL,
                PRIMARY KEY (channel_id, user_id)
            );
            CREATE TABLE dms (
                id INTEGER PRIMARY KEY,
                a INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                b INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                UNIQUE (a, b)
            );
            CREATE TABLE messages (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                channel_id INTEGER REFERENCES channels(id) ON DELETE CASCADE,
                dm_id INTEGER REFERENCES dms(id) ON DELETE CASCADE,
                from_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                text TEXT NOT NULL,
                ts INTEGER NOT NULL,
                edited INTEGER,
                deleted INTEGER NOT NULL DEFAULT 0,
                reply_to INTEGER
            );
            CREATE INDEX messages_channel ON messages(channel_id, id);
            CREATE INDEX messages_dm ON messages(dm_id, id);
            CREATE TABLE attachments (
                id TEXT PRIMARY KEY,
                uploader INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                name TEXT NOT NULL,
                size INTEGER NOT NULL,
                mime TEXT NOT NULL,
                width INTEGER,
                height INTEGER,
                path TEXT NOT NULL,
                created INTEGER NOT NULL,
                message_id INTEGER REFERENCES messages(id) ON DELETE SET NULL
            );
            CREATE INDEX attachments_message ON attachments(message_id);
            CREATE TABLE reactions (
                message_id INTEGER NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
                user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                emoji TEXT NOT NULL,
                ts INTEGER NOT NULL,
                PRIMARY KEY (message_id, user_id, emoji)
            );
            CREATE TABLE reads (
                user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                conv TEXT NOT NULL,
                last_read INTEGER NOT NULL,
                PRIMARY KEY (user_id, conv)
            );
            "#,
        )?;
    }
    if version < 2 {
        // Full-text index over a normalised copy of each message (see `search_norm`).
        conn.execute_batch("CREATE VIRTUAL TABLE msg_fts USING fts5(body, tokenize = 'unicode61 remove_diacritics 2');")?;
        let mut st = conn.prepare("SELECT id, text FROM messages WHERE deleted = 0")?;
        let rows: Vec<(i64, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        for (id, text) in rows {
            conn.execute("INSERT INTO msg_fts (rowid, body) VALUES (?1, ?2)", params![id, search_norm(&text)])?;
        }
    }
    if version < 3 {
        conn.execute_batch(
            r#"
            ALTER TABLE messages ADD COLUMN thread INTEGER;
            ALTER TABLE messages ADD COLUMN pinned_by INTEGER;
            ALTER TABLE messages ADD COLUMN pinned_at INTEGER;
            CREATE INDEX messages_thread ON messages(thread, id);
            CREATE TABLE emoji (
                name TEXT PRIMARY KEY,
                file TEXT NOT NULL,
                created_by INTEGER,
                created INTEGER NOT NULL
            );
            "#,
        )?;
    }
    if version < 4 {
        conn.execute_batch(
            r#"
            ALTER TABLE users ADD COLUMN kind TEXT NOT NULL DEFAULT 'user';
            CREATE TABLE webhooks (
                id INTEGER PRIMARY KEY,
                user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                channel_id INTEGER NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
                token_hash TEXT NOT NULL,
                created_by INTEGER,
                created INTEGER NOT NULL
            );
            "#,
        )?;
    }
    if version < 5 {
        // IRC-style channel roles become channel managers or members (karar 0038).
        conn.execute_batch(
            "UPDATE members SET role = 'manager' WHERE role IN ('founder', 'sop', 'aop', 'op');
             UPDATE members SET role = 'member' WHERE role NOT IN ('manager', 'member');",
        )?;
    }
    if version < 6 {
        // Roles and permissions like Discord (karar 0039), channel categories and order.
        conn.execute_batch(
            r#"
            CREATE TABLE roles (
                id INTEGER PRIMARY KEY,
                name TEXT NOT NULL,
                color TEXT,
                icon TEXT,
                position INTEGER NOT NULL,
                perms INTEGER NOT NULL,
                hoist INTEGER NOT NULL DEFAULT 0,
                mentionable INTEGER NOT NULL DEFAULT 0,
                builtin TEXT,
                created INTEGER NOT NULL
            );
            CREATE TABLE user_roles (
                user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                role_id INTEGER NOT NULL REFERENCES roles(id) ON DELETE CASCADE,
                PRIMARY KEY (user_id, role_id)
            );
            CREATE TABLE overrides (
                scope TEXT NOT NULL,
                scope_id INTEGER NOT NULL,
                kind TEXT NOT NULL,
                target INTEGER NOT NULL,
                allow INTEGER NOT NULL DEFAULT 0,
                deny INTEGER NOT NULL DEFAULT 0,
                PRIMARY KEY (scope, scope_id, kind, target)
            );
            CREATE TABLE categories (
                id INTEGER PRIMARY KEY,
                name TEXT NOT NULL,
                position INTEGER NOT NULL,
                created INTEGER NOT NULL
            );
            ALTER TABLE channels ADD COLUMN category INTEGER REFERENCES categories(id) ON DELETE SET NULL;
            ALTER TABLE channels ADD COLUMN position INTEGER NOT NULL DEFAULT 0;
            ALTER TABLE channels ADD COLUMN slowmode INTEGER NOT NULL DEFAULT 0;
            CREATE TABLE audit (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                ts INTEGER NOT NULL,
                actor INTEGER,
                action TEXT NOT NULL,
                target TEXT,
                data TEXT NOT NULL DEFAULT '{}'
            );
            CREATE INDEX audit_ts ON audit(ts);
            "#,
        )?;
        let now = crate::util::now_ms();
        conn.execute(
            "INSERT INTO roles (id, name, color, position, perms, builtin, created) VALUES (1, '@herkes', NULL, 0, ?1, 'everyone', ?2)",
            params![crate::perms::EVERYONE_DEFAULT as i64, now],
        )?;
        conn.execute(
            "INSERT INTO roles (name, color, position, perms, hoist, builtin, created) VALUES ('Moderatör', '#3BA55C', 1, ?1, 1, 'moderator', ?2)",
            params![crate::perms::MODERATOR_DEFAULT as i64, now],
        )?;
        conn.execute(
            "INSERT INTO roles (name, color, position, perms, hoist, builtin, created) VALUES ('Yönetici', '#E67E22', 2, ?1, 1, 'admin', ?2)",
            params![crate::perms::ADMIN as i64, now],
        )?;
        conn.execute_batch(
            "INSERT INTO user_roles (user_id, role_id) SELECT id, (SELECT id FROM roles WHERE builtin = 'admin') FROM users WHERE role = 'admin';
             INSERT INTO user_roles (user_id, role_id) SELECT id, (SELECT id FROM roles WHERE builtin = 'moderator') FROM users WHERE role = 'moderator';
             UPDATE users SET role = 'member' WHERE role <> 'owner';",
        )?;
        // Channels keep their old alphabetical order.
        let ids: Vec<i64> = conn.prepare("SELECT id FROM channels ORDER BY kind DESC, lname")?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        for (n, id) in ids.iter().enumerate() {
            conn.execute("UPDATE channels SET position = ?2 WHERE id = ?1", params![id, n as i64])?;
        }
    }
    if version < 7 {
        // Reports, accepted rules (karar 0039).
        conn.execute_batch(
            r#"
            CREATE TABLE reports (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                ts INTEGER NOT NULL,
                reporter INTEGER REFERENCES users(id) ON DELETE SET NULL,
                kind TEXT NOT NULL,
                message_id INTEGER REFERENCES messages(id) ON DELETE SET NULL,
                target INTEGER REFERENCES users(id) ON DELETE SET NULL,
                channel_id INTEGER REFERENCES channels(id) ON DELETE SET NULL,
                reason TEXT NOT NULL,
                note TEXT NOT NULL DEFAULT '',
                excerpt TEXT NOT NULL DEFAULT '',
                status TEXT NOT NULL DEFAULT 'open',
                handled_by INTEGER,
                handled_at INTEGER,
                outcome TEXT NOT NULL DEFAULT ''
            );
            CREATE INDEX reports_status ON reports(status, id);
            ALTER TABLE users ADD COLUMN rules_accepted INTEGER;
            "#,
        )?;
    }
    if version < 8 {
        // Two-step login, account deletion with a waiting period (karar 0039).
        conn.execute_batch(
            r#"
            ALTER TABLE users ADD COLUMN totp_secret TEXT;
            ALTER TABLE users ADD COLUMN totp_on INTEGER NOT NULL DEFAULT 0;
            ALTER TABLE users ADD COLUMN recovery TEXT NOT NULL DEFAULT '[]';
            ALTER TABLE users ADD COLUMN delete_at INTEGER;
            ALTER TABLE users ADD COLUMN delete_messages INTEGER NOT NULL DEFAULT 0;
            "#,
        )?;
    }
    if version < 9 {
        // Voice messages, polls, forwards, forum posts, scheduled messages, reminders (karar 0039).
        conn.execute_batch(
            r#"
            ALTER TABLE messages ADD COLUMN extra TEXT;
            ALTER TABLE channels ADD COLUMN tags TEXT NOT NULL DEFAULT '[]';
            CREATE TABLE poll_votes (
                message_id INTEGER NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
                user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                option INTEGER NOT NULL,
                ts INTEGER NOT NULL,
                PRIMARY KEY (message_id, user_id, option)
            );
            CREATE TABLE scheduled (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                target TEXT NOT NULL,
                text TEXT NOT NULL,
                at INTEGER NOT NULL,
                created INTEGER NOT NULL
            );
            CREATE INDEX scheduled_at ON scheduled(at);
            CREATE TABLE reminders (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                message_id INTEGER REFERENCES messages(id) ON DELETE SET NULL,
                note TEXT NOT NULL DEFAULT '',
                excerpt TEXT NOT NULL DEFAULT '',
                place TEXT NOT NULL DEFAULT '',
                at INTEGER NOT NULL,
                created INTEGER NOT NULL
            );
            CREATE INDEX reminders_at ON reminders(at);
            "#,
        )?;
    }
    if version < 10 {
        // Phone notifications (karar 0040).
        conn.execute_batch(
            r#"
            CREATE TABLE push_devices (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                session_id INTEGER REFERENCES sessions(id) ON DELETE CASCADE,
                kind TEXT NOT NULL,
                target TEXT NOT NULL,
                key_hash TEXT NOT NULL,
                label TEXT NOT NULL DEFAULT '',
                created INTEGER NOT NULL,
                last_push INTEGER NOT NULL DEFAULT 0,
                keys TEXT
            );
            CREATE INDEX push_devices_user ON push_devices(user_id);
            CREATE TABLE push_pending (
                device_id INTEGER NOT NULL REFERENCES push_devices(id) ON DELETE CASCADE,
                message_id INTEGER NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
                ts INTEGER NOT NULL,
                PRIMARY KEY (device_id, message_id)
            );
            "#,
        )?;
    }
    if version < 11 {
        // Blocking people and who may call (karar 0042).
        conn.execute_batch(
            r#"
            CREATE TABLE blocks (
                user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                blocked_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                ts INTEGER NOT NULL,
                PRIMARY KEY (user_id, blocked_id)
            );
            CREATE INDEX blocks_blocked ON blocks(blocked_id);
            ALTER TABLE users ADD COLUMN call_policy TEXT NOT NULL DEFAULT 'everyone';
            "#,
        )?;
    }
    if version < 12 {
        // How far each person has read their inbox (karar 0043). Existing people start
        // with everything read.
        conn.execute_batch(
            "ALTER TABLE users ADD COLUMN inbox_read INTEGER NOT NULL DEFAULT 0;
             UPDATE users SET inbox_read = (SELECT COALESCE(MAX(id), 0) FROM messages);
             CREATE TABLE events (
                 id INTEGER PRIMARY KEY,
                 title TEXT NOT NULL,
                 about TEXT NOT NULL DEFAULT '',
                 starts INTEGER NOT NULL,
                 ends INTEGER,
                 place TEXT,
                 created_by INTEGER REFERENCES users(id) ON DELETE SET NULL,
                 created INTEGER NOT NULL,
                 reminded INTEGER NOT NULL DEFAULT 0,
                 cancelled INTEGER NOT NULL DEFAULT 0
             );
             CREATE INDEX events_starts ON events(starts);
             CREATE TABLE event_rsvp (
                 event_id INTEGER NOT NULL REFERENCES events(id) ON DELETE CASCADE,
                 user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                 answer TEXT NOT NULL,
                 ts INTEGER NOT NULL,
                 PRIMARY KEY (event_id, user_id)
             );
             CREATE TABLE game_results (
                 id INTEGER PRIMARY KEY,
                 kind TEXT NOT NULL,
                 players TEXT NOT NULL,
                 winners TEXT NOT NULL,
                 reason TEXT NOT NULL,
                 ts INTEGER NOT NULL
             );
             CREATE TABLE game_stats (
                 user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                 kind TEXT NOT NULL,
                 played INTEGER NOT NULL DEFAULT 0,
                 won INTEGER NOT NULL DEFAULT 0,
                 drawn INTEGER NOT NULL DEFAULT 0,
                 points INTEGER NOT NULL DEFAULT 0,
                 PRIMARY KEY (user_id, kind)
             );
             CREATE TABLE game_external (
                 key TEXT PRIMARY KEY,
                 bot_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                 name TEXT NOT NULL,
                 min INTEGER NOT NULL,
                 max INTEGER NOT NULL,
                 ui TEXT NOT NULL,
                 about TEXT NOT NULL DEFAULT '',
                 created INTEGER NOT NULL
             );
             UPDATE roles SET perms = perms | (1 << 27) WHERE id = 1;
             UPDATE roles SET perms = perms | (1 << 28) WHERE builtin = 'moderator';",
        )?;
    }
    if version < 13 {
        // End-to-end encrypted private messages (karar 0043): each person's public key, and
        // their private key locked with their recovery passphrase (the server cannot open it).
        conn.execute_batch(
            "ALTER TABLE users ADD COLUMN e2ee_key TEXT;
             ALTER TABLE users ADD COLUMN e2ee_backup TEXT;",
        )?;
    }
    if version < 14 {
        // Professional games (karar 0044): ratings, per-player results with the game's
        // recording, quiz questions the admins edit, external games awaiting approval.
        conn.execute_batch(
            "ALTER TABLE game_stats ADD COLUMN rating INTEGER NOT NULL DEFAULT 1200;
             ALTER TABLE game_stats ADD COLUMN best INTEGER NOT NULL DEFAULT 1200;
             ALTER TABLE game_stats ADD COLUMN streak INTEGER NOT NULL DEFAULT 0;
             ALTER TABLE game_stats ADD COLUMN rated INTEGER NOT NULL DEFAULT 0;
             ALTER TABLE game_results ADD COLUMN name TEXT NOT NULL DEFAULT '';
             ALTER TABLE game_results ADD COLUMN place TEXT NOT NULL DEFAULT '';
             ALTER TABLE game_results ADD COLUMN started INTEGER NOT NULL DEFAULT 0;
             ALTER TABLE game_results ADD COLUMN options TEXT NOT NULL DEFAULT '{}';
             ALTER TABLE game_results ADD COLUMN frames TEXT NOT NULL DEFAULT '[]';
             ALTER TABLE game_results ADD COLUMN rated INTEGER NOT NULL DEFAULT 0;
             CREATE INDEX game_results_ts ON game_results(ts);
             CREATE TABLE game_players (
                 result_id INTEGER NOT NULL REFERENCES game_results(id) ON DELETE CASCADE,
                 user_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
                 name TEXT NOT NULL,
                 seat INTEGER NOT NULL,
                 won INTEGER NOT NULL DEFAULT 0,
                 drawn INTEGER NOT NULL DEFAULT 0,
                 score INTEGER NOT NULL DEFAULT 0,
                 before INTEGER,
                 after INTEGER,
                 PRIMARY KEY (result_id, seat)
             );
             CREATE INDEX game_players_user ON game_players(user_id, result_id);
             CREATE TABLE quiz_questions (
                 id INTEGER PRIMARY KEY,
                 category TEXT NOT NULL,
                 question TEXT NOT NULL,
                 answers TEXT NOT NULL,
                 correct INTEGER NOT NULL,
                 active INTEGER NOT NULL DEFAULT 1,
                 created INTEGER NOT NULL
             );
             ALTER TABLE game_external ADD COLUMN approved INTEGER NOT NULL DEFAULT 1;
             UPDATE roles SET perms = perms | (1 << 29) WHERE id = 1;
             UPDATE roles SET perms = perms | (1 << 30) WHERE builtin = 'moderator';",
        )?;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
        for q in crate::games::quiz::bank() {
            conn.execute(
                "INSERT INTO quiz_questions (category, question, answers, correct, created) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![q.c, q.q, serde_json::to_string(&q.a).unwrap_or_default(), q.d as i64, now],
            )?;
        }
    }
    if version < 15 {
        // Panel (karar 0046): suspended accounts cannot log in; sessions remember the
        // address they were last used from.
        conn.execute_batch(
            "ALTER TABLE users ADD COLUMN suspended_at INTEGER;
             ALTER TABLE users ADD COLUMN suspended_until INTEGER;
             ALTER TABLE users ADD COLUMN suspend_reason TEXT NOT NULL DEFAULT '';
             ALTER TABLE users ADD COLUMN suspended_by INTEGER;
             ALTER TABLE sessions ADD COLUMN ip TEXT;
             CREATE INDEX IF NOT EXISTS messages_ts ON messages(ts);",
        )?;
    }
    if version < 16 {
        // Time spent in voice rooms (karar 0047), for the panel's statistics.
        conn.execute_batch(
            "CREATE TABLE voice_sessions (
                 id INTEGER PRIMARY KEY,
                 user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                 room TEXT NOT NULL,
                 start INTEGER NOT NULL,
                 end INTEGER NOT NULL
             );
             CREATE INDEX voice_sessions_start ON voice_sessions(start);
             CREATE INDEX voice_sessions_user ON voice_sessions(user_id);",
        )?;
    }
    if version < 17 {
        // Commands (karar 0047 §3): bots' application commands, the panel's settings for
        // every command, and bans that end by themselves (`/ban @user 1d`).
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS bot_commands (
                 id INTEGER PRIMARY KEY,
                 bot_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                 name TEXT NOT NULL,
                 description TEXT NOT NULL DEFAULT '',
                 options TEXT NOT NULL DEFAULT '[]',
                 min_role INTEGER,
                 channels TEXT NOT NULL DEFAULT '[]',
                 created INTEGER NOT NULL,
                 UNIQUE (bot_id, name)
             );
             CREATE TABLE IF NOT EXISTS command_settings (
                 key TEXT PRIMARY KEY,
                 enabled INTEGER NOT NULL DEFAULT 1,
                 min_role INTEGER,
                 channels TEXT
             );",
        )?;
        let has_until: bool = conn.prepare("SELECT 1 FROM pragma_table_info('bans') WHERE name = 'until'")?.exists([])?;
        if !has_until {
            conn.execute_batch("ALTER TABLE bans ADD COLUMN until INTEGER;")?;
        }
    }
    if version < 18 {
        // Encryption, second stage (karar 0047 §7): each device's public keys (one device
        // per login session), its one-time prekeys, the account's signing key, which
        // sessions still run an app without per-device keys, and the encrypted history
        // backup. The server keeps only public keys and ciphertext.
        conn.execute_batch(
            "ALTER TABLE users ADD COLUMN e2ee_sign TEXT;
             ALTER TABLE sessions ADD COLUMN e2ee_v INTEGER NOT NULL DEFAULT 0;
             CREATE TABLE e2ee_devices (
                 id TEXT PRIMARY KEY,
                 user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                 session_id INTEGER REFERENCES sessions(id) ON DELETE CASCADE,
                 ik TEXT NOT NULL,
                 sk TEXT NOT NULL,
                 cert TEXT NOT NULL,
                 spk_id INTEGER NOT NULL,
                 spk TEXT NOT NULL,
                 spk_sig TEXT NOT NULL,
                 created INTEGER NOT NULL,
                 updated INTEGER NOT NULL
             );
             CREATE INDEX e2ee_devices_user ON e2ee_devices(user_id);
             CREATE TABLE e2ee_otks (
                 device TEXT NOT NULL REFERENCES e2ee_devices(id) ON DELETE CASCADE,
                 id INTEGER NOT NULL,
                 pub TEXT NOT NULL,
                 PRIMARY KEY (device, id)
             );
             CREATE TABLE e2ee_history (
                 user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                 id TEXT NOT NULL,
                 data TEXT NOT NULL,
                 size INTEGER NOT NULL,
                 created INTEGER NOT NULL,
                 PRIMARY KEY (user_id, id)
             );
             CREATE INDEX e2ee_history_created ON e2ee_history(user_id, created);",
        )?;
    }
    if version < 19 {
        // Community (karar 0048 §D): recurring events (each occurrence is a row of its
        // series; `recur` holds the rule on the first one), message templates,
        // auto-moderation's log, role rewards, the welcome flow's "done" mark, and the
        // central server directory (only used in directory mode).
        conn.execute_batch(
            "ALTER TABLE events ADD COLUMN series INTEGER;
             ALTER TABLE events ADD COLUMN recur TEXT;
             ALTER TABLE events ADD COLUMN detached INTEGER NOT NULL DEFAULT 0;
             CREATE INDEX IF NOT EXISTS events_series ON events(series);
             CREATE TABLE IF NOT EXISTS templates (
                 id INTEGER PRIMARY KEY,
                 owner INTEGER REFERENCES users(id) ON DELETE CASCADE,
                 name TEXT NOT NULL,
                 lname TEXT NOT NULL,
                 text TEXT NOT NULL,
                 created_by INTEGER REFERENCES users(id) ON DELETE SET NULL,
                 created INTEGER NOT NULL,
                 updated INTEGER NOT NULL
             );
             CREATE UNIQUE INDEX IF NOT EXISTS templates_name ON templates(COALESCE(owner, 0), lname);
             CREATE TABLE IF NOT EXISTS automod_log (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 ts INTEGER NOT NULL,
                 user_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
                 channel_id INTEGER REFERENCES channels(id) ON DELETE SET NULL,
                 rule TEXT NOT NULL,
                 detail TEXT NOT NULL DEFAULT '',
                 actions TEXT NOT NULL DEFAULT '[]',
                 excerpt TEXT NOT NULL DEFAULT ''
             );
             CREATE INDEX IF NOT EXISTS automod_log_ts ON automod_log(ts);
             CREATE TABLE IF NOT EXISTS role_rewards (
                 id INTEGER PRIMARY KEY,
                 kind TEXT NOT NULL,
                 game TEXT NOT NULL DEFAULT '',
                 threshold INTEGER NOT NULL,
                 role_id INTEGER NOT NULL REFERENCES roles(id) ON DELETE CASCADE,
                 remove_below INTEGER NOT NULL DEFAULT 0,
                 notify INTEGER NOT NULL DEFAULT 1,
                 created INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS reward_grants (
                 user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                 reward_id INTEGER NOT NULL REFERENCES role_rewards(id) ON DELETE CASCADE,
                 ts INTEGER NOT NULL,
                 PRIMARY KEY (user_id, reward_id)
             );
             ALTER TABLE users ADD COLUMN welcome_done INTEGER;
             UPDATE users SET welcome_done = created;
             CREATE TABLE IF NOT EXISTS directory_servers (
                 host TEXT PRIMARY KEY,
                 key TEXT NOT NULL,
                 name TEXT NOT NULL DEFAULT '',
                 description TEXT NOT NULL DEFAULT '',
                 category TEXT NOT NULL DEFAULT 'diger',
                 languages TEXT NOT NULL DEFAULT '[]',
                 tags TEXT NOT NULL DEFAULT '[]',
                 icon TEXT,
                 banner TEXT,
                 color TEXT,
                 members INTEGER NOT NULL DEFAULT 0,
                 online INTEGER NOT NULL DEFAULT 0,
                 version TEXT NOT NULL DEFAULT '',
                 registration TEXT NOT NULL DEFAULT '',
                 first_seen INTEGER NOT NULL,
                 last_seen INTEGER NOT NULL,
                 hidden INTEGER NOT NULL DEFAULT 0,
                 banned INTEGER NOT NULL DEFAULT 0,
                 featured INTEGER NOT NULL DEFAULT 0,
                 note TEXT NOT NULL DEFAULT ''
             );
             CREATE TABLE IF NOT EXISTS directory_challenges (
                 host TEXT PRIMARY KEY,
                 token TEXT NOT NULL,
                 expires INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS directory_reports (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 host TEXT NOT NULL,
                 reason TEXT NOT NULL,
                 note TEXT NOT NULL DEFAULT '',
                 ip TEXT NOT NULL DEFAULT '',
                 ts INTEGER NOT NULL,
                 status TEXT NOT NULL DEFAULT 'open'
             );",
        )?;
    }
    if version < 23 {
        // Security and privacy (karar 0048 §G): disappearing messages (per private
        // conversation and channel, with each message's expiry), message retention per
        // channel (the server-wide value is in the settings), history-backup chunks that
        // expire with the disappearing messages inside them, and passkeys (WebAuthn).
        conn.execute_batch(
            "ALTER TABLE messages ADD COLUMN expires INTEGER;
             CREATE INDEX messages_expires ON messages(expires) WHERE expires IS NOT NULL;
             CREATE TABLE channel_privacy (
                 channel_id INTEGER PRIMARY KEY REFERENCES channels(id) ON DELETE CASCADE,
                 disappear INTEGER NOT NULL DEFAULT 0,
                 retention_days INTEGER
             );
             CREATE TABLE dm_privacy (
                 dm_id INTEGER PRIMARY KEY REFERENCES dms(id) ON DELETE CASCADE,
                 disappear INTEGER NOT NULL DEFAULT 0
             );
             ALTER TABLE e2ee_history ADD COLUMN expires INTEGER;
             ALTER TABLE users ADD COLUMN webauthn_id TEXT;
             CREATE TABLE passkeys (
                 id TEXT PRIMARY KEY,
                 user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                 name TEXT NOT NULL,
                 data TEXT NOT NULL,
                 created INTEGER NOT NULL,
                 last_used INTEGER
             );
             CREATE INDEX passkeys_user ON passkeys(user_id);",
        )?;
    }
    if version < 25 {
        // (Was 21 on its branch; 25 so development databases already at 23/24 get it too.)
        // Tournaments (karar 0048 §E): the tournament, who registered (with the rating
        // they had, for seeding), and every match with its table and result.
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS tournaments (
                 id INTEGER PRIMARY KEY,
                 name TEXT NOT NULL,
                 kind TEXT NOT NULL,
                 format TEXT NOT NULL,
                 options TEXT NOT NULL DEFAULT '{}',
                 about TEXT NOT NULL DEFAULT '',
                 created_by INTEGER REFERENCES users(id) ON DELETE SET NULL,
                 created INTEGER NOT NULL,
                 starts INTEGER NOT NULL,
                 max_players INTEGER NOT NULL DEFAULT 16,
                 prize_role INTEGER REFERENCES roles(id) ON DELETE SET NULL,
                 channel TEXT,
                 forfeit_s INTEGER NOT NULL DEFAULT 300,
                 rounds INTEGER NOT NULL DEFAULT 0,
                 round INTEGER NOT NULL DEFAULT 0,
                 status TEXT NOT NULL DEFAULT 'open',
                 winner INTEGER REFERENCES users(id) ON DELETE SET NULL,
                 ended INTEGER
             );
             CREATE INDEX IF NOT EXISTS tournaments_status ON tournaments(status, starts);
             CREATE TABLE IF NOT EXISTS tournament_players (
                 tournament_id INTEGER NOT NULL REFERENCES tournaments(id) ON DELETE CASCADE,
                 user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                 joined INTEGER NOT NULL,
                 seed INTEGER NOT NULL DEFAULT 0,
                 rating INTEGER NOT NULL DEFAULT 1200,
                 withdrawn INTEGER NOT NULL DEFAULT 0,
                 PRIMARY KEY (tournament_id, user_id)
             );
             CREATE TABLE IF NOT EXISTS tournament_matches (
                 id INTEGER PRIMARY KEY,
                 tournament_id INTEGER NOT NULL REFERENCES tournaments(id) ON DELETE CASCADE,
                 round INTEGER NOT NULL,
                 slot INTEGER NOT NULL,
                 a INTEGER,
                 b INTEGER,
                 table_id INTEGER,
                 result TEXT,
                 reason TEXT NOT NULL DEFAULT '',
                 games INTEGER NOT NULL DEFAULT 0,
                 game_id INTEGER,
                 started INTEGER,
                 ended INTEGER
             );
             CREATE INDEX IF NOT EXISTS tournament_matches_t ON tournament_matches(tournament_id, round);",
        )?;
    }
    if version < 26 {
        // (Was 24 on its branch; 26 so development databases already at 25 get it too.
        // Every statement is idempotent.)
        // Bots and developers (karar 0048 §F): the store's ready-made bots and their data,
        // bot token scopes, Lua scripts (code, storage, logs), the community bot catalog
        // (directory side) and catalog bots installed here. Idempotent: a database that is
        // already at 23 (security and privacy) comes through here too.
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS store_bots (
                 slug TEXT PRIMARY KEY,
                 bot_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
                 enabled INTEGER NOT NULL DEFAULT 0,
                 config TEXT NOT NULL DEFAULT '{}',
                 state TEXT NOT NULL DEFAULT '{}',
                 installed_by INTEGER REFERENCES users(id) ON DELETE SET NULL,
                 created INTEGER NOT NULL,
                 updated INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS store_xp (
                 user_id INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
                 xp INTEGER NOT NULL DEFAULT 0,
                 level INTEGER NOT NULL DEFAULT 0,
                 last INTEGER NOT NULL DEFAULT 0
             );
             CREATE INDEX IF NOT EXISTS store_xp_xp ON store_xp(xp);
             CREATE TABLE IF NOT EXISTS store_warnings (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                 by_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
                 reason TEXT NOT NULL DEFAULT '',
                 ts INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS store_warnings_user ON store_warnings(user_id, ts);
             CREATE TABLE IF NOT EXISTS store_giveaways (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 message_id INTEGER,
                 channel_id INTEGER NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
                 prize TEXT NOT NULL,
                 winners INTEGER NOT NULL DEFAULT 1,
                 ends INTEGER NOT NULL,
                 by_user TEXT NOT NULL DEFAULT '',
                 entrants TEXT NOT NULL DEFAULT '[]',
                 winners_list TEXT NOT NULL DEFAULT '[]',
                 done INTEGER NOT NULL DEFAULT 0
             );
             CREATE TABLE IF NOT EXISTS store_feed_items (
                 feed TEXT NOT NULL,
                 guid TEXT NOT NULL,
                 ts INTEGER NOT NULL,
                 PRIMARY KEY (feed, guid)
             );
             CREATE TABLE IF NOT EXISTS bot_scopes (
                 bot_id INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
                 scopes TEXT NOT NULL DEFAULT '[]',
                 read_channels TEXT NOT NULL DEFAULT '[]'
             );
             CREATE TABLE IF NOT EXISTS scripts (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 name TEXT NOT NULL UNIQUE,
                 code TEXT NOT NULL DEFAULT '',
                 enabled INTEGER NOT NULL DEFAULT 0,
                 bot_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
                 roles TEXT NOT NULL DEFAULT '[]',
                 hosts TEXT NOT NULL DEFAULT '[]',
                 meta TEXT NOT NULL DEFAULT '{}',
                 errors INTEGER NOT NULL DEFAULT 0,
                 last_error TEXT,
                 last_run INTEGER,
                 runs INTEGER NOT NULL DEFAULT 0,
                 created INTEGER NOT NULL,
                 updated INTEGER NOT NULL,
                 updated_by INTEGER REFERENCES users(id) ON DELETE SET NULL
             );
             CREATE TABLE IF NOT EXISTS script_kv (
                 script_id INTEGER NOT NULL REFERENCES scripts(id) ON DELETE CASCADE,
                 key TEXT NOT NULL,
                 value TEXT NOT NULL,
                 PRIMARY KEY (script_id, key)
             );
             CREATE TABLE IF NOT EXISTS script_logs (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 script_id INTEGER NOT NULL REFERENCES scripts(id) ON DELETE CASCADE,
                 ts INTEGER NOT NULL,
                 level TEXT NOT NULL,
                 event TEXT NOT NULL DEFAULT '',
                 text TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS script_logs_script ON script_logs(script_id, id);
             CREATE TABLE IF NOT EXISTS catalog_bots (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 slug TEXT NOT NULL UNIQUE,
                 name TEXT NOT NULL,
                 description TEXT NOT NULL,
                 homepage TEXT NOT NULL DEFAULT '',
                 source TEXT NOT NULL DEFAULT '',
                 author TEXT NOT NULL DEFAULT '',
                 permissions TEXT NOT NULL DEFAULT '[]',
                 manifest TEXT NOT NULL DEFAULT '{}',
                 status TEXT NOT NULL DEFAULT 'pending',
                 note TEXT NOT NULL DEFAULT '',
                 edit_key TEXT NOT NULL,
                 ip TEXT NOT NULL DEFAULT '',
                 submitted INTEGER NOT NULL,
                 updated INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS catalog_installs (
                 bot_id INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
                 slug TEXT NOT NULL,
                 directory TEXT NOT NULL,
                 name TEXT NOT NULL,
                 homepage TEXT NOT NULL DEFAULT '',
                 source TEXT NOT NULL DEFAULT '',
                 author TEXT NOT NULL DEFAULT '',
                 installed INTEGER NOT NULL,
                 installed_by INTEGER REFERENCES users(id) ON DELETE SET NULL
             );",
        )?;
    }
    if version < 28 {
        // Smoothness (karar 0050 §I, docs/PERFORMANS.md): retention finds old rows by time
        // per channel and in private conversations; deleting a message or a person no
        // longer scans the tables that point at them; "my channels" and "my private
        // conversations" are looked up by person.
        conn.execute_batch(
            "CREATE INDEX IF NOT EXISTS messages_channel_ts ON messages(channel_id, ts);
             CREATE INDEX IF NOT EXISTS messages_dm_ts ON messages(ts) WHERE dm_id IS NOT NULL;
             CREATE INDEX IF NOT EXISTS messages_from ON messages(from_id, deleted);
             CREATE INDEX IF NOT EXISTS members_user ON members(user_id);
             CREATE INDEX IF NOT EXISTS dms_b ON dms(b);
             CREATE INDEX IF NOT EXISTS reports_message ON reports(message_id);
             CREATE INDEX IF NOT EXISTS reminders_message ON reminders(message_id);
             CREATE INDEX IF NOT EXISTS push_pending_message ON push_pending(message_id);
             CREATE INDEX IF NOT EXISTS e2ee_history_expires ON e2ee_history(expires) WHERE expires IS NOT NULL;",
        )?;
    }
    if version < 29 {
        // Four-player tournaments (karar 0050 §B): a match is a table of up to four people.
        // `seats`: the people in seat order (JSON ids; computer players fill the rest),
        // `places` and `scores`: each one's place at the table and game score (JSON).
        // Guarded, so running it twice changes nothing.
        for col in ["seats", "places", "scores"] {
            let has: bool = conn.prepare(&format!("SELECT 1 FROM pragma_table_info('tournament_matches') WHERE name = '{col}'"))?.exists([])?;
            if !has {
                conn.execute_batch(&format!("ALTER TABLE tournament_matches ADD COLUMN {col} TEXT NOT NULL DEFAULT ''"))?;
            }
        }
    }
    if version < 30 {
        // Yakındakiler and Güvendeyim (karar 0051 §A). `nearby_server`: the server's Ed25519
        // key (its public half is the server id in nearby certificates); in the database so
        // that a backup keeps it. `nearby_items`: items brought in from devices without
        // internet, by id, so an item handed in twice lands once (kept 8 days, longer than
        // an item may travel). `safety_polls` / `safety_answers`: Güvendeyim polls.
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS nearby_server (
                 id INTEGER PRIMARY KEY CHECK (id = 1),
                 seed BLOB NOT NULL,
                 created INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS nearby_items (
                 id TEXT PRIMARY KEY,
                 from_id INTEGER NOT NULL,
                 kind TEXT NOT NULL,
                 created INTEGER NOT NULL,
                 received INTEGER NOT NULL,
                 uploader INTEGER,
                 hops INTEGER NOT NULL DEFAULT 0,
                 message_id INTEGER
             );
             CREATE INDEX IF NOT EXISTS nearby_items_received ON nearby_items (received);
             CREATE INDEX IF NOT EXISTS nearby_items_from ON nearby_items (from_id, kind, created);
             CREATE TABLE IF NOT EXISTS safety_polls (
                 id INTEGER PRIMARY KEY,
                 title TEXT NOT NULL,
                 note TEXT NOT NULL DEFAULT '',
                 by_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
                 created INTEGER NOT NULL,
                 ends INTEGER,
                 ended INTEGER
             );
             CREATE INDEX IF NOT EXISTS safety_polls_by ON safety_polls (by_id);
             CREATE TABLE IF NOT EXISTS safety_answers (
                 poll_id INTEGER NOT NULL REFERENCES safety_polls(id) ON DELETE CASCADE,
                 user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                 status TEXT NOT NULL,
                 note TEXT NOT NULL DEFAULT '',
                 lat REAL,
                 lon REAL,
                 acc INTEGER,
                 ts INTEGER NOT NULL,
                 via TEXT NOT NULL DEFAULT 'online',
                 hops INTEGER NOT NULL DEFAULT 0,
                 PRIMARY KEY (poll_id, user_id)
             );
             CREATE INDEX IF NOT EXISTS safety_answers_user ON safety_answers (user_id);",
        )?;
    }
    if version < 31 {
        // Telsiz channels (karar 0051 §B, docs/TELSIZ.md): how long a channel keeps its
        // clips (seconds, 0 = forever). Channels of other kinds have no row; a telsiz
        // channel without one keeps clips for 5 minutes.
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS ptt_channels (
                 channel_id INTEGER PRIMARY KEY REFERENCES channels(id) ON DELETE CASCADE,
                 ttl INTEGER NOT NULL DEFAULT 300
             );",
        )?;
    }
    if version < 32 {
        // Mesaj kutusu 3.2 (karar 0052 §A, docs/GELEN-KUTUSU.md): activity items stored when
        // a message is sent, their groups, and per-conversation mute / hide. Triggers keep
        // the groups right when messages go (deleted, expired, purged, channel removed).
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS inbox_groups (
                 user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                 grp INTEGER NOT NULL,
                 kind TEXT NOT NULL,
                 channel_id INTEGER NOT NULL,
                 ref INTEGER NOT NULL DEFAULT 0,
                 last_id INTEGER NOT NULL,
                 hidden INTEGER NOT NULL DEFAULT 0,
                 PRIMARY KEY (user_id, grp)
             ) WITHOUT ROWID;
             CREATE INDEX IF NOT EXISTS inbox_groups_list ON inbox_groups (user_id, hidden, last_id);
             CREATE INDEX IF NOT EXISTS inbox_groups_open ON inbox_groups (user_id, channel_id, kind, ref, last_id);
             CREATE TABLE IF NOT EXISTS inbox_items (
                 user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                 message_id INTEGER NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
                 grp INTEGER NOT NULL,
                 read INTEGER NOT NULL DEFAULT 0,
                 PRIMARY KEY (user_id, message_id)
             ) WITHOUT ROWID;
             CREATE INDEX IF NOT EXISTS inbox_items_grp ON inbox_items (user_id, grp, message_id);
             CREATE INDEX IF NOT EXISTS inbox_items_message ON inbox_items (message_id);
             CREATE INDEX IF NOT EXISTS inbox_items_unread ON inbox_items (user_id, message_id) WHERE read = 0;
             CREATE TABLE IF NOT EXISTS inbox_prefs (
                 user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                 conv TEXT NOT NULL,
                 muted INTEGER NOT NULL DEFAULT 0,
                 hidden_upto INTEGER NOT NULL DEFAULT 0,
                 PRIMARY KEY (user_id, conv)
             ) WITHOUT ROWID;
             CREATE INDEX IF NOT EXISTS inbox_prefs_conv ON inbox_prefs (conv, muted);
             CREATE TRIGGER IF NOT EXISTS inbox_items_gone AFTER DELETE ON inbox_items BEGIN
                 UPDATE inbox_groups SET last_id = COALESCE(
                     (SELECT MAX(message_id) FROM inbox_items INDEXED BY inbox_items_grp WHERE user_id = old.user_id AND grp = old.grp), 0)
                     WHERE user_id = old.user_id AND grp = old.grp;
                 DELETE FROM inbox_groups WHERE user_id = old.user_id AND grp = old.grp AND last_id = 0;
             END;
             CREATE TRIGGER IF NOT EXISTS inbox_message_deleted AFTER UPDATE OF deleted ON messages
                 WHEN new.deleted != 0 AND old.deleted = 0 BEGIN
                 DELETE FROM inbox_items WHERE message_id = new.id;
             END;
             CREATE TRIGGER IF NOT EXISTS inbox_prefs_channel AFTER DELETE ON channels BEGIN
                 DELETE FROM inbox_prefs WHERE conv = 'c:' || old.id;
             END;
             CREATE TRIGGER IF NOT EXISTS inbox_prefs_dm AFTER DELETE ON dms BEGIN
                 DELETE FROM inbox_prefs WHERE conv = 'd:' || old.id;
             END;",
        )?;
    }
    // 4.1 (no schema number: made on every start, cheap when present). A channel mute that
    // was running when the person left the channel, so that leaving and joining again does
    // not lift it.
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS channel_mutes (
             channel_id INTEGER NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
             user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
             until INTEGER NOT NULL,
             PRIMARY KEY (channel_id, user_id)
         ) WITHOUT ROWID;",
    )?;
    // 4.1: the webhook account a catalog install made for its bot, removed with the bot.
    let has: bool = conn.query_row("SELECT COUNT(*) FROM pragma_table_info('catalog_installs') WHERE name = 'hook_user'", [], |r| r.get::<_, i64>(0))? > 0;
    if !has {
        conn.execute_batch("ALTER TABLE catalog_installs ADD COLUMN hook_user INTEGER REFERENCES users(id) ON DELETE SET NULL;")?;
    }
    // Added to schema 30 after it first shipped in test builds of 3.1 (the per-author limit
    // of Yakındakiler hand-ins): made here as well so those databases get it too.
    conn.execute_batch("CREATE INDEX IF NOT EXISTS nearby_items_from ON nearby_items (from_id, kind, created);")?;
    // 4.1: nearby certificates are recorded with the login session that asked for them, so
    // they end with it (logout keeps the device's own, unbound), and hand-ins accept only
    // recorded ones. Certificates from before have no record: those issued before
    // `nearby_certs_since` are accepted until they expire. Made outside the numbered blocks
    // (idempotent), like the index above.
    let had_certs: bool = conn.query_row("SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'nearby_certs'", [], |r| r.get::<_, i64>(0))? > 0;
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS nearby_certs (
             key TEXT NOT NULL,
             user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
             session_id INTEGER REFERENCES sessions(id) ON DELETE CASCADE,
             exp INTEGER NOT NULL,
             PRIMARY KEY (key, user_id)
         );
         CREATE INDEX IF NOT EXISTS nearby_certs_session ON nearby_certs (session_id);
         CREATE INDEX IF NOT EXISTS nearby_certs_user ON nearby_certs (user_id);
         CREATE TABLE IF NOT EXISTS nearby_certs_since (
             id INTEGER PRIMARY KEY CHECK (id = 1),
             ts INTEGER NOT NULL
         );",
    )?;
    if !had_certs {
        conn.execute("INSERT OR IGNORE INTO nearby_certs_since (id, ts) SELECT 1, ?1 WHERE EXISTS (SELECT 1 FROM nearby_server)", [crate::util::now_ms()])?;
    }
    // 33: the account's language (docs/COK-DIL.md §4): e-mails and phone notifications are
    // written in it, and connections that do not say which language they want use it.
    if version < 33 {
        let has: bool = conn.query_row("SELECT COUNT(*) FROM pragma_table_info('users') WHERE name = 'locale'", [], |r| r.get::<_, i64>(0))? > 0;
        if !has {
            conn.execute_batch("ALTER TABLE users ADD COLUMN locale TEXT;")?;
        }
        // Bots may describe their commands in several languages.
        let has: bool = conn.query_row("SELECT COUNT(*) FROM pragma_table_info('bot_commands') WHERE name = 'description_i18n'", [], |r| r.get::<_, i64>(0))? > 0;
        if !has {
            conn.execute_batch("ALTER TABLE bot_commands ADD COLUMN description_i18n TEXT;")?;
        }
        // Built-in commands have English names (karar 0053): the panel's settings follow.
        for (old, new) in crate::api::commands::RENAMED {
            conn.execute("UPDATE OR IGNORE command_settings SET key = ?2 WHERE key = ?1", [format!("b:{old}"), format!("b:{new}")])?;
            conn.execute("DELETE FROM command_settings WHERE key = ?1", [format!("b:{old}")])?;
        }
    }
    // 34: store bot commands have English names (karar 0053 Ek 2, no Turkish aliases):
    // installed bots' commands and the panel's per-command settings (`c:<bot>:<name>`) move
    // to the new names. Descriptions and options are registered again at start
    // (store::refresh_commands). Running it twice changes nothing.
    if version < 34 {
        let bots: Vec<(String, i64)> = {
            let mut st = conn.prepare("SELECT slug, bot_id FROM store_bots WHERE bot_id IS NOT NULL")?;
            let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
            v
        };
        for (slug, old, new) in crate::api::store::RENAMED {
            for (_, bot) in bots.iter().filter(|(s, _)| s == slug) {
                conn.execute("UPDATE OR IGNORE bot_commands SET name = ?3 WHERE bot_id = ?1 AND name = ?2", params![bot, old, new])?;
                conn.execute("DELETE FROM bot_commands WHERE bot_id = ?1 AND name = ?2", params![bot, old])?;
                let (ko, kn) = (format!("c:{bot}:{old}"), format!("c:{bot}:{new}"));
                conn.execute("UPDATE OR IGNORE command_settings SET key = ?2 WHERE key = ?1", [&ko, &kn])?;
                conn.execute("DELETE FROM command_settings WHERE key = ?1", [&ko])?;
            }
        }
    }
    // 35 (4.2, docs/OZELLIKLER-4-2.md): when the server was set up (the connection log),
    // public channels for everyone (members who left one stay out, a member may hide one),
    // and saved messages kept per account.
    if version < 35 {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS server_meta (
                 k TEXT PRIMARY KEY,
                 v INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS channel_optout (
                 channel_id INTEGER NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
                 user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                 ts INTEGER NOT NULL,
                 PRIMARY KEY (channel_id, user_id)
             );
             CREATE TABLE IF NOT EXISTS saved_messages (
                 user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                 message_id INTEGER NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
                 created INTEGER NOT NULL,
                 PRIMARY KEY (user_id, message_id)
             );
             CREATE INDEX IF NOT EXISTS saved_messages_user ON saved_messages (user_id, created);",
        )?;
        let has: bool = conn.query_row("SELECT COUNT(*) FROM pragma_table_info('members') WHERE name = 'hidden'", [], |r| r.get::<_, i64>(0))? > 0;
        if !has {
            conn.execute_batch("ALTER TABLE members ADD COLUMN hidden INTEGER NOT NULL DEFAULT 0;")?;
        }
        // The server's age: its first account (the owner, made on the setup screen), or now.
        conn.execute(
            "INSERT OR IGNORE INTO server_meta (k, v) VALUES ('created', COALESCE((SELECT MIN(created) FROM users WHERE kind = 'user'), ?1))",
            [crate::util::now_ms()],
        )?;
    }
    // 37 (4.2, karar 0061 §B, PROTOCOL §39): end-to-end encrypted private channels. A
    // channel's encryption id, epoch and when it was turned on; the sender keys members'
    // devices hand each other (ciphertext only, one row per receiving device). The epoch
    // goes up in the database itself whenever a member or a member's device goes, so that
    // no code path that removes one can forget it. (Schema 36 was reserved during 4.2 work
    // and is unused: there is no 36 block. This block checks what it adds before adding it.)
    if version < 37 {
        let has: bool = conn.query_row("SELECT COUNT(*) FROM pragma_table_info('channels') WHERE name = 'e2ee_id'", [], |r| r.get::<_, i64>(0))? > 0;
        if !has {
            conn.execute_batch(
                "ALTER TABLE channels ADD COLUMN e2ee_id TEXT;
                 ALTER TABLE channels ADD COLUMN e2ee_epoch INTEGER NOT NULL DEFAULT 0;
                 ALTER TABLE channels ADD COLUMN e2ee_since INTEGER;
                 ALTER TABLE channels ADD COLUMN e2ee_by TEXT NOT NULL DEFAULT '';",
            )?;
        }
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS e2ee_skeys (
                 id INTEGER PRIMARY KEY,
                 channel_id INTEGER NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
                 sender_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                 sender_device TEXT NOT NULL REFERENCES e2ee_devices(id) ON DELETE CASCADE,
                 recipient_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                 device TEXT NOT NULL REFERENCES e2ee_devices(id) ON DELETE CASCADE,
                 key_id TEXT NOT NULL,
                 epoch INTEGER NOT NULL,
                 data TEXT NOT NULL,
                 created INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS e2ee_skeys_device ON e2ee_skeys (device, id);
             CREATE INDEX IF NOT EXISTS e2ee_skeys_pair ON e2ee_skeys (channel_id, sender_device, device);
             CREATE INDEX IF NOT EXISTS e2ee_skeys_recipient ON e2ee_skeys (channel_id, recipient_id);
             CREATE TRIGGER IF NOT EXISTS members_e2ee_left AFTER DELETE ON members
             WHEN (SELECT e2ee_id FROM channels WHERE id = OLD.channel_id) IS NOT NULL
             BEGIN
                 UPDATE channels SET e2ee_epoch = e2ee_epoch + 1 WHERE id = OLD.channel_id;
                 DELETE FROM e2ee_skeys WHERE channel_id = OLD.channel_id AND recipient_id = OLD.user_id;
             END;
             CREATE TRIGGER IF NOT EXISTS devices_e2ee_left AFTER DELETE ON e2ee_devices
             BEGIN
                 UPDATE channels SET e2ee_epoch = e2ee_epoch + 1
                 WHERE e2ee_id IS NOT NULL AND id IN (SELECT channel_id FROM members WHERE user_id = OLD.user_id);
             END;",
        )?;
    }
    // 38 (5.0, karar 0062, docs/OMNICHANNEL.md §5, PROTOCOL §41): the support centre's
    // foundation. Every table carries `workspace_id`, and every query in
    // `api_support.rs` is scoped by it (one business never sees another's data). Removing a
    // workspace removes everything in it; removing an account removes its memberships and
    // keeps its past messages and assignments without the name (SET NULL).
    if version < 38 {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS sp_workspaces (
                 id INTEGER PRIMARY KEY,
                 name TEXT NOT NULL,
                 created_by INTEGER REFERENCES users(id) ON DELETE SET NULL,
                 created INTEGER NOT NULL,
                 settings TEXT NOT NULL DEFAULT '{}'
             );
             CREATE TABLE IF NOT EXISTS sp_members (
                 workspace_id INTEGER NOT NULL REFERENCES sp_workspaces(id) ON DELETE CASCADE,
                 user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                 role TEXT NOT NULL CHECK (role IN ('owner', 'admin', 'agent', 'viewer')),
                 availability TEXT NOT NULL DEFAULT 'online' CHECK (availability IN ('online', 'busy', 'away')),
                 added INTEGER NOT NULL,
                 last_auto INTEGER,
                 PRIMARY KEY (workspace_id, user_id)
             ) WITHOUT ROWID;
             CREATE INDEX IF NOT EXISTS sp_members_user ON sp_members (user_id);
             CREATE TABLE IF NOT EXISTS sp_invites (
                 workspace_id INTEGER NOT NULL REFERENCES sp_workspaces(id) ON DELETE CASCADE,
                 user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                 role TEXT NOT NULL CHECK (role IN ('owner', 'admin', 'agent', 'viewer')),
                 invited_by INTEGER REFERENCES users(id) ON DELETE SET NULL,
                 created INTEGER NOT NULL,
                 PRIMARY KEY (workspace_id, user_id)
             ) WITHOUT ROWID;
             CREATE INDEX IF NOT EXISTS sp_invites_user ON sp_invites (user_id);
             CREATE TABLE IF NOT EXISTS sp_teams (
                 id INTEGER PRIMARY KEY,
                 workspace_id INTEGER NOT NULL REFERENCES sp_workspaces(id) ON DELETE CASCADE,
                 name TEXT NOT NULL,
                 created INTEGER NOT NULL
             );
             CREATE UNIQUE INDEX IF NOT EXISTS sp_teams_name ON sp_teams (workspace_id, name COLLATE NOCASE);
             CREATE TABLE IF NOT EXISTS sp_team_members (
                 team_id INTEGER NOT NULL REFERENCES sp_teams(id) ON DELETE CASCADE,
                 user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                 PRIMARY KEY (team_id, user_id)
             ) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS sp_inboxes (
                 id INTEGER PRIMARY KEY,
                 workspace_id INTEGER NOT NULL REFERENCES sp_workspaces(id) ON DELETE CASCADE,
                 kind TEXT NOT NULL,
                 name TEXT NOT NULL,
                 team_id INTEGER REFERENCES sp_teams(id) ON DELETE SET NULL,
                 enabled INTEGER NOT NULL DEFAULT 1,
                 settings TEXT NOT NULL DEFAULT '{}',
                 -- The channel's secrets (bot token, mail passwords): AES-256-GCM with the
                 -- server's support key, bound to this inbox's id. Never sent to an app.
                 secrets TEXT,
                 -- What magnup-omni last reported: {ok, error, info, at}.
                 status TEXT NOT NULL DEFAULT '{}',
                 -- WhatsApp: the approved message templates magnup-omni last read from Meta.
                 templates TEXT NOT NULL DEFAULT '[]',
                 created INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS sp_inboxes_ws ON sp_inboxes (workspace_id);
             CREATE TABLE IF NOT EXISTS sp_contacts (
                 id INTEGER PRIMARY KEY,
                 workspace_id INTEGER NOT NULL REFERENCES sp_workspaces(id) ON DELETE CASCADE,
                 name TEXT NOT NULL DEFAULT '',
                 email TEXT NOT NULL DEFAULT '',
                 phone TEXT NOT NULL DEFAULT '',
                 lang TEXT NOT NULL DEFAULT '',
                 attrs TEXT NOT NULL DEFAULT '{}',
                 blocked INTEGER NOT NULL DEFAULT 0,
                 created INTEGER NOT NULL,
                 updated INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS sp_contacts_ws ON sp_contacts (workspace_id, updated);
             CREATE INDEX IF NOT EXISTS sp_contacts_email ON sp_contacts (workspace_id, email COLLATE NOCASE) WHERE email <> '';
             CREATE TABLE IF NOT EXISTS sp_contact_ids (
                 id INTEGER PRIMARY KEY,
                 workspace_id INTEGER NOT NULL REFERENCES sp_workspaces(id) ON DELETE CASCADE,
                 contact_id INTEGER NOT NULL REFERENCES sp_contacts(id) ON DELETE CASCADE,
                 inbox_id INTEGER NOT NULL REFERENCES sp_inboxes(id) ON DELETE CASCADE,
                 external_id TEXT NOT NULL,
                 UNIQUE (inbox_id, external_id)
             );
             CREATE INDEX IF NOT EXISTS sp_contact_ids_contact ON sp_contact_ids (contact_id);
             CREATE TABLE IF NOT EXISTS sp_conversations (
                 id INTEGER PRIMARY KEY,
                 workspace_id INTEGER NOT NULL REFERENCES sp_workspaces(id) ON DELETE CASCADE,
                 inbox_id INTEGER NOT NULL REFERENCES sp_inboxes(id) ON DELETE CASCADE,
                 contact_id INTEGER NOT NULL REFERENCES sp_contacts(id) ON DELETE CASCADE,
                 status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'pending', 'snoozed', 'resolved')),
                 priority TEXT NOT NULL DEFAULT 'none' CHECK (priority IN ('none', 'low', 'medium', 'high', 'urgent')),
                 assignee_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
                 team_id INTEGER REFERENCES sp_teams(id) ON DELETE SET NULL,
                 subject TEXT NOT NULL DEFAULT '',
                 snooze_until INTEGER,
                 created INTEGER NOT NULL,
                 updated INTEGER NOT NULL,
                 last_incoming INTEGER,
                 first_reply_at INTEGER,
                 resolved_at INTEGER,
                 -- SLA deadlines (support_sla.rs) and which were missed (1 first, 2 next, 4 resolution).
                 sla_first_due INTEGER,
                 sla_next_due INTEGER,
                 sla_resolve_due INTEGER,
                 sla_breached INTEGER NOT NULL DEFAULT 0,
                 -- Which deadlines ever applied (same bits): reports' SLA compliance.
                 sla_tracked INTEGER NOT NULL DEFAULT 0,
                 -- The bot: `on` while it answers, `off` once a person is in (for good).
                 bot TEXT CHECK (bot IS NULL OR bot IN ('on', 'off'))
             );
             CREATE INDEX IF NOT EXISTS sp_conv_bot ON sp_conversations (updated) WHERE bot = 'on' AND status = 'open';
             CREATE INDEX IF NOT EXISTS sp_conv_created ON sp_conversations (workspace_id, created);
             CREATE INDEX IF NOT EXISTS sp_conv_resolved ON sp_conversations (workspace_id, resolved_at) WHERE resolved_at IS NOT NULL;
             CREATE INDEX IF NOT EXISTS sp_conv_sla ON sp_conversations (sla_first_due, sla_next_due, sla_resolve_due) WHERE status <> 'resolved';
             CREATE INDEX IF NOT EXISTS sp_conv_ws ON sp_conversations (workspace_id, status, updated);
             CREATE INDEX IF NOT EXISTS sp_conv_assignee ON sp_conversations (workspace_id, assignee_id, updated);
             CREATE INDEX IF NOT EXISTS sp_conv_contact ON sp_conversations (contact_id, inbox_id, status);
             CREATE TABLE IF NOT EXISTS sp_conv_labels (
                 conversation_id INTEGER NOT NULL REFERENCES sp_conversations(id) ON DELETE CASCADE,
                 label TEXT NOT NULL COLLATE NOCASE,
                 PRIMARY KEY (conversation_id, label)
             ) WITHOUT ROWID;
             CREATE INDEX IF NOT EXISTS sp_conv_labels_label ON sp_conv_labels (label);
             CREATE TABLE IF NOT EXISTS sp_messages (
                 id INTEGER PRIMARY KEY,
                 workspace_id INTEGER NOT NULL REFERENCES sp_workspaces(id) ON DELETE CASCADE,
                 conversation_id INTEGER NOT NULL REFERENCES sp_conversations(id) ON DELETE CASCADE,
                 inbox_id INTEGER NOT NULL REFERENCES sp_inboxes(id) ON DELETE CASCADE,
                 kind TEXT NOT NULL CHECK (kind IN ('in', 'out', 'note', 'system')),
                 author_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
                 body TEXT NOT NULL,
                 external_id TEXT,
                 delivery TEXT CHECK (delivery IS NULL OR delivery IN ('queued', 'sending', 'sent', 'delivered', 'read', 'failed')),
                 -- When magnup-omni took a reply to send (`sending`); a stale claim is queued again.
                 claimed_at INTEGER,
                 error TEXT,
                 -- A WhatsApp template reply: {name, language, params}; `body` holds its text.
                 template TEXT,
                 -- Sent by the workspace itself (out-of-hours reply), not by an agent.
                 auto INTEGER NOT NULL DEFAULT 0,
                 -- Written through the API: the key's name, and the caller's Idempotency-Key.
                 via TEXT,
                 idem TEXT,
                 -- The bot's answer, and the articles it is from.
                 bot INTEGER NOT NULL DEFAULT 0,
                 articles TEXT,
                 created INTEGER NOT NULL
             );
             CREATE UNIQUE INDEX IF NOT EXISTS sp_messages_idem ON sp_messages (workspace_id, idem) WHERE idem IS NOT NULL;
             CREATE INDEX IF NOT EXISTS sp_messages_outbox ON sp_messages (delivery) WHERE delivery IN ('queued', 'sending');
             CREATE INDEX IF NOT EXISTS sp_messages_conv ON sp_messages (conversation_id, id);
             CREATE INDEX IF NOT EXISTS sp_messages_in ON sp_messages (workspace_id, created) WHERE kind = 'in';
             CREATE UNIQUE INDEX IF NOT EXISTS sp_messages_ext ON sp_messages (inbox_id, external_id) WHERE external_id IS NOT NULL;
             CREATE TABLE IF NOT EXISTS sp_canned (
                 id INTEGER PRIMARY KEY,
                 workspace_id INTEGER NOT NULL REFERENCES sp_workspaces(id) ON DELETE CASCADE,
                 short TEXT NOT NULL,
                 body TEXT NOT NULL,
                 created INTEGER NOT NULL
             );
             CREATE UNIQUE INDEX IF NOT EXISTS sp_canned_short ON sp_canned (workspace_id, short COLLATE NOCASE);
             CREATE TABLE IF NOT EXISTS sp_reads (
                 conversation_id INTEGER NOT NULL REFERENCES sp_conversations(id) ON DELETE CASCADE,
                 user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                 last_read INTEGER NOT NULL,
                 PRIMARY KEY (conversation_id, user_id)
             ) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS sp_push_pending (
                 device_id INTEGER NOT NULL REFERENCES push_devices(id) ON DELETE CASCADE,
                 message_id INTEGER NOT NULL REFERENCES sp_messages(id) ON DELETE CASCADE,
                 ts INTEGER NOT NULL,
                 PRIMARY KEY (device_id, message_id)
             ) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS sp_audit (
                 id INTEGER PRIMARY KEY,
                 workspace_id INTEGER NOT NULL REFERENCES sp_workspaces(id) ON DELETE CASCADE,
                 actor_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
                 action TEXT NOT NULL,
                 detail TEXT NOT NULL DEFAULT '{}',
                 created INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS sp_audit_ws ON sp_audit (workspace_id, id);
             CREATE TABLE IF NOT EXISTS sp_rules (
                 id INTEGER PRIMARY KEY,
                 workspace_id INTEGER NOT NULL REFERENCES sp_workspaces(id) ON DELETE CASCADE,
                 name TEXT NOT NULL,
                 enabled INTEGER NOT NULL DEFAULT 1,
                 trigger TEXT NOT NULL,
                 match_any INTEGER NOT NULL DEFAULT 0,
                 conditions TEXT NOT NULL DEFAULT '[]',
                 actions TEXT NOT NULL,
                 stop INTEGER NOT NULL DEFAULT 0,
                 position INTEGER NOT NULL DEFAULT 0,
                 runs INTEGER NOT NULL DEFAULT 0,
                 last_run INTEGER,
                 created INTEGER NOT NULL,
                 updated INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS sp_rules_ws ON sp_rules (workspace_id, trigger, position);
             CREATE TABLE IF NOT EXISTS sp_rule_runs (
                 id INTEGER PRIMARY KEY,
                 rule_id INTEGER NOT NULL REFERENCES sp_rules(id) ON DELETE CASCADE,
                 conversation_id INTEGER REFERENCES sp_conversations(id) ON DELETE SET NULL,
                 at INTEGER NOT NULL,
                 result TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS sp_rule_runs_rule ON sp_rule_runs (rule_id, id);
             CREATE INDEX IF NOT EXISTS sp_rule_runs_conv ON sp_rule_runs (rule_id, conversation_id, at);
             CREATE TABLE IF NOT EXISTS sp_csat (
                 id INTEGER PRIMARY KEY,
                 workspace_id INTEGER NOT NULL REFERENCES sp_workspaces(id) ON DELETE CASCADE,
                 conversation_id INTEGER NOT NULL UNIQUE REFERENCES sp_conversations(id) ON DELETE CASCADE,
                 inbox_id INTEGER NOT NULL,
                 contact_id INTEGER NOT NULL,
                 assignee_id INTEGER,
                 team_id INTEGER,
                 message_id INTEGER,
                 token_hash TEXT NOT NULL UNIQUE,
                 rating INTEGER CHECK (rating BETWEEN 1 AND 5),
                 comment TEXT NOT NULL DEFAULT '',
                 created INTEGER NOT NULL,
                 answered INTEGER
             );
             CREATE INDEX IF NOT EXISTS sp_csat_contact ON sp_csat (contact_id, inbox_id, created);
             CREATE INDEX IF NOT EXISTS sp_csat_ws ON sp_csat (workspace_id, created);
             CREATE INDEX IF NOT EXISTS sp_csat_msg ON sp_csat (message_id);
             CREATE TABLE IF NOT EXISTS sp_ai (
                 workspace_id INTEGER PRIMARY KEY REFERENCES sp_workspaces(id) ON DELETE CASCADE,
                 url TEXT NOT NULL,
                 model TEXT NOT NULL,
                 secret TEXT,
                 enabled INTEGER NOT NULL DEFAULT 0,
                 mask INTEGER NOT NULL DEFAULT 1,
                 monthly INTEGER NOT NULL,
                 bot TEXT NOT NULL DEFAULT '{}',
                 last_at INTEGER,
                 last_error TEXT
             );
             CREATE TABLE IF NOT EXISTS sp_ai_usage (
                 workspace_id INTEGER NOT NULL REFERENCES sp_workspaces(id) ON DELETE CASCADE,
                 month INTEGER NOT NULL,
                 calls INTEGER NOT NULL DEFAULT 0,
                 tokens_in INTEGER NOT NULL DEFAULT 0,
                 tokens_out INTEGER NOT NULL DEFAULT 0,
                 PRIMARY KEY (workspace_id, month)
             ) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS sp_articles (
                 id INTEGER PRIMARY KEY,
                 workspace_id INTEGER NOT NULL REFERENCES sp_workspaces(id) ON DELETE CASCADE,
                 title TEXT NOT NULL,
                 body TEXT NOT NULL,
                 enabled INTEGER NOT NULL DEFAULT 1,
                 updated INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS sp_articles_ws ON sp_articles (workspace_id);
             CREATE VIRTUAL TABLE IF NOT EXISTS sp_articles_fts USING fts5(title, body, tokenize = 'unicode61 remove_diacritics 2');
             CREATE TRIGGER IF NOT EXISTS sp_articles_gone AFTER DELETE ON sp_articles
             BEGIN DELETE FROM sp_articles_fts WHERE rowid = OLD.id; END;
             -- Bridges (5.0 K7, docs/KOPRULER.md): people's accounts on other networks...
             CREATE TABLE IF NOT EXISTS br_accounts (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                 network TEXT NOT NULL,
                 name TEXT NOT NULL,
                 config TEXT NOT NULL DEFAULT '{}',
                 session TEXT,
                 state TEXT NOT NULL,
                 step TEXT,
                 error TEXT,
                 created INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS br_accounts_user ON br_accounts (user_id);
             -- Accounts to be signed out on their network. Filled whichever way one goes (its
             -- owner's account may be deleted), and kept until magnup-omni has done it.
             CREATE TABLE IF NOT EXISTS br_gone (
                 account_id INTEGER PRIMARY KEY,
                 network TEXT NOT NULL,
                 config TEXT NOT NULL,
                 session TEXT,
                 created INTEGER NOT NULL,
                 claimed_at INTEGER
             );
             CREATE TRIGGER IF NOT EXISTS br_account_gone AFTER DELETE ON br_accounts
             BEGIN
                 INSERT OR REPLACE INTO br_gone (account_id, network, config, session, created) VALUES (OLD.id, OLD.network, OLD.config, OLD.session, CAST(strftime('%s', 'now') AS INTEGER) * 1000);
             END;
             CREATE TABLE IF NOT EXISTS br_rooms (
                 id INTEGER PRIMARY KEY,
                 account_id INTEGER NOT NULL REFERENCES br_accounts(id) ON DELETE CASCADE,
                 external_id TEXT NOT NULL,
                 name TEXT NOT NULL,
                 kind TEXT NOT NULL CHECK (kind IN ('dm', 'group')),
                 muted INTEGER NOT NULL DEFAULT 0,
                 locked INTEGER NOT NULL DEFAULT 0,
                 last_read INTEGER NOT NULL DEFAULT 0,
                 last_at INTEGER,
                 UNIQUE (account_id, external_id)
             );
             CREATE TABLE IF NOT EXISTS br_messages (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 room_id INTEGER NOT NULL REFERENCES br_rooms(id) ON DELETE CASCADE,
                 external_id TEXT,
                 author TEXT NOT NULL,
                 mine INTEGER NOT NULL,
                 body TEXT NOT NULL,
                 delivery TEXT,
                 error TEXT,
                 claimed_at INTEGER,
                 ts INTEGER NOT NULL,
                 edited INTEGER NOT NULL DEFAULT 0,
                 deleted INTEGER NOT NULL DEFAULT 0
             );
             CREATE UNIQUE INDEX IF NOT EXISTS br_messages_ext ON br_messages (room_id, external_id) WHERE external_id IS NOT NULL;
             CREATE INDEX IF NOT EXISTS br_messages_room ON br_messages (room_id, ts, id);
             CREATE INDEX IF NOT EXISTS br_messages_unread ON br_messages (room_id, id) WHERE mine = 0;
             CREATE INDEX IF NOT EXISTS br_messages_out ON br_messages (delivery) WHERE delivery IN ('queued', 'sending');
             -- ... and channels that mirror one elsewhere through a bot.
             CREATE TABLE IF NOT EXISTS br_bots (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                 network TEXT NOT NULL,
                 name TEXT NOT NULL,
                 secret TEXT NOT NULL,
                 state TEXT NOT NULL,
                 error TEXT,
                 url TEXT,
                 channels TEXT NOT NULL DEFAULT '[]',
                 created INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS br_links (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 bot_id INTEGER NOT NULL REFERENCES br_bots(id) ON DELETE CASCADE,
                 channel_id INTEGER NOT NULL REFERENCES channels(id) ON DELETE CASCADE,
                 external_id TEXT NOT NULL,
                 external_name TEXT NOT NULL,
                 webhook_user INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                 created INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS br_links_channel ON br_links (channel_id);
             CREATE INDEX IF NOT EXISTS br_links_bot ON br_links (bot_id);
             CREATE TRIGGER IF NOT EXISTS br_link_gone AFTER DELETE ON br_links
             BEGIN
                 DELETE FROM members WHERE user_id = OLD.webhook_user AND channel_id = OLD.channel_id;
             END;
             CREATE TABLE IF NOT EXISTS br_link_map (
                 link_id INTEGER NOT NULL REFERENCES br_links(id) ON DELETE CASCADE,
                 message_id INTEGER NOT NULL,
                 external_id TEXT NOT NULL,
                 created INTEGER NOT NULL,
                 PRIMARY KEY (link_id, external_id)
             ) WITHOUT ROWID;
             CREATE INDEX IF NOT EXISTS br_link_map_message ON br_link_map (message_id);
             CREATE TABLE IF NOT EXISTS br_link_out (
                 id INTEGER PRIMARY KEY,
                 link_id INTEGER NOT NULL REFERENCES br_links(id) ON DELETE CASCADE,
                 message_id INTEGER NOT NULL,
                 op TEXT NOT NULL,
                 claimed_at INTEGER,
                 created INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS br_link_out_link ON br_link_out (link_id);
             -- In the database itself, so that no way of writing, changing or removing a message
             -- (purges, disappearing messages) can forget a linked channel. A link never hears
             -- its own messages; threads stay here.
             CREATE TRIGGER IF NOT EXISTS br_said AFTER INSERT ON messages
             WHEN NEW.channel_id IS NOT NULL AND NEW.thread IS NULL
             BEGIN
                 INSERT INTO br_link_out (link_id, message_id, op, created) SELECT id, NEW.id, 'new', NEW.ts FROM br_links WHERE channel_id = NEW.channel_id AND webhook_user <> NEW.from_id;
             END;
             CREATE TRIGGER IF NOT EXISTS br_changed AFTER UPDATE OF text, deleted ON messages
             WHEN NEW.channel_id IS NOT NULL AND (NEW.text IS NOT OLD.text OR NEW.deleted IS NOT OLD.deleted)
             BEGIN
                 INSERT INTO br_link_out (link_id, message_id, op, created) SELECT l.id, NEW.id, CASE WHEN NEW.deleted THEN 'delete' ELSE 'edit' END, CAST(strftime('%s', 'now') AS INTEGER) * 1000
                     FROM br_links l WHERE l.channel_id = NEW.channel_id AND l.webhook_user <> NEW.from_id;
             END;
             CREATE TRIGGER IF NOT EXISTS br_gone AFTER DELETE ON messages
             WHEN OLD.channel_id IS NOT NULL AND OLD.deleted = 0
             BEGIN
                 INSERT INTO br_link_out (link_id, message_id, op, created) SELECT l.id, OLD.id, 'delete', CAST(strftime('%s', 'now') AS INTEGER) * 1000
                     FROM br_links l WHERE l.channel_id = OLD.channel_id AND l.webhook_user <> OLD.from_id;
             END;
             CREATE TABLE IF NOT EXISTS sp_webhooks (
                 id INTEGER PRIMARY KEY,
                 workspace_id INTEGER NOT NULL REFERENCES sp_workspaces(id) ON DELETE CASCADE,
                 url TEXT NOT NULL,
                 events TEXT NOT NULL,
                 secret TEXT NOT NULL,
                 enabled INTEGER NOT NULL DEFAULT 1,
                 -- Why it was turned off by the server: `gone` or `failing`.
                 disabled TEXT,
                 failing_since INTEGER,
                 last_at INTEGER,
                 last_status INTEGER,
                 last_error TEXT,
                 created INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS sp_webhooks_ws ON sp_webhooks (workspace_id);
             CREATE TABLE IF NOT EXISTS sp_webhook_queue (
                 id INTEGER PRIMARY KEY,
                 webhook_id INTEGER NOT NULL REFERENCES sp_webhooks(id) ON DELETE CASCADE,
                 conversation_id INTEGER REFERENCES sp_conversations(id) ON DELETE CASCADE,
                 event TEXT NOT NULL,
                 body TEXT NOT NULL,
                 status TEXT NOT NULL DEFAULT 'waiting' CHECK (status IN ('waiting', 'sent', 'failed')),
                 attempts INTEGER NOT NULL DEFAULT 0,
                 http_status INTEGER,
                 error TEXT,
                 next_at INTEGER,
                 done_at INTEGER,
                 created INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS sp_webhook_queue_due ON sp_webhook_queue (webhook_id, next_at) WHERE status = 'waiting';
             CREATE INDEX IF NOT EXISTS sp_webhook_queue_hook ON sp_webhook_queue (webhook_id, id);
             CREATE INDEX IF NOT EXISTS sp_webhook_queue_conv ON sp_webhook_queue (conversation_id);
             CREATE TABLE IF NOT EXISTS sp_api_keys (
                 id INTEGER PRIMARY KEY,
                 workspace_id INTEGER NOT NULL REFERENCES sp_workspaces(id) ON DELETE CASCADE,
                 -- The key acts as this member, with their role at the time of the call.
                 user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                 name TEXT NOT NULL,
                 access TEXT NOT NULL CHECK (access IN ('read', 'write')),
                 token_hash TEXT NOT NULL UNIQUE,
                 hint TEXT NOT NULL,
                 expires INTEGER,
                 last_used INTEGER,
                 created INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS sp_api_keys_ws ON sp_api_keys (workspace_id);
             -- A workspace is never left without an owner, whichever way its last one goes (their
             -- account may be deleted): the next in rank becomes it; with nobody left, its
             -- customers' data goes too.
             CREATE TRIGGER IF NOT EXISTS sp_owner_left AFTER DELETE ON sp_members
             WHEN OLD.role = 'owner' AND EXISTS (SELECT 1 FROM sp_workspaces WHERE id = OLD.workspace_id)
              AND NOT EXISTS (SELECT 1 FROM sp_members WHERE workspace_id = OLD.workspace_id AND role = 'owner')
             BEGIN
                 UPDATE sp_members SET role = 'owner' WHERE workspace_id = OLD.workspace_id AND user_id =
                     (SELECT user_id FROM sp_members WHERE workspace_id = OLD.workspace_id ORDER BY CASE role WHEN 'admin' THEN 0 WHEN 'agent' THEN 1 ELSE 2 END, added LIMIT 1);
                 DELETE FROM sp_workspaces WHERE id = OLD.workspace_id AND NOT EXISTS (SELECT 1 FROM sp_members WHERE workspace_id = OLD.workspace_id);
             END;
             CREATE TRIGGER IF NOT EXISTS sp_member_left AFTER DELETE ON sp_members
             BEGIN
                 DELETE FROM sp_api_keys WHERE user_id = OLD.user_id AND workspace_id = OLD.workspace_id;
                 DELETE FROM sp_team_members WHERE user_id = OLD.user_id
                     AND team_id IN (SELECT id FROM sp_teams WHERE workspace_id = OLD.workspace_id);
                 UPDATE sp_conversations SET assignee_id = NULL
                     WHERE workspace_id = OLD.workspace_id AND assignee_id = OLD.user_id;
                 DELETE FROM sp_reads WHERE user_id = OLD.user_id
                     AND conversation_id IN (SELECT id FROM sp_conversations WHERE workspace_id = OLD.workspace_id);
             END;
             -- A second wall behind the code: a row can only point at rows of its own
             -- workspace, and only a member can be assigned or put in a team.
             CREATE TRIGGER IF NOT EXISTS sp_inbox_ws BEFORE INSERT ON sp_inboxes
             WHEN NEW.team_id IS NOT NULL AND (SELECT workspace_id FROM sp_teams WHERE id = NEW.team_id) IS NOT NEW.workspace_id
             BEGIN SELECT RAISE(ABORT, 'sp_ws_mismatch'); END;
             CREATE TRIGGER IF NOT EXISTS sp_inbox_ws_u BEFORE UPDATE OF team_id, workspace_id ON sp_inboxes
             WHEN NEW.team_id IS NOT NULL AND (SELECT workspace_id FROM sp_teams WHERE id = NEW.team_id) IS NOT NEW.workspace_id
             BEGIN SELECT RAISE(ABORT, 'sp_ws_mismatch'); END;
             CREATE TRIGGER IF NOT EXISTS sp_team_member_ws BEFORE INSERT ON sp_team_members
             WHEN NOT EXISTS (SELECT 1 FROM sp_members m JOIN sp_teams t ON t.workspace_id = m.workspace_id
                              WHERE t.id = NEW.team_id AND m.user_id = NEW.user_id)
             BEGIN SELECT RAISE(ABORT, 'sp_ws_mismatch'); END;
             CREATE TRIGGER IF NOT EXISTS sp_contact_id_ws BEFORE INSERT ON sp_contact_ids
             WHEN (SELECT workspace_id FROM sp_contacts WHERE id = NEW.contact_id) IS NOT NEW.workspace_id
               OR (SELECT workspace_id FROM sp_inboxes WHERE id = NEW.inbox_id) IS NOT NEW.workspace_id
             BEGIN SELECT RAISE(ABORT, 'sp_ws_mismatch'); END;
             CREATE TRIGGER IF NOT EXISTS sp_contact_id_ws_u BEFORE UPDATE ON sp_contact_ids
             WHEN (SELECT workspace_id FROM sp_contacts WHERE id = NEW.contact_id) IS NOT NEW.workspace_id
               OR (SELECT workspace_id FROM sp_inboxes WHERE id = NEW.inbox_id) IS NOT NEW.workspace_id
             BEGIN SELECT RAISE(ABORT, 'sp_ws_mismatch'); END;
             CREATE TRIGGER IF NOT EXISTS sp_conv_ws BEFORE INSERT ON sp_conversations
             WHEN (SELECT workspace_id FROM sp_inboxes WHERE id = NEW.inbox_id) IS NOT NEW.workspace_id
               OR (SELECT workspace_id FROM sp_contacts WHERE id = NEW.contact_id) IS NOT NEW.workspace_id
               OR (NEW.team_id IS NOT NULL AND (SELECT workspace_id FROM sp_teams WHERE id = NEW.team_id) IS NOT NEW.workspace_id)
               OR (NEW.assignee_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM sp_members WHERE workspace_id = NEW.workspace_id AND user_id = NEW.assignee_id))
             BEGIN SELECT RAISE(ABORT, 'sp_ws_mismatch'); END;
             CREATE TRIGGER IF NOT EXISTS sp_conv_ws_u BEFORE UPDATE OF workspace_id, inbox_id, contact_id, team_id, assignee_id ON sp_conversations
             WHEN (SELECT workspace_id FROM sp_inboxes WHERE id = NEW.inbox_id) IS NOT NEW.workspace_id
               OR (SELECT workspace_id FROM sp_contacts WHERE id = NEW.contact_id) IS NOT NEW.workspace_id
               OR (NEW.team_id IS NOT NULL AND (SELECT workspace_id FROM sp_teams WHERE id = NEW.team_id) IS NOT NEW.workspace_id)
               OR (NEW.assignee_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM sp_members WHERE workspace_id = NEW.workspace_id AND user_id = NEW.assignee_id))
             BEGIN SELECT RAISE(ABORT, 'sp_ws_mismatch'); END;
             CREATE TRIGGER IF NOT EXISTS sp_message_ws BEFORE INSERT ON sp_messages
             WHEN (SELECT workspace_id FROM sp_conversations WHERE id = NEW.conversation_id) IS NOT NEW.workspace_id
               OR (SELECT inbox_id FROM sp_conversations WHERE id = NEW.conversation_id) IS NOT NEW.inbox_id
             BEGIN SELECT RAISE(ABORT, 'sp_ws_mismatch'); END;
             CREATE TRIGGER IF NOT EXISTS sp_message_frozen BEFORE UPDATE OF workspace_id, conversation_id, inbox_id ON sp_messages
             BEGIN SELECT RAISE(ABORT, 'sp_ws_mismatch'); END;",
        )?;
    }
    // 5.0, support centre (karar 0062, sixth round): files, search, who sees which channel,
    // mentions, macros, custom fields, verified customers, keeping times and quotas.
    if version < 39 {
        let has = |t: &str, col: &str| -> rusqlite::Result<bool> {
            Ok(conn.query_row("SELECT COUNT(*) FROM pragma_table_info(?1) WHERE name = ?2", [t, col], |r| r.get::<_, i64>(0))? > 0)
        };
        for (t, col, decl) in [
            // Set by the server's owner: {agents, inboxes, files_mb, conversations, ai_calls}.
            ("sp_workspaces", "quota", "TEXT NOT NULL DEFAULT '{}'"),
            ("sp_workspaces", "suspended", "INTEGER NOT NULL DEFAULT 0"),
            // What the member wants to be told: {new, reply, mention, sla} (absent: yes).
            ("sp_members", "notify", "TEXT NOT NULL DEFAULT '{}'"),
            ("sp_members", "views", "TEXT NOT NULL DEFAULT '[]'"),
            ("sp_rules", "after_min", "INTEGER"),
            // Only those in sp_inbox_access, and admins, see its conversations.
            ("sp_inboxes", "restricted", "INTEGER NOT NULL DEFAULT 0"),
            // The site vouched for who they are (a signed identity in the widget).
            ("sp_contacts", "verified", "INTEGER NOT NULL DEFAULT 0"),
            ("sp_conversations", "attrs", "TEXT NOT NULL DEFAULT '{}'"),
            // The customer's id on the channel it runs on: a customer may have several after
            // two records were joined, and a reply must reach the one who wrote.
            ("sp_conversations", "sender", "TEXT"),
            // The customer has read up to this message (the site widget).
            ("sp_conversations", "seen_by_customer", "INTEGER NOT NULL DEFAULT 0"),
        ] {
            if !has(t, col)? {
                conn.execute_batch(&format!("ALTER TABLE {t} ADD COLUMN {col} {decl};"))?;
            }
        }
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS sp_inbox_access (
                 id INTEGER PRIMARY KEY,
                 inbox_id INTEGER NOT NULL REFERENCES sp_inboxes(id) ON DELETE CASCADE,
                 user_id INTEGER REFERENCES users(id) ON DELETE CASCADE,
                 team_id INTEGER REFERENCES sp_teams(id) ON DELETE CASCADE,
                 CHECK ((user_id IS NULL) <> (team_id IS NULL))
             );
             CREATE INDEX IF NOT EXISTS sp_inbox_access_inbox ON sp_inbox_access (inbox_id);
             CREATE INDEX IF NOT EXISTS sp_inbox_access_user ON sp_inbox_access (user_id);
             CREATE INDEX IF NOT EXISTS sp_inbox_access_team ON sp_inbox_access (team_id);
             CREATE TRIGGER IF NOT EXISTS sp_inbox_access_ws BEFORE INSERT ON sp_inbox_access
             WHEN (NEW.team_id IS NOT NULL AND (SELECT workspace_id FROM sp_teams WHERE id = NEW.team_id) IS NOT (SELECT workspace_id FROM sp_inboxes WHERE id = NEW.inbox_id))
               OR (NEW.user_id IS NOT NULL AND NOT EXISTS (SELECT 1 FROM sp_members m JOIN sp_inboxes i ON i.workspace_id = m.workspace_id WHERE i.id = NEW.inbox_id AND m.user_id = NEW.user_id))
             BEGIN SELECT RAISE(ABORT, 'sp_ws_mismatch'); END;
             CREATE TRIGGER IF NOT EXISTS sp_member_left_access AFTER DELETE ON sp_members
             BEGIN
                 DELETE FROM sp_inbox_access WHERE user_id = OLD.user_id
                     AND inbox_id IN (SELECT id FROM sp_inboxes WHERE workspace_id = OLD.workspace_id);
                 DELETE FROM sp_mentions WHERE user_id = OLD.user_id AND workspace_id = OLD.workspace_id;
             END;
             -- Files of support conversations: apart from chat uploads, in `support-files/`,
             -- served only through signed addresses that run out (support_files.rs).
             CREATE TABLE IF NOT EXISTS sp_files (
                 id TEXT PRIMARY KEY,
                 workspace_id INTEGER NOT NULL REFERENCES sp_workspaces(id) ON DELETE CASCADE,
                 inbox_id INTEGER REFERENCES sp_inboxes(id) ON DELETE CASCADE,
                 message_id INTEGER REFERENCES sp_messages(id) ON DELETE CASCADE,
                 -- Who may still put it in a message: `u:<user>`, `v:<visitor>`, `omni` or `k:<API key>`.
                 owner TEXT NOT NULL,
                 name TEXT NOT NULL,
                 mime TEXT NOT NULL,
                 size INTEGER NOT NULL,
                 width INTEGER,
                 height INTEGER,
                 created INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS sp_files_message ON sp_files (message_id);
             CREATE INDEX IF NOT EXISTS sp_files_ws ON sp_files (workspace_id);
             CREATE INDEX IF NOT EXISTS sp_files_loose ON sp_files (created) WHERE message_id IS NULL;
             CREATE TRIGGER IF NOT EXISTS sp_files_ws_check BEFORE UPDATE OF message_id ON sp_files
             WHEN NEW.message_id IS NOT NULL AND (SELECT workspace_id FROM sp_messages WHERE id = NEW.message_id) IS NOT NEW.workspace_id
             BEGIN SELECT RAISE(ABORT, 'sp_ws_mismatch'); END;
             -- Whatever removes the row (a message, a customer, a workspace), the file on disk follows.
             CREATE TABLE IF NOT EXISTS sp_files_gone (id TEXT PRIMARY KEY) WITHOUT ROWID;
             CREATE TRIGGER IF NOT EXISTS sp_files_del AFTER DELETE ON sp_files
             BEGIN INSERT OR IGNORE INTO sp_files_gone (id) VALUES (OLD.id); END;
             -- Media Meta only names in its webhooks: magnup-omni fetches it.
             CREATE TABLE IF NOT EXISTS sp_media (
                 id INTEGER PRIMARY KEY,
                 message_id INTEGER NOT NULL REFERENCES sp_messages(id) ON DELETE CASCADE,
                 inbox_id INTEGER NOT NULL REFERENCES sp_inboxes(id) ON DELETE CASCADE,
                 ref TEXT NOT NULL,
                 tries INTEGER NOT NULL DEFAULT 0,
                 next_at INTEGER NOT NULL
             );
             CREATE INDEX IF NOT EXISTS sp_media_next ON sp_media (next_at);
             CREATE TABLE IF NOT EXISTS sp_mentions (
                 message_id INTEGER NOT NULL REFERENCES sp_messages(id) ON DELETE CASCADE,
                 user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                 workspace_id INTEGER NOT NULL REFERENCES sp_workspaces(id) ON DELETE CASCADE,
                 conversation_id INTEGER NOT NULL REFERENCES sp_conversations(id) ON DELETE CASCADE,
                 PRIMARY KEY (message_id, user_id)
             ) WITHOUT ROWID;
             CREATE INDEX IF NOT EXISTS sp_mentions_user ON sp_mentions (user_id, workspace_id, conversation_id);
             -- `conv.waiting` rules run once for each time a customer waits (since: that message).
             CREATE TABLE IF NOT EXISTS sp_rule_waits (
                 rule_id INTEGER NOT NULL REFERENCES sp_rules(id) ON DELETE CASCADE,
                 conversation_id INTEGER NOT NULL REFERENCES sp_conversations(id) ON DELETE CASCADE,
                 since INTEGER NOT NULL,
                 PRIMARY KEY (rule_id, conversation_id)
             ) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS sp_macros (
                 id INTEGER PRIMARY KEY,
                 workspace_id INTEGER NOT NULL REFERENCES sp_workspaces(id) ON DELETE CASCADE,
                 name TEXT NOT NULL,
                 actions TEXT NOT NULL,
                 created INTEGER NOT NULL
             );
             CREATE UNIQUE INDEX IF NOT EXISTS sp_macros_name ON sp_macros (workspace_id, name COLLATE NOCASE);
             CREATE INDEX IF NOT EXISTS sp_conv_old ON sp_conversations (workspace_id, updated) WHERE status = 'resolved';
             -- Search in conversations. `ws` holds the workspace's own word, so a search never
             -- even reads another workspace's rows. ı and İ as i, like search_norm.
             CREATE VIRTUAL TABLE IF NOT EXISTS sp_messages_fts USING fts5(body, ws, content='', contentless_delete=1, tokenize = 'unicode61 remove_diacritics 2');
             CREATE TRIGGER IF NOT EXISTS sp_messages_fts_in AFTER INSERT ON sp_messages WHEN NEW.kind IN ('in', 'out', 'note')
             BEGIN INSERT INTO sp_messages_fts (rowid, body, ws) VALUES (NEW.id, replace(replace(NEW.body, 'ı', 'i'), 'İ', 'i'), 'w' || NEW.workspace_id || 'w'); END;
             CREATE TRIGGER IF NOT EXISTS sp_messages_fts_out AFTER DELETE ON sp_messages WHEN OLD.kind IN ('in', 'out', 'note')
             BEGIN DELETE FROM sp_messages_fts WHERE rowid = OLD.id; END;
             INSERT INTO sp_messages_fts (rowid, body, ws)
                 SELECT id, replace(replace(body, 'ı', 'i'), 'İ', 'i'), 'w' || workspace_id || 'w' FROM sp_messages
                 WHERE kind IN ('in', 'out', 'note') AND id NOT IN (SELECT rowid FROM sp_messages_fts);",
        )?;
    }
    // 40 (5.1, karar 0063): a support agent's questions in chat channels, and the answers.
    // `question`: the note that asked (its own id for the question itself). `chat_id`: the
    // channel message; its text is the note's, so an edit or a deletion there follows here,
    // whichever way it was done. A channel that is removed leaves its answers.
    if version < 40 {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS sp_asks (
                 message_id INTEGER PRIMARY KEY REFERENCES sp_messages(id) ON DELETE CASCADE,
                 workspace_id INTEGER NOT NULL REFERENCES sp_workspaces(id) ON DELETE CASCADE,
                 conversation_id INTEGER NOT NULL REFERENCES sp_conversations(id) ON DELETE CASCADE,
                 question INTEGER NOT NULL,
                 chat_id INTEGER NOT NULL UNIQUE,
                 channel_id INTEGER REFERENCES channels(id) ON DELETE SET NULL,
                 channel TEXT NOT NULL,
                 gone INTEGER NOT NULL DEFAULT 0,
                 files_left INTEGER NOT NULL DEFAULT 0
             );
             CREATE INDEX IF NOT EXISTS sp_asks_ws ON sp_asks (workspace_id);
             CREATE INDEX IF NOT EXISTS sp_asks_conv ON sp_asks (conversation_id);
             CREATE INDEX IF NOT EXISTS sp_asks_question ON sp_asks (question);
             CREATE INDEX IF NOT EXISTS sp_asks_channel ON sp_asks (channel_id);
             CREATE TRIGGER IF NOT EXISTS sp_asks_ws_check BEFORE INSERT ON sp_asks
             WHEN (SELECT workspace_id FROM sp_messages WHERE id = NEW.message_id) IS NOT NEW.workspace_id
               OR (SELECT conversation_id FROM sp_messages WHERE id = NEW.message_id) IS NOT NEW.conversation_id
               OR (SELECT conversation_id FROM sp_messages WHERE id = NEW.question) IS NOT NEW.conversation_id
             BEGIN SELECT RAISE(ABORT, 'sp_ws_mismatch'); END;
             CREATE TRIGGER IF NOT EXISTS sp_asks_edited AFTER UPDATE OF text ON messages WHEN NEW.text IS NOT OLD.text
             BEGIN UPDATE sp_messages SET body = NEW.text WHERE id = (SELECT message_id FROM sp_asks WHERE chat_id = NEW.id); END;
             CREATE TRIGGER IF NOT EXISTS sp_asks_deleted AFTER UPDATE OF deleted ON messages WHEN NEW.deleted = 1 AND OLD.deleted = 0
             BEGIN
                 UPDATE sp_asks SET gone = 1 WHERE chat_id = NEW.id;
                 DELETE FROM sp_files WHERE message_id = (SELECT message_id FROM sp_asks WHERE chat_id = NEW.id);
             END;
             CREATE TRIGGER IF NOT EXISTS sp_messages_fts_edit AFTER UPDATE OF body ON sp_messages WHEN NEW.kind IN ('in', 'out', 'note') AND NEW.body IS NOT OLD.body
             BEGIN
                 DELETE FROM sp_messages_fts WHERE rowid = OLD.id;
                 INSERT INTO sp_messages_fts (rowid, body, ws) VALUES (NEW.id, replace(replace(NEW.body, 'ı', 'i'), 'İ', 'i'), 'w' || NEW.workspace_id || 'w');
             END;",
        )?;
    }
    // 41 (5.2, karar 0064): guests. Their account is a `users` row of kind 'guest'; `guests`
    // says how they came in and what they may do. A link's key is not kept, only its hash.
    if version < 41 {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS guest_links (
                 id INTEGER PRIMARY KEY,
                 hash TEXT NOT NULL UNIQUE,
                 kind TEXT NOT NULL CHECK (kind IN ('invite', 'link')),
                 name TEXT NOT NULL DEFAULT '',
                 channel_id INTEGER REFERENCES channels(id) ON DELETE CASCADE,
                 table_id INTEGER,
                 mask INTEGER NOT NULL,
                 approve INTEGER NOT NULL DEFAULT 0,
                 created_by INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
                 created INTEGER NOT NULL,
                 expires INTEGER NOT NULL,
                 max_uses INTEGER NOT NULL,
                 uses INTEGER NOT NULL DEFAULT 0
             );
             CREATE INDEX IF NOT EXISTS guest_links_by ON guest_links (created_by);
             CREATE INDEX IF NOT EXISTS guest_links_channel ON guest_links (channel_id);
             CREATE TABLE IF NOT EXISTS guests (
                 user_id INTEGER PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
                 via TEXT NOT NULL CHECK (via IN ('invite', 'link', 'open')),
                 link_id INTEGER,
                 by_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
                 channel_id INTEGER,
                 table_id INTEGER,
                 mask INTEGER NOT NULL,
                 perms INTEGER NOT NULL,
                 since INTEGER NOT NULL,
                 state TEXT NOT NULL CHECK (state IN ('waiting', 'in', 'ended')),
                 created INTEGER NOT NULL,
                 expires INTEGER,
                 seen INTEGER NOT NULL,
                 ended INTEGER,
                 ip TEXT
             );
             CREATE INDEX IF NOT EXISTS guests_state ON guests (state);
             CREATE INDEX IF NOT EXISTS guests_link ON guests (link_id);
             CREATE INDEX IF NOT EXISTS guests_by ON guests (by_id);
             CREATE TABLE IF NOT EXISTS guest_bans (
                 ip TEXT PRIMARY KEY,
                 until INTEGER NOT NULL
             );",
        )?;
    }
    // A finished game with a guest at the table: it counts for no league (5.2).
    let has: bool = conn.query_row("SELECT COUNT(*) FROM pragma_table_info('game_results') WHERE name = 'guests'", [], |r| r.get::<_, i64>(0))? > 0;
    if !has {
        conn.execute_batch("ALTER TABLE game_results ADD COLUMN guests INTEGER NOT NULL DEFAULT 0;")?;
    }
    // 4.1: the account signing key's signature over the first-stage end-to-end key
    // (docs/SIFRELEME.md). Added whenever it is missing, without a schema number of its own.
    let has: bool = conn.query_row("SELECT COUNT(*) FROM pragma_table_info('users') WHERE name = 'e2ee_ksig'", [], |r| r.get::<_, i64>(0))? > 0;
    if !has {
        conn.execute_batch("ALTER TABLE users ADD COLUMN e2ee_ksig TEXT;")?;
    }
    // 4.1: the key a phone gives for authenticating its call pushes (PROTOCOL §36).
    let has: bool = conn.query_row("SELECT COUNT(*) FROM pragma_table_info('push_devices') WHERE name = 'call_key'", [], |r| r.get::<_, i64>(0))? > 0;
    if !has {
        conn.execute_batch("ALTER TABLE push_devices ADD COLUMN call_key TEXT;")?;
    }
    // 42 (5.3, karar 0065): VIPs of a channel.
    let has: bool = conn.query_row("SELECT COUNT(*) FROM pragma_table_info('members') WHERE name = 'vip'", [], |r| r.get::<_, i64>(0))? > 0;
    if !has {
        conn.execute_batch("ALTER TABLE members ADD COLUMN vip INTEGER NOT NULL DEFAULT 0;")?;
    }
    // The schema 32 inbox is filled after every block: the backfill reads messages with
    // today's code (`MSG_COLS`), which may need columns that later blocks add.
    if version < 32 {
        let tx = conn.unchecked_transaction()?;
        crate::api::inbox::backfill(&tx)?;
        tx.commit()?;
    }
    conn.execute_batch(&format!("PRAGMA user_version = {SCHEMA_VERSION}"))?;
    Ok(())
}

/// Text as the search index sees it: Turkish-aware lower case with ı/İ/I folded into i,
/// IRC formatting codes and other control characters turned into spaces. FTS5 then
/// removes the remaining diacritics, so "kayit" finds "Kayıt" and "sifre" finds "Şifre".
pub fn search_norm(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            'I' | 'İ' | 'ı' => out.push('i'),
            c if c.is_control() => out.push(' '),
            c => out.extend(c.to_lowercase()),
        }
    }
    out
}

/// FTS5 query for what a person typed: every word must appear, as a word prefix.
pub fn search_query(input: &str) -> Option<String> {
    let norm = search_norm(input);
    let words: Vec<String> = norm
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(12)
        .map(|w| format!("\"{w}\"*"))
        .collect();
    if words.is_empty() {
        None
    } else {
        Some(words.join(" "))
    }
}

// ------------------------------------------------------------------ users

#[derive(Debug, Clone)]
pub struct UserRow {
    pub id: i64,
    pub username: String,
    pub email: String,
    pub pass: String,
    pub verified: bool,
    pub display_name: String,
    pub about: String,
    pub avatar: Option<String>,
    pub role: String,
    /// "user", "bot", "webhook", "guest" (5.2, [`crate::guests`]) or "deleted".
    pub kind: String,
    /// Role ids (karar 0039); @herkes is implied and not listed.
    pub roles: Vec<i64>,
}

const USER_COLS: &str = "id, username, email, pass, verified, display_name, about, avatar, role, kind, (SELECT group_concat(role_id) FROM user_roles WHERE user_id = users.id)";

fn user_from_row(r: &rusqlite::Row) -> rusqlite::Result<UserRow> {
    Ok(UserRow {
        id: r.get(0)?,
        username: r.get(1)?,
        email: r.get(2)?,
        pass: r.get(3)?,
        verified: r.get::<_, i64>(4)? != 0,
        display_name: r.get(5)?,
        about: r.get(6)?,
        avatar: r.get(7)?,
        role: r.get(8)?,
        kind: r.get(9)?,
        roles: r
            .get::<_, Option<String>>(10)?
            .map(|s| s.split(',').filter_map(|x| x.parse().ok()).collect())
            .unwrap_or_default(),
    })
}

impl UserRow {
    pub fn to_proto(&self, public_url: &str) -> proto::User {
        proto::User {
            id: self.id,
            username: self.username.clone(),
            display_name: self.display_name.clone(),
            about: self.about.clone(),
            avatar: self.avatar.as_ref().map(|h| format!("{public_url}/media/a/{h}.png")),
            role: self.role.clone(),
            bot: !matches!(self.kind.as_str(), "user" | "guest"),
            guest: self.kind == "guest",
            roles: self.roles.clone(),
        }
    }
}

/// The account's language (a BCP 47 tag), if it chose one.
pub fn user_locale(c: &Connection, id: i64) -> rusqlite::Result<Option<String>> {
    Ok(c.query_row_cached("SELECT locale FROM users WHERE id = ?1", [id], |r| r.get::<_, Option<String>>(0)).optional()?.flatten())
}

pub fn set_user_locale(c: &Connection, id: i64, locale: Option<&str>) -> rusqlite::Result<()> {
    c.execute("UPDATE users SET locale = ?2 WHERE id = ?1", rusqlite::params![id, locale])?;
    Ok(())
}

/// The language to write to a user in when no connection is involved (e-mail, phone
/// notifications, private notes): the account's, else the server's default.
pub fn user_lang(c: &Connection, id: i64) -> crate::i18n::Lang {
    user_locale(c, id).ok().flatten().map(|l| crate::i18n::Lang::from_tag(&l)).unwrap_or(crate::i18n::DEFAULT)
}

pub fn user_by_id(c: &Connection, id: i64) -> rusqlite::Result<Option<UserRow>> {
    c.query_row_cached(&format!("SELECT {USER_COLS} FROM users WHERE id = ?1"), [id], user_from_row).optional()
}

pub fn user_by_name(c: &Connection, name: &str) -> rusqlite::Result<Option<UserRow>> {
    c.query_row_cached(&format!("SELECT {USER_COLS} FROM users WHERE uname = ?1"), [name.to_lowercase()], user_from_row)
        .optional()
}

pub fn user_by_email(c: &Connection, email: &str) -> rusqlite::Result<Option<UserRow>> {
    c.query_row_cached(
        &format!("SELECT {USER_COLS} FROM users WHERE email_l = ?1"),
        [email.trim().to_lowercase()],
        user_from_row,
    )
    .optional()
}

pub fn has_verified_owner(c: &Connection) -> rusqlite::Result<bool> {
    c.query_row_cached("SELECT EXISTS(SELECT 1 FROM users WHERE role = 'owner' AND verified = 1)", [], |r| r.get(0))
}

pub fn user_count(c: &Connection) -> rusqlite::Result<i64> {
    c.query_row_cached("SELECT COUNT(*) FROM users", [], |r| r.get(0))
}

pub fn insert_user(
    c: &Connection,
    username: &str,
    email: &str,
    pass_hash: &str,
    role: &str,
    invited_by: Option<i64>,
    now: i64,
) -> rusqlite::Result<i64> {
    c.execute(
        "INSERT INTO users (username, uname, email, email_l, pass, role, created, invited_by, inbox_read)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, (SELECT COALESCE(MAX(id), 0) FROM messages))",
        params![username, username.to_lowercase(), email.trim(), email.trim().to_lowercase(), pass_hash, role, now, invited_by],
    )?;
    Ok(c.last_insert_rowid())
}

/// Creates a bot or webhook account: verified, no usable password, no real e-mail.
pub fn insert_bot(c: &Connection, username: &str, display_name: &str, kind: &str, now: i64) -> rusqlite::Result<i64> {
    let id = insert_user(c, username, &format!("{}@{kind}.invalid", username.to_lowercase()), "!", "member", None, now)?;
    c.execute("UPDATE users SET verified = 1, kind = ?2, display_name = ?3 WHERE id = ?1", params![id, kind, display_name])?;
    Ok(id)
}

/// A bot's or webhook's new names; its address follows, so that the old name is free again.
pub fn rename_bot(c: &Connection, id: i64, kind: &str, username: &str, display_name: &str) -> rusqlite::Result<()> {
    let (lower, email) = (username.to_lowercase(), format!("{}@{kind}.invalid", username.to_lowercase()));
    c.execute("UPDATE users SET username = ?2, uname = ?3, email = ?4, email_l = ?4, display_name = ?5 WHERE id = ?1", params![id, username, lower, email, display_name])?;
    Ok(())
}

/// (id, username, display_name, created) of bots or webhooks.
pub fn bots(c: &Connection, kind: &str) -> rusqlite::Result<Vec<(i64, String, String, i64)>> {
    let mut st = c.prepare_cached("SELECT id, username, display_name, created FROM users WHERE kind = ?1 ORDER BY created")?;
    let rows = st.query_map([kind], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
    rows.collect()
}

pub fn insert_webhook(c: &Connection, user: i64, channel: i64, token_hash: &str, by: i64, now: i64) -> rusqlite::Result<i64> {
    c.execute(
        "INSERT INTO webhooks (user_id, channel_id, token_hash, created_by, created) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![user, channel, token_hash, by, now],
    )?;
    Ok(c.last_insert_rowid())
}

/// (webhook id, user id, username, display_name, channel name, created).
pub type WebhookRow = (i64, i64, String, String, String, i64);

pub fn webhooks(c: &Connection) -> rusqlite::Result<Vec<WebhookRow>> {
    let mut st = c.prepare_cached(
        "SELECT w.id, u.id, u.username, u.display_name, ch.name, w.created
         FROM webhooks w JOIN users u ON u.id = w.user_id JOIN channels ch ON ch.id = w.channel_id ORDER BY w.created",
    )?;
    let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?;
    rows.collect()
}

/// (user id, channel id) of a webhook if the token matches.
pub fn webhook_auth(c: &Connection, id: i64, token_hash: &str) -> rusqlite::Result<Option<(i64, i64)>> {
    c.query_row_cached("SELECT user_id, channel_id FROM webhooks WHERE id = ?1 AND token_hash = ?2", params![id, token_hash], |r| {
        Ok((r.get(0)?, r.get(1)?))
    })
    .optional()
}

pub fn set_webhook_token(c: &Connection, id: i64, token_hash: &str) -> rusqlite::Result<bool> {
    Ok(c.execute("UPDATE webhooks SET token_hash = ?2 WHERE id = ?1", params![id, token_hash])? == 1)
}

pub fn webhook_user(c: &Connection, id: i64) -> rusqlite::Result<Option<i64>> {
    c.query_row_cached("SELECT user_id FROM webhooks WHERE id = ?1", [id], |r| r.get(0)).optional()
}

// ------------------------------------------------------------------ codes

/// Stores a fresh code (replacing an older one for the same purpose).
pub fn set_code(c: &Connection, user: i64, purpose: &str, code: &str, expires: i64, now: i64) -> rusqlite::Result<()> {
    c.execute(
        "INSERT INTO codes (user_id, purpose, code, expires, attempts, created) VALUES (?1, ?2, ?3, ?4, 0, ?5)
         ON CONFLICT(user_id, purpose) DO UPDATE SET code = excluded.code, expires = excluded.expires, attempts = 0, created = excluded.created",
        params![user, purpose, code, expires, now],
    )?;
    Ok(())
}

pub enum CodeCheck {
    Ok,
    Wrong,
    Expired,
}

/// Checks and, if right, consumes a code. Five wrong attempts burn it.
pub fn check_code(c: &Connection, user: i64, purpose: &str, code: &str, now: i64) -> rusqlite::Result<CodeCheck> {
    let row: Option<(String, i64, i64)> = c
        .query_row_cached(
            "SELECT code, expires, attempts FROM codes WHERE user_id = ?1 AND purpose = ?2",
            params![user, purpose],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((stored, expires, attempts)) = row else { return Ok(CodeCheck::Expired) };
    if expires < now || attempts >= 5 {
        return Ok(CodeCheck::Expired);
    }
    if stored != code.trim() {
        c.execute("UPDATE codes SET attempts = attempts + 1 WHERE user_id = ?1 AND purpose = ?2", params![user, purpose])?;
        return Ok(CodeCheck::Wrong);
    }
    c.execute("DELETE FROM codes WHERE user_id = ?1 AND purpose = ?2", params![user, purpose])?;
    Ok(CodeCheck::Ok)
}

/// Is `code` still the one waiting for `user` (not used, replaced, burnt or expired)? A mail
/// that is tried again later is dropped when it is not.
pub fn code_pending(c: &Connection, user: i64, purpose: &str, code: &str, now: i64) -> rusqlite::Result<bool> {
    let row: Option<(String, i64, i64)> = c
        .query_row_cached(
            "SELECT code, expires, attempts FROM codes WHERE user_id = ?1 AND purpose = ?2",
            params![user, purpose],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    Ok(row.is_some_and(|(stored, expires, attempts)| stored == code && expires >= now && attempts < 5))
}

pub fn code_created(c: &Connection, user: i64, purpose: &str) -> rusqlite::Result<Option<i64>> {
    c.query_row_cached("SELECT created FROM codes WHERE user_id = ?1 AND purpose = ?2", params![user, purpose], |r| r.get(0))
        .optional()
}

// ------------------------------------------------------------------ sessions

pub fn insert_session(c: &Connection, user: i64, token_hash: &str, device: &str, now: i64) -> rusqlite::Result<i64> {
    c.execute(
        "INSERT INTO sessions (user_id, token_hash, device, created, last_seen) VALUES (?1, ?2, ?3, ?4, ?4)",
        params![user, token_hash, device, now],
    )?;
    Ok(c.last_insert_rowid())
}

/// Returns (session id, user id) and refreshes `last_seen`.
pub fn session_by_token(c: &Connection, token_hash: &str, now: i64) -> rusqlite::Result<Option<(i64, i64)>> {
    let row: Option<(i64, i64)> = c
        .query_row_cached("SELECT id, user_id FROM sessions WHERE token_hash = ?1", [token_hash], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?;
    if let Some((id, _)) = row {
        c.execute("UPDATE sessions SET last_seen = ?1 WHERE id = ?2", params![now, id])?;
    }
    Ok(row)
}

// ------------------------------------------------------------------ invites

pub fn insert_invite(c: &Connection, code: &str, by: Option<i64>, uses: i64, expires: i64, now: i64) -> rusqlite::Result<()> {
    c.execute(
        "INSERT INTO invites (code, created_by, uses_left, expires, created) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![code, by, uses, expires, now],
    )?;
    Ok(())
}

/// Uses one invite. Returns the creator (or None for CLI-made invites) when valid.
pub fn use_invite(c: &Connection, code: &str, now: i64) -> rusqlite::Result<Option<Option<i64>>> {
    let row: Option<(Option<i64>, i64, i64)> = c
        .query_row_cached(
            "SELECT created_by, uses_left, expires FROM invites WHERE code = ?1",
            [code.trim().to_uppercase()],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    match row {
        Some((by, uses, expires)) if uses > 0 && expires > now => {
            c.execute("UPDATE invites SET uses_left = uses_left - 1 WHERE code = ?1", [code.trim().to_uppercase()])?;
            Ok(Some(by))
        }
        _ => Ok(None),
    }
}

// ------------------------------------------------------------------ channels

#[derive(Debug, Clone)]
pub struct ChannelRow {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub topic: String,
    pub created: i64,
    pub category: Option<i64>,
    pub position: i64,
    pub slowmode: i64,
    /// Forum channels: the tags posts may carry.
    pub tags: Vec<String>,
    pub private: bool,
    /// Telsiz channels: their own clip lifetime in seconds, if set (karar 0051 §B).
    pub ptt_ttl: Option<i64>,
    /// End-to-end encryption (4.2): the channel's encryption id, epoch, since, by.
    pub e2ee: Option<proto::ChannelE2ee>,
}

/// The last column says whether @herkes is denied `VIEW` (a private channel), the same
/// rule as `perms::is_private`.
const CH_COLS: &str = "ch.id, ch.name, ch.kind, ch.topic, ch.created, ch.category, ch.position, ch.slowmode, ch.tags,
    ((((COALESCE((SELECT perms FROM roles WHERE id = 1), 0)
        & ~COALESCE((SELECT deny FROM overrides WHERE scope = 'category' AND scope_id = ch.category AND kind = 'role' AND target = 1), 0))
        | COALESCE((SELECT allow FROM overrides WHERE scope = 'category' AND scope_id = ch.category AND kind = 'role' AND target = 1), 0))
        & ~COALESCE((SELECT deny FROM overrides WHERE scope = 'channel' AND scope_id = ch.id AND kind = 'role' AND target = 1), 0))
        | COALESCE((SELECT allow FROM overrides WHERE scope = 'channel' AND scope_id = ch.id AND kind = 'role' AND target = 1), 0)) & 1 = 0,
    (SELECT ttl FROM ptt_channels WHERE channel_id = ch.id), ch.e2ee_id, ch.e2ee_epoch, ch.e2ee_since, ch.e2ee_by";

fn channel_from_row(r: &rusqlite::Row) -> rusqlite::Result<ChannelRow> {
    Ok(ChannelRow {
        id: r.get(0)?,
        name: r.get(1)?,
        kind: r.get(2)?,
        topic: r.get(3)?,
        created: r.get(4)?,
        category: r.get(5)?,
        position: r.get(6)?,
        slowmode: r.get(7)?,
        tags: serde_json::from_str(&r.get::<_, String>(8)?).unwrap_or_default(),
        private: r.get(9)?,
        ptt_ttl: r.get(10)?,
        e2ee: match r.get::<_, Option<String>>(11)? {
            Some(id) => Some(proto::ChannelE2ee { id, epoch: r.get(12)?, since: r.get::<_, Option<i64>>(13)?.unwrap_or(0), by: r.get(14)? }),
            None => None,
        },
    })
}

pub fn channel_by_name(c: &Connection, name: &str) -> rusqlite::Result<Option<ChannelRow>> {
    c.query_row_cached(
        &format!("SELECT {CH_COLS} FROM channels ch WHERE lname = ?1"),
        [name.to_lowercase()],
        channel_from_row,
    )
    .optional()
}

pub fn channel_by_id(c: &Connection, id: i64) -> rusqlite::Result<Option<ChannelRow>> {
    c.query_row_cached(&format!("SELECT {CH_COLS} FROM channels ch WHERE id = ?1"), [id], channel_from_row).optional()
}

pub fn insert_channel(c: &Connection, name: &str, kind: &str, now: i64) -> rusqlite::Result<i64> {
    c.execute(
        "INSERT INTO channels (name, lname, kind, created, position) VALUES (?1, ?2, ?3, ?4, (SELECT COALESCE(MAX(position), -1) + 1 FROM channels))",
        params![name, name.to_lowercase(), kind, now],
    )?;
    Ok(c.last_insert_rowid())
}

pub fn all_channels(c: &Connection) -> rusqlite::Result<Vec<(ChannelRow, u32)>> {
    let mut st = c.prepare_cached(&format!(
        "SELECT {CH_COLS}, (SELECT COUNT(*) FROM members m WHERE m.channel_id = ch.id) FROM channels ch ORDER BY ch.position, ch.lname"
    ))?;
    let rows = st.query_map([], |r| Ok((channel_from_row(r)?, r.get::<_, i64>(15)? as u32)))?;
    rows.collect()
}

pub fn member_count(c: &Connection, channel: i64) -> rusqlite::Result<u32> {
    c.query_row_cached("SELECT COUNT(*) FROM members WHERE channel_id = ?1", [channel], |r| r.get::<_, i64>(0)).map(|n| n as u32)
}

impl ChannelRow {
    pub fn to_proto(&self, members: u32) -> proto::Channel {
        proto::Channel {
            id: self.id,
            name: self.name.clone(),
            kind: self.kind.clone(),
            topic: self.topic.clone(),
            created: self.created,
            members_count: members,
            category: self.category,
            position: self.position,
            slowmode: self.slowmode,
            private: self.private,
            tags: self.tags.clone(),
            ptt_ttl: (self.kind == "ptt").then(|| self.ptt_ttl.unwrap_or(crate::api::ptt::DEFAULT_TTL)),
            e2ee: self.e2ee.clone(),
        }
    }
}

/// (role, muted_until) of a member, None if not a member.
pub fn membership(c: &Connection, channel: i64, user: i64) -> rusqlite::Result<Option<(String, Option<i64>)>> {
    c.query_row_cached(
        "SELECT role, muted_until FROM members WHERE channel_id = ?1 AND user_id = ?2",
        params![channel, user],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
}

pub fn add_member(c: &Connection, channel: i64, user: i64, role: &str, now: i64) -> rusqlite::Result<()> {
    let added = c
        .prepare_cached("INSERT OR IGNORE INTO members (channel_id, user_id, role, joined) VALUES (?1, ?2, ?3, ?4)")?
        .execute(params![channel, user, role, now])?;
    if added > 0 {
        // A mute that was running when they left comes back (leaving does not lift it).
        let kept: Option<i64> = c
            .prepare_cached("DELETE FROM channel_mutes WHERE channel_id = ?1 AND user_id = ?2 RETURNING until")?
            .query_row(params![channel, user], |r| r.get(0))
            .optional()?;
        if let Some(until) = kept.filter(|t| *t > crate::util::now_ms()) {
            c.prepare_cached("UPDATE members SET muted_until = ?3 WHERE channel_id = ?1 AND user_id = ?2")?.execute(params![channel, user, until])?;
        }
    }
    Ok(())
}

pub fn remove_member(c: &Connection, channel: i64, user: i64) -> rusqlite::Result<bool> {
    // A running mute outlives the membership: kept here until they join again.
    c.prepare_cached(
        "INSERT OR REPLACE INTO channel_mutes (channel_id, user_id, until)
         SELECT channel_id, user_id, muted_until FROM members WHERE channel_id = ?1 AND user_id = ?2 AND muted_until > ?3",
    )?
    .execute(params![channel, user, crate::util::now_ms()])?;
    Ok(c.prepare_cached("DELETE FROM members WHERE channel_id = ?1 AND user_id = ?2")?.execute(params![channel, user])? > 0)
}

pub fn set_member_role(c: &Connection, channel: i64, user: i64, role: &str) -> rusqlite::Result<()> {
    c.execute("UPDATE members SET role = ?3 WHERE channel_id = ?1 AND user_id = ?2", params![channel, user, role])?;
    Ok(())
}

pub fn set_member_mute(c: &Connection, channel: i64, user: i64, until: Option<i64>) -> rusqlite::Result<()> {
    c.execute("UPDATE members SET muted_until = ?3 WHERE channel_id = ?1 AND user_id = ?2", params![channel, user, until])?;
    c.execute("DELETE FROM channel_mutes WHERE channel_id = ?1 AND user_id = ?2", params![channel, user])?;
    Ok(())
}

pub fn set_vip(c: &Connection, channel: i64, user: i64, on: bool) -> rusqlite::Result<()> {
    c.execute("UPDATE members SET vip = ?3 WHERE channel_id = ?1 AND user_id = ?2", params![channel, user, on])?;
    Ok(())
}

pub fn is_vip(c: &Connection, channel: i64, user: i64) -> rusqlite::Result<bool> {
    Ok(c.prepare_cached("SELECT vip FROM members WHERE channel_id = ?1 AND user_id = ?2")?.query_row(params![channel, user], |r| r.get(0)).optional()?.unwrap_or(false))
}

/// Members as (user id, username, role, muted_until, vip), highest role first.
pub fn members(c: &Connection, channel: i64) -> rusqlite::Result<Vec<MemberRow>> {
    let mut st = c.prepare_cached(
        "SELECT u.id, u.username, m.role, m.muted_until, m.vip FROM members m JOIN users u ON u.id = m.user_id
         WHERE m.channel_id = ?1 ORDER BY u.uname",
    )?;
    let rows = st.query_map([channel], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<i64>>(3)?, r.get::<_, i64>(4)? != 0))
    })?;
    let mut v: Vec<_> = rows.collect::<rusqlite::Result<_>>()?;
    // Each name is lowercased once, not twice per comparison (2 000 members: ~40 000 copies).
    v.sort_by_cached_key(|m| (std::cmp::Reverse(proto::role_rank(&m.2)), m.1.to_lowercase()));
    Ok(v)
}

pub fn member_ids(c: &Connection, channel: i64) -> rusqlite::Result<Vec<i64>> {
    let mut st = c.prepare_cached("SELECT user_id FROM members WHERE channel_id = ?1")?;
    let rows = st.query_map([channel], |r| r.get(0))?;
    rows.collect()
}

/// When `user` last wrote in the channel's main timeline (for slow mode).
pub fn last_message_time(c: &Connection, channel: i64, user: i64) -> rusqlite::Result<Option<i64>> {
    c.query_row_cached("SELECT MAX(ts) FROM messages WHERE channel_id = ?1 AND from_id = ?2 AND thread IS NULL", params![channel, user], |r| r.get(0))
}

#[derive(Debug, Clone, serde::Serialize, PartialEq)]
pub struct Category {
    pub id: i64,
    pub name: String,
    pub position: i64,
}

pub fn categories(c: &Connection) -> rusqlite::Result<Vec<Category>> {
    let mut st = c.prepare_cached("SELECT id, name, position FROM categories ORDER BY position, id")?;
    let rows = st.query_map([], |r| Ok(Category { id: r.get(0)?, name: r.get(1)?, position: r.get(2)? }))?;
    rows.collect()
}

pub fn channels_of_user(c: &Connection, user: i64) -> rusqlite::Result<Vec<ChannelRow>> {
    let mut st = c.prepare_cached(&format!(
        "SELECT {CH_COLS} FROM channels ch JOIN members m ON m.channel_id = ch.id WHERE m.user_id = ?1 ORDER BY ch.position, ch.lname"
    ))?;
    let rows = st.query_map([user], channel_from_row)?;
    rows.collect()
}

pub fn set_topic(c: &Connection, channel: i64, topic: &str) -> rusqlite::Result<()> {
    c.execute("UPDATE channels SET topic = ?2 WHERE id = ?1", params![channel, topic])?;
    Ok(())
}

pub fn is_banned(c: &Connection, channel: i64, user: i64) -> rusqlite::Result<bool> {
    c.query_row_cached("SELECT 1 FROM bans WHERE channel_id = ?1 AND user_id = ?2 AND (until IS NULL OR until > ?3)", params![channel, user, crate::util::now_ms()], |_| Ok(()))
        .optional()
        .map(|r| r.is_some())
}

pub fn add_ban(c: &Connection, channel: i64, user: i64, by: i64, reason: &str, now: i64) -> rusqlite::Result<()> {
    c.execute(
        "INSERT OR REPLACE INTO bans (channel_id, user_id, by_user, reason, ts) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![channel, user, by, reason, now],
    )?;
    Ok(())
}

pub fn remove_ban(c: &Connection, channel: i64, user: i64) -> rusqlite::Result<bool> {
    Ok(c.execute("DELETE FROM bans WHERE channel_id = ?1 AND user_id = ?2", params![channel, user])? > 0)
}

/// (username, by username, reason, ts)
pub fn bans(c: &Connection, channel: i64) -> rusqlite::Result<Vec<(String, String, String, i64)>> {
    let mut st = c.prepare_cached(
        "SELECT u.username, COALESCE(b2.username, ''), b.reason, b.ts FROM bans b JOIN users u ON u.id = b.user_id
         LEFT JOIN users b2 ON b2.id = b.by_user WHERE b.channel_id = ?1 ORDER BY b.ts",
    )?;
    let rows = st.query_map([channel], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
    rows.collect()
}

// ------------------------------------------------------------------ blocks and call policy (karar 0042)

/// Whether `user` has blocked `other`.
pub fn has_blocked(c: &Connection, user: i64, other: i64) -> rusqlite::Result<bool> {
    c.query_row_cached("SELECT 1 FROM blocks WHERE user_id = ?1 AND blocked_id = ?2", params![user, other], |_| Ok(())).optional().map(|x| x.is_some())
}

/// Everyone who has blocked `user`.
pub fn blocked_by(c: &Connection, user: i64) -> rusqlite::Result<Vec<i64>> {
    let mut st = c.prepare_cached("SELECT user_id FROM blocks WHERE blocked_id = ?1")?;
    let rows = st.query_map([user], |r| r.get(0))?;
    rows.collect()
}

pub fn set_block(c: &Connection, user: i64, other: i64, on: bool, now: i64) -> rusqlite::Result<()> {
    if on {
        c.execute("INSERT OR IGNORE INTO blocks (user_id, blocked_id, ts) VALUES (?1, ?2, ?3)", params![user, other, now])?;
    } else {
        c.execute("DELETE FROM blocks WHERE user_id = ?1 AND blocked_id = ?2", params![user, other])?;
    }
    Ok(())
}

/// Usernames `user` has blocked.
pub fn blocked_names(c: &Connection, user: i64) -> rusqlite::Result<Vec<String>> {
    let mut st = c.prepare_cached("SELECT u.username FROM blocks b JOIN users u ON u.id = b.blocked_id WHERE b.user_id = ?1 ORDER BY b.ts")?;
    let rows = st.query_map([user], |r| r.get(0))?;
    rows.collect()
}

/// "everyone" | "contacts" | "nobody"
pub fn call_policy(c: &Connection, user: i64) -> rusqlite::Result<String> {
    c.query_row_cached("SELECT call_policy FROM users WHERE id = ?1", [user], |r| r.get(0))
}

pub fn set_call_policy(c: &Connection, user: i64, policy: &str) -> rusqlite::Result<()> {
    c.execute("UPDATE users SET call_policy = ?1 WHERE id = ?2", params![policy, user])?;
    Ok(())
}

/// Whether `user` has ever written to `other` in their private conversation (call
/// records do not count): the "people I talked with" of the call policy.
pub fn has_written_to(c: &Connection, user: i64, other: i64) -> rusqlite::Result<bool> {
    let Some(dm) = dm_id(c, user, other, false)? else { return Ok(false) };
    c.query_row_cached(
        "SELECT 1 FROM messages WHERE dm_id = ?1 AND from_id = ?2 AND deleted = 0 AND text NOT LIKE '📞%' LIMIT 1",
        params![dm, user],
        |_| Ok(()),
    )
    .optional()
    .map(|x| x.is_some())
}

// ------------------------------------------------------------------ private conversations

pub fn dm_id(c: &Connection, x: i64, y: i64, create: bool) -> rusqlite::Result<Option<i64>> {
    let (a, b) = if x < y { (x, y) } else { (y, x) };
    let found: Option<i64> =
        c.query_row_cached("SELECT id FROM dms WHERE a = ?1 AND b = ?2", params![a, b], |r| r.get(0)).optional()?;
    if found.is_some() || !create {
        return Ok(found);
    }
    // A guest has no private conversations (karar 0064).
    if crate::guests::is_guest(c, a)? || crate::guests::is_guest(c, b)? {
        return Ok(None);
    }
    c.execute("INSERT INTO dms (a, b) VALUES (?1, ?2)", params![a, b])?;
    Ok(Some(c.last_insert_rowid()))
}

/// (dm id, other user id)
pub fn dms_of_user(c: &Connection, user: i64) -> rusqlite::Result<Vec<(i64, i64)>> {
    let mut st = c.prepare_cached("SELECT id, CASE WHEN a = ?1 THEN b ELSE a END FROM dms WHERE a = ?1 OR b = ?1")?;
    let rows = st.query_map([user], |r| Ok((r.get(0)?, r.get(1)?)))?;
    rows.collect()
}

pub fn dm_members(c: &Connection, dm: i64) -> rusqlite::Result<(i64, i64)> {
    c.query_row_cached("SELECT a, b FROM dms WHERE id = ?1", [dm], |r| Ok((r.get(0)?, r.get(1)?)))
}

// ------------------------------------------------------------------ messages

/// Where a message lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conv {
    Channel(i64),
    Dm(i64),
}

impl Conv {
    pub fn key(&self) -> String {
        match self {
            Conv::Channel(id) => format!("c:{id}"),
            Conv::Dm(id) => format!("d:{id}"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct MessageRow {
    pub id: i64,
    pub conv: Conv,
    pub from_id: i64,
    pub from: String,
    pub text: String,
    pub ts: i64,
    pub edited: Option<i64>,
    pub deleted: bool,
    pub reply_to: Option<i64>,
    pub thread: Option<i64>,
    pub pinned: bool,
    /// Voice message, poll, forward or forum post details (karar 0039).
    pub extra: Option<serde_json::Value>,
}

pub(crate) const MSG_COLS: &str =
    "m.id, m.channel_id, m.dm_id, m.from_id, u.username, m.text, m.ts, m.edited, m.deleted, m.reply_to, m.thread, m.pinned_at, m.extra";

pub(crate) fn message_from_row(r: &rusqlite::Row) -> rusqlite::Result<MessageRow> {
    let ch: Option<i64> = r.get(1)?;
    let dm: Option<i64> = r.get(2)?;
    Ok(MessageRow {
        id: r.get(0)?,
        conv: match (ch, dm) {
            (Some(c), _) => Conv::Channel(c),
            (_, Some(d)) => Conv::Dm(d),
            _ => Conv::Channel(0),
        },
        from_id: r.get(3)?,
        from: r.get(4)?,
        text: r.get(5)?,
        ts: r.get(6)?,
        edited: r.get(7)?,
        deleted: r.get::<_, i64>(8)? != 0,
        reply_to: r.get(9)?,
        thread: r.get(10)?,
        pinned: r.get::<_, Option<i64>>(11)?.is_some(),
        extra: r.get::<_, Option<String>>(12)?.and_then(|x| serde_json::from_str(&x).ok()),
    })
}

pub fn insert_message(c: &Connection, conv: Conv, from: i64, text: &str, reply_to: Option<i64>, now: i64) -> rusqlite::Result<i64> {
    insert_message_in(c, conv, from, text, reply_to, None, now)
}

/// Like `insert_message`, optionally as a reply inside the thread of message `thread`.
pub fn insert_message_in(
    c: &Connection,
    conv: Conv,
    from: i64,
    text: &str,
    reply_to: Option<i64>,
    thread: Option<i64>,
    now: i64,
) -> rusqlite::Result<i64> {
    insert_message_extra(c, conv, from, text, reply_to, thread, None, now)
}

#[allow(clippy::too_many_arguments)]
pub fn insert_message_extra(
    c: &Connection,
    conv: Conv,
    from: i64,
    text: &str,
    reply_to: Option<i64>,
    thread: Option<i64>,
    extra: Option<&serde_json::Value>,
    now: i64,
) -> rusqlite::Result<i64> {
    let (ch, dm) = match conv {
        Conv::Channel(id) => (Some(id), None),
        Conv::Dm(id) => (None, Some(id)),
    };
    // A text the server wrote (crate::i18n): stored rendered in the default language for
    // search and export, with its key in `extra.i18n` so each reader sees their language.
    let marked = crate::i18n::is_marked(text).then(|| {
        let mut x = extra.cloned().unwrap_or_else(|| serde_json::json!({}));
        if let Some(o) = x.as_object_mut() {
            o.insert("i18n".into(), crate::i18n::extra_of(text));
        }
        (crate::i18n::render_text(text, crate::i18n::DEFAULT).into_owned(), x)
    });
    let (text, extra) = match &marked {
        Some((t, x)) => (t.as_str(), Some(x)),
        None => (text, extra),
    };
    c.execute(
        "INSERT INTO messages (channel_id, dm_id, from_id, text, ts, reply_to, thread, extra) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![ch, dm, from, text, now, reply_to, thread, extra.map(|x| x.to_string())],
    )?;
    let id = c.last_insert_rowid();
    c.execute("INSERT INTO msg_fts (rowid, body) VALUES (?1, ?2)", params![id, search_norm(text)])?;
    Ok(id)
}

/// When a disappearing message is deleted (karar 0048 §G), if it is one.
pub fn message_expires(c: &Connection, id: i64) -> rusqlite::Result<Option<i64>> {
    Ok(c.query_row_cached("SELECT expires FROM messages WHERE id = ?1", [id], |r| r.get(0)).optional()?.flatten())
}

pub fn message_by_id(c: &Connection, id: i64) -> rusqlite::Result<Option<MessageRow>> {
    c.query_row_cached(
        &format!("SELECT {MSG_COLS} FROM messages m JOIN users u ON u.id = m.from_id WHERE m.id = ?1"),
        [id],
        message_from_row,
    )
    .optional()
}

/// (column, id, index) of a conversation. Hot queries name the index: with table
/// statistics (ANALYZE, `PRAGMA optimize`) SQLite may otherwise walk the whole table by
/// id for a quiet channel (docs/PERFORMANS.md).
fn conv_index(conv: Conv) -> (&'static str, i64, &'static str) {
    match conv {
        Conv::Channel(id) => ("channel_id", id, "messages_channel"),
        Conv::Dm(id) => ("dm_id", id, "messages_dm"),
    }
}

/// Newest `limit` messages before `before` (exclusive), returned oldest first.
///
/// `hide_enc_before` (ms, 0 for none): channel-encrypted messages older than this are left
/// out (an encrypted channel's member cannot read what was sent before they joined).
pub fn history(c: &Connection, conv: Conv, before: Option<i64>, limit: u32, hide_enc_before: i64) -> rusqlite::Result<Vec<MessageRow>> {
    let (col, id, index) = conv_index(conv);
    let mut st = c.prepare_cached(&format!(
        "SELECT {MSG_COLS} FROM messages m INDEXED BY {index} JOIN users u ON u.id = m.from_id
         WHERE m.{col} = ?1 AND m.thread IS NULL AND m.id < ?2 AND NOT {HIDDEN_ENC} ORDER BY m.id DESC LIMIT ?3"
    ))?;
    let rows = st.query_map(params![id, before.unwrap_or(i64::MAX), limit, hide_enc_before], message_from_row)?;
    let mut v: Vec<_> = rows.collect::<rusqlite::Result<_>>()?;
    v.reverse();
    Ok(v)
}

/// A channel-encrypted message sent before `?4` (see [`history`]).
const HIDDEN_ENC: &str = "(m.ts < ?4 AND m.extra IS NOT NULL AND json_extract(m.extra, '$.e2ee_ch') IS NOT NULL)";

/// Whether a message's `extra` holds end-to-end encrypted content: a private message
/// (`e2ee`) or a channel message (`e2ee_ch`, 4.2). The server cannot read either.
pub fn is_encrypted(extra: Option<&serde_json::Value>) -> bool {
    extra.is_some_and(|x| x.get("e2ee").is_some() || x.get("e2ee_ch").is_some())
}

/// Replies in the thread of `root`, oldest first (the newest `limit` before `before`).
pub fn thread_history(c: &Connection, root: i64, before: Option<i64>, limit: u32, hide_enc_before: i64) -> rusqlite::Result<Vec<MessageRow>> {
    let mut st = c.prepare_cached(&format!(
        "SELECT {MSG_COLS} FROM messages m INDEXED BY messages_thread JOIN users u ON u.id = m.from_id
         WHERE m.thread = ?1 AND m.id < ?2 AND NOT {HIDDEN_ENC} ORDER BY m.id DESC LIMIT ?3"
    ))?;
    let rows = st.query_map(params![root, before.unwrap_or(i64::MAX), limit, hide_enc_before], message_from_row)?;
    let mut v: Vec<_> = rows.collect::<rusqlite::Result<_>>()?;
    v.reverse();
    Ok(v)
}

/// (number of replies, time of the latest) in the thread of `root`.
pub fn thread_stats(c: &Connection, root: i64) -> rusqlite::Result<(u32, Option<i64>)> {
    c.query_row_cached("SELECT COUNT(*), MAX(ts) FROM messages INDEXED BY messages_thread WHERE thread = ?1 AND deleted = 0", [root], |r| {
        Ok((r.get::<_, i64>(0)? as u32, r.get(1)?))
    })
}

// ------------------------------------------------------------------ pins

pub fn set_pinned(c: &Connection, id: i64, by: Option<i64>, now: i64) -> rusqlite::Result<()> {
    match by {
        Some(u) => c.execute("UPDATE messages SET pinned_by = ?2, pinned_at = ?3 WHERE id = ?1", params![id, u, now])?,
        None => c.execute("UPDATE messages SET pinned_by = NULL, pinned_at = NULL WHERE id = ?1", [id])?,
    };
    Ok(())
}

/// Pinned messages of a conversation, most recently pinned first.
pub fn pins(c: &Connection, conv: Conv) -> rusqlite::Result<Vec<MessageRow>> {
    let (col, id) = match conv {
        Conv::Channel(id) => ("channel_id", id),
        Conv::Dm(id) => ("dm_id", id),
    };
    let mut st = c.prepare_cached(&format!(
        "SELECT {MSG_COLS} FROM messages m JOIN users u ON u.id = m.from_id
         WHERE m.{col} = ?1 AND m.pinned_at IS NOT NULL AND m.deleted = 0 ORDER BY m.pinned_at DESC LIMIT 100"
    ))?;
    let rows = st.query_map([id], message_from_row)?;
    rows.collect()
}

pub fn pin_count(c: &Connection, conv: Conv) -> rusqlite::Result<u32> {
    let (col, id) = match conv {
        Conv::Channel(id) => ("channel_id", id),
        Conv::Dm(id) => ("dm_id", id),
    };
    c.query_row_cached(&format!("SELECT COUNT(*) FROM messages WHERE {col} = ?1 AND pinned_at IS NOT NULL AND deleted = 0"), [id], |r| {
        Ok(r.get::<_, i64>(0)? as u32)
    })
}

// ------------------------------------------------------------------ emoji

/// (name, file) of every custom emoji, by name.
pub fn emoji_list(c: &Connection) -> rusqlite::Result<Vec<(String, String)>> {
    let mut st = c.prepare_cached("SELECT name, file FROM emoji ORDER BY name")?;
    let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    rows.collect()
}

pub fn insert_emoji(c: &Connection, name: &str, file: &str, by: i64, now: i64) -> rusqlite::Result<bool> {
    Ok(c.execute("INSERT OR IGNORE INTO emoji (name, file, created_by, created) VALUES (?1, ?2, ?3, ?4)", params![name, file, by, now])? == 1)
}

pub fn delete_emoji(c: &Connection, name: &str) -> rusqlite::Result<Option<String>> {
    let file: Option<String> = c.query_row_cached("SELECT file FROM emoji WHERE name = ?1", [name], |r| r.get(0)).optional()?;
    c.execute("DELETE FROM emoji WHERE name = ?1", [name])?;
    Ok(file)
}

pub fn emoji_file_used(c: &Connection, file: &str) -> rusqlite::Result<bool> {
    c.query_row_cached("SELECT EXISTS(SELECT 1 FROM emoji WHERE file = ?1)", [file], |r| r.get(0))
}

/// An encrypted message changed: new ciphertext, no searchable text.
pub fn edit_message_extra(c: &Connection, id: i64, extra: &serde_json::Value, now: i64) -> rusqlite::Result<()> {
    c.execute("UPDATE messages SET extra = ?2, edited = ?3 WHERE id = ?1", params![id, extra.to_string(), now])?;
    Ok(())
}

pub fn edit_message(c: &Connection, id: i64, text: &str, now: i64) -> rusqlite::Result<()> {
    c.execute("UPDATE messages SET text = ?2, edited = ?3 WHERE id = ?1", params![id, text, now])?;
    c.execute("DELETE FROM msg_fts WHERE rowid = ?1", [id])?;
    c.execute("INSERT INTO msg_fts (rowid, body) VALUES (?1, ?2)", params![id, search_norm(text)])?;
    Ok(())
}

/// Soft delete: the row stays (so replies keep pointing somewhere) but the content goes.
pub fn delete_message(c: &Connection, id: i64) -> rusqlite::Result<()> {
    c.execute("UPDATE messages SET text = '', deleted = 1 WHERE id = ?1", [id])?;
    c.execute("DELETE FROM msg_fts WHERE rowid = ?1", [id])?;
    c.execute("DELETE FROM reactions WHERE message_id = ?1", [id])?;
    c.execute("UPDATE attachments SET message_id = NULL WHERE message_id = ?1", [id])?;
    Ok(())
}

/// Messages `viewer` can see (channels they are in, their own private conversations)
/// that match `query`, newest first. Ordering and paging by the index's own rowid lets
/// FTS5 hand over matches newest first and stop at `limit` (no sort of every match).
pub fn search(
    c: &Connection,
    viewer: i64,
    query: &str,
    conv: Option<Conv>,
    from: Option<i64>,
    before: Option<i64>,
    limit: u32,
) -> rusqlite::Result<Vec<MessageRow>> {
    let Some(q) = search_query(query) else { return Ok(vec![]) };
    let (ch, dm) = match conv {
        Some(Conv::Channel(id)) => (Some(id), None),
        Some(Conv::Dm(id)) => (None, Some(id)),
        None => (None, None),
    };
    let mut st = c.prepare_cached(&format!(
        "SELECT {MSG_COLS} FROM msg_fts f
         JOIN messages m ON m.id = f.rowid
         JOIN users u ON u.id = m.from_id
         WHERE msg_fts MATCH ?1 AND m.deleted = 0 AND f.rowid < ?2
           AND (m.channel_id IN (SELECT channel_id FROM members WHERE user_id = ?3)
                OR m.dm_id IN (SELECT id FROM dms WHERE a = ?3 OR b = ?3))
           AND (?4 IS NULL OR m.channel_id = ?4)
           AND (?5 IS NULL OR m.dm_id = ?5)
           AND (?6 IS NULL OR m.from_id = ?6)
         ORDER BY f.rowid DESC LIMIT ?7"
    ))?;
    let rows = st.query_map(params![q, before.unwrap_or(i64::MAX), viewer, ch, dm, from, limit], message_from_row)?;
    rows.collect()
}

/// Whether the other side of private conversation `dm` wrote in (`after`, `upto`].
pub fn has_messages_from_other(c: &Connection, dm: i64, me: i64, after: i64, upto: i64) -> rusqlite::Result<bool> {
    c.prepare_cached("SELECT 1 FROM messages INDEXED BY messages_dm WHERE dm_id = ?1 AND id > ?2 AND id <= ?3 AND from_id != ?4 AND deleted = 0 LIMIT 1")?
        .exists(params![dm, after, upto, me])
}

pub fn last_message_id(c: &Connection, conv: Conv) -> rusqlite::Result<Option<i64>> {
    let (col, id, index) = conv_index(conv);
    // Newest first with LIMIT 1 (MAX() with the thread filter read every row of the channel).
    c.query_row_cached(&format!("SELECT id FROM messages INDEXED BY {index} WHERE {col} = ?1 AND thread IS NULL ORDER BY id DESC LIMIT 1"), [id], |r| r.get(0))
        .optional()
}

// ------------------------------------------------------------------ reactions

pub fn add_reaction(c: &Connection, msg: i64, user: i64, emoji: &str, now: i64) -> rusqlite::Result<()> {
    c.execute(
        "INSERT OR IGNORE INTO reactions (message_id, user_id, emoji, ts) VALUES (?1, ?2, ?3, ?4)",
        params![msg, user, emoji, now],
    )?;
    Ok(())
}

pub fn remove_reaction(c: &Connection, msg: i64, user: i64, emoji: &str) -> rusqlite::Result<()> {
    c.execute("DELETE FROM reactions WHERE message_id = ?1 AND user_id = ?2 AND emoji = ?3", params![msg, user, emoji])?;
    Ok(())
}

pub fn reactions(c: &Connection, msg: i64) -> rusqlite::Result<Vec<proto::Reaction>> {
    let mut st = c.prepare_cached(
        "SELECT r.emoji, u.username FROM reactions r JOIN users u ON u.id = r.user_id WHERE r.message_id = ?1 ORDER BY r.ts",
    )?;
    let rows = st.query_map([msg], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let mut out: Vec<proto::Reaction> = Vec::new();
    for row in rows {
        let (emoji, user) = row?;
        match out.iter_mut().find(|x| x.emoji == emoji) {
            Some(x) => x.users.push(user),
            None => out.push(proto::Reaction { emoji, users: vec![user] }),
        }
    }
    Ok(out)
}

// ------------------------------------------------------------------ attachments

#[allow(clippy::too_many_arguments)]
pub fn insert_attachment(
    c: &Connection,
    id: &str,
    uploader: i64,
    name: &str,
    size: u64,
    mime: &str,
    dims: Option<(u32, u32)>,
    path: &str,
    now: i64,
) -> rusqlite::Result<()> {
    c.execute(
        "INSERT INTO attachments (id, uploader, name, size, mime, width, height, path, created) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![id, uploader, name, size as i64, mime, dims.map(|d| d.0), dims.map(|d| d.1), path, now],
    )?;
    Ok(())
}

pub fn attachment_owner_unattached(c: &Connection, id: &str) -> rusqlite::Result<Option<(i64, bool)>> {
    c.query_row_cached("SELECT uploader, message_id IS NULL FROM attachments WHERE id = ?1", [id], |r| {
        Ok((r.get(0)?, r.get::<_, i64>(1)? != 0))
    })
    .optional()
}

pub fn attach(c: &Connection, id: &str, msg: i64) -> rusqlite::Result<()> {
    c.execute("UPDATE attachments SET message_id = ?2 WHERE id = ?1", params![id, msg])?;
    Ok(())
}

pub fn attachments_of(c: &Connection, msg: i64, public_url: &str) -> rusqlite::Result<Vec<proto::Attachment>> {
    let mut st =
        c.prepare_cached("SELECT id, name, size, mime, width, height FROM attachments WHERE message_id = ?1 ORDER BY created")?;
    let rows = st.query_map([msg], |r| {
        let id: String = r.get(0)?;
        let name: String = r.get(1)?;
        Ok(proto::Attachment {
            url: media_url(public_url, &id, &name),
            id,
            name,
            size: r.get::<_, i64>(2)? as u64,
            mime: r.get(3)?,
            width: r.get(4)?,
            height: r.get(5)?,
        })
    })?;
    rows.collect()
}

pub fn media_url(public_url: &str, id: &str, name: &str) -> String {
    let enc = percent_encoding::utf8_percent_encode(name, percent_encoding::NON_ALPHANUMERIC);
    format!("{public_url}/media/f/{id}/{enc}")
}

/// (path, mime, name) of an uploaded file.
pub fn attachment_file(c: &Connection, id: &str) -> rusqlite::Result<Option<(String, String, String)>> {
    c.query_row_cached("SELECT path, mime, name FROM attachments WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .optional()
}

pub fn user_upload_total(c: &Connection, user: i64) -> rusqlite::Result<u64> {
    c.query_row_cached("SELECT COALESCE(SUM(size), 0) FROM attachments WHERE uploader = ?1", [user], |r| r.get::<_, i64>(0))
        .map(|n| n as u64)
}

// ------------------------------------------------------------------ read state

pub fn set_read(c: &Connection, user: i64, conv: Conv, id: i64) -> rusqlite::Result<i64> {
    c.execute(
        "INSERT INTO reads (user_id, conv, last_read) VALUES (?1, ?2, ?3)
         ON CONFLICT(user_id, conv) DO UPDATE SET last_read = MAX(last_read, excluded.last_read)",
        params![user, conv.key(), id],
    )?;
    c.query_row_cached("SELECT last_read FROM reads WHERE user_id = ?1 AND conv = ?2", params![user, conv.key()], |r| r.get(0))
}

pub fn last_read(c: &Connection, user: i64, conv: Conv) -> rusqlite::Result<Option<i64>> {
    c.query_row_cached("SELECT last_read FROM reads WHERE user_id = ?1 AND conv = ?2", params![user, conv.key()], |r| r.get(0))
        .optional()
}

/// Unread counts stop here (protocol §31).
pub const UNREAD_CAP: u32 = 1000;

/// (unread, mentions) after `last_read`, not counting your own or deleted messages; at
/// most [`UNREAD_CAP`].
pub fn unread(c: &Connection, user: i64, username: &str, conv: Conv) -> rusqlite::Result<(u32, u32)> {
    let (col, id, index) = conv_index(conv);
    let after = last_read(c, user, conv)?.unwrap_or(0);
    // Counted over the newest `UNREAD_CAP` unread messages at most: apps show "99+", and a
    // channel never read would otherwise be scanned whole at every login. SQLite's LIKE
    // already ignores case for ASCII, and its lower() changes nothing else, so the text is
    // matched as it is (lower() copied every row).
    c.query_row_cached(
        &format!(
            "SELECT COUNT(*), COALESCE(SUM(CASE WHEN text LIKE ?4 THEN 1 ELSE 0 END), 0) FROM
             (SELECT text FROM messages INDEXED BY {index} WHERE {col} = ?1 AND id > ?2 AND from_id != ?3 AND deleted = 0 AND thread IS NULL
              ORDER BY id DESC LIMIT {UNREAD_CAP})"
        ),
        params![id, after, user, format!("%{}%", username.to_lowercase())],
        |r| Ok((r.get::<_, i64>(0)? as u32, r.get::<_, i64>(1)? as u32)),
    )
}


// ------------------------------------------------------------------ account changes

pub fn set_verified(c: &Connection, user: i64) -> rusqlite::Result<()> {
    c.execute("UPDATE users SET verified = 1 WHERE id = ?1", [user])?;
    Ok(())
}

pub fn set_password(c: &Connection, user: i64, hash: &str) -> rusqlite::Result<()> {
    c.execute("UPDATE users SET pass = ?2 WHERE id = ?1", params![user, hash])?;
    Ok(())
}

pub fn set_user_role(c: &Connection, user: i64, role: &str) -> rusqlite::Result<()> {
    c.execute("UPDATE users SET role = ?2 WHERE id = ?1", params![user, role])?;
    Ok(())
}

pub fn set_profile(c: &Connection, user: i64, display_name: Option<&str>, about: Option<&str>) -> rusqlite::Result<()> {
    if let Some(d) = display_name {
        c.execute("UPDATE users SET display_name = ?2 WHERE id = ?1", params![user, d])?;
    }
    if let Some(a) = about {
        c.execute("UPDATE users SET about = ?2 WHERE id = ?1", params![user, a])?;
    }
    Ok(())
}

/// A person's username, given by an administrator (5.3).
pub fn rename_user(c: &Connection, user: i64, username: &str) -> rusqlite::Result<()> {
    c.execute("UPDATE users SET username = ?2, uname = ?3 WHERE id = ?1", params![user, username, username.to_lowercase()])?;
    Ok(())
}

/// A person's address; codes sent to the old one no longer work.
pub fn set_email(c: &Connection, user: i64, email: &str) -> rusqlite::Result<()> {
    c.execute("UPDATE users SET email = ?2, email_l = ?3 WHERE id = ?1", params![user, email, email.to_lowercase()])?;
    c.execute("DELETE FROM codes WHERE user_id = ?1", [user])?;
    Ok(())
}

/// Has this person set up end-to-end encryption? Their encrypted messages are bound to the
/// username they were written under.
pub fn has_e2ee(c: &Connection, user: i64) -> rusqlite::Result<bool> {
    c.query_row("SELECT e2ee_key IS NOT NULL OR EXISTS(SELECT 1 FROM e2ee_devices WHERE user_id = ?1) FROM users WHERE id = ?1", [user], |r| r.get(0))
}

pub fn set_avatar(c: &Connection, user: i64, hash: Option<&str>) -> rusqlite::Result<()> {
    c.execute("UPDATE users SET avatar = ?2 WHERE id = ?1", params![user, hash])?;
    Ok(())
}

/// Removes an account that never verified its e-mail (so the name can be registered again).
pub fn delete_unverified(c: &Connection, user: i64) -> rusqlite::Result<()> {
    c.execute("DELETE FROM users WHERE id = ?1 AND verified = 0", [user])?;
    Ok(())
}

/// An account's suspension in force at `now`: (until, reason); `until` None is indefinite.
pub fn active_suspension(c: &Connection, user: i64, now: i64) -> rusqlite::Result<Option<(Option<i64>, String)>> {
    c.query_row_cached(
        "SELECT suspended_until, suspend_reason FROM users WHERE id = ?1 AND suspended_at IS NOT NULL AND (suspended_until IS NULL OR suspended_until > ?2)",
        params![user, now],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
}

/// Session ids of a user (all, or all but one).
pub fn session_ids(c: &Connection, user: i64) -> rusqlite::Result<Vec<i64>> {
    let mut st = c.prepare_cached("SELECT id FROM sessions WHERE user_id = ?1")?;
    let rows = st.query_map([user], |r| r.get(0))?;
    rows.collect()
}

pub fn delete_session(c: &Connection, user: i64, session: i64) -> rusqlite::Result<bool> {
    Ok(c.execute("DELETE FROM sessions WHERE id = ?1 AND user_id = ?2", params![session, user])? > 0)
}

pub fn delete_sessions(c: &Connection, user: i64) -> rusqlite::Result<()> {
    c.execute("DELETE FROM sessions WHERE user_id = ?1", [user])?;
    Ok(())
}

/// (id, device, created, last_seen)
pub fn sessions(c: &Connection, user: i64) -> rusqlite::Result<Vec<(i64, String, i64, i64)>> {
    let mut st = c.prepare_cached("SELECT id, device, created, last_seen FROM sessions WHERE user_id = ?1 ORDER BY last_seen DESC")?;
    let rows = st.query_map([user], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
    rows.collect()
}

/// (code, created_by username, uses_left, expires, created)
pub fn invites(c: &Connection) -> rusqlite::Result<Vec<InviteRow>> {
    let mut st = c.prepare_cached(
        "SELECT i.code, u.username, i.uses_left, i.expires, i.created FROM invites i LEFT JOIN users u ON u.id = i.created_by ORDER BY i.created DESC",
    )?;
    let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?;
    rows.collect()
}

pub fn delete_invite(c: &Connection, code: &str) -> rusqlite::Result<bool> {
    Ok(c.execute("DELETE FROM invites WHERE code = ?1", [code.trim().to_uppercase()])? > 0)
}

/// Everyone who shares a channel or a private conversation with `user`.
pub fn peers(c: &Connection, user: i64) -> rusqlite::Result<Vec<i64>> {
    let mut st = c.prepare_cached(
        "SELECT DISTINCT m2.user_id FROM members m1 JOIN members m2 ON m1.channel_id = m2.channel_id
         WHERE m1.user_id = ?1 AND m2.user_id != ?1
         UNION SELECT CASE WHEN a = ?1 THEN b ELSE a END FROM dms WHERE a = ?1 OR b = ?1",
    )?;
    let rows = st.query_map([user], |r| r.get(0))?;
    rows.collect()
}

/// [`peers`] as user rows, in one query.
pub fn peer_users(c: &Connection, user: i64) -> rusqlite::Result<Vec<UserRow>> {
    let mut st = c.prepare_cached(&format!(
        "SELECT {USER_COLS} FROM users WHERE id IN (
            SELECT m2.user_id FROM members m1 JOIN members m2 ON m1.channel_id = m2.channel_id
             WHERE m1.user_id = ?1 AND m2.user_id != ?1
            UNION SELECT CASE WHEN a = ?1 THEN b ELSE a END FROM dms WHERE a = ?1 OR b = ?1)"
    ))?;
    let rows = st.query_map([user], user_from_row)?;
    rows.collect()
}

pub fn user_list(c: &Connection) -> rusqlite::Result<Vec<UserRow>> {
    let mut st = c.prepare_cached(&format!("SELECT {USER_COLS} FROM users ORDER BY uname"))?;
    let rows = st.query_map([], user_from_row)?;
    rows.collect()
}


/// Removes a channel and everything it held, leaving no trace (karar 0041): messages,
/// threads, pins, polls, reactions, the search index, files, reminders and reports about
/// its messages, read markers, scheduled messages, permissions, bans, webhooks and their
/// bot accounts, and its audit history. Returns the stored file names to delete from disk
/// once the transaction is committed.
pub fn purge_channel(c: &Connection, id: i64, name: &str) -> rusqlite::Result<Vec<String>> {
    let tx = c.unchecked_transaction()?;
    const MSGS: &str = "SELECT id FROM messages WHERE channel_id = ?1";
    let files: Vec<String> = {
        let mut st = tx.prepare_cached(&format!("SELECT path FROM attachments WHERE message_id IN ({MSGS})"))?;
        let rows = st.query_map([id], |r| r.get(0))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    let bots: Vec<i64> = {
        let mut st = tx.prepare_cached("SELECT user_id FROM webhooks WHERE channel_id = ?1")?;
        let rows = st.query_map([id], |r| r.get(0))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    tx.execute(&format!("DELETE FROM msg_fts WHERE rowid IN ({MSGS})"), [id])?;
    tx.execute(&format!("DELETE FROM attachments WHERE message_id IN ({MSGS})"), [id])?;
    tx.execute(&format!("DELETE FROM reminders WHERE message_id IN ({MSGS})"), [id])?;
    tx.execute(&format!("DELETE FROM reports WHERE channel_id = ?1 OR message_id IN ({MSGS})"), [id])?;
    tx.execute("DELETE FROM reads WHERE conv = ?1", [format!("c:{id}")])?;
    tx.execute("DELETE FROM scheduled WHERE lower(target) = lower(?1)", [name])?;
    tx.execute("DELETE FROM overrides WHERE scope = 'channel' AND scope_id = ?1", [id])?;
    // Audit lines about this channel or its messages (a deleted message's text is kept
    // there), under every name it had: renames are followed back through the log.
    let mut names = vec![name.to_lowercase()];
    let mut i = 0;
    while i < names.len() && names.len() < 100 {
        let mut st = tx.prepare_cached(
            "SELECT lower(json_extract(data, '$.old')) FROM audit
             WHERE action = 'channel.update' AND lower(json_extract(data, '$.name')) = ?1 AND json_extract(data, '$.old') IS NOT NULL",
        )?;
        let older: Vec<String> = st.query_map([&names[i]], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        for o in older {
            if !names.contains(&o) {
                names.push(o);
            }
        }
        i += 1;
    }
    for n in &names {
        tx.execute(
            "DELETE FROM audit WHERE lower(target) = ?1 OR substr(lower(target), 1, length(?1) + 1) = ?1 || ' '
               OR lower(json_extract(data, '$.channel')) = ?1 OR lower(json_extract(data, '$.target')) = ?1
               OR lower(json_extract(data, '$.name')) = ?1",
            [n],
        )?;
    }
    // Messages, members, bans, webhooks, poll votes, reactions and queued phone
    // notifications go with the channel (foreign keys).
    tx.execute("DELETE FROM channels WHERE id = ?1", [id])?;
    for b in bots {
        tx.execute("DELETE FROM users WHERE id = ?1 AND kind = 'bot' AND NOT EXISTS (SELECT 1 FROM webhooks WHERE user_id = ?1)", [b])?;
    }
    tx.commit()?;
    Ok(files)
}

// ------------------------------------------------------------------ 4.2 (schema 35)

/// When the server was set up (ms), for the connection log.
pub fn server_created(c: &Connection) -> rusqlite::Result<Option<i64>> {
    c.query_row("SELECT v FROM server_meta WHERE k = 'created'", [], |r| r.get(0)).optional()
}

/// The member chose to hide the channel from their list (karar 0061 §C).
pub fn member_hidden(c: &Connection, channel: i64, user: i64) -> rusqlite::Result<bool> {
    Ok(c.prepare_cached("SELECT hidden FROM members WHERE channel_id = ?1 AND user_id = ?2")?
        .query_row(params![channel, user], |r| r.get::<_, i64>(0))
        .optional()?
        .unwrap_or(0)
        != 0)
}

/// Returns false when the user is not a member.
pub fn set_member_hidden(c: &Connection, channel: i64, user: i64, hidden: bool) -> rusqlite::Result<bool> {
    Ok(c.prepare_cached("UPDATE members SET hidden = ?3 WHERE channel_id = ?1 AND user_id = ?2")?.execute(params![channel, user, hidden as i64])? > 0)
}

/// A member left a public channel (or was kicked from it): they are not put back in it.
pub fn set_optout(c: &Connection, channel: i64, user: i64, out: bool) -> rusqlite::Result<()> {
    if out {
        c.prepare_cached("INSERT OR REPLACE INTO channel_optout (channel_id, user_id, ts) VALUES (?1, ?2, ?3)")?
            .execute(params![channel, user, crate::util::now_ms()])?;
    } else {
        c.prepare_cached("DELETE FROM channel_optout WHERE channel_id = ?1 AND user_id = ?2")?.execute(params![channel, user])?;
    }
    Ok(())
}

/// Channels `user` is not in, has not left and is not banned from: the candidates for
/// joining the public ones automatically (usually none after the first login).
pub fn channels_not_joined(c: &Connection, user: i64) -> rusqlite::Result<Vec<ChannelRow>> {
    let mut st = c.prepare_cached(&format!(
        "SELECT {CH_COLS} FROM channels ch
         WHERE NOT EXISTS (SELECT 1 FROM members m WHERE m.channel_id = ch.id AND m.user_id = ?1)
           AND NOT EXISTS (SELECT 1 FROM channel_optout o WHERE o.channel_id = ch.id AND o.user_id = ?1)
           AND NOT EXISTS (SELECT 1 FROM bans b WHERE b.channel_id = ch.id AND b.user_id = ?1)
         ORDER BY ch.position, ch.lname"
    ))?;
    let rows = st.query_map([user], channel_from_row)?;
    rows.collect()
}

/// (all channels, public ones) without member counts.
pub fn channel_counts(c: &Connection) -> rusqlite::Result<(i64, i64)> {
    let mut st = c.prepare_cached(&format!("SELECT {CH_COLS} FROM channels ch"))?;
    let rows = st.query_map([], channel_from_row)?;
    let (mut all, mut public) = (0, 0);
    for ch in rows {
        all += 1;
        if !ch?.private {
            public += 1;
        }
    }
    Ok((all, public))
}

pub fn opted_out(c: &Connection, user: i64) -> rusqlite::Result<std::collections::HashSet<i64>> {
    let mut st = c.prepare_cached("SELECT channel_id FROM channel_optout WHERE user_id = ?1")?;
    let rows = st.query_map([user], |r| r.get(0))?;
    rows.collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn search_normalises_turkish() {
        assert_eq!(super::search_norm("KAYIT İzmir ışık\x02x"), "kayit izmir işik x");
        assert_eq!(super::search_query("Şifre  sıfır!").as_deref(), Some("\"şifre\"* \"sifir\"*"));
        assert_eq!(super::search_query("\"*() -"), None);
    }

    use super::*;

    #[test]
    fn upgrade_to_32_fills_the_inbox() {
        let c = open_memory().unwrap();
        let a = insert_user(&c, "Mavis", "m@x.com", "h", "owner", None, 1).unwrap();
        let b = insert_user(&c, "Kaptan", "k@x.com", "h", "member", None, 1).unwrap();
        let ch = insert_channel(&c, "#Genel", "text", 1).unwrap();
        add_member(&c, ch, a, "manager", 1).unwrap();
        add_member(&c, ch, b, "member", 1).unwrap();
        let conv = Conv::Channel(ch);
        let root = insert_message(&c, conv, b, "kim gelir?", None, 10).unwrap();
        let reply = insert_message(&c, conv, a, "ben", Some(root), 20).unwrap();
        c.execute("UPDATE users SET inbox_read = ?1 WHERE id = ?2", params![reply, b]).unwrap();
        insert_message(&c, conv, a, "@kaptan bak", None, 30).unwrap();
        insert_message(&c, conv, a, "@everyone duyuru", None, 40).unwrap();
        insert_message_in(&c, conv, a, "konuda", None, Some(root), 50).unwrap();
        // As a 3.1 database: no inbox rows yet.
        c.execute_batch("DELETE FROM inbox_items; DELETE FROM inbox_groups; PRAGMA user_version = 31;").unwrap();
        init(&c).unwrap();
        let rows: Vec<(String, i64)> = c
            .prepare("SELECT g.kind, i.read FROM inbox_items i JOIN inbox_groups g ON g.user_id = i.user_id AND g.grp = i.grp WHERE i.user_id = ?1 ORDER BY i.message_id")
            .unwrap()
            .query_map([b], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        assert_eq!(rows, [("reply".to_string(), 1), ("mention".to_string(), 0), ("thread".to_string(), 0)]);
        // A deleted message takes its item along, and the group with its last item (triggers).
        c.execute("UPDATE messages SET deleted = 1 WHERE id = ?1", [reply]).unwrap();
        let n: i64 = c.query_row("SELECT COUNT(*) FROM inbox_groups WHERE user_id = ?1", [b], |r| r.get(0)).unwrap();
        assert_eq!(n, 2);
        c.execute("DELETE FROM channels WHERE id = ?1", [ch]).unwrap();
        let n: i64 = c.query_row("SELECT COUNT(*) FROM inbox_groups", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 0, "a channel's removal takes its groups along");
    }

    #[test]
    fn upgrade_to_34_renames_store_bot_commands() {
        let c = open_memory().unwrap();
        let bot = insert_bot(&c, "cekilis-botu", "Çekiliş ve Kura", "bot", 1).unwrap();
        c.execute("INSERT INTO store_bots (slug, bot_id, enabled, created, updated) VALUES ('cekilis', ?1, 1, 1, 1)", [bot]).unwrap();
        for n in ["kura", "takım", "çekiliş"] {
            c.execute("INSERT INTO bot_commands (bot_id, name, created) VALUES (?1, ?2, 1)", params![bot, n]).unwrap();
        }
        c.execute("INSERT INTO command_settings (key, enabled) VALUES (?1, 0)", [format!("c:{bot}:kura")]).unwrap();
        c.execute_batch("PRAGMA user_version = 33;").unwrap();
        init(&c).unwrap();
        // Twice: nothing changes the second time.
        c.execute_batch("PRAGMA user_version = 33;").unwrap();
        init(&c).unwrap();
        let mut names: Vec<String> = c.prepare("SELECT name FROM bot_commands WHERE bot_id = ?1").unwrap().query_map([bot], |r| r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap();
        names.sort();
        assert_eq!(names, ["giveaway", "pick", "teams"]);
        let keys: Vec<String> = c.prepare("SELECT key FROM command_settings").unwrap().query_map([], |r| r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap();
        assert_eq!(keys, [format!("c:{bot}:pick")]);
    }

    #[test]
    fn upgrade_from_34_to_35() {
        let c = open_memory().unwrap();
        let a = insert_user(&c, "Kurucu", "k@x.com", "h", "owner", None, 1234).unwrap();
        let ch = insert_channel(&c, "#genel", "text", 1).unwrap();
        add_member(&c, ch, a, "member", 1).unwrap();
        // As a 4.1 database.
        c.execute_batch(
            "DROP TABLE server_meta; DROP TABLE channel_optout; DROP TABLE saved_messages;
             ALTER TABLE members DROP COLUMN hidden; PRAGMA user_version = 34;",
        )
        .unwrap();
        init(&c).unwrap();
        assert_eq!(server_created(&c).unwrap(), Some(1234), "the first account's date");
        assert!(!member_hidden(&c, ch, a).unwrap());
        assert!(set_member_hidden(&c, ch, a, true).unwrap());
        assert!(member_hidden(&c, ch, a).unwrap());
        set_optout(&c, ch, a, true).unwrap();
        assert!(opted_out(&c, a).unwrap().contains(&ch));
        // Twice: nothing changes.
        c.execute_batch("PRAGMA user_version = 34;").unwrap();
        init(&c).unwrap();
        assert_eq!(server_created(&c).unwrap(), Some(1234));
        assert!(member_hidden(&c, ch, a).unwrap());
    }

    /// Schema 37 (4.2): an encrypted channel's epoch goes up in the database whenever a
    /// member or a member's device goes, whichever code removed it; from 35, twice.
    #[test]
    fn upgrade_to_37_and_the_epoch_triggers() {
        let c = open_memory().unwrap();
        let a = insert_user(&c, "Asli", "a@x.com", "h", "owner", None, 1).unwrap();
        let b = insert_user(&c, "Baran", "b@x.com", "h", "member", None, 1).unwrap();
        let ch = insert_channel(&c, "#gizli", "text", 1).unwrap();
        let plain = insert_channel(&c, "#acik", "text", 1).unwrap();
        // As a database from before (35), then upgraded twice.
        c.execute_batch(
            "DROP TRIGGER members_e2ee_left; DROP TRIGGER devices_e2ee_left; DROP TABLE e2ee_skeys;
             ALTER TABLE channels DROP COLUMN e2ee_id; ALTER TABLE channels DROP COLUMN e2ee_epoch;
             ALTER TABLE channels DROP COLUMN e2ee_since; ALTER TABLE channels DROP COLUMN e2ee_by; PRAGMA user_version = 35;",
        )
        .unwrap();
        init(&c).unwrap();
        c.execute_batch("PRAGMA user_version = 36;").unwrap();
        init(&c).unwrap();
        assert!(channel_by_id(&c, ch).unwrap().unwrap().e2ee.is_none());
        c.execute("UPDATE channels SET e2ee_id = 'kimlik', e2ee_epoch = 1, e2ee_since = 5, e2ee_by = 'Asli' WHERE id = ?1", [ch]).unwrap();
        for u in [a, b] {
            add_member(&c, ch, u, "member", 1).unwrap();
            add_member(&c, plain, u, "member", 1).unwrap();
        }
        let epoch = |id| channel_by_id(&c, id).unwrap().unwrap().e2ee.map(|e| e.epoch);
        assert_eq!(epoch(ch), Some(1));
        let e = channel_by_id(&c, ch).unwrap().unwrap().to_proto(2).e2ee.unwrap();
        assert_eq!((e.id.as_str(), e.since, e.by.as_str()), ("kimlik", 5, "Asli"));
        // Joining changes nothing; a device going or a member leaving does.
        c.execute(
            "INSERT INTO e2ee_devices (id, user_id, ik, sk, cert, spk_id, spk, spk_sig, created, updated) VALUES ('baran-cihaz-00001', ?1, '', '', '', 1, '', '', 1, 1)",
            [b],
        )
        .unwrap();
        assert_eq!(epoch(ch), Some(1));
        c.execute("DELETE FROM e2ee_devices WHERE id = 'baran-cihaz-00001'", []).unwrap();
        assert_eq!(epoch(ch), Some(2));
        remove_member(&c, ch, b).unwrap();
        assert_eq!(epoch(ch), Some(3));
        remove_member(&c, plain, b).unwrap();
        assert_eq!(epoch(plain), None, "a channel without encryption has no epoch");
    }

    /// Mentions in unread counts ignore ASCII case only, as they did with `lower(text)`.
    #[test]
    fn unread_mentions_ignore_ascii_case() {
        let c = open_memory().unwrap();
        let a = insert_user(&c, "Çağla", "c@x.com", "h", "owner", None, 1).unwrap();
        let b = insert_user(&c, "Kaptan", "k@x.com", "h", "member", None, 1).unwrap();
        let ch = insert_channel(&c, "#Genel", "text", 1).unwrap();
        add_member(&c, ch, a, "member", 1).unwrap();
        add_member(&c, ch, b, "member", 1).unwrap();
        for t in ["selam @çağla", "SELAM @çAğLA", "selam @ÇAĞLA", "selam herkes"] {
            insert_message(&c, Conv::Channel(ch), b, t, None, 2).unwrap();
        }
        // "ÇAĞLA" differs in letters SQLite does not fold (Ç, Ğ): not a mention, as before.
        assert_eq!(unread(&c, a, "Çağla", Conv::Channel(ch)).unwrap(), (4, 2));
    }

    #[test]
    fn schema_and_basic_flow() {
        let c = open_memory().unwrap();
        let a = insert_user(&c, "Mavis", "m@x.com", "h", "owner", None, 1).unwrap();
        let b = insert_user(&c, "Kaptan", "k@x.com", "h", "member", None, 1).unwrap();
        assert!(insert_user(&c, "mavis", "z@x.com", "h", "member", None, 1).is_err(), "usernames are case-insensitive");
        let ch = insert_channel(&c, "#Genel", "text", 1).unwrap();
        add_member(&c, ch, a, "manager", 1).unwrap();
        add_member(&c, ch, b, "member", 1).unwrap();
        let m1 = insert_message(&c, Conv::Channel(ch), b, "selam mavis", None, 2).unwrap();
        let _m2 = insert_message(&c, Conv::Channel(ch), b, "nasılsın", Some(m1), 3).unwrap();
        assert_eq!(unread(&c, a, "Mavis", Conv::Channel(ch)).unwrap(), (2, 1));
        set_read(&c, a, Conv::Channel(ch), m1).unwrap();
        assert_eq!(unread(&c, a, "Mavis", Conv::Channel(ch)).unwrap(), (1, 0));
        // read pointer never moves backwards
        assert_eq!(set_read(&c, a, Conv::Channel(ch), 0).unwrap(), m1);
        let h = history(&c, Conv::Channel(ch), None, 10, 0).unwrap();
        assert_eq!(h.len(), 2);
        assert_eq!(h[0].id, m1);
        assert_eq!(h[1].reply_to, Some(m1));
        let d = dm_id(&c, b, a, true).unwrap().unwrap();
        assert_eq!(dm_id(&c, a, b, false).unwrap(), Some(d));
        assert_eq!(members(&c, ch).unwrap()[0].2, "manager");
    }
}
