use std::time::Duration;

use gpui::{
    AnyElement, FontWeight, ImageSource, ParentElement, SharedString, Styled, div, img, prelude::*,
};
use phoenix_backend::types::home::InvitePreview;
use phoenix_model::{Id, ImageRef};
use phoenix_theme::{generated::idx, z};

pub use crate::tk;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct InviteLink {
    pub code: String,
    pub event: Option<Id>,
}

const HOSTS: [&str; 3] = [
    "discord.gg/",
    "discord.com/invite/",
    "discordapp.com/invite/",
];

const SUBDOMAINS: [&str; 3] = ["www.", "ptb.", "canary."];

fn strip_code(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix("```") {
            match r.find("```") {
                Some(end) => {
                    rest = &r[end + 3..];
                    out.push(' ');
                }
                None => {
                    out.push_str(rest);
                    break;
                }
            }
        } else if let Some(r) = rest.strip_prefix('`') {
            match r.find('`') {
                Some(end) => {
                    rest = &r[end + 1..];
                    out.push(' ');
                }
                None => {
                    out.push_str(rest);
                    break;
                }
            }
        } else {
            let ch = rest.chars().next().unwrap_or(' ');
            out.push(ch);
            rest = &rest[ch.len_utf8()..];
        }
    }
    out
}

fn host_boundary(text: &str, at: usize) -> bool {
    let before = &text[..at];
    let before = SUBDOMAINS
        .iter()
        .find_map(|s| before.strip_suffix(s))
        .unwrap_or(before);
    before
        .chars()
        .next_back()
        .is_none_or(|ch| !(ch.is_alphanumeric() || matches!(ch, '.' | '-' | '_' | '@')))
}

pub fn links(content: &str) -> Vec<InviteLink> {
    let text = strip_code(content);
    let mut found: Vec<(usize, InviteLink)> = Vec::new();
    let instance = phoenix_api::instance::invite_prefix();
    for host in HOSTS.iter().copied().chain(instance.as_deref()) {
        let mut from = 0;
        while let Some(off) = text[from..].find(host) {
            let at = from + off;
            from = at + host.len();
            if !host_boundary(&text, at) {
                continue;
            }
            let tail = &text[from..];
            let code: String = tail
                .chars()
                .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '-')
                .collect();
            if code.is_empty() || code.len() > 32 {
                continue;
            }
            let after = &tail[code.len()..];
            let event = after
                .strip_prefix('?')
                .map(|q| {
                    q.split(|ch: char| ch.is_whitespace() || matches!(ch, '>' | ')' | '#'))
                        .next()
                        .unwrap_or_default()
                })
                .and_then(|q| q.split('&').find_map(|kv| kv.strip_prefix("event=")))
                .and_then(|v| v.parse::<u64>().ok())
                .map(Id);
            found.push((at, InviteLink { code, event }));
        }
    }
    found.sort_by_key(|(at, _)| *at);
    let mut out: Vec<InviteLink> = Vec::new();
    for (_, l) in found {
        if !out.contains(&l) {
            out.push(l);
        }
    }
    out
}

pub fn retry_delay(attempt: u32) -> Duration {
    Duration::from_secs((2u64 << attempt.min(5)).min(60))
}

pub fn text(size: f32, lh: f32, weight: FontWeight, color: usize) -> gpui::Div {
    div()
        .text_size(z(size))
        .line_height(z(lh))
        .font_weight(weight)
        .text_color(tk(color))
}

pub fn wrapper() -> gpui::Div {
    div()
        .mt(z(2.))
        .w_full()
        .max_w(z(432.))
        .min_w(z(160.))
        .p(z(16.))
        .rounded(z(8.))
        .border_1()
        .border_color(tk(idx::BORDER_SUBTLE))
        .bg(tk(idx::BACKGROUND_SURFACE_HIGH))
        .flex()
        .flex_col()
}

pub fn title(t: SharedString) -> gpui::Div {
    text(14., 18., FontWeight::MEDIUM, idx::TEXT_MUTED)
        .mb(z(12.))
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .child(t)
}

pub fn body() -> gpui::Div {
    div().flex().flex_wrap().items_center().gap(z(16.))
}

pub fn header_line(icon: Option<AnyElement>, info: gpui::Div) -> gpui::Div {
    div()
        .flex_1()
        .min_w(z(1.))
        .flex()
        .items_center()
        .gap(z(16.))
        .children(icon)
        .child(info)
}

