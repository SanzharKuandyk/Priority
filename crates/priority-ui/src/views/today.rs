use eframe::egui::{self, CornerRadius, Margin, RichText, Sense, Vec2};
use priority_core::goal::{Goal, GoalKind, GoalProgress, GoalRuntimeState};
use priority_core::report::format_duration;

use crate::state::UiState;
use crate::theme::Palette;

pub fn show(ui: &mut egui::Ui, state: &UiState) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        active_card(ui, state);
        ui.add_space(20.0);

        section_heading(ui, "DAILY GOALS");
        ui.add_space(6.0);
        for goal in state.goals.iter().filter(|g| g.kind != GoalKind::Cap) {
            if let Some(progress) = state.progress.iter().find(|p| p.goal_id == goal.id) {
                goal_row(ui, goal, progress);
                ui.add_space(8.0);
            }
        }

        ui.add_space(16.0);
        section_heading(ui, "LIMITS");
        ui.add_space(6.0);
        for goal in state.goals.iter().filter(|g| g.kind == GoalKind::Cap) {
            if let Some(progress) = state.progress.iter().find(|p| p.goal_id == goal.id) {
                goal_row(ui, goal, progress);
                ui.add_space(8.0);
            }
        }

        if state.unassigned_count > 0 {
            ui.add_space(18.0);
            review_banner(ui, state.unassigned_count, state.unassigned_mins);
        }
    });
}

fn active_card(ui: &mut egui::Ui, state: &UiState) {
    egui::Frame::new()
        .fill(Palette::SURFACE)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(18))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("● NOW TRACKING")
                        .size(11.0)
                        .color(Palette::ACCENT),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new("Preview Data")
                            .size(11.0)
                            .color(Palette::MUTED),
                    );
                });
            });
            ui.add_space(6.0);
            ui.label(
                RichText::new(format!(
                    "{}  ·  {}",
                    state.active_label, state.active_detail
                ))
                .size(18.0)
                .strong()
                .color(Palette::TEXT),
            );
            if let Some(secondary) = &state.active_secondary {
                ui.add_space(4.0);
                ui.label(RichText::new(secondary).size(12.5).color(Palette::MUTED));
            }
        });
}

fn section_heading(ui: &mut egui::Ui, title: &str) {
    ui.label(
        RichText::new(title)
            .size(11.0)
            .strong()
            .color(Palette::MUTED),
    );
}

fn goal_row(ui: &mut egui::Ui, goal: &Goal, progress: &GoalProgress) {
    let color = state_color(progress.state);
    let status = status_label(goal, progress);
    let ratio_text = format!(
        "{} / {}",
        format_duration(progress.tracked_ms),
        format_duration(progress.target_ms),
    );

    egui::Frame::new()
        .fill(Palette::SURFACE)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&goal.name).size(14.0).color(Palette::TEXT));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(status).size(12.5).color(color));
                    ui.add_space(16.0);
                    ui.label(
                        RichText::new(ratio_text)
                            .monospace()
                            .size(12.5)
                            .color(Palette::MUTED),
                    );
                });
            });
            ui.add_space(8.0);
            progress_bar(ui, progress.ratio(), color);
        });
}

fn progress_bar(ui: &mut egui::Ui, ratio: f32, fill_color: egui::Color32) {
    let desired = Vec2::new(ui.available_width(), 6.0);
    let (rect, _response) = ui.allocate_exact_size(desired, Sense::hover());
    let radius = CornerRadius::same(3);

    ui.painter().rect_filled(rect, radius, Palette::TRACK);
    if ratio > 0.0 {
        let mut fill_rect = rect;
        fill_rect.set_width((rect.width() * ratio.clamp(0.0, 1.0)).max(4.0));
        ui.painter().rect_filled(fill_rect, radius, fill_color);
    }
}

fn review_banner(ui: &mut egui::Ui, count: usize, mins: u32) {
    egui::Frame::new()
        .fill(Palette::SURFACE)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("{count} unassigned blocks ({mins}m)"))
                        .color(Palette::MUTED),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new("Review queue arrives in Phase 2").color(Palette::MUTED),
                    );
                });
            });
        });
}

fn state_color(state: GoalRuntimeState) -> egui::Color32 {
    match state {
        GoalRuntimeState::Met => Palette::MET,
        GoalRuntimeState::Active => Palette::ACCENT,
        GoalRuntimeState::NearCap => Palette::WARN,
        GoalRuntimeState::OverCap => Palette::OVER,
        GoalRuntimeState::Scheduled | GoalRuntimeState::Snoozed | GoalRuntimeState::Frozen => {
            Palette::MUTED
        }
    }
}

fn status_label(goal: &Goal, progress: &GoalProgress) -> String {
    match progress.state {
        GoalRuntimeState::Met => {
            if progress.streak_days > 0 {
                format!("Met · {}d", progress.streak_days)
            } else {
                "Met".to_owned()
            }
        }
        GoalRuntimeState::OverCap => format!("+{} over", format_duration(progress.overage_ms())),
        GoalRuntimeState::NearCap => format!("{} left", format_duration(progress.remaining_ms())),
        GoalRuntimeState::Frozen => "Frozen".to_owned(),
        GoalRuntimeState::Snoozed => "Snoozed".to_owned(),
        GoalRuntimeState::Active | GoalRuntimeState::Scheduled => match goal.kind {
            GoalKind::Cap => format!("{} left", format_duration(progress.remaining_ms())),
            _ => format!("{} left", format_duration(progress.remaining_ms())),
        },
    }
}
