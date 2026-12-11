//! Accueil mobile (design 2025) : rail des serveurs, panneau (MP ou salons), panneau utilisateur flottant.
//! Cotes mesurées sur la capture de référence messages-clem-1 (1080x2400, ~3,43 px/dp, police x1,19).
use super::*;
use skia_safe::{Paint, PaintStyle, RRect};

pub(crate) const RAIL: f32 = 72.0;
const BTN: f32 = 48.0;
const PITCH: f32 = 60.0;
const BTN_R: f32 = 12.8;
const PANEL_X: f32 = 70.8;
const PANEL_R: f32 = 23.0;

fn white(a: f32) -> Color { Color::from_argb((a * 255.0).round() as u8, 255, 255, 255) }

#[derive(Clone)]
enum RailItem { Home, Favorites, UnreadDm(Id), Separator, Pending(Vec<Id>), Guild(Id), Folder { id: i64, color: Option<u32>, guilds: Vec<Id> }, Add }

impl App {
    fn rail_items(&self) -> Vec<RailItem> {
        let mut v = vec![RailItem::Home, RailItem::Favorites];
        for ch in self.store.dm_order() {
            if self.store.mentions.get(&ch.id).copied().unwrap_or(0) > 0 || (self.store.unread(ch) && ch.kind == ChannelType::Dm) {
                v.push(RailItem::UnreadDm(ch.id));
            }
        }
        // candidatures en attente (serveurs à formulaire) : groupe « sablier » en tête du rail, comme l'appli officielle
        let attente: Vec<Id> = self.store.join_requests.iter().filter(|j| self.store.guild(j.guild_id).is_none()).map(|j| j.guild_id).collect();
        if !attente.is_empty() { v.push(RailItem::Pending(attente)); }
        v.push(RailItem::Separator);
        for f in &self.store.folders {
            if f.id.is_some() && !f.guild_ids.is_empty() {
                v.push(RailItem::Folder { id: f.id.unwrap(), color: f.color, guilds: f.guild_ids.clone() });
            } else { for g in &f.guild_ids { v.push(RailItem::Guild(*g)); } }
        }
        v.push(RailItem::Add);
        v
    }

    pub(crate) fn badge(&self, c: &Canvas, cx: f32, cy: f32, n: u32, ring: Color) {
        let s = if n > 99 { "99+".to_string() } else { n.to_string() };
        let st = Style::new(12.0, 700, Color::WHITE);
        let (tw, _) = ui::measure(&self.text, &s, st);
        let h = 14.6;
        let w = (tw + 8.0).max(h);
        let r = Rect::from_xywh(cx - w / 2.0, cy - h / 2.0, w, h);
        ui::rrect(c, r.with_outset((2.6, 2.6)), h / 2.0 + 2.6, ring);
        ui::rrect(c, r, h / 2.0, self.theme.c("background-feedback-notification"));
        ui::label_centered(c, &self.text, &s, r, st, Some(1));
    }

    pub(crate) fn guild_icon_pub(&mut self, c: &Canvas, g: &Guild, r: Rect) { self.guild_icon(c, g, r) }

    fn guild_icon(&mut self, c: &Canvas, g: &Guild, r: Rect) { self.guild_icon_r(c, g, r, BTN_R) }

    /// Icône de serveur avec un rayon de coins donné (miniatures des dossiers fermés).
    fn guild_icon_r(&mut self, c: &Canvas, g: &Guild, r: Rect, rad: f32) {
        let url = g.icon.as_ref().map(|h| format!("{}/icons/{}/{}.png?size=96", self.cfg.cdn, g.id.0, h));
        let img = url.and_then(|u| self.image(&u));
        match img {
            Some(i) => ui::image_rrect(c, &i, r, rad),
            None => {
                ui::rrect(c, r, rad, self.theme.c("background-surface-higher"));
                let ac = Self::guild_acronym(&g.name);
                ui::label_centered(c, &self.text, &ac, r, Style::new((r.width() / 3.0).clamp(6.0, 16.0), 600, self.theme.c("text-default")), Some(1));
            }
        }
    }

