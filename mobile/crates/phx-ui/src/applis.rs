//! Page « Applications connectées » des Paramètres : comptes connectés (GET /users/@me/connections) et
//! applications autorisées (GET /oauth2/tokens), détail d'une application, permissions, feuille « Ajouter une
//! nouvelle connexion ». Écritures branchées (après confirmation si destructrices, mise à jour optimiste,
//! rechargement de l'état réel si l'API refuse) : retirer une connexion, « Afficher sur mon profil », retirer
//! l'autorisation d'une application. « Ajouter une connexion » et « Bloquer » affichent « Bientôt », sans requête.
use super::*;
use phx_model::{AppAutorisee, Connexion};
use skia_safe::Point;
use super::settings::SA;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum AppPage { Liste, Detail, Permissions }

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum AA {
    Ouvrir,
    Detail(usize),
    Permissions,
    Ajouter,
    FermerAjout,
    Bientot,
    /// Confirmation de retrait d'une connexion : (type, identifiant, nom affiché).
    DemanderRetrait(String, String, String),
    RetirerConnexion(String, String),
    /// « Afficher sur mon profil » : (type, identifiant, nouvel état).
    Visibilite(String, String, bool),
    /// Confirmation de retrait de l'autorisation de l'application ouverte.
    DemanderRevocation,
    Revoquer(String),
    Recharger,
    Rien,
}

#[derive(Default)]
pub(crate) struct ApplisUi {
    pub connexions: Option<Result<Vec<Connexion>, String>>,
    pub apps: Option<Result<Vec<AppAutorisee>, String>>,
    /// Application ouverte (index dans `apps`).
    sel: usize,
    ajout: bool,
}

/// Services proposés par « Ajouter une nouvelle connexion » : (libellé, couleur du logo, lettre de repli).
/// Liste relevée sur l'appli officielle (dix premiers) ; la suite éventuelle n'est pas connue.
pub(crate) const SERVICES: [(&str, u32, &str); 10] = [
    ("Riot Games", 0xEB0029, "R"), ("Battle.net", 0x0A84FF, "B"), ("Bluesky", 0x1185FE, "b"), ("Letterboxd", 0x2C3440, "L"),
    ("Reddit", 0xFF4500, "r"), ("Steam", 0x1B2838, "S"), ("X", 0x000000, "X"), ("eBay", 0xFFFFFF, "e"),
    ("Crunchyroll", 0xF47521, "C"), ("PlayStation Network", 0x003791, "P"),
];

/// Libellé français d'une permission OAuth2 (supposé d'après la capture officielle pour `identify` et `email`,
/// le reste d'après le client web).
pub(crate) fn libelle_scope(s: &str) -> String {
    match s {
        "identify" => "Accéder à ton nom d'utilisateur, ton avatar et ta bannière",
        "email" => "Accéder à ton adresse e-mail",
        "guilds" => "Connaître la liste de tes serveurs",
        "guilds.join" => "Te faire rejoindre des serveurs",
        "guilds.members.read" => "Lire tes informations de membre dans tes serveurs",
        "connections" => "Accéder à tes comptes connectés",
        "bot" => "Ajouter un bot à un serveur",
        "applications.commands" => "Utiliser des commandes d'application dans un serveur",
        "relationships.read" => "Voir tes amis et tes relations",
        "rpc" => "Contrôler ton client Discord local",
        "messages.read" => "Lire tous les messages de toutes les conversations",
        "webhook.incoming" => "Créer un webhook dans un salon",
        "role_connections.write" => "Mettre à jour tes connexions de rôle",
        other => return other.to_string(),
    }.to_string()
}

impl App {
    pub(super) fn applis_connexions_event(&mut self, r: Result<Vec<Connexion>, String>) { self.applis.connexions = Some(r); }
    pub(super) fn applis_apps_event(&mut self, r: Result<Vec<AppAutorisee>, String>) { self.applis.apps = Some(r); }
    pub(super) fn applis_feuille_ouverte(&self) -> bool { self.applis.ajout }
    pub(super) fn applis_fermer_feuille(&mut self) { self.applis.ajout = false; }

