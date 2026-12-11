//! Demandes de messages (MP en attente, `is_message_request`) et réglages de notification par salon.
//! Liste « Demandes de messages » en tête des MP, barre Accepter / Ignorer sous la conversation,
//! feuille « Notifications » ouverte par un appui long sur un salon (PATCH channel_overrides).
use super::*;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum RA {
    OpenList, CloseList, Accept(Id), Reject(Id), Neutral,
    /// Feuille de notifications d'un salon.
    Close, Mute(i64), Level(u8),
    /// « Inviter » (menu d'un salon de serveur) : feuille de création de lien.
    Invite,
    /// Menu d'un MP (appui long) : marquer lu, notifications, fermer, quitter (confirmation).
    DmRead, DmNotifs, DmClose, DmAskLeave, DmLeave,
}

pub(crate) struct ReqUi {
    list_open: bool,
    list_anim: Spring,
    pub scroll: Scroll,
    /// Feuille de notifications : salon concerné.
    notif: Option<Id>,
    pub(crate) anim: Spring,
    /// Menu d'un MP : conversation concernée, et confirmation « Quitter le groupe » en cours.
    dm_menu: Option<Id>,
    dm_confirm: bool,
    dm_anim: Spring,
    /// Lignes de salons et de MP de la dernière image (appui long).
    pub chan_hits: super::zones::Zones<Id>,
    pub dm_hits: super::zones::Zones<Id>,
}
impl Default for ReqUi {
    fn default() -> Self {
        ReqUi { list_open: false, list_anim: Spring::new(0.0), scroll: Scroll::default(), notif: None, anim: Spring::new(0.0), dm_menu: None, dm_confirm: false, dm_anim: Spring::new(0.0), chan_hits: Default::default(), dm_hits: Default::default() }
    }
}

const ROW: f32 = 52.0;

impl App {
    pub(crate) fn req_list_visible(&self) -> bool { self.req.list_open || self.req.list_anim.value > 0.0 }
    pub(crate) fn req_list_active(&self) -> bool { self.req.list_open && self.req.list_anim.target > 0.5 }
    /// Ferme sans animation la feuille de notifications d'un salon (une autre feuille prend le relais).
    pub(crate) fn fermer_feuille_salon_req(&mut self) { self.req.notif = None; self.req.anim.value = 0.0; self.req.anim.target = 0.0; }
    /// Feuille de notifications d'un salon ou d'un MP (ouverte depuis le menu contextuel).
    pub(crate) fn req_ouvrir_notifs(&mut self, ch: Id) {
        self.focus = Focus::None;
        self.req.notif = Some(ch);
        self.req.anim.value = 0.0; self.req.anim.target = 1.0;
        self.tiroir_reinit_pour(super::tiroir::Cle::NotifsSalon);
    }
    /// Confirmation « Quitter le groupe » d'un MP de groupe (ouverte depuis le menu contextuel).
    pub(crate) fn req_confirmer_quitter(&mut self, ch: Id) {
        self.req.dm_menu = Some(ch); self.req.dm_confirm = true;
        self.req.dm_anim.value = 1.0; self.req.dm_anim.target = 1.0;
    }
    pub(crate) fn req_sheet_open(&self) -> bool { self.req.notif.is_some() || self.req.dm_menu.is_some() }

