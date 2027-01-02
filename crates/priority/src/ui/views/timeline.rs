use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Layout, Pos2, Rect, RichText, Sense,
    Stroke, Vec2,
};
use priority_core::activity::{ActivityLayer, ActivitySpan, PresenceState};
use priority_core::goal::Goal;
use priority_core::report::format_duration;
use priority_core::rule::resolve_goals;

use crate::ui::components::{
    ButtonKind, action_button, app_icon, badge, full_card, pill_toggle, row_card,
};
use crate::ui::icons::AppIconCache;
use crate::ui::state::{TimelineRange, UiState};
use crate::ui::theme::{Palette, group_color, legend_swatch, section_heading};

const MS_PER_MIN: i64 = 60_000;
const MS_PER_HOUR: i64 = 3_600_000;
const MS_PER_DAY: i64 = 86_400_000;
const PRIMARY_LANE_H: f32 = 48.0;
const SUB_LANE_H: f32 = 28.0;
const LANE_GAP: f32 = 8.0;
const LABEL_COL_W: f32 = 104.0;

pub fn show(ui: &mut egui::Ui, state: &mut UiState, icons: &mut AppIconCache) {
    let (win_start_ms, win_end_ms, zoom_mult) = compute_time_window(state);
    let compact = ui.available_width() < 860.0;

    if compact {
        ui.horizontal_wrapped(|ui| {
            section_heading(ui, "TIMELINE");
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!(
                    "{} - {}",
                    format_clock_hm(win_start_ms, state.tz_offset_secs),
                    format_clock_hm(win_end_ms, state.tz_offset_secs),
                ))
                .size(11.5)
                .monospace()
                .color(Palette::MUTED),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                range_toggles(ui, state);
            });
        });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            layer_filters(ui, state);
        });
    } else {
        ui.horizontal(|ui| {
            section_heading(ui, "TIMELINE");
            ui.add_space(6.0);
            ui.label(
                RichText::new(format!(
                    "{} - {}",
                    format_clock_hm(win_start_ms, state.tz_offset_secs),
                    format_clock_hm(win_end_ms, state.tz_offset_secs),
                ))
                .size(11.5)
                .monospace()
                .color(Palette::MUTED),
            );
            ui.add_space(10.0);
            layer_filters(ui, state);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                range_toggles(ui, state);
            });
        });
    }

    ui.add_space(12.0);
    draw_graphical_timeline(ui, state, win_start_ms, win_end_ms, zoom_mult);

    if let Some(idx) = state.timeline_selected
        && let Some(span) = state.today_spans.get(idx).cloned()
    {
        ui.add_space(10.0);
        selected_span_bar(ui, state, icons, &span);
    }

    ui.add_space(18.0);
    activity_log(ui, state, icons);
}

fn layer_filters(ui: &mut egui::Ui, state: &mut UiState) {
    for (layer, label) in [
        (None, "All"),
        (Some(ActivityLayer::Primary), "Primary"),
        (Some(ActivityLayer::Visible), "Visible"),
        (Some(ActivityLayer::Audio), "Audio"),
        (Some(ActivityLayer::State), "State"),
    ] {
        if pill_toggle(ui, label, state.timeline_filter == layer).clicked() {
            state.timeline_filter = layer;
            state.timeline_selected = None;
        }
    }
}

fn range_toggles(ui: &mut egui::Ui, state: &mut UiState) {
    for range in [
        TimelineRange::Zoom4x,
        TimelineRange::Zoom2x,
        TimelineRange::Day24h,
        TimelineRange::Fit,
    ] {
        if pill_toggle(ui, range.label(), state.timeline_range == range).clicked() {
            state.timeline_range = range;
        }
    }
}

