use std::path::PathBuf;

use eframe::egui;

mod app;
mod state;
mod theme;
mod views;

use app::PriorityApp;

const ICON_PNG: &[u8] = include_bytes!("../../../../assets/priority-64.png");

pub fn run(db_override: Option<PathBuf>) -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Priority")
        .with_inner_size([1120.0, 720.0])
        .with_min_inner_size([820.0, 560.0]);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(ICON_PNG) {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Priority",
        options,
        Box::new(move |cc| Ok(Box::new(PriorityApp::new(cc, db_override)))),
    )
}
