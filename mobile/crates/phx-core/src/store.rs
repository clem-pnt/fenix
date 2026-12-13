//! État client, possédé par le thread UI. Applique les événements gateway/REST.
use crate::Event;
use phx_model::*;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct ChannelMessages {
    pub list: Vec<Message>,      // ordre chronologique
    pub loaded: bool,
    pub reached_start: bool,
    pub loading: bool,
    pub version: u64,            // incrémenté à chaque modification (invalidation des caches UI)
    /// Liste chargée autour d'un message (saut) : les plus récents restent à charger (`after`).
    pub detached: bool,
}

/// Recherche en cours dans une conversation.
#[derive(Default, Clone)]
pub struct SearchState {
    pub channel: Id,
    pub query: String,
    pub total: u32,
    pub results: Vec<Message>,
    pub loading: bool,
    pub indexing: bool,
    pub error: Option<String>,
}

/// Posts d'un forum (threads/search) et leur premier message.
#[derive(Default, Clone)]
pub struct ForumList {
    pub threads: Vec<Channel>,
    pub first: HashMap<Id, Message>,
    pub loaded: bool,
}

#[derive(Default)]
pub struct Store {
    pub me: Option<User>,
    pub token: Option<String>,
    pub guilds: Vec<Guild>,
    pub dms: Vec<Channel>,
    pub users: HashMap<Id, User>,
    pub presences: HashMap<Id, String>,
    pub activities: HashMap<Id, Vec<Activity>>,
    pub relationships: Vec<Relationship>,
    pub messages: HashMap<Id, ChannelMessages>,
    pub typing: HashMap<Id, Vec<(Id, std::time::Instant)>>,
    pub pending: HashMap<String, (Id, u64)>, // nonce -> (salon, horodatage local)
    pub failed: Vec<String>,
    pub connected: bool,
    pub login_error: Option<String>,
    pub ready: bool,
    pub version: u64,
    pub pinned_dms: Vec<Id>,
    pub folders: Vec<GuildFolder>,
    pub mentions: HashMap<Id, u32>,
    pub last_read: HashMap<Id, Id>,
    /// Dernier message connu par salon (aperçus de la liste des MP).
    pub previews: HashMap<Id, Message>,
    /// Raison des envois échoués (nonce -> message), lue par l'UI.
    pub send_errors: HashMap<String, String>,
    /// Serveurs et salons (ou catégories) en sourdine : pas de point blanc, mentions conservées.
    pub muted_guilds: HashSet<Id>,
    pub muted_channels: HashSet<Id>,
    /// Fin de sourdine (ms epoch) des salons mis en sourdine pour une durée, posée localement.
    pub mute_until: HashMap<Id, i64>,
    /// Idem pour les serveurs (mute_config.end_time du READY).
    pub guild_mute_until: HashMap<Id, i64>,
    /// Niveau de notification par salon (0 tous, 1 @mentions, 2 rien ; absent = 3 hérité) et par serveur.
    pub chan_level: HashMap<Id, u8>,
    pub guild_level: HashMap<Id, u8>,
    /// Serveurs où @everyone/@here ne compte pas comme mention.
    pub suppress_everyone: HashSet<Id>,
    /// Serveurs : mentions de rôles supprimées, push mobile coupé, salons en sourdine masqués.
    pub suppress_roles: HashSet<Id>,
    pub no_push: HashSet<Id>,
    pub hide_muted: HashSet<Id>,
    /// Drapeaux de réglages par serveur (`flags` de user_guild_settings), absent = 0.
    pub guild_flags: HashMap<Id, u64>,
    /// Salons sans permission de lecture : jamais non lus.
    pub hidden_channels: HashSet<Id>,
    pub no_send: HashSet<Id>,
    pub no_thread_send: HashSet<Id>,
    /// Salons où le mode lent ne s'applique pas à moi (MANAGE_MESSAGES / MANAGE_CHANNELS…).
    pub slow_exempt: HashSet<Id>,
    /// Salons sans CREATE_INSTANT_INVITE.
    pub no_invite: HashSet<Id>,
    /// Serveurs où je peux créer des événements.
    pub event_guilds: HashSet<Id>,
    /// Permissions de base par serveur (voir `Ready::guild_perms`).
    pub guild_perms: HashMap<Id, u64>,
    /// Candidatures d'adhésion en attente (serveurs à candidature) : visibles dans le rail tant que le serveur n'est pas rejoint.
    pub join_requests: Vec<JoinRequest>,
    /// Nom du serveur dont la candidature vient d'être refusée (à annoncer une fois par l'UI).
    pub join_rejected: Vec<(Id, String)>,
    /// Envois refusés par le mode lent (429, code 20016) : (salon, texte, secondes à attendre), à relire par l'UI.
    pub slowed: Vec<(Id, String, f32)>,
    /// Session gateway (READY), requise par POST /interactions.
    pub session_id: String,
    /// Commandes slash envoyées en attente de réponse (voir `interactions`).
    pub interactions: Vec<crate::interactions::InteractionEnCours>,
    /// Dernière modale ouverte par une application (INTERACTION_MODAL_CREATE).
    pub modale: Option<serde_json::Value>,
    /// Dernière réponse d'autocomplétion : (nonce de la requête, choix).
    pub autocompletion: Option<(String, Vec<serde_json::Value>)>,
    /// Messages épinglés par salon (absent : à charger ; None : échec).
    pub pins: HashMap<Id, Option<Vec<Message>>>,
    pub search: Option<SearchState>,
    pub forums: HashMap<Id, ForumList>,
}

/// Instantané persistant (cache local) : affichage immédiat au lancement, avant la gateway.
#[derive(serde::Serialize, serde::Deserialize, Default)]
pub struct Snapshot {
    pub version: u32,
    pub me: Option<User>,
    pub guilds: Vec<Guild>,
    pub dms: Vec<Channel>,
    pub users: Vec<User>,
    pub relationships: Vec<Relationship>,
    pub pinned_dms: Vec<Id>,
    pub folders: Vec<GuildFolder>,
    pub mentions: Vec<(Id, u32)>,
    pub last_read: Vec<(Id, Id)>,
    pub previews: Vec<Message>,
    /// 50 derniers messages des salons récemment consultés.
    pub messages: Vec<(Id, Vec<Message>)>,
    /// Dernières présences connues (remplacées dès READY_SUPPLEMENTAL).
    #[serde(default)] pub presences: Vec<(Id, String, Vec<Activity>)>,
    #[serde(default)] pub muted_guilds: Vec<Id>,
    #[serde(default)] pub muted_channels: Vec<Id>,
    #[serde(default)] pub hidden_channels: Vec<Id>,
    #[serde(default)] pub no_send: Vec<Id>,
    #[serde(default)] pub no_thread_send: Vec<Id>,
    #[serde(default)] pub slow_exempt: Vec<Id>,
    #[serde(default)] pub no_invite: Vec<Id>,
    #[serde(default)] pub event_guilds: Vec<Id>,
    #[serde(default)] pub guild_perms: Vec<(Id, u64)>,
}
pub const SNAPSHOT_VERSION: u32 = 1;

impl Store {
    /// Message mis à jour : fusion avec l'existant (liste du salon, sinon épinglés) pour les mises à jour partielles.
    fn update_message(&self, d: serde_json::Value) -> Option<Message> {
        let id = serde_json::from_value::<Id>(d["id"].clone()).ok();
        let ch = serde_json::from_value::<Id>(d["channel_id"].clone()).ok();
        let old = match (id, ch) {
            (Some(id), Some(ch)) => self.messages.get(&ch).and_then(|c| c.list.iter().find(|x| x.id == id))
                .or_else(|| self.pins.get(&ch).and_then(|p| p.as_ref()).and_then(|p| p.iter().find(|x| x.id == id))),
            _ => None,
        };
        merge_update(old, d)
    }
    pub fn snapshot(&self, recent: &[Id]) -> Snapshot {
        let messages = recent.iter().take(40).filter_map(|id| self.messages.get(id).map(|c| {
            let n = c.list.len(); (*id, c.list[n.saturating_sub(50)..].iter()
                .filter(|m| !m.nonce.as_ref().and_then(|n| n.as_str()).map(|n| self.pending.contains_key(n)).unwrap_or(false)).cloned().collect())
        })).collect();
        Snapshot { version: SNAPSHOT_VERSION, me: self.me.clone(), guilds: self.guilds.clone(), dms: self.dms.clone(),
            users: self.users.values().cloned().collect(), relationships: self.relationships.clone(), pinned_dms: self.pinned_dms.clone(),
            folders: self.folders.clone(), mentions: self.mentions.iter().map(|(a, b)| (*a, *b)).collect(),
            last_read: self.last_read.iter().map(|(a, b)| (*a, *b)).collect(), previews: self.previews.values().cloned().collect(), messages,
            presences: self.presences.iter().map(|(u, st)| (*u, st.clone(), self.activities.get(u).cloned().unwrap_or_default())).collect(),
            muted_guilds: self.muted_guilds.iter().copied().collect(), muted_channels: self.muted_channels.iter().copied().collect(),
            hidden_channels: self.hidden_channels.iter().copied().collect(),
            no_send: self.no_send.iter().copied().collect(), no_thread_send: self.no_thread_send.iter().copied().collect(),
            slow_exempt: self.slow_exempt.iter().copied().collect(), no_invite: self.no_invite.iter().copied().collect(), event_guilds: self.event_guilds.iter().copied().collect(), guild_perms: self.guild_perms.iter().map(|(a, b)| (*a, *b)).collect() }
    }
    /// Restaure un instantané ; les salons restent à recharger (loaded = false) pour afficher le cache puis la version à jour.
    pub fn restore(&mut self, s: Snapshot) -> bool {
        if s.version != SNAPSHOT_VERSION || s.me.is_none() { return false; }
        self.me = s.me; self.guilds = s.guilds; self.dms = s.dms; self.relationships = s.relationships;
        self.users = s.users.into_iter().map(|u| (u.id, u)).collect();
        self.pinned_dms = s.pinned_dms; self.folders = s.folders;
        self.mentions = s.mentions.into_iter().collect(); self.last_read = s.last_read.into_iter().collect();
        self.previews = s.previews.into_iter().map(|m| (m.channel_id, m)).collect();
        self.muted_guilds = s.muted_guilds.into_iter().collect(); self.muted_channels = s.muted_channels.into_iter().collect();
        self.hidden_channels = s.hidden_channels.into_iter().collect();
        self.no_send = s.no_send.into_iter().collect();
        self.no_thread_send = s.no_thread_send.into_iter().collect();
        self.slow_exempt = s.slow_exempt.into_iter().collect();
        self.no_invite = s.no_invite.into_iter().collect();
        self.event_guilds = s.event_guilds.into_iter().collect();
        self.guild_perms = s.guild_perms.into_iter().collect();
        for (u, st, acts) in s.presences { self.presences.insert(u, st); self.activities.insert(u, acts); }
        for (id, list) in s.messages { let c = self.messages.entry(id).or_default(); c.list = list; c.loaded = false; c.version += 1; }
        self.ready = true; self.version += 1;
        true
    }

