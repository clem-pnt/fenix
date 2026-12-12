const UI: &str = "Inter";
const MONO: &str = "Source Code Pro";
pub const UI_FAMILIES: &[&str] = &[UI, MONO];
pub const HEADLINE: &str = UI;
pub const NITRO: &str = HEADLINE;
pub const MARKETING: &str = HEADLINE;
pub fn display_family(_: &str) -> gpui::SharedString {
    ui_family().into()
}
pub fn ui_family() -> &'static str {
    UI
}
pub fn mono_family() -> &'static str {
    MONO
}
pub fn ttf_family(ttf: &[u8]) -> Option<String> {
    let face = ttf_parser::Face::parse(ttf, 0).ok()?;
    let names = face.names();
    [16u16, 1].iter().find_map(|&id| {
        names
            .into_iter()
            .filter(|n| n.name_id == id && n.is_unicode())
            .find_map(|n| n.to_string())
    })
}

pub fn ui_root<E: gpui::Styled>(mut el: E) -> E {
    el.text_style().font_fallbacks = Some(ui_fallbacks());
    el.font_family(ui_family())
}

pub fn nitro<E: gpui::Styled>(el: E, italic: bool) -> E {
    let el = el
        .font_family(display_family(NITRO))
        .font_weight(gpui::FontWeight::BOLD);
    if italic { el.italic() } else { el }
}

fn apply_theme_fonts(cx: &mut gpui::App) {
    if !cx.has_global::<gpui_component::theme::Theme>() {
        return;
    }
    let theme = gpui_component::theme::Theme::global_mut(cx);
    theme.font_family = ui_family().into();
    theme.mono_font_family = mono_family().into();
}

pub use fallback::ready;
pub fn register(cx: &mut gpui::App) {
    register_embedded(cx);
    fallback::register(cx);
}
pub fn register_deferred(cx: &mut gpui::App) {
    register_embedded(cx);
    fallback::register_in_background(cx);
}
const FONTS: &[&[u8]] = &[
    include_bytes!("../../assets/fonts/Inter-400-italic.ttf"),
    include_bytes!("../../assets/fonts/Inter-400-normal.ttf"),
    include_bytes!("../../assets/fonts/Inter-500-italic.ttf"),
    include_bytes!("../../assets/fonts/Inter-500-normal.ttf"),
    include_bytes!("../../assets/fonts/Inter-600-italic.ttf"),
    include_bytes!("../../assets/fonts/Inter-600-normal.ttf"),
    include_bytes!("../../assets/fonts/Inter-700-italic.ttf"),
    include_bytes!("../../assets/fonts/Inter-700-normal.ttf"),
    include_bytes!("../../assets/fonts/Inter-800-italic.ttf"),
    include_bytes!("../../assets/fonts/Inter-800-normal.ttf"),
    include_bytes!("../../assets/fonts/SourceCodePro-400-normal.ttf"),
    include_bytes!("../../assets/fonts/SourceCodePro-700-normal.ttf"),
];
fn register_embedded(cx: &mut gpui::App) {
    let faces = FONTS
        .iter()
        .map(|&face| std::borrow::Cow::Borrowed(face))
        .collect();
    if let Err(error) = cx.text_system().add_fonts(faces) {
        tracing::error!("Could not register embedded fonts: {error}");
    }
    apply_theme_fonts(cx);
}
static NAME_STYLES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub fn set_name_styles(on: bool) -> bool {
    NAME_STYLES.swap(on, std::sync::atomic::Ordering::Relaxed) != on
}

pub fn name_style(user: Option<&phoenix_model::User>) -> Option<&(u32, u32, Vec<u32>)> {
    if !NAME_STYLES.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    user.and_then(|u| u.name_style.as_ref())
}

pub fn styled_name<E: gpui::Styled>(
    el: E,
    user: Option<&phoenix_model::User>,
    in_profile: bool,
) -> E {
    let Some((_, effect, colors)) = name_style(user) else {
        return el;
    };
    let el = el.font_family(ui_family());
    match colors.iter().find(|&&c| c <= 0xffffff) {
        Some(&rgb) if in_profile => el.text_color(gpui::rgb(dns_color(rgb, *effect))),
        _ => el,
    }
}

pub use name_paint::Motion;

pub fn role_fill(colors: [u32; 3], period: gpui::Pixels) -> name_paint::NameFill {
    let [a, b, c] = colors;
    let stops = if c == a {
        vec![(a, 0.), (b, 0.5), (a, 1.)]
    } else {
        vec![(a, 0.), (b, 1. / 3.), (c, 2. / 3.), (a, 1.)]
    };
    name_paint::NameFill::Role { stops, period }
}

