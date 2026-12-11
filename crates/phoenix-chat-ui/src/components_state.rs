use std::collections::{HashMap, HashSet};

use phoenix_api::models as api;
use phoenix_model::Id;

pub type SelectKey = (Id, String);

#[derive(Default)]
pub struct ComponentsUi {
    pub modal: Option<crate::interaction_modal::ModalView>,
    pub open_select: Option<SelectKey>,
    pub select_values: HashMap<SelectKey, Vec<String>>,
    pub poll_choice: HashMap<Id, HashSet<u32>>,
    pub poll_show_results: HashSet<Id>,
    pub pending: HashSet<SelectKey>,
    pub last_target: Option<(Option<Id>, Id)>,
}

pub fn auto_options<'a>(
    kind: api::SelectKind,
    users: impl Iterator<Item = (Id, &'a str)>,
    roles: impl Iterator<Item = (Id, &'a str)>,
    channels: impl Iterator<Item = (Id, &'a str)>,
) -> Vec<api::SelectOption> {
    use api::SelectKind as K;
    let opt = |label: String, value: u64| api::SelectOption {
        label,
        value: value.to_string(),
        ..Default::default()
    };
    let mut out = Vec::new();
    if matches!(kind, K::User | K::Mentionable) {
        out.extend(users.map(|(id, name)| opt(name.to_string(), id.0)));
    }
    if matches!(kind, K::Role | K::Mentionable) {
        out.extend(roles.map(|(id, name)| opt(format!("@{name}"), id.0)));
    }
    if kind == K::Channel {
        out.extend(channels.map(|(id, name)| opt(format!("#{name}"), id.0)));
    }
    out.truncate(25);
    out
}

pub fn toggle_select(
    open: &mut Option<SelectKey>,
    values: &HashMap<SelectKey, Vec<String>>,
    key: SelectKey,
    max: u32,
) -> Option<Vec<String>> {
    let was_open = open.as_ref() == Some(&key);
    let send = if was_open && max > 1 {
        values.get(&key).cloned()
    } else {
        None
    };
    *open = if was_open { None } else { Some(key) };
    send
}

pub fn pick_option(
    open: &mut Option<SelectKey>,
    values: &mut HashMap<SelectKey, Vec<String>>,
    key: SelectKey,
    value: String,
    max: u32,
) -> Option<Vec<String>> {
    if max <= 1 {
        values.insert(key, vec![value.clone()]);
        *open = None;
        return Some(vec![value]);
    }
    let v = values.entry(key).or_default();
    if let Some(p) = v.iter().position(|x| *x == value) {
        v.remove(p);
    } else if (v.len() as u32) < max {
        v.push(value);
    }
    None
}

pub fn tick_answer(set: &mut HashSet<u32>, answer: u32, multi: bool) {
    if multi {
        if !set.remove(&answer) {
            set.insert(answer);
        }
    } else {
        *set = HashSet::from([answer]);
    }
}

pub fn set_shown(shown: &mut HashSet<Id>, msg: Id, on: bool) {
    if on {
        shown.insert(msg);
    } else {
        shown.remove(&msg);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_select_sends_on_close_and_single_sends_on_pick() {
        let key = (Id(1), "a".to_string());
        let mut open = None;
        let mut values = HashMap::new();
        assert_eq!(toggle_select(&mut open, &values, key.clone(), 3), None);
        assert_eq!(
            pick_option(&mut open, &mut values, key.clone(), "x".into(), 3),
            None
        );
        assert_eq!(
            pick_option(&mut open, &mut values, key.clone(), "y".into(), 3),
            None
        );
        assert_eq!(
            pick_option(&mut open, &mut values, key.clone(), "x".into(), 3),
            None
        );
        assert_eq!(
            toggle_select(&mut open, &values, key.clone(), 3),
            Some(vec!["y".to_string()])
        );
        assert!(open.is_none());
        assert_eq!(
            pick_option(&mut open, &mut values, key.clone(), "z".into(), 1),
            Some(vec!["z".to_string()])
        );
    }

    #[test]
    fn single_choice_polls_replace_the_tick() {
        let mut set = HashSet::new();
        tick_answer(&mut set, 1, false);
        tick_answer(&mut set, 2, false);
        assert_eq!(set, HashSet::from([2]));
        tick_answer(&mut set, 3, true);
        tick_answer(&mut set, 2, true);
        assert_eq!(set, HashSet::from([3]));
    }

    #[test]
    fn auto_options_cap_at_25_and_prefix_roles_and_channels() {
        let users: Vec<(Id, &str)> = (0..30).map(|i| (Id(i), "u")).collect();
        assert_eq!(
            auto_options(
                api::SelectKind::User,
                users.into_iter(),
                std::iter::empty(),
                std::iter::empty()
            )
            .len(),
            25
        );
        let o = auto_options(
            api::SelectKind::Mentionable,
            std::iter::empty(),
            [(Id(2), "mod")].into_iter(),
            [(Id(3), "c")].into_iter(),
        );
        assert_eq!(
            o.iter().map(|o| o.label.as_str()).collect::<Vec<_>>(),
            vec!["@mod"]
        );
        let o = auto_options(
            api::SelectKind::Channel,
            std::iter::empty(),
            std::iter::empty(),
            [(Id(3), "c")].into_iter(),
        );
        assert_eq!((o[0].label.as_str(), o[0].value.as_str()), ("#c", "3"));
    }
}
