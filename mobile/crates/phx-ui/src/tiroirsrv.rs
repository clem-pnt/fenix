//! Tiroir du serveur (toucher le nom du serveur en haut de la liste des salons), comme l'appli officielle :
//! une seule feuille qui défile (poignée, icône, nom, pastille communauté, compteurs, quatre boutons),
//! puis des cartes de lignes en texte seul, « Mode développeur » et « Émojis du serveur ».
//! La composition des cartes selon les droits est une fonction pure (`sections`), testée.
//! Les entrées sans commande existante (Boost, signalements, interrupteurs MP…) affichent « Bientôt » à l'appui,
//! sans aucune requête. Structure supposée d'après les captures de référence.
use super::*;
use super::guild::GA;
use super::tiroir::{Cle, Dim};
use skia_safe::Point;

/// Réglages protobuf `privacy` : serveurs aux MP coupés / aux demandes de message filtrées.
const PRIV_RESTRICTED: &[u32] = &[8, 3];
const PRIV_MSG_REQ: &[u32] = &[8, 16];
/// `flags` de user_guild_settings : OPT_IN_CHANNELS_OFF (1 << 13) = montrer tous les salons du serveur.
pub(crate) const FLAG_MONTRER_TOUS: u64 = 1 << 13;

const MARGE: f32 = 16.0;
const LIGNE_H: f32 = 55.0;
const ECART: f32 = 24.0;
const HAUT_PLEIN: f32 = 59.5;
const PART_MI: f32 = 0.6;
/// Hauteur de l'en-tête (poignée, icône, nom, pastille, compteurs, boutons) jusqu'à la première carte.
const ENTETE_H: f32 = 325.0;
/// Marge intérieure des lignes (texte à gauche, interrupteur à droite).
const PAD: f32 = 14.0;
/// Hauteur d'un titre de section (« Mode développeur »), écarts compris.
const TITRE_H: f32 = 54.0;
const EMOJI: f32 = 28.0;
const EMOJI_PAS: f32 = 36.0;

/// Entrées du tiroir (leur numéro sert au « Bientôt » affiché à l'appui).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Entree {
    MarquerLu, Chercher, CreerSalon, CreerCategorie, CreerEvenement, ProfilServeur, MontrerTous, MasquerMuets, Mp, Demandes,
    Raid, SignalerServeur, Cyber, Quitter, CopierId, CopierIcone,
}

