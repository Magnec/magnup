//! Reports, server rules and the verification level (karar 0039). A child module of `api`.

use super::*;

const REASONS: &[&str] = &["spam", "harassment", "hate", "nsfw", "violence", "impersonation", "other"];

/// May `user` write yet? People with a role and those who manage messages are exempt.
pub(super) fn check_verification(app: &App, c: &Connection, user: i64) -> Result<(), ApiError> {
    let st = app.settings();
    // A guest accepted the rules on the way in; whoever called them answers for them.
    if st.verification == "none" || st.verification.is_empty() || crate::guests::is_guest(c, user)? {
        return Ok(());
    }
    // Interest roles people pick for themselves (karar 0048) do not count.
    let picked = crate::community::interest_roles(c);
    if perms::user_roles(c, user)?.iter().any(|r| !picked.contains(r)) || perms::base(c, user)? & perms::MANAGE_MESSAGES != 0 {
        return Ok(());
    }
    let (created, accepted): (i64, Option<i64>) =
        c.query_row_cached("SELECT created, rules_accepted FROM users WHERE id = ?1", [user], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let needs_rules = matches!(st.verification.as_str(), "rules" | "both") && !st.rules.trim().is_empty();
    if needs_rules && accepted.is_none() {
        return Err(ApiError::new(code::VERIFICATION, tx!("error.accept_rules")));
    }
    if matches!(st.verification.as_str(), "age" | "both") {
        let wait = created + st.verify_minutes.max(0) * 60_000 - now_ms();
        if wait > 0 {
            return Err(ApiError::new(code::VERIFICATION, tx!("error.new_member_wait", minutes = (wait + 59_999) / 60_000)));
        }
    }
    Ok(())
}

/// What `ready` tells a client about the rules and their own standing.
pub(super) fn safety_json(app: &App, c: &Connection, user: i64) -> Result<Value, ApiError> {
    let st = app.settings();
    let (created, accepted): (i64, Option<i64>) =
        c.query_row_cached("SELECT created, rules_accepted FROM users WHERE id = ?1", [user], |r| Ok((r.get(0)?, r.get(1)?)))?;
    let open = perms::base(c, user)? & perms::REPORTS != 0;
    let reports = if open { c.query_row_cached("SELECT COUNT(*) FROM reports WHERE status = 'open'", [], |r| r.get::<_, i64>(0))? } else { 0 };
    Ok(json!({
        "verification": st.verification,
        "verify_minutes": st.verify_minutes,
        "rules": st.rules,
        "rules_accepted": accepted,
        "joined": created,
        "exempt": check_verification(app, c, user).is_ok() && (perms::user_roles(c, user)?.iter().any(|r| !crate::community::interest_roles(c).contains(r)) || perms::base(c, user)? & perms::MANAGE_MESSAGES != 0),
        "require_2fa_admins": st.require_2fa_admins,
        "email_verify": st.email_verify,
        "default_channels": st.default_channels,
        "open_reports": reports,
        "welcome": super::community_api::welcome_brief(c, user)?,
    }))
}

fn report_json(c: &Connection, id: i64) -> Result<Value, ApiError> {
    let row = c.query_row_cached(
        "SELECT r.id, r.ts, ru.username, r.kind, r.message_id, tu.username, ch.name, r.reason, r.note, r.excerpt, r.status, hu.username, r.handled_at, r.outcome
         FROM reports r LEFT JOIN users ru ON ru.id = r.reporter LEFT JOIN users tu ON tu.id = r.target
         LEFT JOIN channels ch ON ch.id = r.channel_id LEFT JOIN users hu ON hu.id = r.handled_by WHERE r.id = ?1",
        [id],
        |r| {
            Ok(json!({
                "id": r.get::<_, i64>(0)?, "ts": r.get::<_, i64>(1)?, "reporter": r.get::<_, Option<String>>(2)?,
                "kind": r.get::<_, String>(3)?, "message": r.get::<_, Option<i64>>(4)?, "user": r.get::<_, Option<String>>(5)?,
                "channel": r.get::<_, Option<String>>(6)?, "reason": r.get::<_, String>(7)?, "note": r.get::<_, String>(8)?,
                "excerpt": r.get::<_, String>(9)?, "status": r.get::<_, String>(10)?, "handled_by": r.get::<_, Option<String>>(11)?,
                "handled_at": r.get::<_, Option<i64>>(12)?, "outcome": r.get::<_, String>(13)?,
            }))
        },
    )?;
    Ok(row)
}

fn notify_reviewers(app: &App, c: &Connection) -> Result<(), ApiError> {
    let open: i64 = c.query_row_cached("SELECT COUNT(*) FROM reports WHERE status = 'open'", [], |r| r.get(0))?;
    let frame = event("reports.changed", json!({ "open": open }));
    for u in app.hub.online_users() {
        if perms::base(c, u)? & perms::REPORTS != 0 {
            app.hub.send_user(u, &frame, None);
        }
    }
    Ok(())
}

pub(super) fn handle(app: &App, conn: &Conn, m: &str, p: &Value) -> R {
    let me = conn.me()?.clone();
    let c = app.db.lock().unwrap();
    match m {
        "report.create" => {
            let reason = s(p, "reason")?;
            if !REASONS.contains(&reason) {
                return Err(bad(tx!("error.report_reason", reasons = REASONS.join(", "))));
            }
            let note: String = os(p, "note").unwrap_or("").trim().chars().take(1000).collect();
            let hour: i64 = c.query_row_cached("SELECT COUNT(*) FROM reports WHERE reporter = ?1 AND ts > ?2", rusqlite::params![me.id, now_ms() - 3_600_000], |r| r.get(0))?;
            if hour >= 10 {
                return Err(ApiError::new(code::RATE_LIMITED, tx!("error.reports_too_many")));
            }
            let (kind, msg, target, channel, excerpt) = if let Some(id) = p.get("message").and_then(Value::as_i64) {
                let m = db::message_by_id(&c, id)?.filter(|m| !m.deleted).ok_or_else(|| ApiError::new(code::NOT_FOUND, tx!("error.no_such_message")))?;
                if !can_see(&c, &me, m.conv)? {
                    return Err(ApiError::new(code::NOT_FOUND, tx!("error.no_such_message")));
                }
                let ch = match m.conv {
                    Conv::Channel(ch) => Some(ch),
                    Conv::Dm(_) => None,
                };
                // The server cannot read an encrypted message: the reporter may share what
                // their app decrypted (`excerpt`), marked as given by them (4.2).
                let excerpt = if db::is_encrypted(m.extra.as_ref()) {
                    match os(p, "excerpt").map(str::trim).filter(|t| !t.is_empty()) {
                        Some(t) => format!("🔒 {}", t.chars().take(500).collect::<String>()),
                        None => String::new(),
                    }
                } else {
                    m.text.chars().take(500).collect::<String>()
                };
                ("message", Some(id), Some(m.from_id), ch, excerpt)
            } else {
                let u = user_arg(&c, p)?;
                ("user", None, Some(u.id), None, String::new())
            };
            if target == Some(me.id) {
                return Err(bad(tx!("error.cannot_report_self")));
            }
            c.execute(
                "INSERT INTO reports (ts, reporter, kind, message_id, target, channel_id, reason, note, excerpt) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                rusqlite::params![now_ms(), me.id, kind, msg, target, channel, reason, note, excerpt],
            )?;
            notify_reviewers(app, &c)?;
            Ok(json!({}))
        }
        "report.list" => {
            need_server(&c, me.id, perms::REPORTS, &tx!("error.cannot_review_reports"))?;
            let status = os(p, "status").unwrap_or("open");
            let ids: Vec<i64> = c
                .prepare_cached("SELECT id FROM reports WHERE (?1 = 'all' OR status = ?1) ORDER BY id DESC LIMIT 200")?
                .query_map([status], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let mut list = Vec::new();
            for id in ids {
                list.push(report_json(&c, id)?);
            }
            Ok(json!({ "reports": list }))
        }
        "report.resolve" => {
            need_server(&c, me.id, perms::REPORTS, &tx!("error.cannot_review_reports"))?;
            let id = i(p, "id")?;
            let status = s(p, "status")?;
            if !matches!(status, "resolved" | "dismissed" | "open") {
                return Err(bad(tx!("error.report_status")));
            }
            let outcome: String = os(p, "outcome").unwrap_or("").chars().take(300).collect();
            let n = c.execute(
                "UPDATE reports SET status = ?2, handled_by = ?3, handled_at = ?4, outcome = ?5 WHERE id = ?1",
                rusqlite::params![id, status, me.id, now_ms(), outcome],
            )?;
            if n == 0 {
                return Err(ApiError::new(code::NOT_FOUND, tx!("error.no_such_report")));
            }
            crate::audit::log(&c, me.id, "report.resolve", Some(&format!("#{id}")), json!({"status": status, "outcome": outcome}))?;
            notify_reviewers(app, &c)?;
            Ok(json!({ "report": report_json(&c, id)? }))
        }
        "server.rules" => Ok(safety_json(app, &c, me.id)?),
        "server.rules.accept" => {
            c.execute("UPDATE users SET rules_accepted = ?2 WHERE id = ?1", rusqlite::params![me.id, now_ms()])?;
            Ok(safety_json(app, &c, me.id)?)
        }
        "server.safety" => {
            need_server(&c, me.id, perms::MANAGE_SERVER, &tx!("error.cannot_change_settings"))?;
            super::account::check_admin_policy(app, &c, me.id)?;
            let mut st = app.settings();
            let mut changes = serde_json::Map::new();
            if let Some(v) = os(p, "verification") {
                if !matches!(v, "none" | "rules" | "age" | "both") {
                    return Err(bad(tx!("error.verification_values")));
                }
                st.verification = v.into();
                changes.insert("verification".into(), json!(v));
            }
            if let Some(n) = p.get("verify_minutes").and_then(Value::as_i64) {
                if !(0..=60 * 24 * 7).contains(&n) {
                    return Err(bad(tx!("error.verify_minutes")));
                }
                st.verify_minutes = n;
                changes.insert("verify_minutes".into(), json!(n));
            }
            if let Some(r) = os(p, "rules") {
                if r.chars().count() > 6000 {
                    return Err(ApiError::new(code::TOO_LARGE, tx!("error.rules_long")));
                }
                if r.trim() != st.rules.trim() {
                    // Everyone reads the new rules again.
                    c.execute("UPDATE users SET rules_accepted = NULL", [])?;
                }
                st.rules = r.trim().into();
                changes.insert("rules".into(), json!(true));
            }
            // The audit log's lifetime and the two-step rule for admins are the owner's: they
            // guard against the people they apply to.
            let owner = perms::is_owner(&c, me.id)?;
            if let Some(b) = p.get("require_2fa_admins").and_then(Value::as_bool).filter(|b| *b != st.require_2fa_admins) {
                if !owner {
                    return Err(ApiError::new(code::FORBIDDEN, tx!("error.owner_only_setting", setting = "require_2fa_admins")));
                }
                // Nobody locks themselves out: turn it on for yourself first.
                if b && !super::account::two_factor_on(&c, me.id)? {
                    return Err(ApiError::new(code::FORBIDDEN, tx!("error.own_2fa_first")));
                }
                st.require_2fa_admins = b;
                changes.insert("require_2fa_admins".into(), json!(b));
            }
            if let Some(b) = p.get("email_verify").and_then(Value::as_bool) {
                st.email_verify = b;
                changes.insert("email_verify".into(), json!(b));
            }
            if let Some(list) = p.get("default_channels").and_then(Value::as_array) {
                let mut out: Vec<String> = Vec::new();
                for v in list.iter().filter_map(Value::as_str) {
                    let n = if v.starts_with('#') { v.to_string() } else { format!("#{v}") };
                    if !crate::util::valid_channel(&n) {
                        return Err(bad(tx!("error.not_channel_name", v = v)));
                    }
                    if !out.iter().any(|x| x.eq_ignore_ascii_case(&n)) {
                        out.push(n);
                    }
                }
                if out.len() > 10 {
                    return Err(bad(tx!("error.default_channels_max")));
                }
                st.default_channels = out.clone();
                changes.insert("default_channels".into(), json!(out));
            }
            // Others' apps send the field with every save (4.0 sends 90 whatever is set): a
            // change from them is left out rather than refusing the whole save.
            if let Some(n) = p.get("audit_days").and_then(Value::as_i64).filter(|n| *n != st.audit_days && owner) {
                if !(7..=3650).contains(&n) {
                    return Err(bad(tx!("error.audit_days")));
                }
                st.audit_days = n;
                changes.insert("audit_days".into(), json!(n));
            }
            drop(c);
            app.save_settings(st).map_err(|e| ApiError::new(code::INTERNAL, e))?;
            let c = app.db.lock().unwrap();
            crate::audit::log(&c, me.id, "server.safety", None, Value::Object(changes))?;
            for u in app.hub.online_users() {
                app.hub.send_user(u, &event("safety.changed", safety_json(app, &c, u)?), None);
            }
            Ok(json!({}))
        }
        _ => Err(bad(tx!("error.unknown_method", method = m))),
    }
}
