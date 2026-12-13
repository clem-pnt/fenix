//! Événements planifiés d'un serveur, comme l'appli mobile officielle :
//! - feuille « Événements » (icône calendrier de la liste des salons, ligne « N événements ») : cartes, « Intéressé(e) » ;
//! - détail d'un événement (date complète, lieu, créateur, description markdown) ;
//! - création en 3 étapes (menu du serveur ou « Créer » de la feuille, si CREATE_EVENTS / MANAGE_EVENTS) :
//!   lieu (salon vocal / ailleurs), sujet + dates (sélecteur +/- sans clavier natif) + description, aperçu.
//! Données : `Guild.events` (READY + gateway GUILD_SCHEDULED_EVENT_*), `Command::FetchEvents / EventRsvp / CreateEvent`.
use super::*;
use super::friends::Touch;

const NOM_MAX: usize = 100;
const LIEU_MAX: usize = 100;
const DESC_MAX: usize = 1000;
const MOIS_ABR: [&str; 12] = ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."];
const MOIS: [&str; 12] = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"];
const JOURS_ABR: [&str; 7] = ["dim.", "lun.", "mar.", "mer.", "jeu.", "ven.", "sam."];
const JOURS: [&str; 7] = ["dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi"];
const MIN: i64 = 60_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Vue { Liste(Id), Detail(Id, Id) }
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Pick { Salon, DateDebut, HeureDebut, DateFin, HeureFin, Freq }

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum EA {
    Open(Id), Close, Neutral, Detail(Id, Id), BackListe, Rsvp(Id, Id), Share(Id, Id),
    /// Création : ouvrir pour un serveur, fermer, étape précédente / suivante, type de lieu (vrai : salon vocal), champ, sélecteur, salon, ajustement en minutes, valider.
    Creer(Id), CrClose, CrBack, CrNext, CrLieu(bool), CrFocus(Focus), CrPick(Pick), CrSalon(Id), CrAdj(i64), CrPickClose, CrCreate,
}

pub(crate) struct Crea {
    guild: Id,
    etape: u8,
    /// None : pas encore choisi ; Some(true) : salon vocal ; Some(false) : ailleurs.
    vocal: Option<bool>,
    salon: Option<Id>,
    pub(crate) lieu: String,
    pub(crate) nom: String,
    pub(crate) desc: String,
    debut: i64,
    fin: i64,
    pick: Option<Pick>,
    busy: bool,
    erreur: Option<String>,
}

pub(crate) struct Evts {
    vue: Option<Vue>,
    anim: Spring,
    sc: Scroll,
    touch: Option<Touch>,
    pub(crate) cr: Option<Crea>,
    cr_anim: Spring,
    cr_sc: Scroll,
    cr_touch: Option<Touch>,
}
impl Default for Evts {
    fn default() -> Self {
        Evts { vue: None, anim: Spring::new(0.0), sc: Scroll::default(), touch: None, cr: None, cr_anim: Spring::new(0.0), cr_sc: Scroll::default(), cr_touch: None }
    }
}

/// Date locale décomposée : (année, mois, jour, heure, minute, jour de semaine 0 = dimanche).
fn local(off_min: i64, t: i64) -> (i64, i64, i64, i64, i64, usize) {
    let l = t + off_min * MIN;
    let days = l.div_euclid(86_400_000);
    let (y, m, d) = time::civil(days);
    let r = l.rem_euclid(86_400_000) / MIN;
    (y, m, d, r / 60, r % 60, (days + 4).rem_euclid(7) as usize)
}
/// ISO 8601 UTC pour l'API.
fn iso_ms(t: i64) -> String {
    let (y, m, d) = time::civil(t.div_euclid(86_400_000));
    let s = t.rem_euclid(86_400_000) / 1000;
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.000000+00:00", s / 3600, s / 60 % 60, s % 60)
}
/// Corps de `POST /guilds/{id}/scheduled-events` (privacy_level 2 = serveur).
pub(crate) fn corps_creation(nom: &str, desc: &str, debut: i64, fin: Option<i64>, salon: Option<Id>, lieu: Option<&str>) -> serde_json::Value {
    let mut b = serde_json::json!({ "name": nom, "privacy_level": 2, "scheduled_start_time": iso_ms(debut), "description": desc, "entity_type": if salon.is_some() { 2 } else { 3 } });
    if desc.trim().is_empty() { b.as_object_mut().map(|o| o.remove("description")); }
    if let Some(f) = fin { b["scheduled_end_time"] = serde_json::json!(iso_ms(f)); }
    match (salon, lieu) {
        (Some(c), _) => { b["channel_id"] = serde_json::json!(c.0.to_string()); }
        (None, l) => { b["entity_metadata"] = serde_json::json!({ "location": l.unwrap_or("") }); }
    }
    b
}

impl App {
    pub(crate) fn evts_open(&self) -> bool { self.evts.vue.is_some() || self.evts.cr.is_some() }
    pub(crate) fn evts_peut_creer(&self, g: Id) -> bool { self.store.event_guilds.contains(&g) }

    pub(crate) fn evts_step(&mut self, dt: f32) -> bool {
        let mut a = self.evts.anim.step(dt);
        a |= self.evts.sc.step(dt);
        a |= self.evts.cr_anim.step(dt);
        a |= self.evts.cr_sc.step(dt);
        if self.evts.anim.value == 0.0 && self.evts.anim.target == 0.0 { self.evts.vue = None; }
        if self.evts.cr_anim.value == 0.0 && self.evts.cr_anim.target == 0.0 && self.evts.cr.is_some() { self.evts.cr = None; }
        a
    }
    pub(crate) fn evts_settle(&mut self) {
        for s in [&mut self.evts.anim, &mut self.evts.cr_anim] { s.value = s.target; s.vel = 0.0; }
        if self.evts.anim.target == 0.0 { self.evts.vue = None; }
        if self.evts.cr_anim.target == 0.0 { self.evts.cr = None; }
    }
    pub(crate) fn evts_limiter(&mut self) {
        let Some(cr) = self.evts.cr.as_mut() else { return };
        let (s, max) = match self.focus { Focus::EvtNom => (&mut cr.nom, NOM_MAX), Focus::EvtLieu => (&mut cr.lieu, LIEU_MAX), Focus::EvtDesc => (&mut cr.desc, DESC_MAX), _ => return };
        if let Some((fin, _)) = s.char_indices().nth(max) { s.truncate(fin); }
    }
    pub(crate) fn evts_enter(&mut self) {
        if self.focus == Focus::EvtDesc { self.text_input("\n"); } else { self.focus = Focus::None; }
    }
    pub(crate) fn evts_back(&mut self) -> bool {
        if let Some(cr) = self.evts.cr.as_mut() {
            if cr.pick.is_some() { cr.pick = None; }
            else if cr.etape > 1 { cr.etape -= 1; self.evts.cr_sc = Scroll::default(); }
            else { self.evts.cr_anim.target = 0.0; }
            self.focus = Focus::None;
            return true;
        }
        match self.evts.vue {
            Some(Vue::Detail(g, _)) => { self.evts.vue = Some(Vue::Liste(g)); self.evts.sc = Scroll::default(); true }
            Some(Vue::Liste(_)) => { self.evts.anim.target = 0.0; true }
            None => false,
        }
    }

    /// Réponse de création : fermeture et retour à la liste, ou message d'erreur.
    pub(crate) fn evts_event(&mut self, r: Result<(), String>) {
        let Some(cr) = self.evts.cr.as_mut() else { return };
        cr.busy = false;
        match r {
            Ok(()) => { let g = cr.guild; self.evts.cr_anim.target = 0.0; self.evts_act(EA::Open(g)); }
            Err(m) => cr.erreur = Some(m),
        }
    }

