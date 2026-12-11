//! Application : navigation, écrans, entrées. Tout est en dp ; la plateforme applique la densité.
use crate::{icons::Icons, markdown, text::{self, Style, Text}, theme::Theme, time::{self, Clock}, ui::{self, Scroll, Spring}};
use phx_core::{store::Store, Command, Config, Event, Handle};
use phx_model::*;
use skia_safe::{textlayout::{Paragraph, ParagraphBuilder, PlaceholderAlignment, PlaceholderStyle, TextAlign, TextBaseline}, Canvas, Color, Image, Rect};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc;

#[path = "accueil.rs"]
mod accueil;
#[path = "animations.rs"]
mod animations;
#[path = "gifv.rs"]
mod gifv;
#[path = "lottie.rs"]
mod lottie;
#[path = "comptes.rs"]
mod comptes;
#[path = "home.rs"]
mod home;
#[path = "slash.rs"]
mod slash;
#[path = "modale.rs"]
mod modale;
#[path = "chat.rs"]
mod chat;
#[path = "actions.rs"]
mod actions;
#[path = "picker.rs"]
mod picker;
#[path = "attach.rs"]
pub mod attach;
#[path = "galerie.rs"]
pub mod galerie;
#[path = "msgparts.rs"]
mod msgparts;
#[path = "friends.rs"]
mod friends;
#[path = "recherche.rs"]
mod recherche;
#[path = "geste.rs"]
mod geste;
#[path = "profile.rs"]
mod profile;
#[path = "moderation.rs"]
pub mod moderation;
#[path = "effet.rs"]
mod effet;
#[path = "plaques.rs"]
mod plaques;
#[path = "guild.rs"]
mod guild;
#[path = "membres.rs"]
mod membres;
#[path = "rail.rs"]
mod rail;
#[path = "favoris.rs"]
mod favoris;
#[path = "lent.rs"]
mod lent;
#[path = "requests.rs"]
mod requests;
#[path = "confidentialite.rs"]
mod confidentialite;
#[path = "applis.rs"]
mod applis;
#[path = "settings.rs"]
pub mod settings;
#[path = "notifs.rs"]
mod notifs;
#[path = "you.rs"]
mod you;
/// Médias : visionneuse plein écran, lecture audio/vidéo, enregistrer/partager (media.rs, viewer.rs).
#[path = "media.rs"]
pub mod media;
#[path = "viewer.rs"]
mod viewer;
#[path = "unread.rs"]
mod unread;
// épinglés et détails du salon, recherche, fils et forums, composants d'appli et sondages
#[path = "pins.rs"]
mod pins;
#[path = "search.rs"]
mod search;
#[path = "threads.rs"]
mod threads;
#[path = "components.rs"]
mod components;
#[path = "links.rs"]
mod links;
#[path = "tagapercu.rs"]
mod tagapercu;
#[path = "badges.rs"]
mod badges;
#[path = "creer.rs"]
mod creer;
#[path = "salons.rs"]
mod salons;
#[path = "profilsrv.rs"]
mod profilsrv;
#[path = "tiroirsrv.rs"]
mod tiroirsrv;
#[path = "medias.rs"]
mod medias;
#[path = "evenements.rs"]
mod evenements;
#[path = "nitro.rs"]
mod nitro;
#[path = "candidature.rs"]
mod candidature;
#[path = "zones.rs"]
mod zones;
#[path = "nouveau.rs"]
mod nouveau;
#[path = "tiroir.rs"]
mod tiroir;
#[path = "menus.rs"]
mod menus;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Input {
    Down { x: f32, y: f32 },
    Move { x: f32, y: f32 },
    Up { x: f32, y: f32 },
    Cancel,
    Wheel { dy: f32 },
    /// Pincement à deux doigts : centre (dp) et facteur depuis l'événement précédent.
    Pinch { cx: f32, cy: f32, scale: f32 },
    Backspace,
    Enter,
    Back,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen { Landing, Login, Inscription, Comptes, Main }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab { Servers, Messages, Notifications, You }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus { None, Composer, Insc, LoginInstance, LoginId, LoginPassword, Mfa, Search, AddFriend, AmisRecherche, CustomStatus, Compte(usize), ChatSearch, ShareSearch, QuickSearch, CreerNom, CreerLien, EvtNom, EvtDesc, EvtLieu, SalonNom, SalonSujet, CandChamp, MedQuestion, MedRep(usize), MedNom, MedMsg, MedFiltre, Modale(usize), DossierNom, ModoRaison, ModoPseudo, PsNick, PsBio, PsPronoms, MembresRecherche, NouveauMsg }

#[derive(Clone, Debug, PartialEq)]
enum Action {
    Maj,
    Mb(membres::MA),
    Slash(slash::Choix), Ignorer(Id, Id), IgnorerInteraction(String),
    OuvrirComptes, RetourComptes, AjouterCompte, Retirer(Id), Basculer(Id), MotDePasseOublie, GotoLogin, Login, BackFromLogin, Focus(Focus), CloseCrash, CopyCrash,
    SelectGuild(Id), SelectHome, OpenChannel(Id), CloseChat, ToggleCategory(Id),
    Tab(Tab), Send, React { ch: Id, msg: Id, emoji: String, me: bool }, RevealSpoiler(u64),
    Ux(actions::UxAction),
    Attach(attach::AttachAction),
    /// Écran Amis (friends.rs) et feuille de profil (profile.rs).
    Friends(friends::FA), Profile(profile::PA), YouTab(u8),
    /// Menu du serveur et liste des membres (guild.rs).
    Guild(guild::GA),
    /// Serveur virtuel Favoris (favoris.rs).
    Fav(favoris::FA),
    /// Demandes de messages et notifications par salon (requests.rs).
    Req(requests::RA),
    /// Statut et paramètres (settings.rs).
    Settings(settings::SA),
    Media(media::MA),
    /// Non-lus du chat (unread.rs).
    Unread(unread::UA),
    /// Épinglés, recherche, fils, sondages, composants (pins.rs).
    Ct(pins::CtAction),
    /// Aperçu d'invitation et écran Partager (links.rs).
    Liens(links::LA),
    /// Aperçu d'un tag de serveur (tagapercu.rs).
    Tag(tagapercu::TA),
    /// Écran et feuille des badges (badges.rs).
    Badges(badges::BA),
    /// Création d'un serveur (creer.rs).
    Creer(creer::CA),
    Salons(salons::SA),
    Accueil(accueil::AA),
    /// Actions de modérateur (moderation.rs).
    Modo(moderation::MoA),
    /// Profil par serveur (profilsrv.rs).
    Ps(profilsrv::PsA),
    /// Panneau « + », sondage, fil, applications et sondages du salon (medias.rs).
    Medias(medias::MA),
    /// Événements planifiés (evenements.rs).
    Evts(evenements::EA),
    /// Page Nitro (nitro.rs).
    Nitro(nitro::NA),
    /// Candidature d'adhésion (candidature.rs).
    Cand(candidature::CD),
    /// Menus contextuels des salons, MP et serveurs (menus.rs).
    Menus(menus::MeA),
    /// Recherche rapide (recherche.rs).
    Rech(recherche::RA),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ScrollTarget { Cartes, Comptes, Requests, None, Channels, Guilds, Chat, Dms, Emoji, Members, Notifs, You, Settings }

struct Pointer { sx: f32, sy: f32, x: f32, y: f32, moved: bool, target: ScrollTarget, t: std::time::Instant, samples: Vec<(f32, std::time::Instant)>, swipe_back: bool, swipe_open: bool, samples_x: Vec<(f32, std::time::Instant)>, inertie: bool, down: Option<Action> }

enum Img { Loading, Ready(Image), Failed }

pub struct App {
    pub maj: crate::maj::Maj,
    pub theme: Theme,
    text: Text,
    icons: Icons,
    pub store: Store,
    conf: confidentialite::ConfUi,
    applis: applis::ApplisUi,
    core: Option<Handle>,
    rx: Option<mpsc::Receiver<Event>>,
    cfg: Config,
    pub w: f32, pub h: f32, pub inset_top: f32, pub inset_bottom: f32, pub keyboard: f32,
    pub screen: Screen, pub tab: Tab,
    sel_guild: Option<Id>,
    sel_channel: HashMap<Id, Id>,
    pub chat: Option<Id>,
    chat_anim: Spring,
    /// Dernier salon ouvert, conservé après fermeture du chat pour le glissement de retour vers la gauche.
    dernier_chat: Option<Id>,
    landing_anim: Spring,
    collapsed: HashSet<Id>,
    /// Utilisateurs mentionnés inconnus vus au dessin, et ceux déjà demandés (une seule demande chacun).
    inconnus: std::cell::RefCell<HashSet<Id>>,
    inconnus_demandes: HashSet<Id>,
    pub composer: String,
    slash: slash::Slash,
    pub focus: Focus,
    pub login_id: String, pub login_pw: String,
    /// Adresse de l'instance Fenix saisie sur l'écran de connexion.
    pub instance: String,
    /// Instance à mémoriser par la plateforme (fichier du stockage privé), après un changement.
    pub instance_a_sauver: Option<String>,
    login_busy: bool,
    pub(crate) acc: accueil::Accueil,
    hits: zones::Zones<Action>,
    ptr: Option<Pointer>,
    sc_channels: Scroll, sc_guilds: Scroll, sc_chat: Scroll, sc_dms: Scroll,
    /// Rangée horizontale de cartes (activités / statuts) de l'accueil Messages : défilement et zone de la dernière image.
    sc_cartes: Scroll, cartes_zone: Option<Rect>,
    animations: animations::Animations,
    gifv: gifv::Gifvs,
    #[cfg(feature = "lottie")]
    lotties: lottie::Lotties,
    animation_visible: bool,
    /// Configs des effets de profil (une requête par session).
    effets: Option<Vec<ProfileEffectConfig>>,
    effets_demande: bool,
    effet_t0: Option<(Id, i64)>,
    effet_vu: u64,
    effet_image: u64,
    images: HashMap<String, Img>,
    layouts2: HashMap<(Id, u64, u32), chat::MsgLayout2>,
    revealed: HashSet<u64>,
    /// Messages d'arrivée auxquels j'ai déjà dit coucou (le bouton disparaît).
    pub(crate) coucou: HashSet<Id>,
    pub clock: Clock,
    nonce: u64,
    last_typing: std::time::Instant,
    pub frozen_time: Option<i64>,
    pub cursor_blink: bool,
    t0: std::time::Instant,
    preview_req: HashSet<Id>,
    pub font_scale: f32,
    /// Pixels par dp (tailles demandées au proxy média).
    pub density: f32,
    comptes: comptes::Comptes,
    sc_comptes: Scroll,
    pub comptes_modifies: bool,
    generation: u64,
    ajout_compte: bool,
    instructions_envoyees: bool,
    reseau: Option<(Option<std::sync::Arc<dyn phx_core::net::Transport>>, std::sync::Arc<dyn Fn() + Send + Sync>)>,
    mfa_ticket: Option<String>, mfa_code: String,
    /// Captcha à afficher par la plateforme (sitekey, rqdata) ; la réponse revient par `captcha_result`.
    pub captcha_request: Option<(String, Option<String>)>,
    captcha_retry: Option<(Box<Command>, Option<String>)>,
    /// Salons consultés, du plus récent au plus ancien (messages gardés dans le cache local).
    recent: Vec<Id>,
    subscribed: HashSet<Id>,
    /// Rapport d'incident à afficher (lancement précédent ou erreur d'affichage).
    pub crash_report: Option<String>,
    /// Texte à copier dans le presse-papiers (traité par la plateforme).
    pub copy_request: Option<String>,
    /// Texte à partager via la feuille de partage système (lien d'invitation).
    pub share_request: Option<String>,
    /// Mode lent : comptes à rebours par salon (lent.rs).
    lent: lent::LentUi,
    crash_copied: bool,
    opened_tracked: bool,
    last_ack: HashMap<Id, std::time::Instant>,
    ack_attente: Option<std::time::Instant>,
    pub effacer_cache: bool,
    ux: actions::Ux,
    /// Pièces jointes (panneau d'ajout, vignettes, envois en cours) : voir attach.rs.
    attach: attach::Attach,
    gal: galerie::Galerie,
    friends: friends::Friends,
    rech: recherche::Rech,
    profile: profile::Profile,
    gui: guild::GuildUi,
    fav: favoris::FavUi,
    req: requests::ReqUi,
    set: settings::SettingsUi,
    notifs: notifs::Notifs,
    you: you::You,
    media: media::Media,
    unread: unread::Unread,
    ct: pins::Contenu,
    liens: links::Liens,
    tagap: tagapercu::TagApercu,
    tagap_touch: Option<friends::Touch>,
    bdg: badges::Badges,
    bdg_touch: Option<friends::Touch>,
    creer: creer::Creer,
    salons: salons::Salons,
    modo: moderation::Modo,
    ps: profilsrv::ProfilSrv,
    medias: medias::Medias,
    evts: evenements::Evts,
    nitro: nitro::Nitro,
    cand: candidature::Cand,
    /// Feuilles du bas : geste commun (tiroir.rs) et menus contextuels (menus.rs).
    tir: tiroir::Tiroir,
    menus: menus::Menus,
}

const RAIL_W: f32 = 72.0;
const TABBAR_H: f32 = 56.0;
const HEADER_H: f32 = 56.0;

impl App {
    pub fn new(cfg: Config, theme: &'static str) -> App {
        App {
            maj: Default::default(), theme: Theme::load(theme), text: Text::new(), icons: Icons::load(), store: Store::default(), conf: Default::default(), applis: Default::default(), core: None, rx: None, cfg,
            w: 411.0, h: 914.0, inset_top: 24.0, inset_bottom: 0.0, keyboard: 0.0,
            screen: Screen::Landing, tab: Tab::Servers, sel_guild: None, sel_channel: HashMap::new(), chat: None,
            chat_anim: Spring::new(0.0), dernier_chat: None, landing_anim: Spring::new(1.0), collapsed: HashSet::new(), inconnus: Default::default(), inconnus_demandes: HashSet::new(),
            composer: String::new(), slash: Default::default(), focus: Focus::None, login_id: String::new(), login_pw: String::new(), instance: String::new(), instance_a_sauver: None, login_busy: false, acc: Default::default(),
            hits: zones::Zones::new(), ptr: None, sc_channels: Scroll::default(), sc_guilds: Scroll::default(), sc_chat: Scroll::default(), sc_dms: Scroll::default(), sc_cartes: Scroll::default(), cartes_zone: None,
            animations: Default::default(), gifv: Default::default(), #[cfg(feature = "lottie")] lotties: Default::default(), animation_visible: false, effets: None, effets_demande: false, effet_t0: None, effet_vu: 0, effet_image: 0, images: HashMap::new(), layouts2: HashMap::new(), revealed: HashSet::new(), coucou: HashSet::new(),
            clock: Clock { now: time::now_ms(), fixed_offset: None }, nonce: 0, last_typing: std::time::Instant::now(),
            frozen_time: None, cursor_blink: true, t0: std::time::Instant::now(), preview_req: HashSet::new(), font_scale: 1.0, density: 3.0, comptes: Default::default(), sc_comptes: Default::default(), comptes_modifies: false, generation: 0, ajout_compte: false, instructions_envoyees: false, reseau: None, mfa_ticket: None, mfa_code: String::new(), captcha_request: None, captcha_retry: None, recent: vec![], subscribed: HashSet::new(), crash_report: None, copy_request: None, share_request: None, lent: Default::default(), crash_copied: false, opened_tracked: false, last_ack: HashMap::new(), ack_attente: None, effacer_cache: false, ux: actions::Ux::default(),
            attach: Default::default(), gal: Default::default(), friends: Default::default(), rech: Default::default(), profile: Default::default(), modo: Default::default(), ps: Default::default(), gui: Default::default(), fav: Default::default(), set: Default::default(), notifs: Default::default(), you: Default::default(), media: Default::default(), unread: Default::default(), ct: Default::default(), liens: Default::default(), tagap: Default::default(), tagap_touch: None, bdg: Default::default(), bdg_touch: None, creer: Default::default(), salons: Default::default(), medias: Default::default(), evts: Default::default(), cand: Default::default(), req: Default::default(), tir: Default::default(), menus: Default::default(), nitro: Default::default(),
        }
    }