    pub fn guild(&self, id: Id) -> Option<&Guild> { self.guilds.iter().find(|g| g.id == id) }
    pub fn channel(&self, id: Id) -> Option<&Channel> {
        self.dms.iter().find(|c| c.id == id).or_else(|| self.guilds.iter().flat_map(|g| g.channels.iter()).find(|c| c.id == id))
            .or_else(|| self.guilds.iter().flat_map(|g| g.threads.iter()).find(|c| c.id == id))
            .or_else(|| self.forums.values().flat_map(|f| f.threads.iter()).find(|c| c.id == id))
    }
    /// Fils actifs (non archivés) d'un salon, du plus récent au plus ancien.
    pub fn threads_of(&self, parent: Id) -> Vec<&Channel> {
        let mut v: Vec<&Channel> = self.guilds.iter().flat_map(|g| g.threads.iter()).filter(|t| t.parent_id == Some(parent) && !t.archived()).collect();
        v.sort_by_key(|c| std::cmp::Reverse(c.last_message_id.unwrap_or(c.id)));
        v
    }
    pub fn upsert_thread(&mut self, t: Channel) {
        let Some(gid) = t.guild_id else { return };
        if let Some(f) = t.parent_id.and_then(|p| self.forums.get_mut(&p)) {
            if let Some(x) = f.threads.iter_mut().find(|x| x.id == t.id) { *x = t.clone(); }
        }
        let Some(g) = self.guilds.iter_mut().find(|g| g.id == gid) else { return };
        match g.threads.iter_mut().find(|x| x.id == t.id) { Some(x) => *x = t, None => g.threads.push(t) }
    }
    /// Ajoute ou met à jour un événement (mise à jour gateway sans `user_rsvp` : mon intérêt est conservé).
    pub fn upsert_event(&mut self, mut e: GuildEvent) {
        let Some(gid) = e.guild_id else { return };
        let Some(g) = self.guilds.iter_mut().find(|g| g.id == gid) else { return };
        match g.events.iter_mut().find(|x| x.id == e.id) {
            Some(x) => { if e.user_rsvp.is_none() { e.user_rsvp = x.user_rsvp.take(); } if e.user_count == 0 && x.user_count > 0 && e.creator.is_none() { e.user_count = x.user_count; } if e.creator.is_none() { e.creator = x.creator.take(); } *x = e }
            None => g.events.push(e),
        }
    }
    /// Remplace les événements d'un serveur (réponse de la liste) : le créateur déjà connu est conservé.
    pub fn set_events(&mut self, gid: Id, mut events: Vec<GuildEvent>) {
        let Some(g) = self.guilds.iter_mut().find(|g| g.id == gid) else { return };
        for e in &mut events {
            e.guild_id = Some(gid);
            if let Some(x) = g.events.iter().find(|x| x.id == e.id) { if e.creator.is_none() { e.creator = x.creator.clone(); } if e.user_rsvp.is_none() { e.user_rsvp = x.user_rsvp.clone(); } }
        }
        g.events = events;
    }
    /// Événements à afficher (planifiés ou en cours), le plus proche d'abord.
    pub fn events_of(&self, gid: Id) -> Vec<&GuildEvent> {
        let mut v: Vec<&GuildEvent> = self.guild(gid).map(|g| g.events.iter().filter(|e| e.actif()).collect()).unwrap_or_default();
        v.sort_by(|a, b| a.scheduled_start_time.cmp(&b.scheduled_start_time));
        v
    }
    /// Intérêt pour un événement (mise à jour optimiste) ; renvoie vrai si l'état a changé.
    pub fn set_rsvp(&mut self, gid: Id, eid: Id, on: bool) -> bool {
        let Some(e) = self.guilds.iter_mut().find(|g| g.id == gid).and_then(|g| g.events.iter_mut().find(|e| e.id == eid)) else { return false };
        if e.interesse() == on { return false; }
        e.user_count = if on { e.user_count + 1 } else { e.user_count.saturating_sub(1) };
        e.user_rsvp = on.then(|| serde_json::json!({}));
        self.version += 1;
        true
    }
    pub fn status(&self, u: Id) -> &str {
        match self.presences.get(&u) { Some(s) => s.as_str(), None if Some(u) == self.me.as_ref().map(|m| m.id) => "online", None => "offline" }
    }
    pub fn typing_in(&self, ch: Id) -> Vec<&User> {
        let now = std::time::Instant::now();
        let me = self.me.as_ref().map(|m| m.id);
        self.typing.get(&ch).map(|v| v.iter().filter(|(u, t)| now.duration_since(*t).as_secs() < 10 && Some(*u) != me)
            .filter_map(|(u, _)| self.users.get(u)).collect()).unwrap_or_default()
    }
    fn bump(&mut self, ch: Id) { self.version += 1; if let Some(c) = self.messages.get_mut(&ch) { c.version += 1; } }

    pub fn apply(&mut self, e: Event) {
        self.version += 1;
        match e {
            Event::LoginOk { token } => { self.token = Some(token); self.login_error = None; }
            Event::InstructionsEnvoyees | Event::InscriptionErreur { .. } => {}
            Event::LoginError(m) => self.login_error = Some(m),
            Event::MfaRequired { .. } => {}
            Event::Ready(r) => {
                let r = *r;
                // nouvelle session (pas une reprise) : des messages ont pu être manqués pendant la coupure,
                // les listes déjà chargées seront rechargées à la prochaine ouverture du salon
                for c in self.messages.values_mut() { c.loaded = false; }
                for g in &r.guilds { for m in &g.members { if let Some(u) = &m.user { remplacer_user(&mut self.users, u); } } }
                for c in &r.private_channels { for u in &c.recipients { remplacer_user(&mut self.users, u); } }
                for rel in &r.relationships { remplacer_user(&mut self.users, &rel.user); }
                remplacer_user(&mut self.users, &r.user);
                // nouvelle session : READY (amis, membres en ligne de chaque serveur) puis READY_SUPPLEMENTAL disent qui est
                // en ligne ; les présences de l'instantané ou de la session précédente ne valent plus
                self.presences.clear(); self.activities.clear();
                for p in r.presences.iter().chain(r.guilds.iter().flat_map(|g| g.presences.iter())) { self.noter_presence(p); }
                self.me = Some(r.user);
                self.guilds = r.guilds;
                for g in &mut self.guilds { g.presences.clear(); }
                self.dms = r.private_channels;
                self.relationships = r.relationships;
                self.pinned_dms = r.pinned_dms;
                self.folders = rail_folders(&self.guilds, r.guild_folders);
                for rs in r.read_state { self.mentions.insert(rs.id, rs.mention_count); if let Some(m) = rs.last_message_id { self.last_read.insert(rs.id, m); } }
                self.muted_guilds.clear(); self.muted_channels.clear(); self.mute_until.clear(); self.suppress_everyone.clear();
                self.guild_mute_until.clear(); self.chan_level.clear(); self.guild_level.clear(); self.suppress_roles.clear(); self.no_push.clear(); self.hide_muted.clear(); self.guild_flags.clear();
                for s in r.user_guild_settings { self.apply_guild_settings(s); }
                self.hidden_channels = r.hidden_channels.into_iter().collect();
                self.no_send = r.no_send_channels.into_iter().collect();
                self.no_thread_send = r.no_thread_send_channels.into_iter().collect();
                self.slow_exempt = r.slowmode_exempt_channels.into_iter().collect();
                self.no_invite = r.no_invite_channels.into_iter().collect();
                self.event_guilds = r.event_guilds.into_iter().collect();
                self.guild_perms = r.guild_perms.into_iter().collect();
                self.join_requests.clear();
                for j in r.guild_join_requests { self.upsert_join_request(j); }
                self.session_id = r.session_id;
                self.connected = true;
                self.ready = true;
            }
            Event::Messages { channel, before, messages } => {
                let n = messages.len();
                let mut ms = messages; ms.reverse();
                for m in &ms { note_users(&mut self.users, m); }
                let c = self.messages.entry(channel).or_default();
                if before.is_some() { let mut old = std::mem::take(&mut c.list); ms.append(&mut old); c.list = ms; }
                else { c.list = ms; }
                c.loaded = true; c.loading = false;
                if n < 50 { c.reached_start = true; }
                self.bump(channel);
            }
            Event::MessageSent { nonce, message } => { self.pending.remove(&nonce); self.insert_message(*message); }
            Event::SendFailed { nonce } => { self.failed.push(nonce); }
            Event::SlowMode { nonce, retry_after } => {
                // le message local disparaît ; l'UI récupère le texte (`slowed`) pour le rendre au compositeur
                if let Some((ch, _)) = self.pending.remove(&nonce) {
                    let mut texte = String::new();
                    if let Some(c) = self.messages.get_mut(&ch) {
                        if let Some(m) = c.list.iter().find(|m| m.nonce.as_ref().and_then(|n| n.as_str()) == Some(&nonce)) { texte = m.content.clone(); }
                        c.list.retain(|m| m.nonce.as_ref().and_then(|n| n.as_str()) != Some(&nonce));
                    }
                    self.slowed.push((ch, texte, retry_after));
                    self.bump(ch);
                }
            }
            Event::SendError { nonce, error } => {
                // le message local en attente disparaît : l'UI rend les fichiers et le texte
                if let Some((ch, _)) = self.pending.remove(&nonce) {
                    if let Some(c) = self.messages.get_mut(&ch) { c.list.retain(|m| m.nonce.as_ref().and_then(|n| n.as_str()) != Some(&nonce)); }
                    self.bump(ch);
                }
                self.failed.push(nonce.clone());
                self.send_errors.insert(nonce, error);
            }
            Event::Disconnected(_) => self.connected = false,
            Event::MeUpdated(u) => self.actualiser_compte(u),
            Event::PasswordRequired | Event::IndexCommandes { .. } | Event::ProfilEnregistre | Event::MembreModifie { .. } | Event::EmojiResultat { .. } | Event::AccountError(_) | Event::JetonRenouvele(_) => {}
            Event::GuildEvents { guild, events } => { if let Some(v) = events { self.set_events(guild, v); } }
            Event::EventRsvpFailed { guild, event, on } => { self.set_rsvp(guild, event, !on); }
            Event::Dispatch { t, d } => self.dispatch(&t, d),
            Event::Image { .. } | Event::Media { .. } => {}
            Event::Profile { profile, .. } => { if let Some(p) = profile { self.users.insert(p.user.id, p.user.clone()); } }
            Event::FriendRequest { .. } => {}
            Event::DmOpened(ch) => self.add_dm(*ch),
            Event::MessagesAt { channel, around, after, messages } => {
                let n = messages.len();
                let mut ms = messages; ms.reverse();
                for m in &ms { note_users(&mut self.users, m); }
                let latest = self.channel(channel).and_then(|ch| ch.last_message_id);
                let c = self.messages.entry(channel).or_default();
                c.loading = false; c.loaded = true;
                if after.is_some() {
                    for m in ms { if !c.list.iter().any(|x| x.id == m.id) { let p = c.list.partition_point(|x| x.id < m.id); c.list.insert(p, m); } }
                    if n < 50 { c.detached = false; }
                } else if around.is_some() && !ms.is_empty() {
                    // les plus récents ne sont pas chargés si la page est pleine
                    c.detached = n >= 50 && ms.last().map(|m| Some(m.id) < latest).unwrap_or(false);
                    c.list = ms; c.reached_start = false;
                }
                self.bump(channel);
            }
            Event::Pins { channel, messages } => { self.pins.insert(channel, messages); }
            Event::Search { channel, query, offset, outcome } => {
                if let Some(s) = self.search.as_mut().filter(|s| s.channel == channel && s.query == query) {
                    s.loading = false; s.indexing = false;
                    match outcome {
                        crate::SearchOutcome::Results { total, messages } => {
                            s.total = total; s.error = None;
                            if offset == 0 { s.results = messages; } else { s.results.extend(messages); }
                        }
                        crate::SearchOutcome::Indexing => s.indexing = true,
                        crate::SearchOutcome::Error(e) => s.error = Some(e),
                    }
                }
            }
            Event::Forum { channel, threads, first_messages } => {
                for m in &first_messages { note_users(&mut self.users, m); }
                let f = self.forums.entry(channel).or_default();
                f.threads = threads; f.loaded = true;
                f.first = first_messages.into_iter().map(|m| (m.channel_id, m)).collect();
            }
            Event::Preview { channel, message } => { if let Some(m) = message { note_users(&mut self.users, &m); self.previews.insert(channel, m); } }
            Event::Invite(_) | Event::InvitePreview { .. } | Event::GuildProfile { .. } | Event::InviteJoined { .. } | Event::InviteForm { .. } | Event::Verification { .. } | Event::JoinRequestSent { .. } | Event::JoinRequestWithdrawn { .. } | Event::GuildCreated(_) | Event::PollSent(_) | Event::ThreadCreated(_) | Event::EventCreated(_) | Event::Moderation { .. } | Event::Salon { .. } | Event::Mentions(_) | Event::Sessions(_) | Event::Settings(_) | Event::SettingsError(_) | Event::EcritureEchouee { .. } | Event::Picker { .. } => {}
        }
    }

