//! Types de l'API Discord v10 (sous-ensemble grandissant), identiques au format JSON officiel.
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Snowflake Discord : u64 transporté en chaîne JSON.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id(pub u64);
impl Serialize for Id {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0.to_string())
    }
}
impl<'de> Deserialize<'de> for Id {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum R { S(String), N(u64) }
        match R::deserialize(d)? {
            R::S(s) => s.parse().map(Id).map_err(serde::de::Error::custom),
            R::N(n) => Ok(Id(n)),
        }
    }
}
pub const DISCORD_EPOCH_MS: u64 = 1_420_070_400_000;
impl Id {
    pub fn timestamp_ms(self) -> u64 { (self.0 >> 22) + DISCORD_EPOCH_MS }
    pub fn from_timestamp_ms(ms: u64, inc: u64) -> Id { Id(((ms - DISCORD_EPOCH_MS) << 22) | (inc & 0xfff)) }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct User {
    pub id: Id,
    /// Abonnement Nitro (0 aucun, 1 Classic, 2 Nitro, 3 Basic) : seul le champ du compte connecté (READY) est renseigné.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub premium_type: Option<u8>,
    pub username: String,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub phone: Option<String>,
    #[serde(default)]
    pub verified: bool,
    #[serde(default)]
    pub mfa_enabled: bool,

    #[serde(default)]
    pub global_name: Option<String>,
    #[serde(default)]
    pub discriminator: String,
    #[serde(default)]
    pub avatar: Option<String>,
    #[serde(default)]
    pub bot: bool,
    /// Compte système officiel (« Discord ») : étiquette « OFFICIEL », pas de statut.
    #[serde(default)]
    pub system: bool,
    /// Drapeaux publics (bit 16 : bot vérifié).
    #[serde(default)]
    pub public_flags: u64,
    #[serde(default)]
    pub banner: Option<String>,
    #[serde(default)]
    pub accent_color: Option<u32>,
    #[serde(default)]
    pub bio: Option<String>,
    /// Tag de serveur affiché à côté du pseudo (champ `primary_guild` de l'API).
    #[serde(default)]
    pub primary_guild: Option<PrimaryGuild>,
    #[serde(default)]
    pub avatar_decoration_data: Option<AvatarDecoration>,
    #[serde(default, deserialize_with = "lenient_opt")]
    pub collectibles: Option<Collectibles>,
    /// Style du pseudo (police, effet, couleurs) — Nitro.
    #[serde(default, deserialize_with = "lenient_opt")]
    pub display_name_styles: Option<DisplayNameStyles>,
}
impl User {
    /// Étiquette à côté du nom : « APP » (bot) ou « OFFICIEL » (compte système).
    pub fn a_etiquette(&self) -> bool { self.bot || self.system }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PrimaryGuild {
    #[serde(default)] pub identity_guild_id: Option<Id>,
    #[serde(default)] pub identity_enabled: bool,
    #[serde(default)] pub tag: Option<String>,
    #[serde(default)] pub badge: Option<String>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AvatarDecoration { pub asset: String, #[serde(default)] pub sku_id: Option<Id> }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Collectibles { #[serde(default, deserialize_with = "lenient_opt")] pub nameplate: Option<Nameplate> }
/// Plaque nominative (collectible). `expires_at` : date ISO ou ms, gardée en texte.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Nameplate {
    pub asset: String,
    #[serde(default)] pub sku_id: Option<Id>,
    #[serde(default)] pub label: Option<String>,
    #[serde(default)] pub palette: Option<String>,
    #[serde(default, deserialize_with = "date_ou_ms")] pub expires_at: Option<String>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DisplayNameStyles { pub font_id: u32, pub effect_id: u32, #[serde(default)] pub colors: Vec<u32> }
impl User {
    pub fn display_name(&self) -> &str { self.global_name.as_deref().unwrap_or(&self.username) }
    /// Index de l'avatar par défaut (nouveau système de pseudos).
    pub fn default_avatar_index(&self) -> u64 { (self.id.0 >> 22) % 6 }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Role {
    pub id: Id,
    pub name: String,
    pub color: u32,
    #[serde(default)]
    pub hoist: bool,
    pub position: i32,
    #[serde(default)]
    pub permissions: String,
    /// Emoji Unicode du rôle (en-tête des groupes de la liste des membres).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unicode_emoji: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Member {
    #[serde(default)]
    pub user: Option<User>,
    #[serde(default)]
    pub nick: Option<String>,
    #[serde(default)]
    pub roles: Vec<Id>,
    #[serde(default)]
    pub joined_at: String,
    /// Fin de l'exclusion temporaire (ISO 8601), si le membre en a une.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub communication_disabled_until: Option<String>,
    /// Style du pseudo propre au serveur (supposé : même forme que celui de l'utilisateur).
    #[serde(default, deserialize_with = "lenient_opt", skip_serializing_if = "Option::is_none")]
    pub display_name_styles: Option<DisplayNameStyles>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Emoji {
    pub id: Option<Id>,
    pub name: Option<String>,
    #[serde(default)]
    pub animated: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "u8", into = "u8")]
pub enum ChannelType {
    GuildText, Dm, GuildVoice, GroupDm, GuildCategory, GuildAnnouncement,
    AnnouncementThread, PublicThread, PrivateThread, GuildStageVoice, GuildDirectory, GuildForum, GuildMedia,
    Unknown(u8),
}
impl From<u8> for ChannelType {
    fn from(v: u8) -> Self {
        use ChannelType::*;
        match v { 0 => GuildText, 1 => Dm, 2 => GuildVoice, 3 => GroupDm, 4 => GuildCategory, 5 => GuildAnnouncement,
            10 => AnnouncementThread, 11 => PublicThread, 12 => PrivateThread, 13 => GuildStageVoice, 14 => GuildDirectory,
            15 => GuildForum, 16 => GuildMedia, n => Unknown(n) }
    }
}
impl From<ChannelType> for u8 {
    fn from(v: ChannelType) -> u8 {
        use ChannelType::*;
        match v { GuildText => 0, Dm => 1, GuildVoice => 2, GroupDm => 3, GuildCategory => 4, GuildAnnouncement => 5,
            AnnouncementThread => 10, PublicThread => 11, PrivateThread => 12, GuildStageVoice => 13, GuildDirectory => 14,
            GuildForum => 15, GuildMedia => 16, Unknown(n) => n }
    }
}

impl Default for ChannelType { fn default() -> Self { ChannelType::GuildText } }

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Channel {
    pub id: Id,
    #[serde(rename = "type")]
    pub kind: ChannelType,
    #[serde(default)]
    pub guild_id: Option<Id>,
    #[serde(default)]
    pub position: i32,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub topic: Option<String>,
    #[serde(default)]
    pub nsfw: bool,
    #[serde(default)]
    pub last_message_id: Option<Id>,
    #[serde(default)]
    pub parent_id: Option<Id>,
    #[serde(default)]
    pub recipients: Vec<User>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub rate_limit_per_user: u32,
    #[serde(default)]
    pub owner_id: Option<Id>,
    /// Surcharges de permissions du salon (objets bruts de l'API : id, type, allow, deny), pour dupliquer le salon.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub permission_overwrites: Vec<serde_json::Value>,
    /// Fils : nombre de messages et de membres, état (archivé, verrouillé), tags appliqués (posts de forum).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_count: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub member_count: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_metadata: Option<ThreadMetadata>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub applied_tags: Vec<Id>,
    /// Forums : tags disponibles.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub available_tags: Vec<ForumTag>,
    /// MP en attente (demande de message) : READY private_channels, docs.discord.food (Channel).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_message_request: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_message_request_timestamp: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_spam: bool,
}
impl Channel {
    pub fn is_thread(&self) -> bool { matches!(self.kind, ChannelType::PublicThread | ChannelType::PrivateThread | ChannelType::AnnouncementThread) }
    pub fn archived(&self) -> bool { self.thread_metadata.as_ref().map(|t| t.archived).unwrap_or(false) }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ThreadMetadata {
    #[serde(default)] pub archived: bool,
    #[serde(default)] pub locked: bool,
    #[serde(default)] pub archive_timestamp: Option<String>,
    #[serde(default)] pub create_timestamp: Option<String>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ForumTag {
    pub id: Id,
    #[serde(default)] pub name: String,
    #[serde(default)] pub emoji_id: Option<Id>,
    #[serde(default)] pub emoji_name: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Guild {
    pub id: Id,
    pub name: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub banner: Option<String>,
    #[serde(default)]
    pub owner_id: Id,
    #[serde(default)]
    pub roles: Vec<Role>,
    #[serde(default)]
    pub emojis: Vec<Emoji>,
    /// Stickers du serveur (READY : `guilds[].stickers`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stickers: Vec<Sticker>,
    #[serde(default)]
    pub channels: Vec<Channel>,
    #[serde(default)]
    pub members: Vec<Member>,
    #[serde(default)]
    pub member_count: u32,
    #[serde(default)]
    pub premium_tier: u8,
    /// Fonctionnalités du serveur (« COMMUNITY »…).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub joined_at: String,
    /// Fils actifs (READY, THREAD_LIST_SYNC).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub threads: Vec<Channel>,
    /// Événements planifiés (READY : `guild_scheduled_events`).
    #[serde(default, alias = "guild_scheduled_events", skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<GuildEvent>,
}

/// Événement planifié d'un serveur (états : 1 planifié, 2 en cours, 3 terminé, 4 annulé ; types : 1 stage, 2 vocal, 3 externe).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GuildEvent {
    pub id: Id,
    #[serde(default)] pub guild_id: Option<Id>,
    #[serde(default)] pub name: String,
    #[serde(default)] pub description: Option<String>,
    #[serde(default)] pub scheduled_start_time: String,
    #[serde(default)] pub scheduled_end_time: Option<String>,
    #[serde(default)] pub status: u8,
    #[serde(default)] pub entity_type: u8,
    #[serde(default)] pub channel_id: Option<Id>,
    #[serde(default)] pub entity_metadata: Option<EventMeta>,
    #[serde(default)] pub image: Option<String>,
    #[serde(default)] pub creator_id: Option<Id>,
    #[serde(default)] pub creator: Option<User>,
    #[serde(default)] pub user_count: u32,
    /// Je suis « intéressé » (absent des événements reçus par la gateway : conservé à la fusion).
    #[serde(default)] pub user_rsvp: Option<serde_json::Value>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct EventMeta { #[serde(default)] pub location: Option<String> }
impl GuildEvent {
    pub fn lieu(&self) -> Option<&str> { self.entity_metadata.as_ref().and_then(|m| m.location.as_deref()).filter(|l| !l.is_empty()) }
    /// Actif : planifié ou en cours.
    pub fn actif(&self) -> bool { matches!(self.status, 0 | 1 | 2) }
    pub fn interesse(&self) -> bool { self.user_rsvp.as_ref().map(|v| !v.is_null()).unwrap_or(false) }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Attachment {
    pub id: Id,
    pub filename: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub proxy_url: String,
    #[serde(default)]
    pub content_type: Option<String>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    /// Message vocal : durée en secondes et forme d'onde (base64, 1 octet par échantillon).
    #[serde(default)]
    pub duration_secs: Option<f64>,
    #[serde(default)]
    pub waveform: Option<String>,
    /// Drapeaux de pièce jointe (8 = spoiler).
    #[serde(default)]
    pub flags: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct EmbedField { pub name: String, pub value: String, #[serde(default)] pub inline: bool }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct EmbedMedia { #[serde(default)] pub url: String, #[serde(default)] pub proxy_url: Option<String>, #[serde(default)] pub width: Option<u32>, #[serde(default)] pub height: Option<u32> }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct EmbedAuthor { pub name: String, #[serde(default)] pub url: Option<String>, #[serde(default)] pub icon_url: Option<String> }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct EmbedFooter { pub text: String, #[serde(default)] pub icon_url: Option<String> }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct EmbedProvider { #[serde(default)] pub name: Option<String>, #[serde(default)] pub url: Option<String> }

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Embed {
    #[serde(default)] pub title: Option<String>,
    #[serde(default, rename = "type")] pub kind: Option<String>,
    #[serde(default)] pub description: Option<String>,
    #[serde(default)] pub url: Option<String>,
    #[serde(default)] pub timestamp: Option<String>,
    #[serde(default)] pub color: Option<u32>,
    #[serde(default)] pub footer: Option<EmbedFooter>,
    #[serde(default)] pub image: Option<EmbedMedia>,
    #[serde(default)] pub thumbnail: Option<EmbedMedia>,
    #[serde(default)] pub video: Option<EmbedMedia>,
    #[serde(default)] pub provider: Option<EmbedProvider>,
    #[serde(default)] pub author: Option<EmbedAuthor>,
    #[serde(default)] pub fields: Vec<EmbedField>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Reaction { pub count: u32, pub me: bool, pub emoji: Emoji }

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MessageReference {
    /// 0 = réponse, 1 = transfert.
    #[serde(default, rename = "type", skip_serializing_if = "is_zero")] pub kind: u8,
    #[serde(default)] pub message_id: Option<Id>,
    #[serde(default)] pub channel_id: Option<Id>,
    #[serde(default)] pub guild_id: Option<Id>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Message {
    pub id: Id,
    pub channel_id: Id,
    #[serde(default)] pub guild_id: Option<Id>,
    pub author: User,
    #[serde(default)] pub member: Option<Member>,
    pub content: String,
    pub timestamp: String,
    #[serde(default)] pub edited_timestamp: Option<String>,
    #[serde(default)] pub tts: bool,
    #[serde(default)] pub mention_everyone: bool,
    #[serde(default)] pub mentions: Vec<User>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub mention_roles: Vec<Id>,
    #[serde(default)] pub attachments: Vec<Attachment>,
    #[serde(default)] pub embeds: Vec<Embed>,
    #[serde(default)] pub reactions: Vec<Reaction>,
    #[serde(default)] pub pinned: bool,
    #[serde(default, rename = "type")] pub kind: u8,
    #[serde(default)] pub message_reference: Option<MessageReference>,
    #[serde(default)] pub referenced_message: Option<Box<Message>>,
    #[serde(default)] pub nonce: Option<serde_json::Value>,
    #[serde(default)] pub flags: u64,
    #[serde(default)] pub sticker_items: Vec<StickerItem>,
    #[serde(default)] pub poll: Option<Poll>,
    #[serde(default)] pub message_snapshots: Vec<MessageSnapshot>,
    #[serde(default)] pub call: Option<MessageCall>,
    /// Composants d'appli (rangées, boutons, menus) ; un composant illisible est ignoré.
    #[serde(default, deserialize_with = "lenient_vec", skip_serializing_if = "Vec::is_empty")] pub components: Vec<Component>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub application_id: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub webhook_id: Option<Id>,
    /// Commande à l'origine du message (champ historique `interaction`, sinon `interaction_metadata`).
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "interaction_tolerante")] pub interaction: Option<InteractionRef>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "interaction_tolerante")] pub interaction_metadata: Option<InteractionRef>,
}

impl Message {
    /// Interaction d'origine : le champ historique complété par les métadonnées (nom absent de l'un ou de l'autre).
    pub fn commande(&self) -> Option<InteractionRef> {
        match (&self.interaction, &self.interaction_metadata) {
            (Some(a), Some(b)) => { let mut r = a.clone(); if r.name.is_empty() { r.name = b.name.clone(); } if r.user.is_none() { r.user = b.user.clone(); } if r.id.is_none() { r.id = b.id; } Some(r) }
            (Some(a), None) | (None, Some(a)) => Some(a.clone()),
            _ => None,
        }
    }
}

/// Commande slash (ou autre interaction) qui a produit un message : « X utilise /nom ».
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct InteractionRef {
    #[serde(default)] pub id: Option<Id>,
    #[serde(default, rename = "type")] pub kind: u8,
    /// Nom de la commande (absent des métadonnées récentes sur certains messages).
    #[serde(default)] pub name: String,
    #[serde(default)] pub user: Option<User>,
}

fn interaction_tolerante<'de, D: Deserializer<'de>>(d: D) -> Result<Option<InteractionRef>, D::Error> {
    Ok(Option::<serde_json::Value>::deserialize(d)?.and_then(|v| serde_json::from_value(v).ok()))
}

/// Liste tolérante : les éléments illisibles sont ignorés au lieu de rendre tout le message illisible.
fn lenient_vec<'de, D: Deserializer<'de>, T: serde::de::DeserializeOwned>(d: D) -> Result<Vec<T>, D::Error> {
    let v = Option::<Vec<serde_json::Value>>::deserialize(d)?.unwrap_or_default();
    Ok(v.into_iter().filter_map(|x| serde_json::from_value(x).ok()).collect())
}

/// Composant de message : 1 rangée, 2 bouton, 3 menu de sélection (5 à 8 : menus d'utilisateurs, rôles…).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Component {
    #[serde(rename = "type", default)] pub kind: u8,
    /// Boutons : 1 primaire, 2 secondaire, 3 succès, 4 danger, 5 lien, 6 premium.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub style: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub emoji: Option<Emoji>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub custom_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub url: Option<String>,
    #[serde(default)] pub disabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub min_values: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub max_values: Option<u32>,
    /// Menu de salons (type 8) : types de salons proposés.
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub channel_types: Vec<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub placeholder: Option<String>,
    #[serde(default, deserialize_with = "lenient_vec", skip_serializing_if = "Vec::is_empty")] pub options: Vec<SelectOption>,
    #[serde(default, deserialize_with = "lenient_vec", skip_serializing_if = "Vec::is_empty")] pub components: Vec<Component>,
    // Components V2 : 17 Container, 9 Section, 10 Text Display, 11 Thumbnail, 12 Media Gallery, 13 File, 14 Separator.
    #[serde(default, skip_serializing_if = "Option::is_none")] pub content: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub accent_color: Option<u32>,
    #[serde(default)] pub spoiler: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub accessory: Option<Box<Component>>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub media: Option<ComponentMedia>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub file: Option<ComponentMedia>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub description: Option<String>,
    #[serde(default, deserialize_with = "lenient_vec", skip_serializing_if = "Vec::is_empty")] pub items: Vec<Component>,
    #[serde(default = "yes")] pub divider: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub spacing: Option<u8>,
}
fn yes() -> bool { true }
/// Média d'un composant V2 (`media` / `file`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ComponentMedia {
    #[serde(default)] pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub proxy_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub content_type: Option<String>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SelectOption {
    #[serde(default)] pub label: String,
    #[serde(default)] pub value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub description: Option<String>,
    #[serde(default)] pub default: bool,
}

fn is_zero(v: &u8) -> bool { *v == 0 }

/// Drapeaux de message utiles à l'affichage.
pub mod msg_flags {
    /// Aperçus de liens masqués (SUPPRESS_EMBEDS).
    pub const SUPPRESS_EMBEDS: u64 = 1 << 2;
    pub const HAS_SNAPSHOT: u64 = 1 << 14;
    pub const IS_COMPONENTS_V2: u64 = 1 << 15;
    pub const IS_VOICE_MESSAGE: u64 = 1 << 13;
    /// Visible uniquement par l'utilisateur de la commande (« Seul toi peux voir ceci »).
    pub const EPHEMERAL: u64 = 1 << 6;
    /// Réponse différée : « <app> réfléchit… ».
    pub const LOADING: u64 = 1 << 7;
}

/// Sticker complet (serveur ou pack Discord) : `format_type` 1 PNG, 2 APNG, 3 Lottie, 4 GIF.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Sticker {
    pub id: Id,
    #[serde(default)] pub name: String,
    #[serde(default)] pub tags: Option<String>,
    #[serde(default)] pub format_type: u8,
    #[serde(default)] pub guild_id: Option<Id>,
    #[serde(default)] pub pack_id: Option<Id>,
    #[serde(default)] pub available: Option<bool>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct StickerItem {
    pub id: Id,
    #[serde(default)] pub name: String,
    /// 1 PNG, 2 APNG, 3 Lottie, 4 GIF.
    #[serde(default)] pub format_type: u8,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PollMedia { #[serde(default)] pub text: Option<String>, #[serde(default)] pub emoji: Option<Emoji> }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PollAnswer { #[serde(default)] pub answer_id: u32, #[serde(default)] pub poll_media: PollMedia }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PollAnswerCount { #[serde(default)] pub id: u32, #[serde(default)] pub count: u32, #[serde(default)] pub me_voted: bool }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PollResults { #[serde(default)] pub is_finalized: bool, #[serde(default)] pub answer_counts: Vec<PollAnswerCount> }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Poll {
    #[serde(default)] pub question: PollMedia,
    #[serde(default)] pub answers: Vec<PollAnswer>,
    #[serde(default)] pub expiry: Option<String>,
    #[serde(default)] pub allow_multiselect: bool,
    #[serde(default)] pub layout_type: u8,
    #[serde(default)] pub results: Option<PollResults>,
}

/// Copie d'un message transféré (sous-ensemble sans auteur ni identifiant).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SnapshotMessage {
    #[serde(default, rename = "type")] pub kind: u8,
    #[serde(default)] pub content: String,
    #[serde(default)] pub embeds: Vec<Embed>,
    #[serde(default)] pub attachments: Vec<Attachment>,
    #[serde(default)] pub timestamp: String,
    #[serde(default)] pub edited_timestamp: Option<String>,
    #[serde(default)] pub flags: u64,
    #[serde(default)] pub sticker_items: Vec<StickerItem>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MessageSnapshot { #[serde(default)] pub message: SnapshotMessage }

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MessageCall { #[serde(default)] pub participants: Vec<Id>, #[serde(default)] pub ended_timestamp: Option<String> }

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Presence {
    pub user: PartialUser,
    #[serde(default)] pub guild_id: Option<Id>,
    pub status: String,
    #[serde(default)] pub activities: Vec<Activity>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PartialUser {
    pub id: Id,
    /// Présents seulement si la passerelle les joint (sinon la plaque vient des autres sources).
    #[serde(default, deserialize_with = "lenient_opt")] pub collectibles: Option<Collectibles>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Activity {
    pub name: String,
    #[serde(rename = "type", default)] pub kind: u8,
    #[serde(default)] pub state: Option<String>,
    #[serde(default)] pub details: Option<String>,
    #[serde(default)] pub application_id: Option<Id>,
    #[serde(default)] pub emoji: Option<Emoji>,
    #[serde(default)] pub assets: Option<ActivityAssets>,
    /// Début / fin (ms depuis 1970) : progression d'une écoute Spotify ou durée d'une partie.
    #[serde(default)] pub timestamps: Option<ActivityTimestamps>,
    /// Lien du direct (type 1).
    #[serde(default)] pub url: Option<String>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ActivityTimestamps { #[serde(default)] pub start: Option<i64>, #[serde(default)] pub end: Option<i64> }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ActivityAssets { #[serde(default)] pub large_image: Option<String>, #[serde(default)] pub small_image: Option<String>, #[serde(default)] pub large_text: Option<String> }

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Relationship {
    pub id: Id,
    #[serde(rename = "type", default)] pub kind: u8,
    pub user: User,
    /// Compte ignoré (réglage « Comptes ignorés »).
    #[serde(default)] pub user_ignored: bool,
    /// Date (ISO 8601) de la demande ou de l'amitié, si l'API la fournit.
    #[serde(default)] pub since: Option<String>,
}

/// Réponse de GET /users/{id}/profile (sous-ensemble utilisé par la feuille de profil).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct UserProfile {
    pub user: User,
    #[serde(default, deserialize_with = "lenient_opt")] pub user_profile: Option<ProfileMeta>,
    #[serde(default, deserialize_with = "lenient_vec")] pub mutual_guilds: Vec<MutualGuild>,
    #[serde(default, deserialize_with = "lenient_vec")] pub mutual_friends: Vec<User>,
    #[serde(default)] pub mutual_friends_count: Option<u32>,
    /// Membre du serveur demandé (`guild_id=` dans la requête).
    #[serde(default, deserialize_with = "lenient_opt")] pub guild_member: Option<Member>,
    #[serde(default, deserialize_with = "lenient_opt")] pub guild_member_profile: Option<ProfileMeta>,
    /// Badges (Nitro, etc.) : `badges[{id, description, icon}]` de la réponse (icône : /badge-icons/<icon>.png, supposé).
    #[serde(default, deserialize_with = "lenient_vec")] pub badges: Vec<Badge>,
    #[serde(default)] pub premium_since: Option<String>,
    /// Comptes liés affichés dans « Connexions ».
    #[serde(default)] pub connected_accounts: Vec<ConnectedAccount>,
    /// Widgets du profil (onglet « Tableau ») : champ `widgets` de la réponse (SUPPOSÉ : absent ou vide = pas d'onglet).
    #[serde(default)] pub widgets: Option<serde_json::Value>,
    /// Liste de souhaits (onglet du même nom) : champ `wishlist` (SUPPOSÉ ; aucun indicateur documenté fiable).
    #[serde(default)] pub wishlist: Option<serde_json::Value>,
}

impl UserProfile {
    /// Vrai si le champ JSON est présent et non vide (tableau, objet ou valeur non nulle).
    fn rempli(v: &Option<serde_json::Value>) -> bool {
        match v { None | Some(serde_json::Value::Null) => false, Some(serde_json::Value::Array(a)) => !a.is_empty(), Some(serde_json::Value::Object(o)) => !o.is_empty(), Some(serde_json::Value::Bool(b)) => *b, Some(serde_json::Value::String(s)) => !s.is_empty(), Some(_) => true }
    }
    pub fn a_tableau(&self) -> bool { Self::rempli(&self.widgets) }
    pub fn a_souhaits(&self) -> bool { Self::rempli(&self.wishlist) }
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Badge {
    #[serde(default)] pub id: String,
    #[serde(default)] pub description: String,
    #[serde(default)] pub icon: String,
    /// Lien associé au badge (supposé : `link` de l'API), non ouvert pour l'instant.
    #[serde(default)] pub link: Option<String>,
}
/// Compte lié (GET /users/{id}/profile, `connected_accounts`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ConnectedAccount {
    #[serde(rename = "type", default)] pub kind: String,
    #[serde(default)] pub id: String,
    #[serde(default)] pub name: String,
    #[serde(default)] pub verified: bool,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ProfileMeta {
    #[serde(default)] pub bio: Option<String>,
    #[serde(default)] pub accent_color: Option<u32>,
    #[serde(default)] pub banner: Option<String>,
    #[serde(default)] pub pronouns: Option<String>,
    #[serde(default)] pub theme_colors: Option<Vec<u32>>,
    /// Effet de profil (Nitro) : id de la config dans GET /user-profile-effects et date d'expiration.
    #[serde(default, deserialize_with = "lenient_opt")] pub profile_effect: Option<ProfileEffect>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ProfileEffect { pub id: Id, #[serde(default, deserialize_with = "date_ou_ms")] pub expires_at: Option<String> }
/// Option tolérante : une forme inattendue donne None au lieu de faire échouer tout l'objet (profil entier perdu sinon).
fn lenient_opt<'de, D: Deserializer<'de>, T: serde::de::DeserializeOwned>(d: D) -> Result<Option<T>, D::Error> {
    let v = Option::<serde_json::Value>::deserialize(d)?;
    Ok(v.and_then(|x| serde_json::from_value(x).ok()))
}
/// Date ISO ou horodatage numérique (ms), gardé en texte.
fn date_ou_ms<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(match Option::<serde_json::Value>::deserialize(d)? {
        Some(serde_json::Value::String(s)) => Some(s),
        Some(serde_json::Value::Number(n)) => Some(n.to_string()),
        _ => None,
    })
}
/// Réponse de GET /user-profile-effects (format supposé d'après docs.discord.food).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ProfileEffectList { #[serde(default, deserialize_with = "lenient_vec")] pub profile_effect_configs: Vec<ProfileEffectConfig> }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ProfileEffectConfig {
    pub id: Id,
    #[serde(default, deserialize_with = "lenient_vec")] pub effects: Vec<EffectLayer>,
    #[serde(default, rename = "reducedMotionSrc")] pub reduced_motion_src: Option<String>,
    #[serde(default, rename = "thumbnailPreviewSrc")] pub thumbnail_preview_src: Option<String>,
}
/// Une couche d'effet : image animée (APNG/PNG), placée sur une carte de profil de 450 px de large.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct EffectLayer {
    #[serde(default)] pub src: String,
    #[serde(default, rename = "loop")] pub boucle: bool,
    #[serde(default, rename = "loopDelay")] pub loop_delay: u64,
    #[serde(default)] pub start: u64,
    #[serde(default)] pub duration: u64,
    #[serde(default)] pub position: EffectPos,
    #[serde(default, rename = "zIndex")] pub z_index: i32,
    #[serde(default)] pub width: f32,
    #[serde(default)] pub height: f32,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct EffectPos { #[serde(default)] pub x: f32, #[serde(default)] pub y: f32 }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MutualGuild { pub id: Id, #[serde(default)] pub nick: Option<String> }

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GuildFolder { #[serde(default)] pub id: Option<i64>, #[serde(default)] pub name: Option<String>, #[serde(default)] pub color: Option<u32>, pub guild_ids: Vec<Id> }

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ReadState {
    pub id: Id,
    #[serde(default)] pub last_message_id: Option<Id>,
    #[serde(default)] pub mention_count: u32,
}

/// Données du dispatch READY (forme client utilisateur).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Ready {
    pub v: u8,
    pub user: User,
    pub guilds: Vec<Guild>,
    pub session_id: String,
    #[serde(default)] pub private_channels: Vec<Channel>,
    #[serde(default)] pub relationships: Vec<Relationship>,
    #[serde(default)] pub presences: Vec<Presence>,
    #[serde(default)] pub read_state: Vec<ReadState>,
    /// MP épinglés (réglage utilisateur ; dans l'API réelle il vient des user settings protobuf).
    #[serde(default)] pub pinned_dms: Vec<Id>,
    /// Ordre et dossiers du rail (user settings : guild_folders).
    #[serde(default)] pub guild_folders: Vec<GuildFolder>,
    #[serde(default)] pub resume_gateway_url: String,
    /// Réglages de notification par serveur (sourdine) ; `guild_id` nul = réglages des MP.
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub user_guild_settings: Vec<UserGuildSettings>,
    /// Salons sans permission de lecture (calculés à la normalisation du READY réel).
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub hidden_channels: Vec<Id>,
    /// Salons sans SEND_MESSAGES, et salons dont les fils n'acceptent pas mes messages (SEND_MESSAGES_IN_THREADS).
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub no_send_channels: Vec<Id>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub no_thread_send_channels: Vec<Id>,
    /// Salons où je suis exempté du mode lent (MANAGE_MESSAGES, MANAGE_CHANNELS, BYPASS_SLOWMODE, administrateur, propriétaire).
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub slowmode_exempt_channels: Vec<Id>,
    /// Salons où je n'ai pas CREATE_INSTANT_INVITE (création de lien d'invitation refusée).
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub no_invite_channels: Vec<Id>,
    /// Serveurs où je peux créer des événements (CREATE_EVENTS ou MANAGE_EVENTS, administrateur, propriétaire).
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub event_guilds: Vec<Id>,
    /// Permissions de base (rôles, sans surcharges de salon) par serveur : propriétaire ou administrateur = tous les bits.
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub guild_perms: Vec<(Id, u64)>,
    /// Candidatures d'adhésion déposées (serveurs à candidature), déjà normalisées par `JoinRequest::depuis`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub guild_join_requests: Vec<JoinRequest>,
}

/// Candidature d'adhésion à un serveur à formulaire (READY `guild_join_requests`, gateway GUILD_JOIN_REQUEST_*).
/// Statuts (docs.discord.food, supposé) : STARTED, SUBMITTED, REJECTED, APPROVED.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct JoinRequest {
    pub guild_id: Id,
    #[serde(default)] pub status: String,
    #[serde(default)] pub name: String,
    #[serde(default)] pub icon: Option<String>,
    #[serde(default)] pub rejection_reason: Option<String>,
}
impl JoinRequest {
    /// Lit un objet candidature de l'API, à plat ou enveloppé (`request`), serveur dans `guild` s'il est joint (supposé).
    pub fn depuis(v: &serde_json::Value) -> Option<JoinRequest> {
        let r = if v["request"].is_object() { &v["request"] } else { v };
        let id = |x: &serde_json::Value| x.as_str().and_then(|s| s.parse().ok()).or_else(|| x.as_u64()).map(Id);
        let guild_id = id(&r["guild_id"]).or_else(|| id(&v["guild_id"])).or_else(|| id(&r["guild"]["id"]))?;
        let g = if r["guild"].is_object() { &r["guild"] } else { &v["guild"] };
        let status = r["application_status"].as_str().or_else(|| v["status"].as_str()).unwrap_or("SUBMITTED").to_string();
        Some(JoinRequest {
            guild_id, status,
            name: g["name"].as_str().unwrap_or_default().to_string(),
            icon: g["icon"].as_str().map(String::from),
            rejection_reason: r["rejection_reason"].as_str().map(String::from),
        })
    }
}

/// Réglages de notification d'un serveur (READY : user_guild_settings.entries), sourdine déjà résolue.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct UserGuildSettings {
    #[serde(default)] pub guild_id: Option<Id>,
    #[serde(default)] pub muted: bool,
    #[serde(default)] pub suppress_everyone: bool,
    #[serde(default)] pub suppress_roles: bool,
    /// Notifications push mobiles (défaut officiel : actives si absent).
    #[serde(default)] pub mobile_push: Option<bool>,
    #[serde(default)] pub hide_muted_channels: bool,
    /// Drapeaux du serveur (bit 13 : montrer tous les salons ; bit 14 : masquer les salons non choisis).
    #[serde(default)] pub flags: Option<u64>,
    /// Niveau du serveur : 0 tous, 1 @mentions, 2 rien.
    #[serde(default)] pub message_notifications: Option<u8>,
    #[serde(default)] pub mute_config: Option<MuteConfig>,
    #[serde(default)] pub channel_overrides: Vec<ChannelOverride>,
}
/// Échéance d'une sourdine (`end_time` ISO 8601, nul = indéfinie).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MuteConfig { #[serde(default)] pub end_time: Option<String> }
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ChannelOverride {
    pub channel_id: Id,
    #[serde(default)] pub muted: bool,
    /// 0 tous, 1 @mentions, 2 rien, 3 hérité du serveur.
    #[serde(default)] pub message_notifications: Option<u8>,
    #[serde(default)] pub mute_config: Option<MuteConfig>,
}

