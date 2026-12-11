use gpui::{FontWeight, ParentElement, SharedString, Styled, div};
use phoenix_theme::{Palette, c, z};

pub fn badge(n: u32) -> gpui::Div {
    let label: SharedString = if n > 99 {
        "99+".into()
    } else {
        n.to_string().into()
    };
    div()
        .h(z(16.))
        .min_w(z(16.))
        .px(z(4.))
        .rounded(z(8.))
        .bg(c(Palette::RED))
        .text_color(gpui::white())
        .text_size(z(12.))
        .font_weight(FontWeight::BOLD)
        .flex()
        .items_center()
        .justify_center()
        .child(label)
}
