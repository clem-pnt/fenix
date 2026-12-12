//! Invites and guild membership: create, preview, join through a code, list, revoke, leave.

use axum::extract::{Path, State as Ext};
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use rand::Rng;
use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::Me;
use crate::error::{ApiError, ApiResult};
use crate::messages::{access, id_param};
use crate::snowflake::now_ms;
use crate::store::{self, InviteRow};
use crate::{Shared, json as js, views};

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/channels/{id}/invites", post(create).get(list_channel))
        .route("/guilds/{id}/invites", get(list_guild))
        .route("/invites/{code}", get(preview).post(join).delete(revoke))
        .route("/users/@me/guilds/{id}", delete(leave))
}

const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";

fn new_code() -> String {
    let mut rng = rand::thread_rng();
    (0..8)
        .map(|_| ALPHABET[rng.gen_range(0..ALPHABET.len())] as char)
        .collect()
}

fn unknown_invite() -> ApiError {
    ApiError::not_found(10006, "Invite")
}

/// Invite object as Discord returns it. `full` adds the metadata only managers see.
fn invite_json(
    c: &Connection,
    users: &mut views::Users,
    i: &InviteRow,
    online: &dyn Fn(u64) -> bool,
    full: bool,
) -> anyhow::Result<Value> {
    let g =
        store::guild(c, i.guild_id)?.ok_or_else(|| anyhow::anyhow!("invite to a missing guild"))?;
    let ch = store::channel(c, i.channel_id)?
        .ok_or_else(|| anyhow::anyhow!("invite to a missing channel"))?;
    let members = store::member_ids(c, i.guild_id)?;
    let mut v = json!({
        "code": i.code,
        "type": 0,
        "guild_id": g.id.to_string(),
        "guild": {
            "id": g.id.to_string(),
            "name": g.name,
            "icon": g.icon,
            "splash": null,
            "banner": null,
            "description": null,
            "features": [],
            "verification_level": 0,
            "vanity_url_code": null,
            "nsfw_level": 0,
            "premium_subscription_count": 0,
        },
        "channel": { "id": ch.id.to_string(), "name": ch.name, "type": ch.kind },
        "inviter": users.get(i.inviter_id)?,
        "approximate_member_count": members.len(),
        "approximate_presence_count": members.iter().filter(|u| online(**u)).count(),
        "expires_at": i.expires_ms().map(js::iso),
    });
    if full {
        let o = v.as_object_mut().expect("object");
        o.insert("uses".into(), json!(i.uses));
        o.insert("max_uses".into(), json!(i.max_uses));
        o.insert("max_age".into(), json!(i.max_age));
        o.insert("temporary".into(), json!(i.temporary));
        o.insert("created_at".into(), json!(js::iso(i.created_ms)));
    }
    Ok(v)
}

#[derive(Deserialize, Default)]
struct CreateBody {
    #[serde(default = "week")]
    max_age: u64,
    #[serde(default)]
    max_uses: u64,
    #[serde(default)]
    temporary: bool,
}

fn week() -> u64 {
    604_800
}

async fn create(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(id): Path<String>,
    body: Option<Json<CreateBody>>,
) -> ApiResult<Json<Value>> {
    let channel = id_param(&id, 10003, "Channel")?;
    let a = access(&s, user, channel).await?;
    let Some(guild) = a.guild else {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            50024,
            "Cannot execute action on this channel type",
        ));
    };
    let b = body.map(|Json(b)| b).unwrap_or(CreateBody {
        max_age: week(),
        ..Default::default()
    });
    let invite = InviteRow {
        code: new_code(),
        guild_id: guild,
        channel_id: channel,
        inviter_id: user,
        max_age: b.max_age.min(604_800),
        max_uses: b.max_uses.min(100),
        uses: 0,
        temporary: b.temporary,
        created_ms: now_ms(),
    };
    let instance = s.ctx();
    let st = s.clone();
    let v =
        s.db.run(move |c| {
            store::insert_invite(c, &invite)?;
            invite_json(
                c,
                &mut views::Users::new(c, &instance),
                &invite,
                &|u| st.hub.online(u),
                true,
            )
        })
        .await?;
    Ok(Json(v))
}

