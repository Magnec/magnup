//! Lua scripts on the server (karar 0048 §F): saving, turning on and off, test runs, logs,
//! and the [`crate::scripts::Host`] that does what a script asks. Only the server owner
//! manages scripts (the panel's endpoints check that). A child module of `api`.
//!
//! Each script has its own bot account (`betik-…`): its messages, reactions and commands
//! come from that account. Commands a script defines go into `bot_commands`; events come
//! from [`super::store`].

use super::store::{self, act};
use super::*;
use crate::scripts::{self as sandbox, Event, Host, Limits, Registration};
use rusqlite::params;
use std::cell::RefCell;
use std::rc::Rc;

/// At most this many runs a minute for one script; more events are dropped (and logged once).
pub const RUNS_PER_MINUTE: u32 = 120;
/// Messages a script may send a minute (all runs together).
pub const SENDS_PER_MINUTE: u32 = 30;
/// Role changes a minute.
pub const ROLES_PER_MINUTE: u32 = 20;
/// HTTP GETs a minute.
pub const HTTP_PER_MINUTE: u32 = 30;
/// Keys in a script's store.
pub const MAX_KEYS: i64 = 1000;
/// Consecutive failed runs before a script is turned off.
pub const MAX_ERRORS: i64 = 10;
/// A message from a bot this many hops away from a person's message (a script answering a
/// script answering …) reaches no script: no endless loops between bots.
pub const MAX_CHAIN: u8 = 3;
/// A bot message within this time after a script wrote in the same conversation counts as
/// an answer to it (one hop further), for bots outside the server too.
const CHAIN_WINDOW: std::time::Duration = std::time::Duration::from_secs(10);
/// Bot messages one script sees per conversation a minute, at most.
pub const BOT_EVENTS_PER_MINUTE: u32 = 20;
/// Log lines kept per script.
const KEEP_LOGS: i64 = 300;
pub const MAX_SCRIPTS: i64 = 20;

/// The scopes a script's bot account has (actions go through the normal checks).
const SCRIPT_SCOPES: &[&str] = &[
    "messages.send",
    "messages.read",
    "reactions",
    "dm",
    "threads",
    "commands",
];

#[derive(Clone, Debug)]
pub(crate) struct ScriptRow {
    pub id: i64,
    pub name: String,
    pub code: String,
    pub enabled: bool,
    pub bot: Option<i64>,
    pub roles: Vec<i64>,
    pub hosts: Vec<String>,
    pub meta: Value,
}

pub(crate) fn load(c: &Connection, id: i64) -> Result<Option<ScriptRow>, ApiError> {
    Ok(c.query_row(
        "SELECT id, name, code, enabled, bot_id, roles, hosts, meta FROM scripts WHERE id = ?1",
        [id],
        |r| {
            Ok(ScriptRow {
                id: r.get(0)?,
                name: r.get(1)?,
                code: r.get(2)?,
                enabled: r.get::<_, i64>(3)? != 0,
                bot: r.get(4)?,
                roles: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or_default(),
                hosts: serde_json::from_str(&r.get::<_, String>(6)?).unwrap_or_default(),
                meta: serde_json::from_str(&r.get::<_, String>(7)?).unwrap_or(json!({})),
            })
        },
    )
    .optional()?)
}

fn enabled_ids(c: &Connection) -> Vec<i64> {
    c.prepare("SELECT id FROM scripts WHERE enabled = 1 AND bot_id IS NOT NULL ORDER BY id")
        .and_then(|mut st| {
            st.query_map([], |r| r.get(0))
                .and_then(|rows| rows.collect::<rusqlite::Result<Vec<i64>>>())
        })
        .unwrap_or_default()
}

pub(crate) fn log(c: &Connection, id: i64, level: &str, event: &str, text: &str) {
    let text: String = text.chars().take(1000).collect();
    let _ = c.execute(
        "INSERT INTO script_logs (script_id, ts, level, event, text) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, now_ms(), level, event, text],
    );
    let _ = c.execute("DELETE FROM script_logs WHERE script_id = ?1 AND id <= (SELECT id FROM script_logs WHERE script_id = ?1 ORDER BY id DESC LIMIT 1 OFFSET ?2)", params![id, KEEP_LOGS]);
}

fn limits() -> Limits {
    Limits::default()
}

// ------------------------------------------------------------------ the host

/// What started a run (for `reply` and `update`).
#[derive(Clone, Default)]
struct Ctx {
    /// The interaction (commands and buttons).
    interaction: Option<i64>,
    answered: bool,
    /// The message a `message` event is about (`m:reply`).
    channel: Option<String>,
    /// Bot hops between a person's message and this run (0: a person, a timer, a command).
    depth: u8,
}

thread_local! {
    /// While a script's run writes a message: the hop count that message gets. The send
    /// path calls [`super::store::on_message`] on this same thread, which reads it.
    static WRITING: std::cell::Cell<Option<u8>> = const { std::cell::Cell::new(None) };
}

/// Set while a script writes; cleared when dropped (also on an error).
struct Writing(Option<u8>);

