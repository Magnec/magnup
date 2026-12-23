//! Configuration for one IRC network connection.

use std::fmt;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Encoding {
    /// UTF-8, falling back to Windows-1254 for lines that are not valid UTF-8.
    #[default]
    Utf8,
    /// Windows-1254 / ISO-8859-9 for both directions (legacy Turkish networks).
    Turkish,
}

/// How SASL logs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SaslMechanism {
    /// Account name and password.
    #[default]
    Plain,
    /// The TLS client certificate (`ServerConfig::client_cert`); no password.
    External,
}

impl SaslMechanism {
    pub fn name(self) -> &'static str {
        match self {
            SaslMechanism::Plain => "PLAIN",
            SaslMechanism::External => "EXTERNAL",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaslConfig {
    /// Account name for PLAIN. Not used by EXTERNAL (the certificate names the account).
    #[serde(default)]
    pub account: String,
    /// Kept out of the config file by the caller; filled in from secure storage at runtime.
    #[serde(skip)]
    pub password: String,
    #[serde(default)]
    pub mechanism: SaslMechanism,
}

impl SaslConfig {
    pub fn plain(account: &str, password: &str) -> SaslConfig {
        SaslConfig {
            account: account.to_string(),
            password: password.to_string(),
            mechanism: SaslMechanism::Plain,
        }
    }

    pub fn external() -> SaslConfig {
        SaslConfig {
            account: String::new(),
            password: String::new(),
            mechanism: SaslMechanism::External,
        }
    }
}

impl fmt::Debug for SaslConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SaslConfig")
            .field("account", &self.account)
            .field("password", &hidden(!self.password.is_empty()))
            .field("mechanism", &self.mechanism)
            .finish()
    }
}

fn hidden(set: bool) -> &'static str {
    if set {
        "<gizli>"
    } else {
        "<yok>"
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
    pub tls: bool,
    /// Accept invalid TLS certificates. Only for local testing; never on by default.
    #[serde(default)]
    pub tls_insecure: bool,
    pub nick: String,
    #[serde(default)]
    pub alt_nicks: Vec<String>,
    pub username: String,
    pub realname: String,
    /// Server password (`PASS`). Filled in from secure storage at runtime.
    #[serde(skip)]
    pub password: Option<String>,
    /// True if a server password is stored in the OS keyring for this server.
    /// Lets the app skip the keyring entirely when there is nothing to read.
    #[serde(default)]
    pub has_password: bool,
    #[serde(default)]
    pub sasl: Option<SaslConfig>,
    #[serde(default)]
    pub autojoin: Vec<String>,
    #[serde(default)]
    pub encoding: Encoding,
    /// PEM client certificate for CertFP (see [`crate::certfp`]). Public, so it is kept in
    /// the account file. Only sent on TLS connections.
    #[serde(default)]
    pub client_cert: Option<String>,
    /// PEM private key of `client_cert`. Filled in from secure storage at runtime; never
    /// serialized and never shown by `Debug`.
    #[serde(skip)]
    pub client_key: Option<String>,
}

impl fmt::Debug for ServerConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ServerConfig")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("tls", &self.tls)
            .field("tls_insecure", &self.tls_insecure)
            .field("nick", &self.nick)
            .field("alt_nicks", &self.alt_nicks)
            .field("username", &self.username)
            .field("realname", &self.realname)
            .field("password", &hidden(self.password.is_some()))
            .field("has_password", &self.has_password)
            .field("sasl", &self.sasl)
            .field("autojoin", &self.autojoin)
            .field("encoding", &self.encoding)
            .field("client_cert", &self.client_cert.is_some())
            .field("client_key", &hidden(self.client_key.is_some()))
            .finish()
    }
}

impl ServerConfig {
    /// A config with sensible defaults: TLS on port 6697, username and realname from the nick.
    pub fn new(host: &str, nick: &str) -> ServerConfig {
        ServerConfig {
            host: host.to_string(),
            port: 6697,
            tls: true,
            tls_insecure: false,
            nick: nick.to_string(),
            alt_nicks: vec![format!("{nick}_"), format!("{nick}__")],
            username: nick
                .to_ascii_lowercase()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .take(10)
                .collect(),
            realname: "Magnup".to_string(),
            password: None,
            has_password: false,
            sasl: None,
            autojoin: Vec::new(),
            encoding: Encoding::Utf8,
            client_cert: None,
            client_key: None,
        }
    }

    /// True when this connection will present a client certificate: one is set, its key
    /// was supplied, and the connection uses TLS.
    pub fn uses_client_cert(&self) -> bool {
        self.tls && self.client_cert.is_some() && self.client_key.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_stay_out_of_json_and_debug() {
        let mut c = ServerConfig::new("irc.example.net", "Kedi");
        c.password = Some("sunucu-gizli".into());
        c.sasl = Some(SaslConfig::plain("kedi", "sasl-gizli"));
        c.client_cert = Some("-----BEGIN CERTIFICATE-----".into());
        c.client_key = Some("anahtar-gizli".into());
        let json = serde_json::to_string(&c).unwrap();
        let debug = format!("{c:?}");
        for secret in ["sunucu-gizli", "sasl-gizli", "anahtar-gizli"] {
            assert!(!json.contains(secret), "{secret} in JSON");
            assert!(!debug.contains(secret), "{secret} in Debug");
        }
        let back: ServerConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back.client_cert, c.client_cert);
        assert_eq!(back.client_key, None);
        assert_eq!(back.sasl.unwrap().mechanism, SaslMechanism::Plain);
    }

    #[test]
    fn old_account_files_still_load() {
        let old = r#"{"host":"h","port":6697,"tls":true,"nick":"n","username":"n","realname":"r","sasl":{"account":"a"}}"#;
        let c: ServerConfig = serde_json::from_str(old).unwrap();
        assert_eq!(c.sasl.unwrap().mechanism, SaslMechanism::Plain);
        assert_eq!(c.client_cert, None);
        let ext: SaslConfig = serde_json::from_str(r#"{"mechanism":"External"}"#).unwrap();
        assert_eq!(ext, SaslConfig::external());
    }
}
