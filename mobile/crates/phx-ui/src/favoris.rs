//! Serveur virtuel « Favoris » du rail : panneau (salons et MP favoris, catégories repliables), feuilles d'actions
//! (en-tête, catégorie, salon), formulaire de catégorie, déplacement et sélecteur d'ajout. Les données viennent des
//! réglages protobuf (`favorites`, champ 15) ; toute modification passe par `Command::SetFavoris` (liste complète).
use super::*;
use phx_core::favoris as logique;
use phx_core::proto::{self, Favori, FAV_CATEGORIE};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Hit { Entete, Cat(u64), Salon(u64) }

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Sh { Entete, Cat(u64), Formulaire(u64), Salon(u64), Deplacer(u64), Choix(u64) }

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum FA {
    Ouvrir, Neutral, Fermer, Plus(u64), Replier(u64), Soon,
    AjouterIci, CreerCat, EditerCat(u64), Champ, Enregistrer, Supprimer, CopierId(u64),
    Choisir(u64, u64), Retirer(u64), Deplacer(u64), Vers(u64, u64), Aller(u64), Lu(u64),
}

pub(crate) struct FavUi {
    pub ouvert: bool,
    sheet: Option<Sh>,
    anim: Spring,
    pub hits: super::zones::Zones<Hit>,
    /// Parent visé par le sélecteur d'ajout (0 : hors catégorie).
    cible: u64,
}
impl Default for FavUi {
    fn default() -> Self { FavUi { ouvert: false, sheet: None, anim: Spring::new(0.0), hits: Default::default(), cible: 0 } }
}

const ROW: f32 = 52.0;

impl App {
    pub(crate) fn fav_sheet_open(&self) -> bool { self.fav.sheet.is_some() }
    /// Favoris complets lus dans les réglages (vide tant qu'ils ne sont pas chargés).
    fn fav_liste(&self) -> Vec<Favori> { self.conf.proto.as_deref().and_then(proto::lire_favoris).unwrap_or_default() }
    /// Ouvre une feuille (animation de montée).
    fn fav_feuille(&mut self, s: Sh) { self.fav.sheet = Some(s); self.fav.anim.target = 1.0; if self.fav.anim.value > 0.0 { self.fav.anim.value = 1.0; } }

    pub(crate) fn fav_step(&mut self, dt: f32) -> bool {
        let mut a = self.fav.anim.step(dt);
        if self.fav.anim.value == 0.0 && self.fav.anim.target == 0.0 { self.fav.sheet = None; }
        // appui long sur une ligne du panneau
        let held = self.ptr.as_ref().filter(|p| !p.moved && !self.ux.long_fired && p.target == ScrollTarget::Dms).map(|p| (p.sx, p.sy, p.t.elapsed().as_millis()));
        if let Some((x, y, ms)) = held {
            if self.fav.ouvert && self.fav.sheet.is_none() && !self.ux_open() {
                if ms >= 420 {
                    if let Some(&(_, h)) = self.fav.hits.trouver(x, y) {
                        self.ux.long_fired = true; self.sc_dms.dragging = false; self.focus = Focus::None;
                        self.fav.anim.value = 0.0;
                        self.fav_feuille(match h { Hit::Entete => Sh::Entete, Hit::Cat(c) => Sh::Cat(c), Hit::Salon(s) => Sh::Salon(s) });
                        a = true;
                    }
                } else { a = true; }
            }
        }
        self.fav.hits.clear();
        a
    }
    pub(crate) fn fav_settle(&mut self) {
        self.fav.anim.value = self.fav.anim.target; self.fav.anim.vel = 0.0;
        if self.fav.anim.target == 0.0 { self.fav.sheet = None; }
    }
    /// Retour Android : ferme la feuille (le formulaire et le sélecteur reviennent à leur feuille).
    pub(crate) fn fav_back(&mut self) -> bool {
        let Some(s) = self.fav.sheet else { return false };
        if self.focus == Focus::DossierNom { self.focus = Focus::None; }
        match s { Sh::Deplacer(c) => self.fav.sheet = Some(Sh::Salon(c)), _ => self.fav.anim.target = 0.0 }
        true
    }
    /// Captures : ouvre la vue Favoris (et éventuellement une feuille : entete, cat, salon, form, deplacer, choix).
    pub fn fav_test_step(&mut self, s: &str) -> bool {
        let Some(r) = s.strip_prefix("fav") else { return false };
        let l = self.fav_liste();
        let g = logique::groupes(&l);
        let premier_salon = g.iter().flat_map(|x| x.salons.iter()).next().map(|f| f.id).unwrap_or(0);
        let premiere_cat = g.iter().find_map(|x| x.categorie.as_ref()).map(|c| c.id).unwrap_or(0);
        self.fav.ouvert = true; self.sc_dms = Default::default();
        match r.trim_start_matches(':') {
            "entete" => { self.fav_feuille(Sh::Entete); self.fav.anim.value = 1.0; }
            "cat" => { self.fav_feuille(Sh::Cat(premiere_cat)); self.fav.anim.value = 1.0; }
            "form" => { self.fav_act(FA::EditerCat(premiere_cat)); self.fav.anim.value = 1.0; }
            "salon" => { self.fav_feuille(Sh::Salon(premier_salon)); self.fav.anim.value = 1.0; }
            "deplacer" => { self.fav_feuille(Sh::Deplacer(premier_salon)); self.fav.anim.value = 1.0; }
            "choix" => { self.fav_act(FA::AjouterIci); self.fav.anim.value = 1.0; }
            _ => {}
        }
        true
    }

