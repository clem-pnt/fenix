//! Création d'un serveur (parcours mobile officiel, bouton « + » du rail) :
//! 1. « Crée ton serveur » : « Créer le mien », modèles, « Rejoindre un serveur » ;
//! 2. « Dis-nous en plus sur ton serveur » (club/communauté ou amis, question ignorable) ;
//! 3. « Personnalise ton serveur » : icône carrée, nom pré-rempli, conditions, « Créer un serveur » ;
//! `POST /guilds` (voir `Command::CreateGuild`), puis le serveur arrive par GUILD_CREATE et s'ouvre.
//! « Rejoindre un serveur » : champ de lien d'invitation, puis l'aperçu d'invitation de links.rs.
use super::*;
use super::friends::Touch;

/// Code du modèle officiel « Créer le mien » (les autres modèles : codes inconnus avec certitude, donc « Bientôt »).
pub(crate) const MODELE_PERSO: &str = "2TffvPucqHkN";
/// Modèles proposés : (icône, libellé, code). Code absent : modèle pas encore disponible.
const MODELES: [(&str, &str, Option<&str>); 6] = [
    ("GameControllerIcon", "Jeux", None),
    ("FriendsIcon", "Amis", None),
    ("BookCheckIcon", "Groupe d’étude", None),
    ("GroupIcon", "Club scolaire", None),
    ("GlobeEarthIcon", "Communauté locale", None),
    ("PaintPaletteIcon", "Artistes et créateurs", None),
];
const TERMES: &str = "https://discord.com/guidelines";
const HDR: f32 = 56.0;
/// Attente maximale de l'arrivée du serveur (GUILD_CREATE) après la réponse de création.
const ATTENTE: std::time::Duration = std::time::Duration::from_secs(30);
const NOM_MAX: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Etape { Accueil, Rejoindre, Genre, Perso }

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum CA { Open, Close, Back, Neutral, Own, ToJoin, Kind(u8), SkipKind, PickIcon, FocusName, FocusLink, Create, JoinLink }

pub(crate) struct Creer {
    etape: Option<Etape>,
    anim: Spring,
    sc: Scroll,
    pub(crate) nom: String,
    pub(crate) lien: String,
    icone: Option<(Image, String)>,
    selection_icone: bool,
    busy: bool,
    erreur: Option<String>,
    /// Serveur créé, en attente de GUILD_CREATE : (id, échéance).
    attente: Option<(Id, std::time::Instant)>,
    touch: Option<Touch>,
}
impl Default for Creer {
    fn default() -> Self {
        Creer { etape: None, anim: Spring::new(0.0), sc: Scroll::default(), nom: String::new(), lien: String::new(), icone: None, selection_icone: false,
            busy: false, erreur: None, attente: None, touch: None }
    }
}

/// Nom proposé par défaut : « Serveur de <nom d'affichage> ».
pub(crate) fn nom_par_defaut(affichage: &str) -> String { format!("Serveur de {affichage}").chars().take(NOM_MAX).collect() }

impl App {
    pub(crate) fn creer_open(&self) -> bool { self.creer.etape.is_some() && self.creer.anim.target > 0.5 }
    pub(crate) fn creer_visible(&self) -> bool { self.creer.etape.is_some() }

    pub(crate) fn creer_limiter(&mut self) {
        if let Focus::CreerNom = self.focus {
            if let Some((fin, _)) = self.creer.nom.char_indices().nth(NOM_MAX) { self.creer.nom.truncate(fin); }
        }
    }