    pub(crate) fn draw_home(&mut self, c: &Canvas) {
        let (w, h) = (self.w, self.h);
        c.clear(self.theme.c("background-base-lowest"));
        let top = self.inset_top;
        let bandeau = !self.maj.message.is_empty();
        let top = top + if bandeau { 44.0 } else { 0.0 };
        let panel_top = top + 4.1;
        // ---- rail
        let items = self.rail_items();
        let x = (RAIL - BTN) / 2.0;
        let mut y = top + 9.3 - self.sc_guilds.offset;
        let start = y;
        let fav_sel = self.fav.ouvert;
        let home_sel = !fav_sel && (self.tab == Tab::Messages || self.sel_guild.is_none());
        // glisser-déposer : cible courante, élément déplacé, écartement cumulé (les zones sont mesurées sans écartement)
        let cible = self.rail_cible();
        let glisse = self.gui.glisse.map(|g| g.elem);
        let mut ecart = 0.0f32;
        // découpage : le rail défile sous la barre d'état (et le bandeau), pas par-dessus
        c.save();
        c.clip_rect(Rect::from_xywh(-8.0, top, RAIL + 8.0, (h - self.inset_bottom - top).max(0.0)), None, true);
        for it in items {
            match it {
                RailItem::Home => {
                    let r = Rect::from_xywh(x, y, BTN, BTN);
                    ui::rrect(c, r, BTN_R, self.theme.c(if home_sel { "background-brand" } else { "background-surface-higher" }));
                    self.icons.draw(c, "ChatIcon", x + 12.0, y + 12.0, 24.0, if home_sel { Color::WHITE } else { self.theme.c("mobile-guildbar-icon-default") });
                    if home_sel { self.rail_pill(c, y, 40.0); } else { self.rail_dm_badge(c, x, y, BTN); }
                    self.hits.push((r, Action::SelectHome));
                    y += PITCH;
                }
                RailItem::Favorites => {
                    let r = Rect::from_xywh(x, y, BTN, BTN);
                    ui::rrect(c, r, BTN_R, self.theme.c(if fav_sel { "background-brand" } else { "background-surface-higher" }));
                    let ic = if self.icons.has("StarIcon") { "StarIcon" } else { "TextIcon" };
                    self.icons.draw(c, ic, x + 12.0, y + 12.0, 24.0, if fav_sel { Color::WHITE } else { self.theme.c("icon-muted") });
                    if fav_sel { self.rail_pill(c, y, 40.0); }
                    self.hits.push((r, Action::Fav(favoris::FA::Ouvrir)));
                    y += PITCH;
                }
                RailItem::UnreadDm(id) => {
                    if let Some(ch) = self.store.channel(id).cloned() {
                        if let Some(u) = ch.recipients.first().cloned() { self.avatar(c, &u, x, y, BTN, false); }
                        let n = self.store.mentions.get(&id).copied().unwrap_or(0);
                        if n > 0 { self.badge(c, x + BTN - 8.7, y + BTN - 9.3, n, self.theme.c("background-base-lowest")); }
                        self.rail_pill(c, y, 8.0);
                        self.hits.push((Rect::from_xywh(x, y, BTN, BTN), Action::OpenChannel(id)));
                    }
                    y += PITCH;
                }
                RailItem::Separator => {
                    ui::fill(c, Rect::from_xywh(x, y - 1.0, BTN, 0.9), white(0.12));
                    y += 11.7;
                }
                RailItem::Guild(gid) => {
                    if cible == Some(rail::Cible::Avant(Some(rail::Elem::Serveur(gid)))) { y += PITCH; ecart += PITCH; }
                    self.gui.zones.push((Rect::from_xywh(x - 4.0, y - ecart - 6.0, BTN + 8.0, PITCH), rail::Zone::Haut(rail::Elem::Serveur(gid), true)));
                    if let Some(g) = self.store.guild(gid).cloned() {
                        let sel = !home_sel && !fav_sel && self.sel_guild == Some(gid);
                        self.guild_icon(c, &g, Rect::from_xywh(x, y, BTN, BTN));
                        self.rail_guild_unread(c, gid, x, y, BTN, sel);
                        self.hits.push((Rect::from_xywh(x, y, BTN, BTN), Action::SelectGuild(gid)));
                        self.gui.rail_hits.push((Rect::from_xywh(x, y, BTN, BTN), guild::RailHit::Guild(gid)));
                        if glisse == Some(rail::Elem::Serveur(gid)) { ui::rrect(c, Rect::from_xywh(x, y, BTN, BTN), BTN_R, Color::from_argb(150, 0, 0, 0)); }
                        if cible == Some(rail::Cible::SurServeur(gid)) { ui::stroke_rrect(c, Rect::from_xywh(x - 3.0, y - 3.0, BTN + 6.0, BTN + 6.0), BTN_R + 3.0, 2.5, self.theme.c("background-brand")); }
                    }
                    y += PITCH;
                }
                RailItem::Add => {
                    if cible == Some(rail::Cible::Avant(None)) { y += PITCH; ecart += PITCH; }
                    let r = Rect::from_xywh(x, y, BTN, BTN);
                    ui::rrect(c, r, BTN_R, self.theme.c("background-surface-higher"));
                    self.icons.draw(c, "PlusLargeIcon", x + 12.0, y + 12.0, 24.0, self.theme.c("status-online"));
                    self.hits.push((r, Action::Creer(creer::CA::Open)));
                    y += PITCH;
                }
                RailItem::Pending(ids) => {
                    let ch = BTN + ids.len() as f32 * PITCH + 6.0;
                    ui::rrect(c, Rect::from_xywh(x - 3.6, y, BTN + 7.2, ch), 16.0, self.theme.c("background-surface-higher"));
                    let hr = Rect::from_xywh(x, y, BTN, BTN);
                    ui::rrect(c, hr, BTN_R, self.theme.c("background-mod-subtle"));
                    self.icons.draw(c, "HourglassIcon", x + 12.0, y + 12.0, 24.0, self.theme.c("icon-muted"));
                    if let Some(g) = ids.first() { self.hits.push((hr, Action::Cand(candidature::CD::Attente(*g)))); }
                    let mut gy = y + PITCH;
                    for gid in ids {
                        if let Some(j) = self.store.join_requests.iter().find(|j| j.guild_id == gid).cloned() {
                            let g = Guild { id: gid, name: j.name.clone(), icon: j.icon.clone(), ..Default::default() };
                            self.guild_icon(c, &g, Rect::from_xywh(x, gy, BTN, BTN));
                            // pastille horloge
                            let (cx, cy) = (x + BTN - 7.0, gy + BTN - 7.0);
                            ui::circle(c, cx, cy, 11.0, self.theme.c("background-surface-higher"));
                            ui::circle(c, cx, cy, 9.0, self.theme.c("background-mod-strong"));
                            self.icons.draw(c, "ClockIcon", cx - 6.5, cy - 6.5, 13.0, self.theme.c("icon-default"));
                            self.hits.push((Rect::from_xywh(x, gy, BTN, BTN), Action::Cand(candidature::CD::Attente(gid))));
                        }
                        gy += PITCH;
                    }
                    y += ch + 6.0;
                }
                RailItem::Folder { id, color, guilds } => {
                    if cible == Some(rail::Cible::Avant(Some(rail::Elem::Dossier(id)))) { y += PITCH; ecart += PITCH; }
                    let t = self.dossier_t(id);
                    let plein = t >= 0.999;
                    let n = guilds.len() as f32;
                    let ch = rail::hauteur_dossier(t, guilds.len(), BTN, PITCH);
                    let extra = if plein && matches!(cible, Some(rail::Cible::DansDossier { id: i, avant: Some(_) }) if i == id) { PITCH } else { 0.0 };
                    let mut inner = 0.0f32;
                    let fr = Rect::from_xywh(x - 3.6, y, BTN + 7.2, ch + extra);
                    let col = color.map(ui::rgb).unwrap_or(self.theme.c("background-brand"));
                    let hdr = Rect::from_xywh(x, y, BTN, BTN);
                    self.gui.rail_hits.push((hdr, guild::RailHit::Folder(id)));
                    self.hits.push((hdr, Action::Guild(guild::GA::BasculerDossier(id))));
                    let sel_dans = !home_sel && self.sel_guild.map(|g| guilds.contains(&g)).unwrap_or(false);
                    // ---- fermé : une case, fond teinté, grille 2x2 des quatre premiers serveurs
                    if t < 0.999 {
                        c.save_layer_alpha(None, ((1.0 - t) * 255.0) as u32);
                        ui::rrect(c, hdr, BTN_R, self.theme.c("background-surface-higher"));
                        ui::rrect(c, hdr, BTN_R, col.with_a(70));
                        let mini = (BTN - 12.0 - 3.0) / 2.0;
                        for (k, gid) in rail::apercu(&guilds).into_iter().enumerate() {
                            if let Some(g) = self.store.guild(gid).cloned() {
                                let (mx, my) = (x + 6.0 + (k % 2) as f32 * (mini + 3.0), y + 6.0 + (k / 2) as f32 * (mini + 3.0));
                                self.guild_icon_r(c, &g, Rect::from_xywh(mx, my, mini, mini), 5.0);
                            }
                        }
                        let (non_lu, mentions) = rail::cumul(&guilds, |g| (self.store.guild_unread(g), self.store.guild_mentions(g)));
                        self.rail_unread_pill(c, y, BTN, sel_dans, non_lu);
                        if mentions > 0 { self.badge(c, x + BTN - 8.7, y + BTN - 9.3, mentions, self.theme.c("background-base-lowest")); }
                        c.restore();
                    }
                    // ---- ouvert : en-tête (icône dossier) puis les serveurs, découpés pendant l'animation
                    if t > 0.001 {
                        c.save();
                        c.clip_rect(fr, None, true);
                        c.save_layer_alpha(None, (t * 255.0) as u32);
                        ui::rrect(c, fr, 16.0, self.theme.c("background-surface-higher"));
                        let ic = if self.icons.has("FolderIcon") { "FolderIcon" } else { "ChatIcon" };
                        self.icons.draw(c, ic, x + 12.0, y + 12.0, 24.0, col);
                        let mut gy = y + PITCH;
                        for gid in guilds {
                            if plein && matches!(cible, Some(rail::Cible::DansDossier { id: i, avant: Some(a) }) if i == id && a == gid) { gy += PITCH; inner = PITCH; }
                            if plein { self.gui.zones.push((Rect::from_xywh(x, gy - ecart - inner, BTN, PITCH - 6.0), rail::Zone::Enfant(id, gid))); }
                            if let Some(g) = self.store.guild(gid).cloned() {
                                if plein {
                                    self.gui.rail_hits.push((Rect::from_xywh(x, gy, BTN, BTN), guild::RailHit::Guild(gid)));
                                    self.hits.push((Rect::from_xywh(x, gy, BTN, BTN), Action::SelectGuild(gid)));
                                }
                                self.guild_icon(c, &g, Rect::from_xywh(x, gy, BTN, BTN));
                                self.rail_guild_unread(c, gid, x, gy, BTN, !home_sel && self.sel_guild == Some(gid));
                            }
                            gy += PITCH;
                        }
                        c.restore();
                        c.restore();
                    }
                    let _ = n;
                    if glisse == Some(rail::Elem::Dossier(id)) { ui::rrect(c, fr, 16.0, Color::from_argb(150, 0, 0, 0)); }
                    if matches!(cible, Some(rail::Cible::DansDossier { id: i, avant: None }) if i == id) { ui::stroke_rrect(c, fr, 16.0, 2.5, self.theme.c("background-brand")); }
                    self.gui.zones.push((Rect::from_xywh(x - 3.6, y - ecart, BTN + 7.2, ch), rail::Zone::Haut(rail::Elem::Dossier(id), false)));
                    y += ch + extra + 6.0;
                    ecart += extra;
                }
            }
        }
        c.restore();
        self.sc_guilds.max = (y - start - (h - top)).max(0.0) + 120.0;

        // ---- panneau
        let pr = Rect::from_xywh(PANEL_X, panel_top, w - PANEL_X + PANEL_R, h - self.inset_bottom - panel_top + PANEL_R);
        c.save(); c.clip_rect(Rect::from_xywh(0.0, 0.0, w, h - self.inset_bottom), None, true);
        ui::rrect(c, pr, PANEL_R, self.theme.c("background-base-low"));
        let mut p = Paint::default(); p.set_anti_alias(true); p.set_style(PaintStyle::Stroke); p.set_stroke_width(0.9); p.set_color(white(0.12));
        c.draw_rrect(RRect::new_rect_xy(pr.with_inset((0.45, 0.45)), PANEL_R, PANEL_R), &p);
        c.save();
        c.clip_rrect(RRect::new_rect_xy(pr.with_inset((1.0, 1.0)), PANEL_R, PANEL_R), None, true);
        if fav_sel { self.draw_fav_panel(c, panel_top); } else if home_sel { self.draw_dm_panel(c, panel_top); } else { self.draw_guild_panel(c, panel_top); }
        c.restore();
        c.restore();

        // ---- panneau utilisateur
        self.draw_user_panel(c);
        self.draw_rail_glisse(c);
        if bandeau {
            let r = Rect::from_xywh(0.0, self.inset_top, w, 44.0);
            ui::rrect(c, r, 0.0, self.theme.c("background-surface-higher"));
            let largeur = if self.maj.occupe { w - 20.0 } else { w - 90.0 };
            ui::label_vc(c, &self.text, &self.maj.message, 10.0, r.top, 44.0, self.st(13.0, 600, "text-default"), largeur);
            if !self.maj.occupe {
                let bouton = Rect::from_xywh(w - 76.0, r.top + 6.0, 70.0, 32.0);
                ui::rrect(c, bouton, 12.0, self.theme.c("background-brand"));
                let titre = if self.maj.disponible.is_some() { "Installer" } else { "Réessayer" };
                ui::label_centered(c, &self.text, titre, bouton, Style::new(13.0, 600, Color::WHITE), Some(1));
                self.hits.push((bouton, Action::Maj));
            }
        }
    }

