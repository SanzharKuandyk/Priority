use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::f32::consts::{FRAC_PI_2, TAU};

use eframe::egui::{self, Align, CornerRadius, Layout, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use priority_core::activity::{ActivityLayer, PresenceState};
use priority_core::focus::FocusMode;
use priority_core::goal::{Goal, GoalKind, GoalProgress, GoalRuntimeState};
use priority_core::report::{format_duration, format_timer, hourly_activity_buckets};

use crate::ui::components::{
    ButtonKind, DonutSlice, action_button, app_icon, audio_badge, badge, card_in_rect, donut_chart,
    equal_cards_2, equal_pair_rects, full_card, hourly_bar_chart, pill_toggle, row_card,
};
use crate::ui::icons::AppIconCache;
use crate::ui::state::{FocusPreset, Tab, UiAction, UiState};
use crate::ui::theme::{Palette, group_color, section_heading, series_color, status_dot};

const HERO_HEIGHT: f32 = 178.0;
const OVERVIEW_HEIGHT: f32 = 210.0;

pub fn show(ui: &mut egui::Ui, state: &mut UiState, icons: &mut AppIconCache) {
    // Row 1: Two mathematically identical hero cards (side-by-side wide, stacked narrow).
    let (left_hero, right_hero) = equal_pair_rects(ui, HERO_HEIGHT, 760.0);
    card_in_rect(ui, left_hero, |ui| active_card_body(ui, state, icons));
    card_in_rect(ui, right_hero, |ui| focus_card_body(ui, state));
    ui.add_space(16.0);

    // Row 2: Comprehensive Today Graphs (Distribution Donut + 24-Hour Activity Bar Chart).
    let slices = build_today_distribution(state);
    let total_today_ms: i64 = slices.iter().map(|s| s.ms).sum();
    let total_label = format_duration(total_today_ms);
    let hourly = hourly_activity_buckets(&state.today_spans, state.day_start_ms);
    let rollover_hour = state.rollover_hour;

    equal_cards_2(
        ui,
        OVERVIEW_HEIGHT,
        760.0,
        |ui| {
            ui.horizontal(|ui| {
                section_heading(
                    ui,
                    if state.goals.is_empty() {
                        "TODAY BY APP"
                    } else {
                        "TODAY BY GOAL"
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new("Real-time breakdown")
                            .size(11.0)
                            .color(Palette::FAINT),
                    );
                });
            });
            ui.add_space(10.0);
            donut_chart(ui, &slices, &total_label, "tracked");
        },
        |ui| {
            ui.horizontal(|ui| {
                section_heading(ui, "ACTIVITY BY HOUR");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new("Media").size(10.5).color(Palette::LEARN));
                    ui.label(RichText::new("Active").size(10.5).color(Palette::ACCENT));
                });
            });
            ui.add_space(8.0);
            hourly_bar_chart(ui, &hourly, rollover_hour);
        },
    );
    ui.add_space(20.0);

    // Row 3: Goals / Limits OR compact Quick-Start strip when no goals exist yet.
    if state.goals.is_empty() {
        quick_start_bar(ui, state);
    } else {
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
                        RichText::new("Click a goal for quick focus & manual time logging")
                            .size(11.5)
                            .color(Palette::FAINT),
                    );
                });
            });
            ui.add_space(8.0);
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
            ui.add_space(12.0);
            section_heading(ui, "LIMITS");
            ui.add_space(8.0);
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
        unassigned_section(ui, state, icons);
    }
}

