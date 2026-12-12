//! Instance media storage, downloads and profile edits.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, State as Ext};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post, put};
use axum::{Json, Router};
use base64::Engine;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::api::Me;
use crate::error::{ApiError, ApiResult};
use crate::messages::{access, id_param};
use crate::store::{self, AttachmentRow};
use crate::{Shared, json as js, views};

/// Largest attachment accepted.
pub const MAX_UPLOAD: usize = 25 << 20;
/// Largest avatar or icon.
pub const MAX_IMAGE: usize = 8 << 20;
/// How long an upload slot stays valid.
const SLOT_TTL: Duration = Duration::from_secs(3600);

const DEFAULT_AVATARS: [&[u8]; 6] = [
    include_bytes!("../assets/default-avatar-0.png"),
    include_bytes!("../assets/default-avatar-1.png"),
    include_bytes!("../assets/default-avatar-2.png"),
    include_bytes!("../assets/default-avatar-3.png"),
    include_bytes!("../assets/default-avatar-4.png"),
    include_bytes!("../assets/default-avatar-5.png"),
];

struct Slot {
    user: u64,
    channel: u64,
    created: Instant,
}

/// Files on disk, under the instance's `media/` directory.
pub struct Store {
    dir: PathBuf,
    slots: Mutex<HashMap<String, Slot>>,
}

fn random_key(n: usize) -> String {
    use rand::Rng;
    const A: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let mut r = rand::thread_rng();
    (0..n).map(|_| A[r.gen_range(0..A.len())] as char).collect()
}

/// Keeps a file name safe to put in a path and a URL.
pub fn clean_filename(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let out: String = base
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .take(120)
        .collect();
    let out = out.trim_start_matches('.').to_owned();
    if out.is_empty() { "file".into() } else { out }
}

