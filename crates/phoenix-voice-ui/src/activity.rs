use gpui::SharedString;
use phoenix_model::Id;
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppInfo {
    pub name: Option<SharedString>,
    pub icon: Option<SharedString>,
    pub splash: Option<SharedString>,
    pub art: Option<SharedString>,
    pub steam: Option<SharedString>,
}

pub fn parse_public(app_id: u64, v: &Value) -> (Option<SharedString>, Option<SharedString>) {
    let name = v
        .get("name")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(|s| SharedString::from(s.to_owned()));
    let icon = v
        .get("icon")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(|h| {
            SharedString::from(format!(
                "{}/app-icons/{app_id}/{h}.png?size=32",
                phoenix_api::instance::base()
            ))
        });
    (name, icon)
}

pub fn parse_art(app_id: u64, v: &Value) -> Option<SharedString> {
    let h = v
        .get("icon")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())?;
    Some(
        format!(
            "{}/app-icons/{app_id}/{h}.png?size=160",
            phoenix_api::instance::base()
        )
        .into(),
    )
}

pub fn parse_steam(v: &Value) -> Option<SharedString> {
    let sku = v
        .get("third_party_skus")
        .and_then(Value::as_array)?
        .iter()
        .filter(|s| s.get("distributor").and_then(Value::as_str) == Some("steam"))
        .find_map(|s| {
            s.get("id")
                .or_else(|| s.get("sku"))
                .and_then(Value::as_str)
                .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
        })?;
    Some(format!("https://store.steampowered.com/app/{sku}").into())
}

pub fn parse_splash(app_id: u64, v: &Value) -> Option<SharedString> {
    let id = v
        .as_array()?
        .iter()
        .find(|a| a.get("name").and_then(Value::as_str) == Some("embedded_background"))?
        .get("id")?
        .as_str()?;
    (!id.is_empty()).then(|| {
        SharedString::from(format!(
            "{}/app-assets/{app_id}/{id}.png?size=1024",
            phoenix_api::instance::base()
        ))
    })
}

pub fn join_url(guild: Option<Id>, channel: Id) -> String {
    match guild {
        Some(g) => format!(
            "{}/channels/{}/{}",
            phoenix_api::instance::base(),
            g.0,
            channel.0
        ),
        None => format!(
            "{}/channels/@me/{}",
            phoenix_api::instance::base(),
            channel.0
        ),
    }
}

pub fn size_class(w: f32) -> u8 {
    if w > 400. {
        2
    } else if w > 300. {
        1
    } else {
        0
    }
}

pub fn summary_len(users: usize) -> (usize, Option<usize>) {
    if users <= 4 {
        (users, None)
    } else {
        (3, Some(users - 3))
    }
}

pub fn subheader(names: &[SharedString]) -> Option<SharedString> {
    let first = names.first()?;
    Some(match names.len() {
        1 => phoenix_i18n::t!("call.activity_playing_one", username = first),
        2 => phoenix_i18n::t!("call.activity_playing_two", username = first, count = 1),
        n => phoenix_i18n::t!(
            "call.activity_playing_many",
            username = first,
            count = n - 1
        ),
    })
}

pub fn badge_shown(width: f32) -> (bool, bool) {
    (width > 160., width > 220.)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn splash_uses_the_embedded_background_asset() {
        let v = json!([{ "id": "1", "name": "embedded_cover", "type": 1 }, { "id": "2", "name": "embedded_background", "type": 1 }]);
        assert_eq!(
            parse_splash(9, &v).as_deref(),
            Some("https://fenix.aragonite.fr/app-assets/9/2.png?size=1024")
        );
        assert_eq!(
            parse_splash(9, &json!([{ "id": "1", "name": "embedded_cover" }])),
            None
        );
    }

    #[test]
    fn public_app_gives_large_art_and_steam_store_link() {
        let v = serde_json::json!({"icon": "abc", "third_party_skus": [{"distributor": "gog", "id": "1"}, {"distributor": "steam", "id": "1091500", "sku": "1091500"}]});
        assert_eq!(
            super::parse_art(7, &v).as_deref(),
            Some("https://fenix.aragonite.fr/app-icons/7/abc.png?size=160")
        );
        assert_eq!(
            super::parse_steam(&v).as_deref(),
            Some("https://store.steampowered.com/app/1091500")
        );
        assert_eq!(
            super::parse_steam(
                &serde_json::json!({"third_party_skus": [{"distributor": "steam", "id": "x/y"}]})
            ),
            None
        );
    }

    #[test]
    fn public_app_gives_name_and_icon() {
        let (name, icon) = parse_public(5, &json!({ "id": "5", "name": "Poker", "icon": "ab" }));
        assert_eq!(name.as_deref(), Some("Poker"));
        assert_eq!(
            icon.as_deref(),
            Some("https://fenix.aragonite.fr/app-icons/5/ab.png?size=32")
        );
        assert_eq!(
            parse_public(5, &json!({ "name": "", "icon": null })),
            (None, None)
        );
    }

    #[test]
    fn join_opens_the_voice_channel_on_the_web_client() {
        assert_eq!(
            join_url(Some(Id(5)), Id(9)),
            "https://fenix.aragonite.fr/channels/5/9"
        );
        assert_eq!(
            join_url(None, Id(9)),
            "https://fenix.aragonite.fr/channels/@me/9"
        );
    }

    #[test]
    fn tile_sizes_follow_the_client_breakpoints() {
        assert_eq!(size_class(401.), 2);
        assert_eq!(size_class(400.), 1);
        assert_eq!(size_class(301.), 1);
        assert_eq!(size_class(300.), 0);
        assert_eq!(summary_len(4), (4, None));
        assert_eq!(summary_len(6), (3, Some(3)));
        assert_eq!(badge_shown(160.), (false, false));
        assert_eq!(badge_shown(200.), (true, false));
        assert_eq!(badge_shown(221.), (true, true));
    }
}
