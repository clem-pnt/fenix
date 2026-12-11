//! Écran « Badges : <nom> » et feuille d'un badge, ouverts au toucher d'une pastille de badge (profil, onglet Vous).
//!
//! - Écran plein : croix, titre centré, trait, titre de section, grille de tuiles (tous les badges du profil, ordre de l'API),
//!   bouton « Afficher tes badges » (ouvre la même page pour notre propre compte ; caché quand c'est déjà nous).
//! - Feuille du bas (tiroir.rs) : icône, NOM EN CAPITALES (ABC Ginto Nord), sous-ligne (ancienneté, date de déverrouillage),
//!   carte de description (`description` de l'API) et, pour les badges à paliers, « Progression de <nom> ».
//!
//! Données : `badges[]` de `GET /users/{id}/profile` (id, icon, description, link). Rien n'est inventé côté réseau : les icônes
//! sont celles des pastilles (`/badge-icons/<icon>.png`, supposé), les paliers sans icône connue sont dessinés (pastille numérotée).
//! `link` : « En savoir plus » affiche « Bientôt » (aucun navigateur ouvert).
use super::*;
use skia_safe::Point;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum BA { Fermer, Feuille(usize), FermerFeuille, Moi, Bientot, Neutral }

/// Paliers du badge d'ancienneté du compte : (nom, années). Relevée sur l'appli officielle 2026.
pub(crate) const PALIERS: [(&str, u32); 9] = [
    ("Graine", 1), ("Germe", 2), ("Petit arbre", 3), ("Bourgeon", 4), ("Fleur", 5),
    ("Conifère", 6), ("Séquoia", 7), ("Grand pin", 8), ("Stromatolite", 9),
];

/// Palier (1 à 9) d'un badge d'ancienneté. L'identifiant `account_age_<n>` est SUPPOSÉ (non vérifié sur l'API réelle) :
/// un identifiant inconnu ne donne ni palier, ni progression, ni ancienneté.
pub(crate) fn palier_de(id: &str) -> Option<u32> {
    let n: u32 = id.strip_prefix("account_age_")?.parse().ok()?;
    if (1..=PALIERS.len() as u32).contains(&n) { Some(n) } else { None }
}

/// Nom d'un palier.
pub(crate) fn nom_palier(n: u32) -> Option<&'static str> { PALIERS.get((n as usize).checked_sub(1)?).map(|p| p.0) }

/// « 1 an », « 5 ans ».
pub(crate) fn seuil(n: u32) -> String { if n <= 1 { format!("{n} an") } else { format!("{n} ans") } }

/// Date de création (ms Unix) d'un compte, dérivée de son identifiant (flocon Discord).
pub(crate) fn creation_ms(id: u64) -> i64 { ((id >> 22) + 1_420_070_400_000) as i64 }