    pub(crate) fn evts_act(&mut self, a: EA) {
        match a {
            EA::Neutral => {}
            EA::Open(g) => {
                self.focus = Focus::None;
                self.evts.vue = Some(Vue::Liste(g)); self.evts.sc = Scroll::default();
                self.evts.anim.target = 1.0;
                self.cmd(Command::FetchEvents { guild: g });
            }
            EA::Close => self.evts.anim.target = 0.0,
            EA::Detail(g, e) => { self.evts.vue = Some(Vue::Detail(g, e)); self.evts.sc = Scroll::default(); }
            EA::BackListe => { self.evts_back(); }
            EA::Rsvp(g, e) => {
                let on = !self.store.guild(g).and_then(|x| x.events.iter().find(|v| v.id == e)).map(|v| v.interesse()).unwrap_or(false);
                if self.store.set_rsvp(g, e, on) { self.cmd(Command::EventRsvp { guild: g, event: e, on }); }
            }
            EA::Share(g, e) => { self.evts.anim.target = 0.0; self.partager_evenement(g, e); } // la feuille laisse place à « Inviter un ami »
            EA::Creer(g) => {
                if !self.evts_peut_creer(g) { return; }
                let now = self.clock.now;
                let debut = (now / (60 * MIN) + 1) * 60 * MIN;
                self.evts.cr = Some(Crea { guild: g, etape: 1, vocal: None, salon: None, lieu: String::new(), nom: String::new(), desc: String::new(), debut, fin: debut + 60 * MIN, pick: None, busy: false, erreur: None });
                self.evts.cr_sc = Scroll::default();
                self.evts.cr_anim.value = 0.0; self.evts.cr_anim.target = 1.0;
                self.evts.anim.target = 0.0;
                self.focus = Focus::None;
            }
            EA::CrClose => { self.evts.cr_anim.target = 0.0; self.focus = Focus::None; }
            EA::CrBack => { self.evts_back(); }
            EA::CrLieu(v) => { if let Some(cr) = self.evts.cr.as_mut() { cr.vocal = Some(v); cr.erreur = None; } if !v { self.focus = Focus::EvtLieu; } else { self.focus = Focus::None; } }
            EA::CrFocus(f) => self.focus = f,
            EA::CrPick(p) => { self.focus = Focus::None; if let Some(cr) = self.evts.cr.as_mut() { cr.pick = Some(p); } }
            EA::CrPickClose => { if let Some(cr) = self.evts.cr.as_mut() { cr.pick = None; } }
            EA::CrSalon(s) => { if let Some(cr) = self.evts.cr.as_mut() { cr.salon = Some(s); cr.pick = None; } }
            EA::CrAdj(m) => {
                let Some(cr) = self.evts.cr.as_mut() else { return };
                match cr.pick {
                    Some(Pick::DateDebut | Pick::HeureDebut) => { let d = cr.fin - cr.debut; cr.debut += m * MIN; cr.fin = cr.debut + d.max(15 * MIN); }
                    Some(Pick::DateFin | Pick::HeureFin) => cr.fin += m * MIN,
                    _ => {}
                }
            }
            EA::CrNext => {
                let now = self.clock.now;
                let Some(cr) = self.evts.cr.as_mut() else { return };
                cr.erreur = None;
                self.focus = Focus::None;
                match cr.etape {
                    1 => {
                        let ok = match cr.vocal { Some(true) => cr.salon.is_some(), Some(false) => !cr.lieu.trim().is_empty(), None => false };
                        if ok { cr.etape = 2; self.evts.cr_sc = Scroll::default(); }
                    }
                    2 => {
                        if cr.nom.trim().is_empty() { cr.erreur = Some("Donne un sujet à ton événement.".into()); }
                        else if cr.debut <= now { cr.erreur = Some("La date de début doit être dans le futur.".into()); }
                        else if cr.vocal == Some(false) && cr.fin <= cr.debut { cr.erreur = Some("La fin doit être après le début.".into()); }
                        else { cr.etape = 3; self.evts.cr_sc = Scroll::default(); }
                    }
                    _ => {}
                }
            }
            EA::CrCreate => {
                let Some(cr) = self.evts.cr.as_mut() else { return };
                if cr.busy { return; }
                cr.busy = true; cr.erreur = None;
                let vocal = cr.vocal == Some(true);
                let body = corps_creation(cr.nom.trim(), cr.desc.trim(), cr.debut, if vocal { None } else { Some(cr.fin) }, if vocal { cr.salon } else { None }, Some(cr.lieu.trim()));
                let g = cr.guild;
                self.cmd(Command::CreateEvent { guild: g, body });
            }
        }
    }

    // ------------------------------------------------------------------ entrées

