use gpui::SharedString;
use phoenix_backend::types::commands::SlashCommand;
use serde_json::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct LauncherApp {
    pub id: u64,
    pub name: SharedString,
    pub description: SharedString,
    pub icon: Option<SharedString>,
    pub cover: Option<SharedString>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Collection {
    pub title: SharedString,
    pub cards: bool,
    pub apps: Vec<LauncherApp>,
}

pub fn parse(v: &Value) -> Vec<Collection> {
    let mut cols: Vec<(i64, Collection)> = v
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            let mut items: Vec<(i64, LauncherApp)> = c
                .get("application_directory_collection_items")?
                .as_array()?
                .iter()
                .filter_map(|i| {
                    let a = i.get("application")?;
                    let id: u64 = a.get("id")?.as_str()?.parse().ok()?;
                    let s = |k: &str| a.get(k).and_then(Value::as_str).filter(|s| !s.is_empty());
                    let asset = |h: &str, size: u32| {
                        SharedString::from(format!(
                            "{}/app-icons/{id}/{h}.png?size={size}",
                            phoenix_api::instance::base()
                        ))
                    };
                    Some((
                        i.get("position").and_then(Value::as_i64).unwrap_or(0),
                        LauncherApp {
                            id,
                            name: s("name").unwrap_or_default().to_owned().into(),
                            description: s("description")
                                .unwrap_or_default()
                                .lines()
                                .next()
                                .unwrap_or_default()
                                .to_owned()
                                .into(),
                            icon: s("icon").map(|h| asset(h, 160)),
                            cover: s("cover_image").map(|h| asset(h, 512)),
                        },
                    ))
                })
                .collect();
            items.sort_by_key(|(p, _)| *p);
            let title = c.get("title").and_then(Value::as_str)?.to_owned();
            Some((
                c.get("position").and_then(Value::as_i64).unwrap_or(0),
                Collection {
                    title: title.into(),
                    cards: c.get("type").and_then(Value::as_u64) == Some(5),
                    apps: items.into_iter().map(|(_, a)| a).collect(),
                },
            ))
        })
        .filter(|(_, c)| !c.apps.is_empty())
        .collect();
    cols.sort_by_key(|(p, _)| *p);
    cols.into_iter().map(|(_, c)| c).collect()
}

pub fn parse_shelf(v: &Value, title: SharedString) -> Option<Collection> {
    let apps: std::collections::HashMap<&str, &Value> = v
        .get("applications")?
        .as_array()?
        .iter()
        .filter_map(|a| Some((a.get("id")?.as_str()?, a)))
        .collect();
    let assets = v.get("assets");
    let mut items: Vec<(i64, LauncherApp)> = v
        .get("activities")?
        .as_array()?
        .iter()
        .filter_map(|act| {
            let sid = act.get("application_id")?.as_str()?;
            let a = apps.get(sid)?;
            let id: u64 = sid.parse().ok()?;
            let s = |k: &str| a.get(k).and_then(Value::as_str).filter(|s| !s.is_empty());
            let cover = assets
                .and_then(|m| m.get(sid))
                .and_then(Value::as_array)
                .and_then(|l| {
                    l.iter()
                        .find(|x| x.get("name").and_then(Value::as_str) == Some("embedded_cover"))
                })
                .and_then(|x| x.get("id")?.as_str())
                .map(|asset| {
                    SharedString::from(format!(
                        "{}/app-assets/{id}/{asset}.png?size=512",
                        phoenix_api::instance::base()
                    ))
                })
                .or_else(|| {
                    s("cover_image").map(|h| {
                        format!(
                            "{}/app-icons/{id}/{h}.png?size=512",
                            phoenix_api::instance::base()
                        )
                        .into()
                    })
                });
            Some((
                act.get("shelf_rank")
                    .and_then(Value::as_i64)
                    .unwrap_or(i64::MAX),
                LauncherApp {
                    id,
                    name: s("name").unwrap_or_default().to_owned().into(),
                    description: s("description")
                        .unwrap_or_default()
                        .lines()
                        .next()
                        .unwrap_or_default()
                        .to_owned()
                        .into(),
                    icon: s("icon").map(|h| {
                        format!(
                            "{}/app-icons/{id}/{h}.png?size=160",
                            phoenix_api::instance::base()
                        )
                        .into()
                    }),
                    cover,
                },
            ))
        })
        .collect();
    items.sort_by_key(|(r, _)| *r);
    (!items.is_empty()).then(|| Collection {
        title,
        cards: true,
        apps: items.into_iter().map(|(_, a)| a).collect(),
    })
}

