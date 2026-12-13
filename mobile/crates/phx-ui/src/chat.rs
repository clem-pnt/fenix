//! Écran de conversation Ignis : bulles groupées par auteur (les siennes à droite sur fond teinté),
//! réponse citée au-dessus de la bulle, réactions en pastilles, indicateur « écrit… » et barre de
//! saisie (« + », champ arrondi avec émoji, envoi en dégradé). Placement par lignes de base.
use super::*;
use skia_safe::{Paint, PaintStyle, Point};

const EPHEMERE_H: f32 = 24.0;
/// Hauteur d'une ligne de plus quand « Rejeter le message » passe à la ligne.
const EPHEMERE_LIGNE: f32 = 20.0;
const EPHEMERE_TXT: &str = "Toi seul(e) peux voir celui-ci \u{2014}";
const EPHEMERE_LIEN: &str = "Rejeter le message";
const ECRIT_H: f32 = 22.0;       // bande de l'indicateur de saisie
const HEADER_H: f32 = 58.0;
const AVATAR_X: f32 = 12.0;
const AVATAR: f32 = 32.0;
/// Début de la colonne des bulles (après l'avatar et 9 dp d'écart).
const CONTENT_X: f32 = 53.0;
/// Marges intérieures d'une bulle.
const BUB_PX: f32 = 12.0;
const BUB_PY: f32 = 8.0;
const TEXT_X: f32 = CONTENT_X + BUB_PX;
const BUB_R: f32 = 18.0;
const BUB_R_LIE: f32 = 6.0;
const RIGHT_PAD: f32 = 12.0;
const TEXT_SIZE: f32 = 15.0;
const LH: f32 = 21.5;          // interligne du texte des messages (15 sp)
const DESC: f32 = 5.5;         // marge sous la dernière ligne de base
const ASC: f32 = 16.0;         // haut de la ligne -> ligne de base
const GROUP_TOP: f32 = 10.0;   // écart avant un nouveau groupe
const SUITE_TOP: f32 = 3.0;    // écart entre deux bulles d'un même groupe
const NAME_H: f32 = 17.0;      // ligne du pseudo
const REPLY_H: f32 = 20.0;     // ligne de la réponse citée
const DAY_LINE: f32 = 22.0;    // bas du message précédent -> trait du séparateur
const DAY_H: f32 = 34.0;
const IMG_R: f32 = 16.0;

// barre d'écriture : « + » (44, rayon 15), champ (rayon 22, hauteur 44 sur une ligne), envoi (44, dégradé)
const COMPO_BTN: f32 = 44.0;
const COMPO_R: f32 = 22.0;
const COMPO_MIN_H: f32 = 44.0;
const COMPO_LH: f32 = 21.0;        // interligne du texte saisi
const COMPO_PAD_TOP: f32 = 11.0;   // haut du champ -> haut de la première ligne (multiligne)
const COMPO_PAD_BOT: f32 = 12.0;   // bas de la dernière ligne -> bas du champ (multiligne)
const COMPO_MAX_LINES: usize = 7;
const COMPO_FIELD_X: f32 = 10.0 + COMPO_BTN + 8.0 + 15.0;

pub(crate) struct ComposerMetrics { pub pill_h: f32, pub has_text: bool, pub fw: f32, pub lines: usize, pub para: Option<Paragraph> }



pub(crate) enum Item {
    Text { p: Paragraph, x: f32, top: f32 },
    /// Zones tactiles des liens d'un paragraphe (relatives au haut du message) : URL.
    Links { rects: Vec<(Rect, String)> },
    /// Spoilers masqués : zone tactile (rect, clé) qui les révèle.
    Reveal { rects: Vec<(Rect, u64)> },
    Bullet { x: f32, cy: f32 },
    Code { p: Paragraph, r: Rect },
    Bar { x: f32, top: f32, h: f32 },
    Image { url: String, r: Rect, spoiler: Option<u64> },
    Reaction { r: Rect, url: Option<String>, emoji: String, count: u32, me: bool },
    /// Parties riches (msgparts.rs).
    Part(super::msgparts::Part),
}

pub(crate) struct BlState { last_bl: Option<f32>, next_bl: f32, prev_kind: u8, extra: f32 }

/// Premier segment du spoiler contenant le segment `ri` (un spoiler = segments consécutifs).
pub(crate) fn spoiler_group(runs: &[markdown::Run], ri: usize) -> usize {
    let mut g = ri;
    while g > 0 && runs[g - 1].flags.spoiler { g -= 1; }
    g
}

pub(crate) struct MsgLayout2 {
    pub height: f32,
    header: bool,
    name_bl: f32,
    day_line: Option<(f32, String)>,
    reply_bl: Option<f32>,
    items: Vec<Item>,
    /// Message à moi : à droite, sans avatar ni pseudo, bulle teintée.
    mine: bool,
    /// Bulle du texte (relative au haut du message, avant décalage).
    bubble: Option<Rect>,
    /// Les `n_text` premiers éléments sont dans la bulle ; décalages horizontaux (messages à droite).
    n_text: usize,
    dx_text: f32,
    dx_rest: f32,
}

impl MsgLayout2 {
    fn vide(height: f32, header: bool) -> Self {
        MsgLayout2 { height, header, name_bl: 0.0, day_line: None, reply_bl: None, items: vec![], mine: false, bubble: None, n_text: 0, dx_text: 0.0, dx_rest: 0.0 }
    }
}

/// Bord droit d'un élément mis en page (alignement à droite des messages à moi).
fn droite(it: &Item) -> f32 {
    use super::msgparts::Part as P;
    match it {
        Item::Text { p, x, .. } => x + p.longest_line(),
        Item::Code { r, .. } | Item::Image { r, .. } | Item::Reaction { r, .. } => r.right,
        Item::Bar { x, .. } => x + 4.0,
        Item::Bullet { x, .. } => x + 5.0,
        Item::Links { .. } | Item::Reveal { .. } => 0.0,
        Item::Part(p) => match p {
            P::Para { p, x, .. } => x + p.longest_line(),
            P::Fill { r, .. } | P::Stroke { r, .. } | P::Radii { r, .. } | P::Image { r, .. } | P::Gifv { r, .. } | P::Sticker { r, .. } | P::Wave { r, .. } | P::Hit { r, .. } => r.right,
            P::Circle { cx, r, .. } => cx + r,
            P::Icon { x, size, .. } => x + size,
            P::Media(m) => match m {
                super::media::MP::Tap { r, .. } | super::media::MP::Play { r, .. } | super::media::MP::Open { r, .. } | super::media::MP::Voice { r, .. } => r.right,
                super::media::MP::Audio { card, .. } => card.right,
            },
        },
    }
}

impl App {
    /// Image d'une pièce jointe, servie par l'instance.
    pub(crate) fn media_url(&self, a: &Attachment) -> String {
        self.local_url(&a.url).unwrap_or_default()
    }

    fn display_name_style(&self, size: f32) -> Style { self.st(size, 600, "text-strong") }

    /// Largeur de l'étiquette « APP » (coche des bots vérifiés comprise).
    pub(crate) fn app_tag_w(&self, u: &User) -> f32 {
        let (tw, _) = ui::measure(&self.text, if u.system { "OFFICIEL" } else { "APP" }, Style::new(12.0, 700, Color::WHITE));
        tw + 10.0 + if u.system || u.public_flags & (1 << 16) != 0 { 12.0 } else { 0.0 }
    }

    /// Étiquette « APP » (pastille de marque, texte blanc gras, coche si bot vérifié) ; renvoie sa largeur.
    pub(crate) fn app_tag(&self, c: &Canvas, u: &User, x: f32, baseline: f32) -> f32 {
        let w = self.app_tag_w(u);
        let r = Rect::from_xywh(x, baseline - 16.0, w, 20.0);
        ui::rrect(c, r, 4.0, self.theme.c("background-brand"));
        let mut tx = x + 5.0;
        if u.system || u.public_flags & (1 << 16) != 0 {
            self.icons.draw(c, "CheckmarkSmallBoldIcon", tx - 1.5, r.center_y() - 7.0, 14.0, Color::WHITE);
            tx += 12.0;
        }
        ui::label_bl(c, &self.text, if u.system { "OFFICIEL" } else { "APP" }, tx, r.bottom - 5.5, Style::new(12.0, 700, Color::WHITE), 60.0);
        w
    }

    /// Pseudo ; renvoie la largeur dessinée.
    pub(crate) fn draw_display_name(&self, c: &Canvas, u: &User, x: f32, baseline: f32, size: f32, max_w: f32) -> f32 {
        let st = self.display_name_style(size);
        let p = text::simple(&self.text, u.display_name(), st, max_w.max(1.0), Some(1), TextAlign::Left);
        let w = p.longest_line().min(max_w);
        p.paint(c, Point::new(x, baseline - p.alphabetic_baseline()));
        w
    }

