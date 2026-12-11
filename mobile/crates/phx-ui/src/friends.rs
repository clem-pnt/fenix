//! Écran Amis (carte Amis de l'onglet Vous, ou « Ajouter des amis » de l'accueil Messages) : recherche locale, carte des demandes,
//! amis groupés par initiale ; écran « Demandes d'amis » (Reçue(s) / Envoyé(s)) ; écran « Ajouter des amis ».
//! Les écrans sont poussés par-dessus l'accueil (sous le chat) ; la feuille de profil (profile.rs) passe au-dessus.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum RTab { #[default] Received, Sent }

/// Actions de l'écran Amis (enveloppées dans `Action::Friends`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum FA { Open, OpenPending, OpenRequests, CloseRequests, Close, Tab(RTab), OpenAdd, CloseAdd, Submit, Accept(Id), Remove(Id), Message(Id), Profile(Id), Appel, Reglages, OpenNouveau, CloseNouveau, NmMessage(Id), NmSoon, PurgeAsk, PurgeYes, PurgeNo, Noop }

/// Geste en cours sur un écran superposé (amis ou profil).
pub(crate) struct Touch { pub sx: f32, pub sy: f32, pub x: f32, pub y: f32, pub moved: bool, pub samples: Vec<(f32, std::time::Instant)> }
impl Touch {
    pub fn new(x: f32, y: f32) -> Touch { Touch { sx: x, sy: y, x, y, moved: false, samples: vec![(y, std::time::Instant::now())] } }
    /// Vitesse verticale (dp/s) sur les derniers échantillons.
    pub fn vel(&self) -> f32 {
        if self.samples.len() < 2 { return 0.0; }
        let (a, b) = (self.samples[0], *self.samples.last().unwrap());
        (b.0 - a.0) / b.1.duration_since(a.1).as_secs_f32().max(0.008)
    }
}

pub(crate) struct Friends {
    pub open: bool,
    pub anim: Spring,
    pub rtab: RTab,
    pub req_open: bool,
    pub req_anim: Spring,
    pub rsc: Scroll,
    /// Filtre local de l'écran Amis (nom d'affichage ou pseudo).
    pub search: String,
    /// Message éphémère « Bientôt » (durée restante en s).
    pub toast: f32,
    pub purge_confirm: bool,
    /// Demandes reçues restant à refuser (« Tout effacer »), une par intervalle.
    pub purge: std::collections::VecDeque<Id>,
    pub purge_t: f32,
    pub add_open: bool,
    pub add_anim: Spring,
    /// Nom d'utilisateur saisi dans « Ajouter des amis ».
    pub query: String,
    pub result: Option<Result<String, String>>,
    pub busy: bool,
    pub sc: Scroll,
    pub touch: Option<Touch>,
    /// Écran « Nouveau message » (nouveau.rs) : ouverture, animation, défilement, filtre.
    pub nm_open: bool,
    pub nm_anim: Spring,
    pub nm_sc: Scroll,
    pub nm_query: String,
}
impl Default for Friends {
    fn default() -> Self {
        Friends { open: false, anim: Spring::new(0.0), rtab: RTab::Received, req_open: false, req_anim: Spring::new(0.0), rsc: Scroll::default(), search: String::new(), toast: 0.0, purge_confirm: false, purge: Default::default(), purge_t: 0.0, add_open: false, add_anim: Spring::new(0.0), query: String::new(),
            result: None, busy: false, sc: Scroll::default(), touch: None, nm_open: false, nm_anim: Spring::new(0.0), nm_sc: Scroll::default(), nm_query: String::new() }
    }
}

const HDR: f32 = 59.5;
/// Hauteur d'une ligne d'ami / de demande (dp).
const ROW: f32 = 60.0;
/// Intervalle entre deux refus de « Tout effacer » (s).
const PURGE_DT: f32 = 0.8;

/// Lettre d'en-tête d'un ami : initiale (accents retirés, majuscule) si c'est une lettre, sinon le premier caractère tel quel
/// (supposé d'après la référence : « ! » forme son propre groupe, trié avant les lettres).
pub(crate) fn cle_groupe(nom: &str) -> String {
    let Some(ch) = nom.trim().chars().next() else { return "!".into() };
    let base = match ch.to_lowercase().next().unwrap_or(ch) {
        'à' | 'â' | 'ä' | 'á' | 'ã' | 'å' => 'a', 'ç' => 'c', 'é' | 'è' | 'ê' | 'ë' => 'e', 'î' | 'ï' | 'í' | 'ì' => 'i', 'ñ' => 'n',
        'ô' | 'ö' | 'ó' | 'ò' | 'õ' => 'o', 'ù' | 'û' | 'ü' | 'ú' => 'u', 'ÿ' | 'ý' => 'y', x => x,
    };
    if base.is_alphabetic() { base.to_uppercase().collect() } else { ch.to_string() }
}

/// Filtre local : la requête (sans casse) est contenue dans le nom d'affichage ou le pseudo ; requête vide = tout.
pub(crate) fn correspond(nom: &str, pseudo: &str, q: &str) -> bool {
    let q = q.trim().to_lowercase();
    q.is_empty() || nom.to_lowercase().contains(&q) || pseudo.to_lowercase().contains(&q)
}

/// Amis filtrés par `q` (nom ou pseudo), triés puis regroupés par initiale (voir `cle_groupe`).
pub(crate) fn grouper_amis(amis: Vec<User>, q: &str) -> Vec<(String, Vec<User>)> {
    let mut v: Vec<User> = amis.into_iter().filter(|u| correspond(u.display_name(), &u.username, q)).collect();
    v.sort_by(|a, b| (cle_groupe(a.display_name()), a.display_name().to_lowercase()).cmp(&(cle_groupe(b.display_name()), b.display_name().to_lowercase())));
    let mut out: Vec<(String, Vec<User>)> = vec![];
    for u in v {
        let k = cle_groupe(u.display_name());
        match out.last_mut() { Some((g, l)) if *g == k => l.push(u), _ => out.push((k, vec![u])) }
    }
    out
}

