//! Actions de modérateur sur un membre (carte « Actions de modérateur » de la feuille de profil) :
//! Gérer (pseudo, rôles, exclusion temporaire), Expulser, Bannir. Chaque écriture demande une confirmation
//! (feuille dédiée), puis part par `Command::Moderer` (bloquée en lecture seule) ; réponse `Event::Moderation`.
//! Requêtes (API v9 de l'instance) :
//! - expulsion : `DELETE /guilds/{g}/members/{u}` ;
//! - bannissement : `PUT /guilds/{g}/bans/{u} {delete_message_seconds}` ;
//! - exclusion temporaire : `PATCH /guilds/{g}/members/{u} {communication_disabled_until: ISO | null}` ;
//! - pseudo : `PATCH … {nick}` ; rôles : `PATCH … {roles:[ids]}` ;
//! - raison saisie : en-tête `X-Audit-Log-Reason` (encodé URL, 512 caractères au plus).
//! Supposés : tous les libellés marqués « (supposé) », l'ordre des lignes de la feuille Gérer, le texte de la mention
//! d'exclusion sur le profil. Permissions et hiérarchie : calculées ici (le serveur tranche de toute façon).
use super::*;
use super::friends::Touch;
use serde_json::{json, Value};

pub(crate) const KICK_MEMBERS: u64 = 1 << 1;
pub(crate) const BAN_MEMBERS: u64 = 1 << 2;
pub(crate) const ADMINISTRATOR: u64 = 1 << 3;
pub(crate) const MANAGE_NICKNAMES: u64 = 1 << 27;
pub(crate) const MANAGE_ROLES: u64 = 1 << 28;
pub(crate) const MODERATE_MEMBERS: u64 = 1 << 40;

const RAISON_MAX: usize = 512;
const PSEUDO_MAX: usize = 32;
const ROW: f32 = 52.0;

/// Choix officiels de suppression de l'historique d'un bannissement : (libellé, secondes). Libellés : supposés.
pub(crate) const SUPPRESSION: [(&str, u32); 7] = [
    ("Ne rien supprimer", 0), ("Dernière heure", 3600), ("6 dernières heures", 21_600), ("12 dernières heures", 43_200),
    ("24 dernières heures", 86_400), ("3 derniers jours", 259_200), ("7 derniers jours", 604_800),
];
/// Durées d'exclusion temporaire : (libellé, secondes).
pub(crate) const DUREES: [(&str, u32); 6] = [
    ("60 secondes", 60), ("5 minutes", 300), ("10 minutes", 600), ("1 heure", 3600), ("1 jour", 86_400), ("1 semaine", 604_800),
];

// ------------------------------------------------------------------ permissions et hiérarchie

/// Permissions d'un membre dans un serveur : propriétaire ou administrateur = tout (`u64::MAX`).
pub(crate) fn permissions_de(g: &Guild, user: Id, roles_membre: &[Id]) -> u64 {
    if g.owner_id == user { return u64::MAX; }
    let bits = g.roles.iter().filter(|r| r.id.0 == g.id.0 || roles_membre.contains(&r.id)).fold(0u64, |a, r| a | r.permissions.parse::<u64>().unwrap_or(0));
    if bits & ADMINISTRATOR != 0 { u64::MAX } else { bits }
}

/// Rang d'un membre : position de son rôle le plus haut (le propriétaire passe devant tout le monde).
pub(crate) fn rang_de(g: &Guild, user: Id, roles_membre: &[Id]) -> i32 {
    if g.owner_id == user { return i32::MAX; }
    g.roles.iter().filter(|r| roles_membre.contains(&r.id)).map(|r| r.position).max().unwrap_or(0).max(0)
}

pub(crate) fn roles_du_membre(g: &Guild, user: Id) -> Vec<Id> {
    g.members.iter().find(|m| m.user.as_ref().map(|u| u.id) == Some(user)).map(|m| m.roles.clone()).unwrap_or_default()
}

/// Ce que je peux faire sur un membre précis.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Droits { pub expulser: bool, pub bannir: bool, pub exclure: bool, pub pseudo: bool, pub roles: bool }
impl Droits {
    /// La feuille « Gérer » a au moins une action propre (pseudo, rôles, exclusion).
    pub fn gerer(&self) -> bool { self.pseudo || self.roles || self.exclure }
    pub fn aucun(&self) -> bool { !self.gerer() && !self.expulser && !self.bannir }
}

/// Droits de `moi` sur `cible` : ni sur soi-même, ni sur le propriétaire, ni sur un rang supérieur ou égal au mien
/// (sauf propriétaire) ; l'exclusion temporaire est de plus refusée sur un administrateur.
pub(crate) fn droits_sur(g: &Guild, moi: Id, mes_roles: &[Id], cible: Id, roles_cible: &[Id]) -> Droits {
    if moi == cible || g.owner_id == cible { return Droits::default(); }
    let perms = permissions_de(g, moi, mes_roles);
    if g.owner_id != moi && rang_de(g, moi, mes_roles) <= rang_de(g, cible, roles_cible) { return Droits::default(); }
    let cible_admin = permissions_de(g, cible, roles_cible) == u64::MAX;
    Droits {
        expulser: perms & KICK_MEMBERS != 0,
        bannir: perms & BAN_MEMBERS != 0,
        exclure: perms & MODERATE_MEMBERS != 0 && !cible_admin,
        pseudo: perms & MANAGE_NICKNAMES != 0,
        roles: perms & MANAGE_ROLES != 0,
    }
}

/// Rôles que je peux attribuer : pas @everyone, position sous mon rôle le plus haut ; propriétaire et administrateur : tous.
pub(crate) fn roles_attribuables(g: &Guild, moi: Id, mes_roles: &[Id]) -> Vec<Role> {
    let perms = permissions_de(g, moi, mes_roles);
    if perms & MANAGE_ROLES == 0 { return vec![]; }
    let mon_rang = rang_de(g, moi, mes_roles);
    let mut v: Vec<Role> = g.roles.iter().filter(|r| r.id.0 != g.id.0 && (perms == u64::MAX || r.position < mon_rang)).cloned().collect();
    v.sort_by_key(|r| -r.position);
    v
}

/// Liste de rôles à envoyer : les rôles actuels que je ne peux pas gérer sont conservés, les autres suivent les cases cochées.
pub(crate) fn nouveaux_roles(actuels: &[Id], attribuables: &[Role], coches: &[Id]) -> Vec<Id> {
    let gerables: Vec<Id> = attribuables.iter().map(|r| r.id).collect();
    let mut out: Vec<Id> = actuels.iter().filter(|r| !gerables.contains(r)).copied().collect();
    for r in attribuables { if coches.contains(&r.id) { out.push(r.id); } }
    out
}

