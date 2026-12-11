pub const LANGUAGES: &[&str] = &[
    "1c",
    "4d",
    "abnf",
    "accesslog",
    "ada",
    "arduino",
    "ino",
    "armasm",
    "arm",
    "avrasm",
    "actionscript",
    "as",
    "ass",
    "ssa",
    "alan",
    "ansi",
    "i",
    "log",
    "ln",
    "angelscript",
    "asc",
    "apache",
    "apacheconf",
    "applescript",
    "osascript",
    "arcade",
    "asciidoc",
    "adoc",
    "aspectj",
    "autohotkey",
    "autoit",
    "awk",
    "mawk",
    "nawk",
    "gawk",
    "bash",
    "sh",
    "zsh",
    "basic",
    "bbcode",
    "blade",
    "bnf",
    "brainfuck",
    "bf",
    "csharp",
    "cs",
    "c",
    "h",
    "cpp",
    "hpp",
    "cc",
    "hh",
    "c++",
    "h++",
    "cxx",
    "hxx",
    "cal",
    "cos",
    "cls",
    "cmake",
    "cmake.in",
    "coq",
    "csp",
    "css",
    "csv",
    "capnproto",
    "capnp",
    "chaos",
    "kaos",
    "chapel",
    "chpl",
    "cisco",
    "clojure",
    "clj",
    "coffeescript",
    "coffee",
    "cson",
    "iced",
    "cpc",
    "crmsh",
    "crm",
    "pcmk",
    "crystal",
    "cr",
    "cypher",
    "d",
    "dns",
    "zone",
    "bind",
    "dos",
    "bat",
    "cmd",
    "dart",
    "delphi",
    "dpr",
    "dfm",
    "pas",
    "pascal",
    "freepascal",
    "lazarus",
    "lpr",
    "lfm",
    "diff",
    "patch",
    "django",
    "jinja",
    "dockerfile",
    "docker",
    "dsconfig",
    "dts",
    "dust",
    "dst",
    "dylan",
    "ebnf",
    "elixir",
    "ex",
    "elm",
    "erlang",
    "erl",
    "extempore",
    "xtlang",
    "xtm",
    "fsharp",
    "fs",
    "fix",
    "fortran",
    "f90",
    "f95",
    "gcode",
    "nc",
    "gams",
    "gms",
    "gauss",
    "gss",
    "godot",
    "gdscript",
    "gherkin",
    "gn",
    "gni",
    "go",
    "golang",
    "gf",
    "golo",
    "gololang",
    "gradle",
    "groovy",
    "xml",
    "html",
    "xhtml",
    "rss",
    "atom",
    "xjb",
    "xsd",
    "xsl",
    "plist",
    "svg",
    "http",
    "https",
    "haml",
    "handlebars",
    "hbs",
    "html.hbs",
    "html.handlebars",
    "haskell",
    "hs",
    "haxe",
    "hx",
    "hy",
    "hylang",
    "ini",
    "toml",
    "inform7",
    "i7",
    "irpf90",
    "json",
    "java",
    "jsp",
    "javascript",
    "js",
    "jsx",
    "jolie",
    "iol",
    "ol",
    "julia",
    "julia-repl",
    "kotlin",
    "kt",
    "tex",
    "leaf",
    "lean",
    "lasso",
    "ls",
    "lassoscript",
    "less",
    "ldif",
    "lisp",
    "livecodeserver",
    "livescript",
    "lock",
    "ls",
    "lua",
    "makefile",
    "mk",
    "mak",
    "make",
    "markdown",
    "md",
    "mkdown",
    "mkd",
    "mathematica",
    "mma",
    "wl",
    "matlab",
    "maxima",
    "mel",
    "mercury",
    "mirc",
    "mrc",
    "mizar",
    "mojolicious",
    "monkey",
    "moonscript",
    "moon",
    "n1ql",
    "nsis",
    "never",
    "nginx",
    "nginxconf",
    "nim",
    "nimrod",
    "nix",
    "ocl",
    "ocaml",
    "ml",
    "objectivec",
    "mm",
    "objc",
    "obj-c",
    "obj-c++",
    "objective-c++",
    "glsl",
    "openscad",
    "scad",
    "ruleslanguage",
    "oxygene",
    "pf",
    "pf.conf",
    "php",
    "php3",
    "php4",
    "php5",
    "php6",
    "php7",
    "parser3",
    "perl",
    "pl",
    "pm",
    "plaintext",
    "txt",
    "text",
    "pony",
    "pgsql",
    "postgres",
    "postgresql",
    "powershell",
    "ps",
    "ps1",
    "processing",
    "prolog",
    "properties",
    "proto",
    "protobuf",
    "puppet",
    "pp",
    "python",
    "py",
    "gyp",
    "profile",
    "python-repl",
    "pycon",
    "k",
    "kdb",
    "qml",
    "r",
    "cshtml",
    "razor",
    "razor-cshtml",
    "reasonml",
    "re",
    "redbol",
    "rebol",
    "red",
    "red-system",
    "rib",
    "rsl",
    "graph",
    "instances",
    "robot",
    "rf",
    "rpm-specfile",
    "rpm",
    "spec",
    "rpm-spec",
    "specfile",
    "ruby",
    "rb",
    "gemspec",
    "podspec",
    "thor",
    "irb",
    "rust",
    "rs",
    "SAS",
    "sas",
    "scss",
    "sql",
    "p21",
    "step",
    "stp",
    "scala",
    "scheme",
    "scilab",
    "sci",
    "shexc",
    "shell",
    "console",
    "smali",
    "smalltalk",
    "st",
    "sml",
    "ml",
    "solidity",
    "sol",
    "stan",
    "stanfuncs",
    "stata",
    "iecst",
    "scl",
    "structured-text",
    "stylus",
    "styl",
    "subunit",
    "supercollider",
    "sc",
    "srt",
    "svelte",
    "swift",
    "tcl",
    "tk",
    "terraform",
    "tf",
    "hcl",
    "tap",
    "thrift",
    "tp",
    "tsql",
    "ttml",
    "twig",
    "craftcms",
    "typescript",
    "ts",
    "tsx",
    "unicorn-rails-log",
    "vbnet",
    "vb",
    "vba",
    "vbscript",
    "vbs",
    "vhdl",
    "vala",
    "verilog",
    "v",
    "vim",
    "vtt",
    "axapta",
    "x++",
    "x86asm",
    "xl",
    "tao",
    "xquery",
    "xpath",
    "xq",
    "yml",
    "yaml",
    "zephir",
    "zep",
];

