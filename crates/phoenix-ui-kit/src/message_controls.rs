use gpui::{AnyElement, FontWeight, ParentElement, SharedString, div, prelude::*, px};

use phoenix_theme::{c, generated::idx, tok, z};

pub fn icon_svg(name: &str, size: f32, color: gpui::Hsla) -> gpui::Svg {
    gpui::svg()
        .path(phoenix_theme::icons::path(name))
        .flex_none()
        .size(z(size))
        .text_color(color)
}

pub fn checkbox(on: bool) -> AnyElement {
    div()
        .size(px(20.))
        .flex_none()
        .rounded(px(3.))
        .when(!on, |d| {
            d.border_2().border_color(c(tok(idx::TEXT_DEFAULT)))
        })
        .when(on, |d| d.bg(c(tok(idx::BRAND_500))))
        .flex()
        .items_center()
        .justify_center()
        .when(on, |d| {
            d.child(
                gpui::svg()
                    .path(phoenix_theme::icons::path("check"))
                    .size(px(17.))
                    .text_color(gpui::white()),
            )
        })
        .into_any_element()
}

pub fn circle_check(size: f32, color: gpui::Hsla, secondary: gpui::Hsla) -> gpui::Div {
    div()
        .relative()
        .size(px(size))
        .flex_none()
        .child(
            gpui::svg()
                .absolute()
                .top_0()
                .left_0()
                .path(phoenix_theme::icons::path("circle-check-bg"))
                .size(px(size))
                .text_color(secondary),
        )
        .child(
            gpui::svg()
                .absolute()
                .top_0()
                .left_0()
                .path(phoenix_theme::icons::path("circle-check"))
                .size(px(size))
                .text_color(color),
        )
}

pub fn voted_check(size: f32, victor: bool, expired: bool) -> gpui::Div {
    let (fg, bg) = match (expired, victor) {
        (true, true) => (
            c(tok(idx::CONTROL_CONNECTED_BACKGROUND_DEFAULT)),
            gpui::white(),
        ),
        (true, false) => (c(tok(idx::ICON_STRONG)), c(tok(idx::BACKGROUND_MOD_MUTED))),
        _ => (c(tok(idx::BRAND_500)), gpui::white()),
    };
    circle_check(size, fg, bg)
}

pub fn radio(on: bool) -> AnyElement {
    div()
        .size(px(24.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .size(px(20.))
                .rounded_full()
                .border_2()
                .border_color(c(tok(idx::TEXT_DEFAULT)))
                .flex()
                .items_center()
                .justify_center()
                .when(on, |d| {
                    d.child(
                        div()
                            .size(px(10.))
                            .rounded_full()
                            .bg(c(tok(idx::CONTROL_BRAND_FOREGROUND))),
                    )
                }),
        )
        .into_any_element()
}

pub fn pill_button(
    id: &'static str,
    label: SharedString,
    primary: bool,
    enabled: bool,
) -> gpui::Stateful<gpui::Div> {
    let (bg, hover) = if primary {
        (0x5865F2, 0x4752C4)
    } else {
        (0x4E5058, 0x6D6F78)
    };
    div()
        .id(id)
        .h(px(32.))
        .px(px(16.))
        .rounded(px(8.))
        .bg(c(bg))
        .flex()
        .items_center()
        .text_size(px(14.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(gpui::white())
        .child(label)
        .when(enabled, move |d| {
            d.cursor_pointer().hover(move |s| s.bg(c(hover)))
        })
        .when(!enabled, |d| d.opacity(0.5).cursor_not_allowed())
}