pub fn dim_gradient_stop(c: u32) -> u32 {
    let ch = |shift: u32| ((((c >> shift) & 0xff) as f32 * 0.85).round() as u32).min(255) << shift;
    ch(16) | ch(8) | ch(0)
}

fn dns_min_contrast(effect: u32) -> f64 {
    match effect {
        2 | 6 | 7 => 2.5,
        _ => 3.,
    }
}

pub fn dns_color(fg: u32, effect: u32) -> u32 {
    let bg = if effect == 4 {
        0x333333
    } else {
        phoenix_theme::base_low_rgb()
    };
    contrast_adjust(
        fg,
        bg,
        dns_min_contrast(effect),
        phoenix_theme::user_color_saturation() as f64,
    )
}

type Rgb = [f64; 3];

fn split_rgb(c: u32) -> Rgb {
    [
        ((c >> 16) & 0xff) as f64,
        ((c >> 8) & 0xff) as f64,
        (c & 0xff) as f64,
    ]
}

fn rgb_to_hsl([r, g, b]: Rgb) -> [f64; 3] {
    let (r, g, b) = (r / 255., g / 255., b / 255.);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.;
    if max == min {
        return [f64::NAN, 0., l];
    }
    let d = max - min;
    let s = if l < 0.5 {
        d / (max + min)
    } else {
        d / (2. - max - min)
    };
    let sector = if r == max {
        (g - b) / d
    } else if g == max {
        2. + (b - r) / d
    } else {
        4. + (r - g) / d
    };
    let h = sector * 60.;
    [if h < 0. { h + 360. } else { h }, s, l]
}

fn hsl_to_rgb([h, s, l]: [f64; 3]) -> Rgb {
    if s == 0. {
        return [l * 255.; 3];
    }
    let t2 = if l < 0.5 { l * (1. + s) } else { l + s - l * s };
    let t1 = 2. * l - t2;
    let h = h / 360.;
    [h + 1. / 3., h, h - 1. / 3.].map(|mut t| {
        if t < 0. {
            t += 1.;
        }
        if t > 1. {
            t -= 1.;
        }
        let c = if 6. * t < 1. {
            t1 + (t2 - t1) * 6. * t
        } else if 2. * t < 1. {
            t2
        } else if 3. * t < 2. {
            t1 + (t2 - t1) * (2. / 3. - t) * 6.
        } else {
            t1
        };
        (c * 255.).round()
    })
}

