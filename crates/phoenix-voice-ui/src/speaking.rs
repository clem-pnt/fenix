use gpui::{AnyElement, ParentElement, SharedString, Styled, div, prelude::*, px};
use phoenix_model::{ImageRef, User};

pub fn speaking_avatar_src(url: &str, play: bool) -> SharedString {
    if play {
        url.to_owned().into()
    } else {
        phoenix_media::static_variant(url)
    }
}

pub fn speaking_avatar(user: Option<&User>, size: f32, cdn: Option<u32>, play: bool) -> AnyElement {
    match user.map(|u| &u.avatar) {
        Some(ImageRef::Url(url)) if phoenix_media::is_animated(url) => {
            let url = cdn.map_or_else(|| url.clone(), |s| phoenix_media::with_cdn_size(url, s));
            let first = phoenix_media::lru::cached(gpui::img(speaking_avatar_src(&url, false)))
                .size(px(size))
                .rounded_full();
            let moving = play.then(|| {
                let mut im = gpui::img(url.clone());
                if let Some(cache) = phoenix_media::lru::chat() {
                    im = im.image_cache(&cache);
                }
                im.id(phoenix_media::anim_id(&url))
                    .absolute()
                    .inset_0()
                    .size(px(size))
                    .rounded_full()
            });
            div()
                .relative()
                .size(px(size))
                .flex_none()
                .rounded_full()
                .overflow_hidden()
                .child(first)
                .children(moving)
                .into_any_element()
        }
        _ => match cdn {
            Some(s) => phoenix_ui_kit::avatar::avatar_cdn(user, size, s),
            None => phoenix_ui_kit::avatar::avatar(user, size),
        },
    }
}

pub fn speaking_deco_avatar(user: Option<&User>, size: f32, play: bool) -> AnyElement {
    let face = speaking_avatar(user, size, None, play);
    match user.and_then(|u| u.decoration.clone()) {
        Some(deco) => div()
            .relative()
            .flex_none()
            .size(px(size))
            .child(face)
            .child(phoenix_ui_kit::deco::layer(
                phoenix_ui_kit::deco::src(&deco, play),
                size,
            ))
            .into_any_element(),
        None => face,
    }
}

#[cfg(test)]
mod tests {
    use super::speaking_avatar_src;

    #[test]
    fn silent_avatar_uses_the_first_frame() {
        let gif = "https://cdn.discordapp.com/avatars/1/a_ab.gif?size=80";
        assert_eq!(speaking_avatar_src(gif, true).as_ref(), gif);
        assert_eq!(
            speaking_avatar_src(gif, false).as_ref(),
            "https://cdn.discordapp.com/avatars/1/a_ab.png?size=80"
        );
    }
}