    /// MP dans l'ordre d'affichage : épinglés (dans leur ordre), puis par activité récente.
    pub fn dm_order(&self) -> Vec<&Channel> {
        let mut pinned: Vec<&Channel> = self.pinned_dms.iter().filter_map(|id| self.dms.iter().find(|c| c.id == *id)).filter(|c| !c.is_message_request).collect();
        let mut rest: Vec<&Channel> = self.dms.iter().filter(|c| !c.is_message_request && !self.pinned_dms.contains(&c.id)).collect();
        rest.sort_by_key(|c| std::cmp::Reverse(c.last_message_id));
        pinned.append(&mut rest);
        pinned
    }
    /// Demandes de messages en attente (plus récentes d'abord).
    pub fn message_requests(&self) -> Vec<&Channel> {
        let mut v: Vec<&Channel> = self.dms.iter().filter(|c| c.is_message_request).collect();
        v.sort_by_key(|c| std::cmp::Reverse(c.last_message_id));
        v
    }
    /// Demande acceptée : le salon devient un MP normal.
    pub fn accept_request(&mut self, id: Id) {
        if let Some(c) = self.dms.iter_mut().find(|c| c.id == id) { c.is_message_request = false; c.is_spam = false; c.is_message_request_timestamp = None; }
        self.version += 1;
    }
    /// Demande refusée : le salon disparaît de la liste.
    pub fn remove_dm(&mut self, id: Id) {
        self.dms.retain(|c| c.id != id);
        self.pinned_dms.retain(|c| *c != id);
        self.version += 1;
    }
    /// Intègre les réglages d'un serveur (READY ou mise à jour) : sourdines avec échéance, niveaux, @everyone.
    fn apply_guild_settings(&mut self, s: UserGuildSettings) {
        if let Some(g) = s.guild_id {
            if s.muted { self.muted_guilds.insert(g); }
            match s.mute_config.as_ref().and_then(|m| m.end_time.as_deref()).and_then(iso_ms).filter(|_| s.muted) { Some(t) => { self.guild_mute_until.insert(g, t); } None => { self.guild_mute_until.remove(&g); } }
            if let Some(l) = s.message_notifications { self.guild_level.insert(g, l); }
            if s.suppress_everyone { self.suppress_everyone.insert(g); }
            if s.suppress_roles { self.suppress_roles.insert(g); }
            if s.mobile_push == Some(false) { self.no_push.insert(g); }
            if s.hide_muted_channels { self.hide_muted.insert(g); }
            if let Some(f) = s.flags.filter(|f| *f != 0) { self.guild_flags.insert(g, f); }
        }
        for o in s.channel_overrides {
            let until = o.mute_config.as_ref().and_then(|m| m.end_time.as_deref()).and_then(iso_ms);
            self.set_channel_muted(o.channel_id, o.muted, until);
            match o.message_notifications { Some(l) if l != 3 => { self.chan_level.insert(o.channel_id, l); } _ => { self.chan_level.remove(&o.channel_id); } }
        }
    }
    /// Niveau de notification d'un salon : 0 tous, 1 @mentions, 2 rien, 3 hérité.
    pub fn channel_level(&self, id: Id) -> u8 { self.chan_level.get(&id).copied().unwrap_or(3) }
    pub fn set_channel_level(&mut self, id: Id, l: u8) {
        if l == 3 { self.chan_level.remove(&id); } else { self.chan_level.insert(id, l); }
        self.version += 1;
    }
    /// Fin de la sourdine active d'un salon (ms epoch), si elle a une échéance.
    pub fn channel_mute_end(&self, id: Id) -> Option<i64> { if self.chan_muted(id) { self.mute_until.get(&id).copied() } else { None } }
    /// Serveur en sourdine, échéance passée levée à la lecture.
    pub fn guild_muted(&self, id: Id) -> bool {
        self.muted_guilds.contains(&id) && self.guild_mute_until.get(&id).map(|t| now_ms() < *t).unwrap_or(true)
    }
    /// Sourdine d'un salon posée localement (`until_ms` : fin éventuelle, epoch ms).
    pub fn set_channel_muted(&mut self, id: Id, muted: bool, until_ms: Option<i64>) {
        if muted { self.muted_channels.insert(id); } else { self.muted_channels.remove(&id); }
        match until_ms.filter(|_| muted) { Some(t) => { self.mute_until.insert(id, t); } None => { self.mute_until.remove(&id); } }
        self.version += 1;
    }
    pub fn unread(&self, ch: &Channel) -> bool {
        match (ch.last_message_id, self.last_read.get(&ch.id)) { (Some(l), Some(r)) => l > *r, _ => false }
    }

    // ---- non-lus et mentions

    /// Salon pris en compte pour les non-lus : ni vocal, ni catégorie, ni masqué.
    fn countable(&self, ch: &Channel) -> bool {
        !matches!(ch.kind, ChannelType::GuildVoice | ChannelType::GuildStageVoice | ChannelType::GuildCategory | ChannelType::GuildDirectory)
            && !self.hidden_channels.contains(&ch.id)
    }
    /// Salon visible pour moi (VIEW_CHANNEL), fils compris via leur salon parent.
    pub fn visible(&self, ch: &Channel) -> bool {
        !self.hidden_channels.contains(&ch.id) && !(ch.is_thread() && ch.parent_id.map(|p| self.hidden_channels.contains(&p)).unwrap_or(false))
    }
    /// Je peux écrire dans ce salon (SEND_MESSAGES, ou SEND_MESSAGES_IN_THREADS du parent pour un fil).
    pub fn can_send(&self, ch: &Channel) -> bool {
        if ch.is_thread() { return !ch.parent_id.map(|p| self.no_thread_send.contains(&p) || self.hidden_channels.contains(&p)).unwrap_or(false); }
        !self.no_send.contains(&ch.id) && !self.hidden_channels.contains(&ch.id)
    }
    /// Délai du mode lent (secondes) qui s'applique à moi dans ce salon : 0 si absent, MP, ou exempté
    /// (pour un fil, l'exemption est celle du salon parent).
    pub fn slowmode_secs(&self, ch: &Channel) -> u32 {
        if ch.guild_id.is_none() || ch.rate_limit_per_user == 0 { return 0; }
        if self.slow_exempt.contains(&ch.id) || ch.parent_id.map(|p| ch.is_thread() && self.slow_exempt.contains(&p)).unwrap_or(false) { return 0; }
        ch.rate_limit_per_user
    }
    /// Permissions de base du serveur (None : inconnues, on ne masque rien).
    pub fn permissions_serveur(&self, guild: Id) -> Option<u64> { self.guild_perms.get(&guild).copied() }
    /// Je peux créer une invitation vers ce salon (serveur, salon visible, CREATE_INSTANT_INVITE).
    pub fn can_invite(&self, ch: &Channel) -> bool {
        ch.guild_id.is_some() && !ch.is_thread() && matches!(ch.kind, ChannelType::GuildText | ChannelType::GuildVoice | ChannelType::GuildAnnouncement | ChannelType::GuildForum)
            && !self.no_invite.contains(&ch.id) && !self.hidden_channels.contains(&ch.id)
    }
    /// Salon en sourdine (lui-même ou sa catégorie).
    pub fn channel_muted(&self, ch: &Channel) -> bool {
        self.chan_muted(ch.id) || ch.parent_id.map(|p| self.chan_muted(p)).unwrap_or(false)
    }
    /// Sourdine d'un salon, échéance locale comprise.
    pub fn chan_muted(&self, id: Id) -> bool {
        if !self.muted_channels.contains(&id) { return false; }
        match self.mute_until.get(&id) {
            Some(t) => now_ms() < *t,
            None => true,
        }
    }
    /// Message plus récent que le dernier lu (salon lisible).
    pub fn channel_unread(&self, id: Id) -> bool {
        self.channel(id).map(|c| self.countable(c) && self.unread(c)).unwrap_or(false)
    }
    pub fn channel_mentions(&self, id: Id) -> u32 {
        if self.hidden_channels.contains(&id) { return 0; }
        self.mentions.get(&id).copied().unwrap_or(0)
    }
    /// Point blanc du serveur : un salon non lu hors sourdine, serveur hors sourdine.
    pub fn guild_unread(&self, id: Id) -> bool {
        if self.guild_muted(id) { return false; }
        self.guild(id).map(|g| g.channels.iter().any(|c| self.countable(c) && !self.channel_muted(c) && self.unread(c))).unwrap_or(false)
    }
    /// Mentions du serveur (conservées même en sourdine).
    pub fn guild_mentions(&self, id: Id) -> u32 {
        self.guild(id).map(|g| g.channels.iter().map(|c| self.channel_mentions(c.id)).sum()).unwrap_or(0)
    }
    /// Total des mentions des MP (chaque message reçu en MP compte).
    pub fn dm_mentions(&self) -> u32 { self.dms.iter().map(|c| self.channel_mentions(c.id)).sum() }
    /// Nombre de MP non lus.
    pub fn dm_unread(&self) -> usize { self.dms.iter().filter(|c| self.unread(c)).count() }

    /// MESSAGE_CREATE : mes messages marquent le salon comme lu ; mention de moi, de mes rôles,
    /// @everyone (sauf serveur qui le supprime) ou MP : mention + 1.
    fn count_unread(&mut self, m: &Message) {
        let Some(me) = self.me.as_ref().map(|u| u.id) else { return };
        let ch = m.channel_id;
        if m.author.id == me { self.last_read.insert(ch, m.id); self.mentions.insert(ch, 0); return; }
        if self.last_read.get(&ch).map(|r| *r >= m.id).unwrap_or(false) { return; }
        if self.messages.get(&ch).map(|c| c.list.iter().any(|x| x.id == m.id)).unwrap_or(false) { return; }
        // pas d'état de lecture : le salon était lu jusqu'au message précédent
        if !self.last_read.contains_key(&ch) {
            let prev = self.channel(ch).and_then(|c| c.last_message_id).filter(|p| *p < m.id).unwrap_or(Id(0));
            self.last_read.insert(ch, prev);
        }
        let gid = m.guild_id.or_else(|| self.channel(ch).and_then(|c| c.guild_id));
        let mentioned = match gid {
            None => self.dms.iter().any(|c| c.id == ch),
            Some(g) => m.mentions.iter().any(|u| u.id == me)
                || (m.mention_everyone && !self.suppress_everyone.contains(&g))
                || (!m.mention_roles.is_empty() && self.guild(g).and_then(|g| g.members.iter().find(|x| x.user.as_ref().map(|u| u.id) == Some(me)))
                    .map(|x| x.roles.iter().any(|r| m.mention_roles.contains(r))).unwrap_or(false)),
        };
        if mentioned { *self.mentions.entry(ch).or_insert(0) += 1; }
    }
    pub fn custom_status(&self, u: Id) -> Option<&Activity> { self.activities.get(&u).and_then(|v| v.iter().find(|a| a.kind == 4)) }
    pub fn game(&self, u: Id) -> Option<&Activity> { self.activities.get(&u).and_then(|v| v.iter().find(|a| a.kind == 0)) }

    pub fn insert_message(&mut self, m: Message) {
        self.previews.insert(m.channel_id, m.clone());
        let ch = m.channel_id;
        // remplace le message local en attente (même nonce)
        let nonce = m.nonce.as_ref().and_then(|n| n.as_str()).map(|s| s.to_string());
        let c = self.messages.entry(ch).or_default();
        if let Some(n) = &nonce {
            if let Some(p) = c.list.iter().position(|x| x.nonce.as_ref().and_then(|v| v.as_str()) == Some(n)) {
                c.list[p] = m.clone(); self.pending.remove(n); self.bump(ch); return;
            }
        }
        if c.list.iter().any(|x| x.id == m.id) { return; }
        let pos = c.list.partition_point(|x| x.id < m.id);
        c.list.insert(pos, m.clone());
        if let Some(t) = self.typing.get_mut(&ch) { t.retain(|(u, _)| *u != m.author.id); }
        for g in self.guilds.iter_mut() { for cc in g.channels.iter_mut() { if cc.id == ch { cc.last_message_id = Some(m.id); } } }
        if let Some(dm) = self.dms.iter_mut().find(|d| d.id == ch) { dm.last_message_id = Some(m.id); }
        self.dms.sort_by_key(|c| std::cmp::Reverse(c.last_message_id));
        self.bump(ch);
    }

    /// Ajout optimiste d'un message local (affiché en attente).
    pub fn push_local(&mut self, ch: Id, content: String, nonce: String) {
        let me = self.me.clone().unwrap_or_default();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
        let m = Message { id: Id::from_timestamp_ms(now, 4095), channel_id: ch, author: me, content,
            timestamp: String::new(), nonce: Some(serde_json::Value::String(nonce.clone())), ..Default::default() };
        self.pending.insert(nonce, (ch, now));
        let c = self.messages.entry(ch).or_default();
        c.list.push(m);
        self.bump(ch);
    }

    /// Ajoute ou remplace un salon d'un serveur connu (les champs absents d'un CHANNEL_UPDATE partiel gardent leur valeur).
    pub fn salon_upsert(&mut self, ch: Channel) {
        let Some(gid) = ch.guild_id else { return };
        let Some(g) = self.guilds.iter_mut().find(|g| g.id == gid) else { return };
        match g.channels.iter_mut().find(|c| c.id == ch.id) {
            Some(c) => { let lm = c.last_message_id; *c = ch; if c.last_message_id.is_none() { c.last_message_id = lm; } }
            None => g.channels.push(ch),
        }
        self.version += 1;
    }
    /// Retire un salon d'un serveur ; si c'est une catégorie, ses salons n'ont plus de parent (comme le serveur).
    pub fn salon_retirer(&mut self, guild: Id, id: Id) {
        let Some(g) = self.guilds.iter_mut().find(|g| g.id == guild) else { return };
        g.channels.retain(|c| c.id != id);
        for c in g.channels.iter_mut().filter(|c| c.parent_id == Some(id)) { c.parent_id = None; }
        g.threads.retain(|t| t.parent_id != Some(id));
        self.version += 1;
    }
    /// Remplace la liste des salons d'un serveur (retour arrière d'une mise à jour optimiste).
    pub fn salons_remplacer(&mut self, guild: Id, salons: Vec<Channel>) {
        if let Some(g) = self.guilds.iter_mut().find(|g| g.id == guild) { g.channels = salons; self.version += 1; }
    }
    /// Ajoute (ou remplace) un MP ; ses destinataires rejoignent l'annuaire des utilisateurs.
    pub fn add_dm(&mut self, ch: Channel) {
        if ch.guild_id.is_some() || !matches!(ch.kind, ChannelType::Dm | ChannelType::GroupDm) { return; }
        for u in &ch.recipients { note_user(&mut self.users, u); }
        match self.dms.iter_mut().find(|c| c.id == ch.id) { Some(c) => *c = ch, None => self.dms.insert(0, ch) }
    }
    /// MP existant avec un utilisateur.
    pub fn dm_with(&self, u: Id) -> Option<Id> {
        self.dms.iter().find(|c| c.kind == ChannelType::Dm && c.recipients.first().map(|r| r.id) == Some(u)).map(|c| c.id)
    }
    /// Type de relation avec un utilisateur (1 ami, 2 bloqué, 3 demande reçue, 4 demande envoyée).
    pub fn relationship(&self, u: Id) -> Option<u8> { self.relationships.iter().find(|r| r.id == u).map(|r| r.kind) }