    pub(crate) fn creer_step(&mut self, dt: f32) -> bool {
        let mut a = self.creer.anim.step(dt);
        a |= self.creer.sc.step(dt);
        if self.creer.anim.value == 0.0 && self.creer.anim.target == 0.0 && self.creer.etape.is_some() {
            self.creer = Creer::default();
        }
        if let Some((g, fin)) = self.creer.attente {
            if self.store.guild(g).is_some() {
                self.creer.attente = None;
                self.creer.anim.target = 0.0;
                self.chat_anim.target = 0.0;
                self.sel_guild = Some(g);
                self.tab = Tab::Servers;
            } else if std::time::Instant::now() >= fin {
                self.creer.attente = None; self.creer.busy = false;
                self.creer.erreur = Some("Serveur créé, mais il n’apparaît pas encore : réessaie dans un instant.".into());
            }
            a = true;
        }
        a
    }
    pub(crate) fn creer_settle(&mut self) {
        let s = &mut self.creer.anim; s.value = s.target; s.vel = 0.0;
        if s.target == 0.0 { self.creer = Creer::default(); }
    }

    pub(crate) fn creer_back(&mut self) -> bool {
        if !self.creer_open() { return false; }
        match self.creer.etape {
            Some(Etape::Perso) => self.creer.etape = Some(Etape::Genre),
            Some(Etape::Genre) | Some(Etape::Rejoindre) => self.creer.etape = Some(Etape::Accueil),
            _ => self.creer.anim.target = 0.0,
        }
        self.creer.sc = Scroll::default(); self.creer.erreur = None;
        if matches!(self.focus, Focus::CreerNom | Focus::CreerLien) { self.focus = Focus::None; }
        true
    }

    /// Réponse de `CreateGuild`.
    pub(crate) fn creer_event(&mut self, r: Result<Option<Id>, String>) {
        if self.creer.etape.is_none() { return; }
        match r {
            Ok(Some(g)) => {
                self.creer.attente = Some((g, std::time::Instant::now() + ATTENTE));
                self.creer.busy = true;
            }
            Ok(None) => { self.creer.busy = false; self.creer.anim.target = 0.0; }
            Err(m) => { self.creer.busy = false; self.creer.erreur = Some(m); }
        }
    }
    /// Captcha annulé pendant la création.
    pub(crate) fn creer_echec(&mut self, msg: &str) { self.creer.busy = false; self.creer.erreur = Some(msg.into()); }

    /// Icône choisie dans le sélecteur d'images (recadrage carré comme l'avatar).
    pub(crate) fn creer_icone_choisie(&mut self, fichiers: &[attach::Picked]) -> bool {
        if !std::mem::take(&mut self.creer.selection_icone) { return false; }
        let Some(f) = fichiers.first() else { return true };
        match settings::image_carree(f) {
            Some(i) => { self.creer.icone = Some(i); self.creer.erreur = None; }
            None => self.creer.erreur = Some("Image illisible.".into()),
        }
        true
    }

    pub(crate) fn creer_act(&mut self, a: CA) {
        match a {
            CA::Neutral => {}
            CA::Open => {
                self.focus = Focus::None;
                self.creer = Creer::default();
                self.creer.etape = Some(Etape::Accueil);
                self.creer.anim.target = 1.0;
            }
            CA::Close => { self.creer.anim.target = 0.0; if matches!(self.focus, Focus::CreerNom | Focus::CreerLien) { self.focus = Focus::None; } }
            CA::Back => { self.creer_back(); }
            CA::Own => { self.creer.etape = Some(Etape::Genre); self.creer.sc = Scroll::default(); self.creer.erreur = None; }
            CA::ToJoin => { self.creer.etape = Some(Etape::Rejoindre); self.creer.sc = Scroll::default(); self.creer.erreur = None; self.focus = Focus::CreerLien; }
            CA::Kind(_) | CA::SkipKind => {
                // le type de serveur n'est pas envoyé à Discord (question d'orientation du parcours)
                if self.creer.nom.is_empty() {
                    let me = self.store.me.as_ref().map(|u| u.display_name().to_string()).unwrap_or_default();
                    self.creer.nom = nom_par_defaut(&me);
                }
                self.creer.etape = Some(Etape::Perso); self.creer.sc = Scroll::default(); self.creer.erreur = None;
            }
            CA::PickIcon => { if !self.creer.busy { self.creer.selection_icone = true; self.attach_act(attach::AttachAction::Pick(attach::PickKind::Image)); } }
            CA::FocusName => self.focus = Focus::CreerNom,
            CA::FocusLink => self.focus = Focus::CreerLien,
            CA::JoinLink => {
                let Some(code) = links::code_depuis_saisie(&self.creer.lien) else {
                    self.creer.erreur = Some("Ce lien d’invitation est invalide.".into()); return;
                };
                self.focus = Focus::None;
                self.creer.anim.target = 0.0;
                self.open_link_from(&format!("https://discord.gg/{code}"), "Join Guild");
            }
            CA::Create => {
                if self.creer.busy { return; }
                let nom = self.creer.nom.trim().to_string();
                if nom.is_empty() { self.creer.erreur = Some("Donne un nom à ton serveur.".into()); return; }
                self.creer.busy = true; self.creer.erreur = None; self.focus = Focus::None;
                let icon = self.creer.icone.as_ref().map(|(_, u)| u.clone());
                self.cmd(Command::CreateGuild { name: nom, icon, template: MODELE_PERSO.into() });
            }
        }
    }

