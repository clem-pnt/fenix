//! Onglet Vous : choix du statut (en ligne, inactif, ne pas déranger, invisible, statut perso),
//! écran Paramètres (Apparence : thème et taille du texte ; déconnexion).
use super::*;
use skia_safe::Point;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum SA {
    OpenStatus, SetStatus(&'static str), FocusCustom, SaveCustom, ClearCustom, CloseSheet,
    Avatar, Compte, Modifier(Edition), Champ(usize), Enregistrer, Effacer(usize), Oeil(usize), Avertir, FermerAvis,
    ModifierProfil, OpenSettings, Ouvrir(&'static str), CloseSettings, Appearance, Theme(&'static str), Zoom(u8), LectureAuto, Langues, Langue(&'static str), Appareils, AskSession(String), AskSessions, ConfirmSessions, CancelSessions, AskLogout, CancelLogout, Logout, RechercherMaj, Version, Info, Neutral,
    Conf(super::confidentialite::CA),
    Push(super::notifpush::PA),
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Page { Main, Appearance, Langue, Compte, Appareils, Edition(Edition), Conf(super::confidentialite::ConfPage), Notifications }

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Edition { Affichage, Utilisateur, MotDePasse }

impl Edition {
    fn titre(self) -> &'static str { match self {
        Self::Affichage => "Profil", Self::Utilisateur => "Nom d'utilisateur", Self::MotDePasse => "Mot de passe",
    } }
    fn champs(self) -> &'static [&'static str] { match self {
        Self::Affichage => &["Nom d'affichage", "Pronoms", "À propos de moi"],
        Self::Utilisateur => &["Nom d'utilisateur", "Mot de passe actuel"],
        Self::MotDePasse => &["Mot de passe actuel *", "Nouveau mot de passe *"],
    } }
}

/// Préférences gardées avec le cache local.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Prefs { pub lecture_auto: bool, pub theme: String, pub zoom: f32, pub refus_vus: Vec<Id>,
    /// Commandes slash récentes par serveur (`Id(0)` : MP), 10 au plus, la plus récente d'abord.
    pub commandes_recentes: Vec<(Id, Vec<String>)>,
    /// Dossiers du rail ouverts (identifiants) ; absent = fermé.
    pub dossiers_ouverts: Vec<i64>,
    /// Langue de l'interface (`fr`, `en`).
    pub langue: String }
impl Default for Prefs { fn default() -> Self { Prefs { lecture_auto: true, theme: "flamme".into(), zoom: 1.0, refus_vus: vec![], commandes_recentes: vec![], dossiers_ouverts: vec![], langue: "fr".into() } } }

pub(crate) struct SettingsUi {
    sheet: bool,
    sheet_anim: Spring,
    pub custom: String,
    page: Option<Page>,
    page_anim: Spring,
    confirm_logout: bool,
    /// Page Appareils : None = chargement, Some = résultat de `GET /auth/sessions`.
    sessions: Option<Result<Vec<SessionInfo>, String>>,
    /// Confirmation en cours : Some(Some(hash)) = un appareil, Some(None) = tous les autres.
    confirm_session: Option<Option<String>>,
    pub scroll: Scroll,
    parent_scrolls: Vec<Scroll>,
    yeux: [bool; 2],
    password_required: bool,
    avatar: Option<(Image, String)>,
    selection_avatar: bool,
    bio: String,
    bio_modifiee: bool,
    pronoms: Option<String>,
    pronoms_modifies: bool,
    avis: bool,
    pub(super) champs: [String; 3],
    erreur: String,
    envoi: bool,
    pub lecture_auto: bool,
    pub zoom: f32,
}
impl Default for SettingsUi {
    fn default() -> Self { SettingsUi { sheet: false, sheet_anim: Spring::new(0.0), custom: String::new(), page: None, page_anim: Spring::new(0.0), confirm_logout: false, sessions: None, confirm_session: None, scroll: Scroll::default(), parent_scrolls: Vec::new(), yeux: [false; 2], password_required: false, avatar: None, selection_avatar: false, bio: String::new(), bio_modifiee: false, pronoms: None, pronoms_modifies: false, avis: false, champs: Default::default(), erreur: String::new(), envoi: false, lecture_auto: true, zoom: 1.0 } }
}

const ZOOMS: [(f32, &str); 4] = [(0.9, "Petite"), (1.0, "Normale"), (1.15, "Grande"), (1.3, "Très grande")];
use crate::theme::THEMES;
const ROW: f32 = 52.0;

impl App {
    pub(super) fn parametres_opaques(&self) -> bool {
        self.set.page.is_some() && self.set.page_anim.value >= 1.0
    }
    pub(crate) fn settings_open(&self) -> bool { self.set.sheet || self.set.page.is_some() }
    pub(crate) fn settings_step(&mut self, dt: f32) -> bool {
        let a = self.set.sheet_anim.step(dt) | self.set.page_anim.step(dt);
        if self.set.sheet_anim.value == 0.0 && self.set.sheet_anim.target == 0.0 { self.set.sheet = false; }
        if self.set.page_anim.value == 0.0 && self.set.page_anim.target == 0.0 { self.set.page = None; }
        a
    }
    pub(crate) fn settings_settle(&mut self) {
        for s in [&mut self.set.sheet_anim, &mut self.set.page_anim] { s.value = s.target; s.vel = 0.0; }
        if self.set.sheet_anim.target == 0.0 { self.set.sheet = false; }
        if self.set.page_anim.target == 0.0 { self.set.page = None; }
    }
    pub(super) fn ouvrir_page_conf(&mut self, p: super::confidentialite::ConfPage) { self.ouvrir_sous_page(Page::Conf(p)); }
    pub(crate) fn settings_back(&mut self) -> bool {
        if self.set.envoi { return true; }
        if self.conf_dialogue_ouvert() { self.conf_fermer_dialogue(); return true; }
        if self.set.avis { self.set.avis = false; return true; }
        if self.set.confirm_logout { self.set.confirm_logout = false; return true; }
        if self.set.confirm_session.is_some() { self.set.confirm_session = None; return true; }
        if self.set.sheet && self.set.sheet_anim.target > 0.0 { if self.focus == Focus::CustomStatus { self.focus = Focus::None; } self.set.sheet_anim.target = 0.0; return true; }
        match self.set.page {
            Some(Page::Edition(_)) => {
                self.set.champs = Default::default(); self.focus = Focus::None;
                self.revenir_page(Page::Compte); true
            }
            // Compte ouvert depuis Appareils (lien « changer ton mot de passe ») : la pile compte deux niveaux.
            Some(Page::Compte) if self.set.parent_scrolls.len() >= 2 => { self.revenir_page(Page::Appareils); true }
            Some(Page::Conf(p)) => { self.revenir_page(p.parent().map(Page::Conf).unwrap_or(Page::Main)); true }
            Some(Page::Compte) | Some(Page::Appearance) | Some(Page::Appareils) | Some(Page::Notifications) => { self.revenir_page(Page::Main); true }
            Some(Page::Main) if self.set.page_anim.target > 0.0 => { self.set.page_anim.target = 0.0; true }
            _ => false,
        }
    }

    pub fn prefs(&self) -> Prefs { Prefs { lecture_auto: self.set.lecture_auto, theme: self.theme.name.to_string(), zoom: self.set.zoom, refus_vus: self.cand.refus_vus.iter().copied().collect(),
        dossiers_ouverts: self.gui.dossiers_ouverts.clone(), langue: crate::i18n::courante().into(),
        commandes_recentes: { let mut v: Vec<_> = self.slash.recents.iter().filter(|(_, l)| !l.is_empty()).map(|(g, l)| (*g, l.clone())).collect(); v.sort_by_key(|(g, _)| g.0); v } } }
    pub fn apply_prefs(&mut self, p: &Prefs) {
        let name = crate::theme::normaliser(&p.theme);
        if self.theme.name != name { self.theme = Theme::load(name); }
        let z = p.zoom.clamp(0.8, 1.5);
        self.font_scale = self.font_scale / self.set.zoom * z;
        self.set.zoom = z;
        self.set.lecture_auto = p.lecture_auto;
        self.cand.refus_vus.extend(p.refus_vus.iter().copied());
        for (g, l) in &p.commandes_recentes { let mut l = l.clone(); l.truncate(slash::RECENTS_MAX); self.slash.recents.insert(*g, l); }
        self.gui.dossiers_ouverts = p.dossiers_ouverts.clone();
        crate::i18n::definir(&p.langue);
        self.layouts2.clear();
    }

    pub(super) fn ouvrir_sous_page(&mut self, page: Page) {
        self.set.scroll.vel = 0.0;
        self.set.parent_scrolls.push(std::mem::take(&mut self.set.scroll));
        self.set.page = Some(page);
    }

    fn revenir_page(&mut self, page: Page) {
        self.set.scroll = self.set.parent_scrolls.pop().unwrap_or_default();
        self.set.page = Some(page);
    }

