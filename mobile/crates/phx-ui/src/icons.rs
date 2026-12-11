//! Icônes vectorielles du design system Discord (viewBox 24x24), dessinées à la taille voulue.
use skia_safe::{Canvas, Color, Paint, Path, PathFillType, Rect, RRect};
use std::collections::HashMap;

enum Shape { Path(Path), Circle(f32, f32, f32), Rect(Rect, f32) }

pub struct Icons { map: HashMap<String, Vec<Shape>> }

static ICONS: &str = include_str!("../../../assets/icons/icons.json");

impl Icons {
    pub fn load() -> Icons {
        let v: serde_json::Value = serde_json::from_str(ICONS).unwrap();
        let mut map = HashMap::new();
        for (k, shapes) in v.as_object().unwrap() {
            let mut out = vec![];
            for s in shapes.as_array().unwrap() {
                let f = |n: &str| s[n].as_f64().unwrap_or(0.0) as f32;
                match s["k"].as_str() {
                    Some("path") => if let Some(mut p) = Path::from_svg(s["d"].as_str().unwrap_or("")) {
                        p.set_fill_type(if s["eo"].as_bool() == Some(true) { PathFillType::EvenOdd } else { PathFillType::Winding });
                        out.push(Shape::Path(p));
                    },
                    Some("circle") => out.push(Shape::Circle(f("cx"), f("cy"), f("r"))),
                    Some("rect") => out.push(Shape::Rect(Rect::from_xywh(f("x"), f("y"), f("width"), f("height")), f("rx"))),
                    _ => {}
                }
            }
            map.insert(k.clone(), out);
        }
        Icons { map }
    }
    pub fn has(&self, name: &str) -> bool { self.map.contains_key(name) }
    /// Dessine l'icône `name` dans un carré (x, y, size) de couleur `color`.
    pub fn draw(&self, c: &Canvas, name: &str, x: f32, y: f32, size: f32, color: Color) {
        let Some(shapes) = self.map.get(name) else {
            let mut p = Paint::default(); p.set_color(Color::MAGENTA); c.draw_rect(Rect::from_xywh(x, y, size, size), &p); return;
        };
        let mut p = Paint::default(); p.set_anti_alias(true); p.set_color(color);
        c.save();
        c.translate((x, y));
        c.scale((size / 24.0, size / 24.0));
        for s in shapes {
            match s {
                Shape::Path(path) => { c.draw_path(path, &p); }
                Shape::Circle(cx, cy, r) => { c.draw_circle((*cx, *cy), *r, &p); }
                Shape::Rect(r, rx) => { c.draw_rrect(RRect::new_rect_xy(*r, *rx, *rx), &p); }
            }
        }
        c.restore();
    }
}