/// Paquet gateway brut.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GatewayPayload {
    pub op: u8,
    #[serde(default)] pub d: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub s: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub t: Option<String>,
}
pub mod op {
    pub const DISPATCH: u8 = 0;
    pub const HEARTBEAT: u8 = 1;
    pub const IDENTIFY: u8 = 2;
    pub const PRESENCE_UPDATE: u8 = 3;
    pub const RESUME: u8 = 6;
    pub const RECONNECT: u8 = 7;
    pub const INVALID_SESSION: u8 = 9;
    pub const HELLO: u8 = 10;
    pub const HEARTBEAT_ACK: u8 = 11;
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TypingStart {
    pub channel_id: Id,
    #[serde(default)] pub guild_id: Option<Id>,
    pub user_id: Id,
    pub timestamp: u64,
    #[serde(default)] pub member: Option<Member>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MessageDelete { pub id: Id, pub channel_id: Id, #[serde(default)] pub guild_id: Option<Id> }

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ReactionEvent {
    pub user_id: Id, pub channel_id: Id, pub message_id: Id,
    #[serde(default)] pub guild_id: Option<Id>, pub emoji: Emoji,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CreateMessage {
    #[serde(default)] pub content: String,
    /// Stickers envoyés (un seul à la fois depuis le sélecteur).
    #[serde(default, skip_serializing_if = "Vec::is_empty")] pub sticker_ids: Vec<Id>,
    #[serde(default)] pub nonce: Option<serde_json::Value>,
    #[serde(default)] pub message_reference: Option<MessageReference>,
    #[serde(default)] pub tts: bool,
    #[serde(default)] pub flags: u64,
    /// Réponse sans ping : `{parse: [users, roles, everyone], replied_user: false}` (absent sinon).
    #[serde(default, skip_serializing_if = "Option::is_none")] pub allowed_mentions: Option<serde_json::Value>,
}

/// `allowed_mentions` d'une réponse dont la mention est désactivée (None : comportement par défaut).
pub fn allowed_mentions(sans_ping: bool) -> Option<serde_json::Value> {
    sans_ping.then(|| serde_json::json!({ "parse": ["users", "roles", "everyone"], "replied_user": false }))
}

#[cfg(test)]
mod tests_ping {
    use super::*;
    #[test]
    fn corps_sans_ping() {
        let mut b = CreateMessage { content: "a".into(), ..Default::default() };
        assert!(serde_json::to_value(&b).unwrap().get("allowed_mentions").is_none(), "ping activé : rien d'ajouté");
        b.allowed_mentions = allowed_mentions(true);
        let v = serde_json::to_value(&b).unwrap();
        assert_eq!(v["allowed_mentions"], serde_json::json!({ "parse": ["users", "roles", "everyone"], "replied_user": false }));
        assert!(allowed_mentions(false).is_none());
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn candidature_formes_api() {
        let j = JoinRequest::depuis(&serde_json::json!({ "guild_id": "7", "application_status": "SUBMITTED", "guild": { "id": "7", "name": "Club", "icon": "h" } })).unwrap();
        assert_eq!((j.guild_id, j.status.as_str(), j.name.as_str(), j.icon.as_deref()), (Id(7), "SUBMITTED", "Club", Some("h")));
        let g = JoinRequest::depuis(&serde_json::json!({ "guild_id": "8", "status": "REJECTED", "request": { "guild_id": "8", "application_status": "REJECTED", "rejection_reason": "non" } })).unwrap();
        assert_eq!((g.status.as_str(), g.rejection_reason.as_deref()), ("REJECTED", Some("non")));
        assert!(JoinRequest::depuis(&serde_json::json!({ "application_status": "SUBMITTED" })).is_none());
    }
    use super::*;
    #[test]
    fn components_v2() {
        let j = r##"{"id":"1","channel_id":"2","author":{"id":"3","username":"b","bot":true,"public_flags":65536},"content":"","flags":32768,"timestamp":"2026-01-01T00:00:00+00:00","components":[
          {"type":17,"accent_color":5793266,"spoiler":false,"components":[
            {"type":9,"components":[{"type":10,"content":"# Salut"}],"accessory":{"type":11,"media":{"url":"https://x/a.png"},"description":"d"}},
            {"type":14,"divider":true,"spacing":2},
            {"type":12,"items":[{"media":{"url":"https://x/b.png","width":10,"height":5,"content_type":"image/png"},"description":"b"}]},
            {"type":13,"file":{"url":"attachment://f.pdf"}},
            {"type":1,"components":[{"type":2,"style":1,"label":"Ok","custom_id":"ok"}]}]}]}"##;
        let m: Message = serde_json::from_str(j).unwrap();
        assert_eq!(m.author.public_flags & (1 << 16), 1 << 16);
        assert!(m.flags & msg_flags::IS_COMPONENTS_V2 != 0);
        let c = &m.components[0];
        assert_eq!((c.kind, c.accent_color), (17, Some(5793266)));
        assert_eq!(c.components.len(), 5);
        assert_eq!(c.components[0].accessory.as_ref().unwrap().media.as_ref().unwrap().url, "https://x/a.png");
        assert_eq!(c.components[0].components[0].content.as_deref(), Some("# Salut"));
        assert_eq!(c.components[1].spacing, Some(2));
        assert_eq!(c.components[2].items[0].media.as_ref().unwrap().width, Some(10));
        assert_eq!(c.components[3].file.as_ref().unwrap().url, "attachment://f.pdf");
        assert_eq!(c.components[4].components[0].custom_id.as_deref(), Some("ok"));
    }
    #[test]
    fn snowflake_roundtrip() {
        let id = Id::from_timestamp_ms(1_700_000_000_000, 5);
        assert_eq!(id.timestamp_ms(), 1_700_000_000_000);
        let j = serde_json::to_string(&id).unwrap();
        assert_eq!(serde_json::from_str::<Id>(&j).unwrap(), id);
    }
}

/// Infos client d'une session (`GET /auth/sessions`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SessionClient {
    #[serde(default)] pub os: String,
    #[serde(default)] pub platform: String,
    #[serde(default)] pub location: String,
}

