//! Where the EODHD key is kept: the system's own keychain.
//!
//! On Windows that is the Windows Credential Manager, on macOS the Keychain, and on Linux the
//! Secret Service, such as GNOME Keyring or KWallet. The key is never written into the book,
//! its history, a settings file, a log, an export or an error message. The command line and
//! the desktop app read and write the same entry.

use std::sync::{Mutex, PoisonError};

/// The entry's service and account names.
const SERVICE: &str = "Books";
const ACCOUNT: &str = "EODHD price key";

/// The longest key taken.
const LONGEST: usize = 256;

/// Why the keychain could not do what was asked, in words that never hold the key.
#[derive(Clone, PartialEq, Eq, Debug, thiserror::Error)]
pub enum KeychainError {
    #[error("{store} could not be reached")]
    Unreachable { store: &'static str },
    #[error("{store} refused to keep the key")]
    Refused { store: &'static str },
    #[error("a key is letters, digits and signs, with no spaces, at most {LONGEST} of them")]
    BadKey,
}

/// A keychain the key can be kept in.
pub trait Keychain: Send + Sync {
    /// Its name as people know it, such as `Windows Credential Manager`.
    fn store(&self) -> &'static str;
    /// The key, if one is saved.
    fn key(&self) -> Result<Option<String>, KeychainError>;
    /// Saves `key`, in place of any saved before.
    fn save(&self, key: &str) -> Result<(), KeychainError>;
    /// Forgets the key, if one is saved.
    fn forget(&self) -> Result<(), KeychainError>;
}

/// A key as given, trimmed, or refused if it could not be one.
pub fn checked(key: &str) -> Result<String, KeychainError> {
    let key = key.trim();
    if key.is_empty()
        || key.len() > LONGEST
        || key.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(KeychainError::BadKey);
    }
    Ok(key.to_owned())
}

/// This computer's own keychain.
#[derive(Clone, Copy, Debug, Default)]
pub struct System;

impl System {
    fn entry(self) -> Result<keyring::Entry, KeychainError> {
        keyring::Entry::new(SERVICE, ACCOUNT).map_err(|_| KeychainError::Unreachable {
            store: self.store(),
        })
    }
}

impl Keychain for System {
    fn store(&self) -> &'static str {
        if cfg!(target_os = "windows") {
            "Windows Credential Manager"
        } else if cfg!(target_os = "macos") {
            "the macOS Keychain"
        } else {
            "the Secret Service"
        }
    }

    fn key(&self) -> Result<Option<String>, KeychainError> {
        match self.entry()?.get_password() {
            Ok(key) => Ok(Some(key)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(KeychainError::Unreachable {
                store: self.store(),
            }),
        }
    }

    fn save(&self, key: &str) -> Result<(), KeychainError> {
        let key = checked(key)?;
        self.entry()?
            .set_password(&key)
            .map_err(|_| KeychainError::Refused {
                store: self.store(),
            })
    }

    fn forget(&self) -> Result<(), KeychainError> {
        match self.entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err(KeychainError::Unreachable {
                store: self.store(),
            }),
        }
    }
}

/// A keychain held in memory, for tests and the development server, which never touch the
/// system's.
#[derive(Debug, Default)]
pub struct InMemory {
    key: Mutex<Option<String>>,
}

impl InMemory {
    pub fn holding(key: &str) -> Self {
        Self {
            key: Mutex::new(Some(key.to_owned())),
        }
    }
}

impl Keychain for InMemory {
    fn store(&self) -> &'static str {
        "the development server's memory"
    }

    fn key(&self) -> Result<Option<String>, KeychainError> {
        Ok(self
            .key
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone())
    }

    fn save(&self, key: &str) -> Result<(), KeychainError> {
        let key = checked(key)?;
        *self.key.lock().unwrap_or_else(PoisonError::into_inner) = Some(key);
        Ok(())
    }

    fn forget(&self) -> Result<(), KeychainError> {
        *self.key.lock().unwrap_or_else(PoisonError::into_inner) = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_trimmed_and_one_with_spaces_is_refused() {
        assert_eq!(checked("  abc.123  ").as_deref(), Ok("abc.123"));
        assert_eq!(checked("ab c"), Err(KeychainError::BadKey));
        assert_eq!(checked(""), Err(KeychainError::BadKey));
        let memory = InMemory::default();
        memory.save("made-up").unwrap();
        assert_eq!(memory.key().unwrap().as_deref(), Some("made-up"));
        memory.forget().unwrap();
        assert_eq!(memory.key().unwrap(), None);
    }
}