    fn rail_pill(&self, c: &Canvas, btn_y: f32, ph: f32) {
        ui::rrect_radii(c, Rect::from_xywh(-4.0, btn_y + (BTN - ph) / 2.0, 8.0, ph), [4.0, 4.0, 4.0, 4.0], self.theme.c("text-strong"));
    }

    fn outlined_button(&self, c: &Canvas, r: Rect, radius: f32) {
        ui::rrect(c, r, radius, self.theme.c("background-surface-higher"));
        ui::stroke_rrect(c, r.with_inset((0.45, 0.45)), radius, 0.9, white(0.08));
    }

    fn draw_dm_panel(&mut self, c: &Canvas, panel_top: f32) {
        let w = self.w;
        let left = PANEL_X + 17.3;
        let right = w - 16.1;
        ui::label_bl(c, &self.text, "Messages", left, panel_top + 35.6, self.st(18.0, 800, "mobile-text-heading-primary"), right - left);
        // boutons : loupe, [pastille « ✉ N » des demandes], « Ajouter des amis » (réduit à l'icône et « … » avec la pastille), « + »
        self.cartes_zone = None;
        let nreq = self.store.message_requests().len();
        let by = panel_top + 49.6; let bh = 31.0;
        let sr = Rect::from_xywh(left, by, bh, bh);
        self.outlined_button(c, sr, 9.5);
        self.icons.draw(c, "MagnifyingGlassIcon", sr.left + 6.0, sr.top + 6.0, 19.0, self.theme.c("icon-default"));
        self.hits.push((sr, Action::Rech(recherche::RA::Open)));
        let plus = Rect::from_xywh(right - bh, by, bh, bh);
        ui::rrect(c, plus, 9.5, self.theme.c("background-brand"));
        self.icons.draw(c, "PlusLargeIcon", plus.left + 6.5, plus.top + 6.5, 18.0, Color::WHITE);
        self.hits.push((plus, Action::Friends(friends::FA::OpenNouveau)));
        let mut ax = sr.right + 12.4;
        if nreq > 0 {
            let pr = Rect::from_xywh(ax, by, 53.0, bh);
            self.outlined_button(c, pr, 9.5);
            self.icons.draw(c, "EnvelopeIcon", pr.left + 8.5, pr.top + 6.0, 19.0, self.theme.c("icon-default"));
            ui::label_vc(c, &self.text, &nreq.to_string(), pr.left + 30.5, pr.top, bh, self.st(15.0, 700, "text-default"), 20.0);
            // point bleu en haut à droite
            ui::circle(c, pr.right - 4.0, pr.top + 4.0, 6.0, self.theme.c("background-base-low"));
            ui::circle(c, pr.right - 4.0, pr.top + 4.0, 4.3, self.theme.c("background-brand"));
            self.hits.push((pr, Action::Req(requests::RA::OpenList)));
            ax = pr.right + 12.4;
        }
        let ar = Rect::from_xywh(ax, by, plus.left - 12.4 - ax, bh);
        self.outlined_button(c, ar, 9.5);
        let ic = if self.icons.has("UserPlusIcon") { "UserPlusIcon" } else { "GroupPlusIcon" };
        self.icons.draw(c, ic, ar.left + 12.6, ar.top + 6.3, 18.5, self.theme.c("icon-default"));
        if nreq > 0 {
            ui::label_vc(c, &self.text, "…", ar.left + 33.4, ar.top, bh, self.st(14.0, 600, "text-default"), 14.0);
        } else {
            ui::label_vc(c, &self.text, "Ajouter des amis", ar.left + 33.4, ar.top, bh, self.st(14.0, 600, "text-default"), ar.right - ar.left - 34.6 - 8.0);
        }
        self.hits.push((ar, Action::Friends(friends::FA::Open)));
        let mut y = by + bh + 9.8;
        // rangée horizontale de cartes : amis / correspondants en jeu, puis ceux qui ont un statut personnalisé (jamais les hors ligne)
        let cartes = self.cartes_accueil();
        if !cartes.is_empty() {
            let (cw, ch, gap) = (224.0f32, 86.5f32, 8.0f32);
            let zone = Rect::from_xywh(left, y, w - left, ch + 2.0);
            self.cartes_zone = Some(zone);
            let total = cartes.len() as f32 * (cw + gap) - gap;
            self.sc_cartes.max = (total - (w - left) + 16.0).max(0.0);
            self.sc_cartes.clamp();
            c.save();
            c.clip_rect(zone, None, true);
            let mut x = left - self.sc_cartes.offset;
            for (u, a) in &cartes {
                if x + cw > left - 40.0 && x < w { self.carte_accueil(c, u, a, x, y, cw, ch); }
                x += cw + gap;
            }
            c.restore();
            y += ch + 16.0;
        }
        // liste
        let list_top = y;
        let dms: Vec<Channel> = self.store.dm_order().into_iter().cloned().collect();
        let need: Vec<Id> = dms.iter().filter(|d| !self.store.previews.contains_key(&d.id) && !self.preview_req.contains(&d.id)).map(|d| d.id).take(20).collect();
        for id in need { self.preview_req.insert(id); self.cmd(Command::FetchPreview { channel: id }); }
        // découpage : la liste défile sous l'en-tête fixe (titre, boutons, rangée de cartes)
        c.save();
        c.clip_rect(Rect::from_xywh(PANEL_X, list_top, self.w - PANEL_X, (self.h - self.inset_bottom - list_top).max(0.0)), None, true);
        let mut ry = list_top - self.sc_dms.offset;
        let me = self.store.me.as_ref().map(|m| m.id);
        for dm in &dms {
            let row_h = 55.4;
            if ry > self.h { break; }
            if ry + row_h > list_top - 60.0 {
                let dim = self.store.chan_muted(dm.id);
                if dim { c.save_layer_alpha(None, 115); }
                // zone de la ligne posée avant le dessin : la pastille de tag, dessinée dessus, reste touchable
                self.hits.push((Rect::from_xywh(PANEL_X, ry, w - PANEL_X, row_h), Action::OpenChannel(dm.id)));
                self.dm_row(c, dm, left, ry, right, me);
                if dim { c.restore(); }
            }
            self.req.dm_hits.push((Rect::from_xywh(PANEL_X, ry, w - PANEL_X, row_h), dm.id));
            // avatar d'un MP : feuille de profil
            if let (ChannelType::Dm, Some(u)) = (dm.kind, dm.recipients.first()) { self.hits.push((Rect::from_xywh(left - 6.0, ry + 4.0, 44.0, 46.0), Action::Profile(profile::PA::Open(u.id, None)))); }
            ry += row_h;
        }
        // « Inviter plus d'amis » : partage d'un lien d'invitation d'ami (endpoint non confirmé : « Bientôt »)
        if ry < self.h {
            ry += 8.0;
            ui::label_vc(c, &self.text, "Inviter plus d'amis", left, ry, 40.0, self.st(17.0, 700, "text-strong"), right - left - 90.0);
            let ic = self.theme.c("icon-default");
            self.icons.draw(c, "ShareIcon", right - 76.0, ry + 8.0, 24.0, ic);
            self.icons.draw(c, "LinkIcon", right - 36.0, ry + 8.0, 24.0, ic);
            self.hits.push((Rect::from_xywh(left, ry, right - left + 16.0, 40.0), Action::Accueil(accueil::AA::Bientot)));
            ry += 48.0;
        }
        c.restore();
        self.sc_dms.max = (ry + self.sc_dms.offset - list_top - (self.h - list_top - 100.0)).max(0.0);
    }

