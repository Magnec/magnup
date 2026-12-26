//! Customer satisfaction surveys (5.0 K5c, karar 0062, docs/OMNICHANNEL.md §8.7, PROTOCOL
//! §41 **Satisfaction survey**). A child module of `api::support`.
//!
//! When an agent (or a rule) resolves a conversation an agent has answered, and the workspace
//! asks for it, the customer gets one question on the same channel: 1 to 5 and a comment.
//! * Site widget: buttons right under the question (the visitor's own socket answers).
//! * Every other channel: the question with a link to a small page on this server, and a
//!   plain digit 1–5 sent back within 24 hours counts too (WhatsApp, Telegram…).
//!
//! Safety: the link carries 256 random bits; only its SHA-256 is stored. The page has no
//! script, a strict CSP, no referrer, no caching and is not indexed; answering takes a POST
//! (mail scanners that open links do not answer for the customer). Answers can change for 7
//! days, then the link stops working. One survey per conversation, ever.

use super::*;
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use base64::Engine;
use rand::RngCore;

pub const ANSWER_MS: i64 = 7 * 86_400_000;
pub const DIGIT_MS: i64 = 24 * 3_600_000;
pub const MAX_COMMENT: usize = 1000;
const MAX_MESSAGE: usize = 500;

/// `settings.csat`: `{enabled, message?}` (`message`: the question, ≤ 500 characters; empty:
/// the default in the workspace's language).
pub fn clean(v: &Value) -> Result<Value, &'static str> {
    let o = v.as_object().ok_or("csat")?;
    let mut out = serde_json::Map::new();
    for (k, x) in o {
        match k.as_str() {
            "enabled" => {
                out.insert(k.clone(), json!(x.as_bool().ok_or("csat.enabled")?));
            }
            "message" => {
                let m = x.as_str().ok_or("csat.message")?.trim().replace('\r', "");
                if m.chars().count() > MAX_MESSAGE || m.chars().any(|c| c.is_control() && c != '\n') {
                    return Err("csat.message");
                }
                out.insert(k.clone(), json!(m));
            }
            _ => return Err("csat"),
        }
    }
    Ok(Value::Object(out))
}

fn lang_of(settings: &Value) -> &'static str {
    match settings["lang"].as_str() {
        Some("en") => "en",
        _ => "tr",
    }
}

/// The language a workspace writes to its customers in.
pub(super) fn ws_lang(c: &Connection, ws: i64) -> &'static str {
    let s: Option<String> = c.query_row_cached("SELECT settings FROM sp_workspaces WHERE id = ?1", [ws], |r| r.get(0)).optional().ok().flatten();
    lang_of(&s.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default())
}

fn question(settings: &Value) -> String {
    match settings["csat"]["message"].as_str().filter(|m| !m.is_empty()) {
        Some(m) => m.to_string(),
        None if lang_of(settings) == "en" => "How did we do? Please rate this conversation from 1 (poor) to 5 (excellent).".into(),
        None => "Görüşmemizi nasıl buldunuz? Lütfen 1 (kötü) ile 5 (çok iyi) arasında puanlayın.".into(),
    }
}

