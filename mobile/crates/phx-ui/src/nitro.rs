//! Page « Ton Nitro » (bouton « Nitro » de la barre de l'onglet Vous), comme l'appli officielle :
//! en-tête violet avec le titre, onglets « Nouveau » / « Avantages » flottants en bas,
//! carte de récompense (badge de profil évolutif selon l'ancienneté d'abonnement), cartes d'avantages,
//! puis, dans « Avantages », des sections à cartes défilant horizontalement (points de pagination).
//! Données : `premium_type` de mon compte et `premium_since` de mon profil complet (déjà chargé par l'onglet Vous).
//! AUCUNE requête réseau : tous les boutons d'achat / abonnement / cadeau affichent « Bientôt ».
//! Illustrations : dessin vectoriel approché (aucune image copiée). Paliers du badge (supposés d'après l'appli) :
//! Bronze 1 mois, Argent 3, Or 6, Platine 12, Diamant 24, Émeraude 36, Rubis 60, Opale 72.
use super::*;
use skia_safe::{gradient_shader::GradientShaderColors, textlayout::ParagraphBuilder, Paint, PaintStyle, PathBuilder, RRect, Shader, TileMode};

/// Échelle des coordonnées relevées sur les captures de référence (px d'écran 900 de large -> dp).
const K: f32 = 0.35;
const IMG_H: f32 = 172.0;
const CARTE_W: f32 = 295.0;
const ECART: f32 = 8.0;
const PAGER_H: f32 = 432.0;
const FOND_CARTE: Color = Color::from_argb(255, 10, 10, 13);
const GRIS: Color = Color::from_argb(255, 141, 141, 147);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Onglet { Nouveau, Avantages }

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum NA { Open, Close, Neutral, Onglet(Onglet), Bientot }

#[derive(Clone, Copy, PartialEq)]
enum Ill { Wumpus, Reactions, Profils, Sons, Badge, Acces, GamePass, Icones }

pub(crate) struct Nitro {
    ouvert: bool,
    anim: Spring,
    onglet: Onglet,
    sc: [Scroll; 2],
    /// Décalage horizontal (dp) de chacun des 4 carrousels de « Avantages » et cible d'aimantation.
    po: [f32; 4],
    cible: [Option<f32>; 4],
    zones: Vec<(Rect, usize)>,
    bientot: f32,
    touch: Option<NTouch>,
}
struct NTouch { t: super::friends::Touch, axe: u8, pager: Option<usize>, vx: f32 }
impl Default for Nitro {
    fn default() -> Self {
        Nitro { ouvert: false, anim: Spring::new(0.0), onglet: Onglet::Nouveau, sc: [Scroll::default(); 2], po: [0.0; 4], cible: [None; 4], zones: vec![], bientot: 0.0, touch: None }
    }
}

/// Palier du badge (0 = Bronze … 7 = Opale) selon les mois d'abonnement.
pub(crate) fn palier(mois: i64) -> usize {
    [1, 3, 6, 12, 24, 36, 60, 72].iter().rposition(|&m| mois >= m).unwrap_or(0)
}
const PALIERS: [(&str, i64); 8] = [("Bronze", 1), ("Argent", 3), ("Or", 6), ("Platine", 12), ("Diamant", 24), ("Émeraude", 36), ("Rubis", 60), ("Opale", 72)];
/// (anneau haut, anneau bas, disque, logo) par palier.
const COULEURS: [[u32; 4]; 8] = [
    [0xe0905a, 0xb8643a, 0x3a1c10, 0xd9824c], [0xe3e6ec, 0xaeb4c2, 0x2b2f3a, 0xcfd4de], [0xfbbf2a, 0xf2960c, 0x4b2406, 0xf6a21d],
    [0x9de6f0, 0x59b4d6, 0x10303f, 0x7fd1e8], [0xa9c7ff, 0x6a8cf0, 0x14204a, 0x8fb0ff], [0x6ff0a8, 0x22b36a, 0x0b3a22, 0x4ddc8a],
    [0xff8aa0, 0xd6254d, 0x4a0b1c, 0xff5c7c], [0xf6c5ff, 0x9ee0ff, 0x2a1a45, 0xe9b7ff],
];

/// Mois entiers écoulés entre deux instants (ms Unix).
pub(crate) fn mois_ecoules(depuis: i64, maintenant: i64) -> i64 {
    let (y1, m1, d1) = time::civil(depuis.div_euclid(86_400_000));
    let (y2, m2, d2) = time::civil(maintenant.div_euclid(86_400_000));
    ((y2 - y1) * 12 + (m2 - m1) - if d2 < d1 { 1 } else { 0 }).max(0)
}

fn col(v: u32) -> Color { ui::rgb(v) }

fn degrade_v(c: &Canvas, r: Rect, stops: &[(f32, Color)]) {
    let cols: Vec<Color> = stops.iter().map(|s| s.1).collect();
    let pos: Vec<f32> = stops.iter().map(|s| s.0).collect();
    let sh = Shader::linear_gradient(((0.0, r.top), (0.0, r.bottom)), GradientShaderColors::Colors(&cols), Some(&pos[..]), TileMode::Clamp, None, None);
    let mut p = Paint::default(); p.set_shader(sh); c.draw_rect(r, &p);
}
fn etoile(c: &Canvas, cx: f32, cy: f32, r: f32, color: Color) {
    let mut p = PathBuilder::new();
    p.move_to((cx, cy - r)); p.quad_to((cx, cy), (cx + r * 0.62, cy)); p.quad_to((cx, cy), (cx, cy + r)); p.quad_to((cx, cy), (cx - r * 0.62, cy)); p.quad_to((cx, cy), (cx, cy - r)); p.close();
    let mut pt = Paint::default(); pt.set_color(color); pt.set_anti_alias(true); c.draw_path(&p.detach(), &pt);
}
fn ovale(c: &Canvas, r: Rect, color: Color) { let mut p = Paint::default(); p.set_color(color); p.set_anti_alias(true); c.draw_oval(r, &p); }
fn arc(c: &Canvas, cx: f32, cy: f32, r: f32, a0: f32, sweep: f32, w: f32, color: Color) {
    let mut p = Paint::default(); p.set_color(color); p.set_anti_alias(true); p.set_style(PaintStyle::Stroke); p.set_stroke_width(w);
    c.draw_arc(Rect::from_xywh(cx - r, cy - r, r * 2.0, r * 2.0), a0, sweep, false, &p);
}
fn losange(c: &Canvas, cx: f32, cy: f32, r: f32, color: Color) {
    let mut p = PathBuilder::new(); p.move_to((cx, cy - r)); p.line_to((cx + r * 0.8, cy)); p.line_to((cx, cy + r)); p.line_to((cx - r * 0.8, cy)); p.close();
    let mut pt = Paint::default(); pt.set_color(color); pt.set_anti_alias(true); c.draw_path(&p.detach(), &pt);
}

