use eframe::egui::{self, CornerRadius, Margin, RichText};
use priority_core::goal::{ControlLevel, GoalGroup, GoalKind};
use priority_core::report::format_duration;
use priority_core::rule::{Attribution, MatchExpr, Rule, RuleId, preview_match_ms};

use crate::state::{MatcherKind, UiAction, UiState};
use crate::theme::Palette;

const WEEKDAYS: [&str; 7] = ["M", "T", "W", "T", "F", "S", "S"];

pub fn show(ui: &mut egui::Ui, state: &mut UiState) {
    ui.columns(2, |columns| {
        left_list(&mut columns[0], state);
        right_editor(&mut columns[1], state);
    });
}

fn left_list(ui: &mut egui::Ui, state: &mut UiState) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("GOALS")
                .size(11.0)
                .strong()
                .color(Palette::MUTED),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("+ New Goal").clicked() {
                state.start_new_goal();
            }
        });
    });
    ui.add_space(8.0);

    let goals: Vec<_> = state
        .goals
        .iter()
        .map(|g| (g.id, g.name.clone(), g.target_mins, g.kind))
        .collect();

    egui::ScrollArea::vertical()
        .id_salt("goals_list")
        .show(ui, |ui| {
            for (id, name, target_mins, kind) in goals {
                let selected = state.selected_goal == Some(id);
                let fill = if selected {
                    Palette::SURFACE_HOVER
                } else {
                    Palette::SURFACE
                };
                let prefix = if kind == GoalKind::Cap { "≤" } else { "" };
                let label = format!("{name}  ·  {prefix}{target_mins}m");
                let btn = egui::Button::new(RichText::new(label).color(Palette::TEXT))
                    .fill(fill)
                    .corner_radius(CornerRadius::same(6));
                if ui.add_sized([ui.available_width(), 34.0], btn).clicked() {
                    state.select_goal(id);
                }
                ui.add_space(4.0);
            }
        });
}

fn right_editor(ui: &mut egui::Ui, state: &mut UiState) {
    egui::ScrollArea::vertical()
        .id_salt("goal_editor")
        .show(ui, |ui| {
            egui::Frame::new()
                .fill(Palette::SURFACE)
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(18))
                .show(ui, |ui| {
                    let heading = if state.goal_draft.id.is_some() {
                        "EDIT GOAL"
                    } else {
                        "NEW GOAL"
                    };
                    ui.label(
                        RichText::new(heading)
                            .size(11.0)
                            .strong()
                            .color(Palette::MUTED),
                    );
                    ui.add_space(10.0);

                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Name").color(Palette::MUTED));
                        ui.text_edit_singleline(&mut state.goal_draft.name);
                    });

                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Type").color(Palette::MUTED));
                        egui::ComboBox::from_id_salt("goal_kind")
                            .selected_text(format!("{:?}", state.goal_draft.kind))
                            .show_ui(ui, |ui| {
                                for kind in [
                                    GoalKind::Target,
                                    GoalKind::Cap,
                                    GoalKind::WeeklyQuota,
                                    GoalKind::Budget,
                                ] {
                                    ui.selectable_value(
                                        &mut state.goal_draft.kind,
                                        kind,
                                        format!("{kind:?}"),
                                    );
                                }
                            });

                        ui.label(RichText::new("Group").color(Palette::MUTED));
                        egui::ComboBox::from_id_salt("goal_group")
                            .selected_text(format!("{:?}", state.goal_draft.group))
                            .show_ui(ui, |ui| {
                                for group in [
                                    GoalGroup::Build,
                                    GoalGroup::Learn,
                                    GoalGroup::Limit,
                                    GoalGroup::Project,
                                    GoalGroup::Rest,
                                ] {
                                    ui.selectable_value(
                                        &mut state.goal_draft.group,
                                        group,
                                        format!("{group:?}"),
                                    );
                                }
                            });
                    });

                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Target (min)").color(Palette::MUTED));
                        ui.add(
                            egui::DragValue::new(&mut state.goal_draft.target_mins).range(1..=1440),
                        );
                        ui.add_space(10.0);
                        ui.checkbox(&mut state.goal_draft.use_streak_floor, "Streak floor");
                        if state.goal_draft.use_streak_floor {
                            ui.add(
                                egui::DragValue::new(&mut state.goal_draft.min_streak_mins)
                                    .range(1..=720)
                                    .suffix("m"),
                            );
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Days").color(Palette::MUTED));
                        for (idx, day) in WEEKDAYS.iter().enumerate() {
                            let bit = 1u8 << idx;
                            let active = (state.goal_draft.active_days_mask & bit) != 0;
                            let fill = if active {
                                Palette::ACCENT.linear_multiply(0.35)
                            } else {
                                Palette::TRACK
                            };
                            let btn = egui::Button::new(RichText::new(*day).color(Palette::TEXT))
                                .fill(fill)
                                .corner_radius(CornerRadius::same(4));
                            if ui.add_sized([26.0, 24.0], btn).clicked() {
                                state.goal_draft.active_days_mask ^= bit;
                            }
                        }
                    });

                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Control").color(Palette::MUTED));
                        egui::ComboBox::from_id_salt("goal_control")
                            .selected_text(format!("{:?}", state.goal_draft.control))
                            .show_ui(ui, |ui| {
                                for ctrl in [
                                    ControlLevel::Silent,
                                    ControlLevel::Gentle,
                                    ControlLevel::Confirm,
                                    ControlLevel::Strict,
                                ] {
                                    ui.selectable_value(
                                        &mut state.goal_draft.control,
                                        ctrl,
                                        format!("{ctrl:?}"),
                                    );
                                }
                            });

                        ui.label(RichText::new("Priority").color(Palette::MUTED));
                        ui.add(
                            egui::DragValue::new(&mut state.goal_draft.priority).range(-100..=100),
                        );
                    });

                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui.button("Save Goal").clicked() {
                            state
                                .pending_actions
                                .push(UiAction::SaveGoal(state.goal_draft.clone()));
                        }
                        if let Some(id) = state.goal_draft.id
                            && ui
                                .button(RichText::new("Delete").color(Palette::OVER))
                                .clicked()
                        {
                            state.pending_actions.push(UiAction::DeleteGoal(id));
                        }
                    });

                    if let Some(goal_id) = state.goal_draft.id {
                        ui.add_space(18.0);
                        rules_section(ui, state, goal_id);
                    }
                });
        });
}

