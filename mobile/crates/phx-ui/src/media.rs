//! Médias : lecture des messages vocaux, de l'audio et des vidéos, enregistrement et partage d'images.
//! L'UI ne joue rien elle-même : elle émet des `MediaRequest` lues par la plateforme (Android :
//! MediaPlayer, MediaStore, partage, lecteur vidéo système), qui renvoie l'état de lecture par
//! `media_state`. Les fichiers viennent du cœur réseau (`Command::FetchMedia` → `Event::Media`).
//! Sur bureau, rien ne joue : `media_test_step` simule l'état pour les captures.
use super::*;
use std::path::PathBuf;

/// Demande à la plateforme (voir `App::take_media_requests`).
#[derive(Clone, Debug, PartialEq)]
pub enum MediaRequest {
    /// Lit un fichier audio ; `key` revient dans `media_state`.
    Play { key: String, path: String },
    Pause,
    Resume,
    Seek { ms: i32 },
    Stop,
    /// Enregistre une image dans la galerie (Pictures/Discord).
    SaveImage { path: String, name: String, mime: String },
    /// Partage un fichier (feuille de partage système).
    Share { path: String, name: String, mime: String },
    /// Ouvre une vidéo dans le lecteur système.
    OpenVideo { path: String, mime: String },
    /// Lecteur vidéo plein écran en streaming (`ua` : User-Agent à présenter, comme le reste du client).
    PlayVideo { url: String, ua: String },
    /// Démarre le décodage muet en boucle d'un GIF vidéo (mp4 en cache) ; les images reviennent par `gifv_frame`.
    GifvStart { url: String, path: String },
    /// Arrête le décodage d'un GIF vidéo (sorti de l'écran).
    GifvStop { url: String },
    /// Message bref (toast).
    Toast(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayState { Loading, Playing, Paused, Ended, Failed }

/// Lecture audio en cours (un seul média à la fois, comme l'appli officielle).
#[derive(Clone, Debug)]
pub(crate) struct Playback { pub key: String, pub state: PlayState, pub pos_ms: i32, pub dur_ms: i32, at: std::time::Instant }

#[derive(Clone, Debug)]
enum After { Gifv, Play, Save { name: String, mime: String }, Share { name: String, mime: String }, Video { mime: String } }

#[derive(Default)]
pub(crate) struct Media {
    pub viewer: super::viewer::Viewer,
    pub play: Option<Playback>,
    files: HashMap<String, PathBuf>,
    pending: HashMap<String, Vec<After>>,
    requests: Vec<MediaRequest>,
    dir: Option<PathBuf>,
    /// Message en cours de dessin (salon, message) : contexte des zones touchables.
    pub cur: Option<(Id, Id)>,
    /// Dernier point relâché (position d'un toucher sur une forme d'onde).
    pub last_up: (f32, f32),
}

/// Actions des zones touchables médias.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum MA {
    /// Ouvre la visionneuse sur le média `key` du message.
    Open { ch: Id, msg: Id, key: String },
    /// Lecture / pause d'un audio (durée connue en secondes).
    Toggle { url: String, dur: f32 },
    /// Déplacement dans l'audio en cours (toucher sur la forme d'onde entre `l` et `r`).
    Seek { url: String, l: f32, r: f32 },
    /// Lecteur vidéo plein écran sur l'URL.
    Video { url: String },
}

/// Partie de message dynamique (msgparts.rs) : zones touchables et état de lecture.
pub(crate) enum MP {
    Tap { r: Rect, key: String },
    /// Zone qui lit une vidéo (lecteur plein écran, streaming).
    Play { r: Rect, url: String },
    /// Zone qui ouvre une URL (navigateur ou appli), p. ex. vignette de vidéo d'un aperçu de lien.
    Open { r: Rect, url: String },
    /// Message vocal : forme d'onde (progression) et durée (restante pendant la lecture).
    Voice { r: Rect, url: String, wave: Rect, bars: Vec<f32>, dur: f32, dur_p: Paragraph, dur_x: f32, dur_top: f32 },
    /// Carte de fichier audio : bouton lecture/pause et barre de progression.
    Audio { card: Rect, url: String, dur: f32 },
}

impl Media {
    pub(crate) fn push_request(&mut self, r: MediaRequest) { self.requests.push(r); }
}

fn hash(s: &str) -> u64 { s.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3)) }

