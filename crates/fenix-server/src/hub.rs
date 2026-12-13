//! Live gateway sessions, their presence, and fan-out of dispatch events to the users who should
//! see them.
//!
//! Every session numbers its dispatches (`s`) and keeps the last ones in a bounded replay buffer,
//! so that a client whose connection dropped can RESUME (op 6) and receive what it missed. A
//! session whose socket closed stays "detached" for [`RESUME_WINDOW`]: it counts as offline but
//! keeps buffering; past that window, or once its buffer overflowed, it can no longer be resumed.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

/// How long a detached session can still be resumed (the desktop client gives up resuming three
/// minutes after its last heartbeat ACK).
pub const RESUME_WINDOW: Duration = Duration::from_secs(5 * 60);
/// Replay buffer bounds, per session. Payloads are shared between sessions, so the byte count is
/// an upper bound of what a session really holds.
pub const REPLAY_EVENTS: usize = 2000;
pub const REPLAY_BYTES: usize = 4 << 20;
/// Detached sessions kept per user; the oldest ones go first.
pub const DETACHED_PER_USER: usize = 4;
/// READY and READY_SUPPLEMENTAL are sent by the gateway itself with these sequence numbers;
/// dispatches from the hub start right after.
pub const FIRST_DISPATCH_SEQ: u64 = 3;

/// A numbered dispatch: event name, sequence number and the payload already serialized.
#[derive(Clone, Debug)]
pub struct Dispatch {
    pub t: &'static str,
    pub s: u64,
    pub d: Arc<str>,
}

impl Dispatch {
    /// The op 0 frame sent on the websocket.
    pub fn frame(&self) -> String {
        format!(
            r#"{{"op":0,"t":"{}","s":{},"d":{}}}"#,
            self.t, self.s, self.d
        )
    }
}

/// What a successful RESUME hands to the gateway.
pub struct Resumed {
    pub sid: u64,
    pub conn: u64,
    pub rx: UnboundedReceiver<Dispatch>,
    /// Missed dispatches in order, ending with RESUMED.
    pub replay: Vec<Dispatch>,
}

struct Session {
    user: u64,
    /// Public session id (READY `session_id`), what RESUME refers to.
    key: String,
    /// Live connection, `None` while detached.
    tx: Option<UnboundedSender<Dispatch>>,
    /// Identifies the connection currently attached, so a connection taken over by a RESUME does not
    /// detach its successor when it finally notices it is dead.
    conn: u64,
    status: Status,
    /// Auth token the session was opened (or last resumed) with: it identifies the device, so a
    /// device whose app is open gets no push notification (see [`Hub::device_active`]).
    token: Arc<str>,
    /// The client said it is in the background (op 3 `afk`): it still gets events but counts as
    /// away for push notifications.
    afk: bool,
    /// Last sequence number handed out.
    seq: u64,
    /// Highest sequence number no longer in `buffer`: a RESUME from below it cannot be honoured.
    floor: u64,
    buffer: VecDeque<Dispatch>,
    bytes: usize,
    detached_at: Option<Instant>,
}

impl Session {
    fn attached(&self) -> bool {
        self.tx.is_some()
    }

    /// Numbers, buffers and forwards one dispatch. Returns false when a detached session lost
    /// events it would have to replay, i.e. it is no longer resumable.
    fn push(&mut self, t: &'static str, d: &Arc<str>) -> bool {
        self.seq += 1;
        let ev = Dispatch {
            t,
            s: self.seq,
            d: d.clone(),
        };
        if let Some(tx) = &self.tx {
            drop(tx.send(ev.clone()));
        }
        self.bytes += ev.d.len();
        self.buffer.push_back(ev);
        let mut lost = false;
        while self.buffer.len() > REPLAY_EVENTS || self.bytes > REPLAY_BYTES {
            let Some(old) = self.buffer.pop_front() else {
                break;
            };
            self.bytes -= old.d.len();
            self.floor = old.s;
            lost = true;
        }
        self.attached() || !lost
    }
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

pub struct Hub {
    next: AtomicU64,
    sessions: Mutex<HashMap<u64, Session>>,
    /// [`RESUME_WINDOW`] in milliseconds; tests shorten it.
    window_ms: AtomicU64,
}

impl Default for Hub {
    fn default() -> Self {
        Self {
            next: AtomicU64::new(0),
            sessions: Mutex::default(),
            window_ms: AtomicU64::new(RESUME_WINDOW.as_millis() as u64),
        }
    }
}

fn payload(v: &Value) -> Arc<str> {
    v.to_string().into()
}

impl Hub {
    pub fn set_resume_window(&self, window: Duration) {
        self.window_ms
            .store(window.as_millis() as u64, Ordering::Relaxed);
    }

