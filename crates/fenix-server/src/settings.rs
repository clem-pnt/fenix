//! Per-user settings: notification settings per guild and for DMs (`user_guild_settings`), and the
//! client's protobuf settings (`settings-proto`: status, custom status, guild folders, favourites...).
//! The protobuf blobs are opaque to the server: a PATCH replaces the top-level fields it carries.

use axum::extract::{Path, State as Ext};
use axum::http::StatusCode;
use axum::routing::{get, patch};
use axum::{Json, Router};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Map, Value, json};

use crate::api::Me;
use crate::error::{ApiError, ApiResult};
use crate::hub::Status;
use crate::messages::id_param;
use crate::{Shared, store};

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/users/@me/guilds/{id}/settings", patch(patch_guild))
        .route("/users/@me/guilds/settings", patch(patch_bulk))
        .route(
            "/users/@me/settings-proto/{n}",
            get(get_proto).patch(patch_proto),
        )
}

// --- Guild notification settings -----------------------------------------------------------------

/// Guild-level fields a client may set, with their defaults.
const GUILD_FIELDS: &[&str] = &[
    "muted",
    "mute_config",
    "message_notifications",
    "suppress_everyone",
    "suppress_roles",
    "mobile_push",
    "hide_muted_channels",
    "notify_highlights",
    "flags",
    "mute_scheduled_events",
];
/// Channel override fields.
const OVERRIDE_FIELDS: &[&str] = &[
    "muted",
    "mute_config",
    "message_notifications",
    "collapsed",
    "flags",
];

/// Stored settings of `user` for `guild` (0 = DMs): the raw JSON object, empty if never set.
fn stored(c: &Connection, user: u64, guild: u64) -> anyhow::Result<Map<String, Value>> {
    let raw: Option<String> = c
        .query_row(
            "SELECT settings FROM user_guild_settings WHERE user_id = ?1 AND guild_id = ?2",
            params![user as i64, guild as i64],
            |r| r.get(0),
        )
        .optional()?;
    Ok(raw
        .and_then(|r| serde_json::from_str::<Value>(&r).ok())
        .and_then(|v| match v {
            Value::Object(o) => Some(o),
            _ => None,
        })
        .unwrap_or_default())
}

fn save(c: &Connection, user: u64, guild: u64, v: &Map<String, Value>) -> anyhow::Result<()> {
    c.execute(
        "INSERT INTO user_guild_settings (user_id, guild_id, settings) VALUES (?1, ?2, ?3)
         ON CONFLICT (user_id, guild_id) DO UPDATE SET settings = excluded.settings",
        params![
            user as i64,
            guild as i64,
            Value::Object(v.clone()).to_string()
        ],
    )?;
    Ok(())
}

fn check(field: &str, v: &Value) -> Result<(), ApiError> {
    let ok = match field {
        "muted"
        | "suppress_everyone"
        | "suppress_roles"
        | "mobile_push"
        | "hide_muted_channels"
        | "mute_scheduled_events"
        | "collapsed" => v.is_boolean(),
        "message_notifications" | "notify_highlights" => v.as_u64().is_some_and(|n| n <= 3),
        "flags" => v.is_u64(),
        "mute_config" => v.is_null() || v.is_object(),
        _ => false,
    };
    if ok {
        Ok(())
    } else {
        Err(ApiError::field(field, "Invalid value."))
    }
}

/// Copies the known `fields` of `patch` into `into`; an explicit `null` clears the field.
fn merge_fields(
    into: &mut Map<String, Value>,
    patch: &Map<String, Value>,
    fields: &[&str],
) -> Result<(), ApiError> {
    for f in fields {
        match patch.get(*f) {
            None => {}
            Some(Value::Null) if *f != "mute_config" => {
                into.remove(*f);
            }
            Some(v) => {
                check(f, v)?;
                into.insert((*f).to_owned(), v.clone());
            }
        }
    }
    Ok(())
}