fn new_token() -> String {
    let mut b = [0u8; 32];
    rand::rng().fill_bytes(&mut b);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

fn token_ok(t: &str) -> bool {
    t.len() == 43 && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// After a conversation became resolved (by an agent or a rule): sends the survey when the
/// workspace asks for one and the conversation has had an agent's reply. Never fails its
/// caller.
pub fn on_resolved(app: &App, c: &Connection, ws: i64, conv: i64) {
    if let Err(e) = send(app, c, ws, conv) {
        tracing::warn!(ws, conv, "support survey: {}", e.msg);
    }
}

fn send(app: &App, c: &Connection, ws: i64, conv: i64) -> Result<(), ApiError> {
    let settings: String = c.query_row_cached("SELECT settings FROM sp_workspaces WHERE id = ?1", [ws], |r| r.get(0))?;
    let settings: Value = serde_json::from_str(&settings).unwrap_or_default();
    if settings["csat"]["enabled"] != true {
        return Ok(());
    }
    let row = c
        .query_row_cached(
            "SELECT v.inbox_id, v.contact_id, v.assignee_id, v.team_id, v.first_reply_at, v.last_incoming, i.kind, i.name, i.enabled,
                    EXISTS (SELECT 1 FROM sp_csat s WHERE s.conversation_id = v.id)
             FROM sp_conversations v JOIN sp_inboxes i ON i.id = v.inbox_id
             WHERE v.id = ?1 AND v.workspace_id = ?2 AND v.status = 'resolved'",
            params![conv, ws],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, Option<i64>>(2)?,
                    r.get::<_, Option<i64>>(3)?,
                    r.get::<_, Option<i64>>(4)?,
                    r.get::<_, Option<i64>>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, bool>(8)?,
                    r.get::<_, bool>(9)?,
                ))
            },
        )
        .optional()?;
    let Some((inbox, contact, assignee, team, replied, last_in, kind, inbox_name, enabled, asked)) = row else { return Ok(()) };
    let now = now_ms();
    // Nothing to rate without an agent's answer; one survey per conversation; WhatsApp takes
    // free text only within 24 hours of the customer's last message.
    if replied.is_none() || asked || !enabled || (kind == "whatsapp" && last_in.is_none_or(|t| now - t > DIGIT_MS)) {
        return Ok(());
    }
    let blocked: bool = c.query_row_cached("SELECT blocked FROM sp_contacts WHERE id = ?1", [contact], |r| r.get(0))?;
    if blocked {
        return Ok(());
    }
    let token = new_token();
    let widget = kind == "widget";
    let q = question(&settings);
    let text = if widget {
        q
    } else {
        let link = format!("{}/support/csat/{token}", app.cfg.public_url());
        let hint = if lang_of(&settings) == "en" { "Reply with a digit, or use this link:" } else { "Yalnız rakamla yanıtlayabilir ya da bu bağlantıyı kullanabilirsiniz:" };
        format!("{q}\n{hint} {link}")
    };
    let tx = c.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO sp_messages (workspace_id, conversation_id, inbox_id, kind, body, delivery, created, auto) VALUES (?1, ?2, ?3, 'out', ?4, ?5, ?6, 1)",
        params![ws, conv, inbox, text, if widget { "sent" } else { "queued" }, now],
    )?;
    let mid = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO sp_csat (workspace_id, conversation_id, inbox_id, contact_id, assignee_id, team_id, message_id, token_hash, created)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![ws, conv, inbox, contact, assignee, team, mid, util::sha256_hex(&token), now],
    )?;
    tx.commit()?;
    send_msg_event(app, c, ws, &msg_row(c, ws, mid)?)?;
    if widget {
        crate::widget::deliver_survey(app, c, contact, mid, &inbox_name, &text, now);
    }
    Ok(())
}

/// A message that is only a digit 1–5 (a survey answer on a chat channel).
pub fn digit(text: &str) -> Option<i64> {
    match text.trim() {
        t @ ("1" | "2" | "3" | "4" | "5") => t.parse().ok(),
        _ => None,
    }
}

