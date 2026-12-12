use std::{cell::RefCell, collections::HashMap};

use gpui::{AnyElement, IntoElement, ParentElement, SharedString, Styled, div};
use phoenix_backend::backend::Backend as _;
use phoenix_model::Id;
use phoenix_theme::z;
use serde_json::{Value, json};

use super::str_of;

pub const VIEW_CHANNEL: u64 = 1 << 10;
pub const SEND_MESSAGES: u64 = 1 << 11;
pub const SEND_IN_THREADS: u64 = 1 << 38;
pub use phoenix_backend::perms::ADMINISTRATOR;
pub const CONNECT: u64 = 1 << 20;
pub const MAX_PREJOIN: usize = 4;
pub const MAX_OPTIONS: usize = 50;
pub const STEPS: usize = 5;
pub const PREVIEW_NEW: &str = "https://discord.com/assets/d16043e709602f96.png";
pub const PREVIEW_EXISTING: &str = "https://discord.com/assets/47c38ca77bf70eb5.png";

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Opt {
    pub id: String,
    pub title: String,
    pub description: String,
    pub emoji: Value,
    pub role_ids: Vec<String>,
    pub channel_ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Prompt {
    pub id: String,
    pub title: String,
    pub options: Vec<Opt>,
    pub single_select: bool,
    pub required: bool,
    pub in_onboarding: bool,
    pub kind: u64,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct PromptErr {
    pub title: Option<&'static str>,
    pub options: Option<&'static str>,
    pub config: bool,
    pub option_errs: Vec<Option<&'static str>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chan {
    pub id: String,
    pub name: String,
    pub kind: u64,
    pub parent: Option<String>,
    pub position: i64,
    pub public: bool,
    pub private: bool,
    pub chattable: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Draft {
    pub defaults: Vec<String>,
    pub prompts: Vec<Prompt>,
    pub orig_defaults: Vec<String>,
    pub orig_prompts: Vec<Prompt>,
    pub edited: bool,
    pub home: Value,
    pub orig_home: Value,
    pub home_loaded: bool,
}

thread_local!(pub static DRAFTS: RefCell<HashMap<Id, Draft>> = RefCell::new(HashMap::new()));

pub fn perm(v: Option<&Value>) -> u64 {
    v.and_then(|p| {
        p.as_str()
            .and_then(|s| s.parse().ok())
            .or_else(|| p.as_u64())
    })
    .unwrap_or(0)
}

pub fn everyone_perms(guild: &Value) -> u64 {
    let gid = str_of(guild, "id");
    perm(
        guild
            .get("roles")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .find(|r| str_of(r, "id") == gid)
            .and_then(|r| r.get("permissions")),
    )
}

pub fn channel_perms(ch: &Value, guild_id: &str, everyone: u64) -> u64 {
    if everyone & ADMINISTRATOR != 0 {
        return u64::MAX;
    }
    let ow = ch
        .get("permission_overwrites")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|o| str_of(o, "id") == guild_id);
    match ow {
        Some(o) => (everyone & !perm(o.get("deny"))) | perm(o.get("allow")),
        None => everyone,
    }
}

pub fn chans(list: &Value, guild_id: &str, everyone: u64) -> Vec<Chan> {
    let mut out: Vec<Chan> = list
        .as_array()
        .into_iter()
        .flatten()
        .filter(|c| !matches!(c.get("type").and_then(Value::as_u64), Some(10..=12)))
        .map(|c| {
            let kind = c.get("type").and_then(Value::as_u64).unwrap_or(0);
            let p = channel_perms(c, guild_id, everyone);
            let need = if is_voice(kind) {
                VIEW_CHANNEL | CONNECT
            } else {
                VIEW_CHANNEL
            };
            let public = p & need == need;
            let denied = c
                .get("permission_overwrites")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .find(|o| str_of(o, "id") == guild_id)
                .is_some_and(|o| perm(o.get("deny")) & VIEW_CHANNEL != 0);
            let private = (is_voice(kind) && p & CONNECT == 0) || denied;
            let send = if matches!(kind, 15 | 16) {
                SEND_IN_THREADS
            } else {
                SEND_MESSAGES
            };
            Chan {
                id: str_of(c, "id").to_owned(),
                name: str_of(c, "name").to_owned(),
                kind,
                parent: c
                    .get("parent_id")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                position: c.get("position").and_then(Value::as_i64).unwrap_or(0),
                public,
                private,
                chattable: public && p & send != 0,
            }
        })
        .collect();
    out.sort_by_key(|c| {
        (
            c.kind == 4,
            is_voice(c.kind),
            c.position,
            c.id.parse::<u64>().unwrap_or(0),
        )
    });
    out
}

pub fn is_voice(kind: u64) -> bool {
    matches!(kind, 2 | 13)
}

pub fn edit(guild: Id, f: impl FnOnce(&mut Draft)) {
    DRAFTS.with(|d| {
        if let Some(x) = d.borrow_mut().get_mut(&guild) {
            f(x);
            x.edited = true;
        }
    });
}

pub fn home_draft(guild: Id) -> Option<Value> {
    DRAFTS.with(|d| {
        d.borrow()
            .get(&guild)
            .filter(|x| x.home_loaded)
            .map(|x| x.home.clone())
    })
}

pub fn edit_home(guild: Id, f: impl FnOnce(&mut Value)) {
    DRAFTS.with(|d| {
        if let Some(x) = d.borrow_mut().get_mut(&guild) {
            if !x.home.is_object() {
                x.home = json!({});
            }
            f(&mut x.home);
        }
    });
}

pub fn prompts_draft(guild: Id) -> Vec<Prompt> {
    DRAFTS.with(|d| {
        d.borrow()
            .get(&guild)
            .map(|x| x.prompts.clone())
            .unwrap_or_default()
    })
}

pub fn edit_prompt(guild: Id, id: &str, f: impl FnOnce(&mut Prompt)) {
    edit(guild, |d| {
        if let Some(p) = d.prompts.iter_mut().find(|p| p.id == id) {
            f(p);
        }
    });
}

pub fn now_id() -> String {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
        .to_string()
}

pub fn can_manage<H: crate::Host>(app: &H, guild: &Value) -> bool {
    use phoenix_backend::perms::{MANAGE_GUILD, MANAGE_ROLES};
    let Some(g) = str_of(guild, "id").parse::<u64>().ok().map(Id) else {
        return false;
    };
    let p = app.backend().guild_permissions(g);
    phoenix_backend::perms::has_perm(p, MANAGE_GUILD)
        && phoenix_backend::perms::has_perm(p, MANAGE_ROLES)
}

pub fn channel_icon(kind: u64, public: bool) -> &'static str {
    use phoenix_model::ChannelKind as K;
    let k = match kind {
        2 => K::Voice,
        5 => K::Announcement,
        13 => K::Stage,
        15 | 16 => K::Forum,
        4 => K::Category,
        _ => K::Text,
    };
    phoenix_modals_ui::channel_settings::channel_icon(k, !public)
}

pub fn emoji_el(e: &Value) -> AnyElement {
    emoji(e)
}

pub fn emoji(e: &Value) -> AnyElement {
    if let Some(id) = e.get("id").and_then(Value::as_str) {
        let ext = if e.get("animated").and_then(Value::as_bool).unwrap_or(false) {
            "gif"
        } else {
            "webp"
        };
        return gpui::img(SharedString::from(format!(
            "{}/emojis/{id}.{ext}?size=48",
            phoenix_api::instance::base()
        )))
        .size(z(24.))
        .flex_none()
        .into_any_element();
    }
    match e.get("name").and_then(Value::as_str) {
        Some(n) if !n.is_empty() => div()
            .size(z(24.))
            .flex_none()
            .text_size(z(20.))
            .line_height(z(24.))
            .child(n.to_owned())
            .into_any_element(),
        _ => div().into_any_element(),
    }
}
