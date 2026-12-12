//! Custom guild emojis: listing, upload, rename and deletion (`/guilds/{id}/emojis`), the
//! `GUILD_EMOJIS_UPDATE` event and the JSON shared with GUILD_CREATE. Images are served by
//! `media::file_routes` under `/emojis/<id>.<ext>`.

use axum::extract::{Path, State as Ext};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use base64::Engine;
use rusqlite::Connection;
use serde_json::{Value, json};

use crate::api::Me;
use crate::error::{ApiError, ApiResult};
use crate::messages::id_param;
use crate::store::{self, EmojiRow, perm};
use crate::{Shared, views};

/// Largest emoji image.
pub const MAX_EMOJI_BYTES: usize = 256 << 10;
/// Most custom emojis a guild can hold.
pub const MAX_EMOJIS: usize = 100;

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/guilds/{g}/emojis", get(list).post(create))
        .route(
            "/guilds/{g}/emojis/{e}",
            get(get_one).patch(rename).delete(remove),
        )
        .route("/guilds/{g}/top-emojis", get(top))
        .route("/emojis/{e}/source", get(source))
}

/// Emoji JSON; `user` (the uploader) only in REST answers, like Discord.
pub fn json(e: &EmojiRow, user: Option<Value>) -> Value {
    let mut v = json!({
        "id": e.id.to_string(),
        "name": e.name,
        "roles": [],
        "require_colons": true,
        "managed": false,
        "animated": e.animated,
        "available": e.available,
    });
    if let Some(u) = user {
        v["user"] = u;
    }
    v
}

/// The guild's emojis as GUILD_CREATE carries them.
pub fn guild_json(c: &Connection, guild: u64) -> anyhow::Result<Vec<Value>> {
    Ok(store::guild_emojis(c, guild)?
        .iter()
        .map(|e| json(e, None))
        .collect())
}

/// Checks a name: 2 to 32 characters among `[A-Za-z0-9_]`.
fn valid_name(raw: Option<&str>) -> ApiResult<String> {
    let name = raw.map(str::trim).unwrap_or_default();
    let ok = (2..=32).contains(&name.len())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if ok {
        Ok(name.to_owned())
    } else {
        Err(ApiError::field(
            "name",
            "Entre 2 et 32 caractères : lettres, chiffres ou _.",
        ))
    }
}

/// Decodes the `image` data URI: PNG, GIF or WebP up to `MAX_EMOJI_BYTES`. Returns the bytes
/// and whether the emoji is animated (GIF).
fn decode_image(raw: Option<&str>) -> ApiResult<(Vec<u8>, bool)> {
    let bad = || ApiError::field("image", "Image invalide.");
    let b64 = raw
        .and_then(|d| d.split_once(";base64,"))
        .map(|(_, b)| b)
        .ok_or_else(bad)?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|_| bad())?;
    if bytes.len() > MAX_EMOJI_BYTES {
        return Err(ApiError::field(
            "image",
            "Image trop lourde (256 Kio au plus).",
        ));
    }
    match imagesize::image_type(&bytes) {
        Ok(imagesize::ImageType::Png | imagesize::ImageType::Webp) => Ok((bytes, false)),
        Ok(imagesize::ImageType::Gif) => Ok((bytes, true)),
        _ => Err(ApiError::field("image", "PNG, GIF ou WebP seulement.")),
    }
}

fn missing() -> ApiError {
    ApiError::new(StatusCode::FORBIDDEN, 50013, "Missing Permissions")
}

/// Fails unless the guild exists and `user` is a member (and has `bit`, if not 0).
fn check(c: &Connection, guild: u64, user: u64, bit: u64) -> anyhow::Result<Result<(), ApiError>> {
    if store::guild(c, guild)?.is_none() {
        return Ok(Err(ApiError::not_found(10004, "Guild")));
    }
    if !store::is_member(c, guild, user)? {
        return Ok(Err(ApiError::forbidden()));
    }
    Ok(if store::permissions(c, guild, user)? & bit == bit {
        Ok(())
    } else {
        Err(missing())
    })
}

fn with_user(c: &Connection, users: &mut views::Users, e: &EmojiRow) -> anyhow::Result<Value> {
    let u = match e.user_id {
        Some(u) if store::user(c, u)?.is_some() => Some(users.get(u)?),
        _ => None,
    };
    Ok(json(e, u))
}

