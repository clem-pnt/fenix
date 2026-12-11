use std::collections::HashMap;

use phoenix_model::{Id, Message};

pub fn call_voice_state(calls: &mut HashMap<Id, Vec<Id>>, dm: Option<Id>, user: Id) {
    for users in calls.values_mut() {
        users.retain(|u| *u != user);
    }
    calls.retain(|_, users| !users.is_empty());
    if let Some(c) = dm {
        calls.entry(c).or_default().push(user);
    }
}

pub fn first_unread(msgs: &[Message], last: Id, me: Id) -> Option<Id> {
    msgs.iter()
        .find(|m| m.id > last && m.author != me)
        .map(|m| m.id)
}

#[cfg(test)]
mod moved_tests {
    use super::*;

    #[test]
    fn dm_voice_states_move_between_calls() {
        let mut calls = HashMap::new();
        call_voice_state(&mut calls, Some(Id(4)), Id(1));
        call_voice_state(&mut calls, Some(Id(4)), Id(2));
        assert_eq!(calls[&Id(4)], [Id(1), Id(2)]);
        call_voice_state(&mut calls, Some(Id(5)), Id(1));
        assert_eq!(calls[&Id(4)], [Id(2)]);
        assert_eq!(calls[&Id(5)], [Id(1)]);
        call_voice_state(&mut calls, None, Id(2));
        assert!(!calls.contains_key(&Id(4)));
    }

    #[test]
    fn unread_marker_skips_own() {
        let mk = |id, author| Message {
            id: Id(id),
            author: Id(author),
            ..Default::default()
        };
        let msgs = [mk(1, 5), mk(2, 1), mk(3, 5)];
        assert_eq!(first_unread(&msgs, Id(1), Id(1)), Some(Id(3)));
        assert_eq!(first_unread(&msgs, Id(3), Id(1)), None);
    }
}
