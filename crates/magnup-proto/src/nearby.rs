//! Yakındakiler (karar 0051 §A): signed items that travel between nearby devices of one
//! Magnup server without internet, and are handed to the server when someone gets online.
//!
//! Trust: the server has an Ed25519 key (its public half is the server id, `srv`). While
//! online, every device gets a **certificate** from its server: the server's signature over
//! (server, user id, user name, the device's nearby key, expiry). Every item is signed by
//! the device key. A peer that has seen the server's id once can therefore check, offline,
//! that an item comes from a member of that server and was not changed on the way. Only
//! `hops` (how many devices carried it) is not signed: carriers increase it.
//!
//! The signed bytes are plain text lines (no JSON canonicalisation), see [`Cert::bytes`] and
//! [`Item::bytes`]. Keys and signatures are base64url without padding. See PROTOCOL.md §32.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use ring::signature::{self, Ed25519KeyPair, KeyPair, UnparsedPublicKey};
use serde::{Deserialize, Serialize};

/// Longest time an item lives (72 hours).
pub const MAX_TTL_S: i64 = 72 * 3600;
/// Shortest time an item may ask to live.
pub const MIN_TTL_S: i64 = 60;
/// How many devices may carry an item before it stops travelling.
pub const MAX_HOPS: u32 = 16;
/// Largest body (bytes of the JSON text).
pub const MAX_BODY: usize = 4096;
/// How long a certificate is valid; apps renew it whenever they are online.
pub const CERT_DAYS: i64 = 30;
/// Clocks of phones without network may be off: items up to an hour "in the future" pass.
pub const CLOCK_SKEW_MS: i64 = 3_600_000;
/// Item kinds: the Yakındakiler room, a private (end-to-end encrypted) message, a
/// Güvendeyim answer.
pub const KINDS: &[&str] = &["room", "dm", "safe"];

pub fn b64(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn unb64(s: &str) -> Option<Vec<u8>> {
    URL_SAFE_NO_PAD.decode(s.trim_end_matches('=')).ok()
}

/// Random bytes from the operating system.
pub fn random<const N: usize>() -> [u8; N] {
    let mut out = [0u8; N];
    ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut out).expect("system randomness");
    out
}

/// A new item id: 16 random bytes, base64url (22 characters).
pub fn new_id() -> String {
    b64(&random::<16>())
}

/// Whether `id` looks like an item id.
pub fn id_ok(id: &str) -> bool {
    id.len() == 22 && unb64(id).is_some_and(|b| b.len() == 16)
}

/// The public key (base64url) of an Ed25519 key given by its 32-byte seed.
pub fn public_of(seed: &[u8]) -> Option<String> {
    let kp = Ed25519KeyPair::from_seed_unchecked(seed).ok()?;
    Some(b64(kp.public_key().as_ref()))
}

/// An Ed25519 signature (base64url) with the key of this 32-byte seed.
pub fn sign_with(seed: &[u8], msg: &[u8]) -> Option<String> {
    let kp = Ed25519KeyPair::from_seed_unchecked(seed).ok()?;
    Some(b64(kp.sign(msg).as_ref()))
}

/// Checks an Ed25519 signature; keys and signature in base64url.
pub fn verify(public: &str, msg: &[u8], sig: &str) -> bool {
    let (Some(k), Some(s)) = (unb64(public), unb64(sig)) else { return false };
    k.len() == 32 && s.len() == 64 && UnparsedPublicKey::new(&signature::ED25519, k).verify(msg, &s).is_ok()
}

/// One UTC day number (for [`tag`]).
pub fn day_of(ms: i64) -> i64 {
    ms.div_euclid(86_400_000)
}

fn hmac_b64(key: &[u8], msg: &[u8]) -> String {
    let k = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, key);
    b64(ring::hmac::sign(&k, msg).as_ref())
}

/// The short label of a server in beacons and the first `hello` (PROTOCOL.md §32.4): the
/// first 8 characters of HMAC-SHA-256(key = server id, `magnup-nearby-tag-v1\n{day}`). It
/// changes every UTC day and cannot be made, or tied to a server, without knowing the full
/// server id (which only members see); within one day it stays the same (linkable).
pub fn tag(srv: &str, day: i64) -> String {
    hmac_b64(srv.as_bytes(), format!("magnup-nearby-tag-v1\n{day}").as_bytes()).chars().take(8).collect()
}