    /// Zones tactiles des liens (http/https) d'un paragraphe posé en (x, top).
    fn link_zones(items: &mut Vec<Item>, p: &Paragraph, runs: &[markdown::Run], spans: &[(usize, usize)], x: f32, top: f32) {
        let mut rects = vec![];
        for (r, (a, b)) in runs.iter().zip(spans) {
            let markdown::RunKind::Link(u) = &r.kind else { continue };
            if r.flags.spoiler { continue; }
            for tb in p.get_rects_for_range(*a..*b, skia_safe::textlayout::RectHeightStyle::Tight, skia_safe::textlayout::RectWidthStyle::Tight) {
                rects.push((tb.rect.with_offset((x, top)), u.clone()));
            }
        }
        if !rects.is_empty() { items.push(Item::Links { rects }); }
    }

    fn para_last_baseline(p: &Paragraph) -> f32 {
        p.get_line_metrics().last().map(|l| l.baseline as f32).unwrap_or(p.alphabetic_baseline())
    }

    /// Zones tactiles d'un paragraphe : liens, et spoilers masqués (masque gris arrondi + toucher = révéler).
    fn zones(&self, items: &mut Vec<Item>, p: &Paragraph, runs: &[markdown::Run], spans: &[(usize, usize)], x: f32, top: f32, key: u64) {
        Self::link_zones(items, p, runs, spans, x, top);
        let mut rects: Vec<(Rect, u64)> = vec![];
        for (ri, (r, (a, b))) in runs.iter().zip(spans).enumerate() {
            if !r.flags.spoiler { continue; }
            let k = key ^ spoiler_group(runs, ri) as u64;
            if self.revealed.contains(&k) { continue; }
            for tb in p.get_rects_for_range(*a..*b, skia_safe::textlayout::RectHeightStyle::Tight, skia_safe::textlayout::RectWidthStyle::Tight) {
                let rc = tb.rect.with_offset((x, top));
                match rects.last_mut() {
                    // même ligne et jointif : un seul masque
                    Some((l, lk)) if *lk == k && (l.top - rc.top).abs() < 1.0 && (l.bottom - rc.bottom).abs() < 1.0 && rc.left <= l.right + 1.5 => { l.right = l.right.max(rc.right); }
                    _ => rects.push((rc, k)),
                }
            }
        }
        if rects.is_empty() { return; }
        let col = self.theme.c("spoiler-hidden-background");
        for (r, _) in &rects { items.push(Item::Part(super::msgparts::Part::Fill { r: r.with_outset((0.5, 0.5)), radius: 4.0, color: col })); }
        items.push(Item::Reveal { rects });
    }

    /// Met en page une suite de blocs Markdown à partir de l'abscisse `x` (récursif pour les citations).
    fn layout_blocks(&self, blocks: &[markdown::Block], x: f32, width: f32, key0: u64, base: Style, items: &mut Vec<Item>, bs: &mut BlState) {
        for (bi, b) in blocks.iter().enumerate() {
            let k = key0.wrapping_add(bi as u64 * 1000);
            match b {
                markdown::Block::Para(r) | markdown::Block::Heading(_, r) | markdown::Block::Subtext(r) => {
                    if r.iter().all(|y| y.text.trim().is_empty() && y.kind == markdown::RunKind::Text) { continue; }
                    let mut st = base;
                    if let markdown::Block::Heading(l, _) = b { st.size = match l { 1 => 24.0, 2 => 20.0, _ => 16.0 }; st.weight = 700; st.line_height = st.size * 1.375; }
                    if let markdown::Block::Subtext(_) = b { st.size = 12.0; st.line_height = 16.0; st.color = self.theme.c("text-muted"); }
                    let ex = std::mem::take(&mut bs.extra);
                    let (p, spans) = self.runs_para_spans(r, st, width, k);
                    // emoji seul « jumbo » : la ligne est plus haute, la ligne de base descend d'autant (sinon l'image chevauche le texte du dessus)
                    let jumbo_dy = if super::msgparts::emoji_jumbo(r) { (p.height() - LH).max(0.0) * 0.8 } else { 0.0 };
                    let bl = jumbo_dy + if let Some(l) = bs.last_bl { l + LH + ex + if bs.prev_kind == 2 { 4.7 } else { 0.0 } } else { bs.next_bl + ex };
                    let top = bl - p.alphabetic_baseline();
                    bs.last_bl = Some(top + Self::para_last_baseline(&p));
                    // emoji seul « jumbo » : l'image dépasse sous la ligne de base, la hauteur du message doit l'inclure
                    if super::msgparts::emoji_jumbo(r) { bs.last_bl = bs.last_bl.map(|l| l.max(top + p.height() - DESC)); }
                    self.zones(items, &p, r, &spans, x, top, k);
                    items.push(Item::Text { p, x, top });
                    // espace sous les titres, mesuré sur l'officiel (# +19, ## +14, ### +5,5 dp)
                    if let markdown::Block::Heading(l, _) = b { bs.extra = match l { 1 => 19.0, 2 => 14.0, _ => 5.5 }; }
                    bs.prev_kind = 1;
                }
                markdown::Block::List { ordered, depth, runs } => {
                    let ind = 12.2 + *depth as f32 * 16.0;
                    let ex = std::mem::take(&mut bs.extra);
                    let bl = if let Some(l) = bs.last_bl { l + LH + ex + if bs.prev_kind == 1 { 4.7 } else { 0.0 } } else { bs.next_bl };
                    let mut rr = vec![];
                    if let Some(n) = ordered { rr.push(markdown::Run { text: format!("{n}. "), flags: Default::default(), kind: markdown::RunKind::Text }); }
                    rr.extend(runs.iter().cloned());
                    let (p, spans) = self.runs_para_spans(&rr, base, width - ind, k);
                    let top = bl - p.alphabetic_baseline();
                    self.zones(items, &p, &rr, &spans, x + ind, top, k);
                    if ordered.is_none() { items.push(Item::Bullet { x: x + 1.9 + *depth as f32 * 16.0, cy: bl - 4.5 }); }
                    bs.last_bl = Some(top + Self::para_last_baseline(&p));
                    items.push(Item::Text { p, x: x + ind, top });
                    bs.prev_kind = 2;
                }
                markdown::Block::Code { lang, text: t } => {
                    let mut st = Style::new(14.0, 400, self.theme.c("text-default")).lh(18.0); st.mono = true;
                    let p = self.code_para(lang, t, st, width - 16.0);
                    let top = bs.last_bl.map(|l| l + DESC + 4.0).unwrap_or(bs.next_bl - 16.0);
                    let r = Rect::from_xywh(x, top, width, p.height() + 16.0);
                    bs.last_bl = Some(r.bottom - DESC + 2.0);
                    items.push(Item::Code { p, r });
                    bs.prev_kind = 3;
                }
                markdown::Block::Quote(inner) => {
                    // citation : barre à gauche, blocs intérieurs décalés (récursif)
                    let first_bl = bs.last_bl.map(|l| l + LH).unwrap_or(bs.next_bl);
                    let at = items.len();
                    self.layout_blocks(inner, x + 16.0, width - 16.0, k ^ 7, base, items, bs);
                    if let Some(lbl) = bs.last_bl.filter(|l| *l >= first_bl) {
                        items.insert(at, Item::Bar { x, top: first_bl - 17.0, h: lbl - first_bl + 22.0 });
                    }
                    bs.prev_kind = 4;
                }
            }
        }
    }

    /// Paragraphe d'un bloc de code, coloré si le langage est connu.
    fn code_para(&self, lang: &str, t: &str, st: Style, width: f32) -> Paragraph {
        use crate::highlight::Tok;
        if !crate::highlight::known(lang) { return text::simple(&self.text, t, st, width, None, TextAlign::Left); }
        let mut ps = text::para_style(TextAlign::Left, None);
        ps.set_text_style(&st.to_skia());
        let mut b = ParagraphBuilder::new(&ps, &self.text.fc);
        for (tok, seg) in crate::highlight::highlight(lang, t) {
            // palette proche du thème sombre officiel (GitHub sombre)
            let col = match tok {
                Tok::Plain => st.color,
                Tok::Keyword => Color::from_rgb(0xff, 0x7b, 0x72),
                Tok::Str => Color::from_rgb(0xa5, 0xd6, 0xff),
                Tok::Num => Color::from_rgb(0x79, 0xc0, 0xff),
                Tok::Comment => Color::from_rgb(0x8b, 0x94, 0x9e),
                Tok::Func => Color::from_rgb(0xd2, 0xa8, 0xff),
                Tok::Type => Color::from_rgb(0xff, 0xa6, 0x57),
                Tok::Attr => Color::from_rgb(0x7e, 0xe7, 0x87),
                Tok::Add => Color::from_rgb(0x7e, 0xe7, 0x87),
                Tok::Del => Color::from_rgb(0xff, 0xa1, 0x98),
                Tok::Hunk => Color::from_rgb(0x79, 0xc0, 0xff),
            };
            let mut s2 = st; s2.color = col;
            if tok == Tok::Comment { s2.italic = true; }
            b.push_style(&s2.to_skia());
            b.add_text(&seg);
            b.pop();
        }
        let mut p = b.build();
        p.layout(width);
        p
    }

