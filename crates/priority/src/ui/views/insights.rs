use std::cmp::Reverse;
use std::collections::BTreeMap;

use eframe::egui::{self, Align, CornerRadius, Layout, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use priority_core::focus::FocusStatus;
use priority_core::goal::GoalKind;
use priority_core::report::{format_duration, peak_hours_grid};
use priority_core::rule::goal_durations_ms;

use crate::ui::state::{ReportRange, UiAction, UiState};
use crate::ui::theme::{Palette, card_frame, compact_card_frame, pill, section_heading};

const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const KPI_GAP: f32 = 10.0;
const KPI_HEIGHT: f32 = 82.0;

pub fn show(ui: &mut egui::Ui, state: &mut UiState) {
    ui.horizontal(|ui| {
        section_heading(ui, "INSIGHTS & REPORTS");
        ui.add_space(12.0);
        for range in [ReportRange::Today, ReportRange::Week, ReportRange::Month] {
            let selected = state.report_range == range;
            let btn =
                egui::Button::new(RichText::new(range.label()).size(11.5).color(if selected {
                    Palette::ACCENT
                } else {
                    Palette::MUTED
                }))
                .fill(if selected {
                    Palette::ACCENT.linear_multiply(0.18)
                } else {
                    Palette::SURFACE
                })
                .stroke(Stroke::new(
                    1.0,
                    if selected {
                        Palette::ACCENT.linear_multiply(0.45)
                    } else {
                        Palette::BORDER_SUBTLE
                    },
                ))
                .corner_radius(CornerRadius::same(12));
            if ui.add(btn).clicked() && !selected {
                state.pending_actions.push(UiAction::SetReportRange(range));
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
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
        "-".to_owned()
    } else {
        let pct = completed_sessions
            .iter()
            .map(|s| s.purity_ratio() * 100.0)
            .sum::<f32>()
            / completed_sessions.len() as f32;
        format!("{pct:.0}%")
    };

    egui::ScrollArea::vertical().show(ui, |ui| {
        let avail_w = ui.available_width();
        let kpi_w = ((avail_w - KPI_GAP * 4.0) / 5.0).max(110.0);
        let tracked_str = format_duration(total_ms);
        let active_str = format_duration(active_ms);
        let media_str = format_duration(media_ms);
        let sessions_str = completed_sessions.len().to_string();

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = KPI_GAP;
            for (label, value, color) in [
                ("Tracked", tracked_str.as_str(), Palette::TEXT),
                ("Active", active_str.as_str(), Palette::ACCENT),
                ("Passive media", media_str.as_str(), Palette::LEARN),
                ("Focus sessions", sessions_str.as_str(), Palette::PROJECT),
                ("Avg purity", avg_purity.as_str(), Palette::MET),
            ] {
                ui.allocate_ui_with_layout(
                    Vec2::new(kpi_w, KPI_HEIGHT),
                    Layout::top_down(Align::Min),
                    |ui| {
                        metric_card(ui, label, value, color, kpi_w, KPI_HEIGHT);
                    },
                );
            }
        });

        ui.add_space(18.0);
        goal_vs_actual_chart(ui, state);

        ui.add_space(18.0);
        peak_hours_heatmap(ui, state);

        ui.add_space(18.0);
        let half_gap = 14.0;
        let half_w = ((ui.available_width() - half_gap) * 0.5).max(240.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = half_gap;
            ui.allocate_ui_with_layout(
                Vec2::new(half_w, 0.0),
                Layout::top_down(Align::Min),
                |ui| top_apps_column(ui, state),
            );
            ui.allocate_ui_with_layout(
                Vec2::new(half_w, 0.0),
                Layout::top_down(Align::Min),
                |ui| sessions_column(ui, state),
            );
        });
    });
}

fn goal_vs_actual_chart(ui: &mut egui::Ui, state: &UiState) {
    if state.goals.is_empty() {
        return;
    }

    let totals = goal_durations_ms(&state.range_spans, &state.rules, None);
    let days = state.report_range.days();

    section_heading(ui, "GOAL VS ACTUAL");
    ui.add_space(6.0);

    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        for goal in &state.goals {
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
                ui.add_sized(
                    [130.0, 20.0],
                    egui::Label::new(RichText::new(&goal.name).color(Palette::TEXT)),
                );
                let bar_w = (ui.available_width() - 190.0).max(120.0);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, 12.0), Sense::hover());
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
                ui.add_space(6.0);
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
                pill(ui, &format!("{pct}%"), color);
            });
            ui.add_space(6.0);
        }
    });
}

