//! Live connections: who is online, and delivering frames to them.

use crate::i18n::{Frames, Lang};
use axum::extract::ws::Utf8Bytes;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::{mpsc, Notify};

/// A frame is copied once and then shared by every connection it goes to (cloning it
/// only counts a reference): an event for 2 000 people is one string, not 2 000.
pub enum Outgoing {
    Text(Utf8Bytes),
    Close,
}

/// Frames waiting for one connection. A client that stops reading (while the server keeps
/// sending it events) would otherwise grow the queue without end; past this many frames
/// the connection is closed and the app reconnects and catches up (karar 0052 §C).
pub const MAX_QUEUED: usize = 10_000;

/// The sending side of a connection's queue.
pub struct Tx {
    inner: mpsc::UnboundedSender<Outgoing>,
    queued: Arc<AtomicUsize>,
    choked: Arc<Notify>,
}

/// The receiving side, held by the connection's writer task.
pub struct Rx {
    inner: mpsc::UnboundedReceiver<Outgoing>,
    queued: Arc<AtomicUsize>,
    /// Signalled once the queue is full: the connection should close.
    pub choked: Arc<Notify>,
}

/// A new connection queue.
pub fn channel() -> (Tx, Rx) {
    let (tx, rx) = mpsc::unbounded_channel();
    let queued = Arc::new(AtomicUsize::new(0));
    let choked = Arc::new(Notify::new());
    (Tx { inner: tx, queued: queued.clone(), choked: choked.clone() }, Rx { inner: rx, queued, choked })
}

impl Tx {
    /// Queues a frame. Returns false when it was dropped (connection gone or choked).
    pub fn send(&self, out: Outgoing) -> bool {
        if matches!(out, Outgoing::Text(_)) && self.queued.fetch_add(1, Ordering::Relaxed) >= MAX_QUEUED {
            self.queued.fetch_sub(1, Ordering::Relaxed);
            self.choked.notify_one();
            return false;
        }
        self.inner.send(out).is_ok()
    }
}

impl Rx {
    pub async fn recv(&mut self) -> Option<Outgoing> {
        let out = self.inner.recv().await;
        if matches!(out, Some(Outgoing::Text(_))) {
            self.queued.fetch_sub(1, Ordering::Relaxed);
        }
        out
    }
}

struct ConnEntry {
    user: Option<i64>,
    session: Option<i64>,
    /// The language texts are rendered in for this connection (docs/COK-DIL.md §4).
    lang: Lang,
    tx: Tx,
    /// Logged in, `ready` not sent yet: events wait here so that none reaches the client
    /// before its snapshot (PROTOCOL §3.3).
    held: Option<Vec<Utf8Bytes>>,
    /// More than [`MAX_QUEUED`] frames waited for `ready`: the rest are dropped and the
    /// connection closes.
    overflow: bool,
    /// A game page (`auth.game`): the login session whose ticket opened it; it closes
    /// with that session.
    ticket_session: Option<i64>,
    /// Closed because its session was revoked (not a network drop): nothing waits for it
    /// to come back.
    revoked: bool,
    /// A guest's connection (karar 0064): gets only the listed events, and of messages only
    /// those after this id ([`crate::guests::event_ok`]).
    guest: Option<i64>,
}

impl ConnEntry {
    fn push_frames(&mut self, frames: &Frames) {
        let f = frames.get(self.lang).clone();
        self.push(&f);
    }

    fn push(&mut self, frame: &Utf8Bytes) {
        match &mut self.held {
            // Held frames count against the same limit as queued ones: past it the
            // connection is closed (the app reconnects and gets a fresh `ready`).
            Some(q) if q.len() >= MAX_QUEUED || self.overflow => {
                if !self.overflow {
                    self.overflow = true;
                    *q = Vec::new();
                    self.tx.choked.notify_one();
                }
            }
            Some(q) => q.push(frame.clone()),
            None => {
                let _ = self.tx.send(Outgoing::Text(frame.clone()));
            }
        }
    }
}

#[derive(Default)]
struct Inner {
    next: u64,
    conns: HashMap<u64, ConnEntry>,
    by_user: HashMap<i64, Vec<u64>>,
    /// Status chosen by the user ("online" | "away" | "dnd") and message; kept while online.
    status: HashMap<i64, (String, Option<String>)>,
}

