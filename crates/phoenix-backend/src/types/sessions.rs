use parking_lot::RwLock;
use serde_json::{Value, json};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    pub id_hash: String,
    pub os: Option<String>,
    pub platform: Option<String>,
    pub location: Option<String>,
    pub last_used: i64,
}

static CURRENT: RwLock<Option<String>> = RwLock::new(None);

pub fn set_current_hash(h: Option<String>) {
    *CURRENT.write() = h.filter(|h| !h.is_empty());
}

pub fn current_hash() -> Option<String> {
    CURRENT.read().clone()
}

fn s(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(Value::as_str).map(str::to_owned)
}

pub fn parse(v: &Value) -> Vec<Session> {
    v.get("user_sessions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|e| {
            let info = e.get("client_info").cloned().unwrap_or(Value::Null);
            Session {
                id_hash: s(e, "id_hash").unwrap_or_default(),
                os: s(&info, "os"),
                platform: s(&info, "platform"),
                location: s(&info, "location").or_else(|| s(&info, "ip")),
                last_used: s(e, "approx_last_used_time")
                    .and_then(|t| chrono::DateTime::parse_from_rfc3339(&t).ok())
                    .map_or(0, |t| t.timestamp()),
            }
        })
        .collect()
}

pub fn logout_request(hashes: &[String]) -> Option<(&'static str, &'static str, Value)> {
    (!hashes.is_empty()).then(|| {
        (
            "POST",
            "/auth/sessions/logout",
            json!({ "session_id_hashes": hashes }),
        )
    })
}
