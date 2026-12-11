//! Commandes slash : popup « / » groupé par application (récentes en tête), saisie des options sous forme de
//! pastilles (requises d'abord, facultatives ensuite), validation typée, autocomplétion, envoi (interaction type 2).
//! Format de l'API (docs.discord.food) : POST /interactions {type 2|4, application_id, guild_id, channel_id,
//! session_id, nonce, data{version, id, name, type, options, application_command, attachments}}.
//! Supposé : le nom de l'évènement gateway de l'autocomplétion (APPLICATION_COMMAND_AUTOCOMPLETE_RESPONSE),
//! l'ordre des commandes dans le popup officiel, la persistance des récentes (ici seulement pour la session).
use super::*;
use serde_json::{json, Value};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Slash {
    pub index: HashMap<Option<Id>, Value>,
    pub commande: Option<Value>,
    chemin: Vec<Value>,
    valeurs: HashMap<String, Value>,
    active: Option<Value>,
    /// Défilement du popup (inertie) ; `zone` : rectangle du popup au dernier rendu (entrées tactiles).
    pub sc: Scroll,
    pub zone: Option<Rect>,
    doigt: Option<Doigt>,
    filtre: String,
    erreur: String,
    /// Clés des commandes récemment choisies (la plus récente d'abord), par serveur (`Id(0)` : MP), 10 au plus.
    /// Gardées dans les préférences du cache (voir `Prefs::commandes_recentes`).
    pub recents: HashMap<Id, Vec<String>>,
    /// Option fichier (type 11) en attente du sélecteur système, et fichiers choisis (l'ordre donne l'`id` de la pièce jointe).
    fichier_attendu: Option<String>,
    fichiers: Vec<(String, super::attach::Picked)>,
    /// Autocomplétion : choix reçus, nonce de la dernière requête, texte demandé, instant d'envoi.
    auto: Vec<Value>,
    auto_nonce: String,
    auto_texte: Option<String>,
    auto_t: Option<Instant>,
    compteur: u64,
    pub modale: Option<super::modale::Modale>,
    pub menu: Option<super::modale::Menu>,
}

/// Geste en cours sur le popup (ou la feuille d'un menu).
struct Doigt { y: f32, sy: f32, sx: f32, moved: bool, menu: bool, samples: Vec<(f32, Instant)> }

/// Nombre de commandes récentes gardées par serveur.
pub(super) const RECENTS_MAX: usize = 10;
const ADMINISTRATEUR: u64 = 1 << 3;

/// Où l'utilisateur écrit : sert à masquer les commandes inutilisables ici.
#[derive(Clone, Debug, Default)]
pub(super) struct Contexte {
    /// Salon d'un serveur (sinon MP ou groupe).
    pub guilde: bool,
    /// MP 1:1 : identifiant de l'interlocuteur (une application bot y a le contexte « MP avec le bot »).
    pub interlocuteur: Option<u64>,
    /// Mes permissions de base sur le serveur (None : inconnues, rien n'est masqué).
    pub perms: Option<u64>,
    pub nsfw: bool,
}

fn bits(v: &Value) -> Option<u64> {
    v.as_str().and_then(|s| s.parse().ok()).or_else(|| v.as_u64())
}

/// La commande est-elle utilisable ici ? `contexts` (0 serveur, 1 MP avec le bot, 2 autres conversations privées),
/// `integration_types` (0 installée sur le serveur, 1 installée par l'utilisateur), `dm_permission` (ancien format),
/// `default_member_permissions` comparé à mes permissions de base sur le serveur (« 0 » : administrateurs seulement).
pub(super) fn utilisable(cmd: &Value, ctx: &Contexte) -> bool {
    if cmd["nsfw"] == true && !ctx.nsfw {
        return false;
    }
    let contexts: Option<Vec<u64>> = cmd["contexts"].as_array().map(|a| a.iter().filter_map(Value::as_u64).collect());
    if ctx.guilde {
        if contexts.as_ref().is_some_and(|c| !c.contains(&0)) {
            return false;
        }
        if let (Some(req), Some(mine)) = (bits(&cmd["default_member_permissions"]), ctx.perms) {
            let ok = if req == 0 { mine & ADMINISTRATEUR != 0 } else { mine & req == req };
            if !ok {
                return false;
            }
        }
        return true;
    }
    let bot = ctx.interlocuteur.is_some() && ctx.interlocuteur == cmd["application_id"].as_str().and_then(|s| s.parse().ok());
    match &contexts {
        Some(c) if !(c.contains(&2) || (bot && c.contains(&1))) => return false,
        None if cmd["dm_permission"] == false => return false,
        _ => {}
    }
    // hors MP avec le bot : seules les applications installées par l'utilisateur répondent
    if !bot {
        if let Some(t) = cmd["integration_types"].as_array() {
            if !t.iter().any(|x| x == 1) {
                return false;
            }
        }
    }
    true
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Choix {
    Commande(Value),
    /// Commande et chemin de sous-commandes (liste aplatie du popup).
    Entree(Value, Vec<Value>),
    Branche(Value),
    Option(Value),
    Valeur(Value),
    Annuler,
    Reessayer(Option<Id>),
    /// Ouvre le sélecteur de fichiers pour l'option de type 11.
    Fichier(Value),
    Rien,
    Modale(super::modale::MA),
}

fn nom(v: &Value) -> &str {
    v["name"].as_str().unwrap_or("")
}
// Le catalogue localisé conserve le nom enregistré dans name_default.
fn nom_api(v: &Value) -> &str {
    v["name_default"].as_str().unwrap_or_else(|| nom(v))
}
fn options(v: &Value) -> &[Value] {
    v["options"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
}
fn branche(v: &Value) -> bool {
    matches!(v["type"].as_u64(), Some(1 | 2))
}

fn texte_valeur(v: &Value) -> String {
    v.as_str().map(String::from).unwrap_or_else(|| v.to_string())
}

/// Libellé du type d'une option, comme dans le popup officiel.
pub(super) fn type_libelle(o: &Value) -> &'static str {
    match o["type"].as_u64() {
        Some(3) => "Texte",
        Some(4) => "Nombre entier",
        Some(10) => "Nombre",
        Some(5) => "Vrai ou Faux",
        Some(6) => "Utilisateur",
        Some(7) => "Salon",
        Some(8) => "Rôle",
        Some(9) => "Mention",
        Some(11) => "Fichier",
        _ => "Valeur",
    }
}

/// Contraintes de l'option (bornes, longueurs) pour l'indication sous les pastilles.
pub(super) fn contraintes(o: &Value) -> String {
    let (mn, mx) = match o["type"].as_u64() {
        Some(3) => (o["min_length"].as_f64(), o["max_length"].as_f64()),
        Some(4 | 10) => (o["min_value"].as_f64(), o["max_value"].as_f64()),
        _ => (None, None),
    };
    let unite = if o["type"] == 3 { " caractères" } else { "" };
    let n = |v: f64| if v.fract() == 0.0 { format!("{}", v as i64) } else { v.to_string() };
    match (mn, mx) {
        (Some(a), Some(b)) => format!("entre {} et {}{unite}", n(a), n(b)),
        (Some(a), None) => format!("au moins {}{unite}", n(a)),
        (None, Some(b)) => format!("au plus {}{unite}", n(b)),
        _ => String::new(),
    }
}

/// Valide le texte saisi pour une option et le convertit au type attendu par l'API.
pub(super) fn valider(o: &Value, texte: &str) -> Result<Value, String> {
    let n = nom(o);
    let s = texte.trim();
    let typee = || -> Result<Value, String> {
        let hors = |v: f64| -> Option<String> {
            match (o["min_value"].as_f64(), o["max_value"].as_f64()) {
                (Some(a), _) if v < a => Some(format!("{n} : la valeur doit être au moins {a}.")),
                (_, Some(b)) if v > b => Some(format!("{n} : la valeur doit être au plus {b}.")),
                _ => None,
            }
        };
        match o["type"].as_u64() {
            Some(3) => {
                let l = texte.chars().count() as u64;
                match (o["min_length"].as_u64(), o["max_length"].as_u64()) {
                    (Some(a), _) if l < a => Err(format!("{n} : au moins {a} caractères.")),
                    (_, Some(b)) if l > b => Err(format!("{n} : au plus {b} caractères.")),
                    _ => Ok(json!(texte)),
                }
            }
            Some(4) => {
                let v = s.parse::<i64>().map_err(|_| format!("{n} : nombre entier attendu."))?;
                hors(v as f64).map_or(Ok(json!(v)), Err)
            }
            Some(10) => {
                let v = s.replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite()).ok_or_else(|| format!("{n} : nombre attendu."))?;
                match hors(v) {
                    Some(e) => Err(e),
                    None => serde_json::Number::from_f64(v).map(Value::Number).ok_or_else(|| format!("{n} : nombre attendu.")),
                }
            }
            Some(5) => match s.to_lowercase().as_str() {
                "vrai" | "true" | "oui" => Ok(json!(true)),
                "faux" | "false" | "non" => Ok(json!(false)),
                _ => Err(format!("{n} : Vrai ou Faux attendu.")),
            },
            Some(6..=9) => s
                .parse::<u64>()
                .ok()
                .filter(|n| *n > 0)
                .map(|id| json!(id.to_string()))
                .ok_or_else(|| format!("Choisis une valeur proposée pour {n}.")),
            _ => Err(format!("{n} : type non pris en charge.")),
        }
    };
    if let Some(cs) = o["choices"].as_array().filter(|c| !c.is_empty()) {
        if let Some(c) = cs.iter().find(|c| nom(c).to_lowercase() == s.to_lowercase()) {
            return Ok(c["value"].clone());
        }
        let v = typee().map_err(|_| format!("Choisis une valeur proposée pour {n}."))?;
        return if cs.iter().any(|c| c["value"] == v) { Ok(v) } else { Err(format!("Choisis une valeur proposée pour {n}.")) };
    }
    typee()
}

