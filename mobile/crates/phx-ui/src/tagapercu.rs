//! Feuille d'aperçu d'un tag de serveur : touché sur une pastille « ✦ TAG » (chat, membres, profil…), elle montre le serveur du tag.
//!
//! Données : `primary_guild.identity_guild_id` de l'utilisateur, puis `GET /guilds/{id}/profile` (lecture seule ; endpoint supposé
//! d'après la fiche de tag du client officiel, voir `phx_core::parse_guild_profile`). Tant que la réponse n'est pas là, ou si elle
//! échoue, on affiche ce que le serveur connu localement fournit (nom, icône, bannière) sans inventer de chiffres.
//! « Rejoindre » : aucun code d'invitation n'est connu pour un tag, donc pas de requête inventée : « Bientôt ».
//! « Aller sur le serveur » (déjà membre) ouvre le serveur ; « Crée ton propre tag de serveur » : « Bientôt ».
use super::*;
use phx_core::GuildProfileInfo;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum TA { Ouvrir(Id, String), Close, Neutral, Rejoindre, Aller(Id), Creer }

/// Bouton principal : « Aller sur le serveur » si l'on est déjà membre, sinon « Rejoindre ».
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Bouton { Rejoindre, Aller }
pub(crate) fn choix_bouton(membre: bool) -> Bouton { if membre { Bouton::Aller } else { Bouton::Rejoindre } }
impl Bouton { fn libelle(self) -> &'static str { match self { Bouton::Rejoindre => "Rejoindre", Bouton::Aller => "Aller sur le serveur" } } }

/// Date de création (ms Unix) d'un serveur, dérivée de son identifiant (flocon Discord).
pub(crate) fn creation_ms(id: u64) -> u64 { (id >> 22) + 1_420_070_400_000 }

/// « oct. 2019 » à partir d'un horodatage en ms.
pub(crate) fn mois_annee(ms: u64) -> String {
    const M: [&str; 12] = ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."];
    let days = (ms / 86_400_000) as i64;
    // jour civil (algorithme de Hinnant)
    let z = days + 719_468; let era = z.div_euclid(146_097); let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{} {y}", M[(m - 1) as usize])
}

/// Nombre avec espaces fines de milliers (« 5 432 »).
pub(crate) fn nombre(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 { out.push('\u{a0}'); }
        out.push(ch);
    }
    out
}

pub(crate) struct TagApercu {
    guild: Option<Id>,
    tag: String,
    info: Option<Result<GuildProfileInfo, String>>,
    pub(crate) anim: Spring,
    /// Durée restante (s) de la pastille « Bientôt ».
    bientot: f32,
}
impl Default for TagApercu {
    fn default() -> Self { TagApercu { guild: None, tag: String::new(), info: None, anim: Spring::new(0.0), bientot: 0.0 } }
}

impl App {
    /// Tag touché : ouvre la feuille du serveur du tag.
    pub(crate) fn tag_ouvrir(&mut self, g: Id, tag: String) {
        self.focus = Focus::None;
        self.tiroir_reinit_pour(super::tiroir::Cle::TagApercu);
        self.tagap.guild = Some(g); self.tagap.tag = tag; self.tagap.info = None; self.tagap.bientot = 0.0;
        self.tagap.anim.target = 1.0;
        self.cmd(Command::FetchGuildProfile { guild: g });
    }
    pub(crate) fn tag_open(&self) -> bool { self.tagap.guild.is_some() }
    pub(crate) fn tag_back(&mut self) -> bool {
        if self.tagap.guild.is_some() && self.tagap.anim.target > 0.5 { self.tagap.anim.target = 0.0; return true; }
        false
    }
    pub(crate) fn tag_step(&mut self, dt: f32) -> bool {
        let mut a = self.tagap.anim.step(dt);
        if self.tagap.bientot > 0.0 { self.tagap.bientot = (self.tagap.bientot - dt).max(0.0); a = true; }
        if self.tagap.anim.value == 0.0 && self.tagap.anim.target == 0.0 { self.tagap.guild = None; }
        a
    }
    pub(crate) fn tag_settle(&mut self) {
        let s = &mut self.tagap.anim; s.value = s.target; s.vel = 0.0;
        if s.target == 0.0 { self.tagap.guild = None; }
    }
    pub(crate) fn tag_event(&mut self, e: Event) {
        if let Event::GuildProfile { guild, result } = e {
            if self.tagap.guild == Some(guild) { self.tagap.info = Some(result); }
        }
    }
    pub(crate) fn tag_act(&mut self, a: TA) {
        match a {
            TA::Ouvrir(g, t) => self.tag_ouvrir(g, t),
            TA::Close => self.tagap.anim.target = 0.0,
            TA::Neutral => {}
            TA::Rejoindre | TA::Creer => self.tagap.bientot = 2.0,
            TA::Aller(g) => {
                self.tagap.anim.target = 0.0;
                self.profile_close();
                self.ct.stack.clear();
                self.gui.sheet = None;
                self.chat_anim.target = 0.0;
                self.sel_guild = Some(g);
                self.tab = Tab::Servers;
            }
        }
    }

