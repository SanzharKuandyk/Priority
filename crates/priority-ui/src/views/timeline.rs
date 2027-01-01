use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Margin, Pos2, Rect, RichText, Sense, Vec2,
};
use priority_core::activity::{ActivityLayer, ActivitySpan, PresenceState};
use priority_core::goal::GoalKind;
use priority_core::report::format_duration;
use priority_core::rule::resolve_goals;

use crate::state::UiState;
use crate::theme::Palette;

const MS_PER_DAY: f32 = 86_400_000.0;
const LANE_HEIGHT: f32 = 28.0;
const LANE_GAP: f32 = 10.0;
const LABEL_COL_W: f32 = 68.0;

pub fn show(ui: &mut egui::Ui, state: &mut UiState) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("4-LANE TIMELINE")
                .size(11.0)
                .strong()
                .color(Palette::MUTED),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            for zoom in [4.0f32, 2.0, 1.0] {
                let selected = (state.timeline_zoom - zoom).abs() < 0.01;
                let fill = if selected {
                    Palette::SURFACE_HOVER
                } else {
                    Palette::SURFACE
                };
                let btn = egui::Button::new(format!("{zoom:.0}×"))
                    .fill(fill)
                    .corner_radius(CornerRadius::same(5));
                if ui.add(btn).clicked() {
                    state.timeline_zoom = zoom;
                }
            }
            ui.label(RichText::new("Zoom").size(12.0).color(Palette::MUTED));
        });
    });
    ui.add_space(10.0);

    draw_graphical_timeline(ui, state);
    ui.add_space(18.0);

    ui.label(
        RichText::new("RECENT SPANS")
            .size(11.0)
            .strong()
            .color(Palette::MUTED),
    );
    ui.add_space(8.0);

    if state.today_spans.is_empty() {
        egui::Frame::new()
            .fill(Palette::SURFACE)
            .corner_radius(CornerRadius::same(8))
            .inner_margin(Margin::same(18))
            .show(ui, |ui| {
                ui.label(
                    RichText::new("No spans recorded today yet. Run priorityd to start capturing.")
                        .color(Palette::MUTED),
                );
            });
        return;
    }

    egui::ScrollArea::vertical()
        .id_salt("recent_spans")
        .show(ui, |ui| {
            for span in state.today_spans.iter().rev().take(60) {
                let badge_color = match span.presence {
                    PresenceState::Active => Palette::ACCENT,
                    PresenceState::PassiveMedia => Palette::MET,
                    PresenceState::Idle => Palette::MUTED,
                };

                egui::Frame::new()
                    .fill(Palette::SURFACE)
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(16, 9))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(span.layer.as_str())
                                    .size(11.0)
                                    .color(Palette::MUTED),
                            );
                            ui.label(
                                RichText::new(format!("{:?}", span.presence))
                                    .size(11.0)
                                    .color(badge_color),
                            );
                            ui.label(RichText::new(&span.exe).strong().color(Palette::TEXT));
                            if let Some(ws) = span.workspace.as_deref() {
                                ui.label(
                                    RichText::new(format!("[{ws}]"))
                                        .size(11.0)
                                        .color(Palette::MUTED),
                                );
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(format_duration(span.duration_ms()))
                                            .monospace()
                                            .color(Palette::MUTED),
                                    );
                                },
                            );
                        });
                        if !span.title.is_empty() {
                            ui.label(RichText::new(&span.title).size(12.0).color(Palette::MUTED));
                        }
                    });
                ui.add_space(5.0);
            }
        });
}

