#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod chrome;
mod artwork;
mod model;
mod sgdb;
mod steam;
mod theme;
mod ui_artwork;
mod ui_library;
mod vdf;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Frostshelf")
            .with_app_id("frostshelf")
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([960.0, 600.0])
            .with_transparent(true)
            .with_decorations(false)
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png"))
                    .expect("valid embedded icon"),
            ),
        ..Default::default()
    };
    eframe::run_native(
        "Frostshelf",
        options,
        Box::new(|cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            install_fonts(&cc.egui_ctx);
            Ok(Box::new(app::App::new(cc)))
        }),
    )
}

/// Use Segoe UI (Variable) from the Windows font folder as the primary proportional font,
/// and Segoe UI Semibold for headings. Falls back to egui's bundled fonts.
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let dir = std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("C:\\Windows"))
        .join("Fonts");
    let read = |names: &[&str]| names.iter().find_map(|n| std::fs::read(dir.join(n)).ok());

    let regular = read(&["segoeui.ttf", "SegUIVar.ttf"]);
    let semibold = read(&["seguisb.ttf"]);
    let bold = read(&["segoeuib.ttf"]);
    let symbols = read(&["seguisym.ttf"]);

    let prop = fonts.families.entry(egui::FontFamily::Proportional).or_default();
    let mut inserted = Vec::new();
    if let Some(bytes) = regular {
        inserted.push(("segoe-ui".to_owned(), bytes));
        prop.insert(0, "segoe-ui".to_owned());
    }
    if let Some(bytes) = symbols {
        inserted.push(("segoe-ui-symbol".to_owned(), bytes));
        prop.push("segoe-ui-symbol".to_owned());
    }
    let mut semibold_family = prop.clone();
    if let Some(bytes) = semibold {
        inserted.push(("segoe-ui-semibold".to_owned(), bytes));
        semibold_family.insert(0, "segoe-ui-semibold".to_owned());
    }
    let mut bold_family = semibold_family.clone();
    if let Some(bytes) = bold {
        inserted.push(("segoe-ui-bold".to_owned(), bytes));
        bold_family.insert(0, "segoe-ui-bold".to_owned());
    }
    fonts.families.insert(egui::FontFamily::Name(theme::SEMIBOLD.into()), semibold_family);
    fonts.families.insert(egui::FontFamily::Name(theme::BOLD.into()), bold_family);
    for (name, bytes) in inserted {
        fonts.font_data.insert(name, egui::FontData::from_owned(bytes));
    }
    ctx.set_fonts(fonts);
}
