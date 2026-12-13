//! Accueil mobile Ignis : contenu pleine largeur (salons du serveur, MP ou favoris), et navigation
//! pour le pouce en bas de l'écran : dock horizontal des serveurs posé sur une barre d'onglets
//! flottante en pilule (Accueil, MP, Notifications, Vous ; libellé seulement sur l'onglet actif).
use super::*;
use skia_safe::{Paint, PaintStyle, PathEffect, RRect};

/// Le panneau commence au bord gauche : plus de rail vertical.
pub(crate) const RAIL: f32 = 0.0;
/// Barre d'onglets : hauteur, marge basse, écart avec le dock.
pub(crate) const TABS_H: f32 = 64.0;
const NAV_BAS: f32 = 6.0;
const DOCK_GAP: f32 = 8.0;
/// Dock des serveurs : icônes de 46 dp (rayon 15), écart 9 dp, marge intérieure 9 dp.
const SV: f32 = 46.0;
const SV_R: f32 = 15.0;
const SV_GAP: f32 = 9.0;
const DOCK_PAD: f32 = 9.0;
pub(crate) const DOCK_H: f32 = SV + 2.0 * DOCK_PAD;
/// Rayon des icônes de serveur ailleurs (miniatures, glisser).
const BTN_R: f32 = SV_R;

/// Couleurs des serveurs sans icône (palette de la maquette), choisies d'après l'identifiant.
pub(crate) const TEINTES: [u32; 6] = [0xe76f51, 0xe9a03b, 0xc25b3f, 0xd6457a, 0x6f9a7a, 0x2f8f9d];
pub(crate) fn teinte(id: u64) -> Color { ui::rgb(TEINTES[((id >> 22) ^ id) as usize % TEINTES.len()]) }

#[derive(Clone)]
enum DockItem { Favorites, Pending(Vec<Id>), Guild(Id), Folder { id: i64, color: Option<u32>, guilds: Vec<Id> }, Separator, Add }

impl App {
    fn dock_items(&self) -> Vec<DockItem> {
        let mut v = vec![DockItem::Favorites];
        // candidatures en attente (serveurs à formulaire) : groupe « sablier » en tête du dock
        let attente: Vec<Id> = self.store.join_requests.iter().filter(|j| self.store.guild(j.guild_id).is_none()).map(|j| j.guild_id).collect();
        if !attente.is_empty() { v.push(DockItem::Pending(attente)); }
        for f in &self.store.folders {
            if let (Some(id), false) = (f.id, f.guild_ids.is_empty()) {
                v.push(DockItem::Folder { id, color: f.color, guilds: f.guild_ids.clone() });
            } else { for g in &f.guild_ids { v.push(DockItem::Guild(*g)); } }
        }
        v.push(DockItem::Separator);
        v.push(DockItem::Add);
        v
    }

    /// Pastille de compteur (dégradé flamme, anneau de la couleur du fond).
    pub(crate) fn badge(&self, c: &Canvas, cx: f32, cy: f32, n: u32, ring: Color) {
        let s = if n > 99 { "99+".to_string() } else { n.to_string() };
        let st = Style::new(11.0, 800, Color::WHITE);
        let (tw, _) = ui::measure(&self.text, &s, st);
        let h = 18.0;
        let w = (tw + 10.0).max(h);
        let r = Rect::from_xywh(cx - w / 2.0, cy - h / 2.0, w, h);
        if ring.a() > 0 { ui::rrect(c, r.with_outset((2.5, 2.5)), h / 2.0 + 2.5, ring); }
        let (cols, pos) = self.theme.flamme();
        ui::grad_rrect(c, r, h / 2.0, &cols, &pos);
        ui::label_centered(c, &self.text, &s, r, st, Some(1));
    }

    pub(crate) fn guild_icon_pub(&mut self, c: &Canvas, g: &Guild, r: Rect) { self.guild_icon(c, g, r) }

    fn guild_icon(&mut self, c: &Canvas, g: &Guild, r: Rect) { self.guild_icon_r(c, g, r, BTN_R * r.width() / SV) }

    /// Icône de serveur avec un rayon de coins donné ; sans image : initiales blanches sur une teinte de la palette.
    fn guild_icon_r(&mut self, c: &Canvas, g: &Guild, r: Rect, rad: f32) {
        let url = g.icon.as_ref().map(|h| format!("{}/icons/{}/{}.png?size=96", self.cfg.cdn, g.id.0, h));
        let img = url.and_then(|u| self.image(&u));
        match img {
            Some(i) => ui::image_rrect(c, &i, r, rad),
            None => {
                ui::rrect(c, r, rad, teinte(g.id.0));
                let ac: String = Self::guild_acronym(&g.name).chars().take(2).collect::<String>().to_uppercase();
                ui::label_centered(c, &self.text, &ac, r, Style::new((r.width() * 0.37).clamp(6.0, 18.0), 800, Color::WHITE), Some(1));
            }
        }
    }

