//! Onglet « Vous » : mon profil (bannière, avatar, statut, identité, onglets Principal / Activité /
//! Liste de souhaits, bio, « Membre depuis », « Connexions », amis) et barre flottante du bas.
use super::*;

#[derive(Default)]
pub(crate) struct You { pub scroll: Scroll, pub tab: u8, demande: bool }

const AV: f32 = 84.0;

impl App {
    pub(crate) fn draw_you(&mut self, c: &Canvas) {
        let (w, h) = (self.w, self.h);
        let Some(mut me) = self.store.me.clone() else { return };
        if self.store.ready && !self.you.demande { self.you.demande = true; self.cmd(Command::FetchProfile { user: me.id, guild: None }); }
        let data = self.mon_profil();
        let meta = data.as_ref().and_then(|d| d.user_profile.clone()).unwrap_or_default();
        // décoration d'avatar : celle du profil complet si READY n'en porte pas
        if me.avatar_decoration_data.is_none() { me.avatar_decoration_data = data.as_ref().and_then(|d| d.user.avatar_decoration_data.clone()); }
        let tc = effet::couleurs_theme(&meta);
        match tc {
            Some((a, b)) => effet::degrade(c, Rect::from_xywh(0.0, 0.0, w, h), a, b),
            None => ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), self.theme.c("background-base-lower")),
        }
        let top = self.inset_top;
        let off = self.you.scroll.offset;
        let bar_h = 66.0;
        let bar_bottom = h - self.inset_bottom - 12.0;
        let bg = match tc { Some((a, b)) => effet::mixer(a, b, (top + 161.0 + 4.0) / h), None => self.theme.c("background-base-lower") };
        // thème de profil : surfaces translucides et textes adaptés au fond, le temps de la page
        let ancien = tc.map(|(a, b)| { let t = self.theme.teinte(effet::fond_clair(a, b)); std::mem::replace(&mut self.theme, t) });

        c.save();
        c.clip_rect(Rect::from_xywh(0.0, 0.0, w, h), None, true);
        // ---- bannière
        let bh = top + 161.0;
        let br = Rect::from_xywh(0.0, -off, w, bh);
        let hash = meta.banner.clone().or(me.banner.clone());
        let img = hash.and_then(|hh| { let url = format!("{}/banners/{}/{}.png?size=600", self.cfg.cdn, me.id.0, hh); self.image(&url) });
        match img {
            Some(i) => ui::image_rrect(c, &i, br, 0.0),
            None => ui::fill(c, br, meta.accent_color.or(me.accent_color).map(ui::rgb).unwrap_or_else(|| self.theme.c("background-brand"))),
        }
        // croix + badge (demandes d'ami en attente)
        let pending = self.store.relationships.iter().filter(|r| r.kind == 3).count() as u32;
        ui::circle(c, 28.0, top + 28.0 - off, 16.0, Color::from_argb(110, 0, 0, 0));
        self.icons.draw(c, "XLargeIcon", 18.0, top + 18.0 - off, 20.0, Color::WHITE);
        if pending > 0 { self.badge(c, 52.0, top + 28.0 - off, pending, Color::TRANSPARENT); }
        self.hits.push((Rect::from_xywh(0.0, top, 72.0, 56.0), Action::Tab(Tab::Servers)));

        // ---- avatar, pastille, bulle de statut
        let (ax, ay) = (16.0, bh - 40.0 - off);
        ui::circle(c, ax + AV / 2.0, ay + AV / 2.0, AV / 2.0 + 5.0, bg);
        self.avatar_deco(c, &me, ax, ay, AV, false);
        self.status_dot(c, me.id, ax, ay, AV);
        self.hits.push((Rect::from_xywh(ax, ay, AV, AV), Action::Settings(settings::SA::OpenStatus)));
        let cs = self.store.custom_status(me.id).cloned().filter(|a| a.state.as_deref().map(|s| !s.is_empty()).unwrap_or(false) || a.emoji.is_some());
        let bub = match &cs {
            Some(cs) => {
                let bx = ax + AV + 16.0; let by = ay + 2.0;
                let mut sts = self.st(15.0, 600, "text-default"); sts.italic = true;
                let txt = cs.state.clone().unwrap_or_default();
                let emoji_w = if cs.emoji.as_ref().and_then(|e| e.id).is_some() { 22.0 } else { 0.0 };
                let tw = ui::measure(&self.text, &txt, sts).0.min(w - bx - 16.0 - 28.0 - emoji_w);
                let r = Rect::from_xywh(bx, by, tw + 28.0 + emoji_w, 38.0);
                Some((r, txt, sts, cs.emoji.as_ref().and_then(|e| e.id.map(|i| (i, e.animated)))))
            }
            None => None,
        };
        if let Some((r, txt, sts, emoji)) = bub {
            let bc = self.theme.c("background-surface-higher");
            ui::circle(c, r.left - 6.0, r.bottom - 2.0, 4.0, bc);
            ui::circle(c, r.left - 12.0, r.bottom + 6.0, 2.5, bc);
            ui::rrect(c, r, 19.0, bc);
            let mut tx = r.left + 14.0;
            if let Some((e, anim)) = emoji {
                self.dessiner_emoji(c, e, anim, Rect::from_xywh(tx, r.top + 10.0, 18.0, 18.0));
                tx += 22.0;
            }
            ui::label_vc(c, &self.text, &txt, tx, r.top, 38.0, sts, r.width());
            self.hits.push((r, Action::Settings(settings::SA::OpenStatus)));
        } else {
            let r = Rect::from_xywh(ax + AV + 16.0, ay + 4.0, 170.0, 34.0);
            ui::rrect(c, r, 17.0, self.theme.c("background-surface-high"));
            self.icons.draw(c, "ReactionIcon", r.left + 10.0, r.top + 7.0, 20.0, self.theme.c("icon-muted"));
            ui::label_vc(c, &self.text, "Définir un statut", r.left + 36.0, r.top, 34.0, self.st(14.0, 500, "text-muted"), 160.0);
            self.hits.push((r, Action::Settings(settings::SA::OpenStatus)));
        }

        // ---- identité
        let nw = self.draw_display_name(c, &me, 16.0, ay + AV + 44.0, 26.0, w - 64.0);
        self.icons.draw(c, "ChevronSmallDownIcon", 16.0 + nw + 4.0, ay + AV + 28.0, 22.0, self.theme.c("icon-muted"));
        self.hits.push((Rect::from_xywh(0.0, ay + AV + 12.0, 16.0 + nw + 34.0, 40.0), Action::Settings(settings::SA::OpenStatus)));
        let ust = self.st(16.0, 500, "text-default");
        let mut y = ay + AV + 66.0;
        let uw = ui::label_bl(c, &self.text, &me.username, 16.0, y + 18.0, ust, w - 32.0);
        let pronouns = meta.pronouns.clone().filter(|p| !p.is_empty());
        if let Some(pr) = pronouns {
            let x = 16.0 + uw;
            let dw = ui::label_bl(c, &self.text, "•", x + 6.0, y + 18.0, ust, 30.0) + 12.0;
            let mut ps = self.st(16.0, 700, "text-strong"); ps.italic = true;
            ui::label_bl(c, &self.text, &pr, x + dw, y + 18.0, ps, (w - 16.0 - x - dw).max(10.0));
        }
        y += 32.0;
        let tag = me.primary_guild.clone().filter(|p| p.identity_enabled && p.tag.is_some());
        let badges: Vec<Badge> = data.as_ref().map(|d| d.badges.iter().filter(|b| !b.icon.is_empty()).cloned().collect()).unwrap_or_default();
        if tag.is_some() || !badges.is_empty() {
            let fond = Color::from_argb(90, 0, 0, 0);
            let rh = self.draw_pastilles(c, tag.as_ref(), &badges, me.id, 16.0, y + 4.0, w - 32.0, fond);
            y += rh + 12.0;
        }

        // ---- Modifier le profil
        y += 10.0;
        let r = Rect::from_xywh(16.0, y, w - 32.0, 40.0);
        ui::rrect(c, r, 10.0, self.theme.c("background-mod-strong"));
        let lw = ui::measure(&self.text, "Modifier le profil", self.st(16.0, 600, "text-strong")).0;
        let x0 = r.left + (r.width() - lw - 26.0) / 2.0;
        self.icons.draw(c, "PencilIcon", x0, r.top + 10.0, 20.0, self.theme.c("text-strong"));
        ui::label_vc(c, &self.text, "Modifier le profil", x0 + 26.0, r.top, 40.0, self.st(16.0, 600, "text-strong"), lw + 2.0);
        self.hits.push((r, Action::Settings(settings::SA::ModifierProfil)));
        y += 40.0 + 20.0;

        // ---- onglets
        let tabs = ["Principal", "Activité", "Liste de souhaits"];
        let mut x = 16.0;
        for (i, t) in tabs.iter().enumerate() {
            let sel = self.you.tab == i as u8;
            let st = self.st(16.0, if sel { 600 } else { 500 }, if sel { "text-strong" } else { "text-muted" });
            let tw = ui::measure(&self.text, t, st).0;
            ui::label_vc(c, &self.text, t, x + 14.0, y, 40.0, st, tw + 2.0);
            if sel { ui::fill(c, Rect::from_xywh(x + 14.0, y + 40.0, tw, 2.0), self.theme.c("text-strong")); }
            self.hits.push((Rect::from_xywh(x, y, tw + 28.0, 44.0), Action::YouTab(i as u8)));
            x += tw + 28.0 + 4.0;
        }
        y += 42.0;
        ui::fill(c, Rect::from_xywh(16.0, y, w - 32.0, 0.6), self.theme.c("background-mod-subtle"));
        y += 16.0;

        let head = self.st(16.0, 500, "text-strong");
        let inner = w - 32.0;
        match self.you.tab {
            0 => {
                // Bio
                let bio = meta.bio.clone().or(me.bio.clone()).filter(|b| !b.trim().is_empty());
                if let Some(b) = bio {
                    ui::label(c, &self.text, "Bio", 16.0, y, head, inner); y += 30.0;
                    let base = Style::new(16.0, 400, self.theme.c("text-default")).lh(21.0);
                    for (bi, blk) in markdown::parse(&b).iter().enumerate() {
                        let key = me.id.0 ^ (bi as u64 * 7919);
                        let (paras, x0): (Vec<Paragraph>, f32) = match blk {
                            markdown::Block::Para(r) | markdown::Block::Heading(_, r) | markdown::Block::Subtext(r) | markdown::Block::List { runs: r, .. } => {
                                if r.iter().all(|x| x.text.trim().is_empty()) { (vec![], 16.0) } else { (vec![self.runs_para(r, base, inner, key)], 16.0) }
                            }
                            markdown::Block::Quote(ib) => (ib.iter().filter_map(|b| if let markdown::Block::Para(r) = b { Some(self.runs_para(r, base, inner - 12.0, key ^ 3)) } else { None }).collect(), 28.0),
                            markdown::Block::Code { text: t, .. } => { let mut s2 = base; s2.mono = true; s2.size = 13.0; (vec![text::simple(&self.text, t, s2, inner, None, TextAlign::Left)], 16.0) }
                        };
                        for p in paras {
                            if x0 > 16.0 { ui::rrect(c, Rect::from_xywh(16.0, y, 3.0, p.height()), 1.5, self.theme.c("background-mod-strong")); }
                            p.paint(c, (x0, y)); y += p.height() + 4.0;
                        }
                    }
                    y += 20.0;
                }
                // Membre depuis
                ui::label(c, &self.text, "Membre depuis", 16.0, y, head, inner); y += 30.0;
                self.icons.draw(c, "ClydeIcon", 16.0, y + 1.0, 20.0, self.theme.c("icon-default"));
                ui::label_vc(c, &self.text, &profile::short_date(me.id.timestamp_ms() as i64), 44.0, y, 22.0, self.st(16.0, 500, "text-default"), inner - 30.0);
                y += 22.0 + 20.0;
                // Connexions
                let comptes = data.as_ref().map(|d| d.connected_accounts.clone()).unwrap_or_default();
                if !comptes.is_empty() {
                    ui::label(c, &self.text, "Connexions", 16.0, y, head, inner); y += 32.0;
                    let n = comptes.len();
                    ui::rrect(c, Rect::from_xywh(16.0, y, w - 32.0, n as f32 * 56.0), 16.0, self.theme.c("background-surface-high"));
                    for (i, a) in comptes.iter().enumerate() {
                        let ry = y + i as f32 * 56.0;
                        if i > 0 { ui::fill(c, Rect::from_xywh(52.0, ry, w - 68.0, 0.6), self.theme.c("background-mod-subtle")); }
                        let icon = if a.kind == "domain" { "GlobeEarthIcon" } else { "LinkIcon" };
                        self.icons.draw(c, icon, 32.0, ry + 16.0, 24.0, self.theme.c("icon-default"));
                        let nst = self.st(16.0, 500, "text-strong");
                        let tw = ui::measure(&self.text, &a.name, nst).0.min(w - 32.0 - 68.0 - 60.0);
                        ui::label_vc(c, &self.text, &a.name, 68.0, ry, 56.0, nst, tw + 2.0);
                        if a.verified {
                            ui::circle(c, 68.0 + tw + 14.0, ry + 28.0, 8.0, self.theme.c("text-strong"));
                            self.icons.draw(c, "CheckmarkSmallBoldIcon", 68.0 + tw + 6.0, ry + 20.0, 16.0, self.theme.c("background-surface-high"));
                        }
                        self.icons.draw(c, "LinkExternalSmallIcon", w - 32.0 - 20.0, ry + 18.0, 20.0, self.theme.c("icon-muted"));
                        if a.kind == "domain" && !a.name.is_empty() {
                            self.hits.push((Rect::from_xywh(16.0, ry, w - 32.0, 56.0), Action::Ct(pins::CtAction::OpenUrl(format!("https://{}", a.name)))));
                        }
                    }
                    y += n as f32 * 56.0 + 14.0;
                }
                // Amis
                let amis: Vec<User> = self.store.relationships.iter().filter(|r| r.kind == 1).take(5).map(|r| r.user.clone()).collect();
                if !amis.is_empty() {
                    let r = Rect::from_xywh(16.0, y, w - 32.0, 54.0);
                    ui::rrect(c, r, 16.0, self.theme.c("background-surface-high"));
                    ui::label_vc(c, &self.text, "Amis", 32.0, y, 54.0, self.st(16.0, 600, "text-strong"), 80.0);
                    self.icons.draw(c, "ChevronSmallRightIcon", w - 32.0 - 20.0, y + 17.0, 20.0, self.theme.c("icon-muted"));
                    let mut ax2 = w - 32.0 - 20.0 - 8.0 - 24.0 - (amis.len() as f32 - 1.0) * 18.0;
                    let card = self.theme.c("background-surface-high");
                    for u in &amis { ui::circle(c, ax2 + 12.0, y + 27.0, 13.5, card); self.avatar(c, u, ax2, y + 15.0, 24.0, false); ax2 += 18.0; }
                    self.hits.push((r, Action::Friends(friends::FA::Open)));
                    y += 54.0 + 14.0;
                }
            }
            t => {
                let msg = if t == 1 { "Aucune activité à afficher." } else { "La liste de souhaits est vide." };
                ui::label_centered(c, &self.text, msg, Rect::from_xywh(32.0, y + 20.0, w - 64.0, 44.0), self.st(15.0, 400, "text-muted"), Some(2));
                y += 100.0;
            }
        }
        let content = y + off + bar_h + 12.0 + self.inset_bottom + 16.0;
        self.you.scroll.max = (content - h).max(0.0);
        c.restore();
        if let Some(t) = ancien { self.theme = t; }
        // ---- effet de profil : par-dessus la page, sous la barre tactile, sans intercepter les touchers
        self.draw_effet(c, me.id, meta.profile_effect.as_ref(), Rect::from_xywh(0.0, 0.0, w, h));

        // ---- barre flottante
        let r = Rect::from_xywh(16.0, bar_bottom - bar_h, w - 32.0, bar_h);
        ui::rrect(c, r, 18.0, self.theme.c("background-base-lowest"));
        ui::stroke_rrect(c, r.with_inset((0.45, 0.45)), 18.0, 0.9, Color::from_argb(30, 255, 255, 255));
        let items = [("QuestsIcon", "Quêtes", Action::Settings(settings::SA::Neutral)), ("ShopIcon", "Boutique", Action::Settings(settings::SA::Neutral)),
            ("NitroWheelIcon", "Nitro", Action::Nitro(nitro::NA::Open)), ("SettingsIcon", "Paramètres", Action::Settings(settings::SA::OpenSettings))];
        let iw = r.width() / 4.0;
        for (i, (ic, label, a)) in items.into_iter().enumerate() {
            let cx = r.left + iw * i as f32;
            self.icons.draw(c, ic, cx + iw / 2.0 - 12.0, r.top + 10.0, 24.0, self.theme.c("icon-default"));
            ui::label_centered(c, &self.text, label, Rect::from_xywh(cx, r.top + 38.0, iw, 18.0), self.st(12.0, 500, "text-strong"), Some(1));
            self.hits.push((Rect::from_xywh(cx, r.top, iw, bar_h), a));
        }
    }
}