impl App {
    pub(crate) fn nitro_open(&self) -> bool { self.nitro.ouvert }
    pub(crate) fn nitro_step(&mut self, dt: f32) -> bool {
        let mut a = self.nitro.anim.step(dt);
        for s in self.nitro.sc.iter_mut() { a |= s.step(dt); }
        for i in 0..4 {
            if let Some(t) = self.nitro.cible[i] {
                let d = t - self.nitro.po[i];
                if d.abs() < 0.3 { self.nitro.po[i] = t; self.nitro.cible[i] = None; } else { self.nitro.po[i] += d * (1.0 - (-dt * 14.0f32).exp()); }
                a = true;
            }
        }
        if self.nitro.bientot > 0.0 { self.nitro.bientot = (self.nitro.bientot - dt).max(0.0); a = true; }
        if self.nitro.anim.value == 0.0 && self.nitro.anim.target == 0.0 { self.nitro.ouvert = false; }
        a
    }
    pub(crate) fn nitro_settle(&mut self) {
        self.nitro.anim.value = self.nitro.anim.target; self.nitro.anim.vel = 0.0;
        if self.nitro.anim.target == 0.0 { self.nitro.ouvert = false; }
        for i in 0..4 { if let Some(t) = self.nitro.cible[i].take() { self.nitro.po[i] = t; } }
    }
    pub(crate) fn nitro_back(&mut self) -> bool {
        if self.nitro.ouvert && self.nitro.anim.target > 0.0 { self.nitro.anim.target = 0.0; true } else { false }
    }
    pub(crate) fn nitro_act(&mut self, a: NA) {
        match a {
            NA::Open => { self.nitro = Nitro { ouvert: true, ..Default::default() }; self.nitro.anim.target = 1.0; }
            NA::Close => { self.nitro.anim.target = 0.0; }
            NA::Neutral => {}
            NA::Onglet(o) => { self.nitro.onglet = o; }
            NA::Bientot => { self.nitro.bientot = 2.0; }
        }
    }
    /// Étape de capture « nitro[:abonne|:libre][:avantages][:scroll=N] » : ouvre la page (données factices de capture).
    pub fn nitro_test(&mut self, s: &str) {
        let abonne = !s.contains("libre");
        if let Some(m) = self.store.me.as_mut() { m.premium_type = if abonne { Some(2) } else { Some(0) }; }
        self.nitro_act(NA::Open);
        self.nitro_settle();
        if s.contains("avantages") { self.nitro.onglet = Onglet::Avantages; }
        if let Some(n) = s.split("scroll=").nth(1).and_then(|v| v.split(':').next()).and_then(|v| v.parse::<f32>().ok()) { self.nitro.sc[self.nitro.onglet as usize].offset = n; }
        if let Some(n) = s.split("pager=").nth(1).and_then(|v| v.split(':').next()).and_then(|v| v.parse::<usize>().ok()) { self.nitro.po[n / 100 % 4] = (n % 100) as f32 * (CARTE_W + ECART); }
    }

