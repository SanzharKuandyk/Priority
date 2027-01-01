use std::f32::consts::{FRAC_PI_2, TAU};

use eframe::egui::{
    self, Align, CornerRadius, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};
use priority_core::focus::FocusMode;
use priority_core::goal::{Goal, GoalKind, GoalProgress, GoalRuntimeState};
use priority_core::report::{format_duration, format_timer};

use crate::ui::state::{FocusPreset, Tab, UiAction, UiState};
use crate::ui::theme::{
    Palette, audio_pill, card_frame, compact_card_frame, group_color, pill, primary_button,
    section_heading, status_dot,
};

const HERO_CARD_HEIGHT: f32 = 166.0;
const CARD_GAP: f32 = 14.0;

pub fn show(ui: &mut egui::Ui, state: &mut UiState) {
    egui::ScrollArea::vertical().show(ui, |ui| {
        if state.goals.is_empty() {
            onboarding_card(ui, state);
            ui.add_space(16.0);
        }

        // Two pixel-identical width & height hero cards.
        let avail_w = ui.available_width();
        let col_w = ((avail_w - CARD_GAP) * 0.5).max(260.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = CARD_GAP;
            ui.allocate_ui_with_layout(
                Vec2::new(col_w, HERO_CARD_HEIGHT),
                Layout::top_down(Align::Min),
                |ui| {
                    active_card(ui, state, col_w, HERO_CARD_HEIGHT);
                },
            );
            ui.allocate_ui_with_layout(
                Vec2::new(col_w, HERO_CARD_HEIGHT),
                Layout::top_down(Align::Min),
                |ui| {
                    focus_card(ui, state, col_w, HERO_CARD_HEIGHT);
                },
            );
        });
        ui.add_space(22.0);

        if !state.goals.is_empty() {
            let targets: Vec<Goal> = state
                .goals
                .iter()
                .filter(|g| g.kind != GoalKind::Cap)
                .cloned()
                .collect();
            if !targets.is_empty() {
                ui.horizontal(|ui| {
                    section_heading(ui, "DAILY GOALS");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new("Click any goal to start focus or log time")
                                .size(11.0)
                                .color(Palette::FAINT),
                        );
                    });
                });
                ui.add_space(6.0);
                for goal in &targets {
                    if let Some(progress) = state
                        .progress
                        .iter()
                        .find(|p| p.goal_id == goal.id)
                        .cloned()
                    {
                        goal_row(ui, state, goal, &progress);
                        ui.add_space(8.0);
                    }
                }
            }

            let caps: Vec<Goal> = state
                .goals
                .iter()
                .filter(|g| g.kind == GoalKind::Cap)
                .cloned()
                .collect();
            if !caps.is_empty() {
                ui.add_space(14.0);
                section_heading(ui, "LIMITS");
                ui.add_space(6.0);
                for goal in &caps {
                    if let Some(progress) = state
                        .progress
                        .iter()
                        .find(|p| p.goal_id == goal.id)
                        .cloned()
                    {
                        goal_row(ui, state, goal, &progress);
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

fn onboarding_card(ui: &mut egui::Ui, state: &mut UiState) {
    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        section_heading(ui, "GET STARTED WITH PRIORITY");
        ui.add_space(6.0);
        ui.label(
            RichText::new("Set your daily commitments once. Priority tracks your apps automatically in the background.")
                .size(14.0)
                .strong()
                .color(Palette::TEXT),
        );
        ui.add_space(10.0);

        for (step, text) in [
            ("1.", "Add goals below (e.g. Coding 2h, Blender 1h, Gaming <= 1h 30m)."),
            ("2.", "Use your PC normally - unmatched apps appear under Unassigned for 1-click linking."),
            ("3.", "Optionally start a Focus Timer on the right to track Focus Purity while you work."),
        ] {
            ui.horizontal(|ui| {
                ui.label(RichText::new(step).strong().color(Palette::ACCENT));
                ui.label(RichText::new(text).size(12.5).color(Palette::MUTED));
            });
        }

        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ui.add(primary_button("Add Starter Goals")).clicked() {
                state.pending_actions.push(UiAction::SeedStarterGoals);
            }
            if ui.button("Create Custom Goal").clicked() {
                state.start_new_goal();
                state.active_tab = Tab::Goals;
            }
        });
    });
}