/// Whether `t` is the tag of `srv` yesterday, today or tomorrow (clocks of phones without
/// network may be off by a day boundary).
pub fn tag_matches(srv: &str, now_ms: i64, t: &str) -> bool {
    let d = day_of(now_ms);
    (d - 1..=d + 1).any(|d| tag(srv, d) == t)
}

/// Proof that the sender knows the full server id (handshake step 2): HMAC-SHA-256(key =
/// server id, `magnup-nearby-member-v1\n{sender node}\n{receiver node}\n{receiver nonce}`).
pub fn member_proof(srv: &str, sender: &str, receiver: &str, receiver_nonce: &str) -> String {
    hmac_b64(srv.as_bytes(), format!("magnup-nearby-member-v1\n{sender}\n{receiver}\n{receiver_nonce}").as_bytes())
}

/// The bytes a device signs with its certificate's key to prove, on one connection, that it
/// holds the key (handshake step 3): both nodes and both nonces, so the signature cannot be
/// replayed on another connection or by another device.
pub fn hello_bytes(srv: &str, signer: &str, other: &str, signer_nonce: &str, other_nonce: &str) -> Vec<u8> {
    format!("magnup-nearby-hello-v1\n{srv}\n{signer}\n{other}\n{signer_nonce}\n{other_nonce}").into_bytes()
}

/// Signs [`hello_bytes`] with a device key.
pub fn sign_hello(seed: &[u8], srv: &str, signer: &str, other: &str, signer_nonce: &str, other_nonce: &str) -> Option<String> {
    sign_with(seed, &hello_bytes(srv, signer, other, signer_nonce, other_nonce))
}

/// The server's word that `key` is a nearby key of user `uid` (`name`) on server `srv`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cert {
    /// The server id: its public key.
    pub srv: String,
    pub uid: i64,
    pub name: String,
    /// The device's nearby key (Ed25519 public, base64url).
    pub key: String,
    /// When the key is the device's end-to-end encryption signing key: that device's id
    /// (the server checked it against `e2ee_devices`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub e2ee: Option<String>,
    /// Valid until (ms).
    pub exp: i64,
    pub sig: String,
}

impl Cert {
    pub fn bytes(srv: &str, uid: i64, name: &str, key: &str, e2ee: Option<&str>, exp: i64) -> Vec<u8> {
        format!("magnup-nearby-cert-v1\n{srv}\n{uid}\n{name}\n{key}\n{}\n{exp}", e2ee.unwrap_or("")).into_bytes()
    }

    /// Issued by the server with its key's seed.
    pub fn issue(server_seed: &[u8], uid: i64, name: &str, key: &str, e2ee: Option<&str>, exp: i64) -> Option<Cert> {
        let srv = public_of(server_seed)?;
        let sig = sign_with(server_seed, &Cert::bytes(&srv, uid, name, key, e2ee, exp))?;
        Some(Cert { srv, uid, name: name.into(), key: key.into(), e2ee: e2ee.map(str::to_string), exp, sig })
    }

    /// The server's signature holds and the fields are well formed.
    pub fn valid(&self) -> bool {
        !self.name.is_empty()
            && self.name.len() <= 64
            && !self.name.contains('\n')
            && self.e2ee.as_deref().is_none_or(|d| d.len() <= 64 && !d.contains('\n'))
            && unb64(&self.key).is_some_and(|k| k.len() == 32)
            && verify(&self.srv, &Cert::bytes(&self.srv, self.uid, &self.name, &self.key, self.e2ee.as_deref(), self.exp), &self.sig)
    }
}

/// One message, private message or Güvendeyim answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub cert: Cert,
    /// Created (ms, the author's clock).
    pub ts: i64,
    /// Lifetime in seconds.
    pub ttl: i64,
    pub kind: String,
    /// The recipient's user id (`dm` only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<i64>,
    /// JSON text; for `dm` it holds only ciphertext.
    pub body: String,
    pub sig: String,
    /// Devices that carried it so far (not signed).
    #[serde(default)]
    pub hops: u32,
}

/// Why an item was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reject {
    Format,
    Cert,
    Signature,
    Expired,
    Future,
    Hops,
}

