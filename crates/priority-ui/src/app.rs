use eframe::egui::{self, CornerRadius, Margin, RichText};
use priority_core::goal::AppMode;

use crate::state::{Tab, UiState};
use crate::theme::{Palette, apply_theme};
use crate::views;

pub struct PriorityApp {
    state: UiState,
}

impl PriorityApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply_theme(&cc.egui_ctx);
        Self {
            state: UiState::seeded_preview(),
        }
    }
}

impl eframe::App for PriorityApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::top("top_bar")
            .frame(
                egui::Frame::new()
                    .fill(Palette::BG)
                    .inner_margin(Margin::symmetric(24, 14)),
            )
            .show(ui, |ui| {
                top_bar(ui, &mut self.state);
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(Palette::BG)
                    .inner_margin(Margin::symmetric(24, 12)),
            )
            .show(ui, |ui| match self.state.active_tab {
                Tab::Today => views::today::show(ui, &self.state),
                Tab::Timeline => views::timeline::show(ui, &self.state),
                Tab::Goals => views::goals::show(ui, &mut self.state),
                Tab::Insights => views::insights::show(ui, &self.state),
            });
    }
}

fn top_bar(ui: &mut egui::Ui, state: &mut UiState) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Priority")
                .size(16.0)
                .strong()
                .color(Palette::TEXT),
        );
        ui.add_space(20.0);

        for (tab, label) in [
            (Tab::Today, "Today"),
            (Tab::Timeline, "Timeline"),
            (Tab::Goals, "Goals"),
            (Tab::Insights, "Insights"),
        ] {
            let selected = state.active_tab == tab;
            let text_color = if selected {
                Palette::TEXT
            } else {
                Palette::MUTED
            };
            let fill = if selected {
                Palette::SURFACE_HOVER
            } else {
                egui::Color32::TRANSPARENT
            };
            let button = egui::Button::new(RichText::new(label).color(text_color))
                .fill(fill)
                .corner_radius(CornerRadius::same(6));
            if ui.add(button).clicked() {
                state.active_tab = tab;
            }
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut next_mode = state.mode;
            egui::ComboBox::from_id_salt("mode_switch")
                .selected_text(mode_label(state.mode))
                .show_ui(ui, |ui| {
                    for mode in [
                        AppMode::Normal,
                        AppMode::Focus,
                        AppMode::Chill,
                        AppMode::Paused,
                    ] {
                        ui.selectable_value(&mut next_mode, mode, mode_label(mode));
                    }
                });
            if next_mode != state.mode {
                state.set_mode(next_mode);
            }
        });
    });
}

fn mode_label(mode: AppMode) -> &'static str {
    match mode {
        AppMode::Normal => "Mode: Normal",
        AppMode::Focus => "Mode: Focus",
        AppMode::Chill => "Mode: Chill",
        AppMode::Paused => "Mode: Paused",
    }
}