pub fn info(
    name: AnyElement,
    detail: Option<AnyElement>,
    title_color: usize,
    title_weight: FontWeight,
    gap: f32,
) -> gpui::Div {
    div()
        .flex_1()
        .min_w(z(1.))
        .flex()
        .flex_col()
        .justify_center()
        .child(
            text(16., 20., title_weight, title_color)
                .mb(z(gap))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(name),
        )
        .children(detail)
}

pub fn resolving_offset(t: f32) -> f32 {
    let seg = if t < 0.5 { t * 2. } else { 2. - t * 2. };
    -380. * (1. - phoenix_ui_kit::hover::cubic_bezier(0.42, 0., 0.58, 1.)(seg))
}

pub fn shimmer_band(key: usize, x: f32) -> impl IntoElement {
    use gpui::AnimationExt as _;
    let (edge, mid) = if phoenix_theme::is_light() {
        (tk(idx::PRIMARY_100), tk(idx::PRIMARY_200))
    } else {
        (tk(idx::PRIMARY_600), tk(idx::PRIMARY_500))
    };
    let half = |a: gpui::Hsla, b: gpui::Hsla| {
        div()
            .w(z(380.))
            .h_full()
            .flex_none()
            .bg(gpui::linear_gradient(
                90.,
                gpui::linear_color_stop(a, 0.),
                gpui::linear_color_stop(b, 1.),
            ))
    };
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .w(z(760.))
        .flex()
        .child(half(edge, mid))
        .child(half(mid, edge))
        .with_animation(
            ("invite-resolving", key),
            gpui::Animation::new(Duration::from_secs(4)).repeat(),
            move |d, t| d.left(z(resolving_offset(t) - x)),
        )
}

pub fn shimmer_piece(key: usize, x: f32, y: f32, w: f32, h: f32, r: f32) -> gpui::Div {
    div()
        .absolute()
        .left(z(x))
        .top(z(y))
        .w(z(w))
        .h(z(h))
        .rounded(z(r))
        .overflow_hidden()
        .child(shimmer_band(key, x))
}

pub fn resolving() -> AnyElement {
    let mask = div()
        .relative()
        .h(z(50.))
        .min_w(z(259.))
        .flex_basis(z(259.))
        .flex_grow(1000.)
        .flex_shrink_0();
    wrapper()
        .child(title(phoenix_i18n::t!("invite.card.resolving")))
        .child(
            div()
                .w_full()
                .overflow_hidden()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(z(16.))
                .child(
                    mask.child(shimmer_piece(0, 0., 0., 50., 50., 16.))
                        .child(shimmer_piece(1, 59., 6., 130., 20., 3.))
                        .child(shimmer_piece(2, 59., 30., 200., 16., 3.)),
                )
                .child(
                    div()
                        .relative()
                        .flex_grow(1.)
                        .flex_shrink_0()
                        .min_w(z(66.))
                        .h(z(38.))
                        .rounded(z(3.))
                        .overflow_hidden()
                        .child(shimmer_band(3, 0.)),
                ),
        )
        .into_any_element()
}

pub fn invalid(own: bool) -> AnyElement {
    let (head, detail) = if own {
        (
            phoenix_i18n::t!("invite.card.sent_but"),
            phoenix_i18n::t!("invite.card.try_new"),
        )
    } else {
        (
            phoenix_i18n::t!("invite.card.invited_but"),
            phoenix_i18n::t!("invite.card.ask_new"),
        )
    };
    let icon = div()
        .size(z(48.))
        .flex_none()
        .rounded(z(12.))
        .border_1()
        .border_color(tk(idx::OPACITY_RED_12))
        .bg(tk(idx::OPACITY_RED_12))
        .flex()
        .items_center()
        .justify_center()
        .child(
            gpui::svg()
                .path(phoenix_theme::icons::path("server/envelope"))
                .size(z(26.))
                .text_color(tk(idx::ICON_FEEDBACK_CRITICAL)),
        );
    wrapper()
        .child(title(head))
        .child(
            body().child(header_line(
                Some(icon.into_any_element()),
                info(
                    phoenix_i18n::t!("invite.card.invalid").into_any_element(),
                    Some(
                        text(14., 16., FontWeight::NORMAL, idx::INTERACTIVE_TEXT_DEFAULT)
                            .child(detail)
                            .into_any_element(),
                    ),
                    idx::TEXT_FEEDBACK_CRITICAL,
                    FontWeight::MEDIUM,
                    4.,
                ),
            )),
        )
        .into_any_element()
}

