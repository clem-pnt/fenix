use phoenix_backend::backend::Backend as _;
use phoenix_backend::perms::MOVE_MEMBERS;
use phoenix_model::{ChannelKind, Id};

use crate::panel_host::VoicePanelHost;

const CREATE_INSTANT_INVITE: u64 = 1;
const CONNECT: u64 = 1 << 20;

pub fn active<H: VoicePanelHost>(app: &H) -> bool {
    let Some(ch) = app
        .sel()
        .channel
        .filter(|c| app.vc().voice_channel == Some(*c))
    else {
        return false;
    };
    match app.channel(ch) {
        Some(c) if c.guild.is_some() => matches!(c.kind, ChannelKind::Voice | ChannelKind::Stage),
        Some(_) => crate::call::shown() == Some(ch),
        None => false,
    }
}

pub fn private_split<H: VoicePanelHost>(app: &H) -> bool {
    active(app)
        && app
            .vc()
            .voice_channel
            .and_then(|c| app.channel(c))
            .is_some_and(|c| c.guild.is_none())
}

pub fn lobby_channel<H: VoicePanelHost>(app: &H) -> Option<Id> {
    let ch = app.sel().channel?;
    if app.vc().voice_channel == Some(ch) {
        return None;
    }
    app.channel(ch)
        .filter(|c| c.guild.is_some() && c.kind == ChannelKind::Voice)
        .map(|_| ch)
}

pub fn lobby_can_connect<H: VoicePanelHost>(app: &H, ch: Id) -> bool {
    app.backend()
        .channel_permissions(ch)
        .is_none_or(|p| p & CONNECT != 0)
}

pub fn channel_full<H: VoicePanelHost>(app: &H, ch_id: Id) -> bool {
    let Some(ch) = app.channel(ch_id) else {
        return false;
    };
    let Some(limit) = app.backend().channel_user_limit(ch_id) else {
        return false;
    };
    let mover = app
        .backend()
        .channel_permissions(ch_id)
        .is_some_and(|p| p & MOVE_MEMBERS != 0 && p & CONNECT != 0);
    ch.voice_users.len() >= limit as usize && !mover
}

pub fn solo_tile_allowed<H: VoicePanelHost>(app: &H, ch_id: Id) -> bool {
    let Some(ch) = app.channel(ch_id) else {
        return false;
    };
    let Some(guild) = ch.guild.and_then(|g| app.guild(g)) else {
        return false;
    };
    let limit_ok = app
        .backend()
        .channel_user_limit(ch_id)
        .is_none_or(|n| n != 1);
    let can_invite = app
        .backend()
        .channel_permissions(ch_id)
        .is_none_or(|p| p & CREATE_INSTANT_INVITE != 0);
    guild.afk_channel != Some(ch_id) && ch.kind != ChannelKind::Stage && limit_ok && can_invite
}
