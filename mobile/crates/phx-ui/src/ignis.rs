//! Composants de l'interface Ignis (maquette ignis-mobile.html) : boutons primaire (dégradé flamme et
//! lueur) et secondaire, cartes de réglages, champs, pastilles. Rayons 12 à 22 dp, police Inter.
use super::*;

impl App {
    /// Fond d'un bouton primaire : lueur douce puis dégradé flamme.
    pub(crate) fn fond_primaire(&self, c: &Canvas, r: Rect, radius: f32) {
        ui::shadow(c, r, radius, self.theme.c("ig-glow"), 24.0, 6.0);
        let (cols, pos) = self.theme.flamme();
        ui::grad_rrect(c, r, radius, &cols, &pos);
    }

    /// Fond d'un bouton secondaire : surface, trait fin.
    pub(crate) fn fond_secondaire(&self, c: &Canvas, r: Rect, radius: f32) {
        ui::rrect(c, r, radius, self.theme.c("ig-surface2"));
        ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), radius, 1.0, self.theme.c("ig-line"));
    }

    /// Fond de bouton selon sa couleur demandée : l'accent devient le dégradé flamme.
    pub(crate) fn fond_bouton(&self, c: &Canvas, r: Rect, radius: f32, bg: Color) {
        if bg == self.theme.c("ig-accent") { self.fond_primaire(c, r, radius); }
        else if bg == self.theme.c("ig-surface2") { self.fond_secondaire(c, r, radius); }
        else { ui::rrect(c, r, radius, bg); }
    }

    fn bouton(&mut self, c: &Canvas, r: Rect, label: &str, icon: Option<&str>, primaire: bool, a: Action) {
        let radius = if r.height() >= 48.0 { 16.0 } else if r.height() >= 40.0 { 13.0 } else { 11.0 };
        if primaire { self.fond_primaire(c, r, radius) } else { self.fond_secondaire(c, r, radius) }
        let fg = self.theme.c(if primaire { "ig-on-accent" } else { "ig-text" });
        let st = Style::new(if r.height() >= 48.0 { 15.0 } else { 13.5 }, 700, fg);
        let (tw, _) = ui::measure(&self.text, label, st);
        let iw = if icon.is_some() { 26.0 } else { 0.0 };
        let x0 = r.left + ((r.width() - tw - iw) / 2.0).max(10.0);
        if let Some(ic) = icon { self.icons.draw(c, ic, x0, r.center_y() - 9.0, 18.0, fg); }
        ui::label_vc(c, &self.text, label, x0 + iw, r.top, r.height(), st, r.right - x0 - iw - 8.0);
        self.hits.push((r, a));
    }
    /// Bouton primaire (dégradé flamme).
    pub(crate) fn bouton_primaire(&mut self, c: &Canvas, r: Rect, label: &str, icon: Option<&str>, a: Action) { self.bouton(c, r, label, icon, true, a) }
    /// Bouton secondaire (surface et trait).
    pub(crate) fn bouton_secondaire(&mut self, c: &Canvas, r: Rect, label: &str, icon: Option<&str>, a: Action) { self.bouton(c, r, label, icon, false, a) }

    /// Carte de réglages groupés (`.setg`) : renvoie le bas. Lignes : icône dans une case teintée,
    /// libellé, valeur à droite et chevron ; trait entre les lignes.
    pub(crate) fn carte_reglages(&mut self, c: &Canvas, y: f32, titre: Option<&str>, lignes: Vec<(&str, String, String, Action)>) -> f32 {
        let w = self.w;
        let row = 52.0;
        let th = if titre.is_some() { 26.0 } else { 0.0 };
        let r = Rect::from_xywh(14.0, y, w - 28.0, th + lignes.len() as f32 * row);
        ui::rrect(c, r, 18.0, self.theme.c("ig-surface"));
        ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), 18.0, 1.0, self.theme.c("ig-line"));
        if let Some(t) = titre {
            ui::label_bl(c, &self.text, &t.to_uppercase(), r.left + 14.0, r.top + 20.0, Style::new(11.0, 700, self.theme.c("ig-muted")), r.width() - 28.0);
        }
        for (i, (icon, label, valeur, a)) in lignes.into_iter().enumerate() {
            let rr = Rect::from_xywh(r.left, r.top + th + i as f32 * row, r.width(), row);
            if i > 0 { ui::fill(c, Rect::from_xywh(rr.left, rr.top, rr.width(), 1.0), self.theme.c("ig-line")); }
            let ri = Rect::from_xywh(rr.left + 14.0, rr.center_y() - 16.0, 32.0, 32.0);
            ui::rrect(c, ri, 10.0, self.theme.c("ig-surface2"));
            let ic = if self.icons.has(icon) { icon } else { "SettingsIcon" };
            self.icons.draw(c, ic, ri.left + 7.5, ri.top + 7.5, 17.0, self.theme.c("ig-accent"));
            let vst = Style::new(13.0, 500, self.theme.c("ig-muted"));
            let vw = if valeur.is_empty() { 0.0 } else { ui::measure(&self.text, &valeur, vst).0.min(rr.width() * 0.4) };
            ui::label_vc(c, &self.text, &label, ri.right + 12.0, rr.top, row, Style::new(14.5, 500, self.theme.c("ig-text")), rr.right - ri.right - 12.0 - vw - 44.0);
            let chev = rr.right - 14.0 - 16.0;
            if !valeur.is_empty() { ui::label_vc(c, &self.text, &valeur, chev - 6.0 - vw, rr.top, row, vst, vw + 1.0); }
            self.icons.draw(c, "ChevronSmallRightIcon", chev, rr.center_y() - 8.0, 16.0, self.theme.c("ig-muted"));
            self.hits.push((rr, a));
        }
        r.bottom
    }

    /// Pastille (`.chip`) : renvoie sa largeur.
    pub(crate) fn pastille(&self, c: &Canvas, x: f32, y: f32, label: &str, on: bool) -> f32 {
        let st = Style::new(12.5, 600, self.theme.c(if on { "ig-bg" } else { "ig-soft" }));
        let (tw, _) = ui::measure(&self.text, label, st);
        let r = Rect::from_xywh(x, y, tw + 24.0, 30.0);
        if on { ui::rrect(c, r, 15.0, self.theme.c("ig-text")); } else { self.fond_secondaire(c, r, 15.0); }
        ui::label_centered(c, &self.text, label, r, st, Some(1));
        r.width()
    }

    /// Champ de saisie (`.inp`) : surface, trait ; au focus, trait d'accent et halo.
    pub(crate) fn fond_champ(&self, c: &Canvas, r: Rect, focus: bool) {
        let radius = 15.0;
        if focus { ui::rrect(c, r.with_outset((4.0, 4.0)), radius + 4.0, self.theme.c("ig-mention")); }
        ui::rrect(c, r, radius, self.theme.c("ig-surface"));
        ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), radius, if focus { 1.5 } else { 1.0 }, self.theme.c(if focus { "ig-accent" } else { "ig-line" }));
    }
}
