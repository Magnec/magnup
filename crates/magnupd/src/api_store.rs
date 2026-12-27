//! Bots inside the server (karar 0048 §F): the store's ready-made bots, the glue that lets
//! store bots and Lua scripts answer commands and buttons without a connection, and the
//! finer permissions (scopes) of bot tokens. A child module of `api`.
//!
//! * Store bots are ordinary bot accounts (`users.kind = 'bot'`) with a row in `store_bots`;
//!   their commands are in `bot_commands`, so the `/` menu, the panel's Commands page and
//!   `/help` treat them like any bot. Their interactions are answered here
//!   ([`interaction`]) instead of going over a WebSocket.
//! * Scopes (`bot_scopes`) cap what a bot token may do on top of its roles' permissions.
//!   A bot without a row (made before 2.0) keeps every scope.

use super::*;
use rand::seq::SliceRandom;
use rand::Rng;
use rusqlite::params;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock, RwLock, Weak};

// ------------------------------------------------------------------ state

/// What an internal bot is.
#[derive(Clone, Debug, PartialEq)]
pub enum Internal {
    Store(String),
    Script(i64),
}

#[derive(Clone, Debug, Default)]
pub struct Scopes {
    pub set: HashSet<String>,
    /// Channels whose messages the bot may read; empty: every channel it is in.
    pub read_channels: Vec<i64>,
}

/// Lives in [`App`].
#[derive(Default)]
pub struct State {
    me: OnceLock<Weak<App>>,
    scopes: RwLock<Option<HashMap<i64, Scopes>>>,
    internal: RwLock<Option<HashMap<i64, Internal>>>,
    /// Per-minute counters (script sends, store bot work): key → (minute, count).
    counters: Mutex<HashMap<String, (i64, u32)>>,
    /// Feed checks running now (no overlap).
    pub(crate) feeds_busy: std::sync::atomic::AtomicBool,
    /// When a Lua script last wrote in a conversation, and that message's hop count
    /// (loop protection between bots, karar 0050 §G).
    pub(crate) chains: Mutex<HashMap<String, (std::time::Instant, u8)>>,
}

impl State {
    pub fn set_app(&self, app: &Arc<App>) {
        let _ = self.me.set(Arc::downgrade(app));
    }

    pub(crate) fn app(&self) -> Option<Arc<App>> {
        self.me.get().and_then(Weak::upgrade)
    }

    /// Forgets the caches (after a change in the panel).
    pub fn reload(&self) {
        *self.scopes.write().unwrap() = None;
        *self.internal.write().unwrap() = None;
    }

    /// Counts one use of `key` in this minute; false when `max` is reached.
    pub(crate) fn take(&self, key: &str, max: u32) -> bool {
        let minute = now_ms() / 60_000;
        let mut g = self.counters.lock().unwrap();
        if g.len() > 10_000 {
            g.retain(|_, v| v.0 == minute);
        }
        let e = g.entry(key.to_string()).or_insert((minute, 0));
        if e.0 != minute {
            *e = (minute, 0);
        }
        if e.1 >= max {
            return false;
        }
        e.1 += 1;
        true
    }
}

fn internal_map(app: &App) -> HashMap<i64, Internal> {
    if let Some(m) = app.bots.internal.read().unwrap().as_ref() {
        return m.clone();
    }
    let mut m = HashMap::new();
    {
        let c = app.db.lock().unwrap();
        let stores: Vec<(i64, String)> =
            match c.prepare_cached("SELECT bot_id, slug FROM store_bots WHERE bot_id IS NOT NULL AND enabled = 1") {
                Ok(mut st) => st
                    .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
                    .map(|rows| rows.flatten().collect())
                    .unwrap_or_default(),
                Err(_) => vec![],
            };
        for (id, slug) in stores {
            m.insert(id, Internal::Store(slug));
        }
        let scripts: Vec<(i64, i64)> =
            match c.prepare_cached("SELECT bot_id, id FROM scripts WHERE bot_id IS NOT NULL AND enabled = 1") {
                Ok(mut st) => st
                    .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))
                    .map(|rows| rows.flatten().collect())
                    .unwrap_or_default(),
                Err(_) => vec![],
            };
        for (bot, id) in scripts {
            m.insert(bot, Internal::Script(id));
        }
    }
    *app.bots.internal.write().unwrap() = Some(m.clone());
    m
}

/// Is this bot run by the server itself (an enabled store bot or script)?
pub(crate) fn is_internal(app: &App, bot: i64) -> bool {
    internal_map(app).contains_key(&bot)
}

/// The same, for code that already holds the database.
/// A bot the owner installed from the store or runs as a Lua script, enabled or not: its
/// token and scopes are not the admins' to change.
pub(crate) fn bot_managed(c: &Connection, bot: i64) -> bool {
    c.query_row_cached("SELECT 1 FROM store_bots WHERE bot_id = ?1 UNION SELECT 1 FROM scripts WHERE bot_id = ?1", [bot], |_| Ok(())).optional().ok().flatten().is_some()
}

pub(crate) fn is_internal_db(c: &Connection, bot: i64) -> bool {
    c.query_row_cached("SELECT 1 FROM store_bots WHERE bot_id = ?1 AND enabled = 1 UNION SELECT 1 FROM scripts WHERE bot_id = ?1 AND enabled = 1", [bot], |_| Ok(())).optional().ok().flatten().is_some()
}

// ------------------------------------------------------------------ scopes

/// (key, name key, description key) — texts in the catalogue (crate::i18n). Order is the panel's.
pub const SCOPES: &[(&str, &str, &str)] = &[
    ("messages.send", "scope.messages_send.name", "scope.messages_send.desc"),
    ("messages.read", "scope.messages_read.name", "scope.messages_read.desc"),
    ("messages.manage", "scope.messages_manage.name", "scope.messages_manage.desc"),
    ("reactions", "scope.reactions.name", "scope.reactions.desc"),
    ("dm", "scope.dm.name", "scope.dm.desc"),
    ("threads", "scope.threads.name", "scope.threads.desc"),
    ("commands", "scope.commands.name", "scope.commands.desc"),
    ("roles", "scope.roles.name", "scope.roles.desc"),
    ("channels", "scope.channels.name", "scope.channels.desc"),
    ("moderation", "scope.moderation.name", "scope.moderation.desc"),
    ("games", "scope.games.name", "scope.games.desc"),
];

/// A new bot made in the panel starts with these.
pub const DEFAULT_SCOPES: &[&str] = &[
    "messages.send",
    "messages.read",
    "reactions",
    "dm",
    "threads",
    "commands",
];

pub fn scope_known(k: &str) -> bool {
    SCOPES.iter().any(|s| s.0 == k)
}

fn scopes_map(app: &App) -> HashMap<i64, Scopes> {
    if let Some(m) = app.bots.scopes.read().unwrap().as_ref() {
        return m.clone();
    }
    let c = app.db.lock().unwrap();
    scopes_map_c(app, &c)
}

/// [`scopes_map`] for code that holds the database already.
fn scopes_map_c(app: &App, c: &Connection) -> HashMap<i64, Scopes> {
    if let Some(m) = app.bots.scopes.read().unwrap().as_ref() {
        return m.clone();
    }
    let mut m = HashMap::new();
    {
        let rows: Vec<(i64, String, String)> = match c.prepare_cached("SELECT bot_id, scopes, read_channels FROM bot_scopes") {
            Ok(mut st) => st
                .query_map([], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
                })
                .map(|rows| rows.flatten().collect())
                .unwrap_or_default(),
            Err(_) => vec![],
        };
        for (id, s, rc) in rows {
            m.insert(
                id,
                Scopes {
                    set: serde_json::from_str::<Vec<String>>(&s)
                        .unwrap_or_default()
                        .into_iter()
                        .collect(),
                    read_channels: serde_json::from_str(&rc).unwrap_or_default(),
                },
            );
        }
    }
    *app.bots.scopes.write().unwrap() = Some(m.clone());
    m
}

/// The scopes of a bot; `None`: no limits (people, and bots made before 2.0).
pub(crate) fn scopes_of(app: &App, user: i64) -> Option<Scopes> {
    scopes_map(app).get(&user).cloned()
}

/// [`scopes_of`] with the database held.
pub(crate) fn scopes_of_c(app: &App, c: &Connection, user: i64) -> Option<Scopes> {
    scopes_map_c(app, c).get(&user).cloned()
}

pub(crate) fn set_scopes(c: &Connection, bot: i64, scopes: &[String], read_channels: &[i64]) -> rusqlite::Result<()> {
    let list: Vec<&String> = scopes.iter().filter(|s| scope_known(s)).collect();
    c.execute(
        "INSERT INTO bot_scopes (bot_id, scopes, read_channels) VALUES (?1, ?2, ?3)
         ON CONFLICT(bot_id) DO UPDATE SET scopes = excluded.scopes, read_channels = excluded.read_channels",
        params![bot, json!(list).to_string(), json!(read_channels).to_string()],
    )?;
    Ok(())
}

/// Drops the bots that may not read this conversation from a list of receivers.
pub(crate) fn readers(app: &App, c: &Connection, conv: Conv, users: Vec<i64>) -> Vec<i64> {
    match conv {
        Conv::Channel(ch) => {
            let map = scopes_map_c(app, c);
            if map.is_empty() {
                return users;
            }
            users
                .into_iter()
                .filter(|u| {
                    map.get(u).is_none_or(|s| {
                        s.set.contains("messages.read") && (s.read_channels.is_empty() || s.read_channels.contains(&ch))
                    })
                })
                .collect()
        }
        Conv::Dm(_) => users,
    }
}

fn scope_name(k: &str) -> &'static str {
    SCOPES.iter().find(|s| s.0 == k).map(|s| s.1).unwrap_or("?")
}

/// The scope a method needs from a bot token, if any.
pub(crate) fn check_scope(app: &App, me: &AuthUser, m: &str, p: &Value) -> Result<(), ApiError> {
    let Some(sc) = scopes_of(app, me.id) else { return Ok(()) };
    let need = |k: &'static str| -> Result<(), ApiError> {
        if sc.set.contains(k) {
            Ok(())
        } else {
            Err(ApiError::new(
                code::FORBIDDEN,
                format!(
                    "This bot token lacks the `{k}` scope ({}); the server's admins can grant it in Dashboard → Bots",
                    scope_name(k)
                ),
            ))
        }
    };
    let read_channel = |target: Option<&str>| -> Result<(), ApiError> {
        need("messages.read")?;
        if let Some(t) = target.filter(|t| t.starts_with('#')) {
            if !sc.read_channels.is_empty() {
                let id = db::channel_by_name(&app.db.lock().unwrap(), t)?.map(|c| c.id);
                if !id.is_some_and(|i| sc.read_channels.contains(&i)) {
                    return Err(ApiError::new(
                        code::FORBIDDEN,
                        format!("This bot may not read {t} (Dashboard → Bots → scopes)"),
                    ));
                }
            }
        }
        Ok(())
    };
    match m {
        "msg.send" => {
            let target = os(p, "target").unwrap_or("");
            if target.starts_with('@') {
                need("dm")
            } else if p.get("thread").is_some_and(|t| !t.is_null()) {
                need("threads")
            } else {
                need("messages.send")
            }
        }
        // A scheduled message to a person is a private message (checked again as
        // `msg.send` when it falls due).
        "msg.schedule" if os(p, "target").is_some_and(|t| t.starts_with('@')) => need("dm"),
        // Nudges and winks go to private conversations only.
        "fun.send" => need("dm"),
        "msg.edit" | "typing" | "msg.schedule" | "msg.scheduled" | "msg.scheduled.cancel" | "msg.scheduled.edit" => {
            need("messages.send")
        }
        "msg.delete" => {
            let own = p
                .get("id")
                .and_then(Value::as_i64)
                .and_then(|id| db::message_by_id(&app.db.lock().unwrap(), id).ok().flatten())
                .is_some_and(|x| x.from_id == me.id);
            need(if own { "messages.send" } else { "messages.manage" })
        }
        "msg.pin" | "msg.unpin" => need("messages.manage"),
        "msg.react" | "msg.unreact" => need("reactions"),
        "msg.history" | "msg.pins" => read_channel(os(p, "target").or(os(p, "channel"))),
        // A reminder carries the message's text: reading it is reading that channel.
        "msg.remind" => {
            let ch = p
                .get("id")
                .and_then(Value::as_i64)
                .and_then(|id| {
                    let c = app.db.lock().unwrap();
                    let m = db::message_by_id(&c, id).ok().flatten()?;
                    match m.conv {
                        Conv::Channel(ch) => db::channel_by_id(&c, ch).ok().flatten().map(|x| x.name),
                        Conv::Dm(_) => None,
                    }
                });
            read_channel(ch.as_deref())
        }
        "msg.reminders" | "msg.reminder.cancel" => need("messages.read"),
        "msg.vote" => need("reactions"),
        "command.list" | "command.run" | "interaction.click" => need("commands"),
        "msg.search" => {
            let target = os(p, "target").filter(|t| !t.is_empty());
            // Without a target the search covers every channel the bot is in, past the
            // channels it may read.
            if target.is_none() && !sc.read_channels.is_empty() {
                need("messages.read")?;
                return Err(ApiError::new(
                    code::FORBIDDEN,
                    "This bot may read only some channels: search with a `target` channel",
                ));
            }
            read_channel(target)
        }
        "command.register"
        | "interaction.reply"
        | "interaction.defer"
        | "interaction.followup"
        | "interaction.update" => need("commands"),
        "role.assign" | "channel.role" | "channel.vip" | "role.create" | "role.update" | "role.delete" | "role.reorder" => {
            need("roles")
        }
        "channel.update" | "channel.delete" | "channel.reorder" | "channel.topic" | "channel.perms.set"
        | "category.perms.set" | "category.create" | "category.update" | "category.delete" => need("channels"),
        "channel.join" => {
            let exists =
                os(p, "name").is_some_and(|n| db::channel_by_name(&app.db.lock().unwrap(), n).ok().flatten().is_some());
            if exists {
                Ok(())
            } else {
                need("channels")
            }
        }
        "channel.kick" | "channel.ban" | "channel.unban" | "channel.mute" | "channel.purge" | "channel.purge.preview" => need("moderation"),
        _ if m.starts_with("game.") || m.starts_with("tourney.") => need("games"),
        // The inbox shows messages (mentions in channels, private conversations): reading it
        // is reading messages, and a bot limited to some channels would see the others there.
        _ if m.starts_with("inbox.") => {
            need("messages.read")?;
            if !sc.read_channels.is_empty() && matches!(m, "inbox.list" | "inbox.activity" | "inbox.search") {
                return Err(ApiError::new(code::FORBIDDEN, "This bot may read only some channels: its inbox is not available"));
            }
            Ok(())
        }
        // Looking around and the bot's own state need no scope.
        "channel.list" | "channel.part" | "channel.perms" | "category.perms" | "role.list" | "emoji.list" | "profile.get"
        | "profile.set" | "presence.set" | "read.mark" | "server.rules" | "server.rules.accept" | "server.safety"
        | "event.list" | "radio.list" | "radio.now" => Ok(()),
        // Everything else no single scope covers: only a token with every scope and no
        // channel limit (fails closed, so a method added later is not open by mistake).
        _ if SCOPES.iter().all(|(k, _, _)| sc.set.contains(*k)) && sc.read_channels.is_empty() => Ok(()),
        _ => Err(ApiError::new(
            code::FORBIDDEN,
            format!("`{m}` needs a bot token with every scope and no channel limit; the server's admins can grant them in Dashboard → Bots"),
        )),
    }
}

