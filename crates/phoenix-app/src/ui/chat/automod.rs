use gpui::{AnyElement, Context, Div, Entity, Hsla, IntoElement, SharedString};

pub use phoenix_chat_ui::automod::*;
use phoenix_chat_ui::automod_view::AutomodHost;
pub use phoenix_chat_ui::automod_view::render;
use phoenix_text::richtext::{RBlock, RichText};

use crate::{
    app::PhoenixApp,
    model::{Id, Message},
};

impl AutomodHost for PhoenixApp {
    fn automod_blocks(&self, channel: Id, src: &str, base: Hsla) -> Vec<RBlock> {
        let parsed = crate::markdown::parse(src, &self.resolver_with_sounds(&[], channel));
        crate::richtext::render_blocks(&parsed, &|_| false, base)
    }

    fn automod_highlight(
        &self,
        msg: &Message,
        segments: &[(String, bool)],
        base: Hsla,
        bg: Hsla,
    ) -> RichText {
        let revealed = |i: usize| self.view.revealed.contains(&(msg.id, i));
        crate::richtext::highlighted_inline(
            segments,
            &self.resolver_with_sounds(&[], msg.channel),
            &revealed,
            base,
            bg,
        )
    }

    fn automod_toast(&mut self, msg: SharedString, cx: &mut Context<Self>) {
        self.parity_toast(msg, cx);
    }

    fn automod_tag(
        chip: Div,
        id: (&'static str, u64),
        guild: Option<Id>,
        tag: &(SharedString, Option<SharedString>),
        entity: Entity<Self>,
    ) -> AnyElement {
        crate::ui::tag_popout::clickable(chip, id, guild, tag, entity).into_any_element()
    }

    fn from_now(secs: i64) -> String {
        crate::ui::settings::sessions::from_now(secs)
    }
}