/// Applies a PATCH body to stored settings. `channel_overrides` is a map `{channel_id: fields}`
/// (an array of objects with `channel_id` is accepted too); overrides are merged one by one.
fn apply(
    cur: &mut Map<String, Value>,
    body: &Map<String, Value>,
    allowed: &dyn Fn(u64) -> bool,
) -> Result<(), ApiError> {
    merge_fields(cur, body, GUILD_FIELDS)?;
    let pairs: Vec<(String, Map<String, Value>)> = match body.get("channel_overrides") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Object(m)) => m
            .iter()
            .filter_map(|(k, v)| v.as_object().map(|o| (k.clone(), o.clone())))
            .collect(),
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|o| {
                let o = o.as_object()?;
                let id = o.get("channel_id")?.as_str()?.to_owned();
                Some((id, o.clone()))
            })
            .collect(),
        Some(_) => return Err(ApiError::field("channel_overrides", "Invalid value.")),
    };
    if pairs.is_empty() {
        return Ok(());
    }
    let overrides = cur.entry("channel_overrides").or_insert_with(|| json!({}));
    let Value::Object(overrides) = overrides else {
        unreachable!("stored channel_overrides is always an object")
    };
    for (id, o) in pairs {
        let Some(ch) = id.parse::<u64>().ok().filter(|ch| allowed(*ch)) else {
            return Err(ApiError::field("channel_overrides", "Unknown channel."));
        };
        let entry = overrides.entry(ch.to_string()).or_insert_with(|| json!({}));
        let Value::Object(entry) = entry else {
            unreachable!("stored overrides are objects")
        };
        merge_fields(entry, &o, OVERRIDE_FIELDS)?;
    }
    Ok(())
}

