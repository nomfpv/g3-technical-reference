//! Activity (§3.5): every backend call, newest first, under three views —
//! the calls themselves, the failed ones only, and the stderr stream.
//! Selecting a row opens its detail: what was sent, what came back, and the
//! raw streams, labelled by source. Raw output is displayed as received and
//! never parsed, so a malformed reply is still readable here.
use crate::app::{App, ConsoleChunk};
use crate::backend::protocol::{
    fmt_duration, ActivityRecord, DEADLINE_MUTATING, DEADLINE_READ, UNSOLICITED,
};
use crate::backend::Health;
use crate::ui::panels::central::heading;
use crate::ui::panels::drawer::record_tone;
use crate::ui::theme::{self, BORDER, DANGER, TEXT, TEXT_DIM, TEXT_FAINT};
use crate::ui::widgets::code_pane::code_pane;
use crate::ui::widgets::{chip, paint_dot, tabs, Tone};
use egui::{Align, Color32, Layout, RichText, ScrollArea, Sense, Stroke, Ui};
use egui_extras::{Column, TableBuilder};
use std::time::SystemTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum View {
    #[default]
    Calls,
    Failed,
    Stderr,
}

pub fn clock_ms(t: SystemTime) -> String {
    let dt: chrono::DateTime<chrono::Local> = t.into();
    dt.format("%H:%M:%S%.3f").to_string()
}

fn deadline_for(cmd: &str) -> Option<std::time::Duration> {
    match cmd {
        UNSOLICITED => None,
        "status" | "mods.list" | "plugin.validate" | "logs.tail" | "snapshot" => {
            Some(DEADLINE_READ)
        }
        _ => Some(DEADLINE_MUTATING),
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let accent = app.theme.accent;
    let failed = app.records.iter().filter(|r| r.ok == Some(false)).count();
    let in_flight = app.in_flight();

    // Header: title, backend health, view switch.
    ui.horizontal(|ui| {
        heading(ui, "Activity");
        ui.add_space(theme::S2);
        let tone = match app.health {
            Health::Alive => Tone::Ok,
            Health::Starting => Tone::Active,
            _ => Tone::Bad,
        };
        crate::ui::widgets::dot(ui, tone, accent);
        ui.add(egui::Label::new(RichText::new(app.health.describe()).color(TEXT_DIM)).truncate())
            .on_hover_text(format!(
                "{}\nTransport: {}",
                app.health.describe(),
                app.transport_name
            ));
    });
    ui.add_space(theme::S2);
    ui.horizontal(|ui| {
        let calls = format!("All calls  {}", app.records.len());
        let fails = format!("Failed  {failed}");
        let errs = format!("Backend stderr  {}", app.console.len());
        if let Some(v) = tabs(
            ui,
            app.activity_view,
            &[
                (View::Calls, &calls),
                (View::Failed, &fails),
                (View::Stderr, &errs),
            ],
            accent,
        ) {
            app.activity_view = v;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if in_flight > 0 {
                ui.label(
                    RichText::new(format!("{in_flight} in flight"))
                        .font(theme::medium(theme::FS_12))
                        .color(accent),
                );
            }
        });
    });
    ui.add_space(theme::S3);

    if app.activity_view == View::Stderr {
        stderr_view(app, ui);
        return;
    }

    let rows: Vec<usize> = (0..app.records.len())
        .rev()
        .filter(|&i| {
            app.activity_view == View::Calls
                || app.records.get(i).is_some_and(|r| r.ok == Some(false))
        })
        .collect();
    if rows.is_empty() {
        let s = if app.activity_view == View::Failed {
            "No call has failed in this session."
        } else {
            "No backend calls yet. Reconnect starts the backend and sends status."
        };
        ui.label(RichText::new(s).color(TEXT_DIM));
        return;
    }

    let total_h = ui.available_height();
    let table_h = (total_h * 0.40).clamp(theme::ROW * 4.0, theme::ROW * 10.0);
    calls_table(app, ui, &rows, table_h);
    ui.add_space(theme::S3);
    let sel = app
        .selected_record
        .clone()
        .and_then(|id| app.record(&id).cloned());
    match sel {
        Some(rec) => detail(app, ui, &rec),
        None => {
            ui.label(
                RichText::new("Select a call to see exactly what was sent and what came back.")
                    .color(TEXT_DIM),
            );
        }
    }
}

