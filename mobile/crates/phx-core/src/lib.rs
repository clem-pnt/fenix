//! Cœur réseau : REST + gateway, sur un thread tokio dédié. Communique avec l'UI par canaux.
pub mod store;
pub mod real;
pub mod proto;
pub mod favoris;
pub mod net;
pub mod diag;
pub mod science;
pub mod upload;
pub mod contenu;
pub mod interactions;
use net::{HttpReq, HttpResp, Transport, WsIn, WsOut};
use phx_model::*;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::{mpsc, Arc};
use tokio::sync::mpsc as tmpsc;

/// Identité client : la même partout (identify gateway, User-Agent, X-Super-Properties), alignée sur
/// l'appli Android officielle. Une identité incohérente entre gateway et REST est un signal d'automatisation.
pub mod ident {
    use std::sync::OnceLock;
    /// Version de l'appli Android officielle imitée (Google Play, 356.11 stable, 02/12/2026).
    pub const VERSION: &str = "356.11 - Stable";
    pub const BUILD: u32 = 356011;
    pub const UA: &str = "Discord-Android/356011;RNA";
    struct Dev { model: String, os: String, vendor: String, launch: String }
    static DEV: OnceLock<Dev> = OnceLock::new();
    /// Fixée une fois par la plateforme : modèle réel, version d'Android, identifiant d'installation.
    pub fn set(model: &str, os_version: &str, vendor_id: &str) {
        let _ = DEV.set(Dev { model: model.into(), os: os_version.into(), vendor: vendor_id.into(), launch: uuid() });
    }
    fn dev() -> &'static Dev { DEV.get_or_init(|| Dev { model: "Pixel 7".into(), os: "35".into(), vendor: uuid(), launch: uuid() }) }
    pub fn model() -> &'static str { &dev().model }
    /// UUID v4 (aléa du système).
    pub fn uuid() -> String {
        let mut b = [0u8; 16];
        if let Ok(mut f) = std::fs::File::open("/dev/urandom") { use std::io::Read; let _ = f.read_exact(&mut b); }
        b[6] = (b[6] & 0x0f) | 0x40; b[8] = (b[8] & 0x3f) | 0x80;
        let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
        format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
    }
    pub fn properties() -> serde_json::Value {
        let d = dev();
        serde_json::json!({ "os": "Android", "browser": "Discord Android", "device": d.model, "system_locale": "fr-FR",
            "has_client_mods": false, "client_version": VERSION, "release_channel": "googleRelease", "device_vendor_id": d.vendor,
            "design_id": 2, "browser_user_agent": "", "browser_version": "", "os_version": d.os,
            "client_build_number": BUILD, "client_event_source": null, "client_launch_id": d.launch, "client_app_state": "active" })
    }
    pub fn super_properties() -> String { b64(properties().to_string().as_bytes()) }
    pub fn b64(b: &[u8]) -> String {
        const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut o = String::new();
        for ch in b.chunks(3) {
            let n = (ch[0] as u32) << 16 | (*ch.get(1).unwrap_or(&0) as u32) << 8 | *ch.get(2).unwrap_or(&0) as u32;
            for i in 0..4 { if i <= ch.len() { o.push(A[(n >> (18 - 6 * i) & 63) as usize] as char); } else { o.push('='); } }
        }
        o
    }
}

#[derive(Clone, Debug)]
pub struct Config { pub api: String, pub gateway: String, pub cdn: String,
    /// Vrai Discord : identité de l'appli officielle, limiteur d'écritures, respect strict des 429.
    pub official: bool,
    /// Bloque toute écriture (mode d'observation).
    pub read_only: bool,
    /// Dossier du cache disque des images (None : pas de cache).
    pub cache_dir: Option<std::path::PathBuf> }
/// Adresse d'instance normalisée : schéma ajouté (https par défaut), sans `/` final.
pub fn fenix_base(input: &str) -> String {
    let t = input.trim().trim_end_matches('/');
    if t.starts_with("http://") || t.starts_with("https://") { t.to_string() } else { format!("https://{t}") }
}

impl Config {
    pub fn local(host: &str) -> Self {
        Config { api: format!("http://{host}/api/v10"), gateway: format!("ws://{host}/gateway"), cdn: format!("http://{host}/cdn"), official: false, read_only: false, cache_dir: None }
    }
    /// Instance Fenix : `base` est son adresse publique (`https://fenix.aragonite.fr`, ou un hôte nu,
    /// qui passe alors en https). Les fichiers sont servis par l'instance aux chemins du CDN.
    pub fn fenix(base: &str) -> Self {
        let b = fenix_base(base);
        let gw = b.replacen("https://", "wss://", 1).replacen("http://", "ws://", 1);
        Config { api: format!("{b}/api/v9"), gateway: format!("{gw}/gateway"), cdn: b.clone(), official: false, read_only: false, cache_dir: None }
    }
    /// Vrai Discord (client complet).
    pub fn discord() -> Self {
        Config { api: "https://discord.com/api/v9".into(), gateway: "wss://gateway.discord.gg".into(), cdn: "https://cdn.discordapp.com".into(), official: true, read_only: false, cache_dir: None }
    }
}

/// En-tête Accept des images du CDN : GIF et PNG d'abord, pour ne jamais se voir servir une variante
/// fixe ou recompressée d'un GIF.
const IMAGE_ACCEPT: &str = "image/webp,image/gif,image/png,*/*";

