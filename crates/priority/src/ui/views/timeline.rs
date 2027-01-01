use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2,
};
use priority_core::activity::{ActivityLayer, ActivitySpan, PresenceState};
use priority_core::goal::GoalKind;
use priority_core::report::format_duration;
use priority_core::rule::resolve_goals;

use crate::ui::state::UiState;
use crate::ui::theme::{
    Palette, card_frame, compact_card_frame, legend_swatch, pill, section_heading,
};

const MS_PER_DAY: f32 = 86_400_000.0;
const LANE_HEIGHT: f32 = 30.0;
const LANE_GAP: f32 = 10.0;
const LABEL_COL_W: f32 = 70.0;

pub fn show(ui: &mut egui::Ui, state: &mut UiState) {
    ui.horizontal(|ui| {
        section_heading(ui, "4-LANE TIMELINE");
        ui.add_space(12.0);
        for (layer, label) in [
            (None, "All"),
            (Some(ActivityLayer::Primary), "Primary"),
            (Some(ActivityLayer::Visible), "Visible"),
            (Some(ActivityLayer::Audio), "Audio"),
            (Some(ActivityLayer::State), "State"),
        ] {
            let selected = state.timeline_filter == layer;
            let btn = egui::Button::new(RichText::new(label).size(11.5).color(if selected {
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
            if ui.add(btn).clicked() {
                state.timeline_filter = layer;
            }
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            for zoom in [4.0f32, 2.0, 1.0] {
                let selected = (state.timeline_zoom - zoom).abs() < 0.01;
                let btn = egui::Button::new(
                    RichText::new(format!("{zoom:.0}x"))
                        .monospace()
                        .size(11.5)
                        .color(if selected {
                            Palette::TEXT
                        } else {
                            Palette::MUTED
                        }),
                )
                .fill(if selected {
                    Palette::SURFACE_HOVER
                } else {
                    Palette::SURFACE
                })
                .corner_radius(CornerRadius::same(6));
                if ui.add(btn).clicked() {
                    state.timeline_zoom = zoom;
                }
            }
            ui.label(RichText::new("Zoom").size(11.5).color(Palette::FAINT));
        });
    });
    ui.add_space(10.0);

    draw_graphical_timeline(ui, state);
    ui.add_space(8.0);
    legend_strip(ui);
    ui.add_space(16.0);

    section_heading(ui, "RECENT SPANS");
    ui.add_space(6.0);

    let filtered: Vec<&ActivitySpan> = state
        .today_spans
        .iter()
        .rev()
        .filter(|s| state.timeline_filter.is_none_or(|f| s.layer == f))
        .take(60)
        .collect();

    if filtered.is_empty() {
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("No matching spans recorded today yet.").color(Palette::MUTED));
        });
        return;
    }

    egui::ScrollArea::vertical()
        .id_salt("recent_spans")
        .show(ui, |ui| {
            for span in filtered {
                let badge_color = match span.presence {
                    PresenceState::Active => Palette::ACCENT,
                    PresenceState::PassiveMedia => Palette::LEARN,
                    PresenceState::Idle => Palette::FAINT,
                };

                compact_card_frame().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        pill(ui, span.layer.as_str(), Palette::MUTED);
                        pill(ui, &format!("{:?}", span.presence), badge_color);
                        ui.label(RichText::new(&span.exe).strong().color(Palette::TEXT));
                        if let Some(ws) = span.workspace.as_deref() {
                            pill(ui, &format!("ws {ws}"), Palette::FAINT);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format_duration(span.duration_ms()))
                                    .monospace()
                                    .color(Palette::MUTED),
                            );
                        });
                    });
                    if !span.title.is_empty() {
                        ui.add_space(2.0);
                        ui.label(RichText::new(&span.title).size(12.0).color(Palette::FAINT));
                    }
                });
                ui.add_space(4.0);
            }
        });
}

fn legend_strip(ui: &mut egui::Ui) {
    ui.horizontal_wrapped(|ui| {
        for (label, color) in [
            ("Goal", Palette::ACCENT),
            ("Limit / Cap", Palette::WARN),
            ("Visible sibling", Palette::ACCENT.linear_multiply(0.45)),
            ("Audio", Palette::LEARN),
            ("Idle", Palette::BORDER),
            ("Unassigned", Palette::MUTED.linear_multiply(0.55)),
        ] {
            legend_swatch(ui, color);
            ui.label(RichText::new(label).size(11.0).color(Palette::FAINT));
            ui.add_space(8.0);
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
    let base_w = (ui.available_width() - LABEL_COL_W - 36.0).max(400.0);
    let track_w = base_w * state.timeline_zoom;

    card_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        egui::ScrollArea::horizontal()
            .id_salt("timeline_scroll")
            .show(ui, |ui| {
                let (rect, response) = ui
                    .allocate_exact_size(Vec2::new(LABEL_COL_W + track_w, total_h), Sense::hover());
                let painter = ui.painter_at(rect);
                let track_left = rect.left() + LABEL_COL_W;
                let pointer = response.hover_pos();

                for h in (0..=24).step_by(2) {
                    let x = track_left + (h as f32 / 24.0) * track_w;
                    let display_h = (u32::from(state.rollover_hour) + h) % 24;
                    painter.line_segment(
                        [
                            Pos2::new(x, rect.top() + ruler_h - 4.0),
                            Pos2::new(x, rect.bottom()),
                        ],
                        Stroke::new(1.0, Palette::BORDER_SUBTLE),
                    );
                    if h < 24 {
                        painter.text(
                            Pos2::new(x + 3.0, rect.top() + 2.0),
                            Align2::LEFT_TOP,
                            format!("{display_h:02}:00"),
                            FontId::monospace(10.0),
                            Palette::FAINT,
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
                    painter.rect_filled(lane_rect, CornerRadius::same(5), Palette::TRACK);

                    for span in state.today_spans.iter().filter(|s| s.layer == *layer) {
                        let start_frac = ((span.start_ms - state.day_start_ms) as f32 / MS_PER_DAY)
                            .clamp(0.0, 1.0);
                        let end_frac = ((span.end_ms - state.day_start_ms) as f32 / MS_PER_DAY)
                            .clamp(0.0, 1.0);
                        let x0 = track_left + start_frac * track_w;
                        let x1 = (track_left + end_frac * track_w).max(x0 + 2.5);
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
                                .map(|w| format!(" | ws {w}"))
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

                // Vertical NOW indicator across all four lanes.
                let now_frac =
                    ((state.now_ms - state.day_start_ms) as f32 / MS_PER_DAY).clamp(0.0, 1.0);
                let now_x = track_left + now_frac * track_w;
                painter.line_segment(
                    [
                        Pos2::new(now_x, rect.top() + ruler_h - 6.0),
                        Pos2::new(now_x, rect.bottom()),
                    ],
                    Stroke::new(1.5, Palette::OVER.linear_multiply(0.8)),
                );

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
        return Palette::LEARN.linear_multiply(0.85);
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
