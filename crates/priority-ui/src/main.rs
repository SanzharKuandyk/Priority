use eframe::egui;

mod app;
mod state;
mod theme;
mod views;

use app::PriorityApp;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Priority")
            .with_inner_size([1040.0, 680.0])
            .with_min_inner_size([760.0, 520.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Priority",
        options,
        Box::new(|cc| Ok(Box::new(PriorityApp::new(cc)))),
    )
}