#[derive(Default)]
pub struct Hub {
    inner: Mutex<Inner>,
}

pub fn event(ev: &str, d: Value) -> String {
    serde_json::json!({ "ev": ev, "d": d }).to_string()
}

impl Hub {
    pub fn register(&self, tx: Tx) -> u64 {
        let mut g = self.inner.lock().unwrap();
        g.next += 1;
        let id = g.next;
        g.conns.insert(id, ConnEntry { user: None, session: None, lang: crate::i18n::DEFAULT, tx, held: None, overflow: false, ticket_session: None, revoked: false, guest: None });
        id
    }

    /// Binds a connection to a user. Returns true when this is the user's first connection
    /// (they just came online). With `hold`, events for it wait until [`Hub::release`]
    /// (the caller sends `ready` that way).
    pub fn authenticate(&self, conn: u64, user: i64, session: i64, hold: bool) -> bool {
        let mut g = self.inner.lock().unwrap();
        if let Some(e) = g.conns.get_mut(&conn) {
            e.user = Some(user);
            e.session = Some(session);
            e.held = hold.then(Vec::new);
        }
        let list = g.by_user.entry(user).or_default();
        list.push(conn);
        list.len() == 1
    }

    /// Marks a connection as a guest's, before [`Hub::authenticate`]: no event reaches it
    /// unfiltered, not even while it is held.
    pub fn set_guest(&self, conn: u64, hidden_to: Option<i64>) {
        if let Some(e) = self.inner.lock().unwrap().conns.get_mut(&conn) {
            e.guest = hidden_to;
        }
    }

    /// Their view of older messages changed (the panel).
    pub fn guest_hidden_to(&self, user: i64, hidden_to: i64) {
        let mut g = self.inner.lock().unwrap();
        let Inner { conns, by_user, .. } = &mut *g;
        for c in by_user.get(&user).into_iter().flatten() {
            if let Some(e) = conns.get_mut(c) {
                e.guest = Some(hidden_to);
            }
        }
    }

    /// Binds a game page (`auth.game`) under its own id `page`; it closes with the login
    /// session `ticket_session` that asked for its ticket.
    pub fn authenticate_page(&self, conn: u64, page: i64, ticket_session: Option<i64>) {
        self.authenticate(conn, page, 0, false);
        if let Some(e) = self.inner.lock().unwrap().conns.get_mut(&conn) {
            e.ticket_session = ticket_session;
        }
    }

    /// Was this connection closed because its session was revoked ([`Hub::close_sessions`])?
    pub fn revoked(&self, conn: u64) -> bool {
        self.inner.lock().unwrap().conns.get(&conn).is_some_and(|e| e.revoked)
    }

    /// Unbinds (logout) or removes (disconnect) a connection. Returns the user id when
    /// that was the user's last connection (they went offline).
    pub fn unbind(&self, conn: u64, remove: bool) -> Option<i64> {
        let mut g = self.inner.lock().unwrap();
        let user = if remove {
            g.conns.remove(&conn).and_then(|e| e.user)
        } else {
            g.conns.get_mut(&conn).and_then(|e| {
                e.session = None;
                e.held = None;
                e.user.take()
            })
        }?;
        let list = g.by_user.entry(user).or_default();
        list.retain(|c| *c != conn);
        if list.is_empty() {
            g.by_user.remove(&user);
            g.status.remove(&user);
            Some(user)
        } else {
            None
        }
    }

    pub fn connection_count(&self, user: i64) -> usize {
        self.inner.lock().unwrap().by_user.get(&user).map_or(0, |v| v.len())
    }

    pub fn is_online(&self, user: i64) -> bool {
        self.inner.lock().unwrap().by_user.contains_key(&user)
    }

    pub fn status(&self, user: i64) -> (String, Option<String>) {
        let g = self.inner.lock().unwrap();
        if !g.by_user.contains_key(&user) {
            return ("offline".into(), None);
        }
        g.status.get(&user).cloned().unwrap_or(("online".into(), None))
    }

    pub fn set_status(&self, user: i64, status: &str, message: Option<String>) {
        self.inner.lock().unwrap().status.insert(user, (status.to_string(), message));
    }

