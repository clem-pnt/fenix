use std::sync::atomic::{AtomicU8, Ordering};

use parking_lot::RwLock;

pub const ID: &str = "app-test";
pub const PREF_ID: &str = "app-test-id";
pub const PREF_PROXY: &str = "app-test-proxy";
pub const PREF_PORT: &str = "app-test-port";
pub const MAX_ID_LEN: usize = 19;
pub const MAX_PORT_LEN: usize = 5;
pub const DEFAULT_PORT: &str = "8080";
pub const ACTIVITY_HOST: &str = "discordsays.com";
pub const NO_ACCESS: &str = "Do not have access!";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Active {
    pub app: u64,
    pub name: String,
    pub origin: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Open,
    Reset,
}

static ACTIVE: RwLock<Option<Active>> = RwLock::new(None);
static REQUEST: AtomicU8 = AtomicU8::new(0);

pub fn is_active() -> bool {
    ACTIVE.read().is_some()
}

pub fn active() -> Option<Active> {
    ACTIVE.read().clone()
}

pub fn set_active(a: Option<Active>) {
    *ACTIVE.write() = a;
}

pub fn request(on: bool) {
    REQUEST.store(if on { 1 } else { 2 }, Ordering::Relaxed);
}

pub fn take_request() -> Option<Request> {
    match REQUEST.swap(0, Ordering::Relaxed) {
        1 => Some(Request::Open),
        2 => Some(Request::Reset),
        _ => None,
    }
}

pub fn valid_id(s: &str) -> bool {
    s.chars().all(|c| c.is_ascii_digit())
}

pub fn can_submit(id: &str, localhost: bool, port: &str) -> bool {
    valid_id(id) && !id.is_empty() && !(localhost && port.is_empty())
}

pub fn origin_url(localhost: bool, port: &str, id: &str) -> String {
    if localhost {
        format!("https://localhost:{port}")
    } else {
        format!("https://{id}.{ACTIVITY_HOST}")
    }
}

pub fn path(app: u64) -> String {
    format!("/activities/{app}/test-mode")
}

pub fn rpc_path(app: u64) -> String {
    format!("/oauth2/applications/{app}/rpc")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_follows_the_client_pattern() {
        assert!(valid_id(""));
        assert!(valid_id("1234567890123456789"));
        assert!(!valid_id("12a"));
        assert!(!valid_id(" 1"));
        assert!(!can_submit("", true, "8080"));
        assert!(!can_submit("123", true, ""));
        assert!(can_submit("123", false, ""));
        assert!(can_submit("123", true, "8080"));
    }

    #[test]
    fn origin_matches_the_client() {
        assert_eq!(origin_url(true, "8080", "42"), "https://localhost:8080");
        assert_eq!(
            origin_url(false, "8080", "42"),
            "https://42.discordsays.com"
        );
        assert_eq!(path(42), "/activities/42/test-mode");
    }

    #[test]
    fn requests_are_taken_once() {
        request(true);
        assert_eq!(take_request(), Some(Request::Open));
        assert_eq!(take_request(), None);
        request(false);
        assert_eq!(take_request(), Some(Request::Reset));
        set_active(Some(Active {
            app: 1,
            name: "a".into(),
            origin: None,
        }));
        assert!(is_active());
        set_active(None);
        assert!(!is_active());
    }
}
