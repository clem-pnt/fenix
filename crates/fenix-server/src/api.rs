//! REST endpoints of the first milestone (docs/SERVER_PROTOCOL.md).

use std::collections::HashMap;

use axum::extract::{FromRequestParts, Path, Query, State as Ext};
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::error::{ApiError, ApiResult};
use crate::json::{self, MessageRow};
use crate::snowflake::now_ms;
use crate::store::{self, NewChannel, Page};
use crate::{Shared, auth, views};

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/auth/login", post(login))
        .route("/auth/register", post(register))
        .route("/experiments", get(experiments))
        .route("/users/@me", get(me))
        .route("/users/@me/relationships", get(empty_list))
        .route("/users/@me/settings-proto/{n}", get(settings_proto))
        .route("/users/@me/settings", get(empty_object))
        .route("/users/@me/consent", get(consent))
        .route("/users/@me/email-settings", get(empty_object))
        .route("/channels/{id}/messages", get(list_messages).post(send_message))
        .route("/channels/{id}/typing", post(typing))
        .route("/channels/{c}/messages/{m}/ack", post(ack))
        .route("/guilds", post(create_guild))
        .route("/guilds/{id}/channels", post(create_channel))
        .fallback(not_found)
}

/// The authenticated user, from the raw token in `Authorization`.
pub struct Me(pub u64);

impl FromRequestParts<Shared> for Me {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, s: &Shared) -> Result<Self, ApiError> {
        let token = parts.headers.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or_default();
        let token = token.strip_prefix("Bearer ").unwrap_or(token).trim().to_owned();
        if token.is_empty() {
            return Err(ApiError::unauthorized());
        }
        s.db.run(move |c| store::user_for_token(c, &token)).await?.map(Me).ok_or_else(ApiError::unauthorized)
    }
}

async fn not_found() -> ApiError {
    ApiError::new(StatusCode::NOT_FOUND, 0, "404: Not Found")
}

async fn empty_list() -> Json<Value> {
    Json(json!([]))
}

async fn empty_object() -> Json<Value> {
    Json(json!({}))
}

async fn experiments() -> Json<Value> {
    Json(json!({ "fingerprint": null, "assignments": [], "guild_experiments": [] }))
}

async fn settings_proto() -> Json<Value> {
    Json(json!({ "settings": "" }))
}

async fn consent() -> Json<Value> {
    Json(json!({ "usage_statistics": { "consented": false }, "personalization": { "consented": false } }))
}

#[derive(Deserialize)]
struct LoginBody {
    login: String,
    password: String,
}

async fn issue_token(s: &Shared, user: u64) -> ApiResult<Json<Value>> {
    let token = auth::new_token();
    let t = token.clone();
    s.db.run(move |c| store::add_token(c, &t, user, now_ms())).await?;
    Ok(Json(json!({ "token": token, "user_id": user.to_string(), "user_settings": { "locale": "fr", "theme": "dark" } })))
}

async fn login(Ext(s): Ext<Shared>, Json(b): Json<LoginBody>) -> ApiResult<Json<Value>> {
    let instance = s.id.name.clone();
    let login = b.login.clone();
    let found = s.db.run(move |c| store::user_for_login(c, &login, &instance)).await?;
    let Some((user, hash)) = found else {
        return Err(ApiError::field("login", "Identifiant ou mot de passe invalide."));
    };
    let password = b.password;
    let ok = tokio::task::spawn_blocking(move || auth::verify_password(&password, &hash)).await.unwrap_or(false);
    if !ok {
        return Err(ApiError::field("password", "Identifiant ou mot de passe invalide."));
    }
    issue_token(&s, user.id).await
}

#[derive(Deserialize)]
struct RegisterBody {
    username: String,
    password: String,
    email: Option<String>,
    global_name: Option<String>,
}

async fn register(Ext(s): Ext<Shared>, Json(b): Json<RegisterBody>) -> ApiResult<Json<Value>> {
    if !s.cfg.open_registration {
        return Err(ApiError::new(StatusCode::FORBIDDEN, 40002, "Les inscriptions sont fermées sur cette instance."));
    }
    let username = b.username.trim().to_lowercase();
    if !auth::valid_username(&username) {
        return Err(ApiError::field("username", "2 à 32 caractères : lettres minuscules, chiffres, _ ou ."));
    }
    if b.password.chars().count() < 8 {
        return Err(ApiError::field("password", "Au moins 8 caractères."));
    }
    let email = b.email.map(|e| e.trim().to_lowercase()).filter(|e| !e.is_empty());
    if email.as_deref().is_some_and(|e| !e.contains('@')) {
        return Err(ApiError::field("email", "Adresse e-mail invalide."));
    }
    let password = b.password;
    let hash = tokio::task::spawn_blocking(move || auth::hash_password(&password)).await.map_err(anyhow::Error::from)??;
    let s2 = s.clone();
    let global = b.global_name.map(|g| g.trim().to_owned()).filter(|g| !g.is_empty());
    let created = s
        .db
        .run(move |c| {
            if store::username_taken(c, &username)? {
                return Ok(Err(ApiError::field("username", "Ce nom d'utilisateur est déjà pris.")));
            }
            if let Some(e) = &email
                && store::email_taken(c, e)?
            {
                return Ok(Err(ApiError::field("email", "Cette adresse e-mail est déjà utilisée.")));
            }
            Ok(Ok(store::create_user(c, &s2.ids, &username, email.as_deref(), &hash, global.as_deref(), now_ms())?))
        })
        .await??;
    issue_token(&s, created).await
}

