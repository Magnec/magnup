//! Your own account (karar 0039): two-step login, downloading your data, deleting your
//! account after a seven-day wait. A child module of `api`.

use super::*;
use std::io::Write;

/// Seven days to change your mind.
pub(super) const DELETE_WAIT_MS: i64 = 7 * 86_400_000;

struct Security {
    secret: Option<String>,
    on: bool,
    recovery: Vec<String>,
    delete_at: Option<i64>,
}

fn security(c: &Connection, user: i64) -> Result<Security, ApiError> {
    Ok(c.query_row("SELECT totp_secret, totp_on, recovery, delete_at FROM users WHERE id = ?1", [user], |r| {
        let rec: String = r.get(2)?;
        Ok(Security {
            secret: r.get(0)?,
            on: r.get::<_, i64>(1)? != 0,
            recovery: serde_json::from_str(&rec).unwrap_or_default(),
            delete_at: r.get(3)?,
        })
    })?)
}

fn unix_now() -> u64 {
    (now_ms() / 1000) as u64
}

/// Checks a code from the authenticator app, or uses up one recovery code.
pub fn check_second_step(c: &Connection, user: i64, code: &str) -> Result<bool, ApiError> {
    let sec = security(c, user)?;
    let Some(secret) = sec.secret.filter(|_| sec.on) else { return Ok(true) };
    if let Some(step) = crate::totp::matching_step(&secret, code, unix_now()) {
        // Each code works once: one seen over someone's shoulder, or replayed, is refused
        // for the rest of its window, and so are older ones.
        return Ok(totp_fresh(user, step));
    }
    let hashed = util::sha256_hex(code.trim().to_lowercase().as_str());
    if sec.recovery.contains(&hashed) {
        let rest: Vec<&String> = sec.recovery.iter().filter(|h| **h != hashed).collect();
        c.execute("UPDATE users SET recovery = ?2 WHERE id = ?1", rusqlite::params![user, serde_json::to_string(&rest).unwrap_or_default()])?;
        return Ok(true);
    }
    Ok(false)
}

/// Records `step` as the latest code used by `user`; false when it is not newer than the
/// last one (kept in memory: a code's window is 90 seconds).
fn totp_fresh(user: i64, step: u64) -> bool {
    use std::collections::HashMap;
    static LAST: std::sync::Mutex<Option<HashMap<i64, u64>>> = std::sync::Mutex::new(None);
    let mut g = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let map = g.get_or_insert_with(HashMap::new);
    let now_step = unix_now() / 30;
    if map.len() > 10_000 {
        map.retain(|_, s| *s + 2 >= now_step);
    }
    match map.get(&user) {
        Some(last) if *last >= step => false,
        _ => {
            map.insert(user, step);
            true
        }
    }
}

/// [`check_second_step`] with a limit: after [`CODE_FAILS_PER_ACCOUNT`] wrong codes in
/// [`FAIL_WINDOW_MS`] the account takes no more codes for a while (a six-digit code would
/// otherwise fall to guessing over many connections).
pub fn check_second_step_limited(app: &App, c: &Connection, user: i64, code: &str) -> Result<bool, ApiError> {
    let key = format!("2fa:{user}");
    if app.throttle.blocked(&key, CODE_FAILS_PER_ACCOUNT, FAIL_WINDOW_MS) {
        return Err(ApiError::new(code::RATE_LIMITED, tx!("error.too_many_codes")));
    }
    let ok = check_second_step(c, user, code)?;
    if !ok {
        app.throttle.fail(&key);
    }
    Ok(ok)
}

pub fn two_factor_on(c: &Connection, user: i64) -> Result<bool, ApiError> {
    Ok(security(c, user)?.on)
}

/// When the server asks admins to use two-step login, admin work waits until they do.
pub fn check_admin_policy(app: &App, c: &Connection, user: i64) -> Result<(), ApiError> {
    if !app.settings().require_2fa_admins || perms::base(c, user)? & perms::ADMIN == 0 || two_factor_on(c, user)? {
        return Ok(());
    }
    Err(ApiError::new(code::FORBIDDEN, tx!("error.admin_needs_2fa")))
}

