//! Émojis personnalisés d'un serveur (tiroir du serveur, section « Émojis du serveur ») : ajout depuis le
//! sélecteur d'images (réduction à 128 px, PNG, nom proposé d'après le fichier et modifiable) et suppression.
//! Réservé à la permission MANAGE_EXPRESSIONS (ou administrateur / propriétaire). Le serveur refuse au-delà de
//! 256 Kio, hors PNG / WebP / GIF, ou si le nom (2 à 32 caractères [A-Za-z0-9_]) est pris ; son message s'affiche.
use super::*;
use super::guild::Sheet;

/// Côté maximal de l'image envoyée (px) et poids maximal accepté par l'instance (octets).
const COTE: i32 = 128;
const POIDS_MAX: usize = 256 * 1024;
const MANAGE_EXPRESSIONS: u64 = 1 << 30;
const ADMINISTRATOR: u64 = 1 << 3;

#[derive(Default)]
pub(crate) struct EmojiUi {
    /// Serveur dont on attend l'image du sélecteur.
    attente: Option<Id>,
    image: Option<Image>,
    data: String,
    nom: String,
    erreur: String,
    envoi: bool,
    /// Émoji à supprimer.
    cible: Option<(Id, String, bool)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum EA { Ajouter, Choisir, Champ, Envoyer, Suppr(Id), ConfirmerSuppr, Retour }

/// Nom d'émoji proposé d'après un nom de fichier : sans extension, caractères hors [A-Za-z0-9_] remplacés par « _ »,
/// 2 à 32 caractères.
pub(crate) fn nom_propose(fichier: &str) -> String {
    let base = fichier.rsplit(['/', '\\']).next().unwrap_or(fichier);
    let base = base.rsplit_once('.').map_or(base, |(b, _)| b);
    let mut n: String = base.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' }).collect();
    n.truncate(32);
    let n = n.trim_matches('_').to_string();
    if n.chars().count() < 2 { "emoji".into() } else { n }
}

/// Nom valide pour l'instance : 2 à 32 caractères [A-Za-z0-9_].
pub(crate) fn nom_valide(n: &str) -> Result<(), String> {
    let l = n.chars().count();
    if !(2..=32).contains(&l) { return Err("Le nom doit faire de 2 à 32 caractères.".into()); }
    if !n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') { return Err("Lettres, chiffres et _ uniquement.".into()); }
    Ok(())
}

/// Image choisie réduite à 128 px au plus (proportions gardées), encodée en PNG : (image, data URI).
fn reduire(f: &attach::Picked) -> Result<(Image, String), String> {
    let image = Image::from_encoded(skia_safe::Data::new_copy(&f.bytes)).ok_or("Image illisible.")?;
    let (w, h) = (image.width().max(1), image.height().max(1));
    let k = (COTE as f32 / w.max(h) as f32).min(1.0);
    let (nw, nh) = (((w as f32 * k).round() as i32).max(1), ((h as f32 * k).round() as i32).max(1));
    let mut surface = skia_safe::surfaces::raster_n32_premul((nw, nh)).ok_or("Image illisible.")?;
    ui::image_rrect(surface.canvas(), &image, Rect::from_wh(nw as f32, nh as f32), 0.0);
    let image = surface.image_snapshot();
    let png = image.encode(None, skia_safe::EncodedImageFormat::PNG, None).ok_or("Image illisible.")?;
    if png.as_bytes().len() > POIDS_MAX { return Err("Image trop lourde : 256 Kio au maximum.".into()); }
    Ok((image, format!("data:image/png;base64,{}", phx_core::real::b64_encode(png.as_bytes()))))
}

impl App {
    /// Gérer les émojis : propriétaire, administrateur ou MANAGE_EXPRESSIONS.
    pub(crate) fn emo_peut(&self, g: &Guild) -> bool {
        if self.store.me.as_ref().is_some_and(|m| m.id == g.owner_id) { return true; }
        self.store.permissions_serveur(g.id).is_some_and(|p| p & (MANAGE_EXPRESSIONS | ADMINISTRATOR) != 0)
    }

