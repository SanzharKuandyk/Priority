use std::f32::consts::{FRAC_PI_2, TAU};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Layout, Margin, Pos2, Rect, Response,
    RichText, Sense, Shape, Stroke, UiBuilder, Vec2,
};
use priority_core::activity::friendly_app_name;
use priority_core::report::{DailyBreakdown, format_duration};

use super::icons::AppIconCache;
use super::theme::{Palette, audio_bars_icon, series_color};

pub const CONTROL_H: f32 = 30.0;
pub const BADGE_H: f32 = 24.0;
pub const CARD_PAD: f32 = 18.0;
pub const CARD_RADIUS: u8 = 12;
pub const GRID_GAP: f32 = 14.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Subtle,
    Danger,
}

/// Renders a pixel-exact uniform-height button (`CONTROL_H = 30px`) using `StrokeKind::Inside`
/// so Primary, Secondary, Subtle, and Danger buttons always have the exact same outer height.
pub fn action_button(ui: &mut egui::Ui, label: &str, kind: ButtonKind) -> Response {
    let (base_fill, hover_fill, text_color, base_stroke, hover_stroke) = match kind {
        ButtonKind::Primary => (
            Palette::ACCENT,
            Color32::from_rgb(114, 169, 255),
            Color32::from_rgb(10, 14, 22),
            Stroke::new(1.0, Palette::ACCENT),
            Stroke::new(1.0, Color32::from_rgb(134, 184, 255)),
        ),
        ButtonKind::Secondary => (
            Palette::INPUT_BG,
            Palette::SURFACE_ELEVATED,
            Palette::TEXT,
            Stroke::new(1.0, Palette::BORDER),
            Stroke::new(1.0, Palette::ACCENT.linear_multiply(0.65)),
        ),
        ButtonKind::Subtle => (
            Color32::TRANSPARENT,
            Palette::SURFACE_ELEVATED,
            Palette::TEXT_SECONDARY,
            Stroke::new(1.0, Palette::BORDER_SUBTLE),
            Stroke::new(1.0, Palette::BORDER),
        ),
        ButtonKind::Danger => (
            Palette::OVER.linear_multiply(0.14),
            Palette::OVER.linear_multiply(0.24),
            Palette::OVER,
            Stroke::new(1.0, Palette::OVER.linear_multiply(0.45)),
            Stroke::new(1.0, Palette::OVER.linear_multiply(0.75)),
        ),
    };

    let font = FontId::proportional(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, text_color);
    let width = (galley.size().x + 26.0).max(52.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, CONTROL_H), Sense::click());

    if ui.is_rect_visible(rect) {
        let enabled = ui.is_enabled();
        let (fill, stroke) = if !enabled {
            (
                base_fill.linear_multiply(0.55),
                Stroke::new(base_stroke.width, base_stroke.color.linear_multiply(0.55)),
            )
        } else if response.is_pointer_button_down_on() {
            (hover_fill.linear_multiply(0.92), hover_stroke)
        } else if response.hovered() {
            (hover_fill, hover_stroke)
        } else {
            (base_fill, base_stroke)
        };

        ui.painter().rect(
            rect,
            CornerRadius::same(7),
            fill,
            stroke,
            egui::StrokeKind::Inside,
        );
        let text_pos = Pos2::new(
            (rect.center().x - galley.size().x * 0.5).round(),
            (rect.center().y - galley.size().y * 0.5).round(),
        );
        let fg = if enabled {
            text_color
        } else {
            text_color.linear_multiply(0.6)
        };
        ui.painter().galley(text_pos, galley, fg);
    }

    response
}

/// Crisp vector close button (`24x24`) for dismissing status notices without cramped text pills.
pub fn close_icon_button(ui: &mut egui::Ui) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        if hovered || response.is_pointer_button_down_on() {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(6), Palette::SURFACE_HOVER);
        }
        let color = if hovered {
            Palette::TEXT
        } else {
            Palette::MUTED
        };
        let c = rect.center();
        let d = 4.2;
        let stroke = Stroke::new(1.5, color);
        ui.painter().line_segment(
            [Pos2::new(c.x - d, c.y - d), Pos2::new(c.x + d, c.y + d)],
            stroke,
        );
        ui.painter().line_segment(
            [Pos2::new(c.x + d, c.y - d), Pos2::new(c.x - d, c.y + d)],
            stroke,
        );
    }
    response
}

