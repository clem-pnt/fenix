use gpui::{AnyElement, App, SharedString};

pub use phoenix_chat_ui::plaintext::{open_language_picker, set_language, size_label};
pub use phoenix_text::plaintext::*;

use crate::model::Attachment;

fn open_full(url: SharedString, filename: SharedString, size: u64, w: &mut gpui::Window) {
    crate::ui::modals::simple(
        (url, filename, size, None),
        |_, (url, filename, size, viewport), cx| render_full(url, filename, *size, *viewport, cx),
    )
    .prepared(|s, w, _| s.3 = Some(w.viewport_size()))
    .open(Some(w));
}

pub fn render(a: &Attachment, cx: &App) -> Option<AnyElement> {
    phoenix_chat_ui::plaintext::render(a, open_full, cx)
}

pub fn render_full(
    url: &SharedString,
    filename: &SharedString,
    size: u64,
    viewport: Option<gpui::Size<gpui::Pixels>>,
    cx: &mut gpui::Context<crate::app::PhoenixApp>,
) -> AnyElement {
    phoenix_chat_ui::plaintext::render_full(url, filename, size, viewport, cx)
}