    /// Image reçue du sélecteur : ouvre la feuille d'ajout. Faux si ce n'était pas pour les émojis.
    pub(crate) fn emo_choisi(&mut self, fichiers: &[attach::Picked]) -> bool {
        let Some(g) = self.emo.attente.take() else { return false };
        let Some(f) = fichiers.first() else { return true };
        self.emo.erreur.clear();
        match reduire(f) {
            Ok((img, data)) => { self.emo.image = Some(img); self.emo.data = data; if self.emo.nom.is_empty() { self.emo.nom = nom_propose(&f.name); } }
            Err(e) => { self.emo.image = None; self.emo.data.clear(); self.emo.erreur = e; }
        }
        self.gui.sheet = Some((g, Sheet::EmojiAjout));
        true
    }

    pub(crate) fn emo_act(&mut self, a: EA) {
        let Some(g) = self.gui.sheet.map(|s| s.0) else { return };
        match a {
            EA::Ajouter => {
                self.emo = EmojiUi { attente: Some(g), ..Default::default() };
                self.attach_act(attach::AttachAction::Pick(attach::PickKind::Image));
            }
            EA::Choisir => { self.emo.attente = Some(g); self.attach_act(attach::AttachAction::Pick(attach::PickKind::Image)); }
            EA::Champ => self.focus = Focus::EmojiNom,
            EA::Envoyer => {
                if self.emo.envoi { return; }
                let nom = self.emo.nom.trim().to_string();
                if self.emo.image.is_none() { self.emo.erreur = "Choisis d'abord une image.".into(); return; }
                if let Err(e) = nom_valide(&nom) { self.emo.erreur = e; return; }
                self.emo.erreur.clear();
                self.emo.envoi = true;
                self.focus = Focus::None;
                self.cmd(Command::AjouterEmoji { guild: g, nom, image: self.emo.data.clone() });
            }
            EA::Suppr(id) => {
                let Some(e) = self.store.guild(g).and_then(|gu| gu.emojis.iter().find(|e| e.id == Some(id))).cloned() else { return };
                self.emo = EmojiUi { cible: Some((id, e.name.unwrap_or_default(), e.animated)), ..Default::default() };
                self.gui.sheet = Some((g, Sheet::EmojiSuppr));
            }
            EA::ConfirmerSuppr => {
                if self.emo.envoi { return; }
                if let Some((id, _, _)) = self.emo.cible.clone() { self.emo.envoi = true; self.cmd(Command::SupprimerEmoji { guild: g, emoji: id }); }
            }
            EA::Retour => self.emo_fermer(g),
        }
    }

    /// Retour au tiroir du serveur.
    pub(crate) fn emo_fermer(&mut self, g: Id) {
        if self.focus == Focus::EmojiNom { self.focus = Focus::None; }
        self.emo = EmojiUi::default();
        self.gui.sheet = Some((g, Sheet::Main));
    }

    /// Réponse de l'instance : retour au tiroir (la liste se met à jour par GUILD_EMOJIS_UPDATE) ou message d'erreur.
    pub(crate) fn emo_event(&mut self, g: Id, result: Result<(), String>) {
        self.emo.envoi = false;
        match result {
            Ok(()) => { if matches!(self.gui.sheet, Some((x, Sheet::EmojiAjout | Sheet::EmojiSuppr)) if x == g) { self.emo_fermer(g); } }
            Err(e) => self.emo.erreur = e,
        }
    }

    pub(crate) fn emo_limiter(&mut self) {
        if self.focus == Focus::EmojiNom { self.emo.nom.retain(|c| c.is_ascii_alphanumeric() || c == '_'); self.emo.nom.truncate(32); }
    }
    pub(crate) fn emo_texte(&self) -> Option<String> { Some(self.emo.nom.clone()) }
    pub(crate) fn emo_texte_mut(&mut self) -> &mut String { &mut self.emo.nom }
    pub(crate) fn emo_entree(&mut self) { self.emo_act(EA::Envoyer); }

