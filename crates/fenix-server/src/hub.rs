//! Live gateway sessions and fan-out of dispatch events to the users who should see them.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

/// A dispatch waiting to be sent: event name and payload. The session adds `op` and `s`.
pub type Dispatch = (&'static str, Value);

#[derive(Default)]
pub struct Hub {
    next: AtomicU64,
    sessions: Mutex<HashMap<u64, (u64, UnboundedSender<Dispatch>)>>,
}

impl Hub {
    pub fn join(&self, user: u64) -> (u64, UnboundedReceiver<Dispatch>) {
        let (tx, rx) = unbounded_channel();
        let sid = self.next.fetch_add(1, Ordering::Relaxed);
        self.sessions.lock().expect("hub lock").insert(sid, (user, tx));
        (sid, rx)
    }

    pub fn leave(&self, sid: u64) {
        self.sessions.lock().expect("hub lock").remove(&sid);
    }

    pub fn send_to(&self, users: &[u64], event: &'static str, payload: &Value) {
        let sessions = self.sessions.lock().expect("hub lock");
        for (user, tx) in sessions.values() {
            if users.contains(user) {
                drop(tx.send((event, payload.clone())));
            }
        }
    }

    pub fn online(&self, user: u64) -> bool {
        self.sessions.lock().expect("hub lock").values().any(|(u, _)| *u == user)
    }
}