fn calls_table(app: &mut App, ui: &mut Ui, rows: &[usize], height: f32) {
    let accent = app.theme.accent;
    let now = SystemTime::now();
    let scroll_to = app.activity_scroll_to.take().and_then(|id| {
        rows.iter()
            .position(|&i| app.records.get(i).is_some_and(|r| r.id == id))
    });
    let mut clicked: Option<String> = None;
    let selected = app.selected_record.clone();

    egui::Frame::new()
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(theme::R_CONTROL)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut tb = TableBuilder::new(ui)
                .striped(false)
                .resizable(false)
                .sense(Sense::click())
                .max_scroll_height(height)
                .min_scrolled_height(height)
                .auto_shrink([false, true])
                .cell_layout(Layout::left_to_right(Align::Center))
                .column(Column::exact(96.0))
                .column(Column::remainder().at_least(120.0).clip(true))
                .column(Column::exact(88.0))
                .column(Column::exact(72.0))
                .column(Column::exact(176.0).clip(true));
            if let Some(i) = scroll_to {
                tb = tb.scroll_to_row(i, Some(Align::Center));
            }
            tb.header(28.0, |mut h| {
                for (i, name) in ["Time", "Command", "Result", "Duration", "Code"]
                    .iter()
                    .enumerate()
                {
                    h.col(|ui| {
                        let t = RichText::new(*name)
                            .font(theme::medium(theme::FS_11))
                            .color(TEXT_FAINT);
                        if i == 3 {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(t));
                        } else {
                            ui.add_space(theme::S2);
                            ui.label(t);
                        }
                    });
                }
            })
            .body(|body| {
                body.rows(theme::ROW, rows.len(), |mut row| {
                    let Some(r) = rows.get(row.index()).and_then(|&i| app.records.get(i)) else {
                        return;
                    };
                    row.set_selected(selected.as_deref() == Some(r.id.as_str()));
                    row.col(|ui| {
                        ui.add_space(theme::S2);
                        ui.label(
                            RichText::new(clock_ms(r.t_start))
                                .font(theme::mono(theme::FS_12))
                                .color(TEXT_FAINT),
                        );
                    });
                    row.col(|ui| {
                        ui.add_space(theme::S2);
                        ui.label(
                            RichText::new(&r.cmd)
                                .font(theme::mono(theme::FS_12))
                                .color(TEXT),
                        );
                        if let Some(arg) = request_arg(r) {
                            ui.label(
                                RichText::new(arg)
                                    .font(theme::mono(theme::FS_12))
                                    .color(TEXT_FAINT),
                            );
                        }
                    });
                    row.col(|ui| {
                        ui.add_space(theme::S2);
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(10.0, 10.0), Sense::hover());
                        paint_dot(ui, rect.center(), record_tone(r), accent);
                        let (t, c) = result_label(r, accent);
                        ui.label(RichText::new(t).font(theme::regular(theme::FS_12)).color(c));
                    });
                    row.col(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.add_space(theme::S2);
                            let c = if r.ok.is_none() { accent } else { TEXT_DIM };
                            ui.label(
                                RichText::new(fmt_duration(r.elapsed(now)))
                                    .font(theme::mono(theme::FS_12))
                                    .color(c),
                            );
                        });
                    });
                    row.col(|ui| {
                        ui.add_space(theme::S3);
                        if let Some(code) = &r.error_code {
                            ui.label(
                                RichText::new(code)
                                    .font(theme::mono(theme::FS_12))
                                    .color(DANGER),
                            );
                        }
                    });
                    if row.response().clicked() {
                        clicked = Some(r.id.clone());
                    }
                });
            });
        });
    if let Some(id) = clicked {
        app.selected_record = if app.selected_record.as_deref() == Some(id.as_str()) {
            None
        } else {
            Some(id)
        };
    }
}

