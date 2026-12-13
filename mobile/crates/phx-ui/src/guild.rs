//! Menu du serveur (toucher le nom du serveur) et liste des membres, comme l'appli mobile :
//! feuille avec icône, compteurs, boutons ronds (Inviter, Notifications, Membres), actions
//! (Marquer comme lu, Quitter) ; sous-feuille de notifications ; écran Membres construit localement depuis les
//! membres du serveur et les présences (`membres::liste_locale`), ou par GUILD_MEMBER_LIST_UPDATE (op 37 avec
//! plages de 100) si l'instance en envoie.
use super::*;
use skia_safe::Point;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum GA {
    Open(Id), Close, Invite,
    /// Bouton « inviter » de l'en-tête du serveur : feuille d'invitation directement.
    InviterServeur(Id),
    CopyInvite, ShareInvite, InviteSettings, SetAge(u32), SetUses(u32), BackInvite, Expand(u8), InviteTo(Id), Soon, Notifs, SetLevel(u8), ToggleMute, Mute(i64), Interrupteur(u8), MarkRead, CreerEvt, CreerSalon, CreerCategorie, AskLeave, Leave, Members, MembresSalon(Id, Id), CloseMembers, Neutral,
    /// Appui long sur une icône du rail : menu du serveur, menu du dossier ; actions propres à ces menus.
    OpenRail(Id), OpenRailNotifs(Id), OpenFolder(i64), BasculerDossier(i64), CopyId, MarkFolderRead,
    /// Paramètres du dossier : ouvrir, saisir le nom, choisir la couleur, enregistrer.
    DossierParams, DossierChamp, DossierCouleur(Option<u32>), DossierSauver,
    /// Tiroir du serveur (tiroirsrv.rs) : « Bientôt » sur l'entrée n, recherche de salons, profil par serveur, copie du lien de l'icône.
    Bientot(u8), Chercher, ProfilServeur, CopyIcone,
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Sheet { Main, Rail, Folder, FolderSettings, Sourdine, Notifs, ConfirmLeave, Invite, InviteSettings, EmojiAjout, EmojiSuppr }

#[derive(Clone)]
pub(crate) struct MemberRow { pub(crate) user: User, pub(crate) nick: Option<String>, pub(crate) roles: Vec<Id>, pub(crate) status: String, pub(crate) activity: Option<String> }
#[derive(Clone)]
pub(crate) enum MItem { Group { id: String, count: u32 }, Member(Box<MemberRow>) }

#[derive(Default)]
pub(crate) struct MemberList { pub(crate) guild: Id, pub(crate) channel: Id, pub(crate) items: Vec<Option<MItem>>, pub(crate) online: u32, pub(crate) total: u32,
    /// Effectifs des groupes (`groups` de GUILD_MEMBER_LIST_UPDATE) : les groupes des `items` n'ont pas toujours `count`.
    pub(crate) groupes: std::collections::HashMap<String, u32>,
    /// Détails d'un MP : liste locale, aucun abonnement.
    pub(crate) dm: bool,
    /// Liste reçue par GUILD_MEMBER_LIST_UPDATE ; sinon construite à chaque image depuis le store.
    pub(crate) op37: bool }

pub(crate) struct GuildUi {
    pub(crate) sheet: Option<(Id, Sheet)>,
    pub(crate) anim: Spring,
    invite: Option<Result<String, String>>,
    invite_copied: bool,
    /// Création de lien : salon visé, entrée utilisée (x-context-properties), réglages choisis et réglages du lien affiché.
    inv_ch: Option<Id>,
    inv_loc: &'static str,
    /// Événement partagé : le lien d'invitation porte `?event=<id>` (comme l'officiel).
    inv_event: Option<Id>,
    inv_age: u32,
    inv_uses: u32,
    inv_made: (u32, u32),
    /// Réglage déplié dans la page des paramètres (1 expiration, 2 utilisations).
    inv_open: u8,
    /// Amis déjà invités (lien envoyé) et amis dont le MP est en cours d'ouverture.
    inv_sent: HashSet<Id>,
    pub(crate) inv_wait: Vec<Id>,
    pub(crate) members: Option<MemberList>,
    pub(crate) members_anim: Spring,
    /// Écran Membres / recherche du salon (onglets, champ, feuille de filtres).
    pub(crate) mb: super::membres::Etat,
    pub members_scroll: Scroll,
    requested_chunk: usize,
    /// Feuille ouverte par appui long sur le rail : les sous-feuilles reviennent à elle.
    depuis_rail: bool,
    /// Zones des icônes du rail de la dernière image (appui long).
    pub rail_hits: super::zones::Zones<RailHit>,
    /// Glisser-déposer du rail : zones de la dernière image, glisser en cours, écriture temporisée.
    pub(crate) zones: super::zones::Zones<rail::Zone>,
    pub(crate) glisse: Option<rail::Glisse>,
    pub(crate) ecrire_a: Option<std::time::Instant>,
    /// Paramètres du dossier ouvert : nom et couleur en cours d'édition.
    pub(crate) dossier_nom: String,
    pub(crate) dossier_couleur: Option<u32>,
    /// Dossiers du rail ouverts (mémorisés dans les préférences du cache ; défaut : fermés) et leur animation de hauteur.
    pub(crate) dossiers_ouverts: Vec<i64>,
    pub(crate) dossier_anim: std::collections::HashMap<i64, Spring>,
    /// Entrée du tiroir du serveur qui affiche « Bientôt » (numéro, secondes restantes).
    pub(crate) bientot: Option<(u8, f32)>,
}
impl Default for GuildUi {
    fn default() -> Self {
        GuildUi { sheet: None, anim: Spring::new(0.0), invite: None, invite_copied: false, inv_ch: None, inv_loc: "Guild Header", inv_event: None, inv_age: 2592000, inv_uses: 0, inv_made: (2592000, 0), inv_open: 0, inv_sent: HashSet::new(), inv_wait: vec![],
            members: None, members_anim: Spring::new(0.0), mb: Default::default(), members_scroll: Scroll::default(), requested_chunk: 0, depuis_rail: false, rail_hits: Default::default(), zones: Default::default(), glisse: None, ecrire_a: None, dossier_nom: String::new(), dossier_couleur: None, dossiers_ouverts: vec![], dossier_anim: Default::default(), bientot: None }
    }
}

const ROW: f32 = 52.0;

/// Icône du rail touchable en appui long.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum RailHit { Guild(Id), Folder(i64) }

/// Salons non lus d'un serveur avec leur dernier message : de quoi construire l'ack groupé.
pub(crate) fn acks_non_lus(channels: &[Channel], last_read: &HashMap<Id, Id>) -> Vec<(Id, Id)> {
    channels.iter().filter_map(|c| {
        let lm = c.last_message_id?;
        if last_read.get(&c.id).map(|r| *r >= lm).unwrap_or(false) { return None; }
        Some((c.id, lm))
    }).collect()
}



fn status_of(v: &serde_json::Value) -> String { v["presence"]["status"].as_str().unwrap_or("offline").to_string() }
fn activity_of(v: &serde_json::Value) -> Option<String> {
    let acts = v["presence"]["activities"].as_array()?;
    for a in acts {
        match a["type"].as_u64() {
            Some(4) => { if let Some(s) = a["state"].as_str().filter(|s| !s.is_empty()) { return Some(s.to_string()); } }
            Some(0) => return a["name"].as_str().map(|n| format!("Joue à {n}")),
            Some(1) => return a["name"].as_str().map(|n| format!("Stream {n}")),
            Some(2) => return a["name"].as_str().map(|n| format!("Écoute {n}")),
            Some(3) => return a["name"].as_str().map(|n| format!("Regarde {n}")),
            _ => {}
        }
    }
    None
}

impl App {
    pub(crate) fn guild_ui_open(&self) -> bool { self.gui.sheet.is_some() }
    /// Feuille « Inviter un ami » ouverte : la liste d'amis défile (même défilement que les membres).
    pub(crate) fn guild_invite_liste(&self, _x: f32, y: f32) -> bool { matches!(self.gui.sheet, Some((_, Sheet::Invite))) && y > self.h * 0.12 + 240.0 }
    /// Captures : ouvre la feuille d'invitation du serveur sélectionné (premier serveur sinon).
    pub fn ouvrir_invitation_test(&mut self) {
        let g = self.sel_guild.or(self.store.guilds.first().map(|g| g.id));
        if let Some(ch) = g.and_then(|g| self.invite_channel(g)) { self.ouvrir_invitation(ch, "Guild Header"); self.gui.anim.value = 1.0; }
    }
    /// Captures : ouvre le tiroir du serveur sélectionné (premier serveur sinon).
    pub fn ouvrir_tiroir_srv_test(&mut self) {
        if let Some(g) = self.sel_guild.or(self.store.guilds.first().map(|g| g.id)) { self.act(Action::Guild(GA::Open(g))); self.gui.anim.value = 1.0; }
    }
    /// Capture : tiroir du serveur déplié, défilé de `dy` px vers le bas du contenu.
    pub fn ouvrir_tiroir_srv_plein_test(&mut self) {
        self.ouvrir_tiroir_srv_test();
        self.tir.ext = Spring::new(1.0); self.tir.decal = Spring::new(0.0);
    }
    /// Capture : défilement du tiroir du serveur (après un premier rendu, qui fixe le maximum).
    pub fn defil_tiroir_test(&mut self, dy: f32) { self.gui.members_scroll.offset = dy; }
    /// Capture : défilement de la page de Paramètres ouverte.
    pub fn defil_reglages_test(&mut self, dy: f32) { self.set.scroll.offset = dy; }
    pub fn ouvrir_reglages_invitation_test(&mut self) { self.act(Action::Guild(GA::InviteSettings)); self.gui.anim.value = 1.0; }
    pub(crate) fn members_open(&self) -> bool { self.gui.members.is_some() && self.gui.members_anim.target > 0.5 }
    pub(crate) fn members_visible(&self) -> bool { self.gui.members.is_some() }

    pub(crate) fn guild_step(&mut self, dt: f32) -> bool {
        let mut a = self.gui.anim.step(dt);
        a |= self.gui.members_anim.step(dt);
        a |= self.gui.members_scroll.step(dt);
        a |= self.mb_step(dt);
        a |= self.srv_step(dt);
        for sp in self.gui.dossier_anim.values_mut() { a |= sp.step(dt); }
        if self.gui.anim.value == 0.0 && self.gui.anim.target == 0.0 { self.gui.sheet = None; }
        if self.gui.members_anim.value == 0.0 && self.gui.members_anim.target == 0.0 { self.gui.members = None; }
        // appui long sur une icône du rail (serveur ou dossier)
        let held = self.ptr.as_ref().filter(|p| !p.moved && !self.ux.long_fired && p.target == ScrollTarget::Guilds).map(|p| (p.sx, p.sy, p.t.elapsed().as_millis()));
        if let Some((x, y, ms)) = held {
            if self.gui.sheet.is_none() && !self.ux_open() {
                if ms >= 420 {
                    if let Some(&(_, h)) = self.gui.rail_hits.trouver(x, y) {
                        self.ux.long_fired = true;
                        self.sc_guilds.dragging = false;
                        // appui long : on saisit l'icône ; sans mouvement, le relâchement ouvre le menu (voir rail_input)
                        let elem = match h { RailHit::Guild(g) => rail::Elem::Serveur(g), RailHit::Folder(f) => rail::Elem::Dossier(f) };
                        self.gui.glisse = Some(rail::Glisse { elem, sx: x, sy: y, x, y, bouge: false, cible: None });
                        a = true;
                    }
                } else { a = true; }
            }
        }
        self.gui.rail_hits.clear();
        self.gui.zones.clear();
        if self.gui.glisse.is_some() { a = true; }
        a |= self.rail_ecriture_step();
        a
    }
    pub(crate) fn guild_settle(&mut self) {
        for s in [&mut self.gui.anim, &mut self.gui.members_anim, &mut self.gui.mb.filtres] { s.value = s.target; s.vel = 0.0; }
        if self.gui.anim.target == 0.0 { self.gui.sheet = None; }
        if self.gui.members_anim.target == 0.0 { self.gui.members = None; }
    }
    /// Retour Android : ferme la feuille ou l'écran Membres. Vrai si traité.
    pub(crate) fn guild_back(&mut self) -> bool {
        if let Some((g, s)) = self.gui.sheet {
            match s {
                Sheet::Sourdine => self.gui.sheet = Some((g, Sheet::Notifs)),
                Sheet::FolderSettings => { self.gui.sheet = Some((g, Sheet::Folder)); if self.focus == Focus::DossierNom { self.focus = Focus::None; } }
                Sheet::Notifs | Sheet::ConfirmLeave => self.gui.sheet = Some((g, if self.gui.depuis_rail { Sheet::Rail } else { Sheet::Main })),
                Sheet::InviteSettings => self.guild_act(GA::BackInvite),
                Sheet::EmojiAjout | Sheet::EmojiSuppr => self.emo_fermer(g),
                Sheet::Main | Sheet::Rail | Sheet::Folder | Sheet::Invite => self.gui.anim.target = 0.0,
            }
            return true;
        }
        if self.mb_back() { return true; }
        if self.members_open() { self.gui.members_anim.target = 0.0; return true; }
        false
    }

    /// Événement de la liste des membres (appelé pour chaque dispatch).
    pub(crate) fn guild_event(&mut self, t: &str, d: &serde_json::Value) {
        if t == "GUILD_DELETE" {
            if let Some(g) = d["id"].as_str().and_then(|s| s.parse().ok()).map(Id) {
                self.store.guilds.retain(|x| x.id != g);
                if self.sel_guild == Some(g) { self.sel_guild = None; }
            }
            return;
        }
        if t != "GUILD_MEMBER_LIST_UPDATE" { return; }
        let Some(ml) = self.gui.members.as_mut() else { return };
        if d["guild_id"].as_str() != Some(ml.guild.0.to_string().as_str()) { return; }
        // première liste de l'instance : elle remplace la liste locale
        if !ml.op37 { ml.op37 = true; ml.items.clear(); }
        ml.online = d["online_count"].as_u64().unwrap_or(ml.online as u64) as u32;
        ml.total = d["member_count"].as_u64().unwrap_or(ml.total as u64) as u32;
        if let Some(gs) = d["groups"].as_array() {
            ml.groupes = gs.iter().filter_map(|g| Some((g["id"].as_str()?.to_string(), g["count"].as_u64().unwrap_or(0) as u32))).collect();
        }
        let parse = |v: &serde_json::Value| -> Option<MItem> {
            if let Some(g) = v.get("group") {
                return Some(MItem::Group { id: g["id"].as_str().unwrap_or("").to_string(), count: g["count"].as_u64().unwrap_or(0) as u32 });
            }
            let m = v.get("member")?;
            let user: User = serde_json::from_value(m["user"].clone()).ok()?;
            let roles = m["roles"].as_array().map(|a| a.iter().filter_map(|r| r.as_str().and_then(|s| s.parse().ok()).map(Id)).collect()).unwrap_or_default();
            Some(MItem::Member(Box::new(MemberRow { user, nick: m["nick"].as_str().map(String::from), roles, status: status_of(m), activity: activity_of(m) })))
        };
        let ensure = |items: &mut Vec<Option<MItem>>, n: usize| { if items.len() < n { items.resize(n, None); } };
        for op in d["ops"].as_array().cloned().unwrap_or_default() {
            match op["op"].as_str().unwrap_or("") {
                "SYNC" => {
                    let start = op["range"][0].as_u64().unwrap_or(0) as usize;
                    let list = op["items"].as_array().cloned().unwrap_or_default();
                    ensure(&mut ml.items, start + list.len());
                    for (i, it) in list.iter().enumerate() { ml.items[start + i] = parse(it); }
                }
                "INSERT" => {
                    let i = op["index"].as_u64().unwrap_or(0) as usize;
                    ensure(&mut ml.items, i);
                    ml.items.insert(i, parse(&op["item"]));
                }
                "UPDATE" => {
                    let i = op["index"].as_u64().unwrap_or(0) as usize;
                    ensure(&mut ml.items, i + 1);
                    ml.items[i] = parse(&op["item"]);
                }
                "DELETE" => {
                    let i = op["index"].as_u64().unwrap_or(0) as usize;
                    if i < ml.items.len() { ml.items.remove(i); }
                }
                "INVALIDATE" => {
                    let (a, b) = (op["range"][0].as_u64().unwrap_or(0) as usize, op["range"][1].as_u64().unwrap_or(0) as usize);
                    for i in a..=b.min(ml.items.len().saturating_sub(1)) { if i < ml.items.len() { ml.items[i] = None; } }
                }
                _ => {}
            }
        }
        // les présences de la liste alimentent aussi les pastilles ailleurs
        let pres: Vec<(Id, String)> = ml.items.iter().flatten().filter_map(|i| if let MItem::Member(m) = i { Some((m.user.id, m.status.clone())) } else { None }).collect();
        for (u, s) in pres { self.store.presences.insert(u, s); }
        // membres : gardés dans l'annuaire, comme pour les messages
        let vus: Vec<User> = ml.items.iter().flatten().filter_map(|i| if let MItem::Member(m) = i { Some(m.user.clone()) } else { None }).collect();
        for u in &vus { phx_core::store::note_user(&mut self.store.users, u); }
    }

    /// Salon où créer une invitation pour ce serveur : le salon ouvert s'il l'autorise, sinon le premier salon texte
    /// où j'ai CREATE_INSTANT_INVITE. None : l'entrée « Inviter » est masquée.
    pub(crate) fn invite_channel(&self, g: Id) -> Option<Id> {
        let gu = self.store.guild(g)?;
        if let Some(c) = self.chat.and_then(|c| self.store.channel(c)).filter(|c| c.guild_id == Some(g) && self.store.can_invite(c)) { return Some(c.id); }
        let mut v: Vec<&Channel> = gu.channels.iter().filter(|c| self.store.can_invite(c)).collect();
        v.sort_by_key(|c| (c.kind != ChannelType::GuildText, c.position));
        v.first().map(|c| c.id)
    }

    /// Ouvre la feuille « Inviter des amis » pour ce salon (`location` : « Guild Header » ou « Context Menu ») et crée le lien.
    pub(crate) fn ouvrir_invitation(&mut self, ch: Id, location: &'static str) {
        let Some(c) = self.store.channel(ch).filter(|c| self.store.can_invite(c)) else { return };
        let Some(g) = c.guild_id else { return };
        self.focus = Focus::None;
        self.fermer_feuille_salon_req();
        if self.gui.sheet.is_none() { self.gui.anim.value = 0.0; }
        self.gui.anim.target = 1.0;
        self.gui.sheet = Some((g, Sheet::Invite));
        self.gui.inv_ch = Some(ch); self.gui.inv_loc = location; self.gui.inv_event = None;
        self.gui.inv_age = 2592000; self.gui.inv_uses = 0; self.gui.inv_open = 0;
        self.gui.inv_sent.clear(); self.gui.members_scroll = Scroll::default();
        self.creer_invitation();
    }

    /// Lien d'invitation affiché, copié, partagé ou envoyé (avec l'événement partagé s'il y en a un).
    pub(crate) fn lien_invitation(&self, code: &str) -> String {
        let lien = self.invite_url(code);
        match self.gui.inv_event { Some(e) => format!("{lien}?event={}", e.0), None => lien }
    }

    /// Partager un événement : feuille « Inviter un ami » sur le salon de l'événement (sinon le salon d'invitation par défaut).
    pub(crate) fn partager_evenement(&mut self, g: Id, e: Id) {
        let salon = self.store.guild(g).and_then(|gu| gu.events.iter().find(|x| x.id == e)).and_then(|x| x.channel_id)
            .filter(|c| self.store.channel(*c).map(|c| self.store.can_invite(c)).unwrap_or(false))
            .or_else(|| self.invite_channel(g));
        let Some(ch) = salon else { return };
        self.ouvrir_invitation(ch, "Guild Events");
        self.gui.inv_event = Some(e);
    }

    /// Envoie un texte dans un MP (comme un envoi normal : message local puis commande).
    pub(crate) fn envoyer_lien_mp(&mut self, ch: Id, content: String) {
        self.nonce += 1;
        let nonce = (((time::now_ms() - 1_420_070_400_000) << 22) + (self.nonce as i64 & 0x3f_ffff)).to_string();
        self.store.push_local(ch, content.clone(), nonce.clone());
        self.cmd(Command::SendMessage { channel: ch, content, nonce, reply_to: None, sticker: None, no_ping: false });
    }

    /// MP créé pour une invitation : le lien part sans ouvrir la conversation. Vrai si traité.
    pub(crate) fn invitation_mp_ouvert(&mut self, ch: &Channel) -> bool {
        let Some(u) = ch.recipients.first().map(|r| r.id) else { return false };
        let Some(i) = self.gui.inv_wait.iter().position(|x| *x == u) else { return false };
        self.gui.inv_wait.remove(i);
        self.store.apply(Event::DmOpened(Box::new(ch.clone())));
        if let Some(Ok(code)) = self.gui.invite.clone() { self.envoyer_lien_mp(ch.id, self.lien_invitation(&code)); self.gui.inv_sent.insert(u); }
        true
    }

    fn creer_invitation(&mut self) {
        let Some(ch) = self.gui.inv_ch else { return };
        self.gui.invite = Some(Err("Création du lien…".into())); self.gui.invite_copied = false;
        self.gui.inv_made = (self.gui.inv_age, self.gui.inv_uses);
        self.cmd(Command::CreateInvite { channel: ch, max_age: self.gui.inv_age, max_uses: self.gui.inv_uses });
    }

    pub(crate) fn guild_event_invite(&mut self, r: Result<String, String>) { self.gui.invite = Some(r); self.gui.invite_copied = false; }

    /// Premier salon texte lisible du serveur (abonnement à la liste des membres).
    fn member_channel(&self, g: Id) -> Option<Id> {
        let gu = self.store.guild(g)?;
        if let Some(c) = self.chat.and_then(|c| self.store.channel(c)).filter(|c| c.guild_id == Some(g)) { return Some(c.id); }
        let mut v: Vec<&Channel> = gu.channels.iter().filter(|c| c.kind == ChannelType::GuildText).collect();
        v.sort_by_key(|c| c.position);
        v.first().map(|c| c.id)
    }

    pub(crate) fn guild_act(&mut self, a: GA) {
        let g = self.gui.sheet.map(|s| s.0).or(self.sel_guild);
        match a {
            GA::Neutral => {}
            GA::Open(g) => {
                self.focus = Focus::None;
                self.gui.sheet = Some((g, Sheet::Main)); self.gui.depuis_rail = false;
                self.gui.anim.value = 0.0; self.gui.anim.target = 1.0;
                self.gui.members_scroll = Scroll::default(); self.gui.bientot = None;
                self.gui.invite = None;
            }
            GA::OpenRail(g) => {
                self.focus = Focus::None;
                self.gui.sheet = Some((g, Sheet::Rail)); self.gui.depuis_rail = true;
                self.gui.anim.value = 0.0; self.gui.anim.target = 1.0;
                self.gui.invite = None;
            }
            // « Notifications » du menu flottant d'un serveur : feuille de notifications, retour à la feuille du rail
            GA::OpenRailNotifs(g) => {
                self.focus = Focus::None;
                self.gui.sheet = Some((g, Sheet::Notifs)); self.gui.depuis_rail = true;
                self.gui.anim.value = 0.0; self.gui.anim.target = 1.0;
                self.gui.invite = None;
            }
            GA::BasculerDossier(f) => { rail::basculer(&mut self.gui.dossiers_ouverts, f); }
            GA::OpenFolder(f) => {
                self.focus = Focus::None;
                self.gui.sheet = Some((Id(f as u64), Sheet::Folder));
                self.gui.anim.value = 0.0; self.gui.anim.target = 1.0;
            }
            GA::CopyId => { if let Some(g) = g { self.copy_request = Some(g.0.to_string()); } self.gui.anim.target = 0.0; }
            GA::MarkFolderRead => {
                let ids: Vec<Id> = g.and_then(|f| self.store.folders.iter().find(|d| d.id == Some(f.0 as i64))).map(|d| d.guild_ids.clone()).unwrap_or_default();
                let mut acks = vec![];
                for gid in ids { if let Some(gu) = self.store.guild(gid) { acks.extend(acks_non_lus(&gu.channels, &self.store.last_read)); } }
                self.marquer_acks(acks);
                self.gui.anim.target = 0.0;
            }
            GA::Close => self.gui.anim.target = 0.0,
            GA::Invite => {
                if let Some(g) = g { if let Some(ch) = self.invite_channel(g) { self.ouvrir_invitation(ch, "Guild Header"); } }
            }
            GA::InviterServeur(gid) => {
                match self.invite_channel(gid) { Some(ch) => self.ouvrir_invitation(ch, "Guild Header"), None => self.guild_act(GA::Open(gid)) }
            }
            GA::CopyInvite => {
                if let Some(Ok(code)) = &self.gui.invite { self.copy_request = Some(self.lien_invitation(code)); self.gui.invite_copied = true; }
            }
            GA::ShareInvite => {
                if let Some(Ok(code)) = &self.gui.invite { self.share_request = Some(self.lien_invitation(code)); }
            }
            GA::InviteSettings => { if let Some(g) = g { self.gui.sheet = Some((g, Sheet::InviteSettings)); self.gui.inv_open = 0; } }
            GA::SetAge(n) => self.gui.inv_age = n,
            GA::SetUses(n) => self.gui.inv_uses = n,
            GA::Expand(k) => self.gui.inv_open = if self.gui.inv_open == k { 0 } else { k },
            GA::Soon => {}
            GA::Bientot(k) => self.gui.bientot = Some((k, 1.6)),
            GA::Chercher => { self.gui.anim.target = 0.0; self.act(Action::Rech(recherche::RA::Open)); }
            GA::ProfilServeur => { if let Some(g) = g { self.gui.anim.target = 0.0; self.ps_ouvrir(Some(g)); } }
            GA::CopyIcone => {
                if let Some((g, h)) = g.and_then(|g| self.store.guild(g)).and_then(|gu| gu.icon.clone().map(|h| (gu.id, h))) {
                    self.copy_request = Some(format!("{}/icons/{}/{}.png?size=1024", self.cfg.cdn, g.0, h));
                }
                self.gui.anim.target = 0.0;
            }
            GA::CreerSalon => { if let Some(g) = g { self.gui.anim.target = 0.0; self.salons_creer(g, false); } }
            GA::CreerCategorie => { if let Some(g) = g { self.gui.anim.target = 0.0; self.salons_creer(g, true); } }
            GA::CreerEvt => { if let Some(g) = g { self.gui.anim.target = 0.0; self.evts_act(evenements::EA::Creer(g)); } }
            // retour de la page des paramètres : nouveau lien si les réglages ont changé
            GA::BackInvite => {
                if let Some(g) = g { self.gui.sheet = Some((g, Sheet::Invite)); }
                if (self.gui.inv_age, self.gui.inv_uses) != self.gui.inv_made { self.creer_invitation(); }
            }
            // envoie le lien en MP à cet ami (MP existant, sinon créé sans quitter la feuille)
            GA::InviteTo(u) => {
                let Some(Ok(code)) = self.gui.invite.clone() else { return };
                if self.gui.inv_sent.contains(&u) { return; }
                let texte = self.lien_invitation(&code);
                match self.store.dm_with(u) {
                    Some(ch) => { self.envoyer_lien_mp(ch, texte); self.gui.inv_sent.insert(u); }
                    None => { if !self.gui.inv_wait.contains(&u) { self.gui.inv_wait.push(u); self.cmd(Command::OpenDm { user: u }); } }
                }
            }
            GA::Notifs => { if let Some(g) = g { self.gui.sheet = Some((g, Sheet::Notifs)); } }
            GA::SetLevel(l) => {
                if let Some(g) = g {
                    self.store.guild_level.insert(g, l); self.store.version += 1;
                    self.cmd(Command::GuildSettingsBody { guild: g, body: serde_json::json!({ "message_notifications": l }) });
                }
            }
            // sourdine : active -> on la lève ; sinon choix de la durée
            GA::ToggleMute => {
                if let Some(g) = g {
                    if self.store.guild_muted(g) { self.sourdine_serveur(g, 0); } else { self.gui.sheet = Some((g, Sheet::Sourdine)); }
                }
            }
            GA::Mute(secs) => { if let Some(g) = g { self.sourdine_serveur(g, secs); self.gui.sheet = Some((g, Sheet::Notifs)); } }
            // tiroir du serveur : « Montrer tous les salons » (flags), MP et demandes de message (réglages protobuf)
            GA::Interrupteur(k @ 4..=6) => {
                let Some(g) = g else { return };
                match k {
                    4 => {
                        let ancien = self.store.guild_flags.get(&g).copied().unwrap_or(0);
                        let flags = ancien ^ super::tiroirsrv::FLAG_MONTRER_TOUS;
                        if flags == 0 { self.store.guild_flags.remove(&g); } else { self.store.guild_flags.insert(g, flags); }
                        self.store.version += 1;
                        self.cmd(Command::GuildFlags { guild: g, flags, ancien });
                    }
                    _ => {
                        if !self.conf_proto_charge() { return; }
                        let chemin = if k == 5 { vec![8u32, 3] } else { vec![8u32, 16] };
                        let present = self.conf_ids(&chemin).contains(&g.0);
                        let (ajouter, retirer) = if present { (vec![], vec![g.0]) } else { (vec![g.0], vec![]) };
                        self.cmd(Command::ProtoIds { path: chemin, ajouter, retirer });
                    }
                }
            }
            GA::Interrupteur(k) => {
                if let Some(g) = g {
                    let (champ, ens): (&str, &mut HashSet<Id>) = match k {
                        0 => ("suppress_everyone", &mut self.store.suppress_everyone),
                        1 => ("suppress_roles", &mut self.store.suppress_roles),
                        2 => ("mobile_push", &mut self.store.no_push),
                        _ => ("hide_muted_channels", &mut self.store.hide_muted),
                    };
                    let present = ens.contains(&g);
                    if present { ens.remove(&g); } else { ens.insert(g); }
                    // mobile_push : l'ensemble contient les serveurs où le push est COUPÉ
                    let valeur = if k == 2 { present } else { !present };
                    self.store.version += 1;
                    self.cmd(Command::GuildSettingsBody { guild: g, body: serde_json::json!({ champ: valeur }) });
                }
            }
            GA::DossierParams => {
                if let Some(f) = g.and_then(|f| self.store.folders.iter().find(|d| d.id == Some(f.0 as i64))) {
                    self.gui.dossier_nom = f.name.clone().unwrap_or_default();
                    self.gui.dossier_couleur = f.color;
                    self.gui.sheet = g.map(|g| (g, Sheet::FolderSettings));
                }
            }
            GA::DossierChamp => self.focus = Focus::DossierNom,
            GA::DossierCouleur(c) => { self.gui.dossier_couleur = c; self.focus = Focus::None; }
            GA::DossierSauver => {
                if let Some(id) = g.map(|f| f.0 as i64) {
                    let nom = self.gui.dossier_nom.trim().to_string();
                    if let Some(f) = self.store.folders.iter_mut().find(|d| d.id == Some(id)) {
                        f.name = if nom.is_empty() { None } else { Some(nom) };
                        f.color = self.gui.dossier_couleur;
                    }
                    self.store.version += 1;
                    self.rail_programmer_ecriture();
                }
                if self.focus == Focus::DossierNom { self.focus = Focus::None; }
                self.gui.anim.target = 0.0;
            }
            GA::MarkRead => {
                if let Some(gu) = g.and_then(|g| self.store.guild(g)).cloned() {
                    let acks = acks_non_lus(&gu.channels, &self.store.last_read);
                    self.marquer_acks(acks);
                }
                self.gui.anim.target = 0.0;
            }
            GA::AskLeave => { if let Some(g) = g { self.gui.sheet = Some((g, Sheet::ConfirmLeave)); } }
            GA::Leave => {
                if let Some(g) = g {
                    self.cmd(Command::LeaveGuild { guild: g });
                    self.store.guilds.retain(|x| x.id != g);
                    if self.sel_guild == Some(g) { self.sel_guild = None; self.tab = Tab::Messages; }
                    self.store.version += 1;
                }
                self.gui.anim.target = 0.0;
            }
            GA::Members => {
                if let Some(g) = g { self.open_members(g); }
                self.gui.anim.target = 0.0;
            }
            GA::MembresSalon(g, ch) => { self.ct.stack.clear(); self.open_members_salon(g, ch); }
            GA::CloseMembers => self.gui.members_anim.target = 0.0,
        }
    }

    /// Met un serveur en sourdine pour `secs` secondes (0 : lève la sourdine, -1 : jusqu'à réactivation).
    /// Corps : `{muted, mute_config:{end_time, selected_time_window}}` (certain).
    fn sourdine_serveur(&mut self, g: Id, secs: i64) {
        let body = if secs == 0 { serde_json::json!({ "muted": false, "mute_config": null }) } else {
            let fin = if secs < 0 { serde_json::Value::Null } else { serde_json::json!(phx_core::iso_in(secs)) };
            serde_json::json!({ "muted": true, "mute_config": { "end_time": fin, "selected_time_window": secs } })
        };
        if secs == 0 { self.store.muted_guilds.remove(&g); self.store.guild_mute_until.remove(&g); }
        else {
            self.store.muted_guilds.insert(g);
            if secs > 0 { self.store.guild_mute_until.insert(g, time::now_ms() + secs * 1000); } else { self.store.guild_mute_until.remove(&g); }
        }
        self.store.version += 1;
        self.cmd(Command::GuildSettingsBody { guild: g, body });
    }

    /// Marque lu localement puis envoie l'ack groupé (POST /read-states/ack-bulk, déjà utilisé par « Marquer comme lu »).
    pub(crate) fn marquer_acks(&mut self, acks: Vec<(Id, Id)>) {
        for (c, m) in &acks { self.store.last_read.insert(*c, *m); self.store.mentions.insert(*c, 0); }
        self.store.version += 1;
        if !acks.is_empty() { self.cmd(Command::AckBulk { acks }); }
    }

    /// Captures : ouvre la liste des membres du premier serveur (ou du serveur sélectionné).
    /// Capture : sélectionne le n-ième serveur (ordre du store), comme un toucher dans le dock.
    pub fn choisir_serveur_test(&mut self, n: usize) {
        if let Some(g) = self.store.guilds.get(n).map(|g| g.id) { self.act(Action::SelectGuild(g)); }
    }
    pub fn ouvrir_membres_test(&mut self) {
        if let Some(g) = self.sel_guild.or(self.store.guilds.first().map(|g| g.id)) { self.open_members(g); }
    }

    pub fn membres_chargees(&self) -> bool {
        self.gui.members.as_ref().map(|m| if m.op37 { m.items.iter().any(|i| i.is_some()) } else { self.store.guild(m.guild).map(|g| !g.members.is_empty()).unwrap_or(false) }).unwrap_or(false)
    }

    /// Membres en ligne d'un serveur : effectif de l'op 37 si l'instance en envoie, sinon compté depuis les présences.
    pub(crate) fn en_ligne(&self, g: Id) -> u32 {
        if let Some(ml) = self.gui.members.as_ref().filter(|m| m.guild == g && m.op37) { return ml.online; }
        self.store.guild(g).map(|gu| super::membres::en_ligne(gu, &self.store)).unwrap_or(0)
    }

    pub(crate) fn open_members(&mut self, g: Id) {
        let Some(ch) = self.member_channel(g) else { return };
        self.open_members_salon(g, ch);
    }

    /// Ouvre l'écran Membres du salon `ch` (abonnement OP 14 aux premières plages).
    pub(crate) fn open_members_salon(&mut self, g: Id, ch: Id) {
        self.gui.mb = Default::default();
        if self.focus == Focus::MembresRecherche { self.focus = Focus::None; }
        let total = self.store.guild(g).map(|x| x.member_count).unwrap_or(0);
        self.gui.members = Some(MemberList { guild: g, channel: ch, items: vec![], online: 0, total, groupes: Default::default(), dm: false, op37: false });
        self.gui.members_anim.value = 0.0; self.gui.members_anim.target = 1.0;
        self.gui.members_scroll = Scroll::default();
        self.gui.requested_chunk = 0;
        self.cmd(Command::SubscribeMembers { guild: g, channel: ch, ranges: vec![(0, 99)] });
    }

    /// Demande la plage suivante quand on approche de la fin de ce qui est chargé (3 plages max, comme le client).
    pub(crate) fn members_more(&mut self, visible_last: usize) {
        let Some(ml) = self.gui.members.as_ref().filter(|m| m.op37) else { return };
        let chunk = visible_last / 100;
        if chunk == self.gui.requested_chunk || chunk * 100 >= ml.total as usize + 200 { return; }
        self.gui.requested_chunk = chunk;
        let mut ranges = vec![(0, 99)];
        for k in [chunk, chunk + 1] { if k > 0 { ranges.push(((k * 100) as u32, (k * 100 + 99) as u32)); } }
        let (g, ch) = (ml.guild, ml.channel);
        self.cmd(Command::SubscribeMembers { guild: g, channel: ch, ranges });
    }

    // ------------------------------------------------------------------ dessin

    pub(crate) fn draw_guild_ui(&mut self, c: &Canvas) {
        if self.gui.members.is_some() { self.draw_members(c); }
        if self.gui.sheet.is_some() { self.draw_guild_sheet(c); }
    }

    pub(crate) fn sheet_frame(&mut self, c: &Canvas, content_h: f32) -> f32 {
        let p = self.gui.anim.value;
        let (var, max) = match self.gui.sheet.map(|s| s.1) {
            Some(Sheet::Invite) => (1u8, self.gui.members_scroll.max),
            Some(Sheet::Main) => (2, 0.0), Some(Sheet::Rail) => (3, 0.0), Some(Sheet::Notifs) => (4, 0.0), Some(Sheet::Sourdine) => (5, 0.0),
            Some(Sheet::ConfirmLeave) => (6, 0.0), Some(Sheet::Folder) => (7, 0.0), Some(Sheet::EmojiAjout | Sheet::EmojiSuppr) => (8, 0.0), _ => (0, 0.0),
        };
        self.tiroir_cadre(c, super::tiroir::Cle::Guilde(var), p, super::tiroir::Dim::fixe(content_h + self.inset_bottom), max, Action::Guild(GA::Close), Action::Guild(GA::Neutral), self.theme.c("background-surface-high"), 24.0)
    }

    fn rows(&mut self, c: &Canvas, y: f32, rows: Vec<(&str, String, GA, bool, Option<bool>)>) -> f32 {
        let w = self.w;
        let gr = Rect::from_xywh(16.0, y, w - 32.0, rows.len() as f32 * ROW);
        ui::rrect(c, gr, 16.0, self.theme.c("background-mod-subtle"));
        for (i, (icon, label, a, danger, check)) in rows.into_iter().enumerate() {
            let rr = Rect::from_xywh(gr.left, y + i as f32 * ROW, gr.width(), ROW);
            if i > 0 { ui::fill(c, Rect::from_xywh(rr.left + if icon.is_empty() { 16.0 } else { 52.0 }, rr.top, rr.width() - 52.0, 0.6), self.theme.c("background-mod-subtle")); }
            let col = if danger { self.theme.c("text-feedback-critical") } else { self.theme.c("icon-default") };
            let tx = if icon.is_empty() { rr.left + 16.0 } else { self.icons.draw(c, icon, rr.left + 16.0, rr.top + 16.0, 20.0, col); rr.left + 52.0 };
            let soon = a == GA::Soon;
            let tc = if danger { self.theme.c("text-feedback-critical") } else if soon { ui::alpha(self.theme.c("text-strong"), 0.5) } else { self.theme.c("text-strong") };
            let largeur = if check.is_some() { rr.right - tx - 46.0 } else { rr.right - tx - 24.0 };
            ui::label_vc(c, &self.text, &label, tx, rr.top - if soon { 8.0 } else { 0.0 }, ROW, Style::new(if check.is_some() { 14.5 } else { 16.0 }, 500, tc), largeur);
            if soon { ui::label_vc(c, &self.text, "Bientôt", tx, rr.top + 14.0, ROW, self.st(12.0, 600, "text-muted"), 100.0); }
            if let Some(on) = check {
                // bouton radio (niveau) ou interrupteur (sourdine) : cercle plein si actif
                let (cx, cy) = (rr.right - 28.0, rr.top + ROW / 2.0);
                if on { ui::circle(c, cx, cy, 11.0, self.theme.c("background-brand")); ui::circle(c, cx, cy, 4.5, Color::WHITE); }
                else { ui::circle(c, cx, cy, 11.0, self.theme.c("interactive-text-default")); ui::circle(c, cx, cy, 9.0, self.theme.c("background-surface-high")); }
            }
            self.hits.push((rr, Action::Guild(a)));
        }
        gr.bottom + 12.0
    }

    fn draw_guild_sheet(&mut self, c: &Canvas) {
        let Some((gid, sheet)) = self.gui.sheet else { return };
        if sheet == Sheet::Folder { self.draw_folder_sheet(c, gid); return; }
        if sheet == Sheet::FolderSettings { self.draw_folder_settings(c, gid); return; }
        if matches!(sheet, Sheet::EmojiAjout | Sheet::EmojiSuppr) { self.emo_dessiner(c, sheet); return; }
        let Some(g) = self.store.guild(gid).cloned() else { self.gui.sheet = None; return };
        let w = self.w;
        match sheet {
            Sheet::Main => self.draw_tiroir_srv(c, &g),
            // Menu d'un appui long sur une icône du rail (structure supposée d'après l'appli officielle 2025)
            Sheet::Folder | Sheet::FolderSettings | Sheet::EmojiAjout | Sheet::EmojiSuppr => {}
            Sheet::Rail => {
                let is_owner = self.store.me.as_ref().map(|m| m.id == g.owner_id).unwrap_or(false);
                let peut_inviter = self.invite_channel(gid).is_some();
                let nb_lignes = 2 + peut_inviter as usize + 2 + 1 + (!is_owner) as usize;
                let content = 24.0 + 56.0 + 16.0 + 76.0 + 16.0 + nb_lignes as f32 * ROW + 3.0 * 12.0 + 8.0;
                let top = self.sheet_frame(c, content);
                let mut y = top + 24.0;
                let ir = Rect::from_xywh(16.0, y, 56.0, 56.0);
                let url = g.icon.as_ref().map(|h| format!("{}/icons/{}/{}.png?size=96", self.cfg.cdn, g.id.0, h));
                match url.and_then(|u| self.image(&u)) {
                    Some(i) => ui::image_rrect(c, &i, ir, 18.0),
                    None => { ui::rrect(c, ir, 18.0, self.theme.c("background-surface-higher")); ui::label_centered(c, &self.text, &Self::guild_acronym(&g.name), ir, Style::new(18.0, 600, self.theme.c("text-default")), Some(1)); }
                }
                let tx = 16.0 + 56.0 + 12.0;
                ui::label_vc(c, &self.text, &g.name, tx, y, 30.0, self.st(20.0, 800, "text-strong"), w - tx - 16.0);
                let online = self.en_ligne(gid);
                let compteurs = if online > 0 { format!("{online} en ligne \u{2022} {} membres", g.member_count) } else { format!("{} membres", g.member_count) };
                ui::label_vc(c, &self.text, &compteurs, tx, y + 30.0, 24.0, self.st(14.0, 500, "text-muted"), w - tx - 16.0);
                y += 56.0 + 16.0;
                // rangée de boutons ronds (supposée : Marquer comme lu, Inviter, Notifications, Paramètres)
                let mut btns: Vec<(&str, &str, GA)> = vec![("ChatCheckIcon", "Marquer lu", GA::MarkRead), ("BellIcon", "Notifications", GA::Notifs), ("SettingsIcon", "Paramètres", GA::Soon)];
                if peut_inviter { btns.insert(1, ("UserPlusIcon", "Inviter", GA::Invite)); }
                let bw = (w - 32.0) / btns.len() as f32;
                for (i, (ic, label, a)) in btns.into_iter().enumerate() {
                    let cx = 16.0 + bw * (i as f32 + 0.5);
                    let al = if a == GA::Soon { 0.5 } else { 1.0 };
                    ui::circle(c, cx, y + 24.0, 24.0, ui::alpha(self.theme.c("background-mod-normal"), al));
                    let ic = if self.icons.has(ic) { ic } else { "FriendsIcon" };
                    self.icons.draw(c, ic, cx - 11.0, y + 13.0, 22.0, ui::alpha(self.theme.c("icon-default"), al));
                    ui::label_centered(c, &self.text, label, Rect::from_xywh(cx - bw / 2.0, y + 54.0, bw, 18.0), self.st(12.0, 600, "text-default"), Some(1));
                    if a != GA::Soon { self.hits.push((Rect::from_xywh(cx - bw / 2.0, y, bw, 76.0), Action::Guild(a))); }
                }
                y += 76.0 + 16.0;
                let mut g1: Vec<(&str, String, GA, bool, Option<bool>)> = vec![("ChatCheckIcon", "Marquer comme lu".into(), GA::MarkRead, false, None)];
                if peut_inviter { g1.push(("FriendsIcon", "Inviter des gens".into(), GA::Invite, false, None)); }
                g1.push(("BellIcon", "Paramètres de notification".into(), GA::Notifs, false, None));
                y = self.rows(c, y, g1);
                y = self.rows(c, y, vec![("EyeSlashIcon", "Masquer les salons en sourdine".into(), GA::Interrupteur(3), false, Some(self.store.hide_muted.contains(&gid))), ("PencilIcon", "Modifier mon profil du serveur".into(), GA::Soon, false, None)]);
                let mut g3 = vec![("IdIcon", "Copier l'identifiant".into(), GA::CopyId, false, None)];
                if !is_owner { g3.push(("DoorExitIcon", "Quitter le serveur".into(), GA::AskLeave, true, None)); }
                self.rows(c, y, g3);
            }
            Sheet::Invite => {
                // grande feuille (88 % de l'écran) : boutons ronds, champ, expiration, liste d'amis défilante
                let content = self.h * 0.88 - self.inset_bottom;
                let top = self.sheet_frame(c, content);
                let mut y = top + 24.0;
                ui::label_centered(c, &self.text, "Inviter un ami", Rect::from_xywh(16.0, y, w - 32.0, 28.0), self.st(20.0, 700, "text-strong"), Some(1));
                y += 28.0 + 20.0;
                let pret = matches!(self.gui.invite, Some(Ok(_)));
                let copie = if self.gui.invite_copied { "Lien copié" } else { "Copier le lien" };
                let btns: [(&str, &str, GA, bool); 4] = [("ShareIcon", "Partager l'invitation", GA::ShareInvite, pret), ("LinkIcon", copie, GA::CopyInvite, pret),
                    ("LinkIcon", "Code QR", GA::Soon, false), ("ChatIcon", "Message", GA::Soon, false)];
                let bw = (w - 16.0) / 4.0;
                for (i, (ic, lbl, a, on)) in btns.into_iter().enumerate() {
                    let cx = 8.0 + bw * (i as f32 + 0.5);
                    let al = if on { 1.0 } else { 0.4 };
                    let br = Rect::from_xywh(cx - 26.0, y, 52.0, 52.0);
                    ui::rrect(c, br, 14.0, ui::alpha(self.theme.c("background-mod-normal"), al));
                    ui::stroke_rrect(c, br.with_inset((0.5, 0.5)), 14.0, 1.0, ui::alpha(self.theme.c("background-mod-strong"), al));
                    self.icons.draw(c, ic, cx - 12.0, y + 14.0, 24.0, ui::alpha(self.theme.c("icon-default"), al));
                    ui::label_centered(c, &self.text, lbl, Rect::from_xywh(cx - bw / 2.0 + 2.0, y + 58.0, bw - 4.0, 40.0), Style::new(13.0, 500, ui::alpha(self.theme.c("text-default"), al)), Some(2));
                    if on { self.hits.push((Rect::from_xywh(cx - bw / 2.0, y, bw, 100.0), Action::Guild(a))); }
                }
                y += 100.0 + 8.0;
                ui::fill(c, Rect::from_xywh(0.0, y, w, 0.8), self.theme.c("background-mod-subtle"));
                y += 16.0;
                // champ de recherche (indicatif)
                let fr = Rect::from_xywh(16.0, y, w - 32.0, 48.0);
                ui::stroke_rrect(c, fr.with_inset((0.5, 0.5)), 12.0, 1.0, self.theme.c("background-mod-strong"));
                self.icons.draw(c, "MagnifyingGlassIcon", fr.left + 14.0, fr.top + 14.0, 20.0, self.theme.c("icon-muted"));
                ui::label_vc(c, &self.text, &format!("Inviter des amis sur {}", g.name), fr.left + 46.0, fr.top, 48.0, self.st(16.0, 500, "channel-text-area-placeholder"), fr.width() - 60.0);
                y += 48.0 + 14.0;
                // expiration et lien vers les paramètres
                let (age, _) = self.gui.inv_made;
                let note = match &self.gui.invite {
                    Some(Err(e)) => e.clone(),
                    _ if age == 0 => "Ton lien d'invitation n'expire jamais.".to_string(),
                    _ => format!("Ton lien d'invitation expire dans {}.", Self::duree_invitation(age)),
                };
                let p = text::simple(&self.text, &note, self.st(16.0, 400, "text-default"), w - 32.0, Some(2), TextAlign::Left);
                p.paint(c, Point::new(16.0, y)); y += p.height() + 2.0;
                let lh = ui::label_vc(c, &self.text, "Modifier le lien d'invitation.", 16.0, y, 24.0, self.st(16.0, 500, "text-link"), w - 32.0);
                self.hits.push((Rect::from_xywh(16.0, y, lh.max(60.0), 24.0), Action::Guild(GA::InviteSettings)));
                y += 24.0 + 16.0;
                // amis
                let mut amis: Vec<User> = self.store.relationships.iter().filter(|r| r.kind == 1).map(|r| self.store.users.get(&r.user.id).unwrap_or(&r.user).clone()).collect();
                amis.sort_by_key(|u| u.display_name().to_lowercase());
                const RH: f32 = 62.0;
                let bottom = top + content;
                let area = Rect::from_xywh(16.0, y, w - 32.0, (bottom - y).max(0.0));
                self.gui.members_scroll.max = (amis.len() as f32 * RH - area.height()).max(0.0);
                ui::rrect(c, area, 16.0, self.theme.c("background-mod-subtle"));
                c.save();
                c.clip_rect(area, None, true);
                let mut ry = area.top - self.gui.members_scroll.offset;
                for u in amis {
                    if ry + RH > area.top && ry < area.bottom {
                        self.avatar(c, &u, area.left + 12.0, ry + 11.0, 40.0, false);
                        ui::label_vc(c, &self.text, u.display_name(), area.left + 64.0, ry, RH, self.st(17.0, 600, "text-strong"), area.width() - 64.0 - 112.0);
                        let br = Rect::from_xywh(area.right - 12.0 - 88.0, ry + 13.0, 88.0, 36.0);
                        let (envoye, attend) = (self.gui.inv_sent.contains(&u.id), self.gui.inv_wait.contains(&u.id));
                        let al = if pret { 1.0 } else { 0.4 };
                        ui::rrect(c, br, 10.0, ui::alpha(self.theme.c("background-mod-normal"), al));
                        ui::stroke_rrect(c, br.with_inset((0.5, 0.5)), 10.0, 1.0, ui::alpha(self.theme.c("background-mod-strong"), al));
                        let lbl = if envoye { "Envoyé" } else if attend { "…" } else { "Inviter" };
                        ui::label_centered(c, &self.text, lbl, br, Style::new(16.0, 600, ui::alpha(self.theme.c("text-strong"), if envoye { 0.6 } else { al })), Some(1));
                        if pret && ry > area.top - RH && br.bottom > area.top && br.top < area.bottom { self.hits.push((br.with_inset((-6.0, -6.0)), Action::Guild(GA::InviteTo(u.id)))); }
                        ui::fill(c, Rect::from_xywh(area.left + 64.0, ry + RH - 0.8, area.width() - 64.0, 0.8), self.theme.c("background-mod-strong"));
                    }
                    ry += RH;
                }
                c.restore();
            }
            Sheet::InviteSettings => {
                const AGES: [u32; 8] = [1800, 3600, 21600, 43200, 86400, 604800, 2592000, 0];
                const USES: [u32; 7] = [0, 1, 5, 10, 25, 50, 100];
                let h = self.h;
                self.hits.clear();
                let p = self.gui.anim.value.clamp(0.0, 1.0);
                ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), self.theme.c("background-base-lower"));
                let _ = p;
                self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Guild(GA::Neutral)));
                let mut y = self.inset_top;
                self.icons.draw(c, "XSmallIcon", 14.0, y + 16.0, 28.0, self.theme.c("icon-default"));
                self.hits.push((Rect::from_xywh(0.0, y, 64.0, 60.0), Action::Guild(GA::BackInvite)));
                ui::label_vc(c, &self.text, "Paramètres du lien", 64.0, y, 60.0, self.st(20.0, 700, "text-strong"), w - 80.0);
                y += 60.0;
                ui::fill(c, Rect::from_xywh(0.0, y, w, 0.8), self.theme.c("background-mod-subtle"));
                y += 16.0;
                ui::label_vc(c, &self.text, "Salon de l'invitation", 16.0, y, 32.0, self.st(18.0, 500, "text-muted"), w - 32.0);
                y += 32.0 + 8.0;
                let nom = self.gui.inv_ch.and_then(|c| self.store.channel(c)).and_then(|c| c.name.clone()).unwrap_or_default();
                let cr = Rect::from_xywh(16.0, y, w - 32.0, 80.0);
                ui::rrect(c, cr, 16.0, self.theme.c("background-mod-subtle"));
                self.guild_icon_small(c, &g, Rect::from_xywh(cr.left + 12.0, cr.top + 16.0, 48.0, 48.0));
                ui::label_vc(c, &self.text, &format!("#{nom}"), cr.left + 76.0, cr.top + 12.0, 28.0, self.st(18.0, 600, "text-strong"), cr.width() - 90.0);
                ui::label_vc(c, &self.text, &g.name, cr.left + 76.0, cr.top + 40.0, 24.0, self.st(14.0, 500, "text-muted"), cr.width() - 90.0);
                y += 80.0 + 20.0;
                ui::label_vc(c, &self.text, "Paramètres avancés", 16.0, y, 32.0, self.st(18.0, 500, "text-muted"), w - 32.0);
                y += 32.0 + 8.0;
                // expiration / utilisations
                let ages: Vec<(String, GA, bool)> = AGES.iter().map(|&a| (Self::duree_invitation(a), GA::SetAge(a), self.gui.inv_age == a)).collect();
                let uses: Vec<(String, GA, bool)> = USES.iter().map(|&n| (if n == 0 { "Illimité".to_string() } else { format!("{n}") }, GA::SetUses(n), self.gui.inv_uses == n)).collect();
                let val = |on: bool, t: String| (on, t);
                let _ = val;
                for k in [1u8, 2] {
                    let (titre, valeur, items) = if k == 1 { ("Expire après", Self::duree_invitation(self.gui.inv_age), &ages) } else { ("Utilisations maximum", if self.gui.inv_uses == 0 { "Illimité".to_string() } else { self.gui.inv_uses.to_string() }, &uses) };
                    let ouvert = self.gui.inv_open == k;
                    let (_, ch) = self.chips_layout(items);
                    let rh = 64.0;
                    let total = rh + if ouvert { ch + 16.0 } else { 0.0 };
                    let r = Rect::from_xywh(16.0, y, w - 32.0, total);
                    ui::rrect(c, r, 16.0, self.theme.c("background-mod-subtle"));
                    let vwid = ui::measure(&self.text, &valeur, self.st(16.0, 500, "text-muted")).0;
                    let tp = text::simple(&self.text, titre, self.st(18.0, 500, "text-strong"), r.width() - 32.0 - vwid - 56.0, Some(2), TextAlign::Left);
                    tp.paint(c, Point::new(r.left + 16.0, r.top + (rh - tp.height()) / 2.0));
                    ui::label_vc(c, &self.text, &valeur, r.right - 44.0 - ui::measure(&self.text, &valeur, self.st(16.0, 500, "text-muted")).0, r.top, rh, self.st(16.0, 500, "text-muted"), 140.0);
                    self.icons.draw(c, "ChevronSmallRightIcon", r.right - 36.0, r.top + 20.0, 24.0, self.theme.c("icon-muted"));
                    self.hits.push((Rect::from_xywh(r.left, r.top, r.width(), rh), Action::Guild(GA::Expand(k))));
                    if ouvert { self.chips(c, r.top + rh, items.clone()); }
                    y += total + 8.0;
                }
                y += 4.0;
                // rôles (bientôt)
                let rr = Rect::from_xywh(16.0, y, w - 32.0, 64.0);
                ui::rrect(c, rr, 16.0, ui::alpha(self.theme.c("background-mod-subtle"), 0.6));
                ui::label_vc(c, &self.text, "Rôles (facultatif)", rr.left + 16.0, rr.top, 64.0, Style::new(18.0, 500, ui::alpha(self.theme.c("text-strong"), 0.4)), rr.width() - 120.0);
                ui::label_vc(c, &self.text, "Bientôt", rr.right - 16.0 - 70.0, rr.top, 64.0, self.st(14.0, 600, "text-muted"), 70.0);
                y += 64.0 + 12.0;
                let tr = Rect::from_xywh(16.0, y, w - 32.0, 80.0);
                ui::rrect(c, tr, 16.0, ui::alpha(self.theme.c("background-mod-subtle"), 0.6));
                let tp = text::simple(&self.text, "Outrepasse les candidatures d'adhésion", Style::new(18.0, 500, ui::alpha(self.theme.c("text-strong"), 0.4)), tr.width() - 100.0, Some(3), TextAlign::Left);
                tp.paint(c, Point::new(tr.left + 16.0, tr.top + (80.0 - tp.height()) / 2.0));
                ui::rrect(c, Rect::from_xywh(tr.right - 72.0, tr.top + 24.0, 56.0, 32.0), 16.0, ui::alpha(self.theme.c("background-mod-strong"), 0.6));
                ui::circle(c, tr.right - 72.0 + 17.0, tr.top + 40.0, 11.0, ui::alpha(Color::WHITE, 0.6));
                y += 80.0 + 12.0;
                let cap = text::simple(&self.text, "Les nouveaux membres qui rejoignent le serveur via ce lien seront ajoutés immédiatement sans passer par les candidatures d'adhésion.", self.st(16.0, 400, "text-muted"), w - 40.0, Some(5), TextAlign::Left);
                cap.paint(c, Point::new(20.0, y));
            }
            Sheet::Notifs => {
                let muted = self.store.guild_muted(gid);
                let level = self.store.guild_level.get(&gid).copied();
                let content = 24.0 + 32.0 + 12.0 + ROW + 12.0 + 3.0 * ROW + 12.0 + 3.0 * ROW + 12.0 + 8.0;
                let top = self.sheet_frame(c, content);
                let mut y = top + 24.0;
                ui::label_centered(c, &self.text, "Paramètres de notification", Rect::from_xywh(16.0, y, w - 32.0, 32.0), self.st(18.0, 700, "text-strong"), Some(1));
                y += 32.0 + 12.0;
                y = self.rows(c, y, vec![("BellSlashIcon", "Mettre en sourdine".to_string(), GA::ToggleMute, false, Some(muted))]);
                y = self.rows(c, y, vec![
                    ("", "Tous les messages".into(), GA::SetLevel(0), false, Some(level == Some(0))),
                    ("", "Seulement les @mentions".into(), GA::SetLevel(1), false, Some(level == Some(1))),
                    ("", "Rien".into(), GA::SetLevel(2), false, Some(level == Some(2))),
                ]);
                self.rows(c, y, vec![
                    ("", "Supprimer @everyone et @here".into(), GA::Interrupteur(0), false, Some(self.store.suppress_everyone.contains(&gid))),
                    ("", "Supprimer les mentions de rôles".into(), GA::Interrupteur(1), false, Some(self.store.suppress_roles.contains(&gid))),
                    ("", "Notifications mobiles push".into(), GA::Interrupteur(2), false, Some(!self.store.no_push.contains(&gid))),
                ]);
            }
            Sheet::Sourdine => {
                let content = 24.0 + 32.0 + 12.0 + 5.0 * ROW + 12.0 + 8.0;
                let top = self.sheet_frame(c, content);
                let mut y = top + 24.0;
                ui::label_centered(c, &self.text, "Mettre en sourdine", Rect::from_xywh(16.0, y, w - 32.0, 32.0), self.st(18.0, 700, "text-strong"), Some(1));
                y += 32.0 + 12.0;
                self.rows(c, y, vec![
                    ("", "Pendant 15 minutes".into(), GA::Mute(900), false, None),
                    ("", "Pendant 1 heure".into(), GA::Mute(3600), false, None),
                    ("", "Pendant 8 heures".into(), GA::Mute(28800), false, None),
                    ("", "Pendant 24 heures".into(), GA::Mute(86400), false, None),
                    ("", "Jusqu'à ce que je le réactive".into(), GA::Mute(-1), false, None),
                ]);
            }
            Sheet::ConfirmLeave => {
                let content = 24.0 + 32.0 + 8.0 + 48.0 + 16.0 + 44.0 + 12.0 + 44.0 + 16.0;
                let top = self.sheet_frame(c, content);
                let mut y = top + 24.0;
                ui::label_centered(c, &self.text, &format!("Quitter « {} »", g.name), Rect::from_xywh(16.0, y, w - 32.0, 32.0), self.st(20.0, 700, "text-strong"), Some(1));
                y += 40.0;
                let p = text::simple(&self.text, "Tu ne pourras plus rejoindre ce serveur à moins d'être réinvité(e).", self.st(15.0, 400, "text-default"), w - 48.0, Some(3), TextAlign::Center);
                p.paint(c, Point::new(24.0, y)); y += 48.0 + 16.0;
                let r = Rect::from_xywh(16.0, y, w - 32.0, 44.0);
                ui::rrect(c, r, 22.0, self.theme.c("control-critical-primary-background-default"));
                ui::label_centered(c, &self.text, "Quitter le serveur", r, Style::new(16.0, 600, self.theme.c("control-critical-primary-text-default")), Some(1));
                self.hits.push((r, Action::Guild(GA::Leave)));
                let r2 = Rect::from_xywh(16.0, y + 56.0, w - 32.0, 44.0);
                ui::rrect(c, r2, 22.0, self.theme.c("control-secondary-background-default"));
                ui::label_centered(c, &self.text, "Annuler", r2, Style::new(16.0, 600, self.theme.c("control-secondary-text-default")), Some(1));
                self.hits.push((r2, Action::Guild(GA::Close)));
            }
        }
    }

    /// Menu d'un dossier du rail (appui long) : marquer comme lu, paramètres (bientôt).
    fn draw_folder_sheet(&mut self, c: &Canvas, fid: Id) {
        let w = self.w;
        let Some(d) = self.store.folders.iter().find(|d| d.id == Some(fid.0 as i64)).cloned() else { self.gui.sheet = None; return };
        let content = 24.0 + 56.0 + 16.0 + 2.0 * ROW + 12.0 + 8.0;
        let top = self.sheet_frame(c, content);
        let y = top + 24.0;
        let ir = Rect::from_xywh(16.0, y, 56.0, 56.0);
        ui::rrect(c, ir, 18.0, self.theme.c("background-surface-higher"));
        let col = d.color.map(ui::rgb).unwrap_or(self.theme.c("background-brand"));
        let ic = if self.icons.has("FolderIcon") { "FolderIcon" } else { "ChatIcon" };
        self.icons.draw(c, ic, ir.left + 14.0, ir.top + 14.0, 28.0, col);
        let tx = 16.0 + 56.0 + 12.0;
        let nom = d.name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| "Dossier".to_string());
        ui::label_vc(c, &self.text, &nom, tx, y, 30.0, self.st(20.0, 800, "text-strong"), w - tx - 16.0);
        ui::label_vc(c, &self.text, &format!("{} serveurs", d.guild_ids.len()), tx, y + 30.0, 24.0, self.st(14.0, 500, "text-muted"), w - tx - 16.0);
        self.rows(c, y + 56.0 + 16.0, vec![("ChatCheckIcon", "Marquer comme lu".into(), GA::MarkFolderRead, false, None), ("SettingsIcon", "Paramètres du dossier".into(), GA::DossierParams, false, None)]);
    }

    /// Paramètres d'un dossier : nom et couleur (disposition supposée d'après l'appli officielle), écrits dans `guild_folders`.
    fn draw_folder_settings(&mut self, c: &Canvas, fid: Id) {
        let w = self.w;
        if !self.store.folders.iter().any(|d| d.id == Some(fid.0 as i64)) { self.gui.sheet = None; return; }
        let content = 24.0 + 32.0 + 12.0 + 20.0 + 48.0 + 16.0 + 20.0 + 48.0 + 16.0 + 44.0 + 16.0;
        let top = self.sheet_frame(c, content);
        let mut y = top + 24.0;
        ui::label_centered(c, &self.text, "Paramètres du dossier", Rect::from_xywh(16.0, y, w - 32.0, 32.0), self.st(18.0, 700, "text-strong"), Some(1));
        y += 32.0 + 12.0;
        ui::label_vc(c, &self.text, "Nom du dossier", 16.0, y, 20.0, self.st(13.0, 700, "text-muted"), w - 32.0);
        y += 20.0;
        let r = Rect::from_xywh(16.0, y, w - 32.0, 48.0);
        ui::rrect(c, r, 12.0, self.theme.c("background-mod-subtle"));
        let focus = self.focus == Focus::DossierNom;
        ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), 12.0, 1.0, if focus { self.theme.c("text-link") } else { Color::from_argb(20, 255, 255, 255) });
        let nom = self.gui.dossier_nom.clone();
        let tw = if nom.is_empty() { ui::label_vc(c, &self.text, "Nom du dossier", r.left + 14.0, r.top, 48.0, self.st(16.0, 500, "input-placeholder-text-default"), r.width() - 28.0); 0.0 }
            else { ui::label_vc(c, &self.text, &nom, r.left + 14.0, r.top, 48.0, self.st(16.0, 500, "input-text-default"), r.width() - 28.0) };
        if focus && self.blink_on() { ui::fill(c, Rect::from_xywh(r.left + 15.0 + tw, r.top + 14.0, 1.5, 20.0), self.theme.c("text-default")); }
        self.hits.push((r, Action::Guild(GA::DossierChamp)));
        y += 48.0 + 16.0;
        ui::label_vc(c, &self.text, "Couleur du dossier", 16.0, y, 20.0, self.st(13.0, 700, "text-muted"), w - 32.0);
        y += 20.0;
        let n = rail::COULEURS.len();
        let pas = (w - 32.0) / n as f32;
        for (i, col) in rail::COULEURS.iter().enumerate() {
            let cx = 16.0 + pas * (i as f32 + 0.5);
            let actif = self.gui.dossier_couleur == Some(*col);
            if actif { ui::circle(c, cx, y + 24.0, 22.0, Color::from_argb(255, 255, 255, 255)); }
            ui::circle(c, cx, y + 24.0, if actif { 19.0 } else { 17.0 }, ui::rgb(*col));
            self.hits.push((Rect::from_xywh(cx - pas / 2.0, y, pas, 48.0), Action::Guild(GA::DossierCouleur(Some(*col)))));
        }
        y += 48.0 + 16.0;
        let b = Rect::from_xywh(16.0, y, w - 32.0, 44.0);
        ui::rrect(c, b, 22.0, self.theme.c("control-primary-background-default"));
        ui::label_centered(c, &self.text, "Enregistrer", b, Style::new(16.0, 600, Color::WHITE), Some(1));
        self.hits.push((b, Action::Guild(GA::DossierSauver)));
    }

    /// « 7 jours », « 30 minutes »… (durée de validité d'un lien ; 0 : jamais).
    fn duree_invitation(s: u32) -> String {
        match s { 1800 => "30 minutes".into(), 3600 => "1 heure".into(), 21600 => "6 heures".into(), 43200 => "12 heures".into(), 86400 => "1 jour".into(), 604800 => "7 jours".into(), 2592000 => "30 jours".into(), 0 => "Jamais".into(), n => format!("{n} s") }
    }
    #[allow(dead_code)]
    fn duree_invitation_courte(s: u32) -> String {
        match s { 1800 => "30 min".into(), 3600 => "1 h".into(), 21600 => "6 h".into(), 43200 => "12 h".into(), 86400 => "1 jour".into(), 604800 => "7 jours".into(), 0 => "Jamais".into(), n => format!("{n} s") }
    }

    /// Disposition des pastilles de choix sur des lignes de largeur w - 32 : (rectangles relatifs, hauteur totale).
    fn chips_layout(&self, items: &[(String, GA, bool)]) -> (Vec<Rect>, f32) {
        let (maxw, h, gap) = (self.w - 32.0, 36.0, 8.0);
        let (mut x, mut y) = (0.0f32, 0.0f32);
        let mut out = vec![];
        for (l, _, _) in items {
            let tw = ui::measure(&self.text, l, self.st(15.0, 600, "text-default")).0 + 28.0;
            if x > 0.0 && x + tw > maxw { x = 0.0; y += h + gap; }
            out.push(Rect::from_xywh(x, y, tw, h));
            x += tw + gap;
        }
        (out, y + h)
    }
    /// Pastilles de choix (la sélectionnée en couleur de marque) ; renvoie le bas du bloc.
    fn chips(&mut self, c: &Canvas, y: f32, items: Vec<(String, GA, bool)>) -> f32 {
        let (rects, h) = self.chips_layout(&items);
        for ((l, a, on), r) in items.into_iter().zip(rects) {
            let r = r.with_offset((16.0, y));
            ui::rrect(c, r, 18.0, self.theme.c(if on { "background-brand" } else { "background-mod-normal" }));
            ui::label_centered(c, &self.text, &l, r, if on { Style::new(15.0, 600, Color::WHITE) } else { self.st(15.0, 600, "text-default") }, Some(1));
            self.hits.push((r, Action::Guild(a)));
        }
        y + h
    }

    pub(crate) fn role_of(&self, g: &Guild, roles: &[Id]) -> Option<Role> {
        g.roles.iter().filter(|r| roles.contains(&r.id) && r.color != 0).max_by_key(|r| r.position).cloned()
    }

    fn draw_members(&mut self, c: &Canvas) { self.draw_membres(c); }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn salon(id: u64, dernier: Option<u64>) -> Channel { Channel { id: Id(id), last_message_id: dernier.map(Id), ..Default::default() } }

    #[test]
    fn ack_salons_non_lus_seulement() {
        let salons = vec![salon(1, Some(10)), salon(2, Some(20)), salon(3, None), salon(4, Some(5))];
        let lus: HashMap<Id, Id> = [(Id(1), Id(10)), (Id(2), Id(15)), (Id(4), Id(9))].into_iter().collect();
        // 1 lu, 2 en retard, 3 sans message, 4 lu (lecture plus récente)
        assert_eq!(acks_non_lus(&salons, &lus), vec![(Id(2), Id(20))]);
        assert!(acks_non_lus(&salons, &HashMap::new()).len() == 3);
    }

}