    /// Mise en page d'un message : positions relatives au haut du bloc. `header` : premier message d'un groupe.
    pub(crate) fn layout_msg2(&self, m: &Message, header: bool, day_sep: Option<String>, width: f32, _cont_first_bl: f32) -> MsgLayout2 {
        let mut items = vec![];
        let mut y0 = 0.0;
        let mut day_line = None;
        if let Some(d) = day_sep { day_line = Some((DAY_LINE, d)); y0 = DAY_LINE + DAY_H / 2.0; }
        super::msgparts::emoji_reset();
        if super::msgparts::is_system(m.kind) {
            let (items, height) = self.layout_system(m, y0, width);
            let mut l = MsgLayout2::vide(height, false);
            l.day_line = day_line; l.items = items;
            return l;
        }
        let mine = self.store.me.as_ref().map(|u| u.id == m.author.id).unwrap_or(false);
        // colonne : 78 % de l'écran au plus ; le texte est dans la bulle
        let col_w = width.min(self.w * 0.78).max(80.0);
        let text_w = col_w - 2.0 * BUB_PX;
        let mut cur = y0 + if header { GROUP_TOP } else { SUITE_TOP };
        let mut name_bl = cur;
        if header && !mine { name_bl = cur + 12.5; cur += NAME_H + 2.0; }
        let mut reply_bl = None;
        if header && (m.referenced_message.is_some() || m.commande().is_some()) { reply_bl = Some(cur + 13.5); cur += REPLY_H + 2.0; }
        let next_bl = cur + BUB_PY + ASC;
        let base = Style::new(TEXT_SIZE, 400, self.theme.c(if mine { "ig-text" } else { "ig-soft" })).lh(LH / text::font_scale());
        let chargement = format!("{} réfléchit…", m.author.display_name());
        let blocks = if link_only_media(m) { vec![] } else { markdown::parse(if m.flags & 128 != 0 { &chargement } else { &m.content }) };
        let mut bs = BlState { last_bl: None, next_bl, prev_kind: 0, extra: 0.0 };
        self.layout_blocks(&blocks, TEXT_X, text_w, m.id.0.wrapping_mul(31), base, &mut items, &mut bs);
        let mut last_bl = bs.last_bl;
        if m.edited_timestamp.is_some() && last_bl.is_some() {
            let st = self.st(11.0, 400, "text-muted");
            let p = text::simple(&self.text, "(modifié)", st, text_w, Some(1), TextAlign::Left);
            let bl = last_bl.map(|l| l + 16.0).unwrap_or(next_bl);
            items.push(Item::Text { top: bl - p.alphabetic_baseline(), p, x: TEXT_X });
            last_bl = Some(bl);
        }
        // bulle autour du texte (et de ses emojis personnalisés)
        let mut bottom = cur;
        let mut bubble = None;
        if let Some(l) = last_bl {
            let right = items.iter().map(droite).fold(TEXT_X, f32::max).min(TEXT_X + text_w);
            let r = Rect::from_ltrb(CONTENT_X, cur, right + BUB_PX, l + DESC + BUB_PY);
            bottom = r.bottom;
            bubble = Some(r);
        }
        let emoji = self.emoji_parts_from_items(&items);
        items.extend(emoji.into_iter().map(Item::Part));
        let n_text = items.len();
        // pièces jointes images, sous la bulle
        for a in &m.attachments {
            let is_img = a.content_type.as_deref().map(|t| t.starts_with("image/")).unwrap_or(false);
            // autres fichiers : cartes dessinées par msgparts.rs (layout_rich)
            if !is_img { continue; }
            let (iw, ih) = (a.width.filter(|v| *v > 0).unwrap_or(400) as f32, a.height.filter(|v| *v > 0).unwrap_or(300) as f32);
            let maxw = col_w.min(self.w - CONTENT_X - RIGHT_PAD).max(1.0);
            let s = (maxw / iw).min(320.0 / ih);
            let top = if bottom == cur { cur } else { bottom + 4.0 };
            let r = Rect::from_xywh(CONTENT_X, top, iw * s, ih * s);
            let spoiler = (a.flags & 8 != 0 || a.filename.starts_with("SPOILER_")).then_some(a.id.0 ^ 0x5B01_1E12);
            items.push(Item::Image { url: self.media_url(a), r, spoiler });
            bottom = r.bottom;
        }
        // fichiers, transferts, embeds, stickers, sondage (msgparts.rs)
        let mut parts = vec![];
        bottom = self.layout_rich(m, false, f32::MIN, bottom, col_w, &mut parts);
        items.extend(parts.into_iter().map(Item::Part));
        // réactions en pastilles
        if !m.reactions.is_empty() {
            let mut rx = CONTENT_X; let mut ry = bottom + 5.0;
            for r in &m.reactions {
                // émoji perso : forme `nom:id` de la route de réaction (le libellé n'est dessiné que sans image)
                let label = match r.emoji.id { Some(id) => format!("{}:{}", r.emoji.name.as_deref().unwrap_or("_"), id.0), None => r.emoji.name.clone().unwrap_or_default() };
                let (cw, _) = ui::measure(&self.text, &r.count.to_string(), self.st(12.0, 700, "reaction-text-default"));
                let rw = 8.0 + 16.0 + 4.0 + cw + 9.0;
                if rx + rw > CONTENT_X + col_w && rx > CONTENT_X { rx = CONTENT_X; ry += 30.0; }
                items.push(Item::Reaction { r: Rect::from_xywh(rx, ry, rw, 26.0), url: r.emoji.id.map(|id| self.emoji_url(id, r.emoji.animated)), emoji: label, count: r.count, me: r.me });
                rx += rw + 5.0;
            }
            bottom = ry + 26.0;
        }
        if header && !mine && bottom < name_bl + DESC { bottom = name_bl + DESC; }
        // « Seul toi peux voir ceci • Ignorer le message » sous les réponses éphémères
        if m.flags & msg_flags::EPHEMERAL != 0 { bottom += 4.0 + EPHEMERE_H + if self.ephemere_double() { EPHEMERE_LIGNE } else { 0.0 }; }
        // à moi : bulle et reste alignés à droite, chacun pour soi
        let bord = self.w - RIGHT_PAD;
        let (mut dx_text, mut dx_rest) = (0.0, 0.0);
        if mine {
            if let Some(b) = bubble { dx_text = bord - b.right; }
            let r = items[n_text..].iter().map(droite).fold(0.0, f32::max);
            if r > 0.0 { dx_rest = (bord - r).max(0.0); }
        }
        MsgLayout2 { height: bottom, header, name_bl, day_line, reply_bl, items, mine, bubble, n_text, dx_text, dx_rest }
    }

    /// Nom affiché dans la ligne de réponse : « @Nom » si la réponse mentionne (ping) l'auteur du message cité.
    pub(crate) fn nom_reponse(auteur: &User, mentions: &[User]) -> String {
        let ping = mentions.iter().any(|u| u.id == auteur.id);
        format!("{}{}", if ping { "@" } else { "" }, auteur.display_name())
    }

    /// Runs de l'aperçu d'une réponse : première ligne non vide en markdown ; les emojis personnalisés
    /// deviennent « :nom: » (l'aperçu n'a pas d'emplacement d'image).
    pub(crate) fn runs_apercu(content: &str) -> Vec<markdown::Run> {
        let ligne = content.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
        markdown::inline(ligne).into_iter().map(|mut r| {
            if let markdown::RunKind::CustomEmoji { name, .. } = &r.kind { r.text = format!(":{name}:"); r.kind = markdown::RunKind::Text; }
            r
        }).collect()
    }

    /// « Rejeter le message » ne tient pas sur la ligne du texte : il passe à la ligne.
    fn ephemere_double(&self) -> bool {
        let (a, _) = ui::measure(&self.text, EPHEMERE_TXT, self.st(14.0, 400, "text-muted"));
        let (b, _) = ui::measure(&self.text, EPHEMERE_LIEN, self.st(14.0, 400, "text-link"));
        CONTENT_X + 24.0 + a + 5.0 + b > self.w - 40.0
    }

