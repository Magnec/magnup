//! Yakındakiler (karar 0051 §A): messaging with nearby people of the same Magnup server
//! when there is no internet. See docs/YAKINDAKILER.md and PROTOCOL.md §32.
//!
//! This module is shared by the Linux and Android apps (through `magnup-ffi`):
//!
//! - **identities**: for every Magnup account, the server's certificate for this device's
//!   nearby key, and the key itself (the app keeps it in the keyring and hands it over);
//! - **store** ([`store`]): the items this device carries, bounded;
//! - **sessions** ([`session`]): the sync conversation with one nearby device;
//! - **same Wi-Fi** ([`lan`]): UDP beacons for discovery and TCP for the conversation;
//!   the same TCP code serves Wi-Fi Direct once Android has formed the group;
//! - **other links**: Bluetooth runs in the Android code; its bytes pass through here as
//!   `link.open` / `link.data` / `link.close`, and what to send back comes out as `out`
//!   events.
//!
//! Events (JSON, `source: "Nearby"`): `item` (a new item for us to show), `peers` (who is
//! near), `out` (bytes for an Android link), `closed` (close an Android link).

pub mod lan;
pub mod session;
pub mod store;

use magnup_proto::nearby::{self as nb, Cert, Item};
use serde_json::{json, Value};
use session::{Framer, Hello, Peer, Session};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// The device-to-device handshake version (PROTOCOL.md §32.4).
pub const HANDSHAKE_V: i64 = 2;

/// The same value on both ends of a connection: a digest of both nonces in sorted order.
fn link_key(a: &str, b: &str) -> String {
    let (x, y) = if a <= b { (a, b) } else { (b, a) };
    let d = ring::digest::digest(&ring::digest::SHA256, format!("{x}\n{y}").as_bytes());
    nb::b64(&d.as_ref()[..12])
}

/// Default lifetime of a new item.
pub const DEFAULT_TTL_S: i64 = nb::MAX_TTL_S;

/// One account of this device on one Magnup server.
#[derive(Clone)]
pub struct Identity {
    pub server_name: String,
    pub cert: Cert,
    pub seed: Vec<u8>,
}

/// One connection to a nearby device.
pub struct Link {
    pub id: String,
    pub transport: String,
    pub since: i64,
    pub rssi: Mutex<Option<i32>>,
    pub sess: Mutex<Session>,
    framer: Mutex<Framer>,
    out: Box<dyn Fn(Vec<u8>) + Send + Sync>,
    close: Box<dyn Fn() + Send + Sync>,
}

impl Link {
    pub fn send(&self, frames: &[Value]) {
        for f in frames {
            (self.out)(session::encode(f));
        }
    }

    pub fn peer_node(&self) -> Option<String> {
        self.sess.lock().unwrap().peer.as_ref().map(|p| p.node.clone())
    }
}

pub struct Shared {
    pub node: String,
    pub store: Mutex<store::Store>,
    pub identities: Mutex<HashMap<String, Identity>>,
    pub links: Mutex<HashMap<String, Arc<Link>>>,
    emit: Box<dyn Fn(Value) + Send + Sync>,
    next: AtomicU64,
    lan: Mutex<Option<lan::Lan>>,
}

/// The Yakındakiler engine of this device.
#[derive(Clone)]
pub struct Nearby {
    pub shared: Arc<Shared>,
}

impl Nearby {
    /// `path`: the store file (None: in memory). `emit` receives events.
    pub fn new(path: Option<&std::path::Path>, emit: impl Fn(Value) + Send + Sync + 'static) -> Result<Nearby, String> {
        let store = store::Store::open(path).map_err(|e| e.to_string())?;
        Ok(Nearby {
            shared: Arc::new(Shared {
                node: nb::b64(&nb::random::<9>()),
                store: Mutex::new(store),
                identities: Mutex::new(HashMap::new()),
                links: Mutex::new(HashMap::new()),
                emit: Box::new(emit),
                next: AtomicU64::new(1),
                lan: Mutex::new(None),
            }),
        })
    }

