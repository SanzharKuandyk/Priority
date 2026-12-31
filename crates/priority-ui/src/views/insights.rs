use eframe::egui::{self, CornerRadius, Margin, RichText};
use priority_core::report::format_duration;

use crate::state::UiState;
use crate::theme::Palette;

pub fn show(ui: &mut egui::Ui, state: &UiState) {
    ui.label(
        RichText::new("INSIGHTS & FOCUS REPORTS")
            .size(11.0)
            .strong()
            .color(Palette::MUTED),
    );
    ui.add_space(10.0);

    let total_ms: i64 = state.progress.iter().map(|p| p.tracked_ms).sum();
    ui.horizontal(|ui| {
        metric_card(ui, "Tracked today", &format_duration(total_ms));
        metric_card(ui, "Focus sessions", "—");
        metric_card(ui, "Avg purity", "—");
    });

    ui.add_space(16.0);
    egui::Frame::new()
        .fill(Palette::SURFACE)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(18))
        .show(ui, |ui| {
            ui.label(
                RichText::new("Goal vs Actual charts, Focus Purity breakdowns and peak-hour heatmaps connect to SQLite daily rollups in Phase 2–3.")
                    .color(Palette::MUTED),
            );
        });
}

fn metric_card(ui: &mut egui::Ui, label: &str, value: &str) {
    egui::Frame::new()
        .fill(Palette::SURFACE)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(18, 14))
        .show(ui, |ui| {
            ui.label(RichText::new(label).size(12.0).color(Palette::MUTED));
            ui.add_space(4.0);
            ui.label(
                RichText::new(value)
                    .monospace()
                    .size(20.0)
                    .strong()
                    .color(Palette::TEXT),
            );
        });
}