    /// Amis et correspondants à afficher dans la rangée de cartes : activité d'abord, puis statut personnalisé.
    fn cartes_accueil(&self) -> Vec<(User, Activity)> {
        let mut vus: Vec<Id> = Vec::new();
        let mut cands: Vec<(User, &str, Option<Activity>, Option<Activity>)> = Vec::new();
        let dms = self.store.dm_order().into_iter().filter(|ch| ch.kind == ChannelType::Dm).filter_map(|ch| ch.recipients.first().cloned());
        let amis = self.store.relationships.iter().filter(|r| r.kind == 1).map(|r| r.user.clone());
        for u in dms.chain(amis) {
            if vus.contains(&u.id) { continue; }
            vus.push(u.id);
            cands.push((u.clone(), self.store.status(u.id), self.store.game(u.id).cloned(), self.store.custom_status(u.id).cloned()));
        }
        ordonner_cartes(cands)
    }

    /// Une carte de la rangée : image carrée (jeu ou emoji du statut) à gauche, avatar, nom et texte à droite.
    fn carte_accueil(&mut self, c: &Canvas, u: &User, a: &Activity, x: f32, y: f32, cw: f32, ch: f32) {
        let cr = Rect::from_xywh(x, y, cw, ch);
        ui::rrect(c, cr, 20.0, self.theme.c("background-surface-high"));
        ui::stroke_rrect(c, cr.with_inset((0.45, 0.45)), 20.0, 0.9, white(0.08));
        let art = Rect::from_xywh(cr.left + 8.8, cr.top + 8.0, 70.5, 70.5);
        ui::rrect(c, art, 9.0, self.theme.c("background-mod-normal"));
        if a.kind == 4 {
            match a.emoji.as_ref() {
                Some(e) if e.id.is_some() => {
                    self.dessiner_emoji(c, e.id.unwrap(), e.animated, art.with_inset((11.0, 11.0)));
                }
                Some(e) => if let Some(n) = e.name.as_deref() { ui::label_centered(c, &self.text, n, art, Style::new(40.0, 400, Color::WHITE), Some(1)); },
                None => {}
            }
        } else if let Some(key) = a.assets.as_ref().and_then(|x| x.large_image.clone()) {
            let url = format!("{}/app-assets/{}.png", self.cfg.cdn, key);
            if let Some(img) = self.image(&url) { ui::image_rrect(c, &img, art, 9.0); }
        } else {
            let gi = if self.icons.has("GameControllerIcon") { "GameControllerIcon" } else { "AppsIcon" };
            self.icons.draw(c, gi, art.left + 19.0, art.top + 19.0, 32.0, self.theme.c("icon-muted"));
        }
        ui::stroke_rrect(c, art, 9.0, 0.9, white(0.12));
        let tx = art.right + 9.8;
        self.avatar_deco(c, u, tx, cr.top + 8.0, 28.0, true);
        let nom_w = cr.right - tx - 12.0;
        ui::label_bl(c, &self.text, u.display_name(), tx, cr.top + 51.0, self.st(15.0, 500, "text-default"), nom_w);
        let texte = if a.kind == 4 { a.state.clone().unwrap_or_default() } else { a.name.clone() };
        ui::label_bl(c, &self.text, &texte, tx, cr.top + 74.0, self.st(14.0, 500, "text-muted"), nom_w);
        if a.kind == 0 {
            let gi = if self.icons.has("GameControllerIcon") { "GameControllerIcon" } else { "AppsIcon" };
            self.icons.draw(c, gi, cr.right - 22.0, cr.top + 8.5, 14.0, self.theme.c("status-online"));
        }
        self.hits.push((cr, Action::Profile(profile::PA::Open(u.id, None))));
    }

