use serde_json::{Value, json};

pub const EQUAL: i64 = 1;
pub const NOT_EQUAL: i64 = 2;
pub const LESS_THAN: i64 = 3;
pub const GREATER_THAN: i64 = 4;

pub const APPLICATION: &str = "application";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rule {
    pub field: &'static str,
    pub title: &'static str,
    pub game: Option<&'static str>,
    pub text: &'static str,
    pub flag: bool,
    pub op: i64,
}

const fn count(field: &'static str, title: &'static str, text: &'static str) -> Rule {
    Rule {
        field,
        title,
        game: None,
        text,
        flag: false,
        op: GREATER_THAN,
    }
}

const fn flag(field: &'static str, title: &'static str, text: &'static str) -> Rule {
    Rule {
        field,
        title,
        game: None,
        text,
        flag: true,
        op: EQUAL,
    }
}

const AGE: Rule = count("created_at", "gs.link.age_title", "gs.link.age_hook");

const BLUESKY: [Rule; 3] = [
    AGE,
    count(
        "followers_count",
        "gs.link.followers_title",
        "gs.link.followers_hook",
    ),
    count(
        "statuses_count",
        "gs.link.posts_title",
        "gs.link.bsky_posts_hook",
    ),
];
const LETTERBOXD: [Rule; 2] = [
    count("watches", "gs.link.watches_title", "gs.link.watches_hook"),
    count(
        "films_in_diary_this_year",
        "gs.link.diary_title",
        "gs.link.diary_hook",
    ),
];
const STEAM: [Rule; 4] = [
    AGE,
    count("game_count", "gs.link.games_title", "gs.link.games_hook"),
    Rule {
        game: Some("gs.link.dota_name"),
        ..count(
            "item_count_dota2",
            "gs.link.items_title",
            "gs.link.dota_hook",
        )
    },
    Rule {
        game: Some("gs.link.tf2_name"),
        ..count("item_count_tf2", "gs.link.items_title", "gs.link.tf2_hook")
    },
];
const TWITTER: [Rule; 4] = [
    AGE,
    count(
        "followers_count",
        "gs.link.tw_followers_title",
        "gs.link.followers_hook",
    ),
    count(
        "statuses_count",
        "gs.link.tw_posts_title",
        "gs.link.tw_posts_hook",
    ),
    flag(
        "verified",
        "gs.link.verified_title",
        "gs.link.verified_desc",
    ),
];
const REDDIT: [Rule; 4] = [
    AGE,
    count("total_karma", "gs.link.karma_title", "gs.link.karma_hook"),
    flag("mod", "gs.link.mod_title", "gs.link.mod_desc"),
    flag("gold", "gs.link.gold_title", "gs.link.gold_desc"),
];
const PAYPAL: [Rule; 2] = [
    AGE,
    flag("verified", "gs.link.paypal_title", "gs.link.paypal_desc"),
];
const EBAY: [Rule; 5] = [
    AGE,
    count(
        "positive_feedback_percentage",
        "gs.link.positive_pct_title",
        "gs.link.positive_pct_hook",
    ),
    count(
        "unique_positive_feedback_count",
        "gs.link.positive_title",
        "gs.link.positive_hook",
    ),
    Rule {
        op: LESS_THAN,
        ..count(
            "unique_negative_feedback_count",
            "gs.link.negative_title",
            "gs.link.negative_hook",
        )
    },
    flag(
        "top_rated_seller",
        "gs.link.top_seller_title",
        "gs.link.top_seller_desc",
    ),
];
const TIKTOK: [Rule; 4] = [
    flag(
        "verified",
        "gs.link.tt_verified_title",
        "gs.link.verified_desc",
    ),
    count(
        "follower_count",
        "gs.link.tt_followers_title",
        "gs.link.followers_hook",
    ),
    count(
        "following_count",
        "gs.link.following_title",
        "gs.link.following_hook",
    ),
    count("likes_count", "gs.link.likes_title", "gs.link.likes_hook"),
];

pub fn rules(kind: &str) -> &'static [Rule] {
    match kind {
        "steam" => &STEAM,
        "twitter" => &TWITTER,
        "reddit" => &REDDIT,
        "bluesky" => &BLUESKY,
        "letterboxd" => &LETTERBOXD,
        "paypal" => &PAYPAL,
        "ebay" => &EBAY,
        "tiktok" => &TIKTOK,
        _ => &[],
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppRule {
    pub field: String,
    pub name: String,
    pub description: String,
    pub flag: bool,
    pub op: i64,
}

pub fn app_rules(integration: &Value) -> Vec<AppRule> {
    integration
        .get("role_connections_metadata")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let kind = m.get("type").and_then(Value::as_i64)?;
            let op = match kind {
                1 | 5 => LESS_THAN,
                2 | 6 => GREATER_THAN,
                3 | 7 => EQUAL,
                4 | 8 => NOT_EQUAL,
                _ => return None,
            };
            let s = |k: &str| {
                m.get(k)
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned()
            };
            Some(AppRule {
                field: s("key"),
                name: s("name"),
                description: s("description"),
                flag: kind >= 7,
                op,
            })
        })
        .collect()
}

pub fn linkable_apps(integrations: &Value) -> Vec<Value> {
    integrations
        .as_array()
        .into_iter()
        .flatten()
        .filter(|i| {
            i.get("application")
                .and_then(|a| a.get("role_connections_verification_url"))
                .is_some_and(|u| !u.is_null())
        })
        .cloned()
        .collect()
}

pub fn integration_for<'a>(integrations: &'a Value, app: &str) -> Option<&'a Value> {
    integrations.as_array()?.iter().find(|i| {
        i.get("application")
            .and_then(|a| a.get("id"))
            .and_then(Value::as_str)
            == Some(app)
    })
}

