use gpui::{
    AnyElement, App, FontWeight, ParentElement, SharedString, Styled, div, img, prelude::*, px,
};
use phoenix_backend::types::pickers::GuildEmoji;
use phoenix_media::emoji::emoji_element;
use std::rc::Rc;

use gpui::{Context, Window};
use phoenix_backend::backend::Backend;
use phoenix_host::AppHost;
use phoenix_model::{Guild, ImageRef};
use phoenix_text::emoji_table as emoji;
use phoenix_theme::generated::idx;
use phoenix_ui_kit::{
    icon::{Icon, icon},
    tag::Tag as _,
};

pub use crate::item::PickItem;
use crate::{
    parts::{section_header, tk},
    state::Pickers,
};

pub const COLS: usize = 9;
pub const CELL: f32 = 48.;
pub const EMOJI_PX: f32 = 40.;
pub const FREQUENT: usize = 42;
pub const NEWLY_GREEN: u32 = 0x2d7d46;
pub const NEWLY_BADGE_H: f32 = 16.;
pub const NEWLY_SECTION_PB: f32 = 20.;

#[derive(Clone, Debug, PartialEq)]
pub enum SectionIcon {
    Top,
    Frequent,
    Guild(ImageRef, SharedString),
    Category(usize),
}

#[derive(Clone, Debug)]
pub struct Section {
    pub title: SharedString,
    pub icon: SectionIcon,
    pub first_row: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Header(usize),
    Cells { start: usize, end: usize },
}

#[derive(Default)]
pub struct Grid {
    pub items: Vec<PickItem>,
    pub rows: Vec<Row>,
    pub sections: Vec<Section>,
    pub guild_names: Vec<(phoenix_model::Id, SharedString)>,
    pub premium: bool,
    pub current_guild: Option<phoenix_model::Id>,
    pub top: std::ops::Range<usize>,
    pub newly: std::ops::Range<usize>,
    pub newly_unseen: std::ops::Range<usize>,
    pub newly_newest: Option<phoenix_model::Id>,
}

impl Grid {
    pub fn locked(&self, item: &PickItem) -> bool {
        match item {
            PickItem::Unicode(_) => false,
            PickItem::Custom(e) => {
                !e.available || (!self.premium && Some(e.guild) != self.current_guild)
            }
        }
    }

    pub fn section_locked(&self, si: usize) -> bool {
        let Some(SectionIcon::Guild(..)) = self.sections.get(si).map(|s| &s.icon) else {
            return false;
        };
        let first = self.sections[si].first_row;
        self.rows[first..]
            .iter()
            .take_while(|r| !matches!(r, Row::Header(h) if *h != si))
            .find_map(|r| {
                if let Row::Cells { start, .. } = r {
                    self.items.get(*start)
                } else {
                    None
                }
            })
            .is_some_and(|it| self.locked(it))
    }

    pub fn push_section(
        &mut self,
        title: SharedString,
        icon: SectionIcon,
        items: Vec<PickItem>,
        header: bool,
    ) {
        if items.is_empty() {
            return;
        }
        let si = self.sections.len();
        self.sections.push(Section {
            title,
            icon,
            first_row: self.rows.len(),
        });
        if header {
            self.rows.push(Row::Header(si));
        }
        let base = self.items.len();
        let n = items.len();
        self.items.extend(items);
        for chunk in (0..n).step_by(COLS) {
            self.rows.push(Row::Cells {
                start: base + chunk,
                end: base + (chunk + COLS).min(n),
            });
        }
    }

    pub fn row_of(&self, item: usize) -> Option<usize> {
        self.rows
            .iter()
            .position(|r| matches!(r, Row::Cells { start, end } if (*start..*end).contains(&item)))
    }

    pub fn vertical(&self, item: usize, down: bool) -> usize {
        let Some(r) = self.row_of(item) else {
            return item;
        };
        let Row::Cells { start, .. } = self.rows[r] else {
            return item;
        };
        let col = item - start;
        let mut ix = r;
        loop {
            ix = if down {
                if ix + 1 >= self.rows.len() {
                    return item;
                }
                ix + 1
            } else {
                if ix == 0 {
                    return item;
                }
                ix - 1
            };
            if let Row::Cells { start, end } = self.rows[ix] {
                return (start + col).min(end - 1);
            }
        }
    }