/// Commandes envoyées par l'UI.
#[derive(Debug, Clone)]
pub enum Command {
    /// Retour au premier plan : vérifie la gateway (battement immédiat) ou écourte l'attente de reconnexion.
    Reveil,
    /// Utilisateurs mentionnés inconnus d'un serveur : op 8 (réponse GUILD_MEMBERS_CHUNK), comme l'officiel.
    DemanderMembres { guild: Id, ids: Vec<Id> },
    PatchMe { body: Value },
    PatchProfile { body: Value },
    IndexCommandes { guild: Option<Id> },
    CommandeSlash { body: Value },
    /// Commande slash avec options de type fichier : dépôt préalable des fichiers (comme les messages), puis interaction avec `data.attachments`.
    CommandeSlashFichiers { body: Value, channel: Id, files: Vec<upload::File> },
    /// Rejoue une commande avec la réponse au captcha demandé par Discord.
    WithCaptcha { key: String, rqtoken: Option<String>, inner: Box<Command> },
    MotDePasseOublie { login: String },
    Login { login: String, password: String },
    /// Second facteur (code TOTP ou code de secours) après une réponse `mfa: true`.
    Mfa { ticket: String, code: String },
    Connect { token: String },
    FetchMessages { channel: Id, before: Option<Id> },
    /// `sticker` : sticker envoyé seul (`sticker_ids`, contenu vide) depuis le sélecteur.
    SendMessage { channel: Id, content: String, nonce: String, reply_to: Option<Id>, sticker: Option<Id>, no_ping: bool },
    /// Données du sélecteur GIF / stickers (GET en lecture seule, `path` relatif à l'API, déjà encodé) ; réponse `Event::Picker` portant la même clé.
    FetchPicker { key: String, path: String },
    /// Message avec pièces jointes : (nom, type MIME, octets). Flux officiel en trois étapes (voir `upload`).
    SendFiles { channel: Id, content: String, nonce: String, files: Vec<upload::File>, reply_to: Option<Id>, no_ping: bool },
    EditMessage { channel: Id, message: Id, content: String },
    DeleteMessage { channel: Id, message: Id },
    React { channel: Id, message: Id, emoji: String, add: bool },
    Typing { channel: Id },
    FetchImage { url: String },
    /// Télécharge un média (audio, vidéo, image d'origine) dans `path` ; réponse `Event::Media`.
    /// Requête CDN sans authentification, comme FetchImage ; fichier déjà présent : réponse immédiate.
    FetchMedia { url: String, path: std::path::PathBuf },
    FetchPreview { channel: Id },
    /// Dernier message d'un salon (GET /channels/{id}/messages?limit=1) : aperçu des demandes de MP, absentes de preload-messages. Réponse `Event::Preview`.
    FetchLastMessage { channel: Id },
    /// Accusé de lecture (comme le client officiel quand un salon est lu).
    Ack { channel: Id, message: Id },
    /// « Marquer comme non lu » : accusé manuel sur le message précédant le premier non lu.
    MarkUnread { channel: Id, message: Id },
    /// Abonnement gateway aux événements d'un serveur ouvert (op 37 : saisie, activités, fils).
    Subscribe { guild: Id },
    /// Liste des membres d'un salon (op 37 avec plages, réponse GUILD_MEMBER_LIST_UPDATE).
    SubscribeMembers { guild: Id, channel: Id, ranges: Vec<(u32, u32)> },
    /// Réglages de notification d'un serveur (sourdine, niveau : 0 tous, 1 mentions, 2 rien).
    GuildSettings { guild: Id, muted: Option<bool>, level: Option<u8> },
    /// Aperçu d'une invitation (GET /invites/{code}?with_counts=true) ; réponse `Event::InvitePreview`.
    FetchInvite { code: String },
    /// Profil public d'un serveur (GET /guilds/{id}/profile, lecture seule, endpoint supposé d'après le client officiel : fiche du tag de serveur) ; réponse `Event::GuildProfile`.
    FetchGuildProfile { guild: Id },
    /// Rejoint un serveur (POST /invites/{code}, `X-Context-Properties` : `location`) ; réponse `Event::InviteJoined`.
    JoinInvite { code: String, session_id: String, location: String, guild: Option<Id>, channel: Option<(Id, u8)> },
    /// Formulaire d'adhésion (GET /guilds/{id}/member-verification?with_guild=..&invite_code=..) ; réponse `Event::Verification`.
    FetchVerification { guild: Id, code: Option<String>, with_guild: bool },
    /// Dépose la candidature (PUT /guilds/{id}/requests/@me) ; `fields` : champs du formulaire avec leur `response`. Réponse `Event::JoinRequestSent`.
    SubmitJoinRequest { guild: Id, version: String, fields: Vec<Value> },
    /// Retire la candidature (DELETE /guilds/{id}/requests/@me). Réponse `Event::JoinRequestWithdrawn`.
    WithdrawJoinRequest { guild: Id },
    /// Crée un serveur (POST /guilds, parcours « Crée ton serveur » ; `X-Context-Properties` : `Add Guild Modal`, supposé).
    /// `icon` : data URI ou None ; `template` : code du modèle officiel. Réponse `Event::GuildCreated` (le serveur arrive par GUILD_CREATE).
    CreateGuild { name: String, icon: Option<String>, template: String },
    /// Réglages de notification d'un salon (`channel_overrides`). `mute_secs` : Some(-1) indéfini, Some(n) n secondes, Some(0) réactive ;
    /// `level` : 0 tous, 1 @mentions, 2 rien, 3 réglage du serveur. `guild` : None pour un MP (`@me`).
    ChannelSettings { guild: Option<Id>, channel: Id, mute_secs: Option<i64>, level: Option<u8> },
    /// Demande de message : accepter (PUT /channels/{id}/recipients/@me, consent_status 2).
    AcceptRequest { channel: Id },
    /// Demande de message : ignorer (DELETE /channels/{id}/recipients/@me).
    RejectRequest { channel: Id },
    /// Ferme un MP ou quitte un groupe (DELETE /channels/{id}?silent=false).
    CloseDm { channel: Id },
    /// Crée une invitation vers un salon (POST /channels/{id}/invites ; réponse : Event::Invite).
    /// `max_age` en secondes (0 : jamais), `max_uses` 0 : illimité ; `location` : « Guild Header » ou « Context Menu »
    /// (x-context-properties, format supposé identique à celui de la jonction).
    CreateInvite { channel: Id, guild: Option<Id>, max_age: u32, max_uses: u32, location: String },
    LeaveGuild { guild: Id },
    /// Action de modération (expulsion, bannissement, exclusion temporaire, pseudo, rôles) : requête déjà construite par
    /// l'UI (`methode`, `chemin` relatif à l'API, corps JSON) ; `raison` : valeur déjà encodée de `X-Audit-Log-Reason`.
    /// Réponse `Event::Moderation` portant `genre` (étiquette libre de l'UI).
    Moderer { guild: Id, user: Id, genre: String, methode: &'static str, chemin: String, corps: Option<Value>, raison: Option<String> },
    /// Gestion des salons d'un serveur (création, modification, suppression) : requête déjà construite par l'UI
    /// (`methode`, `chemin` relatif à l'API, corps JSON). Seuls POST /guilds/{g}/channels, PATCH et DELETE /channels/{id} sont acceptés.
    /// Réponse `Event::Salon` (le salon renvoyé par Discord pour création et modification).
    SalonApi { guild: Id, genre: String, methode: &'static str, chemin: String, corps: Option<Value>, raison: Option<String> },
    /// Événements planifiés d'un serveur (GET /guilds/{id}/scheduled-events?with_user_count=true) ; réponse `Event::GuildEvents`.
    FetchEvents { guild: Id },
    /// « Intéressé » : PUT (on) ou DELETE (off) /guilds/{g}/scheduled-events/{e}/users/@me ; échec : `Event::EventRsvpFailed`.
    EventRsvp { guild: Id, event: Id, on: bool },
    /// Crée un événement (POST /guilds/{id}/scheduled-events, `X-Context-Properties` supposé) ; réponse `Event::EventCreated`.
    CreateEvent { guild: Id, body: Value },
    /// Statut (online, idle, dnd, invisible) et statut personnalisé : gateway op 3 + réglages protobuf.
    SetStatus { status: String, custom: Option<String> },
    /// Modifie des champs de `PreloadedUserSettings` (éditeur protobuf brut : état courant + modifications,
    /// message de premier niveau complet renvoyé en PATCH). Chemins de numéros de champ.
    ProtoEdit { edits: Vec<(Vec<u32>, proto::Value)> },
    /// Édite une liste d'identifiants des réglages protobuf (ex. serveurs dont les MP sont coupés) :
    /// (liste actuelle ∪ `ajouter`) \ `retirer`, calculé sur l'état courant.
    ProtoIds { path: Vec<u32>, ajouter: Vec<u64>, retirer: Vec<u64> },
    /// Consentements (POST /users/@me/consent { grant, revoke }) ; échec : `Event::EcritureEchouee`.
    Consent { grant: Vec<String>, revoke: Vec<String> },
    /// Drapeaux de réglages d'un serveur (PATCH /users/@me/guilds/{id}/settings { flags }) ; `ancien` sert au retour arrière.
    GuildFlags { guild: Id, flags: u64, ancien: u64 },
    /// DELETE /users/@me/connections/{type}/{id}.
    SupprimerConnexion { kind: String, id: String },
    /// PATCH /users/@me/connections/{type}/{id} { visibility } (1 : affichée sur le profil, 0 : masquée).
    VisibiliteConnexion { kind: String, id: String, visible: bool },
    /// DELETE /oauth2/tokens/{id} : retire l'autorisation d'une application.
    RevoquerApp { id: String },
    /// Réécrit `guild_folders` (ordre du rail et dossiers). `connus` : serveurs de la liste locale ; les autres
    /// serveurs déjà présents dans les réglages sont conservés tels quels.
    SetGuildFolders { layout: Vec<GuildFolder>, connus: Vec<Id> },
    /// Réécrit `favorites` (champ 15) : liste COMPLÈTE des favoris (salons et catégories, y compris ceux que l'appli
    /// ne sait pas afficher). Seul le champ 15 est envoyé ; le reste des réglages est conservé octet pour octet.
    SetFavoris { favoris: Vec<proto::Favori> },
    /// Réglages de notification d'un serveur : corps du PATCH /users/@me/guilds/{id}/settings.
    GuildSettingsBody { guild: Id, body: Value },
    /// Consentements (GET /users/@me/consent), lecture seule ; réponse `Event::Consents`.
    FetchConsents,
    /// Comptes connectés (GET /users/@me/connections) et applications autorisées (GET /oauth2/tokens), lecture seule ;
    /// réponse `Event::Connexions` et `Event::AppsAutorisees`.
    FetchApplis,
    /// Ignore (PUT) ou ne plus ignorer (DELETE) un compte : /users/@me/relationships/{id}/ignore.
    Ignore { user: Id, ignore: bool },
    /// Bloque (PUT /users/@me/relationships/{id} {type: 2}, certain) ou débloque (DELETE, certain) un compte.
    Bloquer { user: Id, bloquer: bool },
    /// Profil de serveur : PATCH /guilds/{id}/members/@me (`nick` certain ; `bio`, `pronouns`, `avatar`, `banner` supposés, Nitro).
    PatchMembre { guild: Id, body: Value },
    /// Déconnexion : POST /auth/logout puis fermeture de la gateway.
    Logout { jeton: String },
    /// Mentions récentes (onglet Notifications).
    FetchMentions,
    /// Appareils connectés (page Appareils des Paramètres).
    FetchSessions,
    /// Déconnecte des sessions (hashes) puis renvoie la liste à jour.
    LogoutSessions { hashes: Vec<String> },
    /// « Marquer comme lu » sur plusieurs salons (ack-bulk du client officiel).
    AckBulk { acks: Vec<(Id, Id)> },
    /// Événement de télémétrie (format /science du client officiel).
    Track { event: String, props: Value },
    /// Profil complet d'un utilisateur (bio, bannière, serveurs et amis en commun ; membre si `guild`).
    FetchProfile { user: Id, guild: Option<Id> },
    /// GET /user-profile-effects (lecture seule) : ressources des effets de profil.
    FetchProfileEffects,
    /// Demande d'ami par nom d'utilisateur (POST /users/@me/relationships).
    AddFriend { username: String },
    /// Accepte une demande reçue, ou envoie une demande depuis un profil (PUT /users/@me/relationships/{id} {}).
    AcceptFriend { user: Id },
    /// Refuse / annule une demande ou retire un ami (DELETE /users/@me/relationships/{id}).
    RemoveRelationship { user: Id },
    /// Ouvre (ou crée) le MP avec un utilisateur (POST /users/@me/channels).
    OpenDm { user: Id },
    /// Messages autour d'un message (saut depuis les épinglés ou la recherche), ou après un message (retour vers le bas).
    FetchMessagesAt { channel: Id, around: Option<Id>, after: Option<Id> },
    /// Messages épinglés (GET /channels/{id}/messages/pins, repli sur l'ancien /pins).
    FetchPins { channel: Id },
    /// Épingle (PUT) ou retire (DELETE) un message.
    Pin { channel: Id, message: Id, pin: bool },
    /// Recherche dans une conversation (MP : /channels/{id}/messages/search ; serveur : /guilds/{id}/messages/search).
    Search { channel: Id, guild: Option<Id>, query: String, offset: u32 },
    /// Posts d'un forum (GET /channels/{id}/threads/search).
    FetchForum { channel: Id },
    /// Vote dans un sondage (liste vide : retire le vote).
    PollVote { channel: Id, message: Id, answers: Vec<u32> },
    /// Crée un sondage : POST /channels/{id}/messages avec `poll` (réponses : texte et emoji unicode optionnel, durée en heures) ; réponse `Event::PollSent`.
    SendPoll { channel: Id, question: String, answers: Vec<(String, Option<String>)>, duration: u32, multi: bool },
    /// Crée un fil (POST /channels/{id}/threads, type 11 public / 12 privé) puis y poste le premier message ; réponse `Event::ThreadCreated`.
    CreateThread { channel: Id, name: String, private: bool, content: String },
    /// Clic sur un composant d'appli (POST /interactions, type 3).
    Interact { guild: Option<Id>, channel: Id, message: Id, message_flags: u64, application_id: Id, session_id: String, component_type: u8, custom_id: String, values: Vec<String> },
}

/// Chemins acceptés pour `Command::SalonApi` : création dans le serveur, modification et suppression d'un salon.
pub fn chemin_salon_permis(guild: Id, methode: &str, chemin: &str) -> bool {
    let num = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    match methode {
        "POST" => chemin == format!("/guilds/{}/channels", guild.0),
        "PATCH" | "DELETE" => chemin.strip_prefix("/channels/").map(num).unwrap_or(false),
        _ => false,
    }
}
/// Profil public d'un serveur (aperçu d'un tag de serveur).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GuildProfileInfo { pub name: String, pub icon: Option<String>, pub banner: Option<String>, pub description: Option<String>, pub online: u32, pub members: u32, pub verified: bool, pub partnered: bool }
/// Lit la réponse de `GET /guilds/{id}/profile` (champs supposés : `name`, `icon_hash`, `banner_hash`/`custom_banner_hash`,
/// `member_count`, `online_count`, `description`, `features`).
pub fn parse_guild_profile(v: &Value) -> GuildProfileInfo {
    let txt = |k: &str| v[k].as_str().filter(|s| !s.is_empty()).map(String::from);
    let feat = |f: &str| v["features"].as_array().map(|a| a.iter().any(|x| x.as_str() == Some(f))).unwrap_or(false);
    GuildProfileInfo {
        name: txt("name").unwrap_or_else(|| "Serveur".into()),
        icon: txt("icon_hash").or_else(|| txt("icon")),
        banner: txt("custom_banner_hash").or_else(|| txt("banner_hash")).or_else(|| txt("banner")),
        description: txt("description"),
        online: v["online_count"].as_u64().unwrap_or(0) as u32,
        members: v["member_count"].as_u64().unwrap_or(0) as u32,
        verified: feat("VERIFIED"), partnered: feat("PARTNERED"),
    }
}
/// Aperçu d'une invitation (objet invite de l'API : serveur et compteurs approximatifs).
#[derive(Debug, Clone, Default)]
pub struct InviteInfo { pub code: String, pub guild_id: Option<Id>, pub name: String, pub icon: Option<String>, pub description: Option<String>, pub online: u32, pub members: u32, pub channel: Option<(Id, u8)>, pub banner: Option<String> }

/// Champ du formulaire d'adhésion (`field_type` : TERMS, TEXT_INPUT, PARAGRAPH, MULTIPLE_CHOICE ; supposé d'après docs.discord.food).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct VerifField {
    pub kind: String, pub label: String, pub description: Option<String>, pub required: bool, pub placeholder: Option<String>,
    /// TERMS : les règles ; MULTIPLE_CHOICE : les choix.
    pub values: Vec<String>,
    /// Objet d'origine, renvoyé tel quel avec `response`.
    pub raw: Value,
}
/// Formulaire d'adhésion d'un serveur (règles à accepter et/ou questions de candidature).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Verification { pub version: String, pub description: Option<String>, pub fields: Vec<VerifField>, pub name: Option<String>, pub icon: Option<String> }
impl Verification {
    pub fn depuis(v: &Value) -> Verification {
        let fields = v["form_fields"].as_array().map(|a| a.iter().map(|f| VerifField {
            kind: f["field_type"].as_str().unwrap_or("TEXT_INPUT").into(),
            label: f["label"].as_str().unwrap_or_default().into(),
            description: f["description"].as_str().filter(|s| !s.is_empty()).map(String::from),
            required: f["required"].as_bool().unwrap_or(false),
            placeholder: f["placeholder"].as_str().filter(|s| !s.is_empty()).map(String::from),
            values: f["values"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default(),
            raw: f.clone(),
        }).collect()).unwrap_or_default();
        Verification {
            version: v["version"].as_str().map(String::from).unwrap_or_else(|| v["version"].to_string().trim_matches('"').to_string()),
            description: v["description"].as_str().filter(|s| !s.is_empty()).map(String::from), fields,
            name: v["guild"]["name"].as_str().map(String::from), icon: v["guild"]["icon"].as_str().map(String::from),
        }
    }
}

/// Résultat d'une recherche dans une conversation.
#[derive(Debug, Clone)]
pub enum SearchOutcome {
    Results { total: u32, messages: Vec<Message> },
    /// HTTP 202 : index en cours de construction (nouvelle tentative automatique).
    Indexing,
    Error(String),
}

/// Événements remontés à l'UI.
#[derive(Debug)]
pub enum Event {
    IndexCommandes { guild: Option<Id>, index: Option<Value> },
    MeUpdated(User),
    AccountError(String),
    /// Octets bruts de `PreloadedUserSettings` à jour (READY, mise à jour gateway, écriture optimiste ou retour arrière).
    Settings(Vec<u8>),
    /// Échec d'écriture d'un réglage (message à afficher) ; l'état précédent est renvoyé par `Settings`.
    SettingsError(String),
    /// Échec d'une écriture hors protobuf : message, rechargements à faire, drapeaux d'un serveur à restaurer.
    EcritureEchouee { message: String, applis: bool, consents: bool, flags: Option<(Id, u64)> },
    /// Consentements lus : (type, consenti) ou message d'erreur.
    Consents(Result<Vec<(String, bool)>, String>),
    /// Comptes connectés, ou message d'erreur.
    Connexions(Result<Vec<Connexion>, String>),
    /// Applications autorisées, ou message d'erreur.
    AppsAutorisees(Result<Vec<AppAutorisee>, String>),
    PasswordRequired,
    ProfilEnregistre,
    /// Résultat de `PatchMembre` (profil par serveur).
    MembreModifie { guild: Id, result: Result<(), String> },
    JetonRenouvele(String),
    LoginOk { token: String },
    InstructionsEnvoyees,
    LoginError(String),
    /// Le compte demande la double authentification.
    MfaRequired { ticket: String },
    /// Discord demande un captcha hCaptcha ; `retry` est à renvoyer dans `Command::WithCaptcha`.
    CaptchaRequired { sitekey: String, rqdata: Option<String>, rqtoken: Option<String>, retry: Box<Command> },
    Ready(Box<Ready>),
    Dispatch { t: String, d: Value },
    Messages { channel: Id, before: Option<Id>, messages: Vec<Message> },
    MessageSent { nonce: String, message: Box<Message> },
    /// Réponse de `SendPoll` : le message du sondage ou le texte de l'erreur.
    PollSent(Result<Box<Message>, String>),
    /// Réponse de `CreateThread` : le fil créé et son premier message (s'il a pu être posté), ou l'erreur.
    ThreadCreated(Result<(Box<Channel>, Option<Box<Message>>), String>),
    SendFailed { nonce: String },
    /// Envoi refusé par le mode lent (429, code 20016) : délai avant le prochain envoi.
    SlowMode { nonce: String, retry_after: f32 },
    /// Échec d'un envoi avec une raison à afficher (fichier trop gros, upload refusé…).
    SendError { nonce: String, error: String },
    Disconnected(String),
    Image { url: String, bytes: Option<Vec<u8>> },
    /// Média téléchargé (None : échec).
    Media { url: String, path: Option<std::path::PathBuf> },
    Preview { channel: Id, message: Option<Message> },
    /// Aperçu d'une invitation reçue (ou message d'erreur : expirée, invalide…).
    InvitePreview { code: String, result: Result<InviteInfo, String> },
    /// Réponse à `FetchGuildProfile`.
    GuildProfile { guild: Id, result: Result<GuildProfileInfo, String> },
    /// Réponse à `JoinInvite` : id du serveur rejoint, ou message d'erreur.
    InviteJoined { code: String, result: Result<Option<Id>, String> },
    /// Réponse à `JoinInvite` d'un serveur à formulaire (`show_verification_form` ou candidature déjà déposée) : pas de GUILD_CREATE à attendre.
    /// `status` : état de la candidature si la réponse en contient une (SUBMITTED : déjà en attente).
    InviteForm { code: String, guild_id: Option<Id>, name: String, icon: Option<String>, status: Option<String> },
    Verification { guild: Id, result: Result<Verification, String> },
    /// Candidature envoyée : statut renvoyé (SUBMITTED, APPROVED…), ou message d'erreur.
    JoinRequestSent { guild: Id, result: Result<String, String> },
    JoinRequestWithdrawn { guild: Id, result: Result<(), String> },
    /// Réponse à `CreateGuild` : id du serveur créé, ou message d'erreur.
    GuildCreated(Result<Option<Id>, String>),
    /// Liste des événements d'un serveur (None : échec, on garde ceux du READY).
    GuildEvents { guild: Id, events: Option<Vec<GuildEvent>> },
    /// Intérêt refusé ou en échec : retour arrière de la mise à jour optimiste (état voulu au départ).
    EventRsvpFailed { guild: Id, event: Id, on: bool },
    /// Réponse à `CreateEvent` : Ok, ou message d'erreur.
    EventCreated(Result<(), String>),
    /// Réponse à `SalonApi` : salon renvoyé par Discord (création, modification) ou message d'erreur.
    Salon { guild: Id, genre: String, resultat: Result<Option<Channel>, String> },
    /// Réponse à `Moderer` : Ok, ou message d'erreur (celui de Discord si fourni).
    Moderation { guild: Id, user: Id, genre: String, resultat: Result<(), String> },
    /// Lien d'invitation créé (code) ou erreur.
    Invite(Result<String, String>),
    Mentions(Vec<Message>),
    /// Réponse à `FetchPicker` : JSON reçu, ou None en cas d'échec.
    Picker { key: String, data: Option<Value> },
    /// Sessions de l'utilisateur, ou message d'erreur.
    Sessions(Result<Vec<SessionInfo>, String>),
    /// Profil reçu (None : introuvable ou erreur).
    Profile { user: Id, guild: Option<Id>, profile: Option<Box<UserProfile>> },
    /// Configs des effets de profil (None : échec).
    ProfileEffects(Option<Vec<ProfileEffectConfig>>),
    /// Résultat d'une demande d'ami : Ok(nom) ou Err(message à afficher).
    FriendRequest { result: Result<String, String> },
    /// MP ouvert ou créé : à afficher.
    DmOpened(Box<Channel>),
    /// Réponse de FetchMessagesAt.
    MessagesAt { channel: Id, around: Option<Id>, after: Option<Id>, messages: Vec<Message> },
    /// Messages épinglés (None : échec).
    Pins { channel: Id, messages: Option<Vec<Message>> },
    Search { channel: Id, query: String, offset: u32, outcome: SearchOutcome },
    /// Posts d'un forum et leur premier message.
    Forum { channel: Id, threads: Vec<Channel>, first_messages: Vec<Message> },
}

pub struct Handle { pub tx: tmpsc::UnboundedSender<Command>, arret: tokio::sync::oneshot::Sender<()>, fil: std::thread::JoinHandle<()> }
impl Handle {
    pub fn arreter(self) { let _ = self.arret.send(()); let _ = self.fil.join(); }
    pub fn send(&self, c: Command) { let _ = self.tx.send(c); } }

/// Lance le cœur avec le transport par défaut (reqwest).
pub fn start(cfg: Config, events: mpsc::Sender<Event>, wake: impl Fn() + Send + Sync + 'static) -> Handle {
    start_with(cfg, None, events, wake)
}
/// Lance le cœur. `transport` : pile réseau de la plateforme (OkHttp sur Android), sinon reqwest.
pub fn start_with(cfg: Config, transport: Option<Arc<dyn Transport>>, events: mpsc::Sender<Event>, wake: impl Fn() + Send + Sync + 'static) -> Handle {
    let (tx, rx) = tmpsc::unbounded_channel();
    let (arret, fin) = tokio::sync::oneshot::channel();
    let fil = std::thread::Builder::new().name("phx-core".into()).spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let t = transport.unwrap_or_else(|| Arc::new(net::Reqwest::new()));
        rt.block_on(async { tokio::select! { _ = fin => {}, _ = run(cfg, t, rx, events, Arc::new(wake)) => {} } });
    }).unwrap();
    Handle { tx, arret, fil }
}

