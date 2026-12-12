use gpui::{
    App, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*,
};
use phoenix_home_ui::state::HomeView;
use phoenix_theme::{Palette, c, generated::idx, space, z};
use phoenix_ui_kit::{
    icon::{Icon, icon},
    tag::Tag as _,
    tooltip::Tipped as _,
};

use crate::{
    channel_list::{badge, t},
    rail_host::RailHost,
};

pub fn top<H: RailHost>(entity: &Entity<H>, cx: &App) -> impl IntoElement {
    let app = entity.read(cx);
    let home = app.home_view();
    let requests = app.message_request_count();
    let pending = app.pending_friend_requests();
    let dm_more_open = H::dm_more_open();
    let nav = |id: &'static str,
               i: Icon,
               label: SharedString,
               view: Option<HomeView>,
               count: u32| {
        let selected = view.is_some_and(|v| v == home);
        let e = entity.clone();
        let stub = label.clone();
        div().w_full().pl(z(8.)).pr(z(8.)).py(z(1.)).child(
            div()
                .id(id)
                .h(z(38.))
                .pl(z(10.))
                .pr(z(16.))
                .rounded(z(8.))
                .flex()
                .items_center()
                .gap(z(12.))
                .cursor_pointer()
                .text_size(z(16.))
                .line_height(z(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t(if selected {
                    idx::TEXT_DEFAULT
                } else {
                    idx::TEXT_MUTED
                }))
                .when(selected, |d| d.bg(t(idx::INTERACTIVE_BACKGROUND_SELECTED)))
                .node("tab", move || format!("dm-nav-{id}"))
                .when(!selected, |d| {
                    d.hover(move |s| {
                        s.bg(t(idx::INTERACTIVE_BACKGROUND_HOVER))
                            .text_color(t(idx::INTERACTIVE_TEXT_HOVER))
                    })
                    .active(|s| s.bg(t(idx::INTERACTIVE_BACKGROUND_ACTIVE)))
                })
                .on_click(move |_, _, cx| {
                    e.update(cx, |a, cx| match view {
                        Some(v) => a.open_home_view(v, cx),
                        None => a.stub(&stub, cx),
                    })
                })
                .child({
                    let base = if selected {
                        idx::ICON_STRONG
                    } else {
                        idx::ICON_MUTED
                    };
                    icon(i, 20. * phoenix_theme::zoom(), t(base))
                })
                .child(
                    phoenix_ui_kit::bidi::align(div().flex_1().min_w_0().text_ellipsis(), &label)
                        .child(label),
                )
                .when(count > 0, |d| {
                    d.child(badge(count).bg(c(Palette::NOTIFICATION)))
                }),
        )
    };
    let e = entity.clone();
    div()
        .pt(z(8.))
        .w_full()
        .flex()
        .flex_col()
        .child(nav(
            "friends",
            Icon::Friends,
            phoenix_i18n::t!("friends.title"),
            Some(HomeView::Friends),
            pending,
        ))
        .when(requests > 0, |d| {
            d.child(nav(
                "msg-requests",
                Icon::Envelope,
                phoenix_i18n::t!("friends.message_requests"),
                Some(HomeView::MessageRequests),
                requests,
            ))
        })
        .child(
            div()
                .mx(z(8.))
                .my(z(12.))
                .h(z(1.))
                .bg(t(idx::BORDER_SUBTLE)),
        )
        .child(
            div()
                .id("dm-header")
                .group("dm-header")
                .h(z(24.))
                .mr(z(8.))
                .pl(z(space::md()))
                .pr(z(space::xs() - 4.))
                .pb(z(4.))
                .flex()
                .justify_between()
                .items_center()
                .text_size(z(14.))
                .line_height(z(18.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t(idx::CHANNELS_DEFAULT))
                .node("header", || "dm-header".into())
                .hover(|s| s.text_color(t(idx::INTERACTIVE_TEXT_HOVER)))
                .child({
                    let h = phoenix_i18n::t!("dm.header");
                    phoenix_ui_kit::bidi::align(
                        div().flex_1().min_w_0().mr(z(space::xs())).text_ellipsis(),
                        &h,
                    )
                    .child(h)
                })
                .child({
                    let btn = |id: &'static str, glyph: gpui::Svg| {
                        div()
                            .id(id)
                            .group(id)
                            .size(z(24.))
                            .p(z(4.))
                            .flex()
                            .cursor_pointer()
                            .child(
                                glyph
                                    .size(z(16.))
                                    .text_color(t(idx::ICON_MUTED))
                                    .group_hover(id, |s| s.text_color(t(idx::ICON_SUBTLE))),
                            )
                    };
                    let e2 = e.clone();
                    div()
                        .flex()
                        .gap(z(4.))
                        .child(
                            btn(
                                "dm-more",
                                gpui::svg().path(phoenix_theme::icons::path("more-horizontal")),
                            )
                            .when(!dm_more_open, |d| d.opacity(0.))
                            .group_hover("dm-header", |s| s.opacity(1.))
                            .tip(phoenix_i18n::t!("header.more"))
                            .on_click(move |ev, w, cx| {
                                let p = ev.position();
                                H::open_dm_more(
                                    gpui::point(p.x - gpui::px(12.), p.y + gpui::px(20.)),
                                    w,
                                );
                                e2.update(cx, |_, cx| cx.notify());
                            }),
                        )
                        .child(
                            btn(
                                "new-dm",
                                gpui::svg().path(phoenix_theme::icons::path("plus-medium")),
                            )
                            .node("button", || "dm-new".into())
                            .tip(phoenix_i18n::t!("groupdm.create"))
                            .on_click(move |_, _, cx| {
                                e.update(cx, |a, cx| a.open_group_dm_picker(cx))
                            }),
                        )
                }),
        )
}