    /// Sets the language a connection's texts are rendered in.
    pub fn set_lang(&self, conn: u64, lang: Lang) {
        if let Some(e) = self.inner.lock().unwrap().conns.get_mut(&conn) {
            e.lang = lang;
        }
    }

    /// The languages of a user's connections (for texts rendered outside the hub).
    pub fn langs_of(&self, user: i64) -> Vec<Lang> {
        let g = self.inner.lock().unwrap();
        let mut v: Vec<Lang> = g.by_user.get(&user).into_iter().flatten().filter_map(|c| g.conns.get(c)).map(|e| e.lang).collect();
        v.sort_by_key(|l| l.0);
        v.dedup();
        v
    }

    /// Straight to one connection (replies, `ready`): never held.
    pub fn send_conn(&self, conn: u64, frame: &str) {
        if !crate::i18n::is_marked(frame) {
            if let Some(e) = self.inner.lock().unwrap().conns.get(&conn) {
                let _ = e.tx.send(Outgoing::Text(frame.into()));
            }
            return;
        }
        // Rendered outside the lock every connection shares (a history page can be large).
        let Some(lang) = self.inner.lock().unwrap().conns.get(&conn).map(|e| e.lang) else { return };
        let text: Utf8Bytes = crate::i18n::render_frame(frame, lang).as_ref().into();
        if let Some(e) = self.inner.lock().unwrap().conns.get(&conn) {
            let _ = e.tx.send(Outgoing::Text(text));
        }
    }

    /// Sends `first` (the `ready` event; `None` if it could not be built), then the events
    /// that waited for it, in order, and stops holding. Under one lock, so nothing slips in
    /// between.
    pub fn release(&self, conn: u64, first: Option<&str>) {
        let mut g = self.inner.lock().unwrap();
        let Some(e) = g.conns.get_mut(&conn) else { return };
        let held = e.held.take().unwrap_or_default();
        if e.overflow {
            return; // closing: the app gets a whole `ready` when it reconnects
        }
        let first = first.map(|f| Utf8Bytes::from(crate::i18n::render_frame(f, e.lang).as_ref()));
        for f in first.into_iter().chain(held) {
            let _ = e.tx.send(Outgoing::Text(f));
        }
    }

    /// To these connections (one shared copy of the frame; held ones get it after `ready`).
    pub fn send_conns(&self, conns: &[u64], frame: &str) {
        if conns.is_empty() {
            return;
        }
        let frames = Frames::new(frame);
        let mut g = self.inner.lock().unwrap();
        for c in conns {
            if let Some(e) = g.conns.get_mut(c) {
                e.push_frames(&frames);
            }
        }
    }

    /// A user's connections with their login sessions.
    pub fn conns_of(&self, user: i64) -> Vec<(u64, Option<i64>)> {
        let g = self.inner.lock().unwrap();
        g.by_user.get(&user).into_iter().flatten().filter_map(|c| g.conns.get(c).map(|e| (*c, e.session))).collect()
    }

    /// Is this connection still open?
    pub fn conn_open(&self, conn: u64) -> bool {
        self.inner.lock().unwrap().conns.contains_key(&conn)
    }

    /// Does this login session have an open connection right now?
    pub fn session_online(&self, session: i64) -> bool {
        self.inner.lock().unwrap().conns.values().any(|e| e.session == Some(session))
    }

    /// To every connection of `user`, except `skip`.
    pub fn send_user(&self, user: i64, frame: &str, skip: Option<u64>) {
        self.send_users(&[user], frame, skip);
    }

    /// To every logged-in connection, guests' excepted: what is for the whole server is not
    /// for them.
    pub fn send_all(&self, frame: &str) {
        let frames = Frames::new(frame);
        let mut g = self.inner.lock().unwrap();
        let Inner { conns, by_user, .. } = &mut *g;
        for c in by_user.values().flatten() {
            if let Some(e) = conns.get_mut(c).filter(|e| e.guest.is_none()) {
                e.push_frames(&frames);
            }
        }
    }