    fn noter_presence(&mut self, p: &Presence) {
        self.presences.insert(p.user.id, p.status.clone());
        self.activities.insert(p.user.id, p.activities.clone());
    }

    /// Noms, rôles ou couleurs changés : les mises en page des messages sont à refaire.
    fn bump_tout(&mut self) { for c in self.messages.values_mut() { c.version += 1; } }

    /// GUILD_UPDATE : propriétés du serveur seulement ; salons, membres, fils et événements, qui ont leurs propres
    /// événements (et arrivent vides dans ce message), sont conservés.
    fn serveur_maj(&mut self, d: &serde_json::Value) {
        let Some(gid) = id_de(&d["id"]) else { return };
        let d = crate::real::normalize_guild(d.clone());
        let Some(g) = self.guilds.iter_mut().find(|x| x.id == gid) else { return };
        let o = |k: &str| d.get(k).filter(|v| !v.is_null());
        if let Some(n) = o("name").and_then(|v| v.as_str()) { g.name = n.to_string(); }
        if d.get("icon").is_some() { g.icon = d["icon"].as_str().map(String::from); }
        if d.get("banner").is_some() { g.banner = d["banner"].as_str().map(String::from); }
        if d.get("description").is_some() { g.description = d["description"].as_str().map(String::from); }
        if let Some(v) = o("owner_id").and_then(id_de) { g.owner_id = v; }
        if let Some(v) = o("features").and_then(|v| serde_json::from_value(v.clone()).ok()) { g.features = v; }
        if let Some(v) = o("emojis").and_then(|v| serde_json::from_value(v.clone()).ok()) { g.emojis = v; }
        if let Some(v) = o("stickers").and_then(|v| serde_json::from_value(v.clone()).ok()) { g.stickers = v; }
        let roles = o("roles").and_then(|v| serde_json::from_value::<Vec<Role>>(v.clone()).ok()).filter(|r| !r.is_empty());
        let a_roles = roles.is_some();
        if let Some(r) = roles { g.roles = r; }
        if let Some(n) = o("member_count").and_then(|v| v.as_u64()) { g.member_count = n as u32; }
        self.recalculer_permissions(gid);
        if a_roles { self.bump_tout(); }
    }

    /// GUILD_MEMBER_ADD / GUILD_MEMBER_UPDATE : membre ajouté ou remplacé (pseudo, rôles), utilisateur rafraîchi.
    fn membre_maj(&mut self, d: &serde_json::Value, ajout: bool) {
        let Some(gid) = id_de(&d["guild_id"]) else { return };
        let Ok(m) = serde_json::from_value::<Member>(d.clone()) else { return };
        let Some(u) = m.user.clone() else { return };
        remplacer_user(&mut self.users, &u);
        let moi = self.me.as_ref().map(|x| x.id) == Some(u.id);
        let Some(g) = self.guilds.iter_mut().find(|x| x.id == gid) else { return };
        match g.members.iter_mut().find(|x| x.user.as_ref().map(|x| x.id) == Some(u.id)) {
            Some(x) => { let joined = std::mem::take(&mut x.joined_at); *x = m; if x.joined_at.is_empty() { x.joined_at = joined; } }
            None => { g.members.push(m); if ajout { g.member_count += 1; } }
        }
        if moi { self.recalculer_permissions(gid); }
        self.bump_tout();
    }

    /// Recalcule mes restrictions dans un serveur (salons masqués, sans écriture…) après un changement de rôles,
    /// de propriétaire ou de mes rôles, avec le même algorithme que le READY.
    fn recalculer_permissions(&mut self, gid: Id) {
        let Some(me) = self.me.as_ref().map(|m| m.id.0.to_string()) else { return };
        let Some(g) = self.guild(gid) else { return };
        let Ok(v) = serde_json::to_value(g) else { return };
        let salons: Vec<Id> = g.channels.iter().map(|c| c.id).collect();
        let q = crate::real::permissions_full(&v, &me);
        for c in &salons {
            self.hidden_channels.remove(c); self.no_send.remove(c); self.no_thread_send.remove(c);
            self.slow_exempt.remove(c); self.no_invite.remove(c);
        }
        let ids = |l: Vec<String>| l.into_iter().filter_map(|s| s.parse().ok().map(Id)).collect::<Vec<_>>();
        self.hidden_channels.extend(ids(q.hidden)); self.no_send.extend(ids(q.no_send)); self.no_thread_send.extend(ids(q.no_thread));
        self.slow_exempt.extend(ids(q.exempt)); self.no_invite.extend(ids(q.no_invite));
        if q.events { self.event_guilds.insert(gid); } else { self.event_guilds.remove(&gid); }
        match q.base { Some(b) => { self.guild_perms.insert(gid, b); } None => { self.guild_perms.remove(&gid); } }
    }

    fn actualiser_compte(&mut self, utilisateur: User) {
        self.users.insert(utilisateur.id, utilisateur.clone());
        self.me = Some(utilisateur);
    }

