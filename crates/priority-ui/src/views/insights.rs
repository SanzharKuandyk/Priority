use eframe::egui::{self, CornerRadius, Margin, RichText};
use priority_core::report::format_duration;

use crate::state::{UiAction, UiState};
use crate::theme::Palette;

pub fn show(ui: &mut egui::Ui, state: &mut UiState) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("INSIGHTS · TODAY")
                .size(11.0)
                .strong()
                .color(Palette::MUTED),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Export Markdown").clicked() {
                state.pending_actions.push(UiAction::ExportMarkdown);
            }
            if ui.button("Export CSV").clicked() {
                state.pending_actions.push(UiAction::ExportCsv);
            }
        });
    });
    ui.add_space(10.0);

    let total_ms: i64 = state.today_rollups.iter().map(|r| r.total_ms).sum();
    let active_ms: i64 = state.today_rollups.iter().map(|r| r.active_ms).sum();
    let media_ms: i64 = state.today_rollups.iter().map(|r| r.passive_media_ms).sum();

    ui.horizontal(|ui| {
        metric_card(ui, "Tracked today", &format_duration(total_ms));
        metric_card(ui, "Active", &format_duration(active_ms));
        metric_card(ui, "Passive media", &format_duration(media_ms));
    });

    ui.add_space(18.0);
    ui.label(
        RichText::new("TOP APPS (SQLITE ROLLUPS)")
            .size(11.0)
            .strong()
            .color(Palette::MUTED),
    );
    ui.add_space(6.0);

    if state.today_rollups.is_empty() {
        egui::Frame::new()
            .fill(Palette::SURFACE)
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(18))
            .show(ui, |ui| {
                ui.label(RichText::new("No rollups recorded today yet.").color(Palette::MUTED));
            });
        return;
    }

    egui::ScrollArea::vertical().show(ui, |ui| {
        for row in state.today_rollups.iter().take(20) {
            egui::Frame::new()
                .fill(Palette::SURFACE)
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(16, 10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&row.exe).color(Palette::TEXT));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format_duration(row.total_ms))
                                    .monospace()
                                    .color(Palette::MUTED),
                            );
                        });
                    });
                });
            ui.add_space(6.0);
        }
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