type Wake = Arc<dyn Fn() + Send + Sync>;
const PRELOAD_MAX: usize = 200;

/// Client REST : en-têtes du client officiel, jeton, limiteur.
#[derive(Clone)]
pub struct Api {
    pub t: Arc<dyn Transport>,
    pub base: String,
    pub official: bool,
    pub token: Arc<std::sync::Mutex<String>>,
    pub lim: Limiter,
}
impl Api {
    fn req_anonyme(&self, method: &'static str, path: &str) -> HttpReq {
        let url = if path.starts_with("http") { path.to_string() } else { format!("{}{}", self.base, path) };
        let mut r = HttpReq::new(method, url);
        if self.official {
            r = r.header("user-agent", ident::UA).header("x-super-properties", ident::super_properties())
                .header("x-discord-locale", "fr").header("x-discord-timezone", "Europe/Paris").header("accept-language", "fr-FR");
        } else { r = r.header("user-agent", "DiscordPhoenix/0.1"); }
        r
    }
    pub fn req(&self, method: &'static str, path: &str) -> HttpReq {
        let mut r = self.req_anonyme(method, path);
        let tok = self.token.lock().unwrap().clone();
        if !tok.is_empty() { r = r.header("authorization", tok); }
        r
    }
    pub async fn call(&self, r: HttpReq, write: bool) -> Result<HttpResp, String> { self.lim.call(&*self.t, r, write).await }
    /// Une seule tentative (le 429 est rendu tel quel à l'appelant).
    pub async fn call_once(&self, r: HttpReq, write: bool) -> Result<HttpResp, String> { self.lim.call_once(&*self.t, r, write).await }
}

/// Lit `GET /auth/sessions` (`{"user_sessions":[…]}`).
async fn lire_sessions(api: &Api, r: HttpReq) -> Result<Vec<SessionInfo>, String> {
    match api.call(r, false).await {
        Ok(r) if r.ok() => {
            let v: Value = r.json().unwrap_or_default();
            Ok(serde_json::from_value(v["user_sessions"].clone()).unwrap_or_default())
        }
        Ok(r) => Err(format!("Chargement refusé ({}).", r.status)),
        Err(e) => Err(e),
    }
}