    /// Le message me concerne-t-il (mention, @everyone, rôle, éphémère) : bulle surlignée.
    fn me_concerne_ici(&self, m: &Message) -> bool {
        let Some(me) = self.store.me.as_ref().map(|u| u.id) else { return false };
        let gid = m.guild_id.or_else(|| self.store.channel(m.channel_id).and_then(|c| c.guild_id));
        let roles: Vec<Id> = gid.and_then(|g| self.store.guild(g))
            .and_then(|g| g.members.iter().find(|x| x.user.as_ref().map(|u| u.id) == Some(me)))
            .map(|x| x.roles.clone()).unwrap_or_default();
        // supposé : un serveur qui supprime @everyone/@here ne surligne pas non plus
        let everyone_ok = gid.map(|g| !self.store.suppress_everyone.contains(&g)).unwrap_or(true);
        me_concerne(m, me, &roles, everyone_ok)
    }

    /// Bulle du texte : teintée (à moi), surlignée (mention) ou neutre ; coins liés dans un groupe.
    fn dessiner_bulle(&self, c: &Canvas, l: &MsgLayout2, m: &Message, y: f32, suite: bool) {
        let Some(b) = l.bubble else { return };
        let r = b.with_offset((l.dx_text, y));
        let (haut, bas) = (if l.header { BUB_R } else { BUB_R_LIE }, if suite { BUB_R_LIE } else { BUB_R });
        // coins : haut-gauche, haut-droit, bas-droit, bas-gauche ; côté auteur liés
        let radii = if l.mine { [BUB_R, haut, bas, BUB_R] } else { [haut, BUB_R, BUB_R, bas] };
        let rr = skia_safe::RRect::new_rect_radii(r, &radii.map(|v| skia_safe::Vector::new(v, v)));
        let mention = !l.mine && self.me_concerne_ici(m);
        let mut p = Paint::default(); p.set_anti_alias(true);
        if l.mine {
            let (cols, pos) = self.theme.mine();
            c.draw_rrect(rr, &ui::grad_paint(r, &cols, &pos));
        } else {
            p.set_color(self.theme.c(if mention { "ig-mention" } else { "ig-surface2" }));
            c.draw_rrect(rr, &p);
        }
        let mut t = Paint::default(); t.set_anti_alias(true); t.set_style(PaintStyle::Stroke); t.set_stroke_width(1.0);
        t.set_color(if l.mine { self.theme.c("ig-mine-line") } else { self.theme.c("ig-line") });
        c.draw_rrect(rr.with_inset((0.5, 0.5)), &t);
        if mention {
            // barre d'accent intérieure à gauche
            c.save();
            c.clip_rrect(rr, None, true);
            ui::fill(c, Rect::from_xywh(r.left, r.top, 3.0, r.height()), self.theme.c("ig-accent"));
            c.restore();
        }
    }