async fn preview(
    Ext(s): Ext<Shared>,
    Me(_): Me,
    Path(code): Path<String>,
) -> ApiResult<Json<Value>> {
    let instance = s.ctx();
    let st = s.clone();
    let v =
        s.db.run(move |c| {
            let Some(i) = store::invite(c, &code)?.filter(|i| i.usable(now_ms())) else {
                return Ok(Err(unknown_invite()));
            };
            Ok(Ok(invite_json(
                c,
                &mut views::Users::new(c, &instance),
                &i,
                &|u| st.hub.online(u),
                false,
            )?))
        })
        .await??;
    Ok(Json(v))
}

/// What a join changed, so the handler can tell everyone after the transaction.
struct Joined {
    invite: Value,
    guild: Value,
    member: Value,
    others: Vec<u64>,
    welcome: Option<Value>,
}

async fn join(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(code): Path<String>,
) -> ApiResult<Json<Value>> {
    let instance = s.ctx();
    let st = s.clone();
    let joined =
        s.db.run(move |c| {
            let now = now_ms();
            let Some(i) = store::invite(c, &code)?.filter(|i| i.usable(now)) else {
                return Ok(Err(unknown_invite()));
            };
            let mut users = views::Users::new(c, &instance);
            if store::is_member(c, i.guild_id, user)? {
                let mut v = invite_json(c, &mut users, &i, &|u| st.hub.online(u), false)?;
                v["new_member"] = json!(false);
                return Ok(Ok(Err(v)));
            }
            if store::is_banned(c, i.guild_id, user)? {
                return Ok(Err(ApiError::new(
                    StatusCode::FORBIDDEN,
                    40007,
                    "Tu as été banni de ce serveur.",
                )));
            }
            let others = store::member_ids(c, i.guild_id)?;
            store::add_member(c, i.guild_id, user, now)?;
            store::use_invite(c, &i.code)?;
            if i.max_uses > 0 && i.uses + 1 >= i.max_uses {
                store::delete_invite(c, &i.code)?;
            }
            let member_row = store::members(c, i.guild_id)?
                .into_iter()
                .find(|m| m.user_id == user)
                .expect("just added");
            let mut member = js::member(&member_row, Some(users.get(user)?));
            member["guild_id"] = json!(i.guild_id.to_string());
            // "X joined the server" in the system channel, like Discord.
            let welcome = match views::system_channel(c, i.guild_id)? {
                Some(ch) => {
                    let id = st.ids.next();
                    store::insert_system_message(c, id, ch, user, 7)?;
                    let m = store::message(c, ch, id)?.expect("just inserted");
                    Some(views::message(
                        c,
                        &mut users,
                        &m,
                        ch,
                        Some(i.guild_id),
                        user,
                    )?)
                }
                None => None,
            };
            let mut invite = invite_json(c, &mut users, &i, &|u| st.hub.online(u), false)?;
            invite["new_member"] = json!(true);
            let guild = views::guild(c, &mut users, i.guild_id, user, true, &st.hub.statuses())?;
            Ok(Ok(Ok(Joined {
                invite,
                guild,
                member,
                others,
                welcome,
            })))
        })
        .await??;
    let j = match joined {
        Ok(j) => j,
        Err(already) => return Ok(Json(already)),
    };
    s.hub.send_to(&[user], "GUILD_CREATE", &j.guild);
    s.hub.send_to(&j.others, "GUILD_MEMBER_ADD", &j.member);
    let status = s.hub.status(user);
    if status != "offline" {
        s.hub.send_to(
            &j.others,
            "PRESENCE_UPDATE",
            &views::presence(user, status, None),
        );
    }
    for o in &j.others {
        let st = s.hub.status(*o);
        if st != "offline" {
            s.hub
                .send_to(&[user], "PRESENCE_UPDATE", &views::presence(*o, st, None));
        }
    }
    if let Some(w) = &j.welcome {
        let mut all = j.others.clone();
        all.push(user);
        s.hub.send_to(&all, "MESSAGE_CREATE", w);
    }
    Ok(Json(j.invite))
}

