//! Notifications push (Android, UnifiedPush) : suivi du compte connecté pour inscrire l'appareil
//! auprès de l'instance, et page « Notifications » de l'onglet Vous (distributeur trouvé ou non,
//! autorisation Android). La plateforme lit les demandes par [`App::take_push_requests`] et renvoie
//! l'état par [`App::push_etat`] ; le reste (distributeur, clés, déchiffrement, affichage) est côté
//! Java (Push.java).
use super::*;
use super::settings::SA;
use skia_safe::Point;
use std::cell::RefCell;
use std::time::{Duration, Instant};

/// Demande à la plateforme.
#[derive(Clone, Debug, PartialEq)]
pub enum PushRequest {
    /// Compte connecté : inscrire cet appareil (instance, jeton).
    Activer { instance: String, jeton: String },
    /// Plus aucun compte : désinscription.
    Desactiver,
    /// Autorisation d'afficher des notifications (Android 13+) : la demander ou ouvrir les réglages.
    Permission,
    /// Rafraîchir l'état (page ouverte).
    Etat,
}

/// Actions de la page.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PA { Permission, Reessayer, Ntfy }

#[derive(Default)]
struct PushUi {
    /// La plateforme sait faire (Android).
    disponible: bool,
    /// Un état a été reçu depuis l'ouverture.
    recu: bool,
    distributeur: String,
    enregistre: bool,
    permission: bool,
    erreur: String,
    actif: Option<(String, String)>,
    dernier_etat: Option<Instant>,
    demandes: Vec<PushRequest>,
}

thread_local! { static PUSH: RefCell<PushUi> = RefCell::new(PushUi::default()); }

/// Page de téléchargement de ntfy (F-Droid : sans compte Google).
pub const NTFY_URL: &str = "https://f-droid.org/packages/io.heckel.ntfy/";

impl App {
    /// Appli passée en arrière-plan (ou revenue) : l'instance envoie alors les notifications push à
    /// cet appareil même si sa connexion temps réel reste ouverte.
    pub fn en_arriere_plan(&self, oui: bool) { self.cmd(Command::ArrierePlan(oui)); }

    /// La plateforme gère les notifications push (Android).
    pub fn push_enable(&mut self) { PUSH.with(|p| p.borrow_mut().disponible = true); }

    /// Demandes en attente ; suit le compte actif (connexion, changement, déconnexion).
    pub fn take_push_requests(&mut self) -> Vec<PushRequest> {
        let cible = if self.store.ready { self.store.token.clone().map(|t| (self.cfg.cdn.clone(), t)) } else { None };
        let aucun = self.store.token.is_none() && self.comptes.jeton().is_none();
        PUSH.with(|p| {
            let mut p = p.borrow_mut();
            if !p.disponible { return Vec::new(); }
            match cible {
                Some(c) if p.actif.as_ref() != Some(&c) => {
                    p.demandes.push(PushRequest::Activer { instance: c.0.clone(), jeton: c.1.clone() });
                    p.actif = Some(c);
                }
                None if aucun && p.actif.is_some() => {
                    p.actif = None;
                    p.demandes.push(PushRequest::Desactiver);
                }
                _ => {}
            }
            std::mem::take(&mut p.demandes)
        })
    }

    /// État envoyé par la plateforme : `{distributeur, enregistre, permission, erreur}`.
    pub fn push_etat(&mut self, json: &str) {
        let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
        PUSH.with(|p| {
            let mut p = p.borrow_mut();
            p.recu = true;
            p.distributeur = v["distributeur"].as_str().unwrap_or_default().to_string();
            p.enregistre = v["enregistre"].as_bool().unwrap_or(false);
            p.permission = v["permission"].as_bool().unwrap_or(true);
            p.erreur = v["erreur"].as_str().unwrap_or_default().to_string();
        });
    }

