use crate::ui::chat::state::ChatActionsHost;
use gpui::{AnyElement, App, Context, Entity, SharedString};

pub use phoenix_chat_ui::burst_tip::{
    BurstTipHost, HIDE_AFTER, SHOW_AFTER, SHOW_AFTER_NORMAL, link_range, others_label, pill_key,
    probe, refresh_after, show_after, text, tip_key, visible,
};

use crate::app::PhoenixApp;
use crate::model::{Id, Message, Reaction};

impl BurstTipHost for PhoenixApp {
    fn reactor_hidden(&self, user: Id) -> bool {
        self.nav.is_blocked(user) || self.nav.is_ignored(user)
    }

    fn reactor_nick(&self, guild: Option<Id>, user: Id) -> Option<SharedString> {
        self.member_nick_in(guild, user)
    }

    fn reaction_label(r: &Reaction) -> String {
        crate::ui::modals::reactions::tab_label(r)
    }

    fn reaction_tab(list: &[Reaction], r: &Reaction, burst: bool) -> usize {
        crate::ui::modals::reactions::entries(list)
            .iter()
            .position(|en| {
                en.burst == burst
                    && list
                        .get(en.index)
                        .is_some_and(|x| x.emoji == r.emoji && x.emoji_id == r.emoji_id)
            })
            .unwrap_or(0)
    }

    fn open_reaction_list(
        &mut self,
        channel: Id,
        msg: Id,
        selected: usize,
        cx: &mut Context<Self>,
    ) {
        self.open_reactions(channel, msg, selected, cx);
    }

    fn toggle_burst(&mut self, channel: Id, msg: Id, r: &Reaction, cx: &mut Context<Self>) {
        self.toggle_burst_reaction(channel, msg, r, cx);
    }

    fn collapse_reaction_emoji(pill: u64) {
        super::reaction_emoji::collapse(pill);
    }

    fn reaction_emoji_block(
        &self,
        entity: &Entity<Self>,
        pill: u64,
        token: &str,
    ) -> Option<AnyElement> {
        super::reaction_emoji::block(self, entity, pill, token)
    }
}

pub fn dismiss(pill: u64) {
    phoenix_chat_ui::burst_tip::dismiss::<PhoenixApp>(pill);
}

pub fn on_pill_hover(
    entity: &Entity<PhoenixApp>,
    channel: Id,
    id: Id,
    r: &Reaction,
    burst: bool,
    on: bool,
    cx: &mut App,
) {
    phoenix_chat_ui::burst_tip::on_pill_hover(entity, channel, id, r, burst, on, cx);
}

pub fn load_names(
    a: &mut PhoenixApp,
    channel: Id,
    id: Id,
    r: &Reaction,
    burst: bool,
    cx: &mut Context<PhoenixApp>,
) {
    phoenix_chat_ui::burst_tip::load_names(a, channel, id, r, burst, cx);
}

pub fn layer(
    app: &PhoenixApp,
    entity: &Entity<PhoenixApp>,
    msg: &Message,
    r: &Reaction,
    burst: bool,
) -> Option<AnyElement> {
    phoenix_chat_ui::burst_tip::layer(app, entity, msg, r, burst)
}
