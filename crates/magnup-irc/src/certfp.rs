//! Client certificates for CertFP: a TLS client certificate whose fingerprint the network
//! knows (NickServ `CERT ADD`, an oper block's fingerprint field), used for SASL EXTERNAL
//! and password-less `/oper`.
//!
//! The certificate (public) is kept in the account file; the private key lives in the
//! system keyring like passwords and is handed in at connect time. Neither this module
//! nor its callers log the key: [`ClientCert`]'s `Debug` hides it.

use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};

/// A certificate and its private key, both PEM.
#[derive(Clone, PartialEq, Eq)]
pub struct ClientCert {
    pub cert_pem: String,
    pub key_pem: String,
}

impl fmt::Debug for ClientCert {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClientCert")
            .field("cert_pem", &self.cert_pem)
            .field("key_pem", &"<gizli>")
            .finish()
    }
}

/// Fingerprints of a certificate's DER bytes, lowercase hex without separators: the form
/// UnrealIRCd, InspIRCd, Ergo, Solanum, Atheme and Anope show and expect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fingerprints {
    pub sha256: String,
    pub sha512: String,
}

/// User-facing (Turkish) reasons a certificate cannot be used.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CertError {
    #[error("sertifika bulunamadı (\"-----BEGIN CERTIFICATE-----\" ile başlayan bir PEM bekleniyor)")]
    NoCertificate,
    #[error("özel anahtar bulunamadı (\"-----BEGIN PRIVATE KEY-----\" ile başlayan bir PEM bekleniyor)")]
    NoKey,
    #[error("özel anahtar parolayla şifrelenmiş; önce şifresini kaldır: openssl pkcs8 -topk8 -nocrypt -in anahtar.pem -out acik.pem")]
    EncryptedKey,
    #[error("sertifika okunamadı: {0}")]
    BadCertificate(String),
    #[error("özel anahtar okunamadı ya da bu anahtar türü desteklenmiyor: {0}")]
    BadKey(String),
    #[error("sertifika ile özel anahtar birbirine ait değil")]
    KeyMismatch,
    #[error("sertifika oluşturulamadı: {0}")]
    Generate(String),
}

/// Makes a new self-signed ECDSA P-256 certificate (the type every common ircd and
/// services package accepts) for client authentication, valid for 20 years.
pub fn generate(common_name: &str) -> Result<ClientCert, CertError> {
    let gen = |e: rcgen::Error| CertError::Generate(e.to_string());
    let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).map_err(gen)?;
    let mut params = rcgen::CertificateParams::new(Vec::<String>::new()).map_err(gen)?;
    let cn: String = common_name.trim().chars().filter(|c| !c.is_control()).take(64).collect();
    let cn = if cn.is_empty() { "Magnup".to_string() } else { cn };
    params.distinguished_name = rcgen::DistinguishedName::new();
    params.distinguished_name.push(rcgen::DnType::CommonName, cn);
    let year = current_year();
    params.not_before = rcgen::date_time_ymd(year - 1, 1, 1);
    params.not_after = rcgen::date_time_ymd(year + 20, 1, 1);
    params.key_usages = vec![rcgen::KeyUsagePurpose::DigitalSignature];
    params.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ClientAuth];
    let cert = params.self_signed(&key).map_err(gen)?;
    Ok(ClientCert {
        cert_pem: to_pem("CERTIFICATE", cert.der()),
        key_pem: to_pem("PRIVATE KEY", &key.serialize_der()),
    })
}

/// PEM text: base64 in 64-character lines between BEGIN and END lines.
fn to_pem(label: &str, der: &[u8]) -> String {
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD.encode(der);
    let mut out = format!("-----BEGIN {label}-----\n");
    for line in b64.as_bytes().chunks(64) {
        out.push_str(std::str::from_utf8(line).unwrap_or_default());
        out.push('\n');
    }
    out.push_str(&format!("-----END {label}-----\n"));
    out
}

fn current_year() -> i32 {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    1970 + (secs / 31_556_952) as i32
}

/// Fingerprints of the first certificate in `cert_pem`.
pub fn fingerprints(cert_pem: &str) -> Result<Fingerprints, CertError> {
    let chain = certificates(cert_pem)?;
    Ok(fingerprints_der(chain[0].as_ref()))
}

