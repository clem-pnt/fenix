//! Fils de discussion et forums, comme l'appli mobile :
//! - fils actifs sous leur salon dans la liste des salons, reliés par le trait coudé ;
//! - en-tête d'un fil : nom du fil, salon parent en sous-titre ;
//! - salon forum : cartes des posts (titre, auteur, extrait, nombre de messages, tags) ;
//! - message « a commencé un fil » (type 18) : le toucher ouvre le fil.
use super::*;
use super::pins::CtAction;
use skia_safe::{Paint, PaintStyle};

const ROW_H: f32 = 34.0;

impl App {
    /// Lignes des fils actifs sous un salon de la liste ; renvoie le nouveau bas.
    pub(crate) fn draw_thread_rows(&mut self, c: &Canvas, parent: Id, mut yy: f32, px: f32, sel: Option<Id>) -> f32 {
        // les posts d'un forum restent dans le forum
        if self.store.channel(parent).map(|p| matches!(p.kind, ChannelType::GuildForum | ChannelType::GuildMedia)).unwrap_or(false) { return yy; }
        let threads: Vec<Channel> = self.store.threads_of(parent).into_iter().cloned().collect();
        if threads.is_empty() { return yy; }
        let w = self.w;
        let spine_x = px + 30.0;
        let top = yy - 8.0;
        let col_line = ui::alpha(self.theme.c("channels-default"), 0.45);
        let mut p = Paint::default(); p.set_anti_alias(true); p.set_style(PaintStyle::Stroke); p.set_stroke_width(1.5); p.set_color(col_line);
        let n = threads.len();
        for (i, t) in threads.iter().enumerate() {
            let cy = yy + ROW_H / 2.0;
            // trait coudé : vertical depuis le salon, puis arrondi vers le nom du fil
            let mut path = skia_safe::PathBuilder::new();
            path.move_to((spine_x, if i == 0 { top } else { yy - 2.0 }));
            path.line_to((spine_x, cy - 8.0));
            path.quad_to((spine_x, cy), (spine_x + 8.0, cy));
            path.line_to((spine_x + 14.0, cy));
            c.draw_path(&path.detach(), &p);
            if i + 1 < n { ui::line(c, (spine_x, cy - 8.0), (spine_x, yy + ROW_H + 2.0), 1.5, col_line); }
            let selected = sel == Some(t.id);
            let r = Rect::from_xywh(px + 48.0, yy, w - px - 56.0, ROW_H);
            if selected { ui::rrect(c, r, 8.0, self.theme.c("background-mod-normal")); }
            let unread = self.store.unread(t);
            let col = self.theme.c(if selected || unread { "interactive-text-active" } else { "channels-default" });
            ui::label_vc(c, &self.text, t.name.as_deref().unwrap_or(""), r.left + 10.0, yy, ROW_H, Style::new(15.0, if unread { 600 } else { 500 }, col), r.width() - 20.0);
            self.hits.push((Rect::from_xywh(px + 8.0, yy, w - px - 16.0, ROW_H), Action::Ct(CtAction::OpenThread(t.id))));
            yy += ROW_H + 2.0;
        }
        yy + 2.0
    }

    /// En-tête du chat d'un fil : icône, nom du fil et salon parent en sous-titre. Renvoie vrai si dessiné.
    pub(crate) fn draw_thread_header(&mut self, c: &Canvas, ch: &Channel, top: f32) -> bool {
        if !ch.is_thread() { return false; }
        let w = self.w;
        let tx = 56.0;
        self.icons.draw(c, "ThreadIcon", tx, top + 19.5, 20.0, self.theme.c("icon-muted"));
        let name = ch.name.clone().unwrap_or_default();
        let tw = ui::label_bl(c, &self.text, &name, tx + 24.0, top + 30.0, self.st(17.5, 700, "text-strong"), w - tx - 90.0);
        self.icons.draw(c, "ChevronSmallRightIcon", tx + 24.0 + tw + 1.5, top + 16.5, 18.0, self.theme.c("icon-muted"));
        let parent = ch.parent_id.and_then(|p| self.store.channel(p)).cloned();
        if let Some(p) = &parent {
            let sub = format!("#{}", p.name.clone().unwrap_or_default());
            ui::label_bl(c, &self.text, &sub, tx + 24.0, top + 47.6, self.st(12.5, 500, "text-muted"), w - tx - 90.0);
        }
        true
    }

