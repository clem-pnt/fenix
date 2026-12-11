use gpui::SharedString;
use phoenix_api::rest::favorites::Favorites;
use phoenix_model::{Channel, ChannelKind, Id};

pub const GUILD: Id = Id(373);

pub fn category(id: Id) -> Channel {
    Channel {
        id,
        guild: Some(GUILD),
        parent: None,
        name: SharedString::default(),
        topic: None,
        kind: ChannelKind::Category,
        position: 0,
        unread: false,
        muted: false,
        mentions: 0,
        voice_users: Vec::new(),
    }
}

pub fn wire_type(ch: &Channel, group_dm: bool) -> u32 {
    match (ch.guild, ch.kind) {
        (None, _) if group_dm => 3,
        (None, _) => 1,
        (_, ChannelKind::Voice) => 2,
        (_, ChannelKind::Category) => 4,
        (_, ChannelKind::Announcement) => 5,
        (_, ChannelKind::Stage) => 13,
        (_, ChannelKind::Forum) => 15,
        _ => 0,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutoAdd {
    PerGuild,
    OwnCategory,
    Never,
}

pub const PRUNE_DAYS: [u32; 3] = [0, 7, 14];
pub const AUTO_ADDED: &str = "Auto-Added Threads";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThreadPrefs {
    pub auto_add: AutoAdd,
    pub prune: bool,
    pub days: u32,
    pub all: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadSettings {
    pub initial: ThreadPrefs,
    pub draft: ThreadPrefs,
    pub error: bool,
}

pub fn thread_prefs(f: &Favorites) -> ThreadPrefs {
    let enabled = f.guild_enabled();
    let auto_add = match (
        enabled,
        f.auto_add_joined_threads,
        f.auto_add_joined_threads_per_guild,
    ) {
        (true, true, true) => AutoAdd::PerGuild,
        (true, true, false) => AutoAdd::OwnCategory,
        _ => AutoAdd::Never,
    };
    ThreadPrefs {
        auto_add,
        prune: f.prune_inactive_threads.as_ref().is_none_or(|b| b.value) && enabled,
        days: f.prune_inactive_threads_days,
        all: f.prune_all_favorited_threads,
    }
}

impl ThreadSettings {
    pub fn can_save(&self) -> bool {
        let (a, b) = (self.initial, self.draft);
        a.auto_add != b.auto_add
            || a.prune != b.prune
            || (b.prune && (a.days != b.days || a.all != b.all))
    }
}

pub fn apply_thread_prefs(
    f: &mut Favorites,
    initial: ThreadPrefs,
    p: ThreadPrefs,
    new_category: u64,
    nitro: bool,
) -> Result<(), usize> {
    let on = p.auto_add != AutoAdd::Never;
    let per_guild = p.auto_add == AutoAdd::PerGuild;
    if p.auto_add != initial.auto_add
        || f.auto_add_joined_threads != on
        || f.auto_add_joined_threads_per_guild != per_guild
    {
        if p.auto_add == AutoAdd::OwnCategory && f.category_named(AUTO_ADDED).is_none() {
            if let Some(limit) = f.limit_reached(phoenix_api::rest::favorites::CATEGORY, nitro) {
                return Err(limit);
            }
            f.create_category(AUTO_ADDED, new_category);
        }
        f.auto_add_joined_threads = on;
        f.auto_add_joined_threads_per_guild = per_guild;
    }
    f.prune_inactive_threads = Some(phoenix_api::rest::settings::BoolValue { value: p.prune });
    if p.prune {
        f.prune_inactive_threads_days = p.days;
        f.prune_all_favorited_threads = p.all;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thread_prefs_follow_the_favorite_store() {
        let mut f = Favorites::default();
        assert_eq!(
            thread_prefs(&f),
            ThreadPrefs {
                auto_add: AutoAdd::Never,
                prune: false,
                days: 0,
                all: false
            }
        );
        f.set_guild_visible(true);
        f.auto_add_joined_threads = true;
        assert_eq!(thread_prefs(&f).auto_add, AutoAdd::OwnCategory);
        assert!(thread_prefs(&f).prune);
        f.auto_add_joined_threads_per_guild = true;
        assert_eq!(thread_prefs(&f).auto_add, AutoAdd::PerGuild);
    }

    #[test]
    fn own_category_mode_creates_the_auto_added_category_once() {
        let mut f = Favorites::default();
        f.set_guild_visible(true);
        let init = thread_prefs(&f);
        let want = ThreadPrefs {
            auto_add: AutoAdd::OwnCategory,
            prune: true,
            days: 7,
            all: true,
        };
        apply_thread_prefs(&mut f, init, want, 42, true).unwrap();
        assert!(f.auto_add_joined_threads && !f.auto_add_joined_threads_per_guild);
        assert_eq!(f.category_named(AUTO_ADDED), Some(42));
        assert_eq!(
            (f.prune_inactive_threads_days, f.prune_all_favorited_threads),
            (7, true)
        );
        apply_thread_prefs(&mut f, init, want, 43, true).unwrap();
        assert_eq!(f.favorite_channels.len(), 1);
        let off = ThreadPrefs {
            prune: false,
            days: 14,
            ..want
        };
        apply_thread_prefs(&mut f, want, off, 44, true).unwrap();
        assert_eq!(
            f.prune_inactive_threads.as_ref().map(|b| b.value),
            Some(false)
        );
        assert_eq!(f.prune_inactive_threads_days, 7);
    }

    #[test]
    fn save_needs_a_change() {
        let p = ThreadPrefs {
            auto_add: AutoAdd::Never,
            prune: false,
            days: 0,
            all: false,
        };
        let mut s = ThreadSettings {
            initial: p,
            draft: p,
            error: false,
        };
        assert!(!s.can_save());
        s.draft.days = 7;
        assert!(!s.can_save());
        s.draft.prune = true;
        assert!(s.can_save());
    }

    #[test]
    fn wire_types_follow_the_client_enum() {
        let mut ch = category(Id(1));
        ch.guild = Some(Id(2));
        ch.kind = ChannelKind::Text;
        assert_eq!(wire_type(&ch, false), 0);
        ch.kind = ChannelKind::Voice;
        assert_eq!(wire_type(&ch, false), 2);
        ch.kind = ChannelKind::Stage;
        assert_eq!(wire_type(&ch, false), 13);
        ch.kind = ChannelKind::Forum;
        assert_eq!(wire_type(&ch, false), 15);
        ch.guild = None;
        assert_eq!(wire_type(&ch, false), 1);
        assert_eq!(wire_type(&ch, true), 3);
    }
}