impl Writing {
    fn new(depth: u8) -> Writing {
        Writing(WRITING.with(|w| w.replace(Some(depth.saturating_add(1)))))
    }
}

impl Drop for Writing {
    fn drop(&mut self) {
        WRITING.with(|w| w.set(self.0));
    }
}

/// The hop count of a message being stored right now by a script's run, if it is one.
pub(crate) fn writing_depth() -> Option<u8> {
    WRITING.with(|w| w.get())
}

/// Does what a script asks, as its bot account. `dry`: a test run from the panel: nothing
/// changes, every action is written down instead.
struct RealHost {
    app: Arc<App>,
    script: ScriptRow,
    bot: AuthUser,
    ctx: Rc<RefCell<Ctx>>,
    dry: Option<Rc<RefCell<Vec<Value>>>>,
    event: &'static str,
}

impl RealHost {
    fn record(&self, what: &str, detail: Value) -> bool {
        if let Some(d) = &self.dry {
            d.borrow_mut().push(json!({"action": what, "detail": detail}));
            true
        } else {
            false
        }
    }

    fn per_minute(&self, what: &str, max: u32) -> Result<(), String> {
        if self.dry.is_some() || self.app.bots.take(&format!("script:{}:{what}", self.script.id), max) {
            Ok(())
        } else {
            Err(tx!("script.host.per_minute", max = max, what = what))
        }
    }

    fn turkish(e: ApiError) -> String {
        match e.code {
            c if c == code::NOT_MEMBER => tx!("script.host.not_member"),
            c if c == code::NOT_FOUND => tx!("script.host.not_found"),
            c if c == code::FORBIDDEN => tx!("script.host.forbidden", detail = e.msg),
            c if c == code::RATE_LIMITED => tx!("script.host.too_fast"),
            c if c == code::TOO_LARGE => tx!("script.host.too_long"),
            _ => e.msg,
        }
    }

    fn body(msg: &Value) -> Value {
        let mut p = json!({"text": msg["text"].as_str().unwrap_or("")});
        for k in ["embeds", "components", "reply_to"] {
            if !msg[k].is_null() {
                p[k] = msg[k].clone();
            }
        }
        p
    }
}

impl Host for RealHost {
    fn send(&mut self, target: &str, msg: &Value) -> Result<Value, String> {
        if !(target.starts_with('#') || target.starts_with('@')) {
            return Err(tx!("script.host.target"));
        }
        let mut p = Self::body(msg);
        p["target"] = target.into();
        if self.record("send", p.clone()) {
            return Ok(json!({"id": 0}));
        }
        self.per_minute("send", SENDS_PER_MINUTE)?;
        if target.starts_with('#') {
            let ch = db::channel_by_name(&self.app.db.lock().unwrap(), target)
                .map_err(|e| e.to_string())?
                .ok_or_else(|| tx!("script.host.no_channel", channel = target))?;
            if ch.kind == "voice" || ch.kind == "ptt" {
                return Err(tx!("script.host.voice_channel"));
            }
            store::ensure_member(&self.app, self.bot.id, ch.id).map_err(Self::turkish)?;
        }
        let depth = self.ctx.borrow().depth;
        let _writing = Writing::new(depth);
        let r = act(&self.app, &self.bot, "msg.send", &p).map_err(Self::turkish)?;
        Ok(json!({"id": r["message"]["id"], "channel": target}))
    }

    fn reply(&mut self, msg: &Value, private: bool) -> Result<Value, String> {
        let ctx = self.ctx.borrow().clone();
        match ctx.interaction {
            Some(id) => {
                let mut p = Self::body(msg);
                p["id"] = id.into();
                p["ephemeral"] = private.into();
                if self.record(if private { "reply_private" } else { "reply" }, p.clone()) {
                    return Ok(json!({}));
                }
                let what = if ctx.answered { "followup" } else { "reply" };
                let r = commands::respond_as(&self.app, &self.bot, what, &p).map_err(Self::turkish)?;
                self.ctx.borrow_mut().answered = true;
                Ok(json!({"id": r["message"]["id"]}))
            }
            None => match ctx.channel {
                Some(ch) => self.send(&ch, msg),
                None => Err(tx!("script.host.no_reply")),
            },
        }
    }

    fn update(&mut self, msg: &Value) -> Result<(), String> {
        let ctx = self.ctx.borrow().clone();
        let id = ctx.interaction.ok_or_else(|| tx!("script.host.update_buttons"))?;
        let mut p = json!({"id": id});
        for k in ["text", "embeds", "components"] {
            if !msg[k].is_null() {
                p[k] = msg[k].clone();
            }
        }
        if self.record("update", p.clone()) {
            return Ok(());
        }
        commands::respond_as(&self.app, &self.bot, "update", &p).map_err(Self::turkish)?;
        self.ctx.borrow_mut().answered = true;
        Ok(())
    }

