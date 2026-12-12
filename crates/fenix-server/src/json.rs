//! Discord-shaped JSON for the objects the client reads. Field types follow the client's models
//! (docs/SERVER_PROTOCOL.md): one wrong type in READY loses the whole event.

use serde_json::{Value, json};

use crate::snowflake::timestamp_ms;

/// Permissions of `@everyone` in a new guild: see, read history, write, react, embed, attach,
/// invite, change nickname, connect, speak, use voice activity.
pub const EVERYONE_PERMISSIONS: u64 = (1 << 0)
    | (1 << 6)
    | (1 << 10)
    | (1 << 11)
    | (1 << 14)
    | (1 << 15)
    | (1 << 16)
    | (1 << 20)
    | (1 << 21)
    | (1 << 25)
    | (1 << 26);

pub struct UserRow {
    pub id: u64,
    pub username: String,
    pub global_name: Option<String>,
    pub avatar: Option<String>,
    pub email: Option<String>,
    pub bio: String,
    pub banner: Option<String>,
    pub pronouns: String,
}

/// Public user object. `username` carries the full handle (`clem@aragonite`): that is what people
/// see in profiles and type to add a friend.
pub fn user(u: &UserRow, instance: &str) -> Value {
    json!({
        "id": u.id.to_string(),
        "username": format!("{}@{instance}", u.username),
        "global_name": u.global_name,
        "avatar": u.avatar,
        "banner": u.banner,
        "discriminator": "0",
        "public_flags": 0,
        "flags": 0,
        "bot": false,
    })
}

/// `/users/@me` and READY `user`: the public object plus private account fields.
pub fn me(u: &UserRow, instance: &str) -> Value {
    let mut v = user(u, instance);
    let o = v.as_object_mut().expect("object");
    o.insert("email".into(), json!(u.email));
    o.insert("verified".into(), json!(true));
    o.insert("mfa_enabled".into(), json!(false));
    o.insert("premium_type".into(), json!(0));
    o.insert("bio".into(), json!(u.bio));
    o.insert("phone".into(), Value::Null);
    o.insert("nsfw_allowed".into(), json!(true));
    v
}

pub fn iso(ms: u64) -> String {
    let secs = (ms / 1000) as i64;
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}+00:00",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60,
        ms % 1000
    )
}

pub struct ChannelRow {
    pub id: u64,
    pub guild_id: Option<u64>,
    pub kind: u8,
    pub name: Option<String>,
    pub topic: Option<String>,
    pub position: i32,
    pub parent_id: Option<u64>,
    pub last_message_id: Option<u64>,
}

pub fn channel(c: &ChannelRow, recipients: Option<Vec<Value>>) -> Value {
    let mut v = json!({
        "id": c.id.to_string(),
        "type": c.kind,
        "name": c.name,
        "topic": c.topic,
        "position": c.position,
        "parent_id": c.parent_id.map(|p| p.to_string()),
        "last_message_id": c.last_message_id.map(|m| m.to_string()),
        "nsfw": false,
        "rate_limit_per_user": 0,
        "permission_overwrites": [],
        "flags": 0,
    });
    let o = v.as_object_mut().expect("object");
    if let Some(g) = c.guild_id {
        o.insert("guild_id".into(), json!(g.to_string()));
    }
    if c.kind == 2 {
        o.insert("bitrate".into(), json!(64_000));
        o.insert("user_limit".into(), json!(0));
    }
    if let Some(r) = recipients {
        o.insert("recipients".into(), json!(r));
    }
    v
}

pub struct RoleRow {
    pub id: u64,
    pub name: String,
    pub permissions: String,
    pub position: i32,
    pub color: u32,
    pub hoist: bool,
    pub mentionable: bool,
}

pub fn role(r: &RoleRow) -> Value {
    json!({
        "id": r.id.to_string(),
        "name": r.name,
        "permissions": r.permissions,
        "position": r.position,
        "color": r.color,
        "hoist": r.hoist,
        "mentionable": r.mentionable,
        "managed": false,
        "icon": null,
        "unicode_emoji": null,
        "flags": 0,
    })
}

pub struct MemberRow {
    pub user_id: u64,
    pub nick: Option<String>,
    pub roles: Vec<u64>,
    pub joined_ms: u64,
}

/// Member object; `user` is the full user, or `None` for READY `merged_members`, which carries
/// `user_id` only.
pub fn member(m: &MemberRow, user: Option<Value>) -> Value {
    let mut v = json!({
        "nick": m.nick,
        "roles": m.roles.iter().map(|r| r.to_string()).collect::<Vec<_>>(),
        "joined_at": iso(m.joined_ms),
        "deaf": false,
        "mute": false,
        "flags": 0,
        "pending": false,
        "avatar": null,
    });
    let o = v.as_object_mut().expect("object");
    match user {
        Some(u) => o.insert("user".into(), u),
        None => o.insert("user_id".into(), json!(m.user_id.to_string())),
    };
    v
}

pub struct MessageRow {
    pub id: u64,
    pub channel_id: u64,
    pub guild_id: Option<u64>,
    pub author: Value,
    pub content: String,
    pub kind: u8,
    pub edited_ms: Option<u64>,
    pub reference_id: Option<u64>,
    pub nonce: Option<String>,
}

pub fn message(m: &MessageRow) -> Value {
    let mut v = json!({
        "id": m.id.to_string(),
        "channel_id": m.channel_id.to_string(),
        "author": m.author,
        "content": m.content,
        "timestamp": iso(timestamp_ms(m.id)),
        "edited_timestamp": m.edited_ms.map(iso),
        "tts": false,
        "mention_everyone": false,
        "mentions": [],
        "mention_roles": [],
        "attachments": [],
        "embeds": [],
        "reactions": [],
        "pinned": false,
        "type": m.kind,
        "flags": 0,
        "components": [],
    });
    let o = v.as_object_mut().expect("object");
    if let Some(g) = m.guild_id {
        o.insert("guild_id".into(), json!(g.to_string()));
    }
    if let Some(n) = &m.nonce {
        o.insert("nonce".into(), json!(n));
    }
    if let Some(r) = m.reference_id {
        o.insert("message_reference".into(), json!({ "message_id": r.to_string(), "channel_id": m.channel_id.to_string(), "guild_id": m.guild_id.map(|g| g.to_string()) }));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_dates() {
        assert_eq!(iso(0), "1970-01-01T00:00:00.000+00:00");
        assert_eq!(iso(1_420_070_400_000), "2015-01-01T00:00:00.000+00:00");
        assert_eq!(iso(1_765_454_400_123), "2025-12-11T12:00:00.123+00:00");
        assert_eq!(iso(951_782_400_000), "2000-02-29T00:00:00.000+00:00");
    }
}