pub(crate) fn duration(secs: f64) -> String { let s = secs.max(0.0).round() as u64; format!("{}:{:02}", s / 60, s % 60) }

impl App {
    // ------------------------------------------------------------------ interface plateforme

    /// Dossier des médias téléchargés (Android : cache de l'appli).
    pub fn set_media_dir(&mut self, dir: PathBuf) { super::gifv::purger(&dir, super::gifv::CACHE_DISQUE_MAX); self.media.dir = Some(dir); }
    /// La plateforme sait décoder les GIF vidéo (Android) ; sinon la vignette fixe reste affichée.
    pub fn set_video_decoder(&mut self, actif: bool) { self.gifv.actif = actif; }
    /// Image RGBA décodée d'un GIF vidéo.
    pub fn gifv_frame(&mut self, url: &str, w: i32, h: i32, rgba: &[u8]) { self.gifv.image(url, w, h, rgba); }
    /// Le décodage d'un GIF vidéo a échoué : on garde la vignette.
    pub fn gifv_error(&mut self, url: &str) { self.gifv.erreur(url); }
    /// Décodage interrompu côté plateforme (appli en arrière-plan) : reprend au prochain affichage.
    pub fn gifv_arret(&mut self, url: &str) { self.gifv.arret(url); }
    pub(crate) fn gifv_fin_image(&mut self) {
        if self.gifv.fin_image() { self.animation_visible = true; }
        let ordres = self.gifv.ordres();
        // une image de plus pour que la plateforme reçoive les ordres même si plus rien ne s'anime
        if !ordres.is_empty() { self.animation_visible = true; }
        for o in ordres {
            self.media.requests.push(match o {
                super::gifv::Ordre::Demarrer { url, chemin } => MediaRequest::GifvStart { url, path: chemin },
                super::gifv::Ordre::Arreter { url } => MediaRequest::GifvStop { url },
            });
        }
    }
    /// Image courante d'un GIF vidéo visible (None : pas de décodeur, réglage coupé, hors écran ou pas encore prête).
    pub(crate) fn gifv_visible(&mut self, c: &Canvas, r: Rect, url: &str) -> Option<Image> {
        if !self.gifv.actif || !self.set.lecture_auto || skia_safe::QuickReject::quick_reject(c, &r) { return None; }
        let (image, telecharger) = self.gifv.touche(url);
        if telecharger { self.media_fetch(url, "gifv.mp4", After::Gifv); }
        image
    }
    /// Lecteur vidéo plein écran (streaming) ; coupe l'audio en cours.
    pub(crate) fn media_stream(&mut self, url: &str) {
        if self.media.play.take().is_some() { self.media.requests.push(MediaRequest::Stop); }
        let ua = if self.cfg.official { phx_core::ident::UA } else { "DiscordPhoenix/0.1" };
        self.media.requests.push(MediaRequest::PlayVideo { url: url.into(), ua: ua.into() });
    }
    /// Demandes en attente pour la plateforme.
    pub fn take_media_requests(&mut self) -> Vec<MediaRequest> { std::mem::take(&mut self.media.requests) }
    /// État renvoyé par le lecteur : 0 lecture, 1 pause, 2 fin, 3 erreur.
    pub fn media_state(&mut self, key: &str, state: i32, pos_ms: i32, dur_ms: i32) {
        let Some(p) = self.media.play.as_mut().filter(|p| p.key == key) else { return };
        p.state = match state { 0 => PlayState::Playing, 1 => PlayState::Paused, 2 => PlayState::Ended, _ => PlayState::Failed };
        if dur_ms > 0 { p.dur_ms = dur_ms; }
        p.pos_ms = if p.state == PlayState::Ended { 0 } else { pos_ms.max(0) };
        p.at = std::time::Instant::now();
        if p.state == PlayState::Failed { self.media.requests.push(MediaRequest::Toast("Lecture impossible".into())); }
    }