    pub(crate) fn req_step(&mut self, dt: f32) -> bool {
        let mut a = self.req.list_anim.step(dt);
        a |= self.req.anim.step(dt);
        a |= self.req.scroll.step(dt);
        a |= self.req.dm_anim.step(dt);
        if self.req.dm_anim.value == 0.0 && self.req.dm_anim.target == 0.0 { self.req.dm_menu = None; self.req.dm_confirm = false; }
        if self.req.list_anim.value == 0.0 && self.req.list_anim.target == 0.0 { self.req.list_open = false; }
        if self.req.anim.value == 0.0 && self.req.anim.target == 0.0 { self.req.notif = None; }
        // appui long sur un salon de la liste
        let held = self.ptr.as_ref().filter(|p| !p.moved && !self.ux.long_fired && p.target == ScrollTarget::Channels).map(|p| (p.sx, p.sy, p.t.elapsed().as_millis()));
        if let Some((x, y, ms)) = held {
            if self.req.notif.is_none() && !self.ux_open() && !self.menus_open() {
                if ms >= 420 {
                    if let Some(&(_, ch)) = self.req.chan_hits.trouver(x, y) {
                        self.ux.long_fired = true;
                        self.sc_channels.dragging = false;
                        self.menus_ouvrir(super::menus::Cible::Salon(ch));
                        a = true;
                    }
                } else { a = true; }
            }
        }
        self.req.chan_hits.clear();
        // appui long sur un MP de la liste
        let held = self.ptr.as_ref().filter(|p| !p.moved && !self.ux.long_fired && p.target == ScrollTarget::Dms).map(|p| (p.sx, p.sy, p.t.elapsed().as_millis()));
        if let Some((x, y, ms)) = held {
            if self.req.notif.is_none() && self.req.dm_menu.is_none() && !self.ux_open() && !self.menus_open() {
                if ms >= 420 {
                    if let Some(&(_, ch)) = self.req.dm_hits.trouver(x, y) {
                        self.ux.long_fired = true;
                        self.sc_dms.dragging = false;
                        self.menus_ouvrir(super::menus::Cible::Mp(ch));
                        a = true;
                    }
                } else { a = true; }
            }
        }
        self.req.dm_hits.clear();
        a
    }
    pub(crate) fn req_settle(&mut self) {
        for s in [&mut self.req.list_anim, &mut self.req.anim, &mut self.req.dm_anim] { s.value = s.target; s.vel = 0.0; }
        if self.req.dm_anim.target == 0.0 { self.req.dm_menu = None; self.req.dm_confirm = false; }
        if self.req.anim.target == 0.0 { self.req.notif = None; }
        if self.req.list_anim.target == 0.0 { self.req.list_open = false; }
    }
    /// Retour : feuille de notifications d'abord.
    pub(crate) fn req_back_sheet(&mut self) -> bool {
        if self.req.notif.is_some() { self.req.anim.target = 0.0; return true; }
        if self.req.dm_menu.is_some() { if self.req.dm_confirm { self.req.dm_confirm = false; } else { self.req.dm_anim.target = 0.0; } return true; }
        false
    }
    /// Retour : écran des demandes (une fois le chat fermé).
    pub(crate) fn req_back_list(&mut self) -> bool {
        if self.req_list_active() { self.req.list_anim.target = 0.0; return true; }
        false
    }

    pub(crate) fn req_act(&mut self, a: RA) {
        match a {
            RA::Neutral => {}
            RA::OpenList => {
                self.req.list_open = true; self.req.list_anim.value = 0.0; self.req.list_anim.target = 1.0;
                self.req.scroll = Scroll::default();
            }
            RA::CloseList => self.req.list_anim.target = 0.0,
            RA::Accept(id) => {
                self.store.accept_request(id);
                self.cmd(Command::AcceptRequest { channel: id });
            }
            RA::Reject(id) => {
                self.store.remove_dm(id);
                self.cmd(Command::RejectRequest { channel: id });
                if self.chat == Some(id) { self.close_chat(); }
            }
            RA::Invite => { if let Some(ch) = self.req.notif { self.ouvrir_invitation(ch, "Context Menu"); } }
            RA::Close => { self.req.anim.target = 0.0; self.req.dm_anim.target = 0.0; }
            RA::DmRead => {
                if let Some(id) = self.req.dm_menu {
                    if let Some(m) = self.store.channel(id).and_then(|c| c.last_message_id) {
                        self.store.last_read.insert(id, m); self.store.mentions.insert(id, 0); self.store.version += 1;
                        self.cmd(Command::Ack { channel: id, message: m });
                    }
                }
                self.req.dm_anim.target = 0.0;
            }
            RA::DmNotifs => {
                if let Some(id) = self.req.dm_menu.take() {
                    self.req.dm_anim.value = 0.0; self.req.dm_anim.target = 0.0;
                    self.req.notif = Some(id); self.req.anim.value = 0.0; self.req.anim.target = 1.0;
                }
            }
            RA::DmAskLeave => self.req.dm_confirm = true,
            RA::DmClose | RA::DmLeave => {
                if let Some(id) = self.req.dm_menu {
                    self.store.remove_dm(id);
                    self.cmd(Command::CloseDm { channel: id });
                    if self.chat == Some(id) { self.close_chat(); }
                }
                self.req.dm_anim.target = 0.0;
            }
            RA::Mute(secs) => {
                let Some(ch) = self.req.notif else { return };
                let until = if secs > 0 { Some(time::now_ms() + secs * 1000) } else { None };
                self.store.set_channel_muted(ch, secs != 0, until);
                let guild = self.store.channel(ch).and_then(|c| c.guild_id);
                self.cmd(Command::ChannelSettings { guild, channel: ch, mute_secs: Some(secs), level: None });
                self.req.anim.target = 0.0;
            }
            RA::Level(l) => {
                let Some(ch) = self.req.notif else { return };
                self.store.set_channel_level(ch, l);
                let guild = self.store.channel(ch).and_then(|c| c.guild_id);
                self.cmd(Command::ChannelSettings { guild, channel: ch, mute_secs: None, level: Some(l) });
            }
        }
    }

