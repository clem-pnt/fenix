//! Live gateway sessions, their presence, and fan-out of dispatch events to the users who should
//! see them.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

/// A dispatch waiting to be sent: event name and payload. The session adds `op` and `s`.
pub type Dispatch = (&'static str, Value);

struct Session {
    user: u64,
    tx: UnboundedSender<Dispatch>,
    status: Status,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Online,
    Idle,
    Dnd,
    Invisible,
}

impl Status {
    pub fn parse(s: &str) -> Self {
        match s {
            "idle" => Self::Idle,
            "dnd" => Self::Dnd,
            "invisible" | "offline" => Self::Invisible,
            _ => Self::Online,
        }
    }

    /// What other people see.
    pub fn public(self) -> &'static str {
        match self {
            Self::Online => "online",
            Self::Idle => "idle",
            Self::Dnd => "dnd",
            Self::Invisible => "offline",
        }
    }

    /// When a user has several sessions, the most "present" one wins.
    fn rank(self) -> u8 {
        match self {
            Self::Online => 3,
            Self::Dnd => 2,
            Self::Idle => 1,
            Self::Invisible => 0,
        }
    }
}

#[derive(Default)]
pub struct Hub {
    next: AtomicU64,
    sessions: Mutex<HashMap<u64, Session>>,
}

impl Hub {
    pub fn join(&self, user: u64, status: Status) -> (u64, UnboundedReceiver<Dispatch>) {
        let (tx, rx) = unbounded_channel();
        let sid = self.next.fetch_add(1, Ordering::Relaxed);
        self.sessions
            .lock()
            .expect("hub lock")
            .insert(sid, Session { user, tx, status });
        (sid, rx)
    }

    pub fn leave(&self, sid: u64) {
        self.sessions.lock().expect("hub lock").remove(&sid);
    }

    pub fn set_status(&self, sid: u64, status: Status) {
        if let Some(s) = self.sessions.lock().expect("hub lock").get_mut(&sid) {
            s.status = status;
        }
    }

    pub fn send_to(&self, users: &[u64], event: &'static str, payload: &Value) {
        let sessions = self.sessions.lock().expect("hub lock");
        for s in sessions.values() {
            if users.contains(&s.user) {
                drop(s.tx.send((event, payload.clone())));
            }
        }
    }

    pub fn send_to_session(&self, sid: u64, event: &'static str, payload: &Value) {
        if let Some(s) = self.sessions.lock().expect("hub lock").get(&sid) {
            drop(s.tx.send((event, payload.clone())));
        }
    }

    pub fn online(&self, user: u64) -> bool {
        self.sessions
            .lock()
            .expect("hub lock")
            .values()
            .any(|s| s.user == user)
    }

    /// Public status of `user`: `offline` without a session.
    pub fn status(&self, user: u64) -> &'static str {
        let sessions = self.sessions.lock().expect("hub lock");
        sessions
            .values()
            .filter(|s| s.user == user)
            .map(|s| s.status)
            .max_by_key(|s| s.rank())
            .map_or("offline", Status::public)
    }

    /// Public status of every user who appears online.
    pub fn statuses(&self) -> HashMap<u64, &'static str> {
        let sessions = self.sessions.lock().expect("hub lock");
        let mut best: HashMap<u64, Status> = HashMap::new();
        for s in sessions.values() {
            let e = best.entry(s.user).or_insert(s.status);
            if s.status.rank() > e.rank() {
                *e = s.status;
            }
        }
        best.into_iter()
            .filter(|(_, s)| *s != Status::Invisible)
            .map(|(u, s)| (u, s.public()))
            .collect()
    }
}
