//! Journal d'incidents local (plantages, messages illisibles) : relu et affiché au lancement suivant
//! pour que l'utilisateur puisse le transmettre. Rien n'est envoyé sur le réseau.
use std::io::Write;
use std::sync::OnceLock;

static PATH: OnceLock<std::path::PathBuf> = OnceLock::new();

pub fn set_path(p: std::path::PathBuf) { let _ = PATH.set(p); }

/// Ajoute une entrée (tronquée à 4 Ko ; le fichier est plafonné à 64 Ko).
pub fn report(ctx: &str, detail: &str) {
    log::error!("{ctx} : {detail}");
    let Some(p) = PATH.get() else { return };
    if std::fs::metadata(p).map(|m| m.len() > 64 * 1024).unwrap_or(false) { return; }
    if deja_signale(p, ctx, detail) { return; }
    let detail: String = detail.chars().take(4000).collect();
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
        let _ = writeln!(f, "== {ctx}\n{detail}\n");
    }
}

/// Signature d'un incident : contexte + première ligne sans chiffres (identifiants, codes variables).
fn signature(ctx: &str, detail: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let ligne: String = detail.lines().next().unwrap_or("").chars().filter(|c| !c.is_ascii_digit()).take(200).collect();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (ctx, ligne).hash(&mut h);
    h.finish()
}

/// Vrai si un incident de même signature a déjà été montré : chaque problème n'est signalé qu'une fois
/// par installation (les suivants vont seulement dans le journal système). Mémorise sinon la signature.
fn deja_signale(p: &std::path::Path, ctx: &str, detail: &str) -> bool {
    let vus = p.with_extension("vus");
    let sig = format!("{:016x}", signature(ctx, detail));
    let contenu = std::fs::read_to_string(&vus).unwrap_or_default();
    if contenu.lines().any(|l| l == sig) { return true; }
    if contenu.len() < 32 * 1024 {
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&vus) { let _ = writeln!(f, "{sig}"); }
    }
    false
}

/// Lit et efface le journal.
pub fn take() -> Option<String> {
    let p = PATH.get()?;
    let s = std::fs::read_to_string(p).ok().filter(|s| !s.trim().is_empty());
    let _ = std::fs::remove_file(p);
    s
}

/// Message de panique lisible.
pub fn panic_text(e: &(dyn std::any::Any + Send)) -> String {
    e.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| e.downcast_ref::<String>().cloned()).unwrap_or_else(|| "panique".into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn signature_ignore_les_chiffres() {
        assert_eq!(super::signature("x", "HTTP 503 id 123\nsuite"), super::signature("x", "HTTP 502 id 999"));
        assert_ne!(super::signature("x", "a"), super::signature("y", "a"));
    }
}
