//! Onglet Notifications : demandes d'ami reçues, puis mentions récentes (GET /users/@me/mentions) ;
//! un toucher sur une mention ouvre le salon.
use super::*;

#[derive(Default)]
pub(crate) struct Notifs { pub list: Vec<Message>, pub loaded: bool, requested: Option<std::time::Instant>, pub scroll: Scroll }

impl App {
    pub(crate) fn notifs_event(&mut self, l: Vec<Message>) {
        for m in &l {
            self.store.users.entry(m.author.id).or_insert_with(|| m.author.clone());
            for u in &m.mentions { self.store.users.entry(u.id).or_insert_with(|| u.clone()); }
        }
        self.notifs.list = l; self.notifs.loaded = true;
    }

    /// « Serveur · salon » (ou nom du MP).
    fn where_label(&self, ch: Id) -> String {
        match self.store.channel(ch) {
            Some(c) if c.guild_id.is_some() => {
                let g = c.guild_id.and_then(|g| self.store.guild(g)).map(|g| g.name.clone()).unwrap_or_default();
                format!("{g} · {}", c.name.clone().unwrap_or_default())
            }
            Some(c) => self.channel_title(c).0,
            None => String::new(),
        }
    }

    /// Âge au format de l'appli officielle : « 32 m », « 1h », « 3d ».
    fn age_court(&self, ms: i64) -> String {
        let mins = ((self.clock.now - ms) / 60_000).max(0);
        if mins < 60 { format!("{} m", mins.max(1)) } else if mins < 1440 { format!("{}h", mins / 60) } else { format!("{}d", mins / 1440) }
    }

    fn bouton_gris(&mut self, c: &Canvas, r: Rect, label: &str, a: Action) {
        ui::rrect(c, r, 10.0, self.theme.c("background-surface-high"));
        ui::stroke_rrect(c, r.with_inset((0.45, 0.45)), 10.0, 0.9, Color::from_argb(40, 255, 255, 255));
        ui::label_centered(c, &self.text, label, r, self.st(15.0, 600, "text-strong"), Some(1));
        self.hits.push((r, a));
    }

