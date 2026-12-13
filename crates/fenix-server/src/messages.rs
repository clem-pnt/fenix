//! Messages: history, send, edit, delete, typing, reactions. Works the same in guild channels and
//! in DMs; only who may see the channel differs.

use std::collections::HashMap;

use axum::extract::{Path, Query, State as Ext};
use axum::http::StatusCode;
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::Me;
use crate::error::{ApiError, ApiResult};
use crate::snowflake::now_ms;
use crate::store::{self, Emoji, Page};
use crate::{Shared, views};

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/channels/{id}/messages", get(list).post(send))
        .route(
            "/channels/{c}/messages/{m}",
            get(one).patch(edit).delete(remove),
        )
        .route("/channels/{id}/typing", post(typing))
        .route("/channels/{c}/messages/{m}/ack", post(ack))
        .route("/channels/{c}/messages/{m}/reactions/{e}", get(reactors))
        .route(
            "/channels/{c}/messages/{m}/reactions/{e}/@me",
            put(react).delete(unreact_legacy),
        )
        .route(
            "/channels/{c}/messages/{m}/reactions/{e}/{kind}/{who}",
            delete(unreact),
        )
        .route("/users/@me/mentions", get(mentions))
}

/// Recent mentions of the user (Notifications tab of the mobile client).
async fn mentions(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult<Json<Value>> {
    let limit = q.get("limit").and_then(|l| l.parse().ok()).unwrap_or(25);
    let before = q.get("before").and_then(|b| b.parse().ok());
    let everyone = q.get("everyone").is_none_or(|v| v == "true");
    let instance = s.ctx();
    let out =
        s.db.run(move |c| {
            let mut users = views::Users::new(c, &instance);
            store::mentions(c, user, everyone, before, limit)?
                .iter()
                .map(|(g, ch, m)| views::message(c, &mut users, m, *ch, Some(*g), user))
                .collect::<anyhow::Result<Vec<_>>>()
        })
        .await?;
    Ok(Json(Value::Array(out)))
}

/// Who can see a channel, as resolved for one request.
pub struct Access {
    pub guild: Option<u64>,
    /// Users who receive the channel's events.
    pub audience: Vec<u64>,
    /// May delete other people's messages (MANAGE_MESSAGES).
    pub moderator: bool,
    pub kind: u8,
    pub was_empty: bool,
}

/// Checks that `user` can see `channel`.
pub async fn access(s: &Shared, user: u64, channel: u64) -> ApiResult<Access> {
    s.db.run(move |c| {
        let Some(ch) = store::channel(c, channel)? else {
            return Ok(Err(ApiError::not_found(10003, "Channel")));
        };
        let was_empty = ch.last_message_id.is_none();
        match ch.guild_id {
            Some(g) => {
                if !store::is_member(c, g, user)? {
                    return Ok(Err(ApiError::forbidden()));
                }
                let moderator = store::permissions(c, g, user)? & store::perm::MANAGE_MESSAGES != 0;
                Ok(Ok(Access {
                    guild: Some(g),
                    audience: store::member_ids(c, g)?,
                    moderator,
                    kind: ch.kind,
                    was_empty,
                }))
            }
            None => {
                let rec = store::recipients(c, channel)?;
                if !rec.contains(&user) {
                    return Ok(Err(ApiError::forbidden()));
                }
                Ok(Ok(Access {
                    guild: None,
                    audience: rec,
                    moderator: false,
                    kind: ch.kind,
                    was_empty,
                }))
            }
        }
    })
    .await?
}

pub fn id_param(raw: &str, code: u32, what: &str) -> ApiResult<u64> {
    raw.parse().map_err(|_| ApiError::not_found(code, what))
}

async fn list(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(id): Path<String>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult<Json<Value>> {
    let channel = id_param(&id, 10003, "Channel")?;
    let a = access(&s, user, channel).await?;
    let limit = q.get("limit").and_then(|l| l.parse().ok()).unwrap_or(50);
    let num = |k: &str| q.get(k).and_then(|v| v.parse::<u64>().ok());
    let page = if let Some(b) = num("before") {
        Page::Before(b)
    } else if let Some(x) = num("after") {
        Page::After(x)
    } else if let Some(m) = num("around") {
        Page::Around(m)
    } else {
        Page::Latest
    };
    let instance = s.ctx();
    let out =
        s.db.run(move |c| {
            let mut users = views::Users::new(c, &instance);
            store::messages(c, channel, page, limit)?
                .iter()
                .map(|m| views::message(c, &mut users, m, channel, a.guild, user))
                .collect::<anyhow::Result<Vec<_>>>()
        })
        .await?;
    Ok(Json(Value::Array(out)))
}

async fn one(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path((c, m)): Path<(String, String)>,
) -> ApiResult<Json<Value>> {
    let channel = id_param(&c, 10003, "Channel")?;
    let mid = id_param(&m, 10008, "Message")?;
    let a = access(&s, user, channel).await?;
    let instance = s.ctx();
    let v =
        s.db.run(move |c| {
            let Some(m) = store::message(c, channel, mid)? else {
                return Ok(Err(ApiError::not_found(10008, "Message")));
            };
            Ok(Ok(views::message(
                c,
                &mut views::Users::new(c, &instance),
                &m,
                channel,
                a.guild,
                user,
            )?))
        })
        .await??;
    Ok(Json(v))
}

#[derive(Deserialize)]
struct SendBody {
    #[serde(default)]
    content: String,
    nonce: Option<Value>,
    message_reference: Option<Value>,
    #[serde(default)]
    attachments: Vec<AttachmentRef>,
}

/// An uploaded file referenced by a new message (see `media::slots`).
#[derive(Deserialize)]
struct AttachmentRef {
    filename: String,
    uploaded_filename: String,
    description: Option<String>,
    #[serde(default)]
    is_spoiler: bool,
    duration_secs: Option<f64>,
    waveform: Option<String>,
}

fn check_content(content: &str) -> ApiResult<()> {
    if content.trim().is_empty() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            50006,
            "Cannot send an empty message",
        ));
    }
    if content.chars().count() > 4000 {
        return Err(ApiError::field(
            "content",
            "Must be 4000 or fewer in length.",
        ));
    }
    Ok(())
}