/// Uniform compact pill toggle (`26px` height) for filters, presets, and date ranges.
pub fn pill_toggle(ui: &mut egui::Ui, label: &str, selected: bool) -> Response {
    let (base_fill, hover_fill, text_color, stroke) = if selected {
        (
            Palette::ACCENT.linear_multiply(0.20),
            Palette::ACCENT.linear_multiply(0.28),
            Palette::ACCENT,
            Stroke::new(1.0, Palette::ACCENT.linear_multiply(0.60)),
        )
    } else {
        (
            Palette::INPUT_BG,
            Palette::SURFACE_ELEVATED,
            Palette::TEXT_SECONDARY,
            Stroke::new(1.0, Palette::BORDER_SUBTLE),
        )
    };

    let font = FontId::proportional(12.0);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, text_color);
    let width = (galley.size().x + 22.0).max(36.0);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::click());

    if ui.is_rect_visible(rect) {
        let fill = if response.hovered() {
            hover_fill
        } else {
            base_fill
        };
        ui.painter().rect(
            rect,
            CornerRadius::same(13),
            fill,
            stroke,
            egui::StrokeKind::Inside,
        );
        let text_pos = Pos2::new(
            (rect.center().x - galley.size().x * 0.5).round(),
            (rect.center().y - galley.size().y * 0.5).round(),
        );
        ui.painter().galley(text_pos, galley, text_color);
    }

    response
}

/// Uniform semantic status badge (`BADGE_H = 24px`) so badges never misalign next to buttons.
pub fn badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    let font = FontId::proportional(11.5);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let width = galley.size().x + 18.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, BADGE_H), Sense::hover());

    ui.painter().rect(
        rect,
        CornerRadius::same(7),
        color.linear_multiply(0.16),
        Stroke::new(1.0, color.linear_multiply(0.38)),
        egui::StrokeKind::Inside,
    );
    ui.painter().galley(
        Pos2::new(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        color,
    );
}

/// Uniform audio badge (`BADGE_H = 24px`) with a vector 3-bar soundwave icon.
pub fn audio_badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    let font = FontId::proportional(11.5);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let width = galley.size().x + 32.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, BADGE_H), Sense::hover());

    ui.painter().rect(
        rect,
        CornerRadius::same(7),
        color.linear_multiply(0.16),
        Stroke::new(1.0, color.linear_multiply(0.38)),
        egui::StrokeKind::Inside,
    );

    let icon_rect = Rect::from_min_size(
        Pos2::new(rect.left() + 8.0, rect.center().y - 6.0),
        Vec2::new(11.0, 12.0),
    );
    let mut icon_ui = ui.new_child(UiBuilder::new().max_rect(icon_rect));
    audio_bars_icon(&mut icon_ui, color);

    ui.painter().galley(
        Pos2::new(rect.left() + 23.0, rect.center().y - galley.size().y * 0.5),
        galley,
        color,
    );
}

/// Paints a sculpted card frame directly onto an exact `Rect` (guarantees pixel-exact sizing).
pub fn paint_card_surface(ui: &egui::Ui, rect: Rect, elevated: bool) {
    let fill = if elevated {
        Palette::SURFACE_ELEVATED
    } else {
        Palette::SURFACE
    };
    let border = if elevated {
        Palette::BORDER
    } else {
        Palette::BORDER_SUBTLE
    };
    let painter = ui.painter();
    painter.rect(
        rect,
        CornerRadius::same(CARD_RADIUS),
        fill,
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    // Subtle top hairline highlight for gentle tactile depth.
    painter.line_segment(
        [
            Pos2::new(rect.left() + 12.0, rect.top() + 1.0),
            Pos2::new(rect.right() - 12.0, rect.top() + 1.0),
        ],
        Stroke::new(1.0, Palette::HIGHLIGHT_EDGE),
    );
}

/// Allocates two sculpted card `Rect`s: side-by-side with **identical width and height** when
/// `available_width >= min_pair_width`, or stacked cleanly at full width on narrow tiles.
pub fn equal_pair_rects(ui: &mut egui::Ui, height: f32, min_pair_width: f32) -> (Rect, Rect) {
    let total_w = ui.available_width();
    if total_w < min_pair_width {
        let (left_rect, _) = ui.allocate_exact_size(Vec2::new(total_w, height), Sense::hover());
        ui.add_space(GRID_GAP);
        let (right_rect, _) = ui.allocate_exact_size(Vec2::new(total_w, height), Sense::hover());
        paint_card_surface(ui, left_rect, false);
        paint_card_surface(ui, right_rect, false);
        return (left_rect, right_rect);
    }

    let (row_rect, _) = ui.allocate_exact_size(Vec2::new(total_w, height), Sense::hover());
    let col_w = ((total_w - GRID_GAP) * 0.5).max(160.0);

    let left_rect = Rect::from_min_size(row_rect.min, Vec2::new(col_w, height));
    let right_rect = Rect::from_min_size(
        Pos2::new(row_rect.left() + col_w + GRID_GAP, row_rect.top()),
        Vec2::new(col_w, height),
    );

    paint_card_surface(ui, left_rect, false);
    paint_card_surface(ui, right_rect, false);
    (left_rect, right_rect)
}

/// Renders content inside a pre-allocated sculpted card `Rect` with uniform padding and clipping.
pub fn card_in_rect(ui: &mut egui::Ui, card_rect: Rect, body: impl FnOnce(&mut egui::Ui)) {
    let inner = card_rect.shrink(CARD_PAD);
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::top_down(Align::Min)),
    );
    child.set_clip_rect(ui.clip_rect().intersect(card_rect.shrink(CARD_PAD - 2.0)));
    body(&mut child);
}

