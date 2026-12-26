//! Channel secrets of the support centre (5.0, karar 0062 rule 3, docs/OMNICHANNEL.md §11):
//! a bot token, mail passwords. Sealed with AES-256-GCM under a key of their own
//! (`<data_dir>/support.key`, 32 random bytes, readable by the server's user only) and bound
//! to their inbox's id, so a sealed value copied onto another inbox does not open. Apps never
//! get them; magnup-omni gets them over the internal API to run the channel.

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use rand::RngCore;
use serde_json::Value;
use std::path::Path;

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::URL_SAFE_NO_PAD;

/// The key, made on first use. An unreadable or malformed file is an error (never
/// silently replaced: that would make every sealed secret unreadable).
pub fn key(data_dir: &Path) -> std::io::Result<[u8; 32]> {
    let path = data_dir.join("support.key");
    match std::fs::read(&path) {
        Ok(b) if b.len() == 32 => {
            let mut k = [0u8; 32];
            k.copy_from_slice(&b);
            Ok(k)
        }
        Ok(_) => Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "support.key must be 32 bytes")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let mut k = [0u8; 32];
            rand::rng().fill_bytes(&mut k);
            write_private(&path, &k)?;
            Ok(k)
        }
        Err(e) => Err(e),
    }
}

fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let mut f = o.open(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}

fn inbox_owner(inbox: i64) -> String {
    format!("magnup-support-inbox:{inbox}")
}

/// An inbox's secrets, sealed.
pub fn seal(key: &[u8; 32], inbox: i64, secrets: &Value) -> String {
    seal_as(key, &inbox_owner(inbox), secrets)
}

/// The secrets, or None when they do not open (another inbox's, another key, damaged).
pub fn open(key: &[u8; 32], inbox: i64, sealed: &str) -> Option<Value> {
    open_as(key, &inbox_owner(inbox), sealed)
}

/// `base64url(nonce ‖ ciphertext)`, bound to `owner` (what the secret belongs to).
pub fn seal_as(key: &[u8; 32], owner: &str, secrets: &Value) -> String {
    let cipher = Aes256Gcm::new(key.into());
    let mut nonce = [0u8; 12];
    rand::rng().fill_bytes(&mut nonce);
    let plain = secrets.to_string();
    let ct = cipher.encrypt(Nonce::from_slice(&nonce), Payload { msg: plain.as_bytes(), aad: owner.as_bytes() }).expect("AES-GCM encryption cannot fail");
    let mut out = nonce.to_vec();
    out.extend_from_slice(&ct);
    B64.encode(out)
}

/// What [`seal_as`] sealed for the same `owner`, or None.
pub fn open_as(key: &[u8; 32], owner: &str, sealed: &str) -> Option<Value> {
    let raw = B64.decode(sealed).ok()?;
    if raw.len() < 12 + 16 {
        return None;
    }
    let (nonce, ct) = raw.split_at(12);
    let plain = Aes256Gcm::new(key.into()).decrypt(Nonce::from_slice(nonce), Payload { msg: ct, aad: owner.as_bytes() }).ok()?;
    serde_json::from_slice(&plain).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sealed_secrets_open_only_for_their_inbox_and_key() {
        let dir = tempfile::tempdir().unwrap();
        let k = key(dir.path()).unwrap();
        assert_eq!(key(dir.path()).unwrap(), k, "made once, then read");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.path().join("support.key")).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let v = json!({"token": "123:abc"});
        let s = seal(&k, 7, &v);
        assert!(!s.contains("abc"));
        assert_eq!(open(&k, 7, &s), Some(v.clone()));
        assert_eq!(open(&k, 8, &s), None, "bound to its inbox");
        assert_eq!(open(&[9u8; 32], 7, &s), None, "another key");
        let mut bad = s.clone().into_bytes();
        let i = bad.len() / 2;
        bad[i] = if bad[i] == b'A' { b'B' } else { b'A' };
        assert_eq!(open(&k, 7, std::str::from_utf8(&bad).unwrap()), None, "tampered");
        assert_ne!(seal(&k, 7, &v), s, "a fresh nonce each time");
        std::fs::write(dir.path().join("support.key"), b"short").unwrap();
        assert!(key(dir.path()).is_err(), "a damaged key is an error, not replaced");
    }
}
