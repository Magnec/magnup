//! `magnup/1` request handling. One `Conn` per WebSocket.

use crate::perms;
use rusqlite::OptionalExtension;

#[path = "api_roles.rs"]
mod roles;
#[path = "api_mod.rs"]
mod moderation;
#[path = "api_account.rs"]
pub mod account;
#[path = "api_later.rs"]
pub(crate) mod later;
#[path = "api_push.rs"]
pub mod push;
#[path = "api_e2ee.rs"]
pub mod e2ee;
#[path = "api_e2ee_ch.rs"]
pub(crate) mod e2ee_ch;
#[path = "api_inbox.rs"]
pub(crate) mod inbox;
#[path = "api_events.rs"]
pub(crate) mod events;
#[path = "api_radio.rs"]
mod radio;
#[path = "api_games.rs"]
pub mod games_api;
#[path = "api_commands.rs"]
pub mod commands;
#[path = "api_privacy.rs"]
pub(crate) mod privacy;
#[path = "api_community.rs"]
pub mod community_api;
#[path = "api_tourney.rs"]
pub mod tourney_api;
#[path = "api_store.rs"]
pub mod store;
#[path = "api_scripts.rs"]
pub mod scripts_api;
#[path = "api_purge.rs"]
mod purge;
#[path = "api_nearby.rs"]
pub mod nearby;
#[path = "api_safety.rs"]
pub(crate) mod safety;
#[path = "api_ptt.rs"]
pub mod ptt;
#[path = "api_guests.rs"]
pub(crate) mod guests;
#[path = "api_channels.rs"]
pub(crate) mod public_ch;
#[path = "api_saved.rs"]
mod saved;
#[path = "api_media.rs"]
mod media;
#[path = "api_support.rs"]
pub mod support;
#[path = "api_bridges.rs"]
pub mod bridges;
use crate::db::{self, CachedQuery, Conv};
use crate::hub::event;
use crate::util::{self, now_ms};
use crate::App;
use magnup_proto::{self as proto, code, role_rank};
use rusqlite::Connection;
use std::sync::Arc;
use serde_json::{json, Value};
use std::time::Instant;

// ------------------------------------------------------------------ errors

#[derive(Debug)]
pub struct ApiError {
    pub code: &'static str,
    pub msg: String,
}

impl ApiError {
    pub fn new(code: &'static str, msg: impl Into<String>) -> ApiError {
        ApiError { code, msg: msg.into() }
    }
}

impl From<rusqlite::Error> for ApiError {
    fn from(e: rusqlite::Error) -> ApiError {
        tracing::error!("veritabanı hatası: {e}");
        ApiError::new(code::INTERNAL, tx!("error.internal"))
    }
}

pub type R = Result<Value, ApiError>;

fn bad(msg: impl Into<String>) -> ApiError {
    ApiError::new(code::BAD_REQUEST, msg)
}

fn s<'a>(p: &'a Value, key: &str) -> Result<&'a str, ApiError> {
    p.get(key).and_then(Value::as_str).ok_or_else(|| bad(tx!("error.field_required", key = key)))
}

fn os<'a>(p: &'a Value, key: &str) -> Option<&'a str> {
    p.get(key).and_then(Value::as_str)
}

fn i(p: &Value, key: &str) -> Result<i64, ApiError> {
    p.get(key).and_then(Value::as_i64).ok_or_else(|| bad(tx!("error.field_required", key = key)))
}

// ------------------------------------------------------------------ rate limits

pub struct Bucket {
    tokens: f64,
    rate: f64,
    cap: f64,
    last: Instant,
}

impl Bucket {
    pub fn new(rate: u32, cap: u32) -> Bucket {
        Bucket { tokens: cap as f64, rate: rate as f64, cap: cap as f64, last: Instant::now() }
    }

    pub fn take(&mut self) -> bool {
        let now = Instant::now();
        self.tokens = (self.tokens + now.duration_since(self.last).as_secs_f64() * self.rate).min(self.cap);
        self.last = now;
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

// ------------------------------------------------------------------ connection

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub id: i64,
    pub username: String,
}

pub struct Conn {
    pub id: u64,
    pub hello: bool,
    pub user: Option<AuthUser>,
    pub session: Option<i64>,
    requests: Bucket,
    messages: Bucket,
    searches: Bucket,
    fun: Bucket,
    /// `command.run` and `interaction.click` (karar 0047).
    commands: Bucket,
    failures: u32,
    send_ready: bool,
    /// A game's web page (logged in with a ticket) may only use this table.
    pub game_only: Option<i64>,
    /// Came in on /ws/game: only a game ticket logs it in.
    pub game_page: bool,
    /// The client's address, stored with its session (shown in the panel).
    pub ip: Option<String>,
    /// A new account: greet it after `ready` (karar 0048).
    greet: bool,
    /// The language this connection asked for in `hello` or `auth.*` (BCP 47).
    pub locale: Option<String>,
    /// The catalogue texts are rendered with (docs/COK-DIL.md §4).
    pub lang: crate::i18n::Lang,
    /// Set by `voice.offer`: once its reply is queued, the SFU may send its own offers.
    pub(crate) voice_replied: Option<i64>,
    /// A guest logged in here (karar 0064): every request goes through `guests::gate`.
    guest: bool,
    /// A guest who waits on this connection to be let in.
    waiting: Option<i64>,
}

impl Conn {
    pub fn new(id: u64, limits: &crate::config::Limits) -> Conn {
        Conn {
            id,
            hello: false,
            user: None,
            session: None,
            requests: Bucket::new(limits.requests_per_second, limits.burst),
            messages: Bucket::new(limits.messages_per_second, limits.messages_per_second * 2),
            searches: Bucket::new(2, 6),
            fun: Bucket::new(1, 2),
            commands: Bucket::new(5, 25),
            failures: 0,
            send_ready: false,
            game_only: None,
            game_page: false,
            ip: None,
            greet: false,
            locale: None,
            lang: crate::i18n::DEFAULT,
            voice_replied: None,
            guest: false,
            waiting: None,
        }
    }

    fn me(&self) -> Result<&AuthUser, ApiError> {
        self.user.as_ref().ok_or_else(|| ApiError::new(code::UNAUTHORIZED, tx!("error.login_first")))
    }
}

/// Handles one text frame from the client.
pub async fn handle_frame(app: &Arc<App>, conn: &mut Conn, text: &str) {
    let req: proto::Request = match serde_json::from_str(text) {
        Ok(r) => r,
        Err(e) => {
            let reply = json!({"re": 0, "ok": false, "err": error_json(&ApiError::new(code::BAD_REQUEST, crate::tx!("error.bad_frame", detail = e.to_string())))});
            app.hub.send_conn(conn.id, &reply.to_string());
            return;
        }
    };
    // Nobody may send a deferred text (crate::i18n) for the server to render: its marker
    // characters are removed, whether sent raw or as `\uFDD0` escapes.
    let mut req = req;
    if crate::i18n::may_hold_marker(text) {
        crate::i18n::sanitize_value(&mut req.p);
    }
    // The support centre's assistant waits for a model: its answer comes from a task of its
    // own, or everything else on this connection would wait with it.
    if support::ai::waits(&req.m) && conn.hello && conn.game_only.is_none() && !conn.guest && conn.requests.take() {
        if let Ok(me) = conn.me().cloned() {
            let (app, id, to) = (app.clone(), req.id, conn.id);
            tokio::spawn(async move {
                let r = match store::check_scope(&app, &me, &req.m, &req.p) {
                    Ok(()) => support::ai::handle(&app, &me, &req.m, &req.p).await,
                    Err(e) => Err(e),
                };
                if let Some(id) = id {
                    let reply = match r {
                        Ok(r) => json!({"re": id, "ok": true, "r": r}),
                        Err(e) => json!({"re": id, "ok": false, "err": error_json(&e)}),
                    };
                    app.hub.send_conn(to, &reply.to_string());
                }
            });
            return;
        }
    }
    let result = if !conn.requests.take() {
        Err(ApiError::new(code::RATE_LIMITED, tx!("error.slow_down")))
    } else {
        dispatch(app, conn, &req.m, &req.p).await
    };
    if let Some(id) = req.id {
        let reply = match result {
            Ok(r) => json!({"re": id, "ok": true, "r": r}),
            Err(e) => json!({"re": id, "ok": false, "err": error_json(&e)}),
        };
        app.hub.send_conn(conn.id, &reply.to_string());
    }
    if let Some(u) = conn.voice_replied.take() {
        crate::voice::replied(app, u);
    }
    if conn.send_ready {
        conn.send_ready = false;
        if let Some(u) = conn.user.clone() {
            // The biggest piece of database work a client asks for: off the async threads.
            let a = app.clone();
            let session = conn.session;
            let r = tokio::task::spawn_blocking(move || ready_payload(&a, u.id, session)).await.unwrap_or_else(|_| Err(ApiError::new(code::INTERNAL, "ready")));
            // Events held since login follow `ready` (PROTOCOL §3.3).
            match r {
                Ok(mut d) => {
                    d["user"]["locale"] = json!(db::user_locale(&app.db.lock().unwrap(), u.id).ok().flatten());
                    app.hub.release(conn.id, Some(&event("ready", d)))
                }
                Err(e) => {
                    tracing::error!("ready oluşturulamadı: {}", crate::i18n::render_text(&e.msg, crate::i18n::DEFAULT));
                    app.hub.release(conn.id, None);
                }
            }
        }
    }
    if std::mem::take(&mut conn.greet) {
        if let Some(u) = conn.user.clone() {
            community_api::on_new_member(app, u.id);
            store::on_join(app, u.id);
        }
    }
}

/// An error as the protocol sends it: `msg` (a deferred text, rendered in the connection's
/// language when the frame is sent) and, when the message comes from the catalogue, its
/// `key` and `args` (docs/COK-DIL.md §4).
pub fn error_json(e: &ApiError) -> Value {
    let mut v = json!({"code": e.code, "msg": e.msg});
    if let Some((key, args)) = crate::i18n::decode(&e.msg) {
        v["key"] = key.into();
        v["args"] = args.unwrap_or_else(|| json!({}));
    }
    v
}

/// Takes `locale` from `hello` / `auth.*` and works out the connection's language: what it
/// asked for, else the account's, else the server default (bots: English, their API is
/// documented in English).
fn choose_lang(app: &App, conn: &mut Conn, user: Option<&db::UserRow>) {
    let stored = user.and_then(|u| db::user_locale(&app.db.lock().unwrap(), u.id).ok().flatten());
    let tag = conn.locale.clone().or(stored);
    conn.lang = match (tag, user) {
        (Some(t), _) => crate::i18n::Lang::from_tag(&t),
        (None, Some(u)) if u.kind != "user" => crate::i18n::EN,
        _ => crate::i18n::DEFAULT,
    };
    app.hub.set_lang(conn.id, conn.lang);
}

/// `account.update {locale}`: the account's language, and this connection's.
fn account_update(app: &App, conn: &mut Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let mut out = json!({});
    if let Some(v) = p.get("locale") {
        let tag = match v {
            Value::Null => None,
            Value::String(t) if t.is_empty() => None,
            Value::String(t) => Some(crate::i18n::normalize_tag(t).ok_or_else(|| bad(crate::tx!("error.bad_locale")))?),
            _ => return Err(bad(crate::tx!("error.bad_locale"))),
        };
        db::set_user_locale(&app.db.lock().unwrap(), me.id, tag.as_deref())?;
        conn.locale = tag.clone();
        conn.lang = tag.as_deref().map(crate::i18n::Lang::from_tag).unwrap_or(crate::i18n::DEFAULT);
        app.hub.set_lang(conn.id, conn.lang);
        out["locale"] = json!(tag);
        app.hub.send_user(me.id, &event("account.updated", out.clone()), None);
    }
    Ok(out)
}

fn take_locale(conn: &mut Conn, p: &Value) {
    if let Some(t) = os(p, "locale").and_then(crate::i18n::normalize_tag) {
        conn.lang = crate::i18n::Lang::from_tag(&t);
        conn.locale = Some(t);
    }
}

async fn dispatch(app: &Arc<App>, conn: &mut Conn, m: &str, p: &Value) -> R {
    if m == "hello" {
        take_locale(conn, p);
        app.hub.set_lang(conn.id, conn.lang);
        let proto_name = os(p, "protocol").unwrap_or("");
        if proto_name != proto::PROTOCOL {
            return Err(bad(tx!("error.unsupported_protocol", given = proto_name, supported = proto::PROTOCOL)));
        }
        conn.hello = true;
        return Ok(json!({"server": app.info()}));
    }
    // A heartbeat for browsers, which never see the server's WebSocket pings.
    if m == "ping" {
        return Ok(json!({}));
    }
    if !conn.hello {
        return Err(bad(tx!("error.hello_first")));
    }
    if let Some(rest) = m.strip_prefix("auth.") {
        // A game page, or a connection that logged in with a game ticket: nothing else.
        if (conn.game_page || conn.game_only.is_some()) && rest != "game" {
            return Err(ApiError::new(code::FORBIDDEN, tx!("error.game_page_ticket_only")));
        }
        take_locale(conn, p);
        app.hub.set_lang(conn.id, conn.lang);
        return auth(app, conn, rest, p).await;
    }
    let me_auth = conn.me()?.clone();
    if conn.guest {
        guests::gate(app, &me_auth, m, p)?;
    }
    // Bot tokens may be limited to some scopes (karar 0048 §F).
    store::check_scope(app, &me_auth, m, p)?;
    if let Some(tid) = conn.game_only {
        // A game page: its own table and nothing else.
        if !matches!(m, "game.get" | "game.move" | "game.leave" | "game.kinds") || (m != "game.kinds" && p.get("id").and_then(Value::as_i64) != Some(tid)) {
            return Err(ApiError::new(code::FORBIDDEN, tx!("error.game_page_own_table")));
        }
    }
    match m {
        "channel.list" => channel_list(app, conn),
        "channel.join" => channel_join(app, conn, p),
        "channel.part" => channel_part(app, conn, p),
        // 4.2: public channels for everyone, hiding one, saved messages, the media tab.
        "channel.hide" => public_ch::hide(app, conn, p),
        _ if m.starts_with("saved.") => saved::handle(app, conn, m, p),
        // The support centre (5.0, karar 0062). Replies share the message rate limit.
        "support.msg.send" | "support.conv.ask" if !conn.messages.take() => Err(ApiError::new(code::RATE_LIMITED, tx!("error.sending_too_fast"))),
        _ if m.starts_with("support.") => support::handle(app, conn, m, p),
        _ if m.starts_with("bridge.") => bridges::handle(app, conn, m, p),
        "media.list" => media::list(app, conn, p),
        "channel.topic" => channel_topic(app, conn, p),
        "channel.role" => channel_role(app, conn, p),
        "channel.vip" => channel_vip(app, conn, p),
        "channel.kick" => channel_kick(app, conn, p, false),
        "channel.ban" => channel_kick(app, conn, p, true),
        "channel.unban" => channel_unban(app, conn, p),
        "channel.bans" => channel_bans(app, conn, p),
        "channel.mute" => channel_mute(app, conn, p),
        // Toplu mesaj silme (karar 0050 §L).
        "channel.purge.preview" => purge::preview(app, conn, p),
        "channel.purge" => purge::purge(app, conn, p).await,
        "msg.send" => {
            if !conn.messages.take() {
                return Err(ApiError::new(code::RATE_LIMITED, tx!("error.sending_too_fast")));
            }
            msg_send(app, conn, p)
        }
        "msg.edit" => msg_edit(app, conn, p),
        "msg.delete" => msg_delete(app, conn, p),
        "msg.react" => msg_react(app, conn, p, true),
        "msg.unreact" => msg_react(app, conn, p, false),
        "msg.history" => msg_history(app, conn, p),
        "msg.vote" => msg_vote(app, conn, p),
        "msg.schedule" | "msg.scheduled" | "msg.scheduled.cancel" | "msg.scheduled.edit" | "msg.remind" | "msg.reminders" | "msg.reminder.cancel" => {
            later::handle(app, conn, m, p)
        }
        _ if commands::handles(m) => commands::handle(app, conn, m, p),
        _ if community_api::handles(m) => community_api::handle(app, conn, m, p),
        "msg.pin" => msg_pin(app, conn, p, true),
        "msg.unpin" => msg_pin(app, conn, p, false),
        "msg.pins" => msg_pins(app, conn, p),
        "inbox.search" if !conn.searches.take() => Err(ApiError::new(code::RATE_LIMITED, tx!("error.searching_too_fast"))),
        _ if m.starts_with("inbox.") => inbox::handle(app, conn, m, p),
        "conv.settings" | "conv.disappear" | "e2ee.repair" | "e2ee.resend" => privacy::handle(app, conn, m, p),
        "e2ee.setup" => e2ee::setup(app, conn, p).await,
        _ if e2ee_ch::handles(m) => e2ee_ch::handle(app, conn, m, p),
        _ if m.starts_with("e2ee.") => e2ee::handle(app, conn, m, p),
        _ if m.starts_with("game.") => games_api::handle(app, conn, m, p),
        _ if m.starts_with("tourney.") => tourney_api::handle(app, conn, m, p),
        "event.list" | "event.create" | "event.update" | "event.cancel" | "event.delete" | "event.rsvp" => events::handle(app, conn, m, p),
        "emoji.list" => Ok(json!({ "emoji": emoji_proto(app, &app.db.lock().unwrap())? })),
        "msg.search" => {
            if !conn.searches.take() {
                return Err(ApiError::new(code::RATE_LIMITED, tx!("error.searching_too_fast")));
            }
            msg_search(app, conn, p)
        }
        "typing" => typing(app, conn, p),
        "fun.send" => fun_send(app, conn, p),
        "read.mark" => read_mark(app, conn, p),
        "presence.set" => presence_set(app, conn, p),
        "profile.get" if conn.guest => {
            let u = user_arg(&app.db.lock().unwrap(), p)?;
            let about = crate::guests::get(&app.db.lock().unwrap(), conn.me()?.id)?.is_some_and(|x| x.can(crate::guests::CARDS));
            Ok(json!({"user": guests::card_with(&u, &app.public_url(), about), "presence": {"user": u.username, "status": "offline", "message": null}}))
        }
        "profile.get" => profile_get(app, p),
        "profile.set" => profile_set(app, conn, p),
        "user.block" | "user.unblock" => user_block(app, conn, m == "user.block", p),
        "privacy.set" => privacy_set(app, conn, p),
        "invite.create" => invite_create(app, conn, p),
        "invite.list" => invite_list(app, conn),
        "invite.revoke" => invite_revoke(app, conn, p),
        "role.list" | "role.create" | "role.update" | "role.delete" | "role.reorder" | "role.assign" | "channel.perms"
        | "channel.perms.set" | "category.perms" | "category.perms.set" | "category.create" | "category.update"
        | "category.delete" | "channel.reorder" | "channel.update" | "channel.delete" => {
            if m != "role.list" && m != "channel.perms" && m != "category.perms" {
                account::check_admin_policy(app, &app.db.lock().unwrap(), conn.me()?.id)?;
            }
            roles::handle(app, conn, m, p)
        }
        "audit.list" => audit_list(app, conn, p),
        "account.update" => account_update(app, conn, p),
        _ if m.starts_with("account.") => account::handle(app, conn, m, p).await,
        "push.register" | "push.unregister" | "push.status" | "push.vapid" => push::handle(app, conn, m, p),
        "report.create" | "report.list" | "report.resolve" | "server.rules" | "server.rules.accept" | "server.safety" => {
            moderation::handle(app, conn, m, p)
        }
        _ if m.starts_with("voice.") => crate::voice::handle(app, conn, m, p).await,
        _ if m.starts_with("radio.") => radio::handle(app, conn, m, p).await,
        // Yakındakiler and Güvendeyim (karar 0051 §A).
        _ if m.starts_with("nearby.") => nearby::handle(app, conn, m, p),
        _ if m.starts_with("safety.") => safety::handle(app, conn, m, p),
        _ if m.starts_with("ptt.") => ptt::handle(app, conn, m, p),
        _ if m.starts_with("guest.") => guests::handle(app, conn, m, p),
        _ if m.starts_with("call.") => crate::voice::call(app, conn, m, p).await,
        _ => Err(bad(tx!("error.unknown_method", method = m))),
    }
}

/// What `safety` says for `user` (the panel tells people when the welcome flow changes).
pub fn safety_for(app: &App, c: &Connection, user: i64) -> R {
    moderation::safety_json(app, c, user)
}

/// Runs one method as `user` without a connection (the admin panel). Returns (code, message) on error.
pub async fn call_as(app: &Arc<App>, user: &db::UserRow, m: &str, p: &Value) -> Result<Value, (String, String)> {
    let mut conn = Conn::new(0, &app.cfg.limits);
    conn.hello = true;
    conn.user = Some(AuthUser { id: user.id, username: user.username.clone() });
    dispatch(app, &mut conn, m, p).await.map_err(|e| (e.code.to_string(), e.msg))
}

/// For the benchmark (`examples/perf.rs`): builds the `ready` payload for `user`.
#[doc(hidden)]
pub fn ready_for_bench(app: &App, user: i64) -> bool {
    ready_payload(app, user, None).is_ok()
}

/// For tests: what `radio.now` answers for a station for the next 15 seconds.
#[doc(hidden)]
pub fn seed_radio_now(id: &str, v: Value) {
    radio::seed_now(id, v);
}

/// Everything that falls due this minute: scheduled messages, reminders, polls, deletions.
pub fn run_due(app: &Arc<App>) {
    account::run_deletions(app);
    later::run_due(app);
    events::run_due(app);
    commands::run_due(app);
    privacy::run_due(app);
    guests::run_due(app);
}

/// Called when the WebSocket closes.
pub fn disconnect(app: &Arc<App>, conn: &mut Conn) {
    guests::gone(app, conn);
    if conn.game_only.is_some() {
        app.hub.unbind(conn.id, true);
        return;
    }
    // Closed because the session was revoked (logout elsewhere, password reset,
    // suspension, deletion): calls and voice rooms are left at once, no waiting for a
    // resume.
    let revoked = app.hub.revoked(conn.id);
    if let Some(u) = conn.user.clone() {
        if !revoked {
            // The participant waits for the same session to come back (karar 0053 §B.2).
            crate::voice::detach_all(app, u.id, conn.id);
        }
        ptt::on_disconnect(app, conn.id);
    }
    let offline = app.hub.unbind(conn.id, true);
    if revoked {
        if let Some(u) = conn.user.clone() {
            crate::voice::leave_all(app, u.id, conn.id);
        }
    }
    if let Some(user) = offline {
        broadcast_presence(app, user);
    }
}

// ------------------------------------------------------------------ auth

const CODE_TTL_MS: i64 = 30 * 60 * 1000;

fn hash_password(password: &str) -> String {
    use argon2::password_hash::{PasswordHasher, SaltString};
    use rand::Rng;
    let salt_bytes: [u8; 16] = rand::rng().random();
    let salt = SaltString::encode_b64(&salt_bytes).expect("salt");
    argon2::Argon2::default().hash_password(password.as_bytes(), &salt).expect("argon2").to_string()
}

fn verify_password(password: &str, hash: &str) -> bool {
    use argon2::password_hash::{PasswordHash, PasswordVerifier};
    PasswordHash::new(hash)
        .map(|h| argon2::Argon2::default().verify_password(password.as_bytes(), &h).is_ok())
        .unwrap_or(false)
}

/// Exposed for the admin panel.
pub fn verify_password_for_cli(password: &str, hash: &str) -> bool {
    verify_password(password, hash)
}

/// Exposed for the admin CLI.
pub fn hash_password_for_cli(password: &str) -> String {
    hash_password(password)
}

fn check_password_rules(pw: &str) -> Result<(), ApiError> {
    let n = pw.chars().count();
    if n < 8 {
        return Err(bad(tx!("error.password_short")));
    }
    if n > 256 {
        return Err(bad(tx!("error.password_long")));
    }
    Ok(())
}

pub(crate) fn dummy_hash() -> String {
    static DUMMY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    DUMMY.get_or_init(|| hash_password("magnup-dummy-password")).clone()
}

/// Password hashing takes about 20 MiB and a core for a moment: only a few run at once,
/// so a flood of logins from many connections cannot exhaust the server's memory.
fn hashing() -> &'static tokio::sync::Semaphore {
    static SEM: std::sync::OnceLock<tokio::sync::Semaphore> = std::sync::OnceLock::new();
    SEM.get_or_init(|| tokio::sync::Semaphore::new(std::thread::available_parallelism().map(|n| n.get() * 2).unwrap_or(4).max(2)))
}