    fn dispatch(&mut self, t: &str, d: serde_json::Value) {
        match t {
            "RESUMED" => self.connected = true,
            "USER_UPDATE" => if let Ok(u) = serde_json::from_value(d) { self.actualiser_compte(u); },
            "RELATIONSHIP_ADD" => if let Ok(r) = serde_json::from_value::<Relationship>(d) {
                self.users.insert(r.user.id, r.user.clone());
                match self.relationships.iter_mut().find(|x| x.id == r.id) { Some(x) => *x = r, None => self.relationships.push(r) }
            },
            "RELATIONSHIP_REMOVE" => if let Some(id) = d["id"].as_str().and_then(|x| x.parse().ok()) {
                self.relationships.retain(|x| x.id != Id(id));
            },
            // salon de serveur : liste des salons du serveur mise à jour ; sinon MP
            "CHANNEL_CREATE" | "CHANNEL_UPDATE" if d["guild_id"].is_string() => if let Ok(ch) = serde_json::from_value::<Channel>(d) { self.salon_upsert(ch) },
            "CHANNEL_DELETE" if d["guild_id"].is_string() => if let (Some(g), Some(id)) = (d["guild_id"].as_str().and_then(|x| x.parse().ok()).map(Id), d["id"].as_str().and_then(|x| x.parse().ok()).map(Id)) { self.salon_retirer(g, id) },
            "CHANNEL_CREATE" => if let Ok(ch) = serde_json::from_value::<Channel>(d) { self.add_dm(ch) },
            // acceptation d'une demande : le salon revient sans is_message_request
            "CHANNEL_UPDATE" => if let Ok(ch) = serde_json::from_value::<Channel>(d) {
                if self.dms.iter().any(|c| c.id == ch.id) { self.add_dm(ch); self.version += 1; }
            },
            "CHANNEL_DELETE" => if let Some(id) = d["id"].as_str().and_then(|x| x.parse().ok()).map(Id) {
                if d["guild_id"].is_null() && self.dms.iter().any(|c| c.id == id) { self.remove_dm(id); }
            },
            // groupe privé : quelqu'un entre ou sort (les autres membres reçoivent l'événement)
            "CHANNEL_RECIPIENT_ADD" | "CHANNEL_RECIPIENT_REMOVE" => if let (Some(id), Ok(u)) = (d["channel_id"].as_str().and_then(|x| x.parse().ok()).map(Id), serde_json::from_value::<User>(d["user"].clone())) {
                if let Some(c) = self.dms.iter_mut().find(|c| c.id == id) {
                    c.recipients.retain(|r| r.id != u.id);
                    if t == "CHANNEL_RECIPIENT_ADD" { c.recipients.push(u); }
                    self.version += 1;
                }
            },
            "USER_GUILD_SETTINGS_UPDATE" => if let Ok(s) = serde_json::from_value::<UserGuildSettings>(d) {
                // l'événement remplace les réglages du serveur (ou des MP) concerné
                let chans: Vec<Id> = match s.guild_id {
                    Some(g) => self.guild(g).map(|g| g.channels.iter().map(|c| c.id).collect()).unwrap_or_default(),
                    None => self.dms.iter().map(|c| c.id).collect(),
                };
                for id in chans.into_iter().chain(s.channel_overrides.iter().map(|o| o.channel_id)) {
                    self.muted_channels.remove(&id); self.mute_until.remove(&id); self.chan_level.remove(&id);
                }
                if let Some(g) = s.guild_id { self.muted_guilds.remove(&g); self.guild_mute_until.remove(&g); self.guild_level.remove(&g); self.suppress_everyone.remove(&g); self.suppress_roles.remove(&g); self.no_push.remove(&g); self.hide_muted.remove(&g); self.guild_flags.remove(&g); }
                self.apply_guild_settings(s);
                self.version += 1;
            },
            // réponse à l'op 8 (utilisateurs mentionnés inconnus) : complète l'annuaire
            "GUILD_MEMBERS_CHUNK" => if let Some(a) = d["members"].as_array() {
                for m in a { if let Ok(u) = serde_json::from_value::<User>(m["user"].clone()) { note_user(&mut self.users, &u); } }
                self.version += 1;
                for c in self.messages.values_mut() { c.version += 1; } // mises en page à refaire avec les noms
            },
            "INTERACTION_CREATE" | "INTERACTION_SUCCESS" | "INTERACTION_FAILURE" | "INTERACTION_MODAL_CREATE" | "APPLICATION_COMMAND_AUTOCOMPLETE_RESPONSE" => { self.apply_interaction(t, &d); }
            "MESSAGE_CREATE" => if let Ok(m) = serde_json::from_value::<Message>(d) {
                self.interaction_repondue(&m);
                note_users(&mut self.users, &m);
                self.count_unread(&m);
                self.insert_message(m)
            },
            "MESSAGE_UPDATE" => if let Some(m) = self.update_message(d) {
                note_users(&mut self.users, &m);
                let ch = m.channel_id;
                if let Some(Some(p)) = self.pins.get_mut(&ch) {
                    p.retain(|x| x.id != m.id);
                    if m.pinned { p.insert(0, m.clone()); }
                }
                if let Some(c) = self.messages.get_mut(&ch) { if let Some(x) = c.list.iter_mut().find(|x| x.id == m.id) { *x = m; } }
                self.bump(ch);
            },
            "MESSAGE_DELETE" => if let Ok(m) = serde_json::from_value::<MessageDelete>(d) {
                if let Some(c) = self.messages.get_mut(&m.channel_id) { c.list.retain(|x| x.id != m.id); }
                self.bump(m.channel_id);
            },
            "MESSAGE_REACTION_ADD" | "MESSAGE_REACTION_REMOVE" => if let Ok(r) = serde_json::from_value::<ReactionEvent>(d) {
                let add = t.ends_with("ADD");
                let me = self.me.as_ref().map(|m| m.id) == Some(r.user_id);
                if let Some(c) = self.messages.get_mut(&r.channel_id) { if let Some(m) = c.list.iter_mut().find(|x| x.id == r.message_id) {
                    // émoji perso : l'identifiant suffit (le nom peut avoir changé)
                    let pos = m.reactions.iter().position(|x| x.emoji.id == r.emoji.id && (r.emoji.id.is_some() || x.emoji.name == r.emoji.name));
                    match (pos, add) {
                        (Some(p), true) => { m.reactions[p].count += 1; if me { m.reactions[p].me = true; } }
                        (None, true) => m.reactions.push(Reaction { count: 1, me, emoji: r.emoji }),
                        (Some(p), false) => { m.reactions[p].count = m.reactions[p].count.saturating_sub(1); if me { m.reactions[p].me = false; }
                            if m.reactions[p].count == 0 { m.reactions.remove(p); } }
                        _ => {}
                    }
                } }
                self.bump(r.channel_id);
            },
            "TYPING_START" => if let Ok(ts) = serde_json::from_value::<TypingStart>(d) {
                let v = self.typing.entry(ts.channel_id).or_default();
                v.retain(|(u, _)| *u != ts.user_id);
                v.push((ts.user_id, std::time::Instant::now()));
            },
            "PRESENCE_UPDATE" => if let Ok(p) = serde_json::from_value::<Presence>(d.clone()) {
                let d_user = d["user"].clone();
                // la présence peut porter l'utilisateur complet (nouveau nom, nouvel avatar)
                if let Ok(u) = serde_json::from_value::<User>(d_user) { remplacer_user(&mut self.users, &u); }
                self.noter_presence(&p);
            },
            "GUILD_UPDATE" => self.serveur_maj(&d),
            // liste complète des émojis perso du serveur (ajout, renommage, suppression)
            "GUILD_EMOJIS_UPDATE" => if let (Some(g), Ok(e)) = (id_de(&d["guild_id"]), serde_json::from_value::<Vec<Emoji>>(d["emojis"].clone())) {
                if let Some(gu) = self.guilds.iter_mut().find(|x| x.id == g) { gu.emojis = e; }
            },
            "GUILD_MEMBER_ADD" | "GUILD_MEMBER_UPDATE" => self.membre_maj(&d, t == "GUILD_MEMBER_ADD"),
            "GUILD_MEMBER_REMOVE" => if let (Some(g), Some(u)) = (id_de(&d["guild_id"]), id_de(&d["user"]["id"])) {
                if let Some(gu) = self.guilds.iter_mut().find(|x| x.id == g) {
                    let avant = gu.members.len();
                    gu.members.retain(|m| m.user.as_ref().map(|x| x.id) != Some(u));
                    if gu.members.len() < avant { gu.member_count = gu.member_count.saturating_sub(1); }
                }
            },
            "GUILD_ROLE_CREATE" | "GUILD_ROLE_UPDATE" => if let (Some(g), Ok(r)) = (id_de(&d["guild_id"]), serde_json::from_value::<Role>(d["role"].clone())) {
                if let Some(gu) = self.guilds.iter_mut().find(|x| x.id == g) {
                    match gu.roles.iter_mut().find(|x| x.id == r.id) { Some(x) => *x = r, None => gu.roles.push(r) }
                    self.recalculer_permissions(g);
                    self.bump_tout();
                }
            },
            "GUILD_ROLE_DELETE" => if let (Some(g), Some(r)) = (id_de(&d["guild_id"]), id_de(&d["role_id"])) {
                if let Some(gu) = self.guilds.iter_mut().find(|x| x.id == g) {
                    gu.roles.retain(|x| x.id != r);
                    for m in &mut gu.members { m.roles.retain(|x| *x != r); }
                    self.recalculer_permissions(g);
                    self.bump_tout();
                }
            },
            "MESSAGE_ACK" => if let (Some(c), Some(m)) = (d["channel_id"].as_str().and_then(|x| x.parse().ok()), d["message_id"].as_str().and_then(|x| x.parse().ok())) {
                self.last_read.insert(Id(c), Id(m)); self.mentions.insert(Id(c), d["mention_count"].as_u64().unwrap_or(0) as u32);
            },
            // serveur rejoint (ou redevenu disponible) : même forme que les serveurs de READY
            "GUILD_CREATE" => if d["unavailable"].as_bool() != Some(true) {
                if let Ok(mut g) = serde_json::from_value::<Guild>(d) {
                    self.join_requests.retain(|j| j.guild_id != g.id);
                    for m in &g.members { if let Some(u) = &m.user { self.users.insert(u.id, u.clone()); } }
                    for p in std::mem::take(&mut g.presences) { self.noter_presence(&p); }
                    match self.guilds.iter_mut().find(|x| x.id == g.id) { Some(x) => *x = g, None => self.guilds.push(g) }
                    let folders = std::mem::take(&mut self.folders);
                    self.folders = rail_folders(&self.guilds, folders);
                    // serveur rejoint : la candidature (acceptée) n'a plus lieu d'être
                    self.version += 1;
                }
            },
            "GUILD_JOIN_REQUEST_CREATE" | "GUILD_JOIN_REQUEST_UPDATE" => if let Some(j) = JoinRequest::depuis(&d) { self.upsert_join_request(j) },
            "GUILD_JOIN_REQUEST_DELETE" => if let Some(g) = d["guild_id"].as_str().and_then(|x| x.parse().ok()).map(Id) { self.join_requests.retain(|j| j.guild_id != g) },
            "GUILD_SCHEDULED_EVENT_CREATE" | "GUILD_SCHEDULED_EVENT_UPDATE" => if let Ok(e) = serde_json::from_value::<GuildEvent>(d) { self.upsert_event(e) },
            "GUILD_SCHEDULED_EVENT_DELETE" => if let (Some(gid), Some(id)) = (d["guild_id"].as_str().and_then(|x| x.parse().ok()).map(Id), d["id"].as_str().and_then(|x| x.parse().ok()).map(Id)) {
                if let Some(g) = self.guilds.iter_mut().find(|g| g.id == gid) { g.events.retain(|e| e.id != id); }
            },
            "GUILD_SCHEDULED_EVENT_USER_ADD" | "GUILD_SCHEDULED_EVENT_USER_REMOVE" => {
                let id = |k: &str| d[k].as_str().and_then(|x| x.parse().ok()).map(Id);
                let (Some(gid), Some(eid), Some(uid)) = (id("guild_id"), id("guild_scheduled_event_id"), id("user_id")) else { return };
                let (ajout, moi) = (t.ends_with("ADD"), self.me.as_ref().map(|m| m.id) == Some(uid));
                if let Some(e) = self.guilds.iter_mut().find(|g| g.id == gid).and_then(|g| g.events.iter_mut().find(|e| e.id == eid)) {
                    if moi { if ajout != e.interesse() { e.user_count = if ajout { e.user_count + 1 } else { e.user_count.saturating_sub(1) }; } e.user_rsvp = ajout.then(|| serde_json::json!({})); }
                    else { e.user_count = if ajout { e.user_count + 1 } else { e.user_count.saturating_sub(1) }; }
                }
            }
            "THREAD_CREATE" | "THREAD_UPDATE" => if let Ok(t) = serde_json::from_value::<Channel>(d) { self.upsert_thread(t) },
            "THREAD_DELETE" => if let Ok(t) = serde_json::from_value::<Channel>(d) {
                for g in self.guilds.iter_mut() { g.threads.retain(|x| x.id != t.id); }
                for f in self.forums.values_mut() { f.threads.retain(|x| x.id != t.id); }
            },
            "THREAD_LIST_SYNC" => if let Some(gid) = d["guild_id"].as_str().and_then(|x| x.parse().ok()).map(Id) {
                // channel_ids absent : tous les fils du serveur sont remplacés
                let parents: Option<Vec<Id>> = d["channel_ids"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()?.parse().ok().map(Id)).collect());
                let threads: Vec<Channel> = d["threads"].as_array().map(|a| a.iter().filter_map(|t| serde_json::from_value(t.clone()).ok()).collect()).unwrap_or_default();
                if let Some(g) = self.guilds.iter_mut().find(|g| g.id == gid) {
                    match &parents { Some(p) => g.threads.retain(|t| !t.parent_id.map(|x| p.contains(&x)).unwrap_or(false)), None => g.threads.clear() }
                    for mut t in threads { t.guild_id = Some(gid); g.threads.retain(|x| x.id != t.id); g.threads.push(t); }
                }
            },
            "CHANNEL_PINS_UPDATE" => if let Some(c) = d["channel_id"].as_str().and_then(|x| x.parse().ok()) { self.pins.remove(&Id(c)); },
            "MESSAGE_POLL_VOTE_ADD" | "MESSAGE_POLL_VOTE_REMOVE" => {
                let id = |k: &str| d[k].as_str().and_then(|x| x.parse().ok()).map(Id);
                let (Some(ch), Some(mid), Some(uid)) = (id("channel_id"), id("message_id"), id("user_id")) else { return };
                let answer = d["answer_id"].as_u64().or_else(|| d["answer_id"].as_str().and_then(|x| x.parse().ok())).unwrap_or(0) as u32;
                let me = self.me.as_ref().map(|m| m.id) == Some(uid);
                if let Some(poll) = self.messages.get_mut(&ch).and_then(|c| c.list.iter_mut().find(|m| m.id == mid)).and_then(|m| m.poll.as_mut()) {
                    apply_vote(poll, answer, me, t.ends_with("ADD"));
                }
                self.bump(ch);
            }
            "VOICE_STATE_UPDATE" => if let Ok(v) = serde_json::from_value::<VoiceState>(d) {
                if let Some(g) = v.guild_id.and_then(|gid| self.guilds.iter_mut().find(|g| g.id == gid)) {
                    g.voice_states.retain(|x| x.user_id != v.user_id);
                    if v.channel_id.is_some() { g.voice_states.push(v); }
                    self.version += 1;
                }
            },
            "READY_SUPPLEMENTAL" => if let Ok(ps) = serde_json::from_value::<Vec<Presence>>(d["presences"].clone()) {
                for p in ps { self.presences.insert(p.user.id, p.status); self.activities.insert(p.user.id, p.activities); }
            },
            _ => {}
        }
    }
}

/// Applique un vote (ou son retrait) aux résultats d'un sondage.
pub fn apply_vote(poll: &mut Poll, answer: u32, me: bool, add: bool) {
    let res = poll.results.get_or_insert_with(Default::default);
    let i = match res.answer_counts.iter().position(|c| c.id == answer) {
        Some(i) => i,
        None => { res.answer_counts.push(PollAnswerCount { id: answer, count: 0, me_voted: false }); res.answer_counts.len() - 1 }
    };
    let c = &mut res.answer_counts[i];
    if add { if !(me && c.me_voted) { c.count += 1; } if me { c.me_voted = true; } }
    else { if !me || c.me_voted { c.count = c.count.saturating_sub(1); } if me { c.me_voted = false; } }
}

/// Ordre du rail : dossiers des réglages limités aux serveurs présents ; les serveurs absents des
/// réglages (rejoints récemment) passent en tête, du plus récent au plus ancien, comme le client officiel.
impl Store {
    /// Candidature reçue (READY ou gateway) : en attente (SUBMITTED) elle est ajoutée ou mise à jour (nom et icône
    /// déjà connus conservés) ; acceptée, retirée (le serveur arrive par GUILD_CREATE) ; refusée, retirée et signalée.
    pub fn upsert_join_request(&mut self, mut j: JoinRequest) {
        self.version += 1;
        let ancien = self.join_requests.iter().position(|x| x.guild_id == j.guild_id);
        if let Some(i) = ancien {
            if j.name.is_empty() { j.name = self.join_requests[i].name.clone(); }
            if j.icon.is_none() { j.icon = self.join_requests[i].icon.clone(); }
        }
        match j.status.as_str() {
            "SUBMITTED" => match ancien { Some(i) => self.join_requests[i] = j, None => self.join_requests.push(j) },
            "REJECTED" => {
                // signalé à chaque fois (READY compris) : l'UI ne l'annonce qu'une fois grâce aux refus déjà vus gardés en cache
                self.join_requests.retain(|x| x.guild_id != j.guild_id);
                self.join_rejected.push((j.guild_id, if j.name.is_empty() { "ce serveur".into() } else { j.name }));
            }
            _ => self.join_requests.retain(|x| x.guild_id != j.guild_id),
        }
    }
}

/// Dossiers lus dans les réglages protobuf, mis à la forme du rail (serveurs inconnus retirés, isolés en tête).
pub fn dossiers_du_proto(guilds: &[Guild], d: Vec<crate::proto::Dossier>) -> Vec<GuildFolder> {
    let f = d.into_iter().map(|x| GuildFolder { id: x.id, name: x.nom, color: x.couleur.map(|c| c as u32), guild_ids: x.serveurs.into_iter().map(Id).collect() }).collect();
    rail_folders(guilds, f)
}

