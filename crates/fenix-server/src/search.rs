//! Message search (`GET /guilds/{id}/messages/search`, `GET /channels/{id}/messages/search`) over
//! the FTS5 index of `messages.content`, restricted to the channels the requester can see.

use axum::extract::{Path, Query, State as Ext};
use axum::routing::get;
use axum::{Json, Router};
use rusqlite::Connection;
use rusqlite::types::Value as Sql;
use serde_json::{Value, json};

use crate::api::Me;
use crate::error::{ApiError, ApiResult};
use crate::messages::{access, id_param};
use crate::store::{self, StoredMessage};
use crate::{Shared, views};

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/guilds/{id}/messages/search", get(in_guild))
        .route("/channels/{id}/messages/search", get(in_channel))
}

/// Discord's page size; `limit` may only lower it.
const PAGE: u32 = 25;
/// Deepest offset accepted (Discord stops at 9975 too).
const MAX_OFFSET: u32 = 9975;
/// Channel types that hold messages.
const TEXT_KINDS: [u8; 4] = [0, 2, 5, 13];
/// Message types a search returns: normal messages and replies, no system messages.
const SEARCHABLE_TYPES: &str = "0, 19";

/// What the client asked for, from the query string (keys may repeat: `author_id=1&author_id=2`).
#[derive(Default, Debug)]
pub struct Filters {
    pub content: Option<String>,
    pub authors: Vec<u64>,
    pub mentions: Vec<u64>,
    pub channels: Vec<u64>,
    /// `(kind, negated)`, e.g. `("image", false)` or `("link", true)` for `-link`.
    pub has: Vec<(String, bool)>,
    pub min_id: Option<u64>,
    pub max_id: Option<u64>,
    pub pinned: Option<bool>,
    pub oldest_first: bool,
    pub offset: u32,
    pub limit: u32,
}

impl Filters {
    pub fn parse(pairs: &[(String, String)]) -> Self {
        let mut f = Filters {
            limit: PAGE,
            ..Default::default()
        };
        let id = |v: &str| v.trim().parse::<u64>().ok();
        for (k, v) in pairs {
            match k.as_str() {
                "content" => {
                    let c = v.trim();
                    if !c.is_empty() {
                        f.content = Some(c.chars().take(1024).collect());
                    }
                }
                "author_id" => f.authors.extend(id(v)),
                "mentions" => f.mentions.extend(id(v)),
                "channel_id" => f.channels.extend(id(v)),
                "has" => {
                    let (neg, kind) = match v.strip_prefix('-') {
                        Some(k) => (true, k),
                        None => (false, v.as_str()),
                    };
                    f.has.push((kind.to_owned(), neg));
                }
                "min_id" => f.min_id = id(v),
                "max_id" => f.max_id = id(v),
                "pinned" => f.pinned = Some(v == "true"),
                "sort_order" => f.oldest_first = v == "asc",
                "offset" => f.offset = v.parse::<u32>().unwrap_or(0).min(MAX_OFFSET),
                "limit" => f.limit = v.parse::<u32>().unwrap_or(PAGE).clamp(1, PAGE),
                _ => {}
            }
        }
        f
    }
}

/// FTS5 query for free text: every word must appear, the last one as a prefix (search as you type).
/// Words are quoted so FTS5 operators in user input stay plain text. `None` when nothing in the
/// text is indexable (punctuation only), then a plain substring match is used instead.
pub fn fts_query(text: &str) -> Option<String> {
    let words: Vec<&str> = text
        .split_whitespace()
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .collect();
    let last = words.len().checked_sub(1)?;
    Some(
        words
            .iter()
            .enumerate()
            .map(|(i, w)| {
                let q = format!("\"{}\"", w.replace('"', "\"\""));
                if i == last { q + "*" } else { q }
            })
            .collect::<Vec<_>>()
            .join(" "),
    )
}

