use gpui::{AnyElement, Context, FontWeight, IntoElement, ParentElement, Styled, div, prelude::*};

use phoenix_model::Id;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::{BtnKind, button};

use crate::{card::card, host::ModalsHost};

pub fn call_card<H: ModalsHost>(
    app: &H,
    _channel: Id,
    user: Id,
    cx: &mut Context<H>,
) -> AnyElement {
    let u = app.user(user);
    let body = div()
        .flex()
        .flex_col()
        .items_center()
        .gap(z(12.))
        .py(z(16.))
        .child(phoenix_ui_kit::avatar::avatar(u, 80.))
        .child(
            div()
                .text_size(z(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(tok(idx::TEXT_STRONG)))
                .child(u.map(|u| u.display_name.clone()).unwrap_or_default()),
        )
        .child(
            div()
                .text_size(z(14.))
                .text_color(c(tok(idx::TEXT_SUBTLE)))
                .child(phoenix_i18n::t!("call.ringing")),
        );
    let footer = button(
        "call-hangup",
        phoenix_i18n::t!("call.hang_up"),
        BtnKind::Critical,
    )
    .on_click(cx.listener(|a, _, _, cx| a.close_modal(cx)));
    card(
        360.,
        phoenix_i18n::t!("call.title"),
        None,
        body.into_any_element(),
        Some(footer.into_any_element()),
        cx,
    )
}
