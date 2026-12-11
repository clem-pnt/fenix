use gpui::{AnyElement, Context, Entity, Pixels, Window};

use crate::{app::PhoenixApp, model::Id};
pub use phoenix_profile_ui::voice::*;

impl VoiceCardHost for PhoenixApp {
    fn voice_channel_of(&self, user: Id) -> Option<&crate::model::Channel> {
        voice_channel_of(self, user)
    }

    fn voice_status(
        &self,
        entity: &Entity<Self>,
        channel: Id,
        src: &str,
        font_px: f32,
    ) -> AnyElement {
        crate::ui::emoji_text::voice_status(self, entity, channel, src, font_px)
    }

    fn open_voice_activity_menu(pos: gpui::Point<Pixels>, user: Id, window: &mut Window) {
        crate::ui::voice_row::open_activity_menu(pos, user, window)
    }

    fn open_voice(&mut self, channel: Id, cx: &mut Context<Self>) {
        open_voice(self, channel, cx)
    }

    fn open_voice_guild(&mut self, guild: Option<Id>, cx: &mut Context<Self>) {
        self.people.close_overlays();
        self.select_guild(guild, cx);
    }
}

pub fn voice_channel_of(app: &PhoenixApp, user: Id) -> Option<&crate::model::Channel> {
    app.channels
        .values()
        .filter(|c| c.guild.is_some() && c.voice_users.contains(&user))
        .min_by_key(|c| c.id.0)
        .or_else(|| {
            app.vc
                .voice_channel
                .and_then(|v| app.channels.get(&v))
                .filter(|c| c.guild.is_none() && c.voice_users.contains(&user))
        })
}

pub fn open_voice(app: &mut PhoenixApp, channel: Id, cx: &mut gpui::Context<PhoenixApp>) {
    app.people.close_overlays();
    if app.vc.voice_channel == Some(channel) {
        app.open_channel_chat(channel, cx);
        crate::ui::call_view::show(channel);
        cx.notify();
    } else {
        app.select_channel(channel, cx);
    }
}
