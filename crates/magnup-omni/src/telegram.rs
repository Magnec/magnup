//! The Telegram channel (docs/OMNICHANNEL.md §6.5): a bot made with BotFather. Customers
//! write to the bot in a private chat; their messages come by long polling (`getUpdates`,
//! so the server needs no public address for it), replies go with `sendMessage`.
//!
//! Only private chats with people: a group the bot was added to, or another bot, is not a
//! customer. The bot token is in every address; errors are reported without the address
//! ([`crate::clean_err`]).

use crate::{clean_err, Magnupd, Sent, Settings};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;
use tokio::task::JoinHandle;

/// Telegram's longest message; a longer reply goes in several.
pub const MAX_TEXT: usize = 4096;

pub struct Bot {
    http: reqwest::Client,
    api: String,
    token: String,
}

impl Bot {
    fn url(&self, method: &str) -> String {
        format!("{}/bot{}/{method}", self.api, self.token)
    }

    /// One Bot API call: its `result`, or Telegram's description (and `retry_after`).
    async fn call(&self, method: &str, body: Value) -> Result<Value, (u16, String, Option<u64>)> {
        let r = self.http.post(self.url(method)).json(&body).send().await.map_err(|e| (0, clean_err(e), None))?;
        let status = r.status().as_u16();
        let v: Value = r.json().await.map_err(|e| (status, clean_err(e), None))?;
        if v["ok"] == true {
            return Ok(v["result"].clone());
        }
        let desc: String = v["description"].as_str().unwrap_or("error").chars().filter(|c| !c.is_control()).take(200).collect();
        Err((status, desc, v["parameters"]["retry_after"].as_u64()))
    }

    /// Sends one reply (in parts when longer than Telegram allows).
    pub async fn send(&self, item: &Value) -> Sent {
        let Some(chat) = item["to"]["external_id"].as_str().filter(|c| !c.is_empty()) else {
            return Sent::Failed("no Telegram chat for this customer".into());
        };
        let text = item["text"].as_str().unwrap_or("");
        let mut first: Option<String> = None;
        for part in split(text, MAX_TEXT) {
            let mut tries = 0;
            loop {
                match self.call("sendMessage", json!({"chat_id": chat, "text": part})).await {
                    Ok(m) => {
                        if first.is_none() {
                            first = m["message_id"].as_i64().map(|id| format!("{chat}:{id}"));
                        }
                        break;
                    }
                    // Too fast: wait as told (at most a minute), twice at most.
                    Err((429, d, retry)) if tries < 2 => {
                        tries += 1;
                        tokio::time::sleep(Duration::from_secs(retry.unwrap_or(1).min(60))).await;
                        let _ = d;
                    }
                    Err((0, e, _)) => return Sent::Later(e),
                    Err((s, _, _)) if s >= 500 || s == 429 => return Sent::Later(format!("Telegram {s}")),
                    // Blocked by the user, chat not found, bad request: for good.
                    Err((_, d, _)) => return Sent::Failed(d),
                }
            }
        }
        Sent::Ok { external_id: first }
    }
}

/// Splits on character boundaries into parts of at most `max` characters.
pub fn split(text: &str, max: usize) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return vec![];
    }
    chars.chunks(max).map(|c| c.iter().collect()).collect()
}

/// What a customer's update becomes, or None when it is not a customer's message.
pub fn inbound_of(inbox: i64, u: &Value) -> Option<Value> {
    let m = &u["message"];
    if m.is_null() || m["chat"]["type"] != "private" || m["from"]["is_bot"] == true {
        return None;
    }
    let chat = m["chat"]["id"].as_i64()?;
    let id = m["message_id"].as_i64()?;
    let text = m["text"].as_str().or(m["caption"].as_str()).map(str::to_string).unwrap_or_else(|| {
        // Not supported yet: the agent at least sees what came.
        let kind = ["photo", "document", "voice", "audio", "video", "video_note", "sticker", "location", "contact"]
            .into_iter()
            .find(|k| !m[*k].is_null())
            .unwrap_or("message");
        format!("📎 [{kind}]")
    });
    let name = [m["from"]["first_name"].as_str(), m["from"]["last_name"].as_str()].into_iter().flatten().collect::<Vec<_>>().join(" ");
    Some(json!({
        "inbox": inbox, "sender": chat.to_string(), "name": name, "external_id": format!("{chat}:{id}"), "text": text,
    }))
}