    /// Ajoute ou retire un salon (ou MP) des favoris : appelé par le menu contextuel d'un salon.
    pub fn basculer_favori(&mut self, channel: Id) { self.fav_ecrire(|l| logique::basculer(l, channel.0)); }
    pub fn est_favori(&self, channel: Id) -> bool { logique::est_favori(&self.fav_liste(), channel.0) }

    /// Applique une modification à la liste complète et l'envoie (rien si elle ne change rien ou si les réglages manquent).
    fn fav_ecrire(&mut self, f: impl FnOnce(&mut Vec<Favori>) -> bool) {
        if self.conf.proto.is_none() { return; }
        let mut l = self.fav_liste();
        if f(&mut l) { self.cmd(Command::SetFavoris { favoris: l }); }
    }

    pub(crate) fn fav_act(&mut self, a: FA) {
        let ferme = |s: &mut App| s.fav.anim.target = 0.0;
        match a {
            FA::Neutral | FA::Soon => {}
            FA::Ouvrir => { self.fav.ouvert = true; self.sc_dms = Default::default(); self.sel_guild = None; }
            FA::Fermer => ferme(self),
            FA::Plus(p) => { self.fav.cible = p; self.gui.dossier_nom.clear(); self.fav_feuille(if p == 0 { Sh::Entete } else { Sh::Choix(p) }); if p != 0 { self.focus = Focus::None; } }
            FA::Replier(c) => { let r = !self.fav_liste().iter().any(|f| f.id == c && f.replie); self.fav_ecrire(|l| logique::replier(l, c, r)); }
            FA::AjouterIci => { let p = match self.fav.sheet { Some(Sh::Cat(c)) => c, _ => 0 }; self.fav.cible = p; self.gui.dossier_nom.clear(); self.fav_feuille(Sh::Choix(p)); }
            FA::CreerCat => { self.gui.dossier_nom.clear(); self.fav_feuille(Sh::Formulaire(0)); self.focus = Focus::DossierNom; }
            FA::EditerCat(c) => {
                self.gui.dossier_nom = self.fav_liste().iter().find(|f| f.id == c).map(|f| f.surnom.clone()).unwrap_or_default();
                self.fav_feuille(Sh::Formulaire(c)); self.focus = Focus::DossierNom;
            }
            FA::Champ => self.focus = Focus::DossierNom,
            FA::Enregistrer => {
                let nom = self.gui.dossier_nom.trim().to_string();
                if let Some(Sh::Formulaire(c)) = self.fav.sheet {
                    let id = logique::nouvel_id(&self.fav_liste(), time::now_ms() as u64, time::now_ms() as u64 * 2654435761);
                    self.fav_ecrire(|l| if c == 0 { logique::creer_categorie(l, id, &nom) } else { logique::renommer_categorie(l, c, &nom) });
                }
                if self.focus == Focus::DossierNom { self.focus = Focus::None; }
                ferme(self);
            }
            FA::Supprimer => { if let Some(Sh::Formulaire(c)) = self.fav.sheet { self.fav_ecrire(|l| logique::supprimer_categorie(l, c)); } self.focus = Focus::None; ferme(self); }
            FA::CopierId(i) => { self.copy_request = Some(i.to_string()); ferme(self); }
            FA::Choisir(canal, parent) => { self.fav_ecrire(|l| logique::ajouter(l, canal, parent)); self.focus = Focus::None; ferme(self); }
            FA::Retirer(c) => { self.fav_ecrire(|l| logique::retirer(l, c)); ferme(self); }
            FA::Deplacer(c) => self.fav_feuille(Sh::Deplacer(c)),
            FA::Vers(c, p) => { self.fav_ecrire(|l| logique::deplacer(l, c, p)); ferme(self); }
            FA::Aller(c) => {
                if let Some(g) = self.store.channel(Id(c)).and_then(|ch| ch.guild_id) { self.act(Action::SelectGuild(g)); self.fav.ouvert = false; }
                ferme(self);
            }
            FA::Lu(c) => {
                if let Some(m) = self.store.channel(Id(c)).and_then(|ch| ch.last_message_id) {
                    self.store.last_read.insert(Id(c), m); self.store.mentions.insert(Id(c), 0); self.store.version += 1;
                    self.cmd(Command::Ack { channel: Id(c), message: m });
                }
                ferme(self);
            }
        }
    }