    pub fn section_at_row(&self, row: usize) -> usize {
        self.sections
            .iter()
            .rposition(|s| s.first_row <= row)
            .unwrap_or(0)
    }
}

pub const TOP_ROW: usize = 9;
pub const NEWLY_ADDED_DAYS: i64 = 60;
pub const NEWLY_ADDED_MAX: usize = 3;

pub fn top_section(
    top_ids: &[phoenix_model::Id],
    guild_emojis: &[GuildEmoji],
    all: &[&GuildEmoji],
    now_ms: i64,
) -> (Vec<PickItem>, usize) {
    let cutoff = ((now_ms - NEWLY_ADDED_DAYS * 86_400_000 - 1_420_070_400_000).max(0) as u64) << 22;
    let mut newly: Vec<GuildEmoji> = guild_emojis
        .iter()
        .filter(|e| e.id.0 >= cutoff)
        .cloned()
        .collect();
    newly.sort_by_key(|e| std::cmp::Reverse(e.id));
    newly.truncate(NEWLY_ADDED_MAX);
    let mut top: Vec<PickItem> = top_ids
        .iter()
        .filter(|id| !newly.iter().any(|n| n.id == **id))
        .filter_map(|id| {
            all.iter()
                .find(|e| e.id == *id)
                .map(|e| PickItem::Custom((*e).clone()))
        })
        .collect();
    top.truncate(TOP_ROW.saturating_sub(newly.len()));
    let n_top = top.len();
    top.extend(newly.into_iter().map(PickItem::Custom));
    (top, n_top)
}

pub fn item_element(item: &PickItem, tone: u8, size: f32) -> AnyElement {
    match item {
        PickItem::Unicode(ix) => emoji_element(&emoji::toned(*ix, tone), size),
        PickItem::Custom(e) => phoenix_media::emoji::emoji_element(&e.token(), size),
    }
}

pub fn item_element_hover(item: &PickItem, tone: u8, size: f32) -> AnyElement {
    match item {
        PickItem::Unicode(ix) => emoji_element(&emoji::toned(*ix, tone), size),
        PickItem::Custom(e) => phoenix_media::emoji::emoji_element_hover(&e.token(), size),
    }
}

pub fn section_icon(icon: &SectionIcon) -> Option<AnyElement> {
    let fg = tk(idx::TEXT_DEFAULT);
    match icon {
        SectionIcon::Top => Some(
            gpui::svg()
                .path(phoenix_theme::icons::path("picker/trophy"))
                .size(px(16.))
                .flex_none()
                .text_color(fg)
                .into_any_element(),
        ),
        SectionIcon::Frequent => Some(
            gpui::svg()
                .path(phoenix_theme::icons::path("picker/clock"))
                .size(px(16.))
                .flex_none()
                .text_color(fg)
                .into_any_element(),
        ),
        SectionIcon::Guild(ImageRef::Url(u), _) => Some(
            img(u.clone())
                .size(px(16.))
                .rounded(px(4.))
                .flex_none()
                .into_any_element(),
        ),
        SectionIcon::Guild(..) => None,
        SectionIcon::Category(cat) => Some(emoji_element(emoji::CATEGORY_ICON[*cat], 16.)),
    }
}

pub fn lock_badge() -> impl IntoElement {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .size(px(20.))
                .rounded(px(2.))
                .bg(tk(idx::OPACITY_BLACK_60))
                .flex()
                .items_center()
                .justify_center()
                .child(icon(Icon::Lock, 14., tk(idx::ICON_STRONG))),
        )
}

pub fn rail() -> gpui::Stateful<gpui::Div> {
    div()
        .id("picker-rail")
        .w(px(48.))
        .flex_none()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .items_center()
        .pt(px(8.))
}

