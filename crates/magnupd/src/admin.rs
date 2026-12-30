//! The web side (karar 0035): setup screen API, admin panel API, the download site.
//!
//! * `/setup` — first setup, guarded by the one-time setup key
//! * `/dashboard` — admin panel for the owner and admins (their normal account)
//! * `/` — a small public page about this server (or the setup screen before setup)
//!
//! The magnup.com website is a separate project (`site/` in the repository).

use crate::settings::{clean_domain, MailSettings, Settings};
use crate::util::{self, now_ms};
use crate::{db, dns, mail, App};
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

#[path = "admin_games.rs"]
mod games_admin;
#[path = "admin_guests.rs"]
mod guests_admin;
#[path = "admin_brand.rs"]
mod brand_admin;
#[path = "admin_users.rs"]
mod users_admin;
#[path = "admin_system.rs"]
mod system_admin;
#[path = "admin_backup.rs"]
mod backup_admin;
#[path = "admin_content.rs"]
mod content_admin;
#[path = "admin_commands.rs"]
mod commands_admin;
#[path = "admin_privacy.rs"]
mod privacy_admin;
#[path = "admin_community.rs"]
mod community_admin;
#[path = "admin_store.rs"]
mod store_admin;
#[path = "admin_support.rs"]
mod support_admin;
pub use support_admin::routes as support_routes;

pub use backup_admin::auto as auto_backup;
pub use community_admin::routes as community_routes;
pub use store_admin::routes as store_routes;
pub use content_admin::send_announcement;
pub use system_admin::LogRing;
pub use users_admin::suspension_error;

const PANEL_HTML: &str = include_str!("../web/panel.html");
const MASCOT_SVG: &str = include_str!("../../../app/assets/brand/maskot.svg");


type Res = Result<Json<Value>, Response>;

/// An error for the panel. `msg` may be a deferred text (crate::i18n): the HTTP layer
/// renders it in the panel's language.
fn fail(status: StatusCode, msg: impl AsRef<str>) -> Response {
    (status, Json(json!({ "error": msg.as_ref() }))).into_response()
}

fn bad(msg: impl AsRef<str>) -> Response {
    fail(StatusCode::BAD_REQUEST, msg)
}

fn internal<E: std::fmt::Display>(e: E) -> Response {
    tracing::error!("yönetim: {e}");
    fail(StatusCode::INTERNAL_SERVER_ERROR, tx!("admin.err.internal"))
}

// ------------------------------------------------------------------ pages

pub async fn index(State(app): State<Arc<App>>, headers: HeaderMap) -> Response {
    if !app.setup_done() {
        return Redirect::temporary("/setup").into_response();
    }
    Html(panel_page(&headers)).into_response()
}

pub async fn panel(headers: HeaderMap) -> Html<&'static str> {
    Html(panel_page(&headers))
}

/// The panel's translations (docs/COK-DIL.md §5): `web/locales/<lang>.json`, English first.
const PANEL_LOCALES: &[(&str, &str, &str)] = &[("en", "English", include_str!("../web/locales/en.json")), ("tr", "Türkçe", include_str!("../web/locales/tr.json"))];

/// The panel's language: its cookie (set by the language menu), then the browser's
/// `Accept-Language`, then the server's default.
fn panel_lang(headers: &HeaderMap) -> &'static str {
    let cookie = headers.get(header::COOKIE).and_then(|v| v.to_str().ok()).unwrap_or("");
    let from_cookie = cookie.split(';').filter_map(|p| p.trim().strip_prefix("magnup_lang=")).next();
    let pick = |tag: &str| {
        let t = tag.trim().to_ascii_lowercase();
        let primary = t.split(['-', '_']).next().unwrap_or("").to_string();
        PANEL_LOCALES.iter().find(|(c, _, _)| *c == t || *c == primary).map(|(c, _, _)| *c)
    };
    if let Some(l) = from_cookie.and_then(pick) {
        return l;
    }
    let al = headers.get(header::ACCEPT_LANGUAGE).and_then(|v| v.to_str().ok()).unwrap_or("");
    al.split(',').find_map(|p| pick(p.split(';').next().unwrap_or(""))).unwrap_or(crate::i18n::DEFAULT.code())
}

/// The panel page for a language, built once: the messages (the language over English over
/// Turkish) are put in `window.I18N` so that the panel can show text before anything loads.
fn panel_page(headers: &HeaderMap) -> &'static str {
    static PAGES: std::sync::OnceLock<Vec<(&'static str, String)>> = std::sync::OnceLock::new();
    let lang = panel_lang(headers);
    let pages = PAGES.get_or_init(|| {
        let parse = |src: &str| serde_json::from_str::<serde_json::Map<String, Value>>(src).unwrap_or_default();
        let by_code = |c: &str| PANEL_LOCALES.iter().find(|x| x.0 == c).map(|x| parse(x.2)).unwrap_or_default();
        let langs: Vec<Value> = PANEL_LOCALES.iter().map(|(c, n, _)| json!([c, n])).collect();
        PANEL_LOCALES
            .iter()
            .map(|(code, _, _)| {
                let mut msgs = by_code("tr");
                msgs.extend(by_code("en"));
                msgs.extend(by_code(code));
                let dir = if matches!(*code, "ar" | "fa" | "he" | "ur") { "rtl" } else { "ltr" };
                let data = json!({"lang": code, "dir": dir, "langs": langs, "msgs": msgs}).to_string().replace("</", "<\\/");
                let page = PANEL_HTML
                    .replacen("<html lang=\"tr\">", &format!("<html lang=\"{code}\" dir=\"{dir}\">"), 1)
                    .replacen("<script>\n", &format!("<script>window.I18N = {data};</script>\n<script>\n"), 1);
                (*code, page)
            })
            .collect()
    });
    pages.iter().find(|(c, _)| *c == lang).or(pages.first()).map(|(_, p)| p.as_str()).unwrap_or(PANEL_HTML)
}