// ------------------------------------------------------------------ acting as a bot

/// Runs a method as `bot` through the same code people's requests use (all permission
/// checks apply). Only methods that do not need a connection.
pub(crate) fn act(app: &App, bot: &AuthUser, m: &str, p: &Value) -> R {
    let mut conn = Conn::new(0, &app.cfg.limits);
    conn.hello = true;
    conn.user = Some(bot.clone());
    check_scope(app, bot, m, p)?;
    match m {
        "msg.send" => send_message(app, bot, p, None),
        "msg.edit" => msg_edit(app, &conn, p),
        "msg.delete" => msg_delete(app, &conn, p),
        "msg.react" => msg_react(app, &conn, p, true),
        "msg.unreact" => msg_react(app, &conn, p, false),
        _ => Err(bad(format!("`{m}` is not available here"))),
    }
}

/// Makes sure an internal bot is in a channel before it writes there.
pub(crate) fn ensure_member(app: &App, bot: i64, channel: i64) -> Result<(), ApiError> {
    let c = app.db.lock().unwrap();
    if db::membership(&c, channel, bot)?.is_none() {
        if let Some(ch) = db::channel_by_id(&c, channel)? {
            roles::join_and_tell(app, &c, &ch, bot)?;
        }
    }
    Ok(())
}

fn conv_of_target(app: &App, viewer: i64, target: &str) -> Option<Conv> {
    let c = app.db.lock().unwrap();
    if target.starts_with('#') {
        db::channel_by_name(&c, target)
            .ok()
            .flatten()
            .map(|ch| Conv::Channel(ch.id))
    } else {
        let u = db::user_by_name(&c, target.trim_start_matches('@')).ok().flatten()?;
        db::dm_id(&c, viewer, u.id, false).ok().flatten().map(Conv::Dm)
    }
}

/// Posts as an internal bot into a channel (joining it first). Returns the message id.
pub(crate) fn post_as(
    app: &App,
    bot: &AuthUser,
    channel: i64,
    text: &str,
    embeds: Option<Value>,
    components: Option<Value>,
) -> Result<i64, ApiError> {
    ensure_member(app, bot.id, channel)?;
    let name = db::channel_by_id(&app.db.lock().unwrap(), channel)?
        .map(|c| c.name)
        .ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("store.err.no_channel")))?;
    let mut p = json!({"target": name, "text": text});
    if let Some(e) = embeds {
        p["embeds"] = e;
    }
    if let Some(k) = components {
        p["components"] = k;
    }
    let r = send_message(app, bot, &p, None)?;
    Ok(r["message"]["id"].as_i64().unwrap_or(0))
}

fn bot_user(app: &App, bot: i64) -> Option<AuthUser> {
    db::user_by_id(&app.db.lock().unwrap(), bot)
        .ok()
        .flatten()
        .map(|u| AuthUser {
            id: u.id,
            username: u.username,
        })
}

// ------------------------------------------------------------------ interactions

/// An interaction for an internal bot (a command run or a click), on a blocking thread.
pub(crate) fn interaction(app: &Arc<App>, bot: i64, d: Value) {
    let Some(kind) = internal_map(app).get(&bot).cloned() else {
        return;
    };
    let Some(me) = bot_user(app, bot) else { return };
    // Answers go to the caller's conversation: be a member when it is a channel.
    if let Some(Conv::Channel(ch)) = conv_of_target(app, bot, d["channel"].as_str().unwrap_or("")) {
        let _ = ensure_member(app, bot, ch);
    }
    let id = d["id"].as_i64().unwrap_or(0);
    let result = match &kind {
        Internal::Store(slug) => store_interaction(app, &me, slug, &d),
        Internal::Script(sid) => super::scripts_api::interaction(app, &me, *sid, &d),
    };
    if let Err(e) = result {
        // A refusal becomes a private answer; the interaction is never left hanging.
        let _ = commands::respond_as(
            app,
            &me,
            "reply",
            &json!({"id": id, "text": format!("⚠️ {}", e.msg), "ephemeral": true}),
        );
    }
}

fn reply(
    app: &Arc<App>,
    me: &AuthUser,
    d: &Value,
    text: &str,
    embeds: Option<Value>,
    components: Option<Value>,
    ephemeral: bool,
) -> Result<(), ApiError> {
    let mut p = json!({"id": d["id"], "text": text, "ephemeral": ephemeral});
    if let Some(e) = embeds {
        p["embeds"] = e;
    }
    if let Some(k) = components {
        p["components"] = k;
    }
    commands::respond_as(app, me, "reply", &p).map(|_| ())
}

fn refuse(msg: &str) -> ApiError {
    ApiError::new(code::FORBIDDEN, msg)
}

// ------------------------------------------------------------------ the store

/// One ready-made bot. `display`, `summary` and `about` are catalogue keys (crate::i18n):
/// `tx!(def.display)` for a reader, `i18n::t(lang, def.display, None)` for a stored name.
pub struct StoreBot {
    pub slug: &'static str,
    pub username: &'static str,
    pub display: &'static str,
    pub icon: &'static str,
    pub color: &'static str,
    pub summary: &'static str,
    pub about: &'static str,
    pub scopes: &'static [&'static str],
}

pub const STORE: &[StoreBot] = &[
    StoreBot {
        slug: "seviye",
        username: "seviye-botu",
        display: "store.bot.seviye.name",
        icon: "award",
        color: "#F5B83D",
        summary: "store.bot.seviye.summary",
        about: "store.bot.seviye.about",
        scopes: &["messages.send", "messages.read", "commands", "roles"],
    },
    StoreBot {
        slug: "besleme",
        username: "besleme-botu",
        display: "store.bot.besleme.name",
        icon: "rss",
        color: "#FF8A3D",
        summary: "store.bot.besleme.summary",
        about: "store.bot.besleme.about",
        scopes: &["messages.send", "commands"],
    },
    StoreBot {
        slug: "zamanlayici",
        username: "duyuru-zamanlayici",
        display: "store.bot.zamanlayici.name",
        icon: "clock",
        color: "#4C8DF6",
        summary: "store.bot.zamanlayici.summary",
        about: "store.bot.zamanlayici.about",
        scopes: &["messages.send", "commands"],
    },
    StoreBot {
        slug: "cekilis",
        username: "cekilis-botu",
        display: "store.bot.cekilis.name",
        icon: "gift",
        color: "#E24D8B",
        summary: "store.bot.cekilis.summary",
        about: "store.bot.cekilis.about",
        scopes: &["messages.send", "commands"],
    },
    StoreBot {
        slug: "uyari",
        username: "moderasyon-yardimcisi",
        display: "store.bot.uyari.name",
        icon: "shieldcheck",
        color: "#9887EF",
        summary: "store.bot.uyari.summary",
        about: "store.bot.uyari.about",
        scopes: &["messages.send", "commands", "dm", "moderation"],
    },
    StoreBot {
        slug: "istatistik",
        username: "istatistik-botu",
        display: "store.bot.istatistik.name",
        icon: "chart",
        color: "#2FCB7B",
        summary: "store.bot.istatistik.summary",
        about: "store.bot.istatistik.about",
        scopes: &["messages.send", "commands", "channels"],
    },
];

pub fn store_bot(slug: &str) -> Option<&'static StoreBot> {
    STORE.iter().find(|b| b.slug == slug)
}

/// An option; `description` is a catalogue key (rendered in each reader's language).
fn o(name: &str, kind: &str, description: &str, required: bool) -> Value {
    json!({"name": name, "type": kind, "description": tx!(description), "required": required})
}

/// The commands each store bot registers. Names and option names are English in every
/// language (karar 0053 Ek 2, docs/BOT-MAGAZASI.md); descriptions are catalogue texts.
pub fn commands_of(slug: &str) -> Vec<Value> {
    match slug {
        "seviye" => vec![
            json!({"name": "level", "description": tx!("store.cmd.level"), "options": [o("user", "user", "store.cmd.level.user", false)]}),
            json!({"name": "leaderboard", "description": tx!("store.cmd.leaderboard"), "options": []}),
        ],
        "besleme" => vec![
            json!({"name": "feeds", "description": tx!("store.cmd.feeds"), "options": []}),
        ],
        "zamanlayici" => vec![
            json!({"name": "scheduled", "description": tx!("store.cmd.scheduled"), "options": [], "permission": "moderator"}),
        ],
        "cekilis" => vec![
            json!({"name": "giveaway", "description": tx!("store.cmd.giveaway"), "permission": "moderator", "options": [
                o("prize", "string", "store.cmd.giveaway.prize", true), json!({"name": "duration", "type": "duration", "description": tx!("store.cmd.giveaway.duration"), "required": true, "hint": "10m, 2h, 1d"}),
                json!({"name": "winners", "type": "integer", "description": tx!("store.cmd.giveaway.winners"), "required": false, "min": 1, "max": 20})]}),
            json!({"name": "pick", "description": tx!("store.cmd.pick"), "options": [
                json!({"name": "options", "type": "string", "description": tx!("store.cmd.list_hint"), "required": true, "hint": tx!("store.cmd.pick.example")}),
                json!({"name": "count", "type": "integer", "description": tx!("store.cmd.pick.count"), "required": false, "min": 1, "max": 20})]}),
            json!({"name": "teams", "description": tx!("store.cmd.teams"), "options": [
                json!({"name": "people", "type": "string", "description": tx!("store.cmd.list_hint"), "required": true, "hint": tx!("store.cmd.teams.example")}),
                json!({"name": "count", "type": "integer", "description": tx!("store.cmd.teams.count"), "required": false, "min": 2, "max": 10})]}),
        ],
        "uyari" => vec![
            json!({"name": "warn", "description": tx!("store.cmd.warn"), "permission": "moderator", "options": [o("user", "user", "store.cmd.who", true), json!({"name": "reason", "type": "string", "description": tx!("store.cmd.warn.reason"), "required": true, "max": 300})]}),
            json!({"name": "warnings", "description": tx!("store.cmd.warnings"), "permission": "moderator", "options": [o("user", "user", "store.cmd.warnings.user", false)]}),
            json!({"name": "unwarn", "description": tx!("store.cmd.unwarn"), "permission": "moderator", "options": [o("user", "user", "store.cmd.who", true), o("all", "boolean", "store.cmd.unwarn.all", false)]}),
        ],
        "istatistik" => vec![
            json!({"name": "stats", "description": tx!("store.cmd.stats"), "options": []}),
            json!({"name": "member", "description": tx!("store.cmd.member"), "options": [o("user", "user", "store.cmd.member.user", false)]}),
        ],
        _ => vec![],
    }
}

/// Store bot commands before 4.0 (Turkish names), for the schema 34 move.
pub const RENAMED: &[(&str, &str, &str)] = &[
    ("seviye", "seviye", "level"),
    ("seviye", "sıralama", "leaderboard"),
    ("besleme", "besleme", "feeds"),
    ("zamanlayici", "duyurular", "scheduled"),
    ("cekilis", "çekiliş", "giveaway"),
    ("cekilis", "kura", "pick"),
    ("cekilis", "takım", "teams"),
    ("uyari", "uyar", "warn"),
    ("uyari", "uyarılar", "warnings"),
    ("uyari", "uyarısil", "unwarn"),
    ("istatistik", "istatistik", "stats"),
    ("istatistik", "üye", "member"),
];

/// Default settings. Texts with placeholders are catalogue texts whose placeholders stay
/// literal (`{user}`): the panel shows them in the admin's language; one never saved is
/// written in each reader's language (see [`level_text`], [`counter_text`]).
pub fn default_config(slug: &str) -> Value {
    match slug {
        "seviye" => json!({"xp_min": 15, "xp_max": 25, "cooldown": 60, "announce": "same", "announce_channel": null,
            "message": tx!("store.level.message", user = "{user}", level = "{level}"), "level_roles": [], "ignore_channels": []}),
        "besleme" => json!({"feeds": [], "every": 30}),
        "zamanlayici" => json!({"items": [], "tz": 180}),
        "cekilis" => json!({"ping_winners": true}),
        "uyari" => json!({"dm": true, "log_channel": null, "mute_at": 3, "mute_minutes": 60, "expire_days": 30}),
        "istatistik" => {
            json!({"counter_channel": null, "counter_text": tx!("store.stats.counter", members = "{members}", online = "{online}"), "summary": "off", "summary_channel": null, "summary_time": "21:00", "summary_day": 0, "tz": 180})
        }
        _ => json!({}),
    }
}

