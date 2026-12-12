use crate::{app::PhoenixApp, model::Id, theme::z, voice::soundboard::Effect};
use gpui::{AnyElement, Context, SharedString, div, prelude::*};
use std::{
    cell::RefCell,
    time::{Duration, Instant},
};

thread_local! {
    static ACTIVE: RefCell<Vec<(Id, Instant, SharedString)>> = const { RefCell::new(Vec::new()) };
}

pub fn start(app: &PhoenixApp, effect: &Effect, cx: &mut Context<PhoenixApp>) {
    if cx.reduce_motion()
        || Some(effect.channel) != app.vc.voice_channel
        || effect.animation.is_none()
    {
        return;
    }
    let Some(token) = effect.emoji_name.clone() else {
        return;
    };
    let until = Instant::now() + Duration::from_millis(850);
    ACTIVE.with_borrow_mut(|active| {
        active.retain(|(user, end, _)| *end > Instant::now() && *user != effect.user);
        active.push((effect.user, until, token));
    });
    cx.notify();
}

pub fn clear() {
    ACTIVE.with_borrow_mut(Vec::clear);
}

pub fn has_effects() -> bool {
    ACTIVE.with_borrow_mut(|active| {
        active.retain(|(_, end, _)| *end > Instant::now());
        !active.is_empty()
    })
}

pub fn overlay(user: Id, w: f32, h: f32) -> Option<AnyElement> {
    ACTIVE.with_borrow(|active| {
        let (_, _, token) = active
            .iter()
            .find(|(id, end, _)| *id == user && *end > Instant::now())?;
        Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .text_size(z(w.min(h) * 0.45))
                .child(token.clone())
                .into_any_element(),
        )
    })
}
