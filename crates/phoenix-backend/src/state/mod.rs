pub mod channel_target;
pub mod compose;
pub mod lists;
pub mod selection;
pub mod side;
pub mod view;
pub mod voice;

use phoenix_model::{Channel, Guild, Id, User};

use crate::types::{local_prefs::LocalPrefs, synced::SyncedSettings};

pub trait Slices {
    fn sel(&self) -> &selection::Selection;
    fn vc(&self) -> &voice::VoiceSlice;
    fn view(&self) -> &view::ViewSlice;
    fn my_id(&self) -> Id {
        self.me().id
    }
    fn sidebar_lists(&self) -> &lists::ListsSlice;
    fn sidebar_lists_mut(&mut self) -> &mut lists::ListsSlice;
    fn me(&self) -> &User;
    fn user(&self, id: Id) -> Option<&User>;
    fn guilds(&self) -> &[Guild];
    fn guild(&self, id: Id) -> Option<&Guild> {
        self.guilds().iter().find(|g| g.id == id)
    }
    fn channel(&self, id: Id) -> Option<&Channel>;
    fn compose(&self) -> &compose::ComposeState;
    fn side(&self) -> &side::SideState;
    fn synced(&self) -> &SyncedSettings;
    fn local_prefs(&self) -> &LocalPrefs;
}