fn rail_folders(guilds: &[Guild], folders: Vec<GuildFolder>) -> Vec<GuildFolder> {
    let has = |id: &Id| guilds.iter().any(|g| g.id == *id);
    let mut out: Vec<GuildFolder> = folders.into_iter().map(|mut f| { f.guild_ids.retain(has); f }).filter(|f| !f.guild_ids.is_empty()).collect();
    let mut loose: Vec<&Guild> = guilds.iter().filter(|g| !out.iter().any(|f| f.guild_ids.contains(&g.id))).collect();
    loose.sort_by(|a, b| b.joined_at.cmp(&a.joined_at));
    let head = loose.into_iter().map(|g| GuildFolder { id: None, name: None, color: None, guild_ids: vec![g.id] });
    head.chain(out.drain(..)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn candidatures() {
        let mut s = Store::default();
        let d = |t: &str, d: serde_json::Value| Event::Dispatch { t: t.into(), d };
        // création : forme enveloppée (supposée) puis mise à jour sans nom : le nom est conservé
        s.apply(d("GUILD_JOIN_REQUEST_CREATE", serde_json::json!({ "guild_id": "40", "status": "SUBMITTED", "request": { "guild_id": "40", "application_status": "SUBMITTED", "guild": { "id": "40", "name": "Atelier", "icon": "ab" } } })));
        assert_eq!(s.join_requests.len(), 1);
        assert_eq!((s.join_requests[0].name.as_str(), s.join_requests[0].icon.as_deref()), ("Atelier", Some("ab")));
        s.apply(d("GUILD_JOIN_REQUEST_UPDATE", serde_json::json!({ "guild_id": "40", "request": { "guild_id": "40", "application_status": "SUBMITTED" } })));
        assert_eq!((s.join_requests.len(), s.join_requests[0].name.as_str()), (1, "Atelier"));
        // acceptée : retirée sans message ; GUILD_CREATE retire aussi
        s.apply(d("GUILD_JOIN_REQUEST_UPDATE", serde_json::json!({ "guild_id": "40", "request": { "guild_id": "40", "application_status": "APPROVED" } })));
        assert!(s.join_requests.is_empty() && s.join_rejected.is_empty());
        s.apply(d("GUILD_JOIN_REQUEST_CREATE", serde_json::json!({ "guild_id": "41", "request": { "guild_id": "41", "application_status": "SUBMITTED", "guild": { "id": "41", "name": "Club" } } })));
        s.apply(d("GUILD_CREATE", serde_json::json!({ "id": "41", "name": "Club", "channels": [] })));
        assert!(s.join_requests.is_empty());
        // refusée : retirée et signalée ; DELETE retire
        s.apply(d("GUILD_JOIN_REQUEST_CREATE", serde_json::json!({ "guild_id": "42", "request": { "guild_id": "42", "application_status": "SUBMITTED", "guild": { "id": "42", "name": "Loge" } } })));
        s.apply(d("GUILD_JOIN_REQUEST_UPDATE", serde_json::json!({ "guild_id": "42", "request": { "guild_id": "42", "application_status": "REJECTED" } })));
        assert!(s.join_requests.is_empty());
        assert_eq!(s.join_rejected.last().map(|r| r.1.as_str()), Some("Loge"));
        s.apply(d("GUILD_JOIN_REQUEST_CREATE", serde_json::json!({ "guild_id": "43", "request": { "guild_id": "43", "application_status": "SUBMITTED" } })));
        s.apply(d("GUILD_JOIN_REQUEST_DELETE", serde_json::json!({ "guild_id": "43", "user_id": "1" })));
        assert!(s.join_requests.is_empty());
    }
    #[test]
    fn relations_et_mp() {
        let mut s = Store::default();
        let d = |t: &str, d: serde_json::Value| Event::Dispatch { t: t.into(), d };
        s.apply(d("RELATIONSHIP_ADD", serde_json::json!({ "id": "5", "type": 3, "user": { "id": "5", "username": "lune" } })));
        assert_eq!(s.relationship(Id(5)), Some(3));
        s.apply(d("RELATIONSHIP_ADD", serde_json::json!({ "id": "5", "type": 1, "user": { "id": "5", "username": "lune" } })));
        assert_eq!(s.relationships.len(), 1);
        assert_eq!(s.relationship(Id(5)), Some(1));
        s.apply(d("RELATIONSHIP_REMOVE", serde_json::json!({ "id": "5", "type": 1 })));
        assert_eq!(s.relationship(Id(5)), None);
        s.apply(d("CHANNEL_CREATE", serde_json::json!({ "id": "9", "type": 1, "recipients": [{ "id": "5", "username": "lune" }] })));
        assert_eq!(s.dm_with(Id(5)), Some(Id(9)));
    }

    #[test]
    fn non_lus_et_mentions() {
        let mut s = Store::default();
        let ready = serde_json::json!({ "v": 10, "session_id": "x", "user": { "id": "1", "username": "moi" },
            "guilds": [{ "id": "10", "name": "S", "members": [{ "user": { "id": "1", "username": "moi" }, "roles": ["77"] }], "channels": [
                { "id": "11", "type": 0, "last_message_id": "500" },
                { "id": "12", "type": 0, "last_message_id": "300" },
                { "id": "13", "type": 2, "last_message_id": "900" },
                { "id": "14", "type": 0, "last_message_id": "900" } ] },
              { "id": "20", "name": "Muet", "channels": [{ "id": "21", "type": 0, "last_message_id": "900" }] }],
            "private_channels": [{ "id": "30", "type": 1, "last_message_id": "100", "recipients": [{ "id": "2", "username": "lune" }] }],
            "read_state": [{ "id": "11", "last_message_id": "400", "mention_count": 2 }, { "id": "12", "last_message_id": "300" },
                { "id": "13", "last_message_id": "1" }, { "id": "14", "last_message_id": "1" }, { "id": "21", "last_message_id": "1", "mention_count": 1 },
                { "id": "30", "last_message_id": "100" }],
            "user_guild_settings": [{ "guild_id": "20", "muted": true }],
            "hidden_channels": ["14"] });
        s.apply(Event::Ready(Box::new(serde_json::from_value(ready).unwrap())));
        assert!(s.channel_unread(Id(11)) && !s.channel_unread(Id(12)));
        assert!(!s.channel_unread(Id(13)), "vocal ignoré");
        assert!(!s.channel_unread(Id(14)), "salon masqué ignoré");
        assert_eq!(s.guild_mentions(Id(10)), 2);
        assert!(s.guild_unread(Id(10)));
        assert!(!s.guild_unread(Id(20)), "serveur en sourdine : pas de point");
        assert_eq!(s.guild_mentions(Id(20)), 1, "mentions conservées en sourdine");
        let d = |t: &str, d: serde_json::Value| Event::Dispatch { t: t.into(), d };
        // MP reçu : mention + 1
        s.apply(d("MESSAGE_CREATE", serde_json::json!({ "id": "600", "channel_id": "30", "author": { "id": "2", "username": "lune" }, "content": "a", "timestamp": "" })));
        assert_eq!(s.dm_mentions(), 1); assert_eq!(s.dm_unread(), 1);
        // mention de rôle dans le salon 12
        s.apply(d("MESSAGE_CREATE", serde_json::json!({ "id": "700", "channel_id": "12", "guild_id": "10", "author": { "id": "2", "username": "lune" }, "content": "a", "timestamp": "", "mention_roles": ["77"] })));
        assert_eq!(s.channel_mentions(Id(12)), 1); assert!(s.channel_unread(Id(12)));
        // simple message : non lu sans mention
        s.apply(d("MESSAGE_CREATE", serde_json::json!({ "id": "710", "channel_id": "12", "guild_id": "10", "author": { "id": "2", "username": "lune" }, "content": "b", "timestamp": "" })));
        assert_eq!(s.channel_mentions(Id(12)), 1);
        // mon message : salon lu
        s.apply(d("MESSAGE_CREATE", serde_json::json!({ "id": "720", "channel_id": "12", "guild_id": "10", "author": { "id": "1", "username": "moi" }, "content": "c", "timestamp": "" })));
        assert!(!s.channel_unread(Id(12))); assert_eq!(s.channel_mentions(Id(12)), 0);
        // accusé de lecture
        s.apply(d("MESSAGE_ACK", serde_json::json!({ "channel_id": "11", "message_id": "500" })));
        assert!(!s.channel_unread(Id(11))); assert_eq!(s.guild_mentions(Id(10)), 0);
    }

    #[test]
    fn etats_vocaux() {
        use serde_json::json;
        let mut s = Store::default();
        let d = |t: &str, d: serde_json::Value| Event::Dispatch { t: t.into(), d };
        s.apply(d("GUILD_CREATE", json!({ "id": "30", "name": "Club", "channels": [{ "id": "31", "type": 2 }],
            "voice_states": [{ "user_id": "5", "channel_id": "31", "self_mute": true }] })));
        assert_eq!(s.guild(Id(30)).map(|g| g.voice_states.len()), Some(1));
        s.apply(d("VOICE_STATE_UPDATE", json!({ "guild_id": "30", "user_id": "6", "channel_id": "31" })));
        s.apply(d("VOICE_STATE_UPDATE", json!({ "guild_id": "30", "user_id": "5", "channel_id": null })));
        let v: Vec<u64> = s.guild(Id(30)).unwrap().voice_states.iter().map(|x| x.user_id.0).collect();
        assert_eq!(v, vec![6]);
    }

    #[test]
    fn guild_create_ajoute_le_serveur() {
        use serde_json::json;
        let mut s = Store::default();
        let d = |t: &str, d: serde_json::Value| Event::Dispatch { t: t.into(), d };
        s.apply(d("GUILD_CREATE", json!({ "id": "30", "unavailable": true })));
        assert!(s.guild(Id(30)).is_none());
        let g = json!({ "id": "30", "name": "Neuf", "channels": [{ "id": "31", "type": 0 }], "members": [{ "user": { "id": "5", "username": "a" }, "roles": [] }] });
        s.apply(d("GUILD_CREATE", g.clone()));
        assert_eq!(s.guild(Id(30)).map(|g| g.name.as_str()), Some("Neuf"));
        assert!(s.channel(Id(31)).is_some());
        assert!(s.users.contains_key(&Id(5)));
        assert!(s.folders.iter().any(|f| f.guild_ids == vec![Id(30)]));
        s.apply(d("GUILD_CREATE", g));
        assert_eq!(s.guilds.len(), 1, "pas de doublon");
    }

    #[test]
    fn fils_sondages_saut() {
        use serde_json::json;
        let mut s = Store::default();
        let d = |t: &str, d: serde_json::Value| Event::Dispatch { t: t.into(), d };
        s.me = Some(User { id: Id(1), ..Default::default() });
        s.guilds.push(Guild { id: Id(10), channels: vec![Channel { id: Id(11), guild_id: Some(Id(10)), ..Default::default() }], ..Default::default() });
        s.apply(d("THREAD_CREATE", json!({ "id": "12", "type": 11, "guild_id": "10", "parent_id": "11", "name": "fil" })));
        assert_eq!(s.threads_of(Id(11)).len(), 1);
        assert!(s.channel(Id(12)).is_some());
        s.apply(d("THREAD_UPDATE", json!({ "id": "12", "type": 11, "guild_id": "10", "parent_id": "11", "name": "fil", "thread_metadata": { "archived": true } })));
        assert!(s.threads_of(Id(11)).is_empty());
        s.apply(d("THREAD_LIST_SYNC", json!({ "guild_id": "10", "threads": [{ "id": "13", "type": 11, "parent_id": "11", "name": "autre" }] })));
        assert_eq!(s.threads_of(Id(11))[0].id, Id(13));
        s.apply(d("THREAD_DELETE", json!({ "id": "13", "type": 11, "guild_id": "10", "parent_id": "11" })));
        assert!(s.channel(Id(13)).is_none());
        // sondage : le vote local puis l'événement gateway ne comptent qu'une fois
        let m = Message { id: Id(20), channel_id: Id(11), poll: Some(Poll::default()), ..Default::default() };
        s.apply(Event::Messages { channel: Id(11), before: None, messages: vec![m] });
        let vote = json!({ "user_id": "1", "channel_id": "11", "message_id": "20", "answer_id": 2 });
        s.apply(d("MESSAGE_POLL_VOTE_ADD", vote.clone()));
        s.apply(d("MESSAGE_POLL_VOTE_ADD", vote.clone()));
        let c = &s.messages[&Id(11)].list[0].poll.as_ref().unwrap().results.as_ref().unwrap().answer_counts[0];
        assert_eq!((c.count, c.me_voted), (1, true));
        s.apply(d("MESSAGE_POLL_VOTE_REMOVE", vote));
        assert_eq!(s.messages[&Id(11)].list[0].poll.as_ref().unwrap().results.as_ref().unwrap().answer_counts[0].count, 0);
        // saut : liste remplacée autour du message, puis complétée vers le bas
        let page: Vec<Message> = (0..50).rev().map(|i| Message { id: Id(100 + i), channel_id: Id(11), ..Default::default() }).collect();
        s.guilds[0].channels[0].last_message_id = Some(Id(500));
        s.apply(Event::MessagesAt { channel: Id(11), around: Some(Id(120)), after: None, messages: page });
        assert!(s.messages[&Id(11)].detached);
        s.apply(Event::MessagesAt { channel: Id(11), around: None, after: Some(Id(149)), messages: vec![Message { id: Id(500), channel_id: Id(11), ..Default::default() }] });
        let c = &s.messages[&Id(11)];
        assert!(!c.detached && c.list.len() == 51 && c.list.last().unwrap().id == Id(500));
    }
}

#[cfg(test)]
mod tests_demandes {
    use super::*;
    fn dm(id: u64, req: bool) -> Channel { Channel { id: Id(id), kind: ChannelType::Dm, is_message_request: req, last_message_id: Some(Id(id)), ..Default::default() } }
    #[test]
    fn acceptation_d_une_demande() {
        let mut s = Store { dms: vec![dm(1, false), dm(2, true)], ..Default::default() };
        assert_eq!(s.dm_order().len(), 1);
        assert_eq!(s.message_requests().len(), 1);
        s.accept_request(Id(2));
        assert!(s.message_requests().is_empty());
        assert_eq!(s.dm_order().len(), 2);
        // CHANNEL_UPDATE sans is_message_request
        s.dms[0].is_message_request = true;
        s.apply(Event::Dispatch { t: "CHANNEL_UPDATE".into(), d: serde_json::json!({ "id": "1", "type": 1 }) });
        assert!(s.message_requests().is_empty());
        s.remove_dm(Id(1));
        assert_eq!(s.dms.len(), 1);
    }
    #[test]
    fn niveau_et_sourdine_expiree() {
        let mut s = Store::default();
        let ready = serde_json::json!({ "v": 10, "session_id": "x", "user": { "id": "1", "username": "moi" },
            "guilds": [{ "id": "10", "name": "S", "channels": [{ "id": "11", "type": 0 }, { "id": "12", "type": 0 }, { "id": "13", "type": 0 }] }, { "id": "20", "name": "T", "channels": [] }],
            "user_guild_settings": [
              { "guild_id": "10", "message_notifications": 1, "channel_overrides": [
                { "channel_id": "11", "message_notifications": 2, "muted": true, "mute_config": { "end_time": "2999-01-01T00:00:00.000000+00:00" } },
                { "channel_id": "12", "muted": true, "mute_config": { "end_time": "2001-01-01T00:00:00.000000+00:00" } },
                { "channel_id": "13", "message_notifications": 3 }] },
              { "guild_id": "20", "muted": true, "mute_config": { "end_time": "2001-01-01T00:00:00+00:00" } }] });
        s.apply(Event::Ready(Box::new(serde_json::from_value(ready).unwrap())));
        assert_eq!(s.channel_level(Id(11)), 2); assert_eq!(s.channel_level(Id(13)), 3); assert_eq!(s.guild_level.get(&Id(10)), Some(&1));
        assert!(s.chan_muted(Id(11)) && s.channel_mute_end(Id(11)).is_some());
        assert!(!s.chan_muted(Id(12)), "sourdine expirée ignorée");
        assert!(!s.guild_muted(Id(20)), "sourdine de serveur expirée ignorée");
        assert_eq!(iso_ms("1970-01-02T00:00:00+00:00"), Some(86_400_000));
        assert_eq!(iso_ms("1970-01-01T02:00:00+02:00"), Some(0));
        // la mise à jour remplace les réglages du serveur
        s.apply(Event::Dispatch { t: "USER_GUILD_SETTINGS_UPDATE".into(), d: serde_json::json!({ "guild_id": "10", "muted": false,
            "channel_overrides": [{ "channel_id": "12", "message_notifications": 0 }] }) });
        assert!(!s.chan_muted(Id(11)) && s.channel_level(Id(11)) == 3, "ancien salon remis à zéro");
        assert_eq!(s.channel_level(Id(12)), 0);
    }
    #[test]
    fn sourdine_de_salon() {
        let mut s = Store::default();
        s.set_channel_muted(Id(5), true, Some(1));
        assert!(!s.chan_muted(Id(5)));
        s.set_channel_muted(Id(5), true, None);
        assert!(s.chan_muted(Id(5)));
        s.apply(Event::Dispatch { t: "USER_GUILD_SETTINGS_UPDATE".into(), d: serde_json::json!({ "guild_id": "9", "channel_overrides": [{ "channel_id": "5", "muted": false }] }) });
        assert!(!s.chan_muted(Id(5)));
    }
}

fn now_ms() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0) }

