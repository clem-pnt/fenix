use phoenix_api::{models::Snowflake, rest::guild_manage::AdminCall};
use serde_json::{Value, json};

pub fn mock_reply(c: &AdminCall) -> Value {
    use AdminCall as C;
    let user = |id: u64, name: &str| json!({ "id": id.to_string(), "username": name, "global_name": name, "avatar": null });
    match c {
        C::CreateChannel { name, kind, .. } => {
            json!({ "id": (phoenix_backend::reminders::now_unix() * 1000 + 7).to_string(), "name": name, "type": *kind as u8 })
        }
        C::Channel { channel } => json!({ "id": channel, "permission_overwrites": [
            { "id": "1", "type": 0, "allow": "0", "deny": "2048" }
        ]}),
        C::ChannelInvites { .. } | C::GuildInvites { .. } => json!([
            { "code": "phoenix", "uses": 3, "max_uses": 0, "max_age": 604800, "created_at": "2026-11-20T10:00:00Z",
              "inviter": user(2, "ferris"), "channel": { "id": "10", "name": "general" } }
        ]),
        C::Integrations { .. } => {
            json!([{ "id": "5", "name": "Phoenix Bot", "type": "discord", "enabled": true, "account": { "name": "Phoenix Bot" } }])
        }
        C::ChannelWebhooks { channel } => json!([
            { "id": "30", "type": 1, "name": "Captain Hook", "channel_id": channel, "avatar": null, "token": "t", "user": user(2, "ferris") },
            { "id": "31", "type": 2, "name": "Rust News #releases", "channel_id": channel, "avatar": null,
              "source_guild": { "id": "40", "name": "Rust", "icon": null }, "source_channel": { "id": "41", "name": "releases" }, "user": user(2, "ferris") }
        ]),
        C::CreateWebhook { channel, name } => {
            json!({ "id": "32", "type": 1, "name": name, "channel_id": channel, "avatar": null, "token": "t", "user": user(2, "ferris") })
        }
        C::Roles { guild } => json!([
            { "id": guild, "name": "@everyone", "permissions": "104324673", "position": 0, "color": 0, "hoist": false, "mentionable": false },
            { "id": "40", "name": "Crabs", "permissions": "8", "position": 2, "color": 15_158_332, "colors": { "primary_color": 15_158_332, "secondary_color": 3_447_003, "tertiary_color": null }, "hoist": true, "mentionable": false },
            { "id": "41", "name": "Ferrises", "permissions": "0", "position": 1, "color": 3_066_993, "hoist": false, "mentionable": true }
        ]),
        C::Emojis { .. } => {
            json!([{ "id": "11", "name": "ferris", "animated": false, "user": user(2, "ferris") }])
        }
        C::Stickers { .. } => {
            json!([{ "id": "12", "name": "wave", "format_type": 1, "tags": "wave", "user": user(2, "ferris") }])
        }
        C::SearchMembers { .. } => json!({ "members": [
            { "member": { "user": user(2, "ferris"), "roles": [], "joined_at": "2025-01-02T03:04:05Z", "nick": null }, "join_source_type": 1 },
            { "member": { "user": user(3, "crab"), "roles": [], "joined_at": "2026-06-01T12:00:00Z", "nick": "Crabby" }, "join_source_type": 1 }
        ], "total_result_count": 2 }),
        C::Bans { .. } => json!([{ "user": user(4, "spammer"), "reason": "Spam" }]),
        C::AuditLog { .. } => json!({ "audit_log_entries": [
            { "id": "20", "user_id": "2", "action_type": 10, "target_id": "10", "changes": [] },
            { "id": "21", "user_id": "2", "action_type": 22, "target_id": "4", "reason": "Spam" }
        ], "users": [user(2, "ferris"), user(4, "spammer")] }),
        C::UserSettings => {
            json!({ "restricted_guilds": [], "message_request_restricted_guild_ids": [] })
        }
        C::Server(s) => crate::server_mock::reply(s),
        C::Guild { guild } => {
            json!({ "id": guild, "name": "Phoenix", "icon": null, "description": "A demo server", "system_channel_id": "10", "system_channel_flags": 13,
            "afk_channel_id": null, "afk_timeout": 300, "default_message_notifications": 1, "premium_tier": 1, "features": ["COMMUNITY"] })
        }
        C::GuildProfile { guild } => {
            json!({ "id": guild, "name": "Phoenix", "description": "A demo server", "member_count": 3, "online_count": 2, "tag": "PHX", "visibility": 1,
            "traits": [{ "emoji_name": "crab", "label": "Rust", "position": 0 }], "game_application_ids": [] })
        }
        C::RoleMemberCounts { .. } => json!({}),
        C::RoleMemberIds { .. } => json!(["2"]),
        C::Soundboard { .. } => {
            json!({ "items": [{ "name": "ding", "sound_id": "30", "volume": 1.0, "emoji_name": "🔔", "user": user(2, "ferris") }] })
        }
        C::Widget { .. } => json!({ "enabled": false, "channel_id": null }),
        C::MemberVerification { .. } => {
            json!({ "version": "2026-01-01T00:00:00.000000+00:00", "description": null, "form_fields": [
                { "field_type": "TERMS", "label": "Read and agree to the server rules", "values": ["Be kind and respectful.", "Keep it on topic: Rust, GPUI and native clients."], "required": true }
            ]})
        }
        C::DiscoveryRequirements { guild } => {
            json!({ "guild_id": guild, "sufficient": true, "safe_environment": true, "healthy": true, "size": true, "protected": true })
        }
        C::Applications { .. } => json!([]),
        C::AuditLogFiltered { .. } => mock_reply(&C::AuditLog {
            guild: Snowflake(0),
            before: None,
            limit: 50,
        }),
        _ => Value::Null,
    }
}