/// `GET /panel/locales/{lang}.json`: the panel's messages for translators and tools.
pub async fn panel_locale(Path(file): Path<String>) -> Response {
    let code = file.strip_suffix(".json").unwrap_or(&file);
    match PANEL_LOCALES.iter().find(|x| x.0 == code) {
        Some((_, _, src)) => ([(header::CONTENT_TYPE, "application/json; charset=utf-8"), (header::CACHE_CONTROL, "public, max-age=3600")], *src).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// `GET /panel/fonts/{file}`: the panel's typeface (Manrope, SIL OFL 1.1; `web/fonts`). Its
/// own server gives it: nobody else learns who opens the panel.
pub async fn panel_font(Path(file): Path<String>) -> Response {
    let data: &'static [u8] = match file.as_str() {
        "manrope-400.woff2" => include_bytes!("../web/fonts/manrope-400.woff2"),
        "manrope-600.woff2" => include_bytes!("../web/fonts/manrope-600.woff2"),
        "manrope-700.woff2" => include_bytes!("../web/fonts/manrope-700.woff2"),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    ([(header::CONTENT_TYPE, "font/woff2"), (header::CACHE_CONTROL, "public, max-age=2592000")], data).into_response()
}

pub async fn mascot() -> Response {
    ([(header::CONTENT_TYPE, "image/svg+xml"), (header::CACHE_CONTROL, "public, max-age=86400")], MASCOT_SVG).into_response()
}

// ------------------------------------------------------------------ setup

fn check_setup(app: &App, headers: &HeaderMap) -> Result<(), Response> {
    if app.setup_done() {
        return Err(fail(StatusCode::CONFLICT, tx!("admin.err.setup_done")));
    }
    let given = headers.get("x-setup-token").and_then(|v| v.to_str().ok()).unwrap_or("");
    let want = app.setup_token.lock().unwrap().clone().unwrap_or_default();
    if want.is_empty() || !util::ct_eq(given, &want) {
        return Err(fail(StatusCode::FORBIDDEN, tx!("admin.err.setup_key")));
    }
    Ok(())
}

pub async fn setup_status(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    if app.setup_done() {
        return Ok(Json(json!({"done": true})));
    }
    check_setup(&app, &headers)?;
    let st = app.settings();
    Ok(Json(json!({
        "done": false,
        "ip": app.public_ip.to_string(),
        "port25": app.port25(),
        "name": st.name,
        "domain": st.domain,
        "acme_email": st.acme_email,
        "registration": st.registration,
        "default_channels": st.default_channels,
        "tls_auto": matches!(app.cfg.tls.mode.as_str(), "auto" | "acme"),
        "version": crate::VERSION,
    })))
}

#[derive(Deserialize)]
pub struct DomainReq {
    domain: String,
}

pub async fn setup_check_domain(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<DomainReq>) -> Res {
    if !app.setup_done() {
        check_setup(&app, &headers)?;
    } else {
        admin_user(&app, &headers)?;
    }
    let d = clean_domain(&req.domain).ok_or_else(|| bad(tx!("admin.err.domain_example")))?;
    Ok(Json(json!(dns::check_domain(&d, app.public_ip).await)))
}

#[derive(Deserialize)]
pub struct AdminAccount {
    username: String,
    email: String,
    password: String,
}

#[derive(Deserialize)]
pub struct MailReq {
    mode: String,
    #[serde(default)]
    from_addr: String,
    #[serde(default)]
    from_name: String,
    #[serde(default)]
    smtp: Option<crate::config::SmtpConfig>,
}

#[derive(Deserialize)]
pub struct FinishReq {
    name: String,
    #[serde(default)]
    domain: String,
    #[serde(default)]
    acme_email: String,
    admin: AdminAccount,
    registration: String,
    #[serde(default)]
    default_channels: Vec<String>,
    mail: MailReq,
}

fn clean_channels(list: &[String]) -> Vec<String> {
    list.iter()
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty())
        .map(|c| if c.starts_with('#') { c } else { format!("#{c}") })
        .filter(|c| util::valid_channel(c))
        .collect()
}

fn mail_settings(req: MailReq, keep: Option<&MailSettings>) -> Result<MailSettings, Response> {
    if !matches!(req.mode.as_str(), "none" | "direct" | "postfix" | "smtp") {
        return Err(bad(tx!("admin.err.mail_mode")));
    }
    let mut smtp = req.smtp;
    if req.mode == "smtp" {
        let s = smtp.as_mut().ok_or_else(|| bad(tx!("admin.err.smtp_fill")))?;
        if s.host.trim().is_empty() {
            return Err(bad(tx!("admin.err.smtp_host")));
        }
        // An empty password in the form means "keep the one already saved".
        if s.password.is_empty() {
            if let Some(old) = keep.and_then(|k| k.smtp.as_ref()) {
                s.password = old.password.clone();
            }
        }
    }
    let from_addr = req.from_addr.trim().to_string();
    if !from_addr.is_empty() && !util::valid_email(&from_addr) {
        return Err(bad(tx!("admin.err.from_address")));
    }
    Ok(MailSettings {
        mode: req.mode,
        from_addr,
        from_name: if req.from_name.trim().is_empty() { "Magnup".into() } else { req.from_name.trim().into() },
        smtp: if smtp.as_ref().is_some_and(|s| !s.host.trim().is_empty()) { smtp } else { None },
        // Chosen apart from how mail goes out ([`admin_mail_design`]).
        design: keep.map_or_else(|| MailSettings::default().design, |k| k.design.clone()),
    })
}

/// Asks the root helper (magnupd-helper.path) to install Postfix for sending.
fn request_postfix(app: &App, hostname: &str) {
    let dir = app.cfg.data_dir.join("helper");
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("postfix.status"), "pending");
    let _ = std::fs::write(dir.join("postfix.request"), hostname);
}

fn postfix_state(app: &App) -> String {
    std::fs::read_to_string(app.cfg.data_dir.join("helper/postfix.status")).map(|s| s.trim().to_string()).unwrap_or_default()
}

pub async fn setup_finish(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<FinishReq>) -> Res {
    check_setup(&app, &headers)?;
    let name = req.name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err(bad(tx!("admin.err.server_name")));
    }
    let domain = if req.domain.trim().is_empty() {
        None
    } else {
        Some(clean_domain(&req.domain).ok_or_else(|| bad(tx!("admin.err.domain")))?)
    };
    if !matches!(req.registration.as_str(), "invite" | "open" | "closed") {
        return Err(bad(tx!("admin.err.registration")));
    }
    let a = &req.admin;
    if !util::valid_username(a.username.trim()) {
        return Err(bad(tx!("admin.err.username")));
    }
    if !util::valid_email(&a.email) {
        return Err(bad(tx!("admin.err.email")));
    }
    if a.password.chars().count() < 8 {
        return Err(bad(tx!("error.password_short")));
    }
    let old = app.settings();
    let mail = mail_settings(req.mail, Some(&old.mail))?;
    let hash = {
        let pw = a.password.clone();
        crate::api::slow_hash(pw).await
    };
    let now = now_ms();
    let token = util::new_token();
    let user_id = {
        let c = app.db.lock().unwrap();
        // Half-finished registrations with the same name or address make way.
        for u in [db::user_by_name(&c, a.username.trim()).map_err(internal)?, db::user_by_email(&c, &a.email).map_err(internal)?].into_iter().flatten() {
            if u.verified {
                return Err(bad(tx!("admin.err.account_taken")));
            }
            db::delete_unverified(&c, u.id).map_err(internal)?;
        }
        let id = db::insert_user(&c, a.username.trim(), a.email.trim(), &hash, "owner", None, now).map_err(internal)?;
        db::set_verified(&c, id).map_err(internal)?;
        for ch in clean_channels(&req.default_channels) {
            let cid = match db::channel_by_name(&c, &ch).map_err(internal)? {
                Some(x) => x.id,
                None => db::insert_channel(&c, &ch, "text", now).map_err(internal)?,
            };
            db::add_member(&c, cid, id, "manager", now).map_err(internal)?;
        }
        db::insert_session(&c, id, &util::sha256_hex(&token), &tx!("admin.session_device"), now).map_err(internal)?;
        id
    };
    let mode = mail.mode.clone();
    let new = Settings {
        setup_done: true,
        name: name.to_string(),
        registration: req.registration,
        default_channels: clean_channels(&req.default_channels),
        domain: domain.clone(),
        acme_email: req.acme_email.trim().to_string(),
        mail,
        channel_create: old.channel_create.clone(),
        ..old.clone()
    };
    let domain_changed = new.domains() != old.domains();
    app.save_settings(new).map_err(|e| bad(tx!("admin.err.mail_setting", e = e.to_string())))?;
    if mode == "postfix" {
        request_postfix(&app, domain.as_deref().unwrap_or("localhost"));
    }
    *app.setup_token.lock().unwrap() = None;
    let _ = std::fs::remove_file(app.cfg.data_dir.join("setup-token"));
    tracing::info!("kurulum tamamlandı; sunucu sahibi: {} (#{user_id})", a.username.trim());
    let tls = matches!(app.cfg.tls.mode.as_str(), "auto" | "acme");
    let restart = tls && domain_changed;
    if restart {
        app.restart_soon();
    }
    let base = match (&domain, tls) {
        (Some(d), true) => format!("https://{d}"),
        _ => app.public_url(),
    };
    Ok(Json(json!({ "token": token, "panel": format!("{base}/dashboard"), "address": domain.unwrap_or_else(|| app.public_ip.to_string()), "restart": restart })))
}

// ------------------------------------------------------------------ admin

fn admin_user(app: &App, headers: &HeaderMap) -> Result<db::UserRow, Response> {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "))
        .ok_or_else(|| fail(StatusCode::UNAUTHORIZED, tx!("admin.err.log_in")))?;
    let user = crate::api::user_for_token(app, token.trim()).ok_or_else(|| fail(StatusCode::UNAUTHORIZED, tx!("admin.err.session_ended")))?;
    // The panel is for people: a bot token (whose scopes the panel would not apply) or a
    // webhook never opens it, whatever roles the account holds.
    if user.kind != "user" || !panel_allowed(app, &user) {
        return Err(fail(StatusCode::FORBIDDEN, tx!("admin.err.owners_admins_only")));
    }
    // The owner's rule that admins use two-step login holds on every request, also for a
    // session made in an app or before the rule was turned on.
    crate::api::account::check_admin_policy(app, &app.db.lock().unwrap(), user.id).map_err(|_| fail(StatusCode::FORBIDDEN, tx!("admin.err.needs_2fa")))?;
    Ok(user)
}

