use gpui::{
    AnyElement, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px,
};
use phoenix_backend::state::lists::SidebarRow;
use phoenix_model::{ChannelKind, Id};
use phoenix_theme::{c, generated::idx, space, tok, z};
pub use phoenix_ui_kit::count_badge::badge;
use phoenix_ui_kit::icon::{Icon, icon};

pub const ROW_RADIUS: f32 = 8.;

pub fn t(i: usize) -> gpui::Hsla {
    c(tok(i))
}

pub fn channel_icon(kind: ChannelKind) -> Icon {
    match kind {
        ChannelKind::Text | ChannelKind::Category => Icon::Hash,
        ChannelKind::Voice => Icon::Speaker,
        ChannelKind::Announcement => Icon::Megaphone,
        ChannelKind::Forum => Icon::Forum,
        ChannelKind::Stage => Icon::Stage,
    }
}

pub fn drop_empty_categories(
    rows: &[SidebarRow],
    collapsed: &std::collections::HashSet<Id>,
) -> Vec<SidebarRow> {
    rows.iter()
        .enumerate()
        .filter(|(i, r)| match r {
            SidebarRow::Category(cat) => {
                !collapsed.contains(cat) && matches!(rows.get(i + 1), Some(SidebarRow::Channel(_)))
            }
            _ => true,
        })
        .map(|(_, r)| *r)
        .collect()
}

#[derive(Clone)]
pub struct DraggedChannel {
    pub id: Id,
    pub name: SharedString,
}

impl gpui::Render for DraggedChannel {
    fn render(&mut self, _w: &mut gpui::Window, _cx: &mut gpui::Context<Self>) -> impl IntoElement {
        div()
            .h(z(32.))
            .px(z(8.))
            .rounded(z(4.))
            .flex()
            .items_center()
            .bg(t(idx::BACKGROUND_SURFACE_HIGH))
            .text_size(z(16.))
            .line_height(z(20.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(t(idx::INTERACTIVE_TEXT_ACTIVE))
            .opacity(0.8)
            .child(self.name.clone())
    }
}

pub fn reorder_line(after: bool) -> gpui::Div {
    let line = div()
        .absolute()
        .left(z(8.))
        .right_0()
        .h(z(4.))
        .rounded(z(2.))
        .bg(t(idx::GREEN_360))
        .shadow(vec![gpui::BoxShadow {
            color: t(idx::OPACITY_BLACK_40),
            offset: gpui::point(px(0.), px(0.)),
            blur_radius: z(3.),
            spread_radius: px(0.),
            inset: false,
        }]);
    if after {
        line.bottom(z(-2.))
    } else {
        line.top(z(-2.))
    }
}

pub fn text_badge(label: SharedString, bg: usize, fg: usize) -> gpui::Div {
    div()
        .relative()
        .flex_none()
        .flex()
        .items_center()
        .px(z(8.))
        .rounded_full()
        .bg(t(bg))
        .text_color(t(fg))
        .text_size(z(12.))
        .line_height(z(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(SharedString::from(label.to_uppercase()))
}

pub fn lock_icon_name(kind: ChannelKind) -> Option<&'static str> {
    Some(match kind {
        ChannelKind::Text => "text-lock",
        ChannelKind::Voice => "voice-lock",
        ChannelKind::Announcement => "announcement-lock",
        ChannelKind::Forum => "forum-lock",
        ChannelKind::Stage => "stage-lock",
        ChannelKind::Category => return None,
    })
}

pub fn channel_icon_override(kind: ChannelKind, rules: bool, locked: bool) -> Option<&'static str> {
    if rules {
        Some("rules-channel")
    } else {
        lock_icon_name(kind).filter(|_| locked)
    }
}

pub fn decorated_icon(
    kind: ChannelKind,
    special: Option<&'static str>,
    color: gpui::Hsla,
    locked: bool,
    nsfw: bool,
    bg: gpui::Hsla,
) -> AnyElement {
    div()
        .relative()
        .size(z(20.))
        .flex_none()
        .map(
            |d| match special.or_else(|| channel_icon_override(kind, false, locked && !nsfw)) {
                Some(name) => d.child(
                    gpui::svg()
                        .path(phoenix_theme::icons::path(name))
                        .size(z(20.))
                        .flex_none()
                        .text_color(color),
                ),
                None => d.child(icon(channel_icon(kind), 20., color)),
            },
        )
        .when(nsfw, |d| {
            d.child(
                div()
                    .absolute()
                    .right(z(-3.))
                    .top(z(-3.))
                    .size(z(11.))
                    .rounded_full()
                    .bg(bg)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(z(9.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(color)
                    .child("!"),
            )
        })
        .into_any_element()
}

pub fn user_limit_pill(users: u32, limit: u32) -> AnyElement {
    let cell = |txt: String| {
        div()
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .text_size(z(12.))
            .line_height(z(16.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(t(idx::INTERACTIVE_TEXT_DEFAULT))
            .child(txt)
    };
    let slant = gpui::canvas(
        |_, _, _| {},
        |b, _, window, _| {
            let (x, y, h) = (
                f32::from(b.origin.x),
                f32::from(b.origin.y),
                f32::from(b.size.height),
            );
            let w = f32::from(b.size.width);
            let mut pb = gpui::PathBuilder::fill();
            pb.move_to(gpui::point(gpui::px(x + w), gpui::px(y)));
            pb.line_to(gpui::point(gpui::px(x + w), gpui::px(y + h)));
            pb.line_to(gpui::point(gpui::px(x), gpui::px(y + h)));
            pb.close();
            if let Ok(p) = pb.build() {
                window.paint_path(p, t(idx::BACKGROUND_MOD_STRONG));
            }
        },
    )
    .absolute()
    .top_0()
    .left(z(-6.))
    .w(z(6.))
    .h_full();
    div()
        .flex_none()
        .ml(z(12.))
        .pr(z(4.))
        .child(
            div()
                .h(z(20.))
                .flex()
                .overflow_hidden()
                .rounded(z(phoenix_theme::generated::global::RADIUS_MD))
                .border_1()
                .border_color(t(idx::BORDER_NORMAL))
                .bg(t(idx::BACKGROUND_BASE_LOW))
                .child(
                    cell(format!("{users:02}"))
                        .when(users < 100 && limit < 100, |d| d.w(z(28.)))
                        .px(z(4.)),
                )
                .child(
                    cell(format!("{limit:02}"))
                        .relative()
                        .min_w(z(20.))
                        .pl(z(2.))
                        .pr(z(4.))
                        .rounded_r(z(phoenix_theme::generated::global::RADIUS_MD - 1.))
                        .bg(t(idx::BACKGROUND_MOD_STRONG))
                        .child(slant),
                ),
        )
        .into_any_element()
}

pub fn top_line(e: impl IntoElement, connected: bool) -> AnyElement {
    if connected {
        div()
            .self_start()
            .mt(z(4.))
            .h(z(space::channels_name_lh()))
            .flex()
            .items_center()
            .flex_none()
            .child(e)
            .into_any_element()
    } else {
        e.into_any_element()
    }
}

pub fn dm_row_h() -> f32 {
    [38., 42., 48.][phoenix_theme::density() as usize]
}
