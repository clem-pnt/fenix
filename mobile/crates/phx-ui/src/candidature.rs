//! Serveurs à candidature (formulaire d'adhésion), comme l'appli mobile officielle :
//! - feuille plein écran « Réponds à quelques questions pour rejoindre <serveur> » (règles à accepter, texte court,
//!   paragraphe, choix multiple ; « Terminer » estompé tant qu'une réponse obligatoire manque) ;
//! - boîte « Ta candidature est en attente ! » (« Compris », « Retirer la candidature ») et boîte de refus ;
//! - le serveur en attente vit dans le rail (pastille horloge, groupe sablier) : `Store.join_requests`.
//! Formats (docs.discord.food, SUPPOSÉ) : GET /guilds/{id}/member-verification, PUT/DELETE /guilds/{id}/requests/@me.
//! Le même formulaire sert au serveur qui n'a qu'un écran de règles (membre `pending`).
use super::*;
use super::friends::Touch;
use phx_core::Verification;
use serde_json::json;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Rep { Texte(String), Case(bool), Choix(Option<usize>) }

struct Form {
    guild: Id,
    code: Option<String>,
    nom: String,
    icon: Option<String>,
    banner: Option<String>,
    data: Option<Result<Verification, String>>,
    reps: Vec<Rep>,
    busy: bool,
    erreur: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Boite { Attente(Id), Refus(String) }

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum CD {
    Neutral, Close, Case(usize), Choix(usize, usize), Focus(usize), Envoyer, Reessayer,
    /// Ouvre la boîte « en attente » d'un serveur du rail.
    Attente(Id), Compris, Retirer(Id),
}

pub(crate) struct Cand {
    form: Option<Form>,
    anim: Spring,
    sc: Scroll,
    touch: Option<Touch>,
    champ: usize,
    boite: Option<Boite>,
    boite_anim: Spring,
    boite_busy: bool,
    boite_erreur: Option<String>,
    /// Serveurs dont le nom a déjà été demandé (candidature venue du READY sans nom).
    nommes: std::collections::HashSet<Id>,
    /// Serveurs dont le refus a déjà été annoncé (gardé dans les préférences du cache).
    pub(crate) refus_vus: std::collections::HashSet<Id>,
}
impl Default for Cand {
    fn default() -> Self {
        Cand { form: None, anim: Spring::new(0.0), sc: Scroll::default(), touch: None, champ: 0, boite: None, boite_anim: Spring::new(0.0), boite_busy: false, boite_erreur: None, nommes: Default::default(), refus_vus: Default::default() }
    }
}

const TEXTE_MAX: usize = 1000;
const TEXTE_DEFAUT: &str = "L'administrateur du serveur te répondra rapidement après l'envoi de ta candidature.";

/// Réponses vierges d'un formulaire.
fn reps_vierges(v: &Verification) -> Vec<Rep> {
    v.fields.iter().map(|f| match f.kind.as_str() { "TERMS" => Rep::Case(false), "MULTIPLE_CHOICE" => Rep::Choix(None), _ => Rep::Texte(String::new()) }).collect()
}
/// Vrai si le champ doit être rempli (les règles sont toujours à accepter).
fn obligatoire(f: &phx_core::VerifField) -> bool { f.required || f.kind == "TERMS" }
fn rempli(r: &Rep) -> bool { match r { Rep::Texte(t) => !t.trim().is_empty(), Rep::Case(b) => *b, Rep::Choix(c) => c.is_some() } }
/// Toutes les réponses obligatoires sont données.
pub(crate) fn complet(v: &Verification, reps: &[Rep]) -> bool { v.fields.iter().zip(reps).all(|(f, r)| !obligatoire(f) || rempli(r)) }
/// Champs à renvoyer : objet d'origine + `response` (TERMS : true, texte : chaîne, choix : index ; supposé). Réponse vide : omise.
pub(crate) fn champs_reponse(v: &Verification, reps: &[Rep]) -> Vec<serde_json::Value> {
    v.fields.iter().zip(reps).map(|(f, r)| {
        let mut o = f.raw.clone();
        if let Some(m) = o.as_object_mut() {
            match r {
                Rep::Texte(t) if !t.trim().is_empty() => { m.insert("response".into(), json!(t.trim())); }
                Rep::Case(true) => { m.insert("response".into(), json!(true)); }
                Rep::Choix(Some(i)) => { m.insert("response".into(), json!(i)); }
                _ => {}
            }
        }
        o
    }).collect()
}
/// Formulaire sans question : seulement des règles à accepter (vérification de membre sans candidature).
pub(crate) fn regles_seules(v: &Verification) -> bool { v.fields.iter().all(|f| f.kind == "TERMS") }

impl App {
    pub(crate) fn cand_open(&self) -> bool { self.cand.form.is_some() || self.cand.boite.is_some() }
    pub(crate) fn cand_form_open(&self) -> bool { self.cand.form.is_some() }