/// The panel's form for each bot: fields the panel draws (labels are catalogue texts).
pub fn schema_of(slug: &str) -> Value {
    let days = json!([[0, tx!("store.day.0")], [1, tx!("store.day.1")], [2, tx!("store.day.2")], [3, tx!("store.day.3")], [4, tx!("store.day.4")], [5, tx!("store.day.5")], [6, tx!("store.day.6")]]);
    match slug {
        "seviye" => json!([
            {"key": "xp_min", "type": "number", "label": tx!("store.form.xp_min"), "min": 1, "max": 100, "half": true},
            {"key": "xp_max", "type": "number", "label": tx!("store.form.xp_max"), "min": 1, "max": 100, "half": true},
            {"key": "cooldown", "type": "number", "label": tx!("store.form.cooldown"), "min": 0, "max": 3600, "hint": tx!("store.form.cooldown_hint")},
            {"key": "announce", "type": "select", "label": tx!("store.form.announce"), "options": [["off", tx!("store.form.announce_off")], ["same", tx!("store.form.announce_same")], ["channel", tx!("store.form.announce_channel_opt")], ["dm", tx!("store.form.announce_dm")]]},
            {"key": "announce_channel", "type": "channel", "label": tx!("store.form.announce_channel"), "show_if": ["announce", "channel"]},
            {"key": "message", "type": "text", "label": tx!("store.form.message"), "max": 300, "hint": tx!("store.form.message_hint"), "hide_if": ["announce", "off"]},
            {"key": "level_roles", "type": "list", "label": tx!("store.form.level_roles"), "max_items": 20, "add": tx!("store.form.level_roles_add"), "hint": tx!("store.form.level_roles_hint"),
             "fields": [{"key": "level", "type": "number", "label": tx!("store.form.level"), "min": 1, "max": 500, "half": true}, {"key": "role", "type": "role", "label": tx!("store.form.role"), "half": true}]},
            {"key": "ignore_channels", "type": "channels", "label": tx!("store.form.ignore_channels")}
        ]),
        "besleme" => json!([
            {"key": "every", "type": "select", "label": tx!("store.form.every"), "options": [[10, tx!("store.form.every_min", n = 10)], [30, tx!("store.form.every_min", n = 30)], [60, tx!("store.form.every_hour", n = 1)], [180, tx!("store.form.every_hour", n = 3)], [720, tx!("store.form.every_hour", n = 12)], [1440, tx!("store.form.every_day")]]},
            {"key": "feeds", "type": "list", "label": tx!("store.form.feeds"), "max_items": 10, "add": tx!("store.form.feeds_add"), "hint": tx!("store.form.feeds_hint"),
             "fields": [{"key": "url", "type": "url", "label": tx!("store.form.feed_url"), "placeholder": "https://example.com/feed.xml"}, {"key": "name", "type": "text", "label": tx!("store.form.feed_name"), "max": 60, "half": true}, {"key": "channel", "type": "channel", "label": tx!("store.form.channel"), "half": true}]}
        ]),
        "zamanlayici" => json!([
            {"key": "items", "type": "list", "label": tx!("store.form.items"), "max_items": 25, "add": tx!("store.form.items_add"),
             "fields": [
                {"key": "on", "type": "bool", "label": tx!("store.form.on")},
                {"key": "channel", "type": "channel", "label": tx!("store.form.channel"), "half": true},
                {"key": "mode", "type": "select", "label": tx!("store.form.mode"), "half": true, "options": [["daily", tx!("store.form.mode_daily")], ["weekly", tx!("store.form.mode_weekly")], ["interval", tx!("store.form.mode_interval")], ["once", tx!("store.form.mode_once")]]},
                {"key": "time", "type": "time", "label": tx!("store.form.time"), "half": true, "hide_if": ["mode", "interval"]},
                {"key": "days", "type": "days", "label": tx!("store.form.days"), "show_if": ["mode", "weekly"]},
                {"key": "date", "type": "date", "label": tx!("store.form.date"), "half": true, "show_if": ["mode", "once"]},
                {"key": "hours", "type": "number", "label": tx!("store.form.hours"), "min": 1, "max": 168, "half": true, "show_if": ["mode", "interval"]},
                {"key": "title", "type": "text", "label": tx!("store.form.title"), "max": 100},
                {"key": "text", "type": "textarea", "label": tx!("store.form.text"), "max": 2000, "hint": tx!("store.form.text_hint")}
             ]}
        ]),
        "cekilis" => json!([
            {"key": "ping_winners", "type": "bool", "label": tx!("store.form.ping_winners"), "hint": tx!("store.form.ping_winners_hint")}
        ]),
        "uyari" => json!([
            {"key": "dm", "type": "bool", "label": tx!("store.form.warn_dm")},
            {"key": "log_channel", "type": "channel", "label": tx!("store.form.log_channel"), "hint": tx!("store.form.log_channel_hint")},
            {"key": "mute_at", "type": "number", "label": tx!("store.form.mute_at"), "min": 0, "max": 20, "half": true, "hint": tx!("store.form.mute_at_hint")},
            {"key": "mute_minutes", "type": "select", "label": tx!("store.form.mute_minutes"), "half": true, "options": [[10, tx!("store.form.minutes", n = 10)], [60, tx!("store.form.hours_n", n = 1)], [360, tx!("store.form.hours_n", n = 6)], [1440, tx!("store.form.days_n", n = 1)], [10080, tx!("store.form.weeks_n", n = 1)]]},
            {"key": "expire_days", "type": "select", "label": tx!("store.form.expire_days"), "options": [[7, tx!("store.form.after_days", n = 7)], [30, tx!("store.form.after_days", n = 30)], [90, tx!("store.form.after_days", n = 90)], [0, tx!("store.form.never")]]}
        ]),
        "istatistik" => json!([
            {"key": "counter_channel", "type": "channel", "label": tx!("store.form.counter_channel"), "hint": tx!("store.form.counter_channel_hint")},
            {"key": "counter_text", "type": "text", "label": tx!("store.form.counter_text"), "max": 200, "hint": tx!("store.form.counter_text_hint")},
            {"key": "summary", "type": "select", "label": tx!("store.form.summary"), "options": [["off", tx!("store.form.summary_off")], ["daily", tx!("store.form.mode_daily")], ["weekly", tx!("store.form.mode_weekly")]]},
            {"key": "summary_channel", "type": "channel", "label": tx!("store.form.summary_channel"), "half": true, "hide_if": ["summary", "off"]},
            {"key": "summary_time", "type": "time", "label": tx!("store.form.time"), "half": true, "hide_if": ["summary", "off"]},
            {"key": "summary_day", "type": "select", "label": tx!("store.form.day"), "show_if": ["summary", "weekly"], "options": days}
        ]),
        _ => json!([]),
    }
}

/// A store bot's row: (bot id, enabled, config, state).
pub(crate) type StoreRow = (Option<i64>, bool, Value, Value);

pub(crate) fn row(c: &Connection, slug: &str) -> rusqlite::Result<Option<StoreRow>> {
    c.query_row_cached(
        "SELECT bot_id, enabled, config, state FROM store_bots WHERE slug = ?1",
        [slug],
        |r| {
            Ok((
                r.get::<_, Option<i64>>(0)?,
                r.get::<_, i64>(1)? != 0,
                serde_json::from_str(&r.get::<_, String>(2)?).unwrap_or(json!({})),
                serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or(json!({})),
            ))
        },
    )
    .optional()
}

/// The saved settings over the defaults.
pub(crate) fn config(c: &Connection, slug: &str) -> Value {
    let mut cfg = default_config(slug);
    if let Ok(Some((_, _, saved, _))) = row(c, slug) {
        if let (Some(a), Some(b)) = (cfg.as_object_mut(), saved.as_object()) {
            for (k, v) in b {
                a.insert(k.clone(), v.clone());
            }
        }
    }
    cfg
}

fn save_state(c: &Connection, slug: &str, state: &Value) {
    let _ = c.execute(
        "UPDATE store_bots SET state = ?2 WHERE slug = ?1",
        params![slug, state.to_string()],
    );
}

/// The store bots that are on, with their bot accounts.
fn enabled(app: &App) -> Vec<(String, AuthUser)> {
    let c = app.db.lock().unwrap();
    let rows: Vec<(String, i64, String)> = match c.prepare_cached(
        "SELECT s.slug, u.id, u.username FROM store_bots s JOIN users u ON u.id = s.bot_id WHERE s.enabled = 1",
    ) {
        Ok(mut st) => st
            .query_map([], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?))
            })
            .map(|rows| rows.flatten().collect())
            .unwrap_or_default(),
        Err(_) => vec![],
    };
    rows.into_iter()
        .map(|(slug, id, username)| (slug, AuthUser { id, username }))
        .collect()
}

fn enabled_bot(app: &App, slug: &str) -> Option<AuthUser> {
    enabled(app).into_iter().find(|(s, _)| s == slug).map(|(_, u)| u)
}

/// At start: enabled store bots register their commands again, so a server upgraded from
/// 3.x gets the English names, options and descriptions (karar 0053 Ek 2; schema 34 has
/// already moved the names and the panel's per-command settings).
pub(crate) fn refresh_commands(app: &App) {
    for (slug, bot) in enabled(app) {
        if let Err(e) = commands::register_specs(app, bot.id, &commands_of(&slug), true) {
            tracing::warn!("hazır bot {slug}: komutlar kaydedilemedi: {}", crate::i18n::render_text(&e.msg, crate::i18n::DEFAULT));
        }
    }
}

/// Turns a store bot on: its account (made once), scopes and commands.
pub(crate) fn enable(app: &App, slug: &str, actor: i64) -> Result<i64, ApiError> {
    let def = store_bot(slug).ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("store.err.no_bot")))?;
    let bot = {
        let c = app.db.lock().unwrap();
        let now = now_ms();
        let existing = row(&c, slug)?
            .and_then(|r| r.0)
            .filter(|id| db::user_by_id(&c, *id).ok().flatten().is_some_and(|u| u.kind == "bot"));
        let bot = match existing {
            Some(id) => id,
            None => {
                let mut name = def.username.to_string();
                let mut n = 2;
                while db::user_by_name(&c, &name)?.is_some() {
                    name = format!("{}-{n}", def.username);
                    n += 1;
                }
                // The account's name and about are stored: in the installing admin's language.
                let lang = db::user_lang(&c, actor);
                let id = db::insert_bot(&c, &name, &crate::i18n::t(lang, def.display, None), "bot", now)?;
                let summary = crate::i18n::t(lang, def.summary, None);
                c.execute(
                    "UPDATE users SET about = ?2 WHERE id = ?1",
                    params![id, crate::i18n::t(lang, "store.bot_about", Some(&json!({"summary": summary})))],
                )?;
                id
            }
        };
        c.execute(
            "INSERT INTO store_bots (slug, bot_id, enabled, config, state, installed_by, created, updated) VALUES (?1, ?2, 1, '{}', '{}', ?3, ?4, ?4)
             ON CONFLICT(slug) DO UPDATE SET bot_id = excluded.bot_id, enabled = 1, updated = excluded.updated",
            params![slug, bot, actor, now],
        )?;
        set_scopes(
            &c,
            bot,
            &def.scopes.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            &[],
        )?;
        crate::audit::log(&c, actor, "store.enable", Some(&tx!(def.display)), json!({"slug": slug}))?;
        bot
    };
    app.bots.reload();
    commands::register_specs(app, bot, &commands_of(slug), true)?;
    Ok(bot)
}

/// Turns a store bot off: its commands go; the account and data stay for next time.
pub(crate) fn disable(app: &App, slug: &str, actor: i64) -> Result<(), ApiError> {
    let def = store_bot(slug).ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("store.err.no_bot")))?;
    {
        let c = app.db.lock().unwrap();
        if let Some((Some(bot), ..)) = row(&c, slug)? {
            c.execute("DELETE FROM bot_commands WHERE bot_id = ?1", [bot])?;
        }
        c.execute(
            "UPDATE store_bots SET enabled = 0, updated = ?2 WHERE slug = ?1",
            params![slug, now_ms()],
        )?;
        crate::audit::log(&c, actor, "store.disable", Some(&tx!(def.display)), json!({"slug": slug}))?;
    }
    app.bots.reload();
    app.hub.send_all(&event("commands.changed", json!({})));
    Ok(())
}

// ------------------------------------------------------------------ settings

fn num_in(v: &Value, min: i64, max: i64, def: i64) -> i64 {
    v.as_i64()
        .or_else(|| v.as_f64().map(|f| f as i64))
        .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
        .unwrap_or(def)
        .clamp(min, max)
}

fn text_max(v: &Value, max: usize) -> String {
    v.as_str().unwrap_or("").trim().chars().take(max).collect()
}

fn channel_id(c: &Connection, v: &Value) -> Option<i64> {
    let id = v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))?;
    db::channel_by_id(c, id)
        .ok()
        .flatten()
        .filter(|ch| ch.kind != "voice" && ch.kind != "ptt")
        .map(|ch| ch.id)
}

fn hhmm(v: &Value) -> String {
    let s = v.as_str().unwrap_or("");
    match s.split_once(':') {
        Some((h, m)) => match (h.trim().parse::<u32>(), m.trim().parse::<u32>()) {
            (Ok(h), Ok(m)) if h < 24 && m < 60 => format!("{h:02}:{m:02}"),
            _ => "09:00".into(),
        },
        None => "09:00".into(),
    }
}

/// May `actor` hand out `role` through a bot? Not powerful roles, not roles above them.
pub(crate) fn role_ok_for(c: &Connection, actor: i64, role: i64) -> Result<bool, ApiError> {
    let Some(r) = perms::role(c, role)? else {
        return Ok(false);
    };
    if r.id == perms::EVERYONE || r.perms & crate::community::POWERFUL != 0 {
        return Ok(false);
    }
    if perms::is_owner(c, actor)? {
        return Ok(true);
    }
    Ok(r.position < perms::rank(c, actor)?)
}

