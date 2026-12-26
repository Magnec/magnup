//! Meta's webhooks for the support centre's WhatsApp, Messenger and Instagram inboxes
//! (5.0, karar 0062, docs/OMNICHANNEL.md §6.3–6.4). Received here, on the public listener
//! (magnupd is reachable already; no extra proxy route); replies go out through magnup-omni.
//!
//! `GET/POST /support/hooks/meta/{key}`: `key` is the inbox's random `hook_key`.
//! * GET is Meta's subscription check: `hub.mode=subscribe`, `hub.verify_token` must be the
//!   inbox's `verify_token`; the answer is `hub.challenge`.
//! * POST must carry `X-Hub-Signature-256: sha256=<hex>`, the HMAC-SHA256 of the raw body
//!   under the inbox's app secret (compared in constant time); otherwise 401.
//! * Only events for the inbox's own phone number, Page or Instagram account are taken; the
//!   rest (an app can serve several) are ignored.

use crate::api::support::{self, Inbound};
use crate::App;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use hmac::{Hmac, Mac};
use rusqlite::OptionalExtension;
use serde_json::{json, Value};
use sha2::Sha256;
use std::collections::HashMap;
use std::sync::Arc;

pub const KINDS: &[&str] = &["whatsapp", "messenger", "instagram"];
pub const MAX_BODY: usize = 1024 * 1024;

struct Inbox {
    id: i64,
    kind: String,
    config: Value,
}

fn key_ok(k: &str) -> bool {
    k.len() == 24 && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn inbox_by_key(app: &App, key: &str) -> Option<Inbox> {
    if !key_ok(key) {
        return None;
    }
    let c = app.db.lock().unwrap();
    c.query_row(
        "SELECT id, kind, settings FROM sp_inboxes WHERE kind IN ('whatsapp', 'messenger', 'instagram') AND enabled = 1 AND json_extract(settings, '$.hook_key') = ?1",
        [key],
        |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)),
    )
    .optional()
    .ok()
    .flatten()
    .map(|(id, kind, cfg)| Inbox { id, kind, config: serde_json::from_str(&cfg).unwrap_or_default() })
}

pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// Whether `header` is `sha256=<hex>` of `body` under `secret`.
pub fn signature_ok(secret: &str, body: &[u8], header: Option<&str>) -> bool {
    let Some(hex) = header.and_then(|h| h.strip_prefix("sha256=")) else { return false };
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(secret.as_bytes()) else { return false };
    mac.update(body);
    let want: String = mac.finalize().into_bytes().iter().map(|b| format!("{b:02x}")).collect();
    ct_eq(want.as_bytes(), hex.to_ascii_lowercase().as_bytes())
}