/// Date ISO 8601 (`2026-12-04T10:00:00.000000+00:00`, UTC ou décalage) en ms epoch.
fn iso_ms(t: &str) -> Option<i64> {
    let b = t.as_bytes();
    if b.len() < 19 { return None; }
    let n = |a: usize, z: usize| t.get(a..z)?.parse::<i64>().ok();
    let (y, m, d, hh, mm, ss) = (n(0, 4)?, n(5, 7)?, n(8, 10)?, n(11, 13)?, n(14, 16)?, n(17, 19)?);
    let (y2, m2) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = y2.div_euclid(400); let yoe = y2 - era * 400;
    let doy = (153 * m2 + 2) / 5 + d - 1; let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    let mut ms = (days * 86400 + hh * 3600 + mm * 60 + ss) * 1000;
    // décalage éventuel (+HH:MM / -HH:MM) en fin de chaîne
    if t.len() >= 25 { let sign = if &t[t.len() - 6..t.len() - 5] == "-" { -1 } else { 1 }; if let (Some(oh), Some(om)) = (n(t.len() - 5, t.len() - 3), n(t.len() - 2, t.len())) { ms -= sign * (oh * 3600 + om * 60) * 1000; } }
    Some(ms)
}


/// Auteur, utilisateurs mentionnés et auteur du message cité : connus pour afficher les @mentions.
/// Fusionne une MESSAGE_UPDATE dans le message connu : l'instance envoie des mises à jour partielles
/// (aperçus de liens : seulement id, channel_id, embeds…), qui ne se désérialisent pas en `Message` complet.
pub(crate) fn merge_update(old: Option<&Message>, d: serde_json::Value) -> Option<Message> {
    if let (Some(old), serde_json::Value::Object(patch)) = (old, &d) {
        if let Ok(serde_json::Value::Object(mut base)) = serde_json::to_value(old) {
            for (k, v) in patch { base.insert(k.clone(), v.clone()); }
            return serde_json::from_value(serde_json::Value::Object(base)).ok();
        }
    }
    serde_json::from_value(d).ok()
}

fn note_users(users: &mut HashMap<Id, User>, m: &Message) {
    note_user(users, &m.author);
    for u in &m.mentions { note_user(users, u); }
    if let Some(r) = &m.referenced_message { note_user(users, &r.author); }
}

/// Identifiant JSON (chaîne ou nombre).
fn id_de(v: &serde_json::Value) -> Option<Id> { serde_json::from_value(v.clone()).ok() }

/// Ajoute un utilisateur s'il est encore inconnu.
pub fn note_user(users: &mut HashMap<Id, User>, u: &User) {
    users.entry(u.id).or_insert_with(|| u.clone());
}

/// Remplace l'utilisateur connu (données plus fraîches).
fn remplacer_user(users: &mut HashMap<Id, User>, u: &User) {
    users.insert(u.id, u.clone());
}

#[cfg(test)]
mod tests_maj_partielle {
    use super::*;
    #[test]
    fn mise_a_jour_partielle_fusionnee() {
        let mut s = Store::default();
        let d = |t: &str, d: serde_json::Value| Event::Dispatch { t: t.into(), d };
        s.apply(d("MESSAGE_CREATE", serde_json::json!({ "id": "800", "channel_id": "30", "author": { "id": "2", "username": "lune" }, "content": "voir https://exemple.fr", "timestamp": "t" })));
        s.apply(d("MESSAGE_UPDATE", serde_json::json!({ "id": "800", "channel_id": "30", "guild_id": "10",
            "embeds": [{ "type": "article", "title": "Exemple", "url": "https://exemple.fr", "thumbnail": { "url": "https://exemple.fr/a.png", "proxy_url": "https://exemple.fr/proxy/a.png", "width": 10, "height": 10 } }] })));
        let m = &s.messages[&Id(30)].list[0];
        assert_eq!(m.content, "voir https://exemple.fr");
        assert_eq!(m.author.username, "lune");
        assert_eq!(m.embeds.len(), 1);
        assert_eq!(m.embeds[0].title.as_deref(), Some("Exemple"));
        // mise à jour partielle d'un message inconnu : ignorée sans panique
        s.apply(d("MESSAGE_UPDATE", serde_json::json!({ "id": "801", "channel_id": "30", "embeds": [] })));
        assert_eq!(s.messages[&Id(30)].list.len(), 1);
    }
}

#[cfg(test)]
mod tests_lent {
    use super::*;
    fn salon(id: u64, kind: ChannelType, rl: u32) -> Channel { Channel { id: Id(id), kind, guild_id: Some(Id(1)), rate_limit_per_user: rl, ..Default::default() } }
    #[test]
    fn mode_lent_et_invitation() {
        let mut s = Store::default();
        let (a, b, mp) = (salon(10, ChannelType::GuildText, 10), salon(11, ChannelType::GuildText, 10), Channel { id: Id(12), kind: ChannelType::Dm, rate_limit_per_user: 5, ..Default::default() });
        assert_eq!(s.slowmode_secs(&a), 10);
        assert_eq!(s.slowmode_secs(&mp), 0, "pas de mode lent en MP");
        assert_eq!(s.slowmode_secs(&salon(13, ChannelType::GuildText, 0)), 0);
        s.slow_exempt.insert(Id(11));
        assert_eq!(s.slowmode_secs(&b), 0, "exempté (MANAGE_MESSAGES…)");
        // fil : exemption du salon parent
        let mut fil = salon(20, ChannelType::PublicThread, 5); fil.parent_id = Some(Id(11));
        assert_eq!(s.slowmode_secs(&fil), 0);
        fil.parent_id = Some(Id(10));
        assert_eq!(s.slowmode_secs(&fil), 5);
        // invitation
        assert!(s.can_invite(&a) && !s.can_invite(&mp) && !s.can_invite(&fil));
        s.no_invite.insert(Id(10));
        assert!(!s.can_invite(&a));
    }
    #[test]
    fn envoi_refuse_par_le_mode_lent() {
        let mut s = Store::default();
        s.push_local(Id(10), "bonjour".into(), "n1".into());
        s.apply(Event::SlowMode { nonce: "n1".into(), retry_after: 4.0 });
        assert!(s.pending.is_empty());
        assert_eq!(s.messages.get(&Id(10)).map(|c| c.list.len()).unwrap_or(0), 0);
        assert_eq!(s.slowed, vec![(Id(10), "bonjour".to_string(), 4.0)]);
    }
    #[test]
    fn evenements_gateway_et_interet() {
        let mut s = Store { me: Some(User { id: Id(5), ..Default::default() }), ..Default::default() };
        s.guilds.push(Guild { id: Id(10), ..Default::default() });
        let ev = |t: &str, d: serde_json::Value| Event::Dispatch { t: t.into(), d };
        s.apply(ev("GUILD_SCHEDULED_EVENT_CREATE", serde_json::json!({ "id": "50", "guild_id": "10", "name": "Soirée", "scheduled_start_time": "2026-12-12T20:00:00+00:00", "status": 1, "entity_type": 3, "entity_metadata": { "location": "Chez moi" } })));
        s.apply(ev("GUILD_SCHEDULED_EVENT_CREATE", serde_json::json!({ "id": "51", "guild_id": "10", "name": "Tôt", "scheduled_start_time": "2026-12-10T20:00:00+00:00", "status": 1, "entity_type": 2, "channel_id": "7" })));
        s.apply(ev("GUILD_SCHEDULED_EVENT_CREATE", serde_json::json!({ "id": "52", "guild_id": "10", "name": "Fini", "status": 3 })));
        let l = s.events_of(Id(10));
        assert_eq!(l.iter().map(|e| e.id.0).collect::<Vec<_>>(), vec![51, 50], "terminés exclus, triés par date");
        assert_eq!(l[1].lieu(), Some("Chez moi"));
        s.apply(ev("GUILD_SCHEDULED_EVENT_USER_ADD", serde_json::json!({ "guild_id": "10", "guild_scheduled_event_id": "50", "user_id": "5" })));
        s.apply(ev("GUILD_SCHEDULED_EVENT_USER_ADD", serde_json::json!({ "guild_id": "10", "guild_scheduled_event_id": "50", "user_id": "6" })));
        let e = s.guild(Id(10)).unwrap().events.iter().find(|e| e.id == Id(50)).unwrap().clone();
        assert!(e.interesse() && e.user_count == 2);
        // mise à jour sans user_rsvp : l'interet est conservé
        s.apply(ev("GUILD_SCHEDULED_EVENT_UPDATE", serde_json::json!({ "id": "50", "guild_id": "10", "name": "Soirée 2", "status": 2, "user_count": 2 })));
        assert!(s.guild(Id(10)).unwrap().events.iter().find(|e| e.id == Id(50)).unwrap().interesse());
        assert!(s.set_rsvp(Id(10), Id(50), false));
        assert!(!s.set_rsvp(Id(10), Id(50), false));
        s.apply(ev("GUILD_SCHEDULED_EVENT_DELETE", serde_json::json!({ "id": "50", "guild_id": "10" })));
        assert_eq!(s.events_of(Id(10)).len(), 1);
    }
}

