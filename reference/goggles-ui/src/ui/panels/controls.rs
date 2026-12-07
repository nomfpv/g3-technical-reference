//! Connected control panels. All device work goes through the backend transport.
//! The shared pieces live here too: the send/confirm pair and the typed
//! confirmation modal, which names the consequence and the phrase to type
//! before a mutating request can leave.
//! A failure is shown only against the command that produced it, never globally.
use crate::{
    app::{App, Route},
    backend::{protocol::Request, Source},
    domain::state::pin_refusal,
    ui::theme::{self, DANGER, SUCCESS, TEXT_DIM, WARN},
};
use egui::{RichText, Ui};
use egui_extras::{Column, TableBuilder};
use std::{fs, io, path::Path};

fn heading(ui: &mut Ui, title: &str) {
    super::central::heading(ui, title);
    ui.add_space(8.0);
}
fn enabled(app: &App) -> bool {
    app.health.alive() && app.busy.is_none()
}
fn send(app: &mut App, ui: &mut Ui, label: &str, request: Request) {
    let response = ui.add_enabled(enabled(app), egui::Button::new(label));
    if response.clicked() {
        app.send_control(request);
    }
    if !enabled(app) {
        response.on_hover_text(
            app.busy
                .map_or_else(|| app.health.describe(), |s| format!("Waiting for {s}")),
        );
    }
}
fn confirm_button(
    app: &mut App,
    ui: &mut Ui,
    label: &str,
    request: Request,
    expected: &str,
    consequence: &str,
) {
    // A button that opens a confirmation for a write the pin refuses would only invite a
    // doomed transaction, so it is disabled here with the same sentence the dialog and
    // the backend use (`domain::state::pin_refusal`).
    let pin = request
        .mutation()
        .and_then(|m| pin_refusal(app.live_status().map(|s| &s.status.device.firmware), m));
    let response = ui.add_enabled(enabled(app) && pin.is_none(), egui::Button::new(label));
    if response.clicked() {
        app.ask_confirmation(request, expected, consequence);
    }
    if let Some(reason) = pin {
        response.on_hover_text(reason);
    }
}
pub fn failure(app: &mut App, ui: &mut Ui, cmd: &'static str) {
    if let Some(failure) = app.failures.get(cmd).cloned() {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(&failure.error.code).monospace().color(DANGER));
            ui.label(&failure.error.msg);
            if let Some(id) = failure.record_id {
                if ui.link("Raw output").clicked() {
                    app.open_record(&id);
                }
            }
        });
    }
}
fn operation(app: &App, ui: &mut Ui, cmd: &str) {
    let Some(operation) = app.controls.operation.as_ref().filter(|o| o.cmd == cmd) else {
        return;
    };
    ui.separator();
    if operation.success.is_none() {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label("Waiting for the backend; no step progress has been reported");
        });
    }
    if operation.success == Some(true) && operation.steps.is_empty() {
        ui.label(RichText::new("Completed").color(SUCCESS));
        return;
    }
    let names = if cmd == "plugin.install" {
        &[
            "validated",
            "safe_on",
            "pushed",
            "safe_off",
            "restarted",
            "health_ok",
        ][..]
    } else {
        &[
            "prepared",
            "safe_on",
            "installed",
            "safe_off",
            "restarted",
            "health_ok",
        ][..]
    };
    let mut marked_failure = false;
    for name in names {
        let completed = operation.steps.iter().any(|s| s == name);
        let failed = !completed && operation.success == Some(false) && !marked_failure;
        if failed {
            marked_failure = true;
        }
        let (prefix, color) = if completed {
            ("Done", SUCCESS)
        } else if failed {
            ("Stopped", DANGER)
        } else {
            ("Pending", TEXT_DIM)
        };
        ui.label(
            RichText::new(format!("{prefix}  {name}"))
                .monospace()
                .color(color),
        );
    }
    if let Some(rollback) = &operation.rollback {
        let message = match rollback.safe_mode {
            Some(true) => "Safety compensation confirmed safe mode on",
            Some(false) => "Safe mode is off",
            None => "Safe mode could not be confirmed",
        };
        ui.label(
            RichText::new(message).color(if rollback.safe_mode == Some(true) {
                WARN
            } else {
                DANGER
            }),
        );
        if let Some(code) = &rollback.code {
            ui.monospace(code);
        }
    }
}
pub fn platform(app: &mut App, ui: &mut Ui) {
    heading(ui, "Platform");
    let status = app.live_status().map(|s| s.status.platform.clone());
    ui.label(format!(
        "Installed version: {}",
        status
            .as_ref()
            .and_then(|s| s.version.as_deref())
            .unwrap_or("unknown")
    ));
    ui.label("Offline distribution directory (leave empty for natartos-dist beside the backend)");
    ui.add(egui::TextEdit::singleline(&mut app.controls.platform_dir).desired_width(f32::INFINITY));
    ui.label(RichText::new("Vendor storage must already be writable; installation never remounts or changes security policy").color(TEXT_DIM));
    let local = (!app.controls.platform_dir.is_empty()).then(|| app.controls.platform_dir.clone());
    ui.horizontal_wrapped(|ui| {
        confirm_button(
            app,
            ui,
            "Install platform",
            Request::PlatformInstall {
                confirm: String::new(),
                local,
            },
            "install",
            "Install the local platform files on the goggles",
        );
        confirm_button(
            app,
            ui,
            "Uninstall platform",
            Request::PlatformUninstall {
                confirm: String::new(),
            },
            "uninstall",
            "Remove the platform and plugins from the goggles",
        );
    });
    ui.add_space(16.0);
    ui.label(format!(
        "Safe mode: {}",
        status
            .and_then(|s| s.safe_mode)
            .map_or("unknown", |on| if on { "on" } else { "off" })
    ));
    ui.horizontal_wrapped(|ui| {
        confirm_button(
            app,
            ui,
            "Enter safe mode",
            Request::SafeSet {
                on: true,
                confirm: None,
            },
            "safe-on",
            "Enter safe mode to suppress plugin activation",
        );
        confirm_button(
            app,
            ui,
            "Leave safe mode",
            Request::SafeSet {
                on: false,
                confirm: None,
            },
            "safe-off",
            "Allow installed plugins to run",
        );
        confirm_button(
            app,
            ui,
            "Recover (clear bootcount)",
            Request::PlatformRecover {
                confirm: String::new(),
            },
            "recover",
            "Clear the crash counter so mods can be enabled again after a crash-forced safe mode",
        );
    });
    for command in ["platform.install", "platform.uninstall", "platform.recover", "safe.set"] {
        failure(app, ui, command);
    }
    operation(app, ui, "platform.install");
}
pub fn plugins(app: &mut App, ui: &mut Ui) {
    heading(ui, "Plugins");
    ui.label("Drop .so files or a folder here, or enter a local file path to validate");
    ui.add(
        egui::TextEdit::singleline(&mut app.controls.plugin_path)
            .hint_text("C:\\mods\\plugin.so")
            .desired_width(f32::INFINITY),
    );
    ui.horizontal(|ui| {
        ui.label("Optional SHA-256");
        ui.add(egui::TextEdit::singleline(&mut app.controls.sha256).desired_width(f32::INFINITY));
    });
    let path = app.controls.plugin_path.clone();
    let sha256 = (!app.controls.sha256.is_empty()).then(|| app.controls.sha256.clone());
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(
                app.health.alive() && !path.is_empty(),
                egui::Button::new("Validate file"),
            )
            .clicked()
        {
            app.send_control(Request::PluginValidate { path, sha256 });
        }
        send(app, ui, "Refresh installed plugins", Request::ModsList);
    });
    failure(app, ui, "plugin.validate");
    for (path, report) in app.controls.validations.clone() {
        ui.separator();
        ui.label(RichText::new(&path).monospace());
        if report.valid {
            ui.label(
                RichText::new(format!(
                    "Valid · {} · {} · {}",
                    report.id,
                    report.machine.as_deref().unwrap_or("unknown"),
                    report.abi.as_deref().unwrap_or("unknown")
                ))
                .color(SUCCESS),
            );
            ui.label(format!(
                "Exports: {}",
                report.exports.as_deref().unwrap_or_default().join(", ")
            ));
            ui.label(format!(
                "Descriptor: {}",
                report
                    .has_descriptor
                    .map_or("unknown", |v| if v { "present" } else { "absent" })
            ));
            let request = Request::PluginInstall {
                path: path.clone(),
                safe_mode_first: true,
                confirm: String::new(),
                sha256: (!app.controls.sha256.is_empty()).then(|| app.controls.sha256.clone()),
            };
            confirm_button(
                app,
                ui,
                "Install plugin",
                request,
                &report.id,
                "Install this plugin and restart the goggles display process",
            );
        } else {
            ui.label(
                RichText::new(report.reason_code.as_deref().unwrap_or("Invalid plugin"))
                    .monospace()
                    .color(DANGER),
            );
            if let Some(reason) = report.reason {
                ui.label(reason);
            }
        }
        for warning in report.warnings {
            ui.label(RichText::new(warning).color(WARN));
        }
    }
    failure(app, ui, "plugin.install");
    operation(app, ui, "plugin.install");
    ui.separator();
    heading(ui, "Installed plugins");
    if app.controls.mods.is_empty() {
        ui.label(
            RichText::new("Refresh installed plugins to read the device list").color(TEXT_DIM),
        );
    }
    let mods = app.controls.mods.clone();
    let height = if app.controls.compact { 28.0 } else { 32.0 };
    TableBuilder::new(ui)
        .striped(false)
        .vscroll(false)
        .column(Column::initial(150.0))
        .column(Column::initial(100.0))
        .column(Column::initial(90.0))
        .column(Column::remainder())
        .header(28.0, |mut header| {
            for title in ["Name", "ID", "Enabled", "Device path"] {
                header.col(|ui| {
                    ui.strong(title);
                });
            }
        })
        .body(|mut body| {
            for item in mods {
                body.row(height, |mut row| {
                    row.col(|ui| {
                        ui.label(&item.name);
                    });
                    row.col(|ui| {
                        ui.monospace(&item.id);
                    });
                    row.col(|ui| {
                        if app.busy == Some("mods.set") {
                            ui.spinner();
                        } else if let Some(mut checked) = item.enabled {
                            let request = Request::ModsSet {
                                id: item.id.clone(),
                                enabled: !checked,
                            };
                            let refusal = request.mutation().and_then(|mutation| {
                                crate::domain::state::gate(mutation, app.state())
                                    .err()
                                    .map(str::to_owned)
                                    .or_else(|| pin_refusal(app.live_status().map(|s| &s.status.device.firmware), mutation))
                            });
                            let response = ui
                                .add_enabled(
                                    enabled(app) && refusal.is_none(),
                                    egui::Checkbox::without_text(&mut checked),
                                );
                            if response.changed() {
                                let action = if checked { "Enable" } else { "Disable" };
                                app.ask_confirmation(
                                    request,
                                    &item.id,
                                    &format!("{action} {} for the next plugin load", item.name),
                                );
                            }
                            if let Some(reason) = refusal {
                                response.on_hover_text(reason);
                            }
                        } else {
                            ui.label(RichText::new("unknown").color(TEXT_DIM));
                        }
                    });
                    row.col(|ui| {
                        ui.label(RichText::new(&item.path).monospace());
                    });
                });
            }
        });
    failure(app, ui, "mods.list");
    failure(app, ui, "mods.set");
}
fn export_logs(path: &Path, content: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, content)
}

