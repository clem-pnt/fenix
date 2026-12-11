//! Tiroirs (feuilles du bas) : comportement commun, comme les feuilles Android officielles.
//! - glisser vers le bas la poignée OU le contenu (déjà en haut) : la feuille suit le doigt et se ferme au lâcher
//!   si la distance ou la vitesse dépasse le seuil, sinon elle revient ;
//! - glisser vers le haut : la feuille se déplie (mi-hauteur -> plein écran) puis le contenu défile ;
//! - le fond assombri est proportionnel à la position de la feuille ;
//! - les zones tactiles suivent la feuille (elles sont enregistrées à l'endroit où elle est dessinée, voir zones.rs).
//!
//! La logique du geste (`glisser`, `relacher`) est pure et testée ; `App::tiroir_haut` / `tiroir_cadre` posent la feuille
//! et l'enregistrent, `App::tiroir_input` pilote le geste (appelé avant tous les autres gestionnaires d'entrée).
use super::*;

/// Distance de fermeture (dp) : au-delà, la feuille tirée sous sa position de repos se ferme.
pub(crate) const SEUIL_DISTANCE: f32 = 120.0;
/// Vitesse de lancer (dp/s) qui suffit à fermer, replier ou déplier.
pub(crate) const SEUIL_VITESSE: f32 = 900.0;
/// Mouvement (dp) avant de décider que le geste est vertical.
const PENTE: f32 = 8.0;
/// Hauteur de la zone de la poignée (dp) depuis le haut de la feuille.
pub(crate) const POIGNEE_H: f32 = 36.0;

/// Hauteurs visibles au repos : `mi` (ouverture) et `plein` (dépliée), en dp, zone de geste de la barre de navigation comprise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Dim { pub mi: f32, pub plein: f32 }
impl Dim {
    /// Feuille de hauteur fixe (non dépliable).
    pub fn fixe(h: f32) -> Dim { Dim { mi: h, plein: h } }
    pub fn marge(&self) -> f32 { (self.plein - self.mi).max(0.0) }
}

/// Position du geste : dépli (0 = mi-hauteur, 1 = plein) et décalage vers le bas sous la position de repos (dp).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub(crate) struct Etat { pub ext: f32, pub decal: f32 }

/// Issue d'un geste relâché.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Fin { Fermer, Mi, Plein }

/// Hauteur visible de la feuille au repos pour ce dépli.
pub(crate) fn hauteur(e: Etat, d: Dim) -> f32 { d.mi + d.marge() * e.ext.clamp(0.0, 1.0) }

/// Applique un déplacement vertical du doigt (`dy` > 0 : vers le bas) : défilement imbriqué.
/// Vers le haut : d'abord remonter la feuille, puis la déplier, puis faire défiler le contenu.
/// Vers le bas : d'abord ramener le contenu en haut, puis replier la feuille, puis la descendre.
/// `poignee` : geste sur la poignée, le contenu ne défile jamais. Renvoie vrai si le contenu a défilé.
pub(crate) fn glisser(e: &mut Etat, d: Dim, defil: &mut f32, defil_max: f32, dy: f32, poignee: bool) -> bool {
    let marge = d.marge();
    let mut defile = false;
    if dy < 0.0 {
        let mut haut = -dy;
        if e.decal > 0.0 { let t = haut.min(e.decal); e.decal -= t; haut -= t; }
        if haut > 0.0 && marge > 0.0 && e.ext < 1.0 { let t = haut.min((1.0 - e.ext) * marge); e.ext += t / marge; haut -= t; }
        if haut > 0.0 && !poignee {
            let avant = *defil;
            *defil = (*defil + haut).min(defil_max.max(0.0)).max(*defil);
            defile = *defil != avant;
        }
    } else if dy > 0.0 {
        let mut bas = dy;
        if !poignee && *defil > 0.0 { let t = bas.min(*defil); *defil -= t; bas -= t; defile = true; }
        if bas > 0.0 && marge > 0.0 && e.ext > 0.0 { let t = bas.min(e.ext * marge); e.ext -= t / marge; bas -= t; }
        if bas > 0.0 { e.decal = (e.decal + bas).min(hauteur(*e, d)); }
    }
    e.ext = e.ext.clamp(0.0, 1.0);
    defile
}

