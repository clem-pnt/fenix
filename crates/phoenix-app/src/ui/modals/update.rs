use gpui::{Context, Window};

pub use phoenix_modals_ui::update::*;

use crate::app::PhoenixApp;

impl UpdateHost for PhoenixApp {
    fn restart_for_update(
        &mut self,
        exe: std::path::PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        PhoenixApp::restart_for_update(self, exe, window, cx);
    }
}