fn peak_hours_heatmap(ui: &mut egui::Ui, state: &UiState) {
    let grid = peak_hours_grid(&state.range_spans, state.tz_offset_secs);
    let max_cell = grid.iter().flatten().copied().max().unwrap_or(0).max(1);

    ui.horizontal(|ui| {
        section_heading(ui, "PEAK HOURS HEATMAP");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new("More").size(10.5).color(Palette::FAINT));
            for intensity in [1.0, 0.72, 0.45, 0.22, 0.0] {
                let c = if intensity == 0.0 {
                    Palette::TRACK
                } else {
                    Palette::ACCENT.linear_multiply(intensity)
                };
                let (r, _) = ui.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
                ui.painter().rect_filled(r, CornerRadius::same(2), c);
            }
            ui.label(RichText::new("Less").size(10.5).color(Palette::FAINT));
        });
    });
    ui.add_space(6.0);

    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let label_w = 34.0;
        let gap = 3.0;
        let avail = (ui.available_width() - label_w).max(240.0);
        let cell = ((avail - 23.0 * gap) / 24.0).clamp(10.0, 22.0);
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
                Palette::FAINT,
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

fn top_apps_column(ui: &mut egui::Ui, state: &UiState) {
    section_heading(ui, "TOP APPS");
    ui.add_space(6.0);

    if state.range_rollups.is_empty() {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("No rollups recorded in this range yet.").color(Palette::MUTED));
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
        let frac = (ms as f32 / max_ms as f32).clamp(0.02, 1.0);
        let resp = compact_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(exe).color(Palette::TEXT));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format_duration(ms))
                            .monospace()
                            .color(Palette::MUTED),
                    );
                });
            });
        });
        let r = resp.response.rect;
        let fill = Rect::from_min_max(
            Pos2::new(r.left() + 1.0, r.bottom() - 3.0),
            Pos2::new(r.left() + 1.0 + (r.width() - 2.0) * frac, r.bottom() - 1.0),
        );
        ui.painter().rect_filled(
            fill,
            CornerRadius::same(2),
            Palette::ACCENT.linear_multiply(0.55),
        );
        ui.add_space(4.0);
    }
}

fn sessions_column(ui: &mut egui::Ui, state: &UiState) {
    section_heading(ui, "FOCUS SESSIONS");
    ui.add_space(6.0);

    if state.recent_sessions.is_empty() {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new("No focus sessions yet. Start one from the Today tab.")
                    .color(Palette::MUTED),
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

        compact_card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(goal_name).strong().color(Palette::TEXT));
                pill(ui, &format!("{:?}", session.status), Palette::MUTED);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    pill(ui, &format!("{purity:.0}%"), purity_color);
                    ui.label(
                        RichText::new(format_duration(dur))
                            .monospace()
                            .size(12.0)
                            .color(Palette::MUTED),
                    );
                });
            });
            if !session.note.is_empty() {
                ui.add_space(2.0);
                ui.label(
                    RichText::new(&session.note)
                        .size(12.0)
                        .color(Palette::FAINT),
                );
            }
        });
        ui.add_space(4.0);
    }
}

fn metric_card(
    ui: &mut egui::Ui,
    label: &str,
    value: &str,
    accent: egui::Color32,
    width: f32,
    height: f32,
) {
    let inner_w = (width - 32.0).max(60.0);
    let inner_h = (height - 32.0).max(32.0);

    card_frame().show(ui, |ui| {
        ui.set_min_size(Vec2::new(inner_w, inner_h));
        ui.set_max_size(Vec2::new(inner_w, inner_h));
        ui.label(RichText::new(label).size(11.5).color(Palette::MUTED));
        ui.add_space(4.0);
        ui.label(
            RichText::new(value)
                .monospace()
                .size(20.0)
                .strong()
                .color(accent),
        );
    });
}
