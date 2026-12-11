//! Comptes mémorisés dans le fichier privé Android. Les jetons ne sont jamais affichés.
use super::*;
use serde::{Deserialize, Serialize};

const MAX: usize = 5;

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Comptes {
    pub(super) entrees: Vec<Compte>,
    pub(super) actif: Option<Id>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Compte {
    profil: User,
    jeton: String,
}

impl Comptes {
    fn sauver(&mut self, u: &User, jeton: String) -> bool {
        let profil = User { id: u.id, username: u.username.clone(), global_name: u.global_name.clone(),
            avatar: u.avatar.clone(), discriminator: u.discriminator.clone(), ..User::default() };
        let compte = Compte { profil, jeton };
        if let Some(i) = self.entrees.iter().position(|c| c.profil.id == u.id) {
            self.entrees[i] = compte;
        } else if self.entrees.len() < MAX {
            self.entrees.push(compte);
        } else {
            return false;
        }
        self.actif = Some(u.id);
        true
    }

    pub(super) fn choisir(&mut self, id: Id) -> Option<String> {
        let compte = self.entrees.iter().find(|c| c.profil.id == id)?;
        self.actif = Some(id);
        Some(compte.jeton.clone())
    }

    fn retirer(&mut self, id: Id) {
        self.entrees.retain(|c| c.profil.id != id);
        if self.actif == Some(id) { self.actif = self.entrees.first().map(|c| c.profil.id); }
    }

    pub(super) fn jeton(&self) -> Option<String> {
        self.entrees.iter().find(|c| Some(c.profil.id) == self.actif).map(|c| c.jeton.clone())
    }
}

impl App {
    pub fn ouvrir_comptes(&mut self) {
        self.act(Action::Settings(settings::SA::CloseSheet));
        self.focus = Focus::None;
        self.screen = Screen::Comptes;
    }

    pub fn restaurer_comptes(&mut self, fichier: &str) -> Option<String> {
        let contenu = fichier.trim();
        if contenu.starts_with('{') {
            self.comptes = serde_json::from_str(contenu).ok()?;
            self.comptes.jeton()
        } else {
            // Ancien fichier à jeton unique, migré après identification par READY.
            (!contenu.is_empty()).then(|| contenu.to_owned())
        }
    }

    pub fn fichier_comptes(&self) -> Option<Vec<u8>> { serde_json::to_vec(&self.comptes).ok() }
    pub fn compte_actif(&self) -> Option<u64> { self.comptes.actif.map(|id| id.0) }

    pub(super) fn memoriser_compte(&mut self) {
        if let (Some(u), Some(t)) = (&self.store.me, &self.store.token) {
            self.comptes_modifies |= self.comptes.sauver(u, t.clone());
        }
    }

    pub(super) fn nouvelle_session(&mut self, jeton: Option<String>) {
        let mut autre = App::new(self.cfg.clone(), self.theme.name);
        autre.comptes = std::mem::take(&mut self.comptes);
        autre.comptes_modifies = self.comptes_modifies;
        autre.effacer_cache = self.effacer_cache;
        autre.generation = self.generation.wrapping_add(1);
        autre.apply_prefs(&self.prefs());
        autre.w = self.w; autre.h = self.h;
        autre.font_scale = self.font_scale; autre.density = self.density;
        autre.inset_top = self.inset_top; autre.inset_bottom = self.inset_bottom;
        if let Some(h) = self.core.take() { h.arreter(); }
        if let Some((transport, reveil)) = self.reseau.take() {
            autre.demarrer_reseau(transport, reveil);
        }
        if let Some(t) = jeton { autre.login_with_token(&t); }
        *self = autre;
    }

    pub(super) fn deconnecter_compte(&mut self, id: Id) {
        let jeton = self.comptes.entrees.iter().find(|c| c.profil.id == id).map(|c| c.jeton.clone());
        self.retirer_compte(id);
        if let Some(jeton) = jeton { self.cmd(Command::Logout { jeton }); }
    }

    pub(super) fn retirer_compte(&mut self, id: Id) {
        let actif = self.comptes.actif == Some(id);
        self.comptes.retirer(id);
        self.effacer_cache = true;
        self.comptes_modifies = true;
        if actif { self.nouvelle_session(self.comptes.jeton()); }
    }

    pub(super) fn dessiner_comptes(&mut self, c: &Canvas) {
        let w = self.w;
        let n = self.comptes.entrees.len();
        let hauteur = 66.0 + n as f32 * 90.0 + if n < MAX { 68.0 } else { 8.0 };
        self.sc_comptes.max = (hauteur + self.inset_top + self.inset_bottom - self.h).max(0.0);
        self.sc_comptes.clamp();
        let mut y = self.inset_top + 8.0 - self.sc_comptes.offset;
        self.icons.draw(c, "ArrowLargeLeftIcon", 14.0, y + 8.0, 24.0, self.theme.c("icon-default"));
        self.hits.push((Rect::from_xywh(0.0, y, 48.0, 44.0), Action::RetourComptes));
        ui::label_vc(c, &self.text, "Changer de compte", 54.0, y, 44.0, self.st(20.0, 700, "text-strong"), w - 64.0);
        y += 58.0;
        for i in 0..self.comptes.entrees.len() {
            let u = self.comptes.entrees[i].profil.clone();
            self.avatar(c, &u, 16.0, y + 8.0, 40.0, false);
            ui::label(c, &self.text, u.display_name(), 68.0, y + 4.0, self.st(16.0, 600, "text-strong"), w - 120.0);
            ui::label(c, &self.text, &u.username, 68.0, y + 27.0, self.st(14.0, 400, "text-muted"), w - 120.0);
            if Some(u.id) == self.comptes.actif {
                self.icons.draw(c, "CheckmarkLargeIcon", w - 40.0, y + 16.0, 24.0, self.theme.c("icon-feedback-positive"));
            }
            self.hits.push((Rect::from_xywh(0.0, y, w, 52.0), Action::Basculer(u.id)));
            y += 52.0;
            ui::label_vc(c, &self.text, "Se déconnecter", 68.0, y, 36.0, self.st(14.0, 500, "text-feedback-critical"), w - 84.0);
            self.hits.push((Rect::from_xywh(64.0, y, w - 80.0, 36.0), Action::Retirer(u.id)));
            y += 38.0;
        }
        if self.comptes.entrees.len() < MAX {
            self.button(c, Rect::from_xywh(16.0, y + 8.0, w - 32.0, 44.0), "Ajouter un compte",
                self.theme.c("background-brand"), Color::WHITE, Action::AjouterCompte);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migration_et_isolation_de_la_bascule() {
        let mut app = App::new(Config::local("localhost"), "midnight");
        let ancien = app.restaurer_comptes("ancien\n").unwrap();
        app.login_with_token(&ancien);
        app.store.me = Some(User { id: Id(1), ..Default::default() });
        app.memoriser_compte();
        app.comptes.sauver(&User { id: Id(2), ..Default::default() }, "deux".into());
        let fichier = String::from_utf8(app.fichier_comptes().unwrap()).unwrap();
        assert_eq!(app.restaurer_comptes(&fichier).as_deref(), Some("deux"));
        app.composer = "brouillon privé".into();
        app.store.ready = true;
        app.act(Action::Basculer(Id(1)));
        assert_eq!(app.store.token.as_deref(), Some("ancien"));
        assert!(app.composer.is_empty() && app.store.me.is_none() && !app.store.ready);
        app.act(Action::AjouterCompte);
        app.act(Action::BackFromLogin);
        assert!(app.screen == Screen::Comptes && app.store.token.is_some());
    }

    #[test]
    fn identifiant_vide() {
        let mut app = App::new(Config::local("localhost"), "midnight");
        app.login_id = "  ".into();
        app.act(Action::MotDePasseOublie);
        assert!(app.store.login_error.is_some() && !app.login_busy);
        assert_eq!(app.focus, Focus::LoginId);
    }

    #[test]
    fn ajout_limite_bascule_et_suppression() {
        let mut liste = Comptes::default();
        for n in 1..=5 { assert!(liste.sauver(&User { id: Id(n), ..Default::default() }, n.to_string())); }
        assert!(!liste.sauver(&User { id: Id(6), ..Default::default() }, "six".into()));
        assert!(liste.sauver(&User { id: Id(4), ..Default::default() }, "renouvelé".into()));
        assert_eq!(liste.choisir(Id(4)).as_deref(), Some("renouvelé"));
        assert!(liste.choisir(Id(6)).is_none());
        liste.retirer(Id(2));
        assert_eq!(liste.actif, Some(Id(4)));
        liste.retirer(Id(4));
        assert_eq!(liste.jeton().as_deref(), Some("1"));
        assert!(liste.choisir(Id(4)).is_none());
    }
}
