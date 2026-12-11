//! Pièces jointes : panneau d'ajout (bouton « + »), vignettes au-dessus du compositeur, envoi avec
//! le texte et message local « en attente » pendant l'upload. La plateforme ouvre le sélecteur
//! système quand `App::take_pick_request` renvoie une demande, puis rend les fichiers par `files_picked`.
use super::*;
use phx_core::upload::{self, MAX_FILE};

/// Sélecteur à ouvrir : galerie (images et vidéos) ou tous les fichiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickKind { Media, Files, Image }

#[derive(Clone, Debug, PartialEq)]
pub enum AttachAction { Open, Close, Pick(PickKind), Remove(usize), DismissError, Swallow, Photo, GalAutoriser, GalToggle(i64) }

/// Fichier choisi par l'utilisateur (rendu par la plateforme).
#[derive(Clone, Debug)]
pub struct Picked { pub name: String, pub mime: String, pub bytes: Vec<u8> }

pub(super) struct Draft {
    name: String,
    mime: String,
    bytes: Vec<u8>,
    /// Clé de l'image décodée dans le cache d'images de l'App (images seulement).
    key: Option<String>,
    dims: Option<(u32, u32)>,
    /// Élément de la galerie d'où vient le fichier (désélection = retrait de la pièce jointe).
    gal_id: Option<i64>,
}

#[derive(Default)]
pub struct Attach {
    /// Demande d'ouverture du sélecteur système, lue par la plateforme.
    pub(super) pick_request: Option<PickKind>,
    pub(super) sheet: bool,
    /// Fichiers prêts à partir, pour le salon `channel`.
    pub(super) drafts: Vec<Draft>,
    channel: Option<Id>,
    /// Envois en cours : nonce -> (salon, texte, fichiers) pour tout rendre en cas d'échec.
    sending: HashMap<String, (Id, String, Vec<Draft>)>,
    pub(super) error: Option<String>,
    serial: u64,
}

const TILE: f32 = 80.0;
const TRAY_PAD: f32 = 10.0;

/// Type MIME d'après l'extension (sélecteur de bureau ; Android fournit le sien).
pub fn mime_of(name: &str) -> &'static str {
    match name.rsplit('.').next().map(|e| e.to_ascii_lowercase()).as_deref() {
        Some("png") => "image/png", Some("jpg" | "jpeg") => "image/jpeg", Some("gif") => "image/gif", Some("webp") => "image/webp",
        Some("mp4") => "video/mp4", Some("webm") => "video/webm", Some("mov") => "video/quicktime",
        Some("mp3") => "audio/mpeg", Some("ogg") => "audio/ogg", Some("pdf") => "application/pdf", Some("txt") => "text/plain",
        Some("zip") => "application/zip", _ => "application/octet-stream",
    }
}

impl App {
    /// Demande en attente d'ouverture du sélecteur (la plateforme l'ouvre puis appelle `files_picked`).
    pub fn take_pick_request(&mut self) -> Option<PickKind> { self.attach.pick_request.take() }

    /// Fichiers choisis dans le sélecteur système (liste vide : annulé).
    pub fn files_picked(&mut self, files: Vec<Picked>) {
        if self.slash_fichier_choisi(&files) { return; }
        if self.avatar_choisi(&files) { return; }
        if self.creer_icone_choisie(&files) { return; }
        if self.ps_image_choisie(&files) { return; }
        let Some(ch) = self.chat else { return };
        if self.attach.channel != Some(ch) { self.attach.drafts.clear(); self.attach.channel = Some(ch); }
        let depuis_galerie = self.gal_en_attente();
        for f in files {
            let gal_id = if depuis_galerie { match self.gal_attendu() { Some(None) => continue, Some(g) => g, None => None } } else { None };
            if f.bytes.len() as u64 > MAX_FILE {
                self.attach.error = Some(format!("« {} » est trop volumineux ({}) : 10 Mo maximum sans Nitro.", f.name, upload::human_size(f.bytes.len() as u64)));
                continue;
            }
            if self.attach.drafts.len() >= 10 { self.attach.error = Some("10 fichiers au maximum par message.".into()); break; }
            let mime = if f.mime.is_empty() { mime_of(&f.name).to_string() } else { f.mime };
            let mut d = Draft { name: f.name, mime, bytes: f.bytes, key: None, dims: None, gal_id };
            if d.mime.starts_with("image/") {
                // dimensions lues dans l'en-tête ; décodage complet par le cache d'images (plafonné à 1600 px)
                if let Some(i) = Image::from_encoded(skia_safe::Data::new_copy(&d.bytes)) {
                    d.dims = Some((i.width() as u32, i.height() as u32));
                    self.attach.serial += 1;
                    let key = format!("local:{}", self.attach.serial);
                    self.handle_event(Event::Image { url: key.clone(), bytes: Some(d.bytes.clone()) });
                    d.key = Some(key);
                }
            }
            self.attach.drafts.push(d);
        }
        if !depuis_galerie { self.attach.sheet = false; self.gal_fermeture(); }
    }

