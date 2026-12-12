use std::{cell::Cell, path::PathBuf, time::Instant};

use gpui::SharedString;

use crate::{
    app::PhoenixApp,
    model::{ChannelKind, Id},
};

pub use phoenix_chat_ui::panels_view::Zone;

thread_local! {
    static DRAG: Cell<Option<(Zone, Instant, Instant)>> = const { Cell::new(None) };
    static SHIFT: Cell<bool> = const { Cell::new(false) };
}

pub fn drag_moved(zone: Zone, inside: bool, shift: bool) -> bool {
    let now = Instant::now();
    let shift_changed = SHIFT.replace(shift) != shift;
    match (inside, DRAG.get()) {
        (true, Some((z, start, last)))
            if z == zone && now.duration_since(last).as_secs_f32() < 1. =>
        {
            DRAG.set(Some((zone, start, now)));
            shift_changed
        }
        (true, _) => {
            DRAG.set(Some((zone, now, now)));
            true
        }
        (false, Some((z, ..))) if z == zone => {
            DRAG.set(None);
            false
        }
        (false, _) => false,
    }
}

pub fn drag_start(zone: Zone) -> Option<Instant> {
    DRAG.get()
        .filter(|(z, ..)| *z == zone)
        .map(|(_, start, _)| start)
}

pub fn shift_held() -> bool {
    SHIFT.get()
}

pub fn ended() {
    DRAG.set(None);
    SHIFT.set(false);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Text,
    Thread,
    Voice,
    Dm,
    Group,
}

pub fn destination_label(kind: Kind, name: &str) -> String {
    match kind {
        Kind::Text => format!("#{name}"),
        Kind::Thread => format!("\"{name}\""),
        Kind::Voice | Kind::Group => name.to_string(),
        Kind::Dm => format!("@{name}"),
    }
}

pub fn title_for(kind: Kind, name: &str, shift: bool) -> SharedString {
    if shift {
        crate::t!("chat.upload_instant")
    } else {
        crate::t!("chat.upload_to", name = destination_label(kind, name))
    }
}

pub fn all_files(paths: &[PathBuf]) -> bool {
    !paths.is_empty() && paths.iter().all(|p| p.is_file())
}

fn kind_of(app: &PhoenixApp, ch: &crate::model::Channel) -> Kind {
    if ch.guild.is_none() {
        return if crate::ui::dm_profile_panel::is_group_dm(app, ch.id) {
            Kind::Group
        } else {
            Kind::Dm
        };
    }
    if app.nav.thread_parent(ch.id).is_some() || !app.channels.contains_key(&ch.id) {
        return Kind::Thread;
    }
    match ch.kind {
        ChannelKind::Voice | ChannelKind::Stage => Kind::Voice,
        _ => Kind::Text,
    }
}

pub fn accepts(app: &PhoenixApp, channel: Id) -> bool {
    let Some(ch) = app
        .channels
        .get(&channel)
        .or_else(|| app.nav.find_thread(channel))
    else {
        return false;
    };
    if ch.guild.is_some_and(crate::ui::join_flow::is_lurking) {
        return false;
    }
    !app.nav
        .extras
        .get(&channel)
        .is_some_and(|x| x.send_blocked || x.attach_blocked)
}

pub fn hidden_by_layers(app: &PhoenixApp, zone: Zone, cx: &gpui::App) -> bool {
    app.settings.is_some()
        || crate::actions::with_modal(|m| m.is_some())
        || (zone == Zone::Chat && super::slash::command_active(app, cx))
}

pub fn invalid_type_modal() {
    use crate::ui::modals::{Form, Modal};
    crate::actions::open_modal(
        Modal::Form(Form {
            title: crate::t!("chat.upload_invalid_title"),
            subtitle: Some(crate::t!("chat.upload_invalid_help")),
            fields: Vec::new(),
            choices: Vec::new(),
            choice: None,
            check: None,
            submit: crate::t!("forum.got_it"),
            danger: false,
            on_submit: std::rc::Rc::new(|_, _, _, _| {}),
            preview: None,
            width: 440.,
        }),
        None,
    );
}

pub fn title(app: &PhoenixApp, channel: Id, zone: Zone, cx: &gpui::App) -> Option<SharedString> {
    if !accepts(app, channel) || hidden_by_layers(app, zone, cx) {
        return None;
    }
    let ch = app
        .channels
        .get(&channel)
        .or_else(|| app.nav.find_thread(channel))?;
    let kind = kind_of(app, ch);
    let name = match kind {
        Kind::Dm | Kind::Group => crate::ui::dm_profile_panel::channel_name(app, ch),
        _ => ch.name.clone(),
    };
    Some(title_for(kind, &name, shift_held()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn destination_follows_the_client_channel_name_rules() {
        assert_eq!(destination_label(Kind::Text, "général"), "#général");
        assert_eq!(destination_label(Kind::Thread, "bugs"), "\"bugs\"");
        assert_eq!(destination_label(Kind::Voice, "vocal"), "vocal");
        assert_eq!(destination_label(Kind::Dm, "Lester"), "@Lester");
        assert_eq!(destination_label(Kind::Group, "Amis"), "Amis");
    }

    #[test]
    fn file_manager_uri_lists_become_paths() {
        let kde = "# dropped from Dolphin\r\nfile:///home/y/%C3%A9t%C3%A9%20photo.png\r\nfile://localhost/tmp/b.txt\r\n";
        assert_eq!(
            crate::ui::chat::state::file_uris(kde),
            Some(vec![
                PathBuf::from("/home/y/été photo.png"),
                PathBuf::from("/tmp/b.txt")
            ])
        );
        assert_eq!(
            crate::ui::chat::state::file_uris("https://chat.example.org/x"),
            None
        );
    }

    #[test]
    fn shift_switches_to_insta_upload_title() {
        assert_eq!(
            title_for(Kind::Text, "x", true),
            crate::t!("chat.upload_instant")
        );
        assert_eq!(
            title_for(Kind::Text, "x", false),
            crate::t!("chat.upload_to", name = "#x")
        );
    }

    #[test]
    fn a_folder_in_the_drop_refuses_the_whole_drop() {
        let dir = std::env::temp_dir().join(format!("phx-drop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.png");
        std::fs::write(&file, b"x").unwrap();
        assert!(all_files(std::slice::from_ref(&file)));
        assert!(!all_files(&[file.clone(), dir.clone()]));
        assert!(!all_files(&[]));
        assert!(!all_files(&[dir.join("missing.txt")]));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn drag_state_replays_per_zone_and_tracks_shift() {
        ended();
        assert!(drag_moved(Zone::Chat, true, false));
        let start = drag_start(Zone::Chat).unwrap();
        assert!(!drag_moved(Zone::Chat, true, false));
        assert_eq!(drag_start(Zone::Chat), Some(start));
        assert!(drag_start(Zone::Thread).is_none());
        assert!(drag_moved(Zone::Chat, true, true));
        assert!(shift_held());
        assert!(drag_moved(Zone::Thread, true, true));
        assert!(drag_start(Zone::Chat).is_none());
        assert!(!drag_moved(Zone::Chat, false, true));
        assert!(drag_start(Zone::Thread).is_some());
        ended();
        assert!(drag_start(Zone::Thread).is_none() && !shift_held());
    }
}
