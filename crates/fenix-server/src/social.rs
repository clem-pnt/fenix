//! Friends (relationships) and private channels (DMs, group DMs).

use axum::extract::{Path, State as Ext};
use axum::http::StatusCode;
use axum::routing::{get, put};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::Me;
use crate::error::{ApiError, ApiResult};
use crate::messages::id_param;
use crate::snowflake::now_ms;
use crate::store::{self, BLOCKED, FRIEND, INCOMING, OUTGOING};
use crate::{Shared, views};

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/users/@me/relationships", get(list).post(add_by_name))
        .route("/users/@me/relationships/{id}", put(put_one).delete(remove))
        .route(
            "/users/@me/channels",
            get(private_channels).post(open_private),
        )
        .route("/users/{id}", get(user_profile))
        .route("/users/{id}/relationships", get(mutual_friends))
}

/// Friends `id` and the requester have in common.
async fn mutual_friends(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let other = id_param(&id, 10013, "User")?;
    let instance = s.ctx();
    let v =
        s.db.run(move |c| {
            let friends = |u: u64| -> anyhow::Result<Vec<u64>> {
                Ok(store::relationships(c, u)?
                    .into_iter()
                    .filter(|(_, k, _)| *k == FRIEND)
                    .map(|(f, _, _)| f)
                    .collect())
            };
            let mine = friends(user)?;
            let mut users = views::Users::new(c, &instance);
            friends(other)?
                .into_iter()
                .filter(|f| mine.contains(f))
                .map(|f| users.get(f))
                .collect::<anyhow::Result<Vec<_>>>()
        })
        .await?;
    Ok(Json(Value::Array(v)))
}

async fn list(Ext(s): Ext<Shared>, Me(user): Me) -> ApiResult<Json<Value>> {
    let instance = s.ctx();
    let v =
        s.db.run(move |c| {
            let mut users = views::Users::new(c, &instance);
            store::relationships(c, user)?
                .into_iter()
                .map(|(u, k, since)| views::relationship(&mut users, u, k, since))
                .collect::<anyhow::Result<Vec<_>>>()
        })
        .await?;
    Ok(Json(Value::Array(v)))
}

/// Relationship changes to announce once the transaction is done: (to whom, event, payload).
type Events = Vec<(u64, &'static str, Value)>;

fn rel_event(
    c: &rusqlite::Connection,
    instance: &crate::Ctx,
    to: u64,
    other: u64,
) -> anyhow::Result<(u64, &'static str, Value)> {
    Ok(match store::relationship(c, to, other)? {
        Some((k, since)) => (
            to,
            "RELATIONSHIP_ADD",
            views::relationship(&mut views::Users::new(c, instance), other, k, since)?,
        ),
        None => (
            to,
            "RELATIONSHIP_REMOVE",
            json!({ "id": other.to_string(), "type": 0 }),
        ),
    })
}

/// `user` asks `other` to be friends, or accepts their pending request.
fn befriend(
    c: &rusqlite::Connection,
    instance: &crate::Ctx,
    user: u64,
    other: u64,
) -> anyhow::Result<Result<Events, ApiError>> {
    if other == user {
        return Ok(Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            80003,
            "Cannot send friend request to self",
        )));
    }
    let mine = store::relationship(c, user, other)?.map(|(k, _)| k);
    let theirs = store::relationship(c, other, user)?.map(|(k, _)| k);
    if mine == Some(FRIEND) {
        return Ok(Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            80007,
            "You are already friends with that user.",
        )));
    }
    if theirs == Some(BLOCKED) {
        return Ok(Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            80000,
            "Incoming friend requests disabled.",
        )));
    }
    let now = now_ms();
    if mine == Some(INCOMING) {
        store::set_relationship(c, user, other, FRIEND, now)?;
        store::set_relationship(c, other, user, FRIEND, now)?;
    } else {
        store::set_relationship(c, user, other, OUTGOING, now)?;
        store::set_relationship(c, other, user, INCOMING, now)?;
    }
    Ok(Ok(vec![
        rel_event(c, instance, user, other)?,
        rel_event(c, instance, other, user)?,
    ]))
}

fn emit(s: &Shared, events: Events) {
    for (to, t, v) in events {
        s.hub.send_to(&[to], t, &v);
    }
}

#[derive(Deserialize)]
struct AddBody {
    username: String,
}

async fn add_by_name(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Json(b): Json<AddBody>,
) -> ApiResult<StatusCode> {
    let instance = s.ctx();
    let name = b.username.trim().trim_start_matches('@').to_lowercase();
    let local = name
        .strip_suffix(&format!("@{instance}"))
        .unwrap_or(&name)
        .to_owned();
    if local.contains('@') {
        // Another instance: that needs federation.
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            80004,
            "Cet utilisateur est sur une autre instance, ce n'est pas encore possible.",
        ));
    }
    let events =
        s.db.run(move |c| {
            let Some(other) = store::user_by_name(c, &local)? else {
                return Ok(Err(ApiError::new(
                    StatusCode::BAD_REQUEST,
                    80004,
                    "No users with DiscordTag exist",
                )));
            };
            befriend(c, &instance, user, other)
        })
        .await??;
    emit(&s, events);
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, Default)]
struct PutBody {
    #[serde(rename = "type")]
    kind: Option<u8>,
}