    /// Retire la pièce jointe venue de l'élément de galerie `id` (désélection).
    pub(crate) fn attach_retirer_galerie(&mut self, id: i64) {
        if let Some(p) = self.attach.drafts.iter().position(|d| d.gal_id == Some(id)) {
            let d = self.attach.drafts.remove(p);
            if let Some(k) = d.key { self.images.remove(&k); }
        }
    }

    /// Fichier refusé par la plateforme avant lecture (trop volumineux).
    pub fn file_too_large(&mut self, name: &str, size: u64) {
        self.attach.error = Some(format!("« {name} » est trop volumineux ({}) : 10 Mo maximum sans Nitro.", upload::human_size(size)));
    }

    /// Ouvre le panneau d'ajout (outil de capture).
    pub fn open_attach_menu(&mut self) { self.attach_act(AttachAction::Open); }
    /// Envoie le contenu du compositeur (texte et pièces jointes), comme le bouton d'envoi.
    pub fn send_composer(&mut self) { self.act(Action::Send); }
    /// Envois de fichiers encore en cours.
    pub fn uploads_in_flight(&self) -> usize { self.attach.sending.len() }

    pub(crate) fn attach_has_files(&self, ch: Id) -> bool { self.attach.channel == Some(ch) && !self.attach.drafts.is_empty() }

    pub(crate) fn attach_act(&mut self, a: AttachAction) {
        match a {
            AttachAction::Open => { self.attach.sheet = true; self.focus = Focus::None; self.gal_ouverture(); }
            AttachAction::Close => { self.attach.sheet = false; self.gal_fermeture(); }
            AttachAction::Pick(k) => { self.attach.sheet = false; self.gal_fermeture(); self.attach.pick_request = Some(k); }
            a @ (AttachAction::Photo | AttachAction::GalAutoriser | AttachAction::GalToggle(_)) => { self.gal_action(&a); }
            AttachAction::Remove(i) => {
                if i < self.attach.drafts.len() {
                    let d = self.attach.drafts.remove(i);
                    if let Some(g) = d.gal_id { self.gal_deselectionner(g); }
                    if let Some(k) = d.key { self.images.remove(&k); }
                }
            }
            AttachAction::DismissError => self.attach.error = None,
            AttachAction::Swallow => {}
        }
    }

    /// Retour système : ferme le panneau d'ajout s'il est ouvert.
    pub(crate) fn attach_back(&mut self) -> bool {
        if self.attach.sheet { self.attach.sheet = false; self.gal_fermeture(); return true; }
        false
    }

    /// Envoi avec pièces jointes ; faux s'il n'y a pas de fichier (envoi texte normal).
    pub(crate) fn attach_send(&mut self) -> bool {
        let Some(ch) = self.chat else { return false };
        if !self.attach_has_files(ch) { return false; }
        let content = self.composer.trim().to_string();
        let drafts = std::mem::take(&mut self.attach.drafts);
        self.attach.sheet = false; self.gal_fermeture();
        let reply = self.ux_take_reply(ch);
        self.nonce += 1;
        let nonce = (((time::now_ms() - 1_420_070_400_000) << 22) + (self.nonce as i64 & 0x3f_ffff)).to_string();
        self.store.push_local(ch, content.clone(), nonce.clone());
        // message local : les images s'affichent tout de suite (atténuées), depuis le cache d'images
        let atts: Vec<Attachment> = drafts.iter().enumerate().map(|(i, d)| Attachment {
            id: Id(i as u64), filename: d.name.clone(), size: d.bytes.len() as u64, url: d.key.clone().unwrap_or_default(),
            proxy_url: String::new(), content_type: Some(d.mime.clone()), width: d.dims.map(|x| x.0), height: d.dims.map(|x| x.1), ..Default::default() }).collect();
        if let Some(m) = self.store.messages.get_mut(&ch).and_then(|c| c.list.iter_mut().rev().find(|m| m.nonce.as_ref().and_then(|n| n.as_str()) == Some(&nonce))) {
            m.attachments = atts;
        }
        if let Some(r) = &reply { self.ux_mark_local_reply(ch, r); }
        let files = drafts.iter().map(|d| (d.name.clone(), d.mime.clone(), d.bytes.clone())).collect();
        self.cmd(Command::SendFiles { channel: ch, content: content.clone(), nonce: nonce.clone(), files, reply_to: reply.as_ref().map(|m| m.id), no_ping: reply.is_some() && !self.ux.reply_ping });
        self.attach.sending.insert(nonce, (ch, content, drafts));
        self.lent_envoye(ch);
        self.attach.error = None;
        self.composer.clear();
        self.sc_chat.offset = 0.0; self.sc_chat.vel = 0.0;
        true
    }