    /// Télémétrie (événements dont le nom existe dans le client officiel ; ignorée hors mode Discord).
    pub fn track(&self, event: &str, props: serde_json::Value) { if self.cfg.official { self.cmd(Command::Track { event: event.into(), props }); } }

    /// Accusé de lecture du salon affiché quand on est en bas (comme le client officiel), au plus toutes les 3 s
    /// par salon. Accuse le dernier message connu du salon (`last_message_id`, qui peut être absent de la liste :
    /// message supprimé, bloqué, début de fil), sinon le salon resterait non lu. Accusé différé : `ack_attente`
    /// (la boucle Android se réveille à l'échéance via `prochain_reveil`).
    fn auto_ack(&mut self) {
        self.ack_attente = None;
        if self.cfg.read_only || !self.store.ready || self.chat_anim.target < 1.0 { return; }
        let Some(ch) = self.chat else { return };
        if self.ux.no_ack == Some(ch) { return; }
        // en bas du salon seulement, et liste à jour (pas une liste chargée autour d'un ancien message)
        if self.sc_chat.offset > 48.0 { return; }
        let Some(liste) = self.store.messages.get(&ch).filter(|m| m.loaded && !m.detached) else { return };
        let dernier_liste = liste.list.iter().rev()
            .find(|m| !m.nonce.as_ref().and_then(|n| n.as_str()).map(|n| self.store.pending.contains_key(n)).unwrap_or(false)).map(|m| m.id);
        let dernier_salon = self.store.channel(ch).and_then(|c| c.last_message_id);
        let Some(last) = dernier_liste.max(dernier_salon) else { return };
        if self.store.last_read.get(&ch).map(|r| *r >= last).unwrap_or(false) && self.store.mentions.get(&ch).copied().unwrap_or(0) == 0 { return; }
        if let Some(t) = self.last_ack.get(&ch) {
            if t.elapsed().as_secs_f32() < 3.0 { self.ack_attente = Some(*t + std::time::Duration::from_secs(3)); return; }
        }
        self.last_ack.insert(ch, std::time::Instant::now());
        self.store.last_read.insert(ch, last);
        self.store.mentions.insert(ch, 0);
        self.cmd(Command::Ack { channel: ch, message: last });
    }

    /// Délai avant le prochain travail différé (accusé de lecture en attente) ; None : rien en attente.
    pub fn prochain_reveil(&self) -> Option<std::time::Duration> {
        self.ack_attente.map(|t| t.saturating_duration_since(std::time::Instant::now()))
    }

    /// Outil de test : reprend les images décodées d'une autre instance.
    pub fn share_images_from(&mut self, o: &mut App) { self.images = std::mem::take(&mut o.images); self.animations = std::mem::take(&mut o.animations); }

    /// Cache local : état + messages récents, en JSON.
    pub fn cache_bytes(&self) -> Option<Vec<u8>> {
        if !self.store.ready { return None; }
        let mut snap = self.store.snapshot(&self.recent);
        snap.messages.retain(|(_, l)| !l.is_empty());
        serde_json::to_vec(&(snap, &self.recent, self.prefs())).ok()
    }
    /// Restaure le cache : l'accueil s'affiche aussitôt, la gateway mettra à jour.
    pub fn load_cache(&mut self, b: &[u8]) -> bool {
        let (snap, recent, prefs) = match serde_json::from_slice::<(phx_core::store::Snapshot, Vec<Id>, settings::Prefs)>(b) {
            Ok((s, r, p)) => (s, r, Some(p)),
            Err(_) => match serde_json::from_slice::<(phx_core::store::Snapshot, Vec<Id>)>(b) { Ok((s, r)) => (s, r, None), Err(_) => return false },
        };
        if let Some(id) = self.compte_actif() {
            if snap.me.as_ref().map(|u| u.id.0) != Some(id) { return false; }
        }
        if let Some(p) = prefs { self.apply_prefs(&p); }
        if !self.store.restore(snap) { return false; }
        self.recent = recent;
        self.screen = Screen::Main;
        self.tab = Tab::Messages;
        true
    }

    /// Réponse au captcha (None ou vide : annulé).
    pub fn captcha_result(&mut self, key: Option<String>) {
        let Some((retry, rqtoken)) = self.captcha_retry.take() else { return };
        match key.filter(|k| !k.is_empty()) {
            Some(key) => {
                if matches!(*retry, Command::JoinInvite { .. }) { self.liens_captcha(false); }
                self.cmd(Command::WithCaptcha { key, rqtoken, inner: retry });
            }
            None => {
                self.login_busy = false;
                match *retry {
                    Command::SendMessage { nonce, .. } => self.store.apply(Event::SendFailed { nonce }),
                    Command::SendFiles { nonce, .. } => self.store.apply(Event::SendError { nonce, error: "Vérification annulée.".into() }),
                    Command::JoinInvite { .. } => self.liens_join_failed("Vérification annulée."),
                    Command::CreateGuild { .. } => self.creer_echec("Vérification annulée."),
                    _ => self.store.login_error = Some("Vérification annulée.".into()),
                }
            }
        }
    }

