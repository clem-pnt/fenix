//! Recherche dans une conversation (loupe de l'en-tête du chat) : champ de saisie, nombre de résultats,
//! cartes des messages trouvés ; un toucher saute au message (chargement `around`).
//! MP et groupes : GET /channels/{id}/messages/search ; serveurs : GET /guilds/{id}/messages/search?channel_id=.
use super::*;
use super::pins::CtAction;

const HDR: f32 = 56.0;

impl App {
    /// Lance (offset 0) ou prolonge la recherche saisie.
    pub(crate) fn search_submit(&mut self, offset: u32) {
        let Some(super::pins::Layer::Search(ch)) = self.ct.stack.last().map(|(l, _)| *l) else { return };
        let query = self.ct.query.trim().to_string();
        if query.is_empty() { return; }
        let guild = self.store.channel(ch).and_then(|c| c.guild_id);
        match self.store.search.as_mut().filter(|s| offset > 0 && s.channel == ch && s.query == query) {
            Some(s) => { if s.loading { return; } s.loading = true; }
            None => self.store.search = Some(phx_core::store::SearchState { channel: ch, query: query.clone(), loading: true, ..Default::default() }),
        }
        if offset == 0 { self.ct.sc = Scroll::default(); }
        self.focus = Focus::None;
        self.cmd(Command::Search { channel: ch, guild, query, offset });
    }

    pub(crate) fn draw_search(&mut self, c: &Canvas, chid: Id, _top_layer: bool) {
        let (w, h) = (self.w, self.h);
        let top = self.inset_top;
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), self.theme.c("background-base-lower"));
        let list_top = top + HDR + 8.0;
        let bottom = if self.keyboard > 0.0 { h - self.keyboard } else { h - self.inset_bottom };
        let (title, _) = self.store.channel(chid).map(|ch| self.channel_title(ch)).unwrap_or_default();
        c.save();
        c.clip_rect(Rect::from_xywh(0.0, list_top, w, bottom - list_top), None, true);
        let mut y = list_top + 8.0 - self.ct.sc.offset;
        let start = y;
        let center = |app: &App, c: &Canvas, y: f32, t: &str, s: &str| {
            ui::label_centered(c, &app.text, t, Rect::from_xywh(24.0, y, w - 48.0, 26.0), app.st(18.0, 700, "text-strong"), Some(2));
            ui::label_centered(c, &app.text, s, Rect::from_xywh(32.0, y + 32.0, w - 64.0, 66.0), app.st(14.0, 500, "text-muted"), Some(3));
        };
        match self.store.search.clone().filter(|s| s.channel == chid) {
            None => {
                let cy = list_top + 90.0;
                ui::circle(c, w / 2.0, cy + 40.0, 40.0, self.theme.c("background-mod-subtle"));
                self.icons.draw(c, "MagnifyingGlassIcon", w / 2.0 - 20.0, cy + 20.0, 40.0, self.theme.c("icon-muted"));
                center(self, c, cy + 100.0, "Rechercher dans la conversation", &format!("Trouve des messages dans {title}."));
            }
            Some(s) if s.loading && s.results.is_empty() => {
                for k in 0..4 {
                    let yy = y + 28.0 + k as f32 * 96.0;
                    ui::rrect(c, Rect::from_xywh(16.0, yy, w - 32.0, 84.0), 16.0, self.theme.c("background-surface-high"));
                    ui::circle(c, 48.0, yy + 34.0, 20.0, self.theme.c("background-mod-subtle"));
                    ui::rrect(c, Rect::from_xywh(76.0, yy + 18.0, 110.0, 12.0), 6.0, self.theme.c("background-mod-subtle"));
                    ui::rrect(c, Rect::from_xywh(76.0, yy + 44.0, w - 140.0, 12.0), 6.0, self.theme.c("background-mod-subtle"));
                }
            }
            Some(s) if s.indexing => center(self, c, list_top + 120.0, "Indexation en cours", "Nous indexons encore cette conversation. Réessaie dans quelques instants."),
            Some(s) if s.error.is_some() => center(self, c, list_top + 120.0, "Oups", s.error.as_deref().unwrap_or_default()),
            Some(s) if s.results.is_empty() => center(self, c, list_top + 120.0, "Aucun résultat", "Nous n'avons rien trouvé. Essaie avec d'autres mots."),
            Some(s) => {
                let n = if s.total == 1 { "1 résultat".to_string() } else { crate::i18n::tr_avec("{} résultats", &[("{}", &s.total.to_string())]) };
                ui::label_bl(c, &self.text, &n, 16.0, y + 18.0, self.st(14.0, 600, "text-muted"), w - 32.0);
                y += 30.0;
                for m in &s.results {
                    let hgt = if y > bottom + 400.0 || y < list_top - 600.0 { 100.0 } else { self.msg_card(c, m, y, None) };
                    y += hgt + 10.0;
                }
                // page suivante (25 par page) quand la fin de la liste approche
                if (s.results.len() as u32) < s.total && !s.loading && y < bottom + 300.0 {
                    self.ct_act(CtAction::SearchMore);
                }
            }
        }
        self.ct.sc.max = (y + self.ct.sc.offset - start - (bottom - list_top) + 24.0).max(0.0);
        c.restore();
        // en-tête : retour + champ de recherche
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, top + HDR), self.theme.c("background-base-lower"));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, top + HDR), Action::Ct(CtAction::Noop)));
        self.icons.draw(c, "ArrowLeftIcon", 16.0, top + 16.0, 24.0, self.theme.c("icon-default"));
        self.hits.push((Rect::from_xywh(0.0, top, 52.0, HDR), Action::Ct(CtAction::Pop)));
        let fr = Rect::from_xywh(56.0, top + 10.0, w - 56.0 - 16.0, 36.0);
        ui::rrect(c, fr, 18.0, self.theme.c("background-base-lowest"));
        if self.focus == Focus::ChatSearch { ui::stroke_rrect(c, fr, 18.0, 1.0, self.theme.c("text-link")); }
        self.icons.draw(c, "MagnifyingGlassIcon", fr.left + 12.0, fr.top + 9.0, 18.0, self.theme.c("icon-muted"));
        let q = self.ct.query.clone();
        let tx = fr.left + 38.0;
        let tw = if q.is_empty() {
            ui::label_vc(c, &self.text, &format!("Rechercher dans {title}"), tx, fr.top, 36.0, self.st(15.0, 500, "text-muted"), fr.width() - 76.0); 0.0
        } else { ui::label_vc(c, &self.text, &q, tx, fr.top, 36.0, self.st(15.0, 500, "text-strong"), fr.width() - 76.0) };
        if self.focus == Focus::ChatSearch && self.blink_on() { ui::fill(c, Rect::from_xywh(tx + tw + 1.0, fr.top + 8.0, 1.5, 20.0), self.theme.c("text-default")); }
        self.hits.push((fr, Action::Ct(CtAction::FocusSearch)));
        if !q.is_empty() {
            ui::circle(c, fr.right - 20.0, fr.center_y(), 10.0, self.theme.c("icon-muted"));
            self.icons.draw(c, "XSmallIcon", fr.right - 28.0, fr.center_y() - 8.0, 16.0, self.theme.c("background-base-lowest"));
            self.hits.push((Rect::from_xywh(fr.right - 40.0, fr.top, 40.0, 36.0), Action::Ct(CtAction::ClearSearch)));
        }
        ui::fill(c, Rect::from_xywh(0.0, top + HDR - 0.9, w, 0.9), self.theme.c("background-mod-subtle"));
    }
}