fn compute_time_window(state: &UiState) -> (i64, i64, f32) {
    let day_start = state.day_start_ms;
    let day_end = day_start + MS_PER_DAY;

    match state.timeline_range {
        TimelineRange::Day24h => (day_start, day_end, 1.0),
        TimelineRange::Zoom2x => (day_start, day_end, 2.0),
        TimelineRange::Zoom4x => (day_start, day_end, 4.0),
        TimelineRange::Fit => {
            let mut min_start = i64::MAX;
            let mut max_end = i64::MIN;
            for span in &state.today_spans {
                if state.timeline_filter.is_none_or(|f| span.layer == f) {
                    min_start = min_start.min(span.start_ms);
                    max_end = max_end.max(span.end_ms);
                }
            }

            if min_start >= max_end {
                // No spans yet: frame an 8-hour window around current time.
                let now_clamped = state.now_ms.clamp(day_start + MS_PER_HOUR, day_end);
                let end = align_up(now_clamped + MS_PER_HOUR, MS_PER_HOUR).min(day_end);
                let start = (end - 8 * MS_PER_HOUR).max(day_start);
                return (start, end.max(start + 4 * MS_PER_HOUR), 1.0);
            }

            if state.now_ms >= min_start && state.now_ms <= day_end {
                max_end = max_end.max(state.now_ms);
            }

            let pad = 30 * MS_PER_MIN;
            let mut start = align_down((min_start - pad).max(day_start), 30 * MS_PER_MIN);
            let mut end = align_up((max_end + pad).min(day_end), 30 * MS_PER_MIN);

            // Guarantee at least a 3-hour window so short days still feel well-proportioned.
            let min_window = 3 * MS_PER_HOUR;
            if end - start < min_window {
                let extra = min_window - (end - start);
                end = (end + extra).min(day_end);
                if end - start < min_window {
                    start = (end - min_window).max(day_start);
                }
            }

            (start, end, 1.0)
        }
    }
}

