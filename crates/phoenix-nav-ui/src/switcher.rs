use gpui::SharedString;
use phoenix_model::Id;

pub const HISTORY: usize = 8;
pub const LIMIT: usize = 5;
pub const MODE_LIMIT: usize = 100;
pub const REFETCH_LIMIT: usize = 100;
pub const FUZZY_TAIL: usize = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Channel(Id),
    Dm(Id),
    Guild(Id),
    User(Id),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Header(SharedString),
    Hit(Target),
}

impl Row {
    pub fn target(&self) -> Option<Target> {
        match self {
            Row::Hit(t) => Some(*t),
            Row::Header(_) => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    User,
    UserGlobal,
    Text,
    Voice,
    Guild,
    Game,
}

pub fn parse(raw: &str) -> (String, Option<Mode>) {
    if let Some(rest) = raw.strip_prefix("@@") {
        return (rest.to_string(), Some(Mode::UserGlobal));
    }
    let mode = match raw.chars().next() {
        Some('@') => Some(Mode::User),
        Some('#') => Some(Mode::Text),
        Some('!') => Some(Mode::Voice),
        Some('*') => Some(Mode::Guild),
        Some('$') => Some(Mode::Game),
        _ => None,
    };
    let mut q = raw.to_string();
    if raw.starts_with('@') {
        q.remove(0);
    } else if let Some(i) = raw.find(['#', '!', '*', '$']) {
        q.remove(i);
    }
    (q, mode)
}

pub fn step(rows: &[Row], from: Option<usize>, down: bool) -> usize {
    let n = rows.len() as isize;
    if n == 0 {
        return 0;
    }
    let mut i = from.map_or(-1, |f| f as isize);
    for _ in 0..n {
        i += if down { 1 } else { -1 };
        if i < 0 {
            i = n - 1;
        } else if i >= n {
            i = 0;
        }
        if matches!(rows[i as usize], Row::Hit(_)) {
            return i as usize;
        }
    }
    from.unwrap_or(0)
}

pub fn fold(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .filter(|ch| !('\u{300}'..='\u{36f}').contains(ch))
        .map(|ch| match ch {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
            'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
            'ď' => 'd',
            'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
            'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
            'ĥ' => 'h',
            'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' => 'i',
            'ĵ' => 'j',
            'ķ' => 'k',
            'ĺ' | 'ļ' | 'ľ' => 'l',
            'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ō' | 'ŏ' | 'ő' => 'o',
            'ŕ' | 'ŗ' | 'ř' => 'r',
            'ś' | 'ŝ' | 'ş' | 'š' => 's',
            'ţ' | 'ť' => 't',
            'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
            'ŵ' => 'w',
            'ý' | 'ÿ' | 'ŷ' => 'y',
            'ź' | 'ż' | 'ž' => 'z',
            other => other,
        })
        .collect()
}

pub fn subseq(needle: &str, hay: &str) -> bool {
    let n: Vec<char> = needle.chars().collect();
    let h: Vec<char> = hay.chars().collect();
    if n.len() > h.len() {
        return false;
    }
    if n.len() == h.len() {
        return n == h;
    }
    let mut j = 0;
    'outer: for nc in n {
        while j < h.len() {
            j += 1;
            if h[j - 1] == nc {
                continue 'outer;
            }
        }
        return false;
    }
    true
}

#[derive(Clone, Debug)]
pub struct Tok {
    pub lower: String,
    pub dashed: Option<String>,
    pub full: bool,
}

impl Tok {
    pub fn new(q: &str) -> Self {
        Self {
            lower: q.to_lowercase(),
            dashed: None,
            full: false,
        }
    }
}

pub fn tokens(q: &str, allow_empty: bool) -> Vec<Tok> {
    let mut out: Vec<Tok> = q
        .split(' ')
        .filter(|w| !w.is_empty() || allow_empty)
        .map(Tok::new)
        .collect();
    if q.contains(' ') {
        let lower = q.to_lowercase();
        out.insert(
            0,
            Tok {
                dashed: Some(lower.replacen(' ', "-", 1)),
                lower,
                full: true,
            },
        );
    }
    out
}

pub fn eg(e: &str, t: &Tok, fuzzy: bool) -> i32 {
    let alt = t.dashed.as_deref();
    if e.starts_with(t.lower.as_str()) || alt.is_some_and(|a| e.starts_with(a)) {
        return if e == t.lower { 10 } else { 7 };
    }
    if e.contains(t.lower.as_str()) || alt.is_some_and(|a| e.contains(a)) {
        return 5;
    }
    if t.lower.split([',', ' ']).all(|w| e.contains(w)) {
        return 3;
    }
    if fuzzy && subseq(&t.lower, e) {
        return 1;
    }
    0
}

pub fn best(e: &str, toks: &mut Vec<Tok>, fuzzy: bool) -> i32 {
    let mut top = 0;
    let mut at = None;
    for (i, t) in toks.iter().enumerate() {
        let s = eg(e, t, fuzzy);
        if s > top {
            top = s;
            at = Some(i);
        }
    }
    if let Some(i) = at {
        if toks[i].full {
            toks.clear();
        } else {
            toks.remove(i);
        }
    }
    top
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefixes_follow_the_client_regex() {
        assert_eq!(parse("#gen"), ("gen".into(), Some(Mode::Text)));
        assert_eq!(parse("@bob"), ("bob".into(), Some(Mode::User)));
        assert_eq!(parse("@@bob"), ("bob".into(), Some(Mode::UserGlobal)));
        assert_eq!(parse("!vc"), ("vc".into(), Some(Mode::Voice)));
        assert_eq!(parse("*srv"), ("srv".into(), Some(Mode::Guild)));
        assert_eq!(parse("$game"), ("game".into(), Some(Mode::Game)));
        assert_eq!(parse("gen#x"), ("genx".into(), None));
        assert_eq!(parse("a@b"), ("a@b".into(), None));
    }

    #[test]
    fn arrows_wrap_and_skip_headers() {
        let h = || Row::Header("h".into());
        let t = |n| Row::Hit(Target::Guild(Id(n)));
        let rows = vec![h(), t(1), t(2), h(), t(3)];
        assert_eq!(step(&rows, None, true), 1);
        assert_eq!(step(&rows, Some(2), true), 4);
        assert_eq!(step(&rows, Some(4), true), 1);
        assert_eq!(step(&rows, Some(1), false), 4);
        assert_eq!(step(&[h()], None, true), 0);
    }

    #[test]
    fn match_scores_follow_the_client() {
        let t = Tok::new("gen");
        assert_eq!(eg("gen", &t, true), 10);
        assert_eq!(eg("general", &t, true), 7);
        assert_eq!(eg("off-general", &t, true), 5);
        assert_eq!(eg("g-e-n", &t, true), 1);
        assert_eq!(eg("g-e-n", &t, false), 0);
        assert_eq!(eg("dev general", &Tok::new("general,dev"), true), 3);
        let full = tokens("gen chat", false);
        assert!(full[0].full && full.len() == 3);
        assert_eq!(eg("gen-chat", &full[0], true), 7);
        assert!(subseq("gnr", "gaming-news-release") && !subseq("xyz", "random"));
        assert_eq!(fold("Général"), "general");
    }

    #[test]
    fn best_token_consumes_what_it_matched() {
        let mut toks = tokens("gen dev", false);
        assert_eq!(best("general", &mut toks, true), 7);
        assert_eq!(toks.len(), 2);
        assert_eq!(best("dev", &mut toks, false), 10);
        assert_eq!(toks.len(), 1);
        assert!(toks[0].full);
    }
}
