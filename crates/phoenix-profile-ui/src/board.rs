use std::collections::HashMap;

use gpui::{Context, Div, FontWeight, Global, Hsla, SharedString, div, img, prelude::*};

use phoenix_backend::{
    backend::{Backend as _, BoxFuture},
    types::{profile_activity::RecentGame, profile_widgets::AppWidget, wishlist::WishItem},
};
use phoenix_host::AppHost;
use phoenix_model::Id;
use phoenix_theme::z;

use crate::games::{Game, GameWidget, Kind};

#[derive(Clone, Default)]
pub struct Board {
    pub widgets: Vec<AppWidget>,
    pub games: Vec<GameWidget>,
    pub recent: Vec<RecentGame>,
    pub wishlist: Vec<WishItem>,
    pub wishlist_acked: Option<i64>,
}

impl Board {
    pub fn is_empty(&self) -> bool {
        self.widgets.is_empty() && self.games.iter().all(|g| g.games.is_empty())
    }

    pub fn new_wishlist_items(&self) -> usize {
        phoenix_backend::types::wishlist::new_count(&self.wishlist, self.wishlist_acked)
    }
}

#[derive(Default)]
struct Store(HashMap<Id, Board>, std::collections::HashSet<Id>);
impl Global for Store {}

pub fn get<H: AppHost>(host: &H, user: Id, cx: &mut Context<H>) -> Board {
    let s = cx.default_global::<Store>();
    if let Some(b) = s.0.get(&user) {
        return b.clone();
    }
    if s.0.len() >= 128 {
        s.0.clear();
    }
    s.0.insert(user, Board::default());
    fill(cx, user, host.backend().profile_widgets(user), |b, v| {
        b.widgets = v
    });
    fill(
        cx,
        user,
        host.backend().game_widgets(user),
        |b, v: Vec<GameWidget>| b.games = v,
    );
    fill(cx, user, host.backend().recent_activity(user), |b, v| {
        b.recent = v
    });
    fill(cx, user, host.backend().wishlist(user), |b, v| {
        b.wishlist = v
    });
    if user != host.me().id {
        fill(cx, user, host.backend().wishlist_acked(user), |b, v| {
            b.wishlist_acked = v
        });
    }
    Board::default()
}

pub fn ack_wishlist<H: AppHost>(host: &H, user: Id, cx: &mut Context<H>) {
    let s = cx.default_global::<Store>();
    if user == host.me().id
        || s.0.get(&user).is_none_or(|b| b.new_wishlist_items() == 0)
        || !s.1.insert(user)
    {
        return;
    }
    let fut = host
        .backend()
        .guarded_write(phoenix_backend::guard::GuardedWrite::profile_read_state_ack(user.0));
    cx.spawn(async move |this, cx| {
        if fut.await.is_err() {
            return;
        }
        let _ = this.update(cx, |_, cx| {
            if let Some(b) = cx.default_global::<Store>().0.get_mut(&user) {
                b.wishlist_acked = Some(chrono::Utc::now().timestamp_millis());
            }
            cx.notify();
        });
    })
    .detach();
}

pub fn new_content_dot() -> Div {
    use phoenix_theme::generated::idx;
    div()
        .flex_none()
        .size(z(8.))
        .rounded_full()
        .bg(crate::tk(idx::BADGE_PRIMARY_BACKGROUND))
}

pub fn new_wishlist_row(count: usize) -> Option<gpui::Stateful<Div>> {
    use crate::tk;
    use phoenix_theme::generated::idx;
    if count == 0 {
        return None;
    }
    let label = if count == 1 {
        phoenix_i18n::t!("board.new_wishlist_items_one", n = count)
    } else {
        phoenix_i18n::t!("board.new_wishlist_items_other", n = count)
    };
    Some(
        div()
            .id("new-wishlist-items")
            .flex_none()
            .cursor_pointer()
            .group("new-wishlist-items")
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(z(8.))
                    .p(z(8.))
                    .rounded(z(8.))
                    .bg(tk(idx::USER_PROFILE_OVERLAY_BACKGROUND))
                    .group_hover("new-wishlist-items", |s| {
                        s.bg(tk(idx::USER_PROFILE_OVERLAY_BACKGROUND_HOVER))
                    })
                    .child(new_content_dot())
                    .child(
                        div()
                            .text_size(z(12.))
                            .line_height(z(16.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(tk(idx::TEXT_DEFAULT))
                            .child(label),
                    ),
            ),
    )
}

pub fn ordered<T>(
    board: &Board,
    app: impl Fn(&AppWidget) -> T,
    games: impl Fn(&GameWidget) -> Option<T>,
) -> Vec<T> {
    let mut out: Vec<(usize, T)> = board
        .widgets
        .iter()
        .map(|w| (w.order, app(w)))
        .chain(
            board
                .games
                .iter()
                .filter_map(|w| Some((w.order, games(w)?))),
        )
        .collect();
    out.sort_by_key(|(order, _)| *order);
    out.into_iter().map(|(_, e)| e).collect()
}

fn fill<H: AppHost, T: Default + 'static>(
    cx: &mut Context<H>,
    user: Id,
    fut: BoxFuture<T>,
    set: impl FnOnce(&mut Board, T) + 'static,
) {
    cx.spawn(async move |this, cx| {
        let v = fut.await.unwrap_or_default();
        let _ = this.update(cx, |_, cx| {
            set(cx.default_global::<Store>().0.entry(user).or_default(), v);
            cx.notify();
        });
    })
    .detach();
}

