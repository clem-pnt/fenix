//! Écran de détails d'un salon (ouvert par le titre du chat) et messages épinglés, comme l'appli mobile :
//! la liste des épinglés vit dans les détails du salon ; un toucher saute au message dans le chat.
//! Ce module porte aussi l'état commun des écrans de contenu (recherche, fils, sondages, composants)
//! et le saut à un message (chargement `around`, surbrillance).
use super::*;
use super::friends::Touch;
use super::msgparts::Part;

/// Écran poussé au-dessus du chat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Layer { Details(Id), Pins(Id), Search(Id) }

/// Actions des écrans de contenu (enveloppées dans `Action::Ct`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum CtAction {
    OpenDetails(Id), OpenPins(Id), OpenSearch(Id), Pop,
    /// Saut au message dans son salon.
    Jump { ch: Id, msg: Id },
    SearchSubmit, FocusSearch, ClearSearch, SearchMore,
    /// Sondage : toucher d'une réponse.
    Vote { ch: Id, msg: Id, answer: u32 },
    /// Composant d'appli : bouton (type 2) d'un message.
    Button { ch: Id, msg: Id, custom_id: String },
    /// Menu de sélection (type 3) : ouvre la feuille de choix.
    Menu { ch: Id, msg: Id, custom_id: String },
    OpenUrl(String),
    /// Lien touché dans un message : lien Discord géré dans l'appli, sinon navigateur.
    OpenLink(String),
    /// Ouvre un fil (liste des salons, message « a commencé un fil », carte de forum).
    OpenThread(Id),
    /// Message d'arrivée : bouton « Fais coucou ! » (autocollant de salutation en réponse).
    Coucou { ch: Id, msg: Id },
    /// Zone inerte (bloque les touchers sous un en-tête).
    Noop,
}

pub(crate) struct Contenu {
    pub stack: Vec<(Layer, Spring)>,
    pub sc: Scroll,
    pub touch: Option<Touch>,
    /// Saisie de la recherche (Focus::ChatSearch).
    pub query: String,
    /// Saut en attente : (salon, message, requête `around` envoyée).
    pub jump: Option<(Id, Id, bool)>,
    /// Message en surbrillance après un saut.
    pub flash: Option<(Id, std::time::Instant)>,
    /// URL à ouvrir dans le navigateur (traitée par la plateforme).
    pub open_url: Option<String>,
    /// Forums ouverts (défilement de la liste des posts).
    pub forum_sc: Scroll,
}
impl Default for Contenu {
    fn default() -> Self {
        Contenu { stack: vec![], sc: Scroll::default(), touch: None, query: String::new(), jump: None, flash: None, open_url: None, forum_sc: Scroll::default() }
    }
}

const HDR: f32 = 56.0;

impl App {
    pub(crate) fn ct_active(&self) -> bool { self.ct.stack.last().map(|(_, s)| s.target > 0.5).unwrap_or(false) }

    pub(crate) fn ct_act(&mut self, a: CtAction) {
        match a {
            CtAction::OpenDetails(ch) => {
                // MP et groupes de MP : écran des détails commun avec les membres d'un salon (membres.rs)
                if self.store.channel(ch).map(|c| matches!(c.kind, ChannelType::Dm | ChannelType::GroupDm)).unwrap_or(false) { self.open_members_dm(ch); }
                else { self.ct_push(Layer::Details(ch)); }
            }
            CtAction::OpenPins(ch) => {
                if !self.store.pins.contains_key(&ch) { self.cmd(Command::FetchPins { channel: ch }); }
                self.ct_push(Layer::Pins(ch));
            }
            CtAction::OpenSearch(ch) => {
                self.ct.query.clear();
                self.store.search = None;
                self.ct_push(Layer::Search(ch));
                self.focus = Focus::ChatSearch;
            }
            CtAction::Pop => self.ct_pop(),
            CtAction::Jump { ch, msg } => self.jump_to(ch, msg),
            CtAction::FocusSearch => self.focus = Focus::ChatSearch,
            CtAction::ClearSearch => { self.ct.query.clear(); self.store.search = None; self.focus = Focus::ChatSearch; }
            CtAction::SearchSubmit => self.search_submit(0),
            CtAction::SearchMore => {
                let n = self.store.search.as_ref().map(|s| s.results.len()).unwrap_or(0) as u32;
                self.search_submit(n);
            }
            CtAction::Vote { ch, msg, answer } => self.poll_vote(ch, msg, answer),
            CtAction::Button { ch, msg, custom_id } => self.component_click(ch, msg, custom_id),
            CtAction::Menu { ch, msg, custom_id } => self.menu_ouvrir(ch, msg, custom_id),
            CtAction::OpenUrl(u) | CtAction::OpenLink(u) => { if !self.open_link_from(&u, "Markdown Link") { self.ct.open_url = Some(u); } }
            CtAction::OpenThread(t) => { self.ct.stack.clear(); self.open_channel(t); }
            CtAction::Coucou { ch, msg } => self.coucou(ch, msg),
            CtAction::Noop => {}
        }
    }

