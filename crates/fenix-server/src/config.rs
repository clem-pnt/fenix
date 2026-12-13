//! On-disk layout of an instance: `<data>/fenix.toml`, `<data>/instance.key`, `<data>/fenix.db`,
//! `<data>/vapid.key`.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::identity::Identity;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// Unique instance name: accounts are `user@<name>`.
    pub name: String,
    /// Address the HTTP and gateway server listens on.
    pub listen: SocketAddr,
    /// Public base URL clients use to reach this instance, e.g. `https://fenix.example.org`.
    pub public_url: String,
    /// Whether anyone can create an account (otherwise only through `fenix-server user add`).
    #[serde(default = "yes")]
    pub open_registration: bool,
    /// UDP address voice traffic is received on (open it in the firewall).
    #[serde(default = "default_voice_udp")]
    pub voice_udp: SocketAddr,
    /// Host or IP clients send voice UDP to; defaults to the host of `public_url`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice_host: Option<String>,
    /// Accept plain `http://` push endpoints (local tests only: push services use HTTPS).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub push_allow_http: bool,
}

pub fn default_voice_udp() -> SocketAddr {
    SocketAddr::from(([0, 0, 0, 0], 50_000))
}

fn yes() -> bool {
    true
}

pub struct Paths {
    pub dir: PathBuf,
}

impl Paths {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }
    pub fn config(&self) -> PathBuf {
        self.dir.join("fenix.toml")
    }
    pub fn key(&self) -> PathBuf {
        self.dir.join("instance.key")
    }
    pub fn db(&self) -> PathBuf {
        self.dir.join("fenix.db")
    }
    /// VAPID key signing Web Push requests, created on first start.
    pub fn vapid(&self) -> PathBuf {
        self.dir.join("vapid.key")
    }
}

pub fn init(paths: &Paths, cfg: &Config) -> Result<Identity> {
    if paths.config().exists() {
        bail!(
            "{} already exists: this directory already holds an instance",
            paths.config().display()
        );
    }
    std::fs::create_dir_all(&paths.dir)
        .with_context(|| format!("creating {}", paths.dir.display()))?;
    let id = Identity::generate(&cfg.name)?;
    id.save(&paths.key())?;
    std::fs::write(paths.config(), toml::to_string_pretty(cfg)?)?;
    Ok(id)
}

pub fn load(paths: &Paths) -> Result<(Config, Identity)> {
    let raw = std::fs::read_to_string(paths.config()).with_context(|| {
        format!(
            "reading {} (run `fenix-server init` first)",
            paths.config().display()
        )
    })?;
    let cfg: Config = toml::from_str(&raw).context("invalid fenix.toml")?;
    if !crate::identity::valid_instance_name(&cfg.name) {
        bail!("invalid instance name {:?} in fenix.toml", cfg.name);
    }
    let id = Identity::load(&cfg.name, &paths.key())?;
    Ok((cfg, id))
}

pub fn exists(dir: &Path) -> bool {
    Paths::new(dir).config().exists()
}