async fn me(Ext(s): Ext<Shared>, Me(user): Me) -> ApiResult<Json<Value>> {
    let instance = s.id.name.clone();
    let row = s.db.run(move |c| store::user(c, user)).await?.ok_or_else(ApiError::unauthorized)?;
    Ok(Json(json::me(&row, &instance)))
}

/// Checks that `user` can see `channel`; returns its guild.
async fn channel_access(s: &Shared, user: u64, channel: u64) -> ApiResult<Option<u64>> {
    let r = s
        .db
        .run(move |c| {
            let Some(ch) = store::channel(c, channel)? else { return Ok(Err(ApiError::not_found(10003, "Channel"))) };
            match ch.guild_id {
                Some(g) if store::is_member(c, g, user)? => Ok(Ok(Some(g))),
                Some(_) => Ok(Err(ApiError::forbidden())),
                None => Ok(Err(ApiError::forbidden())),
            }
        })
        .await??;
    Ok(r)
}

fn id_param(raw: &str, code: u32, what: &str) -> ApiResult<u64> {
    raw.parse().map_err(|_| ApiError::not_found(code, what))
}

async fn list_messages(Ext(s): Ext<Shared>, Me(user): Me, Path(id): Path<String>, Query(q): Query<HashMap<String, String>>) -> ApiResult<Json<Value>> {
    let channel = id_param(&id, 10003, "Channel")?;
    let guild = channel_access(&s, user, channel).await?;
    let limit = q.get("limit").and_then(|l| l.parse().ok()).unwrap_or(50);
    let num = |k: &str| q.get(k).and_then(|v| v.parse::<u64>().ok());
    let page = if let Some(b) = num("before") {
        Page::Before(b)
    } else if let Some(a) = num("after") {
        Page::After(a)
    } else if let Some(m) = num("around") {
        Page::Around(m)
    } else {
        Page::Latest
    };
    let instance = s.id.name.clone();
    let out = s
        .db
        .run(move |c| {
            let mut users = views::Users::new(c, &instance);
            let rows = store::messages(c, channel, page, limit)?;
            rows.iter()
                .map(|m| {
                    Ok(json::message(&MessageRow { id: m.id, channel_id: channel, guild_id: guild, author: users.get(m.author_id)?, content: m.content.clone(), kind: m.kind, edited_ms: m.edited_ms, reference_id: m.reference_id, nonce: m.nonce.clone() }))
                })
                .collect::<anyhow::Result<Vec<_>>>()
        })
        .await?;
    Ok(Json(Value::Array(out)))
}

#[derive(Deserialize)]
struct SendBody {
    #[serde(default)]
    content: String,
    nonce: Option<Value>,
    message_reference: Option<Value>,
}

async fn send_message(Ext(s): Ext<Shared>, Me(user): Me, Path(id): Path<String>, Json(b): Json<SendBody>) -> ApiResult<Json<Value>> {
    let channel = id_param(&id, 10003, "Channel")?;
    let guild = channel_access(&s, user, channel).await?;
    let content = b.content;
    if content.trim().is_empty() {
        return Err(ApiError::new(StatusCode::BAD_REQUEST, 50006, "Cannot send an empty message"));
    }
    if content.chars().count() > 4000 {
        return Err(ApiError::field("content", "Must be 4000 or fewer in length."));
    }
    let nonce = b.nonce.map(|n| n.as_str().map(str::to_owned).unwrap_or_else(|| n.to_string()));
    let reference = b.message_reference.as_ref().and_then(|r| r["message_id"].as_str()).and_then(|m| m.parse().ok());
    let id = s.ids.next();
    let instance = s.id.name.clone();
    let (msg, audience) = s
        .db
        .run(move |c| {
            store::insert_message(c, id, channel, user, &content, reference, nonce.as_deref())?;
            let author = views::Users::new(c, &instance).get(user)?;
            let msg = json::message(&MessageRow { id, channel_id: channel, guild_id: guild, author, content, kind: if reference.is_some() { 19 } else { 0 }, edited_ms: None, reference_id: reference, nonce });
            let audience = match guild {
                Some(g) => store::member_ids(c, g)?,
                None => vec![user],
            };
            Ok((msg, audience))
        })
        .await?;
    s.hub.send_to(&audience, "MESSAGE_CREATE", &msg);
    Ok(Json(msg))
}