/// Renders two cards with **identical sizing**, stacking cleanly on narrow tiles.
pub fn equal_cards_2(
    ui: &mut egui::Ui,
    height: f32,
    min_pair_width: f32,
    left: impl FnOnce(&mut egui::Ui),
    right: impl FnOnce(&mut egui::Ui),
) {
    let (left_rect, right_rect) = equal_pair_rects(ui, height, min_pair_width);
    card_in_rect(ui, left_rect, left);
    card_in_rect(ui, right_rect, right);
}

/// Renders `count` equal-width, equal-height sculpted cards, wrapping into clean rows when narrow.
pub fn equal_cards_row(
    ui: &mut egui::Ui,
    count: usize,
    height: f32,
    gap: f32,
    min_card_w: f32,
    mut render: impl FnMut(&mut egui::Ui, usize),
) {
    if count == 0 {
        return;
    }
    let total_w = ui.available_width();
    let cols = (((total_w + gap) / (min_card_w + gap)).floor() as usize).clamp(1, count);
    let mut idx = 0usize;

    while idx < count {
        let row_count = (count - idx).min(cols);
        let (row_rect, _) = ui.allocate_exact_size(Vec2::new(total_w, height), Sense::hover());
        let col_w = ((total_w - gap * (row_count as f32 - 1.0)) / row_count as f32).max(90.0);

        for c in 0..row_count {
            let x = row_rect.left() + c as f32 * (col_w + gap);
            let card_rect =
                Rect::from_min_size(Pos2::new(x, row_rect.top()), Vec2::new(col_w, height));
            paint_card_surface(ui, card_rect, false);

            let inner = card_rect.shrink2(Vec2::new(16.0, 14.0));
            let mut child = ui.new_child(
                UiBuilder::new()
                    .max_rect(inner)
                    .layout(Layout::top_down(Align::Min)),
            );
            child.set_clip_rect(ui.clip_rect().intersect(inner.expand(2.0)));
            render(&mut child, idx + c);
        }

        idx += row_count;
        if idx < count {
            ui.add_space(gap);
        }
    }
}

/// Full-width dynamic-height sculpted card.
pub fn full_card(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui)) -> Response {
    egui::Frame::new()
        .fill(Palette::SURFACE)
        .stroke(Stroke::new(1.0, Palette::BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(CARD_RADIUS))
        .inner_margin(Margin::same(CARD_PAD as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            body(ui);
        })
        .response
}

/// Compact full-width row card (used for list rows, rules, and unassigned apps).
pub fn row_card(ui: &mut egui::Ui, elevated: bool, body: impl FnOnce(&mut egui::Ui)) -> Response {
    egui::Frame::new()
        .fill(if elevated {
            Palette::SURFACE_ELEVATED
        } else {
            Palette::SURFACE
        })
        .stroke(Stroke::new(
            1.0,
            if elevated {
                Palette::BORDER
            } else {
                Palette::BORDER_SUBTLE
            },
        ))
        .corner_radius(CornerRadius::same(9))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            body(ui);
        })
        .response
}

