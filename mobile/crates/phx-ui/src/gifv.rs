//! GIF vidéo (embeds `gifv` : un mp4 muet lu en boucle) et choix des URL vidéo.
//! L'UI ne décode rien : la plateforme (Android : MediaCodec, Gifv.java) reçoit `GifvStart`/`GifvStop`
//! et renvoie des images RGBA par `App::gifv_frame`. Seuls les éléments visibles tournent (au plus
//! `LECTURES_MAX` à la fois) ; dès qu'un GIF sort de l'écran il est arrêté. On ne garde qu'une image
//! par source (dernière décodée), dans un cache borné ; le mp4 est mis en cache disque par `FetchMedia`.
//! Sans décodeur (bureau, faux backend), `actif` reste faux et la vignette fixe reste affichée.
use skia_safe::{AlphaType, ColorType, Data, Image, ImageInfo};
use std::{collections::VecDeque, path::{Path, PathBuf}};

pub(crate) const LECTURES_MAX: usize = 3;
const SOURCES_MAX: usize = 32;
/// Taille maximale du dossier des médias téléchargés avant purge (plus anciens d'abord).
pub(crate) const CACHE_DISQUE_MAX: u64 = 192 << 20;

/// Vrai si le chemin de l'URL (hors paramètres) désigne un fichier vidéo lisible par Android.
pub(crate) fn est_video(url: &str) -> bool {
    let chemin = url.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase();
    [".mp4", ".webm", ".mov", ".m4v"].iter().any(|e| chemin.ends_with(e))
}