/// Guild owner or the invite's creator.
async fn revoke(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(code): Path<String>,
) -> ApiResult<Json<Value>> {
    let instance = s.ctx();
    let st = s.clone();
    let v =
        s.db.run(move |c| {
            let Some(i) = store::invite(c, &code)? else {
                return Ok(Err(unknown_invite()));
            };
            let owner = store::guild(c, i.guild_id)?.is_some_and(|g| g.owner_id == user);
            if !owner && i.inviter_id != user {
                return Ok(Err(ApiError::new(
                    StatusCode::FORBIDDEN,
                    50013,
                    "Missing Permissions",
                )));
            }
            let v = invite_json(
                c,
                &mut views::Users::new(c, &instance),
                &i,
                &|u| st.hub.online(u),
                true,
            )?;
            store::delete_invite(c, &i.code)?;
            Ok(Ok(v))
        })
        .await??;
    Ok(Json(v))
}

async fn list_where(
    s: Shared,
    user: u64,
    column: &'static str,
    id: u64,
    guild: u64,
) -> ApiResult<Json<Value>> {
    let instance = s.ctx();
    let st = s.clone();
    let v =
        s.db.run(move |c| {
            if !store::guild(c, guild)?.is_some_and(|g| g.owner_id == user) {
                return Ok(Err(ApiError::new(
                    StatusCode::FORBIDDEN,
                    50013,
                    "Missing Permissions",
                )));
            }
            let mut users = views::Users::new(c, &instance);
            let now = now_ms();
            let list = store::invites_where(c, column, id)?
                .iter()
                .filter(|i| i.usable(now))
                .map(|i| invite_json(c, &mut users, i, &|u| st.hub.online(u), true))
                .collect::<anyhow::Result<Vec<_>>>()?;
            Ok(Ok(Value::Array(list)))
        })
        .await??;
    Ok(Json(v))
}

async fn list_channel(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let channel = id_param(&id, 10003, "Channel")?;
    let a = access(&s, user, channel).await?;
    let Some(guild) = a.guild else {
        return Ok(Json(json!([])));
    };
    list_where(s, user, "channel_id", channel, guild).await
}

async fn list_guild(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let guild = id_param(&id, 10004, "Guild")?;
    list_where(s, user, "guild_id", guild, guild).await
}

async fn leave(Ext(s): Ext<Shared>, Me(user): Me, Path(id): Path<String>) -> ApiResult<StatusCode> {
    let guild = id_param(&id, 10004, "Guild")?;
    let instance = s.ctx();
    let (others, who) =
        s.db.run(move |c| {
            let Some(g) = store::guild(c, guild)? else {
                return Ok(Err(ApiError::not_found(10004, "Guild")));
            };
            if g.owner_id == user {
                return Ok(Err(ApiError::new(
                    StatusCode::BAD_REQUEST,
                    50055,
                    "Le propriétaire ne peut pas quitter son serveur.",
                )));
            }
            if !store::remove_member(c, guild, user)? {
                return Ok(Err(ApiError::not_found(10004, "Guild")));
            }
            let who = views::Users::new(c, &instance).get(user)?;
            Ok(Ok((store::member_ids(c, guild)?, who)))
        })
        .await??;
    s.hub
        .send_to(&[user], "GUILD_DELETE", &json!({ "id": guild.to_string() }));
    s.hub.send_to(
        &others,
        "GUILD_MEMBER_REMOVE",
        &json!({ "guild_id": guild.to_string(), "user": who }),
    );
    Ok(StatusCode::NO_CONTENT)
}