pub fn rail_shell(list: impl IntoElement, shortcut: impl IntoElement) -> gpui::Div {
    div()
        .w(px(48.))
        .flex_none()
        .h_full()
        .rounded_bl(px(8.))
        .bg(tk(idx::BACKGROUND_BASE_LOWER))
        .when(phoenix_theme::high_contrast(), |d| {
            d.border_r_1().border_color(tk(idx::BORDER_SUBTLE))
        })
        .flex()
        .flex_col()
        .node("navigation", || "picker-category-rail".into())
        .child(list)
        .child(
            div()
                .h(px(48.))
                .flex_none()
                .border_t_1()
                .border_color(tk(idx::BORDER_NORMAL))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .child(shortcut),
        )
}

pub fn rail_pill(active: bool) -> impl IntoElement {
    div()
        .absolute()
        .left(px(-8.))
        .top_0()
        .bottom_0()
        .w(px(8.))
        .flex()
        .items_center()
        .when(active, |d| {
            d.child(
                div()
                    .w(px(4.))
                    .h(px(24.))
                    .rounded_r(px(12.))
                    .bg(tk(idx::INTERACTIVE_TEXT_ACTIVE)),
            )
        })
}

pub fn rail_item(
    id: (&'static str, usize),
    guild: bool,
    active: bool,
    mb: f32,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .relative()
        .size(px(32.))
        .flex_none()
        .mb(px(mb))
        .rounded(px(if guild { 8. } else { 4. }))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(!guild && active, |d| d.bg(tk(idx::BACKGROUND_BASE_LOW)))
        .when(!guild && !active, |d| {
            d.hover(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_HOVER)))
        })
        .node_opt("button", phoenix_ui_kit::tag::seq("picker-category-item"))
        .child(rail_pill(active))
}

