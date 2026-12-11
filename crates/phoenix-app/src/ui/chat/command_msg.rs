use gpui::{AnyElement, SharedString};

use crate::{app::PhoenixApp, model::User};

pub use phoenix_chat_ui::command_msg::*;

impl CommandHost for PhoenixApp {
    fn role_name_text(
        text: SharedString,
        user: Option<&User>,
        size: f32,
        in_guild: bool,
        gradient: Option<[u32; 3]>,
        show_effect: bool,
    ) -> AnyElement {
        crate::fonts::role_name_text(text, user, size, in_guild, gradient, show_effect)
    }
}
