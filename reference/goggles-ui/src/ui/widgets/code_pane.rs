//! §4.6: monospace, `extreme_bg_color`, read-only but selectable, copy button
//! in the header. Each pane is its own single scroll container.
//! The body is a read-only text edit, so the text can be selected and copied
//! but not changed. Lines are never wrapped: the inner area scrolls both ways,
//! so a very long line runs sideways and stays on one row.
use crate::ui::theme::{self, BORDER, CODE_BG, TEXT_DIM, TEXT_FAINT};
use egui::{CornerRadius, Frame, Margin, RichText, ScrollArea, Stroke, TextEdit, Ui};

/// `subtitle` is a short dim note next to the title (e.g. "pretty-printed").
pub fn code_pane(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    title: &str,
    subtitle: &str,
    text: &str,
    height: f32,
) {
    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = theme::S2;
            ui.label(
                RichText::new(title)
                    .font(theme::semibold(theme::FS_12))
                    .color(TEXT_DIM),
            );
            if !subtitle.is_empty() {
                ui.label(
                    RichText::new(subtitle)
                        .font(theme::regular(theme::FS_11))
                        .color(TEXT_FAINT),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let copy = ui.add_enabled(
                    !text.is_empty(),
                    egui::Button::new(RichText::new("Copy").font(theme::regular(theme::FS_11)))
                        .small(),
                );
                if copy
                    .on_hover_text(format!("Copy {} to the clipboard", title.to_lowercase()))
                    .clicked()
                {
                    ui.ctx().copy_text(text.to_owned());
                }
            });
        });
        Frame::new()
            .fill(CODE_BG)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(CornerRadius::same(theme::R_CONTROL))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                let h = (height - 16.0).max(48.0);
                ui.set_min_height(h);
                ui.set_width(ui.available_width());
                ScrollArea::both()
                    .id_salt(id)
                    .max_height(h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let mut ro = text;
                        ui.add(
                            TextEdit::multiline(&mut ro)
                                .font(egui::TextStyle::Monospace)
                                .frame(false)
                                .desired_width(f32::INFINITY)
                                .margin(Margin::ZERO),
                        );
                    });
            });
    });
}
