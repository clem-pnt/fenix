use std::sync::atomic::{AtomicBool, Ordering};

pub use phoenix_text::emoji::*;

use gpui::{
    AnyElement, App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, StyledImage,
    Window, div, img, prelude::*, px,
};

static ANIMATE_EMOJI: AtomicBool = AtomicBool::new(true);
static WINDOW_FOCUSED: AtomicBool = AtomicBool::new(true);

pub fn sync_motion(animate_emoji: bool, focused: bool) {
    ANIMATE_EMOJI.store(animate_emoji, Ordering::Relaxed);
    WINDOW_FOCUSED.store(focused, Ordering::Relaxed);
}

pub fn window_focused() -> bool {
    WINDOW_FOCUSED.load(Ordering::Relaxed)
}

pub fn animate_emoji() -> bool {
    ANIMATE_EMOJI.load(Ordering::Relaxed)
}

pub fn should_play(auto: bool, hovered: bool) -> bool {
    WINDOW_FOCUSED.load(Ordering::Relaxed)
        && ((auto && ANIMATE_EMOJI.load(Ordering::Relaxed)) || hovered)
}

#[derive(IntoElement)]
pub struct CustomEmojiImage {
    emoji: CustomEmoji,
    size: f32,
    auto: bool,
}

impl CustomEmojiImage {
    pub fn new(emoji: CustomEmoji, size: f32, auto: bool) -> Self {
        Self { emoji, size, auto }
    }
}

impl RenderOnce for CustomEmojiImage {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { emoji, size, auto } = self;
        let px_size = (size * 2.) as u32;
        let fb: SharedString = format!(":{}:", emoji.name).into();
        let text = move || {
            div()
                .text_size(px(size * 0.9))
                .child(fb.clone())
                .into_any_element()
        };
        let retry = move |src: Option<SharedString>| {
            let text = text.clone();
            move || match src.clone() {
                Some(u) => super::lru::cached(img(u))
                    .size(px(size))
                    .flex_none()
                    .with_fallback(text.clone())
                    .into_any_element(),
                None => text(),
            }
        };
        if !emoji.animated {
            let fallback = retry(emoji.unsized_url(false));
            return super::lru::cached(img(emoji.url(px_size)))
                .size(px(size))
                .flex_none()
                .with_fallback(fallback)
                .into_any_element();
        }
        let key = ("phx-emoji", emoji.id as usize);
        let hovered = window.use_keyed_state(key, cx, |_, _| false);
        let play = should_play(auto, *hovered.read(cx));
        let src = if play {
            emoji.url(px_size)
        } else {
            emoji.static_url(px_size)
        };
        let fallback = retry(emoji.unsized_url(play));
        let still = (play && !super::lru::ready(&src)).then(|| {
            super::lru::cached(img(emoji.static_url(px_size)))
                .absolute()
                .top_0()
                .left_0()
                .size(px(size))
        });
        div()
            .id(key)
            .flex_none()
            .relative()
            .size(px(size))
            .children(still)
            .on_hover(move |h, _, cx| {
                hovered.update(cx, |s, cx| {
                    if *s != *h {
                        *s = *h;
                        cx.notify();
                    }
                })
            })
            .child(
                super::lru::cached(img(src.clone()))
                    .id(gpui::ElementId::Name(src))
                    .size(px(size))
                    .with_fallback(fallback),
            )
            .into_any_element()
    }
}

pub fn emoji_element(token: &str, size: f32) -> AnyElement {
    emoji_element_with(token, size, true)
}

pub fn emoji_element_hover(token: &str, size: f32) -> AnyElement {
    emoji_element_with(token, size, false)
}

fn emoji_element_with(token: &str, size: f32, auto: bool) -> AnyElement {
    if let Some(e) = parse_custom(token) {
        return CustomEmojiImage::new(e, size, auto).into_any_element();
    }
    phoenix_text::fonts::ui_root(div())
        .text_size(px(size))
        .child(SharedString::from(token.to_owned()))
        .into_any_element()
}
