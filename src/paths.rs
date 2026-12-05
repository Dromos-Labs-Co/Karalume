//! Where Karalume keeps its settings and lyrics cache.
//!
//! * Installed (the default): `%APPDATA%\Karalume`.
//! * Portable: when a `portable.txt` file sits next to `karalume.exe`,
//!   everything is kept in a `Karalume Data` folder beside it, so the whole
//!   app can live on a USB stick and leaves nothing behind on the PC.

use std::path::PathBuf;
use std::sync::OnceLock;

const MARKER: &str = "portable.txt";
const PORTABLE_DIR: &str = "Karalume Data";

/// The portable data folder, if this copy runs in portable mode.
pub fn portable_dir() -> Option<&'static PathBuf> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| {
        let exe_dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
        if !exe_dir.join(MARKER).is_file() {
            return None;
        }
        let dir = exe_dir.join(PORTABLE_DIR);
        // A read-only location (e.g. a protected folder) falls back to %APPDATA%.
        std::fs::create_dir_all(&dir).ok()?;
        Some(dir)
    })
    .as_ref()
}

/// Folder for settings and the lyrics cache.
pub fn data_dir() -> Option<PathBuf> {
    if let Some(dir) = portable_dir() {
        return Some(dir.clone());
    }
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .map(|base| base.join("Karalume"))
}

/// The settings file in portable mode; `None` keeps eframe's default
/// location (`%APPDATA%\Karalume\data\app.ron`) for installed copies.
pub fn portable_settings_file() -> Option<PathBuf> {
    portable_dir().map(|d| d.join("settings.ron"))
}
