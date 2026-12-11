use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use parking_lot::RwLock;
use phoenix_voice::dave::persisted_key::{self, KeyStore, PersistentKey};

use crate::store::service;
use phoenix_backend::types::local_prefs::LocalPrefs;

pub const PREF: &str = "e2ee-codes";

struct State {
    enabled: AtomicBool,
    session: RwLock<Option<String>>,
}

static STATE: State = State::new();

pub struct KeyringKeyStore;

impl KeyringKeyStore {
    fn entry(id: &str) -> Result<keyring::Entry, String> {
        keyring::Entry::new(&service(), &format!("dave:{id}")).map_err(|e| e.to_string())
    }
}

impl KeyStore for KeyringKeyStore {
    fn get(&self, id: &str) -> Result<Option<Vec<u8>>, String> {
        if cfg!(test) || phoenix_base::paths::is_sandboxed() {
            return Err("keyring disabled in sandbox".into());
        }
        match Self::entry(id)?.get_secret() {
            Ok(v) if !v.is_empty() => Ok(Some(v)),
            Ok(_) | Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }
    fn set(&self, id: &str, value: &[u8]) -> Result<(), String> {
        if cfg!(test) || phoenix_base::paths::is_sandboxed() {
            return Err("keyring disabled in sandbox".into());
        }
        Self::entry(id)?
            .set_secret(value)
            .map_err(|e| e.to_string())
    }
    fn delete(&self, id: &str) -> Result<(), String> {
        if cfg!(test) || phoenix_base::paths::is_sandboxed() {
            return Ok(());
        }
        match Self::entry(id)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

impl State {
    const fn new() -> Self {
        Self {
            enabled: AtomicBool::new(false),
            session: RwLock::new(None),
        }
    }

    fn set_session(&self, id: Option<String>) {
        *self.session.write() = id.filter(|s| persisted_key::valid_session_id(s));
    }

    fn toggle(
        &self,
        enabled: bool,
        store: Arc<dyn KeyStore>,
    ) -> Option<std::thread::JoinHandle<()>> {
        let was = self.enabled.swap(enabled, Ordering::SeqCst);
        if !was || enabled {
            return None;
        }
        let session = self.session.read().clone()?;
        Some(std::thread::spawn(move || {
            if persisted_key::delete(store.as_ref(), &session).is_err() {
                tracing::warn!("dave: could not delete the persistent identity key");
            }
        }))
    }

    fn config(&self, store: Arc<dyn KeyStore>) -> Option<PersistentKey> {
        if !self.enabled.load(Ordering::SeqCst) {
            return None;
        }
        self.session
            .read()
            .clone()
            .map(|session_id| PersistentKey { store, session_id })
    }
}

pub fn set_session(id: Option<String>) {
    STATE.set_session(id);
}

pub fn sync_prefs(p: &LocalPrefs) {
    STATE.toggle(p.flag(PREF, false), Arc::new(KeyringKeyStore));
}

pub fn config() -> Option<PersistentKey> {
    STATE.config(Arc::new(KeyringKeyStore))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use super::*;

    #[derive(Default)]
    struct Mem(Mutex<HashMap<String, Vec<u8>>>);

    impl KeyStore for Mem {
        fn get(&self, id: &str) -> Result<Option<Vec<u8>>, String> {
            Ok(self.0.lock().unwrap().get(id).cloned())
        }
        fn set(&self, id: &str, v: &[u8]) -> Result<(), String> {
            self.0.lock().unwrap().insert(id.into(), v.to_vec());
            Ok(())
        }
        fn delete(&self, id: &str) -> Result<(), String> {
            self.0.lock().unwrap().remove(id);
            Ok(())
        }
    }

    #[test]
    fn the_key_follows_the_setting() {
        let mem = Arc::new(Mem::default());
        let st = State::new();
        st.set_session(Some("../bad".into()));
        assert!(st.session.read().is_none());
        st.set_session(Some("abc".into()));
        assert!(st.toggle(false, mem.clone()).is_none());
        assert!(st.config(mem.clone()).is_none());
        assert!(st.toggle(true, mem.clone()).is_none());
        let a = persisted_key::load_or_create(&st.config(mem.clone()).unwrap()).unwrap();
        let b = persisted_key::load_or_create(&st.config(mem.clone()).unwrap()).unwrap();
        assert_eq!(a.public(), b.public());
        assert_eq!(mem.0.lock().unwrap().len(), 1);
        st.toggle(false, mem.clone()).unwrap().join().unwrap();
        assert!(mem.0.lock().unwrap().is_empty());
        assert!(st.config(mem).is_none());
    }
}
