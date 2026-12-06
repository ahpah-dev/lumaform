#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use lumaform::{app, theme};

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([960.0, 680.0])
            .with_icon(theme::window_icon())
            .with_decorations(false),
        ..Default::default()
    };
    eframe::run_native(
        "Lumaform",
        options,
        Box::new(|creation| Ok(Box::new(app::Studio::new(creation)))),
    )
}
