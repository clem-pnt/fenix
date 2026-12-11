use std::collections::HashMap;

use crate::{markdown::MentionResolver, model::*};

pub(crate) struct Resolver<'a> {
    pub(super) users: &'a HashMap<Id, User>,
    pub(super) channels: &'a HashMap<Id, Channel>,
    pub(super) roles: &'a HashMap<Id, Vec<Role>>,
    pub(super) members: &'a HashMap<Id, Vec<Member>>,
    pub(super) soundboard_sounds: &'a [crate::model::SoundboardSound],
    pub(super) me: Id,
    pub(super) guild: Option<Id>,
    pub(super) guilds: &'a [Guild],
    pub(super) nav: &'a crate::ui::home::data::NavState,
}
impl Resolver<'_> {
    fn find_role(&self, id: u64) -> Option<&Role> {
        self.roles.values().flatten().find(|r| r.id.0 == id)
    }
}
impl MentionResolver for Resolver<'_> {
    fn role(&self, id: u64) -> Option<String> {
        self.find_role(id).map(|r| r.name.to_string())
    }
    fn role_color(&self, id: u64) -> Option<u32> {
        self.find_role(id).and_then(|r| r.color)
    }
    fn has_role(&self, id: u64) -> bool {
        let Some((g, _)) = self
            .roles
            .iter()
            .find(|(_, rs)| rs.iter().any(|r| r.id.0 == id))
        else {
            return false;
        };
        self.members
            .get(g)
            .and_then(|ms| ms.iter().find(|m| m.user == self.me))
            .is_some_and(|m| m.roles.contains(&Id(id)))
    }
    fn user(&self, id: u64) -> Option<String> {
        let nick = self
            .guild
            .and_then(|g| crate::member_index::find(self.members.get(&g)?, g, Id(id)))
            .and_then(|m| m.nick.as_ref().map(ToString::to_string));
        nick.or_else(|| self.users.get(&Id(id)).map(|u| u.display_name.to_string()))
    }
    fn channel(&self, id: u64) -> Option<String> {
        self.channels
            .get(&Id(id))
            .or_else(|| self.nav.find_thread(Id(id)))
            .map(|c| c.name.to_string())
    }
    fn current_guild(&self) -> Option<u64> {
        self.guild.map(|g| g.0)
    }
    fn mention_channel(&self, id: u64) -> Option<crate::markdown::MentionChannel> {
        let ch = self
            .channels
            .get(&Id(id))
            .or_else(|| self.nav.find_thread(Id(id)))?;
        let parent = ch
            .parent
            .or_else(|| self.nav.thread_parent(ch.id))
            .and_then(|p| self.channels.get(&p))
            .filter(|p| p.kind != ChannelKind::Category);
        let extra = self.nav.extras.get(&ch.id);
        Some(crate::markdown::MentionChannel {
            kind: Some(ch.kind),
            thread: parent.is_some(),
            forum_post: parent.is_some_and(|p| p.kind == ChannelKind::Forum),
            nsfw: extra.is_some_and(|e| e.nsfw),
            connect_denied: extra.is_some_and(|e| e.connect_denied),
            media: extra.is_some_and(|e| e.media),
        })
    }
    fn link_channel(&self, id: u64) -> Option<crate::markdown::LinkChannel> {
        let ch = self
            .channels
            .get(&Id(id))
            .or_else(|| self.nav.find_thread(Id(id)))?;
        let parent = ch
            .parent
            .and_then(|p| self.channels.get(&p))
            .filter(|p| p.kind != ChannelKind::Category);
        let thread = parent.is_some() || self.nav.thread_parent(ch.id).is_some();
        let icon = if thread {
            "threads"
        } else {
            match ch.kind {
                ChannelKind::Text | ChannelKind::Category => "hash",
                ChannelKind::Voice => "speaker",
                ChannelKind::Announcement => "megaphone",
                ChannelKind::Forum => "forum",
                ChannelKind::Stage => "stage",
            }
        };
        let dm = ch.guild.is_none();
        let name = if dm && ch.name.is_empty() {
            ch.voice_users
                .first()
                .and_then(|u| self.users.get(u))
                .map(|u| u.display_name.to_string())
                .unwrap_or_default()
        } else {
            ch.name.to_string()
        };
        let forum_post = parent
            .filter(|p| p.kind == ChannelKind::Forum)
            .map(|p| (p.name.to_string(), "forum"));
        Some(crate::markdown::LinkChannel {
            name,
            guild: ch.guild.map(|g| g.0),
            icon,
            dm,
            forum_post,
        })
    }
    fn link_guild(&self, id: u64) -> Option<crate::markdown::LinkGuild> {
        let g = self.guilds.iter().find(|g| g.id.0 == id)?;
        let icon = match &g.icon {
            ImageRef::Url(u) => Some(crate::media::with_cdn_size(u, 32).to_string()),
            ImageRef::Default(_) => None,
        };
        Some(crate::markdown::LinkGuild {
            name: g.name.to_string(),
            icon,
            acronym: g.acronym.to_string(),
        })
    }
    fn soundboard(
        &self,
        guild_id: u64,
        sound_id: u64,
    ) -> Option<crate::markdown::SoundboardMention> {
        let sound = self
            .soundboard_sounds
            .iter()
            .find(|s| s.id.0 == sound_id && s.guild.is_none_or(|guild| guild.0 == guild_id))?;
        Some(crate::markdown::SoundboardMention {
            name: sound
                .name
                .as_ref()
                .map(ToString::to_string)
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| "Unknown".into()),
            emoji_name: sound.emoji_name.as_ref().map(ToString::to_string),
        })
    }
}