    fn window(&self) -> Duration {
        Duration::from_millis(self.window_ms.load(Ordering::Relaxed))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<u64, Session>> {
        self.sessions.lock().expect("hub lock")
    }

    /// Drops detached sessions past the resume window.
    fn expire(&self, sessions: &mut HashMap<u64, Session>) {
        let window = self.window();
        sessions.retain(|_, s| s.detached_at.is_none_or(|at| at.elapsed() < window));
    }

    /// New session for `user`. Returns its id, the connection id (for [`Hub::detach`]) and the
    /// receiver of its dispatches, numbered from [`FIRST_DISPATCH_SEQ`].
    pub fn join(
        &self,
        user: u64,
        key: String,
        token: &str,
        status: Status,
    ) -> (u64, u64, UnboundedReceiver<Dispatch>) {
        let (tx, rx) = unbounded_channel();
        let sid = self.next.fetch_add(1, Ordering::Relaxed);
        let conn = self.next.fetch_add(1, Ordering::Relaxed);
        let mut sessions = self.lock();
        self.expire(&mut sessions);
        sessions.insert(
            sid,
            Session {
                user,
                key,
                tx: Some(tx),
                conn,
                status,
                token: token.into(),
                afk: false,
                seq: FIRST_DISPATCH_SEQ - 1,
                floor: FIRST_DISPATCH_SEQ - 1,
                buffer: VecDeque::new(),
                bytes: 0,
                detached_at: None,
            },
        );
        (sid, conn, rx)
    }

    /// Forgets a session for good.
    pub fn leave(&self, sid: u64) {
        self.lock().remove(&sid);
    }

    /// The connection `conn` of session `sid` closed: the session stays resumable for a while.
    /// Returns false if that connection had already been replaced by a RESUME (nothing to do).
    pub fn detach(&self, sid: u64, conn: u64) -> bool {
        let mut sessions = self.lock();
        let Some(s) = sessions.get_mut(&sid) else {
            return false;
        };
        if s.conn != conn || !s.attached() {
            return false;
        }
        s.tx = None;
        s.detached_at = Some(Instant::now());
        let user = s.user;
        let mut detached: Vec<(Instant, u64)> = sessions
            .iter()
            .filter(|(_, s)| s.user == user)
            .filter_map(|(id, s)| s.detached_at.map(|at| (at, *id)))
            .collect();
        if detached.len() > DETACHED_PER_USER {
            detached.sort();
            for (_, id) in &detached[..detached.len() - DETACHED_PER_USER] {
                sessions.remove(id);
            }
        }
        true
    }

    /// RESUME of session `key` by `user` (the owner of the token presented), having received
    /// everything up to `seq`. Takes over the session even if its old connection still looks
    /// alive. `None` when the session is unknown, expired, someone else's, or can no longer replay
    /// everything after `seq`.
    pub fn resume(&self, key: &str, user: u64, token: &str, seq: u64) -> Option<Resumed> {
        let mut sessions = self.lock();
        self.expire(&mut sessions);
        let (&sid, s) = sessions.iter_mut().find(|(_, s)| s.key == key)?;
        if s.user != user || seq < s.floor || seq > s.seq {
            return None;
        }
        let (tx, rx) = unbounded_channel();
        let conn = self.next.fetch_add(1, Ordering::Relaxed);
        let mut replay: Vec<Dispatch> = s.buffer.iter().filter(|e| e.s > seq).cloned().collect();
        s.tx = None;
        s.conn = conn;
        s.detached_at = None;
        s.token = token.into();
        s.afk = false;
        s.push("RESUMED", &Arc::from("null"));
        replay.extend(s.buffer.back().cloned());
        s.tx = Some(tx);
        Some(Resumed {
            sid,
            conn,
            rx,
            replay,
        })
    }

    pub fn set_status(&self, sid: u64, status: Status) {
        if let Some(s) = self.lock().get_mut(&sid) {
            s.status = status;
        }
    }

    /// The client of session `sid` went to the background (`afk`) or came back.
    pub fn set_afk(&self, sid: u64, afk: bool) {
        if let Some(s) = self.lock().get_mut(&sid) {
            s.afk = afk;
        }
    }

    /// Whether the device signed in with `token` has its app open: an attached session, not in
    /// the background.
    pub fn device_active(&self, user: u64, token: &str) -> bool {
        self.lock()
            .values()
            .any(|s| s.user == user && s.attached() && !s.afk && &*s.token == token)
    }

    pub fn send_to(&self, users: &[u64], event: &'static str, payload_v: &Value) {
        let d = payload(payload_v);
        let mut sessions = self.lock();
        self.expire(&mut sessions);
        sessions.retain(|_, s| !users.contains(&s.user) || s.push(event, &d));
    }

    pub fn send_to_session(&self, sid: u64, event: &'static str, payload_v: &Value) {
        let mut sessions = self.lock();
        if let Some(s) = sessions.get_mut(&sid)
            && !s.push(event, &payload(payload_v))
        {
            sessions.remove(&sid);
        }
    }

    pub fn online(&self, user: u64) -> bool {
        self.lock().values().any(|s| s.user == user && s.attached())
    }

    /// Public status of `user`: `offline` without a session.
    pub fn status(&self, user: u64) -> &'static str {
        let sessions = self.lock();
        sessions
            .values()
            .filter(|s| s.user == user && s.attached())
            .map(|s| s.status)
            .max_by_key(|s| s.rank())
            .map_or("offline", Status::public)
    }

    /// Public status of every user who appears online.
    pub fn statuses(&self) -> HashMap<u64, &'static str> {
        let sessions = self.lock();
        let mut best: HashMap<u64, Status> = HashMap::new();
        for s in sessions.values().filter(|s| s.attached()) {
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