    // ------------------------------------------------------------------ dessin

    /// Écran listant les demandes.
    pub(crate) fn draw_requests_list(&mut self, c: &Canvas) {
        if !self.req_list_visible() { return; }
        let (w, h) = (self.w, self.h);
        let p = self.req.list_anim.value;
        let reqs: Vec<Channel> = self.store.message_requests().into_iter().cloned().collect();
        if reqs.is_empty() && self.req.list_anim.target > 0.5 { self.req.list_anim.target = 0.0; }
        self.hits.clear();
        c.save();
        c.translate((w * (1.0 - p), 0.0));
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), self.theme.c("background-base-lower"));
        let top = self.inset_top;
        self.icons.draw(c, "ArrowLargeLeftIcon", 16.0, top + 16.0, 24.0, self.theme.c("icon-default"));
        self.hits.push((Rect::from_xywh(0.0, top, 56.0, 56.0), Action::Req(RA::CloseList)));
        ui::label_vc(c, &self.text, "Demandes de messages", 56.0, top, 56.0, self.st(18.0, 700, "text-strong"), w - 72.0);
        let list_top = top + 56.0;
        let bottom = h - self.inset_bottom;
        let need: Vec<Id> = reqs.iter().filter(|d| !self.store.previews.contains_key(&d.id) && !self.preview_req.contains(&d.id)).map(|d| d.id).take(20).collect();
        for id in need { self.preview_req.insert(id); self.cmd(Command::FetchLastMessage { channel: id }); }
        c.save();
        c.clip_rect(Rect::from_xywh(0.0, list_top, w, bottom - list_top), None, true);
        let mut y = list_top + 8.0 - self.req.scroll.offset;
        let start = y;
        for dm in &reqs {
            if y + 64.0 > list_top && y < bottom {
                if let Some(u) = dm.recipients.first().cloned() {
                    self.avatar(c, &u, 16.0, y + 10.0, 44.0, false);
                    let mut nx = 72.0;
                    let nw = ui::label(c, &self.text, u.display_name(), nx, y + 10.0, self.st(16.0, 600, "text-strong"), w - 72.0 - 90.0);
                    nx += nw + 8.0;
                    if dm.is_spam {
                        let r = Rect::from_xywh(nx, y + 11.0, 44.0, 18.0);
                        ui::rrect(c, r, 5.0, self.theme.c("text-feedback-critical"));
                        ui::label_centered(c, &self.text, "Spam", r, Style::new(11.0, 700, Color::WHITE), Some(1));
                    }
                }
                let prev = self.store.previews.get(&dm.id).map(|m| self.plain_preview(&m.content)).unwrap_or_default();
                if !prev.is_empty() { ui::label(c, &self.text, &prev, 72.0, y + 34.0, self.st(14.0, 400, "text-muted"), w - 72.0 - 16.0); }
                if let Some(lm) = dm.last_message_id {
                    let s = self.clock.short_ago(lm.timestamp_ms() as i64);
                    let (tw, _) = ui::measure(&self.text, &s, self.st(12.0, 500, "text-muted"));
                    ui::label(c, &self.text, &s, w - 16.0 - tw, y + 12.0, self.st(12.0, 500, "text-muted"), 80.0);
                }
                self.hits.push((Rect::from_xywh(0.0, y, w, 64.0), Action::OpenChannel(dm.id)));
            }
            y += 68.0;
        }
        c.restore();
        self.req.scroll.max = (y - start + 16.0 - (bottom - list_top)).max(0.0);
        c.restore();
    }

    /// Barre Ignorer / Accepter à la place de la zone de saisie d'une demande.
    pub(crate) fn draw_request_bar(&mut self, c: &Canvas, chid: Id) {
        let Some(ch) = self.store.channel(chid) else { return };
        if !ch.is_message_request { return; }
        let (w, h) = (self.w, self.h);
        let bottom = h - self.inset_bottom;
        let top = bottom - 8.0 - 56.9 - 8.0;
        let area = Rect::from_xywh(0.0, top, w, h - top);
        ui::fill(c, area, self.theme.c("chat-background"));
        ui::fill(c, Rect::from_xywh(0.0, top, w, 0.9), Color::from_argb(36, 255, 255, 255));
        self.hits.push((area, Action::Req(RA::Neutral)));
        let bw = (w - 32.0 - 12.0) / 2.0;
        let (by, bh) = (top + 14.0, 44.0);
        let r1 = Rect::from_xywh(16.0, by, bw, bh);
        ui::rrect(c, r1, 22.0, self.theme.c("control-secondary-background-default"));
        ui::label_centered(c, &self.text, "Ignorer", r1, Style::new(16.0, 600, self.theme.c("control-secondary-text-default")), Some(1));
        self.hits.push((r1, Action::Req(RA::Reject(chid))));
        let r2 = Rect::from_xywh(16.0 + bw + 12.0, by, bw, bh);
        ui::rrect(c, r2, 22.0, self.theme.c("control-primary-background-default"));
        ui::label_centered(c, &self.text, "Accepter", r2, Style::new(16.0, 600, self.theme.c("control-primary-text-default")), Some(1));
        self.hits.push((r2, Action::Req(RA::Accept(chid))));
    }

    fn req_rows(&mut self, c: &Canvas, y: f32, rows: Vec<(String, RA, Option<bool>)>) -> f32 {
        let w = self.w;
        let gr = Rect::from_xywh(16.0, y, w - 32.0, rows.len() as f32 * ROW);
        ui::rrect(c, gr, 16.0, self.theme.c("background-mod-subtle"));
        for (i, (label, a, check)) in rows.into_iter().enumerate() {
            let rr = Rect::from_xywh(gr.left, y + i as f32 * ROW, gr.width(), ROW);
            if i > 0 { ui::fill(c, Rect::from_xywh(rr.left + 16.0, rr.top, rr.width() - 32.0, 0.6), self.theme.c("background-mod-subtle")); }
            ui::label_vc(c, &self.text, &label, rr.left + 16.0, rr.top, ROW, self.st(16.0, 500, "text-strong"), rr.width() - 64.0);
            if let Some(on) = check {
                let (cx, cy) = (rr.right - 28.0, rr.top + ROW / 2.0);
                if on { ui::circle(c, cx, cy, 11.0, self.theme.c("background-brand")); ui::circle(c, cx, cy, 4.5, Color::WHITE); }
                else { ui::circle(c, cx, cy, 11.0, self.theme.c("interactive-text-default")); ui::circle(c, cx, cy, 9.0, self.theme.c("background-surface-high")); }
            }
            self.hits.push((rr, Action::Req(a)));
        }
        gr.bottom + 12.0
    }

    /// Feuille « Notifications » d'un salon.
    pub(crate) fn draw_channel_notifs(&mut self, c: &Canvas) {
        let Some(chid) = self.req.notif else { return };
        let Some(ch) = self.store.channel(chid).cloned() else { self.req.notif = None; return };
        let w = self.w;
        let p = self.req.anim.value;
        let muted = self.store.chan_muted(chid);
        let level = self.store.channel_level(chid);
        let is_dm = ch.guild_id.is_none();
        let n_mute = if muted { 1.0 + self.store.channel_mute_end(chid).is_some() as u8 as f32 } else { 5.0 };
        let n_lvl = if is_dm { 3.0 } else { 4.0 };
        let inviter = self.store.can_invite(&ch);
        let content = 24.0 + 28.0 + 20.0 + 12.0 + if inviter { ROW + 12.0 } else { 0.0 } + (n_mute * ROW + 12.0) + (n_lvl * ROW + 12.0) + 8.0;
        let top = self.tiroir_cadre(c, super::tiroir::Cle::NotifsSalon, p, super::tiroir::Dim::fixe(content + self.inset_bottom), 0.0, Action::Req(RA::Close), Action::Req(RA::Neutral), self.theme.c("background-surface-high"), 24.0);
        let sub = if is_dm { Self::dm_title(&ch) } else { format!("#{}", ch.name.as_deref().unwrap_or("")) };
        let mut y = top + 24.0;
        ui::label_centered(c, &self.text, "Notifications", Rect::from_xywh(16.0, y, w - 32.0, 28.0), self.st(18.0, 700, "text-strong"), Some(1));
        y += 28.0;
        ui::label_centered(c, &self.text, &sub, Rect::from_xywh(16.0, y, w - 32.0, 20.0), self.st(14.0, 500, "text-muted"), Some(1));
        y += 20.0 + 12.0;
        if inviter { y = self.req_rows(c, y, vec![("Inviter".to_string(), RA::Invite, None)]); }
        let mute_rows: Vec<(String, RA, Option<bool>)> = if muted {
            let mut v = vec![];
            if let Some(t) = self.store.channel_mute_end(chid) { v.push((format!("Sourdine jusqu'à {}", self.clock.hm(t)), RA::Neutral, None)); }
            v.push(("Réactiver".to_string(), RA::Mute(0), None));
            v
        } else {
            vec![("Sourdine 15 minutes".into(), RA::Mute(900), None), ("Sourdine 1 heure".into(), RA::Mute(3600), None),
                 ("Sourdine 8 heures".into(), RA::Mute(28800), None), ("Sourdine 24 heures".into(), RA::Mute(86400), None),
                 ("Sourdine jusqu'à réactivation".into(), RA::Mute(-1), None)]
        };
        y = self.req_rows(c, y, mute_rows);
        let mut rows = vec![];
        if !is_dm { rows.push(("Réglage du serveur".to_string(), RA::Level(3), Some(level == 3))); }
        rows.push(("Tous les messages".into(), RA::Level(0), Some(level == 0 || (is_dm && level == 3))));
        rows.push(("Seulement les @mentions".into(), RA::Level(1), Some(level == 1)));
        rows.push(("Rien".into(), RA::Level(2), Some(level == 2)));
        self.req_rows(c, y, rows);
    }

    fn dm_title(ch: &Channel) -> String {
        match ch.kind {
            ChannelType::GroupDm => ch.name.clone().unwrap_or_else(|| ch.recipients.iter().map(|u| u.display_name()).collect::<Vec<_>>().join(", ")),
            _ => ch.recipients.first().map(|u| u.display_name().to_string()).unwrap_or_default(),
        }
    }

    /// Feuille d'un MP (appui long) et confirmation « Quitter le groupe ».
    pub(crate) fn draw_dm_menu(&mut self, c: &Canvas) {
        let Some(id) = self.req.dm_menu else { return };
        let Some(ch) = self.store.channel(id).cloned() else { self.req.dm_menu = None; return };
        let (w, h) = (self.w, self.h);
        let p = self.req.dm_anim.value;
        let title = Self::dm_title(&ch);
        self.hits.clear();
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb((p.clamp(0.0, 1.0) * 140.0) as u8, 0, 0, 0));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Req(RA::Close)));
        if self.req.dm_confirm {
            let cw = (w - 32.0).min(400.0);
            let msg = format!("Tu vas quitter {title}. Tu ne recevras plus ses messages.");
            let body = text::simple(&self.text, &msg, self.st(16.0, 400, "text-default"), cw - 48.0, Some(4), TextAlign::Center);
            let chh = 24.0 + 28.0 + 12.0 + body.height() + 24.0 + 44.0 + 12.0 + 44.0 + 20.0;
            let r = Rect::from_xywh((w - cw) / 2.0, (h - chh) / 2.0, cw, chh);
            ui::rrect(c, r, 20.0, self.theme.c("background-surface-higher"));
            self.hits.push((r, Action::Req(RA::Neutral)));
            ui::label_centered(c, &self.text, "Quitter le groupe", Rect::from_xywh(r.left + 16.0, r.top + 24.0, cw - 32.0, 28.0), self.st(19.0, 700, "text-strong"), Some(1));
            body.paint(c, skia_safe::Point::new(r.left + 24.0, r.top + 64.0));
            let by = r.top + 64.0 + body.height() + 24.0;
            let b1 = Rect::from_xywh(r.left + 20.0, by, cw - 40.0, 44.0);
            ui::rrect(c, b1, 22.0, self.theme.c("control-critical-primary-background-default"));
            ui::label_centered(c, &self.text, "Quitter", b1, Style::new(16.0, 600, self.theme.c("control-critical-primary-text-default")), Some(1));
            self.hits.push((b1, Action::Req(RA::DmLeave)));
            let b2 = Rect::from_xywh(r.left + 20.0, by + 56.0, cw - 40.0, 44.0);
            ui::rrect(c, b2, 22.0, self.theme.c("control-secondary-background-default"));
            ui::label_centered(c, &self.text, "Annuler", b2, Style::new(16.0, 600, self.theme.c("control-secondary-text-default")), Some(1));
            self.hits.push((b2, Action::Req(RA::Close)));
            return;
        }
    }
}
