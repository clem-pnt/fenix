//! Primitives de dessin et de layout (unités : dp).
use skia_safe::{textlayout::{Paragraph, TextAlign}, Canvas, Color, Image, Paint, PaintStyle, Point, RRect, Rect, SamplingOptions, FilterMode, MipmapMode};
use crate::text::{self, Style, Text};

pub fn fill(c: &Canvas, r: Rect, color: Color) {
    let mut p = Paint::default(); p.set_color(color); p.set_anti_alias(true);
    c.draw_rect(r, &p);
}
pub fn rrect(c: &Canvas, r: Rect, radius: f32, color: Color) {
    let mut p = Paint::default(); p.set_color(color); p.set_anti_alias(true);
    c.draw_rrect(RRect::new_rect_xy(r, radius, radius), &p);
}
pub fn rrect_radii(c: &Canvas, r: Rect, radii: [f32; 4], color: Color) {
    let mut p = Paint::default(); p.set_color(color); p.set_anti_alias(true);
    let rr = RRect::new_rect_radii(r, &[(radii[0], radii[0]).into(), (radii[1], radii[1]).into(), (radii[2], radii[2]).into(), (radii[3], radii[3]).into()]);
    c.draw_rrect(rr, &p);
}
pub fn stroke_rrect(c: &Canvas, r: Rect, radius: f32, w: f32, color: Color) {
    let mut p = Paint::default(); p.set_color(color); p.set_anti_alias(true); p.set_style(PaintStyle::Stroke); p.set_stroke_width(w);
    c.draw_rrect(RRect::new_rect_xy(r, radius, radius), &p);
}
pub fn circle(c: &Canvas, x: f32, y: f32, r: f32, color: Color) {
    let mut p = Paint::default(); p.set_color(color); p.set_anti_alias(true);
    c.draw_circle((x, y), r, &p);
}
pub fn line(c: &Canvas, a: (f32, f32), b: (f32, f32), w: f32, color: Color) {
    let mut p = Paint::default(); p.set_color(color); p.set_anti_alias(true); p.set_stroke_width(w);
    c.draw_line(a, b, &p);
}
/// Image recadrée dans un rectangle arrondi (avatars, icônes de serveur).
pub fn image_rrect(c: &Canvas, img: &Image, r: Rect, radius: f32) {
    c.save();
    c.clip_rrect(RRect::new_rect_xy(r, radius, radius), None, true);
    let (iw, ih) = (img.width() as f32, img.height() as f32);
    let s = (r.width() / iw).max(r.height() / ih);
    let src = Rect::from_xywh((iw - r.width() / s) / 2.0, (ih - r.height() / s) / 2.0, r.width() / s, r.height() / s);
    let paint = Paint::default();
    c.draw_image_rect_with_sampling_options(img, Some((&src, skia_safe::canvas::SrcRectConstraint::Fast)), r,
        SamplingOptions::new(FilterMode::Linear, MipmapMode::Linear), &paint);
    c.restore();
}

/// Texte sur une ligne, ellipsé ; renvoie la largeur occupée.
pub fn label(c: &Canvas, t: &Text, s: &str, x: f32, y: f32, st: Style, max_w: f32) -> f32 {
    let p = text::simple(t, s, st, max_w.max(1.0), Some(1), TextAlign::Left);
    let w = p.longest_line().min(max_w);
    p.paint(c, Point::new(x, y));
    w
}
/// Texte centré verticalement dans [y, y+h].
pub fn label_vc(c: &Canvas, t: &Text, s: &str, x: f32, y: f32, h: f32, st: Style, max_w: f32) -> f32 {
    let p = text::simple(t, s, st, max_w.max(1.0), Some(1), TextAlign::Left);
    let w = p.longest_line().min(max_w);
    p.paint(c, Point::new(x, y + (h - p.height()) / 2.0));
    w
}
pub fn label_centered(c: &Canvas, t: &Text, s: &str, r: Rect, st: Style, max_lines: Option<usize>) -> f32 {
    let p = text::simple(t, s, st, r.width(), max_lines, TextAlign::Center);
    p.paint(c, Point::new(r.left, r.top + (r.height() - p.height()) / 2.0));
    p.height()
}
pub fn measure(t: &Text, s: &str, st: Style) -> (f32, f32) {
    let p = text::simple(t, s, st, 10_000.0, Some(1), TextAlign::Left);
    (p.max_intrinsic_width(), p.height())
}
pub fn para_paint(c: &Canvas, p: &Paragraph, x: f32, y: f32) { p.paint(c, Point::new(x, y)); }