pub async fn verify(State(app): State<Arc<App>>, Path(key): Path<String>, Query(q): Query<HashMap<String, String>>) -> Response {
    if !app.cfg.support.enabled {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(inbox) = inbox_by_key(&app, &key) else { return StatusCode::NOT_FOUND.into_response() };
    let want = inbox.config["verify_token"].as_str().unwrap_or("");
    let got = q.get("hub.verify_token").map(String::as_str).unwrap_or("");
    if q.get("hub.mode").map(String::as_str) != Some("subscribe") || want.is_empty() || !ct_eq(want.as_bytes(), got.as_bytes()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    // Only the challenge goes back, as plain text, cut short and without markup.
    let ch: String = q.get("hub.challenge").map(String::as_str).unwrap_or("").chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').take(200).collect();
    ([(axum::http::header::CONTENT_TYPE, "text/plain")], ch).into_response()
}

pub async fn receive(State(app): State<Arc<App>>, Path(key): Path<String>, headers: HeaderMap, body: Bytes) -> Response {
    if !app.cfg.support.enabled {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(inbox) = inbox_by_key(&app, &key) else { return StatusCode::NOT_FOUND.into_response() };
    if body.len() > MAX_BODY {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    }
    let secret = {
        let c = app.db.lock().unwrap();
        support::inbox_secrets(&app, &c, inbox.id).ok().flatten().and_then(|s| s["app_secret"].as_str().map(str::to_string))
    };
    let Some(secret) = secret.filter(|s| !s.is_empty()) else { return StatusCode::SERVICE_UNAVAILABLE.into_response() };
    let sig = headers.get("x-hub-signature-256").and_then(|v| v.to_str().ok());
    if !signature_ok(&secret, &body, sig) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Ok(v) = serde_json::from_slice::<Value>(&body) else { return StatusCode::BAD_REQUEST.into_response() };
    let (msgs, statuses) = parse(&inbox.kind, &inbox.config, &v);
    for m in msgs {
        let inbound = Inbound { inbox: inbox.id, sender: &m.sender, name: &m.name, email: "", phone: &m.phone, external_id: Some(&m.id), subject: "", text: &m.text, media: m.media, ..Default::default() };
        if let Err(e) = support::ingest(&app, &inbound) {
            tracing::warn!("meta webhook, kutu {}: {}", inbox.id, e.msg);
        }
    }
    for s in statuses {
        let id: Option<i64> = {
            let c = app.db.lock().unwrap();
            c.query_row("SELECT id FROM sp_messages WHERE inbox_id = ?1 AND external_id = ?2 AND kind = 'out'", rusqlite::params![inbox.id, s.id], |r| r.get(0)).optional().ok().flatten()
        };
        if let Some(id) = id {
            let _ = crate::omni::apply_delivery(&app, id, &s.status, None, s.error);
        }
    }
    // Meta retries anything but 200: a well-signed event is always acknowledged.
    StatusCode::OK.into_response()
}

#[derive(Debug, PartialEq)]
pub struct Msg {
    pub sender: String,
    pub name: String,
    pub phone: String,
    pub id: String,
    pub text: String,
    /// What it carries, for magnup-omni to fetch: `{media: id, name?}` (WhatsApp) or `{url}`.
    pub media: Vec<Value>,
}

#[derive(Debug, PartialEq)]
pub struct Status {
    pub id: String,
    pub status: String,
    pub error: Option<String>,
}

fn clean(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control() || *c == '\n').take(max).collect()
}

/// A message type without text: what the agent sees instead.
fn placeholder(kind: &str) -> String {
    format!("📎 [{}]", kind.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').take(20).collect::<String>())
}

/// The customers' messages and the replies' statuses in one webhook body, for this inbox only.
pub fn parse(kind: &str, cfg: &Value, v: &Value) -> (Vec<Msg>, Vec<Status>) {
    let mut msgs = Vec::new();
    let mut statuses = Vec::new();
    let entries = v["entry"].as_array().cloned().unwrap_or_default();
    match kind {
        "whatsapp" => {
            if v["object"] != "whatsapp_business_account" {
                return (msgs, statuses);
            }
            let ours = cfg["phone_number_id"].as_str().unwrap_or("");
            for e in &entries {
                for ch in e["changes"].as_array().cloned().unwrap_or_default() {
                    let val = &ch["value"];
                    if ch["field"] != "messages" || ours.is_empty() || val["metadata"]["phone_number_id"].as_str() != Some(ours) {
                        continue;
                    }
                    let names: HashMap<String, String> = val["contacts"]
                        .as_array()
                        .map(|l| l.iter().filter_map(|c| Some((c["wa_id"].as_str()?.to_string(), c["profile"]["name"].as_str().unwrap_or("").to_string()))).collect())
                        .unwrap_or_default();
                    for m in val["messages"].as_array().cloned().unwrap_or_default() {
                        let (Some(from), Some(id)) = (m["from"].as_str(), m["id"].as_str()) else { continue };
                        let t = m["type"].as_str().unwrap_or("");
                        let text = match t {
                            "text" => m["text"]["body"].as_str().unwrap_or("").to_string(),
                            "button" => m["button"]["text"].as_str().unwrap_or("").to_string(),
                            "interactive" => m["interactive"]["button_reply"]["title"].as_str().or(m["interactive"]["list_reply"]["title"].as_str()).unwrap_or("").to_string(),
                            _ => m[t]["caption"].as_str().map(str::to_string).unwrap_or_else(|| placeholder(t)),
                        };
                        let from = clean(from, 32);
                        msgs.push(Msg {
                            name: clean(names.get(&from).map(String::as_str).unwrap_or(""), 80),
                            phone: format!("+{}", from.chars().filter(char::is_ascii_digit).collect::<String>()),
                            sender: from,
                            id: clean(id, 200),
                            media: matches!(t, "image" | "video" | "audio" | "document" | "sticker" | "voice")
                                .then(|| m[t]["id"].as_str().filter(|i| i.len() <= 64 && i.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')))
                                .flatten()
                                .map(|i| json!({"media": i, "name": clean(m[t]["filename"].as_str().unwrap_or(""), 120), "kind": t}))
                                .into_iter()
                                .collect(),
                            text: if text.trim().is_empty() { placeholder(t) } else { text },
                        });
                    }
                    for s in val["statuses"].as_array().cloned().unwrap_or_default() {
                        let (Some(id), Some(st)) = (s["id"].as_str(), s["status"].as_str()) else { continue };
                        if !matches!(st, "sent" | "delivered" | "read" | "failed") {
                            continue;
                        }
                        let err = s["errors"][0]["code"].as_i64().map(|c| match c {
                            131047 => "window_closed".to_string(),
                            _ => clean(s["errors"][0]["title"].as_str().or(s["errors"][0]["message"].as_str()).unwrap_or("failed"), 200),
                        });
                        statuses.push(Status { id: clean(id, 200), status: st.into(), error: err });
                    }
                }
            }
        }
        "messenger" | "instagram" => {
            let (object, own_key) = if kind == "messenger" { ("page", "page_id") } else { ("instagram", "ig_id") };
            let ours = cfg[own_key].as_str().unwrap_or("");
            if v["object"] != object || ours.is_empty() {
                return (msgs, statuses);
            }
            for e in &entries {
                if e["id"].as_str() != Some(ours) {
                    continue;
                }
                for ev in e["messaging"].as_array().cloned().unwrap_or_default() {
                    let m = &ev["message"];
                    let Some(sender) = ev["sender"]["id"].as_str() else { continue };
                    // Our own messages come back as echoes; not a customer.
                    if m.is_null() || m["is_echo"] == true || sender == ours {
                        continue;
                    }
                    let Some(id) = m["mid"].as_str() else { continue };
                    let text = m["text"].as_str().map(str::to_string).unwrap_or_else(|| {
                        let t = m["attachments"][0]["type"].as_str().unwrap_or("message");
                        placeholder(t)
                    });
                    let tail: String = sender.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
                    msgs.push(Msg {
                        sender: clean(sender, 64),
                        name: format!("{} · {tail}", if kind == "messenger" { "Messenger" } else { "Instagram" }),
                        phone: String::new(),
                        id: clean(id, 200),
                        media: m["attachments"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter(|a| matches!(a["type"].as_str(), Some("image" | "video" | "audio" | "file")))
                            .filter_map(|a| Some(json!({"url": a["payload"]["url"].as_str().filter(|u| u.len() <= 2048)?, "kind": a["type"]})))
                            .take(10)
                            .collect(),
                        text,
                    });
                }
            }
        }
        _ => {}
    }
    (msgs, statuses)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signatures() {
        let body = br#"{"object":"page"}"#;
        let mut mac = Hmac::<Sha256>::new_from_slice(b"s3cret").unwrap();
        mac.update(body);
        let hex: String = mac.finalize().into_bytes().iter().map(|b| format!("{b:02x}")).collect();
        assert!(signature_ok("s3cret", body, Some(&format!("sha256={hex}"))));
        assert!(signature_ok("s3cret", body, Some(&format!("sha256={}", hex.to_uppercase()))));
        assert!(!signature_ok("other", body, Some(&format!("sha256={hex}"))));
        assert!(!signature_ok("s3cret", b"{}", Some(&format!("sha256={hex}"))));
        assert!(!signature_ok("s3cret", body, Some(&hex)));
        assert!(!signature_ok("s3cret", body, None));
    }

    #[test]
    fn whatsapp_only_our_number() {
        let cfg = json!({"phone_number_id": "111"});
        let body = |pid: &str| {
            json!({"object": "whatsapp_business_account", "entry": [{"changes": [{"field": "messages", "value": {
                "metadata": {"phone_number_id": pid},
                "contacts": [{"wa_id": "905551112233", "profile": {"name": "Ayşe"}}],
                "messages": [{"from": "905551112233", "id": "wamid.A", "type": "text", "text": {"body": "Merhaba"}},
                             {"from": "905551112233", "id": "wamid.B", "type": "image", "image": {"caption": "fatura"}},
                             {"from": "905551112233", "id": "wamid.C", "type": "sticker", "sticker": {}}],
                "statuses": [{"id": "wamid.OUT", "status": "read"}, {"id": "wamid.OUT2", "status": "failed", "errors": [{"code": 131047, "title": "Re-engagement message"}]}]
            }}]}]})
        };
        let (m, s) = parse("whatsapp", &cfg, &body("111"));
        assert_eq!(m.len(), 3);
        assert_eq!(m[0], Msg { sender: "905551112233".into(), name: "Ayşe".into(), phone: "+905551112233".into(), id: "wamid.A".into(), text: "Merhaba".into(), media: vec![] });
        assert_eq!(m[1].text, "fatura");
        assert_eq!(m[2].text, "📎 [sticker]");
        assert_eq!(s[0].status, "read");
        assert_eq!(s[1].error.as_deref(), Some("window_closed"));
        let (m, s) = parse("whatsapp", &cfg, &body("999"));
        assert!(m.is_empty() && s.is_empty(), "another number's events are ignored");
    }

    #[test]
    fn messenger_and_instagram_skip_echoes_and_other_accounts() {
        let cfg = json!({"page_id": "P1"});
        let body = json!({"object": "page", "entry": [
            {"id": "P1", "messaging": [
                {"sender": {"id": "PSID1234"}, "recipient": {"id": "P1"}, "message": {"mid": "m1", "text": "selam"}},
                {"sender": {"id": "P1"}, "recipient": {"id": "PSID1234"}, "message": {"mid": "m2", "text": "yanıt", "is_echo": true}},
                {"sender": {"id": "PSID1234"}, "recipient": {"id": "P1"}, "message": {"mid": "m3", "attachments": [{"type": "image"}]}},
                {"sender": {"id": "PSID1234"}, "read": {"watermark": 1}}
            ]},
            {"id": "P2", "messaging": [{"sender": {"id": "X"}, "message": {"mid": "m9", "text": "başka sayfa"}}]}
        ]});
        let (m, _) = parse("messenger", &cfg, &body);
        assert_eq!(m.len(), 2);
        assert_eq!(m[0].name, "Messenger · 1234");
        assert_eq!(m[1].text, "📎 [image]");
        // The wrong object for the kind: nothing.
        assert!(parse("instagram", &json!({"ig_id": "P1"}), &body).0.is_empty());
    }
}
