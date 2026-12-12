//! Markdown des messages : gras, italique, souligné, barré, code, blocs de code, citations, titres, listes,
//! spoilers, liens, mentions. Produit des blocs de « runs » aplatis, prêts pour SkParagraph.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flags { pub bold: bool, pub italic: bool, pub underline: bool, pub strike: bool, pub code: bool, pub spoiler: bool }

#[derive(Clone, Debug, PartialEq)]
pub enum RunKind { Text, Link(String), UserMention(u64), ChannelMention(u64), RoleMention(u64), Everyone, Time { secs: i64, style: char }, CustomEmoji { id: u64, name: String, animated: bool } }

#[derive(Clone, Debug, PartialEq)]
pub struct Run { pub text: String, pub flags: Flags, pub kind: RunKind }

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Para(Vec<Run>),
    Heading(u8, Vec<Run>),
    Subtext(Vec<Run>),
    Code { lang: String, text: String },
    Quote(Vec<Block>),
    List { ordered: Option<u32>, depth: u8, runs: Vec<Run> },
}

pub fn parse(src: &str) -> Vec<Block> {
    let mut out = vec![];
    let lines: Vec<&str> = src.split('\n').collect();
    let mut i = 0;
    let mut para: Vec<String> = vec![];
    let flush = |para: &mut Vec<String>, out: &mut Vec<Block>| {
        if !para.is_empty() { out.push(Block::Para(inline(&para.join("\n")))); para.clear(); }
    };
    while i < lines.len() {
        let l = lines[i];
        // bloc de code
        if let Some(rest) = l.trim_start().strip_prefix("```") {
            // recherche de la fermeture
            let mut body = vec![];
            let first = rest.to_string();
            if let Some(end) = first.find("```") {
                flush(&mut para, &mut out);
                out.push(Block::Code { lang: String::new(), text: first[..end].to_string() });
                i += 1; continue;
            }
            let mut j = i + 1; let mut closed = false;
            while j < lines.len() {
                if let Some(p) = lines[j].find("```") { body.push(&lines[j][..p]); closed = true; break; }
                body.push(lines[j]); j += 1;
            }
            if closed {
                flush(&mut para, &mut out);
                let (lang, mut text) = if !first.trim().is_empty() && !first.contains(' ') { (first.trim().to_string(), String::new()) } else { (String::new(), first.clone()) };
                if !text.is_empty() { text.push('\n'); }
                let b: Vec<&str> = body.into_iter().collect();
                text += &b.join("\n");
                while text.ends_with('\n') { text.pop(); }
                out.push(Block::Code { lang, text });
                i = j + 1; continue;
            }
        }
        if let Some(rest) = l.strip_prefix(">>> ").or_else(|| if l == ">>>" { Some("") } else { None }) {
            flush(&mut para, &mut out);
            let mut all = vec![rest.to_string()];
            all.extend(lines[i + 1..].iter().map(|s| s.to_string()));
            out.push(Block::Quote(parse(&all.join("\n"))));
            break;
        }
        if l.starts_with("> ") || l == ">" {
            flush(&mut para, &mut out);
            let mut q = vec![];
            while i < lines.len() && (lines[i].starts_with("> ") || lines[i] == ">") { q.push(lines[i].get(2..).unwrap_or("")); i += 1; }
            out.push(Block::Quote(parse(&q.join("\n"))));
            continue;
        }
        let heading = ["### ", "## ", "# "].iter().enumerate().find_map(|(k, p)| l.strip_prefix(p).map(|r| (3 - k as u8, r)));
        if let Some((lvl, r)) = heading {
            if !r.trim().is_empty() { flush(&mut para, &mut out); out.push(Block::Heading(lvl, inline(r))); i += 1; continue; }
        }
        if let Some(r) = l.strip_prefix("-# ") { flush(&mut para, &mut out); out.push(Block::Subtext(inline(r))); i += 1; continue; }
        let indent = l.len() - l.trim_start().len();
        let t = l.trim_start();
        if let Some(r) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
            flush(&mut para, &mut out);
            out.push(Block::List { ordered: None, depth: (indent / 2).min(3) as u8, runs: inline(r) }); i += 1; continue;
        }
        if let Some(dot) = t.find(". ") {
            if dot > 0 && dot < 4 && t[..dot].chars().all(|c| c.is_ascii_digit()) {
                flush(&mut para, &mut out);
                out.push(Block::List { ordered: t[..dot].parse().ok(), depth: (indent / 2).min(3) as u8, runs: inline(&t[dot + 2..]) }); i += 1; continue;
            }
        }
        para.push(l.to_string());
        i += 1;
    }
    flush(&mut para, &mut out);
    out
}

