use std::path::PathBuf;

use eframe::egui;

mod app;
mod state;
mod theme;
mod views;

use app::PriorityApp;

pub fn run(db_override: Option<PathBuf>) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Priority")
            .with_inner_size([1120.0, 720.0])
            .with_min_inner_size([820.0, 560.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Priority",
        options,
        Box::new(move |cc| Ok(Box::new(PriorityApp::new(cc, db_override)))),
    )
}
