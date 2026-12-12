use gpui::SharedString;
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WishItem {
    pub name: SharedString,
    pub image: Option<SharedString>,
    pub sku: SharedString,
    pub wishlist: SharedString,
    pub added_at: Option<i64>,
}

pub fn parse_ms(s: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|d| d.timestamp_millis())
}

pub fn acked_at(profile: &Value) -> Option<i64> {
    profile
        .pointer("/profile_read_state/sections/wishlist/acked_at")
        .and_then(Value::as_str)
        .and_then(parse_ms)
}

pub fn new_count(items: &[WishItem], acked: Option<i64>) -> usize {
    let Some(acked) = acked else { return 0 };
    items
        .iter()
        .filter(|it| it.added_at.is_some_and(|a| a > acked))
        .count()
}

pub fn first_id(profile: &Value) -> Option<String> {
    profile
        .get("wishlist_settings")?
        .as_object()?
        .keys()
        .next()
        .cloned()
}

fn str_at<'a>(v: &'a Value, paths: &[&str]) -> Option<&'a str> {
    paths.iter().find_map(|p| {
        v.pointer(p)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
    })
}

pub fn items(v: &Value) -> Vec<WishItem> {
    let wishlist: SharedString = v
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
        .into();
    v.get("wishlist_items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|it| {
            let name = str_at(it, &["/sku_name", "/sku/name"]).unwrap_or_default();
            let sku = str_at(it, &["/sku_id", "/sku/id"])?;
            let image = Some(SharedString::from(format!(
                "{}/media/v1/collectibles-shop/{sku}/static",
                phoenix_api::instance::base()
            )));
            let added_at = str_at(it, &["/added_at"]).and_then(parse_ms);
            Some(WishItem {
                name: name.to_owned().into(),
                image,
                sku: sku.to_owned().into(),
                wishlist: wishlist.clone(),
                added_at,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    #[test]
    fn reads_first_wishlist_id_and_items() {
        assert_eq!(
            super::first_id(&json!({"wishlist_settings": {"42": {}}})).as_deref(),
            Some("42")
        );
        let v = json!({"id": "9", "wishlist_items": [{"sku_id": "7", "sku_name": "Crown"}]});
        let it = &super::items(&v)[0];
        assert_eq!(
            (it.name.as_ref(), it.sku.as_ref(), it.wishlist.as_ref()),
            ("Crown", "7", "9")
        );
    }

    #[test]
    fn counts_items_added_after_the_wishlist_was_last_seen() {
        let p = json!({"profile_read_state": {"sections": {"wishlist": {"acked_at": "2026-11-20T10:00:00+00:00"}}}});
        let acked = super::acked_at(&p);
        assert!(acked.is_some());
        let v = json!({"id": "9", "wishlist_items": [
            {"sku_id": "1", "added_at": "2026-11-19T10:00:00+00:00"},
            {"sku_id": "2", "added_at": "2026-11-21T10:00:00+00:00"},
            {"sku_id": "3", "added_at": "2026-11-22T10:00:00.123000+00:00"},
            {"sku_id": "4"}
        ]});
        let items = super::items(&v);
        assert_eq!(super::new_count(&items, acked), 2);
        assert_eq!(super::new_count(&items, None), 0);
    }
}
