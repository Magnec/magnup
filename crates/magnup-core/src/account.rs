//! The account list and its storage on disk.
//!
//! Passwords are never written here: `ServerConfig` skips them when serializing.
//! The app keeps them in the OS secure store and passes them in at connect time.

use std::path::{Path, PathBuf};

use magnup_irc::ServerConfig;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
// A handful of accounts, built once at startup: the size difference does not matter.
#[allow(clippy::large_enum_variant)]
pub enum AccountKind {
    /// A classic IRC network.
    Irc { config: ServerConfig },
    /// A Magnup server (`magnup/1`).
    Magnup { config: crate::magnup::MagnupConfig },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub id: Uuid,
    /// Display name in the sidebar, e.g. "Libera".
    pub name: String,
    pub kind: AccountKind,
    /// Connect automatically when the app starts.
    #[serde(default = "default_true")]
    pub autoconnect: bool,
    /// Nick patterns whose messages are hidden (`/ignore`). Supports `*` and `?`.
    #[serde(default)]
    pub ignore: Vec<String>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("could not read or write {0}: {1}")]
    Io(PathBuf, std::io::Error),
    #[error("account file {0} is damaged: {1}")]
    Parse(PathBuf, serde_json::Error),
}

/// Accounts kept in a JSON file.
#[derive(Debug)]
pub struct AccountStore {
    path: Option<PathBuf>,
    accounts: Vec<Account>,
}

impl AccountStore {
    /// An in-memory store (tests, the CLI).
    pub fn memory() -> AccountStore {
        AccountStore {
            path: None,
            accounts: Vec::new(),
        }
    }

    /// Loads `accounts.json` from `dir`, or starts empty if it does not exist.
    pub fn open(dir: &Path) -> Result<AccountStore, StoreError> {
        let path = dir.join("accounts.json");
        let accounts = match std::fs::read_to_string(&path) {
            Ok(s) => serde_json::from_str(&s).map_err(|e| StoreError::Parse(path.clone(), e))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(StoreError::Io(path, e)),
        };
        Ok(AccountStore {
            path: Some(path),
            accounts,
        })
    }

    pub fn list(&self) -> &[Account] {
        &self.accounts
    }

    pub fn get(&self, id: Uuid) -> Option<&Account> {
        self.accounts.iter().find(|a| a.id == id)
    }

    pub fn add(&mut self, name: &str, kind: AccountKind) -> Result<Uuid, StoreError> {
        let id = Uuid::new_v4();
        self.accounts.push(Account {
            id,
            name: name.to_string(),
            kind,
            autoconnect: true,
            ignore: Vec::new(),
        });
        self.save()?;
        Ok(id)
    }

    pub fn update(&mut self, account: Account) -> Result<bool, StoreError> {
        let Some(slot) = self.accounts.iter_mut().find(|a| a.id == account.id) else {
            return Ok(false);
        };
        *slot = account;
        self.save()?;
        Ok(true)
    }

    pub fn remove(&mut self, id: Uuid) -> Result<bool, StoreError> {
        let before = self.accounts.len();
        self.accounts.retain(|a| a.id != id);
        let removed = self.accounts.len() != before;
        if removed {
            self.save()?;
        }
        Ok(removed)
    }

    fn save(&self) -> Result<(), StoreError> {
        let Some(path) = &self.path else { return Ok(()) };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| StoreError::Io(dir.to_path_buf(), e))?;
        }
        let json = serde_json::to_string_pretty(&self.accounts).expect("accounts always serialize");
        // Write to a temp file first so a crash never leaves a half-written file.
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, json).map_err(|e| StoreError::Io(tmp.clone(), e))?;
        std::fs::rename(&tmp, path).map_err(|e| StoreError::Io(path.clone(), e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_and_loads_without_passwords() {
        let dir = std::env::temp_dir().join(format!("magnup-test-{}", Uuid::new_v4()));
        let mut cfg = ServerConfig::new("irc.libera.chat", "MaviS");
        cfg.password = Some("gizli".into());
        let id = {
            let mut store = AccountStore::open(&dir).unwrap();
            store.add("Libera", AccountKind::Irc { config: cfg }).unwrap()
        };
        let raw = std::fs::read_to_string(dir.join("accounts.json")).unwrap();
        assert!(!raw.contains("gizli"));
        let store = AccountStore::open(&dir).unwrap();
        let acc = store.get(id).unwrap();
        assert_eq!(acc.name, "Libera");
        let AccountKind::Irc { config } = &acc.kind else { panic!("irc") };
        assert_eq!(config.host, "irc.libera.chat");
        assert_eq!(config.password, None);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
