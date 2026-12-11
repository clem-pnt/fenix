//! Modale d'application (réponse de type 9 à une interaction) : INTERACTION_MODAL_CREATE → formulaire →
//! POST /interactions type 5 (MODAL_SUBMIT) {application_id, channel_id, guild_id, session_id, nonce,
//! data{id (interaction), custom_id, components[{type 1, components[{type 4, custom_id, value}]}]}}.
//! Champs : rangées d'actions (type 1) contenant des saisies de texte (type 4, style 1 court / 2 paragraphe) ;
//! le format « label » (type 18, composant imbriqué) est lu aussi. Supposé : la soumission du format label
//! garde l'ancienne enveloppe d'action row.
use super::*;
use serde_json::{json, Value};
use phx_model::SelectOption;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Champ {
    pub custom_id: String,
    pub label: String,
    pub long: bool,
    pub placeholder: String,
    pub requis: bool,
    pub min: usize,
    pub max: usize,
    pub valeur: String,
}

/// Feuille d'un menu de sélection de message (composant type 3) ; au clic, interaction type 3 avec les valeurs choisies.
/// Menus d'utilisateurs (5), rôles (6), mentionnables (7) et salons (8) : choix tirés du store, valeurs = identifiants.
#[derive(Clone, Debug)]
pub(super) struct Menu {
    /// Type du composant (3 à 8).
    pub kind: u8,
    pub ch: Id,
    pub msg: Id,
    pub custom_id: String,
    pub options: Vec<SelectOption>,
    pub min: usize,
    pub max: usize,
    pub choisis: Vec<usize>,
    pub placeholder: String,
}

