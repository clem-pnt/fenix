//! Visionneuse plein écran (images, stickers, images d'embed, vidéos) : fond noir, image ajustée,
//! zoom à deux doigts et double-toucher, glissement de l'image zoomée, glisser vertical pour fermer
//! (avec fondu), balayage horizontal entre les médias du même message, barres haut (fermer, auteur,
//! date) et bas (enregistrer, partager), masquées d'un toucher.
use super::media::MediaRequest;
use super::*;
use skia_safe::{Paint, SamplingOptions, FilterMode, MipmapMode};

const GAP: f32 = 24.0;
const ZOOM_MAX: f32 = 5.0;
const DOUBLE_TAP_ZOOM: f32 = 2.5;
const DOUBLE_TAP_MS: u128 = 280;

#[derive(Clone, Debug)]
pub(crate) struct GItem {
    /// Clé de correspondance (URL d'origine).
    key: String,
    /// Image à afficher en grand (None : rien à charger).
    full: Option<String>,
    /// Préfixe des versions déjà chargées dans le chat (vignette provisoire).
    thumb_prefix: Option<String>,
    /// Fichier d'origine (enregistrer, partager, lire).
    file: Option<String>,
    name: String,
    mime: String,
    w: f32, h: f32,
    video: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode { Undecided, Pan, Page, Dismiss, Pinch }

struct Gesture { sx: f32, sy: f32, x: f32, y: f32, mode: Mode, samples: Vec<(f32, f32, std::time::Instant)>, pinch_c: Option<(f32, f32)>, pinched: bool }

#[derive(Clone, Copy, PartialEq, Debug)]
enum VA { Close, Save, Share, PlayVideo }

pub(crate) struct Viewer {
    pub open: bool,
    pub closing: bool,
    items: Vec<GItem>,
    idx: usize,
    author: String,
    date: String,
    /// Apparition (0 → 1) ; à la fermeture, retour à 0 puis effacement.
    appear: Spring,
    zoom: Spring, px: Spring, py: Spring,
    /// Décalage horizontal pendant le balayage entre médias.
    page: Spring,
    /// Décalage vertical du glisser pour fermer.
    dismiss: Spring,
    pub chrome: Spring,
    g: Option<Gesture>,
    last_tap: Option<(std::time::Instant, f32, f32)>,
    pending_tap: Option<std::time::Instant>,
    hits: super::zones::Zones<VA>,
    pub video_loading: bool,
}

impl Default for Viewer {
    fn default() -> Self {
        Viewer { open: false, closing: false, items: vec![], idx: 0, author: String::new(), date: String::new(),
            appear: Spring::new(0.0), zoom: Spring::new(1.0), px: Spring::new(0.0), py: Spring::new(0.0), page: Spring::new(0.0),
            dismiss: Spring::new(0.0), chrome: Spring::new(1.0), g: None, last_tap: None, pending_tap: None, hits: Default::default(), video_loading: false }
    }
}

fn set(s: &mut Spring, v: f32) { s.value = v; s.target = v; s.vel = 0.0; }

impl App {
    /// Médias d'un message, dans l'ordre d'affichage : pièces jointes (images, vidéos), embeds, stickers.
    fn gallery(&self, m: &Message) -> Vec<GItem> {
        let mut out = vec![];
        let (sw, sh) = (self.w, self.h);
        let fit = |iw: f32, ih: f32| { let s = (sw / iw).min(sh / ih); (iw * s, ih * s) };
        for a in &m.attachments {
            let ct = a.content_type.clone().unwrap_or_default();
            let (img, vid) = (ct.starts_with("image/"), ct.starts_with("video/"));
            if !img && !vid { continue; }
            let (iw, ih) = (a.width.filter(|v| *v > 0).unwrap_or(if vid { 16 } else { 400 }) as f32, a.height.filter(|v| *v > 0).unwrap_or(if vid { 9 } else { 300 }) as f32);
            let official = self.cfg.official && !a.proxy_url.is_empty();
            let full = if img {
                if official {
                    // proxy média à la taille de l'écran (jamais plus grand que l'original)
                    let (fw, _) = fit(iw, ih);
                    let k = (self.density * fw / iw).min(1.0);
                    Some(super::msgparts::proxy_resize(&a.proxy_url, (iw * k).round() as u32, (ih * k).round() as u32))
                } else { self.local_url(&a.url) }
            } else if official {
                Some(super::msgparts::proxy_resize(&a.proxy_url, (fit(iw, ih).0 * self.density) as u32, (fit(iw, ih).1 * self.density) as u32))
            } else { None };
            let thumb_prefix = if official { Some(a.proxy_url.clone()) } else { self.local_url(&a.url) };
            out.push(GItem { key: a.url.clone(), full, thumb_prefix, file: self.attachment_file_url(a), name: a.filename.clone(), mime: ct, w: iw, h: ih, video: vid });
        }
        for e in &m.embeds {
            let kind = e.kind.as_deref().unwrap_or("rich");
            let im = if kind == "gifv" || kind == "image" { e.thumbnail.as_ref().or(e.image.as_ref()) } else { e.image.as_ref() };
            let Some(im) = im else { continue };
            let (iw, ih) = (im.width.filter(|v| *v > 0).unwrap_or(400) as f32, im.height.filter(|v| *v > 0).unwrap_or(300) as f32);
            let local = self.local_url(&im.url);
            let full = match im.proxy_url.as_deref().filter(|p| self.cfg.official && !p.is_empty()) {
                Some(p) => { let (fw, fh) = fit(iw, ih);
                    Some(super::msgparts::proxy_resize(p, (fw * self.density).round() as u32, (fh * self.density).round() as u32)) }
                None => local.clone(),
            };
            let full = self.gif_embed(e).or(full);
            let thumb_prefix = im.proxy_url.clone().filter(|p| self.cfg.official && !p.is_empty()).or(local.clone());
            let name = im.url.split('?').next().and_then(|u| u.rsplit('/').next()).filter(|n| n.contains('.')).unwrap_or("image.png").to_string();
            let mime = mime_of(&name);
            out.push(GItem { key: im.url.clone(), full, thumb_prefix, file: if self.cfg.official { Some(im.url.clone()) } else { local }, name, mime, w: iw, h: ih, video: false });
        }
        for st in m.sticker_items.iter().take(3) {
            if st.format_type == 3 { continue; }
            let ext = if st.format_type == 4 { "gif" } else { "png" };
            let Some(url) = self.sticker_url(st) else { continue };
            out.push(GItem { key: url.clone(), full: Some(url.clone()), thumb_prefix: Some(url.clone()), file: Some(url), name: format!("{}.{ext}", st.name), mime: format!("image/{ext}"), w: 320.0, h: 320.0, video: false });
        }
        out
    }

