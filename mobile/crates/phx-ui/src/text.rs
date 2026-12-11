//! Texte : Inter (police de Fenix, OFL) via SkParagraph, avec repli système (emoji, CJK).
use skia_safe::{
    font_style::{Slant, Weight, Width},
    textlayout::{FontCollection, Paragraph, ParagraphBuilder, ParagraphStyle, TextAlign, TextDecoration, TextStyle, TypefaceFontProvider, TextHeightBehavior},
    Color, FontMgr, FontStyle, Paint,
};

pub const FAMILY: &str = "Fenix UI";
pub const MONO: &str = "Fenix Mono";
pub const EMOJI: &str = "Twemoji";
static TWEMOJI: &[u8] = include_bytes!("../../../assets/fonts/twemoji.ttf");

macro_rules! font { ($w:literal, $s:literal) => { include_bytes!(concat!("../../../assets/fonts/ui-", $w, "-", $s, ".ttf")) as &[u8] } }
static FONTS: &[&[u8]] = &[
    font!("400", "normal"), font!("400", "italic"), font!("500", "normal"), font!("500", "italic"),
    font!("600", "normal"), font!("600", "italic"), font!("700", "normal"), font!("700", "italic"),
    font!("800", "normal"), font!("800", "italic"),
];

macro_rules! extra { ($fam:literal, $f:literal) => { ($fam, include_bytes!(concat!("../../../assets/fonts/extra/", $f, ".ttf")) as &[u8]) } }
/// Police du code (Source Code Pro, OFL).
static EXTRA: &[(&str, &[u8])] = &[
    extra!("Fenix Mono", "Source_Code_Pro-400-normal"), extra!("Fenix Mono", "Source_Code_Pro-700-normal"),
];
/// Police d'un style de pseudo : Fenix n'embarque pas les polices décoratives de Discord, tout reste en police d'interface.
pub fn name_font(_id: u32) -> &'static str { FAMILY }

pub struct Text { pub fc: FontCollection }

/// Échelle de police système (Paramètres Android > Taille de police), appliquée aux tailles en sp.
static FONT_SCALE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3f800000);
pub fn set_font_scale(s: f32) { FONT_SCALE.store(s.to_bits(), std::sync::atomic::Ordering::Relaxed); }
pub fn font_scale() -> f32 { f32::from_bits(FONT_SCALE.load(std::sync::atomic::Ordering::Relaxed)) }

impl Text {
    pub fn new() -> Text {
        let mgr = FontMgr::new();
        let mut prov = TypefaceFontProvider::new();
        for data in FONTS {
            let tf = mgr.new_from_data(skia_safe::Data::new_copy(data), None).expect("police Inter");
            prov.register_typeface(tf, Some(FAMILY));
        }
        for (fam, data) in EXTRA {
            if let Some(tf) = mgr.new_from_data(skia_safe::Data::new_copy(data), None) { prov.register_typeface(tf, Some(*fam)); }
        }
        let tf = mgr.new_from_data(skia_safe::Data::new_copy(TWEMOJI), None).expect("twemoji");
        prov.register_typeface(tf, Some(EMOJI));
        let mut fc = FontCollection::new();
        fc.set_asset_font_manager(Some(prov.into()));
        fc.set_default_font_manager(mgr, None);
        fc.enable_font_fallback();
        Text { fc }
    }
}

/// Style de texte compact.
#[derive(Clone, Copy, Debug)]
pub struct Style { pub size: f32, pub weight: i32, pub color: Color, pub line_height: f32, pub italic: bool, pub mono: bool, pub family: &'static str }
impl Style {
    pub fn new(size: f32, weight: i32, color: Color) -> Self { Style { size, weight, color, line_height: 0.0, italic: false, mono: false, family: FAMILY } }
    pub fn lh(mut self, lh: f32) -> Self { self.line_height = lh; self }
    pub fn to_skia(&self) -> TextStyle {
        let mut ts = TextStyle::new();
        ts.set_font_families(&[if self.mono { MONO } else { self.family }, FAMILY, EMOJI]);
        let fs = font_scale();
        ts.set_font_size(self.size * fs);
        ts.set_font_style(FontStyle::new(Weight::from(self.weight), Width::NORMAL, if self.italic { Slant::Italic } else { Slant::Upright }));
        let mut p = Paint::default(); p.set_color(self.color); p.set_anti_alias(true);
        ts.set_foreground_paint(&p);
        if self.line_height > 0.0 { ts.set_height(self.line_height / self.size); ts.set_height_override(true); }
        let _ = fs;
        ts
    }
}

pub fn para_style(align: TextAlign, max_lines: Option<usize>) -> ParagraphStyle {
    let mut ps = ParagraphStyle::new();
    ps.set_text_align(align);
    if let Some(n) = max_lines { ps.set_max_lines(n); ps.set_ellipsis("…"); }
    ps.set_text_height_behavior(TextHeightBehavior::All);
    ps
}

/// Paragraphe simple, une seule couleur.
pub fn simple(t: &Text, s: &str, st: Style, width: f32, max_lines: Option<usize>, align: TextAlign) -> Paragraph {
    let mut ps = para_style(align, max_lines);
    ps.set_text_style(&st.to_skia());
    let mut b = ParagraphBuilder::new(&ps, &t.fc);
    b.push_style(&st.to_skia());
    b.add_text(crate::i18n::tr(s));
    let mut p = b.build();
    p.layout(width);
    p
}

pub fn decoration(ts: &mut TextStyle, underline: bool, strike: bool, color: Color) {
    let mut d = TextDecoration::NO_DECORATION;
    if underline { d |= TextDecoration::UNDERLINE; }
    if strike { d |= TextDecoration::LINE_THROUGH; }
    ts.set_decoration_type(d);
    ts.set_decoration_color(color);
}
