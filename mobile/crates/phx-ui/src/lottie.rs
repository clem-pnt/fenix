//! Autocollants Lottie (format_type 3) : cache borné d'animations, rendu à l'instant courant.
//! La partie Skottie n'existe qu'avec la feature `lottie` (Skia avec skottie, Android) ;
//! le cache générique et le choix d'URL se testent sur le bureau.
use std::{collections::VecDeque, time::Instant};

/// Bornes du cache : nombre d'entrées et octets de JSON conservés.
const ENTREES_MAX: usize = 24;
const OCTETS_MAX: usize = 8 << 20;
/// Un fichier Lottie d'autocollant fait quelques dizaines de Ko : au-delà, refus.
#[cfg_attr(not(feature = "lottie"), allow(dead_code))]
const TAILLE_MAX: usize = 2 << 20;

/// Vrai si l'URL (hors requête) désigne un fichier Lottie.
#[cfg_attr(not(feature = "lottie"), allow(dead_code))]
pub(super) fn est_lottie(url: &str) -> bool {
    url.split('?').next().unwrap_or("").to_ascii_lowercase().ends_with(".json")
}

/// Instant de lecture (secondes) : boucle sur la durée ; 0 si l'animation est figée.
#[cfg_attr(not(feature = "lottie"), allow(dead_code))]
pub(super) fn instant(ecoule_s: f32, duree: f32, anime: bool) -> f32 {
    if !anime || duree <= 0.0 { 0.0 } else { ecoule_s % duree }
}

#[cfg_attr(not(feature = "lottie"), allow(dead_code))] // lus seulement avec la fonction « lottie »
struct Entree<A> {
    url: String,
    /// `None` : chargement en cours (ou échec si `echec`).
    anim: Option<A>,
    echec: bool,
    debut: Instant,
    poids: usize,
}

/// Résultat d'une demande de dessin.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
#[cfg_attr(not(feature = "lottie"), allow(dead_code))]
pub(super) enum Rendu { Charge, Dessine, Echec }

/// Cache LRU borné (nombre d'entrées et octets de JSON), générique pour les tests.
pub(super) struct Cache<A> {
    entrees: VecDeque<Entree<A>>,
    poids: usize,
}
impl<A> Default for Cache<A> { fn default() -> Self { Cache { entrees: VecDeque::new(), poids: 0 } } }

#[cfg_attr(not(feature = "lottie"), allow(dead_code))]
impl<A> Cache<A> {
    /// Vrai si l'URL est déjà connue (en cours, prête ou en échec).
    pub fn connue(&self, url: &str) -> bool { self.entrees.iter().any(|e| e.url == url) }
    pub fn len(&self) -> usize { self.entrees.len() }

    /// Note une demande en cours (évite les requêtes en double).
    pub fn attendre(&mut self, url: &str) {
        if !self.connue(url) { self.inserer(Entree { url: url.into(), anim: None, echec: false, debut: Instant::now(), poids: 0 }); }
    }

    /// Réponse du chargement : animation décodée (`None` : échec) et poids des octets.
    pub fn mettre(&mut self, url: &str, anim: Option<A>, poids: usize) {
        if let Some(i) = self.entrees.iter().position(|e| e.url == url) { let e = self.entrees.remove(i).unwrap(); self.poids -= e.poids; }
        self.inserer(Entree { url: url.into(), echec: anim.is_none(), anim, debut: Instant::now(), poids });
    }

    fn inserer(&mut self, e: Entree<A>) {
        self.poids += e.poids;
        self.entrees.push_back(e);
        while self.entrees.len() > ENTREES_MAX || (self.poids > OCTETS_MAX && self.entrees.len() > 1) {
            if let Some(v) = self.entrees.pop_front() { self.poids -= v.poids; }
        }
    }

    /// Sort l'entrée (rang LRU rafraîchi à la remise) : `None` si inconnue.
    fn prendre(&mut self, url: &str) -> Option<Entree<A>> {
        let i = self.entrees.iter().position(|e| e.url == url)?;
        self.entrees.remove(i)
    }
    fn rendre(&mut self, e: Entree<A>) { self.entrees.push_back(e); }
}

