//! REST endpoints of the first milestone (docs/SERVER_PROTOCOL.md).

use std::collections::HashMap;

use axum::extract::{FromRequestParts, Path, State as Ext};
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::error::{ApiError, ApiResult};
use crate::json;
use crate::messages::id_param;
use crate::snowflake::now_ms;
use crate::store::{self, NewChannel};
use crate::{Shared, auth, views};

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/auth/login", post(login))
        .route("/auth/register", post(register))
        .route("/auth/logout", post(logout))
        .route("/experiments", get(experiments))
        .route("/users/@me", get(me).patch(crate::media::edit_me))
        .route("/users/@me/settings", get(empty_object))
        .route("/users/@me/consent", get(consent))
        .route("/users/@me/email-settings", get(empty_object))
        .route("/guilds", post(create_guild))
        .route(
            "/guilds/{id}/channels",
            post(create_channel)
                .get(crate::manage::list_channels)
                .patch(crate::manage::reorder_channels),
        )
        .merge(crate::messages::routes())
        .merge(crate::search::routes())
        .merge(crate::settings::routes())
        .merge(crate::invites::routes())
        .merge(crate::social::routes())
        .merge(crate::media::api_routes())
        .merge(crate::manage::routes())
        .merge(crate::emojis::routes())
        .merge(crate::push::routes())
        .merge(crate::stubs::api_routes())
        .fallback(not_found)
}

/// The authenticated user, from the raw token in `Authorization`.
pub struct Me(pub u64);

impl FromRequestParts<Shared> for Me {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, s: &Shared) -> Result<Self, ApiError> {
        let token = bearer(&parts.headers);
        if token.is_empty() {
            return Err(ApiError::unauthorized());
        }
        s.db.run(move |c| store::user_for_token(c, &token))
            .await?
            .map(Me)
            .ok_or_else(ApiError::unauthorized)
    }
}

/// The raw token of a request (`Authorization: <token>` or `Bearer <token>`), empty if none.
pub(crate) fn bearer(headers: &axum::http::HeaderMap) -> String {
    let token = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    token
        .strip_prefix("Bearer ")
        .unwrap_or(token)
        .trim()
        .to_owned()
}

/// Signs this device out: the token stops working everywhere at once.
async fn logout(Ext(s): Ext<Shared>, headers: axum::http::HeaderMap) -> ApiResult<StatusCode> {
    let token = bearer(&headers);
    if token.is_empty() {
        return Err(ApiError::unauthorized());
    }
    let revoked = s.db.run(move |c| store::delete_token(c, &token)).await?;
    if revoked {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::unauthorized())
    }
}

async fn not_found(method: axum::http::Method, uri: axum::http::Uri) -> ApiError {
    tracing::debug!(%method, %uri, "unknown route");
    ApiError::new(StatusCode::NOT_FOUND, 0, "404: Not Found")
}

async fn empty_object() -> Json<Value> {
    Json(json!({}))
}

async fn experiments() -> Json<Value> {
    Json(json!({ "fingerprint": null, "assignments": [], "guild_experiments": [] }))
}

async fn consent() -> Json<Value> {
    Json(
        json!({ "usage_statistics": { "consented": false }, "personalization": { "consented": false } }),
    )
}

#[derive(Deserialize)]
struct LoginBody {
    login: String,
    password: String,
}

async fn issue_token(s: &Shared, user: u64) -> ApiResult<Json<Value>> {
    let token = auth::new_token();
    let t = token.clone();
    s.db.run(move |c| store::add_token(c, &t, user, now_ms()))
        .await?;
    Ok(Json(
        json!({ "token": token, "user_id": user.to_string(), "user_settings": { "locale": "fr", "theme": "dark" } }),
    ))
}

async fn login(Ext(s): Ext<Shared>, Json(b): Json<LoginBody>) -> ApiResult<Json<Value>> {
    let instance = s.ctx();
    let login = b.login.clone();
    let found =
        s.db.run(move |c| store::user_for_login(c, &login, &instance))
            .await?;
    let Some((user, hash)) = found else {
        return Err(ApiError::field(
            "login",
            "Identifiant ou mot de passe invalide.",
        ));
    };
    let password = b.password;
    let ok = tokio::task::spawn_blocking(move || auth::verify_password(&password, &hash))
        .await
        .unwrap_or(false);
    if !ok {
        return Err(ApiError::field(
            "password",
            "Identifiant ou mot de passe invalide.",
        ));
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
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            40002,
            "Les inscriptions sont fermées sur cette instance.",
        ));
    }
    let username = b.username.trim().to_lowercase();
    if !auth::valid_username(&username) {
        return Err(ApiError::field(
            "username",
            "2 à 32 caractères : lettres minuscules, chiffres, _ ou .",
        ));
    }
    if b.password.chars().count() < 8 {
        return Err(ApiError::field("password", "Au moins 8 caractères."));
    }
    let email = b
        .email
        .map(|e| e.trim().to_lowercase())
        .filter(|e| !e.is_empty());
    if email.as_deref().is_some_and(|e| !e.contains('@')) {
        return Err(ApiError::field("email", "Adresse e-mail invalide."));
    }
    let password = b.password;
    let hash = tokio::task::spawn_blocking(move || auth::hash_password(&password))
        .await
        .map_err(anyhow::Error::from)??;
    let s2 = s.clone();
    let global = b
        .global_name
        .map(|g| g.trim().to_owned())
        .filter(|g| !g.is_empty());
    let created =
        s.db.run(move |c| {
            if store::username_taken(c, &username)? {
                return Ok(Err(ApiError::field(
                    "username",
                    "Ce nom d'utilisateur est déjà pris.",
                )));
            }
            if let Some(e) = &email
                && store::email_taken(c, e)?
            {
                return Ok(Err(ApiError::field(
                    "email",
                    "Cette adresse e-mail est déjà utilisée.",
                )));
            }
            Ok(Ok(store::create_user(
                c,
                &s2.ids,
                &username,
                email.as_deref(),
                &hash,
                global.as_deref(),
                now_ms(),
            )?))
        })
        .await??;
    issue_token(&s, created).await
}