/// The one argument worth showing next to the command (id, path, n…).
fn request_arg(r: &ActivityRecord) -> Option<String> {
    let obj = r.request.as_object()?;
    let parts: Vec<String> = obj
        .iter()
        .filter(|(k, _)| k.as_str() != "cmd")
        .map(|(k, v)| match v {
            serde_json::Value::String(s) => format!("{k}={}", short_path(s)),
            other => format!("{k}={other}"),
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join(" "))
}

fn short_path(s: &str) -> &str {
    s.rsplit(['\\', '/']).next().unwrap_or(s)
}

fn result_label(r: &ActivityRecord, accent: Color32) -> (&'static str, Color32) {
    match r.ok {
        None => ("in flight", accent),
        Some(true) => ("ok", TEXT_DIM),
        Some(false) => ("failed", DANGER),
    }
}

fn detail(app: &mut App, ui: &mut Ui, r: &ActivityRecord) {
    let accent = app.theme.accent;
    let now = SystemTime::now();

    // Summary line: what, when, how long, against which deadline.
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = theme::S2;
        crate::ui::widgets::dot(ui, record_tone(r), accent);
        ui.label(
            RichText::new(&r.cmd)
                .font(theme::mono(theme::FS_13))
                .color(TEXT),
        );
        let (t, c) = result_label(r, accent);
        ui.label(RichText::new(t).font(theme::medium(theme::FS_12)).color(c));
        let mut facts = vec![format!("started {}", clock_ms(r.t_start))];
        if let Some(end) = r.t_end {
            facts.push(format!("finished {}", clock_ms(end)));
        }
        let took = fmt_duration(r.elapsed(now));
        match (r.ok, deadline_for(&r.cmd)) {
            (None, Some(d)) => facts.push(format!("{took} so far, deadline {}", fmt_duration(d))),
            _ => facts.push(took),
        }
        ui.label(
            RichText::new(facts.join("  ·  "))
                .font(theme::regular(theme::FS_12))
                .color(TEXT_DIM),
        );
        ui.label(
            RichText::new(format!("id {}", r.id))
                .font(theme::mono(theme::FS_11))
                .color(TEXT_FAINT),
        )
        .on_hover_text("UI-side request id");
    });
    if let Some(e) = &r.error {
        ui.horizontal_wrapped(|ui| {
            chip(ui, &e.code, Some(Tone::Bad), accent);
            ui.add(egui::Label::new(RichText::new(&e.msg).color(TEXT)).selectable(true));
        });
    }
    ui.add_space(theme::S2);

    let request = if r.request.is_null() {
        "(nothing was sent)".to_owned()
    } else {
        pretty(&r.request)
    };
    let response = match (&r.response, r.ok) {
        (Some(v), _) => pretty(v),
        (None, None) => "Waiting for a reply.".to_owned(),
        (None, Some(_)) => "No JSON reply. See raw streams.".to_owned(),
    };
    let raw = raw_text(r);

    let h = (ui.available_height() - 28.0).max(120.0);
    let id = r.id.clone();
    ui.columns(3, |cols| {
        if let [a, b, c] = cols {
            code_pane(a, ("req", &id), "Request", "pretty-printed", &request, h);
            code_pane(b, ("resp", &id), "Response", "pretty-printed", &response, h);
            let sub = if r.ok == Some(false) {
                "failure detail first"
            } else {
                "exact bytes"
            };
            code_pane(c, ("raw", &id), "Raw", sub, &raw, h);
        }
    });
}

fn pretty(v: &serde_json::Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string())
}

/// Exact bytes, labelled. On failure, `error.raw` leads (§7: visible by default).
pub fn raw_text(r: &ActivityRecord) -> String {
    let mut s = String::new();
    let section = |s: &mut String, title: &str, body: &str| {
        if !s.is_empty() {
            s.push('\n');
        }
        s.push_str(&format!("── {title} ──\n"));
        s.push_str(if body.is_empty() { "(empty)" } else { body });
        if !body.ends_with('\n') {
            s.push('\n');
        }
    };
    if let Some(e) = &r.error {
        section(&mut s, &format!("error.raw · {}", e.code), &e.raw);
    }
    section(&mut s, "stdin (sent)", &r.request_raw);
    let out = if r.ok.is_none() && r.stdout_raw.is_empty() {
        "(waiting)"
    } else {
        &r.stdout_raw
    };
    section(&mut s, "stdout (received)", out);
    section(&mut s, "stderr", &r.stderr_raw);
    s
}

fn stderr_view(app: &mut App, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Everything the backend wrote to stderr, as received. Diagnostics only: nothing here is parsed.").color(TEXT_DIM));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.add_enabled(!app.console.is_empty(), egui::Button::new("Copy all")).clicked() {
                let all: String = app.console.iter().map(console_line).collect();
                ui.ctx().copy_text(all);
            }
        });
    });
    ui.add_space(theme::S2);
    if app.console.is_empty() {
        ui.label(RichText::new("The backend has not written to stderr yet.").color(TEXT_FAINT));
        return;
    }
    let mut open: Option<String> = None;
    let h = ui.available_height();
    egui::Frame::new()
        .fill(theme::CODE_BG)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(theme::R_CONTROL)
        .inner_margin(8)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ScrollArea::vertical()
                .max_height(h - 16.0)
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    for c in &app.console {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = theme::S2;
                            ui.label(
                                RichText::new(clock_ms(c.t))
                                    .font(theme::mono(theme::FS_11))
                                    .color(TEXT_FAINT),
                            );
                            let tag = c.cmd.as_deref().unwrap_or("idle");
                            let resp = ui.add(
                                egui::Label::new(
                                    RichText::new(tag)
                                        .font(theme::mono(theme::FS_11))
                                        .color(TEXT_DIM),
                                )
                                .sense(Sense::click()),
                            );
                            if let Some(id) = &c.record_id {
                                if resp
                                    .on_hover_text("Open the call this arrived during")
                                    .clicked()
                                {
                                    open = Some(id.clone());
                                }
                            }
                            ui.add(
                                egui::Label::new(
                                    RichText::new(c.text.trim_end()).monospace().color(TEXT),
                                )
                                .selectable(true),
                            );
                        });
                    }
                });
        });
    if let Some(id) = open {
        app.activity_view = View::Calls;
        app.open_record(&id);
    }
}

fn console_line(c: &ConsoleChunk) -> String {
    format!(
        "{} [{}] {}\n",
        clock_ms(c.t),
        c.cmd.as_deref().unwrap_or("idle"),
        c.text.trim_end()
    )
}
