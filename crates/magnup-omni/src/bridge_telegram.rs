//! A person's Telegram account (MTProto, docs/KOPRULER.md) with the server owner's own api_id.
//! Signing in is Telegram's own: a code sent to the person's Telegram, then their password if
//! they have one. The session (its keys) is sealed at magnupd and never kept here.
//!
//! People and groups are bridged; broadcast channels are not (they are read, not talked in).
//! Secret chats never leave the phone they are on.

use crate::bridges::{now_ms, Cmd, Ctx, Did, End, Guard, Start, LOGIN_WAIT};
use grammers_client::client::{LoginToken, PasswordToken};
use grammers_client::media::Media;
use grammers_client::message::{InputMessage, Message};
use grammers_client::peer::Peer;
use grammers_client::update::Update;
use grammers_client::{Client, InvocationError, SignInError};
use grammers_mtsender::{SenderPool, UpdatesConfiguration};
use grammers_session::types::{ChannelState, DcOption, PeerId, PeerInfo, UpdateState, UpdatesState};
use grammers_session::{BoxFuture, Session, SessionData};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;

const DIALOGS: usize = 200;
const HISTORY_ROOMS: usize = 40;
const MAX_TEXT: usize = 4_096;

/// The session in memory, that can be written out as JSON.
struct Store {
    data: Mutex<SessionData>,
    /// Where updates were left moves all the time; the rest seldom.
    changed: AtomicBool,
}

impl Store {
    fn new(v: &Value) -> Store {
        let mut d = SessionData::default();
        if let Some(h) = v["home_dc"].as_i64() {
            d.home_dc = h as i32;
        }
        for o in v["dcs"].as_array().into_iter().flatten() {
            if let Ok(o) = serde_json::from_value::<DcOption>(o.clone()) {
                d.dc_options.insert(o.id, o);
            }
        }
        for p in v["peers"].as_array().into_iter().flatten() {
            if let Ok(p) = serde_json::from_value::<PeerInfo>(p.clone()) {
                d.peer_infos.insert(p.id(), p);
            }
        }
        if let Ok(u) = serde_json::from_value(v["updates"].clone()) {
            d.updates_state = u;
        }
        Store { data: Mutex::new(d), changed: AtomicBool::new(false) }
    }

    fn json(&self) -> Value {
        let d = self.data.lock().unwrap();
        let dcs: Vec<&DcOption> = d.dc_options.values().filter(|o| o.auth_key.is_some()).collect();
        let peers: Vec<&PeerInfo> = d.peer_infos.values().collect();
        json!({"home_dc": d.home_dc, "dcs": dcs, "peers": peers, "updates": d.updates_state})
    }

    fn touch(&self) {
        self.changed.store(true, Ordering::Relaxed);
    }
}

type Never = std::convert::Infallible;

impl Session for Store {
    type Error = Never;

    fn home_dc_id(&self) -> Result<i32, Never> {
        Ok(self.data.lock().unwrap().home_dc)
    }

    fn set_home_dc_id(&self, dc_id: i32) -> BoxFuture<'_, Result<(), Never>> {
        self.data.lock().unwrap().home_dc = dc_id;
        self.touch();
        Box::pin(async { Ok(()) })
    }

    fn dc_option(&self, dc_id: i32) -> Result<Option<DcOption>, Never> {
        Ok(self.data.lock().unwrap().dc_options.get(&dc_id).cloned())
    }

    fn set_dc_option(&self, o: &DcOption) -> BoxFuture<'_, Result<(), Never>> {
        self.data.lock().unwrap().dc_options.insert(o.id, o.clone());
        self.touch();
        Box::pin(async { Ok(()) })
    }

    fn peer(&self, peer: PeerId) -> BoxFuture<'_, Result<Option<PeerInfo>, Never>> {
        let p = self.data.lock().unwrap().peer_infos.get(&peer).cloned();
        Box::pin(async { Ok(p) })
    }

    fn cache_peer(&self, peer: PeerInfo) -> BoxFuture<'_, Result<(), Never>> {
        self.data.lock().unwrap().peer_infos.entry(peer.id()).or_insert_with(|| peer.clone()).extend_info(&peer);
        self.touch();
        Box::pin(async { Ok(()) })
    }

    fn updates_state(&self) -> BoxFuture<'_, Result<UpdatesState, Never>> {
        let u = self.data.lock().unwrap().updates_state.clone();
        Box::pin(async { Ok(u) })
    }

    fn set_update_state(&self, update: UpdateState) -> BoxFuture<'_, Result<(), Never>> {
        {
            let mut d = self.data.lock().unwrap();
            let u = &mut d.updates_state;
            match update {
                UpdateState::All(all) => *u = all,
                UpdateState::Primary { pts, date, seq } => (u.pts, u.date, u.seq) = (pts, date, seq),
                UpdateState::Secondary { qts } => u.qts = qts,
                UpdateState::Channel { id, pts } => {
                    u.channels.retain(|c| c.id != id);
                    u.channels.push(ChannelState { id, pts });
                }
            }
        }
        self.touch();
        Box::pin(async { Ok(()) })
    }
}

