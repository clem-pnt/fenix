pub use phoenix_chat_ui::rich_text_view::{
    inline_markdown, rich_static, status_wrapped, voice_status,
};
pub use phoenix_ui_kit::emoji_text::*;

pub fn inline_rich(
    app: &crate::app::PhoenixApp,
    src: &str,
    base: gpui::Hsla,
    links: bool,
    weight: gpui::FontWeight,
) -> crate::richtext::RichText {
    inline_rich_with(src, &app.resolver(), base, links, weight)
}
