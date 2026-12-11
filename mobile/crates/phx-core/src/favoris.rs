//! Favoris (serveur virtuel « Favoris » du rail) : logique pure sur la liste lue dans `PreloadedUserSettings.favorites`
//! (voir `proto::Favori`). Aucune écriture ici : l'appelant envoie la liste COMPLÈTE modifiée à `Command::SetFavoris`.
//!
//! Disposition (comme l'appli officielle) : d'abord les salons favoris hors catégorie, puis les catégories dans l'ordre
//! de leur `position`, chacune avec ses salons dans l'ordre de leur `position`. Les positions ne sont jamais renumérotées
//! en bloc : seule l'entrée touchée change (les autres gardent leurs octets d'origine à l'écriture).
//! Supposé (non vu dans la doc) : l'identifiant d'une catégorie est un flocon généré par le client ; supprimer une
//! catégorie remet ses salons hors catégorie.
use crate::proto::{Favori, FAV_CATEGORIE, FAV_SALON};

/// Un bloc d'affichage : `categorie` vide = salons hors catégorie (toujours en premier).
#[derive(Clone, Debug, PartialEq)]
pub struct Groupe { pub categorie: Option<Favori>, pub salons: Vec<Favori> }

fn tri(mut v: Vec<(usize, &Favori)>) -> Vec<Favori> {
    v.sort_by_key(|(i, f)| (f.position, *i));
    v.into_iter().map(|(_, f)| f.clone()).collect()
}

/// Entrées à afficher, dans l'ordre. Un salon dont la catégorie n'existe pas est affiché hors catégorie ; les entrées
/// de type inconnu sont ignorées (mais jamais perdues : elles restent dans la liste).
pub fn groupes(liste: &[Favori]) -> Vec<Groupe> {
    let cats: Vec<(usize, &Favori)> = liste.iter().enumerate().filter(|(_, f)| f.genre == FAV_CATEGORIE).collect();
    let est_cat = |id: u64| cats.iter().any(|(_, c)| c.id == id);
    let libres: Vec<(usize, &Favori)> = liste.iter().enumerate().filter(|(_, f)| f.genre == FAV_SALON && (f.parent == 0 || !est_cat(f.parent))).collect();
    let mut out = vec![Groupe { categorie: None, salons: tri(libres) }];
    for c in tri(cats.clone()) {
        let enfants: Vec<(usize, &Favori)> = liste.iter().enumerate().filter(|(_, f)| f.genre == FAV_SALON && f.parent == c.id).collect();
        out.push(Groupe { categorie: Some(c), salons: tri(enfants) });
    }
    out
}

/// Vrai si ce salon (ou MP) est en favori.
pub fn est_favori(liste: &[Favori], canal: u64) -> bool { liste.iter().any(|f| f.id == canal && f.genre == FAV_SALON) }

fn suivante(liste: &[Favori], genre: u64, parent: u64) -> u32 {
    liste.iter().filter(|f| f.genre == genre && (genre == FAV_CATEGORIE || f.parent == parent)).map(|f| f.position).max().map_or(0, |m| m.saturating_add(1))
}

/// Ajoute un salon en fin de la catégorie `parent` (0 : hors catégorie). Faux s'il y est déjà ou si `parent` n'est pas une catégorie.
pub fn ajouter(liste: &mut Vec<Favori>, canal: u64, parent: u64) -> bool {
    if canal == 0 || liste.iter().any(|f| f.id == canal) { return false; }
    if parent != 0 && !liste.iter().any(|f| f.id == parent && f.genre == FAV_CATEGORIE) { return false; }
    let position = suivante(liste, FAV_SALON, parent);
    liste.push(Favori { id: canal, genre: FAV_SALON, position, parent, ..Default::default() });
    true
}

/// Retire un salon des favoris (jamais une catégorie).
pub fn retirer(liste: &mut Vec<Favori>, canal: u64) -> bool {
    let n = liste.len();
    liste.retain(|f| !(f.id == canal && f.genre == FAV_SALON));
    liste.len() != n
}

