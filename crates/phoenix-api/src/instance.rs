//! Address of the self-hosted instance used by the client.

use std::sync::RwLock;

pub const ENV: &str = "FENIX_INSTANCE";

/// File in the config directory holding the last instance signed in to.
const SAVED: &str = "instance";

/// Instance used until the user picks another one on the login screen.
pub const DEFAULT: &str = "https://fenix.aragonite.fr";

static INSTANCE: RwLock<Option<String>> = RwLock::new(None);

fn normalize(url: &str) -> Option<String> {
    let url = url.trim().trim_end_matches('/');
    let url = url.strip_suffix("/api/v9").unwrap_or(url);
    (url.starts_with("https://") || url.starts_with("http://")).then(|| url.to_owned())
}

pub fn base() -> String {
    if let Some(value) = INSTANCE.read().unwrap_or_else(|e| e.into_inner()).as_ref() {
        return value.clone();
    }
    INSTANCE
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(|| {
            std::env::var(ENV)
                .ok()
                .and_then(|s| parse(&s))
                .or_else(|| {
                    if crate::paths::is_sandboxed() {
                        return None;
                    }
                    let saved =
                        std::fs::read_to_string(crate::paths::config_dir()?.join(SAVED)).ok()?;
                    parse(&saved)
                })
                .unwrap_or_else(|| DEFAULT.to_owned())
        })
        .clone()
}

/// Accepts `chat.example.org`, `http://127.0.0.1:8080/` or a full URL; bare hosts get `https://`.
pub fn parse(input: &str) -> Option<String> {
    let t = input.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("discord") {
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

pub fn set(url: &str) -> Result<(), String> {
    let wanted = parse(url).ok_or_else(|| format!("invalid instance address: {url}"))?;
    *INSTANCE.write().unwrap_or_else(|e| e.into_inner()) = Some(wanted);
    Ok(())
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
    let value = base();
    let _ = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&path, value));
}

pub fn api_base() -> String {
    format!("{}/api/v9", base())
}

pub fn gateway_url() -> String {
    format!(
        "{}/gateway",
        base()
            .replacen("https://", "wss://", 1)
            .replacen("http://", "ws://", 1)
    )
}

pub fn origin() -> String {
    base()
}

/// Host of the instance (`fenix.aragonite.fr`, `127.0.0.1:8080`), used to keep its secrets apart.
pub fn host() -> Option<String> {
    let b = base();
    let rest = b.split_once("://").map_or(b.as_str(), |(_, r)| r);
    Some(rest.split('/').next().unwrap_or(rest).to_ascii_lowercase())
}

/// Interface artwork served by the instance (`<base>/assets/<file>`).
pub fn asset(file: &str) -> String {
    format!("{}/assets/{}", base(), file.trim_start_matches('/'))
}

pub fn invite_url(code: &str) -> String {
    format!("{}/invite/{code}", base())
}

/// The instance's invite prefix as it appears in text (`fenix.aragonite.fr/invite/`).
pub fn invite_prefix() -> String {
    let base = base();
    format!(
        "{}/invite/",
        base.split_once("://")
            .map_or(base.as_str(), |(_, rest)| rest)
    )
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
