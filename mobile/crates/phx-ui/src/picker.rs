//! Onglets GIF et Autocollants de la feuille du compositeur (comme l'appli mobile 2025) :
//! GIF par catégories / tendances / recherche (API /gifs/*), stickers des serveurs et packs Discord.
use super::*;
use super::actions::UxAction;
use serde_json::Value;
use phx_model::Sticker;
use std::time::Instant;

/// Fournisseur de GIF demandé à l'API (le client officiel actuel utilise Klipy, auparavant Tenor).
pub(crate) const GIF_PROVIDER: &str = "klipy";
/// Délai après la dernière frappe avant de lancer la recherche de GIF.
const DEBOUNCE_MS: u128 = 400;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub(crate) enum PTab { #[default] Emoji, Gif, Stickers }

/// Ce que montre l'onglet GIF : grille de catégories, « GIF à la une » ou résultats de recherche.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub(crate) enum GifView { #[default] Cats, Une, Search }

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Gif { pub url: String, pub preview: String, pub w: f32, pub h: f32 }

#[derive(Default)]
pub(crate) struct Sel {
    pub tab: PTab,
    pub view: GifView,
    pub cats: Vec<(String, String)>,
    pub une: Vec<Gif>,
    pub results: Vec<Gif>,
    /// Requêtes lancées (évite de relancer) : tendances, recherche en cours.
    pub asked_trend: bool,
    pub asked_q: String,
    pub typed_q: String,
    pub typed_at: Option<Instant>,
    pub loading: bool,
    pub asked_packs: bool,
    pub packs: Vec<(String, Vec<Sticker>)>,
    pub recent_st: Vec<Sticker>,
    pub st_tops: Vec<f32>,
}

/// Encodage pourcentage d'un paramètre d'URL.
pub(crate) fn encode(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { o.push(b as char); } else { o.push_str(&format!("%{b:02X}")); }
    }
    o
}

/// Zone touchable limitée à la fenêtre visible [top, bot].
fn cl(r: Rect, top: f32, bot: f32) -> Rect { Rect::new(r.left, r.top.max(top), r.right, r.bottom.min(bot).max(r.top.max(top))) }

fn parse_gif(v: &Value) -> Option<Gif> {
    let url = v["url"].as_str().filter(|u| !u.is_empty())?.to_string();
    let ok = |k: &str| v[k].as_str().filter(|s| !s.is_empty() && !s.contains(".mp4") && !s.contains(".webm")).map(str::to_string);
    // aperçu animé (GIF) si fourni, sinon vignette PNG du proxy (le champ `src` n'est que la vidéo avec media_format=mp4)
    let preview = ok("gif_src").or_else(|| ok("preview")).or_else(|| ok("src"))?;
    let (w, h) = (v["width"].as_f64().unwrap_or(200.0) as f32, v["height"].as_f64().unwrap_or(200.0) as f32);
    Some(Gif { url, preview, w: w.max(1.0), h: h.max(1.0) })
}

fn parse_gifs(v: &Value) -> Vec<Gif> {
    let list = if v.is_array() { v } else { &v["gifs"] };
    list.as_array().map(|a| a.iter().filter_map(parse_gif).collect()).unwrap_or_default()
}

/// Autocollant de bienvenue « Wave » (SUPPOSÉ : la liste officielle des autocollants de bienvenue vient de l'API, non vérifiée).
const STICKER_COUCOU: u64 = 749054660769218631;

fn parse_stickers(v: &Value) -> Vec<Sticker> {
    v.as_array().map(|a| a.iter().filter_map(|s| serde_json::from_value(s.clone()).ok()).collect()).unwrap_or_default()
}

/// Cases de la grille de stickers : une section par provenance.
struct StSection { title: String, icon_guild: Option<Id>, icon: &'static str, items: Vec<(Sticker, bool)> }

impl App {
    fn gif_path(&self, p: &str) -> String { format!("/gifs/{p}provider={GIF_PROVIDER}&locale=fr") }

