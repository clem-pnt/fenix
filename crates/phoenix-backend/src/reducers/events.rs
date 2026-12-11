use std::{collections::HashMap, time::Instant};

use gpui::SharedString;
use phoenix_model::{Channel, Guild, Id, Member, Message, Presence, User};

use crate::state::compose::ComposeState;

pub fn pings_me(m: &Message, me: Id) -> bool {
    let me = me.0;
    m.mention_everyone
        || m.content.contains(&format!("<@{me}>"))
        || m.content.contains(&format!("<@!{me}>"))
}

pub fn typing_start(
    c: &mut ComposeState,
    channel: Id,
    user: Id,
    nick: Option<SharedString>,
    now: Instant,
) {
    match nick {
        Some(n) => {
            c.typing_nicks.insert((channel, user), n);
        }
        None => {
            c.typing_nicks.remove(&(channel, user));
        }
    }
    let list = c.typing.entry(channel).or_default();
    list.retain(|(u, _)| *u != user);
    list.push((user, now));
}

pub fn member_presence(
    members: &mut HashMap<Id, Vec<Member>>,
    user: Id,
    presence: Presence,
) -> bool {
    let mut changed = false;
    for ms in members.values_mut() {
        for m in ms
            .iter_mut()
            .filter(|m| m.user == user && m.presence != presence)
        {
            m.presence = presence;
            changed = true;
        }
    }
    changed
}

pub fn channel_unread(
    channels: &mut HashMap<Id, Channel>,
    channel: Id,
    unread: bool,
    mentions: u32,
) {
    if let Some(c) = channels.get_mut(&channel) {
        c.unread = unread;
        c.mentions = mentions;
    }
}

pub fn guild_unread(guilds: &mut [Guild], guild: Id, unread: bool, mentions: u32) {
    if let Some(g) = guilds.iter_mut().find(|g| g.id == guild) {
        g.unread = unread;
        g.mentions = mentions;
    }
}

pub fn voice_reset(channels: &mut HashMap<Id, Channel>, guild: Id, keep: impl Fn(Id) -> bool) {
    for ch in channels.values_mut().filter(|c| c.guild == Some(guild)) {
        ch.voice_users.retain(|u| keep(*u));
    }
}

pub fn merge_users(users: &mut HashMap<Id, User>, incoming: Vec<User>) -> Vec<u64> {
    let fresh = incoming
        .iter()
        .filter(|u| !users.contains_key(&u.id))
        .map(|u| u.id.0)
        .collect();
    for u in incoming {
        users.insert(u.id, u);
    }
    fresh
}

pub fn upsert_guild(guilds: &mut Vec<Guild>, guild: Guild) -> bool {
    match guilds.iter_mut().find(|g| g.id == guild.id) {
        Some(g) => {
            *g = guild;
            false
        }
        None => {
            guilds.insert(0, guild);
            true
        }
    }
}

pub fn dm_upsert(
    channels: &mut HashMap<Id, Channel>,
    mut ch: Channel,
    selected: bool,
) -> Option<Id> {
    let id = ch.id;
    if ch.guild.is_some()
        || channels
            .get(&id)
            .is_some_and(|existing| existing.guild.is_some())
    {
        return None;
    }
    if selected {
        ch.unread = false;
        ch.mentions = 0;
    }
    channels.insert(id, ch);
    Some(id)
}

pub fn dm_delete(channels: &mut HashMap<Id, Channel>, dms: &mut Vec<Id>, id: Id) -> bool {
    if channels
        .get(&id)
        .is_some_and(|channel| channel.guild.is_some())
    {
        return false;
    }
    dms.retain(|d| *d != id);
    channels.remove(&id);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pings() {
        let m = |c: &str| Message {
            content: c.into(),
            ..Default::default()
        };
        assert!(pings_me(&m("hi <@7>"), Id(7)));
        assert!(pings_me(&m("hi <@!7>"), Id(7)));
        assert!(!pings_me(&m("hi <@8>"), Id(7)));
    }

    #[test]
    fn typing_keeps_one_entry_per_user() {
        let mut c = ComposeState::default();
        let now = Instant::now();
        typing_start(&mut c, Id(1), Id(2), Some("n".into()), now);
        typing_start(&mut c, Id(1), Id(2), None, now);
        assert_eq!(c.typing[&Id(1)].len(), 1);
        assert!(c.typing_nicks.is_empty());
    }
}
