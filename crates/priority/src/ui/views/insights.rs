use std::cmp::Reverse;
use std::collections::BTreeMap;

use eframe::egui::{self, Align, CornerRadius, Layout, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use priority_core::config::logical_day_index;
use priority_core::focus::FocusStatus;
use priority_core::goal::GoalKind;
use priority_core::report::{
    daily_category_series, format_duration, hourly_activity_buckets, peak_hours_grid,
};
use priority_core::rule::goal_durations_ms;

use crate::ui::components::{
    ButtonKind, GRID_GAP, action_button, app_icon, badge, daily_trend_chart, equal_cards_2,
    equal_cards_row, full_card, hourly_bar_chart, pill_toggle, row_card,
};
use crate::ui::icons::AppIconCache;
use crate::ui::state::{ReportRange, UiAction, UiState};
use crate::ui::theme::{Palette, section_heading};

const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const KPI_HEIGHT: f32 = 86.0;
const CHARTS_HEIGHT: f32 = 224.0;

pub fn show(ui: &mut egui::Ui, state: &mut UiState, icons: &mut AppIconCache) {
    ui.horizontal(|ui| {
        section_heading(ui, "INSIGHTS & REPORTS");
        ui.add_space(12.0);
        for range in [ReportRange::Today, ReportRange::Week, ReportRange::Month] {
            let selected = state.report_range == range;
            if pill_toggle(ui, range.label(), selected).clicked() && !selected {
                state.pending_actions.push(UiAction::SetReportRange(range));
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if action_button(ui, "Export Markdown", ButtonKind::Secondary).clicked() {
                state.pending_actions.push(UiAction::ExportMarkdown);
            }
            if action_button(ui, "Export CSV", ButtonKind::Secondary).clicked() {
                state.pending_actions.push(UiAction::ExportCsv);
            }
        });
    });
    ui.add_space(14.0);

    let total_ms: i64 = state.range_rollups.iter().map(|r| r.total_ms).sum();
    let active_ms: i64 = state.range_rollups.iter().map(|r| r.active_ms).sum();
    let completed_sessions: Vec<_> = state
        .recent_sessions
        .iter()
        .filter(|s| s.status == FocusStatus::Completed)
        .collect();
    let avg_purity = if completed_sessions.is_empty() {
        "-".to_owned()
    } else {
        let pct = completed_sessions
            .iter()
            .map(|s| s.purity_ratio() * 100.0)
            .sum::<f32>()
            / completed_sessions.len() as f32;
        format!("{pct:.0}%")
    };
    let best_streak = state.goal_streaks.values().copied().max().unwrap_or(0);

    let tracked_str = format_duration(total_ms);
    let active_str = format_duration(active_ms);
    let sessions_str = completed_sessions.len().to_string();
    let streak_str = if best_streak > 0 {
        format!("{best_streak}d")
    } else {
        "-".to_owned()
    };

    let kpis = [
        ("Tracked", tracked_str.as_str(), Palette::TEXT),
        ("Active", active_str.as_str(), Palette::ACCENT),
        ("Focus sessions", sessions_str.as_str(), Palette::PROJECT),
        ("Avg purity", avg_purity.as_str(), Palette::MET),
        ("Best streak", streak_str.as_str(), Palette::WARN),
    ];

    // Row 1: Equal KPI cards (5-across down to ~740px, wraps 3+2 on very narrow tiles).
    equal_cards_row(ui, kpis.len(), KPI_HEIGHT, 10.0, 130.0, |ui, idx| {
        let (label, value, color) = kpis[idx];
        ui.label(
            RichText::new(label)
                .size(11.5)
                .color(Palette::TEXT_SECONDARY),
        );
        ui.add_space(6.0);
        ui.label(
            RichText::new(value)
                .monospace()
                .size(25.0)
                .strong()
                .color(color),
        );
    });

    ui.add_space(16.0);

    // Row 2: Two equal-height comprehensive chart cards (Trend + Goal vs Actual).
    let today_idx = logical_day_index(state.now_ms, state.tz_offset_secs, state.rollover_hour);
    let days = state.report_range.days();
    let start_day = today_idx - (days - 1);
    let series = daily_category_series(
        &state.range_spans,
        &state.goals,
        &state.rules,
        start_day,
        days,
        state.tz_offset_secs,
        state.rollover_hour,
    );
    let hourly = hourly_activity_buckets(&state.today_spans, state.day_start_ms);

    equal_cards_2(
        ui,
        CHARTS_HEIGHT,
        760.0,
        |ui| {
            if state.report_range == ReportRange::Today {
                ui.horizontal(|ui| {
                    section_heading(ui, "HOURLY ACTIVITY");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new("Media").size(10.5).color(Palette::LEARN));
                        ui.label(RichText::new("Active").size(10.5).color(Palette::ACCENT));
                    });
                });
                ui.add_space(8.0);
                hourly_bar_chart(ui, &hourly, state.rollover_hour);
            } else {
                ui.horizontal(|ui| {
                    section_heading(ui, "DAILY TREND");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new("Other").size(10.5).color(Palette::FAINT));
                        ui.label(RichText::new("Limits").size(10.5).color(Palette::WARN));
                        ui.label(RichText::new("Goals").size(10.5).color(Palette::MET));
                    });
                });
                ui.add_space(8.0);
                daily_trend_chart(ui, &series);
            }
        },
        |ui| goal_vs_actual_body(ui, state),
    );

    ui.add_space(18.0);
    peak_hours_heatmap(ui, state);

    ui.add_space(18.0);
    if ui.available_width() >= 760.0 {
        let half_w = ((ui.available_width() - GRID_GAP) * 0.5).max(240.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GRID_GAP;
            ui.allocate_ui_with_layout(
                Vec2::new(half_w, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    top_apps_column(ui, state, icons);
                },
            );
            ui.allocate_ui_with_layout(
                Vec2::new(half_w, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    sessions_column(ui, state);
                },
            );
        });
    } else {
        top_apps_column(ui, state, icons);
        ui.add_space(16.0);
        sessions_column(ui, state);
    }
}