fn draw_graphical_timeline(
    ui: &mut egui::Ui,
    state: &mut UiState,
    win_start_ms: i64,
    win_end_ms: i64,
    zoom_mult: f32,
) {
    let all_lanes = [
        ("Primary", ActivityLayer::Primary, PRIMARY_LANE_H),
        ("Visible", ActivityLayer::Visible, SUB_LANE_H),
        ("Audio", ActivityLayer::Audio, SUB_LANE_H),
        ("State", ActivityLayer::State, SUB_LANE_H),
    ];

    let visible_lanes: Vec<_> = all_lanes
        .into_iter()
        .filter(|(_, layer, _)| state.timeline_filter.is_none_or(|f| f == *layer))
        .collect();

    let win_ms = (win_end_ms - win_start_ms).max(MS_PER_HOUR) as f32;
    let ruler_h = 28.0;
    let lanes_h: f32 = visible_lanes.iter().map(|(_, _, h)| *h).sum::<f32>()
        + (visible_lanes.len().saturating_sub(1) as f32) * LANE_GAP;
    let total_h = ruler_h + lanes_h + 6.0;

    full_card(ui, |ui| {
        let card_inner_w = ui.available_width();
        let base_track_w = (card_inner_w - LABEL_COL_W - 6.0).max(320.0);
        let track_w = base_track_w * zoom_mult;

        let mut clicked_span: Option<usize> = None;

        egui::ScrollArea::horizontal()
            .id_salt("timeline_scroll")
            .show(ui, |ui| {
                let (rect, response) = ui.allocate_exact_size(
                    Vec2::new(LABEL_COL_W + track_w, total_h),
                    Sense::click_and_drag(),
                );
                let painter = ui.painter_at(rect);
                let track_left = rect.left() + LABEL_COL_W;
                let pointer = response.hover_pos();
                let click_pos = if response.clicked() {
                    response.interact_pointer_pos()
                } else {
                    None
                };

                // Choose clean time-axis cadence based on visible window length.
                let win_hours = (win_end_ms - win_start_ms) as f32 / MS_PER_HOUR as f32;
                let major_step_ms = if win_hours <= 4.5 {
                    30 * MS_PER_MIN
                } else if win_hours <= 12.5 {
                    MS_PER_HOUR
                } else {
                    2 * MS_PER_HOUR
                };
                let minor_step_ms = major_step_ms / 2;

                // Minor gridlines first.
                let mut t = align_up(win_start_ms, minor_step_ms);
                while t < win_end_ms {
                    if (t - win_start_ms) % major_step_ms != 0 {
                        let frac = (t - win_start_ms) as f32 / win_ms;
                        let x = track_left + frac * track_w;
                        painter.line_segment(
                            [
                                Pos2::new(x, rect.top() + ruler_h),
                                Pos2::new(x, rect.top() + ruler_h + lanes_h),
                            ],
                            Stroke::new(1.0, Palette::GRID_LINE.linear_multiply(0.55)),
                        );
                    }
                    t += minor_step_ms;
                }

                // Major gridlines + HH:MM labels.
                let mut t = align_up(win_start_ms, major_step_ms);
                while t <= win_end_ms {
                    let frac = (t - win_start_ms) as f32 / win_ms;
                    let x = track_left + frac * track_w;
                    painter.line_segment(
                        [
                            Pos2::new(x, rect.top() + ruler_h - 5.0),
                            Pos2::new(x, rect.top() + ruler_h + lanes_h),
                        ],
                        Stroke::new(1.0, Palette::GRID_LINE),
                    );
                    if x + 36.0 <= rect.right() + 2.0 {
                        painter.text(
                            Pos2::new(x + 3.0, rect.top() + 4.0),
                            Align2::LEFT_TOP,
                            format_clock_hm(t, state.tz_offset_secs),
                            FontId::monospace(10.5),
                            Palette::MUTED,
                        );
                    }
                    t += major_step_ms;
                }

                let mut hovered_span: Option<&ActivitySpan> = None;
                let mut y = rect.top() + ruler_h;

                for (label, layer, lane_h) in &visible_lanes {
                    let lane_h = *lane_h;
                    let lane_total_ms: i64 = state
                        .today_spans
                        .iter()
                        .filter(|s| s.layer == *layer)
                        .map(|s| s.duration_ms())
                        .sum();

                    // Lane header on the left: title + total duration.
                    let label_color = if *layer == ActivityLayer::Primary {
                        Palette::TEXT
                    } else {
                        Palette::TEXT_SECONDARY
                    };
                    if lane_h >= 40.0 {
                        painter.text(
                            Pos2::new(rect.left(), y + 15.0),
                            Align2::LEFT_CENTER,
                            *label,
                            FontId::proportional(13.0),
                            label_color,
                        );
                        painter.text(
                            Pos2::new(rect.left(), y + 32.0),
                            Align2::LEFT_CENTER,
                            if lane_total_ms > 0 {
                                format_duration(lane_total_ms)
                            } else {
                                "0m".to_owned()
                            },
                            FontId::monospace(11.0),
                            Palette::MUTED,
                        );
                    } else {
                        painter.text(
                            Pos2::new(rect.left(), y + lane_h * 0.5),
                            Align2::LEFT_CENTER,
                            *label,
                            FontId::proportional(12.0),
                            label_color,
                        );
                        painter.text(
                            Pos2::new(track_left - 12.0, y + lane_h * 0.5),
                            Align2::RIGHT_CENTER,
                            if lane_total_ms > 0 {
                                format_duration(lane_total_ms)
                            } else {
                                "-".to_owned()
                            },
                            FontId::monospace(10.5),
                            if lane_total_ms > 0 {
                                Palette::MUTED
                            } else {
                                Palette::FAINT
                            },
                        );
                    }

                    // Recessed lane track with crisp hairline border.
                    let lane_rect =
                        Rect::from_min_size(Pos2::new(track_left, y), Vec2::new(track_w, lane_h));
                    painter.rect(
                        lane_rect,
                        CornerRadius::same(7),
                        Palette::INPUT_BG,
                        Stroke::new(1.0, Palette::BORDER_SUBTLE),
                        egui::StrokeKind::Inside,
                    );

                    // Draw spans in this lane.
                    for (span_idx, span) in state.today_spans.iter().enumerate() {
                        if span.layer != *layer {
                            continue;
                        }
                        if span.end_ms <= win_start_ms || span.start_ms >= win_end_ms {
                            continue;
                        }

                        let s_clamped = span.start_ms.max(win_start_ms);
                        let e_clamped = span.end_ms.min(win_end_ms);
                        let x0 =
                            track_left + ((s_clamped - win_start_ms) as f32 / win_ms) * track_w;
                        let x1 = (track_left
                            + ((e_clamped - win_start_ms) as f32 / win_ms) * track_w)
                            .max(x0 + 3.0);

                        let pad_y = if lane_h >= 40.0 { 4.0 } else { 3.0 };
                        let pad_x = if x1 - x0 > 6.0 { 1.0 } else { 0.0 };
                        let bar = Rect::from_min_max(
                            Pos2::new(x0 + pad_x, y + pad_y),
                            Pos2::new((x1 - pad_x).max(x0 + 2.5), y + lane_h - pad_y),
                        );

                        let (color, goal_opt) = span_visual(span, state);
                        let is_selected = state.timeline_selected == Some(span_idx);
                        let is_hovered = pointer.is_some_and(|p| bar.contains(p));
                        if is_hovered {
                            hovered_span = Some(span);
                        }
                        if click_pos.is_some_and(|p| bar.contains(p)) {
                            clicked_span = Some(span_idx);
                        }

                        let w = bar.width();
                        if w < 10.0 {
                            painter.rect_filled(
                                bar,
                                CornerRadius::same(2),
                                color.linear_multiply(if is_hovered || is_selected {
                                    1.0
                                } else {
                                    0.85
                                }),
                            );
                        } else {
                            let fill_alpha = if is_hovered || is_selected {
                                0.38
                            } else {
                                0.26
                            };
                            let stroke = if is_selected {
                                Stroke::new(1.5, Palette::TEXT)
                            } else if is_hovered {
                                Stroke::new(1.2, color)
                            } else {
                                Stroke::new(1.0, color.linear_multiply(0.68))
                            };
                            painter.rect(
                                bar,
                                CornerRadius::same(5),
                                color.linear_multiply(fill_alpha),
                                stroke,
                                egui::StrokeKind::Inside,
                            );

                            // Crisp 3px solid color cap on the left edge.
                            let cap = Rect::from_min_max(
                                Pos2::new(bar.left() + 1.0, bar.top() + 1.0),
                                Pos2::new((bar.left() + 4.0).min(bar.right()), bar.bottom() - 1.0),
                            );
                            painter.rect_filled(cap, CornerRadius::same(2), color);

                            // Inline text labels clipped cleanly inside the bar.
                            let inner = Rect::from_min_max(
                                Pos2::new(bar.left() + 9.0, bar.top() + 2.0),
                                Pos2::new(bar.right() - 5.0, bar.bottom() - 2.0),
                            );
                            if inner.width() >= 24.0 {
                                let clipped =
                                    painter.with_clip_rect(painter.clip_rect().intersect(inner));
                                let app_label = if span.presence == PresenceState::Idle {
                                    "Idle / AFK".to_owned()
                                } else {
                                    state.display_name(&span.exe)
                                };

                                if lane_h >= 40.0 && inner.width() >= 48.0 {
                                    clipped.text(
                                        Pos2::new(inner.left(), inner.top() + 9.0),
                                        Align2::LEFT_CENTER,
                                        app_label,
                                        FontId::proportional(12.0),
                                        Palette::TEXT,
                                    );
                                    let sub = match goal_opt {
                                        Some(g) if inner.width() >= 96.0 => {
                                            format!(
                                                "{} | {}",
                                                g.name,
                                                format_duration(span.duration_ms())
                                            )
                                        }
                                        _ => format_duration(span.duration_ms()),
                                    };
                                    clipped.text(
                                        Pos2::new(inner.left(), inner.top() + 24.0),
                                        Align2::LEFT_CENTER,
                                        sub,
                                        FontId::monospace(10.0),
                                        Palette::TEXT_SECONDARY,
                                    );
                                } else if inner.width() >= 24.0 {
                                    clipped.text(
                                        Pos2::new(inner.left(), inner.center().y),
                                        Align2::LEFT_CENTER,
                                        app_label,
                                        FontId::proportional(11.0),
                                        Palette::TEXT,
                                    );
                                }
                            }
                        }
                    }

                    y += lane_h + LANE_GAP;
                }

                // Vertical NOW indicator + compact pill if inside the visible window.
                if state.now_ms >= win_start_ms && state.now_ms <= win_end_ms {
                    let now_frac = (state.now_ms - win_start_ms) as f32 / win_ms;
                    let now_x = track_left + now_frac * track_w;
                    painter.line_segment(
                        [
                            Pos2::new(now_x, rect.top() + ruler_h - 4.0),
                            Pos2::new(now_x, rect.top() + ruler_h + lanes_h),
                        ],
                        Stroke::new(1.5, Palette::OVER),
                    );

                    let pill_w = 34.0;
                    let pill_h = 16.0;
                    let pill_x = (now_x - pill_w * 0.5).clamp(track_left, rect.right() - pill_w);
                    let pill_rect = Rect::from_min_size(
                        Pos2::new(pill_x, rect.top() + 2.0),
                        Vec2::new(pill_w, pill_h),
                    );
                    painter.rect_filled(pill_rect, CornerRadius::same(4), Palette::OVER);
                    painter.text(
                        pill_rect.center(),
                        Align2::CENTER_CENTER,
                        "NOW",
                        FontId::monospace(9.5),
                        Color32::from_rgb(14, 16, 22),
                    );
                }

                if let Some(span) = hovered_span {
                    let (_, goal_opt) = span_visual(span, state);
                    let goal_line = goal_opt
                        .map(|g| format!("Goal: {}", g.name))
                        .unwrap_or_else(|| "Unassigned".to_owned());
                    let ws = span
                        .workspace
                        .as_deref()
                        .map(|w| format!(" | ws {w}"))
                        .unwrap_or_default();
                    let time_range = format!(
                        "{} - {} ({})",
                        format_clock_hm(span.start_ms, state.tz_offset_secs),
                        format_clock_hm(span.end_ms, state.tz_offset_secs),
                        format_duration(span.duration_ms()),
                    );
                    egui::Tooltip::always_open(
                        ui.ctx().clone(),
                        ui.layer_id(),
                        egui::Id::unique("timeline_hover_tip"),
                        egui::PopupAnchor::Pointer,
                    )
                    .show(|ui| {
                        ui.label(
                            RichText::new(state.display_name(&span.exe))
                                .size(13.0)
                                .strong()
                                .color(Palette::TEXT),
                        );
                        ui.label(
                            RichText::new(format!("{time_range} | {goal_line}{ws}"))
                                .size(11.5)
                                .color(Palette::TEXT_SECONDARY),
                        );
                        if let Some(title) = state.visible_title(&span.title) {
                            ui.label(RichText::new(title).size(11.5).color(Palette::MUTED));
                        }
                    });
                }
            });

        if let Some(idx) = clicked_span {
            state.timeline_selected = if state.timeline_selected == Some(idx) {
                None
            } else {
                Some(idx)
            };
        }

        ui.add_space(10.0);
        let (sep, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
        ui.painter().line_segment(
            [sep.left_center(), sep.right_center()],
            Stroke::new(1.0, Palette::BORDER_SUBTLE),
        );
        ui.add_space(8.0);
        dynamic_legend_strip(ui, state);
    });
}

fn dynamic_legend_strip(ui: &mut egui::Ui, state: &UiState) {
    ui.horizontal_wrapped(|ui| {
        for goal in &state.goals {
            legend_swatch(ui, group_color(goal.group));
            ui.label(
                RichText::new(&goal.name)
                    .size(11.5)
                    .color(Palette::TEXT_SECONDARY),
            );
            ui.add_space(10.0);
        }
        for (label, color) in [
            ("Audio", Palette::LEARN),
            ("Unassigned", Palette::MUTED.linear_multiply(0.75)),
            ("Idle", Palette::BORDER),
        ] {
            legend_swatch(ui, color);
            ui.label(
                RichText::new(label)
                    .size(11.5)
                    .color(Palette::TEXT_SECONDARY),
            );
            ui.add_space(10.0);
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new("Click any block to inspect")
                    .size(11.0)
                    .color(Palette::FAINT),
            );
        });
    });
}