pub(crate) async fn slow_password(password: String, hash: String) -> bool {
    let Ok(_permit) = hashing().acquire().await else { return false };
    tokio::task::spawn_blocking(move || verify_password(&password, &hash)).await.unwrap_or(false)
}

pub(crate) async fn slow_hash(password: String) -> String {
    let _permit = hashing().acquire().await.expect("semaphore is never closed");
    tokio::task::spawn_blocking(move || hash_password(&password)).await.expect("hash task")
}

/// Wrong passwords from one address: after this many in [`FAIL_WINDOW_MS`] logins from it
/// are refused for a while (the app and the panel count together).
pub(crate) const PW_FAILS_PER_IP: usize = 20;
/// Wrong two-step codes (or passwords asked again inside the app) for one account.
pub(crate) const CODE_FAILS_PER_ACCOUNT: usize = 10;
pub(crate) const FAIL_WINDOW_MS: i64 = 15 * 60_000;

/// Wrong e-mailed codes (password reset, e-mail check) for one account in a day, across
/// every new code: with [`CODE_FAILS_PER_ACCOUNT`] per [`FAIL_WINDOW_MS`] this keeps a
/// six-digit code out of reach of guessing over weeks.
pub(crate) const MAIL_CODE_FAILS_PER_DAY: usize = 30;
const DAY_MS: i64 = 86_400_000;

/// The throttle key for wrong passwords from an address (IPv6: its /64, [`util::addr_key`]).
pub(crate) fn login_ip_key(ip: Option<&str>) -> String {
    format!("pw-ip:{}", ip.map(util::addr_key).unwrap_or_else(|| "?".into()))
}

/// May `user` try another e-mailed code (from `ip`)? Wrong codes count per account (in a
/// short window and in a day, whichever code they were for) and per address together with
/// wrong passwords.
fn mail_code_blocked(app: &App, ip: Option<&str>, user: Option<i64>) -> bool {
    login_ip_blocked(app, ip)
        || user.is_some_and(|u| {
            app.throttle.blocked(&format!("mailcode:{u}"), CODE_FAILS_PER_ACCOUNT, FAIL_WINDOW_MS)
                || app.throttle.blocked(&format!("mailcode-day:{u}"), MAIL_CODE_FAILS_PER_DAY, DAY_MS)
        })
}

fn mail_code_failed(app: &App, ip: Option<&str>, user: Option<i64>) {
    app.throttle.fail(&login_ip_key(ip));
    if let Some(u) = user {
        app.throttle.fail(&format!("mailcode:{u}"));
        app.throttle.fail(&format!("mailcode-day:{u}"));
    }
}

/// What a password reset, suspension or deletion ends besides the sessions (whose rows the
/// caller deletes; their connections close with [`crate::hub::Hub::close_sessions`]):
/// nearby certificates kept after a logout (game tickets end with their session).
pub(crate) fn end_account_access(c: &Connection, user: i64) -> rusqlite::Result<()> {
    c.execute("DELETE FROM nearby_certs WHERE user_id = ?1", [user])?;
    Ok(())
}

/// How long a reply waits for the first try of a code mail: long enough for a working mail
/// server, well under the app's request timeout (30 s) after the password hashing.
const MAIL_WAIT: std::time::Duration = std::time::Duration::from_secs(8);

/// Adds `mail: "retrying" | "failed"` to a reply when the code mail did not go out at
/// once, so the app can say so (the mail itself carries on in the background).
async fn with_mail_outcome(mut reply: Value, sent: tokio::sync::oneshot::Receiver<crate::mail::FirstTry>) -> Value {
    use crate::mail::FirstTry;
    if let Some(r @ (FirstTry::Retrying | FirstTry::Failed)) = crate::mail::first_try(sent, MAIL_WAIT).await {
        reply["mail"] = json!(r.as_str());
    }
    reply
}

/// The account a login field names: an e-mail address (usernames have no `@`) or a
/// username. `auth.verify` and `auth.resend` take either, since an app that was told
/// `unverified` after a login with the e-mail address asks again with what was typed.
fn user_by_login(c: &Connection, login: &str) -> rusqlite::Result<Option<db::UserRow>> {
    let login = login.trim();
    if login.contains('@') {
        db::user_by_email(c, login)
    } else {
        db::user_by_name(c, login)
    }
}

fn too_many_codes() -> ApiError {
    ApiError::new(code::RATE_LIMITED, tx!("error.too_many_mail_codes"))
}

/// Usernames the server gives itself (a deleted account becomes `silinmis-<id>`).
pub(crate) fn reserved_username(name: &str) -> bool {
    name.to_lowercase().starts_with("silinmis-")
}

pub(crate) fn login_ip_blocked(app: &App, ip: Option<&str>) -> bool {
    app.throttle.blocked(&login_ip_key(ip), PW_FAILS_PER_IP, FAIL_WINDOW_MS)
}

fn too_many_logins() -> ApiError {
    ApiError::new(code::RATE_LIMITED, tx!("error.too_many_logins"))
}

