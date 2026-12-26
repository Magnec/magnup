//! Slack (docs/KOPRULER.md) through the person's own Slack app in Socket Mode, so the server
//! needs no public address for it: as themselves (`xoxp-` + `xapp-`), or as a bot that mirrors
//! channels (`xoxb-` + `xapp-`).

use crate::bridges::{now_ms, read_json, Cmd, Ctx, Did, End, Links, Start};
use crate::clean_err;
use crate::ws::{self, Message, Ws};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Duration;
use tokio::sync::{mpsc, watch};
use tokio::time::Instant;

/// Rooms whose latest messages are brought when an account is connected.
const HISTORY_ROOMS: usize = 40;

struct Refused {
    error: String,
    /// The network, not Slack's answer.
    net: bool,
}

struct Slack {
    http: reqwest::Client,
    api: String,
    token: String,
    app_token: String,
    /// id → name.
    users: HashMap<String, String>,
    channels: HashMap<String, String>,
}

impl Slack {
    fn new(ctx: &Ctx, secrets: &Value) -> Result<Slack, String> {
        let t = |k: &str| secrets[k].as_str().unwrap_or("").to_string();
        let http = reqwest::Client::builder().timeout(Duration::from_secs(30)).redirect(reqwest::redirect::Policy::none()).build().map_err(clean_err)?;
        Ok(Slack { http, api: ctx.s.slack_api.trim_end_matches('/').to_string(), token: t("token"), app_token: t("app_token"), users: HashMap::new(), channels: HashMap::new() })
    }