fn luminance(c: Rgb) -> f64 {
    let lin = |x: f64| {
        let x = x.clamp(0., 255.) / 255.;
        if x <= 0.03928 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
}

fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

fn with_hsl(c: Rgb, i: usize, v: f64) -> Rgb {
    let mut hsl = rgb_to_hsl(c);
    hsl[i] = v;
    hsl_to_rgb(hsl)
}

fn contrast_adjust(fg: u32, bg: u32, ratio: f64, saturation: f64) -> u32 {
    let (mut t, mut n) = (split_rgb(fg), split_rgb(bg));
    if saturation < 1. {
        t = with_hsl(t, 1, rgb_to_hsl(t)[1] * saturation);
        n = with_hsl(n, 1, rgb_to_hsl(n)[1] * saturation);
    }
    let dark = luminance(n) <= 0.5;
    let mut l = contrast(t, n);
    for _ in 0..10 {
        if l >= ratio {
            break;
        }
        let light = rgb_to_hsl(t)[2];
        if dark && light < 0.95 {
            t = with_hsl(t, 2, light + 0.05);
        } else if !dark && light > 0.05 {
            t = with_hsl(t, 2, light - 0.05);
        } else {
            break;
        }
        l = contrast(t, n);
    }
    let ch = |x: f64| x.clamp(0., 255.).round() as u32;
    (ch(t[0]) << 16) | (ch(t[1]) << 8) | ch(t[2])
}

fn pack_rgb(c: Rgb) -> u32 {
    let ch = |x: f64| x.clamp(0., 255.).round() as u32;
    (ch(c[0]) << 16) | (ch(c[1]) << 8) | ch(c[2])
}

pub fn dns_palette(main: u32) -> name_paint::Palette {
    let rgb = split_rgb(main);
    let [_, s, l] = rgb_to_hsl(rgb);
    let lit = |v: f64| pack_rgb(with_hsl(rgb, 2, v));
    name_paint::Palette {
        main,
        light1: lit((1.2 * l).min(1.)),
        light2: lit((1.6 * l).min(1.)),
        dark1: lit((0.6 * l).max(0.)),
        dark2: lit((0.2 * l).max(0.)),
        toon_stroke: lit((0.4 * l).max(0.12)),
        neon_stroke: pack_rgb(with_hsl(
            with_hsl(rgb, 1, (1.2 * s).min(1.)),
            2,
            (l + 0.1).min(0.6),
        )),
    }
}

pub fn neon_flicker(main: u32) -> u32 {
    let [h, s, _] = rgb_to_hsl(split_rgb(main));
    let s = s * 100.;
    let sat = (s.min(1.) * (s * 1.1 + 10.)).clamp(0., 100.) / 100.;
    pack_rgb(hsl_to_rgb([if h.is_nan() { 0. } else { h }, sat, 0.85]))
}

pub fn dns_fill(effect: u32, colors: &[u32], name: &str) -> Option<name_paint::NameFill> {
    use name_paint::NameFill;
    let adjusted: Vec<u32> = colors
        .iter()
        .filter(|&&c| c <= 0xffffff)
        .map(|&c| dns_color(c, effect))
        .collect();
    let n = adjusted.len();
    match (effect, adjusted.as_slice()) {
        (_, []) => None,
        (2 | 6, [_, _, ..]) => Some(NameFill::Diagonal(
            adjusted
                .iter()
                .enumerate()
                .map(|(i, &c)| (c, (10. + 80. * i as f32 / (n - 1) as f32) / 100.))
                .collect(),
        )),
        (7, [_, _, ..]) => Some(NameFill::Prism {
            stops: (0..=n)
                .map(|i| (adjusted[i % n], i as f32 / n as f32))
                .collect(),
            chars: name.encode_utf16().count(),
            min: phoenix_theme::z(38.),
        }),
        (3, [c, ..]) => Some(NameFill::Neon {
            palette: dns_palette(*c),
            flicker: neon_flicker(*c),
        }),
        (4, [c, ..]) => Some(NameFill::Toon(dns_palette(*c))),
        (5, [c, ..]) => Some(NameFill::Pop(dns_palette(*c))),
        (8, _) => Some(NameFill::Gummy(adjusted.clone())),
        (_, [c, ..]) => Some(NameFill::Solid(*c)),
    }
}

mod built;
pub mod fallback;
pub mod name_paint;
pub use fallback::ui_fallbacks;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_faces_cover_interface_styles_and_code_weights() {
        let mut faces = std::collections::BTreeSet::new();
        for bytes in FONTS {
            let face = ttf_parser::Face::parse(bytes, 0).unwrap();
            let family = ttf_family(bytes).unwrap();
            assert!(faces.insert((family, face.weight().to_number(), face.is_italic())));
        }
        for weight in [400, 500, 600, 700, 800] {
            for italic in [false, true] {
                assert!(faces.remove(&(ui_family().to_owned(), weight, italic)));
            }
        }
        for weight in [400, 700] {
            assert!(faces.remove(&(mono_family().to_owned(), weight, false)));
        }
        assert!(faces.is_empty());
    }

    #[test]
    fn effect_palettes_follow_the_client_lightness_steps() {
        let p = dns_palette(0x691ced);
        assert_eq!(
            [
                p.light1,
                p.light2,
                p.dark1,
                p.dark2,
                p.toon_stroke,
                p.neon_stroke
            ],
            [0x894df1, 0xcaaff9, 0x3e0c93, 0x150431, 0x290862, 0x7e33ff]
        );
        let toon = dns_palette(0xf42098);
        assert_eq!(
            [toon.light1, toon.light2, toon.toon_stroke],
            [0xf755b0, 0xfcbee1, 0x69053e]
        );
        let grey = dns_palette(0x808080);
        assert_eq!(
            [grey.light1, grey.toon_stroke, grey.neon_stroke],
            [0x9a9a9a, 0x333333, 0x999999]
        );
        assert_eq!(dns_palette(0x000000).toon_stroke, 0x1f1f1f);
    }

    #[test]
    fn neon_flicker_is_the_main_hue_more_saturated_at_85_lightness() {
        assert_eq!(neon_flicker(0x691ced), 0xcfb3ff);
        assert_eq!(neon_flicker(0x0fcf86), 0xb3ffe2);
        assert_eq!(neon_flicker(0x808080), 0xd9d9d9);
    }

    #[test]
    fn neon_toon_pop_and_gummy_get_their_own_fills() {
        use name_paint::NameFill;
        let name = "Phoenix";
        assert!(matches!(
            dns_fill(3, &[0x691ced], name),
            Some(NameFill::Neon { .. })
        ));
        let toon = dns_fill(4, &[0xf42098], name);
        assert!(
            matches!(&toon, Some(NameFill::Toon(p)) if p.main == contrast_adjust(0xf42098, 0x333333, 3., 1.))
        );
        assert!(matches!(
            dns_fill(5, &[0x0fcf86], name),
            Some(NameFill::Pop(_))
        ));
        let Some(NameFill::Gummy(colors)) = dns_fill(8, &[0xff0000, 0x00ff00, 0x0000ff], name)
        else {
            panic!("gummy fill");
        };
        assert_eq!(colors.len(), 3);
        assert!(matches!(
            dns_fill(1, &[0x123456], name),
            Some(NameFill::Solid(_))
        ));
    }

    #[test]
    fn light_theme_role_gradient_stops_are_dimmed_like_the_client_filter() {
        assert_eq!(dim_gradient_stop(0xffffff), 0xd9d9d9);
        assert_eq!(dim_gradient_stop(0x369876), 0x2e8164);
        assert_eq!(dim_gradient_stop(0), 0);
    }

    #[test]
    fn dark_theme_lifts_a_black_gradient_stop_like_the_client() {
        assert_eq!(contrast_adjust(0x000000, 0x202024, 2.5, 1.), 0x666666);
        assert_eq!(contrast_adjust(0xfffffe, 0x202024, 2.5, 1.), 0xfffffe);
        assert_eq!(contrast_adjust(0x000000, 0x202024, 3., 1.), 0x737373);
        assert_eq!(contrast_adjust(0x000000, 0x36373e, 2.5, 1.), 0x7f7f7f);
        assert_eq!(contrast_adjust(0x3498db, 0x202024, 3., 1.), 0x3498db);
    }

    #[test]
    fn light_theme_darkens_a_white_stop_with_the_client_hsl_steps() {
        assert_eq!(contrast_adjust(0xfffffe, 0xfbfbfb, 2.5, 1.), 0xfefe00);
        assert_eq!(contrast_adjust(0x000000, 0xfbfbfb, 2.5, 1.), 0x000000);
    }

    #[test]
    fn contrast_steps_stop_after_ten_tries() {
        assert_eq!(contrast_adjust(0x000000, 0x000000, 21., 1.), 0x7f7f7f);
    }

    #[test]
    fn black_to_white_display_name_gradient_in_the_dark_theme() {
        use name_paint::NameFill;
        if phoenix_theme::active() != phoenix_theme::AppTheme::Dark
            || phoenix_theme::high_contrast()
        {
            return;
        }
        assert_eq!(
            dns_fill(2, &[0x000000, 0xfffffe], "Clem"),
            Some(NameFill::Diagonal(vec![(0x666666, 0.1), (0xfffffe, 0.9)]))
        );
        assert_eq!(
            dns_fill(6, &[0x000000, 0xfffffe], "Clem"),
            Some(NameFill::Diagonal(vec![(0x666666, 0.1), (0xfffffe, 0.9)]))
        );
        let three = dns_fill(2, &[0x3498db, 0x9b59b6, 0xe91e63], "x");
        assert_eq!(
            three,
            Some(NameFill::Diagonal(vec![
                (0x3498db, 0.1),
                (0x9b59b6, 0.5),
                (0xe91e63, 0.9)
            ]))
        );
        assert_eq!(
            dns_fill(1, &[0x000000], "Clem"),
            Some(NameFill::Solid(0x737373))
        );
        assert_eq!(
            dns_fill(2, &[0x000000], "Clem"),
            Some(NameFill::Solid(0x666666))
        );
        assert!(dns_fill(2, &[], "Clem").is_none());
        assert!(dns_fill(2, &[0x1000000], "Clem").is_none());
    }

    #[test]
    fn prism_stops_cycle_back_to_the_first_colour_over_the_name_length() {
        use name_paint::NameFill;
        if phoenix_theme::active() != phoenix_theme::AppTheme::Dark
            || phoenix_theme::high_contrast()
        {
            return;
        }
        let Some(NameFill::Prism { stops, chars, min }) =
            dns_fill(7, &[0x3498db, 0xfffffe], "\u{1d538}\u{1d56b}_TV")
        else {
            panic!("prism fill");
        };
        assert_eq!(stops, vec![(0x3498db, 0.), (0xfffffe, 0.5), (0x3498db, 1.)]);
        assert_eq!(chars, 7);
        assert_eq!(min, phoenix_theme::z(38.));
    }

    #[test]
    fn role_gradients_go_back_to_the_first_colour_like_the_client_classes() {
        use name_paint::NameFill;
        let two = role_fill([0x9e6bff, 0x9fc1ff, 0x9e6bff], gpui::px(100.));
        assert_eq!(
            two,
            NameFill::Role {
                stops: vec![(0x9e6bff, 0.), (0x9fc1ff, 0.5), (0x9e6bff, 1.)],
                period: gpui::px(100.)
            }
        );
        let holo = role_fill([0xa9c9ff, 0xffbbec, 0xffc3a0], gpui::px(100.));
        assert_eq!(
            holo,
            NameFill::Role {
                stops: vec![
                    (0xa9c9ff, 0.),
                    (0xffbbec, 1. / 3.),
                    (0xffc3a0, 2. / 3.),
                    (0xa9c9ff, 1.)
                ],
                period: gpui::px(100.)
            }
        );
    }
}