impl Reject {
    pub fn as_str(self) -> &'static str {
        match self {
            Reject::Format => "format",
            Reject::Cert => "cert",
            Reject::Signature => "signature",
            Reject::Expired => "expired",
            Reject::Future => "future",
            Reject::Hops => "hops",
        }
    }
}

impl Item {
    #[allow(clippy::too_many_arguments)]
    pub fn bytes(id: &str, srv: &str, uid: i64, key: &str, ts: i64, ttl: i64, kind: &str, to: Option<i64>, body: &str) -> Vec<u8> {
        let to = to.map(|t| t.to_string()).unwrap_or_default();
        format!("magnup-nearby-item-v1\n{id}\n{srv}\n{uid}\n{key}\n{ts}\n{ttl}\n{kind}\n{to}\n{body}").into_bytes()
    }

    /// A new item signed with the device key (`seed`) that `cert` vouches for.
    pub fn sign(seed: &[u8], cert: &Cert, ts: i64, ttl: i64, kind: &str, to: Option<i64>, body: &str) -> Option<Item> {
        if public_of(seed)? != cert.key {
            return None;
        }
        let id = new_id();
        let sig = sign_with(seed, &Item::bytes(&id, &cert.srv, cert.uid, &cert.key, ts, ttl, kind, to, body))?;
        Some(Item { id, cert: cert.clone(), ts, ttl, kind: kind.into(), to, body: body.into(), sig, hops: 0 })
    }

    pub fn srv(&self) -> &str {
        &self.cert.srv
    }

    /// When it stops travelling (ms).
    pub fn expires(&self) -> i64 {
        self.ts.saturating_add(self.ttl.saturating_mul(1000))
    }

