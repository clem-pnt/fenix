//! Grille de photos et vidéos de l'appareil dans le panneau « + » (Android). La plateforme gère la permission
//! et MediaStore : elle répond aux demandes de `take_gallery_requests` par `gallery_state`, `gallery_items`
//! (pages de 60) et `gallery_thumb` (miniatures JPEG ~256 px, demandées seulement pour les cases visibles).
//! Sans plateforme galerie (bureau), le panneau garde la case appareil photo et des cases factices.
use super::*;
use super::attach::{AttachAction, PickKind};
use std::collections::VecDeque;

/// Éléments par page demandée à MediaStore.
pub const PAGE: usize = 60;
/// Miniatures gardées en mémoire (les plus anciennement utilisées sont rendues).
const CACHE_MAX: usize = 120;
/// Demandes de miniatures simultanées au plus.
const EN_VOL_MAX: usize = 12;
/// Pièces jointes au plus par message.
pub const SEL_MAX: usize = 10;

/// État de la permission d'accès aux médias.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum GalPerm {
    /// Pas encore connu (la plateforme n'a pas répondu).
    #[default] Inconnu,
    Accordee,
    /// Android 14 : seuls les éléments choisis par l'utilisateur sont visibles.
    Partielle,
    /// Refusée, on peut redemander.
    Refusee,
    /// Refus définitif : seuls les paramètres de l'appli permettent de l'accorder.
    Definitive,
}

impl GalPerm {
    /// Code échangé avec Java : 0 accordée, 1 partielle, 2 refusée, 3 refus définitif.
    pub fn from_code(c: i32) -> GalPerm {
        match c { 0 => GalPerm::Accordee, 1 => GalPerm::Partielle, 3 => GalPerm::Definitive, _ => GalPerm::Refusee }
    }
    fn lisible(self) -> bool { matches!(self, GalPerm::Accordee | GalPerm::Partielle) }
}

/// Demande de l'interface à la plateforme.
#[derive(Clone, Debug, PartialEq)]
pub enum GalReq {
    /// Le panneau s'ouvre : état de la permission (et première demande si jamais posée).
    Ouvrir,
    /// Demande (ou nouvelle demande, accès partiel : « Gérer ») de la permission.
    Demander,
    /// Ouvre les paramètres de l'appli (refus définitif).
    Parametres,
    Charger { offset: usize, n: usize },
    Miniature { id: i64, uri: String, video: bool },
    /// Lit ces contenus (ContentResolver) et les rend par `files_picked`.
    Joindre(Vec<String>),
    /// Capture photo système.
    Photo,
}

#[derive(Clone, Debug)]
pub struct GalItem { pub id: i64, pub uri: String, pub video: bool, pub dur_ms: i64 }

enum Mode { Indecis, Feuille, Grille }

struct Doigt { sx: f32, sy: f32, x: f32, y: f32, moved: bool, mode: Mode, samples: Vec<(f32, std::time::Instant)> }

#[derive(Default)]
pub struct Galerie {
    /// La plateforme fournit une galerie (Android).
    dispo: bool,
    perm: GalPerm,
    items: Vec<GalItem>,
    fin: bool,
    charge: bool,
    thumbs: HashMap<i64, Option<Image>>,
    /// Ordre d'usage des miniatures (la plus récente en dernier).
    ordre: VecDeque<i64>,
    demandees: std::collections::HashSet<i64>,
    sel: Vec<(i64, String)>,
    /// Galerie simulée (captures du bureau) : les fichiers sont fabriqués sur place.
    demo: bool,
    /// Éléments dont le fichier a été demandé à la plateforme, dans l'ordre (None : désélectionné entre-temps).
    attendus: VecDeque<Option<i64>>,
    /// Haut du compositeur (vignettes comprises) au dernier rendu du chat.
    compo_top: f32,
    reqs: Vec<GalReq>,
    sc: Scroll,
    /// Hauteur de la feuille : 0 repliée, 1 agrandie.
    ex: f32,
    ex_t: f32,
    doigt: Option<Doigt>,
    /// Tirage vers le bas depuis le haut de la grille repliée (ferme la feuille).
    tire: f32,
}

