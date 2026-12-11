//! Cache des animations. Chaque codec ne conserve que la dernière image affichée.
use skia_safe::{
    codec::{Codec, Options},
    Data, Image,
};
use std::{collections::VecDeque, time::Instant};

const OCTETS_MAX: usize = 96 << 20;
const SOURCES_MAX: usize = 24;
/// Limites d'un GIF animé accepté : les GIF de Tenor/Klipy dépassent souvent 8 Mo et 256 images.
const TAILLE_MAX: usize = 24 << 20;
const IMAGES_MAX: usize = 800;
const COTE_MAX: i32 = 1600;

struct Animation {
    url: String,
    codec: Codec<'static>,
    fins: Vec<u64>,
    debut: Option<Instant>,
    derniere: Option<(usize, Image)>,
    poids: usize,
}

/// Journal d'un refus (sans la requête : paramètres signés) : l'image reste affichée fixe.
fn refus(url: &str, raison: &str) {
    eprintln!("animation refusée ({raison}) : {}", url.split('?').next().unwrap_or(""));
}

fn indice(fins: &[u64], ms: u64) -> usize {
    let position = ms % fins[fins.len() - 1];
    fins.partition_point(|fin| *fin <= position)
}

#[derive(Default)]
pub(super) struct Animations {
    entrees: VecDeque<Animation>,
    poids: usize,
}

impl Animations {
    pub fn ajouter(&mut self, url: &str, data: Data) -> Vec<String> {
        let taille = data.size();
        if taille > TAILLE_MAX {
            refus(url, "trop gros");
            return vec![];
        }
        let Some(mut codec) = Codec::from_data(data) else {
            refus(url, "format non animé ou illisible");
            return vec![];
        };
        let (w, h) = (codec.info().width(), codec.info().height());
        if !(1..=COTE_MAX).contains(&w) || !(1..=COTE_MAX).contains(&h) {
            refus(url, "dimensions");
            return vec![];
        }
        let n = codec.get_frame_count();
        if n < 2 {
            return vec![];
        }
        if n > IMAGES_MAX {
            refus(url, "trop d'images");
            return vec![];
        }
        let mut fins = Vec::with_capacity(n);
        let mut total = 0;
        for i in 0..n {
            let Some(info) = codec.get_frame_info(i) else {
                refus(url, "durées illisibles");
                return vec![];
            };
            total += if info.duration <= 0 {
                100
            } else {
                info.duration as u64
            };
            fins.push(total);
        }
        // Réserver aussi les pixels de la première image utilisée comme vignette.
        let poids = taille + w as usize * h as usize * 8;
        let mut evinces = Vec::new();
        while self.poids + poids > OCTETS_MAX || self.entrees.len() >= SOURCES_MAX {
            let ancien = self.entrees.pop_front().unwrap();
            self.poids -= ancien.poids;
            evinces.push(ancien.url);
        }
        self.poids += poids;
        self.entrees.push_back(Animation {
            url: url.into(),
            codec,
            fins,
            debut: None,
            derniere: None,
            poids,
        });
        evinces
    }

    /// Durée totale d'un cycle (ms) si l'URL est une animation décodée.
    pub fn duree(&self, url: &str) -> Option<u64> {
        self.entrees.iter().find(|a| a.url == url).and_then(|a| a.fins.last().copied())
    }

    /// Image de l'animation à l'instant `ms` (horloge fournie par l'appelant, bouclée sur la durée).
    pub fn image_a(&mut self, url: &str, ms: u64) -> Option<Image> {
        let i = self.entrees.iter().position(|a| a.url == url)?;
        let mut a = self.entrees.remove(i)?;
        let index = indice(&a.fins, ms);
        if a.derniere.as_ref().map(|(i, _)| *i) != Some(index) {
            let options = Options { frame_index: index, ..Options::default() };
            let Ok(image) = a.codec.get_image(None, &options) else {
                self.poids -= a.poids;
                return None;
            };
            a.derniere = Some((index, image));
        }
        let image = a.derniere.as_ref().map(|(_, image)| image.clone());
        self.entrees.push_back(a);
        image
    }

    pub fn visible(&mut self, url: &str) -> Option<Image> {
        let i = self.entrees.iter().position(|a| a.url == url)?;
        let mut a = self.entrees.remove(i)?;
        let ms = a
            .debut
            .get_or_insert_with(Instant::now)
            .elapsed()
            .as_millis() as u64;
        let index = indice(&a.fins, ms);
        if a.derniere.as_ref().map(|(i, _)| *i) != Some(index) {
            let options = Options {
                frame_index: index,
                ..Options::default()
            };
            let Ok(image) = a.codec.get_image(None, &options) else {
                self.poids -= a.poids;
                return None;
            };
            a.derniere = Some((index, image));
        }
        let image = a.derniere.as_ref().map(|(_, image)| image.clone());
        self.entrees.push_back(a);
        image
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gif_anime_accepte_et_image_courante_disponible() {
        let octets = include_bytes!("../testdata/anim.gif");
        let mut a = Animations::default();
        assert!(a.ajouter("http://x/e.gif", Data::new_copy(octets)).is_empty());
        assert!(a.visible("http://x/e.gif").is_some());
        // une image fixe (PNG ou GIF d'une image) n'entre pas dans le cache d'animations
        assert!(a.visible("http://x/autre.gif").is_none());
    }
    #[test]
    fn durees_variables_et_boucle() {
        for (ms, attendu) in [(0, 0), (39, 0), (40, 1), (199, 1), (200, 2), (220, 0)] {
            assert_eq!(indice(&[40, 200, 220], ms), attendu);
        }
    }
}