    /// Démarre le cœur réseau ; `wake` réveille la boucle de rendu.
    pub fn connect(&mut self, wake: impl Fn() + Send + Sync + 'static) { self.connect_with(None, wake) }
    /// Variante avec la pile réseau de la plateforme (OkHttp sur Android en mode Discord).
    pub fn connect_with(&mut self, transport: Option<std::sync::Arc<dyn phx_core::net::Transport>>, wake: impl Fn() + Send + Sync + 'static) {
        self.demarrer_reseau(transport, std::sync::Arc::new(wake));
    }
    fn demarrer_reseau(&mut self, transport: Option<std::sync::Arc<dyn phx_core::net::Transport>>, wake: std::sync::Arc<dyn Fn() + Send + Sync>) {
        let (tx, rx) = mpsc::channel();
        self.reseau = Some((transport.clone(), wake.clone()));
        self.core = Some(phx_core::start_with(self.cfg.clone(), transport, tx, move || wake()));
        self.rx = Some(rx);
    }
    /// Bascule sur l'instance saisie si elle a changé : nouvelle configuration et nouvelle pile réseau.
    fn appliquer_instance(&mut self) {
        if self.instance.trim().is_empty() { return; }
        let base = phx_core::fenix_base(&self.instance);
        let mut cfg = Config::fenix(&base);
        if cfg.api == self.cfg.api { return; }
        cfg.cache_dir = self.cfg.cache_dir.clone();
        self.cfg = cfg;
        self.instance = base.clone();
        self.instance_a_sauver = Some(base);
        if let Some((t, w)) = self.reseau.clone() { self.demarrer_reseau(t, w); }
    }
    /// Instance de la configuration courante (adresse sans `/api/v9`).
    pub fn instance_courante(&self) -> String { self.cfg.api.trim_end_matches("/api/v9").to_string() }
    /// Retour au premier plan : vérifie que la gateway est vivante (sinon reprise immédiate).
    pub fn au_premier_plan(&self) { self.cmd(Command::Reveil); }
    /// Mentions d'utilisateurs inconnus dans le salon ouvert : une requête op 8 par lot (serveur seulement ;
    /// en MP, l'officiel n'a pas plus d'informations et affiche aussi « utilisateur inconnu »).
    fn demander_inconnus(&mut self) {
        let ids: Vec<Id> = self.inconnus.borrow_mut().drain().filter(|i| !self.store.users.contains_key(i) && !self.inconnus_demandes.contains(i)).collect();
        if ids.is_empty() { return; }
        let Some(g) = self.chat.and_then(|c| self.store.channel(c)).and_then(|c| c.guild_id) else { return };
        self.inconnus_demandes.extend(ids.iter().copied());
        self.cmd(Command::DemanderMembres { guild: g, ids });
    }
    fn cmd(&self, c: Command) { if let Some(h) = &self.core { h.send(c); } }

    pub fn login_with_token(&mut self, token: &str) {
        self.store.token = Some(token.into());
        self.cmd(Command::Connect { token: token.into() });
        self.screen = Screen::Main;
    }

    /// Traite les événements réseau en attente. Renvoie vrai si l'état a changé.
    pub fn pump(&mut self) -> bool {
        let mut evs = vec![];
        if let Some(rx) = &self.rx { while let Ok(e) = rx.try_recv() { evs.push(e); } }
        let changed = !evs.is_empty();
        let generation = self.generation;
        for e in evs { self.handle_event(e); if generation != self.generation { break; } }
        self.attach_tick();
        self.modale_sync();
        self.auto_ack();
        changed || !self.store.slowed.is_empty()
    }

    /// Mode test : applique un événement directement (captures déterministes).
    pub fn handle_event(&mut self, e: Event) {
        if let Event::Disconnected(m) = &e {
            if m.contains("4004") {
                if let Some(id) = self.comptes.actif {
                    if self.store.token == self.comptes.jeton() { self.retirer_compte(id); }
                    else { self.nouvelle_session(self.comptes.jeton()); }
                    if self.store.token.is_some() { return; }
                } else { self.nouvelle_session(None); }
                self.comptes_modifies = true; self.effacer_cache = true; self.screen = Screen::Login; self.focus = Focus::LoginPassword;
                self.store.login_error = Some("Session refusée par Discord, reconnecte-toi.".into());
            }
        }
        match e {
            #[cfg(feature = "lottie")]
            Event::Image { ref url, ref bytes } if lottie::est_lottie(url) => { self.lotties.ajouter(url, bytes.as_deref()); }
            Event::Image { url, bytes } => {
                // décodage plafonné à 1600 px : une photo de 4000 px ne doit pas saturer la mémoire graphique
                let img = bytes.and_then(|b| {
                    let data = skia_safe::Data::new_copy(&b);
                    for ancienne in self.animations.ajouter(&url, data.clone()) { self.images.remove(&ancienne); }
                    Image::from_encoded(data)
                }).map(|i| {
                    let m = i.width().max(i.height());
                    if m <= 1600 { return i; }
                    let s = 1600.0 / m as f32;
                    let (w, h) = (((i.width() as f32 * s) as i32).max(1), ((i.height() as f32 * s) as i32).max(1));
                    match skia_safe::surfaces::raster_n32_premul((w, h)) {
                        Some(mut surf) => {
                            surf.canvas().draw_image_rect_with_sampling_options(&i, None, Rect::from_wh(w as f32, h as f32),
                                skia_safe::SamplingOptions::new(skia_safe::FilterMode::Linear, skia_safe::MipmapMode::None), &skia_safe::Paint::default());
                            surf.image_snapshot()
                        }
                        None => i,
                    }
                });
                if img.is_none() {
                    // journal sans la requête (paramètres signés ex/is/hm)
                    eprintln!("image illisible : {}", url.split('?').next().unwrap_or(""));
                }
                self.images.insert(url, img.map(Img::Ready).unwrap_or(Img::Failed));
            }
            Event::LoginOk { ref token } => {
                let t = token.clone();
                if self.ajout_compte { self.nouvelle_session(Some(t)); } else { self.login_with_token(&t); }
                self.login_busy = false;
                self.mfa_ticket = None; self.mfa_code.clear(); self.login_pw.clear();
                self.focus = Focus::None;
            }
            Event::MeUpdated(_) => { self.avatar_enregistre(); self.store.apply(e); self.memoriser_compte(); self.reponse_compte(None); }
            Event::PasswordRequired => self.compte_password_required(),
            Event::IndexCommandes { guild, index } => { self.slash.index.insert(guild, index.unwrap_or(serde_json::Value::Bool(false))); }
            Event::ProfilEnregistre => self.profil_enregistre(),
            Event::MembreModifie { guild, result } => self.ps_event(guild, result),
            Event::AccountError(message) => self.reponse_compte(Some(message)),
            Event::JetonRenouvele(token) => { self.store.token = Some(token); self.memoriser_compte(); }
            Event::InstructionsEnvoyees => { self.login_busy = false; self.instructions_envoyees = true; self.store.login_error = None; }
            Event::LoginError(_) => { self.login_busy = false; self.store.apply(e); }
            Event::CaptchaRequired { sitekey, rqdata, rqtoken, retry } => {
                self.captcha_request = Some((sitekey, rqdata));
                if matches!(*retry, Command::JoinInvite { .. }) { self.liens_captcha(true); }
                self.captcha_retry = Some((retry, rqtoken));
            }
            Event::Media { url, path } => self.media_event(url, path),
            Event::ProfileEffects(l) => { match l { Some(l) => self.effets = Some(l), None => self.effets_demande = false } }
            Event::Profile { .. } | Event::FriendRequest { .. } | Event::DmOpened(_) => self.social_event(e),
            Event::Invite(r) => self.guild_event_invite(r),
            Event::InvitePreview { .. } | Event::InviteJoined { .. } | Event::InviteForm { .. } => self.liens_event(e),
            Event::GuildProfile { .. } => self.tag_event(e),
            Event::Verification { .. } | Event::JoinRequestSent { .. } | Event::JoinRequestWithdrawn { .. } => self.cand_event(e),
            Event::GuildCreated(r) => self.creer_event(r),
            Event::Salon { guild, genre, resultat } => self.salons_event(guild, &genre, resultat),
            Event::PollSent(r) => self.medias_event_sondage(r),
            Event::ThreadCreated(r) => self.medias_event_fil(r),
            Event::EventCreated(r) => self.evts_event(r),
            Event::Moderation { guild, user, genre, resultat } => self.modo_event(guild, user, &genre, resultat),
            Event::Mentions(l) => self.notifs_event(l),
            Event::Picker { key, data } => self.picker_event(key, data),
            Event::Sessions(r) => self.sessions_event(r),
            Event::Settings(b) => self.conf_settings_event(b),
            Event::SettingsError(m) => self.conf_error_event(m),
            Event::EcritureEchouee { message, applis, consents, flags } => self.conf_echec_event(message, applis, consents, flags),
            Event::Consents(r) => self.conf_consents_event(r),
            Event::Connexions(r) => self.applis_connexions_event(r),
            Event::AppsAutorisees(r) => self.applis_apps_event(r),
            Event::Dispatch { ref t, ref d } => { self.guild_event(t, d); self.store.apply(e); }
            Event::MfaRequired { ticket } => { self.login_busy = false; self.mfa_ticket = Some(ticket); self.mfa_code.clear(); self.focus = Focus::Mfa; }
            Event::Ready(_) => {
                self.store.apply(e);
                self.memoriser_compte();
                if !self.opened_tracked { self.opened_tracked = true; self.track("app_opened", serde_json::json!({ "opened_from": "launcher", "load_id": phx_core::ident::uuid() })); }
                if !self.ajout_compte && self.screen != Screen::Comptes { self.screen = Screen::Main; }
                // salon ouvert pendant la coupure : recharge les derniers messages
                if let Some(c) = self.chat { if !self.store.messages.get(&c).map(|m| m.loading).unwrap_or(false) { self.store.messages.entry(c).or_default().loading = true; self.cmd(Command::FetchMessages { channel: c, before: None }); } }
            }
            e => self.store.apply(e),
        }
    }

    fn image(&mut self, url: &str) -> Option<Image> {
        match self.images.get(url) {
            Some(Img::Ready(i)) => Some(i.clone()),
            Some(_) => None,
            None => { self.images.insert(url.into(), Img::Loading); self.cmd(Command::FetchImage { url: url.into() }); None }
        }
    }
    /// Dessine un Lottie (demande le JSON au besoin) et réclame un redessin tant qu'il s'anime.
    #[cfg(feature = "lottie")]
    fn lottie_visible(&mut self, c: &Canvas, r: Rect, url: &str) -> lottie::Rendu {
        use skia_safe::QuickReject;
        if c.quick_reject(&r) { return lottie::Rendu::Charge; }
        if !self.lotties.connue(url) { self.lotties.attendre(url); self.cmd(Command::FetchImage { url: url.into() }); }
        let anime = self.set.lecture_auto;
        let res = self.lotties.dessiner(c, r, url, anime);
        if res == lottie::Rendu::Dessine && anime && self.lotties.duree(url).unwrap_or(0.0) > 0.0 { self.animation_visible = true; }
        res
    }
    fn image_visible(&mut self, c: &Canvas, r: Rect, url: &str) -> Option<Image> {
        use skia_safe::QuickReject;
        if c.quick_reject(&r) { return None; }
        if self.set.lecture_auto {
            if let Some(image) = self.animations.visible(url) {
                self.animation_visible = true;
                return Some(image);
            }
        }
        self.image(url)
    }
    fn avatar_url(&self, u: &User) -> String {
        match &u.avatar { Some(h) => format!("{}/avatars/{}/{}.{}?size=128", self.cfg.cdn, u.id.0, h, if h.starts_with("a_") && self.set.lecture_auto { "gif" } else { "png" }), None => format!("{}/embed/avatars/{}.png", self.cfg.cdn, u.default_avatar_index()) }
    }

    pub fn wants_keyboard(&self) -> bool { self.focus != Focus::None }

    fn st(&self, size: f32, weight: i32, token: &str) -> Style { Style::new(size, weight, self.theme.c(token)) }

    // ------------------------------------------------------------------ entrées

    pub fn input(&mut self, i: Input) {
        if self.rail_input(i) { return; }
        if self.tiroir_input(i) { return; }
        if self.media_input(i) { return; }
        if self.gal_input(i) { return; }
        if self.slash_input(i) { return; }
        if self.badges_input(i) { return; }
        if self.tag_input(i) { return; }
        if self.liens_input(i) { return; }
        if self.cand_input(i) { return; }
        if self.nitro_input(i) { return; }
        if self.evts_input(i) { return; }
        if self.medias_input(i) { return; }
        if self.salons_input(i) { return; }
        if self.creer_input(i) { return; }
        if self.modo_input(i) { return; }
        if self.ps_input(i) { return; }
        if self.rech_input(i) { return; }
        if self.social_input(i) { return; }
        if self.ct_input(i) { return; }
        match i {
            Input::Down { x, y } => {
                let target = self.scroll_target_at(x, y);
                self.ux.long_fired = false;
                // défilement inertiel en cours : ce toucher ne fait que l'arrêter (comme Android)
                let inertie = match target {
                    ScrollTarget::Chat => self.sc_chat.vel.abs(), ScrollTarget::Channels => self.sc_channels.vel.abs(), ScrollTarget::Guilds => self.sc_guilds.vel.abs(),
                    ScrollTarget::Dms => self.sc_dms.vel.abs(), ScrollTarget::Emoji => self.ux.picker_scroll.vel.abs(), ScrollTarget::Settings => self.set.scroll.vel.abs(),
                    ScrollTarget::You => self.you.scroll.vel.abs(), ScrollTarget::Notifs => self.notifs.scroll.vel.abs(), ScrollTarget::Requests => self.req.scroll.vel.abs(),
                    ScrollTarget::Members => self.gui.members_scroll.vel.abs(), ScrollTarget::Comptes => self.sc_comptes.vel.abs(), ScrollTarget::Cartes => self.sc_cartes.vel.abs(), ScrollTarget::None => 0.0,
                } > 40.0;
                if target == ScrollTarget::Cartes { self.sc_cartes.dragging = true; self.sc_cartes.vel = 0.0; }
                if target == ScrollTarget::Emoji { self.ux.picker_scroll.dragging = true; self.ux.picker_scroll.vel = 0.0; }
                if target == ScrollTarget::Settings { self.set.scroll.dragging = true; self.set.scroll.vel = 0.0; }
                if target == ScrollTarget::You { self.you.scroll.dragging = true; self.you.scroll.vel = 0.0; }
                if target == ScrollTarget::Notifs { self.notifs.scroll.dragging = true; self.notifs.scroll.vel = 0.0; }
                if target == ScrollTarget::Requests { self.req.scroll.dragging = true; self.req.scroll.vel = 0.0; }
                if target == ScrollTarget::Members { self.gui.members_scroll.dragging = true; self.gui.members_scroll.vel = 0.0; }
                let now = std::time::Instant::now();
                match target { ScrollTarget::Chat => { self.sc_chat.dragging = true; self.sc_chat.vel = 0.0 } ScrollTarget::Channels => { self.sc_channels.dragging = true; self.sc_channels.vel = 0.0 }
                    ScrollTarget::Guilds => { self.sc_guilds.dragging = true; self.sc_guilds.vel = 0.0 } ScrollTarget::Dms => { self.sc_dms.dragging = true; self.sc_dms.vel = 0.0 } _ => {} }
                self.ptr = Some(Pointer { sx: x, sy: y, x, y, moved: false, target, t: now, samples: vec![(y, now)], swipe_back: false, swipe_open: false, samples_x: vec![(x, now)], inertie, down: self.hits.trouver(x, y).map(|h| h.1.clone()) });
            }
            Input::Move { x, y } => {
                let overlay = self.ux_open();
                let Some(p) = self.ptr.as_mut() else { return };
                let (dx, dy) = (x - p.x, y - p.y);
                if !p.moved && ((x - p.sx).abs() > 8.0 || (y - p.sy).abs() > 8.0) {
                    p.moved = true;
                    // geste horizontal depuis le chat : retour vers la liste
                    if self.chat.is_some() && !overlay && geste::horizontal(x - p.sx, y - p.sy) && x > p.sx { p.swipe_back = true; }
                    // geste horizontal vers la gauche depuis une liste : retour dans le dernier salon
                    else if self.chat.is_none() && !overlay && geste::horizontal(x - p.sx, y - p.sy) && x < p.sx
                        && matches!(p.target, ScrollTarget::Channels | ScrollTarget::Dms | ScrollTarget::Guilds)
                        && self.dernier_chat.map_or(false, |c| self.store.channel(c).is_some()) {
                        p.swipe_open = true;
                        self.chat = self.dernier_chat;
                    }
                }
                p.x = x; p.y = y;
                let now = std::time::Instant::now();
                p.samples.push((y, now)); if p.samples.len() > 6 { p.samples.remove(0); }
                p.samples_x.push((x, now)); if p.samples_x.len() > 6 { p.samples_x.remove(0); }
                if p.swipe_open {
                    let v = geste::progression_ouverture(p.sx - x, self.w);
                    self.chat = self.dernier_chat;
                    self.chat_anim.value = v; self.chat_anim.target = v; self.chat_anim.vel = 0.0;
                    return;
                }
                if p.swipe_back {
                    let v = 1.0 - ((x - p.sx) / self.w).clamp(0.0, 1.0);
                    self.chat_anim.value = v; self.chat_anim.target = v; self.chat_anim.vel = 0.0;
                    return;
                }
                if !p.moved { return; }
                match p.target {
                    ScrollTarget::Cartes => { self.sc_cartes.drag(-dx); self.sc_cartes.clamp(); }
                    ScrollTarget::Comptes => { self.sc_comptes.drag(-dy); self.sc_comptes.clamp(); }
                    ScrollTarget::Chat => self.sc_chat.drag(dy),
                    ScrollTarget::Channels => self.sc_channels.drag(-dy),
                    ScrollTarget::Guilds => self.sc_guilds.drag(-dy),
                    ScrollTarget::Dms => self.sc_dms.drag(-dy),
                    ScrollTarget::Emoji => self.ux.picker_scroll.drag(-dy),
                    ScrollTarget::Members => self.gui.members_scroll.drag(-dy),
                    ScrollTarget::Requests => self.req.scroll.drag(-dy),
                    ScrollTarget::Notifs => self.notifs.scroll.drag(-dy),
                    ScrollTarget::You => self.you.scroll.drag(-dy),
                    ScrollTarget::Settings => self.set.scroll.drag(-dy),
                    ScrollTarget::None => { let _ = dx; }
                }
            }
            Input::Up { x, y } => {
                let Some(p) = self.ptr.take() else { return };
                let vel = if p.samples.len() >= 2 {
                    let (a, b) = (p.samples[0], *p.samples.last().unwrap());
                    let dt = b.1.duration_since(a.1).as_secs_f32().max(0.008);
                    (b.0 - a.0) / dt
                } else { 0.0 };
                for s in [&mut self.sc_chat, &mut self.sc_channels, &mut self.sc_guilds, &mut self.sc_dms, &mut self.ux.picker_scroll, &mut self.gui.members_scroll, &mut self.req.scroll, &mut self.notifs.scroll, &mut self.you.scroll, &mut self.set.scroll, &mut self.sc_cartes] { s.dragging = false; }
                // appui long déjà traité (feuille d'actions ouverte)
                if std::mem::take(&mut self.ux.long_fired) { return; }
                let vx = if p.samples_x.len() >= 2 {
                    let (a, b) = (p.samples_x[0], *p.samples_x.last().unwrap());
                    (b.0 - a.0) / b.1.duration_since(a.1).as_secs_f32().max(0.008)
                } else { 0.0 };
                if p.swipe_back {
                    if geste::ferme(1.0 - self.chat_anim.value, vx, self.w) { self.close_chat(); } else { self.chat_anim.target = 1.0; }
                    return;
                }
                if p.swipe_open {
                    if geste::ouvre(p.sx - p.x, -vx, self.w) {
                        if let Some(c) = self.dernier_chat { self.open_channel(c); }
                    } else { self.chat_anim.target = 0.0; }
                    return;
                }
                if p.moved {
                    let v = vel.clamp(-8000.0, 8000.0);
                    match p.target { ScrollTarget::Chat => self.sc_chat.vel = v, ScrollTarget::Channels => self.sc_channels.vel = -v,
                        ScrollTarget::Guilds => self.sc_guilds.vel = -v, ScrollTarget::Dms => self.sc_dms.vel = -v, ScrollTarget::Emoji => self.ux.picker_scroll.vel = -v, ScrollTarget::Members => self.gui.members_scroll.vel = -v, ScrollTarget::Requests => self.req.scroll.vel = -v, ScrollTarget::Settings => self.set.scroll.vel = -v, ScrollTarget::Notifs => self.notifs.scroll.vel = -v, ScrollTarget::You => self.you.scroll.vel = -v, _ => {} }
                    return;
                }
                let _ = p.t;
                let cible = self.hits.trouver(x, y).map(|h| h.1.clone());
                // l'écran a changé entre le doigt posé et levé : le toucher est annulé
                if p.inertie || cible != p.down { return; }
                if let Some(a) = cible {
                    self.act(a);
                } else if self.focus != Focus::None { self.focus = Focus::None; }
            }
            Input::Cancel => { self.set.scroll.dragging = false; self.ptr = None; self.ux.long_fired = false; for s in [&mut self.sc_chat, &mut self.sc_channels, &mut self.sc_guilds, &mut self.sc_dms, &mut self.ux.picker_scroll] { s.dragging = false; } }
            Input::Wheel { dy } => {
                if matches!(self.gui.sheet, Some((_, guild::Sheet::Main))) { let m = &mut self.gui.members_scroll; m.offset = (m.offset + dy).clamp(0.0, m.max); return; }
                if self.menus_actif() { self.menus.sc.offset = (self.menus.sc.offset + dy).clamp(0.0, self.menus.sc.max); return; }
                let (x, y) = (self.w / 2.0, self.h / 2.0);
                match self.scroll_target_at(x, y) { ScrollTarget::Chat => { self.sc_chat.offset -= dy; self.sc_chat.clamp() }
                    ScrollTarget::Comptes => { self.sc_comptes.offset += dy; self.sc_comptes.clamp(); }
                    ScrollTarget::Settings => { self.set.scroll.offset += dy; self.set.scroll.clamp() }
                    ScrollTarget::You => { self.you.scroll.offset += dy; self.you.scroll.clamp() }
                    ScrollTarget::Notifs => { self.notifs.scroll.offset += dy; self.notifs.scroll.clamp() }
                    ScrollTarget::Dms => { self.sc_dms.offset += dy; self.sc_dms.clamp() }
                    ScrollTarget::Channels => { self.sc_channels.offset += dy; self.sc_channels.clamp() } _ => {} }
            }
            Input::Backspace => { if let Some(s) = self.focused_text() { s.pop(); } }
            Input::Enter => match self.focus { Focus::Compte(i) => self.valider_champ_compte(i), Focus::Composer => self.act(Action::Send), Focus::Modale(i) => self.modale_enter(i), Focus::DossierNom => self.focus = Focus::None, Focus::MembresRecherche => self.mb_act(membres::MA::Chercher), Focus::PsNick | Focus::PsPronoms => self.focus = Focus::None, Focus::PsBio => { if let Some(t) = self.ps_texte_mut() { t.push('\n'); } self.ps_limiter(); }, Focus::ModoRaison | Focus::ModoPseudo => self.modo_enter(), Focus::Insc => self.act(Action::Accueil(accueil::AA::Suivant)), Focus::LoginInstance => self.focus = Focus::LoginId, Focus::LoginId => self.focus = Focus::LoginPassword, Focus::LoginPassword | Focus::Mfa => self.act(Action::Login), Focus::Search | Focus::AmisRecherche | Focus::NouveauMsg => self.focus = Focus::None, Focus::AddFriend => self.act(Action::Friends(friends::FA::Submit)), Focus::CustomStatus => self.act(Action::Settings(settings::SA::SaveCustom)), Focus::ChatSearch => self.act(Action::Ct(pins::CtAction::SearchSubmit)), Focus::QuickSearch => self.act(Action::Rech(recherche::RA::Enter)), Focus::CreerNom | Focus::CreerLien => self.creer_enter(), Focus::MedQuestion | Focus::MedRep(_) | Focus::MedNom | Focus::MedMsg | Focus::MedFiltre => self.medias_enter(), Focus::EvtNom | Focus::EvtDesc | Focus::EvtLieu => self.evts_enter(), Focus::SalonNom | Focus::SalonSujet => self.salons_enter(), Focus::CandChamp => self.cand_enter(), _ => {} },
            Input::Back => { self.back(); }
            Input::Pinch { .. } => {}
        }
    }
    /// Retour système ; renvoie faux si l'app doit se fermer.
    pub fn back(&mut self) -> bool {
        if self.screen == Screen::Comptes { self.act(Action::RetourComptes); return true; }
        if self.screen == Screen::Inscription { self.insc_retour(); return true; }
        if self.screen == Screen::Login && self.focus == Focus::None { self.act(Action::BackFromLogin); return true; }
        if self.media_back() { return true; }
        if self.badges_back() { return true; }
        if self.tag_back() { return true; }
        if self.liens_back() { return true; }
        if self.cand_back() { return true; }
        if self.nitro_back() { return true; }
        if self.evts_back() { return true; }
        if self.modale_back() { return true; }
        if self.medias_back() { return true; }
        if self.salons_back() { return true; }
        if self.creer_back() { return true; }
        if self.ps_back() { return true; }
        if self.focus == Focus::Composer && (self.slash.commande.is_some() || self.composer.starts_with('/')) {
            self.fermer_slash(); return true;
        }
        if self.attach_back() { return true; }
        if self.rech_back() { return true; }
        if self.menus_back() { return true; }
        if self.ux_open() { return self.ux_back(); }
        if matches!(self.focus, Focus::Compte(_)) { return self.settings_back(); }
        if self.focus != Focus::None { self.focus = Focus::None; return true; }
        if self.modo_back() { return true; }
        if self.profile_back() { return true; }
        if self.fav_back() || self.guild_back() || self.req_back_sheet() { return true; }
        if self.settings_back() { return true; }
        if self.ux_back() { return true; }
        if self.ct_back() || self.thread_back() { return true; }
        if self.chat.is_some() && self.chat_anim.target > 0.5 { self.close_chat(); return true; }
        if self.req_back_list() { return true; }
        if self.friends_back() { return true; }
        if self.screen == Screen::Login { self.screen = Screen::Landing; self.mfa_ticket = None; return true; }
        if self.screen == Screen::Main && self.tab != Tab::Servers { self.tab = Tab::Servers; return true; }
        false
    }
    /// Champ actif pour le clavier : (type, texte). Types : 0 texte, 1 e-mail, 2 mot de passe, 3 nombre.
    pub fn ime_field(&self) -> Option<(i32, String)> {
        match self.focus {
            Focus::Composer => Some((0, self.composer.clone())),
            Focus::LoginInstance => Some((1, self.instance.clone())),
            Focus::LoginId => Some((1, self.login_id.clone())),
            Focus::LoginPassword => Some((2, self.login_pw.clone())),
            Focus::Mfa => Some((3, self.mfa_code.clone())),
            Focus::Insc => self.acc_ime(),
            Focus::Search => Some((0, self.ux.search.clone())),
            Focus::AddFriend => Some((0, self.friends.query.clone())),
            Focus::AmisRecherche => Some((0, self.friends.search.clone())),
            Focus::NouveauMsg => Some((0, self.friends.nm_query.clone())),
            Focus::Compte(i) => Some((self.type_champ_compte(i), self.set.champs.get(i)?.clone())),
            Focus::CustomStatus => Some((0, self.set.custom.clone())),
            Focus::ChatSearch => Some((0, self.ct.query.clone())),
            Focus::MembresRecherche => Some((0, self.gui.mb.query.clone())),
            Focus::ShareSearch => Some((0, self.liens.query.clone())),
            Focus::QuickSearch => Some((0, self.rech.query.clone())),
            Focus::PsNick | Focus::PsBio | Focus::PsPronoms => Some((0, self.ps_texte()?)),
            Focus::CreerNom => Some((0, self.creer.nom.clone())),
            Focus::SalonNom => Some((0, self.salons.nom.clone())),
            Focus::SalonSujet => Some((0, self.salons.sujet.clone())),
            Focus::CreerLien => Some((0, self.creer.lien.clone())),
            Focus::EvtNom => Some((0, self.evts.cr.as_ref()?.nom.clone())),
            Focus::EvtDesc => Some((0, self.evts.cr.as_ref()?.desc.clone())),
            Focus::EvtLieu => Some((0, self.evts.cr.as_ref()?.lieu.clone())),
            Focus::CandChamp => Some((0, self.cand_texte()?)),
            Focus::MedQuestion => Some((0, self.medias_texte_lire()?)),
            Focus::MedRep(_) | Focus::MedNom | Focus::MedMsg | Focus::MedFiltre => Some((0, self.medias_texte_lire()?)),
            Focus::Modale(i) => Some((0, self.slash.modale.as_ref()?.champs.get(i)?.valeur.clone())),
            Focus::DossierNom => Some((0, self.gui.dossier_nom.clone())),
            Focus::ModoRaison => Some((0, self.modo.raison.clone())),
            Focus::ModoPseudo => Some((0, self.modo.pseudo.clone())),
            Focus::None => None,
        }
    }
    /// État complet envoyé par le clavier Android (saisie, correction, glisser, emoji, suppression).
    pub fn ime_state(&mut self, text: &str) {
        let grew = self.ime_field().map(|(_, t)| text.len() > t.len()).unwrap_or(false);
        if let Some(t) = self.focused_text() { t.clear(); t.push_str(text); }
        self.limiter_bio(); self.medias_limiter(); self.modale_limiter(); self.rail_limiter(); self.modo_limiter();
        if grew && self.focus == Focus::Composer && self.last_typing.elapsed().as_secs() >= 8 {
            if let Some(ch) = self.chat { self.cmd(Command::Typing { channel: ch }); self.last_typing = std::time::Instant::now(); }
        }
    }
    pub fn text_input(&mut self, s: &str) {
        let is_composer = self.focus == Focus::Composer;
        if let Some(t) = self.focused_text() { t.push_str(s); }
        self.limiter_bio(); self.medias_limiter(); self.modale_limiter(); self.rail_limiter(); self.modo_limiter();
        if is_composer && self.last_typing.elapsed().as_secs() >= 8 {
            if let Some(ch) = self.chat { self.cmd(Command::Typing { channel: ch }); self.last_typing = std::time::Instant::now(); }
        }
    }
    fn focused_text(&mut self) -> Option<&mut String> {
        match self.focus { Focus::Composer => Some(&mut self.composer), Focus::MembresRecherche => Some(&mut self.gui.mb.query), Focus::LoginInstance => Some(&mut self.instance), Focus::LoginId => Some(&mut self.login_id), Focus::LoginPassword => Some(&mut self.login_pw), Focus::Mfa => Some(&mut self.mfa_code), Focus::Insc => self.acc_texte_mut(), Focus::Search => Some(&mut self.ux.search), Focus::AddFriend => Some(&mut self.friends.query), Focus::AmisRecherche => Some(&mut self.friends.search), Focus::NouveauMsg => Some(&mut self.friends.nm_query), Focus::Compte(i) => self.champ_mut(i), Focus::CustomStatus => Some(&mut self.set.custom), Focus::ChatSearch => Some(&mut self.ct.query), Focus::ShareSearch => Some(&mut self.liens.query), Focus::QuickSearch => Some(&mut self.rech.query), Focus::CreerNom => Some(&mut self.creer.nom), Focus::SalonNom => Some(&mut self.salons.nom), Focus::SalonSujet => Some(&mut self.salons.sujet), Focus::CreerLien => Some(&mut self.creer.lien), Focus::EvtNom => self.evts.cr.as_mut().map(|k| &mut k.nom), Focus::EvtDesc => self.evts.cr.as_mut().map(|k| &mut k.desc), Focus::EvtLieu => self.evts.cr.as_mut().map(|k| &mut k.lieu), Focus::CandChamp => self.cand_texte_mut(), Focus::MedQuestion | Focus::MedRep(_) | Focus::MedNom | Focus::MedMsg | Focus::MedFiltre => self.medias_texte(), Focus::Modale(i) => self.modale_texte(i), Focus::DossierNom => Some(&mut self.gui.dossier_nom), Focus::ModoRaison => Some(&mut self.modo.raison), Focus::ModoPseudo => Some(&mut self.modo.pseudo), Focus::PsNick | Focus::PsBio | Focus::PsPronoms => self.ps_texte_mut(), Focus::None => None }
    }
    fn scroll_target_at(&self, x: f32, y: f32) -> ScrollTarget {
        if self.screen == Screen::Comptes { return ScrollTarget::Comptes; }
        if self.screen != Screen::Main { return ScrollTarget::None; }
        if self.ux_picker_open() { return ScrollTarget::Emoji; }
        if self.settings_scrollable() && y > self.inset_top + 60.0 { return ScrollTarget::Settings; }
        if self.guild_invite_liste(x, y) { return ScrollTarget::Members; }
        if self.medias_visible() { return ScrollTarget::None; }
        if self.cand_open() || self.liens_open() || self.tag_open() || self.badges_open() || self.creer_visible() || self.salons_visible() || self.ps_visible() || self.evts_open() || self.ux_open() || self.guild_ui_open() || self.fav_sheet_open() || self.settings_open() || self.req_sheet_open() || self.menus_open() { return ScrollTarget::None; }
        if self.req_list_active() && !(self.chat.is_some() && self.chat_anim.value > 0.5) { return if y > self.inset_top + 56.0 { ScrollTarget::Requests } else { ScrollTarget::None }; }
        if self.members_open() { return if y > self.inset_top + self.mb_entete_h() { ScrollTarget::Members } else { ScrollTarget::None }; }
        if self.chat.is_some() && self.chat_anim.value > 0.5 { return if y > self.inset_top + HEADER_H { ScrollTarget::Chat } else { ScrollTarget::None }; }
        if self.tab == Tab::Notifications { return ScrollTarget::Notifs; }
        if self.tab == Tab::You { return ScrollTarget::You; }
        if x < RAIL_W { return ScrollTarget::Guilds; }
        if let Some(z) = self.cartes_zone { if (self.fav.ouvert || self.sel_guild.is_none() || self.tab == Tab::Messages) && x >= z.left && x < z.right && y >= z.top && y < z.bottom { return ScrollTarget::Cartes; } }
        if self.fav.ouvert || self.sel_guild.is_none() || self.tab == Tab::Messages { ScrollTarget::Dms } else { ScrollTarget::Channels }
    }

    fn act(&mut self, a: Action) {
        // un saut vers un message ou un fil depuis l'écran Membres referme celui-ci
        if matches!(a, Action::Ct(pins::CtAction::Jump { .. } | pins::CtAction::OpenThread(_))) && self.members_visible() { self.gui.members_anim.target = 0.0; }
        match a {
            Action::CloseCrash => self.crash_report = None,
            Action::CopyCrash => { self.copy_request = self.crash_report.clone(); self.crash_copied = true; }
            Action::Maj => { if !self.maj.occupe { if self.maj.disponible.is_some() { self.maj.installer = true; } else { self.maj.rechercher = true; } } }
            Action::OuvrirComptes => self.ouvrir_comptes(),
            Action::RetourComptes => self.screen = Screen::Main,
            Action::AjouterCompte => {
                self.ajout_compte = true; self.instructions_envoyees = false;
                self.login_id.clear(); self.login_pw.clear(); self.store.login_error = None;
                self.act(Action::GotoLogin);
            }
            Action::Retirer(id) => self.deconnecter_compte(id),
            Action::Basculer(id) => {
                if self.comptes.actif != Some(id) {
                    if let Some(t) = self.comptes.choisir(id) {
                        self.comptes_modifies = true; self.nouvelle_session(Some(t));
                    }
                } else { self.screen = Screen::Main; }
            }
            Action::MotDePasseOublie => {
                if self.login_busy { return; }
                self.instructions_envoyees = false;
                let login = self.login_id.trim().to_owned();
                if login.is_empty() {
                    self.store.login_error = Some("Saisis ton adresse e-mail ou ton numéro de téléphone.".into());
                    self.focus = Focus::LoginId;
                } else {
                    self.login_busy = true; self.store.login_error = None; self.focus = Focus::None;
                    self.cmd(Command::MotDePasseOublie { login });
                }
            }
            Action::GotoLogin => { self.screen = Screen::Login; self.focus = Focus::LoginId; }
            Action::BackFromLogin => {
                if self.login_busy { return; }
                self.screen = if self.ajout_compte { Screen::Comptes } else { Screen::Landing };
                self.ajout_compte = false; self.instructions_envoyees = false; self.login_pw.clear(); self.focus = Focus::None; self.mfa_ticket = None; }
            Action::Login if self.mfa_ticket.is_some() => {
                if !self.login_busy { self.login_busy = true; self.store.login_error = None;
                    self.cmd(Command::Mfa { ticket: self.mfa_ticket.clone().unwrap(), code: self.mfa_code.trim().replace(' ', "") }); }
            }
            Action::Login => {
                self.instructions_envoyees = false;
                if !self.login_busy { self.appliquer_instance(); self.login_busy = true; self.store.login_error = None;
                    self.cmd(Command::Login { login: self.login_id.clone(), password: self.login_pw.clone() }); }
            }
            Action::Focus(f) => self.focus = f,
            Action::SelectGuild(g) => {
                self.fav.ouvert = false;
                if self.subscribed.insert(g) { self.cmd(Command::Subscribe { guild: g }); }
                self.track("guild_viewed", serde_json::json!({ "guild_id": g.0.to_string() })); self.sel_guild = Some(g); self.tab = Tab::Servers; self.sc_channels = Scroll::default(); }
            Action::SelectHome => { self.fav.ouvert = false; self.tab = Tab::Messages; self.sel_guild = None; self.track("dm_list_viewed", serde_json::json!({})); }
            Action::OpenChannel(c) => self.open_channel(c),
            Action::YouTab(t) => { self.you.tab = t; self.you.scroll.offset = self.you.scroll.offset.min(self.you.scroll.max); }
            Action::CloseChat => self.close_chat(),
            Action::ToggleCategory(c) => { if !self.collapsed.remove(&c) { self.collapsed.insert(c); } }
            Action::Tab(t) => { self.tab = t; }
            Action::IgnorerInteraction(n) => self.store.interaction_ignorer(&n),
            Action::Ignorer(ch, id) => { if let Some(ms) = self.store.messages.get_mut(&ch) { ms.list.retain(|m| m.id != id); } }
            Action::Slash(a) => self.choisir_slash(a),
            Action::Send => {
                if let Some(ch) = self.chat.and_then(|c| self.store.channel(c)) { if !self.store.can_send(ch) || self.lent_bloque(ch.id) { return; } }
                if self.envoyer_slash() { return; }
                if self.attach_send() { return; }
                let content = self.composer.trim().to_string();
                if content.is_empty() { return; }
                let Some(ch) = self.chat else { return };
                if self.ux_send_edit(ch, &content) { self.composer.clear(); return; }
                let reply = self.ux_take_reply(ch);
                self.nonce += 1;
                // nonce au format snowflake, comme le client officiel
                let nonce = (((time::now_ms() - 1_420_070_400_000) << 22) + (self.nonce as i64 & 0x3f_ffff)).to_string();
                self.store.push_local(ch, content.clone(), nonce.clone());
                if let Some(r) = &reply { self.ux_mark_local_reply(ch, r); }
                self.cmd(Command::SendMessage { channel: ch, content, nonce, reply_to: reply.as_ref().map(|m| m.id), sticker: None, no_ping: reply.is_some() && !self.ux.reply_ping });
                self.lent_envoye(ch);
                self.composer.clear();
                self.sc_chat.offset = 0.0; self.sc_chat.vel = 0.0;
            }
            Action::React { ch, msg, emoji, me } => self.cmd(Command::React { channel: ch, message: msg, emoji, add: !me }),
            Action::RevealSpoiler(k) => { self.revealed.insert(k); }
            Action::Ux(a) => self.ux_act(a),
            Action::Attach(a) => self.attach_act(a),
            Action::Friends(a) => self.friends_act(a),
            Action::Profile(a) => self.profile_act(a),
            Action::Guild(a) => self.guild_act(a),
            Action::Fav(a) => self.fav_act(a),
            Action::Mb(a) => self.mb_act(a),
            Action::Req(a) => self.req_act(a),
            Action::Settings(a) => self.settings_act(a),
            Action::Media(a) => self.media_act(a),
            Action::Unread(a) => self.unread_act(a),
            Action::Ct(a) => self.ct_act(a),
            Action::Liens(a) => self.liens_act(a),
            Action::Tag(a) => self.tag_act(a),
            Action::Badges(a) => self.badges_act(a),
            Action::Creer(a) => self.creer_act(a),
            Action::Salons(a) => self.salons_act(a),
            Action::Accueil(a) => self.acc_act(a),
            Action::Modo(a) => self.modo_act(a),
            Action::Ps(a) => self.ps_act(a),
            Action::Medias(a) => self.medias_act(a),
            Action::Evts(a) => self.evts_act(a),
            Action::Nitro(a) => self.nitro_act(a),
            Action::Cand(a) => self.cand_act(a),
            Action::Menus(a) => self.menus_act(a),
            Action::Rech(a) => self.rech_act(a),
        }
    }
    pub fn open_channel(&mut self, c: Id) {
        if let Some(ch) = self.store.channel(c) {
            self.track("channel_opened", serde_json::json!({ "channel_id": c.0.to_string(), "channel_type": u8::from(ch.kind),
                "guild_id": ch.guild_id.map(|g| g.0.to_string()) }));
        }
        if self.ux.no_ack != Some(c) { self.ux.no_ack = None; }
        self.unread_on_open(c);
        self.recent.retain(|x| *x != c); self.recent.insert(0, c); self.recent.truncate(40);
        if let Some(ch) = self.store.channel(c) { if let Some(g) = ch.guild_id { self.sel_channel.insert(g, c); } }
        if self.forum_open(c) { return; }
        if self.chat != Some(c) { self.fermer_slash(); }
        self.chat = Some(c);
        self.dernier_chat = Some(c);
        self.chat_anim.target = 1.0;
        self.sc_chat = Scroll::default();
        let need = self.store.messages.get(&c).map(|m| !m.loaded && !m.loading).unwrap_or(true);
        if need { self.store.messages.entry(c).or_default().loading = true; self.cmd(Command::FetchMessages { channel: c, before: None }); }
    }
    fn close_chat(&mut self) { self.chat_anim.target = 0.0; self.focus = Focus::None; self.ux.no_ack = None; }
    /// Saute les animations (captures).
    pub fn settle(&mut self) {
        self.chat_anim.value = self.chat_anim.target; self.chat_anim.vel = 0.0;
        self.landing_anim.value = self.landing_anim.target;
        self.ux_settle();
        self.guild_settle();
        self.fav_settle();
        self.req_settle();
        self.settings_settle();
        self.social_settle();
        self.media_settle();
        self.ct_settle();
        self.liens_settle();
        self.tag_settle();
        self.badges_settle();
        self.creer_settle();
        self.salons_settle();
        self.modo_settle();
        self.ps_settle();
        self.medias_settle();
        self.evts_settle();
        self.nitro_settle();
        self.cand_settle();
        self.rech_settle();
        self.menus_settle();
        self.tiroir_settle();
    }

    // ------------------------------------------------------------------ rendu

    /// Dessine une image. Renvoie vrai si une autre image est nécessaire (animation en cours).
    pub fn frame(&mut self, c: &Canvas, dt: f32) -> bool {
        let _garde_zones = zones::Garde::poser(c);
        text::set_font_scale(self.font_scale);
        self.clock.now = self.frozen_time.unwrap_or_else(time::now_ms);
        self.animation_visible = false;
        self.effet_image += 1;
        self.gifv.debut_image();
        let mut anim = false;
        anim |= self.chat_anim.step(dt);
        anim |= self.social_step(dt);
        if self.chat_anim.value == 0.0 && self.chat_anim.target == 0.0 { self.chat = None; }
        self.demander_inconnus();
        for s in [&mut self.sc_chat, &mut self.sc_channels, &mut self.sc_guilds, &mut self.sc_dms, &mut self.sc_cartes, &mut self.notifs.scroll, &mut self.you.scroll, &mut self.set.scroll] { anim |= s.step(dt); }
        anim |= self.ux_step(dt);
        anim |= self.guild_step(dt);
        anim |= self.fav_step(dt);
        anim |= self.req_step(dt);
        anim |= self.settings_step(dt);
        anim |= self.media_step(dt);
        anim |= self.ct_step(dt);
        anim |= self.liens_step(dt);
        anim |= self.tag_step(dt);
        anim |= self.badges_step(dt);
        anim |= self.creer_step(dt);
        anim |= self.salons_step(dt);
        anim |= self.modo_step(dt);
        anim |= self.ps_step(dt);
        anim |= self.medias_step(dt);
        anim |= self.gal_step(dt);
        anim |= self.slash.sc.step(dt);
        anim |= self.evts_step(dt);
        anim |= self.nitro_step(dt);
        anim |= self.cand_step(dt);
        anim |= self.lent_tick();
        anim |= self.rech_step(dt);
        anim |= self.menus_step(dt);
        anim |= self.tiroir_step(dt);
        self.tiroir_debut_image();
        self.hits.clear();
        c.clear(self.theme.c("background-base-lowest"));
        let saved = c.save_count();
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match self.screen {
            Screen::Landing => self.draw_landing(c),
            Screen::Login => self.draw_login(c),
            Screen::Inscription => self.draw_inscription(c),
            Screen::Comptes => self.dessiner_comptes(c),
            Screen::Main => {
                if !self.visionneuse_opaque() { self.draw_main(c); self.draw_ux(c); }
                self.draw_viewer(c);
            }
        }));
        if let Err(e) = r {
            c.restore_to_count(saved);
            let msg = phx_core::diag::panic_text(&*e);
            phx_core::diag::report("affichage", &msg);
            // on referme le chat fautif plutôt que de planter
            if self.chat.is_some() { self.chat_anim.target = 0.0; self.chat_anim.value = 0.0; self.chat = None; }
            if self.crash_report.is_none() { self.crash_report = Some(format!("Erreur d'affichage : {msg}")); }
        }
        if let Some(rep) = self.crash_report.clone() { self.draw_crash(c, &rep); }
        // curseur clignotant pendant la saisie
        if self.focus != Focus::None && self.frozen_time.is_none() { anim = true; }
        self.gifv_fin_image();
        anim || self.animation_visible
    }