fn status(c: &Connection, user: i64) -> Result<Value, ApiError> {
    let sec = security(c, user)?;
    Ok(json!({"two_factor": sec.on, "recovery_left": sec.recovery.len(), "delete_at": sec.delete_at, "passkeys": crate::passkeys::count(c, user)?}))
}

/// The password asked again for a sensitive change. Limited per account like codes, so a
/// stolen session cannot be used to guess the password.
pub(crate) async fn password_ok(app: &App, user: i64, password: &str) -> Result<bool, ApiError> {
    let key = format!("reauth:{user}");
    // Counted before the slow hash and forgiven on success, so parallel tries on many
    // connections cannot all pass the check (as for logins).
    let Some(slot) = app.throttle.reserve(&key, CODE_FAILS_PER_ACCOUNT, FAIL_WINDOW_MS) else {
        return Err(ApiError::new(code::RATE_LIMITED, tx!("error.too_many_passwords")));
    };
    let hash = {
        let c = app.db.lock().unwrap();
        db::user_by_id(&c, user)?.map(|u| u.pass).unwrap_or_else(dummy_hash)
    };
    let ok = slow_password(password.to_string(), hash).await;
    if ok {
        app.throttle.forgive(&key, slot);
    }
    Ok(ok)
}

/// The account password asked again (4.1) before a change a stolen session must not make
/// alone: turning two-step login on, replacing the encryption key. A request without it
/// gets `password_required`, whose text tells older apps (which never send it) to update.
pub(crate) async fn require_password(app: &App, user: i64, p: &Value) -> Result<(), ApiError> {
    let Some(password) = os(p, "password").filter(|x| !x.is_empty()) else {
        return Err(ApiError::new(code::PASSWORD_REQUIRED, tx!("error.password_required")));
    };
    if !password_ok(app, user, password).await? {
        return Err(ApiError::new(code::UNAUTHORIZED, tx!("error.password_wrong")));
    }
    Ok(())
}

/// Before adding a way to log in (a passkey): the password and, when two-step login is on,
/// its code too. A passkey stands in for both at login, so adding one must not need less
/// than turning two-step login off.
pub(crate) async fn reauth_full(app: &App, user: i64, password: &str, code: Option<&str>) -> Result<(), ApiError> {
    if !password_ok(app, user, password).await? {
        return Err(ApiError::new(code::UNAUTHORIZED, tx!("error.password_wrong")));
    }
    let c = app.db.lock().unwrap();
    if two_factor_on(&c, user)? {
        match code.map(str::trim).filter(|x| !x.is_empty()) {
            None => return Err(ApiError::new(code::TOTP_REQUIRED, tx!("error.totp_required"))),
            Some(x) if !check_second_step_limited(app, &c, user, x)? => return Err(ApiError::new(code::INVALID_CODE, tx!("error.totp_wrong"))),
            Some(_) => {}
        }
    }
    Ok(())
}

fn new_recovery(c: &Connection, user: i64) -> Result<Vec<String>, ApiError> {
    let codes = crate::totp::recovery_codes();
    let hashed: Vec<String> = codes.iter().map(|x| util::sha256_hex(x)).collect();
    c.execute("UPDATE users SET recovery = ?2 WHERE id = ?1", rusqlite::params![user, serde_json::to_string(&hashed).unwrap_or_default()])?;
    Ok(codes)
}