/// Checks and cleans settings from the panel. Errors are deferred texts (crate::i18n).
pub(crate) fn clean_config(c: &Connection, slug: &str, raw: &Value, actor: i64) -> Result<Value, String> {
    let d = default_config(slug);
    let g = |k: &str| raw.get(k).cloned().unwrap_or_else(|| d[k].clone());
    Ok(match slug {
        "seviye" => {
            let (a, b) = (num_in(&g("xp_min"), 1, 100, 15), num_in(&g("xp_max"), 1, 100, 25));
            let announce = g("announce")
                .as_str()
                .filter(|x| ["off", "same", "channel", "dm"].contains(x))
                .unwrap_or("same")
                .to_string();
            let ach = channel_id(c, &g("announce_channel"));
            if announce == "channel" && ach.is_none() {
                return Err(tx!("store.err.announce_channel"));
            }
            let mut roles = Vec::new();
            for x in g("level_roles").as_array().into_iter().flatten().take(20) {
                let level = num_in(&x["level"], 1, 500, 5);
                let Some(role) = x["role"]
                    .as_i64()
                    .or_else(|| x["role"].as_str().and_then(|s| s.parse().ok()))
                else {
                    continue;
                };
                if !role_ok_for(c, actor, role).map_err(|e| e.msg)? {
                    return Err(tx!("store.err.level_role"));
                }
                roles.push(json!({"level": level, "role": role}));
            }
            let ignore: Vec<i64> = g("ignore_channels")
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| channel_id(c, v))
                .collect();
            let msg = text_max(&g("message"), 300);
            json!({"xp_min": a.min(b), "xp_max": a.max(b), "cooldown": num_in(&g("cooldown"), 0, 3600, 60), "announce": announce, "announce_channel": ach,
                "message": if msg.is_empty() { d["message"].as_str().unwrap_or("").to_string() } else { msg }, "level_roles": roles, "ignore_channels": ignore})
        }
        "besleme" => {
            let every = num_in(&g("every"), 10, 1440, 30);
            let mut feeds = Vec::new();
            for x in g("feeds").as_array().into_iter().flatten().take(10) {
                let url = text_max(&x["url"], 500);
                if url.is_empty() {
                    continue;
                }
                let parsed = url::Url::parse(&url).map_err(|_| tx!("store.err.feed_url", url = url))?;
                if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
                    return Err(tx!("store.err.feed_scheme", url = url));
                }
                let ch = channel_id(c, &x["channel"]).ok_or_else(|| tx!("store.err.feed_channel", url = url))?;
                feeds.push(json!({"url": url, "name": text_max(&x["name"], 60), "channel": ch}));
            }
            json!({"every": every, "feeds": feeds})
        }
        "zamanlayici" => {
            let mut items = Vec::new();
            for x in g("items").as_array().into_iter().flatten().take(25) {
                let text = text_max(&x["text"], 2000);
                let title = text_max(&x["title"], 100);
                if text.is_empty() && title.is_empty() {
                    continue;
                }
                let ch = channel_id(c, &x["channel"]).ok_or_else(|| tx!("store.err.item_channel"))?;
                let mode = x["mode"]
                    .as_str()
                    .filter(|m| ["daily", "weekly", "interval", "once"].contains(m))
                    .unwrap_or("daily")
                    .to_string();
                let days: Vec<i64> = x["days"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_i64)
                    .filter(|d| (0..7).contains(d))
                    .collect();
                if mode == "weekly" && days.is_empty() {
                    return Err(tx!("store.err.weekly_day"));
                }
                let date = x["date"].as_str().unwrap_or("").trim().to_string();
                if mode == "once" && parse_date(&date).is_none() {
                    return Err(tx!("store.err.once_date"));
                }
                let id = x["id"]
                    .as_str()
                    .filter(|s| !s.is_empty() && s.len() <= 16)
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("{:08x}", rand::rng().random::<u32>()));
                items.push(json!({"id": id, "on": x["on"].as_bool().unwrap_or(true), "channel": ch, "mode": mode, "time": hhmm(&x["time"]), "days": days, "date": date,
                    "hours": num_in(&x["hours"], 1, 168, 24), "title": title, "text": text}));
            }
            json!({"items": items, "tz": num_in(&g("tz"), -720, 840, 180)})
        }
        "cekilis" => json!({"ping_winners": g("ping_winners").as_bool().unwrap_or(true)}),
        "uyari" => {
            json!({"dm": g("dm").as_bool().unwrap_or(true), "log_channel": channel_id(c, &g("log_channel")), "mute_at": num_in(&g("mute_at"), 0, 20, 3),
            "mute_minutes": num_in(&g("mute_minutes"), 1, 10080, 60), "expire_days": num_in(&g("expire_days"), 0, 365, 30)})
        }
        "istatistik" => {
            let summary = g("summary")
                .as_str()
                .filter(|x| ["off", "daily", "weekly"].contains(x))
                .unwrap_or("off")
                .to_string();
            let sch = channel_id(c, &g("summary_channel"));
            if summary != "off" && sch.is_none() {
                return Err(tx!("store.err.summary_channel"));
            }
            let text = text_max(&g("counter_text"), 200);
            json!({"counter_channel": channel_id(c, &g("counter_channel")), "counter_text": if text.is_empty() { d["counter_text"].as_str().unwrap_or("").to_string() } else { text },
                "summary": summary, "summary_channel": sch, "summary_time": hhmm(&g("summary_time")), "summary_day": num_in(&g("summary_day"), 0, 6, 0), "tz": num_in(&g("tz"), -720, 840, 180)})
        }
        _ => return Err(tx!("store.err.no_bot")),
    })
}

// ------------------------------------------------------------------ calendar helpers

/// (year, month, day) from days since 1970-01-01.
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Local time parts: (days since epoch, weekday 0 = Monday, minute of day).
fn local(ms: i64, tz: i64) -> (i64, i64, i64) {
    let t = ms / 60_000 + tz;
    let days = t.div_euclid(1440);
    (days, (days + 3).rem_euclid(7), t.rem_euclid(1440))
}

fn parse_date(s: &str) -> Option<i64> {
    let mut it = s.split('-');
    let (y, m, d) = (
        it.next()?.parse::<i64>().ok()?,
        it.next()?.parse::<u32>().ok()?,
        it.next()?.parse::<u32>().ok()?,
    );
    ((1..=12).contains(&m) && (1..=31).contains(&d)).then(|| days_from_civil(y, m, d))
}

fn minute_of(hm: &str) -> i64 {
    let (h, m) = hm.split_once(':').unwrap_or(("9", "0"));
    h.parse::<i64>().unwrap_or(9) * 60 + m.parse::<i64>().unwrap_or(0)
}

/// A day as a deferred text (crate::i18n): "21 December 2026" in each reader's language.
fn date_text(days: i64) -> String {
    let (y, m, d) = civil(days);
    tx!("store.date", d = d, m = m, y = y)
}

/// When a scheduled announcement goes next (ms), from `now`.
pub(crate) fn next_time(item: &Value, now: i64, tz: i64, last: Option<i64>) -> Option<i64> {
    if item["on"] == json!(false) {
        return None;
    }
    let (today, _, _) = local(now, tz);
    let at = minute_of(item["time"].as_str().unwrap_or("09:00"));
    let to_ms = |day: i64, minute: i64| (day * 1440 + minute - tz) * 60_000;
    match item["mode"].as_str().unwrap_or("daily") {
        "interval" => {
            let every = item["hours"].as_i64().unwrap_or(24).max(1) * 3_600_000;
            Some(last.map(|l| l + every).unwrap_or(now + every).max(now))
        }
        "once" => {
            let day = parse_date(item["date"].as_str().unwrap_or(""))?;
            let t = to_ms(day, at);
            (t + 60_000 > now && last.is_none()).then_some(t)
        }
        mode => {
            let days: Vec<i64> = item["days"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_i64)
                .collect();
            for k in 0..8 {
                let day = today + k;
                let wd = (day + 3).rem_euclid(7);
                if mode == "weekly" && !days.contains(&wd) {
                    continue;
                }
                let t = to_ms(day, at);
                if t + 60_000 > now {
                    return Some(t);
                }
            }
            None
        }
    }
}

fn when_text(t: i64, tz: i64) -> String {
    let (day, wd, minute) = local(t, tz);
    format!(
        "{} {} {:02}:{:02}",
        date_text(day),
        tx!(&format!("store.day.{wd}")),
        minute / 60,
        minute % 60
    )
}

// ------------------------------------------------------------------ store bot commands

fn opt_str<'a>(d: &'a Value, k: &str) -> &'a str {
    d["options"][k].as_str().unwrap_or("")
}

fn caller(app: &App, d: &Value) -> Option<db::UserRow> {
    db::user_by_name(&app.db.lock().unwrap(), d["user"]["username"].as_str().unwrap_or(""))
        .ok()
        .flatten()
}

fn split_list(s: &str) -> Vec<String> {
    let sep = if s.contains('|') { '|' } else { ',' };
    let mut v: Vec<String> = s
        .split(sep)
        .map(|x| x.trim().to_string())
        .filter(|x| !x.is_empty())
        .collect();
    v.dedup();
    v.truncate(100);
    v
}

fn store_interaction(app: &Arc<App>, me: &AuthUser, slug: &str, d: &Value) -> Result<(), ApiError> {
    if d["type"] == "component" {
        return store_click(app, me, slug, d);
    }
    let name = d["name"].as_str().unwrap_or("");
    let color = store_bot(slug).map(|b| b.color).unwrap_or("#FF643D");
    match (slug, name) {
        ("seviye", "level") => {
            let who = d["options"]["user"]
                .as_str()
                .map(str::to_string)
                .or_else(|| d["user"]["username"].as_str().map(str::to_string))
                .unwrap_or_default();
            let c = app.db.lock().unwrap();
            let u = db::user_by_name(&c, &who)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("store.err.no_user")))?;
            let xp: i64 = c
                .query_row_cached("SELECT xp FROM store_xp WHERE user_id = ?1", [u.id], |r| r.get(0))
                .optional()?
                .unwrap_or(0);
            let rank: i64 =
                c.query_row::<i64, _, _>("SELECT COUNT(*) FROM store_xp WHERE xp > ?1", [xp], |r| r.get(0))? + 1;
            let total: i64 = c.query_row_cached("SELECT COUNT(*) FROM store_xp WHERE xp > 0", [], |r| r.get(0))?;
            drop(c);
            let (level, into, need) = level_of(xp);
            let pct = (into * 100 / need.max(1)).clamp(0, 100);
            let bar: String = (0..10).map(|i| if i < pct / 10 { '▰' } else { '▱' }).collect();
            let shown = if u.display_name.is_empty() {
                u.username.clone()
            } else {
                u.display_name.clone()
            };
            let embed = json!([{"title": tx!("store.level.title", user = shown, level = level), "color": color,
                "description": tx!("store.level.progress", bar = bar, pct = pct, need = need - into),
                "fields": [{"name": "XP", "value": tx!("store.level.xp", into = into, need = need, xp = xp), "inline": true}, {"name": tx!("store.level.rank"), "value": if xp > 0 { format!("{rank} / {total}") } else { "—".into() }, "inline": true}]}]);
            reply(app, me, d, "", Some(embed), None, false)
        }
        ("seviye", "leaderboard") => {
            let c = app.db.lock().unwrap();
            let mut st = c.prepare_cached("SELECT u.username, u.display_name, x.xp FROM store_xp x JOIN users u ON u.id = x.user_id WHERE x.xp > 0 AND u.kind = 'user' ORDER BY x.xp DESC LIMIT 10")?;
            let rows: Vec<(String, String, i64)> = st
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                .collect::<rusqlite::Result<_>>()?;
            drop(st);
            drop(c);
            if rows.is_empty() {
                return reply(
                    app,
                    me,
                    d,
                    &tx!("store.level.empty"),
                    None,
                    None,
                    true,
                );
            }
            let medal = ["🥇", "🥈", "🥉"];
            let lines: Vec<String> = rows
                .iter()
                .enumerate()
                .map(|(i, (u, dn, xp))| {
                    tx!("store.level.line", medal = medal.get(i).copied().unwrap_or("▫️"), user = commands::md_text(if dn.is_empty() { u } else { dn }), level = level_of(*xp).0, xp = xp)
                })
                .collect();
            reply(
                app,
                me,
                d,
                "",
                Some(json!([{"title": tx!("store.level.leaderboard"), "color": color, "description": lines.join("\n")}])),
                None,
                false,
            )
        }
        ("besleme", "feeds") => {
            let (cfg, state) = {
                let c = app.db.lock().unwrap();
                (config(&c, slug), row(&c, slug)?.map(|r| r.3).unwrap_or(json!({})))
            };
            let feeds = cfg["feeds"].as_array().cloned().unwrap_or_default();
            if feeds.is_empty() {
                return reply(
                    app,
                    me,
                    d,
                    &tx!("store.feeds.empty"),
                    None,
                    None,
                    true,
                );
            }
            let c = app.db.lock().unwrap();
            let lines: Vec<String> = feeds
                .iter()
                .map(|f| {
                    let url = f["url"].as_str().unwrap_or("");
                    let st = &state["feeds"][url];
                    let title = f["name"]
                        .as_str()
                        .filter(|x| !x.is_empty())
                        .or(st["title"].as_str())
                        .unwrap_or(url);
                    let ch = f["channel"]
                        .as_i64()
                        .and_then(|id| db::channel_by_id(&c, id).ok().flatten())
                        .map(|x| x.name)
                        .unwrap_or_default();
                    let status = if st["error"].is_string() {
                        format!(" · ⚠️ {}", tx!("store.feeds.unreadable"))
                    } else {
                        String::new()
                    };
                    format!("• [{}]({url}) → {ch}{status}", commands::md_text(title))
                })
                .collect();
            drop(c);
            reply(
                app,
                me,
                d,
                "",
                Some(
                    json!([{"title": tx!("store.feeds.title"), "color": color, "description": lines.join("\n"), "footer": {"text": tx!("store.feeds.every", n = cfg["every"].as_i64().unwrap_or(30))}}]),
                ),
                None,
                true,
            )
        }
        ("zamanlayici", "scheduled") => {
            let (cfg, state) = {
                let c = app.db.lock().unwrap();
                (config(&c, slug), row(&c, slug)?.map(|r| r.3).unwrap_or(json!({})))
            };
            let tz = cfg["tz"].as_i64().unwrap_or(180);
            let now = now_ms();
            let mut list: Vec<(i64, String)> = Vec::new();
            {
                let c = app.db.lock().unwrap();
                for it in cfg["items"].as_array().into_iter().flatten() {
                    let last = state["last"][it["id"].as_str().unwrap_or("")].as_i64();
                    if let Some(t) = next_time(it, now, tz, last) {
                        let ch = it["channel"]
                            .as_i64()
                            .and_then(|id| db::channel_by_id(&c, id).ok().flatten())
                            .map(|x| x.name)
                            .unwrap_or_default();
                        let what = it["title"]
                            .as_str()
                            .filter(|x| !x.is_empty())
                            .or(it["text"].as_str())
                            .unwrap_or("");
                        list.push((
                            t,
                            format!(
                                "**{}** · {ch}\n{}",
                                when_text(t, tz),
                                commands::md_text(&what.replace('\n', " ").chars().take(80).collect::<String>())
                            ),
                        ));
                    }
                }
            }
            list.sort_by_key(|x| x.0);
            if list.is_empty() {
                return reply(
                    app,
                    me,
                    d,
                    &tx!("store.scheduled.empty"),
                    None,
                    None,
                    true,
                );
            }
            let text: Vec<String> = list.into_iter().take(10).map(|x| x.1).collect();
            reply(
                app,
                me,
                d,
                "",
                Some(json!([{"title": tx!("store.scheduled.title"), "color": color, "description": text.join("\n\n")}])),
                None,
                true,
            )
        }
        ("cekilis", "giveaway") => giveaway_start(app, me, d, color),
        ("cekilis", "pick") => {
            let list = split_list(opt_str(d, "options"));
            if list.len() < 2 {
                return Err(ApiError::new(
                    code::BAD_REQUEST,
                    tx!("store.pick.too_few"),
                ));
            }
            let n = d["options"]["count"].as_i64().unwrap_or(1).clamp(1, list.len() as i64) as usize;
            let mut pick = list.clone();
            pick.shuffle(&mut rand::rng());
            pick.truncate(n);
            let picked = pick
                .iter()
                .map(|x| format!("**{}**", commands::md_text(x)))
                .collect::<Vec<_>>()
                .join(", ");
            let embed = json!([{"title": tx!("store.pick.title"), "color": color, "description": tx!("store.pick.result", picked = picked), "footer": {"text": tx!("store.pick.footer", n = list.len(), by = d["user"]["username"].as_str().unwrap_or(""))}}]);
            reply(app, me, d, "", Some(embed), None, false)
        }
        ("cekilis", "teams") => {
            let mut people = split_list(opt_str(d, "people"));
            let teams = d["options"]["count"].as_i64().unwrap_or(2).clamp(2, 10) as usize;
            if people.len() < teams {
                return Err(ApiError::new(
                    code::BAD_REQUEST,
                    tx!("store.teams.too_few", n = teams),
                ));
            }
            people.shuffle(&mut rand::rng());
            let mut fields = Vec::new();
            for t in 0..teams {
                let members: Vec<String> = people
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| i % teams == t)
                    .map(|(_, p)| commands::md_text(p))
                    .collect();
                fields.push(json!({"name": tx!("store.teams.team", n = t + 1), "value": members.join("\n"), "inline": true}));
            }
            reply(
                app,
                me,
                d,
                "",
                Some(json!([{"title": tx!("store.teams.title"), "color": color, "fields": fields}])),
                None,
                false,
            )
        }
        ("uyari", "warn") => warn_user(app, me, d),
        ("uyari", "warnings") => warn_list(app, me, d, color),
        ("uyari", "unwarn") => {
            let target = opt_str(d, "user").to_string();
            let all = d["options"]["all"].as_bool().unwrap_or(false);
            let actor = caller(app, d).ok_or_else(|| refuse(&tx!("store.err.who_are_you")))?;
            let c = app.db.lock().unwrap();
            let u = db::user_by_name(&c, &target)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("store.err.no_user")))?;
            // The same rules as for a warning: not oneself, and only lower ranks.
            if u.id == actor.id {
                return Err(ApiError::new(code::BAD_REQUEST, tx!("store.warn.self")));
            }
            if !perms::is_owner(&c, actor.id)? && perms::rank(&c, u.id)? >= perms::rank(&c, actor.id)? {
                return Err(refuse(&tx!("store.warn.rank")));
            }
            let n = if all {
                c.execute("DELETE FROM store_warnings WHERE user_id = ?1", [u.id])?
            } else {
                c.execute(
                    "DELETE FROM store_warnings WHERE id = (SELECT MAX(id) FROM store_warnings WHERE user_id = ?1)",
                    [u.id],
                )?
            };
            if n > 0 {
                crate::audit::log(
                    &c,
                    actor.id,
                    "store.warn_delete",
                    Some(&u.username),
                    json!({"count": n}),
                )?;
            }
            drop(c);
            reply(
                app,
                me,
                d,
                &if n == 0 {
                    tx!("store.warn.none_for", user = u.username)
                } else {
                    tx!("store.warn.removed", user = u.username, n = n)
                },
                None,
                None,
                true,
            )
        }
        ("istatistik", "stats") => {
            let embed = stats_embed(app, color)?;
            reply(app, me, d, "", Some(embed), None, false)
        }
        ("istatistik", "member") => {
            let who = d["options"]["user"]
                .as_str()
                .map(str::to_string)
                .or_else(|| d["user"]["username"].as_str().map(str::to_string))
                .unwrap_or_default();
            let c = app.db.lock().unwrap();
            let u = db::user_by_name(&c, &who)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("store.err.no_user")))?;
            let created: i64 = c.query_row_cached("SELECT created FROM users WHERE id = ?1", [u.id], |r| r.get(0))?;
            // Only what everyone can see: messages and voice time in channels open to
            // @herkes (no private messages, private channels or calls).
            let (ids, names) = public_channels(&c)?;
            let total: i64 = c.query_row_cached(
                "SELECT COUNT(*) FROM messages WHERE from_id = ?1 AND deleted = 0 AND channel_id IN (SELECT value FROM json_each(?2))",
                params![u.id, ids],
                |r| r.get(0),
            )?;
            let week: i64 = c.query_row_cached(
                "SELECT COUNT(*) FROM messages WHERE from_id = ?1 AND deleted = 0 AND ts > ?2 AND channel_id IN (SELECT value FROM json_each(?3))",
                params![u.id, now_ms() - 7 * 86_400_000, ids],
                |r| r.get(0),
            )?;
            let voice: i64 = c
                .query_row_cached(
                    "SELECT COALESCE(SUM(end - start), 0) FROM voice_sessions WHERE user_id = ?1 AND room IN (SELECT value FROM json_each(?2))",
                    params![u.id, names],
                    |r| r.get(0),
                )
                .unwrap_or(0);
            drop(c);
            let shown = if u.display_name.is_empty() {
                u.username.clone()
            } else {
                u.display_name.clone()
            };
            let (day, _, _) = local(created, 180);
            let embed = json!([{"title": format!("📊 {shown}"), "color": color, "fields": [
                {"name": tx!("store.member.joined"), "value": date_text(day), "inline": true},
                {"name": tx!("store.member.messages"), "value": tx!("store.member.messages_value", total = total, week = week), "inline": true},
                {"name": tx!("store.member.voice"), "value": if voice > 0 { commands::duration_text(voice.max(60_000)) } else { "—".into() }, "inline": true}]}]);
            reply(app, me, d, "", Some(embed), None, false)
        }
        _ => Err(ApiError::new(commands::UNKNOWN_COMMAND, tx!("store.err.command_gone"))),
    }
}

