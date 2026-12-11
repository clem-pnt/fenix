//! Modifier le profil par serveur (bouton de ma feuille de profil) : sélecteur de serveur, pseudo du serveur, et, avec Nitro,
//! avatar, bannière, pronoms et bio propres au serveur ; aperçu en direct en haut de page.
//! Écriture : `PATCH /guilds/{id}/members/@me` : `nick` (certain) ; `bio`, `pronouns`, `avatar`, `banner` (supposé, Nitro).
//! Sans Nitro, les champs Nitro sont affichés verrouillés et jamais envoyés.
use super::*;
use super::friends::Touch;
use skia_safe::EncodedImageFormat;

const HDR: f32 = 56.0;
pub(crate) const NICK_MAX: usize = 32;
pub(crate) const BIO_MAX: usize = 190;
pub(crate) const PRONOMS_MAX: usize = 40;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PsA { Neutral, Close, Save, Liste(bool), Guild(Id), Focus(Focus), PickAvatar, PickBanner, RetirerAvatar, RetirerBanner }

#[derive(Clone, Copy, PartialEq, Debug)]
enum Cible { Avatar, Banner }

pub(crate) struct ProfilSrv {
    ouvert: bool,
    anim: Spring,
    sc: Scroll,
    guild: Option<Id>,
    pub(crate) nick: String,
    pub(crate) bio: String,
    pub(crate) pronoms: String,
    /// Valeurs reçues du serveur (pour n'envoyer que ce qui change).
    init: (String, String, String),
    /// Valeurs initiales connues (sinon on attend la réponse du profil).
    charge: bool,
    avatar: Option<(Image, String)>,
    banner: Option<(Image, String)>,
    cible: Option<Cible>,
    liste: bool,
    envoi: bool,
    erreur: Option<String>,
    touch: Option<Touch>,
}
impl Default for ProfilSrv {
    fn default() -> Self {
        ProfilSrv { ouvert: false, anim: Spring::new(0.0), sc: Scroll::default(), guild: None, nick: String::new(), bio: String::new(), pronoms: String::new(),
            init: Default::default(), charge: false, avatar: None, banner: None, cible: None, liste: false, envoi: false, erreur: None, touch: None }
    }
}

/// Corps du PATCH : uniquement les champs modifiés ; `nick` vide = retour au nom global (null).
/// Les champs Nitro ne partent que si le compte a Nitro.
pub(crate) fn corps_patch(init: &(String, String, String), nick: &str, bio: &str, pronoms: &str, nitro: bool, avatar: Option<&str>, banner: Option<&str>) -> serde_json::Value {
    let mut b = serde_json::json!({});
    if nick != init.0 { b["nick"] = if nick.is_empty() { serde_json::Value::Null } else { nick.into() }; }
    if nitro {
        if bio != init.1 { b["bio"] = bio.into(); }
        if pronoms != init.2 { b["pronouns"] = pronoms.into(); }
        if let Some(a) = avatar { b["avatar"] = a.into(); }
        if let Some(a) = banner { b["banner"] = a.into(); }
    }
    b
}

/// Image recadrée au rapport `rw`:`rh`, largeur maximale `max` (data URI PNG).
pub(super) fn image_rapport(f: &attach::Picked, rw: f32, rh: f32, max: f32) -> Option<(Image, String)> {
    let image = Image::from_encoded(skia_safe::Data::new_copy(&f.bytes))?;
    let (iw, ih) = (image.width() as f32, image.height() as f32);
    let r = rw / rh;
    let (cw, ch) = if iw / ih > r { (ih * r, ih) } else { (iw, iw / r) };
    let k = (max / cw).min(1.0);
    let (ow, oh) = ((cw * k).round().max(1.0), (ch * k).round().max(1.0));
    let mut surface = skia_safe::surfaces::raster_n32_premul((ow as i32, oh as i32))?;
    let src = Rect::from_xywh((iw - cw) / 2.0, (ih - ch) / 2.0, cw, ch);
    surface.canvas().draw_image_rect(&image, Some((&src, skia_safe::canvas::SrcRectConstraint::Fast)), Rect::from_wh(ow, oh), &skia_safe::Paint::default());
    let image = surface.image_snapshot();
    let png = image.encode(None, EncodedImageFormat::PNG, None)?;
    Some((image, format!("data:image/png;base64,{}", phx_core::real::b64_encode(png.as_bytes()))))
}