    /// Feuille d'ajout ou de suppression (selon `sheet`).
    pub(crate) fn emo_dessiner(&mut self, c: &Canvas, sheet: Sheet) {
        let w = self.w;
        let err_h = if self.emo.erreur.is_empty() { 0.0 } else { 40.0 };
        if sheet == Sheet::EmojiSuppr {
            let top = self.sheet_frame(c, 24.0 + 32.0 + 16.0 + 56.0 + 16.0 + err_h + 48.0 + 12.0 + 48.0 + 16.0);
            let mut y = top + 24.0;
            ui::label_centered(c, &self.text, "Supprimer l'émoji", Rect::from_xywh(16.0, y, w - 32.0, 32.0), self.st(18.0, 800, "ig-text"), Some(1));
            y += 32.0 + 16.0;
            let Some((id, nom, anime)) = self.emo.cible.clone() else { return };
            let r = Rect::from_xywh(16.0, y, w - 32.0, 56.0);
            self.fond_secondaire(c, r, 16.0);
            self.dessiner_emoji(c, id, anime, Rect::from_xywh(r.left + 14.0, r.top + 12.0, 32.0, 32.0));
            ui::label_vc(c, &self.text, &format!(":{nom}:"), r.left + 60.0, r.top, 56.0, self.st(15.5, 600, "ig-text"), r.width() - 76.0);
            y += 56.0 + 16.0;
            y = self.emo_erreur(c, y);
            let b = Rect::from_xywh(16.0, y, w - 32.0, 48.0);
            ui::rrect(c, b, 16.0, self.theme.c("ig-red"));
            let lib = if self.emo.envoi { "Suppression…" } else { "Supprimer" };
            ui::label_centered(c, &self.text, lib, b, Style::new(15.0, 700, Color::WHITE), Some(1));
            self.hits.push((b, Action::Emo(EA::ConfirmerSuppr)));
            y += 48.0 + 12.0;
            self.bouton_secondaire(c, Rect::from_xywh(16.0, y, w - 32.0, 48.0), "Annuler", None, Action::Emo(EA::Retour));
            return;
        }
        let top = self.sheet_frame(c, 24.0 + 32.0 + 16.0 + 72.0 + 16.0 + 20.0 + 48.0 + 16.0 + err_h + 48.0 + 16.0);
        let mut y = top + 24.0;
        ui::label_centered(c, &self.text, "Ajouter un émoji", Rect::from_xywh(16.0, y, w - 32.0, 32.0), self.st(18.0, 800, "ig-text"), Some(1));
        y += 32.0 + 16.0;
        let pr = Rect::from_xywh(16.0, y, 72.0, 72.0);
        self.fond_secondaire(c, pr, 18.0);
        match &self.emo.image {
            Some(img) => {
                let (iw, ih) = (img.width() as f32, img.height() as f32);
                let k = (56.0 / iw.max(ih)).clamp(0.01, 1.0);
                let (dw, dh) = (iw * k, ih * k);
                ui::image_rrect(c, img, Rect::from_xywh(pr.center_x() - dw / 2.0, pr.center_y() - dh / 2.0, dw, dh), 0.0);
            }
            None => self.icons.draw(c, "PlusLargeIcon", pr.center_x() - 14.0, pr.center_y() - 14.0, 28.0, self.theme.c("ig-accent")),
        }
        self.hits.push((pr, Action::Emo(EA::Choisir)));
        let hint = if self.emo.image.is_some() { "Touche l'image pour la changer. PNG, WebP ou GIF, réduit à 128 px." } else { "Touche pour choisir une image. PNG, WebP ou GIF, réduit à 128 px." };
        let p = text::simple(&self.text, hint, self.st(13.0, 500, "ig-muted"), w - 32.0 - 72.0 - 14.0, Some(4), TextAlign::Left);
        p.paint(c, (pr.right + 14.0, pr.center_y() - p.height() / 2.0));
        y += 72.0 + 16.0;
        ui::label_vc(c, &self.text, "Nom de l'émoji", 16.0, y, 20.0, self.st(12.0, 700, "ig-muted"), w - 32.0);
        y += 20.0;
        let r = Rect::from_xywh(16.0, y, w - 32.0, 48.0);
        ui::rrect(c, r, 13.0, self.theme.c("ig-surface2"));
        let focus = self.focus == Focus::EmojiNom;
        ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), 13.0, 1.0, self.theme.c(if focus { "ig-accent" } else { "ig-line" }));
        let nom = self.emo.nom.clone();
        let tw = if nom.is_empty() { ui::label_vc(c, &self.text, "nom_de_l_emoji", r.left + 14.0, r.top, 48.0, self.st(16.0, 500, "ig-muted"), r.width() - 28.0); 0.0 }
            else { ui::label_vc(c, &self.text, &nom, r.left + 14.0, r.top, 48.0, self.st(16.0, 500, "ig-text"), r.width() - 28.0) };
        if focus && self.blink_on() { ui::fill(c, Rect::from_xywh(r.left + 15.0 + tw, r.top + 14.0, 1.5, 20.0), self.theme.c("ig-text")); }
        self.hits.push((r, Action::Emo(EA::Champ)));
        y += 48.0 + 16.0;
        y = self.emo_erreur(c, y);
        let lib = if self.emo.envoi { "Ajout…" } else { "Ajouter" };
        let b = Rect::from_xywh(16.0, y, w - 32.0, 48.0);
        let a = if self.emo.image.is_some() && !self.emo.envoi { Action::Emo(EA::Envoyer) } else { Action::Emo(EA::Choisir) };
        if self.emo.image.is_some() { self.bouton_primaire(c, b, lib, None, a) } else { self.bouton_secondaire(c, b, "Choisir une image", None, a) }
    }

    /// Message d'erreur (s'il y en a) ; renvoie l'ordonnée suivante.
    fn emo_erreur(&mut self, c: &Canvas, y: f32) -> f32 {
        if self.emo.erreur.is_empty() { return y; }
        let msg = self.emo.erreur.clone();
        let p = text::simple(&self.text, &msg, self.st(13.5, 600, "ig-red"), self.w - 32.0, Some(2), TextAlign::Left);
        p.paint(c, (16.0, y + 2.0));
        y + 40.0
    }
}