    pub(crate) fn paint_msg2(&mut self, c: &Canvas, l: &MsgLayout2, m: &Message, y: f32, pending: bool, suite: bool) {
        let w = self.w;
        if let Some((ly, d)) = &l.day_line {
            let st = self.st(11.5, 600, "text-muted");
            let (tw, _) = ui::measure(&self.text, d, st);
            let cy = y + ly;
            let lc = self.theme.c("ig-line");
            ui::fill(c, Rect::from_xywh(12.0, cy, (w - tw) / 2.0 - 10.0 - 12.0, 1.0), lc);
            ui::fill(c, Rect::from_xywh((w + tw) / 2.0 + 10.0, cy, (w - tw) / 2.0 - 10.0 - 12.0, 1.0), lc);
            ui::label_bl(c, &self.text, d, (w - tw) / 2.0, cy + 4.5, st, tw + 2.0);
        }
        if pending { c.save_layer_alpha(None, 128); }
        let rx = if l.mine { l.bubble.map(|b| b.left + l.dx_text).unwrap_or(w * 0.3) } else { CONTENT_X } + 4.0;
        if let (Some(rbl), Some(r)) = (l.reply_bl, m.referenced_message.as_ref()) {
            // réponse citée : flèche, mini-avatar, nom et début du message cité, sur une ligne
            let by = y + rbl;
            let ic = if self.icons.has("ArrowAngleRightUpIcon") { "ArrowAngleRightUpIcon" } else { "ArrowAngleLeftUpIcon" };
            self.icons.draw(c, ic, rx, by - 11.0, 13.0, self.theme.c("ig-muted"));
            let ra = r.author.clone();
            self.avatar(c, &ra, rx + 18.0, by - 12.0, 16.0, false);
            let nom = Self::nom_reponse(&ra, &m.mentions);
            let nw = ui::label_bl(c, &self.text, &nom, rx + 39.0, by, self.st(12.0, 600, "text-subtle"), 110.0);
            let x = rx + 39.0 + nw + 5.0;
            let runs = Self::runs_apercu(&r.content);
            let (p, _) = self.runs_para_max(&runs, self.st(12.0, 400, "text-muted"), (w.min(rx + 270.0) - x - RIGHT_PAD).max(1.0), r.id.0 ^ 0x4E9, Some(1));
            p.paint(c, Point::new(x, by - p.alphabetic_baseline()));
        }
        if let (Some(rbl), None, Some(ci)) = (l.reply_bl, m.referenced_message.as_ref(), m.commande()) {
            // « X a utilisé /commande » : même ligne que la réponse citée
            let by = y + rbl;
            let ua = ci.user.clone().map(|u| self.store.users.get(&u.id).cloned().unwrap_or(u)).unwrap_or_default();
            self.avatar(c, &ua, rx, by - 12.0, 16.0, false);
            let nw = ui::label_bl(c, &self.text, ua.display_name(), rx + 21.0, by, self.st(12.0, 600, "text-subtle"), 120.0);
            let mut x = rx + 21.0 + nw + 4.0;
            x += ui::label_bl(c, &self.text, "a utilisé", x, by, self.st(12.0, 400, "text-muted"), w - x - RIGHT_PAD) + 5.0;
            if !ci.name.is_empty() {
                let st = self.st(12.0, 700, "ig-accent");
                let (tw, _) = ui::measure(&self.text, &ci.name, st);
                let pw = (tw + 28.0).min(w - x - RIGHT_PAD).max(30.0);
                let pr = Rect::from_xywh(x, by - 13.5, pw, 19.0);
                ui::rrect(c, pr, 9.5, self.theme.c("ig-mention"));
                self.icons.draw(c, "AppsIcon", pr.left + 6.0, pr.top + 3.0, 13.0, self.theme.c("ig-accent"));
                ui::label_bl(c, &self.text, &ci.name, pr.left + 22.0, by, st, pw - 25.0);
            }
        }
        if m.flags & msg_flags::EPHEMERAL != 0 {
            let double = self.ephemere_double();
            let fy = y + l.height - EPHEMERE_H - if double { EPHEMERE_LIGNE } else { 0.0 };
            if self.icons.has("EyeIcon") { self.icons.draw(c, "EyeIcon", CONTENT_X, fy + 2.0, 16.0, self.theme.c("text-muted")); }
            let x0 = CONTENT_X + 22.0;
            let st = self.st(12.5, 400, "text-muted");
            let w1 = ui::label_vc(c, &self.text, EPHEMERE_TXT, x0, fy, 20.0, st, w - x0 - 40.0);
            let (lx, ly) = if double { (x0, fy + EPHEMERE_LIGNE) } else { (x0 + w1 + 5.0, fy) };
            let w2 = ui::label_vc(c, &self.text, EPHEMERE_LIEN, lx, ly, 20.0, self.st(12.5, 600, "ig-accent"), w - lx - 40.0);
            self.hits.push((Rect::from_xywh(lx - 6.0, ly - 6.0, w2 + 12.0, 32.0), Action::Ignorer(m.channel_id, m.id)));
        }
        if l.header && !l.mine {
            let u = m.author.clone();
            let nb = y + l.name_bl;
            self.avatar(c, &u, AVATAR_X, nb - 11.5, AVATAR, false);
            // l'heure et les étiquettes restent lisibles : c'est le pseudo qui est tronqué
            let ts = if m.timestamp.is_empty() { self.clock.message_stamp(self.clock.now) } else { self.clock.message_stamp(time::parse_iso(&m.timestamp).unwrap_or(0)) };
            let (tsw, _) = ui::measure(&self.text, &ts, self.st(11.0, 500, "text-muted"));
            let reserve = tsw + 7.0 + if u.a_etiquette() { self.app_tag_w(&u) + 4.0 } else { 0.0 };
            let name_max = (w - CONTENT_X - RIGHT_PAD - reserve).clamp(40.0, w * 0.5);
            let nw = self.draw_display_name(c, &u, CONTENT_X + 4.0, nb, 13.0, name_max);
            // avatar et pseudo : feuille de profil
            let pa = Action::Profile(profile::PA::Open(u.id, m.guild_id));
            self.hits.push((Rect::from_xywh(AVATAR_X - 4.0, nb - 16.0, 40.0, 40.0), pa.clone()));
            self.hits.push((Rect::from_xywh(CONTENT_X, nb - 14.0, nw + 8.0, 20.0), pa));
            let mut x = CONTENT_X + 4.0 + nw + 7.0;
            if u.a_etiquette() {
                x += self.app_tag(c, &u, x, nb) + 4.0;
            }
            ui::label_bl(c, &self.text, &ts, x, nb, self.st(11.0, 500, "text-muted"), w - x - RIGHT_PAD);
        }
        self.dessiner_bulle(c, l, m, y, suite);
        self.media.cur = Some((m.channel_id, m.id));
        for (i, it) in l.items.iter().enumerate() {
            let dx = if i < l.n_text { l.dx_text } else { l.dx_rest };
            if dx != 0.0 { c.save(); c.translate((dx, 0.0)); }
            match it {
                Item::Text { p, x, top } => p.paint(c, Point::new(*x, y + top)),
                Item::Links { rects } => {
                    for (r, u) in rects { self.hits.push((r.with_offset((0.0, y)), Action::Ct(pins::CtAction::OpenLink(u.clone())))); }
                }
                Item::Reveal { rects } => {
                    for (r, k) in rects { self.hits.push((r.with_offset((0.0, y)), Action::RevealSpoiler(*k))); }
                }
                Item::Bullet { x, cy } => ui::circle(c, x + 2.5, y + cy, 2.2, self.theme.c("ig-soft")),
                Item::Code { p, r } => {
                    let r = r.with_offset((0.0, y));
                    ui::rrect(c, r, 10.0, self.theme.c("ig-bg"));
                    ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), 10.0, 1.0, self.theme.c("ig-line"));
                    p.paint(c, Point::new(r.left + 8.0, r.top + 8.0));
                }
                Item::Bar { x, top, h } => ui::rrect(c, Rect::from_xywh(*x, y + top, 3.0, *h), 1.5, self.theme.c("ig-accent")),
                Item::Image { url, r, spoiler } => {
                    let r = r.with_offset((0.0, y));
                    let masque = spoiler.filter(|k| !self.revealed.contains(k));
                    if let Some(k) = masque {
                        // aplat opaque arrondi + pastille « SPOILER » ; toucher = révéler
                        ui::rrect(c, r, IMG_R, self.theme.c("ig-hover"));
                        let pill = Rect::from_xywh(r.center_x() - 43.5, r.center_y() - 18.5, 87.0, 37.0);
                        ui::rrect(c, pill, 18.5, self.theme.c("ig-glass"));
                        ui::label_centered(c, &self.text, "SPOILER", pill, Style::new(14.0, 700, self.theme.c("ig-text")), Some(1));
                        self.hits.push((r, Action::RevealSpoiler(k)));
                    } else {
                        match self.image_visible(c, r, url) { Some(img) => ui::image_rrect(c, &img, r, IMG_R), None => ui::rrect(c, r, IMG_R, self.theme.c("ig-surface2")) }
                        ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), IMG_R, 1.0, self.theme.c("ig-line"));
                        self.media_tap(r, url);
                    }
                }
                Item::Reaction { r, url, emoji, count, me } => {
                    let r = r.with_offset((0.0, y));
                    ui::rrect(c, r, r.height() / 2.0, self.theme.c(if *me { "ig-mention" } else { "ig-surface" }));
                    ui::stroke_rrect(c, r.with_inset((0.5, 0.5)), r.height() / 2.0, 1.0, self.theme.c(if *me { "ig-accent" } else { "ig-line" }));
                    let icone = Rect::from_xywh(r.left + 8.0, r.center_y() - 8.0, 16.0, 16.0);
                    if let Some(img) = url.as_deref().and_then(|u| self.image_visible(c, icone, u)) {
                        ui::image_rrect(c, &img, icone, 0.0);
                    } else { ui::label_vc(c, &self.text, emoji, r.left + 7.0, r.top, r.height(), Style::new(14.0, 400, self.theme.c("ig-text")), 22.0); }
                    ui::label_vc(c, &self.text, &count.to_string(), r.left + 28.0, r.top, r.height(), self.st(12.0, 700, if *me { "ig-accent" } else { "ig-soft" }), 40.0);
                    self.hits.push((r, Action::React { ch: m.channel_id, msg: m.id, emoji: emoji.clone(), me: *me }));
                }
                Item::Part(p) => self.paint_part(c, p, y),
            }
            if dx != 0.0 { c.restore(); }
        }
        if pending { c.restore(); }
    }

    /// Mise en page de la barre d'écriture : paragraphe du texte (retours à la ligne auto et `\n`), hauteur.
    pub(crate) fn composer_metrics(&self, chid: Id) -> ComposerMetrics {
        let has_text = self.slash.commande.is_some() || !self.composer.is_empty() || self.attach_has_files(chid);
        // champ : du « + » au bouton d'envoi ; l'émoji est dans le champ, à droite
        let right = self.w - 10.0 - COMPO_BTN - 8.0;
        let fw = right - 6.0 - 34.0 - 4.0 - COMPO_FIELD_X;
        if self.composer.is_empty() { return ComposerMetrics { pill_h: COMPO_MIN_H, has_text, fw, lines: 1, para: None }; }
        // une ligne vide finale (texte terminé par un retour) doit compter : espace insécable de largeur nulle
        let mut txt = self.composer.clone();
        if txt.ends_with('\n') { txt.push('\u{200b}'); }
        let st = self.st(15.0, 400, "ig-text").lh(COMPO_LH / text::font_scale());
        let p = text::simple(&self.text, &txt, st, fw.max(1.0), None, TextAlign::Left);
        let lines = p.get_line_metrics().len().max(1);
        let vis = lines.min(COMPO_MAX_LINES);
        let pill_h = if lines == 1 { COMPO_MIN_H } else { (COMPO_PAD_TOP + vis as f32 * COMPO_LH + COMPO_PAD_BOT).max(COMPO_MIN_H) };
        ComposerMetrics { pill_h, has_text, fw, lines, para: Some(p) }
    }

    pub(crate) fn draw_chat(&mut self, c: &Canvas, chid: Id) {
        let (w, h) = (self.w, self.h);
        let top = self.inset_top;
        let Some(ch) = self.store.channel(chid).cloned() else { return };
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, h), self.theme.c("chat-background"));
        if self.chat_anim.value < 1.0 { ui::fill(c, Rect::from_xywh(-6.0, 0.0, 6.0, h), Color::from_argb(60, 0, 0, 0)); }
        if matches!(ch.kind, ChannelType::GuildForum | ChannelType::GuildMedia) { self.draw_forum(c, &ch); return; }
        let bottom = if self.keyboard > 0.0 { h - self.keyboard } else { h - self.inset_bottom };
        // barre d'écriture : la hauteur suit le texte (multiligne), boutons ancrés en bas
        let cm = self.composer_metrics(chid);
        let pill_h = cm.pill_h;
        let pill_top = bottom - 8.0 + 0.6 - pill_h;
        let list_top = top + HEADER_H;
        let bar_h = self.compose_bar_h(chid);
        let tray_h = self.attach_tray_h(chid);
        // « X est en train d'écrire » : bande propre au-dessus du compositeur, réservée en bas de la liste
        let typers: Vec<String> = self.store.typing_in(chid).iter().map(|u| u.display_name().to_string()).collect();
        let ecrit_h = if !typers.is_empty() && self.lent_refus(chid).is_none() { ECRIT_H } else { 0.0 };
        self.draw_messages2(c, &ch, list_top, pill_top - 8.0 - bar_h - tray_h - ecrit_h);

        // en-tête
        ui::fill(c, Rect::from_xywh(0.0, 0.0, w, top + HEADER_H), self.theme.c("chat-background"));
        ui::fill(c, Rect::from_xywh(0.0, top + HEADER_H - 1.0, w, 1.0), self.theme.c("ig-line"));
        self.icons.draw(c, "ArrowLeftIcon", 15.0, top + 17.0, 24.0, self.theme.c("ig-soft"));
        self.hits.push((Rect::from_xywh(0.0, top, 52.0, HEADER_H), Action::CloseChat));
        // comme l'officiel : toutes les mentions (MP + serveurs), hors salon ouvert. Seulement les salons connus
        // (pastilles du rail) : pas les états de lecture périmés (serveurs quittés, salons masqués).
        let tout: u32 = self.store.dm_mentions() + self.store.guilds.iter().map(|g| self.store.guild_mentions(g.id)).sum::<u32>();
        let others = tout.saturating_sub(self.store.channel_mentions(chid));
        if others > 0 { self.badge(c, 33.6, top + 43.0, others, self.theme.c("chat-background")); }
        let tx;
        match ch.kind {
            ChannelType::GroupDm => {
                let r = ch.recipients.clone();
                let (ax, ay) = (55.1, top + 16.0);
                if let Some(a) = r.first() { self.avatar(c, a, ax, ay, 19.6, false); }
                if let Some(b) = r.get(1) {
                    ui::circle(c, ax + 12.0 + 9.8, ay + 11.7 + 9.8, 12.0, self.theme.c("chat-background"));
                    self.avatar(c, b, ax + 12.0, ay + 11.7, 19.6, false);
                }
                tx = 98.8;
                let (title, _) = self.channel_title(&ch);
                let tw = ui::label_bl(c, &self.text, &title, tx, top + 30.0, self.st(17.5, 700, "text-strong"), w - tx - 90.0);
                self.icons.draw(c, "ChevronSmallRightIcon", tx + tw + 1.5, top + 17.5, 18.0, self.theme.c("icon-muted"));
                let online = r.iter().filter(|u| self.store.status(u.id) != "offline").count();
                ui::circle(c, tx + 3.95, top + 43.55, 3.95, self.theme.c("status-online"));
                ui::label_bl(c, &self.text, &format!("{online} en ligne"), tx + 12.3, top + 47.6, self.st(12.5, 500, "text-muted"), 120.0);
            }
            ChannelType::Dm => {
                // avatar, nom, puis présence (verte en ligne) et instance du correspondant
                let u = ch.recipients.first().cloned().unwrap_or_default();
                self.avatar(c, &u, 52.0, top + 11.0, 38.0, true);
                tx = 100.0;
                let nw = self.draw_display_name(c, &u, tx, top + 29.0, 16.5, w - tx - 70.0);
                self.icons.draw(c, "ChevronSmallRightIcon", tx + nw + 1.0, top + 14.0, 16.0, self.theme.c("ig-muted"));
                let (etat, tok) = match self.store.status(u.id) { "online" => ("En ligne", "ig-ok"), "idle" => ("Absent", "ig-warn"), "dnd" => ("Ne pas déranger", "ig-red"), _ => ("Hors ligne", "ig-muted") };
                let sous = match u.username.split_once('@') { Some((_, inst)) if !inst.is_empty() => format!("{etat} · {inst}"), _ => etat.to_string() };
                ui::label_bl(c, &self.text, &sous, tx, top + 46.0, self.st(12.0, 500, tok), w - tx - 70.0);
            }
            _ if self.draw_thread_header(c, &ch, top) => { tx = 56.0; }
            _ => {
                tx = 52.0;
                let (title, icon) = self.channel_title(&ch);
                self.icons.draw(c, icon, tx, top + 12.0, 17.0, self.theme.c("ig-muted"));
                let tw = ui::label_bl(c, &self.text, &title, tx + 21.0, top + 26.0, self.st(16.0, 700, "text-strong"), w - tx - 110.0);
                self.icons.draw(c, "ChevronSmallRightIcon", tx + 21.0 + tw + 1.0, top + 12.0, 16.0, self.theme.c("ig-muted"));
                // sous-titre : serveur · en ligne
                if let Some(g) = ch.guild_id.and_then(|g| self.store.guild(g)) {
                    let n = g.members.iter().filter(|m| m.user.as_ref().map(|u| self.store.status(u.id) != "offline").unwrap_or(false)).count();
                    let sous = if n > 0 { format!("{} · {n} en ligne", g.name) } else { g.name.clone() };
                    ui::label_bl(c, &self.text, &sous, tx, top + 44.0, self.st(12.0, 500, "text-muted"), w - tx - 110.0);
                }
            }
        }
        let _ = tx;
        // pas d'appels sur mobile : seulement la recherche dans les MP
        let right: &[&str] = match ch.kind { ChannelType::Dm | ChannelType::GroupDm => &["MagnifyingGlassIcon"], _ if ch.guild_id.is_some() => &["GroupIcon", "MagnifyingGlassIcon"], _ => &["MagnifyingGlassIcon"] };
        for (k, ic) in right.iter().rev().enumerate() {
            let icon = if self.icons.has(ic) { *ic } else { "MagnifyingGlassIcon" };
            self.icons.draw(c, icon, w - 20.0 - 20.0 - k as f32 * 42.8, top + 19.0, 20.0, self.theme.c("ig-soft"));
        }
        self.chat_header_hits(&ch, top, HEADER_H);

        // indicateur de saisie
        if ecrit_h > 0.0 {
            let s = match typers.len() { 1 => crate::i18n::tr_avec("{} écrit…", &[("{}", &typers[0])]), 2 => crate::i18n::tr_avec("{} et {} écrivent…", &[("{}", &typers[0]), ("{}", &typers[1])]), _ => "Plusieurs personnes écrivent…".into() };
            let y = pill_top - 8.0 - tray_h - bar_h - ECRIT_H + 1.0;
            // pastille à trois points d'accent (animés), puis le texte
            let pr = Rect::from_xywh(CONTENT_X - 4.0, y, 36.0, 20.0);
            ui::rrect(c, pr, 10.0, self.theme.c("ig-surface2"));
            ui::stroke_rrect(c, pr.with_inset((0.5, 0.5)), 10.0, 1.0, self.theme.c("ig-line"));
            let t = if self.frozen_time.is_some() { 0.0 } else { self.t0.elapsed().as_secs_f32() };
            for k in 0..3 {
                let a = 0.3 + 0.7 * (0.5 + 0.5 * ((t - k as f32 * 0.15) * std::f32::consts::TAU).sin());
                ui::circle(c, pr.left + 10.0 + k as f32 * 8.0, pr.center_y(), 2.5, ui::alpha(self.theme.c("ig-accent"), a));
            }
            ui::label_vc(c, &self.text, &s, pr.right + 7.0, y, 20.0, self.st(12.0, 500, "text-muted"), w - pr.right - 24.0 - if self.store.slowmode_secs(&ch) > 0 { 80.0 } else { 0.0 });
            if self.frozen_time.is_none() { self.animation_visible = true; }
        }

        // zone de saisie
        ui::fill(c, Rect::from_xywh(0.0, pill_top - 8.0 - tray_h - bar_h, w, h - pill_top + 8.0 + tray_h + bar_h), self.theme.c("chat-background"));
        if self.store.can_send(&ch) { self.draw_lent(c, &ch, pill_top - 20.0 - tray_h - bar_h); }
        { let haut = pill_top - 8.0 - tray_h - bar_h - if typers.is_empty() { 0.0 } else { 22.0 }; self.dessiner_interactions(c, chid, haut); }
        // champ arrondi entre le « + » et l'envoi
        let pill = Rect::from_xywh(10.0 + COMPO_BTN + 8.0, pill_top, w - 2.0 * (10.0 + COMPO_BTN + 8.0), pill_h);
        if !self.store.can_send(&ch) {
            // pas de SEND_MESSAGES : barre inerte et message (aucune saisie, aucun envoi)
            let pill = Rect::from_xywh(10.0, pill_top, w - 20.0, pill_h);
            self.fond_secondaire(c, pill, COMPO_R);
            ui::label_vc(c, &self.text, "Tu n'as pas la permission d'envoyer des messages dans ce salon.", pill.left + 16.0, pill_top, pill_h, self.st(13.0, 500, "text-muted"), pill.width() - 32.0);
            if self.focus == Focus::Composer { self.focus = Focus::None; }
            return;
        }
        self.draw_attach_tray(c, chid, pill_top - 8.0 - tray_h - bar_h);
        self.draw_compose_bar(c, chid, pill_top);
        self.fond_secondaire(c, pill, COMPO_R);
        // les boutons restent à la hauteur de la dernière ligne (ancrés en bas)
        let base_y = pill_top + pill_h - COMPO_MIN_H;
        let plus = Rect::from_xywh(10.0, base_y, COMPO_BTN, COMPO_BTN);
        self.fond_secondaire(c, plus, 15.0);
        self.icons.draw(c, "PlusLargeIcon", plus.left + 12.0, plus.top + 12.0, 20.0, self.theme.c("ig-soft"));
        self.hits.push((plus, Action::Attach(attach::AttachAction::Open)));
        let has_text = cm.has_text;
        self.medias.send_rect = None;
        let field_x = COMPO_FIELD_X;
        let fw = cm.fw;
        let (title, _) = self.channel_title(&ch);
        let placeholder = self.indication_slash().unwrap_or_else(|| match ch.kind { ChannelType::Dm | ChannelType::GroupDm => crate::i18n::tr_avec("Message à {title}", &[("{title}", &title)]), _ => crate::i18n::tr_avec("Message dans #{title}", &[("{title}", &title)]) });
        let ph_st = self.st(14.5, 400, "channel-text-area-placeholder");
        let mut cur_x = field_x;
        let mut cur_y = base_y + (COMPO_MIN_H - 20.0) / 2.0;
        if self.composer.is_empty() {
            ui::label_vc(c, &self.text, &placeholder, field_x, base_y, COMPO_MIN_H, ph_st, fw);
        } else if let Some(p) = &cm.para {
            let n = cm.lines;
            let vis = n.min(COMPO_MAX_LINES);
            let top0 = if n == 1 { pill_top + (pill_h - COMPO_LH) / 2.0 } else { pill_top + COMPO_PAD_TOP };
            // texte au-delà du maximum : défilement vers le bas, le curseur (fin du texte) reste visible
            let scroll = (n - vis) as f32 * COMPO_LH;
            c.save();
            c.clip_rect(Rect::from_xywh(field_x - 4.0, pill_top + 2.0, fw + 8.0, pill_h - 4.0), None, true);
            p.paint(c, Point::new(field_x, top0 - scroll));
            c.restore();
            let (lx, lw) = p.get_line_metrics().last().map(|l| (l.left as f32, l.width as f32)).unwrap_or((0.0, 0.0));
            cur_x = field_x + lx + lw.min(fw);
            cur_y = top0 - scroll + (n - 1) as f32 * COMPO_LH + (COMPO_LH - 20.0) / 2.0;
        }
        if self.focus == Focus::Composer && self.blink_on() { ui::fill(c, Rect::from_xywh(cur_x + 1.0, cur_y, 2.0, 20.0), self.theme.c("ig-accent")); }
        // émoji dans le champ
        let er = Rect::from_xywh(pill.right - 6.0 - 34.0, base_y + 5.0, 34.0, 34.0);
        self.icons.draw(c, "ReactionIcon", er.left + 7.0, er.top + 7.0, 20.0, self.theme.c("ig-muted"));
        self.hits.push((er.with_outset((2.0, 5.0)), Action::Ux(actions::UxAction::OpenPicker(actions::PickFor::Composer))));
        // envoi en dégradé ; sans texte (ou mode lent), le bouton reste visible, atténué
        let sr = Rect::from_xywh(w - 10.0 - COMPO_BTN, base_y, COMPO_BTN, COMPO_BTN);
        let bloque = self.lent_bloque(chid);
        if has_text && !bloque {
            self.fond_primaire(c, sr, 15.0);
            self.icons.draw(c, "SendMessageIcon", sr.left + 12.0, sr.top + 12.0, 20.0, Color::WHITE);
            self.hits.push((sr, Action::Send));
            self.medias.send_rect = Some(sr);
        } else {
            // champ vide : bouton en surface, icône d'accent estompée (maquette : `.send` sans dégradé)
            self.fond_secondaire(c, sr, 15.0);
            self.icons.draw(c, "SendMessageIcon", sr.left + 12.0, sr.top + 12.0, 20.0, ui::alpha(self.theme.c("ig-accent"), 0.6));
            if has_text { self.medias.send_rect = Some(sr); }
        }
        self.hits.push((Rect::from_xywh(pill.left, pill_top, er.left - pill.left, pill_h), Action::Focus(Focus::Composer)));
        if self.slash.commande.is_some() || (bar_h == 0.0 && tray_h == 0.0) { self.dessiner_slash(c, ch.guild_id, pill_top - 8.0); }
        self.gal_haut_compositeur(pill_top - 8.0 - tray_h - bar_h);
        self.draw_attach_sheet(c);
    }

    /// `m` ouvre-t-il un nouveau groupe après `prev` (autre auteur, 7 min d'écart, autre jour, réponse, système…).
    fn nouveau_groupe(&self, prev: Option<&Message>, m: &Message) -> bool {
        match prev {
            None => true,
            Some(p) => {
                let same_day = self.clock.local_day(p.id.timestamp_ms() as i64) == self.clock.local_day(m.id.timestamp_ms() as i64);
                p.author.id != m.author.id || m.id.timestamp_ms().saturating_sub(p.id.timestamp_ms()) > 7 * 60_000 || m.kind == 19 || !same_day
                    || m.referenced_message.is_some() || super::msgparts::is_system(m.kind) || super::msgparts::is_system(p.kind) || m.commande().is_some()
            }
        }
    }

    fn draw_messages2(&mut self, c: &Canvas, ch: &Channel, top: f32, bottom: f32) {
        let w = self.w;
        let chid = ch.id;
        let (list, version, loading, reached_start) = match self.store.messages.get(&chid) {
            Some(m) => (m.list.clone(), m.version, m.loading && !m.loaded, m.reached_start),
            None => (vec![], 0, true, false),
        };
        c.save();
        c.clip_rect(Rect::from_xywh(0.0, top, w, bottom - top), None, true);
        if loading && list.is_empty() {
            for k in 0..8 {
                let y = bottom - 80.0 - k as f32 * 76.0;
                ui::circle(c, AVATAR_X + AVATAR / 2.0, y + AVATAR / 2.0, AVATAR / 2.0, self.theme.c("ig-surface2"));
                ui::rrect(c, Rect::from_xywh(CONTENT_X, y + 2.0, 90.0, 12.0), 6.0, self.theme.c("ig-surface2"));
                ui::rrect(c, Rect::from_xywh(CONTENT_X, y + 22.0, (w * 0.7 - k as f32 * 14.0).max(80.0), 38.0), BUB_R, self.theme.c("ig-surface2"));
            }
            c.restore();
            return;
        }
        let width = w - CONTENT_X - RIGHT_PAD;
        let mut y = bottom + self.sc_chat.offset;
        let mut total = 0.0;
        let pending: HashSet<String> = self.store.pending.keys().cloned().collect();
        let mut sep = 0.0;
        // messages d'utilisateurs bloqués : séries consécutives repliées en une ligne « N message(s) bloqué(s) — Afficher »
        let bloques: Vec<bool> = list.iter().map(|m| self.store.relationship(m.author.id) == Some(2)).collect();
        for i in (0..list.len()).rev() {
            y -= std::mem::take(&mut sep);
            let m = &list[i];
            if bloques[i] {
                let mut debut = i; while debut > 0 && bloques[debut - 1] { debut -= 1; }
                if !self.profile.reveles.contains(&list[debut].id) {
                    if i == debut {
                        let n = (debut..list.len()).take_while(|k| bloques[*k]).count();
                        let rh = 34.0;
                        y -= rh; total += rh;
                        if y <= bottom && y + rh >= top {
                            let txt = format!("{n} message{} bloqué{} — Afficher", if n > 1 { "s" } else { "" }, if n > 1 { "s" } else { "" });
                            let r = Rect::from_xywh(0.0, y, w, rh);
                            ui::label_vc(c, &self.text, &txt, 16.0, y, rh, self.st(14.0, 500, "text-muted"), w - 32.0);
                            self.hits.push((Rect::from_ltrb(0.0, y.max(top), w, (y + rh).min(bottom)), Action::Profile(super::profile::PA::Reveler(list[debut].id))));
                            let _ = r;
                        }
                    }
                    continue;
                }
            }
            let prev = if i > 0 { Some(&list[i - 1]) } else { None };
            let same_day = prev.map(|p| self.clock.local_day(p.id.timestamp_ms() as i64) == self.clock.local_day(m.id.timestamp_ms() as i64)).unwrap_or(false);
            let header = self.nouveau_groupe(prev, m);
            // le message suivant continue-t-il le groupe (coins liés de la bulle)
            let suite = list.get(i + 1).map(|n| !bloques[i + 1] && !self.nouveau_groupe(Some(m), n)).unwrap_or(false);
            let day_sep = if same_day { None } else if prev.is_some() { Some(self.clock.day_label(m.id.timestamp_ms() as i64)) } else { None };
            let key = (m.id, version ^ ((header as u64) << 63) ^ (self.revealed.len() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15), width as u32);
            if !self.layouts2.contains_key(&key) {
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.layout_msg2(m, header, day_sep.clone(), width, LH + 2.6 - DESC)));
                let l = match r {
                    Ok(l) => l,
                    Err(e) => {
                        phx_core::diag::report("mise en page d'un message", &format!("{} (message {}, type {})", phx_core::diag::panic_text(&*e), m.id.0, m.kind));
                        // message de remplacement, sans contenu riche
                        let mut sub = m.clone();
                        sub.content = "[message impossible à afficher]".into();
                        sub.embeds.clear(); sub.attachments.clear(); sub.reactions.clear(); sub.referenced_message = None;
                        sub.kind = 0; sub.poll = None; sub.sticker_items.clear(); sub.message_snapshots.clear();
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.layout_msg2(&sub, header, day_sep, width, LH + 2.6 - DESC)))
                            .unwrap_or(MsgLayout2::vide(0.0, header))
                    }
                };
                self.layouts2.insert(key, l);
            }
            let lh = self.layouts2[&key].height;
            y -= lh;
            total += lh;
            // séparateur des non-lus (unread.rs), au-dessus du message : décale les messages plus anciens
            sep = self.unread_divider(c, chid, m, prev.map(|p| p.id), header, prev.is_some() && !same_day, y, bottom);
            total += sep;
            self.ct_msg_seen(c, chid, m.id, y, lh, top, bottom);
            if y > bottom || y + lh < top { continue; }
            self.ux.msg_hits.push((Rect::from_ltrb(0.0, y.max(top), w, (y + lh).min(bottom)), chid, m.id));
            let is_pending = m.nonce.as_ref().and_then(|v| v.as_str()).map(|n| pending.contains(n)).unwrap_or(false);
            let Some(l) = self.layouts2.remove(&key) else { continue };
            let saved = c.save_count();
            if let Err(e) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.paint_msg2(c, &l, m, y, is_pending, suite))) {
                c.restore_to_count(saved);
                phx_core::diag::report("dessin d'un message", &format!("{} (message {})", phx_core::diag::panic_text(&*e), m.id.0));
                // évite de reboucler : mise en page vide pour ce message
                self.layouts2.insert(key, MsgLayout2::vide(l.height, header));
                continue;
            }
            self.layouts2.insert(key, l);
        }
        y -= sep;
        if reached_start && y > top - 400.0 {
            let (title, _) = self.channel_title(ch);
            let hy = y - 150.0;
            let tuile = Rect::from_xywh(16.0, hy, 68.0, 68.0);
            // début de la conversation : avatar(s) pour un MP, tuile « # » pour un salon
            let (titre, sous) = match ch.kind {
                ChannelType::Dm => {
                    if let Some(u) = ch.recipients.first().cloned() { self.avatar(c, &u, tuile.left, tuile.top, 68.0, false); }
                    (title.clone(), crate::i18n::tr_avec("C'est le début de ta conversation avec {title}.", &[("{title}", &title)]))
                }
                ChannelType::GroupDm => {
                    let r = ch.recipients.clone();
                    if let Some(a) = r.first() { self.avatar(c, a, tuile.left, tuile.top, 44.0, false); }
                    if let Some(b) = r.get(1) {
                        ui::circle(c, tuile.left + 46.0, tuile.top + 46.0, 25.0, self.theme.c("chat-background"));
                        self.avatar(c, b, tuile.left + 24.0, tuile.top + 24.0, 44.0, false);
                    }
                    (title.clone(), crate::i18n::tr_avec("C'est le début du groupe {title}.", &[("{title}", &title)]))
                }
                _ => {
                    self.fond_primaire(c, tuile, 22.0);
                    self.icons.draw(c, "TextIcon", 16.0 + 16.0, hy + 16.0, 36.0, Color::WHITE);
                    (format!("Bienvenue dans #{title} !"), format!("C'est le début du salon #{title}."))
                }
            };
            ui::label(c, &self.text, &titre, 16.0, hy + 80.0, self.st(24.0, 800, "text-strong"), w - 32.0);
            ui::label(c, &self.text, &sous, 16.0, hy + 114.0, self.st(14.0, 400, "text-muted"), w - 32.0);
            total += 150.0;
        }
        self.sc_chat.max = (total - (bottom - top)).max(0.0);
        if !reached_start && self.sc_chat.offset > self.sc_chat.max - 1200.0 {
            if let Some(cm) = self.store.messages.get_mut(&chid) {
                if !cm.loading && cm.loaded {
                    cm.loading = true;
                    let before = cm.list.first().map(|m| m.id);
                    self.cmd(Command::FetchMessages { channel: chid, before });
                }
            }
        }
        self.ct_chat_bottom(chid);
        if self.layouts2.len() > 3000 { self.layouts2.clear(); }
        self.unread_banner(c, chid, &list, reached_start, top, bottom);
        c.restore();
    }
}