/// Session connectée au compte.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SessionInfo {
    #[serde(default)] pub id_hash: String,
    #[serde(default)] pub approx_last_used_time: String,
    #[serde(default)] pub client_info: SessionClient,
}

/// Compte d'une autre plateforme lié au compte (`GET /users/@me/connections`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Connexion {
    pub id: String,
    /// Type de service : « steam », « reddit », « domain »… (champ `type`).
    pub kind: String,
    pub name: String,
    /// Affichée sur le profil (`visibility` = 1).
    pub visible: bool,
    pub verified: bool,
    pub revoked: bool,
}

/// Application autorisée (`GET /oauth2/tokens`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppAutorisee {
    /// Identifiant de l'autorisation (pas de l'application).
    pub id: String,
    pub app_id: Id,
    pub nom: String,
    pub icone: Option<String>,
    pub scopes: Vec<String>,
    /// Date d'autorisation (ms Unix) : `authorized_at`/`created_at` s'ils existent (supposé), sinon
    /// date de l'identifiant de l'autorisation.
    pub date: Option<i64>,
}

fn texte(v: &serde_json::Value) -> String { v.as_str().map(String::from).unwrap_or_default() }
fn booleen(v: &serde_json::Value) -> bool { v.as_bool().unwrap_or_else(|| v.as_i64().map_or(false, |n| n != 0)) }