    fn media_path(&self, url: &str, name: &str) -> PathBuf {
        let dir = self.media.dir.clone().unwrap_or_else(|| std::env::temp_dir().join("phx-media"));
        let base = url.split('?').next().unwrap_or(url);
        let ext = name.rsplit_once('.').map(|(_, e)| e).or_else(|| base.rsplit('/').next().and_then(|f| f.rsplit_once('.')).map(|(_, e)| e))
            .filter(|e| e.len() <= 5 && e.chars().all(|c| c.is_ascii_alphanumeric())).unwrap_or("bin");
        dir.join(format!("{:016x}.{ext}", hash(base)))
    }

    /// Télécharge (ou réutilise) un média puis enchaîne `after`.
    fn media_fetch(&mut self, url: &str, name: &str, after: After) {
        if let Some(p) = self.media.files.get(url).cloned() { self.media_after(url, &p, after); return; }
        let first = !self.media.pending.contains_key(url);
        self.media.pending.entry(url.to_string()).or_default().push(after);
        if first { let path = self.media_path(url, name); self.cmd(Command::FetchMedia { url: url.into(), path }); }
    }

    fn media_after(&mut self, url: &str, path: &std::path::Path, after: After) {
        let path = path.to_string_lossy().to_string();
        let r = match after {
            After::Gifv => { self.gifv.pret(url, std::path::Path::new(&path)); return; }
            After::Play => {
                let Some(p) = self.media.play.as_mut().filter(|p| p.key == url && p.state == PlayState::Loading) else { return };
                p.at = std::time::Instant::now();
                MediaRequest::Play { key: url.into(), path }
            }
            After::Save { name, mime } => MediaRequest::SaveImage { path, name, mime },
            After::Share { name, mime } => MediaRequest::Share { path, name, mime },
            After::Video { mime } => { self.media.viewer.video_loading = false; MediaRequest::OpenVideo { path, mime } }
        };
        self.media.requests.push(r);
    }

    /// Réponse du cœur à `FetchMedia`.
    pub(crate) fn media_event(&mut self, url: String, path: Option<PathBuf>) {
        let afters = self.media.pending.remove(&url).unwrap_or_default();
        match path {
            Some(p) => {
                self.media.files.insert(url.clone(), p.clone());
                for a in afters { self.media_after(&url, &p, a); }
            }
            None => {
                self.gifv.echec(&url);
                if let Some(p) = self.media.play.as_mut().filter(|p| p.key == url) { p.state = PlayState::Failed; }
                self.media.viewer.video_loading = false;
                if !afters.is_empty() { self.media.requests.push(MediaRequest::Toast("Téléchargement impossible".into())); }
            }
        }
    }

    // ------------------------------------------------------------------ actions

    pub(crate) fn media_act(&mut self, a: MA) {
        match a {
            MA::Open { ch, msg, key } => self.viewer_open(ch, msg, &key),
            MA::Video { url } => self.media_stream(&url),
            MA::Toggle { url, dur } => self.media_toggle(&url, dur),
            MA::Seek { url, l, r } => {
                let x = self.media.last_up.0;
                let Some(p) = self.media.play.as_mut().filter(|p| p.key == url && matches!(p.state, PlayState::Playing | PlayState::Paused)) else { self.media_toggle(&url, 0.0); return };
                let ms = (((x - l) / (r - l).max(1.0)).clamp(0.0, 1.0) * p.dur_ms as f32) as i32;
                p.pos_ms = ms; p.at = std::time::Instant::now();
                self.media.requests.push(MediaRequest::Seek { ms });
            }
        }
    }

