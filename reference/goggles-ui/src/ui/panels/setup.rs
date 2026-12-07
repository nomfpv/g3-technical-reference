//! The Setup route: the six-step preparation path, the boot-recovery card, and the
//! `PrimaryAction` → `App` mapping. It never dispatches a mutating request directly —
//! every one goes through `App::ask_confirmation`, which arms the typed confirmation.
//! `BootcountPending` is off-path (`rank` returns `None`) so it draws a recovery card,
//! and with no status at all nothing is Current or Done.
use crate::app::{App, Failure, Route};
use crate::backend::protocol::{fmt_duration, Request};
use crate::domain::state::{gate, pin_refusal, AppState, Mutation, PrimaryAction};
use crate::domain::status::Firmware;
use crate::ui::panels::central::heading;
use crate::ui::theme::{self, TEXT_DIM};
use crate::ui::widgets::{card, chip, fact, primary_action::primary_action, Tone};
use egui::{RichText, Ui};
use std::time::SystemTime;
pub(super) fn header(app: &App, ui: &mut Ui, title: &str) {
    let accent = app.theme.accent;
    ui.horizontal(|ui| {
        heading(ui, title);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let (tone, text) = match app.state() {
                Some(AppState::Ready) => (Tone::Ok, AppState::Ready.title()),
                Some(AppState::BackendMissing) | Some(AppState::BootcountPending) => {
                    (Tone::Bad, app.state().map_or("", |s| s.title()))
                }
                Some(s) => (Tone::Warn, s.title()),
                None => (Tone::Unknown, "Waiting for status"),
            };
            let hover = app
                .state()
                .map_or("No status received yet".to_owned(), |s| {
                    format!("State {} · {}", s.index(), s.name())
                });
            fact(ui, tone, text, accent).on_hover_text(hover);
        });
    });
}
pub(super) fn feedback(app: &mut App, ui: &mut Ui) {
    let accent = app.theme.accent;
    // In-flight mutation: live elapsed, no invented progress.
    if let Some(busy) = app.busy {
        if let Some(r) = app
            .records
            .iter()
            .rev()
            .find(|r| r.ok.is_none() && r.cmd == busy)
        {
            ui.label(
                RichText::new(format!(
                    "{busy} in flight · {}",
                    fmt_duration(r.elapsed(SystemTime::now()))
                ))
                .color(TEXT_DIM),
            );
        }
    }
    if let Some(Failure { error, record_id }) = app.primary_failure.clone() {
        ui.horizontal_wrapped(|ui| {
            chip(ui, &error.code, Some(Tone::Bad), accent);
            ui.label(RichText::new(&error.msg).color(TEXT_DIM));
            if let Some(id) = record_id {
                if ui.link("Raw output").clicked() {
                    app.open_record(&id);
                }
            }
        });
    }
}
pub fn perform_action(app: &mut App, action: PrimaryAction) {
    match action {
        PrimaryAction::Reconnect => app.reconnect(),
        PrimaryAction::Rescan | PrimaryAction::ReVerify => app.refresh_status(),
        PrimaryAction::Acknowledge => app.boot_acked = true,
        PrimaryAction::AddPlugins => app.route = crate::app::Route::Plugins,
        PrimaryAction::InstallPlatform => {
            let local =
                (!app.controls.platform_dir.is_empty()).then(|| app.controls.platform_dir.clone());
            app.ask_confirmation(
                Request::PlatformInstall {
                    confirm: String::new(),
                    local,
                },
                "install",
                "Install the local platform files on the goggles",
            );
        }
    }
}
pub fn action_reason(app: &App, state: &AppState, action: PrimaryAction) -> Option<String> {
    refusal_chain(
        *state,
        app.health.alive(),
        &app.health.describe(),
        app.busy,
        app.live_status().map(|s| &s.status.device.firmware),
        action,
    )
}

/// The button's reason chain, without an `App` so every verdict is testable.
///
/// State gate (`domain::state::gate`) first, then the firmware pin for installation, then backend
/// health for the read-only actions, then busy. `primary_action`
/// (`widgets/primary_action.rs`) enables the button exactly when this returns `None`, and
/// `App::dispatch` re-runs both hard gates, so arming the confirmation by hand cannot
/// get a refused install onto the wire either.
fn refusal_chain(
    state: AppState,
    alive: bool,
    down: &str,
    busy: Option<&'static str>,
    firmware: Option<&Firmware>,
    action: PrimaryAction,
) -> Option<String> {
    let gate_reason = match action {
        PrimaryAction::InstallPlatform => {
            let mutation = Mutation::PlatformInstall;
            gate(mutation, Some(state)).err().map(str::to_owned).or_else(|| {
                pin_refusal(firmware, mutation)
            })
        }
        PrimaryAction::Rescan | PrimaryAction::ReVerify if !alive => Some(down.to_owned()),
        _ => None,
    };
    gate_reason.or_else(|| {
        busy.filter(|_| action != PrimaryAction::Acknowledge)
            .map(|b| format!("Waiting for {b}"))
    })
}