fn selected_span_bar(
    ui: &mut egui::Ui,
    state: &mut UiState,
    icons: &mut AppIconCache,
    span: &ActivitySpan,
) {
    let (color, goal_opt) = span_visual(span, state);
    let goal_name = goal_opt.map(|g| g.name.clone());
    let app_label = state.display_name(&span.exe);
    let visible_title = state.visible_title(&span.title).map(str::to_owned);
    let path = state.exe_path_for(&span.exe).map(str::to_owned);
    let time_range = format!(
        "{} - {}",
        format_clock_hm(span.start_ms, state.tz_offset_secs),
        format_clock_hm(span.end_ms, state.tz_offset_secs),
    );

    row_card(ui, true, |ui| {
        ui.horizontal(|ui| {
            app_icon(ui, icons, &span.exe, path.as_deref(), 24.0);
            ui.label(
                RichText::new(&app_label)
                    .size(13.5)
                    .strong()
                    .color(Palette::TEXT),
            );
            if let Some(name) = goal_name.as_deref() {
                badge(ui, name, color);
            } else if span.layer == ActivityLayer::Primary && span.presence != PresenceState::Idle {
                badge(ui, "Unassigned", Palette::MUTED);
            }
            badge(ui, span.layer.as_str(), Palette::TEXT_SECONDARY);
            if let Some(ws) = span.workspace.as_deref() {
                badge(ui, &format!("ws {ws}"), Palette::ACCENT);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if action_button(ui, "Clear", ButtonKind::Subtle).clicked() {
                    state.timeline_selected = None;
                }
                ui.label(
                    RichText::new(format_duration(span.duration_ms()))
                        .size(13.0)
                        .strong()
                        .monospace()
                        .color(Palette::TEXT),
                );
                ui.label(
                    RichText::new(time_range)
                        .size(12.0)
                        .monospace()
                        .color(Palette::MUTED),
                );
            });
        });
        if let Some(title) = visible_title.as_deref() {
            ui.add_space(4.0);
            ui.label(
                RichText::new(title)
                    .size(12.0)
                    .color(Palette::TEXT_SECONDARY),
            );
        }
    });
}