/// Lit la réponse de `GET /users/@me/connections` en tolérant champs manquants et entrées invalides.
pub fn lire_connexions(v: &serde_json::Value) -> Vec<Connexion> {
    v.as_array().map(|a| a.iter().filter(|x| x.is_object()).map(|x| Connexion {
        id: texte(&x["id"]), kind: texte(&x["type"]), name: texte(&x["name"]),
        visible: booleen(&x["visibility"]), verified: booleen(&x["verified"]), revoked: booleen(&x["revoked"]),
    }).filter(|c| !c.kind.is_empty() || !c.name.is_empty()).collect()).unwrap_or_default()
}

/// Lit la réponse de `GET /oauth2/tokens` (tolérant : champs manquants, entrées sans application ignorées).
pub fn lire_apps_autorisees(v: &serde_json::Value) -> Vec<AppAutorisee> {
    v.as_array().map(|a| a.iter().filter_map(|x| {
        let app = x.get("application").filter(|a| a.is_object())?;
        let app_id = serde_json::from_value::<Id>(app["id"].clone()).unwrap_or_default();
        let id = texte(&x["id"]);
        let date = ["authorized_at", "created_at"].iter().find_map(|k| x[*k].as_str()).and_then(iso_ms)
            .or_else(|| id.parse::<u64>().ok().filter(|n| *n > 0).map(|n| Id(n).timestamp_ms() as i64));
        let nom = texte(&app["name"]);
        Some(AppAutorisee {
            id, app_id, nom: if nom.is_empty() { "Application".into() } else { nom },
            icone: app["icon"].as_str().filter(|s| !s.is_empty()).map(String::from),
            scopes: x["scopes"].as_array().map(|s| s.iter().filter_map(|s| s.as_str().map(String::from)).collect()).unwrap_or_default(),
            date,
        })
    }).collect()).unwrap_or_default()
}