    /// Rapport d'incident affiché en surimpression (à capturer et envoyer).
    fn draw_crash(&mut self, c: &Canvas, rep: &str) {
        let (w, h) = (self.w, self.h);
        self.hits.clear();
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), self.theme.c("background-base-lowest"));
        let mut y = self.inset_top + 16.0;
        ui::label(c, &self.text, "Rapport d'incident", 16.0, y, self.st(20.0, 800, "text-strong"), w - 32.0);
        y += 32.0;
        ui::label_centered(c, &self.text, "Copie le rapport et colle-le dans Discord.", Rect::from_xywh(16.0, y, w - 32.0, 20.0), self.st(14.0, 500, "text-subtle"), Some(2));
        y += 28.0;
        let body: String = rep.replace('\t', "  ").chars().take(3000).collect();
        let mut st = self.st(11.0, 400, "text-default"); st.mono = true;
        let p = text::simple(&self.text, &body, st, w - 32.0, Some(60), TextAlign::Left);
        let avail = h - y - self.inset_bottom - 128.0;
        c.save(); c.clip_rect(Rect::from_xywh(16.0, y, w - 32.0, avail), None, true); p.paint(c, (16.0, y)); c.restore();
        let (bg, fg) = (self.theme.c("control-primary-background-default"), self.theme.c("control-primary-text-default"));
        let label = if self.crash_copied { "Copié : colle-le dans Discord" } else { "Copier le rapport" };
        self.button(c, Rect::from_xywh(16.0, h - self.inset_bottom - 116.0, w - 32.0, 44.0), label, bg, fg, Action::CopyCrash);
        let (bg2, fg2) = (self.theme.c("control-secondary-background-default"), self.theme.c("control-secondary-text-default"));
        self.button(c, Rect::from_xywh(16.0, h - self.inset_bottom - 60.0, w - 32.0, 44.0), "Fermer", bg2, fg2, Action::CloseCrash);
    }

    fn blink_on(&self) -> bool { !self.cursor_blink || (self.t0.elapsed().as_millis() / 530) % 2 == 0 }

    fn button(&mut self, c: &Canvas, r: Rect, label: &str, bg: Color, fg: Color, a: Action) {
        ui::rrect(c, r, 8.0, bg);
        ui::label_centered(c, &self.text, label, r, Style::new(16.0, 600, fg), Some(1));
        self.hits.push((r, a));
    }

    fn field(&mut self, c: &Canvas, y: f32, label: &str, value: &str, secret: bool, f: Focus) -> f32 {
        let w = self.w;
        ui::label(c, &self.text, label, 16.0, y, self.st(14.0, 600, "text-subtle"), w - 32.0);
        let r = Rect::from_xywh(16.0, y + 24.0, w - 32.0, 48.0);
        ui::rrect(c, r, 8.0, self.theme.c("background-base-low"));
        if self.focus == f { ui::stroke_rrect(c, r, 8.0, 1.0, self.theme.c("text-link")); }
        let shown: String = if secret { "•".repeat(value.chars().count()) } else { value.to_string() };
        let st = self.st(16.0, 400, "input-text-default");
        let tw = ui::label_vc(c, &self.text, &shown, 28.0, r.top, 48.0, st, w - 56.0);
        if self.focus == f && self.blink_on() { ui::fill(c, Rect::from_xywh(28.0 + tw + 1.0, r.top + 14.0, 1.5, 20.0), self.theme.c("text-default")); }
        self.hits.push((r, Action::Focus(f)));
        y + 24.0 + 48.0
    }

    fn draw_main(&mut self, c: &Canvas) {
        if self.parametres_opaques() {
            self.draw_settings(c);
            self.draw_liens(c);
            self.draw_tag_apercu(c);
            return;
        }
        let p = self.chat_anim.value;
        if p < 1.0 {
            c.save();
            // la liste recule légèrement sous le chat (effet parallaxe)
            c.translate((-self.w * 0.25 * p, 0.0));
            match self.tab {
                Tab::Servers | Tab::Messages => self.draw_home(c),
                Tab::Notifications => self.draw_notifs(c),
                Tab::You => { self.draw_you(c); if self.profile.user.is_none() { self.draw_toast_profil(c); } }
            }
            self.draw_friends_layer(c);
            self.draw_rech_layer(c);
            c.restore();
            if p > 0.0 { ui::fill(c, Rect::from_xywh(0.0, 0.0, self.w, self.h), Color::from_argb((p * 90.0) as u8, 0, 0, 0)); }
            if p < 0.999 { self.hits.retain(|_| p < 0.05); }
        }
        if p < 1.0 { self.draw_requests_list(c); }
        if let Some(ch) = self.chat {
            if p > 0.0 {
                c.save();
                c.translate((self.w * (1.0 - p), 0.0));
                let avant = self.hits.len();
                self.draw_chat(c, ch);
                self.draw_request_bar(c, ch);
                c.restore();
                // salon en train de se refermer (retour) : il ne capte plus aucun toucher
                if self.chat_anim.target < 0.5 { self.hits.truncate(avant); }
            }
        }
        self.draw_guild_ui(c);
        self.draw_fav_ui(c);
        self.draw_channel_notifs(c);
        self.draw_dm_menu(c);
        self.draw_menus(c);
        self.draw_ct(c);
        self.draw_profile(c);
        self.draw_modo(c);
        self.draw_settings(c);
        self.draw_nitro(c);
        self.draw_creer(c);
        self.draw_ps(c);
        self.draw_medias(c);
        self.draw_evts(c);
        self.draw_salons(c);
        self.draw_liens(c);
        self.draw_tag_apercu(c);
        self.draw_badges(c);
        self.draw_cand(c);
        self.draw_modale(c);
    }

    fn draw_tabbar(&mut self, c: &Canvas) {
        let (w, h) = (self.w, self.h);
        let y = h - self.inset_bottom - TABBAR_H;
        ui::fill(c, Rect::from_xywh(0.0, y, w, TABBAR_H + self.inset_bottom), self.theme.c("background-base-lowest"));
        ui::fill(c, Rect::from_xywh(0.0, y, w, 1.0), self.theme.c("background-mod-subtle"));
        let tabs = [(Tab::Servers, "HomeIcon", "Serveurs"), (Tab::Messages, "ChatIcon", "Messages"), (Tab::Notifications, "BellIcon", "Notifications"), (Tab::You, "", "Vous")];
        let tw = w / tabs.len() as f32;
        for (i, (t, icon, label)) in tabs.iter().enumerate() {
            let x = i as f32 * tw;
            let sel = self.tab == *t;
            let col = self.theme.c(if sel { "interactive-text-active" } else { "interactive-text-default" });
            if icon.is_empty() {
                if let Some(me) = self.store.me.clone() { self.avatar(c, &me, x + tw / 2.0 - 12.0, y + 7.0, 24.0, false); }
            } else { self.icons.draw(c, icon, x + tw / 2.0 - 12.0, y + 7.0, 24.0, col); }
            ui::label_centered(c, &self.text, label, Rect::from_xywh(x, y + 34.0, tw, 16.0), Style::new(12.0, if sel { 600 } else { 500 }, col), Some(1));
            self.hits.push((Rect::from_xywh(x, y, tw, TABBAR_H), Action::Tab(*t)));
        }
    }

    fn avatar(&mut self, c: &Canvas, u: &User, x: f32, y: f32, size: f32, status: bool) {
        let url = self.avatar_url(u);
        let r = Rect::from_xywh(x, y, size, size);
        match self.image_visible(c, r, &url) {
            Some(img) => ui::image_rrect(c, &img, r, size / 2.0),
            None => ui::circle(c, x + size / 2.0, y + size / 2.0, size / 2.0, self.theme.c("background-mod-strong")),
        }
        if status && u.avatar_decoration_data.is_none() { self.status_dot(c, u.id, x, y, size); }
        if false {
            let s = self.store.status(u.id).to_string();
            let col = match s.as_str() { "online" => "status-online", "idle" => "status-warning", "dnd" => "status-danger", _ => "" };
            let d = (size * 0.4).max(10.0);
            let (cx, cy) = (x + size - d / 2.0 + 1.0, y + size - d / 2.0 + 1.0);
            ui::circle(c, cx, cy, d / 2.0 + 2.5, self.cur_bg());
            if col.is_empty() {
                ui::circle(c, cx, cy, d / 2.0, self.theme.c("icon-status-offline"));
                ui::circle(c, cx, cy, d / 4.0, self.cur_bg());
            } else { ui::circle(c, cx, cy, d / 2.0, self.theme.c(col)); }
        }
    }
    fn cur_bg(&self) -> Color { self.theme.c(if self.chat.is_some() && self.chat_anim.value > 0.5 { "chat-background" } else { "background-base-lower" }) }

    fn guild_acronym(name: &str) -> String {
        name.split_whitespace().filter_map(|w| w.chars().next()).take(3).collect()
    }

    pub(crate) fn draw_guild_panel(&mut self, c: &Canvas, panel_top: f32) {
        let (w, h) = (self.w, self.h);
        let top = panel_top - 4.0;
        let bottom = h - self.inset_bottom - 72.0;
        let px = home::RAIL;
        let Some(gid) = self.sel_guild else { return };
        let Some(g) = self.store.guild(gid).cloned() else { return };
        c.save();
        // en-tête du serveur
        let mut y = top + 16.0;
        let tw = ui::label(c, &self.text, &g.name, px + 16.0, y, self.st(20.0, 700, "mobile-text-heading-primary"), w - px - 56.0);
        self.hits.push((Rect::from_xywh(px, y - 8.0, w - px, 64.0), Action::Guild(guild::GA::Open(gid))));
        self.icons.draw(c, "ChevronSmallRightIcon", px + 16.0 + tw + 2.0, y + 2.0, 20.0, self.theme.c("icon-muted"));
        y += 30.0;
        let mc = format!("{} membres", g.member_count);
        ui::label(c, &self.text, &mc, px + 16.0, y, self.st(12.0, 500, "text-muted"), w - px - 32.0);
        y += 26.0;
        // barre de recherche + inviter + événements
        let sr = Rect::from_xywh(px + 16.0, y, w - px - 16.0 - 16.0 - 2.0 * 44.0, 36.0);
        ui::rrect(c, sr, 18.0, self.theme.c("background-base-lowest"));
        self.icons.draw(c, "MagnifyingGlassIcon", sr.left + 12.0, y + 9.0, 18.0, self.theme.c("icon-muted"));
        ui::label_vc(c, &self.text, "Rechercher", sr.left + 36.0, y, 36.0, self.st(14.0, 500, "text-muted"), sr.width() - 44.0);
        self.hits.push((sr, Action::Rech(recherche::RA::Open)));
        for (k, ic) in ["UserPlusIcon", "CalendarIcon"].iter().enumerate() {
            let bx = sr.right + 8.0 + k as f32 * 44.0;
            ui::circle(c, bx + 18.0, y + 18.0, 18.0, self.theme.c("background-base-lowest"));
            let icon = if self.icons.has(ic) { *ic } else { "FriendsIcon" };
            self.icons.draw(c, icon, bx + 9.0, y + 9.0, 18.0, self.theme.c("icon-default"));
            if k == 1 { self.hits.push((Rect::from_xywh(bx - 2.0, y - 2.0, 40.0, 40.0), Action::Evts(evenements::EA::Open(gid)))); }
        }
        y += 52.0;
        let list_top = y;
        ui::fill(c, Rect::from_xywh(px, list_top - 8.0, w - px, 1.0), self.theme.c("background-mod-subtle"));
        // liste des salons
        c.clip_rect(Rect::from_xywh(px, list_top - 7.0, w - px, bottom - list_top + 7.0), None, true);
        let mut cats: Vec<&Channel> = g.channels.iter().filter(|c| c.kind == ChannelType::GuildCategory).collect();
        cats.sort_by_key(|c| c.position);
        let sel_ch = self.sel_channel.get(&gid).copied();
        let mut yy = list_top - self.sc_channels.offset;
        let start = yy;
        // ligne « N événements » en tête de liste (comme l'officiel)
        let nev = self.store.events_of(gid).len();
        if nev > 0 {
            let r = Rect::from_xywh(px + 8.0, yy, w - px - 16.0, 40.0);
            self.icons.draw(c, "CalendarIcon", r.left + 8.0, yy + 10.0, 20.0, self.theme.c("channels-default"));
            ui::label_vc(c, &self.text, &if nev == 1 { "1 événement".to_string() } else { format!("{nev} événements") }, r.left + 40.0, yy, 40.0, self.st(16.0, 500, "channels-default"), r.width() - 48.0);
            self.hits.push((r, Action::Evts(evenements::EA::Open(gid))));
            yy += 44.0;
        }
        let mut rows: Vec<(Option<Id>, &Channel)> = vec![];
        let mut orphans: Vec<&Channel> = g.channels.iter().filter(|c| c.parent_id.is_none() && c.kind != ChannelType::GuildCategory).collect();
        orphans.sort_by_key(|c| (c.kind == ChannelType::GuildVoice, c.position));
        for o in orphans { rows.push((None, o)); }
        for cat in &cats {
            rows.push((Some(cat.id), cat));
            let mut ch: Vec<&Channel> = g.channels.iter().filter(|c| c.parent_id == Some(cat.id)).collect();
            ch.sort_by_key(|c| (matches!(c.kind, ChannelType::GuildVoice | ChannelType::GuildStageVoice), c.position));
            for c2 in ch { rows.push((Some(cat.id), c2)); }
        }
        // salons sans VIEW_CHANNEL masqués, et catégories devenues vides (comme l'officiel)
        rows.retain(|(_, c)| self.store.visible(c));
        // « Masquer les salons en sourdine » (réglage du serveur) : le salon ouvert reste affiché
        if self.store.hide_muted.contains(&g.id) { rows.retain(|(_, c)| c.kind == ChannelType::GuildCategory || !self.store.chan_muted(c.id) || self.chat == Some(c.id)); }
        let pleines: HashSet<Id> = rows.iter().filter_map(|(cat, c)| (c.kind != ChannelType::GuildCategory).then_some(*cat).flatten()).collect();
        rows.retain(|(_, c)| c.kind != ChannelType::GuildCategory || pleines.contains(&c.id));
        for (_cat, ch) in rows {
            if ch.kind == ChannelType::GuildCategory {
                yy += 12.0;
                let collapsed = self.collapsed.contains(&ch.id);
                let col = self.theme.c("channels-default");
                let name = ch.name.clone().unwrap_or_default();
                let lw = ui::label_vc(c, &self.text, &name, px + 16.0, yy, 28.0, Style::new(14.0, 600, col), w - px - 60.0);
                self.icons.draw(c, if collapsed { "ChevronSmallRightIcon" } else { "ChevronSmallDownIcon" }, px + 16.0 + lw + 2.0, yy + 6.0, 16.0, col);
                self.hits.push((Rect::from_xywh(px, yy, w - px, 28.0), Action::ToggleCategory(ch.id)));
                yy += 30.0;
                continue;
            }
            // catégorie repliée : restent visibles le salon sélectionné et les salons non lus
            if let Some(p) = ch.parent_id { if self.collapsed.contains(&p) && sel_ch != Some(ch.id) && !self.store.channel_unread(ch.id) { continue; } }
            let sel = sel_ch == Some(ch.id);
            let r = Rect::from_xywh(px + 8.0, yy, w - px - 16.0, 40.0);
            if sel { ui::rrect(c, r, 8.0, self.theme.c("background-mod-normal")); }
            let dim = self.store.channel_muted(ch);
            if dim { c.save_layer_alpha(None, 115); }
            let (unread, badge_w) = self.channel_row_unread(c, ch, r, px);
            let icon = match ch.kind { ChannelType::GuildVoice => "VoiceNormalIcon", ChannelType::GuildAnnouncement => "AnnouncementsIcon", ChannelType::GuildForum => "ForumIcon", ChannelType::GuildStageVoice => "StageIcon", _ => "TextIcon" };
            let icon = if self.icons.has(icon) { icon } else { "TextIcon" };
            let col = self.theme.c(if sel || unread { "interactive-text-active" } else { "channels-default" });
            self.icons.draw(c, icon, px + 20.0, yy + 10.0, 20.0, col);
            ui::label_vc(c, &self.text, ch.name.as_deref().unwrap_or(""), px + 48.0, yy, 40.0, Style::new(16.0, if unread { 600 } else { 500 }, col), w - px - 64.0 - badge_w);
            if ch.kind != ChannelType::GuildVoice { self.hits.push((r, Action::OpenChannel(ch.id))); }
            if dim { c.restore(); }
            self.req.chan_hits.push((r, ch.id));
            yy += 40.0 + 2.0;
            yy = self.draw_thread_rows(c, ch.id, yy, px, sel_ch);
        }
        self.sc_channels.max = (yy - start + 16.0 - (bottom - list_top)).max(0.0) + if yy - start > bottom - list_top { 0.0 } else { 0.0 };
        if yy - start < bottom - list_top { self.sc_channels.max = 0.0; }
        c.restore();
    }

    fn draw_messages_tab(&mut self, c: &Canvas) {
        let (w, h) = (self.w, self.h);
        let top = self.inset_top;
        let bottom = h - self.inset_bottom - TABBAR_H;
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), self.theme.c("background-base-lower"));
        ui::label_vc(c, &self.text, "Messages", 16.0, top, 56.0, self.st(20.0, 700, "mobile-text-heading-primary"), w - 32.0);
        let y0 = top + 56.0;
        let sr = Rect::from_xywh(16.0, y0, w - 32.0 - 120.0, 36.0);
        ui::rrect(c, sr, 18.0, self.theme.c("background-base-lowest"));
        self.icons.draw(c, "MagnifyingGlassIcon", sr.left + 12.0, y0 + 9.0, 18.0, self.theme.c("icon-muted"));
        ui::label_vc(c, &self.text, "Rechercher", sr.left + 36.0, y0, 36.0, self.st(14.0, 500, "text-muted"), sr.width() - 44.0);
        self.hits.push((sr, Action::Rech(recherche::RA::Open)));
        let br = Rect::from_xywh(sr.right + 8.0, y0, 112.0, 36.0);
        ui::rrect(c, br, 18.0, self.theme.c("background-base-lowest"));
        self.icons.draw(c, "FriendsIcon", br.left + 12.0, y0 + 9.0, 18.0, self.theme.c("icon-default"));
        ui::label_vc(c, &self.text, "Ajouter", br.left + 36.0, y0, 36.0, self.st(14.0, 600, "text-default"), 70.0);
        let list_top = y0 + 52.0;
        c.save();
        c.clip_rect(Rect::from_xywh(0.0, list_top, w, bottom - list_top), None, true);
        let dms: Vec<Channel> = self.store.dms.clone();
        let mut y = list_top - self.sc_dms.offset;
        for dm in &dms {
            let Some(u) = dm.recipients.first().cloned() else { continue };
            self.avatar(c, &u, 16.0, y + 10.0, 40.0, true);
            ui::label(c, &self.text, u.display_name(), 68.0, y + 10.0, self.st(16.0, 600, "text-strong"), w - 140.0);
            let last = self.store.messages.get(&dm.id).and_then(|m| m.list.last()).map(|m| m.content.clone()).unwrap_or_default();
            if !last.is_empty() { ui::label(c, &self.text, &last.replace('\n', " "), 68.0, y + 32.0, self.st(14.0, 400, "text-muted"), w - 84.0); }
            if let Some(lm) = dm.last_message_id {
                let s = self.clock.short_ago(lm.timestamp_ms() as i64);
                let (tw, _) = ui::measure(&self.text, &s, self.st(12.0, 500, "text-muted"));
                ui::label(c, &self.text, &s, w - 16.0 - tw, y + 12.0, self.st(12.0, 500, "text-muted"), 80.0);
            }
            self.hits.push((Rect::from_xywh(0.0, y, w, 60.0), Action::OpenChannel(dm.id)));
            y += 64.0;
        }
        self.sc_dms.max = (y + self.sc_dms.offset - list_top - (bottom - list_top)).max(0.0);
        c.restore();
    }

    fn draw_placeholder(&mut self, c: &Canvas, title: &str, body: &str) {
        let (w, h) = (self.w, self.h);
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), self.theme.c("background-base-lower"));
        ui::label_vc(c, &self.text, title, 16.0, self.inset_top, 56.0, self.st(20.0, 700, "mobile-text-heading-primary"), w - 32.0);
        ui::label_centered(c, &self.text, body, Rect::from_xywh(32.0, h * 0.4, w - 64.0, 44.0), self.st(16.0, 400, "text-muted"), Some(3));
    }

    // ------------------------------------------------------------------ chat

    fn channel_title(&self, ch: &Channel) -> (String, &'static str) {
        match ch.kind {
            ChannelType::Dm => (ch.recipients.first().map(|u| u.display_name().to_string()).unwrap_or_default(), ""),
            ChannelType::GroupDm => (ch.name.clone().unwrap_or_else(|| ch.recipients.iter().map(|u| u.display_name()).collect::<Vec<_>>().join(", ")), "GroupIcon"),
            ChannelType::GuildAnnouncement => (ch.name.clone().unwrap_or_default(), "AnnouncementsIcon"),
            _ => (ch.name.clone().unwrap_or_default(), "TextIcon"),
        }
    }

    fn build_runs(&self, runs: &[markdown::Run], base: Style, b: &mut ParagraphBuilder, spoiler_key: u64) -> Vec<(usize, usize)> {
        let jumbo = msgparts::emoji_jumbo(runs);
        // plage (unités UTF-16) de chaque segment dans le paragraphe, pour retrouver les liens
        let mut spans = Vec::with_capacity(runs.len());
        let mut pos = 0usize;
        for (ri, r) in runs.iter().enumerate() {
            // emoji personnalisé : image dans un emplacement réservé (voir msgparts)
            if let markdown::RunKind::CustomEmoji { id, animated, .. } = &r.kind {
                let hidden = r.flags.spoiler && !self.revealed.contains(&(spoiler_key ^ chat::spoiler_group(runs, ri) as u64));
                msgparts::emoji_placeholder(b, *id, *animated, hidden, base.size, jumbo);
                spans.push((pos, pos + 1)); pos += 1;
                continue;
            }
            let mut st = base;
            // emojis Unicode seuls : même taille « jumbo » que les emojis personnalisés (48 dp)
            if jumbo && r.kind == markdown::RunKind::Text { st.size = 40.0; }
            if r.flags.bold { st.weight = 700; }
            if r.flags.italic { st.italic = true; }
            if r.flags.code { st.mono = true; st.size = base.size * 0.875; }
            let mut ts = st.to_skia();
            let mut bg = None;
            let text = match &r.kind {
                markdown::RunKind::Link(_) => { setc(&mut ts, self.theme.c("text-link")); r.text.clone() }
                markdown::RunKind::UserMention(id) => {
                    setc(&mut ts, self.theme.c("mention-foreground")); bg = Some(ui::alpha(self.theme.c("background-brand"), 0.3));
                    match self.store.users.get(&Id(*id)) {
                        Some(u) => format!("@{}", u.display_name()),
                        // inconnu (souvent dans un embed) : demandé au serveur, affiché dès la réponse
                        None => { self.inconnus.borrow_mut().insert(Id(*id)); "@utilisateur-inconnu".into() }
                    }
                }
                markdown::RunKind::ChannelMention(id) => {
                    setc(&mut ts, self.theme.c("mention-foreground")); bg = Some(ui::alpha(self.theme.c("background-brand"), 0.3));
                    format!("#{}", self.store.channel(Id(*id)).and_then(|c| c.name.clone()).unwrap_or_else(|| "salon-inconnu".into()))
                }
                markdown::RunKind::RoleMention(id) => {
                    let role = self.store.guilds.iter().flat_map(|g| g.roles.iter()).find(|r| r.id.0 == *id);
                    match role {
                        Some(r) if r.color != 0 => {
                            let col = Color::from_rgb((r.color >> 16) as u8, (r.color >> 8) as u8, r.color as u8);
                            setc(&mut ts, col); bg = Some(ui::alpha(col, 0.1));
                        }
                        _ => { setc(&mut ts, self.theme.c("mention-foreground")); bg = Some(ui::alpha(self.theme.c("background-brand"), 0.3)); }
                    }
                    format!("@{}", role.map(|r| r.name.clone()).unwrap_or_else(|| "rôle-inconnu".into()))
                }
                markdown::RunKind::Everyone => { setc(&mut ts, self.theme.c("mention-foreground")); bg = Some(ui::alpha(self.theme.c("background-brand"), 0.3)); r.text.clone() }
                markdown::RunKind::CustomEmoji { name, .. } => format!(":{name}:"),
                markdown::RunKind::Time { secs, style } => { bg = Some(self.theme.c("background-mod-subtle")); self.clock.discord_stamp(*secs, *style) }
                markdown::RunKind::Text => r.text.clone(),
            };
            if r.flags.code { bg = Some(self.theme.c("background-mod-normal")); }
            if r.flags.spoiler && !self.revealed.contains(&(spoiler_key ^ chat::spoiler_group(runs, ri) as u64)) {
                // masque gris arrondi dessiné sous le paragraphe (voir chat.rs, spoiler_zones) ; texte invisible
                let sb = self.theme.c("spoiler-hidden-background");
                setc(&mut ts, sb); bg = None;
            } else if r.flags.spoiler {
                bg = Some(self.theme.try_c("spoiler-revealed-background").unwrap_or_else(|| self.theme.c("background-mod-subtle")));
            }
            if let Some(bgc) = bg { let mut p = skia_safe::Paint::default(); p.set_color(bgc); ts.set_background_paint(&p); }
            text::decoration(&mut ts, r.flags.underline, r.flags.strike, st.color);
            b.push_style(&ts);
            b.add_text(&text);
            b.pop();
            let n = text.encode_utf16().count();
            spans.push((pos, pos + n)); pos += n;
        }
        spans
    }

    fn runs_para(&self, runs: &[markdown::Run], base: Style, width: f32, key: u64) -> Paragraph { self.runs_para_spans(runs, base, width, key).0 }

    fn runs_para_spans(&self, runs: &[markdown::Run], base: Style, width: f32, key: u64) -> (Paragraph, Vec<(usize, usize)>) {
        self.runs_para_max(runs, base, width, key, None)
    }

    /// Comme `runs_para_spans`, avec un nombre de lignes maximal (ellipse au-delà).
    pub(crate) fn runs_para_max(&self, runs: &[markdown::Run], base: Style, width: f32, key: u64, max_lines: Option<usize>) -> (Paragraph, Vec<(usize, usize)>) {
        let mut ps = text::para_style(TextAlign::Left, max_lines);
        ps.set_text_style(&base.to_skia());
        let mut b = ParagraphBuilder::new(&ps, &self.text.fc);
        b.push_style(&base.to_skia());
        let spans = self.build_runs(runs, base, &mut b, key);
        let mut p = b.build();
        p.layout(width);
        (p, spans)
    }


}

trait WithA { fn with_a(self, a: u8) -> Color; }
impl WithA for Color { fn with_a(self, a: u8) -> Color { Color::from_argb(a, self.r(), self.g(), self.b()) } }

/// Couleur de texte d'un segment (le style de base utilise un pinceau de premier plan, qui masque `set_color`).
fn setc(ts: &mut skia_safe::textlayout::TextStyle, c: Color) {
    let mut p = skia_safe::Paint::default(); p.set_color(c); p.set_anti_alias(true);
    ts.set_foreground_paint(&p);
}