    pub fn ouvrir_parametres(&mut self, compte: bool) {
        self.settings_act(SA::OpenSettings);
        if compte { self.settings_act(SA::Compte); }
    }

    pub(super) fn type_champ_compte(&self, i: usize) -> i32 {
        if self.set.page == Some(Page::Edition(Edition::Utilisateur)) && i == 1 || self.set.page == Some(Page::Edition(Edition::MotDePasse)) { 2 } else { 0 }
    }

    pub(super) fn valider_champ_compte(&mut self, i: usize) {
        if let Some(Page::Edition(e)) = self.set.page {
            if i + 1 < e.champs().len() && (e != Edition::Utilisateur || self.set.password_required) { self.focus = Focus::Compte(i + 1); }
            else { self.enregistrer_compte(); }
        }
    }

    fn enregistrer_compte(&mut self) {
        let Some(Page::Edition(e)) = self.set.page else { return };
        if self.set.envoi { return; }
        let [premier, second, _] = &self.set.champs;
        let body = match e {
            Edition::Affichage => {
                let mut body = serde_json::json!({});
                if let Some((_, avatar)) = &self.set.avatar { body["avatar"] = avatar.clone().into(); }
                if self.store.me.as_ref().and_then(|u| u.global_name.as_deref()).unwrap_or("") != premier { body["global_name"] = serde_json::json!((!premier.is_empty()).then_some(premier)); }
                if body.as_object().unwrap().is_empty() {
                    if self.envoyer_profil() { return; }
                    self.settings_back(); return;
                }
                body
            }
            Edition::Utilisateur => {
                if self.store.me.as_ref().is_some_and(|me| &me.username == premier) { return; }
                let mut data = serde_json::json!({"username": premier});
                if self.set.password_required { data["password"] = second.clone().into(); }
                data
            }
            Edition::MotDePasse => {
                if premier.is_empty() || second.is_empty() { return; }
                if second.chars().count() < 8 {
                    self.set.erreur = "Le nouveau mot de passe doit contenir au moins 8 caractères.".into(); return;
                }
                serde_json::json!({"password": premier, "new_password": second})
            }
        };
        self.set.erreur.clear();
        self.focus = Focus::None;
        self.set.envoi = true;
        self.cmd(Command::PatchMe { body });
    }

    pub(super) fn avatar_enregistre(&mut self) { self.set.avatar = None; }
    fn pronoms_changes(&self) -> bool {
        self.set.pronoms_modifies && self.set.pronoms.as_deref().unwrap_or("") != self.set.champs[1]
    }
    pub(super) fn limiter_bio(&mut self) {
        self.creer_limiter();
        self.salons_limiter();
        self.ps_limiter();
        self.evts_limiter();
        self.cand_limiter();
        if self.focus == Focus::Compte(2) {
            if let Some((fin, _)) = self.set.champs[2].char_indices().nth(190) { self.set.champs[2].truncate(fin); }
        }
    }
    pub(super) fn avatar_choisi(&mut self, fichiers: &[attach::Picked]) -> bool {
        if !std::mem::take(&mut self.set.selection_avatar) { return false; }
        if self.set.page != Some(Page::Edition(Edition::Affichage)) { return true; }
        let Some(f) = fichiers.first() else { return true };
        let avatar = image_carree(f);
        if avatar.is_some() { self.set.avatar = avatar; self.set.erreur.clear(); }
        else { self.set.erreur = "Image illisible.".into(); }
        true
    }
    fn envoyer_profil(&mut self) -> bool {
        let mut body = serde_json::json!({});
        if self.pronoms_changes() { body["pronouns"] = self.set.champs[1].clone().into(); }
        if self.set.bio_modifiee && self.set.bio != self.set.champs[2] { body["bio"] = self.set.champs[2].clone().into(); }
        if body.as_object().unwrap().is_empty() { return false; }
        self.focus = Focus::None;
        self.set.envoi = true;
        self.set.erreur.clear();
        self.cmd(Command::PatchProfile { body });
        true
    }

    pub(super) fn settings_profile_loaded(&mut self, user: Id, profile: &UserProfile) {
        if self.set.page == Some(Page::Edition(Edition::Affichage)) && self.store.me.as_ref().map(|u| u.id) == Some(user) {
            let value = profile.user_profile.as_ref().and_then(|m| m.pronouns.clone()).unwrap_or_default();
            if !self.set.pronoms_modifies { self.set.champs[1] = value.clone(); }
            self.set.pronoms = Some(value);
            self.set.bio = profile.user_profile.as_ref().and_then(|m| m.bio.clone()).unwrap_or_default();
            if !self.set.bio_modifiee { self.set.champs[2] = self.set.bio.clone(); }
        }
    }

    pub(super) fn settings_scrollable(&self) -> bool {
        self.set.page.is_some() && self.set.scroll.max > 0.0 && !self.set.confirm_logout && self.set.confirm_session.is_none() && !self.set.sheet && !self.set.avis && !self.conf_dialogue_ouvert()
    }

    pub(super) fn reponse_compte(&mut self, erreur: Option<String>) {
        self.set.envoi = false;
        if erreur.is_none() && self.set.page == Some(Page::Edition(Edition::Affichage)) && self.envoyer_profil() { return; }
        if matches!(self.set.page, Some(Page::Edition(_))) {
            if let Some(message) = erreur { self.set.erreur = message; } else { self.settings_back(); }
        }
    }

    pub(super) fn champ_mut(&mut self, i: usize) -> Option<&mut String> {
        if self.set.envoi { return None; }
        if i == 1 && self.set.page == Some(Page::Edition(Edition::Affichage)) { self.set.pronoms_modifies = true; }
        if i == 2 { self.set.bio_modifiee = true; }
        self.set.champs.get_mut(i)
    }

    pub(super) fn compte_password_required(&mut self) { self.set.password_required = true; self.focus = Focus::Compte(1); }
    pub(super) fn profil_enregistre(&mut self) { self.set.pronoms_modifies = false; self.set.bio_modifiee = false; self.reponse_compte(None); }

    fn my_status(&self) -> String { self.store.me.as_ref().map(|m| self.store.status(m.id).to_string()).unwrap_or_else(|| "online".into()) }
    fn my_custom(&self) -> Option<String> {
        let me = self.store.me.as_ref()?.id;
        self.store.activities.get(&me)?.iter().find(|a| a.kind == 4).and_then(|a| a.state.clone()).filter(|s| !s.is_empty())
    }
    fn push_status(&mut self, status: &str, custom: Option<String>) {
        if let Some(me) = self.store.me.as_ref().map(|m| m.id) {
            self.store.presences.insert(me, status.to_string());
            let acts = self.store.activities.entry(me).or_default();
            if let Some(c) = &custom {
                acts.retain(|a| a.kind != 4);
                if !c.is_empty() { acts.push(Activity { kind: 4, name: "Custom Status".into(), state: Some(c.clone()), ..Default::default() }); }
            }
            self.store.version += 1;
        }
        self.cmd(Command::SetStatus { status: status.to_string(), custom });
    }

