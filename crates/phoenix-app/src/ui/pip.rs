use gpui::{Context, Hsla, Window};

use crate::app::PhoenixApp;
use crate::model::Id;
use crate::theme::{DEFAULT_AVATAR, c, generated::idx, tok};
use crate::ui::call_view::VideoImage;
pub use phoenix_voice_ui::pip::*;
pub use phoenix_voice_ui::pip_view::*;

impl PipHost for PhoenixApp {
    fn pip_tile_color(&self, user: Id) -> Hsla {
        match self.users.get(&user).map(|u| &u.avatar) {
            Some(crate::model::ImageRef::Url(url)) => crate::ui::avatar_color::get(url)
                .map(c)
                .unwrap_or(c(tok(idx::BACKGROUND_BASE_LOWER))),
            Some(crate::model::ImageRef::Default(ix)) => {
                c(DEFAULT_AVATAR[*ix as usize % DEFAULT_AVATAR.len()])
            }
            None => c(tok(idx::BACKGROUND_BASE_LOWER)),
        }
    }

    fn stream_image(owner: Id, own: bool) -> Option<VideoImage> {
        crate::ui::call_view::stream_image(owner, own)
    }

    fn camera_image() -> Option<VideoImage> {
        crate::ui::call_view::camera_image()
    }

    fn remote_image(user: Id) -> Option<VideoImage> {
        crate::ui::call_view::remote_image(user)
    }

    fn schedule_video_refresh(window: &Window, cx: &gpui::App) {
        crate::ui::call_view::schedule_video_refresh(window, cx);
    }

    fn set_pip_view() {
        crate::voice::call::set_pip_view();
    }

    fn set_stream_view(key: &str, width: u32, height: u32) {
        crate::voice::call::set_stream_view(key, width, height);
    }

    fn jump_to_call(&mut self, cx: &mut Context<Self>) {
        PhoenixApp::jump_to_call(self, cx);
    }

    fn open_pip_switch(
        channel: Id,
        shown: Id,
        pos: gpui::Point<gpui::Pixels>,
        window: &mut Window,
    ) {
        crate::ui::extra_menus::open(
            crate::ui::extra_menus::Target::PipSwitch { channel, shown },
            pos,
            window,
        );
    }
}
