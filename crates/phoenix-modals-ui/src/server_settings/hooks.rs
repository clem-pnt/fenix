use std::cell::Cell;

use gpui::{AnyElement, App, Pixels, Point, SharedString, Window};
use gpui_component::input::{InlineTokenContext, InputContent};
use phoenix_api::rest::guild_server::ServerCall;
use phoenix_model::Id;
use phoenix_text::markdown::MentionResolver;
use serde_json::Value;

pub struct Hooks {
    pub user_menu: fn(Id, Option<Id>, Point<Pixels>, &mut Window),
    pub close_modal: fn(),
    pub open_dm_spam: fn(Id),
    pub role_menu: fn(Id, u64, Point<Pixels>, &mut Window),
    pub open_sticker: fn(Id, bool),
    pub open_sound: fn(Id),
    pub cached: fn(Id, &ServerCall) -> Option<Value>,
    pub mention_content: fn(&str, &dyn MentionResolver) -> InputContent,
    pub render_token: fn(&InlineTokenContext, &mut Window, &mut App) -> AnyElement,
    pub name_text: fn(SharedString, f32, Option<[u32; 3]>) -> AnyElement,
    pub icon_palette: fn(&str) -> Option<Vec<[u8; 3]>>,
    pub ensure_palette: fn(&str, &mut App),
    pub embed_anchor_probe: fn() -> AnyElement,
    pub picker_w: f32,
    pub picker_h_no_tabs: f32,
}

thread_local! {
    static HOOKS: Cell<Option<&'static Hooks>> = const { Cell::new(None) };
}

pub fn install(h: &'static Hooks) {
    HOOKS.with(|c| c.set(Some(h)));
}

pub fn get() -> &'static Hooks {
    HOOKS.with(Cell::get).expect("server settings hooks")
}