fn active_card_body(ui: &mut egui::Ui, state: &mut UiState, icons: &mut AppIconCache) {
    if let Some(live) = state.live.clone() {
        let exe = live.active_exe.as_deref().unwrap_or("");
        let display_name = if exe.is_empty() {
            "Waiting for activity".to_owned()
        } else {
            state.display_name(exe)
        };
        let title = if state.hide_window_titles {
            "Window titles hidden (Privacy mode)"
        } else {
            live.active_title
                .as_deref()
                .filter(|t| !t.is_empty())
                .unwrap_or("Switch to an app to see live context")
        };

        let matched_ids = state.active_goal_ids();
        let matched_goal_name = matched_ids
            .first()
            .map(|id| state.goal_name(*id).to_owned());

        ui.horizontal(|ui| {
            status_dot(ui, Palette::ACCENT, true);
            ui.label(
                RichText::new(format!("LIVE | {:?}", live.presence).to_uppercase())
                    .size(11.0)
                    .strong()
                    .color(Palette::ACCENT),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if action_button(ui, "Stop", ButtonKind::Subtle)
                    .on_hover_text("Stop background tracker cleanly")
                    .clicked()
                {
                    state.pending_actions.push(UiAction::StopDaemon);
                }
                if let Some(name) = matched_goal_name.as_deref() {
                    badge(ui, name, Palette::MET);
                } else if !exe.is_empty() {
                    badge(ui, "Unassigned", Palette::WARN);
                }
            });
        });

        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if !exe.is_empty() {
                let path = state.exe_path_for(exe).map(str::to_owned);
                app_icon(ui, icons, exe, path.as_deref(), 36.0);
                ui.add_space(6.0);
            }
            ui.vertical(|ui| {
                ui.add(
                    egui::Label::new(
                        RichText::new(&display_name)
                            .size(19.0)
                            .strong()
                            .color(Palette::TEXT),
                    )
                    .truncate(),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(title)
                            .size(12.5)
                            .color(Palette::TEXT_SECONDARY),
                    )
                    .truncate(),
                );
            });
        });

        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
            if let Some(ws) = live.workspace.as_deref() {
                badge(ui, &format!("ws {ws}"), Palette::ACCENT);
            }
            if live.is_fullscreen {
                badge(ui, "Fullscreen", Palette::PROJECT);
            }
            if live.visible_count > 0 {
                badge(
                    ui,
                    &format!("{} visible", live.visible_count),
                    Palette::TEXT_SECONDARY,
                );
            }
            if !live.audio_exes.is_empty() {
                let names: Vec<String> = live
                    .audio_exes
                    .iter()
                    .map(|e| state.display_name(e))
                    .collect();
                audio_badge(ui, &names.join(", "), Palette::LEARN);
            }
        });
    } else {
        ui.horizontal(|ui| {
            status_dot(ui, Palette::WARN, false);
            ui.label(
                RichText::new("TRACKER OFFLINE")
                    .size(11.0)
                    .strong()
                    .color(Palette::WARN),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if action_button(ui, "Start Tracker", ButtonKind::Primary).clicked() {
                    state.pending_actions.push(UiAction::StartDaemon);
                }
            });
        });
        ui.add_space(14.0);
        ui.label(
            RichText::new("Background tracker is paused")
                .size(17.0)
                .strong()
                .color(Palette::TEXT),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new("Runs silently at ~2.5 MB RAM even after you close this window.")
                .size(12.5)
                .color(Palette::TEXT_SECONDARY),
        );
    }
}

fn focus_card_body(ui: &mut egui::Ui, state: &mut UiState) {
    if state.goals.is_empty() {
        ui.horizontal(|ui| {
            section_heading(ui, "FOCUS SESSION");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if action_button(ui, "Add Starter Goals", ButtonKind::Primary).clicked() {
                    state.pending_actions.push(UiAction::SeedStarterGoals);
                }
            });
        });
        ui.add_space(14.0);
        ui.label(
            RichText::new("Add a goal to enable Focus Timers")
                .size(17.0)
                .strong()
                .color(Palette::TEXT),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "Run 25m/45m/Pomodoro/Flowtime blocks pinned to a goal and measure true Focus Purity.",
            )
            .size(12.5)
            .color(Palette::TEXT_SECONDARY),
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
            progress_ring(ui, 54.0, ring_frac, ring_color);
            ui.add_space(10.0);
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    status_dot(ui, Palette::MET, true);
                    ui.label(
                        RichText::new(format!("FOCUSING | {}", goal_name.to_uppercase()))
                            .size(11.0)
                            .strong()
                            .color(Palette::MET),
                    );
                    badge(ui, &format!("{purity_pct:.0}% purity"), purity_color);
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
            let input_w = (ui.available_width() - 160.0).max(110.0);
            ui.add(
                egui::TextEdit::singleline(&mut state.focus_note)
                    .hint_text("Optional note: what are you finishing?")
                    .desired_width(input_w),
            );
            if action_button(ui, "Done", ButtonKind::Primary).clicked() {
                state.pending_actions.push(UiAction::CompleteFocus);
            }
            if action_button(ui, "Cancel", ButtonKind::Subtle).clicked() {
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
        section_heading(ui, "FOCUS SESSION");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if let Some(goal_id) = state.focus_goal_id
                && action_button(ui, "Start Focus", ButtonKind::Primary).clicked()
            {
                state.pending_actions.push(UiAction::StartFocus {
                    goal_id,
                    mode: state.focus_preset.to_mode(),
                });
            }
        });
    });

    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("Goal")
                .size(12.5)
                .color(Palette::TEXT_SECONDARY),
        );
        egui::ComboBox::from_id_salt("focus_goal_pick")
            .selected_text(selected_label)
            .width(180.0)
            .show_ui(ui, |ui| {
                for (id, name) in &goal_choices {
                    ui.selectable_value(&mut state.focus_goal_id, Some(*id), name);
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
            if pill_toggle(ui, preset.label(), state.focus_preset == preset).clicked() {
                state.focus_preset = preset;
            }
        }
    });
}

