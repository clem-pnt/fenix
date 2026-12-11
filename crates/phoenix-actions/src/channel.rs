use gpui::Context;
use phoenix_backend::{
    reducers::channel_order::{ChannelSlot, Dest, category_move, move_entries},
    types::actions::ActionRequest,
};
use phoenix_model::Id;

use crate::ActionHost;

pub fn guild_slots<H: ActionHost>(h: &H, guild: Id) -> Vec<ChannelSlot> {
    h.action_guild_channels(guild)
        .iter()
        .filter_map(|id| h.channel(*id))
        .map(|c| (c.id, c.kind, c.parent, c.position))
        .collect()
}

pub fn move_category<H: ActionHost>(
    h: &mut H,
    guild: Id,
    cat: Id,
    last: bool,
    cx: &mut Context<H>,
) {
    let updates = category_move(&guild_slots(h, guild), cat, last);
    if updates.is_empty() {
        return;
    }
    for (id, pos) in &updates {
        if let Some(c) = h.channel_mut(*id) {
            c.position = *pos;
        }
    }
    let entries = updates
        .into_iter()
        .map(|(id, pos)| (id, pos, None))
        .collect();
    h.send_action(ActionRequest::MoveChannels { guild, entries }, None, cx);
}

pub fn move_channel<H: ActionHost>(
    h: &mut H,
    guild: Id,
    channel: Id,
    dest: Dest,
    cx: &mut Context<H>,
) {
    let entries = h.channel(channel).map_or_else(Vec::new, |c| {
        move_entries(&guild_slots(h, guild), channel, c.parent, dest)
    });
    if let (Some(c), Some((_, pos, parent))) = (h.channel_mut(channel), entries.first().copied()) {
        c.position = pos;
        if let Some(p) = parent {
            c.parent = p;
        }
    }
    h.send_action(ActionRequest::MoveChannels { guild, entries }, None, cx);
}