/// Draws the real Windows `.exe` icon (if cached/available) or a clean colored monogram tile.
pub fn app_icon(
    ui: &mut egui::Ui,
    icons: &mut AppIconCache,
    exe: &str,
    exe_path: Option<&str>,
    size: f32,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    if let Some(tex) = icons.get_or_load(ui.ctx(), exe, exe_path) {
        ui.painter().image(
            tex.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
        return;
    }

    let name = friendly_app_name(exe);
    let initial = name
        .chars()
        .next()
        .unwrap_or('?')
        .to_ascii_uppercase()
        .to_string();
    let hash = exe.bytes().fold(0usize, |acc, b| {
        acc.wrapping_mul(31).wrapping_add(b as usize)
    });
    let color = series_color(hash);

    ui.painter().rect(
        rect,
        CornerRadius::same((size * 0.25) as u8),
        color.linear_multiply(0.22),
        Stroke::new(1.0, color.linear_multiply(0.45)),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        initial,
        FontId::proportional((size * 0.52).max(10.0)),
        color,
    );
}

pub struct DonutSlice {
    pub label: String,
    pub ms: i64,
    pub color: Color32,
}

/// Crisp anti-aliased donut chart with centered total and aligned right-hand legend.
pub fn donut_chart(
    ui: &mut egui::Ui,
    slices: &[DonutSlice],
    center_value: &str,
    center_caption: &str,
) {
    let total_ms: i64 = slices.iter().map(|s| s.ms).sum();
    let avail = ui.available_size();
    let ring_size = (avail.y - 6.0).min(avail.x * 0.34).clamp(100.0, 144.0);

    ui.horizontal_top(|ui| {
        let (ring_rect, response) = ui.allocate_exact_size(Vec2::splat(ring_size), Sense::hover());
        let center = ring_rect.center();
        let radius = ring_size * 0.41;
        let thickness = (ring_size * 0.13).clamp(12.0, 17.0);
        let painter = ui.painter();

        if total_ms <= 0 || slices.is_empty() {
            painter.circle_stroke(center, radius, Stroke::new(thickness, Palette::TRACK));
        } else {
            let mut cursor_angle = -FRAC_PI_2;
            let gap = if slices.len() > 1 { 0.035 } else { 0.0 };
            for slice in slices {
                let frac = (slice.ms as f32 / total_ms as f32).clamp(0.0, 1.0);
                let sweep = (frac * TAU - gap).max(0.02);
                let steps = ((sweep / TAU) * 64.0).ceil().max(3.0) as usize;
                let pts: Vec<Pos2> = (0..=steps)
                    .map(|i| {
                        let a = cursor_angle + (i as f32 / steps as f32) * sweep;
                        Pos2::new(center.x + a.cos() * radius, center.y + a.sin() * radius)
                    })
                    .collect();
                painter.add(Shape::line(pts, Stroke::new(thickness, slice.color)));
                cursor_angle += frac * TAU;
            }
        }

        painter.text(
            Pos2::new(center.x, center.y - 8.0),
            Align2::CENTER_CENTER,
            center_value,
            FontId::monospace(20.0),
            Palette::TEXT,
        );
        painter.text(
            Pos2::new(center.x, center.y + 13.0),
            Align2::CENTER_CENTER,
            center_caption,
            FontId::proportional(11.0),
            Palette::MUTED,
        );

        let _ = response;
        ui.add_space(16.0);

        ui.vertical(|ui| {
            ui.set_width((ui.available_width()).max(120.0));
            ui.spacing_mut().interact_size.y = 22.0;
            ui.spacing_mut().item_spacing.y = 5.0;
            if slices.is_empty() || total_ms <= 0 {
                ui.add_space(14.0);
                ui.label(
                    RichText::new("Activity distribution appears here as you use apps.")
                        .size(12.0)
                        .color(Palette::MUTED),
                );
                return;
            }

            for slice in slices.iter().take(5) {
                let pct = (slice.ms as f64 / total_ms as f64 * 100.0).round() as u32;
                ui.horizontal(|ui| {
                    let (sw, _) = ui.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
                    ui.painter()
                        .rect_filled(sw, CornerRadius::same(2), slice.color);
                    ui.add(
                        egui::Label::new(
                            RichText::new(&slice.label).size(13.0).color(Palette::TEXT),
                        )
                        .truncate(),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{pct}%"))
                                .monospace()
                                .size(12.5)
                                .color(Palette::MUTED),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format_duration(slice.ms))
                                .monospace()
                                .size(13.5)
                                .strong()
                                .color(Palette::TEXT),
                        );
                    });
                });
            }
        });
    });
}