pub(super) async fn handle(app: &Arc<App>, conn: &Conn, m: &str, p: &Value) -> R {
    let me = conn.me()?.clone();
    match m {
        "account.status" => status(&app.db.lock().unwrap(), me.id),
        "account.2fa.setup" => {
            let c = app.db.lock().unwrap();
            if two_factor_on(&c, me.id)? {
                return Err(ApiError::new(code::CONFLICT, tx!("error.2fa_already_on")));
            }
            let secret = crate::totp::new_secret();
            c.execute("UPDATE users SET totp_secret = ?2 WHERE id = ?1", rusqlite::params![me.id, secret])?;
            let issuer = app.settings().name;
            let enc = |x: &str| percent_encoding::utf8_percent_encode(x, percent_encoding::NON_ALPHANUMERIC).to_string();
            let uri = format!("otpauth://totp/{}:{}?secret={secret}&issuer={}&digits=6&period=30", enc(&issuer), enc(&me.username), enc(&issuer));
            Ok(json!({"secret": secret, "uri": uri}))
        }
        "account.2fa.enable" => {
            let code_s = s(p, "code")?;
            {
                let c = app.db.lock().unwrap();
                let sec = security(&c, me.id)?;
                if sec.secret.is_none() {
                    return Err(bad(tx!("error.2fa_setup_first")));
                }
                if sec.on {
                    return Err(ApiError::new(code::CONFLICT, tx!("error.2fa_already_on")));
                }
            }
            require_password(app, me.id, p).await?;
            let c = app.db.lock().unwrap();
            let sec = security(&c, me.id)?;
            let Some(secret) = sec.secret else { return Err(bad(tx!("error.2fa_setup_first"))) };
            if sec.on {
                return Err(ApiError::new(code::CONFLICT, tx!("error.2fa_already_on")));
            }
            if !crate::totp::check(&secret, code_s, unix_now()) {
                return Err(ApiError::new(code::INVALID_CODE, tx!("error.totp_wrong")));
            }
            c.execute("UPDATE users SET totp_on = 1 WHERE id = ?1", [me.id])?;
            let codes = new_recovery(&c, me.id)?;
            Ok(json!({"recovery": codes}))
        }
        "account.2fa.disable" | "account.2fa.recovery" => {
            let password = s(p, "password")?.to_string();
            let code_s = s(p, "code")?.to_string();
            if !password_ok(app, me.id, &password).await? {
                return Err(ApiError::new(code::UNAUTHORIZED, tx!("error.password_wrong")));
            }
            let c = app.db.lock().unwrap();
            if !two_factor_on(&c, me.id)? {
                return Err(bad(tx!("error.2fa_off")));
            }
            if !check_second_step_limited(app, &c, me.id, &code_s)? {
                return Err(ApiError::new(code::INVALID_CODE, tx!("error.totp_wrong")));
            }
            if m == "account.2fa.disable" {
                c.execute("UPDATE users SET totp_on = 0, totp_secret = NULL, recovery = '[]' WHERE id = ?1", [me.id])?;
                Ok(json!({}))
            } else {
                Ok(json!({"recovery": new_recovery(&c, me.id)?}))
            }
        }
        // Passkeys (karar 0048 §G). Adding one asks for the password (and the two-step
        // code when that is on): a stolen session alone cannot plant a way back in.
        "account.passkey.list" => {
            let app2: &App = app;
            Ok(json!({"passkeys": crate::passkeys::list(&app.db.lock().unwrap(), me.id)?, "available": crate::passkeys::available(app2)}))
        }
        "account.passkey.begin" => {
            let password = s(p, "password")?.to_string();
            reauth_full(app, me.id, &password, os(p, "code")).await?;
            crate::passkeys::register_begin(app, me.id)
        }
        "account.passkey.finish" => {
            let challenge = s(p, "challenge")?;
            let credential = p.get("credential").cloned().unwrap_or(Value::Null);
            crate::passkeys::register_finish(app, me.id, challenge, &credential, os(p, "name").unwrap_or(""))
        }
        "account.passkey.delete" => {
            let id = s(p, "id")?;
            if !crate::passkeys::delete(&app.db.lock().unwrap(), me.id, id)? {
                return Err(ApiError::new(code::NOT_FOUND, tx!("error.no_such_passkey")));
            }
            Ok(json!({}))
        }
        "account.export" => {
            let path = app.cfg.data_dir.join("exports");
            std::fs::create_dir_all(&path).map_err(|e| ApiError::new(code::INTERNAL, e.to_string()))?;
            // One export a day is plenty.
            let marker = path.join(format!("{}.last", me.id));
            // The day's slot is claimed before the (long) build, under one lock, so parallel
            // requests cannot all pass the check.
            static CLAIM: std::sync::Mutex<()> = std::sync::Mutex::new(());
            {
                let _g = CLAIM.lock().unwrap();
                if let Ok(meta) = std::fs::metadata(&marker) {
                    if meta.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() < 86_400) {
                        return Err(ApiError::new(code::RATE_LIMITED, tx!("error.export_daily")));
                    }
                }
                std::fs::write(&marker, b"").map_err(|e| ApiError::new(code::INTERNAL, e.to_string()))?;
            }
            let token = util::new_token();
            let file = path.join(format!("{token}.zip"));
            let app2 = app.clone();
            let user = me.id;
            let f2 = file.clone();
            let built = tokio::task::spawn_blocking(move || build_export(&app2, user, &f2))
                .await
                .map_err(|e| ApiError::new(code::INTERNAL, e.to_string()))
                .and_then(|r| r);
            let size = match built {
                Ok(size) => size,
                Err(e) => {
                    // A failed export does not use up the day.
                    let _ = std::fs::remove_file(&marker);
                    return Err(e);
                }
            };
            Ok(json!({"url": format!("{}/media/x/{token}.zip", app.public_url()), "size": size, "expires": now_ms() + 86_400_000}))
        }
        "account.delete" => {
            let password = s(p, "password")?.to_string();
            if !password_ok(app, me.id, &password).await? {
                return Err(ApiError::new(code::UNAUTHORIZED, tx!("error.password_wrong")));
            }
            let c = app.db.lock().unwrap();
            if perms::is_owner(&c, me.id)? {
                let owners: i64 = c.query_row("SELECT COUNT(*) FROM users WHERE role = 'owner'", [], |r| r.get(0))?;
                if owners <= 1 {
                    return Err(bad(tx!("error.only_owner_delete")));
                }
            }
            if two_factor_on(&c, me.id)? && !check_second_step_limited(app, &c, me.id, os(p, "code").unwrap_or(""))? {
                return Err(ApiError::new(code::TOTP_REQUIRED, tx!("error.totp_required")));
            }
            let msgs = p.get("delete_messages").and_then(Value::as_bool).unwrap_or(false);
            let at = now_ms() + DELETE_WAIT_MS;
            c.execute("UPDATE users SET delete_at = ?2, delete_messages = ?3 WHERE id = ?1", rusqlite::params![me.id, at, msgs as i64])?;
            Ok(status(&c, me.id)?)
        }
        "account.delete.cancel" => {
            let c = app.db.lock().unwrap();
            c.execute("UPDATE users SET delete_at = NULL, delete_messages = 0 WHERE id = ?1", [me.id])?;
            Ok(status(&c, me.id)?)
        }
        _ => Err(bad(tx!("error.unknown_method", method = m))),
    }
}

