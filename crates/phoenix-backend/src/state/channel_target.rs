use std::collections::HashMap;

use phoenix_model::{Channel, ChannelKind, Id};

pub fn is_trap(channels: &HashMap<Id, Channel>, id: Id) -> bool {
    phoenix_api::trap::is_trap(id.0)
        || channels
            .get(&id)
            .is_some_and(|c| phoenix_api::trap::trap_text(&c.name, c.topic.as_deref()))
}

pub fn guild_target(
    channels: &HashMap<Id, Channel>,
    guild_channels: &HashMap<Id, Vec<Id>>,
    last_channel: &HashMap<Option<Id>, Id>,
    guild: Option<Id>,
    lurking: bool,
) -> Option<Id> {
    let open = |id: &Id| !is_trap(channels, *id);
    if let Some(g) = guild.filter(|_| lurking) {
        return guild_channels
            .get(&g)?
            .iter()
            .copied()
            .filter(open)
            .find(|id| {
                channels.get(id).is_some_and(|c| {
                    matches!(
                        c.kind,
                        ChannelKind::Text | ChannelKind::Announcement | ChannelKind::Forum
                    )
                })
            });
    }
    last_channel
        .get(&guild)
        .copied()
        .filter(|id| open(id) && channels.get(id).is_some_and(|c| c.guild == guild))
        .or_else(|| {
            let l = guild_channels.get(&guild?)?;
            l.iter()
                .copied()
                .filter(open)
                .find(|id| {
                    matches!(
                        channels[id].kind,
                        ChannelKind::Text | ChannelKind::Announcement
                    ) && matches!(
                        channels[id].name.to_lowercase().as_str(),
                        "general" | "général"
                    )
                })
                .or_else(|| {
                    l.iter()
                        .copied()
                        .filter(open)
                        .find(|id| channels[id].kind == ChannelKind::Text)
                })
                .or_else(|| {
                    l.iter().copied().filter(open).find(|id| {
                        matches!(
                            channels[id].kind,
                            ChannelKind::Announcement | ChannelKind::Forum
                        )
                    })
                })
        })
}
