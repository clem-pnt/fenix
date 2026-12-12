//! Running a guild: permissions, channel and guild edits, roles, members (nicknames, roles, kicks,
//! bans), pins and read states.

use axum::extract::{Path, State as Ext};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use rusqlite::Connection;
use serde_json::{Value, json};

use crate::api::Me;
use crate::error::{ApiError, ApiResult};
use crate::json::{self as js, RoleRow};
use crate::messages::{access, id_param};
use crate::snowflake::now_ms;
use crate::store::{self, perm};
use crate::{Shared, views};

pub fn routes() -> Router<Shared> {
    Router::new()
        .route(
            "/channels/{id}",
            get(get_channel).patch(edit_channel).delete(delete_channel),
        )
        .route("/guilds/{id}/delete", post(delete_guild))
        .route("/guilds/{id}/roles", get(list_roles).post(create_role))
        .route(
            "/guilds/{g}/roles/{r}",
            axum::routing::patch(edit_role).delete(delete_role),
        )
        .route(
            "/guilds/{g}/members/{u}/roles/{r}",
            put(add_role).delete(remove_role),
        )
        .route(
            "/guilds/{g}/members/{u}",
            get(get_member).patch(edit_member).delete(kick),
        )
        .route("/guilds/{g}/bans", get(list_bans))
        .route("/guilds/{g}/bans/{u}", put(ban).delete(unban))
        .route("/channels/{c}/pins", get(list_pins))
        .route("/channels/{c}/pins/ack", post(no_content))
        .route("/channels/{c}/pins/{m}", put(pin).delete(unpin))
        .route("/read-states/ack-bulk", post(ack_bulk))
        .route("/guilds/{id}/profile", get(guild_profile))
}

fn missing() -> ApiError {
    ApiError::new(StatusCode::FORBIDDEN, 50013, "Missing Permissions")
}

/// Fails unless `user` has `bit` in `guild` (owner and administrators always do).
fn require(
    c: &Connection,
    guild: u64,
    user: u64,
    bit: u64,
) -> anyhow::Result<Result<(), ApiError>> {
    if store::guild(c, guild)?.is_none() {
        return Ok(Err(ApiError::not_found(10004, "Guild")));
    }
    Ok(if store::permissions(c, guild, user)? & bit == bit {
        Ok(())
    } else {
        Err(missing())
    })
}

async fn no_content() -> StatusCode {
    StatusCode::NO_CONTENT
}

fn member_event(
    c: &Connection,
    users: &mut views::Users,
    guild: u64,
    user: u64,
) -> anyhow::Result<Option<Value>> {
    let Some(m) = store::member(c, guild, user)? else {
        return Ok(None);
    };
    let mut v = js::member(&m, Some(users.get(user)?));
    v["guild_id"] = json!(guild.to_string());
    Ok(Some(v))
}

// --- Channels ----------------------------------------------------------------------------------

async fn get_channel(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let channel = id_param(&id, 10003, "Channel")?;
    let a = access(&s, user, channel).await?;
    let ctx = s.ctx();
    let v =
        s.db.run(move |c| {
            if a.guild.is_some() {
                let row = store::channel(c, channel)?
                    .ok_or_else(|| anyhow::anyhow!("channel vanished"))?;
                Ok(js::channel(&row, None))
            } else {
                views::private_channel(c, &mut views::Users::new(c, &ctx), channel, user)
            }
        })
        .await?;
    Ok(Json(v))
}

