//! A person's Matrix account (Client-Server API, docs/KOPRULER.md). Their home server is
//! whatever they typed: it is reached over https on public addresses only (looked up here, so
//! that a name cannot lead inside), without redirects, and its answers are limited in size.
//!
//! Encrypted rooms are listed but not bridged: their keys would have to be kept here.

use crate::bridges::{enc, now_ms, read_json, Cmd, Ctx, Did, End, Start};
use crate::clean_err;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;
use tokio::sync::mpsc;

const MAX_ANSWER: usize = 64 << 20;
const FILTER: &str = r#"{"presence":{"types":[]},"account_data":{"types":["m.direct"]},"room":{"ephemeral":{"types":[]},"account_data":{"types":[]},"timeline":{"limit":30},"state":{"lazy_load_members":true}}}"#;

/// Names are looked up here, and one that leads into this machine's own network has no address.
struct Public;

impl reqwest::dns::Resolve for Public {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        Box::pin(async move {
            let host = name.as_str().to_string();
            let all: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), 0)).await?.filter(|a| !crate::email::private(a.ip())).collect();
            if all.is_empty() {
                return Err(format!("{host}: not a public address").into());
            }
            Ok(Box::new(all.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

fn client(ctx: &Ctx) -> Result<reqwest::Client, String> {
    let mut b = reqwest::Client::builder().timeout(Duration::from_secs(120)).connect_timeout(Duration::from_secs(15)).redirect(reqwest::redirect::Policy::none());
    if !ctx.s.bridge_insecure {
        b = b.no_proxy().https_only(true).dns_resolver(std::sync::Arc::new(Public));
    }
    b.build().map_err(clean_err)
}

/// `https://name[:port]`, not an address of our own network.
fn checked(ctx: &Ctx, s: &str) -> Result<String, String> {
    let bad = || "@bad_homeserver".to_string();
    let u = url::Url::parse(s.trim_end_matches('/')).map_err(|_| bad())?;
    let host = u.host_str().unwrap_or("").trim_matches(['[', ']']);
    let insecure = ctx.s.bridge_insecure;
    if host.is_empty() || !insecure && (u.scheme() != "https" || host.parse::<IpAddr>().is_ok_and(crate::email::private)) || u.query().is_some() || !u.username().is_empty() || u.password().is_some() {
        return Err(bad());
    }
    Ok(u.as_str().trim_end_matches('/').to_string())
}

struct Refused {
    status: u16,
    code: String,
    text: String,
    retry_ms: u64,
}

impl Refused {
    fn net(e: String) -> Refused {
        Refused { status: 0, code: String::new(), text: e, retry_ms: 0 }
    }

    fn signed_out(&self) -> bool {
        self.status == 401 || matches!(self.code.as_str(), "M_UNKNOWN_TOKEN" | "M_MISSING_TOKEN")
    }
}

struct Mx {
    http: reqwest::Client,
    base: String,
    token: String,
    me: String,
}

impl Mx {
    async fn call(&self, method: reqwest::Method, path: &str, body: Option<Value>) -> Result<Value, Refused> {
        let mut r = self.http.request(method, format!("{}{path}", self.base));
        if !self.token.is_empty() {
            r = r.bearer_auth(&self.token);
        }
        if let Some(b) = body {
            r = r.json(&b);
        }
        let r = r.send().await.map_err(|e| Refused::net(clean_err(e)))?;
        let status = r.status();
        let v = read_json(r, MAX_ANSWER).await;
        if status.is_success() {
            return v.map_err(Refused::net);
        }
        let v = v.unwrap_or_default();
        let t = |k: &str| v[k].as_str().unwrap_or("").chars().take(200).collect::<String>();
        let text = if t("error").is_empty() { format!("Matrix: {status}") } else { t("error") };
        Err(Refused { status: status.as_u16(), code: t("errcode"), text, retry_ms: v["retry_after_ms"].as_u64().unwrap_or(1_000) })
    }
}

/// Signs in with a name and password: the home server's own address first (`.well-known`).
async fn sign_in(ctx: &Ctx, login: &Value) -> Result<Value, End> {
    let given = checked(ctx, ctx.config["homeserver"].as_str().unwrap_or("")).map_err(End::Login)?;
    let http = client(ctx).map_err(End::Later)?;
    let mut mx = Mx { http, base: given.clone(), token: String::new(), me: String::new() };
    if let Ok(v) = mx.call(reqwest::Method::GET, "/.well-known/matrix/client", None).await {
        if let Some(b) = v["m.homeserver"]["base_url"].as_str() {
            mx.base = checked(ctx, b).map_err(End::Login)?;
        }
    }
    let fail = |e: Refused| End::Login(e.text);
    let flows = mx.call(reqwest::Method::GET, "/_matrix/client/v3/login", None).await.map_err(fail)?;
    if !flows["flows"].as_array().into_iter().flatten().any(|f| f["type"] == "m.login.password") {
        return Err(End::Login("@no_password_login".into()));
    }
    let body = json!({
        "type": "m.login.password", "identifier": {"type": "m.id.user", "user": login["user"]}, "password": login["password"], "initial_device_display_name": "Magnup",
    });
    let v = mx.call(reqwest::Method::POST, "/_matrix/client/v3/login", Some(body)).await.map_err(fail)?;
    let (Some(token), Some(me)) = (v["access_token"].as_str(), v["user_id"].as_str()) else { return Err(End::Login("@not_understood".into())) };
    Ok(json!({"base": mx.base, "token": token, "me": me, "since": null}))
}

fn open(ctx: &Ctx, session: &Value) -> Result<Mx, String> {
    let t = |k: &str| session[k].as_str().unwrap_or("").to_string();
    Ok(Mx { http: client(ctx)?, base: checked(ctx, &t("base"))?, token: t("token"), me: t("me") })
}

#[derive(Default)]
struct Room {
    name: Option<String>,
    alias: Option<String>,
    heroes: Vec<String>,
    members: HashMap<String, String>,
    joined: Option<i64>,
    locked: bool,
    /// What was last told of it.
    told: Option<Value>,
}

/// `@ali:example.com` → `ali`.
fn local(user: &str) -> String {
    user.trim_start_matches('@').split(':').next().unwrap_or(user).to_string()
}

impl Room {
    fn who(&self, user: &str) -> String {
        self.members.get(user).cloned().unwrap_or_else(|| local(user))
    }

    fn title(&self, me: &str) -> Option<String> {
        self.name.clone().or_else(|| self.alias.clone()).or_else(|| {
            let h: Vec<String> = self.heroes.iter().filter(|h| *h != me).map(|h| self.who(h)).collect();
            (!h.is_empty()).then(|| h.join(", "))
        })
    }

    fn state(&mut self, e: &Value) {
        let c = &e["content"];
        let text = |k: &str| c[k].as_str().map(str::trim).filter(|t| !t.is_empty()).map(str::to_string);
        match e["type"].as_str().unwrap_or("") {
            "m.room.name" => self.name = text("name"),
            "m.room.canonical_alias" => self.alias = text("alias"),
            "m.room.encryption" => self.locked = true,
            "m.room.member" => {
                if let (Some(u), Some(n)) = (e["state_key"].as_str(), text("displayname")) {
                    self.members.insert(u.to_string(), n);
                }
            }
            _ => {}
        }
    }
}

/// A message as text; files by name.
fn text_of(c: &Value) -> String {
    let body = c["body"].as_str().unwrap_or("");
    match c["msgtype"].as_str().unwrap_or("") {
        "m.emote" => format!("* {body}"),
        "m.image" | "m.file" | "m.audio" | "m.video" => match c["filename"].as_str().filter(|f| *f != body) {
            Some(f) => format!("📎 {f}\n{body}"),
            None => format!("📎 {body}"),
        },
        // Older clients put what is answered into the text itself.
        _ if !c["m.relates_to"]["m.in_reply_to"].is_null() && body.starts_with("> ") => body.split_once("\n\n").map(|(_, t)| t).unwrap_or(body).to_string(),
        _ => body.to_string(),
    }
}

/// What one event of a timeline becomes.
fn message(me: &str, room_id: &str, room: &Room, e: &Value, old: bool) -> Option<Value> {
    let (id, sender) = (e["event_id"].as_str()?, e["sender"].as_str()?);
    let c = &e["content"];
    match e["type"].as_str()? {
        "m.room.redaction" => {
            let gone = e["redacts"].as_str().or(c["redacts"].as_str())?;
            Some(json!({"room": room_id, "id": gone, "op": "delete"}))
        }
        "m.room.message" => {
            if c["m.relates_to"]["rel_type"] == "m.replace" {
                return Some(json!({"room": room_id, "id": c["m.relates_to"]["event_id"].as_str()?, "op": "edit", "text": text_of(&c["m.new_content"])}));
            }
            let text = text_of(c);
            if text.is_empty() {
                return None;
            }
            Some(json!({"room": room_id, "id": id, "author": room.who(sender), "mine": sender == me, "text": text, "at": e["origin_server_ts"], "old": old}))
        }
        _ => None,
    }
}

/// One answer of `/sync`: (rooms to tell of, messages).
fn synced(me: &str, rooms: &mut HashMap<String, Room>, direct: &mut Vec<String>, v: &Value, first: bool, oldest: i64) -> (Vec<Value>, Vec<Value>) {
    for e in v["account_data"]["events"].as_array().into_iter().flatten() {
        if e["type"] == "m.direct" {
            *direct = e["content"].as_object().into_iter().flatten().flat_map(|(_, r)| r.as_array().cloned().unwrap_or_default()).filter_map(|r| r.as_str().map(str::to_string)).collect();
        }
    }
    let (mut tell, mut say) = (Vec::new(), Vec::new());
    for (id, r) in v["rooms"]["join"].as_object().into_iter().flatten() {
        let room = rooms.entry(id.clone()).or_default();
        if let Some(h) = r["summary"]["m.heroes"].as_array() {
            room.heroes = h.iter().filter_map(|h| h.as_str().map(str::to_string)).collect();
        }
        if let Some(n) = r["summary"]["m.joined_member_count"].as_i64() {
            room.joined = Some(n);
        }
        r["state"]["events"].as_array().into_iter().flatten().for_each(|e| room.state(e));
        let line = r["timeline"]["events"].as_array().cloned().unwrap_or_default();
        line.iter().filter(|e| e["state_key"].is_string()).for_each(|e| room.state(e));
        room.locked |= line.iter().any(|e| e["type"] == "m.room.encrypted");
        let kind = if direct.contains(id) || room.name.is_none() && room.joined == Some(2) {
            Some("dm")
        } else if first || room.joined.is_some() || room.name.is_some() {
            Some("group")
        } else {
            None
        };
        let now = json!({"id": id, "name": room.title(me), "kind": kind, "locked": room.locked.then_some(true)});
        if room.told.as_ref() != Some(&now) {
            room.told = Some(now.clone());
            tell.push(now);
        }
        if !room.locked {
            say.extend(line.iter().filter(|e| e["origin_server_ts"].as_i64().unwrap_or(0) >= oldest).filter_map(|e| message(me, id, room, e, first)));
        }
    }
    (tell, say)
}

pub async fn run(ctx: &Ctx, start: &mut Start, rx: &mut mpsc::Receiver<Cmd>) -> End {
    if let Start::Login(l) = start {
        match sign_in(ctx, l).await {
            Ok(s) => {
                if let Err(e) = ctx.session(&s).await {
                    return End::Later(e);
                }
                *start = Start::Session(s);
            }
            Err(e) => return e,
        }
    }
    let Start::Session(session) = start else { return End::Login("not signed in".into()) };
    let mx = match open(ctx, session) {
        Ok(m) => m,
        Err(e) => return End::SignedOut(e),
    };
    let mut rooms: HashMap<String, Room> = HashMap::new();
    let mut direct = Vec::new();
    let mut since = session["since"].as_str().map(str::to_string);
    let mut saved = std::time::Instant::now();
    let mut on = false;
    let oldest = now_ms() - ctx.history_days * 86_400_000;
    loop {
        let first = since.is_none();
        let wait = if on { 30_000 } else { 0 };
        let path = format!("/_matrix/client/v3/sync?timeout={wait}&filter={}{}", enc(FILTER), since.as_ref().map(|s| format!("&since={}", enc(s))).unwrap_or_default());
        let sync = mx.call(reqwest::Method::GET, &path, None);
        tokio::pin!(sync);
        let got = loop {
            tokio::select! {
                r = &mut sync => break r,
                c = rx.recv() => match c {
                    Some(c) => if let Some(end) = act(ctx, &mx, c).await {
                        return end;
                    },
                    None => return End::Later("stopped".into()),
                },
            }
        };
        let v = match got {
            Ok(v) => v,
            Err(e) if e.signed_out() => return End::SignedOut(e.text),
            Err(e) if e.status == 429 => {
                tokio::time::sleep(Duration::from_millis(e.retry_ms.min(60_000))).await;
                continue;
            }
            Err(e) => return End::Later(e.text),
        };
        let Some(next) = v["next_batch"].as_str().map(str::to_string) else { return End::Later("@not_understood".into()) };
        let (tell, say) = synced(&mx.me, &mut rooms, &mut direct, &v, first, oldest);
        if let Err(e) = ctx.rooms(tell).await {
            return End::Later(e);
        }
        if let Err(e) = ctx.messages(say).await {
            return End::Later(e);
        }
        since = Some(next.clone());
        // Where it was left, now and then: what comes twice is known by its id.
        session["since"] = json!(next);
        if !on || saved.elapsed() > Duration::from_secs(60) {
            saved = std::time::Instant::now();
            let _ = ctx.session(session).await;
        }
        if !on {
            on = true;
            ctx.state("on", Some(&mx.me), None, None).await;
        }
    }
}

async fn act(ctx: &Ctx, mx: &Mx, c: Cmd) -> Option<End> {
    match c {
        Cmd::Send { message, room, text } => {
            // The same number again is the same message: trying twice cannot send it twice.
            let path = format!("/_matrix/client/v3/rooms/{}/send/m.room.message/magnup-{}-{message}", enc(&room), ctx.id);
            let mut tries = 0;
            loop {
                match mx.call(reqwest::Method::PUT, &path, Some(json!({"msgtype": "m.text", "body": text}))).await {
                    Ok(v) => ctx.done(message, Did::Sent(v["event_id"].as_str().map(str::to_string))).await,
                    Err(e) if e.signed_out() => return Some(End::SignedOut(e.text)),
                    Err(e) if e.status == 429 && tries < 2 => {
                        tries += 1;
                        tokio::time::sleep(Duration::from_millis(e.retry_ms.min(30_000))).await;
                        continue;
                    }
                    Err(e) if e.status == 0 || e.status >= 500 || e.status == 429 => ctx.done(message, Did::Later).await,
                    Err(e) => ctx.done(message, Did::Failed(e.text)).await,
                }
                return None;
            }
        }
        Cmd::Read { room, message: Some(id) } => {
            let _ = mx.call(reqwest::Method::POST, &format!("/_matrix/client/v3/rooms/{}/read_markers", enc(&room)), Some(json!({"m.fully_read": id, "m.read": id}))).await;
        }
        _ => {}
    }
    None
}

pub async fn logout(ctx: &Ctx, session: &Value) {
    if let Ok(mx) = open(ctx, session) {
        if let Err(e) = mx.call(reqwest::Method::POST, "/_matrix/client/v3/logout", Some(json!({}))).await {
            tracing::debug!("matrix logout: {}", e.text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rooms_and_messages() {
        let mut rooms = HashMap::new();
        let mut direct = vec![];
        let v = json!({"account_data": {"events": [{"type": "m.direct", "content": {"@ali:x": ["!d:x"]}}]}, "rooms": {"join": {
            "!d:x": {"summary": {"m.heroes": ["@ali:x"], "m.joined_member_count": 2},
                "state": {"events": [{"type": "m.room.member", "state_key": "@ali:x", "content": {"displayname": "Ali K."}}]},
                "timeline": {"events": [
                    {"type": "m.room.message", "event_id": "$1", "sender": "@ali:x", "origin_server_ts": 50, "content": {"msgtype": "m.text", "body": "çok eski"}},
                    {"type": "m.room.message", "event_id": "$2", "sender": "@ali:x", "origin_server_ts": 500, "content": {"msgtype": "m.text", "body": "> <@me:x> soru\n\nyanıt", "m.relates_to": {"m.in_reply_to": {"event_id": "$0"}}}},
                    {"type": "m.room.message", "event_id": "$3", "sender": "@me:x", "origin_server_ts": 501, "content": {"msgtype": "m.image", "body": "tatil.jpg"}},
                    {"type": "m.room.message", "event_id": "$4", "sender": "@ali:x", "origin_server_ts": 502, "content": {"msgtype": "m.text", "body": "* x", "m.new_content": {"msgtype": "m.text", "body": "düzeldi"}, "m.relates_to": {"rel_type": "m.replace", "event_id": "$2"}}},
                    {"type": "m.room.redaction", "event_id": "$5", "sender": "@ali:x", "origin_server_ts": 503, "redacts": "$2", "content": {}}]}},
            "!e:x": {"state": {"events": [{"type": "m.room.name", "state_key": "", "content": {"name": "Gizli"}}, {"type": "m.room.encryption", "state_key": "", "content": {}}]},
                "timeline": {"events": [{"type": "m.room.message", "event_id": "$9", "sender": "@ali:x", "origin_server_ts": 500, "content": {"msgtype": "m.text", "body": "x"}}]}}
        }}});
        let (tell, say) = synced("@me:x", &mut rooms, &mut direct, &v, true, 100);
        assert_eq!(tell, [json!({"id": "!d:x", "name": "Ali K.", "kind": "dm", "locked": null}), json!({"id": "!e:x", "name": "Gizli", "kind": "group", "locked": true})]);
        assert_eq!(say.len(), 4, "nothing of the encrypted room, nor what is too old");
        assert_eq!((&say[0]["text"], &say[0]["author"], &say[0]["old"]), (&json!("yanıt"), &json!("Ali K."), &json!(true)));
        assert_eq!((&say[1]["text"], &say[1]["mine"]), (&json!("📎 tatil.jpg"), &json!(true)));
        assert_eq!((&say[2]["op"], &say[2]["id"], &say[2]["text"]), (&json!("edit"), &json!("$2"), &json!("düzeldi")));
        assert_eq!((&say[3]["op"], &say[3]["id"]), (&json!("delete"), &json!("$2")));
        // Told once.
        assert_eq!(synced("@me:x", &mut rooms, &mut direct, &json!({"rooms": {"join": {"!d:x": {}}}}), false, 0), (vec![], vec![]));
    }
}
