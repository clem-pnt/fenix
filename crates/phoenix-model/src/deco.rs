use gpui::SharedString;

pub fn url(d: &serde_json::Value) -> Option<SharedString> {
    let asset = d.get("asset")?.as_str().filter(|a| !a.is_empty())?;
    Some(
        match d
            .get("sku_id")
            .and_then(|s| s.as_str())
            .filter(|s| !s.is_empty())
        {
            Some(sku) => format!(
                "{}/media/v1/collectibles-shop/{sku}/static?asset={asset}",
                phoenix_api::instance::base()
            )
            .into(),
            None => format!(
                "{}/avatar-decoration-presets/{asset}.png?size=96&passthrough=false",
                phoenix_api::instance::base()
            )
            .into(),
        },
    )
}