/// Message qui ne contient qu'une URL, dont l'aperçu est un média seul (gifv, lien d'image) :
/// l'officiel masque l'URL du texte.
pub(crate) fn link_only_media(m: &Message) -> bool {
    let c = m.content.trim();
    if m.flags & msg_flags::SUPPRESS_EMBEDS != 0 || m.embeds.is_empty() { return false; }
    if c.contains(char::is_whitespace) || !(c.starts_with("http://") || c.starts_with("https://")) { return false; }
    m.embeds.iter().all(|e| {
        let has_text = e.title.is_some() || e.description.is_some() || e.author.is_some();
        let media = e.thumbnail.is_some() || e.image.is_some();
        media && match e.kind.as_deref() { Some("gifv") => true, Some("image") => !has_text, _ => false }
    })
}

/// Le message me concerne-t-il (surbrillance) : mon id dans `mentions`, @everyone/@here (si `everyone_ok`),
/// un de mes rôles dans `mention_roles`, ou message éphémère (toujours « pour moi »).
pub(crate) fn me_concerne(m: &Message, moi: Id, mes_roles: &[Id], everyone_ok: bool) -> bool {
    m.flags & msg_flags::EPHEMERAL != 0
        || m.mentions.iter().any(|u| u.id == moi)
        || (m.mention_everyone && everyone_ok)
        || m.mention_roles.iter().any(|r| mes_roles.contains(r))
        // fin de mon sondage : surlignée comme une mention (réf.)
        || (m.kind == 46 && m.author.id == moi)
}