/// Analyse en ligne.
pub fn inline(s: &str) -> Vec<Run> {
    let mut out = vec![];
    parse_inline(s, Flags::default(), &mut out);
    // fusion des runs texte adjacents de même style
    let mut merged: Vec<Run> = vec![];
    for r in out {
        if let Some(last) = merged.last_mut() {
            if last.flags == r.flags && last.kind == RunKind::Text && r.kind == RunKind::Text { last.text += &r.text; continue; }
        }
        merged.push(r);
    }
    merged
}

fn push_text(out: &mut Vec<Run>, t: &str, f: Flags) { if !t.is_empty() { out.push(Run { text: t.to_string(), flags: f, kind: RunKind::Text }); } }

fn find_close(s: &str, delim: &str) -> Option<usize> {
    // fermeture non vide, pas immédiatement après l'ouverture
    let mut from = 0;
    while let Some(p) = s[from..].find(delim) {
        let p = from + p;
        if p > 0 { return Some(p); }
        from = p + delim.len();
        if from >= s.len() { break; }
    }
    None
}

fn parse_inline(s: &str, f: Flags, out: &mut Vec<Run>) {
    let b = s.as_bytes();
    let mut i = 0;
    let mut start = 0;
    while i < b.len() {
        let rest = &s[i..];
        let c = b[i];
        // échappement
        if c == b'\\' && i + 1 < b.len() && b[i + 1].is_ascii_punctuation() {
            push_text(out, &s[start..i], f); start = i + 1; i += 2; continue;
        }
        let mut handled = None::<usize>;
        if c == b'`' {
            let n = if rest.starts_with("``") { 2 } else { 1 };
            if let Some(p) = rest[n..].find(&"`".repeat(n)) {
                push_text(out, &s[start..i], f);
                let inner = &rest[n..n + p];
                if !inner.is_empty() { out.push(Run { text: inner.trim().to_string(), flags: Flags { code: true, ..f }, kind: RunKind::Text }); }
                handled = Some(n + p + n);
            }
        } else if rest.starts_with("||") {
            if let Some(p) = find_close(&rest[2..], "||") {
                push_text(out, &s[start..i], f); parse_inline(&rest[2..2 + p], Flags { spoiler: true, ..f }, out); handled = Some(p + 4);
            }
        } else if rest.starts_with("***") {
            if let Some(p) = find_close(&rest[3..], "***") {
                push_text(out, &s[start..i], f); parse_inline(&rest[3..3 + p], Flags { bold: true, italic: true, ..f }, out); handled = Some(p + 6);
            }
        } else if rest.starts_with("**") {
            if let Some(p) = find_close(&rest[2..], "**") {
                push_text(out, &s[start..i], f); parse_inline(&rest[2..2 + p], Flags { bold: true, ..f }, out); handled = Some(p + 4);
            }
        } else if rest.starts_with("__") {
            if let Some(p) = find_close(&rest[2..], "__") {
                push_text(out, &s[start..i], f); parse_inline(&rest[2..2 + p], Flags { underline: true, ..f }, out); handled = Some(p + 4);
            }
        } else if rest.starts_with("~~") {
            if let Some(p) = find_close(&rest[2..], "~~") {
                push_text(out, &s[start..i], f); parse_inline(&rest[2..2 + p], Flags { strike: true, ..f }, out); handled = Some(p + 4);
            }
        } else if (c == b'*' || c == b'_') && i + 1 < b.len() && !b[i + 1].is_ascii_whitespace() {
            let d = if c == b'*' { "*" } else { "_" };
            if let Some(p) = find_close(&rest[1..], d) {
                let inner = &rest[1..1 + p];
                let ok_end = !inner.ends_with(' ');
                let ok_word = c == b'*' || i == 0 || !b[i - 1].is_ascii_alphanumeric();
                if ok_end && ok_word {
                    push_text(out, &s[start..i], f); parse_inline(inner, Flags { italic: true, ..f }, out); handled = Some(p + 2);
                }
            }
        } else if c == b'<' {
            if let Some(p) = rest.find('>') {
                let inner = &rest[1..p];
                let kind = if let Some(t) = inner.strip_prefix("t:") {
                    // horodatage <t:secondes[:style]> ; style par défaut « f »
                    let (n, st) = t.split_once(':').map(|(n, s)| (n, s.chars().next())).unwrap_or((t, Some('f')));
                    match (n.parse::<i64>(), st) { (Ok(secs), Some(style)) if "tTdDfFR".contains(style) => Some(RunKind::Time { secs, style }), _ => None }
                } else if let Some(id) = inner.strip_prefix("@!").or_else(|| inner.strip_prefix('@')).and_then(|x| x.parse().ok()) {
                    Some(RunKind::UserMention(id))
                } else if let Some(id) = inner.strip_prefix("@&").and_then(|x| x.parse().ok()) { Some(RunKind::RoleMention(id)) }
                else if let Some(id) = inner.strip_prefix('#').and_then(|x| x.parse().ok()) { Some(RunKind::ChannelMention(id)) }
                else if let Some(e) = inner.strip_prefix("a:").map(|e| (e, true)).or_else(|| inner.strip_prefix(':').map(|e| (e, false))) {
                    let (body, animated) = e;
                    body.split_once(':').and_then(|(n, id)| id.parse().ok().map(|id| RunKind::CustomEmoji { id, name: n.to_string(), animated }))
                } else if inner.starts_with("http://") || inner.starts_with("https://") { Some(RunKind::Link(inner.to_string())) } else { None };
                if let Some(k) = kind {
                    push_text(out, &s[start..i], f);
                    let text = match &k { RunKind::Link(u) => u.clone(), RunKind::CustomEmoji { name, .. } => format!(":{name}:"), _ => String::new() };
                    out.push(Run { text, flags: f, kind: k });
                    handled = Some(p + 1);
                }
            }
        } else if rest.starts_with("@everyone") || rest.starts_with("@here") {
            let n = if rest.starts_with("@everyone") { 9 } else { 5 };
            push_text(out, &s[start..i], f);
            out.push(Run { text: rest[..n].to_string(), flags: f, kind: RunKind::Everyone });
            handled = Some(n);
        } else if rest.starts_with("https://") || rest.starts_with("http://") {
            let end = rest.find(|ch: char| ch.is_whitespace() || ch == '<').unwrap_or(rest.len());
            let mut url = &rest[..end];
            while url.ends_with(['.', ',', ')', '!', '?', ':', ';']) { url = &url[..url.len() - 1]; }
            push_text(out, &s[start..i], f);
            out.push(Run { text: url.to_string(), flags: f, kind: RunKind::Link(url.to_string()) });
            handled = Some(url.len());
        } else if c == b'[' {
            // lien masqué [texte](url), [texte](<url>) ou [texte](url "titre")
            if let Some(cb) = rest.find("](") {
                if let Some(pe) = rest[cb + 2..].find(')') {
                    let raw = rest[cb + 2..cb + 2 + pe].trim();
                    let raw = raw.split_once(' ').map(|(u, _)| u).unwrap_or(raw);
                    let url = raw.strip_prefix('<').and_then(|u| u.strip_suffix('>')).unwrap_or(raw);
                    let label = &rest[1..cb];
                    if (url.starts_with("http://") || url.starts_with("https://")) && !label.is_empty() && !label.contains('\n') {
                        push_text(out, &s[start..i], f);
                        out.push(Run { text: label.to_string(), flags: f, kind: RunKind::Link(url.to_string()) });
                        handled = Some(cb + 3 + pe);
                    }
                }
            }
        }
        if let Some(n) = handled { i += n; start = i; } else { i += rest.chars().next().map(|c| c.len_utf8()).unwrap_or(1); }
    }
    push_text(out, &s[start..], f);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn basic() {
        let r = inline("a **b** *c* `d` ~~e~~ __f__ ||g||");
        let flags: Vec<_> = r.iter().map(|x| (x.text.as_str(), x.flags.bold, x.flags.italic, x.flags.code)).collect();
        assert!(flags.contains(&("b", true, false, false)));
        assert!(flags.contains(&("c", false, true, false)));
        assert!(flags.contains(&("d", false, false, true)));
        assert!(r.iter().any(|x| x.text == "g" && x.flags.spoiler));
    }
    #[test]
    fn blocks() {
        let b = parse("> cite\nnormal\n```rust\nfn x(){}\n```\n# Titre");
        assert!(matches!(b[0], Block::Quote(_)));
        assert!(matches!(b[1], Block::Para(_)));
        assert!(matches!(&b[2], Block::Code { lang, .. } if lang == "rust"));
        assert!(matches!(b[3], Block::Heading(1, _)));
    }
    #[test]
    fn titres_et_soustexte() {
        let b = parse("# Un\n## Deux\n### Trois\n-# petit\n#pas titre");
        assert!(matches!(b[0], Block::Heading(1, _)));
        assert!(matches!(b[1], Block::Heading(2, _)));
        assert!(matches!(b[2], Block::Heading(3, _)));
        assert!(matches!(b[3], Block::Subtext(_)));
        assert!(matches!(b[4], Block::Para(_)));
    }
    #[test]
    fn listes_imbriquees() {
        let b = parse("- a\n  - b\n    - c\n1. x\n  2. y");
        let d: Vec<_> = b.iter().map(|x| match x { Block::List { ordered, depth, .. } => (*ordered, *depth), _ => (None, 99) }).collect();
        assert_eq!(d, vec![(None, 0), (None, 1), (None, 2), (Some(1), 0), (Some(2), 1)]);
    }
    #[test]
    fn citations() {
        let b = parse("> a\n> b\nfin");
        assert!(matches!(&b[0], Block::Quote(i) if i.len() == 1));
        assert!(matches!(b[1], Block::Para(_)));
        // >>> prend tout le reste, y compris plusieurs lignes et blocs
        let b = parse(">>> a\nb\n- c");
        assert_eq!(b.len(), 1);
        assert!(matches!(&b[0], Block::Quote(i) if i.len() == 2));
    }
    #[test]
    fn echappement() {
        let r = inline("\\*pas italique\\* et \\_x\\_ \\[a\\](https://b.c)");
        let t: String = r.iter().map(|x| x.text.as_str()).collect();
        assert_eq!(t, "*pas italique* et _x_ [a](https://b.c)");
        assert!(r.iter().all(|x| !x.flags.italic));
        // titre échappé : reste un paragraphe
        assert!(matches!(parse("\\# non")[0], Block::Para(_)));
    }
    #[test]
    fn lien_masque() {
        let r = inline("voir [le site](https://exemple.fr/a?b=1) ici et [x](<https://y.fr>) [z](https://w.fr \"titre\")");
        let l: Vec<_> = r.iter().filter_map(|x| if let RunKind::Link(u) = &x.kind { Some((x.text.as_str(), u.as_str())) } else { None }).collect();
        assert_eq!(l, vec![("le site", "https://exemple.fr/a?b=1"), ("x", "https://y.fr"), ("z", "https://w.fr")]);
        // pas une URL http : texte brut
        assert!(inline("[a](javascript:x)").iter().all(|x| x.kind == RunKind::Text));
    }
    #[test]
    fn horodatages() {
        let r = inline("à <t:1796308320:R> ou <t:1796308320> ou <t:5:F> <t:5:x> <t:abc>");
        let t: Vec<_> = r.iter().filter_map(|x| if let RunKind::Time { secs, style } = x.kind { Some((secs, style)) } else { None }).collect();
        assert_eq!(t, vec![(1796308320, 'R'), (1796308320, 'f'), (5, 'F')]);
        for st in "tTdDfFR".chars() { assert!(matches!(inline(&format!("<t:10:{st}>"))[0].kind, RunKind::Time { .. })); }
    }
    #[test]
    fn spoiler_imbrique() {
        let r = inline("a ||**b** c|| d");
        assert!(r.iter().any(|x| x.text == "b" && x.flags.spoiler && x.flags.bold));
        assert!(r.iter().any(|x| x.text == " c" && x.flags.spoiler));
        assert!(r.iter().any(|x| x.text == " d" && !x.flags.spoiler));
    }
    #[test]
    fn code_et_langage() {
        let b = parse("```js\nlet a = 1;\n```\n```\nnu\n```");
        assert!(matches!(&b[0], Block::Code { lang, text } if lang == "js" && text == "let a = 1;"));
        assert!(matches!(&b[1], Block::Code { lang, text } if lang.is_empty() && text == "nu"));
    }

    #[test]
    fn links() {
        let r = inline("voir https://aragonite.fr. et <@123>");
        assert!(r.iter().any(|x| x.kind == RunKind::Link("https://aragonite.fr".into())));
        assert!(r.iter().any(|x| x.kind == RunKind::UserMention(123)));
    }
}

#[cfg(test)]
mod fuzz {
    /// Chaînes aléatoires faites de délimiteurs Markdown et de caractères multi-octets : aucune ne doit paniquer.
    #[test]
    fn pas_de_panique() {
        let atoms = ["*", "**", "_", "__", "~~", "||", "`", "```", "> ", ">>> ", "- ", "1. ", "# ", "\n", " ", "é", "😀", "👩‍🚀", "<@123>", "<#1>", "<:a:1>", "@everyone",
            "https://x.fr/é", "[t](https://a.b)", "a", "Z", ")", "(", "[", "]", "\\", "ü", "日本", "\u{200d}", "<", ">", ":", "#"];
        let mut seed = 0x2545F4914F6CDD1Du64;
        let mut rnd = || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
        for _ in 0..200_000 {
            let n = (rnd() % 14) as usize;
            let s: String = (0..n).map(|_| atoms[(rnd() % atoms.len() as u64) as usize]).collect();
            let r = std::panic::catch_unwind(|| super::parse(&s));
            assert!(r.is_ok(), "panique sur {s:?}");
        }
    }
}
