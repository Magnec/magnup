//! Yakındakiler on the same Wi-Fi (and over Wi-Fi Direct): UDP beacons find devices, TCP
//! carries the conversation ([`super::session`]).
//!
//! Every few seconds (5 s on screen, 30 s in the background: `duty`) a beacon
//! `{"magnup-nearby": 2, "node", "port", "tags": [the day's tag of each server]}` (a tag is
//! an HMAC of the full server id and the UTC day, [`magnup_proto::nearby::tag`]: it does
//! not name the server to outsiders and changes daily) goes to the broadcast address and the multicast group 239.255.42.99, port 47474. A
//! device that hears a beacon of someone sharing a server dials them over TCP: the one
//! with the smaller node id dials; if nothing came after 12 seconds the other one dials
//! too (one side's beacons may not get through). No mDNS library: plain UDP works the same
//! on Linux and Android (where the app holds a multicast lock while Yakındakiler is on).

use super::{now_ms, Shared};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::{mpsc, watch};

pub const DISCOVERY_PORT: u16 = 47474;
pub const TCP_PORT: u16 = 47475;
pub const GROUP: Ipv4Addr = Ipv4Addr::new(239, 255, 42, 99);
const BEACON_V: i64 = 2;
const DIAL_ANYWAY_MS: i64 = 12_000;
const IDLE_MS: i64 = 90_000;
/// Incoming connections that have not finished the handshake yet, in all and per address.
const MAX_PENDING: usize = 16;
const MAX_PENDING_IP: usize = 2;
/// Dials started by beacons: at once, and in a minute.
const MAX_DIALS: usize = 8;
const DIALS_PER_MIN: usize = 20;

/// Incoming connections still in the handshake (anyone on the network can open them).
#[derive(Default)]
struct Pending {
    by_ip: HashMap<IpAddr, usize>,
    total: usize,
}

/// One admitted connection; frees its place when the handshake is done or it ends.
struct PendingGuard {
    p: Arc<Mutex<Pending>>,
    ip: IpAddr,
}

impl Drop for PendingGuard {
    fn drop(&mut self) {
        let mut g = self.p.lock().unwrap();
        g.total = g.total.saturating_sub(1);
        if let Some(n) = g.by_ip.get_mut(&self.ip) {
            *n -= 1;
            if *n == 0 {
                g.by_ip.remove(&self.ip);
            }
        }
    }
}

/// A place for a new incoming connection from `ip`, or None when too many are waiting.
fn admit(p: &Arc<Mutex<Pending>>, ip: IpAddr) -> Option<PendingGuard> {
    let mut g = p.lock().unwrap();
    let n = g.by_ip.get(&ip).copied().unwrap_or(0);
    if g.total >= MAX_PENDING || n >= MAX_PENDING_IP {
        return None;
    }
    g.total += 1;
    g.by_ip.insert(ip, n + 1);
    Some(PendingGuard { p: p.clone(), ip })
}

/// Where a beacon may make us dial: its sender's address, and only the nearby port or an
/// ephemeral one (the fallback when 47475 is taken), never a well-known service port.
fn dial_target(from: SocketAddr, port: u64) -> Option<SocketAddr> {
    let port = u16::try_from(port).ok()?;
    (port == TCP_PORT || port >= 32768).then(|| SocketAddr::new(from.ip(), port))
}

/// Dials started by beacons: one per device and per address at a time, a few at once and
/// a few a minute (beacons can be replayed or forged with made-up node ids).
#[derive(Default)]
struct Dials {
    nodes: HashSet<String>,
    ips: HashSet<IpAddr>,
    recent: VecDeque<i64>,
}

impl Dials {
    fn begin(&mut self, node: &str, ip: IpAddr, now: i64) -> bool {
        while self.recent.front().is_some_and(|t| now - *t > 60_000) {
            self.recent.pop_front();
        }
        if self.nodes.contains(node) || self.ips.contains(&ip) || self.nodes.len() >= MAX_DIALS || self.recent.len() >= DIALS_PER_MIN {
            return false;
        }
        self.nodes.insert(node.to_string());
        self.ips.insert(ip);
        self.recent.push_back(now);
        true
    }

    fn end(&mut self, node: &str, ip: IpAddr) {
        self.nodes.remove(node);
        self.ips.remove(&ip);
    }
}