    pub(crate) fn viewer_open(&mut self, ch: Id, msg: Id, key: &str) {
        let Some(m) = self.store.messages.get(&ch).and_then(|l| l.list.iter().find(|m| m.id == msg)).cloned() else { return };
        let items = self.gallery(&m);
        if items.is_empty() { return; }
        // la clé vient soit de l'URL d'origine, soit de l'URL affichée dans le chat (proxy redimensionné)
        let idx = items.iter().position(|g| g.key == key || g.full.as_deref() == Some(key)
            || g.thumb_prefix.as_deref().map(|p| key.starts_with(p)).unwrap_or(false)).unwrap_or(0);
        let ts = time::parse_iso(&m.timestamp).unwrap_or_else(|| m.id.timestamp_ms() as i64);
        let date = if self.clock.local_day(ts) == self.clock.local_day(self.clock.now) { format!("Aujourd'hui à {}", self.clock.hm(ts)) } else { self.clock.message_stamp(ts) };
        self.focus = Focus::None;
        let v = &mut self.media.viewer;
        *v = super::viewer::Viewer { items, idx, author: m.author.display_name().to_string(), date, open: true, ..Default::default() };
        v.appear.target = 1.0;
        self.viewer_prefetch();
    }

    fn viewer_prefetch(&mut self) {
        let v = &self.media.viewer;
        let urls: Vec<String> = [v.idx.checked_sub(1), Some(v.idx), Some(v.idx + 1)].into_iter().flatten()
            .filter_map(|i| v.items.get(i)).filter_map(|g| g.full.clone()).collect();
        for u in urls { let _ = self.image(&u); }
    }