impl Menu {
    /// Bascule un choix ; vrai si la sélection est prête à partir (choix unique : tout de suite).
    pub(super) fn basculer(&mut self, i: usize) -> bool {
        if self.max <= 1 {
            self.choisis = vec![i];
            return true;
        }
        match self.choisis.iter().position(|x| *x == i) {
            Some(p) => { self.choisis.remove(p); }
            None if self.choisis.len() < self.max => self.choisis.push(i),
            None => {}
        }
        false
    }
    pub(super) fn valeurs(&self) -> Vec<String> {
        self.choisis.iter().filter_map(|i| self.options.get(*i)).map(|o| o.value.clone()).collect()
    }
    pub(super) fn valide(&self) -> bool {
        self.choisis.len() >= self.min && !self.choisis.is_empty() || self.min == 0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Modale {
    pub id: Id,
    pub app_id: Id,
    pub channel: Id,
    pub guild: Option<Id>,
    pub custom_id: String,
    pub titre: String,
    pub champs: Vec<Champ>,
    pub erreur: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum MA {
    Fermer,
    Envoyer,
    Champ(usize),
    /// Bascule d'un choix du menu de sélection.
    Choix(usize),
    Valider,
}

fn id_de(v: &Value) -> Option<Id> {
    v.as_str().and_then(|s| s.parse().ok()).map(Id)
}

fn aplatir(comps: &Value, label: Option<&str>, out: &mut Vec<Champ>) {
    for c in comps.as_array().map(Vec::as_slice).unwrap_or_default() {
        match c["type"].as_u64() {
            Some(1) => aplatir(&c["components"], None, out),
            Some(18) => aplatir(&json!([c["component"].clone()]), c["label"].as_str(), out),
            Some(4) => out.push(Champ {
                custom_id: c["custom_id"].as_str().unwrap_or("").into(),
                label: label.or(c["label"].as_str()).unwrap_or("").into(),
                long: c["style"] == 2,
                placeholder: c["placeholder"].as_str().unwrap_or("").into(),
                requis: c["required"].as_bool().unwrap_or(true),
                min: c["min_length"].as_u64().unwrap_or(0) as usize,
                max: c["max_length"].as_u64().unwrap_or(4000) as usize,
                valeur: c["value"].as_str().unwrap_or("").into(),
            }),
            _ => {}
        }
    }
}

impl Modale {
    pub(super) fn depuis_json(d: &Value, guild: Option<Id>) -> Option<Modale> {
        let mut champs = Vec::new();
        aplatir(&d["components"], None, &mut champs);
        Some(Modale {
            id: id_de(&d["id"])?,
            app_id: id_de(&d["application"]["id"]).or_else(|| id_de(&d["application_id"]))?,
            channel: id_de(&d["channel_id"])?,
            guild,
            custom_id: d["custom_id"].as_str()?.into(),
            titre: d["title"].as_str().unwrap_or("").into(),
            champs,
            erreur: String::new(),
        })
    }

    /// Premier champ invalide : requis vide, trop court ou trop long.
    pub(super) fn verifier(&self) -> Result<(), String> {
        for c in &self.champs {
            let n = c.valeur.chars().count();
            let nom = if c.label.is_empty() { "Ce champ" } else { c.label.as_str() };
            if n == 0 && c.requis {
                return Err(format!("{nom} est obligatoire."));
            }
            if n > 0 && n < c.min {
                return Err(format!("{nom} : au moins {} caractères.", c.min));
            }
            if n > c.max {
                return Err(format!("{nom} : au plus {} caractères.", c.max));
            }
        }
        Ok(())
    }

    pub(super) fn corps(&self, session: &str, nonce: &str) -> Value {
        let champs: Vec<Value> = self.champs.iter().map(|c| json!({"type":4,"custom_id":c.custom_id,"value":c.valeur})).collect();
        json!({"type":5,"application_id":self.app_id,"channel_id":self.channel,"guild_id":self.guild,"session_id":session,"nonce":nonce,
            "data":{"id":self.id,"custom_id":self.custom_id,"components":champs.into_iter().map(|c| json!({"type":1,"components":[c]})).collect::<Vec<_>>()}})
    }
}

impl App {
    pub(crate) fn modale_ouverte(&self) -> bool {
        self.slash.modale.is_some()
    }

    /// Reprend une modale annoncée par la gateway.
    pub(crate) fn modale_sync(&mut self) {
        if let Some(d) = self.store.modale.take() {
            let guild = d["channel_id"].as_str().and_then(|s| s.parse().ok()).and_then(|c: u64| self.store.channel(Id(c))).and_then(|c| c.guild_id);
            if let Some(m) = Modale::depuis_json(&d, guild) {
                self.focus = if m.champs.is_empty() { Focus::None } else { Focus::Modale(0) };
                self.slash.modale = Some(m);
            }
        }
    }

    pub(crate) fn modale_texte(&mut self, i: usize) -> Option<&mut String> {
        self.slash.modale.as_mut()?.champs.get_mut(i).map(|c| &mut c.valeur)
    }

    pub(crate) fn modale_limiter(&mut self) {
        if let Focus::Modale(i) = self.focus {
            if let Some(c) = self.slash.modale.as_mut().and_then(|m| m.champs.get_mut(i)) {
                if c.valeur.chars().count() > c.max {
                    c.valeur = c.valeur.chars().take(c.max).collect();
                }
            }
        }
    }

    /// Ouvre la feuille de choix d'un menu de sélection d'un message.
    pub(crate) fn menu_ouvrir(&mut self, ch: Id, msg: Id, custom_id: String) {
        let Some(m) = self.store.messages.get(&ch).and_then(|c| c.list.iter().find(|m| m.id == msg)) else { return };
        let Some(comp) = m.components.iter().flat_map(|r| std::iter::once(r).chain(r.components.iter())).find(|c| matches!(c.kind, 3 | 5..=8) && c.custom_id.as_deref() == Some(custom_id.as_str())) else { return };
        let max = comp.max_values.unwrap_or(1).max(1) as usize;
        let options = if comp.kind == 3 { comp.options.clone() } else { self.options_selection(comp.kind, ch, &comp.channel_types) };
        let choisis = options.iter().enumerate().filter(|(_, o)| o.default).map(|(i, _)| i).take(max).collect();
        self.slash.sc = Scroll::default();
        self.slash.menu = Some(Menu {
            kind: comp.kind, ch, msg, custom_id, options, min: comp.min_values.unwrap_or(1) as usize, max, choisis,
            placeholder: comp.placeholder.clone().unwrap_or_else(|| "Fais un choix".into()),
        });
    }

    /// Choix d'un menu de type 5 à 8 d'après le store : membres connus et moi (MP : interlocuteurs), rôles (sans @everyone),
    /// salons du serveur filtrés par `channel_types`. Valeur = identifiant ; `resolved` n'est pas envoyé (supposé : renvoyé par le serveur).
    fn options_selection(&self, kind: u8, ch: Id, types: &[u8]) -> Vec<SelectOption> {
        let genre = match kind { 5 => 6, 6 => 8, 7 => 9, _ => 7 };
        let guild = self.store.channel(ch).and_then(|c| c.guild_id);
        self.suggestions_slash(guild, genre, "", types)
            .into_iter()
            .take(500)
            .map(|(nom, id)| SelectOption { label: if genre == 7 { format!("#{nom}") } else { nom }, value: id.0.to_string(), description: None, default: false })
            .collect()
    }

    fn menu_envoyer(&mut self) {
        let Some(menu) = self.slash.menu.take() else { return };
        let Some(m) = self.store.messages.get(&menu.ch).and_then(|c| c.list.iter().find(|m| m.id == menu.msg)).cloned() else { return };
        if self.store.session_id.is_empty() { return; }
        let app_id = m.application_id.or(m.webhook_id).unwrap_or(m.author.id);
        let guild = m.guild_id.or_else(|| self.store.channel(menu.ch).and_then(|c| c.guild_id));
        self.cmd(Command::Interact { guild, channel: menu.ch, message: menu.msg, message_flags: m.flags, application_id: app_id,
            session_id: self.store.session_id.clone(), component_type: menu.kind, custom_id: menu.custom_id.clone(), values: menu.valeurs() });
    }

    pub(crate) fn modale_back(&mut self) -> bool {
        if self.slash.menu.is_some() {
            self.slash.menu = None;
            return true;
        }
        if self.slash.modale.is_none() {
            return false;
        }
        self.modale_action(MA::Fermer);
        true
    }

    pub(crate) fn modale_enter(&mut self, i: usize) {
        let n = self.slash.modale.as_ref().map(|m| m.champs.len()).unwrap_or(0);
        if i + 1 < n {
            self.focus = Focus::Modale(i + 1);
        } else {
            self.modale_action(MA::Envoyer);
        }
    }

    pub(super) fn modale_action(&mut self, a: MA) {
        match a {
            MA::Choix(i) => {
                if self.slash.menu.as_mut().is_some_and(|m| m.basculer(i)) { self.menu_envoyer(); }
            }
            MA::Valider => {
                if self.slash.menu.as_ref().is_some_and(|m| m.valide()) { self.menu_envoyer(); }
            }
            MA::Fermer if self.slash.menu.is_some() => self.slash.menu = None,
            MA::Fermer => {
                self.slash.modale = None;
                if matches!(self.focus, Focus::Modale(_)) {
                    self.focus = Focus::None;
                }
            }
            MA::Champ(i) => self.focus = Focus::Modale(i),
            MA::Envoyer => {
                let Some(m) = self.slash.modale.clone() else { return };
                if let Err(e) = m.verifier() {
                    if let Some(x) = self.slash.modale.as_mut() {
                        x.erreur = e;
                    }
                    return;
                }
                if self.cfg.read_only || self.store.session_id.is_empty() {
                    if let Some(x) = self.slash.modale.as_mut() {
                        x.erreur = if self.cfg.read_only { "Mode lecture seule.".into() } else { "Connexion en cours…".into() };
                    }
                    return;
                }
                let nonce = Id::from_timestamp_ms(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(DISCORD_EPOCH_MS).max(DISCORD_EPOCH_MS), 1).0.to_string();
                let body = m.corps(&self.store.session_id, &nonce);
                self.cmd(Command::CommandeSlash { body });
                self.modale_action(MA::Fermer);
            }
        }
    }

    /// Feuille des choix d'un menu de sélection (bas d'écran).
    fn draw_menu(&mut self, c: &Canvas) {
        let Some(menu) = self.slash.menu.clone() else { return };
        let (w, h) = (self.w, self.h);
        self.hits.clear();
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb(150, 0, 0, 0));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Slash(slash::Choix::Modale(MA::Fermer))));
        let ligne = 52.0;
        let multi = menu.max > 1;
        let total = menu.options.len() as f32 * ligne;
        let liste_h = total.min((h * 0.5).max(4.0 * ligne));
        self.slash.sc.max = (total - liste_h).max(0.0);
        let sh = 64.0 + liste_h + if multi { 60.0 } else { 0.0 } + self.inset_bottom + 8.0;
        let r = Rect::from_xywh(0.0, h - sh, w, sh + 20.0);
        self.slash.zone = Some(r);
        ui::rrect_radii(c, r, [24.0, 24.0, 0.0, 0.0], Color::from_rgb(10, 10, 12));
        self.hits.push((r, Action::Slash(slash::Choix::Rien)));
        ui::label_vc(c, &self.text, &menu.placeholder, 20.0, r.top + 8.0, 48.0, self.st(16.0, 700, "text-strong"), w - 40.0);
        let accent = medias::accent(self);
        let haut = r.top + 60.0;
        let zone_liste = Rect::from_xywh(0.0, haut, w, liste_h);
        if menu.options.is_empty() {
            ui::label_vc(c, &self.text, "Aucun choix disponible", 24.0, haut, 48.0, self.st(15.0, 500, "text-muted"), w - 48.0);
        }
        c.save();
        c.clip_rect(zone_liste, None, true);
        let mut y = haut - self.slash.sc.offset;
        for (i, o) in menu.options.iter().enumerate() {
            if y + ligne < haut || y > haut + liste_h { y += ligne; continue; }
            let coche = menu.choisis.contains(&i);
            if coche { ui::rrect(c, Rect::from_xywh(10.0, y, w - 20.0, ligne - 4.0), 10.0, ui::alpha(accent, 0.16)); }
            if o.description.as_deref().is_some_and(|d| !d.is_empty()) {
                ui::label_vc(c, &self.text, &o.label, 24.0, y, 26.0, self.st(15.0, 600, "text-strong"), w - 90.0);
                ui::label_vc(c, &self.text, o.description.as_deref().unwrap_or(""), 24.0, y + 24.0, 20.0, self.st(12.5, 400, "text-muted"), w - 90.0);
            } else {
                ui::label_vc(c, &self.text, &o.label, 24.0, y, ligne - 4.0, self.st(15.0, 600, "text-strong"), w - 90.0);
            }
            if coche { ui::circle(c, w - 34.0, y + (ligne - 4.0) / 2.0, 8.0, accent); }
            else { ui::stroke_rrect(c, Rect::from_xywh(w - 42.0, y + (ligne - 4.0) / 2.0 - 8.0, 16.0, 16.0), 8.0, 1.5, self.theme.c("icon-muted")); }
            let v = Rect::new(0.0, y.max(haut), w, (y + ligne - 4.0).min(haut + liste_h));
            if v.height() > 0.0 { self.hits.push((v, Action::Slash(slash::Choix::Modale(MA::Choix(i))))); }
            y += ligne;
        }
        c.restore();
        if multi {
            let b = Rect::from_xywh(16.0, haut + liste_h + 6.0, w - 32.0, 46.0);
            ui::rrect(c, b, 12.0, if menu.valide() { self.theme.c("background-brand") } else { self.theme.c("background-mod-strong") });
            ui::label_centered(c, &self.text, "Valider", b, self.st(16.0, 700, "text-strong"), Some(1));
            self.hits.push((b, Action::Slash(slash::Choix::Modale(MA::Valider))));
        }
    }