    /// Réinitialise l'onglet à l'ouverture de la feuille (les données chargées et les récents restent).
    pub(crate) fn picker_reset(&mut self) {
        let s = &mut self.ux.sel;
        s.tab = PTab::Emoji; s.view = GifView::Cats; s.typed_q.clear(); s.asked_q.clear(); s.results.clear(); s.loading = false;
    }

    pub(crate) fn picker_tab(&mut self, t: PTab) {
        self.ux.sel.tab = t;
        self.ux.picker_scroll = Scroll::default();
        self.ux.search.clear();
        self.ux.sel.typed_q.clear(); self.ux.sel.asked_q.clear(); self.ux.sel.view = GifView::Cats; self.ux.sel.results.clear(); self.ux.sel.loading = false;
        self.picker_load();
    }

    /// Charge ce qui manque pour l'onglet affiché.
    pub(crate) fn picker_load(&mut self) {
        match self.ux.sel.tab {
            PTab::Gif if !self.ux.sel.asked_trend => {
                self.ux.sel.asked_trend = true;
                self.cmd(Command::FetchPicker { key: "gif:trending".into(), path: self.gif_path("trending?media_format=mp4&") });
                self.cmd(Command::FetchPicker { key: "gif:une".into(), path: self.gif_path("trending-gifs?media_format=mp4&") });
            }
            PTab::Stickers if !self.ux.sel.asked_packs => {
                self.ux.sel.asked_packs = true;
                self.cmd(Command::FetchPicker { key: "stickers:packs".into(), path: "/sticker-packs?locale=fr".into() });
            }
            _ => {}
        }
    }

    pub(crate) fn picker_event(&mut self, key: String, data: Option<Value>) {
        let s = &mut self.ux.sel;
        let Some(d) = data else { if key.starts_with("gif:search:") && key[11..] == s.asked_q { s.loading = false; } return; };
        match key.as_str() {
            "gif:trending" => {
                s.cats = d["categories"].as_array().map(|a| a.iter().filter_map(|c| Some((c["name"].as_str()?.to_string(), c["src"].as_str().unwrap_or("").to_string()))).collect()).unwrap_or_default();
                if s.une.is_empty() { s.une = parse_gifs(&d); }
            }
            "gif:une" => { let g = parse_gifs(&d); if !g.is_empty() { s.une = g; } }
            "stickers:packs" => {
                s.packs = d["sticker_packs"].as_array().map(|a| a.iter().map(|p| (p["name"].as_str().unwrap_or("").to_string(), parse_stickers(&p["stickers"]))).filter(|p| !p.1.is_empty()).collect()).unwrap_or_default();
            }
            k => if let Some(q) = k.strip_prefix("gif:search:") { if q == s.asked_q { s.results = parse_gifs(&d); s.loading = false; } }
        }
        self.store.version += 1;
    }

    /// Délai de recherche (~400 ms après la dernière frappe) ; vrai tant qu'une recherche est en attente.
    pub(crate) fn picker_step(&mut self) -> bool {
        if !self.ux_picker_open() || self.ux.sel.tab != PTab::Gif { return false; }
        let q = self.ux.search.trim().to_string();
        let s = &mut self.ux.sel;
        if q != s.typed_q { s.typed_q = q.clone(); s.typed_at = Some(Instant::now()); }
        if s.typed_q == s.asked_q { return s.loading; }
        if s.typed_at.map(|t| t.elapsed().as_millis() >= DEBOUNCE_MS).unwrap_or(true) { self.picker_search(); }
        true
    }

    fn picker_search(&mut self) {
        let q = self.ux.sel.typed_q.clone();
        self.ux.sel.asked_q = q.clone();
        self.ux.picker_scroll = Scroll::default();
        if q.is_empty() { self.ux.sel.view = GifView::Cats; self.ux.sel.loading = false; self.ux.sel.results.clear(); return; }
        self.ux.sel.view = GifView::Search; self.ux.sel.loading = true; self.ux.sel.results.clear();
        let path = self.gif_path(&format!("search?q={}&media_format=mp4&", encode(&q)));
        self.cmd(Command::FetchPicker { key: format!("gif:search:{q}"), path });
    }

