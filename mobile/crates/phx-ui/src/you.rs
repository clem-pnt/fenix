//! Onglet « Vous » (Ignis) : profil d'abord (bannière, avatar, nom, statut d'humeur, « Modifier le
//! profil »), puis réglages groupés en cartes (statut, compte, appareils, apparence, paramètres, amis).
use super::*;

#[derive(Default)]
pub(crate) struct You { pub scroll: Scroll, demande: bool }

const AV: f32 = 88.0;

fn statut_libelle(s: &str) -> &'static str {
    match s { "online" => "En ligne", "idle" => "Inactif", "dnd" => "Ne pas déranger", _ => "Invisible" }
}

impl App {
    pub(crate) fn draw_you(&mut self, c: &Canvas) {
        let (w, h) = (self.w, self.h);
        let Some(me) = self.store.me.clone() else { return };
        if self.store.ready && !self.you.demande { self.you.demande = true; self.cmd(Command::FetchProfile { user: me.id, guild: None }); }
        let data = self.mon_profil();
        let meta = data.as_ref().and_then(|d| d.user_profile.clone()).unwrap_or_default();
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), self.theme.c("ig-bg"));
        let top = self.inset_top;
        let off = self.you.scroll.offset;
        let bas = h - self.inset_bottom - self.nav_h();
        // pas de découpe au-dessus de la barre d'onglets : le contenu passe dessous (barre flottante en verre),
        // la dernière carte n'apparaît plus tranchée net ; le défilement l'amène au-dessus de la barre
        c.save();
        // ---- bannière : image, couleur d'accent du profil, sinon dégradé flamme
        let bh = top + 112.0;
        let br = Rect::from_xywh(0.0, -off, w, bh);
        let hash = meta.banner.clone().or(me.banner.clone());
        let img = hash.and_then(|hh| { let url = format!("{}/banners/{}/{}.png?size=600", self.cfg.cdn, me.id.0, hh); self.image(&url) });
        match (img, meta.accent_color.or(me.accent_color)) {
            (Some(i), _) => ui::image_rrect(c, &i, br, 0.0),
            (None, Some(a)) => ui::fill(c, br, ui::rgb(a)),
            (None, None) => {
                let (cols, pos) = self.theme.flamme();
                c.draw_rect(br, &ui::grad_paint(br, &cols, &pos));
                // reflets : clair en haut à droite, sombre en bas à gauche
                ui::shadow(c, Rect::from_xywh(w * 0.7, -off - 20.0, w * 0.3, 60.0), 30.0, Color::from_argb(70, 255, 255, 255), 50.0, 0.0);
            }
        }
        // réglages, en haut à droite de la bannière
        let sr = Rect::from_xywh(w - 12.0 - 36.0, top + 8.0 - off, 36.0, 36.0);
        ui::rrect(c, sr, 12.0, Color::from_argb(72, 0, 0, 0));
        self.icons.draw(c, "SettingsIcon", sr.left + 9.0, sr.top + 9.0, 18.0, Color::WHITE);
        self.hits.push((sr, Action::Settings(settings::SA::OpenSettings)));

        // ---- avatar arrondi (30), cadre du fond, pastille de statut
        let (ax, ay) = (18.0, bh - 44.0 - off);
        let av = Rect::from_xywh(ax, ay, AV, AV);
        ui::rrect(c, av.with_outset((5.0, 5.0)), 35.0, self.theme.c("ig-bg"));
        let url = self.avatar_url(&me);
        match self.image_visible(c, av, &url) {
            Some(i) => ui::image_rrect(c, &i, av, 30.0),
            None => ui::rrect(c, av, 30.0, super::home::teinte(me.id.0)),
        }
        self.status_dot_sur(c, me.id, ax + 6.0, ay + 6.0, AV, self.theme.c("ig-bg"));
        self.hits.push((av, Action::Settings(settings::SA::OpenStatus)));

        // ---- identité
        let mut y = ay + AV + 14.0;
        ui::label_bl(c, &self.text, me.display_name(), 18.0, y + 24.0, self.st(24.0, 800, "ig-text"), w - 36.0);
        y += 32.0;
        let pronoms = meta.pronouns.clone().filter(|p| !p.is_empty());
        let ident = match pronoms { Some(p) => format!("{} · {p}", me.username), None => me.username.clone() };
        ui::label_bl(c, &self.text, &ident, 18.0, y + 14.0, self.st(13.5, 500, "ig-muted"), w - 36.0);
        y += 26.0;
        // statut d'humeur (statut personnalisé)
        let cs = self.store.custom_status(me.id).cloned().filter(|a| a.state.as_deref().map(|s| !s.is_empty()).unwrap_or(false) || a.emoji.is_some());
        let (txt, vide) = match &cs { Some(cs) => (cs.state.clone().unwrap_or_default(), false), None => ("Définir un statut".to_string(), true) };
        let emoji = cs.as_ref().and_then(|cs| cs.emoji.as_ref()).and_then(|e| e.id.map(|i| (i, e.animated)));
        let mst = self.st(13.0, 500, if vide { "ig-muted" } else { "ig-soft" });
        let ew = if emoji.is_some() { 22.0 } else { 0.0 };
        let tw = ui::measure(&self.text, &txt, mst).0.min(w - 36.0 - 50.0 - ew);
        let mr = Rect::from_xywh(18.0, y, tw + ew + 24.0 + 22.0, 32.0);
        self.fond_secondaire(c, mr, 12.0);
        let mut tx = mr.left + 12.0;
        if let Some((e, anim)) = emoji { self.dessiner_emoji(c, e, anim, Rect::from_xywh(tx, mr.top + 8.0, 16.0, 16.0)); tx += 22.0; }
        ui::label_vc(c, &self.text, &txt, tx, mr.top, mr.height(), mst, tw + 1.0);
        self.icons.draw(c, "PencilIcon", mr.right - 22.0, mr.top + 9.0, 14.0, self.theme.c("ig-muted"));
        self.hits.push((mr, Action::Settings(settings::SA::OpenStatus)));
        y += 32.0 + 12.0;
        // modifier le profil
        let r = Rect::from_xywh(18.0, y, w - 36.0, 42.0);
        self.bouton_primaire(c, r, "Modifier le profil", Some("PencilIcon"), Action::Settings(settings::SA::ModifierProfil));
        y += 42.0 + 2.0;

        // ---- réglages en cartes
        let statut = statut_libelle(self.store.status(me.id)).to_string();
        y = self.carte_reglages(c, y + 12.0, None, vec![
            ("UserCircleIcon", "Statut".into(), statut, Action::Settings(settings::SA::OpenStatus)),
            ("ShieldIcon", "Compte et sécurité".into(), String::new(), Action::Settings(settings::SA::Ouvrir("compte"))),
            ("MobilePhoneIcon", "Appareils connectés".into(), String::new(), Action::Settings(settings::SA::Ouvrir("appareils"))),
            ("BellIcon", "Notifications".into(), String::new(), Action::Settings(settings::SA::Ouvrir("notifications"))),
        ]);
        let theme = crate::theme::THEMES.iter().find(|t| t.0 == self.theme.name).map(|t| t.1).unwrap_or("Flamme").to_string();
        let amis = self.store.relationships.iter().filter(|r| r.kind == 1).count();
        let carte2 = y + 12.0;
        y = self.carte_reglages(c, carte2, None, vec![
            ("PaintPaletteIcon", "Apparence".into(), theme, Action::Settings(settings::SA::Ouvrir("apparence"))),
            ("FriendsIcon", "Amis".into(), if amis > 0 { amis.to_string() } else { String::new() }, Action::Friends(friends::FA::Open)),
            ("SettingsIcon", "Paramètres".into(), String::new(), Action::Settings(settings::SA::OpenSettings)),
        ]);
        // pastilles des trois thèmes sur la ligne Apparence (l'actif cerclé d'accent)
        let sy = carte2 + 26.0;
        let mut sx = w - 14.0 - 14.0 - 16.0 - 6.0 - ui::measure(&self.text, crate::theme::THEMES.iter().find(|t| t.0 == self.theme.name).map(|t| t.1).unwrap_or("Flamme"), Style::new(13.0, 500, Color::WHITE)).0 - 10.0 - 3.0 * 21.0;
        for (k, col) in [("flamme", 0xff6a2e), ("braise", 0xffb347), ("aube", 0xfbf7f3)] {
            if self.theme.name == k { ui::circle(c, sx + 8.0, sy, 11.0, self.theme.c("ig-accent")); }
            ui::circle(c, sx + 8.0, sy, 9.0, self.theme.c("ig-surface"));
            ui::circle(c, sx + 8.0, sy, 7.0, ui::rgb(col));
            sx += 21.0;
        }
        // bio et ancienneté
        let bio = meta.bio.clone().or(me.bio.clone()).filter(|b| !b.trim().is_empty());
        y += 12.0;
        let inner = w - 28.0 - 28.0;
        let base = Style::new(14.0, 400, self.theme.c("ig-soft")).lh(20.0);
        let paras: Vec<Paragraph> = bio.map(|b| markdown::parse(&b).iter().enumerate().filter_map(|(bi, blk)| match blk {
            markdown::Block::Para(r) | markdown::Block::Heading(_, r) | markdown::Block::Subtext(r) | markdown::Block::List { runs: r, .. } =>
                (!r.iter().all(|x| x.text.trim().is_empty())).then(|| self.runs_para(r, base, inner, me.id.0 ^ (bi as u64 * 7919))),
            markdown::Block::Quote(ib) => ib.iter().find_map(|b| if let markdown::Block::Para(r) = b { Some(self.runs_para(r, base, inner, me.id.0 ^ 3)) } else { None }),
            markdown::Block::Code { text: t, .. } => { let mut s2 = base; s2.mono = true; s2.size = 13.0; Some(text::simple(&self.text, t, s2, inner, None, TextAlign::Left)) }
        }).collect()).unwrap_or_default();
        let bio_h: f32 = paras.iter().map(|p| p.height() + 4.0).sum();
        let ch = 26.0 + if paras.is_empty() { 0.0 } else { bio_h + 8.0 } + 38.0;
        let cr = Rect::from_xywh(14.0, y, w - 28.0, ch);
        ui::rrect(c, cr, 18.0, self.theme.c("ig-surface"));
        ui::stroke_rrect(c, cr.with_inset((0.5, 0.5)), 18.0, 1.0, self.theme.c("ig-line"));
        ui::label_bl(c, &self.text, "À PROPOS", cr.left + 14.0, cr.top + 20.0, Style::new(11.0, 700, self.theme.c("ig-muted")), 200.0);
        let mut py = cr.top + 30.0;
        for p in &paras { p.paint(c, (cr.left + 14.0, py)); py += p.height() + 4.0; }
        if !paras.is_empty() { py += 8.0; }
        self.icons.draw(c, "FireIcon", cr.left + 14.0, py + 2.0, 16.0, self.theme.c("ig-accent"));
        ui::label_vc(c, &self.text, &crate::i18n::tr_avec("Membre depuis le {}", &[("{}", &profile::short_date(me.id.timestamp_ms() as i64))]), cr.left + 38.0, py, 20.0, self.st(13.0, 500, "ig-soft"), inner - 24.0);
        y = cr.bottom + 20.0;
        let content = y + off - (bas - h);
        self.you.scroll.max = (content - h).max(0.0);
        c.restore();
    }
}
