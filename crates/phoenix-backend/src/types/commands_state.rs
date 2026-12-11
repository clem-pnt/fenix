use phoenix_model::Id;
use serde_json::Value;

#[derive(Clone, Debug)]
pub enum ParityEvent {
    Modal(ModalSpec),
    InteractionCreate {
        nonce: u64,
        id: Id,
    },
    InteractionSuccess {
        nonce: u64,
        id: Id,
    },
    InteractionFailed {
        nonce: Option<u64>,
    },
    Autocomplete {
        nonce: u64,
        choices: Vec<(String, Value)>,
    },
    PollVote {
        channel: Id,
        message: Id,
        user: Id,
        answer: u32,
        add: bool,
    },
    PollVotes {
        channel: Id,
        message: Id,
        votes: Vec<(u32, Vec<Id>)>,
    },
    Ban {
        guild: Id,
        user: Value,
        add: bool,
    },
    Expr {
        guild: Id,
        key: &'static str,
        op: crate::types::server_settings::ExprOp,
    },
    ForumUnreads {
        forum: Id,
    },
    Call {
        channel: Id,
        message: Option<Id>,
        ringing: Vec<Id>,
        voice: Option<Vec<Id>>,
        region: Option<CallRegion>,
    },
    RecentMentionDelete(Id),
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextInputSpec {
    pub custom_id: String,
    pub label: String,
    pub description: Option<String>,
    pub style: u8,
    pub placeholder: Option<String>,
    pub value: Option<String>,
    pub required: bool,
    pub min: Option<u32>,
    pub max: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModalSpec {
    pub id: Id,
    pub custom_id: String,
    pub title: String,
    pub app: Id,
    pub app_name: Option<String>,
    pub channel: Option<Id>,
    pub guild: Option<Id>,
    pub inputs: Vec<TextInputSpec>,
}

pub fn sf(v: Option<&Value>) -> Option<Id> {
    match v? {
        Value::String(s) => s.parse().ok().map(Id),
        Value::Number(n) => n.as_u64().map(Id),
        _ => None,
    }
}

pub fn text_input(
    v: &Value,
    label: Option<&Value>,
    description: Option<&Value>,
) -> Option<TextInputSpec> {
    if v.get("type").and_then(Value::as_u64) != Some(4) {
        return None;
    }
    let st = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
    Some(TextInputSpec {
        custom_id: st("custom_id").unwrap_or_default(),
        label: label
            .or(v.get("label"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        description: description.and_then(Value::as_str).map(str::to_owned),
        style: v.get("style").and_then(Value::as_u64).unwrap_or(1) as u8,
        placeholder: st("placeholder"),
        value: st("value"),
        required: v.get("required").and_then(Value::as_bool).unwrap_or(true),
        min: v
            .get("min_length")
            .and_then(Value::as_u64)
            .map(|n| n as u32),
        max: v
            .get("max_length")
            .and_then(Value::as_u64)
            .map(|n| n as u32),
    })
}

impl ModalSpec {
    pub fn from_value(v: &Value) -> Option<Self> {
        let mut inputs = Vec::new();
        for row in v.get("components").and_then(Value::as_array)? {
            match row.get("type").and_then(Value::as_u64) {
                Some(1) => inputs.extend(
                    row.get("components")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .filter_map(|c| text_input(c, None, None)),
                ),
                Some(18) => inputs.extend(
                    row.get("component")
                        .and_then(|c| text_input(c, row.get("label"), row.get("description"))),
                ),
                _ => {}
            }
        }
        let app = v.get("application");
        Some(Self {
            id: sf(v.get("id"))?,
            custom_id: v.get("custom_id").and_then(Value::as_str)?.to_owned(),
            title: v
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            app: sf(app.and_then(|a| a.get("id"))).or_else(|| sf(v.get("application_id")))?,
            app_name: app
                .and_then(|a| a.get("name"))
                .and_then(Value::as_str)
                .map(str::to_owned),
            channel: sf(v.get("channel_id")),
            guild: sf(v.get("guild_id")),
            inputs,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CallRegion {
    pub id: Option<String>,
    pub updated: bool,
}