    pub(crate) fn viewer_close(&mut self) {
        let v = &mut self.media.viewer;
        v.closing = true; v.appear.target = 0.0; v.g = None;
    }

    pub(crate) fn viewer_settle(&mut self) {
        let v = &mut self.media.viewer;
        for s in [&mut v.appear, &mut v.zoom, &mut v.px, &mut v.py, &mut v.page, &mut v.dismiss, &mut v.chrome] { s.value = s.target; s.vel = 0.0; }
        if v.closing && v.appear.value == 0.0 { *v = Default::default(); }
    }

    pub(crate) fn viewer_step(&mut self, dt: f32) -> bool {
        let v = &mut self.media.viewer;
        if !v.open { return false; }
        let mut a = false;
        for s in [&mut v.appear, &mut v.zoom, &mut v.px, &mut v.py, &mut v.page, &mut v.dismiss, &mut v.chrome] { a |= s.step(dt); }
        // toucher simple confirmé (pas de second toucher) : barres affichées / masquées
        if let Some(t) = v.pending_tap {
            if t.elapsed().as_millis() > DOUBLE_TAP_MS { v.pending_tap = None; v.chrome.target = if v.chrome.target > 0.5 { 0.0 } else { 1.0 }; }
            a = true;
        }
        if v.closing && v.appear.value <= 0.001 && v.appear.target == 0.0 { *v = Default::default(); return true; }
        a | v.video_loading
    }

    /// Rectangle de l'image ajustée à l'écran (zoom 1, sans décalage).
    fn fit_rect(&self, g: &GItem, img: Option<&Image>) -> Rect {
        let (iw, ih) = match img { Some(i) if !g.video => (i.width() as f32, i.height() as f32), _ => (g.w, g.h) };
        let (w, h) = (self.w, self.h);
        // petites images : agrandies jusqu'à la largeur de l'écran, comme l'appli officielle
        let s = (w / iw).min(h / ih);
        Rect::from_xywh((w - iw * s) / 2.0, (h - ih * s) / 2.0, iw * s, ih * s)
    }

    fn clamp_pan(&self, z: f32, px: f32, py: f32) -> (f32, f32) {
        let v = &self.media.viewer;
        let Some(g) = v.items.get(v.idx) else { return (0.0, 0.0) };
        let r = self.fit_rect(g, None);
        let mx = ((r.width() * z - self.w) / 2.0).max(0.0);
        let my = ((r.height() * z - self.h) / 2.0).max(0.0);
        (px.clamp(-mx, mx), py.clamp(-my, my))
    }

    fn zoom_to(&mut self, z: f32, fx: f32, fy: f32) {
        let (cx, cy) = (self.w / 2.0, self.h / 2.0);
        let v = &self.media.viewer;
        let (z0, px0, py0) = (v.zoom.value, v.px.value, v.py.value);
        // le point sous le doigt reste en place
        let (px, py) = (fx - cx - (fx - cx - px0) * z / z0, fy - cy - (fy - cy - py0) * z / z0);
        let (px, py) = if z <= 1.0 { (0.0, 0.0) } else { self.clamp_pan(z, px, py) };
        let v = &mut self.media.viewer;
        v.zoom.target = z; v.px.target = px; v.py.target = py;
    }

