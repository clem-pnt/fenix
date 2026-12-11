//! Écran de conversation (design mobile 2025). Cotes en dp mesurées sur les captures de référence
//! (clem-18-00-10-01 : groupe Notes, clem-18-00-00-55 : MP), placement par lignes de base.
use super::*;
use skia_safe::{Paint, PaintStyle, RRect, Point};

const EPHEMERE_H: f32 = 24.0;
/// Hauteur d'une ligne de plus quand « Rejeter le message » passe à la ligne.
const EPHEMERE_LIGNE: f32 = 20.0;
const EPHEMERE_TXT: &str = "Toi seul(e) peux voir celui-ci \u{2014}";
const EPHEMERE_LIEN: &str = "Rejeter le message";
const ECRIT_H: f32 = 22.0;       // bande de l'indicateur de saisie
const HEADER_H: f32 = 58.3;
const AVATAR_X: f32 = 11.75;
const CONTENT_X: f32 = 63.6;
const RIGHT_PAD: f32 = 12.0;
const LH: f32 = 24.8;          // interligne du texte des messages (16 sp)
const DESC: f32 = 6.0;         // marge sous la dernière ligne de base
const GROUP_GAP: f32 = 38.0;   // bas du message précédent -> ligne de base du pseudo
const NAME_TO_TEXT: f32 = 23.5;
const DAY_LINE: f32 = 32.5;    // bas du message précédent -> trait du séparateur
const DAY_TO_NAME: f32 = 45.2;
const IMG_GAP: f32 = 13.1;     // ligne de base du pseudo -> haut d'une image
const IMG_R: f32 = 15.2;

// barre d'écriture (mesures sur l'appli officielle, 1080x2400 à 3,43) : rayon fixe, hauteur 57 dp sur une ligne
const COMPO_R: f32 = 14.3;
const COMPO_MIN_H: f32 = 56.9;
const COMPO_LH: f32 = 24.2;        // interligne du texte saisi
const COMPO_PAD_TOP: f32 = 10.3;   // haut de la barre -> haut de la première ligne (multiligne)
const COMPO_PAD_BOT: f32 = 16.2;   // bas de la dernière ligne -> bas de la barre (multiligne)
const COMPO_MAX_LINES: usize = 7;
const COMPO_FIELD_X: f32 = 67.5;

pub(crate) struct ComposerMetrics { pub pill_h: f32, pub has_text: bool, pub fw: f32, pub lines: usize, pub para: Option<Paragraph> }

fn white(a: f32) -> Color { Color::from_argb((a * 255.0).round() as u8, 255, 255, 255) }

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
}

impl App {
    /// Image redimensionnée par le proxy média de Discord (comme l'appli officielle : largeur/hauteur
    /// à la densité de l'écran, format webp) ; l'URL d'origine pour le faux backend.
    pub(crate) fn media_url(&self, a: &Attachment, w: f32, h: f32) -> String {
        if !self.cfg.official || a.proxy_url.is_empty() { return self.local_url(&a.url).unwrap_or_default(); }
        let (pw, ph) = ((w * self.density).round() as u32, (h * self.density).round() as u32);
        super::msgparts::proxy_resize(&a.proxy_url, pw, ph)
    }

    fn display_name_style(&self, u: &User, size: f32) -> Style {
        let mut st = self.st(size, 600, "text-strong");
        if let Some(ds) = &u.display_name_styles {
            st.family = text::name_font(ds.font_id);
            st.weight = 700;
        }
        st
    }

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