    fn react(&mut self, message: i64, emoji: &str) -> Result<(), String> {
        if self.record("react", json!({"id": message, "emoji": emoji})) {
            return Ok(());
        }
        self.per_minute("react", SENDS_PER_MINUTE * 2)?;
        act(
            &self.app,
            &self.bot,
            "msg.react",
            &json!({"id": message, "emoji": emoji}),
        )
        .map(|_| ())
        .map_err(Self::turkish)
    }

    fn role(&mut self, user: &str, role: &str, add: bool) -> Result<(), String> {
        let app = self.app.clone();
        let c = app.db.lock().unwrap();
        let r = perms::roles(&c)
            .map_err(|e| e.to_string())?
            .into_iter()
            .find(|r| r.id.to_string() == role || commands::fold(&r.name) == commands::fold(role))
            .ok_or_else(|| tx!("script.host.no_role", role = role))?;
        if !self.script.roles.contains(&r.id) {
            return Err(tx!("script.host.role_not_allowed", role = r.name));
        }
        if r.perms & crate::community::POWERFUL != 0 || r.id == perms::EVERYONE {
            return Err(tx!("script.host.role_powerful"));
        }
        let u = db::user_by_name(&c, user)
            .map_err(|e| e.to_string())?
            .filter(|u| u.kind == "user")
            .ok_or_else(|| tx!("script.host.no_user", user = user))?;
        if perms::is_owner(&c, u.id).map_err(|e| e.to_string())? {
            return Err(tx!("script.host.owner_roles"));
        }
        drop(c);
        if self.record(
            if add { "role_add" } else { "role_remove" },
            json!({"user": u.username, "role": r.name}),
        ) {
            return Ok(());
        }
        self.per_minute("role", ROLES_PER_MINUTE)?;
        let c = app.db.lock().unwrap();
        if perms::set_user_role(&c, u.id, r.id, add).map_err(|e| e.to_string())? {
            let _ = crate::audit::log(
                &c,
                self.bot.id,
                if add { "role.give" } else { "role.take" },
                Some(&u.username),
                json!({"role": r.name, "role_id": r.id, "via": format!("betik:{}", self.script.name)}),
            );
            roles::drop_user_cache(&app, &c, u.id);
            let mut leaves = Vec::new();
            roles::refresh_access(&app, &c, &mut leaves).map_err(|e| e.msg)?;
            drop(c);
            for (room, user) in leaves {
                crate::voice::leave_room(&app, &room, user);
            }
        }
        Ok(())
    }

    fn user(&mut self, name: &str) -> Option<Value> {
        let c = self.app.db.lock().unwrap();
        let u = db::user_by_name(&c, name).ok().flatten()?;
        let roles: Vec<String> = u
            .roles
            .iter()
            .filter_map(|id| perms::role(&c, *id).ok().flatten())
            .map(|r| r.name)
            .collect();
        let joined: i64 = c
            .query_row("SELECT created FROM users WHERE id = ?1", [u.id], |r| r.get(0))
            .unwrap_or(0);
        Some(
            json!({"name": u.username, "display": if u.display_name.is_empty() { u.username.clone() } else { u.display_name.clone() }, "bot": u.kind != "user",
            "owner": u.role == "owner", "roles": roles, "joined": joined, "online": self.app.hub.is_online(u.id)}),
        )
    }

    fn store_get(&mut self, key: &str) -> Result<Option<String>, String> {
        let c = self.app.db.lock().unwrap();
        c.query_row(
            "SELECT value FROM script_kv WHERE script_id = ?1 AND key = ?2",
            params![self.script.id, key],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| e.to_string())
    }

