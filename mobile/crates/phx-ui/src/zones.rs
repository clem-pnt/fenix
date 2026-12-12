//! Zones tactiles : une zone n'est enregistrée que dans la partie réellement visible
//! (intersection avec le clip courant du canevas). Un élément défilé hors de sa zone de
//! découpe, sous un en-tête ou hors écran ne peut donc plus être touché.
use skia_safe::{Canvas, Matrix, Rect};
use std::cell::Cell;
use std::ops::{Deref, DerefMut};

thread_local! {
    /// Canevas en cours de dessin et inverse de sa matrice de départ (valide uniquement pendant `App::frame`, voir `Garde`).
    static CANEVAS: Cell<Option<(*const Canvas, Matrix)>> = const { Cell::new(None) };
}

/// Garde posée pendant le dessin d'une image : les zones ajoutées sont converties en coordonnées
/// de l'application (translations d'animation incluses) puis découpées au clip de ce canevas.
pub struct Garde(Option<(*const Canvas, Matrix)>);
impl Garde {
    #[allow(deprecated)] // ancienne API de matrices de skia-safe, à migrer avec sa prochaine montée de version
    pub fn poser(c: &Canvas) -> Garde {
        let inv = c.total_matrix().invert().unwrap_or_else(Matrix::new_identity);
        Garde(CANEVAS.with(|k| k.replace(Some((c as *const Canvas, inv)))))
    }
}
impl Drop for Garde {
    fn drop(&mut self) { CANEVAS.with(|k| k.set(self.0)); }
}

/// Zone convertie en coordonnées d'application et découpée au clip courant ; `None` si invisible.
#[allow(deprecated)] // ancienne API de matrices de skia-safe, à migrer avec sa prochaine montée de version
fn visible_canevas(r: Rect) -> Option<Rect> {
    let Some((p, inv)) = CANEVAS.with(|k| k.get()) else { return Some(r) };
    // SAFETY : le pointeur n'est posé que par `Garde`, dont la durée de vie est celle de l'emprunt du canevas.
    let c = unsafe { &*p };
    let app = Matrix::concat(&inv, &c.total_matrix());
    let r = app.map_rect(r).0;
    let clip = c.device_clip_bounds().map(|k| inv.map_rect(Rect::from(k)).0).unwrap_or_else(|| Rect::new(0.0, 0.0, 0.0, 0.0));
    decouper(r, Some(clip))
}

/// Intersecte une zone avec un clip ; `None` si rien de visible.
pub fn decouper(mut r: Rect, clip: Option<Rect>) -> Option<Rect> {
    if let Some(k) = clip { if !r.intersect(k) { return None; } }
    if r.is_empty() { None } else { Some(r) }
}

