//! Synchronous queries, run through `Db::run` from async handlers.

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::json::{ChannelRow, EVERYONE_PERMISSIONS, MemberRow, RoleRow, UserRow};
use crate::snowflake::Snowflakes;

fn opt_id(v: Option<i64>) -> Option<u64> {
    v.map(|x| x as u64)
}

fn user_row(r: &Row) -> rusqlite::Result<UserRow> {
    Ok(UserRow {
        id: r.get::<_, i64>(0)? as u64,
        username: r.get(1)?,
        global_name: r.get(2)?,
        avatar: r.get(3)?,
        email: r.get(4)?,
        bio: r.get(5)?,
        banner: r.get(6)?,
        pronouns: r.get(7)?,
    })
}

const USER_COLS: &str = "id, username, global_name, avatar, email, bio, banner, pronouns";

pub fn user(c: &Connection, id: u64) -> Result<Option<UserRow>> {
    Ok(c.query_row(
        &format!("SELECT {USER_COLS} FROM users WHERE id = ?1"),
        [id as i64],
        user_row,
    )
    .optional()?)
}

/// Login accepts the email, the local username (`clem`) or the full handle (`clem@aragonite`).
pub fn user_for_login(
    c: &Connection,
    login: &str,
    instance: &str,
) -> Result<Option<(UserRow, String)>> {
    let login = login.trim();
    let local = login.strip_suffix(&format!("@{instance}")).unwrap_or(login);
    Ok(c.query_row(
        &format!("SELECT {USER_COLS}, password_hash FROM users WHERE email = ?1 OR username = ?2"),
        params![login, local],
        |r| Ok((user_row(r)?, r.get::<_, String>(8)?)),
    )
    .optional()?)
}

pub fn create_user(
    c: &Connection,
    ids: &Snowflakes,
    username: &str,
    email: Option<&str>,
    password_hash: &str,
    global_name: Option<&str>,
    now: u64,
) -> Result<u64> {
    let id = ids.next();
    c.execute(
        "INSERT INTO users (id, username, email, password_hash, global_name, created_ms) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![id as i64, username, email, password_hash, global_name, now as i64],
    )?;
    Ok(id)
}

pub fn username_taken(c: &Connection, username: &str) -> Result<bool> {
    Ok(c.query_row(
        "SELECT 1 FROM users WHERE username = ?1",
        [username],
        |_| Ok(()),
    )
    .optional()?
    .is_some())
}

pub fn email_taken(c: &Connection, email: &str) -> Result<bool> {
    Ok(
        c.query_row("SELECT 1 FROM users WHERE email = ?1", [email], |_| Ok(()))
            .optional()?
            .is_some(),
    )
}

pub fn add_token(c: &Connection, token: &str, user: u64, now: u64) -> Result<()> {
    c.execute(
        "INSERT INTO tokens (token, user_id, created_ms) VALUES (?1, ?2, ?3)",
        params![token, user as i64, now as i64],
    )?;
    Ok(())
}

/// Revokes a token; false if it did not exist.
pub fn delete_token(c: &Connection, token: &str) -> Result<bool> {
    Ok(c.execute("DELETE FROM tokens WHERE token = ?1", [token])? > 0)
}

pub fn user_for_token(c: &Connection, token: &str) -> Result<Option<u64>> {
    Ok(c.query_row(
        "SELECT user_id FROM tokens WHERE token = ?1",
        [token],
        |r| r.get::<_, i64>(0),
    )
    .optional()?
    .map(|v| v as u64))
}

fn channel_row(r: &Row) -> rusqlite::Result<ChannelRow> {
    Ok(ChannelRow {
        id: r.get::<_, i64>(0)? as u64,
        guild_id: opt_id(r.get(1)?),
        kind: r.get(2)?,
        name: r.get(3)?,
        topic: r.get(4)?,
        position: r.get(5)?,
        parent_id: opt_id(r.get(6)?),
        last_message_id: opt_id(r.get(7)?),
    })
}

const CHANNEL_COLS: &str = "id, guild_id, type, name, topic, position, parent_id, last_message_id";

pub fn channel(c: &Connection, id: u64) -> Result<Option<ChannelRow>> {
    Ok(c.query_row(
        &format!("SELECT {CHANNEL_COLS} FROM channels WHERE id = ?1"),
        [id as i64],
        channel_row,
    )
    .optional()?)
}