fn store_click(app: &Arc<App>, me: &AuthUser, slug: &str, d: &Value) -> Result<(), ApiError> {
    let cid = d["component_id"].as_str().unwrap_or("");
    if slug == "cekilis" && cid.starts_with("cekilis:") {
        return giveaway_click(app, me, d);
    }
    reply(app, me, d, &tx!("store.err.button_gone"), None, None, true)
}

// ------------------------------------------------------------------ levels

/// XP needed to go from level n to n + 1.
pub fn level_need(n: i64) -> i64 {
    5 * n * n + 50 * n + 100
}

/// (level, XP into this level, XP this level needs).
pub fn level_of(xp: i64) -> (i64, i64, i64) {
    let (mut level, mut rest) = (0, xp.max(0));
    while rest >= level_need(level) && level < 1000 {
        rest -= level_need(level);
        level += 1;
    }
    (level, rest, level_need(level))
}

fn on_message_xp(app: &App, me: &AuthUser, row: &db::MessageRow, cfg: &Value) -> Result<(), ApiError> {
    let Conv::Channel(ch) = row.conv else { return Ok(()) };
    if cfg["ignore_channels"]
        .as_array()
        .is_some_and(|a| a.iter().any(|x| x.as_i64() == Some(ch)))
    {
        return Ok(());
    }
    let now = now_ms();
    let (level_before, level_after, xp) = {
        let c = app.db.lock().unwrap();
        let (xp, last): (i64, i64) = c
            .query_row_cached("SELECT xp, last FROM store_xp WHERE user_id = ?1", [row.from_id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?
            .unwrap_or((0, 0));
        if now - last < cfg["cooldown"].as_i64().unwrap_or(60) * 1000 {
            return Ok(());
        }
        let (a, b) = (
            cfg["xp_min"].as_i64().unwrap_or(15),
            cfg["xp_max"].as_i64().unwrap_or(25),
        );
        let gain = rand::rng().random_range(a.min(b)..=a.max(b));
        let new = xp + gain;
        let lv = level_of(new).0;
        c.execute(
            "INSERT INTO store_xp (user_id, xp, level, last) VALUES (?1, ?2, ?3, ?4) ON CONFLICT(user_id) DO UPDATE SET xp = excluded.xp, level = excluded.level, last = excluded.last",
            params![row.from_id, new, lv, now],
        )?;
        (level_of(xp).0, lv, new)
    };
    let _ = xp;
    if level_after <= level_before {
        return Ok(());
    }
    // Level roles.
    let mut got = Vec::new();
    {
        let c = app.db.lock().unwrap();
        for lr in cfg["level_roles"].as_array().into_iter().flatten() {
            let (lv, role) = (lr["level"].as_i64().unwrap_or(0), lr["role"].as_i64().unwrap_or(0));
            if lv <= level_after && lv > level_before {
                let Some(r) = perms::role(&c, role)? else { continue };
                if r.perms & crate::community::POWERFUL != 0 || r.id == perms::EVERYONE {
                    continue;
                }
                if perms::set_user_role(&c, row.from_id, role, true)? {
                    crate::audit::log(
                        &c,
                        me.id,
                        "role.give",
                        Some(&row.from),
                        json!({"role": r.name, "role_id": r.id, "via": "seviye"}),
                    )?;
                    got.push(r.name);
                }
            }
        }
        if !got.is_empty() {
            roles::drop_user_cache(app, &c, row.from_id);
            let mut leaves = Vec::new();
            roles::refresh_access(app, &c, &mut leaves)?;
        }
    }
    let mut text = level_text(cfg["message"].as_str().unwrap_or(""), &row.from, level_after);
    if !got.is_empty() {
        text.push(' ');
        text.push_str(&tx!("store.level.new_role", roles = got.join(", ")));
    }
    match cfg["announce"].as_str().unwrap_or("same") {
        "same" => {
            post_as(app, me, ch, &text, None, None)?;
        }
        "channel" => {
            if let Some(target) = cfg["announce_channel"].as_i64() {
                post_as(app, me, target, &text, None, None)?;
            }
        }
        "dm" => {
            act(
                app,
                me,
                "msg.send",
                &json!({"target": format!("@{}", row.from), "text": text}),
            )?;
        }
        _ => {}
    }
    Ok(())
}

/// The level-up line from the panel's template. A template never saved (the default) is
/// written in each reader's language; English and 3.x Turkish placeholders both work.
fn level_text(template: &str, user: &str, level: i64) -> String {
    let at = format!("@{user}");
    if template.is_empty() || crate::i18n::is_marked(template) {
        return tx!("store.level.message", user = at, level = level);
    }
    template
        .replace("{user}", &at)
        .replace("{kişi}", &at)
        .replace("{kisi}", &at)
        .replace("{level}", &level.to_string())
        .replace("{seviye}", &level.to_string())
}

/// Starts XP from the messages already written (20 XP each, for people who have none yet).
pub(crate) fn seed_xp(c: &Connection) -> Result<usize, ApiError> {
    let rows: Vec<(i64, i64)> = c
        .prepare_cached("SELECT m.from_id, COUNT(*) FROM messages m JOIN users u ON u.id = m.from_id WHERE m.deleted = 0 AND m.channel_id IS NOT NULL AND u.kind = 'user' GROUP BY m.from_id")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut n = 0;
    for (u, count) in rows {
        let xp = count * 20;
        n += c.execute(
            "INSERT OR IGNORE INTO store_xp (user_id, xp, level, last) VALUES (?1, ?2, ?3, 0)",
            params![u, xp, level_of(xp).0],
        )?;
    }
    Ok(n)
}

// ------------------------------------------------------------------ giveaways

fn giveaway_embed(prize: &str, ends: i64, winners: i64, count: usize, by: &str, color: &str) -> Value {
    json!([{"title": tx!("store.giveaway.title", prize = prize), "color": color,
        "description": tx!("store.giveaway.body", ends = when_text(ends, 180), winners = winners),
        "footer": {"text": tx!("store.giveaway.footer", n = count, by = by)}, "ts": ends}])
}

fn giveaway_buttons(id: i64) -> Value {
    json!([{"type": "row", "items": [{"type": "button", "id": format!("cekilis:{id}"), "label": tx!("store.giveaway.join"), "emoji": "🎉", "style": "primary"}]}])
}

fn giveaway_start(app: &Arc<App>, me: &AuthUser, d: &Value, color: &str) -> Result<(), ApiError> {
    let prize: String = opt_str(d, "prize").trim().chars().take(200).collect();
    let ms = d["options"]["duration"].as_i64().unwrap_or(0);
    if !(60_000..=28 * 86_400_000).contains(&ms) {
        return Err(ApiError::new(
            code::BAD_REQUEST,
            tx!("store.giveaway.duration"),
        ));
    }
    let winners = d["options"]["winners"].as_i64().unwrap_or(1).clamp(1, 20);
    let target = d["channel"].as_str().unwrap_or("");
    if !target.starts_with('#') {
        return Err(ApiError::new(
            code::BAD_REQUEST,
            tx!("store.giveaway.channels_only"),
        ));
    }
    let by = d["user"]["username"].as_str().unwrap_or("").to_string();
    let ch = db::channel_by_name(&app.db.lock().unwrap(), target)?
        .ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("store.err.no_channel")))?;
    let active: i64 =
        app.db
            .lock()
            .unwrap()
            .query_row("SELECT COUNT(*) FROM store_giveaways WHERE done = 0", [], |r| r.get(0))?;
    if active >= 20 {
        return Err(ApiError::new(code::TOO_LARGE, tx!("store.giveaway.max")));
    }
    let ends = now_ms() + ms;
    let gid = {
        let c = app.db.lock().unwrap();
        c.execute(
            "INSERT INTO store_giveaways (message_id, channel_id, prize, winners, ends, by_user, entrants, done) VALUES (NULL, ?1, ?2, ?3, ?4, ?5, '[]', 0)",
            params![ch.id, prize, winners, ends, by],
        )?;
        c.last_insert_rowid()
    };
    let mut p = json!({"id": d["id"], "text": "", "embeds": giveaway_embed(&prize, ends, winners, 0, &by, color), "components": giveaway_buttons(gid)});
    p["ephemeral"] = false.into();
    let r = commands::respond_as(app, me, "reply", &p);
    match r {
        Ok(r) => {
            let mid = r["message"]["id"].as_i64();
            app.db.lock().unwrap().execute(
                "UPDATE store_giveaways SET message_id = COALESCE(message_id, ?2) WHERE id = ?1",
                params![gid, mid],
            )?;
            Ok(())
        }
        Err(e) => {
            app.db
                .lock()
                .unwrap()
                .execute("DELETE FROM store_giveaways WHERE id = ?1", [gid])?;
            Err(e)
        }
    }
}

