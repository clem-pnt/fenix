//! Fenix server: a self-hostable instance speaking the Discord-compatible API the Fenix client
//! already uses, so the client only needs the instance URL instead of discord.com.

pub mod api;
pub mod auth;
pub mod config;
pub mod db;
pub mod error;
pub mod gateway;
pub mod http;
pub mod hub;
pub mod identity;
pub mod invites;
pub mod json;
pub mod messages;
pub mod presence;
pub mod social;
pub mod snowflake;
pub mod store;
pub mod views;

use std::sync::Arc;

pub struct State {
    pub cfg: config::Config,
    pub id: identity::Identity,
    pub db: db::Db,
    pub ids: snowflake::Snowflakes,
    pub hub: hub::Hub,
}

pub type Shared = Arc<State>;

impl State {
    pub fn new(cfg: config::Config, id: identity::Identity, db: db::Db) -> Shared {
        Arc::new(State { cfg, id, db, ids: snowflake::Snowflakes::new(1), hub: hub::Hub::default() })
    }

    /// Throwaway instance on an in-memory database, for tests and demos.
    pub fn ephemeral(name: &str, public_url: &str) -> anyhow::Result<Shared> {
        let cfg = config::Config { name: name.to_owned(), listen: "127.0.0.1:0".parse()?, public_url: public_url.to_owned(), open_registration: true };
        Ok(Self::new(cfg, identity::Identity::generate(name)?, db::Db::memory()?))
    }
}
