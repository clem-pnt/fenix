use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

use phoenix_api::gateway::{ForumUnreads, GatewayEvent};

pub const MAX_REQUEST: usize = 180;

#[derive(Default)]
struct Store {
    counts: HashMap<u64, u32>,
    requested: HashSet<u64>,
}

static STORE: LazyLock<Mutex<Store>> = LazyLock::new(Default::default);

pub fn apply(f: &ForumUnreads) {
    if f.permission_denied {
        return;
    }
    let Ok(mut s) = STORE.lock() else { return };
    for t in &f.threads {
        if let Some(n) = t.count {
            s.counts.insert(t.thread_id.0, n);
        }
    }
}

pub fn on_gateway(ev: &GatewayEvent) {
    match ev {
        GatewayEvent::ForumUnreads(f) => apply(f),
        GatewayEvent::Ready(_) => {
            if let Ok(mut s) = STORE.lock() {
                *s = Store::default();
            }
        }
        GatewayEvent::MessageCreate(m) => {
            if let Ok(mut s) = STORE.lock()
                && let Some(n) = s.counts.get_mut(&m.channel_id.0)
            {
                *n += 1;
            }
        }
        GatewayEvent::MessageAck(a) => {
            if let Ok(mut s) = STORE.lock() {
                s.counts.remove(&a.channel_id.0);
            }
        }
        _ => {}
    }
}

pub fn wanted(unread: impl IntoIterator<Item = (u64, Option<u64>)>) -> Vec<(u64, Option<u64>)> {
    let Ok(mut s) = STORE.lock() else {
        return Vec::new();
    };
    let out: Vec<_> = unread
        .into_iter()
        .filter(|(t, _)| !s.counts.contains_key(t) && !s.requested.contains(t))
        .take(MAX_REQUEST)
        .collect();
    s.requested.extend(out.iter().map(|(t, _)| *t));
    out
}

pub fn label(thread: u64, message_count: u32, unread: bool) -> Option<String> {
    if !unread {
        return None;
    }
    let n = STORE
        .lock()
        .ok()?
        .counts
        .get(&thread)
        .copied()
        .filter(|n| *n > 0);
    Some(match n.map(|n| n.min(message_count)) {
        None => "1+".into(),
        Some(n) if n >= 25 => "25+".into(),
        Some(n) => n.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoenix_api::gateway::parse_dispatch;

    #[test]
    fn forum_unread_counts_follow_the_client_store() {
        on_gateway(&parse_dispatch(
            "FORUM_UNREADS",
            r#"{"guild_id":"9","channel_id":"5","threads":[{"thread_id":"901","count":4},{"thread_id":"902","count":40},{"thread_id":"903","missing":true}]}"#,
        ));
        assert_eq!(label(901, 10, true).as_deref(), Some("4"));
        assert_eq!(label(901, 2, true).as_deref(), Some("2"));
        assert_eq!(label(902, 100, true).as_deref(), Some("25+"));
        assert_eq!(label(903, 3, true).as_deref(), Some("1+"));
        assert_eq!(label(901, 10, false), None);
        let w = wanted([(901, Some(1)), (904, Some(2)), (905, None)]);
        assert_eq!(w, vec![(904, Some(2)), (905, None)]);
        assert!(wanted([(904, Some(2))]).is_empty());
        on_gateway(&parse_dispatch(
            "MESSAGE_ACK",
            r#"{"channel_id":"901","message_id":"7"}"#,
        ));
        assert_eq!(label(901, 10, true).as_deref(), Some("1+"));
        let denied = parse_dispatch(
            "FORUM_UNREADS",
            r#"{"channel_id":"5","permission_denied":true,"threads":[{"thread_id":"906","count":3}]}"#,
        );
        on_gateway(&denied);
        assert_eq!(label(906, 10, true).as_deref(), Some("1+"));
    }
}