    pub(crate) fn picker_act(&mut self, a: UxAction) {
        match a {
            UxAction::Tab(t) => self.picker_tab(t),
            UxAction::GifCat(name) => { self.ux.search = name.clone(); self.ux.sel.typed_q = name; self.focus = Focus::None; self.picker_search(); }
            UxAction::GifUne => { self.ux.sel.view = GifView::Une; self.ux.picker_scroll = Scroll::default(); }
            UxAction::Gif(url) => self.picker_send(url, None),
            UxAction::StickerSend(id) => {
                let found = self.sticker_sections().iter().flat_map(|s| s.items.iter()).find(|(s, _)| s.id == id).cloned();
                if let Some((st, locked)) = found {
                    if locked { return; }
                    self.ux.sel.recent_st.retain(|r| r.id != id);
                    self.ux.sel.recent_st.insert(0, st);
                    self.ux.sel.recent_st.truncate(20);
                    self.picker_send(String::new(), Some(id));
                }
            }
            UxAction::StickerSec(i) => {
                if let Some(t) = self.ux.sel.st_tops.get(i) { self.ux.picker_scroll.offset = t.min(self.ux.picker_scroll.max); self.ux.picker_scroll.vel = 0.0; }
            }
            _ => {}
        }
    }

    /// Bouton « Fais coucou ! » d'un message d'arrivée : autocollant de bienvenue en réponse au message
    /// (officiel : POST /channels/{id}/messages {sticker_ids, message_reference, nonce}).
    pub(crate) fn coucou(&mut self, ch: Id, msg: Id) {
        if self.coucou.contains(&msg) { return; }
        if let Some(c) = self.store.channel(ch) { if !self.store.can_send(c) || self.lent_bloque(ch) { return; } } else { return; }
        self.coucou.insert(msg);
        self.nonce += 1;
        let nonce = (((time::now_ms() - 1_420_070_400_000) << 22) + (self.nonce as i64 & 0x3f_ffff)).to_string();
        self.cmd(Command::SendMessage { channel: ch, content: String::new(), nonce, reply_to: Some(msg), sticker: Some(Id(STICKER_COUCOU)), no_ping: false });
        self.lent_envoye(ch);
        self.store.version += 1;
        if let Some(c) = self.store.messages.get_mut(&ch) { c.version += 1; }
    }

    /// Envoie un GIF (son URL en texte, comme l'officiel) ou un sticker dans le salon courant (réponse en cours respectée).
    fn picker_send(&mut self, content: String, sticker: Option<Id>) {
        let Some(ch) = self.chat else { return };
        if let Some(c) = self.store.channel(ch) { if !self.store.can_send(c) || self.lent_bloque(ch) { return; } }
        let reply = self.ux_take_reply(ch);
        self.nonce += 1;
        let nonce = (((time::now_ms() - 1_420_070_400_000) << 22) + (self.nonce as i64 & 0x3f_ffff)).to_string();
        if sticker.is_none() {
            self.store.push_local(ch, content.clone(), nonce.clone());
            if let Some(r) = &reply { self.ux_mark_local_reply(ch, r); }
        }
        self.cmd(Command::SendMessage { channel: ch, content, nonce, reply_to: reply.as_ref().map(|m| m.id), sticker, no_ping: reply.is_some() && !self.ux.reply_ping });
        self.lent_envoye(ch);
        self.ux_close_picker();
        self.sc_chat.offset = 0.0; self.sc_chat.vel = 0.0;
    }

    // ------------------------------------------------------------------ onglet GIF

