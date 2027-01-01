use eframe::egui::{self, CornerRadius, Margin, RichText, Stroke};
use priority_core::goal::{ControlLevel, GoalGroup, GoalId, GoalKind};
use priority_core::report::format_duration;
use priority_core::rule::{Attribution, MatchExpr, Rule, RuleId, preview_match_ms};

use crate::ui::state::{MatcherKind, UiAction, UiState};
use crate::ui::theme::{
    Palette, card_frame, compact_card_frame, group_color, pill, primary_button, section_heading,
    status_dot,
};

const WEEKDAYS: [&str; 7] = ["M", "T", "W", "T", "F", "S", "S"];

pub fn show(ui: &mut egui::Ui, state: &mut UiState) {
    let total_w = ui.available_width();
    let sidebar_w = (total_w * 0.30).clamp(220.0, 290.0);

    ui.horizontal_top(|ui| {
        ui.allocate_ui(egui::vec2(sidebar_w, ui.available_height()), |ui| {
            left_list(ui, state);
        });
        ui.add_space(16.0);
        ui.allocate_ui(
            egui::vec2(
                (total_w - sidebar_w - 16.0).max(360.0),
                ui.available_height(),
            ),
            |ui| {
                right_editor(ui, state);
            },
        );
    });
}

fn left_list(ui: &mut egui::Ui, state: &mut UiState) {
    ui.horizontal(|ui| {
        section_heading(ui, "GOALS");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(primary_button("+ New")).clicked() {
                state.start_new_goal();
            }
        });
    });
    ui.add_space(8.0);

    let targets: Vec<_> = state
        .goals
        .iter()
        .filter(|g| g.kind != GoalKind::Cap)
        .map(|g| (g.id, g.name.clone(), g.target_mins, g.group, g.kind))
        .collect();
    let caps: Vec<_> = state
        .goals
        .iter()
        .filter(|g| g.kind == GoalKind::Cap)
        .map(|g| (g.id, g.name.clone(), g.target_mins, g.group, g.kind))
        .collect();

    egui::ScrollArea::vertical()
        .id_salt("goals_list")
        .show(ui, |ui| {
            if !targets.is_empty() {
                section_heading(ui, "TARGETS");
                ui.add_space(4.0);
                for (id, name, mins, group, kind) in targets {
                    sidebar_goal_item(ui, state, id, &name, mins, group, kind);
                }
                ui.add_space(10.0);
            }
            if !caps.is_empty() {
                section_heading(ui, "LIMITS");
                ui.add_space(4.0);
                for (id, name, mins, group, kind) in caps {
                    sidebar_goal_item(ui, state, id, &name, mins, group, kind);
                }
            }
        });
}

fn sidebar_goal_item(
    ui: &mut egui::Ui,
    state: &mut UiState,
    id: GoalId,
    name: &str,
    target_mins: u32,
    group: GoalGroup,
    kind: GoalKind,
) {
    let selected = state.selected_goal == Some(id);
    let accent = group_color(group);
    let prefix = if kind == GoalKind::Cap { "<= " } else { "" };

    let frame = egui::Frame::new()
        .fill(if selected {
            Palette::SURFACE_ELEVATED
        } else {
            Palette::SURFACE
        })
        .stroke(Stroke::new(
            1.0,
            if selected {
                accent.linear_multiply(0.55)
            } else {
                Palette::BORDER_SUBTLE
            },
        ))
        .corner_radius(CornerRadius::same(7))
        .inner_margin(Margin::symmetric(12, 8));

    let resp = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            status_dot(ui, accent, true);
            ui.label(RichText::new(name).size(13.0).strong().color(if selected {
                Palette::TEXT
            } else {
                Palette::MUTED
            }));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{prefix}{target_mins}m"))
                        .monospace()
                        .size(11.5)
                        .color(Palette::FAINT),
                );
            });
        });
    });

    if ui
        .interact(
            resp.response.rect,
            egui::Id::unique(("sidebar_goal", id.0)),
            egui::Sense::click(),
        )
        .clicked()
    {
        state.select_goal(id);
    }
    ui.add_space(4.0);
}

