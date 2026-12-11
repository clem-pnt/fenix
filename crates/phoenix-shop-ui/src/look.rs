use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
};

use gpui::{
    AnyElement, IntoElement, ObjectFit, ParentElement, SharedString, Styled, div, img, prelude::*,
};
use phoenix_api::rest::collectibles::LookSku;
use phoenix_backend::types::collectibles::Kind;
use phoenix_theme::{c, generated::idx, tok, z};

pub use crate::model::kind;

pub const BUTTON_EXPERIMENT: &str = "2026-11-shop-this-look-full-profile-button";
pub const PLACEHOLDER_AVATAR: &str = "https://cdn.discordapp.com/embed/avatars/0.png";

thread_local! {
    pub static LOOKS: RefCell<HashMap<Vec<u64>, Option<Vec<LookSku>>>> = RefCell::new(HashMap::new());
    pub static BUTTON_EXP: Cell<Option<bool>> = const { Cell::new(None) };
    pub static EXP_FETCHING: Cell<bool> = const { Cell::new(false) };
}

#[derive(Clone, Debug, PartialEq)]
pub enum Look {
    Hidden,
    Loading(usize),
    Ready(Vec<LookSku>),
}

pub fn state(skus: &[u64]) -> Look {
    if skus.is_empty() {
        return Look::Hidden;
    }
    match LOOKS.with(|l| l.borrow().get(skus).cloned()) {
        Some(Some(v)) => Look::Ready(v),
        _ => Look::Loading(skus.len()),
    }
}

pub fn set_loaded(skus: Vec<u64>, items: Vec<LookSku>) {
    LOOKS.with(|l| l.borrow_mut().insert(skus, Some(items)));
}

pub fn renderable(look: &Look) -> bool {
    match look {
        Look::Hidden => false,
        Look::Loading(_) => true,
        Look::Ready(v) => !v.is_empty(),
    }
}

pub fn set_button_experiment(list: &[(u32, i64)]) {
    BUTTON_EXP.with(|e| {
        e.set(Some(
            phoenix_api::rest::experiments::bucket(list, BUTTON_EXPERIMENT) == 1,
        ))
    });
}

pub fn button_experiment_cached() -> bool {
    BUTTON_EXP.with(Cell::get).unwrap_or(false)
}

pub fn type_label(k: u64) -> Option<SharedString> {
    Some(match kind(k)? {
        Kind::Decoration => phoenix_i18n::t!("shop_look.decoration"),
        Kind::Effect => phoenix_i18n::t!("shop_look.effect"),
        Kind::Nameplate => phoenix_i18n::t!("shop_look.nameplate"),
        Kind::Frame => phoenix_i18n::t!("shop_look.frame"),
    })
}

pub fn button_shown(experiment: bool, look: &Look) -> bool {
    experiment && renderable(look)
}

pub fn preview(l: &LookSku) -> AnyElement {
    let url =
        kind(l.kind).and_then(|k| phoenix_backend::types::collectibles::item_preview(k, &l.item));
    let r = z(4.);
    match kind(l.kind) {
        Some(Kind::Decoration) => div()
            .relative()
            .size(z(42.))
            .child(
                img(PLACEHOLDER_AVATAR)
                    .absolute()
                    .left(z(3.5))
                    .top(z(3.5))
                    .size(z(35.))
                    .rounded_full(),
            )
            .children(url.map(|u| img(u).absolute().left_0().top_0().size(z(42.))))
            .into_any_element(),
        Some(Kind::Nameplate) => div()
            .size(z(42.))
            .rounded(r)
            .overflow_hidden()
            .bg(c(tok(idx::MODAL_BACKGROUND)))
            .children(url.map(|u| img(u).size_full().object_fit(ObjectFit::Cover)))
            .into_any_element(),
        Some(Kind::Effect | Kind::Frame) => div()
            .w(z(42.))
            .h(z(52.))
            .rounded(r)
            .overflow_hidden()
            .bg(c(tok(idx::BACKGROUND_MOD_STRONG)))
            .children(url.map(|u| img(u).size_full().rounded(r).object_fit(ObjectFit::Cover)))
            .into_any_element(),
        None => div().into_any_element(),
    }
}

pub fn skeleton(ix: usize) -> AnyElement {
    div()
        .id(("shop-look-skeleton", ix))
        .flex()
        .items_center()
        .gap(z(8.))
        .p(z(8.))
        .child(
            div()
                .size(z(45.))
                .flex_none()
                .rounded(z(4.))
                .bg(c(tok(idx::BACKGROUND_MOD_MUTED))),
        )
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(z(8.))
                .child(
                    div()
                        .h(z(14.))
                        .w_full()
                        .rounded(z(4.))
                        .bg(c(tok(idx::BACKGROUND_MOD_MUTED))),
                )
                .child(
                    div()
                        .h(z(14.))
                        .w(gpui::relative(0.7))
                        .rounded(z(4.))
                        .bg(c(tok(idx::BACKGROUND_MOD_MUTED))),
                ),
        )
        .into_any_element()
}
