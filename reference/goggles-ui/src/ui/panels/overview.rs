//! Overview (§3.2). Next step leads: it is the one thing to do, and at
//! 880×620 a third stacked card would sit below the fold.
use crate::app::App;
use crate::backend::protocol::fmt_duration;
use crate::domain::state::AppState;
use crate::domain::status::{Device, FirmwarePin};
use crate::ui::panels::setup;
use crate::ui::panels::drawer::clock;
use crate::ui::theme::{self, TEXT, TEXT_DIM, TEXT_FAINT};
use crate::ui::widgets::primary_action::primary_action;
use crate::ui::widgets::{card, card_frame, fact, kv, unknown, Tone};
use egui::{RichText, Ui};
use std::time::SystemTime;

pub fn show(app: &mut App, ui: &mut Ui) {
    setup::header(app, ui, "Overview");
    ui.add_space(theme::S3);

    next_step(app, ui);
    ui.add_space(theme::S4);

    let wide = ui.available_width() >= 600.0;
    if wide {
        ui.columns(2, |cols| {
            if let [a, b] = cols {
                device_card(app, a);
                platform_card(app, b);
            }
        });
    } else {
        device_card(app, ui);
        ui.add_space(theme::S4);
        platform_card(app, ui);
    }
}

fn text_or_unknown(ui: &mut Ui, v: Option<&String>) {
    match v.filter(|s| !s.is_empty()) {
        Some(s) => {
            ui.add(
                egui::Label::new(RichText::new(s).font(theme::mono(theme::FS_12)).color(TEXT))
                    .selectable(true),
            );
        }
        None => {
            unknown(ui, "status");
        }
    }
}

fn tri_fact(ui: &mut Ui, v: Option<(Tone, &str)>, accent: egui::Color32) {
    match v {
        Some((t, s)) => {
            fact(ui, t, s, accent);
        }
        None => {
            unknown(ui, "status");
        }
    }
}

/// Tone from the verdict alone: a readable build string is never evidence on its own
/// (`docs/FIRMWARE-PIN.md` §2.2). `Unknown` stays faint, `Mismatch` warns.
fn firmware_tone(pin: FirmwarePin) -> Tone {
    match pin {
        FirmwarePin::Match => Tone::Ok,
        FirmwarePin::Mismatch => Tone::Warn,
        FirmwarePin::Unknown => Tone::Unknown,
    }
}

/// The `Firmware` row: the observed build, the pinned build it was graded against, what
/// the headset actually reported when that differs from the pin, and — when the pin is
/// not a match — why both install paths will refuse.
fn firmware_value(ui: &mut Ui, d: Option<&Device>, accent: egui::Color32) {
    let Some(d) = d else {
        unknown(ui, "status");
        return;
    };
    let firmware = &d.firmware;
    let shown = firmware.text(d.build.as_deref());
    let tone = firmware_tone(firmware.pin);
    ui.vertical(|ui| {
        tri_fact(ui, shown.map(|text| (tone, text)), accent);
        if let Some(expected) = firmware.expected.as_deref().filter(|e| !e.is_empty()) {
            ui.label(
                RichText::new(format!("pinned build {expected}"))
                    .font(theme::regular(theme::FS_11))
                    .color(TEXT_FAINT),
            );
        }
        // Verbatim both property readings, so a stale display id and the value the pin
        // was actually graded on can be compared side by side.
        if let Some(observed) = firmware
            .observed
            .as_deref()
            .filter(|o| !o.is_empty() && Some(*o) != firmware.expected.as_deref())
        {
            ui.add(
                egui::Label::new(
                    RichText::new(format!("headset reported {observed}"))
                        .font(theme::regular(theme::FS_11))
                        .color(TEXT_FAINT),
                )
                .truncate(),
            )
            .on_hover_text(observed);
        }
        if let Some(reason) = firmware.refusal() {
            ui.label(
                RichText::new(reason)
                    .font(theme::regular(theme::FS_11))
                    .color(theme::WARN),
            );
        }
    });
}