/// Tells the members about the guild's new emoji list.
fn broadcast(s: &Shared, guild: u64, emojis: Vec<Value>, audience: &[u64]) {
    s.hub.send_to(
        audience,
        "GUILD_EMOJIS_UPDATE",
        &json!({ "guild_id": guild.to_string(), "emojis": emojis }),
    );
}

async fn list(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(g): Path<String>,
) -> ApiResult<Json<Value>> {
    let guild = id_param(&g, 10004, "Guild")?;
    let ctx = s.ctx();
    let v =
        s.db.run(move |c| {
            if let Err(e) = check(c, guild, user, 0)? {
                return Ok(Err(e));
            }
            let mut users = views::Users::new(c, &ctx);
            let out = store::guild_emojis(c, guild)?
                .iter()
                .map(|e| with_user(c, &mut users, e))
                .collect::<anyhow::Result<Vec<_>>>()?;
            Ok(Ok(Value::Array(out)))
        })
        .await??;
    Ok(Json(v))
}

async fn get_one(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path((g, e)): Path<(String, String)>,
) -> ApiResult<Json<Value>> {
    let guild = id_param(&g, 10004, "Guild")?;
    let id = id_param(&e, 10014, "Emoji")?;
    let ctx = s.ctx();
    let v =
        s.db.run(move |c| {
            if let Err(e) = check(c, guild, user, 0)? {
                return Ok(Err(e));
            }
            let Some(row) = store::emoji(c, id)?.filter(|r| r.guild_id == guild) else {
                return Ok(Err(ApiError::not_found(10014, "Emoji")));
            };
            Ok(Ok(with_user(c, &mut views::Users::new(c, &ctx), &row)?))
        })
        .await??;
    Ok(Json(v))
}

async fn create(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(g): Path<String>,
    Json(b): Json<Value>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let guild = id_param(&g, 10004, "Guild")?;
    let name = valid_name(b.get("name").and_then(Value::as_str))?;
    let (bytes, animated) = decode_image(b.get("image").and_then(Value::as_str))?;
    let id = s.ids.next();
    let row = EmojiRow {
        id,
        guild_id: guild,
        name,
        animated,
        user_id: Some(user),
        available: true,
    };
    // Permission and limits first, then the file, then the row: a failed write leaves nothing.
    let r2 = row.clone();
    s.db.run(move |c| {
        if let Err(e) = check(c, guild, user, perm::MANAGE_EXPRESSIONS)? {
            return Ok(Err(e));
        }
        let existing = store::guild_emojis(c, guild)?;
        if existing.len() >= MAX_EMOJIS {
            return Ok(Err(ApiError::new(
                StatusCode::BAD_REQUEST,
                30008,
                format!("Maximum number of emojis reached ({MAX_EMOJIS})"),
            )));
        }
        if existing.iter().any(|e| e.name.eq_ignore_ascii_case(&r2.name)) {
            return Ok(Err(ApiError::field("name", "Ce nom est déjà pris.")));
        }
        Ok(Ok(()))
    })
    .await??;
    s.media.save_emoji(id, &bytes)?;
    let ctx = s.ctx();
    let r3 = row.clone();
    let saved =
        s.db.run(move |c| {
            if store::guild_emojis(c, guild)?.len() >= MAX_EMOJIS {
                return Ok(None);
            }
            store::create_emoji(c, &r3)?;
            let v = with_user(c, &mut views::Users::new(c, &ctx), &r3)?;
            Ok(Some((v, guild_json(c, guild)?, store::member_ids(c, guild)?)))
        })
        .await;
    let Some((v, all, audience)) = saved.inspect_err(|_| s.media.remove_emoji(id))? else {
        s.media.remove_emoji(id);
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            30008,
            format!("Maximum number of emojis reached ({MAX_EMOJIS})"),
        ));
    };
    broadcast(&s, guild, all, &audience);
    Ok((StatusCode::CREATED, Json(v)))
}