fn activity_log(ui: &mut egui::Ui, state: &mut UiState, icons: &mut AppIconCache) {
    ui.horizontal(|ui| {
        section_heading(ui, "ACTIVITY LOG");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let count = state
                .today_spans
                .iter()
                .filter(|s| state.timeline_filter.is_none_or(|f| s.layer == f))
                .count();
            ui.label(
                RichText::new(format!("{count} spans today"))
                    .size(11.5)
                    .color(Palette::MUTED),
            );
        });
    });
    ui.add_space(8.0);

    let filtered: Vec<(usize, ActivitySpan)> = state
        .today_spans
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, s)| state.timeline_filter.is_none_or(|f| s.layer == f))
        .take(60)
        .map(|(i, s)| (i, s.clone()))
        .collect();

    if filtered.is_empty() {
        full_card(ui, |ui| {
            ui.label(
                RichText::new("No matching spans recorded today yet.")
                    .color(Palette::TEXT_SECONDARY),
            );
        });
        return;
    }

    for (idx, span) in &filtered {
        let (color, goal_opt) = span_visual(span, state);
        let path = state.exe_path_for(&span.exe).map(str::to_owned);
        let time_range = format!(
            "{} - {}",
            format_clock_hm(span.start_ms, state.tz_offset_secs),
            format_clock_hm(span.end_ms, state.tz_offset_secs),
        );
        let is_selected = state.timeline_selected == Some(*idx);

        row_card(ui, is_selected, |ui| {
            ui.horizontal(|ui| {
                app_icon(ui, icons, &span.exe, path.as_deref(), 22.0);
                ui.label(
                    RichText::new(if span.presence == PresenceState::Idle {
                        "Idle".to_owned()
                    } else {
                        state.display_name(&span.exe)
                    })
                    .strong()
                    .color(Palette::TEXT),
                );
                if let Some(goal) = goal_opt {
                    badge(ui, &goal.name, color);
                } else if span.layer == ActivityLayer::Primary
                    && span.presence != PresenceState::Idle
                {
                    badge(ui, "Unassigned", Palette::MUTED);
                }
                if span.layer != ActivityLayer::Primary {
                    let layer_color = if span.presence == PresenceState::Idle {
                        Palette::TEXT_SECONDARY
                    } else {
                        color
                    };
                    badge(ui, span.layer.as_str(), layer_color);
                }
                if span.presence == PresenceState::PassiveMedia {
                    badge(ui, "Media", Palette::LEARN);
                }
                if let Some(ws) = span.workspace.as_deref() {
                    badge(ui, &format!("ws {ws}"), Palette::MUTED);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format_duration(span.duration_ms()))
                            .size(13.5)
                            .strong()
                            .monospace()
                            .color(Palette::TEXT),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(time_range)
                            .size(12.0)
                            .monospace()
                            .color(Palette::MUTED),
                    );
                });
            });
            if let Some(title) = state.visible_title(&span.title) {
                ui.add_space(3.0);
                ui.add(
                    egui::Label::new(RichText::new(title).size(12.0).color(Palette::MUTED))
                        .truncate(),
                );
            }
        });
        ui.add_space(5.0);
    }
}

