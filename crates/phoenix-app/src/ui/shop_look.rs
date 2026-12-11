use std::cell::Cell;

use gpui::{
    AnyElement, App, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div,
    prelude::*,
};
use phoenix_api::rest::collectibles::LookSku;

use crate::{
    app::PhoenixApp,
    model::Id,
    theme::{c, generated::idx, tok, z},
    ui::context_menu::MenuItem,
};
pub use phoenix_shop_ui::look::*;

pub fn skus(app: &PhoenixApp, user: Id) -> Vec<u64> {
    if user == app.me.id {
        return Vec::new();
    }
    app.people
        .profiles
        .get(&user)
        .map(|p| p.look_skus.clone())
        .unwrap_or_default()
}

pub fn prefetch(app: &PhoenixApp, user: Id, cx: &mut Context<PhoenixApp>) {
    let skus = skus(app, user);
    if skus.is_empty() || LOOKS.with(|l| l.borrow().contains_key(&skus)) {
        return;
    }
    LOOKS.with(|l| l.borrow_mut().insert(skus.clone(), None));
    let fut = app.backend.storefront_skus(skus.clone());
    cx.spawn(async move |this, cx| {
        let items = fut.await.unwrap_or_default();
        let _ = this.update(cx, |_, cx| {
            set_loaded(skus, items);
            cx.notify();
        });
    })
    .detach();
}

pub fn button_experiment(app: &PhoenixApp, cx: &mut Context<PhoenixApp>) -> bool {
    if let Some(on) = BUTTON_EXP.with(Cell::get) {
        return on;
    }
    if !EXP_FETCHING.with(|f| f.replace(true)) {
        let fut = app.backend.user_experiments();
        cx.spawn(async move |this, cx| {
            let res = fut.await;
            let _ = this.update(cx, |_, cx| {
                match res {
                    Ok(list) => set_button_experiment(&list),
                    Err(_) => BUTTON_EXP.with(|e| e.set(Some(false))),
                }
                cx.notify();
            });
        })
        .detach();
    }
    false
}

pub fn row(e: &gpui::Entity<PhoenixApp>, l: &LookSku, ix: usize) -> AnyElement {
    let shoppable = l.shoppable;
    let e = e.clone();
    let product = l.clone();
    div()
        .id(("shop-look-row", ix))
        .flex()
        .items_center()
        .gap(z(8.))
        .p(z(8.))
        .rounded(z(2.))
        .when(shoppable, |d| {
            d.cursor_pointer()
                .hover(|s| s.bg(c(tok(idx::BACKGROUND_MOD_SUBTLE))))
                .on_click(move |_, _, cx: &mut App| {
                    e.update(cx, |a, cx| a.open_shop_product(product.clone(), cx))
                })
        })
        .when(!shoppable, |d| d.opacity(0.5).cursor_not_allowed())
        .child(
            div()
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(preview(l)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(z(14.))
                        .line_height(z(18.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c(tok(idx::TEXT_DEFAULT)))
                        .child(SharedString::from(l.name.clone())),
                )
                .children(type_label(l.kind).map(|t| {
                    div()
                        .text_size(z(12.))
                        .line_height(z(16.))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(c(tok(idx::TEXT_SUBTLE)))
                        .child(t)
                })),
        )
        .into_any_element()
}

pub fn contents(e: &gpui::Entity<PhoenixApp>, look: &Look) -> Vec<AnyElement> {
    match look {
        Look::Hidden => Vec::new(),
        Look::Loading(n) => (0..*n).map(skeleton).collect(),
        Look::Ready(v) => v.iter().enumerate().map(|(i, l)| row(e, l, i)).collect(),
    }
}

pub fn menu_item(app: &PhoenixApp, e: &gpui::Entity<PhoenixApp>, user: Id) -> Option<MenuItem> {
    let skus = skus(app, user);
    if skus.is_empty() {
        return None;
    }
    if button_experiment_cached() && app.people.modal == Some(user) {
        return None;
    }
    let look = state(&skus);
    let items = contents(e, &look)
        .into_iter()
        .map(MenuItem::Custom)
        .collect();
    Some(MenuItem::submenu(crate::t!("shop_look.title"), items))
}

pub fn button_items(app: &PhoenixApp, e: &gpui::Entity<PhoenixApp>, user: Id) -> Vec<MenuItem> {
    let look = state(&skus(app, user));
    if !renderable(&look) {
        return Vec::new();
    }
    contents(e, &look)
        .into_iter()
        .map(MenuItem::Custom)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sku(id: u64, kind: u64, shoppable: bool) -> LookSku {
        LookSku {
            sku: id,
            kind,
            name: format!("n{id}"),
            shoppable,
            item: serde_json::json!({"asset": "a"}),
            summary: String::new(),
            background: None,
            prices: serde_json::Value::Null,
        }
    }

    #[test]
    fn look_state_follows_the_fetch() {
        assert_eq!(state(&[]), Look::Hidden);
        assert_eq!(state(&[901, 902]), Look::Loading(2));
        set_loaded(vec![901, 902], vec![sku(901, 0, true)]);
        assert_eq!(state(&[901, 902]), Look::Ready(vec![sku(901, 0, true)]));
        assert!(renderable(&state(&[901, 902])));
        set_loaded(vec![903], Vec::new());
        assert!(!renderable(&state(&[903])));
    }

    #[test]
    fn nothing_to_buy_draws_no_button_or_menu() {
        assert!(!button_shown(true, &Look::Hidden));
        set_loaded(vec![904], Vec::new());
        assert!(!button_shown(true, &state(&[904])));
        assert!(!button_shown(false, &Look::Ready(vec![sku(905, 0, true)])));
        assert!(button_shown(true, &Look::Ready(vec![sku(905, 0, true)])));
        assert!(button_shown(true, &Look::Loading(1)));
    }

    #[test]
    fn rows_are_labelled_by_collectible_type() {
        assert!(
            type_label(0).is_some()
                && type_label(1).is_some()
                && type_label(2).is_some()
                && type_label(3).is_some()
        );
        assert!(type_label(9).is_none());
    }

    #[test]
    fn button_experiment_reads_bucket_one() {
        let h = phoenix_api::rest::experiments::murmur3(BUTTON_EXPERIMENT);
        set_button_experiment(&[(h, 1)]);
        assert!(button_experiment_cached());
        set_button_experiment(&[(h, 0)]);
        assert!(!button_experiment_cached());
    }
}