pub struct Config {
    pub port: u16,
    pub discovery_port: u16,
    /// Also send beacons here (tests: two devices on one machine).
    pub targets: Vec<SocketAddr>,
    /// Broadcast and multicast beacons (off in tests).
    pub broadcast: bool,
    pub interval_ms: u64,
}

impl Config {
    pub fn from_json(p: &Value) -> Config {
        Config {
            port: p.get("port").and_then(Value::as_u64).map(|x| x as u16).unwrap_or(TCP_PORT),
            discovery_port: p.get("discovery_port").and_then(Value::as_u64).map(|x| x as u16).unwrap_or(DISCOVERY_PORT),
            targets: p.get("targets").and_then(Value::as_array).map(|a| a.iter().filter_map(|x| x.as_str()?.parse().ok()).collect()).unwrap_or_default(),
            broadcast: p.get("broadcast").and_then(Value::as_bool).unwrap_or(true),
            interval_ms: p.get("interval_ms").and_then(Value::as_u64).unwrap_or(5000).clamp(500, 120_000),
        }
    }
}

pub struct Lan {
    pub port: u16,
    pub discovery_port: u16,
    stop: watch::Sender<bool>,
    interval: Arc<AtomicU64>,
}

impl Lan {
    pub fn stop(&self) {
        let _ = self.stop.send(true);
    }

    pub fn set_interval(&self, ms: u64) {
        self.interval.store(ms.clamp(500, 120_000), Ordering::Relaxed);
    }
}

fn bind_tcp(port: u16) -> std::io::Result<std::net::TcpListener> {
    let l = std::net::TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)).or_else(|_| std::net::TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)))?;
    l.set_nonblocking(true)?;
    Ok(l)
}

fn bind_udp(port: u16) -> std::io::Result<std::net::UdpSocket> {
    let u = std::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)).or_else(|_| std::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)))?;
    u.set_broadcast(true)?;
    let _ = u.join_multicast_v4(&GROUP, &Ipv4Addr::UNSPECIFIED);
    u.set_nonblocking(true)?;
    Ok(u)
}

/// Starts listening and beaconing. Must run inside a Tokio runtime.
pub fn start(sh: Arc<Shared>, cfg: Config) -> std::io::Result<Lan> {
    let tcp = TcpListener::from_std(bind_tcp(cfg.port)?)?;
    let udp = UdpSocket::from_std(bind_udp(cfg.discovery_port)?)?;
    let port = tcp.local_addr()?.port();
    let discovery_port = udp.local_addr()?.port();
    let (stop, stop_rx) = watch::channel(false);
    let interval = Arc::new(AtomicU64::new(cfg.interval_ms));

    let sh1 = sh.clone();
    let mut stop1 = stop_rx.clone();
    tokio::spawn(async move {
        let pending: Arc<Mutex<Pending>> = Default::default();
        loop {
            tokio::select! {
                _ = stop1.changed() => break,
                r = tcp.accept() => match r {
                    // Over the limit the connection is dropped at once.
                    Ok((stream, from)) => if let Some(guard) = admit(&pending, from.ip()) { run_tcp(sh1.clone(), stream, "lan".into(), stop1.clone(), Some(guard)); },
                    // Out of descriptors and the like: do not spin.
                    Err(_) => tokio::time::sleep(Duration::from_millis(200)).await,
                },
            }
        }
    });

    let sh2 = sh.clone();
    let mut stop2 = stop_rx.clone();
    let iv = interval.clone();
    let targets = cfg.targets.clone();
    let dport = cfg.discovery_port;
    let broadcast = cfg.broadcast;
    tokio::spawn(async move {
        let seen: Arc<Mutex<HashMap<String, i64>>> = Default::default();
        let dialing: Arc<Mutex<Dials>> = Default::default();
        let mut buf = [0u8; 2048];
        let mut next = tokio::time::Instant::now();
        loop {
            tokio::select! {
                _ = stop2.changed() => break,
                _ = tokio::time::sleep_until(next) => {
                    let beacon = beacon(&sh2, port);
                    if broadcast {
                        let _ = udp.send_to(&beacon, (Ipv4Addr::BROADCAST, dport)).await;
                        let _ = udp.send_to(&beacon, (GROUP, dport)).await;
                    }
                    for t in &targets {
                        let _ = udp.send_to(&beacon, t).await;
                    }
                    idle_check(&sh2);
                    next = tokio::time::Instant::now() + Duration::from_millis(iv.load(Ordering::Relaxed));
                }
                r = udp.recv_from(&mut buf) => {
                    let Ok((n, from)) = r else { continue };
                    let Ok(v) = serde_json::from_slice::<Value>(&buf[..n]) else { continue };
                    on_beacon(&sh2, &v, from, &seen, &dialing, &stop2);
                }
            }
        }
    });
    Ok(Lan { port, discovery_port, stop, interval })
}