/// The panel is for the owner and people whose roles include Yönetici (karar 0039).
fn panel_allowed(app: &App, user: &db::UserRow) -> bool {
    user.role == "owner" || crate::perms::base(&app.db.lock().unwrap(), user.id).map(|p| p & crate::perms::ADMIN != 0).unwrap_or(false)
}

/// Bots follow the member rank rule: an admin manages (token, scopes, delete) only bots
/// ranked below them; the owner manages every bot.
fn bot_below(c: &rusqlite::Connection, me: &db::UserRow, bot: &db::UserRow) -> Result<(), Response> {
    if me.role == "owner" {
        return Ok(());
    }
    if bot.role == "owner" || crate::perms::rank(c, bot.id).map_err(internal)? >= crate::perms::rank(c, me.id).map_err(internal)? {
        return Err(fail(StatusCode::FORBIDDEN, tx!("admin.err.rank_protected", user = bot.username)));
    }
    Ok(())
}

fn panel_role(user: &db::UserRow) -> &'static str {
    if user.role == "owner" { "owner" } else { "admin" }
}

#[derive(Deserialize)]
pub struct RpcReq {
    m: String,
    #[serde(default)]
    p: Value,
}

/// The panel uses the same methods as the apps for roles, permissions, categories, the
/// audit log and reports, so the rules live in one place.
pub async fn admin_rpc(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<RpcReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    const ALLOWED: &[&str] = &["role.", "channel.perms", "category.", "channel.reorder", "channel.update", "channel.delete", "channel.list", "channel.join", "audit.", "report.", "server.rules", "server.safety", "event.", "template.", "safety."];
    if !ALLOWED.iter().any(|x| req.m.starts_with(x)) {
        return Err(bad(tx!("admin.err.not_from_panel")));
    }
    match crate::api::call_as(&app, &me, &req.m, &req.p).await {
        Ok(v) => Ok(Json(v)),
        Err((code, msg)) => Err(fail(if code == "forbidden" { StatusCode::FORBIDDEN } else { StatusCode::BAD_REQUEST }, &msg)),
    }
}

#[derive(Deserialize)]
pub struct LoginReq {
    /// Empty with a passkey answer: a nameless login (karar 0050 §F).
    #[serde(default)]
    login: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    totp: Option<String>,
    /// A passkey answer `{challenge, credential}` (karar 0048 §G): instead of the password
    /// (it verifies the person itself), or instead of the code.
    #[serde(default)]
    passkey: Option<Value>,
}

pub async fn admin_login(State(app): State<Arc<App>>, headers: HeaderMap, ext: axum::http::Extensions, Json(req): Json<LoginReq>) -> Res {
    // A nameless passkey login (karar 0050 §F): the passkey itself names the account.
    if req.login.trim().is_empty() && req.password.is_empty() {
        let Some(pk) = &req.passkey else { return Err(fail(StatusCode::UNAUTHORIZED, tx!("admin.err.login_wrong"))) };
        let Ok(uid) = crate::passkeys::login_finish(&app, pk) else { return Err(fail(StatusCode::UNAUTHORIZED, tx!("admin.err.passkey_failed"))) };
        let user = db::user_by_id(&app.db.lock().unwrap(), uid).map_err(internal)?.ok_or_else(|| fail(StatusCode::UNAUTHORIZED, tx!("admin.err.passkey_failed")))?;
        return admin_session(&app, &headers, &ext, user, true, None);
    }
    // Wrong passwords count per address together with the apps' logins.
    // Counted as wrong from the start and taken back when right, so parallel attempts
    // cannot all pass the check before the first one is counted.
    let ip = util::client_ip(&headers, &ext);
    let ip_key = crate::api::login_ip_key(ip.as_deref());
    let Some(slot) = app.throttle.reserve(&ip_key, crate::api::PW_FAILS_PER_IP, crate::api::FAIL_WINDOW_MS) else {
        return Err(fail(StatusCode::TOO_MANY_REQUESTS, tx!("admin.err.too_many_logins")));
    };
    let wrong = || fail(StatusCode::UNAUTHORIZED, tx!("admin.err.login_wrong"));
    let user = {
        let c = app.db.lock().unwrap();
        if req.login.contains('@') { db::user_by_email(&c, &req.login) } else { db::user_by_name(&c, req.login.trim()) }.map_err(internal)?
    };
    let Some(user) = user else {
        // Hash anyway, so timing does not tell which accounts exist.
        let _ = crate::api::slow_password(req.password.clone(), crate::api::dummy_hash()).await;
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        return Err(wrong());
    };
    // With a passkey and no password the passkey's own user verification is enough.
    let by_passkey = match (&req.passkey, req.password.is_empty()) {
        (Some(pk), _) => match crate::passkeys::login_finish(&app, pk) {
            Ok(uid) if uid == user.id => true,
            _ => return Err(fail(StatusCode::UNAUTHORIZED, tx!("admin.err.passkey_failed"))),
        },
        _ => false,
    };
    let ok = (by_passkey && req.password.is_empty()) || crate::api::slow_password(req.password.clone(), user.pass.clone()).await;
    if !ok || user.kind != "user" {
        return Err(wrong());
    }
    app.throttle.forgive(&ip_key, slot);
    admin_session(&app, &headers, &ext, user, by_passkey, req.totp.as_deref())
}

/// The rest of a panel login once the person is known: suspension, panel rights, the
/// two-step code (unless a passkey was used), the server's admin policy, the session.
fn admin_session(app: &App, headers: &HeaderMap, ext: &axum::http::Extensions, user: db::UserRow, by_passkey: bool, totp: Option<&str>) -> Res {
    if let Some(msg) = suspension_error(&app.db.lock().unwrap(), user.id) {
        return Err(fail(StatusCode::FORBIDDEN, &msg));
    }
    if !panel_allowed(app, &user) {
        return Err(fail(StatusCode::FORBIDDEN, tx!("admin.err.owners_admins_only")));
    }
    {
        let c = app.db.lock().unwrap();
        if !by_passkey && crate::api::account::two_factor_on(&c, user.id).map_err(|e| bad(&e.msg))? {
            match totp {
                None | Some("") => return Err(fail(StatusCode::UNAUTHORIZED, "totp")),
                Some(code)
                    if !crate::api::account::check_second_step_limited(app, &c, user.id, code).map_err(|e| {
                        if e.code == magnup_proto::code::RATE_LIMITED {
                            fail(StatusCode::TOO_MANY_REQUESTS, tx!("admin.err.too_many_codes"))
                        } else {
                            bad(&e.msg)
                        }
                    })? =>
                {
                    return Err(fail(StatusCode::UNAUTHORIZED, tx!("admin.err.totp_wrong")));
                }
                _ => {}
            }
        }
        crate::api::account::check_admin_policy(app, &c, user.id).map_err(|_| fail(StatusCode::FORBIDDEN, tx!("admin.err.needs_2fa")))?;
    }
    let token = util::new_token();
    {
        let c = app.db.lock().unwrap();
        let sid = db::insert_session(&c, user.id, &util::sha256_hex(&token), &tx!("admin.session_device"), now_ms()).map_err(internal)?;
        if let Some(ip) = util::client_ip(headers, ext) {
            let _ = c.execute("UPDATE sessions SET ip = ?2 WHERE id = ?1", rusqlite::params![sid, ip]);
        }
    }
    Ok(Json(json!({"token": token, "user": {"username": user.username, "role": panel_role(&user)}})))
}