pub fn logs(app: &mut App, ui: &mut Ui) {
    heading(ui, "Logs");
    ui.horizontal_wrapped(|ui| {
        ui.add(egui::DragValue::new(&mut app.controls.log_count).range(0..=10000));
        send(
            app,
            ui,
            "Read logs",
            Request::LogsTail {
                n: app.controls.log_count,
            },
        );
        ui.checkbox(&mut app.controls.follow_logs, "Follow");
        if ui.button("Jump to live").clicked() {
            app.controls.follow_logs = true;
            app.send_control(Request::LogsTail {
                n: app.controls.log_count,
            });
        }
        if ui.button("Copy all").clicked() {
            ui.ctx().copy_text(
                app.controls
                    .logs
                    .iter()
                    .map(|l| {
                        format!(
                            "{} [{}] {}",
                            l.t.as_deref().unwrap_or("unknown"),
                            l.level,
                            l.msg
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
        }
    });
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut app.controls.export_path)
                .desired_width((ui.available_width() - 100.0).max(100.0)),
        );
        if ui.button("Export logs").clicked() {
            let content = app
                .controls
                .logs
                .iter()
                .map(|l| {
                    format!(
                        "{} [{}] {}",
                        l.t.as_deref().unwrap_or("unknown"),
                        l.level,
                        l.msg
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
            app.controls.notice = Some(
                match export_logs(Path::new(&app.controls.export_path), &content) {
                    Ok(()) => "Logs exported".into(),
                    Err(e) => format!("Could not export logs: {e}"),
                },
            );
        }
    });
    failure(app, ui, "logs.tail");
    if let Some(notice) = &app.controls.notice {
        ui.label(RichText::new(notice).color(TEXT_DIM));
    }
    let logs = &app.controls.logs;
    let row = if app.controls.compact { 28.0 } else { 32.0 };
    let output = egui::ScrollArea::vertical()
        .stick_to_bottom(app.controls.follow_logs)
        .show_rows(ui, row, logs.len(), |ui, range| {
            for i in range {
                if let Some(line) = logs.get(i) {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(line.t.as_deref().unwrap_or("unknown"))
                                .monospace()
                                .color(TEXT_DIM),
                        );
                        ui.label(RichText::new(&line.level).monospace().color(
                            match line.level.as_str() {
                                "error" => DANGER,
                                "warn" => WARN,
                                "info" => SUCCESS,
                                _ => TEXT_DIM,
                            },
                        ));
                        ui.label(RichText::new(&line.msg).monospace());
                    });
                }
            }
        });
    if ui.input(|i| {
        i.smooth_scroll_delta.y > 0.0
            && i.pointer
                .hover_pos()
                .is_some_and(|p| output.inner_rect.contains(p))
    }) {
        app.controls.follow_logs = false;
    }
}
pub fn tools(app: &mut App, ui: &mut Ui) {
    heading(ui, "Tools");
    ui.label("Snapshot destination (PNG, existing files are preserved)");
    ui.add(
        egui::TextEdit::singleline(&mut app.controls.snapshot_path).desired_width(f32::INFINITY),
    );
    send(
        app,
        ui,
        "Capture snapshot",
        Request::Snapshot {
            out: app.controls.snapshot_path.clone(),
        },
    );
    failure(app, ui, "snapshot");
    if let Some(path) = app.controls.snapshot_saved.clone() {
        ui.horizontal_wrapped(|ui| {
            ui.label(&path);
            if ui.button("Reveal in Explorer").clicked() {
                #[cfg(windows)]
                {
                    let _ = std::process::Command::new("explorer.exe")
                        .arg("/select,")
                        .arg(&path)
                        .spawn();
                }
            }
        });
    }
    if let Some(texture) = &app.controls.snapshot {
        ui.add(egui::Image::new(texture).max_width(ui.available_width()));
    }
    ui.separator();
    confirm_button(
        app,
        ui,
        "Reboot goggles",
        Request::Reboot {
            confirm: String::new(),
        },
        "reboot",
        "Reboot the goggles and disconnect this device session",
    );
    failure(app, ui, "reboot");
    ui.label(
        RichText::new("Every call and its exact response are recorded in Activity").color(TEXT_DIM),
    );
}
pub fn settings(app: &mut App, ui: &mut Ui) {
    heading(ui, "Settings");
    ui.label("Backend executable (leave empty for automatic discovery)");
    ui.add(egui::TextEdit::singleline(&mut app.controls.backend_path).desired_width(f32::INFINITY));
    if ui
        .add_enabled(
            app.busy.is_none(),
            egui::Button::new("Apply backend and reconnect"),
        )
        .clicked()
    {
        let path = (!app.controls.backend_path.is_empty())
            .then(|| app.controls.backend_path.clone().into());
        app.switch_source(Source::Process(path));
    }
    let mut rgb = [
        app.theme.accent.r(),
        app.theme.accent.g(),
        app.theme.accent.b(),
    ];
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label("Accent");
        if ui.color_edit_button_srgb(&mut rgb).changed() {
            app.theme.accent = egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
            changed = true;
        }
    });
    changed |= ui
        .add(egui::Slider::new(&mut app.theme.mono_size, 11.0..=15.0).text("Monospace size"))
        .changed();
    changed |= ui
        .checkbox(&mut app.controls.compact, "Compact density")
        .changed();
    ui.checkbox(&mut app.drawer_open, "Open activity drawer");
    if changed {
        theme::apply(ui.ctx(), &app.theme);
        ui.ctx()
            .style_mut(|s| s.spacing.item_spacing.y = if app.controls.compact { 4.0 } else { 8.0 });
    }
    if ui.button("Save settings").clicked() {
        app.save_settings();
    }
    if let Some(notice) = &app.controls.notice {
        ui.label(RichText::new(notice).color(TEXT_DIM));
    }
    ui.separator();
    ui.label("toolya — https://toolya.dev");
}
pub fn confirmation(app: &mut App, ctx: &egui::Context) {
    let Some(mut pending) = app.controls.confirmation.take() else {
        return;
    };
    // The verdict gate, applied where the write would actually leave: a typed phrase and
    // a live backend are not enough if the headset is not on the pinned build. Same
    // sentence, same rule as the button and as `dispatch::firmware_requirement`.
    let pin = pending
        .request
        .mutation()
        .and_then(|m| pin_refusal(app.live_status().map(|s| &s.status.device.firmware), m));
    let mut close = false;
    let mut submit = false;
    egui::Modal::new(egui::Id::new("device-confirmation")).show(ctx, |ui| {
        ui.set_max_width(480.0);
        ui.strong(&pending.title);
        ui.label(format!("Type exactly {} to continue", pending.expected));
        ui.add(egui::TextEdit::singleline(&mut pending.typed).desired_width(f32::INFINITY));
        ui.horizontal(|ui| {
            if ui.button("Cancel").clicked() {
                close = true;
            }
            if ui
                .add_enabled(
                    pending.typed == pending.expected && enabled(app) && pin.is_none(),
                    egui::Button::new(format!("Confirm {}", pending.request.cmd())).fill(DANGER),
                )
                .clicked()
            {
                submit = true;
            }
        });
        if let Some(reason) = &pin {
            ui.label(
                RichText::new(reason)
                    .font(theme::regular(theme::FS_11))
                    .color(WARN),
            );
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }
    });
    if submit {
        app.send_control(pending.request.confirmed(pending.typed));
    } else if !close {
        app.controls.confirmation = Some(pending);
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    match app.route {
        Route::Platform => platform(app, ui),
        Route::Plugins => plugins(app, ui),
        Route::Logs => logs(app, ui),
        Route::Tools => tools(app, ui),
        Route::Settings => settings(app, ui),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_export_creates_parents_and_writes_the_selected_path() {
        let root = std::env::temp_dir().join(format!("g3workbench-export-{}", uuid::Uuid::new_v4()));
        let default_path = root.join("g3workbench/logs/g3workbench.log");
        let custom_path = root.join("custom folder/selected.log");
        assert!(!root.exists());

        export_logs(&default_path, "first entry").unwrap();
        export_logs(&custom_path, "second entry").unwrap();
        assert_eq!(fs::read_to_string(default_path).unwrap(), "first entry");
        assert_eq!(fs::read_to_string(custom_path).unwrap(), "second entry");
        fs::remove_dir_all(root).unwrap();
    }
}
