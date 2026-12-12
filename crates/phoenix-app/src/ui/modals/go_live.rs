use gpui::Window;

pub use phoenix_voice_ui::go_live_modal::*;

use super::Modal;
use crate::actions::{open_modal, with_modal};
use crate::app::PhoenixApp;

pub fn open(window: Option<&mut Window>) {
    open_modal(Modal::GoLive(State::default()), window);
}

impl GoLiveHost for PhoenixApp {
    fn with_go_live(f: &mut dyn FnMut(&mut State)) {
        with_modal(|m| {
            if let Some(Modal::GoLive(s)) = m {
                f(s);
            }
        });
    }

}
