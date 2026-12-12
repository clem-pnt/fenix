//! Accueil, connexion et inscription.
//! - Accueil : fond dessiné (dégradé braise, halos, étincelles), flamme, « BIENVENUE SUR FENIX »,
//!   boutons « S'inscrire » / « Connexion ».
//! - Connexion : adresse de l'instance, mot de passe, MFA, mot de passe oublié.
//! - Inscription : 4 étapes (instance et e-mail facultatif, nom d'affichage, nom d'utilisateur + mot de passe,
//!   date de naissance, vérifiée localement et jamais envoyée), puis `POST /auth/register` sur l'instance choisie.
//!   Les refus du serveur (inscriptions fermées, nom pris, e-mail déjà utilisé…) ramènent à l'étape concernée.
use super::*;
use skia_safe::{BlurStyle, MaskFilter, Paint};

/// Police d'affichage des grands titres.
const AFFICHAGE: &str = crate::text::FAMILY;
const MARGE: f32 = 16.0;
const CH_H: f32 = 47.0;
const RAYON: f32 = 12.0;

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

fn rgb(r: u8, g: u8, b: u8) -> Color { Color::from_rgb(r, g, b) }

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

    fn bouton_off(&mut self, c: &Canvas, r: Rect, label: &str, bg: Color, fg: Color, a: Option<Action>) {
        ui::rrect(c, r, RAYON, bg);
        ui::label_centered(c, &self.text, label, r, Style::new(17.0, 600, fg), Some(1));
        if let Some(a) = a { self.hits.push((r, a)); }
    }

    /// Champ de saisie : libellé au-dessus, cadre arrondi, œil optionnel. Renvoie le bas.
    fn champ_off(&mut self, c: &Canvas, y: f32, label: &str, valeur: &str, secret: bool, oeil: bool, f: Focus, actif: bool, a: Action, indicatif: Option<&str>) -> f32 {
        let w = self.w;
        ui::label(c, &self.text, label, MARGE, y, self.st(15.0, 600, "text-subtle"), w - 2.0 * MARGE);
        let r = Rect::from_xywh(MARGE, y + 26.0, w - 2.0 * MARGE, CH_H);
        ui::rrect(c, r, RAYON, rgb(27, 26, 31));
        let contour = if actif { self.theme.c("text-link") } else { ui::alpha(self.theme.c("text-muted"), 0.35) };
        ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), RAYON, 1.0, contour);
        let mut x = r.left + 14.0;
        if let Some(ind) = indicatif {
            let iw = ui::label_vc(c, &self.text, ind, x, r.top, CH_H, self.st(17.0, 500, "text-default"), 90.0);
            x += iw + 14.0;
            ui::fill(c, Rect::from_xywh(x, r.top, 1.0, CH_H), ui::alpha(self.theme.c("text-muted"), 0.35));
            x += 14.0;
        }
        let droite = r.right - 14.0 - if oeil { 30.0 } else { 0.0 };
        let masque = secret && !self.acc.oeil;
        let shown: String = if masque { "•".repeat(valeur.chars().count()) } else { valeur.to_string() };
        if valeur.is_empty() && indicatif.is_some() { ui::label_vc(c, &self.text, "Numéro de téléphone", x, r.top, CH_H, self.st(17.0, 400, "text-muted"), droite - x); }
        let st = self.st(17.0, 400, "input-text-default");
        let tw = ui::label_vc(c, &self.text, &shown, x, r.top, CH_H, st, droite - x);
        if actif && self.blink_on() { ui::fill(c, Rect::from_xywh(x + tw + 1.0, r.top + 13.0, 1.5, 21.0), self.theme.c("text-default")); }
        if oeil {
            let ic = if self.acc.oeil { "EyeSlashIcon" } else { "EyeIcon" };
            self.icons.draw(c, ic, r.right - 38.0, r.top + (CH_H - 24.0) / 2.0, 24.0, self.theme.c("icon-default"));
        }
        let _ = f;
        self.hits.push((r, a));
        // After the field: hit zones are searched last-pushed first, so the eye wins over the field.
        if oeil { self.hits.push((Rect::from_xywh(r.right - 48.0, r.top, 48.0, CH_H), Action::Accueil(AA::Oeil))); }
        r.bottom
    }

    fn fleche_retour(&mut self, c: &Canvas, a: Action) {
        let top = self.inset_top;
        self.icons.draw(c, "ArrowLargeLeftIcon", 21.0, top + 20.0, 24.0, self.theme.c("icon-default"));
        self.hits.push((Rect::from_xywh(0.0, top, 64.0, 64.0), a));
    }

    fn titre_off(&mut self, c: &Canvas, y: f32, titre: &str) -> f32 {
        let st = self.st(24.0, 800, "text-strong").lh(29.0);
        let p = text::simple(&self.text, titre, st, self.w - 2.0 * MARGE - 16.0, Some(3), TextAlign::Center);
        p.paint(c, (MARGE + 8.0, y));
        y + p.height()
    }

    /// Formes décoratives discrètes du fond des écrans de connexion (losange, disque, rectangle).
    fn deco_fond(&self, c: &Canvas) {
        let (w, top) = (self.w, self.inset_top);
        let col = ui::alpha(self.theme.c("text-default"), 0.035);
        c.save();
        c.translate((-18.0, top + 40.0)); c.rotate(45.0, None);
        ui::rrect(c, Rect::from_xywh(0.0, 0.0, 74.0, 74.0), 4.0, col);
        c.restore();
        ui::circle(c, w * 0.5, top + 105.0, 40.0, col);
        ui::circle(c, w + 6.0, top + 340.0, 50.0, col);
        ui::rrect(c, Rect::from_xywh(50.0, top + 260.0, 118.0, 30.0), 3.0, col);
    }

    #[allow(deprecated)] // ancienne API de dégradés/matrices de skia-safe, à migrer avec sa prochaine montée de version
    pub(crate) fn draw_landing(&mut self, c: &Canvas) {
        let (w, h) = (self.w, self.h);
        let k = h / 700.0;
        // dégradé braise : nuit chaude en haut, rougeoiement orangé en bas
        let cols = [rgb(22, 12, 10), rgb(34, 15, 12), rgb(64, 22, 14), rgb(128, 40, 16), rgb(196, 78, 22), rgb(226, 112, 36)];
        let pos = [0.0f32, 0.40, 0.62, 0.80, 0.92, 1.0];
        let mut p = Paint::default();
        if let Some(sh) = skia_safe::Shader::linear_gradient(((0.0, 0.0), (0.0, h)), skia_safe::gradient_shader::GradientShaderColors::Colors(&cols), Some(&pos[..]), skia_safe::TileMode::Clamp, None, None) { p.set_shader(sh); }
        c.draw_rect(Rect::from_xywh(0.0, 0.0, w, h), &p);
        // halos flous
        let halos: [(f32, f32, f32, (u8, u8, u8), u8); 4] = [
            (0.50, 200.0, 90.0, (255, 120, 40), 60),
            (0.15, 420.0, 40.0, (255, 90, 30), 70),
            (0.85, 470.0, 52.0, (255, 150, 60), 60),
            (0.70, 80.0, 24.0, (200, 70, 40), 70),
        ];
        for (fx, y, r, (cr, cg, cb), a) in halos {
            let mut pp = Paint::default();
            pp.set_anti_alias(true); pp.set_color(Color::from_argb(a, cr, cg, cb));
            pp.set_mask_filter(MaskFilter::blur(BlurStyle::Normal, r * 0.6, true));
            c.draw_circle((w * fx, y * k), r, &pp);
        }
        // étincelles : petits points chauds (graine fixe), plus nombreux vers le bas
        let mut s: u32 = 0x9E37_79B9;
        let mut alea = || { s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (s >> 8) as f32 / 16_777_216.0 };
        for _ in 0..40 {
            let (x, y, t, a) = (alea() * w, h * (1.0 - alea() * alea()) * 0.97, 1.2 + alea() * 2.0, 50.0 + alea() * 120.0);
            ui::circle(c, x, y, t / 2.0, Color::from_argb(a as u8, 255, 190, 120));
        }
        // logo : flamme
        let mut halo = Paint::default();
        halo.set_anti_alias(true); halo.set_color(Color::from_argb(90, 255, 140, 50));
        halo.set_mask_filter(MaskFilter::blur(BlurStyle::Normal, 28.0, true));
        c.draw_circle((w / 2.0, 201.0), 46.0, &halo);
        self.icons.draw(c, "FireIcon", w / 2.0 - 52.0, 201.0 - 52.0, 104.0, rgb(255, 214, 170));
        // titre
        let mut st = Style::new(26.0, 800, Color::WHITE); st.family = AFFICHAGE; st = st.lh(28.0);
        let titre = text::simple(&self.text, "BIENVENUE SUR FENIX", st, w - 24.0, Some(3), TextAlign::Center);
        titre.paint(c, (12.0, 258.0));
        let by = 258.0 + titre.height() + 6.0;
        let corps = text::simple(&self.text, "Un coin chaleureux pour discuter avec tes proches et tes communautés, sur l'instance de ton choix. Touche le bouton ci-dessous pour commencer !",
            Style::new(17.0, 500, Color::WHITE).lh(21.5), w - 56.0, Some(5), TextAlign::Center);
        corps.paint(c, (28.0, by));
        // boutons
        let m = (w * 0.14).max(24.0);
        let b2 = Rect::from_xywh(m, h - self.inset_bottom - 24.0 - CH_H, w - 2.0 * m, CH_H);
        let b1 = Rect::from_xywh(m, b2.top - 8.0 - CH_H, w - 2.0 * m, CH_H);
        self.bouton_off(c, b1, "S'inscrire", Color::WHITE, Color::BLACK, Some(Action::Accueil(AA::Inscrire)));
        self.bouton_off(c, b2, "Connexion", rgb(70, 26, 12), Color::WHITE, Some(Action::GotoLogin));
    }

    pub(crate) fn draw_login(&mut self, c: &Canvas) {
        let w = self.w;
        c.clear(rgb(37, 36, 41));
        self.deco_fond(c);
        let top = self.inset_top;
        self.fleche_retour(c, Action::BackFromLogin);
        let mut y = self.titre_off(c, top + 56.0, "Ha, te revoilà !") + 8.0;
        let p = text::simple(&self.text, "Nous sommes si heureux de te revoir !", self.st(16.0, 500, "text-default"), w - 32.0, Some(2), TextAlign::Center);
        p.paint(c, (16.0, y)); y += p.height() + 22.0;
        let (id, pw) = (self.login_id.clone(), self.login_pw.clone());
        if self.mfa_ticket.is_some() {
            let code = self.mfa_code.clone();
            ui::label_centered(c, &self.text, "Double authentification : entre le code de ton appli d'authentification.", Rect::from_xywh(16.0, y, w - 32.0, 40.0), self.st(14.0, 500, "text-subtle"), Some(2));
            y += 48.0;
            y = self.champ_off(c, y, "Code à 6 chiffres", &code, false, false, Focus::Mfa, self.focus == Focus::Mfa, Action::Focus(Focus::Mfa), None) + 14.0;
        } else {
            if self.instance.is_empty() { self.instance = self.instance_courante(); }
            let inst = self.instance.clone();
            y = self.champ_off(c, y, "Instance", &inst, false, false, Focus::LoginInstance, self.focus == Focus::LoginInstance, Action::Focus(Focus::LoginInstance), None) + 6.0;
            ui::label(c, &self.text, "Adresse de ton instance Fenix, par ex. fenix.aragonite.fr", MARGE, y, self.st(13.0, 500, "text-subtle"), w - 32.0);
            y += 28.0;
            y = self.champ_off(c, y, "Identifiant ou e-mail", &id, false, false, Focus::LoginId, self.focus == Focus::LoginId, Action::Focus(Focus::LoginId), None) + 16.0;
            y = self.champ_off(c, y, "Mot de passe", &pw, true, true, Focus::LoginPassword, self.focus == Focus::LoginPassword, Action::Focus(Focus::LoginPassword), None) + 10.0;
            let lien = self.st(15.0, 500, "text-link");
            let _ = lien;
            y += 6.0;
        }
        if self.instructions_envoyees {
            let p = text::simple(&self.text, "Nous t’avons envoyé des instructions pour réinitialiser ton mot de passe.", self.st(14.0, 500, "text-default"), w - 32.0, None, TextAlign::Left);
            p.paint(c, (16.0, y)); y += p.height() + 10.0;
        }
        if let Some(e) = self.store.login_error.clone() {
            let p = text::simple(&self.text, &e, self.st(14.0, 500, "text-feedback-critical"), w - 32.0, None, TextAlign::Left);
            p.paint(c, (16.0, y)); y += p.height() + 10.0;
        }
        let (bg, fg) = (self.theme.c("control-primary-background-default"), self.theme.c("control-primary-text-default"));
        let label = if self.login_busy { "Connexion…" } else { "Connexion" };
        self.bouton_off(c, Rect::from_xywh(MARGE, y, w - 2.0 * MARGE, CH_H), label, bg, fg, Some(Action::Login));
        y += CH_H + 14.0;
        if false {
            // séparateur « ou » et clé d'accès (Fenix n'a pas de clés d'accès)
            let mid = y + 10.0;
            let col = ui::alpha(self.theme.c("text-muted"), 0.3);
            let tw = ui::measure(&self.text, "ou", self.st(15.0, 600, "text-subtle")).0;
            ui::fill(c, Rect::from_xywh(MARGE + 22.0, mid, w / 2.0 - tw / 2.0 - 12.0 - MARGE - 22.0, 1.0), col);
            ui::fill(c, Rect::from_xywh(w / 2.0 + tw / 2.0 + 12.0, mid, w / 2.0 - tw / 2.0 - 12.0 - MARGE - 22.0, 1.0), col);
            ui::label_centered(c, &self.text, "ou", Rect::from_xywh(w / 2.0 - 30.0, y, 60.0, 20.0), self.st(15.0, 600, "text-subtle"), Some(1));
            y += 36.0;
            let r = Rect::from_xywh(MARGE, y, w - 2.0 * MARGE, CH_H);
            ui::rrect(c, r, RAYON, self.theme.c("control-secondary-background-default"));
            let cle = self.theme.c("icon-default");
            // clé dessinée : anneau + tige + deux dents
            let (kx, ky) = (r.left + 20.0, r.top + CH_H / 2.0);
            let mut pc = Paint::default(); pc.set_anti_alias(true); pc.set_color(cle); pc.set_style(skia_safe::PaintStyle::Stroke); pc.set_stroke_width(2.4);
            c.draw_circle((kx + 4.0, ky - 4.0), 4.6, &pc);
            ui::line(c, (kx + 7.5, ky - 0.8), (kx + 17.0, ky + 8.5), 2.6, cle);
            ui::line(c, (kx + 13.0, ky + 4.5), (kx + 10.0, ky + 7.5), 2.2, cle);
            let lw = ui::measure(&self.text, "Connecte-toi avec une clé d'accès", self.st(16.0, 600, "control-secondary-text-default")).0.min(r.width() - 70.0);
            let lx = (r.left + 40.0).max(w / 2.0 - lw / 2.0 + 14.0);
            ui::label_vc(c, &self.text, "Connecte-toi avec une clé d'accès", lx, r.top, CH_H, self.st(16.0, 600, "control-secondary-text-default"), r.right - lx - 10.0);
            self.hits.push((r, Action::Accueil(AA::Bientot)));
        }
        self.dessiner_bientot(c);
    }

    pub(crate) fn draw_inscription(&mut self, c: &Canvas) {
        let w = self.w;
        c.clear(rgb(37, 36, 41));
        self.deco_fond(c);
        let top = self.inset_top;
        self.fleche_retour(c, Action::Accueil(AA::Retour));
        // longueurs des champs numériques
        self.acc.jour.retain(|c| c.is_ascii_digit()); self.acc.jour.truncate(2);
        self.acc.mois.retain(|c| c.is_ascii_digit()); self.acc.mois.truncate(2);
        self.acc.annee.retain(|c| c.is_ascii_digit()); self.acc.annee.truncate(4);
        let etape = self.acc.etape;
        let mut y;
        match etape {
            0 => {
                y = self.titre_off(c, top + 56.0, "Où veux-tu créer ton compte ?") + 22.0;
                let (inst, mail) = (self.instance.clone(), self.acc.mail.clone());
                y = self.champ_off(c, y, "Instance", &inst, false, false, Focus::Insc, self.acc.champ == 0, Action::Accueil(AA::Champ(0)), None) + 6.0;
                ui::label(c, &self.text, "Adresse de ton instance Fenix, par ex. fenix.aragonite.fr", MARGE, y, self.st(13.0, 500, "text-subtle"), w - 32.0);
                y += 28.0;
                y = self.champ_off(c, y, "E-mail (facultatif)", &mail, false, false, Focus::Insc, self.acc.champ == 1, Action::Accueil(AA::Champ(1)), None) + 6.0;
                ui::label(c, &self.text, "Il permet de retrouver ton compte si tu oublies ton mot de passe.", MARGE, y, self.st(13.0, 500, "text-subtle"), w - 32.0);
                y += 22.0;
            }
            1 => {
                y = self.titre_off(c, top + 56.0, "Comment doit-on t'appeler ?") + 8.0;
                let p = text::simple(&self.text, "C'est le nom que les autres verront. Tu pourras le changer quand tu veux.", self.st(16.0, 500, "text-default"), w - 32.0, Some(3), TextAlign::Center);
                p.paint(c, (16.0, y)); y += p.height() + 22.0;
                let v = self.acc.nom.clone();
                y = self.champ_off(c, y, "Nom d'affichage", &v, false, false, Focus::Insc, true, Action::Accueil(AA::Champ(0)), None);
            }
            2 => {
                y = self.titre_off(c, top + 56.0, "Crée ton compte") + 22.0;
                let (p, m) = (self.acc.pseudo.clone(), self.acc.mdp.clone());
                y = self.champ_off(c, y, "Nom d'utilisateur", &p, false, false, Focus::Insc, self.acc.champ == 0, Action::Accueil(AA::Champ(0)), None) + 16.0;
                y = self.champ_off(c, y, "Mot de passe", &m, true, true, Focus::Insc, self.acc.champ == 1, Action::Accueil(AA::Champ(1)), None) + 6.0;
                ui::label(c, &self.text, "Nom : 2 à 32 caractères (lettres minuscules, chiffres, _ ou .). Mot de passe : 8 caractères au moins.", MARGE, y, self.st(13.0, 500, "text-subtle"), w - 32.0);
                y += 22.0;
            }
            _ => {
                y = self.titre_off(c, top + 56.0, "Quelle est ta date de naissance ?") + 8.0;
                let p = text::simple(&self.text, "Ton âge sert à adapter l'expérience. Il ne sera pas affiché.", self.st(16.0, 500, "text-default"), w - 32.0, Some(3), TextAlign::Center);
                p.paint(c, (16.0, y)); y += p.height() + 22.0;
                ui::label(c, &self.text, "Date de naissance", MARGE, y, self.st(15.0, 600, "text-subtle"), w - 32.0);
                let (jour, mois, an) = (self.acc.jour.clone(), self.acc.mois.clone(), self.acc.annee.clone());
                let largeurs = [(w - 2.0 * MARGE - 16.0) * 0.27, (w - 2.0 * MARGE - 16.0) * 0.27, (w - 2.0 * MARGE - 16.0) * 0.46];
                let mut x = MARGE;
                for (i, (v, ph)) in [(jour, "JJ"), (mois, "MM"), (an, "AAAA")].into_iter().enumerate() {
                    let r = Rect::from_xywh(x, y + 26.0, largeurs[i], CH_H);
                    ui::rrect(c, r, RAYON, self.theme.c("background-base-lowest"));
                    let actif = self.acc.champ as usize == i;
                    ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), RAYON, 1.0, if actif { self.theme.c("text-link") } else { ui::alpha(self.theme.c("text-muted"), 0.35) });
                    let (txt, st) = if v.is_empty() { (ph.to_string(), self.st(17.0, 400, "text-muted")) } else { (v.clone(), self.st(17.0, 400, "input-text-default")) };
                    let tw = ui::label_vc(c, &self.text, &txt, r.left + 14.0, r.top, CH_H, st, r.width() - 28.0);
                    if actif && self.blink_on() && !v.is_empty() { ui::fill(c, Rect::from_xywh(r.left + 15.0 + tw, r.top + 13.0, 1.5, 21.0), self.theme.c("text-default")); }
                    self.hits.push((r, Action::Accueil(AA::Champ(i as u8))));
                    x += largeurs[i] + 8.0;
                }
                y += 26.0 + CH_H;
            }
        }
        y += 24.0;
        if let Some(e) = self.acc.erreur.clone() {
            let p = text::simple(&self.text, &e, self.st(14.0, 500, "text-feedback-critical"), w - 32.0, None, TextAlign::Left);
            p.paint(c, (16.0, y)); y += p.height() + 12.0;
        }
        let ok = !self.acc.envoi && self.acc.peut_continuer(&self.instance, self.annee_courante());
        let (bg, fg) = (self.theme.c("control-primary-background-default"), self.theme.c("control-primary-text-default"));
        let (bg, fg) = if ok { (bg, fg) } else { (ui::alpha(bg, 0.5), ui::alpha(fg, 0.55)) };
        let label = match (etape, self.acc.envoi) { (3, true) => "Création du compte…", (3, false) => "Créer un compte", _ => "Suivant" };
        self.bouton_off(c, Rect::from_xywh(MARGE, y, w - 2.0 * MARGE, CH_H), label, bg, fg, if ok { Some(Action::Accueil(AA::Suivant)) } else { None });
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
