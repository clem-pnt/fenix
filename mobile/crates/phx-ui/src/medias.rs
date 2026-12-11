//! Panneau « + » du compositeur comme l'officiel : grille de médias et rangée Photos / Sondage / Fil /
//! Applications / Fichiers (le panneau se dessine dans attach.rs), puis les écrans qu'il ouvre :
//! - « Créer le sondage » (`POST /channels/{id}/messages` avec `poll`, durée en heures) ;
//! - « Nouveau fil » (`POST /channels/{id}/threads` type 11 / 12, puis le premier message dans le fil) ;
//! - feuille « Rechercher des applications… » (données de commandes slash déjà chargées) ;
//! - feuille « Programmer un message » (appui long sur Envoyer) : endpoint inconnu, réponse « Bientôt », aucune requête.
//! Ce module porte aussi l'état de sélection des sondages dans le salon (réponses cochées, résultats affichés).
use super::*;
use super::friends::Touch;
use super::slash::Choix;

/// Durées proposées (heures, libellé) : valeurs de `poll.duration` de l'API.
pub(crate) const DUREES: [(u32, &str); 7] = [(1, "1 heure"), (4, "4 heures"), (8, "8 heures"), (24, "24 heures"), (72, "3 jours"), (168, "1 semaine"), (336, "2 semaines")];
const DUREE_DEFAUT: usize = 3;
const REP_MIN: usize = 2;
const REP_MAX: usize = 10;
const Q_MAX: usize = 300;
const REP_TXT_MAX: usize = 55;
const NOM_MAX: usize = 100;
const HDR: f32 = 56.0;
const PROGRAMMER: [&str; 4] = ["Aujourd'hui à 9 h 00", "Aujourd'hui à 13 h 00", "Lundi à 9 h 00", "Personnalisé…"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Ecran { Sondage, Fil }
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Feuille { Duree, Programmer, Applications }

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum MA {
    Neutral, Close, OpenPoll, OpenThread, OpenApps, Post,
    FocusQuestion, FocusRep(usize), DelRep(usize), AddRep, Duree, SetDuree(usize), Multi,
    Programmer, FeuilleClose, Soon, Prive, FocusNom, FocusMsg, SendThread, FocusFiltre,
    /// Commande de l'index slash choisie dans la feuille Applications.
    Cmd(serde_json::Value), App,
    /// Sondage du salon : case cochée, bouton « Voter », résultats affichés ou masqués.
    Select { ch: Id, msg: Id, answer: u32 }, Vote { ch: Id, msg: Id }, Results(Id),
}

pub(crate) struct Medias {
    ecran: Option<Ecran>,
    anim: Spring,
    feuille: Option<Feuille>,
    canal: Option<Id>,
    question: String,
    reponses: Vec<String>,
    duree: usize,
    multi: bool,
    nom: String,
    prive: bool,
    message: String,
    filtre: String,
    note: Option<String>,
    busy: bool,
    erreur: Option<String>,
    /// Sondages du salon : réponses cochées (avant « Voter ») et sondages dont les résultats sont affichés.
    pub(crate) sel: HashMap<Id, Vec<u32>>,
    pub(crate) resultats: std::collections::HashSet<Id>,
    sc: Scroll,
    touch: Option<Touch>,
    /// Zone du bouton Envoyer (appui long : programmer), mise à jour par le compositeur.
    pub(crate) send_rect: Option<Rect>,
}
impl Default for Medias {
    fn default() -> Self {
        Medias { ecran: None, anim: Spring::new(0.0), feuille: None, canal: None, question: String::new(), reponses: vec![String::new(); REP_MIN], duree: DUREE_DEFAUT,
            multi: false, nom: String::new(), prive: false, message: String::new(), filtre: String::new(), note: None, busy: false, erreur: None,
            sel: HashMap::new(), resultats: Default::default(), sc: Scroll::default(), touch: None, send_rect: None }
    }
}

/// Réponses à envoyer : texte rogné, vides ignorées (sans emoji : le sélecteur d'emoji des réponses n'est pas branché).
pub(crate) fn reponses_valides(r: &[String]) -> Vec<(String, Option<String>)> {
    r.iter().map(|t| t.trim()).filter(|t| !t.is_empty()).map(|t| (t.chars().take(REP_TXT_MAX).collect(), None)).collect()
}

/// Nouvelle sélection après un toucher sur une réponse (une seule en choix unique, bascule en choix multiple).
pub(crate) fn basculer(sel: &[u32], answer: u32, multi: bool) -> Vec<u32> {
    if !multi { return vec![answer]; }
    if sel.contains(&answer) { sel.iter().copied().filter(|a| *a != answer).collect() } else { let mut v = sel.to_vec(); v.push(answer); v.sort(); v }
}

fn white(a: f32) -> Color { Color::from_argb((a * 255.0).round() as u8, 255, 255, 255) }
/// Accent du client officiel (bleu-violet) pour les liens et contours actifs.
pub(crate) fn accent(app: &App) -> Color { let b = app.theme.c("background-brand"); Color::from_rgb(((b.r() as u16 + 255 * 18 / 100) as u8).max(b.r()), ((b.g() as u16 + 255 * 18 / 100) as u8).max(b.g()), 245) }
const GRIS_BORD: Color = Color::from_argb(255, 42, 42, 44);
const PANNEAU: Color = Color::from_argb(255, 13, 13, 13);
const PANNEAU_BTN: Color = Color::from_argb(255, 20, 20, 20);
const FEUILLE: Color = Color::from_argb(255, 11, 10, 15);
const FEUILLE_CARTE: Color = Color::from_argb(255, 21, 20, 25);
const FEUILLE_SEP: Color = Color::from_argb(255, 36, 35, 41);
fn tronquer(s: &mut String, max: usize) { if let Some((fin, _)) = s.char_indices().nth(max) { s.truncate(fin); } }

impl App {
    pub(crate) fn medias_visible(&self) -> bool { self.medias.ecran.is_some() || self.medias.feuille.is_some() }
    pub(crate) fn medias_open(&self) -> bool { (self.medias.ecran.is_some() && self.medias.anim.target > 0.5) || self.medias.feuille.is_some() }
    pub(crate) fn medias_est_focus(f: Focus) -> bool { matches!(f, Focus::MedQuestion | Focus::MedRep(_) | Focus::MedNom | Focus::MedMsg | Focus::MedFiltre) }

    /// Champ texte actif d'un écran de ce module.
    pub(crate) fn medias_texte(&mut self) -> Option<&mut String> {
        match self.focus {
            Focus::MedQuestion => Some(&mut self.medias.question),
            Focus::MedRep(i) => self.medias.reponses.get_mut(i),
            Focus::MedNom => Some(&mut self.medias.nom),
            Focus::MedMsg => Some(&mut self.medias.message),
            Focus::MedFiltre => Some(&mut self.medias.filtre),
            _ => None,
        }
    }
    pub(crate) fn medias_texte_lire(&self) -> Option<String> {
        match self.focus {
            Focus::MedQuestion => Some(self.medias.question.clone()),
            Focus::MedRep(i) => self.medias.reponses.get(i).cloned(),
            Focus::MedNom => Some(self.medias.nom.clone()),
            Focus::MedMsg => Some(self.medias.message.clone()),
            Focus::MedFiltre => Some(self.medias.filtre.clone()),
            _ => None,
        }
    }
    pub(crate) fn medias_limiter(&mut self) {
        let max = match self.focus { Focus::MedQuestion => Q_MAX, Focus::MedRep(_) => REP_TXT_MAX, Focus::MedNom => NOM_MAX, _ => return };
        if let Some(t) = self.medias_texte() { tronquer(t, max); }
    }

    pub(crate) fn medias_step(&mut self, dt: f32) -> bool {
        let mut a = self.medias.anim.step(dt);
        a |= self.medias.sc.step(dt);
        if self.medias.anim.value == 0.0 && self.medias.anim.target == 0.0 && self.medias.ecran.is_some() {
            let (sel, res, sr) = (std::mem::take(&mut self.medias.sel), std::mem::take(&mut self.medias.resultats), self.medias.send_rect);
            self.medias = Medias::default();
            self.medias.sel = sel; self.medias.resultats = res; self.medias.send_rect = sr;
        }
        // appui long sur Envoyer : feuille « Programmer un message »
        if let (Some(r), Some(p)) = (self.medias.send_rect, self.ptr.as_ref()) {
            if self.chat.is_some() && !self.medias_visible() && !p.moved && !self.ux.long_fired && (p.sx >= r.left && p.sx < r.right && p.sy >= r.top && p.sy < r.bottom) {
                if p.t.elapsed().as_millis() >= 450 {
                    self.ux.long_fired = true;
                    self.medias.feuille = Some(Feuille::Programmer); self.medias.note = None;
                    a = true;
                } else { a = true; }
            }
        }
        a
    }
    pub(crate) fn medias_settle(&mut self) {
        let s = &mut self.medias.anim; s.value = s.target; s.vel = 0.0;
        if s.target == 0.0 && self.medias.ecran.is_some() {
            let (sel, res) = (std::mem::take(&mut self.medias.sel), std::mem::take(&mut self.medias.resultats));
            self.medias = Medias::default(); self.medias.sel = sel; self.medias.resultats = res;
        }
    }

    pub(crate) fn medias_back(&mut self) -> bool {
        if self.medias.feuille.is_some() { self.medias_fermer_feuille(); return true; }
        if !self.medias_open() { return false; }
        self.medias_act(MA::Close);
        true
    }
    fn medias_fermer_feuille(&mut self) {
        self.medias.feuille = None; self.medias.note = None;
        if matches!(self.focus, Focus::MedFiltre) { self.focus = Focus::None; }
    }

    pub(crate) fn medias_event_sondage(&mut self, r: Result<Box<Message>, String>) {
        if self.medias.ecran != Some(Ecran::Sondage) { if let Ok(m) = r { self.store.insert_message(*m); } return; }
        self.medias.busy = false;
        match r {
            Ok(m) => { self.store.insert_message(*m); self.medias.anim.target = 0.0; self.sc_chat.offset = 0.0; self.sc_chat.vel = 0.0; }
            Err(e) => self.medias.erreur = Some(e),
        }
    }
    pub(crate) fn medias_event_fil(&mut self, r: Result<(Box<Channel>, Option<Box<Message>>), String>) {
        self.medias.busy = false;
        match r {
            Ok((ch, msg)) => {
                let id = ch.id;
                self.store.upsert_thread(*ch);
                if let Some(m) = msg { self.store.insert_message(*m); }
                self.medias.anim.target = 0.0; self.focus = Focus::None;
                self.medias_settle();
                self.act(Action::Ct(pins::CtAction::OpenThread(id)));
            }
            Err(e) => self.medias.erreur = Some(e),
        }
    }

    pub(crate) fn medias_act(&mut self, a: MA) {
        match a {
            MA::Neutral => {}
            MA::OpenPoll | MA::OpenThread => {
                let Some(ch) = self.chat else { return };
                self.attach_act(attach::AttachAction::Close);
                let (sel, res, sr) = (std::mem::take(&mut self.medias.sel), std::mem::take(&mut self.medias.resultats), self.medias.send_rect);
                self.medias = Medias::default(); self.medias.sel = sel; self.medias.resultats = res; self.medias.send_rect = sr;
                self.medias.canal = Some(ch);
                self.medias.ecran = Some(if a == MA::OpenPoll { Ecran::Sondage } else { Ecran::Fil });
                self.medias.anim.target = 1.0;
                self.focus = if a == MA::OpenPoll { Focus::MedQuestion } else { Focus::None };
            }
            MA::OpenApps => {
                self.attach_act(attach::AttachAction::Close);
                self.medias.feuille = Some(Feuille::Applications); self.medias.filtre.clear();
                let guild = self.chat.and_then(|c| self.store.channel(c)).and_then(|c| c.guild_id);
                if !self.slash.index.contains_key(&guild) { self.slash.index.insert(guild, serde_json::Value::Null); self.cmd(Command::IndexCommandes { guild }); }
            }
            MA::Close => { self.medias.anim.target = 0.0; self.medias.feuille = None; if Self::medias_est_focus(self.focus) { self.focus = Focus::None; } }
            MA::FeuilleClose => self.medias_fermer_feuille(),
            MA::FocusQuestion => self.focus = Focus::MedQuestion,
            MA::FocusRep(i) => self.focus = Focus::MedRep(i),
            MA::FocusNom => self.focus = Focus::MedNom,
            MA::FocusMsg => self.focus = Focus::MedMsg,
            MA::FocusFiltre => self.focus = Focus::MedFiltre,
            MA::DelRep(i) => {
                if self.medias.reponses.len() > REP_MIN && i < self.medias.reponses.len() { self.medias.reponses.remove(i); }
                else if let Some(r) = self.medias.reponses.get_mut(i) { r.clear(); }
                self.focus = Focus::None;
            }
            MA::AddRep => {
                if self.medias.reponses.len() < REP_MAX { self.medias.reponses.push(String::new()); self.focus = Focus::MedRep(self.medias.reponses.len() - 1); }
            }
            MA::Duree => { self.focus = Focus::None; self.medias.feuille = Some(Feuille::Duree); }
            MA::SetDuree(i) => { self.medias.duree = i.min(DUREES.len() - 1); self.medias.feuille = None; }
            MA::Multi => { self.medias.multi = !self.medias.multi; self.focus = Focus::None; }
            MA::Programmer => { self.focus = Focus::None; self.medias.feuille = Some(Feuille::Programmer); self.medias.note = None; }
            MA::Soon => self.medias.note = Some("Bientôt disponible.".into()),
            MA::Prive => self.medias.prive = !self.medias.prive,
            MA::Post => {
                if self.medias.busy { return; }
                let (Some(ch), q) = (self.medias.canal, self.medias.question.trim().to_string()) else { return };
                let reps = reponses_valides(&self.medias.reponses);
                if q.is_empty() { self.medias.erreur = Some("Pose une question.".into()); return; }
                if reps.len() < REP_MIN { self.medias.erreur = Some("Ajoute au moins deux réponses.".into()); return; }
                self.medias.busy = true; self.medias.erreur = None; self.focus = Focus::None;
                let duration = DUREES[self.medias.duree].0;
                self.cmd(Command::SendPoll { channel: ch, question: q, answers: reps, duration, multi: self.medias.multi });
            }
            MA::SendThread => {
                if self.medias.busy { return; }
                let (Some(ch), nom) = (self.medias.canal, self.medias.nom.trim().to_string()) else { return };
                if nom.is_empty() { self.medias.erreur = Some("Le nom du fil est obligatoire.".into()); return; }
                self.medias.busy = true; self.medias.erreur = None; self.focus = Focus::None;
                let content = self.medias.message.trim().to_string();
                self.cmd(Command::CreateThread { channel: ch, name: nom, private: self.medias.prive, content });
            }
            MA::Cmd(v) => {
                self.medias_fermer_feuille();
                self.focus = Focus::Composer; self.composer.clear();
                self.choisir_slash(Choix::Commande(v));
            }
            MA::App => { self.medias_fermer_feuille(); self.focus = Focus::Composer; self.composer = "/".into(); }
            MA::Select { ch, msg, answer } => {
                let multi = self.store.messages.get(&ch).and_then(|c| c.list.iter().find(|m| m.id == msg)).and_then(|m| m.poll.as_ref()).map(|p| p.allow_multiselect).unwrap_or(false);
                let cur = self.medias.sel.get(&msg).cloned().unwrap_or_default();
                self.medias.sel.insert(msg, basculer(&cur, answer, multi));
                self.medias_invalider(ch);
            }
            MA::Vote { ch, msg } => {
                if let Some(v) = self.medias.sel.remove(&msg).filter(|v| !v.is_empty()) { self.poll_voter(ch, msg, v); }
            }
            MA::Results(msg) => {
                if !self.medias.resultats.remove(&msg) { self.medias.resultats.insert(msg); }
                if let Some(ch) = self.chat { self.medias_invalider(ch); }
            }
        }
    }
    /// Force le recalcul de la mise en page des messages du salon (la sélection n'est pas dans le message).
    fn medias_invalider(&mut self, ch: Id) {
        self.store.version += 1;
        if let Some(c) = self.store.messages.get_mut(&ch) { c.version += 1; }
    }

    pub(crate) fn medias_enter(&mut self) {
        match self.focus {
            Focus::MedQuestion => self.focus = Focus::MedRep(0),
            Focus::MedRep(i) => { if i + 1 < self.medias.reponses.len() { self.focus = Focus::MedRep(i + 1) } else { self.focus = Focus::None } }
            Focus::MedNom => self.focus = Focus::MedMsg,
            Focus::MedMsg => self.medias_act(MA::SendThread),
            Focus::MedFiltre => self.focus = Focus::None,
            _ => {}
        }
    }

    pub(crate) fn medias_input(&mut self, i: Input) -> bool {
        if !self.medias_open() { return false; }
        let feuille = self.medias.feuille.is_some();
        match i {
            Input::Down { x, y } => { self.medias.sc.dragging = true; self.medias.sc.vel = 0.0; self.medias.touch = Some(Touch::new(x, y)); }
            Input::Move { x, y } => {
                let Some(t) = self.medias.touch.as_mut() else { return true };
                let dy = y - t.y;
                if !t.moved && ((x - t.sx).abs() > 8.0 || (y - t.sy).abs() > 8.0) { t.moved = true; }
                t.x = x; t.y = y;
                if t.moved && !feuille { self.medias.sc.drag(-dy); }
            }
            Input::Up { x, y } => {
                let Some(t) = self.medias.touch.take() else { return true };
                self.medias.sc.dragging = false;
                if t.moved { return true; }
                if let Some(a) = self.hits.iter().rev().find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|(_, a)| a.clone()) {
                    self.act(a);
                } else if self.focus != Focus::None { self.focus = Focus::None; }
            }
            Input::Cancel => { self.medias.touch = None; self.medias.sc.dragging = false; }
            Input::Wheel { dy } => { let s = &mut self.medias.sc; s.offset = (s.offset - dy).clamp(0.0, s.max); }
            _ => return false,
        }
        true
    }

    // ------------------------------------------------------------------ rendu

    fn m_para(&self, c: &Canvas, s: &str, st: Style, x: f32, y: f32, w: f32) -> f32 {
        let p = text::simple(&self.text, s, st, w, None, TextAlign::Left);
        p.paint(c, (x, y));
        p.height()
    }

    /// Champ de saisie à contour (sans fond) ; renvoie la largeur du texte.
    fn m_champ(&mut self, c: &Canvas, r: Rect, texte: &str, vide: &str, focus: Focus, radius: f32, a: MA, gauche: f32) {
        let focused = self.focus == focus;
        let border = if focused { ui::alpha(accent(self), 0.85) } else { GRIS_BORD };
        ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), radius, if focused { 1.5 } else { 1.0 }, border);
        let x = r.left + gauche;
        let tw = if texte.is_empty() {
            ui::label_vc(c, &self.text, vide, x, r.top, r.height(), self.st(15.0, 500, "input-placeholder-text-default"), r.right - x - 12.0);
            0.0
        } else { ui::label_vc(c, &self.text, texte, x, r.top, r.height(), self.st(15.0, 500, "input-text-default"), r.right - x - 12.0) };
        if focused && self.blink_on() { ui::fill(c, Rect::from_xywh(x + tw.min(r.right - x - 12.0) + 1.0, r.top + (r.height() - 22.0) / 2.0, 1.5, 22.0), self.theme.c("text-default")); }
        self.hits.push((r, Action::Medias(a)));
    }

    pub(crate) fn draw_medias(&mut self, c: &Canvas) {
        let Some(ecran) = self.medias.ecran else {
            if self.medias.feuille.is_some() { self.hits.clear(); self.draw_m_feuille(c); }
            return;
        };
        let (w, h) = (self.w, self.h);
        let v = self.medias.anim.value.clamp(0.0, 1.0);
        let top = self.inset_top;
        self.hits.clear();
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb((v * 90.0) as u8, 0, 0, 0));
        c.save();
        c.translate((0.0, h * (1.0 - v)));
        let fond = self.theme.c("background-base-lowest");
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), fond);
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Medias(MA::Neutral)));
        let kb = self.keyboard;
        let bottom = if kb > 0.0 { h - kb } else { h - self.inset_bottom };
        match ecran {
            Ecran::Sondage => self.draw_m_sondage(c, top, bottom, kb > 0.0),
            Ecran::Fil => self.draw_m_fil(c, top, bottom),
        }
        c.restore();
        if self.medias.feuille.is_some() { self.draw_m_feuille(c); }
    }

    fn draw_m_sondage(&mut self, c: &Canvas, top: f32, bottom: f32, clavier: bool) {
        let w = self.w;
        let marge = 18.0;
        let cw = w - 2.0 * marge;
        let busy = self.medias.busy;
        // en-tête
        let zone_haut = top + HDR;
        let titre = self.st(18.0, 700, "text-strong");
        self.icons.draw(c, "XSmallIcon", 16.0, top + 16.0, 24.0, self.theme.c("icon-default"));
        self.hits.push((Rect::from_xywh(0.0, top, 56.0, HDR), Action::Medias(MA::Close)));
        let tw = ui::label_vc(c, &self.text, "Créer le sondage", 62.0, top - 3.0, HDR, titre, w - 62.0 - 90.0);
        self.icons.draw(c, "CalendarIcon", 62.0 + tw + 4.0, top + 16.0, 24.0, self.theme.c("icon-default"));
        self.hits.push((Rect::from_xywh(62.0 + tw - 6.0, top, 50.0, HDR), Action::Medias(MA::Programmer)));
        let post = if busy { "…" } else { "Post" };
        let st_post = Style::new(16.0, 700, accent(self));
        let (pw, _) = ui::measure(&self.text, post, st_post);
        ui::label_vc(c, &self.text, post, w - 16.0 - pw, top - 3.0, HDR, st_post, pw + 4.0);
        self.hits.push((Rect::from_xywh(w - 80.0, top, 80.0, HDR), Action::Medias(MA::Post)));
        // panneau du bas (durée, choix multiples)
        let bas_h = if clavier { 0.0 } else { 112.0 };
        let zone_bas = bottom - bas_h;
        // contenu défilant
        c.save();
        c.clip_rect(Rect::from_ltrb(0.0, zone_haut, w, zone_bas), None, true);
        let debut = zone_haut + 1.0;
        let mut y = debut - self.medias.sc.offset;
        let label = self.st(15.0, 700, "text-muted");
        if let Some(e) = self.medias.erreur.clone() { y += self.m_para(c, &e, self.st(14.0, 500, "text-feedback-critical"), marge, y, cw) + 6.0; }
        ui::label_vc(c, &self.text, "Question", marge, y + 4.0, 26.0, label, cw);
        y += 37.0;
        let q = self.medias.question.clone();
        self.m_champ(c, Rect::from_xywh(marge, y, cw, 47.0), &q, "Quelle question veux-tu poser ?", Focus::MedQuestion, 14.0, MA::FocusQuestion, 14.0);
        y += 47.0 + 36.0;
        ui::label_vc(c, &self.text, "Réponses", marge, y, 26.0, label, cw);
        y += 39.5;
        let n = self.medias.reponses.len();
        for i in 0..n {
            let r = Rect::from_xywh(marge, y, cw - 36.0, 52.0);
            let t = self.medias.reponses[i].clone();
            self.icons.draw(c, "EmojiSlightlySmilingFaceIcon", r.left + 14.0, r.top + 14.0, 24.0, self.theme.c("icon-muted"));
            self.m_champ(c, r, &t, "Entre ta réponse", Focus::MedRep(i), 16.0, MA::FocusRep(i), 56.0);
            self.icons.draw(c, "TrashIcon", w - marge - 26.0, y + 13.0, 26.0, self.theme.c("icon-default"));
            self.hits.push((Rect::from_xywh(w - marge - 44.0, y, 48.0, 52.0), Action::Medias(MA::DelRep(i))));
            y += 52.0 + 17.0;
        }
        if n < REP_MAX {
            let r = Rect::from_xywh(marge, y + 4.0, cw - 36.0, 52.0);
            ui::rrect(c, r, 14.0, PANNEAU_BTN);
            self.icons.draw(c, "PlusLargeIcon", r.left + 15.0, r.top + 14.0, 24.0, self.theme.c("icon-default"));
            ui::label_vc(c, &self.text, "Ajouter une autre réponse", r.left + 56.0, r.top, r.height(), self.st(15.0, 500, "text-default"), r.width() - 64.0);
            self.hits.push((r, Action::Medias(MA::AddRep)));
            y += 52.0;
        }
        self.medias.sc.max = (y + self.medias.sc.offset - debut - (zone_bas - zone_haut) + 12.0).max(0.0);
        c.restore();
        // panneau du bas
        if bas_h > 0.0 {
            let p = Rect::from_ltrb(0.0, zone_bas, w, bottom);
            ui::fill(c, p, PANNEAU);
            let l1 = Rect::from_xywh(0.0, zone_bas, w, bas_h / 2.0);
            let l2 = Rect::from_xywh(0.0, zone_bas + bas_h / 2.0, w, bas_h / 2.0);
            ui::fill(c, Rect::from_xywh(12.0, l2.top, w - 12.0, 0.9), FEUILLE_SEP);
            ui::label_vc(c, &self.text, "Durée", 12.0, l1.top, l1.height(), self.st(16.0, 500, "text-strong"), 120.0);
            let d = DUREES[self.medias.duree].1;
            let (dw, _) = ui::measure(&self.text, d, self.st(16.0, 500, "text-muted"));
            self.icons.draw(c, "ChevronSmallRightIcon", w - 40.0, l1.top + (l1.height() - 24.0) / 2.0, 24.0, self.theme.c("icon-muted"));
            ui::label_vc(c, &self.text, d, w - 40.0 - dw - 2.0, l1.top, l1.height(), self.st(16.0, 500, "text-muted"), dw + 4.0);
            self.hits.push((l1, Action::Medias(MA::Duree)));
            ui::label_vc(c, &self.text, "Autoriser plusieurs réponses", 12.0, l2.top, l2.height(), self.st(16.0, 500, "text-strong"), w - 80.0);
            let cb = Rect::from_xywh(w - 40.0, l2.top + (l2.height() - 23.0) / 2.0, 23.0, 23.0);
            if self.medias.multi {
                ui::rrect(c, cb, 5.0, self.theme.c("background-brand"));
                self.icons.draw(c, "CheckmarkSmallBoldIcon", cb.left + 2.0, cb.top + 2.0, 19.0, Color::WHITE);
            } else { ui::stroke_rrect(c, cb.with_inset((0.75, 0.75)), 5.0, 1.5, self.theme.c("icon-muted")); }
            self.hits.push((l2, Action::Medias(MA::Multi)));
        }
    }

    fn draw_m_fil(&mut self, c: &Canvas, top: f32, bottom: f32) {
        let w = self.w;
        let marge = 12.0;
        let cw = w - 2.0 * marge;
        // en-tête : retour, titre et nom du salon
        let zone_haut = top + HDR;
        self.icons.draw(c, "ArrowLargeLeftIcon", 16.0, top + 16.0, 24.0, self.theme.c("icon-default"));
        self.hits.push((Rect::from_xywh(0.0, top, 56.0, HDR), Action::Medias(MA::Close)));
        let salon = self.medias.canal.and_then(|id| self.store.channel(id)).and_then(|ch| ch.name.clone()).unwrap_or_default();
        ui::label_bl(c, &self.text, "Nouveau fil", 54.0, top + 24.0, self.st(17.0, 700, "text-strong"), w - 70.0);
        ui::label_bl(c, &self.text, &salon, 54.0, top + 45.0, self.st(14.5, 500, "text-muted"), w - 70.0);
        ui::fill(c, Rect::from_xywh(0.0, zone_haut, w, 0.9), self.theme.c("background-mod-subtle"));
        // compositeur du bas
        let pill = Rect::from_xywh(16.0, bottom - 8.0 - 56.0, w - 32.0, 56.0);
        ui::rrect(c, pill, 28.0, Color::from_rgb(26, 25, 30));
        ui::stroke_rrect(c, pill.with_inset((0.45, 0.45)), 28.0, 0.9, white(0.16));
        self.icons.draw(c, "PlusLargeIcon", pill.left + 18.0, pill.top + 18.0, 20.0, self.theme.c("icon-muted"));
        let m = self.medias.message.clone();
        let fx = pill.left + 56.0;
        let fw = pill.width() - 56.0 - 100.0;
        if m.is_empty() { ui::label_vc(c, &self.text, "Envoyer un message", fx, pill.top, pill.height(), self.st(15.0, 500, "channel-text-area-placeholder"), fw); }
        else { ui::label_vc(c, &self.text, &m, fx, pill.top, pill.height(), self.st(15.0, 500, "text-default"), fw); }
        if self.focus == Focus::MedMsg && self.blink_on() {
            let tw = if m.is_empty() { 0.0 } else { ui::measure(&self.text, &m, self.st(15.0, 500, "text-default")).0.min(fw) };
            ui::fill(c, Rect::from_xywh(fx + tw + 1.0, pill.top + 17.0, 1.5, 22.0), self.theme.c("text-default"));
        }
        self.hits.push((Rect::from_xywh(fx - 8.0, pill.top, fw + 8.0, pill.height()), Action::Medias(MA::FocusMsg)));
        self.icons.draw(c, "ReactionIcon", pill.right - 100.0, pill.top + 18.0, 20.0, self.theme.c("icon-muted"));
        let sr = Rect::from_xywh(pill.right - 11.0 - 40.0, pill.top + 8.0, 40.0, 40.0);
        let actif = !self.medias.busy;
        ui::rrect(c, sr, 9.0, self.theme.c(if actif { "background-brand" } else { "background-mod-normal" }));
        self.icons.draw(c, "SendMessageIcon", sr.left + 9.0, sr.top + 9.0, 22.0, Color::WHITE);
        self.hits.push((sr.with_outset((4.0, 4.0)), Action::Medias(MA::SendThread)));
        // carte « Fil privé »
        let carte_bas = pill.top - 16.0;
        let carte = Rect::from_ltrb(marge, carte_bas - 104.0, marge + cw, carte_bas);
        ui::rrect(c, carte, 16.0, PANNEAU);
        ui::label_vc(c, &self.text, "Fil privé", carte.left + 14.0, carte.top + 6.0, 30.0, self.st(17.0, 500, "text-strong"), cw - 100.0);
        self.m_para(c, "Seules les personnes que tu as invitées ainsi que les modérateurs peuvent voir ce fil.", self.st(12.5, 500, "text-muted"), carte.left + 14.0, carte.top + 36.0, 190.0);
        let tg = Rect::from_xywh(carte.right - 14.0 - 54.0, carte.top + (carte.height() - 28.0) / 2.0 - 4.0, 54.0, 28.0);
        if self.medias.prive {
            ui::rrect(c, tg, 14.0, self.theme.c("background-brand"));
            ui::circle(c, tg.right - 14.0, tg.center_y(), 10.5, Color::WHITE);
        } else {
            ui::stroke_rrect(c, tg.with_inset((0.75, 0.75)), 14.0, 1.5, white(0.2));
            ui::circle(c, tg.left + 14.0, tg.center_y(), 10.5, Color::WHITE);
        }
        self.hits.push((carte, Action::Medias(MA::Prive)));
        // nom du fil
        let champ = Rect::from_ltrb(marge, carte.top - 14.0 - 47.0, marge + cw, carte.top - 14.0);
        let nom = self.medias.nom.clone();
        self.m_champ(c, champ, &nom, "Nouveau fil", Focus::MedNom, 14.0, MA::FocusNom, 14.0);
        let ly = champ.top - 30.0;
        let tw = ui::label_vc(c, &self.text, "Nom du fil", marge + 2.0, ly, 26.0, self.st(15.0, 700, "text-muted"), cw);
        ui::label_vc(c, &self.text, "*", marge + 2.0 + tw + 5.0, ly, 26.0, self.st(15.0, 700, "text-feedback-critical"), 20.0);
        // icône de fil
        let ic = Rect::from_xywh(marge, ly - 10.0 - 62.0, 62.0, 62.0);
        ui::circle(c, ic.center_x(), ic.center_y(), 31.0, PANNEAU_BTN);
        self.icons.draw(c, "ThreadIcon", ic.left + 13.0, ic.top + 13.0, 36.0, self.theme.c("icon-muted"));
        if let Some(e) = self.medias.erreur.clone() {
            self.m_para(c, &e, self.st(14.0, 500, "text-feedback-critical"), marge + 2.0, zone_haut + 12.0, cw);
        }
    }

    /// Feuille de choix (titre, lignes avec pastille ou texte seul).
    fn m_feuille_liste(&mut self, c: &Canvas, titre: &str, lignes: &[String], choisi: Option<usize>, action: impl Fn(usize) -> MA, note: Option<&str>) {
        let (w, h) = (self.w, self.h);
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb(150, 0, 0, 0));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Medias(MA::FeuilleClose)));
        let ligne = 55.0;
        let note_h = if note.is_some() { 28.0 } else { 0.0 };
        let tete = if choisi.is_none() { 57.0 } else { 39.0 };
        let sh = 18.0 + tete + note_h + lignes.len() as f32 * ligne + 12.0 + self.inset_bottom;
        let r = Rect::from_xywh(0.0, h - sh, w, sh + 20.0);
        ui::rrect_radii(c, r, [24.0, 24.0, 0.0, 0.0], FEUILLE);
        self.hits.push((r, Action::Medias(MA::Neutral)));
        ui::rrect(c, Rect::from_xywh(w / 2.0 - 18.0, r.top + 8.0, 36.0, 4.0), 2.0, self.theme.c("background-mod-strong"));
        let centre = choisi.is_none();
        if centre { ui::label_centered(c, &self.text, titre, Rect::from_xywh(0.0, r.top + 11.0, w, 56.0), self.st(15.0, 600, "text-strong"), Some(1)); }
        else { ui::label_vc(c, &self.text, titre, 16.0, r.top + 10.0, 56.0, self.st(17.0, 500, "text-default"), w - 32.0); }
        let mut y = r.top + 18.0 + tete;
        if let Some(n) = note { ui::label_centered(c, &self.text, n, Rect::from_xywh(0.0, y, w, 28.0), self.st(14.0, 600, "text-link"), Some(1)); y += note_h; }
        let carte = Rect::from_xywh(14.0, y, w - 28.0, lignes.len() as f32 * ligne);
        ui::rrect(c, carte, 16.0, FEUILLE_CARTE);
        for (i, t) in lignes.iter().enumerate() {
            let l = Rect::from_xywh(carte.left, carte.top + i as f32 * ligne, carte.width(), ligne);
            if i > 0 { ui::fill(c, Rect::from_xywh(l.left + 14.0, l.top, l.width() - 14.0, 0.9), FEUILLE_SEP); }
            ui::label_vc(c, &self.text, t, l.left + 14.0, l.top, l.height(), self.st(16.0, 500, "text-strong"), l.width() - 80.0);
            if let Some(sel) = choisi {
                let (cx, cy) = (l.right - 30.0, l.center_y());
                if sel == i { ui::circle(c, cx, cy, 13.0, self.theme.c("background-brand")); ui::circle(c, cx, cy, 4.5, Color::WHITE); }
                else { ui::stroke_rrect(c, Rect::from_xywh(cx - 12.5, cy - 12.5, 25.0, 25.0), 12.5, 1.6, self.theme.c("icon-muted")); }
            }
            self.hits.push((l, Action::Medias(action(i))));
        }
    }

    fn draw_m_feuille(&mut self, c: &Canvas) {
        match self.medias.feuille {
            Some(Feuille::Duree) => {
                let l: Vec<String> = DUREES.iter().map(|d| d.1.to_string()).collect();
                let sel = self.medias.duree;
                self.m_feuille_liste(c, "Durée du sondage", &l, Some(sel), MA::SetDuree, None);
            }
            Some(Feuille::Programmer) => {
                let l: Vec<String> = PROGRAMMER.iter().map(|s| s.to_string()).collect();
                let note = self.medias.note.clone();
                self.m_feuille_liste(c, "Programmer un message", &l, None, |_| MA::Soon, note.as_deref());
            }
            Some(Feuille::Applications) => self.draw_m_apps(c),
            None => {}
        }
    }

    fn draw_m_apps(&mut self, c: &Canvas) {
        let (w, h) = (self.w, self.h);
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb(120, 0, 0, 0));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Medias(MA::FeuilleClose)));
        let kb = self.keyboard;
        let bas = if kb > 0.0 { h - kb } else { h };
        let r = Rect::from_ltrb(0.0, self.inset_top + 60.0, w, bas);
        ui::rrect_radii(c, r, [24.0, 24.0, 0.0, 0.0], FEUILLE);
        self.hits.push((r, Action::Medias(MA::Neutral)));
        ui::rrect(c, Rect::from_xywh(w / 2.0 - 18.0, r.top + 8.0, 36.0, 4.0), 2.0, self.theme.c("background-mod-strong"));
        let marge = 16.0;
        let cw = w - 2.0 * marge;
        // recherche
        let champ = Rect::from_xywh(marge, r.top + 16.0, cw, 41.0);
        let f = self.medias.filtre.clone();
        self.m_champ(c, champ, &f, "Rechercher des applications…", Focus::MedFiltre, 14.0, MA::FocusFiltre, 44.0);
        self.icons.draw(c, "MagnifyingGlassIcon", champ.left + 12.0, champ.top + 11.0, 22.0, self.theme.c("icon-muted"));
        // données : index des commandes slash déjà chargé pour ce serveur
        let guild = self.chat.and_then(|c| self.store.channel(c)).and_then(|c| c.guild_id);
        let index = self.slash.index.get(&guild).cloned().unwrap_or(serde_json::Value::Null);
        let filtre = self.medias.filtre.to_lowercase();
        let nom = |v: &serde_json::Value| v["name"].as_str().unwrap_or("").to_string();
        let apps: Vec<serde_json::Value> = index["applications"].as_array().cloned().unwrap_or_default();
        let app_de = |cmd: &serde_json::Value| apps.iter().find(|a| a["id"] == cmd["application_id"]).cloned();
        let cmds: Vec<serde_json::Value> = index["application_commands"].as_array().map(|l| l.iter().filter(|c| c["type"] == 1 && nom(c).to_lowercase().contains(&filtre)).cloned().collect()).unwrap_or_default();
        let apps_f: Vec<serde_json::Value> = apps.iter().filter(|a| nom(a).to_lowercase().contains(&filtre)).cloned().collect();
        let icone = |s: &Self, a: &serde_json::Value| -> Option<String> { Some(format!("{}/app-icons/{}/{}.png", s.cfg.cdn, a["id"].as_str()?, a["icon"].as_str()?)) };
        c.save();
        c.clip_rect(Rect::from_ltrb(0.0, champ.bottom + 6.0, w, bas), None, true);
        let mut y = champ.bottom + 10.0;
        let titre = self.st(19.0, 700, "text-strong");
        if index.is_null() { ui::label_vc(c, &self.text, "Chargement…", marge, y, 30.0, self.st(15.0, 500, "text-muted"), cw); }
        // Récentes : premières commandes de l'index
        if !cmds.is_empty() {
            let tw = ui::label_vc(c, &self.text, "Récentes", marge, y, 32.0, titre, cw);
            self.icons.draw(c, "ChevronSmallDownIcon", marge + tw + 2.0, y + 6.0, 20.0, self.theme.c("icon-muted"));
            y += 37.0;
            let mut x = marge;
            for cmd in cmds.iter().take(6) {
                let sub = app_de(cmd).map(|a| nom(&a)).unwrap_or_default();
                let (n1, _) = ui::measure(&self.text, &nom(cmd), self.st(14.5, 600, "text-strong"));
                let (n2, _) = ui::measure(&self.text, &sub, self.st(13.0, 500, "text-muted"));
                let cwid = 56.0 + n1.max(n2) + 16.0;
                let ch = Rect::from_xywh(x, y, cwid, 60.0);
                ui::rrect(c, ch, 16.0, FEUILLE_CARTE);
                self.m_icone_app(c, Rect::from_xywh(ch.left + 10.0, ch.top + 10.0, 40.0, 40.0), app_de(cmd).and_then(|a| icone(self, &a)));
                ui::label_vc(c, &self.text, &nom(cmd), ch.left + 58.0, ch.top + 8.0, 22.0, self.st(14.5, 600, "text-strong"), cwid - 66.0);
                ui::label_vc(c, &self.text, &sub, ch.left + 58.0, ch.top + 30.0, 22.0, self.st(13.0, 500, "text-muted"), cwid - 66.0);
                self.hits.push((ch, Action::Medias(MA::Cmd(cmd.clone()))));
                x += cwid + 12.0;
                if x > w { break; }
            }
            y += 60.0 + 12.0;
        }
        if !apps_f.is_empty() {
            ui::label_vc(c, &self.text, "Dans ce serveur", marge, y, 32.0, titre, cw);
            y += 37.0;
            let mut x = marge;
            for a in apps_f.iter().take(8) {
                let (n1, _) = ui::measure(&self.text, &nom(a), self.st(15.0, 600, "text-strong"));
                let cwid = 56.0 + n1 + 22.0;
                let ch = Rect::from_xywh(x, y, cwid, 60.0);
                ui::rrect(c, ch, 18.0, FEUILLE_CARTE);
                self.m_icone_app(c, Rect::from_xywh(ch.left + 10.0, ch.top + 10.0, 40.0, 40.0), icone(self, a));
                ui::label_vc(c, &self.text, &nom(a), ch.left + 58.0, ch.top, 60.0, self.st(15.0, 600, "text-strong"), cwid - 66.0);
                self.hits.push((ch, Action::Medias(MA::App)));
                x += cwid + 12.0;
                if x > w { break; }
            }
            y += 60.0 + 20.0;
        }
        if !index.is_null() && cmds.is_empty() && apps_f.is_empty() {
            ui::label_vc(c, &self.text, "Aucune application", marge, y, 30.0, self.st(15.0, 500, "text-muted"), cw);
            y += 40.0;
        }
        // activités : pas de données, annoncées comme à venir
        ui::label_vc(c, &self.text, "Activités", marge, y, 32.0, titre, cw);
        let st = self.st(12.0, 600, "text-muted");
        let (tw, _) = ui::measure(&self.text, "Bientôt", st);
        let tag = Rect::from_xywh(marge + 112.0, y + 5.0, tw + 20.0, 22.0);
        ui::rrect(c, tag, 11.0, self.theme.c("background-mod-subtle"));
        ui::label_centered(c, &self.text, "Bientôt", tag, st, Some(1));
        c.restore();
    }

    fn m_icone_app(&mut self, c: &Canvas, r: Rect, url: Option<String>) {
        match url.and_then(|u| self.image(&u)) {
            Some(i) => ui::image_rrect(c, &i, r, 10.0),
            None => {
                ui::rrect(c, r, 10.0, self.theme.c("background-mod-strong"));
                self.icons.draw(c, "AppsIcon", r.left + 8.0, r.top + 8.0, 24.0, self.theme.c("icon-muted"));
            }
        }
    }

    /// Étapes de capture : `medias:sondage[:question[:rep1|rep2…]]`, `medias:duree`, `medias:programmer`, `medias:fil[:nom]`,
    /// `medias:apps`, `medias:post`, `medias:creer-fil`, `medias:long` (appui long simulé), `medias:vote:<n>`.
    pub fn medias_test_step(&mut self, s: &str) -> bool {
        let p: Vec<&str> = s.splitn(4, ':').collect();
        if p[0] != "medias" { return false; }
        match p.as_slice() {
            ["medias", "sondage"] => self.medias_act(MA::OpenPoll),
            ["medias", "sondage", q] => { self.medias_act(MA::OpenPoll); self.medias.question = q.to_string(); }
            ["medias", "sondage", q, r] => {
                self.medias_act(MA::OpenPoll); self.medias.question = q.to_string();
                self.medias.reponses = r.split('|').map(String::from).collect();
                while self.medias.reponses.len() < REP_MIN { self.medias.reponses.push(String::new()); }
            }
            ["medias", "duree"] => self.medias.feuille = Some(Feuille::Duree),
            ["medias", "programmer"] => { self.medias.feuille = Some(Feuille::Programmer); self.medias.note = None; }
            ["medias", "fil"] => self.medias_act(MA::OpenThread),
            ["medias", "fil", n] => { self.medias_act(MA::OpenThread); self.medias.nom = n.to_string(); }
            ["medias", "fil", n, m] => { self.medias_act(MA::OpenThread); self.medias.nom = n.to_string(); self.medias.message = m.to_string(); }
            ["medias", "apps"] => self.medias_act(MA::OpenApps),
            ["medias", "post"] => self.medias_act(MA::Post),
            ["medias", "creer-fil"] => self.medias_act(MA::SendThread),
            ["medias", "focus"] => self.focus = Focus::None,
            ["medias", "multi"] => self.medias.multi = true,
            ["medias", "ferme"] => self.medias_act(MA::Close),
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durees_en_heures() {
        assert_eq!(DUREES.iter().map(|d| d.0).collect::<Vec<_>>(), vec![1, 4, 8, 24, 72, 168, 336]);
        assert_eq!(DUREES[DUREE_DEFAUT].0, 24);
    }
    #[test]
    fn reponses_nettoyees() {
        let r = reponses_valides(&["  Oui ".into(), "".into(), "Non".into(), "   ".into()]);
        assert_eq!(r, vec![("Oui".to_string(), None), ("Non".to_string(), None)]);
        assert_eq!(reponses_valides(&["x".repeat(100)])[0].0.chars().count(), REP_TXT_MAX);
    }
    #[test]
    fn selection_unique_et_multiple() {
        assert_eq!(basculer(&[1], 2, false), vec![2]);
        assert_eq!(basculer(&[1], 2, true), vec![1, 2]);
        assert_eq!(basculer(&[1, 2], 1, true), vec![2]);
    }
}