    /// Hauteur réservée en bas de l'écran par la navigation (au-dessus de la barre système).
    pub(crate) fn nav_h(&self) -> f32 { NAV_BAS + TABS_H + if self.dock_visible() { DOCK_GAP + DOCK_H } else { 0.0 } + 10.0 }
    /// Le dock des serveurs n'apparaît que sur l'onglet Accueil.
    fn dock_visible(&self) -> bool { self.tab == Tab::Servers }
    /// Zone du dock (défilement horizontal), si affiché.
    pub(crate) fn dock_zone(&self) -> Option<Rect> {
        if !self.dock_visible() || self.store.me.is_none() { return None; }
        let bottom = self.h - self.inset_bottom - NAV_BAS - TABS_H - DOCK_GAP;
        Some(Rect::from_xywh(10.0, bottom - DOCK_H, self.w - 20.0, DOCK_H))
    }

    /// Fond « verre » des barres flottantes : surface translucide, trait, ombre portée.
    fn verre(&self, c: &Canvas, r: Rect, radius: f32) {
        let ombre = if self.theme.clair() { Color::from_argb(31, 60, 30, 10) } else { Color::from_argb(90, 0, 0, 0) };
        ui::shadow(c, r, radius, ombre, 30.0, 12.0);
        ui::rrect(c, r, radius, self.theme.c("ig-glass"));
        ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), radius, 1.0, self.theme.c("ig-line"));
    }

    pub(crate) fn draw_home(&mut self, c: &Canvas) {
        let (w, h) = (self.w, self.h);
        c.clear(self.theme.c("ig-bg"));
        let top = self.inset_top;
        let bandeau = !self.maj.message.is_empty();
        let top = top + if bandeau { 44.0 } else { 0.0 };
        let panel_top = top + 4.0;
        let fav_sel = self.fav.ouvert && self.tab == Tab::Servers;
        // Accueil sans serveur choisi : le premier serveur du dock
        if self.tab == Tab::Servers && !fav_sel && self.sel_guild.is_none() {
            if let Some(g) = self.premier_serveur() { self.sel_guild = Some(g); }
        }
        c.save(); c.clip_rect(Rect::from_xywh(0.0, 0.0, w, h - self.inset_bottom), None, true);
        if fav_sel { self.draw_fav_panel(c, panel_top); }
        else if self.tab == Tab::Messages { self.draw_dm_panel(c, panel_top); }
        else if self.sel_guild.is_some() { self.draw_guild_panel(c, panel_top); }
        else { self.draw_accueil_vide(c, panel_top); }
        c.restore();
        self.draw_rail_glisse(c);
        if bandeau {
            let r = Rect::from_xywh(0.0, self.inset_top, w, 44.0);
            ui::rrect(c, r, 0.0, self.theme.c("ig-surface"));
            ui::fill(c, Rect::from_xywh(0.0, r.bottom - 1.0, w, 1.0), self.theme.c("ig-line"));
            let largeur = if self.maj.occupe { w - 20.0 } else { w - 96.0 };
            ui::label_vc(c, &self.text, &self.maj.message, 14.0, r.top, 44.0, self.st(13.0, 600, "text-default"), largeur);
            if !self.maj.occupe {
                let bouton = Rect::from_xywh(w - 82.0, r.top + 6.0, 74.0, 32.0);
                self.fond_primaire(c, bouton, 11.0);
                let titre = if self.maj.disponible.is_some() { "Installer" } else { "Réessayer" };
                ui::label_centered(c, &self.text, titre, bouton, Style::new(13.0, 700, self.theme.c("ig-on-accent")), Some(1));
                self.hits.push((bouton, Action::Maj));
            }
        }
    }

    /// Premier serveur du dock (ordre des dossiers).
    fn premier_serveur(&self) -> Option<Id> {
        self.store.folders.iter().flat_map(|f| f.guild_ids.iter()).copied().find(|g| self.store.guild(*g).is_some())
            .or_else(|| self.store.guilds.first().map(|g| g.id))
    }

    /// Onglet Accueil sans aucun serveur : invitation à en créer ou en rejoindre un.
    fn draw_accueil_vide(&mut self, c: &Canvas, panel_top: f32) {
        let w = self.w;
        ui::label_bl(c, &self.text, "Accueil", 16.0, panel_top + 34.0, self.st(26.0, 800, "text-strong"), w - 32.0);
        let carte = Rect::from_xywh(16.0, panel_top + 64.0, w - 32.0, 168.0);
        ui::rrect(c, carte, 18.0, self.theme.c("ig-surface"));
        ui::stroke_rrect(c, carte.with_inset((0.5, 0.5)), 18.0, 1.0, self.theme.c("ig-line"));
        ui::label(c, &self.text, "Aucun serveur pour l'instant", carte.left + 18.0, carte.top + 18.0, self.st(17.0, 700, "text-strong"), carte.width() - 36.0);
        let p = text::simple(&self.text, "Crée un serveur pour tes amis ou rejoins-en un avec un lien d'invitation.", self.st(14.0, 400, "text-muted").lh(20.0), carte.width() - 36.0, Some(3), TextAlign::Left);
        p.paint(c, (carte.left + 18.0, carte.top + 46.0));
        let b = Rect::from_xywh(carte.left + 18.0, carte.bottom - 18.0 - 46.0, carte.width() - 36.0, 46.0);
        self.bouton_primaire(c, b, "Créer ou rejoindre un serveur", Some("PlusLargeIcon"), Action::Creer(creer::CA::Open));
    }

    /// Navigation du bas : dock des serveurs (onglet Accueil) puis barre d'onglets en pilule.
    pub(crate) fn draw_nav(&mut self, c: &Canvas) {
        if self.store.me.is_none() { return; }
        let w = self.w;
        let bottom = self.h - self.inset_bottom - NAV_BAS;
        if let Some(dz) = self.dock_zone() { self.draw_dock(c, dz); }
        let r = Rect::from_xywh(10.0, bottom - TABS_H, w - 20.0, TABS_H);
        self.verre(c, r, 24.0);
        self.hits.push((r, Action::Ux(actions::UxAction::Cat(usize::MAX))));
        let pending = self.store.relationships.iter().filter(|r| r.kind == 3).count() as u32;
        let serveurs: u32 = self.store.guilds.iter().map(|g| self.store.guild_mentions(g.id)).sum();
        let onglets = [(Tab::Servers, "FireIcon", "Accueil", serveurs), (Tab::Messages, "ChatIcon", "MP", self.store.dm_mentions()),
            (Tab::Notifications, "BellIcon", "Notifications", pending), (Tab::You, "", "Vous", 0)];
        let actif = if self.tab == Tab::Servers && self.fav.ouvert { Tab::Servers } else { self.tab };
        let lst = Style::new(13.0, 700, self.theme.c("ig-accent"));
        let larg: Vec<f32> = onglets.iter().map(|(t, _, l, _)| if *t == actif { 22.0 + 7.0 + ui::measure(&self.text, l, lst).0 + 32.0 } else { 52.0 }).collect();
        let libre = r.width() - 16.0 - larg.iter().sum::<f32>();
        let gap = libre / 3.0;
        let mut x = r.left + 8.0;
        let me = self.store.me.clone();
        for (i, (t, ic, label, n)) in onglets.into_iter().enumerate() {
            let tr = Rect::from_xywh(x, r.top + 8.0, larg[i], 48.0);
            let on = t == actif;
            if on {
                ui::rrect(c, tr, 17.0, self.theme.c("ig-mention"));
                ui::stroke_rrect(c, tr.with_inset((0.5, 0.5)), 17.0, 1.0, ui::alpha(self.theme.c("ig-accent"), 0.25));
            }
            let col = self.theme.c(if on { "ig-accent" } else { "ig-muted" });
            let ix = if on { tr.left + 16.0 } else { tr.center_x() - 11.0 };
            if t == Tab::You {
                if let Some(u) = &me {
                    let (ax, ay) = (if on { tr.left + 13.0 } else { tr.center_x() - 14.0 }, tr.center_y() - 14.0);
                    self.avatar(c, u, ax, ay, 28.0, false);
                    self.status_dot_sur(c, u.id, ax, ay, 28.0, self.theme.c("ig-surface"));
                    if on { ui::label_vc(c, &self.text, label, ax + 28.0 + 7.0, tr.top, tr.height(), lst, 80.0); }
                }
            } else {
                self.icons.draw(c, ic, ix, tr.center_y() - 11.0, 22.0, col);
                if on { ui::label_vc(c, &self.text, label, ix + 22.0 + 7.0, tr.top, tr.height(), lst, tr.right - ix - 29.0); }
            }
            if n > 0 && !on { self.badge(c, tr.right - 12.0, tr.top + 12.0, n, self.theme.c("ig-surface")); }
            let a = match t {
                Tab::Servers => Action::Tab(Tab::Servers),
                Tab::Messages => Action::SelectHome,
                _ => Action::Tab(t),
            };
            self.hits.push((tr.with_outset((gap / 2.0, 8.0)), a));
            x += larg[i] + gap;
        }
    }

    /// Dock horizontal des serveurs : favoris, candidatures, serveurs et dossiers, « + » en pointillés.
    fn draw_dock(&mut self, c: &Canvas, dz: Rect) {
        self.verre(c, dz, 22.0);
        self.hits.push((dz, Action::Ux(actions::UxAction::Cat(usize::MAX))));
        let items = self.dock_items();
        let fav_sel = self.fav.ouvert;
        let cible = self.rail_cible();
        let glisse = self.gui.glisse.map(|g| g.elem);
        let mut ecart = 0.0f32;
        let y = dz.top + DOCK_PAD;
        let mut x = dz.left + 10.0 - self.sc_guilds.offset;
        let start = x;
        let pas = SV + SV_GAP;
        c.save();
        c.clip_rrect(RRect::new_rect_xy(dz.with_inset((1.0, 1.0)), 21.0, 21.0), None, true);
        // zones du glisser-déposer : transposées (x <-> y), la logique du rail reste verticale
        let tz = |r: Rect| Rect::from_xywh(r.top, r.left, r.height(), r.width());
        for it in items {
            match it {
                DockItem::Favorites => {
                    let r = Rect::from_xywh(x, y, SV, SV);
                    ui::rrect(c, r, SV_R, self.theme.c("ig-surface2"));
                    ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), SV_R, 1.0, self.theme.c("ig-line"));
                    let ic = if self.icons.has("StarIcon") { "StarIcon" } else { "TextIcon" };
                    self.icons.draw(c, ic, x + 12.0, y + 12.0, 22.0, self.theme.c(if fav_sel { "ig-accent" } else { "ig-soft" }));
                    if fav_sel { self.anneau_dock(c, r); }
                    self.hits.push((r, Action::Fav(favoris::FA::Ouvrir)));
                    x += pas;
                }
                DockItem::Separator => {
                    ui::rrect(c, Rect::from_xywh(x, y + (SV - 28.0) / 2.0, 1.5, 28.0), 1.0, self.theme.c("ig-line"));
                    x += 1.5 + SV_GAP;
                }
                DockItem::Guild(gid) => {
                    if cible == Some(rail::Cible::Avant(Some(rail::Elem::Serveur(gid)))) { x += pas; ecart += pas; }
                    self.gui.zones.push((tz(Rect::from_xywh(x - ecart - SV_GAP / 2.0, y - 4.0, pas, SV + 8.0)), rail::Zone::Haut(rail::Elem::Serveur(gid), true)));
                    if let Some(g) = self.store.guild(gid).cloned() {
                        let sel = !fav_sel && self.sel_guild == Some(gid);
                        let r = Rect::from_xywh(x, y, SV, SV);
                        self.guild_icon(c, &g, r);
                        self.dock_marques(c, gid, r, sel);
                        self.hits.push((r, Action::SelectGuild(gid)));
                        self.gui.rail_hits.push((r, guild::RailHit::Guild(gid)));
                        if glisse == Some(rail::Elem::Serveur(gid)) { ui::rrect(c, r, SV_R, Color::from_argb(150, 0, 0, 0)); }
                        if cible == Some(rail::Cible::SurServeur(gid)) { ui::stroke_rrect(c, r.with_outset((3.0, 3.0)), SV_R + 3.0, 2.5, self.theme.c("ig-accent")); }
                    }
                    x += pas;
                }
                DockItem::Add => {
                    if cible == Some(rail::Cible::Avant(None)) { x += pas; ecart += pas; }
                    let r = Rect::from_xywh(x, y, SV, SV);
                    let mut p = Paint::default(); p.set_anti_alias(true); p.set_style(PaintStyle::Stroke); p.set_stroke_width(1.5);
                    p.set_color(self.theme.c("ig-line")); p.set_path_effect(PathEffect::dash(&[4.0, 3.0], 0.0));
                    c.draw_rrect(RRect::new_rect_xy(r.with_inset((0.75, 0.75)), SV_R, SV_R), &p);
                    self.icons.draw(c, "PlusLargeIcon", x + 13.0, y + 13.0, 20.0, self.theme.c("ig-muted"));
                    self.hits.push((r, Action::Creer(creer::CA::Open)));
                    x += pas;
                }
                DockItem::Pending(ids) => {
                    let cw = SV + ids.len() as f32 * pas + 6.0;
                    ui::rrect(c, Rect::from_xywh(x - 3.0, y - 3.0, cw + 6.0, SV + 6.0), SV_R + 3.0, self.theme.c("ig-surface2"));
                    let hr = Rect::from_xywh(x, y, SV, SV);
                    self.icons.draw(c, "HourglassIcon", x + 12.0, y + 12.0, 22.0, self.theme.c("ig-muted"));
                    if let Some(g) = ids.first() { self.hits.push((hr, Action::Cand(candidature::CD::Attente(*g)))); }
                    let mut gx = x + pas;
                    for gid in ids {
                        if let Some(j) = self.store.join_requests.iter().find(|j| j.guild_id == gid).cloned() {
                            let g = Guild { id: gid, name: j.name.clone(), icon: j.icon.clone(), ..Default::default() };
                            self.guild_icon(c, &g, Rect::from_xywh(gx, y, SV, SV));
                            let (cx, cy) = (gx + SV - 6.0, y + SV - 6.0);
                            ui::circle(c, cx, cy, 10.0, self.theme.c("ig-surface2"));
                            ui::circle(c, cx, cy, 8.0, self.theme.c("ig-hover"));
                            self.icons.draw(c, "ClockIcon", cx - 6.0, cy - 6.0, 12.0, self.theme.c("ig-soft"));
                            self.hits.push((Rect::from_xywh(gx, y, SV, SV), Action::Cand(candidature::CD::Attente(gid))));
                        }
                        gx += pas;
                    }
                    x += cw + SV_GAP;
                }
                DockItem::Folder { id, color, guilds } => {
                    if cible == Some(rail::Cible::Avant(Some(rail::Elem::Dossier(id)))) { x += pas; ecart += pas; }
                    let t = self.dossier_t(id);
                    let plein = t >= 0.999;
                    let cw = rail::hauteur_dossier(t, guilds.len(), SV, pas);
                    let extra = if plein && matches!(cible, Some(rail::Cible::DansDossier { id: i, avant: Some(_) }) if i == id) { pas } else { 0.0 };
                    let mut inner = 0.0f32;
                    let fr = Rect::from_xywh(x - 3.0, y - 3.0, cw + extra + 6.0, SV + 6.0);
                    let col = color.map(ui::rgb).unwrap_or(self.theme.c("ig-accent"));
                    let hdr = Rect::from_xywh(x, y, SV, SV);
                    self.gui.rail_hits.push((hdr, guild::RailHit::Folder(id)));
                    self.hits.push((hdr, Action::Guild(guild::GA::BasculerDossier(id))));
                    let sel_dans = !fav_sel && self.sel_guild.map(|g| guilds.contains(&g)).unwrap_or(false);
                    if t < 0.999 {
                        // fermé : une case teintée, grille 2x2 des quatre premiers serveurs
                        c.save_layer_alpha(None, ((1.0 - t) * 255.0) as u32);
                        ui::rrect(c, hdr, SV_R, self.theme.c("ig-surface2"));
                        ui::rrect(c, hdr, SV_R, col.with_a(60));
                        let mini = (SV - 12.0 - 3.0) / 2.0;
                        for (k, gid) in rail::apercu(&guilds).into_iter().enumerate() {
                            if let Some(g) = self.store.guild(gid).cloned() {
                                let (mx, my) = (x + 6.0 + (k % 2) as f32 * (mini + 3.0), y + 6.0 + (k / 2) as f32 * (mini + 3.0));
                                self.guild_icon_r(c, &g, Rect::from_xywh(mx, my, mini, mini), 5.0);
                            }
                        }
                        let (non_lu, mentions) = rail::cumul(&guilds, |g| (self.store.guild_unread(g), self.store.guild_mentions(g)));
                        if sel_dans { self.anneau_dock(c, hdr); }
                        else if non_lu { ui::rrect(c, Rect::from_xywh(hdr.center_x() - 7.0, hdr.bottom + 4.0, 14.0, 3.0), 1.5, ui::alpha(self.theme.c("ig-text"), 0.8)); }
                        if mentions > 0 { self.badge(c, hdr.right - 3.0, hdr.top + 3.0, mentions, self.theme.c("ig-surface")); }
                        c.restore();
                    }
                    if t > 0.001 {
                        // ouvert : icône dossier puis les serveurs, découpés pendant l'animation
                        c.save();
                        c.clip_rect(fr, None, true);
                        c.save_layer_alpha(None, (t * 255.0) as u32);
                        ui::rrect(c, fr, SV_R + 3.0, self.theme.c("ig-surface2"));
                        let ic = if self.icons.has("FolderIcon") { "FolderIcon" } else { "ChatIcon" };
                        self.icons.draw(c, ic, x + 12.0, y + 12.0, 22.0, col);
                        let mut gx = x + pas;
                        for gid in guilds {
                            if plein && matches!(cible, Some(rail::Cible::DansDossier { id: i, avant: Some(a) }) if i == id && a == gid) { gx += pas; inner = pas; }
                            if plein { self.gui.zones.push((tz(Rect::from_xywh(gx - ecart - inner, y, pas - 6.0, SV)), rail::Zone::Enfant(id, gid))); }
                            if let Some(g) = self.store.guild(gid).cloned() {
                                let r = Rect::from_xywh(gx, y, SV, SV);
                                if plein {
                                    self.gui.rail_hits.push((r, guild::RailHit::Guild(gid)));
                                    self.hits.push((r, Action::SelectGuild(gid)));
                                }
                                self.guild_icon(c, &g, r);
                                self.dock_marques(c, gid, r, !fav_sel && self.sel_guild == Some(gid));
                            }
                            gx += pas;
                        }
                        c.restore();
                        c.restore();
                    }
                    if glisse == Some(rail::Elem::Dossier(id)) { ui::rrect(c, fr, SV_R + 3.0, Color::from_argb(150, 0, 0, 0)); }
                    if matches!(cible, Some(rail::Cible::DansDossier { id: i, avant: None }) if i == id) { ui::stroke_rrect(c, fr, SV_R + 3.0, 2.5, self.theme.c("ig-accent")); }
                    self.gui.zones.push((tz(Rect::from_xywh(x - 3.0 - ecart, y, cw + 6.0, SV)), rail::Zone::Haut(rail::Elem::Dossier(id), false)));
                    x += cw + extra + SV_GAP;
                    ecart += extra;
                }
            }
        }
        c.restore();
        self.sc_guilds.max = (x - start - SV_GAP - (dz.width() - 20.0)).max(0.0);
    }

    /// Anneau de sélection d'une icône du dock (2 dp de fond puis 2 dp d'accent).
    fn anneau_dock(&self, c: &Canvas, r: Rect) {
        ui::stroke_rrect(c, r.with_outset((3.0, 3.0)), SV_R + 3.0, 2.0, self.theme.c("ig-accent"));
    }

    /// Sélection, trait de non-lu sous l'icône et pastille de mentions en haut à droite.
    fn dock_marques(&self, c: &Canvas, gid: Id, r: Rect, sel: bool) {
        if sel { self.anneau_dock(c, r); }
        else if self.store.guild_unread(gid) { ui::rrect(c, Rect::from_xywh(r.center_x() - 7.0, r.bottom + 4.0, 14.0, 3.0), 1.5, ui::alpha(self.theme.c("ig-text"), 0.8)); }
        let n = self.store.guild_mentions(gid);
        if n > 0 { self.badge(c, r.right - 3.0, r.top + 3.0, n, self.theme.c("ig-surface")); }
    }

    /// Bouton carré à fond de surface (`.ib.box` de la maquette) : icône centrée.
    pub(crate) fn boite_icone(&mut self, c: &Canvas, r: Rect, icon: &str, a: Action) {
        ui::rrect(c, r, 12.0, self.theme.c("ig-surface2"));
        ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), 12.0, 1.0, self.theme.c("ig-line"));
        let ic = if self.icons.has(icon) { icon } else { "MoreHorizontalIcon" };
        self.icons.draw(c, ic, r.center_x() - 9.0, r.center_y() - 9.0, 18.0, self.theme.c("ig-soft"));
        self.hits.push((r, a));
    }

    fn draw_dm_panel(&mut self, c: &Canvas, panel_top: f32) {
        let w = self.w;
        let left = 16.0;
        let right = w - 16.0;
        // titre « Messages » et actions : recherche, amis
        ui::label_bl(c, &self.text, "Messages", left, panel_top + 36.0, self.st(26.0, 800, "text-strong"), right - left - 100.0);
        self.cartes_zone = None;
        let nreq = self.store.message_requests().len();
        let bh = 38.0;
        let by = panel_top + 10.0;
        let ar = Rect::from_xywh(right - bh, by, bh, bh);
        self.boite_icone(c, ar, "FriendsIcon", Action::Friends(friends::FA::Open));
        let sr = Rect::from_xywh(ar.left - 6.0 - bh, by, bh, bh);
        self.boite_icone(c, sr, "MagnifyingGlassIcon", Action::Rech(recherche::RA::Open));
        let mut y = by + bh + 14.0;
        // filtres en pastilles : Tous, Non lus, Groupes, Demandes (s'il y en a : ouvre leur liste)
        let dms_tous: Vec<Channel> = self.store.dm_order().into_iter().cloned().collect();
        let nonlus = dms_tous.iter().filter(|d| self.store.unread(d)).count() as u32;
        let filtre = self.ux.filtre_mp;
        let mut x = left;
        let pastilles: Vec<(&str, u32, Action, bool)> = {
            let mut v = vec![("Tous", 0, Action::FiltreMp(0), filtre == 0), ("Non lus", nonlus, Action::FiltreMp(1), filtre == 1), ("Groupes", 0, Action::FiltreMp(2), filtre == 2)];
            if nreq > 0 { v.push(("Demandes", nreq as u32, Action::Req(requests::RA::OpenList), false)); }
            v
        };
        for (t, n, a, on) in pastilles { x += self.pastille_filtre(c, x, y, t, n, on, a) + 6.0; }
        y += 30.0 + 10.0;
        // amis présents : avatar, nom, activité (jeu, statut perso ou présence) ; défile horizontalement
        let presents = self.cartes_accueil();
        if !presents.is_empty() {
            let (pw, gap, ph) = (56.0f32, 12.0f32, 92.0f32);
            let zone = Rect::from_xywh(0.0, y, w, ph);
            self.cartes_zone = Some(zone);
            let total = presents.len() as f32 * (pw + gap) - gap;
            self.sc_cartes.max = (total - (w - 2.0 * left)).max(0.0);
            self.sc_cartes.clamp();
            c.save();
            c.clip_rect(zone, None, true);
            let mut x = left + 2.0 - self.sc_cartes.offset;
            for (u, a) in &presents {
                if x + pw > -10.0 && x < w { self.present(c, u, a.as_ref(), x, y + 6.0, pw); }
                x += pw + gap;
            }
            c.restore();
            y += ph;
        }
        // liste
        let list_top = y;
        let dms: Vec<Channel> = dms_tous.into_iter().filter(|d| match filtre {
            1 => self.store.unread(d),
            2 => d.kind == ChannelType::GroupDm,
            _ => true,
        }).collect();
        let need: Vec<Id> = dms.iter().filter(|d| !self.store.previews.contains_key(&d.id) && !self.preview_req.contains(&d.id)).map(|d| d.id).take(20).collect();
        for id in need { self.preview_req.insert(id); self.cmd(Command::FetchPreview { channel: id }); }
        // découpage : la liste défile sous l'en-tête fixe (titre, pastilles, amis présents)
        c.save();
        let list_bottom = self.h - self.inset_bottom - self.nav_h();
        c.clip_rect(Rect::from_xywh(0.0, list_top, self.w, (list_bottom - list_top).max(0.0)), None, true);
        let mut ry = list_top - self.sc_dms.offset;
        let me = self.store.me.as_ref().map(|m| m.id);
        if dms.is_empty() {
            let msg = match filtre { 1 => "Aucune conversation non lue.", 2 => "Aucun groupe pour l'instant.", _ => "Aucune conversation pour l'instant." };
            ui::label_centered(c, &self.text, msg, Rect::from_xywh(left, ry + 24.0, right - left, 40.0), self.st(14.0, 500, "ig-muted"), Some(2));
        }
        for dm in &dms {
            let row_h = 68.0;
            if ry > self.h { break; }
            if ry + row_h > list_top - 60.0 {
                let dim = self.store.chan_muted(dm.id);
                if dim { c.save_layer_alpha(None, 115); }
                // zone de la ligne posée avant le dessin : la pastille de tag, dessinée dessus, reste touchable
                self.hits.push((Rect::from_xywh(0.0, ry, w, row_h), Action::OpenChannel(dm.id)));
                self.dm_row(c, dm, left, ry, right, me);
                if dim { c.restore(); }
            }
            self.req.dm_hits.push((Rect::from_xywh(0.0, ry, w, row_h), dm.id));
            // avatar d'un MP : feuille de profil
            if let (ChannelType::Dm, Some(u)) = (dm.kind, dm.recipients.first()) { self.hits.push((Rect::from_xywh(left - 4.0, ry + 8.0, 52.0, 52.0), Action::Profile(profile::PA::Open(u.id, None)))); }
            ry += row_h;
        }
        c.restore();
        self.sc_dms.max = (ry + self.sc_dms.offset - list_top - (list_bottom - list_top) + 80.0).max(0.0);
        // bouton flottant : nouveau message
        let fab = Rect::from_xywh(w - 18.0 - 58.0, list_bottom - 58.0 - 6.0, 58.0, 58.0);
        self.fond_primaire(c, fab, 20.0);
        self.icons.draw(c, "PencilIcon", fab.left + 17.0, fab.top + 17.0, 24.0, self.theme.c("ig-on-accent"));
        self.hits.push((fab, Action::Friends(friends::FA::OpenNouveau)));
    }

    /// Pastille de filtre (`.chip`) : active = fond texte, inactive = surface ; compteur en pastille d'accent.
    /// Renvoie la largeur.
    pub(crate) fn pastille_filtre(&mut self, c: &Canvas, x: f32, y: f32, texte: &str, n: u32, on: bool, a: Action) -> f32 {
        let st = Style::new(12.5, 600, self.theme.c(if on { "ig-bg" } else { "ig-soft" }));
        let tw = ui::measure(&self.text, texte, st).0;
        let bw = if n > 0 { self.badge_w(n) + 6.0 } else { 0.0 };
        let r = Rect::from_xywh(x, y, 12.0 + tw + bw + 12.0, 30.0);
        if on { ui::rrect(c, r, 15.0, self.theme.c("ig-text")); }
        else {
            ui::rrect(c, r, 15.0, self.theme.c("ig-surface"));
            ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), 15.0, 1.0, self.theme.c("ig-line"));
        }
        ui::label_vc(c, &self.text, texte, r.left + 12.0, r.top, r.height(), st, tw + 1.0);
        if n > 0 { self.badge(c, r.left + 12.0 + tw + 6.0 + (bw - 6.0) / 2.0, r.center_y(), n, Color::TRANSPARENT); }
        self.hits.push((r, a));
        r.width()
    }

    /// Amis et correspondants présents (hors ligne exclus) : activité d'abord, puis statut personnalisé, puis les autres.
    fn cartes_accueil(&self) -> Vec<(User, Option<Activity>)> {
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

    /// Un ami présent (`.near .p`) : avatar (anneau vert s'il a une activité), nom, activité ou présence.
    fn present(&mut self, c: &Canvas, u: &User, a: Option<&Activity>, x: f32, y: f32, pw: f32) {
        let ax = x + (pw - 52.0) / 2.0;
        if a.map(|a| a.kind == 0).unwrap_or(false) {
            ui::circle(c, ax + 26.0, y + 26.0, 30.0, self.theme.c("ig-ok"));
            ui::circle(c, ax + 26.0, y + 26.0, 28.0, self.theme.c("ig-bg"));
        }
        self.avatar(c, u, ax, y, 52.0, true);
        ui::label_centered(c, &self.text, u.display_name(), Rect::from_xywh(x - 4.0, y + 58.0, pw + 8.0, 16.0), self.st(11.5, 600, "ig-soft"), Some(1));
        let act = match a {
            Some(a) if a.kind == 4 => a.state.clone().filter(|s| !s.is_empty()).or_else(|| a.emoji.as_ref().and_then(|e| e.name.clone())).unwrap_or_default(),
            Some(a) => a.name.clone(),
            None => match self.store.status(u.id) { "idle" => "absent".to_string(), "dnd" => "occupé".to_string(), _ => "en ligne".to_string() },
        };
        ui::label_centered(c, &self.text, &act, Rect::from_xywh(x - 6.0, y + 73.0, pw + 12.0, 14.0), self.st(10.0, 500, "ig-muted"), Some(1));
        self.hits.push((Rect::from_xywh(x, y, pw, 86.0), Action::Profile(profile::PA::Open(u.id, None))));
    }

    fn dm_row(&mut self, c: &Canvas, dm: &Channel, left: f32, ry: f32, right: f32, me: Option<Id>) {
        let avatar_y = ry + 11.0;
        let name_bl = ry + 29.0;
        let sub_bl = name_bl + 20.0;
        let is_group = dm.kind == ChannelType::GroupDm;
        if is_group {
            let r = dm.recipients.clone();
            if let Some(a) = r.first() { self.avatar(c, a, left, avatar_y, 30.0, false); }
            if let Some(b) = r.get(1) {
                let (bx, by) = (left + 16.0, avatar_y + 16.0);
                ui::circle(c, bx + 15.0, by + 15.0, 15.0 + 2.5, self.theme.c("ig-bg"));
                self.avatar(c, b, bx, by, 30.0, false);
            }
        } else if let Some(u) = dm.recipients.first().cloned() {
            self.avatar(c, &u, left, avatar_y, 46.0, true);
        }
        let tx = left + 46.0 + 12.0;
        // horodatage + épingle à droite
        let ts = dm.last_message_id.map(|m| self.clock.short_ago(m.timestamp_ms() as i64)).unwrap_or_default();
        let unread = self.store.unread(dm);
        let st_t = if unread { self.st(11.5, 700, "ig-accent") } else { self.st(11.5, 500, "text-muted") };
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
        let name_st = self.st(15.0, 700, "text-strong");
        ui::label_bl(c, &self.text, &title, tx, name_bl, name_st, (name_right - tx).max(10.0));
        // sous-titre : statut perso (bots), jeu, ou dernier message
        let sub_st = if unread { self.st(13.5, 500, "text-subtle") } else { self.st(13.5, 400, "text-muted") };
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
                if u.bot || !self.store.previews.contains_key(&dm.id) {
                    ui::label_bl(c, &self.text, cs.state.as_deref().unwrap_or(""), sx, sub_bl, sub_st, maxw);
                    return;
                }
            }
        }
        if let Some(m) = self.store.previews.get(&dm.id).cloned() {
            let mine = Some(m.author.id) == me;
            let who = if mine { "Toi".to_string() } else { m.author.display_name().to_string() };
            // MP à deux : pas de nom devant les messages du correspondant
            let prefixe = if mine || is_group { format!("{who} : ") } else { String::new() };
            if m.kind == 1 {
                let target = m.mentions.first().map(|u| u.display_name().to_string()).unwrap_or_default();
                ui::label_bl(c, &self.text, &crate::i18n::tr_avec("{who} a ajouté {target} au groupe.", &[("{who}", &who.to_string()), ("{target}", &target.to_string())]), sx, sub_bl, sub_st, maxw);
                return;
            }
            let body = if m.content.is_empty() && !m.attachments.is_empty() {
                let n = m.attachments.len();
                let s = format!("{prefixe}{n} fichier{}", if n > 1 { "s" } else { "" });
                let w2 = ui::label_bl(c, &self.text, &s, sx, sub_bl, sub_st, maxw - 20.0);
                self.icons.draw(c, if self.icons.has("AttachmentIcon") { "AttachmentIcon" } else { "LinkIcon" }, sx + w2 + 5.0, sub_bl - 12.0, 14.0, self.theme.c("icon-muted"));
                return;
            } else { format!("{prefixe}{}", self.plain_preview(&m.content)) };
            ui::label_bl(c, &self.text, &body, sx, sub_bl, sub_st, maxw);
        }
    }

    pub(crate) fn status_dot(&self, c: &Canvas, uid: Id, x: f32, y: f32, size: f32) { self.status_dot_sur(c, uid, x, y, size, self.theme.c("ig-bg")); }
    /// Pastille de statut ; `fond` : couleur de l'anneau (fond derrière l'avatar). Grands avatars : pastille
    /// proportionnellement plus petite (profil, avatar 80 → ~16 dp, mesuré sur l'officiel).
    pub(crate) fn status_dot_sur(&self, c: &Canvas, uid: Id, x: f32, y: f32, size: f32, fond: Color) {
        // compte système : jamais de pastille de statut
        if self.store.users.get(&uid).map(|u| u.system).unwrap_or(false) { return; }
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

/// Tri de la rangée des amis présents : activité (jeu) d'abord, puis statut personnalisé non vide, puis les
/// autres présents ; les hors ligne et invisibles sont exclus, l'ordre d'origine est conservé dans chaque groupe.
pub(crate) fn ordonner_cartes(cands: Vec<(User, &str, Option<Activity>, Option<Activity>)>) -> Vec<(User, Option<Activity>)> {
    let mut jeux = Vec::new();
    let mut statuts = Vec::new();
    let mut autres = Vec::new();
    for (u, st, jeu, cs) in cands {
        if st == "offline" || st == "invisible" { continue; }
        if let Some(j) = jeu { jeux.push((u, Some(j))); }
        else if let Some(cs) = cs.filter(|a| a.state.as_deref().map(|s| !s.is_empty()).unwrap_or(false) || a.emoji.is_some()) { statuts.push((u, Some(cs))); }
        else { autres.push((u, None)); }
    }
    jeux.extend(statuts);
    jeux.extend(autres);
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
        assert_eq!(ids, vec![3, 6, 1, 4, 7]);
        assert_eq!(r[0].1.as_ref().map(|a| a.kind), Some(0));
        assert_eq!(r[2].1.as_ref().map(|a| a.kind), Some(4));
        assert!(r[4].1.is_none());
    }
    #[test]
    fn hors_ligne_exclus() {
        assert!(ordonner_cartes(vec![(u(1), "invisible", None, None), (u(2), "offline", Some(jeu("X")), None)]).is_empty());
    }
}