// ------------------------------------------------------------------ requêtes

pub(crate) fn chemin_membre(g: Id, u: Id) -> String { format!("/guilds/{}/members/{}", g.0, u.0) }
pub(crate) fn chemin_ban(g: Id, u: Id) -> String { format!("/guilds/{}/bans/{}", g.0, u.0) }
pub(crate) fn corps_ban(secondes: u32) -> Value { json!({ "delete_message_seconds": secondes }) }
/// `None` : retire l'exclusion.
pub(crate) fn corps_exclusion(fin: Option<&str>) -> Value { json!({ "communication_disabled_until": fin }) }
/// Pseudo vide : réinitialisé (null).
pub(crate) fn corps_pseudo(pseudo: &str) -> Value {
    let p: String = pseudo.trim().chars().take(PSEUDO_MAX).collect();
    json!({ "nick": if p.is_empty() { Value::Null } else { Value::String(p) } })
}
pub(crate) fn corps_roles(roles: &[Id]) -> Value { json!({ "roles": roles.iter().map(|r| r.0.to_string()).collect::<Vec<_>>() }) }

/// Valeur de `X-Audit-Log-Reason` : 512 caractères au plus, encodée URL ; vide : pas d'en-tête.
pub(crate) fn encoder_raison(raison: &str) -> Option<String> {
    let r: String = raison.trim().chars().take(RAISON_MAX).collect();
    if r.is_empty() { return None; }
    let mut out = String::new();
    for b in r.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') { out.push(b as char); } else { out.push_str(&format!("%{b:02X}")); }
    }
    Some(out)
}

/// Date ISO 8601 UTC (`2026-12-05T14:32:00.000000+00:00`) d'un instant en millisecondes Unix.
pub(crate) fn iso_depuis_ms(ms: i64) -> String {
    let (y, m, d) = time::civil(ms.div_euclid(86_400_000));
    let s = ms.rem_euclid(86_400_000) / 1000;
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}000+00:00", s / 3600, s / 60 % 60, s % 60, ms.rem_euclid(1000))
}

/// Fin de l'exclusion temporaire d'un membre si elle est encore à venir (ms Unix).
pub(crate) fn fin_exclusion(m: &Member, now_ms: i64) -> Option<i64> {
    m.communication_disabled_until.as_deref().and_then(time::parse_iso).filter(|t| *t > now_ms)
}

// ------------------------------------------------------------------ état et actions

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Vue { Gerer, Expulser, Bannir, Exclure, RetirerExclusion, Pseudo, Roles }

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum MoA { Ouvrir(Vue), Aller(Vue), Fermer, Retour, Neutre, FocusRaison, FocusPseudo, Suppr(usize), Duree(usize), Role(Id), Confirmer }

pub(crate) struct Modo {
    vue: Option<Vue>,
    anim: Spring,
    sc: Scroll,
    touch: Option<Touch>,
    guild: Id,
    user: Id,
    depuis_gerer: bool,
    pub(crate) raison: String,
    pub(crate) pseudo: String,
    suppr: usize,
    duree: usize,
    coches: Vec<Id>,
    busy: bool,
    erreur: Option<String>,
    toast: Option<(String, f32)>,
}
impl Default for Modo {
    fn default() -> Self {
        Modo { vue: None, anim: Spring::new(0.0), sc: Scroll::default(), touch: None, guild: Id(0), user: Id(0), depuis_gerer: false, raison: String::new(), pseudo: String::new(),
            suppr: 0, duree: 0, coches: vec![], busy: false, erreur: None, toast: None }
    }
}