#[cfg(feature = "lottie")]
pub(super) type Lotties = Cache<skia_safe::skottie::Animation>;

#[cfg(feature = "lottie")]
impl Lotties {
    /// Réponse du chargement : octets du JSON, ou `None` en cas d'échec réseau.
    pub fn ajouter(&mut self, url: &str, octets: Option<&[u8]>) {
        let anim = octets.filter(|b| b.len() <= TAILLE_MAX).and_then(skia_safe::skottie::Animation::from_bytes)
            .filter(|a| { let s = a.size(); s.width > 0.0 && s.height > 0.0 });
        if anim.is_none() { eprintln!("lottie illisible : {}", url.split('?').next().unwrap_or("")); }
        self.mettre(url, anim, octets.map(|b| b.len()).unwrap_or(0));
    }

    /// Dessine l'animation dans `r` (ajustée, ratio conservé). `anime` faux : première image.
    pub fn dessiner(&mut self, c: &skia_safe::Canvas, r: skia_safe::Rect, url: &str, anime: bool) -> Rendu {
        let Some(e) = self.prendre(url) else { return Rendu::Charge };
        let res = match &e.anim {
            _ if e.echec => Rendu::Echec,
            None => Rendu::Charge,
            Some(a) => {
                let t = instant(e.debut.elapsed().as_secs_f32(), a.duration(), anime);
                a.seek_frame_time(t as f64);
                let s = a.size();
                let k = (r.width() / s.width).min(r.height() / s.height);
                let d = skia_safe::Rect::from_xywh(r.center_x() - s.width * k / 2.0, r.center_y() - s.height * k / 2.0, s.width * k, s.height * k);
                a.render(c, d);
                Rendu::Dessine
            }
        };
        self.rendre(e);
        res
    }

    /// Durée de l'animation (s) si elle est prête.
    pub fn duree(&self, url: &str) -> Option<f32> {
        self.entrees.iter().find(|e| e.url == url).and_then(|e| e.anim.as_ref()).map(|a| a.duration())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detecte_json() {
        assert!(est_lottie("https://fenix.example/stickers/1.json"));
        assert!(est_lottie("http://x/stickers/1.JSON?size=160"));
        assert!(!est_lottie("http://x/stickers/1.png"));
    }
    #[test]
    fn boucle_et_figee() {
        assert_eq!(instant(2.5, 2.0, true), 0.5);
        assert_eq!(instant(2.5, 2.0, false), 0.0);
        assert_eq!(instant(1.0, 0.0, true), 0.0);
    }
    #[test]
    fn cache_borne_et_echec() {
        let mut l: Cache<u8> = Cache::default();
        l.attendre("a");
        assert!(l.connue("a"));
        l.mettre("a", Some(1), 10);
        l.mettre("b", None, 0);
        assert!(l.connue("b"));
        for i in 0..40 { l.mettre(&format!("u{i}"), Some(1), 10); }
        assert_eq!(l.len(), ENTREES_MAX);
        assert!(!l.connue("a"));
        assert!(l.connue("u39"));
    }
    #[test]
    fn cache_borne_en_octets() {
        let mut l: Cache<u8> = Cache::default();
        for i in 0..5 { l.mettre(&format!("g{i}"), Some(1), OCTETS_MAX / 2); }
        assert_eq!(l.len(), 2);
        assert!(l.connue("g4") && !l.connue("g0"));
    }
    #[test]
    fn lru_rafraichi() {
        let mut l: Cache<u8> = Cache::default();
        for i in 0..ENTREES_MAX { l.mettre(&format!("u{i}"), Some(1), 1); }
        let e = l.prendre("u0").unwrap(); l.rendre(e);
        l.mettre("nouveau", Some(1), 1);
        assert!(l.connue("u0") && !l.connue("u1"));
    }
}
