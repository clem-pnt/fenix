//! Parties riches d'un message (design mobile 2025) : messages système, stickers, sondages,
//! messages transférés, fichiers / vidéos / audio / vocaux, emojis personnalisés, embeds complets.
//! La mise en page produit des primitives (`Part`) relatives au haut du bloc ; le dessin est trivial.
use super::*;
use skia_safe::{Paint, Point};
use std::cell::RefCell;

const AVATAR_X: f32 = 11.75;
const CONTENT_X: f32 = 63.6;
const LH: f32 = 24.8;
const DESC: f32 = 6.0;
const GROUP_GAP: f32 = 38.0;
// message d'arrivée : décalages mesurés sur refs-esp/ajust1.jpg
const BIENV_STAMP_DY: f32 = 18.75;
const BIENV_BTN_DY: f32 = 12.6;
const BIENV_BTN_H: f32 = 39.0;
const BIENV_BTN_R: f32 = 8.0;
const BIENV_BTN_PAD: f32 = 15.0;
const IMG_GAP: f32 = 13.1;
const IMG_R: f32 = 15.2;

fn white(a: f32) -> Color { Color::from_argb((a * 255.0).round() as u8, 255, 255, 255) }

/// Primitive de dessin (coordonnées relatives au haut du message).
pub(crate) enum Part {
    Para { p: Paragraph, x: f32, top: f32 },
    Fill { r: Rect, radius: f32, color: Color },
    Stroke { r: Rect, radius: f32, w: f32, color: Color },
    Radii { r: Rect, radii: [f32; 4], color: Color },
    Circle { cx: f32, cy: f32, r: f32, color: Color },
    Icon { name: &'static str, x: f32, y: f32, size: f32, color: Color },
    /// Image recadrée (cover) ; repli si l'URL échoue ; fond si rien n'est chargé.
    Image { url: Option<String>, fallback: Option<String>, r: Rect, radius: f32, bg: Option<Color> },
    /// GIF vidéo (mp4 muet en boucle) dessiné par-dessus la vignette quand une image décodée existe.
    Gifv { url: String, r: Rect, radius: f32 },
    /// Image contenue (stickers) ; carte de repli avec le nom si le chargement échoue.
    Sticker { url: String, r: Rect, name: String },
    /// Barres d'une forme d'onde (valeurs 0..1).
    Wave { r: Rect, bars: Vec<f32>, color: Color },
    /// Zone touchable (réponse de sondage, bouton d'appli, fil) : voir components.rs.
    Hit { r: Rect, a: Action },
    /// Zone média : visionneuse, lecture audio (media.rs).
    Media(super::media::MP),
}

/// Barres d'une forme d'onde ; `color(i)` donne la couleur de chaque barre (progression de lecture).
pub(crate) fn paint_wave(c: &Canvas, r: Rect, bars: &[f32], color: impl Fn(usize) -> Color) {
    let n = bars.len().max(1) as f32;
    let step = r.width() / n;
    for (i, v) in bars.iter().enumerate() {
        let h = (2.0 + v * (r.height() - 2.0)).min(r.height());
        let bx = r.left + i as f32 * step + (step - 2.0) / 2.0;
        ui::rrect(c, Rect::from_xywh(bx, r.center_y() - h / 2.0, 2.0, h), 1.0, color(i));
    }
}

// ------------------------------------------------------------------ emojis personnalisés

thread_local! {
    /// Emojis personnalisés rencontrés par `build_runs` (ordre des placeholders), consommés par la mise en page.
    static EMOJIS: RefCell<Vec<(u64, bool, bool)>> = const { RefCell::new(Vec::new()) };
}

/// À appeler au début de la mise en page d'un message.
pub(crate) fn emoji_reset() { EMOJIS.with(|e| e.borrow_mut().clear()); }

/// Vrai si le texte ne contient que des emojis personnalisés (au plus 30) : affichage « jumbo ».
pub(crate) fn emoji_jumbo(runs: &[markdown::Run]) -> bool {
    let mut n = runs.iter().filter(|r| matches!(r.kind, markdown::RunKind::CustomEmoji { .. })).count();
    for r in runs {
        match r.kind {
            markdown::RunKind::CustomEmoji { .. } => {}
            markdown::RunKind::Text if !r.flags.code => match emojis_unicode(&r.text) { Some(k) => n += k, None => return false },
            _ => return false,
        }
    }
    n > 0 && n <= 30
}

/// Nombre d'emojis Unicode si le texte n'est fait que d'emojis et d'espaces (sinon None).
/// Séquences ZWJ, sélecteurs de variante, tons de peau, drapeaux et keycaps comptent pour un seul emoji.
pub(crate) fn emojis_unicode(s: &str) -> Option<usize> {
    let mut n = 0;
    let mut joint = false;
    let mut drapeau = false;
    let mut keycap_attente = false;
    for c in s.chars() {
        let u = c as u32;
        if c.is_whitespace() { if keycap_attente { return None; } joint = false; drapeau = false; continue; }
        let lien = matches!(u, 0x200D | 0xFE0E | 0xFE0F | 0x20E3 | 0x1F3FB..=0x1F3FF | 0xE0020..=0xE007F);
        if lien { if u == 0x200D { joint = true; } if u == 0x20E3 && keycap_attente { n += 1; keycap_attente = false; } continue; }
        let indicatif = (0x1F1E6..=0x1F1FF).contains(&u);
        let emoji = indicatif || matches!(u, 0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2300..=0x23FF | 0x2B00..=0x2BFF | 0x2190..=0x21FF | 0x2934 | 0x2935 | 0x3030 | 0x303D | 0x3297 | 0x3299 | 0xA9 | 0xAE | 0x203C | 0x2049 | 0x2122 | 0x2139 | 0x24C2 | 0x25AA..=0x25FE);
        let keycap = c.is_ascii_digit() || c == '#' || c == '*';
        if keycap_attente || (!emoji && !keycap) { return None; }
        if keycap { keycap_attente = true; continue; }
        if joint { joint = false; }
        else if indicatif && drapeau { drapeau = false; }
        else { n += 1; drapeau = indicatif; }
    }
    if keycap_attente { return None; }
    Some(n)
}

/// Remplace un emoji personnalisé par un emplacement réservé dans le paragraphe.
pub(crate) fn emoji_placeholder(b: &mut ParagraphBuilder, id: u64, animated: bool, hidden: bool, base_size: f32, jumbo: bool) {
    let s = if jumbo { 48.0 } else { base_size * 1.375 } * text::font_scale();
    b.add_placeholder(&PlaceholderStyle::new(s, s, PlaceholderAlignment::Middle, TextBaseline::Alphabetic, 0.0));
    EMOJIS.with(|e| e.borrow_mut().push((id, animated, hidden)));
}

/// Messages rendus comme messages système (icône + phrase).
pub(crate) fn is_system(kind: u8) -> bool { matches!(kind, 1..=11 | 18 | 46) }

/// Format des vignettes fixes demandé au proxy (comme l'officiel) : Skia est compilé avec WebP.
pub(crate) const PROXY_FORMAT: &str = "webp";

fn est_gif(url: &str) -> bool { url.split(['?', '#']).next().unwrap_or("").to_ascii_lowercase().ends_with(".gif") }

/// URL du proxy média redimensionnée, en conservant les paramètres existants de la requête.
pub(crate) fn proxy_resize(proxy: &str, w: u32, h: u32) -> String {
    if est_gif(proxy) { return proxy.to_owned(); }
    let sep = if proxy.contains('?') { '&' } else { '?' };
    format!("{proxy}{sep}format={PROXY_FORMAT}&width={w}&height={h}")
}

pub(crate) fn decode_b64(s: &str) -> Vec<u8> {
    let val = |c: u8| -> Option<u32> {
        match c { b'A'..=b'Z' => Some((c - b'A') as u32), b'a'..=b'z' => Some((c - b'a' + 26) as u32), b'0'..=b'9' => Some((c - b'0' + 52) as u32),
            b'+' | b'-' => Some(62), b'/' | b'_' => Some(63), _ => None }
    };
    let mut out = vec![]; let mut acc = 0u32; let mut bits = 0;
    for c in s.bytes() {
        let Some(v) = val(c) else { continue };
        acc = (acc << 6) | v; bits += 6;
        if bits >= 8 { bits -= 8; out.push((acc >> bits) as u8); acc &= (1 << bits) - 1; }
    }
    out
}

/// Taille de fichier à la française (« 12,06 Ko »).
pub(crate) fn file_size(n: u64) -> String {
    let units = ["octets", "Ko", "Mo", "Go"];
    let mut v = n as f64; let mut u = 0;
    while v >= 1024.0 && u < 3 { v /= 1024.0; u += 1; }
    if u == 0 { format!("{n} octets") } else { format!("{v:.2} {}", units[u]).replace('.', ",") }
}

fn duration(secs: f64) -> String { let s = secs.max(0.0).round() as u64; format!("{}:{:02}", s / 60, s % 60) }

/// Rééchantillonne une forme d'onde en `n` barres (0..1).
pub(crate) fn wave_bars(samples: &[u8], n: usize) -> Vec<f32> {
    if n == 0 { return vec![]; }
    if samples.is_empty() { return vec![0.0; n]; }
    (0..n).map(|i| {
        let a = i * samples.len() / n; let b = (((i + 1) * samples.len()) / n).max(a + 1).min(samples.len());
        let s = &samples[a..b];
        s.iter().map(|v| *v as f32).sum::<f32>() / s.len() as f32 / 255.0
    }).collect()
}

/// Messages d'accueil de Discord (arrivée sur le serveur), indexés par horodatage % 13.
const JOIN: [(&str, &str); 13] = [
    ("", " a rejoint la fête."),
    ("", " est là."),
    ("Bienvenue, ", ". Nous espérons que tu as apporté de la pizza."),
    ("Un ", " sauvage apparaît."),
    ("", " vient d'atterrir."),
    ("", " vient de se glisser dans le serveur."),
    ("", " vient de se pointer !"),
    ("Bienvenue ", ". Dis bonjour !"),
    ("", " a sauté dans le serveur."),
    ("Souhaitez tous la bienvenue à ", " !"),
    ("Content que tu sois là, ", "."),
    ("Contents de te voir, ", "."), // officiel FR (réf. ajust1.jpg) ; les autres libellés ne sont pas vérifiés
    ("Youpi, tu as réussi, ", " !"),
];

#[derive(Clone, Copy)]
enum Seg { Muted, Strong, Plain }

impl App {
    /// URL d'un média : telle quelle avec le vrai Discord ; avec le faux backend, les domaines Discord
    /// sont redirigés vers le CDN local et tout autre hôte externe est bloqué (aucune requête sortante).
    pub(crate) fn local_url(&self, url: &str) -> Option<String> {
        if url.is_empty() { return None; }
        if self.cfg.official || url.starts_with(&self.cfg.cdn) { return Some(url.to_string()); }
        for h in ["https://cdn.discordapp.com/", "https://media.discordapp.net/"] {
            if let Some(r) = url.strip_prefix(h) { return Some(format!("{}/{}", self.cfg.cdn, r)); }
        }
        if url.starts_with("http://127.0.0.1") || url.starts_with("http://localhost") { return Some(url.to_string()); }
        None
    }