    // ------------------------------------------------------------------ panneau

    pub(crate) fn draw_fav_panel(&mut self, c: &Canvas, panel_top: f32) {
        let (w, h) = (self.w, self.h);
        let px = home::RAIL;
        let top = panel_top - 4.0;
        let bottom = h - self.inset_bottom - 72.0;
        c.save();
        let y = top + 16.0;
        let ic = if self.icons.has("StarIcon") { "StarIcon" } else { "TextIcon" };
        self.icons.draw(c, ic, px + 16.0, y + 2.0, 24.0, self.theme.c("text-strong"));
        let tw = ui::label(c, &self.text, "Favoris", px + 48.0, y, self.st(20.0, 700, "mobile-text-heading-primary"), w - px - 130.0);
        self.icons.draw(c, "ChevronSmallRightIcon", px + 48.0 + tw + 2.0, y + 4.0, 20.0, self.theme.c("icon-muted"));
        let plus = Rect::from_xywh(w - 16.0 - 36.0, y - 6.0, 36.0, 36.0);
        ui::rrect(c, plus, 10.0, self.theme.c("background-base-lowest"));
        ui::stroke_rrect(c, plus.with_inset((0.5, 0.5)), 10.0, 1.0, Color::from_argb(40, 255, 255, 255));
        self.icons.draw(c, "PlusLargeIcon", plus.left + 9.0, plus.top + 9.0, 18.0, self.theme.c("icon-default"));
        self.hits.push((plus, Action::Fav(FA::Plus(0))));
        let en_tete = Rect::from_xywh(px, y - 8.0, plus.left - px, 40.0);
        self.fav.hits.push((en_tete, Hit::Entete));
        let list_top = y + 44.0;
        ui::fill(c, Rect::from_xywh(px + 16.0, list_top - 8.0, w - px - 32.0, 1.0), self.theme.c("background-mod-subtle"));
        c.clip_rect(Rect::from_xywh(px, list_top - 7.0, w - px, bottom - list_top + 7.0), None, true);
        let liste = self.fav_liste();
        let mut yy = list_top - self.sc_dms.offset;
        let start = yy;
        let sel_ch = self.chat;
        for g in logique::groupes(&liste) {
            if let Some(cat) = &g.categorie {
                yy += 12.0;
                let col = self.theme.c("channels-default");
                let nom = if cat.surnom.is_empty() { "Catégorie".to_string() } else { cat.surnom.clone() };
                let lw = ui::label_vc(c, &self.text, &nom, px + 16.0, yy, 28.0, Style::new(14.0, 600, col), w - px - 90.0);
                self.icons.draw(c, if cat.replie { "ChevronSmallRightIcon" } else { "ChevronSmallDownIcon" }, px + 16.0 + lw + 2.0, yy + 6.0, 16.0, col);
                let r = Rect::from_xywh(px, yy, w - px - 56.0, 28.0);
                self.hits.push((r, Action::Fav(FA::Replier(cat.id))));
                self.fav.hits.push((Rect::from_xywh(px, yy, w - px, 28.0), Hit::Cat(cat.id)));
                self.icons.draw(c, "PlusLargeIcon", w - 40.0, yy + 6.0, 16.0, col);
                self.hits.push((Rect::from_xywh(w - 60.0, yy - 4.0, 52.0, 36.0), Action::Fav(FA::Plus(cat.id))));
                yy += 30.0;
                if cat.replie { continue; }
            }
            for f in &g.salons { yy = self.fav_ligne(c, f, yy, px, sel_ch); }
        }
        if liste.is_empty() {
            ui::label_centered(c, &self.text, "Aucun favori. Touche + pour en ajouter.", Rect::from_xywh(px + 16.0, list_top + 20.0, w - px - 32.0, 60.0), self.st(14.0, 500, "text-muted"), Some(2));
        }
        self.sc_dms.max = (yy - start + 16.0 - (bottom - list_top)).max(0.0);
        c.restore();
    }

