//! Accueil, connexion et inscription.
//! - Accueil (maquette Ignis) : halo et braises, flamme dans une tuile, accroche, atouts, instance visée et langue
//!   en haut, « Créer un compte » (dégradé) et « Se connecter » en bas.
//! - Connexion : instance, identifiant, mot de passe (œil), MFA ; bouton dégradé.
//! - Inscription : 4 étapes (instance et e-mail facultatif, nom d'affichage, nom d'utilisateur + mot de passe,
//!   date de naissance, vérifiée localement et jamais envoyée), puis `POST /auth/register` sur l'instance choisie.
//!   Les refus du serveur (inscriptions fermées, nom pris, e-mail déjà utilisé…) ramènent à l'étape concernée.
use super::*;
use skia_safe::Paint;

const MARGE: f32 = 16.0;
const CH_H: f32 = 52.0;
const RAYON: f32 = 15.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AA {
    /// Accueil → première étape d'inscription.
    Inscrire,
    Suivant,
    Retour,
    /// Champ actif de l'étape (index).
    Champ(u8),
    /// Fonction pas encore disponible : message « Bientôt ».
    Bientot,
    Oeil,
}

#[derive(Default)]
pub struct Accueil {
    /// Étape d'inscription : 0 instance et e-mail, 1 nom d'affichage, 2 identifiants, 3 date de naissance.
    pub etape: u8,
    pub mail: String,
    pub nom: String,
    pub pseudo: String,
    pub mdp: String,
    pub jour: String,
    pub mois: String,
    pub annee: String,
    pub champ: u8,
    /// Mot de passe visible (œil), connexion et inscription.
    pub oeil: bool,
    /// `POST /auth/register` envoyé, réponse attendue.
    pub envoi: bool,
    /// Dernier refus de l'inscription, affiché au-dessus du bouton.
    pub erreur: Option<String>,
}

/// Nom d'utilisateur accepté par l'instance (mis en minuscules) : 2 à 32 caractères parmi a-z, 0-9, `_` et `.`, sans `..`.
pub(crate) fn pseudo_valide(v: &str) -> bool {
    let v = v.trim().to_lowercase();
    (2..=32).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'.') && !v.contains("..")
}

/// Mot de passe accepté par l'instance : au moins 8 caractères.
pub(crate) const MDP_MIN: usize = 8;

/// Étape et champ où ramener l'utilisateur pour une erreur portant sur `champ`.
pub(crate) fn etape_du_champ(champ: &str) -> Option<(u8, u8)> {
    match champ { "email" => Some((0, 1)), "global_name" => Some((1, 0)), "username" => Some((2, 0)), "password" => Some((2, 1)), _ => None }
}

/// Contact valide : numéro d'au moins 6 chiffres, ou e-mail avec « @ » et un point après.
pub(crate) fn contact_valide(tel: bool, v: &str) -> bool {
    let v = v.trim();
    if tel { v.chars().filter(|c| c.is_ascii_digit()).count() >= 6 && v.chars().all(|c| c.is_ascii_digit() || " .-()".contains(c)) }
    else { match v.split_once('@') { Some((a, b)) => !a.is_empty() && b.contains('.') && !b.starts_with('.') && !b.ends_with('.'), None => false } }
}

/// Date de naissance plausible (jour/mois/année saisis), âge minimal de 13 ans par rapport à `annee_courante`.
pub(crate) fn date_valide(j: &str, m: &str, a: &str, annee_courante: i32) -> bool {
    let (Ok(j), Ok(m), Ok(a)) = (j.parse::<u32>(), m.parse::<u32>(), a.parse::<i32>()) else { return false };
    if !(1..=12).contains(&m) || a < 1900 || a > annee_courante - 13 { return false; }
    let bissextile = (a % 4 == 0 && a % 100 != 0) || a % 400 == 0;
    let max = match m { 2 => if bissextile { 29 } else { 28 }, 4 | 6 | 9 | 11 => 30, _ => 31 };
    (1..=max).contains(&j)
}