/// "From status at 11:04:09 · 120 ms · View call": every card names its evidence.
fn source_line(app: &mut App, ui: &mut Ui) {
    let Some(id) = app.live_status().map(|s| s.record_id.clone()) else {
        ui.label(
            RichText::new("Nothing received yet. Established by status.")
                .font(theme::regular(theme::FS_11))
                .color(TEXT_FAINT),
        );
        return;
    };
    let Some(rec) = app.record(&id) else { return };
    let line = format!(
        "From status at {} · {}",
        clock(rec.t_start),
        fmt_duration(rec.elapsed(SystemTime::now()))
    );
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(line)
                .font(theme::regular(theme::FS_11))
                .color(TEXT_FAINT),
        );
        if ui
            .link(RichText::new("View call").font(theme::regular(theme::FS_11)))
            .on_hover_text("Open the request and response this card shows")
            .clicked()
        {
            app.open_record(&id);
        }
    });
}

fn device_card(app: &mut App, ui: &mut Ui) {
    let accent = app.theme.accent;
    let st = app.live_status().map(|s| s.status.clone());
    card(ui, "Device", |ui| {
        let d = st.as_ref().map(|s| &s.device);
        let ses = st.as_ref().map(|s| &s.session);
        let present = d.and_then(|d| d.present);
        kv(ui, "Connection", |ui| {
            tri_fact(
                ui,
                present.map(|p| {
                    if p {
                        (Tone::Ok, "Connected")
                    } else {
                        (Tone::Idle, "Not connected")
                    }
                }),
                accent,
            )
        });
        kv(ui, "Serial", |ui| {
            text_or_unknown(ui, d.and_then(|d| d.serial.as_ref()))
        });
        kv(ui, "Firmware", |ui| firmware_value(ui, d, accent));
        // Session facts mean nothing without a device; show unknown rather than "off".
        let live = present == Some(true);
        kv(ui, "ADB", |ui| {
            tri_fact(
                ui,
                ses.and_then(|s| s.adb).filter(|_| live).map(|a| {
                    if a {
                        (Tone::Ok, "On")
                    } else {
                        (Tone::Warn, "Off")
                    }
                }),
                accent,
            )
        });
        let adb_on = live && ses.and_then(|s| s.adb) == Some(true);
        let uid = ses.and_then(|s| s.uid).filter(|_| adb_on);
        let uid_text = uid.map(|u| {
            if u == 0 {
                "uid 0 · root".to_owned()
            } else {
                format!("uid {u} · not root")
            }
        });
        kv(ui, "User", |ui| {
            tri_fact(
                ui,
                uid.zip(uid_text.as_deref())
                    .map(|(u, t)| (if u == 0 { Tone::Ok } else { Tone::Warn }, t)),
                accent,
            )
        });
        kv(ui, "SELinux", |ui| {
            text_or_unknown(ui, ses.and_then(|s| s.selinux.as_ref()).filter(|_| adb_on))
        });
        kv(ui, "Exec probe", |ui| {
            tri_fact(
                ui,
                ses.and_then(|s| s.exec_probe).filter(|_| adb_on).map(|p| {
                    if p {
                        (Tone::Ok, "Passed")
                    } else {
                        (Tone::Warn, "Failed")
                    }
                }),
                accent,
            )
        });
        ui.add_space(theme::S1);
        source_line(app, ui);
    });
}

