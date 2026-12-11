use std::{
    collections::HashMap,
    sync::{Arc, OnceLock},
};

use parking_lot::Mutex;
use phoenix_api::models as api;

use phoenix_model::Id;

pub use phoenix_api::models::Component as Comp;
pub use phoenix_backend::types::poll::{Emoji, PollAnswer, PollView};

#[derive(Clone, Debug, PartialEq)]
pub struct Parts {
    pub app: Id,
    pub flags: u64,
    pub components: Vec<Comp>,
    pub poll: Option<PollView>,
}

#[derive(Clone, Debug)]
pub struct InteractionInfo {
    pub app_name: String,
    pub guild_owner: Option<Id>,
    pub user_owner: Option<Id>,
    pub user: Option<phoenix_model::User>,
}

pub const GUILD_INSTALL: &str = "0";
pub const USER_INSTALL: &str = "1";

pub fn interaction_of(m: &api::Message) -> Option<InteractionInfo> {
    let meta = m.interaction_metadata.as_ref()?;
    let owner = |k: &str| {
        meta.authorizing_integration_owners
            .get(k)
            .filter(|s| s.0 != 0)
            .map(|s| Id(s.0))
    };
    Some(InteractionInfo {
        app_name: m.author.username.clone(),
        guild_owner: owner(GUILD_INSTALL),
        user_owner: owner(USER_INSTALL),
        user: meta.user.as_ref().map(crate::convert::user),
    })
}

fn interactions() -> &'static Mutex<HashMap<u64, InteractionInfo>> {
    static I: OnceLock<Mutex<HashMap<u64, InteractionInfo>>> = OnceLock::new();
    I.get_or_init(Default::default)
}

pub fn interaction_info(msg: Id) -> Option<InteractionInfo> {
    interactions().lock().get(&msg.0).cloned()
}

fn slot() -> &'static Mutex<HashMap<u64, Arc<Parts>>> {
    static S: OnceLock<Mutex<HashMap<u64, Arc<Parts>>>> = OnceLock::new();
    S.get_or_init(Default::default)
}

const MAX_STORED: usize = 2048;

fn insert_bounded<V>(map: &mut HashMap<u64, V>, id: u64, val: V) {
    if map.len() >= MAX_STORED
        && !map.contains_key(&id)
        && let Some(&old) = map.keys().min()
    {
        map.remove(&old);
    }
    map.insert(id, val);
}

pub fn record(m: &api::Message) {
    let app = m
        .application_id
        .or(m.webhook_id)
        .map(|s| s.0)
        .unwrap_or(m.author.id.0);
    if let Some(info) = interaction_of(m) {
        insert_bounded(&mut interactions().lock(), m.id.0, info);
    }
    let components = m.components.clone();
    let poll = m.poll.as_ref().and_then(PollView::from_value);
    if components.is_empty() && poll.is_none() {
        return;
    }
    let parts = Parts {
        app: Id(app),
        flags: m.flags,
        components,
        poll,
    };
    insert_bounded(&mut slot().lock(), m.id.0, Arc::new(parts));
}

pub fn get(msg: Id) -> Option<Arc<Parts>> {
    slot().lock().get(&msg.0).cloned()
}

pub fn update_poll(msg: Id, f: impl FnOnce(&mut PollView)) -> bool {
    let mut map = slot().lock();
    let Some(p) = map.get_mut(&msg.0) else {
        return false;
    };
    let mut parts = (**p).clone();
    let Some(poll) = parts.poll.as_mut() else {
        return false;
    };
    f(poll);
    *p = Arc::new(parts);
    true
}

pub fn insert(msg: Id, parts: Parts) {
    slot().lock().insert(msg.0, Arc::new(parts));
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn interaction_info_follows_the_client() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../phoenix-api/tests/fixtures/message_create.json"
        );
        let mut raw: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let plain: api::Message = serde_json::from_value(raw.clone()).unwrap();
        assert!(interaction_of(&plain).is_none());
        raw["interaction_metadata"] = json!({"id": "1", "type": 2, "user": {"id": "9", "username": "ann"}, "authorizing_integration_owners": {"0": "77", "1": "9"}});
        let m: api::Message = serde_json::from_value(raw).unwrap();
        let info = interaction_of(&m).unwrap();
        assert_eq!(
            (info.guild_owner, info.user_owner),
            (Some(Id(77)), Some(Id(9)))
        );
        assert_eq!(info.user.map(|u| u.id), Some(Id(9)));
        assert_eq!(info.app_name, m.author.username);
    }

    #[test]
    fn poll_counts_and_votes() {
        let v = json!({"question":{"text":"Q?"},"allow_multiselect":false,
            "answers":[{"answer_id":1,"poll_media":{"text":"Yes"}},{"answer_id":2,"poll_media":{"text":"No"}}],
            "expiry":"2030-01-01T00:00:00+00:00",
            "results":{"is_finalized":false,"answer_counts":[{"id":1,"count":3,"me_voted":true}]}});
        let mut p = PollView::from_value(&v).unwrap();
        assert_eq!(p.total(), 3);
        assert!(p.voted());
        assert!(!p.ended(0));
        p.apply_vote(2, true, false);
        assert_eq!(p.answers[1].count, 1);
        p.apply_vote(1, false, true);
        assert!(!p.voted());
        p.apply_gateway_vote(1, false, true);
        assert_eq!(p.answers[0].count, 2);
        p.apply_gateway_vote(2, true, true);
        assert_eq!((p.answers[1].count, p.answers[1].me), (2, true));
    }

    #[test]
    fn insert_bounded_evicts_oldest_snowflake() {
        let mut map = HashMap::new();
        for i in 1..=(MAX_STORED as u64 + 10) {
            insert_bounded(&mut map, i, i);
        }
        assert_eq!(map.len(), MAX_STORED);
        assert!(!map.contains_key(&1));
        assert!(map.contains_key(&(MAX_STORED as u64 + 10)));
    }
}