    fn ct_push(&mut self, l: Layer) {
        let mut s = Spring::new(0.0); s.target = 1.0;
        self.ct.stack.push((l, s));
        self.ct.sc = Scroll::default();
    }
    fn ct_pop(&mut self) {
        if let Some((_, s)) = self.ct.stack.last_mut() { s.target = 0.0; }
        if self.focus == Focus::ChatSearch { self.focus = Focus::None; }
        self.ct.sc = Scroll::default();
    }
    /// Retour Android : ferme l'écran du dessus.
    pub(crate) fn ct_back(&mut self) -> bool {
        if self.ct_active() { self.ct_pop(); return true; }
        false
    }

    /// Épingle ou retire un message (feuille d'actions). Mise à jour locale immédiate.
    pub(crate) fn ct_pin(&mut self, ch: Id, msg: Id, pin: bool) {
        if let Some(m) = self.store.messages.get_mut(&ch).and_then(|c| c.list.iter_mut().find(|m| m.id == msg)) {
            m.pinned = pin;
            let m = m.clone();
            if let Some(Some(p)) = self.store.pins.get_mut(&ch) { p.retain(|x| x.id != msg); if pin { p.insert(0, m); } }
        }
        self.store.version += 1;
        if let Some(c) = self.store.messages.get_mut(&ch) { c.version += 1; }
        self.cmd(Command::Pin { channel: ch, message: msg, pin });
    }

    /// Saut à un message : ouvre le salon, charge autour du message s'il n'est pas en mémoire, puis le centre.
    pub(crate) fn jump_to(&mut self, ch: Id, msg: Id) {
        self.ct.stack.clear();
        if self.focus == Focus::ChatSearch { self.focus = Focus::None; }
        if self.chat != Some(ch) || self.chat_anim.target < 1.0 { self.open_channel(ch); }
        self.ct.jump = Some((ch, msg, false));
        self.ct.flash = Some((msg, std::time::Instant::now()));
    }

    /// Appelé pour chaque message du chat pendant la mise en page : centre la cible et dessine la surbrillance.
    pub(crate) fn ct_msg_seen(&mut self, c: &Canvas, ch: Id, msg: Id, y: f32, lh: f32, top: f32, bottom: f32) {
        if let Some((jc, jm, _)) = self.ct.jump {
            if jc == ch && jm == msg {
                let want = self.sc_chat.offset + (top + bottom) / 2.0 - (y + lh / 2.0);
                self.sc_chat.offset = want.max(0.0); self.sc_chat.vel = 0.0;
                self.ct.jump = None;
                self.ct.flash = Some((msg, std::time::Instant::now()));
            }
        }
        if let Some((fm, t)) = self.ct.flash {
            if fm == msg && y < bottom && y + lh > top {
                let a = 1.0 - (t.elapsed().as_secs_f32() - 1.5).clamp(0.0, 1.0);
                if a > 0.0 && self.ct.jump.is_none() {
                    ui::fill(c, Rect::from_xywh(0.0, y, self.w, lh), ui::alpha(self.theme.c("background-brand"), 0.16 * a));
                    ui::fill(c, Rect::from_xywh(0.0, y, 2.0, lh), ui::alpha(self.theme.c("background-brand"), a));
                }
            }
        }
    }

    /// Fin de la liste du chat : liste chargée autour d'un message, on recharge les plus récents en bas.
    pub(crate) fn ct_chat_bottom(&mut self, ch: Id) {
        if self.sc_chat.offset > 400.0 || self.ct.jump.is_some() { return; }
        let Some(cm) = self.store.messages.get_mut(&ch) else { return };
        if !cm.detached || cm.loading { return; }
        cm.loading = true;
        let after = cm.list.last().map(|m| m.id);
        self.cmd(Command::FetchMessagesAt { channel: ch, around: None, after });
    }