    /// URL redimensionnée par le proxy média (vrai Discord) ; URL locale sinon.
    pub(crate) fn proxied(&self, url: &str, proxy: Option<&str>, w: f32, h: f32) -> Option<String> {
        match proxy.filter(|p| self.cfg.official && !p.is_empty()) {
            Some(p) => {
                Some(proxy_resize(p, (w * self.density).round() as u32, (h * self.density).round() as u32))
            }
            None => self.local_url(url),
        }
    }

    fn member_name(&self, m: &Message) -> String {
        m.member.as_ref().and_then(|mb| mb.nick.clone()).unwrap_or_else(|| m.author.display_name().to_string())
    }

    fn segs_para(&self, segs: &[(String, Seg)], size: f32, lh: f32, stamp: Option<&str>, width: f32) -> Paragraph {
        let base = Style::new(size, 400, self.theme.c("text-muted")).lh(lh);
        let mut ps = text::para_style(TextAlign::Left, None);
        ps.set_text_style(&base.to_skia());
        let mut b = ParagraphBuilder::new(&ps, &self.text.fc);
        for (t, s) in segs {
            let st = match s { Seg::Muted => base, Seg::Plain => { let mut x = base; x.color = self.theme.c("text-default"); x } Seg::Strong => { let mut x = base; x.weight = 600; x.color = self.theme.c("text-strong"); x } };
            b.push_style(&st.to_skia()); b.add_text(t); b.pop();
        }
        if let Some(ts) = stamp {
            let mut st = base; st.size = 12.0; st.weight = 500;
            b.push_style(&st.to_skia()); b.add_text(&format!("  {ts}")); b.pop();
        }
        let mut p = b.build();
        p.layout(width.max(1.0));
        p
    }

    fn stamp_of(&self, iso: &str) -> String {
        self.clock.message_stamp(time::parse_iso(iso).unwrap_or(self.clock.now))
    }

    // ------------------------------------------------------------------ messages système

    /// Mise en page d'un message système : icône dans la colonne de l'avatar, phrase grise, pseudo en blanc.
    pub(crate) fn layout_system(&self, m: &Message, y0: f32, width: f32) -> (Vec<chat::Item>, f32) {
        let me = self.store.me.as_ref().map(|u| u.id);
        let who = self.member_name(m);
        let other = m.mentions.first().map(|u| u.display_name().to_string()).unwrap_or_else(|| "quelqu'un".into());
        let group = self.store.channel(m.channel_id).map(|c| c.kind == ChannelType::GroupDm).unwrap_or(m.guild_id.is_none());
        let guild_name = m.guild_id.or_else(|| self.store.channel(m.channel_id).and_then(|c| c.guild_id))
            .and_then(|g| self.store.guild(g)).map(|g| g.name.clone()).unwrap_or_else(|| "Le serveur".into());
        let positive = self.theme.c("icon-feedback-positive");
        let danger = self.theme.c("icon-feedback-critical");
        let muted = self.theme.c("icon-muted");
        let pink = Color::from_rgb(255, 115, 250);
        use Seg::*;
        let s = |t: &str, k: Seg| (t.to_string(), k);
        let (icon, color, segs): (&'static str, Color, Vec<(String, Seg)>) = match m.kind {
            1 => ("ArrowLargeRightIcon", positive, vec![s(&who, Strong), s(" a ajouté ", Muted), s(&other, Strong), s(if group { " au groupe." } else { " au fil." }, Muted)]),
            2 => if m.mentions.first().map(|u| u.id == m.author.id).unwrap_or(false) {
                ("ArrowLargeLeftIcon", danger, vec![s(&who, Strong), s(if group { " a quitté le groupe." } else { " a quitté le fil." }, Muted)])
            } else {
                ("ArrowLargeLeftIcon", danger, vec![s(&who, Strong), s(" a retiré ", Muted), s(&other, Strong), s(if group { " du groupe." } else { " du fil." }, Muted)])
            },
            3 => {
                let call = m.call.clone().unwrap_or_default();
                let missed = me.map(|id| id != m.author.id && !call.participants.contains(&id)).unwrap_or(false);
                let dur = call.ended_timestamp.as_deref().and_then(time::parse_iso).zip(time::parse_iso(&m.timestamp)).map(|(e, b)| {
                    let mins = (e - b).max(0) / 60_000;
                    match mins { 0 => "quelques secondes".to_string(), 1 => "une minute".into(), n if n < 60 => format!("{n} minutes"), n if n < 120 => "une heure".into(), n => format!("{} heures", n / 60) }
                });
                match (missed, dur) {
                    (true, Some(d)) => ("PhoneCallIcon", danger, vec![s("Vous avez manqué un appel de ", Muted), s(&who, Strong), s(&format!(" qui a duré {d}."), Muted)]),
                    (true, None) => ("PhoneCallIcon", danger, vec![s("Vous avez manqué un appel de ", Muted), s(&who, Strong), s(".", Muted)]),
                    (false, Some(d)) => ("PhoneCallIcon", positive, vec![s(&who, Strong), s(&format!(" a démarré un appel qui a duré {d}."), Muted)]),
                    (false, None) => ("PhoneCallIcon", positive, vec![s(&who, Strong), s(" a démarré un appel.", Muted)]),
                }
            }
            4 => ("PencilIcon", muted, vec![s(&who, Strong), s(if group { " a changé le nom du groupe : " } else { " a changé le nom du salon : " }, Muted), s(&m.content, Strong)]),
            5 => ("PencilIcon", muted, vec![s(&who, Strong), s(" a changé l'icône du groupe.", Muted)]),
            6 => ("PinIcon", muted, vec![s(&who, Strong), s(" a épinglé ", Muted), s("un message", Strong), s(" dans ce salon. Voir tous les ", Muted), s("messages épinglés", Strong), s(".", Muted)]),
            7 => {
                let (a, b) = JOIN[(m.id.timestamp_ms() % 13) as usize];
                ("ArrowLargeRightIcon", positive, vec![s(&format!("{a}{who}{b}"), Plain)])
            }
            8..=11 => {
                let n: u32 = m.content.trim().parse().unwrap_or(1);
                let mut v = vec![s(&who, Strong)];
                if n > 1 { v.push(s(" vient de booster le serveur ", Muted)); v.push(s(&format!("{n} fois"), Strong)); v.push(s(" !", Muted)); }
                else { v.push(s(" vient de booster le serveur !", Muted)); }
                if m.kind >= 9 { v.push(s(" ", Muted)); v.push(s(&guild_name, Strong)); v.push(s(" a atteint le ", Muted)); v.push(s(&format!("niveau {} !", m.kind - 8), Strong)); }
                ("BoostGemIcon", pink, v)
            }
            18 => ("ThreadIcon", muted, vec![s(&who, Strong), s(" a commencé un fil : ", Muted), s(&m.content, Strong), s(". Voir tous les ", Muted), s("fils", Strong), s(".", Muted)]),
            // fin de sondage (POLL_RESULT) : textes en anglais comme l'appli officielle (non traduits côté Discord, réf. 06/12/2026)
            46 => {
                let champ = |k: &str| m.embeds.iter().flat_map(|e| e.fields.iter()).find(|f| f.name == k).map(|f| f.value.clone());
                let question = champ("poll_question_text").unwrap_or_default();
                let total: u32 = champ("total_votes").and_then(|v| v.parse().ok()).unwrap_or(0);
                let votes: u32 = champ("victor_answer_votes").and_then(|v| v.parse().ok()).unwrap_or(0);
                let mut v = vec![s(&who, Strong), s("'s poll ", Plain), s(&question, Strong), s(" has closed!", Plain)];
                if let (Some(gagnant), true) = (champ("victor_answer_text"), total > 0) {
                    let pct = (votes as f32 * 100.0 / total as f32).round() as u32;
                    v.push(s("\n", Plain)); v.push(s("The winner was ", Plain)); v.push(s(&gagnant, Strong)); v.push(s(&format!(" ({pct}%)"), Plain));
                }
                ("ListBulletsIcon", muted, v)
            }
            _ => ("CircleInformationIcon", muted, vec![s(&who, Strong)]),
        };
        let stamp = self.stamp_of(&m.timestamp);
        // arrivée (type 7) : horodatage seul sur la ligne suivante, puis bouton « Fais coucou ! »
        // fin de sondage : horodatage sur sa propre ligne (réf.)
        let stamp_46 = format!("\n{stamp}");
        let p = self.segs_para(&segs, 16.0, LH / text::font_scale(), match m.kind { 7 => None, 46 => Some(&stamp_46), _ => Some(&stamp) }, width);
        let bl = y0 + GROUP_GAP - 12.0;
        let top = bl - p.alphabetic_baseline();
        let last = top + p.get_line_metrics().last().map(|l| l.baseline as f32).unwrap_or(p.alphabetic_baseline());
        let isz = if m.kind == 7 { 15.7 } else { 18.0 };
        let hit = Rect::from_xywh(CONTENT_X, top, width, last + DESC - top);
        let mut items = vec![
            chat::Item::Part(Part::Icon { name: icon, x: AVATAR_X + 20.0 - isz / 2.0, y: if m.kind == 7 { bl - 6.7 - isz / 2.0 } else { bl - 14.5 }, size: isz, color }),
            chat::Item::Part(Part::Para { p, x: CONTENT_X, top }),
        ];
        // « a commencé un fil » : ouvre le fil ; « a épinglé un message » : liste des épinglés
        let a = match m.kind {
            18 => self.thread_of_message(m).map(|t| super::pins::CtAction::OpenThread(t)),
            6 => Some(super::pins::CtAction::OpenPins(m.channel_id)),
            46 => m.message_reference.as_ref().and_then(|r| r.message_id).map(|msg| super::pins::CtAction::Jump { ch: m.channel_id, msg }),
            _ => None,
        };
        if let Some(a) = a { items.push(chat::Item::Part(Part::Hit { r: hit, a: Action::Ct(a) })); }
        if m.kind == 7 {
            let sp = text::simple(&self.text, &stamp, self.st(12.0, 400, "text-muted"), width, Some(1), TextAlign::Left);
            let sbl = last + BIENV_STAMP_DY;
            items.push(chat::Item::Part(Part::Para { top: sbl - sp.alphabetic_baseline(), p: sp, x: CONTENT_X }));
            let mut bottom = sbl + DESC;
            let ch = self.store.channel(m.channel_id);
            if me != Some(m.author.id) && ch.map(|c| self.store.can_send(c)).unwrap_or(false) {
                let lab = text::simple(&self.text, "Fais coucou !", Style::new(15.2, 600, self.theme.c("text-strong")), width, Some(1), TextAlign::Left);
                let bw = lab.max_intrinsic_width().ceil() + 2.0 * BIENV_BTN_PAD;
                let br = Rect::from_xywh(CONTENT_X, sbl + BIENV_BTN_DY, bw, BIENV_BTN_H);
                items.push(chat::Item::Part(Part::Fill { r: br, radius: BIENV_BTN_R, color: self.theme.c("background-mod-subtle") }));
                items.push(chat::Item::Part(Part::Stroke { r: br.with_inset((0.5, 0.5)), radius: BIENV_BTN_R, w: 1.0, color: Color::from_argb(41, 255, 255, 255) }));
                let lh = lab.height();
                items.push(chat::Item::Part(Part::Para { top: br.top + (br.height() - lh) / 2.0 - 0.5, p: lab, x: br.left + BIENV_BTN_PAD }));
                items.push(chat::Item::Part(Part::Hit { r: br, a: Action::Ct(super::pins::CtAction::Coucou { ch: m.channel_id, msg: m.id }) }));
                bottom = br.bottom + DESC;
            }
            return (items, bottom + 4.0);
        }
        (items, last + DESC + 4.0)
    }

