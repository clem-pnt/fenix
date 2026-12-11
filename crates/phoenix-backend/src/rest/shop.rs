use serde_json::Value;

pub fn game_shop_ids(cfg: &Value) -> Vec<u64> {
    cfg.get("storefronts")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter(|s| {
                    s.get("collectibles_shop_navigation_enabled")
                        .and_then(Value::as_bool)
                        == Some(true)
                })
                .filter_map(|s| s.get("application_id")?.as_str()?.parse().ok())
                .collect()
        })
        .unwrap_or_default()
}
