//! Sending through Meta: WhatsApp Business (Cloud API), Messenger and Instagram
//! (docs/OMNICHANNEL.md §6.3–6.4). Customers' messages come to magnupd as webhooks
//! (magnupd/src/meta_hooks.rs); this side only sends and checks the token.
//!
//! * WhatsApp: `POST {graph}/{v}/{phone_number_id}/messages` (4096 characters a message).
//! * Messenger: `POST {graph}/{v}/me/messages` with the Page token (2000 characters).
//! * Instagram (Instagram Login, no Page needed): `POST {instagram}/{v}/{ig_id}/messages`
//!   (1000 bytes).
//!
//! Tokens go in the `Authorization` header, never in the address. Outside WhatsApp's 24-hour
//! window a free-text reply is refused (`window_closed`: the app says so in the agent's
//! language).

use crate::{clean_err, Magnupd, Sent, Settings};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;
use tokio::task::JoinHandle;

pub struct Meta {
    http: reqwest::Client,
    kind: String,
    token: String,
    /// The phone number's, Page's or Instagram account's id.
    own: String,
    /// WhatsApp: the business account's id, to read its approved templates.
    waba: Option<String>,
    recheck: Duration,
    graph: String,
    instagram: String,
    version: String,
}

/// Splits into parts of at most `max_chars` characters and `max_bytes` bytes.
pub fn split(text: &str, max_chars: usize, max_bytes: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut n = 0;
    for c in text.chars() {
        if n + 1 > max_chars || cur.len() + c.len_utf8() > max_bytes {
            out.push(std::mem::take(&mut cur));
            n = 0;
        }
        cur.push(c);
        n += 1;
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

impl Meta {
    /// WhatsApp's approved templates, `{name, language, body}` (None: no business account id,
    /// or Meta did not answer).
    async fn approved_templates(&self) -> Option<Value> {
        let waba = self.waba.as_ref().filter(|_| self.kind == "whatsapp")?;
        let url = format!("{}/{}/{}/message_templates?fields=name,language,status,components&limit=200", self.graph, self.version, waba);
        let r = self.http.get(url).bearer_auth(&self.token).send().await.ok()?;
        if !r.status().is_success() {
            return None;
        }
        let v: Value = r.json().await.ok()?;
        let list: Vec<Value> = v["data"]
            .as_array()?
            .iter()
            .filter(|t| t["status"] == "APPROVED")
            .map(|t| {
                let body = t["components"].as_array().and_then(|c| c.iter().find(|c| c["type"] == "BODY")).and_then(|c| c["text"].as_str()).unwrap_or("");
                json!({"name": t["name"], "language": t["language"], "body": body})
            })
            .collect();
        Some(Value::Array(list))
    }

    fn send_url(&self) -> String {
        match self.kind.as_str() {
            "whatsapp" => format!("{}/{}/{}/messages", self.graph, self.version, self.own),
            "messenger" => format!("{}/{}/me/messages", self.graph, self.version),
            _ => format!("{}/{}/{}/messages", self.instagram, self.version, self.own),
        }
    }

    fn check_url(&self) -> String {
        match self.kind.as_str() {
            "whatsapp" => format!("{}/{}/{}?fields=display_phone_number", self.graph, self.version, self.own),
            "messenger" => format!("{}/{}/me?fields=name", self.graph, self.version),
            _ => format!("{}/{}/me?fields=username", self.instagram, self.version),
        }
    }

    fn body(&self, to: &str, text: &str) -> Value {
        match self.kind.as_str() {
            "whatsapp" => json!({"messaging_product": "whatsapp", "recipient_type": "individual", "to": to, "type": "text", "text": {"body": text}}),
            "messenger" => json!({"recipient": {"id": to}, "messaging_type": "RESPONSE", "message": {"text": text}}),
            _ => json!({"recipient": {"id": to}, "message": {"text": text}}),
        }
    }

    fn parts(&self, text: &str) -> Vec<String> {
        match self.kind.as_str() {
            "whatsapp" => split(text, 4096, usize::MAX),
            "messenger" => split(text, 2000, usize::MAX),
            _ => split(text, usize::MAX, 1000),
        }
    }

    /// A WhatsApp template message (Meta's form): the body's parameters in order.
    pub fn template_body(to: &str, t: &Value) -> Value {
        let params: Vec<Value> = t["params"].as_array().map(|a| a.iter().map(|p| json!({"type": "text", "text": p.as_str().unwrap_or("")})).collect()).unwrap_or_default();
        let mut template = json!({"name": t["name"], "language": {"code": t["language"]}});
        if !params.is_empty() {
            template["components"] = json!([{"type": "body", "parameters": params}]);
        }
        json!({"messaging_product": "whatsapp", "recipient_type": "individual", "to": to, "type": "template", "template": template})
    }

    pub async fn send(&self, item: &Value) -> Sent {
        let Some(to) = item["to"]["external_id"].as_str().filter(|t| !t.is_empty()) else {
            return Sent::Failed("no recipient on this channel".into());
        };
        let mut first: Option<String> = None;
        // A template goes as one message; free text in parts.
        let bodies: Vec<Value> = match &item["template"] {
            t if t.is_object() && self.kind == "whatsapp" => vec![Self::template_body(to, t)],
            _ => self.parts(item["text"].as_str().unwrap_or("")).iter().map(|p| self.body(to, p)).collect(),
        };
        for body in bodies {
            let r = match self.http.post(self.send_url()).bearer_auth(&self.token).json(&body).send().await {
                Ok(r) => r,
                Err(e) => return Sent::Later(clean_err(e)),
            };
            let status = r.status().as_u16();
            let v: Value = r.json().await.unwrap_or_default();
            if (200..300).contains(&status) {
                if first.is_none() {
                    let id = if self.kind == "whatsapp" { v["messages"][0]["id"].as_str() } else { v["message_id"].as_str() };
                    first = id.map(str::to_string);
                }
                continue;
            }
            let code = v["error"]["code"].as_i64().unwrap_or(0);
            let msg: String = v["error"]["message"].as_str().unwrap_or("error").chars().filter(|c| !c.is_control()).take(200).collect();
            return match code {
                // WhatsApp: more than 24 hours since the customer last wrote.
                131047 => Sent::Failed("window_closed".into()),
                // Rate limits and temporary trouble: later.
                4 | 17 | 32 | 613 | 80007 | 130429 | 131048 | 131056 => Sent::Later(msg),
                _ if status >= 500 => Sent::Later(format!("Meta {status}")),
                _ => Sent::Failed(msg),
            };
        }
        Sent::Ok { external_id: first }
    }
}

/// Starts an inbox's sender and checks its token (now and every 30 minutes).
pub fn start(s: &Settings, api: Magnupd, inbox: &Value) -> Option<(Arc<Meta>, JoinHandle<()>)> {
    let id = inbox["id"].as_i64()?;
    let kind = inbox["kind"].as_str()?.to_string();
    let (own_key, token_key) = match kind.as_str() {
        "whatsapp" => ("phone_number_id", "access_token"),
        "messenger" => ("page_id", "page_token"),
        "instagram" => ("ig_id", "access_token"),
        _ => return None,
    };
    let own = inbox["config"][own_key].as_str()?.to_string();
    let waba = inbox["config"]["waba_id"].as_str().filter(|w| !w.is_empty()).map(str::to_string);
    let token = inbox["secrets"][token_key].as_str()?.to_string();
    let http = reqwest::Client::builder().timeout(Duration::from_secs(20)).redirect(reqwest::redirect::Policy::none()).build().ok()?;
    let meta = Arc::new(Meta {
        http,
        kind,
        token,
        own,
        waba,
        graph: s.graph_api.trim_end_matches('/').to_string(),
        instagram: s.instagram_api.trim_end_matches('/').to_string(),
        version: s.graph_version.clone(),
        recheck: s.meta_recheck,
    });
    let m = meta.clone();
    let task = tokio::spawn(async move {
        loop {
            let res = m.http.get(m.check_url()).bearer_auth(&m.token).send().await;
            match res {
                Ok(r) if r.status().is_success() => {
                    let v: Value = r.json().await.unwrap_or_default();
                    let name = v["display_phone_number"].as_str().or(v["name"].as_str()).or(v["username"].as_str()).unwrap_or("");
                    api.status(id, true, None, json!({"bot_username": name})).await;
                }
                Ok(r) => {
                    let v: Value = r.json().await.unwrap_or_default();
                    let msg: String = v["error"]["message"].as_str().unwrap_or("error").chars().filter(|c| !c.is_control()).take(200).collect();
                    api.status(id, false, Some(&msg), json!({})).await;
                }
                Err(e) => api.status(id, false, Some(&clean_err(e)), json!({})).await,
            }
            if let Some(list) = m.approved_templates().await {
                if let Err(e) = api.templates(id, list).await {
                    tracing::debug!("kutu {id}: {e}");
                }
            }
            tokio::time::sleep(m.recheck).await;
        }
    });
    Some((meta, task))
}

#[cfg(test)]
mod tests {
    use super::split;

    #[test]
    fn splits_by_characters_and_bytes() {
        assert_eq!(split("abcdef", 4, usize::MAX), ["abcd", "ef"]);
        // 'ş' is 2 bytes: 1000 bytes hold 500 of them.
        let parts = split(&"ş".repeat(1001), usize::MAX, 1000);
        assert_eq!(parts.len(), 3);
        assert!(parts.iter().all(|p| p.len() <= 1000));
        assert_eq!(parts.concat(), "ş".repeat(1001));
        assert!(split("", 10, 10).is_empty());
    }
}