    /// Animations, saut en attente (requête `around` une fois le salon chargé).
    pub(crate) fn ct_step(&mut self, dt: f32) -> bool {
        let mut anim = false;
        for (_, s) in self.ct.stack.iter_mut() { anim |= s.step(dt); }
        while self.ct.stack.last().map(|(_, s)| s.target == 0.0 && s.value == 0.0).unwrap_or(false) { self.ct.stack.pop(); }
        anim |= self.ct.sc.step(dt);
        anim |= self.ct.forum_sc.step(dt);
        if let Some((ch, msg, sent)) = self.ct.jump {
            anim = true;
            let st = self.store.messages.get(&ch).map(|c| (c.loaded && !c.loading, c.list.iter().any(|m| m.id == msg)));
            match st {
                Some((true, false)) if !sent => {
                    self.store.messages.entry(ch).or_default().loading = true;
                    self.cmd(Command::FetchMessagesAt { channel: ch, around: Some(msg), after: None });
                    self.ct.jump = Some((ch, msg, true));
                }
                // introuvable même après `around` (supprimé) : abandon
                Some((true, false)) => self.ct.jump = None,
                _ => {}
            }
        }
        if let Some((_, t)) = self.ct.flash { if t.elapsed().as_secs_f32() < 2.6 { anim = true; } else { self.ct.flash = None; } }
        anim
    }
    pub(crate) fn ct_settle(&mut self) {
        for (_, s) in self.ct.stack.iter_mut() { s.value = s.target; s.vel = 0.0; }
        while self.ct.stack.last().map(|(_, s)| s.target == 0.0).unwrap_or(false) { self.ct.stack.pop(); }
    }

