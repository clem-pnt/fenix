use gpui::SharedString;
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RecentGame {
    pub app_id: u64,
    pub name: SharedString,
    pub icon: Option<SharedString>,
    pub ended_at: i64,
    pub created: i64,
    pub first_time: bool,
    pub streak_days: Option<u64>,
}

pub fn apply_icons(games: &mut [RecentGame], apps: &Value) {
    for a in apps.as_array().into_iter().flatten() {
        let (Some(id), Some(icon)) = (
            a.get("id")
                .and_then(Value::as_str)
                .and_then(|s| s.parse::<u64>().ok()),
            a.get("icon").and_then(Value::as_str),
        ) else {
            continue;
        };
        for g in games.iter_mut().filter(|g| g.app_id == id) {
            g.icon = Some(
                format!(
                    "{}/app-icons/{id}/{icon}.png?size=128",
                    phoenix_api::instance::base()
                )
                .into(),
            );
        }
    }
}

pub fn parse_outbox(v: &Value) -> Vec<RecentGame> {
    v.get("entries")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let x = e.get("extra")?;
            (x.get("type")?.as_str()? == "played_game_extra").then_some(())?;
            let traits = e
                .get("traits")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let t = |n: u64| {
                traits
                    .iter()
                    .find(|t| t.get("type").and_then(Value::as_u64) == Some(n))
            };
            Some(RecentGame {
                app_id: x
                    .get("application_id")
                    .and_then(Value::as_str)
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0),
                name: x.get("game_name")?.as_str()?.to_owned().into(),
                icon: None,
                created: e
                    .get("id")
                    .and_then(Value::as_str)
                    .and_then(|s| s.parse().ok())
                    .map(crate::snowflake_time)
                    .unwrap_or(0),
                ended_at: e
                    .get("ended_at")
                    .and_then(Value::as_str)
                    .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
                    .map(|d| d.timestamp())
                    .unwrap_or(0),
                first_time: t(1)
                    .and_then(|t| t.get("first_time"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                streak_days: t(8)
                    .and_then(|t| t.get("streak_count_days"))
                    .and_then(Value::as_u64)
                    .filter(|d| *d >= 3),
            })
        })
        .collect()
}
