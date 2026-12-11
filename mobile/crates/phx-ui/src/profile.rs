//! Feuille de profil utilisateur (touche sur un avatar ou un pseudo) : bannière, avatar et décoration,
//! pseudo stylé, nom d'utilisateur et pronoms, tag de serveur, statut perso, « À propos de moi »,
//! « Membre depuis », rôles, amis et serveurs en commun. Glisser vers le bas ou retour Android : fermeture.
use super::*;
use skia_safe::{Paint, PaintStyle, RRect};

/// Actions de la feuille de profil (enveloppées dans `Action::Profile`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PA { Open(Id, Option<Id>), Close, Message(Id), AddFriend(Id), Accept(Id), Tab(u8), EditMain, EditServer, Menu, Liste(u8), Guilde(Id), Mi(MI), Soon, Fermer, Noop, Badge(usize), Tag(Option<Id>),
    /// Bloquer : ouvre la confirmation ; confirmation ; annulation ; afficher les messages bloqués d'une série (id du premier).
    Bloquer(Id), ConfirmerBloquer(Id), AnnulerBloquer, Reveler(Id) }

/// Entrées du menu « … » de la feuille.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum MI { Mention, Message, Ami, Ignorer, Bloquer, CopierNom, CopierId, Modifier, ProfilPrincipal }

pub(crate) struct Profile {
    pub user: Option<Id>,
    pub guild: Option<Id>,
    pub anim: Spring,
    /// Décalage vers le bas pendant le glissement (dp).
    pub drag: Spring,
    pub sc: Scroll,
    pub data: Option<UserProfile>,
    pub loading: bool,
    cache: HashMap<(Id, Option<Id>), UserProfile>,
    /// Onglet actif : 0 Principal, 1 Tableau, 2 Activité, 3 Liste de souhaits.
    tab: u8,
    /// Défilement horizontal de la barre d'onglets (dp) et zone tactile de la barre (pour le geste).
    tab_sc: Scroll,
    tab_zone: Rect,
    /// Menu « … » ouvert.
    menu: bool,
    /// Liste plein écran ouverte : 0 serveurs en commun, 1 amis en commun.
    liste: Option<u8>,
    lsc: Scroll,
    /// Texte du message éphémère (« Bientôt », « Copié »).
    toast: &'static str,
    /// Description d'un badge touché (affichée à la place du toast quand `toast` est vide).
    info: String,
    /// Descriptions des badges affichés (même ordre que l'API), rafraîchies à chaque dessin.
    badge_list: Vec<Badge>,
    /// Propriétaire des badges affichés (profil ou onglet Vous).
    badge_qui: Option<Id>,
    /// Durée restante (s) du message « Bientôt ».
    bientot: f32,
    /// Bas du bouton « … » (le menu s'ouvre juste dessous).
    menu_y: f32,
    /// Confirmation « Bloquer X ? » ouverte pour ce compte.
    confirm_bloquer: Option<Id>,
    /// Séries de messages bloqués affichées (id du premier message de la série).
    pub(crate) reveles: HashSet<Id>,
    /// Comptes ignorés pendant cette session (la relation n'existe pas toujours côté liste d'amis).
    ignores: HashSet<Id>,
}
impl Default for Profile {
    fn default() -> Self { Profile { user: None, guild: None, anim: Spring::new(0.0), drag: Spring::new(0.0), sc: Scroll::default(), data: None, loading: false, cache: HashMap::new(), tab: 0, tab_sc: Scroll::default(), tab_zone: Rect::new_empty(), menu: false, liste: None, lsc: Scroll::default(), toast: "Bientôt", info: String::new(), badge_list: Vec::new(), badge_qui: None, bientot: 0.0, menu_y: 0.0, confirm_bloquer: None, reveles: HashSet::new(), ignores: HashSet::new() } }
}

const BANNER_H: f32 = 110.0;
const AV: f32 = 80.0;
/// Haut de la feuille sous la barre d'état (mesuré sur l'officiel : 87,5 dp avec 28 dp de barre).
const SHEET_TOP: f32 = 59.5;
const SHEET_R: f32 = 24.0;

/// Date courte « 3 déc. 2021 » (format de l'appli en français).
pub(crate) fn short_date(ms: i64) -> String {
    const M: [&str; 12] = ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."];
    let (y, m, d) = time::civil(ms.div_euclid(86_400_000));
    format!("{d} {} {y}", M[(m - 1) as usize])
}

impl App {
    /// Profil complet du compte connecté (sans serveur), s'il a déjà été reçu.
    pub(crate) fn mon_profil(&self) -> Option<UserProfile> {
        let me = self.store.me.as_ref()?.id;
        self.profile.cache.get(&(me, None)).cloned()
    }

    /// Étape de capture « profil:<rang> » : ouvre la feuille du n-ième utilisateur connu (ordre des ID).
    pub fn profile_test_step(&mut self, s: &str) -> bool {
        // profil:<rang>[:g][:menu|:liste0|:liste1|:tab<n>] (g : ouvert depuis le premier serveur)
        let Some(reste) = s.strip_prefix("profil:") else { return false };
        let mut parts = reste.split(':');
        let rang = parts.next().unwrap_or("");
        let opts: Vec<&str> = parts.collect();
        let mut ids: Vec<Id> = self.store.users.keys().copied().collect();
        ids.sort_by_key(|i| i.0);
        // profil:@<nom d'utilisateur> : ouvre ce compte (captures)
        let n = match rang.strip_prefix('@') {
            Some(nom) => match ids.iter().position(|i| self.store.users.get(i).map(|u| u.username == nom).unwrap_or(false)) { Some(n) => n, None => return false },
            None => match rang.parse::<usize>() { Ok(n) => n, Err(_) => return false },
        };
        let guild = if opts.contains(&"g") { self.store.guilds.first().map(|g| g.id) } else { None };
        if let Some(id) = ids.get(n).copied() {
            self.profile_act(PA::Open(id, guild)); self.profile.anim.value = 1.0;
            for o in opts {
                if o == "menu" { self.profile.menu = true; }
                // rel<k> : force le type de relation (3 demande reçue, 4 envoyée…) pour la capture
                if let Some(k) = o.strip_prefix("rel").and_then(|k| k.parse::<u8>().ok()) {
                    if let Some(u) = self.store.users.get(&id).cloned() {
                        match self.store.relationships.iter_mut().find(|r| r.id == id) { Some(r) => r.kind = k, None => self.store.relationships.push(Relationship { id, kind: k, user: u, user_ignored: false, since: None }) }
                    }
                }
                if o == "bloquer" { self.profile.confirm_bloquer = Some(id); }
                if let Some(k) = o.strip_prefix("liste").and_then(|k| k.parse::<u8>().ok()) { self.profile.liste = Some(k); }
                if let Some(k) = o.strip_prefix("badge").and_then(|k| k.parse::<usize>().ok()) { if let Some(d) = self.profile.data.clone() { self.profile.badge_qui = Some(d.user.id); self.profile.badge_list = d.badges.iter().filter(|b| !b.icon.is_empty()).cloned().collect(); } self.profile_act(PA::Badge(k)); }
                if let Some(k) = o.strip_prefix("tab").and_then(|k| k.parse::<u8>().ok()) { self.profile.tab = k; }
            }
        }
        true
    }

    pub(crate) fn profile_active(&self) -> bool { self.profile.user.is_some() && self.profile.anim.target > 0.5 }

    pub(crate) fn profile_act(&mut self, a: PA) {
        match a {
            PA::Open(u, g) => {
                self.focus = Focus::None;
                let p = &mut self.profile;
                p.user = Some(u); p.guild = g; p.tab = 0; p.tab_sc = Scroll::default(); p.bientot = 0.0; p.menu = false; p.liste = None; p.anim.target = 1.0; p.drag = Spring::new(0.0); p.sc = Scroll::default();
                p.data = p.cache.get(&(u, g)).cloned();
                p.loading = true;
                self.cmd(Command::FetchProfile { user: u, guild: g });
                self.tiroir_reinit_pour(super::tiroir::Cle::Profil);
            }
            PA::Close => self.profile_close(),
            PA::Message(u) => self.open_dm_with(u),
            PA::AddFriend(u) | PA::Accept(u) => self.cmd(Command::AcceptFriend { user: u }),
            PA::Tab(t) => { self.profile.tab = t; self.profile.sc = Scroll::default(); }
            PA::EditMain => { self.profile_close(); self.settings_act(settings::SA::ModifierProfil); }
            // pas de page « profil par serveur » dans l'appli pour l'instant
            PA::EditServer => { let g = self.profile.guild; self.profile_close(); self.ps_ouvrir(g); }
            PA::Bloquer(u) => { self.profile.menu = false; self.profile.confirm_bloquer = Some(u); }
            PA::ConfirmerBloquer(u) => { self.profile.confirm_bloquer = None; self.bloquer(u, true); }
            PA::AnnulerBloquer => self.profile.confirm_bloquer = None,
            PA::Reveler(m) => { self.profile.reveles.insert(m); }
            PA::Soon => { self.profile.menu = false; self.profile.toast = "Bientôt"; self.profile.bientot = 2.0; }
            PA::Menu => self.profile.menu = true,
            PA::Guilde(g) => { self.profile_close(); self.act(Action::SelectGuild(g)); }
            PA::Fermer => self.profile.menu = false,
            PA::Liste(k) => { self.profile.liste = Some(k); self.profile.lsc = Scroll::default(); }
            PA::Mi(m) => self.menu_action(m),
            PA::Badge(i) => {
                // toucher un badge : écran des badges du compte + feuille du badge touché (badges.rs)
                if let Some(qui) = self.profile.badge_qui {
                    let nom = self.profile.data.as_ref().map(|d| d.user.clone()).filter(|u| u.id == qui).or_else(|| self.store.users.get(&qui).cloned()).or_else(|| self.store.me.clone().filter(|m| m.id == qui)).map(|u| u.display_name().to_string()).unwrap_or_default();
                    let liste = self.profile.badge_list.clone();
                    self.badges_ouvrir(qui, nom, liste, Some(i));
                }
            }
            PA::Tag(g) => self.ouvrir_apercu_tag(g),
            PA::Noop => {}
        }
    }
    pub(crate) fn profile_close(&mut self) { if self.profile.user.is_some() { self.profile.anim.target = 0.0; } }
    pub(crate) fn profile_back(&mut self) -> bool {
        if !self.profile_active() { return false; }
        if self.profile.confirm_bloquer.is_some() { self.profile.confirm_bloquer = None; }
        else if self.profile.menu { self.profile.menu = false; }
        else if self.profile.liste.is_some() { self.profile.liste = None; }
        else { self.profile_close(); }
        true
    }