fn rules_section(ui: &mut egui::Ui, state: &mut UiState, goal_id: priority_core::goal::GoalId) {
    ui.label(
        RichText::new("MATCHING RULES")
            .size(11.0)
            .strong()
            .color(Palette::MUTED),
    );
    ui.add_space(6.0);

    let rules: Vec<_> = state
        .rules
        .iter()
        .filter(|r| r.goal_id == goal_id)
        .cloned()
        .collect();

    for rule in rules {
        let preview_ms = preview_match_ms(&rule, &state.recent_spans);
        ui.horizontal(|ui| {
            ui.label(RichText::new(describe_matcher(&rule.matcher)).color(Palette::TEXT));
            if rule.attribution == Attribution::CoCount {
                ui.label(RichText::new("co-count").size(11.0).color(Palette::ACCENT));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Remove").clicked() {
                    state.pending_actions.push(UiAction::DeleteRule(rule.id));
                }
                ui.label(
                    RichText::new(format!("{} (7d)", format_duration(preview_ms)))
                        .monospace()
                        .size(12.0)
                        .color(Palette::MUTED),
                );
            });
        });
    }

    ui.add_space(10.0);
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("new_rule_kind")
            .selected_text(state.new_rule_kind.label())
            .show_ui(ui, |ui| {
                for kind in [
                    MatcherKind::ExeEquals,
                    MatcherKind::TitleContains,
                    MatcherKind::WorkspaceEquals,
                    MatcherKind::AudioExeEquals,
                ] {
                    ui.selectable_value(&mut state.new_rule_kind, kind, kind.label());
                }
            });

        ui.text_edit_singleline(&mut state.new_rule_value);
        let mut co_count = state.new_rule_attribution == Attribution::CoCount;
        if ui.checkbox(&mut co_count, "Co-count").changed() {
            state.new_rule_attribution = if co_count {
                Attribution::CoCount
            } else {
                Attribution::Exclusive
            };
        }
    });

    let trimmed = state.new_rule_value.trim();
    if !trimmed.is_empty() {
        let candidate = Rule {
            id: RuleId(0),
            goal_id,
            matcher: state.new_rule_kind.build(trimmed.to_owned()),
            attribution: state.new_rule_attribution,
            priority: state.goal_draft.priority,
        };
        let match_ms = preview_match_ms(&candidate, &state.recent_spans);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "Preview: matches {} in last 7 days",
                    format_duration(match_ms)
                ))
                .size(12.0)
                .color(Palette::ACCENT),
            );
            if ui.button("+ Add Rule").clicked() {
                state.pending_actions.push(UiAction::AddRule {
                    goal_id,
                    matcher: candidate.matcher,
                    attribution: state.new_rule_attribution,
                    priority: state.goal_draft.priority,
                });
            }
        });
    }
}

fn describe_matcher(matcher: &MatchExpr) -> String {
    match matcher {
        MatchExpr::ExeEquals { value } => format!("exe equals {value}"),
        MatchExpr::TitleContains { value } => format!("title contains \"{value}\""),
        MatchExpr::WorkspaceEquals { value } => format!("workspace is \"{value}\""),
        MatchExpr::AudioExeEquals { value } => format!("audio from {value}"),
    }
}
