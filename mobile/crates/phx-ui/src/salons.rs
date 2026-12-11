//! Gestion des salons d'un serveur (MANAGE_CHANNELS) :
//! - « Créer un salon » / « Créer une catégorie » (tiroir du serveur) : `POST /guilds/{id}/channels` {name, type, parent_id, permission_overwrites} ;
//! - « Modifier le salon » (menu du salon) : `PATCH /channels/{id}` avec les seuls champs modifiés (name, topic, rate_limit_per_user, nsfw),
//!   mise à jour locale immédiate et retour arrière si l'API refuse ;
//! - « Supprimer le salon » (confirmation) : `DELETE /channels/{id}`, retrait local immédiat et retour arrière en cas d'échec ;
//! - « Dupliquer le salon » (menu du salon) : `POST /guilds/{id}/channels` avec nom, type, sujet, parent, surcharges de permissions,
//!   NSFW et mode lent du salon d'origine.
//! Supposé (non confirmé par une capture du client officiel) : un salon privé = surcharge @everyone refusant VIEW_CHANNEL ;
//! le salon dupliqué garde le même nom.
//! Tout passe par `Command::SalonApi` (bloquée en lecture seule, chemins filtrés par `chemin_salon_permis`).
use super::*;
use super::friends::Touch;
use serde_json::{json, Value};

const HDR: f32 = 56.0;
const NOM_MAX: usize = 100;
const SUJET_MAX: usize = 1024;
const VIEW_CHANNEL: &str = "1024";
/// Paliers du mode lent (secondes), comme le curseur officiel : désactivé, 5 s … 6 h.
pub(crate) const PALIERS: [u32; 14] = [0, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 21600];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Mode { Creer { categorie: bool }, Modifier(Id) }

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum SA {
    Neutral, Close, FocusNom, FocusSujet,
    /// Type du nouveau salon (0 texte, 2 vocal, 5 annonces).
    Type(u8),
    Prive, Nsfw, CatOuvrir, Cat(Option<Id>), LentMoins, LentPlus,
    Valider, Supprimer, ConfirmerSuppr, AnnulerSuppr,
}

pub(crate) struct Salons {
    mode: Option<Mode>,
    guild: Option<Id>,
    anim: Spring,
    sc: Scroll,
    touch: Option<Touch>,
    pub(crate) nom: String,
    pub(crate) sujet: String,
    kind: u8,
    parent: Option<Id>,
    cat_ouverte: bool,
    prive: bool,
    nsfw: bool,
    lent: usize,
    busy: bool,
    erreur: Option<String>,
    confirmer: bool,
    /// Opérations optimistes en attente de réponse : (genre, serveur, salons du serveur avant modification).
    attente: Vec<(String, Id, Vec<Channel>)>,
    toast: Option<(String, f32)>,
}
impl Default for Salons {
    fn default() -> Self {
        Salons { mode: None, guild: None, anim: Spring::new(0.0), sc: Scroll::default(), touch: None, nom: String::new(), sujet: String::new(), kind: 0,
            parent: None, cat_ouverte: false, prive: false, nsfw: false, lent: 0, busy: false, erreur: None, confirmer: false, attente: vec![], toast: None }
    }
}

// ---------------------------------------------------------------------- logique pure

/// Salon dont le nom est en minuscules avec des tirets (texte, annonces, forum, média).
pub(crate) fn nom_en_tirets(kind: ChannelType) -> bool {
    matches!(kind, ChannelType::GuildText | ChannelType::GuildAnnouncement | ChannelType::GuildForum | ChannelType::GuildMedia)
}
/// Nom normalisé comme l'officiel : minuscules et tirets pour les salons textuels, sinon nom tel quel ; 100 caractères au plus.
pub(crate) fn normaliser_nom(kind: ChannelType, nom: &str) -> String {
    let n = nom.trim();
    let n: String = if nom_en_tirets(kind) { n.to_lowercase().split_whitespace().collect::<Vec<_>>().join("-") } else { n.into() };
    n.chars().take(NOM_MAX).collect()
}
pub(crate) fn libelle_lent(s: u32) -> String {
    match s { 0 => "Désactivé".into(), s if s < 60 => format!("{s} s"), s if s < 3600 => format!("{} min", s / 60), s => format!("{} h", s / 3600) }
}
fn indice_lent(s: u32) -> usize { PALIERS.iter().rposition(|p| *p <= s).unwrap_or(0) }

/// Surcharge qui cache le salon à @everyone (id du rôle @everyone = id du serveur).
fn surcharge_prive(guild: Id) -> Value { json!({ "id": guild.0.to_string(), "type": 0, "allow": "0", "deny": VIEW_CHANNEL }) }

/// Corps de `POST /guilds/{id}/channels` pour un nouveau salon ou une nouvelle catégorie.
pub(crate) fn corps_creation(guild: Id, kind: ChannelType, nom: &str, parent: Option<Id>, prive: bool) -> Value {
    let mut b = json!({ "name": normaliser_nom(kind, nom), "type": u8::from(kind), "permission_overwrites": if prive { vec![surcharge_prive(guild)] } else { vec![] } });
    if let (Some(p), false) = (parent, kind == ChannelType::GuildCategory) { b["parent_id"] = json!(p.0.to_string()); }
    b
}