    pub(crate) fn viewer_input(&mut self, i: Input) {
        if self.media.viewer.closing { return; }
        let now = std::time::Instant::now();
        match i {
            Input::Down { x, y } => {
                let v = &mut self.media.viewer;
                for s in [&mut v.zoom, &mut v.px, &mut v.py, &mut v.page, &mut v.dismiss] { let val = s.value; set(s, val); }
                v.g = Some(Gesture { sx: x, sy: y, x, y, mode: Mode::Undecided, samples: vec![(x, y, now)], pinch_c: None, pinched: false });
            }
            Input::Pinch { cx, cy, scale } => {
                let v = &mut self.media.viewer;
                if v.items.get(v.idx).map(|g| g.video).unwrap_or(true) { return; }
                let g = v.g.get_or_insert(Gesture { sx: cx, sy: cy, x: cx, y: cy, mode: Mode::Pinch, samples: vec![], pinch_c: None, pinched: true });
                let (dx, dy) = g.pinch_c.map(|(px, py)| (cx - px, cy - py)).unwrap_or((0.0, 0.0));
                g.pinch_c = Some((cx, cy)); g.mode = Mode::Pinch; g.pinched = true;
                for s in [&mut v.page, &mut v.dismiss] { s.target = 0.0; }
                let z0 = v.zoom.value.max(0.01);
                let z = (z0 * scale).clamp(0.6, ZOOM_MAX);
                // déplacement du centre des doigts, puis zoom autour de ce centre (sans bornes pendant le geste)
                let (cxs, cys) = (self.w / 2.0, self.h / 2.0);
                let (px, py) = (v.px.value + dx, v.py.value + dy);
                let (px, py) = (cx - cxs - (cx - cxs - px) * z / z0, cy - cys - (cy - cys - py) * z / z0);
                set(&mut v.zoom, z); set(&mut v.px, px); set(&mut v.py, py);
            }
            Input::Move { x, y } => {
                let (w, h) = (self.w, self.h);
                let v = &mut self.media.viewer;
                let zoomed = v.zoom.value > 1.01;
                let many = v.items.len() > 1;
                let Some(g) = v.g.as_mut() else {
                    // doigt restant après un pincement : nouveau point de départ
                    v.g = Some(Gesture { sx: x, sy: y, x, y, mode: if zoomed { Mode::Pan } else { Mode::Undecided }, samples: vec![(x, y, now)], pinch_c: None, pinched: true });
                    return;
                };
                if g.mode == Mode::Pinch { g.mode = if zoomed { Mode::Pan } else { Mode::Undecided }; g.x = x; g.y = y; g.sx = x; g.sy = y; g.pinch_c = None; return; }
                let (dx, dy) = (x - g.x, y - g.y);
                g.x = x; g.y = y;
                g.samples.push((x, y, now)); if g.samples.len() > 6 { g.samples.remove(0); }
                if g.mode == Mode::Undecided && ((x - g.sx).abs() > 8.0 || (y - g.sy).abs() > 8.0) {
                    g.mode = if zoomed { Mode::Pan } else if (x - g.sx).abs() > (y - g.sy).abs() { if many { Mode::Page } else { Mode::Dismiss } } else { Mode::Dismiss };
                    v.pending_tap = None;
                }
                match g.mode {
                    Mode::Pan => {
                        let (px, py) = (v.px.value + dx, v.py.value + dy);
                        set(&mut v.px, px); set(&mut v.py, py);
                        // bord atteint en largeur : on passe au média voisin
                        let (cpx, cpy) = self.clamp_pan(self.media.viewer.zoom.value, px, py);
                        let v = &mut self.media.viewer;
                        set(&mut v.px, cpx + (px - cpx) * 0.3); set(&mut v.py, cpy + (py - cpy) * 0.3);
                    }
                    Mode::Page => {
                        let mut p = v.page.value + dx;
                        let at_end = (p > 0.0 && v.idx == 0) || (p < 0.0 && v.idx + 1 >= v.items.len());
                        if at_end { p = v.page.value + dx * 0.35; }
                        set(&mut v.page, p.clamp(-w, w));
                    }
                    Mode::Dismiss => {
                        let d = v.dismiss.value + dy;
                        set(&mut v.dismiss, d.clamp(-h, h));
                        // l'image suit aussi le doigt horizontalement (léger)
                        let p = v.page.value + dx * if many { 0.0 } else { 0.5 };
                        set(&mut v.page, p);
                    }
                    _ => {}
                }
            }
            Input::Up { x, y } => {
                let (w, h) = (self.w, self.h);
                let Some(g) = self.media.viewer.g.take() else { return };
                let vel = if g.samples.len() >= 2 {
                    let (a, b) = (g.samples[0], *g.samples.last().unwrap());
                    let dt = b.2.duration_since(a.2).as_secs_f32().max(0.008);
                    ((b.0 - a.0) / dt, (b.1 - a.1) / dt)
                } else { (0.0, 0.0) };
                match g.mode {
                    Mode::Undecided if !g.pinched => self.viewer_tap(x, y),
                    Mode::Pinch | Mode::Undecided | Mode::Pan => {
                        // retour dans les bornes ; zoom trop petit : retour à l'ajustement
                        let v = &self.media.viewer;
                        let z = v.zoom.value.clamp(1.0, ZOOM_MAX);
                        let (px, py) = if z <= 1.0 { (0.0, 0.0) } else { self.clamp_pan(z, v.px.value + vel.0.clamp(-2500.0, 2500.0) * 0.12, v.py.value + vel.1.clamp(-2500.0, 2500.0) * 0.12) };
                        let v = &mut self.media.viewer;
                        v.zoom.target = z; v.px.target = px; v.py.target = py;
                    }
                    Mode::Page => {
                        let v = &mut self.media.viewer;
                        let p = v.page.value;
                        let dir = if p < -w * 0.3 || (vel.0 < -600.0 && p < 0.0) { 1 } else if p > w * 0.3 || (vel.0 > 600.0 && p > 0.0) { -1 } else { 0 };
                        let ni = v.idx as i64 + dir;
                        if dir != 0 && ni >= 0 && (ni as usize) < v.items.len() {
                            v.idx = ni as usize;
                            // le décalage repart de la position actuelle vers le nouveau média
                            v.page.value = p + dir as f32 * (w + GAP);
                            set(&mut v.zoom, 1.0); set(&mut v.px, 0.0); set(&mut v.py, 0.0);
                            self.viewer_prefetch();
                        }
                        self.media.viewer.page.target = 0.0;
                    }
                    Mode::Dismiss => {
                        let v = &mut self.media.viewer;
                        if v.dismiss.value.abs() > h * 0.15 || vel.1.abs() > 900.0 {
                            v.dismiss.target = v.dismiss.value.signum() * h * 0.5;
                            self.viewer_close();
                        } else { v.dismiss.target = 0.0; v.page.target = 0.0; }
                    }
                }
            }
            Input::Cancel => {
                let v = &mut self.media.viewer;
                v.g = None; v.dismiss.target = 0.0; v.page.target = 0.0;
                if v.zoom.value < 1.0 { v.zoom.target = 1.0; v.px.target = 0.0; v.py.target = 0.0; }
            }
            Input::Back => { self.viewer_close(); }
            _ => {}
        }
    }