    /// Une ligne de salon ou de MP favori. Renvoie l'ordonnée suivante (0 de hauteur si l'élément est inconnu).
    fn fav_ligne(&mut self, c: &Canvas, f: &Favori, yy: f32, px: f32, sel_ch: Option<Id>) -> f32 {
        let w = self.w;
        let Some(ch) = self.store.channel(Id(f.id)).cloned() else { return yy };
        let r = Rect::from_xywh(px + 8.0, yy, w - px - 16.0, 40.0);
        let sel = sel_ch == Some(ch.id);
        if sel { ui::rrect(c, r, 8.0, self.theme.c("background-mod-normal")); }
        let dim = self.store.channel_muted(&ch);
        if dim { c.save_layer_alpha(None, 115); }
        let (unread, bw) = self.channel_row_unread(c, &ch, r, px);
        let col = self.theme.c(if sel || unread { "interactive-text-active" } else { "channels-default" });
        let (tx, nom) = match ch.kind {
            ChannelType::Dm | ChannelType::GroupDm => {
                if let Some(u) = ch.recipients.first().cloned() { self.avatar(c, &u, r.left + 8.0, yy + 6.0, 28.0, false); }
                let n = if f.surnom.is_empty() { if ch.kind == ChannelType::Dm { ch.recipients.first().map(|u| u.display_name().to_string()).unwrap_or_default() } else { ch.name.clone().unwrap_or_else(|| ch.recipients.iter().map(|u| u.display_name()).collect::<Vec<_>>().join(", ")) } } else { f.surnom.clone() };
                (px + 48.0, n)
            }
            _ => {
                let icon = match ch.kind { ChannelType::GuildVoice => "VoiceNormalIcon", ChannelType::GuildAnnouncement => "AnnouncementsIcon", ChannelType::GuildForum => "ForumIcon", _ => "TextIcon" };
                self.icons.draw(c, if self.icons.has(icon) { icon } else { "TextIcon" }, px + 20.0, yy + 10.0, 20.0, col);
                (px + 48.0, if f.surnom.is_empty() { ch.name.clone().unwrap_or_default() } else { f.surnom.clone() })
            }
        };
        ui::label_vc(c, &self.text, &nom, tx, yy, 40.0, Style::new(16.0, if unread { 700 } else { 500 }, col), w - tx - 16.0 - bw);
        if dim { c.restore(); }
        self.hits.push((r, Action::OpenChannel(ch.id)));
        self.fav.hits.push((r, Hit::Salon(f.id)));
        yy + 42.0
    }

    // ------------------------------------------------------------------ feuilles