fn right_editor(ui: &mut egui::Ui, state: &mut UiState) {
    egui::ScrollArea::vertical()
        .id_salt("goal_editor")
        .show(ui, |ui| {
            card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                let heading = if state.goal_draft.id.is_some() {
                    "EDIT GOAL"
                } else {
                    "NEW GOAL"
                };
                section_heading(ui, heading);
                ui.add_space(10.0);

                egui::Grid::new("goal_editor_grid")
                    .num_columns(2)
                    .spacing([18.0, 10.0])
                    .show(ui, |ui| {
                        ui.label(RichText::new("Name").color(Palette::MUTED));
                        ui.add(
                            egui::TextEdit::singleline(&mut state.goal_draft.name)
                                .desired_width(260.0)
                                .hint_text("e.g. Blender, Deep Coding"),
                        );
                        ui.end_row();

                        ui.label(RichText::new("Type").color(Palette::MUTED));
                        ui.horizontal(|ui| {
                            for (kind, label) in [
                                (GoalKind::Target, "Target"),
                                (GoalKind::Cap, "Cap"),
                                (GoalKind::WeeklyQuota, "Weekly"),
                                (GoalKind::Budget, "Budget"),
                            ] {
                                let active = state.goal_draft.kind == kind;
                                let btn = egui::Button::new(RichText::new(label).size(12.0).color(
                                    if active {
                                        Palette::ACCENT
                                    } else {
                                        Palette::MUTED
                                    },
                                ))
                                .fill(if active {
                                    Palette::ACCENT.linear_multiply(0.18)
                                } else {
                                    Palette::SURFACE_ELEVATED
                                })
                                .stroke(Stroke::new(
                                    1.0,
                                    if active {
                                        Palette::ACCENT.linear_multiply(0.45)
                                    } else {
                                        Palette::BORDER_SUBTLE
                                    },
                                ))
                                .corner_radius(CornerRadius::same(6));
                                if ui.add(btn).clicked() {
                                    state.goal_draft.kind = kind;
                                }
                            }
                        });
                        ui.end_row();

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
                        ui.end_row();

                        ui.label(RichText::new("Target").color(Palette::MUTED));
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::DragValue::new(&mut state.goal_draft.target_mins)
                                    .range(1..=1440)
                                    .suffix(" min"),
                            );
                            ui.add_space(12.0);
                            ui.checkbox(&mut state.goal_draft.use_streak_floor, "Streak floor");
                            if state.goal_draft.use_streak_floor {
                                ui.add(
                                    egui::DragValue::new(&mut state.goal_draft.min_streak_mins)
                                        .range(1..=720)
                                        .suffix(" min"),
                                );
                            }
                        });
                        ui.end_row();

                        ui.label(RichText::new("Schedule").color(Palette::MUTED));
                        ui.horizontal(|ui| {
                            for (idx, day) in WEEKDAYS.iter().enumerate() {
                                let bit = 1u8 << idx;
                                let active = (state.goal_draft.active_days_mask & bit) != 0;
                                let btn = egui::Button::new(RichText::new(*day).size(11.5).color(
                                    if active {
                                        Palette::ACCENT
                                    } else {
                                        Palette::FAINT
                                    },
                                ))
                                .fill(if active {
                                    Palette::ACCENT.linear_multiply(0.22)
                                } else {
                                    Palette::TRACK
                                })
                                .stroke(Stroke::NONE)
                                .corner_radius(CornerRadius::same(5));
                                if ui.add_sized([28.0, 24.0], btn).clicked() {
                                    state.goal_draft.active_days_mask ^= bit;
                                }
                            }
                        });
                        ui.end_row();

                        ui.label(RichText::new("Control").color(Palette::MUTED));
                        ui.horizontal(|ui| {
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
                            ui.add_space(12.0);
                            ui.label(RichText::new("Priority").color(Palette::MUTED));
                            ui.add(
                                egui::DragValue::new(&mut state.goal_draft.priority)
                                    .range(-100..=100),
                            );
                        });
                        ui.end_row();
                    });

                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if ui.add(primary_button("Save Goal")).clicked() {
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
                    ui.add_space(20.0);
                    rules_section(ui, state, goal_id);
                }
            });
        });
}

fn rules_section(ui: &mut egui::Ui, state: &mut UiState, goal_id: GoalId) {
    section_heading(ui, "MATCHING RULES");
    ui.add_space(8.0);

    let rules: Vec<_> = state
        .rules
        .iter()
        .filter(|r| r.goal_id == goal_id)
        .cloned()
        .collect();

    if rules.is_empty() {
        ui.label(
            RichText::new("No rules yet - add one below to auto-track this goal.")
                .size(12.0)
                .color(Palette::FAINT),
        );
    }

    for rule in rules {
        let preview_ms = preview_match_ms(&rule, &state.recent_spans);
        compact_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(describe_matcher(&rule.matcher)).color(Palette::TEXT));
                if rule.attribution == Attribution::CoCount {
                    pill(ui, "co-count", Palette::LEARN);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .button(RichText::new("Remove").size(11.5).color(Palette::MUTED))
                        .clicked()
                    {
                        state.pending_actions.push(UiAction::DeleteRule(rule.id));
                    }
                    pill(
                        ui,
                        &format!("{} (7d)", format_duration(preview_ms)),
                        Palette::MUTED,
                    );
                });
            });
        });
        ui.add_space(4.0);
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

        ui.add(
            egui::TextEdit::singleline(&mut state.new_rule_value)
                .hint_text("e.g. blender.exe")
                .desired_width(210.0),
        );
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
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            pill(
                ui,
                &format!("Preview: {} in last 7 days", format_duration(match_ms)),
                Palette::ACCENT,
            );
            if ui.add(primary_button("+ Add Rule")).clicked() {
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