    /// To every connection of these users (the lock is taken once, not once per user).
    /// Deferred texts in the frame are rendered once per language, not once per connection.
    pub fn send_users(&self, users: &[i64], frame: &str, skip: Option<u64>) {
        let frames = Frames::new(frame);
        let mut parsed: Option<Value> = None;
        let mut g = self.inner.lock().unwrap();
        let Inner { conns, by_user, .. } = &mut *g;
        for c in users.iter().filter_map(|u| by_user.get(u)).flatten() {
            if Some(*c) == skip {
                continue;
            }
            if let Some(e) = conns.get_mut(c) {
                if let Some(hidden_to) = e.guest {
                    // Read once per frame, and only when a guest is among the receivers.
                    let v = parsed.get_or_insert_with(|| serde_json::from_str::<Value>(frame).unwrap_or(Value::Null));
                    if !crate::guests::event_ok(v, hidden_to) {
                        continue;
                    }
                }
                e.push_frames(&frames);
            }
        }
    }

    /// Closes every connection using one of these sessions (revoked tokens), game pages
    /// opened with their tickets included.
    pub fn close_sessions(&self, sessions: &[i64]) {
        if sessions.is_empty() {
            return;
        }
        let mut g = self.inner.lock().unwrap();
        for e in g.conns.values_mut() {
            if e.session.is_some_and(|s| sessions.contains(&s)) || e.ticket_session.is_some_and(|s| sessions.contains(&s)) {
                e.revoked = true;
                let _ = e.tx.send(Outgoing::Close);
            }
        }
    }

    /// Sessions with at least one open connection, and the number of logged-in connections.
    pub fn live_sessions(&self) -> (std::collections::HashSet<i64>, usize) {
        let g = self.inner.lock().unwrap();
        let set = g.conns.values().filter_map(|e| e.session).collect();
        (set, g.by_user.values().map(Vec::len).sum())
    }

    /// Guests with an open connection.
    pub fn guests_online(&self) -> std::collections::HashSet<i64> {
        self.inner.lock().unwrap().conns.values().filter(|e| e.guest.is_some()).filter_map(|e| e.user).collect()
    }