    fn media_toggle(&mut self, url: &str, dur: f32) {
        if let Some(p) = self.media.play.as_mut().filter(|p| p.key == url) {
            let now = std::time::Instant::now();
            match p.state {
                PlayState::Playing => { p.pos_ms = Self::play_pos(p, false); p.state = PlayState::Paused; p.at = now; self.media.requests.push(MediaRequest::Pause); }
                PlayState::Paused => { p.state = PlayState::Playing; p.at = now; self.media.requests.push(MediaRequest::Resume); }
                PlayState::Loading => {}
                PlayState::Ended | PlayState::Failed => {
                    p.state = PlayState::Loading; p.pos_ms = 0;
                    self.media_fetch(url, "", After::Play);
                }
            }
            return;
        }
        if self.media.play.take().is_some() { self.media.requests.push(MediaRequest::Stop); }
        self.media.play = Some(Playback { key: url.into(), state: PlayState::Loading, pos_ms: 0, dur_ms: (dur * 1000.0) as i32, at: std::time::Instant::now() });
        self.media_fetch(url, "", After::Play);
    }

    /// Position courante (interpolée entre deux rappels du lecteur).
    fn play_pos(p: &Playback, frozen: bool) -> i32 {
        if p.state != PlayState::Playing || frozen { return p.pos_ms; }
        let v = p.pos_ms + p.at.elapsed().as_millis() as i32;
        if p.dur_ms > 0 { v.min(p.dur_ms) } else { v }
    }

    /// Enregistrement / partage d'une image (octets d'origine), lecture d'une vidéo.
    pub(crate) fn media_save(&mut self, url: &str, name: &str, mime: &str, share: bool) {
        let (n, m) = (name.to_string(), mime.to_string());
        self.media_fetch(url, name, if share { After::Share { name: n, mime: m } } else { After::Save { name: n, mime: m } });
    }
    pub(crate) fn media_video(&mut self, url: &str, name: &str, mime: &str) {
        self.media.viewer.video_loading = !self.media.files.contains_key(url);
        self.media_fetch(url, name, After::Video { mime: mime.into() });
    }

    /// URL de téléchargement d'une pièce jointe (fichier d'origine, CDN sans authentification).
    pub(crate) fn attachment_file_url(&self, a: &Attachment) -> Option<String> {
        if self.cfg.official { Some(a.url.clone()).filter(|u| !u.is_empty()) } else { self.local_url(&a.url) }
    }

    // ------------------------------------------------------------------ boucle

    /// Entrées : la visionneuse capte tout quand elle est ouverte.
    pub(crate) fn media_input(&mut self, i: Input) -> bool {
        if let Input::Up { x, y } = i { self.media.last_up = (x, y); }
        if self.media.viewer.open { self.viewer_input(i); return true; }
        false
    }
    pub(crate) fn media_back(&mut self) -> bool {
        if self.media.viewer.open && !self.media.viewer.closing { self.viewer_close(); return true; }
        false
    }
    pub(crate) fn media_step(&mut self, dt: f32) -> bool {
        let mut a = self.viewer_step(dt);
        // progression continue pendant la lecture
        if self.frozen_time.is_none() { if let Some(p) = &self.media.play { a |= matches!(p.state, PlayState::Playing | PlayState::Loading); } }
        a
    }
    pub(crate) fn media_settle(&mut self) { self.viewer_settle(); }

    // ------------------------------------------------------------------ dessin dans les messages

    /// Image de message touchable (chat.rs, `Item::Image`) : ouvre la visionneuse.
    pub(crate) fn media_tap(&mut self, r: Rect, url: &str) {
        if let Some((ch, msg)) = self.media.cur { self.hits.push((r, Action::Media(MA::Open { ch, msg, key: url.into() }))); }
    }

