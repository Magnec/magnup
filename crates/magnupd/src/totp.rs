//! Two-step login with authenticator apps (RFC 6238, karar 0039): 30-second steps,
//! six digits, HMAC-SHA1, one step of clock drift either way.

use hmac::{Hmac, Mac};

const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

pub fn base32(data: &[u8]) -> String {
    let mut out = String::new();
    let (mut buf, mut bits) = (0u32, 0u32);
    for &b in data {
        buf = (buf << 8) | b as u32;
        bits += 8;
        while bits >= 5 {
            out.push(ALPHABET[((buf >> (bits - 5)) & 31) as usize] as char);
            bits -= 5;
        }
    }
    if bits > 0 {
        out.push(ALPHABET[((buf << (5 - bits)) & 31) as usize] as char);
    }
    out
}

pub fn unbase32(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut buf, mut bits) = (0u32, 0u32);
    for ch in s.chars().filter(|c| !c.is_whitespace() && *c != '=') {
        let v = ALPHABET.iter().position(|a| *a as char == ch.to_ascii_uppercase())? as u32;
        buf = (buf << 5) | v;
        bits += 5;
        if bits >= 8 {
            out.push(((buf >> (bits - 8)) & 0xff) as u8);
            bits -= 8;
        }
    }
    Some(out)
}

pub fn new_secret() -> String {
    use rand::Rng;
    let bytes: [u8; 20] = rand::rng().random();
    base32(&bytes)
}

pub fn code_at(secret: &[u8], step: u64) -> u32 {
    let mut mac = Hmac::<sha1::Sha1>::new_from_slice(secret).expect("any key length");
    mac.update(&step.to_be_bytes());
    let h = mac.finalize().into_bytes();
    let off = (h[19] & 0x0f) as usize;
    let bin = ((h[off] as u32 & 0x7f) << 24) | ((h[off + 1] as u32) << 16) | ((h[off + 2] as u32) << 8) | h[off + 3] as u32;
    bin % 1_000_000
}

/// Does `code` match now (±30 s)?
pub fn check(secret_b32: &str, code: &str, unix_secs: u64) -> bool {
    matching_step(secret_b32, code, unix_secs).is_some()
}

/// The time step (30 s) `code` belongs to, if it matches now (±30 s).
pub fn matching_step(secret_b32: &str, code: &str, unix_secs: u64) -> Option<u64> {
    let secret = unbase32(secret_b32)?;
    let code: String = code.chars().filter(|c| c.is_ascii_digit()).collect();
    let n = code.parse::<u32>().ok()?;
    if code.len() != 6 {
        return None;
    }
    let step = unix_secs / 30;
    [step.saturating_sub(1), step, step + 1].into_iter().find(|s| code_at(&secret, *s) == n)
}

/// Ten one-time recovery codes like "k3f9-x2qa".
pub fn recovery_codes() -> Vec<String> {
    use rand::Rng;
    const CH: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut rng = rand::rng();
    (0..10)
        .map(|_| {
            let s: String = (0..8).map(|_| CH[rng.random_range(0..CH.len())] as char).collect();
            format!("{}-{}", &s[..4], &s[4..])
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc6238_vector() {
        // RFC 6238 appendix B, SHA-1 key "12345678901234567890", T = 59 s -> 94287082 (8 digits).
        let key = b"12345678901234567890";
        assert_eq!(code_at(key, 59 / 30), 94287082 % 1_000_000);
        let b = base32(key);
        assert_eq!(unbase32(&b).unwrap(), key);
        assert!(check(&b, &format!("{:06}", code_at(key, 1_000_000_000 / 30)), 1_000_000_000));
        assert!(!check(&b, "000000", 1_000_000_000) || code_at(key, 1_000_000_000 / 30) == 0);
    }
}
