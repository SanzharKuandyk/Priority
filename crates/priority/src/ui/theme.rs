use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke, Visuals};
use priority_core::goal::GoalGroup;

/// Sculpted dark palette following `DESIGN.md`: restrained surfaces, crisp borders, semantic color.
pub struct Palette;

impl Palette {
    pub const BG: Color32 = Color32::from_rgb(15, 17, 21);
    pub const SURFACE: Color32 = Color32::from_rgb(23, 26, 33);
    pub const SURFACE_ELEVATED: Color32 = Color32::from_rgb(30, 34, 43);
    pub const SURFACE_HOVER: Color32 = Color32::from_rgb(36, 41, 52);
    pub const BORDER: Color32 = Color32::from_rgb(42, 48, 60);
    pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(32, 36, 46);
    pub const TEXT: Color32 = Color32::from_rgb(234, 237, 243);
    pub const MUTED: Color32 = Color32::from_rgb(138, 146, 163);
    pub const FAINT: Color32 = Color32::from_rgb(94, 102, 118);

    pub const ACCENT: Color32 = Color32::from_rgb(116, 158, 248);
    pub const LEARN: Color32 = Color32::from_rgb(98, 200, 210);
    pub const PROJECT: Color32 = Color32::from_rgb(176, 142, 245);
    pub const MET: Color32 = Color32::from_rgb(104, 204, 140);
    pub const WARN: Color32 = Color32::from_rgb(234, 182, 94);
    pub const OVER: Color32 = Color32::from_rgb(238, 108, 122);
    pub const TRACK: Color32 = Color32::from_rgb(35, 39, 49);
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

pub fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(Palette::SURFACE)
        .stroke(Stroke::new(1.0, Palette::BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(16))
}

pub fn compact_card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(Palette::SURFACE)
        .stroke(Stroke::new(1.0, Palette::BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(14, 10))
}

pub fn section_heading(ui: &mut egui::Ui, title: &str) {
    ui.label(
        RichText::new(title)
            .size(10.5)
            .strong()
            .color(Palette::FAINT),
    );
}

pub fn pill(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(color.linear_multiply(0.14))
        .stroke(Stroke::new(1.0, color.linear_multiply(0.28)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(11.0).color(color));
        });
}

pub fn primary_button(text: &str) -> egui::Button<'_> {
    egui::Button::new(
        RichText::new(text)
            .color(Color32::from_rgb(13, 16, 22))
            .strong(),
    )
    .fill(Palette::ACCENT)
    .stroke(Stroke::NONE)
    .corner_radius(CornerRadius::same(6))
}

pub fn apply_theme(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = Palette::BG;
    visuals.window_fill = Palette::SURFACE_ELEVATED;
    visuals.extreme_bg_color = Palette::BG;
    visuals.override_text_color = Some(Palette::TEXT);
    visuals.window_stroke = Stroke::new(1.0, Palette::BORDER);
    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.widgets.noninteractive.bg_fill = Palette::SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, Palette::BORDER_SUBTLE);
    visuals.widgets.inactive.bg_fill = Palette::SURFACE_ELEVATED;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, Palette::BORDER_SUBTLE);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(6);
    visuals.widgets.hovered.bg_fill = Palette::SURFACE_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, Palette::BORDER);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(6);
    visuals.widgets.active.bg_fill = Palette::SURFACE_HOVER;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, Palette::ACCENT.linear_multiply(0.6));
    visuals.widgets.active.corner_radius = CornerRadius::same(6);
    visuals.selection.bg_fill = Palette::ACCENT.linear_multiply(0.24);
    visuals.selection.stroke = Stroke::new(1.0, Palette::ACCENT);

    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, visuals);

    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.window_margin = Margin::same(16);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.interact_size.y = 28.0;
    ctx.set_style_of(egui::Theme::Dark, style);
}