    pub(crate) fn settings_act(&mut self, a: SA) {
        match a {
            SA::Compte => self.ouvrir_sous_page(Page::Compte),
            SA::Conf(a) => self.conf_act(a),
            SA::Push(a) => self.push_act(a),
            SA::Appareils => {
                // une seule requête à l'ouverture (touche sur l'erreur : nouvel essai)
                if self.set.page != Some(Page::Appareils) { self.ouvrir_sous_page(Page::Appareils); }
                self.set.sessions = None;
                self.cmd(Command::FetchSessions);
            }
            SA::AskSession(h) => self.set.confirm_session = Some(Some(h)),
            SA::AskSessions => self.set.confirm_session = Some(None),
            SA::CancelSessions => self.set.confirm_session = None,
            SA::ConfirmSessions => {
                let Some(choix) = self.set.confirm_session.take() else { return };
                let hashes = match choix {
                    Some(h) => vec![h],
                    None => { let cur = self.appareil_actuel(); self.sessions_liste().into_iter().enumerate().filter(|(i, _)| Some(*i) != cur).map(|(_, s)| s.id_hash).collect() }
                };
                if !hashes.is_empty() { self.set.sessions = None; self.cmd(Command::LogoutSessions { hashes }); }
            }
            SA::Modifier(edition) => {
                if self.set.envoi { return; }
                self.set.champs = Default::default();
                if let Some(me) = &self.store.me {
                    self.set.champs[0] = match edition {
                        Edition::Affichage => me.global_name.clone().unwrap_or_default(),
                        Edition::Utilisateur => me.username.clone(), Edition::MotDePasse => String::new(),
                    };
                }
                self.set.erreur.clear();
                self.set.yeux = [false; 2];
                self.set.password_required = false;
                self.set.bio.clear(); self.set.bio_modifiee = false; self.set.avatar = None;
                self.set.pronoms = None;
                self.set.pronoms_modifies = false;
                self.ouvrir_sous_page(Page::Edition(edition));
                if edition == Edition::Utilisateur { self.focus = Focus::Compte(0); }
                if edition == Edition::Affichage {
                    if let Some(me) = &self.store.me { self.cmd(Command::FetchProfile { user: me.id, guild: None }); }
                }
            }
            SA::Avatar => if !self.set.envoi { self.set.selection_avatar = true; self.attach_act(attach::AttachAction::Pick(attach::PickKind::Image)); }
            SA::Champ(i) => if !self.set.envoi { self.focus = Focus::Compte(i); },
            SA::Enregistrer => self.enregistrer_compte(),
            SA::Effacer(i) => { if self.set.envoi { return; } self.set.champs[i].clear(); if i == 2 { self.set.bio_modifiee = true; } if i == 1 { self.set.pronoms_modifies = true; } }
            SA::Oeil(i) => self.set.yeux[i] = !self.set.yeux[i],
            SA::Avertir => self.set.avis = true,
            SA::FermerAvis => self.set.avis = false,
            SA::RechercherMaj => self.maj.rechercher = !self.maj.occupe,
            SA::Version | SA::Info | SA::Neutral => {}
            SA::OpenStatus => { self.set.custom = self.my_custom().unwrap_or_default(); self.set.sheet = true; self.set.sheet_anim.value = 0.0; self.set.sheet_anim.target = 1.0; }
            SA::CloseSheet => { self.set.sheet_anim.target = 0.0; if self.focus == Focus::CustomStatus { self.focus = Focus::None; } }
            SA::SetStatus(s) => { let cur = self.my_custom(); self.push_status(s, cur); self.set.sheet_anim.target = 0.0; }
            SA::FocusCustom => self.focus = Focus::CustomStatus,
            SA::SaveCustom => { let st = self.my_status(); let t = self.set.custom.trim().to_string(); self.push_status(&st, Some(t)); self.focus = Focus::None; self.set.sheet_anim.target = 0.0; }
            SA::ClearCustom => { self.set.custom.clear(); let st = self.my_status(); self.push_status(&st, Some(String::new())); }
            SA::ModifierProfil => { self.ouvrir_parametres(true); self.settings_act(SA::Modifier(Edition::Affichage)); }
            // depuis l'onglet Vous : ouvre les paramètres directement sur une page
            SA::Ouvrir(page) => {
                self.settings_act(SA::OpenSettings);
                match page { "compte" => self.settings_act(SA::Compte), "appareils" => self.settings_act(SA::Appareils), "apparence" => self.settings_act(SA::Appearance), "notifications" => self.ouvrir_sous_page(Page::Notifications), _ => {} }
            }
            SA::OpenSettings => { self.set.parent_scrolls.clear(); self.set.scroll = Scroll::default(); self.set.page = Some(Page::Main); self.set.page_anim.value = 0.0; self.set.page_anim.target = 1.0; }
            SA::CloseSettings => { self.settings_back(); }
            SA::Appearance => self.ouvrir_sous_page(Page::Appearance),
            SA::Theme(t) => { let mut p = self.prefs(); p.theme = t.into(); self.apply_prefs(&p); }
            SA::Langues => self.ouvrir_sous_page(Page::Langue),
            SA::Langue(code) => { let mut p = self.prefs(); p.langue = code.into(); self.apply_prefs(&p); }
            SA::LectureAuto => { self.set.lecture_auto = !self.set.lecture_auto; }
            SA::Zoom(i) => { let mut p = self.prefs(); p.zoom = ZOOMS[i as usize].0; self.apply_prefs(&p); }
            SA::AskLogout => self.set.confirm_logout = true,
            SA::CancelLogout => self.set.confirm_logout = false,
            SA::Logout => {
                if let Some(id) = self.comptes.actif { self.deconnecter_compte(id); }
                else { self.nouvelle_session(None); self.comptes_modifies = true; self.effacer_cache = true; }
            }
        }
    }

    pub(crate) fn draw_settings(&mut self, c: &Canvas) {
        if self.set.page.is_some() { self.draw_settings_page(c); }
        if self.set.sheet { self.draw_status_sheet(c); }
        if self.set.confirm_logout { self.draw_logout_confirm(c); }
        if self.set.confirm_session.is_some() { self.draw_appareil_confirm(c); }
        if self.conf_dialogue_ouvert() { self.draw_conf_dialogue(c); }
    }

    fn group(&mut self, c: &Canvas, y: f32, title: Option<&str>, rows: Vec<(&str, String, Action, Option<bool>, bool)>) -> f32 {
        let w = self.w;
        let mut y = y;
        if let Some(t) = title { ui::label_vc(c, &self.text, &t.to_uppercase(), 20.0, y, 28.0, self.st(11.5, 700, "ig-muted"), w - 40.0); y += 30.0; }
        let gr = Rect::from_xywh(16.0, y, w - 32.0, rows.len() as f32 * ROW);
        ui::rrect(c, gr, 18.0, self.theme.c("ig-surface"));
        ui::stroke_rrect(c, gr.with_inset((0.5, 0.5)), 18.0, 1.0, self.theme.c("ig-line"));
        for (i, (icon, label, a, check, danger)) in rows.into_iter().enumerate() {
            let rr = Rect::from_xywh(gr.left, y + i as f32 * ROW, gr.width(), ROW);
            if i > 0 { ui::fill(c, Rect::from_xywh(rr.left, rr.top, rr.width(), 1.0), self.theme.c("ig-line")); }
            let mut tx = rr.left + 16.0;
            if !icon.is_empty() {
                let col = self.theme.c(if danger { "text-feedback-critical" } else { "icon-default" });
                if let Some(st) = icon.strip_prefix("status:") { self.status_glyph(c, st, rr.left + 26.0, rr.top + ROW / 2.0, 7.0); }
                else { self.icons.draw(c, icon, rr.left + 16.0, rr.top + 16.0, 20.0, col); }
                tx = rr.left + 52.0;
            }
            let tc = self.theme.c(if danger { "text-feedback-critical" } else { "text-strong" });
            if let Some((titre, valeur)) = label.split_once('\n') {
                ui::label_vc(c, &self.text, titre, tx, rr.top + 4.0, 23.0, Style::new(15.0, 500, tc), rr.width() - 32.0);
                ui::label_vc(c, &self.text, valeur, tx, rr.top + 26.0, 21.0, self.st(13.0, 400, "text-muted"), rr.right - tx - 40.0);
            } else {
                ui::label_vc(c, &self.text, &label, tx, rr.top, ROW, Style::new(16.0, 500, tc), rr.right - tx - 48.0);
            }
            match check {
                Some(on) => {
                    let (cx, cy) = (rr.right - 28.0, rr.top + ROW / 2.0);
                    if on { let (cols, pos) = self.theme.flamme(); ui::grad_rrect(c, Rect::from_xywh(cx - 11.0, cy - 11.0, 22.0, 22.0), 11.0, &cols, &pos); ui::circle(c, cx, cy, 4.5, Color::WHITE); }
                    else { ui::circle(c, cx, cy, 11.0, self.theme.c("ig-muted")); ui::circle(c, cx, cy, 9.0, self.theme.c("ig-surface")); }
                }
                None if !danger && a != Action::Settings(SA::Neutral) => self.icons.draw(c, "ChevronSmallRightIcon", rr.right - 32.0, rr.top + ROW / 2.0 - 9.0, 18.0, self.theme.c("ig-muted")),
                None => {}
            }
            self.hits.push((rr, a));
        }
        gr.bottom + 20.0
    }

