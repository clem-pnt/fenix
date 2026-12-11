//! Liens Discord ouverts dans l'appli et partage vers l'appli.
//! - `open_link(url)` : invitation (`discord.gg/x`, `discord.com/invite/x`) → feuille d'aperçu (icône, nom,
//!   « X en ligne · Y membres », « Rejoindre le serveur » ou « Aller sur le serveur ») ; lien de salon ou de
//!   message (`discord.com/channels/g/c(/m)`) → ouvre le salon et saute au message.
//! - `shared(texte, fichiers)` : écran « Partager » (conversations récentes, recherche, aperçu, « Envoyer »).
use super::*;
use super::attach::Picked;
use super::friends::Touch;
use phx_core::InviteInfo;

thread_local! {
    /// Aperçus d'invitation des messages : None = demandé, en attente de la réponse.
    static INV_CACHE: std::cell::RefCell<std::collections::HashMap<String, Option<Result<InviteInfo, String>>>> = Default::default();
    static INV_REQ: std::cell::RefCell<Vec<String>> = Default::default();
}

/// Aperçu d'invitation pour la carte d'un message : lance la demande au premier appel.
pub(crate) fn invite_cache(code: &str) -> Option<Result<InviteInfo, String>> {
    INV_CACHE.with(|c| {
        let mut c = c.borrow_mut();
        match c.get(code) {
            Some(v) => v.clone(),
            None => { c.insert(code.to_string(), None); INV_REQ.with(|r| r.borrow_mut().push(code.to_string())); None }
        }
    })
}

/// Code de la première invitation (discord.gg/x, discord.com/invite/x) d'un texte.
pub(crate) fn invite_code(text: &str) -> Option<String> {
    text.split_whitespace().find_map(|w| match analyser(w) { Some(Lien::Invitation(c)) => Some(c), _ => None })
}

/// Ce que désigne un lien Discord.
#[derive(Debug, PartialEq)]
pub(crate) enum Lien { Invitation(String), Salon { guild: Option<Id>, channel: Id, message: Option<Id> } }

/// Code d'invitation d'une saisie : lien complet, `discord.gg/x`, `discord.com/invite/x` ou code seul.
pub(crate) fn code_depuis_saisie(saisie: &str) -> Option<String> {
    let t = saisie.trim();
    if t.is_empty() { return None; }
    let url = if t.contains("://") { t.to_string() }
        else if t.contains('/') { format!("https://{t}") }
        else { format!("https://discord.gg/{t}") };
    match analyser(&url) { Some(Lien::Invitation(c)) => Some(c), _ => None }
}