pub struct Colors {
    pub strong: Hsla,
    pub card: Hsla,
    pub cover: Hsla,
}

fn title(k: Kind) -> SharedString {
    match k {
        Kind::Favorite => phoenix_i18n::t!("board.favorite_game"),
        Kind::Current => phoenix_i18n::t!("board.current_games"),
        Kind::WantToPlay => phoenix_i18n::t!("board.want_to_play"),
        Kind::Played => phoenix_i18n::t!("board.played_games"),
    }
}

fn cover(g: &Game, col: &Colors) -> Div {
    div()
        .w(z(88.))
        .h(z(117.))
        .flex_none()
        .rounded(z(8.))
        .overflow_hidden()
        .bg(col.cover)
        .children(g.cover.clone().map(|u| img(u).size_full()))
}

thread_local! {
    static MENU: std::cell::Cell<Option<gpui::Point<gpui::Pixels>>> = const { std::cell::Cell::new(None) };
}

pub fn menu() -> Option<gpui::AnyElement> {
    let pos = MENU.with(|m| m.get())?;
    let close: phoenix_ui_kit::context_menu::Dismiss =
        std::rc::Rc::new(|w: &mut gpui::Window, _: &mut gpui::App| {
            MENU.with(|m| m.set(None));
            w.refresh();
        });
    let c2 = close.clone();
    let items = vec![phoenix_ui_kit::context_menu::MenuItem::danger(
        phoenix_i18n::t!("board.report_widget"),
        Some("flag".into()),
        move |_, w, cx| c2(w, cx),
    )];
    Some(phoenix_ui_kit::context_menu::render(pos, items, close))
}

pub fn more_button(color: Hsla) -> gpui::Stateful<Div> {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    div()
        .id(("widget-more", id))
        .on_click(|ev: &gpui::ClickEvent, window, _| {
            MENU.with(|m| m.set(Some(ev.position())));
            window.refresh();
        })
        .size(z(24.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child(
            gpui::svg()
                .path(phoenix_theme::icons::path("more-horizontal"))
                .size(z(20.))
                .text_color(color),
        )
}

pub fn card(w: &GameWidget, col: &Colors) -> Option<Div> {
    if w.games.is_empty() {
        return None;
    }
    let header = div()
        .h(z(24.))
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_size(z(14.))
                .line_height(z(18.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(col.strong)
                .child(title(w.kind)),
        )
        .child(more_button(col.strong));
    let body = if w.kind == Kind::Favorite {
        let g = &w.games[0];
        div().flex().gap(z(16.)).child(cover(g, col)).child(
            div()
                .flex_1()
                .min_w_0()
                .pl(z(7.))
                .flex()
                .flex_col()
                .justify_center()
                .gap(z(4.))
                .child(
                    div()
                        .truncate()
                        .text_size(z(14.))
                        .line_height(z(18.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(col.strong)
                        .child(g.name.clone()),
                ),
        )
    } else {
        div()
            .flex()
            .flex_wrap()
            .gap(z(16.))
            .children(w.games.iter().map(|g| cover(g, col)))
    };
    Some(
        div()
            .flex()
            .flex_col()
            .gap(z(8.))
            .pt(z(12.))
            .px(z(16.))
            .pb(z(16.))
            .rounded(z(16.))
            .bg(col.card)
            .child(header)
            .child(body),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widgets_follow_the_profile_order() {
        let app = |order| AppWidget {
            app_id: 7,
            order,
            ..Default::default()
        };
        let games = |order| GameWidget {
            kind: Kind::Favorite,
            games: Vec::new(),
            order,
        };
        let board = Board {
            widgets: vec![app(2)],
            games: vec![games(0), games(3)],
            ..Default::default()
        };
        let kinds = ordered(
            &board,
            |w| format!("app{}", w.order),
            |w| Some(format!("games{}", w.order)),
        );
        assert_eq!(kinds, ["games0", "app2", "games3"]);
        let board = Board {
            widgets: vec![app(0)],
            games: vec![games(1)],
            ..Default::default()
        };
        assert_eq!(
            ordered(&board, |_| "app", |_| Some("games")),
            ["app", "games"]
        );
        assert_eq!(ordered(&board, |_| "app", |_| None::<&str>), ["app"]);
    }

    #[test]
    fn new_wishlist_line_counts_items_after_the_ack() {
        let it = |t| WishItem {
            added_at: Some(t),
            ..Default::default()
        };
        let board = Board {
            wishlist: vec![it(5), it(15), it(20)],
            wishlist_acked: Some(10),
            ..Default::default()
        };
        assert_eq!(board.new_wishlist_items(), 2);
        assert!(new_wishlist_row(0).is_none());
        assert_eq!(
            Board {
                wishlist_acked: None,
                ..board
            }
            .new_wishlist_items(),
            0
        );
    }
}