impl App {
    pub(crate) fn friends_act(&mut self, a: FA) {
        match a {
            FA::Open => { self.friends.open = true; self.friends.anim.target = 1.0; self.friends.sc = Scroll::default(); }
            FA::OpenPending => { self.friends_act(FA::Open); self.friends_act(FA::OpenRequests); }
            FA::OpenRequests => { self.friends.req_open = true; self.friends.req_anim.target = 1.0; self.friends.rsc = Scroll::default(); self.focus = Focus::None; }
            FA::CloseRequests => { self.friends.req_open = false; self.friends.req_anim.target = 0.0; self.friends.purge_confirm = false; }
            FA::Close => { self.friends.open = false; self.friends.anim.target = 0.0; self.friends.req_open = false; self.friends.req_anim.target = 0.0; self.friends.purge_confirm = false; self.close_add_friend(); if self.focus == Focus::AmisRecherche { self.focus = Focus::None; } }
            FA::Tab(t) => { self.friends.rtab = t; self.friends.rsc = Scroll::default(); }
            FA::Appel => self.friends_soon(),
            // engrenage : réglages « Qui peut t'ajouter en ami » (page Contenu et social de la confidentialité)
            FA::Reglages => { self.settings_act(settings::SA::OpenSettings); self.conf_act(confidentialite::CA::Ouvrir(confidentialite::ConfPage::Contenu)); }
            FA::PurgeAsk => if !self.friend_list(3).is_empty() { self.friends.purge_confirm = true; },
            FA::PurgeNo => self.friends.purge_confirm = false,
            FA::PurgeYes => {
                self.friends.purge_confirm = false;
                let ids: Vec<Id> = self.friend_list(3).iter().map(|u| u.id).collect();
                self.friends.purge.extend(ids);
                self.friends.purge_t = 0.0;
            }
            FA::OpenNouveau => { self.friends.nm_open = true; self.friends.nm_anim.target = 1.0; self.friends.nm_sc = Scroll::default(); self.friends.nm_query.clear(); self.focus = Focus::None; }
            FA::CloseNouveau => { self.friends.nm_open = false; self.friends.nm_anim.target = 0.0; if self.focus == Focus::NouveauMsg { self.focus = Focus::None; } }
            FA::NmMessage(u) => { self.friends_act(FA::CloseNouveau); self.open_dm_with(u); }
            FA::NmSoon => self.friends_soon(),
            FA::Noop => {}
            FA::OpenAdd => { self.friends.add_open = true; self.friends.add_anim.target = 1.0; self.friends.result = None; self.focus = Focus::AddFriend; }
            FA::CloseAdd => self.close_add_friend(),
            FA::Submit => {
                let name = self.friends.query.trim().to_string();
                if name.is_empty() || self.friends.busy { return; }
                self.friends.busy = true; self.friends.result = None;
                self.cmd(Command::AddFriend { username: name });
            }
            FA::Accept(u) => self.cmd(Command::AcceptFriend { user: u }),
            FA::Remove(u) => self.cmd(Command::RemoveRelationship { user: u }),
            FA::Message(u) => self.open_dm_with(u),
            FA::Profile(u) => self.profile_act(profile::PA::Open(u, None)),
        }
    }
    fn close_add_friend(&mut self) {
        self.friends.add_open = false; self.friends.add_anim.target = 0.0;
        if self.focus == Focus::AddFriend { self.focus = Focus::None; }
    }

    /// Ouvre le MP existant, sinon le crée (POST /users/@me/channels puis ouverture à la réception).
    pub(crate) fn open_dm_with(&mut self, u: Id) {
        self.profile_close();
        match self.store.dm_with(u) {
            Some(ch) => self.open_channel(ch),
            None => self.cmd(Command::OpenDm { user: u }),
        }
    }

    /// Événements propres aux amis et profils (appelé par handle_event).
    pub(crate) fn social_event(&mut self, e: Event) {
        match e {
            Event::FriendRequest { result } => {
                self.friends.busy = false;
                if result.is_ok() { self.friends.query.clear(); }
                self.friends.result = Some(result);
            }
            Event::DmOpened(ch) if self.invitation_mp_ouvert(&ch) => {}
            Event::DmOpened(ch) => { let id = ch.id; self.store.apply(Event::DmOpened(ch)); self.open_channel(id); }
            Event::Profile { user, guild, profile } => { self.profile_loaded(user, guild, profile.clone()); self.store.apply(Event::Profile { user, guild, profile }); }
            e => self.store.apply(e),
        }
    }

    fn online_friends(&self) -> Vec<User> {
        self.friend_list(1).into_iter().filter(|u| self.store.status(u.id) != "offline").collect()
    }
    pub(crate) fn friend_list(&self, kind: u8) -> Vec<User> {
        let mut v: Vec<User> = self.store.relationships.iter().filter(|r| r.kind == kind)
            .map(|r| self.store.users.get(&r.id).cloned().unwrap_or_else(|| r.user.clone())).collect();
        v.sort_by_key(|u| u.display_name().to_lowercase());
        v
    }

