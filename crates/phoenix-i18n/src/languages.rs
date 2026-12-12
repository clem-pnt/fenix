#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Language {
    pub code: &'static str,
    pub native: &'static str,
    pub english: &'static str,
}

pub const LANGUAGES: &[Language] = &[
    Language {
        code: "en-US",
        native: "English",
        english: "English",
    },
    Language {
        code: "fr",
        native: "Français",
        english: "French",
    },
];
pub fn normalize(code: &str) -> &'static str {
    if code
        .split(['-', '_', '.', '@'])
        .next()
        .is_some_and(|lang| lang.trim().eq_ignore_ascii_case("fr"))
    {
        "fr"
    } else {
        "en-US"
    }
}
pub fn index_of(code: &str) -> usize {
    usize::from(normalize(code) == "fr")
}
pub fn find(code: &str) -> &'static Language {
    &LANGUAGES[index_of(code)]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn regional_french_uses_french_and_other_languages_default_to_english() {
        for locale in ["fr", "fr_CA.UTF-8", "FR-BE"] {
            assert_eq!(find(locale).code, "fr");
        }
        for locale in ["en", "en-GB", "ar", "de", "C", ""] {
            assert_eq!(find(locale).code, "en-US");
        }
    }
}
