//! Non-lus et mentions : pilules et pastilles du rail, liste des salons et des MP ; dans le chat,
//! séparateur « NOUVEAUX MESSAGES » et bandeau « X nouveaux messages depuis HH:MM ».
//! Les calculs (non lu, mentions, sourdine) sont dans phx_core::store.
use super::*;

/// Actions des non-lus (enveloppées dans `Action::Unread`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum UA { MarkRead(Id), Jump(Id) }

#[derive(Default)]
pub(crate) struct Unread {
    /// Dernier message lu au moment de l'ouverture du salon (l'accusé automatique change aussitôt `last_read`).
    marker: HashMap<Id, Id>,
    /// Distance (dp) entre le bas de la liste et le séparateur, mesurée au dernier dessin.
    divider_from_bottom: Option<f32>,
    /// Séparateur au-dessus de la zone visible (ou pas encore chargé) : bandeau affiché.
    above: bool,
}

const PILL_W: f32 = 8.0;

impl App {
    /// À l'ouverture d'un salon : mémorise la position du dernier message lu s'il y a des non-lus.
    pub(crate) fn unread_on_open(&mut self, ch: Id) {
        let unread = self.store.channel(ch).map(|c| self.store.unread(c)).unwrap_or(false);
        match self.store.last_read.get(&ch).copied() {
            Some(r) if unread => { self.unread.marker.insert(ch, r); }
            _ => { self.unread.marker.remove(&ch); }
        }
        self.unread.divider_from_bottom = None;
        self.unread.above = false;
    }

    pub(crate) fn unread_act(&mut self, a: UA) {
        match a {
            UA::MarkRead(ch) => {
                self.unread.marker.remove(&ch);
                let last = self.store.channel(ch).and_then(|c| c.last_message_id);
                if let Some(m) = last {
                    if !self.cfg.read_only && self.store.last_read.get(&ch).map(|r| *r < m).unwrap_or(true) { self.cmd(Command::Ack { channel: ch, message: m }); }
                    self.store.last_read.insert(ch, m);
                }
                self.store.mentions.insert(ch, 0);
            }
            UA::Jump(_) => {
                if let Some(d) = self.unread.divider_from_bottom {
                    self.sc_chat.offset = (d - 120.0).clamp(0.0, self.sc_chat.max.max(0.0)); self.sc_chat.vel = 0.0;
                } else {
                    // séparateur pas encore chargé : on remonte, le chargement suit
                    self.sc_chat.offset = self.sc_chat.max; self.sc_chat.vel = 0.0;
                }
            }
        }
    }

    /// Pilule blanche à gauche du rail : haute si sélectionné, petite si non lu.
    pub(crate) fn rail_unread_pill(&self, c: &Canvas, btn_y: f32, btn: f32, selected: bool, unread: bool) {
        let ph = if selected { 40.0 } else if unread { 8.0 } else { return };
        ui::rrect(c, Rect::from_xywh(-PILL_W / 2.0, btn_y + (btn - ph) / 2.0, PILL_W, ph), PILL_W / 2.0, self.theme.c("text-strong"));
    }

    /// Serveur du rail : pilule (non lu / sélection) et pastille de mentions en bas à droite.
    pub(crate) fn rail_guild_unread(&self, c: &Canvas, gid: Id, x: f32, y: f32, btn: f32, selected: bool) {
        self.rail_unread_pill(c, y, btn, selected, self.store.guild_unread(gid));
        let n = self.store.guild_mentions(gid);
        if n > 0 { self.badge(c, x + btn - 8.7, y + btn - 9.3, n, self.theme.c("background-base-lowest")); }
    }

    /// Icône Messages : total des mentions des MP.
    pub(crate) fn rail_dm_badge(&self, c: &Canvas, x: f32, y: f32, btn: f32) {
        let n = self.store.dm_mentions();
        if n > 0 { self.badge(c, x + btn - 8.7, y + btn - 9.3, n, self.theme.c("background-base-lowest")); }
    }

    /// Ligne de salon : pilule à gauche, pastille de mentions à droite. Renvoie (non lu, largeur réservée à droite).
    pub(crate) fn channel_row_unread(&self, c: &Canvas, ch: &Channel, r: Rect, list_left: f32) -> (bool, f32) {
        let muted = self.store.channel_muted(ch);
        let unread = !muted && self.store.channel_unread(ch.id);
        if unread {
            let ph = 8.0;
            ui::rrect(c, Rect::from_xywh(list_left - PILL_W / 2.0, r.top + (r.height() - ph) / 2.0, PILL_W, ph), PILL_W / 2.0, self.theme.c("text-strong"));
        }
        let n = self.store.channel_mentions(ch.id);
        if n > 0 {
            let w = self.badge_w(n);
            self.badge(c, r.right - 8.0 - w / 2.0, r.top + r.height() / 2.0, n, Color::TRANSPARENT);
            return (unread, w + 12.0);
        }
        (unread, 0.0)
    }

