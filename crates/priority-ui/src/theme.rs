use eframe::egui::{self, Color32, CornerRadius, Margin, Stroke, Visuals};

/// Restrained dark palette following `DESIGN.md`: neutral surfaces, semantic color only.
pub struct Palette;

impl Palette {
    pub const BG: Color32 = Color32::from_rgb(17, 19, 23);
    pub const SURFACE: Color32 = Color32::from_rgb(24, 27, 33);
    pub const SURFACE_HOVER: Color32 = Color32::from_rgb(31, 35, 43);
    pub const BORDER: Color32 = Color32::from_rgb(41, 46, 56);
    pub const TEXT: Color32 = Color32::from_rgb(230, 233, 239);
    pub const MUTED: Color32 = Color32::from_rgb(142, 149, 165);

    pub const ACCENT: Color32 = Color32::from_rgb(122, 162, 247);
    pub const MET: Color32 = Color32::from_rgb(115, 201, 145);
    pub const WARN: Color32 = Color32::from_rgb(229, 181, 103);
    pub const OVER: Color32 = Color32::from_rgb(235, 111, 122);
    pub const TRACK: Color32 = Color32::from_rgb(36, 40, 49);
}

pub fn apply_theme(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = Palette::BG;
    visuals.window_fill = Palette::SURFACE;
    visuals.extreme_bg_color = Palette::BG;
    visuals.override_text_color = Some(Palette::TEXT);
    visuals.widgets.noninteractive.bg_fill = Palette::SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, Palette::BORDER);
    visuals.widgets.inactive.bg_fill = Palette::SURFACE;
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
    visuals.widgets.hovered.bg_fill = Palette::SURFACE_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::NONE;
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
    visuals.widgets.active.bg_fill = Palette::SURFACE_HOVER;
    visuals.widgets.active.corner_radius = CornerRadius::same(6);
    visuals.selection.bg_fill = Palette::ACCENT.linear_multiply(0.28);
    visuals.selection.stroke = Stroke::new(1.0, Palette::ACCENT);

    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, visuals);

    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.spacing.item_spacing = egui::vec2(10.0, 8.0);
    style.spacing.window_margin = Margin::same(16);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    ctx.set_style_of(egui::Theme::Dark, style);
}
