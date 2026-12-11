use std::ops::Range;

use gpui::{AnyElement, Div, IntoElement, ParentElement, SharedString, Styled};
use unicode_bidi::{BidiClass, BidiInfo, Level};

pub fn is_rtl_char(ch: char) -> bool {
    matches!(ch as u32, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF | 0x10800..=0x10FFF | 0x1E800..=0x1EFFF)
}

pub fn has_rtl(text: &str) -> bool {
    text.chars().any(is_rtl_char)
}

pub fn align<E: Styled>(e: E, text: &str) -> E {
    if phoenix_i18n::is_rtl() && has_rtl(text) {
        e.text_right()
    } else {
        e
    }
}

pub fn words(text: SharedString) -> Div {
    if !phoenix_i18n::is_rtl() || !has_rtl(&text) {
        return gpui::div().child(text);
    }
    gpui::div()
        .flex()
        .flex_row_reverse()
        .gap(gpui::px(4.))
        .children(
            text.split_whitespace()
                .map(|w| gpui::div().child(SharedString::from(w.to_owned())))
                .collect::<Vec<_>>(),
        )
}

pub fn sentence(text: SharedString) -> Div {
    let core = text.trim_end();
    let word = core.trim_end_matches(|ch: char| {
        ch.is_ascii_punctuation() || matches!(ch, '،' | '؛' | '؟' | '…')
    });
    if !phoenix_i18n::is_rtl() || !has_rtl(word) || word.len() == core.len() || word.is_empty() {
        return gpui::div().child(text);
    }
    let punct = SharedString::from(core[word.len()..].to_owned());
    gpui::div()
        .flex()
        .flex_row_reverse()
        .justify_start()
        .child(gpui::div().min_w_0().child(label(word.to_owned())))
        .child(gpui::div().flex_none().child(punct))
}

pub fn label(text: impl Into<SharedString>) -> SharedString {
    let text = text.into();
    if !phoenix_i18n::is_rtl() || !has_rtl(&text) {
        return text;
    }
    rtl_display(&text).map_or(text, SharedString::from)
}

fn mirror(ch: char) -> Option<char> {
    Some(match ch {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '<' => '>',
        '>' => '<',
        '«' => '»',
        '»' => '«',
        _ => return None,
    })
}

fn rtl_display(text: &str) -> Option<String> {
    let first = text
        .chars()
        .find(|ch| is_rtl_char(*ch) || ch.is_alphabetic())?;
    if !is_rtl_char(first) {
        return None;
    }
    let info = BidiInfo::new(text, None);
    let chars: Vec<(char, u8, BidiClass)> = text
        .char_indices()
        .map(|(i, ch)| (ch, info.levels[i].number(), info.original_classes[i]))
        .collect();
    let glue = |(ch, l, c): (char, u8, BidiClass)| {
        l % 2 == 1
            && !ch.is_whitespace()
            && mirror(ch).is_none()
            && !matches!(
                c,
                BidiClass::L
                    | BidiClass::R
                    | BidiClass::AL
                    | BidiClass::EN
                    | BidiClass::AN
                    | BidiClass::NSM
            )
    };
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let start = i;
        while i < chars.len() && glue(chars[i]) {
            i += 1;
        }
        if i > start
            && i < chars.len()
            && chars[i].2 == BidiClass::L
            && chars[i].1.is_multiple_of(2)
        {
            let mut end = i;
            while end < chars.len() && chars[end].1.is_multiple_of(2) {
                end += 1;
            }
            out.extend(chars[i..end].iter().map(|c| c.0));
            out.extend(chars[start..i].iter().map(|c| c.0));
            i = end;
            continue;
        }
        i = start;
        let (ch, l, _) = chars[i];
        out.push(if l % 2 == 1 {
            mirror(ch).unwrap_or(ch)
        } else {
            ch
        });
        i += 1;
    }
    (out != text).then_some(out)
}

pub fn item_levels(
    text: &str,
    items: &[Range<usize>],
    neutral: &[Range<usize>],
    rtl_base: bool,
) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    for r in neutral {
        for b in bytes.get_mut(r.clone()).into_iter().flatten() {
            *b = b'!';
        }
    }
    let masked = String::from_utf8(bytes).unwrap_or_else(|_| text.to_owned());
    let base = if rtl_base { Level::rtl() } else { Level::ltr() };
    let info = BidiInfo::new(&masked, Some(base));
    items
        .iter()
        .map(|r| {
            let at = masked
                .get(r.clone())
                .and_then(|s| {
                    s.char_indices()
                        .find(|(_, ch)| !ch.is_whitespace())
                        .map(|(i, _)| r.start + i)
                })
                .unwrap_or(r.start);
            info.levels.get(at).map_or(base.number(), Level::number)
        })
        .collect()
}

pub fn nest(items: Vec<(u8, AnyElement)>, level: u8, inner: &dyn Fn() -> Div) -> Vec<AnyElement> {
    let mut out = Vec::new();
    let mut buf = Vec::new();
    for (l, el) in items {
        if l > level {
            buf.push((l, el));
        } else {
            flush(&mut buf, &mut out, level, inner);
            out.push(el);
        }
    }
    flush(&mut buf, &mut out, level, inner);
    out
}

fn flush(
    buf: &mut Vec<(u8, AnyElement)>,
    out: &mut Vec<AnyElement>,
    level: u8,
    inner: &dyn Fn() -> Div,
) {
    if buf.is_empty() {
        return;
    }
    let next = level + 1;
    let children = nest(std::mem::take(buf), next, inner);
    let d = inner().flex().max_w_full().min_w_0();
    let d = if next % 2 == 1 {
        d.flex_row_reverse().justify_end()
    } else {
        d
    };
    out.push(d.children(children).into_any_element());
}