    pub(super) fn applis_act(&mut self, a: AA) {
        match a {
            AA::Ouvrir => {
                self.applis.connexions = None; self.applis.apps = None;
                self.ouvrir_page_applis(AppPage::Liste);
                self.cmd(Command::FetchApplis);
            }
            AA::Recharger => { self.applis.connexions = None; self.applis.apps = None; self.cmd(Command::FetchApplis); }
            AA::Detail(i) => { self.applis.sel = i; self.ouvrir_page_applis(AppPage::Detail); }
            AA::Permissions => self.ouvrir_page_applis(AppPage::Permissions),
            AA::Ajouter => self.applis.ajout = true,
            AA::FermerAjout => self.applis.ajout = false,
            AA::Bientot => { self.applis.ajout = false; self.conf_act(super::confidentialite::CA::Bientot) }
            AA::DemanderRetrait(kind, id, nom) => {
                let msg = format!("Veux-tu vraiment déconnecter {nom} ? Tu seras aussi retiré(e) des serveurs rejoints grâce à cette connexion.");
                self.conf_dialogue_choix("Retirer la connexion", &msg, vec![
                    ("Déconnecter".into(), SA::Applis(AA::RetirerConnexion(kind, id)), true),
                    ("Annuler".into(), SA::Neutral, false),
                ]);
            }
            AA::RetirerConnexion(kind, id) => {
                if let Some(Ok(l)) = self.applis.connexions.as_mut() { l.retain(|k| !(k.kind == kind && k.id == id)); }
                self.cmd(Command::SupprimerConnexion { kind, id });
            }
            AA::Visibilite(kind, id, visible) => {
                if let Some(Ok(l)) = self.applis.connexions.as_mut() { for k in l.iter_mut().filter(|k| k.kind == kind && k.id == id) { k.visible = visible; } }
                self.cmd(Command::VisibiliteConnexion { kind, id, visible });
            }
            AA::DemanderRevocation => {
                let Some(a) = self.app_selectionnee().cloned() else { return };
                let msg = format!("{} n'aura plus accès à ton compte Discord. Tu pourras l'autoriser de nouveau plus tard.", a.nom);
                self.conf_dialogue_choix("Retirer l'autorisation", &msg, vec![
                    ("Retirer l'autorisation".into(), SA::Applis(AA::Revoquer(a.id)), true),
                    ("Annuler".into(), SA::Neutral, false),
                ]);
            }
            AA::Revoquer(id) => {
                if let Some(Ok(l)) = self.applis.apps.as_mut() { l.retain(|a| a.id != id); }
                self.cmd(Command::RevoquerApp { id });
                // retour à la liste (la page de détail n'a plus d'objet)
                self.settings_back();
            }
            AA::Rien => {}
        }
    }

    fn app_selectionnee(&self) -> Option<&AppAutorisee> {
        match &self.applis.apps { Some(Ok(l)) => l.get(self.applis.sel), _ => None }
    }

    /// Titre de l'en-tête de la page.
    pub(super) fn titre_applis(&self, p: AppPage) -> String {
        match p {
            AppPage::Liste => "Applications connectées".into(),
            AppPage::Detail => self.app_selectionnee().map_or("Application".into(), |a| a.nom.clone()),
            AppPage::Permissions => "Permissions".into(),
        }
    }

    pub(super) fn dessiner_applis(&mut self, c: &Canvas, y: f32, p: AppPage) -> f32 {
        match p {
            AppPage::Liste => self.page_applis(c, y),
            AppPage::Detail => self.page_app_detail(c, y),
            AppPage::Permissions => self.page_app_permissions(c, y),
        }
    }

    // ------------------------------------------------------------------ éléments

    fn applis_titre(&mut self, c: &Canvas, y: f32, t: &str, largeur: f32) -> f32 {
        let p = text::simple(&self.text, t, self.st(18.0, 600, "text-strong").lh(22.0), largeur, None, TextAlign::Left);
        p.paint(c, Point::new(16.0, y));
        y + p.height()
    }

    fn applis_para(&mut self, c: &Canvas, y: f32, t: &str) -> f32 {
        let p = text::simple(&self.text, t, self.st(15.0, 400, "text-default").lh(19.5), self.w - 32.0, None, TextAlign::Left);
        p.paint(c, Point::new(16.0, y));
        y + p.height()
    }