    pub(crate) fn push_act(&mut self, a: PA) {
        match a {
            PA::Permission => PUSH.with(|p| p.borrow_mut().demandes.push(PushRequest::Permission)),
            PA::Reessayer => PUSH.with(|p| {
                let mut p = p.borrow_mut();
                p.actif = None; // nouvelle inscription au prochain tour
                p.dernier_etat = None;
            }),
            PA::Ntfy => self.ct.open_url = Some(NTFY_URL.into()),
        }
    }

    pub(super) fn dessiner_notifications(&mut self, c: &Canvas, mut y: f32) -> f32 {
        let w = self.w;
        let (disponible, recu, distributeur, enregistre, permission, erreur) = PUSH.with(|p| {
            let mut p = p.borrow_mut();
            // page ouverte : état redemandé toutes les 2 s (à chaque image tant qu'elle s'anime)
            if p.disponible && p.dernier_etat.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
                p.dernier_etat = Some(Instant::now());
                p.demandes.push(PushRequest::Etat);
            }
            (p.disponible, p.recu, p.distributeur.clone(), p.enregistre, p.permission, p.erreur.clone())
        });
        let para = |this: &mut Self, c: &Canvas, y: f32, t: &str| -> f32 {
            let p = text::simple(&this.text, t, this.st(14.5, 400, "ig-soft").lh(19.5), w - 40.0, None, TextAlign::Left);
            p.paint(c, Point::new(20.0, y));
            y + p.height() + 16.0
        };
        y -= 8.0;
        if !disponible {
            return para(self, c, y, "Les notifications push ne sont disponibles que dans l'appli Android.");
        }
        y = para(self, c, y, "Fenix te prévient des nouveaux messages privés et des mentions même quand l'appli est fermée, sans passer par Google : les notifications transitent par une appli de distribution UnifiedPush installée sur ton téléphone, comme ntfy.");
        if !recu {
            ui::label_vc(c, &self.text, "Chargement…", 20.0, y, 40.0, self.st(15.0, 400, "ig-muted"), w - 40.0);
            return y + 56.0;
        }
        let etat = if distributeur.is_empty() { "Inactives".to_string() }
            else if !erreur.is_empty() { erreur.clone() }
            else if enregistre { "Actives".to_string() }
            else { "Inscription…".to_string() };
        let mut lignes = vec![
            ("BellIcon", "Notifications".to_string(), etat, Action::Settings(SA::Push(PA::Reessayer))),
            ("MobilePhoneIcon", "Distributeur".to_string(), if distributeur.is_empty() { "Aucun".to_string() } else { distributeur.clone() }, Action::Settings(SA::Push(PA::Reessayer))),
        ];
        if !permission { lignes.push(("BellSlashIcon", "Autoriser les notifications".to_string(), "Refusé".to_string(), Action::Settings(SA::Push(PA::Permission)))); }
        y = self.carte_reglages(c, y, Some("État"), lignes) + 16.0;
        if distributeur.is_empty() {
            y = para(self, c, y, "Aucun distributeur trouvé. Installe ntfy (depuis F-Droid, sans compte Google), ouvre-le une fois, puis reviens ici : Fenix s'y inscrira tout seul. Les autres distributeurs UnifiedPush fonctionnent aussi.");
            let r = Rect::from_xywh(16.0, y, w - 32.0, 44.0);
            self.bouton_primaire(c, r, "Installer ntfy", Some("DownloadIcon"), Action::Settings(SA::Push(PA::Ntfy)));
            y += 44.0 + 12.0;
            let r = Rect::from_xywh(16.0, y, w - 32.0, 44.0);
            self.bouton_secondaire(c, r, "Rechercher à nouveau", None, Action::Settings(SA::Push(PA::Reessayer)));
            y += 44.0 + 20.0;
        } else if !permission {
            y = para(self, c, y, "Android bloque l'affichage des notifications de Fenix : touche « Autoriser les notifications » pour l'accepter.");
        } else {
            y = para(self, c, y, "Les réglages de notification de chaque serveur et salon (tous les messages, mentions seulement, rien, mise en sourdine) s'appliquent aussi aux notifications push.");
        }
        y
    }
}