async fn run(cfg: Config, t: Arc<dyn Transport>, mut rx: tmpsc::UnboundedReceiver<Command>, ev: mpsc::Sender<Event>, wake: Wake) {
    let api = Api { t: t.clone(), base: cfg.api.clone(), official: cfg.official, token: Arc::new(std::sync::Mutex::new(String::new())), lim: Limiter::new() };
    let sci = science::Science::new(api.clone(), cfg.official);
    let mut fingerprint: Option<String> = None;
    let mut gw_out: Option<tmpsc::UnboundedSender<Value>> = None;
    // octets bruts de PreloadedUserSettings (None : jamais reçus, écriture refusée)
    let proto_state: ProtoState = Default::default();
    // aperçus de la liste des MP : regroupés en une requête de préchargement (comme l'appli mobile)
    let previews: Arc<std::sync::Mutex<(Vec<Id>, usize)>> = Default::default();
    let emit = |e: Event| { let _ = ev.send(e); wake(); };
    while let Some(c) = rx.recv().await {
        let (c, cap) = match c { Command::WithCaptcha { key, rqtoken, inner } => (*inner, Some((key, rqtoken))), c => (c, None) };
        let with_cap = move |r: HttpReq| -> HttpReq {
            match &cap { Some((k, t)) => { let r = r.header("x-captcha-key", k.clone()); match t { Some(t) => r.header("x-captcha-rqtoken", t.clone()), None => r } } None => r }
        };
        let retry = c.clone();
        if cfg.read_only {
            match &c {
                Command::MotDePasseOublie { .. } => { emit(Event::LoginError("Mode lecture seule.".into())); continue; }
                Command::Logout { .. } => continue,
                Command::LogoutSessions { .. } => { emit(Event::Sessions(Err("Mode lecture seule.".into()))); continue; }
                Command::PatchMembre { guild, .. } => { emit(Event::MembreModifie { guild: *guild, result: Err("Mode lecture seule.".into()) }); continue; }
                Command::Bloquer { .. } => continue,
                Command::ProtoEdit { .. } | Command::ProtoIds { .. } | Command::SetGuildFolders { .. } | Command::SetFavoris { .. } | Command::Ignore { .. } => { emit(Event::SettingsError("Mode lecture seule.".into())); continue; }
                Command::PatchMe { .. } | Command::PatchProfile { .. } => { emit(Event::AccountError("Mode lecture seule.".into())); continue; }
                Command::SendMessage { nonce, .. } => { emit(Event::SendFailed { nonce: nonce.clone() }); continue; }
                Command::SendFiles { nonce, .. } => { emit(Event::SendError { nonce: nonce.clone(), error: "Mode lecture seule : envoi désactivé.".into() }); continue; }
                Command::EditMessage { .. } | Command::DeleteMessage { .. } | Command::React { .. } | Command::Typing { .. } | Command::Ack { .. } | Command::MarkUnread { .. }
                | Command::GuildSettings { .. } | Command::GuildSettingsBody { .. } | Command::ChannelSettings { .. } | Command::AcceptRequest { .. } | Command::RejectRequest { .. } | Command::CloseDm { .. } | Command::LeaveGuild { .. } | Command::AckBulk { .. } | Command::SetStatus { .. }
                | Command::AcceptFriend { .. } | Command::RemoveRelationship { .. } 
                | Command::WithdrawJoinRequest { .. }
                | Command::Pin { .. } | Command::PollVote { .. } | Command::Interact { .. } | Command::CommandeSlash { .. } | Command::CommandeSlashFichiers { .. } => continue,
                Command::CreateInvite { .. } => { emit(Event::Invite(Err("Mode lecture seule.".into()))); continue; }
                Command::JoinInvite { code, .. } => { emit(Event::InviteJoined { code: code.clone(), result: Err("Mode lecture seule.".into()) }); continue; }
                Command::CreateGuild { .. } => { emit(Event::GuildCreated(Err("Mode lecture seule.".into()))); continue; }
                Command::SendPoll { .. } => { emit(Event::PollSent(Err("Mode lecture seule : envoi désactivé.".into()))); continue; }
                Command::CreateThread { .. } => { emit(Event::ThreadCreated(Err("Mode lecture seule : création désactivée.".into()))); continue; }
                Command::SubmitJoinRequest { guild, .. } => { emit(Event::JoinRequestSent { guild: *guild, result: Err("Mode lecture seule.".into()) }); continue; }
                Command::EventRsvp { guild, event, on } => { emit(Event::EventRsvpFailed { guild: *guild, event: *event, on: *on }); continue; }
                Command::CreateEvent { .. } => { emit(Event::EventCreated(Err("Mode lecture seule.".into()))); continue; }
                Command::SalonApi { guild, genre, .. } => { emit(Event::Salon { guild: *guild, genre: genre.clone(), resultat: Err("Mode lecture seule.".into()) }); continue; }
                Command::Moderer { guild, user, genre, .. } => { emit(Event::Moderation { guild: *guild, user: *user, genre: genre.clone(), resultat: Err("Mode lecture seule.".into()) }); continue; }
                Command::GuildFlags { guild, ancien, .. } => { emit(Event::EcritureEchouee { message: "Mode lecture seule.".into(), applis: false, consents: false, flags: Some((*guild, *ancien)) }); continue; }
                Command::Consent { .. } => { emit(Event::EcritureEchouee { message: "Mode lecture seule.".into(), applis: false, consents: true, flags: None }); continue; }
                Command::SupprimerConnexion { .. } | Command::VisibiliteConnexion { .. } | Command::RevoquerApp { .. } => { emit(Event::EcritureEchouee { message: "Mode lecture seule.".into(), applis: true, consents: false, flags: None }); continue; }
                Command::AddFriend { .. } => { emit(Event::FriendRequest { result: Err("Mode lecture seule.".into()) }); continue; }
                _ => {}
            }
        }
        match c {
            Command::Track { event, props } => sci.track(&event, props),
            Command::MotDePasseOublie { login } => {
                let mut r = with_cap(api.req_anonyme("POST", "/auth/forgot")).json(&json!({ "login": login }));
                if let Some(f) = &fingerprint { r = r.header("x-fingerprint", f.clone()); }
                let resultat = api.call(r, true).await;
                emit(match resultat {
                    Ok(r) if r.ok() => Event::InstructionsEnvoyees,
                    Ok(r) => {
                        let v = r.json::<Value>().unwrap_or_default();
                        // Pour un téléphone, 70007 signifie que le code de vérification a été envoyé.
                        if v["code"].as_u64() == Some(70007) { Event::InstructionsEnvoyees }
                        else { captcha_of(&v, retry).unwrap_or_else(|| Event::LoginError(v["message"].as_str()
                            .unwrap_or("Impossible de demander la réinitialisation.").into())) }
                    }
                    Err(_) => Event::LoginError("Réseau indisponible.".into()),
                });
            }
            Command::Login { login, password } => {
                // comme le client officiel : empreinte anonyme d'abord (cookies + X-Fingerprint), puis connexion
                if fingerprint.is_none() {
                    if let Ok(r) = api.call(api.req_anonyme("GET", "/experiments?with_guild_experiments=true"), false).await {
                        fingerprint = r.json::<Value>().ok().and_then(|v| v["fingerprint"].as_str().map(String::from));
                        sci.set_fingerprint(fingerprint.clone());
                    }
                }
                let mut r = with_cap(api.req_anonyme("POST", "/auth/login"))
                    .json(&json!({ "login": login, "password": password, "undelete": false, "login_source": null, "gift_code_sku_id": null }));
                if let Some(f) = &fingerprint { r = r.header("x-fingerprint", f.clone()); }
                emit(login_result(api.call(r, true).await, retry));
            }
            Command::Mfa { ticket, code } => {
                let mut r = with_cap(api.req_anonyme("POST", "/auth/mfa/totp"))
                    .json(&json!({ "code": code, "ticket": ticket, "login_source": null, "gift_code_sku_id": null }));
                if let Some(f) = &fingerprint { r = r.header("x-fingerprint", f.clone()); }
                emit(login_result(api.call(r, true).await, retry));
            }
            Command::PatchProfile { body } => {
                let req = api.req("PATCH", "/users/@me/profile").json(&body);
                emit(match api.call(req, true).await {
                    Ok(r) if r.ok() => Event::ProfilEnregistre,
                    Ok(r) => Event::AccountError(format!("Modification du profil refusée ({}).", r.status)),
                    Err(err) => Event::AccountError(err),
                });
            }
            Command::PatchMe { body } => {
                let requete = api.req("PATCH", "/users/@me").json(&body);
                let resultat = match api.call(requete, true).await {
                    Ok(r) if r.ok() => {
                        let v: Value = r.json().unwrap_or_default();
                        if let Some(token) = v["token"].as_str() {
                            *api.token.lock().unwrap() = token.into();
                            emit(Event::JetonRenouvele(token.into()));
                        }
                        serde_json::from_value(v).map(Event::MeUpdated).unwrap_or_else(|_| Event::AccountError("Réponse illisible.".into()))
                    }
                    Ok(r) => {
                        let v: Value = r.json().unwrap_or_default();
                        if body.get("username").is_some() && v["errors"].get("password").is_some() { emit(Event::PasswordRequired); }
                        let message = v["errors"].as_object().and_then(|champs| champs.values().find_map(|c| c["_errors"][0]["message"].as_str()))
                            .or_else(|| v["message"].as_str()).map(String::from).unwrap_or_else(|| format!("Erreur {}", r.status));
                        Event::AccountError(message)
                    }
                    Err(e) => Event::AccountError(e),
                };
                emit(resultat);
            }
            Command::Connect { token: tk } => {
                *api.token.lock().unwrap() = tk.clone();
                let (gtx, grx) = tmpsc::unbounded_channel();
                gw_out = Some(gtx);
                let (gw, ev2, wake2, z, t2, sci2) = (cfg.gateway.clone(), ev.clone(), wake.clone(), cfg.official, t.clone(), sci.clone());
                let jeton = api.token.clone();
                let ps = proto_state.clone();
                tokio::spawn(async move { gateway(t2, gw, jeton, ev2, wake2, grx, z, sci2, ps).await });
            }
            Command::DemanderMembres { guild, ids } => {
                if let Some(g) = &gw_out {
                    let ids: Vec<String> = ids.iter().take(100).map(|i| i.0.to_string()).collect();
                    let _ = g.send(json!({ "op": 8, "d": { "guild_id": [guild.0.to_string()], "user_ids": ids, "presences": false } }));
                }
            }
            Command::Reveil => { if let Some(g) = &gw_out { let _ = g.send(json!({ "phx": "reveil" })); } }
            Command::Subscribe { guild } => {
                if let Some(g) = &gw_out {
                    let mut subs = serde_json::Map::new();
                    subs.insert(guild.0.to_string(), json!({ "typing": true, "threads": true, "activities": true }));
                    let _ = g.send(json!({ "op": 37, "d": { "subscriptions": subs } }));
                }
            }
            Command::SubscribeMembers { guild, channel, ranges } => {
                if let Some(g) = &gw_out {
                    let mut chans = serde_json::Map::new();
                    chans.insert(channel.0.to_string(), json!(ranges.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>()));
                    let mut subs = serde_json::Map::new();
                    subs.insert(guild.0.to_string(), json!({ "typing": true, "threads": true, "activities": true, "channels": chans }));
                    let _ = g.send(json!({ "op": 37, "d": { "subscriptions": subs } }));
                }
            }
            Command::GuildSettings { guild, muted, level } => {
                let mut b = serde_json::Map::new();
                if let Some(m) = muted { b.insert("muted".into(), json!(m)); if m { b.insert("mute_config".into(), json!({ "selected_time_window": -1, "end_time": null })); } }
                if let Some(l) = level { b.insert("message_notifications".into(), json!(l)); }
                let _ = api.call(api.req("PATCH", &format!("/users/@me/guilds/{}/settings", guild.0)).json(&Value::Object(b)), true).await;
            }
            Command::FetchInvite { code } => {
                let r = api.req("GET", &format!("/invites/{}?with_counts=true", urlenc(&code)));
                let result = match api.call(r, false).await {
                    Ok(r) if r.ok() => match r.json::<Value>() {
                        Ok(v) => Ok(InviteInfo {
                            code: code.clone(),
                            guild_id: v["guild"]["id"].as_str().and_then(|s| s.parse().ok()).map(Id),
                            name: v["guild"]["name"].as_str().or_else(|| v["channel"]["name"].as_str()).unwrap_or("Serveur").into(),
                            icon: v["guild"]["icon"].as_str().map(String::from),
                            description: v["guild"]["description"].as_str().map(String::from),
                            online: v["approximate_presence_count"].as_u64().unwrap_or(0) as u32,
                            members: v["approximate_member_count"].as_u64().unwrap_or(0) as u32,
                            banner: v["guild"]["banner"].as_str().map(String::from),
                            channel: v["channel"]["id"].as_str().and_then(|s| s.parse().ok()).map(|c| (Id(c), v["channel"]["type"].as_u64().unwrap_or(0) as u8)),
                        }),
                        Err(_) => Err("Réponse illisible.".to_string()),
                    },
                    Ok(r) if r.status == 404 => Err("Cette invitation est invalide ou a expiré.".to_string()),
                    Ok(r) => Err(r.json::<Value>().ok().and_then(|v| v["message"].as_str().map(String::from)).unwrap_or_else(|| format!("Erreur {}", r.status))),
                    Err(e) => Err(format!("Réseau : {e}")),
                };
                emit(Event::InvitePreview { code, result });
            }
            Command::FetchGuildProfile { guild } => {
                let r = api.req("GET", &format!("/guilds/{}/profile", guild.0));
                let result = match api.call(r, false).await {
                    Ok(r) if r.ok() => match r.json::<Value>() {
                        Ok(v) => Ok(parse_guild_profile(&v)),
                        Err(_) => Err("Réponse illisible.".to_string()),
                    },
                    Ok(r) => Err(format!("Erreur {}", r.status)),
                    Err(e) => Err(format!("Réseau : {e}")),
                };
                emit(Event::GuildProfile { guild, result });
            }
            Command::JoinInvite { code, session_id, location, guild, channel } => {
                let ctx = ident::b64(join_context(&location, guild, channel).to_string().as_bytes());
                let r = with_cap(api.req("POST", &format!("/invites/{}", urlenc(&code)))).header("x-context-properties", ctx)
                    .json(&json!({ "session_id": session_id }));
                let result = match api.call(r, true).await {
                    Ok(r) if r.ok() => {
                        let v = r.json::<Value>().unwrap_or_default();
                        let gid = v["guild"]["id"].as_str().and_then(|s| s.parse().ok()).map(Id);
                        // serveur à formulaire (supposé : `show_verification_form`, ou candidature `join_request` déjà là) : pas de GUILD_CREATE
                        let statut = v["join_request"]["application_status"].as_str().map(String::from);
                        if v["show_verification_form"].as_bool() == Some(true) || statut.is_some() {
                            emit(Event::InviteForm { code, guild_id: gid, name: v["guild"]["name"].as_str().unwrap_or("Serveur").into(), icon: v["guild"]["icon"].as_str().map(String::from), status: statut });
                            continue;
                        }
                        Ok(gid)
                    }
                    Ok(r) => {
                        let v: Value = r.json().unwrap_or_default();
                        if let Some(e) = captcha_of(&v, retry) { emit(e); continue; }
                        Err(v["message"].as_str().map(String::from).unwrap_or_else(|| format!("Erreur {}", r.status)))
                    }
                    Err(e) => Err(format!("Réseau : {e}")),
                };
                emit(Event::InviteJoined { code, result });
            }
            Command::FetchVerification { guild, code, with_guild } => {
                let mut chemin = format!("/guilds/{}/member-verification?with_guild={with_guild}", guild.0);
                if let Some(c) = &code { chemin.push_str(&format!("&invite_code={}", urlenc(c))); }
                let result = match api.call(api.req("GET", &chemin), false).await {
                    Ok(r) if r.ok() => r.json::<Value>().map(|v| Verification::depuis(&v)).map_err(|_| "Réponse illisible.".to_string()),
                    Ok(r) => Err(r.json::<Value>().ok().and_then(|v| v["message"].as_str().map(String::from)).unwrap_or_else(|| format!("Erreur {}", r.status))),
                    Err(e) => Err(format!("Réseau : {e}")),
                };
                emit(Event::Verification { guild, result });
            }
            Command::SubmitJoinRequest { guild, version, fields } => {
                let corps = json!({ "version": version, "form_fields": fields });
                let envoyer = || api.call(api.req("PUT", &format!("/guilds/{}/requests/@me", guild.0)).json(&corps), true);
                let lire = |r: Result<HttpResp, String>| match r {
                    Ok(r) if r.ok() => Ok(r.json::<Value>().ok().and_then(|v| v["application_status"].as_str().map(String::from)).unwrap_or_else(|| "SUBMITTED".into())),
                    Ok(r) => Err(r.json::<Value>().ok().and_then(|v| v["message"].as_str().map(String::from)).unwrap_or_else(|| format!("Erreur {}", r.status))),
                    Err(e) => Err(format!("Réseau : {e}")),
                };
                let mut result = lire(envoyer().await);
                // ancienne candidature refusée encore enregistrée : l'officiel la retire puis renvoie la nouvelle
                if let Err(m) = &result {
                    let m = m.to_lowercase();
                    if m.contains("révoquer") || m.contains("revoke") {
                        // « Reset Guild Join Request » (POST, docs.discord.food) remet la candidature à zéro ; DELETE en repli
                        let chemin = format!("/guilds/{}/requests/@me", guild.0);
                        let mut remis = matches!(api.call(api.req("POST", &chemin), true).await, Ok(r) if r.ok());
                        if !remis { remis = matches!(api.call(api.req("DELETE", &chemin), true).await, Ok(r) if r.ok()); }
                        if remis { result = lire(envoyer().await); }
                    }
                }
                // refus persistant : délai d'attente avant de pouvoir repostuler (GET …/requests/@me/cooldown, en secondes)
                if result.is_err() {
                    if let Ok(r) = api.call(api.req("GET", &format!("/guilds/{}/requests/@me/cooldown", guild.0)), false).await {
                        let s = r.json::<Value>().ok().and_then(|v| v["cooldown"].as_u64()).unwrap_or(0);
                        if r.ok() && s > 0 {
                            let attente = if s >= 3600 { format!("{} h", (s + 3599) / 3600) } else { format!("{} min", (s + 59) / 60) };
                            result = Err(format!("Tu pourras postuler à nouveau dans {attente}."));
                        }
                    }
                }
                emit(Event::JoinRequestSent { guild, result });
            }
            Command::WithdrawJoinRequest { guild } => {
                let result = match api.call(api.req("DELETE", &format!("/guilds/{}/requests/@me", guild.0)), true).await {
                    Ok(r) if r.ok() => Ok(()),
                    Ok(r) => Err(r.json::<Value>().ok().and_then(|v| v["message"].as_str().map(String::from)).unwrap_or_else(|| format!("Erreur {}", r.status))),
                    Err(e) => Err(format!("Réseau : {e}")),
                };
                emit(Event::JoinRequestWithdrawn { guild, result });
            }
            Command::FetchEvents { guild } => {
                let r = api.req("GET", &format!("/guilds/{}/scheduled-events?with_user_count=true", guild.0));
                let events = match api.call(r, false).await {
                    Ok(r) if r.ok() => r.json::<Value>().ok().and_then(|v| serde_json::from_value::<Vec<GuildEvent>>(v).ok()),
                    _ => None,
                };
                emit(Event::GuildEvents { guild, events });
            }
            Command::EventRsvp { guild, event, on } => {
                let path = format!("/guilds/{}/scheduled-events/{}/users/@me", guild.0, event.0);
                let r = if on { api.req("PUT", &path).json(&json!({})) } else { api.req("DELETE", &path) };
                let ok = matches!(api.call(r, true).await, Ok(r) if r.ok());
                if !ok { emit(Event::EventRsvpFailed { guild, event, on }); }
            }
            Command::CreateEvent { guild, body } => {
                // X-Context-Properties : supposé, comme l'appli mobile (emplacement « Guild Events »)
                let ctx = ident::b64(json!({ "location": "Guild Events" }).to_string().as_bytes());
                let r = with_cap(api.req("POST", &format!("/guilds/{}/scheduled-events", guild.0))).header("x-context-properties", ctx).json(&body);
                let result = match api.call(r, true).await {
                    Ok(r) if r.ok() => Ok(()),
                    Ok(r) => {
                        let v: Value = r.json().unwrap_or_default();
                        if let Some(e) = captcha_of(&v, retry) { emit(e); continue; }
                        Err(v["message"].as_str().map(String::from).unwrap_or_else(|| format!("Erreur {}", r.status)))
                    }
                    Err(e) => Err(format!("Réseau : {e}")),
                };
                emit(Event::EventCreated(result));
            }
            Command::CreateGuild { name, icon, template } => {
                let body = create_guild_body(&name, icon.as_deref(), &template);
                let ctx = ident::b64(json!({ "location": "Add Guild Modal" }).to_string().as_bytes());
                let r = with_cap(api.req("POST", "/guilds")).header("x-context-properties", ctx).json(&body);
                let result = match api.call(r, true).await {
                    Ok(r) if r.ok() => Ok(r.json::<Value>().ok().and_then(|v| v["id"].as_str().and_then(|s| s.parse().ok()).map(Id))),
                    Ok(r) => {
                        let v: Value = r.json().unwrap_or_default();
                        if let Some(e) = captcha_of(&v, retry) { emit(e); continue; }
                        Err(create_guild_error(r.status, &v))
                    }
                    Err(e) => Err(format!("Réseau : {e}")),
                };
                emit(Event::GuildCreated(result));
            }
            Command::ChannelSettings { guild, channel, mute_secs, level } => {
                // docs.discord.food (User guild settings) : channel_overrides = { id: { muted, mute_config, message_notifications } }
                let mut o = serde_json::Map::new();
                o.insert("channel_id".into(), json!(channel.0.to_string()));
                if let Some(s) = mute_secs {
                    o.insert("muted".into(), json!(s != 0));
                    if s == 0 { o.insert("mute_config".into(), Value::Null); }
                    else {
                        let end = if s < 0 { Value::Null } else { json!(iso_in(s)) };
                        o.insert("mute_config".into(), json!({ "end_time": end, "selected_time_window": s }));
                    }
                }
                if let Some(l) = level { o.insert("message_notifications".into(), json!(l)); }
                let body = json!({ "channel_overrides": { channel.0.to_string(): Value::Object(o) } });
                let path = match guild { Some(g) => format!("/users/@me/guilds/{}/settings", g.0), None => "/users/@me/guilds/@me/settings".to_string() };
                let _ = api.call(api.req("PATCH", &path).json(&body), true).await;
            }
            Command::AcceptRequest { channel } => {
                let r = api.req("PUT", &format!("/channels/{}/recipients/@me", channel.0)).json(&json!({ "consent_status": 2 }));
                let _ = api.call(r, true).await;
            }
            Command::RejectRequest { channel } => {
                let _ = api.call(api.req("DELETE", &format!("/channels/{}/recipients/@me", channel.0)), true).await;
            }
            Command::CloseDm { channel } => {
                let _ = api.call(api.req("DELETE", &format!("/channels/{}?silent=false", channel.0)), true).await;
            }
            Command::CreateInvite { channel, guild, max_age, max_uses, location } => {
                let ctx = ident::b64(join_context(&location, guild, Some((channel, 0))).to_string().as_bytes());
                let r = api.req("POST", &format!("/channels/{}/invites", channel.0)).header("x-context-properties", ctx)
                    .json(&invite_body(max_age, max_uses));
                let res = match api.call(r, true).await {
                    Ok(r) if r.ok() => r.json::<Value>().ok().and_then(|v| v["code"].as_str().map(String::from)).ok_or_else(|| "Réponse illisible".to_string()),
                    Ok(r) => Err(r.json::<Value>().ok().and_then(|v| v["message"].as_str().map(String::from)).unwrap_or_else(|| format!("Erreur {}", r.status))),
                    Err(e) => Err(e),
                };
                emit(Event::Invite(res));
            }
            Command::SetStatus { status, custom } => {
                let mut acts = vec![];
                if let Some(t) = custom.as_ref().filter(|t| !t.is_empty()) { acts.push(json!({ "type": 4, "name": "Custom Status", "state": t })); }
                if let Some(g) = &gw_out { let _ = g.send(json!({ "op": 3, "d": { "status": status, "since": 0, "activities": acts, "afk": false } })); }
                // réglages persistants (PreloadedUserSettings.status) : fusion avec l'état courant, jamais d'écrasement
                let edits = proto::statut_edits(&status, custom.as_deref());
                ecrire_proto(&api, &proto_state, &edits, &ev, &wake).await;
            }
            Command::ProtoEdit { edits } => ecrire_proto(&api, &proto_state, &edits, &ev, &wake).await,
            Command::SetGuildFolders { layout, connus } => {
                let nouveau: Vec<proto::Dossier> = layout.iter().map(dossier_depuis_modele).collect();
                let connus: std::collections::HashSet<u64> = connus.iter().map(|i| i.0).collect();
                let calcul = move |ancien: &[u8]| -> Option<(Vec<u8>, Vec<u32>)> {
                    let neuf = proto::ecrire_dossiers(ancien, &nouveau, &|g| connus.contains(&g))?;
                    // garde-fou : rien en dehors de guild_folders ne doit avoir bougé, sinon on n'écrit pas
                    if !proto::identique_hors_champ(ancien, &neuf, proto::CHAMP_DOSSIERS) { return None; }
                    Some((neuf, vec![proto::CHAMP_DOSSIERS]))
                };
                ecrire_proto_avec(&api, &proto_state, &calcul, &ev, &wake).await
            }
            Command::SetFavoris { favoris } => {
                let calcul = move |ancien: &[u8]| -> Option<(Vec<u8>, Vec<u32>)> {
                    let neuf = proto::ecrire_favoris(ancien, &favoris)?;
                    // garde-fou : rien en dehors de favorites ne doit avoir bougé, sinon on n'écrit pas
                    if !proto::identique_hors_champ(ancien, &neuf, proto::CHAMP_FAVORIS) { return None; }
                    Some((neuf, vec![proto::CHAMP_FAVORIS]))
                };
                ecrire_proto_avec(&api, &proto_state, &calcul, &ev, &wake).await
            }
            Command::GuildSettingsBody { guild, body } => {
                let _ = api.call(api.req("PATCH", &format!("/users/@me/guilds/{}/settings", guild.0)).json(&body), true).await;
            }
            Command::ProtoIds { path, ajouter, retirer } => {
                let calcul = move |ancien: &[u8]| proto::editer_ids(ancien, &path, &ajouter, &retirer);
                ecrire_proto_avec(&api, &proto_state, &calcul, &ev, &wake).await
            }
            Command::Consent { grant, revoke } => {
                let r = api.req("POST", "/users/@me/consent").json(&json!({ "grant": grant, "revoke": revoke }));
                let echec = match api.call(r, true).await {
                    Ok(r) if r.ok() => None,
                    Ok(r) => Some(format!("Consentement refusé ({}).", r.status)),
                    Err(e) => Some(e),
                };
                if let Some(message) = echec { emit(Event::EcritureEchouee { message, applis: false, consents: true, flags: None }); }
            }
            Command::GuildFlags { guild, flags, ancien } => {
                let r = api.req("PATCH", &format!("/users/@me/guilds/{}/settings", guild.0)).json(&json!({ "flags": flags }));
                let echec = match api.call(r, true).await {
                    Ok(r) if r.ok() => None,
                    Ok(r) => Some(format!("Réglage refusé ({}).", r.status)),
                    Err(e) => Some(e),
                };
                if let Some(message) = echec { emit(Event::EcritureEchouee { message, applis: false, consents: false, flags: Some((guild, ancien)) }); }
            }
            Command::SupprimerConnexion { kind, id } => {
                let chemin = format!("/users/@me/connections/{}/{}", chemin_seg(&kind), chemin_seg(&id));
                let echec = match api.call(api.req("DELETE", &chemin), true).await {
                    Ok(r) if r.ok() => None,
                    Ok(r) => Some(format!("Retrait refusé ({}).", r.status)),
                    Err(e) => Some(e),
                };
                if let Some(message) = echec { emit(Event::EcritureEchouee { message, applis: true, consents: false, flags: None }); }
            }
            Command::VisibiliteConnexion { kind, id, visible } => {
                let chemin = format!("/users/@me/connections/{}/{}", chemin_seg(&kind), chemin_seg(&id));
                let r = api.req("PATCH", &chemin).json(&json!({ "visibility": visible as u8 }));
                let echec = match api.call(r, true).await {
                    Ok(r) if r.ok() => None,
                    Ok(r) => Some(format!("Modification refusée ({}).", r.status)),
                    Err(e) => Some(e),
                };
                if let Some(message) = echec { emit(Event::EcritureEchouee { message, applis: true, consents: false, flags: None }); }
            }
            Command::RevoquerApp { id } => {
                let echec = match api.call(api.req("DELETE", &format!("/oauth2/tokens/{}", chemin_seg(&id))), true).await {
                    Ok(r) if r.ok() => None,
                    Ok(r) => Some(format!("Retrait refusé ({}).", r.status)),
                    Err(e) => Some(e),
                };
                if let Some(message) = echec { emit(Event::EcritureEchouee { message, applis: true, consents: false, flags: None }); }
            }
            Command::FetchConsents => {
                let (r, a, ev2, wake2) = (api.req("GET", "/users/@me/consent"), api.clone(), ev.clone(), wake.clone());
                tokio::spawn(async move {
                    let res = match a.call(r, false).await {
                        Ok(r) if r.ok() => r.json::<Value>().map_err(|_| "Réponse illisible.".to_string()).map(|v| {
                            v.as_object().map(|o| o.iter().filter_map(|(k, x)| x["consented"].as_bool().map(|b| (k.clone(), b))).collect()).unwrap_or_default()
                        }),
                        Ok(r) => Err(format!("Erreur {}", r.status)),
                        Err(e) => Err(e),
                    };
                    let _ = ev2.send(Event::Consents(res)); wake2();
                });
            }
            Command::FetchApplis => {
                for chemin in ["/users/@me/connections", "/oauth2/tokens"] {
                    let (r, a, ev2, wake2) = (api.req("GET", chemin), api.clone(), ev.clone(), wake.clone());
                    tokio::spawn(async move {
                        let res = match a.call(r, false).await {
                            Ok(r) if r.ok() => r.json::<Value>().map_err(|_| "Réponse illisible.".to_string()),
                            Ok(r) => Err(format!("Chargement refusé ({}).", r.status)),
                            Err(e) => Err(e),
                        };
                        let _ = ev2.send(if chemin == "/oauth2/tokens" { Event::AppsAutorisees(res.map(|v| lire_apps_autorisees(&v))) } else { Event::Connexions(res.map(|v| lire_connexions(&v))) });
                        wake2();
                    });
                }
            }
            Command::Ignore { user, ignore } => {
                let r = api.req(if ignore { "PUT" } else { "DELETE" }, &format!("/users/@me/relationships/{}/ignore", user.0));
                let r = if ignore { r.json(&json!({})) } else { r };
                match api.call(r, true).await {
                    Ok(r) if r.ok() => {}
                    Ok(r) => emit(Event::SettingsError(format!("Action refusée ({}).", r.status))),
                    Err(e) => emit(Event::SettingsError(e)),
                }
            }
            Command::Bloquer { user, bloquer } => {
                let r = api.req(if bloquer { "PUT" } else { "DELETE" }, &format!("/users/@me/relationships/{}", user.0));
                let r = if bloquer { r.json(&json!({ "type": 2 })) } else { r };
                match api.call(r, true).await {
                    Ok(r) if r.ok() => {}
                    Ok(r) => emit(Event::SettingsError(format!("Action refusée ({}).", r.status))),
                    Err(e) => emit(Event::SettingsError(e)),
                }
            }
            Command::PatchMembre { guild, body } => {
                let req = api.req("PATCH", &format!("/guilds/{}/members/@me", guild.0)).json(&body);
                let result = match api.call(req, true).await {
                    Ok(r) if r.ok() => Ok(()),
                    Ok(r) => {
                        let v: Value = r.json().unwrap_or_default();
                        Err(v["message"].as_str().map(String::from).unwrap_or_else(|| format!("Modification refusée ({}).", r.status)))
                    }
                    Err(e) => Err(e),
                };
                emit(Event::MembreModifie { guild, result });
            }
            Command::FetchMentions => {
                let (r, a, ev2, wake2) = (api.req("GET", "/users/@me/mentions?limit=25&roles=true&everyone=true"), api.clone(), ev.clone(), wake.clone());
                tokio::spawn(async move {
                    let list: Vec<Message> = match a.call(r, false).await {
                        Ok(r) if r.ok() => r.json::<Vec<Value>>().unwrap_or_default().into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect(),
                        _ => vec![],
                    };
                    let _ = ev2.send(Event::Mentions(list)); wake2();
                });
            }
            Command::FetchPicker { key, path } => {
                let (r, a, ev2, wake2) = (api.req("GET", &path), api.clone(), ev.clone(), wake.clone());
                tokio::spawn(async move {
                    let data = match a.call(r, false).await { Ok(r) if r.ok() => r.json::<Value>().ok(), _ => None };
                    let _ = ev2.send(Event::Picker { key, data }); wake2();
                });
            }
            Command::FetchSessions => {
                let (r, a, ev2, wake2) = (api.req("GET", "/auth/sessions"), api.clone(), ev.clone(), wake.clone());
                tokio::spawn(async move { let _ = ev2.send(Event::Sessions(lire_sessions(&a, r).await)); wake2(); });
            }
            Command::LogoutSessions { hashes } => {
                let (w, a, ev2, wake2) = (api.req("POST", "/auth/sessions/logout").json(&json!({ "session_id_hashes": hashes })), api.clone(), ev.clone(), wake.clone());
                let liste = api.req("GET", "/auth/sessions");
                tokio::spawn(async move {
                    let res = match a.call(w, true).await {
                        Ok(r) if r.ok() => lire_sessions(&a, liste).await,
                        Ok(r) => Err(format!("Déconnexion refusée ({}).", r.status)),
                        Err(e) => Err(e),
                    };
                    let _ = ev2.send(Event::Sessions(res)); wake2();
                });
            }
            Command::Logout { jeton } => {
                let r = api.req_anonyme("POST", "/auth/logout").header("authorization", jeton);
                let _ = api.call(r.json(&json!({ "provider": null, "voip_provider": null })), true).await;
            }
            Command::LeaveGuild { guild } => {
                let _ = api.call(api.req("DELETE", &format!("/users/@me/guilds/{}", guild.0)).json(&json!({ "lurking": false })), true).await;
            }
            Command::Moderer { guild, user, genre, methode, chemin, corps, raison } => {
                // seuls les chemins de modération de membres sont acceptés
                let permis = chemin.starts_with(&format!("/guilds/{}/members/", guild.0)) || chemin.starts_with(&format!("/guilds/{}/bans/", guild.0));
                let resultat = if !permis { Err("Action refusée.".to_string()) } else {
                    let mut r = api.req(methode, &chemin);
                    if let Some(raison) = raison.filter(|r| !r.is_empty()) { r = r.header("x-audit-log-reason", raison); }
                    if let Some(c) = &corps { r = r.json(c); }
                    match api.call(r, true).await {
                        Ok(resp) if resp.ok() => Ok(()),
                        Ok(resp) => Err(resp.json::<Value>().ok().and_then(|v| v["message"].as_str().map(String::from)).unwrap_or_else(|| format!("Action refusée ({}).", resp.status))),
                        Err(e) => Err(e),
                    }
                };
                emit(Event::Moderation { guild, user, genre, resultat });
            }
            Command::SalonApi { guild, genre, methode, chemin, corps, raison } => {
                let resultat = if !chemin_salon_permis(guild, methode, &chemin) { Err("Action refusée.".to_string()) } else {
                    let mut r = api.req(methode, &chemin);
                    if let Some(raison) = raison.filter(|r| !r.is_empty()) { r = r.header("x-audit-log-reason", raison); }
                    if let Some(c) = &corps { r = r.json(c); }
                    match api.call(r, true).await {
                        Ok(resp) if resp.ok() => Ok(resp.json::<Value>().ok().and_then(|v| serde_json::from_value::<Channel>(v).ok())),
                        Ok(resp) => Err(resp.json::<Value>().ok().and_then(|v| v["message"].as_str().map(String::from)).unwrap_or_else(|| format!("Action refusée ({}).", resp.status))),
                        Err(e) => Err(e),
                    }
                };
                emit(Event::Salon { guild, genre, resultat });
            }
            Command::AckBulk { acks } => {
                for chunk in acks.chunks(100) {
                    let rs: Vec<Value> = chunk.iter().map(|(c, m)| json!({ "channel_id": c.0.to_string(), "message_id": m.0.to_string(), "read_state_type": 0 })).collect();
                    let _ = api.call(api.req("POST", "/read-states/ack-bulk").json(&json!({ "read_states": rs })), true).await;
                }
            }
            Command::Ack { channel, message } => {
                // last_viewed : jours depuis l'époque Discord (2015-01-01), comme dans read_state
                let days = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64 - 1_420_070_400) / 86_400;
                let r = api.req("POST", &format!("/channels/{}/messages/{}/ack", channel.0, message.0)).json(&json!({ "token": null, "last_viewed": days }));
                let a = api.clone();
                tokio::spawn(async move { let _ = a.call(r, true).await; });
            }
            Command::FetchMessages { channel, before } => {
                let mut path = format!("/channels/{}/messages?limit=50", channel.0);
                if let Some(b) = before { path += &format!("&before={}", b.0); }
                let (r, a, ev2, wake2) = (api.req("GET", &path), api.clone(), ev.clone(), wake.clone());
                tokio::spawn(async move {
                    // lecture message par message : un format inattendu n'efface pas toute la conversation
                    let r = a.call(r, false).await;
                    let messages = match r.as_ref().map(|r| (r.status, r.json::<Vec<Value>>())) {
                        Ok((_, Ok(list))) => list.into_iter().filter_map(|v| match serde_json::from_value::<Message>(v.clone()) {
                            Ok(m) => Some(m),
                            Err(e) => { diag::report("message illisible", &format!("{e}\n{}", v.to_string().chars().take(1500).collect::<String>())); None }
                        }).collect(),
                        Ok((st, Err(e))) => { diag::report("liste de messages illisible", &format!("HTTP {st} : {e}")); vec![] }
                        Err(e) => { log::warn!("chargement des messages : {e}"); vec![] } // réseau coupé : pas un incident
                    };
                    let _ = ev2.send(Event::Messages { channel, before, messages }); wake2();
                });
            }
            Command::SendMessage { channel, content, nonce, reply_to, sticker, no_ping } => {
                let body = CreateMessage { content, sticker_ids: sticker.into_iter().collect(), nonce: Some(Value::String(nonce.clone())), tts: false, flags: 0, allowed_mentions: phx_model::allowed_mentions(no_ping),
                    message_reference: reply_to.map(|m| MessageReference { kind: 0, message_id: Some(m), channel_id: Some(channel), guild_id: None }) };
                let r = with_cap(api.req("POST", &format!("/channels/{}/messages", channel.0))).json(&body);
                let (a, ev2, wake2) = (api.clone(), ev.clone(), wake.clone());
                tokio::spawn(async move {
                    // une seule tentative : un 429 de mode lent ne doit pas renvoyer le message tout seul plus tard
                    let mut rep = a.call_once(r.clone(), true).await;
                    if let Ok(x) = &rep {
                        if x.status == 429 && slowmode_retry(&x.json::<Value>().unwrap_or_default()).is_none() {
                            // 429 ordinaire : attente indiquée puis une nouvelle tentative, comme `call`
                            let ra = x.header("retry-after").and_then(|v| v.parse::<f32>().ok()).unwrap_or(5.0).min(60.0);
                            tokio::time::sleep(std::time::Duration::from_secs_f32(ra + 0.25)).await;
                            rep = a.call_once(r, true).await;
                        }
                    }
                    let e = match rep {
                        Ok(r) if r.ok() => match r.json::<Message>() { Ok(m) => Event::MessageSent { nonce, message: Box::new(m) }, Err(_) => Event::SendFailed { nonce } },
                        Ok(r) if r.status == 429 && slowmode_retry(&r.json::<Value>().unwrap_or_default()).is_some() =>
                            Event::SlowMode { nonce, retry_after: slowmode_retry(&r.json::<Value>().unwrap_or_default()).unwrap_or(1.0) },
                        Ok(r) => r.json::<Value>().ok().and_then(|v| captcha_of(&v, retry)).unwrap_or(Event::SendFailed { nonce }),
                        Err(_) => Event::SendFailed { nonce },
                    };
                    let _ = ev2.send(e); wake2();
                });
            }
            Command::SendFiles { channel, content, nonce, files, reply_to, no_ping } => {
                let (a, ev2, wake2) = (api.clone(), ev.clone(), wake.clone());
                tokio::spawn(async move {
                    let r = upload::send(&a, channel, content, nonce.clone(), files, reply_to, no_ping, with_cap).await;
                    let _ = ev2.send(upload::outcome(nonce, r, retry)); wake2();
                });
            }
            Command::EditMessage { channel, message, content } => {
                let _ = api.call(api.req("PATCH", &format!("/channels/{}/messages/{}", channel.0, message.0)).json(&json!({ "content": content })), true).await;
            }
            Command::DeleteMessage { channel, message } => {
                let _ = api.call(api.req("DELETE", &format!("/channels/{}/messages/{}", channel.0, message.0)), true).await;
            }
            Command::React { channel, message, emoji, add } => {
                let path = format!("/channels/{}/messages/{}/reactions/{}/@me?location=Message&type=0", channel.0, message.0, urlencode(&emoji));
                let _ = api.call(api.req(if add { "PUT" } else { "DELETE" }, &path), true).await;
            }
            Command::FetchImage { url } => {
                let (ev2, wake2, t2) = (ev.clone(), wake.clone(), t.clone());
                let chemin = url.split('?').next().unwrap_or(&url);
                // Les anciennes vignettes .gif ont été mises en cache après conversion en PNG.
                let variante = if chemin.to_ascii_lowercase().ends_with(".gif") { "-gif" } else { "" };
                let file = cfg.cache_dir.as_ref().map(|d| d.join(format!("{:016x}{variante}", fnv(chemin))));
                // CDN : pas d'en-tête d'authentification ni d'identité, comme le chargeur d'images de l'appli
                let ua = if cfg.official { ident::UA } else { "DiscordPhoenix/0.1" };
                tokio::spawn(async move {
                    if let Some(b) = file.as_ref().and_then(|f| std::fs::read(f).ok()) { let _ = ev2.send(Event::Image { url, bytes: Some(b) }); wake2(); return; }
                    let bytes = match t2.http(HttpReq::new("GET", url.clone()).header("user-agent", ua).header("accept", IMAGE_ACCEPT)).await { Ok(r) if r.ok() => Some(r.body), _ => None };
                    if let (Some(f), Some(b)) = (&file, &bytes) { let tmp = f.with_extension("tmp"); if std::fs::write(&tmp, b).is_ok() { let _ = std::fs::rename(tmp, f); } }
                    let _ = ev2.send(Event::Image { url, bytes }); wake2();
                });
            }
            Command::FetchMedia { url, path } => {
                let (ev2, wake2, t2) = (ev.clone(), wake.clone(), t.clone());
                let ua = if cfg.official { ident::UA } else { "DiscordPhoenix/0.1" };
                tokio::spawn(async move {
                    if std::fs::metadata(&path).map(|m| m.len() > 0).unwrap_or(false) { let _ = ev2.send(Event::Media { url, path: Some(path) }); wake2(); return; }
                    if let Some(d) = path.parent() { let _ = std::fs::create_dir_all(d); }
                    let ok = match t2.http(HttpReq::new("GET", url.clone()).header("user-agent", ua)).await {
                        Ok(r) if r.ok() && !r.body.is_empty() => {
                            let tmp = path.with_extension("part");
                            std::fs::write(&tmp, &r.body).is_ok() && std::fs::rename(&tmp, &path).is_ok()
                        }
                        _ => false,
                    };
                    let _ = ev2.send(Event::Media { url, path: ok.then_some(path) }); wake2();
                });
            }
            Command::FetchPreview { channel } => {
                // plafond de session : 200 salons, par lots de 100 au plus
                let first = {
                    let mut p = previews.lock().unwrap();
                    if p.1 >= PRELOAD_MAX { continue; }
                    p.1 += 1; p.0.push(channel); p.0.len() == 1
                };
                if !first { continue; }
                let (a, ev2, wake2, pv) = (api.clone(), ev.clone(), wake.clone(), previews.clone());
                tokio::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
                    loop {
                        let batch: Vec<Id> = { let mut p = pv.lock().unwrap(); let n = p.0.len().min(100); p.0.drain(..n).collect() };
                        if batch.is_empty() { break; }
                        let ids: Vec<String> = batch.iter().map(|c| c.0.to_string()).collect();
                        let r = a.req("POST", "/channels/preload-messages").json(&json!({ "channels": ids }));
                        let list: Vec<Value> = match a.call(r, false).await {
                            Ok(r) if r.ok() => r.json().unwrap_or_default(),
                            Ok(r) if r.status >= 500 => { log::warn!("aperçus des MP : HTTP {}", r.status); vec![] } // panne passagère côté Discord
                            Ok(r) => { diag::report("aperçus des MP", &format!("HTTP {}", r.status)); vec![] }
                            Err(e) => { log::warn!("aperçus des MP : {e}"); vec![] }
                        };
                        let mut got = HashSet::new();
                        for v in list {
                            if let Ok(m) = serde_json::from_value::<Message>(v) { got.insert(m.channel_id); let _ = ev2.send(Event::Preview { channel: m.channel_id, message: Some(m) }); }
                        }
                        for c in batch { if !got.contains(&c) { let _ = ev2.send(Event::Preview { channel: c, message: None }); } }
                        wake2();
                    }
                });
            }
            Command::FetchLastMessage { channel } => {
                let (r, a, ev2, wake2) = (api.req("GET", &format!("/channels/{}/messages?limit=1", channel.0)), api.clone(), ev.clone(), wake.clone());
                tokio::spawn(async move {
                    let m = match a.call(r, false).await {
                        Ok(r) if r.ok() => r.json::<Vec<Value>>().ok().and_then(|l| l.into_iter().next()).and_then(|v| serde_json::from_value::<Message>(v).ok()),
                        Ok(r) => { log::warn!("aperçu de la demande de MP : HTTP {}", r.status); None }
                        Err(e) => { log::warn!("aperçu de la demande de MP : {e}"); None }
                    };
                    let _ = ev2.send(Event::Preview { channel, message: m }); wake2();
                });
            }
            Command::MarkUnread { channel, message } => {
                let r = api.req("POST", &format!("/channels/{}/messages/{}/ack", channel.0, message.0)).json(&json!({ "manual": true, "mention_count": 0 }));
                let _ = api.call(r, true).await;
            }
            Command::WithCaptcha { .. } => {}
            Command::FetchProfile { user, guild } => {
                let mut path = format!("/users/{}/profile?with_mutual_guilds=true&with_mutual_friends=true&with_mutual_friends_count=true", user.0);
                if let Some(g) = guild { path += &format!("&guild_id={}", g.0); }
                let (r, a, ev2, wake2) = (api.req("GET", &path), api.clone(), ev.clone(), wake.clone());
                tokio::spawn(async move {
                    let profile = match a.call(r, false).await {
                        Ok(r) if r.ok() => match r.json::<UserProfile>() { Ok(p) => Some(Box::new(p)), Err(e) => { diag::report("profil illisible", &e.to_string()); None } },
                        _ => None,
                    };
                    // amis en commun absents du profil : liste dédiée (GET /users/{id}/relationships, comme le client officiel)
                    let mut profile = profile;
                    if let Some(p) = profile.as_mut().filter(|p| p.mutual_friends.is_empty()) {
                        if let Ok(r) = a.call(a.req("GET", &format!("/users/{}/relationships", user.0)), false).await {
                            if r.ok() {
                                let amis: Vec<User> = r.json::<Vec<serde_json::Value>>().unwrap_or_default().into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect();
                                if !amis.is_empty() { p.mutual_friends_count = Some(amis.len() as u32); p.mutual_friends = amis; }
                            }
                        }
                    }
                    let _ = ev2.send(Event::Profile { user, guild, profile }); wake2();
                });
            }
            Command::FetchProfileEffects => {
                let (r, a, ev2, wake2) = (api.req("GET", "/user-profile-effects"), api.clone(), ev.clone(), wake.clone());
                tokio::spawn(async move {
                    let liste = match a.call(r, false).await {
                        Ok(r) if r.ok() => r.json::<ProfileEffectList>().ok().map(|l| l.profile_effect_configs),
                        _ => None,
                    };
                    let _ = ev2.send(Event::ProfileEffects(liste)); wake2();
                });
            }
            Command::AddFriend { username } => {
                let name = username.trim().trim_start_matches('@').to_lowercase();
                let r = with_cap(api.req("POST", "/users/@me/relationships")).json(&json!({ "username": name, "discriminator": null }));
                let result = match api.call(r, true).await {
                    Ok(r) if r.ok() => Ok(name),
                    Ok(r) => {
                        let v: Value = r.json().unwrap_or_default();
                        if let Some(e) = captcha_of(&v, retry) { emit(e); continue; }
                        Err(friend_error(&v))
                    }
                    Err(e) => Err(format!("Réseau : {e}")),
                };
                emit(Event::FriendRequest { result });
            }
            Command::AcceptFriend { user } => {
                let _ = api.call(api.req("PUT", &format!("/users/@me/relationships/{}", user.0)).json(&json!({})), true).await;
            }
            Command::RemoveRelationship { user } => {
                let _ = api.call(api.req("DELETE", &format!("/users/@me/relationships/{}", user.0)), true).await;
            }
            Command::OpenDm { user } => {
                let r = api.req("POST", "/users/@me/channels").json(&json!({ "recipients": [user.0.to_string()] }));
                if let Ok(r) = api.call(r, true).await {
                    if let Ok(ch) = r.json::<Channel>() { emit(Event::DmOpened(Box::new(ch))); }
                }
            }
            Command::Typing { channel } => {
                let _ = api.call(api.req("POST", &format!("/channels/{}/typing", channel.0)), true).await;
            }
            c @ (Command::FetchMessagesAt { .. } | Command::FetchPins { .. } | Command::Pin { .. } | Command::Search { .. }
                | Command::FetchForum { .. } | Command::PollVote { .. } | Command::SendPoll { .. } | Command::CreateThread { .. } | Command::Interact { .. } | Command::IndexCommandes { .. } | Command::CommandeSlash { .. } | Command::CommandeSlashFichiers { .. }) => {
                let (a, ev2, wake2) = (api.clone(), ev.clone(), wake.clone());
                tokio::spawn(async move { if let Some(e) = contenu::run(&a, c).await { let _ = ev2.send(e); wake2(); } });
            }
        }
    }
}