/// Corps de `POST /guilds/{id}/channels` pour dupliquer un salon (mêmes paramètres, mêmes permissions).
pub(crate) fn corps_duplication(ch: &Channel) -> Value {
    let mut b = json!({ "name": ch.name.clone().unwrap_or_default(), "type": u8::from(ch.kind), "permission_overwrites": ch.permission_overwrites.clone() });
    if let Some(p) = ch.parent_id { b["parent_id"] = json!(p.0.to_string()); }
    if matches!(ch.kind, ChannelType::GuildText | ChannelType::GuildAnnouncement | ChannelType::GuildForum | ChannelType::GuildMedia) {
        if let Some(t) = ch.topic.as_ref().filter(|t| !t.is_empty()) { b["topic"] = json!(t); }
        b["nsfw"] = json!(ch.nsfw);
    }
    if ch.kind == ChannelType::GuildText { b["rate_limit_per_user"] = json!(ch.rate_limit_per_user); }
    b
}

/// Corps de `PATCH /channels/{id}` : seulement les champs modifiés ; None s'il n'y a rien à changer.
pub(crate) fn corps_modification(ancien: &Channel, nom: &str, sujet: &str, lent: u32, nsfw: bool) -> Option<Value> {
    let mut b = serde_json::Map::new();
    let nom = normaliser_nom(ancien.kind, nom);
    if !nom.is_empty() && Some(nom.as_str()) != ancien.name.as_deref() { b.insert("name".into(), json!(nom)); }
    let sujet_possible = matches!(ancien.kind, ChannelType::GuildText | ChannelType::GuildAnnouncement | ChannelType::GuildForum | ChannelType::GuildMedia);
    if sujet_possible && sujet.trim() != ancien.topic.as_deref().unwrap_or("") { b.insert("topic".into(), json!(sujet.trim())); }
    if ancien.kind == ChannelType::GuildText && lent != ancien.rate_limit_per_user { b.insert("rate_limit_per_user".into(), json!(lent)); }
    if matches!(ancien.kind, ChannelType::GuildText | ChannelType::GuildAnnouncement) && nsfw != ancien.nsfw { b.insert("nsfw".into(), json!(nsfw)); }
    if b.is_empty() { None } else { Some(Value::Object(b)) }
}

/// Applique localement les champs d'un corps de PATCH (mise à jour optimiste).
pub(crate) fn appliquer_modification(ch: &mut Channel, corps: &Value) {
    if let Some(n) = corps["name"].as_str() { ch.name = Some(n.into()); }
    if let Some(t) = corps["topic"].as_str() { ch.topic = if t.is_empty() { None } else { Some(t.into()) }; }
    if let Some(l) = corps["rate_limit_per_user"].as_u64() { ch.rate_limit_per_user = l as u32; }
    if let Some(n) = corps["nsfw"].as_bool() { ch.nsfw = n; }
}

impl App {
    pub(crate) fn salons_open(&self) -> bool { self.salons.mode.is_some() && self.salons.anim.target > 0.5 }
    pub(crate) fn salons_visible(&self) -> bool { self.salons.mode.is_some() }

    pub(crate) fn salons_limiter(&mut self) {
        let kind = self.salons_kind();
        match self.focus {
            Focus::SalonNom => {
                if nom_en_tirets(kind) { self.salons.nom = self.salons.nom.to_lowercase().replace(' ', "-"); }
                if let Some((fin, _)) = self.salons.nom.char_indices().nth(NOM_MAX) { self.salons.nom.truncate(fin); }
            }
            Focus::SalonSujet => { if let Some((fin, _)) = self.salons.sujet.char_indices().nth(SUJET_MAX) { self.salons.sujet.truncate(fin); } }
            _ => {}
        }
    }

    fn salons_kind(&self) -> ChannelType {
        match self.salons.mode {
            Some(Mode::Creer { categorie: true }) => ChannelType::GuildCategory,
            Some(Mode::Creer { .. }) => ChannelType::from(self.salons.kind),
            Some(Mode::Modifier(id)) => self.store.channel(id).map(|c| c.kind).unwrap_or_default(),
            None => ChannelType::GuildText,
        }
    }

    pub(crate) fn salons_step(&mut self, dt: f32) -> bool {
        let mut a = self.salons.anim.step(dt);
        a |= self.salons.sc.step(dt);
        if self.salons.anim.value == 0.0 && self.salons.anim.target == 0.0 && self.salons.mode.is_some() { self.salons_reinit(); }
        if let Some((_, t)) = self.salons.toast.as_mut() { *t -= dt; a = true; }
        if self.salons.toast.as_ref().map(|(_, t)| *t <= 0.0).unwrap_or(false) { self.salons.toast = None; }
        a
    }
    pub(crate) fn salons_settle(&mut self) {
        let s = &mut self.salons.anim; s.value = s.target; s.vel = 0.0;
        if s.target == 0.0 && self.salons.mode.is_some() { self.salons_reinit(); }
    }
    /// Referme la page en gardant les opérations en attente et le message éphémère.
    fn salons_reinit(&mut self) {
        let (attente, toast) = (std::mem::take(&mut self.salons.attente), self.salons.toast.take());
        self.salons = Salons { attente, toast, ..Default::default() };
    }
    pub(crate) fn salons_back(&mut self) -> bool {
        if !self.salons_open() { return false; }
        if self.salons.confirmer { self.salons.confirmer = false; return true; }
        if self.salons.cat_ouverte { self.salons.cat_ouverte = false; return true; }
        self.salons_fermer();
        true
    }
    fn salons_fermer(&mut self) {
        self.salons.anim.target = 0.0;
        if matches!(self.focus, Focus::SalonNom | Focus::SalonSujet) { self.focus = Focus::None; }
    }
    fn salons_toast(&mut self, t: impl Into<String>) { self.salons.toast = Some((t.into(), 3.0)); }

    // ------------------------------------------------------------------ entrées