fn active_card(ui: &mut egui::Ui, state: &mut UiState, width: f32, height: f32) {
    let inner_w = (width - 32.0).max(120.0);
    let inner_h = (height - 32.0).max(80.0);

    card_frame().show(ui, |ui| {
        ui.set_min_size(Vec2::new(inner_w, inner_h));
        ui.set_max_size(Vec2::new(inner_w, inner_h));

        if let Some(live) = state.live.clone() {
            let exe = live.active_exe.as_deref().unwrap_or("Waiting for activity");
            let title = live
                .active_title
                .as_deref()
                .filter(|t| !t.is_empty())
                .unwrap_or("Switch to another app to record activity");

            let matched_ids = state.active_goal_ids();
            let matched_goal_name = matched_ids
                .first()
                .map(|id| state.goal_name(*id).to_owned());

            ui.horizontal(|ui| {
                status_dot(ui, Palette::ACCENT, true);
                ui.label(
                    RichText::new(format!("LIVE | {:?}", live.presence).to_uppercase())
                        .size(10.5)
                        .strong()
                        .color(Palette::ACCENT),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .small_button(RichText::new("Stop").size(11.0).color(Palette::MUTED))
                        .on_hover_text("Stop background tracker cleanly")
                        .clicked()
                    {
                        state.pending_actions.push(UiAction::StopDaemon);
                    }
                    if let Some(name) = matched_goal_name.as_deref() {
                        pill(ui, name, Palette::MET);
                    } else if live.active_exe.is_some() {
                        pill(ui, "Unassigned", Palette::WARN);
                    }
                });
            });

            ui.add_space(10.0);
            ui.add(
                egui::Label::new(
                    RichText::new(exe)
                        .size(20.0)
                        .strong()
                        .color(Palette::TEXT),
                )
                .truncate(),
            );
            ui.add_space(2.0);
            ui.add(
                egui::Label::new(RichText::new(title).size(12.5).color(Palette::MUTED)).truncate(),
            );

            ui.add_space(12.0);
            ui.horizontal_wrapped(|ui| {
                if let Some(ws) = live.workspace.as_deref() {
                    pill(ui, &format!("ws {ws}"), Palette::ACCENT);
                }
                if live.is_fullscreen {
                    pill(ui, "Fullscreen", Palette::PROJECT);
                }
                if live.visible_count > 0 {
                    pill(ui, &format!("{} visible", live.visible_count), Palette::MUTED);
                }
                if !live.audio_exes.is_empty() {
                    audio_pill(ui, &live.audio_exes.join(", "), Palette::LEARN);
                }
            });
        } else {
            ui.horizontal(|ui| {
                status_dot(ui, Palette::WARN, false);
                ui.label(
                    RichText::new("TRACKER OFFLINE")
                        .size(10.5)
                        .strong()
                        .color(Palette::WARN),
                );
            });
            ui.add_space(10.0);
            ui.label(
                RichText::new("Background tracker is paused")
                    .size(17.0)
                    .strong()
                    .color(Palette::TEXT),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new("Start it once and it runs silently (~2.5 MB RAM) even after you close this window.")
                    .size(12.0)
                    .color(Palette::MUTED),
            );
            ui.add_space(12.0);
            if ui.add(primary_button("Start Tracker")).clicked() {
                state.pending_actions.push(UiAction::StartDaemon);
            }
        }
    });
}