pub enum Piece {
    Item(Range<usize>, AnyElement),
    Break(AnyElement),
}

#[derive(Default)]
pub struct Pieces(Vec<Piece>);

impl Pieces {
    pub fn item(mut self, r: Range<usize>, el: impl IntoElement) -> Self {
        self.0.push(Piece::Item(r, el.into_any_element()));
        self
    }

    pub fn brk(mut self, el: impl IntoElement) -> Self {
        self.0.push(Piece::Break(el.into_any_element()));
        self
    }

    pub fn into_row(
        self,
        text: &str,
        neutral: &[Range<usize>],
        row: Div,
        inner: &dyn Fn() -> Div,
    ) -> Div {
        if !has_rtl(text) {
            return row.children(self.0.into_iter().map(|p| match p {
                Piece::Item(_, e) | Piece::Break(e) => e,
            }));
        }
        let mut row = row;
        let mut line: Vec<(Range<usize>, AnyElement)> = Vec::new();
        let emit = |row: Div, line: &mut Vec<(Range<usize>, AnyElement)>| -> Div {
            if line.is_empty() {
                return row;
            }
            let (ranges, els): (Vec<_>, Vec<_>) = std::mem::take(line).into_iter().unzip();
            let levels = item_levels(text, &ranges, neutral, false);
            row.children(nest(levels.into_iter().zip(els).collect(), 0, inner))
        };
        for p in self.0 {
            match p {
                Piece::Item(r, e) => line.push((r, e)),
                Piece::Break(e) => {
                    row = emit(row, &mut line).child(e);
                }
            }
        }
        emit(row, &mut line)
    }
}

#[cfg(test)]
fn visual_order(levels: &[u8]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..levels.len()).collect();
    let Some(&max) = levels.iter().max() else {
        return order;
    };
    let min_odd = levels
        .iter()
        .copied()
        .filter(|l| l % 2 == 1)
        .min()
        .unwrap_or(max + 1);
    let mut lvl = max;
    while lvl >= min_odd && lvl > 0 {
        let mut i = 0;
        while i < order.len() {
            if levels[order[i]] >= lvl {
                let start = i;
                while i < order.len() && levels[order[i]] >= lvl {
                    i += 1;
                }
                order[start..i].reverse();
            } else {
                i += 1;
            }
        }
        lvl -= 1;
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        let mut start = 0;
        let mut in_space = false;
        for (i, ch) in text.char_indices() {
            if ch.is_whitespace() {
                in_space = true;
            } else if in_space {
                out.push(start..i);
                start = i;
                in_space = false;
            }
        }
        if start < text.len() {
            out.push(start..text.len());
        }
        out
    }

    #[test]
    fn rtl_label_keeps_mention_prefix_on_the_name() {
        assert_eq!(
            rtl_display("مراسلة @Wumpus").as_deref(),
            Some("مراسلة Wumpus@")
        );
    }

    #[test]
    fn rtl_label_mirrors_brackets() {
        assert_eq!(rtl_display("(معدّلة)").as_deref(), Some(")معدّلة("));
        assert_eq!(rtl_display("صفحة (Nitro)").as_deref(), Some("صفحة )Nitro("));
    }

    #[test]
    fn latin_labels_are_untouched() {
        assert_eq!(rtl_display("Message @Wumpus"), None);
        assert_eq!(rtl_display("Nitro صفحة"), None);
        assert_eq!(rtl_display("الأصدقاء"), None);
    }

    #[test]
    fn latin_text_stays_level_zero() {
        let t = "hello 😀 world";
        assert!(!has_rtl(t));
        assert!(
            item_levels(t, &words(t), &[], false)
                .iter()
                .all(|l| *l == 0)
        );
    }

    #[test]
    fn arabic_words_read_right_to_left_with_emoji_after() {
        let t = "مرحبا بكم 😀";
        let ws = words(t);
        let e = t.find('😀').unwrap();
        let levels = item_levels(t, &ws, std::slice::from_ref(&(e..t.len())), false);
        assert_eq!(levels, vec![1, 1, 0]);
        assert_eq!(visual_order(&levels), vec![1, 0, 2]);
    }

    #[test]
    fn emoji_between_arabic_words_joins_the_rtl_run() {
        let t = "مرحبا 😀 بكم";
        let ws = words(t);
        let e = t.find('😀').unwrap();
        let levels = item_levels(
            t,
            &ws,
            std::slice::from_ref(&(e..e + '😀'.len_utf8())),
            false,
        );
        assert_eq!(levels, vec![1, 1, 1]);
        assert_eq!(visual_order(&levels), vec![2, 1, 0]);
    }

    #[test]
    fn latin_inside_hebrew_keeps_its_order() {
        let t = "שלום Phoenix client עולם";
        let levels = item_levels(t, &words(t), &[], true);
        assert_eq!(levels, vec![1, 2, 2, 1]);
        assert_eq!(visual_order(&levels), vec![3, 1, 2, 0]);
    }

    #[test]
    fn latin_sentence_with_one_arabic_word() {
        let t = "say مرحبا to all";
        let levels = item_levels(t, &words(t), &[], false);
        assert_eq!(levels, vec![0, 1, 0, 0]);
        assert_eq!(visual_order(&levels), vec![0, 1, 2, 3]);
    }
}