fn platform_card(app: &mut App, ui: &mut Ui) {
    let accent = app.theme.accent;
    let st = app.live_status().map(|s| s.status.clone());
    card(ui, "Platform", |ui| {
        let present = st.as_ref().and_then(|s| s.device.present) == Some(true);
        let p = st.as_ref().map(|s| &s.platform).filter(|_| present);
        let version = p
            .and_then(|p| p.version.clone())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "Installed".into());
        kv(ui, "Installed", |ui| {
            tri_fact(
                ui,
                p.and_then(|p| p.installed).map(|i| {
                    if i {
                        (Tone::Ok, version.as_str())
                    } else {
                        (Tone::Warn, "Not installed")
                    }
                }),
                accent,
            )
        });
        kv(ui, "Safe mode", |ui| {
            tri_fact(
                ui,
                p.and_then(|p| p.safe_mode).map(|on| {
                    if on {
                        (Tone::Warn, "On")
                    } else {
                        (Tone::Ok, "Off")
                    }
                }),
                accent,
            )
        });
        kv(ui, "Last boot", |ui| {
            tri_fact(
                ui,
                p.and_then(|p| p.bootcount_pending).map(|b| {
                    if b {
                        (Tone::Bad, "Did not complete")
                    } else {
                        (Tone::Ok, "Completed")
                    }
                }),
                accent,
            )
        });
        ui.add_space(theme::S1);
        source_line(app, ui);
    });
}

/// §3.2 card 3 / §6: one sentence, exactly one primary action.
fn next_step(app: &mut App, ui: &mut Ui) {
    let accent = app.theme.accent;
    let state = app.state();
    card_frame()
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER_STRONG))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new("NEXT STEP")
                    .font(theme::semibold(theme::FS_11))
                    .color(TEXT_FAINT),
            );
            let Some(state) = state else {
                let s = if matches!(app.health, crate::backend::Health::Starting) {
                    "Starting the backend."
                } else {
                    "Waiting for the first status response."
                };
                ui.label(
                    RichText::new(s)
                        .font(theme::regular(theme::FS_15))
                        .color(TEXT_DIM),
                );
                return;
            };
            ui.label(
                RichText::new(state.next_step())
                    .font(theme::regular(theme::FS_15))
                    .color(TEXT),
            );
            if state == AppState::BackendMissing {
                ui.add(
                    egui::Label::new(
                        RichText::new(app.health.describe())
                            .font(theme::mono(theme::FS_12))
                            .color(TEXT_DIM),
                    )
                    .selectable(true),
                );
            }

            setup::feedback(app, ui);
            ui.add_space(theme::S2);

            let action = state.primary();
            let reason = setup::action_reason(app, &state, action);
            if primary_action(ui, action.label(), reason.as_deref(), accent) {
                setup::perform_action(app, action);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::status::Status;
    use serde_json::json;

    fn device(v: serde_json::Value) -> Device {
        Status::from_value(&json!({ "device": v })).device
    }

    #[test]
    fn tone_follows_the_pin_for_all_three_verdicts() {
        assert!(matches!(firmware_tone(FirmwarePin::Match), Tone::Ok));
        assert!(matches!(firmware_tone(FirmwarePin::Mismatch), Tone::Warn));
        assert!(matches!(firmware_tone(FirmwarePin::Unknown), Tone::Unknown));
    }

    #[test]
    fn match_shows_expected_and_no_refusal() {
        let d = device(json!({"build": "v01.00.1600",
            "firmware": {"pin": "match", "expected": "1600"}}));
        assert_eq!(d.firmware.expected.as_deref(), Some("1600"));
        assert_eq!(d.firmware.refusal(), None);
    }

    #[test]
    fn mismatch_and_unknown_name_the_expected_build_in_the_refusal() {
        for (pin, needle) in [
            ("mismatch", "does not match the pinned 1600 build"),
            ("unknown", "must be observed before a write"),
        ] {
            let d = device(json!({"build": "V01.02.0300",
                "firmware": {"pin": pin, "expected": "1600"}}));
            let why = d.firmware.refusal().unwrap_or_default();
            assert!(why.contains(needle), "{pin}: {why}");
        }
    }

    #[test]
    fn absent_firmware_object_is_unknown_with_a_refusal_never_a_match() {
        let d = device(json!({"build": "v01.00.1600"}));
        assert_eq!(d.firmware.pin, FirmwarePin::Unknown);
        assert_eq!(d.build_incremental, None);
        assert!(matches!(firmware_tone(d.firmware.pin), Tone::Unknown));
        assert!(d.firmware.refusal().is_some());
    }
}
