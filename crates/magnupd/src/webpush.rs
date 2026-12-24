//! Web Push message encryption (RFC 8291, `aes128gcm`), for UnifiedPush endpoints
//! (karar 0040). The payload Magnup sends carries nothing, but some distributors only
//! accept encrypted bodies, and the phone's connector expects them.
//!
//! Since 4.2.3 also browsers (`kind: "webpush"`, docs/BILDIRIMLER-4-2-3.md): their push
//! services want the server identified by VAPID (RFC 8292), a P-256 key of this server
//! kept in the `settings` table; the browser subscribes to its public half.

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes128Gcm, Nonce};
use base64::Engine;
use hkdf::Hkdf;
use p256::ecdh::EphemeralSecret;
use p256::elliptic_curve::sec1::ToEncodedPoint;
use p256::PublicKey;
use rand::RngCore;
use sha2::Sha256;

fn unb64(s: &str) -> Option<Vec<u8>> {
    let s = s.trim().trim_end_matches('=');
    base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(s)
        .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(s))
        .ok()
}

/// Checks the phone's keys: a P-256 public key and a 16-byte auth secret, base64url.
pub fn keys_ok(p256dh: &str, auth: &str) -> bool {
    unb64(p256dh).is_some_and(|k| PublicKey::from_sec1_bytes(&k).is_ok()) && unb64(auth).is_some_and(|a| a.len() == 16)
}

/// Encrypts `plain` for the phone. Returns the request body (send it with
/// `Content-Encoding: aes128gcm`).
pub fn encrypt(p256dh: &str, auth: &str, plain: &[u8]) -> Option<Vec<u8>> {
    let ua_pub_bytes = unb64(p256dh)?;
    let ua_pub = PublicKey::from_sec1_bytes(&ua_pub_bytes).ok()?;
    let auth = unb64(auth)?;
    let mut rng = rand::rng();
    let secret = EphemeralSecret::random(&mut p256::elliptic_curve::rand_core::OsRng);
    let as_pub = secret.public_key().to_encoded_point(false);
    let shared = secret.diffie_hellman(&ua_pub);

    // IKM = HKDF(auth, ecdh, "WebPush: info\0" || ua_public || as_public)
    let mut info = b"WebPush: info\0".to_vec();
    info.extend_from_slice(ua_pub.to_encoded_point(false).as_bytes());
    info.extend_from_slice(as_pub.as_bytes());
    let mut ikm = [0u8; 32];
    Hkdf::<Sha256>::new(Some(&auth), shared.raw_secret_bytes()).expand(&info, &mut ikm).ok()?;

    let mut salt = [0u8; 16];
    rng.fill_bytes(&mut salt);
    let hk = Hkdf::<Sha256>::new(Some(&salt), &ikm);
    let mut cek = [0u8; 16];
    let mut nonce = [0u8; 12];
    hk.expand(b"Content-Encoding: aes128gcm\0", &mut cek).ok()?;
    hk.expand(b"Content-Encoding: nonce\0", &mut nonce).ok()?;

    let mut record = plain.to_vec();
    record.push(2); // last (and only) record
    let ct = Aes128Gcm::new_from_slice(&cek).ok()?.encrypt(Nonce::from_slice(&nonce), record.as_ref()).ok()?;

    let mut body = Vec::with_capacity(16 + 4 + 1 + 65 + ct.len());
    body.extend_from_slice(&salt);
    body.extend_from_slice(&4096u32.to_be_bytes());
    body.push(65);
    body.extend_from_slice(as_pub.as_bytes());
    body.extend_from_slice(&ct);
    Some(body)
}

fn b64(b: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b)
}

/// This server's VAPID key, made on first use and kept in `settings` (`vapid`).
pub fn vapid_key(c: &rusqlite::Connection) -> Option<p256::SecretKey> {
    use rusqlite::OptionalExtension;
    let _ = crate::settings::ensure_table(c);
    let stored: Option<String> = c.query_row("SELECT value FROM settings WHERE key = 'vapid'", [], |r| r.get(0)).optional().ok().flatten();
    if let Some(k) = stored.as_deref().and_then(unb64).and_then(|b| p256::SecretKey::from_slice(&b).ok()) {
        return Some(k);
    }
    let key = p256::SecretKey::random(&mut p256::elliptic_curve::rand_core::OsRng);
    c.execute("INSERT OR REPLACE INTO settings (key, value) VALUES ('vapid', ?1)", [b64(&key.to_bytes())]).ok()?;
    Some(key)
}

/// The public half as browsers want it (`applicationServerKey`): the uncompressed point,
/// unpadded base64url.
pub fn vapid_public(key: &p256::SecretKey) -> String {
    b64(key.public_key().to_encoded_point(false).as_bytes())
}