    /// « Créer un salon » / « Créer une catégorie » (feuille vierge).
    pub(crate) fn salons_creer(&mut self, g: Id, categorie: bool) {
        if !self.peut_gerer_salons(Some(g)) { return; }
        self.focus = Focus::None;
        self.salons_reinit();
        self.salons.mode = Some(Mode::Creer { categorie });
        self.salons.guild = Some(g);
        self.salons.anim.value = 0.0; self.salons.anim.target = 1.0;
    }
    /// « Modifier le salon » : champs préremplis avec l'état courant.
    pub(crate) fn salons_modifier(&mut self, id: Id) {
        let Some(ch) = self.store.channel(id).cloned() else { return };
        let Some(g) = ch.guild_id else { return };
        if !self.peut_gerer_salons(Some(g)) { return; }
        self.focus = Focus::None;
        self.salons_reinit();
        self.salons.mode = Some(Mode::Modifier(id));
        self.salons.guild = Some(g);
        self.salons.nom = ch.name.clone().unwrap_or_default();
        self.salons.sujet = ch.topic.clone().unwrap_or_default();
        self.salons.lent = indice_lent(ch.rate_limit_per_user);
        self.salons.nsfw = ch.nsfw;
        self.salons.anim.value = 0.0; self.salons.anim.target = 1.0;
    }
    /// « Dupliquer le salon » : création immédiate d'une copie.
    pub(crate) fn salons_dupliquer(&mut self, id: Id) {
        let Some(ch) = self.store.channel(id).cloned() else { return };
        let Some(g) = ch.guild_id else { return };
        if !self.peut_gerer_salons(Some(g)) || ch.name.as_deref().unwrap_or("").is_empty() { return; }
        self.cmd(Command::SalonApi { guild: g, genre: "dupliquer".into(), methode: "POST", chemin: format!("/guilds/{}/channels", g.0), corps: Some(corps_duplication(&ch)), raison: None });
        self.salons_toast("Duplication du salon…");
    }

    // ------------------------------------------------------------------ actions

    pub(crate) fn salons_act(&mut self, a: SA) {
        match a {
            SA::Neutral => {}
            SA::Close => self.salons_fermer(),
            SA::FocusNom => self.focus = Focus::SalonNom,
            SA::FocusSujet => self.focus = Focus::SalonSujet,
            SA::Type(k) => self.salons.kind = k,
            SA::Prive => self.salons.prive = !self.salons.prive,
            SA::Nsfw => self.salons.nsfw = !self.salons.nsfw,
            SA::CatOuvrir => { self.salons.cat_ouverte = !self.salons.cat_ouverte; self.focus = Focus::None; }
            SA::Cat(p) => { self.salons.parent = p; self.salons.cat_ouverte = false; }
            SA::LentMoins => self.salons.lent = self.salons.lent.saturating_sub(1),
            SA::LentPlus => self.salons.lent = (self.salons.lent + 1).min(PALIERS.len() - 1),
            SA::Supprimer => { self.focus = Focus::None; self.salons.confirmer = true; }
            SA::AnnulerSuppr => self.salons.confirmer = false,
            SA::ConfirmerSuppr => self.salons_supprimer(),
            SA::Valider => self.salons_valider(),
        }
    }

    fn salons_valider(&mut self) {
        if self.salons.busy { return; }
        let (Some(mode), Some(g)) = (self.salons.mode, self.salons.guild) else { return };
        match mode {
            Mode::Creer { categorie } => {
                let kind = if categorie { ChannelType::GuildCategory } else { ChannelType::from(self.salons.kind) };
                if normaliser_nom(kind, &self.salons.nom).is_empty() { self.salons.erreur = Some("Donne un nom au salon.".into()); return; }
                let corps = corps_creation(g, kind, &self.salons.nom, self.salons.parent, self.salons.prive);
                self.salons.busy = true; self.salons.erreur = None; self.focus = Focus::None;
                self.cmd(Command::SalonApi { guild: g, genre: "creer".into(), methode: "POST", chemin: format!("/guilds/{}/channels", g.0), corps: Some(corps), raison: None });
            }
            Mode::Modifier(id) => {
                let Some(ancien) = self.store.channel(id).cloned() else { return };
                if normaliser_nom(ancien.kind, &self.salons.nom).is_empty() { self.salons.erreur = Some("Le nom ne peut pas être vide.".into()); return; }
                let lent = PALIERS[self.salons.lent.min(PALIERS.len() - 1)];
                let Some(corps) = corps_modification(&ancien, &self.salons.nom, &self.salons.sujet, lent, self.salons.nsfw) else { self.salons_fermer(); return };
                // mise à jour optimiste, avec copie pour le retour arrière
                let avant = self.store.guild(g).map(|x| x.channels.clone()).unwrap_or_default();
                let mut nouveau = ancien; appliquer_modification(&mut nouveau, &corps);
                self.store.salon_upsert(nouveau);
                self.salons.attente.push(("modifier".into(), g, avant));
                self.cmd(Command::SalonApi { guild: g, genre: "modifier".into(), methode: "PATCH", chemin: format!("/channels/{}", id.0), corps: Some(corps), raison: None });
                self.salons_fermer();
            }
        }
    }

    fn salons_supprimer(&mut self) {
        let (Some(Mode::Modifier(id)), Some(g)) = (self.salons.mode, self.salons.guild) else { return };
        self.salons.confirmer = false;
        let avant = self.store.guild(g).map(|x| x.channels.clone()).unwrap_or_default();
        self.salons.attente.push(("supprimer".into(), g, avant));
        if self.chat == Some(id) { self.close_chat(); }
        self.store.salon_retirer(g, id);
        self.cmd(Command::SalonApi { guild: g, genre: "supprimer".into(), methode: "DELETE", chemin: format!("/channels/{}", id.0), corps: None, raison: None });
        self.salons_fermer();
    }