    fn viewer_tap(&mut self, x: f32, y: f32) {
        let now = std::time::Instant::now();
        let chrome = self.media.viewer.chrome.value > 0.5;
        if chrome {
            if let Some(a) = self.media.viewer.hits.trouver(x, y).map(|(_, a)| *a) {
                self.viewer_act(a);
                return;
            }
        }
        // bouton lecture d'une vidéo (au centre)
        let v = &self.media.viewer;
        if let Some(g) = v.items.get(v.idx).filter(|g| g.video) {
            if (x - self.w / 2.0).hypot(y - self.h / 2.0) < 48.0 { let _ = g; self.viewer_act(VA::PlayVideo); return; }
        }
        let v = &mut self.media.viewer;
        if let Some((t, lx, ly)) = v.last_tap.take() {
            if t.elapsed().as_millis() <= DOUBLE_TAP_MS && (x - lx).hypot(y - ly) < 40.0 {
                v.pending_tap = None;
                let z = if v.zoom.value > 1.01 { 1.0 } else { DOUBLE_TAP_ZOOM };
                self.zoom_to(z, x, y);
                return;
            }
        }
        v.last_tap = Some((now, x, y));
        v.pending_tap = Some(now);
    }

    fn viewer_act(&mut self, a: VA) {
        let v = &self.media.viewer;
        let Some(g) = v.items.get(v.idx).cloned() else { return };
        match a {
            VA::Close => self.viewer_close(),
            VA::Save | VA::Share => match &g.file {
                Some(f) => self.media_save(f, &g.name, &g.mime, a == VA::Share),
                None => self.media.viewer_toast("Média indisponible"),
            },
            VA::PlayVideo => match &g.file {
                Some(f) => self.media_video(f, &g.name, &g.mime),
                None => self.media.viewer_toast("Vidéo indisponible"),
            },
        }
    }