    /// MP : pastille de mentions sur la ligne du sous-titre. Renvoie la largeur réservée.
    pub(crate) fn dm_row_badge(&self, c: &Canvas, dm: &Channel, right: f32, sub_bl: f32) -> f32 {
        let n = self.store.channel_mentions(dm.id);
        if n == 0 { return 0.0; }
        let w = self.badge_w(n);
        self.badge(c, right - 4.3 - w / 2.0, sub_bl - 5.0, n, Color::TRANSPARENT);
        w + 8.0
    }

    fn badge_w(&self, n: u32) -> f32 {
        let s = if n > 99 { "99+".to_string() } else { n.to_string() };
        let (tw, _) = ui::measure(&self.text, &s, Style::new(12.0, 700, Color::WHITE));
        (tw + 8.0).max(14.6)
    }

    // ---- chat

    /// Séparateur « NOUVEAUX MESSAGES » au-dessus du premier message non lu (`y` : haut du message).
    /// Renvoie la hauteur ajoutée au-dessus du message.
    pub(crate) fn unread_divider(&mut self, c: &Canvas, ch: Id, m: &Message, prev: Option<Id>, header: bool, day: bool, y: f32, list_bottom: f32) -> f32 {
        let Some(mark) = self.unread.marker.get(&ch).copied() else { return 0.0 };
        if m.id <= mark || prev.map(|p| p > mark).unwrap_or(true) { return 0.0; }
        let extra = if header && !day { 14.0 } else { 24.0 };
        let ly = if header && !day { y + 4.0 } else { y - 9.0 };
        self.unread.divider_from_bottom = Some(list_bottom + self.sc_chat.offset - (y - extra));
        let w = self.w;
        let red = self.theme.c("text-feedback-critical");
        let st = Style::new(12.0, 700, red);
        let label = "NOUVEAUX MESSAGES";
        let (tw, _) = ui::measure(&self.text, label, st);
        ui::fill(c, Rect::from_xywh(11.7, ly - 0.5, (w - tw) / 2.0 - 8.3 - 11.7, 1.0), red);
        ui::fill(c, Rect::from_xywh((w + tw) / 2.0 + 8.3, ly - 0.5, (w - tw) / 2.0 - 8.3 - 11.7, 1.0), red);
        ui::label_bl(c, &self.text, label, (w - tw) / 2.0, ly + 4.4, st, tw + 2.0);
        extra
    }

    /// Bandeau « X nouveaux messages depuis HH:MM » quand le séparateur est au-dessus de la zone visible.
    /// À appeler après le dessin des messages (`list` : messages du salon, `top` : haut de la liste).
    pub(crate) fn unread_banner(&mut self, c: &Canvas, ch: Id, list: &[Message], reached_start: bool, top: f32, bottom: f32) {
        let Some(mark) = self.unread.marker.get(&ch).copied() else { return };
        let me = self.store.me.as_ref().map(|u| u.id);
        // mon propre message après le séparateur : la conversation est lue
        if list.last().map(|m| m.id > mark && Some(m.author.id) == me).unwrap_or(false) { self.unread.marker.remove(&ch); return; }
        let unread: Vec<&Message> = list.iter().filter(|m| m.id > mark).collect();
        let Some(first) = unread.first() else { return };
        let loaded_all = reached_start || list.first().map(|m| m.id <= mark).unwrap_or(false);
        let visible_from_bottom = bottom - top + self.sc_chat.offset;
        self.unread.above = match self.unread.divider_from_bottom { Some(d) if loaded_all => d > visible_from_bottom, _ => true };
        if !self.unread.above { return; }
        let n = unread.len();
        let count = if loaded_all { format!("{n} nouveau{} message{}", if n > 1 { "x" } else { "" }, if n > 1 { "s" } else { "" }) } else { format!("{n}+ nouveaux messages") };
        let text = format!("{count} depuis {}", self.clock.hm(first.id.timestamp_ms() as i64));
        let w = self.w;
        let r = Rect::from_xywh(4.0, top, w - 8.0, 32.0);
        ui::rrect_radii(c, Rect::from_xywh(r.left, r.top - 8.0, r.width(), r.height() + 8.0), [0.0, 0.0, 10.0, 10.0], self.theme.c("background-brand"));
        let st = Style::new(12.0, 500, Color::WHITE);
        let st_b = Style::new(12.0, 700, Color::WHITE);
        let mark_label = "Marquer comme lu";
        let (mw, _) = ui::measure(&self.text, mark_label, st_b);
        let mr = Rect::from_xywh(r.right - 10.0 - mw, r.top, mw + 10.0, r.height());
        // écran étroit : forme courte plutôt qu'une coupure au milieu de l'heure
        let avail = mr.left - r.left - 18.0;
        let hm = self.clock.hm(first.id.timestamp_ms() as i64);
        let text = if ui::measure(&self.text, &text, st).0 <= avail { text }
            else { format!("{n}{} nouveau{} depuis {hm}", if loaded_all { "" } else { "+" }, if n > 1 { "x" } else { "" }) };
        ui::label_vc(c, &self.text, &text, r.left + 10.0, r.top, r.height(), st, avail);
        ui::label_vc(c, &self.text, mark_label, mr.left, r.top, r.height(), st_b, mw + 2.0);
        self.hits.push((r, Action::Unread(UA::Jump(ch))));
        self.hits.push((mr, Action::Unread(UA::MarkRead(ch))));
    }
}
