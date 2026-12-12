//! Langue de l'interface. Les textes français du code servent de clés : chaque langue est un
//! dictionnaire `assets/i18n/<code>.json` (texte français exact → traduction). Un texte absent du
//! dictionnaire reste en français.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

/// (code, nom dans la langue, nom en français). Le premier est la langue d'origine.
pub const LANGUES: &[(&str, &str, &str, &str)] = &[
    ("fr", "\u{1f1eb}\u{1f1f7}", "Français", "Français"),
    ("en", "\u{1f1ec}\u{1f1e7}", "English", "Anglais"),
];

static COURANTE: AtomicUsize = AtomicUsize::new(0);
static EN: OnceLock<HashMap<String, String>> = OnceLock::new();

fn dictionnaire(code: &str) -> Option<&'static HashMap<String, String>> {
    match code {
        "en" => Some(EN.get_or_init(|| {
            serde_json::from_str(include_str!("../../../assets/i18n/en.json")).unwrap_or_default()
        })),
        _ => None,
    }
}

/// Choisit la langue ; un code inconnu revient au français.
pub fn definir(code: &str) {
    let i = LANGUES.iter().position(|l| l.0 == code).unwrap_or(0);
    COURANTE.store(i, Ordering::Relaxed);
    // langue annoncée à l'instance (en-tête accept-language, propriétés du client)
    phx_core::set_locale(if LANGUES[i].0 == "en" { "en-US" } else { "fr-FR" });
}

pub fn courante() -> &'static str {
    LANGUES[COURANTE.load(Ordering::Relaxed).min(LANGUES.len() - 1)].0
}

/// Traduction de `s` dans la langue courante, ou `s` lui-même.
pub fn tr(s: &str) -> &str {
    match dictionnaire(courante()) {
        Some(d) => d.get(s).map(String::as_str).unwrap_or(s),
        None => s,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dictionnaire_anglais_valide() {
        let d = dictionnaire("en").unwrap();
        assert!(d.len() > 100, "{} entrées", d.len());
        for (fr, en) in d {
            for (i, _) in fr.match_indices('{') {
                let fin = fr[i..].find('}').map(|j| &fr[i..=i + j]).unwrap_or("");
                assert!(en.contains(fin), "{fr:?} → {en:?} perd {fin}");
            }
        }
        definir("en");
        assert_eq!(tr("Langue"), "Language");
        assert_eq!(tr("texte inconnu"), "texte inconnu");
        definir("fr");
        assert_eq!(tr("Langue"), "Langue");
    }
}
