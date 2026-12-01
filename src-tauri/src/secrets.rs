//! API-key storage in the operating system's credential store (Windows Credential Manager, macOS
//! Keychain, Secret Service on Linux). Keys never go into SQLite, files, logs or the frontend:
//! the UI can set, clear and see *whether* a key exists, but can never read one back.

use crate::error::{invalid, AppError, AppResult};
use std::collections::HashMap;
use std::sync::Mutex;

pub const NVD: &str = "nvd";
pub const KNOWN: &[&str] = &[NVD];

pub trait SecretStore: Send + Sync {
    fn get(&self, name: &str) -> Option<String>;
    fn set(&self, name: &str, value: &str) -> AppResult<()>;
    fn delete(&self, name: &str) -> AppResult<()>;
}

/// Keys are short tokens: reject whitespace/control characters so they cannot smuggle header injection.
pub fn validate_key(raw: &str) -> AppResult<String> {
    let k = raw.trim();
    if k.len() < 8 || k.len() > 200 {
        return invalid("API key must be 8-200 characters");
    }
    if !k.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~')) {
        return invalid("API key may only contain letters, digits and - _ . ~");
    }
    Ok(k.to_string())
}

pub fn check_service(name: &str) -> AppResult<()> {
    if KNOWN.contains(&name) {
        Ok(())
    } else {
        invalid("Unknown service")
    }
}

/// In-memory store (tests, and the fallback if no OS store is available).
#[derive(Default)]
pub struct MemoryStore(Mutex<HashMap<String, String>>);

impl SecretStore for MemoryStore {
    fn get(&self, name: &str) -> Option<String> {
        self.0.lock().ok()?.get(name).cloned()
    }
    fn set(&self, name: &str, value: &str) -> AppResult<()> {
        self.0.lock().map_err(|_| AppError::Other("secret store poisoned".into()))?.insert(name.into(), value.into());
        Ok(())
    }
    fn delete(&self, name: &str) -> AppResult<()> {
        self.0.lock().map_err(|_| AppError::Other("secret store poisoned".into()))?.remove(name);
        Ok(())
    }
}

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
pub struct OsStore;

/// The credential store entries are filed under Steelwire's identifier.
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
const SERVICE: &str = "io.github.carknee.steelwire";

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
impl SecretStore for OsStore {
    fn get(&self, name: &str) -> Option<String> {
        keyring::Entry::new(SERVICE, name).ok()?.get_password().ok()
    }
    fn set(&self, name: &str, value: &str) -> AppResult<()> {
        keyring::Entry::new(SERVICE, name)
            .and_then(|e| e.set_password(value))
            .map_err(|_| AppError::Other("Could not save the key in the operating system credential store".into()))
    }
    fn delete(&self, name: &str) -> AppResult<()> {
        match keyring::Entry::new(SERVICE, name).and_then(|e| e.delete_credential()) {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err(AppError::Other("Could not remove the key from the operating system credential store".into())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_validation() {
        assert!(validate_key("abcDEF123-_.~xyz").is_ok());
        assert_eq!(validate_key("  abcdefgh12 ").unwrap(), "abcdefgh12");
        for bad in ["short", "has space in it", "bad\nheader", "semi;colon;key", &"a".repeat(300)] {
            assert!(validate_key(bad).is_err(), "{bad:?}");
        }
        assert!(check_service("nvd").is_ok() && check_service("abusech").is_err() && check_service("evil").is_err());
    }

    /// Real OS credential store round trip with a throwaway entry: cargo test live_os_keystore -- --ignored
    #[cfg(any(windows, target_os = "macos", target_os = "linux"))]
    #[test]
    #[ignore = "touches the operating system credential store"]
    fn live_os_keystore_roundtrip() {
        let s = OsStore;
        let name = "steelwire-selftest";
        s.delete(name).unwrap();
        assert_eq!(s.get(name), None);
        s.set(name, "selftest-value-123").unwrap();
        assert_eq!(s.get(name).as_deref(), Some("selftest-value-123"));
        s.delete(name).unwrap();
        assert_eq!(s.get(name), None);
    }

    #[test]
    fn memory_store_roundtrip() {
        let s = MemoryStore::default();
        assert_eq!(s.get("nvd"), None);
        s.set("nvd", "secret-value").unwrap();
        assert_eq!(s.get("nvd").as_deref(), Some("secret-value"));
        s.delete("nvd").unwrap();
        s.delete("nvd").unwrap(); // idempotent
        assert_eq!(s.get("nvd"), None);
    }
}