async fn me(Ext(s): Ext<Shared>, Me(user): Me) -> ApiResult<Json<Value>> {
    let instance = s.ctx();
    let row =
        s.db.run(move |c| store::user(c, user))
            .await?
            .ok_or_else(ApiError::unauthorized)?;
    Ok(Json(json::me(&row, &instance)))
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
    v.as_ref().map(|v| {
        v.as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| v.to_string())
    })
}

async fn create_guild(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Json(b): Json<GuildBody>,
) -> ApiResult<Json<Value>> {
    let name = b.name.trim().to_owned();
    if !(2..=100).contains(&name.chars().count()) {
        return Err(ApiError::field(
            "name",
            "Must be between 2 and 100 in length.",
        ));
    }
    let mut specs = b.channels;
    if specs.is_empty() {
        specs = vec![
            GuildChannelSpec {
                id: Some(json!("0")),
                parent_id: None,
                name: "Salons textuels".into(),
                kind: 4,
            },
            GuildChannelSpec {
                id: Some(json!("1")),
                parent_id: None,
                name: "Salons vocaux".into(),
                kind: 4,
            },
            GuildChannelSpec {
                id: None,
                parent_id: Some(json!("0")),
                name: "général".into(),
                kind: 0,
            },
            GuildChannelSpec {
                id: None,
                parent_id: Some(json!("1")),
                name: "Général".into(),
                kind: 2,
            },
        ];
    }
    let instance = s.ctx();
    let s2 = s.clone();
    let guild =
        s.db.run(move |c| {
            let gid = store::create_guild(c, &s2.ids, user, &name, now_ms())?;
            // Categories first so children can point at their real ids.
            let mut real: HashMap<String, u64> = HashMap::new();
            for spec in specs.iter().filter(|c| c.kind == 4) {
                let id = store::insert_channel(
                    c,
                    &s2.ids,
                    gid,
                    &NewChannel {
                        name: spec.name.clone(),
                        kind: 4,
                        parent: None,
                        topic: None,
                    },
                )?;
                if let Some(k) = key(&spec.id) {
                    real.insert(k, id);
                }
            }
            for spec in specs
                .iter()
                .filter(|c| c.kind != 4 && matches!(c.kind, 0 | 2 | 5 | 13 | 15))
            {
                let parent = key(&spec.parent_id).and_then(|p| real.get(&p).copied());
                store::insert_channel(
                    c,
                    &s2.ids,
                    gid,
                    &NewChannel {
                        name: spec.name.clone(),
                        kind: spec.kind,
                        parent,
                        topic: None,
                    },
                )?;
            }
            let mut users = views::Users::new(c, &instance);
            views::guild(c, &mut users, gid, user, true, &HashMap::new())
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

async fn create_channel(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(id): Path<String>,
    Json(b): Json<ChannelBody>,
) -> ApiResult<Json<Value>> {
    let gid = id_param(&id, 10004, "Guild")?;
    if !matches!(b.kind, 0 | 2 | 4 | 5 | 13 | 15) {
        return Err(ApiError::field("type", "Unsupported channel type."));
    }
    let name = b.name.trim().to_owned();
    if name.is_empty() || name.chars().count() > 100 {
        return Err(ApiError::field(
            "name",
            "Must be between 1 and 100 in length.",
        ));
    }
    let parent = key(&b.parent_id).and_then(|p| p.parse::<u64>().ok());
    let s2 = s.clone();
    let (ch, audience) =
        s.db.run(move |c| {
            let Some(g) = store::guild(c, gid)? else {
                return Ok(Err(ApiError::not_found(10004, "Guild")));
            };
            if store::permissions(c, g.id, user)? & store::perm::MANAGE_CHANNELS == 0 {
                return Ok(Err(ApiError::new(
                    StatusCode::FORBIDDEN,
                    50013,
                    "Missing Permissions",
                )));
            }
            let name = if b.kind == 0 {
                name.to_lowercase().replace(' ', "-")
            } else {
                name
            };
            let id = store::insert_channel(
                c,
                &s2.ids,
                gid,
                &NewChannel {
                    name,
                    kind: b.kind,
                    parent,
                    topic: b.topic,
                },
            )?;
            let row = store::channel(c, id)?.expect("just inserted");
            Ok(Ok((json::channel(&row, None), store::member_ids(c, gid)?)))
        })
        .await??;
    s.hub.send_to(&audience, "CHANNEL_CREATE", &ch);
    Ok(Json(ch))
}