fn beacon(sh: &Shared, port: u16) -> Vec<u8> {
    serde_json::to_vec(&json!({"magnup-nearby": BEACON_V, "node": sh.node, "port": port, "tags": sh.tags(now_ms())})).unwrap_or_default()
}

/// Closes links that went silent; pings the others.
fn idle_check(sh: &Arc<Shared>) {
    let now = now_ms();
    let links: Vec<_> = sh.links.lock().unwrap().values().cloned().collect();
    for l in links {
        let last = l.sess.lock().unwrap().last_seen;
        if now - last > IDLE_MS {
            sh.remove_link(&l.id);
        } else if now - last > 25_000 {
            l.send(&[json!({"t": "ping"})]);
        }
    }
}

fn linked(sh: &Shared, node: &str) -> bool {
    let links: Vec<_> = sh.links.lock().unwrap().values().cloned().collect();
    links.iter().any(|l| l.peer_node().as_deref() == Some(node))
}

fn on_beacon(sh: &Arc<Shared>, v: &Value, from: SocketAddr, seen: &Arc<Mutex<HashMap<String, i64>>>, dialing: &Arc<Mutex<Dials>>, stop: &watch::Receiver<bool>) {
    if v.get("magnup-nearby").and_then(Value::as_i64) != Some(BEACON_V) {
        return;
    }
    let node = v.get("node").and_then(Value::as_str).unwrap_or("").to_string();
    let Some(addr) = v.get("port").and_then(Value::as_u64).and_then(|p| dial_target(from, p)) else { return };
    if node.is_empty() || node == sh.node || node.len() > 32 {
        return;
    }
    let theirs: Vec<String> = v.get("tags").and_then(Value::as_array).map(|a| a.iter().take(32).filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
    let now = now_ms();
    if sh.servers_tagged(&theirs, now).is_empty() || linked(sh, &node) {
        return;
    }
    let first = {
        let mut g = seen.lock().unwrap();
        if g.len() > 1000 {
            // Beacons can be replayed with made-up node ids: forget old sightings.
            g.retain(|_, t| now - *t < DIAL_ANYWAY_MS * 10);
        }
        *g.entry(node.clone()).or_insert(now)
    };
    if sh.node > node && now - first < DIAL_ANYWAY_MS {
        return;
    }
    if !dialing.lock().unwrap().begin(&node, addr.ip(), now) {
        return;
    }
    let (sh, dialing, stop) = (sh.clone(), dialing.clone(), stop.clone());
    tokio::spawn(async move {
        if let Ok(Ok(stream)) = tokio::time::timeout(Duration::from_secs(5), TcpStream::connect(addr)).await {
            run_tcp(sh, stream, "lan".into(), stop, None);
        }
        // Allow another try after a while, if this one failed or ended.
        tokio::time::sleep(Duration::from_secs(3)).await;
        dialing.lock().unwrap().end(&node, addr.ip());
    });
}

/// Dials an address (Wi-Fi Direct: the group owner).
pub fn connect(sh: Arc<Shared>, addr: SocketAddr, transport: String) {
    let stop = sh.lan.lock().unwrap().as_ref().map(|l| l.stop.subscribe()).unwrap_or_else(|| watch::channel(false).1);
    tokio::spawn(async move {
        if let Ok(Ok(stream)) = tokio::time::timeout(Duration::from_secs(8), TcpStream::connect(addr)).await {
            run_tcp(sh, stream, transport, stop, None);
        }
    });
}

/// Runs one TCP connection as a link until it ends. `pending` (incoming connections) is
/// let go once the other device has proved who it is.
fn run_tcp(sh: Arc<Shared>, stream: TcpStream, transport: String, mut stop: watch::Receiver<bool>, mut pending: Option<PendingGuard>) {
    let _ = stream.set_nodelay(true);
    let (mut rd, mut wr) = stream.into_split();
    let (tx, mut rx) = mpsc::unbounded_channel::<Vec<u8>>();
    let (close_tx, mut close_rx) = watch::channel(false);
    let id = sh.new_link_id(&transport);
    let link = sh.add_link(
        id.clone(),
        transport,
        Box::new(move |bytes| {
            let _ = tx.send(bytes);
        }),
        Box::new(move || {
            let _ = close_tx.send(true);
        }),
    );
    let mut close_w = close_rx.clone();
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = close_w.changed() => {
                    // Flush what is queued (a last `bye`), then end.
                    while let Ok(b) = rx.try_recv() {
                        let _ = wr.write_all(&b).await;
                    }
                    break;
                }
                b = rx.recv() => match b {
                    Some(b) => if wr.write_all(&b).await.is_err() { break },
                    None => break,
                },
            }
        }
        let _ = wr.shutdown().await;
    });
    tokio::spawn(async move {
        let mut buf = vec![0u8; 16 * 1024];
        // No hello within 10 seconds: not a Magnup device.
        let hello_by = tokio::time::Instant::now() + Duration::from_secs(10);
        loop {
            let need_hello = link.sess.lock().unwrap().peer.is_none();
            if !need_hello {
                pending = None;
            }
            tokio::select! {
                _ = stop.changed() => break,
                _ = close_rx.changed() => break,
                _ = tokio::time::sleep_until(hello_by), if need_hello => break,
                r = rd.read(&mut buf) => match r {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        sh.feed(&link, &buf[..n]);
                        if !sh.links.lock().unwrap().contains_key(&id) {
                            break;
                        }
                    }
                },
            }
        }
        drop(pending);
        sh.remove_link(&id);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn incoming_handshakes_are_capped_in_all_and_per_address() {
        let p: Arc<Mutex<Pending>> = Default::default();
        let ip = |n: u8| IpAddr::V4(Ipv4Addr::new(192, 168, 1, n));
        let a1 = admit(&p, ip(1)).unwrap();
        let _a2 = admit(&p, ip(1)).unwrap();
        assert!(admit(&p, ip(1)).is_none(), "two per address");
        drop(a1);
        let _a3 = admit(&p, ip(1)).expect("a finished one frees its place");
        let mut held = Vec::new();
        for n in 2..=200 {
            if let Some(g) = admit(&p, ip(n)) {
                held.push(g);
            }
        }
        assert_eq!(held.len(), MAX_PENDING - 2);
        drop(held);
        assert_eq!(p.lock().unwrap().total, 2);
    }

    #[test]
    fn beacons_dial_only_nearby_ports_and_only_a_few_at_a_time() {
        let from: SocketAddr = "192.168.1.5:47474".parse().unwrap();
        assert_eq!(dial_target(from, TCP_PORT as u64), Some("192.168.1.5:47475".parse().unwrap()));
        assert!(dial_target(from, 40_000).is_some());
        for bad in [22, 80, 443, 3306, 8080, 0, 70_000] {
            assert_eq!(dial_target(from, bad), None, "port {bad}");
        }
        let mut d = Dials::default();
        let ip = |n: u8| IpAddr::V4(Ipv4Addr::new(10, 0, 0, n));
        assert!(d.begin("a", ip(1), 0));
        assert!(!d.begin("b", ip(1), 0), "one dial per address at a time");
        assert!(!d.begin("a", ip(2), 0), "one dial per device at a time");
        let mut n = 1;
        for i in 2..50 {
            n += d.begin(&format!("n{i}"), ip(i), 0) as usize;
        }
        assert_eq!(n, MAX_DIALS);
        for i in 1..50 {
            d.end(&format!("n{i}"), ip(i));
        }
        d.end("a", ip(1));
        let mut m = n;
        for i in 50..100 {
            m += d.begin(&format!("n{i}"), ip(i), 1000) as usize;
            d.end(&format!("n{i}"), ip(i));
        }
        assert_eq!(m, DIALS_PER_MIN, "a few a minute");
        assert!(d.begin("later", ip(200), 61_001), "the minute passes");
    }
}
