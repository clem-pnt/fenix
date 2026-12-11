use gpui::Entity;
use gpui_component::input::TextareaState;
use phoenix_backend::state::{
    Slices, compose::ComposeState, lists::ListsSlice, selection::Selection, side::SideState,
    view::ViewSlice, voice::VoiceSlice,
};
use phoenix_backend::types::{local_prefs::LocalPrefs, synced::SyncedSettings};
use phoenix_home_ui::{slices::UiSlices, state::NavState};
use phoenix_model::{Channel, Guild, Id, User};

use crate::app::PhoenixApp;

impl Slices for PhoenixApp {
    fn sel(&self) -> &Selection {
        &self.sel
    }

    fn vc(&self) -> &VoiceSlice {
        &self.vc
    }

    fn view(&self) -> &ViewSlice {
        &self.view
    }

    fn sidebar_lists(&self) -> &ListsSlice {
        &self.lists
    }

    fn sidebar_lists_mut(&mut self) -> &mut ListsSlice {
        &mut self.lists
    }

    fn me(&self) -> &User {
        &self.me
    }

    fn user(&self, id: Id) -> Option<&User> {
        if id == self.me.id {
            Some(&self.me)
        } else {
            self.users.get(&id)
        }
    }

    fn guilds(&self) -> &[Guild] {
        &self.guilds
    }

    fn channel(&self, id: Id) -> Option<&Channel> {
        self.channels.get(&id)
    }

    fn compose(&self) -> &ComposeState {
        &self.composing
    }

    fn side(&self) -> &SideState {
        &self.side
    }

    fn synced(&self) -> &SyncedSettings {
        &self.prefs.synced
    }

    fn local_prefs(&self) -> &LocalPrefs {
        &self.prefs.local
    }
}

impl UiSlices for PhoenixApp {
    fn nav(&self) -> &NavState {
        &self.nav
    }

    fn nav_mut(&mut self) -> &mut NavState {
        &mut self.nav
    }

    fn composer(&self) -> &Entity<TextareaState> {
        &self.composer
    }
}