async fn auth(app: &Arc<App>, conn: &mut Conn, m: &str, p: &Value) -> R {
    match m {
        "register" => {
            let username = s(p, "username")?.trim().to_string();
            let email = s(p, "email")?.trim().to_string();
            let password = s(p, "password")?.to_string();
            let invite = os(p, "invite").unwrap_or("").trim().to_string();
            if !util::valid_username(&username) {
                return Err(bad(tx!("error.username_rules")));
            }
            if reserved_username(&username) {
                return Err(ApiError::new(code::CONFLICT, tx!("error.username_taken")));
            }
            if !util::valid_email(&email) {
                return Err(bad(tx!("error.email_invalid")));
            }
            check_password_rules(&password)?;
            if !app.setup_done() {
                return Err(ApiError::new(code::FORBIDDEN, tx!("error.registration_before_setup")));
            }
            match app.registration().as_str() {
                "closed" => return Err(ApiError::new(code::FORBIDDEN, tx!("error.registration_closed"))),
                "invite" if invite.is_empty() => {
                    return Err(ApiError::new(code::INVITE_REQUIRED, tx!("error.invite_required")))
                }
                _ => {}
            }
            let hash = slow_hash(password).await;
            let now = now_ms();
            let code_str = util::new_code();
            let user_id = {
                let c = app.db.lock().unwrap();
                // A half-finished registration with the same name and address may start over.
                let by_name = db::user_by_name(&c, &username)?;
                let by_mail = db::user_by_email(&c, &email)?;
                // One code a minute to an address: starting over with new names must not
                // turn the server into a mail cannon aimed at someone's inbox.
                if let Some(u) = by_mail.as_ref().filter(|u| !u.verified) {
                    if db::code_created(&c, u.id, "verify")?.is_some_and(|t| now - t < 60_000) {
                        return Err(ApiError::new(code::RATE_LIMITED, tx!("error.code_wait")));
                    }
                }
                let restart = match (&by_name, &by_mail) {
                    (Some(a), Some(b)) if a.id == b.id && !a.verified => Some(a.id),
                    _ => None,
                };
                let user_id = if let Some(id) = restart {
                    // Knowing a pending account's name and address proves nothing: its first
                    // password stays, only a new code goes to the address. Without e-mail
                    // checks such an account is finished by logging in with that password.
                    if !app.settings().email_verify {
                        return Err(ApiError::new(code::CONFLICT, tx!("error.username_taken")));
                    }
                    id
                } else {
                    // Everything that can refuse comes before anything is deleted or used up.
                    if by_name.as_ref().is_some_and(|u| u.verified) {
                        return Err(ApiError::new(code::CONFLICT, tx!("error.username_taken")));
                    }
                    if by_mail.as_ref().is_some_and(|u| u.verified) {
                        return Err(ApiError::new(code::CONFLICT, tx!("error.email_taken")));
                    }
                    let invited_by = if app.registration() == "invite" {
                        if !invite_usable(&c, &invite, now)? {
                            return Err(ApiError::new(code::INVITE_REQUIRED, tx!("error.invite_invalid")));
                        }
                        match db::use_invite(&c, &invite, now)? {
                            Some(by) => by,
                            None => return Err(ApiError::new(code::INVITE_REQUIRED, tx!("error.invite_invalid"))),
                        }
                    } else {
                        None
                    };
                    for u in [&by_name, &by_mail].into_iter().flatten() {
                        db::delete_unverified(&c, u.id)?;
                    }
                    // Normally the owner is created on the setup screen; without one
                    // (development servers) the first account takes the role.
                    let role = if app.cfg.skip_setup && db::user_count(&c)? == 0 { "owner" } else { "member" };
                    db::insert_user(&c, &username, &email, &hash, role, invited_by, now)?
                };
                if !app.settings().email_verify {
                    // No e-mail check on this server: the account is ready at once.
                    let user = db::user_by_id(&c, user_id)?.expect("just created");
                    drop(c);
                    let device = os(p, "device").unwrap_or("").chars().take(64).collect::<String>();
                    return welcome(app, conn, user, &device, now);
                }
                db::set_code(&c, user_id, "verify", &code_str, now + CODE_TTL_MS, now)?;
                user_id
            };
            let sent = crate::mail::send_code(app, crate::mail::CodeMail { user: user_id, to: email, username, purpose: "verify", code: code_str, lang: conn.lang });
            Ok(with_mail_outcome(json!({"pending": true}), sent).await)
        }
        "verify" => {
            let username = s(p, "username")?;
            let code_in = s(p, "code")?;
            let device = os(p, "device").unwrap_or("").chars().take(64).collect::<String>();
            let now = now_ms();
            if app.registration() == "closed" {
                return Err(ApiError::new(code::FORBIDDEN, tx!("error.registration_closed")));
            }
            let ip = conn.ip.clone();
            let user = {
                let c = app.db.lock().unwrap();
                let Some(u) = user_by_login(&c, username)? else {
                    if mail_code_blocked(app, ip.as_deref(), None) {
                        return Err(too_many_codes());
                    }
                    mail_code_failed(app, ip.as_deref(), None);
                    return Err(ApiError::new(code::INVALID_CODE, tx!("error.code_wrong")));
                };
                if u.verified {
                    return Err(ApiError::new(code::CONFLICT, tx!("error.already_verified")));
                }
                if mail_code_blocked(app, ip.as_deref(), Some(u.id)) {
                    return Err(too_many_codes());
                }
                match db::check_code(&c, u.id, "verify", code_in, now)? {
                    db::CodeCheck::Ok => {}
                    db::CodeCheck::Wrong => {
                        mail_code_failed(app, ip.as_deref(), Some(u.id));
                        return Err(ApiError::new(code::INVALID_CODE, tx!("error.code_wrong")));
                    }
                    db::CodeCheck::Expired => return Err(ApiError::new(code::EXPIRED, tx!("error.code_expired"))),
                }
                u
            };
            welcome(app, conn, user, &device, now)
        }
        "resend" => {
            let username = s(p, "username")?;
            let now = now_ms();
            let target = {
                let c = app.db.lock().unwrap();
                let Some(u) = user_by_login(&c, username)? else { return Ok(json!({})) };
                if u.verified || app.registration() == "closed" || mail_code_blocked(app, None, Some(u.id)) {
                    return Ok(json!({}));
                }
                if db::code_created(&c, u.id, "verify")?.is_some_and(|t| now - t < 60_000) {
                    return Err(ApiError::new(code::RATE_LIMITED, tx!("error.code_wait")));
                }
                let code_str = util::new_code();
                db::set_code(&c, u.id, "verify", &code_str, now + CODE_TTL_MS, now)?;
                crate::mail::CodeMail { user: u.id, to: u.email, username: u.username, purpose: "verify", code: code_str, lang: conn.lang }
            };
            let sent = crate::mail::send_code(app, target);
            Ok(with_mail_outcome(json!({}), sent).await)
        }
        // A passkey login (karar 0048 §G): {login} -> {challenge, options}; the answer
        // goes to `auth.login` as `passkey: {challenge, credential}`.
        // Without `login` (karar 0050 §F): a nameless login, the passkey names the account.
        "passkey.begin" => {
            let login = os(p, "login").unwrap_or("").trim();
            if conn.failures >= 5 {
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            }
            let ip = conn.ip.clone().unwrap_or_default();
            if login.is_empty() {
                if !util::ip_allow("passkey-discover", &ip, 30, 600_000) {
                    return Err(ApiError::new(code::RATE_LIMITED, tx!("error.passkey_too_many")));
                }
                return crate::passkeys::login_begin_discoverable(app, &ip);
            }
            if !util::ip_allow("passkey-named", &ip, 30, 600_000) {
                return Err(ApiError::new(code::RATE_LIMITED, tx!("error.passkey_too_many")));
            }
            let user = {
                let c = app.db.lock().unwrap();
                if login.contains('@') { db::user_by_email(&c, login)? } else { db::user_by_name(&c, login)? }
            };
            let Some(user) = user.filter(|u| u.verified && u.kind == "user") else {
                return Err(ApiError::new(code::NOT_FOUND, tx!("error.passkey_none")));
            };
            crate::passkeys::login_begin(app, user.id, &ip)
        }
        "login" => {
            let passkey = p.get("passkey").filter(|v| v.is_object());
            if let (Some(pk), None) = (passkey, os(p, "password")) {
                // `login` may be left out after a nameless `passkey.begin`.
                return passkey_login(app, conn, os(p, "login").unwrap_or("").trim(), pk, p).await;
            }
            let login = s(p, "login")?.trim();
            let password = s(p, "password")?.to_string();
            let device = os(p, "device").unwrap_or("").chars().take(64).collect::<String>();
            if conn.failures >= 5 {
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            }
            // The attempt counts as wrong from the start and is taken back once the password
            // is right, so attempts sent in parallel cannot all pass the check.
            let ip_key = login_ip_key(conn.ip.as_deref());
            let Some(slot) = app.throttle.reserve(&ip_key, PW_FAILS_PER_IP, FAIL_WINDOW_MS) else {
                return Err(too_many_logins());
            };
            let user = {
                let c = app.db.lock().unwrap();
                if login.contains('@') { db::user_by_email(&c, login)? } else { db::user_by_name(&c, login)? }
            };
            // Hash even for unknown users so timing does not reveal which accounts exist.
            let (hash, known) = match &user {
                Some(u) => (u.pass.clone(), true),
                None => (dummy_hash(), false),
            };
            let ok = slow_password(password, hash).await && known;
            // Bots and webhooks log in with their token only; deleted accounts not at all.
            let Some(user) = user.filter(|u| ok && u.kind == "user") else {
                conn.failures += 1;
                return Err(ApiError::new(code::UNAUTHORIZED, tx!("error.login_wrong")));
            };
            app.throttle.forgive(&ip_key, slot);
            if let Some(msg) = crate::admin::suspension_error(&app.db.lock().unwrap(), user.id) {
                return Err(ApiError::new(code::SUSPENDED, msg));
            }
            if !user.verified && app.settings().email_verify {
                return Err(ApiError::new(code::UNVERIFIED, tx!("error.verify_email_first")));
            }
            if !user.verified {
                // Verification was turned off after this person signed up: let them in now.
                let device = os(p, "device").unwrap_or("").chars().take(64).collect::<String>();
                return welcome(app, conn, user, &device, now_ms());
            }
            let two_factor = account::two_factor_on(&app.db.lock().unwrap(), user.id)?;
            if two_factor {
                match (passkey, os(p, "totp")) {
                    // A passkey may stand in for the code (karar 0048 §G).
                    (Some(pk), None) => match crate::passkeys::login_finish(app, pk) {
                        Ok(uid) if uid == user.id => {}
                        _ => {
                            conn.failures += 1;
                            return Err(ApiError::new(code::INVALID_CODE, tx!("error.passkey_failed")));
                        }
                    },
                    (_, None) => return Err(ApiError::new(code::TOTP_REQUIRED, tx!("error.totp_required"))),
                    (_, Some(code_s)) => {
                        if !account::check_second_step_limited(app, &app.db.lock().unwrap(), user.id, code_s)? {
                            conn.failures += 1;
                            return Err(ApiError::new(code::INVALID_CODE, tx!("error.totp_wrong")));
                        }
                    }
                }
            }
            // Logging in within the seven days keeps the account.
            let cancelled = app.db.lock().unwrap().execute("UPDATE users SET delete_at = NULL WHERE id = ?1 AND delete_at IS NOT NULL", [user.id])? > 0;
            let mut r = login_session(app, conn, &user, &device, now_ms())?;
            if cancelled {
                r["deletion_cancelled"] = json!(true);
            }
            Ok(r)
        }
        // A game's web page: {ticket} from game.ticket (karar 0043).
        "game" => {
            if conn.user.is_some() {
                return Err(ApiError::new(code::CONFLICT, tx!("error.already_logged_in")));
            }
            let (uid, tid, sid) = games_api::redeem_ticket(app, s(p, "ticket")?).ok_or_else(|| ApiError::new(code::UNAUTHORIZED, tx!("error.game_link_expired")))?;
            let u = {
                let c = app.db.lock().unwrap();
                // The ticket ends with the login it came from, and with the account's access.
                let live: bool = match sid {
                    Some(sid) => c.query_row_cached("SELECT EXISTS(SELECT 1 FROM sessions WHERE id = ?1)", [sid], |r| r.get(0))?,
                    None => true,
                };
                if !live {
                    return Err(ApiError::new(code::UNAUTHORIZED, tx!("error.game_link_expired")));
                }
                if let Some(msg) = crate::admin::suspension_error(&c, uid) {
                    return Err(ApiError::new(code::SUSPENDED, msg));
                }
                db::user_by_id(&c, uid)?.filter(|u| u.verified && u.kind == "user").ok_or_else(|| ApiError::new(code::UNAUTHORIZED, tx!("error.account_not_found")))?
            };
            // The page is known to the hub under its own (negative) id, so it gets only
            // this table's events, never the person's messages.
            let page = -(conn.id as i64);
            app.hub.authenticate_page(conn.id, page, sid);
            conn.user = Some(AuthUser { id: u.id, username: u.username.clone() });
            conn.game_only = Some(tid);
            let mut tables = app.games.map.lock().unwrap();
            let t = tables.get_mut(&tid).ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.table_closed")))?;
            t.pages.retain(|(p, _)| *p != page);
            t.pages.push((page, u.id));
            Ok(json!({"user": u.to_proto(&app.public_url()), "table": t.view_for(u.id)}))
        }
        "resume" => {
            let token = s(p, "token")?;
            let now = now_ms();
            let (session, user) = {
                let c = app.db.lock().unwrap();
                let Some((sid, uid)) = db::session_by_token(&c, &util::sha256_hex(token), now)? else {
                    return Err(ApiError::new(code::UNAUTHORIZED, tx!("error.session_ended")));
                };
                let u = db::user_by_id(&c, uid)?.ok_or_else(|| ApiError::new(code::UNAUTHORIZED, tx!("error.account_not_found")))?;
                (sid, u)
            };
            bind(app, conn, &user, session)?;
            Ok(json!({"user": user.to_proto(&app.public_url())}))
        }
        "logout" => {
            let me = conn.me()?.clone();
            let conn_session_before_logout = conn.session;
            if let Some(sid) = conn.session {
                let c = app.db.lock().unwrap();
                // Its encryption device goes with the session (ON DELETE CASCADE).
                let device: bool = c.query_row_cached("SELECT EXISTS(SELECT 1 FROM e2ee_devices WHERE session_id = ?1)", [sid], |r| r.get(0))?;
                // The device's nearby certificate outlives a logout on that device (it keeps
                // its key); a password reset, suspension or deletion still ends it.
                c.execute("UPDATE nearby_certs SET session_id = NULL WHERE session_id = ?1", [sid])?;
                db::delete_session(&c, me.id, sid)?;
                drop(c);
                if device {
                    app.hub.send_all(&event("e2ee.devices", json!({"user": me.username})));
                }
            }
            crate::voice::leave_all(app, me.id, conn.id);
            conn.user = None;
            conn.session = None;
            // Leaving is the end of a guest's visit.
            if std::mem::take(&mut conn.guest) {
                guests::end(app, me.id, "left")?;
            }
            let offline = app.hub.unbind(conn.id, false);
            // Other connections that used the same token end with it: a session that no
            // longer exists must not stay open where no later revocation can find it.
            if let Some(sid) = conn_session_before_logout {
                app.hub.close_sessions(&[sid]);
            }
            if let Some(user) = offline {
                broadcast_presence(app, user);
            }
            Ok(json!({}))
        }
        "reset_request" => {
            let email = s(p, "email")?;
            let now = now_ms();
            let target = {
                let c = app.db.lock().unwrap();
                match db::user_by_email(&c, email)? {
                    // People only: bots and webhooks have no mailbox and no password.
                    Some(u)
                        if u.verified
                            && u.kind == "user"
                            && !mail_code_blocked(app, None, Some(u.id))
                            && !db::code_created(&c, u.id, "reset")?.is_some_and(|t| now - t < 60_000) =>
                    {
                        let code_str = util::new_code();
                        db::set_code(&c, u.id, "reset", &code_str, now + CODE_TTL_MS, now)?;
                        let lang = db::user_lang(&c, u.id);
                        Some(crate::mail::CodeMail { user: u.id, to: u.email, username: u.username, purpose: "reset", code: code_str, lang })
                    }
                    _ => None,
                }
            };
            // Not waited for, and no outcome in the reply: it must not tell whether an
            // account has this address.
            if let Some(mail) = target {
                drop(crate::mail::send_code(app, mail));
            }
            Ok(json!({}))
        }
        "reset" => {
            let email = s(p, "email")?;
            let code_in = s(p, "code")?;
            let password = s(p, "password")?.to_string();
            check_password_rules(&password)?;
            let ip = conn.ip.clone();
            // Refused before the slow hashing: wrong codes count per account and address.
            let target = db::user_by_email(&app.db.lock().unwrap(), email)?.filter(|u| u.verified && u.kind == "user").map(|u| u.id);
            if mail_code_blocked(app, ip.as_deref(), target) {
                return Err(too_many_codes());
            }
            let Some(uid) = target else {
                mail_code_failed(app, ip.as_deref(), None);
                return Err(ApiError::new(code::INVALID_CODE, tx!("error.code_wrong")));
            };
            let hash = slow_hash(password).await;
            let now = now_ms();
            let sessions = {
                let c = app.db.lock().unwrap();
                match db::check_code(&c, uid, "reset", code_in, now)? {
                    db::CodeCheck::Ok => {}
                    db::CodeCheck::Wrong => {
                        mail_code_failed(app, ip.as_deref(), Some(uid));
                        return Err(ApiError::new(code::INVALID_CODE, tx!("error.code_wrong")));
                    }
                    db::CodeCheck::Expired => return Err(ApiError::new(code::EXPIRED, tx!("error.code_expired"))),
                }
                db::set_password(&c, uid, &hash)?;
                let ids = db::session_ids(&c, uid)?;
                db::delete_sessions(&c, uid)?;
                end_account_access(&c, uid)?;
                ids
            };
            app.hub.close_sessions(&sessions);
            Ok(json!({}))
        }
        "sessions" => {
            let me = conn.me()?.clone();
            let list = db::sessions(&app.db.lock().unwrap(), me.id)?;
            let out: Vec<Value> = list
                .into_iter()
                .map(|(id, device, created, last_seen)| {
                    json!({"id": id, "device": device, "created": created, "last_seen": last_seen, "current": Some(id) == conn.session})
                })
                .collect();
            Ok(json!({"sessions": out}))
        }
        "revoke" => {
            let me = conn.me()?.clone();
            let sid = i(p, "session")?;
            if !db::delete_session(&app.db.lock().unwrap(), me.id, sid)? {
                return Err(ApiError::new(code::NOT_FOUND, tx!("error.no_such_session")));
            }
            app.hub.close_sessions(&[sid]);
            Ok(json!({}))
        }
        _ if m == "guest" || m == "table" || m.starts_with("guest.") => guests::auth_method(app, conn, m, p),
        _ => Err(bad(tx!("error.unknown_method", method = m))),
    }
}

/// `auth.login` with a passkey instead of a password: the passkey's user verification
/// (fingerprint, face, PIN) counts as both steps. `login` is empty for a nameless login.
async fn passkey_login(app: &App, conn: &mut Conn, login: &str, passkey: &Value, p: &Value) -> R {
    let device = os(p, "device").unwrap_or("").chars().take(64).collect::<String>();
    let uid = match crate::passkeys::login_finish(app, passkey) {
        Ok(u) => u,
        Err(e) => {
            conn.failures += 1;
            return Err(e);
        }
    };
    let user = db::user_by_id(&app.db.lock().unwrap(), uid)?
        .filter(|u| u.kind == "user")
        .ok_or_else(|| ApiError::new(code::UNAUTHORIZED, tx!("error.account_not_found")))?;
    // When a name was given, the passkey must be that account's.
    let named = login.is_empty() || if login.contains('@') { user.email.eq_ignore_ascii_case(login) } else { user.username.eq_ignore_ascii_case(login) };
    if !named {
        conn.failures += 1;
        return Err(ApiError::new(code::UNAUTHORIZED, tx!("error.passkey_failed")));
    }
    if let Some(msg) = crate::admin::suspension_error(&app.db.lock().unwrap(), user.id) {
        return Err(ApiError::new(code::SUSPENDED, msg));
    }
    let cancelled = app.db.lock().unwrap().execute("UPDATE users SET delete_at = NULL WHERE id = ?1 AND delete_at IS NOT NULL", [user.id])? > 0;
    let mut r = login_session(app, conn, &user, &device, now_ms())?;
    if cancelled {
        r["deletion_cancelled"] = json!(true);
    }
    Ok(r)
}