fn duree(ms: i64) -> String {
    let s = (ms.max(0) + 500) / 1000;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

impl App {
    // ------------------------------------------------------------------ interface plateforme

    /// La plateforme gère la galerie (permission, MediaStore, miniatures).
    pub fn gallery_enable(&mut self) { self.gal.dispo = true; }
    /// Demandes en attente (la boucle native ne doit pas s'endormir).
    pub fn gallery_pending(&self) -> bool { !self.gal.reqs.is_empty() }
    pub fn take_gallery_requests(&mut self) -> Vec<GalReq> { std::mem::take(&mut self.gal.reqs) }

    /// Réponse de la plateforme sur la permission (à l'ouverture du panneau, après une demande, au retour dans l'appli).
    pub fn gallery_state(&mut self, code: i32) {
        let p = GalPerm::from_code(code);
        self.gal.perm = p;
        if !self.attach.sheet { return; }
        self.gal.items.clear(); self.gal.fin = false; self.gal.charge = false; self.gal.sc.offset = 0.0;
        if p.lisible() { self.gal_charger(); }
    }

    /// Page d'éléments (triés du plus récent au plus ancien) ; `fin` vrai à la dernière page.
    pub fn gallery_items(&mut self, offset: usize, items: Vec<GalItem>, fin: bool) {
        if offset != self.gal.items.len() { return; }
        self.gal.charge = false;
        self.gal.items.extend(items);
        self.gal.fin = fin;
    }

    /// Miniature encodée (JPEG/PNG) d'un élément ; vide : indisponible.
    pub fn gallery_thumb(&mut self, id: i64, bytes: Vec<u8>) {
        let img = if bytes.is_empty() { None } else { Image::from_encoded(skia_safe::Data::new_copy(&bytes)) };
        self.gal.thumbs.insert(id, img);
        self.gal.ordre.retain(|x| *x != id);
        self.gal.ordre.push_back(id);
        while self.gal.ordre.len() > CACHE_MAX {
            if let Some(old) = self.gal.ordre.pop_front() { self.gal.thumbs.remove(&old); self.gal.demandees.remove(&old); }
        }
    }

    /// Mode test (captures du bureau) : galerie simulée avec des vignettes générées.
    pub fn gallery_demo(&mut self, code: i32) {
        self.gal.demo = true;
        self.gal.dispo = true;
        self.attach.sheet = true;
        self.gallery_state(code);
        if !GalPerm::from_code(code).lisible() { return; }
        let n = 40usize;
        let items = (0..n as i64).map(|i| GalItem { id: i + 1, uri: format!("demo:{i}"), video: i % 7 == 3, dur_ms: 4_000 + i * 9_000 }).collect();
        self.gallery_items(0, items, true);
        for i in 0..n as i64 {
            let mut s = skia_safe::surfaces::raster_n32_premul((96, 96)).expect("surface");
            let t = (i * 37 % 256) as u8;
            s.canvas().clear(Color::from_rgb(30 + t / 2, 60 + (t as u16 * 3 % 150) as u8, 200 - t / 2));
            let png = s.image_snapshot().encode(None, skia_safe::EncodedImageFormat::PNG, None).expect("png");
            self.gallery_thumb(i + 1, png.as_bytes().to_vec());
        }
    }

    // ------------------------------------------------------------------ état

    fn gal_charger(&mut self) {
        if self.gal.charge || self.gal.fin { return; }
        self.gal.charge = true;
        let offset = self.gal.items.len();
        self.gal.reqs.push(GalReq::Charger { offset, n: PAGE });
    }

    /// Ouverture du panneau « + » : premier remplissage.
    pub(crate) fn gal_ouverture(&mut self) {
        self.gal.sc = Scroll::default();
        self.gal.ex = 0.0; self.gal.ex_t = 0.0; self.gal.tire = 0.0; self.gal.doigt = None;
        self.gal.sel.clear();
        if self.gal.dispo { self.gal.reqs.push(GalReq::Ouvrir); }
    }

    pub(crate) fn gal_fermeture(&mut self) {
        self.gal.sel.clear(); self.gal.attendus.clear(); self.gal.doigt = None; self.gal.ex = 0.0; self.gal.ex_t = 0.0;
    }

    pub(crate) fn gal_avec_selection(&self) -> bool { !self.gal.sel.is_empty() }
    pub(crate) fn gal_haut_compositeur(&mut self, y: f32) { self.gal.compo_top = y; }
    pub(crate) fn gal_bas(&self) -> f32 { self.gal.compo_top.min(self.h) }
    pub(crate) fn gal_en_attente(&self) -> bool { !self.gal.attendus.is_empty() }
    pub(crate) fn gal_attendu(&mut self) -> Option<Option<i64>> { self.gal.attendus.pop_front() }
    /// La pièce jointe d'un élément a été retirée depuis les vignettes : il n'est plus sélectionné.
    pub(crate) fn gal_deselectionner(&mut self, id: i64) { self.gal.sel.retain(|(i, _)| *i != id); }

    /// Fichier factice d'un élément de la galerie simulée.
    fn gal_fichier_demo(id: i64) -> super::attach::Picked {
        let mut s = skia_safe::surfaces::raster_n32_premul((320, 320)).expect("surface");
        let t = ((id - 1) * 37 % 256) as u8;
        s.canvas().clear(Color::from_rgb(30 + t / 2, 60 + (t as u16 * 3 % 150) as u8, 200 - t / 2));
        let png = s.image_snapshot().encode(None, skia_safe::EncodedImageFormat::PNG, None).expect("png");
        super::attach::Picked { name: format!("IMG_{id:04}.png"), mime: "image/png".into(), bytes: png.as_bytes().to_vec() }
    }

    pub(crate) fn gal_action(&mut self, a: &AttachAction) -> bool {
        match a {
            AttachAction::Photo => {
                self.attach.sheet = false; self.gal_fermeture();
                if self.gal.dispo { self.gal.reqs.push(GalReq::Photo); } else { self.attach.pick_request = Some(PickKind::Media); }
            }
            AttachAction::GalAutoriser => {
                self.gal.reqs.push(if self.gal.perm == GalPerm::Definitive { GalReq::Parametres } else { GalReq::Demander });
            }
            AttachAction::GalToggle(i) => {
                let Some(it) = self.gal.items.iter().find(|x| x.id == *i).cloned() else { return true };
                if let Some(p) = self.gal.sel.iter().position(|(id, _)| *id == it.id) {
                    // désélection : la pièce jointe disparaît (ou, si elle n'est pas encore arrivée, sera ignorée)
                    self.gal.sel.remove(p);
                    if let Some(e) = self.gal.attendus.iter_mut().find(|e| **e == Some(it.id)) { *e = None; }
                    self.attach_retirer_galerie(it.id);
                }
                else if self.gal.sel.len() >= SEL_MAX { self.attach.error = Some("10 fichiers au maximum par message.".into()); }
                else {
                    // la sélection est la file de pièces jointes : le fichier est demandé tout de suite
                    self.gal.sel.push((it.id, it.uri.clone()));
                    self.gal.attendus.push_back(Some(it.id));
                    if self.gal.demo { let f = Self::gal_fichier_demo(it.id); self.files_picked(vec![f]); }
                    else { self.gal.reqs.push(GalReq::Joindre(vec![it.uri])); }
                }
            }
            _ => return false,
        }
        true
    }

    pub(crate) fn gal_step(&mut self, dt: f32) -> bool {
        let g = &mut self.gal;
        let mut a = g.sc.step(dt);
        if !matches!(&g.doigt, Some(d) if matches!(d.mode, Mode::Feuille | Mode::Grille) && d.moved) {
            let d = g.ex_t - g.ex;
            if d.abs() > 0.002 { g.ex += d * (1.0 - (-dt * 14.0).exp()); a = true; } else { g.ex = g.ex_t; }
        }
        a
    }

    // ------------------------------------------------------------------ géométrie

    fn gal_haut(&self) -> (f32, f32) { (self.h * 0.5, self.inset_top + 28.0) }
    fn gal_top(&self) -> f32 {
        // sélection : feuille réduite, posée sur le compositeur
        if !self.gal.sel.is_empty() { return (self.gal_bas() - self.h * 0.42).max(self.inset_top + 28.0); }
        let (c, e) = self.gal_haut(); c + (e - c) * self.gal.ex.clamp(0.0, 1.0)
    }
    fn gal_cell(&self) -> f32 { (self.w - 24.0 - 2.0 * 5.0) / 3.0 }

    // ------------------------------------------------------------------ entrées

    /// Geste dans le panneau « + » : défilement de la grille, agrandissement de la feuille, appuis.
    pub(crate) fn gal_input(&mut self, i: Input) -> bool {
        if !self.attach.sheet { return false; }
        match i {
            Input::Down { x, y } => {
                let top = self.gal_top();
                if self.gal_avec_selection() && y >= self.gal_bas() { return false; }
                self.gal.sc.dragging = true; self.gal.sc.vel = 0.0; self.gal.tire = 0.0;
                let now = std::time::Instant::now();
                let mode = if y < top + 26.0 { Mode::Feuille } else { Mode::Indecis };
                self.gal.doigt = Some(Doigt { sx: x, sy: y, x, y, moved: false, mode, samples: vec![(y, now)] });
            }
            Input::Move { x, y } => {
                let (cm, em) = self.gal_haut();
                let range = (cm - em).max(1.0);
                let g = &mut self.gal;
                let Some(d) = g.doigt.as_mut() else { return false };
                let dy = y - d.y;
                if !d.moved && ((x - d.sx).abs() > 8.0 || (y - d.sy).abs() > 8.0) {
                    d.moved = true;
                    if matches!(d.mode, Mode::Indecis) { d.mode = Mode::Grille; }
                }
                d.x = x; d.y = y;
                let now = std::time::Instant::now();
                d.samples.push((y, now)); if d.samples.len() > 6 { d.samples.remove(0); }
                if !d.moved { return true; }
                let feuille = matches!(d.mode, Mode::Feuille);
                if dy < 0.0 && g.ex < 1.0 { g.ex = (g.ex - dy / range).min(1.0); g.ex_t = g.ex; g.sc.offset = 0.0; }
                else if dy > 0.0 && g.ex > 0.0 && (feuille || g.sc.offset <= 0.5) { g.ex = (g.ex - dy / range).max(0.0); g.ex_t = g.ex; }
                else if dy > 0.0 && g.ex <= 0.0 && (feuille || g.sc.offset <= 0.5) { g.tire += dy; }
                else if !feuille { g.sc.drag(-dy); }
            }
            Input::Up { x, y } => {
                let Some(d) = self.gal.doigt.take() else { return false };
                self.gal.sc.dragging = false;
                if d.moved {
                    let vel = if d.samples.len() >= 2 {
                        let (a, b) = (d.samples[0], *d.samples.last().unwrap());
                        (b.0 - a.0) / b.1.duration_since(a.1).as_secs_f32().max(0.008)
                    } else { 0.0 };
                    let g = &mut self.gal;
                    if g.tire > 80.0 && g.ex <= 0.01 { self.attach_act(AttachAction::Close); return true; }
                    g.tire = 0.0;
                    if g.ex > 0.0 && g.ex < 1.0 { g.ex_t = if vel < -500.0 { 1.0 } else if vel > 500.0 { 0.0 } else if g.ex > 0.5 { 1.0 } else { 0.0 }; }
                    else if g.sc.offset > 0.0 { g.sc.vel = -vel.clamp(-8000.0, 8000.0); }
                    return true;
                }
                if let Some(a) = self.hits.iter().rev().find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|(_, a)| a.clone()) {
                    self.act(a);
                }
            }
            Input::Cancel => { self.gal.doigt = None; self.gal.sc.dragging = false; self.gal.tire = 0.0; }
            Input::Wheel { dy } => { let s = &mut self.gal.sc; s.offset = (s.offset + dy).clamp(0.0, s.max.max(0.0)); }
            Input::Back => return false,
            _ => return false,
        }
        true
    }

    // ------------------------------------------------------------------ rendu

    /// Contenu de la feuille : grille (appareil photo, médias, ou carte de permission).
    /// `top` : haut de la feuille ; `bar_h` : hauteur de la rangée d'actions, qui recouvre le bas de la grille.
    pub(crate) fn draw_gal_grille(&mut self, c: &Canvas, top: f32, bar_h: f32, bas: f32) {
        let w = self.w;
        let cell = self.gal_cell();
        let pitch = cell + 5.0;
        let partielle = self.gal.perm == GalPerm::Partielle;
        let mut gtop = top + 26.0;
        if partielle {
            let l = Rect::from_xywh(12.0, gtop - 2.0, w - 24.0, 26.0);
            let st = self.st(13.0, 500, "text-muted");
            let wtxt = ui::label_vc(c, &self.text, "Accès limité aux éléments choisis · ", l.left, l.top, l.height(), st, l.width());
            let lien = ui::label_vc(c, &self.text, "Gérer", l.left + wtxt, l.top, l.height(), self.st(13.0, 600, "text-link"), 120.0);
            self.hits.push((Rect::from_xywh(l.left + wtxt - 6.0, l.top, lien + 12.0, l.height()), Action::Attach(AttachAction::GalAutoriser)));
            gtop += 26.0;
        }
        let zone = Rect::from_xywh(0.0, gtop, w, (bas - gtop).max(0.0));
        let lisible = self.gal.dispo && self.gal.perm.lisible();
        let marge_bas = bar_h + 8.0;
        // contenu : case 0 = appareil photo ; ensuite éléments (ou carte de permission / cases factices)
        let n_slots = if lisible { 1 + self.gal.items.len() } else if self.gal.dispo { 3 } else { 6 };
        let rows = n_slots.div_ceil(3);
        let content = rows as f32 * pitch + marge_bas;
        self.gal.sc.max = (content - zone.height()).max(0.0);
        let off = self.gal.sc.offset.clamp(-200.0, self.gal.sc.max + 200.0);
        c.save();
        c.clip_rect(zone, None, true);
        let bg = Color::from_rgb(24, 24, 27);
        // première ligne visible, dernière visible
        let first = (((off - 5.0) / pitch).floor().max(0.0)) as usize;
        let last = (((off + zone.height()) / pitch).ceil().max(0.0)) as usize + 1;
        let mut vus: Vec<i64> = vec![];
        for row in first..rows.min(last) {
            let y = gtop - off + row as f32 * pitch;
            for col in 0..3usize {
                let slot = row * 3 + col;
                let r = Rect::from_xywh(12.0 + col as f32 * (cell + 5.0), y, cell, cell);
                if slot >= n_slots { break; }
                if slot == 0 {
                    ui::rrect(c, r, 10.0, bg);
                    self.icons.draw(c, "CameraIcon", r.center_x() - 20.0, r.center_y() - 20.0, 40.0, self.theme.c("icon-default"));
                    self.push_gal_hit(zone, r, AttachAction::Photo);
                    continue;
                }
                if !lisible {
                    if self.gal.dispo { continue; }
                    ui::rrect(c, r, 10.0, bg); // case factice (bureau : pas de galerie)
                    continue;
                }
                let it = self.gal.items[slot - 1].clone();
                vus.push(it.id);
                let thumb = self.gal.thumbs.get(&it.id).cloned().flatten();
                match &thumb { Some(img) => ui::image_rrect(c, img, r, 10.0), None => ui::rrect(c, r, 10.0, bg) }
                let rang = self.gal.sel.iter().position(|(id, _)| *id == it.id);
                if rang.is_some() {
                    ui::rrect(c, r, 10.0, Color::from_argb(90, 0, 0, 0));
                    ui::stroke_rrect(c, r.with_inset((1.5, 1.5)), 9.0, 3.0, medias::accent(self));
                }
                if it.video {
                    let t = duree(it.dur_ms);
                    let (tw, th) = ui::measure(&self.text, &t, Style::new(11.5, 600, Color::WHITE));
                    let p = Rect::from_xywh(r.right - tw - 14.0, r.bottom - th - 10.0, tw + 10.0, th + 4.0);
                    ui::rrect(c, p, p.height() / 2.0, Color::from_argb(150, 0, 0, 0));
                    ui::label_centered(c, &self.text, &t, p, Style::new(11.5, 600, Color::WHITE), Some(1));
                }
                // pastille de sélection (numérotée si choisie)
                let (px, py) = (r.right - 17.0, r.top + 17.0);
                match rang {
                    Some(k) => {
                        ui::circle(c, px, py, 11.0, medias::accent(self));
                        ui::label_centered(c, &self.text, &(k + 1).to_string(), Rect::from_xywh(px - 11.0, py - 11.0, 22.0, 22.0), Style::new(12.5, 700, Color::WHITE), Some(1));
                    }
                    None => {
                        ui::circle(c, px, py, 11.0, Color::from_argb(70, 0, 0, 0));
                        let mut p = skia_safe::Paint::default(); p.set_color(Color::from_argb(220, 255, 255, 255)); p.set_anti_alias(true);
                        p.set_style(skia_safe::PaintStyle::Stroke); p.set_stroke_width(2.0);
                        c.draw_circle((px, py), 10.0, &p);
                    }
                }
                self.push_gal_hit(zone, r, AttachAction::GalToggle(it.id));
            }
        }
        // carte de permission à droite de l'appareil photo
        if self.gal.dispo && !lisible {
            let r = Rect::from_xywh(12.0 + cell + 5.0, gtop - off, cell * 2.0 + 5.0, cell);
            ui::rrect(c, r, 10.0, bg);
            let (titre, bouton) = if self.gal.perm == GalPerm::Definitive { ("Accès aux photos refusé", "Ouvrir les paramètres") } else { ("Autoriser l'accès aux photos", "Autoriser l'accès") };
            ui::label_centered(c, &self.text, titre, Rect::from_xywh(r.left + 10.0, r.top + 8.0, r.width() - 20.0, 50.0), self.st(13.0, 600, "text-strong"), Some(3));
            let b = Rect::from_xywh(r.left + 12.0, r.bottom - 46.0, r.width() - 24.0, 36.0);
            ui::rrect(c, b, 18.0, self.theme.c("background-brand"));
            ui::label_centered(c, &self.text, bouton, b, Style::new(14.0, 600, Color::WHITE), Some(1));
            self.push_gal_hit(zone, b, AttachAction::GalAutoriser);
        }
        c.restore();
        // miniatures : seulement les cases visibles, en nombre borné
        let mut en_vol = self.gal.demandees.iter().filter(|id| !self.gal.thumbs.contains_key(id)).count();
        for id in vus {
            if en_vol >= EN_VOL_MAX { break; }
            if self.gal.thumbs.contains_key(&id) || self.gal.demandees.contains(&id) { continue; }
            if let Some(it) = self.gal.items.iter().find(|x| x.id == id) {
                self.gal.reqs.push(GalReq::Miniature { id, uri: it.uri.clone(), video: it.video });
                self.gal.demandees.insert(id); en_vol += 1;
            }
        }
        // page suivante quand on approche de la fin
        if lisible && !self.gal.fin && !self.gal.charge && (last * 3 + 30) > self.gal.items.len() { self.gal_charger(); }
    }

    fn push_gal_hit(&mut self, zone: Rect, r: Rect, a: AttachAction) {
        let v = Rect::new(r.left.max(zone.left), r.top.max(zone.top), r.right.min(zone.right), r.bottom.min(zone.bottom));
        if v.width() > 0.0 && v.height() > 0.0 { self.hits.push((v, Action::Attach(a))); }
    }

    pub(crate) fn gal_top_sheet(&self) -> f32 { self.gal_top() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App { App::new(phx_core::Config::local("x"), "midnight") }

    fn items(n: i64) -> Vec<GalItem> { (1..=n).map(|i| GalItem { id: i, uri: format!("content://m/{i}"), video: false, dur_ms: 0 }).collect() }

    #[test]
    fn durees() {
        assert_eq!(duree(0), "0:00");
        assert_eq!(duree(12_400), "0:12");
        assert_eq!(duree(75_000), "1:15");
        assert_eq!(duree(3_725_000), "1:02:05");
    }

    #[test]
    fn codes_de_permission() {
        assert_eq!(GalPerm::from_code(0), GalPerm::Accordee);
        assert_eq!(GalPerm::from_code(1), GalPerm::Partielle);
        assert_eq!(GalPerm::from_code(2), GalPerm::Refusee);
        assert_eq!(GalPerm::from_code(3), GalPerm::Definitive);
    }

    #[test]
    fn ouverture_demande_l_etat_puis_charge_la_premiere_page() {
        let mut a = app();
        a.gallery_enable();
        a.attach_act(AttachAction::Open);
        assert_eq!(a.take_gallery_requests(), vec![GalReq::Ouvrir]);
        a.gallery_state(0);
        assert_eq!(a.take_gallery_requests(), vec![GalReq::Charger { offset: 0, n: PAGE }]);
        // page périmée (autre offset) ignorée
        a.gallery_items(5, items(3), false);
        assert!(a.gal.items.is_empty());
        a.gallery_items(0, items(PAGE as i64), false);
        assert_eq!(a.gal.items.len(), PAGE);
    }

    #[test]
    fn refus_ne_charge_rien_et_le_bouton_redemande_ou_ouvre_les_parametres() {
        let mut a = app();
        a.gallery_enable();
        a.attach_act(AttachAction::Open);
        a.take_gallery_requests();
        a.gallery_state(2);
        assert!(a.take_gallery_requests().is_empty());
        a.attach_act(AttachAction::GalAutoriser);
        assert_eq!(a.take_gallery_requests(), vec![GalReq::Demander]);
        a.gallery_state(3);
        a.attach_act(AttachAction::GalAutoriser);
        assert_eq!(a.take_gallery_requests(), vec![GalReq::Parametres]);
    }

    #[test]
    fn selection_en_direct_file_de_pieces_jointes() {
        let mut a = app();
        a.gallery_enable();
        a.attach_act(AttachAction::Open);
        a.gallery_state(0);
        a.gallery_items(0, items(15), true);
        a.take_gallery_requests();
        for i in 1..=12 { a.attach_act(AttachAction::GalToggle(i)); }
        assert_eq!(a.gal.sel.len(), SEL_MAX);
        assert!(a.attach.error.is_some());
        // retirer renumérote
        a.attach_act(AttachAction::GalToggle(1));
        assert_eq!(a.gal.sel.len(), 9);
        assert_eq!(a.gal.sel[0].0, 2);
        // chaque sélection demande son fichier tout de suite (une requête par élément), la désélection l'annule
        let r = a.take_gallery_requests();
        assert_eq!(r.len(), 10);
        assert!(matches!(&r[0], GalReq::Joindre(u) if u == &vec!["content://m/1".to_string()]));
        assert!(a.gal_avec_selection() && a.attach.sheet);
        // fichiers rendus dans l'ordre : le premier élément (1) a été désélectionné, il est ignoré
        a.chat = Some(Id(1));
        let f = |n: &str| super::attach::Picked { name: n.into(), mime: "text/plain".into(), bytes: vec![0] };
        a.files_picked(vec![f("un")]);
        assert!(a.attach.drafts.is_empty());
        a.files_picked(vec![f("deux")]);
        assert_eq!(a.attach.drafts.len(), 1);
        assert!(a.attach.sheet, "la feuille reste ouverte");
        // désélectionner retire la pièce jointe
        a.attach_act(AttachAction::GalToggle(2));
        assert!(a.attach.drafts.is_empty());
    }

    #[test]
    fn cache_de_miniatures_borne() {
        let mut a = app();
        for id in 0..(CACHE_MAX as i64 + 30) { a.gallery_thumb(id, vec![]); }
        assert_eq!(a.gal.thumbs.len(), CACHE_MAX);
        assert!(!a.gal.thumbs.contains_key(&0));
    }

    #[test]
    fn photo_sans_galerie_ouvre_le_selecteur() {
        let mut a = app();
        a.attach_act(AttachAction::Open);
        a.attach_act(AttachAction::Photo);
        assert_eq!(a.take_pick_request(), Some(PickKind::Media));
        a.gallery_enable();
        a.attach_act(AttachAction::Photo);
        assert_eq!(a.take_gallery_requests(), vec![GalReq::Photo]);
    }
}
