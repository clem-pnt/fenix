pub mod art;
pub mod clan_badges;
pub use phoenix_base::discord_cache as cache;
pub use phoenix_base::discord_cache::discord_caches;
mod embedded;
pub mod emoji_sprite;
pub mod lottie_icons;
mod names;

use std::collections::HashMap;

use gpui::SharedString;

pub use names::MAP as NAMES;

thread_local! {
    static PATHS: std::cell::RefCell<HashMap<Box<str>, SharedString>> = std::cell::RefCell::new(HashMap::new());
}

pub fn path(name: &str) -> SharedString {
    PATHS.with(|m| {
        if let Some(p) = m.borrow().get(name) {
            return p.clone();
        }
        let p: SharedString = format!("icons/{name}.svg").into();
        m.borrow_mut().insert(name.into(), p.clone());
        p
    })
}

pub fn lookup(asset_path: &str) -> Option<&'static [u8]> {
    let name = asset_path.strip_prefix("icons/")?.strip_suffix(".svg")?;
    let index = embedded::ICONS
        .binary_search_by_key(&name, |(key, _)| *key)
        .ok()?;
    Some(embedded::ICONS[index].1)
}

pub fn init() {
    let Some(cache) = phoenix_base::paths::cache_dir() else {
        return;
    };
    let dir = cache.join("icons");
    std::thread::Builder::new()
        .name("asset-cache".into())
        .spawn(move || {
            art::init(&dir);
            lottie_icons::init(&dir);
            emoji_sprite::init(&dir);
            clan_badges::init(&dir);
        })
        .ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mapped_icon_is_embedded_and_parseable() {
        for (name, _) in NAMES {
            let bytes = lookup(&path(name)).unwrap_or_else(|| panic!("missing icon: {name}"));
            let tree = usvg::Tree::from_data(bytes, &usvg::Options::default())
                .unwrap_or_else(|err| panic!("invalid SVG for {name}: {err}"));
            assert!(!tree.root().children().is_empty(), "empty icon: {name}");
        }
    }
}
