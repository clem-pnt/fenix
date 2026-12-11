//! Version de Fenix mobile et état partagé du bandeau de mise à jour.
use serde::Deserialize;

pub fn version() -> u32 {
    option_env!("PHX_VERSION_CODE").and_then(|v| v.parse().ok()).unwrap_or(0)
}

/// Version affichée (`0.3.0`), la même que celle du desktop et du serveur.
pub fn nom_version() -> &'static str {
    option_env!("PHX_VERSION_NAME").unwrap_or("dev")
}

pub const URL: &str = match option_env!("PHX_UPDATE_URL") {
    Some(url) => url,
    // manifeste joint à la dernière release publiée de Fenix
    None => "https://github.com/clem-pnt/fenix/releases/latest/download/fenix-android.json",
};

#[derive(Deserialize)]
pub struct Manifeste {
    pub version_code: u32,
    pub version_name: String,
    pub url: String,
    pub sha256: String,
}

fn analyser(json: &str, installee: u32) -> Result<Option<Manifeste>, ()> {
    let m: Manifeste = serde_json::from_str(json).map_err(|_| ())?;
    if m.version_name.is_empty() || m.sha256.len() != 64
        || !m.sha256.bytes().all(|c| c.is_ascii_hexdigit()) || !m.url.starts_with("https://") {
        return Err(());
    }
    Ok((m.version_code > installee).then_some(m))
}

#[derive(Default)]
pub struct Maj {
    pub disponible: Option<Manifeste>,
    pub message: String,
    pub occupe: bool,
    pub rechercher: bool,
    pub installer: bool,
    pub verifie: bool,
}

impl Maj {
    pub fn resultat(&mut self, json: &str) {
        self.occupe = false;
        match analyser(json, version()) {
            Ok(m) => {
                self.message = m.as_ref().map(|m| format!("Mise à jour disponible ({})", m.version_name)).unwrap_or_default();
                self.disponible = m;
                self.verifie = true;
            }
            Err(()) => self.erreur("Manifeste invalide"),
        }
    }

    pub fn erreur(&mut self, texte: &str) {
        self.occupe = false;
        self.message = texte.to_string();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manifeste_et_versions() {
        let json = serde_json::json!({"version_code":10,"version_name":"0.10","url":"https://exemple.fr/a.apk","sha256":"ab".repeat(32),"notes":"Essai"}).to_string();
        assert_eq!(analyser(&json, 9).unwrap().unwrap().version_code, 10);
        assert!(analyser(&json, 10).unwrap().is_none());
        assert!(analyser(&json, 11).unwrap().is_none());
        assert!(analyser(&json.replace("abab", "zzzz"), 0).is_err());
        assert!(analyser("{}", 0).is_err());
    }
}