impl App {
    pub(crate) fn ps_open(&self) -> bool { self.ps.ouvert && self.ps.anim.target > 0.5 }
    pub(crate) fn ps_visible(&self) -> bool { self.ps.ouvert }
    fn ps_nitro(&self) -> bool { self.store.me.as_ref().and_then(|m| m.premium_type).unwrap_or(0) > 0 }

    /// Ouvre la page (serveur du profil affiché, sinon le premier serveur).
    pub(crate) fn ps_ouvrir(&mut self, guild: Option<Id>) {
        let g = guild.filter(|g| self.store.guild(*g).is_some()).or_else(|| self.store.guilds.first().map(|g| g.id));
        self.focus = Focus::None;
        self.ps = ProfilSrv::default();
        self.ps.ouvert = true;
        self.ps.anim.target = 1.0;
        self.ps_choisir(g);
    }

    fn ps_choisir(&mut self, g: Option<Id>) {
        let Some(me) = self.store.me.as_ref().map(|m| m.id) else { return };
        self.ps.guild = g; self.ps.liste = false; self.ps.avatar = None; self.ps.banner = None; self.ps.erreur = None;
        self.ps.nick.clear(); self.ps.bio.clear(); self.ps.pronoms.clear(); self.ps.charge = false;
        let Some(g) = g else { return };
        if let Some(p) = self.mon_profil_serveur(g) { self.ps_remplir(&p); }
        else {
            // pseudo connu par l'annuaire du serveur en attendant la réponse
            let nick = self.store.guild(g).and_then(|gg| gg.members.iter().find(|m| m.user.as_ref().map(|u| u.id) == Some(me)).and_then(|m| m.nick.clone())).unwrap_or_default();
            self.ps.nick = nick.clone(); self.ps.init.0 = nick;
            self.cmd(Command::FetchProfile { user: me, guild: Some(g) });
        }
    }

    fn ps_remplir(&mut self, p: &UserProfile) {
        let gm = p.guild_member_profile.clone().unwrap_or_default();
        self.ps.nick = p.guild_member.as_ref().and_then(|m| m.nick.clone()).unwrap_or_default();
        self.ps.bio = gm.bio.unwrap_or_default();
        self.ps.pronoms = gm.pronouns.unwrap_or_default();
        self.ps.init = (self.ps.nick.clone(), self.ps.bio.clone(), self.ps.pronoms.clone());
        self.ps.charge = true;
    }

    /// Appelé à la réception d'un profil : remplit les champs si ce profil est le mien sur le serveur choisi.
    pub(crate) fn ps_profil(&mut self, user: Id, guild: Option<Id>, p: &UserProfile) {
        if !self.ps.ouvert || self.ps.charge || guild != self.ps.guild || guild.is_none() { return; }
        if self.store.me.as_ref().map(|m| m.id) != Some(user) { return; }
        self.ps_remplir(p);
    }

    pub(crate) fn ps_limiter(&mut self) {
        fn couper(s: &mut String, n: usize) { if let Some((fin, _)) = s.char_indices().nth(n) { s.truncate(fin); } }
        match self.focus {
            Focus::PsNick => couper(&mut self.ps.nick, NICK_MAX),
            Focus::PsBio => couper(&mut self.ps.bio, BIO_MAX),
            Focus::PsPronoms => couper(&mut self.ps.pronoms, PRONOMS_MAX),
            _ => {}
        }
    }

    pub(crate) fn ps_texte_mut(&mut self) -> Option<&mut String> {
        if self.ps.envoi { return None; }
        match self.focus { Focus::PsNick => Some(&mut self.ps.nick), Focus::PsBio => Some(&mut self.ps.bio), Focus::PsPronoms => Some(&mut self.ps.pronoms), _ => None }
    }
    pub(crate) fn ps_texte(&self) -> Option<String> {
        match self.focus { Focus::PsNick => Some(self.ps.nick.clone()), Focus::PsBio => Some(self.ps.bio.clone()), Focus::PsPronoms => Some(self.ps.pronoms.clone()), _ => None }
    }

