//! Status strip (§3.1) and the boot-count banner (§9.1).
//! The strip is a brand block with the backend-health dot, six graded cells —
//! device, build, ADB, privilege, platform, safe mode — and a reconnect action.
//! Each cell is graded from the last status reply; with no device the session
//! and platform fields grade idle rather than warn.
use crate::app::{App, Route};
use crate::domain::status::{FirmwarePin, Status};
use crate::ui::theme::{self, BORDER, DANGER, SURFACE, TEXT};
use crate::ui::widgets::status_cell::{status_cell, Tri};
use crate::ui::widgets::{galley_trunc, paint_dot, Tone};
use egui::{Frame, Margin, Pos2, Rect, RichText, Stroke, TopBottomPanel};

/// Six cells. A missing field is unknown. Without a device the session and
/// platform fields describe nothing, so they render neutral, not as warnings.
pub fn cells(st: Option<&Status>) -> [(&'static str, Tri); 6] {
    let Some(st) = st else {
        return [
            ("Device", Tri::Unknown),
            ("Build", Tri::Unknown),
            ("ADB", Tri::Unknown),
            ("Privilege", Tri::Unknown),
            ("Platform", Tri::Unknown),
            ("Safe mode", Tri::Unknown),
        ];
    };
    let present = st.device.present;
    let grade = |good: bool, ok: String, warn: String| -> Tri {
        match (present, good) {
            (Some(false), true) => Tri::Idle(ok),
            (Some(false), false) => Tri::Idle(warn),
            (_, true) => Tri::Ok(ok),
            (_, false) => Tri::Warn(warn),
        }
    };
    let device = match present {
        Some(true) => Tri::Ok(
            st.device
                .serial
                .clone()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "present".into()),
        ),
        Some(false) => Tri::Idle("Not connected".into()),
        None => Tri::Unknown,
    };
    // The verdict decides the tone, never the string: a display id can be a staged
    // update's leftover, so a bare value may not paint this cell green
    // (`docs/FIRMWARE-PIN.md` §2.2). Only `Match` reaches `Tri::Ok`.
    let firmware = &st.device.firmware;
    let shown = firmware.text(st.device.build.as_deref());
    let build = match firmware.pin {
        FirmwarePin::Match => Tri::Ok(shown.unwrap_or("pinned build").to_owned()),
        FirmwarePin::Mismatch => Tri::Warn(shown.unwrap_or("not the pinned build").to_owned()),
        FirmwarePin::Unknown => Tri::Unknown,
    };
    let adb = st
        .session
        .adb
        .map_or(Tri::Unknown, |a| grade(a, "on".into(), "off".into()));
    let privilege = match (st.session.uid, st.session.exec_probe) {
        (Some(uid), Some(probe)) => {
            let ok = uid == 0 && probe;
            let warn = if uid != 0 {
                format!("uid {uid}")
            } else {
                "no exec".to_owned()
            };
            grade(ok, "root".to_owned(), warn)
        }
        _ => Tri::Unknown,
    };
    let platform = match st.platform.installed {
        Some(i) => {
            let v = st
                .platform
                .version
                .clone()
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| "installed".into());
            grade(i, v, "not installed".into())
        }
        None => Tri::Unknown,
    };
    let safe = st
        .platform
        .safe_mode
        .map_or(Tri::Unknown, |on| grade(!on, "off".into(), "on".into()));
    [
        ("Device", device),
        ("Build", build),
        ("ADB", adb),
        ("Privilege", privilege),
        ("Platform", platform),
        ("Safe mode", safe),
    ]
}