fn text_of_error(e: &InvocationError) -> String {
    match e {
        InvocationError::Rpc(r) => format!("Telegram: {}{}", r.name, r.value.map(|v| format!(" ({v})")).unwrap_or_default()),
        e => format!("Telegram: {e}").chars().take(200).collect(),
    }
}

fn end_of(e: InvocationError) -> End {
    match &e {
        InvocationError::Rpc(r) if r.code == 401 => End::SignedOut(text_of_error(&e)),
        _ => End::Later(text_of_error(&e)),
    }
}

/// Waits for what the person types.
async fn answer(rx: &mut mpsc::Receiver<Cmd>) -> Result<String, End> {
    let got = tokio::time::timeout(LOGIN_WAIT, async {
        loop {
            match rx.recv().await {
                Some(Cmd::Answer(a)) => return Some(a),
                Some(_) => {}
                None => return None,
            }
        }
    });
    match got.await {
        Ok(Some(a)) => Ok(a),
        Ok(None) => Err(End::Later("stopped".into())),
        Err(_) => Err(End::Login("@timeout".into())),
    }
}

async fn sign_in(ctx: &Ctx, client: &Client, phone: &str, rx: &mut mpsc::Receiver<Cmd>) -> Result<(), End> {
    let hash = ctx.telegram["api_hash"].as_str().unwrap_or("");
    let token: LoginToken = client.request_login_code(phone, hash).await.map_err(|e| End::Login(text_of_error(&e)))?;
    let mut wrong = false;
    let mut need: PasswordToken = loop {
        ctx.state("login", None, Some(json!({"kind": "code", "wrong": wrong})), None).await;
        let code: String = answer(rx).await?.chars().filter(char::is_ascii_alphanumeric).collect();
        match client.sign_in(&token, &code).await {
            Ok(_) => return Ok(()),
            Err(SignInError::InvalidCode) => wrong = true,
            Err(SignInError::PasswordRequired(p)) => break p,
            Err(SignInError::SignUpRequired) => return Err(End::Login("@no_account".into())),
            Err(SignInError::Other(e)) => return Err(End::Login(text_of_error(&e))),
            Err(e) => return Err(End::Login(format!("Telegram: {e}"))),
        }
    };
    wrong = false;
    loop {
        let hint = need.hint().map(str::to_string);
        ctx.state("login", None, Some(json!({"kind": "password", "hint": hint, "wrong": wrong})), None).await;
        let password = answer(rx).await?;
        match client.check_password(need, password.as_str()).await {
            Ok(_) => return Ok(()),
            Err(SignInError::InvalidPassword(p)) => {
                need = p;
                wrong = true;
            }
            Err(SignInError::Other(e)) => return Err(End::Login(text_of_error(&e))),
            Err(e) => return Err(End::Login(format!("Telegram: {e}"))),
        }
    }
}

fn room_of(p: PeerId) -> Option<String> {
    p.bot_api_dialog_id().map(|i| i.to_string())
}

/// Ids are the account's own in private chats and small groups, but each large group counts for
/// itself: the latter carry their group.
fn id_of(channel: Option<i64>, id: i32) -> String {
    match channel {
        Some(c) => format!("c{c}:{id}"),
        None => id.to_string(),
    }
}

fn channel_of(p: PeerId) -> Option<i64> {
    (p.kind() == grammers_session::types::PeerKind::Channel).then(|| p.bare_id()).flatten()
}

fn message(m: &Message, old: bool) -> Option<Value> {
    // "Ali joined", "a photo was pinned"; and what is only read.
    if m.action().is_some() || m.post() || matches!(m.peer(), Some(Peer::Channel(_))) {
        return None;
    }
    let mut text = m.text().to_string();
    if let Some(media) = m.media() {
        let name = match &media {
            Media::Photo(_) => Some("photo.jpg".to_string()),
            Media::Document(d) => Some(d.name().filter(|n| !n.is_empty()).map(str::to_string).unwrap_or_else(|| "file".into())),
            Media::Sticker(s) => Some(s.emoji().to_string()),
            Media::Contact(_) => Some("contact".into()),
            Media::Poll(_) => Some("poll".into()),
            Media::Geo(_) | Media::GeoLive(_) | Media::Venue(_) => Some("location".into()),
            // The preview of a link that is in the text.
            _ => None,
        };
        if let Some(n) = name {
            text = if text.is_empty() { format!("📎 {n}") } else { format!("📎 {n}\n{text}") };
        }
    }
    if text.is_empty() {
        return None;
    }
    let p = m.peer_id();
    let kind = if p.kind() == grammers_session::types::PeerKind::User { "dm" } else { "group" };
    Some(json!({
        "room": room_of(p)?, "room_name": m.peer().and_then(Peer::name), "kind": kind, "id": id_of(channel_of(p), m.id()),
        "author": m.sender().and_then(Peer::name).unwrap_or(""), "mine": m.outgoing(), "text": text, "at": m.date().as_millisecond(), "old": old,
    }))
}