    // ------------------------------------------------------------------ emojis

    /// Images des emojis personnalisés placés dans les paragraphes de texte (dans l'ordre de construction).
    pub(crate) fn emoji_parts_from_items(&self, items: &[chat::Item]) -> Vec<Part> {
        let mut out = vec![];
        for it in items { if let chat::Item::Text { p, x, top } = it { self.emoji_parts(p, *x, *top, &mut out); } }
        emoji_reset();
        out
    }

    /// Consomme les emojis du paragraphe `p` (déjà mis en page) et ajoute leurs images.
    pub(crate) fn emoji_parts(&self, p: &Paragraph, x: f32, top: f32, out: &mut Vec<Part>) {
        let rects = p.get_rects_for_placeholders();
        if rects.is_empty() { return; }
        let taken: Vec<(u64, bool, bool)> = EMOJIS.with(|e| { let mut v = e.borrow_mut(); let n = rects.len().min(v.len()); v.drain(..n).collect() });
        for (tb, (id, anime, hidden)) in rects.iter().zip(taken) {
            let r = tb.rect.with_offset((x, top));
            if hidden { out.push(Part::Fill { r, radius: 4.0, color: self.theme.c("spoiler-hidden-background") }); continue; }
            let url = self.local_url(&self.emoji_url(Id(id), anime));
            let png = self.local_url(&format!("{}/emojis/{id}.png?size=48", self.cfg.cdn));
            out.push(Part::Image { url, fallback: png, r, radius: 0.0, bg: None });
        }
    }

    pub(crate) fn rich_para(&self, src: &str, st: Style, width: f32, key: u64, x: f32, top: f32, out: &mut Vec<Part>) -> f32 {
        let p = self.runs_para(&markdown::inline(src), st, width.max(1.0), key);
        let h = p.height();
        self.emoji_parts(&p, x, top, out);
        out.push(Part::Para { p, x, top });
        h
    }

    // ------------------------------------------------------------------ parties riches

    /// Pièces jointes non-image, transferts, embeds, stickers et sondage, sous le contenu et les images.
    /// Renvoie le nouveau bas du message.
    pub(crate) fn layout_rich(&self, m: &Message, header: bool, name_bl: f32, mut bottom: f32, width: f32, out: &mut Vec<Part>) -> f32 {
        let start = |b: f32| if header && (b - name_bl).abs() < 0.01 { name_bl + IMG_GAP } else { b + 4.0 };
        let voice = m.flags & msg_flags::IS_VOICE_MESSAGE != 0;
        for a in &m.attachments {
            if a.content_type.as_deref().map(|t| t.starts_with("image/")).unwrap_or(false) { continue; }
            bottom = self.layout_file(a, voice, CONTENT_X, start(bottom), width, out) + 4.0;
        }
        if m.message_reference.as_ref().map(|r| r.kind == 1).unwrap_or(false) || !m.message_snapshots.is_empty() {
            for s in &m.message_snapshots { bottom = self.layout_forward(&s.message, m.id.0, start(bottom), width, out) + 4.0; }
        }
        let masques = m.flags & msg_flags::SUPPRESS_EMBEDS != 0;
        for (i, e) in m.embeds.iter().enumerate().filter(|_| !masques) {
            if let Some(b) = self.layout_embed(e, m.id.0 ^ (i as u64 * 977), CONTENT_X, start(bottom), width, out) { bottom = b + 4.0; }
        }
        if m.embeds.is_empty() && !masques {
            if let Some(code) = super::links::invite_code(&m.content) {
                bottom = self.layout_invite(&code, CONTENT_X, start(bottom), width, out) + 4.0;
            }
        }
        for st in m.sticker_items.iter().take(3) {
            bottom = self.layout_sticker(st, CONTENT_X, start(bottom), out) + 4.0;
        }
        if let Some(poll) = &m.poll { bottom = self.layout_poll(poll, Some((m.channel_id, m.id)), CONTENT_X, start(bottom), width, out) + 4.0; }
        if !m.components.is_empty() { bottom = self.layout_components(m, CONTENT_X, start(bottom), width, out) + 4.0; }
        bottom
    }

    /// Carte d'invitation (discord.gg/x) : bannière, icône, nom, en ligne / membres, ancienneté, bouton.
    fn layout_invite(&self, code: &str, x: f32, top: f32, width: f32, out: &mut Vec<Part>) -> f32 {
        let ew = width.min(432.0);
        let pad = 16.0;
        let inner = ew - 2.0 * pad;
        let mut parts = vec![];
        let bh = 72.0;
        let info = match super::links::invite_cache(code) { Some(Ok(i)) => i, _ => {
            // chargement ou invitation invalide : pas de carte
            return top - 4.0;
        } };
        let gid = info.guild_id.map(|g| g.0).unwrap_or(0);
        parts.push(Part::Radii { r: Rect::from_xywh(x, top, ew, bh), radii: [12.0, 12.0, 0.0, 0.0], color: Color::from_argb(255, 169, 197, 219) });
        if let Some(h) = &info.banner {
            let url = self.local_url(&format!("{}/banners/{gid}/{h}.png?size=480", self.cfg.cdn));
            parts.push(Part::Image { url, fallback: None, r: Rect::from_xywh(x + 1.0, top + 1.0, ew - 2.0, bh - 1.0), radius: 0.0, bg: None });
        }
        let ir = Rect::from_xywh(x + pad, top + bh - 36.0, 72.0, 72.0);
        parts.push(Part::Fill { r: ir.with_outset((3.0, 3.0)), radius: 22.0, color: self.theme.c("embed-background") });
        match info.icon.as_ref().map(|h| format!("{}/icons/{gid}/{h}.png?size=128", self.cfg.cdn)).and_then(|u| self.local_url(&u)) {
            Some(u) => parts.push(Part::Image { url: Some(u), fallback: None, r: ir, radius: 20.0, bg: Some(self.theme.c("background-mod-strong")) }),
            None => parts.push(Part::Fill { r: ir, radius: 20.0, color: self.theme.c("background-mod-strong") }),
        }
        let mut y = ir.bottom + 12.0;
        let p = text::simple(&self.text, &info.name, Style::new(20.0, 700, self.theme.c("text-strong")), inner, Some(1), TextAlign::Left);
        let h = p.height(); parts.push(Part::Para { p, x: x + pad, top: y }); y += h + 4.0;
        let st = self.st(16.0, 400, "text-default");
        let a = format!("{} en ligne", info.online);
        let b = format!("{} membres", info.members);
        let pa = text::simple(&self.text, &a, st, inner, Some(1), TextAlign::Left);
        let pb = text::simple(&self.text, &b, st, inner, Some(1), TextAlign::Left);
        let (aw, bw, lh) = (pa.max_intrinsic_width(), pb.max_intrinsic_width(), pa.height());
        let mut cx = x + pad;
        parts.push(Part::Circle { cx: cx + 5.0, cy: y + lh / 2.0, r: 5.0, color: self.theme.c("status-online") });
        parts.push(Part::Para { p: pa, x: cx + 14.0, top: y }); cx += 14.0 + aw + 12.0;
        if cx + 14.0 + bw > x + ew - pad { y += lh; cx = x + pad; }
        parts.push(Part::Circle { cx: cx + 5.0, cy: y + lh / 2.0, r: 5.0, color: self.theme.c("icon-status-offline") });
        parts.push(Part::Para { p: pb, x: cx + 14.0, top: y }); y += lh;
        if gid != 0 {
            let ms = (gid >> 22) + 1_420_070_400_000;
            let since = format!("depuis {}", self.month_year(ms));
            let p = text::simple(&self.text, &since, st, inner, Some(1), TextAlign::Left);
            let h = p.height(); parts.push(Part::Para { p, x: x + pad, top: y }); y += h;
        }
        y += 12.0;
        let member = info.guild_id.map(|g| self.store.guild(g).is_some()).unwrap_or(false);
        let br = Rect::from_xywh(x + pad, y, inner, 44.0);
        parts.push(Part::Fill { r: br, radius: 8.0, color: Color::from_argb(255, 0, 135, 67) });
        let lab = if member { "Aller sur le serveur" } else { "Rejoindre le serveur" };
        let pl = text::simple(&self.text, lab, Style::new(16.0, 600, Color::WHITE), inner, Some(1), TextAlign::Center);
        let ph = pl.height(); parts.push(Part::Para { p: pl, x: br.left, top: br.top + (br.height() - ph) / 2.0 });
        let act = match info.guild_id.filter(|_| member) { Some(g) => Action::Liens(super::links::LA::GoTo(g)), None => Action::Ct(super::pins::CtAction::OpenLink(format!("https://discord.gg/{code}"))) };
        parts.push(Part::Hit { r: br, a: act });
        y = br.bottom + pad;
        let r = Rect::from_xywh(x, top, ew, y - top);
        out.push(Part::Fill { r, radius: 12.0, color: self.theme.c("embed-background") });
        out.push(Part::Stroke { r: r.with_inset((0.5, 0.5)), radius: 12.0, w: 1.0, color: white(0.06) });
        out.extend(parts);
        r.bottom
    }

