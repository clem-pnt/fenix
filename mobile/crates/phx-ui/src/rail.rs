//! Rail des serveurs : glisser-déposer (réordonner, créer un dossier, entrer dans / sortir d'un dossier)
//! et paramètres d'un dossier. La logique de dépôt est pure (testée) ; l'écriture des réglages protobuf
//! (`guild_folders`) passe par `Command::SetGuildFolders`, une seule requête temporisée après le dépôt.
use super::*;

/// Élément du rail qu'on déplace ou qu'on vise : un serveur ou un dossier (par son identifiant).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Elem { Serveur(Id), Dossier(i64) }

/// Où tomberait l'élément déplacé.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Cible {
    /// Au premier niveau, juste avant cet élément (`None` : en fin de rail).
    Avant(Option<Elem>),
    /// Sur un serveur isolé : crée un dossier contenant les deux.
    SurServeur(Id),
    /// Dans un dossier, avant ce serveur (`None` : à la fin).
    DansDossier { id: i64, avant: Option<Id> },
}

/// Zone du rail de la dernière image (coordonnées sans l'écartement du glisser).
#[derive(Clone, Copy, Debug)]
pub(crate) enum Zone { Haut(Elem, bool), Enfant(i64, Id) }

/// État du glisser en cours.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Glisse { pub elem: Elem, pub sx: f32, pub sy: f32, pub x: f32, pub y: f32, pub bouge: bool, pub cible: Option<Cible> }

fn cle(f: &GuildFolder) -> Elem { match f.id { Some(i) => Elem::Dossier(i), None => Elem::Serveur(f.guild_ids[0]) } }

/// Applique un dépôt à la liste des dossiers du rail. Faux (et liste inchangée) si le dépôt est sans effet ou invalide.
pub(crate) fn deposer(layout: &mut Vec<GuildFolder>, e: Elem, c: Cible, nouvel_id: i64) -> bool {
    let avant = layout.clone();
    let mut v: Vec<GuildFolder> = layout.iter().filter(|f| !f.guild_ids.is_empty()).cloned().collect();
    // 1. retire l'élément de sa place
    let entree = match e {
        Elem::Dossier(i) => {
            let Some(p) = v.iter().position(|f| f.id == Some(i)) else { return false };
            v.remove(p)
        }
        Elem::Serveur(g) => {
            let Some(p) = v.iter().position(|f| f.guild_ids.contains(&g)) else { return false };
            if v[p].id.is_none() || v[p].guild_ids.len() == 1 { let f = v.remove(p); if f.id.is_none() { f } else { GuildFolder { id: None, name: None, color: None, guild_ids: vec![g] } } }
            else { v[p].guild_ids.retain(|x| *x != g); GuildFolder { id: None, name: None, color: None, guild_ids: vec![g] } }
        }
    };
    // 2. l'insère
    let ok = match c {
        Cible::Avant(k) => {
            let p = k.and_then(|k| v.iter().position(|f| cle(f) == k)).unwrap_or(v.len());
            if k.is_some() && p == v.len() { false } else { v.insert(p, entree); true }
        }
        Cible::SurServeur(t) => {
            let Elem::Serveur(g) = e else { return false };
            if t == g { return false; }
            match v.iter().position(|f| f.guild_ids.contains(&t)) {
                Some(p) if v[p].id.is_none() => { v[p] = GuildFolder { id: Some(nouvel_id), name: None, color: None, guild_ids: vec![t, g] }; true }
                Some(p) => { let i = v[p].guild_ids.iter().position(|x| *x == t).unwrap_or(0); v[p].guild_ids.insert(i, g); true }
                None => false,
            }
        }
        Cible::DansDossier { id, avant: a } => {
            let Elem::Serveur(g) = e else { return false };
            match v.iter().position(|f| f.id == Some(id)) {
                Some(p) => { let i = a.and_then(|a| v[p].guild_ids.iter().position(|x| *x == a)).unwrap_or(v[p].guild_ids.len()); v[p].guild_ids.insert(i, g); true }
                None => false,
            }
        }
    };
    let sig = |l: &[GuildFolder]| l.iter().map(|f| (f.id, f.name.clone(), f.color, f.guild_ids.clone())).collect::<Vec<_>>();
    if !ok || sig(&v) == sig(&avant) { return false; }
    *layout = v;
    true
}

