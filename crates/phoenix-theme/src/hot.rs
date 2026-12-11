#[cfg(any(feature = "hot-reload", test))]
use std::collections::HashMap;

#[cfg(any(feature = "hot-reload", test))]
#[derive(Default, Debug, PartialEq)]
pub struct Values {
    pub colors: HashMap<usize, u32>,
    pub sizes: HashMap<String, f32>,
}

#[cfg(any(feature = "hot-reload", test))]
fn parse_color(s: &str) -> Option<u32> {
    let h = s.trim().strip_prefix('#')?;
    let v = u32::from_str_radix(h, 16).ok()?;
    match h.len() {
        6 => Some((v << 8) | 0xFF),
        8 => Some(v),
        _ => None,
    }
}

#[cfg(any(feature = "hot-reload", test))]
pub fn parse(text: &str) -> Result<Values, String> {
    let root: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let mut out = Values::default();
    if let Some(colors) = root.get("colors").and_then(|v| v.as_object()) {
        for (name, v) in colors {
            let key = if name.starts_with("--") {
                name.clone()
            } else {
                format!("--{name}")
            };
            let i = super::generated::NAMES
                .iter()
                .position(|n| *n == key)
                .ok_or_else(|| format!("unknown color token {key}"))?;
            let c = v
                .as_str()
                .and_then(parse_color)
                .ok_or_else(|| format!("bad color for {key}: {v}"))?;
            out.colors.insert(i, c);
        }
    }
    if let Some(sizes) = root.get("sizes").and_then(|v| v.as_object()) {
        for (name, v) in sizes {
            let n = v
                .as_f64()
                .ok_or_else(|| format!("bad size for {name}: {v}"))?;
            out.sizes.insert(name.clone(), n as f32);
        }
    }
    Ok(out)
}

#[cfg(feature = "hot-reload")]
mod imp {
    use std::path::{Path, PathBuf};
    use std::sync::RwLock;
    use std::sync::atomic::{AtomicBool, Ordering};

    use futures::StreamExt;
    use gpui::App;

    use super::Values;

    static ACTIVE: AtomicBool = AtomicBool::new(false);
    static VALUES: RwLock<Option<Values>> = RwLock::new(None);

    pub fn color(i: usize) -> Option<u32> {
        if !ACTIVE.load(Ordering::Relaxed) {
            return None;
        }
        VALUES.read().ok()?.as_ref()?.colors.get(&i).copied()
    }

    pub fn size(key: &str, default: f32) -> f32 {
        if !ACTIVE.load(Ordering::Relaxed) {
            return default;
        }
        VALUES
            .read()
            .ok()
            .and_then(|v| v.as_ref()?.sizes.get(key).copied())
            .unwrap_or(default)
    }

    fn path() -> Option<PathBuf> {
        std::env::var_os("PHX_HOT_THEME")
            .map(PathBuf::from)
            .or_else(|| phoenix_base::paths::config_file("hot-theme.json"))
    }

    fn load(file: &Path) {
        let values = match std::fs::read_to_string(file) {
            Ok(text) => match super::parse(&text) {
                Ok(v) => v,
                Err(e) => {
                    tracing::warn!("hot theme {}: {e}", file.display());
                    return;
                }
            },
            Err(_) => Values::default(),
        };
        tracing::info!(
            "hot theme: {} colors, {} sizes",
            values.colors.len(),
            values.sizes.len()
        );
        let active = !values.colors.is_empty() || !values.sizes.is_empty();
        if let Ok(mut slot) = VALUES.write() {
            *slot = Some(values);
        }
        ACTIVE.store(active, Ordering::Relaxed);
        super::super::bump_style_generation();
    }

    pub fn watch(cx: &mut App) {
        let Some(file) = path() else { return };
        let Some(dir) = file.parent().map(Path::to_path_buf) else {
            return;
        };
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        load(&file);
        let name = file.file_name().map(ToOwned::to_owned);
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<()>();
        let watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if let Ok(ev) = res
                && matches!(
                    ev.kind,
                    notify::EventKind::Create(_)
                        | notify::EventKind::Modify(_)
                        | notify::EventKind::Remove(_)
                )
                && ev.paths.iter().any(|p| p.file_name() == name.as_deref())
            {
                let _ = tx.unbounded_send(());
            }
        });
        let Ok(mut watcher) = watcher else { return };
        if notify::Watcher::watch(&mut watcher, &dir, notify::RecursiveMode::NonRecursive).is_err()
        {
            return;
        }
        cx.spawn(async move |cx| {
            let _watcher = watcher;
            while rx.next().await.is_some() {
                while rx.try_recv().is_ok() {}
                load(&file);
                cx.update(|cx| cx.refresh_windows());
            }
        })
        .detach();
    }
}

#[cfg(not(feature = "hot-reload"))]
mod imp {
    #[inline(always)]
    pub fn color(_: usize) -> Option<u32> {
        None
    }

    #[inline(always)]
    pub fn size(_: &str, default: f32) -> f32 {
        default
    }

    #[inline(always)]
    pub fn watch(_: &mut gpui::App) {}
}

pub use imp::{color, size, watch};

#[cfg(test)]
mod tests {
    use super::super::generated::idx;
    use super::*;

    #[test]
    fn hot_theme_file_maps_token_names_and_sizes() {
        let v = parse(r##"{"colors": {"--background-brand": "#112233", "text-default": "#11223344"}, "sizes": {"space.md": 18}}"##).unwrap();
        assert_eq!(v.colors[&idx::BACKGROUND_BRAND], 0x112233FF);
        assert_eq!(v.colors[&idx::TEXT_DEFAULT], 0x11223344);
        assert_eq!(v.sizes["space.md"], 18.);
        assert!(parse(r##"{"colors": {"--nope": "#000000"}}"##).is_err());
        assert!(parse(r#"{"colors": {"--background-brand": "red"}}"#).is_err());
        assert_eq!(parse("{}").unwrap(), Values::default());
    }
}
