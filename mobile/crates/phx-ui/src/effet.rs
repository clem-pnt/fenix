//! Thème de profil (dégradé de fond, surfaces translucides) et effet de profil animé (Nitro).
//! Formats d'API supposés d'après docs.discord.food : `user_profile.theme_colors` [primaire, accent],
//! `user_profile.profile_effect {id, expires_at}` et GET /user-profile-effects (`profile_effect_configs`).
use super::*;
use skia_safe::{Paint, Shader, TileMode};

/// Largeur de la carte de profil de référence pour les positions et tailles des couches (px).
const CARTE_REF: f32 = 450.0;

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
pub(crate) fn degrade(c: &Canvas, r: Rect, a: Color, b: Color) {
    let cols = [a, b];
    let shader = Shader::linear_gradient(((0.0, r.top), (0.0, r.bottom)), skia_safe::gradient_shader::GradientShaderColors::Colors(&cols), None, TileMode::Clamp, None, None);
    let mut p = Paint::default();
    p.set_shader(shader);
    c.draw_rect(r, &p);
}

/// Instant (ms) à l'intérieur de l'animation d'une couche, ou None si la couche est cachée
/// (avant `start`, après la fin d'une couche sans boucle, ou pendant le délai entre deux boucles).
pub(crate) fn temps_couche(ms: i64, start: u64, total: u64, boucle: bool, delai: u64) -> Option<u64> {
    let t = ms - start as i64;
    if t < 0 || total == 0 { return None; }
    let t = t as u64;
    if !boucle { return if t < total { Some(t) } else { None }; }
    let r = t % (total + delai);
    if r < total { Some(r) } else { None }
}

/// Vrai si l'effet a expiré (`expires_at` ISO 8601 passé).
pub(crate) fn expire(expires_at: Option<&str>, now_ms: i64) -> bool {
    expires_at.and_then(|e| e.parse::<i64>().ok().or_else(|| time::parse_iso(e))).map(|t| t <= now_ms).unwrap_or(false)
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

impl App {
    /// Demande (une fois par session) la liste des effets de profil.
    fn effets_necessaires(&mut self) {
        if self.effets.is_none() && !self.effets_demande { self.effets_demande = true; self.cmd(Command::FetchProfileEffects); }
    }

    /// Dessine les couches de l'effet de profil par-dessus la page (sans toucher aux zones tactiles).
    /// `cle` identifie le profil affiché : l'animation repart à zéro quand il change ou revient.
    pub(crate) fn draw_effet(&mut self, c: &Canvas, cle: Id, effet: Option<&ProfileEffect>, zone: Rect) {
        let Some(e) = effet else { return };
        if expire(e.expires_at.as_deref(), self.clock.now) { return; }
        self.effets_necessaires();
        let Some(cfg) = self.effets.as_ref().and_then(|l| l.iter().find(|x| x.id == e.id)).cloned() else { return };
        // t0 : première image où cet effet est dessiné (ré-armé si la page a cessé de l'être)
        let derniere = self.effet_vu;
        let nouveau = !matches!(self.effet_t0, Some((k, _)) if k == cle) || derniere + 1 < self.effet_image;
        if nouveau { self.effet_t0 = Some((cle, self.t0.elapsed().as_millis() as i64)); }
        self.effet_vu = self.effet_image;
        let ms = self.effet_t0.map(|(_, t)| if self.frozen_time.is_some() { 0 } else { self.t0.elapsed().as_millis() as i64 - t }).unwrap_or(0);
        let k = zone.width() / CARTE_REF;
        c.save();
        c.clip_rect(zone, None, true);
        let mut sampling = Paint::default(); sampling.set_anti_alias(true);
        let opts = skia_safe::SamplingOptions::new(skia_safe::FilterMode::Linear, skia_safe::MipmapMode::None);
        if !self.set.lecture_auto {
            // mouvement réduit : image statique de la config
            if let Some(img) = cfg.reduced_motion_src.clone().and_then(|u| self.image(&u)) {
                let r = Rect::from_xywh(zone.left, zone.top, zone.width(), zone.width() * img.height() as f32 / img.width() as f32);
                c.draw_image_rect_with_sampling_options(&img, None, r, opts, &sampling);
            }
            c.restore();
            return;
        }
        let mut couches = cfg.effects.clone();
        couches.sort_by_key(|l| l.z_index);
        let mut pret = true;
        for l in &couches {
            let Some(statique) = self.image(&l.src) else { pret = false; continue };
            self.animation_visible = true;
            let img = match self.animations.duree(&l.src) {
                Some(total) => {
                    let Some(t) = temps_couche(ms, l.start, total, l.boucle, l.loop_delay) else { continue };
                    match self.animations.image_a(&l.src, t) { Some(i) => i, None => statique }
                }
                None => { if ms < l.start as i64 { continue; } statique }
            };
            let (w, h) = if l.width > 0.0 && l.height > 0.0 { (l.width, l.height) } else { (img.width() as f32, img.height() as f32) };
            let r = Rect::from_xywh(zone.left + l.position.x * k, zone.top + l.position.y * k, w * k, h * k);
            c.draw_image_rect_with_sampling_options(&img, None, r, opts, &sampling);
        }
        c.restore();
        // images encore en chargement : l'intro ne démarre qu'une fois tout prêt
        if !pret { self.effet_t0 = Some((cle, self.t0.elapsed().as_millis() as i64)); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn couches_sans_boucle_avec_boucle_et_delai() {
        assert_eq!(temps_couche(-1, 0, 1000, false, 0), None);
        assert_eq!(temps_couche(500, 0, 1000, false, 0), Some(500));
        assert_eq!(temps_couche(1000, 0, 1000, false, 0), None);
        assert_eq!(temps_couche(1500, 500, 1000, true, 0), Some(0));
        assert_eq!(temps_couche(1200, 0, 1000, true, 500), None);
        assert_eq!(temps_couche(1600, 0, 1000, true, 500), Some(100));
        assert_eq!(temps_couche(100, 200, 1000, true, 0), None);
    }
    #[test]
    fn expiration() {
        assert!(!expire(None, 10));
        assert!(expire(Some("2020-01-01T00:00:00.000000+00:00"), 1_700_000_000_000));
        assert!(!expire(Some("2099-01-01T00:00:00.000000+00:00"), 1_700_000_000_000));
    }
    #[test]
    fn theme_clair_ou_sombre_et_degrade() {
        assert!(fond_clair(ui::rgb(0xffffff), ui::rgb(0xeeeeee)));
        assert!(!fond_clair(ui::rgb(0x1a1040), ui::rgb(0x402060)));
        assert_eq!(mixer(ui::rgb(0), ui::rgb(0xffffff), 0.5).r(), 128);
        let m = ProfileMeta { theme_colors: Some(vec![0xff0000, 0x0000ff]), ..Default::default() };
        assert_eq!(couleurs_theme(&m).map(|c| (c.0.r(), c.1.b())), Some((255, 255)));
        assert!(couleurs_theme(&ProfileMeta::default()).is_none());
    }
}
