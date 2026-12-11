pub use phoenix_backend::types::home::{
    ChannelExtra, GuildFolder, InviteKind, InvitePreview, InviteUser, NavEvent, NavReply,
    NavRequest, RelAction, Relationship, RelationshipKind,
};

pub use phoenix_home_ui::prefs::NavPrefs;
pub use phoenix_home_ui::requests::invite::invite_code;
pub use phoenix_home_ui::state::{
    FriendsTab, HomeView, InviteDialog, NavState, Overlay, ScrollPosition,
};

pub fn prefs_path() -> Option<std::path::PathBuf> {
    if crate::demo_account::active() {
        return None;
    }
    crate::paths::config_file("navigation.txt")
}

pub fn load_prefs() -> NavPrefs {
    prefs_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|s| NavPrefs::parse(&s))
        .unwrap_or_default()
}

pub fn store_prefs(prefs: &NavPrefs) {
    if phoenix_api::rest::guard::agent_session() {
        return;
    }
    let Some(p) = prefs_path() else { return };
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(p, prefs.serialize());
}
