use serde_json::Value;

pub fn resolve_path(code: &str) -> String {
    format!("/guilds/templates/{}", encode(code))
}

fn encode(q: &str) -> String {
    let mut out = String::new();
    for b in q.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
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