async fn send(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(id): Path<String>,
    Json(b): Json<SendBody>,
) -> ApiResult<Json<Value>> {
    let channel = id_param(&id, 10003, "Channel")?;
    let a = access(&s, user, channel).await?;
    if !matches!(a.kind, 0 | 1 | 2 | 3 | 5) {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            50008,
            "Cannot send messages in a non-text channel",
        ));
    }
    let content = b.content;
    if b.attachments.is_empty() || !content.is_empty() {
        check_content(&content)?;
    }
    if b.attachments.len() > 10 {
        return Err(ApiError::field(
            "attachments",
            "10 fichiers au plus par message.",
        ));
    }
    let mut files = Vec::new();
    for f in &b.attachments {
        let name = if f.is_spoiler && !f.filename.starts_with("SPOILER_") {
            format!("SPOILER_{}", f.filename)
        } else {
            f.filename.clone()
        };
        let mut row = s
            .media
            .claim(user, channel, &f.uploaded_filename, s.ids.next(), &name)?;
        row.description = f.description.clone().filter(|d| !d.trim().is_empty());
        row.duration_secs = f.duration_secs;
        row.waveform = f.waveform.clone();
        files.push(row);
    }
    let nonce = b.nonce.map(|n| {
        n.as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| n.to_string())
    });
    let reference = b
        .message_reference
        .as_ref()
        .and_then(|r| r["message_id"].as_str())
        .and_then(|m| m.parse().ok());
    let id = s.ids.next();
    let instance = s.ctx();
    let dm = a.guild.is_none();
    let audience = a.audience.clone();
    let pushed = crate::push::NewMessage {
        id,
        channel,
        guild: a.guild,
        author: user,
        content: content.clone(),
        attachments: files.len(),
        reference,
        audience: a.audience.clone(),
    };
    let (msg, opened) =
        s.db.run(move |c| {
            if dm && a.kind == 1 {
                let other = audience.iter().copied().find(|u| *u != user);
                if let Some(o) = other
                    && store::relationship(c, o, user)?.is_some_and(|(k, _)| k == store::BLOCKED)
                {
                    return Ok(Err(ApiError::new(
                        StatusCode::FORBIDDEN,
                        50007,
                        "Cannot send messages to this user",
                    )));
                }
            }
            store::insert_message(c, id, channel, user, &content, reference, nonce.as_deref())?;
            for f in &files {
                store::insert_attachment(c, id, f)?;
            }
            let mut users = views::Users::new(c, &instance);
            let stored = store::StoredMessage {
                id,
                author_id: user,
                content,
                kind: if reference.is_some() { 19 } else { 0 },
                edited_ms: None,
                reference_id: reference,
                nonce,
            };
            let msg = views::message(c, &mut users, &stored, channel, a.guild, user)?;
            // The first message of a DM makes it appear for the other people.
            let mut opened = Vec::new();
            if dm && a.was_empty {
                for u in audience.iter().copied().filter(|u| *u != user) {
                    opened.push((u, views::private_channel(c, &mut users, channel, u)?));
                }
            }
            Ok(Ok((msg, opened)))
        })
        .await??;
    for (u, ch) in &opened {
        s.hub.send_to(&[*u], "CHANNEL_CREATE", ch);
    }
    s.hub.send_to(&a.audience, "MESSAGE_CREATE", &msg);
    crate::push::message_created(&s, pushed);
    Ok(Json(msg))
}

