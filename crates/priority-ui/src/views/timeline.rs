use eframe::egui::{self, CornerRadius, Margin, RichText};

use crate::state::UiState;
use crate::theme::Palette;

pub fn show(ui: &mut egui::Ui, _state: &UiState) {
    ui.label(
        RichText::new("MULTI-LANE TIMELINE")
            .size(11.0)
            .strong()
            .color(Palette::MUTED),
    );
    ui.add_space(10.0);

    for (lane, desc) in [
        ("Primary", "Focused window receiving input"),
        ("Visible", "Uncovered tiled siblings & PiP windows"),
        ("Audio", "Processes playing sound via WASAPI"),
        ("State", "Active / Passive media / AFK"),
    ] {
        egui::Frame::new()
            .fill(Palette::SURFACE)
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(16, 14))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(lane).strong().color(Palette::TEXT));
                    ui.add_space(12.0);
                    ui.label(RichText::new(desc).color(Palette::MUTED));
                });
            });
        ui.add_space(8.0);
    }
}
