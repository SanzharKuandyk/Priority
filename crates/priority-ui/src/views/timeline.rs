use eframe::egui::{self, CornerRadius, Margin, RichText};
use priority_core::activity::PresenceState;
use priority_core::report::format_duration;

use crate::state::UiState;
use crate::theme::Palette;

pub fn show(ui: &mut egui::Ui, state: &UiState) {
    ui.label(
        RichText::new("TODAY'S CAPTURED SPANS")
            .size(11.0)
            .strong()
            .color(Palette::MUTED),
    );
    ui.add_space(10.0);

    if state.today_spans.is_empty() {
        egui::Frame::new()
            .fill(Palette::SURFACE)
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(18))
            .show(ui, |ui| {
                ui.label(
                    RichText::new("No spans recorded today yet. Run priorityd to start capturing.")
                        .color(Palette::MUTED),
                );
            });
        return;
    }

    egui::ScrollArea::vertical().show(ui, |ui| {
        for span in state.today_spans.iter().rev().take(100) {
            let badge_color = match span.presence {
                PresenceState::Active => Palette::ACCENT,
                PresenceState::PassiveMedia => Palette::MET,
                PresenceState::Idle => Palette::MUTED,
            };

            egui::Frame::new()
                .fill(Palette::SURFACE)
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(16, 10))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{:?}", span.presence))
                                .size(11.0)
                                .color(badge_color),
                        );
                        ui.label(RichText::new(&span.exe).strong().color(Palette::TEXT));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format_duration(span.duration_ms()))
                                    .monospace()
                                    .color(Palette::MUTED),
                            );
                        });
                    });
                    if !span.title.is_empty() {
                        ui.label(RichText::new(&span.title).size(12.0).color(Palette::MUTED));
                    }
                });
            ui.add_space(6.0);
        }
    });
}
