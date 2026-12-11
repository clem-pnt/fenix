pub use phoenix_backend::builtin_commands::*;

use crate::{app::PhoenixApp, model::Id};

const KICK_MEMBERS: u64 = 1 << 1;
const BAN_MEMBERS: u64 = 1 << 2;
const CHANGE_NICKNAME: u64 = 1 << 26;

pub fn context(app: &PhoenixApp, channel: Id) -> Context {
    let ch = app
        .channels
        .get(&channel)
        .or_else(|| app.nav.find_thread(channel));
    let guild = ch.and_then(|c| c.guild);
    let has = |bit| crate::actions::has(app, guild, bit);
    let text = ch.is_some_and(|c| {
        matches!(
            c.kind,
            crate::model::ChannelKind::Text | crate::model::ChannelKind::Announcement
        )
    });
    Context {
        guild,
        group_dm: guild.is_none() && crate::ui::dm_profile_panel::is_group_dm(app, channel),
        tts: crate::tts::can_use_command(app, channel),
        nick: guild.is_some() && (has(CHANGE_NICKNAME) || has(crate::actions::MANAGE_NICKNAMES)),
        thread: guild.is_some()
            && text
            && app.nav.thread_parent(channel).is_none()
            && has(crate::actions::CREATE_PUBLIC_THREADS),
        kick: has(KICK_MEMBERS),
        ban: has(BAN_MEMBERS),
        timeout: has(crate::actions::MODERATE_MEMBERS),
        schedule: true,
    }
}