fn bissextile(y: i64) -> bool { (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 }

/// Ancienneté (années, mois entiers) entre la création et maintenant.
pub(crate) fn anciennete(creation: i64, now: i64) -> (u32, u32) {
    let (y0, m0, d0) = time::civil(creation.div_euclid(86_400_000));
    let (y1, m1, d1) = time::civil(now.div_euclid(86_400_000));
    let mut mois = (y1 - y0) * 12 + (m1 - m0);
    if d1 < d0 { mois -= 1; }
    let mois = mois.max(0) as u32;
    (mois / 12, mois % 12)
}

/// « 4 ans, 7 mois », « 1 an », « 7 mois », « Moins d'un mois ».
pub(crate) fn texte_anciennete((ans, mois): (u32, u32)) -> String {
    match (ans, mois) {
        (0, 0) => "Moins d'un mois".into(),
        (0, m) => format!("{m} mois"),
        (a, 0) => seuil(a),
        (a, m) => format!("{}, {m} mois", seuil(a)),
    }
}

/// Date de déverrouillage du palier `n` : la date de création du compte + `n` ans, « 07/04/2026 ».
pub(crate) fn date_palier(creation: i64, n: u32) -> String {
    let (y, m, d) = time::civil(creation.div_euclid(86_400_000));
    let y = y + n as i64;
    let d = if m == 2 && d == 29 && !bissextile(y) { 28 } else { d };
    format!("{d:02}/{m:02}/{y}")
}

/// Nom français d'un badge connu (supposé, de mémoire) ; à défaut, la description de l'API.
pub(crate) fn nom_badge(b: &Badge) -> String {
    if let Some(n) = palier_de(&b.id).and_then(nom_palier) { return n.to_string(); }
    let n = match b.id.as_str() {
        "staff" => "Employé Discord", "partner" => "Partenaire Discord", "premium" => "Abonné Nitro",
        "hypesquad" => "Événements HypeSquad", "hypesquad_house_1" => "HypeSquad Bravery", "hypesquad_house_2" => "HypeSquad Brilliance",
        "hypesquad_house_3" => "HypeSquad Balance", "bug_hunter_level_1" | "bug_hunter_level_2" => "Chasseur de bugs",
        "early_supporter" => "Soutien de la première heure", "verified_developer" => "Développeur de bot vérifié",
        "active_developer" => "Développeur actif", "quest_completed" => "Quêtes",
        _ => return b.description.clone(),
    };
    n.to_string()
}

pub(crate) struct Badges {
    qui: Option<Id>,
    nom: String,
    liste: Vec<Badge>,
    sel: Option<usize>,
    /// Écran (0 à 1) et feuille (0 à 1).
    pub(crate) anim: Spring,
    pub(crate) feuille: Spring,
    pub(crate) sc: Scroll,
    bientot: f32,
}
impl Default for Badges {
    fn default() -> Self { Badges { qui: None, nom: String::new(), liste: vec![], sel: None, anim: Spring::new(0.0), feuille: Spring::new(0.0), sc: Scroll::default(), bientot: 0.0 } }
}

impl App {
    /// Ouvre l'écran des badges de `qui` ; `sel` ouvre aussi la feuille de ce badge.
    pub(crate) fn badges_ouvrir(&mut self, qui: Id, nom: String, liste: Vec<Badge>, sel: Option<usize>) {
        self.focus = Focus::None;
        self.tiroir_reinit_pour(super::tiroir::Cle::Badge);
        let b = &mut self.bdg;
        b.qui = Some(qui); b.nom = nom; b.sel = sel.filter(|i| *i < liste.len()); b.liste = liste; b.bientot = 0.0; b.sc = Scroll::default();
        b.anim.target = 1.0;
        b.feuille.target = if b.sel.is_some() { 1.0 } else { 0.0 };
    }
    pub(crate) fn badges_open(&self) -> bool { self.bdg.qui.is_some() }
    pub(crate) fn badges_back(&mut self) -> bool {
        if self.bdg.qui.is_none() || self.bdg.anim.target < 0.5 { return false; }
        if self.bdg.sel.is_some() && self.bdg.feuille.target > 0.5 { self.bdg.feuille.target = 0.0; } else { self.bdg.anim.target = 0.0; }
        true
    }
    pub(crate) fn badges_step(&mut self, dt: f32) -> bool {
        let b = &mut self.bdg;
        let mut a = b.anim.step(dt);
        a |= b.feuille.step(dt);
        a |= b.sc.step(dt);
        if b.bientot > 0.0 { b.bientot = (b.bientot - dt).max(0.0); a = true; }
        if b.feuille.value == 0.0 && b.feuille.target == 0.0 { b.sel = None; }
        if b.anim.value == 0.0 && b.anim.target == 0.0 { b.qui = None; b.sel = None; }
        a
    }
    pub(crate) fn badges_settle(&mut self) {
        let b = &mut self.bdg;
        for s in [&mut b.anim, &mut b.feuille] { s.value = s.target; s.vel = 0.0; }
        if b.feuille.target == 0.0 { b.sel = None; }
        if b.anim.target == 0.0 { b.qui = None; b.sel = None; }
    }
    pub(crate) fn badges_act(&mut self, a: BA) {
        match a {
            BA::Fermer => { self.bdg.anim.target = 0.0; self.bdg.feuille.target = 0.0; }
            BA::Feuille(i) => {
                if i < self.bdg.liste.len() {
                    self.tiroir_reinit_pour(super::tiroir::Cle::Badge);
                    self.bdg.sel = Some(i); self.bdg.sc = Scroll::default(); self.bdg.feuille.target = 1.0;
                }
            }
            BA::FermerFeuille => self.bdg.feuille.target = 0.0,
            BA::Bientot => self.bdg.bientot = 2.0,
            BA::Neutral => {}
            BA::Moi => {
                let Some(me) = self.store.me.clone() else { return };
                match self.mon_profil() {
                    Some(p) => {
                        let liste: Vec<Badge> = p.badges.iter().filter(|b| !b.icon.is_empty()).cloned().collect();
                        self.badges_ouvrir(me.id, me.display_name().to_string(), liste, None);
                    }
                    None => self.bdg.bientot = 2.0,
                }
            }
        }
    }

    /// Entrées tactiles : l'écran consomme tout ; un toucher sans mouvement active la zone sous le doigt.
    pub(crate) fn badges_input(&mut self, i: Input) -> bool {
        if !self.badges_open() { return false; }
        match i {
            Input::Down { x, y } => { self.bdg_touch = Some(friends::Touch::new(x, y)); }
            Input::Move { x, y } => {
                let Some(t) = self.bdg_touch.as_mut() else { return true };
                if !t.moved && ((x - t.sx).abs() > 8.0 || (y - t.sy).abs() > 8.0) { t.moved = true; }
                t.x = x; t.y = y;
            }
            Input::Up { x, y } => {
                let Some(t) = self.bdg_touch.take() else { return true };
                if t.moved { return true; }
                if let Some(a) = self.hits.trouver(x, y).map(|(_, a)| a.clone()) { self.act(a); }
            }
            Input::Cancel => { self.bdg_touch = None; }
            _ => return false,
        }
        true
    }

    /// Captures : ouvre l'écran des badges du profil chargé (`sel` : feuille du k-ième badge).
    pub fn badges_test(&mut self, sel: Option<usize>) -> bool {
        let Some(d) = self.profile.data.clone() else { return false };
        let liste: Vec<Badge> = d.badges.iter().filter(|b| !b.icon.is_empty()).cloned().collect();
        self.badges_ouvrir(d.user.id, d.user.display_name().to_string(), liste, sel);
        true
    }
    pub fn profil_charge(&self) -> bool { self.profile.data.is_some() }

    fn url_badge(&self, b: &Badge) -> String { format!("{}/badge-icons/{}.png", self.cfg.cdn, b.icon) }

    pub(crate) fn draw_badges(&mut self, c: &Canvas) {
        let Some(qui) = self.bdg.qui else { return };
        let p = self.bdg.anim.value.clamp(0.0, 1.0);
        let (w, h) = (self.w, self.h);
        c.save();
        c.translate(((1.0 - p) * w, 0.0));
        let full = Rect::from_xywh(0.0, 0.0, w, h);
        self.hits.clear();
        ui::fill(c, full, self.theme.c("background-base-low"));
        self.hits.push((full, Action::Badges(BA::Neutral)));
        let top = self.inset_top;
        // en-tête : croix, titre centré, trait
        let titre = format!("Badges : {}", self.bdg.nom);
        self.icons.draw(c, "XSmallIcon", 16.0, top + 22.0, 24.0, self.theme.c("icon-default"));
        self.hits.push((Rect::from_xywh(0.0, top, 64.0, 64.0), Action::Badges(BA::Fermer)));
        let tst = self.st(18.0, 500, "text-strong");
        let tw = ui::measure(&self.text, &titre, tst).0.min(w - 140.0);
        ui::label_vc(c, &self.text, &titre, (w - tw) / 2.0, top + 6.0, 56.0, tst, tw + 2.0);
        ui::fill(c, Rect::from_xywh(0.0, top + 65.0, w, 1.0), self.theme.c("background-mod-subtle"));
        // titre de section et grille
        let y0 = top + 65.0 + 5.0;
        ui::label_vc(c, &self.text, &titre, 16.0, y0, 44.0, tst, w - 32.0);
        let (t, gap) = (61.0, 12.0);
        let cols = (((w - 32.0 + gap) / (t + gap)).floor() as usize).max(1);
        let liste = self.bdg.liste.clone();
        for (i, b) in liste.iter().enumerate() {
            let (cx, cy) = ((i % cols) as f32, (i / cols) as f32);
            let r = Rect::from_xywh(16.0 + cx * (t + gap), y0 + 44.0 + 4.0 + cy * (t + gap), t, t);
            ui::rrect(c, r, 8.0, self.theme.c("background-surface-higher"));
            if let Some(img) = self.image(&self.url_badge(b)) { ui::image_rrect(c, &img, Rect::from_xywh(r.center_x() - 17.0, r.center_y() - 17.0, 34.0, 34.0), 0.0); }
            self.hits.push((r, Action::Badges(BA::Feuille(i))));
        }
        // bouton bas (caché sur son propre compte)
        let moi = self.store.me.as_ref().map(|m| m.id) == Some(qui);
        let bas = h - self.inset_bottom - 20.0;
        if !moi {
            let r = Rect::from_xywh(16.0, bas - 44.0, w - 32.0, 44.0);
            ui::rrect(c, r, 10.0, self.theme.c("background-surface-higher"));
            ui::label_centered(c, &self.text, "Afficher tes badges", r, self.st(15.5, 600, "text-strong"), Some(1));
            self.hits.push((r, Action::Badges(BA::Moi)));
        }
        if self.bdg.bientot > 0.0 && self.bdg.feuille.value < 0.05 { self.pastille_bientot(c, bas - 44.0 - 44.0); }
        c.restore();
        self.draw_badge_feuille(c);
    }

    fn pastille_bientot(&self, c: &Canvas, y: f32) {
        let st = self.st(13.0, 600, "text-default");
        let bw = ui::measure(&self.text, "Bientôt", st).0 + 24.0;
        let pr = Rect::from_xywh((self.w - bw) / 2.0, y, bw, 28.0);
        ui::rrect(c, pr, 14.0, self.theme.c("background-mod-strong"));
        ui::label_centered(c, &self.text, "Bientôt", pr, st, Some(1));
    }

    /// Corps de la feuille : mesure seule (`c` = None) ou dessin ; renvoie la hauteur du contenu (dp) depuis le haut de la feuille.
    fn badge_corps(&mut self, c: Option<&Canvas>, top: f32, off: f32) -> f32 {
        let Some(i) = self.bdg.sel else { return 0.0 };
        let Some(b) = self.bdg.liste.get(i).cloned() else { return 0.0 };
        let (w, qui) = (self.w, self.bdg.qui.unwrap_or(Id(0)));
        let palier = palier_de(&b.id);
        let nom = nom_badge(&b);
        let mut y = top + 22.0 - off;
        let para = |this: &Self, s: &str, st: Style, width: f32, al: skia_safe::textlayout::TextAlign| text::simple(&this.text, s, st, width, None, al);
        // icône
        let ir = Rect::from_xywh(w / 2.0 - 48.0, y, 96.0, 96.0);
        if let Some(c) = c { if let Some(img) = self.image(&self.url_badge(&b)) { ui::image_rrect(c, &img, ir, 0.0); } }
        y += 96.0 + 12.0;
        // nom en capitales (ABC Ginto Nord)
        let mut nst = self.st(22.0, 800, "text-strong"); nst.family = crate::text::FAMILY;
        let pn = para(self, &nom.to_uppercase(), nst, w - 48.0, TextAlign::Center);
        if let Some(c) = c { pn.paint(c, Point::new(24.0, y)); }
        y += pn.height() + 6.0;
        // sous-ligne : ancienneté depuis l'ID du compte (badge à paliers seulement)
        if let Some(n) = palier {
            let cr = creation_ms(qui.0);
            let s = format!("{} ·\nDéverrouillé le {}", texte_anciennete(anciennete(cr, time::now_ms())), date_palier(cr, n));
            let ps = para(self, &s, self.st(16.0, 400, "text-muted"), w - 64.0, TextAlign::Center);
            if let Some(c) = c { ps.paint(c, Point::new(32.0, y)); }
            y += ps.height();
        }
        y += 18.0;
        // carte : description, puis progression
        let cx = 16.0; let cw = w - 32.0; let pad = 16.0;
        let card_top = y;
        let mut yy = y + pad;
        let pd = para(self, &b.description, self.st(16.0, 400, "text-default"), cw - 2.0 * pad, TextAlign::Left);
        let desc_h = pd.height();
        let pd_pos = Point::new(cx + pad, yy);
        yy += desc_h;
        let mut cellules: Vec<(f32, f32, u32, skia_safe::textlayout::Paragraph, f32)> = vec![];
        let mut titre_prog: Option<(f32, String)> = None;
        if palier.is_some() {
            yy += 16.0;
            yy += 1.0 + 20.0;
            titre_prog = Some((yy, format!("Progression de {}", self.bdg.nom)));
            yy += 24.0 + 16.0;
            let colw = (cw - 2.0 * pad) / 3.0;
            let mut ligne_h = 0.0f32; let mut ligne_y = yy;
            for (k, (n_nom, ans)) in PALIERS.iter().enumerate() {
                let col = k % 3;
                if col == 0 && k > 0 { ligne_y += ligne_h + 16.0; ligne_h = 0.0; }
                let pn = para(self, n_nom, self.st(15.0, 700, "text-strong"), colw - 4.0, TextAlign::Center);
                let hh = 36.0 + 6.0 + pn.height() + 22.0;
                ligne_h = ligne_h.max(hh);
                cellules.push((cx + pad + col as f32 * colw, ligne_y, *ans, pn, colw));
            }
            yy = ligne_y + ligne_h + 4.0;
        }
        let card_h = yy + pad - card_top;
        if let Some(c) = c {
            ui::rrect(c, Rect::from_xywh(cx, card_top, cw, card_h), 16.0, self.theme.c("background-surface-highest"));
            pd.paint(c, pd_pos);
            if let Some((ty, t)) = &titre_prog {
                ui::fill(c, Rect::from_xywh(cx + pad, ty - 20.0 - 1.0, cw - 2.0 * pad, 1.0), self.theme.c("background-mod-strong"));
                ui::label_vc(c, &self.text, t, cx + pad, *ty, 24.0, self.st(16.0, 500, "text-default"), cw - 2.0 * pad);
            }
            let cur = palier.unwrap_or(0);
            for (x, y, ans, pn, colw) in cellules.iter() {
                let verrou = *ans > cur;
                let a = if verrou { 0.45 } else { 1.0 };
                let (icx, icy) = (x + colw / 2.0, y + 18.0);
                if *ans == cur {
                    if let Some(img) = self.image(&self.url_badge(&b)) { ui::image_rrect(c, &img, Rect::from_xywh(icx - 18.0, icy - 18.0, 36.0, 36.0), 0.0); }
                } else {
                    // pastille numérotée dessinée (aucune URL d'icône de palier connue)
                    let t = (*ans as f32 - 1.0) / 8.0;
                    let col = ui::mix(Color::from_rgb(120, 200, 200), Color::from_rgb(200, 90, 150), t);
                    ui::circle(c, icx, icy, 16.0, ui::alpha(col, a * 0.35));
                    let ns = Style::new(20.0, 800, ui::alpha(col, a));
                    ui::label_centered(c, &self.text, &ans.to_string(), Rect::from_xywh(icx - 16.0, icy - 16.0, 32.0, 32.0), ns, Some(1));
                }
                pn.paint(c, Point::new(*x + 2.0, y + 36.0 + 6.0));
                let ty = y + 36.0 + 6.0 + pn.height();
                let s = seuil(*ans);
                let sst = Style::new(15.0, 400, ui::alpha(self.theme.c("text-muted"), a));
                let sw = ui::measure(&self.text, &s, sst).0;
                let lw = if verrou { 18.0 } else { 0.0 };
                let sx = icx - (sw + lw) / 2.0;
                if verrou { self.icons.draw(c, "LockIcon", sx, ty + 2.0, 16.0, ui::alpha(self.theme.c("text-muted"), a)); }
                ui::label_vc(c, &self.text, &s, sx + lw, ty, 20.0, sst, sw + 2.0);
            }
        }
        y = card_top + card_h;
        // « En savoir plus » : Bientôt (aucun navigateur ouvert)
        if b.link.as_deref().map_or(false, |l| !l.is_empty()) {
            y += 8.0;
            let r = Rect::from_xywh(cx, y, cw, 48.0);
            if let Some(c) = c {
                ui::label_centered(c, &self.text, "En savoir plus", r, self.st(17.0, 600, "text-link"), Some(1));
                self.hits.push((r, Action::Badges(BA::Bientot)));
            }
            y += 48.0;
        }
        y + 16.0 + off - top
    }

    fn draw_badge_feuille(&mut self, c: &Canvas) {
        if self.bdg.sel.is_none() { return; }
        let p = self.bdg.feuille.value.clamp(0.0, 1.0);
        let (w, h) = (self.w, self.h);
        let contenu = self.badge_corps(None, 0.0, 0.0);
        let plein = (contenu + self.inset_bottom).min(h - self.inset_top - 59.0);
        let dim = super::tiroir::Dim::fixe(plein);
        self.bdg.sc.max = (contenu + self.inset_bottom - plein).max(0.0);
        let fond_c = self.theme.c("background-surface-high");
        let top = self.tiroir_cadre(c, super::tiroir::Cle::Badge, p, dim, self.bdg.sc.max, Action::Badges(BA::FermerFeuille), Action::Badges(BA::Neutral), fond_c, 24.0);
        c.save();
        c.clip_rect(Rect::from_xywh(0.0, top + 20.0, w, h), None, true);
        let off = self.bdg.sc.offset;
        self.badge_corps(Some(c), top, off);
        c.restore();
        if self.bdg.bientot > 0.0 { self.pastille_bientot(c, h - self.inset_bottom - 60.0); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ms(y: i64, m: i64, d: i64) -> i64 { time::days_from_civil(y, m, d) * 86_400_000 }
    #[test]
    fn paliers() {
        assert_eq!(palier_de("account_age_4"), Some(4));
        assert_eq!(palier_de("account_age_0"), None);
        assert_eq!(palier_de("account_age_10"), None);
        assert_eq!(palier_de("premium"), None);
        assert_eq!(nom_palier(4), Some("Bourgeon"));
        assert_eq!(nom_palier(9), Some("Stromatolite"));
        assert_eq!(nom_palier(0), None);
        assert_eq!(seuil(1), "1 an"); assert_eq!(seuil(5), "5 ans");
        assert_eq!(PALIERS.iter().map(|p| p.1).collect::<Vec<_>>(), (1..=9).collect::<Vec<_>>());
    }
    #[test]
    fn anciennete_depuis_id() {
        // id 0 = 1er janvier 2015
        assert_eq!(creation_ms(0), 1_420_070_400_000);
        let cr = ms(2021, 9, 7);
        assert_eq!(anciennete(cr, ms(2026, 4, 7)), (4, 7));
        assert_eq!(anciennete(cr, ms(2026, 4, 6)), (4, 6));
        assert_eq!(anciennete(cr, ms(2021, 9, 20)), (0, 0));
        assert_eq!(anciennete(cr, ms(2020, 1, 1)), (0, 0));
        assert_eq!(texte_anciennete((4, 7)), "4 ans, 7 mois");
        assert_eq!(texte_anciennete((1, 0)), "1 an");
        assert_eq!(texte_anciennete((0, 3)), "3 mois");
        assert_eq!(texte_anciennete((0, 0)), "Moins d'un mois");
        // identifiant réel de 2021-09-07 (flocon)
        let id = ((cr as u64 - 1_420_070_400_000) << 22) | 5;
        assert_eq!(creation_ms(id) / 86_400_000, cr / 86_400_000);
    }
    #[test]
    fn date_de_deverrouillage() {
        assert_eq!(date_palier(ms(2021, 9, 7), 4), "07/09/2025");
        assert_eq!(date_palier(ms(2020, 2, 29), 1), "28/02/2021");
        assert_eq!(date_palier(ms(2020, 2, 29), 4), "29/02/2024");
    }
    #[test]
    fn noms() {
        let b = |id: &str, d: &str| Badge { id: id.into(), description: d.into(), icon: "x".into(), link: None };
        assert_eq!(nom_badge(&b("account_age_4", "")), "Bourgeon");
        assert_eq!(nom_badge(&b("premium", "")), "Abonné Nitro");
        assert_eq!(nom_badge(&b("inconnu", "Une description")), "Une description");
    }
}