    /// One command from the app (`magnup-ffi`: `{cmd: "nearby", op, p}`).
    pub fn call(&self, op: &str, p: &Value) -> Result<Value, String> {
        let sh = &self.shared;
        let now = now_ms();
        let st = |k: &str| p.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        match op {
            "identity" => {
                let cert: Cert = serde_json::from_value(p.get("cert").cloned().unwrap_or(Value::Null)).map_err(|e| format!("cert: {e}"))?;
                let seed = nb::unb64(&st("seed")).ok_or("seed")?;
                if !cert.valid() || nb::public_of(&seed).as_deref() != Some(cert.key.as_str()) {
                    return Err("sertifika ya da anahtar geçersiz".into());
                }
                let srv = cert.srv.clone();
                sh.identities.lock().unwrap().insert(srv.clone(), Identity { server_name: st("server_name"), cert, seed });
                Ok(json!({"srv": srv, "node": sh.node}))
            }
            "public_key" => {
                let seed = nb::unb64(&st("seed")).ok_or("seed")?;
                Ok(json!({"key": nb::public_of(&seed).ok_or("seed")?}))
            }
            "forget" => {
                sh.identities.lock().unwrap().remove(&st("srv"));
                Ok(json!({}))
            }
            "start" => {
                let cfg = lan::Config::from_json(p);
                let mut g = sh.lan.lock().unwrap();
                if let Some(old) = g.take() {
                    old.stop();
                }
                let l = lan::start(sh.clone(), cfg).map_err(|e| format!("ağ: {e}"))?;
                let r = json!({"port": l.port, "discovery_port": l.discovery_port, "node": sh.node});
                *g = Some(l);
                Ok(r)
            }
            "duty" => {
                if let Some(l) = sh.lan.lock().unwrap().as_ref() {
                    l.set_interval(p.get("interval_ms").and_then(Value::as_u64).unwrap_or(5000));
                }
                Ok(json!({}))
            }
            "stop" => {
                if let Some(l) = sh.lan.lock().unwrap().take() {
                    l.stop();
                }
                let all: Vec<Arc<Link>> = sh.links.lock().unwrap().values().cloned().collect();
                for l in all {
                    l.send(&[json!({"t": "bye"})]);
                    (l.close)();
                }
                sh.links.lock().unwrap().clear();
                sh.emit_peers();
                Ok(json!({}))
            }
            "connect" => {
                let addr: std::net::SocketAddr = st("addr").parse().map_err(|_| "addr")?;
                let transport = p.get("transport").and_then(Value::as_str).unwrap_or("wifi_direct").to_string();
                lan::connect(sh.clone(), addr, transport);
                Ok(json!({}))
            }
            "send" => {
                let srv = st("srv");
                let id = sh.identities.lock().unwrap().get(&srv).cloned().ok_or("Bu sunucu için Yakındakiler hazır değil")?;
                let kind = st("kind");
                let to = p.get("to").and_then(Value::as_i64);
                let ttl = p.get("ttl").and_then(Value::as_i64).unwrap_or(DEFAULT_TTL_S).clamp(nb::MIN_TTL_S, nb::MAX_TTL_S);
                let body = st("body");
                if id.cert.exp < now {
                    return Err("cert_expired".into());
                }
                let item = Item::sign(&id.seed, &id.cert, now, ttl, &kind, to, &body).ok_or("imzalanamadı")?;
                item.check(now).map_err(|e| e.as_str().to_string())?;
                sh.store.lock().unwrap().add(&item, true, now).map_err(|e| e.to_string())?;
                sh.broadcast(std::slice::from_ref(&item), None);
                Ok(json!({"item": item_json(&item, true, false)}))
            }
            "items" => {
                let srv = st("srv");
                let kind = p.get("kind").and_then(Value::as_str);
                let chat = match (p.get("me").and_then(Value::as_i64), p.get("peer").and_then(Value::as_i64)) {
                    (Some(a), Some(b)) => Some((a, b)),
                    _ => None,
                };
                let limit = p.get("limit").and_then(Value::as_i64).unwrap_or(200).clamp(1, 2000);
                let list = sh.store.lock().unwrap().list(&srv, kind, chat, limit).map_err(|e| e.to_string())?;
                Ok(json!({"items": list.iter().map(|(i, own, up)| item_json(i, *own, *up)).collect::<Vec<_>>()}))
            }
            "pending" => {
                let limit = p.get("limit").and_then(Value::as_i64).unwrap_or(100).clamp(1, 100);
                let list = sh.store.lock().unwrap().pending(&st("srv"), limit, now).map_err(|e| e.to_string())?;
                Ok(json!({"items": list}))
            }
            "failed" => {
                // The server answered `error` for these: try again later, newer ones first.
                let ids: Vec<String> = p.get("ids").and_then(Value::as_array).map(|a| a.iter().take(100).filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
                let n = sh.store.lock().unwrap().mark_failed(&ids, now).map_err(|e| e.to_string())?;
                Ok(json!({"marked": n}))
            }
            "uploaded" => {
                let ids: Vec<String> = p.get("ids").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
                let n = sh.store.lock().unwrap().mark_uploaded(&ids).map_err(|e| e.to_string())?;
                Ok(json!({"marked": n}))
            }
            "stats" => {
                let s = sh.store.lock().unwrap().stats(now).map_err(|e| e.to_string())?;
                Ok(json!({"stats": s, "node": sh.node, "lan": sh.lan.lock().unwrap().is_some()}))
            }
            "clear" => {
                let n = sh.store.lock().unwrap().clear(p.get("all").and_then(Value::as_bool).unwrap_or(false)).map_err(|e| e.to_string())?;
                Ok(json!({"deleted": n}))
            }
            "peers" => Ok(json!({"peers": sh.peers_json()})),
            "link.open" => {
                let id = st("link");
                let transport = p.get("transport").and_then(Value::as_str).unwrap_or("bluetooth").to_string();
                let sh2 = sh.clone();
                let id2 = id.clone();
                let sh3 = sh.clone();
                let id3 = id.clone();
                let link = sh.add_link(
                    id.clone(),
                    transport,
                    Box::new(move |bytes| (sh2.emit)(json!({"source": "Nearby", "type": "out", "link": id2, "data": base64_std(&bytes)}))),
                    Box::new(move || (sh3.emit)(json!({"source": "Nearby", "type": "closed", "link": id3}))),
                );
                *link.rssi.lock().unwrap() = p.get("rssi").and_then(Value::as_i64).map(|r| r as i32);
                Ok(json!({}))
            }
            "link.data" => {
                let id = st("link");
                let data = base64_decode(&st("data")).ok_or("data")?;
                let link = sh.links.lock().unwrap().get(&id).cloned().ok_or("link")?;
                sh.feed(&link, &data);
                Ok(json!({}))
            }
            "link.rssi" => {
                if let Some(l) = sh.links.lock().unwrap().get(&st("link")) {
                    *l.rssi.lock().unwrap() = p.get("rssi").and_then(Value::as_i64).map(|r| r as i32);
                }
                sh.emit_peers();
                Ok(json!({}))
            }
            "link.close" => {
                sh.remove_link(&st("link"));
                Ok(json!({}))
            }
            _ => Err(format!("bilinmeyen işlem: {op}")),
        }
    }
}

fn base64_std(b: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(b)
}

fn base64_decode(s: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.decode(s).ok()
}

/// An item as the app sees it.
pub fn item_json(i: &Item, own: bool, uploaded: bool) -> Value {
    json!({
        "id": i.id, "srv": i.cert.srv, "from": i.cert.uid, "name": i.cert.name, "ts": i.ts,
        "expires": i.expires(), "kind": i.kind, "to": i.to, "body": i.body, "hops": i.hops,
        "own": own, "uploaded": uploaded,
    })
}

impl Shared {
    pub fn emit(&self, v: Value) {
        (self.emit)(v)
    }

