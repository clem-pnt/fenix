#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Emoji,
    Mention,
    Channel,
    Game,
}

pub fn token_at(text: &str, cursor: usize) -> Option<(Kind, String, usize)> {
    let cursor = cursor.min(text.len());
    if !text.is_char_boundary(cursor) {
        return None;
    }
    let before = &text[..cursor];
    let start = before
        .rfind(char::is_whitespace)
        .map(|i| i + before[i..].chars().next().map_or(1, char::len_utf8))
        .unwrap_or(0);
    let tok = &before[start..];
    let mut chars = tok.chars();
    let kind = match chars.next()? {
        ':' => Kind::Emoji,
        '@' => Kind::Mention,
        '#' => Kind::Channel,
        _ => return None,
    };
    let q: String = chars.collect();
    match kind {
        Kind::Emoji if q.chars().count() < 2 || q.contains(':') => None,
        Kind::Mention | Kind::Channel if q.contains(['<', '>']) => None,
        _ => Some((kind, q, start)),
    }
}

pub fn with_stickers<T>(emojis: Vec<T>, stickers: Vec<T>) -> Vec<T> {
    let n_st = stickers
        .len()
        .min(4.max(8usize.saturating_sub(emojis.len())));
    let n_em = emojis.len().min(6.max(10usize.saturating_sub(n_st)));
    emojis
        .into_iter()
        .take(n_em)
        .chain(stickers.into_iter().take(n_st))
        .collect()
}

pub const COMPOSER_MIN_H: f32 = 44.;

pub fn max_height(
    small: bool,
    layered: bool,
    emoji_and_stickers: bool,
    window_h: f32,
    textarea_h: f32,
) -> f32 {
    let base: f32 = match (layered, small) {
        (false, _) => 490.,
        (true, true) => 200.,
        (true, false) if emoji_and_stickers => 490.,
        (true, false) => 245.,
    };
    base.min(window_h - 120. - (0.5 * window_h).min(textarea_h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_variant_caps_the_list_like_the_edit_box() {
        assert_eq!(max_height(true, true, false, 1000., 56.), 200.);
        assert_eq!(max_height(false, true, false, 1000., 56.), 245.);
        assert_eq!(max_height(false, true, true, 1000., 56.), 490.);
        assert_eq!(max_height(false, false, false, 1000., 44.), 490.);
        assert_eq!(max_height(true, true, false, 400., 300.), 80.);
    }

    #[test]
    fn tokens() {
        assert_eq!(token_at("hi :th", 6), Some((Kind::Emoji, "th".into(), 3)));
        assert_eq!(token_at("hi :t", 5), None);
        assert_eq!(token_at("hi :thumbsup: x", 13), None);
        assert_eq!(token_at("@", 1), Some((Kind::Mention, "".into(), 0)));
        assert_eq!(
            token_at("go #gen", 7),
            Some((Kind::Channel, "gen".into(), 3))
        );
        assert_eq!(token_at("go #gen now", 11), None);
        assert_eq!(token_at("é @bo", 6), Some((Kind::Mention, "bo".into(), 3)));
        assert_eq!(token_at("mail a@b", 8), None);
    }
}