    /// One call, waiting as told when there were too many. With the scopes of the token.
    async fn call_as(&self, token: &str, method: &str, args: Value) -> Result<(Value, String), Refused> {
        let net = |e: String| Refused { error: e, net: true };
        let mut tries = 0;
        loop {
            // A form: every method takes one, not every method takes JSON.
            let form: Vec<(String, String)> =
                args.as_object().into_iter().flatten().filter(|(_, v)| !v.is_null()).map(|(k, v)| (k.clone(), v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()))).collect();
            let r = self.http.post(format!("{}/{method}", self.api)).bearer_auth(token).form(&form).send().await.map_err(|e| net(clean_err(e)))?;
            if r.status().as_u16() == 429 && tries < 3 {
                tries += 1;
                let wait = r.headers().get("retry-after").and_then(|h| h.to_str().ok()?.parse::<u64>().ok()).unwrap_or(5);
                tokio::time::sleep(Duration::from_secs(wait.min(60))).await;
                continue;
            }
            let scopes = r.headers().get("x-oauth-scopes").and_then(|h| h.to_str().ok()).unwrap_or("").to_string();
            let status = r.status();
            let v = read_json(r, 16 << 20).await.map_err(|e| net(format!("Slack {status}: {e}")))?;
            if v["ok"] == true {
                return Ok((v, scopes));
            }
            let mut e: String = v["error"].as_str().unwrap_or("error").chars().take(100).collect();
            if let Some(n) = v["needed"].as_str() {
                e = format!("{e}: {}", n.chars().take(200).collect::<String>());
            }
            return Err(Refused { error: format!("Slack: {e}"), net: false });
        }
    }

    async fn call(&self, method: &str, args: Value) -> Result<Value, Refused> {
        self.call_as(&self.token, method, args).await.map(|(v, _)| v)
    }

    async fn socket(&self, insecure: bool) -> Result<Ws, End> {
        let v = self.call_as(&self.app_token, "apps.connections.open", json!({})).await.map_err(end_of)?.0;
        ws::connect(v["url"].as_str().unwrap_or(""), insecure).await.map_err(End::Later)
    }

    async fn user(&mut self, id: &str) -> String {
        if let Some(n) = self.users.get(id) {
            return n.clone();
        }
        let name = match self.call("users.info", json!({"user": id})).await {
            Ok(v) => {
                let u = &v["user"];
                [&u["profile"]["display_name"], &u["real_name"], &u["name"]].into_iter().filter_map(|n| n.as_str().map(str::trim)).find(|n| !n.is_empty()).unwrap_or(id).to_string()
            }
            Err(_) => id.to_string(),
        };
        self.users.insert(id.to_string(), name.clone());
        name
    }

    /// Slack's own marks to what is read: `<@U1>` → `@Ali`, `<https://x|y>` → `y (https://x)`.
    async fn plain(&mut self, text: &str) -> String {
        let mut out = String::new();
        let mut rest = text;
        while let Some(i) = rest.find('<') {
            out.push_str(&rest[..i]);
            let Some(j) = rest[i..].find('>') else {
                rest = &rest[i..];
                break;
            };
            let mark = &rest[i + 1..i + j];
            rest = &rest[i + j + 1..];
            let (what, label) = mark.split_once('|').map(|(a, b)| (a, Some(b))).unwrap_or((mark, None));
            if let Some(u) = what.strip_prefix('@') {
                out.push('@');
                let n = self.user(u).await;
                out.push_str(&n);
            } else if let Some(c) = what.strip_prefix('#') {
                out.push('#');
                out.push_str(label.filter(|l| !l.is_empty()).or(self.channels.get(c).map(String::as_str)).unwrap_or(c));
            } else if let Some(c) = what.strip_prefix('!') {
                out.push_str(&label.map(str::to_string).unwrap_or_else(|| format!("@{}", c.split('^').next().unwrap_or(c))));
            } else {
                match label.filter(|l| *l != what && !what.ends_with(&format!("//{l}")) && what.strip_prefix("mailto:") != Some(l)) {
                    Some(l) => out.push_str(&format!("{l} ({what})")),
                    None => out.push_str(what.strip_prefix("mailto:").unwrap_or(what)),
                }
            }
        }
        out.push_str(rest);
        out.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
    }

    /// A message's text with its files' names.
    async fn text(&mut self, m: &Value) -> String {
        let mut t = self.plain(m["text"].as_str().unwrap_or("")).await;
        if t.is_empty() {
            t = m["attachments"].as_array().into_iter().flatten().filter_map(|a| a["fallback"].as_str()).collect::<Vec<_>>().join("\n");
        }
        for f in m["files"].as_array().into_iter().flatten() {
            t.push_str(&format!("{}📎 {}", if t.is_empty() { "" } else { "\n" }, f["name"].as_str().or(f["title"].as_str()).unwrap_or("?")));
        }
        t
    }

    async fn author(&mut self, m: &Value) -> String {
        if let Some(u) = m["user"].as_str() {
            return self.user(u).await;
        }
        m["username"].as_str().or(m["bot_profile"]["name"].as_str()).unwrap_or("Slack").to_string()
    }
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn end_of(e: Refused) -> End {
    if e.net {
        return End::Later(e.error);
    }
    let dead = ["invalid_auth", "not_authed", "account_inactive", "token_revoked", "token_expired", "missing_scope", "not_allowed_token_type", "no_permission"];
    if dead.iter().any(|d| e.error.contains(d)) {
        return End::SignedOut(e.error);
    }
    End::Later(e.error)
}

/// `1700000000.000200` → milliseconds.
fn at(ts: &str) -> i64 {
    ts.parse::<f64>().map(|t| (t * 1000.0) as i64).unwrap_or(0)
}

/// Events that are somebody saying something.
fn said(e: &Value) -> bool {
    matches!(e["subtype"].as_str(), None | Some("bot_message" | "file_share" | "me_message" | "thread_broadcast"))
}

/// Reads the socket until it has an event: `Ok(None)` when it wants to be opened again.
async fn event(ws: &mut Ws, alive: &mut Instant) -> Result<Option<Value>, End> {
    loop {
        let m = match tokio::time::timeout_at(*alive + Duration::from_secs(90), ws.next()).await {
            Err(_) => return Err(End::Later("Slack: silent".into())),
            Ok(None) => return Ok(None),
            Ok(Some(Err(e))) => return Err(End::Later(format!("Slack: {e}"))),
            Ok(Some(Ok(m))) => m,
        };
        *alive = Instant::now();
        let t = match m {
            Message::Text(t) => t,
            Message::Ping(p) => {
                let _ = ws.send(Message::Pong(p)).await;
                continue;
            }
            Message::Close(_) => return Ok(None),
            _ => continue,
        };
        let Ok(v) = serde_json::from_str::<Value>(&t) else { continue };
        match v["type"].as_str() {
            Some("disconnect") => return Ok(None),
            Some("events_api") => return Ok(Some(v)),
            // Something else this app was set up for: taken note of, not used.
            Some("hello") => {}
            _ => ack(ws, &v).await,
        }
    }
}