    /// Libellé de présence sous le pseudo (statut perso, jeu, ou statut).
    pub(crate) fn presence_line(&self, u: Id) -> String {
        if let Some(cs) = self.store.custom_status(u).and_then(|a| a.state.clone()).filter(|s| !s.is_empty()) { return cs; }
        if let Some(g) = self.store.game(u) { return format!("Joue à {}", g.name); }
        match self.store.status(u) { "online" => "En ligne", "idle" => "Inactif", "dnd" => "Ne pas déranger", _ => "Hors ligne" }.into()
    }

    // ------------------------------------------------------------------ entrées

    /// Entrées tactiles quand un écran superposé est actif ; renvoie vrai si elles sont consommées.
    pub(crate) fn social_input(&mut self, i: Input) -> bool {
        let prof = self.profile_active();
        let fr = (self.friends.open || self.friends.nm_open) && !(self.chat.is_some() && self.chat_anim.target > 0.5);
        if !prof && !fr { return false; }
        match i {
            Input::Down { x, y } => {
                if prof { self.profile.sc.dragging = true; self.profile.sc.vel = 0.0; self.profile.drag.vel = 0.0; }
                else { let s = self.friends_sc(); s.dragging = true; s.vel = 0.0; }
                self.friends.touch = Some(Touch::new(x, y));
            }
            Input::Move { x, y } => {
                let Some(t) = self.friends.touch.as_mut() else { return true };
                let (dx, dy, sx0, sy0) = (x - t.x, y - t.y, t.sx, t.sy);
                if !t.moved && ((x - t.sx).abs() > 8.0 || (y - t.sy).abs() > 8.0) { t.moved = true; }
                t.x = x; t.y = y;
                t.samples.push((y, std::time::Instant::now())); if t.samples.len() > 6 { t.samples.remove(0); }
                if !t.moved { return true; }
                if prof { if !self.profile_drag_x(sx0, sy0, dx) { self.profile_drag(dy); } } else if !self.friends.add_open { self.friends_sc().drag(-dy); }
            }
            Input::Up { x, y } => {
                let Some(t) = self.friends.touch.take() else { return true };
                self.friends.sc.dragging = false; self.friends.rsc.dragging = false; self.friends.nm_sc.dragging = false; self.profile.sc.dragging = false;
                if t.moved {
                    let v = t.vel().clamp(-8000.0, 8000.0);
                    if prof { self.profile_release(v); } else { self.friends_sc().vel = -v; }
                    return true;
                }
                if let Some(a) = self.hits.iter().rev().find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|(_, a)| a.clone()) {
                    self.act(a);
                } else if self.focus != Focus::None { self.focus = Focus::None; }
            }
            Input::Cancel => { self.friends.touch = None; self.friends.nm_sc.dragging = false; self.friends.sc.dragging = false; self.friends.rsc.dragging = false; self.profile.sc.dragging = false; if prof { self.profile_release(0.0); } }
            Input::Wheel { dy } => {
                if prof { self.profile.sc.offset = (self.profile.sc.offset - dy).clamp(0.0, self.profile.sc.max); }
                else { let s = self.friends_sc(); s.offset = (s.offset - dy).clamp(0.0, s.max); }
            }
            _ => return false,
        }
        true
    }

    /// Défilement actif parmi les écrans d'amis : demandes, nouveau message, amis.
    fn friends_sc(&mut self) -> &mut Scroll {
        if self.friends.req_open { &mut self.friends.rsc } else if self.friends.nm_open { &mut self.friends.nm_sc } else { &mut self.friends.sc }
    }

    /// Retour Android : ferme « Ajouter des amis » puis l'écran Amis.
    pub(crate) fn friends_back(&mut self) -> bool {
        if self.friends.purge_confirm { self.friends.purge_confirm = false; return true; }
        if self.friends.add_open { self.close_add_friend(); return true; }
        if self.friends.req_open { self.friends_act(FA::CloseRequests); return true; }
        if self.friends.nm_open { self.friends_act(FA::CloseNouveau); return true; }
        if self.friends.open { self.friends_act(FA::Close); return true; }
        false
    }

    /// Animations des écrans superposés.
    pub(crate) fn social_step(&mut self, dt: f32) -> bool {
        let mut a = false;
        a |= self.friends.anim.step(dt);
        a |= self.friends.add_anim.step(dt);
        a |= self.friends.req_anim.step(dt);
        a |= self.friends.nm_anim.step(dt);
        a |= self.friends.nm_sc.step(dt);
        a |= self.friends.sc.step(dt);
        a |= self.friends.rsc.step(dt);
        if self.friends.toast > 0.0 { self.friends.toast = (self.friends.toast - dt).max(0.0); a = true; }
        if !self.friends.purge.is_empty() {
            self.friends.purge_t -= dt; a = true;
            if self.friends.purge_t <= 0.0 {
                if let Some(u) = self.friends.purge.pop_front() { self.cmd(Command::RemoveRelationship { user: u }); }
                self.friends.purge_t = PURGE_DT;
            }
        }
        a |= self.profile_step(dt);
        a
    }
    pub(crate) fn social_settle(&mut self) {
        for s in [&mut self.friends.anim, &mut self.friends.nm_anim, &mut self.friends.add_anim, &mut self.friends.req_anim, &mut self.profile.anim, &mut self.profile.drag] { s.value = s.target; s.vel = 0.0; }
        if self.profile.anim.value == 0.0 { self.profile.user = None; }
    }

    // ------------------------------------------------------------------ rendu

    /// Écran Amis (et « Ajouter des amis ») au-dessus de l'accueil.
    pub(crate) fn draw_friends_layer(&mut self, c: &Canvas) {
        let v = self.friends.anim.value;
        let nv = self.friends.nm_anim.value;
        if v <= 0.0 && !self.friends.open && nv <= 0.0 && !self.friends.nm_open && self.friends.add_anim.value <= 0.0 { return; }
        let w = self.w;
        // l'accueil dessous ne reçoit plus les touchers
        self.hits.clear();
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, self.h), Color::from_argb((v.max(nv) * 90.0) as u8, 0, 0, 0));
        if v > 0.0 || self.friends.open {
            c.save();
            c.translate((w * (1.0 - v), 0.0));
            self.draw_friends(c);
            c.restore();
        }
        if nv > 0.0 {
            if nv > 0.05 { self.hits.clear(); }
            c.save();
            c.translate((w * (1.0 - nv), 0.0));
            self.draw_nouveau(c);
            c.restore();
        }
        let rv = self.friends.req_anim.value;
        if rv > 0.0 {
            if rv > 0.05 { self.hits.clear(); }
            c.save();
            c.translate((w * (1.0 - rv), 0.0));
            self.draw_requests(c);
            c.restore();
        }
        let av = self.friends.add_anim.value;
        if av > 0.0 {
            if av > 0.05 { self.hits.clear(); }
            c.save();
            c.translate((w * (1.0 - av), 0.0));
            self.draw_add_friend(c);
            c.restore();
        }
        if self.friends.purge_confirm { self.draw_purge_confirm(c); }
        if self.friends.toast > 0.0 {
            let r = Rect::from_xywh(w / 2.0 - 40.0, self.h - self.inset_bottom - 64.0, 80.0, 32.0);
            ui::rrect(c, r, 16.0, Color::from_argb(230, 30, 31, 34));
            ui::label_centered(c, &self.text, "Bientôt", r, Style::new(14.0, 600, Color::WHITE), Some(1));
        }
    }

    fn header(&mut self, c: &Canvas, title: &str, back: Action, right_w: f32) {
        let top = self.inset_top;
        self.icons.draw(c, "ArrowLargeLeftIcon", 16.0, top + (HDR - 24.0) / 2.0, 24.0, self.theme.c("icon-default"));
        self.hits.push((Rect::from_xywh(0.0, top, 56.0, HDR), back));
        ui::label_vc(c, &self.text, title, 56.0, top, HDR, self.st(17.0, 800, "mobile-text-heading-primary"), self.w - 72.0 - right_w);
    }

    /// Rend `friends.toast` : message éphémère « Bientôt ».
    pub(crate) fn friends_soon(&mut self) { self.friends.toast = 2.0; }

    /// Amis filtrés par la recherche, regroupés par initiale (voir `cle_groupe`).
    fn amis_groupes(&self) -> Vec<(String, Vec<User>)> { grouper_amis(self.friend_list(1), &self.friends.search) }

    /// Écran « Amis » : recherche, carte des demandes, amis par initiale.
    fn draw_friends(&mut self, c: &Canvas) {
        let (w, h) = (self.w, self.h);
        let top = self.inset_top;
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), self.theme.c("background-base-lowest"));
        let list_top = top + HDR + 50.0;
        let bottom = h - self.inset_bottom;
        c.save();
        c.clip_rect(Rect::from_xywh(0.0, list_top, w, bottom - list_top), None, true);
        let mut y = list_top + 4.0 - self.friends.sc.offset;
        let start = y;
        // carte « Demandes d'amis »
        let (n_in, n_out) = (self.friend_list(3).len(), self.friend_list(4).len());
        let r = Rect::from_xywh(16.0, y, w - 32.0, 60.0);
        ui::rrect(c, r, 14.0, self.theme.c("background-surface-high"));
        self.icons.draw(c, "SendMessageIcon", 34.0, y + 18.0, 24.0, self.theme.c("icon-strong"));
        ui::label_bl(c, &self.text, "Demandes d'amis", 71.0, y + 26.0, self.st(15.5, 600, "text-strong"), w - 140.0);
        ui::label_bl(c, &self.text, &format!("{n_in} reçue(s) • {n_out} envoyée(s)"), 71.0, y + 46.0, self.st(12.8, 500, "text-muted"), w - 140.0);
        self.icons.draw(c, "ChevronSmallRightIcon", w - 16.0 - 14.0 - 22.0, y + 19.0, 22.0, self.theme.c("icon-muted"));
        self.hits.push((r, Action::Friends(FA::OpenRequests)));
        y += 60.0;
        let groupes = self.amis_groupes();
        if groupes.is_empty() {
            let msg = if self.friends.search.is_empty() { "Tu n'as pas encore d'amis. Ajoute des amis grâce à leur nom d'utilisateur !" } else { "Aucun ami ne correspond à ta recherche." };
            ui::label_centered(c, &self.text, msg, Rect::from_xywh(32.0, y + 60.0, w - 64.0, 60.0), self.st(16.0, 500, "text-muted"), Some(3));
            y += 140.0;
        }
        for (lettre, list) in &groupes {
            ui::label_vc(c, &self.text, lettre, 16.0, y, 52.0, self.st(18.0, 500, "text-muted"), w - 32.0);
            y += 52.0;
            let n = list.len();
            ui::rrect(c, Rect::from_xywh(16.0, y, w - 32.0, n as f32 * ROW), 14.0, self.theme.c("background-surface-high"));
            for (i, u) in list.iter().enumerate() {
                if y + ROW > list_top && y < bottom { self.friend_row(c, u, y, i + 1 < n, 1); }
                y += ROW;
            }
        }
        self.friends.sc.max = (y - start + 24.0 - (bottom - list_top)).max(0.0);
        c.restore();

        // ---- en-tête et recherche (fixes)
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, list_top), self.theme.c("background-base-lowest"));
        self.icons.draw(c, "ArrowLargeLeftIcon", 16.0, top + (HDR - 24.0) / 2.0, 24.0, self.theme.c("icon-default"));
        self.hits.push((Rect::from_xywh(0.0, top, 56.0, HDR), Action::Friends(FA::Close)));
        let st = self.st(13.8, 600, "text-brand");
        let lw = ui::measure(&self.text, "Ajouter des amis", st).0;
        let lx = w - 26.0 - lw;
        ui::label_vc(c, &self.text, "Ajouter des amis", lx, top, HDR, st, lw + 4.0);
        self.hits.push((Rect::from_xywh(lx - 10.0, top, lw + 36.0, HDR), Action::Friends(FA::OpenAdd)));
        let tst = self.st(17.0, 800, "mobile-text-heading-primary");
        let tw = ui::measure(&self.text, "Amis", tst).0;
        ui::label_vc(c, &self.text, "Amis", lx - 12.0 - tw, top, HDR, tst, tw + 4.0);
        let sr = Rect::from_xywh(16.0, top + HDR, w - 32.0, 38.5);
        ui::stroke_rrect(c, sr.with_inset((0.5, 0.5)), 9.0, 1.0, Color::from_argb(40, 255, 255, 255));
        self.icons.draw(c, "MagnifyingGlassIcon", sr.left + 12.0, sr.top + 8.0, 22.0, self.theme.c("icon-muted"));
        let focused = self.focus == Focus::AmisRecherche;
        let q = self.friends.search.clone();
        let tw = if q.is_empty() { ui::label_vc(c, &self.text, "Rechercher", sr.left + 44.0, sr.top, 38.0, self.st(14.3, 500, "input-placeholder-text-default"), sr.width() - 56.0); 0.0 }
            else { ui::label_vc(c, &self.text, &q, sr.left + 44.0, sr.top, 38.0, self.st(14.3, 500, "input-text-default"), sr.width() - 56.0) };
        if focused && self.blink_on() { ui::fill(c, Rect::from_xywh(sr.left + 44.0 + tw + 1.0, sr.top + 9.0, 1.5, 20.0), self.theme.c("text-default")); }
        self.hits.push((sr, Action::Focus(Focus::AmisRecherche)));
    }

    /// Écran « Demandes d'amis » : onglets Reçue(s) / Envoyé(s), liste, « Tout effacer ».
    fn draw_requests(&mut self, c: &Canvas) {
        let (w, h) = (self.w, self.h);
        let top = self.inset_top;
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), self.theme.c("background-base-lowest"));
        let tab = self.friends.rtab;
        let list = self.friend_list(if tab == RTab::Received { 3 } else { 4 });
        let seg_top = top + HDR + 7.5;
        let list_top = seg_top + 43.0 + if tab == RTab::Received && !list.is_empty() { 67.0 } else { 14.0 };
        let bottom = h - self.inset_bottom;
        c.save();
        c.clip_rect(Rect::from_xywh(0.0, list_top, w, bottom - list_top), None, true);
        let mut y = list_top - self.friends.rsc.offset;
        let start = y;
        if list.is_empty() {
            let (msg, art) = if tab == RTab::Received { ("Tu n'as aucune demande d'ami en attente. Voici Wumpus pour l'instant.", y + 60.0) } else { ("Tu n'as envoyé aucune nouvelle demande d'ami. Voici Wumpus pour l'instant.", y + 60.0) };
            self.draw_canape(c, w / 2.0, art);
            let p = text::simple(&self.text, msg, self.st(16.5, 600, "text-default"), w - 48.0, Some(4), TextAlign::Center);
            p.paint(c, (24.0, art + 172.0));
            y += 300.0;
        } else {
            let n = list.len();
            ui::rrect(c, Rect::from_xywh(16.0, y, w - 32.0, n as f32 * ROW), 14.0, self.theme.c("background-surface-high"));
            for (i, u) in list.iter().enumerate() {
                if y + ROW > list_top && y < bottom { self.friend_row(c, u, y, i + 1 < n, if tab == RTab::Received { 3 } else { 4 }); }
                y += ROW;
            }
        }
        self.friends.rsc.max = (y - start + 24.0 - (bottom - list_top)).max(0.0);
        c.restore();
        // ---- fixes : en-tête, onglets, « Tout effacer »
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, list_top), self.theme.c("background-base-lowest"));
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, top + HDR), self.theme.c("background-surface-high"));
        self.icons.draw(c, "ArrowLargeLeftIcon", 16.0, top + (HDR - 24.0) / 2.0, 24.0, self.theme.c("icon-default"));
        self.hits.push((Rect::from_xywh(0.0, top, 56.0, HDR), Action::Friends(FA::CloseRequests)));
        ui::label_centered(c, &self.text, "Demandes d'amis", Rect::from_xywh(56.0, top, w - 112.0, HDR), self.st(17.0, 800, "mobile-text-heading-primary"), Some(1));
        self.icons.draw(c, "SettingsIcon", w - 16.0 - 24.0 - 6.0, top + (HDR - 24.0) / 2.0, 24.0, self.theme.c("icon-strong"));
        self.hits.push((Rect::from_xywh(w - 64.0, top, 64.0, HDR), Action::Friends(FA::Reglages)));
        let seg = Rect::from_xywh(16.0, seg_top, w - 32.0, 43.0);
        ui::rrect(c, seg, 15.0, self.theme.c("background-surface-high"));
        ui::stroke_rrect(c, seg.with_inset((0.5, 0.5)), 15.0, 1.0, Color::from_argb(30, 255, 255, 255));
        let half = (seg.width() - 8.0) / 2.0;
        for (i, (t, label)) in [(RTab::Received, "Reçue(s)"), (RTab::Sent, "Envoyé(s)")].into_iter().enumerate() {
            let r = Rect::from_xywh(seg.left + 4.0 + i as f32 * half, seg.top + 4.0, half, 35.0);
            let sel = tab == t;
            if sel { ui::rrect(c, r, 11.0, self.theme.c("background-mod-strong")); }
            ui::label_centered(c, &self.text, label, r, self.st(15.5, 600, if sel { "text-strong" } else { "text-muted" }), Some(1));
            self.hits.push((r, Action::Friends(FA::Tab(t))));
        }
        if tab == RTab::Received && !list.is_empty() {
            let st = self.st(15.5, 600, "text-brand");
            let lw = ui::measure(&self.text, "Tout effacer", st).0;
            let r = Rect::from_xywh(w - 36.0 - lw, seg.bottom + 13.0, lw + 20.0, 40.0);
            ui::label_vc(c, &self.text, "Tout effacer", r.left + 10.0, r.top, 40.0, st, lw + 4.0);
            self.hits.push((r.with_outset((10.0, 4.0)), Action::Friends(FA::PurgeAsk)));
        }
    }

    /// Illustration sobre d'état vide : canapé violet, coussin rose, silhouette bleue (dessin maison, pas l'image officielle).
    fn draw_canape(&mut self, c: &Canvas, cx: f32, y: f32) {
        let col = |r: u8, g: u8, b: u8| Color::from_rgb(r, g, b);
        let (l, wd) = (cx - 125.0, 250.0);
        ui::rrect(c, Rect::from_xywh(l + 30.0, y + 36.0, wd - 60.0, 70.0), 16.0, col(100, 40, 200));
        ui::rrect(c, Rect::from_xywh(l, y + 66.0, 40.0, 76.0), 20.0, col(125, 50, 225));
        ui::rrect(c, Rect::from_xywh(l + wd - 40.0, y + 66.0, 40.0, 76.0), 20.0, col(125, 50, 225));
        ui::rrect(c, Rect::from_xywh(l + 20.0, y + 106.0, wd - 40.0, 40.0), 10.0, col(150, 60, 245));
        ui::rrect(c, Rect::from_xywh(l + 25.0, y + 146.0, wd - 50.0, 8.0), 4.0, col(25, 20, 90));
        ui::rrect(c, Rect::from_xywh(l + wd - 100.0, y + 40.0, 40.0, 56.0), 6.0, col(235, 50, 170));
        ui::rrect(c, Rect::from_xywh(l + 55.0, y + 82.0, 50.0, 34.0), 14.0, col(120, 130, 235));
        ui::circle(c, l + 78.0, y + 52.0, 24.0, col(88, 101, 242));
        ui::circle(c, l + 70.0, y + 48.0, 2.5, col(20, 20, 40));
        ui::circle(c, l + 88.0, y + 48.0, 2.5, col(20, 20, 40));
        ui::rrect(c, Rect::from_xywh(l + 66.0, y + 8.0, 22.0, 9.0), 4.5, col(110, 190, 120));
    }

    /// Ligne : avatar + statut, nom (+ tag de serveur), sous-ligne ; boutons selon la relation (1 ami, 3 reçue, 4 envoyée).
    fn friend_row(&mut self, c: &Canvas, u: &User, y: f32, sep: bool, kind: u8) {
        let w = self.w;
        let left = 28.0;
        let cy = y + ROW / 2.0;
        self.avatar_deco(c, u, left, cy - 16.0, 32.0, kind == 1);
        let tx = 71.0;
        let btns_w = if kind == 1 { 100.0 } else { 100.0 };
        let maxw = w - 16.0 - btns_w - tx;
        let sub = if kind == 1 { self.activite_ligne(u.id) } else { None };
        let two = kind != 1 || sub.is_some();
        let base = if two { y + 26.0 } else { cy + 6.5 };
        // zone de la ligne posée avant le tag (qui garde sa propre zone par-dessus)
        self.hits.push((Rect::from_xywh(16.0, y, w - 32.0, ROW), Action::Friends(FA::Profile(u.id))));
        let nw = self.draw_display_name(c, u, tx, base, 16.5, maxw);
        if let Some(t) = u.primary_guild.clone().filter(|p| p.identity_enabled && p.tag.is_some()) {
            if nw + 60.0 < maxw { self.guild_tag_sized(c, &t, tx + nw + 6.0, base, 13.0); }
        }
        if kind != 1 {
            ui::label_bl(c, &self.text, &u.username, tx, y + 47.0, self.st(13.5, 500, "text-muted"), maxw);
        } else if let Some((icone, texte)) = sub {
            let mut x = tx;
            let vert = self.theme.c("status-positive");
            if let Some(i) = icone { self.icons.draw(c, i, x, y + 34.0, 15.0, vert); x += 20.0; }
            ui::label_bl(c, &self.text, &texte, x, y + 47.0, self.st(13.5, 500, "text-muted"), w - 16.0 - btns_w - x);
        }
        let fg = self.theme.c("icon-default");
        match kind {
            1 => {
                self.icons.draw(c, "PhoneCallIcon", 220.0, cy - 9.0, 18.0, fg);
                self.hits.push((Rect::from_xywh(207.0, y, 44.0, ROW), Action::Friends(FA::Appel)));
                self.icons.draw(c, "ChatIcon", w - 16.0 - 38.0, cy - 9.0, 18.0, fg);
                self.hits.push((Rect::from_xywh(w - 16.0 - 52.0, y, 52.0, ROW), Action::Friends(FA::Message(u.id))));
            }
            3 => {
                self.icons.draw(c, "XLargeIcon", 220.0, cy - 9.0, 18.0, fg);
                self.hits.push((Rect::from_xywh(207.0, y, 44.0, ROW), Action::Friends(FA::Remove(u.id))));
                let g = Rect::from_xywh(256.0, cy - 15.5, 31.0, 31.0);
                ui::rrect(c, g, 8.0, Color::from_rgb(20, 134, 58));
                self.icons.draw(c, "CheckmarkLargeIcon", g.left + 5.5, g.top + 5.5, 20.0, Color::WHITE);
                self.hits.push((g.with_outset((8.0, 8.0)), Action::Friends(FA::Accept(u.id))));
            }
            _ => {
                self.icons.draw(c, "XLargeIcon", 264.0, cy - 9.0, 18.0, fg);
                self.hits.push((Rect::from_xywh(249.0, y, 50.0, ROW), Action::Friends(FA::Remove(u.id))));
            }
        }
        if sep { ui::fill(c, Rect::from_xywh(tx, y + ROW - 0.5, w - 16.0 - tx, 0.6), self.theme.c("background-mod-subtle")); }
    }

    /// Sous-ligne d'un ami : (icône jeu / musique, texte) — jeu, écoute, ou statut personnalisé (emoji inclus).
    fn activite_ligne(&self, u: Id) -> Option<(Option<&'static str>, String)> {
        let acts = self.store.activities.get(&u)?;
        let perso = acts.iter().find(|a| a.kind == 4).and_then(|a| {
            let t = a.state.clone().unwrap_or_default();
            let e = a.emoji.as_ref().and_then(|e| e.id.is_none().then(|| e.name.clone()).flatten()).unwrap_or_default();
            let s = format!("{e} {t}").trim().to_string();
            (!s.is_empty()).then_some(s)
        });
        let jeu = acts.iter().find(|a| a.kind == 0 || a.kind == 2);
        match (jeu, perso) {
            (Some(a), Some(p)) => Some((Some(if a.kind == 2 { "MusicIcon" } else { "GameControllerIcon" }), format!("·  {p}"))),
            (Some(a), None) => Some((Some(if a.kind == 2 { "MusicIcon" } else { "GameControllerIcon" }), a.name.clone())),
            (None, Some(p)) => Some((None, p)),
            _ => None,
        }
    }

    /// Boîte de confirmation de « Tout effacer » (texte supposé).
    fn draw_purge_confirm(&mut self, c: &Canvas) {
        let (w, h) = (self.w, self.h);
        self.hits.clear();
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb(150, 0, 0, 0));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Friends(FA::PurgeNo)));
        let n = self.friend_list(3).len();
        let cw = (w - 32.0).min(400.0);
        let corps = text::simple(&self.text, &format!("Refuser les {n} demande(s) d'ami reçue(s) ? Les demandes seront refusées une par une."), self.st(15.0, 400, "text-default"), cw - 48.0, None, TextAlign::Left);
        let ch = 24.0 + 30.0 + 12.0 + corps.height() + 24.0 + 44.0 + 12.0 + 44.0 + 20.0;
        let r = Rect::from_xywh((w - cw) / 2.0, (h - ch) / 2.0, cw, ch);
        ui::rrect(c, r, 20.0, self.theme.c("background-surface-higher"));
        self.hits.push((r, Action::Friends(FA::Noop)));
        ui::label_centered(c, &self.text, "Tout effacer ?", Rect::from_xywh(r.left + 16.0, r.top + 24.0, cw - 32.0, 30.0), self.st(19.0, 700, "text-strong"), Some(1));
        corps.paint(c, (r.left + 24.0, r.top + 66.0));
        let by = r.top + 66.0 + corps.height() + 24.0;
        let b1 = Rect::from_xywh(r.left + 20.0, by, cw - 40.0, 44.0);
        ui::rrect(c, b1, 22.0, self.theme.c("control-critical-primary-background-default"));
        ui::label_centered(c, &self.text, "Tout refuser", b1, Style::new(16.0, 600, self.theme.c("control-critical-primary-text-default")), Some(1));
        self.hits.push((b1, Action::Friends(FA::PurgeYes)));
        let b2 = Rect::from_xywh(r.left + 20.0, by + 56.0, cw - 40.0, 44.0);
        ui::rrect(c, b2, 22.0, self.theme.c("control-secondary-background-default"));
        ui::label_centered(c, &self.text, "Annuler", b2, Style::new(16.0, 600, self.theme.c("control-secondary-text-default")), Some(1));
        self.hits.push((b2, Action::Friends(FA::PurgeNo)));
    }

    fn draw_add_friend(&mut self, c: &Canvas) {
        let (w, h) = (self.w, self.h);
        let top = self.inset_top;
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), self.theme.c("background-base-lowest"));
        self.header(c, "Ajouter des amis", Action::Friends(FA::CloseAdd), 0.0);
        let mut y = top + HDR + 16.0;
        let p = text::simple(&self.text, "Ajouter par nom d'utilisateur", self.st(20.0, 800, "text-strong"), w - 32.0, Some(2), TextAlign::Left);
        p.paint(c, (16.0, y)); y += p.height() + 6.0;
        let p = text::simple(&self.text, "Qui veux-tu ajouter comme ami ?", self.st(16.0, 500, "text-default"), w - 32.0, Some(2), TextAlign::Left);
        p.paint(c, (16.0, y)); y += p.height() + 14.0;
        // champ
        let r = Rect::from_xywh(16.0, y, w - 32.0, 48.0);
        ui::rrect(c, r, 12.0, self.theme.c("background-surface-high"));
        let focused = self.focus == Focus::AddFriend;
        let err = matches!(self.friends.result, Some(Err(_)));
        let ok = matches!(self.friends.result, Some(Ok(_)));
        let border = if err { self.theme.c("text-feedback-critical") } else if ok { self.theme.c("text-feedback-positive") } else if focused { self.theme.c("text-link") } else { Color::from_argb(20, 255, 255, 255) };
        ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), 12.0, 1.0, border);
        let q = self.friends.query.clone();
        let tw = if q.is_empty() {
            ui::label_vc(c, &self.text, "Entre un nom d'utilisateur", r.left + 14.0, r.top, 48.0, self.st(16.0, 500, "input-placeholder-text-default"), r.width() - 28.0);
            0.0
        } else { ui::label_vc(c, &self.text, &q, r.left + 14.0, r.top, 48.0, self.st(16.0, 500, "input-text-default"), r.width() - 28.0) };
        if focused && self.blink_on() { ui::fill(c, Rect::from_xywh(r.left + 14.0 + tw + 1.0, r.top + 14.0, 1.5, 20.0), self.theme.c("text-default")); }
        self.hits.push((r, Action::Focus(Focus::AddFriend)));
        y = r.bottom + 10.0;
        let (msg, tok) = match &self.friends.result {
            Some(Ok(n)) => (format!("C'est fait ! Ta demande d'ami a été envoyée à {n}."), "text-feedback-positive"),
            Some(Err(e)) => (e.clone(), "text-feedback-critical"),
            None => ("Tu peux ajouter des amis grâce à leur nom d'utilisateur Discord. Attention aux majuscules !".into(), "text-muted"),
        };
        let p = text::simple(&self.text, &msg, self.st(13.0, 500, tok), w - 32.0, Some(3), TextAlign::Left);
        p.paint(c, (16.0, y)); y += p.height() + 20.0;
        // bouton
        let br = Rect::from_xywh(16.0, y, w - 32.0, 44.0);
        let enabled = !q.trim().is_empty() && !self.friends.busy;
        let bg = self.theme.c("control-primary-background-default");
        ui::rrect(c, br, 12.0, if enabled { bg } else { ui::alpha(bg, 0.5) });
        let fg = self.theme.c("control-primary-text-default");
        ui::label_centered(c, &self.text, if self.friends.busy { "Envoi…" } else { "Envoyer une demande d'ami" }, br, Style::new(16.0, 600, if enabled { fg } else { ui::alpha(fg, 0.5) }), Some(1));
        if enabled { self.hits.push((br, Action::Friends(FA::Submit))); }
    }
}