    fn store_set(&mut self, key: &str, value: Option<&str>) -> Result<(), String> {
        if self.record(
            if value.is_some() { "store_set" } else { "store_delete" },
            json!({"key": key, "value": value}),
        ) {
            return Ok(());
        }
        let c = self.app.db.lock().unwrap();
        match value {
            Some(v) => {
                let n: i64 = c
                    .query_row(
                        "SELECT COUNT(*) FROM script_kv WHERE script_id = ?1",
                        [self.script.id],
                        |r| r.get(0),
                    )
                    .map_err(|e| e.to_string())?;
                let exists = c
                    .query_row(
                        "SELECT 1 FROM script_kv WHERE script_id = ?1 AND key = ?2",
                        params![self.script.id, key],
                        |_| Ok(()),
                    )
                    .optional()
                    .map_err(|e| e.to_string())?
                    .is_some();
                if n >= MAX_KEYS && !exists {
                    return Err(tx!("script.host.kv_max", max = MAX_KEYS));
                }
                c.execute(
                    "INSERT INTO script_kv (script_id, key, value) VALUES (?1, ?2, ?3) ON CONFLICT(script_id, key) DO UPDATE SET value = excluded.value",
                    params![self.script.id, key, v],
                )
                .map_err(|e| e.to_string())?;
            }
            None => {
                c.execute(
                    "DELETE FROM script_kv WHERE script_id = ?1 AND key = ?2",
                    params![self.script.id, key],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    fn store_keys(&mut self, prefix: &str) -> Result<Vec<String>, String> {
        let c = self.app.db.lock().unwrap();
        let mut st = c
            .prepare("SELECT key FROM script_kv WHERE script_id = ?1 ORDER BY key LIMIT 1000")
            .map_err(|e| e.to_string())?;
        let v: Vec<String> = st
            .query_map([self.script.id], |r| r.get(0))
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .filter(|k: &String| k.starts_with(prefix))
            .collect();
        Ok(v)
    }

    fn http_get(&mut self, url: &str) -> Result<(u16, String), String> {
        let u = url::Url::parse(url).map_err(|_| tx!("script.host.bad_url"))?;
        let host = u.host_str().unwrap_or("").to_lowercase();
        let allowed = self
            .script
            .hosts
            .iter()
            .any(|h| host == *h || host.ends_with(&format!(".{h}")));
        if !allowed {
            return Err(tx!("script.host.site_not_allowed", host = host));
        }
        self.per_minute("http", HTTP_PER_MINUTE)?;
        let app = self.app.clone();
        let url = url.to_string();
        let rt = tokio::runtime::Handle::try_current().map_err(|_| tx!("script.host.no_network"))?;
        let hosts = self.script.hosts.clone();
        // Redirects must stay on the allowed sites too.
        let ok = move |h: &str| hosts.iter().any(|x| h == x || h.ends_with(&format!(".{x}")));
        rt.block_on(store::fetch_text_hosts(&app, &url, 256 * 1024, &ok))
    }

    fn log(&mut self, level: &str, text: &str) {
        if let Some(d) = &self.dry {
            d.borrow_mut()
                .push(json!({"action": "log", "detail": {"level": level, "text": text}}));
            return;
        }
        log(&self.app.db.lock().unwrap(), self.script.id, level, self.event, text);
    }
}

/// A host that refuses everything (loading a script to see what it registers).
struct NullHost;

impl Host for NullHost {
    fn send(&mut self, _: &str, _: &Value) -> Result<Value, String> {
        Err(tx!("script.host.loading"))
    }
    fn reply(&mut self, _: &Value, _: bool) -> Result<Value, String> {
        Err(tx!("script.host.loading"))
    }
    fn update(&mut self, _: &Value) -> Result<(), String> {
        Err(tx!("script.host.loading"))
    }
    fn react(&mut self, _: i64, _: &str) -> Result<(), String> {
        Err(tx!("script.host.loading"))
    }
    fn role(&mut self, _: &str, _: &str, _: bool) -> Result<(), String> {
        Err(tx!("script.host.loading"))
    }
    fn user(&mut self, _: &str) -> Option<Value> {
        None
    }
    fn store_get(&mut self, _: &str) -> Result<Option<String>, String> {
        Ok(None)
    }
    fn store_set(&mut self, _: &str, _: Option<&str>) -> Result<(), String> {
        Err(tx!("script.host.loading"))
    }
    fn store_keys(&mut self, _: &str) -> Result<Vec<String>, String> {
        Ok(vec![])
    }
    fn http_get(&mut self, _: &str) -> Result<(u16, String), String> {
        Err(tx!("script.host.loading"))
    }
    fn log(&mut self, _: &str, _: &str) {}
}

/// What a script registers, or why it does not load.
pub(crate) fn inspect(code: &str) -> Result<Registration, String> {
    sandbox::register(code, Box::new(NullHost), &limits())
}

fn meta_json(r: &Registration) -> Value {
    json!({"events": r.events, "bots": r.bot_events, "commands": r.commands, "timers": r.timers})
}

// ------------------------------------------------------------------ running

fn run(
    app: &Arc<App>,
    s: &ScriptRow,
    event: Event,
    ctx: Ctx,
    dry: Option<Rc<RefCell<Vec<Value>>>>,
) -> Result<bool, String> {
    let bot = match s
        .bot
        .and_then(|b| db::user_by_id(&app.db.lock().unwrap(), b).ok().flatten())
    {
        Some(u) => AuthUser {
            id: u.id,
            username: u.username,
        },
        None => return Err(tx!("script.err.no_bot")),
    };
    let kind = event.kind();
    let ctx = Rc::new(RefCell::new(ctx));
    let host = RealHost {
        app: app.clone(),
        script: s.clone(),
        bot: bot.clone(),
        ctx: ctx.clone(),
        dry: dry.clone(),
        event: kind,
    };
    let r = sandbox::run(&s.code, &event, Box::new(host), &limits());
    // A command or click nobody answered still gets an answer (no "did not respond").
    if dry.is_none() {
        let c = ctx.borrow().clone();
        if let (Some(id), false) = (c.interaction, c.answered) {
            let what = if matches!(event, Event::Button(_)) {
                json!({"id": id})
            } else {
                json!({"id": id, "text": if r.is_err() { tx!("script.error_reply") } else { "✓".into() }, "ephemeral": true})
            };
            let _ = commands::respond_as(
                app,
                &bot,
                if matches!(event, Event::Button(_)) {
                    "update"
                } else {
                    "reply"
                },
                &what,
            );
        }
    }
    r
}

/// Runs an enabled script for an event and keeps the books (log, errors, turning off).
fn run_logged(app: &Arc<App>, sid: i64, event: Event, ctx: Ctx) {
    let Some(s) = load(&app.db.lock().unwrap(), sid).ok().flatten().filter(|s| s.enabled) else {
        return;
    };
    let kind = event.kind();
    if !app.bots.take(&format!("script:{sid}:runs"), RUNS_PER_MINUTE) {
        if app.bots.take(&format!("script:{sid}:runs-note"), 1) {
            log(
                &app.db.lock().unwrap(),
                sid,
                "warn",
                kind,
                &tx!("script.runs_limit", n = RUNS_PER_MINUTE),
            );
        }
        return;
    }
    let r = run(app, &s, event, ctx, None);
    let c = app.db.lock().unwrap();
    match r {
        Ok(true) => {
            let _ = c.execute(
                "UPDATE scripts SET errors = 0, last_run = ?2, runs = runs + 1 WHERE id = ?1",
                params![sid, now_ms()],
            );
        }
        Ok(false) => {}
        Err(e) => {
            log(&c, sid, "error", kind, &e);
            let _ = c.execute(
                "UPDATE scripts SET errors = errors + 1, last_error = ?2, last_run = ?3, runs = runs + 1 WHERE id = ?1",
                params![sid, e, now_ms()],
            );
            let errors: i64 = c
                .query_row("SELECT errors FROM scripts WHERE id = ?1", [sid], |r| r.get(0))
                .unwrap_or(0);
            if errors >= MAX_ERRORS {
                drop(c);
                let _ = set_enabled(app, sid, false, 0);
                let c = app.db.lock().unwrap();
                log(
                    &c,
                    sid,
                    "error",
                    kind,
                    &tx!("script.too_many_errors", n = MAX_ERRORS),
                );
                let _ = crate::audit::log(&c, 0, "script.auto_disable", Some(&s.name), json!({"error": e}));
            }
        }
    }
}

fn subscribed(app: &App, event: &str) -> Vec<i64> {
    let c = app.db.lock().unwrap();
    enabled_ids(&c)
        .into_iter()
        .filter(|id| {
            load(&c, *id).ok().flatten().is_some_and(|s| {
                s.meta["events"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|e| e == event))
            })
        })
        .collect()
}

/// How many bot hops away from a person a stored message is (`writing`: set when a
/// script's run wrote it), remembering when scripts wrote in each conversation.
fn chain_of(app: &App, conv: Conv, from_bot: bool, writing: Option<u8>) -> u8 {
    let mut g = app.bots.chains.lock().unwrap();
    if g.len() > 1000 {
        g.retain(|_, v| v.0.elapsed() < CHAIN_WINDOW);
    }
    match writing {
        Some(d) => {
            g.insert(conv.key(), (std::time::Instant::now(), d));
            d
        }
        None if !from_bot => 0,
        None => match g.get(&conv.key()) {
            Some((t, d)) if t.elapsed() < CHAIN_WINDOW => d.saturating_add(1),
            _ => 1,
        },
    }
}

/// May script `s` see this message? Its own bot's messages never; bots' messages only with
/// `{bots = true}`, not too deep in a chain and not too many a minute.
fn may_see(app: &App, s: &ScriptRow, event: &str, row: &db::MessageRow, from_bot: bool, depth: u8) -> bool {
    if s.bot == Some(row.from_id) {
        return false;
    }
    if !from_bot {
        return true;
    }
    let wants = s.meta["bots"].as_array().is_some_and(|a| a.iter().any(|e| e == event));
    wants && depth < MAX_CHAIN && app.bots.take(&format!("script:{}:bots:{}", s.id, row.conv.key()), BOT_EVENTS_PER_MINUTE)
}

/// A stored message (from [`super::store::on_message`], on a blocking thread): channel
/// messages go to scripts with `message`, private messages to the bot of a script with
/// `dm` (only that script: never a conversation between two people). Encrypted messages
/// cannot be read by the server and reach no script.
pub(crate) fn on_message(app: &Arc<App>, row: &db::MessageRow, from_bot: bool, writing: Option<u8>) {
    if row.deleted || db::is_encrypted(row.extra.as_ref()) {
        return;
    }
    let depth = chain_of(app, row.conv, from_bot, writing);
    match row.conv {
        Conv::Channel(ch) => {
            let ids = subscribed(app, "message");
            if ids.is_empty() {
                return;
            }
            let Some(channel) = db::channel_by_id(&app.db.lock().unwrap(), ch).ok().flatten() else {
                return;
            };
            let data = json!({"id": row.id, "channel": channel.name, "author": row.from, "text": row.text, "ts": row.ts, "thread": row.thread, "bot": from_bot});
            for id in ids {
                let Some(s) = load(&app.db.lock().unwrap(), id).ok().flatten() else { continue };
                // The script's bot is an account like any other (docs/LUA.md): a channel it
                // cannot see (a private one) sends it nothing.
                let sees = s.bot.is_some_and(|b| perms::channel(&app.db.lock().unwrap(), &channel, b).is_ok_and(|p| p & perms::VIEW != 0));
                if !sees || !may_see(app, &s, "message", row, from_bot, depth) {
                    continue;
                }
                run_logged(app, id, Event::Message(data.clone()), Ctx { channel: Some(channel.name.clone()), depth, ..Ctx::default() });
            }
        }
        Conv::Dm(dm) => {
            let script = {
                let c = app.db.lock().unwrap();
                let Ok((a, b)) = db::dm_members(&c, dm) else { return };
                let to = if a == row.from_id { b } else { a };
                let sid: Option<i64> = c
                    .query_row("SELECT id FROM scripts WHERE bot_id = ?1 AND enabled = 1", [to], |r| r.get(0))
                    .optional()
                    .ok()
                    .flatten();
                sid.and_then(|id| load(&c, id).ok().flatten())
            };
            let Some(s) = script else { return };
            if !s.meta["events"].as_array().is_some_and(|a| a.iter().any(|e| e == "dm")) || !may_see(app, &s, "dm", row, from_bot, depth) {
                return;
            }
            let back = format!("@{}", row.from);
            let data = json!({"id": row.id, "channel": back, "author": row.from, "text": row.text, "ts": row.ts, "bot": from_bot});
            run_logged(app, s.id, Event::Dm(data), Ctx { channel: Some(back), depth, ..Ctx::default() });
        }
    }
}

/// A new member.
pub(crate) fn on_join(app: &Arc<App>, user: i64) {
    let ids = subscribed(app, "join");
    if ids.is_empty() {
        return;
    }
    let Some(u) = db::user_by_id(&app.db.lock().unwrap(), user)
        .ok()
        .flatten()
        .filter(|u| u.kind == "user")
    else {
        return;
    };
    let data = json!({"name": u.username, "display": if u.display_name.is_empty() { u.username.clone() } else { u.display_name.clone() }});
    for id in ids {
        run_logged(app, id, Event::Join(data.clone()), Ctx::default());
    }
}

/// A command or click for a script's bot.
pub(crate) fn interaction(app: &Arc<App>, _me: &AuthUser, sid: i64, d: &Value) -> Result<(), ApiError> {
    let user = d["user"]["username"].as_str().unwrap_or("").to_string();
    let channel = d["channel"].as_str().unwrap_or("").to_string();
    let ctx = Ctx {
        interaction: d["id"].as_i64(),
        ..Ctx::default()
    };
    let event = if d["type"] == "component" {
        Event::Button(
            json!({"id": d["component_id"], "values": d.get("values").cloned().unwrap_or(json!([])), "user": user, "channel": channel, "message_id": d["message_id"]}),
        )
    } else {
        Event::Command(json!({"name": d["name"], "options": d["options"], "user": user, "channel": channel}))
    };
    run_logged(app, sid, event, ctx);
    Ok(())
}

/// Timers (minute job).
pub fn tick(app: &Arc<App>, minute: u64) {
    let jobs: Vec<(i64, usize)> = {
        let c = app.db.lock().unwrap();
        let mut v = Vec::new();
        for id in enabled_ids(&c) {
            if let Ok(Some(s)) = load(&c, id) {
                for (i, m) in s.meta["timers"].as_array().into_iter().flatten().enumerate() {
                    let m = m.as_u64().unwrap_or(0);
                    // Not at start-up (minute 0): a restart would run every timer.
                    if m > 0 && minute > 0 && minute.is_multiple_of(m) {
                        v.push((id, i));
                    }
                }
            }
        }
        v
    };
    if jobs.is_empty() {
        return;
    }
    for (id, i) in jobs {
        run_logged(app, id, Event::Timer(i), Ctx::default());
    }
}

// ------------------------------------------------------------------ managing (panel)

fn bot_name_for(c: &Connection, name: &str) -> Result<String, ApiError> {
    let mut base: String = commands::fold(name)
        .chars()
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '-' })
        .collect();
    base = base.trim_matches('-').chars().take(16).collect();
    if base.is_empty() {
        base = "betik".into();
    }
    let mut u = format!("betik-{base}");
    let mut n = 2;
    while db::user_by_name(c, &u)?.is_some() {
        u = format!("betik-{base}-{n}");
        n += 1;
    }
    Ok(u)
}

/// Saves a script (new: `id` None). Returns its id and, when it does not load, why.
pub(crate) fn save(
    app: &App,
    me: i64,
    id: Option<i64>,
    name: &str,
    code: &str,
    roles: &[i64],
    hosts: &[String],
) -> Result<(i64, Option<String>), ApiError> {
    let name: String = name.trim().chars().take(40).collect();
    if name.chars().count() < 2 {
        return Err(bad(tx!("script.err.name")));
    }
    if code.len() > sandbox::MAX_CODE {
        return Err(ApiError::new(
            code::TOO_LARGE,
            tx!("script.err.size", kib = sandbox::MAX_CODE / 1024),
        ));
    }
    let reg = inspect(code);
    let c = app.db.lock().unwrap();
    for r in roles {
        if !store::role_ok_for(&c, me, *r)? {
            return Err(bad(
                tx!("script.err.roles"),
            ));
        }
    }
    let hosts: Vec<String> = hosts
        .iter()
        .filter_map(|h| crate::community::directory::clean_host(h))
        .take(20)
        .collect();
    let now = now_ms();
    let meta = reg.as_ref().map(meta_json).unwrap_or(json!({}));
    let id = match id {
        Some(id) => {
            let old = load(&c, id)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("script.err.not_found")))?;
            if c.query_row(
                "SELECT 1 FROM scripts WHERE name = ?1 AND id != ?2",
                params![name, id],
                |_| Ok(()),
            )
            .optional()?
            .is_some()
            {
                return Err(ApiError::new(code::CONFLICT, tx!("script.err.exists")));
            }
            c.execute(
                "UPDATE scripts SET name = ?2, code = ?3, roles = ?4, hosts = ?5, meta = ?6, updated = ?7, updated_by = ?8, errors = 0, last_error = ?9 WHERE id = ?1",
                params![id, name, code, json!(roles).to_string(), json!(hosts).to_string(), meta.to_string(), now, me, reg.as_ref().err()],
            )?;
            if let Some(b) = old.bot {
                c.execute(
                    // Unless the owner gave the bot a name of its own.
                    "UPDATE users SET display_name = ?2 WHERE id = ?1 AND display_name = ?3",
                    params![b, name.chars().take(40).collect::<String>(), old.name.chars().take(40).collect::<String>()],
                )?;
            }
            crate::audit::log(&c, me, "script.update", Some(&name), json!({"bytes": code.len()}))?;
            id
        }
        None => {
            let n: i64 = c.query_row("SELECT COUNT(*) FROM scripts", [], |r| r.get(0))?;
            if n >= MAX_SCRIPTS {
                return Err(ApiError::new(
                    code::TOO_LARGE,
                    tx!("script.err.max", max = MAX_SCRIPTS),
                ));
            }
            if c.query_row("SELECT 1 FROM scripts WHERE name = ?1", [&name], |_| Ok(()))
                .optional()?
                .is_some()
            {
                return Err(ApiError::new(code::CONFLICT, tx!("script.err.exists")));
            }
            let username = bot_name_for(&c, &name)?;
            let bot = db::insert_bot(&c, &username, &name, "bot", now)?;
            c.execute(
                "UPDATE users SET about = ?2 WHERE id = ?1",
                params![bot, tx!("script.bot_about")],
            )?;
            store::set_scopes(
                &c,
                bot,
                &SCRIPT_SCOPES.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
                &[],
            )?;
            c.execute(
                "INSERT INTO scripts (name, code, enabled, bot_id, roles, hosts, meta, created, updated, updated_by, last_error) VALUES (?1, ?2, 0, ?3, ?4, ?5, ?6, ?7, ?7, ?8, ?9)",
                params![name, code, bot, json!(roles).to_string(), json!(hosts).to_string(), meta.to_string(), now, me, reg.as_ref().err()],
            )?;
            let id = c.last_insert_rowid();
            crate::audit::log(&c, me, "script.create", Some(&name), json!({"bytes": code.len()}))?;
            id
        }
    };
    let enabled = load(&c, id)?.is_some_and(|s| s.enabled);
    drop(c);
    match &reg {
        Ok(r) if enabled => {
            if let Some(b) = load(&app.db.lock().unwrap(), id)?.and_then(|s| s.bot) {
                commands::register_specs(app, b, &r.commands, true)
                    .map_err(|e| bad(tx!("script.err.commands", detail = e.msg)))?;
            }
        }
        Err(_) if enabled => {
            set_enabled(app, id, false, me)?;
        }
        _ => {}
    }
    app.bots.reload();
    Ok((id, reg.err()))
}

