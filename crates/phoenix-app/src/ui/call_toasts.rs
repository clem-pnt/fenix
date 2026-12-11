use crate::ui::chat::state::ChatActionsHost;
use gpui::Context;
use phoenix_model::User;

use crate::app::PhoenixApp;
use crate::markdown::Block;
use crate::model::{Id, Message};

pub use phoenix_voice_ui::call_toasts::*;
pub use phoenix_voice_ui::call_toasts_view::*;

impl ToastHost for PhoenixApp {
    fn toast_blocked(&self, user: Id) -> bool {
        self.nav.is_blocked(user)
    }
    fn toast_ignored(&self, user: Id) -> bool {
        self.nav.is_ignored(user)
    }
    fn toast_user(&self, user: Id) -> Option<&User> {
        self.users.get(&user)
    }
    fn toast_stored(&self, channel: Id, id: Id) -> Option<Message> {
        self.messages
            .get(&channel)
            .and_then(|e| e.msgs.iter().rev().find(|m| m.id == id))
            .cloned()
    }
    fn toast_parse(&self, text: &str) -> Vec<Block> {
        crate::markdown::parse(text, &self.resolver())
    }
    fn toast_jump(&mut self, channel: Id, id: Id, cx: &mut Context<Self>) {
        self.jump_to_message(channel, id, cx);
    }
}