    fn month_year(&self, ms: u64) -> String {
        super::tagapercu::mois_annee(ms)
    }

    pub(super) fn gif_embed(&self, e: &Embed) -> Option<String> {
        if e.kind.as_deref() != Some("gifv") { return None; }
        e.video.iter().chain(e.image.iter()).chain(e.thumbnail.iter())
            .flat_map(|m| m.proxy_url.iter().chain(std::iter::once(&m.url)))
            .filter(|url| est_gif(url)).find_map(|url| self.local_url(url))
    }

    /// URL du mp4 d'un embed `gifv` (proxy média de préférence), si aucun vrai .gif n'est disponible.
    pub(super) fn gifv_mp4(&self, e: &Embed) -> Option<String> {
        if e.kind.as_deref() != Some("gifv") { return None; }
        e.video.as_ref().and_then(|m| self.video_media_url(m))
    }

    /// URL lisible d'un média vidéo : proxy de Discord de préférence ; l'URL d'origine seulement si
    /// elle est déjà sur le CDN (jamais d'hôte tiers, jamais discord.com). Faux backend : URL locale.
    pub(super) fn video_media_url(&self, m: &EmbedMedia) -> Option<String> {
        let proxy = m.proxy_url.as_deref().filter(|p| !p.is_empty() && super::gifv::est_video(p));
        if self.cfg.official {
            return proxy.map(str::to_owned)
                .or_else(|| Some(m.url.as_str()).filter(|u| super::gifv::est_video(u) && super::gifv::hote_discord(u)).map(str::to_owned));
        }
        Some(m.url.as_str()).filter(|u| super::gifv::est_video(u)).and_then(|u| self.local_url(u))
    }

    /// URL de streaming d'un embed `video` (pas YouTube : sa `video.url` est une page, pas un fichier).
    pub(super) fn video_embed_url(&self, e: &Embed) -> Option<String> {
        if e.kind.as_deref() != Some("video") { return None; }
        e.video.as_ref().and_then(|m| self.video_media_url(m))
    }

    /// URL de streaming d'une pièce jointe vidéo (CDN signé, tel quel).
    pub(super) fn video_attachment_url(&self, a: &Attachment) -> Option<String> {
        if !a.content_type.as_deref().unwrap_or("").starts_with("video/") { return None; }
        self.attachment_file_url(a)
    }

    pub(super) fn sticker_url(&self, st: &StickerItem) -> Option<String> {
        #[cfg(feature = "lottie")]
        if st.format_type == 3 { return self.local_url(&format!("{}/stickers/{}.json", self.cfg.cdn, st.id.0)); }
        let gif = st.format_type == 4;
        let base = if gif && self.cfg.official { "https://media.discordapp.net" } else { &self.cfg.cdn };
        let ext = if gif { "gif" } else { "png" };
        self.local_url(&format!("{base}/stickers/{}.{ext}?size=320", st.id.0))
    }

    fn layout_sticker(&self, st: &StickerItem, x: f32, top: f32, out: &mut Vec<Part>) -> f32 {
        let s = 160.0;
        let r = Rect::from_xywh(x, top, s, s);
        match (st.format_type, self.sticker_url(st)) {
            #[cfg(not(feature = "lottie"))]
            (3, _) => self.sticker_card(&st.name, r, out),
            (_, None) => self.sticker_card(&st.name, r, out),
            (_, Some(url)) => { out.push(Part::Sticker { url: url.clone(), r, name: st.name.clone() }); out.push(Part::Media(super::media::MP::Tap { r, key: url })); }
        }
        r.bottom
    }

    fn sticker_card(&self, name: &str, r: Rect, out: &mut Vec<Part>) {
        out.push(Part::Fill { r, radius: 12.0, color: self.theme.c("background-mod-subtle") });
        out.push(Part::Icon { name: "StickerIcon", x: r.center_x() - 24.0, y: r.top + 40.0, size: 48.0, color: self.theme.c("icon-muted") });
        let p = text::simple(&self.text, name, self.st(14.0, 600, "text-default"), r.width() - 16.0, Some(2), TextAlign::Center);
        out.push(Part::Para { p, x: r.left + 8.0, top: r.top + 100.0 });
    }

    /// Pièce jointe non-image : vidéo (vignette + lecture), message vocal, audio, fichier.
    pub(crate) fn layout_file(&self, a: &Attachment, voice: bool, x: f32, top: f32, width: f32, out: &mut Vec<Part>) -> f32 {
        let ct = a.content_type.as_deref().unwrap_or("");
        if ct.starts_with("video/") {
            let (iw, ih) = (a.width.filter(|v| *v > 0).unwrap_or(16) as f32, a.height.filter(|v| *v > 0).unwrap_or(9) as f32);
            let maxw = width.min(self.w - CONTENT_X - 12.0).max(1.0);
            let s = (maxw / iw).min(350.0 / ih);
            let r = Rect::from_xywh(x, top, iw * s, ih * s);
            let url = if self.cfg.official && !a.proxy_url.is_empty() { self.proxied(&a.url, Some(&a.proxy_url), r.width(), r.height()) } else { None };
            out.push(Part::Image { url, fallback: None, r, radius: IMG_R, bg: Some(Color::from_rgb(16, 16, 19)) });
            out.push(Part::Circle { cx: r.center_x(), cy: r.center_y(), r: 24.0, color: Color::from_argb(160, 0, 0, 0) });
            out.push(Part::Icon { name: "PlayIcon", x: r.center_x() - 12.0, y: r.center_y() - 12.0, size: 24.0, color: Color::WHITE });
            // toucher : lecteur plein écran en streaming (repli : visionneuse)
            out.push(Part::Media(match self.video_attachment_url(a) {
                Some(url) => super::media::MP::Play { r, url },
                None => super::media::MP::Tap { r, key: a.url.clone() },
            }));
            return r.bottom;
        }
        if ct.starts_with("audio/") && (voice || a.waveform.is_some()) {
            // message vocal : pilule avec bouton lecture, forme d'onde et durée
            let w = width.min(300.0);
            let r = Rect::from_xywh(x, top, w, 48.0);
            out.push(Part::Fill { r, radius: 24.0, color: self.theme.c("background-mod-subtle") });
            out.push(Part::Circle { cx: r.left + 24.0, cy: r.center_y(), r: 16.0, color: self.theme.c("background-brand") });
            out.push(Part::Icon { name: "PlayIcon", x: r.left + 15.0, y: r.center_y() - 9.0, size: 18.0, color: Color::WHITE });
            let dur = duration(a.duration_secs.unwrap_or(0.0));
            let st = self.st(14.0, 500, "text-muted");
            let (dw, _) = ui::measure(&self.text, &dur, st);
            let wl = r.left + 50.0; let wr = r.right - 16.0 - dw - 10.0;
            let n = ((wr - wl) / 4.0).floor().max(1.0) as usize;
            let bars = wave_bars(&decode_b64(a.waveform.as_deref().unwrap_or("")), n);
            let wave = Rect::from_ltrb(wl, r.top + 12.0, wr, r.bottom - 12.0);
            let p = text::simple(&self.text, &dur, st, dw + 2.0, Some(1), TextAlign::Left);
            let (top, dx) = (r.center_y() - p.height() / 2.0, r.right - 16.0 - dw);
            match self.attachment_file_url(a) {
                // forme d'onde et durée dessinées par media.rs (progression, durée restante pendant la lecture)
                Some(url) => out.push(Part::Media(super::media::MP::Voice { r, url, wave, bars, dur: a.duration_secs.unwrap_or(0.0) as f32, dur_p: p, dur_x: dx, dur_top: top })),
                None => { out.push(Part::Wave { r: wave, bars, color: self.theme.c("icon-muted") }); out.push(Part::Para { top, p, x: dx }); }
            }
            return r.bottom;
        }
        // carte de fichier (audio : bouton lecture à la place de l'icône)
        let audio = ct.starts_with("audio/");
        let w = width.min(400.0);
        let r = Rect::from_xywh(x, top, w, 64.0);
        out.push(Part::Fill { r, radius: 8.0, color: self.theme.c("background-mod-muted") });
        out.push(Part::Stroke { r: r.with_inset((0.5, 0.5)), radius: 8.0, w: 1.0, color: white(0.08) });
        if audio {
            out.push(Part::Circle { cx: r.left + 32.0, cy: r.center_y(), r: 18.0, color: self.theme.c("background-brand") });
            out.push(Part::Icon { name: "PlayIcon", x: r.left + 22.0, y: r.center_y() - 10.0, size: 20.0, color: Color::WHITE });
        } else {
            out.push(Part::Icon { name: "PaperIcon", x: r.left + 12.0, y: r.center_y() - 20.0, size: 40.0, color: self.theme.c("icon-link") });
        }
        let tx = r.left + 62.0; let tw = w - 62.0 - 48.0;
        let name = text::simple(&self.text, &a.filename, self.st(16.0, 500, "text-link"), tw, Some(1), TextAlign::Left);
        out.push(Part::Para { top: r.top + 32.0 - name.alphabetic_baseline() - 2.0, p: name, x: tx });
        let mut info = file_size(a.size);
        if audio { if let Some(d) = a.duration_secs { info = format!("{} • {info}", duration(d)); } }
        let sz = text::simple(&self.text, &info, self.st(12.0, 400, "text-muted"), tw, Some(1), TextAlign::Left);
        out.push(Part::Para { top: r.top + 50.0 - sz.alphabetic_baseline(), p: sz, x: tx });
        out.push(Part::Icon { name: "DownloadIcon", x: r.right - 12.0 - 24.0, y: r.center_y() - 12.0, size: 24.0, color: self.theme.c("icon-muted") });
        if audio { if let Some(url) = self.attachment_file_url(a) { out.push(Part::Media(super::media::MP::Audio { card: r, url, dur: a.duration_secs.unwrap_or(0.0) as f32 })); } }
        r.bottom
    }

