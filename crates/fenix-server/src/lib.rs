//! Fenix server: a self-hostable instance speaking the Discord-compatible API the Fenix client
//! already uses, so the client only needs the instance URL instead of discord.com.

pub mod config;
pub mod db;
pub mod http;
pub mod identity;
pub mod snowflake;

use std::sync::Arc;

pub struct State {
    pub cfg: config::Config,
    pub id: identity::Identity,
    pub db: db::Db,
    pub ids: snowflake::Snowflakes,
}

pub type Shared = Arc<State>;