async fn rename(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path((g, e)): Path<(String, String)>,
    Json(b): Json<Value>,
) -> ApiResult<Json<Value>> {
    let guild = id_param(&g, 10004, "Guild")?;
    let id = id_param(&e, 10014, "Emoji")?;
    let name = match b.get("name") {
        Some(n) => Some(valid_name(n.as_str())?),
        None => None,
    };
    let ctx = s.ctx();
    let (v, all, audience) =
        s.db.run(move |c| {
            if let Err(e) = check(c, guild, user, perm::MANAGE_EXPRESSIONS)? {
                return Ok(Err(e));
            }
            let Some(mut row) = store::emoji(c, id)?.filter(|r| r.guild_id == guild) else {
                return Ok(Err(ApiError::not_found(10014, "Emoji")));
            };
            if let Some(n) = name {
                let taken = store::guild_emojis(c, guild)?
                    .iter()
                    .any(|e| e.id != id && e.name.eq_ignore_ascii_case(&n));
                if taken {
                    return Ok(Err(ApiError::field("name", "Ce nom est déjà pris.")));
                }
                store::rename_emoji(c, id, &n)?;
                row.name = n;
            }
            let v = with_user(c, &mut views::Users::new(c, &ctx), &row)?;
            Ok(Ok((v, guild_json(c, guild)?, store::member_ids(c, guild)?)))
        })
        .await??;
    broadcast(&s, guild, all, &audience);
    Ok(Json(v))
}

async fn remove(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path((g, e)): Path<(String, String)>,
) -> ApiResult<StatusCode> {
    let guild = id_param(&g, 10004, "Guild")?;
    let id = id_param(&e, 10014, "Emoji")?;
    let (all, audience) =
        s.db.run(move |c| {
            if let Err(e) = check(c, guild, user, perm::MANAGE_EXPRESSIONS)? {
                return Ok(Err(e));
            }
            if store::emoji(c, id)?.filter(|r| r.guild_id == guild).is_none() {
                return Ok(Err(ApiError::not_found(10014, "Emoji")));
            }
            store::delete_emoji(c, id)?;
            Ok(Ok((guild_json(c, guild)?, store::member_ids(c, guild)?)))
        })
        .await??;
    s.media.remove_emoji(id);
    broadcast(&s, guild, all, &audience);
    Ok(StatusCode::NO_CONTENT)
}

/// The guild's emojis most used in reactions, as the client's picker ranks them.
async fn top(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(g): Path<String>,
) -> ApiResult<Json<Value>> {
    let guild = id_param(&g, 10004, "Guild")?;
    let v =
        s.db.run(move |c| {
            if let Err(e) = check(c, guild, user, 0)? {
                return Ok(Err(e));
            }
            let items: Vec<Value> = store::top_emojis(c, guild, 20)?
                .into_iter()
                .enumerate()
                .map(|(rank, id)| json!({ "emoji_id": id.to_string(), "emoji_rank": rank + 1 }))
                .collect();
            Ok(Ok(json!({ "items": items })))
        })
        .await??;
    Ok(Json(v))
}

/// Where an emoji comes from (the popout on a custom emoji): its guild and that guild's emojis.
async fn source(
    Ext(s): Ext<Shared>,
    _: Me,
    Path(e): Path<String>,
) -> ApiResult<Json<Value>> {
    let id = id_param(&e, 10014, "Emoji")?;
    let v =
        s.db.run(move |c| {
            let Some(row) = store::emoji(c, id)? else {
                return Ok(Err(ApiError::not_found(10014, "Emoji")));
            };
            let g = store::guild(c, row.guild_id)?
                .ok_or_else(|| anyhow::anyhow!("emoji without guild"))?;
            Ok(Ok(json!({
                "type": "GUILD",
                "guild": {
                    "id": g.id.to_string(),
                    "name": g.name,
                    "icon": g.icon,
                    "features": [],
                    "emojis": guild_json(c, g.id)?,
                },
            })))
        })
        .await??;
    Ok(Json(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_the_rules() {
        assert_eq!(valid_name(Some(" party_1 ")).unwrap(), "party_1");
        assert!(valid_name(Some("a")).is_err());
        assert!(valid_name(Some("x".repeat(33).as_str())).is_err());
        assert!(valid_name(Some("é_t")).is_err());
        assert!(valid_name(Some("a b")).is_err());
        assert!(valid_name(None).is_err());
    }

    #[test]
    fn only_small_png_gif_webp() {
        let png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
        assert!(!decode_image(Some(png)).unwrap().1);
        let gif = format!(
            "data:image/gif;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(b"GIF89a\x01\x00\x01\x00\x00\x00\x00;")
        );
        assert!(decode_image(Some(&gif)).unwrap().1);
        let jpeg = format!(
            "data:image/jpeg;base64,{}",
            base64::engine::general_purpose::STANDARD.encode([0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10])
        );
        assert!(decode_image(Some(&jpeg)).is_err());
        assert!(decode_image(Some("not a data uri")).is_err());
        let big = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(vec![0u8; MAX_EMOJI_BYTES + 1])
        );
        assert!(decode_image(Some(&big)).is_err());
    }
}