async fn ack(ws: &mut Ws, v: &Value) {
    if let Some(id) = v["envelope_id"].as_str() {
        let _ = ws.send(Message::Text(json!({"envelope_id": id}).to_string().into())).await;
    }
}

// ------------------------------------------------------------------ a person

pub async fn run(ctx: &Ctx, start: &mut Start, rx: &mut mpsc::Receiver<Cmd>) -> End {
    let (secrets, new) = match start {
        Start::Login(l) => (l.clone(), true),
        Start::Session(s) => (s.clone(), false),
    };
    let mut sl = match Slack::new(ctx, &secrets) {
        Ok(s) => s,
        Err(e) => return End::Later(e),
    };
    let login = |e: End| match e {
        End::SignedOut(e) | End::Later(e) if new => End::Login(e),
        e => e,
    };
    let me = match sl.call("auth.test", json!({})).await {
        Ok(v) => v,
        Err(e) => return login(end_of(e)),
    };
    let my_id = me["user_id"].as_str().unwrap_or("").to_string();
    let mut ws = match sl.socket(ctx.s.bridge_insecure).await {
        Ok(w) => w,
        Err(e) => return login(e),
    };
    if new {
        let _ = ctx.session(&secrets).await;
        *start = Start::Session(secrets);
    }
    let rooms = match conversations(&mut sl, "public_channel,private_channel,mpim,im").await {
        Ok(r) => r,
        Err(e) => return end_of(e),
    };
    if let Err(e) = ctx.rooms(rooms.iter().map(|(id, name, kind)| json!({"id": id, "name": name, "kind": kind})).collect()).await {
        return End::Later(e);
    }
    ctx.state("on", Some(&format!("{} · {}", sl.user(&my_id).await, me["team"].as_str().unwrap_or("Slack"))), None, None).await;
    // People first; the rest as far as it goes.
    let mut history: Vec<String> = rooms.iter().filter(|r| r.2 == "dm").chain(rooms.iter().filter(|r| r.2 != "dm")).take(if new { HISTORY_ROOMS } else { 0 }).map(|r| r.0.clone()).collect();
    history.reverse();
    let oldest = (now_ms() / 1000 - ctx.history_days * 86_400).to_string();
    let mut alive = Instant::now();
    loop {
        tokio::select! {
            biased;
            c = rx.recv() => match c {
                Some(Cmd::Send { message, room, text }) => {
                    let did = match sl.call("chat.postMessage", json!({"channel": room, "text": escape(&text)})).await {
                        Ok(v) => Did::Sent(v["ts"].as_str().map(str::to_string)),
                        Err(e) => Did::Failed(e.error),
                    };
                    ctx.done(message, did).await;
                }
                Some(Cmd::Read { room, message: Some(ts) }) => {
                    let _ = sl.call("conversations.mark", json!({"channel": room, "ts": ts})).await;
                }
                Some(_) => {}
                None => return End::Later("stopped".into()),
            },
            e = event(&mut ws, &mut alive) => match e {
                Err(e) => return e,
                Ok(None) => {
                    ws = match sl.socket(ctx.s.bridge_insecure).await {
                        Ok(w) => w,
                        Err(e) => return e,
                    };
                    alive = Instant::now();
                }
                Ok(Some(v)) => {
                    let e = v["payload"]["event"].clone();
                    if let Some(m) = message(&mut sl, &my_id, &e).await {
                        if let Err(e) = ctx.messages(vec![m]).await {
                            // Not taken note of: Slack tells it again.
                            return End::Later(e);
                        }
                    }
                    ack(&mut ws, &v).await;
                }
            },
            _ = std::future::ready(()), if !history.is_empty() => {
                let room = history.pop().expect("not empty");
                if let Ok(v) = sl.call("conversations.history", json!({"channel": room, "limit": 30, "oldest": oldest})).await {
                    let mut say = Vec::new();
                    for m in v["messages"].as_array().into_iter().flatten().rev().filter(|m| said(m)) {
                        let mut m = m.clone();
                        m["channel"] = json!(room);
                        if let Some(mut x) = message(&mut sl, &my_id, &json!({"type": "message", "channel": room, "user": m["user"], "username": m["username"], "bot_profile": m["bot_profile"], "text": m["text"], "files": m["files"], "attachments": m["attachments"], "ts": m["ts"]})).await {
                            x["old"] = json!(true);
                            say.push(x);
                        }
                    }
                    let _ = ctx.messages(say).await;
                }
            }
        }
    }
}