pub fn grouped(n: u64) -> String {
    let sep = if phoenix_i18n::locale().starts_with("fr") {
        "\u{202f}"
    } else {
        ","
    };
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push_str(sep);
        }
        out.push(ch);
    }
    out
}

pub fn members_label(n: u64) -> SharedString {
    if n == 1 {
        phoenix_i18n::t!("invite.card.member_one", n = grouped(n))
    } else {
        phoenix_i18n::t!("invite.card.members", n = grouped(n))
    }
}

pub fn established(guild: Id) -> SharedString {
    use chrono::Datelike;
    let ms = (guild.0 >> 22) as i64 + 1_420_070_400_000;
    let Some(d) = chrono::DateTime::from_timestamp_millis(ms) else {
        return SharedString::default();
    };
    let month = phoenix_i18n::t(&format!("month_short.{}", d.month()), &[]);
    phoenix_i18n::t!(
        "invite.card.established",
        date = format!("{month} {}", d.year())
    )
}

pub fn group_name(name: Option<&str>, recipients: &[SharedString]) -> SharedString {
    if let Some(n) = name.filter(|n| !n.is_empty()) {
        return n.to_owned().into();
    }
    match recipients {
        [] => phoenix_i18n::t!("invite.card.unnamed"),
        [a] => a.clone(),
        [a, b] => phoenix_i18n::t!("invite.card.names_two", first = a, second = b),
        [a, b, d] => phoenix_i18n::t!("invite.card.names_three", first = a, second = b, third = d),
        [a, b, ..] => phoenix_i18n::t!("invite.card.names_many", first = a, second = b),
    }
}

pub fn round_icon(src: Option<&ImageRef>, size: f32) -> Option<AnyElement> {
    match src {
        Some(ImageRef::Url(u)) => Some(
            img(ImageSource::from(u.clone()))
                .size(z(size))
                .flex_none()
                .rounded_full()
                .into_any_element(),
        ),
        _ => None,
    }
}

pub fn guild_icon(p: &InvitePreview, size: f32, radius: f32, acronym_px: f32) -> AnyElement {
    match &p.guild_icon {
        Some(ImageRef::Url(u)) => img(ImageSource::from(u.clone()))
            .size(z(size))
            .flex_none()
            .rounded(z(radius))
            .into_any_element(),
        _ => div()
            .size(z(size))
            .flex_none()
            .rounded(z(radius))
            .bg(tk(idx::BACKGROUND_BASE_LOWEST))
            .flex()
            .items_center()
            .justify_center()
            .text_size(z(acronym_px))
            .font_weight(FontWeight::MEDIUM)
            .text_color(tk(idx::TEXT_STRONG))
            .child(phoenix_model::acronym(&p.guild_name))
            .into_any_element(),
    }
}

pub fn dot(online: bool) -> gpui::Div {
    div()
        .size(z(8.))
        .flex_none()
        .rounded_full()
        .bg(tk(if online {
            idx::TEXT_STATUS_ONLINE
        } else {
            idx::TEXT_STATUS_OFFLINE
        }))
}

pub fn is_voice_or_thread(t: Option<u8>) -> bool {
    matches!(t, Some(2 | 10 | 11 | 12 | 13))
}

fn mix(a: u32, b: u32, t: f32) -> [u8; 3] {
    let ch = |v: u32, s: u32| ((v >> s) & 0xff) as f32;
    let m = |s: u32| {
        (ch(a, s) + (ch(b, s) - ch(a, s)) * t)
            .round()
            .clamp(0., 255.) as u8
    };
    [m(16), m(8), m(0)]
}

pub fn radial_banner_pixel(base: u32, light: u32, x: f32, y: f32) -> [u8; 3] {
    let dx = (x - 0.501) / 1.0543;
    let dy = (y - 1.2705) / 1.2705;
    let r = (dx * dx + dy * dy).sqrt();
    let t = ((r - 0.2065) / (0.8516 - 0.2065)).clamp(0., 1.);
    mix(light, base, t)
}

pub fn verified_badge() -> AnyElement {
    div()
        .flex_none()
        .min_w(z(20.))
        .flex()
        .justify_center()
        .child(
            div()
                .relative()
                .size(z(18.))
                .child(
                    gpui::svg()
                        .path(phoenix_theme::icons::path("guild/flower-star"))
                        .size_full()
                        .text_color(tk(idx::GREEN_360)),
                )
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            gpui::svg()
                                .path(phoenix_theme::icons::path("check-small"))
                                .size(z(13.))
                                .text_color(gpui::white()),
                        ),
                ),
        )
        .into_any_element()
}

