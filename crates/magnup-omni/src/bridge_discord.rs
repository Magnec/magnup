//! Discord (docs/KOPRULER.md): a bot of the person's own that mirrors channels. Discord allows
//! no bridge as a person, so there is none. What is said in a linked channel comes over the
//! Gateway; what is said here goes through a webhook of the channel, which can speak under the
//! speaker's own name and picture.

use crate::bridges::{cut, enc, read_json, Ctx, Did, End, Links};
use crate::clean_err;
use crate::ws::{self, Message, Ws};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Duration;
use tokio::sync::{mpsc, watch};

/// GUILDS, GUILD_MESSAGES, MESSAGE_CONTENT.
const INTENTS: u64 = 1 | 1 << 9 | 1 << 15;
const MAX_TEXT: usize = 2_000;
const HOOK_NAME: &str = "Magnup";

struct Refused {
    status: u16,
    text: String,
}

struct Discord {
    http: reqwest::Client,
    api: String,
    token: String,
    me: String,
    /// channel → its webhook of ours (id, token).
    hooks: HashMap<String, (String, String)>,
}

impl Discord {
    async fn call(&self, method: reqwest::Method, path: &str, body: Option<Value>, as_bot: bool) -> Result<Value, Refused> {
        let net = |e: String| Refused { status: 0, text: e };
        let mut tries = 0;
        loop {
            let mut r = self.http.request(method.clone(), format!("{}{path}", self.api)).header("User-Agent", concat!("DiscordBot (https://magnup.com, ", env!("CARGO_PKG_VERSION"), ")"));
            if as_bot {
                r = r.header("Authorization", format!("Bot {}", self.token));
            }
            if let Some(b) = &body {
                r = r.json(b);
            }
            let r = r.send().await.map_err(|e| net(clean_err(e)))?;
            let status = r.status();
            let v = read_json(r, 16 << 20).await.unwrap_or_default();
            if status.is_success() {
                return Ok(v);
            }
            if status.as_u16() == 429 && tries < 4 {
                tries += 1;
                tokio::time::sleep(Duration::from_secs_f64(v["retry_after"].as_f64().unwrap_or(1.0).clamp(0.1, 60.0))).await;
                continue;
            }
            let text: String = v["message"].as_str().unwrap_or("").chars().take(200).collect();
            return Err(Refused { status: status.as_u16(), text: if text.is_empty() { format!("Discord: {status}") } else { format!("Discord: {text}") } });
        }
    }

    async fn hook(&mut self, channel: &str) -> Result<(String, String), Refused> {
        if let Some(h) = self.hooks.get(channel) {
            return Ok(h.clone());
        }
        let path = format!("/channels/{}/webhooks", enc(channel));
        let of = |h: &Value| Some((h["id"].as_str()?.to_string(), h["token"].as_str()?.to_string()));
        let all = self.call(reqwest::Method::GET, &path, None, true).await?;
        let ours = all.as_array().into_iter().flatten().find(|h| h["user"]["id"] == self.me.as_str() && h["token"].is_string()).and_then(of);
        let h = match ours {
            Some(h) => h,
            None => of(&self.call(reqwest::Method::POST, &path, Some(json!({"name": HOOK_NAME})), true).await?).ok_or(Refused { status: 500, text: "Discord: no webhook".into() })?,
        };
        self.hooks.insert(channel.to_string(), h.clone());
        Ok(h)
    }

    /// Something said here, told there.
    async fn tell(&mut self, w: &Value) -> Did {
        let channel = w["external"].as_str().unwrap_or("").to_string();
        for again in [false, true] {
            match self.tell_once(&channel, w).await {
                Ok(d) => return d,
                // Its webhook was deleted there: a new one, once.
                Err(e) if e.status == 404 && !again && w["op"] == "new" => {
                    self.hooks.remove(&channel);
                }
                Err(e) if e.status == 403 => return Did::Failed("@webhooks".into()),
                Err(e) => return Did::Failed(e.text),
            }
        }
        Did::Failed("Discord: no webhook".into())
    }