/// Writes everything of `user` into a ZIP: profile, the messages they wrote, their private
/// conversations in full, files they uploaded and their avatar. Returns the size.
fn build_export(app: &App, user: i64, path: &std::path::Path) -> Result<u64, ApiError> {
    let internal = |e: &dyn std::fmt::Display| ApiError::new(code::INTERNAL, e.to_string());
    let c = app.db.lock().unwrap();
    let u = db::user_by_id(&c, user)?.ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("game.err.no_account")))?;
    let lang = db::user_lang(&c, user);
    let created: i64 = c.query_row("SELECT created FROM users WHERE id = ?1", [user], |r| r.get(0))?;
    let roles: Vec<String> = perms::roles(&c)?.into_iter().filter(|r| u.roles.contains(&r.id)).map(|r| r.name).collect();
    let profile = json!({
        "username": u.username, "email": u.email, "display_name": u.display_name, "about": u.about,
        "created": created, "owner": u.role == "owner", "roles": roles, "server": app.settings().name,
        "exported": now_ms(),
    });
    let mut st_mine = c.prepare(
        "SELECT m.id, m.ts, COALESCE(ch.name, ''), m.dm_id, m.text, m.edited, m.reply_to, m.thread FROM messages m
         LEFT JOIN channels ch ON ch.id = m.channel_id WHERE m.from_id = ?1 AND m.deleted = 0 AND m.channel_id IS NOT NULL ORDER BY m.id",
    )?;
    let mine: Vec<Value> = st_mine
        .query_map([user], |r| {
            Ok(json!({"id": r.get::<_, i64>(0)?, "ts": r.get::<_, i64>(1)?, "channel": r.get::<_, String>(2)?,
                "text": r.get::<_, String>(4)?, "edited": r.get::<_, Option<i64>>(5)?, "reply_to": r.get::<_, Option<i64>>(6)?, "thread": r.get::<_, Option<i64>>(7)?}))
        })?
        .collect::<rusqlite::Result<_>>()?;
    drop(st_mine);
    let mut dms = Vec::new();
    for (dm, other) in db::dms_of_user(&c, user)? {
        let name = db::user_by_id(&c, other)?.map(|x| x.username).unwrap_or_else(|| format!("kisi-{other}"));
        let mut st = c.prepare("SELECT m.ts, u.username, m.text, m.edited FROM messages m JOIN users u ON u.id = m.from_id WHERE m.dm_id = ?1 AND m.deleted = 0 ORDER BY m.id")?;
        let lines: Vec<Value> = st
            .query_map([dm], |r| Ok(json!({"ts": r.get::<_, i64>(0)?, "from": r.get::<_, String>(1)?, "text": r.get::<_, String>(2)?, "edited": r.get::<_, Option<i64>>(3)?})))?
            .collect::<rusqlite::Result<_>>()?;
        dms.push((name, lines));
    }
    // Chats of the person's accounts on other networks, as they are kept here.
    let mut bridged = Vec::new();
    let rooms: Vec<(i64, String, String, String)> = c
        .prepare("SELECT r.id, a.network, a.name, r.name FROM br_rooms r JOIN br_accounts a ON a.id = r.account_id WHERE a.user_id = ?1 ORDER BY a.id, r.id")?
        .query_map([user], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, network, account, room) in rooms {
        let lines: Vec<Value> = c
            .prepare_cached("SELECT ts, author, mine, body FROM br_messages WHERE room_id = ?1 AND deleted = 0 ORDER BY ts, id")?
            .query_map([id], |r| Ok(json!({"ts": r.get::<_, i64>(0)?, "from": r.get::<_, String>(1)?, "mine": r.get::<_, bool>(2)?, "text": r.get::<_, String>(3)?})))?
            .collect::<rusqlite::Result<_>>()?;
        if !lines.is_empty() {
            bridged.push(json!({"network": network, "account": account, "room": room, "messages": lines}));
        }
    }
    let files: Vec<(String, String, String)> = c
        .prepare("SELECT id, name, path FROM attachments WHERE uploader = ?1")?
        .query_map([user], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    drop(c);

    let out = std::fs::File::create(path).map_err(|e| internal(&e))?;
    let mut z = zip::ZipWriter::new(out);
    let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let put = |z: &mut zip::ZipWriter<std::fs::File>, name: &str, data: &[u8]| -> Result<(), ApiError> {
        z.start_file(name, opt).map_err(|e| internal(&e))?;
        z.write_all(data).map_err(|e| internal(&e))
    };
    // In the account's language; the file names inside stay the same in every language.
    put(&mut z, &crate::i18n::t(lang, "export.readme_name", None), crate::i18n::t(lang, "export.readme", None).as_bytes())?;
    put(&mut z, "profil.json", serde_json::to_string_pretty(&profile).unwrap_or_default().as_bytes())?;
    put(&mut z, "mesajlar.json", serde_json::to_string_pretty(&mine).unwrap_or_default().as_bytes())?;
    for (name, lines) in &dms {
        let safe: String = name.chars().map(|ch| if ch.is_alphanumeric() || ch == '-' || ch == '_' || ch == '.' { ch } else { '_' }).collect();
        put(&mut z, &format!("ozel-mesajlar/{safe}.json"), serde_json::to_string_pretty(lines).unwrap_or_default().as_bytes())?;
    }
    if !bridged.is_empty() {
        put(&mut z, "kopruler.json", serde_json::to_string_pretty(&bridged).unwrap_or_default().as_bytes())?;
    }
    for (id, name, rel) in &files {
        if let Ok(bytes) = std::fs::read(app.files_dir().join(rel)) {
            let safe: String = name.chars().map(|ch| if ch == '/' || ch == '\\' { '_' } else { ch }).collect();
            put(&mut z, &format!("dosyalar/{id}-{safe}"), &bytes)?;
        }
    }
    if let Some(h) = &u.avatar {
        if let Ok(bytes) = std::fs::read(app.avatars_dir().join(format!("{h}.png"))) {
            put(&mut z, "avatar.png", &bytes)?;
        }
    }
    z.finish().map_err(|e| internal(&e))?;
    Ok(std::fs::metadata(path).map(|m| m.len()).unwrap_or(0))
}

