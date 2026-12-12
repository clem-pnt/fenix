use gpui::{Context, Window};

pub use phoenix_chat_ui::emoji_popout::*;
use phoenix_chat_ui::popout_host::PopoutHost;

use crate::{app::PhoenixApp, model::Id};

impl PopoutHost for PhoenixApp {
    fn lurk_guild(&mut self, guild: u64, cx: &mut Context<Self>) {
        crate::ui::discovery::lurk(self, guild, cx);
    }

    fn open_guild(&mut self, guild: Id, cx: &mut Context<Self>) {
        self.select_guild(Some(guild), cx);
    }

    fn open_nitro_upsell(&mut self, cx: &mut Context<Self>) {
        crate::ui::settings::open(self, cx);
        if let Some(settings) = self.settings.as_mut() {
            settings.page = crate::ui::settings::Page::Nitro;
        }
        cx.notify();
    }

    fn load_sticker_packs(&mut self, cx: &mut Context<Self>) {
        crate::ui::pickers::sticker::load_packs(self, cx);
    }

    fn open_sticker_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        crate::ui::pickers::open(
            self,
            crate::ui::pickers::Tab::Sticker,
            crate::ui::pickers::EmojiTarget::Composer,
            window,
            cx,
        );
    }
}
