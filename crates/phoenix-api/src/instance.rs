//! Which network the client talks to: Discord (default) or a self-hosted Fenix instance.
//!
//! The choice is made once per process, before the first client is built: from `FENIX_INSTANCE`
//! (e.g. `https://fenix.aragonite.fr` or `http://127.0.0.1:8080`) or from [`set`].

use std::sync::OnceLock;

pub const ENV: &str = "FENIX_INSTANCE";

static INSTANCE: OnceLock<Option<String>> = OnceLock::new();

fn normalize(url: &str) -> Option<String> {
    let url = url.trim().trim_end_matches('/');
    let url = url.strip_suffix("/api/v9").unwrap_or(url);
    (url.starts_with("https://") || url.starts_with("http://")).then(|| url.to_owned())
}

/// Base URL of the Fenix instance, or `None` when talking to Discord.
pub fn base() -> Option<&'static str> {
    INSTANCE.get_or_init(|| std::env::var(ENV).ok().as_deref().and_then(normalize)).as_deref()
}

/// Picks the instance for this process. Fails once the choice has been made (by an earlier call or
/// by the first client reading it).
pub fn set(url: Option<&str>) -> Result<(), String> {
    let wanted = match url {
        Some(u) => Some(normalize(u).ok_or_else(|| format!("not an http(s) URL: {u}"))?),
        None => None,
    };
    INSTANCE.set(wanted.clone()).or_else(|_| if base().map(str::to_owned) == wanted { Ok(()) } else { Err("the network was already chosen for this session".into()) })
}

pub fn is_fenix() -> bool {
    base().is_some()
}

pub fn api_base() -> String {
    base().map_or_else(|| crate::rest::API_BASE.to_owned(), |b| format!("{b}/api/v9"))
}

pub fn gateway_url() -> String {
    base().map_or_else(|| crate::gateway::GATEWAY_URL.to_owned(), |b| format!("{}/gateway", b.replacen("https://", "wss://", 1).replacen("http://", "ws://", 1)))
}

/// Origin the client claims in `Origin` and `Referer`.
pub fn origin() -> String {
    base().unwrap_or("https://discord.com").to_owned()
}

/// Host of the instance (`fenix.aragonite.fr`, `127.0.0.1:8080`), used to keep its secrets apart.
pub fn host() -> Option<String> {
    let b = base()?;
    let rest = b.split_once("://").map_or(b, |(_, r)| r);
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
    use super::normalize;

    #[test]
    fn urls_are_normalized() {
        assert_eq!(normalize("https://fenix.aragonite.fr/").as_deref(), Some("https://fenix.aragonite.fr"));
        assert_eq!(normalize(" http://127.0.0.1:8080/api/v9 ").as_deref(), Some("http://127.0.0.1:8080"));
        assert_eq!(normalize("fenix.aragonite.fr"), None);
    }
}
