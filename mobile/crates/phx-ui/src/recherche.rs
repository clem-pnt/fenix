//! Recherche rapide (loupe de l'accueil Messages et champ « Rechercher » de la liste des salons) :
//! écran plein, « Récents » sans texte, résultats locaux groupés avec texte (aucune requête réseau).
use super::*;

/// Actions de la recherche rapide (enveloppées dans `Action::Rech`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum RA { Open, Close, FocusField, Clear, Friend(Id), Enter, Neutre }

#[derive(Default)]
pub(crate) struct Rech {
    pub open: bool,
    pub anim: Spring,
    pub query: String,
    pub sc: Scroll,
    pub touch: Option<friends::Touch>,
}

const HDR: f32 = 56.0;
const ROW_H: f32 = 60.0;
const HEAD_H: f32 = 38.0;
const MAX_PAR_GROUPE: usize = 8;

/// Minuscule sans accent, un caractère pour un caractère (les index restent alignés avec le texte d'origine).
fn plier(s: &str) -> Vec<char> {
    s.chars().map(|c| {
        let l = c.to_lowercase().next().unwrap_or(c);
        match l {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'æ' => 'a',
            'ç' => 'c',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ñ' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'œ' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ý' | 'ÿ' => 'y',
            x => x,
        }
    }).collect()
}

/// Correspondance insensible à la casse et aux accents. Renvoie (rang, début en caractères) :
/// rang 0 = début d'un mot, rang 1 = simple sous-chaîne. Préfère la première occurrence de rang 0.
pub(crate) fn correspond(texte: &str, requete: &str) -> Option<(u8, usize)> {
    let n = plier(requete.trim());
    if n.is_empty() { return None; }
    let h = plier(texte);
    if h.len() < n.len() { return None; }
    let mut sous = None;
    for i in 0..=(h.len() - n.len()) {
        if h[i..i + n.len()] != n[..] { continue; }
        if i == 0 || !h[i - 1].is_alphanumeric() { return Some((0, i)); }
        sous.get_or_insert(i);
    }
    sous.map(|i| (1, i))
}