#[cfg(test)]
mod tests_refus_ancien {
    use super::*;
    #[test]
    fn refus_du_ready_signale() {
        let mut s = Store::default();
        let j = JoinRequest { guild_id: Id(7), status: "REJECTED".into(), name: "Loge".into(), ..Default::default() };
        s.upsert_join_request(j);
        assert_eq!(s.join_rejected.len(), 1);
        assert!(s.join_requests.is_empty());
    }
}

#[cfg(test)]
mod tests_salons {
    use super::*;
    use serde_json::json;
    fn d(t: &str, d: serde_json::Value) -> Event { Event::Dispatch { t: t.into(), d } }
    fn magasin() -> Store {
        let mut s = Store::default();
        s.guilds.push(Guild { id: Id(1), channels: vec![
            Channel { id: Id(10), kind: ChannelType::GuildCategory, guild_id: Some(Id(1)), ..Default::default() },
            Channel { id: Id(11), parent_id: Some(Id(10)), guild_id: Some(Id(1)), name: Some("a".into()), ..Default::default() }], ..Default::default() });
        s
    }
    #[test]
    fn evenements_de_salon_de_serveur() {
        let mut s = magasin();
        s.apply(d("CHANNEL_CREATE", json!({ "id": "12", "type": 0, "guild_id": "1", "name": "b", "permission_overwrites": [{ "id": "1", "type": 0, "allow": "0", "deny": "1024" }] })));
        assert_eq!(s.guilds[0].channels.len(), 3);
        assert_eq!(s.channel(Id(12)).unwrap().permission_overwrites.len(), 1);
        s.apply(d("CHANNEL_UPDATE", json!({ "id": "12", "type": 0, "guild_id": "1", "name": "c" })));
        assert_eq!(s.guilds[0].channels.len(), 3);
        assert_eq!(s.channel(Id(12)).unwrap().name.as_deref(), Some("c"));
        // supprimer la catégorie détache ses salons
        s.apply(d("CHANNEL_DELETE", json!({ "id": "10", "type": 4, "guild_id": "1" })));
        assert_eq!(s.guilds[0].channels.len(), 2);
        assert_eq!(s.channel(Id(11)).unwrap().parent_id, None);
        assert!(s.dms.is_empty());
    }

    #[test]
    fn groupe_prive_depart_et_arrivee() {
        use serde_json::json;
        let mut s = Store::default();
        s.apply(d("CHANNEL_CREATE", json!({ "id": "7", "type": 3, "recipients": [{ "id": "2", "username": "alice" }, { "id": "3", "username": "bob" }] })));
        assert_eq!(s.dms.len(), 1);
        s.apply(d("CHANNEL_RECIPIENT_REMOVE", json!({ "channel_id": "7", "user": { "id": "2", "username": "alice" } })));
        assert_eq!(s.dms[0].recipients.iter().map(|u| u.id).collect::<Vec<_>>(), vec![Id(3)]);
        s.apply(d("CHANNEL_RECIPIENT_ADD", json!({ "channel_id": "7", "user": { "id": "4", "username": "zoe" } })));
        assert_eq!(s.dms[0].recipients.len(), 2);
    }
}

#[cfg(test)]
mod tests_serveur_en_direct {
    use super::*;
    use serde_json::json;
    fn d(t: &str, d: serde_json::Value) -> Event { Event::Dispatch { t: t.into(), d } }
    const SEND: u64 = 1 << 11;
    const VIEW: u64 = 1 << 10;
    /// Serveur 1 (propriétaire 9) : @everyone voit et écrit ; moi (2) et alice (3) membres ; salon 10.
    fn magasin() -> Store {
        let mut s = Store { me: Some(User { id: Id(2), username: "moi".into(), ..Default::default() }), ..Default::default() };
        let u = |id: u64, n: &str| Some(User { id: Id(id), username: n.into(), ..Default::default() });
        s.guilds.push(Guild { id: Id(1), name: "Club".into(), owner_id: Id(9), member_count: 2,
            roles: vec![Role { id: Id(1), name: "@everyone".into(), permissions: (VIEW | SEND).to_string(), ..Default::default() }],
            members: vec![Member { user: u(2, "moi"), joined_at: "2026-01-01".into(), ..Default::default() }, Member { user: u(3, "alice"), ..Default::default() }],
            channels: vec![Channel { id: Id(10), guild_id: Some(Id(1)), name: Some("général".into()), ..Default::default() }], ..Default::default() });
        s
    }

    #[test]
    fn guild_update_garde_salons_et_membres() {
        let mut s = magasin();
        s.apply(d("GUILD_UPDATE", json!({ "id": "1", "name": "Le Club", "icon": "abc", "owner_id": "9", "channels": [], "members": [], "member_count": 2 })));
        let g = s.guild(Id(1)).unwrap();
        assert_eq!((g.name.as_str(), g.icon.as_deref()), ("Le Club", Some("abc")));
        assert_eq!((g.channels.len(), g.members.len(), g.roles.len()), (1, 2, 1), "rien d'autre n'est vidé");
        // icône retirée explicitement ; serveur inconnu ignoré
        s.apply(d("GUILD_UPDATE", json!({ "id": "1", "icon": null })));
        assert_eq!(s.guild(Id(1)).unwrap().icon, None);
        s.apply(d("GUILD_UPDATE", json!({ "id": "77", "name": "X" })));
        assert_eq!(s.guilds.len(), 1);
    }

    #[test]
    fn guild_emojis_update_remplace_la_liste() {
        let mut s = magasin();
        s.apply(d("GUILD_EMOJIS_UPDATE", json!({ "guild_id": "1", "emojis": [
            { "id": "40", "name": "fete", "animated": false, "roles": [], "require_colons": true, "available": true },
            { "id": "41", "name": "danse", "animated": true },
        ] })));
        let e = &s.guild(Id(1)).unwrap().emojis;
        assert_eq!(e.len(), 2);
        assert_eq!((e[1].id, e[1].name.as_deref(), e[1].animated), (Some(Id(41)), Some("danse"), true));
        s.apply(d("GUILD_EMOJIS_UPDATE", json!({ "guild_id": "1", "emojis": [{ "id": "41", "name": "danse", "animated": true }] })));
        assert_eq!(s.guild(Id(1)).unwrap().emojis.len(), 1);
        s.apply(d("GUILD_EMOJIS_UPDATE", json!({ "guild_id": "77", "emojis": [] })));
        assert_eq!(s.guild(Id(1)).unwrap().emojis.len(), 1, "serveur inconnu ignoré");
    }

    #[test]
    fn reaction_perso_reconnue_par_son_id() {
        let mut s = magasin();
        let m: Message = serde_json::from_value(json!({ "id": "50", "channel_id": "10", "guild_id": "1", "content": "x", "timestamp": "2026-01-01T00:00:00Z", "author": { "id": "3", "username": "alice" } })).unwrap();
        s.messages.entry(Id(10)).or_default().list.push(m);
        let ev = |t: &str, nom: &str, u: &str| d(t, json!({ "user_id": u, "channel_id": "10", "message_id": "50", "emoji": { "id": "41", "name": nom } }));
        s.apply(ev("MESSAGE_REACTION_ADD", "danse", "3"));
        s.apply(ev("MESSAGE_REACTION_ADD", "dance", "2"));
        let r = &s.messages[&Id(10)].list[0].reactions;
        assert_eq!((r.len(), r[0].count, r[0].me), (1, 2, true), "renommé entre-temps : même réaction");
        s.apply(ev("MESSAGE_REACTION_REMOVE", "autre", "3"));
        assert_eq!(s.messages[&Id(10)].list[0].reactions[0].count, 1);
    }

    #[test]
    fn membres_ajoutes_modifies_retires() {
        let mut s = magasin();
        s.apply(d("GUILD_MEMBER_ADD", json!({ "guild_id": "1", "user": { "id": "4", "username": "bob" }, "roles": [], "joined_at": "2026-02-01" })));
        let g = s.guild(Id(1)).unwrap();
        assert_eq!((g.members.len(), g.member_count), (3, 3));
        assert_eq!(s.users[&Id(4)].username, "bob");
        // mise à jour : pseudo, rôles et nom global ; la date d'arrivée absente est conservée ; l'effectif ne bouge pas
        s.apply(d("GUILD_MEMBER_UPDATE", json!({ "guild_id": "1", "user": { "id": "4", "username": "bob", "global_name": "Bobby" }, "nick": "B", "roles": ["5"] })));
        let g = s.guild(Id(1)).unwrap();
        let m = g.members.iter().find(|m| m.user.as_ref().unwrap().id == Id(4)).unwrap();
        assert_eq!((m.nick.as_deref(), m.roles.clone(), m.joined_at.as_str()), (Some("B"), vec![Id(5)], "2026-02-01"));
        assert_eq!(g.member_count, 3);
        assert_eq!(s.users[&Id(4)].global_name.as_deref(), Some("Bobby"));
        s.apply(d("GUILD_MEMBER_REMOVE", json!({ "guild_id": "1", "user": { "id": "4", "username": "bob" } })));
        let g = s.guild(Id(1)).unwrap();
        assert_eq!((g.members.len(), g.member_count), (2, 2));
        // retrait d'un inconnu : l'effectif ne baisse pas
        s.apply(d("GUILD_MEMBER_REMOVE", json!({ "guild_id": "1", "user": { "id": "44" } })));
        assert_eq!(s.guild(Id(1)).unwrap().member_count, 2);
    }

    #[test]
    fn roles_et_permissions_en_direct() {
        let mut s = magasin();
        s.apply(d("GUILD_ROLE_CREATE", json!({ "guild_id": "1", "role": { "id": "5", "name": "Modo", "color": 255, "position": 1, "permissions": "0" } })));
        assert_eq!(s.guild(Id(1)).unwrap().roles.len(), 2);
        s.apply(d("GUILD_ROLE_UPDATE", json!({ "guild_id": "1", "role": { "id": "5", "name": "Modération", "color": 16711680, "position": 1, "permissions": "0" } })));
        let r = s.guild(Id(1)).unwrap().roles.iter().find(|r| r.id == Id(5)).unwrap().clone();
        assert_eq!((r.name.as_str(), r.color), ("Modération", 16711680));
        // @everyone perd l'écriture : le salon devient muet pour moi
        s.apply(d("GUILD_ROLE_UPDATE", json!({ "guild_id": "1", "role": { "id": "1", "name": "@everyone", "color": 0, "position": 0, "permissions": VIEW.to_string() } })));
        assert!(s.no_send.contains(&Id(10)));
        // mon nouveau rôle me la rend
        s.apply(d("GUILD_ROLE_UPDATE", json!({ "guild_id": "1", "role": { "id": "5", "name": "Modération", "color": 0, "position": 1, "permissions": SEND.to_string() } })));
        s.apply(d("GUILD_MEMBER_UPDATE", json!({ "guild_id": "1", "user": { "id": "2", "username": "moi" }, "roles": ["5"] })));
        assert!(!s.no_send.contains(&Id(10)));
        assert_eq!(s.guild_perms.get(&Id(1)), Some(&(VIEW | SEND)));
        // suppression du rôle : retiré des membres, la restriction revient
        s.apply(d("GUILD_ROLE_DELETE", json!({ "guild_id": "1", "role_id": "5" })));
        let g = s.guild(Id(1)).unwrap();
        assert_eq!(g.roles.len(), 1);
        assert!(g.members.iter().all(|m| m.roles.is_empty()));
        assert!(s.no_send.contains(&Id(10)));
    }

    #[test]
    fn presences_initiales() {
        let mut s = magasin();
        // présence périmée (instantané) : effacée par le READY
        s.presences.insert(Id(7), "online".into());
        let ready = json!({ "v": 9, "user": { "id": "2", "username": "moi" }, "session_id": "s", "guilds": [
            { "id": "1", "name": "Club", "presences": [{ "user": { "id": "3" }, "status": "idle", "activities": [] }] }],
            "presences": [{ "user": { "id": "8" }, "status": "dnd" }], "private_channels": [], "relationships": [], "read_state": [] });
        s.apply(Event::Ready(Box::new(serde_json::from_value(ready).unwrap())));
        assert_eq!((s.status(Id(3)), s.status(Id(8)), s.status(Id(7))), ("idle", "dnd", "offline"));
        assert!(s.guilds[0].presences.is_empty(), "les présences ne restent pas dans le serveur");
        // serveur rejoint : ses membres en ligne le sont tout de suite
        s.apply(d("GUILD_CREATE", json!({ "id": "30", "name": "N", "channels": [], "presences": [{ "user": { "id": "11" }, "status": "online" }] })));
        assert_eq!(s.status(Id(11)), "online");
        // une présence qui porte l'utilisateur complet le rafraîchit
        s.apply(d("PRESENCE_UPDATE", json!({ "user": { "id": "3", "username": "alice", "global_name": "Alice" }, "status": "online" })));
        assert_eq!((s.status(Id(3)), s.users[&Id(3)].global_name.as_deref()), ("online", Some("Alice")));
    }
}
