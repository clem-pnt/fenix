use gpui::{
    FontWeight, IntoElement, ParentElement, Pixels, SharedString, Styled, div, prelude::*, px,
};
use phoenix_model::Id;
use phoenix_theme::{c, generated::idx, tok, z};

pub const ZOOM_SCALES: [u32; 11] = [50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200];

pub const ZOOM_DEFAULT: u32 = 100;

pub fn zoom_step(cur: u32, dir: i32) -> u32 {
    let at = ZOOM_SCALES
        .iter()
        .position(|&z| z == cur)
        .map_or(-1, |i| i as i64);
    ZOOM_SCALES[(at + i64::from(dir)).clamp(0, ZOOM_SCALES.len() as i64 - 1) as usize]
}

pub struct Shortcut {
    pub keys: &'static [&'static str],
    pub group: Group,
    pub label: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group {
    Navigation,
    Voice,
    Chat,
    Misc,
}

impl Group {
    fn title(self) -> SharedString {
        match self {
            Group::Navigation => phoenix_i18n::t!("shortcuts.group.navigation"),
            Group::Voice => phoenix_i18n::t!("shortcuts.group.voice"),
            Group::Chat => phoenix_i18n::t!("shortcuts.group.chat"),
            Group::Misc => phoenix_i18n::t!("shortcuts.group.misc"),
        }
    }
}

macro_rules! sc {
    ($group:ident, $label:literal, [$($k:literal),+]) => {
        Shortcut { keys: &[$($k),+], group: Group::$group, label: $label }
    };
}

pub const SHORTCUTS: &[Shortcut] = &[
    sc!(
        Navigation,
        "shortcuts.guilds",
        ["ctrl-alt-up", "ctrl-alt-down"]
    ),
    sc!(Navigation, "shortcuts.channels", ["alt-up", "alt-down"]),
    sc!(Navigation, "shortcuts.history", ["alt-left", "alt-right"]),
    sc!(
        Navigation,
        "shortcuts.unread",
        ["alt-shift-up", "alt-shift-down"]
    ),
    sc!(
        Navigation,
        "shortcuts.mentions",
        ["ctrl-shift-alt-up", "ctrl-shift-alt-down"]
    ),
    sc!(Navigation, "shortcuts.jump_call", ["ctrl-shift-alt-v"]),
    sc!(Navigation, "shortcuts.last_guild", ["ctrl-alt-right"]),
    sc!(Navigation, "shortcuts.switcher", ["ctrl-k"]),
    sc!(Navigation, "shortcuts.create_guild", ["ctrl-shift-n"]),
    sc!(Voice, "shortcuts.mute", ["ctrl-shift-m"]),
    sc!(Voice, "shortcuts.deafen", ["ctrl-shift-d"]),
    sc!(Voice, "shortcuts.call", ["ctrl-'"]),
    sc!(Voice, "shortcuts.soundboard", ["ctrl-shift-b"]),
    sc!(Chat, "shortcuts.mark_server_read", ["shift-escape"]),
    sc!(Chat, "shortcuts.mark_channel_read", ["escape"]),
    sc!(Chat, "shortcuts.group_dm", ["ctrl-shift-t"]),
    sc!(Chat, "shortcuts.thread", ["ctrl-shift-alt-n"]),
    sc!(Chat, "shortcuts.pins", ["ctrl-p"]),
    sc!(Chat, "shortcuts.inbox", ["ctrl-i"]),
    sc!(Chat, "shortcuts.inbox_read", ["ctrl-shift-e"]),
    sc!(Chat, "shortcuts.members", ["ctrl-u"]),
    sc!(Chat, "shortcuts.emoji", ["ctrl-e"]),
    sc!(Chat, "shortcuts.gif", ["ctrl-g"]),
    sc!(Chat, "shortcuts.sticker", ["ctrl-s"]),
    sc!(Chat, "shortcuts.scroll", ["pageup", "pagedown"]),
    sc!(Chat, "shortcuts.oldest_unread", ["shift-pageup"]),
    sc!(Chat, "shortcuts.voice_message", ["alt-r"]),
    sc!(Chat, "shortcuts.upload", ["ctrl-shift-u"]),
    sc!(Chat, "shortcuts.copy_link", ["ctrl-shift-l"]),
    sc!(Misc, "shortcuts.help", ["ctrl-shift-h"]),
    sc!(Misc, "shortcuts.search", ["ctrl-f"]),
    sc!(Misc, "shortcuts.fullscreen", ["f11"]),
    sc!(Misc, "shortcuts.modal", ["ctrl-/"]),
];

