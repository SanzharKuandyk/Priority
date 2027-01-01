use eframe::egui::{self, CornerRadius, Margin, Pos2, Rect, RichText, Sense, Vec2};
use priority_core::focus::FocusStatus;
use priority_core::goal::GoalKind;
use priority_core::report::{format_duration, peak_hours_grid};
use priority_core::rule::goal_durations_ms;

use crate::state::{ReportRange, UiAction, UiState};
use crate::theme::Palette;

const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

pub fn show(ui: &mut egui::Ui, state: &mut UiState) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("INSIGHTS & REPORTS")
                .size(11.0)
                .strong()
                .color(Palette::MUTED),
        );
        ui.add_space(12.0);
        for range in [ReportRange::Today, ReportRange::Week, ReportRange::Month] {
            let selected = state.report_range == range;
            let fill = if selected {
                Palette::SURFACE_HOVER
            } else {
                Palette::SURFACE
            };
            let btn = egui::Button::new(range.label())
                .fill(fill)
                .corner_radius(CornerRadius::same(5));
            if ui.add(btn).clicked() && !selected {
                state.pending_actions.push(UiAction::SetReportRange(range));
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("Export Markdown").clicked() {
                state.pending_actions.push(UiAction::ExportMarkdown);
            }
            if ui.button("Export CSV").clicked() {
                state.pending_actions.push(UiAction::ExportCsv);
            }
        });
    });
    ui.add_space(12.0);

    let total_ms: i64 = state.range_rollups.iter().map(|r| r.total_ms).sum();
    let active_ms: i64 = state.range_rollups.iter().map(|r| r.active_ms).sum();
    let media_ms: i64 = state.range_rollups.iter().map(|r| r.passive_media_ms).sum();
    let completed_sessions: Vec<_> = state
        .recent_sessions
        .iter()
        .filter(|s| s.status == FocusStatus::Completed)
        .collect();
    let avg_purity = if completed_sessions.is_empty() {
        "—".to_owned()
    } else {
        let pct = completed_sessions
            .iter()
            .map(|s| s.purity_ratio() * 100.0)
            .sum::<f32>()
            / completed_sessions.len() as f32;
        format!("{pct:.0}%")
    };

    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.horizontal(|ui| {
            metric_card(ui, "Tracked", &format_duration(total_ms));
            metric_card(ui, "Active", &format_duration(active_ms));
            metric_card(ui, "Passive media", &format_duration(media_ms));
            metric_card(ui, "Focus sessions", &completed_sessions.len().to_string());
            metric_card(ui, "Avg purity", &avg_purity);
        });

        ui.add_space(18.0);
        goal_vs_actual_chart(ui, state);

        ui.add_space(18.0);
        peak_hours_heatmap(ui, state);

        ui.add_space(18.0);
        ui.label(
            RichText::new("TOP APPS (SQLITE ROLLUPS)")
                .size(11.0)
                .strong()
                .color(Palette::MUTED),
        );
        ui.add_space(6.0);

        if state.range_rollups.is_empty() {
            egui::Frame::new()
                .fill(Palette::SURFACE)
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(16))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("No rollups recorded in this range yet.")
                            .color(Palette::MUTED),
                    );
                });
        } else {
            let mut app_totals = std::collections::BTreeMap::<String, i64>::new();
            for row in &state.range_rollups {
                *app_totals.entry(row.exe.clone()).or_insert(0) += row.total_ms;
            }
            let mut sorted: Vec<_> = app_totals.into_iter().collect();
            sorted.sort_by_key(|(_, ms)| std::cmp::Reverse(*ms));

            for (exe, ms) in sorted.into_iter().take(12) {
                egui::Frame::new()
                    .fill(Palette::SURFACE)
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(16, 9))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(exe).color(Palette::TEXT));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(format_duration(ms))
                                            .monospace()
                                            .color(Palette::MUTED),
                                    );
                                },
                            );
                        });
                    });
                ui.add_space(5.0);
            }
        }

        if !state.recent_sessions.is_empty() {
            ui.add_space(18.0);
            ui.label(
                RichText::new("FOCUS SESSIONS")
                    .size(11.0)
                    .strong()
                    .color(Palette::MUTED),
            );
            ui.add_space(6.0);
            for session in state.recent_sessions.iter().take(10) {
                let goal_name = state.goal_name(session.goal_id);
                let dur = session.elapsed_ms(state.now_ms);
                egui::Frame::new()
                    .fill(Palette::SURFACE)
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(16, 10))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(goal_name).strong().color(Palette::TEXT));
                            ui.label(
                                RichText::new(format!("{:?}", session.status))
                                    .size(11.0)
                                    .color(Palette::MUTED),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{}  ·  {:.0}% purity",
                                            format_duration(dur),
                                            session.purity_ratio() * 100.0
                                        ))
                                        .monospace()
                                        .size(12.0)
                                        .color(Palette::ACCENT),
                                    );
                                },
                            );
                        });
                        if !session.note.is_empty() {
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
    });
}