async fn typing(Ext(s): Ext<Shared>, Me(user): Me, Path(id): Path<String>) -> ApiResult<StatusCode> {
    let channel = id_param(&id, 10003, "Channel")?;
    let guild = channel_access(&s, user, channel).await?;
    if let Some(g) = guild {
        let others: Vec<u64> = s.db.run(move |c| store::member_ids(c, g)).await?.into_iter().filter(|u| *u != user).collect();
        let ev = json!({ "channel_id": channel.to_string(), "guild_id": g.to_string(), "user_id": user.to_string(), "timestamp": now_ms() / 1000 });
        s.hub.send_to(&others, "TYPING_START", &ev);
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn ack() -> Json<Value> {
    Json(json!({ "token": null }))
}

#[derive(Deserialize)]
struct GuildBody {
    name: String,
    #[serde(default)]
    channels: Vec<GuildChannelSpec>,
}

#[derive(Deserialize)]
struct GuildChannelSpec {
    id: Option<Value>,
    parent_id: Option<Value>,
    name: String,
    #[serde(rename = "type", default)]
    kind: u8,
}

fn key(v: &Option<Value>) -> Option<String> {
    v.as_ref().map(|v| v.as_str().map(str::to_owned).unwrap_or_else(|| v.to_string()))
}

async fn create_guild(Ext(s): Ext<Shared>, Me(user): Me, Json(b): Json<GuildBody>) -> ApiResult<Json<Value>> {
    let name = b.name.trim().to_owned();
    if !(2..=100).contains(&name.chars().count()) {
        return Err(ApiError::field("name", "Must be between 2 and 100 in length."));
    }
    let mut specs = b.channels;
    if specs.is_empty() {
        specs = vec![
            GuildChannelSpec { id: Some(json!("0")), parent_id: None, name: "Salons textuels".into(), kind: 4 },
            GuildChannelSpec { id: Some(json!("1")), parent_id: None, name: "Salons vocaux".into(), kind: 4 },
            GuildChannelSpec { id: None, parent_id: Some(json!("0")), name: "général".into(), kind: 0 },
            GuildChannelSpec { id: None, parent_id: Some(json!("1")), name: "Général".into(), kind: 2 },
        ];
    }
    let instance = s.id.name.clone();
    let s2 = s.clone();
    let guild = s
        .db
        .run(move |c| {
            let gid = store::create_guild(c, &s2.ids, user, &name, now_ms())?;
            // Categories first so children can point at their real ids.
            let mut real: HashMap<String, u64> = HashMap::new();
            for spec in specs.iter().filter(|c| c.kind == 4) {
                let id = store::insert_channel(c, &s2.ids, gid, &NewChannel { name: spec.name.clone(), kind: 4, parent: None, topic: None })?;
                if let Some(k) = key(&spec.id) {
                    real.insert(k, id);
                }
            }
            for spec in specs.iter().filter(|c| c.kind != 4 && matches!(c.kind, 0 | 2 | 5 | 13 | 15)) {
                let parent = key(&spec.parent_id).and_then(|p| real.get(&p).copied());
                store::insert_channel(c, &s2.ids, gid, &NewChannel { name: spec.name.clone(), kind: spec.kind, parent, topic: None })?;
            }
            let mut users = views::Users::new(c, &instance);
            views::guild(c, &mut users, gid, user, true)
        })
        .await?;
    s.hub.send_to(&[user], "GUILD_CREATE", &guild);
    Ok(Json(guild))
}

#[derive(Deserialize)]
struct ChannelBody {
    name: String,
    #[serde(rename = "type", default)]
    kind: u8,
    parent_id: Option<Value>,
    topic: Option<String>,
}

async fn create_channel(Ext(s): Ext<Shared>, Me(user): Me, Path(id): Path<String>, Json(b): Json<ChannelBody>) -> ApiResult<Json<Value>> {
    let gid = id_param(&id, 10004, "Guild")?;
    if !matches!(b.kind, 0 | 2 | 4 | 5 | 13 | 15) {
        return Err(ApiError::field("type", "Unsupported channel type."));
    }
    let name = b.name.trim().to_owned();
    if name.is_empty() || name.chars().count() > 100 {
        return Err(ApiError::field("name", "Must be between 1 and 100 in length."));
    }
    let parent = key(&b.parent_id).and_then(|p| p.parse::<u64>().ok());
    let s2 = s.clone();
    let (ch, audience) = s
        .db
        .run(move |c| {
            let Some(g) = store::guild(c, gid)? else { return Ok(Err(ApiError::not_found(10004, "Guild"))) };
            if g.owner_id != user {
                return Ok(Err(ApiError::new(StatusCode::FORBIDDEN, 50013, "Missing Permissions")));
            }
            let name = if b.kind == 0 { name.to_lowercase().replace(' ', "-") } else { name };
            let id = store::insert_channel(c, &s2.ids, gid, &NewChannel { name, kind: b.kind, parent, topic: b.topic })?;
            let row = store::channel(c, id)?.expect("just inserted");
            Ok(Ok((json::channel(&row, None), store::member_ids(c, gid)?)))
        })
        .await??;
    s.hub.send_to(&audience, "CHANNEL_CREATE", &ch);
    Ok(Json(ch))
}