    pub(crate) fn draw_notifs(&mut self, c: &Canvas) {
        let (w, h) = (self.w, self.h);
        if self.store.ready && self.notifs.requested.map(|t| t.elapsed().as_secs() > 30).unwrap_or(true) {
            self.notifs.requested = Some(std::time::Instant::now());
            self.cmd(Command::FetchMentions);
        }
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), self.theme.c("background-base-lower"));
        let top = self.inset_top;
        let bottom = h - self.inset_bottom;
        let list_top = top + 56.0;
        let demandes: Vec<Relationship> = self.store.relationships.iter().filter(|r| r.kind == 3).cloned().collect();
        let list = self.notifs.list.clone();
        let tx = 84.0;
        let tw = w - tx - 52.0;
        c.save();
        c.clip_rect(Rect::from_xywh(0.0, list_top, w, bottom - list_top), None, true);
        let mut y = list_top + 24.0 - self.notifs.scroll.offset;
        let start = y;

        // ---- demandes d'ami reçues
        if !demandes.is_empty() {
            let noms: Vec<String> = demandes.iter().take(2).map(|r| r.user.display_name().to_string()).collect();
            let n = demandes.len();
            let texte = match n {
                1 => format!("{} t'a envoyé une demande d'ami.", noms[0]),
                2 => format!("{} et {} t'ont envoyé des demandes d'ami.", noms[0], noms[1]),
                _ => format!("{}, {} et {} autre{} t'ont envoyé des demandes d'ami.", noms[0], noms[1], n - 2, if n - 2 > 1 { "s" } else { "" }),
            };
            let p = text::simple(&self.text, &texte, self.st(15.5, 600, "text-strong"), tw, None, TextAlign::Left);
            let u = demandes[0].user.clone();
            if y + 140.0 > list_top && y < bottom {
                ui::circle(c, 12.0, y + 24.0, 3.5, self.theme.c("background-brand"));
                self.avatar(c, &u, 22.0, y, 48.0, false);
                p.paint(c, skia_safe::Point::new(tx, y - 2.0));
                if let Some(ms) = demandes.iter().filter_map(|r| r.since.as_deref().and_then(time::parse_iso)).max() {
                    let s = self.age_court(ms);
                    ui::label_bl_right(c, &self.text, &s, w - 16.0, y + 14.0, self.st(14.0, 500, "text-muted"));
                }
            }
            let by = y + p.height().max(48.0) + 8.0;
            self.bouton_gris(c, Rect::from_xywh(tx, by, w - tx - 16.0, 38.0), "Voir les demandes d'ami", Action::Friends(friends::FA::OpenPending));
            y = by + 38.0 + 22.0;
        }

        // ---- activité récente
        if !list.is_empty() {
            ui::label_vc(c, &self.text, "Activité récente", 16.0, y, 28.0, self.st(15.0, 600, "text-muted"), w - 32.0);
            y += 36.0;
        }
        for m in &list {
            let u = self.store.users.get(&m.author.id).cloned().unwrap_or_else(|| m.author.clone());
            let wl = self.where_label(m.channel_id);
            let tete = text::simple(&self.text, &format!("{} t'a mentionné dans {wl} :", u.display_name()), self.st(15.5, 600, "text-strong"), tw, None, TextAlign::Left);
            // contenu cité avec mentions colorées
            let base = Style::new(15.0, 400, self.theme.c("text-default")).lh(20.0);
            let mut cit: Vec<Paragraph> = vec![];
            let qw = w - tx - 16.0 - 12.0;
            for (bi, blk) in markdown::parse(&m.content).iter().enumerate() {
                let key = m.id.0 ^ (bi as u64 * 7919);
                match blk {
                    markdown::Block::Para(r) | markdown::Block::Heading(_, r) | markdown::Block::Subtext(r) | markdown::Block::List { runs: r, .. } => {
                        if r.iter().all(|x| x.text.trim().is_empty()) { continue; }
                        cit.push(self.runs_para(r, base, qw, key));
                    }
                    markdown::Block::Quote(ib) => for b in ib { if let markdown::Block::Para(r) = b { cit.push(self.runs_para(r, base, qw, key ^ 3)); } },
                    markdown::Block::Code { text: t, .. } => { let mut s2 = base; s2.mono = true; s2.size = 13.0; cit.push(text::simple(&self.text, t, s2, qw, None, TextAlign::Left)); }
                }
            }
            if cit.is_empty() { cit.push(text::simple(&self.text, "Pièce jointe", self.st(15.0, 400, "text-muted"), qw, None, TextAlign::Left)); }
            let ch: f32 = cit.iter().map(|p| p.height() + 4.0).sum::<f32>().min(5.0 * 20.0 + 4.0);
            let rh = tete.height() + 10.0 + ch + 12.0 + 38.0 + 22.0;
            if y + rh > list_top && y < bottom {
                self.avatar(c, &u, 22.0, y, 48.0, false);
                tete.paint(c, skia_safe::Point::new(tx, y - 2.0));
                let age = self.age_court(m.id.timestamp_ms() as i64);
                ui::label_bl_right(c, &self.text, &age, w - 16.0, y + 14.0, self.st(14.0, 500, "text-muted"));
                let cy = y + tete.height() + 10.0;
                ui::rrect(c, Rect::from_xywh(tx, cy, 2.5, ch - 4.0), 1.25, self.theme.c("background-mod-strong"));
                c.save();
                c.clip_rect(Rect::from_xywh(tx + 10.0, cy, w - tx - 26.0, ch), None, true);
                let mut qy = cy;
                for p in &cit { p.paint(c, skia_safe::Point::new(tx + 12.0, qy)); qy += p.height() + 4.0; }
                c.restore();
                self.bouton_gris(c, Rect::from_xywh(tx, cy + ch + 12.0, w - tx - 16.0, 38.0), "Envoyer une réponse", Action::OpenChannel(m.channel_id));
                self.hits.push((Rect::from_xywh(0.0, y, w, rh - 60.0), Action::OpenChannel(m.channel_id)));
            }
            y += rh;
        }
        if list.is_empty() && demandes.is_empty() {
            let msg = if self.notifs.loaded { "Tu n'as aucune notification pour le moment." } else { "Chargement…" };
            ui::label_centered(c, &self.text, msg, Rect::from_xywh(32.0, h * 0.4 - top, w - 64.0, 44.0), self.st(16.0, 400, "text-muted"), Some(3));
        }
        c.restore();
        self.notifs.scroll.max = (y - start - (bottom - list_top) + 28.0).max(0.0);

        // ---- en-tête fixe
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, list_top), self.theme.c("background-base-lower"));
        ui::fill(c, Rect::from_xywh(0.0, list_top - 0.6, w, 0.6), self.theme.c("background-mod-subtle"));
        self.icons.draw(c, "ArrowLargeLeftIcon", 16.0, top + 16.0, 24.0, self.theme.c("icon-default"));
        if !demandes.is_empty() { self.badge(c, 34.0, top + 42.0, demandes.len() as u32, self.theme.c("background-base-lower")); }
        self.hits.push((Rect::from_xywh(0.0, top, 56.0, 56.0), Action::Tab(Tab::Servers)));
        ui::label_vc(c, &self.text, "Notifications", 64.0, top, 56.0, self.st(20.0, 700, "mobile-text-heading-primary"), w - 64.0 - 130.0);
        for (i, ic) in ["BookmarkIcon", "ClockIcon", "MoreHorizontalIcon"].iter().enumerate() {
            self.icons.draw(c, ic, w - 130.0 + i as f32 * 40.0 + 8.0, top + 16.0, 24.0, self.theme.c("icon-default"));
        }
    }
}
