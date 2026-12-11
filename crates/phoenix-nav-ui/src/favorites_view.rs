use gpui::{
    AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div,
    prelude::*,
};
use phoenix_host::AppHost;
use phoenix_modals_ui::card::card;
use phoenix_theme::{c, generated::idx, tok, z};
use phoenix_ui_kit::controls::{BtnKind, button, radio_indicator};

use crate::favorites::{AutoAdd, PRUNE_DAYS, ThreadSettings};

pub trait FavoriteChannelsHost: AppHost {
    fn open_favorites_add_modal();
    fn edit_favorite_threads(f: impl FnOnce(&mut ThreadSettings));
    fn save_favorite_threads(&mut self, cx: &mut Context<Self>);
}

const EMPTY_ART: &str = "https://cdn.discordapp.com/assets/content/88fc1694d1f36c93bf35b9cdc7dda25f1064d8205bfa103d62fd6cbf7fe636f7.png";

pub fn empty_page<H: FavoriteChannelsHost>(cx: &mut Context<H>) -> AnyElement {
    let button = div()
        .id("fav-empty-add")
        .h(z(40.))
        .px(z(16.))
        .rounded(z(8.))
        .flex()
        .items_center()
        .justify_center()
        .gap(z(8.))
        .cursor_pointer()
        .bg(c(tok(idx::CONTROL_PRIMARY_BACKGROUND_DEFAULT)))
        .hover(|s| s.bg(c(tok(idx::CONTROL_PRIMARY_BACKGROUND_HOVER))))
        .active(|s| s.bg(c(tok(idx::CONTROL_PRIMARY_BACKGROUND_ACTIVE))))
        .text_size(z(16.))
        .line_height(z(20.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(c(tok(idx::CONTROL_PRIMARY_TEXT_DEFAULT)))
        .on_click(cx.listener(|_, _, _, cx| {
            H::open_favorites_add_modal();
            cx.notify();
        }))
        .child(
            gpui::svg()
                .path(phoenix_theme::icons::path("plus-medium"))
                .size(z(18.))
                .flex_none()
                .text_color(c(tok(idx::CONTROL_PRIMARY_TEXT_DEFAULT))),
        )
        .child(phoenix_i18n::t!("fav.empty_add"));
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .relative()
        .bg(c(tok(idx::BACKGROUND_BASE_LOWER)))
        .border_t_1()
        .border_color(c(tok(idx::APP_FRAME_BORDER)))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .child(
            div()
                .w_full()
                .max_w(z(440.))
                .flex()
                .flex_col()
                .items_center()
                .gap(z(16.))
                .child(gpui::img(EMPTY_ART).w(z(197.)).h(z(107.)).flex_none())
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .child(
                            div()
                                .max_w(z(321.))
                                .text_center()
                                .text_size(z(24.))
                                .line_height(z(32.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(c(tok(idx::TEXT_DEFAULT)))
                                .child(phoenix_i18n::t!("fav.empty_title")),
                        )
                        .child(
                            div()
                                .mt(z(8.))
                                .max_w(z(321.))
                                .text_center()
                                .text_size(z(16.))
                                .line_height(z(20.))
                                .text_color(c(tok(idx::TEXT_MUTED)))
                                .child(phoenix_i18n::t!("fav.empty_note")),
                        ),
                )
                .child(button),
        )
        .into_any_element()
}

fn radio_field<H: FavoriteChannelsHost>(
    id: &'static str,
    label: SharedString,
    desc: Option<SharedString>,
    options: Vec<(SharedString, Option<SharedString>, bool)>,
    disabled: bool,
    pick: std::rc::Rc<dyn Fn(usize)>,
    cx: &mut Context<H>,
) -> AnyElement {
    let mut group = div().pt(z(8.)).flex().flex_col().gap(z(16.));
    for (n, (name, sub, on)) in options.into_iter().enumerate() {
        let pick = pick.clone();
        group = group.child(
            div()
                .id((id, n))
                .relative()
                .pl(z(32.))
                .when(disabled, |d| d.opacity(0.5))
                .when(!disabled, |d| {
                    d.cursor_pointer().on_click(cx.listener(move |_, _, _, cx| {
                        pick(n);
                        cx.notify();
                    }))
                })
                .child(div().absolute().top_0().left_0().child(radio_indicator(on)))
                .child(
                    div()
                        .text_size(z(16.))
                        .line_height(z(20.))
                        .text_color(c(tok(idx::TEXT_DEFAULT)))
                        .child(name),
                )
                .children(sub.map(|d| {
                    div()
                        .mt(z(4.))
                        .text_size(z(14.))
                        .line_height(z(18.))
                        .text_color(c(tok(idx::TEXT_SUBTLE)))
                        .child(d)
                })),
        );
    }
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .text_size(z(16.))
                .line_height(z(20.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(tok(idx::TEXT_STRONG)))
                .child(label),
        )
        .children(desc.map(|d| {
            div()
                .mt(z(4.))
                .text_size(z(14.))
                .line_height(z(18.))
                .text_color(c(tok(idx::TEXT_SUBTLE)))
                .child(d)
        }))
        .child(group)
        .into_any_element()
}

pub fn render_thread_settings<H: FavoriteChannelsHost>(
    s: &ThreadSettings,
    cx: &mut Context<H>,
) -> AnyElement {
    let d = s.draft;
    let modes = [AutoAdd::PerGuild, AutoAdd::OwnCategory, AutoAdd::Never];
    let auto = radio_field(
        "fav-auto-add",
        phoenix_i18n::t!("fav.auto_add"),
        None,
        vec![
            (
                phoenix_i18n::t!("fav.auto_per_guild"),
                Some(phoenix_i18n::t!("fav.auto_per_guild_desc")),
                d.auto_add == AutoAdd::PerGuild,
            ),
            (
                phoenix_i18n::t!("fav.auto_own"),
                Some(phoenix_i18n::t!("fav.auto_own_desc")),
                d.auto_add == AutoAdd::OwnCategory,
            ),
            (
                phoenix_i18n::t!("fav.auto_never"),
                None,
                d.auto_add == AutoAdd::Never,
            ),
        ],
        false,
        std::rc::Rc::new(move |n: usize| H::edit_favorite_threads(|s| s.draft.auto_add = modes[n])),
        cx,
    );
    let timing = if d.prune { Some(d.days) } else { None };
    let mut prune_opts: Vec<(SharedString, Option<SharedString>, bool)> = PRUNE_DAYS
        .iter()
        .map(|&n| {
            (
                if n == 0 {
                    phoenix_i18n::t!("fav.prune_archived")
                } else {
                    phoenix_i18n::t!("fav.prune_days", days = n)
                },
                None,
                timing == Some(n),
            )
        })
        .collect();
    prune_opts.push((phoenix_i18n::t!("fav.prune_never"), None, timing.is_none()));
    let prune = radio_field(
        "fav-prune",
        phoenix_i18n::t!("fav.prune"),
        Some(phoenix_i18n::t!("fav.prune_desc")),
        prune_opts,
        false,
        std::rc::Rc::new(|n: usize| {
            H::edit_favorite_threads(|s| match PRUNE_DAYS.get(n) {
                Some(&days) => {
                    s.draft.prune = true;
                    s.draft.days = days;
                }
                None => s.draft.prune = false,
            })
        }),
        cx,
    );
    let scope = radio_field(
        "fav-scope",
        phoenix_i18n::t!("fav.scope"),
        None,
        vec![
            (phoenix_i18n::t!("fav.scope_auto"), None, !d.all),
            (phoenix_i18n::t!("fav.scope_all"), None, d.all),
        ],
        !d.prune,
        std::rc::Rc::new(|n: usize| H::edit_favorite_threads(|s| s.draft.all = n == 1)),
        cx,
    );
    let body = div()
        .flex()
        .flex_col()
        .gap(z(16.))
        .child(auto)
        .child(div().h(z(1.)).bg(c(tok(idx::BORDER_SUBTLE))))
        .child(prune)
        .child(scope)
        .when(s.error, |d| {
            d.child(
                div()
                    .text_size(z(14.))
                    .line_height(z(18.))
                    .text_color(c(tok(idx::TEXT_FEEDBACK_CRITICAL)))
                    .child(phoenix_i18n::t!("fav.update_failed")),
            )
        })
        .into_any_element();
    let can = s.can_save();
    let footer = div()
        .flex()
        .gap(z(8.))
        .child(
            button(
                "fav-threads-cancel",
                phoenix_i18n::t!("common.cancel"),
                BtnKind::Secondary,
            )
            .on_click(cx.listener(|a, _, _, cx| {
                a.close_modal(cx);
            })),
        )
        .child(
            button(
                "fav-threads-save",
                phoenix_i18n::t!("common.save"),
                BtnKind::Primary,
            )
            .when(!can, |d| d.opacity(0.5).cursor_default())
            .on_click(cx.listener(|a, _, _, cx| a.save_favorite_threads(cx))),
        )
        .into_any_element();
    card(
        480.,
        phoenix_i18n::t!("fav.thread_settings"),
        None,
        body,
        Some(footer),
        cx,
    )
}