    /// Ouvre le formulaire d'un serveur (réponse de l'invitation) et le charge.
    pub(crate) fn cand_ouvrir_form(&mut self, guild: Id, code: Option<String>, nom: String, icon: Option<String>) {
        let banner = code.as_deref().and_then(|c| super::links::invite_cache(c)).and_then(|r| r.ok()).and_then(|i| i.banner);
        self.cand.form = Some(Form { guild, code: code.clone(), nom, icon, banner, data: None, reps: vec![], busy: false, erreur: None });
        self.cand.sc = Scroll::default();
        self.cand.anim.target = 1.0;
        self.focus = Focus::None;
        self.cmd(Command::FetchVerification { guild, code, with_guild: false });
    }
    pub(crate) fn cand_attente(&mut self, g: Id) { self.cand_ouvrir_boite(Boite::Attente(g)); }
    fn cand_ouvrir_boite(&mut self, b: Boite) {
        self.cand.boite = Some(b); self.cand.boite_anim.target = 1.0; self.cand.boite_busy = false; self.cand.boite_erreur = None;
    }
    fn cand_fermer_form(&mut self) { self.cand.anim.target = 0.0; if self.focus == Focus::CandChamp { self.focus = Focus::None; } }

    pub(crate) fn cand_step(&mut self, dt: f32) -> bool {
        let mut a = self.cand.anim.step(dt);
        a |= self.cand.sc.step(dt);
        a |= self.cand.boite_anim.step(dt);
        if self.cand.anim.value == 0.0 && self.cand.anim.target == 0.0 { self.cand.form = None; }
        if self.cand.boite_anim.value == 0.0 && self.cand.boite_anim.target == 0.0 { self.cand.boite = None; }
        // candidature refusée : annonce
        // candidature refusée : annoncée une seule fois par serveur, même si le refus est arrivé appli fermée
        let mut a_annoncer = None;
        for (g, n) in std::mem::take(&mut self.store.join_rejected) {
            if self.cand.refus_vus.insert(g) && a_annoncer.is_none() { a_annoncer = Some(n); }
        }
        if let Some(n) = a_annoncer { self.cand_ouvrir_boite(Boite::Refus(n)); }
        // candidature du READY sans nom de serveur : on le demande une fois
        let sans_nom: Vec<Id> = self.store.join_requests.iter().filter(|j| j.name.is_empty() && !self.cand.nommes.contains(&j.guild_id)).map(|j| j.guild_id).collect();
        for g in sans_nom { self.cand.nommes.insert(g); self.cmd(Command::FetchVerification { guild: g, code: None, with_guild: true }); }
        a
    }
    pub(crate) fn cand_settle(&mut self) {
        for s in [&mut self.cand.anim, &mut self.cand.boite_anim] { s.value = s.target; s.vel = 0.0; }
        if self.cand.anim.target == 0.0 { self.cand.form = None; }
        if self.cand.boite_anim.target == 0.0 { self.cand.boite = None; }
    }
    pub(crate) fn cand_back(&mut self) -> bool {
        if self.cand.boite.is_some() && self.cand.boite_anim.target > 0.5 { self.cand.boite_anim.target = 0.0; return true; }
        if self.cand.form.is_some() && self.cand.anim.target > 0.5 { self.cand_fermer_form(); return true; }
        false
    }
    pub(crate) fn cand_limiter(&mut self) {
        let Some(Form { reps, .. }) = self.cand.form.as_mut() else { return };
        if let Some(Rep::Texte(t)) = reps.get_mut(self.cand.champ) { if let Some((fin, _)) = t.char_indices().nth(TEXTE_MAX) { t.truncate(fin); } }
    }
    pub(crate) fn cand_texte(&self) -> Option<String> {
        match self.cand.form.as_ref()?.reps.get(self.cand.champ)? { Rep::Texte(t) => Some(t.clone()), _ => None }
    }
    pub(crate) fn cand_texte_mut(&mut self) -> Option<&mut String> {
        match self.cand.form.as_mut()?.reps.get_mut(self.cand.champ)? { Rep::Texte(t) => Some(t), _ => None }
    }
    pub(crate) fn cand_enter(&mut self) {
        let para = self.cand.form.as_ref().and_then(|f| f.data.as_ref()).and_then(|d| d.as_ref().ok()).and_then(|v| v.fields.get(self.cand.champ)).map(|f| f.kind == "PARAGRAPH").unwrap_or(false);
        if para { self.text_input("\n"); } else { self.focus = Focus::None; }
    }