    /// Entrées tactiles des écrans de contenu ; vrai si consommées.
    pub(crate) fn ct_input(&mut self, i: Input) -> bool {
        let layer = self.ct_active();
        if !layer && !self.forum_shown() { return false; }
        // écran de contenu, sinon liste des posts du forum affiché
        let sc = if layer { &mut self.ct.sc } else { &mut self.ct.forum_sc };
        match i {
            Input::Down { x, y } => { sc.dragging = true; sc.vel = 0.0; self.ct.touch = Some(Touch::new(x, y)); }
            Input::Move { x, y } => {
                let Some(t) = self.ct.touch.as_mut() else { return true };
                let dy = y - t.y;
                if !t.moved && ((x - t.sx).abs() > 8.0 || (y - t.sy).abs() > 8.0) { t.moved = true; }
                t.x = x; t.y = y;
                t.samples.push((y, std::time::Instant::now())); if t.samples.len() > 6 { t.samples.remove(0); }
                if t.moved { sc.drag(-dy); }
            }
            Input::Up { x, y } => {
                let Some(t) = self.ct.touch.take() else { return true };
                sc.dragging = false;
                if t.moved { sc.vel = -t.vel().clamp(-8000.0, 8000.0); return true; }
                if let Some(a) = self.hits.iter().rev().find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|(_, a)| a.clone()) {
                    self.act(a);
                } else if self.focus != Focus::None { self.focus = Focus::None; }
            }
            Input::Cancel => { self.ct.touch = None; sc.dragging = false; }
            Input::Wheel { dy } => { sc.offset = (sc.offset - dy).clamp(0.0, sc.max); }
            _ => return false,
        }
        true
    }

    /// URL demandée par un bouton lien (la plateforme l'ouvre dans le navigateur puis la consomme).
    pub fn take_url_request(&mut self) -> Option<String> { self.ct.open_url.take() }

    // ------------------------------------------------------------------ rendu

    /// Écrans empilés au-dessus du chat.
    pub(crate) fn draw_ct(&mut self, c: &Canvas) {
        if self.ct.stack.is_empty() { return; }
        let w = self.w;
        let layers: Vec<(Layer, f32)> = self.ct.stack.iter().map(|(l, s)| (*l, s.value)).collect();
        let n = layers.len();
        for (i, (l, v)) in layers.into_iter().enumerate() {
            if v <= 0.0 { continue; }
            self.hits.clear();
            ui::fill(c, Rect::from_xywh(0.0, 0.0, w, self.h), Color::from_argb((v * 90.0) as u8, 0, 0, 0));
            c.save();
            c.translate((w * (1.0 - v), 0.0));
            let top_layer = i + 1 == n;
            match l {
                Layer::Details(ch) => self.draw_details(c, ch),
                Layer::Pins(ch) => self.draw_pins(c, ch, top_layer),
                Layer::Search(ch) => self.draw_search(c, ch, top_layer),
            }
            c.restore();
        }
    }

    pub(crate) fn ct_header(&mut self, c: &Canvas, title: &str, sub: Option<&str>) {
        let top = self.inset_top;
        let w = self.w;
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, top + HDR), self.theme.c("background-base-lower"));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, top + HDR), Action::Ct(CtAction::Noop)));
        self.icons.draw(c, "ArrowLargeLeftIcon", 16.0, top + 16.0, 24.0, self.theme.c("icon-default"));
        self.hits.push((Rect::from_xywh(0.0, top, 56.0, HDR), Action::Ct(CtAction::Pop)));
        match sub {
            Some(s) => {
                ui::label_bl(c, &self.text, title, 56.0, top + 26.0, self.st(17.0, 700, "text-strong"), w - 72.0);
                ui::label_bl(c, &self.text, s, 56.0, top + 44.0, self.st(12.0, 500, "text-muted"), w - 72.0);
            }
            None => { ui::label_vc(c, &self.text, title, 56.0, top, HDR, self.st(18.0, 800, "mobile-text-heading-primary"), w - 72.0); }
        }
        ui::fill(c, Rect::from_xywh(0.0, top + HDR - 0.9, w, 0.9), self.theme.c("background-mod-subtle"));
    }

    /// Détails du salon : nom, sujet, boutons (Rechercher, Fils, Notifications, Paramètres), Messages épinglés.
    fn draw_details(&mut self, c: &Canvas, chid: Id) {
        let (w, h) = (self.w, self.h);
        let top = self.inset_top;
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), self.theme.c("background-base-lower"));
        let Some(ch) = self.store.channel(chid).cloned() else { return };
        self.icons.draw(c, "ArrowLargeLeftIcon", 16.0, top + 16.0, 24.0, self.theme.c("icon-default"));
        self.hits.push((Rect::from_xywh(0.0, top, 56.0, HDR), Action::Ct(CtAction::Pop)));
        let mut y = top + HDR + 8.0;
        let (title, icon) = self.channel_title(&ch);
        let icon = if ch.is_thread() { "ThreadIcon" } else { icon };
        // icône (ou avatar) et nom
        match ch.kind {
            ChannelType::Dm => { if let Some(u) = ch.recipients.first().cloned() { self.avatar(c, &u, 16.0, y, 72.0, true); } }
            ChannelType::GroupDm => {
                let r = ch.recipients.clone();
                if let Some(a) = r.first() { self.avatar(c, a, 16.0, y, 48.0, false); }
                if let Some(b) = r.get(1) { ui::circle(c, 16.0 + 24.0 + 24.0, y + 24.0 + 24.0, 27.0, self.theme.c("background-base-lower")); self.avatar(c, b, 16.0 + 24.0, y + 24.0, 48.0, false); }
            }
            _ => {
                ui::circle(c, 16.0 + 36.0, y + 36.0, 36.0, self.theme.c("background-mod-normal"));
                let ic = if self.icons.has(icon) && !icon.is_empty() { icon } else { "TextIcon" };
                self.icons.draw(c, ic, 16.0 + 18.0, y + 18.0, 36.0, self.theme.c("text-strong"));
            }
        }
        y += 84.0;
        let p = text::simple(&self.text, &title, self.st(22.0, 800, "text-strong"), w - 32.0, Some(2), TextAlign::Left);
        p.paint(c, (16.0, y)); y += p.height() + 4.0;
        let sub = if ch.is_thread() {
            ch.parent_id.and_then(|p| self.store.channel(p)).and_then(|p| p.name.clone()).map(|n| format!("Fil dans #{n}"))
        } else if let Some(t) = ch.topic.clone().filter(|t| !t.is_empty()) { Some(t) }
        else if ch.kind == ChannelType::GroupDm { Some(format!("{} membres", ch.recipients.len() + 1)) }
        else if ch.kind == ChannelType::Dm { ch.recipients.first().map(|u| u.username.clone()) } else { None };
        if let Some(s) = sub {
            let p = text::simple(&self.text, &s, self.st(14.0, 500, "text-muted"), w - 32.0, Some(3), TextAlign::Left);
            p.paint(c, (16.0, y)); y += p.height();
        }
        y += 20.0;
        // rangée de boutons ronds
        let guild_text = ch.guild_id.is_some() && !ch.is_thread();
        let mut btns: Vec<(&str, &str, Option<Action>)> = vec![("MagnifyingGlassIcon", "Rechercher", Some(Action::Ct(CtAction::OpenSearch(chid))))];
        if guild_text { btns.push(("ThreadIcon", "Fils", None)); }
        btns.push(("BellIcon", "Notifications", None));
        btns.push(("SettingsIcon", "Paramètres", None));
        let bw = (w - 32.0 - (btns.len() as f32 - 1.0) * 8.0) / btns.len() as f32;
        for (k, (ic, label, a)) in btns.into_iter().enumerate() {
            let r = Rect::from_xywh(16.0 + k as f32 * (bw + 8.0), y, bw, 64.0);
            ui::rrect(c, r, 16.0, self.theme.c("background-surface-high"));
            self.icons.draw(c, ic, r.center_x() - 12.0, r.top + 10.0, 24.0, self.theme.c("interactive-text-default"));
            ui::label_centered(c, &self.text, label, Rect::from_xywh(r.left + 1.0, r.top + 38.0, r.width() - 2.0, 18.0), self.st(11.0, 600, "text-default"), Some(1));
            if let Some(a) = a { self.hits.push((r, a)); }
        }
        y += 64.0 + 24.0;
        // carte : messages épinglés, membres
        let rows: Vec<(&str, String, Option<Action>)> = vec![
            ("PinIcon", "Messages épinglés".into(), Some(Action::Ct(CtAction::OpenPins(chid)))),
            ("GroupIcon", if ch.guild_id.is_some() { "Membres".into() } else { "Membres du groupe".into() }, ch.guild_id.map(|g| Action::Guild(super::guild::GA::MembresSalon(g, chid)))),
        ];
        let rows: Vec<_> = rows.into_iter().filter(|(ic, _, _)| ch.kind != ChannelType::Dm || *ic == "PinIcon").collect();
        let card = Rect::from_xywh(16.0, y, w - 32.0, rows.len() as f32 * 56.0);
        ui::rrect(c, card, 16.0, self.theme.c("background-surface-high"));
        for (i, (ic, label, a)) in rows.iter().enumerate() {
            let ry = y + i as f32 * 56.0;
            if i > 0 { ui::fill(c, Rect::from_xywh(56.0, ry, w - 72.0, 0.8), self.theme.c("background-mod-subtle")); }
            self.icons.draw(c, ic, 32.0, ry + 16.0, 24.0, self.theme.c("interactive-text-default"));
            ui::label_vc(c, &self.text, label, 68.0, ry, 56.0, self.st(16.0, 500, "text-strong"), w - 140.0);
            self.icons.draw(c, "ChevronSmallRightIcon", w - 48.0, ry + 16.0, 24.0, self.theme.c("icon-muted"));
            if let Some(a) = a { self.hits.push((Rect::from_xywh(16.0, ry, w - 32.0, 56.0), a.clone())); }
        }
    }

    /// Carte d'un message (épinglés, résultats de recherche) ; renvoie sa hauteur.
    pub(crate) fn msg_card(&mut self, c: &Canvas, m: &Message, y: f32, sub: Option<String>) -> f32 {
        let w = self.w;
        let x = 16.0;
        let cw = w - 32.0;
        let tx = x + 12.0 + 40.0 + 12.0;
        let tw = cw - (tx - x) - 12.0;
        // contenu : texte (markdown en ligne), puis pièces jointes et embeds résumés
        let mut body = m.content.clone();
        if body.trim().is_empty() {
            body = if let Some(a) = m.attachments.first() { format!("📎 {}", a.filename) }
                else if let Some(e) = m.embeds.first() { e.title.clone().or_else(|| e.description.clone()).unwrap_or_default() }
                else if let Some(p) = &m.poll { format!("📊 {}", p.question.text.clone().unwrap_or_default()) }
                else if !m.sticker_items.is_empty() { format!("Autocollant : {}", m.sticker_items[0].name) } else { String::new() };
        }
        super::msgparts::emoji_reset();
        let base = Style::new(15.0, 400, self.theme.c("text-default")).lh(21.0);
        let runs = markdown::inline(&body);
        let p = self.runs_para(&runs, base, tw.max(1.0), m.id.0 ^ 0x5eed);
        let ph = p.height().min(21.0 * 8.0);
        let mut parts: Vec<Part> = vec![];
        let ptop = 36.0;
        self.emoji_parts(&p, tx, ptop, &mut parts);
        let ch = (ptop + ph + 14.0).max(40.0 + 24.0) + if sub.is_some() { 20.0 } else { 0.0 };
        let r = Rect::from_xywh(x, y, cw, ch);
        ui::rrect(c, r, 16.0, self.theme.c("background-surface-high"));
        let u = self.store.users.get(&m.author.id).cloned().unwrap_or_else(|| m.author.clone());
        self.avatar(c, &u, x + 12.0, y + 14.0, 40.0, false);
        let nw = self.draw_display_name(c, &u, tx, y + 30.0, 16.0, tw * 0.6);
        let ts = self.clock.message_stamp(time::parse_iso(&m.timestamp).unwrap_or(m.id.timestamp_ms() as i64));
        ui::label_bl(c, &self.text, &ts, tx + nw + 6.0, y + 30.0, self.st(12.0, 500, "text-muted"), (tw - nw - 6.0).max(1.0));
        c.save();
        c.clip_rect(Rect::from_xywh(tx, y + ptop, tw, ph), None, true);
        p.paint(c, (tx, y + ptop));
        for part in &parts { self.paint_part(c, part, y); }
        c.restore();
        if let Some(s) = sub { ui::label_bl(c, &self.text, &s, tx, y + ch - 12.0, self.st(12.0, 500, "text-muted"), tw); }
        self.hits.push((r, Action::Ct(CtAction::Jump { ch: m.channel_id, msg: m.id })));
        ch
    }

    /// Liste des messages épinglés.
    fn draw_pins(&mut self, c: &Canvas, chid: Id, _top_layer: bool) {
        let (w, h) = (self.w, self.h);
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), self.theme.c("background-base-lower"));
        let top = self.inset_top;
        let list_top = top + HDR;
        let bottom = h - self.inset_bottom;
        c.save();
        c.clip_rect(Rect::from_xywh(0.0, list_top, w, bottom - list_top), None, true);
        let mut y = list_top + 12.0 - self.ct.sc.offset;
        let start = y;
        match self.store.pins.get(&chid).cloned() {
            None => {
                for k in 0..4 {
                    let yy = y + k as f32 * 96.0;
                    ui::rrect(c, Rect::from_xywh(16.0, yy, w - 32.0, 84.0), 16.0, self.theme.c("background-surface-high"));
                    ui::circle(c, 48.0, yy + 34.0, 20.0, self.theme.c("background-mod-subtle"));
                    ui::rrect(c, Rect::from_xywh(76.0, yy + 18.0, 110.0, 12.0), 6.0, self.theme.c("background-mod-subtle"));
                    ui::rrect(c, Rect::from_xywh(76.0, yy + 44.0, w - 140.0, 12.0), 6.0, self.theme.c("background-mod-subtle"));
                }
            }
            Some(None) => { ui::label_centered(c, &self.text, "Impossible de charger les messages épinglés.", Rect::from_xywh(32.0, list_top + 120.0, w - 64.0, 60.0), self.st(16.0, 500, "text-muted"), Some(3)); }
            Some(Some(list)) if list.is_empty() => {
                let cy = list_top + 120.0;
                ui::circle(c, w / 2.0, cy + 40.0, 40.0, self.theme.c("background-mod-subtle"));
                self.icons.draw(c, "PinIcon", w / 2.0 - 20.0, cy + 20.0, 40.0, self.theme.c("icon-muted"));
                ui::label_centered(c, &self.text, "Aucun message épinglé", Rect::from_xywh(24.0, cy + 100.0, w - 48.0, 26.0), self.st(18.0, 700, "text-strong"), Some(1));
                ui::label_centered(c, &self.text, "Ce salon n'a aucun message épinglé... pour l'instant.", Rect::from_xywh(32.0, cy + 132.0, w - 64.0, 44.0), self.st(14.0, 500, "text-muted"), Some(3));
            }
            Some(Some(list)) => {
                for m in &list {
                    let hgt = if y > bottom + 400.0 { 100.0 } else { self.msg_card(c, m, y, None) };
                    y += hgt + 10.0;
                }
            }
        }
        self.ct.sc.max = (y + self.ct.sc.offset - start - (bottom - list_top) + 24.0).max(0.0);
        c.restore();
        self.ct_header(c, "Messages épinglés", None);
    }
}