/// Distance de fermeture pour cette feuille : jamais plus du tiers de sa hauteur de repos.
pub(crate) fn seuil_distance(d: Dim) -> f32 { SEUIL_DISTANCE.min(d.mi * 0.35) }

/// Décision au lâcher (`v` en dp/s, positif vers le bas).
pub(crate) fn relacher(e: Etat, d: Dim, v: f32) -> Fin {
    let marge = d.marge();
    if e.decal > 0.0 {
        if v > SEUIL_VITESSE || e.decal > seuil_distance(d) { return Fin::Fermer; }
        if v < -SEUIL_VITESSE && marge > 0.0 { return Fin::Plein; }
        return Fin::Mi;
    }
    if marge <= 0.0 { return Fin::Mi; }
    if v > SEUIL_VITESSE { Fin::Mi } else if v < -SEUIL_VITESSE { Fin::Plein } else if e.ext >= 0.5 { Fin::Plein } else { Fin::Mi }
}

/// Opacité du fond assombri (0 à 1) : suit l'ouverture et la position de la feuille.
pub(crate) fn fond(p: f32, e: Etat, d: Dim) -> f32 {
    let h = hauteur(e, d).max(1.0);
    (p * (1.0 - (e.decal / h).clamp(0.0, 1.0))).clamp(0.0, 1.0)
}

/// Vitesse verticale (dp/s, positive vers le bas) sur les derniers échantillons.
pub(crate) fn vitesse(samples: &[(f32, std::time::Instant)]) -> f32 {
    if samples.len() < 2 { return 0.0; }
    let (a, b) = (samples[0], *samples.last().unwrap());
    (b.0 - a.0) / b.1.duration_since(a.1).as_secs_f32().max(0.008)
}

/// Une feuille du bas identifiable (le geste n'agit que sur celle qui l'a commencé).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cle {
    /// Menu contextuel d'un salon ou d'un MP (menus.rs).
    Menu,
    /// Feuilles du serveur (guild.rs), avec le numéro de la sous-feuille.
    Guilde(u8),
    /// Notifications d'un salon (requests.rs).
    NotifsSalon,
    Profil,
    /// Actions d'un message (actions.rs) et sélecteur d'émojis.
    Actions,
    Picker,
    /// Aperçu d'invitation (links.rs).
    Invitation,
    /// Aperçu d'un tag de serveur (tagapercu.rs).
    TagApercu,
    /// Feuille d'un badge (badges.rs).
    Badge,
}

/// Feuille posée à la dernière image.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Cadre {
    pub cle: Cle,
    /// Toute la feuille.
    pub rect: Rect,
    /// Où le geste vertical est pris en charge (la feuille entière, ou son seul en-tête).
    pub zone: Rect,
    pub poignee: Rect,
    pub dim: Dim,
    pub defil_max: f32,
}

struct Geste { cle: Cle, sx: f32, sy: f32, poignee: bool, vertical: bool, bouge: bool, samples: Vec<(f32, std::time::Instant)> }

#[derive(Default)]
pub(crate) struct Tiroir {
    /// Feuille du dessus à la dernière image (vidée au début de chaque image).
    pub cadre: Option<Cadre>,
    /// Feuille propriétaire de l'état de geste ci-dessous.
    pub proprio: Option<Cle>,
    pub ext: Spring,
    pub decal: Spring,
    geste: Option<Geste>,
}

fn contient(r: &Rect, x: f32, y: f32) -> bool { x >= r.left && x < r.right && y >= r.top && y < r.bottom }