fn focus_card(ui: &mut egui::Ui, state: &mut UiState, width: f32, height: f32) {
    let inner_w = (width - 32.0).max(120.0);
    let inner_h = (height - 32.0).max(80.0);

    card_frame().show(ui, |ui| {
        ui.set_min_size(Vec2::new(inner_w, inner_h));
        ui.set_max_size(Vec2::new(inner_w, inner_h));

        if state.goals.is_empty() {
            section_heading(ui, "FOCUS SESSION");
            ui.add_space(10.0);
            ui.label(
                RichText::new("No goals configured yet")
                    .size(16.0)
                    .strong()
                    .color(Palette::TEXT),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new("Once you add a goal, start a 25m/45m/Pomodoro/Flowtime timer here to pin your goal and measure Focus Purity.")
                    .size(12.0)
                    .color(Palette::MUTED),
            );
            return;
        }

        if let Some(session) = state.running_focus.as_ref() {
            let goal_name = state.goal_name(session.goal_id).to_owned();
            let elapsed = session.elapsed_ms(state.now_ms);
            let (timer_text, ring_frac, ring_color) = match session.mode {
                FocusMode::Countdown { target_mins } => {
                    let target_ms = i64::from(target_mins) * 60_000;
                    let rem = target_ms - elapsed;
                    let frac = (elapsed as f32 / target_ms.max(1) as f32).clamp(0.0, 1.0);
                    if rem >= 0 {
                        (format_timer(rem), frac, Palette::MET)
                    } else {
                        (format!("+{}", format_timer(-rem)), 1.0, Palette::WARN)
                    }
                }
                FocusMode::Pomodoro { work_mins, .. } => {
                    let target_ms = i64::from(work_mins) * 60_000;
                    let frac = (elapsed as f32 / target_ms.max(1) as f32).clamp(0.0, 1.0);
                    (
                        format_timer((target_ms - elapsed).max(0)),
                        frac,
                        Palette::MET,
                    )
                }
                FocusMode::Stopwatch | FocusMode::Flowtime => {
                    let cycle_ms = 60.0 * 60_000.0;
                    (
                        format_timer(elapsed),
                        ((elapsed as f32) % cycle_ms) / cycle_ms,
                        Palette::ACCENT,
                    )
                }
            };
            let purity_pct = session.purity_ratio() * 100.0;
            let purity_color = if purity_pct >= 85.0 {
                Palette::MET
            } else if purity_pct >= 60.0 {
                Palette::WARN
            } else {
                Palette::OVER
            };

            ui.horizontal(|ui| {
                progress_ring(ui, 50.0, ring_frac, ring_color);
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        status_dot(ui, Palette::MET, true);
                        ui.label(
                            RichText::new(format!("FOCUSING | {}", goal_name.to_uppercase()))
                                .size(10.5)
                                .strong()
                                .color(Palette::MET),
                        );
                        pill(ui, &format!("{purity_pct:.0}% purity"), purity_color);
                    });
                    ui.label(
                        RichText::new(timer_text)
                            .monospace()
                            .size(26.0)
                            .strong()
                            .color(Palette::TEXT),
                    );
                });
            });
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut state.focus_note)
                        .hint_text("Optional note: what are you finishing?")
                        .desired_width((inner_w - 150.0).max(110.0)),
                );
                if ui.add(primary_button("Done")).clicked() {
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

        ui.horizontal(|ui| {
            section_heading(ui, "FOCUS SESSION");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new("Pin a goal & measure purity")
                        .size(11.0)
                        .color(Palette::FAINT),
                );
            });
        });
        ui.add_space(10.0);

        let goal_choices: Vec<_> = state
            .goals
            .iter()
            .map(|g| (g.id, g.name.clone()))
            .collect();
        let selected_label = state
            .focus_goal_id
            .and_then(|id| goal_choices.iter().find(|(gid, _)| *gid == id))
            .map(|(_, name)| name.as_str())
            .unwrap_or("Pick goal");

        ui.horizontal(|ui| {
            ui.label(RichText::new("Goal").size(12.0).color(Palette::MUTED));
            egui::ComboBox::from_id_salt("focus_goal_pick")
                .selected_text(selected_label)
                .width(155.0)
                .show_ui(ui, |ui| {
                    for (id, name) in &goal_choices {
                        ui.selectable_value(&mut state.focus_goal_id, Some(*id), name);
                    }
                });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(goal_id) = state.focus_goal_id
                    && ui.add(primary_button("Start Focus")).clicked()
                {
                    state.pending_actions.push(UiAction::StartFocus {
                        goal_id,
                        mode: state.focus_preset.to_mode(),
                    });
                }
            });
        });
        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
            for preset in [
                FocusPreset::Countdown25,
                FocusPreset::Countdown45,
                FocusPreset::Pomodoro25,
                FocusPreset::Flowtime,
                FocusPreset::Stopwatch,
            ] {
                let selected = state.focus_preset == preset;
                let fill = if selected {
                    Palette::ACCENT.linear_multiply(0.22)
                } else {
                    Palette::SURFACE_ELEVATED
                };
                let text_color = if selected {
                    Palette::ACCENT
                } else {
                    Palette::MUTED
                };
                let btn = egui::Button::new(
                    RichText::new(preset.label()).size(11.5).color(text_color),
                )
                .fill(fill)
                .stroke(Stroke::new(
                    1.0,
                    if selected {
                        Palette::ACCENT.linear_multiply(0.45)
                    } else {
                        Palette::BORDER_SUBTLE
                    },
                ))
                .corner_radius(CornerRadius::same(12));
                if ui.add(btn).clicked() {
                    state.focus_preset = preset;
                }
            }
        });
    });
}