fn span_visual<'a>(span: &ActivitySpan, state: &'a UiState) -> (Color32, Option<&'a Goal>) {
    if span.presence == PresenceState::Idle {
        return (Palette::BORDER, None);
    }
    if span.layer == ActivityLayer::Audio {
        return (Palette::LEARN, None);
    }

    let resolved = resolve_goals(span, &state.rules, None);
    if let Some(first_id) = resolved.first()
        && let Some(goal) = state.goals.iter().find(|g| g.id == *first_id)
    {
        return (group_color(goal.group), Some(goal));
    }

    if span.layer == ActivityLayer::Visible {
        return (Palette::ACCENT.linear_multiply(0.65), None);
    }

    (Palette::MUTED.linear_multiply(0.75), None)
}

fn format_clock_hm(epoch_ms: i64, tz_offset_secs: i64) -> String {
    let local_secs = epoch_ms.div_euclid(1_000) + tz_offset_secs;
    let secs_in_day = local_secs.rem_euclid(86_400);
    let hours = secs_in_day / 3_600;
    let mins = (secs_in_day % 3_600) / 60;
    format!("{hours:02}:{mins:02}")
}

fn align_down(ms: i64, step: i64) -> i64 {
    ms.div_euclid(step) * step
}

fn align_up(ms: i64, step: i64) -> i64 {
    (ms + step - 1).div_euclid(step) * step
}
