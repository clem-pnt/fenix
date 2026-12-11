use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AuthorizedApp {
    pub token_id: u64,
    pub app_id: u64,
    pub name: String,
    pub icon: Option<String>,
    pub description: String,
    pub terms: bool,
    pub privacy: bool,
    pub scopes: Vec<String>,
    pub flags: u64,
}

pub fn deauth_request(token_id: u64) -> (&'static str, String) {
    ("DELETE", format!("/oauth2/tokens/{token_id}"))
}

pub fn parse(v: &Value) -> Vec<AuthorizedApp> {
    let id = |v: Option<&Value>| {
        v.and_then(Value::as_str)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0u64)
    };
    let s = |v: Option<&Value>| v.and_then(Value::as_str).unwrap_or_default().to_owned();
    v.as_array()
        .into_iter()
        .flatten()
        .map(|t| {
            let a = t.get("application");
            let g = |k: &str| a.and_then(|a| a.get(k));
            AuthorizedApp {
                token_id: id(t.get("id")),
                app_id: id(g("id")),
                name: s(g("name")),
                icon: g("icon").and_then(Value::as_str).map(str::to_owned),
                description: s(g("description")),
                terms: g("terms_of_service_url")
                    .and_then(Value::as_str)
                    .is_some_and(|u| !u.is_empty()),
                privacy: g("privacy_policy_url")
                    .and_then(Value::as_str)
                    .is_some_and(|u| !u.is_empty()),
                scopes: t
                    .get("scopes")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect(),
                flags: g("flags").and_then(Value::as_u64).unwrap_or(0),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn deauthorize_deletes_the_token() {
        assert_eq!(
            super::deauth_request(42),
            ("DELETE", "/oauth2/tokens/42".to_owned())
        );
    }
}