    /// Réponses réseau : formulaire, envoi, retrait.
    pub(crate) fn cand_event(&mut self, e: Event) {
        match e {
            Event::Verification { guild, result } => {
                // nom et icône du serveur (with_guild) pour le rail
                if let Ok(v) = &result {
                    if let Some(j) = self.store.join_requests.iter().find(|j| j.guild_id == guild && j.name.is_empty()).cloned() {
                        self.store.upsert_join_request(JoinRequest { name: v.name.clone().unwrap_or_default(), icon: v.icon.clone(), ..j });
                    }
                }
                let Some(f) = self.cand.form.as_mut().filter(|f| f.guild == guild && f.data.is_none()) else { return };
                if let Ok(v) = &result {
                    f.reps = reps_vierges(v);
                    if f.nom.is_empty() { f.nom = v.name.clone().unwrap_or_default(); }
                }
                f.data = Some(result);
            }
            Event::JoinRequestSent { guild, result } => {
                let Some(f) = self.cand.form.as_mut().filter(|f| f.guild == guild) else { return };
                f.busy = false;
                match result {
                    Ok(statut) => {
                        let (nom, icon) = (f.nom.clone(), f.icon.clone());
                        self.cand_fermer_form();
                        if statut == "APPROVED" || self.store.guild(guild).is_some() {
                            // règles seules ou candidature acceptée : le serveur est (ou sera) dans la liste
                            self.liens_attendre(guild);
                        } else {
                            self.store.upsert_join_request(JoinRequest { guild_id: guild, status: "SUBMITTED".into(), name: nom, icon, rejection_reason: None });
                            self.cand_ouvrir_boite(Boite::Attente(guild));
                        }
                    }
                    Err(m) => f.erreur = Some(m),
                }
            }
            Event::JoinRequestWithdrawn { guild, result } => {
                if self.cand.boite != Some(Boite::Attente(guild)) { return; }
                self.cand.boite_busy = false;
                match result {
                    Ok(()) => { self.store.join_requests.retain(|j| j.guild_id != guild); self.store.version += 1; self.cand.boite_anim.target = 0.0; }
                    Err(m) => self.cand.boite_erreur = Some(m),
                }
            }
            _ => {}
        }
    }

    pub(crate) fn cand_act(&mut self, a: CD) {
        match a {
            CD::Neutral => {}
            CD::Close => self.cand_fermer_form(),
            CD::Compris => self.cand.boite_anim.target = 0.0,
            CD::Attente(g) => self.cand_ouvrir_boite(Boite::Attente(g)),
            CD::Retirer(g) => {
                if self.cand.boite_busy { return; }
                self.cand.boite_busy = true; self.cand.boite_erreur = None;
                self.cmd(Command::WithdrawJoinRequest { guild: g });
            }
            CD::Focus(i) => { self.cand.champ = i; self.focus = Focus::CandChamp; }
            CD::Case(i) => { self.focus = Focus::None; if let Some(Rep::Case(b)) = self.cand.form.as_mut().and_then(|f| f.reps.get_mut(i)) { *b = !*b; } }
            CD::Choix(i, j) => { self.focus = Focus::None; if let Some(Rep::Choix(c)) = self.cand.form.as_mut().and_then(|f| f.reps.get_mut(i)) { *c = Some(j); } }
            CD::Reessayer => {
                let Some(f) = self.cand.form.as_mut() else { return };
                f.data = None; f.erreur = None;
                let (guild, code) = (f.guild, f.code.clone());
                self.cmd(Command::FetchVerification { guild, code, with_guild: false });
            }
            CD::Envoyer => {
                let Some(f) = self.cand.form.as_mut() else { return };
                let Some(Ok(v)) = f.data.as_ref() else { return };
                if f.busy || !complet(v, &f.reps) { return; }
                let (guild, version, fields) = (f.guild, v.version.clone(), champs_reponse(v, &f.reps));
                f.busy = true; f.erreur = None;
                self.focus = Focus::None;
                self.cmd(Command::SubmitJoinRequest { guild, version, fields });
            }
        }
    }