impl Tiroir {
    fn etat_de(&self, cle: Cle) -> Etat {
        if self.proprio == Some(cle) { Etat { ext: self.ext.value, decal: self.decal.value.max(0.0) } } else { Etat::default() }
    }
    fn reinit(&mut self) {
        self.proprio = None; self.ext = Spring::new(0.0); self.decal = Spring::new(0.0); self.geste = None;
    }
    pub fn en_geste(&self) -> bool { self.geste.as_ref().map(|g| g.vertical).unwrap_or(false) }
}

impl App {
    /// Animations du dépli et du retour (appelé à chaque image).
    pub(crate) fn tiroir_step(&mut self, dt: f32) -> bool {
        if self.tir.en_geste() { return true; }
        let a = self.tir.ext.step(dt);
        self.tir.decal.step(dt) | a
    }
    pub(crate) fn tiroir_settle(&mut self) {
        for s in [&mut self.tir.ext, &mut self.tir.decal] { s.value = s.target; s.vel = 0.0; }
    }
    pub(crate) fn tiroir_debut_image(&mut self) { self.tir.cadre = None; }

    /// Une feuille s'ouvre : son état de geste repart de zéro.
    pub(crate) fn tiroir_reinit_pour(&mut self, cle: Cle) { if self.tir.proprio == Some(cle) { self.tir.reinit(); } }

    /// Décalage vers le bas actuel d'une feuille (dp).
    pub(crate) fn tiroir_decal(&self, cle: Cle) -> f32 { self.tir.etat_de(cle).decal }

    /// Pose une feuille : renvoie le haut de la feuille (dp) et l'enregistre pour le geste.
    /// `p` : ouverture (0 à 1) ; `zone` : hauteur depuis le haut de la feuille où le geste est pris en charge (par défaut toute la feuille).
    pub(crate) fn tiroir_haut(&mut self, cle: Cle, p: f32, dim: Dim, defil_max: f32, zone: Option<f32>) -> f32 {
        // fermée (ou presque) : l'état du geste n'a plus lieu d'être
        if p < 0.02 && self.tir.proprio == Some(cle) && !self.tir.en_geste() { self.tir.reinit(); }
        let e = self.tir.etat_de(cle);
        let (w, h) = (self.w, self.h);
        let top = h - hauteur(e, dim) * p + e.decal;
        let rect = Rect::from_ltrb(0.0, top, w, h + 40.0);
        let poignee = Rect::from_xywh(0.0, top, w, POIGNEE_H);
        let zone = match zone { Some(zh) => Rect::from_xywh(0.0, top, w, zh), None => rect };
        self.tir.cadre = Some(Cadre { cle, rect, zone, poignee, dim, defil_max });
        top
    }

