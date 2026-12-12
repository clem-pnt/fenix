use gpui::{App, Context};

use crate::{
    app::PhoenixApp,
    backend::BackendError,
    ui::home::data::{NavReply, NavRequest},
};
pub use phoenix_moderation_ui::application::*;
pub use phoenix_moderation_ui::application_view::*;

impl ApplicationHost for PhoenixApp {
    fn application_nav(
        &mut self,
        req: NavRequest,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, Result<NavReply, BackendError>, &mut Context<Self>) + 'static,
    ) {
        self.nav_request(req, cx, done);
    }

    fn application_icon_palette(url: &str) -> Option<Vec<[u8; 3]>> {
        crate::ui::avatar_color::icon_palette(url)
    }

    fn application_ensure_palette(url: &str, cx: &mut App) {
        crate::ui::avatar_color::ensure_palette(url, cx);
    }
}