pub fn min_for(op: i64) -> i64 {
    i64::from(op == GREATER_THAN)
}

pub fn shown(stored: Option<&str>, op: i64) -> i64 {
    let n = stored
        .and_then(|v| v.trim().parse::<f64>().ok())
        .unwrap_or(0.)
        .round() as i64;
    match op {
        GREATER_THAN => (n + 1).max(1),
        LESS_THAN => (n - 1).max(0),
        _ => n,
    }
}

pub fn stored(shown: i64, op: i64) -> String {
    match op {
        GREATER_THAN => (shown - 1).max(0).to_string(),
        LESS_THAN => (shown + 1).max(1).to_string(),
        _ => shown.to_string(),
    }
}

fn split_key(key: &str) -> (&str, Option<&str>) {
    let (kind, app) = key.split_once(':').unwrap_or((key, ""));
    (kind, (!app.is_empty()).then_some(app))
}

fn same(v: &Value, key: &str, field: &str) -> bool {
    let (kind, app) = split_key(key);
    v.get("connection_type").and_then(Value::as_str) == Some(kind)
        && v.get("application_id").and_then(Value::as_str) == app
        && v.get("connection_metadata_field").and_then(Value::as_str) == Some(field)
}

pub fn rule_of<'a>(items: &'a [Value], key: &str, field: &str) -> Option<&'a Value> {
    items.iter().find(|v| same(v, key, field))
}

pub fn value_of(items: &[Value], key: &str, field: &str) -> Option<String> {
    rule_of(items, key, field)
        .and_then(|v| v.get("value"))
        .and_then(|v| {
            v.as_str()
                .map(str::to_owned)
                .or_else(|| v.as_i64().map(|n| n.to_string()))
        })
}

pub fn set_rule(
    items: &[Value],
    key: &str,
    field: &str,
    rule: Option<(i64, String)>,
) -> Vec<Value> {
    let mut out: Vec<Value> = items
        .iter()
        .filter(|v| !same(v, key, field))
        .cloned()
        .collect();
    if let Some((op, value)) = rule {
        let (kind, app) = split_key(key);
        let mut item = json!({ "connection_type": kind, "connection_metadata_field": field, "operator": op, "value": value });
        if let Some(a) = app {
            item["application_id"] = json!(a);
        }
        out.push(item);
    }
    out
}

pub fn input_key(key: &str, field: &str) -> String {
    format!("{key}:{field}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_round_trip_through_the_client_offsets() {
        assert_eq!(stored(5, GREATER_THAN), "4");
        assert_eq!(shown(Some("4"), GREATER_THAN), 5);
        assert_eq!(stored(0, GREATER_THAN), "0");
        assert_eq!(shown(None, GREATER_THAN), 1);
        assert_eq!(stored(3, LESS_THAN), "4");
        assert_eq!(shown(Some("4"), LESS_THAN), 3);
        assert_eq!(shown(None, LESS_THAN), 0);
        assert_eq!(stored(0, LESS_THAN), "1");
        assert_eq!(min_for(GREATER_THAN), 1);
        assert_eq!(min_for(LESS_THAN), 0);
    }

    #[test]
    fn platform_tables_follow_the_client() {
        assert_eq!(
            rules("steam").iter().map(|r| r.field).collect::<Vec<_>>(),
            [
                "created_at",
                "game_count",
                "item_count_dota2",
                "item_count_tf2"
            ]
        );
        assert_eq!(
            rules("tiktok")[0],
            flag(
                "verified",
                "gs.link.tt_verified_title",
                "gs.link.verified_desc"
            )
        );
        assert_eq!(rules("ebay")[3].op, LESS_THAN);
        assert!(rules("twitch").is_empty());
    }

    #[test]
    fn rules_are_added_replaced_and_removed() {
        let base = vec![json!({ "connection_type": "steam" })];
        let one = set_rule(
            &base,
            "steam:",
            "game_count",
            Some((GREATER_THAN, "9".into())),
        );
        assert_eq!(one.len(), 2);
        assert_eq!(value_of(&one, "steam:", "game_count").as_deref(), Some("9"));
        let two = set_rule(
            &one,
            "steam:",
            "game_count",
            Some((GREATER_THAN, "2".into())),
        );
        assert_eq!(two.len(), 2);
        assert_eq!(value_of(&two, "steam:", "game_count").as_deref(), Some("2"));
        assert_eq!(set_rule(&two, "steam:", "game_count", None), base);
        let app = set_rule(&[], "application:42", "level", Some((EQUAL, "1".into())));
        assert_eq!(
            app[0],
            json!({ "connection_type": "application", "application_id": "42", "connection_metadata_field": "level", "operator": 1, "value": "1" })
        );
    }

    #[test]
    fn app_metadata_maps_to_operators_like_the_client() {
        let i = json!({ "role_connections_metadata": [
            { "type": 2, "key": "level", "name": "Level", "description": "min" },
            { "type": 7, "key": "vip", "name": "VIP", "description": "" },
            { "type": 9, "key": "x", "name": "x", "description": "" }
        ] });
        let r = app_rules(&i);
        assert_eq!(r.len(), 2);
        assert_eq!((r[0].op, r[0].flag), (GREATER_THAN, false));
        assert_eq!((r[1].op, r[1].flag), (EQUAL, true));
        let ints = json!([{ "application": { "id": "1", "role_connections_verification_url": "https://x" } }, { "application": { "id": "2", "role_connections_verification_url": null } }, { "type": "twitch" }]);
        assert_eq!(linkable_apps(&ints).len(), 1);
        assert!(integration_for(&ints, "1").is_some());
    }
}
