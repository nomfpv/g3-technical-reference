//! Activity drawer (§3, §5.1): the last five backend calls, in flight or done.
//! The only animated element besides an indeterminate indicator (§4.5).
//! `app.drawer_open` decides whether the rows are expanded; the header row
//! draws either way and summarises the newest in-flight or latest finished call.
//! Clicking a row opens it in Activity, and `clock()` is the time format used.
use crate::app::App;
use crate::backend::protocol::{fmt_duration, ActivityRecord};
use crate::ui::theme::{self, BORDER, DANGER, HOVER, SURFACE, TEXT, TEXT_DIM, TEXT_FAINT};
use crate::ui::widgets::{galley_trunc, paint_dot, Tone};
use egui::{Align2, Color32, Frame, Id, Pos2, Rect, Sense, Stroke, TopBottomPanel, Ui};
use std::time::SystemTime;

pub fn record_tone(r: &ActivityRecord) -> Tone {
    match r.ok {
        None => Tone::Active,
        Some(true) => Tone::Ok,
        Some(false) => Tone::Bad,
    }
}

pub fn clock(t: SystemTime) -> String {
    let dt: chrono::DateTime<chrono::Local> = t.into();
    dt.format("%H:%M:%S").to_string()
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    let t = ctx.animate_bool_with_time(Id::new("drawer-open"), app.drawer_open, 0.15);
    // Open height fits the rows there are (max five): no empty band.
    let rows = app.records.len().min(5) as f32;
    let open_h = (theme::ROW_DRAWER * (1.0 + rows) + if rows > 0.0 { theme::S1 } else { 0.0 })
        .min(theme::DRAWER_H);
    let h = theme::ROW_DRAWER + (open_h - theme::ROW_DRAWER) * t;
    let accent = app.theme.accent;
    TopBottomPanel::bottom("drawer")
        .exact_height(h)
        .resizable(false)
        .frame(Frame::new().fill(SURFACE))
        .show(ctx, |ui| {
            let full = ui.max_rect();
            let now = SystemTime::now();

            // Header: always visible, summarises the newest in-flight (or latest) call.
            let head = Rect::from_min_size(full.min, egui::vec2(full.width(), theme::ROW_DRAWER));
            let resp = ui.interact(head, Id::new("drawer-head"), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(head, 0.0, HOVER);
            }
            let caret = if app.drawer_open { "▾" } else { "▴" };
            let p = ui.painter();
            p.text(
                Pos2::new(head.left() + theme::S3, head.center().y),
                Align2::LEFT_CENTER,
                caret,
                theme::regular(theme::FS_12),
                TEXT_DIM,
            );
            p.text(
                Pos2::new(head.left() + theme::S3 + 16.0, head.center().y),
                Align2::LEFT_CENTER,
                "Activity",
                theme::medium(theme::FS_12),
                TEXT_DIM,
            );
            let latest = app
                .records
                .iter()
                .rev()
                .find(|r| r.ok.is_none())
                .or_else(|| app.records.last());
            let mut x = head.left() + 100.0;
            match latest {
                Some(r) => {
                    paint_dot(
                        ui,
                        Pos2::new(x + 4.0, head.center().y),
                        record_tone(r),
                        accent,
                    );
                    x += 16.0;
                    let g = galley_trunc(ui, &r.cmd, theme::mono(theme::FS_12), TEXT, 160.0);
                    let gw = g.size().x;
                    ui.painter()
                        .galley(Pos2::new(x, head.center().y - g.size().y / 2.0), g, TEXT);
                    x += gw + theme::S3;
                    ui.painter().text(
                        Pos2::new(x, head.center().y),
                        Align2::LEFT_CENTER,
                        fmt_duration(r.elapsed(now)),
                        theme::mono(theme::FS_12),
                        TEXT_DIM,
                    );
                    let n = app.in_flight();
                    if n > 1 {
                        ui.painter().text(
                            Pos2::new(x + 80.0, head.center().y),
                            Align2::LEFT_CENTER,
                            format!("+{} in flight", n - 1),
                            theme::regular(theme::FS_12),
                            TEXT_FAINT,
                        );
                    }
                }
                None => {
                    ui.painter().text(
                        Pos2::new(x, head.center().y),
                        Align2::LEFT_CENTER,
                        "No backend calls yet.",
                        theme::regular(theme::FS_12),
                        TEXT_FAINT,
                    );
                }
            }
            // Right side: backend health when it is not running, else call counts.
            let right = head.right() - theme::S3;
            if !app.health.alive() && !matches!(app.health, crate::backend::Health::Starting) {
                let g = galley_trunc(
                    ui,
                    &app.health.describe(),
                    theme::regular(theme::FS_12),
                    DANGER,
                    (right - x - 260.0).max(120.0),
                );
                ui.painter().galley(
                    Pos2::new(right - g.size().x, head.center().y - g.size().y / 2.0),
                    g,
                    DANGER,
                );
            } else if !app.records.is_empty() {
                let failed = app.records.iter().filter(|r| r.ok == Some(false)).count();
                let n = app.records.len();
                let calls = if n == 1 {
                    "1 call".to_owned()
                } else {
                    format!("{n} calls")
                };
                let txt = if failed > 0 {
                    format!("{calls} · {failed} failed")
                } else {
                    calls
                };
                ui.painter().text(
                    Pos2::new(right, head.center().y),
                    Align2::RIGHT_CENTER,
                    txt,
                    theme::regular(theme::FS_12),
                    TEXT_FAINT,
                );
            }
            if resp
                .on_hover_text(if app.drawer_open {
                    "Collapse the activity drawer"
                } else {
                    "Expand the activity drawer"
                })
                .clicked()
            {
                app.drawer_open = !app.drawer_open;
            }

            // Rows, newest first. Clipped by the animated height.
            if t > 0.0 {
                let mut y = head.bottom();
                let mut open: Option<String> = None;
                for r in app.records.iter().rev().take(5) {
                    let row = Rect::from_min_size(
                        Pos2::new(full.left(), y),
                        egui::vec2(full.width(), theme::ROW_DRAWER),
                    );
                    if row.top() >= full.bottom() {
                        break;
                    }
                    if drawer_row(ui, row, r, now, accent) {
                        open = Some(r.id.clone());
                    }
                    y += theme::ROW_DRAWER;
                }
                if let Some(id) = open {
                    app.open_record(&id);
                }
            }
        });
}