    pub(crate) fn add_link(self: &Arc<Self>, id: String, transport: String, out: Box<dyn Fn(Vec<u8>) + Send + Sync>, close: Box<dyn Fn() + Send + Sync>) -> Arc<Link> {
        let link = Arc::new(Link {
            id: id.clone(),
            transport,
            since: now_ms(),
            rssi: Mutex::new(None),
            sess: Mutex::new(Session { last_seen: now_ms(), ..Default::default() }),
            framer: Mutex::new(Framer::default()),
            out,
            close,
        });
        // The map's lock is let go before `close` runs (it may come back to the map).
        let old = self.links.lock().unwrap().insert(id, link.clone());
        if let Some(old) = old {
            (old.close)();
        }
        // The first frame carries no names: certificates go out only to a device that
        // proved it knows one of our servers (see `session`).
        let nonce = nb::b64(&nb::random::<16>());
        link.sess.lock().unwrap().nonce = nonce.clone();
        link.send(&[json!({"t": "hello", "v": HANDSHAKE_V, "node": self.node, "nonce": nonce, "tags": self.tags(now_ms())})]);
        link
    }

    /// The day's tags of our servers (beacons and `hello`).
    pub(crate) fn tags(&self, now: i64) -> Vec<String> {
        let day = nb::day_of(now);
        self.identities.lock().unwrap().keys().map(|s| nb::tag(s, day)).collect()
    }

