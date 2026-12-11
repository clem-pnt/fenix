//! Which network the client talks to: Discord (default) or a self-hosted Fenix instance.
//!
//! Initially from `FENIX_INSTANCE` (e.g. `https://fenix.aragonite.fr` or `http://127.0.0.1:8080`),
//! else from the address remembered from the last login ([`load_saved`]). The login screen changes
//! it with [`set`] before signing in; clients built afterwards use the new address.

use std::sync::RwLock;

pub const ENV: &str = "FENIX_INSTANCE";

/// File in the config directory holding the last instance signed in to.
const SAVED: &str = "instance";

/// Instance used until the user picks another one on the login screen.
pub const DEFAULT: &str = "https://fenix.aragonite.fr";

/// What the saved file holds when the user chose Discord itself.
const DISCORD: &str = "discord";

static INSTANCE: RwLock<Option<Option<String>>> = RwLock::new(None);

fn normalize(url: &str) -> Option<String> {
    let url = url.trim().trim_end_matches('/');
    let url = url.strip_suffix("/api/v9").unwrap_or(url);
    (url.starts_with("https://") || url.starts_with("http://")).then(|| url.to_owned())
}

/// Base URL of the Fenix instance, or `None` when talking to Discord.
pub fn base() -> Option<String> {
    if let Some(v) = INSTANCE.read().ok().and_then(|g| g.clone()) {
        return v;
    }
    let initial = std::env::var(ENV).ok().as_deref().and_then(normalize);
    let mut g = INSTANCE.write().unwrap_or_else(|e| e.into_inner());
    g.get_or_insert(initial).clone()
}

/// Accepts `chat.example.org`, `http://127.0.0.1:8080/` or a full URL; bare hosts get `https://`.
pub fn parse(input: &str) -> Option<String> {
    let t = input.trim();
    if t.is_empty() {
        return None;
    }
    if t.contains("://") {
        normalize(t)
    } else {
        normalize(&format!("https://{t}"))
    }
    .filter(|u| {
        let host = u.split_once("://").map_or("", |(_, r)| r);
        !host.is_empty() && !host.contains(char::is_whitespace)
    })
}

/// Picks the network: an instance URL, or `None` for Discord. Clients built afterwards follow it.
pub fn set(url: Option<&str>) -> Result<(), String> {
    let wanted = match url {
        Some(u) => Some(parse(u).ok_or_else(|| format!("not an instance address: {u}"))?),
        None => None,
    };
    *INSTANCE.write().unwrap_or_else(|e| e.into_inner()) = Some(wanted);
    Ok(())
}

/// Uses the instance remembered from the last login, unless `FENIX_INSTANCE` chose already. With
/// nothing remembered the client starts on [`DEFAULT`].
pub fn load_saved() {
    if std::env::var_os(ENV).is_some() || crate::paths::is_sandboxed() {
        return;
    }
    let saved =
        crate::paths::config_dir().and_then(|d| std::fs::read_to_string(d.join(SAVED)).ok());
    match saved.as_deref().map(str::trim) {
        Some(DISCORD) => {
            let _ = set(None);
        }
        Some(s) if parse(s).is_some() => {
            let _ = set(Some(s));
        }
        _ => {
            let _ = set(Some(DEFAULT));
        }
    }
}

/// Remembers the current choice for the next launch.
pub fn save() {
    if crate::paths::is_sandboxed() {
        return;
    }
    let Some(dir) = crate::paths::config_dir() else {
        return;
    };
    let path = dir.join(SAVED);
    let value = base().unwrap_or_else(|| DISCORD.to_owned());
    let _ = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&path, value));
}

pub fn is_fenix() -> bool {
    base().is_some()
}

pub fn api_base() -> String {
    base().map_or_else(
        || crate::rest::API_BASE.to_owned(),
        |b| format!("{b}/api/v9"),
    )
}

pub fn gateway_url() -> String {
    base().map_or_else(
        || crate::gateway::GATEWAY_URL.to_owned(),
        |b| {
            format!(
                "{}/gateway",
                b.replacen("https://", "wss://", 1)
                    .replacen("http://", "ws://", 1)
            )
        },
    )
}

/// Origin the client claims in `Origin` and `Referer`.
pub fn origin() -> String {
    base().unwrap_or_else(|| "https://discord.com".to_owned())
}

/// Host of the instance (`fenix.aragonite.fr`, `127.0.0.1:8080`), used to keep its secrets apart.
pub fn host() -> Option<String> {
    let b = base()?;
    let rest = b.split_once("://").map_or(b.as_str(), |(_, r)| r);
    Some(rest.split('/').next().unwrap_or(rest).to_ascii_lowercase())
}

/// Shareable invite link: `https://discord.gg/CODE`, or `<instance>/invite/CODE` on Fenix.
pub fn invite_url(code: &str) -> String {
    match base() {
        Some(b) => format!("{b}/invite/{code}"),
        None => format!("https://discord.gg/{code}"),
    }
}

/// The instance's invite prefix as it appears in text (`fenix.aragonite.fr/invite/`).
pub fn invite_prefix() -> Option<String> {
    host().map(|h| format!("{h}/invite/"))
}

#[cfg(test)]
mod tests {
    use super::{normalize, parse};

    #[test]
    fn urls_are_normalized() {
        assert_eq!(
            normalize("https://fenix.aragonite.fr/").as_deref(),
            Some("https://fenix.aragonite.fr")
        );
        assert_eq!(
            normalize(" http://127.0.0.1:8080/api/v9 ").as_deref(),
            Some("http://127.0.0.1:8080")
        );
        assert_eq!(normalize("fenix.aragonite.fr"), None);
    }

    #[test]
    fn typed_addresses_are_accepted() {
        assert_eq!(
            parse("fenix.aragonite.fr").as_deref(),
            Some("https://fenix.aragonite.fr")
        );
        assert_eq!(
            parse(" http://127.0.0.1:8080/ ").as_deref(),
            Some("http://127.0.0.1:8080")
        );
        assert_eq!(parse(""), None);
        assert_eq!(parse("https://"), None);
        assert_eq!(parse("pas une adresse"), None);
    }
}
