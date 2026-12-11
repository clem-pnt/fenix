//! Couleurs : tokens sémantiques extraits du design system Discord (assets/tokens).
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

static PALETTE: &str = include_str!("../../../assets/tokens/palette.json");
static DARK: &str = include_str!("../../../assets/tokens/dark.json");
static DARKER: &str = include_str!("../../../assets/tokens/darker.json");
static MIDNIGHT: &str = include_str!("../../../assets/tokens/midnight.json");
static LIGHT: &str = include_str!("../../../assets/tokens/light.json");

impl Theme {
    pub fn load(name: &'static str) -> Theme {
        let mut map = parse(PALETTE);
        let src = match name { "light" => LIGHT, "darker" => DARKER, "midnight" => MIDNIGHT, _ => DARK };
        map.extend(parse(src));
        Theme { map, name }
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
}