    /// Our servers one of whose tags is among `tags`.
    pub(crate) fn servers_tagged(&self, tags: &[String], now: i64) -> Vec<String> {
        let mine: Vec<String> = self.identities.lock().unwrap().keys().cloned().collect();
        let mut out: Vec<String> = mine.into_iter().filter(|s| tags.iter().any(|t| nb::tag_matches(s, now, t))).collect();
        out.sort();
        out
    }

    pub(crate) fn new_link_id(&self, prefix: &str) -> String {
        format!("{prefix}-{}", self.next.fetch_add(1, Ordering::Relaxed))
    }

    pub(crate) fn remove_link(&self, id: &str) {
        let gone = self.links.lock().unwrap().remove(id);
        if let Some(l) = gone {
            (l.close)();
            self.emit_peers();
        }
    }

    /// Bytes from a link; frames are handled, a broken stream closes the link.
    pub(crate) fn feed(&self, link: &Arc<Link>, data: &[u8]) {
        let frames = link.framer.lock().unwrap().push(data);
        match frames {
            Ok(frames) => {
                for f in frames {
                    if !self.on_frame(link, &f) {
                        self.remove_link(&link.id);
                        return;
                    }
                }
            }
            Err(session::Broken) => self.remove_link(&link.id),
        }
    }

