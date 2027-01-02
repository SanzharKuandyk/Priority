use std::path::PathBuf;

use eframe::egui;

mod app;
mod components;
mod icons;
#[cfg(test)]
mod offscreen;
mod state;
mod theme;
mod updater;
mod views;

use app::PriorityApp;

use state::Tab;

const ICON_PNG: &[u8] = include_bytes!("../../../../assets/priority-64.png");

pub fn run(db_override: Option<PathBuf>, initial_tab: Option<&str>) -> eframe::Result {
    let tab = match initial_tab {
        Some("timeline") => Tab::Timeline,
        Some("goals") => Tab::Goals,
        Some("insights") => Tab::Insights,
        Some("settings") => Tab::Settings,
        _ => Tab::Today,
    };

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Priority")
        .with_inner_size([1160.0, 760.0])
        .with_min_inner_size([840.0, 580.0]);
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
        Box::new(move |cc| Ok(Box::new(PriorityApp::new(cc, db_override, tab)))),
    )
}