impl Accueil {
    /// Champ texte actif (l'instance, champ 0 de l'étape 0, appartient à l'appli : voir `App::acc_texte_mut`).
    fn texte_mut(&mut self) -> Option<&mut String> {
        Some(match (self.etape, self.champ) {
            (0, 0) => return None,
            (0, _) => &mut self.mail,
            (1, _) => &mut self.nom,
            (2, 0) => &mut self.pseudo,
            (2, _) => &mut self.mdp,
            (3, 0) => &mut self.jour,
            (3, 1) => &mut self.mois,
            (3, _) => &mut self.annee,
            _ => return None,
        })
    }
    fn peut_continuer(&self, instance: &str, annee: i32) -> bool {
        match self.etape {
            0 => !instance.trim().is_empty() && (self.mail.trim().is_empty() || contact_valide(false, &self.mail)),
            1 => !self.nom.trim().is_empty(),
            2 => pseudo_valide(&self.pseudo) && self.mdp.chars().count() >= MDP_MIN,
            _ => date_valide(&self.jour, &self.mois, &self.annee, annee),
        }
    }
}

impl App {
    pub(crate) fn acc_texte_mut(&mut self) -> Option<&mut String> {
        if (self.acc.etape, self.acc.champ) == (0, 0) { return Some(&mut self.instance); }
        self.acc.texte_mut()
    }
    pub(crate) fn acc_ime(&self) -> Option<(i32, String)> {
        let (t, ty) = match (self.acc.etape, self.acc.champ) {
            (0, 0) => (self.instance.clone(), 1),
            (0, _) => (self.acc.mail.clone(), 1),
            (1, _) => (self.acc.nom.clone(), 0),
            (2, 0) => (self.acc.pseudo.clone(), 0),
            (2, _) => (self.acc.mdp.clone(), 2),
            (3, 0) => (self.acc.jour.clone(), 3),
            (3, 1) => (self.acc.mois.clone(), 3),
            _ => (self.acc.annee.clone(), 3),
        };
        Some((ty, t))
    }

    fn annee_courante(&self) -> i32 {
        let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        1970 + (s / 31_556_952) as i32
    }

    /// Retour système / flèche de l'inscription : étape précédente, puis accueil.
    pub(crate) fn insc_retour(&mut self) {
        self.acc.erreur = None;
        if self.acc.etape > 0 { self.acc.etape -= 1; self.acc.champ = 0; self.focus = Focus::Insc; }
        else { self.screen = Screen::Landing; self.focus = Focus::None; }
    }

    pub(crate) fn acc_act(&mut self, a: AA) {
        match a {
            AA::Inscrire => {
                self.acc = Accueil::default();
                if self.instance.is_empty() { self.instance = self.instance_courante(); }
                self.screen = Screen::Inscription; self.focus = Focus::Insc;
            }
            AA::Retour => self.insc_retour(),
            AA::Champ(i) => { self.acc.champ = i; self.focus = Focus::Insc; }
            AA::Oeil => self.acc.oeil = !self.acc.oeil,
            AA::Bientot => self.friends.toast = 2.0,
            AA::Suivant => {
                let an = self.annee_courante();
                if self.acc.envoi || !self.acc.peut_continuer(&self.instance, an) { return; }
                self.acc.erreur = None;
                if self.acc.etape < 3 { self.acc.etape += 1; self.acc.champ = 0; self.focus = Focus::Insc; }
                else {
                    // compte créé sur l'instance saisie (même bascule qu'à la connexion) ; la date de naissance reste locale
                    self.appliquer_instance();
                    self.acc.envoi = true;
                    let mail = self.acc.mail.trim().to_lowercase();
                    let nom = self.acc.nom.trim().to_string();
                    self.cmd(Command::Register { username: self.acc.pseudo.trim().to_lowercase(), password: self.acc.mdp.clone(),
                        email: (!mail.is_empty()).then_some(mail), global_name: (!nom.is_empty()).then_some(nom) });
                }
            }
        }
    }

    /// Inscription refusée : message affiché, retour à l'étape du champ en cause.
    pub(crate) fn inscription_refusee(&mut self, champ: Option<String>, message: String) {
        self.acc.envoi = false;
        self.acc.erreur = Some(message);
        if let Some((e, c)) = champ.as_deref().and_then(etape_du_champ) { self.acc.etape = e; self.acc.champ = c; }
        if self.screen == Screen::Inscription { self.focus = Focus::Insc; }
    }

