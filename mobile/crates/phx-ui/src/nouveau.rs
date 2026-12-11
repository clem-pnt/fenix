//! Écran « Nouveau message » (bouton « + » bleu de l'accueil Messages) : champ « À : Rechercher tes amis » qui filtre,
//! carte [Nouveau groupe, Ajouter un ami], section « Suggestion » (amis récemment contactés en MP), puis tous les amis
//! par initiale. Toucher un ami ouvre ou crée le MP (`open_dm_with`). État dans `Friends` (nm_*), actions `FA`.
use super::*;
use super::friends::{correspond, grouper_amis, FA};
use skia_safe::RRect;

/// Nombre d'amis proposés dans « Suggestion ».
pub(crate) const NB_SUGGESTIONS: usize = 5;
const ROW: f32 = 60.0;
const ROW_CARTE: f32 = 55.0;

/// Suggestions : parmi les correspondants de MP récents (du plus récent au plus ancien), ceux qui sont amis,
/// sans doublon, filtrés par `q`, `n` au plus. Renvoie la version `amis` de l'utilisateur (profil à jour).
pub(crate) fn suggestions(recents: &[User], amis: &[User], q: &str, n: usize) -> Vec<User> {
    let mut out: Vec<User> = vec![];
    for r in recents {
        if out.len() >= n { break; }
        if out.iter().any(|u| u.id == r.id) { continue; }
        if let Some(a) = amis.iter().find(|a| a.id == r.id) {
            if correspond(a.display_name(), &a.username, q) { out.push(a.clone()); }
        }
    }
    out
}

impl App {
    /// Correspondants des MP à deux, du plus récent au plus ancien.
    fn nm_recents(&self) -> Vec<User> {
        self.store.dm_order().into_iter().filter(|ch| ch.kind == ChannelType::Dm).filter_map(|ch| ch.recipients.first().cloned()).collect()
    }

