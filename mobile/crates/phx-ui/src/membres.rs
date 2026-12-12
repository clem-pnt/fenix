//! Écran Membres / recherche du salon, comme l'appli officielle 2025 : flèche retour, champ de recherche avec le
//! salon en pastille, icône de filtres, onglets défilants (Membres, Contenu multimédia, Messages épinglés, Fils,
//! Liens, Fichiers). L'onglet Membres affiche la liste OP 14 (données de `guild.rs`) en cartes par groupe ;
//! le texte saisi filtre les membres localement, Entrée lance la recherche de messages (`search.rs`).
//! Les mesures viennent des captures officielles (1080x2400, densité 3,43). Les formats de l'API ne changent pas.
use super::*;
use super::guild::{MItem, MemberList, MemberRow};
use super::pins::CtAction;
use skia_safe::RRect;
use std::collections::HashMap;

/// Hauteur de l'en-tête (champ + onglets + trait) sous la barre d'état.
pub(crate) const ENTETE: f32 = 125.0;
/// Hauteur de l'en-tête des détails d'un MP (barre d'icônes, identité, onglets), mesurée sur la capture officielle.
pub(crate) const ENTETE_DM: f32 = 147.0;
const LIGNE_H: f32 = 58.0;
const AVATAR: f32 = 38.0;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub(crate) enum Onglet { #[default] Membres, Media, Epingles, Fils, Liens, Fichiers }
const ONGLETS: [(Onglet, &str); 6] = [
    (Onglet::Membres, "Membres"), (Onglet::Media, "Contenu multimédia"), (Onglet::Epingles, "Messages épinglés"),
    (Onglet::Fils, "Fils"), (Onglet::Liens, "Liens"), (Onglet::Fichiers, "Fichiers"),
];

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum MA { DmRecherche, DmNotifs, NouveauGroupe, Onglet(Onglet), Focus, Effacer, Chercher, Filtres, FermerFiltres, Prefixe(&'static str), Acces, Neutre }

/// Entrées de la feuille « Filtrage des résultats… » : icône, libellé, préfixe de recherche officiel.
pub(crate) const FILTRES: [(&str, &str, &str); 8] = [
    ("UserIcon", "D'une personne spécifique", "from:"),
    ("TextIcon", "Dans un salon spécifique", "in:"),
    ("AttachmentIcon", "Contient des données spécifiques", "has:"),
    ("AtIcon", "Mentionne quelqu'un", "mentions:"),
    ("CalendarIcon", "Envoyé à une date", "during:"),
    ("CalendarIcon", "Avant une date", "before:"),
    ("CalendarIcon", "Après une date", "after:"),
    ("RobotIcon", "Par type d'auteur", "authorType:"),
];

pub(crate) struct Etat {
    pub onglet: Onglet,
    pub query: String,
    pub filtres: Spring,
    /// Défilement horizontal de la barre d'onglets.
    pub tab_off: f32,
    /// Durée restante (s) du message « Bientôt ».
    pub bientot: f32,
}
impl Default for Etat {
    fn default() -> Self { Etat { onglet: Onglet::Membres, query: String::new(), filtres: Spring::new(0.0), tab_off: 0.0, bientot: 0.0 } }
}

// ---------------------------------------------------------------------------------------------- logique pure

/// Insère un préfixe de filtre dans la requête (séparé du texte précédent par une espace).
pub(crate) fn inserer_prefixe(q: &str, p: &str) -> String {
    if q.is_empty() || q.ends_with(' ') { format!("{q}{p}") } else { format!("{q} {p}") }
}

/// Texte servant au filtrage local des membres : la requête sans les jetons de filtre (`from:…`, `has:…`).
pub(crate) fn terme_local(q: &str) -> String {
    q.split_whitespace().filter(|t| !FILTRES.iter().any(|(_, _, p)| t.to_lowercase().starts_with(&p.to_lowercase()))).collect::<Vec<_>>().join(" ")
}

/// Groupe de la liste : identifiant (`online`, `offline` ou identifiant de rôle), effectif et indices des membres
/// dans `items`, plus le nombre de lignes pas encore reçues.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Groupe { pub id: String, pub n: u32, pub lignes: Vec<usize>, pub fantomes: usize }

/// Regroupe les éléments de la liste OP 14. Effectif : `groups` de l'événement, sinon `count` de l'en-tête, sinon
/// les membres connus du groupe.
pub(crate) fn grouper(items: &[Option<MItem>], groupes: &HashMap<String, u32>) -> Vec<Groupe> {
    let mut out: Vec<Groupe> = vec![];
    let mut declare: Vec<u32> = vec![];
    for (i, it) in items.iter().enumerate() {
        match it {
            Some(MItem::Group { id, count }) => {
                declare.push(groupes.get(id.as_str()).copied().filter(|n| *n > 0).or(Some(*count).filter(|n| *n > 0)).unwrap_or(0));
                out.push(Groupe { id: id.clone(), n: 0, lignes: vec![], fantomes: 0 });
            }
            Some(MItem::Member(_)) => { if out.is_empty() { out.push(Groupe { id: String::new(), n: 0, lignes: vec![], fantomes: 0 }); declare.push(0); } out.last_mut().unwrap().lignes.push(i); }
            None => { if out.is_empty() { out.push(Groupe { id: String::new(), n: 0, lignes: vec![], fantomes: 0 }); declare.push(0); } out.last_mut().unwrap().fantomes += 1; }
        }
    }
    for (g, d) in out.iter_mut().zip(declare) { g.n = if d > 0 { d } else { g.lignes.len() as u32 }; }
    out
}

/// Texte d'activité affiché sous le nom : statut personnalisé, sinon jeu, direct, écoute ou visionnage.
fn texte_activite(acts: &[Activity]) -> Option<String> {
    for a in acts {
        match a.kind {
            4 => { if let Some(s) = a.state.as_deref().filter(|s| !s.is_empty()) { return Some(s.to_string()); } }
            0 => return Some(format!("Joue à {}", a.name)),
            1 => return Some(format!("Stream {}", a.name)),
            2 => return Some(format!("Écoute {}", a.name)),
            3 => return Some(format!("Regarde {}", a.name)),
            _ => {}
        }
    }
    None
}

/// Nom affiché d'un membre : pseudo sur le serveur, nom global, identifiant.
fn nom_affiche<'a>(nick: Option<&'a str>, u: &'a User) -> &'a str { nick.filter(|n| !n.is_empty()).unwrap_or_else(|| u.display_name()) }

/// Membres en ligne d'un serveur (moi compris), d'après les présences connues.
pub(crate) fn en_ligne(g: &Guild, store: &phx_core::store::Store) -> u32 {
    g.members.iter().filter_map(|m| m.user.as_ref()).filter(|u| store.status(u.id) != "offline").count() as u32
}

/// Liste des membres construite localement (l'instance n'envoie pas d'op 37), comme l'officiel : les membres en
/// ligne sous leur rôle affiché séparément (`hoist`) le plus haut, rôles du plus haut au plus bas, puis « En ligne »
/// pour les autres, puis « Hors ligne » ; tri par nom affiché dans chaque groupe. Utilisateurs et présences du store.
pub(crate) fn liste_locale(g: &Guild, store: &phx_core::store::Store) -> Vec<Option<MItem>> {
    let mut hisses: Vec<&Role> = g.roles.iter().filter(|r| r.hoist && r.id != g.id).collect();
    hisses.sort_by_key(|r| (std::cmp::Reverse(r.position), r.id));
    // clé de groupe : rang du rôle affiché, puis en ligne, puis hors ligne
    let (cle_en_ligne, cle_hors) = (hisses.len(), hisses.len() + 1);
    let mut lignes: Vec<(usize, String, MemberRow)> = vec![];
    for m in &g.members {
        let Some(u) = m.user.as_ref() else { continue };
        let u = store.users.get(&u.id).cloned().unwrap_or_else(|| u.clone());
        let status = store.status(u.id).to_string();
        let cle = if status == "offline" { cle_hors } else { hisses.iter().position(|r| m.roles.contains(&r.id)).unwrap_or(cle_en_ligne) };
        let tri = nom_affiche(m.nick.as_deref(), &u).to_lowercase();
        let activity = if status == "offline" { None } else { store.activities.get(&u.id).and_then(|a| texte_activite(a)) };
        lignes.push((cle, tri, MemberRow { user: u, nick: m.nick.clone(), roles: m.roles.clone(), status, activity }));
    }
    lignes.sort_by(|a, b| (a.0, &a.1, a.2.user.id).cmp(&(b.0, &b.1, b.2.user.id)));
    let mut out = vec![];
    for bloc in lignes.chunk_by(|a, b| a.0 == b.0) {
        let cle = bloc[0].0;
        let id = if cle == cle_hors { "offline".to_string() } else if cle == cle_en_ligne { "online".to_string() } else { hisses[cle].id.0.to_string() };
        out.push(Some(MItem::Group { id, count: bloc.len() as u32 }));
        out.extend(bloc.iter().map(|(_, _, row)| Some(MItem::Member(Box::new(row.clone())))));
    }
    out
}

/// Noms testés par la recherche locale : pseudo sur le serveur, nom affiché, identifiant.
fn noms(m: &MemberRow) -> [String; 3] { [m.nick.clone().unwrap_or_default(), m.user.global_name.clone().unwrap_or_default(), m.user.username.clone()] }

/// Filtre local : garde les membres dont un nom contient `terme` (sans accents ni casse), effectifs recalculés,
/// groupes vides retirés.
pub(crate) fn filtrer(items: &[Option<MItem>], groupes: Vec<Groupe>, terme: &str) -> Vec<Groupe> {
    if terme.trim().is_empty() { return groupes; }
    groupes.into_iter().filter_map(|mut g| {
        g.lignes.retain(|&i| matches!(&items[i], Some(MItem::Member(m)) if noms(m).iter().any(|n| !n.is_empty() && super::recherche::correspond(n, terme).is_some())));
        g.fantomes = 0;
        g.n = g.lignes.len() as u32;
        if g.lignes.is_empty() { None } else { Some(g) }
    }).collect()
}

/// Titre d'un groupe : emoji du rôle éventuel et nom (« — N » est ajouté au dessin).
pub(crate) fn titre_groupe(id: &str, role: Option<&Role>) -> (Option<String>, String) {
    match id {
        "online" => (None, "En ligne".into()),
        "offline" => (None, "Hors ligne".into()),
        "dm" => (None, "Membres".into()),
        _ => match role {
            Some(r) => (r.unicode_emoji.clone().filter(|e| !e.is_empty()), r.name.clone()),
            None => (None, "Membres".into()),
        },
    }
}

/// Vignette du contenu multimédia : pièce jointe, message d'origine, auteur.
#[derive(Clone)]
pub(crate) struct Vignette { pub pj: Attachment, pub msg: Id, pub auteur: User, pub video: bool }

fn est_video(a: &Attachment) -> bool {
    a.content_type.as_deref().map(|t| t.starts_with("video/")).unwrap_or_else(|| { let f = a.filename.to_lowercase(); f.ends_with(".mp4") || f.ends_with(".mov") || f.ends_with(".webm") })
}
fn est_image(a: &Attachment) -> bool {
    a.content_type.as_deref().map(|t| t.starts_with("image/")).unwrap_or_else(|| { let f = a.filename.to_lowercase(); [".png", ".jpg", ".jpeg", ".gif", ".webp"].iter().any(|e| f.ends_with(e)) })
}

/// Images et vidéos jointes aux messages chargés du salon, les plus récentes d'abord.
pub(crate) fn medias_du_salon(msgs: &[Message]) -> Vec<Vignette> {
    let mut v: Vec<Vignette> = msgs.iter().flat_map(|m| m.attachments.iter().filter(|a| est_image(a) || est_video(a))
        .map(move |a| Vignette { pj: a.clone(), msg: m.id, auteur: m.author.clone(), video: est_video(a) })).collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.msg.0));
    v
}

// ---------------------------------------------------------------------------------------------- actions

impl App {
    pub(crate) fn mb_act(&mut self, a: MA) {
        match a {
            MA::Neutre => {}
            MA::Onglet(o) => {
                self.gui.mb.onglet = o;
                self.gui.members_scroll = Scroll::default();
                if self.focus == Focus::MembresRecherche { self.focus = Focus::None; }
                let ch = self.gui.members.as_ref().map(|m| m.channel);
                if let Some(ch) = ch {
                    match o {
                        Onglet::Epingles => { if !self.store.pins.contains_key(&ch) { self.cmd(Command::FetchPins { channel: ch }); } }
                        Onglet::Media => { let m = self.store.messages.get(&ch); if !m.map(|c| c.loaded || c.loading).unwrap_or(false) { self.store.messages.entry(ch).or_default().loading = true; self.cmd(Command::FetchMessages { channel: ch, before: None }); } }
                        _ => {}
                    }
                }
            }
            MA::Focus => { self.gui.mb.filtres.target = 0.0; self.focus = Focus::MembresRecherche; }
            MA::Effacer => { self.gui.mb.query.clear(); self.gui.members_scroll = Scroll::default(); self.focus = Focus::MembresRecherche; }
            MA::Chercher => {
                let q = self.gui.mb.query.trim().to_string();
                let Some(ch) = self.gui.members.as_ref().map(|m| m.channel) else { return };
                if q.is_empty() { return; }
                self.focus = Focus::None;
                self.ct_act(CtAction::OpenSearch(ch));
                self.ct.query = q;
                self.search_submit(0);
            }
            MA::Filtres => { self.focus = Focus::None; self.gui.mb.filtres.target = 1.0; }
            MA::FermerFiltres => self.gui.mb.filtres.target = 0.0,
            MA::Prefixe(p) => {
                self.gui.mb.query = inserer_prefixe(&self.gui.mb.query, p);
                self.gui.mb.filtres.target = 0.0;
                self.focus = Focus::MembresRecherche;
            }
            MA::Acces | MA::NouveauGroupe => { self.gui.mb.bientot = 2.0; }
            // loupe : recherche dans la conversation ; cloche : feuille de notifications du MP
            MA::DmRecherche => { let ch = self.gui.members.as_ref().map(|m| m.channel); if let Some(ch) = ch { self.ct_act(CtAction::OpenSearch(ch)); } }
            MA::DmNotifs => { let ch = self.gui.members.as_ref().map(|m| m.channel); if let Some(ch) = ch { self.req_ouvrir_notifs(ch); } }
        }
    }

    /// Retour Android : referme d'abord la feuille de filtres.
    pub(crate) fn mb_back(&mut self) -> bool {
        if self.members_open() && self.gui.mb.filtres.target > 0.5 { self.gui.mb.filtres.target = 0.0; return true; }
        if self.members_open() && self.focus == Focus::MembresRecherche { self.focus = Focus::None; return true; }
        false
    }

    pub(crate) fn mb_step(&mut self, dt: f32) -> bool {
        let mut a = self.gui.mb.filtres.step(dt);
        if self.gui.mb.bientot > 0.0 { self.gui.mb.bientot = (self.gui.mb.bientot - dt).max(0.0); a = true; }
        a
    }

    // ---------------------------------------------------------------- détails d'un MP

    /// Vrai quand l'écran affiché est celui des détails d'un MP (ou d'un groupe de MP).
    pub(crate) fn mb_dm(&self) -> bool { self.gui.members.as_ref().map(|m| m.dm).unwrap_or(false) }
    pub(crate) fn mb_entete_h(&self) -> f32 { if self.mb_dm() { ENTETE_DM } else { ENTETE } }

    /// Ouvre les détails du MP `ch` : même écran que les membres d'un salon, alimenté localement (pas d'abonnement).
    pub(crate) fn open_members_dm(&mut self, ch: Id) {
        self.gui.mb = Default::default();
        if self.focus == Focus::MembresRecherche { self.focus = Focus::None; }
        let n = self.store.channel(ch).map(|c| c.recipients.len() as u32 + 1).unwrap_or(2);
        self.gui.members = Some(MemberList { guild: Id(0), channel: ch, items: vec![], online: 0, total: n, groupes: Default::default(), dm: true, op37: false });
        self.gui.members_anim.value = 0.0; self.gui.members_anim.target = 1.0;
        self.gui.members_scroll = Scroll::default();
    }

    /// Membres du MP : moi puis les autres, avec statut de présence et statut personnalisé.
    fn dm_items(&self, ch: Id) -> Vec<Option<MItem>> {
        let Some(chan) = self.store.channel(ch) else { return vec![] };
        let mut users: Vec<User> = self.store.me.iter().cloned().collect();
        users.extend(chan.recipients.iter().cloned());
        let mut v = vec![Some(MItem::Group { id: "dm".into(), count: users.len() as u32 })];
        for u in users {
            let u = self.store.users.get(&u.id).cloned().unwrap_or(u);
            let activity = self.store.custom_status(u.id).and_then(|a| a.state.clone()).filter(|s| !s.is_empty());
            let status = self.store.status(u.id).to_string();
            v.push(Some(MItem::Member(Box::new(MemberRow { user: u, nick: None, roles: vec![], status, activity }))));
        }
        v
    }

    /// En-tête d'un MP : retour, loupe / cloche / engrenage, identité (avatar, nom stylé, pseudo), onglets.
    fn mb_entete_dm(&mut self, c: &Canvas, ch: Id) {
        let w = self.w;
        let top = self.inset_top;
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, top + ENTETE_DM), self.theme.c("background-base-lower"));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, top + ENTETE_DM), Action::Mb(MA::Neutre)));
        let fg = self.theme.c("icon-default");
        self.icons.draw(c, "ArrowLeftIcon", 16.0, top + 20.0, 24.0, fg);
        self.hits.push((Rect::from_xywh(0.0, top + 4.0, 56.0, 56.0), Action::Guild(guild::GA::CloseMembers)));
        for (k, (ic, a)) in [("MagnifyingGlassIcon", MA::DmRecherche), ("BellIcon", MA::DmNotifs), ("SettingsIcon", MA::Acces)].into_iter().enumerate() {
            let cx = w - 40.0 - (2 - k) as f32 * 47.0;
            self.icons.draw(c, ic, cx - 12.0, top + 20.0, 24.0, fg);
            self.hits.push((Rect::from_xywh(cx - 24.0, top + 4.0, 48.0, 56.0), Action::Mb(a)));
        }
        let Some(chan) = self.store.channel(ch).cloned() else { return };
        let (ay, ax) = (top + 61.0, 16.0);
        match (chan.kind, chan.recipients.first().cloned()) {
            (ChannelType::Dm, Some(u)) => {
                let u = self.store.users.get(&u.id).cloned().unwrap_or(u);
                self.avatar(c, &u, ax, ay, 42.0, true);
                let tx = ax + 42.0 + 12.0;
                self.draw_display_name(c, &u, tx, top + 77.0, 19.0, w - tx - 16.0);
                ui::label_bl(c, &self.text, &u.username, tx, top + 98.0, self.st(15.0, 500, "text-muted"), w - tx - 16.0);
            }
            _ => {
                // groupe : deux premiers avatars, nom du groupe et nombre de membres
                if let Some(a) = chan.recipients.first() { self.avatar(c, a, ax, ay, 30.0, false); }
                if let Some(b) = chan.recipients.get(1) { ui::circle(c, ax + 14.0 + 15.0, ay + 14.0 + 15.0, 17.0, self.theme.c("background-base-lower")); self.avatar(c, b, ax + 14.0, ay + 14.0, 30.0, false); }
                let tx = ax + 42.0 + 12.0;
                let (titre, _) = self.channel_title(&chan);
                ui::label_bl(c, &self.text, &titre, tx, top + 77.0, self.st(19.0, 700, "text-strong"), w - tx - 16.0);
                ui::label_bl(c, &self.text, &format!("{} membres", chan.recipients.len() + 1), tx, top + 98.0, self.st(15.0, 500, "text-muted"), w - tx - 16.0);
            }
        }
        self.mb_onglets(c, top);
    }

    /// Carte « Nouveau groupe » en tête de l'onglet Membres d'un MP ; renvoie sa hauteur.
    fn mb_carte_nouveau_groupe(&mut self, c: &Canvas, y: f32) -> f32 {
        let w = self.w;
        let nom = self.store.channel(self.gui.members.as_ref().map(|m| m.channel).unwrap_or_default()).and_then(|ch| if ch.kind == ChannelType::Dm { ch.recipients.first().map(|u| u.username.clone()) } else { None });
        let sous = match nom { Some(n) => format!("Créer un nouveau groupe avec {n}"), None => "Créer un nouveau groupe avec ces personnes".into() };
        let r = Rect::from_xywh(16.0, y, w - 32.0, 88.0);
        ui::rrect(c, r, 16.0, self.theme.c("background-surface-higher"));
        ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), 16.0, 1.0, self.theme.c("background-mod-strong"));
        self.icons.draw(c, "ChatPlusIcon", r.left + 14.0, r.center_y() - 12.0, 24.0, self.theme.c("icon-default"));
        let tx = r.left + 56.0;
        ui::label_bl(c, &self.text, "Nouveau groupe", tx, r.top + 34.0, self.st(17.0, 500, "text-strong"), r.width() - 100.0);
        let p = text::simple(&self.text, &sous, self.st(14.0, 500, "text-muted"), r.width() - 80.0, Some(2), TextAlign::Left);
        p.paint(c, (tx, r.top + 44.0));
        self.icons.draw(c, "ChevronSmallRightIcon", r.right - 38.0, r.center_y() - 12.0, 24.0, self.theme.c("icon-muted"));
        self.hits.push((r, Action::Mb(MA::NouveauGroupe)));
        88.0
    }

    /// Captures : ouvre les détails du MP affiché.
    pub fn details_dm_test(&mut self) { if let Some(ch) = self.chat { self.ct_act(CtAction::OpenDetails(ch)); self.gui.members_anim.value = 1.0; } }

    /// Captures : `onglet:<n>`, `filtres`, `q:<texte>`, `focus`.
    pub fn membres_test(&mut self, s: &str) {
        if let Some(n) = s.strip_prefix("onglet:").and_then(|n| n.parse::<usize>().ok()) { if let Some((o, _)) = ONGLETS.get(n) { self.mb_act(MA::Onglet(*o)); } }
        else if s == "filtres" { self.mb_act(MA::Filtres); self.gui.mb.filtres.value = 1.0; }
        else if let Some(q) = s.strip_prefix("q:") { self.gui.mb.query = q.to_string(); self.focus = Focus::MembresRecherche; }
        else if s == "focus" { self.focus = Focus::MembresRecherche; }
    }

    // ------------------------------------------------------------------------------------------ dessin

    pub(crate) fn draw_membres(&mut self, c: &Canvas) {
        let (w, h) = (self.w, self.h);
        let p = self.gui.members_anim.value;
        let Some(ml) = &self.gui.members else { return };
        let (gid, ch) = (ml.guild, ml.channel);
        let dm = self.mb_dm();
        let Some(g) = (if dm { Some(Guild::default()) } else { self.store.guild(gid).cloned() }) else { return };
        self.hits.clear();
        c.save();
        c.translate((w * (1.0 - p), 0.0));
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), self.theme.c("background-base-lower"));
        let top = self.inset_top;
        let list_top = top + self.mb_entete_h() + 1.0;
        let bottom = if self.keyboard > 0.0 { h - self.keyboard } else { h - self.inset_bottom };
        c.save();
        c.clip_rect(Rect::from_xywh(0.0, list_top, w, bottom - list_top), None, true);
        let (debut, fin) = match self.gui.mb.onglet {
            Onglet::Membres => self.mb_membres(c, &g, list_top, bottom),
            Onglet::Media => self.mb_media(c, ch, list_top, bottom),
            Onglet::Epingles => self.mb_epingles(c, ch, list_top, bottom),
            Onglet::Fils => self.mb_fils(c, ch, list_top, bottom),
            Onglet::Liens | Onglet::Fichiers => { self.mb_bientot(c, list_top); (list_top, list_top) }
        };
        c.restore();
        self.gui.members_scroll.max = (fin - debut + 24.0 - (bottom - list_top)).max(0.0);
        if dm { self.mb_entete_dm(c, ch); } else { self.mb_entete(c, ch); }
        self.mb_feuille_filtres(c, top);
        if self.gui.mb.bientot > 0.0 {
            let (tw, _) = ui::measure(&self.text, "Bientôt", self.st(15.0, 600, "text-strong"));
            let r = Rect::from_xywh((w - tw - 40.0) / 2.0, bottom - 90.0, tw + 40.0, 40.0);
            ui::rrect(c, r, 20.0, self.theme.c("background-surface-highest"));
            ui::label_centered(c, &self.text, "Bientôt", r, self.st(15.0, 600, "text-strong"), Some(1));
        }
        c.restore();
    }

    /// Flèche retour, champ (pastille du salon), filtres, onglets, trait de séparation.
    fn mb_entete(&mut self, c: &Canvas, ch: Id) {
        let w = self.w;
        let top = self.inset_top;
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, top + ENTETE), self.theme.c("background-base-lower"));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, top + ENTETE), Action::Mb(MA::Neutre)));
        // retour
        self.icons.draw(c, "ArrowLeftIcon", 12.0, top + 40.0, 24.0, self.theme.c("ig-soft"));
        self.hits.push((Rect::from_xywh(0.0, top + 24.0, 44.0, 56.0), Action::Guild(guild::GA::CloseMembers)));
        // champ
        let fr = Rect::from_xywh(44.0, top + 28.0, w - 44.0 - 67.0, 47.0);
        ui::rrect(c, fr, 13.0, self.theme.c("ig-surface2"));
        ui::stroke_rrect(c, fr.with_inset((0.5, 0.5)), 13.0, 1.0, self.theme.c(if self.focus == Focus::MembresRecherche { "ig-accent" } else { "ig-line" }));
        self.icons.draw(c, "MagnifyingGlassIcon", fr.left + 11.0, fr.center_y() - 9.0, 18.0, self.theme.c("ig-muted"));
        let nom = self.store.channel(ch).and_then(|x| x.name.clone()).unwrap_or_default();
        let st_chip = self.st(14.0, 600, "ig-soft");
        let (nw, _) = ui::measure(&self.text, &nom, st_chip);
        let chip_w = (nw + 16.0).min(fr.width() - 52.0);
        let chip = Rect::from_xywh(fr.left + 36.0, fr.center_y() - 15.0, chip_w, 30.0);
        ui::rrect(c, chip, 10.0, self.theme.c("ig-surface"));
        ui::stroke_rrect(c, chip.with_inset((0.5, 0.5)), 10.0, 1.0, self.theme.c("ig-line"));
        ui::label_vc(c, &self.text, &nom, chip.left + 8.0, chip.top, chip.height(), st_chip, chip_w - 12.0);
        let q = self.gui.mb.query.clone();
        let tx = chip.right + 8.0;
        let mut cur = tx;
        if !q.is_empty() { cur += ui::label_vc(c, &self.text, &q, tx, fr.top, fr.height(), self.st(15.0, 500, "text-strong"), (fr.right - tx - 34.0).max(10.0)); }
        if self.focus == Focus::MembresRecherche && self.blink_on() { ui::fill(c, Rect::from_xywh(cur + 1.0, fr.center_y() - 10.0, 2.0, 20.0), self.theme.c("ig-accent")); }
        self.hits.push((fr, Action::Mb(MA::Focus)));
        if !q.is_empty() {
            ui::circle(c, fr.right - 18.0, fr.center_y(), 9.0, self.theme.c("icon-muted"));
            self.icons.draw(c, "XSmallIcon", fr.right - 25.0, fr.center_y() - 7.0, 14.0, self.theme.c("background-base-lowest"));
            self.hits.push((Rect::from_xywh(fr.right - 38.0, fr.top, 38.0, fr.height()), Action::Mb(MA::Effacer)));
        }
        // filtres
        self.boite_icone(c, Rect::from_xywh(w - 16.0 - 42.0, fr.center_y() - 21.0, 42.0, 42.0), "FiltersHorizontalIcon", Action::Mb(MA::Filtres));
        self.mb_onglets(c, top);
    }

    /// Onglets défilants et trait de séparation, ancrés au bas de l'en-tête.
    fn mb_onglets(&mut self, c: &Canvas, top: f32) {
        let w = self.w;
        let ent = self.mb_entete_h();
        let ty = top + ent - 45.0;
        let st = |app: &App, actif: bool| app.st(15.0, if actif { 700 } else { 600 }, if actif { "ig-text" } else { "ig-muted" });
        let mut pos: Vec<(f32, f32)> = vec![];
        let mut x = 16.0;
        for (o, nom) in ONGLETS {
            let (tw, _) = ui::measure(&self.text, nom, st(self, o == self.gui.mb.onglet));
            pos.push((x, tw)); x += tw + 25.0;
        }
        let i = ONGLETS.iter().position(|(o, _)| *o == self.gui.mb.onglet).unwrap_or(0);
        // l'onglet actif reste entièrement visible
        let (ax, aw) = pos[i];
        if ax - self.gui.mb.tab_off < 16.0 { self.gui.mb.tab_off = (ax - 16.0).max(0.0); }
        if ax + aw - self.gui.mb.tab_off > w - 16.0 { self.gui.mb.tab_off = ax + aw - (w - 16.0); }
        let off = self.gui.mb.tab_off;
        c.save();
        c.clip_rect(Rect::from_xywh(0.0, ty, w, 44.0), None, true);
        for (k, (o, nom)) in ONGLETS.iter().enumerate() {
            let (x, tw) = pos[k];
            let actif = *o == self.gui.mb.onglet;
            ui::label_vc(c, &self.text, nom, x - off, ty, 41.0, st(self, actif), tw + 4.0);
            if actif { let (cols, pos) = self.theme.flamme(); ui::grad_rrect_radii(c, Rect::from_xywh(x - off, ty + 40.0, tw, 3.0), [1.5, 1.5, 0.0, 0.0], &cols, &pos); }
            self.hits.push((Rect::from_xywh(x - off - 12.0, ty, tw + 24.0, 44.0), Action::Mb(MA::Onglet(*o))));
        }
        c.restore();
        ui::fill(c, Rect::from_xywh(0.0, top + ent, w, 1.0), self.theme.c("ig-line"));
    }

    fn mb_bientot(&mut self, c: &Canvas, list_top: f32) {
        let w = self.w;
        let cy = list_top + 110.0;
        ui::label_centered(c, &self.text, "Bientôt", Rect::from_xywh(24.0, cy, w - 48.0, 26.0), self.st(18.0, 700, "text-strong"), Some(1));
        ui::label_centered(c, &self.text, "Cet onglet n'est pas encore disponible.", Rect::from_xywh(32.0, cy + 32.0, w - 64.0, 44.0), self.st(14.0, 500, "text-muted"), Some(2));
    }

    // ---------------------------------------------------------------- onglet Membres

    /// Carte « Gérer l'accès », groupes en cartes. Renvoie (début, fin) du contenu en coordonnées écran.
    fn mb_membres(&mut self, c: &Canvas, g: &Guild, list_top: f32, bottom: f32) -> (f32, f32) {
        let w = self.w;
        let gid = g.id;
        let Some(ml) = &self.gui.members else { return (list_top, list_top) };
        let (dm, ch_dm) = (ml.dm, ml.channel);
        let mut items: Vec<Option<MItem>> = ml.items.clone();
        let mut declares = ml.groupes.clone();
        if dm { items = self.dm_items(ch_dm); declares.insert("dm".into(), items.len().saturating_sub(1) as u32); }
        else if !ml.op37 { items = liste_locale(g, &self.store); }
        let terme = terme_local(&self.gui.mb.query);
        let groupes = filtrer(&items, grouper(&items, &declares), &terme);
        let mut y = list_top + 24.0 - self.gui.members_scroll.offset;
        let debut = y;
        let mut derniere = 0usize;
        if terme.is_empty() && dm {
            y += self.mb_carte_nouveau_groupe(c, y);
        } else if terme.is_empty() {
            let r = Rect::from_xywh(16.0, y, w - 32.0, 55.0);
            self.fond_secondaire(c, r, 18.0);
            let ri = Rect::from_xywh(r.left + 12.0, r.center_y() - 16.0, 32.0, 32.0);
            ui::rrect(c, ri, 10.0, self.theme.c("ig-surface"));
            self.icons.draw(c, "SettingsIcon", ri.left + 7.5, ri.top + 7.5, 17.0, self.theme.c("ig-accent"));
            ui::label_vc(c, &self.text, "Gérer l'accès au salon", r.left + 56.0, r.top, r.height(), self.st(15.0, 500, "ig-text"), r.width() - 90.0);
            self.icons.draw(c, "ChevronSmallRightIcon", r.right - 32.0, r.center_y() - 9.0, 18.0, self.theme.c("ig-muted"));
            self.hits.push((r, Action::Mb(MA::Acces)));
            y += 55.0;
        }
        if items.is_empty() {
            // chargement : en-tête et lignes fantômes
            y += 16.0;
            ui::rrect(c, Rect::from_xywh(16.0, y + 8.0, 110.0, 14.0), 7.0, self.theme.c("background-mod-subtle"));
            y += 36.0;
            ui::rrect(c, Rect::from_xywh(16.0, y, w - 32.0, LIGNE_H * 5.0), 16.0, self.theme.c("background-surface-higher"));
            for k in 0..5 { self.mb_fantome(c, y + k as f32 * LIGNE_H, k); }
            y += LIGNE_H * 5.0;
        } else if groupes.is_empty() {
            ui::label_centered(c, &self.text, "Aucun membre trouvé", Rect::from_xywh(24.0, y + 60.0, w - 48.0, 26.0), self.st(17.0, 700, "text-strong"), Some(1));
            y += 100.0;
        }
        for gr in &groupes {
            y += 16.0;
            let role = gr.id.parse::<u64>().ok().and_then(|r| g.roles.iter().find(|x| x.id.0 == r));
            let (emoji, nom) = titre_groupe(&gr.id, role);
            if y + 36.0 > list_top && y < bottom {
                let mut x = 16.0;
                match emoji {
                    Some(e) => { x += ui::label_vc(c, &self.text, &e, x, y, 32.0, self.st(18.0, 500, "ig-text"), 40.0) + 6.0; }
                    None => { x += ui::label_vc(c, &self.text, &nom.to_uppercase(), x + 4.0, y, 32.0, self.st(11.5, 700, "ig-muted"), w - 80.0) + 10.0; }
                }
                ui::label_vc(c, &self.text, &format!("— {}", gr.n), x, y, 32.0, self.st(11.5, 700, "ig-muted"), 80.0);
            }
            y += 36.0;
            let nb = gr.lignes.len() + gr.fantomes;
            let carte = Rect::from_xywh(16.0, y, w - 32.0, nb as f32 * LIGNE_H);
            if carte.bottom > list_top && carte.top < bottom {
                c.save();
                c.clip_rrect(RRect::new_rect_xy(carte, 16.0, 16.0), None, true);
                ui::fill(c, carte, self.theme.c("ig-surface"));
                for (k, &i) in gr.lignes.iter().enumerate() {
                    let ry = y + k as f32 * LIGNE_H;
                    if ry + LIGNE_H < list_top || ry > bottom { continue; }
                    let Some(MItem::Member(m)) = &items[i] else { continue };
                    derniere = derniere.max(i);
                    if k > 0 { ui::fill(c, Rect::from_xywh(carte.left + 62.0, ry, carte.width() - 62.0, 1.0), self.theme.c("ig-line")); }
                    self.mb_ligne(c, g, m, Rect::from_xywh(carte.left, ry, carte.width(), LIGNE_H));
                    self.hits.push((Rect::from_xywh(carte.left, ry, carte.width(), LIGNE_H), Action::Profile(profile::PA::Open(m.user.id, if dm { None } else { Some(gid) }))));
                }
                for k in 0..gr.fantomes {
                    let ry = y + (gr.lignes.len() + k) as f32 * LIGNE_H;
                    if ry + LIGNE_H < list_top || ry > bottom { continue; }
                    self.mb_fantome(c, ry, k);
                }
                c.restore();
                ui::stroke_rrect(c, carte.with_inset((0.5, 0.5)), 16.0, 1.0, self.theme.c("ig-line"));
            }
            // plage non chargée : abonnement aux plages suivantes quand les fantômes approchent
            if gr.fantomes > 0 && terme.is_empty() && carte.top < bottom { derniere = derniere.max(items.len().saturating_sub(1)); }
            y += carte.height();
        }
        let fin = y;
        if !items.is_empty() && !dm { self.members_more(derniere); }
        (debut, fin)
    }

    fn mb_fantome(&self, c: &Canvas, y: f32, k: usize) {
        ui::circle(c, 16.0 + 12.0 + AVATAR / 2.0, y + LIGNE_H / 2.0, AVATAR / 2.0, self.theme.c("background-mod-subtle"));
        ui::rrect(c, Rect::from_xywh(16.0 + 62.0, y + LIGNE_H / 2.0 - 6.0, 100.0 + (k % 3) as f32 * 30.0, 12.0), 6.0, self.theme.c("background-mod-subtle"));
    }

    /// Une ligne de membre dans sa carte : avatar, nom, badge APP, statut personnalisé.
    fn mb_ligne(&mut self, c: &Canvas, g: &Guild, m: &MemberRow, r: Rect) {
        let u = m.user.clone();
        let hors = m.status == "offline";
        if hors { c.save_layer_alpha(None, 110); }
        self.store.presences.entry(u.id).or_insert_with(|| m.status.clone());
        self.avatar(c, &u, r.left + 12.0, r.top + (LIGNE_H - AVATAR) / 2.0, AVATAR, true);
        let x = r.left + 62.0;
        let bl = if m.activity.is_some() { r.top + 26.0 } else { r.top + LIGNE_H / 2.0 + 6.0 };
        let max = r.right - x - 12.0;
        let montre = User { global_name: Some(m.nick.clone().unwrap_or_else(|| u.display_name().to_string())), ..u.clone() };
        let reserve = if u.a_etiquette() { self.app_tag_w(&u) + 6.0 } else { 0.0 };
        let col = self.role_of(g, &m.roles).map(|r| ui::rgb(r.color)).unwrap_or(self.theme.c("text-strong"));
        let nw = ui::label_bl(c, &self.text, montre.display_name(), x, bl, Style::new(15.5, 600, col), (max - reserve).max(40.0));
        let nx = x + nw + 6.0;
        if u.a_etiquette() { self.app_tag(c, &u, nx, bl); }
        if let Some(a) = &m.activity { ui::label_bl(c, &self.text, a, x, bl + 19.0, self.st(12.5, 500, "ig-muted"), max); }
        if hors { c.restore(); }
    }

    // ---------------------------------------------------------------- onglet Contenu multimédia

    fn mb_media(&mut self, c: &Canvas, ch: Id, list_top: f32, bottom: f32) -> (f32, f32) {
        let w = self.w;
        let liste = self.store.messages.get(&ch).map(|m| medias_du_salon(&m.list)).unwrap_or_default();
        let charge = self.store.messages.get(&ch).map(|m| m.loaded).unwrap_or(false);
        let mut y = list_top + 16.0 - self.gui.members_scroll.offset;
        let debut = y;
        if liste.is_empty() {
            let cy = list_top + 110.0;
            let txt = if charge { "Aucun contenu multimédia" } else { "Chargement…" };
            self.icons.draw(c, "ImagesIcon", w / 2.0 - 20.0, cy, 40.0, self.theme.c("icon-muted"));
            ui::label_centered(c, &self.text, txt, Rect::from_xywh(24.0, cy + 56.0, w - 48.0, 26.0), self.st(18.0, 700, "text-strong"), Some(1));
            return (debut, debut);
        }
        let gap = 2.0;
        let t = (w - 32.0 - 2.0 * gap) / 3.0;
        for (k, v) in liste.iter().enumerate() {
            let (col, lig) = ((k % 3) as f32, (k / 3) as f32);
            let r = Rect::from_xywh(16.0 + col * (t + gap), y + lig * (t + gap), t, t);
            if r.bottom < list_top || r.top > bottom { continue; }
            ui::rrect(c, r, 6.0, self.theme.c("background-surface-higher"));
            let url = self.media_url(&v.pj);
            if !url.is_empty() {
                if let Some(img) = self.image_visible(c, r, &url) { ui::image_rrect(c, &img, r, 6.0); }
            }
            if v.video { self.icons.draw(c, "CirclePlayIcon", r.left + 6.0, r.bottom - 26.0, 20.0, Color::WHITE); }
            // avatar de l'auteur en pastille, en haut à droite
            self.avatar(c, &v.auteur, r.right - 29.0, r.top + 4.0, 25.0, false);
            self.hits.push((r, Action::Ct(CtAction::Jump { ch, msg: v.msg })));
        }
        y += liste.len().div_ceil(3) as f32 * (t + gap);
        (debut, y)
    }

    // ---------------------------------------------------------------- onglet Messages épinglés

    fn mb_epingles(&mut self, c: &Canvas, ch: Id, list_top: f32, bottom: f32) -> (f32, f32) {
        let w = self.w;
        let mut y = list_top + 12.0 - self.gui.members_scroll.offset;
        let debut = y;
        match self.store.pins.get(&ch).cloned() {
            None => for k in 0..4 {
                let yy = y + k as f32 * 96.0;
                ui::rrect(c, Rect::from_xywh(16.0, yy, w - 32.0, 84.0), 16.0, self.theme.c("background-surface-higher"));
                ui::circle(c, 48.0, yy + 34.0, 20.0, self.theme.c("background-mod-subtle"));
                ui::rrect(c, Rect::from_xywh(76.0, yy + 18.0, 110.0, 12.0), 6.0, self.theme.c("background-mod-subtle"));
            },
            Some(None) => { ui::label_centered(c, &self.text, "Impossible de charger les messages épinglés.", Rect::from_xywh(32.0, list_top + 100.0, w - 64.0, 60.0), self.st(16.0, 500, "text-muted"), Some(3)); }
            Some(Some(l)) if l.is_empty() => {
                let cy = list_top + 100.0;
                self.icons.draw(c, "PinIcon", w / 2.0 - 20.0, cy, 40.0, self.theme.c("icon-muted"));
                ui::label_centered(c, &self.text, "Aucun message épinglé", Rect::from_xywh(24.0, cy + 56.0, w - 48.0, 26.0), self.st(18.0, 700, "text-strong"), Some(1));
            }
            Some(Some(l)) => for m in &l {
                let hgt = if y > bottom + 400.0 { 100.0 } else { self.msg_card(c, m, y, None) };
                y += hgt + 10.0;
            },
        }
        (debut, y)
    }

    // ---------------------------------------------------------------- onglet Fils

    fn mb_fils(&mut self, c: &Canvas, ch: Id, list_top: f32, bottom: f32) -> (f32, f32) {
        let w = self.w;
        let fils: Vec<Channel> = self.store.threads_of(ch).into_iter().cloned().collect();
        let mut y = list_top + 16.0 - self.gui.members_scroll.offset;
        let debut = y;
        if fils.is_empty() {
            let cy = list_top + 100.0;
            self.icons.draw(c, "ThreadIcon", w / 2.0 - 20.0, cy, 40.0, self.theme.c("icon-muted"));
            ui::label_centered(c, &self.text, "Aucun fil actif", Rect::from_xywh(24.0, cy + 56.0, w - 48.0, 26.0), self.st(18.0, 700, "text-strong"), Some(1));
            return (debut, debut);
        }
        let carte = Rect::from_xywh(16.0, y, w - 32.0, fils.len() as f32 * LIGNE_H);
        ui::rrect(c, carte, 16.0, self.theme.c("background-surface-higher"));
        for (k, t) in fils.iter().enumerate() {
            let ry = y + k as f32 * LIGNE_H;
            if ry + LIGNE_H < list_top || ry > bottom { continue; }
            if k > 0 { ui::fill(c, Rect::from_xywh(carte.left + 52.0, ry, carte.width() - 52.0, 0.8), self.theme.c("background-mod-subtle")); }
            self.icons.draw(c, "ThreadIcon", carte.left + 14.0, ry + LIGNE_H / 2.0 - 12.0, 24.0, self.theme.c("icon-muted"));
            let sous = t.message_count.map(|n| if n == 1 { "1 message".to_string() } else { format!("{n} messages") });
            let (nom_y, h_nom) = if sous.is_some() { (ry + 6.0, 28.0) } else { (ry, LIGNE_H) };
            ui::label_vc(c, &self.text, t.name.as_deref().unwrap_or(""), carte.left + 52.0, nom_y, h_nom, self.st(16.0, 600, "text-strong"), carte.width() - 68.0);
            if let Some(s) = sous { ui::label_vc(c, &self.text, &s, carte.left + 52.0, ry + 30.0, 20.0, self.st(13.0, 500, "text-muted"), carte.width() - 68.0); }
            self.hits.push((Rect::from_xywh(carte.left, ry, carte.width(), LIGNE_H), Action::Ct(CtAction::OpenThread(t.id))));
        }
        y += carte.height();
        (debut, y)
    }

    // ---------------------------------------------------------------- feuille de filtres

    fn mb_feuille_filtres(&mut self, c: &Canvas, top: f32) {
        let p = self.gui.mb.filtres.value;
        if p <= 0.0 { return; }
        let (w, h) = (self.w, self.h);
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb((p * 150.0) as u8, 0, 0, 0));
        let ouvert = self.gui.mb.filtres.target > 0.5;
        if ouvert { self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Mb(MA::FermerFiltres))); }
        let st = self.st(16.5, 500, "text-strong");
        let largeur = w - 12.0 - 17.0;
        // hauteurs : en-tête 47, trait 3, lignes 46 (68 si le libellé passe sur deux lignes)
        let lignes: Vec<f32> = FILTRES.iter().map(|(_, l, _)| { let (tw, _) = ui::measure(&self.text, l, st); if tw > largeur - 76.0 { 68.0 } else { 46.0 } }).collect();
        let hc = 50.0 + lignes.iter().sum::<f32>();
        let r = Rect::from_xywh(12.0, top + 82.0 - (1.0 - p) * 16.0, largeur, hc);
        c.save();
        c.save_layer_alpha(None, (p.min(1.0) * 255.0) as u32);
        ui::rrect(c, r, 16.0, self.theme.c("background-surface-higher"));
        self.hits.push((r, Action::Mb(MA::Neutre)));
        ui::label_vc(c, &self.text, "Filtrage des résultats…", r.left + 16.0, r.top, 47.0, self.st(18.0, 700, "text-strong"), r.width() - 32.0);
        ui::fill(c, Rect::from_xywh(r.left, r.top + 47.0, r.width(), 3.0), self.theme.c("background-mod-normal"));
        let mut y = r.top + 50.0;
        for (k, (ic, label, pre)) in FILTRES.iter().enumerate() {
            let lh = lignes[k];
            if k > 0 { ui::fill(c, Rect::from_xywh(r.left, y, r.width(), 0.8), self.theme.c("background-mod-subtle")); }
            self.icons.draw(c, ic, r.left + 16.0, y + lh / 2.0 - 11.0, 22.0, self.theme.c("icon-default"));
            let rect = Rect::from_xywh(r.left + 52.0, y, r.width() - 64.0, lh);
            let para = text::simple(&self.text, label, st, rect.width(), Some(2), TextAlign::Left);
            para.paint(c, skia_safe::Point::new(rect.left, y + (lh - para.height()) / 2.0));
            if ouvert { self.hits.push((Rect::from_xywh(r.left, y, r.width(), lh), Action::Mb(MA::Prefixe(pre)))); }
            y += lh;
        }
        c.restore();
        c.restore();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn membre(id: u64, pseudo: &str, nick: Option<&str>) -> Option<MItem> {
        Some(MItem::Member(Box::new(MemberRow { user: User { id: Id(id), username: pseudo.into(), ..Default::default() }, nick: nick.map(String::from), roles: vec![], status: "online".into(), activity: None })))
    }
    fn groupe(id: &str, count: u32) -> Option<MItem> { Some(MItem::Group { id: id.into(), count }) }

    fn liste() -> Vec<Option<MItem>> {
        vec![groupe("123", 1), membre(1, "alice", None), groupe("online", 0), membre(2, "bob", Some("Robert")), membre(3, "chloé", None),
             groupe("offline", 0), membre(4, "dan", None), None, None]
    }

    #[test]
    fn regroupement_et_effectifs() {
        let l = liste();
        // `groups` de l'événement prime sur `count`, puis sur les membres connus
        let decl: HashMap<String, u32> = [("online".to_string(), 12u32), ("offline".to_string(), 0)].into_iter().collect();
        let g = grouper(&l, &decl);
        assert_eq!(g.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["123", "online", "offline"]);
        assert_eq!(g.iter().map(|x| x.n).collect::<Vec<_>>(), [1, 12, 1]); // count=1 ; groups=12 ; connus=1
        assert_eq!(g[1].lignes, vec![3, 4]);
        assert_eq!(g[2].fantomes, 2);
        assert_eq!(g[2].lignes, vec![6]);
        // sans déclaration : effectif des membres connus
        assert_eq!(grouper(&l, &HashMap::new())[1].n, 2);
    }

    #[test]
    fn plage_non_chargee_en_tete() {
        let g = grouper(&[None, None, groupe("online", 5)], &HashMap::new());
        assert_eq!(g.len(), 2);
        assert_eq!((g[0].id.as_str(), g[0].fantomes), ("", 2));
        assert_eq!(g[1].n, 5);
        assert!(grouper(&[], &HashMap::new()).is_empty());
    }

    #[test]
    fn recherche_locale() {
        let l = liste();
        let g = grouper(&l, &HashMap::new());
        // pseudo du serveur, nom d'utilisateur, accents et casse ignorés
        let r = filtrer(&l, g.clone(), "robe");
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].id.as_str(), r[0].n, r[0].lignes.clone()), ("online", 1, vec![3]));
        assert_eq!(filtrer(&l, g.clone(), "CHLOE")[0].lignes, vec![4]);
        assert_eq!(filtrer(&l, g.clone(), "bob")[0].lignes, vec![3]);
        assert!(filtrer(&l, g.clone(), "zzz").is_empty());
        // champ vide : rien ne change
        assert_eq!(filtrer(&l, g.clone(), "  "), g);
        // les groupes vides disparaissent, les fantômes aussi pendant le filtrage
        assert!(filtrer(&l, g, "dan").iter().all(|x| x.fantomes == 0));
    }

    #[test]
    fn prefixes_de_filtres() {
        let attendus = ["from:", "in:", "has:", "mentions:", "during:", "before:", "after:", "authorType:"];
        assert_eq!(FILTRES.iter().map(|f| f.2).collect::<Vec<_>>(), attendus);
        assert_eq!(inserer_prefixe("", "from:"), "from:");
        assert_eq!(inserer_prefixe("salut", "has:"), "salut has:");
        assert_eq!(inserer_prefixe("salut ", "in:"), "salut in:");
        // les jetons de filtre ne servent pas au filtrage local des membres
        assert_eq!(terme_local("from:alice bob has:image"), "bob");
        assert_eq!(terme_local("AUTHORTYPE:bot"), "");
        assert_eq!(terme_local("bob"), "bob");
    }

    #[test]
    fn liste_locale_par_role_en_ligne_hors_ligne() {
        let mut st = phx_core::store::Store::default();
        let u = |id: u64, n: &str| Some(User { id: Id(id), username: n.into(), ..Default::default() });
        let m = |id: u64, n: &str, nick: Option<&str>, roles: Vec<u64>| Member { user: u(id, n), nick: nick.map(String::from), roles: roles.into_iter().map(Id).collect(), ..Default::default() };
        let role = |id: u64, pos: i32, hoist: bool| Role { id: Id(id), name: format!("r{id}"), position: pos, hoist, ..Default::default() };
        // rôles affichés 5 (haut) et 6 ; 7 n'est pas affiché séparément
        let g = Guild { id: Id(1), roles: vec![role(1, 0, false), role(6, 1, true), role(5, 2, true), role(7, 3, false)],
            members: vec![m(10, "zoe", None, vec![6, 5]), m(11, "bob", Some("Alain"), vec![6]), m(12, "chloe", None, vec![7]), m(13, "dan", None, vec![5]), m(14, "eve", None, vec![]), m(15, "ana", None, vec![])],
            ..Default::default() };
        for (id, s) in [(10, "online"), (11, "idle"), (12, "dnd"), (14, "online")] { st.presences.insert(Id(id), s.into()); }
        st.activities.insert(Id(14), vec![Activity { name: "Custom Status".into(), kind: 4, state: Some("En pause".into()), ..Default::default() }]);
        // le store a un nom plus récent pour eve
        st.users.insert(Id(14), User { id: Id(14), username: "eve".into(), global_name: Some("Ève".into()), ..Default::default() });
        let l = liste_locale(&g, &st);
        let vue: Vec<String> = l.iter().map(|i| match i {
            Some(MItem::Group { id, count }) => format!("[{id}:{count}]"),
            Some(MItem::Member(m)) => m.user.username.clone(),
            None => "?".into(),
        }).collect();
        // zoe sous son rôle affiché le plus haut (5) ; dan hors ligne malgré le rôle 5 ; tri par nom affiché (Alain < chloe < Ève)
        assert_eq!(vue, ["[5:1]", "zoe", "[6:1]", "bob", "[online:2]", "chloe", "eve", "[offline:2]", "ana", "dan"]);
        let Some(MItem::Member(e)) = &l[6] else { panic!() };
        assert_eq!((e.status.as_str(), e.activity.as_deref(), e.user.global_name.as_deref()), ("online", Some("En pause"), Some("Ève")));
        assert_eq!(en_ligne(&g, &st), 4);
        // les groupes se lisent comme ceux de l'op 37
        let gr = grouper(&l, &HashMap::new());
        assert_eq!(gr.iter().map(|x| (x.id.as_str(), x.n)).collect::<Vec<_>>(), [("5", 1), ("6", 1), ("online", 2), ("offline", 2)]);
        assert!(liste_locale(&Guild::default(), &st).is_empty());
    }

    #[test]
    fn titres_de_groupes() {
        let r = Role { id: Id(5), name: "Équipe".into(), unicode_emoji: Some("👑".into()), ..Default::default() };
        assert_eq!(titre_groupe("online", None), (None, "En ligne".to_string()));
        assert_eq!(titre_groupe("offline", None).1, "Hors ligne");
        assert_eq!(titre_groupe("5", Some(&r)), (Some("👑".to_string()), "Équipe".to_string()));
        assert_eq!(titre_groupe("9", None).1, "Membres");
    }

    #[test]
    fn medias_du_salon_tries() {
        let pj = |n: &str, t: Option<&str>| Attachment { id: Id(1), filename: n.into(), content_type: t.map(String::from), ..Default::default() };
        let msg = |id: u64, a: Vec<Attachment>| Message { id: Id(id), attachments: a, ..Default::default() };
        let l = medias_du_salon(&[msg(1, vec![pj("a.png", Some("image/png")), pj("doc.pdf", Some("application/pdf"))]), msg(2, vec![]), msg(3, vec![pj("v.mp4", None)])]);
        assert_eq!(l.iter().map(|v| (v.msg.0, v.video)).collect::<Vec<_>>(), [(3, true), (1, false)]);
    }
}
