//! Hand-built widgets (BRIEF §4.6) and the small atoms they share.
pub mod code_pane;
pub mod primary_action;
pub mod status_cell;

use super::theme::{self, BORDER, DANGER, IDLE, SUCCESS, SURFACE, TEXT_DIM, TEXT_FAINT, WARN};
use egui::text::{LayoutJob, TextWrapping};
use egui::{
    Color32, CornerRadius, FontId, Frame, Galley, Margin, Pos2, Response, RichText, Sense, Stroke,
    Ui, Vec2,
};
use std::sync::Arc;

/// Display tone. `Unknown` is its own visual: hollow dashed-feel dot, faint text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Ok,
    Warn,
    Bad,
    Active,
    Idle,
    Unknown,
}

impl Tone {
    pub fn color(self, accent: Color32) -> Color32 {
        match self {
            Tone::Ok => SUCCESS,
            Tone::Warn => WARN,
            Tone::Bad => DANGER,
            Tone::Active => accent,
            Tone::Idle => IDLE,
            Tone::Unknown => TEXT_FAINT,
        }
    }
}

pub fn paint_dot(ui: &Ui, center: Pos2, tone: Tone, accent: Color32) {
    let p = ui.painter();
    match tone {
        Tone::Unknown => {
            p.circle_stroke(center, 3.5, Stroke::new(1.0_f32, TEXT_FAINT));
        }
        t => {
            p.circle_filled(center, 4.0, t.color(accent));
        }
    }
}

pub fn dot(ui: &mut Ui, tone: Tone, accent: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
    paint_dot(ui, rect.center(), tone, accent);
    resp
}

/// Single-line galley truncated with an ellipsis at `max_w`.
pub fn galley_trunc(ui: &Ui, text: &str, font: FontId, color: Color32, max_w: f32) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = TextWrapping::truncate_at_width(max_w.max(1.0));
    ui.fonts(|f| f.layout_job(job))
}

/// Monospace code chip, selectable (§7).
pub fn chip(ui: &mut Ui, text: &str, tone: Option<Tone>, accent: Color32) -> Response {
    let (fg, fill, stroke) = match tone {
        Some(t) if t != Tone::Unknown && t != Tone::Idle => {
            let c = t.color(accent);
            (c, theme::tint(c, 0.12), c)
        }
        _ => (TEXT_DIM, theme::BG, theme::BORDER_STRONG),
    };
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, stroke))
        .corner_radius(CornerRadius::same(theme::R_CONTROL))
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(text)
                        .font(theme::mono(theme::FS_11))
                        .color(fg),
                )
                .selectable(true),
            )
        })
        .inner
}

/// §5.3: unknown is dimmed em dash plus hover naming the command that would establish it.
pub fn unknown(ui: &mut Ui, cmd: &str) -> Response {
    ui.label(RichText::new("—").color(TEXT_FAINT))
        .on_hover_text(format!("Unknown. Established by {cmd}"))
}

pub fn card_frame() -> Frame {
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(theme::R_CARD))
        .inner_margin(Margin::same(16))
}

/// A card with a semibold title row.
pub fn card<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    card_frame()
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(title)
                    .font(theme::semibold(theme::FS_13))
                    .color(theme::TEXT),
            );
            ui.add_space(theme::S1);
            add(ui)
        })
        .inner
}

/// One key/value row with a fixed key column.
pub fn kv(ui: &mut Ui, key: &str, value: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(104.0, 20.0), Sense::hover());
        let g = galley_trunc(
            ui,
            key,
            theme::regular(theme::FS_13),
            TEXT_DIM,
            rect.width(),
        );
        ui.painter().galley(
            Pos2::new(rect.left(), rect.center().y - g.size().y / 2.0),
            g,
            TEXT_DIM,
        );
        value(ui);
    });
}

/// Segmented control: a row of flat tabs. Returns the clicked value, if any.
pub fn tabs<T: Copy + PartialEq>(
    ui: &mut Ui,
    current: T,
    options: &[(T, &str)],
    accent: Color32,
) -> Option<T> {
    let mut picked = None;
    Frame::new()
        .fill(theme::BG)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(CornerRadius::same(theme::R_CONTROL))
        .inner_margin(Margin::same(2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (v, label) in options {
                    let on = *v == current;
                    let font = if on {
                        theme::medium(theme::FS_12)
                    } else {
                        theme::regular(theme::FS_12)
                    };
                    let g = galley_trunc(ui, label, font, theme::TEXT, 400.0);
                    let size = egui::vec2(g.size().x + 2.0 * theme::S3, 22.0);
                    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
                    let p = ui.painter();
                    if on {
                        p.rect_filled(rect, theme::R_CONTROL, theme::SURFACE_RAISE);
                        p.hline(
                            rect.x_range().shrink(theme::S2),
                            rect.bottom() - 1.0,
                            Stroke::new(1.0_f32, accent),
                        );
                    } else if resp.hovered() {
                        p.rect_filled(rect, theme::R_CONTROL, theme::HOVER);
                    }
                    let color = if on || resp.hovered() {
                        theme::TEXT
                    } else {
                        TEXT_DIM
                    };
                    p.galley(rect.center() - g.size() / 2.0, g, color);
                    if resp.clicked() && !on {
                        picked = Some(*v);
                    }
                }
            });
        });
    picked
}

/// A received fact: coloured dot plus plain text. Quieter than a chip; chips
/// are kept for error codes (§7).
pub fn fact(ui: &mut Ui, tone: Tone, text: &str, accent: Color32) -> Response {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        dot(ui, tone, accent);
        let color = if tone == Tone::Unknown {
            TEXT_FAINT
        } else {
            theme::TEXT
        };
        ui.label(RichText::new(text).color(color));
    })
    .response
}