    pub(crate) fn draw_nouveau(&mut self, c: &Canvas) {
        let (w, h) = (self.w, self.h);
        let top = self.inset_top;
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), self.theme.c("background-base-lower"));
        let q = self.friends.nm_query.clone();
        let amis = self.friend_list(1);
        let sugg = suggestions(&self.nm_recents(), &amis, &q, NB_SUGGESTIONS);
        let groupes = grouper_amis(amis, &q);
        let list_top = top + 112.0;
        let bottom = if self.keyboard > 0.0 { h - self.keyboard } else { h - self.inset_bottom };
        c.save();
        c.clip_rect(Rect::from_xywh(0.0, list_top, w, bottom - list_top), None, true);
        let mut y = list_top + 8.0 - self.friends.nm_sc.offset;
        let start = y;
        if q.trim().is_empty() {
            // carte d'actions
            let carte = Rect::from_xywh(16.0, y, w - 32.0, 2.0 * ROW_CARTE);
            ui::rrect(c, carte, 16.0, self.theme.c("background-surface-higher"));
            let lignes = [("GroupPlusIcon", "Nouveau groupe", FA::NmSoon), ("UserPlusIcon", "Ajouter un ami", FA::OpenAdd)];
            for (k, (ic, label, a)) in lignes.into_iter().enumerate() {
                let ry = y + k as f32 * ROW_CARTE;
                if k > 0 { ui::fill(c, Rect::from_xywh(carte.left + 55.0, ry, carte.width() - 55.0, 0.8), self.theme.c("background-mod-subtle")); }
                self.icons.draw(c, ic, carte.left + 14.0, ry + ROW_CARTE / 2.0 - 12.0, 24.0, self.theme.c("icon-default"));
                ui::label_vc(c, &self.text, label, carte.left + 55.0, ry, ROW_CARTE, self.st(17.0, 500, "text-strong"), carte.width() - 100.0);
                self.icons.draw(c, "ChevronSmallRightIcon", carte.right - 38.0, ry + ROW_CARTE / 2.0 - 12.0, 24.0, self.theme.c("icon-muted"));
                self.hits.push((Rect::from_xywh(carte.left, ry, carte.width(), ROW_CARTE), Action::Friends(a)));
            }
            y += carte.height();
        }
        let mut sections: Vec<(String, Vec<User>)> = vec![];
        if !sugg.is_empty() { sections.push(("Suggestion".into(), sugg)); }
        sections.extend(groupes);
        if sections.is_empty() {
            let msg = if q.trim().is_empty() { "Tu n'as pas encore d'amis. Ajoute des amis grâce à leur nom d'utilisateur !" } else { "Aucun ami ne correspond à ta recherche." };
            ui::label_centered(c, &self.text, msg, Rect::from_xywh(32.0, y + 60.0, w - 64.0, 60.0), self.st(16.0, 500, "text-muted"), Some(3));
            y += 140.0;
        }
        for (k, (titre, list)) in sections.iter().enumerate() {
            y += if k == 0 && !q.trim().is_empty() { 0.0 } else { 9.0 };
            if y + 52.0 > list_top && y < bottom { ui::label_vc(c, &self.text, titre, 16.0, y, 52.0, self.st(17.0, 500, "text-muted"), w - 32.0); }
            y += 52.0;
            let n = list.len();
            let carte = Rect::from_xywh(16.0, y, w - 32.0, n as f32 * ROW);
            if carte.bottom > list_top && carte.top < bottom {
                c.save();
                c.clip_rrect(RRect::new_rect_xy(carte, 16.0, 16.0), None, true);
                ui::fill(c, carte, self.theme.c("background-surface-higher"));
                for (i, u) in list.iter().enumerate() {
                    let ry = y + i as f32 * ROW;
                    if ry + ROW > list_top && ry < bottom { self.nm_ligne(c, u, ry, i + 1 < n); }
                }
                c.restore();
            }
            y += carte.height();
        }
        self.friends.nm_sc.max = (y - start + 24.0 + 8.0 - (bottom - list_top)).max(0.0);
        c.restore();

        // ---- en-tête fixe : retour, titre, champ
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, list_top), self.theme.c("background-base-lower"));
        self.icons.draw(c, "ArrowLargeLeftIcon", 16.0, top + 20.0, 24.0, self.theme.c("icon-default"));
        self.hits.push((Rect::from_xywh(0.0, top + 4.0, 56.0, 56.0), Action::Friends(FA::CloseNouveau)));
        ui::label_vc(c, &self.text, "Nouveau message", 71.0, top + 4.0, 56.0, self.st(19.0, 600, "text-strong"), w - 90.0);
        let fr = Rect::from_xywh(16.0, top + 60.0, w - 32.0, 45.0);
        let focus = self.focus == Focus::NouveauMsg;
        ui::stroke_rrect(c, fr.with_inset((0.5, 0.5)), 12.0, 1.0, if focus { self.theme.c("text-link") } else { self.theme.c("background-mod-strong") });
        let a = ui::label_vc(c, &self.text, "À :", fr.left + 13.0, fr.top, fr.height(), self.st(16.0, 500, "text-muted"), 40.0);
        let tx = fr.left + 13.0 + a + 12.0;
        let tw = if q.is_empty() { ui::label_vc(c, &self.text, "Rechercher tes amis", tx, fr.top, fr.height(), self.st(16.0, 500, "input-placeholder-text-default"), fr.right - tx - 12.0); 0.0 }
            else { ui::label_vc(c, &self.text, &q, tx, fr.top, fr.height(), self.st(16.0, 500, "input-text-default"), fr.right - tx - 12.0) };
        if focus && self.blink_on() { ui::fill(c, Rect::from_xywh(tx + tw + 1.0, fr.center_y() - 10.0, 1.5, 20.0), self.theme.c("text-default")); }
        self.hits.push((fr, Action::Focus(Focus::NouveauMsg)));
    }

    /// Ligne d'ami : avatar avec statut, nom stylé et tag de serveur, nom d'utilisateur en dessous.
    fn nm_ligne(&mut self, c: &Canvas, u: &User, y: f32, sep: bool) {
        let w = self.w;
        self.avatar_deco(c, u, 28.0, y + ROW / 2.0 - 16.0, 32.0, true);
        let tx = 71.0;
        let maxw = w - 16.0 - tx - 8.0;
        self.hits.push((Rect::from_xywh(16.0, y, w - 32.0, ROW), Action::Friends(FA::NmMessage(u.id))));
        let nw = self.draw_display_name(c, u, tx, y + 26.0, 16.5, maxw);
        if let Some(t) = u.primary_guild.clone().filter(|p| p.identity_enabled && p.tag.is_some()) {
            if nw + 60.0 < maxw { self.guild_tag_sized(c, &t, tx + nw + 6.0, y + 26.0, 13.0); }
        }
        ui::label_bl(c, &self.text, &u.username, tx, y + 47.0, self.st(13.5, 500, "text-muted"), maxw);
        if sep { ui::fill(c, Rect::from_xywh(tx, y + ROW - 0.5, w - 16.0 - tx, 0.6), self.theme.c("background-mod-subtle")); }
    }

    /// Captures : `nouveau` ouvre l'écran, `nouveau:<texte>` saisit un filtre.
    pub fn nouveau_test(&mut self, s: &str) {
        self.friends_act(FA::OpenNouveau);
        self.friends.nm_anim.value = 1.0;
        if let Some(q) = s.strip_prefix(':') { self.friends.nm_query = q.to_string(); self.focus = Focus::NouveauMsg; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::friends::cle_groupe;

    fn u(id: u64, nom: &str, pseudo: &str) -> User { User { id: Id(id), username: pseudo.into(), global_name: Some(nom.into()), ..Default::default() } }

    fn amis() -> Vec<User> {
        vec![u(1, "Zoé", "zoe"), u(2, "alice", "al"), u(3, "Émile", "emi"), u(4, "!bang", "bang"), u(5, "Bob", "bobby"), u(6, "Édith", "edi"), u(7, "Anna", "ann"), u(8, "Carl", "carl")]
    }

    #[test]
    fn tri_alphabetique_et_sections() {
        let g = grouper_amis(amis(), "");
        let lettres: Vec<&str> = g.iter().map(|(l, _)| l.as_str()).collect();
        // « ! » avant les lettres ; accents et casse ignorés pour l'initiale
        assert_eq!(lettres, ["!", "A", "B", "C", "E", "Z"]);
        assert_eq!(g[1].1.iter().map(|x| x.display_name()).collect::<Vec<_>>(), ["alice", "Anna"]);
        assert_eq!(g[4].1.iter().map(|x| x.display_name()).collect::<Vec<_>>(), ["Édith", "Émile"]);
        assert_eq!(cle_groupe("émile"), "E");
        assert_eq!(g.iter().map(|(_, l)| l.len()).sum::<usize>(), 8);
    }

    #[test]
    fn filtre_nom_ou_pseudo() {
        let g = grouper_amis(amis(), "BOB");
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].1[0].id, Id(5));
        // pseudo
        assert_eq!(grouper_amis(amis(), "emi")[0].1[0].id, Id(3));
        assert!(grouper_amis(amis(), "zzz").is_empty());
        assert_eq!(grouper_amis(amis(), "  ").iter().map(|(_, l)| l.len()).sum::<usize>(), 8);
    }

    #[test]
    fn suggestions_parmi_les_mp_recents() {
        let recents = vec![u(9, "Inconnu", "x"), u(5, "Bob", "bobby"), u(1, "Zoé", "zoe"), u(5, "Bob", "bobby"), u(2, "alice", "al"), u(3, "Émile", "emi"), u(4, "!bang", "bang"), u(7, "Anna", "ann")];
        let s = suggestions(&recents, &amis(), "", NB_SUGGESTIONS);
        // ordre des MP récents, non-amis ignorés, pas de doublon, 5 au plus
        assert_eq!(s.iter().map(|x| x.id.0).collect::<Vec<_>>(), [5, 1, 2, 3, 4]);
        // le filtre s'applique aussi aux suggestions
        assert_eq!(suggestions(&recents, &amis(), "an", NB_SUGGESTIONS).iter().map(|x| x.id.0).collect::<Vec<_>>(), [4, 7]);
        assert!(suggestions(&[], &amis(), "", 5).is_empty());
    }
}