/// Matching messages among `channels`, newest first unless asked otherwise: (total, page of
/// (channel, message)).
pub fn run(
    c: &Connection,
    channels: &[u64],
    f: &Filters,
) -> anyhow::Result<(u64, Vec<(u64, StoredMessage)>)> {
    if channels.is_empty() {
        return Ok((0, Vec::new()));
    }
    let mut cond: Vec<String> = Vec::new();
    let mut args: Vec<Sql> = Vec::new();
    let list = |ids: &[u64], args: &mut Vec<Sql>| -> String {
        let marks: Vec<&str> = ids.iter().map(|_| "?").collect();
        args.extend(ids.iter().map(|i| Sql::Integer(*i as i64)));
        marks.join(", ")
    };
    cond.push(format!("m.channel_id IN ({})", list(channels, &mut args)));
    cond.push(format!("m.type IN ({SEARCHABLE_TYPES})"));
    if let Some(text) = &f.content {
        match fts_query(text) {
            Some(q) => {
                cond.push(
                    "m.id IN (SELECT rowid FROM messages_fts WHERE messages_fts MATCH ?)".into(),
                );
                args.push(Sql::Text(q));
            }
            None => {
                cond.push("instr(lower(m.content), lower(?)) > 0".into());
                args.push(Sql::Text(text.clone()));
            }
        }
    }
    if !f.authors.is_empty() {
        cond.push(format!("m.author_id IN ({})", list(&f.authors, &mut args)));
    }
    for u in &f.mentions {
        cond.push("(instr(m.content, ?) > 0 OR instr(m.content, ?) > 0)".into());
        args.push(Sql::Text(format!("<@{u}>")));
        args.push(Sql::Text(format!("<@!{u}>")));
    }
    for (kind, neg) in &f.has {
        let link = "(instr(m.content, 'http://') > 0 OR instr(m.content, 'https://') > 0)";
        let file = |mime: &str| {
            format!(
                "EXISTS (SELECT 1 FROM attachments a WHERE a.message_id = m.id AND a.content_type LIKE '{mime}')"
            )
        };
        let sql = match kind.as_str() {
            "link" | "embed" => link.to_owned(),
            "file" => file("%"),
            "image" => file("image/%"),
            "video" => file("video/%"),
            "sound" => file("audio/%"),
            // Stickers, polls and forwarded messages do not exist on an instance.
            _ => "0".to_owned(),
        };
        cond.push(if *neg { format!("NOT {sql}") } else { sql });
    }
    if let Some(min) = f.min_id {
        cond.push("m.id > ?".into());
        args.push(Sql::Integer(min as i64));
    }
    if let Some(max) = f.max_id {
        cond.push("m.id < ?".into());
        args.push(Sql::Integer(max as i64));
    }
    if let Some(p) = f.pinned {
        let exists = "EXISTS (SELECT 1 FROM pins p WHERE p.message_id = m.id)";
        cond.push(if p {
            exists.to_owned()
        } else {
            format!("NOT {exists}")
        });
    }
    let filter = cond.join(" AND ");
    let total: i64 = c.query_row(
        &format!("SELECT COUNT(*) FROM messages m WHERE {filter}"),
        rusqlite::params_from_iter(args.iter()),
        |r| r.get(0),
    )?;
    let order = if f.oldest_first { "ASC" } else { "DESC" };
    args.push(Sql::Integer(i64::from(f.limit)));
    args.push(Sql::Integer(i64::from(f.offset)));
    let mut st = c.prepare(&format!(
        "SELECT m.channel_id, m.id, m.author_id, m.content, m.type, m.edited_ms, m.reference_id, m.nonce
         FROM messages m WHERE {filter} ORDER BY m.id {order} LIMIT ? OFFSET ?"
    ))?;
    let rows = st
        .query_map(rusqlite::params_from_iter(args.iter()), |r| {
            let opt = |v: Option<i64>| v.map(|v| v as u64);
            Ok((
                r.get::<_, i64>(0)? as u64,
                StoredMessage {
                    id: r.get::<_, i64>(1)? as u64,
                    author_id: r.get::<_, i64>(2)? as u64,
                    content: r.get(3)?,
                    kind: r.get(4)?,
                    edited_ms: opt(r.get(5)?),
                    reference_id: opt(r.get(6)?),
                    nonce: r.get(7)?,
                },
            ))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok((total as u64, rows))
}

/// Runs the search and builds the v9 reply: each hit alone in its group, flagged `hit`.
async fn reply(
    s: &Shared,
    user: u64,
    guild: Option<u64>,
    channels: Vec<u64>,
    f: Filters,
) -> ApiResult<Json<Value>> {
    let instance = s.ctx();
    let v =
        s.db.run(move |c| {
            let (total, hits) = run(c, &channels, &f)?;
            let mut users = views::Users::new(c, &instance);
            let mut groups = Vec::with_capacity(hits.len());
            for (ch, m) in &hits {
                let mut v = views::message(c, &mut users, m, *ch, guild, user)?;
                v["hit"] = json!(true);
                groups.push(json!([v]));
            }
            Ok(json!({
                "total_results": total,
                "messages": groups,
                "threads": [],
                "members": [],
                "analytics_id": format!("{:x}", crate::snowflake::now_ms()),
                "doing_deep_historical_index": false,
            }))
        })
        .await?;
    Ok(Json(v))
}

async fn in_guild(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(id): Path<String>,
    Query(q): Query<Vec<(String, String)>>,
) -> ApiResult<Json<Value>> {
    let guild = id_param(&id, 10004, "Guild")?;
    let f = Filters::parse(&q);
    let channels =
        s.db.run(move |c| {
            if store::guild(c, guild)?.is_none() {
                return Ok(Err(ApiError::not_found(10004, "Guild")));
            }
            if !store::is_member(c, guild, user)? {
                return Ok(Err(ApiError::forbidden()));
            }
            // No per-channel overwrites yet: a member sees every channel of the guild if their
            // roles let them view channels at all.
            if store::permissions(c, guild, user)? & store::perm::VIEW_CHANNEL == 0 {
                return Ok(Ok(Vec::new()));
            }
            Ok(Ok(store::guild_channels(c, guild)?
                .into_iter()
                .filter(|ch| TEXT_KINDS.contains(&ch.kind))
                .map(|ch| ch.id)
                .collect::<Vec<_>>()))
        })
        .await??;
    let channels = if f.channels.is_empty() {
        channels
    } else {
        channels
            .into_iter()
            .filter(|ch| f.channels.contains(ch))
            .collect()
    };
    reply(&s, user, Some(guild), channels, f).await
}

async fn in_channel(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(id): Path<String>,
    Query(q): Query<Vec<(String, String)>>,
) -> ApiResult<Json<Value>> {
    let channel = id_param(&id, 10003, "Channel")?;
    let a = access(&s, user, channel).await?;
    let f = Filters::parse(&q);
    reply(&s, user, a.guild, vec![channel], f).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_text_becomes_a_safe_prefix_query() {
        assert_eq!(fts_query("bonjour"), Some("\"bonjour\"*".into()));
        assert_eq!(fts_query("  le CAFÉ  "), Some("\"le\" \"CAFÉ\"*".into()));
        assert_eq!(
            fts_query("a OR \"b NEAR"),
            Some("\"a\" \"OR\" \"\"\"b\" \"NEAR\"*".into())
        );
        assert_eq!(fts_query("?! ..."), None);
    }

    #[test]
    fn filters_keep_repeated_keys() {
        let q: Vec<(String, String)> = [
            ("content", " salut "),
            ("author_id", "1"),
            ("author_id", "2"),
            ("has", "-link"),
            ("has", "image"),
            ("limit", "500"),
            ("offset", "50"),
            ("sort_order", "asc"),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let f = Filters::parse(&q);
        assert_eq!(f.content.as_deref(), Some("salut"));
        assert_eq!(f.authors, vec![1, 2]);
        assert_eq!(
            f.has,
            vec![("link".to_string(), true), ("image".to_string(), false)]
        );
        assert_eq!((f.limit, f.offset, f.oldest_first), (PAGE, 50, true));
    }
}