pub fn games_layout(n: usize) -> (usize, Option<usize>) {
    if n <= 5 { (n, None) } else { (5, Some(n - 5)) }
}

pub fn parse_hex(s: &str) -> Option<u32> {
    u32::from_str_radix(s.trim_start_matches('#'), 16)
        .ok()
        .filter(|_| s.trim_start_matches('#').len() == 6)
}

#[cfg(test)]
mod tests {
    #[test]
    fn default_banner_gradient_matches_the_client() {
        let base = 0x000000;
        let light = phoenix_ui_kit::color::lab_shift(base, 31.5);
        let ch = |v: u32, s: u32| (v >> s) & 0xff;
        assert!((ch(light, 16) as i32 - 74).abs() <= 2, "{light:06x}");
        let bottom = super::radial_banner_pixel(base, light, 0.5, 1.0);
        assert!(
            (i32::from(bottom[0]) - ch(light, 16) as i32).abs() <= 2,
            "{bottom:?}"
        );
        assert_eq!(super::radial_banner_pixel(base, light, 0.5, 0.0), [0, 0, 0]);
    }

    #[test]
    fn games_row_shows_five_then_a_count() {
        assert_eq!(super::games_layout(1), (1, None));
        assert_eq!(super::games_layout(5), (5, None));
        assert_eq!(super::games_layout(6), (5, Some(1)));
        assert_eq!(super::games_layout(7), (5, Some(2)));
    }

    #[test]
    fn resolving_shimmer_follows_the_keyframes() {
        assert!((super::resolving_offset(0.) + 380.).abs() < 0.01);
        assert!(super::resolving_offset(0.5).abs() < 0.01);
        assert!((super::resolving_offset(1.) + 380.).abs() < 0.01);
        assert!((super::resolving_offset(0.25) + 190.).abs() < 0.5);
        assert!(super::resolving_offset(0.1) < -380. * 0.85);
    }

    use super::*;

    fn codes(s: &str) -> Vec<(String, Option<u64>)> {
        links(s)
            .into_iter()
            .map(|l| (l.code, l.event.map(|e| e.0)))
            .collect()
    }

    #[test]
    fn finds_invite_links() {
        assert_eq!(
            codes("https://discord.gg/cS8CHeVv"),
            vec![("cS8CHeVv".into(), None)]
        );
        assert_eq!(
            codes("viens <https://discord.com/invite/abc-1?event=42> ou discord.gg/xyz"),
            vec![("abc-1".into(), Some(42)), ("xyz".into(), None)]
        );
        assert_eq!(
            codes("https://ptb.discord.com/invite/p1 et canary.discord.com/invite/p1"),
            vec![("p1".into(), None)]
        );
        assert_eq!(
            codes("https://discordapp.com/invite/old"),
            vec![("old".into(), None)]
        );
        assert!(codes("notdiscord.gg/abc").is_empty());
        assert!(codes("`discord.gg/code` and ```\ndiscord.gg/block\n```").is_empty());
        assert!(codes("https://discord.gg/").is_empty());
        assert_eq!(codes("discord.gg/a discord.gg/a"), vec![("a".into(), None)]);
        assert_eq!(
            codes("https://discord.gg/ev?foo=1&event=7"),
            vec![("ev".into(), Some(7))]
        );
    }

    #[test]
    fn group_names_follow_the_client() {
        let n = |v: &[&str]| {
            group_name(
                None,
                &v.iter()
                    .map(|s| SharedString::from(s.to_string()))
                    .collect::<Vec<_>>(),
            )
            .to_string()
        };
        assert_eq!(n(&[]), "Unnamed");
        assert_eq!(n(&["a"]), "a");
        assert_eq!(n(&["a", "b"]), "a, b");
        assert_eq!(n(&["a", "b", "c"]), "a, b, and c");
        assert_eq!(n(&["a", "b", "c", "d"]), "a, b and others");
        assert_eq!(group_name(Some("Team"), &[]).to_string(), "Team");
    }

    #[test]
    fn member_counts_and_dates() {
        assert_eq!(members_label(1).to_string(), "1 Member");
        assert_eq!(members_label(12).to_string(), "12 Members");
        assert_eq!(members_label(1234).to_string(), "1,234 Members");
        assert_eq!(
            established(Id(1427645329775263756)).to_string(),
            "Est. Oct 2025"
        );
    }
}