impl Store {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            slots: Mutex::new(HashMap::new()),
        }
    }

    /// Where interface artwork served under `/assets/` lives.
    pub fn asset_path(&self, file: &str) -> PathBuf {
        self.dir.join("assets").join(file)
    }

    fn path(&self, kind: &str, owner: u64, name: &str) -> PathBuf {
        self.dir.join(kind).join(owner.to_string()).join(name)
    }

    /// Stores an avatar or icon given as a data URI and returns its hash.
    pub fn save_image(&self, kind: &str, owner: u64, data_uri: &str) -> ApiResult<String> {
        let b64 = data_uri
            .split_once(";base64,")
            .map(|(_, b)| b)
            .ok_or_else(|| ApiError::field("avatar", "Image invalide."))?;
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(b64.trim())
            .map_err(|_| ApiError::field("avatar", "Image invalide."))?;
        if bytes.len() > MAX_IMAGE {
            return Err(ApiError::field(
                "avatar",
                "Image trop lourde (8 Mo au plus).",
            ));
        }
        if imagesize::blob_size(&bytes).is_err() {
            return Err(ApiError::field("avatar", "Ce fichier n'est pas une image."));
        }
        let hash: String = Sha256::digest(&bytes)
            .iter()
            .take(16)
            .map(|b| format!("{b:02x}"))
            .collect();
        let path = self.path(kind, owner, &hash);
        std::fs::create_dir_all(path.parent().expect("has parent")).map_err(anyhow::Error::from)?;
        std::fs::write(&path, &bytes).map_err(anyhow::Error::from)?;
        Ok(hash)
    }

    pub fn open_slot(&self, user: u64, channel: u64) -> String {
        let token = random_key(24);
        let mut slots = self.slots.lock().expect("slots lock");
        slots.retain(|_, s| s.created.elapsed() < SLOT_TTL);
        slots.insert(
            token.clone(),
            Slot {
                user,
                channel,
                created: Instant::now(),
            },
        );
        token
    }

    fn slot_ok(&self, token: &str) -> bool {
        self.slots
            .lock()
            .expect("slots lock")
            .get(token)
            .is_some_and(|s| s.created.elapsed() < SLOT_TTL)
    }

    fn upload_path(&self, token: &str) -> PathBuf {
        self.dir.join("uploads").join(token)
    }

    /// Takes the file uploaded under `uploaded` (`token/filename`) for a message by `user` in
    /// `channel`, moves it to the attachment store and describes it.
    pub fn claim(
        &self,
        user: u64,
        channel: u64,
        uploaded: &str,
        id: u64,
        filename: &str,
    ) -> ApiResult<AttachmentRow> {
        let token = uploaded.split('/').next().unwrap_or_default();
        let slot = self.slots.lock().expect("slots lock").remove(token);
        let Some(slot) = slot.filter(|s| s.user == user && s.channel == channel) else {
            return Err(ApiError::field(
                "attachments",
                "Fichier introuvable : renvoie-le.",
            ));
        };
        let _ = slot.created;
        let from = self.upload_path(token);
        let size = std::fs::metadata(&from)
            .map_err(|_| ApiError::field("attachments", "Fichier introuvable : renvoie-le."))?
            .len();
        let to = self.path("attachments", id, "data");
        std::fs::create_dir_all(to.parent().expect("has parent")).map_err(anyhow::Error::from)?;
        std::fs::rename(&from, &to).map_err(anyhow::Error::from)?;
        let filename = clean_filename(filename);
        let dims = imagesize::size(&to).ok();
        Ok(AttachmentRow {
            id,
            channel_id: channel,
            content_type: mime_guess::from_path(&filename)
                .first()
                .map(|m| m.essence_str().to_owned()),
            filename,
            size,
            width: dims.map(|d| d.width as u32),
            height: dims.map(|d| d.height as u32),
            key: random_key(16),
            description: None,
            duration_secs: None,
            waveform: None,
        })
    }

    /// Writes the image of custom emoji `id`.
    pub fn save_emoji(&self, id: u64, bytes: &[u8]) -> anyhow::Result<()> {
        let path = self.path("emojis", id, "data");
        std::fs::create_dir_all(path.parent().expect("has parent"))?;
        std::fs::write(&path, bytes)?;
        Ok(())
    }

    pub fn emoji_path(&self, id: u64) -> PathBuf {
        self.path("emojis", id, "data")
    }

    pub fn remove_emoji(&self, id: u64) {
        drop(std::fs::remove_dir_all(
            self.dir.join("emojis").join(id.to_string()),
        ));
    }

    pub fn remove_attachment(&self, id: u64) {
        drop(std::fs::remove_dir_all(
            self.dir.join("attachments").join(id.to_string()),
        ));
    }
}

/// Attachment JSON as the client reads it.
pub fn attachment_json(public_url: &str, a: &AttachmentRow) -> Value {
    let url = format!(
        "{public_url}/attachments/{}/{}/{}?hm={}",
        a.channel_id, a.id, a.filename, a.key
    );
    let mut v = json!({
        "id": a.id.to_string(),
        "filename": a.filename,
        "size": a.size,
        "url": url,
        "proxy_url": url,
        "content_type": a.content_type,
        "flags": 0,
    });
    let o = v.as_object_mut().expect("object");
    if let (Some(w), Some(h)) = (a.width, a.height) {
        o.insert("width".into(), json!(w));
        o.insert("height".into(), json!(h));
    }
    if let Some(d) = &a.description {
        o.insert("description".into(), json!(d));
    }
    if let Some(d) = a.duration_secs {
        o.insert("duration_secs".into(), json!(d));
    }
    if let Some(w) = &a.waveform {
        o.insert("waveform".into(), json!(w));
    }
    v
}

/// Routes outside `/api/v9`: file downloads and upload targets.
pub fn file_routes() -> Router<Shared> {
    Router::new()
        .route("/avatars/{owner}/{file}", get(avatar))
        .route("/icons/{owner}/{file}", get(icon))
        .route("/banners/{owner}/{file}", get(banner))
        .route("/embed/avatars/{file}", get(default_avatar))
        .route("/assets/{file}", get(ui_asset))
        .route("/emojis/{file}", get(emoji_file))
        .route("/attachments/{c}/{a}/{name}", get(attachment_file))
        .route(
            "/uploads/{token}/{name}",
            put(upload).layer(DefaultBodyLimit::max(MAX_UPLOAD + 1)),
        )
}

