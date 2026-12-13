//! Fenix server: a self-hostable instance speaking the Discord-compatible API the Fenix client
//! already uses, so the client only needs the instance URL for all requests.

pub mod api;
pub mod auth;
pub mod config;
pub mod db;
pub mod emojis;
pub mod error;
pub mod gateway;
pub mod http;
pub mod hub;
pub mod identity;
pub mod invites;
pub mod json;
pub mod manage;
pub mod media;
pub mod messages;
pub mod presence;
pub mod push;
pub mod search;
pub mod settings;
pub mod snowflake;
pub mod social;
pub mod store;
pub mod stubs;
pub mod views;
pub mod voice;

use std::ops::Deref;
use std::path::PathBuf;
use std::sync::Arc;

pub struct State {
    pub cfg: config::Config,
    pub id: identity::Identity,
    pub db: db::Db,
    pub ids: snowflake::Snowflakes,
    pub hub: hub::Hub,
    /// Uploaded files: avatars, icons, attachments.
    pub media: media::Store,
    /// Voice channel occupancy, voice gateway sessions and the UDP relay.
    pub voice: voice::Voice,
    /// Web Push to UnifiedPush endpoints (VAPID key).
    pub push: push::Push,
}

pub type Shared = Arc<State>;

/// What JSON builders need to know about the instance: its name (handles are `user@name`) and its
/// public URL (file links). Derefs to the name.
#[derive(Clone)]
pub struct Ctx {
    pub name: String,
    pub public_url: String,
}

impl Deref for Ctx {
    type Target = str;
    fn deref(&self) -> &str {
        &self.name
    }
}

impl std::fmt::Display for Ctx {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

impl State {
    pub fn new(
        cfg: config::Config,
        id: identity::Identity,
        db: db::Db,
        media_dir: PathBuf,
        push: push::Push,
    ) -> anyhow::Result<Shared> {
        let host = cfg
            .voice_host
            .clone()
            .unwrap_or_else(|| voice::public_host(&cfg.public_url));
        let voice = voice::Voice::bind(cfg.voice_udp, host)?;
        Ok(Arc::new(State {
            cfg,
            id,
            db,
            ids: snowflake::Snowflakes::new(1),
            hub: hub::Hub::default(),
            media: media::Store::new(media_dir),
            voice,
            push,
        }))
    }

    /// Throwaway instance on an in-memory database and a temporary media directory.
    pub fn ephemeral(name: &str, public_url: &str) -> anyhow::Result<Shared> {
        let cfg = config::Config {
            name: name.to_owned(),
            listen: "127.0.0.1:0".parse()?,
            public_url: public_url.to_owned(),
            open_registration: true,
            voice_udp: "127.0.0.1:0".parse()?,
            voice_host: None,
            push_allow_http: true,
        };
        let dir = std::env::temp_dir().join(format!(
            "fenix-{name}-{}-{}",
            std::process::id(),
            auth::new_token().replace(['.', '-', '_'], "")
        ));
        Self::new(
            cfg,
            identity::Identity::generate(name)?,
            db::Db::memory()?,
            dir,
            push::Push::generate(true),
        )
    }

    pub fn ctx(&self) -> Ctx {
        Ctx {
            name: self.id.name.clone(),
            public_url: self.cfg.public_url.trim_end_matches('/').to_owned(),
        }
    }
}
