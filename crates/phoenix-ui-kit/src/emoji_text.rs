use gpui::{AnyElement, IntoElement, ParentElement, SharedString, Styled, div};

pub fn label(text: SharedString, font_px: f32) -> AnyElement {
    label_impl(text, font_px, false, false)
}

pub fn label_with_custom(text: SharedString, font_px: f32) -> AnyElement {
    label_impl(text, font_px, true, false)
}

pub fn status_label(text: SharedString, font_px: f32) -> AnyElement {
    label_impl(text, font_px, true, true)
}

pub fn markup_label(text: SharedString, font_px: f32) -> AnyElement {
    label_inner(text, font_px, true, true, 0.)
}
pub fn emoji_tip(token: &str) -> SharedString {
    if let Some(c) = phoenix_media::emoji::parse_custom(token) {
        return format!(":{}:", c.name).into();
    }
    match phoenix_text::emoji_table::index_of(token)
        .or_else(|| phoenix_text::emoji_table::index_of(token.trim_end_matches('\u{fe0f}')))
    {
        Some(ix) => format!(":{}:", phoenix_text::emoji_table::shortcode(ix)).into(),
        None => SharedString::from(token.to_owned()),
    }
}

pub fn tipped(el: gpui::Div, token: &str, delay: u64, tips: bool) -> gpui::Div {
    use crate::tooltip::Tipped as _;
    if tips {
        el.tip_delayed(
            crate::tooltip::Body::Plain(emoji_tip(token)),
            crate::tooltip::Side::Top,
            delay,
        )
    } else {
        el
    }
}
pub fn drop_custom(t: &mut phoenix_text::richtext::RichText) {
    t.emoji.retain(|(_, tok)| !tok.starts_with('<'));
}
pub fn inline_rich_with(
    src: &str,
    r: &dyn phoenix_text::markdown::MentionResolver,
    base: gpui::Hsla,
    links: bool,
    weight: gpui::FontWeight,
) -> phoenix_text::richtext::RichText {
    let mut sp = 0;
    let inline = if links {
        phoenix_text::markdown::parse_inline(src, r, &mut sp)
    } else {
        phoenix_text::markdown::parse_inline_without_links(src, r, &mut sp)
    };
    let mut t = phoenix_text::richtext::rich_inline(&inline, &|_| true, base);
    for run in &mut t.runs {
        if run.font.weight == gpui::FontWeight::NORMAL {
            run.font.weight = weight;
        }
    }
    t
}
fn label_impl(text: SharedString, font_px: f32, custom: bool, images: bool) -> AnyElement {
    label_inner(text, font_px, custom, images, 1.)
}

fn label_inner(
    text: SharedString,
    font_px: f32,
    custom: bool,
    images: bool,
    emoji_mx: f32,
) -> AnyElement {
    let text: SharedString = if text.contains(['\n', '\r']) {
        text.replace(['\r', '\n'], " ").into()
    } else {
        text
    };
    let ranges: Vec<_> = phoenix_text::richtext::emoji_ranges(&text)
        .into_iter()
        .filter(|(r, _)| custom || !text[r.clone()].starts_with('<'))
        .filter(|(r, _)| {
            images || text[r.clone()].starts_with('<') || emoji_presentation(&text[r.clone()])
        })
        .map(|(r, _)| r)
        .collect();
    if ranges.is_empty() || std::env::var_os("PHX_NO_EMOJI_FONT").is_some() {
        return text.into_any_element();
    }
    let mut row = crate::bidi::Pieces::default();
    let mut at = 0;
    let neutral = ranges.clone();
    for r in ranges {
        if r.start > at {
            row = row.item(
                at..r.start,
                div()
                    .flex_none()
                    .child(SharedString::from(text[at..r.start].to_string())),
            );
        }
        if images || text[r.clone()].starts_with('<') {
            row = row.item(
                r.clone(),
                div().flex_none().mx(gpui::px(emoji_mx)).child(
                    phoenix_media::emoji::emoji_element(&text[r.clone()], font_px * 1.375),
                ),
            );
            at = r.end;
            continue;
        }
        let mut e = div().flex_none();
        e.text_style().font_fallbacks = Some(gpui::FontFallbacks::from_fonts(vec![
            phoenix_text::fonts::fallback::EMOJI_FAMILY.to_string(),
        ]));
        row = row.item(
            r.clone(),
            e.child(SharedString::from(text[r.clone()].to_string())),
        );
        at = r.end;
    }
    if at < text.len() {
        row = row.item(
            at..text.len(),
            div()
                .min_w_0()
                .text_ellipsis()
                .child(SharedString::from(text[at..].to_string())),
        );
    }
    let base = || div().items_center().whitespace_nowrap();
    row.into_row(
        &text,
        &neutral,
        div()
            .flex()
            .items_center()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap(),
        &base,
    )
    .into_any_element()
}