fn giveaway_click(app: &Arc<App>, me: &AuthUser, d: &Value) -> Result<(), ApiError> {
    let gid: i64 = d["component_id"]
        .as_str()
        .unwrap_or("")
        .trim_start_matches("cekilis:")
        .parse()
        .unwrap_or(0);
    let user = d["user"]["username"].as_str().unwrap_or("").to_string();
    let color = store_bot("cekilis").map(|b| b.color).unwrap_or("#E24D8B");
    let c = app.db.lock().unwrap();
    type G = (Option<i64>, String, i64, i64, String, String, i64);
    let g: Option<G> = c
        .query_row_cached(
            "SELECT message_id, prize, winners, ends, by_user, entrants, done FROM store_giveaways WHERE id = ?1",
            [gid],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            },
        )
        .optional()?;
    let Some((mid, prize, winners, ends, by, entrants, done)) = g else {
        drop(c);
        return reply(app, me, d, &tx!("store.giveaway.gone"), None, None, true);
    };
    if done != 0 || ends <= now_ms() {
        drop(c);
        return reply(app, me, d, &tx!("store.giveaway.over"), None, None, true);
    }
    let mut list: Vec<String> = serde_json::from_str(&entrants).unwrap_or_default();
    let joined = if let Some(i) = list.iter().position(|x| *x == user) {
        list.remove(i);
        false
    } else {
        if list.len() >= 10_000 {
            drop(c);
            return reply(app, me, d, &tx!("store.giveaway.full"), None, None, true);
        }
        list.push(user.clone());
        true
    };
    // The click can come before the message id is stored (right after the post).
    let mid = mid.or(d["message_id"].as_i64());
    c.execute(
        "UPDATE store_giveaways SET entrants = ?2, message_id = ?3 WHERE id = ?1",
        params![gid, json!(list).to_string(), mid],
    )?;
    if let Some(mid) = mid {
        if let Some(m) = db::message_by_id(&c, mid)? {
            commands::edit_rich(
                app,
                &c,
                &m,
                None,
                Some(
                    giveaway_embed(&prize, ends, winners, list.len(), &by, color)
                        .as_array()
                        .cloned()
                        .unwrap_or_default(),
                ),
                None,
            )?;
        }
    }
    drop(c);
    reply(
        app,
        me,
        d,
        &if joined {
            tx!("store.giveaway.joined")
        } else {
            tx!("store.giveaway.left")
        },
        None,
        None,
        true,
    )
}

fn giveaways_due(app: &App, me: &AuthUser) -> Result<(), ApiError> {
    type Due = (i64, Option<i64>, i64, String, i64, String, String);
    let due: Vec<Due> = {
        let c = app.db.lock().unwrap();
        let mut st = c.prepare_cached("SELECT id, message_id, channel_id, prize, winners, by_user, entrants FROM store_giveaways WHERE done = 0 AND ends <= ?1")?;
        let v = st
            .query_map([now_ms()], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        v
    };
    let ping = config(&app.db.lock().unwrap(), "cekilis")["ping_winners"]
        .as_bool()
        .unwrap_or(true);
    let color = store_bot("cekilis").map(|b| b.color).unwrap_or("#E24D8B");
    for (gid, mid, ch, prize, winners, by, entrants) in due {
        let mut list: Vec<String> = serde_json::from_str(&entrants).unwrap_or_default();
        list.shuffle(&mut rand::rng());
        list.truncate(winners as usize);
        let names: Vec<String> = list
            .iter()
            .map(|u| if ping { format!("@{u}") } else { u.clone() })
            .collect();
        {
            let c = app.db.lock().unwrap();
            c.execute(
                "UPDATE store_giveaways SET done = 1, winners_list = ?2 WHERE id = ?1",
                params![gid, json!(list).to_string()],
            )?;
            if let Some(m) = mid.and_then(|id| db::message_by_id(&c, id).ok().flatten()) {
                let desc = if names.is_empty() {
                    tx!("store.giveaway.nobody")
                } else {
                    tx!("store.giveaway.winners", names = names.join(", "))
                };
                let embed = vec![
                    json!({"title": tx!("store.giveaway.ended_title", prize = prize), "color": "#7D869C", "description": desc, "footer": {"text": tx!("store.giveaway.started_by", by = by)}}),
                ];
                commands::edit_rich(app, &c, &m, None, Some(embed), Some(vec![]))?;
            }
        }
        let text = if names.is_empty() {
            tx!("store.giveaway.ended_nobody", prize = prize)
        } else {
            tx!("store.giveaway.congrats", names = names.join(", "), prize = prize, n = names.len())
        };
        let mut p = json!({"text": text});
        if let Some(m) = mid {
            p["reply_to"] = m.into();
        }
        ensure_member(app, me.id, ch)?;
        let name = db::channel_by_id(&app.db.lock().unwrap(), ch)?
            .map(|x| x.name)
            .unwrap_or_default();
        p["target"] = name.into();
        let _ = send_message(app, me, &p, None);
        let _ = color;
    }
    Ok(())
}

// ------------------------------------------------------------------ warnings

fn warn_count(c: &Connection, user: i64, expire_days: i64) -> rusqlite::Result<i64> {
    let since = if expire_days > 0 {
        now_ms() - expire_days * 86_400_000
    } else {
        0
    };
    c.query_row_cached(
        "SELECT COUNT(*) FROM store_warnings WHERE user_id = ?1 AND ts >= ?2",
        params![user, since],
        |r| r.get(0),
    )
}

fn warn_user(app: &Arc<App>, me: &AuthUser, d: &Value) -> Result<(), ApiError> {
    let actor = caller(app, d).ok_or_else(|| refuse(&tx!("store.err.who_are_you")))?;
    let target = opt_str(d, "user").to_string();
    let reason: String = opt_str(d, "reason").trim().chars().take(300).collect();
    let cfg = config(&app.db.lock().unwrap(), "uyari");
    let (u, count) = {
        let c = app.db.lock().unwrap();
        let u = db::user_by_name(&c, &target)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("store.err.no_user")))?;
        if u.id == actor.id {
            return Err(ApiError::new(code::BAD_REQUEST, tx!("store.warn.self")));
        }
        if u.kind != "user" {
            return Err(ApiError::new(code::BAD_REQUEST, tx!("store.warn.bot")));
        }
        if !perms::is_owner(&c, actor.id)? && perms::rank(&c, u.id)? >= perms::rank(&c, actor.id)? {
            return Err(refuse(&tx!("store.warn.rank")));
        }
        c.execute(
            "INSERT INTO store_warnings (user_id, by_id, reason, ts) VALUES (?1, ?2, ?3, ?4)",
            params![u.id, actor.id, reason, now_ms()],
        )?;
        crate::audit::log(&c, actor.id, "store.warn", Some(&u.username), json!({"reason": reason}))?;
        let n = warn_count(&c, u.id, cfg["expire_days"].as_i64().unwrap_or(30))?;
        (u, n)
    };
    let mute_at = cfg["mute_at"].as_i64().unwrap_or(3);
    let minutes = cfg["mute_minutes"].as_i64().unwrap_or(60);
    let muted = mute_at > 0 && count >= mute_at;
    if muted {
        let c = app.db.lock().unwrap();
        let until = now_ms() + minutes * 60_000;
        for ch in db::channels_of_user(&c, u.id)? {
            db::set_member_mute(&c, ch.id, u.id, Some(until))?;
            member_event(app, &c, &ch, u.id)?;
        }
        crate::audit::log(
            &c,
            me.id,
            "store.mute",
            Some(&u.username),
            json!({"minutes": minutes, "warnings": count}),
        )?;
    }
    let mute_text = if muted {
        format!(" {}", tx!("store.warn.muted_all", duration = commands::duration_text(minutes * 60_000)))
    } else {
        String::new()
    };
    if cfg["dm"].as_bool().unwrap_or(true) {
        let mut text = tx!("store.warn.dm", server = app.name(), reason = reason, n = count);
        if muted {
            text.push(' ');
            text.push_str(&tx!("store.warn.dm_muted", duration = commands::duration_text(minutes * 60_000)));
        } else if mute_at > 0 {
            text.push(' ');
            text.push_str(&tx!("store.warn.dm_mute_at", n = mute_at));
        }
        let _ = act(
            app,
            me,
            "msg.send",
            &json!({"target": format!("@{}", u.username), "text": text}),
        );
    }
    if let Some(log) = cfg["log_channel"].as_i64() {
        let line = format!("{}{mute_text}", tx!("store.warn.log", by = actor.username, user = u.username, n = count, reason = reason));
        let _ = post_as(app, me, log, &line, None, None);
    }
    reply(
        app,
        me,
        d,
        &format!("{}{mute_text}", tx!("store.warn.done", user = u.username, n = count)),
        None,
        None,
        true,
    )
}

fn warn_list(app: &Arc<App>, me: &AuthUser, d: &Value, color: &str) -> Result<(), ApiError> {
    let who = d["options"]["user"].as_str().map(str::to_string);
    let cfg = config(&app.db.lock().unwrap(), "uyari");
    let exp = cfg["expire_days"].as_i64().unwrap_or(30);
    let since = if exp > 0 { now_ms() - exp * 86_400_000 } else { 0 };
    let c = app.db.lock().unwrap();
    let uid = match &who {
        Some(w) => Some(
            db::user_by_name(&c, w)?
                .ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("store.err.no_user")))?
                .id,
        ),
        None => None,
    };
    let mut st = c.prepare_cached(
        "SELECT u.username, b.username, w.reason, w.ts FROM store_warnings w JOIN users u ON u.id = w.user_id LEFT JOIN users b ON b.id = w.by_id
         WHERE (?1 IS NULL OR w.user_id = ?1) AND w.ts >= ?2 ORDER BY w.id DESC LIMIT 15",
    )?;
    let rows: Vec<(String, Option<String>, String, i64)> = st
        .query_map(params![uid, since], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    drop(st);
    drop(c);
    if rows.is_empty() {
        return reply(
            app,
            me,
            d,
            &match who {
                Some(w) => tx!("store.warn.none_valid_for", user = w),
                None => tx!("store.warn.none_valid"),
            },
            None,
            None,
            true,
        );
    }
    let lines: Vec<String> = rows
        .iter()
        .map(|(u, b, r, ts)| {
            format!(
                "• **{}** · {} · {}\n  {}",
                commands::md_text(u),
                date_text(local(*ts, 180).0),
                b.as_deref().unwrap_or("?"),
                commands::md_text(r)
            )
        })
        .collect();
    let title = match &who {
        Some(w) => tx!("store.warn.list_title", user = w, n = rows.len()),
        None => tx!("store.warn.latest"),
    };
    reply(
        app,
        me,
        d,
        "",
        Some(
            json!([{"title": title, "color": color, "description": lines.join("\n"), "footer": {"text": if exp > 0 { tx!("store.warn.expire", n = exp) } else { tx!("store.warn.no_expire") }}}]),
        ),
        None,
        true,
    )
}

// ------------------------------------------------------------------ statistics

fn stats_numbers(c: &Connection) -> rusqlite::Result<(i64, i64, i64, i64)> {
    let now = now_ms();
    let members: i64 = c.query_row_cached(
        "SELECT COUNT(*) FROM users WHERE kind = 'user' AND verified = 1",
        [],
        |r| r.get(0),
    )?;
    let new_week: i64 = c.query_row_cached(
        "SELECT COUNT(*) FROM users WHERE kind = 'user' AND verified = 1 AND created > ?1",
        [now - 7 * 86_400_000],
        |r| r.get(0),
    )?;
    let (day, _, _) = local(now, 180);
    let start = (day * 1440 - 180) * 60_000;
    let today: i64 = c.query_row_cached(
        "SELECT COUNT(*) FROM messages WHERE ts >= ?1 AND deleted = 0",
        [start],
        |r| r.get(0),
    )?;
    let week: i64 = c.query_row_cached(
        "SELECT COUNT(*) FROM messages WHERE ts >= ?1 AND deleted = 0",
        [now - 7 * 86_400_000],
        |r| r.get(0),
    )?;
    Ok((members, new_week, today, week))
}

fn online_people(app: &App, c: &Connection) -> usize {
    app.hub
        .online_users()
        .into_iter()
        .filter(|u| db::user_by_id(c, *u).ok().flatten().is_some_and(|x| x.kind == "user"))
        .count()
}

/// Channels open to @herkes, as JSON arrays of ids and of names (for `json_each`).
fn public_channels(c: &Connection) -> rusqlite::Result<(String, String)> {
    let mut ids = Vec::new();
    let mut names = Vec::new();
    for (ch, _) in db::all_channels(c)? {
        if !perms::is_private(c, &ch)? {
            ids.push(json!(ch.id));
            names.push(json!(ch.name));
        }
    }
    Ok((Value::Array(ids).to_string(), Value::Array(names).to_string()))
}