    /// Logo d'un service dans un disque de rayon `r` centré en (cx, cy) : pictogramme existant ou lettre sur fond de marque.
    fn logo_service(&self, c: &Canvas, kind: &str, nom: &str, cx: f32, cy: f32, r: f32) {
        let s = r * 2.0;
        match kind {
            "domain" => self.icons.draw(c, "GlobeEarthIcon", cx - r, cy - r, s, self.theme.c("icon-default")),
            "steam" => { ui::circle(c, cx, cy, r, Color::from_rgb(0x1B, 0x28, 0x38)); self.icons.draw(c, "SteamNeutralIcon", cx - r * 0.7, cy - r * 0.7, s * 0.7, Color::WHITE); }
            "spotify" => { ui::circle(c, cx, cy, r, Color::from_rgb(0x1D, 0xB9, 0x54)); self.icons.draw(c, "SpotifyNeutralIcon", cx - r * 0.7, cy - r * 0.7, s * 0.7, Color::BLACK); }
            _ => {
                let (fond, lettre) = SERVICES.iter().find(|x| x.0.to_lowercase().replace(['.', ' '], "") == nom.to_lowercase().replace(['.', ' '], "") || x.0.to_lowercase().replace(['.', ' '], "") == kind.replace('_', ""))
                    .map(|x| (x.1, x.2.to_string())).unwrap_or((0x4E5058, nom.chars().next().map(|ch| ch.to_uppercase().to_string()).unwrap_or_else(|| "?".into())));
                let (rr, g, b) = ((fond >> 16) as u8, (fond >> 8) as u8, fond as u8);
                ui::circle(c, cx, cy, r, Color::from_rgb(rr, g, b));
                let clair = fond == 0xFFFFFF;
                ui::label_centered(c, &self.text, &lettre, Rect::from_xywh(cx - r, cy - r, s, s), Style::new(r * 1.1, 700, if clair { Color::from_rgb(0x20, 0x20, 0x20) } else { Color::WHITE }), Some(1));
            }
        }
    }

    /// Icône d'une application (CDN `app-icons`), sinon tuile avec l'initiale.
    fn icone_app(&mut self, c: &Canvas, a: &AppAutorisee, r: Rect, rayon: f32) {
        let url = a.icone.as_ref().map(|h| format!("{}/app-icons/{}/{}.png?size=128", self.cfg.cdn, a.app_id.0, h));
        match url.and_then(|u| self.image(&u)) {
            Some(i) => ui::image_rrect(c, &i, r, rayon),
            None => {
                ui::rrect(c, r, rayon, self.theme.c("background-surface-highest"));
                let ini = a.nom.chars().next().map(|ch| ch.to_uppercase().to_string()).unwrap_or_else(|| "?".into());
                ui::label_centered(c, &self.text, &ini, r, Style::new(r.width() * 0.45, 600, self.theme.c("text-default")), Some(1));
            }
        }
    }

    fn applis_message(&mut self, c: &Canvas, y: f32, m: &str, reessayer: bool) -> f32 {
        let p = text::simple(&self.text, m, self.st(15.0, 400, if reessayer { "text-feedback-critical" } else { "text-muted" }).lh(19.5), self.w - 32.0, None, TextAlign::Left);
        p.paint(c, Point::new(16.0, y));
        if reessayer { self.hits.push((Rect::from_xywh(16.0, y, self.w - 32.0, p.height()), Action::Settings(SA::Applis(AA::Recharger)))); }
        y + p.height() + 16.0
    }

    // ------------------------------------------------------------------ liste