fn emoji_presentation(seq: &str) -> bool {
    let mut cs = seq.chars();
    let Some(first) = cs.next() else { return false };
    if seq.contains('\u{FE0F}') || cs.next().is_some() {
        return true;
    }
    let c = first as u32;
    c >= 0x1F000
        || matches!(
            c,
            0x231A..=0x231B | 0x23E9..=0x23EC | 0x23F0 | 0x23F3 | 0x25FD..=0x25FE | 0x2614..=0x2615
                | 0x2648..=0x2653 | 0x267F | 0x2693 | 0x26A1 | 0x26AA..=0x26AB | 0x26BD..=0x26BE
                | 0x26C4..=0x26C5 | 0x26CE | 0x26D4 | 0x26EA | 0x26F2..=0x26F3 | 0x26F5 | 0x26FA
                | 0x26FD | 0x2705 | 0x270A..=0x270B | 0x2728 | 0x274C | 0x274E | 0x2753..=0x2755
                | 0x2757 | 0x2795..=0x2797 | 0x27B0 | 0x27BF | 0x2B1B..=0x2B1C | 0x2B50 | 0x2B55
        )
}
#[cfg(test)]
mod tests {
    struct NoNames;

    impl phoenix_text::markdown::MentionResolver for NoNames {
        fn user(&self, _id: u64) -> Option<String> {
            None
        }
        fn channel(&self, _id: u64) -> Option<String> {
            None
        }
    }

    fn rich(src: &str, links: bool) -> phoenix_text::richtext::RichText {
        super::inline_rich_with(
            src,
            &NoNames,
            gpui::black(),
            links,
            gpui::FontWeight::SEMIBOLD,
        )
    }

    #[test]
    fn embed_titles_parse_markdown_and_both_emoji_kinds() {
        let t = rich("**Hi** \u{1f389} <:pepe:123> <a:wave:456>", true);
        assert_eq!(t.text.as_ref(), "Hi \u{1f389} <:pepe:123> <a:wave:456>");
        let tokens: Vec<&str> = t.emoji.iter().map(|(_, k)| k.as_ref()).collect();
        assert_eq!(tokens, ["\u{1f389}", "<:pepe:123>", "<a:wave:456>"]);
        assert_eq!(t.runs[0].font.weight, gpui::FontWeight::BOLD);
        assert!(
            t.runs[1..]
                .iter()
                .all(|r| r.font.weight == gpui::FontWeight::SEMIBOLD)
        );
    }

    #[test]
    fn embed_titles_with_a_url_drop_inner_links() {
        let linked = rich("\u{1f4e2} [notes](https://example.com)", true);
        assert!(
            linked
                .click_targets
                .iter()
                .any(|t| matches!(t, phoenix_text::richtext::ClickTarget::Link(_)))
        );
        let plain = rich("\u{1f4e2} [notes](https://example.com)", false);
        assert!(
            !plain
                .click_targets
                .iter()
                .any(|t| matches!(t, phoenix_text::richtext::ClickTarget::Link(_)))
        );
        assert_eq!(plain.emoji.len(), 1);
    }

    #[test]
    fn poll_text_keeps_custom_emoji_raw() {
        let mut t = rich("Best? \u{1f355} <:pizza:42>", false);
        super::drop_custom(&mut t);
        assert_eq!(t.emoji.len(), 1);
        assert_eq!(t.emoji[0].1.as_ref(), "\u{1f355}");
        assert!(t.text.contains("<:pizza:42>"));
    }

    #[test]
    fn finds_emoji_in_channel_names() {
        let t = "〢❓・aide-membres";
        let r = phoenix_text::richtext::emoji_ranges(t);
        assert_eq!(r.len(), 1);
        assert_eq!(&t[r[0].0.clone()], "❓");
        assert!(phoenix_text::richtext::emoji_ranges("〢・general").is_empty());
        assert_eq!(
            phoenix_text::richtext::emoji_ranges("ℹ\u{FE0F} Informations").len(),
            1
        );
        assert!(
            super::emoji_presentation("❓")
                && super::emoji_presentation("ℹ\u{FE0F}")
                && super::emoji_presentation("🌸")
        );
        assert!(!super::emoji_presentation("☲") && !super::emoji_presentation("♡"));
    }