    pub(crate) fn draw_gif_body(&mut self, c: &Canvas, top: f32, bot: f32) {
        let w = self.w;
        let (m, gap) = (8.0, 7.6);
        let colw = (w - 2.0 * m - gap) / 2.0;
        let view = self.ux.sel.view;
        c.save();
        c.clip_rect(Rect::from_xywh(0.0, top, w, (bot - top).max(0.0)), None, true);
        let y0 = top - self.ux.picker_scroll.offset;
        let mut end = y0;
        let name_une = "GIF à la une";
        if view == GifView::Cats {
            // tuiles de catégories : image assombrie, libellé centré
            let mut tiles: Vec<(String, String, UxAction, Option<&'static str>)> = vec![];
            let une = self.ux.sel.une.first().map(|g| g.preview.clone()).unwrap_or_default();
            tiles.push((name_une.into(), une, UxAction::GifUne, Some("StarShootingIcon")));
            for (n, src) in self.ux.sel.cats.clone() { tiles.push((n.clone(), src, UxAction::GifCat(n), None)); }
            let th = 80.0;
            for (i, (name, src, act, icon)) in tiles.iter().enumerate() {
                let (r, k) = ((i / 2) as f32, (i % 2) as f32);
                let rc = Rect::from_xywh(m + k * (colw + gap), y0 + r * (th + gap), colw, th);
                end = end.max(rc.bottom);
                if rc.bottom < top || rc.top > bot { continue; }
                ui::rrect(c, rc, 4.0, self.theme.c("background-mod-subtle"));
                if let Some(img) = self.local_url(src).and_then(|u| self.image_visible(c, rc, &u)) { ui::image_rrect(c, &img, rc, 4.0); }
                ui::rrect(c, rc, 4.0, Color::from_argb(120, 0, 0, 0));
                let (tw, _) = ui::measure(&self.text, name, Style::new(16.0, 700, Color::WHITE));
                let ic = if icon.is_some() { 20.0 } else { 0.0 };
                let x0 = rc.center_x() - (tw + ic) / 2.0;
                if let Some(n) = icon { self.icons.draw(c, n, x0, rc.center_y() - 10.0, 18.0, Color::WHITE); }
                ui::label_vc(c, &self.text, name, x0 + ic, rc.top, th, Style::new(16.0, 700, Color::WHITE), colw - 8.0 - ic);
                self.hits.push((cl(rc, top, bot), Action::Ux(act.clone())));
            }
        } else {
            let list = if view == GifView::Une { self.ux.sel.une.clone() } else { self.ux.sel.results.clone() };
            let mut cols = [y0, y0];
            for g in &list {
                let k = if cols[0] <= cols[1] { 0 } else { 1 };
                let hh = (colw * g.h / g.w).clamp(colw * 0.4, colw * 2.2);
                let rc = Rect::from_xywh(m + k as f32 * (colw + gap), cols[k], colw, hh);
                cols[k] += hh + gap;
                if rc.bottom < top || rc.top > bot { continue; }
                ui::rrect(c, rc, 4.0, self.theme.c("background-mod-subtle"));
                if let Some(img) = self.local_url(&g.preview).and_then(|u| self.image_visible(c, rc, &u)) { ui::image_rrect(c, &img, rc, 4.0); }
                self.hits.push((cl(rc, top, bot), Action::Ux(UxAction::Gif(g.url.clone()))));
            }
            end = cols[0].max(cols[1]);
            if list.is_empty() {
                let msg = if self.ux.sel.loading || (view == GifView::Une && !self.ux.sel.asked_trend) { "Chargement…" } else { "Aucun GIF trouvé." };
                ui::label_centered(c, &self.text, msg, Rect::from_xywh(32.0, top + 40.0, w - 64.0, 40.0), self.st(14.0, 500, "text-muted"), Some(2));
            }
        }
        c.restore();
        self.ux.picker_scroll.max = (end - y0 + m - (bot - top)).max(0.0);
    }

    // ------------------------------------------------------------------ onglet Autocollants

    fn sticker_sections(&self) -> Vec<StSection> {
        let cur_guild = self.chat.and_then(|c| self.store.channel(c)).and_then(|c| c.guild_id);
        let nitro = matches!(self.store.me.as_ref().and_then(|u| u.premium_type), Some(1) | Some(2));
        let q = self.ux.search.trim().to_lowercase();
        let keep = |s: &Sticker| q.is_empty() || s.name.to_lowercase().contains(&q) || s.tags.as_deref().unwrap_or("").to_lowercase().contains(&q);
        let locked = |s: &Sticker| s.available == Some(false) || (!nitro && s.guild_id.is_some() && s.guild_id != cur_guild);
        let mut out = vec![];
        let recent: Vec<_> = self.ux.sel.recent_st.iter().filter(|s| keep(s)).map(|s| (s.clone(), locked(s))).collect();
        if !recent.is_empty() { out.push(StSection { title: "Fréquemment utilisés".into(), icon_guild: None, icon: "ClockIcon", items: recent }); }
        // le serveur courant d'abord, comme l'officiel
        let mut gs: Vec<&Guild> = self.store.guilds.iter().filter(|g| !g.stickers.is_empty()).collect();
        gs.sort_by_key(|g| Some(g.id) != cur_guild);
        for g in gs {
            let items: Vec<_> = g.stickers.iter().filter(|s| keep(s)).map(|s| { let mut s = s.clone(); s.guild_id = s.guild_id.or(Some(g.id)); let l = locked(&s); (s, l) }).collect();
            if !items.is_empty() { out.push(StSection { title: g.name.clone(), icon_guild: Some(g.id), icon: "ServerIcon", items }); }
        }
        for (name, list) in &self.ux.sel.packs {
            let items: Vec<_> = list.iter().filter(|s| keep(s)).map(|s| (s.clone(), false)).collect();
            if !items.is_empty() { out.push(StSection { title: name.clone(), icon_guild: None, icon: "StickerIcon", items }); }
        }
        out
    }

    /// Vignette d'un sticker : PNG/APNG/GIF du CDN ; Lottie : vignette PNG du proxy média.
    fn sticker_thumb(&self, s: &Sticker) -> Option<String> {
        #[cfg(feature = "lottie")]
        if s.format_type == 3 { return self.local_url(&format!("{}/stickers/{}.json", self.cfg.cdn, s.id.0)); }
        let (base, ext) = match s.format_type {
            3 => (if self.cfg.official { "https://media.discordapp.net".to_string() } else { self.cfg.cdn.clone() }, "png"),
            4 => (if self.cfg.official { "https://media.discordapp.net".to_string() } else { self.cfg.cdn.clone() }, "gif"),
            _ => (self.cfg.cdn.clone(), "png"),
        };
        self.local_url(&format!("{base}/stickers/{}.{ext}?size=160", s.id.0))
    }

    pub(crate) fn draw_sticker_body(&mut self, c: &Canvas, top: f32, bot: f32, bar_h: f32) {
        let w = self.w;
        let sections = self.sticker_sections();
        let (m, size) = (8.0, 63.0);
        let pitch = (w - 2.0 * m - size) / 3.0; // colonnes : 4, bords alignés sur les marges
        let row = size + 7.6;
        c.save();
        c.clip_rect(Rect::from_xywh(0.0, top, w, (bot - top).max(0.0)), None, true);
        let start = top - self.ux.picker_scroll.offset;
        let mut y = start;
        let mut tops = vec![];
        for sec in &sections {
            tops.push(y - start);
            if y + 28.0 > top && y < bot { ui::label_vc(c, &self.text, &sec.title, 14.0, y, 28.0, self.st(16.0, 600, "text-default"), w - 28.0); }
            y += 28.0;
            for (i, (s, locked)) in sec.items.iter().enumerate() {
                let (r, k) = ((i / 4) as f32, (i % 4) as f32);
                let rc = Rect::from_xywh(m + k * pitch, y + r * row, size, size);
                if rc.bottom < top || rc.top > bot { continue; }
                if let Some(u) = self.sticker_thumb(s) {
                    if *locked { c.save_layer_alpha(None, 90); }
                    #[cfg(feature = "lottie")]
                    if super::lottie::est_lottie(&u) {
                        if self.lottie_visible(c, rc, &u) != super::lottie::Rendu::Dessine { ui::rrect(c, rc, 8.0, self.theme.c("background-mod-subtle")); }
                        if *locked { c.restore(); }
                        if *locked { ui::rrect(c, Rect::from_xywh(rc.center_x() - 13.0, rc.center_y() - 13.0, 26.0, 26.0), 13.0, Color::from_argb(170, 0, 0, 0)); self.icons.draw(c, "LockIcon", rc.center_x() - 8.0, rc.center_y() - 8.0, 16.0, Color::WHITE); }
                        let hit = Rect::from_xywh(rc.left - 3.8, rc.top - 3.8, size + 7.6, size + 7.6);
                        if hit.bottom > top && hit.top < bot { self.hits.push((cl(hit, top, bot), Action::Ux(UxAction::StickerSend(s.id)))); }
                        continue;
                    }
                    match self.image_visible(c, rc, &u) {
                        Some(img) => { let (iw, ih) = (img.width() as f32, img.height() as f32); let sc = (size / iw).min(size / ih);
                            let dr = Rect::from_xywh(rc.center_x() - iw * sc / 2.0, rc.center_y() - ih * sc / 2.0, iw * sc, ih * sc); ui::image_rrect(c, &img, dr, 0.0); }
                        None => ui::rrect(c, rc, 8.0, self.theme.c("background-mod-subtle")),
                    }
                    if *locked { c.restore(); }
                }
                if *locked {
                    ui::rrect(c, Rect::from_xywh(rc.center_x() - 13.0, rc.center_y() - 13.0, 26.0, 26.0), 13.0, Color::from_argb(170, 0, 0, 0));
                    self.icons.draw(c, "LockIcon", rc.center_x() - 8.0, rc.center_y() - 8.0, 16.0, Color::WHITE);
                }
                let hit = Rect::from_xywh(rc.left - 3.8, rc.top - 3.8, size + 7.6, size + 7.6);
                if hit.bottom > top && hit.top < bot { self.hits.push((cl(hit, top, bot), Action::Ux(UxAction::StickerSend(s.id)))); }
            }
            y += (sec.items.len() as f32 / 4.0).ceil() * row + 6.0;
        }
        if sections.is_empty() {
            let msg = if !self.ux.search.trim().is_empty() { "Aucun autocollant ne correspond à ta recherche." } else { "Aucun autocollant disponible." };
            ui::label_centered(c, &self.text, msg, Rect::from_xywh(32.0, top + 40.0, w - 64.0, 40.0), self.st(14.0, 500, "text-muted"), Some(2));
        }
        c.restore();
        self.ux.picker_scroll.max = (y - start - (bot - top)).max(0.0);
        // barre du bas : horloge (récents) puis icônes des serveurs
        if bar_h > 0.0 && !sections.is_empty() {
            ui::fill(c, Rect::from_xywh(0.0, bot, w, 0.6), self.theme.c("background-mod-subtle"));
            let bw = ((w - 16.0) / sections.len() as f32).min(48.0);
            let cur = tops.iter().rposition(|t| *t <= self.ux.picker_scroll.offset + 1.0).unwrap_or(0);
            for (i, sec) in sections.iter().enumerate() {
                let x = 8.0 + i as f32 * bw;
                let cx = x + bw / 2.0;
                if i == cur { ui::rrect(c, Rect::from_xywh(cx - 18.0, bot + 6.0, 36.0, 36.0), 18.0, self.theme.c("background-mod-normal")); }
                let col = self.theme.c(if i == cur { "interactive-text-active" } else { "icon-muted" });
                let g = sec.icon_guild.and_then(|g| self.store.guild(g).cloned());
                let img = g.as_ref().and_then(|g| g.icon.as_ref().map(|h| format!("{}/icons/{}/{}.png?size=64", self.cfg.cdn, g.id.0, h))).and_then(|u| self.image(&u));
                let r = Rect::from_xywh(cx - 12.0, bot + 12.0, 24.0, 24.0);
                match (&g, img) {
                    (Some(_), Some(im)) => ui::image_rrect(c, &im, r, 12.0),
                    (Some(g), None) => { ui::rrect(c, r, 12.0, self.theme.c("background-mod-strong")); ui::label_centered(c, &self.text, &Self::guild_acronym(&g.name).chars().take(2).collect::<String>(), r, Style::new(10.0, 700, self.theme.c("text-default")), Some(1)); }
                    _ => self.icons.draw(c, sec.icon, cx - 11.0, bot + 13.0, 22.0, col),
                }
                self.hits.push((Rect::from_xywh(x, bot, bw, bar_h), Action::Ux(UxAction::StickerSec(i))));
            }
        }
        self.ux.sel.st_tops = tops;
    }

    // ------------------------------------------------------------------ captures

    /// Étapes : `pick` / `pick:emoji`, `pick:gif[:<recherche>|:une]`, `pick:stickers[:<recherche>|:<n° de section>]`.
    pub fn pick_test_step(&mut self, s: &str) -> bool {
        let Some(r) = s.strip_prefix("pick") else { return false };
        let p: Vec<&str> = r.trim_start_matches(':').splitn(2, ':').collect();
        self.ux_act(UxAction::OpenPicker(actions::PickFor::Composer));
        self.ux.picker_anim.value = 1.0;
        match p.as_slice() {
            ["gif"] => self.picker_tab(PTab::Gif),
            ["gif", "une"] => { self.picker_tab(PTab::Gif); self.ux.sel.view = GifView::Une; }
            ["gif", q] => { self.picker_tab(PTab::Gif); self.ux.search = q.to_string(); self.ux.sel.typed_q = q.to_string(); self.picker_search(); }
            ["stickers"] => self.picker_tab(PTab::Stickers),
            ["stickers", q] => { self.picker_tab(PTab::Stickers); self.ux.search = q.to_string(); }
            _ => {}
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn encodage_url() { assert_eq!(encode("chat mignon é"), "chat%20mignon%20%C3%A9"); assert_eq!(encode("a-b_c.d~"), "a-b_c.d~"); }

    #[test]
    fn gif_apercu_prefere_le_gif_puis_la_vignette() {
        let g = parse_gif(&json!({"url":"https://klipy.com/x","src":"https://p/x.mp4","gif_src":"https://p/x.gif","preview":"https://p/x.png","width":200,"height":100})).unwrap();
        assert_eq!((g.url.as_str(), g.preview.as_str(), g.h), ("https://klipy.com/x", "https://p/x.gif", 100.0));
        let g = parse_gif(&json!({"url":"u","src":"https://p/x.mp4","preview":"https://p/x.png"})).unwrap();
        assert_eq!(g.preview, "https://p/x.png");
        assert!(parse_gif(&json!({"url":"u","src":"https://p/x.mp4"})).is_none());
    }

    #[test]
    fn liste_de_gifs_tendances_ou_tableau() {
        assert_eq!(parse_gifs(&json!({"categories":[],"gifs":[{"url":"a","gif_src":"b"}]})).len(), 1);
        assert_eq!(parse_gifs(&json!([{"url":"a","gif_src":"b"},{"url":"c","gif_src":"d"}])).len(), 2);
        assert!(parse_gifs(&json!({})).is_empty());
    }

    #[test]
    fn stickers_serveur_lus() {
        let l = parse_stickers(&json!([{"id":"5","name":"chat","tags":"cat,miaou","format_type":1,"guild_id":"9","available":true}]));
        assert_eq!((l.len(), l[0].id, l[0].format_type), (1, Id(5), 1));
    }
}