    /// Message transféré : bandeau « Transféré » puis contenu, dans un bloc à barre gauche.
    fn layout_forward(&self, s: &SnapshotMessage, key: u64, top: f32, width: f32, out: &mut Vec<Part>) -> f32 {
        let bx = CONTENT_X + 16.0; let bw = width - 16.0;
        let mut parts = vec![];
        // bandeau
        let lab = text::simple(&self.text, "Transféré", { let mut st = self.st(14.0, 500, "text-muted"); st.italic = true; st }, bw - 22.0, Some(1), TextAlign::Left);
        let bl = top + 16.0;
        parts.push(Part::Icon { name: "ArrowAngleRightUpIcon", x: bx, y: bl - 13.0, size: 16.0, color: self.theme.c("icon-muted") });
        let lh = lab.alphabetic_baseline();
        parts.push(Part::Para { p: lab, x: bx + 20.0, top: bl - lh });
        let mut bottom = bl + 4.0;
        if !s.content.trim().is_empty() {
            let base = Style::new(16.0, 400, self.theme.c("text-default")).lh(LH / text::font_scale());
            let t = bottom + 4.0;
            let h = self.rich_para(&s.content, base, bw, key ^ 0x5a5a, bx, t, &mut parts);
            bottom = t + h;
        }
        for a in &s.attachments {
            let t = bottom + 6.0;
            if a.content_type.as_deref().map(|t| t.starts_with("image/")).unwrap_or(false) {
                let (iw, ih) = (a.width.filter(|v| *v > 0).unwrap_or(400) as f32, a.height.filter(|v| *v > 0).unwrap_or(300) as f32);
                let sc = (bw / iw).min(300.0 / ih);
                let r = Rect::from_xywh(bx, t, iw * sc, ih * sc);
                let url = self.proxied(&a.url, Some(&a.proxy_url), r.width(), r.height());
                parts.push(Part::Image { url, fallback: None, r, radius: IMG_R, bg: Some(self.theme.c("background-mod-subtle")) });
                bottom = r.bottom;
            } else {
                bottom = self.layout_file(a, s.flags & msg_flags::IS_VOICE_MESSAGE != 0, bx, t, bw, &mut parts);
            }
        }
        for (i, e) in s.embeds.iter().enumerate() {
            if let Some(b) = self.layout_embed(e, key ^ (i as u64 * 131), bx, bottom + 6.0, bw, &mut parts) { bottom = b; }
        }
        for st in s.sticker_items.iter().take(1) { bottom = self.layout_sticker(st, bx, bottom + 6.0, &mut parts); }
        if !s.timestamp.is_empty() {
            let p = text::simple(&self.text, &self.stamp_of(&s.timestamp), self.st(12.0, 500, "text-muted"), bw, Some(1), TextAlign::Left);
            let t = bottom + 6.0; let h = p.height();
            parts.push(Part::Para { p, x: bx, top: t });
            bottom = t + h;
        }
        out.push(Part::Fill { r: Rect::from_xywh(CONTENT_X, top, 4.0, bottom - top + 2.0), radius: 2.0, color: self.theme.c("background-mod-strong") });
        out.extend(parts);
        bottom + 2.0
    }