/// The six on-path states, in the order the Setup screen draws them.
pub const STEPS: [(&str, AppState); 6] = [
    ("Backend running", AppState::BackendMissing),
    ("Goggles connected", AppState::NoDevice),
    ("ADB reachable", AppState::NoAdb),
    ("Privileges verified", AppState::NoPrivilege),
    ("Mod platform installed", AppState::NoPlatform),
    ("Ready for plugins", AppState::Ready),
];

/// Position of `state` on the Setup path. `BootcountPending` is off-path: it
/// renders its own recovery card instead of a step, so it has no rank.
pub fn rank(state: AppState) -> Option<usize> {
    STEPS.iter().position(|(_, s)| *s == state)
}

/// How a step draws relative to the current one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepStatus {
    Done,
    Current,
    Pending,
}

/// `None` rank = no status received yet: nothing is current, nothing is done.
pub fn step_status(rank: Option<usize>, index: usize) -> StepStatus {
    match rank {
        Some(r) if r > index => StepStatus::Done,
        Some(r) if r == index => StepStatus::Current,
        _ => StepStatus::Pending,
    }
}
pub fn show(app: &mut App, ui: &mut Ui) {
    header(app, ui, "Setup");
    ui.label("Follow the current step to prepare your goggles for plugins.");
    let state = app.state();
    if state == Some(AppState::BootcountPending) {
        card(ui, "Boot recovery", |ui| {
            ui.label("The previous boot did not complete.");
            let reason = gate(Mutation::Recover, state)
                .err()
                .map(str::to_owned)
                .or_else(|| app.busy.map(|cmd| format!("Waiting for {cmd}")));
            if primary_action(ui, "Recover", reason.as_deref(), app.theme.accent) {
                app.ask_confirmation(Request::PlatformRecover{confirm:String::new()},"recover","Clear the crash counter so mods can be enabled again after a crash-forced safe mode");
            }
            if ui.link("Review logs").clicked() {
                app.route = Route::Logs;
            }
            super::controls::failure(app, ui, "platform.recover");
        });
    }
    let rank = state.and_then(rank);
    let mut previous = None;
    for (i, (title, stage)) in STEPS.iter().enumerate() {
        let status = step_status(rank, i);
        ui.horizontal_top(|ui| {
            let (rect, _) =
                ui.allocate_exact_size(egui::Vec2::splat(theme::S6), egui::Sense::hover());
            let center = rect.center();
            let radius = theme::S3;
            let offset = egui::vec2(0., radius);
            if let Some(prev) = previous {
                ui.painter().line_segment(
                    [prev, center - offset],
                    egui::Stroke::new(1.0_f32, theme::BORDER),
                );
            }
            previous = Some(center + offset);
            let current = status == StepStatus::Current;
            let done = status == StepStatus::Done;
            let color = if current {
                app.theme.accent
            } else if done {
                theme::STEP_DONE
            } else {
                theme::STEP_PENDING
            };
            ui.painter().circle(
                center,
                radius,
                if done {
                    color
                } else {
                    egui::Color32::TRANSPARENT
                },
                egui::Stroke::new(1.0_f32, color),
            );
            ui.painter().text(
                center,
                egui::Align2::CENTER_CENTER,
                if done {
                    "✓".to_owned()
                } else {
                    (i + 1).to_string()
                },
                theme::medium(theme::FS_12),
                if current || done {
                    theme::TEXT
                } else {
                    theme::TEXT_FAINT
                },
            );
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(*title)
                        .font(theme::semibold(theme::FS_15))
                        .color(if current { theme::TEXT } else { TEXT_DIM }),
                );
                if current {
                    if *stage == AppState::NoAdb {
                        ui.label(stage.next_step());
                    }
                    feedback(app, ui);
                    let action = stage.primary();
                    let reason = action_reason(app, stage, action);
                    if primary_action(ui, action.label(), reason.as_deref(), app.theme.accent) {
                        perform_action(app, action);
                    }
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::state::ALL_STATES;
    use crate::domain::status::FirmwarePin;

    fn pinned(pin: FirmwarePin, observed: Option<&str>) -> Firmware {
        Firmware {
            pin,
            expected: Some("1600".into()),
            observed: observed.map(str::to_owned),
        }
    }

    /// `primary_action` (widgets/primary_action.rs) draws the button enabled iff the
    /// reason is `None`, so this chain *is* the button's enabled/disabled state.
    fn install_button(firmware: Option<&Firmware>) -> Option<String> {
        refusal_chain(
            AppState::Ready,
            true,
            "Backend is running",
            None,
            firmware,
            PrimaryAction::InstallPlatform,
        )
    }

    #[test]
    fn install_button_is_enabled_on_a_matching_pin() {
        let firmware = pinned(FirmwarePin::Match, Some("V01.00.1600"));
        assert_eq!(install_button(Some(&firmware)), None);
    }

    #[test]
    fn install_button_refuses_a_mismatch_with_the_pins_own_sentence() {
        let firmware = pinned(FirmwarePin::Mismatch, Some("V01.02.0300"));
        assert_eq!(
            install_button(Some(&firmware)).as_deref(),
            Some("Device firmware does not match the pinned 1600 build: V01.02.0300")
        );
    }

    #[test]
    fn install_button_refuses_an_unknown_pin() {
        let firmware = pinned(FirmwarePin::Unknown, None);
        assert_eq!(
            install_button(Some(&firmware)).as_deref(),
            Some("Device firmware is unknown; the pinned 1600 build must be observed before a write")
        );
        // No firmware reading at all is the same verdict: unknown, never a pass.
        assert_eq!(
            install_button(None).as_deref(),
            Some("Device firmware is unknown; the pinned build must be observed before a write")
        );
    }

    #[test]
    fn the_state_gate_still_speaks_first() {
        let firmware = pinned(FirmwarePin::Mismatch, None);
        let reason = refusal_chain(
            AppState::NoDevice,
            true,
            "Backend is running",
            None,
            Some(&firmware),
            PrimaryAction::InstallPlatform,
        )
        .expect("a reason");
        assert_eq!(reason, AppState::NoDevice.block_reason());
    }

    #[test]
    fn adb_reverification_is_available_on_a_mismatched_firmware() {
        let firmware = pinned(FirmwarePin::Mismatch, Some("V01.02.0300"));
        assert_eq!(
            refusal_chain(
                AppState::NoAdb,
                true,
                "Backend is running",
                None,
                Some(&firmware),
                AppState::NoAdb.primary(),
            ),
            None
        );
    }

    #[test]
    fn rank_covers_every_state() {
        let table = [
            (AppState::BackendMissing, Some(0)),
            (AppState::NoDevice, Some(1)),
            (AppState::NoAdb, Some(2)),
            (AppState::NoPrivilege, Some(3)),
            (AppState::NoPlatform, Some(4)),
            (AppState::Ready, Some(5)),
            (AppState::BootcountPending, None),
        ];
        for (state, want) in table {
            assert_eq!(rank(state), want, "rank of {}", state.name());
        }
        assert_eq!(table.len(), ALL_STATES.len(), "a state is missing from the table");
    }

    #[test]
    fn step_status_at_rank_two() {
        assert_eq!(step_status(Some(2), 0), StepStatus::Done);
        assert_eq!(step_status(Some(2), 1), StepStatus::Done);
        assert_eq!(step_status(Some(2), 2), StepStatus::Current);
        assert_eq!(step_status(Some(2), 3), StepStatus::Pending);
        assert_eq!(step_status(Some(2), 5), StepStatus::Pending);
    }

    #[test]
    fn step_status_at_rank_five() {
        assert_eq!(step_status(Some(5), 0), StepStatus::Done);
        assert_eq!(step_status(Some(5), 4), StepStatus::Done);
        assert_eq!(step_status(Some(5), 5), StepStatus::Current);
    }

    #[test]
    fn step_status_without_rank_is_pending() {
        for i in 0..STEPS.len() {
            assert_eq!(step_status(None, i), StepStatus::Pending, "step {i}");
        }
    }

    #[test]
    fn steps_has_six_entries() {
        assert_eq!(STEPS.len(), 6);
    }

    #[test]
    fn steps_titles_are_in_displayed_order() {
        let titles: Vec<&str> = STEPS.iter().map(|(title, _)| *title).collect();
        assert_eq!(
            titles,
            [
                "Backend running",
                "Goggles connected",
                "ADB reachable",
                "Privileges verified",
                "Mod platform installed",
                "Ready for plugins",
            ]
        );
    }

    #[test]
    fn steps_states_match_the_step_they_represent() {
        let states: Vec<AppState> = STEPS.iter().map(|(_, state)| *state).collect();
        assert_eq!(
            states,
            [
                AppState::BackendMissing,
                AppState::NoDevice,
                AppState::NoAdb,
                AppState::NoPrivilege,
                AppState::NoPlatform,
                AppState::Ready,
            ]
        );
        for (i, (_, state)) in STEPS.iter().enumerate() {
            assert_eq!(rank(*state), Some(i), "{} sits at its own step", state.name());
        }
    }

    #[test]
    fn bootcount_pending_is_off_path() {
        assert_eq!(rank(AppState::BootcountPending), None);
        assert!(!STEPS.iter().any(|(_, s)| *s == AppState::BootcountPending));
    }
}