/// Code d'invitation sûr pour un chemin d'URL (lettres, chiffres, tiret, soulignement).
fn urlenc(code: &str) -> String { code.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect() }

/// Message d'échec d'une demande d'ami (textes de l'appli officielle).
fn friend_error(v: &Value) -> String {
    match v["code"].as_u64() {
        Some(80000) | Some(80004) => "Hum, ça n'a pas fonctionné. Vérifie que la casse, l'orthographe, les espaces et les chiffres sont corrects.".into(),
        Some(80007) => "Tu es déjà ami avec cet utilisateur !".into(),
        Some(80001) | Some(80002) => "Cet utilisateur n'accepte pas de demandes d'ami.".into(),
        _ => v["message"].as_str().map(String::from).unwrap_or_else(|| "Hum, ça n'a pas fonctionné.".into()),
    }
}

/// x-context-properties d'une jonction (docs.discord.food) : lieu, puis serveur et salon de l'invitation.
fn join_context(location: &str, guild: Option<Id>, channel: Option<(Id, u8)>) -> Value {
    let mut o = serde_json::Map::new();
    o.insert("location".into(), json!(location));
    if let Some(g) = guild { o.insert("location_guild_id".into(), json!(g.0.to_string())); }
    if let Some((c, t)) = channel { o.insert("location_channel_id".into(), json!(c.0.to_string())); o.insert("location_channel_type".into(), json!(t)); }
    Value::Object(o)
}

