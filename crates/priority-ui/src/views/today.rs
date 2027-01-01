use eframe::egui::{self, CornerRadius, Margin, RichText, Sense, Vec2};
use priority_core::focus::FocusMode;
use priority_core::goal::{Goal, GoalKind, GoalProgress, GoalRuntimeState};
use priority_core::report::{format_duration, format_timer};

use crate::state::{FocusPreset, UiAction, UiState};
use crate::theme::Palette;

pub fn show(ui: &mut egui::Ui, state: &mut UiState) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        active_card(ui, state);
        ui.add_space(12.0);
        focus_card(ui, state);
        ui.add_space(20.0);

        if state.goals.is_empty() {
            empty_goals_card(ui, state);
        } else {
            section_heading(ui, "DAILY GOALS");
            ui.add_space(6.0);
            for goal in state.goals.iter().filter(|g| g.kind != GoalKind::Cap) {
                if let Some(progress) = state.progress.iter().find(|p| p.goal_id == goal.id) {
                    goal_row(ui, goal, progress);
                    ui.add_space(8.0);
                }
            }

            let caps: Vec<&Goal> = state
                .goals
                .iter()
                .filter(|g| g.kind == GoalKind::Cap)
                .collect();
            if !caps.is_empty() {
                ui.add_space(14.0);
                section_heading(ui, "LIMITS");
                ui.add_space(6.0);
                for goal in caps {
                    if let Some(progress) = state.progress.iter().find(|p| p.goal_id == goal.id) {
                        goal_row(ui, goal, progress);
                        ui.add_space(8.0);
                    }
                }
            }
        }

        if !state.unassigned.is_empty() {
            ui.add_space(18.0);
            unassigned_section(ui, state);
        }
    });
}

fn active_card(ui: &mut egui::Ui, state: &UiState) {
    egui::Frame::new()
        .fill(Palette::SURFACE)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(18))
        .show(ui, |ui| {
            let (badge, headline, detail, extras) = match state.live.as_ref() {
                Some(live) => {
                    let exe = live.active_exe.as_deref().unwrap_or("No active window");
                    let title = live
                        .active_title
                        .as_deref()
                        .filter(|t| !t.is_empty())
                        .unwrap_or("Idle or untitled");
                    let mut parts = Vec::new();
                    if let Some(ws) = live.workspace.as_deref() {
                        parts.push(format!("Workspace: {ws}"));
                    }
                    if live.is_fullscreen {
                        parts.push("Fullscreen".to_owned());
                    }
                    if live.visible_count > 0 {
                        parts.push(format!("{} visible", live.visible_count));
                    }
                    if !live.audio_exes.is_empty() {
                        parts.push(format!("Audio: {}", live.audio_exes.join(", ")));
                    }
                    (
                        format!("● LIVE · {:?}", live.presence),
                        exe.to_owned(),
                        title.to_owned(),
                        (!parts.is_empty()).then(|| parts.join("  ·  ")),
                    )
                }
                None => (
                    "○ DAEMON OFFLINE".to_owned(),
                    "Start priorityd to track live activity".to_owned(),
                    format!("Watching {}", state.db_path.display()),
                    None,
                ),
            };

            ui.label(
                RichText::new(badge)
                    .size(11.0)
                    .color(if state.live.is_some() {
                        Palette::ACCENT
                    } else {
                        Palette::MUTED
                    }),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new(headline)
                    .size(18.0)
                    .strong()
                    .color(Palette::TEXT),
            );
            ui.add_space(3.0);
            ui.label(RichText::new(detail).size(12.5).color(Palette::MUTED));
            if let Some(line) = extras {
                ui.add_space(4.0);
                ui.label(RichText::new(line).size(11.5).color(Palette::ACCENT));
            }
        });
}

