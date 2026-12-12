//! Menus contextuels officiels (appui long) :
//! - salon : feuille du bas (icône du serveur + « #salon », groupes en cartes arrondies), mi-hauteur puis dépliée au glisser ;
//! - MP : feuille du bas (avatar + « @nom ») ;
//! - serveur du rail : petit menu flottant ancré à côté de l'icône (« Marquer comme lu », « Notifications », « Plus d'options »,
//!   ce dernier ouvrant la feuille complète du serveur, guild.rs).
//! Les feuilles utilisent le comportement commun des tiroirs (tiroir.rs). Actions inexistantes (épingler) : « Bientôt » sans aucune requête ; les autres réutilisent l'existant (ack, sourdine et notifications par salon,
//! invitation, profil, fermeture du MP).
use super::*;
use super::tiroir::{Cle, Dim};

const MARGE: f32 = 16.0;
/// Hauteur d'une ligne de carte (mesurée sur l'officiel : 55 dp).
const LIGNE_H: f32 = 55.0;
const ECART: f32 = 24.0;
/// Haut des cartes sous le haut de la feuille (poignée + en-tête).
const ENTETE_H: f32 = 91.0;
/// Haut de la feuille dépliée sous la barre d'état (comme le profil : 59,5 dp).
const HAUT_PLEIN: f32 = 59.5;
/// Part de l'écran visible à l'ouverture (officiel : 60 %).
const PART_MI: f32 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Cible { Salon(Id), Mp(Id) }

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum MeA {
    Fermer, Neutral, Favori,
    /// Action pas encore disponible : affiche « Bientôt » sur la ligne (numéro de ligne).
    Bientot(u8),
    Inviter, CopierLien, Modifier, Dupliquer, Lu, Muet, Notifs, CopierId, Profil, FermerMp, QuitterGroupe,
    /// Menu flottant d'un serveur du rail.
    PopupFermer, PopupLu(Id), PopupNotifs(Id), PopupPlus(Id),
}

#[derive(Default)]
pub(crate) struct Menus {
    pub cible: Option<Cible>,
    pub anim: Spring,
    pub sc: Scroll,
    /// Menu flottant d'un serveur : serveur et ordonnée du doigt.
    popup: Option<(Id, f32)>,
    popup_anim: Spring,
    /// Ligne qui affiche « Bientôt » (numéro, secondes restantes).
    bientot: Option<(u8, f32)>,
}

