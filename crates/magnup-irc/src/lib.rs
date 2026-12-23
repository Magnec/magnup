//! IRC client library for Magnup.
//!
//! Layers, from the bottom up:
//! - [`message`]: parse and serialize single IRC lines (IRCv3 tags included)
//! - [`encoding`]: UTF-8 with a Turkish legacy fallback (Windows-1254 / ISO-8859-9)
//! - [`format`]: mIRC formatting codes to styled spans for the UI
//! - [`state`]: per-network state (channels, members, roles) and typed events
//! - [`client`]: the async connection (TCP/TLS, registration, CAP, SASL, ping)
//! - [`certfp`]: TLS client certificates (CertFP) for SASL EXTERNAL and `/oper`

pub mod certfp;
pub mod client;
pub mod config;
pub mod encoding;
pub mod event;
pub mod format;
pub mod message;
pub mod state;

pub use client::{connect, ClientHandle, ConnectError};
pub use certfp::{CertError, ClientCert, Fingerprints};
pub use config::{Encoding, SaslConfig, SaslMechanism, ServerConfig};
pub use event::{BanEntry, Event, ListEntry, MessageKind, ModeEntry, WhoisInfo};
pub use message::{Message, ParseError, Prefix};
pub use state::{Member, NetworkState, Role};
