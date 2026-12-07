//! BRIEF §4: palette, bundled fonts, spacing, radii. Default egui visuals are
//! never shipped.
use egui::epaint::Shadow;
use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
    Visuals,
};
use std::collections::BTreeMap;
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(0x0B, 0x0D, 0x10);
pub const SURFACE: Color32 = Color32::from_rgb(0x14, 0x18, 0x1D);
pub const SURFACE_RAISE: Color32 = Color32::from_rgb(0x1B, 0x20, 0x27);
pub const BORDER: Color32 = Color32::from_rgb(0x26, 0x2D, 0x36);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(0x37, 0x40, 0x4C);
pub const HOVER: Color32 = Color32::from_rgb(0x23, 0x2A, 0x33);
pub const PRESSED: Color32 = Color32::from_rgb(0x2A, 0x32, 0x3D);
pub const CODE_BG: Color32 = Color32::from_rgb(0x05, 0x07, 0x0A);

pub const TEXT: Color32 = Color32::from_rgb(0xE6, 0xEA, 0xF0);
pub const TEXT_DIM: Color32 = Color32::from_rgb(0x8B, 0x95, 0xA5);
pub const TEXT_FAINT: Color32 = Color32::from_rgb(0x5B, 0x65, 0x75);

pub const ACCENT_DEFAULT: Color32 = Color32::from_rgb(0x4C, 0x8D, 0xFF);
pub const SUCCESS: Color32 = Color32::from_rgb(0x2F, 0xBF, 0x71);
pub const WARN: Color32 = Color32::from_rgb(0xF2, 0xA9, 0x3B);
pub const DANGER: Color32 = Color32::from_rgb(0xE5, 0x48, 0x4D);
pub const IDLE: Color32 = Color32::from_rgb(0x5B, 0x65, 0x75);

#[allow(dead_code)] // step_list arrives with build step 5
pub const STEP_PENDING: Color32 = BORDER_STRONG;
#[allow(dead_code)]
pub const STEP_DONE: Color32 = SUCCESS;
#[allow(dead_code)]
pub const STEP_FAILED: Color32 = DANGER;

/// Type scale (§4.2). UI text never exceeds 15.
pub const FS_11: f32 = 11.0;
pub const FS_12: f32 = 12.0;
pub const FS_13: f32 = 13.0;
pub const FS_15: f32 = 15.0;

/// Spacing steps (§4.3).
pub const S1: f32 = 4.0;
pub const S2: f32 = 8.0;
pub const S3: f32 = 12.0;
pub const S4: f32 = 16.0;
pub const S6: f32 = 24.0;

pub const R_CONTROL: u8 = 4;
pub const R_CARD: u8 = 8;

pub const STRIP_H: f32 = 48.0;
pub const RAIL_W: f32 = 200.0;
pub const ROW: f32 = 32.0;
pub const ROW_DRAWER: f32 = 28.0;
pub const DRAWER_H: f32 = 180.0;

const FONT_MEDIUM: &str = "inter-medium";
const FONT_SEMIBOLD: &str = "inter-semibold";

pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FONT_MEDIUM.into()))
}
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(FONT_SEMIBOLD.into()))
}
pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}
pub fn mono(size: f32) -> FontId {
    FontId::monospace(size)
}

/// Tint a colour to `alpha` (0-1) for chip and banner fills.
pub fn tint(c: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (alpha * 255.0) as u8)
}