fn login_session(app: &App, conn: &mut Conn, user: &db::UserRow, device: &str, now: i64) -> R {
    let token = util::new_token();
    let sid = db::insert_session(&app.db.lock().unwrap(), user.id, &util::sha256_hex(&token), device, now)?;
    if let Err(e) = bind(app, conn, user, sid) {
        let _ = db::delete_session(&app.db.lock().unwrap(), user.id, sid);
        return Err(e);
    }
    Ok(json!({"token": token, "user": user.to_proto(&app.public_url())}))
}

fn bind(app: &App, conn: &mut Conn, user: &db::UserRow, session: i64) -> Result<(), ApiError> {
    if user.kind == "deleted" {
        return Err(ApiError::new(code::UNAUTHORIZED, tx!("error.account_not_found")));
    }
    if !user.verified {
        return Err(ApiError::new(code::UNVERIFIED, tx!("error.verify_email_first")));
    }
    if let Some(msg) = crate::admin::suspension_error(&app.db.lock().unwrap(), user.id) {
        return Err(ApiError::new(code::SUSPENDED, msg));
    }
    if conn.user.is_some() {
        return Err(ApiError::new(code::CONFLICT, tx!("error.already_logged_in")));
    }
    if app.hub.connection_count(user.id) >= app.cfg.limits.connections_per_user {
        return Err(ApiError::new(code::RATE_LIMITED, tx!("error.too_many_connections")));
    }
    // Before the hub knows whose connection this is: not one event gets past the filter.
    let hidden_to = guests::on_bind(app, user)?;
    app.hub.set_guest(conn.id, hidden_to);
    conn.guest = hidden_to.is_some();
    conn.waiting = None;
    conn.user = Some(AuthUser { id: user.id, username: user.username.clone() });
    conn.session = Some(session);
    conn.failures = 0;
    choose_lang(app, conn, Some(user));
    // The first language an account is seen with becomes its own (e-mails, notifications).
    if let Some(t) = &conn.locale {
        let c = app.db.lock().unwrap();
        if db::user_locale(&c, user.id)?.is_none() {
            db::set_user_locale(&c, user.id, Some(t))?;
        }
    }
    conn.send_ready = true;
    if let Some(ip) = &conn.ip {
        let _ = app.db.lock().unwrap().execute("UPDATE sessions SET ip = ?2 WHERE id = ?1", rusqlite::params![session, ip]);
    }
    let first = app.hub.authenticate(conn.id, user.id, session, true);
    // A revocation (session deleted, then its connections closed) or a suspension that
    // ran between the checks above and the line before found no connection to close:
    // checked again now that the hub knows this one, so one of the two always sees it.
    let gone = {
        let c = app.db.lock().unwrap();
        let live: bool = c.query_row_cached("SELECT EXISTS(SELECT 1 FROM sessions WHERE id = ?1)", [session], |r| r.get(0)).unwrap_or(false);
        if !live {
            Some(ApiError::new(code::UNAUTHORIZED, tx!("error.session_ended")))
        } else {
            crate::admin::suspension_error(&c, user.id).map(|msg| ApiError::new(code::SUSPENDED, msg))
        }
    };
    if let Some(e) = gone {
        app.hub.unbind(conn.id, false);
        conn.user = None;
        conn.session = None;
        conn.guest = false;
        conn.send_ready = false;
        return Err(e);
    }
    if first {
        broadcast_presence(app, user.id);
    }
    // A call ringing for this person reaches the new connection too (after `ready`).
    crate::voice::on_login(app, user.id, conn.id);
    Ok(())
}

// ------------------------------------------------------------------ building objects

fn presence_of(app: &App, c: &Connection, user: i64) -> Result<proto::Presence, ApiError> {
    let name = db::user_by_id(c, user)?.map(|u| u.username).unwrap_or_default();
    Ok(presence_named(app, user, name))
}

fn presence_named(app: &App, user: i64, name: String) -> proto::Presence {
    let (status, message) = app.hub.status(user);
    proto::Presence { user: name, status, message }
}

fn broadcast_presence(app: &App, user: i64) {
    let c = app.db.lock().unwrap();
    let Ok(pres) = presence_of(app, &c, user) else { return };
    let Ok(peers) = db::peers(&c, user) else { return };
    drop(c);
    let frame = event("presence", json!({ "presence": pres }));
    app.hub.send_users(&peers, &frame, None);
    app.hub.send_user(user, &frame, None);
}

fn member_proto(username: &str, role: &str, muted: Option<i64>, vip: bool) -> proto::Member {
    proto::Member { user: username.to_string(), role: role.to_string(), muted_until: muted.filter(|t| *t > now_ms()), vip }
}

fn channel_state(c: &Connection, ch: &db::ChannelRow, me: &AuthUser) -> Result<proto::ChannelState, ApiError> {
    let members = db::members(c, ch.id)?;
    let role = members.iter().find(|m| m.0 == me.id).map(|m| m.2.clone()).unwrap_or_else(|| "member".into());
    let conv = Conv::Channel(ch.id);
    let (unread, mentions) = db::unread(c, me.id, &me.username, conv)?;
    Ok(proto::ChannelState {
        channel: ch.to_proto(members.len() as u32),
        role,
        perms: ch_perms(c, ch, me.id)?,
        members: members.iter().map(|m| member_proto(&m.1, &m.2, m.3, m.4)).collect(),
        unread,
        mentions,
        last_read: db::last_read(c, me.id, conv)?,
        last_message: db::last_message_id(c, conv)?,
        write: {
            let (mode, roles) = perms::write_rule(c, ch.id)?;
            Some(proto::WriteRule { mode, roles })
        },
        hidden: db::member_hidden(c, ch.id, me.id)?,
    })
}

/// Everything a client needs after logging in. Runs on a blocking thread
/// ([`handle_frame`]) and takes the database lock once per channel, so a member of many
/// busy channels does not hold up everyone else while their state is gathered.
fn ready_payload(app: &App, user: i64, session: Option<i64>) -> R {
    let guest = db::user_by_id(&app.db.lock().unwrap(), user)?.filter(|u| u.kind == "guest");
    if let Some(u) = guest {
        return guests::ready(app, &u, session);
    }
    // Public channels made or opened up while this person was away (4.2).
    public_ch::catch_up(app, user)?;
    let (urow, chans) = {
        let c = app.db.lock().unwrap();
        let urow = db::user_by_id(&c, user)?.ok_or_else(|| ApiError::new(code::UNAUTHORIZED, tx!("error.account_not_found")))?;
        (urow, db::channels_of_user(&c, user)?)
    };
    let me = AuthUser { id: urow.id, username: urow.username.clone() };
    let pu = app.public_url();
    // Only rooms this person may see (private channels and calls stay hidden).
    let voice = crate::voice::rooms_snapshot_for(app, user, &chans.iter().map(|ch| ch.name.clone()).collect());
    let mut channels = Vec::new();
    let mut c = app.db.lock().unwrap();
    let mut held = std::time::Instant::now();
    for ch in chans {
        // Every few milliseconds the lock is let go and the thread steps aside, so that
        // waiting requests get it (std's mutex lets the releasing thread take it straight
        // back otherwise).
        if held.elapsed() >= crate::jobs::LOCK_SLICE {
            drop(c);
            std::thread::sleep(crate::jobs::LOCK_PAUSE);
            c = app.db.lock().unwrap();
            held = std::time::Instant::now();
        }
        // The list was read under an earlier lock: someone removed from a channel since
        // (kicked, a private channel closed to them) gets nothing of it.
        if db::membership(&c, ch.id, user)?.is_none() {
            continue;
        }
        channels.push(channel_state(&c, &ch, &me)?);
    }
    let mut dms = Vec::new();
    for (dm, other) in db::dms_of_user(&c, user)? {
        let Some(o) = db::user_by_id(&c, other)? else { continue };
        let conv = Conv::Dm(dm);
        dms.push(proto::DmState {
            user: o.to_proto(&pu),
            unread: db::unread(&c, user, &me.username, conv)?.0,
            last_read: db::last_read(&c, user, conv)?,
            last_message: db::last_message_id(&c, conv)?,
        });
    }
    let mut presence = Vec::new();
    let mut users = Vec::new();
    for u in db::peer_users(&c, user)? {
        if app.hub.is_online(u.id) {
            presence.push(presence_named(app, u.id, u.username.clone()));
        }
        users.push(u.to_proto(&pu));
    }
    presence.push(presence_of(app, &c, user)?);
    let stats = public_ch::stats(app, &c, channels.iter().filter(|st| st.channel.private).count())?;
    Ok(json!({
        "user": urow.to_proto(&pu),
        "server": app.info(),
        "channels": channels,
        "dms": dms,
        "presence": presence,
        "users": users,
        "voice": voice,
        "emoji": emoji_proto(app, &c)?,
        "roles": perms::roles(&c)?,
        "categories": db::categories(&c)?,
        "perms": perms::base(&c, user)?,
        "perm_list": perms::list_json(),
        "safety": moderation::safety_json(app, &c, user)?,
        "blocks": db::blocked_names(&c, user)?,
        "inbox_unread": inbox::unread(&c, user)?,
        "inbox_muted": inbox::muted_targets(&c, user)?,
        "events": events::list(&c, user)?,
        "stations": radio::stations_json(app),
        "privacy": {"calls": db::call_policy(&c, user)?},
        "voice_active": crate::voice::active_for(app, user, session),
        "stats": stats,
        "guests": {"invite": guests::may_invite(app, &c, user)?},
    }))
}

/// The conversation's name as `viewer` sees it.
fn target_for(c: &Connection, conv: Conv, viewer: i64) -> Result<String, ApiError> {
    match conv {
        Conv::Channel(id) => Ok(db::channel_by_id(c, id)?.map(|ch| ch.name).unwrap_or_default()),
        Conv::Dm(id) => {
            let (a, b) = db::dm_members(c, id)?;
            let other = if a == viewer { b } else { a };
            Ok(format!("@{}", db::user_by_id(c, other)?.map(|u| u.username).unwrap_or_default()))
        }
    }
}

fn message_proto(app: &App, c: &Connection, m: &db::MessageRow, viewer: i64) -> Result<proto::Message, ApiError> {
    message_proto_in(app, c, m, viewer, target_for(c, m.conv, viewer)?)
}

/// [`message_proto`] with the conversation's name already known (`target_for`): a page of
/// history looks it up once, not once per message.
fn message_proto_in(app: &App, c: &Connection, m: &db::MessageRow, viewer: i64, target: String) -> Result<proto::Message, ApiError> {
    let pu = app.public_url();
    let (replies, last_reply) = if m.thread.is_none() { db::thread_stats(c, m.id)? } else { (0, None) };
    Ok(proto::Message {
        id: m.id,
        target,
        from: m.from.clone(),
        // Server-written lines are rendered in each reader's language (docs/COK-DIL.md §4).
        text: if m.deleted { m.text.clone() } else { crate::i18n::message_text(m.extra.as_ref()).unwrap_or_else(|| m.text.clone()) },
        ts: m.ts,
        edited: m.edited,
        deleted: m.deleted,
        reply_to: m.reply_to,
        attachments: if m.deleted { vec![] } else { db::attachments_of(c, m.id, &pu)? },
        reactions: if m.deleted { vec![] } else { db::reactions(c, m.id)? },
        thread: m.thread,
        replies,
        last_reply,
        pinned: m.pinned && !m.deleted,
        extra: if m.deleted { None } else { m.extra.clone() },
        poll: if m.deleted { None } else { poll_view(c, m, viewer)? },
        expires: db::message_expires(c, m.id)?,
    })
}

/// The custom emoji list as clients see it.
pub fn emoji_proto(app: &App, c: &Connection) -> Result<Vec<proto::Emoji>, ApiError> {
    let pu = app.public_url();
    Ok(db::emoji_list(c)?
        .into_iter()
        .map(|(name, file)| proto::Emoji { url: format!("{pu}/media/e/{file}"), name })
        .collect())
}

/// Tells everyone the emoji list changed.
pub fn emoji_changed(app: &App) {
    let c = app.db.lock().unwrap();
    if let Ok(list) = emoji_proto(app, &c) {
        app.hub.send_all(&event("emoji.updated", json!({ "emoji": list })));
    }
}

/// Tells a conversation that a thread's reply count changed.
fn thread_changed(app: &App, c: &Connection, conv: Conv, root: i64) -> Result<(), ApiError> {
    let (replies, last) = db::thread_stats(c, root)?;
    broadcast_conv(app, c, conv, None, |t| {
        event("thread.updated", json!({"target": t, "id": root, "replies": replies, "last_reply": last}))
    })
}

/// Users who take part in a conversation.
fn participants(c: &Connection, conv: Conv) -> Result<Vec<i64>, ApiError> {
    match conv {
        Conv::Channel(id) => Ok(db::member_ids(c, id)?),
        Conv::Dm(id) => {
            let (a, b) = db::dm_members(c, id)?;
            Ok(vec![a, b])
        }
    }
}

/// Sends an event to everyone in a conversation. `make` builds the payload for a given
/// target string (private conversations look different from each side).
fn broadcast_conv(app: &App, c: &Connection, conv: Conv, skip: Option<u64>, make: impl Fn(&str) -> String) -> Result<(), ApiError> {
    let users = store::readers(app, c, conv, participants(c, conv)?);
    match conv {
        Conv::Channel(_) => {
            let frame = make(&target_for(c, conv, 0)?);
            app.hub.send_users(&users, &frame, skip);
        }
        Conv::Dm(_) => {
            for u in users {
                app.hub.send_user(u, &make(&target_for(c, conv, u)?), skip);
            }
        }
    }
    Ok(())
}

/// Sends `message.new` for a stored message to `users` (already filtered by
/// [`store::readers`]). In a channel the message looks the same to everyone except for a
/// poll's own votes, so it is built and serialised once instead of once per member (a
/// 2 000-member channel was 2 000 × six queries under the database lock). `nonce`: added
/// for its author's connections. Returns the message as `author` sees it.
fn send_new(app: &App, c: &Connection, row: &db::MessageRow, users: &[i64], author: i64, nonce: Option<&Value>, skip: Option<u64>) -> Result<proto::Message, ApiError> {
    let mine = message_proto(app, c, row, author)?;
    let per_person = matches!(row.conv, Conv::Dm(_)) || row.extra.as_ref().is_some_and(|x| x.get("poll").is_some());
    let others: Vec<i64> = users.iter().copied().filter(|u| *u != author).collect();
    if per_person {
        for &u in &others {
            app.hub.send_user(u, &event("message.new", json!({ "message": message_proto(app, c, row, u)? })), skip);
        }
    } else {
        // One frame for everyone, queued under one hub lock.
        app.hub.send_users(&others, &event("message.new", json!({ "message": mine })), skip);
    }
    if users.contains(&author) {
        let mut d = json!({ "message": mine });
        if let Some(n) = nonce {
            d["nonce"] = n.clone();
        }
        app.hub.send_user(author, &event("message.new", d), skip);
    }
    Ok(mine)
}

/// Resolves `#channel` or `@user` for `me`. For channels you must be a member.
fn resolve(c: &Connection, me: &AuthUser, target: &str, create_dm: bool) -> Result<Option<Conv>, ApiError> {
    if target.starts_with('#') {
        let ch = db::channel_by_name(c, target)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_channel_named", channel = target)))?;
        if db::membership(c, ch.id, me.id)?.is_none() {
            return Err(ApiError::new(code::NOT_MEMBER, tx!("error.not_in_channel", channel = ch.name)));
        }
        Ok(Some(Conv::Channel(ch.id)))
    } else if let Some(name) = target.strip_prefix('@') {
        let other = db::user_by_name(c, name)?
            .filter(|u| u.verified)
            .ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_user_named", user = name)))?;
        if other.kind == "guest" {
            return Err(ApiError::new(code::FORBIDDEN, tx!("guest.err.no_private")));
        }
        if other.id == me.id {
            return Err(bad(tx!("error.cannot_message_self")));
        }
        Ok(db::dm_id(c, me.id, other.id, create_dm)?.map(Conv::Dm))
    } else {
        Err(bad(tx!("error.bad_target")))
    }
}

