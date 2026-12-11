//! Composants d'appli des messages de bots (rangées, boutons, menus de sélection) et vote dans les sondages.
//! Boutons : primaire, secondaire, succès, danger, lien (ouvre le navigateur via la plateforme).
//! Clic : POST /interactions (type 3) avec la session gateway de READY ; le bot répond par MESSAGE_UPDATE.
use super::*;
use super::msgparts::Part;
use super::pins::CtAction;

const BTN_H: f32 = 38.0;
const GAP: f32 = 8.0;

impl App {
    /// Mise en page des composants sous le message ; renvoie le nouveau bas.
    pub(crate) fn layout_components(&self, m: &Message, x: f32, top: f32, width: f32, out: &mut Vec<Part>) -> f32 {
        // Components V2 : les éléments de haut niveau s'empilent ; les rangées classiques gardent leur disposition
        let mut y = top;
        for (i, comp) in m.components.iter().enumerate() {
            let b = if matches!(comp.kind, 9..=14 | 17) {
                self.layout_v2(m, comp, m.id.0 ^ ((i as u64 + 1) * 7919), x, y, width.min(432.0).max(width.min(self.w - x - 12.0)), out)
            } else {
                self.layout_rows(m, std::slice::from_ref(comp), x, y, width, out)
            };
            if b > y { y = b + 8.0; }
        }
        if y > top { y - 8.0 } else { top }
    }