    /// Entrée Entrée du clavier.
    pub(crate) fn creer_enter(&mut self) {
        match self.focus { Focus::CreerLien => self.creer_act(CA::JoinLink), Focus::CreerNom => self.focus = Focus::None, _ => {} }
    }

    pub(crate) fn creer_input(&mut self, i: Input) -> bool {
        if !self.creer_open() { return false; }
        match i {
            Input::Down { x, y } => { self.creer.sc.dragging = true; self.creer.sc.vel = 0.0; self.creer.touch = Some(Touch::new(x, y)); }
            Input::Move { x, y } => {
                let Some(t) = self.creer.touch.as_mut() else { return true };
                let dy = y - t.y;
                if !t.moved && ((x - t.sx).abs() > 8.0 || (y - t.sy).abs() > 8.0) { t.moved = true; }
                t.x = x; t.y = y;
                t.samples.push((y, std::time::Instant::now())); if t.samples.len() > 6 { t.samples.remove(0); }
                if t.moved { self.creer.sc.drag(-dy); }
            }
            Input::Up { x, y } => {
                let Some(t) = self.creer.touch.take() else { return true };
                self.creer.sc.dragging = false;
                if t.moved { self.creer.sc.vel = -t.vel().clamp(-8000.0, 8000.0); return true; }
                if let Some(a) = self.hits.iter().rev().find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|(_, a)| a.clone()) {
                    self.act(a);
                } else if self.focus != Focus::None { self.focus = Focus::None; }
            }
            Input::Cancel => { self.creer.touch = None; self.creer.sc.dragging = false; }
            Input::Wheel { dy } => { let s = &mut self.creer.sc; s.offset = (s.offset - dy).clamp(0.0, s.max); }
            _ => return false,
        }
        true
    }

    // ------------------------------------------------------------------ rendu

    fn creer_bouton(&mut self, c: &Canvas, r: Rect, label: &str, primaire: bool, actif: bool, a: Action) {
        let (bg, fg) = if primaire { (self.theme.c("control-primary-background-default"), self.theme.c("control-primary-text-default")) }
            else { (self.theme.c("control-secondary-background-default"), self.theme.c("control-secondary-text-default")) };
        ui::rrect(c, r, 24.0, if actif { bg } else { ui::alpha(bg, 0.5) });
        ui::label_centered(c, &self.text, label, r, Style::new(16.0, 600, if actif { fg } else { ui::alpha(fg, 0.5) }), Some(1));
        if actif { self.hits.push((r, a)); }
    }

    fn creer_champ(&mut self, c: &Canvas, r: Rect, texte: &str, vide: &str, focus: Focus, a: CA) {
        ui::rrect(c, r, 12.0, self.theme.c("background-surface-high"));
        let focused = self.focus == focus;
        let border = if self.creer.erreur.is_some() && focus == Focus::CreerLien { self.theme.c("text-feedback-critical") } else if focused { self.theme.c("text-link") } else { Color::from_argb(20, 255, 255, 255) };
        ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), 12.0, 1.0, border);
        let tw = if texte.is_empty() {
            ui::label_vc(c, &self.text, vide, r.left + 14.0, r.top, r.height(), self.st(16.0, 500, "input-placeholder-text-default"), r.width() - 28.0);
            0.0
        } else { ui::label_vc(c, &self.text, texte, r.left + 14.0, r.top, r.height(), self.st(16.0, 500, "input-text-default"), r.width() - 28.0) };
        if focused && self.blink_on() { ui::fill(c, Rect::from_xywh(r.left + 14.0 + tw + 1.0, r.top + (r.height() - 20.0) / 2.0, 1.5, 20.0), self.theme.c("text-default")); }
        self.hits.push((r, Action::Creer(a)));
    }

    fn creer_para(&self, c: &Canvas, s: &str, st: Style, x: f32, y: f32, w: f32, align: TextAlign) -> f32 {
        let p = text::simple(&self.text, s, st, w, None, align);
        p.paint(c, (x, y));
        p.height()
    }

    pub(crate) fn draw_creer(&mut self, c: &Canvas) {
        let Some(etape) = self.creer.etape else { return };
        let (w, h) = (self.w, self.h);
        let v = self.creer.anim.value.clamp(0.0, 1.0);
        let top = self.inset_top;
        let erreur = self.creer.erreur.clone();
        let busy = self.creer.busy;
        self.hits.clear();
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb((v * 90.0) as u8, 0, 0, 0));
        c.save();
        c.translate((0.0, h * (1.0 - v)));
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), self.theme.c("background-base-lower"));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Creer(CA::Neutral)));
        // barre du bas fixe selon l'étape
        let bas_h = match etape { Etape::Accueil => 0.0, Etape::Genre => 64.0, _ => 72.0 };
        let kb = self.keyboard;
        let bottom = if kb > 0.0 { h - kb } else { h };
        let bar_h = if bas_h == 0.0 { 0.0 } else { bas_h + if kb > 0.0 { 0.0 } else { self.inset_bottom } };
        let zone_bas = bottom - bar_h;
        let zone_haut = top + HDR;
        // contenu défilant
        c.save();
        c.clip_rect(Rect::from_ltrb(0.0, zone_haut, w, zone_bas), None, true);
        let mut y = zone_haut + 4.0 - self.creer.sc.offset;
        let debut = y;
        let cw = w - 32.0;
        let titre = self.st(26.0, 800, "text-strong");
        let corps = self.st(16.0, 500, "text-default");
        match etape {
            Etape::Accueil => {
                y += self.creer_para(c, "Crée ton serveur", titre, 16.0, y, cw, TextAlign::Center) + 8.0;
                y += self.creer_para(c, "Ton serveur est l’endroit où toi et tes amis passez du temps ensemble. Crée le tien et lance-toi à discuter.", corps, 24.0, y, w - 48.0, TextAlign::Center) + 20.0;
                let r = Rect::from_xywh(16.0, y, cw, 48.0);
                self.creer_bouton(c, r, "Créer le mien", true, true, Action::Creer(CA::Own));
                y += 48.0 + 24.0;
                ui::label_vc(c, &self.text, "Commencer à partir d’un modèle", 16.0, y, 24.0, self.st(14.0, 700, "text-muted"), cw);
                y += 30.0;
                for (ic, nom, code) in MODELES {
                    let r = Rect::from_xywh(16.0, y, cw, 56.0);
                    ui::rrect(c, r, 12.0, self.theme.c("background-surface-high"));
                    let dispo = code.is_some();
                    let col = if dispo { self.theme.c("icon-default") } else { self.theme.c("icon-muted") };
                    self.icons.draw(c, ic, r.left + 16.0, r.top + 16.0, 24.0, col);
                    ui::label_vc(c, &self.text, nom, r.left + 52.0, r.top, 56.0, self.st(16.0, 600, if dispo { "text-strong" } else { "text-muted" }), cw - 52.0 - 72.0);
                    if dispo { self.icons.draw(c, "ChevronSmallRightIcon", r.right - 36.0, r.top + 16.0, 24.0, self.theme.c("icon-muted")); }
                    else {
                        let st = self.st(12.0, 600, "text-muted");
                        let (tw, _) = ui::measure(&self.text, "Bientôt", st);
                        let tag = Rect::from_xywh(r.right - tw - 28.0, r.top + 17.0, tw + 20.0, 22.0);
                        ui::rrect(c, tag, 11.0, self.theme.c("background-mod-subtle"));
                        ui::label_centered(c, &self.text, "Bientôt", tag, st, Some(1));
                    }
                    y += 56.0 + 8.0;
                }
                y += 12.0;
                ui::fill(c, Rect::from_xywh(16.0, y, cw, 0.9), self.theme.c("background-mod-subtle"));
                y += 20.0;
                ui::label_centered(c, &self.text, "Tu as déjà une invitation ?", Rect::from_xywh(16.0, y, cw, 24.0), self.st(16.0, 700, "text-strong"), Some(1));
                y += 34.0;
                self.creer_bouton(c, Rect::from_xywh(16.0, y, cw, 48.0), "Rejoindre un serveur", false, true, Action::Creer(CA::ToJoin));
                y += 48.0 + 24.0 + self.inset_bottom;
            }
            Etape::Rejoindre => {
                y += self.creer_para(c, "Rejoins un serveur", titre, 16.0, y, cw, TextAlign::Center) + 8.0;
                y += self.creer_para(c, "Entre une invitation ci-dessous pour rejoindre un serveur existant.", corps, 24.0, y, w - 48.0, TextAlign::Center) + 24.0;
                ui::label_vc(c, &self.text, "LIEN D’INVITATION", 16.0, y, 20.0, self.st(12.0, 700, "text-muted"), cw);
                y += 26.0;
                let lien = self.creer.lien.clone();
                self.creer_champ(c, Rect::from_xywh(16.0, y, cw, 48.0), &lien, "https://discord.gg/hTKzmak", Focus::CreerLien, CA::FocusLink);
                y += 48.0 + 10.0;
                if let Some(e) = &erreur { y += self.creer_para(c, e, self.st(14.0, 500, "text-feedback-critical"), 16.0, y, cw, TextAlign::Left) + 8.0; }
                y += self.creer_para(c, "Les invitations ressemblent à hTKzmak, discord.gg/hTKzmak ou https://discord.gg/hTKzmak.", self.st(13.0, 500, "text-muted"), 16.0, y, cw, TextAlign::Left) + 16.0;
            }
            Etape::Genre => {
                y += self.creer_para(c, "Dis-nous en plus sur ton serveur", titre, 16.0, y, cw, TextAlign::Center) + 8.0;
                y += self.creer_para(c, "Pour t’aider à t’organiser, dis-nous si ton nouveau serveur est réservé à quelques amis ou à une communauté plus grande.", corps, 24.0, y, w - 48.0, TextAlign::Center) + 24.0;
                for (k, (ic, nom)) in [("GlobeEarthIcon", "Pour un club ou une communauté"), ("FriendsIcon", "Pour mes amis et moi")].into_iter().enumerate() {
                    let r = Rect::from_xywh(16.0, y, cw, 64.0);
                    ui::rrect(c, r, 12.0, self.theme.c("background-surface-high"));
                    self.icons.draw(c, ic, r.left + 16.0, r.top + 20.0, 24.0, self.theme.c("icon-default"));
                    let p = text::simple(&self.text, nom, self.st(16.0, 600, "text-strong"), cw - 56.0 - 48.0, Some(2), TextAlign::Left);
                    p.paint(c, (r.left + 56.0, r.top + (64.0 - p.height()) / 2.0));
                    self.icons.draw(c, "ChevronSmallRightIcon", r.right - 36.0, r.top + 20.0, 24.0, self.theme.c("icon-muted"));
                    self.hits.push((r, Action::Creer(CA::Kind(k as u8))));
                    y += 64.0 + 10.0;
                }
            }
            Etape::Perso => {
                y += self.creer_para(c, "Personnalise ton serveur", titre, 16.0, y, cw, TextAlign::Center) + 8.0;
                y += self.creer_para(c, "Donne une personnalité à ton nouveau serveur en choisissant un nom et une icône. Tu pourras toujours les modifier plus tard.", corps, 24.0, y, w - 48.0, TextAlign::Center) + 22.0;
                // sélecteur d'icône
                let ir = Rect::from_xywh(w / 2.0 - 48.0, y, 96.0, 96.0);
                match &self.creer.icone {
                    Some((img, _)) => ui::image_rrect(c, img, ir, 48.0),
                    None => {
                        ui::rrect(c, ir, 48.0, self.theme.c("background-surface-high"));
                        ui::stroke_rrect(c, ir.with_inset((1.0, 1.0)), 47.0, 2.0, self.theme.c("icon-muted"));
                        self.icons.draw(c, "CameraIcon", ir.left + 30.0, ir.top + 18.0, 36.0, self.theme.c("icon-default"));
                        ui::label_centered(c, &self.text, "TÉLÉCHARGER", Rect::from_xywh(ir.left, ir.top + 62.0, 96.0, 20.0), self.st(9.0, 700, "text-muted"), Some(1));
                    }
                }
                ui::circle(c, ir.right - 6.0, ir.top + 8.0, 15.0, self.theme.c("background-base-lower"));
                ui::circle(c, ir.right - 6.0, ir.top + 8.0, 12.0, self.theme.c("control-primary-background-default"));
                self.icons.draw(c, "PlusSmallIcon", ir.right - 15.0, ir.top - 1.0, 18.0, self.theme.c("control-primary-text-default"));
                self.hits.push((ir.with_outset((8.0, 8.0)), Action::Creer(CA::PickIcon)));
                y += 96.0 + 22.0;
                ui::label_vc(c, &self.text, "NOM DU SERVEUR", 16.0, y, 20.0, self.st(12.0, 700, "text-muted"), cw);
                y += 26.0;
                let nom = self.creer.nom.clone();
                self.creer_champ(c, Rect::from_xywh(16.0, y, cw, 48.0), &nom, "Nom du serveur", Focus::CreerNom, CA::FocusName);
                y += 48.0 + 12.0;
                if let Some(e) = &erreur { y += self.creer_para(c, e, self.st(14.0, 500, "text-feedback-critical"), 16.0, y, cw, TextAlign::Left) + 8.0; }
                ui::label_centered(c, &self.text, "En créant un serveur, tu acceptes les", Rect::from_xywh(16.0, y, cw, 18.0), self.st(12.0, 500, "text-muted"), Some(1));
                let lr = Rect::from_xywh(16.0, y + 18.0, cw, 20.0);
                ui::label_centered(c, &self.text, "Règles de la communauté de Discord", lr, self.st(12.0, 600, "text-link"), Some(1));
                self.hits.push((lr.with_outset((0.0, 8.0)), Action::Ct(pins::CtAction::OpenUrl(TERMES.into()))));
                y += 48.0;
            }
        }
        self.creer.sc.max = (y - debut - (zone_bas - zone_haut) + 8.0).max(0.0);
        c.restore();
        // barre du bas
        if bar_h > 0.0 {
            ui::fill(c, Rect::from_ltrb(0.0, zone_bas, w, bottom), self.theme.c("background-base-lowest"));
            ui::fill(c, Rect::from_xywh(0.0, zone_bas, w, 0.9), self.theme.c("background-mod-subtle"));
            let br = Rect::from_xywh(16.0, zone_bas + 12.0, cw, 48.0);
            match etape {
                Etape::Rejoindre => { let ok = !self.creer.lien.trim().is_empty(); self.creer_bouton(c, br, "Rejoindre le serveur", true, ok, Action::Creer(CA::JoinLink)); }
                Etape::Perso => { let ok = !self.creer.nom.trim().is_empty() && !busy; self.creer_bouton(c, br, if busy { "Création…" } else { "Créer un serveur" }, true, ok, Action::Creer(CA::Create)); }
                Etape::Genre => {
                    let r = Rect::from_xywh(16.0, zone_bas + 8.0, cw, 44.0);
                    ui::label_centered(c, &self.text, "Ignorer cette question", r, self.st(16.0, 600, "text-link"), Some(1));
                    self.hits.push((r, Action::Creer(CA::SkipKind)));
                }
                Etape::Accueil => {}
            }
        }
        // en-tête
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, zone_haut), self.theme.c("background-base-lower"));
        let (ic, a) = if etape == Etape::Accueil { ("XSmallIcon", CA::Close) } else { ("ArrowLargeLeftIcon", CA::Back) };
        self.icons.draw(c, ic, 16.0, top + 16.0, 24.0, self.theme.c("icon-default"));
        self.hits.push((Rect::from_xywh(0.0, top, 56.0, HDR), Action::Creer(a)));
        c.restore();
    }

    /// Étapes de capture : `creer` (accueil), `creer:rejoindre[:lien]`, `creer:genre`, `creer:perso[:nom]`, `creer:erreur:<texte>`.
    pub fn creer_test_step(&mut self, s: &str) -> bool {
        let p: Vec<&str> = s.splitn(3, ':').collect();
        if p[0] != "creer" { return false; }
        if self.creer.etape.is_none() && p.get(1) != Some(&"rail") { self.creer_act(CA::Open); }
        match p.as_slice() {
            ["creer"] => {}
            ["creer", "rejoindre"] => self.creer_act(CA::ToJoin),
            ["creer", "rejoindre", l] => { self.creer_act(CA::ToJoin); self.creer.lien = l.to_string(); }
            ["creer", "genre"] => self.creer_act(CA::Own),
            ["creer", "perso"] => { self.creer_act(CA::Own); self.creer_act(CA::SkipKind); }
            ["creer", "perso", n] => { self.creer_act(CA::Own); self.creer_act(CA::SkipKind); self.creer.nom = n.to_string(); }
            ["creer", "erreur", m] => self.creer.erreur = Some(m.to_string()),
            ["creer", "icone", f] => {
                let bytes = std::fs::read(f).unwrap_or_default();
                self.creer.selection_icone = true;
                self.creer_icone_choisie(&[attach::Picked { name: "icone.png".into(), mime: "image/png".into(), bytes }]);
            }
            ["creer", "rail"] => { self.creer.anim.value = 0.0; self.creer.anim.target = 0.0; self.creer = Creer::default(); self.sc_guilds.offset = 100000.0; }
            ["creer", "creer"] => self.creer_act(CA::Create),
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nom_pre_rempli() {
        assert_eq!(nom_par_defaut("Clem"), "Serveur de Clem");
        assert_eq!(nom_par_defaut(&"x".repeat(200)).chars().count(), NOM_MAX);
    }
    #[test]
    fn modele_officiel() {
        assert_eq!(MODELE_PERSO, "2TffvPucqHkN");
        assert!(MODELES.iter().all(|m| m.2.is_none()), "seul « Créer le mien » a un code certain");
    }
}
