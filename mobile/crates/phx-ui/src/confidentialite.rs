//! Pages « Données et confidentialité » et « Contenu et social » des Paramètres.
//!
//! Réglages dont le champ protobuf ET le libellé sont certains (spec) : modifiables, écriture immédiate via
//! l'éditeur protobuf du cœur (`Command::ProtoEdit`). Les autres : grisés, pastille « Bientôt », message au
//! toucher, aucune requête. Les octets de `PreloadedUserSettings` arrivent par `Event::Settings`.
use super::*;
use phx_core::proto::{self, Value};
use skia_safe::Point;
use super::settings::SA;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ConfPage { Donnees, Contenu, Bloques, Ignores, Sensible }

impl ConfPage {
    pub(crate) fn titre(self) -> &'static str { match self {
        Self::Donnees => "Données et confidentialité", Self::Contenu => "Contenu et social",
        Self::Bloques => "Comptes bloqués", Self::Ignores => "Comptes ignorés", Self::Sensible => "Filtres de contenu sensible",
    } }
    /// Page d'où l'on vient (None : la page Paramètres).
    pub(crate) fn parent(self) -> Option<ConfPage> { match self {
        Self::Bloques | Self::Ignores | Self::Sensible => Some(Self::Contenu), _ => None,
    } }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum CA {
    Ouvrir(ConfPage),
    /// Réglage inconnu / incertain : message « Bientôt », aucune requête.
    Bientot,
    /// Écriture protobuf immédiate (chemin de champs, valeur).
    Ecrire(&'static [u32], Value),
    /// Bascule d'un réglage « serveurs » : demande d'abord s'il s'applique aux serveurs existants.
    /// `true` : messages privés (sinon demandes de message) ; second champ : nouvel état de la restriction.
    DemanderServeurs(bool, bool),
    /// Applique le défaut (nouveaux serveurs) et, si `existants`, tous les serveurs actuels.
    AppliquerServeurs { mp: bool, restreint: bool, existants: bool },
    /// Bouton `i` du dialogue de choix courant.
    Choix(usize),
    Debloquer(Id),
    NePlusIgnorer(Id),
    FermerDialogue,
    Rien,
}

#[derive(Default)]
pub(crate) struct ConfUi {
    /// Octets bruts de PreloadedUserSettings (None : pas encore reçus).
    pub proto: Option<Vec<u8>>,
    /// Boîte de dialogue : (titre, message).
    dialogue: Option<(String, String)>,
    /// Boutons du dialogue (libellé, action, critique) ; vide : simple « OK ».
    boutons: Vec<(String, SA, bool)>,
    /// Comptes déjà débloqués / « plus ignorés » dans cette session (masqués sans attendre la gateway).
    retires: HashSet<Id>,
}

/// Serveurs dont les MP sont coupés (`restricted_guild_ids`), et dont les demandes de message sont filtrées.
const PRIVACY_RESTRICTED_IDS: &[u32] = &[8, 3];
const PRIVACY_MSG_REQUEST_IDS: &[u32] = &[8, 16];

const MSG_BIENTOT: &str = "Ce réglage n'est pas encore disponible dans Fenix.";

// Chemins de champs (PreloadedUserSettings) : voir la spec.
const PRIVACY_PROFILE_VISIBILITY: &[u32] = &[8, 32];
const PRIVACY_RESTRICTED_V2: &[u32] = &[8, 27];
const PRIVACY_RESTRICTED_V1: &[u32] = &[8, 4];
const PRIVACY_MSG_REQUEST: &[u32] = &[8, 17];
const PRIVACY_FRIEND_SOURCE: &[u32] = &[8, 11];
const PRIVACY_HIDE_NOTES: &[u32] = &[8, 33];
const TEXT_DM_SPAM_V2: &[u32] = &[6, 27];
const TEXT_NSFW_COMMANDS: &[u32] = &[6, 23];

const CARD_PAD: f32 = 16.0;
const TEXT_X: f32 = 28.0;

enum Ctl { Toggle(bool), Radio(bool), Chevron, Aucun }

struct Ligne { titre: String, desc: String, ctl: Ctl, bientot: bool, action: CA, icone: &'static str }

impl Ligne {
    fn new(titre: &str, ctl: Ctl, action: CA) -> Self { Ligne { titre: titre.into(), desc: String::new(), ctl, bientot: false, action, icone: "" } }
    fn desc(mut self, d: &str) -> Self { self.desc = d.into(); self }
    fn bientot(mut self) -> Self { self.bientot = true; self.action = CA::Bientot; self }
    fn icone(mut self, i: &'static str) -> Self { self.icone = i; self }
}

impl App {
    fn rw(&self, path: &[u32]) -> Option<u64> { self.conf.proto.as_deref().and_then(|b| proto::get_wrapper(b, path)) }
    fn rv(&self, path: &[u32]) -> Option<u64> { self.conf.proto.as_deref().and_then(|b| proto::get_varint(b, path)) }

    // ------------------------------------------------------------------ événements et actions

    pub(super) fn conf_settings_event(&mut self, b: Vec<u8>) { self.rail_settings_event(&b); self.conf.proto = Some(b); }
    pub(super) fn conf_error_event(&mut self, m: String) {
        if !self.settings_open() { return; } self.conf.boutons.clear(); self.conf.dialogue = Some(("Réglage non modifié".into(), m)); }
    /// Dialogue à boutons.
    pub(super) fn conf_dialogue_choix(&mut self, titre: &str, msg: &str, boutons: Vec<(String, SA, bool)>) {
        self.conf.boutons = boutons; self.conf.dialogue = Some((titre.into(), msg.into()));
    }
    /// Lecture protobuf pour les autres écrans (tiroir du serveur).
    pub(super) fn conf_ids(&self, path: &[u32]) -> Vec<u64> { self.conf.proto.as_deref().and_then(|b| proto::get_ids(b, path)).unwrap_or_default() }
    pub(super) fn conf_proto_charge(&self) -> bool { self.conf.proto.is_some() }
    /// Échec d'une écriture hors protobuf : message, puis rechargement de l'état réel.
    pub(super) fn conf_echec_event(&mut self, message: String, flags: Option<(Id, u64)>) {
        if let Some((g, f)) = flags { if f == 0 { self.store.guild_flags.remove(&g); } else { self.store.guild_flags.insert(g, f); } self.store.version += 1; }
        // hors des Paramètres (tiroir du serveur) : retour arrière silencieux, pas de dialogue invisible
        if self.settings_open() { self.conf_error_event(message); }
    }
    pub(super) fn conf_dialogue_ouvert(&self) -> bool { self.conf.dialogue.is_some() }
    pub(super) fn conf_fermer_dialogue(&mut self) { self.conf.dialogue = None; self.conf.boutons.clear(); }

    pub(super) fn conf_act(&mut self, a: CA) {
        match a {
            CA::Ouvrir(p) => self.ouvrir_page_conf(p),
            CA::Bientot => { self.conf.boutons.clear(); self.conf.dialogue = Some(("Bientôt".into(), MSG_BIENTOT.into())) }
            CA::DemanderServeurs(mp, restreint) => {
                let (nom, etat) = if mp { ("les messages privés", if restreint { "désactivés" } else { "activés" }) } else { ("les demandes de message", if restreint { "filtrées" } else { "non filtrées" }) };
                let msg = format!("Veux-tu aussi appliquer ce réglage à tous tes serveurs actuels ? Sinon, il ne concernera que les serveurs que tu rejoindras ensuite ({nom} : {etat}).");
                self.conf_dialogue_choix("Serveurs existants ?", &msg, vec![
                    ("Appliquer à tous les serveurs".into(), SA::Conf(CA::AppliquerServeurs { mp, restreint, existants: true }), false),
                    ("Nouveaux serveurs seulement".into(), SA::Conf(CA::AppliquerServeurs { mp, restreint, existants: false }), false),
                    ("Annuler".into(), SA::Neutral, false),
                ]);
            }
            CA::AppliquerServeurs { mp, restreint, existants } => {
                let (defaut, liste) = if mp { (PRIVACY_RESTRICTED_V2, PRIVACY_RESTRICTED_IDS) } else { (PRIVACY_MSG_REQUEST, PRIVACY_MSG_REQUEST_IDS) };
                self.cmd(Command::ProtoEdit { edits: vec![(defaut.to_vec(), Value::Wrapper(restreint as u64))] });
                if existants {
                    let ids: Vec<u64> = self.store.guilds.iter().map(|g| g.id.0).collect();
                    let (ajouter, retirer) = if restreint { (ids, vec![]) } else { (vec![], ids) };
                    self.cmd(Command::ProtoIds { path: liste.to_vec(), ajouter, retirer });
                }
            }
            CA::Choix(i) => {
                let b = self.conf.boutons.get(i).cloned();
                self.conf_fermer_dialogue();
                if let Some((_, sa, _)) = b { self.settings_act(sa); }
            }
            CA::Ecrire(path, v) => self.cmd(Command::ProtoEdit { edits: vec![(path.to_vec(), v)] }),
            CA::Debloquer(u) => { self.conf.retires.insert(u); self.cmd(Command::RemoveRelationship { user: u }); }
            CA::NePlusIgnorer(u) => { self.conf.retires.insert(u); self.cmd(Command::Ignore { user: u, ignore: false }); }
            CA::FermerDialogue => self.conf_fermer_dialogue(),
            CA::Rien => {}
        }
    }

    // ------------------------------------------------------------------ éléments graphiques

    fn style_titre(&self, bientot: bool) -> Style {
        self.st(15.8, 500, if bientot { "text-muted" } else { "text-strong" }).lh(19.0)
    }
    fn style_desc(&self) -> Style { self.st(11.3, 400, "text-muted").lh(15.8) }

    /// Titre de section (gris, hors carte).
    fn conf_section(&mut self, c: &Canvas, y: f32, t: &str) -> f32 {
        let p = text::simple(&self.text, t, self.st(16.0, 400, "text-muted").lh(19.0), self.w - 32.0, None, TextAlign::Left);
        p.paint(c, Point::new(16.0, y));
        y + p.height() + 10.0
    }

    /// Texte explicatif sous une carte, avec lien bleu inerte.
    fn conf_pied(&mut self, c: &Canvas, y: f32, avant: &str, lien: &str, apres: &str) -> f32 {
        self.conf_pied_taille(c, y, avant, lien, apres, 12.0)
    }
    fn conf_pied_taille(&mut self, c: &Canvas, y: f32, avant: &str, lien: &str, apres: &str, taille: f32) -> f32 {
        let st = self.st(taille, 400, "text-muted").lh(taille * 1.32);
        let mut b = ParagraphBuilder::new(&text::para_style(TextAlign::Left, None), &self.text.fc);
        b.push_style(&st.to_skia());
        b.add_text(avant);
        if !lien.is_empty() {
            b.push_style(&Style { color: self.theme.c("text-link"), ..st }.to_skia());
            b.add_text(lien);
            b.push_style(&st.to_skia());
            b.add_text(apres);
        }
        let mut p = b.build();
        p.layout(self.w - 32.0);
        p.paint(c, Point::new(16.0, y + 8.0));
        y + 8.0 + p.height() + 22.0
    }

    pub(crate) fn conf_switch(&self, c: &Canvas, cx: f32, cy: f32, on: bool, dim: bool) {
        let (w, h) = (54.0, 27.0);
        let r = Rect::from_xywh(cx - w / 2.0, cy - h / 2.0, w, h);
        let a = if dim { 0.5 } else { 1.0 };
        let marge = 3.0;
        let kr = h / 2.0 - marge;
        if on {
            ui::rrect(c, r, h / 2.0, ui::alpha(self.theme.c("background-brand"), a));
            ui::circle(c, r.right - h / 2.0, cy, kr, ui::alpha(Color::WHITE, a));
        } else {
            ui::stroke_rrect(c, Rect::from_xywh(r.left + 0.75, r.top + 0.75, w - 1.5, h - 1.5), h / 2.0 - 0.75, 1.5, ui::alpha(self.theme.c("text-muted"), 0.35 * a));
            ui::circle(c, r.left + h / 2.0, cy, kr, ui::alpha(if dim { Color::from_rgb(150, 150, 155) } else { Color::WHITE }, if dim { 0.9 } else { 1.0 }));
        }
    }

    fn conf_radio(&self, c: &Canvas, cx: f32, cy: f32, on: bool, dim: bool) {
        let a = if dim { 0.5 } else { 1.0 };
        if on {
            ui::circle(c, cx, cy, 12.0, ui::alpha(self.theme.c("background-brand"), a));
            ui::circle(c, cx, cy, 4.5, ui::alpha(Color::WHITE, a));
        } else {
            ui::circle(c, cx, cy, 12.0, ui::alpha(self.theme.c("text-muted"), 0.7 * a));
            ui::circle(c, cx, cy, 10.5, self.surface_parametres(true));
        }
    }

    fn conf_pastille(&self, c: &Canvas, x: f32, y: f32) -> f32 {
        let st = Style::new(10.5, 700, self.theme.c("text-default"));
        let tw = ui::measure(&self.text, "Bientôt", st).0.ceil();
        let r = Rect::from_xywh(x, y, tw + 12.0, 17.0);
        ui::rrect(c, r, 8.5, self.theme.c("background-mod-strong"));
        ui::label_centered(c, &self.text, "Bientôt", r, st, Some(1));
        r.width()
    }

    /// Carte de lignes (interrupteurs, boutons radio, chevrons).
    fn conf_carte(&mut self, c: &Canvas, y: f32, lignes: Vec<Ligne>) -> f32 {
        let w = self.w;
        let top = y;
        let mut y = y;
        let mut mesures = vec![];
        for l in &lignes {
            let ix = if l.icone.is_empty() { TEXT_X } else { 74.0 };
            let reserve = match l.ctl { Ctl::Toggle(_) => 100.0, Ctl::Radio(_) => 72.0, Ctl::Chevron => 64.0, Ctl::Aucun => 32.0 };
            let largeur = (w - ix - reserve).max(60.0);
            let pt = text::simple(&self.text, &l.titre, self.style_titre(l.bientot), largeur, None, TextAlign::Left);
            let pd = (!l.desc.is_empty()).then(|| text::simple(&self.text, &l.desc, self.style_desc(), largeur, None, TextAlign::Left));
            // pastille « Bientôt » : à la suite de la dernière ligne du titre si la place suffit, sinon dessous
            let pastille = if l.bientot {
                let lm = pt.get_line_metrics();
                let dern = lm.last().map(|m| m.width as f32).unwrap_or(0.0);
                let en_ligne = dern + 8.0 + 52.0 <= largeur;
                Some(en_ligne)
            } else { None };
            let mut h = CARD_PAD + pt.height() + CARD_PAD;
            if let Some(d) = &pd { h += 4.0 + d.height(); }
            if pastille == Some(false) { h += 21.0; }
            mesures.push((y, h.max(54.0), ix, pt, pd, pastille));
            y += h.max(54.0);
        }
        ui::rrect(c, Rect::from_xywh(16.0, top, w - 32.0, y - top), 12.0, self.surface_parametres(true));
        for (l, (ry, h, ix, pt, pd, pastille)) in lignes.iter().zip(mesures) {
            if ry != top { ui::fill(c, Rect::from_xywh(TEXT_X, ry, w - 16.0 - TEXT_X, 0.65), self.theme.c("background-mod-normal")); }
            let cy = ry + h / 2.0;
            if !l.icone.is_empty() { self.conf_icone(c, l.icone, 30.0, cy - 14.0, 28.0); }
            let contenu_h = pt.height() + pd.as_ref().map_or(0.0, |d| 4.0 + d.height()) + if pastille == Some(false) { 21.0 } else { 0.0 };
            let ty = ry + (h - contenu_h) / 2.0;
            pt.paint(c, Point::new(ix, ty));
            if let Some(en_ligne) = pastille {
                let dern = pt.get_line_metrics().last().map(|m| m.width as f32).unwrap_or(0.0);
                if en_ligne { self.conf_pastille(c, ix + dern + 8.0, ty + pt.height() - 18.0); }
                else { self.conf_pastille(c, ix, ty + pt.height() + 4.0); }
            }
            if let Some(d) = &pd {
                let dy = ty + pt.height() + 4.0 + if pastille == Some(false) { 21.0 } else { 0.0 };
                d.paint(c, Point::new(ix, dy));
            }
            let (cx, dim) = (w - 28.0 - 26.0, l.bientot);
            match l.ctl {
                Ctl::Toggle(on) => self.conf_switch(c, cx, cy, on, dim),
                Ctl::Radio(on) => self.conf_radio(c, w - 28.0 - 14.0, cy, on, dim),
                Ctl::Chevron => self.icons.draw(c, "ChevronSmallRightIcon", w - 52.0, cy - 12.0, 24.0, self.theme.c("icon-muted")),
                Ctl::Aucun => {}
            }
            if l.action != CA::Rien { self.hits.push((Rect::from_xywh(16.0, ry, w - 32.0, h), Action::Settings(SA::Conf(l.action.clone())))); }
        }
        y + 22.0
    }

    fn conf_icone(&self, c: &Canvas, nom: &str, x: f32, y: f32, size: f32) {
        let col = self.theme.c("icon-default");
        if nom == "bloque" {
            let (cx, cy, r) = (x + size / 2.0, y + size / 2.0, size * 0.40);
            let mut p = skia_safe::Paint::default();
            p.set_anti_alias(true); p.set_style(skia_safe::paint::Style::Stroke); p.set_stroke_width(2.4); p.set_color(col);
            c.draw_circle((cx, cy), r, &p);
            let d = r * 0.707;
            c.draw_line((cx - d, cy + d), (cx + d, cy - d), &p);
        } else {
            self.icons.draw(c, nom, x, y, size, col);
        }
    }

    // ------------------------------------------------------------------ pages

    pub(super) fn dessiner_conf(&mut self, c: &Canvas, y: f32, page: ConfPage) -> f32 {
        match page {
            ConfPage::Donnees => self.page_donnees(c, y),
            ConfPage::Contenu => self.page_contenu(c, y),
            ConfPage::Bloques => self.page_comptes(c, y, true),
            ConfPage::Ignores => self.page_comptes(c, y, false),
            ConfPage::Sensible => self.page_sensible(c, y),
        }
    }

    fn page_donnees(&mut self, c: &Canvas, y: f32) -> f32 {
        let y = self.conf_section(c, y, "Partager mon profil complet avec");
        let pv = match self.rv(PRIVACY_PROFILE_VISIBILITY).unwrap_or(0) { 0 => 3, v => v };
        let y = self.conf_carte(c, y, vec![
            Ligne::new("Ami(e)s et tous les serveurs", Ctl::Radio(pv == 3), CA::Ecrire(PRIVACY_PROFILE_VISIBILITY, Value::Varint(3))).desc("Ton profil complet est visible pour tes ami(e)s et tous les serveurs que tu rejoins."),
            Ligne::new("Ami(e)s et petits serveurs uniquement", Ctl::Radio(pv == 2), CA::Ecrire(PRIVACY_PROFILE_VISIBILITY, Value::Varint(2))).desc("Ton profil complet est visible pour tes ami(e)s et tous les serveurs de 200 membres ou moins que tu rejoins. Toutes les autres personnes n'en voient qu'une version limitée."),
        ]);
        self.conf_pied(c, y - 14.0, "Tes messages, serveurs et réglages sont stockés sur ton instance, gérée par son administrateur.", "", "")
    }

    fn page_contenu(&mut self, c: &Canvas, y: f32) -> f32 {
        let nb_bloques = self.comptes(true).len();
        let nb_ignores = self.comptes(false).len();
        let mut y = self.conf_carte(c, y, vec![Ligne::new("Filtres de contenu sensible", Ctl::Chevron, CA::Ouvrir(ConfPage::Sensible)).icone("ImageWarningIcon")]);
        y = self.conf_pied(c, y - 14.0, "Choisis la façon dont tu veux voir le contenu média à base d'images détecté par les filtres de contenu sensible. ", "", "");

        y = self.conf_section(c, y, "Spam en messages privés");
        let spam = match self.rv(TEXT_DM_SPAM_V2).unwrap_or(0) { 0 => 2, v => v };
        y = self.conf_carte(c, y, vec![
            Ligne::new("Filtrer tout", Ctl::Radio(spam == 3), CA::Ecrire(TEXT_DM_SPAM_V2, Value::Varint(3))).desc("Tous les MP seront filtrés s'ils contiennent du spam"),
            Ligne::new("Filtrer pour les personnes qui ne font pas partie des amis", Ctl::Radio(spam == 2), CA::Ecrire(TEXT_DM_SPAM_V2, Value::Varint(2))).desc("Les MP des utilisateurs qui ne font pas partie de tes amis seront filtrés s'ils contiennent du spam"),
            Ligne::new("Ne pas filtrer", Ctl::Radio(spam == 1), CA::Ecrire(TEXT_DM_SPAM_V2, Value::Varint(1))).desc("Les MP ne seront pas filtrés même s'ils contiennent du spam"),
        ]);
        y = self.conf_pied(c, y - 14.0, "Envoie automatiquement les MP qui pourraient contenir du spam dans une boîte de réception à part. ", "En savoir plus", "");

        y = self.conf_section(c, y, "Commandes de limite d'âge");
        let nsfw = self.rw(TEXT_NSFW_COMMANDS).unwrap_or(0) != 0;
        y = self.conf_carte(c, y, vec![Ligne::new("Activer les commandes de limite d'âge", Ctl::Toggle(nsfw), CA::Ecrire(TEXT_NSFW_COMMANDS, Value::Wrapper(!nsfw as u64))).desc("Depuis les applications dans les messages privés")]);
        y = self.conf_pied(c, y - 14.0, "Ce réglage s'applique à toutes les applications. Il autorise les personnes de 18 ans et plus à accéder aux commandes marquées comme soumises à une limite d'âge dans les messages privés.", "", "");

        y = self.conf_section(c, y, "Paramètres du serveur");
        let mp_off = self.rw(PRIVACY_RESTRICTED_V2).or_else(|| self.rv(PRIVACY_RESTRICTED_V1)).unwrap_or(0) != 0;
        let demandes = self.rw(PRIVACY_MSG_REQUEST).unwrap_or(0) != 0;
        y = self.conf_carte(c, y, vec![
            Ligne::new("Messages privés", Ctl::Toggle(!mp_off), CA::DemanderServeurs(true, !mp_off)).desc("Autoriser les MP des autres membres de serveurs"),
            Ligne::new("Demandes de message", Ctl::Toggle(demandes), CA::DemanderServeurs(false, !demandes)).desc("Filtre les messages venant des membres du serveur que tu pourrais ne pas connaître."),
        ]);

        y = self.conf_section(c, y, "Demandes d'amis");
        let fl = self.rw(PRIVACY_FRIEND_SOURCE).unwrap_or(14);
        y = self.conf_carte(c, y, vec![
            Ligne::new("Tout le monde", Ctl::Toggle(fl & 8 != 0), CA::Rien).bientot(),
            Ligne::new("Les amis de tes amis", Ctl::Toggle(fl & 2 != 0), CA::Rien).bientot(),
            Ligne::new("Les membres du serveur", Ctl::Toggle(fl & 4 != 0), CA::Rien).bientot(),
        ]);
        // hide_friend_request_notes : true = notes masquées ; l'interrupteur « Afficher » est l'inverse
        let afficher = self.rw(PRIVACY_HIDE_NOTES).unwrap_or(0) == 0;
        y = self.conf_carte(c, y - 4.0, vec![Ligne::new("Afficher l'aperçu des messages personnalisés des demandes d'ami reçues", Ctl::Toggle(afficher), CA::Ecrire(PRIVACY_HIDE_NOTES, Value::Wrapper(afficher as u64)))]);

        y = self.conf_section(c, y, "Comptes que tu as bloqués ou ignorés");
        y = self.conf_carte(c, y, vec![
            Ligne::new("Comptes bloqués", Ctl::Chevron, CA::Ouvrir(ConfPage::Bloques)).icone("bloque").desc(&compte_n(nb_bloques)),
            Ligne::new("Comptes ignorés", Ctl::Chevron, CA::Ouvrir(ConfPage::Ignores)).icone("EyeSlashIcon").desc(&compte_n(nb_ignores)),
        ]);
        y = self.conf_pied(c, y - 14.0, "Tu as le contrôle. Pour comparer tes options pour réduire les interactions non désirées, ", "consulte notre guide des fonctionnalités", "");

        y
    }

    /// Captures : conf:donnees, conf:contenu, conf:mp (dialogue des serveurs existants).
    pub fn conf_test_step(&mut self, s: &str) -> bool {
        let Some(r) = s.strip_prefix("conf:") else { return false };
        match r {
            "donnees" => { self.ouvrir_parametres(false); self.conf_act(CA::Ouvrir(ConfPage::Donnees)); }
            "contenu" => { self.ouvrir_parametres(false); self.conf_act(CA::Ouvrir(ConfPage::Contenu)); }
            "mp" => { self.ouvrir_parametres(false); self.conf_act(CA::Ouvrir(ConfPage::Contenu)); self.conf_act(CA::DemanderServeurs(true, true)); }
            _ => return false,
        }
        self.settings_settle();
        true
    }

    fn page_sensible(&mut self, c: &Canvas, y: f32) -> f32 {
        let mut y = self.conf_pied(c, y - 14.0, "Choisis la façon dont tu veux voir le contenu média à base d'images détecté par les filtres de contenu sensible. ", "", "");
        // explicit_content_settings (text_and_images.29) : 1 afficher, 2 flouter, 3 bloquer ; 0 = défaut
        const GUILDS: &[u32] = &[6, 29, 1];
        const AMIS: &[u32] = &[6, 29, 2];
        const NON_AMIS: &[u32] = &[6, 29, 3];
        for (titre, path, defaut) in [("Dans les serveurs", GUILDS, 1u64), ("MP d'amis", AMIS, 1), ("MP de personnes qui ne sont pas amies", NON_AMIS, 3)] {
            let cur = match self.rv(path).unwrap_or(0) { 0 => defaut, v => v };
            y = self.conf_section(c, y, titre);
            y = self.conf_carte(c, y, vec![
                Ligne::new("Afficher", Ctl::Radio(cur == 1), CA::Ecrire(path, Value::Varint(1))),
                Ligne::new("Flouter", Ctl::Radio(cur == 2), CA::Ecrire(path, Value::Varint(2))),
                Ligne::new("Bloquer", Ctl::Radio(cur == 3), CA::Ecrire(path, Value::Varint(3))),
            ]);
        }
        // violence et automutilation : valeur par défaut (non définie) d'interprétation incertaine -> lecture seule
        y = self.conf_section(c, y, "Autres filtres");
        let etat = |v: Option<u64>| match v.unwrap_or(0) { 1 => "Afficher", 2 => "Flouter", 3 => "Bloquer", _ => "Par défaut" };
        let (g, s) = (etat(self.rv(&[6, 32, 1])), etat(self.rv(&[6, 35, 1])));
        self.conf_carte(c, y, vec![
            Ligne::new("Contenu violent", Ctl::Chevron, CA::Rien).bientot().desc(&format!("Serveurs : {g}")),
            Ligne::new("Contenu lié à l'automutilation", Ctl::Chevron, CA::Rien).bientot().desc(&format!("Serveurs : {s}")),
            Ligne::new("Filtres de mots-clés", Ctl::Chevron, CA::Rien).bientot(),
        ])
    }

    /// Relations bloquées (type 2) ou ignorées (`user_ignored`), moins celles déjà retirées.
    fn comptes(&self, bloques: bool) -> Vec<Relationship> {
        self.store.relationships.iter()
            .filter(|r| !self.conf.retires.contains(&r.id) && if bloques { r.kind == 2 } else { r.user_ignored })
            .cloned().collect()
    }

    fn page_comptes(&mut self, c: &Canvas, y: f32, bloques: bool) -> f32 {
        let w = self.w;
        let liste = self.comptes(bloques);
        if liste.is_empty() {
            let p = text::simple(&self.text, if bloques { "Aucun compte bloqué" } else { "Aucun compte ignoré" }, self.st(16.0, 400, "text-muted"), w - 32.0, None, TextAlign::Center);
            p.paint(c, Point::new(16.0, y + 24.0));
            return y + 80.0;
        }
        let rh = 64.0;
        let top = y;
        ui::rrect(c, Rect::from_xywh(16.0, top, w - 32.0, rh * liste.len() as f32), 12.0, self.surface_parametres(true));
        let bouton = if bloques { "Débloquer" } else { "Ne plus ignorer" };
        let bst = Style::new(14.0, 600, self.theme.c("control-secondary-text-default"));
        let bw = ui::measure(&self.text, bouton, bst).0.ceil() + 28.0;
        for (i, rel) in liste.iter().enumerate() {
            let ry = top + rh * i as f32;
            if i > 0 { ui::fill(c, Rect::from_xywh(72.0, ry, w - 16.0 - 72.0, 0.65), self.theme.c("background-mod-normal")); }
            self.avatar(c, &rel.user, 28.0, ry + 12.0, 40.0, false);
            let nom = rel.user.global_name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| rel.user.username.clone());
            let max = w - 80.0 - bw - 36.0;
            ui::label_vc(c, &self.text, &nom, 80.0, ry + 8.0, 24.0, self.st(15.5, 500, "text-strong"), max);
            ui::label_vc(c, &self.text, &rel.user.username, 80.0, ry + 32.0, 22.0, self.st(13.0, 400, "text-muted"), max);
            let b = Rect::from_xywh(w - 28.0 - bw, ry + 16.0, bw, 32.0);
            ui::rrect(c, b, 16.0, self.theme.c("control-secondary-background-default"));
            ui::label_centered(c, &self.text, bouton, b, bst, Some(1));
            let a = if bloques { CA::Debloquer(rel.id) } else { CA::NePlusIgnorer(rel.id) };
            self.hits.push((b, Action::Settings(SA::Conf(a))));
        }
        top + rh * liste.len() as f32 + 24.0
    }

    /// Boîte de dialogue (message « Bientôt » ou erreur d'écriture).
    pub(super) fn draw_conf_dialogue(&mut self, c: &Canvas) {
        let Some((titre, msg)) = self.conf.dialogue.clone() else { return };
        let (w, h) = (self.w, self.h);
        self.hits.clear();
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb(140, 0, 0, 0));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Settings(SA::Conf(CA::FermerDialogue))));
        let cw = (w - 32.0).min(400.0);
        let pm = text::simple(&self.text, &msg, self.st(16.0, 400, "text-default").lh(20.0), cw - 48.0, None, TextAlign::Center);
        let boutons = self.conf.boutons.clone();
        let nb = boutons.len().max(1) as f32;
        let ch = 24.0 + 28.0 + 12.0 + pm.height() + 24.0 + nb * 44.0 + (nb - 1.0) * 10.0 + 20.0;
        let r = Rect::from_xywh((w - cw) / 2.0, (h - ch) / 2.0, cw, ch);
        ui::rrect(c, r, 20.0, self.theme.c("background-surface-higher"));
        self.hits.push((r, Action::Settings(SA::Conf(CA::Rien))));
        ui::label_centered(c, &self.text, &titre, Rect::from_xywh(r.left + 16.0, r.top + 24.0, cw - 32.0, 28.0), self.st(19.0, 700, "text-strong"), Some(1));
        pm.paint(c, Point::new(r.left + 24.0, r.top + 64.0));
        let mut by = r.bottom - 20.0 - nb * 44.0 - (nb - 1.0) * 10.0;
        if boutons.is_empty() {
            let b = Rect::from_xywh(r.left + 20.0, by, cw - 40.0, 44.0);
            ui::rrect(c, b, 22.0, self.theme.c("control-secondary-background-default"));
            ui::label_centered(c, &self.text, "OK", b, Style::new(16.0, 600, self.theme.c("control-secondary-text-default")), Some(1));
            self.hits.push((b, Action::Settings(SA::Conf(CA::FermerDialogue))));
        }
        for (i, (lib, _, critique)) in boutons.iter().enumerate() {
            let b = Rect::from_xywh(r.left + 20.0, by, cw - 40.0, 44.0);
            let (fond, txt) = if *critique { (self.theme.c("control-critical-primary-background-default"), self.theme.c("control-critical-primary-text-default")) } else if i == 0 { (self.theme.c("background-brand"), Color::WHITE) } else { (self.theme.c("control-secondary-background-default"), self.theme.c("control-secondary-text-default")) };
            ui::rrect(c, b, 22.0, fond);
            ui::label_centered(c, &self.text, lib, b, Style::new(16.0, 600, txt), Some(1));
            self.hits.push((b, Action::Settings(SA::Conf(CA::Choix(i)))));
            by += 54.0;
        }
    }
}

fn compte_n(n: usize) -> String { match n { 0 => "Aucun compte".into(), 1 => "1 compte".into(), n => format!("{n} comptes") } }