pub fn guild_channels(c: &Connection, guild: u64) -> Result<Vec<ChannelRow>> {
    let mut st = c.prepare(&format!(
        "SELECT {CHANNEL_COLS} FROM channels WHERE guild_id = ?1 ORDER BY position, id"
    ))?;
    let rows = st
        .query_map([guild as i64], channel_row)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

pub struct GuildRow {
    pub id: u64,
    pub name: String,
    pub icon: Option<String>,
    pub owner_id: u64,
}

pub fn guild(c: &Connection, id: u64) -> Result<Option<GuildRow>> {
    Ok(c.query_row(
        "SELECT id, name, icon, owner_id FROM guilds WHERE id = ?1",
        [id as i64],
        |r| {
            Ok(GuildRow {
                id: r.get::<_, i64>(0)? as u64,
                name: r.get(1)?,
                icon: r.get(2)?,
                owner_id: r.get::<_, i64>(3)? as u64,
            })
        },
    )
    .optional()?)
}

pub fn guilds_of(c: &Connection, user: u64) -> Result<Vec<u64>> {
    let mut st = c.prepare("SELECT guild_id FROM members WHERE user_id = ?1 ORDER BY joined_ms")?;
    let rows = st
        .query_map([user as i64], |r| r.get::<_, i64>(0).map(|v| v as u64))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

pub fn roles(c: &Connection, guild: u64) -> Result<Vec<RoleRow>> {
    let mut st = c.prepare("SELECT id, name, permissions, position, color, hoist, mentionable FROM roles WHERE guild_id = ?1 ORDER BY position")?;
    let rows = st
        .query_map([guild as i64], |r| {
            Ok(RoleRow {
                id: r.get::<_, i64>(0)? as u64,
                name: r.get(1)?,
                permissions: r.get(2)?,
                position: r.get(3)?,
                color: r.get::<_, i64>(4)? as u32,
                hoist: r.get(5)?,
                mentionable: r.get(6)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

pub fn members(c: &Connection, guild: u64) -> Result<Vec<MemberRow>> {
    let mut st = c.prepare("SELECT user_id, nick, roles, joined_ms FROM members WHERE guild_id = ?1 ORDER BY joined_ms")?;
    let rows = st
        .query_map([guild as i64], |r| {
            let roles: String = r.get(2)?;
            Ok(MemberRow {
                user_id: r.get::<_, i64>(0)? as u64,
                nick: r.get(1)?,
                roles: serde_json::from_str(&roles).unwrap_or_default(),
                joined_ms: r.get::<_, i64>(3)? as u64,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

pub fn member_ids(c: &Connection, guild: u64) -> Result<Vec<u64>> {
    let mut st = c.prepare("SELECT user_id FROM members WHERE guild_id = ?1")?;
    let rows = st
        .query_map([guild as i64], |r| r.get::<_, i64>(0).map(|v| v as u64))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

pub fn is_member(c: &Connection, guild: u64, user: u64) -> Result<bool> {
    Ok(c.query_row(
        "SELECT 1 FROM members WHERE guild_id = ?1 AND user_id = ?2",
        params![guild as i64, user as i64],
        |_| Ok(()),
    )
    .optional()?
    .is_some())
}

pub fn add_member(c: &Connection, guild: u64, user: u64, now: u64) -> Result<()> {
    c.execute(
        "INSERT OR IGNORE INTO members (guild_id, user_id, joined_ms) VALUES (?1, ?2, ?3)",
        params![guild as i64, user as i64, now as i64],
    )?;
    Ok(())
}

pub struct NewChannel {
    pub name: String,
    pub kind: u8,
    pub parent: Option<u64>,
    pub topic: Option<String>,
}

pub fn insert_channel(
    c: &Connection,
    ids: &Snowflakes,
    guild: u64,
    ch: &NewChannel,
) -> Result<u64> {
    let id = ids.next();
    let position: i32 = c.query_row(
        "SELECT COALESCE(MAX(position) + 1, 0) FROM channels WHERE guild_id = ?1 AND type = ?2",
        params![guild as i64, ch.kind],
        |r| r.get(0),
    )?;
    c.execute(
        "INSERT INTO channels (id, guild_id, type, name, topic, position, parent_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![id as i64, guild as i64, ch.kind, ch.name, ch.topic, position, ch.parent.map(|p| p as i64)],
    )?;
    Ok(id)
}

/// Creates a guild with its `@everyone` role (id = guild id, as the client expects) and the owner
/// as first member.
pub fn create_guild(
    c: &mut Connection,
    ids: &Snowflakes,
    owner: u64,
    name: &str,
    now: u64,
) -> Result<u64> {
    let tx = c.transaction()?;
    let id = ids.next();
    tx.execute(
        "INSERT INTO guilds (id, name, owner_id) VALUES (?1, ?2, ?3)",
        params![id as i64, name, owner as i64],
    )?;
    tx.execute("INSERT INTO roles (id, guild_id, name, permissions, position) VALUES (?1, ?1, '@everyone', ?2, 0)", params![id as i64, EVERYONE_PERMISSIONS.to_string()])?;
    tx.execute(
        "INSERT INTO members (guild_id, user_id, joined_ms) VALUES (?1, ?2, ?3)",
        params![id as i64, owner as i64, now as i64],
    )?;
    tx.commit()?;
    Ok(id)
}

pub fn insert_message(
    c: &Connection,
    id: u64,
    channel: u64,
    author: u64,
    content: &str,
    reference: Option<u64>,
    nonce: Option<&str>,
) -> Result<()> {
    c.execute(
        "INSERT INTO messages (id, channel_id, author_id, content, reference_id, nonce) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![id as i64, channel as i64, author as i64, content, reference.map(|r| r as i64), nonce],
    )?;
    c.execute(
        "UPDATE channels SET last_message_id = ?1 WHERE id = ?2",
        params![id as i64, channel as i64],
    )?;
    Ok(())
}

pub struct StoredMessage {
    pub id: u64,
    pub author_id: u64,
    pub content: String,
    pub kind: u8,
    pub edited_ms: Option<u64>,
    pub reference_id: Option<u64>,
    pub nonce: Option<String>,
}

pub enum Page {
    Latest,
    Before(u64),
    After(u64),
    Around(u64),
}

pub fn messages(
    c: &Connection,
    channel: u64,
    page: Page,
    limit: u32,
) -> Result<Vec<StoredMessage>> {
    const COLS: &str = "id, author_id, content, type, edited_ms, reference_id, nonce";
    let map = |r: &Row| {
        Ok(StoredMessage {
            id: r.get::<_, i64>(0)? as u64,
            author_id: r.get::<_, i64>(1)? as u64,
            content: r.get(2)?,
            kind: r.get(3)?,
            edited_ms: opt_id(r.get(4)?),
            reference_id: opt_id(r.get(5)?),
            nonce: r.get(6)?,
        })
    };
    let ch = channel as i64;
    let lim = i64::from(limit.clamp(1, 100));
    let mut out: Vec<StoredMessage> = match page {
        Page::Latest => c.prepare(&format!("SELECT {COLS} FROM messages WHERE channel_id = ?1 ORDER BY id DESC LIMIT ?2"))?.query_map(params![ch, lim], map)?.collect::<rusqlite::Result<_>>()?,
        Page::Before(b) => c.prepare(&format!("SELECT {COLS} FROM messages WHERE channel_id = ?1 AND id < ?2 ORDER BY id DESC LIMIT ?3"))?.query_map(params![ch, b as i64, lim], map)?.collect::<rusqlite::Result<_>>()?,
        Page::After(a) => c.prepare(&format!("SELECT {COLS} FROM messages WHERE channel_id = ?1 AND id > ?2 ORDER BY id ASC LIMIT ?3"))?.query_map(params![ch, a as i64, lim], map)?.collect::<rusqlite::Result<_>>()?,
        Page::Around(m) => {
            let half = (lim / 2).max(1);
            let mut older: Vec<StoredMessage> = c.prepare(&format!("SELECT {COLS} FROM messages WHERE channel_id = ?1 AND id <= ?2 ORDER BY id DESC LIMIT ?3"))?.query_map(params![ch, m as i64, half + 1], map)?.collect::<rusqlite::Result<_>>()?;
            let newer: Vec<StoredMessage> = c.prepare(&format!("SELECT {COLS} FROM messages WHERE channel_id = ?1 AND id > ?2 ORDER BY id ASC LIMIT ?3"))?.query_map(params![ch, m as i64, lim - half], map)?.collect::<rusqlite::Result<_>>()?;
            older.extend(newer);
            older
        }
    };
    out.sort_by_key(|m| std::cmp::Reverse(m.id));
    Ok(out)
}

/// Recent messages that mention `user` (or @everyone when `everyone`) in the guilds they belong to,
/// newest first: (guild, channel, message).
pub fn mentions(
    c: &Connection,
    user: u64,
    everyone: bool,
    before: Option<u64>,
    limit: u32,
) -> Result<Vec<(u64, u64, StoredMessage)>> {
    let tag = format!("%<@{user}>%");
    let tag_nick = format!("%<@!{user}>%");
    let mut st = c.prepare(
        "SELECT m.id, m.author_id, m.content, m.type, m.edited_ms, m.reference_id, m.nonce, ch.guild_id, m.channel_id
         FROM messages m
         JOIN channels ch ON ch.id = m.channel_id
         JOIN members mb ON mb.guild_id = ch.guild_id AND mb.user_id = ?1
         WHERE m.author_id != ?1 AND m.id < ?2
           AND (m.content LIKE ?3 OR m.content LIKE ?4 OR (?5 AND (m.content LIKE '%@everyone%' OR m.content LIKE '%@here%')))
         ORDER BY m.id DESC LIMIT ?6",
    )?;
    let rows = st.query_map(
        params![
            user as i64,
            before.map_or(i64::MAX, |b| b as i64),
            tag,
            tag_nick,
            everyone,
            i64::from(limit.clamp(1, 100))
        ],
        |r| {
            Ok((
                r.get::<_, i64>(7)? as u64,
                r.get::<_, i64>(8)? as u64,
                StoredMessage {
                    id: r.get::<_, i64>(0)? as u64,
                    author_id: r.get::<_, i64>(1)? as u64,
                    content: r.get(2)?,
                    kind: r.get(3)?,
                    edited_ms: opt_id(r.get(4)?),
                    reference_id: opt_id(r.get(5)?),
                    nonce: r.get(6)?,
                },
            ))
        },
    )?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn message(c: &Connection, channel: u64, id: u64) -> Result<Option<StoredMessage>> {
    Ok(c.query_row(
        "SELECT id, author_id, content, type, edited_ms, reference_id, nonce FROM messages WHERE id = ?1 AND channel_id = ?2",
        params![id as i64, channel as i64],
        |r| {
            Ok(StoredMessage {
                id: r.get::<_, i64>(0)? as u64,
                author_id: r.get::<_, i64>(1)? as u64,
                content: r.get(2)?,
                kind: r.get(3)?,
                edited_ms: opt_id(r.get(4)?),
                reference_id: opt_id(r.get(5)?),
                nonce: r.get(6)?,
            })
        },
    )
    .optional()?)
}

pub fn insert_system_message(
    c: &Connection,
    id: u64,
    channel: u64,
    author: u64,
    kind: u8,
) -> Result<()> {
    c.execute("INSERT INTO messages (id, channel_id, author_id, content, type) VALUES (?1, ?2, ?3, '', ?4)", params![id as i64, channel as i64, author as i64, kind])?;
    c.execute(
        "UPDATE channels SET last_message_id = ?1 WHERE id = ?2",
        params![id as i64, channel as i64],
    )?;
    Ok(())
}

pub fn edit_message(c: &Connection, id: u64, content: &str, now: u64) -> Result<()> {
    c.execute(
        "UPDATE messages SET content = ?1, edited_ms = ?2 WHERE id = ?3",
        params![content, now as i64, id as i64],
    )?;
    Ok(())
}

pub fn delete_message(c: &Connection, id: u64) -> Result<()> {
    c.execute("DELETE FROM messages WHERE id = ?1", [id as i64])?;
    Ok(())
}

// --- Reactions ---------------------------------------------------------------------------------

/// A reaction emoji: unicode (`name` only) or custom (`id`, with its name).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Emoji {
    pub name: Option<String>,
    pub id: Option<u64>,
    pub animated: bool,
}

impl Emoji {
    /// Parses the route form: `👍`, `name:id` or `_:id`.
    pub fn parse(raw: &str) -> Option<Self> {
        let raw = raw.trim();
        if raw.is_empty() || raw.chars().count() > 64 {
            return None;
        }
        match raw.rsplit_once(':') {
            Some((name, id)) if id.chars().all(|c| c.is_ascii_digit()) && !id.is_empty() => {
                Some(Self {
                    name: (name != "_" && !name.is_empty()).then(|| name.to_owned()),
                    id: Some(id.parse().ok()?),
                    animated: false,
                })
            }
            _ => Some(Self {
                name: Some(raw.to_owned()),
                id: None,
                animated: false,
            }),
        }
    }

    pub fn key(&self) -> String {
        self.id
            .map_or_else(|| self.name.clone().unwrap_or_default(), |i| i.to_string())
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::json!({ "id": self.id.map(|i| i.to_string()), "name": self.name, "animated": self.animated })
    }
}

/// Adds a reaction; `false` when it was already there.
pub fn add_reaction(c: &Connection, message: u64, user: u64, e: &Emoji, now: u64) -> Result<bool> {
    let n = c.execute(
        "INSERT OR IGNORE INTO reactions (message_id, user_id, emoji_key, emoji_name, emoji_id, created_ms) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![message as i64, user as i64, e.key(), e.name, e.id.map(|i| i as i64), now as i64],
    )?;
    Ok(n > 0)
}

pub fn remove_reaction(c: &Connection, message: u64, user: u64, e: &Emoji) -> Result<bool> {
    let n = c.execute(
        "DELETE FROM reactions WHERE message_id = ?1 AND user_id = ?2 AND emoji_key = ?3",
        params![message as i64, user as i64, e.key()],
    )?;
    Ok(n > 0)
}

/// Reactions of a message, in the order they were first added: (emoji, count, includes `viewer`).
pub fn reactions(c: &Connection, message: u64, viewer: u64) -> Result<Vec<(Emoji, u32, bool)>> {
    let mut st = c.prepare(
        "SELECT COALESCE(MAX(e.name), r.emoji_name), r.emoji_id, COUNT(*), MAX(r.user_id = ?2), COALESCE(MAX(e.animated), 0)
         FROM reactions r LEFT JOIN emojis e ON e.id = r.emoji_id
         WHERE r.message_id = ?1 GROUP BY r.emoji_key ORDER BY MIN(r.created_ms), MIN(r.rowid)",
    )?;
    let rows = st
        .query_map(params![message as i64, viewer as i64], |r| {
            Ok((
                Emoji {
                    name: r.get(0)?,
                    id: opt_id(r.get(1)?),
                    animated: r.get::<_, i64>(4)? != 0,
                },
                r.get::<_, i64>(2)? as u32,
                r.get::<_, i64>(3)? != 0,
            ))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

pub fn reaction_users(c: &Connection, message: u64, e: &Emoji, limit: u32) -> Result<Vec<u64>> {
    let mut st = c.prepare("SELECT user_id FROM reactions WHERE message_id = ?1 AND emoji_key = ?2 ORDER BY created_ms LIMIT ?3")?;
    let rows = st
        .query_map(
            params![message as i64, e.key(), i64::from(limit.clamp(1, 100))],
            |r| r.get::<_, i64>(0).map(|v| v as u64),
        )?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

// --- Custom emojis -----------------------------------------------------------------------------

/// A custom guild emoji.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmojiRow {
    pub id: u64,
    pub guild_id: u64,
    pub name: String,
    pub animated: bool,
    pub user_id: Option<u64>,
    pub available: bool,
}

const EMOJI_COLS: &str = "id, guild_id, name, animated, user_id, available";

fn emoji_row(r: &Row) -> rusqlite::Result<EmojiRow> {
    Ok(EmojiRow {
        id: r.get::<_, i64>(0)? as u64,
        guild_id: r.get::<_, i64>(1)? as u64,
        name: r.get(2)?,
        animated: r.get::<_, i64>(3)? != 0,
        user_id: opt_id(r.get(4)?),
        available: r.get::<_, i64>(5)? != 0,
    })
}

/// Custom emojis of a guild, oldest first.
pub fn guild_emojis(c: &Connection, guild: u64) -> Result<Vec<EmojiRow>> {
    let mut st = c.prepare(&format!(
        "SELECT {EMOJI_COLS} FROM emojis WHERE guild_id = ?1 ORDER BY id"
    ))?;
    let rows = st
        .query_map([guild as i64], emoji_row)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

pub fn emoji(c: &Connection, id: u64) -> Result<Option<EmojiRow>> {
    Ok(c.query_row(
        &format!("SELECT {EMOJI_COLS} FROM emojis WHERE id = ?1"),
        [id as i64],
        emoji_row,
    )
    .optional()?)
}

pub fn create_emoji(c: &Connection, e: &EmojiRow) -> Result<()> {
    c.execute(
        "INSERT INTO emojis (id, guild_id, name, animated, user_id, available) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![e.id as i64, e.guild_id as i64, e.name, e.animated, e.user_id.map(|u| u as i64), e.available],
    )?;
    Ok(())
}

pub fn rename_emoji(c: &Connection, id: u64, name: &str) -> Result<()> {
    c.execute(
        "UPDATE emojis SET name = ?1 WHERE id = ?2",
        params![name, id as i64],
    )?;
    Ok(())
}

/// The guild's custom emojis most used in reactions inside the guild, most used first.
pub fn top_emojis(c: &Connection, guild: u64, limit: u32) -> Result<Vec<u64>> {
    let mut st = c.prepare(
        "SELECT r.emoji_id FROM reactions r
         JOIN emojis e ON e.id = r.emoji_id AND e.guild_id = ?1
         JOIN messages m ON m.id = r.message_id
         JOIN channels ch ON ch.id = m.channel_id AND ch.guild_id = ?1
         GROUP BY r.emoji_id ORDER BY COUNT(*) DESC, r.emoji_id LIMIT ?2",
    )?;
    let rows = st
        .query_map(params![guild as i64, i64::from(limit)], |r| {
            r.get::<_, i64>(0).map(|v| v as u64)
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

pub fn delete_emoji(c: &Connection, id: u64) -> Result<()> {
    c.execute("DELETE FROM emojis WHERE id = ?1", [id as i64])?;
    Ok(())
}

// --- Invites -----------------------------------------------------------------------------------

pub struct InviteRow {
    pub code: String,
    pub guild_id: u64,
    pub channel_id: u64,
    pub inviter_id: u64,
    pub max_age: u64,
    pub max_uses: u64,
    pub uses: u64,
    pub temporary: bool,
    pub created_ms: u64,
}

impl InviteRow {
    pub fn expires_ms(&self) -> Option<u64> {
        (self.max_age > 0).then(|| self.created_ms + self.max_age * 1000)
    }

    pub fn usable(&self, now: u64) -> bool {
        self.expires_ms().is_none_or(|e| now < e)
            && (self.max_uses == 0 || self.uses < self.max_uses)
    }
}

const INVITE_COLS: &str =
    "code, guild_id, channel_id, inviter_id, max_age, max_uses, uses, temporary, created_ms";

fn invite_row(r: &Row) -> rusqlite::Result<InviteRow> {
    Ok(InviteRow {
        code: r.get(0)?,
        guild_id: r.get::<_, i64>(1)? as u64,
        channel_id: r.get::<_, i64>(2)? as u64,
        inviter_id: r.get::<_, i64>(3)? as u64,
        max_age: r.get::<_, i64>(4)? as u64,
        max_uses: r.get::<_, i64>(5)? as u64,
        uses: r.get::<_, i64>(6)? as u64,
        temporary: r.get(7)?,
        created_ms: r.get::<_, i64>(8)? as u64,
    })
}

pub fn insert_invite(c: &Connection, i: &InviteRow) -> Result<()> {
    c.execute(
        &format!("INSERT INTO invites ({INVITE_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)"),
        params![
            i.code,
            i.guild_id as i64,
            i.channel_id as i64,
            i.inviter_id as i64,
            i.max_age as i64,
            i.max_uses as i64,
            i.uses as i64,
            i.temporary,
            i.created_ms as i64
        ],
    )?;
    Ok(())
}

pub fn invite(c: &Connection, code: &str) -> Result<Option<InviteRow>> {
    Ok(c.query_row(
        &format!("SELECT {INVITE_COLS} FROM invites WHERE code = ?1"),
        [code],
        invite_row,
    )
    .optional()?)
}

pub fn invites_where(c: &Connection, column: &str, id: u64) -> Result<Vec<InviteRow>> {
    debug_assert!(matches!(column, "guild_id" | "channel_id"));
    let mut st = c.prepare(&format!(
        "SELECT {INVITE_COLS} FROM invites WHERE {column} = ?1 ORDER BY created_ms"
    ))?;
    let rows = st
        .query_map([id as i64], invite_row)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

pub fn use_invite(c: &Connection, code: &str) -> Result<()> {
    c.execute("UPDATE invites SET uses = uses + 1 WHERE code = ?1", [code])?;
    Ok(())
}

pub fn delete_invite(c: &Connection, code: &str) -> Result<()> {
    c.execute("DELETE FROM invites WHERE code = ?1", [code])?;
    Ok(())
}

pub fn remove_member(c: &Connection, guild: u64, user: u64) -> Result<bool> {
    Ok(c.execute(
        "DELETE FROM members WHERE guild_id = ?1 AND user_id = ?2",
        params![guild as i64, user as i64],
    )? > 0)
}

// --- Relationships -----------------------------------------------------------------------------

pub const FRIEND: u8 = 1;
pub const BLOCKED: u8 = 2;
pub const INCOMING: u8 = 3;
pub const OUTGOING: u8 = 4;

pub fn relationship(c: &Connection, user: u64, other: u64) -> Result<Option<(u8, u64)>> {
    Ok(c.query_row(
        "SELECT type, since_ms FROM relationships WHERE user_id = ?1 AND other_id = ?2",
        params![user as i64, other as i64],
        |r| Ok((r.get::<_, u8>(0)?, r.get::<_, i64>(1)? as u64)),
    )
    .optional()?)
}

pub fn set_relationship(c: &Connection, user: u64, other: u64, kind: u8, now: u64) -> Result<()> {
    c.execute(
        "INSERT INTO relationships (user_id, other_id, type, since_ms) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (user_id, other_id) DO UPDATE SET type = excluded.type, since_ms = excluded.since_ms",
        params![user as i64, other as i64, kind, now as i64],
    )?;
    Ok(())
}

pub fn delete_relationship(c: &Connection, user: u64, other: u64) -> Result<Option<u8>> {
    let old = relationship(c, user, other)?.map(|(k, _)| k);
    c.execute(
        "DELETE FROM relationships WHERE user_id = ?1 AND other_id = ?2",
        params![user as i64, other as i64],
    )?;
    Ok(old)
}

pub fn relationships(c: &Connection, user: u64) -> Result<Vec<(u64, u8, u64)>> {
    let mut st = c.prepare(
        "SELECT other_id, type, since_ms FROM relationships WHERE user_id = ?1 ORDER BY since_ms",
    )?;
    let rows = st
        .query_map([user as i64], |r| {
            Ok((
                r.get::<_, i64>(0)? as u64,
                r.get::<_, u8>(1)?,
                r.get::<_, i64>(2)? as u64,
            ))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

pub fn user_by_name(c: &Connection, username: &str) -> Result<Option<u64>> {
    Ok(c.query_row(
        "SELECT id FROM users WHERE username = ?1",
        [username],
        |r| r.get::<_, i64>(0),
    )
    .optional()?
    .map(|v| v as u64))
}

pub fn share_guild(c: &Connection, a: u64, b: u64) -> Result<bool> {
    Ok(c.query_row(
        "SELECT 1 FROM members m1 JOIN members m2 ON m1.guild_id = m2.guild_id WHERE m1.user_id = ?1 AND m2.user_id = ?2 LIMIT 1",
        params![a as i64, b as i64],
        |_| Ok(()),
    )
    .optional()?
    .is_some())
}

// --- Private channels --------------------------------------------------------------------------

pub fn recipients(c: &Connection, channel: u64) -> Result<Vec<u64>> {
    let mut st =
        c.prepare("SELECT user_id FROM channel_recipients WHERE channel_id = ?1 ORDER BY rowid")?;
    let rows = st
        .query_map([channel as i64], |r| r.get::<_, i64>(0).map(|v| v as u64))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

pub fn private_channels(c: &Connection, user: u64) -> Result<Vec<ChannelRow>> {
    let mut st = c.prepare(&format!(
        "SELECT {} FROM channels ch JOIN channel_recipients r ON r.channel_id = ch.id WHERE r.user_id = ?1 AND ch.guild_id IS NULL ORDER BY COALESCE(ch.last_message_id, ch.id) DESC",
        CHANNEL_COLS.split(", ").map(|c| format!("ch.{c}")).collect::<Vec<_>>().join(", ")
    ))?;
    let rows = st
        .query_map([user as i64], channel_row)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

/// The one-to-one DM between `a` and `b`, if it exists.
pub fn find_dm(c: &Connection, a: u64, b: u64) -> Result<Option<u64>> {
    Ok(c.query_row(
        "SELECT ch.id FROM channels ch
         JOIN channel_recipients ra ON ra.channel_id = ch.id AND ra.user_id = ?1
         JOIN channel_recipients rb ON rb.channel_id = ch.id AND rb.user_id = ?2
         WHERE ch.type = 1 LIMIT 1",
        params![a as i64, b as i64],
        |r| r.get::<_, i64>(0),
    )
    .optional()?
    .map(|v| v as u64))
}

pub fn create_private_channel(
    c: &mut Connection,
    ids: &Snowflakes,
    kind: u8,
    owner: u64,
    members: &[u64],
) -> Result<u64> {
    let tx = c.transaction()?;
    let id = ids.next();
    tx.execute(
        "INSERT INTO channels (id, type, owner_id) VALUES (?1, ?2, ?3)",
        params![id as i64, kind, owner as i64],
    )?;
    for u in members {
        tx.execute(
            "INSERT OR IGNORE INTO channel_recipients (channel_id, user_id) VALUES (?1, ?2)",
            params![id as i64, *u as i64],
        )?;
    }
    tx.commit()?;
    Ok(id)
}

pub fn channel_owner(c: &Connection, channel: u64) -> Result<Option<u64>> {
    Ok(c.query_row(
        "SELECT owner_id FROM channels WHERE id = ?1",
        [channel as i64],
        |r| r.get::<_, Option<i64>>(0),
    )
    .optional()?
    .flatten()
    .map(|v| v as u64))
}

// --- Attachments -------------------------------------------------------------------------------

pub struct AttachmentRow {
    pub id: u64,
    pub channel_id: u64,
    pub filename: String,
    pub size: u64,
    pub content_type: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub key: String,
    pub description: Option<String>,
    pub duration_secs: Option<f64>,
    pub waveform: Option<String>,
}

const ATTACHMENT_COLS: &str = "id, channel_id, filename, size, content_type, width, height, key, description, duration_secs, waveform";

fn attachment_row(r: &Row) -> rusqlite::Result<AttachmentRow> {
    Ok(AttachmentRow {
        id: r.get::<_, i64>(0)? as u64,
        channel_id: r.get::<_, i64>(1)? as u64,
        filename: r.get(2)?,
        size: r.get::<_, i64>(3)? as u64,
        content_type: r.get(4)?,
        width: r.get::<_, Option<i64>>(5)?.map(|v| v as u32),
        height: r.get::<_, Option<i64>>(6)?.map(|v| v as u32),
        key: r.get(7)?,
        description: r.get(8)?,
        duration_secs: r.get(9)?,
        waveform: r.get(10)?,
    })
}

pub fn insert_attachment(c: &Connection, message: u64, a: &AttachmentRow) -> Result<()> {
    c.execute(
        &format!("INSERT INTO attachments (message_id, {ATTACHMENT_COLS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)"),
        params![
            message as i64,
            a.id as i64,
            a.channel_id as i64,
            a.filename,
            a.size as i64,
            a.content_type,
            a.width.map(i64::from),
            a.height.map(i64::from),
            a.key,
            a.description,
            a.duration_secs,
            a.waveform
        ],
    )?;
    Ok(())
}

pub fn attachments(c: &Connection, message: u64) -> Result<Vec<AttachmentRow>> {
    let mut st = c.prepare(&format!(
        "SELECT {ATTACHMENT_COLS} FROM attachments WHERE message_id = ?1 ORDER BY id"
    ))?;
    let rows = st
        .query_map([message as i64], attachment_row)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

pub fn attachment(c: &Connection, id: u64) -> Result<Option<AttachmentRow>> {
    Ok(c.query_row(
        &format!("SELECT {ATTACHMENT_COLS} FROM attachments WHERE id = ?1"),
        [id as i64],
        attachment_row,
    )
    .optional()?)
}

// --- Profiles and guild settings -----------------------------------------------------------------

pub fn update_user(
    c: &Connection,
    id: u64,
    avatar: Option<Option<&str>>,
    global_name: Option<Option<&str>>,
    bio: Option<&str>,
) -> Result<()> {
    if let Some(a) = avatar {
        c.execute(
            "UPDATE users SET avatar = ?1 WHERE id = ?2",
            params![a, id as i64],
        )?;
    }
    if let Some(g) = global_name {
        c.execute(
            "UPDATE users SET global_name = ?1 WHERE id = ?2",
            params![g, id as i64],
        )?;
    }
    if let Some(b) = bio {
        c.execute(
            "UPDATE users SET bio = ?1 WHERE id = ?2",
            params![b, id as i64],
        )?;
    }
    Ok(())
}

pub fn update_guild(
    c: &Connection,
    id: u64,
    name: Option<&str>,
    icon: Option<Option<&str>>,
) -> Result<()> {
    if let Some(n) = name {
        c.execute(
            "UPDATE guilds SET name = ?1 WHERE id = ?2",
            params![n, id as i64],
        )?;
    }
    if let Some(i) = icon {
        c.execute(
            "UPDATE guilds SET icon = ?1 WHERE id = ?2",
            params![i, id as i64],
        )?;
    }
    Ok(())
}

// --- Permissions -------------------------------------------------------------------------------

pub mod perm {
    pub const KICK: u64 = 1 << 1;
    pub const BAN: u64 = 1 << 2;
    pub const ADMINISTRATOR: u64 = 1 << 3;
    pub const MANAGE_CHANNELS: u64 = 1 << 4;
    pub const MANAGE_GUILD: u64 = 1 << 5;
    pub const VIEW_CHANNEL: u64 = 1 << 10;
    pub const MANAGE_MESSAGES: u64 = 1 << 13;
    pub const CHANGE_NICKNAME: u64 = 1 << 26;
    pub const MANAGE_NICKNAMES: u64 = 1 << 27;
    pub const MANAGE_ROLES: u64 = 1 << 28;
    /// Discord's MANAGE_GUILD_EXPRESSIONS (formerly MANAGE_EMOJIS_AND_STICKERS).
    pub const MANAGE_EXPRESSIONS: u64 = 1 << 30;
    /// Everything the client knows about.
    pub const ALL: u64 = (1 << 51) - 1;
}

/// Guild-level permissions of `user`: the owner and administrators have them all, others get
/// `@everyone` plus their roles.
pub fn permissions(c: &Connection, guild: u64, user: u64) -> Result<u64> {
    let Some(g) = self::guild(c, guild)? else {
        return Ok(0);
    };
    if g.owner_id == user {
        return Ok(perm::ALL);
    }
    let Some(m) = members(c, guild)?.into_iter().find(|m| m.user_id == user) else {
        return Ok(0);
    };
    let mut bits = 0u64;
    for r in roles(c, guild)? {
        if r.id == guild || m.roles.contains(&r.id) {
            bits |= r.permissions.parse::<u64>().unwrap_or(0);
        }
    }
    Ok(if bits & perm::ADMINISTRATOR != 0 {
        perm::ALL
    } else {
        bits
    })
}

// --- Channels, guilds, roles, members ------------------------------------------------------------

pub fn update_channel(
    c: &Connection,
    id: u64,
    name: Option<&str>,
    topic: Option<Option<&str>>,
    parent: Option<Option<u64>>,
    position: Option<i32>,
) -> Result<()> {
    if let Some(n) = name {
        c.execute(
            "UPDATE channels SET name = ?1 WHERE id = ?2",
            params![n, id as i64],
        )?;
    }
    if let Some(t) = topic {
        c.execute(
            "UPDATE channels SET topic = ?1 WHERE id = ?2",
            params![t, id as i64],
        )?;
    }
    if let Some(p) = parent {
        c.execute(
            "UPDATE channels SET parent_id = ?1 WHERE id = ?2",
            params![p.map(|p| p as i64), id as i64],
        )?;
    }
    if let Some(p) = position {
        c.execute(
            "UPDATE channels SET position = ?1 WHERE id = ?2",
            params![p, id as i64],
        )?;
    }
    Ok(())
}

pub fn delete_channel(c: &Connection, id: u64) -> Result<()> {
    c.execute(
        "UPDATE channels SET parent_id = NULL WHERE parent_id = ?1",
        [id as i64],
    )?;
    c.execute("DELETE FROM channels WHERE id = ?1", [id as i64])?;
    Ok(())
}

pub fn delete_guild(c: &Connection, id: u64) -> Result<()> {
    c.execute("DELETE FROM guilds WHERE id = ?1", [id as i64])?;
    Ok(())
}

pub fn create_role(c: &Connection, ids: &Snowflakes, guild: u64, r: &RoleRow) -> Result<u64> {
    let id = ids.next();
    let position: i32 = c.query_row(
        "SELECT COALESCE(MAX(position) + 1, 1) FROM roles WHERE guild_id = ?1",
        [guild as i64],
        |r| r.get(0),
    )?;
    c.execute(
        "INSERT INTO roles (id, guild_id, name, permissions, position, color, hoist, mentionable) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![id as i64, guild as i64, r.name, r.permissions, position, r.color, r.hoist, r.mentionable],
    )?;
    Ok(id)
}

pub fn save_role(c: &Connection, r: &RoleRow) -> Result<()> {
    c.execute(
        "UPDATE roles SET name = ?1, permissions = ?2, color = ?3, hoist = ?4, mentionable = ?5, position = ?6 WHERE id = ?7",
        params![r.name, r.permissions, r.color, r.hoist, r.mentionable, r.position, r.id as i64],
    )?;
    Ok(())
}

pub fn delete_role(c: &Connection, guild: u64, role: u64) -> Result<Vec<u64>> {
    c.execute(
        "DELETE FROM roles WHERE id = ?1 AND guild_id = ?2",
        params![role as i64, guild as i64],
    )?;
    let mut touched = Vec::new();
    for m in members(c, guild)? {
        if m.roles.contains(&role) {
            let roles: Vec<u64> = m.roles.into_iter().filter(|r| *r != role).collect();
            set_member_roles(c, guild, m.user_id, &roles)?;
            touched.push(m.user_id);
        }
    }
    Ok(touched)
}

pub fn set_member_roles(c: &Connection, guild: u64, user: u64, roles: &[u64]) -> Result<()> {
    c.execute(
        "UPDATE members SET roles = ?1 WHERE guild_id = ?2 AND user_id = ?3",
        params![serde_json::to_string(roles)?, guild as i64, user as i64],
    )?;
    Ok(())
}

pub fn set_nick(c: &Connection, guild: u64, user: u64, nick: Option<&str>) -> Result<()> {
    c.execute(
        "UPDATE members SET nick = ?1 WHERE guild_id = ?2 AND user_id = ?3",
        params![nick, guild as i64, user as i64],
    )?;
    Ok(())
}

pub fn member(c: &Connection, guild: u64, user: u64) -> Result<Option<MemberRow>> {
    Ok(members(c, guild)?.into_iter().find(|m| m.user_id == user))
}

pub fn ban(c: &Connection, guild: u64, user: u64, reason: Option<&str>) -> Result<()> {
    c.execute(
        "INSERT OR REPLACE INTO bans (guild_id, user_id, reason) VALUES (?1, ?2, ?3)",
        params![guild as i64, user as i64, reason],
    )?;
    Ok(())
}

pub fn unban(c: &Connection, guild: u64, user: u64) -> Result<bool> {
    Ok(c.execute(
        "DELETE FROM bans WHERE guild_id = ?1 AND user_id = ?2",
        params![guild as i64, user as i64],
    )? > 0)
}

pub fn is_banned(c: &Connection, guild: u64, user: u64) -> Result<bool> {
    Ok(c.query_row(
        "SELECT 1 FROM bans WHERE guild_id = ?1 AND user_id = ?2",
        params![guild as i64, user as i64],
        |_| Ok(()),
    )
    .optional()?
    .is_some())
}

pub fn bans(c: &Connection, guild: u64) -> Result<Vec<(u64, Option<String>)>> {
    let mut st = c.prepare("SELECT user_id, reason FROM bans WHERE guild_id = ?1")?;
    let rows = st
        .query_map([guild as i64], |r| {
            Ok((r.get::<_, i64>(0)? as u64, r.get(1)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

// --- Pins and read states ------------------------------------------------------------------------

pub fn pin(c: &Connection, channel: u64, message: u64, now: u64) -> Result<()> {
    c.execute(
        "INSERT OR IGNORE INTO pins (channel_id, message_id, pinned_ms) VALUES (?1, ?2, ?3)",
        params![channel as i64, message as i64, now as i64],
    )?;
    Ok(())
}

pub fn unpin(c: &Connection, channel: u64, message: u64) -> Result<()> {
    c.execute(
        "DELETE FROM pins WHERE channel_id = ?1 AND message_id = ?2",
        params![channel as i64, message as i64],
    )?;
    Ok(())
}

pub fn is_pinned(c: &Connection, message: u64) -> Result<bool> {
    Ok(c.query_row(
        "SELECT 1 FROM pins WHERE message_id = ?1",
        [message as i64],
        |_| Ok(()),
    )
    .optional()?
    .is_some())
}

/// Pinned messages, newest pin first, and the time of the latest pin.
pub fn pins(c: &Connection, channel: u64) -> Result<Vec<(u64, u64)>> {
    let mut st = c.prepare(
        "SELECT message_id, pinned_ms FROM pins WHERE channel_id = ?1 ORDER BY pinned_ms DESC",
    )?;
    let rows = st
        .query_map([channel as i64], |r| {
            Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)? as u64))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

pub fn ack(c: &Connection, user: u64, channel: u64, message: u64) -> Result<()> {
    c.execute(
        "INSERT INTO read_states (user_id, channel_id, last_message_id) VALUES (?1, ?2, ?3)
         ON CONFLICT (user_id, channel_id) DO UPDATE SET last_message_id = MAX(last_message_id, excluded.last_message_id)",
        params![user as i64, channel as i64, message as i64],
    )?;
    Ok(())
}

pub fn read_states(c: &Connection, user: u64) -> Result<Vec<(u64, u64)>> {
    let mut st =
        c.prepare("SELECT channel_id, last_message_id FROM read_states WHERE user_id = ?1")?;
    let rows = st
        .query_map([user as i64], |r| {
            Ok((r.get::<_, i64>(0)? as u64, r.get::<_, i64>(1)? as u64))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}
