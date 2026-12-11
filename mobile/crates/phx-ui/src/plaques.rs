//! Plaques nominatives (collectibles) : rendu commun aux listes (MP, membres) et au panneau utilisateur.
//! Mesuré sur les captures officielles : image calée à droite, pleine hauteur de la ligne, fondu vers la gauche,
//! fond teinté de la couleur de palette. Statique seulement (`static.png`) : la version animée est un `.webm`.
use super::*;
use skia_safe::{BlendMode, Paint, RRect};

/// Couleur de palette (noms de l'API ; teintes approchées, supposées : l'API ne donne que le nom).
pub(crate) fn couleur_palette(p: &str) -> Option<(u8, u8, u8)> {
    Some(match p {
        "crimson" => (0xc4, 0x1e, 0x3a), "berry" => (0xb0, 0x3a, 0xa0), "sky" => (0x3a, 0x9b, 0xdc), "teal" => (0x1a, 0xa8, 0xa0),
        "forest" => (0x2d, 0x8a, 0x4a), "bubble_gum" => (0xf0, 0x6e, 0xb4), "violet" => (0x7a, 0x4a, 0xd8), "cobalt" => (0x2a, 0x4a, 0xc8),
        "clover" => (0x5a, 0xb0, 0x3a), "lemon" => (0xe8, 0xc8, 0x2a), "white" => (0xe8, 0xe8, 0xee), _ => return None,
    })
}

/// Plaque affichable : absente ou expirée (`expires_at` passé) -> None.
pub(crate) fn plaque_valide(u: &User, now_ms: i64) -> Option<Nameplate> {
    let np = u.collectibles.as_ref()?.nameplate.as_ref()?;
    if np.asset.is_empty() || super::effet::expire(np.expires_at.as_deref(), now_ms) { return None; }
    Some(np.clone())
}

impl App {
    /// Plaque de l'utilisateur : celle de l'objet reçu, sinon celle de l'annuaire (autres sources).
    pub(crate) fn plaque_de(&self, u: &User) -> Option<Nameplate> {
        let now = time::now_ms();
        plaque_valide(u, now).or_else(|| self.store.users.get(&u.id).and_then(|x| plaque_valide(x, now)))
    }

    fn plaque_url(&self, np: &Nameplate) -> String {
        // CDN réel : /assets/collectibles/<asset>static.png (asset du type « nameplates/…/nom/ ») ; le faux backend garde son chemin
        if self.cfg.official { format!("{}/assets/collectibles/{}static.png", self.cfg.cdn, np.asset) } else { format!("{}/nameplates/{}static.png", self.cfg.cdn, np.asset) }
    }

    /// Dessine la plaque de `u` dans la ligne `r` (coins `rayon`). Retourne vrai si la ligne porte une plaque
    /// (le fond de palette est alors peint, même si l'image charge encore).
    pub(crate) fn dessiner_plaque(&mut self, c: &Canvas, r: Rect, rayon: f32, u: &User) -> bool {
        let Some(np) = self.plaque_de(u) else { return false };
        c.save();
        c.clip_rrect(RRect::new_rect_xy(r, rayon, rayon), None, true);
        if let Some((cr, cg, cb)) = np.palette.as_deref().and_then(couleur_palette) {
            ui::fill(c, r, Color::from_argb(52, cr, cg, cb));
        }
        let url = self.plaque_url(&np);
        if let Some(img) = self.image(&url) {
            // pleine hauteur ; si l'image est étroite, agrandie pour couvrir au moins 60 % de la ligne
            let (iw, ih) = (img.width() as f32, img.height() as f32);
            let mut h = r.height();
            let mut w = iw / ih * h;
            if w < 0.6 * r.width() { w = 0.6 * r.width(); h = w * ih / iw; }
            let ir = Rect::from_xywh(r.right - w, r.top + (r.height() - h) / 2.0, w, h);
            c.save_layer(&skia_safe::canvas::SaveLayerRec::default().bounds(&r));
            c.draw_image_rect(&img, None, ir, &Paint::default());
            // fondu : transparent au bord gauche de l'image, opaque à ~45 % de sa largeur
            let x0 = ir.left.max(r.left);
            let x1 = x0 + (r.right - x0) * 0.55;
            let cols = [Color::from_argb(0, 0, 0, 0), Color::from_argb(255, 0, 0, 0)];
            if let Some(sh) = skia_safe::Shader::linear_gradient(((x0, 0.0), (x1, 0.0)), skia_safe::gradient_shader::GradientShaderColors::Colors(&cols), None, skia_safe::TileMode::Clamp, None, None) {
                let mut p = Paint::default(); p.set_shader(sh); p.set_blend_mode(BlendMode::DstIn);
                c.draw_rect(r, &p);
            }
            c.restore();
        }
        c.restore();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn avec(exp: Option<&str>) -> User {
        User { collectibles: Some(Collectibles { nameplate: Some(Nameplate { asset: "nameplates/x/".into(), expires_at: exp.map(String::from), ..Default::default() }) }), ..Default::default() }
    }
    #[test]
    fn expiration() {
        let now = time::parse_iso("2026-06-01T00:00:00Z").unwrap();
        assert!(plaque_valide(&avec(None), now).is_some());
        assert!(plaque_valide(&avec(Some("2026-01-01T00:00:00Z")), now).is_none());
        assert!(plaque_valide(&avec(Some("2027-01-01T00:00:00Z")), now).is_some());
        assert!(plaque_valide(&avec(Some("1767225600000")), now).is_none()); // ms numériques, passé
        assert!(plaque_valide(&User::default(), now).is_none());
    }
    #[test]
    fn palette_connue() { assert!(couleur_palette("cobalt").is_some()); assert!(couleur_palette("inconnue").is_none()); }
}