    /// Choix du thème : trois aperçus côte à côte (fond, bulles, bouton dégradé de chaque palette), le thème
    /// actif cerclé d'accent. Renvoie le bas.
    fn apercus_themes(&mut self, c: &Canvas, y: f32) -> f32 {
        let w = self.w;
        ui::label_vc(c, &self.text, "THÈME", 20.0, y, 28.0, self.st(11.5, 700, "ig-muted"), w - 40.0);
        let y = y + 32.0;
        let (gap, n) = (10.0, THEMES.len() as f32);
        let cw = (w - 32.0 - gap * (n - 1.0)) / n;
        let ch = cw * 1.45;
        for (i, (k, nom)) in THEMES.iter().enumerate() {
            let t = crate::theme::Theme::load(k);
            let r = Rect::from_xywh(16.0 + i as f32 * (cw + gap), y, cw, ch);
            let actif = self.theme.name == *k;
            if actif { ui::rrect(c, r.with_outset((3.0, 3.0)), 19.0, self.theme.c("ig-accent")); ui::rrect(c, r.with_outset((1.0, 1.0)), 17.0, self.theme.c("ig-bg")); }
            ui::rrect(c, r, 16.0, t.c("ig-bg"));
            ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), 16.0, 1.0, t.c("ig-line"));
            // mini écran : en-tête, deux bulles (l'une à soi, teintée), bouton dégradé
            let ix = r.left + 10.0;
            let iw = r.width() - 20.0;
            ui::circle(c, ix + 7.0, r.top + 17.0, 7.0, t.c("ig-accent"));
            ui::rrect(c, Rect::from_xywh(ix + 19.0, r.top + 14.0, iw * 0.5, 6.0), 3.0, t.c("ig-soft"));
            ui::rrect(c, Rect::from_xywh(ix, r.top + 34.0, iw * 0.72, 18.0), 8.0, t.c("ig-surface2"));
            let (mc, mp) = t.mine();
            ui::rrect(c, Rect::from_xywh(r.right - 10.0 - iw * 0.6, r.top + 58.0, iw * 0.6, 18.0), 8.0, t.c("ig-bg"));
            ui::grad_rrect(c, Rect::from_xywh(r.right - 10.0 - iw * 0.6, r.top + 58.0, iw * 0.6, 18.0), 8.0, &mc, &mp);
            ui::rrect(c, Rect::from_xywh(ix, r.top + 82.0, iw * 0.5, 18.0), 8.0, t.c("ig-surface2"));
            let (fc, fp) = t.flamme();
            ui::grad_rrect(c, Rect::from_xywh(ix, r.bottom - 26.0, iw, 16.0), 8.0, &fc, &fp);
            // nom et coche
            let ly = r.bottom + 8.0;
            let st = self.st(13.5, if actif { 700 } else { 500 }, if actif { "ig-text" } else { "ig-soft" });
            ui::label_centered(c, &self.text, nom, Rect::from_xywh(r.left, ly, r.width(), 20.0), st, Some(1));
            self.hits.push((Rect::from_xywh(r.left, r.top, r.width(), ch + 30.0), Action::Settings(SA::Theme(k))));
        }
        y + ch + 8.0 + 20.0 + 24.0
    }

    fn status_glyph(&self, c: &Canvas, s: &str, cx: f32, cy: f32, r: f32) {
        let bg = self.theme.c("background-surface-high");
        match s {
            "online" => ui::circle(c, cx, cy, r, self.theme.c("status-online")),
            "idle" => { ui::circle(c, cx, cy, r, self.theme.c("status-warning")); ui::circle(c, cx - r * 0.36, cy - r * 0.36, r * 0.6, bg); }
            "dnd" => { ui::circle(c, cx, cy, r, self.theme.c("status-danger")); ui::rrect(c, Rect::from_xywh(cx - r * 0.62, cy - r * 0.2, r * 1.24, r * 0.4), r * 0.2, bg); }
            _ => { ui::circle(c, cx, cy, r, self.theme.c("icon-status-offline")); ui::circle(c, cx, cy, r * 0.45, bg); }
        }
    }

    fn draw_status_sheet(&mut self, c: &Canvas) {
        let (w, h) = (self.w, self.h);
        let p = self.set.sheet_anim.value;
        self.hits.clear();
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb((p.clamp(0.0, 1.0) * 140.0) as u8, 0, 0, 0));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Settings(SA::CloseSheet)));
        let bottom_pad = if self.keyboard > 0.0 { self.keyboard } else { self.inset_bottom };
        let content = 24.0 + 32.0 + 12.0 + 30.0 + 52.0 + 16.0 + 5.0 * ROW + 24.0;
        let top = h - (content + bottom_pad) * p;
        let sr = Rect::from_xywh(0.0, top, w, content + bottom_pad + 40.0);
        ui::rrect_radii(c, sr, [24.0, 24.0, 0.0, 0.0], self.theme.c("background-surface-high"));
        self.hits.push((sr, Action::Settings(SA::Neutral)));
        ui::rrect(c, Rect::from_xywh(w / 2.0 - 18.0, top + 8.0, 36.0, 4.0), 2.0, self.theme.c("background-mod-strong"));
        let mut y = top + 24.0;
        ui::label_centered(c, &self.text, "Modifier le statut", Rect::from_xywh(16.0, y, w - 32.0, 32.0), self.st(18.0, 700, "text-strong"), Some(1));
        y += 44.0;
        // statut personnalisé
        ui::label_vc(c, &self.text, "Statut personnalisé", 16.0, y, 28.0, self.st(13.0, 600, "text-muted"), w - 32.0);
        y += 30.0;
        let fr = Rect::from_xywh(16.0, y, w - 32.0, 44.0);
        ui::rrect(c, fr, 12.0, self.theme.c("background-mod-subtle"));
        if self.focus == Focus::CustomStatus { ui::stroke_rrect(c, fr, 12.0, 1.0, self.theme.c("text-link")); }
        let txt = self.set.custom.clone();
        let tw = if txt.is_empty() { ui::label_vc(c, &self.text, "Qu'est-ce que tu fais ?", fr.left + 14.0, fr.top, 44.0, self.st(15.0, 500, "text-muted"), fr.width() - 110.0); 0.0 }
            else { ui::label_vc(c, &self.text, &txt, fr.left + 14.0, fr.top, 44.0, self.st(15.0, 500, "text-default"), fr.width() - 110.0) };
        if self.focus == Focus::CustomStatus && self.blink_on() { ui::fill(c, Rect::from_xywh(fr.left + 14.0 + tw + 1.0, fr.top + 12.0, 1.5, 20.0), self.theme.c("text-default")); }
        self.hits.push((fr, Action::Settings(SA::FocusCustom)));
        if !txt.is_empty() {
            self.icons.draw(c, "XSmallIcon", fr.right - 92.0, fr.top + 10.0, 24.0, self.theme.c("icon-muted"));
            self.hits.push((Rect::from_xywh(fr.right - 98.0, fr.top, 36.0, 44.0), Action::Settings(SA::ClearCustom)));
        }
        let sb = Rect::from_xywh(fr.right - 60.0, fr.top + 6.0, 54.0, 32.0);
        ui::rrect(c, sb, 16.0, self.theme.c("background-brand"));
        ui::label_centered(c, &self.text, "OK", sb, Style::new(14.0, 600, Color::WHITE), Some(1));
        self.hits.push((sb, Action::Settings(SA::SaveCustom)));
        y += 44.0 + 24.0;
        let cur = self.my_status();
        let rows = [("online", "En ligne"), ("idle", "Inactif"), ("dnd", "Ne pas déranger"), ("invisible", "Invisible")];
        let mut list: Vec<_> = rows.iter().map(|(k, l)| {
            let icon: &str = match *k { "online" => "status:online", "idle" => "status:idle", "dnd" => "status:dnd", _ => "status:invisible" };
            let on = cur == *k || (*k == "invisible" && cur == "offline");
            (icon, l.to_string(), Action::Settings(SA::SetStatus(k)), Some(on), false)
        }).collect();
        list.push(("UserCircleIcon", "Changer de compte".into(), Action::OuvrirComptes, None, false));
        self.group(c, y, None, list);
    }

    pub(super) fn surface_parametres(&self, carte: bool) -> Color {
        self.theme.c(if carte { "ig-surface" } else { "ig-bg" })
    }

    fn carte(&mut self, c: &Canvas, mut y: f32, titre: &str, lignes: &[(&str, &str, &str, SA)]) -> f32 {
        let w = self.w;
        if !titre.is_empty() {
            let p = text::simple(&self.text, &titre.to_uppercase(), self.st(11.5, 700, "ig-muted").lh(16.0), w - 40.0, None, TextAlign::Left);
            p.paint(c, Point::new(20.0, y));
            y += p.height() + 8.0;
        }
        let mut rows = Vec::new();
        let top = y;
        for (icon, label, value, action) in lignes {
            let x = if icon.is_empty() { 28.0 } else { 70.0 };
            let danger = matches!(action, SA::AskLogout | SA::Avertir);
            let sous_titre = !value.is_empty() && matches!(action, SA::Version | SA::RechercherMaj);
            let trailing = if value.is_empty() || sous_titre {
                0.0
            } else {
                let label_width = ui::measure(&self.text, label, self.st(15.5, 500, "text-strong")).0.min(142.0);
                (ui::measure(&self.text, value, self.st(14.0, 400, "text-muted")).0.ceil() + 2.0)
                    .min((w - x - label_width - 66.0).max(46.0))
            };
            let right = if matches!(action, SA::Info | SA::Version) { 36.0 } else { 58.0 };
            let width = (w - x - right - trailing).max(56.0);
            let width = if !sous_titre && !icon.is_empty() { width.min(148.0) } else { width };
            let p = text::simple(
                &self.text,
                label,
                self.st(15.5, 500, if danger { "text-feedback-critical" } else { "text-strong" }).lh(18.5),
                width,
                Some(2),
                TextAlign::Left,
            );
            let detail = sous_titre.then(|| text::simple(&self.text, value, self.st(13.0, 400, "text-muted"), width, None, TextAlign::Left));
            let height = (p.height() + detail.as_ref().map_or(0.0, |v| v.height() + 3.0) + 28.0).max(55.0);
            rows.push((y, height, x, p, trailing, detail));
            y += height;
        }
        let cr = Rect::from_xywh(16.0, top, w - 32.0, y - top);
        ui::rrect(c, cr, 18.0, self.surface_parametres(true));
        ui::stroke_rrect(c, cr.with_inset((0.5, 0.5)), 18.0, 1.0, self.theme.c("ig-line"));
        for ((icon, _, value, action), (ry, height, x, p, trailing, detail)) in lignes.iter().zip(rows) {
            let cy = ry + height * 0.5;
            if ry != top {
                ui::fill(c, Rect::from_xywh(16.0, ry, w - 32.0, 1.0), self.theme.c("ig-line"));
            }
            if !icon.is_empty() {
                // icône dans une case teintée (`.ri` de la maquette)
                let ri = Rect::from_xywh(28.0, cy - 16.0, 32.0, 32.0);
                ui::rrect(c, ri, 10.0, self.theme.c("ig-surface2"));
                let danger = matches!(action, SA::AskLogout | SA::Avertir);
                self.icons.draw(c, icon, ri.left + 7.5, ri.top + 7.5, 17.0, self.theme.c(if danger { "ig-red" } else { "ig-accent" }));
            }
            if let Some(detail) = detail {
                p.paint(c, Point::new(x, ry + 14.0));
                detail.paint(c, Point::new(x, ry + 17.0 + p.height()));
            } else {
                p.paint(c, Point::new(x, cy - p.height() * 0.5));
            }
            let info = matches!(action, SA::Info | SA::Version);
            let right = if info { w - 28.0 } else { w - 56.0 };
            if trailing > 0.0 {
                let v = text::simple(
                    &self.text,
                    value,
                    self.st(14.0, 400, "text-muted"),
                    trailing.min(if info { 50.0 } else { trailing }),
                    Some(1),
                    TextAlign::Right,
                );
                v.paint(c, Point::new(right - v.max_width(), cy - v.height() * 0.5));
            }
            if !info && !matches!(action, SA::AskLogout | SA::Avertir) {
                self.icons.draw(c, "ChevronSmallRightIcon", w - 48.0, cy - 9.0, 18.0, self.theme.c("ig-muted"));
            }
            self.hits.push((Rect::from_xywh(16.0, ry, w - 32.0, height), Action::Settings(action.clone())));
        }
        y + 24.0
    }

    fn draw_settings_page(&mut self, c: &Canvas) {
        let (w, h, top) = (self.w, self.h, self.inset_top);
        let Some(page) = self.set.page else { return };
        let header = top + 60.0;
        let editor = matches!(page, Page::Edition(_));
        self.hits.clear();
        c.save();
        c.translate((w * (1.0 - self.set.page_anim.value), 0.0));
        ui::fill(
            c,
            Rect::from_xywh(0.0, 0.0, w, h),
            if editor { self.theme.c("background-base-lowest") } else { self.surface_parametres(false) },
        );
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, header), self.surface_parametres(false));
        let close = matches!(page, Page::Main | Page::Edition(Edition::Affichage));
        // retour (ou fermeture) dans une case, comme les écrans Ignis
        self.boite_icone(c, Rect::from_xywh(16.0, top + 11.0, 38.0, 38.0), if close { "XLargeIcon" } else { "ArrowLeftIcon" }, Action::Settings(SA::CloseSettings));
        self.hits.push((Rect::from_xywh(0.0, top, 60.0, 60.0), Action::Settings(SA::CloseSettings)));
        let title = match page {
            Page::Main => "Paramètres",
            Page::Appearance => "Apparence",
            Page::Langue => "Langue",
            Page::Compte => "Compte",
            Page::Appareils => "Appareils",
            Page::Edition(e) => e.titre(),
            Page::Conf(p) => p.titre(),
            Page::Notifications => "Notifications",
        };
        ui::label_vc(c, &self.text, title, 66.0, top + 4.0, 52.0, self.st(20.0, 800, "ig-text"), w - 82.0);
        if let Page::Edition(e) = page {
            self.dessiner_edition(c, header, e);
        } else {
            c.save();
            c.clip_rect(Rect::from_xywh(0.0, header, w, h - header), None, false);
            let start = header + 24.0 - self.set.scroll.offset;
            let mut y = start;
            match page {
                Page::Main => {
                    let r = Rect::from_xywh(16.0, y, w - 32.0, 41.0);
                    ui::rrect(c, r, 13.0, self.theme.c("ig-surface2"));
                    ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), 13.0, 1.0, self.theme.c("ig-line"));
                    self.icons.draw(c, "MagnifyingGlassIcon", 29.0, y + 12.0, 17.0, self.theme.c("ig-muted"));
                    ui::label_vc(c, &self.text, "Rechercher", 54.0, y, 42.0, self.st(14.0, 400, "ig-muted"), w - 90.0);
                    y = self.carte(
                        c,
                        r.bottom + 23.0,
                        "Paramètres du compte",
                        &[
                            ("UserCircleIcon", "Compte", "", SA::Compte),
                            ("UserIcon", "Contenu et social", "", SA::Conf(super::confidentialite::CA::Ouvrir(super::confidentialite::ConfPage::Contenu))),
                            ("ShieldIcon", "Données et confidentialité", "", SA::Conf(super::confidentialite::CA::Ouvrir(super::confidentialite::ConfPage::Donnees))),
                            ("ScreenIcon", "Appareils", "", SA::Appareils),
                        ],
                    );
                    let status = match self.my_status().as_str() {
                        "idle" => "Inactif",
                        "dnd" => "Ne pas déranger",
                        "invisible" | "offline" => "Invisible",
                        _ => "En ligne",
                    };
                    y = self.carte(
                        c,
                        y,
                        "Paramètres de l'appli",
                        &[
                            ("PaintPaletteIcon", "Apparence", "", SA::Appearance),
                            ("LanguageIcon", "Langue", crate::i18n::LANGUES.iter().find(|l| l.0 == crate::i18n::courante()).map_or("", |l| l.3), SA::Langues),
                            ("UserCircleIcon", "Statut", status, SA::OpenStatus),
                        ],
                    );
                    y = self.carte(c, y, "", &[("DoorExitIcon", "Déconnexion", "", SA::AskLogout)]);
                    let etat_maj = if self.maj.message.is_empty() && self.maj.verifie { "À jour".into() } else { self.maj.message.clone() };
                    y = self.carte(
                        c,
                        y,
                        "Paramètres des développeurs",
                        &[
                            ("CircleInformationIcon", "Version de l'application", &format!("Fenix {}", crate::maj::nom_version()), SA::Version),
                            ("ChannelListMagnifyingGlassIcon", "Rechercher une mise à jour", &etat_maj, SA::RechercherMaj),
                            ("MobilePhoneIcon", "Infos de l'appareil", phx_core::ident::model(), SA::Info),
                            ("ClipboardCheckIcon", "Infos du client", "", SA::Neutral),
                            ("ChannelListMagnifyingGlassIcon", "Journaux", "", SA::Neutral),
                            ("FolderIcon", "Actions de cache", "", SA::Neutral),
                        ],
                    );
                }
                Page::Compte => y = self.dessiner_compte(c, y),
                Page::Appareils => y = self.dessiner_appareils(c, y),
                Page::Conf(p) => y = self.dessiner_conf(c, y, p),
                Page::Notifications => y = self.dessiner_notifications(c, y),
                Page::Appearance => {
                    y = self.apercus_themes(c, y);
                    y = self.group(c, y, Some("Animations"), vec![("", "Lecture automatique".into(),
                        Action::Settings(SA::LectureAuto), Some(self.set.lecture_auto), false)]);
                    let z = self.set.zoom;
                    y = self.group(
                        c,
                        y,
                        Some("Taille du texte"),
                        ZOOMS
                            .iter()
                            .enumerate()
                            .map(|(i, (v, l))| {
                                ("", l.to_string(), Action::Settings(SA::Zoom(i as u8)), Some((z - v).abs() < 0.01), false)
                            })
                            .collect(),
                    );
                    let p = text::simple(
                        &self.text,
                        "Aperçu : voici la taille du texte des messages.",
                        self.st(16.0, 400, "text-default"),
                        w - 32.0,
                        Some(3),
                        TextAlign::Left,
                    );
                    p.paint(c, Point::new(16.0, y));
                    y += p.height();
                }
                Page::Langue => {
                    let cur = crate::i18n::courante();
                    y = self.group(
                        c,
                        y,
                        None,
                        crate::i18n::LANGUES
                            .iter()
                            .map(|(code, drapeau, nom, nom_fr)| {
                                ("", format!("{drapeau}  {nom}\n{}", crate::i18n::tr(nom_fr)), Action::Settings(SA::Langue(code)), Some(cur == *code), false)
                            })
                            .collect(),
                    );
                }
                Page::Edition(_) => unreachable!(),
            }
            c.restore();
            self.set.scroll.max = (y + self.set.scroll.offset + self.inset_bottom - h).max(0.0);
            for (r, _) in self.hits.iter_mut().skip(1) {
                r.top = r.top.max(header);
            }
        }
        if self.set.avis {
            self.dessiner_avis(c);
        }
        c.restore();
    }

    fn dessiner_compte(&mut self, c: &Canvas, y: f32) -> f32 {
        let w = self.w;
        let blue = self.theme.c("text-link");
        let style = self.st(14.0, 500, "text-default").lh(17.0);
        let mut builder = ParagraphBuilder::new(&text::para_style(TextAlign::Left, None), &self.text.fc);
        builder.push_style(&style.to_skia());
        builder.add_text("Tu cherches des comptes que tu as bloqués ou ignorés ? ");
        builder.push_style(&Style { color: blue, ..style }.to_skia());
        builder.add_text("Va dans les paramètres");
        let mut p = builder.build();
        p.layout(w - 84.0);
        let r = Rect::from_xywh(16.0, y, w - 32.0, p.height() + 16.0);
        ui::rrect(c, r, 4.0, ui::alpha(blue, 0.08));
        ui::stroke_rrect(c, r, 4.0, 1.0, blue);
        self.icons.draw(c, "CircleInformationIcon", 24.0, r.center_y() - 12.0, 24.0, blue);
        ui::label_centered(
            c,
            &self.text,
            "ℹ",
            Rect::from_xywh(24.0, r.center_y() - 12.0, 24.0, 24.0),
            Style::new(13.0, 700, self.surface_parametres(false)),
            Some(1),
        );
        p.paint(c, Point::new(56.0, y + 8.0));
        let me = self.store.me.clone().unwrap_or_default();
        let y = self.carte(
            c,
            r.bottom + 24.0,
            "Informations du compte",
            &[
                ("", "Nom d'utilisateur", &me.username, SA::Modifier(Edition::Utilisateur)),
                ("", "Nom d'affichage", me.global_name.as_deref().unwrap_or("Ajouter"), SA::Modifier(Edition::Affichage)),
                ("", "E-mail", me.email.as_deref().unwrap_or("Ajouter"), SA::Neutral),
                ("", "Téléphone", me.phone.as_deref().unwrap_or("Ajouter"), SA::Neutral),
            ],
        );
        let y = self.carte(
            c,
            y,
            "Comment tu te connectes à ton compte",
            &[
                ("", "Mot de passe", "", SA::Modifier(Edition::MotDePasse)),
                ("", "Clés de sécurité et clés d'accès", "Ajouter", SA::Neutral),
                ("", "Voir les codes de sauvegarde", "", SA::Neutral),
                ("", "Authentification à deux facteurs", if me.mfa_enabled { "Activée" } else { "Désactivée" }, SA::Neutral),
            ],
        );
        self.carte(
            c,
            y,
            "Gestion du compte",
            &[("", "Désactiver le compte", "", SA::Avertir), ("", "Supprimer le compte", "", SA::Avertir)],
        )
    }

    fn dessiner_avis(&mut self, c: &Canvas) {
        self.hits.clear();
        let fond = Rect::from_xywh(0.0, 0.0, self.w, self.h);
        ui::fill(c, fond, Color::from_argb(140, 0, 0, 0));
        let boite = Rect::from_xywh(16.0, self.h / 2.0 - 60.0, self.w - 32.0, 120.0);
        ui::rrect(c, boite, 16.0, self.theme.c("background-surface-higher"));
        ui::label_centered(
            c,
            &self.text,
            "Cette action n'est pas encore disponible dans Fenix.",
            Rect::from_xywh(32.0, boite.top + 8.0, self.w - 64.0, 58.0),
            self.st(16.0, 500, "text-default"),
            Some(2),
        );
        ui::label_centered(
            c,
            &self.text,
            "OK",
            Rect::from_xywh(32.0, boite.top + 66.0, self.w - 64.0, 44.0),
            self.st(16.0, 600, "text-link"),
            Some(1),
        );
        self.hits.push((fond, Action::Settings(SA::FermerAvis)));
    }

    fn dessiner_edition(&mut self, c: &Canvas, header: f32, edition: Edition) {
        let w = self.w;
        let profile = edition == Edition::Affichage;
        let pw = edition == Edition::MotDePasse;
        let mut x = 16.0;
        let mut y = header + 16.0;
        if !pw {
            let r = Rect::from_xywh(w - 100.0, header - 54.0, 96.0, 52.0);
            let changed = self.store.me.as_ref().is_some_and(|me| {
                if profile {
                    self.set.champs[0] != me.global_name.as_deref().unwrap_or("") || self.pronoms_changes() || self.set.avatar.is_some() || self.set.bio != self.set.champs[2]
                } else {
                    self.set.champs[0] != me.username
                }
            });
            if profile || changed {
                ui::label_centered(c, &self.text, "Enregistrer", r, self.st(14.0, 600, if changed && !self.set.envoi { "text-link" } else { "text-muted" }), Some(1));
                if !self.set.envoi && changed {
                    self.hits.push((r, Action::Settings(SA::Enregistrer)));
                }
            }
        }
        let bottom = self.h - self.keyboard.max(self.inset_bottom);
        let first_hit = self.hits.len();
        y -= self.set.scroll.offset;
        c.save();
        c.clip_rect(Rect::from_xywh(0.0, header, w, (bottom - header).max(0.0)), None, false);
        if pw {
            y += ui::label_centered(
                c,
                &self.text,
                "Mets ton mot de passe à jour",
                Rect::from_xywh(x, y, w - 2.0 * x, 64.0),
                self.st(22.0, 600, "text-strong"),
                Some(2),
            ) + 6.0;
            y += ui::label_centered(
                c,
                &self.text,
                "Saisis ton mot de passe actuel ainsi que ton nouveau mot de passe.",
                Rect::from_xywh(x, y, w - 2.0 * x, 42.0),
                self.st(14.0, 500, "text-default"),
                Some(3),
            ) + 18.0;
        }
        if profile && self.keyboard <= 0.0 {
            if let Some(me) = self.store.me.clone() {
                let r = Rect::from_xywh(16.0, y, 82.0, 82.0);
                if let Some((img, _)) = &self.set.avatar { ui::image_rrect(c, img, r, 41.0); }
                else { self.avatar(c, &me, 16.0, y, 82.0, false); }
                ui::label_vc(c, &self.text, "Modifier l’avatar", r.right+14.0, y, r.height(), self.st(14.0, 600, "text-link"), w-r.right-30.0);
                self.hits.push((Rect::from_xywh(r.left, y, w-32.0, r.height()), Action::Settings(SA::Avatar)));
                ui::label_vc(
                    c,
                    &self.text,
                    me.global_name.as_deref().unwrap_or(&me.username),
                    16.0,
                    y + 84.0,
                    32.0,
                    self.st(20.0, 700, "text-strong"),
                    w - 32.0,
                );
                ui::label_vc(c, &self.text, &me.username, 16.0, y + 116.0, 28.0, self.st(15.0, 400, "text-default"), w - 32.0);
            }
            y += 192.0;
        }
        let paragraphe_bio = profile.then(|| {
            let largeur = (w - 2.0 * (x + 16.0) - 56.0).max(1.0);
            text::simple(&self.text, &self.set.champs[2], self.st(15.0, 400, "text-default"), largeur, None, TextAlign::Left)
        });
        let hauteur_bio = paragraphe_bio.as_ref().map_or(90.0, |p| (p.height() + 16.0).max(90.0));
        if profile {
            ui::rrect(c, Rect::from_xywh(x, y, w - 2.0 * x, 258.0 + hauteur_bio), 12.0, self.surface_parametres(true));
            x += 16.0;
            y += 16.0;
        }
        for (i, titre) in edition.champs().iter().enumerate() {
            if edition == Edition::Utilisateur && i == 1 && !self.set.password_required {
                break;
            }
            let label = titre.trim_end_matches(" *");
            let label_width = ui::label_vc(c, &self.text, label, x, y, 20.0, self.st(14.0, 500, "text-default"), w - 2.0 * x);
            if pw {
                ui::label_vc(
                    c,
                    &self.text,
                    "*",
                    x + label_width + 3.0,
                    y,
                    20.0,
                    self.st(13.0, 600, "text-feedback-critical"),
                    16.0,
                );
            }
            let field_gap = if edition == Edition::Utilisateur {
                32.0
            } else if pw {
                28.0
            } else {
                27.0
            };
            let r = Rect::from_xywh(x, y + field_gap, w - 2.0 * x, if i == 2 { hauteur_bio } else { 47.0 });
            if profile {
                ui::rrect(c, r, 12.0, self.theme.c("background-surface-higher"));
            }
            let active = self.focus == Focus::Compte(i) || edition == Edition::Utilisateur && i == 0;
            ui::stroke_rrect(c, r, 12.0, 1.0, self.theme.c(if active { "background-brand" } else { "background-mod-normal" }));
            let value = &self.set.champs[i];
            let label = if self.type_champ_compte(i) == 2 && !self.set.yeux[i] {
                "•".repeat(value.chars().count())
            } else {
                value.clone()
            };
            let text_width = if i == 2 {
                if let Some(p) = &paragraphe_bio { p.paint(c, Point::new(x + 16.0, r.top + 8.0)); }
                0.0
            } else { ui::label_vc(
                c,
                &self.text,
                &label,
                x + 16.0,
                r.top,
                r.height(),
                self.st(15.0, 400, "text-default"),
                r.width() - 60.0,
            ) };
            if i != 2 && self.focus == Focus::Compte(i) && self.blink_on() {
                ui::fill(c, Rect::from_xywh(x + 17.0 + text_width, r.center_y() - 9.0, 1.0, 18.0), self.theme.c("text-default"));
            }
            self.hits.push((r, Action::Settings(SA::Champ(i))));
            if pw || profile && !value.is_empty() {
                let icon = if profile {
                    "XSmallIcon"
                } else if self.set.yeux[i] {
                    "EyeSlashIcon"
                } else {
                    "EyeIcon"
                };
                if profile {
                    ui::circle(c, r.right - 24.0, r.center_y(), 8.0, self.theme.c("icon-muted"));
                }
                self.icons.draw(
                    c,
                    icon,
                    r.right - 32.0,
                    r.center_y() - 8.0,
                    16.0,
                    self.theme.c(if profile { "background-base-lowest" } else { "icon-muted" }),
                );
                self.hits.push((
                    Rect::from_xywh(r.right - 44.0, r.top, 44.0, r.height()),
                    Action::Settings(if profile { SA::Effacer(i) } else { SA::Oeil(i) }),
                ));
            }
            y = r.bottom + 27.0;
            if edition == Edition::Utilisateur && i == 0 {
                let help = text::simple(
                    &self.text,
                    "Merci de n'utiliser que des chiffres, des lettres, des tirets bas _ ou des points.",
                    self.st(12.0, 500, "text-default"),
                    r.width(),
                    None,
                    TextAlign::Left,
                );
                help.paint(c, Point::new(x, r.bottom + 4.0));
                y = r.bottom + help.height() + 16.0;
            }
        }
        if pw {
            let enabled = !self.set.envoi && self.set.champs[..2].iter().all(|v| !v.is_empty());
            let r = Rect::from_xywh(x, y, w - 2.0 * x, 40.0);
            ui::rrect(c, r, 8.0, ui::alpha(self.theme.c("background-brand"), if enabled { 1.0 } else { 0.5 }));
            ui::label_centered(
                c,
                &self.text,
                "Changer le mot de passe",
                r,
                Style::new(14.0, 600, ui::alpha(Color::WHITE, if enabled { 1.0 } else { 0.5 })),
                Some(1),
            );
            if enabled {
                self.hits.push((r, Action::Settings(SA::Enregistrer)));
            }
            y = r.bottom + 8.0;
        }
        let erreur = text::simple(
            &self.text,
            &self.set.erreur,
            self.st(14.0, 500, "text-feedback-critical"),
            w - 2.0 * x,
            None,
            TextAlign::Left,
        );
        erreur.paint(c, Point::new(x, y));
        c.restore();
        self.set.scroll.max = (y + erreur.height() + self.set.scroll.offset + 12.0 - bottom).max(0.0);
        for (r, _) in &mut self.hits[first_hit..] {
            r.top = r.top.max(header);
            r.bottom = r.bottom.min(bottom);
        }
    }

    fn draw_logout_confirm(&mut self, c: &Canvas) {
        let (w, h) = (self.w, self.h);
        self.hits.clear();
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb(140, 0, 0, 0));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Settings(SA::CancelLogout)));
        let cw = (w - 32.0).min(400.0);
        let ch = 24.0 + 28.0 + 12.0 + 44.0 + 24.0 + 44.0 + 12.0 + 44.0 + 20.0;
        let r = Rect::from_xywh((w - cw) / 2.0, (h - ch) / 2.0, cw, ch);
        ui::rrect(c, r, 20.0, self.theme.c("background-surface-higher"));
        self.hits.push((r, Action::Settings(SA::Neutral)));
        ui::label_centered(c, &self.text, "Se déconnecter", Rect::from_xywh(r.left + 16.0, r.top + 24.0, cw - 32.0, 28.0), self.st(19.0, 700, "text-strong"), Some(1));
        ui::label_centered(c, &self.text, "Es-tu sûr(e) de vouloir te déconnecter ?", Rect::from_xywh(r.left + 16.0, r.top + 64.0, cw - 32.0, 44.0), self.st(16.0, 400, "text-default"), Some(2));
        let by = r.top + 64.0 + 44.0 + 24.0;
        let b1 = Rect::from_xywh(r.left + 20.0, by, cw - 40.0, 44.0);
        ui::rrect(c, b1, 22.0, self.theme.c("control-critical-primary-background-default"));
        ui::label_centered(c, &self.text, "Se déconnecter", b1, Style::new(16.0, 600, self.theme.c("control-critical-primary-text-default")), Some(1));
        self.hits.push((b1, Action::Settings(SA::Logout)));
        let b2 = Rect::from_xywh(r.left + 20.0, by + 56.0, cw - 40.0, 44.0);
        ui::rrect(c, b2, 22.0, self.theme.c("control-secondary-background-default"));
        ui::label_centered(c, &self.text, "Annuler", b2, Style::new(16.0, 600, self.theme.c("control-secondary-text-default")), Some(1));
        self.hits.push((b2, Action::Settings(SA::CancelLogout)));
    }
}