/// Couleur avec alpha multiplié.
pub fn alpha(c: Color, a: f32) -> Color { Color::from_argb((c.a() as f32 * a).round().clamp(0.0, 255.0) as u8, c.r(), c.g(), c.b()) }
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color::from_argb(l(a.a(), b.a()), l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}
pub fn rgb(v: u32) -> Color { Color::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8) }

/// Ressort critique amorti (animations de navigation).
#[derive(Clone, Copy, Debug, Default)]
pub struct Spring { pub value: f32, pub target: f32, pub vel: f32 }
impl Spring {
    pub fn new(v: f32) -> Self { Spring { value: v, target: v, vel: 0.0 } }
    pub fn step(&mut self, dt: f32) -> bool {
        let (k, d) = (380.0, 2.0 * 380f32.sqrt());
        let mut t = dt.min(0.05);
        while t > 0.0 {
            let h = t.min(1.0 / 240.0);
            let a = -k * (self.value - self.target) - d * self.vel;
            self.vel += a * h; self.value += self.vel * h; t -= h;
        }
        if (self.value - self.target).abs() < 0.0005 && self.vel.abs() < 0.01 { self.value = self.target; self.vel = 0.0; false } else { true }
    }
    pub fn animating(&self) -> bool { self.value != self.target || self.vel != 0.0 }
}

/// Défilement avec inertie (fling) et bornes.
/// Dépassement maximal du bord en tirant (dp) et après un lancer.
const DEPASSEMENT_MAX: f32 = 14.0;
const DEPASSEMENT_LANCER: f32 = 4.0;
#[derive(Clone, Copy, Debug, Default)]
pub struct Scroll { pub offset: f32, pub vel: f32, pub max: f32, pub dragging: bool }
impl Scroll {
    pub fn step(&mut self, dt: f32) -> bool {
        if self.dragging { return false; }
        let mut moving = false;
        if self.vel.abs() > 5.0 {
            self.offset += self.vel * dt;
            // comme Android (effet d'étirement, le contenu ne dépasse presque pas) : un lancer s'arrête net au bord
            if self.offset < 0.0 || self.offset > self.max.max(0.0) {
                self.offset = self.offset.clamp(-DEPASSEMENT_LANCER, self.max.max(0.0) + DEPASSEMENT_LANCER);
                self.vel = 0.0;
            }
            self.vel *= (-dt * 2.2f32).exp(); // friction proche d'Android OverScroller
            moving = true;
        } else { self.vel = 0.0; }
        if self.offset < 0.0 { self.offset += (0.0 - self.offset) * (1.0 - (-dt * 18.0f32).exp()); if self.offset > -0.3 { self.offset = 0.0; } else { moving = true; } self.vel = self.vel.max(0.0) * 0.5; }
        if self.offset > self.max { self.offset += (self.max - self.offset) * (1.0 - (-dt * 18.0f32).exp()); if self.offset - self.max < 0.3 { self.offset = self.max; } else { moving = true; } self.vel = self.vel.min(0.0) * 0.5; }
        moving
    }
    pub fn drag(&mut self, dy: f32) {
        let over = if self.offset < 0.0 { -self.offset } else if self.offset > self.max { self.offset - self.max } else { 0.0 };
        // forte résistance et dépassement plafonné : on ne tire presque pas au-delà du bord (officiel Android)
        let k = 1.0 / (1.0 + over / 6.0);
        self.offset = (self.offset + dy * k).clamp(-DEPASSEMENT_MAX, self.max.max(0.0) + DEPASSEMENT_MAX);
    }
    pub fn clamp(&mut self) { self.offset = self.offset.clamp(0.0, self.max.max(0.0)); }
}

/// Texte posé sur sa ligne de base (mesures directes sur captures). Renvoie la largeur.
pub fn label_bl(c: &Canvas, t: &Text, s: &str, x: f32, baseline: f32, st: Style, max_w: f32) -> f32 {
    let p = text::simple(t, s, st, max_w.max(1.0), Some(1), TextAlign::Left);
    let w = p.longest_line().min(max_w);
    p.paint(c, Point::new(x, baseline - p.alphabetic_baseline()));
    w
}
pub fn label_bl_right(c: &Canvas, t: &Text, s: &str, right: f32, baseline: f32, st: Style) -> f32 {
    let p = text::simple(t, s, st, 10_000.0, Some(1), TextAlign::Left);
    let w = p.max_intrinsic_width();
    p.paint(c, Point::new(right - w, baseline - p.alphabetic_baseline()));
    w
}