#[cfg(test)]
mod tests_mention {
    use super::*;
    fn u(id: u64) -> User { User { id: Id(id), ..Default::default() } }
    #[test]
    fn cas_de_surbrillance() {
        let moi = Id(1);
        let base = Message::default();
        assert!(!me_concerne(&base, moi, &[], true));
        let mut m = base.clone(); m.mentions = vec![u(2)];
        assert!(!me_concerne(&m, moi, &[], true), "réponse sans ping");
        m.mentions.push(u(1));
        assert!(me_concerne(&m, moi, &[], true), "mention directe ou réponse avec ping");
        let mut m = base.clone(); m.mention_everyone = true;
        assert!(me_concerne(&m, moi, &[], true));
        assert!(!me_concerne(&m, moi, &[], false), "@everyone supprimé");
        let mut m = base.clone(); m.mention_roles = vec![Id(9)];
        assert!(!me_concerne(&m, moi, &[Id(8)], true));
        assert!(me_concerne(&m, moi, &[Id(8), Id(9)], true));
        let mut m = base.clone(); m.flags = msg_flags::EPHEMERAL;
        assert!(me_concerne(&m, moi, &[], true));
    }
}

#[cfg(test)]
mod tests_liens {
    use super::*;
    fn emb(kind: &str) -> Embed { Embed { kind: Some(kind.into()), thumbnail: Some(Default::default()), ..Default::default() } }
    #[test]
    fn url_masquee_seulement_pour_media_seul() {
        let mut m = Message { content: "https://tenor.com/x".into(), embeds: vec![emb("gifv")], ..Default::default() };
        assert!(link_only_media(&m));
        m.content = "regarde https://tenor.com/x".into();
        assert!(!link_only_media(&m));
        m.content = "https://tenor.com/x".into();
        m.embeds = vec![emb("article")];
        assert!(!link_only_media(&m));
        m.embeds = vec![emb("gifv")];
        m.flags = msg_flags::SUPPRESS_EMBEDS;
        assert!(!link_only_media(&m));
    }
}

#[cfg(test)]
mod tests_apercu {
    use super::*;
    #[test]
    fn nom_et_apercu_de_reponse() {
        let a = User { id: Id(1), username: "clem".into(), global_name: Some("Clem".into()), ..Default::default() };
        let b = User { id: Id(2), ..Default::default() };
        assert_eq!(App::nom_reponse(&a, &[]), "Clem");
        assert_eq!(App::nom_reponse(&a, std::slice::from_ref(&b)), "Clem");
        assert_eq!(App::nom_reponse(&a, std::slice::from_ref(&a)), "@Clem");
        let r = App::runs_apercu("\n<@123> salut\nsuite <:x:5>");
        assert!(r.iter().any(|x| x.kind == markdown::RunKind::UserMention(123)));
        assert!(!r.iter().any(|x| x.text.contains("suite")));
    }
}
