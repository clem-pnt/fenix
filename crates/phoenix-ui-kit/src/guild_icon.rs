use gpui::{AnyElement, FontWeight, ImageSource, IntoElement, ParentElement, Styled, div, img, px};
use phoenix_model::ImageRef;
use phoenix_theme::{DEFAULT_AVATAR, c};

pub fn guild_icon(icon: Option<&ImageRef>, name: &str, size: f32) -> AnyElement {
    match icon {
        Some(ImageRef::Url(u)) => img(ImageSource::from(u.clone()))
            .size(px(size))
            .rounded(px(size * 0.3))
            .into_any_element(),
        _ => div()
            .size(px(size))
            .rounded(px(size * 0.3))
            .bg(c(DEFAULT_AVATAR[0]))
            .flex()
            .items_center()
            .justify_center()
            .text_color(gpui::white())
            .text_size(px(size * 0.35))
            .font_weight(FontWeight::SEMIBOLD)
            .child(phoenix_model::acronym(name))
            .into_any_element(),
    }
}