pub fn rail_guild_icon(icon: &ImageRef, acronym: &SharedString) -> AnyElement {
    match icon {
        ImageRef::Url(u) => img(u.clone())
            .size(px(32.))
            .rounded(px(8.))
            .into_any_element(),
        _ => div()
            .size(px(32.))
            .rounded(px(8.))
            .bg(tk(idx::BACKGROUND_BASE_LOW))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(12.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(tk(idx::TEXT_DEFAULT))
            .child(acronym.clone())
            .into_any_element(),
    }
}

pub fn rail_lock() -> impl IntoElement {
    div()
        .absolute()
        .right(px(-1.))
        .bottom(px(-1.))
        .size(px(16.))
        .rounded_full()
        .bg(tk(idx::BACKGROUND_BASE_LOW))
        .border_1()
        .border_color(tk(idx::BACKGROUND_BASE_LOWEST))
        .flex()
        .items_center()
        .justify_center()
        .child(icon(Icon::Lock, 10., tk(idx::INTERACTIVE_TEXT_DEFAULT)))
}

pub fn inspector(
    graphic: Option<AnyElement>,
    title: Option<SharedString>,
    from: Option<SharedString>,
    trailing: Option<AnyElement>,
) -> gpui::Div {
    let mut text = div().ml(px(8.)).flex_1().min_w_0().flex().flex_col();
    if let Some(t) = title {
        text = text.child(
            div()
                .text_size(px(16.))
                .line_height(px(20.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(tk(idx::TEXT_DEFAULT))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .node("text", || "picker-inspector-name".into())
                .child(t),
        );
    }
    if let Some(g) = from {
        let full = phoenix_i18n::t!("picker.from", g = g);
        let (pre, _) = full.split_once(g.as_ref()).unwrap_or((full.as_ref(), ""));
        text = text.child(
            div()
                .flex()
                .text_size(px(12.))
                .line_height(px(16.))
                .text_color(tk(idx::INTERACTIVE_TEXT_DEFAULT))
                .overflow_hidden()
                .whitespace_nowrap()
                .child(SharedString::from(pre.to_owned()))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(g)),
        );
    }
    div()
        .h(px(48.))
        .flex_none()
        .px(px(16.))
        .bg(tk(idx::BACKGROUND_BASE_LOWER))
        .border_t_1()
        .border_color(tk(idx::BORDER_NORMAL))
        .flex()
        .items_center()
        .node("footer", || "picker-inspector".into())
        .children(graphic.map(|g| {
            div()
                .size(px(28.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .child(g)
        }))
        .child(text)
        .children(trailing)
}

pub fn newly_badge() -> gpui::Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(6.))
        .px(px(8.))
        .py(px(4.))
        .rounded(px(4.))
        .bg(gpui::linear_gradient(
            268.26,
            gpui::linear_color_stop(gpui::rgb(0x097d8d), 0.),
            gpui::linear_color_stop(gpui::rgb(0x5ea455), 1.),
        ))
        .child(
            gpui::svg()
                .path(phoenix_theme::icons::path("picker/sparkle"))
                .size(px(14.))
                .flex_none()
                .text_color(gpui::white()),
        )
        .child(
            div()
                .text_size(px(14.))
                .line_height(px(18.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(tk(idx::TEXT_OVERLAY_LIGHT))
                .child(phoenix_i18n::t!("picker.newly_added").to_uppercase()),
        )
}

pub fn popular_badge() -> gpui::Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(6.))
        .px(px(8.))
        .py(px(4.))
        .rounded(px(4.))
        .bg(gpui::linear_gradient(
            268.26,
            gpui::linear_color_stop(gpui::rgb(0xbf5151), 0.),
            gpui::linear_color_stop(gpui::rgb(0xda7e40), 1.),
        ))
        .child(
            gpui::svg()
                .path(phoenix_theme::icons::path("picker/fire"))
                .size(px(14.))
                .flex_none()
                .text_color(gpui::white()),
        )
        .child(
            div()
                .text_size(px(14.))
                .line_height(px(18.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(gpui::white())
                .child(phoenix_i18n::t!("picker.popular").to_uppercase()),
        )
}

pub const BURST_SPRING: gpui::SpringConfig = gpui::SpringConfig::new(750., 70., 2.5);

pub fn build<H: AppHost>(app: &H, query: &str, reaction: bool, cx: &App) -> Grid {
    let mut guilds: Vec<&Guild> = app.guilds().iter().collect();
    if let Some(sel) = app.selected_guild() {
        guilds.sort_by_key(|g| g.id != sel);
    }
    let customs: Vec<(&Guild, Vec<GuildEmoji>)> = guilds
        .into_iter()
        .map(|g| (g, app.backend().guild_emojis(g.id)))
        .filter(|(_, e)| !e.is_empty())
        .collect();
    let mut grid = Grid {
        guild_names: customs
            .iter()
            .map(|(g, _)| (g.id, g.name.clone()))
            .collect(),
        premium: app.backend().has_premium(),
        current_guild: app.selected_guild(),
        ..Default::default()
    };
    let q = query.trim().trim_matches(':').to_lowercase();
    if q.is_empty() {
        let now = chrono::Utc::now().timestamp();
        if !reaction
            && let Some(g) = app.selected_guild()
            && let Some(ids) = cx
                .try_global::<Pickers>()
                .and_then(|p| p.top_emojis.get(&g))
                .map(|(_, ids)| ids.clone())
        {
            let own: &[GuildEmoji] = customs
                .iter()
                .find(|(gg, _)| gg.id == g)
                .map(|(_, es)| es.as_slice())
                .unwrap_or(&[]);
            let all: Vec<&GuildEmoji> = customs.iter().flat_map(|(_, es)| es.iter()).collect();
            let now_ms = chrono::Utc::now().timestamp_millis();
            let (mut items, n_top) = top_section(&ids, own, &all, now_ms);
            if !items.is_empty() {
                let name = app
                    .guilds()
                    .iter()
                    .find(|x| x.id == g)
                    .map(|x| x.name.clone())
                    .unwrap_or_default();
                let newly: Vec<PickItem> = items.split_off(n_top);
                grid.newly_newest = newly.first().and_then(|it| {
                    if let PickItem::Custom(e) = it {
                        Some(e.id)
                    } else {
                        None
                    }
                });
                let prefs = cx.try_global::<Pickers>().map(|p| &p.prefs);
                let unseen = |it: &PickItem| match (it, prefs) {
                    (PickItem::Custom(e), Some(p)) => {
                        p.is_newer_than_last_seen(g.0, e.id.0, now_ms)
                    }
                    (PickItem::Custom(_), None) => true,
                    _ => false,
                };
                let (fresh, seen): (Vec<PickItem>, Vec<PickItem>) =
                    newly.into_iter().partition(|it| unseen(it));
                let start = grid.items.len();
                grid.top = start..start + n_top;
                grid.newly = start + n_top..start + n_top + seen.len() + fresh.len();
                grid.newly_unseen = start + n_top + seen.len()..grid.newly.end;
                items.extend(seen);
                items.extend(fresh);
                grid.push_section(
                    phoenix_i18n::t!("picker.top_guild", g = name),
                    SectionIcon::Top,
                    items,
                    true,
                );
            }
        }
        let mut freq: Vec<PickItem> = Vec::new();
        if let Some(f) = cx.try_global::<Pickers>().and_then(|p| p.frecency.as_ref()) {
            for key in if reaction { &f.reactions } else { &f.emojis } {
                let item = match key.parse::<u64>() {
                    Ok(id) => customs
                        .iter()
                        .flat_map(|(_, es)| es)
                        .find(|e| e.id.0 == id)
                        .cloned()
                        .map(PickItem::Custom),
                    Err(_) => emoji::by_shortcode(key)
                        .or_else(|| emoji::index_of(key))
                        .map(PickItem::Unicode),
                };
                if let Some(it) = item
                    && !freq.contains(&it)
                {
                    freq.push(it);
                }
                if freq.len() >= FREQUENT {
                    break;
                }
            }
        }
        for it in cx
            .try_global::<Pickers>()
            .map(|p| p.prefs.frequent(FREQUENT, now))
            .unwrap_or_default()
        {
            if freq.len() >= FREQUENT {
                break;
            }
            if !freq.contains(&it) {
                freq.push(it);
            }
        }
        grid.push_section(
            phoenix_i18n::t!("picker.frequent"),
            SectionIcon::Frequent,
            freq,
            true,
        );
        for (g, es) in customs {
            let items = es.into_iter().map(PickItem::Custom).collect();
            grid.push_section(
                g.name.clone(),
                SectionIcon::Guild(g.icon.clone(), g.acronym.clone()),
                items,
                true,
            );
        }
        for cat in 0..emoji::CATEGORIES.len() {
            let items = (0..emoji::EMOJI.len())
                .filter(|&i| emoji::EMOJI[i].3 as usize == cat)
                .map(PickItem::Unicode)
                .collect();
            grid.push_section(
                phoenix_i18n::t(&format!("emoji.cat.{cat}"), &[]),
                SectionIcon::Category(cat),
                items,
                true,
            );
        }
    } else {
        let mut custom: Vec<(u8, GuildEmoji)> = customs
            .into_iter()
            .flat_map(|(_, es)| es)
            .filter_map(|e| emoji::name_score(&e.name.to_lowercase(), &q).map(|s| (s, e)))
            .collect();
        custom.sort_by_key(|(s, _)| *s);
        let mut items: Vec<PickItem> = custom
            .into_iter()
            .map(|(_, e)| PickItem::Custom(e))
            .collect();
        items.extend(emoji::search(&q, 300).into_iter().map(PickItem::Unicode));
        grid.push_section(
            phoenix_i18n::t!("picker.results"),
            SectionIcon::Frequent,
            items,
            false,
        );
    }
    grid
}

pub type OnHoverCell = Rc<dyn Fn(usize, &mut Window, &mut App)>;
pub type OnPick = Rc<dyn Fn(PickItem, bool, &mut Window, &mut App)>;

pub struct CellEvents {
    pub hover: OnHoverCell,
    pub pick: OnPick,
}

thread_local! {
    static HOVER_SINCE: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

pub fn render_row(ix: usize, ev: &CellEvents, cx: &mut App) -> AnyElement {
    let p = cx.global::<Pickers>();
    let Some(op) = p.open.as_ref() else {
        return div().into_any_element();
    };
    let tone = p.prefs.tone;
    let last_of_section = !matches!(op.grid.rows.get(ix + 1), Some(Row::Cells { .. }));
    match op.grid.rows.get(ix).copied() {
        Some(Row::Header(si)) => {
            let s = &op.grid.sections[si];
            section_header(section_icon(&s.icon), s.title.clone()).into_any_element()
        }
        Some(Row::Cells { start, end }) => {
            let selected = op.selected;
            let newly = op.grid.newly.clone();
            let guild = op.grid.current_guild;
            let newest = op.grid.newly_newest;
            let cell = |i: usize| {
                let (hover, pick) = (ev.hover.clone(), ev.pick.clone());
                let item = op.grid.items[i].clone();
                let is_sel = i == selected;
                let locked = op.grid.locked(&item);
                let is_newly = newly.contains(&i);
                div()
                    .id(("emoji-cell", i))
                    .relative()
                    .size(px(CELL))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .cursor_pointer()
                    .when(is_sel, |d| {
                        if phoenix_theme::is_light() {
                            d.bg(tk(idx::BACKGROUND_BASE_LOW))
                                .border_1()
                                .border_color(tk(idx::BORDER_SUBTLE))
                        } else {
                            d.bg(tk(idx::INTERACTIVE_BACKGROUND_SELECTED))
                        }
                    })
                    .on_hover(move |h, w, cx| {
                        if is_newly {
                            let since =
                                HOVER_SINCE.with(|c| c.replace((*h).then(std::time::Instant::now)));
                            if !*h
                                && since.is_some_and(|t| {
                                    t.elapsed() >= std::time::Duration::from_millis(250)
                                })
                                && let (Some(g), Some(n)) = (guild, newest)
                                && cx.has_global::<Pickers>()
                            {
                                cx.global_mut::<Pickers>().prefs.newly_acknowledge(
                                    g.0,
                                    n.0,
                                    chrono::Utc::now().timestamp_millis(),
                                );
                            }
                        }
                        if *h {
                            hover(i, w, cx);
                        }
                    })
                    .when(!locked, |d| {
                        let item = item.clone();
                        d.on_click(move |ev, w, cx| pick(item.clone(), ev.modifiers().shift, w, cx))
                    })
                    .child(
                        div()
                            .when(locked, |d| d.opacity(0.3))
                            .child(item_element_hover(&item, tone, EMOJI_PX)),
                    )
                    .when(locked, |d| d.child(lock_badge()))
            };
            let unseen = op.grid.newly_unseen.clone();
            let hl = unseen.start.max(start)..unseen.end.min(end);
            let badge_row = !hl.is_empty();
            let mut row = div()
                .flex()
                .items_start()
                .pl(px(8.))
                .when(last_of_section, |d| {
                    d.pb(px(if badge_row { NEWLY_SECTION_PB } else { 12. }))
                });
            let before = if badge_row {
                start..hl.start
            } else {
                start..end
            };
            for i in before {
                row = row.child(cell(i));
            }
            if badge_row {
                let align_right = hl.start > start;
                let one = hl.len() == 1;
                let mut boxed = div().flex().border_1().border_color(gpui::rgb(NEWLY_GREEN));
                boxed = if one {
                    boxed.rounded_t(px(4.))
                } else if align_right {
                    boxed.rounded_t(px(4.)).rounded_bl(px(4.))
                } else {
                    boxed.rounded_t(px(4.)).rounded_br(px(4.))
                };
                for i in hl.clone() {
                    boxed = boxed.child(cell(i));
                }
                let badge = div()
                    .absolute()
                    .bottom(px(-NEWLY_BADGE_H))
                    .when(align_right, |d| d.right_0())
                    .when(!align_right, |d| d.left_0())
                    .min_w(px(CELL + 2.))
                    .h(px(NEWLY_BADGE_H))
                    .rounded_b(px(4.))
                    .bg(gpui::rgb(NEWLY_GREEN))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        gpui::svg()
                            .path(phoenix_theme::icons::path("picker/sparkle"))
                            .size(px(12.))
                            .mr(px(2.))
                            .flex_none()
                            .text_color(gpui::white()),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(tk(idx::TEXT_OVERLAY_LIGHT))
                            .whitespace_nowrap()
                            .child(phoenix_i18n::t!("picker.newly_badge").to_uppercase()),
                    );
                row = row.child(div().relative().flex().flex_col().child(boxed).child(badge));
            }
            if badge_row {
                for i in hl.end..end {
                    row = row.child(cell(i));
                }
            }
            row.into_any_element()
        }
        None => div().into_any_element(),
    }
}

pub fn tone_button<H: 'static>(cx: &mut Context<H>) -> AnyElement {
    let p = cx.global::<Pickers>();
    let tone = p.prefs.tone;
    let open = p.open.as_ref().is_some_and(|o| o.tone_open);
    let mut el = div().relative().size(px(38.)).flex_none().child(
        div()
            .id("tone-button")
            .size(px(38.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(4.))
            .cursor_pointer()
            .on_click(cx.listener(|_, _, _, cx| {
                if let Some(op) = cx.global_mut::<Pickers>().open.as_mut() {
                    op.tone_open = !op.tone_open;
                }
                cx.notify();
            }))
            .child(emoji_element(
                &emoji::with_tone(emoji::TONE_PREVIEW, tone),
                24.,
            )),
    );
    if open {
        let mut menu = div()
            .absolute()
            .top(px(-1.))
            .right(px(-1.))
            .w(px(40.))
            .rounded(px(4.))
            .bg(tk(idx::BACKGROUND_SURFACE_HIGHER))
            .border_1()
            .border_color(tk(idx::BORDER_SUBTLE))
            .flex()
            .flex_col();
        let order = std::iter::once(tone).chain((0..=5u8).filter(move |t| *t != tone));
        for t in order {
            menu = menu.child(
                div()
                    .id(("tone", t as usize))
                    .size(px(38.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .cursor_pointer()
                    .hover(|s| s.bg(tk(idx::INTERACTIVE_BACKGROUND_HOVER)))
                    .on_click(cx.listener(move |_, _, _, cx| {
                        let p = cx.global_mut::<Pickers>();
                        p.prefs.set_tone(t);
                        if let Some(op) = p.open.as_mut() {
                            op.tone_open = false;
                        }
                        cx.notify();
                    }))
                    .child(emoji_element(
                        &emoji::with_tone(emoji::TONE_PREVIEW, t),
                        24.,
                    )),
            );
        }
        el = el.child(gpui::deferred(menu).with_priority(1));
    }
    el.into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid_of(sizes: &[usize]) -> Grid {
        let mut g = Grid::default();
        let mut n = 0;
        for &s in sizes {
            let items = (n..n + s).map(PickItem::Unicode).collect();
            n += s;
            g.push_section("x".into(), SectionIcon::Frequent, items, true);
        }
        g
    }

    #[test]
    fn rows_and_navigation() {
        let g = grid_of(&[11, 4]);
        assert_eq!(g.rows.len(), 5);
        assert_eq!(g.row_of(10), Some(2));
        assert_eq!(g.vertical(1, true), 10);
        assert_eq!(g.vertical(8, true), 10);
        assert_eq!(g.vertical(10, true), 12);
        assert_eq!(g.vertical(12, false), 10);
        assert_eq!(g.vertical(0, false), 0);
        assert_eq!(g.section_at_row(3), 1);
    }

    fn ge(id: u64) -> GuildEmoji {
        GuildEmoji {
            id: phoenix_model::Id(id),
            name: "e".into(),
            animated: false,
            guild: phoenix_model::Id(1),
            available: true,
        }
    }

    #[test]
    fn top_section_mixes_top_and_newly_added_like_the_client() {
        let now_ms = 1_764_000_000_000i64;
        let snow = |ms: i64| ((ms - 1_420_070_400_000) as u64) << 22;
        let old: Vec<GuildEmoji> = (1..=12)
            .map(|i| ge(snow(now_ms - 400 * 86_400_000) + i))
            .collect();
        let fresh = ge(snow(now_ms - 86_400_000));
        let mut own = old.clone();
        own.push(fresh.clone());
        let all: Vec<&GuildEmoji> = own.iter().collect();
        let ids: Vec<phoenix_model::Id> = old.iter().rev().map(|e| e.id).collect();
        let (items, n_top) = top_section(&ids, &own, &all, now_ms);
        assert_eq!(items.len(), 9);
        assert_eq!(n_top, 8);
        assert_eq!(items[0], PickItem::Custom(old[11].clone()));
        assert_eq!(items[8], PickItem::Custom(fresh));
        let (none, _) = top_section(&[], &old, &all, now_ms);
        assert!(none.is_empty());
    }
}