/// Analyse une URL (https, http ou discord://) ; None si ce n'est pas un lien Discord géré.
pub(crate) fn analyser(url: &str) -> Option<Lien> {
    let u = url.trim();
    let (scheme, rest) = u.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    let rest = rest.split(['?', '#']).next().unwrap_or("");
    let mut parts = rest.split('/').filter(|p| !p.is_empty());
    let host = parts.next()?.to_ascii_lowercase();
    let seg: Vec<&str> = parts.collect();
    let code_ok = |c: &str| !c.is_empty() && c.len() <= 64 && c.chars().all(|x| x.is_ascii_alphanumeric() || x == '-' || x == '_');
    let chemin: &[&str] = match (scheme.as_str(), host.as_str()) {
        ("discord", _) => &seg, // discord://-/channels/g/c ou discord://discord.com/invite/x
        ("http" | "https", "discord.gg") => { let c = *seg.first()?; return if code_ok(c) { Some(Lien::Invitation(c.to_string())) } else { None }; }
        ("http" | "https", "discord.com" | "www.discord.com" | "canary.discord.com" | "ptb.discord.com" | "discordapp.com" | "www.discordapp.com") => &seg,
        _ => return None,
    };
    let chemin: &[&str] = if scheme == "discord" && chemin.first().map(|p| *p != "channels" && *p != "invite").unwrap_or(false) { &chemin[1..] } else { chemin };
    match chemin {
        ["invite", c, ..] if code_ok(c) => Some(Lien::Invitation(c.to_string())),
        ["channels", g, c, rest @ ..] => {
            let channel = Id(c.parse().ok()?);
            let guild = if *g == "@me" { None } else { Some(Id(g.parse().ok()?)) };
            let message = rest.first().and_then(|m| m.parse().ok()).map(Id);
            Some(Lien::Salon { guild, channel, message })
        }
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum LA { Close, Neutral, Join, GoTo(Id), Toggle(Id), Send, FocusSearch }

struct Invitation { code: String, location: &'static str, info: Option<Result<InviteInfo, String>>, joining: bool, error: Option<String>,
    /// Échéance de l'attente (réponse ou GUILD_CREATE) ; None pendant que l'utilisateur résout un captcha.
    deadline: Option<std::time::Instant> }

/// Attente maximale d'une jonction avant de rendre la main à l'utilisateur.
const JOIN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

struct Partage { text: String, files: Vec<Picked>, keys: Vec<Option<String>>, selected: Vec<Id> }

pub(crate) struct Liens {
    inv: Option<Invitation>,
    pub(crate) inv_anim: Spring,
    /// Serveur à ouvrir dès que GUILD_CREATE l'a ajouté au store.
    pending_open: Option<Id>,
    /// Lien reçu avant la fin de la connexion.
    deferred: Option<(String, &'static str)>,
    deferred_share: Option<(String, Vec<Picked>)>,
    share: Option<Partage>,
    share_anim: Spring,
    pub share_sc: Scroll,
    pub query: String,
    pub(crate) touch: Option<Touch>,
    serial: u32,
}
impl Default for Liens {
    fn default() -> Self {
        Liens { inv: None, inv_anim: Spring::new(0.0), pending_open: None, deferred: None, deferred_share: None, share: None, share_anim: Spring::new(0.0),
            share_sc: Scroll::default(), query: String::new(), touch: None, serial: 0 }
    }
}

const HDR: f32 = 56.0;
const ROW_H: f32 = 60.0;

impl App {
    /// Lien Discord reçu (intent VIEW) ou touché dans un message. Renvoie vrai s'il est géré dans l'appli.
    pub fn open_link(&mut self, url: &str) -> bool { self.open_link_from(url, "Accept Invite Page") }

    pub(crate) fn open_link_from(&mut self, url: &str, location: &'static str) -> bool {
        let Some(l) = analyser(url) else { return false };
        if !self.store.ready { self.liens.deferred = Some((url.to_string(), location)); return true; }
        match l {
            Lien::Invitation(code) => {
                self.focus = Focus::None;
                self.liens.inv = Some(Invitation { code: code.clone(), location, info: None, joining: false, error: None, deadline: None });
                self.liens.inv_anim.target = 1.0;
                self.cmd(Command::FetchInvite { code });
            }
            Lien::Salon { guild, channel, message } => {
                if self.store.channel(channel).is_none() { return true; }
                self.liens_close_all();
                if let Some(g) = guild.filter(|g| self.store.guild(*g).is_some()) { self.sel_guild = Some(g); }
                self.tab = if guild.is_some() { Tab::Servers } else { Tab::Messages };
                match message { Some(m) => self.jump_to(channel, m), None => self.open_channel(channel) }
            }
        }
        true
    }

    fn liens_close_all(&mut self) {
        self.profile_close();
        self.ct.stack.clear();
        self.gui.sheet = None;
        self.liens.inv_anim.target = 0.0;
    }

    /// Partage reçu : texte et fichiers ; ouvre l'écran « Partager ».
    pub fn shared(&mut self, text: String, files: Vec<Picked>) {
        if !self.store.ready { self.liens.deferred_share = Some((text, files)); return; }
        let mut keys = vec![];
        for f in &files {
            if f.mime.starts_with("image/") {
                self.liens.serial += 1;
                let key = format!("partage:{}", self.liens.serial);
                self.handle_event(Event::Image { url: key.clone(), bytes: Some(f.bytes.clone()) });
                keys.push(Some(key));
            } else { keys.push(None); }
        }
        self.liens_close_all();
        self.liens.share = Some(Partage { text: text.trim().to_string(), files, keys, selected: vec![] });
        self.liens.query.clear();
        self.liens.share_sc = Scroll::default();
        self.liens.share_anim.target = 1.0;
        if self.screen != Screen::Main { self.screen = Screen::Main; }
    }

    pub(crate) fn liens_open(&self) -> bool { self.liens.inv.is_some() || self.liens.share.is_some() }

    pub(crate) fn liens_step(&mut self, dt: f32) -> bool {
        for code in INV_REQ.with(|r| std::mem::take(&mut *r.borrow_mut())) { self.cmd(Command::FetchInvite { code }); }
        let mut a = self.liens.inv_anim.step(dt);
        a |= self.liens.share_anim.step(dt);
        a |= self.liens.share_sc.step(dt);
        if self.liens.inv_anim.value == 0.0 && self.liens.inv_anim.target == 0.0 { self.liens.inv = None; }
        if self.liens.share_anim.value == 0.0 && self.liens.share_anim.target == 0.0 { self.liens.share = None; if self.focus == Focus::ShareSearch { self.focus = Focus::None; } }
        if self.store.ready { if let Some((u, loc)) = self.liens.deferred.take() { self.open_link_from(&u, loc); } }
        if self.store.ready { if let Some((t, f)) = self.liens.deferred_share.take() { self.shared(t, f); } }
        // serveur rejoint : ouvert dès que GUILD_CREATE l'a ajouté
        if let Some(g) = self.liens.pending_open {
            if self.store.guild(g).is_some() { self.liens.pending_open = None; self.liens_goto(g); }
            a = true;
        }
        a | self.liens_timeout(std::time::Instant::now())
    }
    /// Débloque le bouton si la jonction n'a pas abouti à temps ; vrai tant qu'une attente est en cours.
    pub(crate) fn liens_timeout(&mut self, now: std::time::Instant) -> bool {
        let Some(i) = self.liens.inv.as_mut().filter(|i| i.joining) else { return false };
        let Some(d) = i.deadline else { return false };
        if now < d { return true; }
        i.joining = false; i.deadline = None;
        let attente = self.liens.pending_open.take().is_some();
        i.error = Some(if attente { "Serveur rejoint, mais il n'apparaît pas encore : réessaie dans un instant." } else { "Pas de réponse de Discord, réessaie." }.into());
        false
    }
    /// Un captcha est demandé pour la jonction : l'attente est suspendue le temps que l'utilisateur le résolve.
    pub(crate) fn liens_captcha(&mut self, en_cours: bool) {
        if let Some(i) = self.liens.inv.as_mut().filter(|i| i.joining) {
            i.deadline = if en_cours { None } else { Some(std::time::Instant::now() + JOIN_TIMEOUT) };
        }
    }
    pub(crate) fn liens_settle(&mut self) {
        for s in [&mut self.liens.inv_anim, &mut self.liens.share_anim] { s.value = s.target; s.vel = 0.0; }
        if self.liens.inv_anim.target == 0.0 { self.liens.inv = None; }
        if self.liens.share_anim.target == 0.0 { self.liens.share = None; }
    }
    pub(crate) fn liens_back(&mut self) -> bool {
        if self.liens.share.is_some() && self.liens.share_anim.target > 0.5 { self.liens.share_anim.target = 0.0; return true; }
        if self.liens.inv.is_some() && self.liens.inv_anim.target > 0.5 { self.liens.inv_anim.target = 0.0; return true; }
        false
    }

    /// Serveur à ouvrir dès que GUILD_CREATE l'a ajouté (déjà présent : ouvert au prochain pas).
    pub(crate) fn liens_attendre(&mut self, g: Id) { self.liens.pending_open = Some(g); }

    /// Affiche le serveur (liste de ses salons, premier salon texte ouvert dans l'appli officielle : ici la liste).
    fn liens_goto(&mut self, g: Id) {
        self.liens.inv_anim.target = 0.0;
        self.chat_anim.target = 0.0;
        self.sel_guild = Some(g);
        self.tab = Tab::Servers;
    }

    /// Réponses réseau : aperçu et jonction.
    pub(crate) fn liens_event(&mut self, e: Event) {
        match e {
            Event::InvitePreview { code, result } => {
                INV_CACHE.with(|c| c.borrow_mut().insert(code.clone(), Some(result.clone())));
                // mises en page des messages à refaire (carte d'invitation)
                for c in self.store.messages.values_mut() { c.version += 1; }
                if let Some(i) = self.liens.inv.as_mut().filter(|i| i.code == code) { i.info = Some(result); }
            }
            Event::InviteForm { code, guild_id, name, icon, status } => {
                // serveur à formulaire : pas de GUILD_CREATE à attendre, la feuille d'invitation cède la place
                let Some(i) = self.liens.inv.as_mut().filter(|i| i.code == code) else { return };
                i.joining = false; i.deadline = None;
                self.liens.inv_anim.target = 0.0;
                let Some(g) = guild_id else { return };
                if status.as_deref() == Some("SUBMITTED") {
                    self.store.upsert_join_request(phx_model::JoinRequest { guild_id: g, status: "SUBMITTED".into(), name, icon, rejection_reason: None });
                    self.cand_attente(g);
                } else { self.cand_ouvrir_form(g, Some(code), name, icon); }
            }
            Event::InviteJoined { code, result } => {
                let Some(i) = self.liens.inv.as_mut().filter(|i| i.code == code) else { return };
                i.joining = false; i.deadline = None;
                match result {
                    Ok(g) => {
                        let g = g.or_else(|| i.info.as_ref().and_then(|r| r.as_ref().ok()).and_then(|x| x.guild_id));
                        match g {
                            Some(g) if self.store.guild(g).is_some() => self.liens_goto(g),
                            Some(g) => {
                                self.liens.pending_open = Some(g);
                                let i = self.liens.inv.as_mut().unwrap();
                                i.joining = true; i.deadline = Some(std::time::Instant::now() + JOIN_TIMEOUT);
                            }
                            None => self.liens.inv_anim.target = 0.0,
                        }
                    }
                    Err(m) => i.error = Some(m),
                }
            }
            _ => {}
        }
    }
    /// Captcha refusé ou annulé pendant une jonction.
    pub(crate) fn liens_join_failed(&mut self, msg: &str) {
        if let Some(i) = self.liens.inv.as_mut() { i.joining = false; i.deadline = None; i.error = Some(msg.into()); }
    }

    pub(crate) fn liens_act(&mut self, a: LA) {
        match a {
            LA::Neutral => {}
            LA::Close => {
                if self.liens.share.is_some() && self.liens.share_anim.target > 0.5 { self.liens.share_anim.target = 0.0; } else { self.liens.inv_anim.target = 0.0; }
            }
            LA::Join => {
                let session_id = self.store.session_id.clone();
                let Some(i) = self.liens.inv.as_mut() else { return };
                if i.joining { return; }
                i.joining = true; i.error = None; i.deadline = Some(std::time::Instant::now() + JOIN_TIMEOUT);
                let (code, location) = (i.code.clone(), i.location.to_string());
                let (guild, channel) = match i.info.as_ref().and_then(|r| r.as_ref().ok()) { Some(x) => (x.guild_id, x.channel), None => (None, None) };
                self.cmd(Command::JoinInvite { code, session_id, location, guild, channel });
            }
            LA::GoTo(g) => self.liens_goto(g),
            LA::FocusSearch => self.focus = Focus::ShareSearch,
            LA::Toggle(ch) => {
                if let Some(p) = self.liens.share.as_mut() {
                    if let Some(i) = p.selected.iter().position(|x| *x == ch) { p.selected.remove(i); } else { p.selected.push(ch); }
                }
            }
            LA::Send => self.liens_send(),
        }
    }

    /// Envoie le partage vers chaque conversation choisie (texte seul : message ; fichiers : envoi de fichiers).
    fn liens_send(&mut self) {
        let Some(p) = self.liens.share.take() else { return };
        if p.selected.is_empty() { self.liens.share = Some(p); return; }
        self.liens.share_anim.target = 0.0;
        if self.focus == Focus::ShareSearch { self.focus = Focus::None; }
        for ch in &p.selected {
            self.nonce += 1;
            let nonce = (((time::now_ms() - 1_420_070_400_000) << 22) + (self.nonce as i64 & 0x3f_ffff)).to_string();
            self.store.push_local(*ch, p.text.clone(), nonce.clone());
            if p.files.is_empty() {
                self.cmd(Command::SendMessage { channel: *ch, content: p.text.clone(), nonce, reply_to: None, sticker: None, no_ping: false });
            } else {
                let files = p.files.iter().map(|f| (f.name.clone(), f.mime.clone(), f.bytes.clone())).collect();
                self.cmd(Command::SendFiles { channel: *ch, content: p.text.clone(), nonce, files, reply_to: None, no_ping: false });
            }
        }
        // ouvre la première conversation, comme l'appli officielle
        let first = p.selected[0];
        if let Some(g) = self.store.channel(first).and_then(|c| c.guild_id) { self.sel_guild = Some(g); }
        self.open_channel(first);
        self.liens.share = Some(p);
        self.liens.share_anim.target = 0.0;
    }

    /// Entrées tactiles : feuille d'invitation ou écran de partage (défilement de la liste).
    pub(crate) fn liens_input(&mut self, i: Input) -> bool {
        if !self.liens_open() { return false; }
        let list = self.liens.share.is_some();
        match i {
            Input::Down { x, y } => { if list { self.liens.share_sc.dragging = true; self.liens.share_sc.vel = 0.0; } self.liens.touch = Some(Touch::new(x, y)); }
            Input::Move { x, y } => {
                let Some(t) = self.liens.touch.as_mut() else { return true };
                let dy = y - t.y;
                if !t.moved && ((x - t.sx).abs() > 8.0 || (y - t.sy).abs() > 8.0) { t.moved = true; }
                t.x = x; t.y = y;
                t.samples.push((y, std::time::Instant::now())); if t.samples.len() > 6 { t.samples.remove(0); }
                if t.moved && list { self.liens.share_sc.drag(-dy); }
            }
            Input::Up { x, y } => {
                let Some(t) = self.liens.touch.take() else { return true };
                self.liens.share_sc.dragging = false;
                if t.moved { if list { self.liens.share_sc.vel = -t.vel().clamp(-8000.0, 8000.0); } return true; }
                if let Some(a) = self.hits.iter().rev().find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|(_, a)| a.clone()) {
                    self.act(a);
                } else if self.focus != Focus::None { self.focus = Focus::None; }
            }
            Input::Cancel => { self.liens.touch = None; self.liens.share_sc.dragging = false; }
            Input::Wheel { dy } => { if list { let s = &mut self.liens.share_sc; s.offset = (s.offset - dy).clamp(0.0, s.max); } }
            _ => return false,
        }
        true
    }

    // ------------------------------------------------------------------ rendu

    pub(crate) fn draw_liens(&mut self, c: &Canvas) {
        if self.liens.inv.is_some() { self.draw_invitation(c); }
        if self.liens.share.is_some() { self.draw_partage(c); }
    }

    fn draw_invitation(&mut self, c: &Canvas) {
        let w = self.w;
        let p = self.liens.inv_anim.value.clamp(0.0, 1.0);
        let Some(inv) = self.liens.inv.as_ref() else { return };
        let (info, joining, error) = (inv.info.clone(), inv.joining, inv.error.clone());
        let content = 24.0 + 72.0 + 14.0 + 20.0 + 32.0 + 26.0 + 22.0 + 20.0 + if error.is_some() { 44.0 } else { 0.0 } + 48.0 + 20.0;
        let top = self.tiroir_cadre(c, super::tiroir::Cle::Invitation, p, super::tiroir::Dim::fixe(content + self.inset_bottom), 0.0, Action::Liens(LA::Close), Action::Liens(LA::Neutral), self.theme.c("background-surface-high"), 24.0);
        let mut y = top + 24.0;
        match info {
            None => {
                ui::circle(c, w / 2.0, y + 36.0, 36.0, self.theme.c("background-mod-subtle"));
                y += 72.0 + 14.0 + 20.0;
                ui::rrect(c, Rect::from_xywh(w / 2.0 - 80.0, y + 4.0, 160.0, 22.0), 8.0, self.theme.c("background-mod-subtle"));
                y += 32.0 + 26.0;
                ui::label_centered(c, &self.text, "Chargement de l'invitation…", Rect::from_xywh(16.0, y - 26.0, w - 32.0, 22.0), self.st(14.0, 500, "text-muted"), Some(1));
                y += 22.0 + 20.0;
                self.liens_button(c, Rect::from_xywh(16.0, y, w - 32.0, 48.0), "Rejoindre le serveur", false, Action::Liens(LA::Neutral));
            }
            Some(Err(e)) => {
                ui::circle(c, w / 2.0, y + 36.0, 36.0, self.theme.c("background-mod-subtle"));
                self.icons.draw(c, "XSmallIcon", w / 2.0 - 18.0, y + 18.0, 36.0, self.theme.c("icon-muted"));
                y += 72.0 + 14.0;
                ui::label_centered(c, &self.text, "Invitation invalide", Rect::from_xywh(16.0, y, w - 32.0, 26.0), self.st(20.0, 800, "text-strong"), Some(1));
                ui::label_centered(c, &self.text, &e, Rect::from_xywh(24.0, y + 30.0, w - 48.0, 44.0), self.st(14.0, 500, "text-muted"), Some(2));
                y += 20.0 + 32.0 + 26.0 + 22.0 + 20.0 - 8.0;
                self.liens_button(c, Rect::from_xywh(16.0, y, w - 32.0, 48.0), "Fermer", false, Action::Liens(LA::Close));
            }
            Some(Ok(i)) => {
                let ir = Rect::from_xywh(w / 2.0 - 36.0, y, 72.0, 72.0);
                let url = i.guild_id.zip(i.icon.as_ref()).map(|(g, h)| format!("{}/icons/{}/{}.png?size=128", self.cfg.cdn, g.0, h));
                match url.and_then(|u| self.image(&u)) {
                    Some(img) => ui::image_rrect(c, &img, ir, 24.0),
                    None => { ui::rrect(c, ir, 24.0, self.theme.c("background-surface-higher")); ui::label_centered(c, &self.text, &Self::guild_acronym(&i.name), ir, Style::new(24.0, 600, self.theme.c("text-default")), Some(1)); }
                }
                y += 72.0 + 14.0;
                ui::label_centered(c, &self.text, "Tu as été invité à rejoindre", Rect::from_xywh(16.0, y, w - 32.0, 20.0), self.st(13.0, 500, "text-muted"), Some(1));
                y += 20.0;
                ui::label_centered(c, &self.text, &i.name, Rect::from_xywh(16.0, y, w - 32.0, 32.0), self.st(22.0, 800, "text-strong"), Some(1));
                y += 32.0 + 26.0 - 20.0;
                // « X en ligne · Y membres »
                let a = format!("{} en ligne", i.online);
                let b = format!("{} membres", i.members);
                let (aw, _) = ui::measure(&self.text, &a, self.st(14.0, 500, "text-muted"));
                let (bw, _) = ui::measure(&self.text, &b, self.st(14.0, 500, "text-muted"));
                let total = 12.0 + aw + 14.0 + 12.0 + bw;
                let mut x = (w - total) / 2.0;
                ui::circle(c, x + 4.0, y + 11.0, 4.0, self.theme.c("status-online"));
                ui::label_vc(c, &self.text, &a, x + 12.0, y, 22.0, self.st(14.0, 500, "text-muted"), aw + 4.0);
                x += 12.0 + aw + 14.0;
                ui::circle(c, x + 4.0, y + 11.0, 4.0, self.theme.c("icon-status-offline"));
                ui::label_vc(c, &self.text, &b, x + 12.0, y, 22.0, self.st(14.0, 500, "text-muted"), bw + 4.0);
                y += 22.0 + 20.0;
                if let Some(e) = &error {
                    ui::label_centered(c, &self.text, e, Rect::from_xywh(24.0, y, w - 48.0, 40.0), self.st(14.0, 500, "text-feedback-critical"), Some(2));
                    y += 44.0;
                }
                let member = i.guild_id.map(|g| self.store.guild(g).is_some()).unwrap_or(false);
                match (member, i.guild_id) {
                    (true, Some(g)) => self.liens_button(c, Rect::from_xywh(16.0, y, w - 32.0, 48.0), "Aller sur le serveur", false, Action::Liens(LA::GoTo(g))),
                    _ => self.liens_button(c, Rect::from_xywh(16.0, y, w - 32.0, 48.0), if joining { "Connexion…" } else { "Rejoindre le serveur" }, joining, Action::Liens(LA::Join)),
                }
            }
        }
    }

    fn liens_button(&mut self, c: &Canvas, r: Rect, label: &str, busy: bool, a: Action) {
        let bg = if busy { self.theme.c("background-mod-strong") } else { self.theme.c("control-primary-background-default") };
        ui::rrect(c, r, 24.0, bg);
        ui::label_centered(c, &self.text, label, r, Style::new(16.0, 600, self.theme.c("control-primary-text-default")), Some(1));
        if !busy { self.hits.push((r, a)); }
    }

    /// Conversations proposées : récentes d'abord, puis MP par dernier message, puis (si recherche) salons de serveurs.
    fn partage_cibles(&self) -> Vec<(Id, String, String, Option<User>)> {
        let q = self.liens.query.trim().to_lowercase();
        let mut out: Vec<(Id, String, String, Option<User>)> = vec![];
        let titre = |ch: &Channel| -> (String, String, Option<User>) {
            match ch.kind {
                ChannelType::Dm => { let u = ch.recipients.first().cloned(); (u.as_ref().map(|u| u.display_name().to_string()).unwrap_or_default(), "Message privé".into(), u) }
                ChannelType::GroupDm => (self.channel_title(ch).0, "Groupe".into(), None),
                _ => {
                    let g = ch.guild_id.and_then(|g| self.store.guild(g)).map(|g| g.name.clone()).unwrap_or_default();
                    (format!("#{}", ch.name.clone().unwrap_or_default()), g, None)
                }
            }
        };
        let writable = |ch: &Channel| matches!(ch.kind, ChannelType::Dm | ChannelType::GroupDm | ChannelType::GuildText | ChannelType::GuildAnnouncement | ChannelType::PublicThread);
        let mut push = |out: &mut Vec<_>, ch: &Channel| {
            if !writable(ch) || out.iter().any(|o: &(Id, String, String, Option<User>)| o.0 == ch.id) { return; }
            let (t, s, u) = titre(ch);
            if !q.is_empty() && !t.to_lowercase().contains(&q) && !s.to_lowercase().contains(&q) { return; }
            out.push((ch.id, t, s, u));
        };
        for id in &self.recent { if let Some(ch) = self.store.channel(*id) { push(&mut out, ch); } }
        let mut dms: Vec<&Channel> = self.store.dms.iter().collect();
        dms.sort_by(|a, b| b.last_message_id.cmp(&a.last_message_id));
        for ch in dms { push(&mut out, ch); }
        if !q.is_empty() {
            for g in &self.store.guilds { for ch in &g.channels { push(&mut out, ch); } }
        }
        out
    }

    fn draw_partage(&mut self, c: &Canvas) {
        let (w, h) = (self.w, self.h);
        let v = self.liens.share_anim.value.clamp(0.0, 1.0);
        let Some(share) = self.liens.share.as_ref() else { return };
        let (text, keys, files_n, selected) = (share.text.clone(), share.keys.clone(), share.files.len(), share.selected.clone());
        let names: Vec<String> = share.files.iter().map(|f| f.name.clone()).collect();
        self.hits.clear();
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb((v * 90.0) as u8, 0, 0, 0));
        c.save();
        c.translate((0.0, h * (1.0 - v)));
        let top = self.inset_top;
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), self.theme.c("background-base-lower"));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Liens(LA::Neutral)));
        // en-tête
        self.icons.draw(c, "XSmallIcon", 16.0, top + 16.0, 24.0, self.theme.c("icon-default"));
        self.hits.push((Rect::from_xywh(0.0, top, 56.0, HDR), Action::Liens(LA::Close)));
        ui::label_vc(c, &self.text, "Partager", 56.0, top, HDR, self.st(18.0, 800, "mobile-text-heading-primary"), w - 72.0);
        ui::fill(c, Rect::from_xywh(0.0, top + HDR - 0.9, w, 0.9), self.theme.c("background-mod-subtle"));
        let bottom_bar = 72.0 + self.inset_bottom.max(if self.keyboard > 0.0 { 0.0 } else { self.inset_bottom });
        let bottom = if self.keyboard > 0.0 { h - self.keyboard } else { h };
        // aperçu : texte et/ou miniatures
        let mut y = top + HDR + 12.0;
        if !text.is_empty() {
            let st = self.st(15.0, 400, "text-default");
            let p = text::simple(&self.text, &text, st, w - 64.0, Some(3), TextAlign::Left);
            let ph = p.height().min(80.0) + 20.0;
            ui::rrect(c, Rect::from_xywh(16.0, y, w - 32.0, ph), 14.0, self.theme.c("background-surface-high"));
            p.paint(c, (28.0, y + 10.0));
            y += ph + 10.0;
        }
        if files_n > 0 {
            let n = files_n.min(5);
            let s = 64.0;
            for i in 0..n {
                let r = Rect::from_xywh(16.0 + i as f32 * (s + 8.0), y, s, s);
                match keys[i].clone().and_then(|k| self.image(&k)) {
                    Some(img) => ui::image_rrect(c, &img, r, 10.0),
                    None => {
                        ui::rrect(c, r, 10.0, self.theme.c("background-surface-high"));
                        self.icons.draw(c, "PaperIcon", r.left + s / 2.0 - 12.0, r.top + 14.0, 24.0, self.theme.c("icon-muted"));
                        ui::label_centered(c, &self.text, &names[i], Rect::from_xywh(r.left + 2.0, r.top + 40.0, s - 4.0, 20.0), self.st(10.0, 500, "text-muted"), Some(1));
                    }
                }
            }
            if files_n > n { ui::label_vc(c, &self.text, &format!("+{}", files_n - n), 16.0 + n as f32 * (s + 8.0), y, s, self.st(16.0, 700, "text-muted"), 60.0); }
            y += s + 10.0;
        }
        // champ de recherche
        let fr = Rect::from_xywh(16.0, y, w - 32.0, 44.0);
        ui::rrect(c, fr, 22.0, self.theme.c("background-mod-subtle"));
        self.icons.draw(c, "MagnifyingGlassIcon", fr.left + 14.0, fr.top + 12.0, 20.0, self.theme.c("icon-muted"));
        if self.liens.query.is_empty() {
            ui::label_vc(c, &self.text, "Rechercher des conversations", fr.left + 44.0, fr.top, 44.0, self.st(16.0, 400, "text-muted"), fr.width() - 60.0);
        } else {
            let tw = ui::label_vc(c, &self.text, &self.liens.query, fr.left + 44.0, fr.top, 44.0, self.st(16.0, 400, "text-default"), fr.width() - 60.0);
            if self.focus == Focus::ShareSearch && self.blink_on() { ui::fill(c, Rect::from_xywh(fr.left + 44.0 + tw + 1.0, fr.top + 11.0, 1.5, 22.0), self.theme.c("text-default")); }
        }
        if self.liens.query.is_empty() && self.focus == Focus::ShareSearch && self.blink_on() { ui::fill(c, Rect::from_xywh(fr.left + 44.0, fr.top + 11.0, 1.5, 22.0), self.theme.c("text-default")); }
        self.hits.push((fr, Action::Liens(LA::FocusSearch)));
        y += 44.0 + 8.0;
        // liste
        let list_top = y;
        let list_bottom = bottom - bottom_bar;
        let cibles = self.partage_cibles();
        self.liens.share_sc.max = (cibles.len() as f32 * ROW_H + 8.0 - (list_bottom - list_top)).max(0.0);
        c.save();
        c.clip_rect(Rect::from_ltrb(0.0, list_top, w, list_bottom), None, true);
        let mut ry = list_top + 4.0 - self.liens.share_sc.offset;
        for (id, titre, sous, user) in cibles {
            if ry + ROW_H >= list_top && ry <= list_bottom {
                match user {
                    Some(u) => self.avatar(c, &u, 16.0, ry + 10.0, 40.0, false),
                    None => {
                        ui::circle(c, 36.0, ry + 30.0, 20.0, self.theme.c("background-mod-strong"));
                        let ic = if sous == "Groupe" { "GroupIcon" } else { "TextIcon" };
                        self.icons.draw(c, ic, 24.0, ry + 18.0, 24.0, self.theme.c("icon-default"));
                    }
                }
                ui::label_vc(c, &self.text, &titre, 68.0, ry + 6.0, 26.0, self.st(16.0, 600, "text-strong"), w - 68.0 - 64.0);
                ui::label_vc(c, &self.text, &sous, 68.0, ry + 30.0, 22.0, self.st(13.0, 400, "text-muted"), w - 68.0 - 64.0);
                let on = selected.contains(&id);
                let (cx, cy) = (w - 36.0, ry + ROW_H / 2.0);
                if on {
                    ui::circle(c, cx, cy, 12.0, self.theme.c("background-brand"));
                    self.icons.draw(c, "CheckmarkSmallIcon", cx - 9.0, cy - 9.0, 18.0, Color::WHITE);
                } else { ui::circle(c, cx, cy, 12.0, self.theme.c("icon-muted")); ui::circle(c, cx, cy, 10.5, self.theme.c("background-base-lower")); }
                self.hits.push((Rect::from_xywh(0.0, ry.max(list_top), w, ROW_H), Action::Liens(LA::Toggle(id))));
            }
            ry += ROW_H;
        }
        c.restore();
        // barre d'envoi
        let bar = Rect::from_ltrb(0.0, list_bottom, w, bottom);
        ui::fill(c, bar, self.theme.c("background-base-lowest"));
        ui::fill(c, Rect::from_xywh(0.0, list_bottom, w, 0.9), self.theme.c("background-mod-subtle"));
        let n = selected.len();
        let label = if n == 0 { "Envoyer".to_string() } else { format!("Envoyer ({n})") };
        let br = Rect::from_xywh(16.0, list_bottom + 12.0, w - 32.0, 48.0);
        let enabled = n > 0;
        ui::rrect(c, br, 24.0, self.theme.c(if enabled { "control-primary-background-default" } else { "background-mod-strong" }));
        ui::label_centered(c, &self.text, &label, br, Style::new(16.0, 600, self.theme.c(if enabled { "control-primary-text-default" } else { "text-muted" })), Some(1));
        if enabled { self.hits.push((br, Action::Liens(LA::Send))); }
        c.restore();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app_invitation() -> App {
        let mut a = App::new(phx_core::Config::local("x"), "midnight");
        a.liens.inv = Some(Invitation { code: "abc".into(), location: "Accept Invite Page", info: None, joining: true, error: None, deadline: None });
        a
    }
    #[test]
    fn saisie_d_invitation() {
        for s in ["hTKzmak", "discord.gg/hTKzmak", "https://discord.gg/hTKzmak", " https://discord.com/invite/hTKzmak "] {
            assert_eq!(code_depuis_saisie(s).as_deref(), Some("hTKzmak"), "{s}");
        }
        assert_eq!(code_depuis_saisie(""), None);
        assert_eq!(code_depuis_saisie("pas un lien !"), None);
        assert_eq!(code_depuis_saisie("https://exemple.fr/x"), None);
    }
    #[test]
    fn jonction_delai_et_captcha() {
        let mut a = app_invitation();
        let t0 = std::time::Instant::now();
        // captcha en cours : pas d'échéance, le bouton reste occupé
        a.liens_captcha(true);
        assert!(!a.liens_timeout(t0 + std::time::Duration::from_secs(300)));
        assert!(a.liens.inv.as_ref().unwrap().joining);
        // captcha résolu : nouvelle échéance, puis déblocage avec message
        a.liens_captcha(false);
        assert!(a.liens_timeout(t0));
        assert!(!a.liens_timeout(t0 + JOIN_TIMEOUT + std::time::Duration::from_secs(2)));
        let i = a.liens.inv.as_ref().unwrap();
        assert!(!i.joining && i.error.is_some());
    }
    #[test]
    fn jonction_reussie_attend_guild_create() {
        let mut a = app_invitation();
        a.liens_event(Event::InviteJoined { code: "abc".into(), result: Ok(Some(Id(30))) });
        assert_eq!(a.liens.pending_open, Some(Id(30)));
        assert!(a.liens.inv.as_ref().unwrap().joining);
        a.store.apply(Event::Dispatch { t: "GUILD_CREATE".into(), d: serde_json::json!({ "id": "30", "name": "N", "channels": [] }) });
        a.liens_step(0.0);
        assert_eq!(a.sel_guild, Some(Id(30)));
        assert!(a.liens.pending_open.is_none());
    }
    #[test]
    fn jonction_erreur_remet_le_bouton() {
        let mut a = app_invitation();
        a.liens_event(Event::InviteJoined { code: "abc".into(), result: Err("Refusé".into()) });
        let i = a.liens.inv.as_ref().unwrap();
        assert!(!i.joining && i.error.as_deref() == Some("Refusé"));
    }
    #[test]
    fn liens() {
        assert_eq!(analyser("https://discord.gg/abc-DEF_1?x=1"), Some(Lien::Invitation("abc-DEF_1".into())));
        assert_eq!(analyser("https://discord.com/invite/test"), Some(Lien::Invitation("test".into())));
        assert_eq!(analyser("https://discord.com/channels/1/2/3"), Some(Lien::Salon { guild: Some(Id(1)), channel: Id(2), message: Some(Id(3)) }));
        assert_eq!(analyser("https://discord.com/channels/@me/2"), Some(Lien::Salon { guild: None, channel: Id(2), message: None }));
        assert_eq!(analyser("discord://-/channels/1/2"), Some(Lien::Salon { guild: Some(Id(1)), channel: Id(2), message: None }));
        assert_eq!(analyser("https://discord.com/blog"), None);
        assert_eq!(analyser("https://exemple.fr/invite/x"), None);
        assert_eq!(analyser("https://discord.gg/"), None);
    }
}