pub async fn admin_overview(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    let me = admin_user(&app, &headers)?;
    let (users, channels, messages, uploads, today) = {
        let c = app.db.lock().unwrap();
        let q = |sql: &str| c.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap_or(0);
        let day = now_ms() - 86_400_000;
        (
            q("SELECT COUNT(*) FROM users WHERE verified = 1 AND kind = 'user'"),
            q("SELECT COUNT(*) FROM channels"),
            q("SELECT COUNT(*) FROM messages WHERE deleted = 0"),
            q("SELECT COALESCE(SUM(size), 0) FROM attachments"),
            c.query_row("SELECT COUNT(*) FROM messages WHERE ts > ?1", [day], |r| r.get::<_, i64>(0)).unwrap_or(0),
        )
    };
    let st = app.settings();
    let m = app.mailer();
    let status = m.status.lock().unwrap().clone();
    Ok(Json(json!({
        "me": {"username": me.username, "role": panel_role(&me)},
        "name": st.name,
        "version": crate::VERSION,
        "address": st.domain.clone().unwrap_or_else(|| app.public_ip.to_string()),
        "domain": st.domain,
        "ip": app.public_ip.to_string(),
        "registration": st.registration,
        "users": users,
        "online": app.hub.online_users().len(),
        "channels": channels,
        "messages": messages,
        "messages_today": today,
        "uploads_bytes": uploads,
        "mail_mode": st.mail.mode,
        "mail_status": status,
        "voice": app.voice.running(),
    })))
}

#[derive(Deserialize)]
pub struct UserChange {
    role: Option<String>,
    verified: Option<bool>,
}

pub async fn admin_user_change(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(req): Json<UserChange>) -> Res {
    let me = admin_user(&app, &headers)?;
    let c = app.db.lock().unwrap();
    let target = db::user_by_id(&c, id).map_err(internal)?.ok_or_else(|| fail(StatusCode::NOT_FOUND, tx!("admin.err.no_user")))?;
    if let Some(role) = req.role.as_deref() {
        // Only ownership is set here; other ranks are roles (karar 0039).
        if !matches!(role, "owner" | "member") {
            return Err(bad(tx!("admin.err.role")));
        }
        if me.role != "owner" {
            return Err(fail(StatusCode::FORBIDDEN, tx!("admin.err.owner_roles")));
        }
        if target.id == me.id && role != "owner" {
            let owners: i64 = c.query_row("SELECT COUNT(*) FROM users WHERE role = 'owner'", [], |r| r.get(0)).map_err(internal)?;
            if owners <= 1 {
                return Err(bad(tx!("admin.err.one_owner")));
            }
        }
        db::set_user_role(&c, id, role).map_err(internal)?;
        crate::audit::log(&c, me.id, if role == "owner" { "owner.give" } else { "owner.take" }, Some(&target.username), json!({})).map_err(internal)?;
    }
    if req.verified == Some(true) {
        db::set_verified(&c, id).map_err(internal)?;
    }
    Ok(Json(json!({})))
}