    fn page_applis(&mut self, c: &Canvas, y: f32) -> f32 {
        let w = self.w;
        let mut y = y - 4.0;
        // en-tête « Connexions » + lien « Ajouter »
        let ty = y;
        y = self.applis_titre(c, y, "Connexions", w - 120.0);
        let st = self.st(17.0, 500, "text-link");
        let aw = ui::measure(&self.text, "Ajouter", st).0.ceil();
        ui::label_vc(c, &self.text, "Ajouter", w - 16.0 - aw, ty, 22.0, st, aw + 4.0);
        self.hits.push((Rect::from_xywh(w - 16.0 - aw - 12.0, ty - 8.0, aw + 24.0, 38.0), Action::Settings(SA::Applis(AA::Ajouter))));
        y = self.applis_para(c, y + 12.0, "Ce sont des comptes d'autres plateformes. Les connecter ici peut déverrouiller de nouvelles fonctionnalités sur Discord.") + 22.0;
        match self.applis.connexions.clone() {
            None => y = self.applis_message(c, y, "Chargement…", false),
            Some(Err(e)) => y = self.applis_message(c, y, &format!("{e} Touche pour réessayer."), true),
            Some(Ok(l)) => for k in l.iter().filter(|k| !k.revoked) { y = self.carte_connexion(c, y, k) + 16.0; },
        }
        y += 8.0;
        y = self.applis_titre(c, y, "Applications autorisées", w - 32.0);
        y = self.applis_para(c, y + 12.0, "Cela inclut les services tiers auxquels tu as donné la permission d'accéder à ton compte Discord. Tu peux consulter ce que chaque application peut faire et révoquer leur accès à tout moment.") + 22.0;
        match self.applis.apps.clone() {
            None => self.applis_message(c, y, "Chargement…", false),
            Some(Err(e)) => self.applis_message(c, y, &format!("{e} Touche pour réessayer."), true),
            Some(Ok(l)) if l.is_empty() => self.applis_message(c, y, "Aucune application autorisée.", false),
            Some(Ok(l)) => {
                let rh = 55.0;
                let top = y;
                ui::rrect(c, Rect::from_xywh(16.0, top, w - 32.0, rh * l.len() as f32), 14.0, self.surface_parametres(true));
                for (i, a) in l.iter().enumerate() {
                    let ry = top + rh * i as f32;
                    if i > 0 { ui::fill(c, Rect::from_xywh(70.0, ry, w - 16.0 - 70.0, 0.65), self.theme.c("background-mod-normal")); }
                    self.icone_app(c, a, Rect::from_xywh(28.0, ry + (rh - 32.0) / 2.0, 32.0, 32.0), 8.0);
                    let p = text::simple(&self.text, &a.nom, self.st(16.5, 400, "text-strong").lh(20.0), w - 70.0 - 64.0, Some(2), TextAlign::Left);
                    p.paint(c, Point::new(70.0, ry + (rh - p.height()) / 2.0));
                    self.icons.draw(c, "ChevronSmallRightIcon", w - 52.0, ry + rh / 2.0 - 12.0, 24.0, self.theme.c("icon-muted"));
                    self.hits.push((Rect::from_xywh(16.0, ry, w - 32.0, rh), Action::Settings(SA::Applis(AA::Detail(i)))));
                }
                top + rh * l.len() as f32 + 24.0
            }
        }
    }

    /// Carte d'une connexion : nom + croix (retrait avec confirmation), puis « Afficher sur mon profil ».
    fn carte_connexion(&mut self, c: &Canvas, y: f32, k: &Connexion) -> f32 {
        let (w, mx) = (self.w, 24.0);
        let cw = w - 2.0 * mx;
        let nom = if k.name.is_empty() { k.kind.clone() } else { k.name.clone() };
        let pn = text::simple(&self.text, &nom, self.st(16.5, 500, "text-strong").lh(20.0), cw - 59.0 - 56.0, None, TextAlign::Left);
        let h1 = (pn.height() + 32.0).max(55.0);
        let pa = text::simple(&self.text, "Afficher sur mon profil", self.st(16.5, 500, "text-strong").lh(20.0), cw - 32.0 - 90.0, None, TextAlign::Left);
        let h2 = (pa.height() + 32.0).max(55.0);
        let r = Rect::from_xywh(mx, y, cw, h1 + h2);
        ui::rrect(c, r, 14.0, self.surface_parametres(true));
        c.save();
        c.clip_rrect(skia_safe::RRect::new_rect_xy(r, 14.0, 14.0), None, true);
        ui::fill(c, Rect::from_xywh(mx, y, cw, h1), Color::from_rgb(32, 31, 36));
        c.restore();
        if self.theme.name != "midnight" {
            c.save();
            c.clip_rrect(skia_safe::RRect::new_rect_xy(r, 14.0, 14.0), None, true);
            ui::fill(c, Rect::from_xywh(mx, y, cw, h1), self.theme.c("background-surface-highest"));
            c.restore();
        }
        self.logo_service(c, &k.kind, &nom, mx + 28.0, y + h1 / 2.0, 14.0);
        pn.paint(c, Point::new(mx + 59.0, y + (h1 - pn.height()) / 2.0));
        self.icons.draw(c, "XLargeIcon", mx + cw - 44.0, y + h1 / 2.0 - 12.0, 24.0, self.theme.c("icon-muted"));
        self.hits.push((Rect::from_xywh(mx + cw - 56.0, y, 56.0, h1), Action::Settings(SA::Applis(AA::DemanderRetrait(k.kind.clone(), k.id.clone(), nom.clone())))));
        pa.paint(c, Point::new(mx + 16.0, y + h1 + (h2 - pa.height()) / 2.0));
        self.conf_switch(c, mx + cw - 16.0 - 27.0, y + h1 + h2 / 2.0, k.visible, false);
        self.hits.push((Rect::from_xywh(mx, y + h1, cw, h2), Action::Settings(SA::Applis(AA::Visibilite(k.kind.clone(), k.id.clone(), !k.visible)))));
        y + h1 + h2
    }

