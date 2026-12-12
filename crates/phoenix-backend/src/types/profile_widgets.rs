use gpui::SharedString;
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct WidgetItem {
    pub name: SharedString,
    pub value: SharedString,
    pub image: Option<SharedString>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppWidget {
    pub app_id: u64,
    pub name: SharedString,
    pub icon: Option<SharedString>,
    pub title: SharedString,
    pub subtitle: SharedString,
    pub hero: Option<SharedString>,
    pub items: Vec<WidgetItem>,
    pub contained: bool,
    pub progress: Option<(f32, WidgetItem)>,
    pub mini_stat: SharedString,
    pub mini_hero: Option<SharedString>,
    pub order: usize,
}

pub fn app_ids(profile_widgets: &[Value]) -> Vec<(usize, u64)> {
    profile_widgets
        .iter()
        .enumerate()
        .filter_map(|(order, w)| {
            let d = w.get("data")?;
            (d.get("type")?.as_str()? == "application").then_some(())?;
            Some((order, d.get("application_id")?.as_str()?.parse().ok()?))
        })
        .collect()
}

pub fn identity_data(identities: &Value, app: u64) -> Vec<(String, String)> {
    let id = app.to_string();
    identities
        .get("identities")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|i| i.get("application_id").and_then(Value::as_str) == Some(id.as_str()))
        .filter_map(|i| i.pointer("/profile/data/dynamic")?.as_array().cloned())
        .flatten()
        .filter_map(|d| {
            let v = match d.get("value")? {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                _ => return None,
            };
            Some((d.get("name")?.as_str()?.to_owned(), v))
        })
        .collect()
}

pub fn asset_url(app: u64, cfg: &Value, key: &str, size: u32) -> Option<SharedString> {
    let a = cfg
        .get("resolved_assets")?
        .as_array()?
        .iter()
        .find(|a| a.get("key").and_then(Value::as_str) == Some(key))?;
    let id = a.get("asset_id")?.as_str()?;
    Some(
        format!(
            "{}/app-assets/{app}/{id}.png?size={size}",
            phoenix_api::instance::base()
        )
        .into(),
    )
}

pub fn resolve(
    app: u64,
    cfg: &Value,
    data: &[(String, String)],
    f: Option<&Value>,
    size: u32,
) -> Option<SharedString> {
    let f = f?;
    let v = f.get("value").and_then(Value::as_str);
    let out = match f.get("value_type").and_then(Value::as_str) {
        Some("data") => v
            .and_then(|k| data.iter().find(|(n, _)| n == k))
            .map(|(_, v)| SharedString::from(v.clone())),
        Some("custom_string") => v.map(|s| SharedString::from(s.to_owned())),
        Some("application_asset") => v.and_then(|k| asset_url(app, cfg, k, size)),
        _ => None,
    };
    out.or_else(|| resolve(app, cfg, data, f.get("fallback"), size))
}

