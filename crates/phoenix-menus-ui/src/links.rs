pub const NITRO_SKU: &str = "521847234246082599";
pub const WISHLIST_ARTICLE: &str = "4403147417623#h_01K6DY1CJBBQHBFPETCDTJHE9B";
pub const SLASH_SUGGEST: &str = "slash-suggest";
pub const SPELLCHECK: &str = "spellcheck";
pub const SPELLCHECK_ARTICLE: &str = "360000877191";

pub fn support_article_url(article: &str) -> String {
    format!(
        "https://support.discord.com/hc/{}/articles/{article}",
        phoenix_i18n::locale().to_lowercase()
    )
}

pub fn wishlist_article_url() -> String {
    support_article_url(WISHLIST_ARTICLE)
}

pub fn spellcheck_article_url() -> String {
    support_article_url(SPELLCHECK_ARTICLE)
}

pub fn link_keys(url: &str) -> (&'static str, &'static str) {
    let (host, path) = url
        .split_once("://")
        .map(|(_, r)| r.split_once('/').map_or((r, ""), |(h, p)| (h, p)))
        .unwrap_or(("", url));
    let path = path
        .split(['?', '#'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let ext = path.rsplit_once('.').map(|(_, e)| e).unwrap_or_default();
    let image = ["png", "jpg", "jpeg", "webp", "avif", "bmp", "svg"].contains(&ext);
    let media = image || ["gif", "mp4", "webm", "mov"].contains(&ext);
    if host == "cdn.discordapp.com" && image {
        ("msg.copy_image_link", "msg.open_image_link")
    } else if media {
        ("viewer.copy_link", "msg.open_media_link")
    } else {
        ("menu.copy_link", "msg.open_link")
    }
}

pub fn contact_of(url: &str) -> Option<(&str, &str)> {
    let (scheme, rest) = url.split_once(':')?;
    let scheme = ["tel", "sms", "mailto"]
        .into_iter()
        .find(|s| s.eq_ignore_ascii_case(scheme))?;
    let addr = rest.split(['?', ';']).next().filter(|a| !a.is_empty())?;
    Some((scheme, addr))
}

pub fn quest_link(quest: u64) -> String {
    format!("https://discord.com/quests/{quest}")
}

pub fn sized(url: &str, size: u32) -> String {
    let (base, query) = url.split_once('?').unwrap_or((url, ""));
    let mut parts: Vec<String> = query
        .split('&')
        .filter(|p| !p.is_empty() && !p.starts_with("size="))
        .map(str::to_owned)
        .collect();
    parts.push(format!("size={size}"));
    format!("{base}?{}", parts.join("&"))
}

pub fn attachment_id(url: &str) -> Option<u64> {
    let path = url.split('?').next()?;
    let mut it = path.split('/').skip_while(|s| *s != "attachments");
    it.next()?;
    it.next()?;
    it.next()?.parse().ok()
}

pub fn file_name(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let last = path.rsplit('/').next().unwrap_or("");
    if last.is_empty() {
        "image.png".into()
    } else {
        last.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quest_share_link_matches_the_client() {
        assert_eq!(
            quest_link(1412491570820812933),
            "https://discord.com/quests/1412491570820812933"
        );
    }

    #[test]
    fn avatar_links_are_copied_at_1024() {
        assert_eq!(
            sized("https://cdn.discordapp.com/avatars/1/a.webp?size=80", 1024),
            "https://cdn.discordapp.com/avatars/1/a.webp?size=1024"
        );
        assert_eq!(
            sized("https://cdn.discordapp.com/avatars/1/a.png", 1024),
            "https://cdn.discordapp.com/avatars/1/a.png?size=1024"
        );
        assert_eq!(
            sized(
                "https://cdn.discordapp.com/banners/1/b.png?animated=true&size=600",
                1024
            ),
            "https://cdn.discordapp.com/banners/1/b.png?animated=true&size=1024"
        );
    }

    #[test]
    fn image_link_labels_follow_the_client() {
        assert_eq!(
            link_keys("https://cdn.discordapp.com/avatars/1/a.webp?size=128"),
            ("msg.copy_image_link", "msg.open_image_link")
        );
        assert_eq!(
            link_keys("https://cdn.discordapp.com/avatars/1/a_b.gif?size=128"),
            ("viewer.copy_link", "msg.open_media_link")
        );
        assert_eq!(
            link_keys("https://media.tenor.com/x.png"),
            ("viewer.copy_link", "msg.open_media_link")
        );
        assert_eq!(
            link_keys("https://discord.com/x"),
            ("menu.copy_link", "msg.open_link")
        );
        assert_eq!(
            contact_of("mailto:a@b.fr?subject=x"),
            Some(("mailto", "a@b.fr"))
        );
        assert_eq!(contact_of("tel:+33123;ext=2"), Some(("tel", "+33123")));
        assert_eq!(contact_of("https://discord.com"), None);
    }

    #[test]
    fn attachment_ids_and_names_come_from_the_cdn_path() {
        let u = "https://cdn.discordapp.com/attachments/1403447573389381652/1442000000000000000/shot.png?ex=1&is=2";
        assert_eq!(attachment_id(u), Some(1442000000000000000));
        assert_eq!(file_name(u), "shot.png");
        assert_eq!(attachment_id("https://media.tenor.com/x.gif"), None);
        assert_eq!(file_name("https://example.com/"), "image.png");
    }

    #[test]
    fn slash_suggestions_read_text_and_images_field_8() {
        let e = phoenix_backend::types::synced_map::ENTRIES
            .iter()
            .find(|e| e.id == SLASH_SUGGEST)
            .expect("entry");
        assert_eq!(e.path, &[6, 8]);
        assert_eq!(e.default, 1);
    }

    #[test]
    fn wishlist_writes_carry_the_sku() {
        let w = phoenix_api::rest::guard::GuardedWrite::wishlist_add_sku(NITRO_SKU);
        assert_eq!(w.body, Some(serde_json::json!({ "sku_id": NITRO_SKU })));
    }
}