    /// Action d'une entrée du menu « … » (commandes existantes seulement ; bloquer : « Bientôt »).
    fn menu_action(&mut self, m: MI) {
        let Some(u) = self.profile.user else { return };
        self.profile.menu = false;
        let nom = self.profile.data.as_ref().map(|d| d.user.username.clone()).or_else(|| self.store.users.get(&u).map(|x| x.username.clone())).unwrap_or_default();
        match m {
            MI::Mention => { self.composer.push_str(&format!("<@{}> ", u.0)); self.profile_close(); }
            MI::Message => self.open_dm_with(u),
            MI::Ami => match self.store.relationship(u) {
                Some(1) | Some(4) => self.cmd(Command::RemoveRelationship { user: u }),
                _ => self.cmd(Command::AcceptFriend { user: u }),
            },
            MI::Ignorer => {
                // endpoint supposé : PUT|DELETE /users/@me/relationships/{id}/ignore
                let ignore = !self.est_ignore(u);
                if ignore { self.profile.ignores.insert(u); } else { self.profile.ignores.remove(&u); }
                if let Some(r) = self.store.relationships.iter_mut().find(|r| r.id == u) { r.user_ignored = ignore; }
                self.cmd(Command::Ignore { user: u, ignore });
            }
            MI::Bloquer => if self.store.relationship(u) == Some(2) { self.bloquer(u, false) } else { self.profile.confirm_bloquer = Some(u) },
            MI::CopierNom => { self.copy_request = Some(nom); self.profile.toast = "Copié"; self.profile.bientot = 1.5; }
            MI::CopierId => { self.copy_request = Some(u.0.to_string()); self.profile.toast = "Copié"; self.profile.bientot = 1.5; }
            MI::Modifier => { self.profile_close(); self.settings_act(settings::SA::ModifierProfil); }
            MI::ProfilPrincipal => { self.profile.guild = None; self.profile_act(PA::Open(u, None)); }
        }
    }

    /// Compte ignoré (liste des relations ou ignoré pendant cette session).
    pub(crate) fn est_ignore(&self, u: Id) -> bool {
        self.profile.ignores.contains(&u) || self.store.relationships.iter().any(|r| r.id == u && r.user_ignored)
    }

    /// Bloque / débloque (PUT {type: 2} / DELETE /users/@me/relationships/{id}) ; la liste locale suit sans attendre la gateway.
    pub(crate) fn bloquer(&mut self, u: Id, bloquer: bool) {
        if bloquer {
            let user = self.profile.data.as_ref().map(|d| d.user.clone()).filter(|x| x.id == u).or_else(|| self.store.users.get(&u).cloned());
            match self.store.relationships.iter_mut().find(|r| r.id == u) {
                Some(r) => r.kind = 2,
                None => if let Some(user) = user { self.store.relationships.push(Relationship { id: u, kind: 2, user, user_ignored: false, since: None }); },
            }
        } else { self.store.relationships.retain(|r| r.id != u); }
        self.cmd(Command::Bloquer { user: u, bloquer });
    }

    /// Profil complet de mon compte sur un serveur, s'il a déjà été reçu.
    pub(crate) fn mon_profil_serveur(&self, g: Id) -> Option<UserProfile> {
        let me = self.store.me.as_ref()?.id;
        self.profile.cache.get(&(me, Some(g))).cloned()
    }
    /// Oublie un profil en cache (après une modification).
    pub(crate) fn profil_invalider(&mut self, u: Id, g: Option<Id>) { self.profile.cache.remove(&(u, g)); }

    /// Permissions de modération que j'ai sur ce serveur (propriétaire : tout ; sinon rôles du membre + @everyone).
    fn mes_permissions(&self, g: &Guild) -> u64 {
        let Some(me) = self.store.me.as_ref().map(|m| m.id) else { return 0 };
        if g.owner_id == me { return u64::MAX; }
        let mine: Vec<Id> = g.members.iter().find(|m| m.user.as_ref().map(|x| x.id) == Some(me)).map(|m| m.roles.clone()).unwrap_or_default();
        let bits = g.roles.iter().filter(|r| r.id.0 == g.id.0 || mine.contains(&r.id)).fold(0u64, |a, r| a | r.permissions.parse::<u64>().unwrap_or(0));
        if bits & (1 << 3) != 0 { u64::MAX } else { bits }
    }

    pub(crate) fn profile_loaded(&mut self, user: Id, guild: Option<Id>, p: Option<Box<UserProfile>>) {
        if let Some(p) = &p { self.ps_profil(user, guild, p); if guild.is_none() { self.settings_profile_loaded(user, p); } self.profile.cache.insert((user, guild), (**p).clone()); }
        if self.profile.user == Some(user) && self.profile.guild == guild {
            self.profile.loading = false;
            if let Some(p) = p { self.profile.data = Some(*p); }
        }
    }

    /// Glissement : la fermeture et le défilement de la feuille passent par le geste commun des tiroirs (tiroir.rs) ;
    /// ici seule la liste plein écran (serveurs ou amis en commun) défile.
    pub(crate) fn profile_drag(&mut self, dy: f32) {
        let p = &mut self.profile;
        if p.liste.is_some() { p.lsc.drag(-dy); }
    }
    /// Geste horizontal commencé dans la barre d'onglets (départ `(sx, sy)`) : fait défiler la barre. Vrai si pris en charge.
    pub(crate) fn profile_drag_x(&mut self, sx: f32, sy: f32, dx: f32) -> bool {
        let p = &mut self.profile;
        let z = p.tab_zone;
        if p.liste.is_some() || p.menu || sx < z.left || sx >= z.right || sy < z.top || sy >= z.bottom { return false; }
        p.tab_sc.dragging = true; p.tab_sc.drag(-dx); p.tab_sc.clamp();
        true
    }
    pub(crate) fn profile_release(&mut self, vel: f32) {
        let p = &mut self.profile;
        if p.liste.is_some() { p.lsc.vel = -vel; }
    }
    pub(crate) fn profile_step(&mut self, dt: f32) -> bool {
        let p = &mut self.profile;
        if p.user.is_none() {
            if p.bientot > 0.0 { p.bientot = (p.bientot - dt).max(0.0); return true; }
            return false;
        }
        let mut a = p.anim.step(dt);
        a |= p.drag.step(dt);
        a |= p.sc.step(dt);
        a |= p.lsc.step(dt);
        p.tab_sc.dragging = false;
        if p.bientot > 0.0 { p.bientot = (p.bientot - dt).max(0.0); a = true; }
        if p.anim.value == 0.0 && p.anim.target == 0.0 { p.user = None; p.data = None; }
        a
    }