/// Hôtes de médias Discord (CDN et proxy) : seuls ceux-ci sont contactés sans passer par le proxy.
pub(crate) fn hote_discord(url: &str) -> bool {
    let Some(reste) = url.strip_prefix("https://") else { return false };
    let hote = reste.split(['/', '?', '#']).next().unwrap_or("");
    hote == "cdn.discordapp.com" || hote == "media.discordapp.net" || (hote.ends_with(".discordapp.net") && hote.starts_with("images-ext-"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Etat { Telechargement, Pret, Lecture, Echec }

struct Entree {
    url: String,
    etat: Etat,
    chemin: Option<PathBuf>,
    image: Option<Image>,
    /// Numéro de la dernière image dessinée où l'élément était visible.
    vu: u64,
}

/// Demande à la plateforme : démarrer ou arrêter le décodage d'une source.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Ordre { Demarrer { url: String, chemin: String }, Arreter { url: String } }

#[derive(Default)]
pub(crate) struct Gifvs {
    /// La plateforme sait décoder les vidéos.
    pub actif: bool,
    entrees: VecDeque<Entree>,
    passe: u64,
    ordres: Vec<Ordre>,
}

impl Gifvs {
    pub fn debut_image(&mut self) { self.passe += 1; }

    /// Signale qu'une source est visible. Renvoie (image courante, téléchargement à lancer).
    pub fn touche(&mut self, url: &str) -> (Option<Image>, bool) {
        let passe = self.passe;
        if let Some(e) = self.entrees.iter_mut().find(|e| e.url == url) {
            e.vu = passe;
            return (e.image.clone(), false);
        }
        while self.entrees.len() >= SOURCES_MAX {
            // évince la plus ancienne source arrêtée
            let Some(i) = self.entrees.iter().position(|e| e.etat != Etat::Lecture) else { break };
            self.entrees.remove(i);
        }
        self.entrees.push_back(Entree { url: url.into(), etat: Etat::Telechargement, chemin: None, image: None, vu: passe });
        (None, true)
    }

    pub fn pret(&mut self, url: &str, chemin: &Path) {
        if let Some(e) = self.entrees.iter_mut().find(|e| e.url == url) {
            e.chemin = Some(chemin.to_path_buf());
            if e.etat == Etat::Telechargement { e.etat = Etat::Pret; }
        }
    }

    pub fn echec(&mut self, url: &str) {
        if let Some(e) = self.entrees.iter_mut().find(|e| e.url == url) { e.etat = Etat::Echec; }
    }

    /// Image décodée par la plateforme (RGBA 8 bits, lignes contiguës).
    pub fn image(&mut self, url: &str, w: i32, h: i32, rgba: &[u8]) {
        if w <= 0 || h <= 0 || rgba.len() < (w as usize) * (h as usize) * 4 { return; }
        let info = ImageInfo::new((w, h), ColorType::RGBA8888, AlphaType::Opaque, None);
        let Some(image) = skia_safe::images::raster_from_data(&info, Data::new_copy(rgba), w as usize * 4) else { return };
        if let Some(e) = self.entrees.iter_mut().find(|e| e.url == url) {
            if e.etat == Etat::Lecture { e.image = Some(image); }
        }
    }

    /// La plateforme a arrêté de son côté (appli en arrière-plan) : reprise au prochain affichage.
    pub fn arret(&mut self, url: &str) {
        if let Some(e) = self.entrees.iter_mut().find(|e| e.url == url && e.etat == Etat::Lecture) { e.etat = Etat::Pret; }
    }

    /// Fin de la plateforme (erreur de décodage) : la vignette fixe reste.
    pub fn erreur(&mut self, url: &str) { self.echec(url); }

    /// Fin d'image : arrête ce qui n'est plus visible, démarre ce qui l'est (dans la limite).
    /// Renvoie vrai si une lecture est en cours (il faut redessiner).
    pub fn fin_image(&mut self) -> bool {
        let passe = self.passe;
        for e in self.entrees.iter_mut() {
            if e.etat == Etat::Lecture && e.vu != passe {
                e.etat = Etat::Pret;
                self.ordres.push(Ordre::Arreter { url: e.url.clone() });
            }
        }
        let mut en_cours = self.entrees.iter().filter(|e| e.etat == Etat::Lecture).count();
        for e in self.entrees.iter_mut() {
            if en_cours >= LECTURES_MAX { break; }
            if e.etat == Etat::Pret && e.vu == passe {
                if let Some(chemin) = e.chemin.as_ref().map(|p| p.to_string_lossy().to_string()) {
                    e.etat = Etat::Lecture;
                    en_cours += 1;
                    self.ordres.push(Ordre::Demarrer { url: e.url.clone(), chemin });
                }
            }
        }
        en_cours > 0
    }

    pub fn ordres(&mut self) -> Vec<Ordre> { std::mem::take(&mut self.ordres) }
}

/// Purge le dossier des médias : supprime les fichiers les plus anciens au-delà de `max` octets.
pub(crate) fn purger(dir: &Path, max: u64) {
    let Ok(lecture) = std::fs::read_dir(dir) else { return };
    let mut fichiers: Vec<(std::time::SystemTime, u64, PathBuf)> = lecture.flatten()
        .filter_map(|f| { let m = f.metadata().ok()?; m.is_file().then(|| (m.modified().unwrap_or(std::time::UNIX_EPOCH), m.len(), f.path())) })
        .collect();
    let mut total: u64 = fichiers.iter().map(|f| f.1).sum();
    fichiers.sort();
    for (_, taille, chemin) in fichiers {
        if total <= max { break; }
        if std::fs::remove_file(&chemin).is_ok() { total -= taille; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions_video() {
        assert!(est_video("https://media.tenor.com/a/b.mp4"));
        assert!(est_video("https://cdn.discordapp.com/attachments/1/2/V.MOV?ex=1&is=2&hm=3"));
        assert!(est_video("https://x/y.webm#t=1"));
        assert!(!est_video("https://www.youtube.com/embed/abc"));
        assert!(!est_video("https://x/a.gif"));
    }

    #[test]
    fn hotes_discord() {
        assert!(hote_discord("https://cdn.discordapp.com/a.mp4"));
        assert!(hote_discord("https://images-ext-1.discordapp.net/external/x/https/media.tenor.com/a.mp4"));
        assert!(!hote_discord("https://media.tenor.com/a.mp4"));
        assert!(!hote_discord("https://discord.com/a.mp4"));
        assert!(!hote_discord("https://cdn.discordapp.com.evil.fr/a.mp4"));
    }

    #[test]
    fn cycle_de_lecture_visible_seulement() {
        let mut g = Gifvs::default();
        g.debut_image();
        let (i, t) = g.touche("u"); assert!(i.is_none() && t);
        assert!(!g.fin_image());
        g.pret("u", Path::new("/tmp/u.mp4"));
        g.debut_image();
        assert!(!g.touche("u").1);
        assert!(g.fin_image());
        assert_eq!(g.ordres(), [Ordre::Demarrer { url: "u".into(), chemin: "/tmp/u.mp4".into() }]);
        g.image("u", 2, 1, &[255, 0, 0, 255, 0, 255, 0, 255]);
        g.debut_image();
        assert!(g.touche("u").0.is_some());
        g.fin_image();
        assert!(g.ordres().is_empty());
        // hors écran : arrêt, mais la dernière image reste en cache
        g.debut_image();
        assert!(!g.fin_image());
        assert_eq!(g.ordres(), [Ordre::Arreter { url: "u".into() }]);
        g.debut_image();
        assert!(g.touche("u").0.is_some());
    }

    #[test]
    fn lectures_simultanees_bornees() {
        let mut g = Gifvs::default();
        g.debut_image();
        for i in 0..5 { let u = format!("u{i}"); g.touche(&u); g.pret(&u, Path::new("/tmp/x.mp4")); }
        g.debut_image();
        for i in 0..5 { g.touche(&format!("u{i}")); }
        g.fin_image();
        let n = g.ordres().iter().filter(|o| matches!(o, Ordre::Demarrer { .. })).count();
        assert_eq!(n, LECTURES_MAX);
    }

    #[test]
    fn cache_borne_par_sources() {
        let mut g = Gifvs::default();
        for i in 0..(SOURCES_MAX + 10) { g.debut_image(); g.touche(&i.to_string()); }
        assert!(g.entrees.len() <= SOURCES_MAX);
    }

    #[test]
    fn echec_sans_lecture() {
        let mut g = Gifvs::default();
        g.debut_image(); g.touche("u"); g.echec("u"); g.pret("u", Path::new("/x"));
        g.debut_image(); g.touche("u");
        assert!(!g.fin_image());
        assert!(g.ordres().is_empty());
    }

    #[test]
    fn purge_les_plus_anciens() {
        let d = std::env::temp_dir().join(format!("phx-purge-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for i in 0..4 {
            std::fs::write(d.join(format!("{i}.bin")), vec![0u8; 100]).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        purger(&d, 250);
        let mut restes: Vec<_> = std::fs::read_dir(&d).unwrap().flatten().map(|f| f.file_name().to_string_lossy().to_string()).collect();
        restes.sort();
        assert_eq!(restes, ["2.bin", "3.bin"]);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