/// Étapes de capture (phx-desktop) : `friends`, `friends:requests`, `friends:sent`, `friends:purge`, `friends:search:<texte>`, `friends:soon`, `addfriend`, `addfriend:<nom>`,
/// `accept:<id>`, `profile:<id>[:<serveur>]`, `profile-close`. Renvoie faux si l'étape est inconnue.
impl App {
    pub fn test_step(&mut self, s: &str) -> bool {
        let id = |x: &str| x.parse::<u64>().ok().map(Id);
        match s.split(':').collect::<Vec<_>>().as_slice() {
            ["friends"] => self.friends_act(FA::Open),
            ["friends", "all"] => self.friends_act(FA::Open),
            ["friends", "pending"] | ["friends", "requests"] => self.friends_act(FA::OpenPending),
            ["friends", "sent"] => { self.friends_act(FA::OpenPending); self.friends_act(FA::Tab(RTab::Sent)); }
            ["friends", "purge"] => { self.friends_act(FA::OpenPending); self.friends_act(FA::PurgeAsk); }
            ["friends", "search", q] => { self.friends_act(FA::Open); self.friends.search = q.to_string(); }
            ["friends", "soon"] => { self.friends_act(FA::Open); self.friends_act(FA::Appel); }
            ["addfriend"] => { self.friends_act(FA::Open); self.friends_act(FA::OpenAdd); }
            ["addfriend", name] => {
                self.friends_act(FA::Open); self.friends_act(FA::OpenAdd);
                self.friends.query = name.to_string();
                self.friends_act(FA::Submit);
            }
            ["accept", u] => { if let Some(u) = id(u) { self.friends_act(FA::Accept(u)); } }
            ["profile", u] => { if let Some(u) = id(u) { self.profile_act(profile::PA::Open(u, None)); } }
            ["profile", u, g] => { if let Some(u) = id(u) { self.profile_act(profile::PA::Open(u, id(g))); } }
            ["profile-close"] => self.profile_close(),
            _ => return false,
        }
        true
    }
    /// Vrai tant qu'une réponse est attendue (profil, demande d'ami).
    pub fn test_waiting(&self) -> bool { (self.profile.user.is_some() && self.profile.loading) || self.friends.busy }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groupes_par_initiale() {
        assert_eq!(cle_groupe("Arko"), "A");
        assert_eq!(cle_groupe("arko"), "A");
        assert_eq!(cle_groupe("Élodie"), "E");
        assert_eq!(cle_groupe("! SBlo"), "!");
        assert_eq!(cle_groupe(""), "!");
    }

    #[test]
    fn tri_symboles_avant_lettres() {
        let mut v = vec!["Clem", "! x", "arko", "Élodie", "Bob"];
        v.sort_by(|a, b| (cle_groupe(a), a.to_lowercase()).cmp(&(cle_groupe(b), b.to_lowercase())));
        assert_eq!(v, vec!["! x", "arko", "Bob", "Clem", "Élodie"]);
    }

    #[test]
    fn filtre_nom_ou_pseudo() {
        assert!(correspond("Arko", "arko_01", ""));
        assert!(correspond("Arko", "zed", "ARK"));
        assert!(correspond("Arko", "zed", " zE "));
        assert!(!correspond("Arko", "zed", "clem"));
    }
}