pub const MARKDOWN: &[&str] = &["markdown", "md", "mkd", "mkdown"];
pub const RANGE: &str = "bytes=0-50000";
pub const COLLAPSED_LINES: usize = 6;
pub const EXPANDED_LINES: usize = 100;

pub fn extension(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

pub fn previewable(name: &str) -> bool {
    LANGUAGES.contains(&extension(name))
}

#[derive(Clone, Default)]
pub struct Entry {
    pub text: Option<String>,
    pub bytes_left: u64,
    pub failed: bool,
    pub expanded: bool,
    pub wrap: bool,
    pub markdown: bool,
    pub language: Option<String>,
}

impl Entry {
    pub fn language(&self, filename: &str) -> String {
        self.language
            .clone()
            .unwrap_or_else(|| extension(filename).to_owned())
    }

    pub fn renders_markdown(&self, filename: &str) -> bool {
        self.markdown && MARKDOWN.contains(&self.language(filename).as_str())
    }
}

pub fn filter_languages(query: &str) -> Vec<&'static str> {
    let q = query.trim().to_lowercase();
    LANGUAGES
        .iter()
        .copied()
        .filter(|l| q.is_empty() || l.contains(q.as_str()))
        .collect()
}

pub fn remaining(content_range: Option<&str>, received: u64) -> u64 {
    content_range
        .and_then(|r| r.rsplit('/').next())
        .and_then(|t| t.parse::<u64>().ok())
        .map_or(0, |total| total.saturating_sub(received))
}

pub fn visible(text: &str, expanded: bool, bytes_left: u64) -> (String, Option<(bool, usize)>) {
    let lines: Vec<&str> = text.split('\n').collect();
    let limit = if expanded {
        EXPANDED_LINES
    } else {
        COLLAPSED_LINES
    };
    let shown = lines
        .iter()
        .take(limit)
        .copied()
        .collect::<Vec<_>>()
        .join("\n");
    let whole = bytes_left == 0;
    let more = lines.len().saturating_sub(limit);
    let notice = if whole && expanded && more > 0 {
        Some((true, more))
    } else if !whole || more > 0 {
        Some((whole, more))
    } else {
        None
    };
    (shown, notice)
}

static INVISIBLE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(r"\p{Cf}|\p{Zl}|\p{Zp}|[\p{Cc}&&[^\n\t]]|[\p{Zs}&&[^ ]]|\x{34F}|\x{17B4}|\x{17B5}|\x{1160}|\x{3164}|\x{FFA0}").expect("static regex")
});

pub fn sanitize(text: &str) -> String {
    INVISIBLE.replace_all(text, "").into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fetched_text_drops_the_characters_the_client_strips() {
        assert_eq!(
            sanitize("a\r\nb\tc\u{FEFF}d\u{200B}e\u{00A0}f\u{3164}g\u{2028}h"),
            "a\nb\tcdefgh"
        );
        assert_eq!(sanitize("fn main() {\n    x\n}"), "fn main() {\n    x\n}");
    }

    #[test]
    fn previewable_extensions_come_from_the_client_list() {
        assert!(previewable("main.rs"));
        assert!(previewable("notes.txt") == LANGUAGES.contains(&"txt"));
        assert!(previewable("README.md"));
        assert!(!previewable("photo.png"));
        assert_eq!(remaining(Some("bytes 0-50000/120000"), 50001), 69999);
        assert_eq!(remaining(None, 10), 0);
    }

    #[test]
    fn language_choice_drives_highlight_and_markdown() {
        let mut e = Entry {
            markdown: true,
            ..Default::default()
        };
        assert_eq!(e.language("notes.md"), "md");
        assert!(e.renders_markdown("notes.md"));
        assert!(!e.renders_markdown("main.rs"));
        e.language = Some("python".into());
        assert_eq!(e.language("notes.md"), "python");
        assert!(!e.renders_markdown("notes.md"));
        e.language = Some("markdown".into());
        assert!(e.renders_markdown("main.rs"));
        e.markdown = false;
        assert!(!e.renders_markdown("main.rs"));
        assert_eq!(filter_languages("").len(), LANGUAGES.len());
        assert!(filter_languages("PYTH").iter().all(|l| l.contains("pyth")));
        assert!(filter_languages("pyth").contains(&"python"));
    }

    #[test]
    fn collapsed_view_keeps_six_lines() {
        let text = (1..=10)
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join("\n");
        let (shown, notice) = visible(&text, false, 0);
        assert_eq!(shown.lines().count(), 6);
        assert_eq!(notice, Some((true, 4)));
        let (shown, notice) = visible(&text, true, 0);
        assert_eq!(shown.lines().count(), 10);
        assert_eq!(notice, None);
        assert_eq!(visible("a", false, 10).1, Some((false, 0)));
    }
}