    /// Champ de saisie Ignis : libellé au-dessus, cadre arrondi (surface, trait fin ; accent et halo quand il est actif),
    /// icône à gauche, préfixe grisé, œil optionnel, texte indicatif. Renvoie le bas.
    #[allow(clippy::too_many_arguments)]
    fn champ_off(&mut self, c: &Canvas, y: f32, label: &str, icone: Option<&str>, valeur: &str, indice: &str, secret: bool, oeil: bool, actif: bool, a: Action) -> f32 {
        let w = self.w;
        ui::label(c, &self.text, label, MARGE, y, self.st(12.0, 700, "ig-soft"), w - 2.0 * MARGE);
        let r = Rect::from_xywh(MARGE, y + 22.0, w - 2.0 * MARGE, CH_H);
        if actif { ui::rrect(c, r.with_outset((4.0, 4.0)), RAYON + 4.0, self.theme.c("ig-mention")); }
        ui::rrect(c, r, RAYON, self.theme.c("ig-surface"));
        ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), RAYON, 1.0, self.theme.c(if actif { "ig-accent" } else { "ig-line" }));
        let mut x = r.left + 14.0;
        if let Some(ic) = icone {
            self.icons.draw(c, ic, x, r.center_y() - 9.0, 18.0, self.theme.c("ig-muted"));
            x += 28.0;
        }
        let droite = r.right - 14.0 - if oeil { 30.0 } else { 0.0 };
        let st = self.st(15.0, 400, "ig-text");
        // adresse d'instance : « https:// » grisé devant l'hôte
        let (pre, corps) = match valeur.strip_prefix("https://").or_else(|| valeur.strip_prefix("http://")) {
            Some(rest) if !secret => (&valeur[..valeur.len() - rest.len()], rest),
            _ => ("", valeur),
        };
        if !pre.is_empty() { x += ui::label_vc(c, &self.text, pre, x, r.top, CH_H, self.st(15.0, 400, "ig-muted"), droite - x); }
        let masque = secret && !self.acc.oeil;
        let shown: String = if masque { "•".repeat(corps.chars().count()) } else { corps.to_string() };
        if valeur.is_empty() && !indice.is_empty() { ui::label_vc(c, &self.text, indice, x, r.top, CH_H, self.st(15.0, 400, "ig-muted"), droite - x); }
        let tw = if shown.is_empty() { 0.0 } else { ui::label_vc(c, &self.text, &shown, x, r.top, CH_H, st, droite - x) };
        if actif && self.blink_on() { ui::fill(c, Rect::from_xywh(x + tw + 1.0, r.top + 15.0, 2.0, CH_H - 30.0), self.theme.c("ig-accent")); }
        if oeil {
            let ic = if self.acc.oeil { "EyeSlashIcon" } else { "EyeIcon" };
            self.icons.draw(c, ic, r.right - 36.0, r.top + (CH_H - 20.0) / 2.0, 20.0, self.theme.c("ig-soft"));
        }
        self.hits.push((r, a));
        // After the field: hit zones are searched last-pushed first, so the eye wins over the field.
        if oeil { self.hits.push((Rect::from_xywh(r.right - 48.0, r.top, 48.0, CH_H), Action::Accueil(AA::Oeil))); }
        r.bottom
    }

    /// Texte d'aide sous un champ (gris, plusieurs lignes). Renvoie le bas.
    fn aide(&self, c: &Canvas, y: f32, texte: &str, token: &str) -> f32 {
        let p = text::simple(&self.text, texte, self.st(12.0, 500, token).lh(16.0), self.w - 2.0 * MARGE, Some(3), TextAlign::Left);
        p.paint(c, (MARGE, y + 7.0));
        y + 7.0 + p.height()
    }

    /// Barre du haut des écrans de connexion : retour dans une case, flamme à droite.
    fn nav_connexion(&mut self, c: &Canvas, a: Action) -> f32 {
        let top = self.inset_top + 6.0;
        let b = Rect::from_xywh(MARGE, top, 38.0, 38.0);
        self.boite_icone(c, b, "ArrowLeftIcon", a);
        self.icone_flamme(c, "FireIcon", self.w - MARGE - 30.0, top + 4.0, 30.0);
        b.bottom
    }

    /// Titre et chapeau des écrans de connexion (alignés à gauche). Renvoie le bas.
    fn titre_off(&mut self, c: &Canvas, y: f32, titre: &str, chapeau: &str) -> f32 {
        let st = self.st(28.0, 800, "ig-text").lh(32.0);
        let p = text::simple(&self.text, titre, st, self.w - 2.0 * MARGE, Some(3), TextAlign::Left);
        p.paint(c, (MARGE, y));
        let mut y = y + p.height();
        if !chapeau.is_empty() {
            let p = text::simple(&self.text, chapeau, self.st(14.0, 400, "ig-muted").lh(19.0), self.w - 2.0 * MARGE, Some(3), TextAlign::Left);
            p.paint(c, (MARGE, y + 6.0));
            y += 6.0 + p.height();
        }
        y
    }

    /// Icône peinte du dégradé flamme.
    pub(crate) fn icone_flamme(&self, c: &Canvas, nom: &str, x: f32, y: f32, taille: f32) {
        let r = Rect::from_xywh(x, y, taille, taille);
        c.save_layer(&skia_safe::canvas::SaveLayerRec::default().bounds(&r));
        self.icons.draw(c, nom, x, y, taille, Color::WHITE);
        let (cols, pos) = self.theme.flamme();
        // du bas (rouge rosé) vers le haut (or), comme une flamme
        let mut p = Paint::default();
        p.set_anti_alias(true);
        #[allow(deprecated)]
        if let Some(sh) = skia_safe::Shader::linear_gradient(((x, y + taille), (x + taille * 0.3, y)), skia_safe::gradient_shader::GradientShaderColors::Colors(&cols), Some(&pos[..]), skia_safe::TileMode::Clamp, None, None) { p.set_shader(sh); }
        p.set_blend_mode(skia_safe::BlendMode::SrcIn);
        c.draw_rect(r, &p);
        c.restore();
    }

    /// Pastille (`.inst`, `.feat`) : icône, texte ; renvoie la largeur.
    fn pastille_off(&mut self, c: &Canvas, x: f32, y: f32, icone: &str, couleur: &str, texte: &str, a: Option<Action>) -> f32 {
        let st = self.st(12.0, 600, "ig-soft");
        let tw = ui::measure(&self.text, texte, st).0.min(self.w * 0.55);
        let r = Rect::from_xywh(x, y, 11.0 + 14.0 + 6.0 + tw + 11.0, 28.0);
        ui::rrect(c, r, 14.0, self.theme.c("ig-surface"));
        ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), 14.0, 1.0, self.theme.c("ig-line"));
        self.icons.draw(c, icone, r.left + 11.0, r.top + 7.0, 14.0, self.theme.c(couleur));
        ui::label_vc(c, &self.text, texte, r.left + 31.0, r.top, r.height(), st, tw + 1.0);
        if let Some(a) = a { self.hits.push((r, a)); }
        r.width()
    }

    /// Bouton primaire désactivé (dégradé estompé, sans action).
    fn bouton_off(&mut self, c: &Canvas, r: Rect, label: &str, icone: Option<&str>, a: Option<Action>) {
        match a {
            Some(a) => self.bouton_primaire(c, r, label, icone, a),
            None => {
                c.save_layer_alpha(None, 110);
                let (cols, pos) = self.theme.flamme();
                ui::grad_rrect(c, r, 16.0, &cols, &pos);
                let st = Style::new(15.0, 700, self.theme.c("ig-on-accent"));
                ui::label_centered(c, &self.text, label, r, st, Some(1));
                c.restore();
            }
        }
    }

    /// Fond des écrans d'accueil : halo chaud et braises.
    #[allow(deprecated)] // ancienne API de dégradés de skia-safe, à migrer avec sa prochaine montée de version
    fn fond_braises(&self, c: &Canvas, cy: f32, rayon: f32) {
        let w = self.w;
        c.clear(self.theme.c("ig-bg"));
        let a = self.theme.c("ig-accent");
        let (fort, doux) = if self.theme.clair() { (0.18, 0.08) } else { (0.30, 0.10) };
        let cols = [ui::alpha(a, fort), ui::alpha(self.theme.c("ig-accent2"), doux), ui::alpha(a, 0.0)];
        let mut p = Paint::default();
        p.set_anti_alias(true);
        if let Some(sh) = skia_safe::Shader::radial_gradient((w / 2.0, cy), rayon, skia_safe::gradient_shader::GradientShaderColors::Colors(&cols), Some(&[0.0f32, 0.4, 0.68][..]), skia_safe::TileMode::Clamp, None, None) { p.set_shader(sh); }
        c.draw_circle((w / 2.0, cy), rayon, &p);
        let braise = self.theme.c("ig-accent2");
        for (fx, dy, d, op) in [(0.16f32, -100.0f32, 5.0f32, 0.7f32), (0.77, -150.0, 4.0, 0.5), (0.82, -20.0, 6.0, 0.4), (0.23, -200.0, 3.0, 0.6), (0.66, 120.0, 3.0, 0.35)] {
            ui::circle(c, w * fx, cy + dy, d / 2.0, ui::alpha(braise, op));
        }
    }

    pub(crate) fn draw_landing(&mut self, c: &Canvas) {
        let (w, h) = (self.w, self.h);
        let top = self.inset_top;
        let hero = top + (h - top - self.inset_bottom) * 0.20;
        self.fond_braises(c, hero + 56.0, 210.0);
        // en haut : instance visée (modifiable à la connexion) et langue
        let inst = self.instance_courante();
        let hote = inst.trim_start_matches("https://").trim_start_matches("http://").to_string();
        self.pastille_off(c, MARGE + 10.0, top + 6.0, "ServerIcon", "ig-ok", &hote, Some(Action::GotoLogin));
        let cur = crate::i18n::courante();
        let suivante = crate::i18n::LANGUES.iter().map(|l| l.0).find(|code| *code != cur).unwrap_or("fr");
        let lg = cur.to_uppercase();
        let lw = 11.0 + 14.0 + 6.0 + ui::measure(&self.text, &lg, self.st(12.0, 600, "ig-soft")).0 + 11.0;
        self.pastille_off(c, w - MARGE - 10.0 - lw, top + 6.0, "LanguageIcon", "ig-muted", &lg, Some(Action::Settings(settings::SA::Langue(suivante))));
        // logo : flamme dans une tuile lumineuse
        let m = Rect::from_xywh(w / 2.0 - 56.0, hero, 112.0, 112.0);
        ui::shadow(c, m, 36.0, self.theme.c("ig-glow"), 30.0, 8.0);
        ui::rrect(c, m, 36.0, self.theme.c("ig-surface"));
        ui::stroke_rrect(c, m.with_inset((0.5, 0.5)), 36.0, 1.0, self.theme.c("ig-line"));
        self.icone_flamme(c, "FireIcon", m.left + 21.0, m.top + 21.0, 70.0);
        let st = self.st(40.0, 800, "ig-text");
        ui::label_centered(c, &self.text, "Fenix", Rect::from_xywh(0.0, m.bottom + 18.0, w, 50.0), st, Some(1));
        let p = text::simple(&self.text, "Tes conversations, chez toi. Des serveurs entre amis, sur une instance que tu choisis.",
            self.st(16.0, 400, "ig-soft").lh(24.0), (w - 52.0).min(300.0), Some(4), TextAlign::Center);
        let py = m.bottom + 76.0;
        p.paint(c, ((w - (w - 52.0).min(300.0)) / 2.0, py));
        // atouts
        let feats = [("HomeIcon", "Auto-hébergé"), ("ServerIcon", "Multi-instances"), ("ShieldIcon", "Libre")];
        let st = self.st(12.0, 600, "ig-soft");
        let total: f32 = feats.iter().map(|(_, t)| 42.0 + ui::measure(&self.text, t, st).0).sum::<f32>() + 16.0;
        let mut x = (w - total) / 2.0;
        let fy = py + p.height() + 22.0;
        for (ic, t) in feats { x += self.pastille_off(c, x, fy, ic, "ig-accent", t, None) + 8.0; }
        // actions pleine largeur en bas
        let b2 = Rect::from_xywh(26.0, h - self.inset_bottom - 22.0 - 52.0, w - 52.0, 52.0);
        let b1 = Rect::from_xywh(26.0, b2.top - 10.0 - 52.0, w - 52.0, 52.0);
        self.bouton_primaire(c, b1, "Créer un compte", None, Action::Accueil(AA::Inscrire));
        self.bouton_secondaire(c, b2, "Se connecter", None, Action::GotoLogin);
    }

    pub(crate) fn draw_login(&mut self, c: &Canvas) {
        let w = self.w;
        let haut = self.nav_connexion(c, Action::BackFromLogin);
        let mut y = self.titre_off(c, haut + 22.0, "Rallumons la flamme", "Connecte-toi à ton instance Fenix.") + 4.0;
        let (id, pw) = (self.login_id.clone(), self.login_pw.clone());
        if self.mfa_ticket.is_some() {
            let code = self.mfa_code.clone();
            y = self.aide(c, y + 6.0, "Double authentification : entre le code de ton appli d'authentification.", "ig-soft") + 10.0;
            y = self.champ_off(c, y, "Code à 6 chiffres", Some("ShieldIcon"), &code, "123456", false, false, self.focus == Focus::Mfa, Action::Focus(Focus::Mfa)) + 14.0;
        } else {
            if self.instance.is_empty() { self.instance = self.instance_courante(); }
            let inst = self.instance.clone();
            y = self.champ_off(c, y + 16.0, "Instance", Some("GlobeEarthIcon"), &inst, "fenix.aragonite.fr", false, false, self.focus == Focus::LoginInstance, Action::Focus(Focus::LoginInstance));
            y = self.aide(c, y, "Adresse de ton instance Fenix, par ex. fenix.aragonite.fr", "ig-muted") + 16.0;
            y = self.champ_off(c, y, "Identifiant ou e-mail", Some("AtIcon"), &id, "", false, false, self.focus == Focus::LoginId, Action::Focus(Focus::LoginId)) + 16.0;
            y = self.champ_off(c, y, "Mot de passe", Some("KeyIcon"), &pw, "", true, true, self.focus == Focus::LoginPassword, Action::Focus(Focus::LoginPassword)) + 10.0;
        }
        if self.instructions_envoyees {
            let p = text::simple(&self.text, "Nous t’avons envoyé des instructions pour réinitialiser ton mot de passe.", self.st(14.0, 500, "ig-soft"), w - 32.0, None, TextAlign::Left);
            p.paint(c, (MARGE, y)); y += p.height() + 10.0;
        }
        if let Some(e) = self.store.login_error.clone() {
            let p = text::simple(&self.text, &e, self.st(14.0, 500, "text-feedback-critical"), w - 32.0, None, TextAlign::Left);
            p.paint(c, (MARGE, y)); y += p.height() + 10.0;
        }
        y += 12.0;
        let label = if self.login_busy { "Connexion…" } else { "Se connecter" };
        self.bouton_off(c, Rect::from_xywh(MARGE, y, w - 2.0 * MARGE, 52.0), label, (!self.login_busy).then_some("ArrowRightIcon"), Some(Action::Login));
        if !self.ajout_compte && self.mfa_ticket.is_none() { self.lien_bas(c, "Pas encore de compte ?", "Créer un compte", Action::Accueil(AA::Inscrire)); }
        self.dessiner_bientot(c);
    }

    /// Ligne du bas des écrans de connexion : question grise et lien en accent.
    fn lien_bas(&mut self, c: &Canvas, question: &str, lien: &str, a: Action) {
        let w = self.w;
        let y = self.h - self.inset_bottom - 22.0 - 24.0;
        let (sq, sl) = (self.st(13.0, 400, "ig-muted"), self.st(13.0, 700, "ig-accent"));
        let (qw, lw) = (ui::measure(&self.text, question, sq).0, ui::measure(&self.text, lien, sl).0);
        let x = (w - qw - 5.0 - lw) / 2.0;
        ui::label_vc(c, &self.text, question, x, y, 24.0, sq, qw + 1.0);
        ui::label_vc(c, &self.text, lien, x + qw + 5.0, y, 24.0, sl, lw + 1.0);
        self.hits.push((Rect::from_xywh(x - 8.0, y - 10.0, qw + lw + 21.0, 44.0), a));
    }

    pub(crate) fn draw_inscription(&mut self, c: &Canvas) {
        let w = self.w;
        let haut = self.nav_connexion(c, Action::Accueil(AA::Retour));
        // longueurs des champs numériques
        self.acc.jour.retain(|c| c.is_ascii_digit()); self.acc.jour.truncate(2);
        self.acc.mois.retain(|c| c.is_ascii_digit()); self.acc.mois.truncate(2);
        self.acc.annee.retain(|c| c.is_ascii_digit()); self.acc.annee.truncate(4);
        let etape = self.acc.etape;
        // progression : quatre segments, ceux déjà franchis en dégradé
        let (cols, pos) = self.theme.flamme();
        let sw = (w - 2.0 * MARGE - 3.0 * 6.0) / 4.0;
        for i in 0..4u8 {
            let r = Rect::from_xywh(MARGE + i as f32 * (sw + 6.0), haut + 18.0, sw, 4.0);
            if i <= etape { ui::grad_rrect(c, r, 2.0, &cols, &pos); } else { ui::rrect(c, r, 2.0, self.theme.c("ig-surface2")); }
        }
        let y0 = haut + 40.0;
        ui::label(c, &self.text, &format!("Étape {} sur 4", etape + 1), MARGE, y0, self.st(12.0, 700, "ig-accent"), w - 2.0 * MARGE);
        let y0 = y0 + 22.0;
        let mut y;
        match etape {
            0 => {
                y = self.titre_off(c, y0, "Où veux-tu créer ton compte ?", "Choisis l'instance qui hébergera ton compte.") + 4.0;
                let (inst, mail) = (self.instance.clone(), self.acc.mail.clone());
                y = self.champ_off(c, y + 16.0, "Instance", Some("GlobeEarthIcon"), &inst, "fenix.aragonite.fr", false, false, self.acc.champ == 0, Action::Accueil(AA::Champ(0)));
                y = self.aide(c, y, "Adresse de ton instance Fenix, par ex. fenix.aragonite.fr", "ig-muted") + 16.0;
                y = self.champ_off(c, y, "E-mail (facultatif)", Some("EnvelopeIcon"), &mail, "toi@exemple.fr", false, false, self.acc.champ == 1, Action::Accueil(AA::Champ(1)));
                y = self.aide(c, y, "Il permet de retrouver ton compte si tu oublies ton mot de passe.", "ig-muted");
            }
            1 => {
                y = self.titre_off(c, y0, "Comment doit-on t'appeler ?", "C'est le nom que les autres verront. Tu pourras le changer quand tu veux.") + 4.0;
                let v = self.acc.nom.clone();
                y = self.champ_off(c, y + 16.0, "Nom d'affichage", Some("UserIcon"), &v, "", false, false, true, Action::Accueil(AA::Champ(0)));
            }
            2 => {
                y = self.titre_off(c, y0, "Crée ton compte", "Ton identifiant et ton mot de passe pour te connecter.") + 4.0;
                let (p, m) = (self.acc.pseudo.clone(), self.acc.mdp.clone());
                y = self.champ_off(c, y + 16.0, "Nom d'utilisateur", Some("AtIcon"), &p, "", false, false, self.acc.champ == 0, Action::Accueil(AA::Champ(0))) + 16.0;
                y = self.champ_off(c, y, "Mot de passe", Some("KeyIcon"), &m, "", true, true, self.acc.champ == 1, Action::Accueil(AA::Champ(1)));
                y = self.aide(c, y, "Nom : 2 à 32 caractères (lettres minuscules, chiffres, _ ou .). Mot de passe : 8 caractères au moins.", "ig-muted");
            }
            _ => {
                y = self.titre_off(c, y0, "Quelle est ta date de naissance ?", "Ton âge sert à adapter l'expérience. Il ne sera pas affiché.") + 4.0;
                y += 16.0;
                ui::label(c, &self.text, "Date de naissance", MARGE, y, self.st(12.0, 700, "ig-soft"), w - 32.0);
                let (jour, mois, an) = (self.acc.jour.clone(), self.acc.mois.clone(), self.acc.annee.clone());
                let largeurs = [(w - 2.0 * MARGE - 16.0) * 0.27, (w - 2.0 * MARGE - 16.0) * 0.27, (w - 2.0 * MARGE - 16.0) * 0.46];
                let mut x = MARGE;
                for (i, (v, ph)) in [(jour, "JJ"), (mois, "MM"), (an, "AAAA")].into_iter().enumerate() {
                    let r = Rect::from_xywh(x, y + 22.0, largeurs[i], CH_H);
                    let actif = self.acc.champ as usize == i;
                    if actif { ui::rrect(c, r.with_outset((4.0, 4.0)), RAYON + 4.0, self.theme.c("ig-mention")); }
                    ui::rrect(c, r, RAYON, self.theme.c("ig-surface"));
                    ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), RAYON, 1.0, self.theme.c(if actif { "ig-accent" } else { "ig-line" }));
                    let (txt, st) = if v.is_empty() { (ph.to_string(), self.st(15.0, 400, "ig-muted")) } else { (v.clone(), self.st(15.0, 400, "ig-text")) };
                    let tw = ui::label_vc(c, &self.text, &txt, r.left + 14.0, r.top, CH_H, st, r.width() - 28.0);
                    if actif && self.blink_on() && !v.is_empty() { ui::fill(c, Rect::from_xywh(r.left + 15.0 + tw, r.top + 15.0, 2.0, CH_H - 30.0), self.theme.c("ig-accent")); }
                    self.hits.push((r, Action::Accueil(AA::Champ(i as u8))));
                    x += largeurs[i] + 8.0;
                }
                y += 22.0 + CH_H;
            }
        }
        y += 22.0;
        if let Some(e) = self.acc.erreur.clone() {
            let p = text::simple(&self.text, &e, self.st(14.0, 500, "text-feedback-critical"), w - 32.0, None, TextAlign::Left);
            p.paint(c, (MARGE, y)); y += p.height() + 12.0;
        }
        let ok = !self.acc.envoi && self.acc.peut_continuer(&self.instance, self.annee_courante());
        let label = match (etape, self.acc.envoi) { (3, true) => "Création du compte…", (3, false) => "Créer un compte", _ => "Suivant" };
        let icone = (etape < 3).then_some("ArrowRightIcon");
        self.bouton_off(c, Rect::from_xywh(MARGE, y, w - 2.0 * MARGE, 52.0), label, icone, ok.then_some(Action::Accueil(AA::Suivant)));
        if etape == 0 { self.lien_bas(c, "Déjà un compte ?", "Se connecter", Action::GotoLogin); }
        self.dessiner_bientot(c);
    }

    /// Message éphémère « Bientôt » (partagé avec le toast de l'écran Amis).
    fn dessiner_bientot(&mut self, c: &Canvas) {
        if self.friends.toast > 0.0 {
            let r = Rect::from_xywh(self.w / 2.0 - 40.0, self.h - self.inset_bottom - 64.0, 80.0, 32.0);
            ui::rrect(c, r, 16.0, Color::from_argb(230, 30, 31, 34));
            ui::label_centered(c, &self.text, "Bientôt", r, Style::new(14.0, 600, Color::WHITE), Some(1));
        }
    }
}