pub async fn admin_user_delete(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Res {
    let me = admin_user(&app, &headers)?;
    let sessions = {
        let c = app.db.lock().unwrap();
        let target = db::user_by_id(&c, id).map_err(internal)?.ok_or_else(|| fail(StatusCode::NOT_FOUND, tx!("admin.err.no_user")))?;
        if target.id == me.id {
            return Err(bad(tx!("admin.err.delete_self")));
        }
        let above = crate::perms::rank(&c, target.id).map_err(internal)? >= crate::perms::rank(&c, me.id).map_err(internal)?;
        if target.role == "owner" || (above && me.role != "owner") {
            return Err(fail(StatusCode::FORBIDDEN, tx!("admin.err.delete_forbidden")));
        }
        let s = db::session_ids(&c, id).map_err(internal)?;
        c.execute("DELETE FROM users WHERE id = ?1", [id]).map_err(internal)?;
        crate::audit::log(&c, me.id, "user.delete", Some(&target.username), json!({})).map_err(internal)?;
        s
    };
    app.hub.close_sessions(&sessions);
    Ok(Json(json!({})))
}

pub async fn admin_invites(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    admin_user(&app, &headers)?;
    let list: Vec<Value> = db::invites(&app.db.lock().unwrap())
        .map_err(internal)?
        .into_iter()
        .map(|(code, by, uses, expires, created)| json!({"code": code, "created_by": by, "uses_left": uses, "expires": expires, "created": created}))
        .collect();
    Ok(Json(json!({ "invites": list, "address": app.settings().domain.unwrap_or_else(|| app.public_ip.to_string()) })))
}

#[derive(Deserialize)]
pub struct InviteReq {
    #[serde(default = "one")]
    uses: i64,
    #[serde(default = "week")]
    hours: i64,
}
fn one() -> i64 {
    1
}
fn week() -> i64 {
    168
}

pub async fn admin_invite_create(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<InviteReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    if !(1..=1000).contains(&req.uses) || !(1..=8760).contains(&req.hours) {
        return Err(bad(tx!("admin.err.invite_limits")));
    }
    let code = util::new_invite_code();
    let now = now_ms();
    let c = app.db.lock().unwrap();
    db::insert_invite(&c, &code, Some(me.id), req.uses, now + req.hours * 3_600_000, now).map_err(internal)?;
    let _ = crate::audit::log(&c, me.id, "invite.create", Some(&code), json!({"uses": req.uses, "hours": req.hours}));
    Ok(Json(json!({"code": code})))
}

pub async fn admin_invite_delete(State(app): State<Arc<App>>, headers: HeaderMap, Path(code): Path<String>) -> Res {
    let me = admin_user(&app, &headers)?;
    let c = app.db.lock().unwrap();
    db::delete_invite(&c, &code).map_err(internal)?;
    let _ = crate::audit::log(&c, me.id, "invite.revoke", Some(&code), json!({}));
    Ok(Json(json!({})))
}

pub async fn admin_channels(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    admin_user(&app, &headers)?;
    let c = app.db.lock().unwrap();
    let mut st = c
        .prepare(
            "SELECT ch.name, ch.kind, ch.topic, ch.created,
                (SELECT COUNT(*) FROM members m WHERE m.channel_id = ch.id),
                (SELECT COUNT(*) FROM messages g WHERE g.channel_id = ch.id AND g.deleted = 0),
                (SELECT ttl FROM ptt_channels p WHERE p.channel_id = ch.id)
             FROM channels ch ORDER BY ch.lname",
        )
        .map_err(internal)?;
    let rows = st
        .query_map([], |r| {
            Ok(json!({"name": r.get::<_, String>(0)?, "kind": r.get::<_, String>(1)?, "topic": r.get::<_, String>(2)?,
                "created": r.get::<_, i64>(3)?, "members": r.get::<_, i64>(4)?, "messages": r.get::<_, i64>(5)?,
                "ptt_ttl": if r.get::<_, String>(1)? == "ptt" { json!(r.get::<_, Option<i64>>(6)?.unwrap_or(crate::api::ptt::DEFAULT_TTL)) } else { Value::Null }}))
        })
        .map_err(internal)?;
    let list: Vec<Value> = rows.collect::<Result<_, _>>().map_err(internal)?;
    Ok(Json(json!({ "channels": list, "default_channels": app.default_channels() })))
}

pub async fn admin_channel_delete(State(app): State<Arc<App>>, headers: HeaderMap, Path(name): Path<String>) -> Res {
    let me = admin_user(&app, &headers)?;
    let (ch, members) = {
        let c = app.db.lock().unwrap();
        let ch = db::channel_by_name(&c, &name).map_err(internal)?.ok_or_else(|| fail(StatusCode::NOT_FOUND, tx!("admin.err.no_channel")))?;
        let members = db::member_ids(&c, ch.id).map_err(internal)?;
        c.execute("DELETE FROM channels WHERE id = ?1", [ch.id]).map_err(internal)?;
        let _ = crate::audit::log(&c, me.id, "channel.delete", Some(&ch.name), json!({"from": "panel"}));
        (ch, members)
    };
    for u in &members {
        crate::voice::leave_room(&app, &ch.name, *u);
    }
    app.hub.send_users(&members, &crate::hub::event("channel.left", json!({"name": ch.name, "reason": "deleted"})), None);
    Ok(Json(json!({})))
}

fn masked(st: &Settings) -> Value {
    let mut v = serde_json::to_value(st).unwrap_or(Value::Null);
    if let Some(p) = v.pointer_mut("/mail/smtp/password") {
        let has = p.as_str().is_some_and(|s| !s.is_empty());
        *p = Value::String(String::new());
        if let Some(smtp) = v.pointer_mut("/mail/smtp").and_then(Value::as_object_mut) {
            smtp.insert("has_password".into(), Value::Bool(has));
        }
    }
    v
}

pub async fn admin_settings(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    admin_user(&app, &headers)?;
    let st = app.settings();
    Ok(Json(json!({"settings": masked(&st), "ip": app.public_ip.to_string(), "tls_auto": matches!(app.cfg.tls.mode.as_str(), "auto" | "acme")})))
}

#[derive(Deserialize)]
pub struct SettingsReq {
    name: String,
    registration: String,
    #[serde(default)]
    default_channels: Vec<String>,
    #[serde(default)]
    domain: String,
    #[serde(default)]
    acme_email: String,
    #[serde(default)]
    channel_create: Option<String>,
    /// Web addresses whose Magnup web app may use this server; None keeps the list.
    #[serde(default)]
    web_origins: Option<Vec<String>>,
    /// FCM wake-ups go here (karar 0040); "" turns FCM off. None keeps it.
    #[serde(default)]
    push_gateway: Option<String>,
    /// New accounts confirm their e-mail (karar 0041). None keeps it.
    #[serde(default)]
    email_verify: Option<bool>,
    /// Keep IRC profile pictures (karar 0043). None keeps it.
    #[serde(default)]
    irc_avatars: Option<bool>,
    /// Remove this IRC picture (id or address).
    #[serde(default)]
    irc_avatar_remove: Option<String>,
    /// Days an IRC picture is kept after its last upload (4.1). None keeps it.
    #[serde(default)]
    irc_avatar_days: Option<u32>,
}

pub async fn admin_settings_save(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<SettingsReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    let old = app.settings();
    let mut new = old.clone();
    let name = req.name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err(bad(tx!("admin.err.server_name")));
    }
    if !matches!(req.registration.as_str(), "invite" | "open" | "closed") {
        return Err(bad(tx!("admin.err.registration")));
    }
    new.name = name.into();
    // Registration becomes stricter: half-finished sign-ups that the new rule would not
    // let in are dropped (they could otherwise still finish with their e-mailed code).
    let stricter = match (old.registration.as_str(), req.registration.as_str()) {
        (a, "closed") if a != "closed" => Some("verified = 0 AND kind = 'user' AND role != 'owner'"),
        ("open", "invite") => Some("verified = 0 AND kind = 'user' AND role != 'owner' AND invited_by IS NULL"),
        _ => None,
    };
    if let Some(cond) = stricter {
        app.db.lock().unwrap().execute(&format!("DELETE FROM users WHERE {cond}"), []).map_err(internal)?;
    }
    new.registration = req.registration;
    new.default_channels = clean_channels(&req.default_channels);
    new.acme_email = req.acme_email.trim().into();
    if let Some(list) = req.web_origins {
        let mut out = Vec::new();
        for o in list.iter().map(|o| o.trim().trim_end_matches('/')).filter(|o| !o.is_empty()) {
            let ok = (o.starts_with("https://") || o.starts_with("http://")) && !o[o.find("//").unwrap() + 2..].contains(['/', ' ', '*']);
            if !ok {
                return Err(bad(tx!("admin.err.web_origin", o = o)));
            }
            if !out.iter().any(|x: &String| x == o) {
                out.push(o.to_string());
            }
        }
        new.web_origins = out;
    }
    if let Some(v) = req.email_verify {
        new.email_verify = v;
    }
    if let Some(v) = req.irc_avatars {
        new.irc_avatars = v;
    }
    if let Some(d) = req.irc_avatar_days {
        if !(1..=3650).contains(&d) {
            return Err(bad(tx!("admin.err.irc_avatar_days")));
        }
        new.irc_avatar_days = d;
    }
    if let Some(id) = req.irc_avatar_remove.as_deref().filter(|s| !s.trim().is_empty()) {
        if !crate::http::irc_avatar_remove(&app, id) {
            return Err(bad(tx!("admin.err.irc_avatar")));
        }
        let _ = crate::audit::log(&app.db.lock().unwrap(), me.id, "irc_avatar.remove", Some(id.trim()), json!({}));
    }
    if let Some(g) = req.push_gateway {
        let g = g.trim().trim_end_matches('/');
        // Every phone's wake-ups (device tokens, callers) go there: the owner's choice.
        if g != new.push_gateway && me.role != "owner" {
            return Err(fail(StatusCode::FORBIDDEN, tx!("admin.err.push_gateway_owner")));
        }
        if !g.is_empty() && !g.starts_with("https://") && !g.starts_with("http://127.0.0.1") {
            return Err(bad(tx!("admin.err.push_gateway")));
        }
        new.push_gateway = g.into();
    }
    if let Some(cc) = req.channel_create {
        if !matches!(cc.as_str(), "everyone" | "moderators") {
            return Err(bad(tx!("admin.err.channel_rule")));
        }
        let c = app.db.lock().unwrap();
        if cc == "moderators" {
            crate::perms::restrict_channel_creation(&c).map_err(internal)?;
        } else {
            c.execute("UPDATE roles SET perms = perms | ?1 WHERE id = 1", [crate::perms::CREATE_CHANNELS as i64]).map_err(internal)?;
        }
        new.channel_create = "roles".into();
    }
    new.domain = if req.domain.trim().is_empty() { None } else { Some(clean_domain(&req.domain).ok_or_else(|| bad(tx!("admin.err.domain")))?) };
    let restart = new.domains() != old.domains() && matches!(app.cfg.tls.mode.as_str(), "auto" | "acme");
    if restart && me.role != "owner" {
        return Err(fail(StatusCode::FORBIDDEN, tx!("admin.err.domain_owner")));
    }
    app.save_settings(new).map_err(|e| bad(&e))?;
    if restart {
        app.restart_soon();
    }
    Ok(Json(json!({"restart": restart})))
}

pub async fn admin_mail(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    admin_user(&app, &headers)?;
    let st = app.settings();
    let m = app.mailer();
    let status = m.status.lock().unwrap().clone();
    Ok(Json(json!({
        "mail": masked(&st)["mail"],
        "from": st.from_address(),
        "port25": app.port25(),
        "status": status,
        "postfix": postfix_state(&app),
        "domain": st.domain,
        "look": crate::letters::choices(&st.mail.design),
    })))
}

pub async fn admin_mail_dns(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    admin_user(&app, &headers)?;
    let st = app.settings();
    let Some(host) = st.domain.clone() else {
        return Ok(Json(json!({"records": [], "note": tx!("admin.err.domain_first")})));
    };
    let from = st.from_address();
    let mail_domain = from.split('@').nth(1).unwrap_or(&host).to_string();
    let data_dir = app.cfg.data_dir.clone();
    let pem = tokio::task::spawn_blocking(move || mail::dkim_key(&data_dir)).await.map_err(internal)?.map_err(internal)?;
    let value = mail::dkim_record(&pem).map_err(internal)?;
    let records = dns::mail_records(&mail_domain, &host, app.public_ip, &value).await;
    Ok(Json(json!({ "records": records, "mail_domain": mail_domain })))
}

