use gpui::{
    App, Div, FontWeight, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div,
};
use phoenix_theme::z;

#[derive(Clone, Debug, PartialEq)]
pub struct MenuItemTarget {
    pub sticker: bool,
    pub id: u64,
    pub image: Option<SharedString>,
    pub fav: Option<SharedString>,
}

pub fn sticker_id(url: &str) -> Option<u64> {
    let rest = &url[url.find("/stickers/")? + "/stickers/".len()..];
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    rest[..end].parse().ok()
}

pub const REPLYABLE: [u8; 21] = [
    0, 7, 19, 20, 23, 24, 25, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 45, 46, 69,
];
pub const FORWARDABLE: [u8; 5] = [0, 19, 20, 23, 35];
pub const UNDELETABLE: [u8; 11] = [1, 2, 3, 4, 5, 21, 35, 56, 57, 64, 68];
pub const USER_MESSAGE: [u8; 9] = [0, 19, 20, 23, 26, 41, 45, 47, 68];
pub const NON_REPORTABLE: u8 = 67;

pub fn wire_type(m: &phoenix_model::Message) -> u8 {
    use phoenix_model::MessageKind as K;
    if m.type_id != 0 {
        return m.type_id;
    }
    match m.kind {
        K::Default => 0,
        K::Reply => 19,
        K::Join => 7,
        K::Pin => 6,
        K::Boost(n) => 8 + n.min(3),
        K::ThreadCreated => 18,
        K::RecipientAdd(_) => 1,
        K::RecipientRemove(_) => 2,
        K::Call => 3,
        K::ChannelNameChange => 4,
        K::StageStart => 27,
        K::StageEnd => 28,
        K::StageSpeaker => 29,
        K::StageTopic => 31,
        K::PollResult(_) => 46,
        K::OtherSystem => u8::MAX,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TypeRules {
    pub reply: bool,
    pub forward: bool,
    pub thread: bool,
    pub pin: bool,
    pub delete: bool,
    pub report: bool,
    pub configure: bool,
}

pub fn type_rules(ty: u8) -> TypeRules {
    let user = USER_MESSAGE.contains(&ty);
    TypeRules {
        reply: REPLYABLE.contains(&ty),
        forward: FORWARDABLE.contains(&ty),
        thread: user,
        pin: user,
        delete: !UNDELETABLE.contains(&ty),
        report: ty != NON_REPORTABLE,
        configure: ty == 7,
    }
}

pub fn forum_bar_max_reactions(width: f32) -> usize {
    ((width - 280.) / 58.).floor().max(0.) as usize
}

pub const DROP_ANIM_MS: f32 = 1435.;

pub fn keyframes(stops: &[(f32, f32)], p: f32) -> f32 {
    let ease = phoenix_ui_kit::hover::cubic_bezier(0.25, 0.1, 0.25, 1.);
    let p = p.clamp(0., 1.);
    for w in stops.windows(2) {
        let ((t0, v0), (t1, v1)) = (w[0], w[1]);
        if p <= t1 {
            let k = if t1 > t0 {
                ease((p - t0) / (t1 - t0))
            } else {
                1.
            };
            return v0 + (v1 - v0) * k;
        }
    }
    stops.last().map_or(0., |s| s.1)
}

pub fn text_pose(ms: f32, delay: f32, dur: f32) -> (f32, f32) {
    let p = ((ms - delay) / dur).clamp(0., 1.);
    let k = keyframes(&[(0., 0.), (0.08334, 0.), (0.458, 1.), (1., 1.)], p);
    (k, -4. * (1. - k))
}

pub fn drop_scale(ms: f32, reduced: bool) -> f32 {
    if reduced {
        return 1.;
    }
    keyframes(
        &[
            (0., 0.99),
            (0.333334, 1.005),
            (0.541667, 0.995),
            (0.708334, 1.),
            (1., 1.),
        ],
        ms / 800.,
    )
}

fn drop_inner(title: SharedString, ms: Option<f32>, reduced: bool) -> Div {
    let ms = ms.filter(|_| !reduced);
    let (to, ty) = ms.map_or((1., 0.), |ms| text_pose(ms, 175., 1000.));
    let (io, iy) = ms.map_or((1., 0.), |ms| text_pose(ms, 185., 1250.));
    div()
        .flex_1()
        .min_w_0()
        .rounded(z(6.))
        .border_2()
        .border_dashed()
        .border_color(crate::tk(phoenix_theme::generated::idx::OPACITY_WHITE_40))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .child(gpui::img(phoenix_theme::icons::art::ember()).size(z(48.)))
        .child(
            div()
                .w_full()
                .relative()
                .top(z(ty))
                .opacity(to)
                .px(z(8.))
                .text_size(z(22.))
                .font_weight(FontWeight::BOLD)
                .text_color(gpui::white())
                .text_center()
                .child(title),
        )
        .child(
            div()
                .w_full()
                .relative()
                .top(z(iy))
                .opacity(io)
                .mt(z(4.))
                .px(z(8.))
                .text_size(z(12.))
                .line_height(z(16.))
                .text_color(gpui::white())
                .text_center()
                .child(phoenix_i18n::t!("chat.upload_hint")),
        )
}

#[derive(IntoElement)]
pub struct DropCard {
    title: SharedString,
    ms: Option<f32>,
    reduced: bool,
}

impl DropCard {
    pub fn new(title: SharedString, ms: Option<f32>, reduced: bool) -> Self {
        Self { title, ms, reduced }
    }
}

impl RenderOnce for DropCard {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        drop_inner(self.title, self.ms, self.reduced)
    }
}

pub fn reaction_token(r: &phoenix_model::Reaction) -> String {
    match r.emoji_id {
        Some(id) if phoenix_media::emoji::parse_custom(&r.emoji).is_none() => {
            format!("<:{}:{}>", r.emoji, id.0)
        }
        _ => r.emoji.to_string(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn drop_card_does_not_bounce_with_reduced_motion() {
        assert_eq!(super::drop_scale(0., true), 1.);
        assert!((super::drop_scale(0., false) - 0.99).abs() < 1e-4);
    }

    #[test]
    fn forum_toolbar_reaction_budget_follows_the_client_width_rule() {
        assert_eq!(super::forum_bar_max_reactions(100.), 0);
        assert_eq!(super::forum_bar_max_reactions(338.), 1);
        assert_eq!(super::forum_bar_max_reactions(400.), 2);
        assert_eq!(super::forum_bar_max_reactions(860.), 10);
    }

    #[test]
    fn message_menu_follows_the_client_message_type_sets() {
        use super::{TypeRules, type_rules, wire_type};
        let text = type_rules(0);
        assert_eq!(
            text,
            TypeRules {
                reply: true,
                forward: true,
                thread: true,
                pin: true,
                delete: true,
                report: true,
                configure: false
            }
        );
        let join = type_rules(7);
        assert!(
            join.reply
                && join.configure
                && join.delete
                && !join.forward
                && !join.thread
                && !join.pin
        );
        let pin = type_rules(6);
        assert!(!pin.reply && !pin.forward && !pin.pin && pin.delete);
        let added = type_rules(1);
        assert!(!added.reply && !added.delete);
        assert!(!type_rules(67).report);
        let join_msg = phoenix_model::Message {
            kind: phoenix_model::MessageKind::Join,
            ..Default::default()
        };
        assert_eq!(wire_type(&join_msg), 7);
        let typed = phoenix_model::Message {
            kind: phoenix_model::MessageKind::OtherSystem,
            type_id: 24,
            ..Default::default()
        };
        assert_eq!(wire_type(&typed), 24);
        assert!(type_rules(wire_type(&typed)).reply);
    }

    #[test]
    fn forum_post_reaction_keeps_custom_token() {
        let r = |emoji: &str, id: Option<u64>| phoenix_model::Reaction {
            emoji: emoji.to_string().into(),
            count: 1,
            me: false,
            emoji_id: id.map(phoenix_model::Id),
            ..Default::default()
        };
        assert_eq!(
            super::reaction_token(&r(
                "<:icon_vote_fleche_up:673309754604388380>",
                Some(673309754604388380)
            )),
            "<:icon_vote_fleche_up:673309754604388380>"
        );
        assert_eq!(
            super::reaction_token(&r(
                "<a:Content:1548639781192208474>",
                Some(1548639781192208474)
            )),
            "<a:Content:1548639781192208474>"
        );
        assert_eq!(super::reaction_token(&r("hihihi", Some(7))), "<:hihihi:7>");
        assert_eq!(super::reaction_token(&r("👍", None)), "👍");
        assert!(
            phoenix_media::emoji::parse_custom(&super::reaction_token(&r(
                "<a:Content:9>",
                Some(9)
            )))
            .unwrap()
            .animated
        );
    }
}