    /// Suivi des envois : succès (le message serveur a remplacé le local) ou échec (tout est rendu).
    pub(crate) fn attach_tick(&mut self) {
        if self.attach.sending.is_empty() { return; }
        let done: Vec<String> = self.attach.sending.keys().filter(|n| !self.store.pending.contains_key(*n)).cloned().collect();
        for n in done {
            let Some((ch, content, drafts)) = self.attach.sending.remove(&n) else { continue };
            match self.store.send_errors.remove(&n) {
                Some(e) => {
                    self.attach.error = Some(e);
                    // rien n'est perdu : fichiers et texte reviennent dans le compositeur
                    if self.attach.channel != Some(ch) || self.attach.drafts.is_empty() {
                        self.attach.channel = Some(ch);
                        self.attach.drafts = drafts;
                        if self.composer.is_empty() { self.composer = content; }
                    }
                }
                None => { for d in drafts { if let Some(k) = d.key { self.images.remove(&k); } } }
            }
        }
    }

    /// Hauteur occupée au-dessus du compositeur (vignettes + message d'erreur).
    pub(crate) fn attach_tray_h(&self, ch: Id) -> f32 {
        let mut h = 0.0;
        if self.attach.error.is_some() { h += 48.0; }
        if self.attach_has_files(ch) { h += TILE + 2.0 * TRAY_PAD; }
        h
    }

    /// Vignettes retirables et erreur éventuelle, dans la bande [top, top + h].
    pub(crate) fn draw_attach_tray(&mut self, c: &Canvas, ch: Id, top: f32) {
        let w = self.w;
        let mut y = top;
        if let Some(e) = self.attach.error.clone() {
            let r = Rect::from_xywh(16.0, y + 6.0, w - 32.0, 38.0);
            ui::rrect(c, r, 10.0, self.theme.c("background-feedback-critical"));
            self.icons.draw(c, "CircleErrorIcon", r.left + 10.0, r.top + 9.0, 20.0, self.theme.c("icon-feedback-critical"));
            ui::label_vc(c, &self.text, &e, r.left + 38.0, r.top, r.height(), self.st(13.0, 500, "text-default"), r.width() - 70.0);
            self.icons.draw(c, "XSmallIcon", r.right - 28.0, r.top + 9.0, 20.0, self.theme.c("icon-muted"));
            self.hits.push((r, Action::Attach(AttachAction::DismissError)));
            y += 48.0;
        }
        if !self.attach_has_files(ch) { return; }
        let n = self.attach.drafts.len();
        for i in 0..n {
            let x = 16.0 + i as f32 * (TILE + 8.0);
            if x > w { break; }
            let r = Rect::from_xywh(x, y + TRAY_PAD, TILE, TILE);
            let (key, name, mime) = { let d = &self.attach.drafts[i]; (d.key.clone(), d.name.clone(), d.mime.clone()) };
            match key.as_deref().and_then(|k| self.image(k)) {
                Some(img) => ui::image_rrect(c, &img, r, 8.0),
                None => {
                    ui::rrect(c, r, 8.0, self.theme.c("background-surface-high"));
                    let icon = if mime.starts_with("video/") { "VideoIcon" } else if mime.starts_with("image/") { "ImageIcon" } else { "PaperIcon" };
                    self.icons.draw(c, icon, r.left + (TILE - 28.0) / 2.0, r.top + 14.0, 28.0, self.theme.c("icon-default"));
                    ui::label_centered(c, &self.text, &name, Rect::from_xywh(r.left + 4.0, r.top + 48.0, TILE - 8.0, 26.0), self.st(11.0, 500, "text-muted"), Some(2));
                }
            }
            // bouton de retrait (corbeille en haut à droite)
            let b = Rect::from_xywh(r.right - 26.0, r.top + 4.0, 22.0, 22.0);
            ui::rrect(c, b, 6.0, Color::from_argb(200, 20, 20, 24));
            self.icons.draw(c, "TrashIcon", b.left + 3.0, b.top + 3.0, 16.0, self.theme.c("icon-feedback-critical"));
            self.hits.push((b.with_outset((6.0, 6.0)), Action::Attach(AttachAction::Remove(i))));
        }
    }