/// Ce que l'utilisateur peut faire sur ce serveur.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Droits {
    pub proprietaire: bool,
    pub communaute: bool,
    pub gerer_salons: bool,
    pub evenements: bool,
    pub icone: bool,
    pub emojis: bool,
    /// Peut ajouter et supprimer des émojis (MANAGE_EXPRESSIONS).
    pub gerer_emojis: bool,
    /// Messages privés autorisés depuis ce serveur (les demandes de message sont grisées sinon).
    pub mp: bool,
    /// Demandes de message filtrées pour ce serveur.
    pub demandes: bool,
    /// « Montrer tous les salons » activé (drapeau OPT_IN_CHANNELS_OFF, bit 13).
    pub tous: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Ligne {
    pub id: Entree,
    pub label: &'static str,
    pub sous: Option<&'static str>,
    pub danger: bool,
    /// Interrupteur : état actuel.
    pub interr: Option<bool>,
    pub grise: bool,
    /// Pas de commande existante : « Bientôt » à l'appui.
    pub bientot: bool,
}
impl Ligne {
    fn new(id: Entree, label: &'static str) -> Ligne { Ligne { id, label, sous: None, danger: false, interr: None, grise: false, bientot: false } }
    fn bientot(mut self) -> Ligne { self.bientot = true; self }
    fn danger(mut self) -> Ligne { self.danger = true; self }
    fn interr(mut self, on: bool) -> Ligne { self.interr = Some(on); self }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Contenu { Lignes(Vec<Ligne>), Emojis }

/// Une carte, avec son titre de section éventuel.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Section { pub titre: Option<&'static str>, pub contenu: Contenu }

/// Composition des cartes selon les droits (les entrées interdites sont masquées, comme l'officiel).
/// `masquer_muets` : état de l'interrupteur local.
pub(crate) fn sections(d: &Droits, masquer_muets: bool) -> Vec<Section> {
    let carte = |l: Vec<Ligne>| Section { titre: None, contenu: Contenu::Lignes(l) };
    let mut v = vec![carte(vec![Ligne::new(Entree::MarquerLu, "Marquer comme lu"), Ligne::new(Entree::Chercher, "Chercher des salons")])];
    let mut creer = vec![];
    if d.gerer_salons {
        creer.push(Ligne::new(Entree::CreerSalon, "Créer un salon"));
        creer.push(Ligne::new(Entree::CreerCategorie, "Créer une catégorie"));
    }
    if d.evenements { creer.push(Ligne::new(Entree::CreerEvenement, "Créer un événement")); }
    if !creer.is_empty() { v.push(carte(creer)); }
    let mut l = vec![
        Ligne::new(Entree::ProfilServeur, "Modifier le profil par serveur"),
        Ligne::new(Entree::MontrerTous, "Montrer tous les salons").interr(d.tous),
        Ligne::new(Entree::MasquerMuets, "Masquer les salons muets").interr(masquer_muets),
        Ligne { sous: Some("N'importe qui dans ce serveur peut t'envoyer un message"), ..Ligne::new(Entree::Mp, "Autoriser les messages privés").interr(d.mp) },
        Ligne { sous: Some("Filtre les messages privés en provenance des membres que tu pourrais ne pas connaître"), grise: !d.mp, ..Ligne::new(Entree::Demandes, "Autoriser les demandes de message").interr(d.demandes) },
    ];
    if d.communaute { l.push(Ligne::new(Entree::Raid, "Signaler un raid").bientot()); }
    if !d.proprietaire {
        l.push(Ligne::new(Entree::SignalerServeur, "Signaler le serveur").bientot());
        l.push(Ligne::new(Entree::Cyber, "Actions de cybersécurité").danger().bientot());
        l.push(Ligne::new(Entree::Quitter, "Quitter le serveur").danger());
    }
    v.push(carte(l));
    let mut dev = vec![Ligne::new(Entree::CopierId, "Copier l'identifiant du serveur")];
    if d.icone { dev.push(Ligne::new(Entree::CopierIcone, "Copier le lien de l'image de l'icône du serveur")); }
    v.push(Section { titre: Some("Mode développeur"), contenu: Contenu::Lignes(dev) });
    if d.emojis || d.gerer_emojis { v.push(Section { titre: Some("Émojis du serveur"), contenu: Contenu::Emojis }); }
    v
}

/// Action du tiroir pour une entrée.
fn action(l: &Ligne) -> GA {
    if l.bientot { return GA::Bientot(l.id as u8); }
    match l.id {
        Entree::MarquerLu => GA::MarkRead,
        Entree::Chercher => GA::Chercher,
        Entree::CreerSalon => GA::CreerSalon,
        Entree::CreerCategorie => GA::CreerCategorie,
        Entree::CreerEvenement => GA::CreerEvt,
        Entree::ProfilServeur => GA::ProfilServeur,
        Entree::MasquerMuets => GA::Interrupteur(3),
        Entree::MontrerTous => GA::Interrupteur(4),
        Entree::Mp => GA::Interrupteur(5),
        Entree::Demandes if l.grise => GA::Neutral,
        Entree::Demandes => GA::Interrupteur(6),
        Entree::Quitter => GA::AskLeave,
        Entree::CopierId => GA::CopyId,
        Entree::CopierIcone => GA::CopyIcone,
        _ => GA::Bientot(l.id as u8),
    }
}

/// Hauteur d'une ligne selon son texte et son sous-texte.
fn hauteur_ligne(titre_h: f32, sous_h: f32) -> f32 {
    if sous_h > 0.0 { (titre_h + 4.0 + sous_h + 24.0).max(LIGNE_H) } else { (titre_h + 28.0).max(LIGNE_H) }
}

/// Hauteurs visibles : ouverture à 60 % de l'écran, dépliée sous la barre d'état, jamais plus que le contenu.
fn dimensions(contenu: f32, ecran_h: f32, inset_top: f32, inset_bottom: f32) -> Dim {
    let plein = (contenu + inset_bottom).min(ecran_h - inset_top - HAUT_PLEIN);
    Dim { mi: plein.min(ecran_h * PART_MI), plein }
}

struct MLigne { l: Ligne, titre: skia_safe::textlayout::Paragraph, sous: Option<skia_safe::textlayout::Paragraph>, h: f32 }
enum MContenu { Lignes(Vec<MLigne>), Emojis(Vec<Emoji>, usize, bool) }
struct MSection { titre: Option<&'static str>, contenu: MContenu, h: f32 }

impl App {
    pub(crate) fn srv_droits(&self, g: &Guild) -> Droits {
        let proprietaire = self.store.me.as_ref().map(|m| m.id == g.owner_id).unwrap_or(false);
        Droits {
            proprietaire,
            communaute: g.features.iter().any(|f| f == "COMMUNITY"),
            gerer_salons: self.peut_gerer_salons(Some(g.id)),
            evenements: self.evts_peut_creer(g.id),
            icone: g.icon.is_some(),
            emojis: g.emojis.iter().any(|e| e.id.is_some()),
            gerer_emojis: self.emo_peut(g),
            mp: !self.conf_ids(PRIV_RESTRICTED).contains(&g.id.0),
            demandes: self.conf_ids(PRIV_MSG_REQ).contains(&g.id.0),
            tous: self.store.guild_flags.get(&g.id).is_some_and(|f| f & FLAG_MONTRER_TOUS != 0),
        }
    }

    pub(crate) fn srv_step(&mut self, dt: f32) -> bool {
        if let Some((k, t)) = self.gui.bientot {
            let t = t - dt;
            self.gui.bientot = if t > 0.0 { Some((k, t)) } else { None };
            return true;
        }
        false
    }

    /// Dessin du tiroir complet pour le serveur `gid`.
    pub(crate) fn draw_tiroir_srv(&mut self, c: &Canvas, g: &Guild) {
        let (w, h) = (self.w, self.h);
        let gid = g.id;
        let d = self.srv_droits(g);
        let lw_base = w - 2.0 * MARGE;
        // mise en page : paragraphes mesurés
        let mut ms: Vec<MSection> = vec![];
        for s in sections(&d, self.store.hide_muted.contains(&gid)) {
            let (contenu, hc) = match s.contenu {
                Contenu::Lignes(ls) => {
                    let mut tot = 0.0;
                    let mut v = vec![];
                    for l in ls {
                        let lw = lw_base - 2.0 * PAD - if l.interr.is_some() { 54.0 + 8.0 } else { 0.0 };
                        let al = if l.bientot || l.grise { 0.55 } else { 1.0 };
                        let col = if l.danger { self.theme.c("ig-red") } else { self.theme.c("ig-text") };
                        let titre = text::simple(&self.text, l.label, Style::new(15.0, 500, ui::alpha(col, al)), lw, Some(3), TextAlign::Left);
                        let sous = l.sous.map(|t| text::simple(&self.text, t, Style::new(12.5, 400, ui::alpha(self.theme.c("ig-muted"), al)), lw, Some(4), TextAlign::Left));
                        let lh = hauteur_ligne(titre.height(), sous.as_ref().map_or(0.0, |p| p.height()));
                        tot += lh; v.push(MLigne { l, titre, sous, h: lh });
                    }
                    (MContenu::Lignes(v), tot)
                }
                Contenu::Emojis => {
                    let es: Vec<Emoji> = g.emojis.iter().filter(|e| e.id.is_some()).cloned().collect();
                    let par_ligne = (((lw_base - 2.0 * MARGE + (EMOJI_PAS - EMOJI)) / EMOJI_PAS) as usize).max(1);
                    let lignes = (es.len() + d.gerer_emojis as usize).div_ceil(par_ligne);
                    let hc = 2.0 * 14.0 + lignes as f32 * EMOJI_PAS - (EMOJI_PAS - EMOJI);
                    (MContenu::Emojis(es, par_ligne, d.gerer_emojis), hc.max(LIGNE_H))
                }
            };
            ms.push(MSection { titre: s.titre, contenu, h: hc });
        }
        let mut contenu = ENTETE_H;
        for (i, s) in ms.iter().enumerate() { contenu += s.h + if s.titre.is_some() { TITRE_H } else if i > 0 { ECART } else { 0.0 }; }
        contenu += MARGE + 8.0;
        let dim = dimensions(contenu, h, self.inset_top, self.inset_bottom);
        let defil_max = (contenu + self.inset_bottom - dim.plein).max(0.0);
        self.gui.members_scroll.max = defil_max;
        let p = self.gui.anim.value;
        let top = self.tiroir_cadre(c, Cle::Guilde(2), p, dim, defil_max, Action::Guild(GA::Close), Action::Guild(GA::Neutral), self.theme.c("ig-surface"), 30.0);
        c.save();
        c.clip_rect(Rect::from_ltrb(0.0, top + 14.0, w, h), None, true);
        let t = top - self.gui.members_scroll.offset;
        self.srv_entete(c, g, &d, t);
        // cartes
        let mut y = t + ENTETE_H;
        let bientot = self.gui.bientot;
        for (i, s) in ms.into_iter().enumerate() {
            if let Some(titre) = s.titre {
                ui::label_vc(c, &self.text, &titre.to_uppercase(), MARGE + 4.0, y + 20.0, 24.0, self.st(11.5, 700, "ig-muted"), w - 2.0 * MARGE);
                y += TITRE_H;
            } else if i > 0 { y += ECART; }
            let gr = Rect::from_xywh(MARGE, y, lw_base, s.h);
            self.fond_secondaire(c, gr, 18.0);
            match s.contenu {
                MContenu::Lignes(ls) => {
                    let mut ry = y;
                    for (k, ml) in ls.into_iter().enumerate() {
                        let rr = Rect::from_xywh(gr.left, ry, gr.width(), ml.h);
                        if k > 0 { ui::fill(c, Rect::from_xywh(rr.left, rr.top, rr.width(), 1.0), self.theme.c("ig-line")); }
                        let sh = ml.sous.as_ref().map_or(0.0, |p| 4.0 + p.height());
                        let ty = rr.top + (ml.h - ml.titre.height() - sh) / 2.0;
                        ml.titre.paint(c, Point::new(rr.left + PAD, ty));
                        if let Some(sp) = &ml.sous { sp.paint(c, Point::new(rr.left + PAD, ty + ml.titre.height() + 4.0)); }
                        if let Some(on) = ml.l.interr { self.conf_switch(c, rr.right - 12.0 - 27.0, rr.center_y(), on, ml.l.grise); }
                        if ml.l.bientot && bientot.map(|b| b.0 == ml.l.id as u8).unwrap_or(false) {
                            let st = self.st(12.0, 600, "text-default");
                            let bw = ui::measure(&self.text, "Bientôt", st).0 + 16.0;
                            let br = Rect::from_xywh(rr.right - 10.0 - bw - if ml.l.interr.is_some() { 54.0 + 12.0 } else { 0.0 }, rr.center_y() - 12.0, bw, 24.0);
                            ui::rrect(c, br, 12.0, self.theme.c("background-mod-strong"));
                            ui::label_centered(c, &self.text, "Bientôt", br, st, Some(1));
                        }
                        self.hits.push((rr, Action::Guild(action(&ml.l))));
                        ry += ml.h;
                    }
                }
                MContenu::Emojis(es, par_ligne, gerer) => {
                    let decal = gerer as usize;
                    if gerer {
                        let r = Rect::from_xywh(gr.left + MARGE, gr.top + 14.0, EMOJI, EMOJI);
                        if r.bottom >= top && r.top <= h {
                            ui::rrect(c, r, 8.0, self.theme.c("ig-surface2"));
                            self.icons.draw(c, "PlusLargeIcon", r.left + 5.0, r.top + 5.0, 18.0, self.theme.c("ig-accent"));
                            self.hits.push((r.with_outset((4.0, 4.0)), Action::Emo(emojis::EA::Ajouter)));
                        }
                    }
                    for (k, e) in es.iter().enumerate() {
                        let (col, lig) = ((k + decal) % par_ligne, (k + decal) / par_ligne);
                        let r = Rect::from_xywh(gr.left + MARGE + col as f32 * EMOJI_PAS, gr.top + 14.0 + lig as f32 * EMOJI_PAS, EMOJI, EMOJI);
                        if r.bottom < top || r.top > h { continue; }
                        self.dessiner_emoji(c, e.id.unwrap_or_default(), e.animated, r);
                        if let (true, Some(id)) = (gerer, e.id) { self.hits.push((r.with_outset((4.0, 4.0)), Action::Emo(emojis::EA::Suppr(id)))); }
                    }
                }
            }
            y += s.h;
        }
        c.restore();
    }

    /// En-tête : icône, nom, pastille communauté, compteurs, quatre boutons.
    fn srv_entete(&mut self, c: &Canvas, g: &Guild, d: &Droits, top: f32) {
        let w = self.w;
        let gid = g.id;
        let ic = Rect::from_xywh(MARGE, top + 20.0, 60.0, 60.0);
        ui::shadow(c, ic, 20.0, self.theme.c("ig-glow"), 24.0, 5.0);
        self.guild_icon_pub(c, g, ic);
        // nom (maison de communauté à gauche si le serveur en est un)
        let ny = top + 98.0;
        let mut x = MARGE;
        if d.communaute { self.icons.draw(c, "HomeIcon", x, ny + 4.0, 24.0, self.theme.c("icon-default")); x += 24.0 + 8.0; }
        ui::label_vc(c, &self.text, &g.name, x, ny, 32.0, self.st(22.0, 800, "ig-text"), w - x - MARGE);
        if d.communaute {
            let st = self.st(13.0, 500, "text-default");
            let tw = ui::measure(&self.text, "Serveur de communauté", st).0;
            let pr = Rect::from_xywh(MARGE, top + 142.0, 10.0 + 22.0 + 6.0 + tw + 12.0, 28.0);
            ui::rrect(c, pr, 14.0, self.theme.c("ig-surface2"));
            ui::stroke_rrect(c, pr.with_inset((0.5, 0.5)), 14.0, 1.0, self.theme.c("ig-line"));
            self.icons.draw(c, "ShieldIcon", pr.left + 10.0, pr.top + 4.0, 20.0, self.theme.c("ig-accent"));
            ui::label_vc(c, &self.text, "Serveur de communauté", pr.left + 10.0 + 22.0 + 6.0, pr.top, 28.0, st, tw + 4.0);
        }
        // compteurs (touchables : liste des membres)
        let cy = top + 179.0;
        let online = self.en_ligne(gid);
        let mut x = MARGE;
        if online > 0 {
            ui::circle(c, x + 4.0, cy + 11.0, 4.0, self.theme.c("status-online"));
            x += 12.0 + ui::label_vc(c, &self.text, &format!("{online} en ligne"), x + 12.0, cy, 22.0, self.st(13.0, 500, "text-muted"), 140.0) + 12.0;
        }
        ui::circle(c, x + 4.0, cy + 11.0, 4.0, self.theme.c("icon-status-offline"));
        let mw = ui::label_vc(c, &self.text, &format!("{} membres", g.member_count), x + 12.0, cy, 22.0, self.st(13.0, 500, "text-muted"), 160.0);
        self.hits.push((Rect::from_xywh(MARGE, cy, x + 12.0 + mw - MARGE, 22.0), Action::Guild(GA::Members)));
        // actions principales en tuiles (comme la feuille d'appui long)
        let mut btns: Vec<(&str, &str, GA)> = vec![];
        if self.invite_channel(gid).is_some() { btns.push(("UserPlusIcon", "Inviter", GA::Invite)); }
        btns.push(("BellIcon", "Notifications", GA::Notifs));
        btns.push(("SettingsIcon", "Paramètres", GA::Bientot(101)));
        let n = btns.len() as f32;
        let tw = (w - 2.0 * MARGE - (n - 1.0) * 8.0) / n;
        let ty = top + 226.0;
        for (i, (ic, label, a)) in btns.into_iter().enumerate() {
            let r = Rect::from_xywh(MARGE + i as f32 * (tw + 8.0), ty, tw, 72.0);
            self.fond_secondaire(c, r, 18.0);
            let ic = if self.icons.has(ic) { ic } else { "FriendsIcon" };
            self.icons.draw(c, ic, r.center_x() - 10.5, r.top + 13.0, 21.0, self.theme.c("ig-accent"));
            let soon = matches!(a, GA::Bientot(_));
            let affiche = if soon && self.gui.bientot.map(|b| Some(b.0) == if let GA::Bientot(k) = a { Some(k) } else { None }).unwrap_or(false) { "Bientôt" } else { label };
            ui::label_centered(c, &self.text, affiche, Rect::from_xywh(r.left + 4.0, r.top + 42.0, r.width() - 8.0, 18.0), Style::new(12.0, 600, self.theme.c("ig-soft")), Some(1));
            self.hits.push((r, Action::Guild(a)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(s: &[Section]) -> Vec<Vec<Entree>> {
        s.iter().filter_map(|x| if let Contenu::Lignes(l) = &x.contenu { Some(l.iter().map(|l| l.id).collect()) } else { None }).collect()
    }
    fn plein() -> Droits { Droits { proprietaire: false, communaute: true, gerer_salons: true, evenements: true, icone: true, emojis: true, gerer_emojis: false, mp: true, demandes: false, tous: false } }

    #[test]
    fn composition_complete() {
        let s = sections(&plein(), false);
        let i = ids(&s);
        assert_eq!(i[0], vec![Entree::MarquerLu, Entree::Chercher]);
        assert_eq!(i[1], vec![Entree::CreerSalon, Entree::CreerCategorie, Entree::CreerEvenement]);
        assert_eq!(i[2].first(), Some(&Entree::ProfilServeur));
        assert_eq!(i[2].last(), Some(&Entree::Quitter));
        assert!(i[2].contains(&Entree::Raid) && i[2].contains(&Entree::Cyber) && i[2].contains(&Entree::SignalerServeur));
        assert_eq!(i[3], vec![Entree::CopierId, Entree::CopierIcone]);
        assert_eq!(s.last().unwrap().contenu, Contenu::Emojis);
        assert_eq!(s[s.len() - 2].titre, Some("Mode développeur"));
    }

    #[test]
    fn sans_permissions_les_creations_disparaissent() {
        let d = Droits { gerer_salons: false, evenements: false, ..plein() };
        let i = ids(&sections(&d, false));
        assert_eq!(i.len(), 3);
        assert!(!i.iter().flatten().any(|e| matches!(e, Entree::CreerSalon | Entree::CreerCategorie | Entree::CreerEvenement)));
    }

    #[test]
    fn evenement_seul() {
        let d = Droits { gerer_salons: false, ..plein() };
        assert_eq!(ids(&sections(&d, false))[1], vec![Entree::CreerEvenement]);
    }

    #[test]
    fn proprietaire_ne_quitte_ni_ne_signale() {
        let d = Droits { proprietaire: true, ..plein() };
        let tout: Vec<Entree> = ids(&sections(&d, false)).into_iter().flatten().collect();
        assert!(!tout.contains(&Entree::Quitter) && !tout.contains(&Entree::SignalerServeur) && !tout.contains(&Entree::Cyber));
    }

    #[test]
    fn raid_reserve_aux_serveurs_de_communaute() {
        let d = Droits { communaute: false, ..plein() };
        assert!(!ids(&sections(&d, false)).into_iter().flatten().any(|e| e == Entree::Raid));
    }

    #[test]
    fn sans_icone_ni_emoji() {
        let d = Droits { icone: false, emojis: false, ..plein() };
        let s = sections(&d, false);
        assert_eq!(ids(&s).last().unwrap(), &vec![Entree::CopierId]);
        assert!(s.iter().all(|x| x.contenu != Contenu::Emojis));
    }

    #[test]
    fn demandes_grisees_quand_les_mp_sont_coupes() {
        let trouve = |d: &Droits| {
            sections(d, false).into_iter().find_map(|s| if let Contenu::Lignes(l) = s.contenu { l.into_iter().find(|l| l.id == Entree::Demandes) } else { None }).unwrap()
        };
        assert!(!trouve(&plein()).grise);
        assert!(trouve(&Droits { mp: false, ..plein() }).grise);
    }

    #[test]
    fn interrupteur_muets_suit_l_etat_local() {
        let etat = |m: bool| sections(&plein(), m).into_iter().find_map(|s| if let Contenu::Lignes(l) = s.contenu { l.into_iter().find(|l| l.id == Entree::MasquerMuets) } else { None }).unwrap().interr;
        assert_eq!(etat(true), Some(true));
        assert_eq!(etat(false), Some(false));
    }

    #[test]
    fn pas_de_requete_pour_les_entrees_bientot() {
        for s in sections(&plein(), false) {
            if let Contenu::Lignes(ls) = s.contenu {
                for l in ls.iter().filter(|l| l.bientot) { assert!(matches!(action(l), GA::Bientot(_)), "{:?}", l.id); }
            }
        }
    }

    #[test]
    fn dimensions_depliables() {
        let d = dimensions(1500.0, 700.0, 28.0, 12.0);
        assert!(d.mi < d.plein);
        assert_eq!(d.mi, 700.0 * PART_MI);
        let petit = dimensions(200.0, 700.0, 28.0, 12.0);
        assert_eq!(petit.mi, petit.plein);
    }

    #[test]
    fn interrupteurs_reflètent_l_etat_reel_et_sont_actifs() {
        let d = Droits { mp: false, demandes: true, tous: true, ..plein() };
        let ls: Vec<Ligne> = sections(&d, false).into_iter().flat_map(|s| match s.contenu { Contenu::Lignes(l) => l, _ => vec![] }).collect();
        let l = |e: Entree| ls.iter().find(|x| x.id == e).unwrap().clone();
        assert_eq!(l(Entree::MontrerTous).interr, Some(true));
        assert_eq!(l(Entree::Mp).interr, Some(false));
        assert_eq!(l(Entree::Demandes).interr, Some(true));
        for e in [Entree::MontrerTous, Entree::Mp, Entree::Demandes] { assert!(!l(e).bientot); }
        assert!(matches!(action(&l(Entree::Mp)), GA::Interrupteur(5)));
        // demandes grisées (non actionnables) quand les MP sont coupés
        assert!(matches!(action(&l(Entree::Demandes)), GA::Neutral));
    }

    #[test]
    fn bascule_du_drapeau_montrer_tous() {
        assert_eq!(FLAG_MONTRER_TOUS, 8192);
        assert_eq!((FLAG_MONTRER_TOUS | 1) ^ FLAG_MONTRER_TOUS, 1);
    }
}
