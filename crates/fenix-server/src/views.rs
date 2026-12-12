//! Composite payloads built from several tables: full guilds and READY.

use std::collections::HashMap;

use anyhow::{Result, anyhow};
use rusqlite::Connection;
use serde_json::{Value, json};

use crate::json;
use crate::store;

pub struct Users<'a> {
    c: &'a Connection,
    pub ctx: &'a crate::Ctx,
    cache: HashMap<u64, Value>,
}

impl<'a> Users<'a> {
    pub fn new(c: &'a Connection, ctx: &'a crate::Ctx) -> Self {
        Self {
            c,
            ctx,
            cache: HashMap::new(),
        }
    }

    pub fn get(&mut self, id: u64) -> Result<Value> {
        if let Some(v) = self.cache.get(&id) {
            return Ok(v.clone());
        }
        let u = store::user(self.c, id)?.ok_or_else(|| anyhow!("unknown user {id}"))?;
        let v = json::user(&u, self.ctx);
        self.cache.insert(id, v.clone());
        Ok(v)
    }
}

/// Where join messages go: the first text channel.
pub fn system_channel(c: &Connection, guild: u64) -> Result<Option<u64>> {
    Ok(store::guild_channels(c, guild)?
        .into_iter()
        .find(|ch| ch.kind == 0)
        .map(|ch| ch.id))
}