/// Enveloppe les options feuilles dans le chemin de sous-commandes (groupe puis sous-commande).
pub(super) fn imbriquer(chemin: &[Value], mut donnees: Vec<Value>) -> Vec<Value> {
    for o in chemin.iter().rev() {
        donnees = vec![json!({"type":o["type"],"name":nom_api(o),"options":donnees})];
    }
    donnees
}

/// Une commande du popup (sous-commandes et groupes aplatis : « /commande groupe sous-commande »).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Entree {
    pub cmd: Value,
    pub chemin: Vec<Value>,
    pub nom: String,
}
impl Entree {
    fn cle(&self) -> String {
        format!("{}/{}", self.cmd["id"].as_str().unwrap_or(""), self.nom)
    }
}

pub(super) fn entrees(index: &Value, ctx: Option<&Contexte>) -> Vec<Entree> {
    let mut v = Vec::new();
    for cmd in index["application_commands"].as_array().map(Vec::as_slice).unwrap_or_default() {
        if cmd["type"] != 1 || ctx.is_some_and(|c| !utilisable(cmd, c)) {
            continue;
        }
        let base = nom(cmd).to_string();
        let branches: Vec<&Value> = options(cmd).iter().filter(|o| branche(o)).collect();
        if branches.is_empty() {
            v.push(Entree { cmd: cmd.clone(), chemin: vec![], nom: base.clone() });
        }
        for b in branches {
            if b["type"] == 2 {
                for sous in options(b).iter().filter(|o| o["type"] == 1) {
                    v.push(Entree { cmd: cmd.clone(), chemin: vec![b.clone(), sous.clone()], nom: format!("{base} {} {}", nom(b), nom(sous)) });
                }
            } else {
                v.push(Entree { cmd: cmd.clone(), chemin: vec![b.clone()], nom: format!("{base} {}", nom(b)) });
            }
        }
    }
    v
}

/// Groupe d'entrées sous un titre : une application, ou « Récentes ».
#[derive(Debug, PartialEq)]
pub(super) struct Section {
    pub app: Option<Value>,
    pub recentes: bool,
    pub entrees: Vec<Entree>,
}

/// Regroupe les commandes par application après filtre (préfixe avant sous-chaîne) ; sans filtre, les récentes d'abord.
pub(super) fn grouper(index: &Value, filtre: &str, recents: &[String], ctx: Option<&Contexte>) -> Vec<Section> {
    let filtre = filtre.trim().trim_start_matches('/').to_lowercase();
    let toutes = entrees(index, ctx);
    let score = |e: &Entree| -> Option<u8> {
        let n = e.nom.to_lowercase();
        if filtre.is_empty() || n.starts_with(&filtre) {
            Some(0)
        } else if n.contains(&filtre) {
            Some(1)
        } else {
            None
        }
    };
    let mut sections = Vec::new();
    if filtre.is_empty() {
        let r: Vec<Entree> = recents
            .iter()
            .filter_map(|k| toutes.iter().find(|e| &e.cle() == k).cloned())
            .take(5)
            .collect();
        if !r.is_empty() {
            sections.push(Section { app: None, recentes: true, entrees: r });
        }
    }
    let apps = index["applications"].as_array().map(Vec::as_slice).unwrap_or_default();
    let mut groupes: Vec<(u8, String, Section)> = Vec::new();
    for e in toutes {
        let Some(sc) = score(&e) else { continue };
        let aid = e.cmd["application_id"].clone();
        match groupes.iter_mut().find(|g| g.2.app.as_ref().map(|a| &a["id"]) == Some(&aid)) {
            Some(g) => {
                g.0 = g.0.min(sc);
                g.2.entrees.push(e);
            }
            None => {
                let app = apps.iter().find(|a| a["id"] == aid).cloned();
                let n = app.as_ref().map(|a| nom(a).to_lowercase()).unwrap_or_default();
                groupes.push((sc, n, Section { app, recentes: false, entrees: vec![e] }));
            }
        }
    }
    groupes.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    for (_, _, mut g) in groupes {
        g.entrees.sort_by_key(|e| (score(e), e.nom.to_lowercase()));
        sections.push(g);
    }
    sections
}

/// Place la commande en tête des récentes (sans doublon), 10 au plus.
pub(super) fn ajouter_recente(liste: &mut Vec<String>, cle: String) {
    liste.retain(|k| *k != cle);
    liste.insert(0, cle);
    liste.truncate(RECENTS_MAX);
}

/// Pièces jointes déclarées dans `data.attachments` : `id` = rang du fichier (référencé par la valeur de l'option).
/// Le dépôt (`uploaded_filename`) est ajouté par phx-core avant l'envoi.
pub(super) fn pieces_jointes(fichiers: &[(String, super::attach::Picked)]) -> Vec<Value> {
    fichiers.iter().enumerate().map(|(i, (_, f))| json!({"id":i.to_string(),"filename":f.name})).collect()
}

/// Hauteur maximale de la liste du popup : environ 40 % de l'écran (au moins 4 lignes), dans la place disponible (supposé : proche de l'officiel).
pub(super) fn hauteur_max_liste(ecran: f32, dispo: f32) -> f32 {
    (ecran * 0.40).max(4.0 * 46.0).min(dispo).max(46.0)
}

impl Slash {
    fn options(&self) -> &[Value] {
        self.chemin
            .last()
            .or(self.commande.as_ref())
            .map(options)
            .unwrap_or_default()
    }