pub fn fingerprints_der(der: &[u8]) -> Fingerprints {
    Fingerprints {
        sha256: hex(ring::digest::digest(&ring::digest::SHA256, der).as_ref()),
        sha512: hex(ring::digest::digest(&ring::digest::SHA512, der).as_ref()),
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Reads a user's import: one text with the certificate and the key (the single `.pem`
/// file irssi, WeeChat and HexChat use), or two texts. Checks that they belong together
/// and returns them as separate, normalized PEM blocks.
pub fn import(cert_text: &str, key_text: Option<&str>) -> Result<ClientCert, CertError> {
    let all = match key_text {
        Some(k) => format!("{cert_text}\n{k}"),
        None => cert_text.to_string(),
    };
    let blocks = pem_blocks(&all);
    let certs: Vec<&str> = blocks
        .iter()
        .filter(|(label, _)| label == "CERTIFICATE")
        .map(|(_, b)| b.as_str())
        .collect();
    if certs.is_empty() {
        return Err(CertError::NoCertificate);
    }
    if blocks.iter().any(|(label, _)| label == "ENCRYPTED PRIVATE KEY")
        || blocks.iter().any(|(label, b)| label.ends_with("PRIVATE KEY") && b.contains("Proc-Type: 4,ENCRYPTED"))
    {
        return Err(CertError::EncryptedKey);
    }
    let key = blocks
        .iter()
        .find(|(label, _)| matches!(label.as_str(), "PRIVATE KEY" | "EC PRIVATE KEY" | "RSA PRIVATE KEY"))
        .map(|(_, b)| b.clone())
        .ok_or(CertError::NoKey)?;
    let cert = ClientCert {
        cert_pem: certs.join(""),
        key_pem: key,
    };
    load(&cert.cert_pem, &cert.key_pem)?;
    Ok(cert)
}

/// The certificate chain and key in the form rustls wants, checked to belong together.
pub fn load(cert_pem: &str, key_pem: &str) -> Result<(Vec<CertificateDer<'static>>, PrivateKeyDer<'static>), CertError> {
    let chain = certificates(cert_pem)?;
    if key_pem.contains("ENCRYPTED") {
        return Err(CertError::EncryptedKey);
    }
    let key = PrivateKeyDer::from_pem_slice(key_pem.as_bytes()).map_err(|e| match e {
        rustls::pki_types::pem::Error::NoItemsFound => CertError::NoKey,
        e => CertError::BadKey(e.to_string()),
    })?;
    #[allow(deprecated)]
    let provider = rustls::crypto::ring::default_provider();
    match rustls::sign::CertifiedKey::from_der(chain.clone(), key.clone_key(), &provider) {
        Ok(_) => Ok((chain, key)),
        Err(rustls::Error::InconsistentKeys(rustls::InconsistentKeys::KeyMismatch)) => Err(CertError::KeyMismatch),
        Err(rustls::Error::General(e)) => Err(CertError::BadKey(e)),
        Err(e) => Err(CertError::BadCertificate(e.to_string())),
    }
}

fn certificates(cert_pem: &str) -> Result<Vec<CertificateDer<'static>>, CertError> {
    let chain = CertificateDer::pem_slice_iter(cert_pem.as_bytes())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| CertError::BadCertificate(e.to_string()))?;
    if chain.is_empty() {
        return Err(CertError::NoCertificate);
    }
    Ok(chain)
}

/// PEM blocks in a text as (label, whole block with BEGIN/END lines and a final newline).
fn pem_blocks(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut current: Option<(String, String)> = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(label) = line.strip_prefix("-----BEGIN ").and_then(|l| l.strip_suffix("-----")) {
            current = Some((label.to_string(), format!("{line}\n")));
        } else if let Some(label) = line.strip_prefix("-----END ").and_then(|l| l.strip_suffix("-----")) {
            if let Some((open, mut body)) = current.take() {
                if open == label {
                    body.push_str(line);
                    body.push('\n');
                    out.push((open, body));
                }
            }
        } else if let Some((_, body)) = current.as_mut() {
            body.push_str(line);
            body.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_certificate_loads_and_has_stable_fingerprints() {
        let c = generate("MaviŞimşek").unwrap();
        assert!(c.cert_pem.starts_with("-----BEGIN CERTIFICATE-----"));
        assert!(c.key_pem.starts_with("-----BEGIN PRIVATE KEY-----"));
        let (chain, _) = load(&c.cert_pem, &c.key_pem).unwrap();
        assert_eq!(chain.len(), 1);
        let fp = fingerprints(&c.cert_pem).unwrap();
        assert_eq!(fp.sha256.len(), 64);
        assert_eq!(fp.sha512.len(), 128);
        assert!(fp.sha256.chars().all(|ch| ch.is_ascii_hexdigit() && !ch.is_ascii_uppercase()));
        assert_eq!(fp, fingerprints_der(chain[0].as_ref()));
        // Two certificates never share a fingerprint.
        let other = generate("MaviŞimşek").unwrap();
        assert_ne!(fingerprints(&other.cert_pem).unwrap().sha256, fp.sha256);
    }

    #[test]
    fn fingerprint_matches_a_known_value() {
        // DER bytes are hashed as they are: sha256("abc") is the classic test vector.
        let fp = fingerprints_der(b"abc");
        assert_eq!(fp.sha256, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert!(fp.sha512.starts_with("ddaf35a193617aba"));
    }

    #[test]
    fn import_accepts_one_combined_file_or_two_texts() {
        let c = generate("test").unwrap();
        let combined = format!("{}{}", c.key_pem, c.cert_pem);
        assert_eq!(import(&combined, None).unwrap(), c);
        assert_eq!(import(&c.cert_pem, Some(&c.key_pem)).unwrap(), c);
        // Windows line endings and surrounding text are fine.
        let messy = format!("başlık\r\n{}\r\n{}", c.cert_pem.replace('\n', "\r\n"), c.key_pem.replace('\n', "\r\n"));
        assert_eq!(import(&messy, None).unwrap(), c);
    }

    #[test]
    fn import_rejects_missing_mismatched_or_encrypted_parts() {
        let a = generate("a").unwrap();
        let b = generate("b").unwrap();
        assert_eq!(import(&a.cert_pem, None), Err(CertError::NoKey));
        assert_eq!(import(&a.key_pem, None), Err(CertError::NoCertificate));
        assert_eq!(import(&a.cert_pem, Some(&b.key_pem)), Err(CertError::KeyMismatch));
        let enc = "-----BEGIN ENCRYPTED PRIVATE KEY-----\nAAAA\n-----END ENCRYPTED PRIVATE KEY-----\n";
        assert_eq!(import(&a.cert_pem, Some(enc)), Err(CertError::EncryptedKey));
        assert!(matches!(fingerprints("çöp"), Err(CertError::NoCertificate)));
    }

    #[test]
    fn debug_output_hides_the_key() {
        let c = generate("x").unwrap();
        let shown = format!("{c:?}");
        assert!(!shown.contains("PRIVATE KEY"));
        assert!(shown.contains("<gizli>"));
    }
}
