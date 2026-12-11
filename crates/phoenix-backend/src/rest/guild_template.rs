use serde_json::Value;

pub fn resolve_path(code: &str) -> String {
    format!("/guilds/templates/{}", crate::rest::discovery::encode(code))
}

pub fn accept_body(name: &str, icon: Option<&str>) -> Value {
    serde_json::json!({ "name": name.trim(), "icon": icon })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accept_request_matches_module_584265() {
        assert_eq!(resolve_path("ab c"), "/guilds/templates/ab%20c");
        assert_eq!(
            accept_body(" Mine ", None),
            serde_json::json!({ "name": "Mine", "icon": null })
        );
        assert_eq!(
            accept_body("Mine", Some("data:image/png;base64,AA"))["icon"],
            "data:image/png;base64,AA"
        );
    }
}