    // ------------------------------------------------------------------ détail

    /// Carte d'une ligne à chevron ; `critique` : texte rouge.
    fn applis_ligne(&mut self, c: &Canvas, y: f32, titre: &str, critique: bool, a: AA) -> f32 {
        let w = self.w;
        let r = Rect::from_xywh(16.0, y, w - 32.0, 55.0);
        ui::rrect(c, r, 12.0, self.surface_parametres(true));
        ui::label_vc(c, &self.text, titre, 28.0, y, 55.0, self.st(16.5, 400, if critique { "text-feedback-critical" } else { "text-strong" }), w - 110.0);
        self.icons.draw(c, "ChevronSmallRightIcon", w - 52.0, y + 15.5, 24.0, self.theme.c("icon-muted"));
        self.hits.push((r, Action::Settings(SA::Applis(a))));
        y + 55.0
    }

    fn applis_section(&mut self, c: &Canvas, y: f32, t: &str) -> f32 {
        let p = text::simple(&self.text, t, self.st(16.5, 400, "text-muted").lh(21.0), self.w - 32.0, None, TextAlign::Left);
        p.paint(c, Point::new(16.0, y));
        y + p.height() + 8.0
    }

    fn page_app_detail(&mut self, c: &Canvas, y: f32) -> f32 {
        let w = self.w;
        let Some(a) = self.app_selectionnee().cloned() else {
            return self.applis_message(c, y, "Application introuvable.", false);
        };
        let r = Rect::from_xywh((w - 64.0) / 2.0, y + 8.0, 64.0, 64.0);
        self.icone_app(c, &a, r, 14.0);
        ui::stroke_rrect(c, r, 14.0, 1.0, self.theme.c("background-mod-strong"));
        let mut y = r.bottom + 14.0;
        if let Some(ms) = a.date {
            let p = text::simple(&self.text, &format!("Autorisée le {}", super::profile::short_date(ms)), self.st(15.5, 400, "text-muted").lh(20.0), w - 32.0, None, TextAlign::Center);
            p.paint(c, Point::new(16.0, y));
            y += p.height();
        }
        y += 22.0;
        y = self.applis_section(c, y, "Permissions et politiques");
        y = self.applis_ligne(c, y, "Permissions", false, AA::Permissions) + 24.0;
        y = self.applis_section(c, y, "Tu ne veux plus utiliser l'application ?");
        y = self.applis_ligne(c, y, "Retirer l'autorisation", true, AA::DemanderRevocation) + 24.0;
        y = self.applis_section(c, y, "Il y a quelque chose d'étrange ?");
        self.applis_ligne(c, y, "Bloquer", true, AA::Bientot) + 24.0
    }

    fn page_app_permissions(&mut self, c: &Canvas, y: f32) -> f32 {
        let w = self.w;
        let Some(a) = self.app_selectionnee().cloned() else {
            return self.applis_message(c, y, "Application introuvable.", false);
        };
        let p = text::simple(&self.text, &format!("{}\nPermissions", a.nom), self.st(17.0, 600, "text-strong").lh(22.0), w - 32.0, None, TextAlign::Left);
        p.paint(c, Point::new(16.0, y - 8.0));
        let mut y = y - 8.0 + p.height() + 8.0;
        if a.scopes.is_empty() { return self.applis_message(c, y, "Aucune permission accordée.", false); }
        for s in &a.scopes {
            let pl = text::simple(&self.text, &libelle_scope(s), self.st(16.0, 400, "text-default").lh(21.0), w - 43.0 - 16.0, None, TextAlign::Left);
            let (cx, cy) = (25.0, y + 10.5);
            ui::circle(c, cx, cy, 9.0, self.theme.c("status-positive"));
            ui::line(c, (cx - 4.0, cy + 0.3), (cx - 1.2, cy + 3.2), 2.0, Color::from_rgb(9, 8, 13));
            ui::line(c, (cx - 1.2, cy + 3.2), (cx + 4.2, cy - 3.0), 2.0, Color::from_rgb(9, 8, 13));
            pl.paint(c, Point::new(43.0, y));
            y += pl.height() + 8.0;
        }
        y + 16.0
    }