    /// Panneau « + » (au-dessus de tout le chat) : poignée, grille de la galerie (galerie.rs : appareil photo,
    /// photos et vidéos de l'appareil avec permission) et rangée Photos / Sondage / Fil / Applications / Fichiers.
    /// La feuille s'agrandit en glissant vers le haut.
    pub(crate) fn draw_attach_sheet(&mut self, c: &Canvas) {
        if !self.attach.sheet { return; }
        let (w, h) = (self.w, self.h);
        // sélection : feuille réduite au-dessus du compositeur (vignettes + Envoyer restent visibles)
        let sel = self.gal_avec_selection();
        let bas = if sel { self.gal_bas() } else { h };
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, bas), Color::from_argb(140, 0, 0, 0));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, bas), Action::Attach(AttachAction::Close)));
        let bar_h = 70.0;
        let top = self.gal_top_sheet();
        let r = Rect::from_xywh(0.0, top, w, bas - top + if sel { 0.0 } else { 20.0 });
        ui::rrect_radii(c, r, [24.0, 24.0, 0.0, 0.0], Color::from_rgb(10, 10, 12));
        self.hits.push((r, Action::Attach(AttachAction::Swallow)));
        ui::rrect(c, Rect::from_xywh(w / 2.0 - 18.0, r.top + 8.0, 36.0, 4.0), 2.0, self.theme.c("background-mod-strong"));
        if sel { self.draw_gal_grille(c, r.top, 0.0, bas); return; }
        self.draw_gal_grille(c, r.top, bar_h + self.inset_bottom, h);
        // rangée d'actions
        let bar = Rect::from_xywh(0.0, h - self.inset_bottom - bar_h, w, bar_h + self.inset_bottom);
        ui::fill(c, bar, Color::from_rgb(20, 20, 20));
        ui::fill(c, Rect::from_xywh(0.0, bar.top, w, 0.9), Color::from_rgb(42, 42, 42));
        let items: [(&str, &str, Action); 5] = [
            ("ImageIcon", "Photos", Action::Attach(AttachAction::Pick(PickKind::Media))),
            ("ListBulletsIcon", "Sondage", Action::Medias(medias::MA::OpenPoll)),
            ("ThreadIcon", "Fil", Action::Medias(medias::MA::OpenThread)),
            ("AppsIcon", "Applications", Action::Medias(medias::MA::OpenApps)),
            ("AttachmentIcon", "Fichiers", Action::Attach(AttachAction::Pick(PickKind::Files))),
        ];
        let tw = w / items.len() as f32;
        for (k, (icon, label, a)) in items.into_iter().enumerate() {
            let t = Rect::from_xywh(k as f32 * tw, bar.top, tw, bar_h);
            self.icons.draw(c, icon, t.center_x() - 14.0, t.top + 10.0, 28.0, self.theme.c("icon-default"));
            ui::label_centered(c, &self.text, label, Rect::from_xywh(t.left + 1.0, t.top + 42.0, t.width() - 2.0, 22.0), self.st(12.5, 500, "text-strong"), Some(1));
            self.hits.push((t, a));
        }
    }

    /// Carte d'une pièce jointe qui n'est pas une image (nom, taille).
    pub(crate) fn paint_file_card(&mut self, c: &Canvas, r: Rect, name: &str, size: u64) {
        ui::rrect(c, r, 8.0, self.theme.c("background-surface-high"));
        ui::stroke_rrect(c, r, 8.0, 1.0, Color::from_argb(20, 255, 255, 255));
        self.icons.draw(c, "PaperIcon", r.left + 12.0, r.top + (r.height() - 32.0) / 2.0, 32.0, self.theme.c("icon-default"));
        ui::label_bl(c, &self.text, name, r.left + 54.0, r.top + 27.0, self.st(15.0, 600, "text-link"), r.width() - 100.0);
        ui::label_bl(c, &self.text, &upload::human_size(size), r.left + 54.0, r.top + 47.0, self.st(12.0, 500, "text-muted"), r.width() - 100.0);
        self.icons.draw(c, "DownloadIcon", r.right - 36.0, r.top + (r.height() - 24.0) / 2.0, 24.0, self.theme.c("icon-muted"));
    }
}