fn goal_vs_actual_chart(ui: &mut egui::Ui, state: &UiState) {
    if state.goals.is_empty() {
        return;
    }

    let totals = goal_durations_ms(&state.range_spans, &state.rules, None);
    let days = state.report_range.days();

    ui.label(
        RichText::new("GOAL VS ACTUAL")
            .size(11.0)
            .strong()
            .color(Palette::MUTED),
    );
    ui.add_space(6.0);

    egui::Frame::new()
        .fill(Palette::SURFACE)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            for goal in &state.goals {
                let actual_ms = totals.get(&goal.id).copied().unwrap_or(0);
                let target_ms = i64::from(goal.target_mins) * 60_000 * days;
                let max_ms = actual_ms.max(target_ms).max(60_000);
                let actual_frac = actual_ms as f32 / max_ms as f32;
                let target_frac = target_ms as f32 / max_ms as f32;
                let color = match goal.kind {
                    GoalKind::Cap if actual_ms > target_ms => Palette::OVER,
                    GoalKind::Cap => Palette::WARN,
                    _ if actual_ms >= target_ms => Palette::MET,
                    _ => Palette::ACCENT,
                };

                ui.horizontal(|ui| {
                    ui.add_sized(
                        [120.0, 20.0],
                        egui::Label::new(RichText::new(&goal.name).color(Palette::TEXT)),
                    );
                    let bar_w = (ui.available_width() - 140.0).max(120.0);
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, 12.0), Sense::hover());
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(3), Palette::TRACK);
                    if actual_frac > 0.0 {
                        let mut fill = rect;
                        fill.set_width((rect.width() * actual_frac).max(3.0));
                        ui.painter().rect_filled(fill, CornerRadius::same(3), color);
                    }
                    let tx = rect.left() + rect.width() * target_frac;
                    ui.painter().line_segment(
                        [
                            Pos2::new(tx, rect.top() - 2.0),
                            Pos2::new(tx, rect.bottom() + 2.0),
                        ],
                        egui::Stroke::new(2.0, Palette::TEXT),
                    );
                    ui.label(
                        RichText::new(format!(
                            "{} / {}",
                            format_duration(actual_ms),
                            format_duration(target_ms)
                        ))
                        .monospace()
                        .size(11.5)
                        .color(Palette::MUTED),
                    );
                });
                ui.add_space(6.0);
            }
        });
}

fn peak_hours_heatmap(ui: &mut egui::Ui, state: &UiState) {
    let grid = peak_hours_grid(&state.range_spans, state.tz_offset_secs);
    let max_cell = grid.iter().flatten().copied().max().unwrap_or(0).max(1);

    ui.label(
        RichText::new("PEAK HOURS HEATMAP")
            .size(11.0)
            .strong()
            .color(Palette::MUTED),
    );
    ui.add_space(6.0);

    egui::Frame::new()
        .fill(Palette::SURFACE)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            let cell = 14.0;
            let gap = 3.0;
            let label_w = 34.0;
            let w = label_w + 24.0 * (cell + gap);
            let h = 16.0 + 7.0 * (cell + gap);
            let (rect, response) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
            let painter = ui.painter_at(rect);

            for hr in (0..24).step_by(3) {
                let x = rect.left() + label_w + hr as f32 * (cell + gap);
                painter.text(
                    Pos2::new(x, rect.top()),
                    egui::Align2::LEFT_TOP,
                    format!("{hr:02}"),
                    egui::FontId::monospace(9.5),
                    Palette::MUTED,
                );
            }

            let pointer = response.hover_pos();
            let mut hover_tip: Option<String> = None;

            for (day, row) in grid.iter().enumerate() {
                let y = rect.top() + 16.0 + day as f32 * (cell + gap);
                painter.text(
                    Pos2::new(rect.left(), y + cell * 0.5),
                    egui::Align2::LEFT_CENTER,
                    WEEKDAYS[day],
                    egui::FontId::monospace(10.0),
                    Palette::MUTED,
                );
                for (hr, &ms) in row.iter().enumerate() {
                    let x = rect.left() + label_w + hr as f32 * (cell + gap);
                    let r = Rect::from_min_size(Pos2::new(x, y), Vec2::splat(cell));
                    let color = if ms == 0 {
                        Palette::TRACK
                    } else {
                        let intensity = (ms as f32 / max_cell as f32).clamp(0.18, 1.0);
                        Palette::ACCENT.linear_multiply(intensity)
                    };
                    painter.rect_filled(r, CornerRadius::same(2), color);

                    if let Some(pos) = pointer
                        && r.contains(pos)
                    {
                        hover_tip = Some(format!(
                            "{} {:02}:00 · {}",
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

fn metric_card(ui: &mut egui::Ui, label: &str, value: &str) {
    egui::Frame::new()
        .fill(Palette::SURFACE)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.label(RichText::new(label).size(11.5).color(Palette::MUTED));
            ui.add_space(3.0);
            ui.label(
                RichText::new(value)
                    .monospace()
                    .size(18.0)
                    .strong()
                    .color(Palette::TEXT),
            );
        });
}