    fn saisir(&mut self, texte: &str) -> bool {
        let Some(o) = self.active.clone() else { return true };
        if o["type"] == 11 {
            return true;
        }
        if texte.trim().is_empty() {
            self.valeurs.remove(nom(&o));
            return true;
        }
        match valider(&o, texte) {
            Ok(v) => {
                self.valeurs.insert(nom(&o).into(), v);
                true
            }
            Err(e) => {
                self.erreur = e;
                false
            }
        }
    }

    /// Options de l'interaction (imbriquées dans le chemin), ou le message d'erreur et l'option à renseigner.
    pub(super) fn construire(&self) -> Result<Vec<Value>, (String, Option<Value>)> {
        let mut donnees = Vec::new();
        for o in self.options() {
            if branche(o) {
                return Err(("Choisis une sous-commande.".into(), None));
            }
            let fichier = o["type"] == 11;
            if let Some(v) = self.valeurs.get(nom(o)) {
                // pièce jointe : la valeur est l'identifiant de la pièce jointe (rang dans `data.attachments`)
                let v = if fichier { json!(self.fichiers.iter().position(|(n, _)| n == nom(o)).unwrap_or(0).to_string()) } else { v.clone() };
                donnees.push(json!({"type":o["type"],"name":nom_api(o),"value":v}));
            } else if o["required"] == true {
                let msg = if fichier { format!("Joins un fichier pour {}.", nom(o)) } else { format!("Renseigne {}.", nom(o)) };
                return Err((msg, Some(o.clone())));
            }
        }
        Ok(imbriquer(&self.chemin, donnees))
    }

    /// Première option requise sans valeur (hors option donnée).
    fn requise_manquante(&self, sauf: Option<&Value>) -> Option<Value> {
        self.options()
            .iter()
            .find(|o| !branche(o) && o["required"] == true && !self.valeurs.contains_key(nom(o)) && sauf != Some(*o))
            .cloned()
    }

    fn nonce(&mut self) -> String {
        self.compteur += 1;
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
        Id::from_timestamp_ms(ms.max(DISCORD_EPOCH_MS), self.compteur).0.to_string()
    }
}

/// Une ligne du popup.
struct Ligne {
    label: String,
    desc: String,
    icone: Option<String>,
    action: Choix,
    section: bool,
}
impl Ligne {
    fn hauteur(&self) -> f32 {
        if self.section { 30.0 } else { 46.0 }
    }
    fn simple(label: String, desc: String, action: Choix) -> Self {
        Ligne { label, desc, icone: None, action, section: false }
    }
    fn section(label: &str, icone: Option<String>) -> Self {
        Ligne { label: label.into(), desc: String::new(), icone, action: Choix::Rien, section: true }
    }
}

const PASTILLE_H: f32 = 30.0;
const DELAI_AUTO: Duration = Duration::from_millis(250);

fn ms_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

impl App {
    pub(super) fn suggestions_slash(&self, guild: Option<Id>, genre: u64, filtre: &str, types: &[u8]) -> Vec<(String, Id)> {
        let mut suggestions = Vec::new();
        let filtre = filtre.trim().trim_start_matches(['@', '#']).to_lowercase();
        let mut ajouter = |nom: &str, id: Id| {
            if nom.to_lowercase().contains(&filtre) || id.0.to_string().starts_with(&filtre) {
                suggestions.push((nom.to_string(), id));
            }
        };
        let (users, salons, roles) = (matches!(genre, 6 | 9), genre == 7, matches!(genre, 8 | 9));
        if let Some(g) = guild.and_then(|id| self.store.guild(id)) {
            if users {
                for membre in &g.members {
                    if let Some(u) = &membre.user {
                        ajouter(membre.nick.as_deref().unwrap_or(u.display_name()), u.id);
                    }
                }
            }
            if salons {
                for ch in g.channels.iter().chain(&g.threads).filter(|c| types.is_empty() || types.contains(&u8::from(c.kind))) {
                    if let Some(nom) = &ch.name {
                        ajouter(nom, ch.id);
                    }
                }
            }
            if roles {
                for role in &g.roles {
                    ajouter(&role.name, role.id);
                }
            }
        } else if users {
            if let Some(ch) = self.chat.and_then(|id| self.store.channel(id)) {
                for u in &ch.recipients {
                    ajouter(u.display_name(), u.id);
                }
            }
            if let Some(u) = &self.store.me {
                ajouter(u.display_name(), u.id);
            }
        }
        suggestions.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        suggestions.dedup_by_key(|s| s.1);
        suggestions
    }

    fn guild_courante(&self) -> Option<Id> {
        self.chat.and_then(|ch| self.store.channel(ch)).and_then(|c| c.guild_id)
    }

    /// Nom affiché d'une valeur d'option (choix fixe, utilisateur, salon, rôle).
    fn libelle_valeur(&self, o: &Value, v: &Value) -> String {
        if let Some(c) = o["choices"].as_array().and_then(|cs| cs.iter().find(|c| c["value"] == *v)) {
            return nom(c).to_string();
        }
        match (o["type"].as_u64(), v.as_str().and_then(|s| s.parse::<u64>().ok())) {
            (Some(g @ 6..=9), Some(id)) => self
                .suggestions_slash(self.guild_courante(), g, "", &[])
                .into_iter()
                .find(|(_, i)| i.0 == id)
                .map(|(n, _)| if g == 7 { format!("#{n}") } else { format!("@{n}") })
                .unwrap_or_else(|| texte_valeur(v)),
            (Some(5), _) => if *v == json!(true) { "Vrai".into() } else { "Faux".into() },
            _ => texte_valeur(v),
        }
    }

    /// Valide le texte du champ actif (résout un nom d'utilisateur/salon/rôle en identifiant) ; faux si invalide.
    fn valider_actif(&mut self) -> bool {
        let Some(o) = self.slash.active.clone() else { return true };
        let t = self.composer.trim().to_string();
        if matches!(o["type"].as_u64(), Some(6..=9)) && !t.is_empty() && t.parse::<u64>().is_err() {
            let genre = o["type"].as_u64().unwrap_or(6);
            let bas = t.trim_start_matches(['@', '#']).to_lowercase();
            let s = self.suggestions_slash(self.guild_courante(), genre, &t, &[]);
            let choisi = s.iter().find(|(n, _)| n.to_lowercase() == bas).or(if s.len() == 1 { s.first() } else { None }).map(|(_, id)| id.0);
            return match choisi {
                Some(id) => self.slash.saisir(&id.to_string()),
                None => {
                    self.slash.erreur = format!("Choisis une valeur proposée pour {}.", nom(&o));
                    false
                }
            };
        }
        let texte = self.composer.clone();
        self.slash.saisir(&texte)
    }

    pub(super) fn indication_slash(&self) -> Option<String> {
        self.slash.commande.as_ref().map(|cmd| match &self.slash.active {
            Some(o) => format!("{}: {}", nom(o), type_libelle(o).to_lowercase()),
            None => format!("/{}", nom(cmd)),
        })
    }

    pub(super) fn fermer_slash(&mut self) {
        if self.slash.commande.is_some() || self.composer.starts_with('/') {
            self.composer.clear();
        }
        let (index, recents, modale, menu) = (std::mem::take(&mut self.slash.index), std::mem::take(&mut self.slash.recents), self.slash.modale.take(), self.slash.menu.take());
        self.slash = Slash { index, recents, modale, menu, ..Default::default() };
    }

    /// Active la première option requise manquante (jamais une facultative d'office).
    fn avancer_slash(&mut self) {
        if self.slash.active.is_none() {
            self.slash.active = self.slash.requise_manquante(None);
        }
        self.composer = self
            .slash
            .active
            .as_ref()
            .and_then(|o| self.slash.valeurs.get(nom(o)))
            .map(texte_valeur)
            .unwrap_or_default();
        self.slash.auto.clear();
        self.slash.auto_texte = None;
        self.focus = Focus::Composer;
        self.slash.sc = Scroll::default();
    }