    async fn tell_once(&mut self, channel: &str, w: &Value) -> Result<Did, Refused> {
        let (id, token) = self.hook(channel).await?;
        let base = format!("/webhooks/{}/{}", enc(&id), enc(&token));
        let there: Vec<&str> = w["message"].as_str().unwrap_or("").split(',').filter(|m| !m.is_empty()).collect();
        let text = w["text"].as_str().unwrap_or("");
        // Nobody there is called from here.
        let quiet = json!({"parse": []});
        match w["op"].as_str() {
            Some("delete") => {
                for m in there {
                    match self.call(reqwest::Method::DELETE, &format!("{base}/messages/{}", enc(m)), None, false).await {
                        Err(e) if e.status != 404 => return Err(e),
                        _ => {}
                    }
                }
                Ok(Did::Sent(None))
            }
            Some("edit") => {
                let Some(m) = there.first() else { return Ok(Did::Sent(None)) };
                // What went in parts stays that many: the first holds the new text.
                self.call(reqwest::Method::PATCH, &format!("{base}/messages/{}", enc(m)), Some(json!({"content": cut(text, MAX_TEXT), "allowed_mentions": quiet})), false).await?;
                for m in &there[1..] {
                    let _ = self.call(reqwest::Method::DELETE, &format!("{base}/messages/{}", enc(m)), None, false).await;
                }
                Ok(Did::Sent(None))
            }
            _ => {
                let mut ids = Vec::new();
                for part in crate::telegram::split(text, MAX_TEXT) {
                    let mut p = json!({"content": part, "username": hook_name(w["author"].as_str().unwrap_or("")), "allowed_mentions": quiet});
                    if w["avatar"].is_string() {
                        p["avatar_url"] = w["avatar"].clone();
                    }
                    match self.call(reqwest::Method::POST, &format!("{base}?wait=true"), Some(p), false).await {
                        Ok(v) => ids.extend(v["id"].as_str().map(str::to_string)),
                        Err(e) if ids.is_empty() => return Err(e),
                        Err(_) => break,
                    }
                }
                Ok(Did::Sent(Some(ids.join(","))))
            }
        }
    }
}

/// A name Discord takes for a webhook: 1–80 characters, without its own names.
fn hook_name(s: &str) -> String {
    let mut n: String = s.trim().chars().filter(|c| !c.is_control()).take(80).collect();
    for own in ["discord", "clyde"] {
        while let Some(i) = n.to_ascii_lowercase().find(own) {
            // One letter becomes a look-alike: still readable, no longer refused.
            let (a, b) = (own.len() - 1, own.len());
            let last = &n[i + a..i + b];
            let new = if last.eq_ignore_ascii_case("d") { "ԁ" } else { "е" };
            n.replace_range(i + a..i + b, new);
        }
    }
    if n.is_empty() || matches!(n.as_str(), "everyone" | "here") {
        n = format!("{n} ·").trim().to_string();
    }
    n
}

/// A server's channels and members' names, as far as they are known.
#[derive(Default)]
struct Seen {
    /// guild → (name, channel → name).
    guilds: HashMap<String, (String, HashMap<String, String>)>,
}

impl Seen {
    fn list(&self) -> Vec<Value> {
        let mut v: Vec<(&String, &String, &String)> = self.guilds.values().flat_map(|(g, c)| c.iter().map(move |(id, n)| (g, n, id))).collect();
        v.sort();
        v.into_iter().map(|(g, n, id)| json!({"id": id, "name": format!("#{n}"), "group": g})).collect()
    }

    fn channel(&mut self, guild: &str, c: &Value) {
        // Text and announcement channels.
        let (Some(id), true) = (c["id"].as_str(), matches!(c["type"].as_i64(), Some(0 | 5))) else { return };
        let g = self.guilds.entry(guild.to_string()).or_default();
        g.1.insert(id.to_string(), c["name"].as_str().unwrap_or(id).to_string());
    }

    /// `true` when what the bot sees has changed.
    fn event(&mut self, kind: &str, d: &Value) -> bool {
        let guild = d["guild_id"].as_str().unwrap_or("").to_string();
        match kind {
            "GUILD_CREATE" => {
                let id = d["id"].as_str().unwrap_or("").to_string();
                self.guilds.insert(id.clone(), (d["name"].as_str().unwrap_or("").to_string(), HashMap::new()));
                d["channels"].as_array().into_iter().flatten().for_each(|c| self.channel(&id, c));
            }
            "GUILD_UPDATE" => {
                if let Some(g) = self.guilds.get_mut(d["id"].as_str().unwrap_or("")) {
                    g.0 = d["name"].as_str().unwrap_or("").to_string();
                }
            }
            // `unavailable`: an outage there, not leaving.
            "GUILD_DELETE" if d["unavailable"] != true => {
                self.guilds.remove(d["id"].as_str().unwrap_or(""));
            }
            "CHANNEL_CREATE" | "CHANNEL_UPDATE" => self.channel(&guild, d),
            "CHANNEL_DELETE" => {
                if let Some(g) = self.guilds.get_mut(&guild) {
                    g.1.remove(d["id"].as_str().unwrap_or(""));
                }
            }
            _ => return false,
        }
        true
    }