    /// Handles one frame. False: close the link.
    pub(crate) fn on_frame(&self, link: &Arc<Link>, f: &Value) -> bool {
        let now = now_ms();
        let t = f.get("t").and_then(Value::as_str).unwrap_or("");
        let mut replies = Vec::new();
        let mut fresh: Vec<Item> = Vec::new();
        let mut verified: Option<Peer> = None;
        {
            let mut s = link.sess.lock().unwrap();
            s.last_seen = now;
            match t {
                "hello" => {
                    // Step 1: claims only. Nothing here is trusted yet.
                    if s.hello.is_some() || f.get("v").and_then(Value::as_i64) != Some(HANDSHAKE_V) {
                        link.send(&[json!({"t": "bye"})]);
                        return false;
                    }
                    let node = f.get("node").and_then(Value::as_str).unwrap_or("").to_string();
                    let nonce = f.get("nonce").and_then(Value::as_str).unwrap_or("").to_string();
                    if node.is_empty() || node == self.node || node.len() > 32 || nb::unb64(&nonce).is_none_or(|n| n.len() != 16) {
                        return false;
                    }
                    let tags: Vec<String> =
                        f.get("tags").and_then(Value::as_array).map(|a| a.iter().take(32).filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
                    let candidates = self.servers_tagged(&tags, now);
                    if candidates.is_empty() {
                        // Not from any of our servers: ignored.
                        link.send(&[json!({"t": "bye"})]);
                        return false;
                    }
                    // Step 2: show that we know these servers' full ids (no names yet).
                    let p: Vec<String> = candidates.iter().map(|srv| nb::member_proof(srv, &self.node, &node, &nonce)).collect();
                    replies.push(json!({"t": "proof", "p": p}));
                    s.hello = Some(Hello { node, nonce, candidates });
                }
                "proof" => {
                    let Some(h) = s.hello.clone() else { return false };
                    if !s.proved.is_empty() {
                        return true;
                    }
                    let shown: Vec<&str> = f.get("p").and_then(Value::as_array).map(|a| a.iter().take(32).filter_map(Value::as_str).collect()).unwrap_or_default();
                    let proved: Vec<String> = h.candidates.iter().filter(|srv| shown.contains(&nb::member_proof(srv, &h.node, &self.node, &s.nonce).as_str())).cloned().collect();
                    if proved.is_empty() {
                        link.send(&[json!({"t": "bye"})]);
                        return false;
                    }
                    // Step 3: our certificates for the proven servers, each with a signature
                    // over this connection's nonces.
                    let ids = self.identities.lock().unwrap();
                    let mut certs = Vec::new();
                    let mut sigs = Vec::new();
                    for srv in &proved {
                        if let Some(id) = ids.get(srv) {
                            if let Some(sig) = nb::sign_hello(&id.seed, srv, &self.node, &h.node, &s.nonce, &h.nonce) {
                                certs.push(id.cert.clone());
                                sigs.push(sig);
                            }
                        }
                    }
                    drop(ids);
                    replies.push(json!({"t": "auth", "certs": certs, "sigs": sigs}));
                    s.proved = proved;
                }
                "auth" => {
                    let Some(h) = s.hello.clone() else { return false };
                    if s.peer.is_some() || s.proved.is_empty() {
                        return s.peer.is_some();
                    }
                    let certs = f.get("certs").and_then(Value::as_array).cloned().unwrap_or_default();
                    let sigs = f.get("sigs").and_then(Value::as_array).cloned().unwrap_or_default();
                    let mut users: Vec<Cert> = Vec::new();
                    for (c, sig) in certs.into_iter().zip(sigs).take(32) {
                        let (Ok(c), Some(sig)) = (serde_json::from_value::<Cert>(c), sig.as_str().map(str::to_string)) else { continue };
                        let ok = s.proved.contains(&c.srv)
                            && !users.iter().any(|u| u.srv == c.srv)
                            && c.valid()
                            && c.exp > now - nb::CLOCK_SKEW_MS
                            && nb::verify(&c.key, &nb::hello_bytes(&c.srv, &h.node, &self.node, &h.nonce, &s.nonce), &sig);
                        if ok {
                            users.push(c);
                        }
                    }
                    if users.is_empty() {
                        link.send(&[json!({"t": "bye"})]);
                        return false;
                    }
                    let mut shared: Vec<String> = users.iter().map(|c| c.srv.clone()).collect();
                    shared.sort();
                    shared.dedup();
                    let st = self.store.lock().unwrap();
                    for srv in &shared {
                        if let Ok((sum, n)) = st.digest(srv, now) {
                            replies.push(json!({"t": "inv", "srv": srv, "sum": sum, "n": n}));
                        }
                    }
                    drop(st);
                    let peer = Peer { node: h.node.clone(), users, shared, link_key: link_key(&s.nonce, &h.nonce) };
                    s.peer = Some(peer.clone());
                    verified = Some(peer);
                }
                "inv" => {
                    let srv = f.get("srv").and_then(Value::as_str).unwrap_or("");
                    if !s.shares(srv) {
                        return true;
                    }
                    let st = self.store.lock().unwrap();
                    let Ok((sum, _)) = st.digest(srv, now) else { return true };
                    if f.get("sum").and_then(Value::as_str) == Some(sum.as_str()) {
                        // Same items on both sides.
                        let ids = st.ids(srv, now).unwrap_or_default();
                        for id in ids {
                            s.learn(srv, &id);
                        }
                    } else {
                        let mut ids = st.ids(srv, now).unwrap_or_default();
                        ids.truncate(session::MAX_IDS);
                        replies.push(json!({"t": "ids", "srv": srv, "ids": ids}));
                    }
                }
                "ids" => {
                    let srv = f.get("srv").and_then(Value::as_str).unwrap_or("").to_string();
                    if !s.shares(&srv) {
                        return true;
                    }
                    let st = self.store.lock().unwrap();
                    let mine = st.ids(&srv, now).unwrap_or_default();
                    // Only ids we hold matter (they decide what we send); remembering any id
                    // a peer names would let it grow our memory without bound, frame by frame.
                    let held: std::collections::HashSet<&str> = mine.iter().map(String::as_str).collect();
                    for id in f.get("ids").and_then(Value::as_array).into_iter().flatten().take(session::MAX_IDS).filter_map(Value::as_str) {
                        if held.contains(id) {
                            s.learn(&srv, id);
                        }
                    }
                    let missing: Vec<Item> = mine.iter().filter(|id| !s.knows(&srv, id)).filter_map(|id| st.get(id).ok().flatten()).collect();
                    for chunk in missing.chunks(session::BATCH) {
                        for it in chunk {
                            s.learn(&srv, &it.id);
                        }
                        replies.push(json!({"t": "items", "list": chunk}));
                    }
                }
                "items" => {
                    let list = f.get("list").and_then(Value::as_array).cloned().unwrap_or_default();
                    if list.len() > session::BATCH * 2 || !s.count(list.len() as u32, now) {
                        return false;
                    }
                    let mut good = Vec::new();
                    for raw in list {
                        let Ok(mut it) = serde_json::from_value::<Item>(raw) else { continue };
                        if !s.shares(it.srv()) {
                            continue;
                        }
                        if !nb::id_ok(&it.id) {
                            continue;
                        }
                        s.learn(&it.cert.srv.clone(), &it.id);
                        it.hops = it.hops.saturating_add(1);
                        if it.check(now).is_err() {
                            continue;
                        }
                        good.push(it);
                    }
                    // Signatures are checked before the store is locked; the store then
                    // takes the whole frame at once.
                    if !good.is_empty() {
                        let st = self.store.lock().unwrap();
                        if let Ok(res) = st.add_many(&good, now) {
                            fresh = good.into_iter().zip(res).filter(|(_, r)| *r == store::Added::New).map(|(i, _)| i).collect();
                        }
                    }
                }
                "ping" => {}
                "bye" => return false,
                _ => {}
            }
        }
        if let Some(peer) = &verified {
            if !self.keep_link(link, peer) {
                link.send(&[json!({"t": "bye"})]);
                return false;
            }
        }
        link.send(&replies);
        if verified.is_some() {
            self.emit_peers();
        }
        if !fresh.is_empty() {
            for it in &fresh {
                self.emit(json!({"source": "Nearby", "type": "item", "item": item_json(it, false, false), "via": link.transport}));
            }
            self.broadcast(&fresh, Some(&link.id));
        }
        true
    }

    /// A second verified connection to the same device (two transports, or both dialled):
    /// both ends keep the connection with the smaller [`Peer::link_key`], so they agree
    /// without comparing clocks. "Same device" means the same node id **and** an account
    /// key that signed on both connections: a member who claims someone else's node id
    /// cannot make us drop the real one. False: drop `link`.
    fn keep_link(&self, link: &Arc<Link>, peer: &Peer) -> bool {
        let others: Vec<Arc<Link>> = self.links.lock().unwrap().values().filter(|l| l.id != link.id).cloned().collect();
        for o in others {
            let same = {
                let s = o.sess.lock().unwrap();
                s.peer.as_ref().filter(|p| p.node == peer.node && p.users.iter().any(|u| peer.users.iter().any(|v| v.key == u.key))).map(|p| p.link_key.clone())
            };
            let Some(other_key) = same else { continue };
            if other_key < peer.link_key {
                return false;
            }
            o.send(&[json!({"t": "bye"})]);
            self.remove_link(&o.id);
        }
        true
    }

    /// Sends new items to every connected device that shares their server and lacks them.
    pub(crate) fn broadcast(&self, items: &[Item], except: Option<&str>) {
        let links: Vec<Arc<Link>> = self.links.lock().unwrap().values().filter(|l| Some(l.id.as_str()) != except).cloned().collect();
        for l in links {
            let mut send = Vec::new();
            {
                let mut s = l.sess.lock().unwrap();
                for it in items {
                    if s.shares(it.srv()) && !s.knows(it.srv(), &it.id) {
                        s.learn(it.srv(), &it.id);
                        send.push(it.clone());
                    }
                }
            }
            for chunk in send.chunks(session::BATCH) {
                l.send(&[json!({"t": "items", "list": chunk})]);
            }
        }
    }

    pub fn peers_json(&self) -> Vec<Value> {
        let links: Vec<Arc<Link>> = self.links.lock().unwrap().values().cloned().collect();
        let mut out = Vec::new();
        for l in links {
            let s = l.sess.lock().unwrap();
            if let Some(p) = &s.peer {
                out.push(json!({
                    "link": l.id, "node": p.node, "transport": l.transport, "since": l.since,
                    "rssi": *l.rssi.lock().unwrap(),
                    "users": p.users.iter().map(|c| json!({"srv": c.srv, "id": c.uid, "name": c.name})).collect::<Vec<_>>(),
                }));
            }
        }
        out
    }

    pub fn emit_peers(&self) {
        self.emit(json!({"source": "Nearby", "type": "peers", "peers": self.peers_json()}));
    }
}

#[cfg(test)]
mod tests;