pub fn activity_url(app_id: u64) -> String {
    format!("https://discord.com/application-directory/{app_id}")
}

pub fn search(cols: &[Collection], q: &str) -> Vec<LauncherApp> {
    let q = q.trim().to_lowercase();
    let mut seen = std::collections::HashSet::new();
    cols.iter()
        .flat_map(|c| &c.apps)
        .filter(|a| a.name.to_lowercase().contains(&q) && seen.insert(a.id))
        .cloned()
        .collect()
}

pub fn search_commands(cmds: &[SlashCommand], q: &str) -> Vec<SlashCommand> {
    let q = q.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let mut hits: Vec<(u8, SlashCommand)> = cmds
        .iter()
        .filter_map(|c| {
            let name = c.name.to_lowercase();
            let rank = if name == q {
                0
            } else if name.starts_with(&q) {
                1
            } else if name.contains(&q) {
                2
            } else if c.app_name.to_lowercase().contains(&q)
                || c.description.to_lowercase().contains(&q)
            {
                3
            } else {
                return None;
            };
            Some((rank, c.clone()))
        })
        .collect();
    hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name.cmp(&b.1.name)));
    hits.truncate(25);
    hits.into_iter().map(|(_, c)| c).collect()
}

pub fn recents(ids: &[u64], cols: &[Collection], cmds: &[SlashCommand]) -> Vec<LauncherApp> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for &id in ids {
        if !seen.insert(id) {
            continue;
        }
        if let Some(a) = cols.iter().flat_map(|c| &c.apps).find(|a| a.id == id) {
            out.push(a.clone());
            continue;
        }
        let id_str = id.to_string();
        if let Some(cmd) = cmds
            .iter()
            .find(|c| c.raw.get("application_id").and_then(Value::as_str) == Some(id_str.as_str()))
        {
            out.push(LauncherApp {
                id,
                name: cmd.app_name.clone().into(),
                description: SharedString::default(),
                icon: cmd.app_icon.clone().map(Into::into),
                cover: None,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, name: &str, pos: i64) -> Value {
        serde_json::json!({"position": pos, "application": {"id": id, "name": name, "description": format!("{name} desc\nmore"), "icon": "ab", "cover_image": "cd"}})
    }

    #[test]
    fn orders_collections_and_items_by_position() {
        let v = serde_json::json!([
            {"title": "Puzzle Games", "type": 4, "position": 2, "application_directory_collection_items": [item("3", "Hex", 3), item("4", "Wheel", 1), item("5", "Griddle", 1)]},
            {"title": "Promoted", "type": 5, "position": 1, "application_directory_collection_items": [item("1", "Farm", 3), item("2", "Wordle", 1)]},
            {"title": "Empty", "type": 4, "position": 0, "application_directory_collection_items": []},
        ]);
        let cols = parse(&v);
        assert_eq!(cols.len(), 2);
        assert_eq!(cols[0].title.as_ref(), "Promoted");
        assert!(cols[0].cards && !cols[1].cards);
        let names: Vec<&str> = cols[1].apps.iter().map(|a| a.name.as_ref()).collect();
        assert_eq!(names, ["Wheel", "Griddle", "Hex"]);
        assert_eq!(cols[0].apps[0].description.as_ref(), "Wordle desc");
        assert_eq!(
            cols[0].apps[0].icon.as_deref(),
            Some("https://fenix.aragonite.fr/app-icons/2/ab.png?size=160")
        );
    }

    #[test]
    fn shelf_orders_by_rank_and_uses_the_embedded_cover() {
        let v = serde_json::json!({
            "activities": [{"application_id": "2", "shelf_rank": 5}, {"application_id": "1", "shelf_rank": 1}, {"application_id": "3", "shelf_rank": 2}],
            "applications": [
                {"id": "1", "name": "Watch Together", "description": "Watch videos\nsecond line", "icon": "ic", "cover_image": "cv"},
                {"id": "2", "name": "Chess", "description": ""}
            ],
            "assets": {"1": [{"id": "77", "name": "embedded_background"}, {"id": "88", "name": "embedded_cover"}]}
        });
        let col = parse_shelf(&v, "Activities".into()).unwrap();
        assert!(col.cards);
        let names: Vec<&str> = col.apps.iter().map(|a| a.name.as_ref()).collect();
        assert_eq!(names, ["Watch Together", "Chess"]);
        assert_eq!(col.apps[0].description.as_ref(), "Watch videos");
        assert_eq!(
            col.apps[0].cover.as_deref(),
            Some("https://fenix.aragonite.fr/app-assets/1/88.png?size=512")
        );
        assert_eq!(
            col.apps[0].icon.as_deref(),
            Some("https://fenix.aragonite.fr/app-icons/1/ic.png?size=160")
        );
        assert_eq!(col.apps[1].cover, None);
        assert!(
            parse_shelf(
                &serde_json::json!({"activities": [], "applications": []}),
                "A".into()
            )
            .is_none()
        );
        assert_eq!(
            activity_url(42),
            "https://discord.com/application-directory/42"
        );
    }

    #[test]
    fn search_dedups_across_collections() {
        let a = |id: u64, n: &str| LauncherApp {
            id,
            name: n.to_owned().into(),
            description: "".into(),
            icon: None,
            cover: None,
        };
        let cols = vec![
            Collection {
                title: "A".into(),
                cards: true,
                apps: vec![a(1, "Farm Merge Valley"), a(2, "Wordle")],
            },
            Collection {
                title: "B".into(),
                cards: false,
                apps: vec![a(1, "Farm Merge Valley"), a(3, "Mergest Kingdom")],
            },
        ];
        let hits: Vec<u64> = search(&cols, " MERGE ").iter().map(|a| a.id).collect();
        assert_eq!(hits, [1, 3]);
    }

    #[test]
    fn recents_resolves_directory_and_commands() {
        let a = |id: u64, n: &str| LauncherApp {
            id,
            name: n.to_owned().into(),
            description: "".into(),
            icon: None,
            cover: None,
        };
        let cols = vec![Collection {
            title: "A".into(),
            cards: true,
            apps: vec![a(10, "Wordle")],
        }];
        let cmds = vec![SlashCommand {
            name: "ping".into(),
            description: "Check latency".into(),
            app_name: "HelperBot".into(),
            app_icon: None,
            raw: serde_json::json!({"application_id": "20"}),
            ..Default::default()
        }];
        let r = recents(&[20, 10, 99, 20], &cols, &cmds);
        let ids: Vec<u64> = r.iter().map(|x| x.id).collect();
        assert_eq!(ids, [20, 10]);
        assert_eq!(r[0].name.as_ref(), "HelperBot");
    }

    #[test]
    fn search_commands_ranks_prefix_before_contains() {
        let cmd = |name: &str, desc: &str, app: &str| SlashCommand {
            name: name.into(),
            description: desc.into(),
            app_name: app.into(),
            app_icon: None,
            raw: Value::Null,
            ..Default::default()
        };
        let cmds = vec![
            cmd("superplay", "desc", "Music"),
            cmd("play", "start music", "Music"),
            cmd("queue", "play list", "Music"),
        ];
        let names: Vec<String> = search_commands(&cmds, "play")
            .into_iter()
            .map(|c| c.name)
            .collect();
        assert_eq!(names, ["play", "superplay", "queue"]);
    }
}
