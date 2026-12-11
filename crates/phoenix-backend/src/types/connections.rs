use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkedAccount {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub verified: bool,
    pub visibility: u8,
    pub show_activity: bool,
    pub friend_sync: bool,
    pub metadata_visibility: u8,
}

pub fn parse(v: &Value) -> Vec<LinkedAccount> {
    let s = |o: &Value, k: &str| {
        o.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let b = |o: &Value, k: &str| o.get(k).and_then(Value::as_bool).unwrap_or(false);
    let u = |o: &Value, k: &str| o.get(k).and_then(Value::as_u64).unwrap_or(0) as u8;
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|o| {
            let kind = s(o, "type");
            let name = s(o, "name");
            if kind.is_empty() && name.is_empty() {
                return None;
            }
            Some(LinkedAccount {
                id: s(o, "id"),
                kind,
                name,
                verified: b(o, "verified"),
                visibility: u(o, "visibility"),
                show_activity: b(o, "show_activity"),
                friend_sync: b(o, "friend_sync"),
                metadata_visibility: u(o, "metadata_visibility"),
            })
        })
        .collect()
}