/// The `Authorization` header for a push to `endpoint` (RFC 8292): a JWT signed with ES256
/// for the push service's origin, valid 12 hours, naming this server as `sub`.
pub fn vapid_header(key: &p256::SecretKey, endpoint: &str, sub: &str, now_s: u64) -> Option<String> {
    use p256::ecdsa::signature::Signer;
    let u = reqwest::Url::parse(endpoint).ok()?;
    let aud = u.origin().ascii_serialization();
    let header = b64(br#"{"typ":"JWT","alg":"ES256"}"#);
    let claims = b64(serde_json::json!({"aud": aud, "exp": now_s + 12 * 3600, "sub": sub}).to_string().as_bytes());
    let input = format!("{header}.{claims}");
    let sig: p256::ecdsa::Signature = p256::ecdsa::SigningKey::from(key).sign(input.as_bytes());
    Some(format!("vapid t={input}.{}, k={}", b64(&sig.to_bytes()), vapid_public(key)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::SecretKey;

    #[test]
    fn vapid_jwt_verifies() {
        use p256::ecdsa::signature::Verifier;
        let key = SecretKey::random(&mut p256::elliptic_curve::rand_core::OsRng);
        let h = vapid_header(&key, "https://fcm.googleapis.com/fcm/send/abc:def", "https://chat.example.org", 1_000).unwrap();
        let rest = h.strip_prefix("vapid t=").unwrap();
        let (jwt, k) = rest.split_once(", k=").unwrap();
        assert_eq!(k, vapid_public(&key));
        assert_eq!(unb64(k).unwrap().len(), 65);
        let mut parts = jwt.split('.');
        let (hd, cl, sg) = (parts.next().unwrap(), parts.next().unwrap(), parts.next().unwrap());
        let claims: serde_json::Value = serde_json::from_slice(&unb64(cl).unwrap()).unwrap();
        assert_eq!(claims["aud"], "https://fcm.googleapis.com");
        assert_eq!(claims["exp"], 1_000 + 12 * 3600);
        assert_eq!(claims["sub"], "https://chat.example.org");
        let sig = p256::ecdsa::Signature::from_slice(&unb64(sg).unwrap()).unwrap();
        let vk = p256::ecdsa::VerifyingKey::from(key.public_key());
        vk.verify(format!("{hd}.{cl}").as_bytes(), &sig).unwrap();
    }

    #[test]
    fn vapid_key_is_kept() {
        let c = rusqlite::Connection::open_in_memory().unwrap();
        let a = vapid_key(&c).unwrap();
        let b = vapid_key(&c).unwrap();
        assert_eq!(vapid_public(&a), vapid_public(&b));
    }

    /// Decrypts as a phone would, to check the encryption round-trips.
    fn decrypt(ua: &SecretKey, auth: &[u8], body: &[u8]) -> Vec<u8> {
        let salt = &body[..16];
        let idlen = body[20] as usize;
        let as_pub = PublicKey::from_sec1_bytes(&body[21..21 + idlen]).unwrap();
        let ct = &body[21 + idlen..];
        let shared = p256::ecdh::diffie_hellman(ua.to_nonzero_scalar(), as_pub.as_affine());
        let mut info = b"WebPush: info\0".to_vec();
        info.extend_from_slice(ua.public_key().to_encoded_point(false).as_bytes());
        info.extend_from_slice(as_pub.to_encoded_point(false).as_bytes());
        let mut ikm = [0u8; 32];
        Hkdf::<Sha256>::new(Some(auth), shared.raw_secret_bytes()).expand(&info, &mut ikm).unwrap();
        let hk = Hkdf::<Sha256>::new(Some(salt), &ikm);
        let (mut cek, mut nonce) = ([0u8; 16], [0u8; 12]);
        hk.expand(b"Content-Encoding: aes128gcm\0", &mut cek).unwrap();
        hk.expand(b"Content-Encoding: nonce\0", &mut nonce).unwrap();
        let mut p = Aes128Gcm::new_from_slice(&cek).unwrap().decrypt(Nonce::from_slice(&nonce), ct).unwrap();
        assert_eq!(p.pop(), Some(2));
        p
    }

    #[test]
    fn round_trip() {
        let ua = SecretKey::random(&mut p256::elliptic_curve::rand_core::OsRng);
        let auth = [7u8; 16];
        let enc = |b: &[u8]| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b);
        let pk = enc(ua.public_key().to_encoded_point(false).as_bytes());
        assert!(keys_ok(&pk, &enc(&auth)));
        assert!(!keys_ok("abc", &enc(&auth)));
        let body = encrypt(&pk, &enc(&auth), b"magnup").unwrap();
        assert_eq!(decrypt(&ua, &auth, &body), b"magnup");
    }
}