    pub(crate) fn cand_input(&mut self, i: Input) -> bool {
        let form = self.cand.form.is_some() && self.cand.anim.target > 0.5;
        let boite = self.cand.boite.is_some() && self.cand.boite_anim.target > 0.5;
        if !form && !boite { return false; }
        match i {
            Input::Down { x, y } => { if !boite { self.cand.sc.dragging = true; self.cand.sc.vel = 0.0; } self.cand.touch = Some(Touch::new(x, y)); }
            Input::Move { x, y } => {
                let Some(t) = self.cand.touch.as_mut() else { return true };
                let dy = y - t.y;
                if !t.moved && ((x - t.sx).abs() > 8.0 || (y - t.sy).abs() > 8.0) { t.moved = true; }
                t.x = x; t.y = y;
                t.samples.push((y, std::time::Instant::now())); if t.samples.len() > 6 { t.samples.remove(0); }
                if t.moved && !boite { self.cand.sc.drag(-dy); }
            }
            Input::Up { x, y } => {
                let Some(t) = self.cand.touch.take() else { return true };
                self.cand.sc.dragging = false;
                if t.moved { if !boite { self.cand.sc.vel = -t.vel().clamp(-8000.0, 8000.0); } return true; }
                if let Some(a) = self.hits.iter().rev().find(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|(_, a)| a.clone()) { self.act(a); }
                else if self.focus != Focus::None { self.focus = Focus::None; }
            }
            Input::Cancel => { self.cand.touch = None; self.cand.sc.dragging = false; }
            Input::Wheel { dy } => { if !boite { let s = &mut self.cand.sc; s.offset = (s.offset - dy).clamp(0.0, s.max); } }
            _ => return false,
        }
        true
    }

    // ------------------------------------------------------------------ rendu

    pub(crate) fn draw_cand(&mut self, c: &Canvas) {
        if self.cand.form.is_some() { self.draw_cand_form(c); }
        if self.cand.boite.is_some() { self.draw_cand_boite(c); }
    }

    fn cand_bouton(&mut self, c: &Canvas, r: Rect, label: &str, fond: &str, texte: &str, actif: bool, a: CD) {
        let mut bg = self.theme.c(fond);
        if !actif { bg = ui::alpha(bg, 0.45); }
        ui::rrect(c, r, 24.0, bg);
        let tc = if actif { self.theme.c(texte) } else { ui::alpha(self.theme.c(texte), 0.6) };
        ui::label_centered(c, &self.text, label, r, Style::new(16.0, 600, tc), Some(1));
        if actif { self.hits.push((r, Action::Cand(a))); }
    }