    pub(crate) fn nitro_input(&mut self, i: Input) -> bool {
        if !(self.nitro.ouvert && self.nitro.anim.target > 0.5) { return false; }
        let ong = self.nitro.onglet as usize;
        match i {
            Input::Down { x, y } => {
                self.nitro.sc[ong].dragging = true; self.nitro.sc[ong].vel = 0.0;
                let pager = self.nitro.zones.iter().find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|z| z.1);
                self.nitro.touch = Some(NTouch { t: super::friends::Touch::new(x, y), axe: 0, pager, vx: 0.0 });
            }
            Input::Move { x, y } => {
                let Some(nt) = self.nitro.touch.as_mut() else { return true };
                let (dx, dy) = (x - nt.t.x, y - nt.t.y);
                if !nt.t.moved && ((x - nt.t.sx).abs() > 8.0 || (y - nt.t.sy).abs() > 8.0) {
                    nt.t.moved = true;
                    nt.axe = if nt.pager.is_some() && (x - nt.t.sx).abs() > (y - nt.t.sy).abs() { 2 } else { 1 };
                }
                nt.t.x = x; nt.t.y = y;
                nt.t.samples.push((y, std::time::Instant::now())); if nt.t.samples.len() > 6 { nt.t.samples.remove(0); }
                nt.vx = nt.vx * 0.6 + dx * 0.4;
                if nt.t.moved {
                    if nt.axe == 2 { if let Some(p) = nt.pager { self.nitro.cible[p] = None; self.nitro.po[p] = (self.nitro.po[p] - dx).max(-20.0); } }
                    else { self.nitro.sc[ong].drag(-dy); }
                }
            }
            Input::Up { x, y } => {
                let Some(nt) = self.nitro.touch.take() else { return true };
                self.nitro.sc[ong].dragging = false;
                if nt.t.moved {
                    if nt.axe == 2 { if let Some(p) = nt.pager { self.nitro_aimanter(p, nt.vx); } }
                    else { self.nitro.sc[ong].vel = -nt.t.vel().clamp(-8000.0, 8000.0); }
                    return true;
                }
                if let Some(a) = self.hits.iter().rev().find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|(_, a)| a.clone()) { self.act(a); }
            }
            Input::Cancel => { self.nitro.touch = None; for s in self.nitro.sc.iter_mut() { s.dragging = false; } }
            Input::Wheel { dy } => { let s = &mut self.nitro.sc[ong]; s.offset = (s.offset - dy).clamp(0.0, s.max); }
            _ => return false,
        }
        true
    }

    /// Aimante un carrousel sur la carte la plus proche (en tenant compte de la vitesse du geste).
    fn nitro_aimanter(&mut self, p: usize, vx: f32) {
        let n = NB_CARTES[p] as f32;
        let pas = CARTE_W + ECART;
        let max = (16.0 + n * CARTE_W + (n - 1.0) * ECART - self.w).max(0.0);
        let k = ((self.nitro.po[p] - vx * 6.0) / pas).round().clamp(0.0, n - 1.0);
        self.nitro.cible[p] = Some((k * pas).min(max));
    }

    // ------------------------------------------------------------------ rendu

    pub(crate) fn draw_nitro(&mut self, c: &Canvas) {
        if !self.nitro.ouvert { return; }
        let (w, h, top) = (self.w, self.h, self.inset_top);
        let p = self.nitro.anim.value.clamp(0.0, 1.0);
        self.hits.clear();
        self.nitro.zones.clear();
        c.save();
        c.translate((w * (1.0 - p), 0.0));
        let fond = Color::BLACK;
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), fond);
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Nitro(NA::Neutral)));
        let vb = h - self.inset_bottom - 43.0;
        let ong = self.nitro.onglet;
        let off = self.nitro.sc[ong as usize].offset;
        c.save();
        c.clip_rect(Rect::from_xywh(0.0, 0.0, w, vb), None, true);
        // dégradé d'en-tête qui défile : violet puis fondu vers le noir
        degrade_v(c, Rect::from_xywh(0.0, -off, w, 160.0), &[(0.0, col(0x8553f0)), (0.5, col(0x7d4be6)), (1.0, Color::from_argb(0, 0, 0, 0))]);
        let fin = match ong { Onglet::Nouveau => self.nitro_nouveau(c, w, 100.0 - off), Onglet::Avantages => self.nitro_avantages(c, w, 100.0 - off) };
        let contenu = fin + off + 60.0;
        self.nitro.sc[ong as usize].max = (contenu - vb).max(0.0);
        c.restore();
        // en-tête fixe
        let hh = top + 48.0;
        self.nitro_entete(c, w, hh);
        self.hits.push((Rect::from_xywh(0.0, top, 60.0, 48.0), Action::Nitro(NA::Close)));
        // onglets flottants
        let r = Rect::from_xywh(16.0, vb - 16.0 - 34.5, w - 32.0, 34.5);
        ui::rrect(c, r, 17.25, col(0x18181b));
        ui::stroke_rrect(c, r.with_inset((0.4, 0.4)), 17.0, 0.8, Color::from_argb(22, 255, 255, 255));
        let mw = (r.width() - 8.0) / 2.0;
        for (i, (o, nom)) in [(Onglet::Nouveau, "Nouveau"), (Onglet::Avantages, "Avantages")].into_iter().enumerate() {
            let seg = Rect::from_xywh(r.left + 4.0 + mw * i as f32, r.top + 3.5, mw, 27.5);
            if o == ong { ui::rrect(c, seg, 13.75, col(0x2e2e33)); }
            ui::label_centered(c, &self.text, nom, seg, self.st(14.3, 500, "text-strong").with_color(if o == ong { Color::from_rgb(235, 235, 238) } else { GRIS }), Some(1));
            self.hits.push((seg, Action::Nitro(NA::Onglet(o))));
        }
        if self.nitro.bientot > 0.0 {
            let (tw, _) = ui::measure(&self.text, "Bientôt", self.st(15.0, 600, "text-strong"));
            let r = Rect::from_xywh((w - tw - 40.0) / 2.0, vb - 16.0 - 34.5 - 56.0, tw + 40.0, 40.0);
            ui::rrect(c, r, 20.0, self.theme.c("background-surface-highest"));
            ui::label_centered(c, &self.text, "Bientôt", r, self.st(15.0, 600, "text-strong"), Some(1));
        }
        c.restore();
    }

    fn nitro_entete(&mut self, c: &Canvas, w: f32, hh: f32) {
        let top = self.inset_top;
        c.save();
        c.clip_rect(Rect::from_xywh(0.0, 0.0, w, hh), None, true);
        let cols = [col(0x6a3de8), col(0x8553f0)];
        let sh = Shader::linear_gradient(((0.0, 0.0), (0.0, hh)), GradientShaderColors::Colors(&cols), None, TileMode::Clamp, None, None);
        let mut pt = Paint::default(); pt.set_shader(sh); c.draw_rect(Rect::from_xywh(0.0, 0.0, w, hh), &pt);
        // nuages lavande aux coins
        let nuage = Color::from_argb(150, 190, 160, 250);
        for (x, y, r) in [(w - 8.0, 6.0, 40.0), (w - 50.0, -6.0, 34.0), (-6.0, 4.0, 30.0), (24.0, -10.0, 26.0)] { ui::circle(c, x, y, r, nuage); }
        ui::circle(c, w - 22.0, hh - 6.0, 8.0, Color::from_argb(120, 190, 160, 250));
        losange(c, w * 0.5, 28.0, 7.0, col(0x6ab0f5));
        for (x, y) in [(w * 0.9, 38.0), (w * 0.23, 18.0), (w * 0.62, 40.0)] { ui::circle(c, x, y, 0.9, Color::from_argb(160, 255, 255, 255)); }
        c.restore();
        self.icons.draw(c, "ArrowLargeLeftIcon", 15.0, top + 12.0, 24.0, Color::WHITE);
        let mut st = Style::new(20.5, 800, Color::WHITE); st.family = crate::text::FAMILY;
        ui::label_centered(c, &self.text, "TON NITRO", Rect::from_xywh(40.0, top + 2.0, w - 72.0, 44.0), st, Some(1));
    }

    /// Texte multi-ligne ; renvoie la hauteur.
    fn nitro_texte(&self, c: &Canvas, x: f32, y: f32, w: f32, s: &str, st: Style) -> f32 {
        let p = text::simple(&self.text, s, st, w, None, TextAlign::Left);
        p.paint(c, (x, y));
        p.height()
    }
    fn nitro_texte_h(&self, w: f32, s: &str, st: Style) -> f32 { text::simple(&self.text, s, st, w, None, TextAlign::Left).height() }

    fn nitro_bouton(&mut self, c: &Canvas, r: Rect, label: &str) {
        ui::rrect(c, r, 8.0, col(0x131316));
        ui::stroke_rrect(c, r.with_inset((0.4, 0.4)), 8.0, 0.8, Color::from_argb(60, 255, 255, 255));
        ui::label_centered(c, &self.text, label, r, self.st(15.0, 500, "text-strong").with_color(Color::from_rgb(235, 235, 238)), Some(1));
        self.hits.push((r, Action::Nitro(NA::Bientot)));
    }

    /// Carte d'avantage : illustration, titre, texte, bouton éventuel ; `fixe` : hauteur imposée (carrousels). Renvoie la hauteur.
    fn nitro_carte(&mut self, c: &Canvas, x: f32, y: f32, w: f32, ill: Ill, titre: &str, corps: &str, bouton: Option<&str>, fixe: Option<f32>) -> f32 {
        let tst = self.st(19.0, 500, "text-strong").with_color(Color::from_rgb(232, 232, 235)).lh(25.0 / 1.15);
        let bst = self.st(14.3, 400, "text-muted").with_color(Color::from_rgb(190, 191, 196)).lh(17.0);
        let tw = w - 32.0;
        let th = self.nitro_texte_h(tw, titre, tst);
        let bh = self.nitro_texte_h(tw, corps, bst);
        let natural = IMG_H + 16.0 + th + 8.0 + bh + if bouton.is_some() { 24.0 + 31.0 + 16.0 } else { 24.0 };
        let hc = fixe.unwrap_or(natural);
        let r = Rect::from_xywh(x, y, w, hc);
        ui::rrect(c, r, 12.0, FOND_CARTE);
        let img = Rect::from_xywh(x, y, w, IMG_H);
        c.save();
        c.clip_rrect(RRect::new_rect_radii(img, &[(12.0, 12.0).into(), (12.0, 12.0).into(), (0.0, 0.0).into(), (0.0, 0.0).into()]), None, true);
        self.nitro_illustration(c, img, ill);
        c.restore();
        let mut ty = y + IMG_H + 16.0;
        self.nitro_texte(c, x + 16.0, ty, tw, titre, tst);
        ty += th + 8.0;
        self.nitro_texte(c, x + 16.0, ty, tw, corps, bst);
        if let Some(b) = bouton {
            let by = if fixe.is_some() { y + hc - 14.0 - 31.0 } else { ty + bh + 24.0 };
            self.nitro_bouton(c, Rect::from_xywh(x + 16.0, by, tw, 31.0), b);
        }
        hc
    }

    fn nitro_nouveau(&mut self, c: &Canvas, w: f32, mut y: f32) -> f32 {
        let me_nitro = self.store.me.as_ref().and_then(|m| m.premium_type).unwrap_or(0) > 0;
        if me_nitro {
            y += self.nitro_recompense(c, w, y) + 16.0;
        } else {
            y += self.nitro_carte(c, 0.0, y, w, Ill::Badge, "Passe à Nitro", "Profite d'un badge de profil évolutif, de réactions animées, d'émojis partout et de bien plus encore.", Some("S'abonner à Nitro"), None) + 16.0;
        }
        // Game Pass (texte entre les deux captures : supposé)
        y += self.nitro_game_pass(c, w, y) + 16.0;
        y += self.nitro_carte(c, 0.0, y, w, Ill::Wumpus, "Tarification spéciale pour les membres", "Profite de belles réductions sur n'importe quel article de la Boutique (ou tous !). Uniquement avec Nitro.", Some("Je veux y aller maintenant"), None) + 16.0;
        y += self.nitro_carte(c, 0.0, y, w, Ill::Acces, "Accès anticipé", "Obtiens un accès exclusif à certaines nouvelles fonctionnalités avant qu'elles ne soient disponibles pour tout le monde.", None, None) + 16.0;
        y += self.nitro_carte(c, 0.0, y, w, Ill::Reactions, "Super réactions", "Mets de l'ambiance dans la discussion grâce à des réactions animées pleines d'action !", None, None) + 16.0;
        y
    }

    fn nitro_game_pass(&mut self, c: &Canvas, w: f32, y: f32) -> f32 {
        let tst = self.st(19.0, 500, "text-strong").with_color(Color::from_rgb(232, 232, 235)).lh(25.0 / 1.15);
        let bst = self.st(14.3, 400, "text-muted").with_color(Color::from_rgb(190, 191, 196)).lh(17.0);
        let titre = "Un mois de Game Pass PC offert";
        let corps = "Profite d'une sélection de jeux PC, de l'équipement et des avantages d'Orbs. Uniquement sur l'appli de bureau. Voir conditions.";
        let tw = w - 32.0;
        let th = self.nitro_texte_h(tw, titre, tst);
        let bh = self.nitro_texte_h(tw, corps, bst);
        let hc = IMG_H + 16.0 + th + 8.0 + bh + 24.0;
        ui::rrect(c, Rect::from_xywh(0.0, y, w, hc), 12.0, FOND_CARTE);
        let img = Rect::from_xywh(0.0, y, w, IMG_H);
        c.save();
        c.clip_rrect(RRect::new_rect_radii(img, &[(12.0, 12.0).into(), (12.0, 12.0).into(), (0.0, 0.0).into(), (0.0, 0.0).into()]), None, true);
        self.nitro_illustration(c, img, Ill::GamePass);
        c.restore();
        let ty = y + IMG_H + 16.0;
        self.nitro_texte(c, 16.0, ty, tw, titre, tst);
        // corps en deux couleurs : le lien « Voir conditions. » est bleu
        let (avant, lien) = corps.split_at(corps.len() - "Voir conditions.".len());
        let mut ps = text::para_style(TextAlign::Left, None);
        ps.set_text_style(&bst.to_skia());
        let mut b = ParagraphBuilder::new(&ps, &self.text.fc);
        b.push_style(&bst.to_skia()); b.add_text(avant); b.pop();
        let mut ls = bst; ls.color = self.theme.c("text-link");
        b.push_style(&ls.to_skia()); b.add_text(lien);
        let mut para = b.build(); para.layout(tw);
        para.paint(c, (16.0, ty + th + 8.0));
        self.hits.push((Rect::from_xywh(16.0, ty + th + 8.0, tw, para.height()), Action::Nitro(NA::Bientot)));
        hc
    }

    /// Carte « RÉCOMPENSE » : badge de profil évolutif.
    fn nitro_recompense(&mut self, c: &Canvas, w: f32, y: f32) -> f32 {
        let hc = 380.0;
        ui::rrect(c, Rect::from_xywh(0.0, y, w, hc), 12.0, FOND_CARTE);
        let since = self.mon_profil().and_then(|p| p.premium_since).and_then(|s| time::parse_iso(&s));
        let (pal, sous) = match since {
            Some(t) => {
                let m = mois_ecoules(t, self.clock.now);
                let (d, mo, a) = { let (a, mo, d) = time::civil(t.div_euclid(86_400_000)); (d, mo, a) };
                (palier(m), Some(format!("Abonné depuis {d:02}/{mo:02}/{a}")))
            }
            None => (0, None),
        };
        self.nitro_badge(c, w / 2.0, y + 117.0, 86.0, pal);
        // pastille « RÉCOMPENSE »
        let tag = Rect::from_xywh(10.0, y - 7.0, 104.0, 18.0);
        let cols = [col(0x9b4fe8), col(0xd9548f)];
        let sh = Shader::linear_gradient(((tag.left, 0.0), (tag.right, 0.0)), GradientShaderColors::Colors(&cols), None, TileMode::Clamp, None, None);
        let mut pt = Paint::default(); pt.set_shader(sh); pt.set_anti_alias(true); c.draw_rrect(RRect::new_rect_xy(tag, 9.0, 9.0), &pt);
        ui::label_centered(c, &self.text, "RÉCOMPENSE", tag, Style::new(11.5, 700, Color::WHITE), Some(1));
        let tst = self.st(19.0, 500, "text-strong").with_color(Color::from_rgb(232, 232, 235));
        ui::label_bl(c, &self.text, "Badge de profil évolutif", 16.0, y + 252.0, tst, w - 32.0);
        let (nom, mois) = PALIERS[pal];
        let ns = self.st(17.5, 500, "text-strong").with_color(Color::from_rgb(232, 232, 235));
        let mut x = 16.0;
        let ny = y + 283.0;
        if since.is_some() {
            x += ui::label_bl(c, &self.text, nom, x, ny, ns, w - 32.0) + 5.0;
            let mut gs = ns; gs.color = GRIS;
            ui::label_bl(c, &self.text, &format!("{mois} mois"), x, ny, gs, w - 32.0);
        }
        if let Some(s) = sous { ui::label_bl(c, &self.text, &s, 16.0, y + 304.0, self.st(16.5, 400, "text-muted").with_color(GRIS), w - 32.0); }
        self.nitro_bouton(c, Rect::from_xywh(16.0, y + 333.0, w - 32.0, 31.0), "Voir tous les badges");
        hc
    }

    /// Badge de profil (4 arcs, losanges, disque sombre et logo Nitro).
    fn nitro_badge(&self, c: &Canvas, cx: f32, cy: f32, r: f32, pal: usize) {
        let k = COULEURS[pal];
        let (haut, bas, disque, logo) = (col(k[0]), col(k[1]), col(k[2]), col(k[3]));
        let ew = r * 0.27;
        let rr = r - ew / 2.0;
        for (a0, hautc) in [(184.0, true), (285.0, true), (4.0, false), (105.0, false)] {
            let coul = if hautc { haut } else { bas };
            arc(c, cx, cy, rr, a0, 71.0, ew, coul);
            arc(c, cx, cy, r - ew * 0.14, a0 + 0.5, 70.0, ew * 0.28, ui::mix(coul, Color::WHITE, 0.3));
            arc(c, cx, cy, r - ew * 0.85, a0 + 1.0, 69.0, ew * 0.3, ui::mix(coul, Color::BLACK, 0.18));
        }
        losange(c, cx, cy - r * 0.93, r * 0.14, ui::mix(haut, Color::WHITE, 0.45));
        losange(c, cx, cy + r * 0.93, r * 0.14, ui::mix(bas, Color::WHITE, 0.3));
        ui::circle(c, cx, cy, r * 0.70, ui::mix(bas, Color::BLACK, 0.45));
        ui::circle(c, cx, cy, r * 0.62, disque);
        self.icons.draw(c, "NitroWheelIcon", cx - r * 0.5, cy - r * 0.5, r, logo);
    }

    fn nitro_avantages(&mut self, c: &Canvas, w: f32, mut y: f32) -> f32 {
        let hst = self.st(22.0, 500, "text-strong").with_color(Color::from_rgb(232, 232, 235)).lh(31.0 / 1.15);
        let sections: [(&str, Vec<(Ill, &str, &str, bool)>); 4] = [
            ("Favoris Nitro", vec![
                (Ill::Profils, "Personnalise ton profil", "Utilise un avatar, un thème de profil, une bannière et une bio différents sur chacun de tes serveurs.", true),
                (Ill::Reactions, "Super réactions", "Mets de l'ambiance dans la discussion grâce à des réactions animées pleines d'action !", true),
                (Ill::Wumpus, "Tarification spéciale pour les membres", "Profite de belles réductions sur n'importe quel article de la Boutique (ou tous !). Uniquement avec Nitro.", true)]),
            ("Personnalise ton Discord", vec![
                (Ill::Icones, "Icônes d'appli personnalisées", "Choisis une icône dans l'application en version bureau et mobile qui correspond à ton style.", true),
                (Ill::Wumpus, "Émojis partout", "Utilise tes émojis personnalisés préférés sur n'importe quel serveur.", true),
                (Ill::Acces, "Streaming en haute qualité", "Partage ton écran en meilleure résolution avec tes amis.", true),
                (Ill::Badge, "Importations plus volumineuses", "Envoie des fichiers jusqu'à 500 Mo.", true)]),
            ("Profite d'un Discord amélioré", vec![
                (Ill::Wumpus, "Tarification spéciale pour les membres", "Profite de belles réductions sur n'importe quel article de la Boutique (ou tous !). Uniquement avec Nitro.", true),
                (Ill::Acces, "Accès anticipé", "Obtiens un accès exclusif à certaines nouvelles fonctionnalités avant qu'elles ne soient disponibles pour tout le monde.", true),
                (Ill::Reactions, "Super réactions", "Mets de l'ambiance dans la discussion grâce à des réactions animées pleines d'action !", true),
                (Ill::Wumpus, "Boosts de serveur", "Soutiens tes serveurs préférés avec des Boosts inclus dans ton abonnement.", true),
                (Ill::Icones, "Autocollants partout", "Utilise les autocollants de n'importe quel serveur.", true)]),
            ("Présente-toi avec ton propre style", vec![
                (Ill::Sons, "Sons d'entrée", "Choisis un son Soundboard à jouer chaque fois que tu rejoins un salon vocal.", false),
                (Ill::Badge, "Badge d'abonné", "Obtiens ce super badge en remerciement de ton abonnement Nitro.", false)]),
        ];
        for (idx, (titre, cartes)) in sections.iter().enumerate() {
            let th = self.nitro_texte_h(w - 48.0, titre, hst);
            self.nitro_texte(c, 24.0, y, w - 48.0, titre, hst);
            y += th + 17.5;
            let n = cartes.len();
            let pas = CARTE_W + ECART;
            let max = (16.0 + n as f32 * CARTE_W + (n as f32 - 1.0) * ECART - w).max(0.0);
            self.nitro.po[idx] = self.nitro.po[idx].clamp(-20.0, max + 20.0);
            let po = self.nitro.po[idx];
            // zone tactile du carrousel (partie visible seulement)
            let zone = Rect::from_xywh(0.0, y, w, PAGER_H);
            if zone.bottom > 0.0 && zone.top < self.h { self.nitro.zones.push((zone, idx)); }
            c.save();
            c.clip_rect(zone, None, true);
            for (i, (ill, t, b, bouton)) in cartes.iter().enumerate() {
                let x = 8.0 + i as f32 * pas - po;
                if x > w || x + CARTE_W < 0.0 { continue; }
                self.nitro_carte(c, x, y, CARTE_W, *ill, t, b, if *bouton { Some("Je veux y aller maintenant") } else { None }, Some(PAGER_H));
            }
            c.restore();
            y += PAGER_H + 28.0;
            // points de pagination
            let actif = (po / pas).clamp(0.0, (n - 1) as f32);
            let largeur = 16.0 + (n as f32 - 1.0) * 8.0 + (n as f32 - 1.0) * 8.0;
            let mut dx = (w - largeur) / 2.0;
            let sel = actif.round() as usize;
            for i in 0..n {
                if i == sel { ui::rrect(c, Rect::from_xywh(dx, y - 4.0, 16.0, 8.0), 4.0, col(0x5865f2)); dx += 16.0 + 8.0; }
                else { ui::circle(c, dx + 4.0, y, 4.0, col(0x3e3e44)); dx += 8.0 + 8.0; }
            }
            y += 39.5;
        }
        y - 39.5 + 20.0
    }

    // ------------------------------------------------------------------ illustrations vectorielles

    fn nitro_illustration(&self, c: &Canvas, r: Rect, ill: Ill) {
        if ill == Ill::GamePass {
            self.nitro_ill_gamepass(c, r);
            return;
        }
        degrade_v(c, r, &[(0.0, col(0x5a79e8)), (0.45, col(0xb27cf0)), (0.8, col(0xe57ff0)), (1.0, col(0xdf9cbc))]);
        c.save();
        c.translate((r.left + r.width() / 2.0 - 450.0 * K, r.top));
        c.scale((K, K));
        let bleu = col(0x5b7be8); let bleu_f = col(0x4562d6); let clair = col(0xa9b9f6);
        let jaune = col(0xffd84a); let rose = col(0xf26fa6); let vert = col(0x5fd48a); let cyan = col(0x5ec0f5);
        match ill {
            Ill::Wumpus => {
                etoile(c, 150.0, 105.0, 38.0, jaune); etoile(c, 700.0, 57.0, 42.0, cyan); etoile(c, 741.0, 125.0, 22.0, vert);
                ovale(c, Rect::from_ltrb(330.0, 30.0, 485.0, 75.0), vert);
                ui::rrect(c, Rect::from_ltrb(225.0, 160.0, 295.0, 265.0), 28.0, bleu_f);
                ui::rrect(c, Rect::from_ltrb(520.0, 130.0, 590.0, 235.0), 28.0, bleu_f);
                ui::rrect(c, Rect::from_ltrb(255.0, 90.0, 575.0, 262.0), 80.0, bleu);
                ui::rrect(c, Rect::from_ltrb(385.0, 112.0, 540.0, 228.0), 50.0, clair);
                ui::rrect(c, Rect::from_ltrb(430.0, 192.0, 470.0, 204.0), 6.0, bleu); ui::rrect(c, Rect::from_ltrb(480.0, 190.0, 516.0, 202.0), 6.0, bleu);
                ovale(c, Rect::from_ltrb(320.0, 140.0, 372.0, 168.0), col(0x1c1c3a)); ovale(c, Rect::from_ltrb(515.0, 125.0, 553.0, 150.0), col(0x1c1c3a));
                ovale(c, Rect::from_ltrb(335.0, 190.0, 372.0, 225.0), rose);
                ui::circle(c, 440.0, 352.0, 78.0, jaune);
                ui::rrect(c, Rect::from_ltrb(255.0, 350.0, 410.0, 470.0), 50.0, bleu);
                ui::rrect(c, Rect::from_ltrb(470.0, 330.0, 600.0, 470.0), 50.0, bleu);
                c.save(); c.rotate(-30.0, Some((278.0, 290.0).into())); ui::rrect(c, Rect::from_ltrb(215.0, 235.0, 345.0, 335.0), 18.0, rose); c.restore();
                ui::circle(c, 345.0, 292.0, 36.0, Color::WHITE); ui::circle(c, 345.0, 288.0, 14.0, rose);
                ovale(c, Rect::from_ltrb(535.0, 262.0, 690.0, 372.0), rose);
                c.save(); c.rotate(14.0, Some((650.0, 230.0).into())); ui::rrect(c, Rect::from_ltrb(630.0, 170.0, 668.0, 262.0), 18.0, rose); c.restore();
                ui::circle(c, 600.0, 305.0, 8.0, col(0x1c1c3a));
                for (x, y) in [(140.0, 358.0), (765.0, 342.0)] { ui::rrect(c, Rect::from_xywh(x - 30.0, y - 22.0, 62.0, 52.0), 14.0, col(0x8fd0f8)); }
            }
            Ill::Reactions => {
                let verre = Color::from_argb(105, 255, 255, 255);
                ui::rrect(c, Rect::from_ltrb(172.0, 80.0, 707.0, 372.0), 26.0, verre);
                ui::circle(c, 255.0, 165.0, 52.0, col(0xf8e8b0)); ovale(c, Rect::from_ltrb(215.0, 150.0, 295.0, 195.0), rose);
                ui::label_bl(c, &self.text, "Mallow", 337.0, 148.0, Style::new(31.0, 600, col(0x2a2540)), 250.0);
                ui::rrect(c, Rect::from_ltrb(335.0, 182.0, 650.0, 206.0), 12.0, Color::from_argb(70, 255, 255, 255));
                ui::rrect(c, Rect::from_ltrb(335.0, 222.0, 555.0, 246.0), 12.0, Color::from_argb(70, 255, 255, 255));
                for (x0, x1, n) in [(335.0, 442.0, "56"), (452.0, 556.0, "31"), (568.0, 727.0, "18")] {
                    ui::rrect(c, Rect::from_ltrb(x0, 276.0, x1, 330.0), 14.0, Color::from_argb(60, 120, 110, 230));
                    ui::stroke_rrect(c, Rect::from_ltrb(x0, 276.0, x1, 330.0), 14.0, 2.0, Color::from_argb(180, 110, 110, 230));
                    ui::label_vc(c, &self.text, n, x1 - 52.0, 276.0, 54.0, Style::new(30.0, 500, Color::from_argb(210, 255, 255, 255)), 50.0);
                    ui::circle(c, x0 + 26.0, 303.0, 14.0, col(0x6a6fd0));
                }
                ui::rrect(c, Rect::from_ltrb(565.0, 190.0, 680.0, 385.0), 20.0, Color::from_argb(110, 160, 170, 240));
                etoile(c, 340.0, 267.0, 30.0, Color::from_argb(200, 255, 255, 255));
            }
            Ill::Profils => {
                let cartes = [(-10.0, 240.0, col(0xfdecb0), col(0xf2a03a)), (-4.0, 420.0, col(0xfaf3c8), col(0x1fb5b5)), (7.0, 560.0, col(0xdfe4f8), col(0x9aa6e8))];
                for (a, cx, fond, bord) in cartes {
                    c.save(); c.rotate(a, Some((cx, 260.0).into()));
                    let rc = Rect::from_xywh(cx - 120.0, 90.0, 240.0, 400.0);
                    ui::rrect(c, rc, 22.0, bord); ui::rrect(c, rc.with_inset((6.0, 6.0)), 18.0, fond);
                    ui::rrect_radii(c, Rect::from_xywh(cx - 114.0, 96.0, 228.0, 110.0), [16.0, 16.0, 0.0, 0.0], Color::from_argb(150, 120, 170, 120));
                    ui::circle(c, cx, 200.0, 56.0, col(0xf55bb0)); ui::circle(c, cx, 200.0, 44.0, col(0xc6f04a)); ui::circle(c, cx, 202.0, 30.0, col(0x35d0b5));
                    ui::label_bl(c, &self.text, "ABOUT ME", cx - 85.0, 322.0, Style::new(26.0, 800, col(0x2a2540)), 200.0);
                    c.restore();
                }
            }
            Ill::Sons => {
                etoile(c, 330.0, 130.0, 38.0, jaune); etoile(c, 295.0, 205.0, 22.0, cyan); etoile(c, 616.0, 130.0, 36.0, cyan);
                ovale(c, Rect::from_ltrb(395.0, 75.0, 480.0, 120.0), vert);
                ui::rrect(c, Rect::from_ltrb(350.0, 130.0, 530.0, 225.0), 40.0, bleu);
                ui::rrect(c, Rect::from_ltrb(410.0, 150.0, 490.0, 205.0), 26.0, clair);
                ui::circle(c, 395.0, 178.0, 7.0, col(0x1c1c3a)); ui::circle(c, 490.0, 170.0, 7.0, col(0x1c1c3a));
                ui::rrect(c, Rect::from_ltrb(358.0, 215.0, 450.0, 350.0), 40.0, bleu);
                ui::rrect(c, Rect::from_ltrb(395.0, 330.0, 470.0, 365.0), 14.0, rose);
                ui::rrect(c, Rect::from_ltrb(375.0, 365.0, 487.0, 435.0), 22.0, col(0x6b6b78));
                ui::rrect(c, Rect::from_ltrb(402.0, 380.0, 460.0, 425.0), 6.0, vert);
                for (a, b, d, e) in [(260.0, 330.0, 360.0, 370.0), (295.0, 405.0, 360.0, 395.0), (480.0, 300.0, 575.0, 235.0), (480.0, 340.0, 590.0, 310.0), (490.0, 380.0, 558.0, 392.0)] { ui::line(c, (a, b), (d, e), 12.0, vert); }
            }
            Ill::Badge => {
                self.icons.draw(c, "NitroWheelIcon", 330.0, 110.0, 250.0, Color::WHITE);
            }
            Ill::Acces => {
                for (i, k) in [col(0xffc93c), col(0xf4802a), col(0x6a4bd0)].into_iter().enumerate() { arc(c, 450.0, 520.0, 330.0 - i as f32 * 48.0, 180.0, 180.0, 46.0, k); }
                ui::rrect(c, Rect::from_ltrb(430.0, 300.0, 560.0, 480.0), 40.0, bleu);
                ui::rrect(c, Rect::from_ltrb(250.0, 400.0, 360.0, 490.0), 30.0, col(0x2d2250));
                etoile(c, 700.0, 150.0, 34.0, jaune);
            }
            Ill::Icones => {
                for (a, cx, k) in [(-12.0, 270.0, col(0x5865f2)), (4.0, 450.0, rose), (14.0, 630.0, jaune)] {
                    c.save(); c.rotate(a, Some((cx, 250.0).into()));
                    ui::rrect(c, Rect::from_xywh(cx - 80.0, 170.0, 160.0, 160.0), 40.0, k);
                    ui::rrect(c, Rect::from_xywh(cx - 42.0, 215.0, 84.0, 66.0), 26.0, Color::from_argb(220, 255, 255, 255));
                    c.restore();
                }
                etoile(c, 120.0, 120.0, 30.0, cyan); etoile(c, 780.0, 140.0, 28.0, vert);
            }
            Ill::GamePass => {}
        }
        c.restore();
    }

    fn nitro_ill_gamepass(&self, c: &Canvas, r: Rect) {
        ui::fill(c, r, col(0x14141a));
        let tuiles = [(0x2f7d4a, 0.0), (0x6a4a2a, 1.0), (0x3a4a6a, 2.0), (0x5a3a3a, 3.0), (0x4a5a3a, 4.0), (0x2a3a5a, 5.0)];
        c.save();
        c.clip_rect(r, None, true);
        for (i, (k, _)) in tuiles.iter().enumerate() {
            let x = r.left + 6.0 + i as f32 * 62.0;
            c.save(); c.rotate(-8.0, Some((x + 30.0, r.top + 80.0).into()));
            ui::rrect(c, Rect::from_xywh(x, r.top + 14.0 + (i % 2) as f32 * 40.0, 56.0, 70.0), 4.0, col(*k));
            ui::rrect(c, Rect::from_xywh(x, r.top + 96.0 - (i % 2) as f32 * 20.0, 56.0, 62.0), 4.0, ui::mix(col(*k), Color::WHITE, 0.15));
            c.restore();
        }
        ui::fill(c, r, Color::from_argb(90, 0, 0, 0));
        ui::label_centered(c, &self.text, "XBOX GAME PASS", Rect::from_xywh(r.left, r.top + 60.0, r.width(), 40.0), Style::new(22.0, 800, Color::from_argb(235, 255, 255, 255)), Some(1));
        c.restore();
    }
}

