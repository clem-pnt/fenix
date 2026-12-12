//! Thème de profil (dégradé de fond, surfaces translucides) : `user_profile.theme_colors` [primaire, accent].
use super::*;
use skia_safe::{Paint, Shader, TileMode};

/// Couleurs du thème de profil (primaire, accent) si le profil en définit.
pub(crate) fn couleurs_theme(m: &ProfileMeta) -> Option<(Color, Color)> {
    let v = m.theme_colors.as_ref()?;
    match v.as_slice() { [a, b, ..] => Some((ui::rgb(*a), ui::rgb(*b))), [a] => Some((ui::rgb(*a), ui::rgb(*a))), _ => None }
}

/// Couleur du dégradé vertical à la fraction `t` (0 haut, 1 bas).
pub(crate) fn mixer(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

/// Vrai si le fond (moyenne des deux couleurs) est clair : textes sombres et voiles noirs.
pub(crate) fn fond_clair(a: Color, b: Color) -> bool {
    let m = mixer(a, b, 0.5);
    (0.299 * m.r() as f32 + 0.587 * m.g() as f32 + 0.114 * m.b() as f32) / 255.0 > 0.6
}

/// Dégradé vertical primaire (haut) → accent (bas) sur le rectangle.
#[allow(deprecated)] // ancienne API de dégradés/matrices de skia-safe, à migrer avec sa prochaine montée de version
pub(crate) fn degrade(c: &Canvas, r: Rect, a: Color, b: Color) {
    let cols = [a, b];
    let shader = Shader::linear_gradient(((0.0, r.top), (0.0, r.bottom)), skia_safe::gradient_shader::GradientShaderColors::Colors(&cols), None, TileMode::Clamp, None, None);
    let mut p = Paint::default();
    p.set_shader(shader);
    c.draw_rect(r, &p);
}

impl Theme {
    /// Copie du thème pour une page à thème de profil : surfaces et boutons en voiles translucides,
    /// textes et icônes clairs ou sombres selon le fond.
    pub fn teinte(&self, clair: bool) -> Theme {
        let mut t = self.clone();
        let (v, fort, subtil, txt) = if clair { ((0, 0, 0), 0.14, 0.10, [(23, 23, 26), (43, 45, 49), (78, 80, 88)]) } else { ((255, 255, 255), 0.18, 0.12, [(255, 255, 255), (242, 243, 245), (219, 222, 225)]) };
        let voile = |a: f32| Color::from_argb((a * 255.0) as u8, v.0, v.1, v.2);
        for (k, a) in [("background-surface-high", subtil), ("background-surface-higher", fort), ("background-mod-subtle", subtil), ("background-mod-normal", subtil + 0.02), ("background-mod-strong", fort)] {
            t.set(k, voile(a));
        }
        let rgb = |c: (u8, u8, u8)| Color::from_rgb(c.0, c.1, c.2);
        for (k, c) in [("text-strong", txt[0]), ("text-default", txt[1]), ("icon-default", txt[1]), ("text-muted", txt[2]), ("icon-muted", txt[2])] { t.set(k, rgb(c)); }
        t
    }
}