enum Icone { Utilisateur(User), Groupe, Salon(&'static str), Serveur(Id) }

struct Res {
    titre: String,
    sous: String,
    /// Partie à mettre en gras (début, longueur en caractères).
    gras_titre: Option<(usize, usize)>,
    gras_sous: Option<(usize, usize)>,
    icone: Icone,
    action: Action,
    rang: u8,
}

enum Ligne { Titre(&'static str), Res(Res) }

fn en_gras(r: Option<(u8, usize)>, q: &str) -> Option<(usize, usize)> { r.map(|(_, i)| (i, q.trim().chars().count())) }

impl App {
    pub(crate) fn rech_act(&mut self, a: RA) {
        match a {
            RA::Open => { self.rech.open = true; self.rech.anim.target = 1.0; self.rech.query.clear(); self.rech.sc = Scroll::default(); self.focus = Focus::QuickSearch; }
            RA::Close => { self.rech.anim.target = 0.0; if self.focus == Focus::QuickSearch { self.focus = Focus::None; } }
            RA::FocusField => self.focus = Focus::QuickSearch,
            RA::Clear => { self.rech.query.clear(); self.rech.sc = Scroll::default(); self.focus = Focus::QuickSearch; }
            RA::Neutre => {}
            RA::Friend(u) => {
                match self.store.dm_with(u) { Some(ch) => self.open_channel(ch), None => self.profile_act(profile::PA::Open(u, None)) }
            }
            RA::Enter => {
                let premier = self.rech_lignes().into_iter().find_map(|l| if let Ligne::Res(r) = l { Some(r.action) } else { None });
                if let Some(a) = premier { self.rech_choisir(a); }
            }
        }
    }

    /// Toucher un résultat : un serveur ferme la recherche, un salon ou un MP s'ouvre par-dessus.
    fn rech_choisir(&mut self, a: Action) {
        if matches!(a, Action::SelectGuild(_)) { self.rech_act(RA::Close); }
        self.focus = Focus::None;
        self.act(a);
    }

    pub(crate) fn rech_back(&mut self) -> bool {
        if !self.rech.open || self.rech.anim.target < 0.5 || self.profile_active() { return false; }
        if self.chat.is_some() && self.chat_anim.target > 0.5 { return false; }
        self.rech_act(RA::Close);
        true
    }

    pub(crate) fn rech_step(&mut self, dt: f32) -> bool {
        let mut a = self.rech.anim.step(dt);
        a |= self.rech.sc.step(dt);
        if self.rech.open && self.rech.anim.value == 0.0 && self.rech.anim.target == 0.0 {
            self.rech.open = false;
            if self.focus == Focus::QuickSearch { self.focus = Focus::None; }
        }
        a
    }
    pub(crate) fn rech_settle(&mut self) {
        self.rech.anim.value = self.rech.anim.target; self.rech.anim.vel = 0.0;
        if self.rech.anim.target == 0.0 { self.rech.open = false; }
    }

    fn res_salon(&self, ch: &Channel, q: &str) -> Option<Res> {
        let (titre, sous, icone) = match ch.kind {
            ChannelType::Dm => {
                let u = ch.recipients.first()?;
                (u.display_name().to_string(), u.username.clone(), Icone::Utilisateur(u.clone()))
            }
            ChannelType::GroupDm => {
                let (t, _) = self.channel_title(ch);
                let n = ch.recipients.len() + 1;
                (t, format!("Groupe · {n} membres"), Icone::Groupe)
            }
            k => {
                let g = ch.guild_id.and_then(|g| self.store.guild(g)).map(|g| g.name.clone()).unwrap_or_default();
                let ic = match k { ChannelType::GuildAnnouncement => "AnnouncementsIcon", ChannelType::GuildForum => "ForumIcon", ChannelType::PublicThread | ChannelType::PrivateThread | ChannelType::AnnouncementThread => "ThreadIcon", _ => "TextIcon" };
                (ch.name.clone().unwrap_or_default(), g, Icone::Salon(ic))
            }
        };
        let mut res = Res { titre, sous, gras_titre: None, gras_sous: None, icone, action: Action::OpenChannel(ch.id), rang: 0 };
        if q.is_empty() { return Some(res); }
        let mt = correspond(&res.titre, q);
        // MP : le nom d'utilisateur compte aussi ; groupes : n'importe quel destinataire
        let ms = if ch.kind == ChannelType::Dm { correspond(&res.sous, q) } else { None };
        let m_dest = if ch.kind == ChannelType::GroupDm { ch.recipients.iter().filter_map(|u| correspond(&u.username, q).or_else(|| correspond(u.display_name(), q))).min() } else { None };
        match (mt, ms, m_dest) {
            (Some(m), s, _) => { res.rang = m.0.min(s.map(|x| x.0).unwrap_or(9)); res.gras_titre = en_gras(Some(m), q); res.gras_sous = en_gras(s, q); }
            (None, Some(s), _) => { res.rang = s.0; res.gras_sous = en_gras(Some(s), q); }
            (None, None, Some(d)) => { res.rang = d.0 + 1; }
            _ => return None,
        }
        Some(res)
    }

    /// Lignes de l'écran : récents sans texte, sinon résultats groupés.
    fn rech_lignes(&self) -> Vec<Ligne> {
        let q = self.rech.query.trim().to_string();
        let mut out = vec![];
        if q.is_empty() {
            let rec: Vec<Res> = self.recent.iter().filter_map(|id| self.store.channel(*id)).filter(|c| !matches!(c.kind, ChannelType::GuildCategory | ChannelType::GuildVoice | ChannelType::GuildStageVoice))
                .filter_map(|c| self.res_salon(c, "")).take(10).collect();
            if !rec.is_empty() { out.push(Ligne::Titre("Récents")); out.extend(rec.into_iter().map(Ligne::Res)); }
            return out;
        }
        let garder = |mut v: Vec<Res>| { v.sort_by_key(|r| r.rang); v.truncate(MAX_PAR_GROUPE); v };
        let mps = garder(self.store.dm_order().into_iter().filter_map(|c| self.res_salon(c, &q)).collect());
        let mut salons = vec![];
        for g in &self.store.guilds {
            for ch in &g.channels {
                if matches!(ch.kind, ChannelType::GuildText | ChannelType::GuildAnnouncement | ChannelType::GuildForum) { if let Some(r) = self.res_salon(ch, &q) { salons.push(r); } }
            }
            for ch in g.threads.iter().filter(|t| !t.archived()) { if let Some(r) = self.res_salon(ch, &q) { salons.push(r); } }
        }
        let salons = garder(salons);
        let serveurs = garder(self.store.guilds.iter().filter_map(|g| correspond(&g.name, &q).map(|m| Res {
            titre: g.name.clone(), sous: format!("{} membres", g.member_count), gras_titre: en_gras(Some(m), &q), gras_sous: None,
            icone: Icone::Serveur(g.id), action: Action::SelectGuild(g.id), rang: m.0 })).collect());
        let amis = garder(self.store.relationships.iter().filter(|r| r.kind == 1).filter_map(|r| {
            let u = self.store.users.get(&r.id).unwrap_or(&r.user);
            let mt = correspond(u.display_name(), &q);
            let ms = correspond(&u.username, &q);
            let rang = mt.or(ms)?.0;
            Some(Res { titre: u.display_name().to_string(), sous: u.username.clone(), gras_titre: en_gras(mt, &q), gras_sous: if mt.is_none() { en_gras(ms, &q) } else { None },
                icone: Icone::Utilisateur(u.clone()), action: Action::Rech(RA::Friend(u.id)), rang })
        }).collect());
        for (t, v) in [("Messages privés", mps), ("Salons", salons), ("Serveurs", serveurs), ("Amis", amis)] {
            if v.is_empty() { continue; }
            out.push(Ligne::Titre(t));
            out.extend(v.into_iter().map(Ligne::Res));
        }
        out
    }

    // ------------------------------------------------------------------ entrées

    pub(crate) fn rech_input(&mut self, i: Input) -> bool {
        if !self.rech.open || self.rech.anim.target < 0.5 || self.profile_active() { return false; }
        if self.chat.is_some() && self.chat_anim.target > 0.5 { return false; }
        match i {
            Input::Down { x, y } => { self.rech.sc.dragging = true; self.rech.sc.vel = 0.0; self.rech.touch = Some(friends::Touch::new(x, y)); }
            Input::Move { x, y } => {
                let Some(t) = self.rech.touch.as_mut() else { return true };
                let dy = y - t.y;
                if !t.moved && ((x - t.sx).abs() > 8.0 || (y - t.sy).abs() > 8.0) { t.moved = true; }
                t.x = x; t.y = y;
                t.samples.push((y, std::time::Instant::now())); if t.samples.len() > 6 { t.samples.remove(0); }
                if t.moved { self.rech.sc.drag(-dy); }
            }
            Input::Up { x, y } => {
                let Some(t) = self.rech.touch.take() else { return true };
                self.rech.sc.dragging = false;
                if t.moved { self.rech.sc.vel = -t.vel().clamp(-8000.0, 8000.0); return true; }
                if let Some(a) = self.hits.iter().rev().find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|(_, a)| a.clone()) {
                    match a { Action::OpenChannel(_) | Action::SelectGuild(_) => self.rech_choisir(a), a => self.act(a) }
                } else if self.focus != Focus::None { self.focus = Focus::None; }
            }
            Input::Cancel => { self.rech.touch = None; self.rech.sc.dragging = false; }
            Input::Wheel { dy } => { let s = &mut self.rech.sc; s.offset = (s.offset - dy).clamp(0.0, s.max); }
            _ => return false,
        }
        true
    }

    // ------------------------------------------------------------------ rendu

    /// Texte avec la partie recherchée en gras.
    fn texte_gras(&self, c: &Canvas, s: &str, gras: Option<(usize, usize)>, x: f32, y: f32, h: f32, base: Style, max_w: f32) {
        let Some((d, n)) = gras else { ui::label_vc(c, &self.text, s, x, y, h, base, max_w); return };
        let idx: Vec<usize> = s.char_indices().map(|(b, _)| b).chain(std::iter::once(s.len())).collect();
        let (a, b) = (idx[d.min(idx.len() - 1)], idx[(d + n).min(idx.len() - 1)]);
        let mut fort = base; fort.weight = 800;
        let mut ps = text::para_style(TextAlign::Left, Some(1));
        ps.set_text_style(&base.to_skia());
        let mut pb = ParagraphBuilder::new(&ps, &self.text.fc);
        for (seg, st) in [(&s[..a], base), (&s[a..b], fort), (&s[b..], base)] {
            if seg.is_empty() { continue; }
            pb.push_style(&st.to_skia()); pb.add_text(seg); pb.pop();
        }
        let mut p = pb.build();
        p.layout(max_w.max(1.0));
        ui::para_paint(c, &p, x, y + (h - p.height()) / 2.0);
    }

    pub(crate) fn draw_rech_layer(&mut self, c: &Canvas) {
        let v = self.rech.anim.value;
        if v <= 0.0 && !self.rech.open { return; }
        let (w, h) = (self.w, self.h);
        self.hits.clear();
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb((v * 90.0) as u8, 0, 0, 0));
        c.save();
        c.translate((w * (1.0 - v), 0.0));
        self.draw_rech(c);
        c.restore();
    }

    fn draw_rech(&mut self, c: &Canvas) {
        let (w, h) = (self.w, self.h);
        let top = self.inset_top;
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), self.theme.c("background-base-lowest"));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Rech(RA::Neutre)));
        self.icons.draw(c, "ArrowLargeLeftIcon", 16.0, top + 16.0, 24.0, self.theme.c("icon-default"));
        self.hits.push((Rect::from_xywh(0.0, top, 56.0, HDR), Action::Rech(RA::Close)));
        let fr = Rect::from_xywh(56.0, top + 8.0, w - 56.0 - 16.0, 40.0);
        ui::rrect(c, fr, 20.0, self.theme.c("background-surface-high"));
        if self.focus == Focus::QuickSearch { ui::stroke_rrect(c, fr, 20.0, 1.0, self.theme.c("text-link")); }
        self.icons.draw(c, "MagnifyingGlassIcon", fr.left + 12.0, fr.top + 10.0, 20.0, self.theme.c("icon-muted"));
        let clear = !self.rech.query.is_empty();
        let tx = fr.left + 40.0;
        let max_w = fr.width() - 40.0 - if clear { 40.0 } else { 12.0 };
        let cur = if self.focus == Focus::QuickSearch && self.blink_on() { Some(self.theme.c("text-default")) } else { None };
        if clear {
            let tw = ui::label_vc(c, &self.text, &self.rech.query, tx, fr.top, 40.0, self.st(16.0, 400, "text-default"), max_w);
            if let Some(col) = cur { ui::fill(c, Rect::from_xywh(tx + tw + 1.0, fr.top + 9.0, 1.5, 22.0), col); }
            self.icons.draw(c, "XSmallIcon", fr.right - 32.0, fr.top + 10.0, 20.0, self.theme.c("icon-muted"));
            self.hits.push((Rect::from_xywh(fr.right - 44.0, fr.top, 44.0, 40.0), Action::Rech(RA::Clear)));
        } else {
            ui::label_vc(c, &self.text, "Rechercher", tx, fr.top, 40.0, self.st(16.0, 400, "input-placeholder-text-default"), max_w);
            if let Some(col) = cur { ui::fill(c, Rect::from_xywh(tx, fr.top + 9.0, 1.5, 22.0), col); }
        }
        self.hits.push((fr, Action::Rech(RA::FocusField)));
        let list_top = top + HDR + 4.0;
        let bottom = if self.keyboard > 0.0 { self.h - self.keyboard } else { self.h - self.inset_bottom };
        let lignes = self.rech_lignes();
        let total: f32 = lignes.iter().map(|l| if matches!(l, Ligne::Titre(_)) { HEAD_H } else { ROW_H }).sum();
        self.rech.sc.max = (total + 8.0 - (bottom - list_top)).max(0.0);
        if lignes.is_empty() && !self.rech.query.trim().is_empty() {
            ui::label_centered(c, &self.text, "Aucun résultat", Rect::from_xywh(32.0, list_top + 40.0, w - 64.0, 30.0), self.st(16.0, 500, "text-muted"), Some(1));
        } else if lignes.is_empty() {
            ui::label_centered(c, &self.text, "Cherche un salon, un message privé, un serveur ou un ami.", Rect::from_xywh(32.0, list_top + 40.0, w - 64.0, 60.0), self.st(15.0, 400, "text-muted"), Some(3));
        }
        c.save();
        c.clip_rect(Rect::from_ltrb(0.0, list_top, w, bottom), None, true);
        let mut y = list_top - self.rech.sc.offset;
        for l in lignes {
            match l {
                Ligne::Titre(t) => {
                    if y + HEAD_H >= list_top && y <= bottom { ui::label_vc(c, &self.text, t, 16.0, y + 6.0, HEAD_H - 6.0, self.st(14.0, 700, "text-muted"), w - 32.0); }
                    y += HEAD_H;
                }
                Ligne::Res(r) => {
                    if y + ROW_H >= list_top && y <= bottom { self.draw_rech_ligne(c, &r, y); }
                    y += ROW_H;
                }
            }
        }
        c.restore();
    }

    fn draw_rech_ligne(&mut self, c: &Canvas, r: &Res, y: f32) {
        let w = self.w;
        let ir = Rect::from_xywh(16.0, y + 8.0, 44.0, 44.0);
        match &r.icone {
            Icone::Utilisateur(u) => self.avatar(c, u, ir.left, ir.top, 44.0, true),
            Icone::Groupe => { ui::circle(c, ir.left + 22.0, ir.top + 22.0, 22.0, self.theme.c("background-mod-strong")); self.icons.draw(c, "GroupIcon", ir.left + 10.0, ir.top + 10.0, 24.0, self.theme.c("icon-default")); }
            Icone::Salon(ic) => {
                ui::circle(c, ir.left + 22.0, ir.top + 22.0, 22.0, self.theme.c("background-mod-strong"));
                let ic = if self.icons.has(ic) { *ic } else { "TextIcon" };
                self.icons.draw(c, ic, ir.left + 10.0, ir.top + 10.0, 24.0, self.theme.c("icon-default"));
            }
            Icone::Serveur(g) => { if let Some(g) = self.store.guild(*g).cloned() { self.guild_icon_small(c, &g, ir); } }
        }
        let (tx, mw) = (72.0, w - 72.0 - 16.0);
        self.texte_gras(c, &r.titre, r.gras_titre, tx, y + 7.0, 26.0, self.st(16.0, 500, "text-strong"), mw);
        self.texte_gras(c, &r.sous, r.gras_sous, tx, y + 31.0, 22.0, self.st(13.0, 400, "text-muted"), mw);
        self.hits.push((Rect::from_xywh(0.0, y, w, ROW_H), r.action.clone()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn correspondance() {
        assert_eq!(correspond("Lucie", "lu"), Some((0, 0)));
        assert_eq!(correspond("Hélène", "hele"), Some((0, 0)));
        assert_eq!(correspond("Café Crème", "creme"), Some((0, 5)));
        assert_eq!(correspond("Bébé", "EBE"), Some((1, 1)));
        assert_eq!(correspond("général", "ÉNÉ"), Some((1, 1)));
        // le préfixe de mot l'emporte sur une sous-chaîne antérieure
        assert_eq!(correspond("galuchat lune", "lu"), Some((0, 9)));
        assert_eq!(correspond("salut", "lu"), Some((1, 2)));
        assert_eq!(correspond("abc", "x"), None);
        assert_eq!(correspond("abc", "  "), None);
    }
}
