//! Couleurs : tokens sémantiques du thème (assets/tokens). Trois palettes Ignis : Flamme (défaut,
//! sombre violacé), Braise (sombre chaud) et Aube (clair). Les jetons `ig-*` sont la palette de la
//! maquette (fond, surfaces, trait, texte, accents, dégradé flamme) ; les autres jetons, plus anciens,
//! en sont dérivés.
use skia_safe::Color;
use std::collections::HashMap;

#[derive(Clone)]
pub struct Theme { map: HashMap<String, Color>, pub name: &'static str }

fn parse(json: &str) -> HashMap<String, Color> {
    let v: serde_json::Value = serde_json::from_str(json).unwrap();
    v.as_object().unwrap().iter().filter_map(|(k, c)| {
        let a = c.as_array()?;
        let f = |i: usize| a[i].as_f64().unwrap_or(0.0);
        Some((k.clone(), Color::from_argb((f(3) * 255.0).round() as u8, f(0) as u8, f(1) as u8, f(2) as u8)))
    }).collect()
}

static FLAMME: &str = include_str!("../../../assets/tokens/flamme.json");
static BRAISE: &str = include_str!("../../../assets/tokens/braise.json");
static AUBE: &str = include_str!("../../../assets/tokens/aube.json");

/// Thèmes proposés : (clé, nom affiché). Le premier est le thème par défaut.
pub const THEMES: [(&str, &str); 3] = [("flamme", "Flamme"), ("braise", "Braise"), ("aube", "Aube")];

/// Clé de thème reconnue ; les anciennes clés (sombre, clair…) passent sur la palette Ignis la plus proche.
pub fn normaliser(name: &str) -> &'static str {
    match name {
        "braise" => "braise",
        "aube" | "light" => "aube",
        _ => "flamme",
    }
}

impl Theme {
    pub fn load(name: &str) -> Theme {
        let name = normaliser(name);
        let src = match name { "braise" => BRAISE, "aube" => AUBE, _ => FLAMME };
        Theme { map: parse(src), name }
    }
    /// Couleur d'un token ; magenta si absent (repérable à l'œil).
    pub fn c(&self, token: &str) -> Color {
        match self.map.get(token) {
            Some(c) => *c,
            None => { debug_assert!(false, "token manquant : {token}"); Color::MAGENTA }
        }
    }
    pub fn set(&mut self, token: &str, c: Color) { self.map.insert(token.into(), c); }
    pub fn try_c(&self, token: &str) -> Option<Color> { self.map.get(token).copied() }
    /// Thème clair (Aube) : ombres plus douces, voiles plus légers.
    pub fn clair(&self) -> bool { self.name == "aube" }
    /// Dégradé flamme (135°) : couleurs et positions des arrêts.
    pub fn flamme(&self) -> ([Color; 3], [f32; 3]) {
        let pos = self.map.get("ig-grad-pos").map(|c| c.a() as f32 / 255.0).unwrap_or(0.5);
        ([self.c("ig-grad-0"), self.c("ig-grad-1"), self.c("ig-grad-2")], [0.0, pos, 1.0])
    }
    /// Teinte des bulles de ses propres messages (dégradé translucide).
    pub fn mine(&self) -> ([Color; 3], [f32; 3]) {
        let (_, pos) = self.flamme();
        ([self.c("ig-mine-0"), self.c("ig-mine-1"), self.c("ig-mine-2")], pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trois_palettes_completes() {
        let ref_keys: Vec<String> = { let mut v: Vec<_> = Theme::load("flamme").map.keys().cloned().collect(); v.sort(); v };
        for (k, _) in THEMES {
            let t = Theme::load(k);
            assert_eq!(t.name, k);
            let mut keys: Vec<_> = t.map.keys().cloned().collect(); keys.sort();
            assert_eq!(keys, ref_keys, "jetons de {k}");
        }
        // anciennes préférences
        assert_eq!(Theme::load("midnight").name, "flamme");
        assert_eq!(Theme::load("light").name, "aube");
        // accent Flamme de la maquette
        assert_eq!(Theme::load("flamme").c("ig-accent"), Color::from_rgb(0xff, 0x4d, 0x2e));
        assert!(Theme::load("aube").clair());
    }
}