/// Bundled at compile time (§1: no asset from a URL). Inter and Cascadia Mono
/// are SIL OFL. Cascadia *Mono* rather than *Code*: no ligatures, so `!=` and
/// `->` in raw device output render exactly as received.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::empty();
    let mut add = |name: &str, bytes: &'static [u8]| {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    };
    add(
        "inter",
        include_bytes!("../../assets/fonts/Inter-Regular.ttf"),
    );
    add(
        FONT_MEDIUM,
        include_bytes!("../../assets/fonts/Inter-Medium.ttf"),
    );
    add(
        FONT_SEMIBOLD,
        include_bytes!("../../assets/fonts/Inter-SemiBold.ttf"),
    );
    add(
        "mono",
        include_bytes!("../../assets/fonts/CascadiaMono.ttf"),
    );

    // Mono as glyph fallback for the UI families (box drawing, arrows).
    fonts.families.insert(
        FontFamily::Proportional,
        vec!["inter".into(), "mono".into()],
    );
    fonts
        .families
        .insert(FontFamily::Monospace, vec!["mono".into(), "inter".into()]);
    fonts.families.insert(
        FontFamily::Name(FONT_MEDIUM.into()),
        vec![FONT_MEDIUM.into(), "mono".into()],
    );
    fonts.families.insert(
        FontFamily::Name(FONT_SEMIBOLD.into()),
        vec![FONT_SEMIBOLD.into(), "mono".into()],
    );
    ctx.set_fonts(fonts);
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    pub accent: Color32,
    pub mono_size: f32,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            accent: ACCENT_DEFAULT,
            mono_size: FS_12,
        }
    }
}

pub fn apply(ctx: &egui::Context, theme: &Theme) {
    let accent = theme.accent;
    let mut v = Visuals::dark();
    v.dark_mode = true;
    v.override_text_color = None;
    v.panel_fill = BG;
    v.window_fill = SURFACE;
    v.window_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    v.window_corner_radius = CornerRadius::same(R_CARD);
    v.menu_corner_radius = CornerRadius::same(R_CONTROL);
    v.window_shadow = Shadow::NONE;
    v.popup_shadow = Shadow::NONE;
    v.faint_bg_color = SURFACE_RAISE;
    v.extreme_bg_color = CODE_BG;
    v.code_bg_color = SURFACE_RAISE;
    v.hyperlink_color = accent;
    v.warn_fg_color = WARN;
    v.error_fg_color = DANGER;
    v.striped = false;
    v.indent_has_left_vline = false;
    v.selection.bg_fill = accent.gamma_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0_f32, accent);
    v.text_cursor.stroke = Stroke::new(1.0_f32, accent);

    let ctl = CornerRadius::same(R_CONTROL);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = SURFACE;
    w.noninteractive.weak_bg_fill = SURFACE;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    w.noninteractive.corner_radius = ctl;

    w.inactive.bg_fill = SURFACE_RAISE;
    w.inactive.weak_bg_fill = SURFACE_RAISE;
    w.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    w.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    w.inactive.corner_radius = ctl;

    w.hovered.bg_fill = HOVER;
    w.hovered.weak_bg_fill = HOVER;
    w.hovered.bg_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    w.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT);
    w.hovered.corner_radius = ctl;

    w.active.bg_fill = PRESSED;
    w.active.weak_bg_fill = PRESSED;
    w.active.bg_stroke = Stroke::new(1.0_f32, accent);
    w.active.fg_stroke = Stroke::new(1.0_f32, TEXT);
    w.active.corner_radius = ctl;

    w.open = w.active;
    // No hover scaling (§4.5).
    for wv in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        wv.expansion = 0.0;
    }

    ctx.set_visuals(v);
    ctx.all_styles_mut(|style| {
        style.text_styles = BTreeMap::from([
            (TextStyle::Small, regular(FS_11)),
            (TextStyle::Body, regular(FS_13)),
            (TextStyle::Button, medium(FS_13)),
            (TextStyle::Heading, semibold(FS_15)),
            (TextStyle::Monospace, mono(theme.mono_size)),
        ]);
        style.spacing.item_spacing = egui::vec2(S2, S2);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.spacing.interact_size.y = 24.0;
        style.spacing.window_margin = egui::Margin::same(16);
        style.spacing.menu_margin = egui::Margin::same(4);
        // Only the drawer animates (§4.5).
        style.animation_time = 0.0;
        style.interaction.tooltip_delay = 0.25;
        style.interaction.selectable_labels = false;
    });
}