/// Cible du dépôt sous le doigt (ordonnée `y`), d'après les zones de la dernière image.
pub(crate) fn cible_pour(zones: &[(Rect, Zone)], e: Elem, y: f32) -> Option<Cible> {
    let suivant_haut = |apres: usize| zones.iter().skip(apres + 1).find_map(|(_, z)| match z { Zone::Haut(k, _) => Some(*k), _ => None });
    for (i, (r, z)) in zones.iter().enumerate() {
        if y < r.top || y >= r.bottom { continue; }
        let moitie = y < (r.top + r.bottom) / 2.0;
        match *z {
            Zone::Haut(k, true) => {
                if k == e { return None; }
                if let (Elem::Serveur(_), Elem::Serveur(t)) = (e, k) {
                    if y > r.top + r.height() * 0.25 && y < r.bottom - r.height() * 0.25 { return Some(Cible::SurServeur(t)); }
                }
                return Some(Cible::Avant(if moitie { Some(k) } else { suivant_haut(i) }));
            }
            Zone::Haut(k, false) => {
                // dossier : bande haute = avant lui ; reste de l'en-tête = entrer dedans (serveur) ou avant/après (dossier)
                let Elem::Dossier(id) = k else { return None };
                if k == e { return None; }
                let en_tete = y < r.top + 48.0;
                if en_tete && y < r.top + 12.0 { return Some(Cible::Avant(Some(k))); }
                return Some(match e {
                    Elem::Serveur(_) => Cible::DansDossier { id, avant: None },
                    Elem::Dossier(_) => Cible::Avant(if moitie { Some(k) } else { suivant_haut(i) }),
                });
            }
            Zone::Enfant(id, g) => {
                if e == Elem::Serveur(g) { return None; }
                let apres = zones.iter().skip(i + 1).find_map(|(_, z)| match z { Zone::Enfant(f, x) if *f == id => Some(*x), _ => None });
                return Some(match e {
                    Elem::Serveur(_) => Cible::DansDossier { id, avant: if moitie { Some(g) } else { apres } },
                    Elem::Dossier(_) => Cible::Avant(None),
                });
            }
        }
    }
    // entre deux éléments : avant le premier élément situé plus bas
    let k = zones.iter().find_map(|(r, z)| match z { Zone::Haut(k, _) if r.top >= y => Some(*k), _ => None });
    if k == Some(e) { return None; }
    Some(Cible::Avant(k))
}

/// Hauteur d'un dossier (0 = fermé : une case ; 1 = ouvert : en-tête + serveurs + marge).
pub(crate) fn hauteur_dossier(t: f32, n: usize, btn: f32, pitch: f32) -> f32 { btn + t.clamp(0.0, 1.0) * (n as f32 * pitch + 6.0) }

/// Les (au plus) quatre premiers serveurs, affichés en miniature sur un dossier fermé.
pub(crate) fn apercu(guilds: &[Id]) -> Vec<Id> { guilds.iter().take(4).copied().collect() }

/// Non-lu et mentions cumulés des serveurs d'un dossier.
pub(crate) fn cumul(guilds: &[Id], f: impl Fn(Id) -> (bool, u32)) -> (bool, u32) {
    guilds.iter().fold((false, 0), |(u, m), g| { let (a, b) = f(*g); (u || a, m + b) })
}

/// Bascule l'état ouvert/fermé d'un dossier ; renvoie vrai s'il est désormais ouvert.
pub(crate) fn basculer(ouverts: &mut Vec<i64>, id: i64) -> bool {
    if let Some(p) = ouverts.iter().position(|x| *x == id) { ouverts.remove(p); false } else { ouverts.push(id); true }
}

pub(crate) const COULEURS: [u32; 8] = [0xff4d2e, 0xffb02e, 0xe76f51, 0x2a9d8f, 0x8e5cf7, 0xe9a03b, 0x3b82f6, 0xd6457a];
const NOM_MAX: usize = 32;