fn stats_embed(app: &App, color: &str) -> Result<Value, ApiError> {
    let c = app.db.lock().unwrap();
    let (members, new_week, today, week) = stats_numbers(&c)?;
    let online = online_people(app, &c);
    let since = now_ms() - 7 * 86_400_000;
    // Shown to everyone: only channels open to @herkes count.
    let (ids, _) = public_channels(&c)?;
    let chans: Vec<(String, i64)> = c
        .prepare_cached("SELECT ch.name, COUNT(*) n FROM messages m JOIN channels ch ON ch.id = m.channel_id WHERE m.ts >= ?1 AND m.deleted = 0 AND m.channel_id IN (SELECT value FROM json_each(?2)) GROUP BY ch.id ORDER BY n DESC LIMIT 3")?
        .query_map(params![since, ids], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let people: Vec<(String, i64)> = c
        .prepare_cached("SELECT u.username, COUNT(*) n FROM messages m JOIN users u ON u.id = m.from_id WHERE m.ts >= ?1 AND m.deleted = 0 AND u.kind = 'user' AND m.channel_id IN (SELECT value FROM json_each(?2)) GROUP BY u.id ORDER BY n DESC LIMIT 3")?
        .query_map(params![since, ids], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let list = |v: &[(String, i64)]| {
        if v.is_empty() {
            "—".to_string()
        } else {
            v.iter()
                .map(|(n, k)| format!("{} ({k})", commands::md_text(n)))
                .collect::<Vec<_>>()
                .join("\n")
        }
    };
    Ok(
        json!([{"title": format!("📊 {}", app.name()), "color": color, "fields": [
        {"name": tx!("store.stats.members"), "value": tx!("store.stats.members_value", n = members, week = new_week), "inline": true},
        {"name": tx!("store.stats.online"), "value": online.to_string(), "inline": true},
        {"name": tx!("store.stats.messages"), "value": tx!("store.stats.messages_value", today = today, week = week), "inline": true},
        {"name": tx!("store.stats.busiest"), "value": list(&chans), "inline": true},
        {"name": tx!("store.stats.top_writers"), "value": list(&people), "inline": true}],
        "footer": {"text": tx!("store.stats.last_7")}}]),
    )
}

fn stats_tick(app: &App, me: &AuthUser, cfg: &Value, minute: u64, state: &mut Value) -> Result<bool, ApiError> {
    let mut changed = false;
    if let Some(ch) = cfg["counter_channel"].as_i64() {
        if minute.is_multiple_of(10) {
            let c = app.db.lock().unwrap();
            let (members, _, today, _) = stats_numbers(&c)?;
            let online = online_people(app, &c);
            let topic: String = counter_text(&c, cfg["counter_text"].as_str().unwrap_or(""), members, online as i64, today)
                .chars()
                .take(390)
                .collect();
            if let Some(row) = db::channel_by_id(&c, ch)? {
                if row.topic != topic {
                    db::set_topic(&c, ch, &topic)?;
                    let row = db::channel_by_id(&c, ch)?.expect("exists");
                    let n = db::member_count(&c, ch)?;
                    let frame = event(
                        "channel.updated",
                        json!({"channel": row.to_proto(n), "by": me.username}),
                    );
                    app.hub.send_users(&db::member_ids(&c, ch)?, &frame, None);
                }
            }
        }
    }
    let summary = cfg["summary"].as_str().unwrap_or("off");
    if summary != "off" {
        let tz = cfg["tz"].as_i64().unwrap_or(180);
        let (day, wd, m) = local(now_ms(), tz);
        let due = m == minute_of(cfg["summary_time"].as_str().unwrap_or("21:00"))
            && (summary == "daily" || wd == cfg["summary_day"].as_i64().unwrap_or(0));
        if due && state["summary_day"].as_i64() != Some(day) {
            if let Some(ch) = cfg["summary_channel"].as_i64() {
                let embed = stats_embed(app, store_bot("istatistik").map(|b| b.color).unwrap_or("#2FCB7B"))?;
                post_as(app, me, ch, "", Some(embed), None)?;
            }
            state["summary_day"] = day.into();
            changed = true;
        }
    }
    Ok(changed)
}

/// The counter topic from the panel's template. A topic is stored as it is (one text for
/// everyone): a template never saved is written in the installing admin's language.
fn counter_text(c: &Connection, template: &str, members: i64, online: i64, today: i64) -> String {
    let template = if template.is_empty() || crate::i18n::is_marked(template) {
        let by: Option<i64> = c.query_row("SELECT installed_by FROM store_bots WHERE slug = 'istatistik'", [], |r| r.get(0)).optional().ok().flatten().flatten();
        let lang = by.map(|u| db::user_lang(c, u)).unwrap_or(crate::i18n::DEFAULT);
        crate::i18n::t(lang, "store.stats.counter", Some(&json!({"members": "{members}", "online": "{online}"})))
    } else {
        template.to_string()
    };
    let (m, o, t) = (members.to_string(), online.to_string(), today.to_string());
    template
        .replace("{members}", &m)
        .replace("{üye}", &m)
        .replace("{uye}", &m)
        .replace("{online}", &o)
        .replace("{çevrimiçi}", &o)
        .replace("{cevrimici}", &o)
        .replace("{today}", &t)
        .replace("{bugün}", &t)
        .replace("{bugun}", &t)
}

// ------------------------------------------------------------------ scheduled announcements

fn fill_text(app: &App, t: &str, tz: i64) -> String {
    let date = date_text(local(now_ms(), tz).0);
    t.replace("{server}", &app.name())
        .replace("{sunucu}", &app.name())
        .replace("{date}", &date)
        .replace("{tarih}", &date)
}

/// Posts one announcement now.
pub(crate) fn announce_now(app: &App, me: &AuthUser, item: &Value, tz: i64) -> Result<i64, ApiError> {
    let ch = item["channel"]
        .as_i64()
        .ok_or_else(|| ApiError::new(code::BAD_REQUEST, tx!("store.err.no_channel")))?;
    let text = fill_text(app, item["text"].as_str().unwrap_or(""), tz);
    let title = item["title"].as_str().unwrap_or("");
    if title.is_empty() {
        post_as(app, me, ch, &text, None, None)
    } else {
        let embed = json!([{"title": fill_text(app, title, tz), "description": text, "color": store_bot("zamanlayici").map(|b| b.color).unwrap_or("#4C8DF6")}]);
        post_as(app, me, ch, "", Some(embed), None)
    }
}

fn schedule_tick(app: &App, me: &AuthUser, cfg: &Value, state: &mut Value) -> Result<bool, ApiError> {
    let tz = cfg["tz"].as_i64().unwrap_or(180);
    let now = now_ms();
    let minute_start = now / 60_000 * 60_000;
    let mut changed = false;
    for it in cfg["items"].as_array().into_iter().flatten() {
        let id = it["id"].as_str().unwrap_or("").to_string();
        let last = state["last"][&id].as_i64();
        if last.is_some_and(|l| l >= minute_start) {
            continue;
        }
        let due = match it["mode"].as_str().unwrap_or("daily") {
            "interval" => match last {
                Some(l) => now - l >= it["hours"].as_i64().unwrap_or(24).max(1) * 3_600_000 - 30_000,
                None => {
                    // The first one waits a full interval from when it was saved.
                    if state["first"][&id].is_null() {
                        state["first"][&id] = now.into();
                        changed = true;
                    }
                    now - state["first"][&id].as_i64().unwrap_or(now)
                        >= it["hours"].as_i64().unwrap_or(24).max(1) * 3_600_000 - 30_000
                }
            },
            _ => next_time(it, minute_start, tz, last).is_some_and(|t| t >= minute_start && t < minute_start + 60_000),
        };
        if due && it["on"] != json!(false) {
            if let Err(e) = announce_now(app, me, it, tz) {
                tracing::warn!("zamanlanmış duyuru gönderilemedi: {}", e.msg);
            }
            if !state["last"].is_object() {
                state["last"] = json!({});
            }
            state["last"][&id] = now.into();
            changed = true;
        }
    }
    Ok(changed)
}

// ------------------------------------------------------------------ feeds

/// One item of a feed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FeedItem {
    pub id: String,
    pub title: String,
    pub link: String,
    pub summary: String,
}

fn strip_html(s: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for ch in s.chars() {
        match ch {
            '<' => tag = true,
            '>' if tag => {
                tag = false;
                out.push(' ');
            }
            _ if !tag => out.push(ch),
            _ => {}
        }
    }
    let out = out
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Reads an RSS 2.0, RSS 1.0 or Atom document: (feed title, items, newest first).
pub fn parse_feed(xml: &str) -> Result<(String, Vec<FeedItem>), String> {
    use quick_xml::events::Event as X;
    let mut r = quick_xml::Reader::from_str(xml);
    let mut title = String::new();
    let mut items = Vec::new();
    let mut cur: Option<FeedItem> = None;
    let mut path: Vec<String> = Vec::new();
    // Text of the element being read (text, entity references and CDATA pieces together).
    let mut buf = String::new();
    let mut seen_root = false;
    loop {
        let ev = r.read_event().map_err(|e| tx!("store.feed.xml", detail = e.to_string()))?;
        let empty = matches!(ev, X::Empty(_));
        match ev {
            X::Start(e) | X::Empty(e) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_lowercase();
                if !seen_root {
                    seen_root = true;
                    if !matches!(name.as_str(), "rss" | "feed" | "rdf") {
                        return Err(tx!("store.feed.not_feed"));
                    }
                }
                if name == "item" || name == "entry" {
                    cur = Some(FeedItem::default());
                }
                if name == "link" {
                    if let Some(it) = cur.as_mut() {
                        let mut href = None;
                        let mut rel = String::from("alternate");
                        for a in e.attributes().flatten() {
                            let k = String::from_utf8_lossy(a.key.local_name().as_ref()).to_string();
                            let v = a.normalized_value(quick_xml::XmlVersion::Implicit1_0).map(|x| x.to_string()).unwrap_or_default();
                            match k.as_str() {
                                "href" => href = Some(v),
                                "rel" => rel = v,
                                _ => {}
                            }
                        }
                        if let Some(h) = href {
                            if rel == "alternate" && it.link.is_empty() {
                                it.link = h;
                            }
                        }
                    }
                }
                buf.clear();
                if !empty {
                    path.push(name);
                }
            }
            X::End(e) => {
                let name = String::from_utf8_lossy(e.local_name().as_ref()).to_lowercase();
                handle_text(&path, &mut cur, &mut title, buf.trim());
                buf.clear();
                if name == "item" || name == "entry" {
                    if let Some(mut it) = cur.take() {
                        if it.id.is_empty() {
                            it.id = if it.link.is_empty() {
                                it.title.clone()
                            } else {
                                it.link.clone()
                            };
                        }
                        if !it.id.is_empty() {
                            items.push(it);
                        }
                    }
                }
                path.pop();
                if items.len() >= 100 {
                    break;
                }
            }
            X::Text(t) => buf.push_str(&t.decode().map(|x| x.to_string()).unwrap_or_default()),
            X::CData(t) => buf.push_str(&String::from_utf8_lossy(&t)),
            X::GeneralRef(g) => {
                if let Ok(Some(ch)) = g.resolve_char_ref() {
                    buf.push(ch);
                } else if let Ok(name) = g.decode() {
                    match quick_xml::escape::resolve_predefined_entity(&name) {
                        Some(x) => buf.push_str(x),
                        None => {
                            buf.push('&');
                            buf.push_str(&name);
                            buf.push(';');
                        }
                    }
                }
            }
            X::Eof => break,
            _ => {}
        }
        if buf.len() > 100_000 {
            buf.truncate(100_000);
        }
    }
    if !seen_root {
        return Err(tx!("store.feed.not_feed"));
    }
    Ok((title.trim().to_string(), items))
}

fn handle_text(path: &[String], cur: &mut Option<FeedItem>, title: &mut String, text: &str) {
    if text.is_empty() {
        return;
    }
    let last = path.last().map(String::as_str).unwrap_or("");
    match cur.as_mut() {
        Some(it) => match last {
            "title" if it.title.is_empty() => it.title = strip_html(text),
            "link" if it.link.is_empty() => it.link = text.trim().to_string(),
            "guid" | "id" => it.id = text.trim().to_string(),
            "description" | "summary" | "content" | "encoded" if it.summary.is_empty() => {
                it.summary = strip_html(text).chars().take(300).collect()
            }
            _ => {}
        },
        None => {
            if last == "title" && title.is_empty() && path.len() <= 3 {
                *title = strip_html(text);
            }
        }
    }
}

pub(crate) fn private_ip(ip: std::net::IpAddr) -> bool {
    let v4 = |a: u16, b: u16| std::net::Ipv4Addr::new((a >> 8) as u8, a as u8, (b >> 8) as u8, b as u8);
    match ip {
        std::net::IpAddr::V4(v) => {
            let o = v.octets();
            v.is_private()
                || v.is_loopback()
                || v.is_link_local()
                || v.is_unspecified()
                || v.is_broadcast()
                || v.is_multicast()
                || o[0] == 0
                || o[0] == 100 && (o[1] & 0xC0) == 64
                // 192.0.0.0/24 (protocol assignments), 198.18.0.0/15 (benchmarking),
                // 240.0.0.0/4 (reserved).
                || o[..3] == [192, 0, 0]
                || o[0] == 198 && (o[1] & 0xFE) == 18
                || o[0] >= 240
        }
        std::net::IpAddr::V6(v) => {
            let s = v.segments();
            v.is_loopback()
                || v.is_unspecified()
                || v.is_multicast()
                // NAT64 (64:ff9b::/96) and IPv4-compatible (::a.b.c.d) forms of IPv4 addresses.
                || (s[0..6] == [0x64, 0xff9b, 0, 0, 0, 0] || s[0..6] == [0; 6]) && private_ip(v4(s[6], s[7]).into())
                // Local-use NAT64 (64:ff9b:1::/48): translated inside the network.
                || s[0..3] == [0x64, 0xff9b, 1]
                // 6to4 (2002::/16) with an inside IPv4 address.
                || s[0] == 0x2002 && private_ip(v4(s[1], s[2]).into())
                // Discard-only (100::/64), documentation (2001:db8::/32), site-local (fec0::/10).
                || s[0..4] == [0x100, 0, 0, 0]
                || s[0..2] == [0x2001, 0xdb8]
                || (s[0] & 0xffc0) == 0xfec0
                || (s[0] & 0xfe00) == 0xfc00
                || (s[0] & 0xffc0) == 0xfe80
                || v.to_ipv4_mapped().is_some_and(|x| private_ip(x.into()))
        }
    }
}

/// The addresses `host` resolves to, if every one of them is public. Names that point
/// into the server's own network ("intern.example.com" → 10.0.0.5) are refused.
pub(crate) async fn public_addrs(host: &str, port: u16) -> Result<Vec<std::net::SocketAddr>, String> {
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    let addrs: Vec<std::net::SocketAddr> = tokio::net::lookup_host((bare, port)).await.map_err(|_| tx!("store.feed.host_not_found", host = host))?.collect();
    if addrs.is_empty() || addrs.iter().any(|a| private_ip(a.ip())) {
        return Err(tx!("store.feed.private", host = host));
    }
    Ok(addrs)
}

/// A client for one outside address (`url`): its name must resolve to public addresses
/// only, and the connection goes to the addresses that were checked (no DNS rebinding
/// between the check and the request). No redirects.
pub(crate) async fn public_client(url: &str, timeout: std::time::Duration) -> Result<reqwest::Client, String> {
    let u = url::Url::parse(url).map_err(|_| tx!("store.feed.bad_url"))?;
    let host = u.host_str().ok_or_else(|| tx!("store.feed.no_host"))?.to_string();
    let addrs = public_addrs(&host, u.port_or_known_default().unwrap_or(443)).await?;
    let mut b = reqwest::Client::builder().timeout(timeout).redirect(reqwest::redirect::Policy::none());
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    if bare.parse::<std::net::IpAddr>().is_err() {
        b = b.resolve_to_addrs(bare, &addrs);
    }
    b.build().map_err(|e| e.to_string())
}

/// Reads a web address for a bot or a script: http(s) only, no private addresses (unless
/// `[bots] allow_private_hosts`), at most `max` bytes, 10 seconds.
pub(crate) async fn fetch_text(app: &App, url: &str, max: usize) -> Result<(u16, String), String> {
    fetch_text_hosts(app, url, max, &|_| true).await
}

/// [`fetch_text`] where every host (redirects too) must pass `host_ok`. Redirects are
/// followed by hand (at most 3) so each hop is checked again, and the connection goes to
/// the addresses that were checked (no DNS rebinding between the check and the request).
pub(crate) async fn fetch_text_hosts(
    app: &App,
    url: &str,
    max: usize,
    host_ok: &(dyn Fn(&str) -> bool + Sync),
) -> Result<(u16, String), String> {
    let mut u = url::Url::parse(url).map_err(|_| tx!("store.feed.bad_url"))?;
    let started = std::time::Instant::now();
    let mut hops = 0;
    loop {
        if !matches!(u.scheme(), "http" | "https") {
            return Err(tx!("store.feed.scheme"));
        }
        let host = u.host_str().ok_or_else(|| tx!("store.feed.no_host"))?.to_string();
        let bare = host.trim_start_matches('[').trim_end_matches(']').to_lowercase();
        if !host_ok(&bare) {
            return Err(tx!("store.feed.not_allowed", host = bare));
        }
        let port = u.port_or_known_default().unwrap_or(443);
        let mut builder = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10).saturating_sub(started.elapsed()))
            .redirect(reqwest::redirect::Policy::none())
            .user_agent(concat!("magnupd/", env!("CARGO_PKG_VERSION"), " (bots)"));
        if !app.cfg.bots.allow_private_hosts {
            let addrs: Vec<std::net::SocketAddr> = tokio::net::lookup_host((bare.as_str(), port))
                .await
                .map_err(|_| tx!("store.feed.host_not_found", host = host))?
                .collect();
            if addrs.is_empty() || addrs.iter().any(|a| private_ip(a.ip())) {
                return Err(tx!("store.feed.private_refused", host = host));
            }
            if bare.parse::<std::net::IpAddr>().is_err() {
                builder = builder.resolve_to_addrs(&bare, &addrs);
            }
        }
        let client = builder.build().map_err(|e| e.to_string())?;
        let mut resp = client.get(u.clone()).send().await.map_err(|e| {
            if e.is_timeout() {
                tx!("store.feed.timeout")
            } else {
                tx!("store.feed.connect")
            }
        })?;
        let status = resp.status();
        if status.is_redirection() {
            if let Some(loc) = resp.headers().get(reqwest::header::LOCATION).and_then(|v| v.to_str().ok()) {
                hops += 1;
                if hops > 3 {
                    return Err(tx!("store.feed.redirects"));
                }
                u = u.join(loc).map_err(|_| tx!("store.feed.bad_redirect"))?;
                continue;
            }
        }
        let mut body = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(|_| tx!("store.feed.cut"))? {
            body.extend_from_slice(&chunk);
            if body.len() > max {
                return Err(tx!("store.feed.too_big", kib = max / 1024));
            }
        }
        // Text from outside never carries server-text markers (crate::i18n): a feed title
        // with a lone U+FDD0 would otherwise be taken for a deferred text.
        return Ok((status.as_u16(), crate::i18n::sanitize(&String::from_utf8_lossy(&body)).into_owned()));
    }
}

