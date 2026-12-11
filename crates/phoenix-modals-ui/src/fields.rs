use gpui::{FontWeight, ParentElement, SharedString, Styled, div, prelude::*};
use phoenix_theme::{c, generated::idx, tok, z};

pub fn utf16_len(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

pub fn truncate_utf16(s: &str, max: usize) -> &str {
    let mut units = 0;
    for (i, ch) in s.char_indices() {
        units += ch.len_utf16();
        if units > max {
            return &s[..i];
        }
    }
    s
}

pub fn clamp_insert(old: &str, new: &str, max: usize) -> Option<(String, usize)> {
    if utf16_len(new) <= max {
        return None;
    }
    let prefix = old
        .char_indices()
        .zip(new.chars())
        .take_while(|((_, a), b)| a == b)
        .last()
        .map_or(0, |((i, a), _)| i + a.len_utf8());
    let suffix = old[prefix..]
        .chars()
        .rev()
        .zip(new[prefix..].chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum::<usize>();
    let inserted = &new[prefix..new.len() - suffix];
    let kept = utf16_len(&new[..prefix]) + utf16_len(&new[new.len() - suffix..]);
    let fit = truncate_utf16(inserted, max.saturating_sub(kept));
    let mut text = String::with_capacity(prefix + fit.len() + suffix);
    text.push_str(&new[..prefix]);
    text.push_str(fit);
    text.push_str(&new[new.len() - suffix..]);
    if utf16_len(&text) > max {
        let t = truncate_utf16(&text, max).to_owned();
        let cursor = t.len();
        return Some((t, cursor));
    }
    Some((text, prefix + fit.len()))
}

pub fn field_label(t: SharedString, required: bool) -> gpui::Div {
    div()
        .flex()
        .gap(z(4.))
        .mb(z(8.))
        .text_size(z(16.))
        .line_height(z(20.))
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .text_color(c(tok(idx::TEXT_STRONG)))
                .child(t),
        )
        .when(required, |d| {
            d.child(
                div()
                    .text_color(c(tok(idx::TEXT_FEEDBACK_CRITICAL)))
                    .child("*"),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::clamp_insert;

    #[test]
    fn max_length_truncates_the_inserted_text_like_a_textarea() {
        assert_eq!(clamp_insert("abc", "abcd", 4), None);
        assert_eq!(clamp_insert("abc", "abcdef", 4), Some(("abcd".into(), 4)));
        assert_eq!(
            clamp_insert("abef", "abXYZef", 5),
            Some(("abXef".into(), 3))
        );
        assert_eq!(clamp_insert("ab", "ab😀", 3), Some(("ab".into(), 2)));
        assert_eq!(
            clamp_insert("", "é😀x", 3),
            Some(("é😀".into(), "é😀".len()))
        );
        assert_eq!(clamp_insert("aaaa", "aaaaa", 4), Some(("aaaa".into(), 4)));
    }
}