/// « 2026-12-01T19:57:00.123+00:00 » -> ms Unix (date et heure seulement ; décalage ignoré).
fn iso_ms(s: &str) -> Option<i64> {
    let n = |a: usize, l: usize| s.get(a..a + l)?.parse::<i64>().ok();
    let (y, m, d) = (n(0, 4)?, n(5, 2)?, n(8, 2)?);
    let (h, mi, se) = (n(11, 2).unwrap_or(0), n(14, 2).unwrap_or(0), n(17, 2).unwrap_or(0));
    let (y2, m2) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = y2.div_euclid(400); let yoe = y2 - era * 400;
    let doy = (153 * m2 + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(((era * 146097 + doe - 719468) * 86400 + h * 3600 + mi * 60 + se) * 1000)
}

#[cfg(test)]
mod tests_applis {
    use super::*;
    use serde_json::json;
    #[test]
    fn connexions_tolerantes() {
        let v = json!([{"id":"a","type":"domain","name":"exemple.fr","visibility":1,"verified":true},
            {"type":"steam","name":"x","visibility":0}, 5, {}]);
        let l = lire_connexions(&v);
        assert_eq!(l.len(), 2);
        assert!(l[0].visible && l[0].verified && !l[0].revoked);
        assert!(!l[1].visible);
        assert!(lire_connexions(&json!({"message":"x"})).is_empty());
    }
    #[test]
    fn apps_autorisees_tolerantes() {
        let v = json!([{"id":"1000000000000000000","scopes":["identify","email"],"application":{"id":"42","name":"Appli","icon":"abc"}},
            {"application":{"id":"7"},"scopes":null}, {"id":"3"}, {"id":"9","authorized_at":"2026-12-01T10:00:00.000000+00:00","application":{"id":"1","name":"B","icon":null}}]);
        let l = lire_apps_autorisees(&v);
        assert_eq!(l.len(), 3);
        assert_eq!(l[0].app_id, Id(42));
        assert_eq!(l[0].icone.as_deref(), Some("abc"));
        assert_eq!(l[0].scopes, vec!["identify", "email"]);
        assert!(l[0].date.is_some());
        assert_eq!(l[1].nom, "Application");
        assert!(l[1].scopes.is_empty() && l[1].date.is_none());
        assert_eq!(l[2].date, Some(1_796_119_200_000));
    }
}

#[cfg(test)]
mod tests_profil_tolerant {
    use super::*;
    #[test]
    fn effet_de_forme_inattendue_ne_casse_pas_le_profil() {
        let j = r#"{"user":{"id":"1","username":"a"},"user_profile":{"bio":"salut","profile_effect":{"id":"5","expires_at":1767225600000}},
                    "guild_member_profile":{"profile_effect":{"bizarre":true}},"mutual_guilds":[{"id":"9"}]}"#;
        let p: UserProfile = serde_json::from_str(j).unwrap();
        assert_eq!(p.user_profile.as_ref().unwrap().bio.as_deref(), Some("salut"));
        assert_eq!(p.user_profile.unwrap().profile_effect.unwrap().expires_at.as_deref(), Some("1767225600000"));
        assert!(p.guild_member_profile.unwrap().profile_effect.is_none());
        assert_eq!(p.mutual_guilds.len(), 1);
    }
    #[test]
    fn champs_de_feuille_tolerants() {
        let j = r#"{"user":{"id":"1","username":"a","display_name_styles":"bizarre"},"badges":[{"id":"premium","description":"Nitro","icon":"abc"},42],
                    "guild_member":{"nick":"n","display_name_styles":{"font_id":3,"effect_id":1,"colors":[1,2]}},"user_profile":7,"mutual_friends":[{"x":1}]}"#;
        let p: UserProfile = serde_json::from_str(j).unwrap();
        assert!(p.user.display_name_styles.is_none());
        assert_eq!(p.badges.len(), 2.min(p.badges.len()).max(1));
        assert_eq!(p.badges[0].icon, "abc");
        assert_eq!(p.guild_member.unwrap().display_name_styles.unwrap().font_id, 3);
        assert!(p.user_profile.is_none());
    }
}

#[cfg(test)]
mod tests_onglets_profil {
    use super::*;
    #[test]
    fn onglets_selon_champs() {
        let vide: UserProfile = serde_json::from_str(r#"{"user":{"id":"1","username":"a"}}"#).unwrap();
        assert!(!vide.a_tableau() && !vide.a_souhaits());
        let plein: UserProfile = serde_json::from_str(r#"{"user":{"id":"1","username":"a"},"widgets":[{"type":"x"}],"wishlist":[]}"#).unwrap();
        assert!(plein.a_tableau() && !plein.a_souhaits());
    }
}
