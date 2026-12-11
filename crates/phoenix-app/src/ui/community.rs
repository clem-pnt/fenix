use gpui::{FontWeight, ParentElement, Styled, div, prelude::*, px};

use crate::{
    app::PhoenixApp,
    model::Id,
    theme::{c, generated::idx, tok, z},
};

pub use phoenix_server_pages_ui::community_page::*;

fn t(i: usize) -> gpui::Hsla {
    c(tok(i))
}

pub(crate) fn profile_column(app: &PhoenixApp, guild: Id) -> gpui::Div {
    let me = app.me.id;
    let info = crate::ui::profile::info(app, me, Some(guild));
    let bio = info.prof.map(|p| p.bio.clone()).filter(|b| !b.is_empty());
    let mut roles = div().flex().flex_wrap().gap(z(4.));
    for r in &info.roles {
        roles = roles.child(
            div()
                .py(z(4.))
                .px(z(8.))
                .rounded(z(16.))
                .bg(t(idx::BACKGROUND_MOD_NORMAL))
                .flex()
                .items_center()
                .gap(z(4.))
                .min_w_0()
                .child(
                    div()
                        .size(z(8.))
                        .flex_none()
                        .rounded_full()
                        .bg(c(r.color.unwrap_or(0x99aab5))),
                )
                .child(
                    div()
                        .min_w_0()
                        .text_ellipsis()
                        .text_size(z(12.))
                        .line_height(z(16.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t(idx::TEXT_STRONG))
                        .child(crate::ui::emoji_text::label(r.name.clone(), 12.)),
                ),
        );
    }
    let card = div()
        .mt(z(16.))
        .p(z(16.))
        .rounded(z(8.))
        .bg(t(idx::BACKGROUND_BASE_LOWEST))
        .flex()
        .flex_col()
        .child(crate::ui::avatar(info.user.as_deref(), 80.))
        .child(
            div()
                .mt(z(16.))
                .mb(z(4.))
                .text_ellipsis()
                .text_size(z(20.))
                .line_height(z(24.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t(idx::TEXT_STRONG))
                .child(crate::ui::emoji_text::label(info.display.clone(), 20.)),
        )
        .when_some(bio, |d, b| {
            d.child(crate::ui::profile_bio::bio(&b, false, t(idx::TEXT_MUTED)))
        })
        .when(!info.roles.is_empty(), |d| {
            d.child(div().my(z(16.)).h(px(1.)).bg(t(idx::BORDER_SUBTLE)))
                .child(
                    div()
                        .mb(z(8.))
                        .text_size(z(14.))
                        .line_height(z(18.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t(idx::TEXT_MUTED))
                        .child(crate::t!("community.roles")),
                )
                .child(roles)
        });
    div()
        .w(z(288.))
        .flex_none()
        .pb(z(32.))
        .flex()
        .flex_col()
        .child(
            div()
                .text_size(z(16.))
                .line_height(z(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t(idx::TEXT_STRONG))
                .child(crate::t!("community.my_profile")),
        )
        .child(
            div()
                .text_size(z(12.))
                .line_height(z(16.))
                .text_color(t(idx::TEXT_MUTED))
                .child(crate::t!("community.my_profile_sub")),
        )
        .child(card)
}

pub(crate) fn ensure_my_profile(app: &PhoenixApp, guild: Id, cx: &mut gpui::Context<PhoenixApp>) {
    thread_local!(static ASKED: std::cell::RefCell<std::collections::HashSet<Id>> = Default::default());
    let me = app.me.id;
    if app.people.profiles.contains_key(&me) || !ASKED.with(|a| a.borrow_mut().insert(guild)) {
        return;
    }
    let fut = app.backend.user_profile(me, Some(guild));
    cx.spawn(async move |this, cx| {
        let Ok(p) = fut.await else { return };
        let _ = this.update(cx, |a, cx| {
            a.people.profiles.entry(me).or_insert(p);
            cx.notify();
        });
    })
    .detach();
}