/// « il y a X » en français, comme le client officiel.
fn il_y_a(now: i64, t: i64) -> String {
    let mins = ((now - t) / 60_000).max(0);
    let (h, j) = (mins / 60, mins / 1440);
    let pl = |n: i64, un: &str, plus: &str| if n == 1 { format!("il y a {un}") } else { format!("il y a {n} {plus}") };
    if mins < 60 { "il y a moins d'une heure".into() }
    else if mins < 1440 { pl(h, "1 heure", "heures") }
    else if j < 30 { pl(j, "1 jour", "jours") }
    else if j < 365 { pl(j / 30, "un mois", "mois") }
    else { pl(j / 365, "un an", "ans") }
}

impl App {
    pub(super) fn sessions_event(&mut self, r: Result<Vec<SessionInfo>, String>) { self.set.sessions = Some(r); }

    fn sessions_liste(&self) -> Vec<SessionInfo> {
        match &self.set.sessions { Some(Ok(l)) => l.clone(), _ => vec![] }
    }

    /// Index de la session « Cet appareil ». L'API ne donne aucun marqueur fiable :
    /// à défaut, on prend la plus récemment utilisée dont l'OS est Android.
    fn appareil_actuel(&self) -> Option<usize> {
        let l = self.sessions_liste();
        l.iter().enumerate().filter(|(_, s)| s.client_info.os == "Android")
            .max_by_key(|(_, s)| crate::time::parse_iso(&s.approx_last_used_time).unwrap_or(0)).map(|(i, _)| i)
    }