fn quick_start_bar(ui: &mut egui::Ui, state: &mut UiState) {
    let wide = ui.available_width() >= 900.0;
    full_card(ui, |ui| {
        if wide {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Set up your daily commitments")
                            .size(15.0)
                            .strong()
                            .color(Palette::TEXT),
                    );
                    ui.label(
                        RichText::new(
                            "Add goals (e.g. Coding, Blender, Gaming limit) so Priority scores your day automatically.",
                        )
                        .size(12.5)
                        .color(Palette::TEXT_SECONDARY),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if action_button(ui, "Create Custom Goal", ButtonKind::Secondary).clicked() {
                        state.start_new_goal();
                        state.active_tab = Tab::Goals;
                    }
                    if action_button(ui, "Add Starter Goals", ButtonKind::Primary).clicked() {
                        state.pending_actions.push(UiAction::SeedStarterGoals);
                    }
                });
            });
        } else {
            ui.label(
                RichText::new("Set up your daily commitments")
                    .size(15.0)
                    .strong()
                    .color(Palette::TEXT),
            );
            ui.add_space(2.0);
            ui.label(
                RichText::new(
                    "Add goals (e.g. Coding, Blender, Gaming limit) so Priority scores your day automatically.",
                )
                .size(12.5)
                .color(Palette::TEXT_SECONDARY),
            );
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                if action_button(ui, "Add Starter Goals", ButtonKind::Primary).clicked() {
                    state.pending_actions.push(UiAction::SeedStarterGoals);
                }
                if action_button(ui, "Create Custom Goal", ButtonKind::Secondary).clicked() {
                    state.start_new_goal();
                    state.active_tab = Tab::Goals;
                }
            });
        }
    });
}