    /// Un composant V2 (ou une rangée d'actions) ; renvoie le bas (égal à `top` si rien n'est dessiné).
    fn layout_v2(&self, m: &Message, comp: &Component, key: u64, x: f32, top: f32, width: f32, out: &mut Vec<Part>) -> f32 {
        match comp.kind {
            17 => {
                let (pl, pr, pt) = (16.0, 12.0, 12.0);
                let ew = width.min(432.0);
                let inner = ew - pl - pr;
                let mut parts = vec![];
                let mut y = top + pt;
                let mut first = true;
                for (i, ch) in comp.components.iter().enumerate() {
                    let b = self.layout_v2(m, ch, key ^ ((i as u64 + 1) * 131), x + pl, y + if first { 0.0 } else { 8.0 }, inner, &mut parts);
                    if b > y + if first { 0.0 } else { 8.0 } { y = b; first = false; }
                }
                let color = comp.accent_color.map(ui::rgb).unwrap_or(self.theme.c("background-mod-strong"));
                let r = Rect::from_xywh(x, top, ew, y + pt - top);
                out.push(Part::Fill { r, radius: 8.0, color: self.theme.c("embed-background") });
                out.push(Part::Stroke { r: r.with_inset((0.5, 0.5)), radius: 8.0, w: 1.0, color: Color::from_argb(15, 255, 255, 255) });
                if comp.accent_color.is_some() { out.push(Part::Radii { r: Rect::from_xywh(r.left, r.top, 4.0, r.height()), radii: [8.0, 0.0, 0.0, 8.0], color }); }
                out.extend(parts);
                r.bottom
            }
            10 => {
                let (_, h) = self.v2_text(comp.content.as_deref().unwrap_or(""), key, x, top, width, out);
                top + h
            }
            9 => {
                let thumb = comp.accessory.as_ref().filter(|a| a.kind == 11);
                let tw = if thumb.is_some() { width - 80.0 - 16.0 } else { width };
                let mut y = top;
                for (i, t) in comp.components.iter().enumerate() {
                    let (_, h) = self.v2_text(t.content.as_deref().unwrap_or(""), key ^ (i as u64 + 1), x, y, tw, out);
                    y += h;
                }
                if let Some(t) = thumb {
                    if let Some(med) = t.media.as_ref() {
                        let r = Rect::from_xywh(x + width - 80.0, top, 80.0, 80.0);
                        out.push(Part::Image { url: self.v2_url(med, r.width(), r.height()), fallback: None, r, radius: 8.0, bg: Some(self.theme.c("background-mod-subtle")) });
                        out.push(Part::Media(super::media::MP::Tap { r, key: med.url.clone() }));
                    }
                    y = y.max(top + 80.0);
                } else if let Some(btn) = comp.accessory.as_ref().filter(|a| a.kind == 2) {
                    y = self.layout_rows(m, std::slice::from_ref(btn), x, y + 8.0, width, out);
                }
                y
            }
            11 => {
                let Some(med) = comp.media.as_ref() else { return top };
                let r = Rect::from_xywh(x, top, 80.0, 80.0);
                out.push(Part::Image { url: self.v2_url(med, 80.0, 80.0), fallback: None, r, radius: 8.0, bg: Some(self.theme.c("background-mod-subtle")) });
                out.push(Part::Media(super::media::MP::Tap { r, key: med.url.clone() }));
                r.bottom
            }
            12 => {
                let items: Vec<&Component> = comp.items.iter().filter(|i| i.media.is_some()).take(10).collect();
                if items.is_empty() { return top; }
                let pattern: &[usize] = match items.len() { 1 => &[1], 2 => &[2], 3 => &[1, 2], 4 => &[2, 2], 5 => &[2, 3], 6 => &[3, 3], 7 => &[1, 3, 3], 8 => &[2, 3, 3], 9 => &[3, 3, 3], _ => &[1, 3, 3, 3] };
                let gap = 4.0;
                let mut y = top;
                let mut k = 0;
                for (ri, n) in pattern.iter().enumerate() {
                    let cw = (width - gap * (*n as f32 - 1.0)) / *n as f32;
                    let rh = if *n == 1 {
                        let med = items[k].media.as_ref().unwrap();
                        let (iw, ih) = (med.width.filter(|v| *v > 0).unwrap_or(16) as f32, med.height.filter(|v| *v > 0).unwrap_or(9) as f32);
                        (width * ih / iw).clamp(80.0, 300.0)
                    } else { cw * if *n == 2 { 0.75 } else { 1.0 } };
                    if ri > 0 { y += gap; }
                    for j in 0..*n {
                        let med = items[k].media.as_ref().unwrap();
                        let r = Rect::from_xywh(x + j as f32 * (cw + gap), y, cw, rh);
                        out.push(Part::Image { url: self.v2_url(med, r.width(), r.height()), fallback: None, r, radius: 8.0, bg: Some(self.theme.c("background-mod-subtle")) });
                        out.push(Part::Media(super::media::MP::Tap { r, key: med.url.clone() }));
                        k += 1;
                    }
                    y += rh;
                }
                y
            }
            13 => {
                let Some(f) = comp.file.as_ref() else { return top };
                let name = f.url.rsplit('/').next().unwrap_or("fichier").split('?').next().unwrap_or("fichier").to_string();
                let a = Attachment { filename: name, url: f.url.clone(), proxy_url: f.proxy_url.clone().unwrap_or_default(), content_type: f.content_type.clone(), ..Default::default() };
                self.layout_file(&a, false, x, top, width, out)
            }
            14 => {
                let pad = if comp.spacing == Some(2) { 16.0 } else { 8.0 };
                if comp.divider { out.push(Part::Fill { r: Rect::from_xywh(x, top + pad, width, 1.0), radius: 0.0, color: Color::from_argb(36, 255, 255, 255) }); }
                top + 2.0 * pad + 1.0 - 8.0
            }
            _ => self.layout_rows(m, std::slice::from_ref(comp), x, top, width, out),
        }
    }

    fn v2_url(&self, med: &ComponentMedia, w: f32, h: f32) -> Option<String> { self.proxied(&med.url, med.proxy_url.as_deref(), w, h) }