pub async fn admin_mail_save(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<MailReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    // Whoever chooses how mail goes out (or that codes go to the log) can read every
    // password reset code: the owner only (karar 0052 §C).
    if me.role != "owner" {
        return Err(fail(StatusCode::FORBIDDEN, tx!("admin.err.mail_owner")));
    }
    let mut st = app.settings();
    let mail = mail_settings(req, Some(&st.mail))?;
    let postfix = mail.mode == "postfix" && st.mail.mode != "postfix";
    st.mail = mail;
    let host = st.domain.clone().unwrap_or_else(|| "localhost".into());
    // Key generation can take a moment; do it off the async threads.
    if matches!(st.mail.mode.as_str(), "direct" | "postfix") {
        let dir = app.cfg.data_dir.clone();
        tokio::task::spawn_blocking(move || mail::dkim_key(&dir)).await.map_err(internal)?.map_err(|e| bad(&e))?;
    }
    app.save_settings(st).map_err(|e| bad(&e))?;
    if postfix {
        request_postfix(&app, &host);
    }
    Ok(Json(json!({})))
}

#[derive(Deserialize)]
pub struct DesignReq {
    design: String,
}

/// How the server's e-mails look: any administrator (who sends them stays the owner's).
pub async fn admin_mail_design(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<DesignReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    if !crate::letters::DESIGNS.contains(&req.design.as_str()) {
        return Err(bad(tx!("admin.err.mail_design")));
    }
    let mut st = app.settings();
    if st.mail.design != req.design {
        st.mail.design = req.design.clone();
        app.save_settings(st).map_err(|e| bad(&e))?;
        crate::audit::log(&app.db.lock().unwrap(), me.id, "mail.design", None, json!({"design": req.design})).map_err(internal)?;
    }
    Ok(Json(json!({})))
}

#[derive(Deserialize)]
pub struct PreviewQuery {
    design: String,
    #[serde(default)]
    kind: String,
}

/// An example mail in a design, as `{subject, html}`: the panel shows it in a closed frame.
pub async fn admin_mail_preview(State(app): State<Arc<App>>, headers: HeaderMap, axum::extract::Query(q): axum::extract::Query<PreviewQuery>) -> Res {
    admin_user(&app, &headers)?;
    let lang = crate::i18n::lang_of_headers(&headers);
    let who = crate::letters::Sender { design: crate::letters::design_or_default(&q.design), ..app.letter_sender() };
    let m = crate::letters::sample(&q.kind, lang, &who);
    Ok(Json(json!({"subject": m.subject, "html": crate::letters::standalone(&m)})))
}

#[derive(Deserialize)]
pub struct TestReq {
    to: String,
}

pub async fn admin_mail_test(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<TestReq>) -> Res {
    admin_user(&app, &headers)?;
    if !util::valid_email(&req.to) {
        return Err(bad(tx!("admin.err.address")));
    }
    let name = app.name();
    let lang = crate::i18n::lang_of_headers(&headers);
    let letter = crate::letters::Letter::test(lang, &name).draw(lang, &app.letter_sender());
    match app.mailer().send(req.to.trim(), &letter).await {
        Ok(()) => Ok(Json(json!({"ok": true}))),
        Err(e) => Ok(Json(json!({"ok": false, "error": e}))),
    }
}

pub async fn admin_restart(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    let me = admin_user(&app, &headers)?;
    if me.role != "owner" {
        return Err(fail(StatusCode::FORBIDDEN, tx!("admin.err.owner_only")));
    }
    app.restart_soon();
    Ok(Json(json!({})))
}

// ------------------------------------------------------------------ bots and webhooks

pub async fn admin_bots(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    admin_user(&app, &headers)?;
    let c = app.db.lock().unwrap();
    let bots: Vec<Value> = db::bots(&c, "bot")
        .map_err(internal)?
        .into_iter()
        .map(|(id, username, display_name, created)| {
            let channels: Vec<String> = db::channels_of_user(&c, id).unwrap_or_default().into_iter().map(|ch| ch.name).collect();
            let mut v = json!({"id": id, "username": username, "display_name": display_name, "created": created, "online": app.hub.is_online(id) || crate::api::store::is_internal_db(&c, id), "channels": channels});
            // Scopes and origin (store, script, catalog; karar 0048 §F).
            if let (Some(o), Value::Object(x)) = (v.as_object_mut(), store_admin::bot_extra(&app, &c, id)) {
                o.extend(x);
            }
            v
        })
        .collect();
    let hooks: Vec<Value> = db::webhooks(&c)
        .map_err(internal)?
        .into_iter()
        .map(|(id, _, username, display_name, channel, created)| {
            json!({"id": id, "username": username, "display_name": display_name, "channel": channel, "created": created})
        })
        .collect();
    Ok(Json(json!({ "bots": bots, "webhooks": hooks, "url": app.public_url(), "scopes": store_admin::scopes_catalog(), "default_scopes": crate::api::store::DEFAULT_SCOPES })))
}

#[derive(Deserialize)]
pub struct BotReq {
    username: String,
    #[serde(default)]
    display_name: String,
    #[serde(default)]
    channels: Vec<String>,
    /// Bot token scopes (karar 0048 §F); left out: the default set.
    #[serde(default)]
    scopes: Option<Vec<String>>,
}

/// Checks a new bot or webhook name and the channels it should be in.
fn bot_name_and_channels(c: &rusqlite::Connection, username: &str, channels: &[String]) -> Result<Vec<db::ChannelRow>, Response> {
    if !crate::util::valid_username(username) {
        return Err(bad(tx!("admin.err.bot_name")));
    }
    if db::user_by_name(c, username).map_err(internal)?.is_some() {
        return Err(bad(tx!("admin.err.account_exists")));
    }
    let mut out = Vec::new();
    for ch in channels.iter().map(|x| x.trim()).filter(|x| !x.is_empty()) {
        let name = if ch.starts_with('#') { ch.to_string() } else { format!("#{ch}") };
        out.push(db::channel_by_name(c, &name).map_err(internal)?.ok_or_else(|| bad(tx!("admin.err.no_channel_named", channel = name)))?);
    }
    Ok(out)
}

fn new_bot_session(c: &rusqlite::Connection, user: i64) -> Result<String, Response> {
    let token = crate::util::new_token();
    db::insert_session(c, user, &crate::util::sha256_hex(&token), "Bot", crate::util::now_ms()).map_err(internal)?;
    Ok(token)
}

pub async fn admin_bot_create(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<BotReq>) -> Res {
    admin_user(&app, &headers)?;
    let username = req.username.trim().to_string();
    let (id, token, joined) = {
        let c = app.db.lock().unwrap();
        let channels = bot_name_and_channels(&c, &username, &req.channels)?;
        let now = crate::util::now_ms();
        let display = req.display_name.trim().chars().take(40).collect::<String>();
        let id = db::insert_bot(&c, &username, &display, "bot", now).map_err(internal)?;
        let scopes: Vec<String> = match &req.scopes {
            Some(list) => list.iter().filter(|s| crate::api::store::scope_known(s)).cloned().collect(),
            None => crate::api::store::DEFAULT_SCOPES.iter().map(|s| s.to_string()).collect(),
        };
        crate::api::store::set_scopes(&c, id, &scopes, &[]).map_err(internal)?;
        for ch in &channels {
            db::add_member(&c, ch.id, id, "member", now).map_err(internal)?;
        }
        (id, new_bot_session(&c, id)?, channels.into_iter().map(|c| c.name).collect::<Vec<_>>())
    };
    app.bots.reload();
    for ch in &joined {
        crate::api::announce_join(&app, ch, id);
    }
    Ok(Json(json!({ "id": id, "username": username, "token": token })))
}

