use gpui::Context;

pub use phoenix_modals_ui::report_raid::*;

use crate::{app::PhoenixApp, model::Id};

impl PhoenixApp {
    pub fn open_report_raid(&mut self, guild: Id, cx: &mut Context<Self>) {
        super::simple(
            State {
                guild,
                selected: Vec::new(),
            },
            |_, s, cx| render(s, cx),
        )
        .exposed()
        .open(None);
        cx.notify();
    }
}