/// Where this token's owner is: (id, name, dm | group).
async fn conversations(sl: &mut Slack, types: &str) -> Result<Vec<(String, String, &'static str)>, Refused> {
    let mut out = Vec::new();
    let mut cursor = String::new();
    // A thousand at most.
    for _ in 0..5 {
        let v = sl.call("users.conversations", json!({"types": types, "exclude_archived": true, "limit": 200, "cursor": cursor})).await?;
        for c in v["channels"].as_array().into_iter().flatten() {
            let Some(id) = c["id"].as_str() else { continue };
            let (name, kind) = if c["is_im"] == true {
                (sl.user(c["user"].as_str().unwrap_or("")).await, "dm")
            } else if c["is_mpim"] == true {
                (c["name"].as_str().unwrap_or("").trim_start_matches("mpdm-").trim_end_matches("-1").replace("--", ", "), "group")
            } else {
                (format!("#{}", c["name"].as_str().unwrap_or(id)), "group")
            };
            sl.channels.insert(id.to_string(), name.trim_start_matches('#').to_string());
            out.push((id.to_string(), name, kind));
        }
        cursor = v["response_metadata"]["next_cursor"].as_str().unwrap_or("").to_string();
        if cursor.is_empty() {
            break;
        }
    }
    Ok(out)
}

/// What an event becomes for magnupd.
async fn message(sl: &mut Slack, me: &str, e: &Value) -> Option<Value> {
    if e["type"] != "message" {
        return None;
    }
    let room = e["channel"].as_str()?.to_string();
    match e["subtype"].as_str() {
        Some("message_deleted") => return Some(json!({"room": room, "id": e["deleted_ts"].as_str()?, "op": "delete"})),
        Some("message_changed") => {
            let m = &e["message"];
            let text = sl.text(m).await;
            // A preview was added to it: not an edit.
            if text == sl.text(&e["previous_message"]).await {
                return None;
            }
            return Some(json!({"room": room, "id": m["ts"].as_str()?, "op": "edit", "text": text}));
        }
        _ if !said(e) => return None,
        _ => {}
    }
    let ts = e["ts"].as_str()?;
    let (text, author) = (sl.text(e).await, sl.author(e).await);
    let mut v = json!({"room": room, "id": ts, "author": author, "mine": e["user"] == me, "text": text, "at": at(ts)});
    // A room that was not there when the list was read.
    if !sl.channels.contains_key(&room) {
        let (name, kind) = match e["channel_type"].as_str() {
            Some("im") => (author, "dm"),
            _ => match sl.call("conversations.info", json!({"channel": room})).await {
                Ok(c) => (format!("#{}", c["channel"]["name"].as_str().unwrap_or(&room)), "group"),
                Err(_) => (room.clone(), "group"),
            },
        };
        if e["user"] != me || kind != "dm" {
            sl.channels.insert(room, name.trim_start_matches('#').to_string());
            v["room_name"] = json!(name);
        }
        v["kind"] = json!(kind);
    }
    Some(v)
}

// ------------------------------------------------------------------ a bot that mirrors channels