/// Ajoute (hors catégorie) ou retire : sert à l'étoile du menu d'un salon.
pub fn basculer(liste: &mut Vec<Favori>, canal: u64) -> bool {
    if est_favori(liste, canal) { retirer(liste, canal) } else { ajouter(liste, canal, 0) }
}

/// Déplace un salon favori en fin de la catégorie `parent` (0 : hors catégorie). Faux si rien ne change.
pub fn deplacer(liste: &mut [Favori], canal: u64, parent: u64) -> bool {
    if parent != 0 && !liste.iter().any(|f| f.id == parent && f.genre == FAV_CATEGORIE) { return false; }
    let Some(i) = liste.iter().position(|f| f.id == canal && f.genre == FAV_SALON) else { return false };
    if liste[i].parent == parent { return false; }
    let position = suivante(liste, FAV_SALON, parent);
    liste[i].parent = parent; liste[i].position = position;
    true
}

/// Identifiant neuf pour une catégorie : flocon (ms depuis 2015, 22 bits aléatoires), jamais déjà utilisé.
pub fn nouvel_id(liste: &[Favori], maintenant_ms: u64, alea: u64) -> u64 {
    let mut id = (maintenant_ms.saturating_sub(1_420_070_400_000) << 22) | (alea & 0x3f_ffff);
    while id == 0 || liste.iter().any(|f| f.id == id) { id += 1; }
    id
}

/// Crée une catégorie en dernière position. Faux si le nom est vide.
pub fn creer_categorie(liste: &mut Vec<Favori>, id: u64, nom: &str) -> bool {
    let nom = nom.trim();
    if nom.is_empty() || liste.iter().any(|f| f.id == id) { return false; }
    let position = suivante(liste, FAV_CATEGORIE, 0);
    liste.push(Favori { id, surnom: nom.to_string(), genre: FAV_CATEGORIE, position, ..Default::default() });
    true
}

/// Renomme une catégorie. Faux si le nom est vide, inconnu ou inchangé.
pub fn renommer_categorie(liste: &mut [Favori], id: u64, nom: &str) -> bool {
    let nom = nom.trim();
    match liste.iter_mut().find(|f| f.id == id && f.genre == FAV_CATEGORIE) {
        Some(c) if !nom.is_empty() && c.surnom != nom => { c.surnom = nom.to_string(); true }
        _ => false,
    }
}

/// Supprime une catégorie ; ses salons restent en favoris, hors catégorie (à la suite).
pub fn supprimer_categorie(liste: &mut Vec<Favori>, id: u64) -> bool {
    if !liste.iter().any(|f| f.id == id && f.genre == FAV_CATEGORIE) { return false; }
    let enfants: Vec<u64> = groupes(liste).into_iter().find(|g| g.categorie.as_ref().is_some_and(|c| c.id == id)).map(|g| g.salons.iter().map(|s| s.id).collect()).unwrap_or_default();
    liste.retain(|f| f.id != id);
    for e in enfants { deplacer(liste, e, 0); }
    // salons dont la catégorie portait cet identifiant mais de type inconnu : on les détache aussi
    for f in liste.iter_mut() { if f.parent == id { f.parent = 0; } }
    true
}