fn goal_row(ui: &mut egui::Ui, state: &mut UiState, goal: &Goal, progress: &GoalProgress) {
    let color = state_color(progress.state);
    let accent = group_color(goal.group);
    let status = status_label(progress);
    let ratio_text = format!(
        "{} / {}",
        format_duration(progress.tracked_ms),
        format_duration(progress.target_ms),
    );
    let expanded = state.expanded_goal == Some(goal.id);

    let response = egui::Frame::new()
        .fill(if expanded {
            Palette::SURFACE_ELEVATED
        } else {
            Palette::SURFACE
        })
        .stroke(Stroke::new(
            1.0,
            if expanded {
                Palette::BORDER
            } else {
                Palette::BORDER_SUBTLE
            },
        ))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                status_dot(ui, accent, true);
                ui.label(
                    RichText::new(&goal.name)
                        .size(14.5)
                        .strong()
                        .color(Palette::TEXT),
                );
                pill(ui, &format!("{:?}", goal.group), accent);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    pill(ui, &status, color);
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new(ratio_text)
                            .monospace()
                            .size(12.5)
                            .color(Palette::MUTED),
                    );
                });
            });
            ui.add_space(9.0);
            progress_bar(ui, progress.ratio(), color);

            if expanded {
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if state.running_focus.is_none() && ui.button("Focus 25m").clicked() {
                        state.pending_actions.push(UiAction::StartFocus {
                            goal_id: goal.id,
                            mode: FocusMode::Countdown { target_mins: 25 },
                        });
                    }
                    if ui.button("+15m manual").clicked() {
                        state.pending_actions.push(UiAction::LogManualMins {
                            goal_id: goal.id,
                            mins: 15,
                        });
                    }
                    if ui.button("+30m manual").clicked() {
                        state.pending_actions.push(UiAction::LogManualMins {
                            goal_id: goal.id,
                            mins: 30,
                        });
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .button(RichText::new("Edit in Goals ->").color(Palette::ACCENT))
                            .clicked()
                        {
                            state.select_goal(goal.id);
                            state.active_tab = Tab::Goals;
                        }
                    });
                });
            }
        });

    let header_rect = Rect::from_min_size(
        response.response.rect.min,
        Vec2::new(response.response.rect.width(), 38.0),
    );
    let click = ui.interact(
        header_rect,
        egui::Id::unique(("goal_row_toggle", goal.id.0)),
        Sense::click(),
    );
    if click.clicked() {
        state.expanded_goal = if expanded { None } else { Some(goal.id) };
    }
}

fn progress_bar(ui: &mut egui::Ui, ratio: f32, fill_color: egui::Color32) {
    let desired = Vec2::new(ui.available_width(), 6.0);
    let (rect, _response) = ui.allocate_exact_size(desired, Sense::hover());
    let radius = CornerRadius::same(3);

    ui.painter().rect_filled(rect, radius, Palette::TRACK);
    if ratio > 0.0 {
        let mut fill_rect = rect;
        fill_rect.set_width((rect.width() * ratio.clamp(0.0, 1.0)).max(5.0));
        ui.painter().rect_filled(fill_rect, radius, fill_color);
    }
}

fn progress_ring(ui: &mut egui::Ui, size: f32, fraction: f32, color: egui::Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let center = rect.center();
    let radius = size * 0.42;
    let stroke_w = 4.5;
    let painter = ui.painter();

    painter.circle_stroke(center, radius, Stroke::new(stroke_w, Palette::TRACK));
    let clamped = fraction.clamp(0.0, 1.0);
    if clamped > 0.01 {
        let segments = ((clamped * 48.0).ceil() as usize).max(2);
        let pts: Vec<Pos2> = (0..=segments)
            .map(|i| {
                let t = i as f32 / segments as f32;
                let angle = -FRAC_PI_2 + t * clamped * TAU;
                Pos2::new(
                    center.x + angle.cos() * radius,
                    center.y + angle.sin() * radius,
                )
            })
            .collect();
        painter.add(egui::Shape::line(pts, Stroke::new(stroke_w, color)));
    }
}

fn unassigned_section(ui: &mut egui::Ui, state: &mut UiState) {
    ui.horizontal(|ui| {
        status_dot(ui, Palette::WARN, true);
        section_heading(ui, "UNASSIGNED TODAY");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new("Link an app to a goal to auto-track it going forward")
                    .size(11.0)
                    .color(Palette::FAINT),
            );
        });
    });
    ui.add_space(6.0);

    let goal_choices: Vec<(priority_core::goal::GoalId, String)> =
        state.goals.iter().map(|g| (g.id, g.name.clone())).collect();

    for bucket in state.unassigned.iter().take(6) {
        compact_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(&bucket.exe).strong().color(Palette::TEXT));
                pill(ui, &format_duration(bucket.total_ms), Palette::MUTED);
                if !bucket.sample_title.is_empty() {
                    ui.add(
                        egui::Label::new(
                            RichText::new(&bucket.sample_title)
                                .size(12.0)
                                .color(Palette::FAINT),
                        )
                        .truncate(),
                    );
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if goal_choices.is_empty() {
                        return;
                    }
                    egui::ComboBox::from_id_salt(("assign", &bucket.exe))
                        .selected_text("Assign...")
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
        ui.add_space(5.0);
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

fn status_label(progress: &GoalProgress) -> String {
    match progress.state {
        GoalRuntimeState::Met => {
            if progress.streak_days > 0 {
                format!("Met | {}d", progress.streak_days)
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
                    "{} left | {}d",
                    format_duration(progress.remaining_ms()),
                    progress.streak_days
                )
            } else {
                format!("{} left", format_duration(progress.remaining_ms()))
            }
        }
    }
}