/// Private messages, calls and nudges between two people where one blocked the other
/// are refused (karar 0042). The blocked person is not told they are blocked.
pub(crate) fn check_block(c: &Connection, me: i64, other: i64) -> Result<(), ApiError> {
    if db::has_blocked(c, me, other)? {
        return Err(ApiError::new(code::FORBIDDEN, tx!("error.you_blocked")));
    }
    if db::has_blocked(c, other, me)? {
        return Err(ApiError::new(code::FORBIDDEN, tx!("error.not_delivered")));
    }
    Ok(())
}

/// Can `me` see this message?
fn can_see(c: &Connection, me: &AuthUser, conv: Conv) -> Result<bool, ApiError> {
    Ok(participants(c, conv)?.contains(&me.id))
}

/// Effective permissions of `user` in a channel (karar 0039).
fn ch_perms(c: &Connection, ch: &db::ChannelRow, user: i64) -> Result<u64, ApiError> {
    Ok(perms::channel(c, ch, user)?)
}

fn ch_perms_id(c: &Connection, channel: i64, user: i64) -> Result<u64, ApiError> {
    match db::channel_by_id(c, channel)? {
        Some(ch) => ch_perms(c, &ch, user),
        None => Ok(0),
    }
}

/// Fails with `forbidden` unless `user` has `bit` in the channel.
fn need(c: &Connection, ch: &db::ChannelRow, user: i64, bit: u64, msg: &str) -> Result<(), ApiError> {
    if ch_perms(c, ch, user)? & bit == bit {
        Ok(())
    } else {
        Err(ApiError::new(code::FORBIDDEN, msg))
    }
}

/// Fails with `forbidden` unless `user` has `bit` server-wide.
fn need_server(c: &Connection, user: i64, bit: u64, msg: &str) -> Result<(), ApiError> {
    if perms::base(c, user)? & bit == bit {
        Ok(())
    } else {
        Err(ApiError::new(code::FORBIDDEN, msg))
    }
}

/// May `actor` act on `target` in this channel? Higher rank needed, never on oneself.
fn outranks(c: &Connection, channel: i64, actor: i64, target: i64) -> Result<bool, ApiError> {
    Ok(actor != target && perms::channel_rank(c, channel, actor)? > perms::channel_rank(c, channel, target)?)
}

fn channel_arg(c: &Connection, p: &Value) -> Result<db::ChannelRow, ApiError> {
    let name = s(p, "name")?;
    db::channel_by_name(c, name)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_channel_named", channel = name)))
}

fn user_arg(c: &Connection, p: &Value) -> Result<db::UserRow, ApiError> {
    let name = s(p, "user")?;
    db::user_by_name(c, name)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_user_named", user = name)))
}

fn member_event(app: &App, c: &Connection, ch: &db::ChannelRow, user: i64) -> Result<(), ApiError> {
    if let Some((role, muted)) = db::membership(c, ch.id, user)? {
        let name = db::user_by_id(c, user)?.map(|u| u.username).unwrap_or_default();
        let frame = event("member.updated", json!({"channel": ch.name, "member": member_proto(&name, &role, muted, db::is_vip(c, ch.id, user)?)}));
        app.hub.send_users(&db::member_ids(c, ch.id)?, &frame, None);
    }
    Ok(())
}

fn notify_member_joined(app: &App, channel: &str, user: i64) {
    let c = app.db.lock().unwrap();
    let Ok(Some(ch)) = db::channel_by_name(&c, channel) else { return };
    let Ok(Some((role, muted))) = db::membership(&c, ch.id, user) else { return };
    let Ok(Some(u)) = db::user_by_id(&c, user) else { return };
    let Ok(ids) = db::member_ids(&c, ch.id) else { return };
    let others: Vec<i64> = ids.into_iter().filter(|x| *x != user).collect();
    let frame = event("member.joined", json!({"channel": ch.name, "member": member_proto(&u.username, &role, muted, false), "user": u.to_proto(&app.public_url())}));
    app.hub.send_users(&others, &frame, None);
    if let Ok(pres) = presence_of(app, &c, user) {
        app.hub.send_users(&others, &event("presence", json!({ "presence": pres })), None);
    }
}

// ------------------------------------------------------------------ channels

fn channel_list(app: &App, conn: &Conn) -> R {
    let me = conn.me()?.clone();
    let c = app.db.lock().unwrap();
    let mut list = Vec::new();
    for (ch, n) in db::all_channels(&c)? {
        if ch_perms(&c, &ch, me.id)? & perms::VIEW != 0 {
            list.push(ch.to_proto(n));
        }
    }
    Ok(json!({ "channels": list, "categories": db::categories(&c)? }))
}

