use gpui::{
    AnyElement, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, img, px,
};
use phoenix_theme::generated::idx;

use crate::app_launcher::LauncherApp;
use crate::discovery_view::tk;

pub fn app_icon(a: &LauncherApp, size: f32) -> AnyElement {
    let frame = div()
        .flex_none()
        .size(px(size))
        .rounded(px(12.))
        .overflow_hidden()
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE));
    match &a.icon {
        Some(u) => frame.child(img(u.clone()).size_full()).into_any_element(),
        None => frame
            .bg(tk(idx::BACKGROUND_MOD_SUBTLE))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(size * 0.4))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(tk(idx::TEXT_STRONG))
            .child(
                a.name
                    .chars()
                    .next()
                    .map(|ch| ch.to_uppercase().to_string())
                    .unwrap_or_default(),
            )
            .into_any_element(),
    }
}

pub fn details(a: &LauncherApp) -> gpui::Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(
            div()
                .h(px(20.))
                .text_size(px(16.))
                .line_height(px(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(tk(idx::TEXT_STRONG))
                .truncate()
                .child(a.name.clone()),
        )
        .child(
            div()
                .h(px(18.))
                .text_size(px(14.))
                .line_height(px(18.))
                .text_color(tk(idx::TEXT_SUBTLE))
                .truncate()
                .child(a.description.clone()),
        )
}

pub fn header(title: SharedString, more: Option<AnyElement>) -> gpui::Div {
    div()
        .h(px(24.))
        .pt(px(4.))
        .flex()
        .justify_between()
        .text_size(px(16.))
        .line_height(px(20.))
        .font_weight(FontWeight::MEDIUM)
        .child(div().text_color(tk(idx::TEXT_STRONG)).child(title))
        .children(more)
}