pub async fn admin_bot_token(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Res {
    let me = admin_user(&app, &headers)?;
    let (token, old) = {
        let c = app.db.lock().unwrap();
        let u = db::user_by_id(&c, id).map_err(internal)?.filter(|u| u.kind == "bot").ok_or_else(|| fail(StatusCode::NOT_FOUND, tx!("admin.err.no_bot")))?;
        bot_below(&c, &me, &u)?;
        // A store or script bot is the owner's, switched off or not.
        if crate::api::store::bot_managed(&c, id) {
            return Err(bad(tx!("admin.err.bot_internal")));
        }
        let old = db::session_ids(&c, u.id).map_err(internal)?;
        c.execute("DELETE FROM sessions WHERE user_id = ?1", [u.id]).map_err(internal)?;
        // Messages the old token scheduled are not sent under the new one.
        c.execute("DELETE FROM scheduled WHERE user_id = ?1", [u.id]).map_err(internal)?;
        let _ = crate::audit::log(&c, me.id, "bot.token", Some(&u.username), json!({}));
        (new_bot_session(&c, u.id)?, old)
    };
    app.hub.close_sessions(&old);
    Ok(Json(json!({ "token": token })))
}

#[derive(Deserialize)]
pub struct NameReq {
    #[serde(default)]
    username: Option<String>,
    #[serde(default)]
    display_name: Option<String>,
}

/// A bot's or a webhook's names, changed (5.1). Its past messages show the new name; its
/// token or address stays the same.
fn rename_account(app: &App, me: &db::UserRow, id: i64, kind: &str, req: &NameReq) -> Res {
    let missing = || fail(StatusCode::NOT_FOUND, if kind == "bot" { tx!("admin.err.no_bot") } else { tx!("admin.err.no_webhook") });
    let (old, username, sessions) = {
        let c = app.db.lock().unwrap();
        let u = db::user_by_id(&c, id).map_err(internal)?.filter(|u| u.kind == kind).ok_or_else(missing)?;
        bot_below(&c, me, &u)?;
        let username = req.username.as_deref().map(str::trim).unwrap_or(&u.username).to_string();
        if username != u.username {
            if !crate::util::valid_username(&username) || crate::api::reserved_username(&username) {
                return Err(bad(tx!("admin.err.bot_name")));
            }
            if db::user_by_name(&c, &username).map_err(internal)?.is_some_and(|x| x.id != id) {
                return Err(bad(tx!("admin.err.account_exists")));
            }
        }
        let display = match req.display_name.as_deref() {
            Some(d) => d.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(40).collect::<String>(),
            None => u.display_name.clone(),
        };
        if username == u.username && display == u.display_name {
            return Ok(Json(json!({"username": username, "display_name": display})));
        }
        db::rename_bot(&c, id, kind, &username, &display).map_err(internal)?;
        let _ = crate::audit::log(&c, me.id, if kind == "bot" { "bot.rename" } else { "webhook.rename" }, Some(&username), json!({"old": u.username, "display_name": display}));
        // Its connections know it by the old name: it comes back with the same token.
        let sessions = if username == u.username { vec![] } else { db::session_ids(&c, id).map_err(internal)? };
        (u.username, username, sessions)
    };
    app.bots.reload();
    if old != username {
        crate::api::account_renamed(app, id, &old);
    }
    crate::api::profile_changed(app, id);
    app.hub.close_sessions(&sessions);
    Ok(Json(json!({ "username": username })))
}

/// `POST /api/admin/bots/{id}/name` `{username?, display_name?}`
pub async fn admin_bot_name(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(req): Json<NameReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    rename_account(&app, &me, id, "bot", &req)
}

/// `POST /api/admin/webhooks/{id}/name` `{username?, display_name?}`
pub async fn admin_webhook_name(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>, Json(req): Json<NameReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    let user = db::webhook_user(&app.db.lock().unwrap(), id).map_err(internal)?.ok_or_else(|| fail(StatusCode::NOT_FOUND, tx!("admin.err.no_webhook")))?;
    rename_account(&app, &me, user, "webhook", &req)
}

pub async fn admin_bot_delete(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Res {
    let me = admin_user(&app, &headers)?;
    let old = {
        let c = app.db.lock().unwrap();
        let u = db::user_by_id(&c, id).map_err(internal)?.filter(|u| u.kind == "bot").ok_or_else(|| fail(StatusCode::NOT_FOUND, tx!("admin.err.no_bot")))?;
        bot_below(&c, &me, &u)?;
        if crate::api::store::bot_managed(&c, id) {
            return Err(bad(tx!("admin.err.bot_store")));
        }
        let mut old = db::session_ids(&c, id).map_err(internal)?;
        // A catalog install's webhook goes with its bot.
        let hook: Option<i64> = c.query_row("SELECT hook_user FROM catalog_installs WHERE bot_id = ?1", [id], |r| r.get::<_, Option<i64>>(0)).ok().flatten();
        if let Some(h) = hook.filter(|h| db::user_by_id(&c, *h).ok().flatten().is_some_and(|u| u.kind == "webhook")) {
            old.extend(db::session_ids(&c, h).map_err(internal)?);
            c.execute("DELETE FROM users WHERE id = ?1", [h]).map_err(internal)?;
        }
        c.execute("DELETE FROM users WHERE id = ?1", [id]).map_err(internal)?;
        let _ = crate::audit::log(&c, me.id, "bot.delete", Some(&u.username), json!({}));
        old
    };
    app.bots.reload();
    app.hub.close_sessions(&old);
    Ok(Json(json!({})))
}

#[derive(Deserialize)]
pub struct WebhookReq {
    username: String,
    #[serde(default)]
    display_name: String,
    channel: String,
}

fn hook_url(app: &App, id: i64, token: &str) -> String {
    format!("{}/api/hooks/{id}/{token}", app.public_url())
}

pub async fn admin_webhook_create(State(app): State<Arc<App>>, headers: HeaderMap, Json(req): Json<WebhookReq>) -> Res {
    let me = admin_user(&app, &headers)?;
    let username = req.username.trim().to_string();
    let (hook, user, channel, token) = {
        let c = app.db.lock().unwrap();
        let channels = bot_name_and_channels(&c, &username, std::slice::from_ref(&req.channel))?;
        let ch = channels.into_iter().next().ok_or_else(|| bad(tx!("admin.err.pick_channel")))?;
        if ch.kind != "text" {
            return Err(bad(tx!("admin.err.webhook_text")));
        }
        let now = crate::util::now_ms();
        let display = req.display_name.trim().chars().take(40).collect::<String>();
        let user = db::insert_bot(&c, &username, &display, "webhook", now).map_err(internal)?;
        db::add_member(&c, ch.id, user, "member", now).map_err(internal)?;
        let token = crate::util::new_token();
        let hook = db::insert_webhook(&c, user, ch.id, &crate::util::sha256_hex(&token), me.id, now).map_err(internal)?;
        (hook, user, ch.name, token)
    };
    crate::api::announce_join(&app, &channel, user);
    Ok(Json(json!({ "id": hook, "url": hook_url(&app, hook, &token) })))
}

pub async fn admin_webhook_token(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Res {
    let me = admin_user(&app, &headers)?;
    let token = crate::util::new_token();
    let c = app.db.lock().unwrap();
    let ok = db::set_webhook_token(&c, id, &crate::util::sha256_hex(&token)).map_err(internal)?;
    if !ok {
        return Err(fail(StatusCode::NOT_FOUND, tx!("admin.err.no_webhook")));
    }
    let name = db::webhook_user(&c, id).ok().flatten().and_then(|u| db::user_by_id(&c, u).ok().flatten()).map(|u| u.username).unwrap_or_default();
    let _ = crate::audit::log(&c, me.id, "webhook.token", Some(&name), json!({"id": id}));
    Ok(Json(json!({ "url": hook_url(&app, id, &token) })))
}

pub async fn admin_webhook_delete(State(app): State<Arc<App>>, headers: HeaderMap, Path(id): Path<i64>) -> Res {
    let me = admin_user(&app, &headers)?;
    let c = app.db.lock().unwrap();
    let user = db::webhook_user(&c, id).map_err(internal)?.ok_or_else(|| fail(StatusCode::NOT_FOUND, tx!("admin.err.no_webhook")))?;
    let name = db::user_by_id(&c, user).ok().flatten().map(|u| u.username).unwrap_or_default();
    c.execute("DELETE FROM users WHERE id = ?1", [user]).map_err(internal)?;
    let _ = crate::audit::log(&c, me.id, "webhook.delete", Some(&name), json!({"id": id}));
    Ok(Json(json!({})))
}

// ------------------------------------------------------------------ custom emoji

/// Emoji names: 2–32 of a–z, 0–9 and `_`.
pub fn valid_emoji_name(name: &str) -> bool {
    (2..=32).contains(&name.len()) && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

pub async fn admin_emoji(State(app): State<Arc<App>>, headers: HeaderMap) -> Res {
    admin_user(&app, &headers)?;
    let c = app.db.lock().unwrap();
    Ok(Json(json!({ "emoji": crate::api::emoji_proto(&app, &c).map_err(|_| fail(StatusCode::INTERNAL_SERVER_ERROR, tx!("admin.err.emoji_list")))? })))
}

#[derive(Deserialize)]
pub struct EmojiQuery {
    name: String,
}

pub async fn admin_emoji_add(
    State(app): State<Arc<App>>,
    headers: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<EmojiQuery>,
    body: axum::body::Bytes,
) -> Res {
    let me = admin_user(&app, &headers)?;
    let name = q.name.trim().trim_matches(':').to_lowercase();
    if !valid_emoji_name(&name) {
        return Err(bad(tx!("admin.err.emoji_name")));
    }
    if db::emoji_list(&app.db.lock().unwrap()).map_err(internal)?.len() >= 300 {
        return Err(bad(tx!("admin.err.emoji_max")));
    }
    let (bytes, ext) = match tokio::task::spawn_blocking(move || crate::http::make_emoji(&body)).await {
        Ok(Ok(v)) => v,
        _ => return Err(bad(tx!("admin.err.emoji_image"))),
    };
    let file = format!("{}.{ext}", crate::util::sha256_hex_bytes(&bytes));
    tokio::fs::write(app.emoji_dir().join(&file), &bytes).await.map_err(internal)?;
    let added = db::insert_emoji(&app.db.lock().unwrap(), &name, &file, me.id, crate::util::now_ms()).map_err(internal)?;
    if !added {
        return Err(bad(tx!("admin.err.emoji_exists")));
    }
    crate::api::emoji_changed(&app);
    admin_emoji(State(app), headers).await
}

pub async fn admin_emoji_delete(State(app): State<Arc<App>>, headers: HeaderMap, Path(name): Path<String>) -> Res {
    let me = admin_user(&app, &headers)?;
    let removed = {
        let c = app.db.lock().unwrap();
        let file = db::delete_emoji(&c, &name).map_err(internal)?;
        let _ = crate::audit::log(&c, me.id, "emoji.delete", Some(&name), json!({}));
        file.filter(|f| !db::emoji_file_used(&c, f).unwrap_or(true))
    };
    if let Some(f) = removed {
        let _ = tokio::fs::remove_file(app.emoji_dir().join(f)).await;
    }
    crate::api::emoji_changed(&app);
    admin_emoji(State(app), headers).await
}

/// Routes for the web side.
pub fn routes() -> axum::Router<Arc<App>> {
    use axum::routing::{delete, get, post};
    system_admin::mark_started();
    axum::Router::new()
        .route("/", get(crate::webapp::serve))
        .route("/setup", get(panel))
        .route("/dashboard", get(panel))
        .route("/invite/{code}", get(crate::webapp::serve))
        .route("/mascot.svg", get(mascot))
        .route("/panel/locales/{file}", get(panel_locale))
        .route("/panel/fonts/{file}", get(panel_font))
        .route("/api/setup/status", get(setup_status))
        .route("/api/setup/check-domain", post(setup_check_domain))
        .route("/api/setup/finish", post(setup_finish))
        .route("/api/admin/login", post(admin_login))
        .route("/api/admin/overview", get(admin_overview))
        .route("/api/admin/users", get(users_admin::list))
        .route("/api/admin/users/bulk", post(users_admin::bulk))
        .route("/api/admin/users/{id}/suspend", post(users_admin::suspend))
        .route("/api/admin/users/{id}/unsuspend", post(users_admin::unsuspend))
        .route("/api/admin/users/{id}/edit", post(users_admin::edit))
        .route("/api/admin/users/{id}/reset", post(users_admin::reset))
        .route("/api/admin/users/{id}/sessions", delete(users_admin::revoke_all))
        .route("/api/admin/users/{id}/sessions/{sid}", delete(users_admin::revoke_one))
        .route("/api/admin/stats", get(system_admin::stats))
        .route("/api/admin/system", get(system_admin::system))
        .route("/api/admin/logs", get(system_admin::logs))
        .route("/api/admin/audit", get(system_admin::audit))
        .route("/api/admin/audit/settings", post(system_admin::audit_settings))
        .route("/api/admin/backups", get(backup_admin::list).post(backup_admin::create))
        .route("/api/admin/backups/settings", post(backup_admin::save_settings))
        .route("/api/admin/backups/{name}", get(backup_admin::download).delete(backup_admin::remove))
        .route("/api/admin/events", get(content_admin::events).post(content_admin::event_create))
        .route("/api/admin/events/{id}", post(content_admin::event_update).delete(content_admin::event_delete))
        .route("/api/admin/radio", get(content_admin::radio).post(content_admin::radio_save))
        .route("/api/admin/announce", get(content_admin::announcements).post(content_admin::announce))
        .route("/api/admin/storage", get(content_admin::storage))
        .route("/api/admin/uploads", get(content_admin::uploads))
        .route("/api/admin/uploads/cleanup", post(content_admin::uploads_cleanup))
        .route("/api/admin/uploads/{id}", delete(content_admin::upload_delete))
        .route("/api/admin/rpc", post(admin_rpc))
        .route("/api/admin/commands", get(commands_admin::list).post(commands_admin::save))
        .route("/api/admin/games", post(games_admin::admin_games))
        .route("/api/admin/guests", post(guests_admin::admin_guests))
        .route("/api/admin/brand", get(brand_admin::get_brand).post(brand_admin::save_brand))
        .route("/api/admin/brand/{kind}", post(brand_admin::upload_brand))
        .route("/api/admin/users/{id}", get(users_admin::detail).post(admin_user_change).delete(admin_user_delete))
        .route("/api/admin/invites", get(admin_invites).post(admin_invite_create))
        .route("/api/admin/invites/{code}", delete(admin_invite_delete))
        .route("/api/admin/channels", get(admin_channels))
        .route("/api/admin/channels/{name}", delete(admin_channel_delete))
        .route("/api/admin/settings", get(admin_settings).post(admin_settings_save))
        .route("/api/admin/mail", get(admin_mail).post(admin_mail_save))
        .route("/api/admin/mail/dns", get(admin_mail_dns))
        .route("/api/admin/mail/design", post(admin_mail_design))
        .route("/api/admin/mail/preview", get(admin_mail_preview))
        .route("/api/admin/mail/test", post(admin_mail_test))
        .route("/api/admin/restart", post(admin_restart))
        .route("/api/admin/emoji", get(admin_emoji).post(admin_emoji_add))
        .route("/api/admin/bots", get(admin_bots).post(admin_bot_create))
        .route("/api/admin/bots/{id}", delete(admin_bot_delete))
        .route("/api/admin/bots/{id}/token", post(admin_bot_token))
        .route("/api/admin/bots/{id}/name", post(admin_bot_name))
        .route("/api/admin/webhooks/{id}/name", post(admin_webhook_name))
        .route("/api/admin/webhooks", post(admin_webhook_create))
        .route("/api/admin/webhooks/{id}", delete(admin_webhook_delete))
        .route("/api/admin/webhooks/{id}/token", post(admin_webhook_token))
        .route("/api/admin/emoji/{name}", delete(admin_emoji_delete))
        .route("/api/admin/retention", get(privacy_admin::retention).post(privacy_admin::retention_save))
        .route("/api/admin/passkey/begin", post(privacy_admin::login_begin))
        .route("/api/admin/passkeys", get(privacy_admin::passkeys).post(privacy_admin::passkey_add))
        .route("/api/admin/passkeys/finish", post(privacy_admin::passkey_finish))
        .route("/api/admin/passkeys/android", post(privacy_admin::android_certs))
        .route("/api/admin/passkeys/{id}", delete(privacy_admin::passkey_delete))
        .route("/.well-known/assetlinks.json", get(crate::passkeys::assetlinks))
}
