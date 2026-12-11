pub use phoenix_login_ui::accounts::{
    AccountsProps, MAX_ACCOUNTS, limit_shown, render, request_add, reset,
};

use gpui::Context;

use crate::app::PhoenixApp;

pub fn open(window: Option<&mut gpui::Window>) {
    super::simple((), |a, _, cx| render(a, cx)).open(window);
}

impl PhoenixApp {
    pub fn open_switch_accounts(&mut self, cx: &mut Context<Self>) {
        self.people.close_overlays();
        phoenix_login_ui::accounts::reset();
        open(None);
        cx.notify();
    }
}