    fn dm_row(&mut self, c: &Canvas, dm: &Channel, left: f32, ry: f32, right: f32, me: Option<Id>) {
        let avatar_y = ry + 12.2;
        let name_bl = ry + 13.0 + 11.7;
        // plaque du correspondant (MP seulement) : ligne arrondie à fond de palette, mesurée sur l'officiel
        let plaque = if dm.kind == ChannelType::Dm {
            match dm.recipients.first().cloned() {
                Some(u) => {
                    let pr = Rect::from_xywh(left - 8.5, ry + 2.2, self.w - 9.0 - (left - 8.5), 51.0);
                    let ok = self.dessiner_plaque(c, pr, 16.0, &u);
                    if ok { ui::stroke_rrect(c, pr.with_inset((0.45, 0.45)), 16.0, 0.9, white(0.12)); }
                    ok
                }
                None => false,
            }
        } else { false };
        let sub_bl = name_bl + 19.0;
        let is_group = dm.kind == ChannelType::GroupDm;
        if is_group {
            let r = dm.recipients.clone();
            if let Some(a) = r.first() { self.avatar(c, a, left, avatar_y - 2.8, 19.6, false); }
            if let Some(b) = r.get(1) {
                let (bx, by) = (left + 12.0, avatar_y - 2.8 + 11.7);
                ui::circle(c, bx + 9.8, by + 9.8, 9.8 + 2.2, self.theme.c("background-base-low"));
                self.avatar(c, b, bx, by, 19.6, false);
            }
        } else if let Some(u) = dm.recipients.first().cloned() {
            self.avatar_deco(c, &u, left, avatar_y - 2.8, 32.0, true);
        }
        let tx = left + 32.0 + 10.7;
        // horodatage + épingle à droite
        let ts = dm.last_message_id.map(|m| self.clock.short_ago(m.timestamp_ms() as i64)).unwrap_or_default();
        let st_t = self.st(12.0, 500, "text-muted");
        if plaque && !ts.is_empty() {
            // pastille sombre derrière l'horodatage pour rester lisible sur l'image
            let w0 = ui::measure(&self.text, &ts, st_t).0;
            ui::rrect(c, Rect::from_xywh(right - 4.3 - w0 - 6.0, name_bl - 18.0, w0 + 12.0, 21.0), 6.0, ui::alpha(Color::BLACK, 0.5));
        }
        let tw = ui::label_bl_right(c, &self.text, &ts, right - 4.3, name_bl - 1.8, st_t);
        let mut name_right = right - 4.3 - tw - 6.0;
        if self.store.pinned_dms.contains(&dm.id) {
            let pin = if self.icons.has("PinIcon") { "PinIcon" } else { "StarIcon" };
            self.icons.draw(c, pin, name_right - 13.5, name_bl - 13.4, 13.0, self.theme.c("icon-muted"));
            name_right -= 21.0;
        }
        let (title, user) = match dm.kind {
            ChannelType::GroupDm => (dm.name.clone().unwrap_or_else(|| dm.recipients.iter().map(|u| u.display_name()).collect::<Vec<_>>().join(", ")), None),
            _ => (dm.recipients.first().map(|u| u.display_name().to_string()).unwrap_or_default(), dm.recipients.first().cloned()),
        };
        let unread = self.store.unread(dm);
        let name_st = {
            let mut s = self.st(16.0, if unread { 600 } else { 500 }, if unread { "text-strong" } else { "text-muted" });
            if user.as_ref().and_then(|u| u.display_name_styles.as_ref()).is_some() { s.weight = 800; s.italic = true; }
            s
        };
        // tag de serveur
        let tag = user.as_ref().and_then(|u| u.primary_guild.clone()).filter(|p| p.identity_enabled && p.tag.is_some());
        let tag_w = tag.as_ref().map(|t| 18.0 + ui::measure(&self.text, t.tag.as_deref().unwrap_or(""), self.st(14.0, 600, "text-default")).0 + 4.0).unwrap_or(0.0);
        let nw = ui::label_bl(c, &self.text, &title, tx, name_bl, name_st, (name_right - tx - if tag.is_some() { tag_w + 4.0 } else { 0.0 }).max(10.0));
        if let (Some(t), Some(u)) = (tag, user.as_ref()) { self.guild_tag(c, u, &t, tx + nw + 4.0, name_bl); }
        // sous-titre : statut perso (bots), jeu, ou dernier message
        let sub_st = self.st(15.0, 500, "text-muted");
        let mut sx = tx;
        let maxw = right - tx - self.dm_row_badge(c, dm, right, sub_bl);
        if let Some(u) = &user {
            if let Some(g) = self.store.game(u.id).cloned() {
                let gi = if self.icons.has("GameControllerIcon") { "GameControllerIcon" } else { "AppsIcon" };
                self.icons.draw(c, gi, sx, sub_bl - 12.5, 15.0, self.theme.c("status-online"));
                sx += 19.0;
                ui::label_bl(c, &self.text, &g.name, sx, sub_bl, sub_st, maxw - 19.0);
                return;
            }
            if let Some(cs) = self.store.custom_status(u.id).cloned() {
                if u.bot || self.store.previews.get(&dm.id).is_none() {
                    ui::label_bl(c, &self.text, cs.state.as_deref().unwrap_or(""), sx, sub_bl, sub_st, maxw);
                    return;
                }
            }
        }
        if let Some(m) = self.store.previews.get(&dm.id).cloned() {
            let mine = Some(m.author.id) == me;
            let who = if mine { "Toi".to_string() } else { m.author.display_name().to_string() };
            if m.kind == 1 {
                let target = m.mentions.first().map(|u| u.display_name().to_string()).unwrap_or_default();
                ui::label_bl(c, &self.text, &format!("{who} a ajouté {target} au groupe."), sx, sub_bl, sub_st, maxw);
                return;
            }
            let body = if m.content.is_empty() && !m.attachments.is_empty() {
                let n = m.attachments.len();
                let s = format!("{who}: {n} fichier{}", if n > 1 { "s" } else { "" });
                let w2 = ui::label_bl(c, &self.text, &s, sx, sub_bl, sub_st, maxw - 20.0);
                self.icons.draw(c, if self.icons.has("AttachmentIcon") { "AttachmentIcon" } else { "LinkIcon" }, sx + w2 + 5.0, sub_bl - 12.0, 14.0, self.theme.c("icon-muted"));
                return;
            } else { format!("{who}: {}", self.plain_preview(&m.content)) };
            ui::label_bl(c, &self.text, &body, sx, sub_bl, sub_st, maxw);
        }
    }

