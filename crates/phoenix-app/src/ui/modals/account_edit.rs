use gpui::{Context, Window};

pub use phoenix_modals_ui::account_edit::*;

use crate::app::PhoenixApp;

pub fn open(flow: Flow, username: String, window: Option<&mut Window>) {
    super::simple(State::new(flow, username), render)
        .exposed()
        .prepared(prepare)
        .open(window);
}

impl PhoenixApp {
    pub fn open_account_edit(&mut self, flow: Flow, window: &mut Window, cx: &mut Context<Self>) {
        open(flow, self.me.name.to_string(), Some(window));
        cx.notify();
    }
}