/// Turns a script on (its commands appear) or off.
pub(crate) fn set_enabled(app: &App, id: i64, on: bool, me: i64) -> Result<(), ApiError> {
    let s = load(&app.db.lock().unwrap(), id)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("script.err.not_found")))?;
    let bot = s
        .bot
        .ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("script.err.no_bot_short")))?;
    if on {
        let reg = inspect(&s.code).map_err(|e| bad(tx!("script.err.load", e = e.to_string())))?;
        {
            let c = app.db.lock().unwrap();
            c.execute(
                "UPDATE scripts SET enabled = 1, errors = 0, meta = ?2, last_error = NULL WHERE id = ?1",
                params![id, meta_json(&reg).to_string()],
            )?;
        }
        app.bots.reload();
        if let Err(e) = commands::register_specs(app, bot, &reg.commands, true) {
            app.db
                .lock()
                .unwrap()
                .execute("UPDATE scripts SET enabled = 0 WHERE id = ?1", [id])?;
            app.bots.reload();
            return Err(bad(tx!("script.err.commands", detail = e.msg)));
        }
    } else {
        let c = app.db.lock().unwrap();
        c.execute("UPDATE scripts SET enabled = 0 WHERE id = ?1", [id])?;
        c.execute("DELETE FROM bot_commands WHERE bot_id = ?1", [bot])?;
        drop(c);
        app.bots.reload();
        app.hub.send_all(&event("commands.changed", json!({})));
    }
    let c = app.db.lock().unwrap();
    if me != 0 {
        crate::audit::log(
            &c,
            me,
            if on { "script.enable" } else { "script.disable" },
            Some(&s.name),
            json!({}),
        )?;
    }
    log(
        &c,
        id,
        "info",
        "",
        &if on { tx!("script.on") } else { tx!("script.off") },
    );
    Ok(())
}

