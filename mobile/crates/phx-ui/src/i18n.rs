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

/// Traduit un modèle puis remplace chaque marqueur (`{}`, `{nom}`) par sa valeur, dans l'ordre donné.
pub fn tr_avec(modele: &str, valeurs: &[(&str, &str)]) -> String {
    let mut s = tr(modele).to_string();
    for (k, v) in valeurs { s = s.replacen(k, v, 1); }
    s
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

    /// Textes français affichés par l'interface (littéraux des sources) sans traduction anglaise.
    /// Les modèles dynamiques ou les données de démonstration listés ici sont volontairement exclus.
    const SANS_TRADUCTION: &[&str] = &[
        "Atelier des Lilas", "Sortie vélo au lac", "Parking du lac", "Chez Clem, 12 rue des Lilas",
        "{serveur}", "nom_de_l_emoji", "salon-inconnu", "nouveau-salon", "nom-du-salon", "salon", "serveur",
        // identifiants d'API et libellés d'accessibilité / de débogage
        "message_notifications", "delete_message_seconds", "dessin d'un message", "mise en page d'un message",
        "{} (message {})", "{} (message {}, type {})", "1 salon",
        // modèles à pluriel ou à formats complexes, encore affichés en français (reste à faire)
        "{n} message{} bloqué{} — Afficher", "{n} nouveau{} message{}", "{ng} serveur{} en commun",
        "{}, {} et {} autre{} t'ont envoyé des demandes d'ami.", "{app} réfléchit… ({})", "/{}  ·  Entrée pour envoyer",
        "{n} : Vrai ou Faux attendu.", "{n} : au moins {a} caractères.", "{n} : au plus {b} caractères.",
        "{n} : la valeur doit être au moins {a}.", "{n} : la valeur doit être au plus {b}.",
        "{nom} est obligatoire.", "{nom} : au moins {} caractères.", "{nom} : au plus {} caractères.",
        "{d} {mois} {y} à {h:02}:{mi:02}", "{jour} {d} {mois} {y} à {h:02}:{mi:02}",
    ];

    #[test]
    fn textes_francais_traduits_en_anglais() {
        const MOTS: &[&str] = &["le", "la", "les", "un", "une", "des", "du", "de", "tu", "ton", "ta", "tes", "vous", "pas", "pour", "avec", "sans", "est", "sur", "dans", "ou", "et", "ajouter", "serveur", "salon", "message", "aucun", "aucune"];
        let dico = dictionnaire("en").unwrap();
        let dossier = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut manquants = Vec::new();
        for f in std::fs::read_dir(dossier).unwrap() {
            let f = f.unwrap().path();
            if f.extension().is_none_or(|e| e != "rs") { continue; }
            let src = std::fs::read_to_string(&f).unwrap();
            let src = src.split("#[cfg(test)]").next().unwrap();
            for ligne in src.lines() {
                let ligne = ligne.split("//").next().unwrap_or("");
                let mut parts = ligne.split('"');
                parts.next();
                // les littéraux sont les morceaux de rang impair ; on ignore ceux qui contiennent un guillemet échappé
                for (i, lit) in parts.enumerate() {
                    if i % 2 != 0 || lit.ends_with('\\') { continue; }
                    let lit = lit.replace("\\'", "'").replace("\\n", "\n");
                    let lettres = lit.chars().collect::<Vec<_>>().windows(3).any(|w| w.iter().all(|c| c.is_alphabetic()));
                    if !lettres { continue; }
                    let accents = lit.chars().any(|c| "àâçéèêëîïôûùüÿœÀÂÇÉÈÊËÎÏÔÛÙÜŒ".contains(c));
                    let mot = lit.split(|c: char| !c.is_alphabetic()).any(|m| MOTS.contains(&m.to_lowercase().as_str()));
                    if !(accents || mot) { continue; }
                    if dico.contains_key(&lit) || dico.contains_key(lit.trim()) || SANS_TRADUCTION.contains(&lit.as_str()) { continue; }
                    manquants.push(format!("{}: {lit:?}", f.file_name().unwrap().to_string_lossy()));
                }
            }
        }
        manquants.sort();
        manquants.dedup();
        assert!(manquants.is_empty(), "textes sans traduction anglaise (ajouter à assets/i18n/en.json) :\n{}", manquants.join("\n"));
    }
}