    /// Feuille de profil au-dessus de tout (appelée en fin de draw_main).
    pub(crate) fn draw_profile(&mut self, c: &Canvas) {
        let Some(uid) = self.profile.user else { return };
        let v = self.profile.anim.value;
        if v <= 0.0 && self.profile.anim.target == 0.0 { return; }
        let (w, h) = (self.w, self.h);
        let user = self.profile.data.as_ref().map(|d| d.user.clone()).or_else(|| self.store.users.get(&uid).cloned());
        let Some(user) = user else { return };
        let data = self.profile.data.clone();
        let sheet_top0 = self.inset_top + SHEET_TOP;
        let sheet_h = h - sheet_top0;
        // geste commun des tiroirs : seule la feuille elle-même (pas la liste plein écran, le menu « … » ou la confirmation) le prend en charge
        let libre = self.profile.liste.is_none() && !self.profile.menu && self.profile.confirm_bloquer.is_none();
        let dim_t = super::tiroir::Dim::fixe(sheet_h);
        let st = self.tiroir_haut(super::tiroir::Cle::Profil, v, dim_t, self.profile.sc.max, if libre { None } else { Some(0.0) });
        // fond assombri proportionnel à la position : un toucher hors de la feuille la ferme
        let dim = super::tiroir::fond(v, super::tiroir::Etat { ext: 0.0, decal: self.tiroir_decal(super::tiroir::Cle::Profil) }, dim_t);
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb((dim * 150.0) as u8, 0, 0, 0));
        self.hits.clear();
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Profile(PA::Close)));
        let sheet = Rect::from_xywh(0.0, st, w, h - st + SHEET_R);
        self.hits.push((sheet, Action::Profile(PA::Noop)));
        let meta = data.as_ref().and_then(|d| d.user_profile.clone()).unwrap_or_default();
        let tc = effet::couleurs_theme(&meta);
        let bg = match tc { Some((a, b)) => effet::mixer(a, b, (BANNER_H + 20.0) / sheet_h.max(1.0)), None => self.theme.c("background-base-low") };
        // décoration d'avatar : celle du profil complet, sinon celle de l'annuaire
        let mut user = user;
        if user.avatar_decoration_data.is_none() { user.avatar_decoration_data = self.store.users.get(&uid).and_then(|u| u.avatar_decoration_data.clone()); }
        let clair = tc.map(|(a, b)| effet::fond_clair(a, b)).unwrap_or(false);
        let ancien = tc.map(|(a, b)| { let t = self.theme.teinte(effet::fond_clair(a, b)); std::mem::replace(&mut self.theme, t) });
        c.save();
        let rr = RRect::new_rect_radii(sheet, &[(SHEET_R, SHEET_R).into(), (SHEET_R, SHEET_R).into(), (0.0, 0.0).into(), (0.0, 0.0).into()]);
        c.clip_rrect(rr, None, true);
        match tc { Some((a, b)) => effet::degrade(c, Rect::from_xywh(0.0, st, w, h - st + SHEET_R), a, b), None => { c.clear(bg); } }
        let top = st - self.profile.sc.offset;

        // ---- bannière
        let gmeta = data.as_ref().and_then(|d| d.guild_member_profile.clone());
        let banner_hash = gmeta.as_ref().and_then(|g| g.banner.clone()).or(meta.banner.clone()).or(user.banner.clone());
        let accent = meta.accent_color.or(user.accent_color);
        let br = Rect::from_xywh(0.0, top, w, BANNER_H);
        let banner_img = banner_hash.and_then(|hh| { let url = format!("{}/banners/{}/{}.png?size=480", self.cfg.cdn, user.id.0, hh); self.image(&url) });
        match banner_img {
            Some(img) => ui::image_rrect(c, &img, br, 0.0),
            None => ui::fill(c, br, accent.map(ui::rgb).unwrap_or_else(|| self.theme.c("background-mod-strong"))),
        }
        // bouton « … » rond-carré sur la bannière
        let mr = Rect::from_xywh(w - 16.5 - 30.5, top + 16.0, 30.5, 30.5);
        self.profile.menu_y = mr.bottom;
        self.hits.push((mr.with_outset((6.0, 6.0)), Action::Profile(PA::Menu)));
        ui::rrect(c, mr, 10.0, Color::from_argb(150, 30, 30, 32));
        self.icons.draw(c, "MoreHorizontalIcon", mr.center_x() - 10.0, mr.center_y() - 10.0, 20.0, Color::WHITE);
        // bouton d'amitié à gauche du « … » (ami : silhouette + coche ; demande envoyée : horloge ; reçue : silhouette, accepte)
        let rel_b = self.store.relationship(user.id);
        if self.store.me.as_ref().map(|m| m.id) != Some(user.id) && !user.bot {
            let fr = Rect::from_xywh(mr.left - 8.0 - 30.5, mr.top, 30.5, 30.5);
            // non-ami (aucune relation, demande envoyée ou reçue) : aucun bouton sur la bannière, le grand bouton « Ajouter » est dans les actions
            let act = match rel_b { Some(1) => Some(PA::Soon), _ => None };
            if let Some(act) = act {
                self.hits.push((fr.with_outset((4.0, 6.0)), Action::Profile(act)));
                ui::rrect(c, fr, 10.0, Color::from_argb(150, 30, 30, 32));
                self.icons.draw(c, "UserCheckIcon", fr.center_x() - 11.0, fr.center_y() - 11.0, 22.0, Color::WHITE);
            }
        }
        let pastille = if clair { Color::from_argb(82, 255, 255, 255) } else { Color::from_argb(90, 0, 0, 0) };

        // ---- avatar (anneau de la couleur de la feuille), décoration, pastille
        let (ax, ay) = (16.0, top + BANNER_H - AV / 2.0);
        ui::circle(c, ax + AV / 2.0, ay + AV / 2.0, AV / 2.0 + 4.0, bg);
        self.avatar_deco(c, &user, ax, ay, AV, false);
        self.status_dot_sur(c, user.id, ax, ay, AV, bg);
        // statut personnalisé : bulle à droite de l'avatar (texte tel quel)
        if let Some(cs) = self.store.custom_status(user.id).cloned().filter(|a| a.state.as_deref().map(|s| !s.is_empty()).unwrap_or(false) || a.emoji.is_some()) {
            let bx = ax + AV / 2.0 + 84.0;
            let by = top + 102.0;
            let bh = 41.0;
            let mut sts = self.st(15.5, 500, "text-default"); sts.italic = true;
            let txt = cs.state.clone().unwrap_or_default();
            let emoji_w = if cs.emoji.as_ref().and_then(|e| e.id).is_some() { 24.0 } else { 0.0 };
            let tw = ui::measure(&self.text, &txt, sts).0.min((w - bx - 16.0 - 36.0 - emoji_w).max(20.0));
            let r = Rect::from_xywh(bx, by, tw + 36.0 + emoji_w, bh);
            let bc = self.theme.c("background-surface-higher");
            ui::circle(c, bx - 8.0, by + bh - 4.0, 4.5, bc);
            ui::circle(c, bx - 15.0, by + bh + 5.0, 2.8, bc);
            ui::rrect(c, r, bh / 2.0, bc);
            let mut tx = r.left + 18.0;
            if let Some((e, anim)) = cs.emoji.as_ref().and_then(|e| e.id.map(|i| (i, e.animated))) {
                self.dessiner_emoji(c, e, anim, Rect::from_xywh(tx, r.top + 10.5, 20.0, 20.0));
                tx += 24.0;
            }
            ui::label_vc(c, &self.text, &txt, tx, r.top, bh, sts, tw + 1.0);
        }

        // ---- identité : pseudo (style du serveur prioritaire), nom d'utilisateur • pronoms, tag et badges
        let nick = data.as_ref().and_then(|d| d.guild_member.as_ref()).and_then(|m| m.nick.clone());
        let styles = data.as_ref().and_then(|d| d.guild_member.as_ref()).and_then(|m| m.display_name_styles.clone()).or(user.display_name_styles.clone());
        let shown = User { global_name: nick.or(user.global_name.clone()), display_name_styles: styles, ..user.clone() };
        self.draw_display_name(c, &shown, 16.0, top + 194.0, 24.0, w - 32.0);
        let mut y = top + 221.0;
        let ust = self.st(16.0, 400, "text-strong");
        let uw = ui::label_bl(c, &self.text, &user.username, 16.0, y, ust, w - 32.0);
        let mut fin_ligne = 16.0 + uw;
        let pronouns = gmeta.as_ref().and_then(|g| g.pronouns.clone()).filter(|p| !p.is_empty()).or(meta.pronouns.clone()).filter(|p| !p.is_empty());
        if let Some(pr) = pronouns {
            let x = 16.0 + uw;
            let dw = ui::label_bl(c, &self.text, "•", x + 6.0, y, ust, 30.0) + 12.0;
            // pronoms : même style que le pseudo (les styles gras/italique viennent des caractères Unicode choisis par l'utilisateur)
            let ps = ust;
            let pw = ui::label_bl(c, &self.text, &pr, x + dw, y, ps, (w - 16.0 - x - dw).max(10.0));
            fin_ligne = x + dw + pw;
        }
        if user.a_etiquette() { self.app_tag(c, &user, 16.0 + uw + 8.0, y); }
        y += 16.0;
        let mut tag = user.primary_guild.clone().filter(|p| p.identity_enabled && p.tag.is_some());
        let badges: Vec<Badge> = data.as_ref().map(|d| d.badges.iter().filter(|b| !b.icon.is_empty()).cloned().collect()).unwrap_or_default();
        // tag de serveur : sur la ligne « pseudo • pronoms » s'il reste la place (pastille à droite), sinon sur la ligne des badges
        if let Some(t) = tag.clone().filter(|_| !user.bot) {
            let pw = self.tag_largeur(&t, w - 32.0);
            if fin_ligne + 10.0 + pw <= w - 16.0 {
                self.tag_pastille(c, &t, fin_ligne + 10.0, y - 16.0 - 19.5, w - 32.0, pastille);
                tag = None;
            }
        }
        if tag.is_some() || !badges.is_empty() {
            let rh = self.draw_pastilles(c, tag.as_ref(), &badges, uid, 16.0, y, w - 32.0, pastille);
            y += rh;
        }
        // lignes « [icônes] N serveurs en commun » / « N amis en commun » (autre que moi), cliquables
        let moi = self.store.me.as_ref().map(|m| m.id) == Some(user.id);
        if !moi {
            if let Some(d) = &data {
                let gs: Vec<Guild> = d.mutual_guilds.iter().filter_map(|m| self.store.guild(m.id).cloned()).collect();
                let ng = d.mutual_guilds.len();
                let nf = d.mutual_friends_count.map(|n| n as usize).unwrap_or(d.mutual_friends.len());
                y += 4.0;
                if ng > 0 || nf > 0 {
                    let rh = 21.0;
                    let mut x = 16.0;
                    // avatars superposés : amis en commun s'il y en a, sinon icônes des serveurs communs
                    let av = 17.0;
                    if nf > 0 && !d.mutual_friends.is_empty() { for u in d.mutual_friends.iter().take(3) { ui::circle(c, x + av / 2.0, y + rh / 2.0, av / 2.0 + 1.0, bg); self.avatar(c, u, x, y + rh / 2.0 - av / 2.0, av, false); x += av - 4.0; } }
                    else { for g in gs.iter().take(3) { ui::circle(c, x + av / 2.0, y + rh / 2.0, av / 2.0 + 1.0, bg); self.guild_icon_small(c, g, Rect::from_xywh(x, y + rh / 2.0 - av / 2.0, av, av)); x += av - 4.0; } }
                    if x > 16.0 { x += 4.0 + 6.0; }
                    let st = self.st(15.5, 500, "text-strong");
                    let mut segs: Vec<(u8, String)> = vec![];
                    if nf > 0 { segs.push((1, format!("{nf} ami{} en commun", if nf > 1 { "s" } else { "" }))); }
                    if ng > 0 { segs.push((0, format!("{ng} serveur{} en commun", if ng > 1 { "s" } else { "" }))); }
                    let sep_w = ui::measure(&self.text, "•", st).0;
                    let mut ligne = 0.0;
                    for (i, (k, lib)) in segs.iter().enumerate() {
                        let tw = ui::measure(&self.text, lib, st).0;
                        if x + tw > w - 16.0 && x > 16.0 { x = 16.0; ligne += 1.0; }
                        let yy = y + ligne * rh;
                        ui::label_vc(c, &self.text, lib, x, yy, rh, st, tw + 2.0);
                        self.hits.push((Rect::from_xywh(x - 4.0, yy, tw + 8.0, rh), Action::Profile(PA::Liste(*k))));
                        x += tw;
                        if i + 1 < segs.len() { x += 8.0; ui::label_vc(c, &self.text, "•", x, yy, rh, st, sep_w + 2.0); x += sep_w + 8.0; }
                    }
                    y += (ligne + 1.0) * rh;
                }
            }
        }
        y += 24.5;

        // compte système officiel : ni boutons ni onglets (réf.)
        let systeme = user.system;
        let me = self.store.me.as_ref().map(|m| m.id) == Some(user.id);
        if !systeme {
        // ---- boutons
        let rel = self.store.relationship(user.id);
        let primary = self.theme.c("control-primary-background-default");
        let secondary = self.theme.c("background-mod-strong");
        let fg = Color::WHITE;
        let bh = 39.2;
        // fond des boutons teinté par le thème du profil (réf. : thème clair -> presque noir, thème sombre -> éclairci)
        let teinte = match tc { Some((a, _)) => { let m = effet::mixer(a, if clair { Color::BLACK } else { Color::WHITE }, if clair { 0.72 } else { 0.38 }); Color::from_rgb(m.r(), m.g(), m.b()) } None => secondary };
        if me {
            // deux boutons gris pleine largeur (le second : « Bientôt », pas de page de profil par serveur)
            self.pill(c, Rect::from_xywh(16.0, y, w - 32.0, 39.0), "PencilIcon", "Modifier le profil principal", secondary, fg, 14.5, Some(Action::Profile(PA::EditMain)));
            y += 39.0 + 12.0;
            self.pill(c, Rect::from_xywh(16.0, y, w - 32.0, 39.0), "PencilIcon", "Modifier le profil par serveur", secondary, fg, 14.5, Some(Action::Profile(PA::EditServer)));
            y += 39.0 - bh + 12.0 - 16.0;
        } else if rel == Some(1) {
            // ami : « Message » + « Appeler » égaux, fond teinté par le thème du profil
            let bw = (w - 32.0 - 8.0) / 2.0;
            self.pill(c, Rect::from_xywh(16.0, y, bw, bh), "ChatIcon", "Message", teinte, fg, 14.0, Some(Action::Profile(PA::Message(user.id))));
            self.pill(c, Rect::from_xywh(16.0 + bw + 8.0, y, bw, bh), "PhoneCallIcon", "Appeler", teinte, fg, 14.0, Some(Action::Profile(PA::Soon)));
        } else if user.bot {
            let bw = w - 32.0 - (bh + 8.0);
            self.pill(c, Rect::from_xywh(16.0, y, bw, bh), "ChatIcon", "Envoyer un message", primary, fg, 14.0, Some(Action::Profile(PA::Message(user.id))));
            for (k, ic) in ["PhoneCallIcon"].iter().enumerate() {
                let r = Rect::from_xywh(16.0 + bw + 8.0 + k as f32 * (bh + 8.0), y, bh, bh);
                ui::rrect(c, r, 12.0, secondary);
                self.icons.draw(c, ic, r.left + 10.0, r.top + 10.0, 20.0, fg);
            }
        } else {
            // non-ami : un large bouton (Ajouter / En attente / Accepter) puis deux carrés icône seule : Message, Appeler (mesuré sur la réf. : 39 dp, écart 12 dp)
            let (ic, label, act) = match rel {
                Some(3) => ("CheckmarkLargeIcon", "Accepter", Some(Action::Profile(PA::Accept(user.id)))),
                Some(4) => ("ClockIcon", "En attente", None),
                _ => ("UserPlusIcon", "Ajouter", Some(Action::Profile(PA::AddFriend(user.id)))),
            };
            let carre = bh;
            let bw = w - 32.0 - 2.0 * (carre + 12.0);
            let pb = if act.is_some() { teinte } else { ui::alpha(teinte, 0.6) };
            self.pill(c, Rect::from_xywh(16.0, y, bw, bh), ic, label, pb, fg, 15.0, act);
            for (k, (ic, a)) in [("ChatIcon", PA::Message(user.id)), ("PhoneCallIcon", PA::Soon)].into_iter().enumerate() {
                let r = Rect::from_xywh(16.0 + bw + 12.0 + k as f32 * (carre + 12.0), y, carre, bh);
                ui::rrect(c, r, 12.0, teinte);
                self.icons.draw(c, ic, r.center_x() - 10.0, r.center_y() - 10.0, 20.0, fg);
                self.hits.push((r, Action::Profile(a)));
            }
        }
        y += bh + 16.0;
        }

        // ---- onglets : Principal, Activité + Tableau / Liste de souhaits si le profil en a (widgets / wishlist, SUPPOSÉS)
        if systeme { self.profile.tab = 0; } else {
            let ty = y - 4.0;
            let mut noms: Vec<(u8, &str)> = vec![(0, "Principal")];
            if moi || data.as_ref().map(|d| d.a_tableau()).unwrap_or(false) { noms.push((1, "Tableau")); }
            noms.push((2, "Activité"));
            if moi || data.as_ref().map(|d| d.a_souhaits()).unwrap_or(false) { noms.push((3, "Liste de souhaits")); }
            if !noms.iter().any(|(k, _)| *k == self.profile.tab) { self.profile.tab = 0; }
            self.profile.tab_zone = Rect::from_xywh(16.0, ty, w - 32.0, 44.0);
            c.save();
            c.clip_rect(Rect::from_xywh(16.0, ty, w - 32.0, 46.0), None, true);
            let mesures: Vec<f32> = noms.iter().map(|(k, nom)| ui::measure(&self.text, nom, self.st(15.0, 600, if self.profile.tab == *k { "text-strong" } else { "text-default" })).0).collect();
            if noms.len() == 2 {
                // deux onglets : même largeur (118 dp), écart 19,6 dp, centrés (mesuré sur la réf.)
                let (tw, gap) = ((w - 32.0) * 0.418, 19.6);
                let x0 = (w - 2.0 * tw - gap) / 2.0;
                self.profile.tab_sc = Scroll::default();
                for (i, (k, nom)) in noms.iter().enumerate() {
                    let actif = self.profile.tab == *k;
                    let st = self.st(15.0, 600, if actif { "text-strong" } else { "text-default" });
                    let x = x0 + i as f32 * (tw + gap);
                    ui::label_centered(c, &self.text, nom, Rect::from_xywh(x, ty, tw, 42.0), st, Some(1));
                    if actif { ui::rrect(c, Rect::from_xywh(x, ty + 41.0, tw, 2.5), 1.2, self.theme.c("text-strong")); }
                    self.hits.push((Rect::from_xywh(x, ty, tw, 44.0), Action::Profile(PA::Tab(*k))));
                }
            } else {
                // plus d'onglets : barre défilable horizontalement (geste dans la zone de la barre)
                let total = 16.0 + mesures.iter().sum::<f32>() + 24.5 * (noms.len() as f32 - 1.0) + 16.0;
                self.profile.tab_sc.max = (total - (w - 32.0)).max(0.0);
                self.profile.tab_sc.clamp();
                let mut x = 32.0 - self.profile.tab_sc.offset;
                for (i, (k, nom)) in noms.iter().enumerate() {
                    let actif = self.profile.tab == *k;
                    let st = self.st(15.0, 600, if actif { "text-strong" } else { "text-default" });
                    let tw = mesures[i];
                    ui::label_vc(c, &self.text, nom, x, ty, 42.0, st, tw + 2.0);
                    if actif { ui::rrect(c, Rect::from_xywh(x, ty + 41.0, tw, 2.5), 1.2, self.theme.c("text-strong")); }
                    self.hits.push((Rect::from_xywh((x - 8.0).max(16.0), ty, (tw + 16.0).min(w - 16.0 - (x - 8.0).max(16.0)).max(0.0), 44.0), Action::Profile(PA::Tab(*k))));
                    x += tw + 24.5;
                }
            }
            c.restore();
            ui::fill(c, Rect::from_xywh(16.0, ty + 44.0, w - 32.0, 0.6), self.theme.c("background-mod-subtle"));
            y = ty + 44.6 + 14.0;
        }
        let card_bg = self.theme.c("background-surface-high");
        let head = self.st(14.0, 700, "text-strong");
        let inner = w - 64.0;
        let bio = gmeta.as_ref().and_then(|g| g.bio.clone()).filter(|b| !b.is_empty()).or(meta.bio.clone()).or(user.bio.clone()).filter(|b| !b.trim().is_empty());
        'principal: {
            if self.profile.tab != 0 {
                // activités : présence du store ; liste de souhaits : endpoint inconnu, état vide sans requête
                let acts = if self.profile.tab == 2 { self.store.activities.get(&uid).map(|a| a.iter().filter(|a| a.kind != 4).count()).unwrap_or(0) } else { 0 };
                if acts > 0 { y = self.draw_activites(c, uid, y, card_bg); y += 4.0; break 'principal; }
                let msg = match self.profile.tab { 1 => "Bientôt", 2 => "Aucune activité à afficher", _ => "Rien ici…" };
                ui::label_centered(c, &self.text, msg, Rect::from_xywh(16.0, y + 20.0, w - 32.0, 40.0), self.st(15.0, 500, "text-muted"), Some(2));
                y += 100.0;
                break 'principal;
            }
            // ---- Bio : markdown complet, sans carte
            if let Some(b) = &bio {
                ui::label(c, &self.text, "Bio", 16.0, y, self.st(15.5, 500, "text-default"), inner);
                y += 24.0 + 8.5;
                let base = Style::new(15.5, 400, self.theme.c("text-default")).lh(25.0 / text::font_scale());
                let bw = w - 32.0;
                msgparts::emoji_reset();
                for (bi, blk) in markdown::parse(b).iter().enumerate() {
                    let key = user.id.0 ^ (bi as u64 * 7919);
                    match blk {
                        markdown::Block::Para(r) | markdown::Block::Heading(_, r) | markdown::Block::Subtext(r) => {
                            if r.iter().all(|x| x.text.trim().is_empty() && x.kind == markdown::RunKind::Text) { continue; }
                            let mut st = base;
                            if let markdown::Block::Heading(l, _) = blk { st.size = match l { 1 => 24.0, 2 => 21.0, _ => 18.0 }; st.weight = 700; st.line_height = st.size * 1.35 / text::font_scale(); }
                            if let markdown::Block::Subtext(_) = blk { st.size = 13.0; st.line_height = 18.0 / text::font_scale(); st.color = self.theme.c("text-muted"); }
                            let p = self.runs_para(r, st, bw, key); let ph = p.height();
                            p.paint(c, (16.0, y)); self.bio_emojis(c, &p, 16.0, y); y += ph;
                        }
                        markdown::Block::List { ordered, depth, runs } => {
                            let ind = 24.0 + *depth as f32 * 16.0;
                            let mut rr = vec![];
                            if let Some(n) = ordered { rr.push(markdown::Run { text: format!("{n}. "), flags: Default::default(), kind: markdown::RunKind::Text }); }
                            rr.extend(runs.iter().cloned());
                            let p = self.runs_para(&rr, base, bw - ind, key); let ph = p.height();
                            if ordered.is_none() { ui::circle(c, 16.0 + 8.0 + *depth as f32 * 16.0, y + 12.5, 3.2, self.theme.c("text-default")); }
                            p.paint(c, (16.0 + ind, y)); self.bio_emojis(c, &p, 16.0 + ind, y); y += ph;
                        }
                        markdown::Block::Quote(inner_b) => for ib in inner_b {
                            if let markdown::Block::Para(r) = ib {
                                let p = self.runs_para(r, base, bw - 14.0, key ^ 3); let ph = p.height();
                                ui::rrect(c, Rect::from_xywh(16.0, y + 2.0, 3.0, ph - 4.0), 1.5, self.theme.c("background-mod-strong"));
                                p.paint(c, (30.0, y)); self.bio_emojis(c, &p, 30.0, y); y += ph;
                            }
                        },
                        markdown::Block::Code { text: t, .. } => {
                            let mut s2 = base; s2.mono = true; s2.size = 14.0; s2.line_height = 19.0 / text::font_scale();
                            let p = text::simple(&self.text, t, s2, bw - 16.0, None, TextAlign::Left); let ph = p.height();
                            ui::rrect(c, Rect::from_xywh(16.0, y, bw, ph + 12.0), 8.0, card_bg);
                            p.paint(c, (24.0, y + 6.0)); y += ph + 16.0;
                        }
                    }
                }
                y += 16.0;
            }
        // ---- Membre depuis : sans carte ; « [logo Discord] date de création • [icône du serveur] date d'arrivée »
        // profil sans thème : dans une carte (réf. compte Discord) ; avec thème : sans carte (réf. profils colorés)
        let carte = tc.is_none();
        let (ox, y) = if carte {
            let ch = 16.0 + 30.0 + 21.0 + 16.0;
            self.carte_profil(c, Rect::from_xywh(16.0, y, w - 32.0, ch), card_bg);
            (16.0, y + 16.0)
        } else { (0.0, y) };
        ui::label(c, &self.text, "Membre depuis", 16.0 + ox, y, self.st(15.5, 500, "text-default"), inner);
        let dst = self.st(15.5, 400, "text-default");
        let sy = y + 30.0;
        self.icons.draw(c, "ClydeIcon", 16.0 + ox, sy + 2.0, 17.0, self.theme.c("icon-default"));
        let dw = ui::label_vc(c, &self.text, &short_date(user.id.timestamp_ms() as i64), 40.0 + ox, sy, 21.0, dst, inner / 2.0);
        let joined = data.as_ref().and_then(|d| d.guild_member.as_ref()).and_then(|m| time::parse_iso(&m.joined_at));
        if let (Some(j), Some(g)) = (joined, self.profile.guild.and_then(|g| self.store.guild(g).cloned())) {
            let x = 40.0 + ox + dw + 10.0;
            ui::circle(c, x, sy + 10.5, 2.0, self.theme.c("text-default"));
            self.guild_icon_small(c, &g, Rect::from_xywh(x + 10.0, sy + 2.0, 17.0, 17.0));
            ui::label_vc(c, &self.text, &short_date(j), x + 33.0, sy, 21.0, dst, (w - 16.0 - x - 33.0).max(10.0));
        }
        let mut y = sy + 21.0 + if carte { 16.0 + 24.0 } else { 24.0 };
        y = self.draw_exclusion(c, y, w);

        // ---- rôles (profil ouvert depuis un serveur)
        if let (Some(m), Some(g)) = (data.as_ref().and_then(|d| d.guild_member.clone()), self.profile.guild.and_then(|g| self.store.guild(g).cloned())) {
            let mut roles: Vec<Role> = g.roles.iter().filter(|r| m.roles.contains(&r.id)).cloned().collect();
            roles.sort_by_key(|r| -r.position);
            if !roles.is_empty() {
                let rt = y;
                let mut ry = 16.0 + 26.0;
                let mut rx = 32.0;
                let rst = self.st(13.0, 500, "text-default");
                let mut chips = vec![];
                for r in &roles {
                    let tw = ui::measure(&self.text, &r.name, rst).0;
                    let cw = tw + 32.0;
                    if rx + cw > w - 32.0 && rx > 32.0 { rx = 32.0; ry += 32.0; }
                    chips.push((Rect::from_xywh(rx, ry, cw, 26.0), r.clone()));
                    rx += cw + 6.0;
                }
                let ch = ry + 26.0 + 16.0;
                self.carte_profil(c, Rect::from_xywh(16.0, rt, w - 32.0, ch), card_bg);
                ui::label(c, &self.text, "Rôles", 32.0, rt + 16.0, head, inner);
                for (r, role) in chips {
                    let r = r.with_offset((0.0, rt));
                    ui::rrect(c, r, 8.0, self.theme.c("background-mod-normal"));
                    let col = if role.color == 0 { self.theme.c("text-muted") } else { ui::rgb(role.color) };
                    ui::circle(c, r.left + 12.0, r.center_y(), 5.0, col);
                    ui::label_vc(c, &self.text, &role.name, r.left + 22.0, r.top, 26.0, rst, r.width() - 26.0);
                }
                y = rt + ch + 12.0;
            }
        }

        // ---- actions de modérateur (moderation.rs : droits et hiérarchie)
        if !me {
            y = self.draw_carte_modo(c, y, w, card_bg, head);
            if self.profile.data.is_none() && self.profile.loading {
                ui::label_centered(c, &self.text, "Chargement…", Rect::from_xywh(16.0, y, w - 32.0, 40.0), self.st(14.0, 500, "text-muted"), Some(1));
                y += 40.0;
            }
        }
        }
        let rel_menu = self.store.relationship(user.id);
        let content_h = y + self.profile.sc.offset - st + self.inset_bottom + 16.0;
        self.profile.sc.max = (content_h - (h - sheet_top0)).max(0.0);
        // effet de profil : sur la feuille, sans zone tactile ; l'effet du profil de serveur prime
        let effet = gmeta.as_ref().and_then(|g| g.profile_effect.clone()).or(meta.profile_effect.clone());
        self.draw_effet(c, uid, effet.as_ref(), Rect::from_xywh(0.0, st, w, h - st));
        // poignée (fixe en haut de la feuille) et message « Bientôt »
        ui::rrect(c, Rect::from_xywh(w / 2.0 - 17.5, st + 7.0, 35.0, 4.0), 2.0, Color::from_argb(170, 255, 255, 255));
        c.restore();
        if let Some(t) = ancien { self.theme = t; }
        if self.profile.liste.is_some() { self.draw_liste_mutuelle(c, &data, bg); }
        if self.profile.menu { self.draw_menu_profil(c, &user, me, rel_menu); }
        if let Some(u) = self.profile.confirm_bloquer { self.draw_confirm_bloquer(c, u, &user); }
        self.draw_toast_profil(c);
    }

    /// Message éphémère en bas de l'écran (« Bientôt », « Copié » ou description d'un badge).
    pub(crate) fn draw_toast_profil(&mut self, c: &Canvas) {
        if self.profile.bientot <= 0.0 { return; }
        let (w, h) = (self.w, self.h);
        let txt = if self.profile.toast.is_empty() { self.profile.info.clone() } else { self.profile.toast.to_string() };
        let st = Style::new(14.0, 600, Color::WHITE);
        let tw = ui::measure(&self.text, &txt, st).0.min(w - 64.0);
        let bw = (tw + 32.0).max(80.0);
        let r = Rect::from_xywh((w - bw) / 2.0, h - self.inset_bottom - 64.0, bw, 32.0);
        ui::rrect(c, r, 16.0, Color::from_argb(230, 30, 31, 34));
        ui::label_centered(c, &self.text, &txt, r, st, Some(1));
    }

    /// Aperçu du tag de serveur (tagapercu.rs) depuis la pastille du profil.
    pub(crate) fn ouvrir_apercu_tag(&mut self, guild_id: Option<Id>) {
        let Some(g) = guild_id else { return };
        let u = self.profile.user.and_then(|u| self.profile.data.as_ref().map(|d| d.user.clone()).filter(|x| x.id == u).or_else(|| self.store.users.get(&u).cloned()));
        let tag = u.and_then(|u| u.primary_guild).and_then(|p| p.tag).unwrap_or_default();
        self.tag_ouvrir(g, tag);
    }

    /// Largeur de la pastille du tag de serveur (sans la dessiner).
    pub(crate) fn tag_largeur(&self, t: &PrimaryGuild, max_w: f32) -> f32 {
        let txt = t.tag.clone().unwrap_or_default();
        let st = self.st(15.0, 500, "text-strong");
        let tw = ui::measure(&self.text, &txt, st).0.min(max_w - 60.0);
        10.0 + if t.badge.is_some() { 19.0 } else { 0.0 } + tw + 10.0
    }

    /// Pastille du tag de serveur (badge + texte) dont le haut est en `y` ; renvoie sa largeur.
    pub(crate) fn tag_pastille(&mut self, c: &Canvas, t: &PrimaryGuild, x: f32, y: f32, max_w: f32, fond: Color) -> f32 {
        let (rh, rad) = (25.5, 9.0);
        let contour = Color::from_argb(50, 255, 255, 255);
        let txt = t.tag.clone().unwrap_or_default();
        let st = self.st(15.0, 500, "text-strong");
        let tw = ui::measure(&self.text, &txt, st).0.min(max_w - 60.0);
        let pw = self.tag_largeur(t, max_w);
        let r = Rect::from_xywh(x, y, pw, rh);
        ui::rrect(c, r, rad, fond);
        ui::stroke_rrect(c, Rect::from_xywh(r.left + 0.4, r.top + 0.4, r.width() - 0.8, r.height() - 0.8), rad, 0.8, contour);
        let mut tx = r.left + 10.0;
        if let Some(b) = &t.badge {
            // CDN réel : /clan-badges/<serveur>/<badge>.png (le faux backend garde son chemin)
            let url = match (self.cfg.official, t.identity_guild_id) {
                (true, Some(g)) => format!("{}/clan-badges/{}/{}.png?size=32", self.cfg.cdn, g.0, b),
                _ => format!("{}/guild-tag-badges/{}.png", self.cfg.cdn, b),
            };
            if let Some(img) = self.image(&url) { ui::image_rrect(c, &img, Rect::from_xywh(tx, r.center_y() - 9.0, 18.0, 18.0), 0.0); }
            tx += 19.0;
        }
        ui::label_vc(c, &self.text, &txt, tx, r.top, rh, st, tw + 2.0);
        self.hits.push((r, Action::Profile(PA::Tag(t.identity_guild_id))));
        pw
    }

    /// Rangée de pastilles sous « nom • pronoms » : le tag de serveur dans sa pastille, puis tous les badges
    /// dans une seule pastille commune (fond sombre translucide, fin contour clair, rayon 9, hauteur 25,5, espacement 8 — mesuré
    /// sur la référence à 3,43). Retourne la hauteur de la rangée.
    pub(crate) fn draw_pastilles(&mut self, c: &Canvas, tag: Option<&PrimaryGuild>, badges: &[Badge], qui: Id, x0: f32, y: f32, max_w: f32, fond: Color) -> f32 {
        let (rh, gap, rad) = (25.5, 8.0, 9.0);
        let contour = Color::from_argb(50, 255, 255, 255);
        let mut x = x0;
        self.profile.badge_list = badges.to_vec(); self.profile.badge_qui = Some(qui);
        if let Some(t) = tag {
            let pw = self.tag_pastille(c, t, x, y, max_w, fond);
            x += pw + gap;
        }
        // tous les badges dans UNE pastille : icônes de 17,5 côte à côte (pas 23,7), marges de 8,5 (mesuré sur la réf.)
        let (ic, pas, marge) = (17.5, 23.7, 8.5);
        let place = (x0 + max_w - x - 2.0 * marge + (pas - ic)) / pas;
        let n = (place.floor().max(0.0) as usize).min(badges.len());
        if n > 0 {
            let pw = 2.0 * marge + ic + (n as f32 - 1.0) * pas;
            let r = Rect::from_xywh(x, y, pw, rh);
            ui::rrect(c, r, rad, fond);
            ui::stroke_rrect(c, Rect::from_xywh(r.left + 0.4, r.top + 0.4, r.width() - 0.8, r.height() - 0.8), rad, 0.8, contour);
            for (i, b) in badges.iter().take(n).enumerate() {
                let ix = r.left + marge + i as f32 * pas;
                // icônes de badge : /badge-icons/<icon>.png (supposé)
                let url = format!("{}/badge-icons/{}.png", self.cfg.cdn, b.icon);
                if let Some(img) = self.image(&url) { ui::image_rrect(c, &img, Rect::from_xywh(ix, r.center_y() - ic / 2.0, ic, ic), 0.0); }
                // une zone de toucher par icône (jointives, sans trou)
                let zl = if i == 0 { r.left } else { ix - (pas - ic) / 2.0 };
                let zr = if i + 1 == n { r.right } else { ix + ic + (pas - ic) / 2.0 };
                self.hits.push((Rect::new(zl, r.top, zr, r.bottom), Action::Profile(PA::Badge(i))));
            }
        }
        rh
    }

    /// Boîte « Bloquer X ? » (texte officiel de mémoire, supposé) : Bloquer en rouge, Annuler.
    fn draw_confirm_bloquer(&mut self, c: &Canvas, u: Id, user: &User) {
        let (w, h) = (self.w, self.h);
        self.hits.clear();
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb(150, 0, 0, 0));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Profile(PA::AnnulerBloquer)));
        let nom = user.display_name().to_string();
        let cw = (w - 32.0).min(400.0);
        let corps = text::simple(&self.text, &format!("Es-tu sûr(e) de vouloir bloquer {nom} ? Cette personne ne pourra plus t'envoyer de messages privés ni t'ajouter en ami, et ses messages seront masqués dans les salons."), self.st(15.0, 400, "text-default"), cw - 48.0, Some(8), TextAlign::Center);
        let ch = 24.0 + 30.0 + 12.0 + corps.height() + 24.0 + 44.0 + 12.0 + 44.0 + 20.0;
        let r = Rect::from_xywh((w - cw) / 2.0, (h - ch) / 2.0, cw, ch);
        ui::rrect(c, r, 20.0, self.theme.c("background-surface-higher"));
        self.hits.push((r, Action::Profile(PA::Noop)));
        ui::label_centered(c, &self.text, &format!("Bloquer {nom} ?"), Rect::from_xywh(r.left + 16.0, r.top + 24.0, cw - 32.0, 30.0), self.st(19.0, 700, "text-strong"), Some(1));
        corps.paint(c, (r.left + 24.0, r.top + 24.0 + 30.0 + 12.0));
        let by = r.top + 24.0 + 30.0 + 12.0 + corps.height() + 24.0;
        let b1 = Rect::from_xywh(r.left + 20.0, by, cw - 40.0, 44.0);
        ui::rrect(c, b1, 22.0, self.theme.c("control-critical-primary-background-default"));
        ui::label_centered(c, &self.text, "Bloquer", b1, Style::new(16.0, 600, self.theme.c("control-critical-primary-text-default")), Some(1));
        self.hits.push((b1, Action::Profile(PA::ConfirmerBloquer(u))));
        let b2 = Rect::from_xywh(r.left + 20.0, by + 56.0, cw - 40.0, 44.0);
        ui::rrect(c, b2, 22.0, self.theme.c("control-secondary-background-default"));
        ui::label_centered(c, &self.text, "Annuler", b2, Style::new(16.0, 600, self.theme.c("control-secondary-text-default")), Some(1));
        self.hits.push((b2, Action::Profile(PA::AnnulerBloquer)));
    }

    /// Images des emojis personnalisés d'un paragraphe de bio, posées à (x, y).
    fn bio_emojis(&mut self, c: &Canvas, p: &Paragraph, x: f32, y: f32) {
        let mut parts = vec![];
        self.emoji_parts(p, x, y, &mut parts);
        for part in parts {
            if let msgparts::Part::Image { url, fallback, r, .. } = part {
                if let Some(u) = url.or(fallback) { if let Some(img) = self.image_visible(c, r, &u) { ui::image_rrect(c, &img, r, 0.0); } }
            }
        }
    }

    /// Onglet Activité : une carte par activité de la présence (jeu, direct, Spotify, statut perso…).
    fn draw_activites(&mut self, c: &Canvas, uid: Id, mut y: f32, card_bg: Color) -> f32 {
        let w = self.w;
        // statut personnalisé : affiché dans la bulle près de l'avatar, pas dans l'onglet Activité (comme l'officiel)
        let acts: Vec<_> = self.store.activities.get(&uid).cloned().unwrap_or_default().into_iter().filter(|a| a.kind != 4).collect();
        let head = self.st(13.0, 700, "text-muted");
        for a in acts.iter() {
            let spotify = a.kind == 2 && a.name == "Spotify";
            let titre = match a.kind { 0 => "Joue à".to_string(), 1 => "En direct".into(), 2 => if spotify { "Écoute Spotify".into() } else { format!("Écoute {}", a.name) }, 3 => "Regarde".into(), 5 => "En compétition sur".into(), _ => "Statut personnalisé".to_string() };
            let img_url = a.assets.as_ref().and_then(|s| s.large_image.clone()).and_then(|i| self.activite_image(a, &i));
            let (l1, l2, l3) = if a.kind == 4 { (a.state.clone().unwrap_or_default(), None, None) } else if spotify { (a.details.clone().unwrap_or_default(), a.state.clone(), a.assets.as_ref().and_then(|s| s.large_text.clone())) } else { (a.name.clone(), a.details.clone(), a.state.clone()) };
            let lignes = 1 + l2.is_some() as usize + l3.is_some() as usize;
            let corps_h = if a.kind == 4 { 28.0 } else { (lignes as f32 * 20.0).max(64.0) };
            let barre = spotify && a.timestamps.as_ref().map(|t| t.start.is_some() && t.end.is_some()).unwrap_or(false);
            let ch = 16.0 + 20.0 + 10.0 + corps_h + if barre { 34.0 } else { 0.0 } + 16.0;
            let r = Rect::from_xywh(16.0, y, w - 32.0, ch);
            self.carte_profil(c, r, card_bg);
            ui::label_vc(c, &self.text, &titre, r.left + 16.0, r.top + 14.0, 20.0, head, r.width() - 32.0);
            let cy = r.top + 16.0 + 20.0 + 10.0;
            let mut tx = r.left + 16.0;
            if a.kind == 4 {
                if let Some(e) = a.emoji.as_ref() {
                    if let Some(id) = e.id { if self.dessiner_emoji(c, id, e.animated, Rect::from_xywh(tx, cy + 2.0, 22.0, 22.0)) { tx += 28.0; } }
                    else if let Some(n) = e.name.as_deref() { tx += ui::label_vc(c, &self.text, n, tx, cy, 28.0, self.st(18.0, 400, "text-default"), 40.0) + 6.0; }
                }
                ui::label_vc(c, &self.text, &l1, tx, cy, 28.0, self.st(15.0, 500, "text-strong"), r.right - 16.0 - tx);
            } else {
                let ir = Rect::from_xywh(tx, cy, 64.0, 64.0);
                match img_url.and_then(|u| self.image(&u)) {
                    Some(img) => ui::image_rrect(c, &img, ir, if spotify { 8.0 } else { 12.0 }),
                    None => { ui::rrect(c, ir, 12.0, self.theme.c("background-mod-subtle")); self.icons.draw(c, if spotify { "MusicIcon" } else { "GameControllerIcon" }, ir.left + 20.0, ir.top + 20.0, 24.0, self.theme.c("icon-muted")); }
                }
                tx += 76.0;
                let mw = r.right - 16.0 - tx;
                let mut ly = cy + (64.0 - lignes as f32 * 20.0).max(0.0) / 2.0;
                ui::label_vc(c, &self.text, &l1, tx, ly, 20.0, self.st(15.0, 700, "text-strong"), mw); ly += 20.0;
                for l in [l2, l3].into_iter().flatten() { ui::label_vc(c, &self.text, &l, tx, ly, 20.0, self.st(13.5, 400, "text-default"), mw); ly += 20.0; }
            }
            if barre {
                let t = a.timestamps.clone().unwrap_or_default();
                let (d, f) = (t.start.unwrap_or(0), t.end.unwrap_or(0));
                let total = (f - d).max(1);
                let ecoule = (self.clock.now - d).clamp(0, total);
                let by = cy + corps_h + 8.0;
                let br = Rect::from_xywh(r.left + 16.0, by, r.width() - 32.0, 4.0);
                ui::rrect(c, br, 2.0, self.theme.c("background-mod-strong"));
                ui::rrect(c, Rect::from_xywh(br.left, br.top, br.width() * ecoule as f32 / total as f32, 4.0), 2.0, self.theme.c("text-strong"));
                let st = self.st(12.0, 500, "text-muted");
                ui::label(c, &self.text, &duree_ms(ecoule), br.left, by + 9.0, st, 80.0);
                let tw = ui::measure(&self.text, &duree_ms(total), st).0;
                ui::label(c, &self.text, &duree_ms(total), br.right - tw, by + 9.0, st, 80.0);
            }
            y += ch + 12.0;
        }
        y
    }

    /// URL de l'image d'une activité (prévisualisations Spotify / Twitch, proxy externe, ressources d'application).
    fn activite_image(&self, a: &Activity, i: &str) -> Option<String> {
        let url = if let Some(id) = i.strip_prefix("spotify:") { format!("https://i.scdn.co/image/{id}") }
            else if let Some(login) = i.strip_prefix("twitch:") { format!("https://static-cdn.jtvnw.net/previews-ttv/live_user_{login}-162x90.jpg") }
            else if let Some(x) = i.strip_prefix("mp:") { format!("https://media.discordapp.net/{x}") }
            else { format!("{}/app-assets/{}/{i}.png", self.cfg.cdn, a.application_id?.0) };
        self.local_url(&url)
    }

    /// Carte : fond un peu plus clair, coins arrondis et fin liseré.
    fn carte_profil(&self, c: &Canvas, r: Rect, bg: Color) {
        ui::rrect(c, r, 16.0, bg);
        let mut p = Paint::default(); p.set_anti_alias(true); p.set_style(PaintStyle::Stroke); p.set_stroke_width(1.0);
        p.set_color(Color::from_argb(34, 255, 255, 255));
        c.draw_rrect(RRect::new_rect_xy(r.with_inset((0.5, 0.5)), 15.5, 15.5), &p);
    }

    /// Menu « … » : carte flottante sous le bouton, texte seul, comme l'officiel :
    /// [Voir le profil principal (profil de serveur), Achète ce look, Copier les infos utilisateur, Applications]
    /// puis [Ignorer, Bloquer, Signaler le profil d'utilisateur]. Boutique, applications et signalement : « Bientôt ».
    fn draw_menu_profil(&mut self, c: &Canvas, user: &User, moi: bool, rel: Option<u8>) {
        let (w, h) = (self.w, self.h);
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb(110, 0, 0, 0));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Profile(PA::Fermer)));
        let mut g1: Vec<(&str, PA, bool)> = vec![];
        let mut g2: Vec<(&str, PA, bool)> = vec![];
        if self.profile.guild.is_some() { g1.push(("Voir le profil principal", PA::Mi(MI::ProfilPrincipal), false)); }
        if moi { g1.push(("Modifier le profil", PA::Mi(MI::Modifier), false)); }
        g1.push(("Achète ce look", PA::Soon, false));
        g1.push(("Copier les infos utilisateur", PA::Mi(MI::CopierNom), false));
        g1.push(("Applications", PA::Soon, false));
        if !moi {
            g2.push((if self.est_ignore(user.id) { "Ne plus ignorer" } else { "Ignorer" }, PA::Mi(MI::Ignorer), false));
            g2.push((if rel == Some(2) { "Débloquer" } else { "Bloquer" }, PA::Mi(MI::Bloquer), rel != Some(2)));
            g2.push(("Signaler le profil d'utilisateur", PA::Soon, true));
        }
        let rh = 46.0;
        let sep = if g2.is_empty() { 0.0 } else { 3.5 };
        let ch = (g1.len() + g2.len()) as f32 * rh + sep;
        let left = 35.0f32.min(w * 0.12);
        let top = (self.profile.menu_y + 18.0).min(h - self.inset_bottom - ch - 12.0).max(self.inset_top + 8.0);
        let cr = Rect::from_ltrb(left, top, w - 14.0, top + ch);
        ui::rrect(c, cr, 16.0, self.theme.c("background-surface-high"));
        let mut p = Paint::default(); p.set_anti_alias(true); p.set_style(PaintStyle::Stroke); p.set_stroke_width(1.0);
        p.set_color(Color::from_argb(30, 255, 255, 255));
        c.draw_rrect(RRect::new_rect_xy(cr.with_inset((0.5, 0.5)), 15.5, 15.5), &p);
        self.hits.push((cr, Action::Profile(PA::Noop)));
        let trait_c = Color::from_argb(22, 255, 255, 255);
        let mut y = top;
        let n1 = g1.len();
        for (i, (lib, a, rouge)) in g1.into_iter().chain(g2).enumerate() {
            if i == n1 && sep > 0.0 { ui::fill(c, Rect::from_xywh(cr.left, y, cr.width(), sep), Color::from_argb(40, 255, 255, 255)); y += sep; }
            else if i > 0 { ui::fill(c, Rect::from_xywh(cr.left, y, cr.width(), 0.9), trait_c); }
            let r = Rect::from_xywh(cr.left, y, cr.width(), rh);
            let col = if rouge { self.theme.c("text-feedback-critical") } else { self.theme.c("text-strong") };
            ui::label_vc(c, &self.text, lib, cr.left + 17.0, r.top, rh, Style::new(17.0, 500, col), cr.width() - 30.0);
            self.hits.push((r, Action::Profile(a)));
            y += rh;
        }
    }

    /// Liste plein écran des serveurs ou amis en commun (touche : ouvrir le serveur / le profil).
    fn draw_liste_mutuelle(&mut self, c: &Canvas, data: &Option<UserProfile>, bg: Color) {
        let Some(k) = self.profile.liste else { return };
        let Some(d) = data.clone() else { return };
        let (w, h) = (self.w, self.h);
        let full = Rect::from_xywh(0.0, 0.0, w, h);
        ui::fill(c, full, self.theme.c("background-base-low"));
        let _ = bg;
        self.hits.push((full, Action::Profile(PA::Noop)));
        let top = self.inset_top;
        let n = if k == 0 { d.mutual_guilds.len() } else { d.mutual_friends_count.map(|n| n as usize).unwrap_or(d.mutual_friends.len()) };
        let titre = if k == 0 { format!("Serveurs en commun — {n}") } else { format!("Amis en commun — {n}") };
        self.icons.draw(c, "ArrowLargeLeftIcon", 16.0, top + 16.0, 24.0, self.theme.c("icon-default"));
        self.hits.push((Rect::from_xywh(0.0, top, 64.0, 56.0), Action::Profile(PA::Fermer)));
        ui::label_vc(c, &self.text, &titre, 56.0, top, 56.0, self.st(18.0, 700, "text-strong"), w - 72.0);
        let (lt, rh) = (top + 56.0, 64.0);
        c.save();
        c.clip_rect(Rect::from_xywh(0.0, lt, w, h - lt), None, true);
        let nrows = if k == 0 { d.mutual_guilds.len() } else { d.mutual_friends.len() };
        self.profile.lsc.max = (nrows as f32 * rh + self.inset_bottom + 16.0 - (h - lt)).max(0.0);
        let off = self.profile.lsc.offset;
        for i in 0..nrows {
            let y = lt + i as f32 * rh - off;
            if y > h || y + rh < lt { continue; }
            let r = Rect::from_xywh(0.0, y, w, rh);
            if k == 0 {
                let m = &d.mutual_guilds[i];
                let Some(g) = self.store.guild(m.id).cloned() else { continue };
                self.guild_icon_small(c, &g, Rect::from_xywh(16.0, y + 12.0, 40.0, 40.0));
                let (ty, sub) = match m.nick.as_deref().filter(|s| !s.is_empty()) { Some(nk) => (y + 10.0, Some(nk.to_string())), None => (y, None) };
                ui::label_vc(c, &self.text, &g.name, 72.0, ty, if sub.is_some() { 26.0 } else { rh }, self.st(16.0, 600, "text-strong"), w - 120.0);
                if let Some(nk) = sub { ui::label_vc(c, &self.text, &nk, 72.0, y + 34.0, 20.0, self.st(13.0, 400, "text-muted"), w - 120.0); }
                self.hits.push((r, Action::Profile(PA::Guilde(g.id))));
            } else {
                let u = d.mutual_friends[i].clone();
                self.avatar(c, &u, 16.0, y + 12.0, 40.0, false);
                ui::label_vc(c, &self.text, u.display_name(), 72.0, y + 10.0, 26.0, self.st(16.0, 600, "text-strong"), w - 120.0);
                ui::label_vc(c, &self.text, &u.username, 72.0, y + 34.0, 20.0, self.st(13.0, 400, "text-muted"), w - 120.0);
                self.hits.push((r, Action::Profile(PA::Open(u.id, self.profile.guild))));
            }
            self.icons.draw(c, "ChevronSmallRightIcon", w - 36.0, y + rh / 2.0 - 10.0, 20.0, self.theme.c("icon-muted"));
        }
        c.restore();
    }

    /// Bouton arrondi avec icône et libellé centrés.
    fn pill(&mut self, c: &Canvas, r: Rect, icon: &str, label: &str, bg: Color, fg: Color, sz: f32, a: Option<Action>) {
        ui::rrect(c, r, 12.0, bg);
        let st = Style::new(sz, 600, fg);
        let tw = ui::measure(&self.text, label, st).0.min(r.width() - 44.0);
        let x = r.left + (r.width() - tw - 26.0) / 2.0;
        self.icons.draw(c, icon, x + 2.0, r.center_y() - 9.0, 18.0, fg);
        ui::label_vc(c, &self.text, label, x + 26.0, r.top, r.height(), st, tw + 1.0);
        if let Some(a) = a { self.hits.push((r, a)); }
    }

    pub(crate) fn guild_icon_small(&mut self, c: &Canvas, g: &Guild, r: Rect) {
        let url = g.icon.as_ref().map(|h| format!("{}/icons/{}/{}.png?size=96", self.cfg.cdn, g.id.0, h));
        match url.and_then(|u| self.image(&u)) {
            Some(i) => ui::image_rrect(c, &i, r, r.width() * 0.3),
            None => {
                ui::rrect(c, r, r.width() * 0.3, self.theme.c("background-surface-higher"));
                ui::label_centered(c, &self.text, &Self::guild_acronym(&g.name), r, Style::new(r.width() * 0.4, 600, self.theme.c("text-default")), Some(1));
            }
        }
    }
}

/// Durée « m:ss » d'une position en millisecondes (progression Spotify).
pub(crate) fn duree_ms(ms: i64) -> String { let s = ms.max(0) / 1000; format!("{}:{:02}", s / 60, s % 60) }

#[cfg(test)]
mod tests_profil2 {
    use super::*;
    #[test]
    fn duree() { assert_eq!(duree_ms(83_000), "1:23"); assert_eq!(duree_ms(-5), "0:00"); assert_eq!(duree_ms(225_900), "3:45"); }
}