    pub fn online_users(&self) -> Vec<i64> {
        self.inner.lock().unwrap().by_user.keys().copied().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(rx: &mut Rx) -> Vec<String> {
        let mut v = Vec::new();
        while let Ok(Outgoing::Text(t)) = rx.inner.try_recv() {
            rx.queued.fetch_sub(1, Ordering::Relaxed);
            v.push(t.to_string());
        }
        v
    }

    /// Events that happen while `ready` is built reach the client after it, in order;
    /// replies are not held (karar 0052 §B1).
    #[test]
    fn events_wait_for_ready() {
        let hub = Hub::default();
        let (tx, mut rx) = channel();
        let (tx2, mut rx2) = channel();
        let a = hub.register(tx);
        let b = hub.register(tx2);
        hub.authenticate(b, 7, 2, false);
        hub.authenticate(a, 7, 1, true);
        hub.send_conn(a, "reply");
        hub.send_user(7, "e1", None);
        hub.send_users(&[7, 8], "e2", None);
        hub.send_all("e3");
        assert_eq!(texts(&mut rx), ["reply"]);
        assert_eq!(texts(&mut rx2), ["e1", "e2", "e3"], "other connections are not held");
        hub.release(a, Some("ready"));
        hub.send_user(7, "e4", None);
        assert_eq!(texts(&mut rx), ["ready", "e1", "e2", "e3", "e4"]);
        // Logging out drops what waited; the next login holds again.
        hub.authenticate(a, 7, 3, true);
        hub.send_user(7, "e5", None);
        hub.unbind(a, false);
        hub.release(a, None);
        assert!(texts(&mut rx).is_empty());
    }

    /// A frame with a deferred text is rendered once per language: two people in one
    /// channel each get their own language (docs/COK-DIL.md §4).
    #[test]
    fn frames_per_language() {
        let hub = Hub::default();
        let (tx, mut rx) = channel();
        let (tx2, mut rx2) = channel();
        let (tx3, mut rx3) = channel();
        let a = hub.register(tx);
        let b = hub.register(tx2);
        let c = hub.register(tx3);
        hub.authenticate(a, 1, 1, false);
        hub.authenticate(b, 2, 2, false);
        hub.authenticate(c, 3, 3, false);
        hub.set_lang(b, crate::i18n::EN);
        let frame = serde_json::json!({"ev": "x", "d": {"text": crate::tx!("error.slow_down")}}).to_string();
        hub.send_users(&[1, 2, 3], &frame, None);
        let tr = crate::i18n::t(crate::i18n::TR, "error.slow_down", None);
        let en = crate::i18n::t(crate::i18n::EN, "error.slow_down", None);
        let get = |rx: &mut Rx| serde_json::from_str::<serde_json::Value>(&texts(rx)[0]).unwrap()["d"]["text"].clone();
        assert_eq!(get(&mut rx), tr.as_str());
        assert_eq!(get(&mut rx2), en.as_str());
        assert_eq!(get(&mut rx3), tr.as_str());
        // Frames without deferred texts are shared as they are.
        let f = crate::i18n::Frames::new("{\"ev\":\"y\"}");
        assert!(std::ptr::eq(f.get(crate::i18n::EN), f.get(crate::i18n::TR)));
    }

    /// `send_conns` (voice events to the people in a room) and `send_conn` (replies) render
    /// deferred texts in each connection's language too.
    #[test]
    fn send_conns_render() {
        let hub = Hub::default();
        let (tx, mut rx) = channel();
        let (tx2, mut rx2) = channel();
        let a = hub.register(tx);
        let b = hub.register(tx2);
        hub.authenticate(a, 1, 1, false);
        hub.authenticate(b, 2, 2, false);
        hub.release(a, None);
        hub.release(b, None);
        hub.set_lang(b, crate::i18n::EN);
        let frame = serde_json::json!({"ev": "x", "d": {"text": crate::tx!("error.slow_down")}}).to_string();
        hub.send_conns(&[a, b], &frame);
        hub.send_conn(b, &frame);
        let tr = crate::i18n::t(crate::i18n::TR, "error.slow_down", None);
        let en = crate::i18n::t(crate::i18n::EN, "error.slow_down", None);
        let all = |rx: &mut Rx| texts(rx).iter().map(|t| serde_json::from_str::<serde_json::Value>(t).unwrap()["d"]["text"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(all(&mut rx), [tr]);
        assert_eq!(all(&mut rx2), [en.clone(), en]);
    }

    /// The frames waiting for `ready` are bounded like the queue: past [`MAX_QUEUED`] the
    /// connection is closed instead of holding them all.
    #[tokio::test]
    async fn held_frames_are_bounded() {
        let hub = Hub::default();
        let (tx, mut rx) = channel();
        let id = hub.register(tx);
        hub.authenticate(id, 7, 1, true);
        let choked = rx.choked.clone();
        for _ in 0..MAX_QUEUED {
            hub.send_user(7, "e", None);
        }
        assert!(tokio::time::timeout(std::time::Duration::from_millis(20), choked.notified()).await.is_err());
        hub.send_user(7, "one too many", None);
        tokio::time::timeout(std::time::Duration::from_secs(1), choked.notified()).await.expect("choked");
        {
            let g = hub.inner.lock().unwrap();
            assert!(g.conns[&id].held.as_ref().unwrap().capacity() == 0, "what waited is let go");
        }
        hub.send_user(7, "more", None);
        hub.release(id, Some("ready"));
        assert!(texts(&mut rx).is_empty(), "a closing connection gets nothing more");
    }

    /// A connection that stops reading is cut off once its queue is full, instead of
    /// holding an unbounded amount of memory.
    #[tokio::test]
    async fn slow_reader_is_choked() {
        let hub = Hub::default();
        let (tx, mut rx) = channel();
        let id = hub.register(tx);
        for _ in 0..MAX_QUEUED {
            hub.send_conn(id, "x");
        }
        let choked = rx.choked.clone();
        // Not yet: the queue is exactly full.
        assert!(tokio::time::timeout(std::time::Duration::from_millis(20), choked.notified()).await.is_err());
        hub.send_conn(id, "one too many");
        tokio::time::timeout(std::time::Duration::from_secs(1), choked.notified()).await.expect("choked");
        // Reading frees room again.
        assert!(matches!(rx.recv().await, Some(Outgoing::Text(_))));
        assert_eq!(rx.queued.load(Ordering::Relaxed), MAX_QUEUED - 1);
    }
}