fn channel_join(app: &App, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let name = s(p, "name")?.trim();
    let kind = os(p, "kind").unwrap_or("text");
    if !util::valid_channel(name) {
        return Err(bad(tx!("error.channel_name_rules")));
    }
    if !matches!(kind, "text" | "voice" | "forum" | "stage" | "ptt") {
        return Err(bad(tx!("error.channel_kind")));
    }
    let now = now_ms();
    let c = app.db.lock().unwrap();
    let mut created = false;
    let (ch, fresh) = match db::channel_by_name(&c, name)? {
        Some(ch) => {
            if db::is_banned(&c, ch.id, me.id)? {
                return Err(ApiError::new(code::BANNED, tx!("error.banned_from", channel = ch.name)));
            }
            if ch_perms(&c, &ch, me.id)? & perms::VIEW == 0 {
                return Err(ApiError::new(code::FORBIDDEN, tx!("error.private_channel", channel = ch.name)));
            }
            let fresh = db::membership(&c, ch.id, me.id)?.is_none();
            if fresh {
                db::add_member(&c, ch.id, me.id, "member", now)?;
            }
            // Joined by hand: a public channel left earlier is automatic again (4.2).
            db::set_optout(&c, ch.id, me.id, false)?;
            (ch, fresh)
        }
        None => {
            need_server(&c, me.id, perms::CREATE_CHANNELS, &tx!("error.cannot_create_channels"))?;
            let id = db::insert_channel(&c, name, kind, now)?;
            db::add_member(&c, id, me.id, "manager", now)?;
            if kind == "ptt" {
                // Telsiz (karar 0051 §B): how long clips stay, 5 minutes unless chosen.
                ptt::on_create(&c, id, p.get("ptt_ttl").and_then(Value::as_i64))?;
            }
            if p.get("private").and_then(Value::as_bool).unwrap_or(false) {
                perms::set_override(&c, "channel", id, "role", perms::EVERYONE, 0, perms::VIEW)?;
            }
            if let Some(cat) = p.get("category").and_then(Value::as_i64) {
                if db::categories(&c)?.iter().any(|x| x.id == cat) && perms::base(&c, me.id)? & perms::MANAGE_CHANNEL != 0 {
                    c.execute("UPDATE channels SET category = ?2 WHERE id = ?1", rusqlite::params![id, cat])?;
                }
            }
            // Who may write (karar 0042).
            if let Some(mode) = os(p, "write") {
                let roles = roles::write_roles(&c, mode, p)?;
                perms::set_write_rule(&c, id, mode, &roles)?;
            }
            crate::audit::log(&c, me.id, "channel.create", Some(name), json!({"kind": kind, "private": p.get("private")}))?;
            created = true;
            (db::channel_by_id(&c, id)?.expect("just inserted"), true)
        }
    };
    let state = channel_state(&c, &ch, &me)?;
    let mut presence = Vec::new();
    let mut users = Vec::new();
    let pu = app.public_url();
    for (uid, ..) in db::members(&c, ch.id)? {
        if uid != me.id && app.hub.is_online(uid) {
            presence.push(presence_of(app, &c, uid)?);
        }
        if let Some(u) = db::user_by_id(&c, uid)? {
            users.push(u.to_proto(&pu));
        }
    }
    // A new channel opened with "add everyone" (karar 0042): everyone who can see it is
    // in it at once and finds it in their list.
    // Only for those who manage channels server-wide (creating a channel alone is not enough).
    if fresh
        && db::member_count(&c, ch.id)? == 1
        && p.get("add_everyone").and_then(Value::as_bool).unwrap_or(false)
        && perms::base(&c, me.id)? & perms::MANAGE_CHANNEL != 0
    {
        let others: Vec<i64> = c
            .prepare_cached("SELECT id FROM users WHERE verified = 1 AND kind = 'user' AND id != ?1")?
            .query_map([me.id], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        for u in others {
            if perms::channel(&c, &ch, u)? & perms::VIEW != 0 && !db::is_banned(&c, ch.id, u)? {
                roles::join_and_tell(app, &c, &ch, u)?;
            }
        }
    }
    // 4.2: a new public channel is in everyone's list (docs/OZELLIKLER-4-2.md).
    if created {
        public_ch::on_created(app, &c, &ch, me.id)?;
    }
    let state = if fresh { channel_state(&c, &ch, &me)? } else { state };
    drop(c);
    if fresh {
        app.hub.send_user(me.id, &event("channel.joined", json!({ "state": state, "presence": presence, "users": users })), Some(conn.id));
        notify_member_joined(app, &ch.name, me.id);
    }
    Ok(json!({ "state": state, "presence": presence, "users": users }))
}

fn channel_part(app: &App, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let c = app.db.lock().unwrap();
    let ch = channel_arg(&c, p)?;
    if !db::remove_member(&c, ch.id, me.id)? {
        return Err(ApiError::new(code::NOT_MEMBER, tx!("error.not_in_channel", channel = ch.name)));
    }
    public_ch::left(&c, &ch, me.id)?;
    let rest = db::member_ids(&c, ch.id)?;
    drop(c);
    crate::voice::leave_room(app, &ch.name, me.id);
    app.hub.send_user(me.id, &event("channel.left", json!({"name": ch.name, "reason": "part"})), Some(conn.id));
    app.hub.send_users(&rest, &event("member.left", json!({"channel": ch.name, "user": me.username, "reason": "part"})), None);
    guests::check_place(app, me.id, "left");
    Ok(json!({}))
}

fn channel_topic(app: &App, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let topic = s(p, "topic")?;
    if topic.chars().count() > 390 {
        return Err(ApiError::new(code::TOO_LARGE, tx!("error.topic_long")));
    }
    let c = app.db.lock().unwrap();
    let ch = channel_arg(&c, p)?;
    need(&c, &ch, me.id, perms::MANAGE_CHANNEL, &tx!("error.cannot_change_topic"))?;
    db::set_topic(&c, ch.id, topic)?;
    let ch = db::channel_by_id(&c, ch.id)?.expect("exists");
    let n = db::member_count(&c, ch.id)?;
    let frame = event("channel.updated", json!({"channel": ch.to_proto(n), "by": me.username}));
    app.hub.send_users(&db::member_ids(&c, ch.id)?, &frame, None);
    Ok(json!({}))
}

fn channel_role(app: &App, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let role = s(p, "role")?;
    if !proto::ROLES.contains(&role) {
        return Err(bad(tx!("error.unknown_role")));
    }
    let c = app.db.lock().unwrap();
    let ch = channel_arg(&c, p)?;
    let target = user_arg(&c, p)?;
    let Some((current, _)) = db::membership(&c, ch.id, target.id)? else {
        return Err(ApiError::new(code::NOT_MEMBER, tx!("error.user_not_in_channel", user = target.username, channel = ch.name)));
    };
    if target.kind == "guest" {
        return Err(ApiError::new(code::FORBIDDEN, tx!("guest.err.no_roles")));
    }
    // Anyone who manages the channel may make someone of lower rank a manager or take it away.
    let allowed = ch_perms(&c, &ch, me.id)? & perms::MANAGE_CHANNEL != 0
        && outranks(&c, ch.id, me.id, target.id)?
        && (role == "manager") != (role_rank(&current) > 0);
    if !allowed {
        return Err(ApiError::new(code::FORBIDDEN, tx!("error.cannot_change_role")));
    }
    db::set_member_role(&c, ch.id, target.id, role)?;
    crate::audit::log(&c, me.id, if role == "manager" { "manager.give" } else { "manager.take" }, Some(&target.username), json!({"channel": ch.name}))?;
    member_event(app, &c, &ch, target.id)?;
    Ok(json!({}))
}

/// `channel.vip {name, user, on}` (5.3): the mark a channel's managers give, like IRC's +v.
/// It opens nothing, so rank does not matter and managers may wear it too.
fn channel_vip(app: &App, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let on = p.get("on").and_then(Value::as_bool).unwrap_or(true);
    let c = app.db.lock().unwrap();
    let ch = channel_arg(&c, p)?;
    let target = user_arg(&c, p)?;
    need(&c, &ch, me.id, perms::MANAGE_CHANNEL, &tx!("error.cannot_change_role"))?;
    if db::membership(&c, ch.id, target.id)?.is_none() {
        return Err(ApiError::new(code::NOT_MEMBER, tx!("error.user_not_in_channel", user = target.username, channel = ch.name)));
    }
    if target.kind == "guest" {
        return Err(ApiError::new(code::FORBIDDEN, tx!("guest.err.no_roles")));
    }
    if db::is_vip(&c, ch.id, target.id)? != on {
        db::set_vip(&c, ch.id, target.id, on)?;
        crate::audit::log(&c, me.id, if on { "vip.give" } else { "vip.take" }, Some(&target.username), json!({"channel": ch.name}))?;
        member_event(app, &c, &ch, target.id)?;
    }
    Ok(json!({}))
}

fn channel_kick(app: &App, conn: &Conn, p: &Value, ban: bool) -> R {
    let me = conn.me()?.clone();
    let reason = os(p, "reason").unwrap_or("").chars().take(300).collect::<String>();
    let c = app.db.lock().unwrap();
    let ch = channel_arg(&c, p)?;
    let target = user_arg(&c, p)?;
    need(&c, &ch, me.id, if ban { perms::BAN } else { perms::KICK }, &tx!("error.cannot_here"))?;
    if !outranks(&c, ch.id, me.id, target.id)? {
        return Err(ApiError::new(code::FORBIDDEN, tx!("error.only_below_you")));
    }
    if ban {
        db::add_ban(&c, ch.id, target.id, me.id, &reason, now_ms())?;
    }
    crate::audit::log(&c, me.id, if ban { "ban" } else { "kick" }, Some(&target.username), json!({"channel": ch.name, "reason": reason}))?;
    let was_member = db::remove_member(&c, ch.id, target.id)?;
    public_ch::left(&c, &ch, target.id)?;
    if !was_member && !ban {
        return Err(ApiError::new(code::NOT_MEMBER, tx!("error.user_not_in_channel", user = target.username, channel = ch.name)));
    }
    let rest = db::member_ids(&c, ch.id)?;
    drop(c);
    crate::voice::leave_room(app, &ch.name, target.id);
    let what = if ban { "banned" } else { "kicked" };
    if was_member {
        app.hub.send_user(target.id, &event(what, json!({"channel": ch.name, "by": me.username, "reason": reason})), None);
        app.hub.send_users(
            &rest,
            &event("member.left", json!({"channel": ch.name, "user": target.username, "reason": if ban { "ban" } else { "kick" }, "by": me.username, "message": reason})),
            None,
        );
    }
    if ban && target.kind == "guest" {
        let ip = crate::guests::get(&app.db.lock().unwrap(), target.id)?.and_then(|x| x.ip);
        if let Some(ip) = ip {
            crate::guests::ban(&app.db.lock().unwrap(), &ip, now_ms() + 86_400_000)?;
        }
    }
    guests::check_place(app, target.id, if ban { "banned" } else { "removed" });
    Ok(json!({}))
}

fn channel_unban(app: &App, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let c = app.db.lock().unwrap();
    let ch = channel_arg(&c, p)?;
    let target = user_arg(&c, p)?;
    need(&c, &ch, me.id, perms::BAN, &tx!("error.cannot_unban"))?;
    // Same rule as ban: only on people below you, never on yourself.
    if !outranks(&c, ch.id, me.id, target.id)? {
        return Err(ApiError::new(code::FORBIDDEN, tx!("error.only_below_you")));
    }
    if !db::remove_ban(&c, ch.id, target.id)? {
        return Err(ApiError::new(code::NOT_FOUND, tx!("error.not_banned", user = target.username)));
    }
    crate::audit::log(&c, me.id, "unban", Some(&target.username), json!({"channel": ch.name}))?;
    Ok(json!({}))
}

fn channel_bans(app: &App, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let c = app.db.lock().unwrap();
    let ch = channel_arg(&c, p)?;
    need(&c, &ch, me.id, perms::BAN, &tx!("error.cannot_see_bans"))?;
    let list: Vec<Value> = db::bans(&c, ch.id)?
        .into_iter()
        .map(|(user, by, reason, ts)| json!({"user": user, "by": by, "reason": reason, "ts": ts}))
        .collect();
    Ok(json!({ "bans": list }))
}

fn channel_mute(app: &App, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let minutes = i(p, "minutes")?;
    if !(0..=60 * 24 * 365).contains(&minutes) {
        return Err(bad(tx!("error.mute_minutes")));
    }
    let c = app.db.lock().unwrap();
    let ch = channel_arg(&c, p)?;
    let target = user_arg(&c, p)?;
    need(&c, &ch, me.id, perms::MUTE, &tx!("error.cannot_mute"))?;
    if !outranks(&c, ch.id, me.id, target.id)? {
        return Err(ApiError::new(code::FORBIDDEN, tx!("error.only_below_you")));
    }
    if db::membership(&c, ch.id, target.id)?.is_none() {
        return Err(ApiError::new(code::NOT_MEMBER, tx!("error.user_not_in_channel", user = target.username, channel = ch.name)));
    }
    let until = if minutes == 0 { None } else { Some(now_ms() + minutes * 60_000) };
    db::set_member_mute(&c, ch.id, target.id, until)?;
    crate::audit::log(&c, me.id, if until.is_some() { "mute" } else { "unmute" }, Some(&target.username), json!({"channel": ch.name, "minutes": minutes}))?;
    member_event(app, &c, &ch, target.id)?;
    Ok(json!({}))
}

// ------------------------------------------------------------------ messages

pub(crate) const MAX_TEXT: usize = 4000;

/// A message from a webhook (or another server-side sender) into a channel it belongs to;
/// `extra` carries cards (karar 0047).
pub fn post_from_server_extra(app: &App, user: i64, channel: i64, text: &str, extra: Option<&Value>) -> Result<i64, ApiError> {
    check_text(text, false)?;
    let c = app.db.lock().unwrap();
    let conv = Conv::Channel(channel);
    let now = now_ms();
    e2ee_ch::plain_refused(&c, conv, extra)?;
    match db::membership(&c, channel, user)? {
        None => return Err(ApiError::new(code::NOT_MEMBER, tx!("error.webhook_channel_gone"))),
        // A moderator's mute holds for a webhook too.
        Some((_, Some(until))) if until > now => return Err(ApiError::new(code::MUTED, tx!("error.muted_here"))),
        Some(_) => {}
    }
    let id = db::insert_message_extra(&c, conv, user, text, None, None, extra, now)?;
    privacy::on_insert(&c, conv, id, now)?;
    let row = db::message_by_id(&c, id)?.expect("just inserted");
    let m = message_proto(app, &c, &row, 0)?;
    let frame = event("message.new", json!({ "message": m }));
    let users = participants(&c, conv)?;
    app.hub.send_users(&store::readers(app, &c, conv, users.clone()), &frame, None);
    push::on_message(app, &c, &row, &users);
    inbox::on_message(app, &c, &row, &users);
    Ok(id)
}

/// A linked channel's message changed elsewhere (`omni_bridges.rs`): `user` is the link's own
/// account, and only its messages change.
pub(crate) fn bridge_edit(app: &App, id: i64, user: i64, text: &str) -> Result<(), ApiError> {
    check_text(text, false)?;
    let c = app.db.lock().unwrap();
    let Some(m) = db::message_by_id(&c, id)?.filter(|m| m.from_id == user && !m.deleted) else { return Ok(()) };
    let now = now_ms();
    db::edit_message(&c, id, text, now)?;
    support::consult::changed(app, &c, id);
    broadcast_conv(app, &c, m.conv, None, |t| event("message.edited", json!({"id": id, "target": t, "text": text, "edited": now})))
}

pub(crate) fn bridge_delete(app: &App, id: i64, user: i64) -> Result<(), ApiError> {
    let c = app.db.lock().unwrap();
    let Some(m) = db::message_by_id(&c, id)?.filter(|m| m.from_id == user && !m.deleted) else { return Ok(()) };
    db::delete_message(&c, id)?;
    support::consult::changed(app, &c, id);
    broadcast_conv(app, &c, m.conv, None, |t| event("message.deleted", json!({"id": id, "target": t, "by": m.from})))
}

/// A message from the server's own account into a channel (tournament announcements):
/// the account need not be a member.
pub fn post_system_channel(app: &App, channel: i64, text: &str, extra: Option<&Value>) -> Result<i64, ApiError> {
    check_text(text, false)?;
    let c = app.db.lock().unwrap();
    let sys = later::system_account(&c)?;
    let conv = Conv::Channel(channel);
    e2ee_ch::plain_refused(&c, conv, extra)?;
    let now = now_ms();
    let id = db::insert_message_extra(&c, conv, sys, text, None, None, extra, now)?;
    privacy::on_insert(&c, conv, id, now)?;
    let row = db::message_by_id(&c, id)?.expect("just inserted");
    let m = message_proto(app, &c, &row, 0)?;
    let frame = event("message.new", json!({ "message": m }));
    let users = participants(&c, conv)?;
    app.hub.send_users(&store::readers(app, &c, conv, users.clone()), &frame, None);
    inbox::on_message(app, &c, &row, &users);
    Ok(id)
}

/// A short note (e.g. a call record) from `from` in the private conversation with `to`.
pub fn post_dm_notice(app: &App, from: i64, to: i64, text: &str) -> Result<i64, ApiError> {
    let c = app.db.lock().unwrap();
    let Some(dm) = db::dm_id(&c, from, to, true)? else { return Err(ApiError::new(code::FORBIDDEN, tx!("guest.err.no_private"))) };
    let conv = Conv::Dm(dm);
    let now = now_ms();
    let id = db::insert_message(&c, conv, from, text, None, now)?;
    privacy::on_insert(&c, conv, id, now)?;
    db::set_read(&c, from, conv, id)?;
    let row = db::message_by_id(&c, id)?.expect("just inserted");
    for u in [from, to] {
        let m = message_proto(app, &c, &row, u)?;
        app.hub.send_user(u, &event("message.new", json!({ "message": m })), None);
    }
    Ok(id)
}

/// Announces that `user` joined `channel` (used when the admin panel adds a bot).
pub fn announce_join(app: &App, channel: &str, user: i64) {
    notify_member_joined(app, channel, user);
}

fn check_text(text: &str, allow_empty: bool) -> Result<(), ApiError> {
    if text.chars().count() > MAX_TEXT {
        return Err(ApiError::new(code::TOO_LARGE, tx!("error.message_long")));
    }
    if !allow_empty && text.trim().is_empty() {
        return Err(bad(tx!("error.message_empty")));
    }
    Ok(())
}

fn msg_send(app: &App, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    send_message(app, &me, p, Some(conn.id))
}

/// Sends a message as `me` (from a client, or later from the schedule). `skip` is the
/// connection that sent it, which gets the message in the reply instead of an event.
pub(crate) fn send_message(app: &App, me: &AuthUser, p: &Value, skip: Option<u64>) -> R {
    send_message_ext(app, me, p, skip, None)
}

/// Bots and webhooks may attach cards and buttons (karar 0047 §2); people may not.
/// Cards and component rows.
type Rich = (Vec<Value>, Vec<Value>);

fn rich_parts(c: &Connection, me: i64, p: &Value) -> Result<Option<Rich>, ApiError> {
    let get = |k: &str| p.get(k).or_else(|| p.get("extra").and_then(|x| x.get(k))).filter(|v| !v.is_null());
    let (e, k) = (get("embeds"), get("components"));
    if e.is_none() && k.is_none() {
        return Ok(None);
    }
    let kind = db::user_by_id(c, me)?.map(|u| u.kind).unwrap_or_default();
    if kind != "bot" {
        return Err(ApiError::new(code::FORBIDDEN, tx!("error.embeds_bots_only")));
    }
    let embeds = match e {
        Some(v) => crate::embeds::sanitize(v).map_err(bad)?,
        None => vec![],
    };
    let comps = match k {
        Some(v) => crate::components::sanitize(v, false).map_err(bad)?,
        None => vec![],
    };
    Ok(Some((embeds, comps)))
}

/// [`send_message`] with fields the server adds itself (`extra.interaction`, `extra.command`).
pub(crate) fn send_message_ext(app: &App, me: &AuthUser, p: &Value, skip: Option<u64>, add: Option<serde_json::Map<String, Value>>) -> R {
    let target = s(p, "target")?;
    let text = os(p, "text").unwrap_or("");
    let reply_to = p.get("reply_to").and_then(Value::as_i64);
    let thread = p.get("thread").and_then(Value::as_i64);
    let nonce = p.get("nonce").cloned();
    let attachments: Vec<String> = p
        .get("attachments")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    if attachments.len() > 10 {
        return Err(bad(tx!("error.attachments_max")));
    }
    let e2ee = p.get("e2ee").filter(|v| !v.is_null()).cloned();
    let now = now_ms();
    let c = app.db.lock().unwrap();
    let rich = rich_parts(&c, me.id, p)?;
    let special = p.get("poll").is_some() || p.get("forward").is_some() || e2ee.is_some() || rich.as_ref().is_some_and(|r| !r.0.is_empty());
    check_text(text, !attachments.is_empty() || special)?;
    if let Some(name) = target.strip_prefix('@') {
        if let Some(other) = db::user_by_name(&c, name)? {
            check_block(&c, me.id, other.id)?;
        }
    }
    let conv = resolve(&c, me, target, true)?.expect("created");
    moderation::check_verification(app, &c, me.id)?;
    let mut extra = serde_json::Map::new();
    let mut text = text.to_string();
    // An end-to-end encrypted channel (4.2, PROTOCOL §39) takes only `e2ee` with `v: 3`:
    // no plain text (older apps are told to update), nothing the server would have to read.
    let enc_ch = e2ee_ch::of(&c, conv)?;
    if let Some(info) = &enc_ch {
        let Some(e) = e2ee.as_ref().filter(|e| e.get("v").and_then(Value::as_i64) == Some(3)) else {
            return Err(ApiError::new(code::FORBIDDEN, tx!("error.e2ee_channel_plain")));
        };
        if p.get("poll").is_some() || p.get("forward").is_some() || p.get("voice").is_some() || rich.is_some() || add.is_some() {
            return Err(bad(tx!("error.e2ee_channel_feature")));
        }
        let payload = e2ee_ch::check_payload(e, info)?;
        e2ee_ch::check_device(&c, me.id, payload["d"].as_str().unwrap_or(""))?;
        extra.insert("e2ee_ch".into(), payload);
        text.clear();
    } else if let Some(e) = e2ee {
        // End-to-end encrypted (karar 0043): only in private chats, and the server keeps
        // no readable text.
        if e.get("v").and_then(Value::as_i64) == Some(3) {
            return Err(bad(tx!("error.e2ee_channel_not")));
        }
        if !matches!(conv, Conv::Dm(_)) {
            return Err(bad(tx!("error.e2ee_private_only")));
        }
        let payload = crate::api::e2ee::check_payload(&e)?;
        if let Conv::Dm(_) = conv {
            let other = participants(&c, conv)?.into_iter().find(|u| *u != me.id).unwrap_or(me.id);
            crate::api::e2ee::check_devices(&c, me.id, other, &payload)?;
        }
        extra.insert("e2ee".into(), payload);
        text.clear();
    }
    let mut chan_perms = perms::ALL;
    if let Conv::Channel(ch) = conv {
        if let Some((_, Some(until))) = db::membership(&c, ch, me.id)? {
            if until > now {
                return Err(ApiError::new(code::MUTED, tx!("error.muted_here")));
            }
        }
        let row = db::channel_by_id(&c, ch)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_channel")))?;
        let mine = ch_perms(&c, &row, me.id)?;
        chan_perms = mine;
        if row.kind == "ptt" {
            // Telsiz channels take clips from `ptt.send` only (karar 0051 §B).
            return Err(bad(tx!("error.ptt_no_text")));
        }
        let forum = row.kind == "forum";
        let wanted = if thread.is_some() { perms::THREADS } else { perms::SEND } | if attachments.is_empty() { 0 } else { perms::ATTACH };
        if mine & wanted != wanted {
            return Err(ApiError::new(
                code::FORBIDDEN,
                if mine & perms::SEND == 0 { tx!("error.cannot_write_here") } else { tx!("error.cannot_here") },
            ));
        }
        // Slow mode: people who manage the channel or its messages are not slowed down.
        if row.slowmode > 0 && thread.is_none() && mine & (perms::MANAGE_CHANNEL | perms::MANAGE_MESSAGES) == 0 {
            if let Some(last) = db::last_message_time(&c, ch, me.id)? {
                let wait = last + row.slowmode * 1000 - now;
                if wait > 0 {
                    return Err(ApiError::new(code::RATE_LIMITED, tx!("error.slowmode_wait", seconds = (wait + 999) / 1000)));
                }
            }
        }
        // Forum channels: the main timeline holds titled posts; talk happens in their threads.
        if forum && thread.is_none() {
            let title = os(p, "title").unwrap_or("").trim();
            if title.is_empty() || title.chars().count() > 100 {
                return Err(bad(tx!("error.forum_title")));
            }
            extra.insert("title".into(), json!(title));
            let tags: Vec<String> = p
                .get("tags")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).filter(|t| row.tags.iter().any(|x| x == t)).take(5).map(str::to_string).collect())
                .unwrap_or_default();
            if !tags.is_empty() {
                extra.insert("tags".into(), json!(tags));
            }
        }
    }
    if let Some(v) = p.get("voice") {
        if chan_perms & perms::VOICE_MESSAGES == 0 {
            return Err(ApiError::new(code::FORBIDDEN, tx!("error.cannot_send_voice")));
        }
        let duration = v.get("duration").and_then(Value::as_i64).unwrap_or(0);
        if !(1..=300_000).contains(&duration) || attachments.len() != 1 {
            return Err(bad(tx!("error.voice_message_rules")));
        }
        let mime: Option<String> = c.query_row_cached("SELECT mime FROM attachments WHERE id = ?1", [&attachments[0]], |r| r.get(0)).optional()?;
        if !mime.is_some_and(|m| m.starts_with("audio/")) {
            return Err(bad(tx!("error.voice_message_audio")));
        }
        let wave: Vec<u8> = v
            .get("waveform")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_u64).take(64).map(|x| x.min(255) as u8).collect())
            .unwrap_or_default();
        extra.insert("voice".into(), json!({"duration": duration, "waveform": wave}));
    }
    if let Some(pl) = p.get("poll") {
        if chan_perms & perms::POLLS == 0 {
            return Err(ApiError::new(code::FORBIDDEN, tx!("error.cannot_start_polls")));
        }
        let question = pl.get("question").and_then(Value::as_str).unwrap_or("").trim();
        let options: Vec<String> = pl
            .get("options")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect())
            .unwrap_or_default();
        if question.is_empty() || question.chars().count() > 300 || !(2..=10).contains(&options.len()) || options.iter().any(|o| o.chars().count() > 100) {
            return Err(bad(tx!("error.poll_rules")));
        }
        let hours = pl.get("hours").and_then(Value::as_i64).unwrap_or(24).clamp(1, 24 * 30);
        extra.insert(
            "poll".into(),
            json!({
                "question": question, "options": options,
                "multi": pl.get("multi").and_then(Value::as_bool).unwrap_or(false),
                "anonymous": pl.get("anonymous").and_then(Value::as_bool).unwrap_or(false),
                "ends": now + hours * 3_600_000,
            }),
        );
        if text.trim().is_empty() {
            text = question.to_string();
        }
    }
    if let Some(fid) = p.get("forward").and_then(Value::as_i64) {
        let src = db::message_by_id(&c, fid)?.filter(|m| !m.deleted).ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_message")))?;
        if !can_see(&c, me, src.conv)? {
            return Err(ApiError::new(code::NOT_FOUND, tx!("error.no_such_message")));
        }
        if db::is_encrypted(src.extra.as_ref()) {
            // The server cannot read it; the app copies the text instead.
            return Err(bad(tx!("error.e2ee_no_forward")));
        }
        let place = match src.conv {
            Conv::Channel(ch) => db::channel_by_id(&c, ch)?.map(|x| x.name).unwrap_or_default(),
            Conv::Dm(_) => String::new(),
        };
        let pu = app.public_url();
        extra.insert(
            "forward".into(),
            json!({
                "id": src.id, "from": src.from, "channel": place, "ts": src.ts, "text": src.text,
                "attachments": db::attachments_of(&c, src.id, &pu)?,
                "voice": src.extra.as_ref().and_then(|x| x.get("voice")).cloned(),
            }),
        );
    }
    if let Some(r) = reply_to {
        match db::message_by_id(&c, r)? {
            Some(m) if m.conv == conv && m.thread == thread => {}
            _ => return Err(bad(tx!("error.bad_reply_to"))),
        }
    }
    if let Some(t) = thread {
        match db::message_by_id(&c, t)? {
            Some(m) if m.conv == conv && m.thread.is_none() && !m.deleted => {}
            _ => return Err(bad(tx!("error.bad_thread"))),
        }
    }
    for a in &attachments {
        match db::attachment_owner_unattached(&c, a)? {
            Some((owner, true)) if owner == me.id => {}
            _ => return Err(bad(tx!("error.attachment_not_yours", id = a))),
        }
    }
    if let Some((embeds, comps)) = rich {
        if text.trim().is_empty() && attachments.is_empty() {
            // A card-only message gets the first card's title as its text (notifications,
            // search, IRC); apps hide it under the card.
            text = crate::embeds::summary(&embeds);
        }
        if !embeds.is_empty() {
            extra.insert("embeds".into(), Value::Array(embeds));
        }
        if !comps.is_empty() {
            extra.insert("components".into(), Value::Array(comps));
        }
    }
    if let Some(add) = add {
        extra.extend(add);
    }
    // Auto-moderation (karar 0048): channel messages from people, before they are stored.
    let title = extra.get("title").and_then(Value::as_str).map(|t| format!("{t}\n")).unwrap_or_default();
    community_api::automod(app, &c, me, conv, &format!("{title}{text}"), !attachments.is_empty(), chan_perms)?;
    let extra = if extra.is_empty() { None } else { Some(Value::Object(extra)) };
    let id = db::insert_message_extra(&c, conv, me.id, &text, reply_to, thread, extra.as_ref(), now)?;
    privacy::on_insert(&c, conv, id, now)?;
    for a in &attachments {
        db::attach(&c, a, id)?;
    }
    // Sending counts as reading up to your own message.
    db::set_read(&c, me.id, conv, id)?;
    let row = db::message_by_id(&c, id)?.expect("just inserted");
    let users = participants(&c, conv)?;
    let readers = store::readers(app, &c, conv, users.clone());
    send_new(app, &c, &row, &readers, me.id, nonce.as_ref(), skip)?;
    push::on_message(app, &c, &row, &users);
    inbox::on_message(app, &c, &row, &users);
    if let Some(t) = thread {
        thread_changed(app, &c, conv, t)?;
    }
    // Store bots (levels) and Lua scripts see people's messages (karar 0048 §F).
    store::on_message(app, &row, db::user_by_id(&c, me.id)?.is_some_and(|u| u.kind == "user"));
    let mine = message_proto(app, &c, &row, me.id)?;
    drop(c);
    // An answer to a support agent's question goes to the customer's conversation too (5.1).
    support::consult::answered(app, &row);
    Ok(json!({ "message": mine }))
}