fn build_today_distribution(state: &UiState) -> Vec<DonutSlice> {
    if !state.goals.is_empty() {
        let mut slices: Vec<DonutSlice> = state
            .goals
            .iter()
            .filter_map(|goal| {
                let ms = state
                    .progress
                    .iter()
                    .find(|p| p.goal_id == goal.id)
                    .map(|p| p.tracked_ms)
                    .unwrap_or(0);
                (ms > 0).then(|| DonutSlice {
                    label: goal.name.clone(),
                    ms,
                    color: group_color(goal.group),
                })
            })
            .collect();
        let unassigned_ms: i64 = state.unassigned.iter().map(|u| u.total_ms).sum();
        if unassigned_ms > 0 {
            slices.push(DonutSlice {
                label: "Unassigned".to_owned(),
                ms: unassigned_ms,
                color: Palette::FAINT,
            });
        }
        slices.sort_by_key(|s| Reverse(s.ms));
        if !slices.is_empty() {
            return slices;
        }
    }

    // Fallback (or before goals exist): group today's primary spans by friendly app name.
    let mut by_app: BTreeMap<String, i64> = BTreeMap::new();
    for span in &state.today_spans {
        if span.layer != ActivityLayer::Primary || span.presence == PresenceState::Idle {
            continue;
        }
        let dur = span.duration_ms();
        if dur > 0 {
            *by_app.entry(state.display_name(&span.exe)).or_insert(0) += dur;
        }
    }
    let mut sorted: Vec<_> = by_app.into_iter().collect();
    sorted.sort_by_key(|(_, ms)| Reverse(*ms));
    sorted
        .into_iter()
        .take(5)
        .enumerate()
        .map(|(idx, (label, ms))| DonutSlice {
            label,
            ms,
            color: series_color(idx),
        })
        .collect()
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

    let resp = row_card(ui, expanded, |ui| {
        ui.horizontal(|ui| {
            status_dot(ui, accent, true);
            ui.label(
                RichText::new(&goal.name)
                    .size(14.5)
                    .strong()
                    .color(Palette::TEXT),
            );
            badge(ui, &format!("{:?}", goal.group), accent);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                badge(ui, &status, color);
                ui.add_space(10.0);
                ui.label(
                    RichText::new(ratio_text)
                        .monospace()
                        .size(14.0)
                        .strong()
                        .color(Palette::TEXT),
                );
            });
        });
        ui.add_space(9.0);
        progress_bar(ui, progress.ratio(), color);

        if expanded {
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if state.running_focus.is_none()
                    && action_button(ui, "Focus 25m", ButtonKind::Primary).clicked()
                {
                    state.pending_actions.push(UiAction::StartFocus {
                        goal_id: goal.id,
                        mode: FocusMode::Countdown { target_mins: 25 },
                    });
                }
                if action_button(ui, "+15m manual", ButtonKind::Secondary).clicked() {
                    state.pending_actions.push(UiAction::LogManualMins {
                        goal_id: goal.id,
                        mins: 15,
                    });
                }
                if action_button(ui, "+30m manual", ButtonKind::Secondary).clicked() {
                    state.pending_actions.push(UiAction::LogManualMins {
                        goal_id: goal.id,
                        mins: 30,
                    });
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if action_button(ui, "Edit in Goals ->", ButtonKind::Subtle).clicked() {
                        state.select_goal(goal.id);
                        state.active_tab = Tab::Goals;
                    }
                });
            });
        }
    });

    let header_rect = Rect::from_min_size(resp.rect.min, Vec2::new(resp.rect.width(), 40.0));
    if ui
        .interact(
            header_rect,
            egui::Id::unique(("goal_row_toggle", goal.id.0)),
            Sense::click(),
        )
        .clicked()
    {
        state.expanded_goal = if expanded { None } else { Some(goal.id) };
    }
}

fn progress_bar(ui: &mut egui::Ui, ratio: f32, fill_color: egui::Color32) {
    let desired = Vec2::new(ui.available_width(), 6.0);
    let (rect, _) = ui.allocate_exact_size(desired, Sense::hover());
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
    let stroke_w = 5.0;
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

fn unassigned_section(ui: &mut egui::Ui, state: &mut UiState, icons: &mut AppIconCache) {
    ui.horizontal(|ui| {
        status_dot(ui, Palette::WARN, true);
        section_heading(ui, "UNASSIGNED TODAY");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new("Link an app to a goal to auto-track it going forward")
                    .size(11.5)
                    .color(Palette::FAINT),
            );
        });
    });
    ui.add_space(8.0);

    let goal_choices: Vec<(priority_core::goal::GoalId, String)> =
        state.goals.iter().map(|g| (g.id, g.name.clone())).collect();
    let buckets = state.unassigned.clone();

    for bucket in buckets.iter().take(6) {
        let path = state.exe_path_for(&bucket.exe).map(str::to_owned);
        let label = state.display_name(&bucket.exe);
        let visible_title = state.visible_title(&bucket.sample_title).map(str::to_owned);
        row_card(ui, false, |ui| {
            ui.horizontal(|ui| {
                app_icon(ui, icons, &bucket.exe, path.as_deref(), 22.0);
                ui.label(RichText::new(&label).strong().color(Palette::TEXT));
                badge(
                    ui,
                    &format_duration(bucket.total_ms),
                    Palette::TEXT_SECONDARY,
                );
                if let Some(title) = visible_title.as_deref() {
                    ui.add(
                        egui::Label::new(RichText::new(title).size(12.0).color(Palette::MUTED))
                            .truncate(),
                    );
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if action_button(ui, "Ignore", ButtonKind::Subtle)
                        .on_hover_text(
                            "Hide this app from reports and Unassigned (reversible in Settings)",
                        )
                        .clicked()
                    {
                        state
                            .pending_actions
                            .push(UiAction::IgnoreExe(bucket.exe.clone()));
                    }
                    if !goal_choices.is_empty() {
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
                    }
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