pub fn build(app: u64, configs: &Value, data: &[(String, String)]) -> Option<AppWidget> {
    let cfgs = configs.as_array()?;
    let cfg = cfgs
        .iter()
        .find(|c| c.get("status").and_then(Value::as_str) == Some("published"))
        .or(cfgs.first())?;
    let field = |surface: &str, comp: &str, name: &str, size: u32| {
        resolve(
            app,
            cfg,
            data,
            cfg.pointer(&format!(
                "/surfaces/{surface}/components/{comp}/fields/{name}"
            )),
            size,
        )
    };
    let mut items: Vec<(u32, WidgetItem)> = cfg
        .pointer("/surfaces/widget_bottom/components")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(k, _)| {
            let n: u32 = k.strip_prefix("item_")?.parse().ok()?;
            Some((
                n,
                WidgetItem {
                    name: field("widget_bottom", k, "name", 128).unwrap_or_default(),
                    value: field("widget_bottom", k, "description", 128).unwrap_or_default(),
                    image: field("widget_bottom", k, "image", 128),
                },
            ))
        })
        .collect();
    items.sort_by_key(|(n, _)| *n);
    let appl = cfg.get("application");
    let name = appl
        .and_then(|a| a.get("name"))
        .or(cfg.get("display_name"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let icon = appl.and_then(|a| a.get("icon")?.as_str()).map(|h| {
        SharedString::from(format!(
            "{}/app-icons/{app}/{h}.png?size=32",
            phoenix_api::instance::base()
        ))
    });
    Some(AppWidget {
        app_id: app,
        name: name.into(),
        icon,
        title: field("widget_top", "title", "text", 0).unwrap_or_default(),
        subtitle: field("widget_top", "subtitle_1", "text", 0).unwrap_or_default(),
        hero: field("widget_top", "hero_image", "image", 512)
            .or_else(|| field("widget_top", "contained_image", "image", 512)),
        contained: cfg
            .pointer("/surfaces/widget_top/components/contained_image")
            .is_some(),
        progress: cfg
            .pointer("/surfaces/widget_bottom/components/progress")
            .map(|_| {
                let v = field("widget_bottom", "progress", "current", 0)
                    .and_then(|v| v.trim_end_matches('%').trim().parse::<f32>().ok())
                    .unwrap_or(0.);
                let pct = if v <= 1. { v * 100. } else { v };
                (
                    pct.clamp(0., 100.),
                    WidgetItem {
                        name: field("widget_bottom", "objective", "name", 128).unwrap_or_default(),
                        value: field("widget_bottom", "objective", "description", 128)
                            .unwrap_or_default(),
                        image: field("widget_bottom", "objective", "image", 128),
                    },
                )
            }),
        mini_stat: field("mini_profile", "stat", "text", 0).unwrap_or_default(),
        mini_hero: field("mini_profile", "hero_image", "image", 256),
        items: items.into_iter().map(|(_, i)| i).collect(),
        order: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn builds_card_from_config_and_identity() {
        let widgets = vec![
            json!({"data": {"type": "application", "application_id": "42"}}),
            json!({"data": {"type": "favorite_games"}}),
        ];
        assert_eq!(app_ids(&widgets), vec![(0, 42)]);
        let ident = json!({"identities": [{"application_id": "42", "profile": {"data": {"dynamic": [
            {"type": 1, "name": "title", "value": "Hello"}, {"type": 1, "name": "users", "value": "12"}]}}}]});
        let data = identity_data(&ident, 42);
        let cfg = json!([{"status": "published", "application": {"name": "Bot", "icon": "abc"},
            "resolved_assets": [{"key": "img", "asset_id": "7"}],
            "surfaces": {
                "widget_top": {"components": {"title": {"fields": {"text": {"value_type": "data", "value": "title"}}},
                    "subtitle_1": {"fields": {"text": {"value_type": "custom_string", "value": "Sub"}}},
                    "hero_image": {"fields": {"image": {"value_type": "application_asset", "value": "img"}}}}},
                "widget_bottom": {"components": {
                    "item_2": {"fields": {"name": {"value_type": "custom_string", "value": "B"}, "description": {"value_type": "data", "value": "nope", "fallback": {"value_type": "custom_string", "value": "-"}}}},
                    "item_1": {"fields": {"name": {"value_type": "custom_string", "value": "A"}, "description": {"value_type": "data", "value": "users"}}}}}}}]);
        let w = build(42, &cfg, &data).unwrap();
        assert_eq!(w.title, "Hello");
        assert_eq!(w.subtitle, "Sub");
        assert_eq!(w.name, "Bot");
        assert_eq!(
            w.hero.as_deref(),
            Some("https://fenix.aragonite.fr/app-assets/42/7.png?size=512")
        );
        assert_eq!(
            w.items
                .iter()
                .map(|i| (i.name.to_string(), i.value.to_string()))
                .collect::<Vec<_>>(),
            vec![("A".into(), "12".into()), ("B".into(), "-".into())]
        );
    }
}