#[derive(Deserialize)]
struct EditBody {
    content: Option<String>,
}

async fn edit(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path((c, m)): Path<(String, String)>,
    Json(b): Json<EditBody>,
) -> ApiResult<Json<Value>> {
    let channel = id_param(&c, 10003, "Channel")?;
    let mid = id_param(&m, 10008, "Message")?;
    let a = access(&s, user, channel).await?;
    if let Some(c) = &b.content {
        check_content(c)?;
    }
    let instance = s.ctx();
    let guild = a.guild;
    let msg =
        s.db.run(move |c| {
            let Some(m) = store::message(c, channel, mid)? else {
                return Ok(Err(ApiError::not_found(10008, "Message")));
            };
            if m.author_id != user {
                return Ok(Err(ApiError::new(
                    StatusCode::FORBIDDEN,
                    50005,
                    "Cannot edit a message authored by another user",
                )));
            }
            if let Some(content) = &b.content
                && *content != m.content
            {
                store::edit_message(c, mid, content, now_ms())?;
            }
            let m = store::message(c, channel, mid)?.expect("still there");
            Ok(Ok(views::message(
                c,
                &mut views::Users::new(c, &instance),
                &m,
                channel,
                guild,
                user,
            )?))
        })
        .await??;
    s.hub.send_to(&a.audience, "MESSAGE_UPDATE", &msg);
    Ok(Json(msg))
}

async fn remove(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path((c, m)): Path<(String, String)>,
) -> ApiResult<StatusCode> {
    let channel = id_param(&c, 10003, "Channel")?;
    let mid = id_param(&m, 10008, "Message")?;
    let a = access(&s, user, channel).await?;
    let moderator = a.moderator;
    s.db.run(move |c| {
        let Some(m) = store::message(c, channel, mid)? else {
            return Ok(Err(ApiError::not_found(10008, "Message")));
        };
        if m.author_id != user && !moderator {
            return Ok(Err(ApiError::new(
                StatusCode::FORBIDDEN,
                50013,
                "Missing Permissions",
            )));
        }
        let files = store::attachments(c, mid)?;
        store::delete_message(c, mid)?;
        Ok(Ok(files))
    })
    .await??
    .iter()
    .for_each(|f| s.media.remove_attachment(f.id));
    let mut ev = json!({ "id": mid.to_string(), "channel_id": channel.to_string() });
    if let Some(g) = a.guild {
        ev["guild_id"] = json!(g.to_string());
    }
    s.hub.send_to(&a.audience, "MESSAGE_DELETE", &ev);
    Ok(StatusCode::NO_CONTENT)
}

async fn typing(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let channel = id_param(&id, 10003, "Channel")?;
    let a = access(&s, user, channel).await?;
    let others: Vec<u64> = a.audience.iter().copied().filter(|u| *u != user).collect();
    let mut ev = json!({ "channel_id": channel.to_string(), "user_id": user.to_string(), "timestamp": now_ms() / 1000 });
    if let Some(g) = a.guild {
        ev["guild_id"] = json!(g.to_string());
    }
    s.hub.send_to(&others, "TYPING_START", &ev);
    Ok(StatusCode::NO_CONTENT)
}

/// Remembers what `user` has read, for unread markers after a restart and on their other devices.
async fn ack(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path((c, m)): Path<(String, String)>,
) -> ApiResult<Json<Value>> {
    let channel = id_param(&c, 10003, "Channel")?;
    let mid = id_param(&m, 10008, "Message")?;
    access(&s, user, channel).await?;
    s.db.run(move |c| store::ack(c, user, channel, mid)).await?;
    s.hub.send_to(
        &[user],
        "MESSAGE_ACK",
        &json!({ "channel_id": channel.to_string(), "message_id": mid.to_string(), "version": 0 }),
    );
    Ok(Json(json!({ "token": null })))
}