    /// Feuille complète : fond assombri (cliquable pour fermer), feuille, poignée. Renvoie le haut de la feuille.
    pub(crate) fn tiroir_cadre(&mut self, c: &Canvas, cle: Cle, p: f32, dim: Dim, defil_max: f32, fermer: Action, neutre: Action, fond_c: Color, rayon: f32) -> f32 {
        let (w, h) = (self.w, self.h);
        let e = self.tir.etat_de(cle);
        self.hits.clear();
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb((fond(p.clamp(0.0, 1.0), e, dim) * 140.0) as u8, 0, 0, 0));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), fermer));
        let top = self.tiroir_haut(cle, p, dim, defil_max, None);
        let sr = Rect::from_xywh(0.0, top, w, h + 40.0 - top);
        ui::rrect_radii(c, sr, [rayon, rayon, 0.0, 0.0], fond_c);
        self.hits.push((sr, neutre));
        ui::rrect(c, Rect::from_xywh(w / 2.0 - 18.0, top + 8.0, 36.0, 4.0), 2.0, self.theme.c("background-mod-strong"));
        top
    }

    /// Défilement du contenu d'une feuille (None : le contenu ne défile pas par ce mécanisme).
    fn tiroir_defil(&mut self, cle: Cle) -> Option<&mut Scroll> {
        match cle {
            Cle::Menu => Some(&mut self.menus.sc),
            Cle::Guilde(_) => Some(&mut self.gui.members_scroll),
            Cle::Profil => Some(&mut self.profile.sc),
            Cle::Picker => Some(&mut self.ux.picker_scroll),
            Cle::Badge => Some(&mut self.bdg.sc),
            _ => None,
        }
    }

    /// Ferme la feuille en repartant de sa position actuelle (pas de saut) avec la vitesse du doigt.
    fn tiroir_fermer(&mut self, cle: Cle, decal: f32, v: f32, hv: f32) {
        let hv = hv.max(1.0);
        let reprise = |s: &mut Spring| { s.value = (s.value - decal / hv * if s.value > 0.0 { 1.0 } else { 0.0 }).max(0.0); s.target = 0.0; s.vel = if v > 0.0 { -v / hv } else { 0.0 }; };
        match cle {
            Cle::Menu => reprise(&mut self.menus.anim),
            Cle::Guilde(_) => reprise(&mut self.gui.anim),
            Cle::NotifsSalon => reprise(&mut self.req.anim),
            Cle::Profil => { reprise(&mut self.profile.anim); }
            Cle::Actions => reprise(&mut self.ux.sheet_anim),
            Cle::Picker => { reprise(&mut self.ux.picker_anim); if self.focus == Focus::Search { self.focus = Focus::None; } }
            Cle::Invitation => reprise(&mut self.liens.inv_anim),
            Cle::TagApercu => reprise(&mut self.tagap.anim),
            Cle::Badge => reprise(&mut self.bdg.feuille),
        }
        self.tir.decal = Spring::new(0.0);
    }

    fn tiroir_annuler_pointeurs(&mut self) {
        self.ptr = None;
        self.friends.touch = None;
        self.liens.touch = None;
        for s in [&mut self.sc_chat, &mut self.sc_channels, &mut self.sc_guilds, &mut self.sc_dms, &mut self.ux.picker_scroll, &mut self.gui.members_scroll, &mut self.req.scroll, &mut self.notifs.scroll, &mut self.you.scroll, &mut self.set.scroll, &mut self.profile.sc, &mut self.menus.sc] { s.dragging = false; }
    }

    /// Entrées tactiles des feuilles du bas. Vrai si l'événement est consommé (geste vertical pris en charge).
    pub(crate) fn tiroir_input(&mut self, i: Input) -> bool {
        match i {
            Input::Down { x, y } => {
                self.tir.geste = None;
                let Some(cad) = self.tir.cadre else { return false };
                if !contient(&cad.zone, x, y) { return false; }
                // un geste commence : on arrête l'animation de retour et on prend la main sur l'état
                if self.tir.proprio != Some(cad.cle) { self.tir.reinit(); self.tir.proprio = Some(cad.cle); }
                self.tir.ext.target = self.tir.ext.value; self.tir.ext.vel = 0.0;
                self.tir.decal.target = self.tir.decal.value; self.tir.decal.vel = 0.0;
                let poignee = contient(&cad.poignee, x, y);
                self.tir.geste = Some(Geste { cle: cad.cle, sx: x, sy: y, poignee, vertical: false, bouge: false, samples: vec![(y, std::time::Instant::now())] });
                false
            }
            Input::Move { x, y } => {
                let Some(cad) = self.tir.cadre else { self.tir.geste = None; return false };
                let Some(g) = self.tir.geste.as_mut() else { return false };
                if g.cle != cad.cle { self.tir.geste = None; return false; }
                if !g.vertical {
                    let (dx, dy) = (x - g.sx, y - g.sy);
                    if dy.abs() > PENTE && dy.abs() > dx.abs() {
                        g.vertical = true;
                        self.tiroir_annuler_pointeurs();
                    } else { return false; }
                }
                let g = self.tir.geste.as_mut().unwrap();
                let dy = y - g.samples.last().map(|s| s.0).unwrap_or(y);
                g.samples.push((y, std::time::Instant::now())); if g.samples.len() > 6 { g.samples.remove(0); }
                // premier mouvement vertical : on rattrape la distance parcourue depuis le toucher
                let dy = if !g.bouge { g.bouge = true; y - g.sy } else { dy };
                let poignee = g.poignee;
                let cle = g.cle;
                let mut e = Etat { ext: self.tir.ext.value, decal: self.tir.decal.value };
                let mut defil = self.tiroir_defil(cle).map(|s| s.offset).unwrap_or(0.0);
                let max = if self.tiroir_defil(cle).is_some() { cad.defil_max } else { 0.0 };
                glisser(&mut e, cad.dim, &mut defil, max, dy, poignee);
                if let Some(s) = self.tiroir_defil(cle) { s.offset = defil; s.vel = 0.0; s.dragging = true; }
                self.tir.ext = Spring::new(e.ext);
                self.tir.decal = Spring::new(e.decal);
                true
            }
            Input::Up { .. } | Input::Cancel => {
                let Some(g) = self.tir.geste.take() else { return false };
                if !g.vertical { return false; }
                let Some(cad) = self.tir.cadre.filter(|c| c.cle == g.cle) else { return true };
                self.tiroir_annuler_pointeurs();
                let v = if matches!(i, Input::Cancel) { 0.0 } else { vitesse(&g.samples).clamp(-8000.0, 8000.0) };
                let e = Etat { ext: self.tir.ext.value, decal: self.tir.decal.value };
                let feuille_bouge = e.decal > 0.0 || (e.ext > 0.0 && e.ext < 1.0);
                if !feuille_bouge {
                    // contenu seul : lancer (le défilement garde son inertie)
                    if let Some(s) = self.tiroir_defil(g.cle) { s.vel = -v; s.dragging = false; }
                    self.tir.ext.target = e.ext; self.tir.decal.target = 0.0;
                    return true;
                }
                if let Some(s) = self.tiroir_defil(g.cle) { s.dragging = false; }
                match relacher(e, cad.dim, v) {
                    Fin::Fermer => self.tiroir_fermer(g.cle, e.decal, v, hauteur(e, cad.dim)),
                    Fin::Mi => { self.tir.ext.target = 0.0; self.tir.decal.target = 0.0; }
                    Fin::Plein => { self.tir.ext.target = 1.0; self.tir.decal.target = 0.0; }
                }
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const D: Dim = Dim { mi: 300.0, plein: 600.0 };
    const F: Dim = Dim { mi: 300.0, plein: 300.0 };

    #[test]
    fn vers_le_haut_deplie_puis_defile() {
        let (mut e, mut d) = (Etat::default(), 0.0);
        assert!(!glisser(&mut e, D, &mut d, 200.0, -150.0, false));
        assert_eq!((e.ext, d), (0.5, 0.0));
        // le reste déplie jusqu'au bout, l'excédent fait défiler
        assert!(glisser(&mut e, D, &mut d, 300.0, -400.0, false));
        assert_eq!(e.ext, 1.0);
        assert_eq!(d, 250.0);
        glisser(&mut e, D, &mut d, 260.0, -400.0, false);
        assert_eq!(d, 260.0, "le défilement est borné");
    }

    #[test]
    fn vers_le_bas_defile_puis_replie_puis_descend() {
        let mut e = Etat { ext: 1.0, decal: 0.0 };
        let mut d = 100.0;
        glisser(&mut e, D, &mut d, 200.0, 60.0, false);
        assert_eq!((e.ext, d, e.decal), (1.0, 40.0, 0.0));
        glisser(&mut e, D, &mut d, 200.0, 100.0, false);
        assert_eq!(d, 0.0);
        assert!((e.ext - (1.0 - 60.0 / 300.0)).abs() < 1e-5);
        glisser(&mut e, D, &mut d, 200.0, 500.0, false);
        assert_eq!(e.ext, 0.0);
        assert!(e.decal > 0.0);
    }

    #[test]
    fn la_poignee_ne_fait_jamais_defiler() {
        let mut e = Etat { ext: 1.0, decal: 0.0 };
        let mut d = 80.0;
        glisser(&mut e, D, &mut d, 200.0, 50.0, true);
        assert_eq!(d, 80.0);
        assert!(e.ext < 1.0);
        let mut e = Etat::default();
        let mut d = 0.0;
        glisser(&mut e, F, &mut d, 200.0, -90.0, true);
        assert_eq!(d, 0.0);
    }

    #[test]
    fn feuille_fixe_ne_se_deplie_pas_et_se_ferme_en_tirant() {
        let (mut e, mut d) = (Etat::default(), 0.0);
        glisser(&mut e, F, &mut d, 0.0, -50.0, false);
        assert_eq!((e.ext, d), (0.0, 0.0));
        glisser(&mut e, F, &mut d, 0.0, 70.0, false);
        assert_eq!(e.decal, 70.0);
        // remonter le doigt ramène la feuille avant tout dépli
        glisser(&mut e, F, &mut d, 0.0, -30.0, false);
        assert_eq!(e.decal, 40.0);
    }

    #[test]
    fn contenu_pas_en_haut_ne_ferme_pas() {
        let mut e = Etat::default();
        let mut d = 50.0;
        assert!(glisser(&mut e, F, &mut d, 100.0, 30.0, false));
        assert_eq!((e.decal, d), (0.0, 20.0));
    }

    #[test]
    fn seuils_de_fermeture() {
        let e = |decal| Etat { ext: 0.0, decal };
        assert_eq!(relacher(e(60.0), F, 0.0), Fin::Mi, "trop court : retour");
        assert_eq!(relacher(e(110.0), F, 0.0), Fin::Fermer, "seuil proportionnel à la hauteur (35 %)");
        assert_eq!(relacher(e(10.0), F, 1500.0), Fin::Fermer, "lancer rapide");
        assert_eq!(relacher(e(100.0), F, -1500.0), Fin::Mi, "lancer vers le haut sur feuille fixe");
        let grande = Dim { mi: 600.0, plein: 600.0 };
        assert_eq!(relacher(e(100.0), grande, 0.0), Fin::Mi);
        assert_eq!(relacher(e(125.0), grande, 0.0), Fin::Fermer, "plafond 120 dp");
    }

    #[test]
    fn deplie_ou_replie_selon_position_et_vitesse() {
        let ext = |x| Etat { ext: x, decal: 0.0 };
        assert_eq!(relacher(ext(0.3), D, 0.0), Fin::Mi);
        assert_eq!(relacher(ext(0.7), D, 0.0), Fin::Plein);
        assert_eq!(relacher(ext(0.3), D, -1200.0), Fin::Plein);
        assert_eq!(relacher(ext(0.8), D, 1200.0), Fin::Mi, "un lancer vers le bas replie avant de fermer");
        assert_eq!(relacher(ext(0.0), F, 0.0), Fin::Mi);
        assert_eq!(relacher(ext(0.0), D, -1200.0), Fin::Plein);
    }

    #[test]
    fn fond_suit_la_feuille() {
        let d = Dim::fixe(400.0);
        assert_eq!(fond(1.0, Etat::default(), d), 1.0);
        assert!((fond(1.0, Etat { ext: 0.0, decal: 200.0 }, d) - 0.5).abs() < 1e-6);
        assert_eq!(fond(1.0, Etat { ext: 0.0, decal: 400.0 }, d), 0.0);
        assert_eq!(fond(0.5, Etat::default(), d), 0.5);
    }

    #[test]
    fn vitesse_du_doigt() {
        let t0 = std::time::Instant::now();
        let t1 = t0 + std::time::Duration::from_millis(100);
        assert!((vitesse(&[(100.0, t0), (150.0, t1)]) - 500.0).abs() < 1.0);
        assert_eq!(vitesse(&[(1.0, t0)]), 0.0);
    }
}