/// Nombre de cartes de chaque carrousel de « Avantages ».
const NB_CARTES: [usize; 4] = [3, 4, 5, 2];

trait AvecCouleur { fn with_color(self, c: Color) -> Self; }
impl AvecCouleur for Style { fn with_color(mut self, c: Color) -> Self { self.color = c; self } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paliers_du_badge() {
        assert_eq!(palier(0), 0);
        assert_eq!(palier(1), 0);
        assert_eq!(palier(2), 0);
        assert_eq!(palier(3), 1);
        assert_eq!(palier(6), 2);
        assert_eq!(palier(11), 2);
        assert_eq!(palier(12), 3);
        assert_eq!(palier(100), 7);
    }
    #[test]
    fn mois_entiers() {
        let t = |s: &str| time::parse_iso(s).unwrap();
        assert_eq!(mois_ecoules(t("2025-12-31T10:00:00.000000+00:00"), t("2026-06-30T10:00:00.000000+00:00")), 5);
        assert_eq!(mois_ecoules(t("2025-12-31T10:00:00.000000+00:00"), t("2026-07-01T10:00:00.000000+00:00")), 6);
        assert_eq!(mois_ecoules(t("2026-02-10T10:00:00.000000+00:00"), t("2026-02-09T10:00:00.000000+00:00")), 0);
    }
}