fn emoji(raw: &str) -> ApiResult<Emoji> {
    Emoji::parse(raw).ok_or_else(|| ApiError::new(StatusCode::BAD_REQUEST, 10014, "Unknown Emoji"))
}

/// Fills a custom emoji's name and `animated` from the instance's emojis; `None` if unknown.
fn resolve(c: &rusqlite::Connection, mut e: Emoji) -> anyhow::Result<Option<Emoji>> {
    let Some(id) = e.id else { return Ok(Some(e)) };
    Ok(store::emoji(c, id)?.map(|row| {
        e.name = Some(row.name);
        e.animated = row.animated;
        e
    }))
}

fn reaction_event(user: u64, channel: u64, message: u64, guild: Option<u64>, e: &Emoji) -> Value {
    let mut ev = json!({
        "user_id": user.to_string(),
        "channel_id": channel.to_string(),
        "message_id": message.to_string(),
        "emoji": e.json(),
        "burst": false,
        "type": 0,
    });
    if let Some(g) = guild {
        ev["guild_id"] = json!(g.to_string());
    }
    ev
}

async fn react(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path((c, m, e)): Path<(String, String, String)>,
) -> ApiResult<StatusCode> {
    let channel = id_param(&c, 10003, "Channel")?;
    let mid = id_param(&m, 10008, "Message")?;
    let e = emoji(&e)?;
    let a = access(&s, user, channel).await?;
    let (added, e) =
        s.db.run(move |c| {
            if store::message(c, channel, mid)?.is_none() {
                return Ok(Err(ApiError::not_found(10008, "Message")));
            }
            // A custom emoji must exist on the instance; its stored name wins over the route's.
            let Some(e) = resolve(c, e)? else {
                return Ok(Err(ApiError::new(StatusCode::BAD_REQUEST, 10014, "Unknown Emoji")));
            };
            Ok(Ok((store::add_reaction(c, mid, user, &e, now_ms())?, e)))
        })
        .await??;
    if added {
        s.hub.send_to(
            &a.audience,
            "MESSAGE_REACTION_ADD",
            &reaction_event(user, channel, mid, a.guild, &e),
        );
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn unreact_legacy(
    st: Ext<Shared>,
    me: Me,
    Path((c, m, e)): Path<(String, String, String)>,
) -> ApiResult<StatusCode> {
    unreact(st, me, Path((c, m, e, "0".into(), "@me".into()))).await
}

async fn unreact(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path((c, m, e, _kind, who)): Path<(String, String, String, String, String)>,
) -> ApiResult<StatusCode> {
    let channel = id_param(&c, 10003, "Channel")?;
    let mid = id_param(&m, 10008, "Message")?;
    let e = emoji(&e)?;
    let a = access(&s, user, channel).await?;
    let target = if who == "@me" {
        user
    } else {
        id_param(&who, 10013, "User")?
    };
    if target != user && !a.moderator {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            50013,
            "Missing Permissions",
        ));
    }
    let (removed, e) =
        s.db.run(move |c| {
            let removed = store::remove_reaction(c, mid, target, &e)?;
            // A deleted emoji keeps the name the client sent.
            let e = resolve(c, e.clone())?.unwrap_or(e);
            Ok((removed, e))
        })
        .await?;
    if removed {
        s.hub.send_to(
            &a.audience,
            "MESSAGE_REACTION_REMOVE",
            &reaction_event(target, channel, mid, a.guild, &e),
        );
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn reactors(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path((c, m, e)): Path<(String, String, String)>,
    Query(q): Query<HashMap<String, String>>,
) -> ApiResult<Json<Value>> {
    let channel = id_param(&c, 10003, "Channel")?;
    let mid = id_param(&m, 10008, "Message")?;
    let e = emoji(&e)?;
    access(&s, user, channel).await?;
    let limit = q.get("limit").and_then(|l| l.parse().ok()).unwrap_or(25);
    let instance = s.ctx();
    let out =
        s.db.run(move |c| {
            let mut users = views::Users::new(c, &instance);
            store::reaction_users(c, mid, &e, limit)?
                .into_iter()
                .map(|u| users.get(u))
                .collect::<anyhow::Result<Vec<_>>>()
        })
        .await?;
    Ok(Json(Value::Array(out)))
}