/// A connection with this session.
struct Link {
    client: Client,
    updates: mpsc::Receiver<grammers_session::updates::UpdatesLike>,
    _runner: Guard,
}

fn open(ctx: &Ctx, store: Arc<Store>) -> Link {
    let SenderPool { runner, updates, handle } = SenderPool::new(store, ctx.telegram["api_id"].as_i64().unwrap_or(0) as i32);
    Link { client: Client::new(handle), updates, _runner: Guard(tokio::spawn(runner.run())) }
}

pub async fn run(ctx: &Ctx, start: &mut Start, rx: &mut mpsc::Receiver<Cmd>) -> End {
    let store = Arc::new(Store::new(if let Start::Session(s) = &start { s } else { &Value::Null }));
    let link = open(ctx, store.clone());
    let client = &link.client;
    let new = matches!(start, Start::Login(_));
    if let Start::Login(l) = &start {
        let phone = l["phone"].as_str().unwrap_or("").to_string();
        if let Err(e) = sign_in(ctx, client, &phone, rx).await {
            return e;
        }
    }
    let me = match client.get_me().await {
        Ok(m) => m,
        Err(e) => return end_of(e),
    };
    if new {
        let s = store.json();
        if let Err(e) = ctx.session(&s).await {
            return End::Later(e);
        }
        *start = Start::Session(s);
    }
    let mut updates = match client.stream_updates(link.updates, UpdatesConfiguration { catch_up: true }).await {
        Ok(u) => u,
        Err(e) => return End::Later(format!("Telegram: {e}")),
    };
    // Its rooms: read at the start and then known from what is said in them.
    let mut history = Vec::new();
    let mut rooms = Vec::new();
    let mut dialogs = client.iter_dialogs();
    let since = now_ms() - ctx.history_days * 86_400_000;
    for _ in 0..DIALOGS {
        let d = match dialogs.next().await {
            Ok(Some(d)) => d,
            Ok(None) => break,
            Err(e) => return end_of(e),
        };
        let kind = match d.peer() {
            Peer::User(_) => "dm",
            Peer::Group(_) => "group",
            _ => continue,
        };
        let Some(id) = room_of(d.peer_id()) else { continue };
        rooms.push(json!({"id": id, "name": d.peer().name().unwrap_or("Telegram"), "kind": kind}));
        if history.len() < HISTORY_ROOMS && d.last_message.as_ref().is_some_and(|m| m.date().as_millisecond() >= since) {
            history.push(d.peer_ref());
        }
    }
    if let Err(e) = ctx.rooms(rooms).await {
        return End::Later(e);
    }
    ctx.state("on", Some(&format!("{}{}", me.full_name(), me.username().map(|u| format!(" (@{u})")).unwrap_or_default())), None, None).await;
    if new {
        for peer in history {
            let mut it = client.iter_messages(peer).limit(30);
            let mut say = Vec::new();
            while let Ok(Some(m)) = it.next().await {
                if m.date().as_millisecond() < since {
                    break;
                }
                say.extend(message(&m, true));
            }
            say.reverse();
            let _ = ctx.messages(say).await;
        }
    }
    let mut sent: HashSet<String> = HashSet::new();
    let mut save = tokio::time::interval(Duration::from_secs(60));
    loop {
        tokio::select! {
            _ = save.tick() => {
                let _ = updates.sync_update_state().await;
                if store.changed.swap(false, Ordering::Relaxed) {
                    let s = store.json();
                    if ctx.session(&s).await.is_ok() {
                        *start = Start::Session(s);
                    }
                }
            }
            c = rx.recv() => match c {
                Some(Cmd::Send { message, room, text }) => {
                    let did = send(client, &store, &room, &text, &mut sent).await;
                    ctx.done(message, did).await;
                }
                Some(Cmd::Read { room, .. }) => {
                    if let Some(p) = peer(&store, &room).await {
                        let _ = client.mark_as_read(p).await;
                    }
                }
                Some(_) => {}
                None => return End::Later("stopped".into()),
            },
            u = updates.next() => {
                let m = match u {
                    Ok(Update::NewMessage(m)) => message(&m, false).filter(|v| !sent.remove(v["id"].as_str().unwrap_or(""))),
                    Ok(Update::MessageEdited(m)) => message(&m, false).map(|mut v| { v["op"] = json!("edit"); v }),
                    Ok(Update::MessageDeleted(d)) => {
                        let gone: Vec<Value> = d.messages().iter().map(|i| json!({"room": null, "id": id_of(d.channel_id(), *i), "op": "delete"})).collect();
                        if let Err(e) = ctx.messages(gone).await {
                            return End::Later(e);
                        }
                        None
                    }
                    Ok(_) => None,
                    Err(e) => return end_of(e),
                };
                if let Some(m) = m {
                    if let Err(e) = ctx.messages(vec![m]).await {
                        return End::Later(e);
                    }
                }
            }
        }
    }
}