fn goal_vs_actual_body(ui: &mut egui::Ui, state: &UiState) {
    section_heading(ui, "GOAL VS ACTUAL");
    ui.add_space(10.0);

    if state.goals.is_empty() {
        ui.label(
            RichText::new("Add goals to compare your target budgets against actual tracked time.")
                .size(12.5)
                .color(Palette::TEXT_SECONDARY),
        );
        return;
    }

    let totals = goal_durations_ms(&state.range_spans, &state.rules, None);
    let days = state.report_range.days();

    for goal in state.goals.iter().take(5) {
        let actual_ms = totals.get(&goal.id).copied().unwrap_or(0);
        let target_ms = i64::from(goal.target_mins) * 60_000 * days;
        let max_ms = actual_ms.max(target_ms).max(60_000);
        let actual_frac = actual_ms as f32 / max_ms as f32;
        let target_frac = target_ms as f32 / max_ms as f32;
        let pct = (actual_ms as f64 / target_ms.max(1) as f64 * 100.0).round() as u32;
        let color = match goal.kind {
            GoalKind::Cap if actual_ms > target_ms => Palette::OVER,
            GoalKind::Cap => Palette::WARN,
            _ if actual_ms >= target_ms => Palette::MET,
            _ => Palette::ACCENT,
        };

        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(86.0, 24.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.add(
                        egui::Label::new(RichText::new(&goal.name).size(12.5).color(Palette::TEXT))
                            .truncate(),
                    );
                },
            );
            let bar_w = (ui.available_width() - 138.0).max(60.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, 10.0), Sense::hover());
            ui.painter()
                .rect_filled(rect, CornerRadius::same(3), Palette::TRACK);
            if actual_frac > 0.0 {
                let mut fill = rect;
                fill.set_width((rect.width() * actual_frac).max(4.0));
                ui.painter().rect_filled(fill, CornerRadius::same(3), color);
            }
            let tx = rect.left() + rect.width() * target_frac;
            ui.painter().line_segment(
                [
                    Pos2::new(tx, rect.top() - 2.0),
                    Pos2::new(tx, rect.bottom() + 2.0),
                ],
                Stroke::new(2.0, Palette::TEXT),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                badge(ui, &format!("{pct}%"), color);
                ui.label(
                    RichText::new(format_duration(actual_ms))
                        .monospace()
                        .size(13.5)
                        .strong()
                        .color(Palette::TEXT),
                );
            });
        });
        ui.add_space(6.0);
    }
}

fn peak_hours_heatmap(ui: &mut egui::Ui, state: &UiState) {
    let grid = peak_hours_grid(&state.range_spans, state.tz_offset_secs);
    let max_cell = grid.iter().flatten().copied().max().unwrap_or(0).max(1);

    ui.horizontal(|ui| {
        section_heading(ui, "PEAK HOURS HEATMAP");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new("More").size(10.5).color(Palette::MUTED));
            for intensity in [1.0, 0.72, 0.45, 0.22, 0.0] {
                let c = if intensity == 0.0 {
                    Palette::TRACK
                } else {
                    Palette::ACCENT.linear_multiply(intensity)
                };
                let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                ui.painter().rect_filled(r, CornerRadius::same(2), c);
            }
            ui.label(RichText::new("Less").size(10.5).color(Palette::MUTED));
        });
    });
    ui.add_space(8.0);

    full_card(ui, |ui| {
        let label_w = 36.0;
        let gap = 4.0;
        let avail = (ui.available_width() - label_w).max(240.0);
        let cell = ((avail - 23.0 * gap) / 24.0).clamp(10.0, 22.0);
        let w = label_w + 24.0 * (cell + gap);
        let h = 18.0 + 7.0 * (cell + gap);
        let (rect, response) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
        let painter = ui.painter_at(rect);

        for hr in (0..24).step_by(3) {
            let x = rect.left() + label_w + hr as f32 * (cell + gap);
            painter.text(
                Pos2::new(x, rect.top()),
                egui::Align2::LEFT_TOP,
                format!("{hr:02}"),
                egui::FontId::monospace(10.0),
                Palette::MUTED,
            );
        }

        let pointer = response.hover_pos();
        let mut hover_tip: Option<String> = None;

        for (day, row) in grid.iter().enumerate() {
            let y = rect.top() + 18.0 + day as f32 * (cell + gap);
            painter.text(
                Pos2::new(rect.left(), y + cell * 0.5),
                egui::Align2::LEFT_CENTER,
                WEEKDAYS[day],
                egui::FontId::monospace(10.5),
                Palette::TEXT_SECONDARY,
            );
            for (hr, &ms) in row.iter().enumerate() {
                let x = rect.left() + label_w + hr as f32 * (cell + gap);
                let r = Rect::from_min_size(Pos2::new(x, y), Vec2::splat(cell));
                let color = if ms == 0 {
                    Palette::TRACK
                } else {
                    let intensity = (ms as f32 / max_cell as f32).clamp(0.22, 1.0);
                    Palette::ACCENT.linear_multiply(intensity)
                };
                painter.rect_filled(r, CornerRadius::same(3), color);

                if let Some(pos) = pointer
                    && r.contains(pos)
                {
                    hover_tip = Some(format!(
                        "{} {:02}:00 | {}",
                        WEEKDAYS[day],
                        hr,
                        format_duration(ms)
                    ));
                }
            }
        }

        if let Some(tip) = hover_tip {
            egui::Tooltip::always_open(
                ui.ctx().clone(),
                ui.layer_id(),
                egui::Id::unique("heatmap_hover_tip"),
                egui::PopupAnchor::Pointer,
            )
            .show(|ui| {
                ui.label(RichText::new(tip).size(12.0));
            });
        }
    });
}

