use std::time::Duration;

use gpui::{
    Animation, AnimationExt, FontWeight, ParentElement, SharedString, Styled, Window, div,
    prelude::*,
};
use phoenix_model::Id;
use phoenix_theme::{Palette, c, generated::idx, z};

use crate::tk;

pub fn blend_tag(under: gpui::Hsla) -> (gpui::Hsla, gpui::Hsla) {
    let (t, u) = (tk(idx::TEXT_DEFAULT).to_rgb(), under.to_rgb());
    let mix = |a: f32, b: f32| {
        if phoenix_theme::is_light() {
            a * b
        } else {
            1. - (1. - a) * (1. - b)
        }
    };
    let bg = gpui::Rgba {
        r: mix(t.r, u.r),
        g: mix(t.g, u.g),
        b: mix(t.b, u.b),
        a: 1.,
    };
    (bg.into(), under)
}

pub fn upload_tag(text: SharedString, under: gpui::Hsla) -> gpui::Div {
    let (bg, fg) = blend_tag(under);
    div()
        .mr(z(4.))
        .p(z(3.))
        .rounded(z(3.))
        .bg(bg)
        .text_color(fg)
        .text_size(z(10.))
        .line_height(z(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text)
}

pub fn upload_tags(alt: bool, spoiler: bool, under: gpui::Hsla) -> gpui::Div {
    div()
        .absolute()
        .bottom(z(6.))
        .left(z(3.))
        .flex()
        .when(alt, |d| {
            d.child(upload_tag(phoenix_i18n::t!("chat.alt_badge"), under))
        })
        .when(spoiler, |d| {
            d.child(upload_tag(
                phoenix_i18n::t!("chat.spoiler").to_uppercase().into(),
                under,
            ))
        })
}

pub fn can_create_poll(channel_permissions: Option<u64>, guild_permissions: Option<u64>) -> bool {
    guild_permissions.is_none_or(|guild| {
        phoenix_backend::perms::has_perm(channel_permissions.unwrap_or(guild), 1 << 49)
    })
}

pub fn char_count(premium: bool, len: i64) -> (i64, bool) {
    let max = if premium { 4000 } else { 2000 };
    let remaining = max - len;
    (
        remaining,
        remaining <= max / 10 || (premium && len > 2000 && remaining >= 0),
    )
}

pub fn too_long(premium: bool, text: &str) -> bool {
    char_count(premium, text.chars().count() as i64).0 < 0
}

pub fn should_show_send_button(enabled: bool, blocked: bool) -> bool {
    enabled && !blocked
}

thread_local! {
    pub static TEXT_AREA_W: std::cell::Cell<f32> = const { std::cell::Cell::new(0.) };
}

pub fn full_buttons() -> bool {
    let w = TEXT_AREA_W.with(std::cell::Cell::get);
    w <= 0. || w >= 450.
}

thread_local! {
    pub static LAST_SENT: std::cell::RefCell<std::collections::HashMap<Id, std::time::Instant>> = Default::default();
}

pub fn note_sent(ch: Id) {
    LAST_SENT.with(|m| {
        m.borrow_mut().insert(ch, std::time::Instant::now());
    });
}

pub fn format_cooldown(secs: u64) -> String {
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

thread_local! {
    pub static EMPHASIZED: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

pub fn emphasized() -> bool {
    EMPHASIZED.with(|e| e.get().is_some_and(|t| t.elapsed().as_millis() < 1000))
}

pub fn slowmode_tip(secs: u32) -> String {
    slowmode_tip_in(secs, false)
}

pub fn slowmode_tip_in(secs: u32, post: bool) -> String {
    let (h, m, s) = (secs / 3600, secs % 3600 / 60, secs % 60);
    let one = |n: u32| {
        if phoenix_i18n::locale() == "fr" {
            n < 2
        } else {
            n == 1
        }
    };
    let part = |n: u32, k: &str| -> String {
        if n == 0 {
            String::new()
        } else {
            phoenix_i18n::t(
                &format!("chat.slowmode_{k}{}", if one(n) { "_one" } else { "" }),
                &[("n", &n.to_string())],
            )
            .to_string()
        }
    };
    let prefix = if post {
        phoenix_i18n::t!("forum.slowmode_tip")
    } else {
        phoenix_i18n::t!("chat.slowmode_tip")
    };
    let sep: SharedString = if post {
        phoenix_i18n::t!("forum.slowmode_sep")
    } else {
        " ".into()
    };
    if h > 0 {
        format!(
            "{prefix}{} {}{sep}{}",
            part(h, "h"),
            part(m, "m"),
            part(s, "s")
        )
    } else if m > 0 {
        format!("{prefix}{}{sep}{}", part(m, "m"), part(s, "s"))
    } else {
        let k = match (post, one(secs)) {
            (false, true) => "chat.slowmode_s_alone_one",
            (false, false) => "chat.slowmode_s_alone",
            (true, true) => "chat.slowmode_s_one",
            (true, false) => "chat.slowmode_s",
        };
        format!(
            "{prefix}{}.",
            phoenix_i18n::t(k, &[("n", &secs.to_string())])
        )
    }
}

pub fn dot_timing(reduced: bool) -> (u64, f32) {
    if reduced { (2400, 24.) } else { (1200, 12.) }
}

pub fn dot_frame(i: usize, t: f32, steps: f32) -> (f32, f32) {
    let p = (t + 1.0 - i as f32 * 0.125).rem_euclid(1.0);
    let step = |x: f32| (x * steps).floor() / steps;
    let k = if p < 0.25 {
        step(p / 0.25)
    } else if p < 0.5 {
        1. - step((p - 0.25) / 0.25)
    } else {
        0.
    };
    (0.32 + 0.68 * k, 0.8 + 0.2 * k)
}

thread_local! {
    pub static DOTS_BOX_W: std::cell::Cell<f32> = const { std::cell::Cell::new(f32::MAX) };
}

pub fn text_w(window: &Window, text: &str, weight: FontWeight) -> f32 {
    let mut font = phoenix_text::richtext::ui_font();
    font.weight = weight;
    let run = gpui::TextRun {
        len: text.len(),
        font,
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    f32::from(
        window
            .text_system()
            .layout_line(text, z(12.), &[run], None)
            .width,
    )
}

pub const TEXT_LIFT: f32 = 1.;

pub fn text_pad_y() -> f32 {
    ((56. - 22. * phoenix_theme::font_scale()) / 2.).max(0.)
}

pub fn typing_bar(
    names: Vec<SharedString>,
    window: &Window,
    error: Option<SharedString>,
    cooldown: Option<gpui::AnyElement>,
) -> gpui::Div {
    let bold = |s: SharedString| {
        div()
            .flex_none()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(tk(idx::TEXT_DEFAULT))
            .child(s)
    };
    let mut line = div()
        .flex()
        .items_center()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .ml(z(phoenix_theme::space::md() + 8.));
    let full_w = || -> f32 {
        let (strong, rest): (Vec<&str>, String) = match names.as_slice() {
            [a] => (
                vec![&a[..]],
                phoenix_i18n::t!("chat.typing_suffix_one").to_string(),
            ),
            [a, b] => (
                vec![&a[..], &b[..]],
                format!(
                    "{}{}",
                    phoenix_i18n::t!("chat.typing_and"),
                    phoenix_i18n::t!("chat.typing_suffix_many")
                ),
            ),
            [a, b, c3] => (
                vec![&a[..], &b[..], &c3[..]],
                format!(
                    ", {}{}",
                    phoenix_i18n::t!("chat.typing_comma_and"),
                    phoenix_i18n::t!("chat.typing_suffix_many")
                ),
            ),
            _ => (vec![], String::new()),
        };
        strong
            .iter()
            .map(|t| text_w(window, t, FontWeight::SEMIBOLD))
            .sum::<f32>()
            + text_w(window, &rest, FontWeight::MEDIUM)
    };
    let box_w = DOTS_BOX_W.with(|w| w.get());
    let overflow = (1..=3).contains(&names.len())
        && box_w > f32::from(z(56.))
        && full_w() + f32::from(z(56.)) > box_w;
    match names.as_slice() {
        [] => {}
        _ if overflow => {
            line = line
                .child(bold(phoenix_i18n::t!("chat.typing_multiple")))
                .child(phoenix_i18n::t!("chat.typing_suffix_multiple"))
        }
        [a] => {
            line = line
                .child(bold(a.clone()))
                .child(phoenix_i18n::t!("chat.typing_suffix_one"))
        }
        [a, b] => {
            line = line
                .child(bold(a.clone()))
                .child(phoenix_i18n::t!("chat.typing_and"))
                .child(bold(b.clone()))
                .child(phoenix_i18n::t!("chat.typing_suffix_many"))
        }
        [a, b, c3] => {
            line = line
                .child(bold(a.clone()))
                .child(", ")
                .child(bold(b.clone()))
                .child(phoenix_i18n::t!("chat.typing_comma_and"))
                .child(bold(c3.clone()))
                .child(phoenix_i18n::t!("chat.typing_suffix_many"))
        }
        _ => {
            line = line
                .child(bold(phoenix_i18n::t!("chat.typing_several")))
                .child(phoenix_i18n::t!("chat.typing_suffix_many"))
        }
    }
    let active = !names.is_empty();
    let (period, steps) = dot_timing(phoenix_base::prefs::reduced_motion());
    let dot = |i: usize| {
        div()
            .size(z(7.))
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .rounded_full()
                    .bg(tk(idx::TEXT_DEFAULT))
                    .with_animation(
                        ("typing-dot", i),
                        Animation::new(Duration::from_millis(period)).repeat(),
                        move |d, t| {
                            let (o, s) = dot_frame(i, t, steps);
                            d.size(z(7. * s)).opacity(o)
                        },
                    ),
            )
    };
    div()
        .h(z(24.))
        .pl(z(phoenix_theme::space::md()))
        .flex()
        .items_center()
        .text_size(z(12.))
        .line_height(z(16.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(tk(idx::TEXT_SUBTLE))
        .child(
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .flex()
                .items_center()
                .pl(z(8.))
                .child(
                    gpui::canvas(
                        |b, _, _| DOTS_BOX_W.with(|w| w.set(f32::from(b.size.width))),
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .top_0()
                    .left_0()
                    .w_full()
                    .h_full(),
                )
                .when(active, |d| {
                    d.child(
                        div()
                            .flex_none()
                            .flex()
                            .items_center()
                            .gap(z(2.))
                            .child(dot(0))
                            .child(dot(1))
                            .child(dot(2)),
                    )
                    .child(line)
                }),
        )
        .when_some(error, |d, err| {
            d.child(div().text_color(c(Palette::RED)).text_ellipsis().child(err))
        })
        .children(cooldown)
}

#[cfg(test)]
mod tests {
    #[test]
    fn poll_creation_uses_channel_permission_overrides() {
        let send_polls = 1 << 49;
        assert!(super::can_create_poll(None, None));
        assert!(super::can_create_poll(None, Some(send_polls)));
        assert!(!super::can_create_poll(Some(0), Some(send_polls)));
        assert!(super::can_create_poll(Some(send_polls), Some(0)));
        assert!(super::can_create_poll(Some(1 << 3), Some(0)));
    }

    use super::{
        char_count, dot_frame, dot_timing, format_cooldown, should_show_send_button, too_long,
    };

    #[test]
    fn send_button_requires_enabled_nonempty_sendable_draft() {
        assert!(!should_show_send_button(false, false));
        assert!(should_show_send_button(true, false));
        assert!(!should_show_send_button(true, true));
    }

    #[test]
    fn typing_dots_follow_the_keyframes() {
        assert_eq!(dot_frame(0, 0.0, 12.), (0.32, 0.8));
        assert_eq!(dot_frame(0, 0.25, 12.), (1.0, 1.0));
        assert_eq!(dot_frame(0, 0.6, 12.), (0.32, 0.8));
        assert_eq!(dot_frame(1, 0.375, 12.), (1.0, 1.0));
    }

    #[test]
    fn reduced_motion_dots_run_slower_with_finer_steps() {
        assert_eq!(dot_timing(false), (1200, 12.));
        assert_eq!(dot_timing(true), (2400, 24.));
        let coarse = dot_frame(0, 0.012, 12.);
        let fine = dot_frame(0, 0.012, 24.);
        assert_eq!(coarse, (0.32, 0.8));
        assert!(fine.0 > 0.32);
    }

    #[test]
    fn counter_follows_the_client() {
        assert_eq!(char_count(false, 1799), (201, false));
        assert_eq!(char_count(false, 1800), (200, true));
        assert_eq!(char_count(false, 2100), (-100, true));
        assert_eq!(char_count(true, 2000), (2000, false));
        assert_eq!(char_count(true, 2001), (1999, true));
        assert_eq!(char_count(true, 3600), (400, true));
    }

    #[test]
    fn send_limit_counts_characters() {
        assert!(!too_long(false, &"a".repeat(2000)));
        assert!(too_long(false, &"a".repeat(2001)));
        assert!(!too_long(false, &"я".repeat(2000)));
        assert!(!too_long(false, &"字".repeat(2000)));
        assert!(too_long(false, &"字".repeat(2001)));
        assert!(!too_long(true, &"a".repeat(4000)));
        assert!(too_long(true, &"a".repeat(4001)));
        assert!(!too_long(true, &"я".repeat(4000)));
    }

    #[test]
    fn cooldown_text() {
        assert_eq!(format_cooldown(5), "0:05");
        assert_eq!(format_cooldown(125), "2:05");
        assert_eq!(format_cooldown(3725), "1:02:05");
    }

    #[test]
    fn slowmode_tooltip_follows_the_client_strings() {
        if phoenix_i18n::locale() == "fr" {
            assert!(super::slowmode_tip(10).ends_with("toutes les 10\u{a0}secondes."));
            assert!(super::slowmode_tip(60).ends_with("toutes les 1\u{a0}minute "));
            assert!(super::slowmode_tip(1).ends_with("toutes les secondes."));
            assert!(
                super::slowmode_tip(3725).ends_with("1\u{a0}heure 2\u{a0}minutes 5\u{a0}secondes")
            );
        } else {
            assert_eq!(
                super::slowmode_tip(10),
                "Slowmode is enabled. Members can send one message every 10 seconds."
            );
            assert_eq!(
                super::slowmode_tip(60),
                "Slowmode is enabled. Members can send one message every 1 minute "
            );
            assert!(super::slowmode_tip(7200).ends_with("every 2 hours  "));
        }
    }

    #[test]
    fn post_slowmode_tooltip_uses_the_post_strings() {
        let tip = super::slowmode_tip_in(90, true);
        if phoenix_i18n::locale() == "fr" {
            assert!(tip.contains("créer un post"));
            assert!(tip.ends_with("1\u{a0}minute et 30\u{a0}secondes"));
        } else {
            assert_eq!(
                tip,
                "Slowmode is enabled. Members can create one post every 1 minute and 30 seconds"
            );
        }
    }
}