    pub(crate) fn draw_modale(&mut self, c: &Canvas) {
        if self.slash.menu.is_some() { self.draw_menu(c); return; }
        let Some(m) = self.slash.modale.clone() else { return };
        let (w, h) = (self.w, self.h);
        self.hits.clear();
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb(150, 0, 0, 0));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Slash(slash::Choix::Rien)));
        let top = self.inset_top + 24.0;
        let panneau = Rect::from_ltrb(0.0, top, w, h);
        ui::rrect_radii(c, panneau, [24.0, 24.0, 0.0, 0.0], self.theme.c("chat-background"));
        self.hits.push((panneau, Action::Slash(slash::Choix::Rien)));
        // en-tête : fermer, titre, envoyer
        let hdr = 56.0;
        self.icons.draw(c, "XSmallIcon", 14.0, top + 16.0, 24.0, self.theme.c("icon-default"));
        self.hits.push((Rect::from_xywh(0.0, top, 56.0, hdr), Action::Slash(slash::Choix::Modale(MA::Fermer))));
        ui::label_vc(c, &self.text, &m.titre, 50.0, top, hdr, self.st(16.0, 700, "text-strong"), w - 50.0 - 96.0);
        let accent = medias::accent(self);
        let (ew, _) = ui::measure(&self.text, "Envoyer", self.st(16.0, 700, "text-link"));
        ui::label_vc(c, &self.text, "Envoyer", w - 16.0 - ew, top, hdr, self.st(16.0, 700, "text-link"), ew + 4.0);
        self.hits.push((Rect::from_xywh(w - 100.0, top, 100.0, hdr), Action::Slash(slash::Choix::Modale(MA::Envoyer))));
        ui::fill(c, Rect::from_xywh(0.0, top + hdr, w, 0.9), Color::from_argb(36, 255, 255, 255));
        let mut y = top + hdr + 16.0;
        let marge = 16.0;
        let cw = w - 2.0 * marge;
        if !m.erreur.is_empty() {
            ui::label_vc(c, &self.text, &m.erreur, marge, y, 24.0, self.st(14.0, 600, "text-feedback-critical"), cw);
            y += 32.0;
        }
        for (i, champ) in m.champs.iter().enumerate() {
            let lbl = format!("{}{}", champ.label, if champ.requis { " *" } else { "" });
            ui::label_vc(c, &self.text, &lbl, marge, y, 24.0, self.st(14.0, 700, "text-muted"), cw);
            y += 28.0;
            let bh = if champ.long { 120.0 } else { 47.0 };
            let r = Rect::from_xywh(marge, y, cw, bh);
            let actif = self.focus == Focus::Modale(i);
            ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), 12.0, if actif { 1.5 } else { 1.0 }, if actif { ui::alpha(accent, 0.85) } else { Color::from_argb(60, 255, 255, 255) });
            let vide = champ.valeur.is_empty();
            let (txt, tok) = if vide { (champ.placeholder.as_str(), "input-placeholder-text-default") } else { (champ.valeur.as_str(), "input-text-default") };
            if champ.long {
                let p = text::simple(&self.text, txt, self.st(15.0, 500, tok), cw - 28.0, Some(4), TextAlign::Left);
                p.paint(c, skia_safe::Point::new(r.left + 14.0, r.top + 13.0));
            } else {
                let tw = ui::label_vc(c, &self.text, txt, r.left + 14.0, r.top, bh, self.st(15.0, 500, tok), cw - 28.0);
                if actif && self.blink_on() {
                    let cx = if vide { 0.0 } else { tw };
                    ui::fill(c, Rect::from_xywh(r.left + 14.0 + cx.min(cw - 28.0) + 1.0, r.top + (bh - 22.0) / 2.0, 1.5, 22.0), self.theme.c("text-default"));
                }
            }
            if champ.max < 4000 {
                let n = format!("{}/{}", champ.valeur.chars().count(), champ.max);
                let (nw, _) = ui::measure(&self.text, &n, self.st(12.0, 500, "text-muted"));
                ui::label_vc(c, &self.text, &n, r.right - 12.0 - nw, r.bottom - 22.0, 20.0, self.st(12.0, 500, "text-muted"), nw + 4.0);
            }
            self.hits.push((r, Action::Slash(slash::Choix::Modale(MA::Champ(i)))));
            y += bh + 18.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d() -> Value {
        json!({"id":"50","application":{"id":"910"},"channel_id":"5","title":"Signalement","custom_id":"modal1","components":[
            {"type":1,"components":[{"type":4,"custom_id":"sujet","label":"Sujet","style":1,"required":true,"min_length":3,"max_length":10}]},
            {"type":1,"components":[{"type":4,"custom_id":"detail","label":"Détail","style":2,"required":false}]},
            {"type":18,"label":"Pseudo","component":{"type":4,"custom_id":"pseudo","style":1}}]})
    }

    #[test]
    fn lecture_validation_et_corps() {
        let mut m = Modale::depuis_json(&d(), Some(Id(7))).unwrap();
        assert_eq!((m.champs.len(), m.champs[1].long, m.champs[2].label.as_str()), (3, true, "Pseudo"));
        assert_eq!(m.verifier().unwrap_err(), "Sujet est obligatoire.");
        m.champs[0].valeur = "ab".into();
        assert!(m.verifier().unwrap_err().contains("au moins 3"));
        m.champs[0].valeur = "abcdefghijk".into();
        assert!(m.verifier().unwrap_err().contains("au plus 10"));
        m.champs[0].valeur = "abc".into();
        m.champs[2].valeur = "x".into();
        assert!(m.verifier().is_ok());
        let b = m.corps("sess", "n");
        assert_eq!((b["type"].clone(), b["data"]["id"].clone(), b["data"]["custom_id"].clone()), (json!(5), json!("50"), json!("modal1")));
        assert_eq!(b["data"]["components"][0]["components"][0], json!({"type":4,"custom_id":"sujet","value":"abc"}));
        assert_eq!((b["application_id"].clone(), b["guild_id"].clone()), (json!("910"), json!("7")));
    }

    #[test]
    fn modale_sans_identifiants_ignoree() {
        assert!(Modale::depuis_json(&json!({"title":"x"}), None).is_none());
    }
}
