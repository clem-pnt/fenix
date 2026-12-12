use gpui::{AnyElement, Div, FontWeight, SharedString, div, prelude::*};

use phoenix_backend::types::presence::Profile;
use phoenix_host::AppHost;
use phoenix_model::Id;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::tag::Tag as _;

use crate::parts::section_heading;

pub trait SectionsHost: AppHost + phoenix_host::SharedHost {}

pub fn format_date(ts: i64) -> SharedString {
    chrono::DateTime::from_timestamp(ts, 0)
        .map(|d| phoenix_i18n::medium_date(d.with_timezone(&chrono::Local).date_naive()))
        .unwrap_or_default()
        .into()
}

pub fn member_since_row<H: SectionsHost>(app: &H, p: &Profile, guild: Option<Id>) -> Div {
    use phoenix_ui_kit::tooltip::Tipped as _;
    div()
        .flex()
        .items_center()
        .gap(z(8.))
        .text_size(z(14.))
        .line_height(z(18.))
        .text_color(c(tok(idx::TEXT_DEFAULT)))
        .child(
            div()
                .flex()
                .items_center()
                .gap(z(4.))
                .child(
                    div()
                        .flex_none()
                        .size(z(16.))
                        .child(
                            gpui::svg()
                                .path(phoenix_theme::icons::path("discord-logo"))
                                .size_full()
                                .text_color(c(tok(idx::TEXT_SUBTLE))),
                        )
                        .tip(phoenix_i18n::t!("profile.since_discord")),
                )
                .child(format_date(p.created)),
        )
        .when_some(p.joined, |d, j| {
            let gicon = guild.and_then(|g| app.guild(g)).map(|g| {
                div()
                    .flex_none()
                    .child(phoenix_ui_kit::guild_icon::guild_icon(
                        Some(&g.icon),
                        &g.name,
                        16.,
                    ))
                    .tip(g.name.clone())
            });
            d.child(
                div()
                    .size(z(4.))
                    .rounded_full()
                    .bg(c(tok(idx::TEXT_DEFAULT))),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(z(4.))
                    .children(gicon)
                    .child(format_date(j)),
            )
        })
}

pub fn member_since_section<H: SectionsHost>(app: &H, p: &Profile, guild: Option<Id>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(z(8.))
        .child(
            section_heading(phoenix_i18n::t!("profile.member_since"))
                .node("heading", || "profile-heading-member-since".into()),
        )
        .child(member_since_row(app, p, guild))
}

pub fn mutual_row<H: SectionsHost>(
    id: impl Into<gpui::ElementId>,
    icon: AnyElement,
    name: SharedString,
    tag: Option<AnyElement>,
    sub: Option<SharedString>,
) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .p(z(4.))
        .pr(z(32.))
        .ml(z(12.))
        .my(z(1.))
        .rounded(z(4.))
        .cursor_pointer()
        .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
        .child(div().mr(z(10.)).flex_none().child(icon))
        .child(
            div()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .min_w_0()
                        .child(
                            div()
                                .min_w_0()
                                .text_size(z(16.))
                                .line_height(z(20.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(c(tok(idx::TEXT_STRONG)))
                                .text_ellipsis()
                                .child(phoenix_ui_kit::emoji_text::label(name, 16.)),
                        )
                        .children(tag),
                )
                .when_some(sub, |d, s| {
                    d.child(
                        div()
                            .text_size(z(12.))
                            .line_height(z(16.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(c(tok(idx::TEXT_DEFAULT)))
                            .text_ellipsis()
                            .child(s),
                    )
                }),
        )
}
