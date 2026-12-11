use gpui::Context;

use crate::app::PhoenixApp;

pub use phoenix_chat_ui::rows::*;

impl RowsHost for PhoenixApp {
    fn load_older_page(&mut self, cx: &mut Context<Self>) {
        self.load_older(cx);
    }
}