    /// Badge de tag de serveur : fond arrondi, icône du badge, texte.
    fn guild_tag(&mut self, c: &Canvas, _u: &User, t: &PrimaryGuild, x: f32, baseline: f32) -> f32 { self.guild_tag_sized(c, t, x, baseline, 14.0) }

    pub(crate) fn guild_tag_sized(&mut self, c: &Canvas, t: &PrimaryGuild, x: f32, baseline: f32, size: f32) -> f32 {
        let k = size / 14.0;
        let text = t.tag.clone().unwrap_or_default();
        let st = self.st(size, 600, "text-default");
        let (tw, _) = ui::measure(&self.text, &text, st);
        let r = Rect::from_xywh(x, baseline - 15.5 * k, (4.0 + 13.0 + 2.0 + 4.0) * k + tw, 18.6 * k);
        ui::rrect(c, r, 4.0 * k, self.theme.c("background-mod-normal"));
        if let Some(b) = &t.badge {
            // CDN réel : /clan-badges/<serveur>/<badge>.png (le faux backend garde son chemin)
            let url = match (self.cfg.official, t.identity_guild_id) {
                (true, Some(g)) => format!("{}/clan-badges/{}/{}.png?size=32", self.cfg.cdn, g.0, b),
                _ => format!("{}/guild-tag-badges/{}.png", self.cfg.cdn, b),
            };
            if let Some(img) = self.image(&url) { ui::image_rrect(c, &img, Rect::from_xywh(r.left + 3.5 * k, r.top + 2.7 * k, 13.0 * k, 13.0 * k), 0.0); }
        }
        ui::label_bl(c, &self.text, &text, r.left + 19.5 * k, baseline, st, tw + 2.0);
        self.tag_zone(r.with_outset((3.0, 6.0)), t);
        r.width()
    }

