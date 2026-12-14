//! API keys in the operating system's credential store.
//!
//! Windows: Credential Manager. Linux: the Secret Service (GNOME Keyring,
//! KWallet ≥ 5.97, KeePassXC) over D-Bus. macOS: the login Keychain.
//!
//! The frontend owns the decision: it asks `secrets_load` at start-up and
//! `secrets_save` whenever a key changes. When the store is missing (a Linux
//! session without a Secret Service daemon) both report it, and the frontend
//! keeps the keys in `voxmd-settings.json` as before — nothing breaks.

use serde::{Deserialize, Serialize};

const SERVICE: &str = "com.fly2nbc.voxmd";

/// Account names in the credential store, one entry per key.
const LLM: &str = "llm-api-key";
const ELEVENLABS: &str = "elevenlabs-api-key";
const XAI: &str = "xai-api-key";

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Keys {
    pub api_key: String,
    pub elevenlabs_api_key: String,
    pub xai_api_key: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Loaded {
    /// False when the credential store could not be reached at all.
    pub available: bool,
    pub keys: Keys,
    /// Why it is unavailable (English, shown only as a detail).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// The three operations, so the load/save logic is testable without a keyring.
trait Store {
    fn get(&self, name: &str) -> Result<Option<String>, String>;
    fn set(&self, name: &str, value: &str) -> Result<(), String>;
    fn delete(&self, name: &str) -> Result<(), String>;
}

struct OsStore;

impl OsStore {
    fn entry(name: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new(SERVICE, name).map_err(|e| e.to_string())
    }
}

impl Store for OsStore {
    fn get(&self, name: &str) -> Result<Option<String>, String> {
        match Self::entry(name)?.get_password() {
            Ok(v) => Ok(Some(v)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn set(&self, name: &str, value: &str) -> Result<(), String> {
        Self::entry(name)?
            .set_password(value)
            .map_err(|e| e.to_string())
    }

    fn delete(&self, name: &str) -> Result<(), String> {
        match Self::entry(name)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

fn load_from(store: &dyn Store) -> Loaded {
    let read = || -> Result<Keys, String> {
        Ok(Keys {
            api_key: store.get(LLM)?.unwrap_or_default(),
            elevenlabs_api_key: store.get(ELEVENLABS)?.unwrap_or_default(),
            xai_api_key: store.get(XAI)?.unwrap_or_default(),
        })
    };
    match read() {
        Ok(keys) => Loaded {
            available: true,
            keys,
            error: None,
        },
        Err(e) => Loaded {
            available: false,
            keys: Keys::default(),
            error: Some(e),
        },
    }
}

/// An empty key removes its entry, so clearing a field in Settings really forgets it.
fn save_to(store: &dyn Store, keys: &Keys) -> Result<(), String> {
    for (name, value) in [
        (LLM, &keys.api_key),
        (ELEVENLABS, &keys.elevenlabs_api_key),
        (XAI, &keys.xai_api_key),
    ] {
        let value = value.trim();
        if value.is_empty() {
            store.delete(name)?;
        } else {
            store.set(name, value)?;
        }
    }
    Ok(())
}

pub fn load() -> Loaded {
    load_from(&OsStore)
}

pub fn save(keys: &Keys) -> Result<(), String> {
    save_to(&OsStore, keys)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Mem {
        map: RefCell<HashMap<String, String>>,
        broken: bool,
    }

    impl Store for Mem {
        fn get(&self, name: &str) -> Result<Option<String>, String> {
            if self.broken {
                return Err("no secret service".into());
            }
            Ok(self.map.borrow().get(name).cloned())
        }
        fn set(&self, name: &str, value: &str) -> Result<(), String> {
            if self.broken {
                return Err("no secret service".into());
            }
            self.map.borrow_mut().insert(name.into(), value.into());
            Ok(())
        }
        fn delete(&self, name: &str) -> Result<(), String> {
            if self.broken {
                return Err("no secret service".into());
            }
            self.map.borrow_mut().remove(name);
            Ok(())
        }
    }

    fn keys(a: &str, b: &str, c: &str) -> Keys {
        Keys {
            api_key: a.into(),
            elevenlabs_api_key: b.into(),
            xai_api_key: c.into(),
        }
    }

    #[test]
    fn saved_keys_come_back_and_empty_ones_are_removed() {
        let store = Mem::default();
        save_to(&store, &keys("sk-1", " el-2 ", "xai-3")).unwrap();
        assert_eq!(load_from(&store).keys, keys("sk-1", "el-2", "xai-3"));

        save_to(&store, &keys("sk-1", "", "xai-3")).unwrap();
        assert!(!store.map.borrow().contains_key(ELEVENLABS));
        let loaded = load_from(&store);
        assert!(loaded.available);
        assert_eq!(loaded.keys, keys("sk-1", "", "xai-3"));
    }

    #[test]
    fn an_empty_store_is_available_with_no_keys() {
        let loaded = load_from(&Mem::default());
        assert!(loaded.available);
        assert_eq!(loaded.keys, Keys::default());
    }

    #[test]
    fn a_missing_store_is_reported_not_hidden() {
        let store = Mem {
            broken: true,
            ..Mem::default()
        };
        let loaded = load_from(&store);
        assert!(!loaded.available);
        assert!(loaded.error.is_some());
        assert!(save_to(&store, &keys("sk", "", "")).is_err());
    }

    /// Touches the real credential store, so not part of the normal run:
    /// `cargo test os_store_round_trip -- --ignored`.
    #[test]
    #[ignore]
    fn os_store_round_trip() {
        let name = "selftest";
        OsStore
            .set(name, "value-1")
            .expect("credential store reachable");
        assert_eq!(OsStore.get(name).unwrap().as_deref(), Some("value-1"));
        OsStore.delete(name).unwrap();
        assert_eq!(OsStore.get(name).unwrap(), None);
    }

    #[test]
    fn keys_cross_ipc_in_camel_case_like_app_config() {
        let json = serde_json::to_value(keys("a", "b", "c")).unwrap();
        assert_eq!(json["apiKey"], "a");
        assert_eq!(json["elevenlabsApiKey"], "b");
        assert_eq!(json["xaiApiKey"], "c");
    }
}