pub async fn run_bot(ctx: &Ctx, secrets: &Value, links: &watch::Receiver<Links>, rx: &mut mpsc::Receiver<Value>) -> End {
    let mut sl = match Slack::new(ctx, secrets) {
        Ok(s) => s,
        Err(e) => return End::Later(e),
    };
    let (me, scopes) = match sl.call_as(&sl.token, "auth.test", json!({})).await {
        Ok(v) => v,
        Err(e) => return end_of(e),
    };
    // Without it Slack would show everything as said by the bot: the name goes in the text.
    let named = scopes.split(',').any(|s| s.trim() == "chat:write.customize");
    let (my_bot, my_user) = (me["bot_id"].clone(), me["user_id"].clone());
    let mut ws = match sl.socket(ctx.s.bridge_insecure).await {
        Ok(w) => w,
        Err(e) => return e,
    };
    let name = format!("{} · {}", me["user"].as_str().unwrap_or("bot"), me["team"].as_str().unwrap_or("Slack"));
    let mut told = Vec::new();
    let mut failing = false;
    let mut look = tokio::time::interval(Duration::from_secs(120));
    let mut alive = Instant::now();
    loop {
        tokio::select! {
            _ = look.tick() => {
                // Where it was invited since.
                let now = match conversations(&mut sl, "public_channel,private_channel").await {
                    Ok(r) => r,
                    Err(e) => return end_of(e),
                };
                if told.is_empty() || told != now {
                    ctx.bot(json!({"state": "on", "name": name, "channels": now.iter().map(|(id, name, _)| json!({"id": id, "name": name, "group": me["team"]})).collect::<Vec<_>>()})).await;
                    told = now;
                }
            }
            w = rx.recv() => {
                let Some(w) = w else { return End::Later("stopped".into()) };
                let did = tell(&mut sl, named, &w).await;
                ctx.told(&did, &mut failing).await;
                ctx.link_done(w["out"].as_i64().unwrap_or(0), did).await;
            }
            e = event(&mut ws, &mut alive) => match e {
                Err(e) => return e,
                Ok(None) => {
                    ws = match sl.socket(ctx.s.bridge_insecure).await {
                        Ok(w) => w,
                        Err(e) => return e,
                    };
                    alive = Instant::now();
                }
                Ok(Some(v)) => {
                    let e = &v["payload"]["event"];
                    let link = links.borrow().iter().find(|(_, c)| e["channel"] == c.as_str()).map(|(l, _)| *l);
                    if let Some(link) = link {
                        if let Some(b) = heard(&mut sl, link, e, &my_bot, &my_user).await {
                            ctx.link_said(b).await;
                        }
                    }
                    ack(&mut ws, &v).await;
                }
            }
        }
    }
}

/// Something said in a linked channel there; None for what this bot itself said, and for
/// threads (they stay there, as ours stay here).
async fn heard(sl: &mut Slack, link: i64, e: &Value, my_bot: &Value, my_user: &Value) -> Option<Value> {
    if e["type"] != "message" {
        return None;
    }
    let m = if e["subtype"] == "message_changed" { &e["message"] } else if e["subtype"] == "message_deleted" { &e["previous_message"] } else { e };
    if !my_bot.is_null() && m["bot_id"] == *my_bot || m["user"] == *my_user {
        return None;
    }
    if m["thread_ts"].is_string() && m["thread_ts"] != m["ts"] && m["subtype"] != "thread_broadcast" {
        return None;
    }
    match e["subtype"].as_str() {
        Some("message_deleted") => Some(json!({"link": link, "id": e["deleted_ts"].as_str()?, "op": "delete"})),
        Some("message_changed") => Some(json!({"link": link, "id": m["ts"].as_str()?, "op": "edit", "text": sl.text(m).await})),
        _ if !said(e) => None,
        _ => Some(json!({"link": link, "id": e["ts"].as_str()?, "author": sl.author(e).await, "text": sl.text(e).await})),
    }
}

/// Something said here, told there.
async fn tell(sl: &mut Slack, named: bool, w: &Value) -> Did {
    let author = w["author"].as_str().unwrap_or("");
    let mut text = escape(w["text"].as_str().unwrap_or(""));
    if !named {
        text = format!("*{}:* {text}", escape(author).replace('*', ""));
    }
    let channel = &w["external"];
    let r = match w["op"].as_str() {
        Some("delete") => sl.call("chat.delete", json!({"channel": channel, "ts": w["message"]})).await,
        Some("edit") => sl.call("chat.update", json!({"channel": channel, "ts": w["message"], "text": text})).await,
        _ => {
            let mut p = json!({"channel": channel, "text": text});
            if named {
                p["username"] = json!(author.chars().take(80).collect::<String>());
                p["icon_url"] = w["avatar"].clone();
            }
            sl.call("chat.postMessage", p).await
        }
    };
    match r {
        Ok(v) => Did::Sent(v["ts"].as_str().map(str::to_string)),
        Err(e) => Did::Failed(e.error),
    }
}
