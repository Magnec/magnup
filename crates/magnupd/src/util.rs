//! Small helpers: time, tokens, codes, validation.

use rand::Rng;
use sha2::{Digest, Sha256};

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 32 random bytes, URL-safe base64 (43 chars).
pub fn new_token() -> String {
    use base64::Engine;
    let bytes: [u8; 32] = rand::rng().random();
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

pub fn sha256_hex(s: &str) -> String {
    let mut h = Sha256::new();
    h.update(s.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

pub fn sha256_hex_bytes(b: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(b);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Six digits, e.g. "048215".
pub fn new_code() -> String {
    format!("{:06}", rand::rng().random_range(0..1_000_000))
}

/// Invite codes: 10 characters without look-alikes (no 0/O/1/I/L).
pub fn new_invite_code() -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";
    let mut rng = rand::rng();
    (0..10).map(|_| ALPHABET[rng.random_range(0..ALPHABET.len())] as char).collect()
}

/// 3–24 of letters, digits, `_`, `-`, `.`; starts with a letter or digit.
pub fn valid_username(u: &str) -> bool {
    let len = u.chars().count();
    (3..=24).contains(&len)
        && u.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && u.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// `#` + 1–32 of letters (any script), digits, `_`, `-`, `.`.
pub fn valid_channel(name: &str) -> bool {
    let Some(rest) = name.strip_prefix('#') else { return false };
    let len = rest.chars().count();
    (1..=32).contains(&len) && rest.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

pub fn valid_email(e: &str) -> bool {
    let e = e.trim();
    let Some((local, domain)) = e.split_once('@') else { return false };
    !local.is_empty() && domain.contains('.') && !domain.starts_with('.') && !e.contains(char::is_whitespace) && e.len() <= 254
}

/// The client's address: the connection's peer, or, when the peer is this machine or a
/// private network (a reverse proxy), the address the proxy saw (`X-Forwarded-For`,
/// else `X-Real-IP`).
///
/// `X-Forwarded-For` is read from the right: a proxy appends the address it saw (nginx's
/// `$proxy_add_x_forwarded_for`), so whatever the client wrote itself stands on the left.
/// The rightmost address that is not local or private is taken (proxies on this machine or
/// network are skipped); if all are, the rightmost one. Taking the leftmost one let anyone
/// pick their address with a header and dodge the per-address login limits.
pub fn client_ip(headers: &axum::http::HeaderMap, ext: &axum::http::Extensions) -> Option<String> {
    let local = |ip: std::net::IpAddr| match ip {
        std::net::IpAddr::V4(v) => v.is_loopback() || v.is_private() || v.is_link_local() || v.is_unspecified(),
        std::net::IpAddr::V6(v) => v.is_loopback() || v.is_unspecified() || (v.segments()[0] & 0xfe00) == 0xfc00 || (v.segments()[0] & 0xffc0) == 0xfe80,
    };
    let peer = ext.get::<axum::extract::ConnectInfo<std::net::SocketAddr>>().map(|c| c.0.ip());
    let proxied = peer.is_none_or(|ip| match ip {
        std::net::IpAddr::V4(v) => v.is_loopback() || v.is_private(),
        std::net::IpAddr::V6(v) => v.is_loopback(),
    });
    if proxied {
        let hops: Vec<std::net::IpAddr> = headers
            .get_all("x-forwarded-for")
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(','))
            .filter_map(|v| v.trim().parse().ok())
            .collect();
        let fwd = hops
            .iter()
            .rev()
            .find(|ip| !local(**ip))
            .or(hops.last())
            .copied()
            .or_else(|| headers.get("x-real-ip").and_then(|v| v.to_str().ok()).and_then(|v| v.trim().parse().ok()));
        if let Some(ip) = fwd {
            return Some(ip.to_string());
        }
    }
    peer.map(|ip| ip.to_string())
}

/// The part of a client address that per-address limits count by: an IPv4 address as it
/// is (also when written IPv4-mapped, `::ffff:a.b.c.d`), an IPv6 address by its /64
/// network, which one host or one customer line normally holds whole. Anything that does
/// not parse is used as given.
pub fn addr_key(ip: &str) -> String {
    match ip.trim().parse::<std::net::IpAddr>() {
        Ok(a) => match addr_net(a) {
            std::net::IpAddr::V6(v) => {
                let s = v.segments();
                format!("{:x}:{:x}:{:x}:{:x}::/64", s[0], s[1], s[2], s[3])
            }
            v4 => v4.to_string(),
        },
        Err(_) => ip.to_string(),
    }
}

/// [`addr_key`] for an address already parsed: IPv4 (and IPv4-mapped) as the IPv4
/// address, IPv6 as the first address of its /64.
pub fn addr_net(ip: std::net::IpAddr) -> std::net::IpAddr {
    match ip {
        std::net::IpAddr::V6(v) => match v.to_ipv4_mapped() {
            Some(v4) => std::net::IpAddr::V4(v4),
            None => {
                let s = v.segments();
                std::net::IpAddr::V6(std::net::Ipv6Addr::new(s[0], s[1], s[2], s[3], 0, 0, 0, 0))
            }
        },
        v4 => v4,
    }
}

/// A small per-address limit for unauthenticated HTTP endpoints (directory registration,
/// passkey login start): at most `max` calls per address ([`addr_key`]) in `window_ms`.
/// Kept in memory; the table is swept at most once a second and never grows past a cap.
pub fn ip_allow(bucket: &str, ip: &str, max: usize, window_ms: i64) -> bool {
    use std::collections::HashMap;
    use std::sync::Mutex;
    type Hits = HashMap<(String, String), Vec<i64>>;
    const SWEEP_AT: usize = 20_000;
    const CAP: usize = 50_000;
    static HITS: Mutex<Option<(Hits, i64)>> = Mutex::new(None);
    let now = now_ms();
    let mut g = HITS.lock().unwrap();
    let (map, swept) = g.get_or_insert_with(|| (HashMap::new(), 0));
    if map.len() > SWEEP_AT && now - *swept > 1_000 {
        *swept = now;
        map.retain(|_, v| v.last().is_some_and(|t| *t > now - window_ms));
        if map.len() > CAP {
            // Only under a flood from tens of thousands of networks: start over.
            map.clear();
        }
    }
    let v = map.entry((bucket.to_string(), addr_key(ip))).or_default();
    v.retain(|t| *t > now - window_ms);
    if v.len() >= max {
        return false;
    }
    v.push(now);
    true
}

/// Compares two secrets in time that depends only on their lengths, not on where they
/// first differ.
pub fn ct_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Counts failures (wrong passwords, wrong codes) per key in a sliding window, so a key
/// with too many recent failures can be refused before any more guesses are checked.
/// Kept in memory, per server.
#[derive(Default)]
pub struct Throttle {
    hits: std::sync::Mutex<std::collections::HashMap<String, Vec<i64>>>,
}

impl Throttle {
    /// Has `key` failed `max` times or more in the last `window_ms`?
    pub fn blocked(&self, key: &str, max: usize, window_ms: i64) -> bool {
        let now = now_ms();
        let mut g = self.hits.lock().unwrap();
        match g.get_mut(key) {
            Some(v) => {
                v.retain(|t| *t > now - window_ms);
                v.len() >= max
            }
            None => false,
        }
    }

    /// Checks and counts in one step: refuses (None) when `key` already has `max` failures in
    /// `window_ms`, otherwise records a failure now and returns its time. A caller whose
    /// attempt turns out right takes it back with [`Throttle::forgive`]. Attempts checked in
    /// parallel are thus all counted before any slow check finishes.
    pub fn reserve(&self, key: &str, max: usize, window_ms: i64) -> Option<i64> {
        let now = now_ms();
        let mut g = self.hits.lock().unwrap();
        if let Some(v) = g.get_mut(key) {
            v.retain(|t| *t > now - window_ms);
            if v.len() >= max {
                return None;
            }
        }
        Self::record(&mut g, key, now);
        Some(now)
    }

    /// Takes back one failure that [`Throttle::reserve`] recorded at `at`.
    pub fn forgive(&self, key: &str, at: i64) {
        let mut g = self.hits.lock().unwrap();
        if let Some(v) = g.get_mut(key) {
            if let Some(i) = v.iter().rposition(|t| *t == at) {
                v.remove(i);
            }
        }
    }

    /// Records one failure of `key`.
    pub fn fail(&self, key: &str) {
        let now = now_ms();
        let mut g = self.hits.lock().unwrap();
        Self::record(&mut g, key, now);
    }

    fn record(g: &mut std::collections::HashMap<String, Vec<i64>>, key: &str, now: i64) {
        if g.len() > 50_000 {
            // Nothing is kept longer than a day.
            g.retain(|_, v| v.last().is_some_and(|t| *t > now - 86_400_000));
        }
        let v = g.entry(key.to_string()).or_default();
        v.push(now);
        if v.len() > 1000 {
            v.drain(..500);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// IPv6 addresses count by their /64, IPv4-mapped ones as the IPv4 address.
    #[test]
    fn addresses_count_by_network() {
        assert_eq!(addr_key("203.0.113.7"), "203.0.113.7");
        assert_eq!(addr_key("::ffff:203.0.113.7"), "203.0.113.7");
        assert_eq!(addr_key("2001:db8:1:2:aaaa::1"), addr_key("2001:db8:1:2:bbbb:cccc:dddd:eeee"));
        assert_ne!(addr_key("2001:db8:1:2::1"), addr_key("2001:db8:1:3::1"));
        assert_eq!(addr_key("bozuk"), "bozuk");
        // ip_allow shares one budget across the /64.
        for i in 0..3 {
            assert!(ip_allow("test-net", &format!("2001:db8:9:9::{i}"), 3, 60_000));
        }
        assert!(!ip_allow("test-net", "2001:db8:9:9:ffff::1", 3, 60_000));
    }

    /// Reserving counts at once; a right attempt is taken back.
    #[test]
    fn throttle_reserve_is_atomic() {
        let t = Throttle::default();
        let a = t.reserve("k", 2, 60_000).expect("first");
        let _b = t.reserve("k", 2, 60_000).expect("second");
        assert!(t.reserve("k", 2, 60_000).is_none(), "two in flight fill the budget");
        t.forgive("k", a);
        assert!(t.reserve("k", 2, 60_000).is_some());
        assert!(t.blocked("k", 2, 60_000));
    }

    /// One IPv6 /64 is one address for the limits; IPv4-mapped addresses are their IPv4.
    #[test]
    fn ip_allow_groups_ipv6_by_64() {
        assert_eq!(addr_key("2001:db8:1:2:aaaa::1"), "2001:db8:1:2::/64");
        assert_eq!(addr_key("::ffff:203.0.113.9"), "203.0.113.9");
        assert_eq!(addr_key("203.0.113.9"), "203.0.113.9");
        assert!(ip_allow("test-64", "2001:db8:5:6::1", 2, 60_000));
        assert!(ip_allow("test-64", "2001:db8:5:6::2", 2, 60_000));
        assert!(!ip_allow("test-64", "2001:db8:5:6:ffff::3", 2, 60_000), "another /128 of the same /64");
        assert!(ip_allow("test-64", "2001:db8:5:7::1", 2, 60_000));
    }

    /// The address a proxy appended counts, not one the client wrote in front of it.
    #[test]
    fn forwarded_for_is_read_from_the_right() {
        let ip = |values: &[&str]| {
            let mut h = axum::http::HeaderMap::new();
            for v in values {
                h.append("x-forwarded-for", v.parse().unwrap());
            }
            client_ip(&h, &axum::http::Extensions::new())
        };
        assert_eq!(ip(&["203.0.113.7"]).as_deref(), Some("203.0.113.7"));
        assert_eq!(ip(&["1.2.3.4, 203.0.113.7"]).as_deref(), Some("203.0.113.7"), "spoofed entry on the left");
        assert_eq!(ip(&["1.2.3.4", "203.0.113.7"]).as_deref(), Some("203.0.113.7"), "two header lines");
        assert_eq!(ip(&["203.0.113.7, 10.0.0.2, 127.0.0.1"]).as_deref(), Some("203.0.113.7"), "inner proxies skipped");
        assert_eq!(ip(&["10.1.1.1, 192.168.1.5"]).as_deref(), Some("192.168.1.5"), "all private: the rightmost");
        assert_eq!(ip(&["bozuk, 203.0.113.9"]).as_deref(), Some("203.0.113.9"));
        let mut h = axum::http::HeaderMap::new();
        h.insert("x-real-ip", "198.51.100.4".parse().unwrap());
        assert_eq!(client_ip(&h, &axum::http::Extensions::new()).as_deref(), Some("198.51.100.4"));
    }

    #[test]
    fn ipv6_counts_per_64() {
        assert_eq!(addr_key("2001:db8:1:2:3:4:5:6"), addr_key("2001:db8:1:2:ffff::1"));
        assert_ne!(addr_key("2001:db8:1:2::1"), addr_key("2001:db8:1:3::1"));
        assert_eq!(addr_key("203.0.113.7"), "203.0.113.7");
        assert_eq!(addr_key("::ffff:203.0.113.7"), "203.0.113.7");
        assert_eq!(addr_key(""), "");
    }

    #[test]
    fn constant_time_compare_and_throttle() {
        assert!(ct_eq("abc", "abc"));
        assert!(!ct_eq("abc", "abd"));
        assert!(!ct_eq("abc", "abcd"));
        assert!(ct_eq("", ""));
        let t = Throttle::default();
        assert!(!t.blocked("k", 2, 60_000));
        t.fail("k");
        assert!(!t.blocked("k", 2, 60_000));
        t.fail("k");
        assert!(t.blocked("k", 2, 60_000));
        assert!(!t.blocked("other", 2, 60_000));
        // Failures older than the window do not count.
        assert!(!t.blocked("k", 2, 0));
    }

    #[test]
    fn validation() {
        assert!(valid_username("Mavis_34"));
        assert!(!valid_username("ab"));
        assert!(!valid_username("_ali"));
        assert!(!valid_username("ümit"));
        assert!(valid_channel("#genel"));
        assert!(valid_channel("#türkçe-sohbet"));
        assert!(!valid_channel("genel"));
        assert!(!valid_channel("#a b"));
        assert!(valid_email("a@b.co"));
        assert!(!valid_email("a@b"));
        assert_eq!(new_code().len(), 6);
        assert_eq!(new_token().len(), 43);
        assert_eq!(new_invite_code().len(), 10);
    }
}