impl App {
    /// Avancement de l'ouverture d'un dossier (0 fermé, 1 ouvert) : le ressort suit l'état mémorisé.
    pub(crate) fn dossier_t(&mut self, id: i64) -> f32 {
        let cible = if self.gui.dossiers_ouverts.contains(&id) { 1.0 } else { 0.0 };
        let sp = self.gui.dossier_anim.entry(id).or_insert_with(|| Spring::new(cible));
        sp.target = cible;
        sp.value.clamp(0.0, 1.0)
    }

    pub(crate) fn rail_limiter(&mut self) {
        self.emo_limiter();
        if let Focus::DossierNom = self.focus {
            if let Some((fin, _)) = self.gui.dossier_nom.char_indices().nth(NOM_MAX) { self.gui.dossier_nom.truncate(fin); }
        }
    }

    /// Identifiant d'un nouveau dossier : unique parmi les dossiers existants (comme l'officiel : entier aléatoire).
    fn nouvel_id_dossier(&self) -> i64 {
        let mut i = (time::now_ms() & 0x7fff_ffff) + 1;
        while self.store.folders.iter().any(|f| f.id == Some(i)) { i += 1; }
        i
    }

    /// Programme l'écriture (une seule requête, 800 ms après le dernier changement).
    pub(crate) fn rail_programmer_ecriture(&mut self) { self.gui.ecrire_a = Some(std::time::Instant::now() + std::time::Duration::from_millis(800)); }

    /// Envoie la liste actuelle des dossiers si l'échéance est passée. Vrai tant qu'une écriture est en attente.
    pub(crate) fn rail_ecriture_step(&mut self) -> bool {
        let Some(t) = self.gui.ecrire_a else { return false };
        if std::time::Instant::now() < t { return true; }
        self.gui.ecrire_a = None;
        let layout: Vec<GuildFolder> = self.store.folders.iter().filter(|f| !f.guild_ids.is_empty()).cloned().collect();
        let connus: Vec<Id> = self.store.guilds.iter().map(|g| g.id).collect();
        self.cmd(Command::SetGuildFolders { layout, connus });
        false
    }

    /// Réglages protobuf reçus ou écrits : le rail suit (sauf si un changement local attend d'être écrit).
    pub(crate) fn rail_settings_event(&mut self, b: &[u8]) {
        if self.gui.ecrire_a.is_some() || self.gui.glisse.is_some() { return; }
        if let Some(d) = phx_core::proto::lire_dossiers(b) {
            self.store.folders = phx_core::store::dossiers_du_proto(&self.store.guilds, d);
            self.store.version += 1;
        }
    }

    /// Entrées pendant un glisser : l'icône suit le doigt, le dépôt applique la cible. Vrai si l'entrée est consommée.
    pub(crate) fn rail_input(&mut self, i: Input) -> bool {
        let Some(mut g) = self.gui.glisse else { return false };
        match i {
            Input::Move { x, y } => {
                g.x = x; g.y = y;
                if (x - g.sx).abs() > 8.0 || (y - g.sy).abs() > 8.0 { g.bouge = true; }
                // dock horizontal : zones transposées (voir home.rs), on vise selon l'abscisse
                g.cible = if g.bouge { cible_pour(&self.gui.zones, g.elem, x) } else { None };
                self.gui.glisse = Some(g);
                true
            }
            Input::Up { .. } => {
                self.gui.glisse = None; self.ptr = None; self.ux.long_fired = false; self.sc_guilds.dragging = false;
                if !g.bouge {
                    match g.elem { Elem::Serveur(s) => self.menus_popup(s, g.sy), Elem::Dossier(f) => self.guild_act(guild::GA::OpenFolder(f)) }
                } else if let Some(c) = g.cible {
                    let mut l = self.store.folders.clone();
                    let id = self.nouvel_id_dossier();
                    if deposer(&mut l, g.elem, c, id) { self.store.folders = l; self.store.version += 1; self.rail_programmer_ecriture(); }
                }
                true
            }
            Input::Cancel => { self.gui.glisse = None; self.ptr = None; self.ux.long_fired = false; self.sc_guilds.dragging = false; true }
            _ => false,
        }
    }