    fn name_of(&self, channel: &str) -> Option<&str> {
        self.guilds.values().find_map(|g| g.1.get(channel)).map(String::as_str)
    }
}

/// `<@1>` → `@Ali`, `<#2>` → `#genel`, `<:gül:3>` → `:gül:`.
fn plain(text: &str, d: &Value, seen: &Seen) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let Some(j) = rest[i..].find('>') else {
            rest = &rest[i..];
            break;
        };
        let mark = &rest[i + 1..i + j];
        let id = |s: &str| (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.to_string());
        let new = if let Some(r) = mark.strip_prefix("@&").and_then(id) {
            let _ = r;
            Some("@role".to_string())
        } else if let Some(u) = mark.strip_prefix("@!").or(mark.strip_prefix('@')).and_then(id) {
            let who = d["mentions"].as_array().into_iter().flatten().find(|m| m["id"] == u.as_str()).map(|m| name_of(m, &m["member"]));
            Some(format!("@{}", who.unwrap_or(u)))
        } else if let Some(c) = mark.strip_prefix('#').and_then(id) {
            Some(format!("#{}", seen.name_of(&c).unwrap_or(&c)))
        } else {
            let e = mark.strip_prefix("a:").or(mark.strip_prefix(':'));
            e.and_then(|e| e.split_once(':')).filter(|(_, i)| id(i).is_some()).map(|(n, _)| format!(":{n}:"))
        };
        match new {
            Some(n) => {
                out.push_str(&n);
                rest = &rest[i + j + 1..];
            }
            None => {
                out.push('<');
                rest = &rest[i + 1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn name_of(user: &Value, member: &Value) -> String {
    [&member["nick"], &user["global_name"], &user["username"]].into_iter().filter_map(Value::as_str).find(|n| !n.is_empty()).unwrap_or("Discord").to_string()
}

fn text_of(d: &Value, seen: &Seen) -> String {
    let mut t = plain(d["content"].as_str().unwrap_or(""), d, seen);
    let mut add = |s: String| t.push_str(&format!("{}{s}", if t.is_empty() { "" } else { "\n" }));
    for a in d["attachments"].as_array().into_iter().flatten() {
        add(format!("📎 {} {}", a["filename"].as_str().unwrap_or("?"), a["url"].as_str().filter(|u| u.starts_with("https://")).unwrap_or("")).trim_end().to_string());
    }
    for s in d["sticker_items"].as_array().into_iter().flatten() {
        add(format!("[{}]", s["name"].as_str().unwrap_or("sticker")));
    }
    t
}

/// What an event in a linked channel becomes. None for what came from here.
fn heard(kind: &str, d: &Value, link: i64, me: &str, hooks: &HashMap<String, (String, String)>, seen: &Seen) -> Vec<Value> {
    let own = d["author"]["id"] == me || d["webhook_id"].as_str().is_some_and(|w| hooks.values().any(|(id, _)| id == w));
    match kind {
        // Somebody's words (0), or an answer to somebody's (19); not "Ali joined".
        "MESSAGE_CREATE" if !own && matches!(d["type"].as_i64(), Some(0 | 19)) => {
            let text = text_of(d, seen);
            let who = name_of(&d["author"], &d["member"]);
            if text.is_empty() {
                return vec![];
            }
            vec![json!({"link": link, "id": d["id"], "author": who, "text": text})]
        }
        // Without its text, only a preview was added to it.
        "MESSAGE_UPDATE" if !own && d["content"].is_string() && d["edited_timestamp"].is_string() => vec![json!({"link": link, "id": d["id"], "op": "edit", "text": text_of(d, seen)})],
        "MESSAGE_DELETE" => vec![json!({"link": link, "id": d["id"], "op": "delete"})],
        "MESSAGE_DELETE_BULK" => d["ids"].as_array().into_iter().flatten().map(|i| json!({"link": link, "id": i, "op": "delete"})).collect(),
        _ => vec![],
    }
}

async fn say(ws: &mut Ws, v: Value) -> Result<(), End> {
    ws.send(Message::Text(v.to_string().into())).await.map_err(|e| End::Later(format!("Discord: {e}")))
}

pub async fn run(ctx: &Ctx, secrets: &Value, links: &watch::Receiver<Links>, rx: &mut mpsc::Receiver<Value>) -> End {
    let token = secrets["token"].as_str().unwrap_or("").to_string();
    let http = match reqwest::Client::builder().timeout(Duration::from_secs(30)).redirect(reqwest::redirect::Policy::none()).build() {
        Ok(h) => h,
        Err(e) => return End::Later(clean_err(e)),
    };
    let mut d = Discord { http, api: ctx.s.discord_api.trim_end_matches('/').to_string(), token: token.clone(), me: String::new(), hooks: HashMap::new() };
    let refused = |e: Refused| if e.status == 401 { End::SignedOut("@bad_token".into()) } else { End::Later(e.text) };
    let me = match d.call(reqwest::Method::GET, "/users/@me", None, true).await {
        Ok(v) => v,
        Err(e) => return refused(e),
    };
    d.me = me["id"].as_str().unwrap_or("").to_string();
    let name = name_of(&me, &Value::Null);
    let mut gateway = match d.call(reqwest::Method::GET, "/gateway/bot", None, true).await {
        Ok(v) => v["url"].as_str().unwrap_or("").to_string(),
        Err(e) => return refused(e),
    };
    let home = gateway.clone();
    let mut seen = Seen::default();
    // (session, last number): what was missed is asked for after a break.
    let mut resume: Option<String> = None;
    let mut seq: Option<i64> = None;
    let mut told = false;
    let mut failing = false;
    // Where its owner puts it into a server: with what it needs and nothing else (see channels,
    // send, read history, manage webhooks).
    let invite = format!("https://discord.com/oauth2/authorize?client_id={}&scope=bot&permissions=536939520", enc(&d.me));
    let mut breaks = 0;
    // Our webhooks are known before anything of theirs is heard.
    let linked: Vec<String> = links.borrow().iter().map(|l| l.1.clone()).collect();
    for c in linked {
        let _ = d.hook(&c).await;
    }
    'connect: loop {
        breaks += 1;
        if breaks > 5 {
            return End::Later("Discord: the connection keeps breaking".into());
        }
        let mut ws = match ws::connect(&format!("{}/?v=10&encoding=json", gateway.trim_end_matches('/')), ctx.s.bridge_insecure).await {
            Ok(w) => w,
            Err(e) => return End::Later(e),
        };
        let mut beat = tokio::time::interval(Duration::from_secs(3_600));
        beat.tick().await;
        let mut answered = true;
        // Servers come one by one after a sign-in: told of together.
        let mut tell_at: Option<tokio::time::Instant> = None;
        loop {
            let m = tokio::select! {
                _ = beat.tick() => {
                    if !answered {
                        // A dead connection: a new one, going on where this was left.
                        continue 'connect;
                    }
                    answered = false;
                    if let Err(e) = say(&mut ws, json!({"op": 1, "d": seq})).await {
                        return e;
                    }
                    continue;
                }
                _ = tokio::time::sleep_until(tell_at.unwrap_or_else(tokio::time::Instant::now)), if tell_at.is_some() => {
                    tell_at = None;
                    told = true;
                    failing = false;
                    ctx.bot(json!({"state": "on", "name": name, "url": invite, "channels": seen.list()})).await;
                    continue;
                }
                w = rx.recv() => {
                    let Some(w) = w else { return End::Later("stopped".into()) };
                    let did = d.tell(&w).await;
                    ctx.told(&did, &mut failing).await;
                    ctx.link_done(w["out"].as_i64().unwrap_or(0), did).await;
                    continue;
                }
                m = ws.next() => m,
            };
            let text = match m {
                Some(Ok(Message::Text(t))) => t,
                Some(Ok(Message::Close(f))) => {
                    match f.map(|f| u16::from(f.code)).unwrap_or(1000) {
                        4004 => return End::SignedOut("@bad_token".into()),
                        4013 | 4014 => return End::SignedOut("@intent".into()),
                        4007 | 4009 => resume = None,
                        _ => {}
                    }
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    continue 'connect;
                }
                Some(Ok(_)) => continue,
                _ => {
                    tokio::time::sleep(Duration::from_secs(1)).await;
                    continue 'connect;
                }
            };
            let Ok(v) = serde_json::from_str::<Value>(&text) else { continue };
            match v["op"].as_i64() {
                Some(10) => {
                    let every = Duration::from_millis(v["d"]["heartbeat_interval"].as_u64().unwrap_or(41_250).max(100));
                    beat = tokio::time::interval_at(tokio::time::Instant::now() + every.mul_f64(0.5), every);
                    beat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                    let hello = match &resume {
                        Some(s) => json!({"op": 6, "d": {"token": token, "session_id": s, "seq": seq}}),
                        None => json!({"op": 2, "d": {"token": token, "intents": INTENTS, "properties": {"os": "linux", "browser": "magnup", "device": "magnup"}}}),
                    };
                    if let Err(e) = say(&mut ws, hello).await {
                        return e;
                    }
                }
                Some(11) => answered = true,
                Some(1) => {
                    if let Err(e) = say(&mut ws, json!({"op": 1, "d": seq})).await {
                        return e;
                    }
                }
                Some(7) => continue 'connect,
                Some(9) => {
                    if v["d"] != true {
                        (resume, seq, gateway) = (None, None, home.clone());
                    }
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    continue 'connect;
                }
                Some(0) => {
                    seq = v["s"].as_i64().or(seq);
                    let (kind, data) = (v["t"].as_str().unwrap_or(""), &v["d"]);
                    match kind {
                        "READY" => {
                            breaks = 0;
                            resume = data["session_id"].as_str().map(str::to_string);
                            if let Some(u) = data["resume_gateway_url"].as_str().filter(|_| !ctx.s.bridge_insecure) {
                                gateway = u.to_string();
                            }
                            seen = Seen::default();
                            tell_at = Some(tokio::time::Instant::now() + Duration::from_secs(1));
                        }
                        "RESUMED" => breaks = 0,
                        _ if seen.event(kind, data) => {
                            if told || tell_at.is_some() {
                                tell_at = Some(tokio::time::Instant::now() + Duration::from_secs(1));
                            }
                        }
                        _ => {
                            let link = links.borrow().iter().find(|(_, c)| data["channel_id"] == c.as_str()).map(|(l, _)| *l);
                            if let Some(link) = link {
                                for b in heard(kind, data, link, &d.me, &d.hooks, &seen) {
                                    ctx.link_said(b).await;
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_become_names() {
        let mut seen = Seen::default();
        seen.event("GUILD_CREATE", &json!({"id": "1", "name": "Oyun", "channels": [{"id": "10", "type": 0, "name": "genel"}, {"id": "11", "type": 2, "name": "ses"}]}));
        assert_eq!(seen.list(), [json!({"id": "10", "name": "#genel", "group": "Oyun"})]);
        let d = json!({"mentions": [{"id": "5", "username": "ali", "global_name": "Ali"}]});
        assert_eq!(plain("a < b <@5> <@!6> <#10> <a:gül:7> <:x:8> <https://x.com> <", &d, &seen), "a < b @Ali @6 #genel :gül: :x: <https://x.com> <");
    }

    #[test]
    fn names_discord_takes() {
        assert_eq!(hook_name("Ayşe"), "Ayşe");
        for n in ["Discord Yönetim", "clyde", "xDISCORDx", "", "everyone"] {
            let h = hook_name(n);
            let l = h.to_lowercase();
            assert!(!l.contains("discord") && !l.contains("clyde") && !h.is_empty() && h != "everyone", "{n} → {h}");
        }
        assert_eq!(hook_name(&"ş".repeat(200)).chars().count(), 80);
    }

    #[test]
    fn what_came_from_here_does_not_go_back() {
        let hooks = HashMap::from([("10".to_string(), ("77".to_string(), "t".to_string()))]);
        let seen = Seen::default();
        let m = |x: Value| {
            let mut d = json!({"id": "1", "type": 0, "content": "selam", "author": {"id": "5", "username": "ali"}});
            x.as_object().unwrap().iter().for_each(|(k, v)| d[k] = v.clone());
            heard("MESSAGE_CREATE", &d, 3, "99", &hooks, &seen)
        };
        assert_eq!(m(json!({})), [json!({"link": 3, "id": "1", "author": "ali", "text": "selam"})]);
        assert!(m(json!({"webhook_id": "77"})).is_empty());
        assert!(m(json!({"author": {"id": "99", "username": "bot"}})).is_empty());
        assert!(m(json!({"type": 7})).is_empty(), "somebody joined");
        assert_eq!(m(json!({"webhook_id": "78"})).len(), 1, "another webhook speaks for itself");
    }
}