    /// Entrées tactiles : la feuille consomme tout ; un toucher sans mouvement active la zone sous le doigt.
    pub(crate) fn tag_input(&mut self, i: Input) -> bool {
        if !self.tag_open() { return false; }
        match i {
            Input::Down { x, y } => { self.tagap_touch = Some(friends::Touch::new(x, y)); }
            Input::Move { x, y } => {
                let Some(t) = self.tagap_touch.as_mut() else { return true };
                if !t.moved && ((x - t.sx).abs() > 8.0 || (y - t.sy).abs() > 8.0) { t.moved = true; }
                t.x = x; t.y = y;
            }
            Input::Up { x, y } => {
                let Some(t) = self.tagap_touch.take() else { return true };
                if t.moved { return true; }
                if let Some(a) = self.hits.trouver(x, y).map(|(_, a)| a.clone()) { self.act(a); }
            }
            Input::Cancel => { self.tagap_touch = None; }
            _ => return false,
        }
        true
    }

    /// Zone tactile d'une pastille de tag dessinée en `r` (si le serveur du tag est connu).
    pub(crate) fn tag_zone(&mut self, r: Rect, t: &PrimaryGuild) {
        if let Some(g) = t.identity_guild_id { self.hits.push((r, Action::Tag(TA::Ouvrir(g, t.tag.clone().unwrap_or_default())))); }
    }

    /// Captures : ouvre l'aperçu du tag (`g` : id du serveur, texte du tag).
    pub fn tag_apercu_test(&mut self, g: u64, tag: &str) { self.tag_ouvrir(Id(g), tag.to_string()); self.tagap.anim.value = 1.0; }

    /// Captures : pose un tag (serveur `g`) sur tous les utilisateurs connus et les auteurs des messages chargés.
    pub fn tag_donnees_test(&mut self, g: u64) {
        let t = PrimaryGuild { identity_guild_id: Some(Id(g)), identity_enabled: true, tag: Some("DEMO".into()), badge: Some("scn_tag_demo".into()) };
        for u in self.store.users.values_mut() { u.primary_guild = Some(t.clone()); }
        for ch in self.store.messages.values_mut() { for m in ch.list.iter_mut() { m.author.primary_guild = Some(t.clone()); } ch.version += 1; }
    }

