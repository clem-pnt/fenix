use gpui::SharedString;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameHit {
    pub id: u64,
    pub name: SharedString,
    pub icon: Option<SharedString>,
    pub platforms: Vec<SharedString>,
}

pub const FILTER_GROUP: &str = "default";

pub fn path(q: &str) -> String {
    format!(
        "/games/autocomplete?q={}&filter_group={FILTER_GROUP}",
        crate::rest::discovery::encode(q)
    )
}

pub fn icon_url(id: u64, icon: &Value) -> Option<SharedString> {
    let hash = match icon.get("type").and_then(Value::as_str) {
        Some("hash") => icon.get("value").and_then(Value::as_str)?,
        _ => return None,
    };
    Some(
        format!(
            "{}/app-icons/{id}/{hash}.png?size=32",
            phoenix_api::instance::base()
        )
        .into(),
    )
}

pub fn parse(v: &Value) -> Vec<GameHit> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|g| {
            let id = match g.get("id")? {
                Value::String(s) => s.parse().ok()?,
                Value::Number(n) => n.as_u64()?,
                _ => return None,
            };
            let name: SharedString = g.get("name")?.as_str()?.to_owned().into();
            let icon = g.get("icon").and_then(|i| icon_url(id, i));
            let platforms = g
                .get("platform_availability")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(|p| SharedString::from(p.to_owned()))
                .collect();
            Some(GameHit {
                id,
                name,
                icon,
                platforms,
            })
        })
        .collect()
}
