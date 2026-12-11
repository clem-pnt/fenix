use std::sync::atomic::{AtomicBool, Ordering};

static OFFLINE: AtomicBool = AtomicBool::new(false);

pub fn set(on: bool) {
    OFFLINE.store(on, Ordering::SeqCst);
}

pub fn active() -> bool {
    OFFLINE.load(Ordering::SeqCst)
}

fn refusal_when(on: bool, method: &reqwest::Method, path: &str) -> Option<crate::Error> {
    on.then(|| crate::rest::guard::blocked(method, path))
}

pub fn refusal(method: &reqwest::Method, path: &str) -> Option<crate::Error> {
    refusal_when(active(), method, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_mode_refuses_every_method_including_reads() {
        for m in [
            reqwest::Method::GET,
            reqwest::Method::POST,
            reqwest::Method::PATCH,
            reqwest::Method::DELETE,
        ] {
            assert!(refusal_when(true, &m, "/users/@me").is_some_and(|e| e.is_write_blocked()));
            assert!(refusal_when(false, &m, "/users/@me").is_none());
        }
        assert!(!active());
    }
}
