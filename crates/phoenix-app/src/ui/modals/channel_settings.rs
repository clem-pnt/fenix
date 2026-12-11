use gpui::Window;
use serde_json::{Value, json};

pub use phoenix_modals_ui::channel_settings::*;

use crate::model::Id;

pub fn pick_field_emoji(
    f: crate::ui::pickers::Field,
    text: String,
    custom: Option<(Id, String, bool)>,
    window: &mut Window,
    cx: &mut gpui::App,
) {
    use crate::ui::pickers::Field;
    if f == Field::VoiceStatus {
        crate::ui::modals::voice_status::insert(&text, window, cx);
        return;
    }
    let emoji = match &custom {
        Some((id, _, _)) => json!({ "emoji_id": id.0.to_string(), "emoji_name": Value::Null }),
        None => json!({ "emoji_id": Value::Null, "emoji_name": text.clone() }),
    };
    let mut name_input = None;
    let mut topic_input = None;
    with_state(|s| match f {
        Field::ChannelName => name_input = s.name.clone().filter(|_| custom.is_none()),
        Field::ChannelTopic => topic_input = s.topic.clone(),
        Field::ForumReaction => s.default_reaction = Some(emoji.clone()),
        Field::TagEmoji => {
            if let Some(t) = s.tag_edit.as_mut() {
                t.emoji = Some(emoji.clone());
            }
        }
        Field::VoiceStatus => {}
    });
    if let Some(i) = name_input {
        i.update(cx, |st, cx| {
            let (t, r) = insert_at(&st.value(), st.selected_range(), &text);
            st.set_value(t, window, cx);
            st.set_selected_range(r, cx);
            st.focus(window, cx);
        });
    }
    if let Some(i) = topic_input {
        i.update(cx, |st, cx| {
            let (t, r) = insert_at(&st.value(), st.selected_range(), &text);
            st.set_value(t, window, cx);
            st.set_selected_range(r, cx);
            st.focus(window, cx);
        });
    }
}