/// 24-hour stacked vertical bar chart (`Active` + `PassiveMedia`) with gridlines & hover tooltips.
pub fn hourly_bar_chart(ui: &mut egui::Ui, buckets: &[(i64, i64); 24], rollover_hour: u8) {
    let avail = ui.available_size();
    let chart_h = (avail.y - 4.0).clamp(112.0, 146.0);
    let chart_w = avail.x.max(200.0);

    let (rect, response) = ui.allocate_exact_size(Vec2::new(chart_w, chart_h), Sense::hover());
    let painter = ui.painter_at(rect);

    let axis_l = 32.0;
    let axis_b = 18.0;
    let plot = Rect::from_min_max(
        Pos2::new(rect.left() + axis_l, rect.top() + 6.0),
        Pos2::new(rect.right() - 4.0, rect.bottom() - axis_b),
    );

    let max_ms = buckets
        .iter()
        .map(|(a, m)| a + m)
        .max()
        .unwrap_or(0)
        .max(15 * 60_000);
    // Round ceiling cleanly to 15m / 30m / 60m.
    let ceil_ms = if max_ms <= 15 * 60_000 {
        15 * 60_000
    } else if max_ms <= 30 * 60_000 {
        30 * 60_000
    } else {
        60 * 60_000
    };

    for step in [0.0f32, 0.5, 1.0] {
        let y = plot.bottom() - step * plot.height();
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(1.0, Palette::GRID_LINE),
        );
        let mins = ((ceil_ms as f32 * step) / 60_000.0).round() as u32;
        painter.text(
            Pos2::new(plot.left() - 6.0, y),
            Align2::RIGHT_CENTER,
            format!("{mins}m"),
            FontId::monospace(9.5),
            Palette::FAINT,
        );
    }

    let slot_w = plot.width() / 24.0;
    let bar_w = (slot_w * 0.62).max(4.0);
    let pointer = response.hover_pos();
    let mut hover_tip: Option<String> = None;

    for (idx, &(active_ms, media_ms)) in buckets.iter().enumerate() {
        let x_center = plot.left() + (idx as f32 + 0.5) * slot_w;
        let x0 = x_center - bar_w * 0.5;
        let x1 = x_center + bar_w * 0.5;
        let display_hour = (u32::from(rollover_hour) + idx as u32) % 24;

        if idx % 4 == 0 {
            painter.text(
                Pos2::new(x_center, plot.bottom() + 4.0),
                Align2::CENTER_TOP,
                format!("{display_hour:02}"),
                FontId::monospace(9.5),
                Palette::MUTED,
            );
        }

        let total = active_ms + media_ms;
        if total > 0 {
            let active_h =
                ((active_ms as f32 / ceil_ms as f32) * plot.height()).clamp(0.0, plot.height());
            let media_h = ((media_ms as f32 / ceil_ms as f32) * plot.height())
                .clamp(0.0, (plot.height() - active_h).max(0.0));

            if active_h > 0.5 {
                let r = Rect::from_min_max(
                    Pos2::new(x0, plot.bottom() - active_h.max(2.0)),
                    Pos2::new(x1, plot.bottom()),
                );
                painter.rect_filled(r, CornerRadius::same(2), Palette::ACCENT);
            }
            if media_h > 0.5 {
                let r = Rect::from_min_max(
                    Pos2::new(x0, plot.bottom() - active_h - media_h.max(2.0)),
                    Pos2::new(x1, plot.bottom() - active_h),
                );
                painter.rect_filled(r, CornerRadius::same(2), Palette::LEARN);
            }
        } else {
            let stub = Rect::from_min_max(
                Pos2::new(x0, plot.bottom() - 1.5),
                Pos2::new(x1, plot.bottom()),
            );
            painter.rect_filled(stub, CornerRadius::same(1), Palette::TRACK);
        }

        let hit = Rect::from_min_max(
            Pos2::new(plot.left() + idx as f32 * slot_w, plot.top()),
            Pos2::new(plot.left() + (idx as f32 + 1.0) * slot_w, plot.bottom()),
        );
        if let Some(pos) = pointer
            && hit.contains(pos)
        {
            painter.rect_filled(
                hit,
                CornerRadius::ZERO,
                Palette::ACCENT.linear_multiply(0.08),
            );
            hover_tip = Some(format!(
                "{display_hour:02}:00 - Active: {} | Media: {}",
                format_duration(active_ms),
                format_duration(media_ms),
            ));
        }
    }

    if let Some(tip) = hover_tip {
        egui::Tooltip::always_open(
            ui.ctx().clone(),
            ui.layer_id(),
            egui::Id::unique("hourly_bar_tip"),
            egui::PopupAnchor::Pointer,
        )
        .show(|ui| {
            ui.label(RichText::new(tip).size(12.0));
        });
    }
}

