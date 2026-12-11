use gpui::Context;

pub use phoenix_modals_ui::gift_nitro::*;

use crate::{app::PhoenixApp, model::Id};

impl PhoenixApp {
    pub fn open_gift_nitro(&mut self, recipient: Option<Id>, cx: &mut Context<Self>) {
        super::simple(State::new(recipient), render)
            .exposed()
            .open(None);
        cx.notify();
    }
}
