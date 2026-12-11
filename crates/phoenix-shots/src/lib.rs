use std::path::PathBuf;

pub const REAL_PREFS_ENV: &str = "PHX_USE_REAL_PREFS";
pub const CONFIG_DIR_ENV: &str = "PHOENIX_CONFIG_DIR";

pub fn isolated_config_dir() -> Option<PathBuf> {
    if std::env::var_os(REAL_PREFS_ENV).is_some_and(|v| v == "1") {
        return None;
    }
    if let Some(d) = std::env::var_os(CONFIG_DIR_ENV).filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(d));
    }
    Some(std::env::temp_dir().join(format!("phoenix-demo-config-{}", std::process::id())))
}

pub fn isolate_prefs() {
    let Some(dir) = isolated_config_dir() else {
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    // SAFETY: called first thing in main, before any other thread exists.
    unsafe { std::env::set_var(CONFIG_DIR_ENV, &dir) };
}