/// Multi-day stacked trend bar chart (`Goals` + `Limits` + `Unassigned`) for Insights.
pub fn daily_trend_chart(ui: &mut egui::Ui, series: &[DailyBreakdown]) {
    let avail = ui.available_size();
    let chart_h = (avail.y - 4.0).clamp(130.0, 170.0);
    let chart_w = avail.x.max(200.0);

    let (rect, response) = ui.allocate_exact_size(Vec2::new(chart_w, chart_h), Sense::hover());
    let painter = ui.painter_at(rect);

    let axis_l = 36.0;
    let axis_b = 18.0;
    let plot = Rect::from_min_max(
        Pos2::new(rect.left() + axis_l, rect.top() + 8.0),
        Pos2::new(rect.right() - 4.0, rect.bottom() - axis_b),
    );

    let max_ms = series
        .iter()
        .map(DailyBreakdown::total_ms)
        .max()
        .unwrap_or(0)
        .max(60 * 60_000);
    let ceil_hours = ((max_ms as f64 / 3_600_000.0).ceil() as i64).max(1);
    let ceil_ms = ceil_hours * 3_600_000;

    for step in [0.0f32, 0.5, 1.0] {
        let y = plot.bottom() - step * plot.height();
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(1.0, Palette::GRID_LINE),
        );
        let h_val = ceil_hours as f32 * step;
        let label = if (h_val - h_val.round()).abs() < 0.05 {
            format!("{}h", h_val.round() as i64)
        } else {
            format!("{h_val:.1}h")
        };
        painter.text(
            Pos2::new(plot.left() - 6.0, y),
            Align2::RIGHT_CENTER,
            label,
            FontId::monospace(9.5),
            Palette::FAINT,
        );
    }

    let n = series.len().max(1);
    let slot_w = plot.width() / n as f32;
    let bar_w = (slot_w * 0.58).clamp(4.0, 32.0);
    let pointer = response.hover_pos();
    let mut hover_tip: Option<String> = None;

    for (idx, day) in series.iter().enumerate() {
        let x_center = plot.left() + (idx as f32 + 0.5) * slot_w;
        let x0 = x_center - bar_w * 0.5;
        let x1 = x_center + bar_w * 0.5;

        let show_label = n <= 10 || idx % 5 == 0 || idx + 1 == n;
        if show_label {
            let tag = if idx + 1 == n {
                "Today".to_owned()
            } else {
                format!("-{}d", n - 1 - idx)
            };
            painter.text(
                Pos2::new(x_center, plot.bottom() + 4.0),
                Align2::CENTER_TOP,
                tag,
                FontId::monospace(9.5),
                Palette::MUTED,
            );
        }

        let mut y_cursor = plot.bottom();
        for (ms, color) in [
            (day.target_ms, Palette::MET),
            (day.cap_ms, Palette::WARN),
            (day.unassigned_ms, Palette::FAINT),
        ] {
            if ms <= 0 {
                continue;
            }
            let h = ((ms as f32 / ceil_ms as f32) * plot.height()).max(2.0);
            let r = Rect::from_min_max(
                Pos2::new(x0, (y_cursor - h).max(plot.top())),
                Pos2::new(x1, y_cursor),
            );
            painter.rect_filled(r, CornerRadius::same(2), color);
            y_cursor = r.top();
        }

        let hit = Rect::from_min_max(
            Pos2::new(plot.left() + idx as f32 * slot_w, plot.top()),
            Pos2::new(plot.left() + (idx as f32 + 1.0) * slot_w, plot.bottom()),
        );
        if let Some(pos) = pointer
            && hit.contains(pos)
        {
            painter.rect_filled(
                hit,
                CornerRadius::ZERO,
                Palette::ACCENT.linear_multiply(0.08),
            );
            hover_tip = Some(format!(
                "Total: {} (Goals {} | Limits {} | Other {})",
                format_duration(day.total_ms()),
                format_duration(day.target_ms),
                format_duration(day.cap_ms),
                format_duration(day.unassigned_ms),
            ));
        }
    }

    if let Some(tip) = hover_tip {
        egui::Tooltip::always_open(
            ui.ctx().clone(),
            ui.layer_id(),
            egui::Id::unique("daily_trend_tip"),
            egui::PopupAnchor::Pointer,
        )
        .show(|ui| {
            ui.label(RichText::new(tip).size(12.0));
        });
    }
}
