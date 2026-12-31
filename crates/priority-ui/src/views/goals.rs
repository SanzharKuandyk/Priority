use eframe::egui::{self, CornerRadius, Margin, RichText};
use priority_core::goal::Goal;
use priority_core::rule::MatchExpr;

use crate::state::UiState;
use crate::theme::Palette;

pub fn show(ui: &mut egui::Ui, state: &mut UiState) {
    ui.columns(2, |columns| {
        columns[0].label(
            RichText::new("GOALS")
                .size(11.0)
                .strong()
                .color(Palette::MUTED),
        );
        columns[0].add_space(8.0);
        for goal in &state.goals {
            let selected = state.selected_goal == Some(goal.id);
            let fill = if selected {
                Palette::SURFACE_HOVER
            } else {
                Palette::SURFACE
            };
            let label = format!("{}  ·  {}m", goal.name, goal.target_mins);
            let btn = egui::Button::new(RichText::new(label).color(Palette::TEXT))
                .fill(fill)
                .corner_radius(CornerRadius::same(6));
            if columns[0]
                .add_sized([columns[0].available_width(), 34.0], btn)
                .clicked()
            {
                state.selected_goal = Some(goal.id);
            }
            columns[0].add_space(4.0);
        }

        let selected = state
            .selected_goal
            .and_then(|id| state.goals.iter().find(|g| g.id == id));
        if let Some(goal) = selected {
            detail_panel(&mut columns[1], goal, state);
        }
    });
}

fn detail_panel(ui: &mut egui::Ui, goal: &Goal, state: &UiState) {
    egui::Frame::new()
        .fill(Palette::SURFACE)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(18))
        .show(ui, |ui| {
            ui.label(
                RichText::new(&goal.name)
                    .size(18.0)
                    .strong()
                    .color(Palette::TEXT),
            );
            ui.add_space(8.0);
            detail_row(ui, "Kind", &format!("{:?}", goal.kind));
            detail_row(ui, "Target", &format!("{} min", goal.target_mins));
            detail_row(
                ui,
                "Streak floor",
                &goal
                    .min_streak_mins
                    .map(|m| format!("{m} min"))
                    .unwrap_or_else(|| "None".to_owned()),
            );
            detail_row(ui, "Control", &format!("{:?}", goal.control));

            ui.add_space(14.0);
            ui.label(
                RichText::new("MATCHING RULES")
                    .size(11.0)
                    .strong()
                    .color(Palette::MUTED),
            );
            ui.add_space(6.0);
            for rule in state.rules.iter().filter(|r| r.goal_id == goal.id) {
                ui.label(
                    RichText::new(format!("• {}", describe_matcher(&rule.matcher)))
                        .color(Palette::TEXT),
                );
            }
        });
}

fn detail_row(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(Palette::MUTED));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(value).monospace().color(Palette::TEXT));
        });
    });
}

fn describe_matcher(matcher: &MatchExpr) -> String {
    match matcher {
        MatchExpr::ExeEquals { value } => format!("exe equals {value}"),
        MatchExpr::TitleContains { value } => format!("title contains \"{value}\""),
        MatchExpr::WorkspaceEquals { value } => format!("workspace is \"{value}\""),
        MatchExpr::AudioExeEquals { value } => format!("audio from {value}"),
    }
}
