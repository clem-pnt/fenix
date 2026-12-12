use std::{cell::RefCell, collections::HashMap};

use phoenix_model::Id;
use phoenix_ui_kit::context_menu::MenuItem;

thread_local! {
    static ANNOUNCE: RefCell<HashMap<Id, (bool, bool)>> = RefCell::new(HashMap::new());
}

pub fn announce_flags(channel: Id) -> (bool, bool) {
    ANNOUNCE.with(|a| a.borrow().get(&channel).copied().unwrap_or((true, true)))
}

pub fn set_announce(channel: Id, f: impl FnOnce(&mut (bool, bool))) {
    ANNOUNCE.with(|a| f(a.borrow_mut().entry(channel).or_insert((true, true))));
}

pub fn announcement_items(channel: Id, can_thread: bool) -> Vec<MenuItem> {
    let (thread, publish) = announce_flags(channel);
    let thread_item = if can_thread {
        MenuItem::check(
            phoenix_i18n::t!("announce.create_thread"),
            thread,
            move |_, w, _| {
                set_announce(channel, |f| f.0 = !f.0);
                w.refresh();
            },
        )
    } else {
        MenuItem::disabled(phoenix_i18n::t!("announce.create_thread"), None)
    };
    vec![
        thread_item,
        MenuItem::check(
            phoenix_i18n::t!("announce.publish"),
            publish,
            move |_, w, _| {
                set_announce(channel, |f| f.1 = !f.1);
                w.refresh();
            },
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn announcement_options_default_on_and_toggle_locally() {
        let ch = Id(42);
        assert_eq!(announce_flags(ch), (true, true));
        set_announce(ch, |f| f.1 = false);
        assert_eq!(announce_flags(ch), (true, false));
        assert_eq!(announce_flags(Id(43)), (true, true));
    }
}
