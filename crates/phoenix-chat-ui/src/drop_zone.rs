use std::time::Instant;

use gpui::{
    AnimationExt, AnyElement, Div, IntoElement, ParentElement, SharedString, Styled, div,
    prelude::*,
};
use phoenix_theme::{generated::idx, z};

use crate::{
    panels::{DROP_ANIM_MS, DropCard, drop_scale},
    tk,
};

pub fn track_drop(
    el: gpui::Stateful<Div>,
    moved: impl Fn(bool, bool) -> bool + 'static,
) -> gpui::Stateful<Div> {
    el.on_drag_move::<gpui::ExternalPaths>(move |ev, window, _| {
        let inside = ev.bounds.contains(&ev.event.position);
        if moved(inside, window.modifiers().shift) {
            window.refresh();
        }
    })
}

pub fn drop_overlay(
    title: SharedString,
    group: &'static str,
    start: Option<Instant>,
    reduced: bool,
) -> AnyElement {
    let modal = div()
        .w(z(310.))
        .h(z(170.))
        .rounded(z(10.))
        .bg(tk(idx::BRAND_500))
        .flex();
    let modal = match start {
        Some(start) if start.elapsed().as_secs_f32() * 1000. < DROP_ANIM_MS => modal
            .with_animation(
                gpui::ElementId::Name(format!("drop-in-{group}-{start:?}").into()),
                gpui::Animation::new(std::time::Duration::from_millis(DROP_ANIM_MS as u64)),
                move |d, t| {
                    let ms = t * DROP_ANIM_MS;
                    let k = drop_scale(ms, reduced);
                    d.w(z(310. * k)).h(z(170. * k)).child(DropCard::new(
                        title.clone(),
                        Some(ms),
                        reduced,
                    ))
                },
            )
            .into_any_element(),
        _ => modal
            .child(DropCard::new(title, None, reduced))
            .into_any_element(),
    };
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .invisible()
        .drag_over::<gpui::ExternalPaths>(|s, _, _, _| s)
        .group_drag_over::<gpui::ExternalPaths>(group, |s| s.visible())
        .bg(tk(idx::OPACITY_BLACK_80))
        .flex()
        .items_center()
        .justify_center()
        .child(modal)
        .into_any_element()
}
