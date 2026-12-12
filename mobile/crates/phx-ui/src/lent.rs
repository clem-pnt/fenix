//! Mode lent (`rate_limit_per_user`) : indication près de la barre d'écriture, compte à rebours après un
//! envoi (bouton envoyer désactivé) et réponse 429 code 20016. Le délai ne s'applique pas à qui a
//! MANAGE_MESSAGES ou MANAGE_CHANNELS (voir `Store::slowmode_secs`).
use super::*;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(crate) struct LentUi {
    /// Fin du délai par salon.
    until: HashMap<Id, Instant>,
    /// Salon pour lequel le serveur a refusé un envoi (429) : message d'erreur affiché pendant le délai.
    refus: Option<Id>,
}

/// Secondes affichées pour un délai restant (arrondi supérieur, jamais 0 tant qu'il reste du temps).
pub(crate) fn secondes_affichees(reste: Duration) -> u32 { if reste.is_zero() { 0 } else { (reste.as_secs_f32().ceil() as u32).max(1) } }

/// Libellé d'un délai : « 10 s », « 5 min », « 2 h ».
pub(crate) fn libelle_delai(s: u32) -> String {
    if s >= 3600 && s.is_multiple_of(3600) { format!("{} h", s / 3600) } else if s >= 60 && s.is_multiple_of(60) { format!("{} min", s / 60) } else { format!("{s} s") }
}

impl App {
    /// Temps restant avant de pouvoir écrire de nouveau dans ce salon.
    pub(crate) fn lent_reste(&self, ch: Id) -> Duration {
        self.lent.until.get(&ch).map(|t| t.saturating_duration_since(Instant::now())).unwrap_or_default()
    }
    pub(crate) fn lent_bloque(&self, ch: Id) -> bool { !self.lent_reste(ch).is_zero() }
    /// Un message vient d'être envoyé : le compte à rebours démarre (sans effet hors mode lent).
    pub(crate) fn lent_envoye(&mut self, ch: Id) {
        let s = self.store.channel(ch).map(|c| self.store.slowmode_secs(c)).unwrap_or(0);
        if s > 0 { self.lent.until.insert(ch, Instant::now() + Duration::from_secs(s as u64)); self.lent.refus = None; }
    }
    /// Envois refusés par le serveur (429, 20016) : le texte revient dans la barre, le délai du serveur s'applique.
    /// Renvoie vrai tant qu'un compte à rebours demande des images.
    pub(crate) fn lent_tick(&mut self) -> bool {
        for (ch, texte, secs) in std::mem::take(&mut self.store.slowed) {
            self.lent.until.insert(ch, Instant::now() + Duration::from_secs_f32(secs.max(0.5)));
            self.lent.refus = Some(ch);
            if self.chat == Some(ch) && self.composer.is_empty() { self.composer = texte; }
        }
        let now = Instant::now();
        self.lent.until.retain(|_, t| *t > now);
        if self.lent.refus.map(|c| !self.lent.until.contains_key(&c)).unwrap_or(false) { self.lent.refus = None; }
        self.chat.map(|c| self.lent.until.contains_key(&c)).unwrap_or(false)
    }
    /// Message d'erreur du 429 pour ce salon, tant que le délai court.
    pub(crate) fn lent_refus(&self, ch: Id) -> Option<String> {
        if self.lent.refus != Some(ch) { return None; }
        // le délai restant est dans la pastille à droite (secondes du `retry_after`)
        if self.lent_reste(ch).is_zero() { return None; }
        Some("Tu envoies des messages trop vite".to_string())
    }

    /// Ligne située au-dessus de la barre d'écriture : pastille du mode lent à droite (horloge et délai du
    /// salon, ou secondes restantes pendant le compte à rebours) et, après un 429, le message d'erreur à gauche.
    /// `y` : haut de la ligne (20 dp).
    pub(crate) fn draw_lent(&mut self, c: &Canvas, ch: &Channel, y: f32) {
        if let Some(m) = self.lent_refus(ch.id) {
            self.icons.draw(c, "CircleErrorIcon", 16.0, y + 2.0, 16.0, self.theme.c("icon-feedback-critical"));
            ui::label_vc(c, &self.text, &m, 38.0, y, 20.0, self.st(12.0, 600, "text-feedback-critical"), self.w - 38.0 - 80.0);
        }
        let delai = self.store.slowmode_secs(ch);
        if delai == 0 { return; }
        let reste = self.lent_reste(ch.id);
        let actif = !reste.is_zero();
        let txt = if actif { format!("{} s", secondes_affichees(reste)) } else { libelle_delai(delai) };
        let st = self.st(12.0, 600, if actif { "text-strong" } else { "text-muted" });
        let tw = ui::measure(&self.text, &txt, st).0;
        let (pw, ph) = (tw + 8.0 + 14.0 + 4.0 + 8.0, 22.0);
        let r = Rect::from_xywh(self.w - 16.0 - pw, y - 2.0, pw, ph);
        ui::rrect(c, r, ph / 2.0, self.theme.c(if actif { "background-mod-strong" } else { "background-mod-normal" }));
        self.icons.draw(c, "TimerIcon", r.left + 8.0, r.top + 4.0, 14.0, self.theme.c(if actif { "text-strong" } else { "icon-muted" }));
        ui::label_vc(c, &self.text, &txt, r.left + 8.0 + 14.0 + 4.0, r.top, ph, st, tw + 4.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn affichage_du_delai() {
        assert_eq!(secondes_affichees(Duration::from_millis(9100)), 10);
        assert_eq!(secondes_affichees(Duration::from_millis(100)), 1);
        assert_eq!(secondes_affichees(Duration::ZERO), 0);
        assert_eq!(libelle_delai(10), "10 s");
        assert_eq!(libelle_delai(300), "5 min");
        assert_eq!(libelle_delai(7200), "2 h");
        assert_eq!(libelle_delai(90), "90 s");
    }
}