    /// Avatar avec décoration éventuelle et pastille de statut.
    pub(crate) fn avatar_deco(&mut self, c: &Canvas, u: &User, x: f32, y: f32, size: f32, status: bool) {
        self.avatar(c, u, x, y, size, status);
        if let Some(d) = &u.avatar_decoration_data {
            let url = format!("{}/avatar-decoration-presets/{}.png", self.cfg.cdn, d.asset);
            if let Some(img) = self.image(&url) {
                let ds = size * 1.2 * 1.08;
                c.save();
                let r = Rect::from_xywh(x + size / 2.0 - ds / 2.0, y + size / 2.0 - ds / 2.0, ds, ds);
                c.draw_image_rect(&img, None, r, &Paint::default());
                c.restore();
                if status { self.status_dot(c, u.id, x, y, size); }
            }
        }
    }

    fn draw_user_panel(&mut self, c: &Canvas) {
        let Some(mut me) = self.store.me.clone() else { return };
        // tag et plaque : READY les fournit, sinon les messages où j'apparais (annuaire des utilisateurs)
        if let Some(u) = self.store.users.get(&me.id) {
            if me.primary_guild.is_none() { me.primary_guild = u.primary_guild.clone(); }
            if me.collectibles.is_none() { me.collectibles = u.collectibles.clone(); }
        }
        let w = self.w;
        let bottom = self.h - self.inset_bottom - 8.0;
        let r = Rect::from_xywh(16.0, bottom - 56.0, w - 32.0, 56.0);
        ui::rrect(c, r, 20.0, self.theme.c("background-surface-high"));
        // plaque de pseudo (rendu commun)
        self.dessiner_plaque(c, r, 20.0, &me);
        ui::stroke_rrect(c, r.with_inset((0.45, 0.45)), 20.0, 0.9, white(0.12));
        // avatar débordant
        let asz = 52.0;
        let ax = r.left - 1.2; let ay = r.top + (r.height() - asz) / 2.0 + 1.0;
        self.avatar_deco(c, &me, ax, ay, asz, false);
        self.status_dot(c, me.id, ax, ay, asz);
        let tx = r.left + 71.3 - 16.0 + 16.0 - 16.0 + 16.0;
        let tx = tx.max(ax + asz + 12.0);
        let nst = { let mut s = self.st(16.0, 800, "text-strong"); s.italic = me.display_name_styles.is_some(); s };
        let nw = ui::label_bl(c, &self.text, me.display_name(), tx, r.top + 24.4, nst, 120.0);
        let mut nx = tx + nw + 5.0;
        if let Some(t) = me.primary_guild.clone().filter(|p| p.identity_enabled) { nx += self.guild_tag(c, &me, &t, nx, r.top + 24.4) + 6.0; }
        self.icons.draw(c, "ChevronSmallDownIcon", nx, r.top + 9.0, 18.0, self.theme.c("icon-default"));
        if let Some(cs) = self.store.custom_status(me.id).cloned() {
            let mut sx = tx;
            if let Some((e, anim)) = cs.emoji.as_ref().and_then(|e| e.id.map(|i| (i, e.animated))) {
                self.dessiner_emoji(c, e, anim, Rect::from_xywh(sx - 0.6, r.top + 31.0, 14.6, 14.6));
                sx += 19.0;
            }
            let mut st = self.st(14.0, 600, "text-muted"); st.italic = true;
            ui::label_bl(c, &self.text, cs.state.as_deref().unwrap_or(""), sx, r.top + 47.9, st, r.right - sx - 70.0);
        }
        // cloche
        let br = Rect::from_xywh(r.right - 11.7 - 52.5, r.top + 13.4, 52.5, 30.6);
        ui::rrect(c, br, 10.0, ui::alpha(Color::BLACK, 0.55));
        self.icons.draw(c, "BellIcon", br.left + 8.0, br.top + 5.5, 19.5, Color::WHITE);
        // comme l'officiel : la cloche ne compte que les demandes d'ami reçues (type 3)
        let total = self.store.relationships.iter().filter(|r| r.kind == 3).count() as u32;
        if total > 0 { self.badge(c, br.left + 36.5, br.top + 15.0, total, Color::TRANSPARENT); }
        self.hits.push((r, Action::Tab(Tab::You)));
        self.hits.push((br.with_outset((6.0, 8.0)), Action::Tab(Tab::Notifications)));
    }