/// Replie ou déplie une catégorie.
pub fn replier(liste: &mut [Favori], id: u64, replie: bool) -> bool {
    match liste.iter_mut().find(|f| f.id == id && f.genre == FAV_CATEGORIE) {
        Some(c) if c.replie != replie => { c.replie = replie; true }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn salon(id: u64, position: u32, parent: u64) -> Favori { Favori { id, genre: FAV_SALON, position, parent, ..Default::default() } }
    fn cat(id: u64, nom: &str, position: u32) -> Favori { Favori { id, surnom: nom.into(), genre: FAV_CATEGORIE, position, ..Default::default() } }
    fn ids(g: &Groupe) -> Vec<u64> { g.salons.iter().map(|s| s.id).collect() }

    #[test]
    fn ordre_libres_puis_categories_par_position() {
        // l'ordre dans la liste (ordre de la map) n'a pas d'importance : seule la position compte
        let l = vec![salon(5, 2, 20), cat(20, "B", 1), salon(1, 3, 0), salon(2, 1, 0), cat(10, "A", 0), salon(3, 1, 10), salon(4, 0, 10), salon(6, 0, 99)];
        let g = groupes(&l);
        assert_eq!(g.len(), 3);
        assert_eq!((g[0].categorie.clone(), ids(&g[0])), (None, vec![6, 2, 1]), "hors catégorie ; salon d'une catégorie absente inclus");
        assert_eq!(g[1].categorie.as_ref().unwrap().id, 10); assert_eq!(ids(&g[1]), vec![4, 3]);
        assert_eq!(g[2].categorie.as_ref().unwrap().id, 20); assert_eq!(ids(&g[2]), vec![5]);
        // à position égale : ordre de la liste
        let l = vec![salon(9, 1, 0), salon(8, 1, 0)];
        assert_eq!(ids(&groupes(&l)[0]), vec![9, 8]);
        // genre inconnu ignoré à l'affichage
        let l = vec![Favori { id: 3, genre: 7, ..Default::default() }, salon(4, 0, 0)];
        assert_eq!(ids(&groupes(&l)[0]), vec![4]);
    }

    #[test]
    fn ajouter_retirer_basculer_deplacer() {
        let mut l = vec![cat(10, "A", 0), salon(1, 4, 10)];
        assert!(ajouter(&mut l, 2, 10));
        assert_eq!(l[2].position, 5, "à la suite de la catégorie");
        assert!(!ajouter(&mut l, 2, 0), "déjà favori");
        assert!(!ajouter(&mut l, 3, 77), "catégorie inconnue");
        assert!(ajouter(&mut l, 3, 0));
        assert_eq!((l[3].position, l[3].parent), (0, 0));
        assert!(deplacer(&mut l, 3, 10));
        assert_eq!((l[3].parent, l[3].position), (10, 6));
        assert!(!deplacer(&mut l, 3, 10));
        assert!(deplacer(&mut l, 3, 0));
        assert!(basculer(&mut l, 3) && !est_favori(&l, 3));
        assert!(basculer(&mut l, 3) && est_favori(&l, 3));
        assert!(!retirer(&mut l, 10), "une catégorie n'est pas un salon");
        assert!(retirer(&mut l, 1) && !est_favori(&l, 1));
    }

    #[test]
    fn categories() {
        let mut l = vec![salon(1, 0, 0)];
        assert!(!creer_categorie(&mut l, 50, "  "));
        assert!(creer_categorie(&mut l, 50, " MP "));
        assert!(creer_categorie(&mut l, 51, "Projets"));
        assert_eq!((l[1].position, l[2].position, l[1].surnom.as_str()), (0, 1, "MP"));
        assert!(ajouter(&mut l, 2, 51) && ajouter(&mut l, 3, 51));
        assert!(renommer_categorie(&mut l, 51, "Autre") && !renommer_categorie(&mut l, 51, "Autre") && !renommer_categorie(&mut l, 1, "x"));
        assert!(replier(&mut l, 51, true) && !replier(&mut l, 51, true) && l.iter().find(|f| f.id == 51).unwrap().replie);
        // suppression : les salons restent, hors catégorie, à la suite
        assert!(supprimer_categorie(&mut l, 51));
        assert!(!l.iter().any(|f| f.id == 51));
        let g = groupes(&l);
        assert_eq!(ids(&g[0]), vec![1, 2, 3]);
        assert!(!supprimer_categorie(&mut l, 51));
    }

    #[test]
    fn identifiant_neuf_unique() {
        let l = vec![cat(((1_700_000_000_000u64 - 1_420_070_400_000) << 22) | 5, "x", 0)];
        let id = nouvel_id(&l, 1_700_000_000_000, 5);
        assert!(!l.iter().any(|f| f.id == id) && id > 1 << 53);
    }
}