    fn dessiner_appareils(&mut self, c: &Canvas, mut y: f32) -> f32 {
        let w = self.w;
        y -= 12.0;
        let intro = "Voici tous les appareils actuellement connectés à ton compte. Tu peux déconnecter tous les appareils en une fois ou séparément.\n\nSi tu remarques une activité inhabituelle sur ton compte, change ton mot de passe immédiatement.";
        let p = text::simple(&self.text, intro, self.st(15.0, 400, "text-default").lh(19.5), w - 32.0, None, TextAlign::Left);
        p.paint(c, Point::new(16.0, y));
        y += p.height() + 22.0;
        let liste = match &self.set.sessions {
            None => { ui::label_vc(c, &self.text, "Chargement…", 16.0, y, 40.0, self.st(16.0, 400, "text-muted"), w - 32.0); return y + 60.0; }
            Some(Err(e)) => {
                let p = text::simple(&self.text, &crate::i18n::tr_avec("{e} Touche pour réessayer.", &[("{e}", &e.to_string())]), self.st(16.0, 400, "text-feedback-critical").lh(20.0), w - 32.0, None, TextAlign::Left);
                p.paint(c, Point::new(16.0, y));
                self.hits.push((Rect::from_xywh(16.0, y, w - 32.0, p.height()), Action::Settings(SA::Appareils)));
                return y + p.height() + 24.0;
            }
            Some(Ok(l)) => l.clone(),
        };
        let cur = self.appareil_actuel();
        let now = self.clock.now;
        let sec = |this: &mut Self, c: &Canvas, y: f32, t: &str| -> f32 {
            let p = text::simple(&this.text, t, this.st(16.0, 400, "text-muted").lh(19.0), w - 32.0, None, TextAlign::Left);
            p.paint(c, Point::new(16.0, y));
            y + p.height() + 8.0
        };
        if let Some(i) = cur {
            y = sec(self, c, y, "Appareil actuel");
            y = self.cartes_appareils(c, y, &[(liste[i].clone(), false)], now, false) + 24.0;
        }
        let autres: Vec<(SessionInfo, bool)> = liste.iter().enumerate().filter(|(i, _)| Some(*i) != cur).map(|(_, s)| (s.clone(), true)).collect();
        y = sec(self, c, y, "Autres appareils");
        y = self.cartes_appareils(c, y, &autres, now, true) + 24.0;
        // carte rouge : déconnexion de tous les autres appareils
        let titre = text::simple(&self.text, "Se déconnecter de tous les appareils connus", self.st(18.0, 500, "text-feedback-critical").lh(21.0), w - 56.0, None, TextAlign::Left);
        let sous = text::simple(&self.text, "Tu devras te reconnecter à tous les appareils déconnectés.", self.st(14.0, 400, "text-feedback-critical").lh(18.0), w - 56.0, None, TextAlign::Left);
        let hh = titre.height() + sous.height() + 32.0 + 8.0;
        ui::rrect(c, Rect::from_xywh(16.0, y, w - 32.0, hh), 16.0, self.surface_parametres(true));
        titre.paint(c, Point::new(28.0, y + 16.0));
        sous.paint(c, Point::new(28.0, y + 24.0 + titre.height()));
        if liste.len() > usize::from(cur.is_some()) { self.hits.push((Rect::from_xywh(16.0, y, w - 32.0, hh), Action::Settings(SA::AskSessions))); }
        y + hh + 24.0
    }

