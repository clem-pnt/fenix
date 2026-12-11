use base64::Engine;
use serde_json::Value;

pub const HEADER: &str = "x-context-properties";

pub fn encode(pairs: &[(&str, Value)]) -> String {
    let fields: Vec<String> = pairs
        .iter()
        .filter(|(_, v)| !v.is_null())
        .map(|(k, v)| format!("{}:{}", Value::from(*k), v))
        .collect();
    base64::engine::general_purpose::STANDARD.encode(format!("{{{}}}", fields.join(",")))
}

pub fn header(pairs: &[(&str, Value)]) -> Vec<(&'static str, String)> {
    vec![(HEADER, encode(pairs))]
}

pub fn location(location: Option<&str>) -> Vec<(&'static str, String)> {
    header(&[("location", location.map_or(Value::Null, Value::from))])
}

pub fn route_location(route: &str) -> String {
    const NAMED: [(&str, &str); 3] = [
        ("/login", "Login"),
        ("/register", "Register"),
        ("/invite/", "Accept Invite Page"),
    ];
    NAMED
        .iter()
        .find(|(p, _)| route.starts_with(p))
        .map_or_else(|| route.to_owned(), |(_, n)| (*n).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn decode(s: &str) -> String {
        String::from_utf8(base64::engine::general_purpose::STANDARD.decode(s).unwrap()).unwrap()
    }

    #[test]
    fn matches_buffer_from_json_stringify() {
        assert_eq!(
            encode(&[("location", json!("Add Friend"))]),
            "eyJsb2NhdGlvbiI6IkFkZCBGcmllbmQifQ=="
        );
        assert_eq!(
            encode(&[("location", json!("poll_creation"))]),
            "eyJsb2NhdGlvbiI6InBvbGxfY3JlYXRpb24ifQ=="
        );
    }

    #[test]
    fn undefined_fields_are_dropped_like_json_stringify() {
        assert_eq!(location(None)[0], (HEADER, "e30=".to_owned()));
        let v = encode(&[
            ("location", json!("Invite Button Embed")),
            ("location_guild_id", json!("9")),
            ("location_channel_id", json!("7")),
            ("location_channel_type", json!(0)),
            ("invite_guild_scheduled_event_id", Value::Null),
        ]);
        assert_eq!(
            decode(&v),
            r#"{"location":"Invite Button Embed","location_guild_id":"9","location_channel_id":"7","location_channel_type":0}"#
        );
    }

    #[test]
    fn route_location_follows_the_router_names() {
        assert_eq!(route_location("/channels/@me/5"), "/channels/@me/5");
        assert_eq!(route_location("/login"), "Login");
    }
}
