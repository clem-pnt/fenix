use gpui::{Context, SharedString};

use crate::{app::PhoenixApp, model::Id};

pub use phoenix_nav_ui::{
    favorites::*,
    favorites_ops::*,
    favorites_view::{empty_page, render_thread_settings},
};

pub fn open_add_modal() {
    crate::actions::open_modal(
        crate::ui::modals::Modal::Forward(crate::ui::modals::forward::Forward::favorites()),
        None,
    );
}

impl FavoritesHost for PhoenixApp {
    fn side_mut(&mut self) -> &mut phoenix_backend::state::side::SideState {
        &mut self.side
    }

    fn seed_favorite_category(&mut self, id: Id, name: SharedString) {
        self.channels.entry(id).or_insert_with(|| category(id)).name = name;
    }

    fn open_channel_chat(&mut self, channel: Id, cx: &mut Context<Self>) {
        PhoenixApp::open_channel_chat(self, channel, cx);
    }

    fn show_empty_favorites(&mut self) {
        self.sel.guild = None;
        self.chat.create_thread = None;
        self.sel.channel = None;
        PhoenixApp::rebuild_sidebar(self);
        self.rebuild_members();
    }

    fn open_favorite_threads(settings: ThreadSettings) {
        crate::actions::open_modal(crate::ui::modals::Modal::FavThreads(settings), None);
    }
}

impl phoenix_nav_ui::favorites_view::FavoriteChannelsHost for PhoenixApp {
    fn open_favorites_add_modal() {
        open_add_modal();
    }

    fn edit_favorite_threads(f: impl FnOnce(&mut ThreadSettings)) {
        crate::actions::with_modal(|m| {
            if let Some(crate::ui::modals::Modal::FavThreads(s)) = m {
                f(s);
            }
        });
    }

    fn save_favorite_threads(&mut self, cx: &mut Context<Self>) {
        save_thread_settings(self, cx);
    }
}