    /// Embed : bordure de couleur, fournisseur, auteur, titre, description, champs (en ligne),
    /// vignette à droite, image, vidéo / gifv en vignette, pied. Renvoie None si rien à afficher.
    fn layout_embed(&self, e: &Embed, key: u64, x: f32, top: f32, width: f32, out: &mut Vec<Part>) -> Option<f32> {
        let kind = e.kind.as_deref().unwrap_or("rich");
        let has_text = e.title.is_some() || e.description.is_some() || e.author.is_some() || !e.fields.is_empty() || e.footer.is_some();
        // gifv et liens d'image seuls : le média, sans carte
        if kind == "gifv" || (kind == "image" && !has_text) {
            let m = e.thumbnail.as_ref().or(e.image.as_ref())?;
            let (iw, ih) = (m.width.filter(|v| *v > 0).unwrap_or(400) as f32, m.height.filter(|v| *v > 0).unwrap_or(300) as f32);
            let maxw = width.min(self.w - CONTENT_X - 12.0).max(1.0);
            let s = (maxw / iw).min(350.0 / ih).min(1.0);
            let r = Rect::from_xywh(x, top, iw * s, ih * s);
            let vignette = self.proxied(&m.url, m.proxy_url.as_deref(), r.width(), r.height());
            let gif = self.gif_embed(e); let a_gif = gif.is_some();
            let (url, fallback) = if kind == "gifv" && gif.is_some() { (gif, vignette) } else { (vignette, None) };
            out.push(Part::Image { url, fallback, r, radius: IMG_R, bg: Some(self.theme.c("background-mod-subtle")) });
            if kind == "gifv" && !a_gif {
                if let Some(url) = self.gifv_mp4(e) { out.push(Part::Gifv { url, r, radius: IMG_R }); }
            }
            out.push(Part::Media(super::media::MP::Tap { r, key: m.url.clone() }));
            return Some(r.bottom);
        }
        let video = e.video.is_some() && kind == "video";
        if !has_text && e.provider.is_none() && e.image.is_none() && e.thumbnail.is_none() { return None; }
        let ew = width.min(432.0);
        let (pl, pr) = (16.0, 16.0);
        let inner = ew - pl - pr;
        // la vignette à droite seulement pour les embeds texte (pas pour une vidéo, affichée en grand)
        let thumb = e.thumbnail.as_ref().filter(|_| !video && has_text);
        let tw = if thumb.is_some() { inner - 80.0 - 16.0 } else { inner };
        let mut parts = vec![];
        let mut y = top + 12.0;
        let mut first = true;
        let mut gap = |y: &mut f32, g: f32| { if !first { *y += g; } first = false; };
        let tx = x + pl;
        if let Some(pv) = e.provider.as_ref().and_then(|p| p.name.clone()) {
            gap(&mut y, 6.0);
            let p = text::simple(&self.text, &pv, self.st(12.0, 400, "text-muted"), tw, Some(1), TextAlign::Left);
            let h = p.height(); parts.push(Part::Para { p, x: tx, top: y }); y += h;
        }
        if let Some(a) = &e.author {
            gap(&mut y, 6.0);
            let icon = a.icon_url.as_deref().and_then(|u| self.local_url(u));
            let has_icon = a.icon_url.is_some();
            let ax = if has_icon { tx + 32.0 } else { tx };
            let p = text::simple(&self.text, &a.name, self.st(14.0, 600, "text-strong"), tw - (ax - tx), Some(1), TextAlign::Left);
            let h = p.height().max(if has_icon { 24.0 } else { 0.0 });
            if has_icon { parts.push(Part::Image { url: icon, fallback: None, r: Rect::from_xywh(tx, y + (h - 24.0) / 2.0, 24.0, 24.0), radius: 12.0, bg: Some(self.theme.c("background-mod-strong")) }); }
            let ph = p.height();
            parts.push(Part::Para { p, x: ax, top: y + (h - ph) / 2.0 }); y += h;
        }
        if let Some(t) = &e.title {
            gap(&mut y, 6.0);
            let p = text::simple(&self.text, t, Style::new(19.0, 600, self.theme.c(if e.url.is_some() { "text-link" } else { "text-strong" })).lh(24.0 / text::font_scale()), tw, Some(3), TextAlign::Left);
            let h = p.height(); parts.push(Part::Para { p, x: tx, top: y }); y += h;
        }
        let small = Style::new(16.0, 400, self.theme.c("text-default")).lh(22.0 / text::font_scale());
        // l'officiel n'affiche pas la description d'une vidéo (YouTube…)
        if let Some(d) = e.description.as_ref().filter(|_| !video) {
            gap(&mut y, 6.0);
            // aperçus de liens (article, lien, vidéo) : description limitée à 4 lignes comme l'officiel
            let max = if kind == "rich" { None } else { Some(4) };
            let (p, _) = self.runs_para_max(&markdown::inline(d), small, tw.max(1.0), key ^ 7, max);
            let h = p.height();
            self.emoji_parts(&p, tx, y, &mut parts);
            parts.push(Part::Para { p, x: tx, top: y });
            y += h;
        }
        // champs : les champs « inline » consécutifs partagent une ligne (jusqu'à 3 colonnes)
        // sous la vignette, les champs reprennent toute la largeur
        let thumb_end = thumb.map(|t| {
            let (iw, ih) = (t.width.filter(|v| *v > 0).unwrap_or(80) as f32, t.height.filter(|v| *v > 0).unwrap_or(80) as f32);
            top + 12.0 + ih * (80.0 / iw).min(80.0 / ih)
        });
        let mut i = 0;
        while i < e.fields.len() {
            let tw = if thumb_end.map(|b| y + 8.0 >= b).unwrap_or(true) { inner } else { tw };
            let mut row = vec![&e.fields[i]];
            if e.fields[i].inline {
                let max_cols = ((tw + 8.0) / 98.0).floor().clamp(1.0, 3.0) as usize;
                while row.len() < max_cols && i + row.len() < e.fields.len() && e.fields[i + row.len()].inline { row.push(&e.fields[i + row.len()]); }
            }
            gap(&mut y, 8.0);
            let cols = row.len() as f32;
            let cw = (tw - 8.0 * (cols - 1.0)) / cols;
            let mut rh: f32 = 0.0;
            for (k, f) in row.iter().enumerate() {
                let fx = tx + k as f32 * (cw + 8.0);
                let pn = text::simple(&self.text, &f.name, Style::new(16.0, 600, self.theme.c("text-strong")).lh(22.0 / text::font_scale()), cw, None, TextAlign::Left);
                let nh = pn.height();
                parts.push(Part::Para { p: pn, x: fx, top: y });
                let vh = self.rich_para(&f.value, small, cw, key ^ (97 + (i + k) as u64), fx, y + nh + 2.0, &mut parts);
                rh = rh.max(nh + 2.0 + vh);
            }
            y += rh;
            i += row.len();
        }
        // vignette à droite
        let thumb_bottom = thumb.map(|t| {
            let r = Rect::from_xywh(x + ew - pr - 80.0, top + 12.0, 80.0, 80.0);
            let (iw, ih) = (t.width.filter(|v| *v > 0).unwrap_or(80) as f32, t.height.filter(|v| *v > 0).unwrap_or(80) as f32);
            let s = (80.0 / iw).min(80.0 / ih);
            let r = Rect::from_xywh(r.right - iw * s, r.top, iw * s, ih * s);
            let url = self.proxied(&t.url, t.proxy_url.as_deref(), r.width(), r.height());
            parts.push(Part::Image { url, fallback: None, r, radius: 8.0, bg: Some(self.theme.c("background-mod-subtle")) });
            r.bottom
        });
        // grande image ou vignette de vidéo
        let big = if video { e.thumbnail.as_ref() } else { e.image.as_ref() };
        if let Some(im) = big {
            if let Some(tb) = thumb_bottom { y = y.max(tb); }
            gap(&mut y, 16.0);
            let (iw, ih) = (im.width.filter(|v| *v > 0).unwrap_or(16) as f32, im.height.filter(|v| *v > 0).unwrap_or(9) as f32);
            let s = (inner / iw).min(344.0 / ih);
            let r = Rect::from_xywh(tx, y, iw * s, ih * s);
            let url = self.proxied(&im.url, im.proxy_url.as_deref(), r.width(), r.height());
            parts.push(Part::Image { url, fallback: None, r, radius: 12.0, bg: Some(self.theme.c("background-mod-subtle")) });
            if !video { parts.push(Part::Media(super::media::MP::Tap { r, key: im.url.clone() })); }
            if video {
                if let Some(u) = self.video_embed_url(e) {
                    parts.push(Part::Media(super::media::MP::Play { r, url: u }));
                } else if let Some(u) = e.url.clone().or_else(|| e.video.as_ref().map(|v| v.url.clone())).filter(|u| !u.is_empty()) {
                    parts.push(Part::Media(super::media::MP::Open { r, url: u }));
                }
                parts.push(Part::Circle { cx: r.center_x(), cy: r.center_y(), r: 32.0, color: Color::from_argb(170, 30, 30, 30) });
                parts.push(Part::Icon { name: "PlayIcon", x: r.center_x() - 16.0, y: r.center_y() - 16.0, size: 32.0, color: Color::WHITE });
            }
            y = r.bottom;
        }
        if let Some(f) = &e.footer {
            gap(&mut y, 8.0);
            let mut t = f.text.clone();
            if let Some(ts) = &e.timestamp { t = format!("{t} • {}", self.stamp_of(ts)); }
            let has_icon = f.icon_url.is_some();
            let fx = if has_icon { tx + 28.0 } else { tx };
            let p = text::simple(&self.text, &t, self.st(14.0, 500, "text-default"), inner - (fx - tx), Some(2), TextAlign::Left);
            let h = p.height().max(if has_icon { 20.0 } else { 0.0 });
            if has_icon { parts.push(Part::Image { url: f.icon_url.as_deref().and_then(|u| self.local_url(u)), fallback: None, r: Rect::from_xywh(tx, y + (h - 20.0) / 2.0, 20.0, 20.0), radius: 10.0, bg: Some(self.theme.c("background-mod-strong")) }); }
            let ph = p.height();
            parts.push(Part::Para { p, x: fx, top: y + (h - ph) / 2.0 }); y += h;
        } else if let Some(ts) = &e.timestamp {
            gap(&mut y, 8.0);
            let p = text::simple(&self.text, &self.stamp_of(ts), self.st(14.0, 500, "text-default"), inner, Some(1), TextAlign::Left);
            let h = p.height(); parts.push(Part::Para { p, x: tx, top: y }); y += h;
        }
        if let Some(tb) = thumb_bottom { y = y.max(tb); }
        let r = Rect::from_xywh(x, top, ew, y + 12.0 - top);
        let color = e.color.map(ui::rgb).unwrap_or(self.theme.c("background-mod-strong"));
        out.push(Part::Fill { r, radius: 9.0, color: self.theme.c("embed-background") });
        out.push(Part::Stroke { r: r.with_inset((0.5, 0.5)), radius: 9.0, w: 1.0, color: white(0.06) });
        out.push(Part::Radii { r: Rect::from_xywh(r.left, r.top, 4.0, r.height()), radii: [9.0, 0.0, 0.0, 9.0], color });
        out.extend(parts);
        Some(r.bottom)
    }