async fn edit_channel(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> ApiResult<Json<Value>> {
    let channel = id_param(&id, 10003, "Channel")?;
    let a = access(&s, user, channel).await?;
    let Some(guild) = a.guild else {
        return Err(missing());
    };
    let name = b
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .map(str::to_owned);
    if name
        .as_ref()
        .is_some_and(|n| n.is_empty() || n.chars().count() > 100)
    {
        return Err(ApiError::field("name", "Entre 1 et 100 caractères."));
    }
    let topic = b.get("topic").map(|t| {
        t.as_str()
            .map(|t| t.chars().take(1024).collect::<String>())
            .filter(|t| !t.is_empty())
    });
    let parent = b
        .get("parent_id")
        .map(|p| p.as_str().and_then(|p| p.parse::<u64>().ok()));
    let position = b.get("position").and_then(Value::as_i64).map(|p| p as i32);
    let (ch, audience) =
        s.db.run(move |c| {
            if let Err(e) = require(c, guild, user, perm::MANAGE_CHANNELS)? {
                return Ok(Err(e));
            }
            let kind = store::channel(c, channel)?.map(|ch| ch.kind).unwrap_or(0);
            let name = name.map(|n| {
                if kind == 0 {
                    n.to_lowercase().replace(' ', "-")
                } else {
                    n
                }
            });
            store::update_channel(
                c,
                channel,
                name.as_deref(),
                topic.as_ref().map(|t| t.as_deref()),
                parent,
                position,
            )?;
            let row =
                store::channel(c, channel)?.ok_or_else(|| anyhow::anyhow!("channel vanished"))?;
            Ok(Ok((js::channel(&row, None), store::member_ids(c, guild)?)))
        })
        .await??;
    s.hub.send_to(&audience, "CHANNEL_UPDATE", &ch);
    Ok(Json(ch))
}

async fn delete_channel(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let channel = id_param(&id, 10003, "Channel")?;
    let a = access(&s, user, channel).await?;
    let Some(guild) = a.guild else {
        // Closing a DM keeps it; leaving a group DM removes you from it.
        let v = crate::social::leave_private(&s, user, channel, a.kind).await?;
        return Ok(Json(v));
    };
    let (ch, audience) =
        s.db.run(move |c| {
            if let Err(e) = require(c, guild, user, perm::MANAGE_CHANNELS)? {
                return Ok(Err(e));
            }
            let row =
                store::channel(c, channel)?.ok_or_else(|| anyhow::anyhow!("channel vanished"))?;
            let v = js::channel(&row, None);
            let files: Vec<u64> = c
                .prepare("SELECT a.id FROM attachments a WHERE a.channel_id = ?1")?
                .query_map([channel as i64], |r| r.get::<_, i64>(0).map(|v| v as u64))?
                .collect::<rusqlite::Result<_>>()?;
            store::delete_channel(c, channel)?;
            Ok(Ok((v, store::member_ids(c, guild)?, files)))
        })
        .await??
        .pipe(|(v, a, files)| {
            files.iter().for_each(|f| s.media.remove_attachment(*f));
            (v, a)
        });
    s.hub.send_to(&audience, "CHANNEL_DELETE", &ch);
    Ok(Json(ch))
}

trait Pipe: Sized {
    fn pipe<T>(self, f: impl FnOnce(Self) -> T) -> T {
        f(self)
    }
}
impl<T> Pipe for T {}

pub async fn list_channels(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let guild = id_param(&id, 10004, "Guild")?;
    let v =
        s.db.run(move |c| {
            if !store::is_member(c, guild, user)? {
                return Ok(Err(ApiError::forbidden()));
            }
            Ok(Ok(Value::Array(
                store::guild_channels(c, guild)?
                    .iter()
                    .map(|ch| js::channel(ch, None))
                    .collect(),
            )))
        })
        .await??;
    Ok(Json(v))
}

/// Drag and drop in the channel list: `[{id, position, parent_id?}]`.
pub async fn reorder_channels(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(id): Path<String>,
    Json(b): Json<Vec<Value>>,
) -> ApiResult<StatusCode> {
    let guild = id_param(&id, 10004, "Guild")?;
    let (changed, audience) =
        s.db.run(move |c| {
            if let Err(e) = require(c, guild, user, perm::MANAGE_CHANNELS)? {
                return Ok(Err(e));
            }
            let mut changed = Vec::new();
            for item in &b {
                let Some(ch) = item
                    .get("id")
                    .and_then(Value::as_str)
                    .and_then(|i| i.parse::<u64>().ok())
                else {
                    continue;
                };
                if store::channel(c, ch)?.and_then(|r| r.guild_id) != Some(guild) {
                    continue;
                }
                let position = item
                    .get("position")
                    .and_then(Value::as_i64)
                    .map(|p| p as i32);
                let parent = item
                    .get("parent_id")
                    .map(|p| p.as_str().and_then(|p| p.parse::<u64>().ok()));
                store::update_channel(c, ch, None, None, parent, position)?;
                changed.push(js::channel(&store::channel(c, ch)?.expect("exists"), None));
            }
            Ok(Ok((changed, store::member_ids(c, guild)?)))
        })
        .await??;
    for ch in &changed {
        s.hub.send_to(&audience, "CHANNEL_UPDATE", ch);
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn delete_guild(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    let guild = id_param(&id, 10004, "Guild")?;
    let audience =
        s.db.run(move |c| {
            let Some(g) = store::guild(c, guild)? else {
                return Ok(Err(ApiError::not_found(10004, "Guild")));
            };
            if g.owner_id != user {
                return Ok(Err(missing()));
            }
            let audience = store::member_ids(c, guild)?;
            let emojis = store::guild_emojis(c, guild)?;
            store::delete_guild(c, guild)?;
            Ok(Ok((audience, emojis)))
        })
        .await??;
    let (audience, emojis) = audience;
    for e in emojis {
        s.media.remove_emoji(e.id);
    }
    s.hub.send_to(
        &audience,
        "GUILD_DELETE",
        &json!({ "id": guild.to_string() }),
    );
    Ok(StatusCode::NO_CONTENT)
}

// --- Roles -------------------------------------------------------------------------------------

async fn list_roles(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let guild = id_param(&id, 10004, "Guild")?;
    let v =
        s.db.run(move |c| {
            if !store::is_member(c, guild, user)? {
                return Ok(Err(ApiError::forbidden()));
            }
            Ok(Ok(Value::Array(
                store::roles(c, guild)?.iter().map(js::role).collect(),
            )))
        })
        .await??;
    Ok(Json(v))
}

fn apply_role(r: &mut RoleRow, b: &Value, max_perms: u64) {
    if let Some(n) = b.get("name").and_then(Value::as_str) {
        r.name = n.trim().chars().take(100).collect();
    }
    if let Some(col) = b.get("color").and_then(Value::as_u64) {
        r.color = (col & 0xFF_FFFF) as u32;
    }
    if let Some(col) = b.pointer("/colors/primary_color").and_then(Value::as_u64) {
        r.color = (col & 0xFF_FFFF) as u32;
    }
    if let Some(h) = b.get("hoist").and_then(Value::as_bool) {
        r.hoist = h;
    }
    if let Some(m) = b.get("mentionable").and_then(Value::as_bool) {
        r.mentionable = m;
    }
    let p = b.get("permissions").and_then(|p| {
        p.as_str()
            .and_then(|s| s.parse::<u64>().ok())
            .or_else(|| p.as_u64())
    });
    if let Some(p) = p {
        // Nobody hands out permissions they do not have.
        r.permissions = (p & max_perms).to_string();
    }
}

async fn create_role(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(id): Path<String>,
    body: Option<Json<Value>>,
) -> ApiResult<Json<Value>> {
    let guild = id_param(&id, 10004, "Guild")?;
    let b = body.map(|Json(b)| b).unwrap_or_else(|| json!({}));
    let st = s.clone();
    let (role, audience) =
        s.db.run(move |c| {
            if let Err(e) = require(c, guild, user, perm::MANAGE_ROLES)? {
                return Ok(Err(e));
            }
            let mine = store::permissions(c, guild, user)?;
            let mut r = RoleRow {
                id: 0,
                name: "nouveau rôle".into(),
                permissions: "0".into(),
                position: 1,
                color: 0,
                hoist: false,
                mentionable: false,
            };
            apply_role(&mut r, &b, mine);
            let id = store::create_role(c, &st.ids, guild, &r)?;
            let role = store::roles(c, guild)?
                .into_iter()
                .find(|x| x.id == id)
                .expect("just created");
            Ok(Ok((js::role(&role), store::member_ids(c, guild)?)))
        })
        .await??;
    s.hub.send_to(
        &audience,
        "GUILD_ROLE_CREATE",
        &json!({ "guild_id": guild.to_string(), "role": role }),
    );
    Ok(Json(role))
}

async fn edit_role(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path((g, r)): Path<(String, String)>,
    Json(b): Json<Value>,
) -> ApiResult<Json<Value>> {
    let guild = id_param(&g, 10004, "Guild")?;
    let role = id_param(&r, 10011, "Role")?;
    let (v, audience) =
        s.db.run(move |c| {
            if let Err(e) = require(c, guild, user, perm::MANAGE_ROLES)? {
                return Ok(Err(e));
            }
            let mine = store::permissions(c, guild, user)?;
            let Some(mut row) = store::roles(c, guild)?.into_iter().find(|x| x.id == role) else {
                return Ok(Err(ApiError::not_found(10011, "Role")));
            };
            let everyone = row.id == guild;
            apply_role(&mut row, &b, mine);
            if everyone {
                row.name = "@everyone".into();
            }
            store::save_role(c, &row)?;
            Ok(Ok((js::role(&row), store::member_ids(c, guild)?)))
        })
        .await??;
    s.hub.send_to(
        &audience,
        "GUILD_ROLE_UPDATE",
        &json!({ "guild_id": guild.to_string(), "role": v }),
    );
    Ok(Json(v))
}

async fn delete_role(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path((g, r)): Path<(String, String)>,
) -> ApiResult<StatusCode> {
    let guild = id_param(&g, 10004, "Guild")?;
    let role = id_param(&r, 10011, "Role")?;
    if role == guild {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            50028,
            "Invalid Role",
        ));
    }
    let ctx = s.ctx();
    let (members, audience) =
        s.db.run(move |c| {
            if let Err(e) = require(c, guild, user, perm::MANAGE_ROLES)? {
                return Ok(Err(e));
            }
            let touched = store::delete_role(c, guild, role)?;
            let mut users = views::Users::new(c, &ctx);
            let members: Vec<Value> = touched
                .iter()
                .filter_map(|u| member_event(c, &mut users, guild, *u).transpose())
                .collect::<anyhow::Result<_>>()?;
            Ok(Ok((members, store::member_ids(c, guild)?)))
        })
        .await??;
    s.hub.send_to(
        &audience,
        "GUILD_ROLE_DELETE",
        &json!({ "guild_id": guild.to_string(), "role_id": role.to_string() }),
    );
    for m in &members {
        s.hub.send_to(&audience, "GUILD_MEMBER_UPDATE", m);
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn change_roles(
    s: Shared,
    user: u64,
    g: String,
    u: String,
    r: String,
    add: bool,
) -> ApiResult<StatusCode> {
    let guild = id_param(&g, 10004, "Guild")?;
    let target = id_param(&u, 10013, "User")?;
    let role = id_param(&r, 10011, "Role")?;
    let ctx = s.ctx();
    let (m, audience) =
        s.db.run(move |c| {
            if let Err(e) = require(c, guild, user, perm::MANAGE_ROLES)? {
                return Ok(Err(e));
            }
            if role == guild || !store::roles(c, guild)?.iter().any(|x| x.id == role) {
                return Ok(Err(ApiError::not_found(10011, "Role")));
            }
            let Some(m) = store::member(c, guild, target)? else {
                return Ok(Err(ApiError::not_found(10007, "Member")));
            };
            let mut roles = m.roles.clone();
            roles.retain(|x| *x != role);
            if add {
                roles.push(role);
            }
            store::set_member_roles(c, guild, target, &roles)?;
            let ev = member_event(c, &mut views::Users::new(c, &ctx), guild, target)?;
            Ok(Ok((ev, store::member_ids(c, guild)?)))
        })
        .await??;
    if let Some(m) = m {
        s.hub.send_to(&audience, "GUILD_MEMBER_UPDATE", &m);
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn add_role(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path((g, u, r)): Path<(String, String, String)>,
) -> ApiResult<StatusCode> {
    change_roles(s, user, g, u, r, true).await
}

async fn remove_role(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path((g, u, r)): Path<(String, String, String)>,
) -> ApiResult<StatusCode> {
    change_roles(s, user, g, u, r, false).await
}

// --- Members -----------------------------------------------------------------------------------

fn target(raw: &str, me: u64) -> ApiResult<u64> {
    if raw == "@me" {
        Ok(me)
    } else {
        id_param(raw, 10013, "User")
    }
}

async fn get_member(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path((g, u)): Path<(String, String)>,
) -> ApiResult<Json<Value>> {
    let guild = id_param(&g, 10004, "Guild")?;
    let who = target(&u, user)?;
    let ctx = s.ctx();
    let v =
        s.db.run(move |c| {
            if !store::is_member(c, guild, user)? {
                return Ok(Err(ApiError::forbidden()));
            }
            match member_event(c, &mut views::Users::new(c, &ctx), guild, who)? {
                Some(v) => Ok(Ok(v)),
                None => Ok(Err(ApiError::not_found(10007, "Member"))),
            }
        })
        .await??;
    Ok(Json(v))
}

/// `{nick}` for yourself (CHANGE_NICKNAME) or someone else (MANAGE_NICKNAMES), `{roles}` with
/// MANAGE_ROLES.
async fn edit_member(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path((g, u)): Path<(String, String)>,
    Json(b): Json<Value>,
) -> ApiResult<Json<Value>> {
    let guild = id_param(&g, 10004, "Guild")?;
    let who = target(&u, user)?;
    let ctx = s.ctx();
    let (v, audience) =
        s.db.run(move |c| {
            let perms = store::permissions(c, guild, user)?;
            if store::member(c, guild, who)?.is_none() {
                return Ok(Err(ApiError::not_found(10007, "Member")));
            }
            if let Some(n) = b.get("nick") {
                let need = if who == user {
                    perm::CHANGE_NICKNAME
                } else {
                    perm::MANAGE_NICKNAMES
                };
                if perms & need == 0 {
                    return Ok(Err(missing()));
                }
                let nick = n
                    .as_str()
                    .map(str::trim)
                    .filter(|n| !n.is_empty())
                    .map(|n| n.chars().take(32).collect::<String>());
                store::set_nick(c, guild, who, nick.as_deref())?;
            }
            if let Some(list) = b.get("roles").and_then(Value::as_array) {
                if perms & perm::MANAGE_ROLES == 0 {
                    return Ok(Err(missing()));
                }
                let known: Vec<u64> = store::roles(c, guild)?
                    .iter()
                    .map(|r| r.id)
                    .filter(|r| *r != guild)
                    .collect();
                let roles: Vec<u64> = list
                    .iter()
                    .filter_map(|r| r.as_str().and_then(|r| r.parse().ok()))
                    .filter(|r| known.contains(r))
                    .collect();
                store::set_member_roles(c, guild, who, &roles)?;
            }
            let v = member_event(c, &mut views::Users::new(c, &ctx), guild, who)?
                .expect("member exists");
            Ok(Ok((v, store::member_ids(c, guild)?)))
        })
        .await??;
    s.hub.send_to(&audience, "GUILD_MEMBER_UPDATE", &v);
    Ok(Json(v))
}

/// Removes `who` from `guild` and tells everyone. Returns false if they were not a member.
async fn remove_member(s: &Shared, guild: u64, who: u64) -> ApiResult<bool> {
    let ctx = s.ctx();
    let out =
        s.db.run(move |c| {
            if !store::remove_member(c, guild, who)? {
                return Ok(None);
            }
            Ok(Some((
                views::Users::new(c, &ctx).get(who)?,
                store::member_ids(c, guild)?,
            )))
        })
        .await?;
    let Some((u, others)) = out else {
        return Ok(false);
    };
    s.hub
        .send_to(&[who], "GUILD_DELETE", &json!({ "id": guild.to_string() }));
    s.hub.send_to(
        &others,
        "GUILD_MEMBER_REMOVE",
        &json!({ "guild_id": guild.to_string(), "user": u }),
    );
    Ok(true)
}

/// Can `user` act on `who` at all: not on the owner, not on themselves.
fn outranks(c: &Connection, guild: u64, user: u64, who: u64) -> anyhow::Result<bool> {
    Ok(who != user && store::guild(c, guild)?.is_some_and(|g| g.owner_id != who))
}

async fn kick(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path((g, u)): Path<(String, String)>,
) -> ApiResult<StatusCode> {
    let guild = id_param(&g, 10004, "Guild")?;
    let who = target(&u, user)?;
    s.db.run(move |c| {
        if let Err(e) = require(c, guild, user, perm::KICK)? {
            return Ok(Err(e));
        }
        Ok(if outranks(c, guild, user, who)? {
            Ok(())
        } else {
            Err(missing())
        })
    })
    .await??;
    if !remove_member(&s, guild, who).await? {
        return Err(ApiError::not_found(10007, "Member"));
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn ban(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path((g, u)): Path<(String, String)>,
    body: Option<Json<Value>>,
) -> ApiResult<StatusCode> {
    let guild = id_param(&g, 10004, "Guild")?;
    let who = target(&u, user)?;
    let reason =
        body.and_then(|Json(b)| b.get("reason").and_then(Value::as_str).map(str::to_owned));
    s.db.run(move |c| {
        if let Err(e) = require(c, guild, user, perm::BAN)? {
            return Ok(Err(e));
        }
        if store::user(c, who)?.is_none() {
            return Ok(Err(ApiError::not_found(10013, "User")));
        }
        if !outranks(c, guild, user, who)? {
            return Ok(Err(missing()));
        }
        store::ban(c, guild, who, reason.as_deref())?;
        Ok(Ok(()))
    })
    .await??;
    remove_member(&s, guild, who).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn unban(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path((g, u)): Path<(String, String)>,
) -> ApiResult<StatusCode> {
    let guild = id_param(&g, 10004, "Guild")?;
    let who = id_param(&u, 10013, "User")?;
    s.db.run(move |c| {
        if let Err(e) = require(c, guild, user, perm::BAN)? {
            return Ok(Err(e));
        }
        Ok(if store::unban(c, guild, who)? {
            Ok(())
        } else {
            Err(ApiError::not_found(10026, "Ban"))
        })
    })
    .await??;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_bans(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(g): Path<String>,
) -> ApiResult<Json<Value>> {
    let guild = id_param(&g, 10004, "Guild")?;
    let ctx = s.ctx();
    let v =
        s.db.run(move |c| {
            if let Err(e) = require(c, guild, user, perm::BAN)? {
                return Ok(Err(e));
            }
            let mut users = views::Users::new(c, &ctx);
            let list = store::bans(c, guild)?
                .into_iter()
                .map(|(u, reason)| Ok(json!({ "user": users.get(u)?, "reason": reason })))
                .collect::<anyhow::Result<Vec<_>>>()?;
            Ok(Ok(Value::Array(list)))
        })
        .await??;
    Ok(Json(v))
}

// --- Pins --------------------------------------------------------------------------------------

async fn list_pins(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let channel = id_param(&id, 10003, "Channel")?;
    let a = access(&s, user, channel).await?;
    let ctx = s.ctx();
    let v =
        s.db.run(move |c| {
            let mut users = views::Users::new(c, &ctx);
            let mut out = Vec::new();
            for (mid, _) in store::pins(c, channel)? {
                if let Some(m) = store::message(c, channel, mid)? {
                    out.push(views::message(c, &mut users, &m, channel, a.guild, user)?);
                }
            }
            Ok(Value::Array(out))
        })
        .await?;
    Ok(Json(v))
}

async fn set_pin(s: Shared, user: u64, c: String, m: String, on: bool) -> ApiResult<StatusCode> {
    let channel = id_param(&c, 10003, "Channel")?;
    let mid = id_param(&m, 10008, "Message")?;
    let a = access(&s, user, channel).await?;
    let ctx = s.ctx();
    let (msg, last) =
        s.db.run(move |c| {
            if let Some(g) = a.guild
                && store::permissions(c, g, user)? & perm::MANAGE_MESSAGES == 0
            {
                return Ok(Err(missing()));
            }
            let Some(m) = store::message(c, channel, mid)? else {
                return Ok(Err(ApiError::not_found(10008, "Message")));
            };
            if on {
                store::pin(c, channel, mid, now_ms())?;
            } else {
                store::unpin(c, channel, mid)?;
            }
            let msg = views::message(
                c,
                &mut views::Users::new(c, &ctx),
                &m,
                channel,
                a.guild,
                user,
            )?;
            Ok(Ok((msg, store::pins(c, channel)?.first().map(|(_, t)| *t))))
        })
        .await??;
    let mut ev =
        json!({ "channel_id": channel.to_string(), "last_pin_timestamp": last.map(js::iso) });
    if let Some(g) = a.guild {
        ev["guild_id"] = json!(g.to_string());
    }
    s.hub.send_to(&a.audience, "CHANNEL_PINS_UPDATE", &ev);
    s.hub.send_to(&a.audience, "MESSAGE_UPDATE", &msg);
    Ok(StatusCode::NO_CONTENT)
}

async fn pin(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path((c, m)): Path<(String, String)>,
) -> ApiResult<StatusCode> {
    set_pin(s, user, c, m, true).await
}

async fn unpin(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path((c, m)): Path<(String, String)>,
) -> ApiResult<StatusCode> {
    set_pin(s, user, c, m, false).await
}

#[derive(serde::Deserialize)]
struct AckBulkBody {
    #[serde(default)]
    read_states: Vec<AckEntry>,
}

#[derive(serde::Deserialize)]
struct AckEntry {
    channel_id: String,
    message_id: String,
    /// 0 = channel messages; other types (guild events, notification center...) are not tracked.
    #[serde(default)]
    read_state_type: u8,
}

/// "Mark as read" on several channels at once. Channels the user cannot see are skipped silently,
/// like Discord does for stale entries.
async fn ack_bulk(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Json(b): Json<AckBulkBody>,
) -> ApiResult<StatusCode> {
    if b.read_states.len() > 100 {
        return Err(ApiError::field("read_states", "Must be 100 or fewer in length."));
    }
    let acks: Vec<(u64, u64)> = b
        .read_states
        .iter()
        .filter(|r| r.read_state_type == 0)
        .filter_map(|r| Some((r.channel_id.parse().ok()?, r.message_id.parse().ok()?)))
        .collect();
    let done =
        s.db.run(move |c| {
            let tx = c.unchecked_transaction()?;
            let mut done = Vec::new();
            for (ch, m) in acks {
                let Some(row) = store::channel(&tx, ch)? else {
                    continue;
                };
                let visible = match row.guild_id {
                    Some(g) => store::is_member(&tx, g, user)?,
                    None => store::recipients(&tx, ch)?.contains(&user),
                };
                if visible {
                    store::ack(&tx, user, ch, m)?;
                    done.push((ch, m));
                }
            }
            tx.commit()?;
            Ok(done)
        })
        .await?;
    for (ch, m) in done {
        s.hub.send_to(
            &[user],
            "MESSAGE_ACK",
            &json!({ "channel_id": ch.to_string(), "message_id": m.to_string(), "version": 0 }),
        );
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Public card of a guild (server tag preview): name, icon, counts.
async fn guild_profile(
    Ext(s): Ext<Shared>,
    Me(_): Me,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let guild = id_param(&id, 10004, "Guild")?;
    let found =
        s.db.run(move |c| {
            Ok(match store::guild(c, guild)? {
                Some(g) => Some((g, store::member_ids(c, guild)?)),
                None => None,
            })
        })
        .await?;
    let Some((g, members)) = found else {
        return Err(ApiError::not_found(10004, "Guild"));
    };
    let online = s.hub.statuses();
    let online_count = members
        .iter()
        .filter(|u| online.get(u).is_some_and(|st| *st != "offline"))
        .count();
    Ok(Json(json!({
        "id": g.id.to_string(),
        "name": g.name,
        "icon_hash": g.icon,
        "banner_hash": null,
        "custom_banner_hash": null,
        "description": null,
        "member_count": members.len(),
        "online_count": online_count,
        "features": [],
        "visibility": 1,
        "tag": null,
        "badge": null,
    })))
}