    /// Zones touchables de l'en-tête du chat : titre -> détails du salon, loupe -> recherche ;
    /// la flèche d'un fil de forum ramène au forum.
    pub(crate) fn chat_header_hits(&mut self, ch: &Channel, top: f32, hdr: f32) {
        let w = self.w;
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, top + hdr), Action::Ct(CtAction::Noop)));
        let forum_parent = ch.parent_id.filter(|_| ch.is_thread()).and_then(|p| self.store.channel(p))
            .filter(|p| matches!(p.kind, ChannelType::GuildForum | ChannelType::GuildMedia)).map(|p| p.id);
        let back = match forum_parent { Some(p) => Action::Ct(CtAction::OpenThread(p)), None => Action::CloseChat };
        self.hits.push((Rect::from_xywh(0.0, top, 52.0, hdr), back));
        let icons = match ch.kind { ChannelType::Dm => 3.0, ChannelType::GroupDm => 2.0, _ if ch.guild_id.is_some() => 2.0, _ => 1.0 };
        let right = w - 24.8 - 20.0 - (icons - 1.0) * 42.8 - 12.0;
        self.hits.push((Rect::from_xywh(52.0, top, (right - 52.0).max(0.0), hdr), Action::Ct(CtAction::OpenDetails(ch.id))));
        self.hits.push((Rect::from_xywh(w - 24.8 - 20.0 - 11.0, top, 42.0, hdr), Action::Ct(CtAction::OpenSearch(ch.id))));
        // icône membres (serveurs) : écran Membres du salon
        if let Some(g) = ch.guild_id { self.hits.push((Rect::from_xywh(w - 24.8 - 20.0 - 11.0 - 42.8, top, 42.0, hdr), Action::Guild(super::guild::GA::MembresSalon(g, ch.id)))); }
    }

    /// Ouverture d'un salon forum : liste des posts au lieu des messages. Vrai si traité.
    pub(crate) fn forum_open(&mut self, c: Id) -> bool {
        let Some(ch) = self.store.channel(c) else { return false };
        if !matches!(ch.kind, ChannelType::GuildForum | ChannelType::GuildMedia) { return false; }
        self.chat = Some(c);
        self.chat_anim.target = 1.0;
        self.ct.forum_sc = Scroll::default();
        if !self.store.forums.get(&c).map(|f| f.loaded).unwrap_or(false) { self.cmd(Command::FetchForum { channel: c }); }
        true
    }
    /// Forum affiché (entrées tactiles gérées par ct_input).
    pub(crate) fn forum_shown(&self) -> bool {
        !self.ux_open() && self.chat_anim.value > 0.5 && self.chat.and_then(|c| self.store.channel(c))
            .map(|c| matches!(c.kind, ChannelType::GuildForum | ChannelType::GuildMedia)).unwrap_or(false)
    }
    /// Retour Android depuis un fil de forum : retour au forum.
    pub(crate) fn thread_back(&mut self) -> bool {
        if self.chat_anim.target < 0.5 { return false; }
        let Some(parent) = self.chat.and_then(|c| self.store.channel(c)).filter(|c| c.is_thread()).and_then(|c| c.parent_id) else { return false };
        if !self.store.channel(parent).map(|p| matches!(p.kind, ChannelType::GuildForum | ChannelType::GuildMedia)).unwrap_or(false) { return false; }
        self.open_channel(parent);
        true
    }

    /// Fil ouvert par un message « a commencé un fil » (type 18).
    pub(crate) fn thread_of_message(&self, m: &Message) -> Option<Id> {
        if let Some(t) = m.message_reference.as_ref().and_then(|r| r.channel_id).filter(|c| *c != m.channel_id) { return Some(t); }
        let threads = self.store.threads_of(m.channel_id);
        threads.iter().find(|t| t.id == m.id).or_else(|| threads.iter().find(|t| t.name.as_deref() == Some(m.content.as_str()))).map(|t| t.id)
    }

    /// Écran d'un salon forum : en-tête, puis cartes des posts.
    pub(crate) fn draw_forum(&mut self, c: &Canvas, ch: &Channel) {
        let (w, h) = (self.w, self.h);
        let top = self.inset_top;
        let hdr = 58.3;
        let list_top = top + hdr;
        let bottom = h - self.inset_bottom;
        let forum = self.store.forums.get(&ch.id).cloned();
        c.save();
        c.clip_rect(Rect::from_xywh(0.0, list_top, w, bottom - list_top), None, true);
        let mut y = list_top + 12.0 - self.ct.forum_sc.offset;
        let start = y;
        match forum {
            Some(f) if f.loaded && f.threads.is_empty() => {
                ui::label_centered(c, &self.text, "Aucun post pour l'instant", Rect::from_xywh(24.0, list_top + 140.0, w - 48.0, 26.0), self.st(18.0, 700, "text-strong"), Some(1));
                ui::label_centered(c, &self.text, "Lance la conversation en créant le premier post de ce forum.", Rect::from_xywh(32.0, list_top + 172.0, w - 64.0, 44.0), self.st(14.0, 500, "text-muted"), Some(3));
            }
            Some(f) if f.loaded => {
                for t in &f.threads {
                    let first = f.first.get(&t.id).cloned();
                    let hgt = if y > bottom + 300.0 { 140.0 } else { self.forum_card(c, ch, t, first.as_ref(), y) };
                    y += hgt + 10.0;
                }
            }
            _ => {
                for k in 0..4 {
                    let yy = y + k as f32 * 150.0;
                    ui::rrect(c, Rect::from_xywh(16.0, yy, w - 32.0, 138.0), 16.0, self.theme.c("background-surface-high"));
                    ui::rrect(c, Rect::from_xywh(32.0, yy + 18.0, 120.0, 12.0), 6.0, self.theme.c("background-mod-subtle"));
                    ui::rrect(c, Rect::from_xywh(32.0, yy + 46.0, w - 120.0, 16.0), 8.0, self.theme.c("background-mod-subtle"));
                    ui::rrect(c, Rect::from_xywh(32.0, yy + 76.0, w - 90.0, 12.0), 6.0, self.theme.c("background-mod-subtle"));
                }
            }
        }
        self.ct.forum_sc.max = (y + self.ct.forum_sc.offset - start - (bottom - list_top) + 24.0).max(0.0);
        c.restore();
        // en-tête
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, list_top), self.theme.c("chat-background"));
        ui::fill(c, Rect::from_xywh(0.0, list_top - 0.9, w, 0.9), ui::alpha(Color::WHITE, 0.14));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, list_top), Action::Ct(CtAction::Noop)));
        self.icons.draw(c, "ArrowLargeLeftIcon", 16.4, top + 20.4, 24.0, self.theme.c("icon-muted"));
        self.hits.push((Rect::from_xywh(0.0, top, 52.0, hdr), Action::CloseChat));
        let tx = 56.0;
        self.icons.draw(c, "ForumIcon", tx, top + 19.5, 20.0, self.theme.c("icon-muted"));
        let tw = ui::label_bl(c, &self.text, ch.name.as_deref().unwrap_or(""), tx + 24.0, top + 36.5, self.st(17.5, 700, "text-strong"), w - tx - 90.0);
        self.icons.draw(c, "ChevronSmallRightIcon", tx + 24.0 + tw + 1.5, top + 24.0, 18.0, self.theme.c("icon-muted"));
        self.hits.push((Rect::from_xywh(tx, top, tw + 44.0, hdr), Action::Ct(CtAction::OpenDetails(ch.id))));
        self.icons.draw(c, "MagnifyingGlassIcon", w - 24.8 - 20.0, top + 21.9, 20.0, self.theme.c("icon-muted"));
        self.hits.push((Rect::from_xywh(w - 24.8 - 20.0 - 11.0, top, 42.0, hdr), Action::Ct(CtAction::OpenSearch(ch.id))));
    }

    /// Carte d'un post de forum ; renvoie sa hauteur.
    fn forum_card(&mut self, c: &Canvas, forum: &Channel, t: &Channel, first: Option<&Message>, y: f32) -> f32 {
        let w = self.w;
        let (x, cw) = (16.0, w - 32.0);
        let (ix, iw) = (x + 16.0, cw - 32.0);
        let mut yy = y + 16.0;
        // auteur et date
        let author = first.map(|m| self.store.users.get(&m.author.id).cloned().unwrap_or_else(|| m.author.clone()))
            .or_else(|| t.owner_id.and_then(|o| self.store.users.get(&o).cloned()));
        let mut ops: Vec<Box<dyn FnOnce(&mut App, &Canvas)>> = vec![];
        if let Some(u) = author.clone() {
            let ay = yy;
            let when = t_ago(self, t);
            ops.push(Box::new(move |app: &mut App, c: &Canvas| {
                app.avatar(c, &u, ix, ay, 20.0, false);
                let nw = ui::label_bl(c, &app.text, u.display_name(), ix + 26.0, ay + 15.0, app.st(14.0, 600, "text-strong"), iw * 0.6);
                ui::label_bl(c, &app.text, &format!("• {when}"), ix + 26.0 + nw + 5.0, ay + 15.0, app.st(12.0, 500, "text-muted"), iw * 0.35);
            }));
            yy += 28.0;
        }
        // tags
        let tags: Vec<ForumTag> = t.applied_tags.iter().filter_map(|id| forum.available_tags.iter().find(|x| x.id == *id).cloned()).collect();
        let mut tag_rects = vec![];
        if !tags.is_empty() {
            let mut tx = ix;
            for tg in &tags {
                let label = match &tg.emoji_name { Some(e) if !e.is_empty() => format!("{e} {}", tg.name), _ => tg.name.clone() };
                let (lw, _) = ui::measure(&self.text, &label, self.st(12.0, 600, "text-default"));
                let r = Rect::from_xywh(tx, yy, lw + 16.0, 22.0);
                if r.right > ix + iw { break; }
                tag_rects.push((r, label));
                tx = r.right + 6.0;
            }
            yy += 30.0;
        }
        // titre et extrait
        let title = text::simple(&self.text, t.name.as_deref().unwrap_or(""), self.st(17.0, 700, "text-strong"), iw, Some(2), TextAlign::Left);
        let title_top = yy;
        yy += title.height() + 4.0;
        let snippet = first.map(|m| {
            let s = if m.content.trim().is_empty() { m.attachments.first().map(|a| a.filename.clone()).unwrap_or_default() } else { m.content.replace('\n', " ") };
            text::simple(&self.text, &s, self.st(14.0, 400, "text-muted"), iw, Some(2), TextAlign::Left)
        });
        let snip_top = yy;
        if let Some(p) = &snippet { yy += p.height(); }
        yy += 12.0;
        let foot = yy;
        yy += 20.0 + 14.0;
        let r = Rect::from_xywh(x, y, cw, yy - y);
        ui::rrect(c, r, 16.0, self.theme.c("background-surface-high"));
        for op in ops { op(self, c); }
        for (tr, label) in &tag_rects {
            ui::rrect(c, *tr, 11.0, self.theme.c("background-mod-normal"));
            ui::label_vc(c, &self.text, label, tr.left + 8.0, tr.top, tr.height(), self.st(12.0, 600, "text-default"), tr.width());
        }
        title.paint(c, (ix, title_top));
        if let Some(p) = &snippet { p.paint(c, (ix, snip_top)); }
        // pied : nombre de messages
        let count = t.message_count.unwrap_or(0);
        self.icons.draw(c, "ChatIcon", ix, foot, 18.0, self.theme.c("icon-muted"));
        ui::label_vc(c, &self.text, &count.to_string(), ix + 24.0, foot, 18.0, self.st(14.0, 600, "text-muted"), 80.0);
        if t.thread_metadata.as_ref().map(|m| m.locked).unwrap_or(false) {
            self.icons.draw(c, "ThreadLockIcon", ix + iw - 18.0, foot, 18.0, self.theme.c("icon-muted"));
        }
        self.hits.push((r, Action::Ct(CtAction::OpenThread(t.id))));
        r.height()
    }
}

/// Activité récente d'un post (dernier message, sinon création).
fn t_ago(app: &App, t: &Channel) -> String {
    let ms = t.last_message_id.unwrap_or(t.id).timestamp_ms() as i64;
    app.clock.short_ago(ms)
}