    /// Réponse de `Command::SalonApi`.
    pub(crate) fn salons_event(&mut self, guild: Id, genre: &str, r: Result<Option<Channel>, String>) {
        let pos = self.salons.attente.iter().position(|(g, gu, _)| g == genre && *gu == guild);
        let sauvegarde = pos.map(|p| self.salons.attente.remove(p));
        match r {
            Ok(ch) => {
                if let Some(mut ch) = ch.filter(|_| genre != "supprimer") { ch.guild_id.get_or_insert(guild); self.store.salon_upsert(ch); }
                match genre {
                    "creer" => { self.salons.busy = false; self.salons_fermer(); self.salons_toast("Salon créé."); }
                    "dupliquer" => self.salons_toast("Salon dupliqué."),
                    _ => {}
                }
            }
            Err(m) => {
                if let Some((_, g, avant)) = sauvegarde { self.store.salons_remplacer(g, avant); }
                match genre {
                    "creer" => { self.salons.busy = false; self.salons.erreur = Some(m); }
                    _ => self.salons_toast(m),
                }
            }
        }
    }

    pub(crate) fn salons_enter(&mut self) { self.focus = Focus::None; }

    pub(crate) fn salons_input(&mut self, i: Input) -> bool {
        if !self.salons_open() { return false; }
        match i {
            Input::Down { x, y } => { self.salons.sc.dragging = true; self.salons.sc.vel = 0.0; self.salons.touch = Some(Touch::new(x, y)); }
            Input::Move { x, y } => {
                let Some(t) = self.salons.touch.as_mut() else { return true };
                let dy = y - t.y;
                if !t.moved && ((x - t.sx).abs() > 8.0 || (y - t.sy).abs() > 8.0) { t.moved = true; }
                t.x = x; t.y = y;
                t.samples.push((y, std::time::Instant::now())); if t.samples.len() > 6 { t.samples.remove(0); }
                if t.moved { self.salons.sc.drag(-dy); }
            }
            Input::Up { x, y } => {
                let Some(t) = self.salons.touch.take() else { return true };
                self.salons.sc.dragging = false;
                if t.moved { self.salons.sc.vel = -t.vel().clamp(-8000.0, 8000.0); return true; }
                if let Some(a) = self.hits.iter().rev().find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|(_, a)| a.clone()) { self.act(a); }
                else if self.focus != Focus::None { self.focus = Focus::None; }
            }
            Input::Cancel => { self.salons.touch = None; self.salons.sc.dragging = false; }
            Input::Wheel { dy } => { let s = &mut self.salons.sc; s.offset = (s.offset - dy).clamp(0.0, s.max); }
            _ => return false,
        }
        true
    }

    // ------------------------------------------------------------------ rendu

    fn salons_hit(&mut self, r: Rect, zone: Rect, a: SA) {
        let mut r = r;
        if r.intersect(zone) { self.hits.push((r, Action::Salons(a))); }
    }

    fn salons_champ(&mut self, c: &Canvas, r: Rect, texte: &str, vide: &str, focus: Focus, prefixe: bool, zone: Rect, a: SA) {
        ui::rrect(c, r, 12.0, self.theme.c("background-surface-high"));
        let focused = self.focus == focus;
        ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), 12.0, 1.0, if focused { self.theme.c("text-link") } else { Color::from_argb(20, 255, 255, 255) });
        let mut x = r.left + 14.0;
        if prefixe { self.icons.draw(c, "TextIcon", x, r.top + 14.0, 20.0, self.theme.c("icon-muted")); x += 28.0; }
        let tw = if texte.is_empty() { ui::label_vc(c, &self.text, vide, x, r.top, r.height(), self.st(16.0, 500, "input-placeholder-text-default"), r.right - x - 14.0); 0.0 }
            else { ui::label_vc(c, &self.text, texte, x, r.top, r.height(), self.st(16.0, 500, "input-text-default"), r.right - x - 14.0) };
        if focused && self.blink_on() { ui::fill(c, Rect::from_xywh(x + tw + 1.0, r.top + (r.height() - 20.0) / 2.0, 1.5, 20.0), self.theme.c("text-default")); }
        self.salons_hit(r, zone, a);
    }

    fn salons_etiquette(&self, c: &Canvas, t: &str, y: f32) -> f32 {
        ui::label_vc(c, &self.text, t, 16.0, y, 20.0, self.st(12.0, 700, "text-muted"), self.w - 32.0);
        26.0
    }

    fn salons_para(&self, c: &Canvas, s: &str, st: Style, x: f32, y: f32, w: f32) -> f32 {
        let p = text::simple(&self.text, s, st, w, None, TextAlign::Left);
        p.paint(c, (x, y));
        p.height()
    }

    fn salons_bouton(&mut self, c: &Canvas, r: Rect, label: &str, critique: bool, actif: bool, a: SA) {
        let (bg, fg) = if critique { (self.theme.c("control-critical-primary-background-default"), self.theme.c("control-critical-primary-text-default")) }
            else { (self.theme.c("control-primary-background-default"), self.theme.c("control-primary-text-default")) };
        ui::rrect(c, r, 24.0, if actif { bg } else { ui::alpha(bg, 0.5) });
        ui::label_centered(c, &self.text, label, r, Style::new(16.0, 600, if actif { fg } else { ui::alpha(fg, 0.5) }), Some(1));
        if actif { self.hits.push((r, Action::Salons(a))); }
    }

    fn salons_ligne_interr(&mut self, c: &Canvas, y: f32, titre: &str, desc: &str, on: bool, zone: Rect, a: SA) -> f32 {
        let (w, cw) = (self.w, self.w - 32.0);
        let tw = cw - 24.0 - 54.0 - 12.0;
        let pt = text::simple(&self.text, titre, self.st(16.0, 600, "text-strong"), tw, Some(2), TextAlign::Left);
        let pd = text::simple(&self.text, desc, self.st(13.0, 400, "text-muted"), tw, None, TextAlign::Left);
        let h = (pt.height() + 4.0 + pd.height() + 24.0).max(56.0);
        let r = Rect::from_xywh(16.0, y, cw, h);
        ui::rrect(c, r, 16.0, self.theme.c("background-mod-subtle"));
        pt.paint(c, (r.left + 12.0, r.top + 12.0));
        pd.paint(c, (r.left + 12.0, r.top + 12.0 + pt.height() + 4.0));
        self.conf_switch(c, r.right - 12.0 - 27.0, r.center_y(), on, false);
        let _ = w;
        self.salons_hit(r, zone, a);
        h
    }

    pub(crate) fn draw_salons(&mut self, c: &Canvas) {
        if let Some(mode) = self.salons.mode { self.draw_salons_page(c, mode); }
        if let Some((t, _)) = self.salons.toast.clone() {
            let (w, h) = (self.w, self.h);
            let (tw, _) = ui::measure(&self.text, &t, Style::new(14.0, 600, Color::WHITE));
            let r = Rect::from_xywh(w / 2.0 - tw / 2.0 - 16.0, h - self.inset_bottom - 72.0, tw + 32.0, 32.0);
            ui::rrect(c, r, 16.0, Color::from_argb(230, 30, 31, 34));
            ui::label_centered(c, &self.text, &t, r, Style::new(14.0, 600, Color::WHITE), Some(1));
        }
    }

    fn draw_salons_page(&mut self, c: &Canvas, mode: Mode) {
        let Some(g) = self.salons.guild.and_then(|g| self.store.guild(g).cloned()) else { return };
        let (w, h) = (self.w, self.h);
        let v = self.salons.anim.value.clamp(0.0, 1.0);
        let top = self.inset_top;
        let kind = self.salons_kind();
        let categorie = kind == ChannelType::GuildCategory;
        let existant = match mode { Mode::Modifier(id) => self.store.channel(id).cloned(), _ => None };
        let (busy, erreur) = (self.salons.busy, self.salons.erreur.clone());
        self.hits.clear();
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb((v * 90.0) as u8, 0, 0, 0));
        c.save();
        c.translate((0.0, h * (1.0 - v)));
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), self.theme.c("background-base-lower"));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Salons(SA::Neutral)));
        let kb = self.keyboard;
        let bottom = if kb > 0.0 { h - kb } else { h };
        let bar_h = 72.0 + if kb > 0.0 { 0.0 } else { self.inset_bottom };
        let zone_bas = bottom - bar_h;
        let zone_haut = top + HDR;
        let zone = Rect::from_ltrb(0.0, zone_haut, w, zone_bas);
        c.save();
        c.clip_rect(zone, None, true);
        let mut y = zone_haut + 8.0 - self.salons.sc.offset;
        let debut = y;
        let cw = w - 32.0;
        let radio = |s: &Self, c: &Canvas, cx: f32, cy: f32, on: bool| {
            ui::circle(c, cx, cy, 10.0, if on { s.theme.c("background-brand") } else { ui::alpha(s.theme.c("text-muted"), 0.6) });
            ui::circle(c, cx, cy, if on { 4.5 } else { 8.5 }, if on { Color::WHITE } else { s.theme.c("background-mod-subtle") });
        };
        match mode {
            Mode::Creer { .. } => {
                if !categorie {
                    y += self.salons_etiquette(c, "TYPE DE SALON", y);
                    let mut types = vec![(0u8, "TextIcon", "Texte", "Envoie des messages, des images, des GIF, des émojis, des avis et des blagues"),
                        (2, "VoiceNormalIcon", "Vocal", "Passe du temps ensemble à l’aide de la voix, de la vidéo et du partage d’écran")];
                    if g.features.iter().any(|f| f == "NEWS" || f == "COMMUNITY") { types.push((5, "AnnouncementsIcon", "Annonces", "Les messages importants à partager avec les membres qui suivent ce salon")); }
                    for (k, ic, nom, desc) in types {
                        let pd = text::simple(&self.text, desc, self.st(13.0, 400, "text-muted"), cw - 56.0 - 44.0, None, TextAlign::Left);
                        let rh = (pd.height() + 22.0 + 20.0 + 12.0).max(64.0);
                        let r = Rect::from_xywh(16.0, y, cw, rh);
                        ui::rrect(c, r, 12.0, self.theme.c("background-surface-high"));
                        self.icons.draw(c, ic, r.left + 14.0, r.top + 14.0, 24.0, self.theme.c("icon-default"));
                        ui::label_vc(c, &self.text, nom, r.left + 52.0, r.top + 10.0, 22.0, self.st(16.0, 600, "text-strong"), cw - 56.0 - 44.0);
                        pd.paint(c, (r.left + 52.0, r.top + 34.0));
                        radio(self, c, r.right - 26.0, r.center_y(), self.salons.kind == k);
                        self.salons_hit(r, zone, SA::Type(k));
                        y += rh + 8.0;
                    }
                    y += 12.0;
                }
                y += self.salons_etiquette(c, if categorie { "NOM DE LA CATÉGORIE" } else { "NOM DU SALON" }, y);
                let nom = self.salons.nom.clone();
                self.salons_champ(c, Rect::from_xywh(16.0, y, cw, 48.0), &nom, if categorie { "Nouvelle catégorie" } else { "nouveau-salon" }, Focus::SalonNom, !categorie && kind != ChannelType::GuildVoice, zone, SA::FocusNom);
                y += 48.0 + 18.0;
                if !categorie {
                    y += self.salons_etiquette(c, "CATÉGORIE", y);
                    let cats: Vec<Channel> = { let mut v: Vec<Channel> = g.channels.iter().filter(|x| x.kind == ChannelType::GuildCategory).cloned().collect(); v.sort_by_key(|x| (x.position, x.id)); v };
                    let nom_cat = self.salons.parent.and_then(|p| cats.iter().find(|x| x.id == p)).and_then(|x| x.name.clone()).unwrap_or_else(|| "Aucune catégorie".into());
                    let r = Rect::from_xywh(16.0, y, cw, 52.0);
                    ui::rrect(c, r, 12.0, self.theme.c("background-surface-high"));
                    self.icons.draw(c, "FolderIcon", r.left + 14.0, r.top + 14.0, 24.0, self.theme.c("icon-default"));
                    ui::label_vc(c, &self.text, &nom_cat, r.left + 50.0, r.top, 52.0, self.st(16.0, 500, "text-strong"), cw - 50.0 - 44.0);
                    self.icons.draw(c, "ChevronSmallRightIcon", r.right - 36.0, r.top + 14.0, 24.0, self.theme.c("icon-muted"));
                    self.salons_hit(r, zone, SA::CatOuvrir);
                    y += 52.0 + 8.0;
                    if self.salons.cat_ouverte {
                        let mut choix: Vec<(Option<Id>, String)> = vec![(None, "Aucune catégorie".into())];
                        choix.extend(cats.iter().map(|x| (Some(x.id), x.name.clone().unwrap_or_default())));
                        let lr = Rect::from_xywh(16.0, y, cw, choix.len() as f32 * 48.0);
                        ui::rrect(c, lr, 12.0, self.theme.c("background-mod-subtle"));
                        for (k, (p, nom)) in choix.into_iter().enumerate() {
                            let rr = Rect::from_xywh(lr.left, lr.top + k as f32 * 48.0, lr.width(), 48.0);
                            ui::label_vc(c, &self.text, &nom, rr.left + 16.0, rr.top, 48.0, self.st(15.0, 500, "text-strong"), rr.width() - 80.0);
                            radio(self, c, rr.right - 26.0, rr.center_y(), self.salons.parent == p);
                            self.salons_hit(rr, zone, SA::Cat(p));
                        }
                        y += lr.height() + 8.0;
                    }
                    y += 10.0;
                }
                let desc = if categorie { "Seuls les membres et rôles sélectionnés pourront voir cette catégorie. Les salons synchronisés suivront." }
                    else { "Seuls les membres et rôles sélectionnés pourront voir ce salon." };
                y += self.salons_ligne_interr(c, y, if categorie { "Catégorie privée" } else { "Salon privé" }, desc, self.salons.prive, zone, SA::Prive) + 12.0;
            }
            Mode::Modifier(_) => {
                y += self.salons_etiquette(c, if categorie { "NOM DE LA CATÉGORIE" } else { "NOM DU SALON" }, y);
                let nom = self.salons.nom.clone();
                self.salons_champ(c, Rect::from_xywh(16.0, y, cw, 48.0), &nom, "nom-du-salon", Focus::SalonNom, !categorie && kind != ChannelType::GuildVoice, zone, SA::FocusNom);
                y += 48.0 + 18.0;
                if matches!(kind, ChannelType::GuildText | ChannelType::GuildAnnouncement | ChannelType::GuildForum | ChannelType::GuildMedia) {
                    y += self.salons_etiquette(c, "SUJET DU SALON", y);
                    let sujet = self.salons.sujet.clone();
                    self.salons_champ(c, Rect::from_xywh(16.0, y, cw, 48.0), &sujet, "Dis aux membres de quoi parle ce salon", Focus::SalonSujet, false, zone, SA::FocusSujet);
                    y += 48.0 + 18.0;
                }
                if kind == ChannelType::GuildText {
                    y += self.salons_etiquette(c, "MODE LENT", y);
                    let r = Rect::from_xywh(16.0, y, cw, 56.0);
                    ui::rrect(c, r, 12.0, self.theme.c("background-surface-high"));
                    let lent = libelle_lent(PALIERS[self.salons.lent.min(PALIERS.len() - 1)]);
                    ui::label_centered(c, &self.text, &lent, r, self.st(16.0, 600, "text-strong"), Some(1));
                    for (k, (sym, a)) in [("−", SA::LentMoins), ("+", SA::LentPlus)].into_iter().enumerate() {
                        let br = Rect::from_xywh(if k == 0 { r.left + 8.0 } else { r.right - 8.0 - 40.0 }, r.top + 8.0, 40.0, 40.0);
                        ui::rrect(c, br, 20.0, self.theme.c("control-secondary-background-default"));
                        ui::label_centered(c, &self.text, sym, br, self.st(22.0, 600, "control-secondary-text-default"), Some(1));
                        self.salons_hit(br.with_outset((4.0, 4.0)), zone, a);
                    }
                    y += 56.0 + 8.0;
                    y += self.salons_para(c, "Les membres devront attendre ce délai entre deux messages, sauf s’ils peuvent gérer le salon ou les messages.", self.st(13.0, 400, "text-muted"), 20.0, y, cw - 8.0) + 18.0;
                }
                if matches!(kind, ChannelType::GuildText | ChannelType::GuildAnnouncement) {
                    y += self.salons_ligne_interr(c, y, "Salon soumis à une limite d’âge", "Les utilisateurs devront confirmer qu’ils ont l’âge requis pour voir le contenu de ce salon.", self.salons.nsfw, zone, SA::Nsfw) + 18.0;
                }
                let r = Rect::from_xywh(16.0, y, cw, 52.0);
                ui::rrect(c, r, 16.0, self.theme.c("background-mod-subtle"));
                self.icons.draw(c, "TrashIcon", r.left + 14.0, r.top + 14.0, 24.0, self.theme.c("text-feedback-critical"));
                ui::label_vc(c, &self.text, if categorie { "Supprimer la catégorie" } else { "Supprimer le salon" }, r.left + 50.0, r.top, 52.0, self.st(16.0, 600, "text-feedback-critical"), cw - 64.0);
                self.salons_hit(r, zone, SA::Supprimer);
                y += 52.0 + 12.0;
            }
        }
        if let Some(e) = &erreur { y += self.salons_para(c, e, self.st(14.0, 500, "text-feedback-critical"), 16.0, y, cw) + 8.0; }
        self.salons.sc.max = (y - debut - (zone_bas - zone_haut) + 24.0).max(0.0);
        c.restore();
        // barre du bas
        ui::fill(c, Rect::from_ltrb(0.0, zone_bas, w, bottom), self.theme.c("background-base-lowest"));
        ui::fill(c, Rect::from_xywh(0.0, zone_bas, w, 0.9), self.theme.c("background-mod-subtle"));
        let br = Rect::from_xywh(16.0, zone_bas + 12.0, cw, 48.0);
        let (label, ok) = match mode {
            Mode::Creer { categorie } => (if busy { "Création…" } else if categorie { "Créer une catégorie" } else { "Créer un salon" }, !normaliser_nom(kind, &self.salons.nom).is_empty() && !busy),
            Mode::Modifier(_) => ("Enregistrer", !normaliser_nom(kind, &self.salons.nom).is_empty()),
        };
        self.salons_bouton(c, br, label, false, ok, SA::Valider);
        // en-tête
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, zone_haut), self.theme.c("background-base-lower"));
        self.icons.draw(c, "ArrowLargeLeftIcon", 16.0, top + 16.0, 24.0, self.theme.c("icon-default"));
        self.hits.push((Rect::from_xywh(0.0, top, 56.0, HDR), Action::Salons(SA::Close)));
        let titre = match mode {
            Mode::Creer { categorie: true } => "Créer une catégorie".to_string(),
            Mode::Creer { .. } => "Créer un salon".to_string(),
            Mode::Modifier(_) => format!("Modifier {}", existant.as_ref().and_then(|x| x.name.clone()).unwrap_or_default()),
        };
        ui::label_vc(c, &self.text, &titre, 60.0, top, HDR, self.st(18.0, 700, "text-strong"), w - 76.0);
        // confirmation de suppression
        if self.salons.confirmer {
            ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb(160, 0, 0, 0));
            self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Salons(SA::AnnulerSuppr)));
            let nom = existant.as_ref().and_then(|x| x.name.clone()).unwrap_or_default();
            let (titre, msg) = if categorie { ("Supprimer la catégorie".to_string(), format!("Es-tu sûr(e) de vouloir supprimer la catégorie {nom} ? Ses salons ne seront pas supprimés. Cette action est irréversible.")) }
                else { ("Supprimer le salon".to_string(), format!("Es-tu sûr(e) de vouloir supprimer #{nom} ? Cette action est irréversible.")) };
            let dw = w - 48.0;
            let pt = text::simple(&self.text, &titre, self.st(20.0, 700, "text-strong"), dw - 48.0, None, TextAlign::Left);
            let pm = text::simple(&self.text, &msg, self.st(15.0, 400, "text-default"), dw - 48.0, None, TextAlign::Left);
            let dh = 24.0 + pt.height() + 12.0 + pm.height() + 20.0 + 48.0 + 8.0 + 48.0 + 24.0;
            let dr = Rect::from_xywh(24.0, (h - dh) / 2.0, dw, dh);
            ui::rrect(c, dr, 24.0, self.theme.c("background-surface-high"));
            self.hits.push((dr, Action::Salons(SA::Neutral)));
            pt.paint(c, (dr.left + 24.0, dr.top + 24.0));
            pm.paint(c, (dr.left + 24.0, dr.top + 24.0 + pt.height() + 12.0));
            let by = dr.top + 24.0 + pt.height() + 12.0 + pm.height() + 20.0;
            self.salons_bouton(c, Rect::from_xywh(dr.left + 24.0, by, dw - 48.0, 48.0), "Supprimer", true, true, SA::ConfirmerSuppr);
            let ar = Rect::from_xywh(dr.left + 24.0, by + 56.0, dw - 48.0, 48.0);
            ui::rrect(c, ar, 24.0, self.theme.c("control-secondary-background-default"));
            ui::label_centered(c, &self.text, "Annuler", ar, self.st(16.0, 600, "control-secondary-text-default"), Some(1));
            self.hits.push((ar, Action::Salons(SA::AnnulerSuppr)));
        }
        c.restore();
    }

    /// Étapes de capture : `salons:creer[:categorie|:vocal|:prive|:cat]`, `salons:modifier:<salon>`, `salons:suppr:<salon>`, `salons:nom:<texte>`, `salons:erreur:<texte>`.
    pub fn salons_test_step(&mut self, s: &str) -> bool {
        let p: Vec<&str> = s.splitn(3, ':').collect();
        if p[0] != "salons" { return false; }
        let premier = self.store.guilds.first().map(|g| g.id);
        match p.as_slice() {
            ["salons", "creer"] => { if let Some(g) = premier { self.salons_creer(g, false); } }
            ["salons", "creer", "categorie"] => { if let Some(g) = premier { self.salons_creer(g, true); } }
            ["salons", "creer", "vocal"] => { if let Some(g) = premier { self.salons_creer(g, false); self.salons.kind = 2; } }
            ["salons", "creer", "prive"] => { if let Some(g) = premier { self.salons_creer(g, false); self.salons.prive = true; self.salons.nom = "reunion".into(); } }
            ["salons", "creer", "cat"] => { if let Some(g) = premier { self.salons_creer(g, false); self.salons.cat_ouverte = true; } }
            ["salons", "modifier", n] => { let id = self.store.guilds.iter().flat_map(|g| g.channels.iter()).find(|c| c.name.as_deref() == Some(*n)).map(|c| c.id); if let Some(id) = id { self.salons_modifier(id); } }
            ["salons", "suppr", n] => { let id = self.store.guilds.iter().flat_map(|g| g.channels.iter()).find(|c| c.name.as_deref() == Some(*n)).map(|c| c.id); if let Some(id) = id { self.salons_modifier(id); self.salons.confirmer = true; } }
            ["salons", "nom", t] => self.salons.nom = t.to_string(),
            ["salons", "erreur", t] => self.salons.erreur = Some(t.to_string()),
            ["salons", "valider"] => self.salons_act(SA::Valider),
            ["salons", "dupliquer", n] => { let id = self.store.guilds.iter().flat_map(|g| g.channels.iter()).find(|c| c.name.as_deref() == Some(*n)).map(|c| c.id); if let Some(id) = id { self.salons_dupliquer(id); } }
            _ => return false,
        }
        self.salons.anim.value = self.salons.anim.target; self.salons.anim.vel = 0.0;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn salon(kind: ChannelType) -> Channel {
        Channel { id: Id(5), kind, guild_id: Some(Id(1)), name: Some("general".into()), topic: Some("Bienvenue".into()), nsfw: false, rate_limit_per_user: 10, parent_id: Some(Id(3)),
            permission_overwrites: vec![json!({ "id": "1", "type": 0, "allow": "0", "deny": "1024" })], ..Default::default() }
    }

    #[test]
    fn noms_normalises() {
        assert_eq!(normaliser_nom(ChannelType::GuildText, "  Mon  Salon Cool "), "mon-salon-cool");
        assert_eq!(normaliser_nom(ChannelType::GuildVoice, " Salle de Jeu "), "Salle de Jeu");
        assert_eq!(normaliser_nom(ChannelType::GuildCategory, "Infos"), "Infos");
        assert_eq!(normaliser_nom(ChannelType::GuildText, &"a".repeat(300)).chars().count(), NOM_MAX);
    }

    #[test]
    fn creation_de_salon() {
        let b = corps_creation(Id(1), ChannelType::GuildText, "Nouveau Salon", Some(Id(3)), false);
        assert_eq!(b, json!({ "name": "nouveau-salon", "type": 0, "permission_overwrites": [], "parent_id": "3" }));
        let b = corps_creation(Id(1), ChannelType::GuildVoice, "Vocal", None, true);
        assert_eq!(b, json!({ "name": "Vocal", "type": 2, "permission_overwrites": [{ "id": "1", "type": 0, "allow": "0", "deny": "1024" }] }));
    }

    #[test]
    fn creation_de_categorie_sans_parent() {
        let b = corps_creation(Id(1), ChannelType::GuildCategory, "Infos", Some(Id(3)), false);
        assert_eq!(b, json!({ "name": "Infos", "type": 4, "permission_overwrites": [] }));
    }

    #[test]
    fn duplication_reprend_les_parametres() {
        let b = corps_duplication(&salon(ChannelType::GuildText));
        assert_eq!(b, json!({ "name": "general", "type": 0, "permission_overwrites": [{ "id": "1", "type": 0, "allow": "0", "deny": "1024" }],
            "parent_id": "3", "topic": "Bienvenue", "nsfw": false, "rate_limit_per_user": 10 }));
        let v = corps_duplication(&salon(ChannelType::GuildVoice));
        assert!(v.get("topic").is_none() && v.get("rate_limit_per_user").is_none() && v["type"] == 2);
    }

    #[test]
    fn modification_seulement_des_champs_changes() {
        let s = salon(ChannelType::GuildText);
        assert_eq!(corps_modification(&s, "general", "Bienvenue", 10, false), None);
        assert_eq!(corps_modification(&s, "Nouveau Nom", "Bienvenue", 10, false), Some(json!({ "name": "nouveau-nom" })));
        assert_eq!(corps_modification(&s, "general", "", 0, true), Some(json!({ "topic": "", "rate_limit_per_user": 0, "nsfw": true })));
        // un salon vocal ne porte ni sujet ni mode lent
        assert_eq!(corps_modification(&salon(ChannelType::GuildVoice), "general", "autre", 30, true), None);
    }

    #[test]
    fn modification_locale_et_paliers() {
        let mut s = salon(ChannelType::GuildText);
        appliquer_modification(&mut s, &json!({ "name": "x", "topic": "", "rate_limit_per_user": 5, "nsfw": true }));
        assert_eq!((s.name.as_deref(), s.topic.clone(), s.rate_limit_per_user, s.nsfw), (Some("x"), None, 5, true));
        assert_eq!(indice_lent(0), 0);
        assert_eq!(PALIERS[indice_lent(600)], 600);
        assert_eq!(PALIERS[indice_lent(45)], 30);
        assert_eq!(libelle_lent(0), "Désactivé");
        assert_eq!(libelle_lent(90), "1 min");
        assert_eq!(libelle_lent(7200), "2 h");
    }

    #[test]
    fn chemins_autorises() {
        use phx_core::chemin_salon_permis as ok;
        assert!(ok(Id(1), "POST", "/guilds/1/channels"));
        assert!(!ok(Id(1), "POST", "/guilds/2/channels"));
        assert!(ok(Id(1), "PATCH", "/channels/55"));
        assert!(ok(Id(1), "DELETE", "/channels/55"));
        assert!(!ok(Id(1), "DELETE", "/channels/55/messages/3"));
        assert!(!ok(Id(1), "GET", "/channels/55"));
    }
}