impl App {
    /// Captures (phx-desktop) : `ajout:<fichier>` ouvre la feuille d'ajout avec cette image, `suppr` celle de suppression du premier émoji.
    pub fn emo_test(&mut self, s: &str) {
        self.ouvrir_tiroir_srv_test();
        if let Some(f) = s.strip_prefix("ajout:") {
            self.act(Action::Emo(EA::Ajouter));
            let bytes = std::fs::read(f).unwrap_or_default();
            self.files_picked(vec![attach::Picked { name: "mon chat.png".into(), mime: "image/png".into(), bytes }]);
        } else if s == "suppr" {
            let id = self.gui.sheet.and_then(|(g, _)| self.store.guild(g)).and_then(|g| g.emojis.iter().find_map(|e| e.id));
            if let Some(id) = id { self.act(Action::Emo(EA::Suppr(id))); }
        }
        self.gui.anim.value = 1.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nom_depuis_le_fichier() {
        assert_eq!(nom_propose("mon chat.png"), "mon_chat");
        assert_eq!(nom_propose("/sdcard/DCIM/Fête-1.webp"), "F_te_1");
        assert_eq!(nom_propose("a.png"), "emoji");
        assert_eq!(nom_propose(&format!("{}.gif", "x".repeat(50))).len(), 32);
    }

    #[test]
    fn nom_valide_comme_l_instance() {
        assert!(nom_valide("ok_1").is_ok());
        assert!(nom_valide("a").is_err());
        assert!(nom_valide("avec espace").is_err());
        assert!(nom_valide("é_é").is_err());
        assert!(nom_valide(&"x".repeat(33)).is_err());
    }

    #[test]
    fn image_reduite_a_128() {
        let mut s = skia_safe::surfaces::raster_n32_premul((400, 200)).unwrap();
        s.canvas().clear(Color::RED);
        let png = s.image_snapshot().encode(None, skia_safe::EncodedImageFormat::PNG, None).unwrap();
        let f = attach::Picked { name: "grand.png".into(), mime: "image/png".into(), bytes: png.as_bytes().to_vec() };
        let (img, data) = reduire(&f).unwrap();
        assert_eq!((img.width(), img.height()), (128, 64));
        assert!(data.starts_with("data:image/png;base64,"));
        assert!(reduire(&attach::Picked { name: "x.png".into(), mime: String::new(), bytes: vec![1, 2, 3] }).is_err());
    }
}