impl App {
    /// Capture : ouvre l'inscription (0 : champ Instance actif, 1 : champ E-mail actif).
    pub fn acc_demo(&mut self, mode: u8) { self.acc_act(AA::Inscrire); self.acc_act(AA::Champ(mode.min(1))); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn contacts() {
        assert!(contact_valide(true, "06 12 34 56 78"));
        assert!(!contact_valide(true, "12"));
        assert!(!contact_valide(true, "abc123456"));
        assert!(contact_valide(false, "a@b.fr"));
        assert!(!contact_valide(false, "a@b"));
        assert!(!contact_valide(false, "@b.fr"));
        assert!(!contact_valide(false, ""));
    }
    #[test]
    fn dates() {
        assert!(date_valide("29", "2", "2000", 2026));
        assert!(!date_valide("29", "2", "2001", 2026));
        assert!(!date_valide("31", "4", "2000", 2026));
        assert!(!date_valide("1", "13", "2000", 2026));
        assert!(!date_valide("1", "1", "2020", 2026)); // moins de 13 ans
        assert!(!date_valide("", "1", "2000", 2026));
    }
    #[test]
    fn etapes() {
        let mut a = Accueil::default();
        // instance obligatoire, e-mail facultatif mais valide s'il est saisi
        assert!(!a.peut_continuer("", 2026));
        assert!(a.peut_continuer("fenix.example.org", 2026));
        a.mail = "lou@".into();
        assert!(!a.peut_continuer("fenix.example.org", 2026));
        a.mail = "lou@example.org".into();
        assert!(a.peut_continuer("fenix.example.org", 2026));
        // identifiants : règles de l'instance (minuscules ajoutées à l'envoi, 8 caractères de mot de passe)
        a.etape = 2; a.pseudo = "Lou".into(); a.mdp = "abcdefg".into();
        assert!(!a.peut_continuer("x", 2026));
        a.mdp = "abcdefgh".into();
        assert!(a.peut_continuer("x", 2026));
        a.pseudo = "lou dupont".into();
        assert!(!a.peut_continuer("x", 2026));
    }
    #[test]
    fn pseudos_et_champs_en_erreur() {
        assert!(pseudo_valide("lou.d_42"));
        assert!(pseudo_valide(" Lou "));
        assert!(!pseudo_valide("l"));
        assert!(!pseudo_valide("lou..d"));
        assert!(!pseudo_valide("loué"));
        assert!(!pseudo_valide(&"a".repeat(33)));
        assert_eq!(etape_du_champ("username"), Some((2, 0)));
        assert_eq!(etape_du_champ("password"), Some((2, 1)));
        assert_eq!(etape_du_champ("email"), Some((0, 1)));
        assert_eq!(etape_du_champ("autre"), None);
    }
}
