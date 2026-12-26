//! Calls with a visitor of a site (5.0 K3e, docs/OMNICHANNEL.md §K3e): the site widget's side of
//! a support call. A child module of `voice`.
//!
//! The call is an ordinary one-to-one call (`call:ID`) whose callee is not an account: its id
//! is the contact's, negative, and its connection numbers have the top bit set, so neither can
//! ever be an account's or an app's. Only an agent starts it; a visitor can ask for one, and
//! answers or refuses. What the visitor gets is made here from the ordinary events: never the
//! agent's username, nothing of other rooms.
//!
//! The media goes through this server (the two never see each other's addresses). It is
//! encrypted between each of them and the server.

use super::*;
use crate::api::support;

/// Connections of visitors: these numbers are never the hub's.
pub const GUEST: u64 = 1 << 63;

/// Who a call is with, when it is a visitor.
#[derive(Clone, Debug)]
pub struct Guest {
    pub ws: i64,
    pub conversation: i64,
    pub contact: i64,
    /// What the agents call them.
    pub name: String,
    /// What the visitor sees as the agent's name (their display name, or the site's).
    pub agent: String,
}

pub(super) fn is_guest(conn: u64) -> bool {
    conn & GUEST != 0
}

/// The participant's name of call `id`'s visitor: `~` is in no username.
pub(super) fn part_name(id: u64) -> String {
    format!("visitor~{id}")
}

/// An event as the visitor's widget gets it; None: not for them.
fn frame_for(frame: &str) -> Option<String> {
    let v: Value = serde_json::from_str(frame).ok()?;
    let d = &v["d"];
    let out = match v["ev"].as_str()? {
        "voice.offer" => json!({"t": "rtc.offer", "sdp": d["sdp"], "tracks": d["tracks"]}),
        "call.state" => json!({"t": "call", "id": d["id"], "state": d["state"], "reason": d["reason"]}),
        "voice.state" => {
            let agent = d["participants"].as_array()?.iter().find(|p| p["user"].as_str().is_some_and(|u| !u.starts_with("visitor~")))?;
            json!({"t": "call.agent", "muted": agent["muted"], "camera": agent["camera"], "screen": agent["screen"], "reconnecting": agent["reconnecting"] == true})
        }
        _ => return None,
    };
    Some(out.to_string())
}

/// [`crate::hub::Hub::send_users`], for calls that may have a visitor in them.
pub(super) fn send_users(app: &App, users: &[i64], frame: &str) {
    let (guests, people): (Vec<i64>, Vec<i64>) = users.iter().partition(|u| **u < 0);
    app.hub.send_users(&people, frame, None);
    if let (false, Some(f)) = (guests.is_empty(), frame_for(frame)) {
        guests.iter().for_each(|g| app.widget.to_contact(-g, &f));
    }
}

/// [`crate::hub::Hub::send_conns`], likewise.
pub(super) fn send_conns(app: &App, conns: &[u64], frame: &str) {
    let (guests, people): (Vec<u64>, Vec<u64>) = conns.iter().partition(|c| is_guest(**c));
    app.hub.send_conns(&people, frame);
    if let (false, Some(f)) = (guests.is_empty(), frame_for(frame)) {
        guests.iter().for_each(|g| app.widget.to_conn(*g, &f));
    }
}

/// May a visitor's TURN credentials still be used: while their answered call lasts.
pub(super) fn alive(app: &App, user: i64) -> bool {
    app.voice.calls.lock().unwrap().values().any(|c| c.callee == user && c.answered.is_some())
}