/// Liste de zones `(rect, valeur)` découpées au clip courant lors de l'ajout.
pub struct Zones<T>(Vec<(Rect, T)>);
impl<T> Default for Zones<T> { fn default() -> Self { Zones(Vec::new()) } }
impl<T> Zones<T> {
    pub fn new() -> Self { Zones(Vec::new()) }
    pub fn push(&mut self, (r, v): (Rect, T)) { if let Some(r) = visible_canevas(r) { self.0.push((r, v)); } }
    /// Ajout avec un clip explicite (tests, ou dessin hors canevas).
    #[cfg(test)]
    pub fn push_clip(&mut self, r: Rect, v: T, clip: Option<Rect>) {
        if let Some(r) = decouper(r, clip) { self.0.push((r, v)); }
    }
    /// Dernière zone (la plus haute dans l'ordre de dessin) contenant le point.
    pub fn trouver(&self, x: f32, y: f32) -> Option<&(Rect, T)> {
        self.0.iter().rev().find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
    }
}
impl<T> Deref for Zones<T> { type Target = Vec<(Rect, T)>; fn deref(&self) -> &Self::Target { &self.0 } }
impl<T> DerefMut for Zones<T> { fn deref_mut(&mut self) -> &mut Self::Target { &mut self.0 } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zone_hors_clip_ignoree() {
        let mut z: Zones<u8> = Zones::new();
        let clip = Some(Rect::from_ltrb(0.0, 100.0, 300.0, 500.0));
        z.push_clip(Rect::from_ltrb(0.0, 0.0, 300.0, 60.0), 1, clip); // sous l'en-tête
        z.push_clip(Rect::from_ltrb(0.0, 600.0, 300.0, 660.0), 2, clip); // sous le compositeur
        z.push_clip(Rect::from_ltrb(0.0, 90.0, 300.0, 140.0), 3, clip); // à cheval
        assert_eq!(z.len(), 1);
        assert_eq!(z[0].0, Rect::from_ltrb(0.0, 100.0, 300.0, 140.0));
        assert!(z.trouver(10.0, 95.0).is_none());
        assert_eq!(z.trouver(10.0, 120.0).map(|t| t.1), Some(3));
    }
    #[test]
    fn sans_clip_tout_est_garde() {
        let mut z: Zones<u8> = Zones::new();
        z.push_clip(Rect::from_ltrb(0.0, 0.0, 10.0, 10.0), 1, None);
        z.push_clip(Rect::from_ltrb(5.0, 5.0, 5.0, 9.0), 2, None); // vide
        assert_eq!(z.len(), 1);
    }
    #[test]
    fn la_couche_la_plus_haute_gagne() {
        let mut z: Zones<u8> = Zones::new();
        z.push_clip(Rect::from_ltrb(0.0, 0.0, 100.0, 100.0), 1, None);
        z.push_clip(Rect::from_ltrb(0.0, 0.0, 100.0, 100.0), 2, None);
        assert_eq!(z.trouver(50.0, 50.0).map(|t| t.1), Some(2));
        z.clear(); // un scrim qui vide les zones inférieures
        z.push_clip(Rect::from_ltrb(0.0, 0.0, 100.0, 100.0), 9, None);
        assert_eq!(z.trouver(50.0, 50.0).map(|t| t.1), Some(9));
    }
    #[test]
    fn clip_du_canevas() {
        let mut s = skia_safe::surfaces::raster_n32_premul((200, 200)).unwrap();
        let c = s.canvas();
        let mut z: Zones<u8> = Zones::new();
        let _g = Garde::poser(c);
        c.save();
        c.clip_rect(Rect::from_ltrb(0.0, 50.0, 200.0, 100.0), None, true);
        z.push((Rect::from_ltrb(0.0, 0.0, 200.0, 40.0), 1));
        z.push((Rect::from_ltrb(0.0, 60.0, 200.0, 90.0), 2));
        c.translate((0.0, 100.0));
        z.push((Rect::from_ltrb(0.0, 0.0, 200.0, 20.0), 3)); // hors clip une fois décalé
        c.restore();
        assert_eq!(z.len(), 1);
        assert_eq!(z[0].1, 2);
    }
    #[test]
    fn zones_en_coordonnees_application() {
        // un écran qui glisse (translation d'animation) : la zone suit sa position réelle
        let mut s = skia_safe::surfaces::raster_n32_premul((200, 200)).unwrap();
        let c = s.canvas();
        c.scale((2.0, 2.0));
        let _g = Garde::poser(c);
        let mut z: Zones<u8> = Zones::new();
        c.save();
        c.translate((30.0, 0.0));
        z.push((Rect::from_ltrb(0.0, 0.0, 20.0, 20.0), 1));
        c.restore();
        z.push((Rect::from_ltrb(0.0, 0.0, 20.0, 20.0), 2));
        assert_eq!(z[0].0, Rect::from_ltrb(30.0, 0.0, 50.0, 20.0));
        assert_eq!(z.trouver(10.0, 10.0).map(|t| t.1), Some(2));
        assert_eq!(z.trouver(40.0, 10.0).map(|t| t.1), Some(1));
        // hors écran (200 px = 100 unités)
        c.translate((100.0, 0.0));
        z.push((Rect::from_ltrb(0.0, 0.0, 20.0, 20.0), 3));
        assert_eq!(z.len(), 2);
    }
}