    /// Cible du glisser en cours pour l'affichage (écartement, surbrillance).
    pub(crate) fn rail_cible(&self) -> Option<Cible> { self.gui.glisse.and_then(|g| g.cible) }

    /// Icône flottante sous le doigt.
    pub(crate) fn draw_rail_glisse(&mut self, c: &Canvas) {
        let Some(g) = self.gui.glisse.filter(|g| g.bouge) else { return };
        let r = Rect::from_xywh(g.x - 28.0, g.y - 28.0, 56.0, 56.0);
        ui::shadow(c, r, 15.0, Color::from_argb(110, 0, 0, 0), 16.0, 4.0);
        match g.elem {
            Elem::Serveur(id) => { if let Some(gu) = self.store.guild(id).cloned() { self.guild_icon_pub(c, &gu, r); } }
            Elem::Dossier(id) => {
                ui::rrect(c, r, 16.0, self.theme.c("ig-surface2"));
                let col = self.store.folders.iter().find(|f| f.id == Some(id)).and_then(|f| f.color).map(ui::rgb).unwrap_or(self.theme.c("background-brand"));
                let ic = if self.icons.has("FolderIcon") { "FolderIcon" } else { "ChatIcon" };
                self.icons.draw(c, ic, r.left + 14.0, r.top + 14.0, 28.0, col);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn s(g: u64) -> GuildFolder { GuildFolder { id: None, name: None, color: None, guild_ids: vec![Id(g)] } }
    fn d(i: i64, ids: &[u64]) -> GuildFolder { GuildFolder { id: Some(i), name: Some("N".into()), color: Some(7), guild_ids: ids.iter().map(|x| Id(*x)).collect() } }
    fn ids(l: &[GuildFolder]) -> Vec<(Option<i64>, Vec<u64>)> { l.iter().map(|f| (f.id, f.guild_ids.iter().map(|g| g.0).collect())).collect() }

    #[test]
    fn ouvrir_fermer_un_dossier() {
        let mut o: Vec<i64> = vec![];
        assert!(basculer(&mut o, 5));
        assert!(basculer(&mut o, 6));
        assert_eq!(o, vec![5, 6]);
        assert!(!basculer(&mut o, 5));
        assert_eq!(o, vec![6]);
    }
    #[test]
    fn hauteur_miniatures_et_cumul() {
        assert_eq!(hauteur_dossier(0.0, 3, 48.0, 60.0), 48.0);
        assert_eq!(hauteur_dossier(1.0, 3, 48.0, 60.0), 48.0 + 186.0);
        assert_eq!(hauteur_dossier(2.0, 3, 48.0, 60.0), 48.0 + 186.0);
        assert_eq!(apercu(&[Id(1), Id(2), Id(3), Id(4), Id(5)]), vec![Id(1), Id(2), Id(3), Id(4)]);
        assert_eq!(apercu(&[Id(1)]), vec![Id(1)]);
        assert_eq!(cumul(&[Id(1), Id(2), Id(3)], |g| (g.0 == 2, g.0 as u32 * 2)), (true, 12));
        assert_eq!(cumul(&[], |_| (true, 1)), (false, 0));
    }
    #[test]
    fn reordonner_un_serveur() {
        let mut l = vec![s(1), s(2), s(3), s(4)];
        assert!(deposer(&mut l, Elem::Serveur(Id(4)), Cible::Avant(Some(Elem::Serveur(Id(2)))), 9));
        assert_eq!(ids(&l), vec![(None, vec![1]), (None, vec![4]), (None, vec![2]), (None, vec![3])]);
        assert!(deposer(&mut l, Elem::Serveur(Id(1)), Cible::Avant(None), 9));
        assert_eq!(ids(&l).last().unwrap().1, vec![1]);
        assert!(!deposer(&mut l, Elem::Serveur(Id(1)), Cible::Avant(None), 9), "déjà en fin : sans effet");
    }
    #[test]
    fn creer_un_dossier_en_deposant_sur_un_serveur() {
        let mut l = vec![s(1), s(2), s(3)];
        assert!(deposer(&mut l, Elem::Serveur(Id(3)), Cible::SurServeur(Id(1)), 55));
        assert_eq!(ids(&l), vec![(Some(55), vec![1, 3]), (None, vec![2])]);
        assert!(!deposer(&mut l, Elem::Serveur(Id(2)), Cible::SurServeur(Id(2)), 56));
    }
    #[test]
    fn entrer_sortir_et_dissoudre() {
        let mut l = vec![d(10, &[1, 2]), s(3), s(4)];
        assert!(deposer(&mut l, Elem::Serveur(Id(3)), Cible::DansDossier { id: 10, avant: Some(Id(2)) }, 9));
        assert_eq!(ids(&l), vec![(Some(10), vec![1, 3, 2]), (None, vec![4])]);
        assert!(deposer(&mut l, Elem::Serveur(Id(2)), Cible::Avant(None), 9));
        assert_eq!(ids(&l), vec![(Some(10), vec![1, 3]), (None, vec![4]), (None, vec![2])]);
        // sortir le dernier serveur d'un dossier le supprime
        let mut m = vec![d(10, &[1]), s(2)];
        assert!(deposer(&mut m, Elem::Serveur(Id(1)), Cible::Avant(None), 9));
        assert_eq!(ids(&m), vec![(None, vec![2]), (None, vec![1])]);
        // un serveur d'un dossier déposé sur un serveur isolé : nouveau dossier, ancien dossier conservé
        let mut n = vec![d(10, &[1, 2]), s(3)];
        assert!(deposer(&mut n, Elem::Serveur(Id(2)), Cible::SurServeur(Id(3)), 77));
        assert_eq!(ids(&n), vec![(Some(10), vec![1]), (Some(77), vec![3, 2])]);
    }
    #[test]
    fn deplacer_un_dossier_garde_nom_et_couleur() {
        let mut l = vec![s(1), d(10, &[2, 3]), s(4)];
        assert!(deposer(&mut l, Elem::Dossier(10), Cible::Avant(None), 9));
        assert_eq!(ids(&l), vec![(None, vec![1]), (None, vec![4]), (Some(10), vec![2, 3])]);
        assert_eq!(l[2].name.as_deref(), Some("N")); assert_eq!(l[2].color, Some(7));
        assert!(!deposer(&mut l, Elem::Dossier(10), Cible::DansDossier { id: 10, avant: None }, 9), "un dossier n'entre pas dans un dossier");
        assert!(!deposer(&mut l, Elem::Dossier(10), Cible::SurServeur(Id(1)), 9));
    }
    #[test]
    fn cible_sous_le_doigt() {
        let r = |t: f32, h: f32| Rect::from_xywh(0.0, t, 56.0, h);
        let z = vec![
            (r(0.0, 60.0), Zone::Haut(Elem::Serveur(Id(1)), true)),
            (r(60.0, 54.0), Zone::Enfant(10, Id(2))), (r(114.0, 54.0), Zone::Enfant(10, Id(3))),
            (r(60.0, 130.0), Zone::Haut(Elem::Dossier(10), false)),
            (r(200.0, 60.0), Zone::Haut(Elem::Serveur(Id(4)), true)),
        ];
        // milieu d'un serveur isolé : dossier
        assert_eq!(cible_pour(&z, Elem::Serveur(Id(4)), 30.0), Some(Cible::SurServeur(Id(1))));
        // haut d'un serveur : avant lui ; bas : avant le suivant
        assert_eq!(cible_pour(&z, Elem::Serveur(Id(4)), 3.0), Some(Cible::Avant(Some(Elem::Serveur(Id(1))))));
        assert_eq!(cible_pour(&z, Elem::Serveur(Id(1)), 255.0), Some(Cible::Avant(None)));
        // sur un enfant : dans le dossier, avant lui
        assert_eq!(cible_pour(&z, Elem::Serveur(Id(1)), 70.0), Some(Cible::DansDossier { id: 10, avant: Some(Id(2)) }));
        assert_eq!(cible_pour(&z, Elem::Serveur(Id(1)), 160.0), Some(Cible::DansDossier { id: 10, avant: None }));
        // sur soi-même : rien
        assert_eq!(cible_pour(&z, Elem::Serveur(Id(4)), 230.0), None);
    }
}