    pub(super) fn choisir_slash(&mut self, choix: Choix) {
        self.slash.erreur.clear();
        match choix {
            Choix::Rien => return,
            Choix::Modale(a) => {
                self.modale_action(a);
                return;
            }
            Choix::Reessayer(guild) => {
                self.slash.index.remove(&guild);
                return;
            }
            Choix::Annuler => {
                self.fermer_slash();
                return;
            }
            Choix::Fichier(o) => {
                self.slash.active = Some(o.clone());
                self.slash.fichier_attendu = Some(nom(&o).to_string());
                self.attach.pick_request = Some(super::attach::PickKind::Files);
                return;
            }
            Choix::Commande(c) => {
                self.slash.commande = Some(c);
            }
            Choix::Entree(c, chemin) => {
                let e = Entree { nom: [nom(&c)].into_iter().chain(chemin.iter().map(nom)).collect::<Vec<_>>().join(" "), cmd: c.clone(), chemin: chemin.clone() };
                let cle = e.cle();
                let guild = self.guild_courante();
                ajouter_recente(self.slash.recents.entry(guild.unwrap_or(Id(0))).or_default(), cle);
                self.slash.commande = Some(c);
                self.slash.chemin = chemin;
            }
            Choix::Branche(o) => self.slash.chemin.push(o),
            Choix::Option(o) => {
                if !self.valider_actif() {
                    return;
                }
                self.slash.active = Some(o);
                self.avancer_slash();
                return;
            }
            Choix::Valeur(v) => {
                if let Some(o) = self.slash.active.take() {
                    self.slash.valeurs.insert(nom(&o).into(), v);
                }
            }
        }
        self.avancer_slash();
    }

    fn corps_interaction(&self, genre: u8, opts: Vec<Value>, nonce: &str) -> Option<Value> {
        let pieces = pieces_jointes(&self.slash.fichiers);
        let c = self.slash.commande.as_ref()?;
        let ch = self.chat?;
        let guild = self.store.channel(ch).and_then(|c| c.guild_id);
        Some(json!({"type":genre,"application_id":c["application_id"],"channel_id":ch,"guild_id":guild,
            "session_id":self.store.session_id,"nonce":nonce,"data":{"version":c["version"],"id":c["id"],"name":nom_api(c),
            "type":1,"options":opts,"application_command":c,"attachments":pieces}}))
    }

    /// Demande des suggestions d'autocomplétion (interaction type 4) pour l'option active ; réponse par la gateway.
    fn demander_autocompletion(&mut self) {
        let Some(o) = self.slash.active.clone().filter(|o| o["autocomplete"] == true) else { return };
        if self.cfg.read_only || self.store.session_id.is_empty() {
            return;
        }
        let texte = self.composer.clone();
        if self.slash.auto_texte.as_deref() == Some(texte.as_str()) || self.slash.auto_t.is_some_and(|t| t.elapsed() < DELAI_AUTO) {
            return;
        }
        let mut donnees: Vec<Value> = self
            .slash
            .options()
            .iter()
            .filter(|x| nom(x) != nom(&o))
            .filter_map(|x| self.slash.valeurs.get(nom(x)).map(|v| json!({"type":x["type"],"name":nom_api(x),"value":v})))
            .collect();
        donnees.push(json!({"type":o["type"],"name":nom_api(&o),"value":texte,"focused":true}));
        let nonce = self.slash.nonce();
        let opts = imbriquer(&self.slash.chemin, donnees);
        if let Some(body) = self.corps_interaction(4, opts, &nonce) {
            self.slash.auto_nonce = nonce;
            self.slash.auto_texte = Some(texte);
            self.slash.auto_t = Some(Instant::now());
            self.cmd(Command::CommandeSlash { body });
        }
    }

    pub(super) fn envoyer_slash(&mut self) -> bool {
        let Some(c) = self.slash.commande.clone() else {
            return self.composer.starts_with('/')
                && self
                    .chat
                    .is_some_and(|ch| self.compose_bar_h(ch) == 0.0 && !self.attach_has_files(ch));
        };
        if !self.valider_actif() {
            return true;
        }
        let donnees = match self.slash.construire() {
            Ok(d) => d,
            Err((msg, option)) => {
                self.slash.erreur = msg;
                if let Some(o) = option {
                    self.slash.active = Some(o);
                    let e = std::mem::take(&mut self.slash.erreur);
                    self.avancer_slash();
                    self.slash.erreur = e;
                }
                return true;
            }
        };
        let Some(ch) = self.chat else { return true };
        if self.cfg.read_only {
            self.slash.erreur = "Mode lecture seule.".into();
            return true;
        }
        if self.store.session_id.is_empty() {
            self.slash.erreur = "Connexion en cours…".into();
            return true;
        }
        let nonce = self.slash.nonce();
        let Some(body) = self.corps_interaction(2, donnees, &nonce) else { return true };
        let guild = self.store.channel(ch).and_then(|c| c.guild_id);
        let app_nom = self
            .slash
            .index
            .get(&guild)
            .and_then(|i| i["applications"].as_array())
            .and_then(|a| a.iter().find(|a| a["id"] == c["application_id"]))
            .map(|a| nom(a).to_string())
            .unwrap_or_default();
        let libelle = [nom(&c)].into_iter().chain(self.slash.chemin.iter().map(nom)).collect::<Vec<_>>().join(" ");
        self.store.interaction_envoyee(phx_core::interactions::InteractionEnCours {
            nonce,
            channel: ch,
            app_nom,
            libelle: format!("/{libelle}"),
            envoye_ms: ms_now(),
            ..Default::default()
        });
        let files: Vec<_> = self.slash.fichiers.iter().map(|(_, f)| (f.name.clone(), f.mime.clone(), f.bytes.clone())).collect();
        if files.is_empty() {
            self.cmd(Command::CommandeSlash { body });
        } else {
            // même flux que les pièces jointes des messages : dépôt préalable puis `uploaded_filename`
            self.cmd(Command::CommandeSlashFichiers { body, channel: ch, files });
        }
        self.fermer_slash();
        true
    }

    /// Ligne d'état au-dessus du compositeur : « <App> réfléchit… » ou « L'application n'a pas répondu ».
    /// Renvoie la hauteur occupée.
    pub(super) fn dessiner_interactions(&mut self, c: &Canvas, ch: Id, bas: f32) -> f32 {
        self.store.interactions_expirees(ms_now());
        let en_cours: Vec<_> = self.store.interactions.iter().filter(|i| i.channel == ch).cloned().collect();
        let mut y = bas;
        let n = en_cours.len().min(2) as f32;
        if n > 0.0 { ui::fill(c, Rect::from_xywh(0.0, bas - 22.0 * n, self.w, 22.0 * n), self.theme.c("chat-background")); }
        for i in en_cours.iter().rev().take(2) {
            y -= 22.0;
            match &i.echec {
                None => {
                    let t = (self.t0.elapsed().as_millis() / 300) as usize;
                    for k in 0..3 {
                        let a = if k == t % 3 { 1.0 } else { 0.4 };
                        ui::circle(c, 22.0 + k as f32 * 7.0, y + 10.0, 2.5, ui::alpha(self.theme.c("text-default"), a));
                    }
                    let app = if i.app_nom.is_empty() { "L'application".to_string() } else { i.app_nom.clone() };
                    ui::label_vc(c, &self.text, &format!("{app} réfléchit… ({})", i.libelle), 48.0, y, 20.0, self.st(12.0, 500, "text-default"), self.w - 64.0);
                }
                Some(e) => {
                    // rond rouge portant un « ! », puis le message en rouge
                    let rouge = self.theme.c("text-feedback-critical");
                    ui::circle(c, 32.0, y + 10.0, 8.0, rouge);
                    ui::label_centered(c, &self.text, "!", Rect::from_xywh(24.0, y + 2.0, 16.0, 16.0), Style::new(12.0, 800, Color::WHITE), Some(1));
                    let st = self.st(13.0, 600, "text-feedback-critical");
                    let w = ui::label_vc(c, &self.text, e, 48.0, y, 20.0, st, self.w - 130.0);
                    let r = Rect::from_xywh(48.0 + w + 8.0, y, 110.0, 20.0);
                    ui::label_vc(c, &self.text, "Ignorer", r.left, y, 20.0, self.st(12.0, 600, "text-link"), 100.0);
                    self.hits.push((r, Action::IgnorerInteraction(i.nonce.clone())));
                }
            }
        }
        bas - y
    }