/// Corps de `POST /guilds` (format du client officiel ; `channels` vide : salons du modèle).
fn create_guild_body(name: &str, icon: Option<&str>, template: &str) -> Value {
    json!({ "name": name, "icon": icon, "channels": [], "system_channel_id": null, "guild_template_code": template })
}

/// Message lisible d'un refus de création de serveur (limite atteinte, nom refusé…).
fn create_guild_error(status: u16, v: &Value) -> String {
    match v["code"].as_u64() {
        Some(30001) => "Tu as atteint le nombre maximum de serveurs.".into(),
        _ => v["message"].as_str().map(String::from).unwrap_or_else(|| format!("Erreur {status}")),
    }
}

/// Corps de `POST /channels/{id}/invites` : `validate` nul (nouveau lien), pas de `target_type` (invitation ordinaire).
fn invite_body(max_age: u32, max_uses: u32) -> Value {
    json!({ "max_age": max_age, "max_uses": max_uses, "temporary": false, "validate": null })
}

/// Réponse 429 d'un envoi en mode lent : code 20016 « This action cannot be performed due to slowmode rate limit »,
/// `retry_after` en secondes (flottant). Renvoie le délai, sinon None (autre 429 : limitation ordinaire).
fn slowmode_retry(v: &Value) -> Option<f32> {
    if v["code"].as_u64() != Some(20016) { return None; }
    Some(v["retry_after"].as_f64().map(|x| x as f32).filter(|x| *x > 0.0).unwrap_or(1.0))
}

