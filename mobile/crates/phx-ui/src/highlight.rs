//! Coloration syntaxique simple des blocs de code (mots-clés, chaînes, nombres, commentaires).
//! Découpe le texte en segments contigus (leur concaténation redonne exactement la source).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tok { Plain, Keyword, Str, Num, Comment, Func, Type, Attr, Add, Del, Hunk }

struct Lang {
    kw: &'static [&'static str],
    /// Mots-clés insensibles à la casse (SQL).
    nocase: bool,
    line_comments: &'static [&'static str],
    block_comments: &'static [(&'static str, &'static str)],
    quotes: &'static [char],
    /// Chaînes triple guillemets (Python).
    triple: bool,
    /// `$variable` colorée (shell).
    dollar: bool,
    /// Identificateur suivi de `(` coloré en fonction ; majuscule initiale colorée en type.
    funcs: bool,
    /// Rust : `'a` n'est pas une chaîne.
    lifetimes: bool,
    /// JSON : chaîne suivie de `:` = clé.
    keys: bool,
    /// HTML : balises.
    tags: bool,
    /// CSS : `@règle`, `#couleur` et unités.
    css: bool,
}

const BASE: Lang = Lang { kw: &[], nocase: false, line_comments: &[], block_comments: &[], quotes: &['"', '\''], triple: false, dollar: false,
    funcs: true, lifetimes: false, keys: false, tags: false, css: false };