    pub(crate) fn draw_tag_apercu(&mut self, c: &Canvas) {
        let Some(g) = self.tagap.guild else { return };
        let w = self.w;
        let p = self.tagap.anim.value.clamp(0.0, 1.0);
        let local = self.store.guild(g).map(|x| (x.name.clone(), x.icon.clone(), x.banner.clone(), x.member_count));
        let membre = local.is_some();
        // données : réponse du profil, sinon serveur connu localement
        let distant = self.tagap.info.clone().and_then(|r| r.ok());
        let (nom, icone, banniere, verifie, compteurs) = match (&distant, &local) {
            (Some(d), _) => (Some(d.name.clone()), d.icon.clone(), d.banner.clone(), d.verified || d.partnered, Some((d.online, d.members))),
            (None, Some((n, i, b, m))) => (Some(n.clone()), i.clone(), b.clone(), false, if *m > 0 { Some((0, *m)) } else { None }),
            _ => (None, None, None, false, None),
        };
        let echec = matches!(self.tagap.info, Some(Err(_))) && distant.is_none();
        let ban_h = 136.0;
        let ico = 84.0;
        let content = ban_h - 30.0 + ico + 12.0 + 32.0 + 6.0 + 22.0 + 22.0 + 16.0 + 48.0 + 12.0 + 40.0 + 12.0;
        let fond_c = self.theme.c("background-surface-high");
        let top = self.tiroir_cadre(c, super::tiroir::Cle::TagApercu, p, super::tiroir::Dim::fixe(content + self.inset_bottom), 0.0, Action::Tag(TA::Close), Action::Tag(TA::Neutral), fond_c, 24.0);
        // bannière (ou fond uni)
        let br = Rect::from_xywh(0.0, top, w, ban_h);
        c.save();
        c.clip_rrect(skia_safe::RRect::new_rect_radii(br, &[skia_safe::Point::new(24.0, 24.0), skia_safe::Point::new(24.0, 24.0), skia_safe::Point::new(0.0, 0.0), skia_safe::Point::new(0.0, 0.0)]), None, true);
        ui::fill(c, br, self.theme.c("background-mod-strong"));
        if let Some(img) = banniere.as_ref().and_then(|b| self.image(&format!("{}/banners/{}/{}.png?size=480", self.cfg.cdn, g.0, b))) { ui::image_rrect(c, &img, br, 0.0); }
        c.restore();
        ui::rrect(c, Rect::from_xywh(w / 2.0 - 18.0, top + 8.0, 36.0, 4.0), 2.0, Color::from_argb(200, 255, 255, 255));
        // icône chevauchant la bannière, avec liseré
        let ir = Rect::from_xywh(16.0, top + ban_h - 30.0, ico, ico);
        ui::rrect(c, ir.with_outset((4.0, 4.0)), 28.0, fond_c);
        match icone.as_ref().and_then(|h| self.image(&format!("{}/icons/{}/{}.png?size=128", self.cfg.cdn, g.0, h))) {
            Some(img) => ui::image_rrect(c, &img, ir, 24.0),
            None => {
                ui::rrect(c, ir, 24.0, self.theme.c("background-surface-higher"));
                let ac = nom.as_deref().map(Self::guild_acronym).unwrap_or_else(|| self.tagap.tag.clone());
                ui::label_centered(c, &self.text, &ac, ir, Style::new(26.0, 600, self.theme.c("text-default")), Some(1));
            }
        }
        let mut y = ir.bottom + 12.0;
        // nom + badge
        let nst = self.st(24.0, 700, "text-strong");
        match &nom {
            Some(n) => {
                let maxw = w - 32.0 - if verifie { 30.0 } else { 0.0 };
                let nw = ui::label_vc(c, &self.text, n, 16.0, y, 32.0, nst, maxw);
                if verifie {
                    let (cx, cy) = (16.0 + nw + 8.0 + 11.0, y + 16.0);
                    ui::circle(c, cx, cy, 11.0, Color::from_rgb(88, 101, 242));
                    self.icons.draw(c, "CheckmarkSmallBoldIcon", cx - 8.0, cy - 8.0, 16.0, Color::WHITE);
                }
            }
            None if echec => { ui::label_vc(c, &self.text, &format!("Tag « {} »", self.tagap.tag), 16.0, y, 32.0, nst, w - 32.0); }
            None => ui::rrect(c, Rect::from_xywh(16.0, y + 4.0, 200.0, 24.0), 8.0, self.theme.c("background-mod-subtle")),
        }
        y += 32.0 + 6.0;
        // « ● N en ligne ● N membres » puis « depuis <mois année> »
        let mst = self.st(15.0, 500, "text-muted");
        match compteurs {
            Some((on, mem)) => {
                let mut x = 16.0;
                if distant.is_some() {
                    let a = format!("{} en ligne", nombre(on));
                    let aw = ui::measure(&self.text, &a, mst).0;
                    ui::circle(c, x + 4.0, y + 11.0, 4.0, self.theme.c("status-online"));
                    ui::label_vc(c, &self.text, &a, x + 12.0, y, 22.0, mst, aw + 4.0);
                    x += 12.0 + aw + 14.0;
                }
                let b = format!("{} membres", nombre(mem));
                let bw = ui::measure(&self.text, &b, mst).0;
                ui::circle(c, x + 4.0, y + 11.0, 4.0, self.theme.c("icon-status-offline"));
                ui::label_vc(c, &self.text, &b, x + 12.0, y, 22.0, mst, bw + 4.0);
            }
            None if echec => { ui::label_vc(c, &self.text, "Infos du serveur indisponibles", 16.0, y, 22.0, mst, w - 32.0); }
            None => ui::rrect(c, Rect::from_xywh(16.0, y + 3.0, 150.0, 16.0), 6.0, self.theme.c("background-mod-subtle")),
        }
        y += 22.0;
        let depuis = format!("depuis {}", mois_annee(creation_ms(g.0)));
        ui::label_vc(c, &self.text, &depuis, 16.0, y, 22.0, mst, w - 32.0);
        y += 22.0 + 16.0;
        // bouton principal
        let b = choix_bouton(membre);
        let r = Rect::from_xywh(16.0, y, w - 32.0, 48.0);
        let vert = Color::from_rgb(0, 135, 67);
        ui::rrect(c, r, 14.0, vert);
        ui::label_centered(c, &self.text, b.libelle(), r, Style::new(17.0, 600, Color::WHITE), Some(1));
        self.hits.push((r, Action::Tag(match b { Bouton::Aller => TA::Aller(g), Bouton::Rejoindre => TA::Rejoindre })));
        y += 48.0 + 12.0;
        // lien « Crée ton propre tag de serveur »
        let lr = Rect::from_xywh(16.0, y, w - 32.0, 40.0);
        ui::label_centered(c, &self.text, "Crée ton propre tag de serveur", lr, self.st(16.0, 500, "text-muted"), Some(1));
        self.hits.push((lr, Action::Tag(TA::Creer)));
        // pastille « Bientôt »
        if self.tagap.bientot > 0.0 {
            let st = self.st(13.0, 600, "text-default");
            let bw = ui::measure(&self.text, "Bientôt", st).0 + 24.0;
            let pr = Rect::from_xywh((w - bw) / 2.0, r.top - 36.0, bw, 28.0);
            ui::rrect(c, pr, 14.0, self.theme.c("background-mod-strong"));
            ui::label_centered(c, &self.text, "Bientôt", pr, st, Some(1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn date_depuis_l_id() {
        // 1ᵉʳ janvier 2015 00:00 UTC = époque Discord, id 0
        assert_eq!(creation_ms(0), 1_420_070_400_000);
        assert_eq!(mois_annee(creation_ms(0)), "janv. 2015");
        // id réel de serveur : 41771983423143937 (Discord API) = 2015-04-26
        assert_eq!(mois_annee(creation_ms(41_771_983_423_143_937)), "avr. 2015");
        // 2019-10-15 12:00 UTC
        assert_eq!(mois_annee(1_571_140_800_000), "oct. 2019");
        assert_eq!(mois_annee(1_575_071_999_000), "nov. 2019");
        assert_eq!(mois_annee(1_575_158_400_000), "déc. 2019");
    }
    #[test]
    fn choix_du_bouton() {
        assert_eq!(choix_bouton(true), Bouton::Aller);
        assert_eq!(choix_bouton(false), Bouton::Rejoindre);
        assert_eq!(Bouton::Aller.libelle(), "Aller sur le serveur");
        assert_eq!(Bouton::Rejoindre.libelle(), "Rejoindre");
    }
    #[test]
    fn milliers() {
        assert_eq!(nombre(5), "5");
        assert_eq!(nombre(1025), "1\u{a0}025");
        assert_eq!(nombre(1_234_567), "1\u{a0}234\u{a0}567");
    }
}