    /// Sondage : question, réponses (barres de pourcentage, coche si voté), votes, état.
    fn layout_poll(&self, poll: &Poll, target: Option<(Id, Id)>, x: f32, top: f32, width: f32, out: &mut Vec<Part>) -> f32 {
        let w = width.min(432.0);
        let pad = 16.0;
        let inner = w - 2.0 * pad;
        let mut parts = vec![];
        let mut y = top + pad;
        let q = poll.question.text.clone().unwrap_or_default();
        let pq = text::simple(&self.text, &q, self.st(18.0, 600, "text-strong"), inner, None, TextAlign::Left);
        let h = pq.height(); parts.push(Part::Para { p: pq, x: x + pad, top: y }); y += h + 2.0;
        let results = poll.results.clone().unwrap_or_default();
        let count = |id: u32| results.answer_counts.iter().find(|c| c.id == id).map(|c| (c.count, c.me_voted)).unwrap_or((0, false));
        let total: u32 = results.answer_counts.iter().map(|c| c.count).sum();
        let voted = results.answer_counts.iter().any(|c| c.me_voted);
        let expiry = poll.expiry.as_deref().and_then(time::parse_iso);
        let ended = results.is_finalized || expiry.map(|e| e <= self.clock.now).unwrap_or(false);
        // résultats : après un vote, à la fin, ou si « Afficher les résultats » a été touché ; avant le vote, réponses à cocher puis « Voter »
        let afficher = target.map(|(_, m)| self.medias.resultats.contains(&m)).unwrap_or(false);
        let show = voted || ended || afficher;
        let choix: Vec<u32> = target.and_then(|(_, m)| self.medias.sel.get(&m).cloned()).unwrap_or_default();
        let votable = !show && target.is_some();
        let sub = if ended { "Sondage terminé" } else if voted { "Tu as voté" } else if poll.allow_multiselect { "Sélectionne une ou plusieurs réponses" } else { "Sélectionne une réponse" };
        let ps = text::simple(&self.text, sub, self.st(13.0, 500, "text-muted"), inner, Some(1), TextAlign::Left);
        let h = ps.height(); parts.push(Part::Para { p: ps, x: x + pad, top: y }); y += h + 12.0;
        let max = results.answer_counts.iter().map(|c| c.count).max().unwrap_or(0);
        for a in &poll.answers {
            let (n, me) = count(a.answer_id);
            let r = Rect::from_xywh(x + pad, y, inner, 55.0);
            parts.push(Part::Fill { r, radius: 12.0, color: Color::from_rgb(30, 30, 30) });
            if show && total > 0 && n > 0 {
                let frac = n as f32 / total as f32;
                let col = if me { ui::alpha(self.theme.c("background-brand"), 0.45) } else if ended && n == max { ui::alpha(self.theme.c("status-positive"), 0.35) } else { self.theme.c("background-mod-strong") };
                parts.push(Part::Fill { r: Rect::from_xywh(r.left, r.top, (r.width() * frac).max(8.0), r.height()), radius: 8.0, color: col });
            }
            if me { parts.push(Part::Stroke { r: r.with_inset((0.5, 0.5)), radius: 8.0, w: 1.0, color: self.theme.c("background-brand") }); }
            if let Some((ch, msg)) = target.filter(|_| !ended && (!voted || poll.allow_multiselect)) {
                let act = if votable { Action::Medias(super::medias::MA::Select { ch, msg, answer: a.answer_id }) } else { Action::Ct(super::pins::CtAction::Vote { ch, msg, answer: a.answer_id }) };
                parts.push(Part::Hit { r, a: act });
            }
            let mut lx = r.left + 14.0;
            if let Some(em) = &a.poll_media.emoji {
                if let Some(id) = em.id {
                    let url = self.local_url(&self.emoji_url(id, em.animated));
                    let png = self.local_url(&format!("{}/emojis/{}.png?size=48", self.cfg.cdn, id.0));
                    parts.push(Part::Image { url, fallback: png, r: Rect::from_xywh(lx, r.center_y() - 11.0, 22.0, 22.0), radius: 0.0, bg: None });
                    lx += 30.0;
                } else if let Some(nm) = &em.name {
                    let p = text::simple(&self.text, nm, self.st(18.0, 400, "text-default"), 40.0, Some(1), TextAlign::Left);
                    let pw = p.longest_line();
                    parts.push(Part::Para { top: r.center_y() - p.height() / 2.0, p, x: lx }); lx += pw + 8.0;
                }
            }
            // à droite : pourcentage + coche, ou cercle de sélection
            let mut right = r.right - 14.0;
            if show {
                if me {
                    parts.push(Part::Circle { cx: right - 11.0, cy: r.center_y(), r: 11.0, color: self.theme.c("background-brand") });
                    parts.push(Part::Icon { name: "CheckmarkSmallBoldIcon", x: right - 19.0, y: r.center_y() - 8.0, size: 16.0, color: Color::WHITE });
                    right -= 30.0;
                }
                let pct = if total > 0 { (n as f32 * 100.0 / total as f32).round() as u32 } else { 0 };
                let p = text::simple(&self.text, &format!("{pct} %"), self.st(14.0, 600, "text-strong"), 80.0, Some(1), TextAlign::Left);
                let pw = p.longest_line();
                right -= pw;
                parts.push(Part::Para { top: r.center_y() - p.height() / 2.0, p, x: right });
                right -= 10.0;
            } else {
                if choix.contains(&a.answer_id) {
                    parts.push(Part::Circle { cx: right - 11.0, cy: r.center_y(), r: 11.0, color: self.theme.c("background-brand") });
                    parts.push(Part::Icon { name: "CheckmarkSmallBoldIcon", x: right - 19.0, y: r.center_y() - 8.0, size: 16.0, color: Color::WHITE });
                } else {
                    parts.push(Part::Stroke { r: Rect::from_xywh(right - 22.0, r.center_y() - 11.0, 22.0, 22.0), radius: 11.0, w: 2.0, color: self.theme.c("interactive-text-default") });
                }
                right -= 32.0;
            }
            let t = a.poll_media.text.clone().unwrap_or_default();
            let p = text::simple(&self.text, &t, self.st(15.0, 600, "text-strong"), (right - lx).max(1.0), Some(1), TextAlign::Left);
            parts.push(Part::Para { top: r.center_y() - p.height() / 2.0, p, x: lx });
            y += 55.0 + 8.0;
        }
        // bouton « Voter » (grisé tant qu'aucune réponse n'est cochée)
        if votable && !ended {
            let r = Rect::from_xywh(x + pad, y + 4.0, inner, 38.0);
            let actif = !choix.is_empty();
            let brand = self.theme.c("background-brand");
            parts.push(Part::Fill { r, radius: 10.0, color: if actif { brand } else { ui::alpha(brand, 0.5) } });
            let p = text::simple(&self.text, "Voter", Style::new(15.0, 600, if actif { Color::WHITE } else { Color::from_argb(150, 255, 255, 255) }), inner, Some(1), TextAlign::Center);
            parts.push(Part::Para { top: r.center_y() - p.height() / 2.0, p, x: x + pad });
            if let (true, Some((ch, msg))) = (actif, target) { parts.push(Part::Hit { r, a: Action::Medias(super::medias::MA::Vote { ch, msg }) }); }
            y += 4.0 + 38.0 + 10.0;
        }
        // pied : nombre de votes, lien des résultats, temps restant
        let votes = if total <= 1 { format!("{total} vote") } else { format!("{total} votes") };
        let state = if ended { "Sondage terminé".to_string() } else if let Some(e) = expiry {
            let left = (e - self.clock.now).max(0) / 60_000;
            if left >= 24 * 60 { let d = left / (24 * 60); format!("{d} {} restant{}", if d > 1 { "jours" } else { "jour" }, if d > 1 { "s" } else { "" }) }
            else if left >= 60 { let hh = (left + 59) / 60; format!("{hh} {} restant{}", if hh > 1 { "heures" } else { "heure" }, if hh > 1 { "es" } else { "e" }) } else { format!("{} min restantes", left.max(1)) }
        } else { String::new() };
        let lien = if target.is_some() && !voted && !ended { Some(if afficher { "Retour au vote" } else { "Afficher les résultats" }) } else { None };
        let st_f = self.st(14.0, 500, "text-muted");
        let mut ligne = votes;
        if lien.is_none() && !state.is_empty() { ligne = format!("{ligne} • {state}"); }
        let pf = text::simple(&self.text, &ligne, st_f, inner, Some(1), TextAlign::Left);
        let h = pf.height(); let pfw = pf.longest_line();
        parts.push(Part::Para { p: pf, x: x + pad, top: y + 2.0 });
        y += 2.0 + h;
        if let (Some(l), Some((_, msg))) = (lien, target) {
            let (sep, _) = ui::measure(&self.text, " • ", st_f);
            let p0 = text::simple(&self.text, "•", st_f, 20.0, Some(1), TextAlign::Left);
            parts.push(Part::Para { p: p0, x: x + pad + pfw + sep / 2.0 - 3.0, top: y - h + 2.0 });
            let pl = text::simple(&self.text, l, Style::new(14.0, 600, super::medias::accent(self)), inner - pfw - sep, Some(1), TextAlign::Left);
            let lw = pl.longest_line();
            let lx = x + pad + pfw + sep;
            parts.push(Part::Para { p: pl, x: lx, top: y - h + 2.0 });
            parts.push(Part::Hit { r: Rect::from_xywh(lx - 6.0, y - h - 6.0, lw + 12.0, h + 14.0), a: Action::Medias(super::medias::MA::Results(msg)) });
            if !state.is_empty() {
                let ps = text::simple(&self.text, &state, st_f, inner, Some(1), TextAlign::Left);
                let h2 = ps.height(); parts.push(Part::Para { p: ps, x: x + pad, top: y + 2.0 }); y += 2.0 + h2;
            }
        }
        let r = Rect::from_xywh(x, top, w, y + pad - top);
        out.push(Part::Fill { r, radius: 14.0, color: Color::from_rgb(18, 18, 18) });
        out.push(Part::Stroke { r: r.with_inset((0.5, 0.5)), radius: 14.0, w: 1.0, color: Color::from_rgb(42, 42, 42) });
        out.extend(parts);
        r.bottom
    }

    // ------------------------------------------------------------------ dessin