    /// Pastilles : commande, puis options requises, renseignées ou actives (nom: valeur).
    fn pastilles(&self) -> Vec<(String, bool, Choix)> {
        let Some(cmd) = &self.slash.commande else { return vec![] };
        let mut v = vec![(
            [format!("/{}", nom(cmd))].into_iter().chain(self.slash.chemin.iter().map(|o| nom(o).to_string())).collect::<Vec<_>>().join(" "),
            false,
            Choix::Rien,
        )];
        let actif = self.slash.active.as_ref().map(nom);
        for o in self.slash.options().iter().filter(|o| !branche(o)) {
            let valeur = self.slash.valeurs.get(nom(o)).map(|x| self.libelle_valeur(o, x));
            if o["required"] == true || valeur.is_some() || actif == Some(nom(o)) {
                let est_actif = actif == Some(nom(o));
                if o["type"] == 11 {
                    v.push((format!("{}: {}", nom(o), valeur.unwrap_or_default()), est_actif, Choix::Fichier(o.clone())));
                    continue;
                }
                let texte = if est_actif && !self.composer.is_empty() { self.composer.clone() } else { valeur.unwrap_or_default() };
                v.push((format!("{}: {texte}", nom(o)), est_actif, Choix::Option(o.clone())));
            }
        }
        v
    }