fn drawer_row(
    ui: &mut Ui,
    row: Rect,
    r: &ActivityRecord,
    now: SystemTime,
    accent: Color32,
) -> bool {
    let resp = ui.interact(row, Id::new(("drow", &r.id)), Sense::click());
    let p = ui.painter_at(ui.max_rect());
    if resp.hovered() {
        p.rect_filled(row, 0.0, HOVER);
    }
    p.hline(row.x_range(), row.top() + 0.5, Stroke::new(1.0_f32, BORDER));
    let cy = row.center().y;
    let mut x = row.left() + theme::S3;
    paint_dot(ui, Pos2::new(x + 4.0, cy), record_tone(r), accent);
    x += 8.0 + theme::S3;
    p.text(
        Pos2::new(x, cy),
        Align2::LEFT_CENTER,
        clock(r.t_start),
        theme::mono(theme::FS_12),
        TEXT_FAINT,
    );
    x += 64.0 + theme::S3;
    let g = galley_trunc(ui, &r.cmd, theme::mono(theme::FS_12), TEXT, 148.0);
    p.galley(Pos2::new(x, cy - g.size().y / 2.0), g, TEXT);
    x += 148.0 + theme::S3;
    // Durations right-aligned (§4.4).
    p.text(
        Pos2::new(x + 72.0, cy),
        Align2::RIGHT_CENTER,
        fmt_duration(r.elapsed(now)),
        theme::mono(theme::FS_12),
        TEXT_DIM,
    );
    x += 72.0 + theme::S6;
    let (label, color) = match (&r.ok, &r.error_code) {
        (None, _) => ("in flight".to_owned(), accent),
        (Some(false), Some(c)) => (c.clone(), DANGER),
        (Some(false), None) => ("failed".to_owned(), DANGER),
        (Some(true), _) => ("ok".to_owned(), TEXT_FAINT),
    };
    let g = galley_trunc(
        ui,
        &label,
        theme::mono(theme::FS_12),
        color,
        (row.right() - x - theme::S3).max(0.0),
    );
    p.galley(Pos2::new(x, cy - g.size().y / 2.0), g, color);
    resp.on_hover_text("Open in Activity").clicked()
}
