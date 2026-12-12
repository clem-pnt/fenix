pub use phoenix_ui_kit::motion::*;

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