const RUST: &[&str] = &["as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where", "while"];
const JS: &[&str] = &["async", "await", "break", "case", "catch", "class", "const", "continue", "default", "delete", "do", "else", "export", "extends", "false", "finally", "for", "from", "function", "if", "import", "in", "instanceof", "interface", "let", "new", "null", "of", "return", "static", "super", "switch", "this", "throw", "true", "try", "type", "typeof", "undefined", "var", "void", "while", "yield"];
const PY: &[&str] = &["and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif", "else", "except", "False", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda", "None", "nonlocal", "not", "or", "pass", "raise", "return", "True", "try", "while", "with", "yield"];
const SH: &[&str] = &["if", "then", "else", "elif", "fi", "for", "while", "do", "done", "case", "esac", "in", "function", "return", "exit", "export", "local", "echo", "cd", "sudo", "set", "unset", "source", "alias"];
const C: &[&str] = &["auto", "break", "case", "char", "const", "continue", "default", "do", "double", "else", "enum", "extern", "float", "for", "goto", "if", "inline", "int", "long", "register", "return", "short", "signed", "sizeof", "static", "struct", "switch", "typedef", "union", "unsigned", "void", "volatile", "while", "bool", "true", "false", "NULL", "nullptr", "class", "public", "private", "protected", "namespace", "template", "typename", "using", "new", "delete", "virtual", "override", "include", "define"];
const JAVA: &[&str] = &["abstract", "boolean", "break", "byte", "case", "catch", "char", "class", "const", "continue", "default", "do", "double", "else", "enum", "extends", "final", "finally", "float", "for", "if", "implements", "import", "instanceof", "int", "interface", "long", "new", "null", "package", "private", "protected", "public", "return", "short", "static", "super", "switch", "this", "throw", "throws", "true", "false", "try", "void", "while", "var"];
const SQL: &[&str] = &["select", "from", "where", "and", "or", "not", "insert", "into", "values", "update", "set", "delete", "create", "table", "drop", "alter", "join", "left", "right", "inner", "outer", "on", "group", "by", "order", "having", "limit", "offset", "as", "distinct", "null", "is", "in", "like", "between", "union", "primary", "key", "foreign", "references", "index", "case", "when", "then", "else", "end", "asc", "desc", "count", "sum", "avg", "min", "max", "default", "unique", "if", "exists"];
const JSON_KW: &[&str] = &["true", "false", "null"];
const CSS_KW: &[&str] = &["important", "inherit", "initial", "none", "auto", "solid", "block", "flex", "grid", "absolute", "relative", "fixed", "transparent"];

fn lang_of(name: &str) -> Option<(Lang, &'static str)> {
    let n = name.trim().to_lowercase();
    Some(match n.as_str() {
        "rust" | "rs" => (Lang { kw: RUST, line_comments: &["//"], block_comments: &[("/*", "*/")], lifetimes: true, ..BASE }, "rust"),
        "js" | "javascript" | "jsx" | "mjs" | "ts" | "typescript" | "tsx" | "node" => (Lang { kw: JS, line_comments: &["//"], block_comments: &[("/*", "*/")], quotes: &['"', '\'', '`'], ..BASE }, "js"),
        "py" | "python" | "python3" => (Lang { kw: PY, line_comments: &["#"], triple: true, ..BASE }, "py"),
        "json" | "jsonc" | "json5" => (Lang { kw: JSON_KW, quotes: &['"'], funcs: false, keys: true, ..BASE }, "json"),
        "sh" | "bash" | "shell" | "zsh" | "console" | "shellscript" => (Lang { kw: SH, line_comments: &["#"], dollar: true, funcs: false, ..BASE }, "sh"),
        "c" | "h" | "cpp" | "c++" | "cc" | "hpp" | "cxx" | "cs" | "csharp" | "go" | "golang" | "kotlin" | "kt" | "swift" | "php" =>
            (Lang { kw: C, line_comments: &["//"], block_comments: &[("/*", "*/")], ..BASE }, "c"),
        "java" => (Lang { kw: JAVA, line_comments: &["//"], block_comments: &[("/*", "*/")], ..BASE }, "java"),
        "css" | "scss" | "less" => (Lang { kw: CSS_KW, block_comments: &[("/*", "*/")], funcs: false, css: true, ..BASE }, "css"),
        "html" | "xml" | "svg" | "xhtml" | "vue" => (Lang { block_comments: &[("<!--", "-->")], funcs: false, tags: true, ..BASE }, "html"),
        "sql" | "mysql" | "pgsql" | "postgres" | "postgresql" | "sqlite" => (Lang { kw: SQL, nocase: true, line_comments: &["--"], block_comments: &[("/*", "*/")], quotes: &['\'', '"'], funcs: false, ..BASE }, "sql"),
        _ => return None,
    })
}

/// Langage reconnu (sinon le bloc reste monochrome).
pub fn known(lang: &str) -> bool { is_diff(lang) || lang_of(lang).is_some() }
fn is_diff(lang: &str) -> bool { matches!(lang.trim().to_lowercase().as_str(), "diff" | "patch") }

fn ident_start(c: char) -> bool { c.is_alphabetic() || c == '_' }
fn ident_char(c: char) -> bool { c.is_alphanumeric() || c == '_' }

/// Découpe `src` en segments colorés.
pub fn highlight(lang: &str, src: &str) -> Vec<(Tok, String)> {
    let mut out: Vec<(Tok, String)> = vec![];
    if is_diff(lang) {
        for (i, line) in src.split('\n').enumerate() {
            let t = if line.starts_with("+++") || line.starts_with("---") || line.starts_with("diff ") || line.starts_with("index ") { Tok::Comment }
                else if line.starts_with('+') { Tok::Add } else if line.starts_with('-') { Tok::Del } else if line.starts_with("@@") { Tok::Hunk } else { Tok::Plain };
            let mut s = String::new();
            if i > 0 { s.push('\n'); }
            s.push_str(line);
            push(&mut out, t, &s);
        }
        return out;
    }
    let Some((lg, _)) = lang_of(lang) else { push(&mut out, Tok::Plain, src); return out; };
    let ch: Vec<(usize, char)> = src.char_indices().collect();
    let at = |k: usize| ch.get(k).map(|x| x.1);
    let pos = |k: usize| ch.get(k).map(|x| x.0).unwrap_or(src.len());
    let starts = |k: usize, pat: &str| src[pos(k)..].starts_with(pat);
    let mut i = 0;
    while i < ch.len() {
        let c = ch[i].1;
        let from = i;
        let tok;
        if let Some(lc) = lg.line_comments.iter().find(|p| starts(i, p)) {
            let _ = lc;
            while i < ch.len() && ch[i].1 != '\n' { i += 1; }
            tok = Tok::Comment;
        } else if let Some((open, close)) = lg.block_comments.iter().find(|(o, _)| starts(i, o)) {
            i += open.chars().count();
            while i < ch.len() && !starts(i, close) { i += 1; }
            i = (i + close.chars().count()).min(ch.len());
            tok = Tok::Comment;
        } else if lg.tags && c == '<' && at(i + 1).map(|n| n.is_alphabetic() || n == '/' || n == '!').unwrap_or(false) {
            // balise : « <div », « </div », « > » ; attributs en Attr, valeurs en chaînes
            i += 1; if at(i) == Some('/') { i += 1; }
            while i < ch.len() && (ident_char(ch[i].1) || ch[i].1 == '-' || ch[i].1 == '!' || ch[i].1 == ':') { i += 1; }
            push(&mut out, Tok::Plain, &src[pos(from)..pos(from + 1)]);
            push(&mut out, Tok::Keyword, &src[pos(from + 1)..pos(i)]);
            // attributs jusqu'à '>'
            while i < ch.len() && ch[i].1 != '>' {
                let s = i;
                let c2 = ch[i].1;
                if c2 == '"' || c2 == '\'' {
                    i += 1; while i < ch.len() && ch[i].1 != c2 { i += 1; } i = (i + 1).min(ch.len());
                    push(&mut out, Tok::Str, &src[pos(s)..pos(i)]);
                } else if ident_start(c2) {
                    while i < ch.len() && (ident_char(ch[i].1) || ch[i].1 == '-' || ch[i].1 == ':') { i += 1; }
                    push(&mut out, Tok::Attr, &src[pos(s)..pos(i)]);
                } else { i += 1; push(&mut out, Tok::Plain, &src[pos(s)..pos(i)]); }
            }
            continue;
        } else if lg.triple && (starts(i, "\"\"\"") || starts(i, "'''")) {
            let q = &src[pos(i)..pos(i + 3)];
            i += 3;
            while i < ch.len() && !starts(i, q) { i += 1; }
            i = (i + 3).min(ch.len());
            tok = Tok::Str;
        } else if lg.quotes.contains(&c) && !(lg.lifetimes && c == '\'' && !(at(i + 2) == Some('\'') || (at(i + 1) == Some('\\') && at(i + 3) == Some('\'')))) {
            i += 1;
            while i < ch.len() && ch[i].1 != c {
                if ch[i].1 == '\\' { i += 1; }
                if c != '`' && at(i) == Some('\n') { break; }
                i += 1;
            }
            if at(i) == Some(c) { i += 1; }
            i = i.min(ch.len());
            tok = if lg.keys && src[pos(i)..].trim_start_matches([' ', '\t']).starts_with(':') { Tok::Func } else { Tok::Str };
        } else if lg.dollar && c == '$' {
            i += 1;
            if at(i) == Some('{') { while i < ch.len() && ch[i].1 != '}' { i += 1; } i = (i + 1).min(ch.len()); }
            else { while i < ch.len() && ident_char(ch[i].1) { i += 1; } }
            tok = Tok::Attr;
        } else if lg.css && c == '@' {
            i += 1; while i < ch.len() && (ident_char(ch[i].1) || ch[i].1 == '-') { i += 1; }
            tok = Tok::Keyword;
        } else if lg.css && c == '#' && at(i + 1).map(|n| n.is_ascii_hexdigit()).unwrap_or(false) {
            i += 1; while i < ch.len() && ch[i].1.is_ascii_hexdigit() { i += 1; }
            tok = Tok::Num;
        } else if c.is_ascii_digit() || (c == '.' && at(i + 1).map(|n| n.is_ascii_digit()).unwrap_or(false) && !at(i.wrapping_sub(1)).map(ident_char).unwrap_or(false)) {
            i += 1;
            while i < ch.len() && (ch[i].1.is_ascii_alphanumeric() || ch[i].1 == '.' || ch[i].1 == '_') {
                // « 1..2 » : ne pas manger l'opérateur de plage
                if ch[i].1 == '.' && at(i + 1) == Some('.') { break; }
                i += 1;
            }
            if lg.css { while i < ch.len() && ch[i].1 == '%' { i += 1; } }
            tok = Tok::Num;
        } else if ident_start(c) || (lg.css && c == '-' && at(i + 1).map(ident_start).unwrap_or(false)) {
            i += 1;
            while i < ch.len() && (ident_char(ch[i].1) || (lg.css && ch[i].1 == '-')) { i += 1; }
            let w = &src[pos(from)..pos(i)];
            let is_kw = if lg.nocase { lg.kw.iter().any(|k| k.eq_ignore_ascii_case(w)) } else { lg.kw.contains(&w) };
            let next = at(i);
            tok = if is_kw { Tok::Keyword }
                else if lg.funcs && next == Some('(') { Tok::Func }
                else if lg.funcs && next == Some('!') && at(i + 1) == Some('(') { Tok::Func }
                else if lg.funcs && w.chars().next().map(|f| f.is_uppercase()).unwrap_or(false) && w.chars().any(|f| f.is_lowercase()) { Tok::Type }
                else if lg.css && next == Some(':') { Tok::Attr }
                else { Tok::Plain };
        } else {
            i += 1;
            while i < ch.len() && { let n = ch[i].1; !(ident_char(n) || n == '"' || n == '\'' || n == '`' || n == '/' || n == '#' || n == '<' || n == '$' || n == '@' || n == '-' || n == '.') } { i += 1; }
            tok = Tok::Plain;
        }
        push(&mut out, tok, &src[pos(from)..pos(i.min(ch.len()))]);
    }
    out
}

/// Ajoute un segment en fusionnant avec le précédent de même type.
fn push(out: &mut Vec<(Tok, String)>, t: Tok, s: &str) {
    if s.is_empty() { return; }
    if let Some(l) = out.last_mut() { if l.0 == t { l.1.push_str(s); return; } }
    out.push((t, s.to_string()));
}

#[cfg(test)]
mod tests {
    use super::*;
    fn toks(l: &str, s: &str) -> Vec<(Tok, String)> { highlight(l, s) }
    fn has(v: &[(Tok, String)], t: Tok, s: &str) -> bool { v.iter().any(|(k, x)| *k == t && x == s) }
    #[test]
    fn recompose_toujours_la_source() {
        let src = "fn main() { let x = \"é\"; // 😀\n  /* c */ 12.5 'a' }\n";
        for l in ["rust", "js", "py", "json", "sh", "c", "java", "css", "html", "sql", "diff", "inconnu", ""] {
            let r: String = highlight(l, src).into_iter().map(|x| x.1).collect();
            assert_eq!(r, src, "{l}");
        }
    }
    #[test]
    fn rust() {
        let v = toks("rust", "fn main() {\n    let s = \"a\"; // note\n    let n = 42;\n    let c: &'a str = 'x';\n}");
        assert!(has(&v, Tok::Keyword, "fn")); assert!(has(&v, Tok::Func, "main"));
        assert!(has(&v, Tok::Str, "\"a\"")); assert!(has(&v, Tok::Comment, "// note"));
        assert!(has(&v, Tok::Num, "42")); assert!(has(&v, Tok::Str, "'x'"));
        assert!(!v.iter().any(|(k, x)| *k == Tok::Str && x.contains("a str")));
    }
    #[test]
    fn python_et_json() {
        let v = toks("python", "def f(x):\n    \"\"\"doc\nsuite\"\"\"\n    return None  # fin");
        assert!(has(&v, Tok::Keyword, "def")); assert!(has(&v, Tok::Str, "\"\"\"doc\nsuite\"\"\"")); assert!(has(&v, Tok::Comment, "# fin"));
        let j = toks("json", "{\"a\": [1, 2.5, true, \"b\"]}");
        assert!(has(&j, Tok::Func, "\"a\"")); assert!(has(&j, Tok::Str, "\"b\"")); assert!(has(&j, Tok::Num, "2.5")); assert!(has(&j, Tok::Keyword, "true"));
    }
    #[test]
    fn diff_sql_html_css_sh() {
        let d = toks("diff", "@@ -1 +1 @@\n-vieux\n+neuf\n reste");
        assert_eq!(d[0].0, Tok::Hunk); assert!(has(&d, Tok::Del, "\n-vieux")); assert!(has(&d, Tok::Add, "\n+neuf"));
        assert!(has(&toks("sql", "SELECT * FROM t -- x"), Tok::Keyword, "SELECT"));
        let h = toks("html", "<a href=\"x\">t</a><!-- c -->");
        assert!(has(&h, Tok::Keyword, "a")); assert!(has(&h, Tok::Attr, "href")); assert!(has(&h, Tok::Str, "\"x\"")); assert!(has(&h, Tok::Comment, "<!-- c -->"));
        let c = toks("css", "a { color: #fff; margin: 10px; } /* z */");
        assert!(has(&c, Tok::Attr, "color")); assert!(has(&c, Tok::Num, "#fff")); assert!(has(&c, Tok::Num, "10px"));
        let s = toks("bash", "echo \"$HOME\" # x\nls $A");
        assert!(has(&s, Tok::Keyword, "echo")); assert!(has(&s, Tok::Attr, "$A")); assert!(has(&s, Tok::Comment, "# x"));
        assert!(known("TS") && known("diff") && !known("brainfuck"));
    }
    #[test]
    fn pas_de_panique() {
        let atoms = ["\"", "'", "`", "/*", "*/", "//", "<", ">", "<!--", "\\", "é", "😀", "1", ".", "..", "$", "{", "#", "\n", "a", "@", "-", "(", "\"\"\""];
        let mut seed = 0x9E3779B97F4A7C15u64;
        let mut rnd = || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
        for _ in 0..20_000 {
            let n = (rnd() % 12) as usize;
            let s: String = (0..n).map(|_| atoms[(rnd() % atoms.len() as u64) as usize]).collect();
            for l in ["rust", "js", "py", "json", "sh", "c", "css", "html", "sql", "diff"] {
                let r: String = highlight(l, &s).into_iter().map(|x| x.1).collect();
                assert_eq!(r, s, "{l} {s:?}");
            }
        }
    }
}