fn draw_graphical_timeline(ui: &mut egui::Ui, state: &UiState) {
    let lanes = [
        ("Primary", ActivityLayer::Primary),
        ("Visible", ActivityLayer::Visible),
        ("Audio", ActivityLayer::Audio),
        ("State", ActivityLayer::State),
    ];

    let ruler_h = 22.0;
    let total_h = ruler_h + lanes.len() as f32 * (LANE_HEIGHT + LANE_GAP) + 8.0;
    let base_w = (ui.available_width() - LABEL_COL_W - 24.0).max(400.0);
    let track_w = base_w * state.timeline_zoom;

    egui::Frame::new()
        .fill(Palette::SURFACE)
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            egui::ScrollArea::horizontal()
                .id_salt("timeline_scroll")
                .show(ui, |ui| {
                    let (rect, response) = ui.allocate_exact_size(
                        Vec2::new(LABEL_COL_W + track_w, total_h),
                        Sense::hover(),
                    );
                    let painter = ui.painter_at(rect);
                    let track_left = rect.left() + LABEL_COL_W;
                    let pointer = response.hover_pos();

                    // Hour ruler across the logical working day.
                    for h in (0..=24).step_by(2) {
                        let x = track_left + (h as f32 / 24.0) * track_w;
                        let display_h = (u32::from(state.rollover_hour) + h) % 24;
                        painter.line_segment(
                            [
                                Pos2::new(x, rect.top() + ruler_h - 4.0),
                                Pos2::new(x, rect.bottom()),
                            ],
                            egui::Stroke::new(1.0, Palette::TRACK),
                        );
                        if h < 24 {
                            painter.text(
                                Pos2::new(x + 3.0, rect.top() + 2.0),
                                Align2::LEFT_TOP,
                                format!("{display_h:02}:00"),
                                FontId::monospace(10.0),
                                Palette::MUTED,
                            );
                        }
                    }

                    let mut hovered_tip: Option<String> = None;

                    for (idx, (label, layer)) in lanes.iter().enumerate() {
                        let y = rect.top() + ruler_h + idx as f32 * (LANE_HEIGHT + LANE_GAP);
                        let lane_rect = Rect::from_min_size(
                            Pos2::new(track_left, y),
                            Vec2::new(track_w, LANE_HEIGHT),
                        );
                        painter.text(
                            Pos2::new(rect.left(), y + LANE_HEIGHT * 0.5),
                            Align2::LEFT_CENTER,
                            *label,
                            FontId::proportional(12.0),
                            Palette::MUTED,
                        );
                        painter.rect_filled(lane_rect, CornerRadius::same(4), Palette::TRACK);

                        for span in state.today_spans.iter().filter(|s| s.layer == *layer) {
                            let start_frac = ((span.start_ms - state.day_start_ms) as f32
                                / MS_PER_DAY)
                                .clamp(0.0, 1.0);
                            let end_frac = ((span.end_ms - state.day_start_ms) as f32 / MS_PER_DAY)
                                .clamp(0.0, 1.0);
                            let x0 = track_left + start_frac * track_w;
                            let x1 = (track_left + end_frac * track_w).max(x0 + 2.0);
                            let bar = Rect::from_min_max(
                                Pos2::new(x0, y + 3.0),
                                Pos2::new(x1, y + LANE_HEIGHT - 3.0),
                            );
                            let color = span_color(span, state);
                            painter.rect_filled(bar, CornerRadius::same(3), color);

                            if let Some(pos) = pointer
                                && bar.contains(pos)
                            {
                                let ws = span
                                    .workspace
                                    .as_deref()
                                    .map(|w| format!(" · ws:{w}"))
                                    .unwrap_or_default();
                                hovered_tip = Some(format!(
                                    "{} ({}){}\n{}",
                                    span.exe,
                                    format_duration(span.duration_ms()),
                                    ws,
                                    span.title,
                                ));
                            }
                        }
                    }

                    if let Some(tip) = hovered_tip {
                        egui::Tooltip::always_open(
                            ui.ctx().clone(),
                            ui.layer_id(),
                            egui::Id::unique("timeline_hover_tip"),
                            egui::PopupAnchor::Pointer,
                        )
                        .show(|ui| {
                            ui.label(RichText::new(tip).size(12.0));
                        });
                    }
                });
        });
}

fn span_color(span: &ActivitySpan, state: &UiState) -> Color32 {
    if span.presence == PresenceState::Idle {
        return Palette::BORDER;
    }
    if span.layer == ActivityLayer::Audio {
        return Palette::MET.linear_multiply(0.8);
    }
    if span.layer == ActivityLayer::Visible {
        return Palette::ACCENT.linear_multiply(0.45);
    }

    let resolved = resolve_goals(span, &state.rules, None);
    if let Some(first_id) = resolved.first()
        && let Some(goal) = state.goals.iter().find(|g| g.id == *first_id)
    {
        return match goal.kind {
            GoalKind::Cap => Palette::WARN,
            _ => Palette::ACCENT,
        };
    }

    Palette::MUTED.linear_multiply(0.55)
}
