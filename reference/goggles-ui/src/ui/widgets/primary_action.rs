//! §4.6: the single primary action. Full width; when disabled, the reason is
//! the hover text — never a grey mystery.
use crate::ui::theme;
use egui::{Button, Color32, CornerRadius, RichText, Stroke, Ui};

pub fn primary_action(ui: &mut Ui, label: &str, reason: Option<&str>, accent: Color32) -> bool {
    let enabled = reason.is_none();
    let text = RichText::new(label)
        .font(theme::semibold(theme::FS_13))
        .color(Color32::WHITE);
    let btn = Button::new(text)
        .fill(accent)
        .stroke(Stroke::new(1.0_f32, accent))
        .corner_radius(CornerRadius::same(theme::R_CONTROL))
        .min_size(egui::vec2(ui.available_width(), theme::ROW));
    let resp = ui.add_enabled(enabled, btn);
    let resp = match reason {
        Some(r) => resp.on_disabled_hover_text(r),
        None => resp,
    };
    resp.clicked()
}

/// A secondary button with a disabled reason. Used for every control that can be gated.
pub fn gated_button(ui: &mut Ui, label: &str, reason: Option<&str>) -> bool {
    let resp = ui.add_enabled(
        reason.is_none(),
        Button::new(label).corner_radius(CornerRadius::same(theme::R_CONTROL)),
    );
    let resp = match reason {
        Some(r) => resp.on_disabled_hover_text(r),
        None => resp,
    };
    resp.clicked()
}