pub fn api_routes() -> Router<Shared> {
    Router::new()
        .route("/channels/{id}/attachments", post(slots))
        .route("/users/{id}/profile", get(profile))
        .route("/users/@me/profile", patch(edit_me))
        .route("/guilds/{id}", patch(edit_guild))
}

fn image_response(bytes: Vec<u8>) -> Response {
    let mime = match imagesize::image_type(&bytes) {
        Ok(imagesize::ImageType::Png) => "image/png",
        Ok(imagesize::ImageType::Jpeg) => "image/jpeg",
        Ok(imagesize::ImageType::Gif) => "image/gif",
        Ok(imagesize::ImageType::Webp) => "image/webp",
        _ => "application/octet-stream",
    };
    (
        [
            (header::CONTENT_TYPE, mime),
            (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
        ],
        bytes,
    )
        .into_response()
}

fn stem(file: &str) -> &str {
    file.split('.').next().unwrap_or_default()
}

async fn serve_image(s: Shared, kind: &'static str, owner: String, file: String) -> Response {
    let (Ok(owner), hash) = (
        owner.parse::<u64>(),
        stem(&file).trim_start_matches("a_").to_owned(),
    ) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if hash.is_empty() || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let path = s.media.path(kind, owner, &hash);
    match tokio::task::spawn_blocking(move || std::fs::read(path)).await {
        Ok(Ok(b)) => image_response(b),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn avatar(Ext(s): Ext<Shared>, Path((owner, file)): Path<(String, String)>) -> Response {
    serve_image(s, "avatars", owner, file).await
}

async fn icon(Ext(s): Ext<Shared>, Path((owner, file)): Path<(String, String)>) -> Response {
    serve_image(s, "icons", owner, file).await
}

async fn banner(Ext(s): Ext<Shared>, Path((owner, file)): Path<(String, String)>) -> Response {
    serve_image(s, "banners", owner, file).await
}

/// Interface artwork (illustrations shown by the client). The operator drops files into
/// `<media dir>/assets/`; names are flat (`a1b2.svg`), anything else is refused.
async fn ui_asset(Ext(s): Ext<Shared>, Path(file): Path<String>) -> Response {
    let safe = !file.is_empty()
        && !file.starts_with('.')
        && file
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    if !safe {
        return StatusCode::NOT_FOUND.into_response();
    }
    let mime = match file.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()) {
        Some(e) if e == "svg" => "image/svg+xml",
        Some(e) if e == "png" => "image/png",
        Some(e) if e == "gif" => "image/gif",
        Some(e) if e == "webp" => "image/webp",
        Some(e) if e == "jpg" || e == "jpeg" => "image/jpeg",
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    let path = s.media.asset_path(&file);
    match tokio::task::spawn_blocking(move || std::fs::read(path)).await {
        Ok(Ok(bytes)) => (
            [
                (header::CONTENT_TYPE, mime),
                (header::CACHE_CONTROL, "public, max-age=86400"),
            ],
            bytes,
        )
            .into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

/// `/emojis/<id>.<ext>`: the stored image whatever the extension asked for (clients ask for
/// `.png`, `.gif` or `.webp`); the content type follows the actual bytes.
async fn emoji_file(Ext(s): Ext<Shared>, Path(file): Path<String>) -> Response {
    let Ok(id) = stem(&file).parse::<u64>() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let path = s.media.emoji_path(id);
    match tokio::task::spawn_blocking(move || std::fs::read(path)).await {
        Ok(Ok(b)) => image_response(b),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn default_avatar(Path(file): Path<String>) -> Response {
    let n = stem(&file).parse::<usize>().unwrap_or(0) % DEFAULT_AVATARS.len();
    image_response(DEFAULT_AVATARS[n].to_vec())
}

async fn attachment_file(
    Ext(s): Ext<Shared>,
    Path((c, a, _name)): Path<(String, String, String)>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let (Ok(channel), Ok(id)) = (c.parse::<u64>(), a.parse::<u64>()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let key = q.get("hm").cloned().unwrap_or_default();
    let row =
        s.db.run(move |c| store::attachment(c, id))
            .await
            .ok()
            .flatten();
    let Some(row) = row.filter(|r| r.channel_id == channel && r.key == key) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let path = s.media.path("attachments", id, "data");
    match tokio::task::spawn_blocking(move || std::fs::read(path)).await {
        Ok(Ok(b)) => {
            let ct = row
                .content_type
                .unwrap_or_else(|| "application/octet-stream".into());
            (
                [
                    (header::CONTENT_TYPE, ct),
                    (
                        header::CACHE_CONTROL,
                        "private, max-age=31536000, immutable".into(),
                    ),
                ],
                b,
            )
                .into_response()
        }
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn upload(
    Ext(s): Ext<Shared>,
    Path((token, _name)): Path<(String, String)>,
    body: Bytes,
) -> StatusCode {
    if !s.media.slot_ok(&token) || body.len() > MAX_UPLOAD {
        return StatusCode::FORBIDDEN;
    }
    let path = s.media.upload_path(&token);
    let ok = tokio::task::spawn_blocking(move || {
        std::fs::create_dir_all(path.parent().expect("has parent"))
            .and_then(|_| std::fs::write(&path, &body))
    })
    .await;
    if matches!(ok, Ok(Ok(()))) {
        StatusCode::OK
    } else {
        StatusCode::INTERNAL_SERVER_ERROR
    }
}

#[derive(Deserialize)]
struct SlotsBody {
    files: Vec<SlotFile>,
}

#[derive(Deserialize)]
struct SlotFile {
    #[serde(default)]
    id: Value,
    filename: String,
    #[serde(default)]
    file_size: u64,
}

async fn slots(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(id): Path<String>,
    Json(b): Json<SlotsBody>,
) -> ApiResult<Json<Value>> {
    let channel = id_param(&id, 10003, "Channel")?;
    access(&s, user, channel).await?;
    let base = s.ctx().public_url;
    let mut out = Vec::new();
    for f in b.files {
        if f.file_size as usize > MAX_UPLOAD {
            return Err(ApiError::new(
                StatusCode::PAYLOAD_TOO_LARGE,
                40005,
                "Request entity too large",
            ));
        }
        let token = s.media.open_slot(user, channel);
        let name = clean_filename(&f.filename);
        out.push(json!({ "id": f.id, "upload_url": format!("{base}/uploads/{token}/{name}"), "upload_filename": format!("{token}/{name}") }));
    }
    Ok(Json(json!({ "attachments": out })))
}

/// Reads an optional nullable string field: absent = no change, null = clear.
fn nullable<'a>(o: &'a Map<String, Value>, k: &str) -> Option<Option<&'a str>> {
    o.get(k)
        .map(|v| v.as_str().map(str::trim).filter(|s| !s.is_empty()))
}

pub async fn edit_me(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Json(b): Json<Value>,
) -> ApiResult<Json<Value>> {
    let o = b.as_object().cloned().unwrap_or_default();
    let avatar = match nullable(&o, "avatar") {
        Some(Some(data)) => Some(Some(s.media.save_image("avatars", user, data)?)),
        Some(None) => Some(None),
        None => None,
    };
    let banner = match nullable(&o, "banner") {
        Some(Some(data)) => Some(Some(s.media.save_image("banners", user, data)?)),
        Some(None) => Some(None),
        None => None,
    };
    let pronouns = o.get("pronouns").map(|v| v.as_str().unwrap_or_default().chars().take(40).collect::<String>());
    let global =
        nullable(&o, "global_name").map(|g| g.map(|x| x.chars().take(32).collect::<String>()));
    let bio = o.get("bio").map(|v| {
        v.as_str()
            .unwrap_or_default()
            .chars()
            .take(190)
            .collect::<String>()
    });
    let ctx = s.ctx();
    let (me, public, audience) =
        s.db.run(move |c| {
            let tx = c.transaction()?;
            store::update_user(
                &tx,
                user,
                avatar.as_ref().map(|a| a.as_deref()),
                global.as_ref().map(|g| g.as_deref()),
                bio.as_deref(),
            )?;
            if let Some(banner) = banner {
                tx.execute("UPDATE users SET banner = ?1 WHERE id = ?2", rusqlite::params![banner, user as i64])?;
            }
            if let Some(pronouns) = pronouns {
                tx.execute("UPDATE users SET pronouns = ?1 WHERE id = ?2", rusqlite::params![pronouns, user as i64])?;
            }
            tx.commit()?;
            let row = store::user(c, user)?.ok_or_else(|| anyhow::anyhow!("user vanished"))?;
            Ok((
                js::me(&row, &ctx),
                js::user(&row, &ctx),
                views::presence_audience(c, user)?,
            ))
        })
        .await?;
    s.hub.send_to(&[user], "USER_UPDATE", &me);
    // Others learn about the new name or avatar through a presence carrying the full user.
    let mut p = views::presence(user, s.hub.status(user), None);
    p["user"] = public;
    s.hub.send_to(&audience, "PRESENCE_UPDATE", &p);
    Ok(Json(me))
}

async fn profile(
    Ext(s): Ext<Shared>,
    Me(me): Me,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let uid = id_param(&id, 10013, "User")?;
    let ctx = s.ctx();
    let v = s
        .db
        .run(move |c| {
            let Some(u) = store::user(c, uid)? else { return Ok(Err(ApiError::not_found(10013, "User"))) };
            let mine = store::guilds_of(c, me)?;
            let mutual: Vec<Value> = store::guilds_of(c, uid)?.into_iter().filter(|g| mine.contains(g)).map(|g| json!({ "id": g.to_string(), "nick": null })).collect();
            Ok(Ok(json!({
                "user": js::user(&u, &ctx),
                "user_profile": { "bio": u.bio, "accent_color": null, "pronouns": u.pronouns, "banner": u.banner, "theme_colors": null },
                "mutual_guilds": mutual,
                "mutual_friends_count": 0,
                "connected_accounts": [],
                "premium_type": 0,
                "premium_since": null,
                "badges": [],
                "guild_badges": [],
            })))
        })
        .await??;
    Ok(Json(v))
}

async fn edit_guild(
    Ext(s): Ext<Shared>,
    Me(user): Me,
    Path(id): Path<String>,
    Json(b): Json<Value>,
) -> ApiResult<Json<Value>> {
    let gid = id_param(&id, 10004, "Guild")?;
    let o = b.as_object().cloned().unwrap_or_default();
    let name = o
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .map(str::to_owned);
    if name
        .as_ref()
        .is_some_and(|n| !(2..=100).contains(&n.chars().count()))
    {
        return Err(ApiError::field("name", "Entre 2 et 100 caractères."));
    }
    let allowed =
        s.db.run(move |c| Ok(store::guild(c, gid)?.map(|_| store::permissions(c, gid, user))))
            .await?
            .transpose()?;
    match allowed {
        None => return Err(ApiError::not_found(10004, "Guild")),
        Some(p) if p & store::perm::MANAGE_GUILD == 0 => {
            return Err(ApiError::new(
                StatusCode::FORBIDDEN,
                50013,
                "Missing Permissions",
            ));
        }
        _ => {}
    }
    let icon = match nullable(&o, "icon") {
        Some(Some(data)) => Some(Some(s.media.save_image("icons", gid, data)?)),
        Some(None) => Some(None),
        None => None,
    };
    let ctx = s.ctx();
    let (g, audience) =
        s.db.run(move |c| {
            store::update_guild(c, gid, name.as_deref(), icon.as_ref().map(|i| i.as_deref()))?;
            let g = views::guild(c, &mut views::Users::new(c, &ctx), gid, user, false, &Default::default())?;
            Ok((g, store::member_ids(c, gid)?))
        })
        .await?;
    s.hub.send_to(&audience, "GUILD_UPDATE", &g);
    Ok(Json(g))
}
