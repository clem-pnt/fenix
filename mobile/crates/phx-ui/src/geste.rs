//! Logique pure du glissement horizontal entre la liste des salons et le chat
//! (fermeture vers la droite, retour dans le dernier salon vers la gauche).

/// Fraction de la largeur au-delà de laquelle le geste aboutit.
pub const SEUIL_DISTANCE: f32 = 1.0 / 3.0;
/// Vitesse horizontale (dp/s) au-delà de laquelle le geste aboutit (lancer).
pub const SEUIL_VITESSE: f32 = 900.0;

/// Le déplacement est surtout horizontal (sinon c'est un défilement vertical).
pub fn horizontal(dx: f32, dy: f32) -> bool { dx.abs() > dy.abs() * 1.5 }

/// Position du chat (0 = fermé, 1 = ouvert) pendant un glissement d'ouverture de `dx` dp vers la gauche.
pub fn progression_ouverture(dx: f32, w: f32) -> f32 { (dx / w.max(1.0)).clamp(0.0, 1.0) }

/// Ouverture : `dx` = distance parcourue vers la gauche, `v` = vitesse vers la gauche (positive).
pub fn ouvre(dx: f32, v: f32, w: f32) -> bool { dx > 0.0 && (dx / w.max(1.0) > SEUIL_DISTANCE || v > SEUIL_VITESSE) }

/// Fermeture : `dx` = distance parcourue vers la droite, `v` = vitesse vers la droite (positive).
pub fn ferme(dx: f32, v: f32, w: f32) -> bool { dx > 0.0 && (dx / w.max(1.0) > SEUIL_DISTANCE || v > SEUIL_VITESSE) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn direction_horizontale() {
        assert!(horizontal(-60.0, 10.0));
        assert!(!horizontal(-20.0, 40.0));
        assert!(!horizontal(30.0, 25.0));
    }
    #[test] fn seuil_distance() {
        assert!(!ouvre(100.0, 0.0, 400.0));
        assert!(ouvre(140.0, 0.0, 400.0));
        assert!(!ferme(100.0, 0.0, 400.0));
        assert!(ferme(140.0, 0.0, 400.0));
    }
    #[test] fn seuil_vitesse() {
        assert!(ouvre(30.0, 1200.0, 400.0));
        assert!(!ouvre(30.0, 300.0, 400.0));
        assert!(!ouvre(30.0, -1500.0, 400.0)); // lancer dans l'autre sens
    }
    #[test] fn sens_inverse_refuse() {
        assert!(!ouvre(-200.0, 2000.0, 400.0));
        assert!(!ferme(-200.0, 2000.0, 400.0));
    }
    #[test] fn progression_bornee() {
        assert_eq!(progression_ouverture(-5.0, 400.0), 0.0);
        assert_eq!(progression_ouverture(200.0, 400.0), 0.5);
        assert_eq!(progression_ouverture(900.0, 400.0), 1.0);
    }
}