/// Full `user_guild_settings` entry as Discord sends it, defaults filled in. Guilds use their
/// default notification level (mentions only) until the user picks one.
pub fn entry(guild: Option<u64>, s: &Map<String, Value>) -> Value {
    let get = |k: &str, d: Value| s.get(k).cloned().unwrap_or(d);
    let overrides: Vec<Value> = s
        .get("channel_overrides")
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .map(|(id, o)| {
                    let o = o.as_object().cloned().unwrap_or_default();
                    let g = |k: &str, d: Value| o.get(k).cloned().unwrap_or(d);
                    json!({
                        "channel_id": id,
                        "muted": g("muted", json!(false)),
                        "mute_config": g("mute_config", Value::Null),
                        "message_notifications": g("message_notifications", json!(3)),
                        "collapsed": g("collapsed", json!(false)),
                        "flags": g("flags", json!(0)),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    json!({
        "guild_id": guild.map(|g| g.to_string()),
        "muted": get("muted", json!(false)),
        "mute_config": get("mute_config", Value::Null),
        "message_notifications": get("message_notifications", json!(if guild.is_some() { 1 } else { 0 })),
        "suppress_everyone": get("suppress_everyone", json!(false)),
        "suppress_roles": get("suppress_roles", json!(false)),
        "mobile_push": get("mobile_push", json!(true)),
        "hide_muted_channels": get("hide_muted_channels", json!(false)),
        "notify_highlights": get("notify_highlights", json!(0)),
        "flags": get("flags", json!(0)),
        "mute_scheduled_events": get("mute_scheduled_events", json!(false)),
        "channel_overrides": overrides,
        "version": 0,
    })
}

/// How a new message in `channel` (under category `parent`) of `guild` should reach `user` by push,
/// per their notification settings: DMs always; in a guild, nothing when the guild, the channel or
/// its category is muted or mobile push is off, otherwise per the level of the channel, else its
/// category, else the guild (0 all messages, 1 mentions only, 2 nothing, 3 inherit). `mentioned`:
/// the user is mentioned or replied to; `everyone`: the message mentions @everyone or @here.
pub fn push_wanted(
    c: &Connection,
    user: u64,
    guild: Option<u64>,
    channel: u64,
    parent: Option<u64>,
    mentioned: bool,
    everyone: bool,
) -> anyhow::Result<bool> {
    let Some(g) = guild else { return Ok(true) };
    let s = stored(c, user, g)?;
    let flag = |o: &Map<String, Value>, k: &str| o.get(k).and_then(Value::as_bool);
    if flag(&s, "muted") == Some(true) || flag(&s, "mobile_push") == Some(false) {
        return Ok(false);
    }
    let overrides = s.get("channel_overrides").and_then(Value::as_object);
    let mut level = None;
    for id in std::iter::once(channel).chain(parent) {
        let Some(o) = overrides
            .and_then(|m| m.get(&id.to_string()))
            .and_then(Value::as_object)
        else {
            continue;
        };
        if flag(o, "muted") == Some(true) {
            return Ok(false);
        }
        if level.is_none() {
            level = o
                .get("message_notifications")
                .and_then(Value::as_u64)
                .filter(|l| *l != 3);
        }
    }
    let level = level
        .or_else(|| s.get("message_notifications").and_then(Value::as_u64))
        .unwrap_or(1);
    Ok(match level {
        0 => true,
        1 => mentioned || (everyone && flag(&s, "suppress_everyone") != Some(true)),
        _ => false,
    })
}

/// READY's `user_guild_settings.entries`: every guild of the user, plus DMs if ever set.
pub fn ready_entries(c: &Connection, user: u64) -> anyhow::Result<Vec<Value>> {
    let mut out = Vec::new();
    for g in store::guilds_of(c, user)? {
        out.push(entry(Some(g), &stored(c, user, g)?));
    }
    let dms = stored(c, user, 0)?;
    if !dms.is_empty() {
        out.push(entry(None, &dms));
    }
    Ok(out)
}

/// `@me` (DMs) or a guild id.
fn guild_param(raw: &str) -> ApiResult<Option<u64>> {
    if raw == "@me" {
        Ok(None)
    } else {
        id_param(raw, 10004, "Guild").map(Some)
    }
}

/// Updates the settings of one guild (or DMs) inside a DB call; returns the new full entry.
fn update(
    c: &Connection,
    user: u64,
    guild: Option<u64>,
    body: &Map<String, Value>,
) -> anyhow::Result<Result<Value, ApiError>> {
    let allowed: Box<dyn Fn(u64) -> bool> = match guild {
        Some(g) => {
            if store::guild(c, g)?.is_none() {
                return Ok(Err(ApiError::not_found(10004, "Guild")));
            }
            if !store::is_member(c, g, user)? {
                return Ok(Err(ApiError::forbidden()));
            }
            let ids: Vec<u64> = store::guild_channels(c, g)?
                .iter()
                .map(|ch| ch.id)
                .collect();
            Box::new(move |ch| ids.contains(&ch))
        }
        None => {
            let ids: Vec<u64> = store::private_channels(c, user)?
                .iter()
                .map(|ch| ch.id)
                .collect();
            Box::new(move |ch| ids.contains(&ch))
        }
    };
    let key = guild.unwrap_or(0);
    let mut cur = stored(c, user, key)?;
    if let Err(e) = apply(&mut cur, body, &*allowed) {
        return Ok(Err(e));
    }
    save(c, user, key, &cur)?;
    Ok(Ok(entry(guild, &cur)))
}

fn object(v: Value, field: &str) -> ApiResult<Map<String, Value>> {
    match v {
        Value::Object(o) => Ok(o),
        _ => Err(ApiError::field(field, "Must be an object.")),
    }
}

async fn patch_guild(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(id): Path<String>,
    Json(body): Json<Value>,
) -> ApiResult<Json<Value>> {
    let guild = guild_param(&id)?;
    let body = object(body, "body")?;
    let v = s.db.run(move |c| update(c, user, guild, &body)).await??;
    s.hub.send_to(&[user], "USER_GUILD_SETTINGS_UPDATE", &v);
    Ok(Json(v))
}

/// `{ "guilds": { "<id>|@me": {fields} } }`, as the desktop client sends it.
async fn patch_bulk(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Json(body): Json<Value>,
) -> ApiResult<Json<Value>> {
    let mut body = object(body, "body")?;
    let guilds = object(body.remove("guilds").unwrap_or_default(), "guilds")?;
    let mut todo = Vec::new();
    for (id, b) in guilds {
        todo.push((guild_param(&id)?, object(b, "guilds")?));
    }
    let out =
        s.db.run(move |c| {
            let tx = c.unchecked_transaction()?;
            let mut out = Vec::new();
            for (g, b) in &todo {
                match update(&tx, user, *g, b)? {
                    Ok(v) => out.push(v),
                    Err(e) => return Ok(Err(e)),
                }
            }
            tx.commit()?;
            Ok(Ok(out))
        })
        .await??;
    for v in &out {
        s.hub.send_to(&[user], "USER_GUILD_SETTINGS_UPDATE", v);
    }
    Ok(Json(Value::Array(out)))
}

// --- Protobuf settings ---------------------------------------------------------------------------

/// Settings types: 1 = preloaded user settings, 2 = frecency, 3 = test settings.
fn proto_type(raw: &str) -> ApiResult<u8> {
    match raw.parse::<u8>() {
        Ok(n @ 1..=3) => Ok(n),
        _ => Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            50035,
            "Invalid settings type.",
        )),
    }
}

pub fn load_proto(c: &Connection, user: u64, kind: u8) -> anyhow::Result<Vec<u8>> {
    Ok(c.query_row(
        "SELECT data FROM user_settings_proto WHERE user_id = ?1 AND type = ?2",
        params![user as i64, kind],
        |r| r.get(0),
    )
    .optional()?
    .unwrap_or_default())
}

/// The preloaded settings as READY's `user_settings_proto` (base64, empty if never written).
pub fn ready_proto(c: &Connection, user: u64) -> anyhow::Result<String> {
    Ok(STANDARD.encode(load_proto(c, user, 1)?))
}

fn read_varint(b: &[u8], pos: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = *b.get(*pos)?;
        *pos += 1;
        v |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

/// Splits a protobuf message into its top-level fields: (field number, raw bytes including the
/// key). `None` if the bytes are not a well-formed message.
pub fn top_fields(b: &[u8]) -> Option<Vec<(u64, &[u8])>> {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos < b.len() {
        let start = pos;
        let key = read_varint(b, &mut pos)?;
        let num = key >> 3;
        if num == 0 {
            return None;
        }
        match key & 7 {
            0 => {
                read_varint(b, &mut pos)?;
            }
            1 => pos = pos.checked_add(8)?,
            2 => {
                let n = usize::try_from(read_varint(b, &mut pos)?).ok()?;
                pos = pos.checked_add(n)?;
            }
            5 => pos = pos.checked_add(4)?,
            _ => return None,
        }
        if pos > b.len() {
            return None;
        }
        out.push((num, &b[start..pos]));
    }
    Some(out)
}

/// `cur` with every top-level field present in `patch` replaced by the patch's occurrences (kept at
/// the place of the first old one), the other fields untouched byte for byte.
pub fn merge_proto(cur: &[u8], patch: &[u8]) -> Option<Vec<u8>> {
    let old = top_fields(cur)?;
    let new = top_fields(patch)?;
    let touched: Vec<u64> = new.iter().map(|(n, _)| *n).collect();
    let mut out = Vec::with_capacity(cur.len() + patch.len());
    let mut placed: Vec<u64> = Vec::new();
    for (n, raw) in &old {
        if !touched.contains(n) {
            out.extend_from_slice(raw);
        } else if !placed.contains(n) {
            placed.push(*n);
            new.iter()
                .filter(|(m, _)| m == n)
                .for_each(|(_, r)| out.extend_from_slice(r));
        }
    }
    for (n, raw) in &new {
        if !placed.contains(n) {
            out.extend_from_slice(raw);
        }
    }
    Some(out)
}

/// First field `num` of a message, as raw bytes for length-delimited fields.
fn sub(msg: &[u8], num: u64) -> Option<&[u8]> {
    let (_, raw) = top_fields(msg)?.into_iter().find(|(n, _)| *n == num)?;
    let mut pos = 0;
    let key = read_varint(raw, &mut pos)?;
    if key & 7 != 2 {
        return None;
    }
    read_varint(raw, &mut pos)?;
    raw.get(pos..)
}

/// The status saved in the preloaded settings (`status.status`, a string wrapper), if any.
pub fn saved_status(c: &Connection, user: u64) -> anyhow::Result<Option<String>> {
    let blob = load_proto(c, user, 1)?;
    Ok(sub(&blob, 11)
        .and_then(|st| sub(st, 1))
        .and_then(|w| sub(w, 1))
        .and_then(|s| std::str::from_utf8(s).ok())
        .filter(|s| !s.is_empty())
        .map(str::to_owned))
}

/// Status of a new gateway session. The app identifies with `unknown`, meaning "the one saved in
/// my settings", like Discord does.
pub async fn identify_status(s: &Shared, user: u64, asked: &str) -> Status {
    if asked != "unknown" && !asked.is_empty() {
        return Status::parse(asked);
    }
    let saved = s.db.run(move |c| saved_status(c, user)).await;
    Status::parse(saved.ok().flatten().as_deref().unwrap_or("online"))
}

async fn get_proto(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(n): Path<String>,
) -> ApiResult<Json<Value>> {
    let kind = proto_type(&n)?;
    let data = s.db.run(move |c| load_proto(c, user, kind)).await?;
    Ok(Json(json!({ "settings": STANDARD.encode(data) })))
}

/// Settings above this size are refused (the real ones weigh a few kilobytes).
const MAX_PROTO: usize = 256 * 1024;

async fn patch_proto(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(n): Path<String>,
    Json(body): Json<Value>,
) -> ApiResult<Json<Value>> {
    let kind = proto_type(&n)?;
    let invalid = || ApiError::field("settings", "Invalid settings.");
    let patch = body["settings"]
        .as_str()
        .and_then(|b| STANDARD.decode(b.trim()).ok())
        .filter(|p| top_fields(p).is_some())
        .ok_or_else(invalid)?;
    let full =
        s.db.run(move |c| {
            let tx = c.unchecked_transaction()?;
            let cur = load_proto(&tx, user, kind)?;
            let Some(full) = merge_proto(&cur, &patch).filter(|f| f.len() <= MAX_PROTO) else {
                return Ok(None);
            };
            tx.execute(
                "INSERT INTO user_settings_proto (user_id, type, data) VALUES (?1, ?2, ?3)
                 ON CONFLICT (user_id, type) DO UPDATE SET data = excluded.data",
                params![user as i64, kind, full],
            )?;
            tx.commit()?;
            Ok(Some(full))
        })
        .await?
        .ok_or_else(invalid)?;
    let b64 = STANDARD.encode(&full);
    s.hub.send_to(
        &[user],
        "USER_SETTINGS_PROTO_UPDATE",
        &json!({ "settings": { "type": kind, "proto": b64 }, "partial": false }),
    );
    Ok(Json(json!({ "settings": b64, "out_of_date": false })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proto_patch_replaces_only_the_fields_it_carries() {
        // field 11 (status) = {1: "dnd"}, field 13 = {1: 1}, field 2 varint = 5
        let cur = [
            0x5a, 0x05, 0x0a, 0x03, b'd', b'n', b'd', 0x6a, 0x02, 0x08, 0x01, 0x10, 0x05,
        ];
        let patch = [0x5a, 0x06, 0x0a, 0x04, b'i', b'd', b'l', b'e'];
        let merged = merge_proto(&cur, &patch).unwrap();
        assert_eq!(
            merged,
            [
                0x5a, 0x06, 0x0a, 0x04, b'i', b'd', b'l', b'e', 0x6a, 0x02, 0x08, 0x01, 0x10, 0x05
            ]
        );
        assert_eq!(merge_proto(&[], &patch).unwrap(), patch);
        assert!(top_fields(&[0x5a, 0x09, 0x01]).is_none(), "truncated");
        assert!(top_fields(&[0x00]).is_none(), "field number 0");
    }

    #[test]
    fn saved_status_is_read_from_the_settings() {
        let c = crate::db::Db::memory().unwrap();
        let st = c
            .run(|c| {
                c.execute(
                    "INSERT INTO users (id, username, password_hash, created_ms) VALUES (1, 'clem', '', 0)",
                    [],
                )?;
                assert_eq!(saved_status(c, 1)?, None);
                // 11 { 1 { 1: "idle" } }, 13 { 1: 1 }
                let blob: &[u8] = &[
                    0x6a, 0x02, 0x08, 0x01, 0x5a, 0x08, 0x0a, 0x06, 0x0a, 0x04, b'i', b'd', b'l', b'e',
                ];
                c.execute(
                    "INSERT INTO user_settings_proto (user_id, type, data) VALUES (1, 1, ?1)",
                    [blob],
                )?;
                saved_status(c, 1)
            });
        let st = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(st)
            .unwrap();
        assert_eq!(st.as_deref(), Some("idle"));
    }

    #[test]
    fn push_follows_notification_levels() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE user_guild_settings (user_id INTEGER, guild_id INTEGER, settings TEXT,
             PRIMARY KEY (user_id, guild_id));",
        )
        .unwrap();
        let want =
            |ment: bool, every: bool| push_wanted(&c, 1, Some(9), 5, Some(4), ment, every).unwrap();
        assert!(
            push_wanted(&c, 1, None, 5, None, false, false).unwrap(),
            "DMs always"
        );
        assert!(!want(false, false), "guilds default to mentions only");
        assert!(want(true, false));
        assert!(want(false, true));
        let set = |v: Value| save(&c, 1, 9, v.as_object().unwrap()).unwrap();
        set(json!({ "message_notifications": 0 }));
        assert!(want(false, false));
        set(
            json!({ "message_notifications": 0, "channel_overrides": { "4": { "message_notifications": 2 } } }),
        );
        assert!(!want(true, false), "the category says nothing");
        set(
            json!({ "message_notifications": 2, "channel_overrides": { "5": { "message_notifications": 0 }, "4": { "message_notifications": 2 } } }),
        );
        assert!(want(false, false), "the channel beats its category");
        set(json!({ "message_notifications": 0, "channel_overrides": { "4": { "muted": true } } }));
        assert!(!want(true, false), "muted category");
        set(json!({ "message_notifications": 1, "suppress_everyone": true }));
        assert!(!want(false, true));
        set(json!({ "muted": true, "message_notifications": 0 }));
        assert!(!want(true, true));
    }

    #[test]
    fn guild_patch_merges_overrides() {
        let mut cur = Map::new();
        let body = json!({ "muted": true, "channel_overrides": { "5": { "muted": true } } });
        apply(&mut cur, body.as_object().unwrap(), &|c| c == 5).unwrap();
        let body = json!({ "message_notifications": 2, "channel_overrides": { "5": { "message_notifications": 0 } } });
        apply(&mut cur, body.as_object().unwrap(), &|c| c == 5).unwrap();
        let e = entry(Some(9), &cur);
        assert_eq!(e["guild_id"], "9");
        assert_eq!(e["muted"], true);
        assert_eq!(e["message_notifications"], 2);
        assert_eq!(e["channel_overrides"][0]["channel_id"], "5");
        assert_eq!(e["channel_overrides"][0]["muted"], true);
        assert_eq!(e["channel_overrides"][0]["message_notifications"], 0);
        let bad = json!({ "channel_overrides": { "6": { "muted": true } } });
        assert!(apply(&mut cur, bad.as_object().unwrap(), &|c| c == 5).is_err());
        let bad = json!({ "message_notifications": 9 });
        assert!(apply(&mut cur, bad.as_object().unwrap(), &|_| true).is_err());
    }
}