    fn shaped(text: &str, ends: &[(&str, f32)]) -> gpui::LineLayout {
        use unicode_segmentation::UnicodeSegmentation;
        let mut glyphs = Vec::new();
        let mut x = 0.;
        for (ix, g) in text.grapheme_indices(true) {
            for (offset, _) in g.char_indices() {
                glyphs.push(gpui::ShapedGlyph {
                    id: gpui::GlyphId(0),
                    position: gpui::point(gpui::px(x), gpui::px(0.)),
                    index: ix + offset,
                    is_emoji: super::emoji_presentation(g),
                });
            }
            let prefix = &text[..ix + g.len()];
            x = ends
                .iter()
                .find(|(p, _)| *p == prefix)
                .map_or(x + 1., |(_, end)| *end);
        }
        gpui::LineLayout {
            font_size: gpui::px(14.),
            width: gpui::px(x),
            ascent: gpui::px(11.),
            descent: gpui::px(3.),
            runs: vec![gpui::ShapedRun {
                font_id: gpui::FontId(0),
                glyphs,
            }],
            len: text.len(),
        }
    }

    fn ellipsize(text: &str, ends: &[(&str, f32)], room_before_ellipsis: f32) -> String {
        let cx = gpui::TestAppContext::single();
        let font = gpui::font("Zed Plex Sans");
        let size = gpui::px(14.);
        let system = cx.text_system().clone();
        let ellipsis = f32::from(system.layout_width(system.resolve_font(&font), size, '\u{2026}'));
        let ellipsis = (ellipsis * 96.).ceil() / 96.;
        let runs = vec![gpui::TextRun {
            len: text.len(),
            font: font.clone(),
            color: gpui::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        }];
        let mut wrapper = system.line_wrapper(font, size);
        let width = gpui::px(room_before_ellipsis + ellipsis);
        let (cut, _) = wrapper.truncate_line_end_shaped(
            text.to_owned().into(),
            &shaped(text, ends),
            width,
            "\u{2026}",
            &runs,
            1.5,
        );
        cut.to_string()
    }

    #[test]
    fn ellipsis_keeps_the_last_glyph_after_an_emoji() {
        let group = "\u{1f4bb} \u{2500} \u{2632}\u{2632} Responsable du D\u{e9}veloppement \u{2632}\u{2632}";
        let dev = "\u{1f4bb} \u{2500} \u{2632}\u{2632} Responsable du D\u{e9}v";
        let de = "\u{1f4bb} \u{2500} \u{2632}\u{2632} Responsable du D\u{e9}";
        let ends = [
            (de, 174.315),
            (dev, 180.811),
            (
                "\u{1f4bb} \u{2500} \u{2632}\u{2632} Responsable du D\u{e9}ve",
                188.007,
            ),
        ];
        assert_eq!(ellipsize(group, &ends, 180.886), format!("{dev}\u{2026}"));
        assert_eq!(ellipsize(group, &ends, 180.5), format!("{de}\u{2026}"));

        let placeholder = "Envoyer un message dans #\u{3022}\u{1f36f}\u{30fb}honeypot";
        let ends = [
            (
                "Envoyer un message dans #\u{3022}\u{1f36f}\u{30fb}hone",
                271.794,
            ),
            (
                "Envoyer un message dans #\u{3022}\u{1f36f}\u{30fb}honey",
                279.314,
            ),
            (
                "Envoyer un message dans #\u{3022}\u{1f36f}\u{30fb}honeyp",
                288.194,
            ),
        ];
        assert_eq!(
            ellipsize(placeholder, &ends, 279.427),
            "Envoyer un message dans #\u{3022}\u{1f36f}\u{30fb}honey\u{2026}"
        );
    }

    #[test]
    fn ellipsis_drops_a_whole_emoji_sequence() {
        let text = "ab\u{1f469}\u{200d}\u{1f680}cd";
        let ends = [
            ("a", 8.),
            ("ab", 16.),
            ("ab\u{1f469}\u{200d}\u{1f680}", 36.),
            ("ab\u{1f469}\u{200d}\u{1f680}c", 44.),
        ];
        assert_eq!(ellipsize(text, &ends, 35.9), "ab\u{2026}");
        assert_eq!(
            ellipsize(text, &ends, 36.01),
            "ab\u{1f469}\u{200d}\u{1f680}\u{2026}"
        );
        assert_eq!(ellipsize(text, &ends, 0.), "a\u{2026}");
    }
}