    pub(crate) fn paint_media_part(&mut self, c: &Canvas, mp: &MP, y: f32) {
        let frozen = self.frozen_time.is_some();
        match mp {
            MP::Tap { r, key } => self.media_tap(r.with_offset((0.0, y)), key),
            MP::Play { r, url } => self.hits.push((r.with_offset((0.0, y)), Action::Media(MA::Video { url: url.clone() }))),
            MP::Open { r, url } => self.hits.push((r.with_offset((0.0, y)), Action::Ct(super::pins::CtAction::OpenLink(url.clone())))),
            MP::Voice { r, url, wave, bars, dur, dur_p, dur_x, dur_top } => {
                let r = r.with_offset((0.0, y));
                let wave = wave.with_offset((0.0, y));
                let st = self.media.play.as_ref().filter(|p| &p.key == url).map(|p| (p.state, Self::play_pos(p, frozen), p.dur_ms));
                match st {
                    Some((state, pos, dms)) if state != PlayState::Ended => {
                        // bouton pause / chargement à la place de la lecture
                        ui::circle(c, r.left + 24.0, r.center_y(), 16.0, self.theme.c("background-brand"));
                        match state {
                            PlayState::Playing => self.icons.draw(c, "PauseIcon", r.left + 15.0, r.center_y() - 9.0, 18.0, Color::WHITE),
                            PlayState::Loading => spinner(c, r.left + 24.0, r.center_y(), 7.0, Color::WHITE, self.t0.elapsed().as_secs_f32()),
                            _ => self.icons.draw(c, "PlayIcon", r.left + 15.0, r.center_y() - 9.0, 18.0, Color::WHITE),
                        }
                        // forme d'onde qui se remplit : lu en blanc, reste estompé
                        let total = if dms > 0 { dms as f32 } else { dur * 1000.0 };
                        let frac = if total > 0.0 { (pos as f32 / total).clamp(0.0, 1.0) } else { 0.0 };
                        let n = bars.len().max(1) as f32;
                        let (on, off) = (self.theme.c("interactive-text-active"), ui::alpha(self.theme.c("icon-muted"), 0.45));
                        super::msgparts::paint_wave(c, wave, bars, |i| if (i as f32 + 0.5) / n <= frac { on } else { off });
                        // durée restante
                        let rem = duration(((total - pos as f32) / 1000.0).max(0.0) as f64);
                        let tst = self.st(14.0, 500, "text-muted");
                        ui::label_bl_right(c, &self.text, &rem, r.right - 16.0, y + dur_top + dur_p.alphabetic_baseline(), tst);
                        self.hits.push((wave, Action::Media(MA::Seek { url: url.clone(), l: wave.left, r: wave.right })));
                    }
                    _ => {
                        let col = self.theme.c("icon-muted");
                        super::msgparts::paint_wave(c, wave, bars, |_| col);
                        dur_p.paint(c, skia_safe::Point::new(*dur_x, y + dur_top));
                    }
                }
                self.hits.push((Rect::from_ltrb(r.left, r.top, r.left + 48.0, r.bottom), Action::Media(MA::Toggle { url: url.clone(), dur: *dur })));
                if st.is_none() || matches!(st, Some((PlayState::Ended, ..))) { self.hits.push((r, Action::Media(MA::Toggle { url: url.clone(), dur: *dur }))); }
            }
            MP::Audio { card, url, dur } => {
                let r = card.with_offset((0.0, y));
                let st = self.media.play.as_ref().filter(|p| &p.key == url).map(|p| (p.state, Self::play_pos(p, frozen), p.dur_ms));
                if let Some((state, pos, dms)) = st.filter(|s| s.0 != PlayState::Ended) {
                    ui::circle(c, r.left + 32.0, r.center_y(), 18.0, self.theme.c("background-brand"));
                    match state {
                        PlayState::Playing => self.icons.draw(c, "PauseIcon", r.left + 22.0, r.center_y() - 10.0, 20.0, Color::WHITE),
                        PlayState::Loading => spinner(c, r.left + 32.0, r.center_y(), 8.0, Color::WHITE, self.t0.elapsed().as_secs_f32()),
                        _ => self.icons.draw(c, "PlayIcon", r.left + 22.0, r.center_y() - 10.0, 20.0, Color::WHITE),
                    }
                    let total = if dms > 0 { dms as f32 } else { dur * 1000.0 };
                    let frac = if total > 0.0 { (pos as f32 / total).clamp(0.0, 1.0) } else { 0.0 };
                    let bar = Rect::from_xywh(r.left + 62.0, r.bottom - 8.0, r.width() - 62.0 - 48.0, 3.0);
                    ui::rrect(c, bar, 1.5, self.theme.c("background-mod-strong"));
                    ui::rrect(c, Rect::from_xywh(bar.left, bar.top, bar.width() * frac, bar.height()), 1.5, self.theme.c("background-brand"));
                    self.hits.push((Rect::from_ltrb(bar.left, bar.top - 10.0, bar.right, r.bottom), Action::Media(MA::Seek { url: url.clone(), l: bar.left, r: bar.right })));
                }
                self.hits.push((Rect::from_ltrb(r.left, r.top, r.left + 62.0, r.bottom), Action::Media(MA::Toggle { url: url.clone(), dur: *dur })));
            }
        }
    }