/// Deletes a script, its bot account, storage and logs.
pub(crate) fn delete(app: &App, id: i64, me: i64) -> Result<(), ApiError> {
    let c = app.db.lock().unwrap();
    let s = load(&c, id)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("script.err.not_found")))?;
    let sessions = s
        .bot
        .map(|b| db::session_ids(&c, b).unwrap_or_default())
        .unwrap_or_default();
    c.execute("DELETE FROM scripts WHERE id = ?1", [id])?;
    if let Some(b) = s.bot {
        c.execute("DELETE FROM users WHERE id = ?1 AND kind = 'bot'", [b])?;
    }
    crate::audit::log(&c, me, "script.delete", Some(&s.name), json!({}))?;
    drop(c);
    app.hub.close_sessions(&sessions);
    app.bots.reload();
    app.hub.send_all(&event("commands.changed", json!({})));
    Ok(())
}

/// A test run from the panel: the event is made up, nothing changes; what the script would
/// do and log comes back.
pub(crate) fn test_run(
    app: &Arc<App>,
    id: i64,
    code: Option<&str>,
    kind: &str,
    sample: &Value,
    me: &str,
) -> Result<Value, ApiError> {
    let mut s = load(&app.db.lock().unwrap(), id)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("script.err.not_found")))?;
    if let Some(c) = code {
        s.code = c.to_string();
    }
    let reg = match inspect(&s.code) {
        Ok(r) => r,
        Err(e) => return Ok(json!({"ok": false, "error": e, "actions": [], "registration": null})),
    };
    let channel = sample["channel"]
        .as_str()
        .filter(|x| x.starts_with('#'))
        .unwrap_or("#genel")
        .to_string();
    let user = sample["user"]
        .as_str()
        .filter(|x| !x.is_empty())
        .unwrap_or(me)
        .to_string();
    let (event, ctx) = match kind {
        "message" => (
            Event::Message(
                json!({"id": 0, "channel": channel, "author": user, "text": sample["text"].as_str().unwrap_or("selam"), "ts": now_ms(), "bot": sample["bot"].as_bool().unwrap_or(false)}),
            ),
            Ctx {
                channel: Some(channel.clone()),
                ..Ctx::default()
            },
        ),
        "dm" => {
            let back = format!("@{user}");
            (
                Event::Dm(json!({"id": 0, "channel": back, "author": user, "text": sample["text"].as_str().unwrap_or("selam"), "ts": now_ms(), "bot": sample["bot"].as_bool().unwrap_or(false)})),
                Ctx { channel: Some(back), ..Ctx::default() },
            )
        }
        "join" => (Event::Join(json!({"name": user, "display": user})), Ctx::default()),
        "command" => {
            let name = sample["command"]
                .as_str()
                .map(str::to_string)
                .or_else(|| {
                    reg.commands
                        .first()
                        .and_then(|c| c["name"].as_str())
                        .map(str::to_string)
                })
                .unwrap_or_default();
            (
                Event::Command(
                    json!({"name": name, "options": sample.get("options").cloned().unwrap_or(json!({})), "user": user, "channel": channel}),
                ),
                Ctx {
                    interaction: Some(0),
                    ..Ctx::default()
                },
            )
        }
        "button" => (
            Event::Button(
                json!({"id": sample["button"].as_str().unwrap_or(""), "values": [], "user": user, "channel": channel, "message_id": 0}),
            ),
            Ctx {
                interaction: Some(0),
                ..Ctx::default()
            },
        ),
        "timer" => (
            Event::Timer(sample["timer"].as_u64().unwrap_or(0) as usize),
            Ctx::default(),
        ),
        _ => return Err(bad(tx!("script.err.event_kind"))),
    };
    let actions = Rc::new(RefCell::new(Vec::new()));
    let t0 = std::time::Instant::now();
    let r = run(app, &s, event, ctx, Some(actions.clone()));
    let ms = t0.elapsed().as_millis() as i64;
    let list = actions.borrow().clone();
    Ok(match r {
        Ok(ran) => json!({"ok": true, "ran": ran, "actions": list, "ms": ms, "registration": meta_json(&reg)}),
        Err(e) => json!({"ok": false, "error": e, "actions": list, "ms": ms, "registration": meta_json(&reg)}),
    })
}