    pub(crate) fn status_dot(&self, c: &Canvas, uid: Id, x: f32, y: f32, size: f32) { self.status_dot_sur(c, uid, x, y, size, self.theme.c("background-base-low")); }
    /// Pastille de statut ; `fond` : couleur de l'anneau (fond derrière l'avatar). Grands avatars : pastille
    /// proportionnellement plus petite (profil, avatar 80 → ~16 dp, mesuré sur l'officiel).
    pub(crate) fn status_dot_sur(&self, c: &Canvas, uid: Id, x: f32, y: f32, size: f32, fond: Color) {
        // compte système officiel : jamais de pastille de statut
        if self.store.users.get(&uid).map(|u| u.system).unwrap_or(false) || uid.0 == 643945264868098049 { return; }
        let s = self.store.status(uid).to_string();
        let d = if size > 48.0 { 17.0 - (size - 48.0) * 0.03 } else { size * 0.3125 + 2.0 };
        let (decal, ring) = if size > 48.0 { (size * 0.146, 3.0) } else { (d / 2.0 - 0.6, 2.6) };
        let (cx, cy) = (x + size - decal, y + size - decal);
        ui::circle(c, cx, cy, d / 2.0 + ring, fond);
        match s.as_str() {
            "online" => ui::circle(c, cx, cy, d / 2.0, self.theme.c("status-online")),
            "idle" => { ui::circle(c, cx, cy, d / 2.0, self.theme.c("status-warning")); ui::circle(c, cx - d * 0.18, cy - d * 0.18, d * 0.3, fond); }
            "dnd" => { ui::circle(c, cx, cy, d / 2.0, self.theme.c("status-danger")); ui::rrect(c, Rect::from_xywh(cx - d * 0.31, cy - d * 0.1, d * 0.62, d * 0.2), d * 0.1, fond); }
            _ => { ui::circle(c, cx, cy, d / 2.0, self.theme.c("icon-status-offline")); ui::circle(c, cx, cy, d * 0.22, fond); }
        }
    }
}

impl App {
    /// Aperçu sans balisage markdown (comme la liste des MP officielle), mentions résolues.
    pub(crate) fn plain_preview(&self, s: &str) -> String {
        use crate::markdown::{Block, Run, RunKind};
        let run = |r: &Run| -> String {
            match &r.kind {
                RunKind::UserMention(id) => format!("@{}", self.store.users.get(&Id(*id)).map(|u| u.display_name().to_string()).unwrap_or_else(|| "utilisateur-inconnu".into())),
                RunKind::ChannelMention(id) => format!("#{}", self.store.channel(Id(*id)).and_then(|c| c.name.clone()).unwrap_or_else(|| "salon-inconnu".into())),
                RunKind::RoleMention(_) => "@rôle".into(),
                RunKind::CustomEmoji { name, .. } => format!(":{name}:"),
                _ => r.text.clone(),
            }
        };
        let mut out = String::new();
        for b in crate::markdown::parse(s) {
            let runs = match b {
                Block::Para(r) | Block::Heading(_, r) | Block::Subtext(r) => r,
                Block::List { runs, .. } => runs,
                Block::Code { text, .. } => { out.push_str(&text.replace('\n', " ")); out.push(' '); continue; }
                Block::Quote(inner) => { out.push_str(&inner.iter().map(|b| match b { Block::Para(r) => r.iter().map(&run).collect::<String>(), _ => String::new() }).collect::<Vec<_>>().join(" ")); out.push(' '); continue; }
            };
            for r in &runs { out.push_str(&run(r)); }
            out.push(' ');
        }
        out.trim().replace('\n', " ")
    }
}

/// Tri de la rangée de cartes de l'accueil : activité (jeu) d'abord, puis statut personnalisé non vide ;
/// les hors ligne et invisibles sont exclus, l'ordre d'origine est conservé dans chaque groupe.
pub(crate) fn ordonner_cartes(cands: Vec<(User, &str, Option<Activity>, Option<Activity>)>) -> Vec<(User, Activity)> {
    let mut jeux = Vec::new();
    let mut statuts = Vec::new();
    for (u, st, jeu, cs) in cands {
        if st == "offline" || st == "invisible" { continue; }
        if let Some(j) = jeu { jeux.push((u, j)); }
        else if let Some(cs) = cs.filter(|a| a.state.as_deref().map(|s| !s.is_empty()).unwrap_or(false) || a.emoji.is_some()) { statuts.push((u, cs)); }
    }
    jeux.extend(statuts);
    jeux
}

#[cfg(test)]
mod tests_cartes {
    use super::*;
    fn u(n: u64) -> User { User { id: Id(n), username: format!("u{n}"), ..Default::default() } }
    fn jeu(n: &str) -> Activity { Activity { name: n.into(), kind: 0, ..Default::default() } }
    fn statut(t: &str) -> Activity { Activity { name: "Custom Status".into(), kind: 4, state: Some(t.into()), ..Default::default() } }
    #[test]
    fn jeu_puis_statut_sans_hors_ligne() {
        let r = ordonner_cartes(vec![
            (u(1), "online", None, Some(statut("Bonjour"))),
            (u(2), "offline", Some(jeu("X")), None),
            (u(3), "idle", Some(jeu("Y")), Some(statut("Z"))),
            (u(4), "online", None, None),
            (u(5), "invisible", None, Some(statut("caché"))),
            (u(6), "dnd", Some(jeu("W")), None),
            (u(7), "online", None, Some(statut(""))),
        ]);
        let ids: Vec<u64> = r.iter().map(|(x, _)| x.id.0).collect();
        assert_eq!(ids, vec![3, 6, 1]);
        assert_eq!(r[0].1.kind, 0);
        assert_eq!(r[2].1.kind, 4);
    }
    #[test]
    fn personne_pas_de_rangee() {
        assert!(ordonner_cartes(vec![(u(1), "online", None, None), (u(2), "offline", Some(jeu("X")), None)]).is_empty());
    }
}