    // ------------------------------------------------------------------ feuille « Ajouter une nouvelle connexion »

    pub(super) fn draw_applis_feuille(&mut self, c: &Canvas) {
        let (w, h) = (self.w, self.h);
        self.hits.clear();
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb(150, 0, 0, 0));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Settings(SA::Applis(AA::FermerAjout))));
        let top = self.inset_top + 58.0;
        let sheet = Rect::from_xywh(0.0, top, w, h - top);
        ui::rrect(c, Rect::from_xywh(0.0, top, w, h - top + 24.0), 24.0, self.theme.c("background-surface-high"));
        self.hits.push((sheet, Action::Settings(SA::Applis(AA::Rien))));
        ui::rrect(c, Rect::from_xywh((w - 38.0) / 2.0, top + 10.0, 38.0, 4.0), 2.0, self.theme.c("text-muted"));
        ui::label_centered(c, &self.text, "Ajouter une nouvelle connexion", Rect::from_xywh(16.0, top + 28.0, w - 32.0, 34.0), self.st(17.0, 600, "text-strong"), Some(1));
        let rh = 54.0;
        let y0 = top + 78.0;
        ui::rrect(c, Rect::from_xywh(16.0, y0, w - 32.0, rh * SERVICES.len() as f32), 14.0, self.surface_parametres(true));
        for (i, (nom, _, _)) in SERVICES.iter().enumerate() {
            let ry = y0 + rh * i as f32;
            if i > 0 { ui::fill(c, Rect::from_xywh(70.0, ry, w - 16.0 - 70.0, 0.65), self.theme.c("background-mod-normal")); }
            self.logo_service(c, "", nom, 44.0, ry + rh / 2.0, 14.0);
            ui::label_vc(c, &self.text, nom, 70.0, ry, rh, self.st(16.5, 400, "text-strong"), w - 70.0 - 60.0);
            self.icons.draw(c, "ChevronSmallRightIcon", w - 52.0, ry + rh / 2.0 - 12.0, 24.0, self.theme.c("icon-muted"));
            self.hits.push((Rect::from_xywh(16.0, ry, w - 32.0, rh), Action::Settings(SA::Applis(AA::Bientot))));
        }
    }

    /// Captures : applis, applis:detail[:n], applis:perm[:n], applis:ajouter, applis:retrait[:n], applis:revoquer[:n].
    pub fn applis_test_step(&mut self, s: &str) -> bool {
        let Some(r) = s.strip_prefix("applis") else { return false };
        let mut it = r.trim_start_matches(':').split(':');
        let (quoi, n) = (it.next().unwrap_or(""), it.next().and_then(|x| x.parse().ok()).unwrap_or(0usize));
        match quoi {
            "" => { self.ouvrir_parametres(false); self.applis_act(AA::Ouvrir); }
            "detail" => self.applis_act(AA::Detail(n)),
            "perm" => self.applis_act(AA::Permissions),
            "ajouter" => self.applis_act(AA::Ajouter),
            "retrait" => if let Some(Ok(l)) = self.applis.connexions.clone() { if let Some(k) = l.get(n) { self.applis_act(AA::DemanderRetrait(k.kind.clone(), k.id.clone(), k.name.clone())); } },
            "revoquer" => { self.applis_act(AA::Detail(n)); self.applis_act(AA::DemanderRevocation); }
            _ => {}
        }
        self.settings_settle();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scopes_connus_et_inconnus() {
        assert_eq!(libelle_scope("email"), "Accéder à ton adresse e-mail");
        assert_eq!(libelle_scope("truc.nouveau"), "truc.nouveau");
    }
}