async fn peer(store: &Store, room: &str) -> Option<grammers_session::types::PeerRef> {
    let id = PeerId::from_bot_api_dialog_id(room.parse().ok()?)?;
    match store.peer_ref(id).await {
        Ok(Some(p)) => Some(p),
        // A small group needs no key.
        _ => Some(id.to_ambient_ref()),
    }
}

async fn send(client: &Client, store: &Store, room: &str, text: &str, sent: &mut HashSet<String>) -> Did {
    let Some(p) = peer(store, room).await else { return Did::Failed("Telegram: no such chat".into()) };
    let channel = channel_of(p.id);
    let mut first = None;
    for part in crate::telegram::split(text, MAX_TEXT) {
        match client.send_message(p, InputMessage::new().text(part)).await {
            Ok(m) => {
                let id = id_of(channel, m.id());
                if sent.len() > 1_000 {
                    sent.clear();
                }
                sent.insert(id.clone());
                first.get_or_insert(id);
            }
            Err(e) if first.is_none() => return Did::Failed(text_of_error(&e)),
            Err(_) => break,
        }
    }
    Did::Sent(first)
}

pub async fn logout(ctx: &Ctx, session: &Value) {
    if session["dcs"].as_array().is_none_or(Vec::is_empty) {
        return;
    }
    let link = open(ctx, Arc::new(Store::new(session)));
    if let Err(e) = link.client.sign_out().await {
        tracing::debug!("{}", text_of_error(&e));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_session_survives_being_written_down() {
        let s = Store::new(&Value::Null);
        assert_eq!(s.json()["dcs"], json!([]), "only what has a key");
        let mut dc = s.dc_option(4).unwrap().unwrap();
        dc.auth_key = Some([7; 256]);
        s.set_dc_option(&dc).await.unwrap();
        s.set_home_dc_id(4).await.unwrap();
        s.set_update_state(UpdateState::Primary { pts: 5, date: 6, seq: 7 }).await.unwrap();
        s.set_update_state(UpdateState::Channel { id: 9, pts: 3 }).await.unwrap();
        s.set_update_state(UpdateState::Channel { id: 9, pts: 4 }).await.unwrap();
        s.cache_peer(PeerInfo::User { id: 42, auth: Some(grammers_session::types::PeerAuth::from_hash(99)), bot: Some(false), is_self: Some(true) }).await.unwrap();
        // Through text, as it is kept.
        let t: Value = serde_json::from_str(&s.json().to_string()).unwrap();
        let b = Store::new(&t);
        assert_eq!(b.home_dc_id().unwrap(), 4);
        assert_eq!(b.dc_option(4).unwrap().unwrap().auth_key, Some([7; 256]));
        assert!(b.dc_option(1).unwrap().is_some(), "the known ones are there too");
        let u = b.updates_state().await.unwrap();
        assert_eq!((u.pts, u.date, u.seq, u.channels.len(), u.channels[0].pts), (5, 6, 7, 1, 4));
        assert_eq!(peer(&b, "42").await.unwrap().auth.hash(), 99);
    }

    /// Reaches Telegram itself: the key exchange works and a wrong api_id is refused in words.
    #[tokio::test]
    #[ignore = "needs the network"]
    async fn telegram_answers() {
        let SenderPool { runner, handle, .. } = SenderPool::new(Arc::new(Store::new(&Value::Null)), 1);
        let client = Client::new(handle);
        let _r = Guard(tokio::spawn(runner.run()));
        let e = client.request_login_code("+15005550006", "0123456789abcdef0123456789abcdef").await.err().unwrap();
        assert!(text_of_error(&e).contains("API_ID"), "{}", text_of_error(&e));
    }

    #[test]
    fn ids_of_large_groups_carry_the_group() {
        assert_eq!(id_of(None, 5), "5");
        let p = PeerId::from_bot_api_dialog_id(-1001234567890).unwrap();
        assert_eq!(id_of(channel_of(p), 5), "c1234567890:5");
        assert_eq!(room_of(p).unwrap(), "-1001234567890");
        assert_eq!(channel_of(PeerId::from_bot_api_dialog_id(-55).unwrap()), None);
    }
}