    pub(crate) fn ps_step(&mut self, dt: f32) -> bool {
        let mut a = self.ps.anim.step(dt);
        a |= self.ps.sc.step(dt);
        if self.ps.anim.value == 0.0 && self.ps.anim.target == 0.0 && self.ps.ouvert { self.ps = ProfilSrv::default(); }
        a
    }
    pub(crate) fn ps_settle(&mut self) {
        let s = &mut self.ps.anim; s.value = s.target; s.vel = 0.0;
        if s.target == 0.0 { self.ps = ProfilSrv::default(); }
    }

    pub(crate) fn ps_back(&mut self) -> bool {
        if !self.ps_open() { return false; }
        if matches!(self.focus, Focus::PsNick | Focus::PsBio | Focus::PsPronoms) { self.focus = Focus::None; }
        else if self.ps.liste { self.ps.liste = false; }
        else if !self.ps.envoi { self.ps.anim.target = 0.0; }
        true
    }

    /// Réponse de `PatchMembre`.
    pub(crate) fn ps_event(&mut self, guild: Id, r: Result<(), String>) {
        if !self.ps.ouvert || self.ps.guild != Some(guild) { return; }
        self.ps.envoi = false;
        match r {
            Ok(()) => {
                if let Some(me) = self.store.me.as_ref().map(|m| m.id) {
                    self.profil_invalider(me, Some(guild));
                    self.cmd(Command::FetchProfile { user: me, guild: Some(guild) });
                }
                self.ps.anim.target = 0.0;
            }
            Err(m) => self.ps.erreur = Some(m),
        }
    }

    pub(crate) fn ps_image_choisie(&mut self, fichiers: &[attach::Picked]) -> bool {
        let Some(cible) = self.ps.cible.take() else { return false };
        let Some(f) = fichiers.first() else { return true };
        match cible {
            Cible::Avatar => match settings::image_carree(f) { Some(i) => { self.ps.avatar = Some(i); self.ps.erreur = None; } None => self.ps.erreur = Some("Image illisible.".into()) },
            Cible::Banner => match image_rapport(f, 5.0, 2.0, 1200.0) { Some(i) => { self.ps.banner = Some(i); self.ps.erreur = None; } None => self.ps.erreur = Some("Image illisible.".into()) },
        }
        true
    }

    pub(crate) fn ps_act(&mut self, a: PsA) {
        match a {
            PsA::Neutral => {}
            PsA::Close => { self.focus = Focus::None; if !self.ps.envoi { self.ps.anim.target = 0.0; } }
            PsA::Liste(o) => { self.focus = Focus::None; self.ps.liste = o; }
            PsA::Guild(g) => self.ps_choisir(Some(g)),
            PsA::Focus(f) => { if !self.ps.envoi && (f == Focus::PsNick || self.ps_nitro()) { self.focus = f; } }
            PsA::PickAvatar => if self.ps_nitro() && !self.ps.envoi { self.ps.cible = Some(Cible::Avatar); self.attach_act(attach::AttachAction::Pick(attach::PickKind::Image)); },
            PsA::PickBanner => if self.ps_nitro() && !self.ps.envoi { self.ps.cible = Some(Cible::Banner); self.attach_act(attach::AttachAction::Pick(attach::PickKind::Image)); },
            PsA::RetirerAvatar => self.ps.avatar = None,
            PsA::RetirerBanner => self.ps.banner = None,
            PsA::Save => {
                let Some(g) = self.ps.guild else { return };
                if self.ps.envoi { return; }
                let (nick, bio, pr) = (self.ps.nick.trim().to_string(), self.ps.bio.trim().to_string(), self.ps.pronoms.trim().to_string());
                let body = corps_patch(&self.ps.init, &nick, &bio, &pr, self.ps_nitro(), self.ps.avatar.as_ref().map(|a| a.1.as_str()), self.ps.banner.as_ref().map(|a| a.1.as_str()));
                self.focus = Focus::None;
                if body.as_object().map(|o| o.is_empty()).unwrap_or(true) { self.ps.anim.target = 0.0; return; }
                self.ps.envoi = true; self.ps.erreur = None;
                self.cmd(Command::PatchMembre { guild: g, body });
            }
        }
    }

