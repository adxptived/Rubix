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
pub const ACCENT: egui::Color32 = egui::Color32::from_rgb(0xb2, 0xc2, 0xc1); // #b2c2c1 Misty Blue
pub const ACCENT_HOVER: egui::Color32 = egui::Color32::from_rgb(0xd7, 0xeb, 0xe9); // #d7ebe9 Water Squirt
pub const SUCCESS: egui::Color32 = egui::Color32::from_rgb(0xb2, 0xc2, 0xc1); // Misty Blue
pub const DANGER: egui::Color32 = egui::Color32::from_rgb(200, 80, 80);

// ── Dark palette ───────────────────────────────────────────────────────
pub const DARK_BG: egui::Color32 = egui::Color32::from_rgb(0x2b, 0x2b, 0x2b); // #2b2b2b Summer Concrete
pub const DARK_SURFACE: egui::Color32 = egui::Color32::from_rgb(0x15, 0x15, 0x18); // #151518 Shoe Wax
pub const DARK_SURFACE_HOVER: egui::Color32 = egui::Color32::from_rgb(0x55, 0x59, 0x5b); // #55595b Necron Compound
pub const DARK_BORDER: egui::Color32 = egui::Color32::from_rgb(0x55, 0x59, 0x5b); // #55595b Necron Compound
pub const DARK_TEXT: egui::Color32 = egui::Color32::from_rgb(0xd7, 0xeb, 0xe9); // #d7ebe9 Water Squirt
pub const DARK_TEXT_SEC: egui::Color32 = egui::Color32::from_rgb(0x84, 0x8d, 0x8d); // #848d8d Misty Blue

// ── Light palette ──────────────────────────────────────────────────────
pub const LIGHT_BG: egui::Color32 = egui::Color32::from_rgb(252, 252, 253); // #fcfcfd Brilliance
pub const LIGHT_SURFACE: egui::Color32 = egui::Color32::from_rgb(227, 229, 234); // #e3e5ea Little Dipper
pub const LIGHT_SURFACE_HOVER: egui::Color32 = egui::Color32::from_rgb(174, 178, 185); // #aeb2b9 Buffed Plum
pub const LIGHT_BORDER: egui::Color32 = egui::Color32::from_rgb(174, 178, 185); // #aeb2b9 Buffed Plum
pub const LIGHT_TEXT: egui::Color32 = egui::Color32::from_rgb(103, 108, 115); // #676c73 Wall Street
pub const LIGHT_TEXT_SEC: egui::Color32 = egui::Color32::from_rgb(131, 133, 137); // #838589 Heavy Grey

pub struct Palette {
    pub bg: egui::Color32,
    pub surface: egui::Color32,
    pub surface_hover: egui::Color32,
    pub border: egui::Color32,
    pub text: egui::Color32,
    pub text_sec: egui::Color32,
    pub accent: egui::Color32,
    pub accent_hover: egui::Color32,
    pub success: egui::Color32,
    pub on_accent: egui::Color32,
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
            accent: ACCENT,
            accent_hover: ACCENT_HOVER,
            success: SUCCESS,
            on_accent: egui::Color32::from_rgb(0x15, 0x15, 0x18),
        }
    } else {
        Palette {
            bg: LIGHT_BG,
            surface: LIGHT_SURFACE,
            surface_hover: LIGHT_SURFACE_HOVER,
            border: LIGHT_BORDER,
            text: LIGHT_TEXT,
            text_sec: LIGHT_TEXT_SEC,
            accent: egui::Color32::from_rgb(81, 188, 143), // #51bc8f Garish Green
            accent_hover: egui::Color32::from_rgb(114, 207, 167), // Slightly lighter green for hover
            success: egui::Color32::from_rgb(81, 188, 143), // #51bc8f
            on_accent: egui::Color32::from_rgb(252, 252, 253), // #fcfcfd Brilliance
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

    visuals.widgets.inactive.bg_fill = pal.surface;
    visuals.widgets.inactive.weak_bg_fill = pal.surface;
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, pal.text);
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, pal.border);
    visuals.widgets.inactive.rounding = ctrl_r;

    visuals.widgets.hovered.bg_fill = pal.surface_hover;
    visuals.widgets.hovered.weak_bg_fill = pal.surface_hover;
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, pal.text);
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.5, pal.accent);
    visuals.widgets.hovered.rounding = ctrl_r;

    visuals.widgets.active.bg_fill = pal.accent;
    visuals.widgets.active.weak_bg_fill = pal.accent;
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0, pal.on_accent);
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0, pal.accent_hover);
    visuals.widgets.active.rounding = ctrl_r;

    visuals.widgets.open.bg_fill = pal.surface_hover;
    visuals.widgets.open.fg_stroke = egui::Stroke::new(1.0, pal.text);
    visuals.widgets.open.bg_stroke = egui::Stroke::new(1.0, pal.accent);
    visuals.widgets.open.rounding = ctrl_r;

    visuals.selection.bg_fill = egui::Color32::from_rgba_premultiplied(
        pal.accent.r(),
        pal.accent.g(),
        pal.accent.b(),
        50,
    );
    visuals.selection.stroke = egui::Stroke::new(1.0, pal.accent);

    visuals.hyperlink_color = pal.accent_hover;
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