/// Full guild object, flat properties (the client also accepts them nested under `properties`).
/// `with_users` embeds users in members (GUILD_CREATE); READY sends them in `merged_members`.
/// `online` (public statuses of connected users) fills `presences` for the other members.
pub fn guild(
    c: &Connection,
    users: &mut Users,
    id: u64,
    me: u64,
    with_users: bool,
    online: &HashMap<u64, &'static str>,
) -> Result<Value> {
    let g = store::guild(c, id)?.ok_or_else(|| anyhow!("unknown guild {id}"))?;
    let channels: Vec<Value> = store::guild_channels(c, id)?
        .iter()
        .map(|ch| json::channel(ch, None))
        .collect();
    let roles: Vec<Value> = store::roles(c, id)?.iter().map(json::role).collect();
    let members = store::members(c, id)?;
    let joined = members
        .iter()
        .find(|m| m.user_id == me)
        .map(|m| json::iso(m.joined_ms));
    let member_objs: Vec<Value> = if with_users {
        members
            .iter()
            .map(|m| Ok(json::member(m, Some(users.get(m.user_id)?))))
            .collect::<Result<_>>()?
    } else {
        Vec::new()
    };
    let presences = member_presences(members.iter().map(|m| m.user_id), me, online, Some(id));
    let system_channel = system_channel(c, id)?.map(|ch| ch.to_string());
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
        "emojis": crate::emojis::guild_json(c, id)?,
        "stickers": [],
        "threads": [],
        "voice_states": [],
        "presences": presences,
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

/// A stored message as `viewer` sees it (reactions carry `me`).
pub fn message(
    c: &Connection,
    users: &mut Users,
    m: &store::StoredMessage,
    channel: u64,
    guild: Option<u64>,
    viewer: u64,
) -> Result<Value> {
    let mut v = json::message(&json::MessageRow {
        id: m.id,
        channel_id: channel,
        guild_id: guild,
        author: users.get(m.author_id)?,
        content: m.content.clone(),
        kind: m.kind,
        edited_ms: m.edited_ms,
        reference_id: m.reference_id,
        nonce: m.nonce.clone(),
    });
    let reactions: Vec<Value> = store::reactions(c, m.id, viewer)?
        .into_iter()
        .map(|(e, count, me)| {
            json!({
                "emoji": e.json(),
                "count": count,
                "count_details": { "burst": 0, "normal": count },
                "me": me,
                "me_burst": false,
                "burst_colors": [],
            })
        })
        .collect();
    v["reactions"] = Value::Array(reactions);
    let files: Vec<Value> = store::attachments(c, m.id)?
        .iter()
        .map(|a| crate::media::attachment_json(&users.ctx.public_url, a))
        .collect();
    v["attachments"] = Value::Array(files);
    v["pinned"] = json!(store::is_pinned(c, m.id)?);
    Ok(v)
}

/// A DM or group DM as `viewer` sees it: `recipients` are the other people.
pub fn private_channel(c: &Connection, users: &mut Users, id: u64, viewer: u64) -> Result<Value> {
    let row = store::channel(c, id)?.ok_or_else(|| anyhow!("unknown channel {id}"))?;
    let others: Vec<Value> = store::recipients(c, id)?
        .into_iter()
        .filter(|u| *u != viewer)
        .map(|u| users.get(u))
        .collect::<Result<_>>()?;
    let mut v = json::channel(&row, Some(others));
    if row.kind == 3 {
        v["owner_id"] = json!(store::channel_owner(c, id)?.map(|o| o.to_string()));
        v["icon"] = Value::Null;
    }
    Ok(v)
}

pub fn relationship(users: &mut Users, other: u64, kind: u8, since_ms: u64) -> Result<Value> {
    Ok(json!({
        "id": other.to_string(),
        "type": kind,
        "user": users.get(other)?,
        "since": json::iso(since_ms),
        "nickname": null,
        "user_ignored": false,
        "is_spam_request": false,
    }))
}

pub fn presence(user: u64, status: &str, guild: Option<u64>) -> Value {
    let mut v = json!({
        "user": { "id": user.to_string() },
        "user_id": user.to_string(),
        "status": status,
        "activities": [],
        "client_status": if status == "offline" { json!({}) } else { json!({ "desktop": status }) },
        "broadcast": null,
    });
    if let Some(g) = guild {
        v["guild_id"] = json!(g.to_string());
    }
    v
}

/// Presences of the online users among `ids`, `me` excluded (the client knows its own status).
fn member_presences(
    ids: impl Iterator<Item = u64>,
    me: u64,
    online: &HashMap<u64, &'static str>,
    guild: Option<u64>,
) -> Vec<Value> {
    ids.filter(|u| *u != me)
        .filter_map(|u| online.get(&u).map(|st| presence(u, st, guild)))
        .collect()
}

/// Everyone who should hear about `user`'s presence: guild co-members and friends.
pub fn presence_audience(c: &Connection, user: u64) -> Result<Vec<u64>> {
    let mut out: Vec<u64> = Vec::new();
    for g in store::guilds_of(c, user)? {
        out.extend(store::member_ids(c, g)?);
    }
    out.extend(
        store::relationships(c, user)?
            .into_iter()
            .filter(|(_, k, _)| *k == store::FRIEND)
            .map(|(u, _, _)| u),
    );
    out.sort_unstable();
    out.dedup();
    out.retain(|u| *u != user);
    Ok(out)
}

fn friend_presences(
    c: &Connection,
    me: u64,
    online: &HashMap<u64, &'static str>,
) -> Result<Vec<Value>> {
    let friends = store::relationships(c, me)?
        .into_iter()
        .filter(|(_, k, _)| *k == store::FRIEND)
        .map(|(u, _, _)| u);
    Ok(member_presences(friends, me, online, None))
}

/// READY_SUPPLEMENTAL: who is online, per guild (in READY order) and among friends.
pub fn ready_supplemental(
    c: &Connection,
    me: u64,
    online: &HashMap<u64, &'static str>,
) -> Result<Value> {
    let mut guilds = Vec::new();
    let mut ids = Vec::new();
    for gid in store::guilds_of(c, me)? {
        let ps = member_presences(store::member_ids(c, gid)?.into_iter(), me, online, None);
        guilds.push(Value::Array(ps));
        ids.push(json!({ "id": gid.to_string(), "voice_states": [], "activity_instances": [] }));
    }
    let friends = friend_presences(c, me, online)?;
    Ok(json!({
        "guilds": ids,
        "merged_presences": { "guilds": guilds, "friends": friends },
        "merged_members": [],
        "lazy_private_channels": [],
    }))
}

/// READY. `online` fills the initial presences (friends at the top level, members in each guild),
/// so nobody looks offline until READY_SUPPLEMENTAL or their next change.
pub fn ready(
    c: &Connection,
    instance: &crate::Ctx,
    me: u64,
    session_id: &str,
    gateway_url: &str,
    online: &HashMap<u64, &'static str>,
) -> Result<Value> {
    let me_row = store::user(c, me)?.ok_or_else(|| anyhow!("unknown user {me}"))?;
    let mut users = Users::new(c, instance);
    let mut guilds = Vec::new();
    let mut merged = Vec::new();
    let mut known = Vec::new();
    for gid in store::guilds_of(c, me)? {
        guilds.push(guild(c, &mut users, gid, me, false, online)?);
        let members = store::members(c, gid)?;
        merged.push(
            members
                .iter()
                .map(|m| json::member(m, None))
                .collect::<Vec<_>>(),
        );
        for m in &members {
            if m.user_id != me && !known.contains(&m.user_id) {
                known.push(m.user_id);
            }
        }
    }
    let read_state: Vec<Value> = store::read_states(c, me)?
        .into_iter()
        .map(|(ch, m)| json!({ "id": ch.to_string(), "last_message_id": m.to_string(), "mention_count": 0, "last_pin_timestamp": null }))
        .collect();
    let private: Vec<Value> = store::private_channels(c, me)?
        .iter()
        .map(|ch| private_channel(c, &mut users, ch.id, me))
        .collect::<Result<_>>()?;
    let relationships: Vec<Value> = store::relationships(c, me)?
        .into_iter()
        .map(|(u, k, since)| relationship(&mut users, u, k, since))
        .collect::<Result<_>>()?;
    let users_list: Vec<Value> = known.iter().map(|u| users.get(*u)).collect::<Result<_>>()?;
    let presences = friend_presences(c, me, online)?;
    Ok(json!({
        "v": 9,
        "user": json::me(&me_row, instance),
        "session_id": session_id,
        "session_type": "normal",
        "resume_gateway_url": gateway_url,
        "guilds": guilds,
        "merged_members": merged,
        "users": users_list,
        "private_channels": private,
        "relationships": relationships,
        "presences": presences,
        "read_state": { "entries": read_state, "partial": false, "version": 0 },
        "user_guild_settings": { "entries": crate::settings::ready_entries(c, me)?, "partial": false, "version": 0 },
        "user_settings_proto": crate::settings::ready_proto(c, me)?,
        "guild_join_requests": [],
        "connected_accounts": [],
        "sessions": [],
        "country_code": "FR",
        "geo_ordered_rtc_regions": [],
        "fenix": { "instance": instance.name },
    }))
}