    pub(super) fn dessiner_slash(&mut self, c: &Canvas, guild: Option<Id>, bas: f32) {
        // réponse d'autocomplétion reçue pour la dernière requête
        if self.store.autocompletion.as_ref().is_some_and(|a| a.0 == self.slash.auto_nonce) {
            if let Some((_, choix)) = self.store.autocompletion.take() {
                self.slash.auto = choix;
            }
        }
        if self.slash.commande.is_some() {
            self.demander_autocompletion();
        }
        let mut lignes: Vec<Ligne> = Vec::new();
        let mut titre = String::new();
        let mut pastilles = Vec::new();
        let mut indication = String::new();
        let mut description = String::new();
        if let Some(cmd) = self.slash.commande.clone() {
            pastilles = self.pastilles();
            let actif = self.slash.active.clone();
            if let Some(o) = &actif {
                let mut parts = vec![if o["required"] == true { "Obligatoire".to_string() } else { "Facultatif".to_string() }, type_libelle(o).to_string()];
                let k = contraintes(o);
                if !k.is_empty() {
                    parts.push(k);
                }
                indication = parts.join("  ·  ");
                description = o["description"].as_str().unwrap_or("").to_string();
                let filtre = self.composer.clone();
                if o["autocomplete"] == true {
                    for ch in &self.slash.auto {
                        lignes.push(Ligne::simple(nom(ch).to_string(), String::new(), Choix::Valeur(ch["value"].clone())));
                    }
                } else if let Some(cs) = o["choices"].as_array() {
                    let f = filtre.to_lowercase();
                    for v in cs.iter().filter(|v| nom(v).to_lowercase().contains(&f)) {
                        lignes.push(Ligne::simple(nom(v).into(), String::new(), Choix::Valeur(v["value"].clone())));
                    }
                } else if let Some(genre @ 6..=9) = o["type"].as_u64() {
                    for (n, id) in self.suggestions_slash(guild, genre, &filtre, &[]) {
                        lignes.push(Ligne::simple(n, id.0.to_string(), Choix::Valeur(json!(id.0.to_string()))));
                    }
                } else if o["type"] == 5 {
                    for (s, v) in [("Vrai", true), ("Faux", false)] {
                        lignes.push(Ligne::simple(s.into(), String::new(), Choix::Valeur(json!(v))));
                    }
                } else if o["type"] == 11 {
                    lignes.push(Ligne::simple("Choisir un fichier".into(), "Ouvre le sélecteur de fichiers".into(), Choix::Fichier(o.clone())));
                }
            }
            // sous-commandes à choisir
            for o in self.slash.options().iter().filter(|o| branche(o)) {
                lignes.push(Ligne::simple(nom(o).into(), o["description"].as_str().unwrap_or("").into(), Choix::Branche(o.clone())));
            }
            // facultatives : proposées une fois les requises renseignées
            if self.slash.requise_manquante(actif.as_ref()).is_none() {
                let libres: Vec<Value> = self
                    .slash
                    .options()
                    .iter()
                    .filter(|o| !branche(o) && o["required"] != true && !self.slash.valeurs.contains_key(nom(o)) && Some(*o) != actif.as_ref())
                    .cloned()
                    .collect();
                if !libres.is_empty() {
                    lignes.push(Ligne::section("Options facultatives", None));
                    for o in libres {
                        lignes.push(Ligne::simple(nom(&o).into(), o["description"].as_str().unwrap_or("").into(), Choix::Option(o)));
                    }
                }
            }
            if self.slash.options().is_empty() {
                titre = format!("/{}  ·  Entrée pour envoyer", nom(&cmd));
            }
        } else if let Some(filtre) = self.composer.strip_prefix('/') {
            let filtre = filtre.to_lowercase();
            if filtre != self.slash.filtre {
                self.slash.sc = Scroll::default();
                self.slash.filtre = filtre.clone();
            }
            if !self.slash.index.contains_key(&guild) {
                self.slash.index.insert(guild, Value::Null);
                self.cmd(Command::IndexCommandes { guild });
            }
            let index = self.slash.index[&guild].clone();
            if index["application_commands"].is_array() {
                let ctx = self.contexte_slash();
                let recents = self.slash.recents.get(&guild.unwrap_or(Id(0))).cloned().unwrap_or_default();
                for section in grouper(&index, &filtre, &recents, ctx.as_ref()) {
                    let (n, icone) = match &section.app {
                        _ if section.recentes => ("Récentes".to_string(), None),
                        Some(a) => (
                            nom(a).to_string(),
                            a["icon"].as_str().map(|ic| format!("{}/app-icons/{}/{}.png", self.cfg.cdn, a["id"].as_str().unwrap_or(""), ic)),
                        ),
                        None => ("Application".to_string(), None),
                    };
                    lignes.push(Ligne::section(&n, icone));
                    for e in section.entrees {
                        let desc = e.chemin.last().unwrap_or(&e.cmd)["description"].as_str().unwrap_or("").to_string();
                        let app = if section.recentes {
                            index["applications"].as_array().and_then(|a| a.iter().find(|a| a["id"] == e.cmd["application_id"])).map(|a| format!("{}  ·  ", nom(a))).unwrap_or_default()
                        } else {
                            String::new()
                        };
                        lignes.push(Ligne::simple(format!("/{}", e.nom), format!("{app}{desc}"), Choix::Entree(e.cmd, e.chemin)));
                    }
                }
                if lignes.is_empty() {
                    titre = "Aucune commande".into();
                }
            } else if index == Value::Bool(false) {
                lignes.push(Ligne::simple("Réessayer".into(), "Catalogue indisponible".into(), Choix::Reessayer(guild)));
            } else {
                titre = "Chargement des commandes…".into();
            }
        } else {
            return;
        }

        // pastilles : disposition en lignes (3 au plus)
        let lw = self.w - 20.0 - 24.0;
        let mut placees: Vec<(Rect, usize)> = Vec::new();
        let (mut px, mut py) = (0.0f32, 0.0f32);
        for (i, (l, _, _)) in pastilles.iter().enumerate() {
            let (tw, _) = ui::measure(&self.text, l, self.st(13.0, 600, "text-strong"));
            let pw = (tw + 30.0 + if matches!(pastilles[i].2, Choix::Fichier(_)) { 24.0 } else { 0.0 }).min(lw);
            if px > 0.0 && px + pw > lw {
                px = 0.0;
                py += PASTILLE_H + 6.0;
            }
            if py > 2.0 * (PASTILLE_H + 6.0) {
                break;
            }
            placees.push((Rect::from_xywh(px, py, pw, PASTILLE_H), i));
            px += pw + 6.0;
        }
        let pastilles_h = if placees.is_empty() { 0.0 } else { py + PASTILLE_H + 10.0 };
        let desc_h = if description.is_empty() { 0.0 } else { 22.0 };
        let indic_h = if indication.is_empty() { 0.0 } else { 24.0 + desc_h };
        let erreur = self.slash.erreur.clone();
        let err_h = if erreur.is_empty() { 0.0 } else { 24.0 };
        let titre_h = if titre.is_empty() && pastilles.is_empty() { 0.0 } else { 34.0 };

        let h_total: f32 = lignes.iter().map(Ligne::hauteur).sum();
        let dispo = (bas - self.inset_top - 100.0 - pastilles_h - titre_h - indic_h - err_h).max(46.0);
        let liste_h = h_total.min(hauteur_max_liste(self.h, dispo));
        self.slash.sc.max = (h_total - liste_h).max(0.0);
        let total = titre_h + pastilles_h + indic_h + err_h + liste_h;
        let mut y = bas - total;
        let r = Rect::from_xywh(10.0, y, self.w - 20.0, bas - y);
        self.slash.zone = Some(r);
        ui::rrect(c, r, 12.0, self.theme.c("background-surface-higher"));
        if titre_h > 0.0 {
            if !titre.is_empty() {
                ui::label_vc(c, &self.text, &titre, 22.0, y, 34.0, self.st(15.0, 600, "text-strong"), self.w - 70.0);
            } else {
                ui::label_vc(c, &self.text, "Commande", 22.0, y, 34.0, self.st(13.0, 700, "text-muted"), self.w - 70.0);
            }
            ui::label_vc(c, &self.text, "×", self.w - 40.0, y, 34.0, self.st(20.0, 600, "text-default"), 28.0);
            self.hits.push((Rect::from_xywh(self.w - 55.0, y, 45.0, 34.0), Action::Slash(Choix::Annuler)));
            y += titre_h;
        }
        let accent = medias::accent(self);
        for (rect, i) in &placees {
            let (label, actif, action) = &pastilles[*i];
            let rr = rect.with_offset((22.0, y));
            let premiere = *i == 0;
            let fond = if premiere { ui::alpha(accent, 0.22) } else if *actif { ui::alpha(accent, 0.16) } else { self.theme.c("background-mod-subtle") };
            ui::rrect(c, rr, PASTILLE_H / 2.0, fond);
            if *actif {
                ui::stroke_rrect(c, rr.with_inset((0.75, 0.75)), PASTILLE_H / 2.0 - 0.75, 1.5, accent);
            }
            if matches!(action, Choix::Fichier(_)) {
                self.icons.draw(c, "AttachmentIcon", rr.right - 26.0, rr.top + 5.0, 20.0, self.theme.c("icon-default"));
            }
            let tok = if premiere || *actif { "text-strong" } else { "text-default" };
            ui::label_vc(c, &self.text, label, rr.left + 11.0, rr.top, PASTILLE_H, self.st(13.0, 600, tok), rr.width() - 14.0);
            if !matches!(action, Choix::Rien) {
                self.hits.push((rr, Action::Slash(action.clone())));
            }
        }
        y += pastilles_h;
        if indic_h > 0.0 {
            ui::label_vc(c, &self.text, &indication, 22.0, y, 24.0, self.st(12.0, 600, "text-muted"), self.w - 54.0);
            if desc_h > 0.0 {
                ui::label_vc(c, &self.text, &description, 22.0, y + 22.0, desc_h, self.st(12.0, 400, "text-muted"), self.w - 54.0);
            }
            y += indic_h;
        }
        if err_h > 0.0 {
            ui::label_vc(c, &self.text, &erreur, 22.0, y, err_h, self.st(13.0, 600, "text-feedback-critical"), self.w - 54.0);
            y += err_h;
        }
        let haut = y;
        let zone_liste = Rect::from_xywh(0.0, haut, self.w, liste_h);
        let off = self.slash.sc.offset;
        c.save();
        c.clip_rect(zone_liste, None, true);
        y = haut - off;
        for l in lignes {
            let hl = l.hauteur();
            if y + hl < haut || y > haut + liste_h {
                y += hl;
                continue;
            }
            if l.section {
                let mut x = 22.0;
                if let Some(img) = l.icone.as_deref().and_then(|u| self.image(u)) {
                    ui::image_rrect(c, &img, Rect::from_xywh(x, y + 4.0, 22.0, 22.0), 6.0);
                    x += 28.0;
                }
                ui::label_vc(c, &self.text, &l.label, x, y, 30.0, self.st(13.0, 700, "text-muted"), self.w - x - 30.0);
                y += hl;
                continue;
            }
            let r = Rect::from_xywh(16.0, y, self.w - 32.0, 44.0);
            ui::rrect(c, r, 10.0, self.theme.c("background-mod-subtle"));
            let x = 26.0;
            if l.desc.is_empty() {
                ui::label_vc(c, &self.text, &l.label, x, y, 44.0, self.st(15.0, 600, "text-strong"), r.right - x - 6.0);
            } else {
                ui::label_vc(c, &self.text, &l.label, x, y, 23.0, self.st(15.0, 600, "text-strong"), r.right - x - 6.0);
                ui::label_vc(c, &self.text, &l.desc, x, y + 22.0, 20.0, self.st(13.0, 400, "text-muted"), r.right - x - 6.0);
            }
            if !matches!(l.action, Choix::Rien) {
                let v = Rect::new(r.left, r.top.max(zone_liste.top), r.right, r.bottom.min(zone_liste.bottom));
                if v.height() > 0.0 {
                    self.hits.push((v, Action::Slash(l.action)));
                }
            }
            y += hl;
        }
        c.restore();
    }

    /// Contexte d'utilisation des commandes (serveur ou MP, mes permissions) pour masquer les commandes inutilisables.
    pub(super) fn contexte_slash(&self) -> Option<Contexte> {
        let ch = self.store.channel(self.chat?)?;
        Some(Contexte {
            guilde: ch.guild_id.is_some(),
            interlocuteur: if ch.kind == ChannelType::Dm { ch.recipients.first().map(|u| u.id.0) } else { None },
            perms: ch.guild_id.and_then(|g| self.store.permissions_serveur(g)),
            nsfw: ch.nsfw,
        })
    }