fn captcha_of(v: &Value, retry: Command) -> Option<Event> {
    v.get("captcha_key")?;
    Some(Event::CaptchaRequired {
        sitekey: v["captcha_sitekey"].as_str().unwrap_or_default().into(),
        rqdata: v["captcha_rqdata"].as_str().map(String::from),
        rqtoken: v["captcha_rqtoken"].as_str().map(String::from),
        retry: Box::new(retry),
    })
}

/// Interprète la réponse de /auth/login ou /auth/mfa/totp.
fn login_result(r: Result<HttpResp, String>, retry: Command) -> Event {
    let r = match r { Ok(r) => r, Err(e) => return Event::LoginError(format!("Réseau : {e}")) };
    let v: Value = r.json().unwrap_or_default();
    if let Some(t) = v["token"].as_str() { return Event::LoginOk { token: t.into() }; }
    if v["mfa"].as_bool() == Some(true) { return Event::MfaRequired { ticket: v["ticket"].as_str().unwrap_or_default().into() }; }
    if let Some(e) = captcha_of(&v, retry) { return e; }
    let err = |k: &str| v["errors"][k]["_errors"][0]["message"].as_str().map(String::from);
    let msg = err("login").or_else(|| err("password")).or_else(|| err("code")).or_else(|| v["message"].as_str().map(String::from))
        .unwrap_or_else(|| format!("Échec de la connexion ({})", r.status));
    Event::LoginError(msg)
}

/// Limiteur REST : écritures espacées d'au moins 350 ms, 429 respectés (retry_after) avec une seule
/// nouvelle tentative, et arrêt des écritures pendant une limite globale.
#[derive(Clone)]
pub struct Limiter { next: Arc<tokio::sync::Mutex<tokio::time::Instant>> }
impl Limiter {
    fn new() -> Self { Limiter { next: Arc::new(tokio::sync::Mutex::new(tokio::time::Instant::now())) } }
    async fn call_once(&self, t: &dyn Transport, r: HttpReq, write: bool) -> Result<HttpResp, String> {
        {
            let mut n = self.next.lock().await;
            tokio::time::sleep_until(*n).await;
            if write { *n = tokio::time::Instant::now() + std::time::Duration::from_millis(350); }
        }
        t.http(r).await
    }
    async fn call(&self, t: &dyn Transport, r: HttpReq, write: bool) -> Result<HttpResp, String> {
        for attempt in 0..2 {
            {
                let mut n = self.next.lock().await;
                tokio::time::sleep_until(*n).await;
                if write { *n = tokio::time::Instant::now() + std::time::Duration::from_millis(350); }
            }
            let resp = t.http(r.clone()).await?;
            if resp.status != 429 || attempt == 1 { return Ok(resp); }
            let ra = resp.header("retry-after").and_then(|v| v.parse::<f32>().ok()).unwrap_or(5.0);
            let global = resp.header("x-ratelimit-global").is_some();
            log::warn!("429 : attente {ra} s (global : {global})");
            let until = tokio::time::Instant::now() + std::time::Duration::from_secs_f32(ra.min(60.0) + 0.25);
            if global { *self.next.lock().await = until; }
            tokio::time::sleep_until(until).await;
        }
        unreachable!()
    }
}

fn fnv(s: &str) -> u64 { s.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)) }