/// Une ligne d'une carte.
struct Ligne { icone: &'static str, label: String, action: MeA, danger: bool, soon: bool }
impl Ligne {
    fn new(icone: &'static str, label: &str, action: MeA) -> Ligne { Ligne { icone, label: label.into(), action, danger: false, soon: false } }
    fn bientot(icone: &'static str, label: &str) -> Ligne { Ligne { icone, label: label.into(), action: MeA::Bientot(0), danger: false, soon: true } }
}

/// Hauteur d'une ligne selon le nombre de lignes de texte (une ligne : 55 dp ; deux lignes : 67 dp, mesuré).
pub(crate) fn hauteur_ligne(texte_h: f32) -> f32 { (texte_h + 28.0).max(LIGNE_H) }

/// Hauteur totale du contenu d'une feuille : en-tête, cartes, écarts, marge basse (hors barre de navigation).
pub(crate) fn hauteur_contenu(cartes: &[f32]) -> f32 {
    ENTETE_H + cartes.iter().sum::<f32>() + ECART * cartes.len().saturating_sub(1) as f32 + MARGE
}

/// Hauteurs visibles : ouverture à 60 % de l'écran, dépliée sous la barre d'état, jamais plus que le contenu.
pub(crate) fn dimensions(contenu: f32, ecran_h: f32, inset_top: f32, inset_bottom: f32) -> Dim {
    let total = contenu + inset_bottom;
    let plein = total.min(ecran_h - inset_top - HAUT_PLEIN);
    Dim { mi: plein.min(ecran_h * PART_MI), plein }
}

impl App {
    pub(crate) fn menus_open(&self) -> bool { self.menus.cible.is_some() || self.menus.popup.is_some() }
    pub(crate) fn menus_actif(&self) -> bool { (self.menus.cible.is_some() && self.menus.anim.target > 0.5) || (self.menus.popup.is_some() && self.menus.popup_anim.target > 0.5) }

    pub(crate) fn menus_step(&mut self, dt: f32) -> bool {
        let mut a = self.menus.anim.step(dt);
        a |= self.menus.popup_anim.step(dt);
        a |= self.menus.sc.step(dt);
        if self.menus.anim.value == 0.0 && self.menus.anim.target == 0.0 { self.menus.cible = None; }
        if self.menus.popup_anim.value == 0.0 && self.menus.popup_anim.target == 0.0 { self.menus.popup = None; }
        if let Some((k, t)) = self.menus.bientot {
            let t = t - dt;
            self.menus.bientot = if t > 0.0 { Some((k, t)) } else { None };
            a = true;
        }
        a
    }
    pub(crate) fn menus_settle(&mut self) {
        for s in [&mut self.menus.anim, &mut self.menus.popup_anim] { s.value = s.target; s.vel = 0.0; }
        if self.menus.anim.target == 0.0 { self.menus.cible = None; }
        if self.menus.popup_anim.target == 0.0 { self.menus.popup = None; }
    }
    pub(crate) fn menus_back(&mut self) -> bool {
        if self.menus.popup.is_some() { self.menus.popup_anim.target = 0.0; return true; }
        if self.menus.cible.is_some() { self.menus.anim.target = 0.0; return true; }
        false
    }

    /// Ouvre le menu d'un salon ou d'un MP (appui long).
    pub(crate) fn menus_ouvrir(&mut self, cible: Cible) {
        self.focus = Focus::None;
        self.menus.cible = Some(cible);
        self.menus.anim.value = 0.0; self.menus.anim.target = 1.0;
        self.menus.sc = Scroll::default();
        self.menus.bientot = None;
        self.tiroir_reinit_pour(Cle::Menu);
    }

    /// Ouvre le petit menu flottant d'un serveur du rail, ancré à l'ordonnée du doigt.
    pub(crate) fn menus_popup(&mut self, g: Id, y: f32) {
        self.focus = Focus::None;
        self.menus.popup = Some((g, y));
        self.menus.popup_anim.value = 0.0; self.menus.popup_anim.target = 1.0;
    }

    pub(crate) fn menus_act(&mut self, a: MeA) {
        let cible = self.menus.cible;
        let ch = cible.map(|c| match c { Cible::Salon(i) | Cible::Mp(i) => i });
        match a {
            MeA::Neutral => {}
            MeA::Fermer => self.menus.anim.target = 0.0,
            MeA::Bientot(k) => { self.menus.bientot = Some((k, 1.6)); }
            MeA::PopupFermer => self.menus.popup_anim.target = 0.0,
            MeA::PopupLu(g) => {
                if let Some(gu) = self.store.guild(g).cloned() {
                    let acks = guild::acks_non_lus(&gu.channels, &self.store.last_read);
                    self.marquer_acks(acks);
                }
                self.menus.popup_anim.target = 0.0;
            }
            MeA::PopupNotifs(g) => { self.menus.popup_anim.value = 0.0; self.menus.popup_anim.target = 0.0; self.menus.popup = None; self.guild_act(guild::GA::OpenRailNotifs(g)); }
            MeA::PopupPlus(g) => { self.menus.popup_anim.value = 0.0; self.menus.popup_anim.target = 0.0; self.menus.popup = None; self.guild_act(guild::GA::OpenRail(g)); }
            MeA::Inviter => {
                if let Some(ch) = ch { self.menus.anim.value = 0.0; self.menus.anim.target = 0.0; self.menus.cible = None; self.ouvrir_invitation(ch, "Context Menu"); }
            }
            MeA::CopierLien => {
                if let Some(ch) = ch {
                    let g = self.store.channel(ch).and_then(|c| c.guild_id).map(|g| g.0.to_string()).unwrap_or_else(|| "@me".into());
                    self.copy_request = Some(format!("{}/channels/{g}/{}", self.cfg.cdn, ch.0));
                }
                self.menus.anim.target = 0.0;
            }
            MeA::Modifier => { if let Some(id) = ch { self.menus.anim.value = 0.0; self.menus.anim.target = 0.0; self.menus.cible = None; self.salons_modifier(id); } }
            MeA::Dupliquer => { if let Some(id) = ch { self.menus.anim.target = 0.0; self.salons_dupliquer(id); } }
            MeA::CopierId => { if let Some(ch) = ch { self.copy_request = Some(ch.0.to_string()); } self.menus.anim.target = 0.0; }
            MeA::Favori => { if let Some(id) = ch { self.basculer_favori(id); } self.menus.anim.target = 0.0; }
            MeA::Lu => {
                if let Some(ch) = ch {
                    if let Some(m) = self.store.channel(ch).and_then(|c| c.last_message_id) { self.marquer_acks(vec![(ch, m)]); }
                }
                self.menus.anim.target = 0.0;
            }
            // sourdine : active -> on la lève (PATCH channel_overrides) ; sinon choix de la durée dans la feuille de notifications
            MeA::Muet => {
                let Some(ch) = ch else { return };
                if self.store.chan_muted(ch) {
                    self.store.set_channel_muted(ch, false, None);
                    let guild = self.store.channel(ch).and_then(|c| c.guild_id);
                    self.cmd(Command::ChannelSettings { guild, channel: ch, mute_secs: Some(0), level: None });
                    self.menus.anim.target = 0.0;
                } else { self.menus_vers_notifs(ch); }
            }
            MeA::Notifs => { if let Some(ch) = ch { self.menus_vers_notifs(ch); } }
            MeA::Profil => {
                let u = ch.and_then(|c| self.store.channel(c)).and_then(|c| c.recipients.first().map(|u| u.id));
                self.menus.anim.value = 0.0; self.menus.anim.target = 0.0; self.menus.cible = None;
                if let Some(u) = u { self.profile_act(profile::PA::Open(u, None)); }
            }
            MeA::FermerMp => {
                if let Some(id) = ch {
                    self.store.remove_dm(id);
                    self.cmd(Command::CloseDm { channel: id });
                    if self.chat == Some(id) { self.close_chat(); }
                }
                self.menus.anim.target = 0.0;
            }
            MeA::QuitterGroupe => { if let Some(id) = ch { self.menus.anim.value = 0.0; self.menus.anim.target = 0.0; self.menus.cible = None; self.req_confirmer_quitter(id); } }
        }
    }

    /// Le menu cède la place à la feuille de notifications du salon (durées de sourdine, niveaux).
    fn menus_vers_notifs(&mut self, ch: Id) {
        self.menus.anim.value = 0.0; self.menus.anim.target = 0.0; self.menus.cible = None;
        self.req_ouvrir_notifs(ch);
    }

    // ------------------------------------------------------------------ contenu

    fn menus_groupes(&self, cible: Cible) -> Vec<Vec<Ligne>> {
        match cible {
            Cible::Salon(id) => {
                let Some(ch) = self.store.channel(id) else { return vec![] };
                let mut g2 = vec![];
                if self.store.can_invite(ch) { g2.push(Ligne::new("GroupPlusIcon", "Inviter", MeA::Inviter)); }
                g2.push(Ligne::bientot("PinIcon", "Épingler le salon en haut"));
                g2.push(Ligne::new("LinkIcon", "Copier le lien", MeA::CopierLien));
                let mut g3 = vec![Ligne::new("EyeIcon", "Marquer comme lu", MeA::Lu)];
                g3.push(Ligne::new("BellSlashIcon", if self.store.chan_muted(id) { "Réactiver le salon" } else { "Rendre le salon muet" }, MeA::Muet));
                g3.push(Ligne::new("BellIcon", "Paramètres de notification", MeA::Notifs));
                let mut g4 = vec![];
                if self.peut_gerer_salons(ch.guild_id) {
                    g4.push(Ligne::new("SettingsIcon", "Modifier le salon", MeA::Modifier));
                    g4.push(Ligne::new("CopyIcon", "Dupliquer le salon", MeA::Dupliquer));
                }
                g4.push(Ligne::new("IdIcon", "Copier l'identifiant du salon", MeA::CopierId));
                vec![vec![self.ligne_favori(id)], g2, g3, g4]
            }
            Cible::Mp(id) => {
                let Some(ch) = self.store.channel(id) else { return vec![] };
                let groupe = ch.kind == ChannelType::GroupDm;
                let g1 = if groupe { vec![Ligne { danger: true, ..Ligne::new("DoorExitIcon", "Quitter le groupe", MeA::QuitterGroupe) }] }
                    else { vec![Ligne::new("UserCircleIcon", "Profil", MeA::Profil), Ligne::new("UserIcon", "Fermer le MP", MeA::FermerMp)] };
                let epingle = self.store.pinned_dms.contains(&id);
                let muet = self.store.chan_muted(id);
                vec![g1, vec![self.ligne_favori(id)],
                    vec![Ligne::bientot("PinIcon", if epingle { "Désépingler" } else { "Épingler" })],
                    vec![Ligne::new("EyeIcon", "Marquer comme lu", MeA::Lu),
                        Ligne::new("BellSlashIcon", if muet { "Réactiver cette conversation" } else { "Rendre cette conversation muette" }, MeA::Muet)],
                    vec![Ligne::new("IdIcon", "Copier l'identifiant du salon", MeA::CopierId)]]
            }
        }
    }

    fn ligne_favori(&self, id: Id) -> Ligne {
        if self.est_favori(id) { Ligne { danger: true, ..Ligne::new("StarIcon", "Retirer des favoris", MeA::Favori) } }
        else { Ligne::new("StarOutlineIcon", "Ajouter aux favoris", MeA::Favori) }
    }

    /// Gérer les salons : propriétaire, administrateur ou MANAGE_CHANNELS sur le serveur.
    pub(crate) fn peut_gerer_salons(&self, g: Option<Id>) -> bool {
        let Some(g) = g else { return false };
        if self.store.guild(g).map(|gu| self.store.me.as_ref().map(|m| m.id == gu.owner_id).unwrap_or(false)).unwrap_or(false) { return true; }
        self.store.permissions_serveur(g).map(|p| p & ((1 << 3) | (1 << 4)) != 0).unwrap_or(false)
    }

    // ------------------------------------------------------------------ dessin

    pub(crate) fn draw_menus(&mut self, c: &Canvas) {
        if self.menus.popup.is_some() { self.draw_menus_popup(c); }
        if self.menus.cible.is_some() { self.draw_menus_feuille(c); }
    }

    fn draw_menus_feuille(&mut self, c: &Canvas) {
        let Some(cible) = self.menus.cible else { return };
        let groupes = self.menus_groupes(cible);
        if groupes.is_empty() { self.menus.cible = None; return; }
        let (w, h) = (self.w, self.h);
        let lw = w - 2.0 * MARGE - 55.0 - MARGE;
        // mise en page : paragraphes mesurés (une étiquette peut passer sur deux lignes)
        let mut paras = vec![];
        let mut cartes = vec![];
        for g in &groupes {
            let mut tot = 0.0;
            let mut ps = vec![];
            for l in g {
                let p = text::simple(&self.text, &l.label, self.st(17.0, 500, "text-strong"), lw, Some(2), TextAlign::Left);
                let lh = hauteur_ligne(p.height());
                tot += lh; ps.push((p, lh));
            }
            cartes.push(tot); paras.push(ps);
        }
        let contenu = hauteur_contenu(&cartes);
        let dim = dimensions(contenu, h, self.inset_top, self.inset_bottom);
        let defil_max = (contenu + self.inset_bottom - dim.plein).max(0.0);
        self.menus.sc.max = defil_max;
        let p = self.menus.anim.value;
        let top = self.tiroir_cadre(c, Cle::Menu, p, dim, defil_max, Action::Menus(MeA::Fermer), Action::Menus(MeA::Neutral), self.theme.c("background-surface-high"), 24.0);
        c.save();
        c.clip_rect(Rect::from_ltrb(0.0, top + 26.0, w, h), None, true);
        let dec = -self.menus.sc.offset;
        // en-tête : icône du serveur ou avatar, puis le titre
        let ir = Rect::from_xywh(MARGE, top + 28.0 + dec, 47.0, 47.0);
        let titre = match cible {
            Cible::Salon(id) => {
                let ch = self.store.channel(id).cloned();
                if let Some(g) = ch.as_ref().and_then(|c| c.guild_id).and_then(|g| self.store.guild(g)).cloned() { self.guild_icon_small(c, &g, ir); }
                format!("#{}", ch.and_then(|c| c.name).unwrap_or_default())
            }
            Cible::Mp(id) => {
                let ch = self.store.channel(id).cloned();
                let u = ch.as_ref().and_then(|c| c.recipients.first()).cloned();
                match (&ch, &u) {
                    (Some(ch), Some(u)) if ch.kind != ChannelType::GroupDm => { self.avatar(c, u, ir.left, ir.top, 47.0, false); format!("@{}", u.username) }
                    (Some(ch), _) => {
                        ui::circle(c, ir.center_x(), ir.center_y(), 23.5, self.theme.c("background-mod-strong"));
                        self.icons.draw(c, "GroupIcon", ir.left + 11.0, ir.top + 11.0, 25.0, self.theme.c("icon-default"));
                        Self::dm_titre(ch)
                    }
                    _ => String::new(),
                }
            }
        };
        ui::label_vc(c, &self.text, &titre, MARGE + 47.0 + 13.0, ir.top, 47.0, self.st(19.0, 700, "text-strong"), w - MARGE * 2.0 - 60.0);
        // cartes
        let mut y = top + ENTETE_H + dec;
        let mut num: u8 = 0;
        let bientot = self.menus.bientot;
        for (g, ps) in groupes.into_iter().zip(paras) {
            let hc: f32 = ps.iter().map(|(_, lh)| *lh).sum();
            let gr = Rect::from_xywh(MARGE, y, w - 2.0 * MARGE, hc);
            ui::rrect(c, gr, 16.0, self.theme.c("background-mod-subtle"));
            let mut ry = y;
            for (i, (l, (para, lh))) in g.into_iter().zip(ps).enumerate() {
                num += 1;
                let rr = Rect::from_xywh(gr.left, ry, gr.width(), lh);
                if i > 0 { ui::fill(c, Rect::from_xywh(rr.left + 55.0, rr.top, rr.width() - 55.0, 1.0), self.theme.c("background-mod-strong")); }
                let (col, tcol) = if l.danger { (self.theme.c("text-feedback-critical"), self.theme.c("text-feedback-critical")) } else { (self.theme.c("icon-default"), self.theme.c("text-strong")) };
                let al = if l.soon { 0.55 } else { 1.0 };
                self.icons.draw(c, l.icone, rr.left + 16.0, rr.center_y() - 12.0, 24.0, ui::alpha(col, al));
                let _ = tcol;
                let para = if l.danger || l.soon {
                    text::simple(&self.text, &l.label, Style::new(17.0, 500, ui::alpha(if l.danger { self.theme.c("text-feedback-critical") } else { self.theme.c("text-strong") }, al)), lw, Some(2), TextAlign::Left)
                } else { para };
                para.paint(c, skia_safe::Point::new(rr.left + 55.0, rr.top + (lh - para.height()) / 2.0));
                if l.soon && bientot.map(|b| b.0 == num).unwrap_or(false) {
                    ui::label_vc(c, &self.text, "Bientôt", rr.right - 80.0, rr.top, lh, self.st(13.0, 600, "text-muted"), 70.0);
                }
                let a = if l.soon { MeA::Bientot(num) } else { l.action };
                self.hits.push((rr, Action::Menus(a)));
                ry += lh;
            }
            y += hc + ECART;
        }
        c.restore();
    }

    /// Titre d'un MP : nom du groupe ou liste des participants.
    fn dm_titre(ch: &Channel) -> String {
        ch.name.clone().unwrap_or_else(|| ch.recipients.iter().map(|u| u.display_name()).collect::<Vec<_>>().join(", "))
    }

    /// Petit menu flottant d'un serveur du rail (pas une feuille) : titre, séparateur, trois actions.
    fn draw_menus_popup(&mut self, c: &Canvas) {
        let Some((gid, ydoigt)) = self.menus.popup else { return };
        let Some(g) = self.store.guild(gid).cloned() else { self.menus.popup = None; return };
        let (w, h) = (self.w, self.h);
        let p = self.menus.popup_anim.value.clamp(0.0, 1.0);
        self.hits.clear();
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb((p * 130.0) as u8, 0, 0, 0));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Menus(MeA::PopupFermer)));
        let left = 12.0;
        let pw = w - 12.0 - left;
        let tp = text::simple(&self.text, &g.name, self.st(18.0, 600, "text-strong"), pw - 40.0, Some(2), TextAlign::Left);
        let th = tp.height() + 28.0;
        const SEP: f32 = 4.0;
        const RH: f32 = 46.5;
        let ph = th + SEP + 3.0 * RH;
        // le dock est en bas : le menu s'ouvre au-dessus du doigt
        let top = (ydoigt - ph - 40.0).clamp(self.inset_top + 8.0, (h - self.inset_bottom - ph - 8.0).max(self.inset_top + 8.0));
        let r = Rect::from_xywh(left, top, pw, ph);
        c.save();
        // apparition : léger zoom depuis le coin du côté de l'icône
        let s = 0.92 + 0.08 * p;
        c.translate((left, top + 20.0)); c.scale((s, s)); c.translate((-left, -(top + 20.0)));
        ui::shadow(c, r, 18.0, Color::from_argb((p * 110.0) as u8, 0, 0, 0), 30.0, 10.0);
        ui::rrect(c, r, 18.0, self.theme.c("ig-surface"));
        ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), 18.0, 1.0, self.theme.c("ig-line"));
        c.save();
        c.clip_rrect(skia_safe::RRect::new_rect_xy(r, 18.0, 18.0), None, true);
        tp.paint(c, skia_safe::Point::new(r.left + 20.0, r.top + 14.0));
        ui::fill(c, Rect::from_xywh(r.left, r.top + th, pw, SEP), self.theme.c("background-mod-strong"));
        // fond de la carte (neutre) AVANT les lignes : la dernière zone ajoutée l'emporte
        self.hits.push((r, Action::Menus(MeA::Neutral)));
        let rows: [(&str, &str, MeA); 3] = [("EnvelopeIcon", "Marquer comme lu", MeA::PopupLu(gid)), ("BellIcon", "Notifications", MeA::PopupNotifs(gid)), ("SettingsIcon", "Plus d'options", MeA::PopupPlus(gid))];
        for (i, (ic, label, a)) in rows.into_iter().enumerate() {
            let rr = Rect::from_xywh(r.left, r.top + th + SEP + i as f32 * RH, pw, RH);
            if i > 0 { ui::fill(c, Rect::from_xywh(rr.left, rr.top, pw, 1.0), self.theme.c("background-mod-strong")); }
            self.icons.draw(c, ic, rr.left + 16.0, rr.center_y() - 11.0, 22.0, self.theme.c("icon-default"));
            ui::label_vc(c, &self.text, label, rr.left + 48.0, rr.top, RH, self.st(18.0, 500, "text-strong"), pw - 60.0);
            self.hits.push((rr, Action::Menus(a)));
        }
        c.restore();
        c.restore();
    }

    // ------------------------------------------------------------------ captures

    /// Étapes de capture : « menu:salon[:<n>] », « menu:mp[:<n>] », « menu:serveur[:<n>] », « menu:plein », « menu:mi »,
    /// « menu:geste:x1,y1,x2,y2[:garde] » (glisser sans attente ; `garde` : le doigt reste posé).
    pub fn menus_test_step(&mut self, s: &str) -> bool {
        let Some(reste) = s.strip_prefix("menu:") else { return false };
        let mut it = reste.split(':');
        let genre = it.next().unwrap_or("");
        let n: usize = it.next().and_then(|v| v.parse().ok()).unwrap_or(0);
        match genre {
            "salon" => {
                let g = self.store.guilds.first().cloned();
                let mut v: Vec<Id> = g.map(|g| { let mut l: Vec<_> = g.channels.iter().filter(|c| c.kind == ChannelType::GuildText).cloned().collect(); l.sort_by_key(|c| (c.parent_id, c.position)); l.into_iter().map(|c| c.id).collect() }).unwrap_or_default();
                if let Some(id) = (n < v.len()).then(|| v.remove(n)) { self.menus_ouvrir(Cible::Salon(id)); self.menus.anim.value = 1.0; }
            }
            "mp" => { if let Some(id) = self.store.dms.get(n).map(|c| c.id) { self.menus_ouvrir(Cible::Mp(id)); self.menus.anim.value = 1.0; } }
            "serveur" => {
                if let Some(g) = self.store.guilds.get(n).map(|g| g.id) { self.menus_popup(g, self.inset_top + 8.0 + 56.0 + 10.0 + n as f32 * 56.0 + 24.0); self.menus.popup_anim.value = 1.0; }
            }
            "plein" => { self.tir.proprio = Some(Cle::Menu); self.tir.ext = Spring::new(1.0); self.tir.decal = Spring::new(0.0); }
            "mi" => { self.tir.proprio = Some(Cle::Menu); self.tir.ext = Spring::new(0.0); self.tir.decal = Spring::new(0.0); }
            "defil" => { self.menus.sc.offset = n as f32; self.menus.sc.clamp(); }
            _ => return false,
        }
        true
    }
}