/// Checks every feed that is due (or all of them: `force`). Returns (posted, errors).
pub(crate) async fn check_feeds(app: Arc<App>, force: bool) -> (usize, Vec<String>) {
    use std::sync::atomic::Ordering;
    if app.bots.feeds_busy.swap(true, Ordering::SeqCst) {
        return (0, vec![tx!("store.feed.busy")]);
    }
    let out = check_feeds_inner(&app, force).await;
    app.bots.feeds_busy.store(false, Ordering::SeqCst);
    out
}

async fn check_feeds_inner(app: &Arc<App>, force: bool) -> (usize, Vec<String>) {
    let Some(me) = enabled_bot(app, "besleme") else {
        return (0, vec![tx!("store.feed.off")]);
    };
    let (cfg, mut state) = {
        let c = app.db.lock().unwrap();
        (
            config(&c, "besleme"),
            row(&c, "besleme").ok().flatten().map(|r| r.3).unwrap_or(json!({})),
        )
    };
    if !state["feeds"].is_object() {
        state["feeds"] = json!({});
    }
    let every = cfg["every"].as_i64().unwrap_or(30) * 60_000;
    let now = now_ms();
    let (mut posted, mut errors) = (0usize, Vec::new());
    for f in cfg["feeds"].as_array().cloned().unwrap_or_default() {
        let url = f["url"].as_str().unwrap_or("").to_string();
        let st = state["feeds"][&url].clone();
        if !force && st["checked"].as_i64().is_some_and(|t| now - t < every - 30_000) {
            continue;
        }
        let res = match fetch_text(app, &url, 1024 * 1024).await {
            Ok((s, _)) if s >= 400 => Err(tx!("store.feed.status", status = s)),
            Ok((_, body)) => parse_feed(&body),
            Err(e) => Err(e),
        };
        let mut st = if st.is_object() { st } else { json!({}) };
        st["checked"] = now.into();
        match res {
            Err(e) => {
                st["error"] = e.clone().into();
                errors.push(format!("{url}: {e}"));
            }
            Ok((title, items)) => {
                st["error"] = Value::Null;
                st["title"] = title.clone().into();
                let first = st["seeded"].is_null();
                let shown = f["name"]
                    .as_str()
                    .filter(|x| !x.is_empty())
                    .map(str::to_string)
                    .unwrap_or(title);
                let fresh: Vec<FeedItem> = {
                    let c = app.db.lock().unwrap();
                    let mut v = Vec::new();
                    for it in &items {
                        let n = c
                            .execute(
                                "INSERT OR IGNORE INTO store_feed_items (feed, guid, ts) VALUES (?1, ?2, ?3)",
                                params![url, it.id, now],
                            )
                            .unwrap_or(0);
                        if n > 0 {
                            v.push(it.clone());
                        }
                    }
                    // Remember at most 500 per feed.
                    let _ = c.execute("DELETE FROM store_feed_items WHERE feed = ?1 AND rowid NOT IN (SELECT rowid FROM store_feed_items WHERE feed = ?1 ORDER BY ts DESC, rowid DESC LIMIT 500)", [&url]);
                    v
                };
                st["seeded"] = true.into();
                if !first {
                    if let Some(ch) = f["channel"].as_i64() {
                        for it in fresh.iter().take(5).rev() {
                            let mut e = json!({"title": it.title.chars().take(250).collect::<String>(), "color": store_bot("besleme").map(|b| b.color).unwrap_or("#FF8A3D"), "footer": {"text": shown.chars().take(100).collect::<String>()}});
                            if it.title.trim().is_empty() {
                                e["title"] = tx!("store.feed.new_item").into();
                            }
                            if it.link.starts_with("http://") || it.link.starts_with("https://") {
                                e["url"] = it.link.clone().into();
                            }
                            if !it.summary.is_empty() {
                                e["description"] = it.summary.clone().into();
                            }
                            let a = app.clone();
                            let me2 = me.clone();
                            let r =
                                tokio::task::spawn_blocking(move || post_as(&a, &me2, ch, "", Some(json!([e])), None))
                                    .await;
                            if matches!(r, Ok(Ok(_))) {
                                posted += 1;
                            }
                        }
                    }
                }
            }
        }
        state["feeds"][&url] = st;
    }
    save_state(&app.db.lock().unwrap(), "besleme", &state);
    (posted, errors)
}

// ------------------------------------------------------------------ events from the server

/// A message was stored (called with the database locked: the work runs later, on a
/// blocking thread). Levels count people's messages; Lua scripts see people's messages,
/// and bots' messages when they ask for them (karar 0050 §G).
pub(crate) fn on_message(app: &App, row: &db::MessageRow, from_kind_user: bool) {
    let Some(a) = app.bots.app() else { return };
    let Ok(rt) = tokio::runtime::Handle::try_current() else {
        return;
    };
    // Read on this thread: set while a script's run is the one writing.
    let writing = super::scripts_api::writing_depth();
    let row = row.clone();
    rt.spawn_blocking(move || {
        if from_kind_user {
            for (slug, me) in enabled(&a) {
                if slug == "seviye" {
                    let cfg = config(&a.db.lock().unwrap(), "seviye");
                    if let Err(e) = on_message_xp(&a, &me, &row, &cfg) {
                        tracing::warn!("seviye botu: {}", e.msg);
                    }
                }
            }
        }
        super::scripts_api::on_message(&a, &row, !from_kind_user, writing);
    });
}

/// A new member arrived (after `community_api::on_new_member`).
pub(crate) fn on_join(app: &App, user: i64) {
    let Some(a) = app.bots.app() else { return };
    let Ok(rt) = tokio::runtime::Handle::try_current() else {
        return;
    };
    rt.spawn_blocking(move || super::scripts_api::on_join(&a, user));
}

/// Minute job: schedules, giveaways, statistics, feeds and script timers.
pub fn tick(app: &Arc<App>, minute: u64) {
    if minute == 0 {
        refresh_commands(app);
    }
    for (slug, me) in enabled(app) {
        let r: Result<(), ApiError> = (|| {
            let (cfg, mut state) = {
                let c = app.db.lock().unwrap();
                (config(&c, &slug), row(&c, &slug)?.map(|r| r.3).unwrap_or(json!({})))
            };
            let changed = match slug.as_str() {
                "zamanlayici" => schedule_tick(app, &me, &cfg, &mut state)?,
                "istatistik" => stats_tick(app, &me, &cfg, minute, &mut state)?,
                "cekilis" => {
                    giveaways_due(app, &me)?;
                    false
                }
                _ => false,
            };
            if changed {
                save_state(&app.db.lock().unwrap(), &slug, &state);
            }
            Ok(())
        })();
        if let Err(e) = r {
            tracing::warn!("hazır bot {slug}: {}", e.msg);
        }
        if slug == "besleme" {
            // One check at a time (`feeds_busy`): a slow feed site does not make checks pile up.
            if let Ok(rt) = tokio::runtime::Handle::try_current() {
                let a = app.clone();
                rt.spawn(async move {
                    let (_, errors) = check_feeds(a, false).await;
                    for e in errors {
                        tracing::debug!("besleme: {e}");
                    }
                });
            }
        }
    }
    // Script timers run Lua: on their own thread, never two rounds at a time.
    crate::jobs::spawn_guarded(app, &app.jobs.scripts, "betik zamanlayıcıları", move |a| super::scripts_api::tick(a, minute));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels() {
        assert_eq!(level_of(0), (0, 0, 100));
        assert_eq!(level_of(99).0, 0);
        assert_eq!(level_of(100), (1, 0, 155));
        assert_eq!(level_of(255).0, 2);
    }

    #[test]
    fn calendar() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(days_from_civil(2026, 12, 21), civil_inv(2026, 12, 21));
        // 2026-12-21 is a Monday.
        let ms = days_from_civil(2026, 12, 21) * 86_400_000 + 10 * 3_600_000;
        assert_eq!(local(ms, 180).1, 0);
        assert_eq!(local(ms, 180).2, 13 * 60);
        let item = json!({"on": true, "mode": "daily", "time": "14:30"});
        let t = next_time(&item, ms, 180, None).unwrap();
        assert_eq!(local(t, 180).2, 14 * 60 + 30);
        let weekly = json!({"on": true, "mode": "weekly", "time": "09:00", "days": [4]});
        let t = next_time(&weekly, ms, 180, None).unwrap();
        assert_eq!(local(t, 180).1, 4);
        let once = json!({"on": true, "mode": "once", "time": "09:00", "date": "2026-12-20"});
        assert_eq!(next_time(&once, ms, 180, None), None);
    }

    fn civil_inv(y: i64, m: u32, d: u32) -> i64 {
        (0..30000).find(|x| civil(*x) == (y, m, d)).unwrap()
    }

    #[test]
    fn feeds_parse() {
        let rss = r#"<?xml version="1.0"?><rss version="2.0"><channel><title>Örnek &amp; Haber</title>
            <item><title>Birinci</title><link>https://ornek.com/1</link><guid>a1</guid><description><![CDATA[<p>Merhaba <b>dünya</b></p>]]></description></item>
            <item><title>İkinci</title><link>https://ornek.com/2</link></item></channel></rss>"#;
        let (t, items) = parse_feed(rss).unwrap();
        assert_eq!(t, "Örnek & Haber");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].id, "a1");
        assert_eq!(items[0].summary, "Merhaba dünya");
        assert_eq!(items[1].id, "https://ornek.com/2");
        let atom = r#"<feed xmlns="http://www.w3.org/2005/Atom"><title>Atom</title><entry><title>Yazı</title><id>urn:1</id>
            <link rel="alternate" href="https://ornek.com/y"/><summary>Kısa</summary></entry></feed>"#;
        let (t, items) = parse_feed(atom).unwrap();
        assert_eq!(t, "Atom");
        assert_eq!(items[0].link, "https://ornek.com/y");
        assert!(parse_feed("<html><body>x</body></html>").is_err());
        assert!(parse_feed("düz metin").is_err());
    }

    #[test]
    fn private_addresses() {
        assert!(private_ip("127.0.0.1".parse().unwrap()));
        assert!(private_ip("10.1.2.3".parse().unwrap()));
        assert!(private_ip("::1".parse().unwrap()));
        assert!(private_ip("169.254.169.254".parse().unwrap()));
        assert!(!private_ip("93.184.216.34".parse().unwrap()));
        // 0.x reaches this machine on Linux; NAT64 and IPv4-compatible forms of private
        // addresses are private too.
        assert!(private_ip("0.1.2.3".parse().unwrap()));
        assert!(private_ip("64:ff9b::7f00:1".parse().unwrap()));
        assert!(private_ip("::10.0.0.1".parse().unwrap()));
        assert!(private_ip("::ffff:192.168.1.1".parse().unwrap()));
        assert!(!private_ip("64:ff9b::5db8:d822".parse().unwrap()));
        assert!(!private_ip("2606:2800:220:1::1".parse().unwrap()));
        // Local NAT64, 6to4 with an inside address, site-local, discard, documentation and
        // reserved IPv4 ranges.
        for a in ["64:ff9b:1::a00:1", "2002:7f00:1::1", "2002:c0a8:101::", "fec0::1", "100::1", "2001:db8::1", "240.0.0.1", "198.18.0.1", "198.19.255.1", "192.0.0.8"] {
            assert!(private_ip(a.parse().unwrap()), "{a}");
        }
        assert!(!private_ip("2002:5db8:d822::1".parse().unwrap()));
        assert!(!private_ip("198.20.0.1".parse().unwrap()));
    }

    /// The check runs on the address the request will use (url-crate parsing), so short,
    /// hex and other spellings of an inside address are refused.
    #[tokio::test]
    async fn public_client_refuses_other_spellings() {
        for u in ["https://127.1/x", "https://0x7f.0.0.1/x", "https://2130706433/x", "http://[::ffff:7f00:1]/x", "https://localhost/x"] {
            assert!(public_client(u, std::time::Duration::from_secs(2)).await.is_err(), "{u}");
        }
    }

    /// Push endpoints and other outside addresses chosen by users: names that lead into
    /// the server's own network are refused, not just literal addresses (karar 0052 §C).
    #[tokio::test]
    async fn outside_clients_refuse_inside_names() {
        assert!(public_addrs("localhost", 443).await.is_err());
        assert!(public_addrs("127.0.0.1", 443).await.is_err());
        assert!(public_addrs("[::1]", 443).await.is_err());
        assert!(public_client("https://localhost/push/abc", std::time::Duration::from_secs(1)).await.is_err());
        assert!(public_client("https://10.1.2.3:8443/up", std::time::Duration::from_secs(1)).await.is_err());
        // A public literal address needs no lookup.
        assert!(public_client("https://93.184.216.34/up", std::time::Duration::from_secs(1)).await.is_ok());
    }
}
