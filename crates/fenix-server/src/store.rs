//! Synchronous queries, run through `Db::run` from async handlers.

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::json::{ChannelRow, EVERYONE_PERMISSIONS, MemberRow, RoleRow, UserRow};
use crate::snowflake::Snowflakes;

fn opt_id(v: Option<i64>) -> Option<u64> {
    v.map(|x| x as u64)
}

fn user_row(r: &Row) -> rusqlite::Result<UserRow> {
    Ok(UserRow { id: r.get::<_, i64>(0)? as u64, username: r.get(1)?, global_name: r.get(2)?, avatar: r.get(3)?, email: r.get(4)?, bio: r.get(5)? })
}

const USER_COLS: &str = "id, username, global_name, avatar, email, bio";

pub fn user(c: &Connection, id: u64) -> Result<Option<UserRow>> {
    Ok(c.query_row(&format!("SELECT {USER_COLS} FROM users WHERE id = ?1"), [id as i64], user_row).optional()?)
}

/// Login accepts the email, the local username (`clem`) or the full handle (`clem@aragonite`).
pub fn user_for_login(c: &Connection, login: &str, instance: &str) -> Result<Option<(UserRow, String)>> {
    let login = login.trim();
    let local = login.strip_suffix(&format!("@{instance}")).unwrap_or(login);
    Ok(c.query_row(
        &format!("SELECT {USER_COLS}, password_hash FROM users WHERE email = ?1 OR username = ?2"),
        params![login, local],
        |r| Ok((user_row(r)?, r.get::<_, String>(6)?)),
    )
    .optional()?)
}

pub fn create_user(c: &Connection, ids: &Snowflakes, username: &str, email: Option<&str>, password_hash: &str, global_name: Option<&str>, now: u64) -> Result<u64> {
    let id = ids.next();
    c.execute(
        "INSERT INTO users (id, username, email, password_hash, global_name, created_ms) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![id as i64, username, email, password_hash, global_name, now as i64],
    )?;
    Ok(id)
}

pub fn username_taken(c: &Connection, username: &str) -> Result<bool> {
    Ok(c.query_row("SELECT 1 FROM users WHERE username = ?1", [username], |_| Ok(())).optional()?.is_some())
}

pub fn email_taken(c: &Connection, email: &str) -> Result<bool> {
    Ok(c.query_row("SELECT 1 FROM users WHERE email = ?1", [email], |_| Ok(())).optional()?.is_some())
}

pub fn add_token(c: &Connection, token: &str, user: u64, now: u64) -> Result<()> {
    c.execute("INSERT INTO tokens (token, user_id, created_ms) VALUES (?1, ?2, ?3)", params![token, user as i64, now as i64])?;
    Ok(())
}

pub fn user_for_token(c: &Connection, token: &str) -> Result<Option<u64>> {
    Ok(c.query_row("SELECT user_id FROM tokens WHERE token = ?1", [token], |r| r.get::<_, i64>(0)).optional()?.map(|v| v as u64))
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
    Ok(c.query_row(&format!("SELECT {CHANNEL_COLS} FROM channels WHERE id = ?1"), [id as i64], channel_row).optional()?)
}

pub fn guild_channels(c: &Connection, guild: u64) -> Result<Vec<ChannelRow>> {
    let mut st = c.prepare(&format!("SELECT {CHANNEL_COLS} FROM channels WHERE guild_id = ?1 ORDER BY position, id"))?;
    let rows = st.query_map([guild as i64], channel_row)?.collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

pub struct GuildRow {
    pub id: u64,
    pub name: String,
    pub icon: Option<String>,
    pub owner_id: u64,
}

pub fn guild(c: &Connection, id: u64) -> Result<Option<GuildRow>> {
    Ok(c.query_row("SELECT id, name, icon, owner_id FROM guilds WHERE id = ?1", [id as i64], |r| {
        Ok(GuildRow { id: r.get::<_, i64>(0)? as u64, name: r.get(1)?, icon: r.get(2)?, owner_id: r.get::<_, i64>(3)? as u64 })
    })
    .optional()?)
}

pub fn guilds_of(c: &Connection, user: u64) -> Result<Vec<u64>> {
    let mut st = c.prepare("SELECT guild_id FROM members WHERE user_id = ?1 ORDER BY joined_ms")?;
    let rows = st.query_map([user as i64], |r| r.get::<_, i64>(0).map(|v| v as u64))?.collect::<rusqlite::Result<_>>()?;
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
    let rows = st.query_map([guild as i64], |r| r.get::<_, i64>(0).map(|v| v as u64))?.collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

pub fn is_member(c: &Connection, guild: u64, user: u64) -> Result<bool> {
    Ok(c.query_row("SELECT 1 FROM members WHERE guild_id = ?1 AND user_id = ?2", params![guild as i64, user as i64], |_| Ok(())).optional()?.is_some())
}

pub fn add_member(c: &Connection, guild: u64, user: u64, now: u64) -> Result<()> {
    c.execute("INSERT OR IGNORE INTO members (guild_id, user_id, joined_ms) VALUES (?1, ?2, ?3)", params![guild as i64, user as i64, now as i64])?;
    Ok(())
}

pub struct NewChannel {
    pub name: String,
    pub kind: u8,
    pub parent: Option<u64>,
    pub topic: Option<String>,
}

pub fn insert_channel(c: &Connection, ids: &Snowflakes, guild: u64, ch: &NewChannel) -> Result<u64> {
    let id = ids.next();
    let position: i32 = c.query_row("SELECT COALESCE(MAX(position) + 1, 0) FROM channels WHERE guild_id = ?1 AND type = ?2", params![guild as i64, ch.kind], |r| r.get(0))?;
    c.execute(
        "INSERT INTO channels (id, guild_id, type, name, topic, position, parent_id) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![id as i64, guild as i64, ch.kind, ch.name, ch.topic, position, ch.parent.map(|p| p as i64)],
    )?;
    Ok(id)
}

/// Creates a guild with its `@everyone` role (id = guild id, as the client expects) and the owner
/// as first member.
pub fn create_guild(c: &mut Connection, ids: &Snowflakes, owner: u64, name: &str, now: u64) -> Result<u64> {
    let tx = c.transaction()?;
    let id = ids.next();
    tx.execute("INSERT INTO guilds (id, name, owner_id) VALUES (?1, ?2, ?3)", params![id as i64, name, owner as i64])?;
    tx.execute("INSERT INTO roles (id, guild_id, name, permissions, position) VALUES (?1, ?1, '@everyone', ?2, 0)", params![id as i64, EVERYONE_PERMISSIONS.to_string()])?;
    tx.execute("INSERT INTO members (guild_id, user_id, joined_ms) VALUES (?1, ?2, ?3)", params![id as i64, owner as i64, now as i64])?;
    tx.commit()?;
    Ok(id)
}

pub fn insert_message(c: &Connection, id: u64, channel: u64, author: u64, content: &str, reference: Option<u64>, nonce: Option<&str>) -> Result<()> {
    c.execute(
        "INSERT INTO messages (id, channel_id, author_id, content, reference_id, nonce) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![id as i64, channel as i64, author as i64, content, reference.map(|r| r as i64), nonce],
    )?;
    c.execute("UPDATE channels SET last_message_id = ?1 WHERE id = ?2", params![id as i64, channel as i64])?;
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

pub fn messages(c: &Connection, channel: u64, page: Page, limit: u32) -> Result<Vec<StoredMessage>> {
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
