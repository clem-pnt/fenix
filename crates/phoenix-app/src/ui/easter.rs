use gpui::Context;

use crate::app::PhoenixApp;

pub use phoenix_shell_ui::easter::{
    arrows, arrows_animating, demon_active, preload, render_demon, shake_offset,
};

impl phoenix_shell_ui::easter::EasterHost for PhoenixApp {
    fn help_open() -> bool {
        crate::shortcuts::help_open()
    }

    fn close_help() {
        crate::shortcuts::on_escape();
    }
}

pub fn on_key(_app: &mut PhoenixApp, ks: &gpui::Keystroke, cx: &mut Context<PhoenixApp>) -> bool {
    phoenix_shell_ui::easter::on_key(ks, cx)
}