/// The survey a digit from this customer on this inbox answers: sent within 24 hours,
/// unanswered, the newest. `(survey, conversation)`.
pub fn waiting_digit(c: &Connection, inbox: i64, contact: i64, now: i64) -> rusqlite::Result<Option<(i64, i64)>> {
    c.query_row_cached(
        "SELECT id, conversation_id FROM sp_csat WHERE contact_id = ?1 AND inbox_id = ?2 AND created > ?3 AND rating IS NULL ORDER BY id DESC LIMIT 1",
        params![contact, inbox, now - DIGIT_MS],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()
}

fn clean_comment(s: &str) -> String {
    s.replace('\r', "").chars().filter(|c| !c.is_control() || *c == '\n').collect::<String>().trim().chars().take(MAX_COMMENT).collect()
}

/// Stores an answer (a later one replaces it) and writes the system line. Returns the
/// workspace, the conversation and the system line's id.
pub fn record(c: &Connection, survey: i64, rating: i64, comment: &str, now: i64) -> Result<(i64, i64, i64), ApiError> {
    if !(1..=5).contains(&rating) {
        return Err(bad(tx!("error.support_bad_field", key = "rating")));
    }
    let comment = clean_comment(comment);
    let (ws, conv, inbox): (i64, i64, i64) =
        c.query_row_cached("SELECT workspace_id, conversation_id, inbox_id FROM sp_csat WHERE id = ?1", [survey], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    c.execute("UPDATE sp_csat SET rating = ?1, comment = ?2, answered = ?3 WHERE id = ?4", params![rating, comment, now, survey])?;
    c.prepare_cached("INSERT INTO sp_messages (workspace_id, conversation_id, inbox_id, kind, body, created) VALUES (?1, ?2, ?3, 'system', ?4, ?5)")?
        .execute(params![ws, conv, inbox, json!({"event": "csat", "rating": rating, "comment": comment}).to_string(), now])?;
    Ok((ws, conv, c.last_insert_rowid()))
}

/// Tells the workspace about an answer.
pub fn answered(app: &App, c: &Connection, ws: i64, conv: i64, sys: i64) -> Result<(), ApiError> {
    send_msg_event(app, c, ws, &msg_row(c, ws, sys)?)?;
    conv_event(app, c, ws, &conv_row(c, ws, conv)?)
}

/// A widget visitor's answer to the survey of their latest conversation in this inbox.
pub fn widget_answer(app: &App, inbox: i64, contact: i64, rating: i64, comment: &str) -> bool {
    let c = app.db.lock().unwrap();
    let now = now_ms();
    let found: Option<i64> = c
        .query_row_cached(
            "SELECT s.id FROM sp_csat s WHERE s.contact_id = ?1 AND s.inbox_id = ?2 AND s.created > ?3
               AND s.conversation_id = (SELECT id FROM sp_conversations WHERE contact_id = ?1 AND inbox_id = ?2 ORDER BY id DESC LIMIT 1)",
            params![contact, inbox, now - ANSWER_MS],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten();
    let Some(survey) = found else { return false };
    match record(&c, survey, rating, comment, now) {
        Ok((ws, conv, sys)) => answered(app, &c, ws, conv, sys).is_ok(),
        Err(_) => false,
    }
}

/// The widget's view of a survey message: `{rating}` (null while unanswered), or null.
pub fn widget_state(c: &Connection, message: i64) -> Value {
    c.query_row_cached("SELECT rating FROM sp_csat WHERE message_id = ?1", [message], |r| r.get::<_, Option<i64>>(0))
        .optional()
        .ok()
        .flatten()
        .map(|r| json!({"rating": r}))
        .unwrap_or(Value::Null)
}

// ------------------------------------------------------------------ the page

struct Survey {
    id: i64,
    rating: Option<i64>,
    comment: String,
    business: String,
    lang: &'static str,
}

fn survey_by(app: &App, token: &str) -> Option<Survey> {
    if !app.cfg.support.enabled || !token_ok(token) {
        return None;
    }
    let c = app.db.lock().unwrap();
    c.query_row_cached(
        "SELECT s.id, s.rating, s.comment, i.name, w.settings FROM sp_csat s JOIN sp_inboxes i ON i.id = s.inbox_id JOIN sp_workspaces w ON w.id = s.workspace_id
         WHERE s.token_hash = ?1 AND s.created > ?2",
        params![util::sha256_hex(token), now_ms() - ANSWER_MS],
        |r| {
            let settings: Value = serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or_default();
            Ok(Survey { id: r.get(0)?, rating: r.get(1)?, comment: r.get(2)?, business: r.get(3)?, lang: lang_of(&settings) })
        },
    )
    .optional()
    .ok()
    .flatten()
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            _ => o.push(ch),
        }
    }
    o
}

const STYLE: &str = "*{box-sizing:border-box}body{margin:0;font:16px/1.5 system-ui,-apple-system,'Segoe UI',Roboto,sans-serif;background:#f4f4f7;color:#1b1b1f;display:flex;min-height:100vh;align-items:center;justify-content:center;padding:16px}\
main{background:#fff;max-width:440px;width:100%;border-radius:16px;padding:28px 24px;box-shadow:0 8px 30px rgba(0,0,0,.08)}\
h1{font-size:20px;margin:0 0 6px}p{margin:0 0 18px;color:#55555f}\
.r{display:flex;gap:8px;margin:0 0 18px}.r button{flex:1;height:56px;border-radius:12px;border:1px solid #d6d6de;background:#fff;font-size:20px;font-weight:600;cursor:pointer;color:#1b1b1f}\
.r button:hover,.r button:focus{border-color:#5b5bd6;outline:none}.r button.on{background:#5b5bd6;border-color:#5b5bd6;color:#fff}\
.l{display:flex;justify-content:space-between;font-size:13px;color:#6b6b76;margin:-10px 0 18px}\
textarea{width:100%;min-height:96px;border:1px solid #d6d6de;border-radius:12px;padding:10px 12px;font:inherit;resize:vertical}\
label{display:block;font-size:14px;margin:0 0 6px;color:#55555f}.ok{font-size:44px;margin:0 0 8px}\
@media (prefers-color-scheme:dark){body{background:#0e1017;color:#ececf1}main{background:#171a24;box-shadow:none}p,label,.l{color:#a6a8b5}\
.r button{background:#171a24;border-color:#33374a;color:#ececf1}textarea{background:#11131b;border-color:#33374a;color:#ececf1}}";

fn page_html(lang: &str, title: &str, body: &str) -> Response {
    let html = format!(
        "<!DOCTYPE html><html lang=\"{lang}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <meta name=\"robots\" content=\"noindex,nofollow\"><title>{}</title><style>{STYLE}</style></head><body><main>{body}</main></body></html>",
        esc(title)
    );
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
            (header::CONTENT_SECURITY_POLICY, "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'"),
            (header::REFERRER_POLICY, "no-referrer"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::HeaderName::from_static("x-robots-tag"), "noindex, nofollow"),
        ],
        html,
    )
        .into_response()
}

