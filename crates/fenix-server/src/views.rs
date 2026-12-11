//! Composite payloads built from several tables: full guilds and READY.

use std::collections::HashMap;

use anyhow::{Result, anyhow};
use rusqlite::Connection;
use serde_json::{Value, json};

use crate::json;
use crate::store;

pub struct Users<'a> {
    c: &'a Connection,
    instance: &'a str,
    cache: HashMap<u64, Value>,
}

impl<'a> Users<'a> {
    pub fn new(c: &'a Connection, instance: &'a str) -> Self {
        Self { c, instance, cache: HashMap::new() }
    }

    pub fn get(&mut self, id: u64) -> Result<Value> {
        if let Some(v) = self.cache.get(&id) {
            return Ok(v.clone());
        }
        let u = store::user(self.c, id)?.ok_or_else(|| anyhow!("unknown user {id}"))?;
        let v = json::user(&u, self.instance);
        self.cache.insert(id, v.clone());
        Ok(v)
    }
}

/// Full guild object, flat properties (the client also accepts them nested under `properties`).
/// `with_users` embeds users in members (GUILD_CREATE); READY sends them in `merged_members`.
pub fn guild(c: &Connection, users: &mut Users, id: u64, me: u64, with_users: bool) -> Result<Value> {
    let g = store::guild(c, id)?.ok_or_else(|| anyhow!("unknown guild {id}"))?;
    let channels: Vec<Value> = store::guild_channels(c, id)?.iter().map(|ch| json::channel(ch, None)).collect();
    let roles: Vec<Value> = store::roles(c, id)?.iter().map(json::role).collect();
    let members = store::members(c, id)?;
    let joined = members.iter().find(|m| m.user_id == me).map(|m| json::iso(m.joined_ms));
    let member_objs: Vec<Value> = if with_users {
        members.iter().map(|m| Ok(json::member(m, Some(users.get(m.user_id)?)))).collect::<Result<_>>()?
    } else {
        Vec::new()
    };
    let system_channel = store::guild_channels(c, id)?.into_iter().find(|ch| ch.kind == 0).map(|ch| ch.id.to_string());
    Ok(json!({
        "id": g.id.to_string(),
        "name": g.name,
        "icon": g.icon,
        "owner_id": g.owner_id.to_string(),
        "channels": channels,
        "roles": roles,
        "members": member_objs,
        "member_count": members.len(),
        "joined_at": joined,
        "features": [],
        "emojis": [],
        "stickers": [],
        "threads": [],
        "voice_states": [],
        "presences": [],
        "verification_level": 0,
        "default_message_notifications": 1,
        "explicit_content_filter": 0,
        "mfa_level": 0,
        "nsfw_level": 0,
        "premium_tier": 0,
        "premium_subscription_count": 0,
        "system_channel_id": system_channel,
        "system_channel_flags": 0,
        "afk_channel_id": null,
        "afk_timeout": 300,
        "preferred_locale": "fr",
        "description": null,
        "banner": null,
        "splash": null,
        "vanity_url_code": null,
        "large": false,
        "lazy": true,
        "unavailable": false,
        "data_mode": "full",
    }))
}

pub fn ready(c: &Connection, instance: &str, me: u64, session_id: &str, gateway_url: &str) -> Result<Value> {
    let me_row = store::user(c, me)?.ok_or_else(|| anyhow!("unknown user {me}"))?;
    let mut users = Users::new(c, instance);
    let mut guilds = Vec::new();
    let mut merged = Vec::new();
    let mut known = Vec::new();
    for gid in store::guilds_of(c, me)? {
        guilds.push(guild(c, &mut users, gid, me, false)?);
        let members = store::members(c, gid)?;
        merged.push(members.iter().map(|m| json::member(m, None)).collect::<Vec<_>>());
        for m in &members {
            if m.user_id != me && !known.contains(&m.user_id) {
                known.push(m.user_id);
            }
        }
    }
    let users_list: Vec<Value> = known.iter().map(|u| users.get(*u)).collect::<Result<_>>()?;
    Ok(json!({
        "v": 9,
        "user": json::me(&me_row, instance),
        "session_id": session_id,
        "session_type": "normal",
        "resume_gateway_url": gateway_url,
        "guilds": guilds,
        "merged_members": merged,
        "users": users_list,
        "private_channels": [],
        "relationships": [],
        "read_state": { "entries": [], "partial": false, "version": 0 },
        "user_guild_settings": { "entries": [], "partial": false, "version": 0 },
        "guild_join_requests": [],
        "connected_accounts": [],
        "sessions": [],
        "country_code": "FR",
        "geo_ordered_rtc_regions": [],
        "fenix": { "instance": instance },
    }))
}
