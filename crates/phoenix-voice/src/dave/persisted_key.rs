use std::sync::Arc;

use openmls::prelude::tls_codec::{Deserialize as _, Serialize as _};
use openmls_basic_credential::SignatureKeyPair;

use super::openmls_session::CIPHERSUITE;

pub const KEY_VERSION: u32 = 1;

pub trait KeyStore: Send + Sync {
    fn get(&self, id: &str) -> Result<Option<Vec<u8>>, String>;
    fn set(&self, id: &str, value: &[u8]) -> Result<(), String>;
    fn delete(&self, id: &str) -> Result<(), String>;
}

#[derive(Clone)]
pub struct PersistentKey {
    pub store: Arc<dyn KeyStore>,
    pub session_id: String,
}

impl std::fmt::Debug for PersistentKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PersistentKey(<redacted>)")
    }
}

pub fn valid_session_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub fn key_id(session_id: &str, version: u32) -> Option<String> {
    valid_session_id(session_id)
        .then(|| format!("{session_id}-{version}-{}", u16::from(CIPHERSUITE)))
}

fn decode(bytes: &[u8]) -> Option<SignatureKeyPair> {
    let kp = SignatureKeyPair::tls_deserialize_exact(bytes).ok()?;
    (kp.signature_scheme() == CIPHERSUITE.signature_algorithm() && !kp.public().is_empty())
        .then_some(kp)
}

pub fn load_or_create(key: &PersistentKey) -> Option<SignatureKeyPair> {
    let id = key_id(&key.session_id, KEY_VERSION)?;
    match key.store.get(&id) {
        Ok(Some(bytes)) => {
            if let Some(kp) = decode(&bytes) {
                return Some(kp);
            }
            tracing::warn!("dave: stored identity key is unreadable, replacing it");
        }
        Ok(None) => {}
        Err(_) => {
            tracing::warn!("dave: keyring unavailable, falling back on a transient identity key");
            return None;
        }
    }
    let kp = SignatureKeyPair::new(CIPHERSUITE.signature_algorithm()).ok()?;
    let bytes = kp.tls_serialize_detached().ok()?;
    if key.store.set(&id, &bytes).is_err() {
        tracing::warn!("dave: could not store the identity key, falling back on a transient one");
        return None;
    }
    Some(kp)
}

pub fn delete(store: &dyn KeyStore, session_id: &str) -> Result<(), String> {
    match key_id(session_id, KEY_VERSION) {
        Some(id) => store.delete(&id),
        None => Ok(()),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use super::*;

    #[derive(Default)]
    pub(crate) struct MemStore {
        pub(crate) map: Mutex<HashMap<String, Vec<u8>>>,
        pub(crate) fail: bool,
    }

    impl KeyStore for MemStore {
        fn get(&self, id: &str) -> Result<Option<Vec<u8>>, String> {
            if self.fail {
                return Err("locked".into());
            }
            Ok(self.map.lock().unwrap().get(id).cloned())
        }
        fn set(&self, id: &str, value: &[u8]) -> Result<(), String> {
            if self.fail {
                return Err("locked".into());
            }
            self.map.lock().unwrap().insert(id.into(), value.to_vec());
            Ok(())
        }
        fn delete(&self, id: &str) -> Result<(), String> {
            self.map.lock().unwrap().remove(id);
            Ok(())
        }
    }

    fn key(store: &Arc<MemStore>, session: &str) -> PersistentKey {
        PersistentKey {
            store: store.clone(),
            session_id: session.into(),
        }
    }

    #[test]
    fn the_same_key_comes_back_for_the_same_session() {
        let store = Arc::new(MemStore::default());
        let a = load_or_create(&key(&store, "abc123")).unwrap();
        let b = load_or_create(&key(&store, "abc123")).unwrap();
        assert_eq!(a.public(), b.public());
        assert_eq!(store.map.lock().unwrap().len(), 1);
        let c = load_or_create(&key(&store, "other")).unwrap();
        assert_ne!(a.public(), c.public());
    }

    #[test]
    fn the_key_id_follows_session_version_and_suite() {
        assert_eq!(key_id("s-1_x", 1).as_deref(), Some("s-1_x-1-2"));
        assert_eq!(key_id("", 1), None);
        assert_eq!(key_id("../etc", 1), None);
        assert_eq!(key_id("a b", 1), None);
        assert!(load_or_create(&key(&Arc::new(MemStore::default()), "bad/id")).is_none());
    }

    #[test]
    fn delete_forgets_the_key() {
        let store = Arc::new(MemStore::default());
        let a = load_or_create(&key(&store, "s")).unwrap();
        delete(store.as_ref(), "s").unwrap();
        assert!(store.map.lock().unwrap().is_empty());
        let b = load_or_create(&key(&store, "s")).unwrap();
        assert_ne!(a.public(), b.public());
    }

    #[test]
    fn a_locked_keyring_falls_back_on_a_transient_key() {
        let store = Arc::new(MemStore {
            fail: true,
            ..Default::default()
        });
        assert!(load_or_create(&key(&store, "s")).is_none());
    }

    #[test]
    fn a_corrupt_entry_is_replaced() {
        let store = Arc::new(MemStore::default());
        let id = key_id("s", KEY_VERSION).unwrap();
        store.map.lock().unwrap().insert(id.clone(), vec![1, 2, 3]);
        let kp = load_or_create(&key(&store, "s")).unwrap();
        assert_eq!(
            decode(&store.map.lock().unwrap()[&id]).unwrap().public(),
            kp.public()
        );
    }

    #[test]
    fn the_debug_output_hides_the_session() {
        let store = Arc::new(MemStore::default());
        assert!(!format!("{:?}", key(&store, "secret-session")).contains("secret"));
    }
}