    /// Fichier choisi dans le sélecteur système pour une option de type 11 ; vrai si consommé.
    pub(super) fn slash_fichier_choisi(&mut self, files: &[super::attach::Picked]) -> bool {
        let Some(n) = self.slash.fichier_attendu.take() else { return false };
        let Some(f) = files.first() else { return true };
        if self.slash.commande.is_none() {
            return true;
        }
        self.slash.fichiers.retain(|(o, _)| *o != n);
        self.slash.fichiers.push((n.clone(), f.clone()));
        self.slash.valeurs.insert(n, json!(f.name));
        self.slash.active = None;
        self.avancer_slash();
        true
    }

    /// Gestes sur le popup « / » ou la feuille d'un menu : défilement avec inertie, appui sur une ligne.
    pub(crate) fn slash_input(&mut self, i: Input) -> bool {
        let menu = self.slash.menu.is_some();
        if self.slash.modale.is_some() && !menu {
            return false;
        }
        if !menu && !(self.slash.commande.is_some() || self.composer.starts_with('/')) {
            return false;
        }
        let Some(zone) = self.slash.zone else { return false };
        match i {
            Input::Down { x, y } if x >= zone.left && x < zone.right && y >= zone.top && y < zone.bottom => {
                self.slash.sc.dragging = true;
                self.slash.sc.vel = 0.0;
                self.slash.doigt = Some(Doigt { y, sy: y, sx: x, moved: false, menu, samples: vec![(y, Instant::now())] });
            }
            Input::Move { x, y } => {
                let Some(d) = self.slash.doigt.as_mut() else { return false };
                if !d.moved && ((x - d.sx).abs() > 8.0 || (y - d.sy).abs() > 8.0) {
                    d.moved = true;
                }
                let dy = y - d.y;
                d.y = y;
                d.samples.push((y, Instant::now()));
                if d.samples.len() > 6 {
                    d.samples.remove(0);
                }
                if d.moved {
                    self.slash.sc.drag(-dy);
                }
            }
            Input::Up { x, y } => {
                let Some(d) = self.slash.doigt.take() else { return false };
                self.slash.sc.dragging = false;
                if d.moved {
                    let vel = if d.samples.len() >= 2 {
                        let (a, b) = (d.samples[0], *d.samples.last().unwrap());
                        (b.0 - a.0) / b.1.duration_since(a.1).as_secs_f32().max(0.008)
                    } else {
                        0.0
                    };
                    self.slash.sc.vel = -vel.clamp(-8000.0, 8000.0);
                } else if let Some(a) = self.hits.iter().rev().find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|(_, a)| a.clone()) {
                    self.act(a);
                }
            }
            Input::Cancel if self.slash.doigt.is_some() => {
                self.slash.doigt = None;
                self.slash.sc.dragging = false;
            }
            Input::Wheel { dy } => {
                let s = &mut self.slash.sc;
                s.offset = (s.offset + dy).clamp(0.0, s.max.max(0.0));
            }
            _ => return false,
        }
        true
    }

    /// Mode test : `slash:<commande [sous-commande]>` (choisit la commande), `slash:valeur:<texte>`, `slash:option:<nom>`, `slash:envoyer`.
    pub fn slash_test_step(&mut self, s: &str) -> bool {
        let Some(r) = s.strip_prefix("slash:") else { return false };
        let guild = self.guild_courante();
        if let Some(t) = r.strip_prefix("valeur:") {
            self.composer = t.to_string();
            if self.valider_actif() {
                self.slash.active = None;
                self.avancer_slash();
            }
        } else if let Some(n) = r.strip_prefix("option:") {
            let o = self.slash.options().iter().find(|o| nom(o) == n).cloned();
            if let Some(o) = o {
                self.choisir_slash(Choix::Option(o));
            }
        } else if r == "envoyer" {
            self.envoyer_slash();
        } else if let Some(i) = self.slash.index.get(&guild) {
            if let Some(e) = entrees(i, None).into_iter().find(|e| e.nom == r) {
                self.choisir_slash(Choix::Entree(e.cmd, e.chemin));
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index() -> Value {
        json!({"applications":[{"id":"1","name":"Zèbre"},{"id":"2","name":"Atlas"}],
        "application_commands":[
            {"id":"10","application_id":"1","type":1,"name":"ping","description":"p"},
            {"id":"11","application_id":"2","type":1,"name":"aide","description":"a"},
            {"id":"12","application_id":"2","type":1,"name":"outil","description":"o","options":[
                {"type":1,"name":"liste","description":"l"},
                {"type":2,"name":"groupe","description":"g","options":[{"type":1,"name":"ajouter","description":"x"}]}]},
            {"id":"13","application_id":"1","type":2,"name":"menu","description":"utilisateur"}]})
    }

    #[test]
    fn valeurs_typees_et_effacement() {
        let mut slash = Slash::default();
        for (genre, texte, attendu) in [
            (3, "012", json!("012")),
            (4, "-12", json!(-12)),
            (5, "faux", json!(false)),
            (6, "9007199254740993", json!("9007199254740993")),
            (7, "72", json!("72")),
            (8, "84", json!("84")),
            (9, "85", json!("85")),
            (10, "1.25", json!(1.25)),
        ] {
            slash.active = Some(json!({"type":genre,"name":"option"}));
            assert!(slash.saisir(texte));
            assert_eq!(slash.valeurs["option"], attendu);
            assert!(slash.saisir(""));
            assert!(slash.valeurs.is_empty());
        }
        slash.active =
            Some(json!({"type":3,"name":"langue","choices":[{"name":"Français","value":"fr"}]}));
        assert!(!slash.saisir("Anglais"));
        assert!(slash.saisir("fr"));
        assert!(slash.saisir("français"));
        assert_eq!(slash.valeurs["langue"], json!("fr"));
    }

    #[test]
    fn bornes_et_longueurs() {
        let n = json!({"type":4,"name":"n","min_value":1,"max_value":10});
        assert_eq!(valider(&n, "5"), Ok(json!(5)));
        assert!(valider(&n, "0").is_err() && valider(&n, "11").is_err() && valider(&n, "x").is_err() && valider(&n, "1.5").is_err());
        let f = json!({"type":10,"name":"f","min_value":0.5});
        assert_eq!(valider(&f, "0,75"), Ok(json!(0.75)));
        assert!(valider(&f, "0.1").is_err());
        let t = json!({"type":3,"name":"t","min_length":2,"max_length":4});
        assert!(valider(&t, "a").is_err() && valider(&t, "abcde").is_err());
        assert_eq!(valider(&t, " ab"), Ok(json!(" ab")));
        let b = json!({"type":5,"name":"b"});
        assert_eq!((valider(&b, "Vrai"), valider(&b, "non")), (Ok(json!(true)), Ok(json!(false))));
        assert!(valider(&b, "peut-être").is_err());
        let c = json!({"type":4,"name":"c","choices":[{"name":"Un","value":1},{"name":"Deux","value":2}]});
        assert_eq!((valider(&c, "deux"), valider(&c, "1")), (Ok(json!(2)), Ok(json!(1))));
        assert!(valider(&c, "3").is_err());
        assert_eq!(contraintes(&n), "entre 1 et 10");
        assert_eq!(contraintes(&t), "entre 2 et 4 caractères");
    }

    #[test]
    fn construction_requises_facultatives_et_chemin() {
        let mut s = Slash::default();
        let cmd = json!({"name":"outil","options":[{"type":1,"name":"groupe","options":[
            {"type":3,"name":"texte","required":true},{"type":4,"name":"nb"},{"type":11,"name":"fichier"}]}]});
        s.commande = Some(cmd.clone());
        assert_eq!(s.construire().unwrap_err().0, "Choisis une sous-commande.");
        s.chemin = vec![options(&cmd)[0].clone()];
        let (msg, opt) = s.construire().unwrap_err();
        assert_eq!((msg.as_str(), opt.map(|o| o["name"].clone())), ("Renseigne texte.", Some(json!("texte"))));
        s.valeurs.insert("texte".into(), json!("salut"));
        let o = s.construire().unwrap();
        assert_eq!(o, vec![json!({"type":1,"name":"groupe","options":[{"type":3,"name":"texte","value":"salut"}]})]);
        s.valeurs.insert("nb".into(), json!(3));
        assert_eq!(s.construire().unwrap()[0]["options"][0]["options"].as_array().map(Vec::len), None);
        assert_eq!(s.construire().unwrap()[0]["options"].as_array().map(Vec::len), Some(2));
        assert_eq!(s.requise_manquante(None), None);
    }

    #[test]
    fn popup_groupe_par_application_et_filtre() {
        let s = grouper(&index(), "", &[], None);
        let noms: Vec<_> = s.iter().map(|g| g.app.as_ref().map(|a| a["name"].as_str().unwrap().to_string())).collect();
        assert_eq!(noms, vec![Some("Atlas".to_string()), Some("Zèbre".to_string())]);
        // sous-commandes et groupes aplatis, commandes de menu (type 2) ignorées
        let atlas: Vec<_> = s[0].entrees.iter().map(|e| e.nom.as_str()).collect();
        assert_eq!(atlas, vec!["aide", "outil groupe ajouter", "outil liste"]);
        assert_eq!(s[1].entrees.len(), 1);
        // filtre : préfixe avant sous-chaîne, groupes sans résultat écartés
        let f = grouper(&index(), "/li", &[], None);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].entrees[0].nom, "outil liste");
        assert!(grouper(&index(), "zzz", &[], None).is_empty());
        let f = grouper(&index(), "a", &[], None);
        assert_eq!(f[0].entrees[0].nom, "aide");
    }

    #[test]
    fn recentes_en_tete_sans_filtre() {
        let recents = vec!["10/ping".to_string(), "absente".to_string()];
        let s = grouper(&index(), "", &recents, None);
        assert!(s[0].recentes && s[0].entrees.len() == 1 && s[0].entrees[0].nom == "ping");
        assert_eq!(s.len(), 3);
        assert!(grouper(&index(), "p", &recents, None).iter().all(|g| !g.recentes));
    }

    #[test]
    fn hauteur_du_popup_bornee() {
        assert_eq!(hauteur_max_liste(700.0, 1000.0), 280.0);
        assert_eq!(hauteur_max_liste(700.0, 120.0), 120.0);
        assert_eq!(hauteur_max_liste(300.0, 1000.0), 184.0);
        assert_eq!(hauteur_max_liste(700.0, 10.0), 46.0);
    }

    #[test]
    fn recentes_dix_au_plus_sans_doublon() {
        let mut l = vec![];
        for i in 0..14 { ajouter_recente(&mut l, format!("c{i}")); }
        ajouter_recente(&mut l, "c7".into());
        assert_eq!(l.len(), RECENTS_MAX);
        assert_eq!(l[0], "c7");
        assert_eq!(l.iter().filter(|k| *k == "c7").count(), 1);
    }

    #[test]
    fn filtre_contexte_et_permissions() {
        let guilde = |perms| Contexte { guilde: true, perms, ..Default::default() };
        let mp = Contexte { guilde: false, interlocuteur: Some(1), ..Default::default() };
        let libre = json!({"application_id":"1"});
        assert!(utilisable(&libre, &guilde(Some(0))) && utilisable(&libre, &mp));
        // permissions requises : MANAGE_GUILD (1<<5)
        let modo = json!({"default_member_permissions":"32"});
        assert!(!utilisable(&modo, &guilde(Some(1 << 10))));
        assert!(utilisable(&modo, &guilde(Some(32 | 1))));
        assert!(utilisable(&modo, &guilde(Some(u64::MAX))));
        assert!(utilisable(&modo, &guilde(None)), "permissions inconnues : on ne masque rien");
        // « 0 » : administrateurs seulement
        let admin = json!({"default_member_permissions":"0"});
        assert!(!utilisable(&admin, &guilde(Some(32))) && utilisable(&admin, &guilde(Some(ADMINISTRATEUR))));
        // contextes : serveur (0), MP avec le bot (1), autres conversations privées (2)
        let seul_mp = json!({"application_id":"1","contexts":[1]});
        assert!(!utilisable(&seul_mp, &guilde(None)) && utilisable(&seul_mp, &mp));
        let autre = Contexte { guilde: false, interlocuteur: Some(2), ..Default::default() };
        assert!(!utilisable(&seul_mp, &autre));
        assert!(!utilisable(&json!({"dm_permission":false}), &mp));
        // installée sur le serveur seulement : pas dans les MP d'un autre bot
        assert!(!utilisable(&json!({"application_id":"1","integration_types":[0]}), &autre));
        assert!(utilisable(&json!({"application_id":"1","integration_types":[0,1]}), &autre));
        assert!(!utilisable(&json!({"nsfw":true}), &guilde(None)));
        // le popup masque ce qu'on ne peut pas utiliser
        let idx = json!({"applications":[{"id":"1","name":"A"}],"application_commands":[
            {"id":"1","application_id":"1","type":1,"name":"ban","description":"","default_member_permissions":"4"},
            {"id":"2","application_id":"1","type":1,"name":"aide","description":""}]});
        let g = grouper(&idx, "", &[], Some(&guilde(Some(0))));
        assert_eq!(g[0].entrees.iter().map(|e| e.nom.as_str()).collect::<Vec<_>>(), vec!["aide"]);
        assert_eq!(grouper(&idx, "", &[], None)[0].entrees.len(), 2);
    }

    #[test]
    fn fichier_option_et_pieces_jointes() {
        let mut s = Slash::default();
        let cmd = json!({"name":"envoi","options":[{"type":11,"name":"image","required":true},{"type":3,"name":"note"}]});
        s.commande = Some(cmd);
        let (msg, opt) = s.construire().unwrap_err();
        assert_eq!((msg.as_str(), opt.map(|o| o["type"].clone())), ("Joins un fichier pour image.", Some(json!(11))));
        s.fichiers.push(("image".into(), super::super::attach::Picked { name: "a.png".into(), mime: "image/png".into(), bytes: vec![1, 2] }));
        s.valeurs.insert("image".into(), json!("a.png"));
        assert_eq!(s.construire().unwrap(), vec![json!({"type":11,"name":"image","value":"0"})]);
        assert_eq!(pieces_jointes(&s.fichiers), vec![json!({"id":"0","filename":"a.png"})]);
        // la saisie de texte ne touche pas une option fichier
        s.active = s.options().first().cloned();
        assert!(s.saisir("n'importe quoi") && s.valeurs["image"] == json!("a.png"));
    }

    #[test]
    fn recentes_persistees_dans_les_preferences() {
        let mut a = App::new(phx_core::Config::local("x"), "midnight");
        let mut l = vec![];
        for i in 0..12 { ajouter_recente(&mut l, format!("c{i}")); }
        a.slash.recents.insert(Id(7), l);
        a.slash.recents.insert(Id(0), vec!["m/ping".into()]);
        let json = serde_json::to_string(&a.prefs()).unwrap();
        let p: super::settings::Prefs = serde_json::from_str(&json).unwrap();
        let mut b = App::new(phx_core::Config::local("x"), "midnight");
        b.apply_prefs(&p);
        assert_eq!(b.slash.recents[&Id(7)].len(), RECENTS_MAX);
        assert_eq!(b.slash.recents[&Id(7)][0], "c11");
        assert_eq!(b.slash.recents[&Id(0)], vec!["m/ping".to_string()]);
        // ancien cache sans le champ : valeurs par défaut
        let vieux: super::settings::Prefs = serde_json::from_str(r#"{"theme":"midnight"}"#).unwrap();
        assert!(vieux.commandes_recentes.is_empty());
    }
}
