use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Margin, Pos2, Rect,
    RichText, Sense, Stroke, Vec2, Visuals,
};
use priority_core::goal::GoalGroup;

/// High-contrast dark palette: deep canvas, crisp lifted cards, legible silver/white text,
/// vivid semantic accents.
pub struct Palette;

impl Palette {
    pub const BG: Color32 = Color32::from_rgb(11, 13, 18);
    pub const INPUT_BG: Color32 = Color32::from_rgb(15, 18, 25);
    pub const SURFACE: Color32 = Color32::from_rgb(22, 26, 34);
    pub const SURFACE_ELEVATED: Color32 = Color32::from_rgb(28, 33, 44);
    pub const SURFACE_HOVER: Color32 = Color32::from_rgb(36, 43, 57);
    pub const BORDER: Color32 = Color32::from_rgb(48, 57, 75);
    pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(36, 43, 58);
    pub const HIGHLIGHT_EDGE: Color32 = Color32::from_rgba_premultiplied(16, 18, 22, 22);

    pub const TEXT: Color32 = Color32::from_rgb(245, 247, 250);
    pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(184, 194, 214);
    pub const MUTED: Color32 = Color32::from_rgb(142, 153, 176);
    pub const FAINT: Color32 = Color32::from_rgb(110, 120, 142);

    pub const ACCENT: Color32 = Color32::from_rgb(94, 155, 255);
    pub const LEARN: Color32 = Color32::from_rgb(54, 201, 217);
    pub const PROJECT: Color32 = Color32::from_rgb(168, 123, 255);
    pub const MET: Color32 = Color32::from_rgb(63, 208, 127);
    pub const WARN: Color32 = Color32::from_rgb(245, 183, 79);
    pub const OVER: Color32 = Color32::from_rgb(242, 100, 116);
    pub const TRACK: Color32 = Color32::from_rgb(36, 42, 56);
    pub const GRID_LINE: Color32 = Color32::from_rgb(31, 36, 48);
}

pub fn group_color(group: GoalGroup) -> Color32 {
    match group {
        GoalGroup::Build => Palette::ACCENT,
        GoalGroup::Learn => Palette::LEARN,
        GoalGroup::Limit => Palette::WARN,
        GoalGroup::Project => Palette::PROJECT,
        GoalGroup::Rest => Palette::MET,
    }
}

/// Deterministic pleasant accent color for apps/slices in charts and fallback monograms.
pub fn series_color(index: usize) -> Color32 {
    const COLORS: [Color32; 6] = [
        Palette::ACCENT,
        Palette::MET,
        Palette::LEARN,
        Palette::PROJECT,
        Palette::WARN,
        Palette::OVER,
    ];
    COLORS[index % COLORS.len()]
}

pub fn section_heading(ui: &mut egui::Ui, title: &str) {
    ui.label(
        RichText::new(title)
            .size(11.0)
            .strong()
            .color(Palette::MUTED),
    );
}

/// Draws a crisp vector status dot (filled or hollow ring) vertically centered with text.
pub fn status_dot(ui: &mut egui::Ui, color: Color32, filled: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(10.0, 14.0), Sense::hover());
    let center = rect.center();
    if filled {
        ui.painter().circle_filled(center, 4.0, color);
    } else {
        ui.painter()
            .circle_stroke(center, 3.8, Stroke::new(1.5, color));
    }
}

/// Draws a crisp 3-bar equalizer icon for active audio badges.
pub fn audio_bars_icon(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(11.0, 12.0), Sense::hover());
    let painter = ui.painter();
    let heights = [5.0, 10.0, 7.0];
    for (i, h) in heights.iter().enumerate() {
        let x = rect.left() + i as f32 * 4.0;
        let bar = Rect::from_min_max(
            Pos2::new(x, rect.bottom() - h - 1.0),
            Pos2::new(x + 2.2, rect.bottom() - 1.0),
        );
        painter.rect_filled(bar, CornerRadius::same(1), color);
    }
}

/// Draws a small rounded square legend swatch using `Painter`.
pub fn legend_swatch(ui: &mut egui::Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
    ui.painter()
        .rect_filled(rect.shrink(1.0), CornerRadius::same(2), color);
}

pub fn apply_theme(ctx: &egui::Context) {
    install_system_fonts(ctx);

    let mut visuals = Visuals::dark();
    visuals.panel_fill = Palette::BG;
    visuals.window_fill = Palette::SURFACE;
    visuals.extreme_bg_color = Palette::INPUT_BG;
    visuals.override_text_color = Some(Palette::TEXT);
    visuals.window_stroke = Stroke::new(1.0, Palette::BORDER);
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.widgets.noninteractive.bg_fill = Palette::SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, Palette::BORDER_SUBTLE);
    // Unify ComboBox, DragValue, and TextEdit on the same recessed dark input surface.
    visuals.widgets.inactive.bg_fill = Palette::INPUT_BG;
    visuals.widgets.inactive.weak_bg_fill = Palette::INPUT_BG;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, Palette::BORDER);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(7);
    visuals.widgets.hovered.bg_fill = Palette::SURFACE_ELEVATED;
    visuals.widgets.hovered.weak_bg_fill = Palette::SURFACE_ELEVATED;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, Palette::ACCENT.linear_multiply(0.65));
    visuals.widgets.hovered.corner_radius = CornerRadius::same(7);
    visuals.widgets.active.bg_fill = Palette::SURFACE_HOVER;
    visuals.widgets.active.weak_bg_fill = Palette::SURFACE_HOVER;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, Palette::ACCENT);
    visuals.widgets.active.corner_radius = CornerRadius::same(7);
    visuals.widgets.open.bg_fill = Palette::SURFACE_ELEVATED;
    visuals.widgets.open.weak_bg_fill = Palette::SURFACE_ELEVATED;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, Palette::ACCENT.linear_multiply(0.75));
    visuals.widgets.open.corner_radius = CornerRadius::same(7);
    visuals.selection.bg_fill = Palette::ACCENT.linear_multiply(0.28);
    visuals.selection.stroke = Stroke::new(1.0, Palette::ACCENT);

    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, visuals);

    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.window_margin = Margin::same(16);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.interact_size.y = 30.0;
    style.spacing.scroll.bar_width = 7.0;
    style.spacing.scroll.bar_outer_margin = 3.0;
    ctx.set_style_of(egui::Theme::Dark, style);
}

/// Loads Windows native `Segoe UI` and `Consolas` when available, keeping default fonts as fallback.
fn install_system_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut updated = false;

    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts
            .font_data
            .insert("segoe_ui".to_owned(), Arc::new(FontData::from_owned(bytes)));
        if let Some(list) = fonts.families.get_mut(&FontFamily::Proportional) {
            list.insert(0, "segoe_ui".to_owned());
        }
        updated = true;
    }

    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\consola.ttf") {
        fonts
            .font_data
            .insert("consolas".to_owned(), Arc::new(FontData::from_owned(bytes)));
        if let Some(list) = fonts.families.get_mut(&FontFamily::Monospace) {
            list.insert(0, "consolas".to_owned());
        }
        updated = true;
    }

    if updated {
        ctx.set_fonts(fonts);
    }
}
