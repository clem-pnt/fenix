//! Interactions sur les messages, comme l'appli mobile : appui long -> feuille d'actions (réactions
//! rapides, répondre, modifier, copier, marquer comme non lu, supprimer), barre de réponse ou de
//! modification au-dessus du compositeur, sélecteur d'emojis (réactions et saisie).
use super::*;
use skia_safe::Point;
use std::sync::OnceLock;


static EMOJIS: &str = include_str!("../../../assets/emojis.txt");

/// Catégories d'emojis Unicode (assets/emojis.txt, généré par tools/gen_emojis.py) : (titre, [(emoji, nom)]).
fn unicode_sections() -> &'static Vec<(&'static str, Vec<(&'static str, &'static str)>)> {
    static S: OnceLock<Vec<(&'static str, Vec<(&'static str, &'static str)>)>> = OnceLock::new();
    S.get_or_init(|| {
        let mut out: Vec<(&'static str, Vec<(&'static str, &'static str)>)> = vec![];
        for line in EMOJIS.lines() {
            if let Some(t) = line.strip_prefix("@@") { out.push((t, vec![])); }
            else if let Some((e, n)) = line.split_once('\t') { if let Some(l) = out.last_mut() { l.1.push((e, n)); } }
        }
        out
    })
}

fn cat_icon(t: &str) -> &'static str {
    match t {
        "Personnes" => "EmojiSlightlySmilingFaceIcon", "Nature" => "NatureIcon", "Nourriture" => "FoodIcon",
        "Activités" => "GameControllerIcon", "Voyages" => "BicycleIcon", "Objets" => "ObjectIcon",
        "Symboles" => "HeartIcon", "Drapeaux" => "FlagIcon", "Fréquemment utilisés" => "ClockIcon", _ => "ReactionIcon",
    }
}

/// Réactions rapides proposées par défaut (complétées par les emojis récents).
const QUICK: [&str; 6] = ["👍", "❤️", "😂", "😮", "😢", "🔥"];
const LONG_PRESS_MS: u128 = 420;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PickFor { React { ch: Id, msg: Id }, Composer }

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Compose { None, Reply { ch: Id, msg: Id }, Edit { ch: Id, msg: Id } }

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum UxAction {
    Close, QuickReact(String), OpenPicker(PickFor),
    /// Emoji choisi : identifiant de réaction (unicode ou nom:id) et texte à insérer.
    Pick { react: String, text: String },
    Cat(usize), Reply, Edit, Copy, CopyLink, MarkUnread, AskDelete, Delete, CancelCompose, TogglePing, FocusSearch,
    /// Épingler (vrai) ou retirer des messages épinglés (pins.rs).
    Pin(bool),
    /// Sélecteur de la barre d'écriture (picker.rs) : onglet, catégorie / « à la une » / GIF choisi, sticker choisi, saut de section.
    Tab(super::picker::PTab), GifCat(String), GifUne, Gif(String), StickerSend(Id), StickerSec(usize),
}

/// Une case du sélecteur.
#[derive(Clone)]
struct Cell { react: String, text: String, glyph: Option<&'static str>, img: Option<String> }

pub(crate) struct Ux {
    sheet: Option<(Id, Id)>,
    pub(crate) sheet_anim: Spring,
    picker: Option<PickFor>,
    pub picker_anim: Spring,
    pub picker_scroll: Scroll,
    pub search: String,
    confirm: Option<(Id, Id)>,
    pub compose: Compose,
    /// Bascule « @ ACTIVÉ / DÉSACTIVÉ » de la réponse en cours (désactivée d'office pour son propre message ; supposé).
    pub reply_ping: bool,
    /// Zones des messages affichés à la dernière image : (zone, salon, message).
    pub msg_hits: Vec<(Rect, Id, Id)>,
    pub long_fired: bool,
    recent: Vec<String>,
    glyphs: HashMap<&'static str, Paragraph>,
    /// Salon marqué comme non lu : plus d'accusé automatique tant qu'il reste affiché.
    pub no_ack: Option<Id>,
    section_tops: Vec<f32>,
    pub sel: super::picker::Sel,
    /// Filtre de la liste des MP : 0 tous, 1 non lus, 2 groupes.
    pub filtre_mp: u8,
}

impl Default for Ux {
    fn default() -> Self {
        Ux { sheet: None, sheet_anim: Spring::new(0.0), picker: None, picker_anim: Spring::new(0.0), picker_scroll: Scroll::default(),
            search: String::new(), confirm: None, compose: Compose::None, reply_ping: true, msg_hits: vec![], long_fired: false, recent: vec![],
            glyphs: HashMap::new(), no_ack: None, section_tops: vec![], sel: Default::default(), filtre_mp: 0 }
    }
}

fn contains(r: &Rect, x: f32, y: f32) -> bool { x >= r.left && x < r.right && y >= r.top && y < r.bottom }

impl App {
    pub(crate) fn ux_open(&self) -> bool { self.ux.sheet.is_some() || self.ux.picker.is_some() || self.ux.confirm.is_some() }
    pub(crate) fn ux_picker_open(&self) -> bool { self.ux.picker.is_some() && self.ux.picker_anim.target > 0.5 }

    /// Animations des feuilles et détection de l'appui long sur un message.
    pub(crate) fn ux_step(&mut self, dt: f32) -> bool {
        let mut anim = self.ux.sheet_anim.step(dt);
        anim |= self.ux.picker_anim.step(dt);
        anim |= self.ux.picker_scroll.step(dt);
        anim |= self.picker_step();
        if self.ux.sheet_anim.value == 0.0 && self.ux.sheet_anim.target == 0.0 { self.ux.sheet = None; }
        if self.ux.picker_anim.value == 0.0 && self.ux.picker_anim.target == 0.0 { self.ux.picker = None; }
        let held = self.ptr.as_ref().filter(|p| !p.moved && !self.ux.long_fired && p.target == ScrollTarget::Chat).map(|p| (p.sx, p.sy, p.t.elapsed().as_millis()));
        if let Some((x, y, ms)) = held {
            if !self.ux_open() {
                if ms >= LONG_PRESS_MS {
                    if let Some(&(_, ch, m)) = self.ux.msg_hits.iter().find(|(r, _, _)| contains(r, x, y)) {
                        self.ux.long_fired = true;
                        self.sc_chat.dragging = false;
                        self.open_sheet(ch, m);
                        anim = true;
                    }
                } else { anim = true; }
            }
        }
        self.ux.msg_hits.clear();
        anim
    }

    pub(crate) fn ux_settle(&mut self) {
        for s in [&mut self.ux.sheet_anim, &mut self.ux.picker_anim] { s.value = s.target; s.vel = 0.0; }
        if self.ux.sheet_anim.target == 0.0 { self.ux.sheet = None; }
        if self.ux.picker_anim.target == 0.0 { self.ux.picker = None; }
    }
    pub(crate) fn open_sheet(&mut self, ch: Id, msg: Id) {
        self.focus = Focus::None;
        self.ux.sheet = Some((ch, msg));
        self.ux.sheet_anim.value = 0.0; self.ux.sheet_anim.target = 1.0;
    }
    fn open_picker(&mut self, f: PickFor) {
        self.focus = Focus::None;
        self.ux.sheet_anim.target = 0.0;
        self.ux.picker = Some(f);
        self.ux.search.clear();
        self.ux.picker_scroll = Scroll::default();
        self.picker_reset();
        self.ux.picker_anim.value = 0.0; self.ux.picker_anim.target = 1.0;
    }
    pub(crate) fn ux_close_picker(&mut self) {
        self.ux.picker_anim.target = 0.0;
        if self.focus == Focus::Search { self.focus = Focus::None; }
    }
    /// Ferme la surimpression du dessus ; faux s'il n'y en avait pas (retour Android).
    pub(crate) fn ux_back(&mut self) -> bool {
        if self.ux.confirm.take().is_some() { return true; }
        if self.ux.picker.is_some() && self.ux.picker_anim.target > 0.0 {
            if self.focus == Focus::Search { self.focus = Focus::None; return true; }
            if self.ux.sel.tab == super::picker::PTab::Gif && self.ux.sel.view != super::picker::GifView::Cats {
                self.ux.search.clear(); self.ux.sel.typed_q.clear(); self.ux.sel.asked_q.clear(); self.ux.sel.view = super::picker::GifView::Cats; self.ux.picker_scroll = Scroll::default(); return true;
            }
            self.ux.picker_anim.target = 0.0; return true;
        }
        if self.ux.sheet.is_some() && self.ux.sheet_anim.target > 0.0 { self.ux.sheet_anim.target = 0.0; return true; }
        if self.ux.compose != Compose::None && self.chat.is_some() {
            if matches!(self.ux.compose, Compose::Edit { .. }) { self.composer.clear(); }
            self.ux.compose = Compose::None; return true;
        }
        false
    }

    fn find_msg(&self, ch: Id, msg: Id) -> Option<Message> {
        self.store.messages.get(&ch).and_then(|c| c.list.iter().find(|m| m.id == msg).cloned())
    }
    fn is_mine(&self, m: &Message) -> bool { self.store.me.as_ref().map(|u| u.id == m.author.id).unwrap_or(false) }
    fn touch(&mut self, ch: Id) {
        self.store.version += 1;
        if let Some(c) = self.store.messages.get_mut(&ch) { c.version += 1; }
    }
    fn remember_emoji(&mut self, e: &str) {
        self.ux.recent.retain(|x| x != e);
        self.ux.recent.insert(0, e.to_string());
        self.ux.recent.truncate(24);
    }

    pub(crate) fn ux_act(&mut self, a: UxAction) {
        let target = self.ux.sheet;
        match a {
            UxAction::Close => { self.ux.confirm = None; self.ux.sheet_anim.target = 0.0; self.ux.picker_anim.target = 0.0; if self.focus == Focus::Search { self.focus = Focus::None; } }
            UxAction::QuickReact(e) => {
                if let Some((ch, msg)) = target {
                    let me = self.find_msg(ch, msg).map(|m| m.reactions.iter().any(|r| r.me && r.emoji.name.as_deref() == Some(e.as_str()) && r.emoji.id.is_none())).unwrap_or(false);
                    self.cmd(Command::React { channel: ch, message: msg, emoji: e.clone(), add: !me });
                    self.remember_emoji(&e);
                }
                self.ux.sheet_anim.target = 0.0;
            }
            UxAction::OpenPicker(f) => self.open_picker(f),
            UxAction::Pick { react, text } => {
                match self.ux.picker {
                    Some(PickFor::React { ch, msg }) => {
                        self.cmd(Command::React { channel: ch, message: msg, emoji: react.clone(), add: true });
                        self.ux.picker_anim.target = 0.0;
                        if self.focus == Focus::Search { self.focus = Focus::None; }
                    }
                    Some(PickFor::Composer) => self.composer.push_str(&text),
                    None => {}
                }
                self.remember_emoji(&react);
            }
            UxAction::Cat(i) => {
                if let Some(t) = self.ux.section_tops.get(i) { self.ux.picker_scroll.offset = t.min(self.ux.picker_scroll.max); self.ux.picker_scroll.vel = 0.0; }
            }
            UxAction::Reply => {
                if let Some((ch, msg)) = target {
                    self.ux.reply_ping = !self.find_msg(ch, msg).map(|m| self.is_mine(&m)).unwrap_or(false);
                    self.ux.compose = Compose::Reply { ch, msg }; self.focus = Focus::Composer; }
                self.ux.sheet_anim.target = 0.0;
            }
            UxAction::Edit => {
                if let Some((ch, msg)) = target {
                    if let Some(m) = self.find_msg(ch, msg) { self.composer = m.content.clone(); self.ux.compose = Compose::Edit { ch, msg }; self.focus = Focus::Composer; }
                }
                self.ux.sheet_anim.target = 0.0;
            }
            UxAction::Copy => {
                if let Some(m) = target.and_then(|(ch, msg)| self.find_msg(ch, msg)) { self.copy_request = Some(m.content.clone()); }
                self.ux.sheet_anim.target = 0.0;
            }
            UxAction::CopyLink => {
                if let Some((ch, msg)) = target {
                    let g = self.store.channel(ch).and_then(|c| c.guild_id).map(|g| g.0.to_string()).unwrap_or_else(|| "@me".into());
                    self.copy_request = Some(format!("{}/channels/{g}/{}/{}", self.cfg.cdn, ch.0, msg.0));
                }
                self.ux.sheet_anim.target = 0.0;
            }
            UxAction::MarkUnread => {
                if let Some((ch, msg)) = target {
                    // le message choisi devient le premier non lu : accusé manuel sur le précédent
                    let prev = self.store.messages.get(&ch).and_then(|c| {
                        let i = c.list.iter().position(|m| m.id == msg)?;
                        Some(if i > 0 { c.list[i - 1].id } else { Id(msg.0 - 1) })
                    }).unwrap_or(Id(msg.0 - 1));
                    self.store.last_read.insert(ch, prev);
                    self.ux.no_ack = Some(ch);
                    self.cmd(Command::MarkUnread { channel: ch, message: prev });
                    self.touch(ch);
                }
                self.ux.sheet_anim.target = 0.0;
            }
            UxAction::AskDelete => { self.ux.confirm = target; self.ux.sheet_anim.target = 0.0; }
            UxAction::Delete => {
                if let Some((ch, msg)) = self.ux.confirm.take() {
                    self.cmd(Command::DeleteMessage { channel: ch, message: msg });
                    if let Some(c) = self.store.messages.get_mut(&ch) { c.list.retain(|m| m.id != msg); }
                    if let Compose::Reply { msg: r, .. } | Compose::Edit { msg: r, .. } = self.ux.compose { if r == msg { self.ux.compose = Compose::None; } }
                    self.touch(ch);
                }
            }
            UxAction::TogglePing => self.ux.reply_ping = !self.ux.reply_ping,
            UxAction::CancelCompose => {
                if matches!(self.ux.compose, Compose::Edit { .. }) { self.composer.clear(); }
                self.ux.compose = Compose::None;
            }
            UxAction::FocusSearch => self.focus = Focus::Search,
            a @ (UxAction::Tab(_) | UxAction::GifCat(_) | UxAction::GifUne | UxAction::Gif(_) | UxAction::StickerSend(_) | UxAction::StickerSec(_)) => self.picker_act(a),
            UxAction::Pin(p) => {
                if let Some((ch, msg)) = target { self.ct_pin(ch, msg, p); }
                self.ux.sheet_anim.target = 0.0;
            }
        }
    }

    /// Envoi en mode modification : met à jour le message (affichage immédiat). Vrai si traité.
    pub(crate) fn ux_send_edit(&mut self, ch: Id, content: &str) -> bool {
        let Compose::Edit { ch: ech, msg } = self.ux.compose else { return false };
        if ech != ch { return false; }
        self.ux.compose = Compose::None;
        let changed = self.find_msg(ch, msg).map(|m| m.content != content).unwrap_or(false);
        if changed {
            if let Some(m) = self.store.messages.get_mut(&ch).and_then(|c| c.list.iter_mut().find(|m| m.id == msg)) {
                m.content = content.to_string();
                m.edited_timestamp = Some(time::iso_now());
            }
            self.touch(ch);
            self.cmd(Command::EditMessage { channel: ch, message: msg, content: content.to_string() });
        }
        true
    }
    /// Message auquel on répond dans ce salon (consommé par l'envoi).
    pub(crate) fn ux_take_reply(&mut self, ch: Id) -> Option<Message> {
        let Compose::Reply { ch: rch, msg } = self.ux.compose else { return None };
        if rch != ch { return None; }
        self.ux.compose = Compose::None;
        self.find_msg(ch, msg)
    }
    /// Le message local en attente affiche la citation tout de suite.
    pub(crate) fn ux_mark_local_reply(&mut self, ch: Id, r: &Message) {
        if let Some(m) = self.store.messages.get_mut(&ch).and_then(|c| c.list.last_mut()) {
            m.kind = 19;
            m.referenced_message = Some(Box::new(r.clone()));
            m.message_reference = Some(MessageReference { message_id: Some(r.id), channel_id: Some(ch), guild_id: None, kind: 0 });
        }
        self.touch(ch);
    }

    // ------------------------------------------------------------------ compositeur

    pub(crate) fn compose_bar_h(&self, chid: Id) -> f32 {
        match self.ux.compose { Compose::Reply { ch, .. } | Compose::Edit { ch, .. } if ch == chid => 36.0, _ => 0.0 }
    }
    /// Bandeau « Réponse à … » / « Modification du message » posé au-dessus de la pilule de saisie.
    pub(crate) fn draw_compose_bar(&mut self, c: &Canvas, chid: Id, pill_top: f32) {
        let hgt = self.compose_bar_h(chid);
        if hgt == 0.0 { return; }
        let w = self.w;
        // languette posée sur la barre de saisie : surface, trait, coins hauts arrondis
        let r = Rect::from_xywh(10.0, pill_top - hgt - 2.0, w - 20.0, hgt);
        ui::rrect_radii(c, r, [14.0, 14.0, 4.0, 4.0], self.theme.c("ig-surface"));
        ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), 6.0, 1.0, self.theme.c("ig-line"));
        let (muted, strong) = (self.st(12.5, 500, "text-muted"), self.st(12.5, 700, "text-strong"));
        let mut x = r.left + 12.0;
        let mut fin = r.right - 44.0;
        match self.ux.compose {
            Compose::Reply { ch, msg } => {
                // à droite : bascule de mention, séparateur fin puis croix (positions mesurées à 3.43 px/dp)
                let (txt, col) = if self.ux.reply_ping { ("@ ACTIVÉ", self.theme.c("ig-accent")) } else { ("@ DÉSACTIVÉ", self.theme.c("text-muted")) };
                let st = Style::new(12.0, 700, col);
                let (tw, _) = ui::measure(&self.text, txt, st);
                let sep_x = r.right - 42.0;
                let tx = sep_x - 14.6 - tw;
                ui::label_vc(c, &self.text, txt, tx, r.top, hgt - 1.0, st, tw + 2.0);
                self.hits.push((Rect::from_ltrb(tx - 6.0, r.top, sep_x, r.bottom), Action::Ux(UxAction::TogglePing)));
                ui::fill(c, Rect::from_xywh(sep_x, r.top + 9.0, 1.0, hgt - 19.0), self.theme.c("ig-line"));
                fin = tx - 6.0;
                let name = self.find_msg(ch, msg).map(|m| self.store.users.get(&m.author.id).unwrap_or(&m.author).display_name().to_string()).unwrap_or_default();
                let ic = if self.icons.has("ArrowAngleLeftUpIcon") { "ArrowAngleLeftUpIcon" } else { "ChatIcon" };
                self.icons.draw(c, ic, x, r.top + (hgt - 15.0) / 2.0, 15.0, self.theme.c("ig-accent"));
                x += 21.0;
                x += ui::label_vc(c, &self.text, "Réponse à", x, r.top, hgt - 1.0, muted, fin - x) + 4.0;
                ui::label_vc(c, &self.text, &name, x, r.top, hgt - 1.0, strong, (fin - x).max(20.0));
            }
            Compose::Edit { .. } => {
                self.icons.draw(c, "PencilIcon", x, r.top + 9.0, 16.0, self.theme.c("ig-accent"));
                ui::label_vc(c, &self.text, "Modification du message", x + 26.0, r.top, hgt - 1.0, muted, r.width() - 80.0);
            }
            Compose::None => {}
        }
        let _ = fin;
        // croix dans un rond gris (rayon ~6.7 dp, centre à ~20 dp du bord droit)
        let (cx, cy) = (r.right - 20.4, r.top + (hgt - 1.0) / 2.0);
        self.icons.draw(c, "XSmallIcon", cx - 8.0, cy - 8.0, 16.0, self.theme.c("ig-muted"));
        self.hits.push((Rect::from_xywh(r.right - 44.0, r.top, 44.0, hgt), Action::Ux(UxAction::CancelCompose)));
    }

    // ------------------------------------------------------------------ surimpressions

    pub(crate) fn draw_ux(&mut self, c: &Canvas) {
        if !self.ux_open() { return; }
        if self.ux.sheet.is_some() { self.draw_sheet(c); }
        if self.ux.picker.is_some() { self.draw_picker(c); }
        if self.ux.confirm.is_some() { self.draw_confirm(c); }
    }

    fn scrim(&mut self, c: &Canvas, p: f32) {
        let (w, h) = (self.w, self.h);
        self.hits.clear();
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb((p.clamp(0.0, 1.0) * 140.0) as u8, 0, 0, 0));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Ux(UxAction::Close)));
    }

    /// Feuille d'appui long : réactions rapides en pastille au-dessus, actions principales en tuiles,
    /// autres actions en liste, « Supprimer » isolé en rouge. Seules les actions existantes sont proposées.
    fn draw_sheet(&mut self, c: &Canvas) {
        let Some((ch, msg)) = self.ux.sheet else { return };
        let Some(m) = self.find_msg(ch, msg) else { self.ux.sheet = None; return };
        let w = self.w;
        let p = self.ux.sheet_anim.value;
        let mine = self.is_mine(&m);
        let editable = mine && matches!(m.kind, 0 | 19);
        let systeme = super::msgparts::is_system(m.kind);
        let epingle = (if m.pinned { "Désépingler" } else { "Épingler" }, UxAction::Pin(!m.pinned));
        // tuiles : (icône, libellé, action)
        let mut tuiles: Vec<(&str, &str, UxAction)> = vec![("ArrowAngleLeftUpIcon", "Répondre", UxAction::Reply)];
        if editable { tuiles.push(("PencilIcon", "Modifier", UxAction::Edit)); }
        if !m.content.is_empty() { tuiles.push(("CopyIcon", "Copier", UxAction::Copy)); }
        let mut liste: Vec<(&str, &str, UxAction)> = vec![];
        if !systeme {
            if tuiles.len() < 4 { tuiles.push(("PinIcon", epingle.0, epingle.1)); }
            else { liste.push(("PinIcon", if m.pinned { "Retirer des messages épinglés" } else { "Épingler dans le salon" }, epingle.1)); }
        }
        liste.push(("ChatIcon", "Marquer comme non lu", UxAction::MarkUnread));
        liste.push(("LinkIcon", "Copier le lien du message", UxAction::CopyLink));
        const ROW: f32 = 48.0;
        const TUILE: f32 = 72.0;
        let content_h = 22.0 + TUILE + 10.0 + liste.len() as f32 * ROW + if mine { 10.0 + ROW } else { 0.0 } + 22.0;
        let top = self.tiroir_cadre(c, super::tiroir::Cle::Actions, p, super::tiroir::Dim::fixe(content_h + self.inset_bottom), 0.0, Action::Ux(UxAction::Close), Action::Ux(UxAction::Cat(usize::MAX)), self.theme.c("ig-surface"), 30.0);
        // tuiles
        let n = tuiles.len() as f32;
        let tw = (w - 28.0 - (n - 1.0) * 8.0) / n;
        let ty = top + 22.0;
        for (i, (icon, label, a)) in tuiles.into_iter().enumerate() {
            let r = Rect::from_xywh(14.0 + i as f32 * (tw + 8.0), ty, tw, TUILE);
            self.fond_secondaire(c, r, 18.0);
            self.icons.draw(c, icon, r.center_x() - 10.5, r.top + 13.0, 21.0, self.theme.c("ig-accent"));
            ui::label_centered(c, &self.text, label, Rect::from_xywh(r.left + 4.0, r.top + 42.0, r.width() - 8.0, 18.0), Style::new(12.0, 600, self.theme.c("ig-soft")), Some(1));
            self.hits.push((r, Action::Ux(a)));
        }
        // liste
        let mut y = ty + TUILE + 10.0;
        let groupe = |app: &mut App, c: &Canvas, y: f32, lignes: Vec<(&str, &str, UxAction)>, danger: bool| -> f32 {
            let gr = Rect::from_xywh(14.0, y, w - 28.0, lignes.len() as f32 * ROW);
            app.fond_secondaire(c, gr, 18.0);
            for (i, (icon, label, a)) in lignes.into_iter().enumerate() {
                let rr = Rect::from_xywh(gr.left, y + i as f32 * ROW, gr.width(), ROW);
                if i > 0 { ui::fill(c, Rect::from_xywh(rr.left, rr.top, rr.width(), 1.0), app.theme.c("ig-line")); }
                let col = app.theme.c(if danger { "ig-red" } else { "ig-soft" });
                app.icons.draw(c, icon, rr.left + 14.0, rr.center_y() - 9.5, 19.0, col);
                let tc = app.theme.c(if danger { "ig-red" } else { "ig-text" });
                ui::label_vc(c, &app.text, label, rr.left + 46.0, rr.top, ROW, Style::new(14.5, 500, tc), rr.width() - 58.0);
                app.hits.push((rr, Action::Ux(a)));
            }
            gr.bottom
        };
        y = groupe(self, c, y, liste, false);
        if mine { groupe(self, c, y + 10.0, vec![("TrashIcon", "Supprimer", UxAction::AskDelete)], true); }
        // réactions rapides : pastille flottante au-dessus de la feuille
        let mut quick: Vec<String> = self.ux.recent.iter().filter(|e| !e.contains(':')).take(5).cloned().collect();
        for q in QUICK { if quick.len() >= 5 { break; } if !quick.iter().any(|x| x == q) { quick.push(q.to_string()); } }
        let d = 40.0;
        let nq = quick.len() as f32 + 1.0;
        let pw = nq * d + (nq - 1.0) * 4.0 + 12.0;
        let pr = Rect::from_xywh(14.0, top - 14.0 - (d + 12.0), pw, d + 12.0);
        ui::shadow(c, pr, pr.height() / 2.0, Color::from_argb((p.clamp(0.0, 1.0) * 100.0) as u8, 0, 0, 0), 30.0, 10.0);
        ui::rrect(c, pr, pr.height() / 2.0, self.theme.c("ig-surface"));
        ui::stroke_rrect(c, pr.with_inset((0.5, 0.5)), pr.height() / 2.0, 1.0, self.theme.c("ig-line"));
        for (i, e) in quick.iter().enumerate() {
            let x = pr.left + 6.0 + i as f32 * (d + 4.0);
            let ry = pr.top + 6.0;
            let reacted = m.reactions.iter().any(|r| r.me && r.emoji.id.is_none() && r.emoji.name.as_deref() == Some(e.as_str()));
            if reacted {
                ui::circle(c, x + d / 2.0, ry + d / 2.0, d / 2.0, self.theme.c("ig-mention"));
                let mut k = skia_safe::Paint::default(); k.set_anti_alias(true); k.set_style(skia_safe::PaintStyle::Stroke); k.set_stroke_width(1.5); k.set_color(self.theme.c("ig-accent"));
                c.draw_circle((x + d / 2.0, ry + d / 2.0), d / 2.0 - 0.75, &k);
            }
            self.draw_glyph(c, e, x + d / 2.0, ry + d / 2.0, 22.0);
            self.hits.push((Rect::from_xywh(x, ry, d, d), Action::Ux(UxAction::QuickReact(e.clone()))));
        }
        let x = pr.left + 6.0 + (nq - 1.0) * (d + 4.0);
        let ry = pr.top + 6.0;
        ui::circle(c, x + d / 2.0, ry + d / 2.0, d / 2.0, self.theme.c("ig-surface2"));
        self.icons.draw(c, "ReactionIcon", x + d / 2.0 - 10.0, ry + d / 2.0 - 10.0, 20.0, self.theme.c("ig-muted"));
        self.hits.push((Rect::from_xywh(x, ry, d, d), Action::Ux(UxAction::OpenPicker(PickFor::React { ch, msg }))));
    }

    fn draw_confirm(&mut self, c: &Canvas) {
        let (w, h) = (self.w, self.h);
        self.scrim(c, 1.0);
        let cw = (w - 32.0).min(400.0);
        let body = text::simple(&self.text, "Es-tu sûr(e) de vouloir supprimer ce message ?", self.st(16.0, 400, "text-default"), cw - 48.0, Some(4), TextAlign::Center);
        let ch = 24.0 + 28.0 + 12.0 + body.height() + 24.0 + 44.0 + 12.0 + 44.0 + 20.0;
        let r = Rect::from_xywh((w - cw) / 2.0, (h - ch) / 2.0, cw, ch);
        ui::rrect(c, r, 22.0, self.theme.c("ig-surface"));
        ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), 22.0, 1.0, self.theme.c("ig-line"));
        self.hits.push((r, Action::Ux(UxAction::Cat(usize::MAX))));
        ui::label_centered(c, &self.text, "Supprimer le message", Rect::from_xywh(r.left + 16.0, r.top + 24.0, cw - 32.0, 28.0), self.st(19.0, 700, "text-strong"), Some(1));
        body.paint(c, Point::new(r.left + 24.0, r.top + 64.0));
        let by = r.top + 64.0 + body.height() + 24.0;
        let (bg, fg) = (self.theme.c("control-critical-primary-background-default"), self.theme.c("control-critical-primary-text-default"));
        ui::rrect(c, Rect::from_xywh(r.left + 20.0, by, cw - 40.0, 44.0), 14.0, bg);
        ui::label_centered(c, &self.text, "Supprimer", Rect::from_xywh(r.left + 20.0, by, cw - 40.0, 44.0), Style::new(16.0, 600, fg), Some(1));
        self.hits.push((Rect::from_xywh(r.left + 20.0, by, cw - 40.0, 44.0), Action::Ux(UxAction::Delete)));
        let (bg2, fg2) = (self.theme.c("control-secondary-background-default"), self.theme.c("control-secondary-text-default"));
        self.fond_bouton(c, Rect::from_xywh(r.left + 20.0, by + 56.0, cw - 40.0, 44.0), 14.0, bg2);
        ui::label_centered(c, &self.text, "Annuler", Rect::from_xywh(r.left + 20.0, by + 56.0, cw - 40.0, 44.0), Style::new(16.0, 600, fg2), Some(1));
        self.hits.push((Rect::from_xywh(r.left + 20.0, by + 56.0, cw - 40.0, 44.0), Action::Ux(UxAction::Close)));
    }

    /// Emoji Unicode centré sur (cx, cy) (paragraphes gardés en cache).
    fn draw_glyph(&mut self, c: &Canvas, e: &str, cx: f32, cy: f32, size: f32) {
        // les emojis du sélecteur sont 'static ; les autres (récents) passent par la liste pour retrouver leur référence
        let key: Option<&'static str> = unicode_sections().iter().flat_map(|s| s.1.iter()).find(|(x, _)| *x == e).map(|(x, _)| *x)
            .or_else(|| QUICK.iter().find(|x| **x == e).copied());
        let st = Style::new(size, 400, Color::WHITE);
        match key {
            Some(k) if (size - 28.0).abs() < 0.01 => {
                if !self.ux.glyphs.contains_key(k) { let p = text::simple(&self.text, k, st, size * 3.0, Some(1), TextAlign::Left); self.ux.glyphs.insert(k, p); }
                let p = &self.ux.glyphs[k];
                p.paint(c, Point::new(cx - p.max_intrinsic_width() / 2.0, cy - p.height() / 2.0));
            }
            _ => {
                let p = text::simple(&self.text, e, st, size * 3.0, Some(1), TextAlign::Left);
                p.paint(c, Point::new(cx - p.max_intrinsic_width() / 2.0, cy - p.height() / 2.0));
            }
        }
    }

    pub(super) fn emoji_url(&self, id: Id, animated: bool) -> String {
        format!("{}/emojis/{}.{}", self.cfg.cdn, id.0, if animated { "gif" } else { "png" })
    }

    /// Dessine un emoji personnalisé dans `r` (animé s'il l'est et que la lecture automatique est active).
    /// Réclame un redessin tant qu'il est visible et animé (`animation_visible`) ; point d'entrée unique
    /// pour tout emoji hors paragraphes. Renvoie faux tant que l'image n'est pas chargée.
    pub(crate) fn dessiner_emoji(&mut self, c: &Canvas, id: Id, animated: bool, r: Rect) -> bool {
        let url = self.emoji_url(id, animated);
        match self.image_visible(c, r, &url) {
            Some(img) => { ui::image_rrect(c, &img, r, 0.0); true }
            None => false,
        }
    }

    /// Sections du sélecteur : récents, emojis du serveur courant, catégories Unicode (ou résultats).
    fn picker_sections(&self) -> Vec<(String, &'static str, Vec<Cell>)> {
        let uni = |e: &'static str| Cell { react: e.into(), text: e.into(), glyph: Some(e), img: None };
        let guild = self.chat.and_then(|c| self.store.channel(c)).and_then(|c| c.guild_id).and_then(|g| self.store.guild(g)).cloned();
        let custom = |em: &Emoji| -> Option<Cell> {
            let id = em.id?; let name = em.name.clone().unwrap_or_default(); let anim = em.animated;
            Some(Cell { react: format!("{name}:{}", id.0), text: format!("<{}:{name}:{}>", if anim { "a" } else { "" }, id.0), glyph: None, img: Some(self.emoji_url(id, anim)) })
        };
        let q = self.ux.search.trim().to_lowercase().replace(' ', "_");
        if !q.is_empty() {
            let mut cells: Vec<Cell> = vec![];
            if let Some(g) = &guild { cells.extend(g.emojis.iter().filter(|e| e.name.as_deref().unwrap_or("").to_lowercase().contains(&q)).filter_map(custom)); }
            for (_, list) in unicode_sections() { cells.extend(list.iter().filter(|(_, n)| n.contains(&q)).map(|(e, _)| uni(e))); }
            return vec![("Résultats".into(), "MagnifyingGlassIcon", cells)];
        }
        let mut out = vec![];
        let all: Vec<&'static str> = unicode_sections().iter().flat_map(|s| s.1.iter().map(|x| x.0)).collect();
        let recent: Vec<Cell> = self.ux.recent.iter().filter_map(|r| {
            if let Some(e) = all.iter().find(|e| **e == r.as_str()) { return Some(uni(e)); }
            let (name, id) = r.split_once(':')?;
            let id: u64 = id.parse().ok()?;
            let anim = guild.as_ref().and_then(|g| g.emojis.iter().find(|e| e.id == Some(Id(id)))).map(|e| e.animated).unwrap_or(false);
            custom(&Emoji { id: Some(Id(id)), name: Some(name.into()), animated: anim })
        }).collect();
        if !recent.is_empty() { out.push(("Fréquemment utilisés".to_string(), "ClockIcon", recent)); }
        if let Some(g) = &guild {
            let cells: Vec<Cell> = g.emojis.iter().filter_map(custom).collect();
            if !cells.is_empty() { out.push((g.name.clone(), "", cells)); }
        }
        for (t, list) in unicode_sections() { out.push((t.to_string(), cat_icon(t), list.iter().map(|(e, _)| uni(e)).collect())); }
        out
    }

    fn draw_picker(&mut self, c: &Canvas) {
        use super::picker::PTab;
        let (w, h) = (self.w, self.h);
        let p = self.ux.picker_anim.value;
        let bottom_pad = if self.keyboard > 0.0 { self.keyboard } else { self.inset_bottom };
        let composer = self.ux.picker == Some(PickFor::Composer);
        let tab = if composer { self.ux.sel.tab } else { PTab::Emoji };
        // la feuille monte jusque sous l'en-tête du salon (officiel : haut à ~87 dp sur 700)
        let full = if composer { h * 0.875 } else { (h * 0.62).max(360.0) + bottom_pad };
        let dim_t = super::tiroir::Dim::fixe(full);
        let fond_t = super::tiroir::fond(p, super::tiroir::Etat { ext: 0.0, decal: self.tiroir_decal(super::tiroir::Cle::Picker) }, dim_t);
        self.scrim(c, fond_t * 0.8);
        // geste commun : tout le contenu pour la grille d'émojis (qui défile), sinon seulement l'en-tête (les listes GIF et autocollants gardent leur défilement)
        let top = self.tiroir_haut(super::tiroir::Cle::Picker, p, dim_t, self.ux.picker_scroll.max, if tab == super::picker::PTab::Emoji { None } else { Some(if composer { 118.0 } else { 70.0 }) });
        let sr = Rect::from_xywh(0.0, top, w, h + 40.0 - top);
        ui::rrect_radii(c, sr, [16.0, 16.0, 0.0, 0.0], self.theme.c("mobile-expression-picker-background-default"));
        self.hits.push((sr, Action::Ux(UxAction::Cat(usize::MAX))));
        ui::rrect(c, Rect::from_xywh(w / 2.0 - 18.0, top + 8.0, 36.0, 4.0), 2.0, self.theme.c("background-mod-strong"));
        // onglets segmentés Émoji / GIF / Autocollants
        let mut y = top + 20.0;
        if composer {
            let bar = Rect::from_xywh(8.0, y, w - 16.0, 42.0);
            ui::rrect(c, bar, 12.0, self.theme.c("background-mod-subtle"));
            let tw = bar.width() / 3.0;
            for (i, (t, name)) in [(PTab::Emoji, "Émoji"), (PTab::Gif, "GIF"), (PTab::Stickers, "Autocollants")].into_iter().enumerate() {
                let r = Rect::from_xywh(bar.left + i as f32 * tw, bar.top, tw, bar.height());
                let on = t == tab;
                if on { ui::rrect(c, r.with_inset((3.0, 3.0)), 10.0, self.theme.c("background-mod-normal")); }
                ui::label_centered(c, &self.text, name, r, self.st(14.5, 600, if on { "text-strong" } else { "text-muted" }), Some(1));
                self.hits.push((r, Action::Ux(UxAction::Tab(t))));
            }
            y = bar.bottom + 8.0;
        } else { y += 2.0; }
        // recherche
        let sb = Rect::from_xywh(8.0, y, w - 16.0, 41.0);
        ui::stroke_rrect(c, sb, 8.0, 1.0, self.theme.c("background-mod-strong"));
        self.icons.draw(c, "MagnifyingGlassIcon", sb.left + 11.0, sb.top + 10.5, 20.0, self.theme.c("icon-muted"));
        let search = self.ux.search.clone();
        let placeholder = match tab { PTab::Emoji => "Trouve l'émoji parfait", PTab::Gif => "Rechercher sur Klipy", PTab::Stickers => "Trouver l'autocollant parfait" };
        let tw = if search.is_empty() {
            ui::label_vc(c, &self.text, placeholder, sb.left + 40.0, sb.top, 41.0, self.st(17.0, 400, "text-muted"), sb.width() - 56.0); 0.0
        } else { ui::label_vc(c, &self.text, &search, sb.left + 40.0, sb.top, 41.0, self.st(17.0, 400, "text-default"), sb.width() - 56.0) };
        if self.focus == Focus::Search && self.blink_on() { ui::fill(c, Rect::from_xywh(sb.left + 40.0 + tw + 1.0, sb.top + 10.0, 1.5, 21.0), self.theme.c("text-default")); }
        self.hits.push((sb, Action::Ux(UxAction::FocusSearch)));
        if tab != PTab::Emoji {
            let gtop = sb.bottom + 8.0;
            if tab == PTab::Gif { self.draw_gif_body(c, gtop, h - bottom_pad); }
            else { let bar_h = if search.is_empty() { 48.0 } else { 0.0 }; self.draw_sticker_body(c, gtop, h - bottom_pad - bar_h, bar_h); }
            return;
        }
        // grille
        let sections = self.picker_sections();
        let bar_h = if search.is_empty() { 48.0 } else { 0.0 };
        let gtop = sb.bottom + 8.0;
        let gbot = h - bottom_pad - bar_h;
        let cols = ((w - 16.0) / 42.6).round().max(4.0);
        let cell = (w - 16.0) / cols;
        c.save();
        c.clip_rect(Rect::from_xywh(0.0, gtop, w, (gbot - gtop).max(0.0)), None, true);
        let mut y = gtop - self.ux.picker_scroll.offset;
        let start = y;
        let mut tops = vec![];
        for (title, _, cells) in &sections {
            tops.push(y - start);
            if y + 30.0 > gtop && y < gbot { ui::label_vc(c, &self.text, title, 14.0, y, 26.0, self.st(16.0, 600, "text-default"), w - 28.0); }
            y += 26.0;
            let rows = (cells.len() as f32 / cols).ceil();
            for (i, cl) in cells.iter().enumerate() {
                let (r, k) = ((i as f32 / cols).floor(), i as f32 % cols);
                let cy = y + r * cell;
                if cy + cell < gtop || cy > gbot { continue; }
                let cx = 8.0 + k * cell;
                if let Some(g) = cl.glyph { self.draw_glyph(c, g, cx + cell / 2.0, cy + cell / 2.0, 30.0); }
                else if let Some(u) = &cl.img {
                    let s = 30.0; let rr = Rect::from_xywh(cx + (cell - s) / 2.0, cy + (cell - s) / 2.0, s, s);
                    if let Some(img) = self.image_visible(c, rr, u) { ui::image_rrect(c, &img, rr, 0.0); } else { ui::rrect(c, rr, 8.0, self.theme.c("background-mod-subtle")); }
                }
                let hit = Rect::from_xywh(cx, cy, cell, cell);
                let vis = Rect::from_xywh(0.0, gtop, w, gbot - gtop);
                if hit.bottom > vis.top && hit.top < vis.bottom { self.hits.push((hit, Action::Ux(UxAction::Pick { react: cl.react.clone(), text: cl.text.clone() }))); }
            }
            y += rows * cell + 10.0;
        }
        if sections.iter().all(|s| s.2.is_empty()) {
            ui::label_centered(c, &self.text, "Aucun emoji ne correspond à ta recherche.", Rect::from_xywh(32.0, gtop + 40.0, w - 64.0, 40.0), self.st(14.0, 500, "text-muted"), Some(2));
        }
        c.restore();
        self.ux.picker_scroll.max = (y - start - (gbot - gtop)).max(0.0);
        self.ux.section_tops = tops;
        // barre des catégories
        if bar_h > 0.0 {
            let by = gbot;
            ui::fill(c, Rect::from_xywh(0.0, by, w, 0.6), self.theme.c("background-mod-subtle"));
            let n = sections.len() as f32;
            let bw = (w - 16.0) / n.max(1.0);
            // catégorie affichée : dernière section dont le haut est passé
            let cur = self.ux.section_tops.iter().rposition(|t| *t <= self.ux.picker_scroll.offset + 1.0).unwrap_or(0);
            for (i, (_, icon, _)) in sections.iter().enumerate() {
                let x = 8.0 + i as f32 * bw;
                let col = self.theme.c(if i == cur { "interactive-text-active" } else { "icon-muted" });
                if i == cur { ui::rrect(c, Rect::from_xywh(x + bw / 2.0 - 18.0, by + 6.0, 36.0, 36.0), 18.0, self.theme.c("background-mod-normal")); }
                let ic = if icon.is_empty() { "ServerIcon" } else { icon };
                self.icons.draw(c, ic, x + bw / 2.0 - 11.0, by + 13.0, 22.0, col);
                self.hits.push((Rect::from_xywh(x, by, bw, bar_h), Action::Ux(UxAction::Cat(i))));
            }
        }
    }
}