    pub(crate) fn ps_input(&mut self, i: Input) -> bool {
        if !self.ps_open() { return false; }
        match i {
            Input::Down { x, y } => { self.ps.sc.dragging = true; self.ps.sc.vel = 0.0; self.ps.touch = Some(Touch::new(x, y)); }
            Input::Move { x, y } => {
                let Some(t) = self.ps.touch.as_mut() else { return true };
                let dy = y - t.y;
                if !t.moved && ((x - t.sx).abs() > 8.0 || (y - t.sy).abs() > 8.0) { t.moved = true; }
                t.x = x; t.y = y;
                t.samples.push((y, std::time::Instant::now())); if t.samples.len() > 6 { t.samples.remove(0); }
                if t.moved && !self.ps.liste { self.ps.sc.drag(-dy); }
            }
            Input::Up { x, y } => {
                let Some(t) = self.ps.touch.take() else { return true };
                self.ps.sc.dragging = false;
                if t.moved { self.ps.sc.vel = -t.vel().clamp(-8000.0, 8000.0); return true; }
                if let Some(a) = self.hits.iter().rev().find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|(_, a)| a.clone()) { self.act(a); }
                else if self.focus != Focus::None { self.focus = Focus::None; }
            }
            Input::Cancel => { self.ps.touch = None; self.ps.sc.dragging = false; }
            Input::Wheel { dy } => { let s = &mut self.ps.sc; s.offset = (s.offset - dy).clamp(0.0, s.max); }
            _ => return false,
        }
        true
    }

    // ------------------------------------------------------------------ rendu

    /// Champ de saisie (une ligne ou multiligne) avec libellé ; `verrou` : champ Nitro grisé.
    fn ps_champ(&mut self, c: &Canvas, y: f32, titre: &str, texte: &str, vide: &str, focus: Focus, multi: bool, verrou: bool, max: usize) -> f32 {
        let w = self.w;
        let cw = w - 32.0;
        ui::label_vc(c, &self.text, titre, 16.0, y, 20.0, self.st(12.0, 700, "text-muted"), cw - 80.0);
        if verrou {
            let st = self.st(11.0, 700, "text-strong");
            let tw = ui::measure(&self.text, "NITRO", st).0;
            let tag = Rect::from_xywh(16.0 + cw - tw - 16.0, y, tw + 16.0, 18.0);
            ui::rrect(c, tag, 9.0, self.theme.c("background-brand"));
            ui::label_centered(c, &self.text, "NITRO", tag, Style::new(11.0, 700, Color::WHITE), Some(1));
        }
        let st = self.st(16.0, 500, if texte.is_empty() { "input-placeholder-text-default" } else { "input-text-default" });
        let shown = if texte.is_empty() { vide } else { texte };
        let p = text::simple(&self.text, shown, st, cw - 28.0, if multi { None } else { Some(1) }, TextAlign::Left);
        let h = if multi { (p.height() + 24.0).max(96.0) } else { 48.0 };
        let r = Rect::from_xywh(16.0, y + 24.0, cw, h);
        ui::rrect(c, r, 12.0, ui::alpha(self.theme.c("background-surface-high"), if verrou { 0.5 } else { 1.0 }));
        let focused = self.focus == focus;
        let border = if focused { self.theme.c("text-link") } else { Color::from_argb(20, 255, 255, 255) };
        ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), 12.0, 1.0, border);
        let ty = if multi { r.top + 12.0 } else { r.top + (h - p.height()) / 2.0 };
        p.paint(c, (r.left + 14.0, ty));
        if focused && self.blink_on() {
            let (cx, cy) = if texte.is_empty() { (r.left + 14.0, ty) } else {
                let lm = p.get_line_metrics(); let last = lm.last();
                match last { Some(l) => { let seg = texte.rsplit('\n').next().unwrap_or(""); let ls = self.st(16.0, 500, "input-text-default"); (r.left + 14.0 + if texte.ends_with('\n') { 0.0 } else { ui::measure(&self.text, seg, ls).0.min(cw - 30.0) }, ty + l.baseline as f32 - l.ascent as f32) } None => (r.left + 14.0, ty) }
            };
            ui::fill(c, Rect::from_xywh(cx + 1.0, cy, 1.5, 20.0), self.theme.c("text-default"));
        }
        if focus != Focus::None { self.hits.push((r, Action::Ps(PsA::Focus(focus)))); }
        if focused || (multi && texte.chars().count() > max / 2) {
            let n = format!("{}/{}", texte.chars().count(), max);
            ui::label_vc(c, &self.text, &n, r.right - 80.0, r.bottom + 2.0, 18.0, self.st(12.0, 500, "text-muted"), 80.0);
        }
        24.0 + h + 14.0
    }

    /// Aperçu en direct : bannière, avatar, nom, pronoms, bio.
    fn ps_apercu(&mut self, c: &Canvas, y: f32) -> f32 {
        let w = self.w;
        let Some(me) = self.store.me.clone() else { return 0.0 };
        let r = Rect::from_xywh(16.0, y, w - 32.0, 0.0);
        let bh = 84.0;
        let nick = self.ps.nick.trim().to_string();
        let nom = if nick.is_empty() { me.display_name().to_string() } else { nick };
        let pr = self.ps.pronoms.trim().to_string();
        let bio = self.ps.bio.trim().to_string();
        let bp = if bio.is_empty() || !self.ps_nitro() { None } else { Some(text::simple(&self.text, &bio, self.st(14.0, 400, "text-default"), w - 64.0, Some(4), TextAlign::Left)) };
        let h = bh + 40.0 + 50.0 + bp.as_ref().map(|p| p.height() + 12.0).unwrap_or(0.0) + 12.0;
        let card = Rect::from_xywh(r.left, y, r.width(), h);
        c.save();
        c.clip_rrect(skia_safe::RRect::new_rect_xy(card, 16.0, 16.0), None, true);
        ui::fill(c, card, self.theme.c("background-surface-high"));
        let br = Rect::from_xywh(card.left, card.top, card.width(), bh);
        match &self.ps.banner {
            Some((img, _)) => ui::image_rrect(c, img, br, 0.0),
            None => {
                let acc = me.accent_color.map(|a| Color::from_rgb((a >> 16) as u8, (a >> 8) as u8, a as u8)).unwrap_or(self.theme.c("background-brand"));
                ui::fill(c, br, acc);
            }
        }
        c.restore();
        self.carte_bord(c, card);
        let ax = card.left + 16.0; let ay = card.top + bh - 30.0;
        ui::circle(c, ax + 32.0, ay + 32.0, 37.0, self.theme.c("background-surface-high"));
        match &self.ps.avatar {
            Some((img, _)) => ui::image_rrect(c, img, Rect::from_xywh(ax, ay, 64.0, 64.0), 32.0),
            None => self.avatar(c, &me, ax, ay, 64.0, false),
        }
        let ny = card.top + bh + 38.0;
        ui::label_vc(c, &self.text, &nom, card.left + 16.0, ny, 26.0, self.st(18.0, 700, "text-strong"), card.width() - 32.0);
        let mut sub = me.username.clone();
        if !pr.is_empty() && self.ps_nitro() { sub = format!("{sub} • {pr}"); }
        ui::label_vc(c, &self.text, &sub, card.left + 16.0, ny + 24.0, 20.0, self.st(14.0, 400, "text-muted"), card.width() - 32.0);
        if let Some(p) = bp { p.paint(c, (card.left + 16.0, ny + 54.0)); }
        h
    }

    fn carte_bord(&self, c: &Canvas, r: Rect) {
        let mut p = skia_safe::Paint::default(); p.set_anti_alias(true); p.set_style(skia_safe::PaintStyle::Stroke); p.set_stroke_width(1.0);
        p.set_color(Color::from_argb(34, 255, 255, 255));
        c.draw_rrect(skia_safe::RRect::new_rect_xy(r.with_inset((0.5, 0.5)), 15.5, 15.5), &p);
    }

    /// Ligne « Choisir une image » (avatar ou bannière) avec bouton de retrait.
    fn ps_image(&mut self, c: &Canvas, y: f32, titre: &str, choisie: bool, pick: PsA, retirer: PsA) -> f32 {
        let w = self.w; let cw = w - 32.0;
        let nitro = self.ps_nitro();
        ui::label_vc(c, &self.text, titre, 16.0, y, 20.0, self.st(12.0, 700, "text-muted"), cw - 80.0);
        if !nitro {
            let st = self.st(11.0, 700, "text-strong");
            let tw = ui::measure(&self.text, "NITRO", st).0;
            let tag = Rect::from_xywh(16.0 + cw - tw - 16.0, y, tw + 16.0, 18.0);
            ui::rrect(c, tag, 9.0, self.theme.c("background-brand"));
            ui::label_centered(c, &self.text, "NITRO", tag, Style::new(11.0, 700, Color::WHITE), Some(1));
        }
        let bw = if choisie { (cw - 8.0) * 0.6 } else { cw };
        let r = Rect::from_xywh(16.0, y + 24.0, bw, 44.0);
        ui::rrect(c, r, 12.0, ui::alpha(self.theme.c("control-secondary-background-default"), if nitro { 1.0 } else { 0.5 }));
        ui::label_centered(c, &self.text, "Changer l'image", r, Style::new(15.0, 600, ui::alpha(self.theme.c("control-secondary-text-default"), if nitro { 1.0 } else { 0.5 })), Some(1));
        if nitro { self.hits.push((r, Action::Ps(pick))); }
        if choisie {
            let r2 = Rect::from_xywh(16.0 + bw + 8.0, y + 24.0, cw - bw - 8.0, 44.0);
            ui::rrect(c, r2, 12.0, self.theme.c("control-secondary-background-default"));
            ui::label_centered(c, &self.text, "Retirer", r2, Style::new(15.0, 600, self.theme.c("text-feedback-critical")), Some(1));
            self.hits.push((r2, Action::Ps(retirer)));
        }
        24.0 + 44.0 + 14.0
    }

    pub(crate) fn draw_ps(&mut self, c: &Canvas) {
        if !self.ps.ouvert { return; }
        let (w, h) = (self.w, self.h);
        let v = self.ps.anim.value.clamp(0.0, 1.0);
        let top = self.inset_top;
        self.hits.clear();
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb((v * 90.0) as u8, 0, 0, 0));
        c.save();
        c.translate((0.0, h * (1.0 - v)));
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), self.theme.c("background-base-lower"));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Ps(PsA::Neutral)));
        // en-tête : retour, titre, Enregistrer
        self.icons.draw(c, "ArrowLargeLeftIcon", 16.0, top + 16.0, 24.0, self.theme.c("icon-default"));
        self.hits.push((Rect::from_xywh(0.0, top, 64.0, HDR), Action::Ps(PsA::Close)));
        ui::label_vc(c, &self.text, "Profil du serveur", 56.0, top, HDR, self.st(16.5, 700, "text-strong"), w - 168.0);
        let modifie = self.ps_modifie();
        let sr = Rect::from_xywh(w - 16.0 - 84.0, top + 10.0, 84.0, 36.0);
        let actif = modifie && !self.ps.envoi && self.ps.charge;
        ui::rrect(c, sr, 18.0, ui::alpha(self.theme.c("control-primary-background-default"), if actif { 1.0 } else { 0.45 }));
        ui::label_centered(c, &self.text, if self.ps.envoi { "…" } else { "Enregistrer" }, sr, Style::new(13.5, 600, ui::alpha(Color::WHITE, if actif { 1.0 } else { 0.6 })), Some(1));
        if actif { self.hits.push((sr, Action::Ps(PsA::Save))); }
        let kb = self.keyboard;
        let bottom = if kb > 0.0 { h - kb } else { h };
        let zone_haut = top + HDR;
        c.save();
        c.clip_rect(Rect::from_ltrb(0.0, zone_haut, w, bottom), None, true);
        let y0 = zone_haut + 4.0 - self.ps.sc.offset;
        let mut y = y0;
        // sélecteur de serveur
        let nom_g = self.ps.guild.and_then(|g| self.store.guild(g).cloned());
        ui::label_vc(c, &self.text, "SERVEUR", 16.0, y, 20.0, self.st(12.0, 700, "text-muted"), w - 32.0);
        let sel = Rect::from_xywh(16.0, y + 24.0, w - 32.0, 52.0);
        ui::rrect(c, sel, 12.0, self.theme.c("background-surface-high"));
        match &nom_g {
            Some(g) => {
                self.guild_icon_small(c, g, Rect::from_xywh(sel.left + 12.0, sel.top + 10.0, 32.0, 32.0));
                ui::label_vc(c, &self.text, &g.name, sel.left + 54.0, sel.top, 52.0, self.st(16.0, 600, "text-strong"), sel.width() - 54.0 - 40.0);
            }
            None => { ui::label_vc(c, &self.text, "Aucun serveur", sel.left + 14.0, sel.top, 52.0, self.st(16.0, 500, "text-muted"), sel.width() - 40.0); }
        }
        self.icons.draw(c, "ChevronSmallDownIcon", sel.right - 36.0, sel.top + 14.0, 24.0, self.theme.c("icon-muted"));
        self.hits.push((sel, Action::Ps(PsA::Liste(true))));
        y += 24.0 + 52.0 + 18.0;
        if nom_g.is_some() {
            y += self.ps_apercu(c, y) + 18.0;
            let (nick, bio, pr) = (self.ps.nick.clone(), self.ps.bio.clone(), self.ps.pronoms.clone());
            let vide = self.store.me.as_ref().map(|m| m.display_name().to_string()).unwrap_or_default();
            y += self.ps_champ(c, y, "PSEUDO SUR LE SERVEUR", &nick, &vide, Focus::PsNick, false, false, NICK_MAX);
            let nitro = self.ps_nitro();
            y += self.ps_image(c, y, "AVATAR DU SERVEUR", self.ps.avatar.is_some(), PsA::PickAvatar, PsA::RetirerAvatar);
            y += self.ps_image(c, y, "BANNIÈRE DU SERVEUR", self.ps.banner.is_some(), PsA::PickBanner, PsA::RetirerBanner);
            y += self.ps_champ(c, y, "PRONOMS", &pr, "Ajoute tes pronoms", Focus::PsPronoms, false, !nitro, PRONOMS_MAX);
            y += self.ps_champ(c, y, "À PROPOS DE MOI", &bio, "Parle-nous de toi", Focus::PsBio, true, !nitro, BIO_MAX);
            if let Some(e) = self.ps.erreur.clone() {
                let p = text::simple(&self.text, &e, self.st(14.0, 500, "text-feedback-critical"), w - 32.0, Some(3), TextAlign::Left);
                p.paint(c, (16.0, y)); y += p.height() + 12.0;
            }
            if !nitro {
                let p = text::simple(&self.text, "L'avatar, la bannière, les pronoms et la bio propres à un serveur nécessitent Nitro. Le pseudo est disponible pour tous.", self.st(13.0, 400, "text-muted"), w - 32.0, Some(4), TextAlign::Left);
                p.paint(c, (16.0, y)); y += p.height() + 12.0;
            }
        }
        y += 24.0 + self.inset_bottom + if kb > 0.0 { 24.0 } else { 0.0 };
        self.ps.sc.max = (y - y0 - (bottom - zone_haut) + 4.0).max(0.0);
        c.restore();
        // liste des serveurs
        if self.ps.liste {
            ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb(150, 0, 0, 0));
            self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Ps(PsA::Liste(false))));
            let gs: Vec<Guild> = self.store.guilds.clone();
            let rh = 56.0;
            let sh = (24.0 + gs.len() as f32 * rh + self.inset_bottom + 12.0).min(h * 0.7);
            let sr = Rect::from_xywh(0.0, h - sh, w, sh);
            ui::rrect_radii(c, sr, [16.0, 16.0, 0.0, 0.0], self.theme.c("background-base-lowest"));
            self.hits.push((sr, Action::Ps(PsA::Neutral)));
            ui::rrect(c, Rect::from_xywh(w / 2.0 - 18.0, sr.top + 8.0, 36.0, 4.0), 2.0, Color::from_argb(90, 255, 255, 255));
            c.save();
            c.clip_rect(sr, None, true);
            for (i, g) in gs.iter().enumerate() {
                let r = Rect::from_xywh(0.0, sr.top + 24.0 + i as f32 * rh, w, rh);
                if r.top > h { break; }
                self.guild_icon_small(c, g, Rect::from_xywh(16.0, r.top + 10.0, 36.0, 36.0));
                ui::label_vc(c, &self.text, &g.name, 68.0, r.top, rh, self.st(16.0, 600, "text-strong"), w - 120.0);
                if self.ps.guild == Some(g.id) { self.icons.draw(c, "CheckmarkLargeIcon", w - 40.0, r.top + 16.0, 24.0, self.theme.c("text-link")); }
                self.hits.push((r, Action::Ps(PsA::Guild(g.id))));
            }
            c.restore();
        }
        c.restore();
    }

    /// Vrai si un champ diffère de la valeur reçue (ou une image est choisie).
    fn ps_modifie(&self) -> bool {
        let nitro = self.ps_nitro();
        self.ps.nick.trim() != self.ps.init.0 || (nitro && (self.ps.bio.trim() != self.ps.init.1 || self.ps.pronoms.trim() != self.ps.init.2 || self.ps.avatar.is_some() || self.ps.banner.is_some()))
    }

    /// Étapes de capture : `psrv[:nitro][:focus][:liste][:nick=<texte>][:bio=<texte>]` (le faux backend n'a pas Nitro sauf `:nitro`).
    pub fn ps_test_step(&mut self, s: &str) -> bool {
        let Some(reste) = s.strip_prefix("psrv") else { return false };
        let g = self.store.guilds.first().map(|g| g.id);
        self.ps_ouvrir(g);
        self.ps.anim.value = 1.0;
        for o in reste.split(':').filter(|o| !o.is_empty()) {
            if o == "nitro" { if let Some(m) = self.store.me.as_mut() { m.premium_type = Some(2); } }
            else if o == "liste" { self.ps.liste = true; }
            else if o == "nick" { self.focus = Focus::PsNick; }
            else if let Some(t) = o.strip_prefix("nick=") { self.ps.nick = t.replace('_', " "); self.ps.charge = true; }
            else if let Some(t) = o.strip_prefix("bio=") { self.ps.bio = t.replace('_', " ").replace("\\n", "\n"); self.ps.charge = true; }
            else if let Some(t) = o.strip_prefix("pr=") { self.ps.pronoms = t.replace('_', " "); self.ps.charge = true; }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn init() -> (String, String, String) { ("Kit".into(), "bio".into(), "il/lui".into()) }

    #[test]
    fn corps_sans_changement_vide() {
        assert!(corps_patch(&init(), "Kit", "bio", "il/lui", true, None, None).as_object().unwrap().is_empty());
    }
    #[test]
    fn pseudo_seul_sans_nitro() {
        let b = corps_patch(&init(), "Neo", "autre", "elle", false, Some("data:x"), None);
        assert_eq!(b, serde_json::json!({ "nick": "Neo" }));
    }
    #[test]
    fn pseudo_vide_donne_null() {
        assert_eq!(corps_patch(&init(), "", "bio", "il/lui", false, None, None)["nick"], serde_json::Value::Null);
    }
    #[test]
    fn champs_nitro() {
        let b = corps_patch(&init(), "Kit", "nouveau", "elle", true, Some("data:a"), Some("data:b"));
        assert_eq!(b, serde_json::json!({ "bio": "nouveau", "pronouns": "elle", "avatar": "data:a", "banner": "data:b" }));
    }
}
