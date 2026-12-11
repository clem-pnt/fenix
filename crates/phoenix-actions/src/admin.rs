use gpui::Context;
use phoenix_api::rest::guild_manage::{AdminCall, toggle_list};
use phoenix_backend::{backend::Backend, reducers::guild_admin::lockdown};
use phoenix_model::Id;
use serde_json::{Value, json};

use crate::{ActionHost, thread::sf};

pub fn set_guild_privacy<H: ActionHost>(
    h: &mut H,
    guild: Id,
    key: &'static str,
    restricted: bool,
    current: Value,
    cx: &mut Context<H>,
) {
    let list = toggle_list(&current, sf(guild), restricted);
    h.admin_toast(
        AdminCall::PatchUserSettings {
            patch: json!({ key: list }),
        },
        None,
        cx,
    );
}

pub fn under_lockdown<H: ActionHost>(h: &H, guild: Id) -> bool {
    <H::Backend as Backend>::guild_incidents(&**h.backend(), guild)
        .is_some_and(|i| lockdown(&i, chrono::Utc::now()))
}