fn browser_lang(headers: &HeaderMap) -> &'static str {
    let al = headers.get(header::ACCEPT_LANGUAGE).and_then(|v| v.to_str().ok()).unwrap_or("");
    if al.trim_start().to_ascii_lowercase().starts_with("tr") {
        "tr"
    } else {
        "en"
    }
}

fn gone(headers: &HeaderMap) -> Response {
    let lang = browser_lang(headers);
    let (t, p) = if lang == "tr" {
        ("Bağlantı geçersiz", "Bu anket bağlantısı geçersiz ya da süresi dolmuş.")
    } else {
        ("Link not valid", "This survey link is not valid or has expired.")
    };
    let mut r = page_html(lang, t, &format!("<h1>{t}</h1><p>{p}</p>"));
    *r.status_mut() = StatusCode::NOT_FOUND;
    r
}

fn form(s: &Survey, error: bool) -> Response {
    let tr = s.lang == "tr";
    let title = if tr { "Görüşmemizi puanlayın" } else { "Rate our conversation" };
    let sub = if tr { format!("{} ile görüşmenizi 1 ile 5 arasında puanlayın.", esc(&s.business)) } else { format!("How was your conversation with {}?", esc(&s.business)) };
    let mut buttons = String::new();
    for n in 1..=5 {
        let on = if s.rating == Some(n) { " class=\"on\"" } else { "" };
        buttons.push_str(&format!("<button type=\"submit\" name=\"rating\" value=\"{n}\"{on}>{n}</button>"));
    }
    let (low, high) = if tr { ("1 · Kötü", "5 · Çok iyi") } else { ("1 · Poor", "5 · Excellent") };
    let label = if tr { "Eklemek istediğiniz bir şey var mı? (isteğe bağlı)" } else { "Anything you would like to add? (optional)" };
    let warn = if error { if tr { "<p>Lütfen bir puan seçin.</p>" } else { "<p>Please choose a rating.</p>" } } else { "" };
    let body = format!(
        "<h1>{title}</h1><p>{sub}</p>{warn}<form method=\"post\"><label for=\"c\">{label}</label><textarea id=\"c\" name=\"comment\" maxlength=\"{MAX_COMMENT}\">{}</textarea>\
         <p></p><div class=\"r\">{buttons}</div><div class=\"l\"><span>{low}</span><span>{high}</span></div></form>",
        esc(&s.comment)
    );
    page_html(s.lang, title, &body)
}