fn top_apps_column(ui: &mut egui::Ui, state: &UiState, icons: &mut AppIconCache) {
    section_heading(ui, "TOP APPS");
    ui.add_space(8.0);

    if state.range_rollups.is_empty() {
        full_card(ui, |ui| {
            ui.label(
                RichText::new("No rollups recorded in this range yet.")
                    .color(Palette::TEXT_SECONDARY),
            );
        });
        return;
    }

    let mut app_totals = BTreeMap::<String, i64>::new();
    for row in &state.range_rollups {
        *app_totals.entry(row.exe.clone()).or_insert(0) += row.total_ms;
    }
    let mut sorted: Vec<_> = app_totals.into_iter().collect();
    sorted.sort_by_key(|(_, ms)| Reverse(*ms));
    let max_ms = sorted.first().map(|(_, ms)| *ms).unwrap_or(1).max(1);

    for (exe, ms) in sorted.into_iter().take(10) {
        let frac = (ms as f32 / max_ms as f32).clamp(0.03, 1.0);
        let path = state.exe_path_for(&exe).map(str::to_owned);
        let resp = row_card(ui, false, |ui| {
            ui.horizontal(|ui| {
                app_icon(ui, icons, &exe, path.as_deref(), 22.0);
                ui.label(
                    RichText::new(state.display_name(&exe))
                        .strong()
                        .color(Palette::TEXT),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format_duration(ms))
                            .monospace()
                            .size(13.5)
                            .strong()
                            .color(Palette::TEXT),
                    );
                });
            });
        });
        let r = resp.rect;
        let fill = Rect::from_min_max(
            Pos2::new(r.left() + 2.0, r.bottom() - 3.5),
            Pos2::new(r.left() + 2.0 + (r.width() - 4.0) * frac, r.bottom() - 1.0),
        );
        ui.painter().rect_filled(
            fill,
            CornerRadius::same(2),
            Palette::ACCENT.linear_multiply(0.70),
        );
        ui.add_space(5.0);
    }
}

fn sessions_column(ui: &mut egui::Ui, state: &UiState) {
    section_heading(ui, "FOCUS SESSIONS");
    ui.add_space(8.0);

    if state.recent_sessions.is_empty() {
        full_card(ui, |ui| {
            ui.label(
                RichText::new("No focus sessions yet. Start one from the Today tab.")
                    .color(Palette::TEXT_SECONDARY),
            );
        });
        return;
    }

    for session in state.recent_sessions.iter().take(10) {
        let goal_name = state.goal_name(session.goal_id);
        let dur = session.elapsed_ms(state.now_ms);
        let purity = session.purity_ratio() * 100.0;
        let purity_color = if purity >= 85.0 {
            Palette::MET
        } else if purity >= 60.0 {
            Palette::WARN
        } else {
            Palette::OVER
        };

        row_card(ui, false, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(goal_name).strong().color(Palette::TEXT));
                badge(ui, &format!("{:?}", session.status), Palette::MUTED);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    badge(ui, &format!("{purity:.0}%"), purity_color);
                    ui.label(
                        RichText::new(format_duration(dur))
                            .monospace()
                            .size(12.0)
                            .color(Palette::TEXT_SECONDARY),
                    );
                });
            });
            if !session.note.is_empty() {
                ui.add_space(3.0);
                ui.label(
                    RichText::new(&session.note)
                        .size(12.0)
                        .color(Palette::MUTED),
                );
            }
        });
        ui.add_space(5.0);
    }
}