fn focus_card(ui: &mut egui::Ui, state: &mut UiState) {
    if state.goals.is_empty() {
        return;
    }

    egui::Frame::new()
        .fill(Palette::SURFACE)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(18, 14))
        .show(ui, |ui| {
            if let Some(session) = state.running_focus.as_ref() {
                let goal_name = state.goal_name(session.goal_id).to_owned();
                let elapsed = session.elapsed_ms(state.now_ms);
                let timer_text = match session.mode {
                    FocusMode::Countdown { target_mins } => {
                        let target_ms = i64::from(target_mins) * 60_000;
                        let rem = target_ms - elapsed;
                        if rem >= 0 {
                            format!("{} left", format_timer(rem))
                        } else {
                            format!("+{} over", format_timer(-rem))
                        }
                    }
                    FocusMode::Pomodoro { work_mins, .. } => {
                        let target_ms = i64::from(work_mins) * 60_000;
                        format!("{} left", format_timer((target_ms - elapsed).max(0)))
                    }
                    FocusMode::Stopwatch | FocusMode::Flowtime => format_timer(elapsed),
                };
                let purity_pct = session.purity_ratio() * 100.0;

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("FOCUS · {goal_name}"))
                            .size(12.0)
                            .strong()
                            .color(Palette::MET),
                    );
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new(timer_text)
                            .monospace()
                            .size(16.0)
                            .strong()
                            .color(Palette::TEXT),
                    );
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new(format!("Purity {purity_pct:.0}%"))
                            .monospace()
                            .size(12.0)
                            .color(Palette::MUTED),
                    );
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut state.focus_note)
                            .hint_text("Optional 1-line session note…")
                            .desired_width(340.0),
                    );
                    if ui.button("Complete").clicked() {
                        state.pending_actions.push(UiAction::CompleteFocus);
                    }
                    if ui
                        .button(RichText::new("Cancel").color(Palette::MUTED))
                        .clicked()
                    {
                        state.pending_actions.push(UiAction::CancelFocus);
                    }
                });
                return;
            }

            let goal_choices: Vec<_> = state.goals.iter().map(|g| (g.id, g.name.clone())).collect();
            let selected_label = state
                .focus_goal_id
                .and_then(|id| goal_choices.iter().find(|(gid, _)| *gid == id))
                .map(|(_, name)| name.as_str())
                .unwrap_or("Pick goal");

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("FOCUS TIMER")
                        .size(11.0)
                        .strong()
                        .color(Palette::MUTED),
                );
                ui.add_space(10.0);
                egui::ComboBox::from_id_salt("focus_goal_pick")
                    .selected_text(selected_label)
                    .show_ui(ui, |ui| {
                        for (id, name) in &goal_choices {
                            ui.selectable_value(&mut state.focus_goal_id, Some(*id), name);
                        }
                    });
                egui::ComboBox::from_id_salt("focus_preset_pick")
                    .selected_text(state.focus_preset.label())
                    .show_ui(ui, |ui| {
                        for preset in [
                            FocusPreset::Stopwatch,
                            FocusPreset::Countdown25,
                            FocusPreset::Countdown45,
                            FocusPreset::Pomodoro25,
                            FocusPreset::Flowtime,
                        ] {
                            ui.selectable_value(&mut state.focus_preset, preset, preset.label());
                        }
                    });
                if let Some(goal_id) = state.focus_goal_id
                    && ui.button("Start Focus").clicked()
                {
                    state.pending_actions.push(UiAction::StartFocus {
                        goal_id,
                        mode: state.focus_preset.to_mode(),
                    });
                }
            });
        });
}

fn empty_goals_card(ui: &mut egui::Ui, state: &mut UiState) {
    egui::Frame::new()
        .fill(Palette::SURFACE)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(18))
        .show(ui, |ui| {
            ui.label(
                RichText::new("No goals yet")
                    .size(16.0)
                    .strong()
                    .color(Palette::TEXT),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "Add starter goals (Coding, Blender, Gaming) or create your own in the Goals tab.",
                )
                .color(Palette::MUTED),
            );
            ui.add_space(10.0);
            if ui.button("Add starter goals").clicked() {
                state.pending_actions.push(UiAction::SeedStarterGoals);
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

fn unassigned_section(ui: &mut egui::Ui, state: &mut UiState) {
    section_heading(ui, "UNASSIGNED TODAY");
    ui.add_space(6.0);

    let goal_choices: Vec<(priority_core::goal::GoalId, String)> =
        state.goals.iter().map(|g| (g.id, g.name.clone())).collect();

    for bucket in state.unassigned.iter().take(6) {
        egui::Frame::new()
            .fill(Palette::SURFACE)
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::symmetric(16, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&bucket.exe).color(Palette::TEXT));
                    ui.label(
                        RichText::new(format_duration(bucket.total_ms))
                            .monospace()
                            .color(Palette::MUTED),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if goal_choices.is_empty() {
                            return;
                        }
                        egui::ComboBox::from_id_salt(("assign", &bucket.exe))
                            .selected_text("Assign…")
                            .show_ui(ui, |ui| {
                                for (id, name) in &goal_choices {
                                    if ui.selectable_label(false, name).clicked() {
                                        state.pending_actions.push(UiAction::AssignExeToGoal {
                                            exe: bucket.exe.clone(),
                                            goal_id: *id,
                                        });
                                    }
                                }
                            });
                    });
                });
            });
        ui.add_space(6.0);
    }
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

fn status_label(_goal: &Goal, progress: &GoalProgress) -> String {
    match progress.state {
        GoalRuntimeState::Met => {
            if progress.streak_days > 0 {
                format!("Met · {}d streak", progress.streak_days)
            } else {
                "Met".to_owned()
            }
        }
        GoalRuntimeState::OverCap => format!("+{} over", format_duration(progress.overage_ms())),
        GoalRuntimeState::Frozen => "Frozen".to_owned(),
        GoalRuntimeState::Snoozed => "Snoozed".to_owned(),
        GoalRuntimeState::NearCap | GoalRuntimeState::Active | GoalRuntimeState::Scheduled => {
            if progress.streak_days > 0 {
                format!(
                    "{} left · {}d",
                    format_duration(progress.remaining_ms()),
                    progress.streak_days
                )
            } else {
                format!("{} left", format_duration(progress.remaining_ms()))
            }
        }
    }
}