/// `GET /support/csat/{token}`: the survey page. Opening it answers nothing.
pub async fn page(State(app): State<Arc<App>>, Path(token): Path<String>, headers: HeaderMap) -> Response {
    match survey_by(&app, &token) {
        Some(s) => form(&s, false),
        None => gone(&headers),
    }
}

/// `POST /support/csat/{token}` (form: rating, comment).
pub async fn submit(State(app): State<Arc<App>>, Path(token): Path<String>, headers: HeaderMap, body: axum::body::Bytes) -> Response {
    let Some(s) = survey_by(&app, &token) else { return gone(&headers) };
    let mut rating = None;
    let mut comment = String::new();
    for (k, v) in url::form_urlencoded::parse(&body) {
        match k.as_ref() {
            "rating" => rating = v.parse::<i64>().ok().filter(|r| (1..=5).contains(r)),
            "comment" => comment = v.chars().take(MAX_COMMENT * 2).collect(),
            _ => {}
        }
    }
    let Some(rating) = rating else { return form(&s, true) };
    let saved = {
        let c = app.db.lock().unwrap();
        match record(&c, s.id, rating, &comment, now_ms()) {
            Ok((ws, conv, sys)) => answered(&app, &c, ws, conv, sys).is_ok(),
            Err(_) => false,
        }
    };
    if !saved {
        return gone(&headers);
    }
    let tr = s.lang == "tr";
    let (t, p) = if tr { ("Teşekkürler!", "Puanınız kaydedildi. Fikrinizi değiştirirseniz bu sayfaya 7 gün içinde yeniden gelebilirsiniz.") } else { ("Thank you!", "Your rating was saved. You can come back to this page within 7 days to change it.") };
    page_html(s.lang, t, &format!("<div class=\"ok\" aria-hidden=\"true\">✓</div><h1>{t}</h1><p>{p}</p>"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_and_digits() {
        assert_eq!(clean(&json!({"enabled": true, "message": " Puanlar mısınız? "})).unwrap(), json!({"enabled": true, "message": "Puanlar mısınız?"}));
        assert!(clean(&json!({"enabled": "yes"})).is_err());
        assert!(clean(&json!({"other": 1})).is_err());
        assert!(clean(&json!({"message": "x".repeat(501)})).is_err());
        assert_eq!(digit(" 4 "), Some(4));
        for t in ["0", "6", "45", "4 yıldız", "", "٤"] {
            assert_eq!(digit(t), None, "{t}");
        }
    }

    #[test]
    fn escaping_and_tokens() {
        assert_eq!(esc("<script>\"'&"), "&lt;script&gt;&quot;&#39;&amp;");
        let t = new_token();
        assert!(token_ok(&t));
        assert!(!token_ok("../../etc/passwd"));
        assert!(!token_ok(&"a".repeat(44)));
        assert_eq!(clean_comment("iyi\u{0}\r\n  "), "iyi");
        assert_eq!(clean_comment(&"ç".repeat(2000)).chars().count(), MAX_COMMENT);
    }
}