fn urlencode(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Flux zlib-stream de la gateway : messages binaires accumulés jusqu'au suffixe 00 00 FF FF,
/// puis décompressés avec un contexte unique pour toute la connexion.
pub struct ZStream { inflate: flate2::Decompress, buf: Vec<u8> }
impl ZStream {
    pub fn new() -> Self { ZStream { inflate: flate2::Decompress::new(true), buf: Vec::new() } }
    pub fn push(&mut self, b: &[u8]) -> Option<Result<String, String>> {
        self.buf.extend_from_slice(b);
        if !self.buf.ends_with(&[0, 0, 0xff, 0xff]) { return None; }
        let mut out = Vec::with_capacity(self.buf.len() * 8);
        let mut input = &self.buf[..];
        let r = loop {
            out.reserve(64 * 1024);
            let (i0, o0) = (self.inflate.total_in(), out.len());
            if let Err(e) = self.inflate.decompress_vec(input, &mut out, flate2::FlushDecompress::Sync) { break Err(e.to_string()); }
            input = &input[(self.inflate.total_in() - i0) as usize..];
            if input.is_empty() && out.len() < out.capacity() { break Ok(()); }
            if out.len() == o0 && self.inflate.total_in() == i0 { break Err("flux zlib bloqué".into()); }
        };
        self.buf.clear();
        Some(r.and_then(|_| String::from_utf8(out).map_err(|e| e.to_string())))
    }
}

#[cfg(test)]
mod tests_recuperation {
    use super::*;
    use net::{BoxFut, WsPair};

    struct TransportMemoire;
    impl Transport for TransportMemoire {
        fn ws(&self, _: String, _: Vec<(String, String)>) -> BoxFut<Result<WsPair, String>> {
            panic!("gateway inattendue")
        }

        fn http(&self, r: HttpReq) -> BoxFut<Result<HttpResp, String>> {
            assert_eq!(r.method, "POST");
            assert!(r.url.ends_with("/auth/forgot"));
            assert!(r.headers.iter().all(|(k, _)| k != "authorization"));
            let corps: Value = serde_json::from_slice(r.body.as_ref().unwrap()).unwrap();
            assert_eq!(corps, json!({ "login": "test@example.invalid" }));
            let reponse = if r.headers.iter().any(|(k, v)| k == "x-captcha-key" && v == "solution") {
                assert!(r.headers.iter().any(|(k, v)| k == "x-captcha-rqtoken" && v == "defi"));
                HttpResp { status: 204, ..Default::default() }
            } else {
                HttpResp { status: 400, body: json!({"captcha_key": [], "captcha_sitekey": "site",
                    "captcha_rqtoken": "defi"}).to_string().into_bytes(), ..Default::default() }
            };
            Box::pin(async move { Ok(reponse) })
        }
    }

    #[test]
    fn recuperation_avec_captcha_et_lecture_seule() {
        for lecture_seule in [true, false] {
            let mut cfg = Config::local("localhost");
            cfg.read_only = lecture_seule;
            let (tx, rx) = mpsc::channel();
            let coeur = start_with(cfg, Some(Arc::new(TransportMemoire)), tx, || {});
            let recevoir = || rx.recv_timeout(std::time::Duration::from_secs(3)).unwrap();
            coeur.send(Command::MotDePasseOublie { login: "test@example.invalid".into() });
            if lecture_seule {
                assert!(matches!(recevoir(), Event::LoginError(m) if m == "Mode lecture seule."));
            } else {
                let Event::CaptchaRequired { retry, rqtoken, .. } = recevoir() else { panic!("captcha attendu") };
                coeur.send(Command::WithCaptcha { key: "solution".into(), rqtoken, inner: retry });
                assert!(matches!(recevoir(), Event::InstructionsEnvoyees));
            }
            coeur.arreter();
        }
    }
}

#[cfg(test)]
mod ztests {
    #[test]
    fn creation_de_serveur() {
        use super::{create_guild_body, create_guild_error};
        let b = create_guild_body("Serveur de Clem", None, "2TffvPucqHkN");
        assert_eq!(b["name"], "Serveur de Clem");
        assert!(b["icon"].is_null() && b["system_channel_id"].is_null());
        assert_eq!(b["channels"], serde_json::json!([]));
        assert_eq!(b["guild_template_code"], "2TffvPucqHkN");
        assert_eq!(create_guild_body("x", Some("data:image/png;base64,AA"), "c")["icon"], "data:image/png;base64,AA");
        assert!(create_guild_error(400, &serde_json::json!({ "code": 30001, "message": "m" })).contains("maximum"));
        assert_eq!(create_guild_error(400, &serde_json::json!({ "message": "Nom invalide" })), "Nom invalide");
        assert_eq!(create_guild_error(500, &serde_json::json!({})), "Erreur 500");
    }
    #[test]
    fn contexte_de_jonction() {
        use super::{join_context, Id};
        let v = join_context("Accept Invite Page", Some(Id(1)), Some((Id(2), 0)));
        assert_eq!(v["location"], "Accept Invite Page");
        assert_eq!(v["location_guild_id"], "1");
        assert_eq!(v["location_channel_id"], "2");
        assert_eq!(v["location_channel_type"], 0);
        assert!(join_context("Join Guild", None, None).get("location_guild_id").is_none());
    }
    #[test]
    fn mode_lent_et_invitation() {
        use super::{invite_body, slowmode_retry};
        use serde_json::json;
        assert_eq!(slowmode_retry(&json!({ "code": 20016, "message": "x", "retry_after": 4.3 })), Some(4.3));
        assert_eq!(slowmode_retry(&json!({ "code": 20016 })), Some(1.0));
        assert_eq!(slowmode_retry(&json!({ "code": 0, "retry_after": 2.0, "global": false })), None);
        let b = invite_body(604800, 0);
        assert_eq!(b["max_age"], 604800); assert_eq!(b["max_uses"], 0);
        assert_eq!(b["temporary"], false); assert!(b["validate"].is_null()); assert!(b.get("target_type").is_none());
    }
    #[test]
    fn zlib_stream() {
        use flate2::{Compress, Compression, FlushCompress};
        let mut c = Compress::new(Compression::default(), true);
        let mut z = super::ZStream::new();
        let big = format!("{{\"op\":0,\"d\":\"{}\"}}", "x".repeat(300_000));
        for msg in [r#"{"op":10}"#, big.as_str(), r#"{"op":11}"#] {
            let mut o = Vec::with_capacity(msg.len() + 1024);
            c.compress_vec(msg.as_bytes(), &mut o, FlushCompress::Sync).unwrap();
            // découpé en deux trames comme sur le réseau
            let (a, b) = o.split_at(o.len() / 2);
            assert!(z.push(a).is_none());
            assert_eq!(z.push(b).unwrap().unwrap(), msg);
        }
    }
}


type ProtoState = Arc<std::sync::Mutex<Option<Vec<u8>>>>;

/// `USER_SETTINGS_PROTO_UPDATE` {settings:{type:1, proto:base64}, partial} : fusion par champ de premier niveau si partiel.
fn appliquer_maj_proto(state: &ProtoState, d: &Value) -> Option<Vec<u8>> {
    if d["settings"]["type"].as_u64() != Some(1) { return None; }
    let upd = real::b64(d["settings"]["proto"].as_str()?)?;
    proto::parse(&upd)?;
    let mut g = state.lock().unwrap();
    let neuf = if d["partial"].as_bool().unwrap_or(false) {
        match g.as_deref() { Some(cur) => proto::merge_top(cur, &upd)?, None => return None }
    } else { upd };
    *g = Some(neuf.clone());
    Some(neuf)
}

/// Applique `edits` à l'état courant (mise à jour optimiste annoncée à l'UI), envoie en PATCH uniquement
/// les champs de premier niveau touchés, en entier ; retour arrière + message si l'API refuse.
async fn ecrire_proto(api: &Api, state: &ProtoState, edits: &[(Vec<u32>, proto::Value)], ev: &mpsc::Sender<Event>, wake: &Wake) {
    ecrire_proto_avec(api, state, &|ancien: &[u8]| proto::appliquer(ancien, edits), ev, wake).await
}

/// Segment d'URL sûr (identifiants de connexion : lettres, chiffres, `-`, `_`, `.` ; le reste est encodé en %XX).
pub fn chemin_seg(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Dossier du modèle → dossier protobuf (couleur sans valeur = champ absent).
fn dossier_depuis_modele(f: &GuildFolder) -> proto::Dossier {
    proto::Dossier { id: f.id, nom: f.name.clone().filter(|n| !n.is_empty()), couleur: f.color.map(|c| c as u64), serveurs: f.guild_ids.iter().map(|g| g.0).collect() }
}

/// Cœur de l'écriture des réglages : `calcul` reçoit les octets courants et renvoie (octets neufs, champs de
/// premier niveau touchés). Rien n'est envoyé si le résultat est identique ou si le calcul échoue.
async fn ecrire_proto_avec(api: &Api, state: &ProtoState, calcul: &dyn Fn(&[u8]) -> Option<(Vec<u8>, Vec<u32>)>, ev: &mpsc::Sender<Event>, wake: &Wake) {
    let emit = |e: Event| { let _ = ev.send(e); wake(); };
    let Some(ancien) = state.lock().unwrap().clone() else { emit(Event::SettingsError("Réglages non chargés : modification annulée.".into())); return };
    let Some((neuf, tops)) = calcul(&ancien) else { emit(Event::SettingsError("Réglages illisibles : modification annulée.".into())); return };
    let Some(corps) = proto::partial_patch(&neuf, &tops) else { emit(Event::SettingsError("Réglages illisibles : modification annulée.".into())); return };
    if neuf == ancien { return; }
    *state.lock().unwrap() = Some(neuf.clone());
    emit(Event::Settings(neuf.clone()));
    let r = api.req("PATCH", "/users/@me/settings-proto/1").json(&json!({ "settings": real::b64_encode(&corps) }));
    let erreur = match api.call(r, true).await {
        Ok(r) if r.ok() => {
            // la forme de la réponse est incertaine (complète ou partielle) : on n'en retient que les champs touchés
            if let Some(rep) = r.json::<Value>().ok().and_then(|v| v["settings"].as_str().and_then(real::b64)) {
                if let Some(sel) = proto::partial_patch(&rep, &tops) {
                    let mut g = state.lock().unwrap();
                    if let Some(cur) = g.as_deref().and_then(|c| proto::merge_top(c, &sel)) { *g = Some(cur.clone()); drop(g); emit(Event::Settings(cur)); }
                }
            }
            None
        }
        Ok(r) => Some(format!("Modification refusée ({}).", r.status)),
        Err(e) => Some(e),
    };
    if let Some(m) = erreur {
        let mut g = state.lock().unwrap();
        if g.as_deref() == Some(&neuf[..]) { *g = Some(ancien.clone()); drop(g); emit(Event::Settings(ancien)); }
        emit(Event::SettingsError(m));
    }
}

/// Gateway avec reprise de session (RESUME) : comme le client officiel, on évite de refaire un IDENTIFY
/// à chaque coupure (Discord limite les IDENTIFY quotidiens et les surveille).
#[allow(clippy::too_many_arguments)]
async fn gateway(t: Arc<dyn Transport>, url: String, token: Arc<std::sync::Mutex<String>>, ev: mpsc::Sender<Event>, wake: Wake,
                 mut out: tmpsc::UnboundedReceiver<Value>, zlib: bool, sci: science::Science, proto_state: ProtoState) {
    let emit = |e: Event| { let _ = ev.send(e); wake(); };
    let mut backoff = 2u64;
    let mut failures = 0u32;
    let mut seq: Option<u64> = None;
    let mut session: Option<(String, String)> = None; // (session_id, resume_gateway_url)
    let headers: Vec<(String, String)> = if zlib { vec![("user-agent".into(), ident::UA.into())] } else { vec![] };
    loop {
        let base = session.as_ref().map(|s| s.1.clone()).filter(|u| !u.is_empty()).unwrap_or_else(|| url.clone());
        // le client officiel compresse le flux (zlib-stream) : un seul contexte zlib par connexion
        let q = if zlib { "?encoding=json&v=9&compress=zlib-stream" } else { "?v=10&encoding=json" };
        match t.ws(format!("{}{q}", base.trim_end_matches('/')), headers.clone()).await {
            Ok((tx, mut rx)) => {
                let mut z = ZStream::new();
                let mut hb = tokio::time::interval(std::time::Duration::from_secs(3600));
                hb.tick().await;
                let mut acked = true;
                let mut fatal = false;
                let send = |v: Value| tx.send(WsOut::Text(v.to_string())).is_ok();
                loop {
                    tokio::select! {
                        _ = hb.tick() => {
                            // pas d'ACK depuis le dernier battement : connexion zombie, on coupe et on reprend
                            if !acked { log::warn!("gateway : battement sans réponse"); break; }
                            acked = false;
                            if !send(json!({"op": op::HEARTBEAT, "d": seq})) { break; }
                        }
                        o = out.recv() => {
                            // émetteur abandonné (déconnexion ou nouvelle session) : on ferme proprement
                            let Some(o) = o else { let _ = tx.send(WsOut::Close); return; };
                            if o["phx"] == "reveil" {
                                // retour au premier plan : la connexion a pu mourir en veille sans fermeture visible.
                                // Battement immédiat (autorisé par Discord) ; sans ACK sous 10 s, on reprend la session.
                                if !acked { break; }
                                acked = false;
                                if !send(json!({"op": op::HEARTBEAT, "d": seq})) { break; }
                                hb.reset_after(std::time::Duration::from_secs(10));
                                continue;
                            }
                            if !send(o) { break; }
                        }
                        m = rx.recv() => {
                            let Some(m) = m else { break };
                            let text: String = match m {
                                WsIn::Text(s) => s,
                                WsIn::Binary(b) => match z.push(&b) {
                                    None => continue,
                                    Some(Ok(s)) => s,
                                    Some(Err(e)) => { log::error!("zlib : {e}"); break; }
                                },
                                WsIn::Closed(code, reason) => {
                                    emit(Event::Disconnected(format!("{code} {reason}")));
                                    // 4004 jeton refusé, 4008 trop de requêtes, 4010+ : ne jamais réessayer en boucle
                                    if code == 4004 || code == 4008 || code >= 4010 { log::error!("gateway fermée ({code}) : arrêt"); fatal = true; }
                                    if code == 4007 || code == 4009 { session = None; seq = None; }
                                    break;
                                }
                            };
                            let Ok(p) = serde_json::from_str::<GatewayPayload>(&text) else { continue };
                            if p.s.is_some() { seq = p.s; }
                            match p.op {
                                op::HELLO => {
                                    let ms = p.d["heartbeat_interval"].as_u64().unwrap_or(41250);
                                    // premier battement après interval × aléa (spécification Discord)
                                    let jitter = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0) % 1000) as u64;
                                    let first = tokio::time::Instant::now() + std::time::Duration::from_millis(ms * jitter / 1000);
                                    hb = tokio::time::interval_at(first, std::time::Duration::from_millis(ms));
                                    let msg = match &session {
                                        Some((sid, _)) => json!({ "op": op::RESUME, "d": { "token": token.lock().unwrap().clone(), "session_id": sid, "seq": seq } }),
                                        None => json!({ "op": op::IDENTIFY, "d": { "token": token.lock().unwrap().clone(), "capabilities": 30717,
                                            "properties": ident::properties(), "compress": false, "client_state": { "guild_versions": {} },
                                            "presence": { "status": "unknown", "since": 0, "activities": [], "afk": false } } }),
                                    };
                                    if !send(msg) { break; }
                                }
                                op::HEARTBEAT => { let _ = send(json!({"op": op::HEARTBEAT, "d": seq})); }
                                op::HEARTBEAT_ACK => acked = true,
                                op::DISPATCH => {
                                    failures = 0; backoff = 2;
                                    let t = p.t.unwrap_or_default();
                                    if t == "READY" {
                                        let sid = p.d["session_id"].as_str().unwrap_or_default().to_string();
                                        let rurl = p.d["resume_gateway_url"].as_str().unwrap_or_default().to_string();
                                        sci.set_token(p.d["analytics_token"].as_str().map(String::from));
                                        session = Some((sid, rurl));
                                        if let Some(buf) = p.d["user_settings_proto"].as_str().and_then(real::b64) {
                                            if proto::parse(&buf).is_some() { *proto_state.lock().unwrap() = Some(buf.clone()); emit(Event::Settings(buf)); }
                                        }
                                        match serde_json::from_value::<Ready>(real::normalize_ready(p.d)) {
                                            Ok(r) => emit(Event::Ready(Box::new(r))),
                                            Err(e) => log::error!("READY illisible : {e}"),
                                        }
                                    } else if t == "READY_SUPPLEMENTAL" {
                                        emit(Event::Dispatch { t, d: json!({ "presences": real::supplemental_presences(&p.d) }) });
                                    } else if t == "RESUMED" {
                                        emit(Event::Dispatch { t, d: Value::Null });
                                    } else {
                                        let d = if t == "GUILD_CREATE" { real::normalize_guild(p.d) } else { p.d };
                                        if t == "USER_SETTINGS_PROTO_UPDATE" { if let Some(buf) = appliquer_maj_proto(&proto_state, &d) { emit(Event::Settings(buf)); } }
                                        emit(Event::Dispatch { t, d });
                                    }
                                }
                                op::RECONNECT => { log::info!("gateway : reconnexion demandée"); break; }
                                op::INVALID_SESSION => {
                                    // d = true : la session peut être reprise ; sinon nouvel IDENTIFY après 1 à 5 s
                                    if p.d.as_bool() != Some(true) { session = None; seq = None; }
                                    tokio::time::sleep(std::time::Duration::from_millis(1000 + 3000 * (seq.unwrap_or(7) % 3))).await;
                                    break;
                                }
                                _ => {}
                            }
                        }
                    }
                }
                let _ = tx.send(WsOut::Close);
                if fatal { return; }
                emit(Event::Disconnected("connexion perdue".into()));
            }
            Err(e) => emit(Event::Disconnected(e)),
        }
        // Jamais d'abandon définitif (téléphone en veille, réseau coupé) : sinon plus aucun message en direct
        // jusqu'au relancement. Attente croissante (2 s → 60 s, puis 5 min après de nombreux échecs),
        // écourtée par un retour au premier plan.
        failures += 1;
        let attente = if failures > 10 { 300 } else { backoff };
        let fin = tokio::time::sleep(std::time::Duration::from_secs(attente));
        tokio::pin!(fin);
        loop {
            tokio::select! {
                _ = &mut fin => break,
                o = out.recv() => match o {
                    None => return,
                    Some(o) if o["phx"] == "reveil" => break,
                    Some(_) => {} // abonnements émis hors connexion : sans objet pour la prochaine session
                },
            }
        }
        backoff = (backoff * 2).min(60);
    }
}

/// Date ISO 8601 UTC dans `secs` secondes (fin de sourdine).
pub fn iso_in(secs: i64) -> String {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0) + secs * 1000;
    let (s, millis) = (ms.div_euclid(1000), ms.rem_euclid(1000));
    let (days, rem) = (s.div_euclid(86400), s.rem_euclid(86400));
    let z = days + 719468; let era = z.div_euclid(146097); let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365; let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1; let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if mo <= 2 { y + 1 } else { y };
    format!("{y:04}-{mo:02}-{d:02}T{:02}:{:02}:{:02}.{millis:03}000+00:00", rem / 3600, (rem % 3600) / 60, rem % 60)
}

#[cfg(test)]
mod tests_ecritures_reglages {
    use super::*;
    #[test]
    fn segment_d_url_encode() {
        assert_eq!(chemin_seg("1234567890"), "1234567890");
        assert_eq!(chemin_seg("a/b ../é"), "a%2Fb%20..%2F%C3%A9");
    }
}
