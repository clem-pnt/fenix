use gpui::SharedString;

pub const GROUP_DM_MAX: usize = 9;

pub fn picker_texts(existing: bool, group: bool, picked: usize) -> (SharedString, SharedString) {
    match (existing, group) {
        (false, _) => (
            phoenix_i18n::t!("groupdm.title_new"),
            if picked > 1 {
                phoenix_i18n::t!("groupdm.create_group")
            } else {
                phoenix_i18n::t!("groupdm.create")
            },
        ),
        (true, false) => (
            phoenix_i18n::t!("groupdm.title_dm"),
            phoenix_i18n::t!("groupdm.create_group"),
        ),
        (true, true) => (
            phoenix_i18n::t!("groupdm.title_group"),
            phoenix_i18n::t!("groupdm.add"),
        ),
    }
}

pub fn picker_room(picked: usize, with: usize) -> usize {
    GROUP_DM_MAX.saturating_sub(picked + with)
}

pub fn thread_name_matches(name: &str, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    q.is_empty() || name.to_lowercase().contains(&q)
}

pub fn facepile_more(preview: usize, count: u32) -> Option<String> {
    const MAX: u32 = 50;
    if count >= MAX {
        Some(format!("{MAX}+"))
    } else if count as usize > preview {
        Some(format!("+{}", count as usize - preview))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use phoenix_i18n::t_in;

    #[test]
    fn add_to_dm_popout_follows_the_client_titles_and_actions() {
        let _ = picker_texts(false, false, 1);
        assert_eq!(
            t_in("en-US", "groupdm.title_new", &[]).as_ref(),
            "New Message"
        );
        assert_eq!(t_in("en-US", "groupdm.title_dm", &[]).as_ref(), "Add to DM");
        assert_eq!(
            t_in("en-US", "groupdm.title_group", &[]).as_ref(),
            "Invite to Group DM"
        );
        assert_eq!(t_in("fr", "groupdm.add", &[]).as_ref(), "Ajouter");
    }

    #[test]
    fn thread_search_is_case_insensitive() {
        assert!(thread_name_matches(
            "[Test Phoenix] Fil autonome",
            "  fil AUTO "
        ));
        assert!(thread_name_matches("x", ""));
        assert!(!thread_name_matches("abc", "z"));
    }

    #[test]
    fn facepile_pill() {
        assert_eq!(facepile_more(3, 3), None);
        assert_eq!(facepile_more(3, 0), None);
        assert_eq!(facepile_more(3, 7).as_deref(), Some("+4"));
        assert_eq!(facepile_more(3, 50).as_deref(), Some("50+"));
    }
}