    /// Everything a carrier or the server checks before keeping an item.
    pub fn check(&self, now: i64) -> Result<(), Reject> {
        if !id_ok(&self.id)
            || !KINDS.contains(&self.kind.as_str())
            || self.body.len() > MAX_BODY
            || !(MIN_TTL_S..=MAX_TTL_S).contains(&self.ttl)
            || (self.kind == "dm") != self.to.is_some()
            || !serde_json::from_str::<serde_json::Value>(&self.body).is_ok_and(|v| v.is_object())
        {
            return Err(Reject::Format);
        }
        if self.hops > MAX_HOPS {
            return Err(Reject::Hops);
        }
        if !self.cert.valid() || self.cert.exp < self.ts {
            return Err(Reject::Cert);
        }
        let msg = Item::bytes(&self.id, &self.cert.srv, self.cert.uid, &self.cert.key, self.ts, self.ttl, &self.kind, self.to, &self.body);
        if !verify(&self.cert.key, &msg, &self.sig) {
            return Err(Reject::Signature);
        }
        if self.ts > now + CLOCK_SKEW_MS {
            return Err(Reject::Future);
        }
        if self.expires() < now {
            return Err(Reject::Expired);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cert(server: &[u8; 32], dev: &[u8; 32]) -> Cert {
        Cert::issue(server, 7, "Deniz", &public_of(dev).unwrap(), None, 2_000_000).unwrap()
    }

    #[test]
    fn sign_and_verify() {
        let (server, dev) = ([1u8; 32], [2u8; 32]);
        let c = cert(&server, &dev);
        assert!(c.valid());
        assert_eq!(c.srv, public_of(&server).unwrap());
        let it = Item::sign(&dev, &c, 1_000_000, 3600, "room", None, r#"{"t":"Merhaba"}"#).unwrap();
        assert!(id_ok(&it.id));
        assert_eq!(it.check(1_000_500), Ok(()));
        // Carriers may count hops; that is not signed.
        let mut hop = it.clone();
        hop.hops = 3;
        assert_eq!(hop.check(1_000_500), Ok(()));
        hop.hops = MAX_HOPS + 1;
        assert_eq!(hop.check(1_000_500), Err(Reject::Hops));
        // Any signed field changed: refused.
        let mut t = it.clone();
        t.body = r#"{"t":"Merhaba!"}"#.into();
        assert_eq!(t.check(1_000_500), Err(Reject::Signature));
        let mut t = it.clone();
        t.ts += 1;
        assert_eq!(t.check(1_000_500), Err(Reject::Signature));
        // Someone else's certificate with my signature.
        let mut t = it.clone();
        t.cert = Cert::issue(&server, 8, "Ece", &public_of(&[3u8; 32]).unwrap(), None, 2_000_000).unwrap();
        assert_eq!(t.check(1_000_500), Err(Reject::Signature));
        // A changed name breaks the server's signature.
        let mut t = it.clone();
        t.cert.name = "Kerem".into();
        assert_eq!(t.check(1_000_500), Err(Reject::Cert));
        // A certificate from another server key, claiming to be this server.
        let mut t = it.clone();
        let other = Cert::issue(&[9u8; 32], 7, "Deniz", &public_of(&dev).unwrap(), None, 2_000_000).unwrap();
        t.cert.sig = other.sig;
        assert_eq!(t.check(1_000_500), Err(Reject::Cert));
        // Signing with a key the certificate does not name is impossible.
        assert!(Item::sign(&[3u8; 32], &c, 1_000_000, 3600, "room", None, "{}").is_none());
    }

    #[test]
    fn handshake_helpers() {
        let srv = public_of(&[1u8; 32]).unwrap();
        let other = public_of(&[2u8; 32]).unwrap();
        let now = 1_766_300_000_000;
        let t = tag(&srv, day_of(now));
        assert_eq!(t.len(), 8);
        assert_ne!(t, tag(&srv, day_of(now) + 1), "changes every day");
        assert_ne!(t, tag(&other, day_of(now)));
        assert!(!srv.starts_with(&t), "not the server id's prefix");
        assert!(tag_matches(&srv, now + 86_400_000, &t) && tag_matches(&srv, now - 86_400_000, &t));
        assert!(!tag_matches(&srv, now + 2 * 86_400_000, &t));
        assert_ne!(member_proof(&srv, "a", "b", "n"), member_proof(&srv, "a", "b", "m"));
        assert_ne!(member_proof(&srv, "a", "b", "n"), member_proof(&other, "a", "b", "n"));
        let dev = [3u8; 32];
        let sig = sign_hello(&dev, &srv, "a", "b", "na", "nb").unwrap();
        assert!(verify(&public_of(&dev).unwrap(), &hello_bytes(&srv, "a", "b", "na", "nb"), &sig));
        assert!(!verify(&public_of(&dev).unwrap(), &hello_bytes(&srv, "b", "a", "nb", "na"), &sig));
    }

    #[test]
    fn limits() {
        let (server, dev) = ([1u8; 32], [2u8; 32]);
        let c = cert(&server, &dev);
        let it = Item::sign(&dev, &c, 1_000_000, 60, "room", None, "{}").unwrap();
        assert_eq!(it.check(1_000_000 + 61_000), Err(Reject::Expired));
        assert_eq!(it.check(1_000_000 - CLOCK_SKEW_MS - 1), Err(Reject::Future));
        // Created after the certificate ran out.
        let late = Item::sign(&dev, &c, 2_000_001, 3600, "room", None, "{}").unwrap();
        assert_eq!(late.check(2_000_002), Err(Reject::Cert));
        let long = Item::sign(&dev, &c, 1_000_000, MAX_TTL_S + 1, "room", None, "{}").unwrap();
        assert_eq!(long.check(1_000_000), Err(Reject::Format));
        let big = Item::sign(&dev, &c, 1_000_000, 60, "room", None, &format!(r#"{{"t":"{}"}}"#, "a".repeat(MAX_BODY))).unwrap();
        assert_eq!(big.check(1_000_000), Err(Reject::Format));
        let dm_no_to = Item::sign(&dev, &c, 1_000_000, 60, "dm", None, "{}").unwrap();
        assert_eq!(dm_no_to.check(1_000_000), Err(Reject::Format));
        let not_json = Item::sign(&dev, &c, 1_000_000, 60, "room", None, "merhaba").unwrap();
        assert_eq!(not_json.check(1_000_000), Err(Reject::Format));
        let bad_kind = Item::sign(&dev, &c, 1_000_000, 60, "spam", None, "{}").unwrap();
        assert_eq!(bad_kind.check(1_000_000), Err(Reject::Format));
        // JSON round trip keeps it valid.
        let back: Item = serde_json::from_str(&serde_json::to_string(&it).unwrap()).unwrap();
        assert_eq!(back.check(1_000_000), Ok(()));
    }
}