async fn put_one(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(id): Path<String>,
    body: Option<Json<PutBody>>,
) -> ApiResult<StatusCode> {
    let other = id_param(&id, 10013, "User")?;
    let kind = body.and_then(|Json(b)| b.kind);
    let instance = s.ctx();
    let events =
        s.db.run(move |c| {
            if store::user(c, other)?.is_none() {
                return Ok(Err(ApiError::not_found(10013, "User")));
            }
            if kind == Some(BLOCKED) {
                if other == user {
                    return Ok(Err(ApiError::new(
                        StatusCode::BAD_REQUEST,
                        50035,
                        "Invalid Form Body",
                    )));
                }
                store::set_relationship(c, user, other, BLOCKED, now_ms())?;
                // Blocking drops whatever the other side had with us, blocks excepted.
                let theirs = store::relationship(c, other, user)?.map(|(k, _)| k);
                if theirs.is_some_and(|k| k != BLOCKED) {
                    store::delete_relationship(c, other, user)?;
                }
                return Ok(Ok(vec![
                    rel_event(c, &instance, user, other)?,
                    rel_event(c, &instance, other, user)?,
                ]));
            }
            befriend(c, &instance, user, other)
        })
        .await??;
    emit(&s, events);
    Ok(StatusCode::NO_CONTENT)
}

async fn remove(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let other = id_param(&id, 10013, "User")?;
    let instance = s.ctx();
    let events =
        s.db.run(move |c| {
            let mine = store::delete_relationship(c, user, other)?;
            let mut events = vec![rel_event(c, &instance, user, other)?];
            // Unfriending or cancelling a request is mutual; unblocking is not.
            if mine != Some(BLOCKED)
                && store::relationship(c, other, user)?.is_some_and(|(k, _)| k != BLOCKED)
            {
                store::delete_relationship(c, other, user)?;
                events.push(rel_event(c, &instance, other, user)?);
            }
            Ok(events)
        })
        .await?;
    emit(&s, events);
    Ok(StatusCode::NO_CONTENT)
}

async fn private_channels(Ext(s): Ext<Shared>, Me(user): Me) -> ApiResult<Json<Value>> {
    let instance = s.ctx();
    let v =
        s.db.run(move |c| {
            let mut users = views::Users::new(c, &instance);
            store::private_channels(c, user)?
                .iter()
                .map(|ch| views::private_channel(c, &mut users, ch.id, user))
                .collect::<anyhow::Result<Vec<_>>>()
        })
        .await?;
    Ok(Json(Value::Array(v)))
}

#[derive(Deserialize)]
struct OpenBody {
    #[serde(default)]
    recipients: Vec<Value>,
    recipient_id: Option<Value>,
}

fn snowflake(v: &Value) -> Option<u64> {
    v.as_str()
        .and_then(|s| s.parse().ok())
        .or_else(|| v.as_u64())
}

/// Opens (or finds) the DM with one person, or creates a group DM with several.
async fn open_private(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Json(b): Json<OpenBody>,
) -> ApiResult<Json<Value>> {
    let mut others: Vec<u64> = b
        .recipients
        .iter()
        .chain(b.recipient_id.iter())
        .filter_map(snowflake)
        .filter(|u| *u != user)
        .collect();
    others.sort_unstable();
    others.dedup();
    if others.is_empty() || others.len() > 9 {
        return Err(ApiError::field("recipients", "Entre 1 et 9 destinataires."));
    }
    let instance = s.ctx();
    let st = s.clone();
    let (ch, created) =
        s.db.run(move |c| {
            for o in &others {
                if store::user(c, *o)?.is_none() {
                    return Ok(Err(ApiError::not_found(10013, "User")));
                }
                let reachable = store::share_guild(c, user, *o)?
                    || store::relationship(c, user, *o)?.is_some_and(|(k, _)| k == FRIEND);
                let blocked = store::relationship(c, *o, user)?.is_some_and(|(k, _)| k == BLOCKED);
                if blocked || !reachable {
                    return Ok(Err(ApiError::new(
                        StatusCode::FORBIDDEN,
                        50007,
                        "Cannot send messages to this user",
                    )));
                }
            }
            let (id, created) = match others.as_slice() {
                [one] => match store::find_dm(c, user, *one)? {
                    Some(id) => (id, false),
                    None => (
                        store::create_private_channel(c, &st.ids, 1, user, &[user, *one])?,
                        true,
                    ),
                },
                many => {
                    let mut all = vec![user];
                    all.extend_from_slice(many);
                    (
                        store::create_private_channel(c, &st.ids, 3, user, &all)?,
                        true,
                    )
                }
            };
            Ok(Ok((
                views::private_channel(c, &mut views::Users::new(c, &instance), id, user)?,
                created,
            )))
        })
        .await??;
    if created {
        s.hub.send_to(&[user], "CHANNEL_CREATE", &ch);
    }
    Ok(Json(ch))
}

async fn user_profile(
    Ext(s): Ext<Shared>,
    Me(_): Me,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let uid = id_param(&id, 10013, "User")?;
    let instance = s.ctx();
    let v =
        s.db.run(move |c| match store::user(c, uid)? {
            Some(u) => Ok(Ok(crate::json::user(&u, &instance))),
            None => Ok(Err(ApiError::not_found(10013, "User"))),
        })
        .await??;
    Ok(Json(v))
}