    fn fav_cadre(&mut self, c: &Canvas, contenu: f32) -> f32 {
        let (w, h) = (self.w, self.h);
        let p = self.fav.anim.value;
        self.hits.clear();
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb((p.clamp(0.0, 1.0) * 140.0) as u8, 0, 0, 0));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Fav(FA::Fermer)));
        let plein = (contenu + self.inset_bottom).min(h * 0.9);
        let top = h - plein * p;
        let sr = Rect::from_xywh(0.0, top, w, plein + 40.0);
        ui::rrect_radii(c, sr, [24.0, 24.0, 0.0, 0.0], self.theme.c("background-surface-high"));
        self.hits.push((sr, Action::Fav(FA::Neutral)));
        ui::rrect(c, Rect::from_xywh(w / 2.0 - 18.0, top + 8.0, 36.0, 4.0), 2.0, self.theme.c("background-mod-strong"));
        top
    }

    /// Groupe de lignes (icône, libellé, action, danger, bientôt) ; renvoie l'ordonnée suivante.
    fn fav_lignes(&mut self, c: &Canvas, y: f32, rows: Vec<(&str, String, FA, bool, bool)>) -> f32 {
        let w = self.w;
        let gr = Rect::from_xywh(16.0, y, w - 32.0, rows.len() as f32 * ROW);
        ui::rrect(c, gr, 16.0, self.theme.c("background-mod-subtle"));
        for (i, (icon, label, a, danger, soon)) in rows.into_iter().enumerate() {
            let rr = Rect::from_xywh(gr.left, y + i as f32 * ROW, gr.width(), ROW);
            if i > 0 { ui::fill(c, Rect::from_xywh(rr.left + 52.0, rr.top, rr.width() - 52.0, 0.6), self.theme.c("background-mod-subtle")); }
            let col = self.theme.c(if danger { "text-feedback-critical" } else { "icon-default" });
            let icon = if self.icons.has(icon) { icon } else { "TextIcon" };
            self.icons.draw(c, icon, rr.left + 16.0, rr.top + 16.0, 20.0, col);
            let tc = if danger { self.theme.c("text-feedback-critical") } else if soon { ui::alpha(self.theme.c("text-strong"), 0.5) } else { self.theme.c("text-strong") };
            ui::label_vc(c, &self.text, &label, rr.left + 52.0, rr.top - if soon { 8.0 } else { 0.0 }, ROW, Style::new(16.0, 500, tc), rr.width() - 76.0);
            if soon { ui::label_vc(c, &self.text, "Bientôt", rr.left + 52.0, rr.top + 14.0, ROW, self.st(12.0, 600, "text-muted"), 100.0); }
            self.hits.push((rr, Action::Fav(if soon { FA::Soon } else { a })));
        }
        gr.bottom + 12.0
    }

    fn fav_titre(&mut self, c: &Canvas, y: f32, t: &str) -> f32 {
        ui::label_centered(c, &self.text, t, Rect::from_xywh(16.0, y, self.w - 32.0, 32.0), self.st(18.0, 700, "text-strong"), Some(1));
        y + 32.0 + 12.0
    }

    pub(crate) fn draw_fav_ui(&mut self, c: &Canvas) {
        let Some(sh) = self.fav.sheet else { return };
        let liste = self.fav_liste();
        match sh {
            Sh::Entete => {
                let top = self.fav_cadre(c, 24.0 + 44.0 + 2.0 * ROW + 24.0);
                let y = self.fav_titre(c, top + 24.0, "Favoris");
                self.fav_lignes(c, y, vec![("PlusLargeIcon", "Ajouter aux favoris".into(), FA::AjouterIci, false, false), ("FolderIcon", "Créer une catégorie".into(), FA::CreerCat, false, false)]);
            }
            Sh::Cat(id) => {
                let nom = liste.iter().find(|f| f.id == id).map(|f| f.surnom.clone()).unwrap_or_default();
                let top = self.fav_cadre(c, 24.0 + 44.0 + 3.0 * ROW + 24.0);
                let y = self.fav_titre(c, top + 24.0, &nom);
                self.fav_lignes(c, y, vec![("PlusLargeIcon", "Ajouter à la catégorie".into(), FA::AjouterIci, false, false), ("SettingsIcon", "Modifier la catégorie".into(), FA::EditerCat(id), false, false), ("IdIcon", "Copier l'ID de la catégorie".into(), FA::CopierId(id), false, false)]);
            }
            Sh::Formulaire(id) => {
                let top = self.fav_cadre(c, 24.0 + 44.0 + 20.0 + 56.0 + 16.0 + ROW + 24.0);
                let w = self.w;
                let mut y = top + 24.0;
                ui::label_centered(c, &self.text, if id == 0 { "Nouvelle catégorie" } else { "Paramètres de la catégorie" }, Rect::from_xywh(16.0, y, w - 140.0, 32.0), self.st(18.0, 700, "text-strong"), Some(1));
                let b = Rect::from_xywh(w - 16.0 - 100.0, y, 100.0, 32.0);
                ui::label_centered(c, &self.text, "Enregistrer", b, self.st(15.0, 600, "text-link"), Some(1));
                self.hits.push((b, Action::Fav(FA::Enregistrer)));
                y += 44.0;
                ui::label_vc(c, &self.text, "Nom de la catégorie", 16.0, y, 20.0, self.st(13.0, 700, "text-muted"), w - 32.0);
                y += 20.0;
                let r = Rect::from_xywh(16.0, y, w - 32.0, 48.0);
                ui::rrect(c, r, 12.0, self.theme.c("background-mod-subtle"));
                let focus = self.focus == Focus::DossierNom;
                ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), 12.0, 1.0, if focus { self.theme.c("text-link") } else { Color::from_argb(40, 255, 255, 255) });
                let nom = self.gui.dossier_nom.clone();
                let tw = if nom.is_empty() { ui::label_vc(c, &self.text, "Nom de la catégorie", r.left + 14.0, r.top, 48.0, self.st(16.0, 500, "input-placeholder-text-default"), r.width() - 56.0); 0.0 }
                    else { ui::label_vc(c, &self.text, &nom, r.left + 14.0, r.top, 48.0, self.st(16.0, 500, "input-text-default"), r.width() - 56.0) };
                if focus && self.blink_on() { ui::fill(c, Rect::from_xywh(r.left + 15.0 + tw, r.top + 14.0, 1.5, 20.0), self.theme.c("text-default")); }
                self.hits.push((r, Action::Fav(FA::Champ)));
                if !nom.is_empty() { self.icons.draw(c, "CircleXIcon", r.right - 34.0, r.top + 14.0, 20.0, self.theme.c("icon-muted")); }
                y += 48.0 + 16.0;
                if id != 0 { self.fav_lignes(c, y, vec![("TrashIcon", "Supprimer la catégorie".into(), FA::Supprimer, true, false)]); }
            }
            Sh::Salon(id) => {
                let ch = self.store.channel(Id(id)).cloned();
                let nom = ch.as_ref().map(|k| if k.kind == ChannelType::Dm { k.recipients.first().map(|u| u.display_name().to_string()).unwrap_or_default() } else { format!("#{}", k.name.clone().unwrap_or_default()) }).unwrap_or_default();
                let en_serveur = ch.as_ref().is_some_and(|k| k.guild_id.is_some());
                let contenu = 24.0 + 44.0 + (if en_serveur { ROW + 12.0 } else { 0.0 }) + 2.0 * ROW + 12.0 + 2.0 * ROW + 12.0 + 3.0 * ROW + 12.0 + 3.0 * ROW + 24.0;
                let top = self.fav_cadre(c, contenu);
                let mut y = self.fav_titre(c, top + 24.0, &nom);
                if en_serveur { y = self.fav_lignes(c, y, vec![("ServerIcon", "Aller sur le serveur".into(), FA::Aller(id), false, false)]); }
                y = self.fav_lignes(c, y, vec![("FolderIcon", "Déplacer vers…".into(), FA::Deplacer(id), false, false), ("StarIcon", "Retirer des favoris".into(), FA::Retirer(id), true, false)]);
                y = self.fav_lignes(c, y, vec![("UserPlusIcon", "Inviter".into(), FA::Soon, false, true), ("LinkIcon", "Copier le lien".into(), FA::Soon, false, true)]);
                y = self.fav_lignes(c, y, vec![("EyeIcon", "Marquer comme lu".into(), FA::Lu(id), false, false), ("BellSlashIcon", "Rendre le salon muet".into(), FA::Soon, false, true), ("BellIcon", "Paramètres de notification".into(), FA::Soon, false, true)]);
                self.fav_lignes(c, y, vec![("ThreadIcon", "Fils".into(), FA::Soon, false, true), ("SettingsIcon", "Modifier le salon".into(), FA::Soon, false, true), ("IdIcon", "Copier l'identifiant du salon".into(), FA::CopierId(id), false, false)]);
            }
            Sh::Deplacer(id) => {
                let cats: Vec<Favori> = liste.iter().filter(|f| f.genre == FAV_CATEGORIE).cloned().collect();
                let actuel = liste.iter().find(|f| f.id == id).map(|f| f.parent).unwrap_or(0);
                let n = cats.len() + 1;
                let top = self.fav_cadre(c, 24.0 + 44.0 + n as f32 * ROW + 24.0);
                let y = self.fav_titre(c, top + 24.0, "Déplacer vers…");
                let mut rows = vec![("StarIcon", "Aucune catégorie".to_string(), FA::Vers(id, 0), false, actuel == 0)];
                for k in &cats { rows.push(("FolderIcon", k.surnom.clone(), FA::Vers(id, k.id), false, actuel == k.id)); }
                // la catégorie actuelle est grisée (sans action)
                let rows = rows.into_iter().map(|(i, l, a, d, courant)| if courant { (i, l, FA::Neutral, d, false) } else { (i, l, a, d, false) }).collect();
                self.fav_lignes(c, y, rows);
            }
            Sh::Choix(parent) => self.draw_fav_choix(c, parent, &liste),
        }
    }

    /// Sélecteur d'ajout : recherche dans les salons des serveurs et les MP, pas déjà en favoris.
    fn draw_fav_choix(&mut self, c: &Canvas, parent: u64, liste: &[Favori]) {
        let w = self.w;
        let q = self.gui.dossier_nom.trim().to_lowercase();
        let mut cand: Vec<(Id, String, Option<String>)> = vec![];
        for d in &self.store.dms {
            let n = if d.kind == ChannelType::Dm { d.recipients.first().map(|u| u.display_name().to_string()).unwrap_or_default() } else { d.name.clone().unwrap_or_else(|| d.recipients.iter().map(|u| u.display_name()).collect::<Vec<_>>().join(", ")) };
            cand.push((d.id, n, None));
        }
        for g in &self.store.guilds {
            for ch in g.channels.iter().filter(|k| matches!(k.kind, ChannelType::GuildText | ChannelType::GuildAnnouncement | ChannelType::GuildForum) && self.store.visible(k)) {
                cand.push((ch.id, format!("#{}", ch.name.clone().unwrap_or_default()), Some(g.name.clone())));
            }
        }
        cand.retain(|(id, n, g)| !liste.iter().any(|f| f.id == id.0) && (q.is_empty() || n.to_lowercase().contains(&q) || g.as_ref().is_some_and(|g| g.to_lowercase().contains(&q))));
        cand.truncate(7);
        let contenu = 24.0 + 44.0 + 48.0 + 12.0 + (cand.len().max(1) as f32) * ROW + 24.0;
        let top = self.fav_cadre(c, contenu);
        let mut y = self.fav_titre(c, top + 24.0, "Ajouter aux favoris");
        let r = Rect::from_xywh(16.0, y, w - 32.0, 44.0);
        ui::rrect(c, r, 22.0, self.theme.c("background-base-lowest"));
        self.icons.draw(c, "MagnifyingGlassIcon", r.left + 14.0, r.top + 13.0, 18.0, self.theme.c("icon-muted"));
        let focus = self.focus == Focus::DossierNom;
        let tw = if q.is_empty() { ui::label_vc(c, &self.text, "Rechercher un salon ou un MP", r.left + 42.0, r.top, 44.0, self.st(15.0, 500, "text-muted"), r.width() - 56.0); 0.0 }
            else { ui::label_vc(c, &self.text, &self.gui.dossier_nom, r.left + 42.0, r.top, 44.0, self.st(15.0, 500, "text-strong"), r.width() - 56.0) };
        if focus && self.blink_on() { ui::fill(c, Rect::from_xywh(r.left + 43.0 + tw, r.top + 12.0, 1.5, 20.0), self.theme.c("text-default")); }
        self.hits.push((r, Action::Fav(FA::Champ)));
        y += 44.0 + 12.0;
        if cand.is_empty() { ui::label_centered(c, &self.text, "Aucun résultat", Rect::from_xywh(16.0, y, w - 32.0, ROW), self.st(14.0, 500, "text-muted"), Some(1)); }
        for (id, nom, srv) in cand {
            let rr = Rect::from_xywh(16.0, y, w - 32.0, ROW);
            ui::label_vc(c, &self.text, &nom, rr.left + 12.0, rr.top, ROW, self.st(16.0, 500, "text-strong"), rr.width() - 24.0 - if srv.is_some() { 120.0 } else { 0.0 });
            if let Some(s) = srv { let (sw, _) = ui::measure(&self.text, &s, self.st(13.0, 500, "text-muted")); let sw = sw.min(120.0); ui::label_vc(c, &self.text, &s, rr.right - 12.0 - sw, rr.top, ROW, self.st(13.0, 500, "text-muted"), sw); }
            self.hits.push((rr, Action::Fav(FA::Choisir(id.0, parent))));
            y += ROW;
        }
    }
}
