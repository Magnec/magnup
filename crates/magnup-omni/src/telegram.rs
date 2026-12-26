//! The Telegram channel (docs/OMNICHANNEL.md §6.5): a bot made with BotFather. Customers
//! write to the bot in a private chat; their messages come by long polling (`getUpdates`,
//! so the server needs no public address for it), replies go with `sendMessage`.
//!
//! Only private chats with people: a group the bot was added to, or another bot, is not a
//! customer. The bot token is in every address; errors are reported without the address
//! ([`crate::clean_err`]).

use crate::{clean_err, stopped, Attached, Magnupd, Sent, Settings};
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
        Self::answer(self.http.post(self.url(method)).json(&body).send().await.map_err(|e| (0, clean_err(e), None))?).await
    }

    async fn answer(r: reqwest::Response) -> Result<Value, (u16, String, Option<u64>)> {
        let status = r.status().as_u16();
        let v: Value = r.json().await.map_err(|e| (status, clean_err(e), None))?;
        if v["ok"] == true {
            return Ok(v["result"].clone());
        }
        let desc: String = v["description"].as_str().unwrap_or("error").chars().filter(|c| !c.is_control()).take(200).collect();
        Err((status, desc, v["parameters"]["retry_after"].as_u64()))
    }

    /// A photo or file to a chat. The form is built anew for each try.
    async fn send_file(&self, chat: &str, f: &Attached) -> Result<Value, (u16, String, Option<u64>)> {
        // Telegram shows pictures of up to 10 MB in the chat; the rest goes as files.
        let photo = matches!(f.mime.as_str(), "image/jpeg" | "image/png" | "image/webp") && f.bytes.len() <= 10 * 1024 * 1024;
        let (method, field) = if photo { ("sendPhoto", "photo") } else { ("sendDocument", "document") };
        let part = reqwest::multipart::Part::bytes(f.bytes.clone()).file_name(f.name.clone());
        let form = reqwest::multipart::Form::new().text("chat_id", chat.to_string()).part(field, part);
        let r = self.http.post(self.url(method)).multipart(form).timeout(Duration::from_secs(120)).send().await.map_err(|e| (0, clean_err(e), None))?;
        Self::answer(r).await
    }

    /// Fetches what a customer sent (Telegram gives bots files of up to 20 MB).
    async fn fetch(&self, file_id: &str) -> Result<Vec<u8>, bool> {
        let f = self.call("getFile", json!({"file_id": file_id})).await.map_err(|(s, _, _)| (400..429).contains(&s))?;
        let path = f["file_path"].as_str().filter(|p| !p.contains("..") && !p.contains(['?', '#'])).ok_or(true)?;
        Ok(crate::download(self.http.get(format!("{}/file/bot{}/{path}", self.api, self.token))).await?.1)
    }

    /// Sends one reply (in parts when longer than Telegram allows), then its files.
    pub async fn send(&self, item: &Value, files: Vec<Attached>) -> Sent {
        let Some(chat) = item["to"]["external_id"].as_str().filter(|c| !c.is_empty()) else {
            return Sent::Failed("no Telegram chat for this customer".into());
        };
        let text = item["text"].as_str().unwrap_or("");
        let mut first: Option<String> = None;
        let texts = split(text, MAX_TEXT);
        for n in 0..texts.len() + files.len() {
            let mut tries = 0;
            loop {
                let r = match texts.get(n) {
                    Some(part) => self.call("sendMessage", json!({"chat_id": chat, "text": part})).await,
                    None => self.send_file(chat, &files[n - texts.len()]).await,
                };
                match r {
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
                    Err((0, e, _)) => return stopped(&first, Sent::Later(e)),
                    Err((s, _, _)) if s >= 500 || s == 429 => return stopped(&first, Sent::Later(format!("Telegram {s}"))),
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
    let text = m["text"].as_str().or(m["caption"].as_str()).map(str::to_string).or_else(|| place_or_person(m)).unwrap_or_else(|| {
        // Stands until the file itself is here; stays when it cannot be fetched.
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

fn place_or_person(m: &Value) -> Option<String> {
    if let (Some(a), Some(b)) = (m["location"]["latitude"].as_f64(), m["location"]["longitude"].as_f64()) {
        return Some(format!("📍 {a}, {b}"));
    }
    let k = &m["contact"];
    let phone = k["phone_number"].as_str()?;
    let name = [k["first_name"].as_str(), k["last_name"].as_str()].into_iter().flatten().collect::<Vec<_>>().join(" ");
    Some(format!("👤 {name} {phone}"))
}

/// The file in a message: (Telegram's id, name, type).
pub fn file_of(u: &Value) -> Option<(String, String, String)> {
    let m = &u["message"];
    // Sizes of one photo, the largest last.
    if let Some(p) = m["photo"].as_array().and_then(|l| l.last()) {
        return Some((p["file_id"].as_str()?.to_string(), "photo.jpg".into(), "image/jpeg".into()));
    }
    for (k, mime) in [("document", ""), ("voice", "audio/ogg"), ("audio", "audio/mpeg"), ("video", "video/mp4"), ("video_note", "video/mp4"), ("sticker", "image/webp")] {
        let f = &m[k];
        if let Some(id) = f["file_id"].as_str() {
            let mime = f["mime_type"].as_str().unwrap_or(mime).to_string();
            let name = f["file_name"].as_str().filter(|n| !n.is_empty()).map(str::to_string).unwrap_or_else(|| crate::name_for(k, &mime));
            return Some((id.to_string(), name, mime));
        }
    }
    None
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
                    if let Some(mut msg) = inbound_of(inbox, &u) {
                        if let Some((fid, name, mime)) = file_of(&u) {
                            if let Ok(bytes) = bot.fetch(&fid).await {
                                if let Ok(Some(f)) = api.put_file(inbox, &name, &mime, bytes, None).await {
                                    msg["files"] = json!([f]);
                                    if u["message"]["caption"].is_null() {
                                        msg["text"] = json!("");
                                    }
                                }
                            }
                        }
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
        let doc = json!({"message": {"document": {"file_id": "F1", "file_name": "fatura.pdf", "mime_type": "application/pdf"}}});
        assert_eq!(file_of(&doc).unwrap(), ("F1".into(), "fatura.pdf".into(), "application/pdf".into()));
        assert_eq!(file_of(&json!({"message": {"photo": [{"file_id": "s"}, {"file_id": "L"}]}})).unwrap().0, "L");
        assert!(file_of(&json!({"message": {"text": "x"}})).is_none());
        let loc = json!({"message": {"message_id": 8, "chat": {"id": 42, "type": "private"}, "from": {"first_name": "Ali"}, "location": {"latitude": 41.01, "longitude": 28.97}}});
        assert_eq!(inbound_of(3, &loc).unwrap()["text"], "📍 41.01, 28.97");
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