/// Deletes accounts whose seven days have passed. Without "delete my messages" too, the
/// person becomes "Silinmiş kullanıcı" and their channel messages stay.
pub fn run_deletions(app: &App) {
    let now = now_ms();
    let due: Vec<(i64, bool)> = {
        let c = app.db.lock().unwrap();
        let Ok(mut st) = c.prepare("SELECT id, delete_messages FROM users WHERE delete_at IS NOT NULL AND delete_at <= ?1") else { return };
        st.query_map([now], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? != 0))).map(|x| x.filter_map(Result::ok).collect()).unwrap_or_default()
    };
    for (user, msgs) in due {
        if let Err(e) = delete_account(app, user, msgs) {
            tracing::error!("hesap {user} silinemedi: {}", e.msg);
        }
    }
}

pub fn delete_account(app: &App, user: i64, with_messages: bool) -> Result<(), ApiError> {
    let sessions;
    let files: Vec<String>;
    let avatar: Option<String>;
    {
        let guard = app.db.lock().unwrap();
        // All or nothing: a step that fails leaves the account as it was, not half gone.
        let c = guard.unchecked_transaction()?;
        sessions = db::session_ids(&c, user)?;
        let row = db::user_by_id(&c, user)?;
        avatar = row.as_ref().and_then(|u| u.avatar.clone());
        let name = row.map(|u| u.username).unwrap_or_default();
        if with_messages {
            // Files go with the account; the search index forgets the messages.
            files = c.prepare("SELECT path FROM attachments WHERE uploader = ?1")?.query_map([user], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            c.execute("DELETE FROM msg_fts WHERE rowid IN (SELECT id FROM messages WHERE from_id = ?1)", [user])?;
            c.execute("DELETE FROM users WHERE id = ?1", [user])?;
        } else {
            // Private conversations and unattached files go; channel messages stay, signed "Silinmiş kullanıcı".
            files = c
                .prepare("SELECT path FROM attachments WHERE uploader = ?1 AND (message_id IS NULL OR message_id IN (SELECT id FROM messages WHERE dm_id IS NOT NULL))")?
                .query_map([user], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            c.execute("DELETE FROM msg_fts WHERE rowid IN (SELECT m.id FROM messages m JOIN dms d ON d.id = m.dm_id WHERE d.a = ?1 OR d.b = ?1)", [user])?;
            c.execute("DELETE FROM dms WHERE a = ?1 OR b = ?1", [user])?;
            c.execute("DELETE FROM attachments WHERE uploader = ?1 AND message_id IS NULL", [user])?;
            // Ways back in go too: passkeys, encryption devices, phones, nearby certificates,
            // messages still waiting to be sent, and stored encryption history.
            for t in ["sessions", "user_roles", "members", "reactions", "reads", "codes", "bans", "passkeys", "e2ee_devices", "push_devices", "nearby_certs", "scheduled", "e2ee_history", "br_accounts", "br_bots", "sp_members"] {
                c.execute(&format!("DELETE FROM {t} WHERE user_id = ?1"), [user])?;
            }
            // `silinmis-` names cannot be registered; one taken before that rule is stepped
            // around rather than blocking the deletion.
            let mut anon = format!("silinmis-{user}");
            if db::user_by_name(&c, &anon)?.is_some_and(|u| u.id != user) {
                anon = format!("silinmis-{user}-{}", util::new_token()[..8].to_lowercase());
            }
            c.execute(
                "UPDATE users SET username = ?2, uname = ?2, email = ?3, email_l = ?3, pass = '!', display_name = 'Silinmiş kullanıcı', about = '',
                 avatar = NULL, role = 'member', kind = 'deleted', totp_secret = NULL, totp_on = 0, recovery = '[]', delete_at = NULL, webauthn_id = NULL,
                 e2ee_key = NULL, e2ee_backup = NULL, e2ee_sign = NULL, e2ee_ksig = NULL WHERE id = ?1",
                rusqlite::params![user, anon, format!("{anon}@silindi.invalid")],
            )?;
        }
        crate::audit::log(&c, user, "account.deleted", Some(&name), json!({"messages": with_messages}))?;
        c.commit()?;
    }
    for f in files {
        let _ = std::fs::remove_file(app.files_dir().join(f));
    }
    // The profile picture's file goes too, unless another account uses the same picture.
    if let Some(h) = avatar {
        crate::http::forget_avatar(app, &h);
    }
    app.hub.close_sessions(&sessions);
    Ok(())
}