    /// Texte markdown d'un Text Display : titres (#), sous-texte (-#), listes, le reste en paragraphes en ligne.
    fn v2_text(&self, src: &str, key: u64, x: f32, top: f32, width: f32, out: &mut Vec<Part>) -> (f32, f32) {
        let body = Style::new(16.0, 400, self.theme.c("text-default")).lh(24.8 / text::font_scale());
        let mut y = top;
        let mut buf: Vec<String> = vec![];
        let mut n = 0u64;
        let mut flush = |buf: &mut Vec<String>, y: &mut f32, n: &mut u64, out: &mut Vec<Part>| {
            if buf.is_empty() { return; }
            *n += 1;
            *y += self.rich_para(&buf.join("\n"), body, width, key ^ (*n * 31), x, *y, out);
            buf.clear();
        };
        for line in src.lines() {
            let t = line.trim_start();
            let head = [("### ", 17.0), ("## ", 19.0), ("# ", 21.0)].into_iter().find(|(p, _)| t.starts_with(p));
            if let Some((p, sz)) = head {
                flush(&mut buf, &mut y, &mut n, out);
                n += 1;
                let st = Style::new(sz, 700, self.theme.c("text-strong")).lh(sz * 1.3 / text::font_scale());
                y += 4.0 + self.rich_para(&t[p.len()..], st, width, key ^ (n * 31), x, y + 4.0, out);
            } else if let Some(sub) = t.strip_prefix("-# ") {
                flush(&mut buf, &mut y, &mut n, out);
                n += 1;
                let st = Style::new(12.0, 400, self.theme.c("text-muted")).lh(16.0 / text::font_scale());
                y += self.rich_para(sub, st, width, key ^ (n * 31), x, y, out);
            } else if let Some(item) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
                buf.push(format!("• {item}"));
            } else { buf.push(line.to_string()); }
        }
        flush(&mut buf, &mut y, &mut n, out);
        (x, y - top)
    }

    fn layout_rows(&self, m: &Message, rows: &[Component], x: f32, top: f32, width: f32, out: &mut Vec<Part>) -> f32 {
        let mut y = top;
        for row in rows {
            let items: Vec<&Component> = if row.kind == 1 { row.components.iter().collect() } else { vec![row] };
            let mut bx = x;
            let mut row_h = 0.0f32;
            for comp in items {
                match comp.kind {
                    2 => {
                        let style = comp.style.unwrap_or(2);
                        let label = comp.label.clone().unwrap_or_default();
                        let emoji = comp.emoji.as_ref().and_then(|e| if e.id.is_none() { e.name.clone() } else { None });
                        let text_label = match (&emoji, label.is_empty()) { (Some(e), true) => e.clone(), (Some(e), false) => format!("{e} {label}"), _ => label.clone() };
                        let st = Style::new(14.0, 600, Color::WHITE);
                        let p = text::simple(&self.text, &text_label, st, (width - 32.0).max(1.0), Some(1), TextAlign::Left);
                        let tw = p.longest_line();
                        let link = style == 5;
                        let bw = (tw + 32.0 + if link { 22.0 } else { 0.0 }).max(60.0).min(width);
                        if bx > x && bx + bw > x + width { bx = x; y += row_h + GAP; row_h = 0.0; }
                        let r = Rect::from_xywh(bx, y, bw, BTN_H);
                        let (bg, fg) = match style {
                            1 => (self.theme.c("control-primary-background-default"), Color::WHITE),
                            3 => (self.theme.c("control-connected-background-default"), Color::WHITE),
                            4 => (self.theme.c("control-critical-primary-background-default"), Color::WHITE),
                            _ => (self.theme.c("control-secondary-background-default"), self.theme.c("control-secondary-text-default")),
                        };
                        let (bg, fg) = if comp.disabled { (ui::alpha(bg, 0.5), ui::alpha(fg, 0.5)) } else { (bg, fg) };
                        out.push(Part::Fill { r, radius: 8.0, color: bg });
                        let p = text::simple(&self.text, &text_label, Style::new(14.0, 600, fg), (width - 32.0).max(1.0), Some(1), TextAlign::Left);
                        out.push(Part::Para { top: r.center_y() - p.height() / 2.0, p, x: r.left + 16.0 });
                        if link { out.push(Part::Icon { name: "LinkExternalSmallIcon", x: r.left + 16.0 + tw + 6.0, y: r.center_y() - 8.0, size: 16.0, color: fg }); }
                        if !comp.disabled {
                            let a = if link { comp.url.clone().map(|u| Action::Ct(CtAction::OpenUrl(u))) }
                                else { comp.custom_id.clone().map(|id| Action::Ct(CtAction::Button { ch: m.channel_id, msg: m.id, custom_id: id })) };
                            if let Some(a) = a { out.push(Part::Hit { r, a }); }
                        }
                        bx = r.right + GAP;
                        row_h = row_h.max(BTN_H);
                    }
                    3 | 5..=8 => {
                        // menu de sélection : affichage seul (valeur par défaut ou texte indicatif)
                        if bx > x { y += row_h + GAP; }
                        let r = Rect::from_xywh(x, y, width.min(400.0), 44.0);
                        out.push(Part::Fill { r, radius: 8.0, color: self.theme.c("background-base-lowest") });
                        out.push(Part::Stroke { r: r.with_inset((0.5, 0.5)), radius: 8.0, w: 1.0, color: self.theme.c("background-mod-strong") });
                        let chosen: Vec<&str> = comp.options.iter().filter(|o| o.default).map(|o| o.label.as_str()).collect();
                        let (s, tok) = if chosen.is_empty() { (comp.placeholder.clone().unwrap_or_else(|| "Fais un choix".into()), "text-muted") } else { (chosen.join(", "), "text-default") };
                        let p = text::simple(&self.text, &s, self.st(15.0, 500, tok), (r.width() - 52.0).max(1.0), Some(1), TextAlign::Left);
                        out.push(Part::Para { top: r.center_y() - p.height() / 2.0, p, x: r.left + 12.0 });
                        out.push(Part::Icon { name: "ChevronSmallDownIcon", x: r.right - 32.0, y: r.center_y() - 10.0, size: 20.0, color: self.theme.c("icon-muted") });
                        if matches!(comp.kind, 3 | 5..=8) && !comp.disabled { if let Some(id) = comp.custom_id.clone() { out.push(Part::Hit { r, a: Action::Ct(CtAction::Menu { ch: m.channel_id, msg: m.id, custom_id: id }) }); } }
                        // le menu occupe toute la rangée
                        row_h = 44.0; bx = x + width;
                    }
                    _ => {}
                }
            }
            if row_h > 0.0 { y += row_h + GAP; }
        }
        if y > top { y - GAP } else { top }
    }

    /// Clic sur un bouton : POST /interactions avec la session gateway.
    pub(crate) fn component_click(&mut self, ch: Id, msg: Id, custom_id: String) {
        let Some(m) = self.store.messages.get(&ch).and_then(|c| c.list.iter().find(|m| m.id == msg)).cloned() else { return };
        let app_id = m.application_id.or(m.webhook_id).unwrap_or(m.author.id);
        let guild = m.guild_id.or_else(|| self.store.channel(ch).and_then(|c| c.guild_id));
        if self.store.session_id.is_empty() { phx_core::diag::report("interaction", "session gateway inconnue"); return; }
        self.cmd(Command::Interact { guild, channel: ch, message: msg, message_flags: m.flags, application_id: app_id,
            session_id: self.store.session_id.clone(), component_type: 2, custom_id, values: vec![] });
    }

    /// Vote : réponse unique (vote direct) ou multiple (bascule de la réponse), affichage immédiat.
    pub(crate) fn poll_vote(&mut self, ch: Id, msg: Id, answer: u32) {
        let Some(m) = self.store.messages.get_mut(&ch).and_then(|c| c.list.iter_mut().find(|m| m.id == msg)) else { return };
        let Some(poll) = m.poll.as_mut() else { return };
        let mine: Vec<u32> = poll.results.as_ref().map(|r| r.answer_counts.iter().filter(|c| c.me_voted).map(|c| c.id).collect()).unwrap_or_default();
        let next: Vec<u32> = if poll.allow_multiselect {
            if mine.contains(&answer) { mine.iter().copied().filter(|a| *a != answer).collect() } else { let mut v = mine.clone(); v.push(answer); v.sort(); v }
        } else { vec![answer] };
        self.poll_voter(ch, msg, next);
    }

    /// Vote pour un ensemble de réponses (liste vide : retire le vote), affichage immédiat puis envoi.
    pub(crate) fn poll_voter(&mut self, ch: Id, msg: Id, next: Vec<u32>) {
        let Some(m) = self.store.messages.get_mut(&ch).and_then(|c| c.list.iter_mut().find(|m| m.id == msg)) else { return };
        let Some(poll) = m.poll.as_mut() else { return };
        let mine: Vec<u32> = poll.results.as_ref().map(|r| r.answer_counts.iter().filter(|c| c.me_voted).map(|c| c.id).collect()).unwrap_or_default();
        for a in &mine { if !next.contains(a) { phx_core::store::apply_vote(poll, *a, true, false); } }
        for a in &next { if !mine.contains(a) { phx_core::store::apply_vote(poll, *a, true, true); } }
        self.store.version += 1;
        if let Some(c) = self.store.messages.get_mut(&ch) { c.version += 1; }
        self.cmd(Command::PollVote { channel: ch, message: msg, answers: next });
    }
}