/// `call.start {ws, conversation, video}`: an agent calls the visitor of a conversation. When
/// the visitor has asked for it, it is answered already.
pub(super) fn start(app: &Arc<App>, conn: &Conn, me: &crate::api::AuthUser, p: &Value) -> R {
    let v = &app.voice;
    let video = p.get("video").and_then(Value::as_bool).unwrap_or(false);
    let g = support::call_target(app, me, p)?;
    let user = -g.contact;
    if !app.widget.can_call(g.contact) {
        return Err(ApiError::new(code::NOT_FOUND, tx!("error.support_visitor_gone")));
    }
    {
        let calls = v.calls.lock().unwrap();
        if calls.values().any(|c| c.caller == me.id || c.callee == me.id) {
            return Err(ApiError::new(code::CONFLICT, tx!("error.already_in_call")));
        }
        if calls.values().any(|c| c.callee == user) {
            return Err(ApiError::new(code::CONFLICT, tx!("error.support_visitor_busy")));
        }
    }
    let asked = app.widget.take_ask(g.contact);
    let id = v.call_seq.fetch_add(1, Ordering::SeqCst) + 1;
    let at = asked.map(|_| crate::util::now_ms());
    let call = Call {
        id,
        caller: me.id,
        callee: user,
        caller_name: me.username.clone(),
        callee_name: part_name(id),
        video,
        answered: at,
        caller_session: conn.session,
        caller_conn: conn.id,
        callee_session: None,
        callee_conn: asked.unwrap_or(0),
        pushed: vec![],
        guest: Some(g.clone()),
    };
    let mut j = call_json(&call);
    v.calls.lock().unwrap().insert(id, call);
    support::call_ask_over(app, g.ws, g.conversation, Some(&me.username));
    let ring = json!({"t": "call", "id": id, "state": if asked.is_some() { "active" } else { "ringing" }, "name": g.agent, "video": video}).to_string();
    match asked {
        // The tab that asked; the others know nothing of it.
        Some(c) => app.widget.to_conn(c, &ring),
        None => app.widget.to_contact(g.contact, &ring),
    }
    app.hub.send_user(me.id, &event("call.state", json!({"id": id, "room": format!("call:{id}"), "state": "ringing", "to": part_name(id), "video": video, "guest": guest_json(&g)})), Some(conn.id));
    if let Some(at) = at {
        app.hub.send_conns(&[conn.id], &event("call.state", json!({"id": id, "room": format!("call:{id}"), "state": "active"})));
        watch_answered(app, id, at);
    } else {
        let weak = Arc::downgrade(app);
        let ring = Duration::from_secs(v.cfg.ring_seconds.max(1));
        tokio::spawn(async move {
            tokio::time::sleep(ring).await;
            let Some(app) = weak.upgrade() else { return };
            if app.voice.calls.lock().unwrap().get(&id).is_some_and(|c| c.answered.is_none()) {
                end_call(&app, id, "missed");
            }
        });
    }
    j["online"] = json!(true);
    j["push"] = json!(false);
    Ok(j)
}

pub(super) fn guest_json(g: &Guest) -> Value {
    json!({"name": g.name, "ws": g.ws, "conversation": g.conversation})
}

/// The end of a call with a visitor, as a line in the conversation.
pub(super) fn log(app: &App, call: &Call, g: &Guest, reason: &str) {
    let secs = call.answered.map(|at| (crate::util::now_ms() - at).max(0) / 1000);
    let what = json!({"event": "call", "state": if secs.is_some() { "ended" } else { reason }, "secs": secs, "video": call.video, "by": call.caller_name});
    support::call_line(app, g.ws, g.conversation, Some(call.caller), what);
}

// ------------------------------------------------------------------ the visitor's frames

/// The call this visitor is in or is called for.
fn call_of(app: &App, contact: i64) -> Option<Call> {
    app.voice.calls.lock().unwrap().values().find(|c| c.callee == -contact).cloned()
}

/// For a tab that has just opened: a call that rings.
pub fn ringing(app: &App, contact: i64) -> Option<String> {
    let c = call_of(app, contact).filter(|c| c.answered.is_none())?;
    Some(json!({"t": "call", "id": c.id, "state": "ringing", "name": c.guest.as_ref()?.agent, "video": c.video}).to_string())
}

