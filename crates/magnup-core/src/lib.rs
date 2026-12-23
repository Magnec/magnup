//! Magnup client core.
//!
//! Everything the UI needs that is not drawing: the account list (Thunderbird model),
//! one supervised connection per account with automatic reconnect, and parsing of what
//! the user types (`/join #kanal`, `/me ...`). The Flutter app talks only to this crate.

pub mod account;
pub mod history;
pub mod ignore;
pub mod input;
pub mod magnup;
pub mod manager;
pub mod nearby;
pub mod notice;

pub use account::{Account, AccountKind, AccountStore};
pub use input::{parse_input, Input};
pub use magnup::{MagnupConfig, MagnupEvent};
pub use manager::{ConnStatus, CoreEvent, CoreEventKind, Manager, Secrets};
