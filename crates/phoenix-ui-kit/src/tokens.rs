use gpui::Styled;
use phoenix_theme::{c, tok, z};

pub fn tk(i: usize) -> gpui::Hsla {
    c(tok(i))
}

pub fn named(name: &str, size: f32, color: gpui::Hsla) -> gpui::Svg {
    gpui::svg()
        .path(phoenix_theme::icons::path(name))
        .size(z(size))
        .flex_none()
        .text_color(color)
}
