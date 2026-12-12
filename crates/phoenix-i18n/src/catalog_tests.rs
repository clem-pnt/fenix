use std::collections::HashSet;
use std::path::Path;

use regex::Regex;

use super::{LOCAL_EN, LOCAL_FR, local_tables};

#[test]
fn catalog_values_are_nonempty_and_use_local_terminology() {
    let legacy =
        Regex::new(r"(?i)discord|nitro|boost|boutique|\b(?:shops?|quests?|quêtes?)\b").unwrap();
    for (language, source, table) in [
        ("en", LOCAL_EN, &local_tables().0),
        ("fr", LOCAL_FR, &local_tables().1),
    ] {
        let mut seen = HashSet::new();
        for line in source
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
        {
            let (key, _) = line.split_once(':').unwrap();
            assert!(seen.insert(key), "{language}: duplicate {key}");
            let value = table[key];
            assert!(!value.trim().is_empty(), "{language}: empty {key}");
            assert!(!legacy.is_match(value), "{language}: {key} = {value}");
        }
    }
}

fn visit_rust_sources(dir: &Path, inspect: &impl Fn(&Path, &str)) {
    for entry in dir.read_dir().unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if entry.file_type().unwrap().is_dir() {
            visit_rust_sources(&path, inspect);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            inspect(&path, &std::fs::read_to_string(&path).unwrap());
        }
    }
}

#[test]
fn every_source_key_has_both_translations() {
    let (en, fr) = local_tables();
    let namespaces: HashSet<_> = en
        .keys()
        .filter_map(|k| k.split_once('.').map(|(ns, _)| ns))
        .collect();
    let call =
        Regex::new(r#"\b(?:(?:t!|tr|t)\s*\(|t_in\s*\(\s*[^,()]+,)\s*"(\w+(?:\.\w+)+)""#).unwrap();
    let macro_key = Regex::new(r#"\bt!\s*\(\s*"([^"]+)""#).unwrap();
    let literal = Regex::new(r#""([\w]+\.[\w.]+)""#).unwrap();
    let check = |path: &Path, key: &str| {
        assert!(
            en.contains_key(key) && fr.contains_key(key),
            "{}: missing {key}",
            path.display()
        );
    };

    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    visit_rust_sources(crates, &|path, source| {
        for key in call
            .captures_iter(source)
            .chain(macro_key.captures_iter(source))
        {
            check(path, &key[1]);
        }
        // Arrays, match arms and constants also supply keys to translation helpers.
        for value in literal.captures_iter(source) {
            let key = &value[1];
            let (namespace, _) = key.split_once('.').unwrap();
            if namespaces.contains(namespace) && !is_file_host_or_protocol_scope(key) {
                check(path, key);
            }
        }
    });

    // Runtime formats select from finite domains (calendar, permissions, tags, etc.).
    for line in include_str!("formatted_keys.txt").lines() {
        let mut parts = line.split_whitespace();
        let prefix = parts.next().unwrap();
        for suffix in parts {
            check(Path::new("formatted keys"), &format!("{prefix}{suffix}"));
        }
    }
}

fn is_file_host_or_protocol_scope(value: &str) -> bool {
    matches!(
        value.rsplit('.').next(),
        Some("json" | "png" | "ttf" | "pdf" | "org" | "com")
    ) || value == "gdm.join"
}