    fn draw_cand_form(&mut self, c: &Canvas) {
        let Some(f) = self.cand.form.as_ref() else { return };
        let (guild, nom, icon, banner, data, reps, busy, erreur) = (f.guild, f.nom.clone(), f.icon.clone(), f.banner.clone(), f.data.clone(), f.reps.clone(), f.busy, f.erreur.clone());
        let (w, h) = (self.w, self.h);
        let v = self.cand.anim.value.clamp(0.0, 1.0);
        let top = self.inset_top;
        self.hits.clear();
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb((v * 110.0) as u8, 0, 0, 0));
        c.save();
        c.translate((0.0, h * (1.0 - v)));
        // fond : bannière du serveur si connue, sinon teinte de la marque
        let fond_haut = ui::mix(self.theme.c("background-brand"), Color::BLACK, 0.7);
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), fond_haut);
        let card_top = top + 128.0;
        if let Some(img) = banner.as_ref().and_then(|b| self.image(&format!("{}/banners/{}/{}.png?size=480", self.cfg.cdn, guild.0, b))) {
            ui::image_rrect(c, &img, Rect::from_xywh(0.0, 0.0, w, card_top + 30.0), 0.0);
            ui::fill(c, Rect::from_xywh(0.0, 0.0, w, card_top + 30.0), Color::from_argb(70, 0, 0, 0));
        }
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Cand(CD::Neutral)));
        // fermer
        self.icons.draw(c, "XSmallIcon", w - 48.0, top + 16.0, 28.0, Color::WHITE);
        self.hits.push((Rect::from_xywh(w - 64.0, top, 64.0, 60.0), Action::Cand(CD::Close)));
        // carte
        let kb = self.keyboard;
        let bottom = if kb > 0.0 { h - kb } else { h - self.inset_bottom };
        let card = self.theme.c("background-base-low");
        ui::rrect_radii(c, Rect::from_xywh(0.0, card_top, w, h - card_top + 40.0), [28.0, 28.0, 0.0, 0.0], card);
        let ir = Rect::from_xywh(w / 2.0 - 36.0, card_top - 40.0, 72.0, 72.0);
        ui::rrect(c, ir.with_outset((7.0, 7.0)), 24.0, card);
        match icon.as_ref().and_then(|h| self.image(&format!("{}/icons/{}/{}.png?size=128", self.cfg.cdn, guild.0, h))) {
            Some(img) => ui::image_rrect(c, &img, ir, 18.0),
            None => { ui::rrect(c, ir, 18.0, self.theme.c("background-surface-higher")); ui::label_centered(c, &self.text, &Self::guild_acronym(&nom), ir, Style::new(24.0, 600, self.theme.c("text-default")), Some(1)); }
        }
        // zone défilante
        let barre_h = 76.0;
        let zone_haut = card_top + 40.0;
        let zone_bas = bottom - barre_h;
        let cw = w - 40.0;
        c.save();
        c.clip_rect(Rect::from_ltrb(0.0, zone_haut, w, zone_bas), None, true);
        let mut y = zone_haut + 12.0 - self.cand.sc.offset;
        let y0 = y;
        let (fort, doux, sur) = (self.st(24.0, 800, "text-strong"), self.st(15.0, 400, "text-muted"), self.theme.c("background-surface-high"));
        match &data {
            None => {
                ui::label_centered(c, &self.text, "Chargement du formulaire…", Rect::from_xywh(20.0, y + 20.0, cw, 24.0), doux, Some(1));
                y += 80.0;
            }
            Some(Err(e)) => {
                ui::label_centered(c, &self.text, "Formulaire indisponible", Rect::from_xywh(20.0, y, cw, 30.0), fort, Some(1));
                let p = text::simple(&self.text, e, doux, cw, Some(4), TextAlign::Center);
                p.paint(c, (20.0, y + 40.0));
                y += 40.0 + p.height() + 20.0;
                self.cand_bouton(c, Rect::from_xywh(20.0, y, cw, 48.0), "Réessayer", "control-secondary-background-default", "control-secondary-text-default", true, CD::Reessayer);
                y += 60.0;
            }
            Some(Ok(vf)) => {
                let titre = if regles_seules(vf) { format!("Lis les règles pour rejoindre {nom}") } else { format!("Réponds à quelques questions pour rejoindre {nom}") };
                let p = text::simple(&self.text, &titre, fort, cw, Some(4), TextAlign::Center);
                p.paint(c, (20.0, y)); y += p.height() + 10.0;
                let sous = vf.description.clone().unwrap_or_else(|| if regles_seules(vf) { String::new() } else { TEXTE_DEFAUT.into() });
                if !sous.is_empty() {
                    let p = text::simple(&self.text, &sous, doux, cw - 8.0, Some(6), TextAlign::Center);
                    p.paint(c, (24.0, y)); y += p.height() + 18.0;
                }
                ui::fill(c, Rect::from_xywh(0.0, y, w, 0.9), self.theme.c("background-mod-subtle"));
                y += 20.0;
                for (i, fl) in vf.fields.iter().enumerate() {
                    let rep = reps.get(i).cloned().unwrap_or(Rep::Texte(String::new()));
                    // intitulé
                    let etiquette = if fl.kind == "TERMS" && fl.label.is_empty() { "Règles du serveur".to_string() } else { fl.label.clone() };
                    if !etiquette.is_empty() {
                        let p = text::simple(&self.text, &etiquette, self.st(17.0, 700, "text-strong"), cw, Some(3), TextAlign::Left);
                        p.paint(c, (20.0, y)); y += p.height() + 6.0;
                    }
                    if let Some(d) = fl.description.as_ref().filter(|_| fl.kind != "TERMS") {
                        let p = text::simple(&self.text, d, self.st(14.0, 400, "text-muted"), cw, Some(4), TextAlign::Left);
                        p.paint(c, (20.0, y)); y += p.height() + 6.0;
                    }
                    match fl.kind.as_str() {
                        "TERMS" => {
                            let mut texte = String::new();
                            for (k, r) in fl.values.iter().enumerate() { if k > 0 { texte.push('\n'); } texte.push_str(&format!("{}. {r}", k + 1)); }
                            if !texte.is_empty() {
                                let p = text::simple(&self.text, &texte, self.st(15.0, 400, "text-default"), cw - 32.0, None, TextAlign::Left);
                                let bh = p.height() + 28.0;
                                ui::rrect(c, Rect::from_xywh(20.0, y, cw, bh), 16.0, sur);
                                p.paint(c, (36.0, y + 14.0)); y += bh + 10.0;
                            }
                            let on = rep == Rep::Case(true);
                            let r = Rect::from_xywh(20.0, y, cw, 56.0);
                            ui::rrect(c, r, 16.0, sur);
                            let (cx, cy) = (r.left + 28.0, r.top + 28.0);
                            let case = Rect::from_xywh(cx - 12.0, cy - 12.0, 24.0, 24.0);
                            if on { ui::rrect(c, case, 7.0, self.theme.c("control-primary-background-default")); self.icons.draw(c, "CheckmarkSmallBoldIcon", cx - 10.0, cy - 10.0, 20.0, Color::WHITE); }
                            else { ui::stroke_rrect(c, case.with_inset((0.75, 0.75)), 7.0, 1.5, self.theme.c("interactive-text-default")); }
                            ui::label_vc(c, &self.text, "J'ai lu et j'accepte les règles de ce serveur.", r.left + 52.0, r.top, 56.0, self.st(15.0, 500, "text-strong"), r.width() - 64.0);
                            self.cand_hit(r, zone_haut, zone_bas, CD::Case(i));
                            y += 56.0 + 18.0;
                        }
                        "MULTIPLE_CHOICE" => {
                            for (j, val) in fl.values.iter().enumerate() {
                                let r = Rect::from_xywh(20.0, y, cw, 52.0);
                                let on = rep == Rep::Choix(Some(j));
                                ui::rrect(c, r, 16.0, sur);
                                if on { ui::stroke_rrect(c, r.with_inset((0.75, 0.75)), 16.0, 1.5, self.theme.c("control-primary-background-default")); }
                                let (cx, cy) = (r.left + 28.0, r.top + 26.0);
                                if on { ui::circle(c, cx, cy, 12.0, self.theme.c("control-primary-background-default")); ui::circle(c, cx, cy, 4.5, Color::WHITE); }
                                else { ui::circle(c, cx, cy, 12.0, self.theme.c("interactive-text-default")); ui::circle(c, cx, cy, 10.5, sur); }
                                ui::label_vc(c, &self.text, val, r.left + 52.0, r.top, 52.0, self.st(16.0, 500, "text-strong"), r.width() - 64.0);
                                self.cand_hit(r, zone_haut, zone_bas, CD::Choix(i, j));
                                y += 52.0 + 8.0;
                            }
                            y += 10.0;
                        }
                        kind => {
                            let para = kind == "PARAGRAPH";
                            let texte = if let Rep::Texte(t) = &rep { t.clone() } else { String::new() };
                            let focus = self.focus == Focus::CandChamp && self.cand.champ == i;
                            let vide = fl.placeholder.clone().unwrap_or_else(|| "Entre ta réponse".into());
                            let affiche = if para && focus && self.blink_on() { format!("{texte}|") } else { texte.clone() };
                            let pt = text::simple(&self.text, &affiche, self.st(17.0, 500, "text-strong"), cw - 32.0, Some(8), TextAlign::Left);
                            let bh = if para { (pt.height() + 28.0).max(120.0) } else { 52.0 };
                            let r = Rect::from_xywh(20.0, y, cw, bh);
                            ui::rrect(c, r, 14.0, sur);
                            ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), 14.0, 1.0, if focus { self.theme.c("text-link") } else { Color::from_argb(40, 255, 255, 255) });
                            if texte.is_empty() && !(para && focus) {
                                if para { ui::label(c, &self.text, &vide, r.left + 16.0, r.top + 14.0, self.st(17.0, 500, "input-placeholder-text-default"), r.width() - 32.0); }
                                else { ui::label_vc(c, &self.text, &vide, r.left + 16.0, r.top, bh, self.st(17.0, 500, "input-placeholder-text-default"), r.width() - 32.0); }
                            }
                            if para { if !affiche.is_empty() { pt.paint(c, (r.left + 16.0, r.top + 14.0)); } }
                            else if !texte.is_empty() {
                                let tw = ui::label_vc(c, &self.text, &texte, r.left + 16.0, r.top, bh, self.st(17.0, 500, "text-strong"), r.width() - 32.0);
                                if focus && self.blink_on() { ui::fill(c, Rect::from_xywh(r.left + 16.0 + tw + 1.0, r.top + (bh - 22.0) / 2.0, 1.5, 22.0), self.theme.c("text-default")); }
                            } else if focus && self.blink_on() { ui::fill(c, Rect::from_xywh(r.left + 16.0, r.top + (bh - 22.0) / 2.0, 1.5, 22.0), self.theme.c("text-default")); }
                            self.cand_hit(r, zone_haut, zone_bas, CD::Focus(i));
                            y += bh + 18.0;
                        }
                    }
                }
                if let Some(e) = &erreur {
                    let p = text::simple(&self.text, e, self.st(14.0, 500, "text-feedback-critical"), cw, Some(3), TextAlign::Center);
                    p.paint(c, (20.0, y)); y += p.height() + 10.0;
                }
            }
        }
        self.cand.sc.max = (y - y0 + 40.0 + if self.focus == Focus::CandChamp { 140.0 } else { 0.0 } - (zone_bas - zone_haut - 12.0)).max(0.0);
        c.restore();
        // barre « Terminer »
        let (actif, libelle) = match &data { Some(Ok(vf)) => (!busy && complet(vf, &reps), if busy { "Envoi…" } else { "Terminer" }), _ => (false, "Terminer") };
        ui::fill(c, Rect::from_ltrb(0.0, zone_bas, w, h), card);
        self.cand_bouton(c, Rect::from_xywh(20.0, zone_bas + 14.0, cw, 48.0), libelle, "control-primary-background-default", "control-primary-text-default", actif, CD::Envoyer);
        c.restore();
    }

    /// Zone tactile d'un élément défilant, limitée à la partie visible.
    fn cand_hit(&mut self, r: Rect, haut: f32, bas: f32, a: CD) {
        let (t, b) = (r.top.max(haut), r.bottom.min(bas));
        if b > t { self.hits.push((Rect::from_ltrb(r.left, t, r.right, b), Action::Cand(a))); }
    }

    fn draw_cand_boite(&mut self, c: &Canvas) {
        let Some(b) = self.cand.boite.clone() else { return };
        let (w, h) = (self.w, self.h);
        let v = self.cand.boite_anim.value.clamp(0.0, 1.0);
        let (busy, erreur) = (self.cand.boite_busy, self.cand.boite_erreur.clone());
        self.hits.clear();
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), Color::from_argb((v * 170.0) as u8, 0, 0, 0));
        self.hits.push((Rect::from_xywh(0.0, 0.0, w, h), Action::Cand(CD::Compris)));
        let (titre, texte, icone) = match &b {
            Boite::Attente(_) => ("Ta candidature est en attente !".to_string(), "Tu recevras une notification en cas de mise à jour.".to_string(), "ClipboardCheckIcon"),
            Boite::Refus(n) => ("Candidature refusée".to_string(), format!("Ta candidature pour rejoindre {n} n'a pas été acceptée."), "WarningIcon"),
        };
        let cw = w - 36.0;
        let pt = text::simple(&self.text, &titre, self.st(24.0, 800, "text-strong"), cw - 48.0, Some(3), TextAlign::Center);
        let px = text::simple(&self.text, &texte, self.st(16.0, 400, "text-default"), cw - 48.0, Some(4), TextAlign::Center);
        let boutons = if matches!(b, Boite::Attente(_)) { 2 } else { 1 };
        let err_h = if erreur.is_some() { 30.0 } else { 0.0 };
        let bh = 28.0 + 72.0 + 20.0 + pt.height() + 10.0 + px.height() + 24.0 + err_h + boutons as f32 * 60.0 + 12.0;
        let top = (h - bh) / 2.0 + (1.0 - v) * 30.0;
        let r = Rect::from_xywh(18.0, top, cw, bh);
        ui::rrect(c, r, 28.0, self.theme.c("background-surface-high"));
        self.hits.push((r, Action::Cand(CD::Neutral)));
        let mut y = top + 28.0;
        ui::circle(c, w / 2.0, y + 36.0, 36.0, self.theme.c("background-mod-strong"));
        self.icons.draw(c, icone, w / 2.0 - 20.0, y + 16.0, 40.0, self.theme.c("icon-default"));
        y += 72.0 + 20.0;
        pt.paint(c, (r.left + 24.0, y)); y += pt.height() + 10.0;
        px.paint(c, (r.left + 24.0, y)); y += px.height() + 24.0;
        if let Some(e) = &erreur { ui::label_centered(c, &self.text, e, Rect::from_xywh(r.left + 16.0, y, cw - 32.0, 24.0), self.st(14.0, 500, "text-feedback-critical"), Some(1)); y += 30.0; }
        self.cand_bouton(c, Rect::from_xywh(r.left + 18.0, y, cw - 36.0, 48.0), "Compris", "control-secondary-background-default", "control-secondary-text-default", true, CD::Compris);
        y += 60.0;
        if let Boite::Attente(g) = b {
            self.cand_bouton(c, Rect::from_xywh(r.left + 18.0, y, cw - 36.0, 48.0), if busy { "Retrait…" } else { "Retirer la candidature" }, "control-critical-primary-background-default", "control-critical-primary-text-default", !busy, CD::Retirer(g));
        }
    }

    // ------------------------------------------------------------------ captures

    /// Étapes de capture : `cand:form[:regles|:choix]`, `cand:attente`, `cand:refus`, `cand:rail`.
    pub fn cand_test_step(&mut self, s: &str) -> bool {
        let p: Vec<&str> = s.split(':').collect();
        if p[0] != "cand" { return false; }
        let g = self.store.guilds.last().map(|g| g.id).unwrap_or(Id(900));
        let fictive = Id(900);
        match p.as_slice() {
            ["cand", "form", rest @ ..] => {
                let champs = match rest.first().copied() {
                    Some("regles") => json!([{ "field_type": "TERMS", "label": "Règles du serveur", "values": ["Sois respectueux avec tout le monde.", "Pas de publicité.", "Reste dans le sujet de chaque salon."], "required": true }]),
                    Some("complet") => json!([
                        { "field_type": "TEXT_INPUT", "label": "Comment as-tu connu le serveur ?", "required": true, "placeholder": "Entre ta réponse" },
                        { "field_type": "PARAGRAPH", "label": "Parle-nous de toi", "description": "Quelques lignes suffisent.", "required": false },
                        { "field_type": "MULTIPLE_CHOICE", "label": "Ton niveau", "values": ["Débutant", "Confirmé", "Expert"], "required": true },
                        { "field_type": "TERMS", "label": "Règles du serveur", "values": ["Sois respectueux avec tout le monde.", "Pas de publicité."], "required": true }]),
                    _ => json!([{ "field_type": "TEXT_INPUT", "label": "non", "required": true, "placeholder": "Entre ta réponse" }]),
                };
                let v = Verification::depuis(&json!({ "version": "1", "form_fields": champs }));
                let mut reps = reps_vierges(&v);
                if rest.contains(&"rempli") { for r in reps.iter_mut() { match r { Rep::Texte(t) => *t = "Par un ami".into(), Rep::Case(b) => *b = true, Rep::Choix(c) => *c = Some(1) } } }
                self.cand.form = Some(Form { guild: fictive, code: None, nom: "Atelier des Lilas".into(), icon: None, banner: None, data: Some(Ok(v)), reps, busy: false, erreur: None });
                self.cand.anim.value = 1.0; self.cand.anim.target = 1.0;
            }
            ["cand", "attente"] => {
                self.store.upsert_join_request(JoinRequest { guild_id: fictive, status: "SUBMITTED".into(), name: "Atelier des Lilas".into(), icon: None, rejection_reason: None });
                self.cand_ouvrir_boite(Boite::Attente(fictive)); self.cand.boite_anim.value = 1.0;
            }
            ["cand", "refus"] => { self.cand_ouvrir_boite(Boite::Refus("Atelier des Lilas".into())); self.cand.boite_anim.value = 1.0; }
            ["cand", "rail"] => {
                self.store.upsert_join_request(JoinRequest { guild_id: fictive, status: "SUBMITTED".into(), name: "Atelier des Lilas".into(), icon: None, rejection_reason: None });
                let _ = g;
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn formulaire() -> Verification {
        Verification::depuis(&json!({ "version": "2026-12-01", "description": "Bienvenue", "form_fields": [
            { "field_type": "TERMS", "label": "Règles", "values": ["a", "b"], "required": true },
            { "field_type": "TEXT_INPUT", "label": "Pourquoi ?", "required": true },
            { "field_type": "PARAGRAPH", "label": "Mot libre", "required": false },
            { "field_type": "MULTIPLE_CHOICE", "label": "Niveau", "values": ["x", "y"], "required": true } ] }))
    }
    #[test]
    fn lecture_du_formulaire() {
        let v = formulaire();
        assert_eq!((v.version.as_str(), v.fields.len()), ("2026-12-01", 4));
        assert_eq!(v.fields[0].values, vec!["a", "b"]);
        assert!(!regles_seules(&v));
        assert!(regles_seules(&Verification::depuis(&json!({ "version": "1", "form_fields": [{ "field_type": "TERMS", "values": ["a"] }] }))));
    }
    #[test]
    fn validation_des_obligatoires() {
        let v = formulaire();
        let mut r = reps_vierges(&v);
        assert!(!complet(&v, &r));
        r[0] = Rep::Case(true); r[1] = Rep::Texte("  ".into()); r[3] = Rep::Choix(Some(1));
        assert!(!complet(&v, &r), "texte blanc refusé");
        r[1] = Rep::Texte("parce que".into());
        assert!(complet(&v, &r), "le paragraphe facultatif peut rester vide");
        r[0] = Rep::Case(false);
        assert!(!complet(&v, &r), "règles à accepter");
    }
    #[test]
    fn corps_de_la_candidature() {
        let v = formulaire();
        let r = vec![Rep::Case(true), Rep::Texte(" parce que ".into()), Rep::Texte(String::new()), Rep::Choix(Some(1))];
        let f = champs_reponse(&v, &r);
        assert_eq!(f[0]["response"], true);
        assert_eq!(f[1]["response"], "parce que");
        assert!(f[2].get("response").is_none(), "réponse vide omise");
        assert_eq!(f[3]["response"], 1);
        assert_eq!(f[3]["field_type"], "MULTIPLE_CHOICE", "objet d'origine conservé");
    }
}