/// Éléments d'une feuille, construits puis dessinés (hauteurs connues avant le rendu).
enum Bloc {
    Titre(String),
    Texte(String),
    Etiquette(String),
    Champ { focus: Focus, valeur: String, vide: &'static str, a: MoA },
    Groupe(Vec<Rangee>),
    Bouton { label: String, critique: bool, a: MoA },
    Erreur(String),
}
struct Rangee { icone: &'static str, label: String, rouge: bool, radio: Option<bool>, case: Option<(bool, u32)>, a: MoA }
fn rangee(icone: &'static str, label: &str, rouge: bool, a: MoA) -> Rangee { Rangee { icone, label: label.into(), rouge, radio: None, case: None, a } }

impl App {
    /// Étape de capture « modo:<gerer|expulser|bannir|exclure|fin|pseudo|roles> » : ouvre la feuille sur le profil affiché.
    pub fn modo_test_step(&mut self, s: &str) -> bool {
        let Some(v) = s.strip_prefix("modo:") else { return false };
        let vue = match v { "gerer" => Vue::Gerer, "expulser" => Vue::Expulser, "bannir" => Vue::Bannir, "exclure" => Vue::Exclure, "fin" => Vue::RetirerExclusion, "pseudo" => Vue::Pseudo, "roles" => Vue::Roles, _ => return false };
        self.modo_act(MoA::Ouvrir(vue)); self.modo.anim.value = 1.0;
        true
    }
    #[allow(dead_code)]
    pub(crate) fn modo_visible(&self) -> bool { self.modo.vue.is_some() }
    fn modo_ouvert(&self) -> bool { self.modo.vue.is_some() && self.modo.anim.target > 0.5 }

    /// Serveur, cible (profil ouvert depuis un serveur) et rôles de la cible.
    fn modo_cible(&self) -> Option<(Guild, Id, Vec<Id>)> {
        let g = self.store.guild(self.profile.guild?)?.clone();
        let u = self.profile.user?;
        let roles = self.profile.data.as_ref().and_then(|d| d.guild_member.as_ref()).map(|m| m.roles.clone()).unwrap_or_else(|| roles_du_membre(&g, u));
        Some((g, u, roles))
    }
    /// Mes droits sur le membre dont le profil est ouvert.
    pub(crate) fn modo_droits(&self) -> Droits {
        let Some(moi) = self.store.me.as_ref().map(|m| m.id) else { return Droits::default() };
        let Some((g, u, roles)) = self.modo_cible() else { return Droits::default() };
        droits_sur(&g, moi, &roles_du_membre(&g, moi), u, &roles)
    }
    fn modo_membre(&self) -> Option<Member> {
        let g = self.store.guild(self.modo.guild)?;
        let u = self.modo.user;
        self.profile.data.as_ref().filter(|d| d.user.id == u).and_then(|d| d.guild_member.clone())
            .or_else(|| g.members.iter().find(|m| m.user.as_ref().map(|x| x.id) == Some(u)).cloned())
    }
    fn modo_nom(&self) -> String {
        let u = self.modo.user;
        self.modo_membre().and_then(|m| m.nick.filter(|n| !n.is_empty()))
            .or_else(|| self.profile.data.as_ref().filter(|d| d.user.id == u).map(|d| d.user.display_name().to_string()))
            .or_else(|| self.store.users.get(&u).map(|x| x.display_name().to_string())).unwrap_or_else(|| "ce membre".into())
    }

    pub(crate) fn modo_act(&mut self, a: MoA) {
        match a {
            MoA::Neutre => {}
            MoA::Ouvrir(v) => {
                let (Some(g), Some(u)) = (self.profile.guild, self.profile.user) else { return };
                if self.modo_droits().aucun() { return; }
                self.focus = Focus::None;
                self.modo = Modo { guild: g, user: u, toast: self.modo.toast.take(), ..Default::default() };
                self.modo_init();
                self.modo.vue = Some(v); self.modo.anim.target = 1.0;
            }
            MoA::Aller(v) => { self.modo.depuis_gerer = true; self.modo_vue(v); }
            MoA::Fermer => self.modo_fermer(),
            MoA::Retour => { self.modo_back(); }
            MoA::FocusRaison => self.focus = Focus::ModoRaison,
            MoA::FocusPseudo => self.focus = Focus::ModoPseudo,
            MoA::Suppr(i) => self.modo.suppr = i.min(SUPPRESSION.len() - 1),
            MoA::Duree(i) => self.modo.duree = i.min(DUREES.len() - 1),
            MoA::Role(r) => { if let Some(p) = self.modo.coches.iter().position(|x| *x == r) { self.modo.coches.remove(p); } else { self.modo.coches.push(r); } }
            MoA::Confirmer => self.modo_confirmer(),
        }
    }
    fn modo_init(&mut self) {
        let m = self.modo_membre();
        self.modo.pseudo = m.as_ref().and_then(|m| m.nick.clone()).unwrap_or_default();
        self.modo.coches = m.map(|m| m.roles).unwrap_or_default();
    }
    fn modo_vue(&mut self, v: Vue) { self.modo.vue = Some(v); self.modo.erreur = None; self.modo.sc = Scroll::default(); self.focus = Focus::None; }
    fn modo_fermer(&mut self) { self.modo.anim.target = 0.0; self.modo.depuis_gerer = false; if matches!(self.focus, Focus::ModoRaison | Focus::ModoPseudo) { self.focus = Focus::None; } }

    /// Retour Android : revient à « Gérer » si on en vient, sinon ferme.
    pub(crate) fn modo_back(&mut self) -> bool {
        if !self.modo_ouvert() { return false; }
        if self.modo.busy { return true; }
        if self.modo.depuis_gerer && self.modo.vue != Some(Vue::Gerer) { self.modo.depuis_gerer = false; self.modo_vue(Vue::Gerer); } else { self.modo_fermer(); }
        true
    }

    /// Envoie l'écriture de la feuille de confirmation affichée (droits revérifiés).
    fn modo_confirmer(&mut self) {
        let (Some(vue), Some(moi)) = (self.modo.vue, self.store.me.as_ref().map(|m| m.id)) else { return };
        if self.modo.busy { return; }
        let (g, u) = (self.modo.guild, self.modo.user);
        let Some(gd) = self.store.guild(g).cloned() else { return };
        let roles_cible = self.modo_membre().map(|m| m.roles).unwrap_or_default();
        let mes_roles = roles_du_membre(&gd, moi);
        let d = droits_sur(&gd, moi, &mes_roles, u, &roles_cible);
        let raison = encoder_raison(&self.modo.raison);
        let (genre, methode, chemin, corps, raison): (&str, &'static str, String, Option<Value>, Option<String>) = match vue {
            Vue::Expulser if d.expulser => ("expulser", "DELETE", chemin_membre(g, u), None, raison),
            Vue::Bannir if d.bannir => ("bannir", "PUT", chemin_ban(g, u), Some(corps_ban(SUPPRESSION[self.modo.suppr].1)), raison),
            Vue::Exclure if d.exclure => {
                let fin = iso_depuis_ms(time::now_ms() + DUREES[self.modo.duree].1 as i64 * 1000);
                ("exclure", "PATCH", chemin_membre(g, u), Some(corps_exclusion(Some(&fin))), raison)
            }
            Vue::RetirerExclusion if d.exclure => ("fin-exclusion", "PATCH", chemin_membre(g, u), Some(corps_exclusion(None)), raison),
            Vue::Pseudo if d.pseudo => ("pseudo", "PATCH", chemin_membre(g, u), Some(corps_pseudo(&self.modo.pseudo)), None),
            Vue::Roles if d.roles => {
                let attr = roles_attribuables(&gd, moi, &mes_roles);
                ("roles", "PATCH", chemin_membre(g, u), Some(corps_roles(&nouveaux_roles(&roles_cible, &attr, &self.modo.coches))), None)
            }
            _ => { self.modo.erreur = Some("Tu n'as pas la permission de faire ça.".into()); return; }
        };
        self.modo.busy = true; self.modo.erreur = None; self.focus = Focus::None;
        self.cmd(Command::Moderer { guild: g, user: u, genre: genre.into(), methode, chemin, corps, raison });
    }

    /// Réponse de `Command::Moderer`.
    pub(crate) fn modo_event(&mut self, guild: Id, user: Id, genre: &str, resultat: Result<(), String>) {
        if self.modo.guild != guild || self.modo.user != user { return; }
        self.modo.busy = false;
        match resultat {
            Err(m) => self.modo.erreur = Some(m),
            Ok(()) => {
                let texte = match genre {
                    "expulser" => { self.store.guilds.iter_mut().filter(|g| g.id == guild).for_each(|g| g.members.retain(|m| m.user.as_ref().map(|x| x.id) != Some(user))); "Membre expulsé" }
                    "bannir" => { self.store.guilds.iter_mut().filter(|g| g.id == guild).for_each(|g| g.members.retain(|m| m.user.as_ref().map(|x| x.id) != Some(user))); "Membre banni" }
                    "exclure" => { let fin = iso_depuis_ms(time::now_ms() + DUREES[self.modo.duree].1 as i64 * 1000); self.modo_maj_membre(|m| m.communication_disabled_until = Some(fin.clone())); "Membre exclu temporairement" }
                    "fin-exclusion" => { self.modo_maj_membre(|m| m.communication_disabled_until = None); "Exclusion retirée" }
                    "pseudo" => { let p = self.modo.pseudo.trim().to_string(); self.modo_maj_membre(|m| m.nick = if p.is_empty() { None } else { Some(p.clone()) }); "Pseudo modifié" }
                    _ => {
                        let coches = self.modo.coches.clone();
                        let roles = match (self.store.guild(guild).cloned(), self.store.me.as_ref().map(|m| m.id)) {
                            (Some(g), Some(moi)) => { let actuels = self.modo_membre().map(|m| m.roles).unwrap_or_default(); nouveaux_roles(&actuels, &roles_attribuables(&g, moi, &roles_du_membre(&g, moi)), &coches) }
                            _ => coches,
                        };
                        self.modo_maj_membre(|m| m.roles = roles.clone()); "Rôles modifiés"
                    }
                };
                self.store.version += 1;
                self.modo.toast = Some((texte.into(), 2.5));
                self.modo_fermer();
                if matches!(genre, "expulser" | "bannir") { self.profile_close(); }
            }
        }
    }
    fn modo_maj_membre(&mut self, f: impl Fn(&mut Member)) {
        let (g, u) = (self.modo.guild, self.modo.user);
        if let Some(m) = self.store.guilds.iter_mut().find(|x| x.id == g).and_then(|x| x.members.iter_mut().find(|m| m.user.as_ref().map(|y| y.id) == Some(u))) { f(m); }
        if let Some(d) = self.profile.data.as_mut().filter(|d| d.user.id == u) { if let Some(m) = d.guild_member.as_mut() { f(m); } }
    }

    pub(crate) fn modo_limiter(&mut self) {
        match self.focus {
            Focus::ModoRaison => { if let Some((i, _)) = self.modo.raison.char_indices().nth(RAISON_MAX) { self.modo.raison.truncate(i); } }
            Focus::ModoPseudo => { if let Some((i, _)) = self.modo.pseudo.char_indices().nth(PSEUDO_MAX) { self.modo.pseudo.truncate(i); } }
            _ => {}
        }
    }
    pub(crate) fn modo_enter(&mut self) { self.focus = Focus::None; }

    pub(crate) fn modo_step(&mut self, dt: f32) -> bool {
        let mut a = self.modo.anim.step(dt);
        a |= self.modo.sc.step(dt);
        if self.modo.anim.value == 0.0 && self.modo.anim.target == 0.0 && self.modo.vue.is_some() {
            let toast = self.modo.toast.take();
            self.modo = Modo::default(); self.modo.toast = toast;
        }
        if let Some((_, t)) = self.modo.toast.as_mut() { *t -= dt; a = true; }
        if self.modo.toast.as_ref().map(|(_, t)| *t <= 0.0).unwrap_or(false) { self.modo.toast = None; }
        a
    }
    pub(crate) fn modo_settle(&mut self) {
        let s = &mut self.modo.anim; s.value = s.target; s.vel = 0.0;
        if s.target == 0.0 && self.modo.vue.is_some() { let toast = self.modo.toast.take(); self.modo = Modo::default(); self.modo.toast = toast; }
    }

    pub(crate) fn modo_input(&mut self, i: Input) -> bool {
        if !self.modo_ouvert() { return false; }
        match i {
            Input::Down { x, y } => { self.modo.sc.dragging = true; self.modo.sc.vel = 0.0; self.modo.touch = Some(Touch::new(x, y)); }
            Input::Move { x, y } => {
                let Some(t) = self.modo.touch.as_mut() else { return true };
                let dy = y - t.y;
                if !t.moved && ((x - t.sx).abs() > 8.0 || (y - t.sy).abs() > 8.0) { t.moved = true; }
                t.x = x; t.y = y;
                t.samples.push((y, std::time::Instant::now())); if t.samples.len() > 6 { t.samples.remove(0); }
                if t.moved { self.modo.sc.drag(-dy); }
            }
            Input::Up { x, y } => {
                let Some(t) = self.modo.touch.take() else { return true };
                self.modo.sc.dragging = false;
                if t.moved { self.modo.sc.vel = -t.vel().clamp(-8000.0, 8000.0); return true; }
                if let Some(a) = self.hits.iter().rev().find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|(_, a)| a.clone()) { self.act(a); }
                else if self.focus != Focus::None { self.focus = Focus::None; }
            }
            Input::Cancel => { self.modo.touch = None; self.modo.sc.dragging = false; }
            Input::Wheel { dy } => { let s = &mut self.modo.sc; s.offset = (s.offset - dy).clamp(0.0, s.max); }
            _ => return false,
        }
        true
    }

    // ------------------------------------------------------------------ contenu des feuilles

    fn modo_blocs(&self, vue: Vue) -> Vec<Bloc> {
        let nom = self.modo_nom();
        let serveur = self.store.guild(self.modo.guild).map(|g| g.name.clone()).unwrap_or_default();
        let moi = self.store.me.as_ref().map(|m| m.id).unwrap_or_default();
        let g = self.store.guild(self.modo.guild).cloned();
        let d = g.as_ref().map(|g| droits_sur(g, moi, &roles_du_membre(g, moi), self.modo.user, &self.modo_membre().map(|m| m.roles).unwrap_or_default())).unwrap_or_default();
        let raison = |etiq: &str| vec![Bloc::Etiquette(etiq.into()), Bloc::Champ { focus: Focus::ModoRaison, valeur: self.modo.raison.clone(), vide: "Raison", a: MoA::FocusRaison }];
        let (annuler, retour) = (Bloc::Bouton { label: "Annuler".into(), critique: false, a: MoA::Retour }, MoA::Retour);
        let _ = retour;
        let mut b: Vec<Bloc> = vec![];
        match vue {
            Vue::Gerer => {
                b.push(Bloc::Titre(format!("Gérer {nom}")));
                if d.pseudo {
                    b.push(Bloc::Etiquette("Pseudo sur le serveur".into()));
                    b.push(Bloc::Champ { focus: Focus::ModoPseudo, valeur: self.modo.pseudo.clone(), vide: "Pseudo", a: MoA::FocusPseudo });
                    let actuel = self.modo_membre().and_then(|m| m.nick).unwrap_or_default();
                    if self.modo.pseudo.trim() != actuel { b.push(Bloc::Bouton { label: "Enregistrer le pseudo".into(), critique: false, a: MoA::Aller(Vue::Pseudo) }); }
                }
                if d.roles {
                    let attr = g.as_ref().map(|g| roles_attribuables(g, moi, &roles_du_membre(g, moi))).unwrap_or_default();
                    if !attr.is_empty() {
                        b.push(Bloc::Etiquette("Rôles".into()));
                        b.push(Bloc::Groupe(attr.iter().map(|r| Rangee { icone: "", label: r.name.clone(), rouge: false, radio: None, case: Some((self.modo.coches.contains(&r.id), r.color)), a: MoA::Role(r.id) }).collect()));
                        let actuels = self.modo_membre().map(|m| m.roles).unwrap_or_default();
                        let mut a1 = actuels.clone(); a1.sort_by_key(|x| x.0);
                        let mut a2 = nouveaux_roles(&actuels, &attr, &self.modo.coches); a2.sort_by_key(|x| x.0);
                        if a1 != a2 { b.push(Bloc::Bouton { label: "Enregistrer les rôles".into(), critique: false, a: MoA::Aller(Vue::Roles) }); }
                    }
                }
                let mut lignes = vec![];
                if d.exclure {
                    let excl = self.modo_membre().and_then(|m| fin_exclusion(&m, time::now_ms())).is_some();
                    if excl { lignes.push(rangee("TimerIcon", "Retirer l'exclusion", false, MoA::Aller(Vue::RetirerExclusion))); }
                    else { lignes.push(rangee("TimerIcon", "Exclure temporairement", false, MoA::Aller(Vue::Exclure))); }
                }
                if d.expulser { lignes.push(rangee("DoorExitIcon", "Expulser", true, MoA::Aller(Vue::Expulser))); }
                if d.bannir { lignes.push(rangee("HammerIcon", "Bannir", true, MoA::Aller(Vue::Bannir))); }
                if !lignes.is_empty() { b.push(Bloc::Etiquette("Actions de modérateur".into())); b.push(Bloc::Groupe(lignes)); }
            }
            Vue::Expulser => {
                b.push(Bloc::Titre(format!("Expulser {nom}")));
                b.push(Bloc::Texte(format!("Es-tu sûr(e) de vouloir expulser {nom} de « {serveur} » ? Il ou elle pourra revenir avec une nouvelle invitation.")));
                b.extend(raison("Raison (facultative)"));
                b.push(Bloc::Bouton { label: "Expulser".into(), critique: true, a: MoA::Confirmer }); b.push(annuler);
            }
            Vue::Bannir => {
                b.push(Bloc::Titre(format!("Bannir {nom}")));
                b.push(Bloc::Texte(crate::i18n::tr_avec("{nom} sera banni(e) de « {serveur} » et ne pourra pas revenir tant que le bannissement n'est pas levé.", &[("{nom}", &nom.to_string()), ("{serveur}", &serveur.to_string())])));
                b.push(Bloc::Etiquette("Supprimer l'historique des messages".into()));
                b.push(Bloc::Groupe(SUPPRESSION.iter().enumerate().map(|(i, (l, _))| Rangee { icone: "", label: (*l).into(), rouge: false, radio: Some(self.modo.suppr == i), case: None, a: MoA::Suppr(i) }).collect()));
                b.extend(raison("Raison (facultative)"));
                b.push(Bloc::Bouton { label: "Bannir".into(), critique: true, a: MoA::Confirmer }); b.push(annuler);
            }
            Vue::Exclure => {
                b.push(Bloc::Titre(format!("Exclure {nom} temporairement")));
                b.push(Bloc::Texte(crate::i18n::tr_avec("{nom} ne pourra plus écrire, réagir ni parler en vocal pendant la durée choisie.", &[("{nom}", &nom.to_string())])));
                b.push(Bloc::Etiquette("Durée de l'exclusion".into()));
                b.push(Bloc::Groupe(DUREES.iter().enumerate().map(|(i, (l, _))| Rangee { icone: "", label: (*l).into(), rouge: false, radio: Some(self.modo.duree == i), case: None, a: MoA::Duree(i) }).collect()));
                b.extend(raison("Raison (facultative)"));
                b.push(Bloc::Bouton { label: "Exclure temporairement".into(), critique: true, a: MoA::Confirmer }); b.push(annuler);
            }
            Vue::RetirerExclusion => {
                b.push(Bloc::Titre(format!("Retirer l'exclusion de {nom}")));
                b.push(Bloc::Texte(crate::i18n::tr_avec("{nom} pourra de nouveau communiquer dans « {serveur} ».", &[("{nom}", &nom.to_string()), ("{serveur}", &serveur.to_string())])));
                b.extend(raison("Raison (facultative)"));
                b.push(Bloc::Bouton { label: "Retirer l'exclusion".into(), critique: false, a: MoA::Confirmer }); b.push(annuler);
            }
            Vue::Pseudo => {
                b.push(Bloc::Titre("Modifier le pseudo".into()));
                let p = self.modo.pseudo.trim();
                b.push(Bloc::Texte(if p.is_empty() { format!("Le pseudo de {nom} sur « {serveur} » sera réinitialisé.") } else { format!("Le pseudo de {nom} sur « {serveur} » deviendra « {p} ».") }));
                b.push(Bloc::Bouton { label: "Confirmer".into(), critique: false, a: MoA::Confirmer }); b.push(annuler);
            }
            Vue::Roles => {
                b.push(Bloc::Titre("Modifier les rôles".into()));
                let actuels = self.modo_membre().map(|m| m.roles).unwrap_or_default();
                let noms = |ids: Vec<Id>| -> String { ids.iter().filter_map(|i| g.as_ref().and_then(|g| g.roles.iter().find(|r| r.id == *i)).map(|r| r.name.clone())).collect::<Vec<_>>().join(", ") };
                let attr = g.as_ref().map(|g| roles_attribuables(g, moi, &roles_du_membre(g, moi))).unwrap_or_default();
                let apres = nouveaux_roles(&actuels, &attr, &self.modo.coches);
                let (plus, moins) = (noms(apres.iter().filter(|r| !actuels.contains(r)).copied().collect()), noms(actuels.iter().filter(|r| !apres.contains(r)).copied().collect()));
                let mut t = format!("Rôles de {nom} sur « {serveur} » :");
                if !plus.is_empty() { t.push_str(&format!(" ajout de {plus}.")); }
                if !moins.is_empty() { t.push_str(&format!(" retrait de {moins}.")); }
                b.push(Bloc::Texte(t));
                b.push(Bloc::Bouton { label: "Confirmer".into(), critique: false, a: MoA::Confirmer }); b.push(annuler);
            }
        }
        if let Some(e) = &self.modo.erreur { b.push(Bloc::Erreur(e.clone())); }
        b
    }

    fn modo_para(&self, s: &str, st: Style, w: f32, align: TextAlign) -> skia_safe::textlayout::Paragraph { text::simple(&self.text, s, st, w, None, align) }

    fn modo_hauteur(&self, b: &Bloc) -> f32 {
        let w = self.w - 32.0;
        match b {
            Bloc::Titre(_) => 44.0,
            Bloc::Texte(t) => self.modo_para(t, self.st(15.0, 400, "text-default"), w, TextAlign::Left).height() + 14.0,
            Bloc::Etiquette(_) => 26.0,
            Bloc::Champ { .. } => 48.0 + 12.0,
            Bloc::Groupe(r) => r.len() as f32 * ROW + 12.0,
            Bloc::Bouton { .. } => 44.0 + 12.0,
            Bloc::Erreur(t) => self.modo_para(t, self.st(14.0, 500, "text-feedback-critical"), w, TextAlign::Left).height() + 10.0,
        }
    }

    // ------------------------------------------------------------------ rendu

    pub(crate) fn draw_modo(&mut self, c: &Canvas) {
        let (w, h) = (self.w, self.h);
        if let Some(vue) = self.modo.vue {
            let blocs = self.modo_blocs(vue);
            let contenu: f32 = 20.0 + blocs.iter().map(|b| self.modo_hauteur(b)).sum::<f32>() + 8.0;
            let visible = contenu.min(h - self.inset_top - 40.0 - self.inset_bottom);
            self.modo.sc.max = (contenu - visible).max(0.0);
            let p = self.modo.anim.value.clamp(0.0, 1.0);
            self.hits.clear();
            ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb((p * 140.0) as u8, 0, 0, 0));
            self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Modo(MoA::Fermer)));
            let total = visible + self.inset_bottom;
            let top = h - total * p;
            let sr = Rect::from_xywh(0.0, top, w, total + 40.0);
            ui::rrect_radii(c, sr, [24.0, 24.0, 0.0, 0.0], self.theme.c("background-surface-high"));
            self.hits.push((sr, Action::Modo(MoA::Neutre)));
            ui::rrect(c, Rect::from_xywh(w / 2.0 - 18.0, top + 8.0, 36.0, 4.0), 2.0, self.theme.c("background-mod-strong"));
            let zone = Rect::from_xywh(0.0, top + 20.0, w, visible - 20.0);
            c.save(); c.clip_rect(zone, None, true);
            let mut y = top + 20.0 - self.modo.sc.offset;
            for b in &blocs { let bh = self.modo_hauteur(b); self.modo_bloc(c, b, y, zone); y += bh; }
            c.restore();
        }
        if let Some((t, _)) = self.modo.toast.clone() {
            let (tw, _) = ui::measure(&self.text, &t, Style::new(14.0, 600, Color::WHITE));
            let r = Rect::from_xywh(w / 2.0 - tw / 2.0 - 16.0, h - self.inset_bottom - 64.0, tw + 32.0, 32.0);
            ui::rrect(c, r, 16.0, Color::from_argb(235, 26, 23, 34));
            ui::label_centered(c, &self.text, &t, r, Style::new(14.0, 600, Color::WHITE), Some(1));
        }
    }

    fn modo_hit(&mut self, r: Rect, zone: Rect, a: MoA) {
        let mut r = r;
        if r.intersect(zone) { self.hits.push((r, Action::Modo(a))); }
    }

    fn modo_bloc(&mut self, c: &Canvas, b: &Bloc, y: f32, zone: Rect) {
        let w = self.w;
        match b {
            Bloc::Titre(t) => { ui::label_centered(c, &self.text, t, Rect::from_xywh(16.0, y, w - 32.0, 32.0), self.st(20.0, 700, "text-strong"), Some(1)); }
            Bloc::Texte(t) => { self.modo_para(t, self.st(15.0, 400, "text-default"), w - 32.0, TextAlign::Left).paint(c, (16.0, y)); }
            Bloc::Etiquette(t) => { ui::label(c, &self.text, t, 20.0, y + 2.0, self.st(13.0, 700, "text-muted"), w - 40.0); }
            Bloc::Erreur(t) => { self.modo_para(t, self.st(14.0, 500, "text-feedback-critical"), w - 32.0, TextAlign::Left).paint(c, (16.0, y)); }
            Bloc::Champ { focus, valeur, vide, a } => {
                let r = Rect::from_xywh(16.0, y, w - 32.0, 48.0);
                ui::rrect(c, r, 12.0, self.theme.c("background-surface-highest"));
                let focused = self.focus == *focus;
                ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), 12.0, 1.0, if focused { self.theme.c("text-link") } else { Color::from_argb(20, 255, 255, 255) });
                let tw = if valeur.is_empty() { ui::label_vc(c, &self.text, vide, r.left + 14.0, r.top, r.height(), self.st(16.0, 500, "input-placeholder-text-default"), r.width() - 28.0); 0.0 }
                    else { ui::label_vc(c, &self.text, valeur, r.left + 14.0, r.top, r.height(), self.st(16.0, 500, "input-text-default"), r.width() - 28.0) };
                if focused && self.blink_on() { ui::fill(c, Rect::from_xywh(r.left + 14.0 + tw + 1.0, r.top + 14.0, 1.5, 20.0), self.theme.c("text-default")); }
                self.modo_hit(r, zone, a.clone());
            }
            Bloc::Bouton { label, critique, a } => {
                let r = Rect::from_xywh(16.0, y, w - 32.0, 44.0);
                let (bg, fg) = if *critique { (self.theme.c("control-critical-primary-background-default"), self.theme.c("control-critical-primary-text-default")) }
                    else if *a == MoA::Confirmer { (self.theme.c("control-primary-background-default"), self.theme.c("control-primary-text-default")) }
                    else { (self.theme.c("control-secondary-background-default"), self.theme.c("control-secondary-text-default")) };
                let actif = !self.modo.busy || *a == MoA::Retour;
                let busy = self.modo.busy && *a == MoA::Confirmer;
                ui::rrect(c, r, 22.0, if actif { bg } else { ui::alpha(bg, 0.5) });
                ui::label_centered(c, &self.text, if busy { "Envoi…" } else { label }, r, Style::new(16.0, 600, fg), Some(1));
                if actif { self.modo_hit(r, zone, a.clone()); }
            }
            Bloc::Groupe(rangees) => {
                let gr = Rect::from_xywh(16.0, y, w - 32.0, rangees.len() as f32 * ROW);
                ui::rrect(c, gr, 16.0, self.theme.c("background-mod-subtle"));
                for (i, ra) in rangees.iter().enumerate() {
                    let rr = Rect::from_xywh(gr.left, y + i as f32 * ROW, gr.width(), ROW);
                    if i > 0 { ui::fill(c, Rect::from_xywh(rr.left + 16.0, rr.top, rr.width() - 32.0, 0.6), self.theme.c("background-mod-strong")); }
                    let col = if ra.rouge { self.theme.c("text-feedback-critical") } else { self.theme.c("text-strong") };
                    let mut tx = rr.left + 16.0;
                    if !ra.icone.is_empty() { self.icons.draw(c, ra.icone, rr.left + 16.0, rr.top + 16.0, 20.0, if ra.rouge { col } else { self.theme.c("icon-default") }); tx = rr.left + 52.0; }
                    if let Some((on, couleur)) = ra.case {
                        let cc = if couleur == 0 { self.theme.c("text-muted") } else { ui::rgb(couleur) };
                        ui::circle(c, tx + 5.0, rr.center_y(), 5.0, cc); tx += 18.0;
                        let (cx, cy) = (rr.right - 28.0, rr.center_y());
                        if on { ui::rrect(c, Rect::from_xywh(cx - 11.0, cy - 11.0, 22.0, 22.0), 6.0, self.theme.c("background-brand")); self.icons.draw(c, "CheckmarkSmallBoldIcon", cx - 9.0, cy - 9.0, 18.0, Color::WHITE); }
                        else { ui::stroke_rrect(c, Rect::from_xywh(cx - 10.5, cy - 10.5, 21.0, 21.0), 6.0, 2.0, self.theme.c("interactive-text-default")); }
                    }
                    ui::label_vc(c, &self.text, &ra.label, tx, rr.top, ROW, Style::new(16.0, 500, col), rr.right - tx - 56.0);
                    if let Some(on) = ra.radio {
                        let (cx, cy) = (rr.right - 28.0, rr.center_y());
                        if on { ui::circle(c, cx, cy, 11.0, self.theme.c("background-brand")); ui::circle(c, cx, cy, 4.5, Color::WHITE); }
                        else { ui::circle(c, cx, cy, 11.0, self.theme.c("interactive-text-default")); ui::circle(c, cx, cy, 9.0, self.theme.c("background-surface-high")); }
                    }
                    self.modo_hit(rr, zone, ra.a.clone());
                }
            }
        }
    }

    // ------------------------------------------------------------------ branchement sur la feuille de profil

    /// Carte « Actions de modérateur » (Gérer, Expulser, Bannir selon mes droits sur ce membre). Renvoie l'ordonnée suivante.
    pub(crate) fn draw_carte_modo(&mut self, c: &Canvas, y: f32, w: f32, card_bg: Color, head: Style) -> f32 {
        let d = self.modo_droits();
        let mut acts: Vec<(&str, &str, bool, Vue)> = vec![];
        if d.gerer() { acts.push(("SettingsIcon", "Gérer", false, Vue::Gerer)); }
        if d.expulser { acts.push(("DoorExitIcon", "Expulser", true, Vue::Expulser)); }
        if d.bannir { acts.push(("HammerIcon", "Bannir", true, Vue::Bannir)); }
        if acts.is_empty() { return y; }
        // titre de section gris au-dessus (comme « Bio » / « Membre depuis »), puis la liste d'actions sans carte englobante
        let _ = (card_bg, head);
        ui::label(c, &self.text, "Actions de modérateur", 16.0, y, self.st(15.5, 500, "text-muted"), w - 32.0);
        let ch = 30.0 + acts.len() as f32 * ROW;
        let inner_r = Rect::from_xywh(16.0, y + 30.0, w - 32.0, acts.len() as f32 * ROW);
        ui::rrect(c, inner_r, 12.0, self.theme.c("background-mod-subtle"));
        for (i, (ic, lib, rouge, vue)) in acts.iter().enumerate() {
            let r = Rect::from_xywh(inner_r.left, inner_r.top + i as f32 * ROW, inner_r.width(), ROW);
            let col = if *rouge { self.theme.c("text-feedback-critical") } else { self.theme.c("text-strong") };
            self.icons.draw(c, ic, r.left + 14.0, r.center_y() - 10.0, 20.0, col);
            ui::label_vc(c, &self.text, lib, r.left + 46.0, r.top, ROW, Style::new(16.0, 500, col), r.width() - 60.0);
            self.hits.push((r, Action::Modo(MoA::Ouvrir(*vue))));
        }
        y + ch + 12.0
    }

    /// Mention d'exclusion temporaire sur le profil d'un membre exclu (texte : supposé). Renvoie l'ordonnée suivante.
    pub(crate) fn draw_exclusion(&mut self, c: &Canvas, y: f32, w: f32) -> f32 {
        let Some(fin) = self.profile.data.as_ref().and_then(|d| d.guild_member.as_ref()).and_then(|m| fin_exclusion(m, time::now_ms())) else { return y };
        let quand = if self.clock.local_day(fin) == self.clock.local_day(self.clock.now) { format!("jusqu'à {}", self.clock.hm(fin)) } else { format!("jusqu'au {}", self.clock.message_stamp(fin)) };
        let r = Rect::from_xywh(16.0, y, w - 32.0, 56.0);
        ui::rrect(c, r, 16.0, ui::alpha(self.theme.c("text-feedback-critical"), 0.14));
        self.icons.draw(c, "TimerIcon", r.left + 16.0, r.center_y() - 10.0, 20.0, self.theme.c("text-feedback-critical"));
        ui::label(c, &self.text, "Exclu(e) temporairement", r.left + 48.0, r.top + 9.0, self.st(15.0, 700, "text-strong"), r.width() - 60.0);
        ui::label(c, &self.text, &quand, r.left + 48.0, r.top + 31.0, self.st(13.0, 500, "text-default"), r.width() - 60.0);
        y + 56.0 + 12.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn role(id: u64, pos: i32, perms: u64) -> Role { Role { id: Id(id), name: format!("r{id}"), color: 0, hoist: false, position: pos, permissions: perms.to_string(), ..Default::default() } }
    fn membre(u: u64, roles: &[u64]) -> Member { Member { user: Some(User { id: Id(u), ..Default::default() }), roles: roles.iter().map(|r| Id(*r)).collect(), ..Default::default() } }
    /// Serveur 1 (propriétaire 100), rôles : @everyone(1), Modo(10, pos 5, kick+ban+timeout+pseudo+rôles), Aide(11, pos 3), Senior(12, pos 8), Admin(13, pos 9).
    fn serveur() -> Guild {
        Guild { id: Id(1), owner_id: Id(100), roles: vec![role(1, 0, 0), role(10, 5, KICK_MEMBERS | BAN_MEMBERS | MODERATE_MEMBERS | MANAGE_NICKNAMES | MANAGE_ROLES), role(11, 3, 0), role(12, 8, 0), role(13, 9, ADMINISTRATOR)],
            members: vec![membre(100, &[]), membre(200, &[10]), membre(201, &[11]), membre(202, &[10]), membre(203, &[12]), membre(204, &[13]), membre(205, &[])], ..Default::default() }
    }
    fn ids(v: &[u64]) -> Vec<Id> { v.iter().map(|x| Id(*x)).collect() }

    #[test]
    fn permissions_proprietaire_admin_et_roles() {
        let g = serveur();
        assert_eq!(permissions_de(&g, Id(100), &[]), u64::MAX);
        assert_eq!(permissions_de(&g, Id(204), &ids(&[13])), u64::MAX);
        let p = permissions_de(&g, Id(200), &ids(&[10]));
        assert!(p & KICK_MEMBERS != 0 && p & BAN_MEMBERS != 0 && p & MODERATE_MEMBERS != 0 && p & MANAGE_NICKNAMES != 0 && p & MANAGE_ROLES != 0);
        assert_eq!(permissions_de(&g, Id(205), &[]), 0);
        assert_eq!(MODERATE_MEMBERS, 1 << 40);
    }

    #[test]
    fn hierarchie_des_roles() {
        let g = serveur();
        let moi = (Id(200), ids(&[10]));
        // sur un rang inférieur : tout permis
        let d = droits_sur(&g, moi.0, &moi.1, Id(201), &ids(&[11]));
        assert_eq!(d, Droits { expulser: true, bannir: true, exclure: true, pseudo: true, roles: true });
        // sur un membre sans rôle
        assert!(droits_sur(&g, moi.0, &moi.1, Id(205), &[]).expulser);
        // rang égal, supérieur, administrateur : rien
        assert!(droits_sur(&g, moi.0, &moi.1, Id(202), &ids(&[10])).aucun());
        assert!(droits_sur(&g, moi.0, &moi.1, Id(203), &ids(&[12])).aucun());
        assert!(droits_sur(&g, moi.0, &moi.1, Id(204), &ids(&[13])).aucun());
        // soi-même et propriétaire
        assert!(droits_sur(&g, moi.0, &moi.1, moi.0, &moi.1).aucun());
        assert!(droits_sur(&g, moi.0, &moi.1, Id(100), &[]).aucun());
        assert!(droits_sur(&g, Id(204), &ids(&[13]), Id(100), &[]).aucun());
        // le propriétaire agit sur tout le monde, y compris un administrateur (sauf exclusion d'un administrateur)
        let d = droits_sur(&g, Id(100), &[], Id(204), &ids(&[13]));
        assert!(d.expulser && d.bannir && d.pseudo && d.roles && !d.exclure);
        // sans permission : aucune action même sur un rang inférieur
        assert!(droits_sur(&g, Id(201), &ids(&[11]), Id(205), &[]).aucun());
    }

    #[test]
    fn droit_exclusion_exige_moderate_members() {
        let mut g = serveur();
        g.roles[1].permissions = (KICK_MEMBERS).to_string();
        let d = droits_sur(&g, Id(200), &ids(&[10]), Id(201), &ids(&[11]));
        assert!(d.expulser && !d.exclure && !d.bannir && !d.gerer());
    }

    #[test]
    fn roles_attribuables_et_conserves() {
        let g = serveur();
        let attr = roles_attribuables(&g, Id(200), &ids(&[10]));
        assert_eq!(attr.iter().map(|r| r.id.0).collect::<Vec<_>>(), vec![11]); // 10 (égal) et au-dessus exclus, @everyone exclu
        // le propriétaire attribue tout sauf @everyone, du plus haut au plus bas
        assert_eq!(roles_attribuables(&g, Id(100), &[]).iter().map(|r| r.id.0).collect::<Vec<_>>(), vec![13, 12, 10, 11]);
        // sans MANAGE_ROLES : rien
        assert!(roles_attribuables(&g, Id(205), &[]).is_empty());
        // un rôle supérieur déjà porté par la cible reste ; Aide décoché est retiré, puis recoché
        assert_eq!(nouveaux_roles(&ids(&[12, 11]), &attr, &[]), ids(&[12]));
        assert_eq!(nouveaux_roles(&ids(&[12]), &attr, &ids(&[11, 12, 99])), ids(&[12, 11]));
    }

    #[test]
    fn corps_envoyes() {
        assert_eq!(corps_ban(604_800), json!({ "delete_message_seconds": 604800 }));
        assert_eq!(corps_exclusion(Some("2026-12-05T10:00:00.000000+00:00")), json!({ "communication_disabled_until": "2026-12-05T10:00:00.000000+00:00" }));
        assert_eq!(corps_exclusion(None), json!({ "communication_disabled_until": null }));
        assert_eq!(corps_pseudo("  Zoé  "), json!({ "nick": "Zoé" }));
        assert_eq!(corps_pseudo("   "), json!({ "nick": null }));
        assert_eq!(corps_pseudo(&"x".repeat(40))["nick"].as_str().unwrap().len(), 32);
        assert_eq!(corps_roles(&ids(&[5, 7])), json!({ "roles": ["5", "7"] }));
        assert_eq!(chemin_membre(Id(1), Id(2)), "/guilds/1/members/2");
        assert_eq!(chemin_ban(Id(1), Id(2)), "/guilds/1/bans/2");
        assert_eq!(SUPPRESSION.iter().map(|x| x.1).collect::<Vec<_>>(), vec![0, 3600, 21600, 43200, 86400, 259200, 604800]);
        assert_eq!(DUREES.iter().map(|x| x.1).collect::<Vec<_>>(), vec![60, 300, 600, 3600, 86400, 604800]);
    }

    #[test]
    fn raison_encodee() {
        assert_eq!(encoder_raison("   "), None);
        assert_eq!(encoder_raison("Spam"), Some("Spam".into()));
        assert_eq!(encoder_raison("Pub & é"), Some("Pub%20%26%20%C3%A9".into()));
        assert_eq!(encoder_raison(&"a".repeat(600)).unwrap().len(), 512);
    }

    #[test]
    fn dates_iso_et_exclusion() {
        assert_eq!(iso_depuis_ms(1_796_308_320_500), "2026-12-03T14:32:00.500000+00:00");
        let mut m = Member::default();
        assert_eq!(fin_exclusion(&m, 0), None);
        m.communication_disabled_until = Some(iso_depuis_ms(2_000_000));
        assert_eq!(fin_exclusion(&m, 1_000_000), Some(2_000_000));
        assert_eq!(fin_exclusion(&m, 3_000_000), None);
    }
}