    /// Carte d'appareils ; avec `autres`, ajoute la ligne d'avertissement finale.
    fn cartes_appareils(&mut self, c: &Canvas, y: f32, lignes: &[(SessionInfo, bool)], now: i64, autres: bool) -> f32 {
        let w = self.w;
        let (x, tw) = (70.0, w - 70.0 - 62.0);
        let mut rows = Vec::new();
        let mut yy = y;
        for (s, croix) in lignes {
            let ci = &s.client_info;
            let titre = [ci.os.as_str(), ci.platform.as_str()].iter().filter(|t| !t.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
            let mut det = ci.location.clone();
            if let Some(t) = crate::time::parse_iso(&s.approx_last_used_time) { if *croix { if !det.is_empty() { det.push('\n'); } det += &il_y_a(now, t); } }
            let pt = text::simple(&self.text, &titre, self.st(15.0, 600, "text-strong").lh(19.5), if *croix { tw } else { w - 70.0 - 28.0 }, None, TextAlign::Left);
            let pd = text::simple(&self.text, &det, self.st(15.0, 400, "text-default").lh(19.5), if *croix { tw } else { w - 70.0 - 28.0 }, None, TextAlign::Left);
            let h = pt.height() + pd.height() + 28.0;
            rows.push((yy, h, pt, pd));
            yy += h;
        }
        let info = if autres {
            let t = text::simple(&self.text, "Certains anciens appareils peuvent ne pas apparaître ici", self.st(15.0, 500, "text-strong").lh(19.5), w - 70.0 - 28.0, None, TextAlign::Left);
            let st = self.st(14.0, 400, "text-muted").lh(18.0);
            let mut b = ParagraphBuilder::new(&text::para_style(TextAlign::Left, None), &self.text.fc);
            b.push_style(&st.to_skia());
            b.add_text("Pour les déconnecter, merci de ");
            b.push_style(&Style { color: self.theme.c("text-link"), ..st }.to_skia());
            b.add_text("changer ton mot de passe");
            let mut sp = b.build();
            sp.layout(w - 70.0 - 28.0);
            let h = t.height() + sp.height() + 32.0;
            let r = (yy, h, t, sp);
            yy += h;
            Some(r)
        } else { None };
        ui::rrect(c, Rect::from_xywh(16.0, y, w - 32.0, yy - y), 16.0, self.surface_parametres(true));
        for (n, ((s, croix), (ry, h, pt, pd))) in lignes.iter().zip(rows).enumerate() {
            if n > 0 { ui::fill(c, Rect::from_xywh(x, ry, w - 16.0 - x, 0.65), self.theme.c("background-mod-normal")); }
            let mobile = matches!(s.client_info.os.as_str(), "Android" | "iOS");
            self.icons.draw(c, if mobile { "MobilePhoneIcon" } else { "ScreenIcon" }, 32.0, ry + h / 2.0 - 12.0, 24.0, self.theme.c("icon-default"));
            pt.paint(c, Point::new(x, ry + 14.0));
            pd.paint(c, Point::new(x, ry + 14.0 + pt.height()));
            if *croix {
                self.icons.draw(c, "XSmallIcon", w - 60.0, ry + h / 2.0 - 12.0, 24.0, self.theme.c("icon-muted"));
                self.hits.push((Rect::from_xywh(w - 76.0, ry, 60.0, h), Action::Settings(SA::AskSession(s.id_hash.clone()))));
            }
        }
        if let Some((ry, h, t, sp)) = info {
            if !lignes.is_empty() { ui::fill(c, Rect::from_xywh(x, ry, w - 16.0 - x, 0.65), self.theme.c("background-mod-normal")); }
            ui::label_centered(c, &self.text, "!", Rect::from_xywh(32.0, ry + h / 2.0 - 12.0, 24.0, 24.0), Style::new(22.0, 700, self.theme.c("text-strong")), Some(1));
            t.paint(c, Point::new(x, ry + 16.0));
            sp.paint(c, Point::new(x, ry + 16.0 + t.height() + 2.0));
            self.hits.push((Rect::from_xywh(16.0, ry, w - 32.0, h), Action::Settings(SA::Compte)));
        }
        yy
    }

    fn draw_appareil_confirm(&mut self, c: &Canvas) {
        let (w, h) = (self.w, self.h);
        let Some(choix) = self.set.confirm_session.clone() else { return };
        let (titre, msg, bouton) = if choix.is_some() {
            ("Déconnecter l'appareil ?", "Cet appareil devra se reconnecter pour accéder à ton compte.", "Déconnecter")
        } else {
            ("Déconnecter tous les appareils connus ?", "Tu devras te reconnecter à tous les appareils déconnectés.", "Tout déconnecter")
        };
        self.hits.clear();
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb(140, 0, 0, 0));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Settings(SA::CancelSessions)));
        let cw = (w - 32.0).min(400.0);
        let ch = 24.0 + 52.0 + 12.0 + 66.0 + 24.0 + 44.0 + 12.0 + 44.0 + 20.0;
        let r = Rect::from_xywh((w - cw) / 2.0, (h - ch) / 2.0, cw, ch);
        ui::rrect(c, r, 20.0, self.theme.c("background-surface-higher"));
        self.hits.push((r, Action::Settings(SA::Neutral)));
        ui::label_centered(c, &self.text, titre, Rect::from_xywh(r.left + 16.0, r.top + 24.0, cw - 32.0, 52.0), self.st(19.0, 700, "text-strong"), Some(2));
        ui::label_centered(c, &self.text, msg, Rect::from_xywh(r.left + 16.0, r.top + 88.0, cw - 32.0, 66.0), self.st(16.0, 400, "text-default"), Some(3));
        let by = r.top + 24.0 + 52.0 + 12.0 + 66.0 + 24.0;
        let b1 = Rect::from_xywh(r.left + 20.0, by, cw - 40.0, 44.0);
        ui::rrect(c, b1, 22.0, self.theme.c("control-critical-primary-background-default"));
        ui::label_centered(c, &self.text, bouton, b1, Style::new(16.0, 600, self.theme.c("control-critical-primary-text-default")), Some(1));
        self.hits.push((b1, Action::Settings(SA::ConfirmSessions)));
        let b2 = Rect::from_xywh(r.left + 20.0, by + 56.0, cw - 40.0, 44.0);
        ui::rrect(c, b2, 22.0, self.theme.c("control-secondary-background-default"));
        ui::label_centered(c, &self.text, "Annuler", b2, Style::new(16.0, 600, self.theme.c("control-secondary-text-default")), Some(1));
        self.hits.push((b2, Action::Settings(SA::CancelSessions)));
    }
}

/// Image choisie recadrée en carré centré (1024 px au plus) : (image, data URI PNG), comme l'avatar et l'icône de serveur.
pub(super) fn image_carree(f: &attach::Picked) -> Option<(Image, String)> {
    let image = Image::from_encoded(skia_safe::Data::new_copy(&f.bytes))?;
    let cote = image.width().min(image.height()).min(1024);
    let mut surface = skia_safe::surfaces::raster_n32_premul((cote, cote))?;
    ui::image_rrect(surface.canvas(), &image, Rect::from_wh(cote as f32, cote as f32), 0.0);
    let image = surface.image_snapshot();
    let png = image.encode(None, skia_safe::EncodedImageFormat::PNG, None)?;
    Some((image, format!("data:image/png;base64,{}", phx_core::real::b64_encode(png.as_bytes()))))
}
