use gpui::SharedString;

use crate::model::User;
pub use phoenix_ui_kit::deco::*;

pub fn source(user: Option<&User>, key: Option<u64>) -> Option<SharedString> {
    let deco = user?.decoration.clone()?;
    Some(key.map(|k| src_for(&deco, k)).unwrap_or(deco))
}

pub fn ambient() -> bool {
    may_animate(
        crate::media::emoji::window_focused(),
        crate::ui::settings::effects::reduced_motion(),
        None,
        false,
    )
}

pub fn plays(key: u64) -> bool {
    may_animate(
        crate::media::emoji::window_focused(),
        crate::ui::settings::effects::reduced_motion(),
        held(key),
        true,
    )
}

pub fn set_hover(key: u64, hovered: bool, cx: &mut gpui::App) -> bool {
    let changed = store_hover(key, hovered);
    if changed && hovered {
        mark_painted(key);
    }
    if changed && hovered && crate::ui::settings::effects::reduced_motion() {
        crate::ui::chat::burst_tip::refresh_after(cx, REDUCED_MOTION_HOVER_DELAY);
    }
    changed
}

pub fn src_for(deco: &SharedString, key: u64) -> SharedString {
    src(deco, plays(key))
}