    /// Image déjà chargée dont l'URL commence par `prefix` (vignette du chat, en attendant la grande).
    fn loaded_with_prefix(&self, prefix: &str) -> Option<Image> {
        if let Some(Img::Ready(i)) = self.images.get(prefix) { return Some(i.clone()); }
        self.images.iter().find_map(|(k, v)| match v { Img::Ready(i) if k.starts_with(prefix) => Some(i.clone()), _ => None })
    }

    pub(super) fn visionneuse_opaque(&self) -> bool {
        let v = &self.media.viewer;
        v.open && v.appear.value >= 1.0 && v.dismiss.value == 0.0
    }

    pub(crate) fn draw_viewer(&mut self, c: &Canvas) {
        if !self.media.viewer.open { return; }
        let (w, h) = (self.w, self.h);
        let v = &self.media.viewer;
        let a = v.appear.value.clamp(0.0, 1.0);
        let d = v.dismiss.value;
        let fade = (a * (1.0 - d.abs() / (h * 0.5))).clamp(0.0, 1.0);
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb((fade * 255.0) as u8, 0, 0, 0));
        let (idx, n) = (v.idx, v.items.len());
        let (page, zoom, px, py) = (v.page.value, v.zoom.value, v.px.value, v.py.value);
        let closing = v.closing;
        let t = self.t0.elapsed().as_secs_f32();
        for k in [idx.checked_sub(1), Some(idx), Some(idx + 1)].into_iter().flatten() {
            let Some(g) = self.media.viewer.items.get(k).cloned() else { continue };
            let off = page + (k as f32 - idx as f32) * (w + GAP);
            if off.abs() >= w + GAP { continue; }
            let full = g.full.as_deref().and_then(|u| self.image(u));
            let img = full.or_else(|| g.thumb_prefix.as_deref().and_then(|p| self.loaded_with_prefix(p)));
            let base = self.fit_rect(&g, img.as_ref());
            let cur = k == idx;
            let (z, ox, oy) = if cur { (zoom, px, py + d) } else { (1.0, 0.0, 0.0) };
            // apparition : léger grossissement ; fermeture par glisser : l'image part avec le doigt
            let s = z * if closing && d == 0.0 { 0.9 + 0.1 * a } else if !closing { 0.94 + 0.06 * a } else { 1.0 };
            let (cx, cy) = (w / 2.0 + off + ox, h / 2.0 + oy);
            let r = Rect::from_xywh(cx + (base.left - w / 2.0) * s, cy + (base.top - h / 2.0) * s, base.width() * s, base.height() * s);
            let img = g.full.as_deref().and_then(|u| self.image_visible(c, r, u)).or(img);
            let alpha = if cur { if closing { a } else { a.max(0.0) } } else { a };
            match &img {
                Some(i) => {
                    let mut p = Paint::default(); p.set_alpha_f(alpha);
                    c.draw_image_rect_with_sampling_options(i, None, r, SamplingOptions::new(FilterMode::Linear, MipmapMode::Linear), &p);
                }
                None if g.video => ui::fill(c, r, Color::from_argb((alpha * 255.0) as u8, 16, 16, 19)),
                None => {
                    let failed = g.full.as_deref().map(|u| matches!(self.images.get(u), Some(Img::Failed))).unwrap_or(true);
                    if failed { ui::label_centered(c, &self.text, "Image indisponible", Rect::from_xywh(off, cy - 12.0, w, 24.0), Style::new(14.0, 500, ui::alpha(Color::WHITE, alpha * 0.7)), Some(1)); }
                    else { super::media::spinner(c, cx, cy, 14.0, ui::alpha(Color::WHITE, alpha * 0.8), t); }
                }
            }
            if g.video {
                ui::circle(c, cx, cy, 32.0, Color::from_argb((alpha * 160.0) as u8, 0, 0, 0));
                if cur && self.media.viewer.video_loading { super::media::spinner(c, cx, cy, 14.0, ui::alpha(Color::WHITE, alpha), t); }
                else { self.icons.draw(c, "PlayIcon", cx - 16.0, cy - 16.0, 32.0, ui::alpha(Color::WHITE, alpha)); }
            }
        }
        // barres
        self.media.viewer.hits.clear();
        let ca = (self.media.viewer.chrome.value * fade).clamp(0.0, 1.0);
        if ca <= 0.01 { return; }
        let top = self.inset_top;
        let white = ui::alpha(Color::WHITE, ca);
        // haut : dégradé, fermer, auteur et date
        gradient(c, Rect::from_xywh(0.0, 0.0, w, top + 72.0), (ca * 150.0) as u8, true);
        let close = Rect::from_xywh(4.0, top + 4.0, 48.0, 48.0);
        self.icons.draw(c, "XLargeIcon", close.left + 12.0, close.top + 12.0, 24.0, white);
        let (author, date) = (self.media.viewer.author.clone(), self.media.viewer.date.clone());
        ui::label(c, &self.text, &author, 60.0, top + 8.0, Style::new(16.0, 600, white), w - 76.0);
        ui::label(c, &self.text, &date, 60.0, top + 30.0, Style::new(12.0, 500, ui::alpha(Color::from_rgb(0xdb, 0xde, 0xe1), ca)), w - 76.0);
        self.media.viewer.hits.push((close, VA::Close));
        // bas : enregistrer, partager, position dans le message
        let bot = h - self.inset_bottom;
        gradient(c, Rect::from_xywh(0.0, bot - 80.0, w, 80.0 + self.inset_bottom), (ca * 150.0) as u8, false);
        let by = bot - 56.0;
        let has_file = self.media.viewer.items.get(idx).map(|g| g.file.is_some()).unwrap_or(false);
        if has_file {
            let btn_bg = ui::alpha(Color::from_rgb(0x2b, 0x2d, 0x31), ca * 0.9);
            for (k, (icon, act)) in [("DownloadIcon", VA::Save), ("ShareIcon", VA::Share)].into_iter().enumerate() {
                let r = Rect::from_xywh(16.0 + k as f32 * 56.0, by, 44.0, 44.0);
                ui::circle(c, r.center_x(), r.center_y(), 22.0, btn_bg);
                self.icons.draw(c, icon, r.left + 10.0, r.top + 10.0, 24.0, white);
                self.media.viewer.hits.push((r, act));
            }
        }
        if n > 1 {
            let s = format!("{} / {}", idx + 1, n);
            let st = Style::new(14.0, 600, white);
            let (tw, _) = ui::measure(&self.text, &s, st);
            let r = Rect::from_xywh(w - 16.0 - tw - 24.0, by + 8.0, tw + 24.0, 28.0);
            ui::rrect(c, r, 14.0, ui::alpha(Color::from_rgb(0x2b, 0x2d, 0x31), ca * 0.9));
            ui::label_centered(c, &self.text, &s, r, st, Some(1));
        }
    }
}

impl super::media::Media {
    fn viewer_toast(&mut self, s: &str) { self.push_request(MediaRequest::Toast(s.into())); }
}

/// Dégradé noir vers transparent (barres de la visionneuse).
fn gradient(c: &Canvas, r: Rect, a: u8, down: bool) {
    let (p0, p1) = if down { ((r.left, r.top), (r.left, r.bottom)) } else { ((r.left, r.bottom), (r.left, r.top)) };
    let cols = [Color::from_argb(a, 0, 0, 0), Color::from_argb(0, 0, 0, 0)];
    let Some(sh) = skia_safe::shader::Shader::linear_gradient((skia_safe::Point::from(p0), skia_safe::Point::from(p1)), cols.as_ref(), None, skia_safe::TileMode::Clamp, None, None) else { return };
    let mut p = Paint::default(); p.set_shader(sh);
    c.draw_rect(r, &p);
}

fn mime_of(name: &str) -> String {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() { "jpg" | "jpeg" => "image/jpeg", "gif" => "image/gif", "webp" => "image/webp", "mp4" => "video/mp4", _ => "image/png" }.into()
}
