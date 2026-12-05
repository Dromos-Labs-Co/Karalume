#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod art;
mod capture;
mod karaoke;
mod meta;
mod theme;
mod draw;
mod fonts;
mod lyrics;
mod media;
mod paths;
mod guide;
mod romanize;
mod stage;
mod clock;
mod quotes;
mod update;

use eframe::egui;

fn main() -> eframe::Result {
    migrate_old_data();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Karalume")
            .with_app_id("karalume")
            .with_icon(app_icon())
            .with_inner_size([400.0, 640.0])
            .with_min_inner_size([260.0, 110.0])
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(true)
            .with_always_on_top(),
        persistence_path: paths::portable_settings_file(),
        ..Default::default()
    };
    eframe::run_native(
        "Karalume",
        options,
        Box::new(|cc| Ok(Box::new(app::LyricApp::new(cc)))),
    )
}

fn app_icon() -> egui::IconData {
    let img = image::load_from_memory(include_bytes!("../assets/icon.png"))
        .expect("bundled icon is a valid PNG")
        .into_rgba8();
    let (width, height) = img.dimensions();
    egui::IconData { rgba: img.into_raw(), width, height }
}

/// The app used to be called LyricFloat: keep its settings and lyrics cache.
fn migrate_old_data() {
    if paths::portable_dir().is_some() {
        return;
    }
    let Some(base) = std::env::var_os("APPDATA").map(std::path::PathBuf::from) else { return };
    let (old, new) = (base.join("LyricFloat"), base.join("Karalume"));
    if old.is_dir() && !new.exists() {
        let _ = std::fs::rename(&old, &new);
    }
}