fn mac_keys(keys: &str) -> std::borrow::Cow<'_, str> {
    if !cfg!(target_os = "macos") || keys.ends_with("-tab") {
        return keys.into();
    }
    keys.split('-')
        .map(|k| if k == "ctrl" { "cmd" } else { k })
        .collect::<Vec<_>>()
        .join("-")
        .into()
}

pub fn platform_keys(keys: &'static str) -> &'static str {
    match mac_keys(keys) {
        std::borrow::Cow::Borrowed(k) => k,
        std::borrow::Cow::Owned(k) => k.leak(),
    }
}

pub const QUIT_KEY: &str = if cfg!(target_os = "macos") {
    "cmd-q"
} else if cfg!(target_os = "windows") {
    "alt-f4"
} else {
    "ctrl-q"
};

pub fn cycle<T: Copy + PartialEq>(list: &[T], cur: Option<T>, step: i32) -> Option<T> {
    if list.is_empty() {
        return None;
    }
    let n = list.len() as i32;
    let i = match cur.and_then(|c| list.iter().position(|x| *x == c)) {
        Some(i) => (i as i32 + step).rem_euclid(n),
        None if step < 0 => n - 1,
        None => 0,
    };
    Some(list[i as usize])
}

pub fn seek<T: Copy + PartialEq>(
    list: &[T],
    cur: Option<T>,
    step: i32,
    pred: impl Fn(T) -> bool,
) -> Option<T> {
    let n = list.len() as i32;
    let start = cur
        .and_then(|c| list.iter().position(|x| *x == c))
        .map(|i| i as i32);
    (1..=n)
        .map(|k| match start {
            Some(s) => (s + step.signum() * k).rem_euclid(n),
            None if step < 0 => n - k,
            None => k - 1,
        })
        .map(|i| list[i as usize])
        .find(|x| Some(*x) != cur && pred(*x))
}

pub fn collapse_all_target(categories: &[Id], collapsed: &std::collections::HashSet<Id>) -> bool {
    categories.iter().any(|c| !collapsed.contains(c))
}

pub fn rail_order(guilds: &[Id], folders: &[Vec<Id>]) -> Vec<Option<Id>> {
    let in_folder = |g: &Id| folders.iter().any(|f| f.contains(g));
    let mut out = vec![None];
    out.extend(guilds.iter().filter(|g| !in_folder(g)).map(|g| Some(*g)));
    for f in folders {
        out.extend(f.iter().filter(|g| guilds.contains(g)).map(|g| Some(*g)));
    }
    out
}

#[derive(Default, Debug)]
pub struct History {
    pub past: Vec<Id>,
    pub future: Vec<Id>,
    pub current: Option<Id>,
}

impl History {
    pub fn visit(&mut self, ch: Id) {
        if self.current == Some(ch) {
            return;
        }
        if let Some(c) = self.current.replace(ch) {
            self.past.push(c);
            if self.past.len() > 50 {
                self.past.remove(0);
            }
        }
        self.future.clear();
    }

    pub fn back(&mut self) -> Option<Id> {
        let to = self.past.pop()?;
        if let Some(c) = self.current.replace(to) {
            self.future.push(c);
        }
        Some(to)
    }

    pub fn forward(&mut self) -> Option<Id> {
        let to = self.future.pop()?;
        if let Some(c) = self.current.replace(to) {
            self.past.push(c);
        }
        Some(to)
    }
}

pub const HELP_URL: &str = "https://github.com/clem-pnt/fenix/issues";

pub const MESSAGE_SHORTCUTS: &[(&str, &str)] = &[
    ("e", "shortcuts.msg.edit"),
    ("backspace", "shortcuts.msg.delete"),
    ("p", "shortcuts.msg.pin"),
    ("+", "shortcuts.msg.react"),
    ("r", "shortcuts.msg.reply"),
    ("f", "shortcuts.msg.forward"),
    ("s", "shortcuts.msg.speak"),
    ("ctrl-c", "shortcuts.msg.copy"),
    ("alt-enter", "shortcuts.msg.unread"),
    ("escape", "shortcuts.msg.composer"),
];

pub fn key_caps(keys: &str) -> Vec<SharedString> {
    if keys == "+" {
        return vec!["+".into()];
    }
    let keys = mac_keys(keys);
    keys.split('-')
        .map(|k| match k {
            "cmd" => "⌘".into(),
            "alt" if cfg!(target_os = "macos") => "⌥".into(),
            "ctrl" => phoenix_i18n::t!("shortcuts.key.ctrl"),
            "shift" => phoenix_i18n::t!("shortcuts.key.shift"),
            "alt" => "ALT".into(),
            "escape" => phoenix_i18n::t!("shortcuts.key.escape"),
            "pageup" => phoenix_i18n::t!("shortcuts.key.pageup"),
            "pagedown" => phoenix_i18n::t!("shortcuts.key.pagedown"),
            "backspace" => phoenix_i18n::t!("shortcuts.key.backspace"),
            "enter" => phoenix_i18n::t!("shortcuts.key.enter"),
            "up" => "↑".into(),
            "down" => "↓".into(),
            "left" => "←".into(),
            "right" => "→".into(),
            k => k.to_uppercase().into(),
        })
        .collect()
}

pub fn combo(keys: &str) -> gpui::Div {
    let caps = key_caps(keys);
    let n = caps.len();
    div()
        .flex()
        .h(z(23.))
        .children(caps.into_iter().enumerate().map(move |(i, k)| {
            div()
                .h(z(23.))
                .min_w(z(14.))
                .pt(z(3.))
                .px(z(6.))
                .pb(z(4.))
                .when(i + 1 < n, |d| d.mr(z(3.)))
                .rounded(z(4.))
                .border_1()
                .border_color(c(tok(idx::BORDER_SUBTLE)))
                .bg(c(tok(idx::BACKGROUND_MOD_MUTED)))
                .text_size(z(12.))
                .line_height(z(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(tok(idx::INTERACTIVE_TEXT_ACTIVE)))
                .flex()
                .justify_center()
                .child(k)
        }))
}

fn keybind_card(label: SharedString, keys: &[&str], width: Pixels) -> impl IntoElement {
    let mut combos = div().flex().flex_wrap().mb(z(8.));
    for (i, k) in keys.iter().enumerate() {
        combos = combos.child(combo(k).when(i > 0, |d| d.ml(z(8.))));
    }
    div()
        .w(width)
        .p(z(12.))
        .rounded(z(8.))
        .bg(c(tok(idx::BACKGROUND_MOD_MUTED)))
        .flex()
        .flex_col()
        .gap(z(8.))
        .child(
            div()
                .text_size(z(14.))
                .line_height(z(18.))
                .text_color(c(tok(idx::TEXT_DEFAULT)))
                .child(label),
        )
        .child(combos)
}

fn section(
    title: SharedString,
    desc: Option<SharedString>,
    rows: Vec<gpui::AnyElement>,
) -> impl IntoElement {
    div()
        .ml(z(16.))
        .px(z(8.))
        .py(z(24.))
        .border_b_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .child(
            div()
                .text_size(z(20.))
                .line_height(z(24.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c(tok(idx::TEXT_STRONG)))
                .child(title),
        )
        .when_some(desc, |d, t| {
            d.child(
                div()
                    .mt(z(8.))
                    .text_size(z(14.))
                    .line_height(z(18.))
                    .text_color(c(tok(idx::TEXT_DEFAULT)))
                    .child(t),
            )
        })
        .child(
            div()
                .mt(z(8.))
                .py(z(8.))
                .flex()
                .flex_col()
                .gap(z(24.))
                .children(rows),
        )
}

pub fn grid_columns(content: &[f32], avail: f32, min: f32, gap: f32) -> Vec<f32> {
    let n = (((avail + gap) / (min + gap)).floor() as usize).max(1);
    let mut cols = vec![min; n.min(content.len().max(1))];
    let mut limits = cols.clone();
    for (i, w) in content.iter().enumerate() {
        let c = &mut limits[i % n];
        *c = c.max(*w);
    }
    let mut free = avail - gap * (cols.len() as f32 - 1.) - cols.iter().sum::<f32>();
    while free > 0.5 {
        let growing: Vec<usize> = (0..cols.len())
            .filter(|&i| limits[i] - cols[i] > 0.01)
            .collect();
        if growing.is_empty() {
            break;
        }
        let share = free / growing.len() as f32;
        for i in growing {
            let d = share.min(limits[i] - cols[i]);
            cols[i] += d;
            free -= d;
        }
    }
    cols
}

fn text_width(window: &gpui::Window, text: &str, size: Pixels, weight: FontWeight) -> f32 {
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
            .layout_line(text, size, &[run], None)
            .width,
    )
}

fn card_content_width(window: &gpui::Window, label: &str, keys: &[&str]) -> f32 {
    let label_w = text_width(window, label, z(14.), FontWeight::NORMAL);
    let combos: f32 = keys
        .iter()
        .map(|k| {
            let caps = key_caps(k);
            caps.iter()
                .map(|c| text_width(window, c, z(12.), FontWeight::SEMIBOLD).max(2.) + 14.)
                .sum::<f32>()
                + 3. * (caps.len() as f32 - 1.)
        })
        .sum::<f32>()
        + 8. * (keys.len() as f32 - 1.);
    label_w.max(combos).ceil() + 24.
}

fn grid_rows(
    window: &gpui::Window,
    items: Vec<(SharedString, &[&str])>,
    avail: f32,
) -> Vec<gpui::AnyElement> {
    let widths: Vec<f32> = items
        .iter()
        .map(|(l, k)| card_content_width(window, l, k))
        .collect();
    let cols = grid_columns(&widths, avail, 180., 24.);
    let n = cols.len();
    let mut rows = Vec::new();
    let mut it = items.into_iter().enumerate().peekable();
    while it.peek().is_some() {
        let mut row = div().flex().gap(z(24.));
        for _ in 0..n {
            let Some((i, (label, keys))) = it.next() else {
                break;
            };
            row = row.child(keybind_card(label, keys, px(cols[i % n])));
        }
        rows.push(row.into_any_element());
    }
    rows
}

pub fn help_card(window: &gpui::Window, arrows: gpui::AnyElement) -> gpui::AnyElement {
    let vp = window.viewport_size();
    let w = (vp.width * 0.8).clamp(px(800.), px(950.));
    let avail = f32::from(w) - 48.;
    let mut list = div()
        .id("shortcuts-list")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .pr(z(16.));
    let msg: Vec<(SharedString, &[&str])> = MESSAGE_SHORTCUTS
        .iter()
        .map(|(k, l)| (phoenix_i18n::t!(l), std::slice::from_ref(k)))
        .collect();
    list = list.child(section(
        phoenix_i18n::t!("shortcuts.group.messages"),
        Some(phoenix_i18n::t!("shortcuts.group.messages_desc")),
        grid_rows(window, msg, avail),
    ));
    for g in [Group::Navigation, Group::Voice, Group::Chat, Group::Misc] {
        let items = SHORTCUTS
            .iter()
            .filter(|s| s.group == g)
            .map(|s| (phoenix_i18n::t!(s.label), s.keys))
            .collect();
        list = list.child(section(g.title(), None, grid_rows(window, items, avail)));
    }
    div()
        .rounded(z(12.))
        .border_1()
        .border_color(c(tok(idx::BORDER_SUBTLE)))
        .shadow(vec![gpui::BoxShadow {
            color: gpui::hsla(0., 0., 0., 0.16),
            offset: gpui::point(px(0.), px(4.)),
            blur_radius: px(8.),
            spread_radius: px(0.),
            inset: false,
        }])
        .child(
            div()
                .w(w)
                .max_h(vp.height * 0.8)
                .relative()
                .rounded(z(4.))
                .overflow_hidden()
                .bg(c(tok(idx::BACKGROUND_BASE_LOWER)))
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .pt(z(20.))
                        .px(z(40.))
                        .mb(z(5.))
                        .text_size(z(26.))
                        .line_height(z(34.))
                        .text_color(c(tok(idx::TEXT_STRONG)))
                        .child(phoenix_i18n::t!("shortcuts.title"))
                        .child(combo("ctrl-/").ml(z(20.))),
                )
                .child(
                    div()
                        .px(z(40.))
                        .pb(z(20.))
                        .text_size(z(16.))
                        .line_height(z(20.))
                        .text_color(c(tok(idx::TEXT_DEFAULT)))
                        .child(phoenix_i18n::t!("shortcuts.subtitle")),
                )
                .child(list)
                .child(arrows),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_steps_follow_the_client() {
        assert_eq!(zoom_step(100, 1), 110);
        assert_eq!(zoom_step(100, -1), 90);
        assert_eq!(zoom_step(200, 1), 200);
        assert_eq!(zoom_step(50, -1), 50);
        assert_eq!(zoom_step(105, 1), 50);
        assert_eq!(zoom_step(105, -1), 50);
        let up: Vec<u32> =
            std::iter::successors(Some(50), |&z| Some(zoom_step(z, 1)).filter(|&n| n != z))
                .collect();
        assert_eq!(up, ZOOM_SCALES);
        let down: Vec<u32> =
            std::iter::successors(Some(200), |&z| Some(zoom_step(z, -1)).filter(|&n| n != z))
                .collect();
        assert_eq!(down, ZOOM_SCALES.iter().rev().copied().collect::<Vec<_>>());
    }

    #[test]
    fn cycle_wraps_both_ways() {
        let l = [1, 2, 3];
        assert_eq!(cycle(&l, Some(3), 1), Some(1));
        assert_eq!(cycle(&l, Some(1), -1), Some(3));
        assert_eq!(cycle(&l, Some(2), 1), Some(3));
        assert_eq!(cycle(&l, None, 1), Some(1));
        assert_eq!(cycle(&l, None, -1), Some(3));
        assert_eq!(cycle::<i32>(&[], None, 1), None);
    }

    #[test]
    fn seek_skips_current_and_wraps() {
        let l = [1, 2, 3, 4];
        let odd = |x: i32| x % 2 == 1;
        assert_eq!(seek(&l, Some(1), 1, odd), Some(3));
        assert_eq!(seek(&l, Some(3), 1, odd), Some(1));
        assert_eq!(seek(&l, Some(1), -1, odd), Some(3));
        assert_eq!(seek(&l, Some(1), 1, |x| x == 1), None);
        assert_eq!(seek(&l, None, 1, |x| x > 1), Some(2));
    }

    #[test]
    fn rail_puts_home_first_and_folders_last() {
        let (a, b, c, d) = (Id(1), Id(2), Id(3), Id(4));
        let order = rail_order(&[a, b, c, d], &[vec![c, Id(99)], vec![a]]);
        assert_eq!(order, vec![None, Some(b), Some(d), Some(c), Some(a)]);
    }

    #[test]
    fn history_back_and_forward() {
        let mut h = History::default();
        h.visit(Id(1));
        h.visit(Id(2));
        h.visit(Id(2));
        h.visit(Id(3));
        assert_eq!(h.back(), Some(Id(2)));
        assert_eq!(h.back(), Some(Id(1)));
        assert_eq!(h.back(), None);
        assert_eq!(h.forward(), Some(Id(2)));
        h.visit(Id(5));
        assert_eq!(h.forward(), None);
        assert_eq!(h.back(), Some(Id(2)));
    }

    #[test]
    fn collapse_all_collapses_until_everything_is_folded() {
        let cats = [Id(1), Id(2)];
        let mut c = std::collections::HashSet::new();
        assert!(collapse_all_target(&cats, &c));
        c.insert(Id(1));
        assert!(collapse_all_target(&cats, &c));
        c.insert(Id(2));
        assert!(!collapse_all_target(&cats, &c));
        assert!(!collapse_all_target(&[], &c));
    }

    #[test]
    fn grid_columns_follow_auto_fill_max_content() {
        let cols = grid_columns(
            &[150., 245., 120., 180., 90., 100., 170., 160.],
            902.,
            180.,
            24.,
        );
        assert_eq!(cols, vec![180., 245., 180., 180.]);
        assert_eq!(grid_columns(&[300.], 902., 180., 24.), vec![300.]);
        let cols = grid_columns(&[220., 220., 400., 400.], 902., 180., 24.);
        assert!(
            (cols.iter().sum::<f32>() + 72. - 902.).abs() < 1.,
            "{cols:?}"
        );
        assert!(cols.iter().all(|c| *c >= 180. && *c <= 400.), "{cols:?}");
    }

    #[test]
    fn caps_are_localized_upper() {
        let caps = key_caps("ctrl-shift-u");
        assert_eq!(caps.len(), 3);
        assert_eq!(caps[2].as_ref(), "U");
    }
}
