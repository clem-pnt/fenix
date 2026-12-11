use gpui::SharedString;

use crate::rail::MediaState;

fn plural(one: &'static str, other: &'static str, n: u32) -> &'static str {
    if n == 1 { one } else { other }
}

pub fn guild(name: &str, mentions: u32, unread: bool, media: MediaState) -> SharedString {
    let mut label = if mentions > 0 {
        phoenix_i18n::t!(
            plural(
                "a11y.guild_mentions_one",
                "a11y.guild_mentions_other",
                mentions
            ),
            n = mentions,
            name = name
        )
        .to_string()
    } else if unread {
        phoenix_i18n::t!("a11y.guild_unread", name = name).to_string()
    } else {
        name.to_string()
    };
    let flags = [
        (media.active_event, "a11y.media_event"),
        (media.live_stage, "a11y.media_stage"),
        (media.screenshare, "a11y.media_screenshare"),
        (media.video, "a11y.media_video"),
        (media.audio, "a11y.media_voice"),
        (media.activity, "a11y.media_activity"),
    ];
    let parts: Vec<String> = flags
        .iter()
        .filter(|(on, _)| *on)
        .map(|(_, k)| phoenix_i18n::t!(*k).to_string())
        .collect();
    if !parts.is_empty() {
        label.push_str(", ");
        label.push_str(&parts.join(" "));
    }
    label.into()
}

pub fn folder(name: &str, mentions: u32) -> SharedString {
    let label = match mentions {
        0 => phoenix_i18n::t!("a11y.folder", name = name),
        1 => phoenix_i18n::t!("a11y.folder_mentions_one", name = name, n = mentions),
        _ => phoenix_i18n::t!("a11y.folder_mentions_other", name = name, n = mentions),
    };
    label.trim().to_string().into()
}

pub fn category(name: &str) -> SharedString {
    phoenix_i18n::t!("a11y.category", name = name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Element, IntoElement, Role, accesskit, div, prelude::*};
    use phoenix_ui_kit::a11y::{ChannelInfo, Kind, channel};

    fn node_of(element: impl IntoElement) -> accesskit::Node {
        let element = element.into_element();
        let mut node = accesskit::Node::new(element.a11y_role().unwrap_or(Role::Unknown));
        element.write_a11y_info(&mut node);
        node
    }

    #[test]
    fn guild_labels_follow_the_client_order() {
        let none = MediaState::default();
        assert_eq!(&*guild("Aperture", 0, false, none), "Aperture");
        assert_eq!(
            &*guild("Aperture", 0, true, none),
            "Unread messages, Aperture"
        );
        assert_eq!(&*guild("Aperture", 1, true, none), "1 mention, Aperture");
        assert_eq!(&*guild("Aperture", 3, false, none), "3 mentions, Aperture");
        let voice = MediaState {
            audio: true,
            ..Default::default()
        };
        assert_eq!(
            &*guild("Aperture", 0, true, voice),
            "Unread messages, Aperture, Voice call active"
        );
        let both = MediaState {
            audio: true,
            active_event: true,
            ..Default::default()
        };
        assert_eq!(
            &*guild("A", 0, false, both),
            "A, Scheduled event Voice call active"
        );
        assert_eq!(&*folder("Work", 0), "Work, folder");
        assert_eq!(&*folder("Work", 2), "Work, folder , 2 unread mentions");
    }

    #[test]
    fn rows_become_named_nodes() {
        let node = node_of(
            div()
                .id("g")
                .role(Role::TreeItem)
                .aria_label(guild("A", 0, true, MediaState::default()))
                .aria_selected(true),
        );
        assert_eq!(node.role(), Role::TreeItem);
        assert_eq!(node.label(), Some("Unread messages, A"));
        assert_eq!(node.is_selected(), Some(true));
        let link = node_of(div().id("c").role(Role::Link).aria_label(channel(
            Kind::Text,
            "general",
            &ChannelInfo::default(),
        )));
        assert_eq!(link.label(), Some("general (text channel)"));
    }

    #[test]
    fn categories_are_named() {
        assert_eq!(&*category("Info"), "Info (category)");
    }
}