    /// Pseudo avec police et effet (dégradé) ; renvoie la largeur dessinée.
    pub(crate) fn draw_display_name(&self, c: &Canvas, u: &User, x: f32, baseline: f32, size: f32, max_w: f32) -> f32 {
        let st = self.display_name_style(u, size);
        let p = text::simple(&self.text, u.display_name(), st, max_w.max(1.0), Some(1), TextAlign::Left);
        let w = p.longest_line().min(max_w);
        let grad = u.display_name_styles.as_ref().filter(|d| d.effect_id == 1 || d.colors.len() > 1);
        if let Some(ds) = grad {
            // dégradé horizontal : couleur de départ -> couleur(s) suivantes
            let cols: Vec<Color> = if ds.colors.len() > 1 { ds.colors.iter().map(|v| ui::rgb(*v)).collect() } else { vec![Color::WHITE, ds.colors.first().map(|v| ui::rgb(*v)).unwrap_or(Color::from_rgb(150, 150, 150))] };
            let shader = skia_safe::Shader::linear_gradient(((x, 0.0), (x + w, 0.0)), skia_safe::gradient_shader::GradientShaderColors::Colors(&cols), None, skia_safe::TileMode::Clamp, None, None);
            let mut ts = st.to_skia();
            let mut paint = Paint::default(); paint.set_anti_alias(true); if let Some(s) = shader { paint.set_shader(s); }
            ts.set_foreground_paint(&paint);
            let mut ps = text::para_style(TextAlign::Left, Some(1));
            ps.set_text_style(&ts);
            let mut b = ParagraphBuilder::new(&ps, &self.text.fc);
            b.push_style(&ts); b.add_text(u.display_name());
            let mut p2 = b.build(); p2.layout(max_w.max(1.0));
            p2.paint(c, Point::new(x, baseline - p2.alphabetic_baseline()));
        } else {
            p.paint(c, Point::new(x, baseline - p.alphabetic_baseline()));
        }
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

    /// Mise en page d'un message : positions relatives au haut du bloc.
    pub(crate) fn layout_msg2(&self, m: &Message, header: bool, day_sep: Option<String>, width: f32, cont_first_bl: f32) -> MsgLayout2 {
        let mut items = vec![];
        let mut y0 = 0.0;
        let mut day_line = None;
        if let Some(d) = day_sep { day_line = Some((DAY_LINE, d)); y0 = DAY_LINE + DAY_TO_NAME - GROUP_GAP; }
        super::msgparts::emoji_reset();
        if super::msgparts::is_system(m.kind) {
            let (items, height) = self.layout_system(m, y0, width);
            return MsgLayout2 { height, header: false, name_bl: y0 + GROUP_GAP, day_line, reply_bl: None, items };
        }
        let mut reply_bl = None;
        let mut name_bl = y0 + GROUP_GAP;
        if header && (m.referenced_message.is_some() || m.commande().is_some()) { reply_bl = Some(name_bl); name_bl += 30.4; }
        // première ligne de base du contenu
        let mut next_bl = if header { name_bl + NAME_TO_TEXT } else { y0 + cont_first_bl };
        let mut last_bl: Option<f32> = None;
        let mut bottom = if header { name_bl } else { y0 };
        let base = Style::new(16.0, 400, self.theme.c("text-default")).lh(LH / text::font_scale());
        let chargement = format!("{} réfléchit…", m.author.display_name());
        let blocks = if link_only_media(m) { vec![] } else { markdown::parse(if m.flags & 128 != 0 { &chargement } else { &m.content }) };
        // Sur l8.jpg, 64 pixels séparent le bas du pseudo du haut du premier titre.
        let marge_titre = if header && matches!(blocks.first(), Some(markdown::Block::Heading(1, _))) { 15.5 } else { 0.0 };
        let mut bs = BlState { last_bl, next_bl, prev_kind: 0, extra: marge_titre };
        self.layout_blocks(&blocks, CONTENT_X, width, m.id.0.wrapping_mul(31), base, &mut items, &mut bs);
        last_bl = bs.last_bl;
        if m.edited_timestamp.is_some() {
            let st = self.st(12.0, 400, "text-muted");
            let p = text::simple(&self.text, "(modifié)", st, width, Some(1), TextAlign::Left);
            let bl = last_bl.map(|l| l + 19.0).unwrap_or(next_bl);
            items.push(Item::Text { top: bl - p.alphabetic_baseline(), p, x: CONTENT_X });
            last_bl = Some(bl);
        }
        if let Some(l) = last_bl { bottom = l + DESC; }
        // pièces jointes images
        for a in &m.attachments {
            let is_img = a.content_type.as_deref().map(|t| t.starts_with("image/")).unwrap_or(false);
            // autres fichiers : cartes dessinées par msgparts.rs (layout_rich)
            if !is_img { continue; }
            let (iw, ih) = (a.width.filter(|v| *v > 0).unwrap_or(400) as f32, a.height.filter(|v| *v > 0).unwrap_or(300) as f32);
            let maxw = width.min(self.w - CONTENT_X - RIGHT_PAD).max(1.0);
            let s = (maxw / iw).min(350.0 / ih);
            let top = if last_bl.is_none() && header && bottom == name_bl { name_bl + IMG_GAP } else { bottom + 4.0 };
            let r = Rect::from_xywh(CONTENT_X, top, iw * s, ih * s);
            let spoiler = (a.flags & 8 != 0 || a.filename.starts_with("SPOILER_")).then(|| a.id.0 ^ 0x5B01_1E12);
            items.push(Item::Image { url: self.media_url(a, r.width(), r.height()), r, spoiler });
            bottom = r.bottom + 4.0;
        }
        // emojis personnalisés du texte, puis fichiers, transferts, embeds, stickers, sondage (msgparts.rs)
        let mut parts = self.emoji_parts_from_items(&items);
        bottom = self.layout_rich(m, header, name_bl, bottom, width, &mut parts);
        items.extend(parts.into_iter().map(Item::Part));
        // réactions
        if !m.reactions.is_empty() {
            let mut rx = CONTENT_X; let mut ry = bottom + 4.0;
            for r in &m.reactions {
                let label = r.emoji.name.clone().unwrap_or_default();
                let (cw, _) = ui::measure(&self.text, &r.count.to_string(), self.st(14.0, 600, "reaction-text-default"));
                let rw = 8.0 + 18.0 + 5.0 + cw + 9.0;
                if rx + rw > CONTENT_X + width && rx > CONTENT_X { rx = CONTENT_X; ry += 34.0; }
                items.push(Item::Reaction { r: Rect::from_xywh(rx, ry, rw, 28.0), url: r.emoji.id.map(|id| self.emoji_url(id, r.emoji.animated)), emoji: label, count: r.count, me: r.me });
                rx += rw + 6.0;
            }
            bottom = ry + 28.0 + 4.0;
        }
        // hauteur minimale d'un message avec en-tête (pseudo seul) ; un message groupé n'a pas de ligne de pseudo
        if header && bottom < name_bl + DESC { bottom = name_bl + DESC; }
        // « Seul toi peux voir ceci • Ignorer le message » sous les réponses éphémères
        if m.flags & msg_flags::EPHEMERAL != 0 { bottom += EPHEMERE_H + if self.ephemere_double() { EPHEMERE_LIGNE } else { 0.0 }; }
        MsgLayout2 { height: bottom, header, name_bl, day_line, reply_bl, items }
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

    /// Fond teinté et barre jaune à gauche des messages qui me concernent (derrière tout le bloc du message).
    fn fond_mention(&self, c: &Canvas, l: &MsgLayout2, m: &Message, y: f32) {
        let Some(me) = self.store.me.as_ref().map(|u| u.id) else { return };
        let gid = m.guild_id.or_else(|| self.store.channel(m.channel_id).and_then(|c| c.guild_id));
        let roles: Vec<Id> = gid.and_then(|g| self.store.guild(g))
            .and_then(|g| g.members.iter().find(|x| x.user.as_ref().map(|u| u.id) == Some(me)))
            .map(|x| x.roles.clone()).unwrap_or_default();
        // supposé : un serveur qui supprime @everyone/@here ne surligne pas non plus
        let everyone_ok = gid.map(|g| !self.store.suppress_everyone.contains(&g)).unwrap_or(true);
        if !me_concerne(m, me, &roles, everyone_ok) { return; }
        // mesuré sur la référence (3.43 px/dp) : le bloc commence ~16 dp au-dessus de la ligne de réponse,
        // ~19 dp au-dessus de la ligne de base du pseudo ; barre de 2 dp.
        let top = y + if !l.header { if l.day_line.is_some() { DAY_LINE + DAY_TO_NAME - GROUP_GAP } else { 0.0 } }
            else if let Some(rbl) = l.reply_bl { rbl - 17.0 } else { l.name_bl - 19.0 };
        let eph = m.flags & msg_flags::EPHEMERAL != 0;
        // bas du bloc : ~2 dp sous la mise en page pour une mention, ~2.6 dp au-dessus pour un éphémère (mesuré)
        let r = Rect::from_ltrb(0.0, top, self.w, y + l.height + if eph { -2.6 } else { 2.0 });
        if eph {
            // éphémère : fond gris-bleu et barre blurple (mesurés, jetons supposés)
            ui::fill(c, r, self.theme.try_c("background-ephemeral").unwrap_or(Color::from_argb(56, 142, 138, 160)));
            ui::fill(c, Rect::from_xywh(0.0, top, 2.0, r.height()), self.theme.try_c("bar-ephemeral").unwrap_or(Color::from_rgb(88, 101, 242)));
        } else {
            // fond mesuré (19,13,0 sur noir) : jeton supposé rgba(240,178,50,0.08) ; barre : status-warning (240,178,50, connu)
            ui::fill(c, r, self.theme.try_c("background-mentioned").unwrap_or(Color::from_argb(20, 240, 178, 50)));
            ui::fill(c, Rect::from_xywh(0.0, top, 2.0, r.height()), self.theme.try_c("status-warning").unwrap_or(Color::from_rgb(240, 178, 50)));
        }
    }

    pub(crate) fn paint_msg2(&mut self, c: &Canvas, l: &MsgLayout2, m: &Message, y: f32, pending: bool) {
        let w = self.w;
        if let Some((ly, d)) = &l.day_line {
            let st = self.st(13.0, 600, "text-muted");
            let (tw, _) = ui::measure(&self.text, d, st);
            let cy = y + ly;
            let lc = white(0.14);
            ui::fill(c, Rect::from_xywh(11.7, cy, (w - tw) / 2.0 - 8.3 - 11.7, 0.6), lc);
            ui::fill(c, Rect::from_xywh((w + tw) / 2.0 + 8.3, cy, (w - tw) / 2.0 - 8.3 - 11.7, 0.6), lc);
            ui::label_bl(c, &self.text, d, (w - tw) / 2.0, cy + 4.9, st, tw + 2.0);
        }
        self.fond_mention(c, l, m, y);
        if pending { c.save_layer_alpha(None, 128); }
        if let (Some(rbl), Some(r)) = (l.reply_bl, m.referenced_message.as_ref()) {
            let by = y + rbl;
            // coude reliant l'avatar au message cité
            let mut p = Paint::default(); p.set_anti_alias(true); p.set_style(PaintStyle::Stroke); p.set_stroke_width(1.3); p.set_color(white(0.25));
            let mut path = skia_safe::PathBuilder::new();
            path.move_to((AVATAR_X + 20.0, by + 14.0)); path.line_to((AVATAR_X + 20.0, by - 2.0));
            path.quad_to((AVATAR_X + 20.0, by - 7.0), (AVATAR_X + 25.0, by - 7.0)); path.line_to((CONTENT_X - 4.0, by - 7.0));
            c.draw_path(&path.detach(), &p);
            let ra = r.author.clone();
            self.avatar(c, &ra, CONTENT_X, by - 13.0, 16.0, false);
            // officiel : nom en gris, police normale (pas le style de pseudo), préfixé de « @ » quand la réponse mentionne l'auteur cité
            let nom = Self::nom_reponse(&ra, &m.mentions);
            let nw = ui::label_bl(c, &self.text, &nom, CONTENT_X + 20.0, by, self.st(14.0, 500, "text-muted"), 120.0);
            let mut x = CONTENT_X + 20.0 + nw + 4.0;
            if let Some(t) = ra.primary_guild.clone().filter(|p| p.identity_enabled) { x += self.guild_tag_sized(c, &t, x, by, 12.0) + 4.0; }
            // contenu cité : même rendu markdown/mentions/emojis que le message, sur une ligne tronquée
            let runs = Self::runs_apercu(&r.content);
            let (p, _) = self.runs_para_max(&runs, self.st(14.0, 400, "text-muted"), (w - x - RIGHT_PAD).max(1.0), r.id.0 ^ 0x4E9, Some(1));
            p.paint(c, Point::new(x, by - p.alphabetic_baseline()));
        }
        if let (Some(rbl), None, Some(ci)) = (l.reply_bl, m.referenced_message.as_ref(), m.commande()) {
            // « X utilise /commande » : même coude que la réponse, avatar de l'utilisateur de la commande
            let by = y + rbl;
            let mut p = Paint::default(); p.set_anti_alias(true); p.set_style(PaintStyle::Stroke); p.set_stroke_width(1.3); p.set_color(white(0.25));
            let mut path = skia_safe::PathBuilder::new();
            path.move_to((AVATAR_X + 20.0, by + 14.0)); path.line_to((AVATAR_X + 20.0, by - 2.0));
            path.quad_to((AVATAR_X + 20.0, by - 7.0), (AVATAR_X + 25.0, by - 7.0)); path.line_to((CONTENT_X - 4.0, by - 7.0));
            c.draw_path(&path.detach(), &p);
            let ua = ci.user.clone().map(|u| self.store.users.get(&u.id).cloned().unwrap_or(u)).unwrap_or_default();
            self.avatar(c, &ua, CONTENT_X, by - 13.0, 16.0, false);
            let nw = self.draw_display_name(c, &ua, CONTENT_X + 20.0, by, 14.0, 140.0);
            let mut x = CONTENT_X + 20.0 + nw + 4.0;
            x += ui::label_bl(c, &self.text, "a utilisé", x, by, self.st(14.0, 400, "text-muted"), w - x - RIGHT_PAD) + 5.0;
            if !ci.name.is_empty() {
                // pastille bleue : icône d'application et nom de la commande
                let st = self.st(14.0, 600, "text-link");
                let (tw, _) = ui::measure(&self.text, &ci.name, st);
                let pw = (tw + 30.0).min(w - x - RIGHT_PAD).max(30.0);
                let pr = Rect::from_xywh(x, by - 15.0, pw, 21.0);
                ui::rrect(c, pr, 5.0, ui::alpha(self.theme.c("text-link"), 0.18));
                self.icons.draw(c, "AppsIcon", pr.left + 5.0, pr.top + 3.0, 15.0, self.theme.c("text-link"));
                ui::label_bl(c, &self.text, &ci.name, pr.left + 23.0, by, st, pw - 26.0);
            }
        }
        if m.flags & msg_flags::EPHEMERAL != 0 {
            let double = self.ephemere_double();
            let fy = y + l.height - EPHEMERE_H - if double { EPHEMERE_LIGNE } else { 0.0 };
            if self.icons.has("EyeIcon") { self.icons.draw(c, "EyeIcon", CONTENT_X, fy + 2.0, 18.0, self.theme.c("text-muted")); }
            let x0 = CONTENT_X + 24.0;
            let st = self.st(14.0, 400, "text-muted");
            let w1 = ui::label_vc(c, &self.text, EPHEMERE_TXT, x0, fy, 20.0, st, w - x0 - 40.0);
            let (lx, ly) = if double { (x0, fy + EPHEMERE_LIGNE) } else { (x0 + w1 + 5.0, fy) };
            let w2 = ui::label_vc(c, &self.text, EPHEMERE_LIEN, lx, ly, 20.0, self.st(14.0, 400, "text-link"), w - lx - 40.0);
            self.hits.push((Rect::from_xywh(lx - 6.0, ly - 6.0, w2 + 12.0, 32.0), Action::Ignorer(m.channel_id, m.id)));
            // aide : « ? » rond gris à droite de la dernière ligne
            let (qx, qy) = (w - 30.0, ly + 10.0);
            ui::circle(c, qx, qy, 10.0, self.theme.c("text-muted"));
            ui::label_centered(c, &self.text, "?", Rect::from_xywh(qx - 10.0, qy - 10.0, 20.0, 20.0), Style::new(13.0, 700, Color::from_rgb(20, 20, 24)), Some(1));
        }
        if l.header {
            let u = m.author.clone();
            let nb = y + l.name_bl;
            self.avatar_deco(c, &u, AVATAR_X, nb - 18.55, 40.0, false);
            // l'heure et les étiquettes restent lisibles : c'est le pseudo qui est tronqué
            let ts = if m.timestamp.is_empty() { self.clock.message_stamp(self.clock.now) } else { self.clock.message_stamp(time::parse_iso(&m.timestamp).unwrap_or(0)) };
            let (tsw, _) = ui::measure(&self.text, &ts, self.st(13.0, 500, "text-muted"));
            let reserve = tsw + 4.6 + if u.a_etiquette() { self.app_tag_w(&u) + 4.0 } else { 0.0 } + if u.primary_guild.as_ref().map(|p| p.identity_enabled && p.tag.is_some()).unwrap_or(false) { 56.0 } else { 0.0 };
            let name_max = (w - CONTENT_X - RIGHT_PAD - reserve).clamp(40.0, w * 0.5);
            let nw = self.draw_display_name(c, &u, CONTENT_X, nb, 16.0, name_max);
            // avatar et pseudo : feuille de profil
            let pa = Action::Profile(profile::PA::Open(u.id, m.guild_id));
            self.hits.push((Rect::from_xywh(AVATAR_X - 4.0, nb - 22.0, 48.0, 48.0), pa.clone()));
            self.hits.push((Rect::from_xywh(CONTENT_X, nb - 18.0, nw, 24.0), pa));
            let mut x = CONTENT_X + nw + 4.6;
            if u.a_etiquette() {
                x += self.app_tag(c, &u, x, nb) + 4.0;
            }
            if let Some(t) = u.primary_guild.clone().filter(|p| p.identity_enabled && p.tag.is_some()) { x += self.guild_tag_sized(c, &t, x, nb, 14.0) + 8.5; }
            ui::label_bl(c, &self.text, &ts, x, nb + 1.5, self.st(13.0, 500, "text-muted"), w - x - RIGHT_PAD);
        }
        self.media.cur = Some((m.channel_id, m.id));
        for it in &l.items {
            match it {
                Item::Text { p, x, top } => p.paint(c, Point::new(*x, y + top)),
                Item::Links { rects } => {
                    for (r, u) in rects { self.hits.push((r.with_offset((0.0, y)), Action::Ct(pins::CtAction::OpenLink(u.clone())))); }
                }
                Item::Reveal { rects } => {
                    for (r, k) in rects { self.hits.push((r.with_offset((0.0, y)), Action::RevealSpoiler(*k))); }
                }
                Item::Bullet { x, cy } => ui::circle(c, x + 2.5, y + cy, 2.4, self.theme.c("text-default")),
                Item::Code { p, r } => {
                    let r = r.with_offset((0.0, y));
                    ui::rrect(c, r, 4.0, self.theme.c("background-surface-high"));
                    ui::stroke_rrect(c, r, 4.0, 1.0, white(0.08));
                    p.paint(c, Point::new(r.left + 8.0, r.top + 8.0));
                }
                Item::Bar { x, top, h } => ui::rrect(c, Rect::from_xywh(*x, y + top, 4.0, *h), 2.0, self.theme.c("background-mod-strong")),
                Item::Image { url, r, spoiler } => {
                    let r = r.with_offset((0.0, y));
                    let masque = spoiler.filter(|k| !self.revealed.contains(k));
                    if let Some(k) = masque {
                        // officiel : aplat gris opaque arrondi + pastille noire « SPOILER » ; toucher = révéler
                        ui::rrect(c, r, IMG_R, Color::from_rgb(0x55, 0x58, 0x60));
                        let pill = Rect::from_xywh(r.center_x() - 43.5, r.center_y() - 18.5, 87.0, 37.0);
                        ui::rrect(c, pill, 18.5, Color::from_rgb(0x11, 0x14, 0x15));
                        ui::label_centered(c, &self.text, "SPOILER", pill, Style::new(15.0, 700, Color::WHITE), Some(1));
                        self.hits.push((r, Action::RevealSpoiler(k)));
                    } else {
                        match self.image_visible(c, r, url) { Some(img) => ui::image_rrect(c, &img, r, IMG_R), None => ui::rrect(c, r, IMG_R, self.theme.c("background-mod-subtle")) }
                        self.media_tap(r, url);
                    }
                }
                Item::Reaction { r, url, emoji, count, me } => {
                    let r = r.with_offset((0.0, y));
                    ui::rrect(c, r, 8.0, if *me { ui::alpha(self.theme.c("background-brand"), 0.25) } else { self.theme.c("background-mod-subtle") });
                    if *me { ui::stroke_rrect(c, r, 8.0, 1.0, self.theme.c("reaction-border-reacted-default")); }
                    let icone = Rect::from_xywh(r.left + 8.0, r.center_y() - 9.0, 18.0, 18.0);
                    if let Some(img) = url.as_deref().and_then(|u| self.image_visible(c, icone, u)) {
                        ui::image_rrect(c, &img, icone, 0.0);
                    } else { ui::label_vc(c, &self.text, emoji, r.left + 8.0, r.top, r.height(), Style::new(16.0, 400, self.theme.c("text-default")), 22.0); }
                    ui::label_vc(c, &self.text, &count.to_string(), r.left + 31.0, r.top, r.height(), self.st(14.0, 600, if *me { "reaction-text-reacted-default" } else { "reaction-text-default" }), 40.0);
                    self.hits.push((r, Action::React { ch: m.channel_id, msg: m.id, emoji: emoji.clone(), me: *me }));
                }
                Item::Part(p) => self.paint_part(c, p, y),
            }
        }
        if pending { c.restore(); }
    }

    /// Mise en page de la barre d'écriture : paragraphe du texte (retours à la ligne auto et `\n`), hauteur.
    pub(crate) fn composer_metrics(&self, chid: Id) -> ComposerMetrics {
        let has_text = self.slash.commande.is_some() || !self.composer.is_empty() || self.attach_has_files(chid);
        let right = self.w - 16.0 + 0.8;
        let icons_w = if has_text { 46.0 + 35.6 + 12.0 } else { 3.0 * 37.0 + 8.0 };
        let fw = right - icons_w - COMPO_FIELD_X;
        if self.composer.is_empty() { return ComposerMetrics { pill_h: COMPO_MIN_H, has_text, fw, lines: 1, para: None }; }
        // une ligne vide finale (texte terminé par un retour) doit compter : espace insécable de largeur nulle
        let mut txt = self.composer.clone();
        if txt.ends_with('\n') { txt.push('\u{200b}'); }
        let st = self.st(16.0, 500, "text-default").lh(COMPO_LH / text::font_scale());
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
        ui::fill(c, Rect::from_xywh(0.0, top + HEADER_H - 0.9, w, 0.9), white(0.14));
        self.icons.draw(c, "ArrowLargeLeftIcon", 16.4, top + 20.4, 24.0, self.theme.c("icon-muted"));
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
                let u = ch.recipients.first().cloned().unwrap_or_default();
                self.avatar(c, &u, 55.1, top + 16.0, 32.0, true);
                tx = 98.8;
                let nw = self.draw_display_name(c, &u, tx, top + 36.5, 17.5, w - tx - 130.0);
                self.icons.draw(c, "ChevronSmallRightIcon", tx + nw + 1.5, top + 24.0, 18.0, self.theme.c("icon-muted"));
            }
            _ if self.draw_thread_header(c, &ch, top) => { tx = 56.0; }
            _ => {
                tx = 56.0;
                let (title, icon) = self.channel_title(&ch);
                self.icons.draw(c, icon, tx, top + 19.5, 20.0, self.theme.c("icon-muted"));
                let tw = ui::label_bl(c, &self.text, &title, tx + 24.0, top + 36.5, self.st(17.5, 700, "text-strong"), w - tx - 90.0);
                self.icons.draw(c, "ChevronSmallRightIcon", tx + 24.0 + tw + 1.5, top + 24.0, 18.0, self.theme.c("icon-muted"));
            }
        }
        let _ = tx;
        let right: &[&str] = match ch.kind { ChannelType::Dm => &["PhoneCallIcon", "VideoIcon", "MagnifyingGlassIcon"], ChannelType::GroupDm => &["PhoneCallIcon", "MagnifyingGlassIcon"], _ if ch.guild_id.is_some() => &["GroupIcon", "MagnifyingGlassIcon"], _ => &["MagnifyingGlassIcon"] };
        for (k, ic) in right.iter().rev().enumerate() {
            let icon = if self.icons.has(ic) { *ic } else { "MagnifyingGlassIcon" };
            self.icons.draw(c, icon, w - 24.8 - 20.0 - k as f32 * 42.8, top + 21.9, 20.0, self.theme.c("icon-muted"));
        }
        self.chat_header_hits(&ch, top, HEADER_H);

        // indicateur de saisie
        if ecrit_h > 0.0 {
            let s = match typers.len() { 1 => format!("{} est en train d'écrire…", typers[0]), 2 => format!("{} et {} sont en train d'écrire…", typers[0], typers[1]), _ => "Plusieurs personnes sont en train d'écrire…".into() };
            let y = pill_top - 8.0 - tray_h - bar_h - ECRIT_H + 1.0;
            for k in 0..3 { ui::circle(c, 22.0 + k as f32 * 7.0, y + 10.0, 2.5, self.theme.c("text-default")); }
            ui::label_vc(c, &self.text, &s, 48.0, y, 20.0, self.st(12.0, 500, "text-default"), w - 64.0 - if self.store.slowmode_secs(&ch) > 0 { 80.0 } else { 0.0 });
        }

        // zone de saisie : une seule pilule
        ui::fill(c, Rect::from_xywh(0.0, pill_top - 8.0 - tray_h - bar_h, w, h - pill_top + 8.0 + tray_h + bar_h), self.theme.c("chat-background"));
        if self.store.can_send(&ch) { self.draw_lent(c, &ch, pill_top - 20.0 - tray_h - bar_h); }
        { let haut = pill_top - 8.0 - tray_h - bar_h - if typers.is_empty() { 0.0 } else { 22.0 }; self.dessiner_interactions(c, chid, haut); }
        if !self.store.can_send(&ch) {
            // pas de SEND_MESSAGES : barre inerte et message, comme l'officiel (aucune saisie, aucun envoi)
            let pill = Rect::from_xywh(16.0, pill_top, w - 32.0 + 0.8, pill_h);
            ui::rrect(c, pill, pill_h / 2.0, Color::from_rgb(26, 25, 30));
            ui::label_vc(c, &self.text, "Tu n'as pas la permission d'envoyer des messages dans ce salon.", pill.left + 20.0, pill_top, pill_h, self.st(14.0, 500, "text-muted"), pill.width() - 40.0);
            if self.focus == Focus::Composer { self.focus = Focus::None; }
            return;
        }
        self.draw_attach_tray(c, chid, pill_top - 8.0 - tray_h - bar_h);
        self.draw_compose_bar(c, chid, pill_top);
        let pill = Rect::from_xywh(16.0, pill_top, w - 32.0 + 0.8, pill_h);
        let barre_h = self.compose_bar_h(chid);
        if barre_h > 0.0 {
            // bandeau de réponse/édition : même conteneur arrondi que la pilule (section du haut séparée par un trait)
            ui::rrect_radii(c, pill, [0.0, 0.0, COMPO_R, COMPO_R], Color::from_rgb(26, 25, 30));
            let tout = Rect::from_ltrb(pill.left, pill.top - barre_h, pill.right, pill.bottom);
            ui::stroke_rrect(c, tout.with_inset((0.45, 0.45)), COMPO_R, 0.9, white(0.16));
        } else {
            ui::rrect(c, pill, COMPO_R, Color::from_rgb(26, 25, 30));
            ui::stroke_rrect(c, pill.with_inset((0.45, 0.45)), COMPO_R, 0.9, white(0.16));
        }
        // les boutons restent à la hauteur de la dernière ligne (ancrés en bas, comme l'officiel)
        let base_y = pill_top + pill_h - COMPO_MIN_H;
        self.icons.draw(c, "PlusLargeIcon", 34.2, base_y + 18.4, 20.0, self.theme.c("icon-muted"));
        self.hits.push((Rect::from_xywh(16.0, base_y, 45.0, COMPO_MIN_H), Action::Attach(attach::AttachAction::Open)));
        let has_text = cm.has_text;
        self.medias.send_rect = None;
        let field_x = COMPO_FIELD_X;
        let fw = cm.fw;
        let (title, _) = self.channel_title(&ch);
        let placeholder = self.indication_slash().unwrap_or_else(|| match ch.kind { ChannelType::Dm => format!("Envoyer un message à @{title}"), ChannelType::GroupDm => format!("Envoyer un message à {title}"), _ => format!("Envoyer un message dans #{title}") });
        if has_text {
            let mut cur_x = field_x;
            let mut cur_y = base_y + 18.0;
            if self.composer.is_empty() {
                ui::label_vc(c, &self.text, &placeholder, field_x, pill_top, pill_h, self.st(16.0, 500, "channel-text-area-placeholder"), fw);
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
                cur_y = top0 - scroll + (n - 1) as f32 * COMPO_LH + (COMPO_LH - 21.0) / 2.0;
            }
            if self.focus == Focus::Composer && self.blink_on() { ui::fill(c, Rect::from_xywh(cur_x + 1.0, cur_y, 1.5, 21.0), self.theme.c("text-default")); }
            let sr = Rect::from_xywh(pill.right - 11.0 - 35.6, base_y + 10.5, 35.6, 35.6);
            let bloque = self.lent_bloque(chid);
            ui::rrect(c, sr, 8.0, self.theme.c(if bloque { "background-mod-normal" } else { "background-brand" }));
            self.icons.draw(c, "SendMessageIcon", sr.left + 7.8, sr.top + 7.8, 20.0, if bloque { self.theme.c("icon-muted") } else { Color::WHITE });
            self.icons.draw(c, "ReactionIcon", sr.left - 34.1, base_y + 18.4, 20.0, self.theme.c("icon-muted"));
            self.hits.push((Rect::from_xywh(sr.left - 43.0, base_y, 40.0, COMPO_MIN_H), Action::Ux(actions::UxAction::OpenPicker(actions::PickFor::Composer))));
            if !bloque { self.hits.push((sr, Action::Send)); }
            self.medias.send_rect = Some(sr);
        } else {
            ui::label_vc(c, &self.text, &placeholder, field_x, pill_top, pill_h, self.st(16.0, 500, "channel-text-area-placeholder"), fw);
            if self.focus == Focus::Composer && self.blink_on() { ui::fill(c, Rect::from_xywh(field_x, pill_top + 18.0, 1.5, 21.0), self.theme.c("text-default")); }
            for (k, ic) in ["MicrophoneIcon", "ReactionIcon", "GiftIcon"].iter().enumerate() {
                self.icons.draw(c, ic, pill.right - 22.0 - 24.0 - k as f32 * 37.0, pill_top + 16.4, 24.0, self.theme.c("icon-muted"));
            }
            self.hits.push((Rect::from_xywh(pill.right - 22.0 - 24.0 - 37.0 - 6.0, pill_top, 36.0, pill_h), Action::Ux(actions::UxAction::OpenPicker(actions::PickFor::Composer))));
        }
        self.hits.push((Rect::from_xywh(field_x - 8.0, pill_top, fw + 8.0, pill_h), Action::Focus(Focus::Composer)));
        if self.slash.commande.is_some() || (bar_h == 0.0 && tray_h == 0.0) { self.dessiner_slash(c, ch.guild_id, pill_top - 8.0); }
        self.gal_haut_compositeur(pill_top - 8.0 - tray_h - bar_h);
        self.draw_attach_sheet(c);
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
                ui::circle(c, AVATAR_X + 20.0, y + 20.0, 20.0, self.theme.c("background-mod-subtle"));
                ui::rrect(c, Rect::from_xywh(CONTENT_X, y + 4.0, 120.0, 14.0), 7.0, self.theme.c("background-mod-subtle"));
                ui::rrect(c, Rect::from_xywh(CONTENT_X, y + 28.0, w - 120.0 - k as f32 * 12.0, 14.0), 7.0, self.theme.c("background-mod-subtle"));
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
            let header = match prev {
                None => true,
                Some(p) => p.author.id != m.author.id || m.id.timestamp_ms().saturating_sub(p.id.timestamp_ms()) > 7 * 60_000 || m.kind == 19 || !same_day
                || super::msgparts::is_system(m.kind) || super::msgparts::is_system(p.kind) || m.commande().is_some(),
            };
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
                            .unwrap_or(MsgLayout2 { height: 0.0, header, name_bl: 0.0, day_line: None, reply_bl: None, items: vec![] })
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
            if let Err(e) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.paint_msg2(c, &l, m, y, is_pending))) {
                c.restore_to_count(saved);
                phx_core::diag::report("dessin d'un message", &format!("{} (message {})", phx_core::diag::panic_text(&*e), m.id.0));
                // évite de reboucler : mise en page vide pour ce message
                self.layouts2.insert(key, MsgLayout2 { height: l.height, header, name_bl: 0.0, day_line: None, reply_bl: None, items: vec![] });
                continue;
            }
            self.layouts2.insert(key, l);
        }
        y -= sep;
        if reached_start && y > top - 400.0 {
            let (title, _) = self.channel_title(ch);
            let hy = y - 150.0;
            ui::circle(c, 16.0 + 34.0, hy + 34.0, 34.0, self.theme.c("background-mod-normal"));
            self.icons.draw(c, "TextIcon", 16.0 + 14.0, hy + 14.0, 40.0, self.theme.c("text-strong"));
            ui::label(c, &self.text, &format!("Bienvenue dans #{title} !"), 16.0, hy + 80.0, self.st(24.0, 800, "text-strong"), w - 32.0);
            ui::label(c, &self.text, &format!("C'est le début du salon #{title}."), 16.0, hy + 114.0, self.st(14.0, 400, "text-muted"), w - 32.0);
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
        assert_eq!(App::nom_reponse(&a, &[b.clone()]), "Clem");
        assert_eq!(App::nom_reponse(&a, &[a.clone()]), "@Clem");
        let r = App::runs_apercu("\n<@123> salut\nsuite <:x:5>");
        assert!(r.iter().any(|x| x.kind == markdown::RunKind::UserMention(123)));
        assert!(!r.iter().any(|x| x.text.contains("suite")));
    }
}
