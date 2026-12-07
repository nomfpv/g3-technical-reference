//! §3.1 / §4.6: one status-strip cell. Dot + label + value, tri-state, and a
//! click target that leads to the evidence.
//! The tone mapping is direct: Ok and Warn keep theirs, Idle stays dim without
//! being an error, and Unknown paints faint with an em dash for the value.
//! A cell is clickable only where a record can back it; the hover text says so.
use super::{galley_trunc, paint_dot, Tone};
use crate::ui::theme::{self, BORDER, HOVER, TEXT, TEXT_FAINT};
use egui::{Color32, Id, Pos2, Rect, Response, Sense, Stroke, Ui};

/// A received value with its tone, or unknown.
#[derive(Debug, Clone, PartialEq)]
pub enum Tri {
    Ok(String),
    Warn(String),
    /// Received, but describes nothing right now (e.g. no device). Not an error.
    Idle(String),
    Unknown,
}

impl Tri {
    fn tone(&self) -> Tone {
        match self {
            Tri::Ok(_) => Tone::Ok,
            Tri::Warn(_) => Tone::Warn,
            Tri::Idle(_) => Tone::Idle,
            Tri::Unknown => Tone::Unknown,
        }
    }
    pub fn text(&self) -> &str {
        match self {
            Tri::Ok(s) | Tri::Warn(s) | Tri::Idle(s) => s,
            Tri::Unknown => "—",
        }
    }
}

/// Paints into `rect`. `evidence` says whether a click can open a record.
pub fn status_cell(
    ui: &mut Ui,
    rect: Rect,
    label: &str,
    value: &Tri,
    detail: &str,
    evidence: bool,
    accent: Color32,
) -> Response {
    let id = Id::new(("status_cell", label));
    let resp = ui.interact(
        rect,
        id,
        if evidence {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let p = ui.painter();
    if evidence && resp.hovered() {
        p.rect_filled(rect, 0.0, HOVER);
    }
    p.vline(
        rect.right() - 0.5,
        rect.y_range(),
        Stroke::new(1.0_f32, BORDER),
    );

    let x = rect.left() + theme::S3;
    paint_dot(
        ui,
        Pos2::new(x + 4.0, rect.center().y),
        value.tone(),
        accent,
    );
    let text_x = x + 8.0 + theme::S1 + 2.0;
    let max_w = rect.right() - text_x - theme::S1;
    let lg = galley_trunc(ui, label, theme::regular(theme::FS_11), TEXT_FAINT, max_w);
    let vcol = if matches!(value, Tri::Unknown) {
        TEXT_FAINT
    } else {
        TEXT
    };
    let vg = galley_trunc(ui, value.text(), theme::regular(theme::FS_12), vcol, max_w);
    let top = rect.center().y - (lg.size().y + vg.size().y) / 2.0;
    p.galley(Pos2::new(text_x, top), lg.clone(), TEXT_FAINT);
    p.galley(Pos2::new(text_x, top + lg.size().y), vg, vcol);

    let mut hover = match (value, evidence) {
        (Tri::Unknown, _) => format!("{label}: unknown. Established by status"),
        (v, _) => format!("{label}: {}", v.text()),
    };
    if !detail.is_empty() {
        hover.push_str(
            "

",
        );
        hover.push_str(detail);
    }
    if evidence {
        hover.push_str(
            "

Click to open the status call that established it",
        );
    }
    resp.on_hover_text(hover)
}