/// A poll as `viewer` sees it.
fn poll_view(c: &Connection, m: &db::MessageRow, viewer: i64) -> Result<Option<Value>, ApiError> {
    let Some(pl) = m.extra.as_ref().and_then(|x| x.get("poll")) else { return Ok(None) };
    let options: Vec<String> = pl.get("options").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default();
    let anonymous = pl.get("anonymous").and_then(Value::as_bool).unwrap_or(false);
    let mut counts = vec![0i64; options.len()];
    let mut voters: Vec<Vec<String>> = vec![vec![]; options.len()];
    let mut mine = vec![];
    let mut people = std::collections::HashSet::new();
    let mut st = c.prepare_cached("SELECT v.option, v.user_id, u.username FROM poll_votes v JOIN users u ON u.id = v.user_id WHERE v.message_id = ?1 ORDER BY v.ts")?;
    for row in st.query_map([m.id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?)))? {
        let (o, u, name) = row?;
        let Some(slot) = counts.get_mut(o as usize) else { continue };
        *slot += 1;
        people.insert(u);
        if u == viewer {
            mine.push(o);
        }
        if !anonymous && voters[o as usize].len() < 50 {
            voters[o as usize].push(name);
        }
    }
    let ends = pl.get("ends").and_then(Value::as_i64).unwrap_or(0);
    Ok(Some(json!({
        "question": pl.get("question"), "multi": pl.get("multi"), "anonymous": anonymous, "ends": ends,
        "closed": now_ms() >= ends, "voters": people.len(), "mine": mine,
        "options": options.iter().enumerate().map(|(i, t)| json!({"text": t, "votes": counts[i], "who": if anonymous { json!(null) } else { json!(voters[i]) }})).collect::<Vec<_>>(),
    })))
}

fn msg_vote(app: &App, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let id = i(p, "id")?;
    let picks: Vec<i64> = p.get("options").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_i64).collect()).unwrap_or_default();
    let c = app.db.lock().unwrap();
    let m = db::message_by_id(&c, id)?.filter(|m| !m.deleted).ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_message")))?;
    if !can_see(&c, &me, m.conv)? {
        return Err(ApiError::new(code::NOT_FOUND, tx!("error.no_such_message")));
    }
    let pl = m.extra.as_ref().and_then(|x| x.get("poll")).ok_or_else(|| bad(tx!("error.not_a_poll")))?;
    let n = pl.get("options").and_then(Value::as_array).map(Vec::len).unwrap_or(0) as i64;
    if now_ms() >= pl.get("ends").and_then(Value::as_i64).unwrap_or(0) {
        return Err(ApiError::new(code::FORBIDDEN, tx!("error.poll_ended")));
    }
    let multi = pl.get("multi").and_then(Value::as_bool).unwrap_or(false);
    if picks.iter().any(|o| *o < 0 || *o >= n) || (!multi && picks.len() > 1) {
        return Err(bad(tx!("error.poll_pick")));
    }
    c.execute("DELETE FROM poll_votes WHERE message_id = ?1 AND user_id = ?2", rusqlite::params![id, me.id])?;
    for o in &picks {
        c.execute("INSERT OR IGNORE INTO poll_votes (message_id, user_id, option, ts) VALUES (?1, ?2, ?3, ?4)", rusqlite::params![id, me.id, o, now_ms()])?;
    }
    // The votes are read once: the view differs from person to person only in their own
    // picks (`mine`), so everyone who has not voted gets the same frame.
    let base = poll_view(&c, &m, 0)?.unwrap_or_default();
    let shown = base["options"].as_array().map_or(0, Vec::len) as i64;
    let mut mine: std::collections::HashMap<i64, Vec<i64>> = std::collections::HashMap::new();
    let mut st = c.prepare_cached("SELECT user_id, option FROM poll_votes WHERE message_id = ?1 ORDER BY ts")?;
    for row in st.query_map([id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
        let (u, o) = row?;
        if (0..shown).contains(&o) {
            mine.entry(u).or_default().push(o);
        }
    }
    drop(st);
    let view_for = |u: i64| {
        let mut v = base.clone();
        v["mine"] = json!(mine.get(&u).cloned().unwrap_or_default());
        v
    };
    let readers = store::readers(app, &c, m.conv, participants(&c, m.conv)?);
    let shared_target = match m.conv {
        Conv::Channel(_) => Some(target_for(&c, m.conv, 0)?),
        Conv::Dm(_) => None,
    };
    let mut others = Vec::new();
    for u in readers {
        match &shared_target {
            Some(_) if !mine.contains_key(&u) => others.push(u),
            Some(t) => app.hub.send_user(u, &event("poll.updated", json!({"id": id, "target": t, "poll": view_for(u)})), None),
            None => app.hub.send_user(u, &event("poll.updated", json!({"id": id, "target": target_for(&c, m.conv, u)?, "poll": view_for(u)})), None),
        }
    }
    if let Some(t) = &shared_target {
        app.hub.send_users(&others, &event("poll.updated", json!({"id": id, "target": t, "poll": view_for(0)})), None);
    }
    Ok(json!({ "poll": view_for(me.id) }))
}

/// A plain-text edit (`msg.edit` without `e2ee`): never of an encrypted message, and never
/// in an end-to-end encrypted channel, where a message from before encryption was turned
/// on would otherwise take new plain text the members think is protected (4.2, §39).
fn plain_edit_allowed(c: &Connection, m: &db::MessageRow) -> Result<(), ApiError> {
    if db::is_encrypted(m.extra.as_ref()) {
        return Err(bad(tx!("error.e2ee_edit")));
    }
    if e2ee_ch::of(c, m.conv)?.is_some() {
        return Err(ApiError::new(code::FORBIDDEN, tx!("error.e2ee_channel_edit_plain")));
    }
    Ok(())
}

fn msg_edit(app: &App, conn: &Conn, p: &Value) -> R {
    if let Some(e) = p.get("e2ee").filter(|v| !v.is_null()) {
        return e2ee::edit(app, conn, i(p, "id")?, e);
    }
    let me = conn.me()?.clone();
    let id = i(p, "id")?;
    {
        let c = app.db.lock().unwrap();
        if let Some(rich) = rich_parts(&c, me.id, p)? {
            let m = db::message_by_id(&c, id)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_message")))?;
            if m.from_id != me.id || m.deleted {
                return Err(ApiError::new(code::FORBIDDEN, tx!("error.edit_own_only")));
            }
            plain_edit_allowed(&c, &m)?;
            let get = |k: &str| p.get(k).or_else(|| p.get("extra").and_then(|x| x.get(k))).is_some_and(|v| !v.is_null());
            let embeds = get("embeds").then_some(rich.0);
            let comps = get("components").then_some(rich.1);
            if let Some(t) = os(p, "text") {
                check_text(t, embeds.as_ref().is_some_and(|e| !e.is_empty()))?;
            }
            commands::edit_rich(app, &c, &m, os(p, "text"), embeds, comps)?;
            return Ok(json!({}));
        }
    }
    let text = s(p, "text")?;
    check_text(text, false)?;
    let now = now_ms();
    let c = app.db.lock().unwrap();
    let m = db::message_by_id(&c, id)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_message")))?;
    if m.from_id != me.id || m.deleted {
        return Err(ApiError::new(code::FORBIDDEN, tx!("error.edit_own_only")));
    }
    if !can_see(&c, &me, m.conv)? {
        return Err(ApiError::new(code::NOT_MEMBER, tx!("error.not_in_conversation")));
    }
    plain_edit_allowed(&c, &m)?;
    db::edit_message(&c, id, text, now)?;
    support::consult::changed(app, &c, id);
    broadcast_conv(app, &c, m.conv, None, |t| event("message.edited", json!({"id": id, "target": t, "text": text, "edited": now})))?;
    Ok(json!({}))
}

fn msg_delete(app: &App, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let id = i(p, "id")?;
    let c = app.db.lock().unwrap();
    let m = db::message_by_id(&c, id)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_message")))?;
    if m.deleted {
        return Ok(json!({}));
    }
    let allowed = m.from_id == me.id
        || match m.conv {
            Conv::Channel(ch) => ch_perms_id(&c, ch, me.id)? & perms::MANAGE_MESSAGES != 0 && outranks(&c, ch, me.id, m.from_id)?,
            Conv::Dm(_) => false,
        };
    if !allowed {
        return Err(ApiError::new(code::FORBIDDEN, tx!("error.cannot_delete_message")));
    }
    db::delete_message(&c, id)?;
    support::consult::changed(app, &c, id);
    if m.from_id != me.id {
        let author = db::user_by_id(&c, m.from_id)?.map(|u| u.username).unwrap_or_default();
        let text: String = m.text.chars().take(200).collect();
        crate::audit::log(&c, me.id, "message.delete", Some(&author), json!({"target": target_for(&c, m.conv, me.id)?, "text": text}))?;
    }
    if m.pinned {
        db::set_pinned(&c, id, None, 0)?;
    }
    broadcast_conv(app, &c, m.conv, None, |t| event("message.deleted", json!({"id": id, "target": t, "by": me.username})))?;
    if let Some(t) = m.thread {
        thread_changed(app, &c, m.conv, t)?;
    }
    Ok(json!({}))
}

/// Pin or unpin: operators in channels, either person in a private conversation.
fn msg_pin(app: &App, conn: &Conn, p: &Value, pin: bool) -> R {
    let me = conn.me()?.clone();
    let id = i(p, "id")?;
    let c = app.db.lock().unwrap();
    let m = db::message_by_id(&c, id)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_message")))?;
    if m.deleted || !can_see(&c, &me, m.conv)? {
        return Err(ApiError::new(code::NOT_FOUND, tx!("error.no_such_message")));
    }
    if m.thread.is_some() {
        return Err(bad(tx!("error.no_pin_in_thread")));
    }
    if let Conv::Channel(ch) = m.conv {
        if ch_perms_id(&c, ch, me.id)? & perms::MANAGE_MESSAGES == 0 {
            return Err(ApiError::new(code::FORBIDDEN, tx!("error.cannot_pin")));
        }
    }
    if pin == m.pinned {
        return Ok(json!({}));
    }
    if pin && db::pin_count(&c, m.conv)? >= 100 {
        return Err(ApiError::new(code::TOO_LARGE, tx!("error.pins_max")));
    }
    db::set_pinned(&c, id, pin.then_some(me.id), now_ms())?;
    broadcast_conv(app, &c, m.conv, None, |t| {
        event("message.pinned", json!({"id": id, "target": t, "pinned": pin, "by": me.username}))
    })?;
    Ok(json!({}))
}

fn msg_pins(app: &App, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let target = s(p, "target")?;
    let c = app.db.lock().unwrap();
    let Some(conv) = resolve(&c, &me, target, false)? else { return Ok(json!({ "messages": [] })) };
    let name = target_for(&c, conv, me.id)?;
    let mut out = Vec::new();
    for r in &db::pins(&c, conv)? {
        out.push(message_proto_in(app, &c, r, me.id, name.clone())?);
    }
    Ok(json!({ "messages": out }))
}

fn msg_react(app: &App, conn: &Conn, p: &Value, add: bool) -> R {
    let me = conn.me()?.clone();
    let id = i(p, "id")?;
    let emoji = s(p, "emoji")?.trim();
    if emoji.is_empty() || emoji.len() > 32 {
        return Err(bad(tx!("error.emoji_length")));
    }
    let c = app.db.lock().unwrap();
    let m = db::message_by_id(&c, id)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_message")))?;
    if m.deleted || !can_see(&c, &me, m.conv)? {
        return Err(ApiError::new(code::NOT_FOUND, tx!("error.no_such_message")));
    }
    if add {
        moderation::check_verification(app, &c, me.id)?;
    }
    if let Conv::Channel(ch) = m.conv {
        if add && ch_perms_id(&c, ch, me.id)? & perms::REACT == 0 {
            return Err(ApiError::new(code::FORBIDDEN, tx!("error.cannot_react")));
        }
    }
    if add {
        let existing = db::reactions(&c, id)?;
        if existing.len() >= 20 && !existing.iter().any(|r| r.emoji == emoji) {
            return Err(ApiError::new(code::TOO_LARGE, tx!("error.reactions_max")));
        }
        db::add_reaction(&c, id, me.id, emoji, now_ms())?;
    } else {
        db::remove_reaction(&c, id, me.id, emoji)?;
    }
    let reactions = db::reactions(&c, id)?;
    broadcast_conv(app, &c, m.conv, None, |t| event("reaction.updated", json!({"id": id, "target": t, "reactions": reactions})))?;
    Ok(json!({}))
}

fn msg_history(app: &App, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let target = s(p, "target")?;
    let before = p.get("before").and_then(Value::as_i64);
    let limit = p.get("limit").and_then(Value::as_u64).unwrap_or(50).clamp(1, 100) as u32;
    let c = app.db.lock().unwrap();
    let Some(conv) = resolve(&c, &me, target, false)? else { return Ok(json!({ "messages": [] })) };
    // An encrypted channel's member cannot read what was sent before they joined: those
    // lines are left out rather than shown as a page of locks (PROTOCOL §39).
    let hide = match conv {
        Conv::Channel(ch) if e2ee_ch::of(&c, conv)?.is_some() => e2ee_ch::joined(&c, ch, me.id)?,
        _ => 0,
    };
    let from = match conv {
        // What a guest is given to read is there from the start (5.4).
        Conv::Channel(ch) if conn.guest && crate::guests::reads(&c, ch, me.id)? => 0,
        _ if conn.guest => crate::guests::get(&c, me.id)?.map_or(i64::MAX, |x| x.hidden_to()),
        _ => 0,
    };
    if let Some(root) = p.get("thread").and_then(Value::as_i64) {
        let root_row = db::message_by_id(&c, root)?
            .filter(|m| m.conv == conv && m.thread.is_none())
            .ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_thread")))?;
        let rows = db::thread_history(&c, root, before, limit, hide)?;
        let name = target_for(&c, conv, me.id)?;
        let mut out = Vec::with_capacity(rows.len());
        for r in &rows {
            out.push(message_proto_in(app, &c, r, me.id, name.clone())?);
        }
        return Ok(json!({ "root": message_proto_in(app, &c, &root_row, me.id, name)?, "messages": out }));
    }
    let mut rows = db::history(&c, conv, before, limit, hide)?;
    rows.retain(|m| m.id > from);
    let name = target_for(&c, conv, me.id)?;
    let mut out = Vec::with_capacity(rows.len());
    for r in &rows {
        out.push(message_proto_in(app, &c, r, me.id, name.clone())?);
    }
    Ok(json!({ "messages": out }))
}