/// The full received values behind each cell, for its hover text.
fn details(st: Option<&Status>) -> [String; 6] {
    let Some(st) = st else {
        return Default::default();
    };
    let b = |v: Option<bool>| v.map_or("not received".to_owned(), |b| b.to_string());
    let s = |v: &Option<String>| {
        v.clone()
            .map_or("not received".to_owned(), |s| format!("{s:?}"))
    };
    [
        format!(
            "device.present = {}
device.serial = {}",
            b(st.device.present),
            s(&st.device.serial)
        ),
        format!(
            "device.build = {}\ndevice.build_incremental = {}\ndevice.firmware.pin = {}\ndevice.firmware.expected = {}\ndevice.firmware.observed = {}",
            s(&st.device.build),
            s(&st.device.build_incremental),
            st.device.firmware.pin.name(),
            s(&st.device.firmware.expected),
            s(&st.device.firmware.observed)
        ),
        format!("session.adb = {}", b(st.session.adb)),
        format!(
            "session.uid = {}
session.exec_probe = {}
session.selinux = {}",
            st.session
                .uid
                .map_or("not received".to_owned(), |u| u.to_string()),
            b(st.session.exec_probe),
            s(&st.session.selinux)
        ),
        format!(
            "platform.installed = {}
platform.version = {}",
            b(st.platform.installed),
            s(&st.platform.version)
        ),
        format!("platform.safe_mode = {}", b(st.platform.safe_mode)),
    ]
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    let accent = app.theme.accent;
    TopBottomPanel::top("strip")
        .exact_height(theme::STRIP_H)
        .resizable(false)
        .frame(Frame::new().fill(SURFACE))
        .show(ctx, |ui| {
            let full = ui.max_rect();
            let reconnect_w = 104.0;

            // Brand block, aligned with the rail.
            // Aligned with the rail when there is room; narrower on small windows so values fit.
            let brand_w = if full.width() < 1000.0 {
                128.0
            } else {
                theme::RAIL_W
            };
            let brand = Rect::from_min_size(full.min, egui::vec2(brand_w, full.height()));
            let tone = match &app.health {
                crate::backend::Health::Alive => Tone::Ok,
                crate::backend::Health::Starting => Tone::Active,
                _ => Tone::Bad,
            };
            paint_dot(
                ui,
                Pos2::new(brand.left() + theme::S4 + 4.0, brand.center().y),
                tone,
                accent,
            );
            let g = galley_trunc(
                ui,
                crate::APP_NAME,
                theme::semibold(theme::FS_13),
                TEXT,
                brand.width() - 40.0,
            );
            ui.painter().galley(
                Pos2::new(
                    brand.left() + theme::S4 + 16.0,
                    brand.center().y - g.size().y / 2.0,
                ),
                g,
                TEXT,
            );
            ui.interact(brand, egui::Id::new("brand"), egui::Sense::hover())
                .on_hover_text(app.health.describe());
            ui.painter().vline(
                brand.right() - 0.5,
                full.y_range(),
                Stroke::new(1.0_f32, BORDER),
            );

            // Six cells share the remaining width.
            let snap = app.live_status().cloned();
            let evidence = snap.as_ref().map(|s| s.record_id.clone());
            let cells_w = (full.width() - brand_w - reconnect_w).max(0.0);
            let w = cells_w / 6.0;
            let det = details(snap.as_ref().map(|s| &s.status));
            for (i, (label, tri)) in cells(snap.as_ref().map(|s| &s.status)).iter().enumerate() {
                let r = Rect::from_min_size(
                    Pos2::new(brand.right() + w * i as f32, full.top()),
                    egui::vec2(w, full.height()),
                );
                let resp = status_cell(
                    ui,
                    r,
                    label,
                    tri,
                    det.get(i).map_or("", String::as_str),
                    evidence.is_some() && *tri != Tri::Unknown,
                    accent,
                );
                if resp.clicked() {
                    if let Some(id) = &evidence {
                        app.open_record(id);
                    }
                }
            }

            // Reconnect: explicit, never automatic (§2).
            let rr =
                Rect::from_min_max(Pos2::new(full.right() - reconnect_w, full.top()), full.max)
                    .shrink2(egui::vec2(theme::S3, theme::S3));
            let reason = app
                .busy
                .map(|b| format!("Waiting for {b}. Reconnecting would abandon it"));
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(rr)
                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
            );
            if crate::ui::widgets::primary_action::gated_button(
                &mut child,
                "Reconnect",
                reason.as_deref(),
            ) {
                app.reconnect();
            }
        });

    if app.bootcount_banner() {
        TopBottomPanel::top("banner")
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(theme::tint(DANGER, 0.12))
                    .stroke(Stroke::new(1.0_f32, theme::tint(DANGER, 0.6)))
                    .inner_margin(Margin::symmetric(24, 12)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = theme::S3;
                    let text_w = (ui.available_width() - 220.0).max(200.0);
                    ui.allocate_ui(egui::vec2(text_w, 40.0), |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            ui.label(RichText::new("The last boot did not complete. ").font(theme::semibold(theme::FS_13)).color(TEXT));
                            ui.label(
                                RichText::new("The device fell back to stock. A plugin installed on the previous run is the likely cause. Review the logs before installing anything else.")
                                    .color(TEXT),
                            );
                        });
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Acknowledge").on_hover_text("Clears this banner for this session only. Sends nothing to the device.").clicked() {
                            app.boot_acked = true;
                        }
                        if ui.button("Open logs").clicked() {
                            app.route = Route::Logs;
                        }
                    });
                });
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The strip's `Build` cell (index 1), graded from a `status` payload.
    fn build_cell(device: serde_json::Value) -> Tri {
        let st = Status::from_value(&json!({ "device": device }));
        cells(Some(&st))[1].1.clone()
    }

    #[test]
    fn build_cell_is_green_only_on_a_matching_pin() {
        assert_eq!(
            build_cell(json!({
                "build": "v01.00.1600",
                "firmware": {"pin": "match", "expected": "1600", "observed": "x"}
            })),
            Tri::Ok("v01.00.1600".into())
        );
        // The same string that used to paint green, now amber because the pin says so.
        assert_eq!(
            build_cell(json!({
                "build": "V01.02.0300",
                "firmware": {"pin": "mismatch", "expected": "1600", "observed": "x"}
            })),
            Tri::Warn("V01.02.0300".into())
        );
        assert_eq!(
            build_cell(json!({
                "build": "V01.02.0300",
                "firmware": {"pin": "unknown", "expected": "1600", "observed": "unreadable"}
            })),
            Tri::Unknown
        );
    }

    #[test]
    fn build_cell_cannot_go_green_on_the_string_alone() {
        // The pre-verdict bug: any non-empty build painted this cell green.
        for build in ["v01.00.1600", "V01.02.0300", "00.04.02.02"] {
            assert_eq!(build_cell(json!({ "build": build })), Tri::Unknown, "{build}");
            assert_eq!(
                build_cell(json!({ "build": build, "firmware": {"expected": "1600"} })),
                Tri::Unknown,
                "{build}"
            );
        }
    }

    #[test]
    fn build_cell_never_greens_a_mismatch_even_without_a_string() {
        assert_eq!(
            build_cell(json!({ "firmware": {"pin": "mismatch", "expected": "1600"} })),
            Tri::Warn("not the pinned build".into())
        );
    }

    #[test]
    fn no_status_grades_every_cell_unknown() {
        for (_, tri) in cells(None) {
            assert_eq!(tri, Tri::Unknown);
        }
    }

    #[test]
    fn hover_detail_names_the_verdict_and_both_properties() {
        let st = Status::from_value(&json!({
            "device": {
                "build": "V01.02.0300",
                "build_incremental": "29020",
                "firmware": {
                    "pin": "mismatch",
                    "expected": "1600",
                    "observed": "ro.build.display.id=\"V01.02.0300\""
                }
            }
        }));
        let detail = &details(Some(&st))[1];
        assert!(detail.contains("device.firmware.pin = mismatch"), "{detail}");
        assert!(detail.contains("device.build_incremental = \"29020\""), "{detail}");
        assert!(detail.contains("expected = \"1600\""), "{detail}");
    }
}
