//! Karalume's brand fonts (DM Sans for the interface, Bricolage Grotesque for
//! headlines and the default lyrics look, Pixelify Sans for the 8-bit scene)
//! are bundled. Windows' own fonts give
//! one expressive font per
//! lyric "mood", plus fallbacks so Korean, Japanese, Chinese, Thai, Hindi…
//! lyrics render instead of showing boxes.

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::{self, FontData, FontDefinitions, FontFamily};

fn fonts_dir() -> PathBuf {
    let win = std::env::var_os("WINDIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    win.join("Fonts")
}

pub fn install(ctx: &egui::Context) {
    let dir = fonts_dir();
    let mut defs = FontDefinitions::default();

    // Loads the first file that exists under `name`.
    let load = |defs: &mut FontDefinitions, name: &str, files: &[&str]| -> Option<String> {
        for f in files {
            if let Ok(bytes) = std::fs::read(dir.join(f)) {
                defs.font_data.insert(name.to_string(), Arc::new(FontData::from_owned(bytes)));
                return Some(name.to_string());
            }
        }
        None
    };

    // Bundled under the SIL Open Font License (see assets/fonts).
    let bundled = |defs: &mut FontDefinitions, name: &str, bytes: &'static [u8]| -> Option<String> {
        defs.font_data.insert(name.to_string(), Arc::new(FontData::from_static(bytes)));
        Some(name.to_string())
    };
    let regular = bundled(&mut defs, "ui-regular", include_bytes!("../assets/fonts/DMSans-Regular.ttf"));
    let semibold = bundled(&mut defs, "ui-semibold", include_bytes!("../assets/fonts/DMSans-SemiBold.ttf"));
    let bold = bundled(&mut defs, "ui-bold", include_bytes!("../assets/fonts/DMSans-Bold.ttf"));
    let brand = bundled(&mut defs, "brand", include_bytes!("../assets/fonts/Bricolage-ExtraBold.ttf"));
    let pixel = bundled(&mut defs, "pixel", include_bytes!("../assets/fonts/PixelifySans.ttf"));
    // Segoe UI covers letters the brand fonts lack (Cyrillic, Greek, Vietnamese…).
    let segoe = load(&mut defs, "ui-segoe", &["segoeuib.ttf", "segoeui.ttf"]);
    let calm = load(&mut defs, "f-calm", &["georgiai.ttf", "constani.ttf", "georgia.ttf"]);
    let aggressive = load(&mut defs, "f-aggressive", &["impact.ttf", "ariblk.ttf", "seguibl.ttf"]);
    let chill = load(&mut defs, "f-chill", &["Inkfree.ttf", "segoeprb.ttf", "segoepr.ttf"]);
    let electric = load(&mut defs, "f-electric", &["GOTHICB.TTF", "bahnschrift.ttf"]);
    // Thin digits for the night clock.
    let thin = load(&mut defs, "f-thin", &["segoeuil.ttf", "segoeuisl.ttf"]);

    let fallback_specs: [(&str, &[&str]); 6] = [
        ("fb-symbol", &["seguisym.ttf"]),
        ("fb-ko", &["malgun.ttf"]),
        ("fb-ja", &["YuGothM.ttc", "meiryo.ttc", "msgothic.ttc"]),
        ("fb-zh", &["msyh.ttc", "simsun.ttc"]),
        ("fb-th", &["LeelawUI.ttf", "leelawad.ttf"]),
        ("fb-in", &["Nirmala.ttc", "Nirmala.ttf"]),
    ];
    let fallbacks: Vec<String> = fallback_specs
        .iter()
        .filter_map(|(name, files)| load(&mut defs, name, files))
        .collect();

    let builtin = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let family = |first: &[&Option<String>]| -> Vec<String> {
        let mut v: Vec<String> = first.iter().filter_map(|f| (*f).clone()).collect();
        v.extend(segoe.iter().cloned());
        v.extend(builtin.iter().cloned());
        v.extend(fallbacks.iter().cloned());
        v
    };

    let families = [
        (FontFamily::Proportional, family(&[&regular])),
        (FontFamily::Name("semibold".into()), family(&[&semibold, &regular])),
        (FontFamily::Name("bold".into()), family(&[&bold, &semibold])),
        (FontFamily::Name("brand".into()), family(&[&brand, &bold])),
        (FontFamily::Name("mood-clean".into()), family(&[&brand, &bold])),
        (FontFamily::Name("mood-calm".into()), family(&[&calm, &bold])),
        (FontFamily::Name("mood-aggressive".into()), family(&[&aggressive, &bold])),
        (FontFamily::Name("mood-chill".into()), family(&[&chill, &bold])),
        (FontFamily::Name("mood-electric".into()), family(&[&electric, &bold])),
        (FontFamily::Name("mood-pixel".into()), family(&[&pixel, &bold])),
        (FontFamily::Name("thin".into()), family(&[&thin, &regular])),
    ];
    for (f, list) in families {
        defs.families.insert(f, list);
    }
    ctx.set_fonts(defs);
}