/// Full-text search over what the caller can see. Optional `target` narrows it to one
/// conversation, `from` to one author, `before` pages backwards.
fn msg_search(app: &App, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let query = s(p, "query")?.trim();
    if query.chars().count() > 200 {
        return Err(bad(tx!("error.query_long")));
    }
    let before = p.get("before").and_then(Value::as_i64);
    let limit = p.get("limit").and_then(Value::as_u64).unwrap_or(25).clamp(1, 50) as u32;
    let c = app.db.lock().unwrap();
    let conv = match os(p, "target") {
        Some(t) if !t.is_empty() => match resolve(&c, &me, t, false)? {
            Some(conv) => Some(conv),
            None => return Ok(json!({ "messages": [] })),
        },
        _ => None,
    };
    let from = match os(p, "from") {
        Some(f) if !f.is_empty() => match db::user_by_name(&c, f.trim_start_matches('@'))? {
            Some(u) => Some(u.id),
            None => return Ok(json!({ "messages": [] })),
        },
        _ => None,
    };
    let rows = db::search(&c, me.id, query, conv, from, before, limit)?;
    let mut out = Vec::with_capacity(rows.len());
    for r in &rows {
        out.push(message_proto(app, &c, r, me.id)?);
    }
    Ok(json!({ "messages": out }))
}

fn typing(app: &App, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let target = s(p, "target")?;
    let state = if os(p, "state") == Some("done") { "done" } else { "active" };
    let c = app.db.lock().unwrap();
    let Some(conv) = resolve(&c, &me, target, false)? else { return Ok(json!({})) };
    // Only those who may read the conversation (bots limited to some channels do not hear
    // about others), only those online, and not those who blocked me: one query each.
    let blockers: std::collections::HashSet<i64> = db::blocked_by(&c, me.id)?.into_iter().collect();
    let users: Vec<i64> = store::readers(app, &c, conv, participants(&c, conv)?)
        .into_iter()
        .filter(|u| *u != me.id && !blockers.contains(u) && app.hub.is_online(*u))
        .collect();
    match conv {
        Conv::Channel(_) => {
            let frame = event("typing", json!({"target": target_for(&c, conv, 0)?, "user": me.username, "state": state}));
            app.hub.send_users(&users, &frame, None);
        }
        Conv::Dm(_) => {
            for u in users {
                let t = target_for(&c, conv, u)?;
                app.hub.send_user(u, &event("typing", json!({"target": t, "user": me.username, "state": state})), None);
            }
        }
    }
    Ok(json!({}))
}

/// A newly verified account (or a new one on a server without e-mail checks): marked
/// verified, joined to the default channels (karar 0041), announced, logged in.
fn welcome(app: &App, conn: &mut Conn, user: db::UserRow, device: &str, now: i64) -> R {
    let mut user = user;
    {
        let c = app.db.lock().unwrap();
        db::set_verified(&c, user.id)?;
        user.verified = true;
        for name in &app.default_channels() {
            if !util::valid_channel(name) {
                continue;
            }
            match db::channel_by_name(&c, name)? {
                Some(ch) => db::add_member(&c, ch.id, user.id, "member", now)?,
                None => {
                    let id = db::insert_channel(&c, name, "text", now)?;
                    db::add_member(&c, id, user.id, "manager", now)?;
                }
            }
        }
    }
    for name in &app.default_channels() {
        notify_member_joined(app, name, user.id);
    }
    // A guest who made an account on their own connection keeps what they wrote (5.2).
    if std::mem::take(&mut conn.guest) {
        conn.session = None;
        if let Some(guest) = conn.user.take() {
            app.hub.unbind(conn.id, false);
            guests::become_member(app, guest.id, user.id);
        }
    }
    // The welcome flow's greeting goes out once the app has its `ready`.
    conn.greet = true;
    login_session(app, conn, &user, device, now)
}

/// A nudge (shake the window) or an animation (water balloon, confetti…) in a private
/// conversation. Nothing is stored: it reaches the other person's open apps or nobody.
fn fun_send(app: &App, conn: &mut Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let target = s(p, "target")?;
    if !target.starts_with('@') {
        return Err(bad(tx!("error.fun_private_only")));
    }
    let kind = s(p, "kind")?;
    let name = match kind {
        "nudge" => None,
        "wink" => match os(p, "name") {
            Some(n @ ("balloon" | "confetti" | "hearts" | "applause")) => Some(n.to_string()),
            _ => return Err(bad(tx!("error.fun_names"))),
        },
        _ => return Err(bad(tx!("error.fun_kinds"))),
    };
    if !conn.fun.take() {
        return Err(ApiError::new(code::RATE_LIMITED, tx!("error.slow_down")));
    }
    let c = app.db.lock().unwrap();
    let Some(conv) = resolve(&c, &me, target, true)? else { return Err(ApiError::new(code::NOT_FOUND, tx!("error.no_such_user"))) };
    let other = participants(&c, conv)?.into_iter().find(|u| *u != me.id).unwrap_or(me.id);
    if db::has_blocked(&c, me.id, other)? {
        return Err(ApiError::new(code::FORBIDDEN, tx!("error.you_blocked")));
    }
    if db::has_blocked(&c, other, me.id)? {
        // Looks like "offline" to the one who is blocked.
        return Ok(json!({ "delivered": false }));
    }
    let delivered = app.hub.is_online(other);
    let mut d = json!({"target": format!("@{}", me.username), "from": me.username, "kind": kind});
    if let Some(n) = &name {
        d["name"] = json!(n);
    }
    app.hub.send_user(other, &event("fun", d), None);
    Ok(json!({ "delivered": delivered }))
}

/// Blocks or unblocks someone (karar 0042). Only my own devices hear about it.
fn user_block(app: &App, conn: &Conn, on: bool, p: &Value) -> R {
    let me = conn.me()?.clone();
    let name = s(p, "user")?.trim_start_matches('@').to_string();
    let c = app.db.lock().unwrap();
    let other = db::user_by_name(&c, &name)?.filter(|u| u.kind == "user").ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_user_named", user = name)))?;
    if other.id == me.id {
        return Err(bad(tx!("error.cannot_block_self")));
    }
    db::set_block(&c, me.id, other.id, on, now_ms())?;
    let blocks = db::blocked_names(&c, me.id)?;
    app.hub.send_user(me.id, &event("blocks.changed", json!({ "blocks": blocks })), Some(conn.id));
    Ok(json!({ "blocks": blocks }))
}

/// Who may call me: "everyone" (default), "contacts" (people who wrote to me in private)
/// or "nobody" (karar 0042).
fn privacy_set(app: &App, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let c = app.db.lock().unwrap();
    if let Some(calls) = os(p, "calls") {
        if !matches!(calls, "everyone" | "contacts" | "nobody") {
            return Err(bad(tx!("error.calls_setting")));
        }
        db::set_call_policy(&c, me.id, calls)?;
    }
    let privacy = json!({"calls": db::call_policy(&c, me.id)?});
    app.hub.send_user(me.id, &event("privacy.changed", privacy.clone()), Some(conn.id));
    Ok(json!({ "privacy": privacy }))
}

fn read_mark(app: &App, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let target = s(p, "target")?;
    let id = i(p, "id")?;
    let c = app.db.lock().unwrap();
    let Some(conv) = resolve(&c, &me, target, false)? else { return Ok(json!({})) };
    let before = db::last_read(&c, me.id, conv)?.unwrap_or(0);
    let last = db::set_read(&c, me.id, conv, id)?;
    let t = target_for(&c, conv, me.id)?;
    app.hub.send_user(me.id, &event("read.updated", json!({"target": t, "last_read": last})), Some(conn.id));
    // Reading a private conversation can change the inbox badge on every device.
    if let Conv::Dm(dm) = conv {
        if last > before && db::has_messages_from_other(&c, dm, me.id, before, last)? {
            inbox::send_counts(app, &c, me.id, None);
        }
    }
    Ok(json!({ "last_read": last }))
}

// ------------------------------------------------------------------ presence and profile

fn presence_set(app: &App, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let status = s(p, "status")?;
    if !matches!(status, "online" | "away" | "dnd") {
        return Err(bad(tx!("error.status_values")));
    }
    let message = os(p, "message").map(|m| m.chars().take(128).collect::<String>()).filter(|m| !m.is_empty());
    app.hub.set_status(me.id, status, message);
    broadcast_presence(app, me.id);
    Ok(json!({}))
}

fn profile_get(app: &App, p: &Value) -> R {
    let c = app.db.lock().unwrap();
    let u = user_arg(&c, p)?;
    if !u.verified {
        return Err(ApiError::new(code::NOT_FOUND, tx!("error.no_such_user")));
    }
    Ok(json!({ "user": u.to_proto(&app.public_url()), "presence": presence_of(app, &c, u.id)? }))
}

fn profile_set(app: &App, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let display = os(p, "display_name").map(str::trim);
    let about = os(p, "about").map(str::trim);
    if display.is_some_and(|d| d.chars().count() > 64) {
        return Err(ApiError::new(code::TOO_LARGE, tx!("error.display_name_long")));
    }
    if about.is_some_and(|a| a.chars().count() > 300) {
        return Err(ApiError::new(code::TOO_LARGE, tx!("error.about_long")));
    }
    let c = app.db.lock().unwrap();
    db::set_profile(&c, me.id, display, about)?;
    let user = db::user_by_id(&c, me.id)?.expect("exists").to_proto(&app.public_url());
    let peers = db::peers(&c, me.id)?;
    drop(c);
    let frame = event("profile.updated", json!({ "user": user }));
    app.hub.send_users(&peers, &frame, None);
    app.hub.send_user(me.id, &frame, Some(conn.id));
    Ok(json!({ "user": user }))
}

/// A bot, a webhook or (5.3) a person has a new username: whoever shares a conversation with it is told, so that
/// member lists, messages on screen and private chats follow.
pub fn account_renamed(app: &App, user: i64, old: &str) {
    let c = app.db.lock().unwrap();
    let (Ok(Some(u)), Ok(peers)) = (db::user_by_id(&c, user), db::peers(&c, user)) else { return };
    drop(c);
    let frame = event("user.renamed", json!({"old": old, "name": u.username}));
    app.hub.send_users(&peers, &frame, None);
    // Their own open apps too: what they wrote stays theirs on screen.
    if u.kind == "user" {
        app.hub.send_user(user, &frame, None);
    }
}

/// Sent after an avatar upload (from the HTTP side).
pub fn profile_changed(app: &App, user: i64) {
    let c = app.db.lock().unwrap();
    let Ok(Some(u)) = db::user_by_id(&c, user) else { return };
    let Ok(peers) = db::peers(&c, user) else { return };
    drop(c);
    let frame = event("profile.updated", json!({ "user": u.to_proto(&app.public_url()) }));
    app.hub.send_users(&peers, &frame, None);
    app.hub.send_user(user, &frame, None);
}

fn audit_list(app: &App, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let c = app.db.lock().unwrap();
    need_server(&c, me.id, perms::AUDIT, &tx!("error.cannot_see_audit"))?;
    let actor = match os(p, "actor") {
        Some(name) => Some(db::user_by_name(&c, name)?.map(|u| u.id).unwrap_or(-1)),
        None => None,
    };
    let mut entries = crate::audit::list(&c, p.get("before").and_then(Value::as_i64), actor, os(p, "action"), p.get("limit").and_then(Value::as_i64).unwrap_or(50))?;
    // Message text in an entry (a deleted message, an automod catch) is shown only to those
    // who may read where it was written; admins see everything.
    if perms::base(&c, me.id)? & perms::ADMIN == 0 {
        let mut seen: std::collections::HashMap<String, bool> = std::collections::HashMap::new();
        for e in entries.iter_mut() {
            let Some(data) = e.get_mut("data").and_then(Value::as_object_mut) else { continue };
            if !data.contains_key("text") && !data.contains_key("detail") {
                continue;
            }
            let place = ["target", "channel"].iter().find_map(|k| data.get(*k).and_then(Value::as_str)).unwrap_or("").to_string();
            let visible = if place.starts_with('#') {
                match seen.get(&place) {
                    Some(v) => *v,
                    None => {
                        let v = match db::channel_by_name(&c, &place)? {
                            Some(ch) => perms::channel(&c, &ch, me.id)? & perms::VIEW != 0,
                            None => false,
                        };
                        seen.insert(place.clone(), v);
                        v
                    }
                }
            } else {
                // A private conversation is hidden; text written nowhere in particular (an
                // announcement to everyone) is not.
                place.is_empty()
            };
            if !visible {
                data.remove("text");
                data.remove("detail");
            }
        }
    }
    Ok(json!({ "entries": entries }))
}

// ------------------------------------------------------------------ invites

fn require_admin(c: &Connection, me: &AuthUser) -> Result<(), ApiError> {
    need_server(c, me.id, perms::INVITE, &tx!("error.cannot_manage_invites"))
}

/// Does this invite still admit someone? Besides uses and time, the person who made it must
/// still be an active member allowed to invite (invites made on the command line, with no
/// maker, are the owner's).
fn invite_usable(c: &Connection, code: &str, now: i64) -> Result<bool, ApiError> {
    let row: Option<(Option<i64>, i64, i64)> = c
        .query_row_cached("SELECT created_by, uses_left, expires FROM invites WHERE code = ?1", [code.trim().to_uppercase()], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .optional()?;
    let Some((by, uses, expires)) = row else { return Ok(false) };
    if uses <= 0 || expires <= now {
        return Ok(false);
    }
    let Some(by) = by else { return Ok(true) };
    let active = db::user_by_id(c, by)?.is_some_and(|u| u.verified && u.kind == "user") && db::active_suspension(c, by, now)?.is_none();
    Ok(active && perms::base(c, by)? & perms::INVITE != 0)
}

fn invite_json(code: &str, by: Option<&str>, uses: i64, expires: i64, created: i64) -> Value {
    json!({"code": code, "created_by": by, "uses_left": uses, "expires": expires, "created": created})
}

fn invite_create(app: &App, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let uses = p.get("uses").and_then(Value::as_i64).unwrap_or(1);
    let hours = p.get("hours").and_then(Value::as_i64).unwrap_or(168);
    if !(1..=1000).contains(&uses) || !(1..=24 * 365).contains(&hours) {
        return Err(bad(tx!("error.invite_limits")));
    }
    let c = app.db.lock().unwrap();
    require_admin(&c, &me)?;
    let now = now_ms();
    let code_str = util::new_invite_code();
    let expires = now + hours * 3_600_000;
    db::insert_invite(&c, &code_str, Some(me.id), uses, expires, now)?;
    Ok(json!({ "invite": invite_json(&code_str, Some(&me.username), uses, expires, now) }))
}

fn invite_list(app: &App, conn: &Conn) -> R {
    let me = conn.me()?.clone();
    let c = app.db.lock().unwrap();
    require_admin(&c, &me)?;
    let list: Vec<Value> = db::invites(&c)?
        .into_iter()
        .map(|(code, by, uses, expires, created)| invite_json(&code, by.as_deref(), uses, expires, created))
        .collect();
    Ok(json!({ "invites": list }))
}

fn invite_revoke(app: &App, conn: &Conn, p: &Value) -> R {
    let me = conn.me()?.clone();
    let c = app.db.lock().unwrap();
    require_admin(&c, &me)?;
    if !db::delete_invite(&c, s(p, "code")?)? {
        return Err(ApiError::new(code::NOT_FOUND, tx!("error.no_such_invite")));
    }
    Ok(json!({}))
}

/// Used by HTTP upload endpoints.
pub fn user_for_token(app: &App, token: &str) -> Option<db::UserRow> {
    let c = app.db.lock().unwrap();
    let (_, uid) = db::session_by_token(&c, &util::sha256_hex(token), now_ms()).ok()??;
    db::user_by_id(&c, uid).ok()?.filter(|u| u.verified && db::active_suspension(&c, u.id, now_ms()).ok().flatten().is_none())
}
