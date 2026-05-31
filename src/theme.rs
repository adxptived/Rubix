//! Design tokens + egui 0.27 styling for the Rubix UI.
use eframe::egui;

// ── Spacing (4px grid) ─────────────────────────────────────────────────
pub const SP_4: f32 = 4.0;
pub const SP_8: f32 = 8.0;
pub const SP_12: f32 = 12.0;
pub const SP_16: f32 = 16.0;
pub const SP_24: f32 = 24.0;

// ── Corner radii ───────────────────────────────────────────────────────
pub const RADIUS_CARD: f32 = 12.0;
pub const RADIUS_CTRL: f32 = 8.0;

// ── Accent color (Notion Blue) ─────────────────────────────────────────
pub const ACCENT: egui::Color32 = egui::Color32::from_rgb(35, 131, 226); // #2383E2
pub const ACCENT_HOVER: egui::Color32 = egui::Color32::from_rgb(56, 146, 233);
pub const SUCCESS: egui::Color32 = egui::Color32::from_rgb(46, 178, 110);
pub const DANGER: egui::Color32 = egui::Color32::from_rgb(224, 80, 80);

// ── Dark palette ───────────────────────────────────────────────────────
pub const DARK_BG: egui::Color32 = egui::Color32::from_rgb(25, 25, 25);
pub const DARK_SURFACE: egui::Color32 = egui::Color32::from_rgb(32, 32, 32);
pub const DARK_SURFACE_HOVER: egui::Color32 = egui::Color32::from_rgb(46, 46, 46);
pub const DARK_BORDER: egui::Color32 = egui::Color32::from_rgb(47, 47, 47);
pub const DARK_TEXT: egui::Color32 = egui::Color32::from_rgb(235, 235, 235);
pub const DARK_TEXT_SEC: egui::Color32 = egui::Color32::from_rgb(155, 154, 151);

// ── Light palette ──────────────────────────────────────────────────────
pub const LIGHT_BG: egui::Color32 = egui::Color32::from_rgb(247, 247, 249);
pub const LIGHT_SURFACE: egui::Color32 = egui::Color32::from_rgb(255, 255, 255);
pub const LIGHT_SURFACE_HOVER: egui::Color32 = egui::Color32::from_rgb(238, 238, 242);
pub const LIGHT_BORDER: egui::Color32 = egui::Color32::from_rgb(224, 224, 228);
pub const LIGHT_TEXT: egui::Color32 = egui::Color32::from_rgb(24, 24, 28);
pub const LIGHT_TEXT_SEC: egui::Color32 = egui::Color32::from_rgb(120, 120, 130);

pub struct Palette {
    pub bg: egui::Color32,
    pub surface: egui::Color32,
    pub surface_hover: egui::Color32,
    pub border: egui::Color32,
    pub text: egui::Color32,
    pub text_sec: egui::Color32,
}

pub fn palette(dark_mode: bool) -> Palette {
    if dark_mode {
        Palette {
            bg: DARK_BG,
            surface: DARK_SURFACE,
            surface_hover: DARK_SURFACE_HOVER,
            border: DARK_BORDER,
            text: DARK_TEXT,
            text_sec: DARK_TEXT_SEC,
        }
    } else {
        Palette {
            bg: LIGHT_BG,
            surface: LIGHT_SURFACE,
            surface_hover: LIGHT_SURFACE_HOVER,
            border: LIGHT_BORDER,
            text: LIGHT_TEXT,
            text_sec: LIGHT_TEXT_SEC,
        }
    }
}

/// Apply consistent egui 0.27 visuals + spacing from the palette.
pub fn apply_visuals(ctx: &egui::Context, dark_mode: bool) {
    let pal = palette(dark_mode);
    let mut style = (*ctx.style()).clone();

    let mut visuals = if dark_mode {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };

    visuals.override_text_color = Some(pal.text);
    visuals.panel_fill = pal.bg;
    visuals.window_fill = pal.surface;
    visuals.faint_bg_color = pal.surface;
    visuals.extreme_bg_color = pal.bg;

    let ctrl_r = egui::Rounding::same(RADIUS_CTRL);

    visuals.widgets.noninteractive.bg_fill = pal.surface;
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, pal.text_sec);
    visuals.widgets.noninteractive.rounding = ctrl_r;

    visuals.widgets.inactive.bg_fill = pal.surface_hover;
    visuals.widgets.inactive.weak_bg_fill = pal.surface_hover;
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, pal.text);
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, pal.border);
    visuals.widgets.inactive.rounding = ctrl_r;

    visuals.widgets.hovered.bg_fill = pal.surface_hover;
    visuals.widgets.hovered.weak_bg_fill = pal.surface_hover;
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, pal.text);
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.5, ACCENT);
    visuals.widgets.hovered.rounding = ctrl_r;

    visuals.widgets.active.bg_fill = ACCENT;
    visuals.widgets.active.weak_bg_fill = ACCENT;
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0, ACCENT_HOVER);
    visuals.widgets.active.rounding = ctrl_r;

    visuals.widgets.open.bg_fill = pal.surface_hover;
    visuals.widgets.open.fg_stroke = egui::Stroke::new(1.0, pal.text);
    visuals.widgets.open.bg_stroke = egui::Stroke::new(1.0, ACCENT);
    visuals.widgets.open.rounding = ctrl_r;

    visuals.selection.bg_fill = egui::Color32::from_rgba_premultiplied(35, 131, 226, 60);
    visuals.selection.stroke = egui::Stroke::new(1.0, ACCENT);

    visuals.hyperlink_color = ACCENT;
    visuals.window_stroke = egui::Stroke::new(1.0, pal.border);
    visuals.window_rounding = egui::Rounding::same(RADIUS_CARD);

    style.visuals = visuals;

    // Spacing
    style.spacing.item_spacing = egui::vec2(SP_8, SP_8);
    style.spacing.button_padding = egui::vec2(SP_12, SP_8);
    style.spacing.interact_size.y = 30.0;
    style.spacing.window_margin = egui::Margin::same(SP_16);

    ctx.set_style(style);
}

/// A bordered surface "card" frame.
pub fn card_frame(pal: &Palette) -> egui::Frame {
    egui::Frame::none()
        .fill(pal.surface)
        .rounding(egui::Rounding::same(RADIUS_CARD))
        .inner_margin(egui::Margin::same(SP_16))
        .stroke(egui::Stroke::new(1.0, pal.border))
}

pub fn section_label(text: &str, pal: &Palette) -> egui::RichText {
    egui::RichText::new(text.to_uppercase())
        .size(11.0)
        .strong()
        .color(pal.text_sec)
}