    // ------------------------------------------------------------------ captures de bureau

    /// Étapes de capture : `zoom:<facteur>`, `pan:<dx>,<dy>`, `swipe:<dx>`, `play:<n>:<fraction>` (n-ième
    /// audio du salon ouvert, en lecture à la fraction donnée), `pause:<n>:<fraction>`, `chrome` (masque/affiche les barres).
    pub fn media_test_step(&mut self, s: &str) -> bool {
        let (k, v) = s.split_once(':').unwrap_or((s, ""));
        match k {
            "zoom" => {
                let f: f32 = v.parse().unwrap_or(2.0);
                let (cx, cy) = (self.w / 2.0, self.h / 2.0);
                self.input(Input::Pinch { cx, cy, scale: f });
                self.input(Input::Up { x: cx, y: cy });
            }
            "pan" | "swipe" => {
                let (dx, dy) = v.split_once(',').map(|(a, b)| (a.parse().unwrap_or(0.0), b.parse().unwrap_or(0.0))).unwrap_or((v.parse().unwrap_or(0.0), 0.0));
                let (x, y) = (self.w / 2.0, self.h / 2.0);
                self.input(Input::Down { x, y });
                for i in 1..=10 { let t = i as f32 / 10.0; self.input(Input::Move { x: x + dx * t, y: y + dy * t }); }
                self.input(Input::Up { x: x + dx, y: y + dy });
            }
            "chrome" => { let v = &mut self.media.viewer; v.chrome.target = 1.0 - v.chrome.target; }
            "play" | "pause" => {
                let mut it = v.split(':');
                let n: usize = it.next().and_then(|x| x.parse().ok()).unwrap_or(0);
                let frac: f32 = it.next().and_then(|x| x.parse().ok()).unwrap_or(0.3);
                let Some(ch) = self.chat else { return true };
                let auds: Vec<(String, f64)> = self.store.messages.get(&ch).map(|m| m.list.iter().flat_map(|m| m.attachments.iter())
                    .filter(|a| a.content_type.as_deref().unwrap_or("").starts_with("audio/"))
                    .filter_map(|a| Some((self.attachment_file_url(a)?, a.duration_secs.unwrap_or(10.0)))).collect()).unwrap_or_default();
                let Some((url, d)) = auds.get(n).cloned() else { return true };
                let dur_ms = (d * 1000.0) as i32;
                self.media.play = Some(Playback { key: url, state: if k == "play" { PlayState::Playing } else { PlayState::Paused },
                    pos_ms: (dur_ms as f32 * frac) as i32, dur_ms, at: std::time::Instant::now() });
            }
            _ => return false,
        }
        true
    }
    /// Demandes émises (pour les tests de bureau).
    pub fn media_requests_peek(&self) -> &[MediaRequest] { &self.media.requests }
}

/// Indicateur de chargement (arc tournant).
pub(crate) fn spinner(c: &Canvas, cx: f32, cy: f32, r: f32, color: Color, t: f32) {
    let mut p = skia_safe::Paint::default();
    p.set_anti_alias(true); p.set_style(skia_safe::PaintStyle::Stroke); p.set_stroke_width((r * 0.28).max(2.0)); p.set_color(color);
    p.set_stroke_cap(skia_safe::PaintCap::Round);
    let start = (t * 360.0) % 360.0;
    c.draw_arc(Rect::from_xywh(cx - r, cy - r, 2.0 * r, 2.0 * r), start, 270.0, false, &p);
}
