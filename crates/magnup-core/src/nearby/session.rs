//! One Yakındakiler connection between two devices, whatever carries it (TCP on the same
//! Wi-Fi or over Wi-Fi Direct, a Bluetooth channel through the Android code).
//!
//! Frames are JSON objects, each preceded by its length (4 bytes, big endian), at most
//! [`MAX_FRAME`] bytes. The conversation (PROTOCOL.md §32.4):
//!
//! 1. both send `hello {v: 2, node, nonce, tags}`: a random node id, a fresh random nonce
//!    and the day's tags of their servers (no names, no certificates); a device with no tag
//!    of ours is dropped;
//! 2. both send `proof {p}`: for each server whose tag matched, an HMAC keyed with the full
//!    server id over both node ids and the other's nonce. Only members (who saw the full
//!    server id in their certificate) can make it; a device with no valid proof is dropped;
//! 3. only then both send `auth {certs, sigs}`: the certificates for the proven servers and,
//!    for each, a signature with the certificate's device key over both nonces and node ids
//!    ([`magnup_proto::nearby::hello_bytes`]). A replayed certificate cannot sign; only
//!    verified accounts enter the people list and give the link its node id;
//! 4. for every shared server both send `inv {srv, sum, n}`, a digest of the item ids they
//!    hold; when the digests differ, `ids {srv, ids}` follows;
//! 5. each sends `items {list}` with what the other lacks (50 per frame), and from then on
//!    every new item as it comes;
//! 6. `ping` every 30 seconds, `bye` to leave.

use magnup_proto::nearby::Cert;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

pub const MAX_FRAME: usize = 512 * 1024;
/// Items per `items` frame.
pub const BATCH: usize = 50;
/// Ids in one `ids` frame (the store holds at most 5000 anyway).
pub const MAX_IDS: usize = 5000;
/// Items one peer may hand us in ten minutes.
pub const MAX_RECEIVED: u32 = 3000;

/// Length-prefixed frame.
pub fn encode(v: &Value) -> Vec<u8> {
    let body = serde_json::to_vec(v).unwrap_or_default();
    let mut out = Vec::with_capacity(body.len() + 4);
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    out.extend_from_slice(&body);
    out
}

/// The byte stream is broken (a frame too large or not a JSON object): close the link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Broken;

/// Reassembles frames from a byte stream.
#[derive(Default)]
pub struct Framer {
    buf: Vec<u8>,
}

impl Framer {
    /// Adds bytes; returns the complete frames, or [`Broken`].
    pub fn push(&mut self, data: &[u8]) -> Result<Vec<Value>, Broken> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            if self.buf.len() < 4 {
                return Ok(out);
            }
            let len = u32::from_be_bytes([self.buf[0], self.buf[1], self.buf[2], self.buf[3]]) as usize;
            if len > MAX_FRAME {
                return Err(Broken);
            }
            if self.buf.len() < 4 + len {
                return Ok(out);
            }
            let v: Value = serde_json::from_slice(&self.buf[4..4 + len]).map_err(|_| Broken)?;
            self.buf.drain(..4 + len);
            if !v.is_object() {
                return Err(Broken);
            }
            out.push(v);
        }
    }
}

/// What we learned about the other device (after the handshake).
#[derive(Debug, Clone)]
pub struct Peer {
    pub node: String,
    /// Its accounts on servers we share, with valid certificates whose keys signed this
    /// connection's nonces.
    pub users: Vec<Cert>,
    pub shared: Vec<String>,
    /// The same on both ends of this connection (from both nonces): with two connections
    /// to one device, both ends keep the one with the smaller key.
    pub link_key: String,
}

/// The other device's first frame (claims, not yet proven).
#[derive(Debug, Clone)]
pub struct Hello {
    pub node: String,
    pub nonce: String,
    /// Our servers whose tag it showed.
    pub candidates: Vec<String>,
}

#[derive(Default)]
pub struct Session {
    pub peer: Option<Peer>,
    /// Our nonce on this connection.
    pub nonce: String,
    pub hello: Option<Hello>,
    /// Servers the other device proved it knows (we sent our certificates for these).
    pub proved: Vec<String>,
    /// Item ids the other device has, per server.
    pub known: HashMap<String, HashSet<String>>,
    pub received: u32,
    pub window: i64,
    pub last_seen: i64,
}

impl Session {
    pub fn shares(&self, srv: &str) -> bool {
        self.peer.as_ref().is_some_and(|p| p.shared.iter().any(|s| s == srv))
    }

    pub fn knows(&self, srv: &str, id: &str) -> bool {
        self.known.get(srv).is_some_and(|k| k.contains(id))
    }

    pub fn learn(&mut self, srv: &str, id: &str) {
        self.known.entry(srv.to_string()).or_default().insert(id.to_string());
    }

    /// Counts received items; false once the peer sends too many.
    pub fn count(&mut self, n: u32, now: i64) -> bool {
        if now - self.window > 600_000 {
            self.window = now;
            self.received = 0;
        }
        self.received += n;
        self.received <= MAX_RECEIVED
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn framing() {
        let a = encode(&json!({"t": "hello", "node": "x"}));
        let b = encode(&json!({"t": "bye"}));
        let mut all = a.clone();
        all.extend_from_slice(&b);
        let mut f = Framer::default();
        // Byte by byte, as a Bluetooth channel may deliver it.
        let mut got = Vec::new();
        for byte in &all {
            got.extend(f.push(&[*byte]).unwrap());
        }
        assert_eq!(got, vec![json!({"t": "hello", "node": "x"}), json!({"t": "bye"})]);
        let mut f = Framer::default();
        assert!(f.push(&((MAX_FRAME as u32 + 1).to_be_bytes())).is_err());
        let mut f = Framer::default();
        let mut junk = 3u32.to_be_bytes().to_vec();
        junk.extend_from_slice(b"abc");
        assert!(f.push(&junk).is_err());
    }
}
