//! Web Push message encryption (RFC 8291, `aes128gcm`), for UnifiedPush endpoints
//! (karar 0040). The payload Magnup sends carries nothing, but some distributors only
//! accept encrypted bodies, and the phone's connector expects them.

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

#[cfg(test)]
mod tests {
    use super::*;
    use p256::SecretKey;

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