    pub(crate) fn paint_part(&mut self, c: &Canvas, part: &Part, y: f32) {
        match part {
            Part::Para { p, x, top } => p.paint(c, Point::new(*x, y + top)),
            Part::Fill { r, radius, color } => ui::rrect(c, r.with_offset((0.0, y)), *radius, *color),
            Part::Stroke { r, radius, w, color } => ui::stroke_rrect(c, r.with_offset((0.0, y)), *radius, *w, *color),
            Part::Radii { r, radii, color } => ui::rrect_radii(c, r.with_offset((0.0, y)), *radii, *color),
            Part::Circle { cx, cy, r, color } => ui::circle(c, *cx, y + cy, *r, *color),
            Part::Icon { name, x, y: iy, size, color } => self.icons.draw(c, name, *x, y + iy, *size, *color),
            Part::Image { url, fallback, r, radius, bg } => {
                let r = r.with_offset((0.0, y));
                let mut img = None;
                if let Some(u) = url {
                    img = self.image_visible(c, r, u);
                    if img.is_none() && matches!(self.images.get(u), Some(Img::Failed)) {
                        if let Some(f) = fallback { img = self.image_visible(c, r, f); }
                    }
                }
                match img {
                    Some(i) => ui::image_rrect(c, &i, r, *radius),
                    None => {
                        if let Some(b) = bg { ui::rrect(c, r, *radius, *b) }
                        // échec de chargement : icône d'image cassée plutôt qu'un cadre vide
                        if bg.is_some() && url.as_deref().map(|u| matches!(self.images.get(u), Some(Img::Failed))).unwrap_or(true) && r.width() >= 32.0 && r.height() >= 32.0 {
                            self.icons.draw(c, "ImageWarningIcon", r.center_x() - 12.0, r.center_y() - 12.0, 24.0, self.theme.c("text-muted"));
                        }
                    }
                }
            }
            Part::Gifv { url, r, radius } => {
                let r = r.with_offset((0.0, y));
                if let Some(i) = self.gifv_visible(c, r, url) { ui::image_rrect(c, &i, r, *radius); }
            }
            Part::Sticker { url, r, name } => {
                let r = r.with_offset((0.0, y));
                #[cfg(feature = "lottie")]
                if super::lottie::est_lottie(url) {
                    if self.lottie_visible(c, r, url) == super::lottie::Rendu::Echec {
                        let mut tmp = vec![];
                        self.sticker_card(name, r, &mut tmp);
                        for p in &tmp { self.paint_part(c, p, 0.0); }
                    }
                    return;
                }
                match self.image_visible(c, r, url) {
                    Some(img) => {
                        let (iw, ih) = (img.width() as f32, img.height() as f32);
                        let s = (r.width() / iw).min(r.height() / ih);
                        let d = Rect::from_xywh(r.center_x() - iw * s / 2.0, r.center_y() - ih * s / 2.0, iw * s, ih * s);
                        c.draw_image_rect_with_sampling_options(&img, None, d, skia_safe::SamplingOptions::new(skia_safe::FilterMode::Linear, skia_safe::MipmapMode::Linear), &Paint::default());
                    }
                    None => if matches!(self.images.get(url), Some(Img::Failed)) {
                        let mut tmp = vec![];
                        self.sticker_card(name, r, &mut tmp);
                        for p in &tmp { self.paint_part(c, p, 0.0); }
                    },
                }
            }
            Part::Media(mp) => self.paint_media_part(c, mp, y),
            Part::Wave { r, bars, color } => paint_wave(c, r.with_offset((0.0, y)), bars, |_| *color),
            Part::Hit { r, a } => {
                // limitée à la zone visible de la liste (pas de toucher sous l'en-tête ou le compositeur)
                let mut r = r.with_offset((0.0, y));
                if let Some(clip) = c.local_clip_bounds() { if !r.intersect(clip) { return; } }
                self.hits.push((r, a.clone()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn base64_forme_d_onde() {
        assert_eq!(decode_b64("AAAA"), vec![0, 0, 0]);
        assert_eq!(decode_b64("/w=="), vec![255]);
        assert_eq!(decode_b64("SGVsbG8="), b"Hello".to_vec());
        let b = wave_bars(&[0, 255, 0, 255], 2);
        assert!((b[0] - 0.5).abs() < 0.01);
        assert_eq!(wave_bars(&[], 3), vec![0.0; 3]);
    }
    #[test]
    fn tailles() {
        assert_eq!(file_size(500), "500 octets");
        assert_eq!(file_size(12345), "12,06 Ko");
        assert_eq!(duration(3.2), "0:03");
    }
    #[test]
    fn systeme() {
        assert!(is_system(6) && is_system(7) && is_system(18));
        assert!(!is_system(0) && !is_system(19) && !is_system(20));
    }
}

#[cfg(test)]
mod tests_proxy {
    use super::*;
    #[test]
    fn choix_des_urls_animees() {
        let mut app = App::new(phx_core::Config::discord(), "midnight");
        let mut utilisateur = User { avatar: Some("a_hash".into()), ..Default::default() };
        assert!(app.avatar_url(&utilisateur).contains("a_hash.gif?"));
        app.set.lecture_auto = false;
        assert!(app.avatar_url(&utilisateur).contains("a_hash.png?"));
        utilisateur.avatar = Some("fixe".into());
        app.set.lecture_auto = true;
        assert!(app.avatar_url(&utilisateur).contains("fixe.png?"));
        assert!(app.emoji_url(Id(7), true).contains("/7.webp?size=48&animated=true"));
        assert!(!app.emoji_url(Id(7), false).contains("animated"));
    }
    #[test]
    fn url_des_autocollants_par_format() {
        let app = App::new(phx_core::Config::discord(), "midnight");
        let url = |f| app.sticker_url(&StickerItem { id: Id(9), name: "x".into(), format_type: f }).unwrap();
        assert!(url(1).contains("/stickers/9.png"));
        assert!(url(2).contains("/stickers/9.png"));
        assert!(url(4).contains("media.discordapp.net/stickers/9.gif"));
        #[cfg(feature = "lottie")]
        assert!(url(3).ends_with("/stickers/9.json"));
    }
    fn media(url: &str, proxy: Option<&str>) -> EmbedMedia {
        EmbedMedia { url: url.into(), proxy_url: proxy.map(str::to_owned), width: Some(320), height: Some(240) }
    }
    #[test]
    fn selection_des_url_video_et_gifv() {
        let app = App::new(phx_core::Config::discord(), "midnight");
        // gifv Tenor : mp4 via le proxy, jamais l'hôte tiers
        let gifv = Embed { kind: Some("gifv".into()), video: Some(media("https://media.tenor.com/x/a.mp4", Some("https://images-ext-1.discordapp.net/external/h/https/media.tenor.com/x/a.mp4"))), ..Default::default() };
        assert_eq!(app.gifv_mp4(&gifv).as_deref(), Some("https://images-ext-1.discordapp.net/external/h/https/media.tenor.com/x/a.mp4"));
        let sans_proxy = Embed { kind: Some("gifv".into()), video: Some(media("https://media.tenor.com/x/a.mp4", None)), ..Default::default() };
        assert_eq!(app.gifv_mp4(&sans_proxy), None);
        // CDN Discord : URL signée conservée telle quelle
        let cdn = "https://cdn.discordapp.com/attachments/1/2/v.mp4?ex=65&is=66&hm=ab";
        let direct = Embed { kind: Some("video".into()), video: Some(media(cdn, None)), ..Default::default() };
        assert_eq!(app.video_embed_url(&direct).as_deref(), Some(cdn));
        // YouTube : page d'intégration, pas un fichier
        let yt = Embed { kind: Some("video".into()), video: Some(media("https://www.youtube.com/embed/abc", None)), ..Default::default() };
        assert_eq!(app.video_embed_url(&yt), None);
        // un embed image n'est pas un embed vidéo
        assert_eq!(app.video_embed_url(&Embed { kind: Some("image".into()), video: Some(media(cdn, None)), ..Default::default() }), None);
        // pièce jointe : seulement video/*
        let mut a = Attachment { url: cdn.into(), content_type: Some("video/quicktime".into()), ..Default::default() };
        assert_eq!(app.video_attachment_url(&a).as_deref(), Some(cdn));
        a.content_type = Some("image/png".into());
        assert_eq!(app.video_attachment_url(&a), None);
    }
    #[test]
    fn proxy_conserve_les_parametres_signes() {
        let u = proxy_resize("https://media.discordapp.net/attachments/1/2/a.gif?ex=65&is=66&hm=ab", 300, 200);
        assert_eq!(u, "https://media.discordapp.net/attachments/1/2/a.gif?ex=65&is=66&hm=ab");
        assert!(proxy_resize("https://x/a.png", 1, 2).starts_with("https://x/a.png?format=webp"));
        assert!(!u.contains("webp"));
    }
    // images minuscules générées avec ImageMagick : webp statique, GIF animé de 2 images
    const GIF: &[u8] = &[71,73,70,56,57,97,8,0,6,0,240,0,0,255,0,0,0,0,0,33,249,4,0,0,0,0,0,33,255,11,78,69,84,83,67,65,80,69,50,46,48,3,1,0,0,0,44,0,0,0,0,8,0,6,0,0,2,6,132,143,169,203,125,5,0,33,249,4,0,10,0,0,0,44,0,0,0,0,8,0,6,0,128,0,0,255,0,0,0,2,6,132,143,169,203,125,5,0,59];
    #[test]
    fn cache_evince_la_source_la_moins_recente() {
        let mut cache = super::super::animations::Animations::default();
        for i in 0..24 {
            assert!(cache.ajouter(&i.to_string(), skia_safe::Data::new_copy(GIF)).is_empty());
        }
        assert!(cache.visible("0").is_some());
        assert_eq!(cache.ajouter("24", skia_safe::Data::new_copy(GIF)), ["1"]);
        assert!(cache.visible("1").is_none());
    }
    #[test]
    fn decode_gif_premiere_image() {
        let i = skia_safe::Image::from_encoded(skia_safe::Data::new_copy(GIF)).expect("gif décodé");
        assert_eq!((i.width(), i.height()), (8, 6));
    }
    #[test]
    fn decode_png_demande_au_proxy() {
        // PNG 1x1
        let png: &[u8] = &[0x89,0x50,0x4e,0x47,0x0d,0x0a,0x1a,0x0a,0,0,0,0x0d,0x49,0x48,0x44,0x52,0,0,0,1,0,0,0,1,8,6,0,0,0,0x1f,0x15,0xc4,0x89,0,0,0,0x0d,0x49,0x44,0x41,0x54,0x78,0x9c,0x63,0xf8,0xff,0xff,0x3f,0,5,0xfe,2,0xfe,0xa7,0x35,0x81,0x84,0,0,0,0,0x49,0x45,0x4e,0x44,0xae,0x42,0x60,0x82];
        assert!(skia_safe::Image::from_encoded(skia_safe::Data::new_copy(png)).is_some());
    }
}

#[cfg(test)]
mod tests_arrivee {
    use super::*;
    fn a_coucou(l: &[chat::Item]) -> bool {
        l.iter().any(|i| matches!(i, chat::Item::Part(Part::Hit { a: Action::Ct(super::super::pins::CtAction::Coucou { .. }), .. })))
    }
    #[test]
    fn bouton_fais_coucou() {
        let mut app = App::new(phx_core::Config::local("x"), "midnight");
        app.store.me = Some(User { id: Id(1), ..Default::default() });
        app.store.dms.push(Channel { id: Id(50), kind: ChannelType::Dm, ..Default::default() });
        let autre = User { id: Id(2), username: "kevin".into(), ..Default::default() };
        let mk = |a: &User| Message { id: Id::from_timestamp_ms(1_700_000_000_000, 1), channel_id: Id(50), kind: 7, author: a.clone(), timestamp: "2026-12-04T22:04:00+00:00".into(), ..Default::default() };
        // message d'un autre, salon où j'écris : bouton présent
        let (items, h) = app.layout_system(&mk(&autre), 0.0, 300.0);
        assert!(a_coucou(&items));
        // mon propre message : pas de bouton, donc plus court
        let (items_moi, h_moi) = app.layout_system(&mk(&User { id: Id(1), ..Default::default() }), 0.0, 300.0);
        assert!(!a_coucou(&items_moi) && h_moi < h);
        // salon en lecture seule : pas de bouton
        app.store.no_send.insert(Id(50));
        assert!(!a_coucou(&app.layout_system(&mk(&autre), 0.0, 300.0).0));
        app.store.no_send.remove(&Id(50));
        // après l'envoi, le bouton reste (comme l'officiel)
        app.coucou.insert(mk(&autre).id);
        assert!(a_coucou(&app.layout_system(&mk(&autre), 0.0, 300.0).0));
    }
    #[test]
    fn phrase_officielle_fr() {
        assert_eq!(JOIN[11], ("Contents de te voir, ", "."));
    }
}

#[cfg(test)]
mod tests_emojis_jumbo {
    use super::emojis_unicode;
    #[test]
    fn compte_les_emojis_unicode() {
        assert_eq!(emojis_unicode("🫥🫠"), Some(2));
        assert_eq!(emojis_unicode("👍🏽 ❤️"), Some(2));
        assert_eq!(emojis_unicode("👨‍👩‍👧"), Some(1));
        assert_eq!(emojis_unicode("🇫🇷🇯🇵"), Some(2));
        assert_eq!(emojis_unicode("1️⃣"), Some(1));
        assert_eq!(emojis_unicode("salut 👋"), None);
        assert_eq!(emojis_unicode("12"), None);
        assert_eq!(emojis_unicode("  "), Some(0));
    }
}