/// Starts an inbox's bot: checks the token (`getMe`), reports the bot's name, then polls.
pub fn start(s: &Settings, api: Magnupd, inbox: &Value) -> Option<(Arc<Bot>, JoinHandle<()>)> {
    let id = inbox["id"].as_i64()?;
    let token = inbox["secrets"]["token"].as_str()?.to_string();
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(s.poll_wait + 15))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .ok()?;
    let bot = Arc::new(Bot { http, api: s.telegram_api.trim_end_matches('/').to_string(), token });
    let wait = s.poll_wait;
    let b = bot.clone();
    let task = tokio::spawn(async move { poll(id, b, api, wait).await });
    Some((bot, task))
}

async fn poll(inbox: i64, bot: Arc<Bot>, api: Magnupd, wait: u64) {
    let mut backoff = 1u64;
    // The token first: a wrong one is told to the admins and retried rarely.
    loop {
        match bot.call("getMe", json!({})).await {
            Ok(me) => {
                api.status(inbox, true, None, json!({"bot_username": me["username"].as_str().unwrap_or("")})).await;
                break;
            }
            Err((s, d, _)) => {
                api.status(inbox, false, Some(&d), json!({})).await;
                let pause = if s == 401 || s == 404 { 300 } else { backoff.min(60) };
                backoff = (backoff * 2).min(60);
                tokio::time::sleep(Duration::from_secs(pause)).await;
            }
        }
    }
    let mut offset: i64 = 0;
    backoff = 1;
    let mut ok = true;
    loop {
        let res = bot.call("getUpdates", json!({"offset": offset, "timeout": wait, "allowed_updates": ["message"]})).await;
        match res {
            Ok(updates) => {
                if !ok {
                    api.status(inbox, true, None, json!({})).await;
                    ok = true;
                }
                backoff = 1;
                for u in updates.as_array().cloned().unwrap_or_default() {
                    let Some(uid) = u["update_id"].as_i64() else { continue };
                    if let Some(msg) = inbound_of(inbox, &u) {
                        // Not handed over (magnupd down): stop here; Telegram gives it again.
                        if let Err(e) = api.inbound(msg).await {
                            tracing::warn!("kutu {inbox}: {e}");
                            tokio::time::sleep(Duration::from_secs(2)).await;
                            break;
                        }
                    }
                    offset = uid + 1;
                }
            }
            Err((s, d, _)) => {
                // 409: a webhook is set on this bot (another service uses it).
                api.status(inbox, false, Some(&d), json!({})).await;
                ok = false;
                let pause = if s == 401 || s == 404 { 300 } else { backoff };
                backoff = (backoff * 2).min(60);
                tokio::time::sleep(Duration::from_secs(pause)).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_private_messages_from_people() {
        let msg = |chat_type: &str, is_bot: bool| json!({"update_id": 1, "message": {"message_id": 7, "chat": {"id": 42, "type": chat_type}, "from": {"is_bot": is_bot, "first_name": "Ali", "last_name": "Kaya"}, "text": "selam"}});
        let m = inbound_of(3, &msg("private", false)).unwrap();
        assert_eq!(m["sender"], "42");
        assert_eq!(m["external_id"], "42:7");
        assert_eq!(m["name"], "Ali Kaya");
        assert!(inbound_of(3, &msg("group", false)).is_none());
        assert!(inbound_of(3, &msg("supergroup", false)).is_none());
        assert!(inbound_of(3, &msg("private", true)).is_none());
        assert!(inbound_of(3, &json!({"update_id": 2, "edited_message": {}})).is_none());
        let photo = json!({"update_id": 3, "message": {"message_id": 8, "chat": {"id": 42, "type": "private"}, "from": {"first_name": "Ali"}, "photo": [{}]}});
        assert_eq!(inbound_of(3, &photo).unwrap()["text"], "📎 [photo]");
        let cap = json!({"update_id": 4, "message": {"message_id": 9, "chat": {"id": 42, "type": "private"}, "from": {"first_name": "Ali"}, "photo": [{}], "caption": "fatura"}});
        assert_eq!(inbound_of(3, &cap).unwrap()["text"], "fatura");
    }

    #[test]
    fn long_replies_split_on_characters() {
        assert!(split("", 5).is_empty());
        assert_eq!(split("çğüşöı", 4), ["çğüş", "öı"]);
        assert_eq!(split(&"a".repeat(8193), MAX_TEXT).len(), 3);
    }
}