/// One of the widget's call frames (`call.accept`, `call.decline`, `call.end`, `rtc.join`,
/// `rtc.offer`, `rtc.answer`, `rtc.media`, `call.back`): the answer to send, if any.
pub async fn frame(app: &Arc<App>, contact: i64, conn: u64, f: &Value) -> Option<Value> {
    let v = &app.voice;
    let user = -contact;
    let call = call_of(app, contact);
    let kind = f["t"].as_str()?;
    let over = || Some(json!({"t": "call", "id": f["id"], "state": "ended", "reason": "gone"}));
    let Some(call) = call.filter(|c| f["id"].as_u64() == Some(c.id)) else { return over() };
    let room = format!("call:{}", call.id);
    match kind {
        "call.decline" if call.answered.is_none() => {
            end_call(app, call.id, "declined");
            None
        }
        "call.accept" => {
            let at = crate::util::now_ms();
            {
                let mut calls = v.calls.lock().unwrap();
                let c = calls.get_mut(&call.id).filter(|c| c.answered.is_none())?;
                c.answered = Some(at);
                c.callee_conn = conn;
            }
            app.widget.to_others(contact, conn, &json!({"t": "call", "id": call.id, "state": "ended", "reason": "elsewhere"}).to_string());
            let st = event("call.state", json!({"id": call.id, "room": room, "state": "active"}));
            let mine: Vec<u64> = app.hub.conns_of(call.caller).into_iter().filter(|(c, s)| side_device(call.caller_session, call.caller_conn, *c, *s)).map(|x| x.0).collect();
            app.hub.send_conns(&mine, &st);
            watch_answered(app, call.id, at);
            Some(json!({"t": "call", "id": call.id, "state": "active", "video": call.video}))
        }
        // Everything else only from the tab the call is on.
        _ if call.answered.is_none() => None,
        // The socket broke and is back: the call goes on (its media never stopped).
        "call.back" => {
            let old = call.callee_conn;
            if old != conn && app.widget.conn_open(old) {
                return over();
            }
            if let Some(c) = v.calls.lock().unwrap().get_mut(&call.id) {
                c.callee_conn = conn;
            }
            let back = {
                let mut rooms = v.rooms.lock().unwrap();
                rooms.get_mut(&room).and_then(|r| r.parts.iter_mut().find(|p| p.user == user)).map(|p| {
                    p.conn = conn;
                    p.detached = None;
                })
            };
            if back.is_none() {
                return over();
            }
            v.send(Cmd::Resume { user, conn });
            v.send(Cmd::Replied { user });
            broadcast_state(app, &room);
            None
        }
        _ if call.callee_conn != conn => over(),
        "call.end" => {
            end_call(app, call.id, "ended");
            None
        }
        "rtc.join" => {
            if v.room_of(user).is_none() {
                let gen = v.gen.fetch_add(1, Ordering::SeqCst) + 1;
                let mut rooms = v.rooms.lock().unwrap();
                rooms.entry(room.clone()).or_insert_with(|| Room { name: room.clone(), parts: vec![] }).parts.push(Part {
                    user,
                    username: part_name(call.id),
                    conn,
                    gen,
                    muted: false,
                    speaking: false,
                    camera: false,
                    screen: false,
                    speaker: true,
                    hand: false,
                    forced: false,
                    since: crate::util::now_ms(),
                    session: None,
                    speaking_events: true,
                    detached: None,
                    early: false,
                    quality: None,
                });
            }
            broadcast_state(app, &room);
            Some(json!({"t": "rtc.join", "id": call.id, "ice_servers": ice_servers(app, user, None)}))
        }
        "rtc.offer" => {
            let (_, part) = v.room_of(user).filter(|(r, _)| *r == room)?;
            let sdp = f["sdp"].as_str()?.to_string();
            let labels: HashMap<String, String> =
                f["tracks"].as_object().into_iter().flatten().filter_map(|(k, x)| x.as_str().filter(|x| matches!(*x, "audio" | "camera")).map(|x| (k.clone(), x.to_string()))).take(4).collect();
            let (tx, rx) = oneshot::channel();
            // A microphone and a camera; a visitor shares no screen.
            let allow = Allow { speak: true, video: true, screen: false };
            v.send(Cmd::Offer { user, username: part.username, gen: part.gen, conn, room, sdp, labels, muted: part.muted, early: false, allow, reply: tx });
            match tokio::time::timeout(Duration::from_secs(10), rx).await {
                Ok(Ok(Ok(sdp))) => Some(json!({"t": "rtc.answer", "id": call.id, "sdp": sdp})),
                _ => Some(json!({"t": "call", "id": call.id, "state": "failed"})),
            }
        }
        "rtc.answer" => {
            v.send(Cmd::Answer { user, sdp: f["sdp"].as_str()?.to_string() });
            None
        }
        "rtc.media" => {
            let (muted, camera) = (f["muted"] == true, f["camera"] == true);
            v.update_part(&room, user, |p| {
                p.muted = muted;
                p.camera = camera;
                p.speaking &= !muted;
            });
            v.send(Cmd::Mute { user, muted });
            broadcast_state(app, &room);
            None
        }
        _ => None,
    }
}

/// The answer to `rtc.offer` went out: offers of ours may follow it.
pub fn replied(app: &App, contact: i64) {
    app.voice.send(Cmd::Replied { user: -contact });
}

/// A tab's socket closed. The call waits a little for it (`call.back`), then ends.
pub fn closed(app: &Arc<App>, contact: i64, conn: u64) {
    let Some(call) = call_of(app, contact).filter(|c| c.answered.is_some() && c.callee_conn == conn) else { return };
    let user = -contact;
    let room = format!("call:{}", call.id);
    app.voice.update_part(&room, user, |p| p.detached = Some(0));
    app.voice.send(Cmd::Detach { user });
    broadcast_state(app, &room);
    let weak = Arc::downgrade(app);
    let wait = Duration::from_secs(app.voice.cfg.resume_seconds.min(15));
    tokio::spawn(async move {
        tokio::time::sleep(wait).await;
        let Some(app) = weak.upgrade() else { return };
        if call_of(&app, contact).is_some_and(|c| c.id == call.id && c.callee_conn == conn) {
            end_call(&app, call.id, "ended");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_visitor_never_sees_a_username() {
        let st = event("voice.state", json!({"room": "call:4", "participants": [{"user": "visitor~4", "muted": false}, {"user": "deniz", "muted": true, "camera": true, "screen": false}]}));
        let f = frame_for(&st).unwrap();
        assert!(!f.contains("deniz") && f.contains("\"muted\":true"), "{f}");
        for ev in ["voice.speaking", "voice.quality", "message.new", "support.msg.new"] {
            assert!(frame_for(&event(ev, json!({"user": "deniz"}))).is_none());
        }
        let e = event("call.state", json!({"id": 4, "room": "call:4", "state": "ended", "reason": "ended"}));
        assert_eq!(frame_for(&e).unwrap(), json!({"t": "call", "id": 4, "state": "ended", "reason": "ended"}).to_string());
    }
}