    pub(crate) fn evts_input(&mut self, i: Input) -> bool {
        let creation = self.evts.cr.is_some() && self.evts.cr_anim.target > 0.5;
        if !creation && !(self.evts.vue.is_some() && self.evts.anim.target > 0.5) { return false; }
        let touch_is_cr = creation;
        match i {
            Input::Down { x, y } => {
                let t = Touch::new(x, y);
                if touch_is_cr { self.evts.cr_sc.dragging = true; self.evts.cr_sc.vel = 0.0; self.evts.cr_touch = Some(t); }
                else { self.evts.sc.dragging = true; self.evts.sc.vel = 0.0; self.evts.touch = Some(t); }
            }
            Input::Move { x, y } => {
                let (sc, touch) = if touch_is_cr { (&mut self.evts.cr_sc, &mut self.evts.cr_touch) } else { (&mut self.evts.sc, &mut self.evts.touch) };
                let Some(t) = touch.as_mut() else { return true };
                let dy = y - t.y;
                if !t.moved && ((x - t.sx).abs() > 8.0 || (y - t.sy).abs() > 8.0) { t.moved = true; }
                t.x = x; t.y = y;
                t.samples.push((y, std::time::Instant::now())); if t.samples.len() > 6 { t.samples.remove(0); }
                if t.moved { sc.drag(-dy); }
            }
            Input::Up { x, y } => {
                let t = if touch_is_cr { self.evts.cr_touch.take() } else { self.evts.touch.take() };
                let Some(t) = t else { return true };
                let sc = if touch_is_cr { &mut self.evts.cr_sc } else { &mut self.evts.sc };
                sc.dragging = false;
                if t.moved { sc.vel = -t.vel().clamp(-8000.0, 8000.0); return true; }
                if let Some(a) = self.hits.iter().rev().find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|(_, a)| a.clone()) { self.act(a); }
                else if self.focus != Focus::None { self.focus = Focus::None; }
            }
            Input::Cancel => { self.evts.touch = None; self.evts.cr_touch = None; self.evts.sc.dragging = false; self.evts.cr_sc.dragging = false; }
            Input::Wheel { dy } => { let s = if touch_is_cr { &mut self.evts.cr_sc } else { &mut self.evts.sc }; s.offset = (s.offset - dy).clamp(0.0, s.max); }
            _ => return false,
        }
        true
    }

    // ------------------------------------------------------------------ libellés

    fn evts_loc(&self, t: i64) -> (i64, i64, i64, i64, i64, usize) { local(self.clock.offset(t), t) }
    fn evts_date_courte(&self, t: i64) -> String { let (y, m, d, _, _, _) = self.evts_loc(t); format!("{} {d} {y}", MOIS_ABR[(m - 1) as usize]) }
    fn evts_date_longue(&self, t: i64) -> String {
        let (y, m, d, h, mi, wd) = self.evts_loc(t);
        format!("{} {d} {} {y} · {h:02}:{mi:02}", JOURS[wd], MOIS[(m - 1) as usize])
    }
    /// Date relative de la carte : (texte, vert). « En cours », « Commence dans 48 min » ou « jeu. 12 déc. · 20:00 ».
    pub(crate) fn evts_quand(&self, e: &GuildEvent) -> (String, bool) {
        let start = time::parse_iso(&e.scheduled_start_time).unwrap_or(0);
        if e.status == 2 { return ("En cours".into(), true); }
        let d = start - self.clock.now;
        if d > 0 && d < 60 * MIN { return (format!("Commence dans {} min", (d + MIN - 1) / MIN), false); }
        let (_, m, dd, h, mi, wd) = self.evts_loc(start);
        (format!("{} {dd} {} · {h:02}:{mi:02}", JOURS_ABR[wd], MOIS_ABR[(m - 1) as usize]), false)
    }
    /// Tuile de date d'une carte « À suivre » : (jour abrégé, quantième, heure ou « En cours »).
    pub(crate) fn evts_tuile(&self, e: &GuildEvent) -> (String, i64, String) {
        let start = time::parse_iso(&e.scheduled_start_time).unwrap_or(0);
        let (_, _, d, h, mi, wd) = self.evts_loc(start);
        (JOURS_ABR[wd].to_string(), d, if e.status == 2 { "En cours".into() } else { format!("{h} h {mi:02}") })
    }
    fn evts_lieu_texte(&self, e: &GuildEvent) -> Option<(&'static str, String)> {
        if e.entity_type == 3 { return e.lieu().map(|l| ("PinIcon", l.to_string())); }
        let nom = e.channel_id.and_then(|c| self.store.channel(c)).and_then(|c| c.name.clone()).unwrap_or_else(|| "Salon vocal".into());
        Some((if e.entity_type == 1 { "StageIcon" } else { "VoiceNormalIcon" }, nom))
    }

    // ------------------------------------------------------------------ rendu : cartes

    /// Dessine une carte d'événement en (x, y) sur la largeur w ; renvoie sa hauteur.
    fn evt_card(&mut self, c: &Canvas, x: f32, y: f32, w: f32, g: Id, e: &GuildEvent, preview: bool) -> f32 {
        let mut y0 = y + 16.0;
        let pad = 16.0;
        // hauteur : calculée d'abord (dessin du fond après)
        let (quand, vert) = self.evts_quand(e);
        let col_date = self.theme.c(if vert { "status-online" } else { "text-muted" });
        let droite = if preview { 70.0 } else { 108.0 };
        let datep = text::simple(&self.text, &quand, Style::new(15.0, 600, col_date), w - pad * 2.0 - 30.0 - droite, Some(2), TextAlign::Left);
        let row1 = datep.height().max(30.0);
        let lieu = self.evts_lieu_texte(e);
        let cover = e.image.as_ref().filter(|_| !preview).map(|h| format!("{}/guild-events/{}/{}.png?size=512", self.cfg.cdn, e.id.0, h));
        let cover_h = if cover.is_some() { 120.0 } else { 0.0 };
        let mut h = pad + row1 + 8.0 + 24.0 + 10.0 + if lieu.is_some() { 24.0 + 8.0 } else { 0.0 } + if preview { pad - 8.0 } else { 8.0 + 40.0 + pad };
        h += cover_h;
        let r = Rect::from_xywh(x, y, w, h);
        let bg = if preview { self.theme.c("background-base-lowest") } else { self.theme.c("background-surface-high") };
        ui::rrect(c, r, 20.0, bg);
        ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), 20.0, 1.0, Color::from_argb(if preview { 40 } else { 28 }, 255, 255, 255));
        if !preview { self.hits.push((r, Action::Evts(EA::Detail(g, e.id)))); }
        if let Some(u) = cover {
            let cr = Rect::from_xywh(x + 1.0, y + 1.0, w - 2.0, cover_h);
            match self.image_visible(c, cr, &u) {
                Some(img) => { c.save(); c.clip_rrect(skia_safe::RRect::new_rect_radii(cr, &[skia_safe::Point::new(19.0, 19.0), skia_safe::Point::new(19.0, 19.0), skia_safe::Point::new(0.0, 0.0), skia_safe::Point::new(0.0, 0.0)]), None, true); ui::image_rrect(c, &img, cr, 0.0); c.restore(); }
                None => ui::rrect_radii(c, cr, [19.0, 19.0, 0.0, 0.0], self.theme.c("background-mod-subtle")),
            }
            y0 += cover_h;
        }
        // ligne 1 : icône calendrier, date relative, créateur, intéressés
        self.icons.draw(c, "CalendarIcon", x + pad, y0 + (row1 - 22.0) / 2.0, 22.0, self.theme.c("icon-muted"));
        datep.paint(c, (x + pad + 32.0, y0 + (row1 - datep.height()) / 2.0));
        let n = e.user_count.to_string();
        let nst = Style::new(15.0, 600, self.theme.c("text-muted"));
        let (nw, _) = ui::measure(&self.text, &n, nst);
        let pill_w = if preview { 22.0 + nw } else { 38.0 + nw };
        let pr = Rect::from_xywh(x + w - pad - pill_w, y0 + (row1 - 28.0) / 2.0, pill_w, 28.0);
        if !preview { ui::rrect(c, pr, 14.0, self.theme.c("background-mod-normal")); }
        self.icons.draw(c, "GroupIcon", pr.left + if preview { 0.0 } else { 10.0 }, pr.top + 6.0, 16.0, self.theme.c("icon-muted"));
        ui::label_vc(c, &self.text, &n, pr.left + if preview { 22.0 } else { 32.0 }, pr.top, 28.0, nst, nw + 4.0);
        let cu = e.creator.clone().or_else(|| e.creator_id.and_then(|i| self.store.users.get(&i).cloned()));
        if let Some(u) = cu { self.avatar(c, &u, pr.left - 8.0 - 28.0, pr.top, 28.0, false); }
        y0 += row1 + 8.0;
        ui::label_vc(c, &self.text, &e.name, x + pad, y0, 24.0, self.st(18.0, 700, "text-strong"), w - pad * 2.0);
        y0 += 24.0 + 10.0;
        if let Some((ic, txt)) = &lieu {
            self.icons.draw(c, ic, x + pad, y0 + 2.0, 20.0, self.theme.c("icon-muted"));
            ui::label_vc(c, &self.text, txt, x + pad + 28.0, y0, 24.0, self.st(15.0, 500, "text-muted"), w - pad * 2.0 - 28.0);
            y0 += 24.0 + 8.0;
        }
        if !preview {
            y0 += 8.0;
            self.evt_boutons(c, x + pad, y0, w - pad * 2.0, g, e);
        }
        h
    }

    /// Boutons « Intéressé(e) » et partager (40 de haut).
    fn evt_boutons(&mut self, c: &Canvas, x: f32, y: f32, w: f32, g: Id, e: &GuildEvent) {
        let on = e.interesse();
        let br = Rect::from_xywh(x, y, w - 40.0 - 10.0, 40.0);
        ui::rrect(c, br, 12.0, self.theme.c("background-mod-subtle"));
        ui::stroke_rrect(c, br.with_inset((0.5, 0.5)), 12.0, 1.0, Color::from_argb(if on { 60 } else { 28 }, 255, 255, 255));
        let st = Style::new(16.0, 600, self.theme.c("text-strong"));
        let (tw, _) = ui::measure(&self.text, "Intéressé(e)", st);
        let x0 = br.left + (br.width() - tw - 30.0) / 2.0;
        self.icons.draw(c, if on { "CheckmarkLargeIcon" } else { "BellIcon" }, x0, br.top + 10.0, 20.0, self.theme.c(if on { "icon-default" } else { "icon-muted" }));
        ui::label_vc(c, &self.text, "Intéressé(e)", x0 + 28.0, br.top, 40.0, st, tw + 4.0);
        self.hits.push((br, Action::Evts(EA::Rsvp(g, e.id))));
        let sr = Rect::from_xywh(x + w - 40.0, y, 40.0, 40.0);
        ui::rrect(c, sr, 12.0, self.theme.c("background-mod-subtle"));
        ui::stroke_rrect(c, sr.with_inset((0.5, 0.5)), 12.0, 1.0, Color::from_argb(28, 255, 255, 255));
        self.icons.draw(c, "ShareIcon", sr.left + 10.0, sr.top + 10.0, 20.0, self.theme.c("icon-default"));
        self.hits.push((sr, Action::Evts(EA::Share(g, e.id))));
    }

    // ------------------------------------------------------------------ rendu : feuille

    pub(crate) fn draw_evts(&mut self, c: &Canvas) {
        if self.evts.vue.is_some() { self.draw_evts_feuille(c); }
        if self.evts.cr.is_some() { self.draw_evts_creation(c); }
    }

    fn draw_evts_feuille(&mut self, c: &Canvas) {
        let Some(vue) = self.evts.vue else { return };
        let gid = match vue { Vue::Liste(g) | Vue::Detail(g, _) => g };
        let (w, h) = (self.w, self.h);
        let p = self.evts.anim.value.clamp(0.0, 1.0);
        let evs: Vec<GuildEvent> = self.store.events_of(gid).into_iter().cloned().collect();
        let peut = self.evts_peut_creer(gid);
        let sh = match vue { Vue::Liste(_) if evs.is_empty() => h * 0.6, _ => h * 0.875 };
        let top = h - sh * p;
        self.hits.clear();
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb((p * 140.0) as u8, 0, 0, 0));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Evts(EA::Close)));
        let sr = Rect::from_xywh(0.0, top, w, sh + 40.0);
        ui::rrect_radii(c, sr, [24.0, 24.0, 0.0, 0.0], self.theme.c("background-surface-high"));
        self.hits.push((sr, Action::Evts(EA::Neutral)));
        ui::rrect(c, Rect::from_xywh(w / 2.0 - 18.0, top + 8.0, 36.0, 4.0), 2.0, self.theme.c("background-mod-strong"));
        // titre
        let titre = match vue {
            Vue::Detail(..) => "Événement".to_string(),
            _ if evs.len() == 1 => "1 événement".to_string(),
            _ if evs.is_empty() => "Événements".to_string(),
            _ => crate::i18n::tr_avec("{} événements", &[("{}", &evs.len().to_string())]),
        };
        ui::label_centered(c, &self.text, &titre, Rect::from_xywh(60.0, top + 20.0, w - 120.0, 36.0), self.st(19.0, 700, "text-strong"), Some(1));
        if let Vue::Detail(..) = vue {
            self.icons.draw(c, "ArrowLeftIcon", 16.0, top + 26.0, 24.0, self.theme.c("icon-default"));
            self.hits.push((Rect::from_xywh(0.0, top + 14.0, 60.0, 48.0), Action::Evts(EA::BackListe)));
        } else if peut {
            let st = Style::new(18.0, 600, self.theme.c("control-primary-background-default"));
            let (tw, _) = ui::measure(&self.text, "Créer", st);
            ui::label_vc(c, &self.text, "Créer", w - 16.0 - tw, top + 20.0, 36.0, st, tw + 4.0);
            self.hits.push((Rect::from_xywh(w - 16.0 - tw - 16.0, top + 14.0, tw + 32.0, 48.0), Action::Evts(EA::Creer(gid))));
        }
        let zone_top = top + 68.0;
        let zone_bot = h - self.inset_bottom;
        c.save();
        c.clip_rect(Rect::from_ltrb(0.0, zone_top, w, zone_bot), None, true);
        let mut y = zone_top + 4.0 - self.evts.sc.offset;
        let debut = y;
        let cw = w - 32.0;
        match vue {
            Vue::Liste(_) if evs.is_empty() => {
                y += 36.0;
                let t = text::simple(&self.text, "Aucun événement à venir.", self.st(26.0, 800, "text-strong"), cw - 16.0, None, TextAlign::Center);
                t.paint(c, (24.0, y)); y += t.height() + 10.0;
                let t = text::simple(&self.text, "Programme un événement pour n’importe quelle activité prévue sur ton serveur.", self.st(16.0, 500, "text-default"), cw, None, TextAlign::Center);
                t.paint(c, (16.0, y)); y += t.height() + 4.0;
                if peut { y += self.evts_note_roles(c, 16.0, y, cw, TextAlign::Center); }
            }
            Vue::Liste(_) => {
                y += 8.0;
                for e in &evs { let hh = self.evt_card(c, 16.0, y, cw, gid, e, false); y += hh + 12.0; }
                y += 12.0;
            }
            Vue::Detail(_, eid) => {
                match evs.iter().find(|e| e.id == eid).cloned() {
                    Some(e) => y = self.evt_detail(c, y, gid, &e),
                    None => { ui::label_centered(c, &self.text, "Événement introuvable.", Rect::from_xywh(16.0, y + 40.0, cw, 30.0), self.st(16.0, 500, "text-muted"), Some(1)); }
                }
            }
        }
        self.evts.sc.max = (y - debut - (zone_bot - zone_top) + 24.0 + self.inset_bottom).max(0.0);
        c.restore();
    }

    /// « Tu peux autoriser d'autres personnes à créer des événements dans Paramètres du serveur > Rôles. »
    fn evts_note_roles(&mut self, c: &Canvas, x: f32, y: f32, w: f32, align: TextAlign) -> f32 {
        let base = self.st(16.0, 500, "text-default");
        let mut lien = base; lien.weight = 700; lien.color = self.theme.c("text-link");
        let mut ps = text::para_style(align, None);
        ps.set_text_style(&base.to_skia());
        let mut b = skia_safe::textlayout::ParagraphBuilder::new(&ps, &self.text.fc);
        b.push_style(&base.to_skia()); b.add_text("Tu peux autoriser d’autres personnes à créer des événements dans ");
        b.push_style(&lien.to_skia()); b.add_text("Paramètres du serveur > Rôles"); b.pop();
        b.add_text(".");
        let mut p = b.build(); p.layout(w);
        p.paint(c, (x, y));
        p.height()
    }

    fn evt_detail(&mut self, c: &Canvas, mut y: f32, gid: Id, e: &GuildEvent) -> f32 {
        let (w, cw) = (self.w, self.w - 32.0);
        if let Some(h) = e.image.as_ref() {
            let u = format!("{}/guild-events/{}/{}.png?size=512", self.cfg.cdn, e.id.0, h);
            let r = Rect::from_xywh(16.0, y, cw, cw * 0.5);
            match self.image_visible(c, r, &u) { Some(img) => ui::image_rrect(c, &img, r, 16.0), None => ui::rrect(c, r, 16.0, self.theme.c("background-mod-subtle")) }
            y += r.height() + 14.0;
        }
        let (quand, vert) = self.evts_quand(e);
        self.icons.draw(c, "CalendarIcon", 16.0, y + 2.0, 20.0, self.theme.c(if vert { "status-online" } else { "icon-muted" }));
        ui::label_vc(c, &self.text, &quand, 44.0, y, 24.0, self.st(15.0, 700, if vert { "status-online" } else { "text-muted" }), cw - 30.0);
        y += 30.0;
        let t = text::simple(&self.text, &e.name, self.st(24.0, 800, "text-strong"), cw, None, TextAlign::Left);
        t.paint(c, (16.0, y)); y += t.height() + 12.0;
        let start = time::parse_iso(&e.scheduled_start_time).unwrap_or(0);
        let mut lignes: Vec<(&str, String)> = vec![("ClockIcon", self.evts_date_longue(start))];
        if let Some(f) = e.scheduled_end_time.as_deref().and_then(time::parse_iso) { lignes.push(("ClockIcon", format!("Jusqu’au {}", self.evts_date_longue(f)))); }
        if let Some(l) = self.evts_lieu_texte(e) { lignes.push(l); }
        let cu = e.creator.clone().or_else(|| e.creator_id.and_then(|i| self.store.users.get(&i).cloned()));
        if let Some(u) = &cu { lignes.push(("UserIcon", format!("Créé par {}", u.display_name()))); }
        lignes.push(("GroupIcon", match e.user_count { 0 => "Aucun intéressé".to_string(), 1 => "1 intéressé(e)".to_string(), n => crate::i18n::tr_avec("{n} intéressé(e)s", &[("{n}", &n.to_string())]) }));
        for (ic, txt) in lignes {
            self.icons.draw(c, ic, 16.0, y + 3.0, 20.0, self.theme.c("icon-muted"));
            let p = text::simple(&self.text, &txt, self.st(15.0, 500, "text-default"), w - 60.0, None, TextAlign::Left);
            p.paint(c, (44.0, y + 3.0));
            y += p.height().max(22.0) + 8.0;
        }
        y += 6.0;
        self.evt_boutons(c, 16.0, y, cw, gid, e);
        y += 40.0 + 20.0;
        if let Some(d) = e.description.as_deref().filter(|d| !d.trim().is_empty()) {
            ui::label_vc(c, &self.text, "À propos", 16.0, y, 24.0, self.st(16.0, 700, "text-strong"), cw);
            y += 30.0;
            let base = Style::new(15.0, 400, self.theme.c("text-default")).lh(20.0);
            for (bi, blk) in markdown::parse(d).iter().enumerate() {
                let key = e.id.0 ^ (bi as u64 * 7919);
                let (paras, x0): (Vec<Paragraph>, f32) = match blk {
                    markdown::Block::Para(r) | markdown::Block::Heading(_, r) | markdown::Block::Subtext(r) | markdown::Block::List { runs: r, .. } => {
                        if r.iter().all(|x| x.text.trim().is_empty()) { (vec![], 16.0) } else { (vec![self.runs_para(r, base, cw, key)], 16.0) }
                    }
                    markdown::Block::Quote(ib) => (ib.iter().filter_map(|b| if let markdown::Block::Para(r) = b { Some(self.runs_para(r, base, cw - 12.0, key ^ 3)) } else { None }).collect(), 28.0),
                    markdown::Block::Code { text: t, .. } => { let mut s2 = base; s2.mono = true; s2.size = 13.0; (vec![text::simple(&self.text, t, s2, cw, None, TextAlign::Left)], 16.0) }
                };
                for p in paras {
                    if x0 > 16.0 { ui::rrect(c, Rect::from_xywh(16.0, y, 3.0, p.height()), 1.5, self.theme.c("background-mod-strong")); }
                    p.paint(c, (x0, y)); y += p.height() + 4.0;
                }
            }
        }
        y + 8.0
    }

    // ------------------------------------------------------------------ rendu : création

    fn evts_bouton(&mut self, c: &Canvas, r: Rect, label: &str, actif: bool, a: EA) {
        let (bg, fg) = (self.theme.c("control-primary-background-default"), self.theme.c("control-primary-text-default"));
        ui::rrect(c, r, 16.0, if actif { bg } else { ui::alpha(bg, 0.45) });
        ui::label_centered(c, &self.text, label, r, Style::new(17.0, 600, if actif { fg } else { ui::alpha(fg, 0.55) }), Some(1));
        if actif { self.hits.push((r, Action::Evts(a))); }
    }

    fn evts_etiquette(&mut self, c: &Canvas, x: f32, y: f32, w: f32, s: &str) -> f32 {
        let p = text::simple(&self.text, s, self.st(16.0, 700, "text-muted"), w, None, TextAlign::Left);
        p.paint(c, (x, y)); p.height() + 8.0
    }

    /// Champ de saisie contour (sujet, lieu) ou rempli (dates) ; `a` : action au toucher.
    fn evts_champ(&mut self, c: &Canvas, r: Rect, texte: &str, vide: &str, rempli: bool, focus: Option<Focus>, chevron: bool, a: EA) {
        ui::rrect(c, r, 14.0, if rempli { self.theme.c("background-surface-high") } else { Color::TRANSPARENT });
        let focused = focus.is_some() && self.focus == focus.unwrap();
        let border = if focused { self.theme.c("text-link") } else { Color::from_argb(if rempli { 18 } else { 50 }, 255, 255, 255) };
        ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), 14.0, 1.0, border);
        let maxw = r.width() - 32.0 - if chevron { 28.0 } else { 0.0 };
        let tw = if texte.is_empty() { ui::label_vc(c, &self.text, vide, r.left + 16.0, r.top, r.height(), self.st(17.0, 500, "input-placeholder-text-default"), maxw); 0.0 }
            else { ui::label_vc(c, &self.text, texte, r.left + 16.0, r.top, r.height(), self.st(17.0, 500, "text-strong"), maxw) };
        if focused && self.blink_on() { ui::fill(c, Rect::from_xywh(r.left + 16.0 + tw + 1.0, r.top + (r.height() - 22.0) / 2.0, 1.5, 22.0), self.theme.c("text-default")); }
        if chevron { self.icons.draw(c, "ChevronSmallDownIcon", r.right - 36.0, r.top + (r.height() - 24.0) / 2.0, 24.0, self.theme.c("icon-default")); }
        self.hits.push((r, Action::Evts(a)));
    }

    fn evts_radio(&self, c: &Canvas, cx: f32, cy: f32, on: bool, fond: Color) {
        if on { ui::circle(c, cx, cy, 12.0, self.theme.c("control-primary-background-default")); ui::circle(c, cx, cy, 4.5, Color::WHITE); }
        else { ui::circle(c, cx, cy, 12.0, self.theme.c("interactive-text-default")); ui::circle(c, cx, cy, 10.5, fond); }
    }

    fn draw_evts_creation(&mut self, c: &Canvas) {
        let Some((guild, etape, vocal, salon, lieu, nom, desc, debut, fin, pick, busy, erreur)) = self.evts.cr.as_ref().map(|k| (k.guild, k.etape, k.vocal, k.salon, k.lieu.clone(), k.nom.clone(), k.desc.clone(), k.debut, k.fin, k.pick, k.busy, k.erreur.clone())) else { return };
        let (w, h) = (self.w, self.h);
        let v = self.evts.cr_anim.value.clamp(0.0, 1.0);
        let top = self.inset_top;
        self.hits.clear();
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb((v * 90.0) as u8, 0, 0, 0));
        c.save();
        c.translate((0.0, h * (1.0 - v)));
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), self.theme.c("background-base-lowest"));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Evts(EA::Neutral)));
        let kb = self.keyboard;
        let bottom = if kb > 0.0 { h - kb } else { h - self.inset_bottom };
        let zone_bas = bottom - 72.0;
        let zone_haut = top + 56.0;
        let cw = w - 32.0;
        let fond_carte = self.theme.c("background-surface-high");
        c.save();
        c.clip_rect(Rect::from_ltrb(0.0, zone_haut, w, zone_bas), None, true);
        let mut y = zone_haut + 4.0 - self.evts.cr_sc.offset;
        let debut_y = y;
        let titre = |s: &App, t: &str, c: &Canvas, y: f32| -> f32 { let p = text::simple(&s.text, t, s.st(28.0, 800, "text-strong"), cw, None, TextAlign::Left); p.paint(c, (16.0, y)); p.height() };
        match etape {
            1 => {
                y += titre(self, "Où se trouve ton événement ?", c, y) + 10.0;
                let p = text::simple(&self.text, "Ainsi, personne ne se perd en chemin.", self.st(17.0, 500, "text-default"), cw, None, TextAlign::Center);
                p.paint(c, (16.0, y)); y += p.height() + 22.0;
                let opts = [(true, "VoiceNormalIcon", "Salon vocal", "Rejoins tes ami(e)s en vocal, vidéo, partage d’écran et Go Live."), (false, "PinIcon", "Ailleurs", "Salon textuel, lien externe ou en personne.")];
                let mut hs = vec![];
                for (_, _, t, d) in opts {
                    let pt = text::simple(&self.text, d, self.st(15.0, 500, "text-muted"), cw - 56.0 - 52.0, None, TextAlign::Left);
                    hs.push((pt, 14.0 + 26.0 + 2.0, t));
                }
                let total: f32 = hs.iter().map(|(p, hh, _)| p.height() + hh + 14.0).sum();
                let cr = Rect::from_xywh(16.0, y, cw, total);
                ui::rrect(c, cr, 20.0, fond_carte);
                let mut yy = y;
                for (k, (pt, hh, t)) in hs.into_iter().enumerate() {
                    let rh = pt.height() + hh + 14.0;
                    let (val, ic, _, _) = opts[k];
                    if k > 0 { ui::fill(c, Rect::from_xywh(cr.left + 56.0, yy, cw - 56.0, 0.8), self.theme.c("background-mod-subtle")); }
                    self.icons.draw(c, ic, cr.left + 16.0, yy + rh / 2.0 - 13.0, 26.0, self.theme.c("icon-muted"));
                    ui::label_vc(c, &self.text, t, cr.left + 56.0, yy + 12.0, 28.0, self.st(20.0, 600, "text-strong"), cw - 56.0 - 52.0);
                    pt.paint(c, (cr.left + 56.0, yy + 42.0));
                    self.evts_radio(c, cr.right - 32.0, yy + rh / 2.0, vocal == Some(val), fond_carte);
                    self.hits.push((Rect::from_xywh(cr.left, yy, cw, rh), Action::Evts(EA::CrLieu(val))));
                    yy += rh;
                }
                y += total + 20.0;
                match vocal {
                    Some(true) => {
                        y += self.evts_etiquette(c, 16.0, y, cw, "Sélectionne un salon");
                        let nom_salon = salon.and_then(|s| self.store.channel(s)).and_then(|c| c.name.clone()).unwrap_or_default();
                        self.evts_champ(c, Rect::from_xywh(16.0, y, cw, 48.0), &nom_salon, "Sélectionne un salon", false, None, true, EA::CrPick(Pick::Salon));
                        y += 48.0 + 24.0;
                    }
                    Some(false) => {
                        y += self.evts_etiquette(c, 16.0, y, cw, "Saisis un emplacement");
                        self.evts_champ(c, Rect::from_xywh(16.0, y, cw, 48.0), &lieu, "Ajouter un lieu, un lien ou autre.", false, Some(Focus::EvtLieu), false, EA::CrFocus(Focus::EvtLieu));
                        y += 48.0 + 24.0;
                    }
                    None => {}
                }
                y += self.evts_note_roles(c, 16.0, y, cw, TextAlign::Left);
            }
            2 => {
                y += titre(self, "C’est quoi, ton événement ?", c, y) + 10.0;
                let p = text::simple(&self.text, "Décris en détail ton événement.", self.st(17.0, 500, "text-default"), cw, None, TextAlign::Center);
                p.paint(c, (16.0, y)); y += p.height() + 22.0;
                y += self.evts_etiquette(c, 16.0, y, cw, "Sujet de l’événement");
                self.evts_champ(c, Rect::from_xywh(16.0, y, cw, 48.0), &nom, "En quoi consiste ton événement ?", false, Some(Focus::EvtNom), false, EA::CrFocus(Focus::EvtNom));
                y += 48.0 + 18.0;
                let ext = vocal == Some(false);
                let lignes: Vec<(&str, i64, Pick, &str, Pick)> = if ext {
                    vec![("Date de début", debut, Pick::DateDebut, "Heure de début", Pick::HeureDebut), ("Date de fin", fin, Pick::DateFin, "Heure de fin", Pick::HeureFin)]
                } else { vec![("Date de début", debut, Pick::DateDebut, "Heure de début", Pick::HeureDebut)] };
                let (wl, wr) = (cw * 0.62, cw * 0.32);
                for (l1, t, p1, l2, p2) in lignes {
                    let a = text::simple(&self.text, l1, self.st(16.0, 700, "text-muted"), wl, None, TextAlign::Left);
                    let b = text::simple(&self.text, l2, self.st(16.0, 700, "text-muted"), wr, None, TextAlign::Left);
                    a.paint(c, (16.0, y)); b.paint(c, (w - 16.0 - wr, y));
                    let (ya, yb) = (y + a.height() + 8.0, y + b.height() + 8.0);
                    let ds = self.evts_date_courte(t); let hs = self.clock.hm(t);
                    self.evts_champ(c, Rect::from_xywh(16.0, ya, wl, 48.0), &ds, "", true, None, false, EA::CrPick(p1));
                    self.evts_champ(c, Rect::from_xywh(w - 16.0 - wr, yb, wr, 48.0), &hs, "", true, None, false, EA::CrPick(p2));
                    y = ya.max(yb) + 48.0 + 18.0;
                }
                y += self.evts_etiquette(c, 16.0, y, cw, "Fréquence de l’événement");
                self.evts_champ(c, Rect::from_xywh(16.0, y, cw, 48.0), "Ne recommence pas", "", true, None, true, EA::CrPick(Pick::Freq));
                y += 48.0 + 18.0;
                y += self.evts_etiquette(c, 16.0, y, cw, "Description");
                let dr = Rect::from_xywh(16.0, y, cw, 128.0);
                ui::stroke_rrect(c, dr.with_inset((0.5, 0.5)), 14.0, 1.0, if self.focus == Focus::EvtDesc { self.theme.c("text-link") } else { Color::from_argb(50, 255, 255, 255) });
                if desc.is_empty() {
                    let p = text::simple(&self.text, "Donne un peu plus de détails sur ton événement. La syntaxe Markdown, les retours à la ligne et les liens sont pris en charge.", self.st(16.0, 500, "input-placeholder-text-default"), cw - 32.0, Some(4), TextAlign::Left);
                    p.paint(c, (dr.left + 16.0, dr.top + 12.0));
                } else {
                    let p = text::simple(&self.text, &desc, self.st(16.0, 500, "text-strong"), cw - 32.0, Some(4), TextAlign::Left);
                    p.paint(c, (dr.left + 16.0, dr.top + 12.0));
                }
                let reste = DESC_MAX.saturating_sub(desc.chars().count()).to_string();
                let rst = self.st(14.0, 600, "text-muted");
                let (rw, _) = ui::measure(&self.text, &reste, rst);
                ui::label(c, &self.text, &reste, dr.right - 16.0 - rw, dr.bottom - 28.0, rst, rw + 4.0);
                self.hits.push((dr, Action::Evts(EA::CrFocus(Focus::EvtDesc))));
                y += 128.0 + 12.0;
            }
            _ => {
                // aperçu : carte, titre, explication
                y += 80.0;
                let me = self.store.me.clone();
                let salon_nom = salon.filter(|_| vocal == Some(true));
                let e = GuildEvent { id: Id(0), guild_id: Some(guild), name: nom.trim().to_string(), scheduled_start_time: iso_ms(debut),
                    status: 1, entity_type: if salon_nom.is_some() { 2 } else { 3 }, channel_id: salon_nom,
                    entity_metadata: Some(EventMeta { location: Some(lieu.clone()) }), creator: me, ..Default::default() };
                let hh = self.evt_card(c, 16.0, y, cw, guild, &e, true);
                y += hh + 56.0;
                y += titre(self, "Voici un aperçu de ton événement.", c, y) + 12.0;
                let p = text::simple(&self.text, "Cet événement commencera automatiquement lorsqu’il sera l’heure.", self.st(17.0, 500, "text-default"), cw, None, TextAlign::Center);
                p.paint(c, (16.0, y)); y += p.height();
            }
        }
        self.evts.cr_sc.max = (y - debut_y - (zone_bas - zone_haut) + 12.0).max(0.0);
        c.restore();
        // barre du bas
        let br = Rect::from_xywh(16.0, zone_bas + 8.0, cw, 54.0);
        if let Some(e) = &erreur {
            let p = text::simple(&self.text, e, self.st(14.0, 500, "text-feedback-critical"), cw, Some(2), TextAlign::Center);
            p.paint(c, (16.0, zone_bas - p.height() - 6.0));
        }
        match etape {
            1 => { let ok = match vocal { Some(true) => salon.is_some(), Some(false) => !lieu.trim().is_empty(), None => false }; self.evts_bouton(c, br, "Suivant", ok, EA::CrNext); }
            2 => self.evts_bouton(c, br, "Suivant", !nom.trim().is_empty(), EA::CrNext),
            _ => self.evts_bouton(c, br, if busy { "Création…" } else { "Créer un événement" }, !busy, EA::CrCreate),
        }
        // en-tête
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, zone_haut), self.theme.c("background-base-lowest"));
        ui::label_centered(c, &self.text, &format!("Étape {etape} sur 3"), Rect::from_xywh(60.0, top, w - 120.0, 56.0), self.st(19.0, 500, "text-strong"), Some(1));
        if etape > 1 {
            self.icons.draw(c, "ArrowLeftIcon", 16.0, top + 16.0, 24.0, self.theme.c("icon-default"));
            self.hits.push((Rect::from_xywh(0.0, top, 60.0, 56.0), Action::Evts(EA::CrBack)));
        }
        self.icons.draw(c, "XLargeIcon", w - 16.0 - 24.0, top + 16.0, 24.0, self.theme.c("icon-default"));
        self.hits.push((Rect::from_xywh(w - 64.0, top, 64.0, 56.0), Action::Evts(EA::CrClose)));
        if let Some(p) = pick { self.draw_evts_pick(c, p, debut, fin, salon, guild); }
        c.restore();
    }

    /// Feuille de sélection (salon, date, heure, fréquence) au-dessus de la création.
    fn draw_evts_pick(&mut self, c: &Canvas, pick: Pick, debut: i64, fin: i64, salon: Option<Id>, guild: Id) {
        let (w, h) = (self.w, self.h);
        let cw = w - 32.0;
        let fond = self.theme.c("background-surface-high");
        // contenu
        enum Ligne { Salon(Id, String, bool), Freq(String, bool, bool) }
        let mut lignes: Vec<Ligne> = vec![];
        let (titre, ajust): (String, Option<(i64, String, [(i64, &str); 4])>) = match pick {
            Pick::Salon => {
                if let Some(g) = self.store.guild(guild) {
                    let mut vs: Vec<&Channel> = g.channels.iter().filter(|x| matches!(x.kind, ChannelType::GuildVoice | ChannelType::GuildStageVoice) && self.store.visible(x)).collect();
                    vs.sort_by_key(|x| x.position);
                    for x in vs.into_iter().take(9) { lignes.push(Ligne::Salon(x.id, x.name.clone().unwrap_or_default(), Some(x.id) == salon)); }
                }
                ("Sélectionne un salon".into(), None)
            }
            Pick::DateDebut | Pick::DateFin => {
                let t = if pick == Pick::DateDebut { debut } else { fin };
                (if pick == Pick::DateDebut { "Date de début" } else { "Date de fin" }.into(), Some((t, self.evts_date_courte(t), [(-7 * 1440, "−1 sem."), (-1440, "−1 jour"), (1440, "+1 jour"), (7 * 1440, "+1 sem.")])))
            }
            Pick::HeureDebut | Pick::HeureFin => {
                let t = if pick == Pick::HeureDebut { debut } else { fin };
                (if pick == Pick::HeureDebut { "Heure de début" } else { "Heure de fin" }.into(), Some((t, self.clock.hm(t), [(-60, "−1 h"), (-15, "−15 min"), (15, "+15 min"), (60, "+1 h")])))
            }
            Pick::Freq => {
                let (_, m, d, _, _, wd) = self.evts_loc(debut);
                let j = JOURS[wd];
                let opts = [("Ne recommence pas".to_string(), true), (format!("Toutes les semaines, le {j}"), false), (format!("Un {j} sur deux"), false),
                    (format!("Tous les mois, le premier {j} du mois"), false), (format!("Tous les ans, le {d:02} {}", MOIS_ABR[(m - 1) as usize]), false), ("Tous les jours".into(), false),
                    ("Tous les jours de la semaine (du lundi au vendredi)".into(), false)];
                for (t, on) in opts { lignes.push(Ligne::Freq(t, on, !on)); }
                ("Fréquence de l’événement".into(), None)
            }
        };
        let rh = 56.0;
        let hl: Vec<f32> = lignes.iter().map(|l| match l {
            Ligne::Freq(t, ..) => (text::simple(&self.text, t, self.st(16.0, 500, "text-strong"), cw - 32.0 - 90.0, None, TextAlign::Left).height() + 24.0).max(rh),
            _ => rh }).collect();
        let corps_h = match &ajust { Some(_) => 150.0, None => hl.iter().sum::<f32>() + 12.0 };
        let sh = (24.0 + 40.0 + corps_h + 24.0).min(h * 0.8) + self.inset_bottom;
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb(140, 0, 0, 0));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Evts(EA::CrPickClose)));
        let top = h - sh;
        let sr = Rect::from_xywh(0.0, top, w, sh + 40.0);
        ui::rrect_radii(c, sr, [24.0, 24.0, 0.0, 0.0], fond);
        self.hits.push((sr, Action::Evts(EA::Neutral)));
        ui::rrect(c, Rect::from_xywh(w / 2.0 - 18.0, top + 8.0, 36.0, 4.0), 2.0, self.theme.c("background-mod-strong"));
        ui::label_centered(c, &self.text, &titre, Rect::from_xywh(16.0, top + 20.0, cw, 36.0), self.st(20.0, 700, "text-strong"), Some(1));
        let mut y = top + 68.0;
        if let Some((_, valeur, boutons)) = ajust {
            ui::label_centered(c, &self.text, &valeur, Rect::from_xywh(16.0, y, cw, 44.0), self.st(30.0, 800, "text-strong"), Some(1));
            y += 62.0;
            let bw = (cw - 3.0 * 8.0) / 4.0;
            for (k, (m, lib)) in boutons.into_iter().enumerate() {
                let r = Rect::from_xywh(16.0 + k as f32 * (bw + 8.0), y, bw, 44.0);
                ui::rrect(c, r, 14.0, self.theme.c("background-mod-normal"));
                ui::label_centered(c, &self.text, lib, r, self.st(14.0, 600, "text-strong"), Some(1));
                self.hits.push((r, Action::Evts(EA::CrAdj(m))));
            }
            return;
        }
        let gr = Rect::from_xywh(16.0, y, cw, hl.iter().sum::<f32>());
        ui::rrect(c, gr, 16.0, self.theme.c("background-mod-subtle"));
        let mut ycur = gr.top;
        for (k, l) in lignes.into_iter().enumerate() {
            let rh = hl[k];
            let rr = Rect::from_xywh(gr.left, ycur, gr.width(), rh);
            ycur += rh;
            if k > 0 { ui::fill(c, Rect::from_xywh(rr.left + 16.0, rr.top, rr.width() - 16.0, 0.6), self.theme.c("background-mod-subtle")); }
            match l {
                Ligne::Salon(id, nom, on) => {
                    self.icons.draw(c, "VoiceNormalIcon", rr.left + 16.0, rr.top + 16.0, 24.0, self.theme.c("icon-muted"));
                    ui::label_vc(c, &self.text, &nom, rr.left + 52.0, rr.top, rh, self.st(17.0, 500, "text-strong"), rr.width() - 52.0 - 52.0);
                    self.evts_radio(c, rr.right - 28.0, rr.top + rh / 2.0, on, fond);
                    self.hits.push((rr, Action::Evts(EA::CrSalon(id))));
                }
                Ligne::Freq(t, on, bientot) => {
                    let pt = text::simple(&self.text, &t, self.st(16.0, 500, if bientot { "text-muted" } else { "text-strong" }), rr.width() - 32.0 - 90.0, None, TextAlign::Left);
                    pt.paint(c, (rr.left + 16.0, rr.top + (rh - pt.height()) / 2.0));
                    if bientot {
                        let st = self.st(12.0, 600, "text-muted");
                        let (tw, _) = ui::measure(&self.text, "Bientôt", st);
                        let tag = Rect::from_xywh(rr.right - tw - 36.0, rr.top + (rh - 22.0) / 2.0, tw + 20.0, 22.0);
                        ui::rrect(c, tag, 11.0, self.theme.c("background-mod-subtle"));
                        ui::label_centered(c, &self.text, "Bientôt", tag, st, Some(1));
                    } else { self.evts_radio(c, rr.right - 28.0, rr.top + rh / 2.0, on, fond); }
                }
            }
        }
    }

    // ------------------------------------------------------------------ captures

    /// Étapes : `evts` (liste du serveur sélectionné), `evts:detail`, `evts:vide`, `evts:creer`, `evts:creer:<1|2|3>[:vocal|ext]`, `evts:pick:<salon|date|heure|freq>`, `evts:nom:<texte>`.
    pub fn evts_test_step(&mut self, s: &str) -> bool {
        let p: Vec<&str> = s.splitn(4, ':').collect();
        if p[0] != "evts" { return false; }
        let g = self.sel_guild.or(self.store.guilds.first().map(|g| g.id));
        let Some(g) = g else { return true };
        match p.as_slice() {
            ["evts"] => { self.evts_act(EA::Open(g)); self.evts.anim.value = 1.0; }
            // capture « À suivre » : événement local fictif (aucune requête)
            ["evts", "demo"] => {
                let debut = iso_ms(self.clock.now + 2 * 86_400_000);
                self.store.apply(phx_core::Event::Dispatch { t: "GUILD_SCHEDULED_EVENT_CREATE".into(), d: serde_json::json!({
                    "id": "4242", "guild_id": g.0.to_string(), "name": "Sortie vélo au lac", "scheduled_start_time": debut,
                    "status": 1, "entity_type": 3, "entity_metadata": { "location": "Parking du lac" }, "user_count": 6 }) });
            }
            ["evts", "vide"] => { if let Some(v) = self.store.guilds.last().map(|g| g.id) { self.evts_act(EA::Open(v)); self.evts.anim.value = 1.0; } }
            ["evts", "detail"] => {
                if let Some(e) = self.store.events_of(g).get(1).map(|e| e.id) { self.evts_act(EA::Open(g)); self.evts_act(EA::Detail(g, e)); self.evts.anim.value = 1.0; }
            }
            ["evts", "creer", rest @ ..] => {
                self.evts_act(EA::Creer(g));
                self.evts.cr_anim.value = 1.0;
                let etape: u8 = rest.first().and_then(|x| x.parse().ok()).unwrap_or(1);
                let ext = rest.get(1) == Some(&"ext");
                if let Some(cr) = self.evts.cr.as_mut() {
                    cr.etape = etape;
                    if etape >= 2 || rest.get(1).is_some() {
                        cr.vocal = Some(!ext);
                        if ext { cr.lieu = "Chez Clem, 12 rue des Lilas".into(); }
                        else { cr.salon = self.store.guild(g).and_then(|x| x.channels.iter().find(|c| c.kind == ChannelType::GuildVoice).map(|c| c.id)); }
                    }
                    if etape >= 3 { cr.nom = "Kekz".into(); }
                }
            }
            ["evts", "nom", n] => { if let Some(cr) = self.evts.cr.as_mut() { cr.nom = n.to_string(); } }
            ["evts", "pick", k] => {
                let pk = match *k { "salon" => Pick::Salon, "date" => Pick::DateDebut, "heure" => Pick::HeureDebut, _ => Pick::Freq };
                if let Some(cr) = self.evts.cr.as_mut() { cr.pick = Some(pk); }
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date_locale_et_semaine() {
        // jeudi 3 décembre 2026, 15:32 locale (UTC+1)
        let (y, m, d, h, mi, wd) = local(60, 1_796_308_320_000);
        assert_eq!((y, m, d, h, mi, wd), (2026, 12, 3, 15, 32, 4));
    }
    #[test]
    fn iso_utc() { assert_eq!(iso_ms(1_796_308_320_000), "2026-12-03T14:32:00.000000+00:00"); }
    #[test]
    fn corps_vocal_et_externe() {
        let v = corps_creation("Soirée", "", 1_796_308_320_000, None, Some(Id(7)), None);
        assert_eq!(v["entity_type"], 2); assert_eq!(v["channel_id"], "7"); assert_eq!(v["privacy_level"], 2);
        assert!(v.get("description").is_none() && v.get("scheduled_end_time").is_none() && v.get("entity_metadata").is_none());
        let e = corps_creation("Tournoi", "Règles", 1_796_308_320_000, Some(1_796_311_920_000), None, Some("Chez moi"));
        assert_eq!(e["entity_type"], 3); assert_eq!(e["entity_metadata"]["location"], "Chez moi");
        assert_eq!(e["scheduled_end_time"], "2026-12-03T15:32:00.000000+00:00"); assert!(e.get("channel_id").is_none());
    }
}
