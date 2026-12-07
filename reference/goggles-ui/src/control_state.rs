//! Operator-side control state: the armed typed `Confirmation`, the in-flight
//! `Operation` (steps, terminal flag, rollback) and the `Controls` bundle the panels
//! read. Plain data — no methods, no I/O, no backend call.
//! A confirmation is only a request once a panel passes it to `Request::confirmed`, and
//! the gate is exact equality; step progress is membership in `steps`, never a prefix.
use crate::backend::protocol::{Request, Rollback};
use crate::domain::control::{LogEntry, ModEntry, Validation};
use std::collections::BTreeMap;
pub struct Confirmation {
    pub request: Request,
    pub expected: String,
    pub typed: String,
    pub title: String,
}
pub struct Operation {
    pub cmd: &'static str,
    pub steps: Vec<String>,
    pub success: Option<bool>,
    pub rollback: Option<Rollback>,
}
pub struct Controls {
    pub mods: Vec<ModEntry>,
    pub validations: BTreeMap<String, Validation>,
    pub logs: Vec<LogEntry>,
    pub plugin_path: String,
    pub sha256: String,
    pub platform_dir: String,
    pub snapshot_path: String,
    pub export_path: String,
    pub backend_path: String,
    pub confirmation: Option<Confirmation>,
    pub operation: Option<Operation>,
    pub follow_logs: bool,
    pub log_count: u32,
    pub snapshot: Option<egui::TextureHandle>,
    pub snapshot_saved: Option<String>,
    pub compact: bool,
    pub notice: Option<String>,
}
impl Default for Controls {
    fn default() -> Self {
        Self {
            mods: Vec::new(),
            validations: BTreeMap::new(),
            logs: Vec::new(),
            plugin_path: String::new(),
            sha256: String::new(),
            platform_dir: String::new(),
            snapshot_path: std::env::current_dir()
                .unwrap_or_default()
                .join("snapshot.png")
                .to_string_lossy()
                .into_owned(),
            export_path: std::env::var_os("LOCALAPPDATA")
                .filter(|root| !root.is_empty())
                .map(std::path::PathBuf::from)
                .unwrap_or_else(std::env::temp_dir)
                .join(crate::APP_NAME)
                .join("logs")
                .join("g3workbench.log")
                .to_string_lossy()
                .into_owned(),
            backend_path: String::new(),
            confirmation: None,
            operation: None,
            follow_logs: false,
            log_count: 200,
            snapshot: None,
            snapshot_saved: None,
            compact: false,
            notice: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // This module is plain data: it has no methods. Every rule the ticket asks about
    // is enforced by a call site elsewhere, so each test pins the struct contract
    // *and* the rule that call site applies, naming the site in a comment. Where
    // current behaviour looks wrong, the comment says so instead of the test
    // asserting the "fixed" version.

    // ---------- fixtures ----------

    fn confirmation(expected: &str, typed: &str) -> Confirmation {
        Confirmation {
            request: Request::Reboot {
                confirm: String::new(),
            },
            expected: expected.to_owned(),
            typed: typed.to_owned(),
            title: "Reboot the goggles".to_owned(),
        }
    }

    /// The confirm-button predicate, copied from
    /// `ui::panels::controls::confirmation` (`pending.typed == pending.expected`).
    /// The real one is inline inside an egui closure, so a unit test cannot reach
    /// it; this mirrors it to document exactly what the UI accepts.
    fn accepts(pending: &Confirmation) -> bool {
        pending.typed == pending.expected
    }

    fn operation(cmd: &'static str) -> Operation {
        // The shape `App::send_control` (app.rs) produces when a transaction starts.
        Operation {
            cmd,
            steps: Vec::new(),
            success: None,
            rollback: None,
        }
    }

    /// `App::control_result`, `Ok(data)` branch: steps come from `data.steps`, and an
    /// absent or unparseable field collapses to an empty list.
    fn steps_from_envelope(data: &serde_json::Value) -> Vec<String> {
        data.get("steps")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default()
    }

    /// The panel renders a canonical checklist and marks an entry done when the
    /// reported list *contains* it: membership, not order, not position.
    fn step_done(operation: &Operation, name: &str) -> bool {
        operation.steps.iter().any(|s| s == name)
    }

    const PLUGIN_STEPS: [&str; 6] = [
        "validated",
        "safe_on",
        "pushed",
        "safe_off",
        "restarted",
        "health_ok",
    ];

    // ---------- Confirmation ----------

    #[test]
    fn confirmation_starts_untouched_and_keeps_the_expected_word_verbatim() {
        // `App::ask_confirmation` builds this with `typed` empty, so the operator has
        // to type the word from scratch and a stale value cannot pre-arm the button.
        let pending = confirmation("install", "");
        assert_eq!(pending.typed, "");
        assert_eq!(pending.expected, "install");
        assert_eq!(pending.title, "Reboot the goggles");
        // The word is stored as handed in: no case folding, no trimming, no padding.
        assert_eq!(confirmation("  Install Me  ", "").expected, "  Install Me  ");
    }

    #[test]
    fn confirmation_accepts_only_an_exact_match() {
        assert!(accepts(&confirmation("install", "install")));

        // Case matters: the operator types a shaped request, not a guess.
        assert!(!accepts(&confirmation("install", "Install")));
        assert!(!accepts(&confirmation("install", "INSTALL")));

        // No trimming on either side.
        assert!(!accepts(&confirmation("install", " install")));
        assert!(!accepts(&confirmation("install", "install ")));
        assert!(!accepts(&confirmation(" install", "install")));
        assert!(!accepts(&confirmation("install", "install\n")));

        // No prefix, suffix or substring credit.
        assert!(!accepts(&confirmation("install", "instal")));
        assert!(!accepts(&confirmation("install", "installx")));
        assert!(!accepts(&confirmation("install", "xinstall")));
    }

    #[test]
    fn confirmation_rejects_an_empty_typed_word() {
        assert!(!accepts(&confirmation("install", "")));
        assert!(!accepts(&confirmation("reboot", "")));
    }

    #[test]
    fn confirmation_with_an_empty_expected_word_is_pre_armed() {
        // Current behaviour, and arguably a bug: `"" == ""` holds, so a dialog opened
        // with `expected == ""` shows a live Confirm button before anything is typed.
        // No call site passes an empty word today (they pass literals like
        // "install"/"uninstall"/"reboot"), so the hole is unreachable in practice.
        // Asserted as-is; non-test code left alone.
        assert!(accepts(&confirmation("", "")));
    }

    #[test]
    fn confirmation_passes_the_typed_word_through_to_the_wire_request() {
        // What the panel does on submit: `request.confirmed(pending.typed)`.
        let pending = confirmation("reboot", "reboot");
        let sent = pending.request.clone().confirmed(pending.typed);

        assert_eq!(
            sent,
            Request::Reboot {
                confirm: "reboot".into()
            }
        );
        let line: serde_json::Value = serde_json::from_str(&sent.to_line()).unwrap();
        assert_eq!(line["cmd"], "reboot");
        assert_eq!(line["confirm"], "reboot");
    }

    #[test]
    fn confirmation_sends_the_word_verbatim_when_it_does_get_through() {
        // The gate is exact equality, so anything that passes is already identical to
        // the expected word: a padded or re-cased string can never reach the backend.
        let padded: serde_json::Value = serde_json::from_str(
            &Request::Reboot {
                confirm: String::new(),
            }
            .confirmed(" reboot ".to_owned())
            .to_line(),
        )
        .unwrap();
        assert_eq!(padded["confirm"], " reboot ");

        // ...and the gate refuses that same string against "reboot".
        assert!(!accepts(&confirmation("reboot", " reboot ")));
    }

    #[test]
    fn confirmation_only_arms_mutating_requests() {
        // `Request::confirmed` is a no-op on read-only commands, so a copy-paste slip
        // cannot staple a confirmation word onto `status` or `logs.tail`.
        assert_eq!(
            Request::Status.confirmed("reboot".into()).to_line(),
            Request::Status.to_line()
        );
        assert_eq!(
            Request::LogsTail { n: 50 }.confirmed("reboot".into()),
            Request::LogsTail { n: 50 }
        );
        // `safe.set` carries an `Option`, and confirming fills it rather than leaving
        // it absent.
        assert_eq!(
            Request::SafeSet {
                on: true,
                confirm: None
            }
            .confirmed("safe".into()),
            Request::SafeSet {
                on: true,
                confirm: Some("safe".into())
            }
        );
    }

    // ---------- Operation ----------

    #[test]
    fn operation_starts_pending_with_no_steps_and_no_rollback() {
        let op = operation("plugin.install");
        assert_eq!(op.cmd, "plugin.install");
        assert!(op.steps.is_empty());
        // `None` is the only "still running" state: the panel spins on it.
        assert_eq!(op.success, None);
        // Rollback is only ever populated from a backend error envelope.
        assert_eq!(op.rollback, None);
    }

    #[test]
    fn operation_progress_is_membership_not_a_prefix() {
        let mut op = operation("plugin.install");
        op.steps = vec!["validated".into()];

        assert!(step_done(&op, "validated"));
        assert!(!step_done(&op, "safe_on"));
        assert!(!step_done(&op, "health_ok"));

        // Steps reported out of order still render as Done: the panel walks its own
        // canonical list and asks "is this name present?", so a backend reporting
        // `pushed` before `validated` shows both as complete.
        op.steps = vec!["pushed".into(), "validated".into()];
        assert!(step_done(&op, "validated"));
        assert!(step_done(&op, "pushed"));
        assert!(!step_done(&op, "safe_on"));

        // Names outside the checklist are kept on the struct and simply never match,
        // so they are invisible rather than an error.
        op.steps.push("teleported".into());
        assert_eq!(op.steps.len(), 3);
        assert_eq!(PLUGIN_STEPS.iter().filter(|n| step_done(&op, n)).count(), 2);
    }

    #[test]
    fn operation_success_takes_the_reported_steps() {
        // app.rs `Ok(data)` branch: success is set first, then the step list, so the
        // two are independent and a "successful" operation can carry a partial list.
        let mut op = operation("plugin.install");
        op.success = Some(true);
        op.steps = steps_from_envelope(&serde_json::json!({ "steps": PLUGIN_STEPS }));

        assert_eq!(op.success, Some(true));
        assert_eq!(op.steps.len(), PLUGIN_STEPS.len());
        assert!(PLUGIN_STEPS.iter().all(|n| step_done(&op, n)));
        // The failure path is not re-entered, so no rollback is attached on success.
        assert_eq!(op.rollback, None);
    }

    #[test]
    fn operation_success_with_no_reported_steps_is_the_completed_state() {
        // The panel early-returns "Completed" on exactly this pair, so the checklist is
        // never drawn for a backend that reports success but no step names.
        let mut op = operation("platform.install");
        op.success = Some(true);
        op.steps = steps_from_envelope(&serde_json::json!({ "ok": true }));
        assert!(op.steps.is_empty());
        assert_eq!(op.success, Some(true));
    }

    #[test]
    fn operation_treats_unparseable_steps_as_no_steps() {
        // `from_value(...).ok().unwrap_or_default()`: a wrong-typed field is silent,
        // not an error. A success then reads as "Completed" with the checklist
        // skipped; a failure shows every step Pending with the first missing one
        // marked Stopped. Matches current behaviour; flagged, not changed.
        assert!(steps_from_envelope(&serde_json::json!({ "steps": "validated" })).is_empty());
        assert!(steps_from_envelope(&serde_json::json!({ "steps": [1, 2, 3] })).is_empty());
        assert!(steps_from_envelope(&serde_json::json!({ "steps": null })).is_empty());
    }

    #[test]
    fn operation_failure_keeps_the_steps_the_backend_got_through() {
        // app.rs error branch: steps, success and rollback all come from the error
        // envelope in one shot.
        let error = crate::backend::protocol::BackendError {
            code: "E_PUSH".into(),
            msg: "push failed".into(),
            raw: "{}".into(),
            steps: vec!["validated".into(), "safe_on".into()],
            rollback: Some(Rollback {
                attempted: true,
                safe_mode: Some(true),
                code: Some("E_ROLLBACK_OK".into()),
            }),
        };

        let mut op = operation("plugin.install");
        op.steps = error.steps.clone();
        op.success = Some(false);
        op.rollback = error.rollback.clone();

        assert_eq!(op.success, Some(false));
        assert_eq!(op.steps, vec!["validated".to_string(), "safe_on".to_string()]);
        // The first checklist entry that is missing is the one rendered "Stopped";
        // here that is `pushed`, and everything after it stays "Pending".
        let first_missing = PLUGIN_STEPS.iter().find(|n| !step_done(&op, n));
        assert_eq!(first_missing, Some(&"pushed"));

        let rollback = op.rollback.expect("rollback carried over from the error");
        assert!(rollback.attempted);
        assert_eq!(rollback.safe_mode, Some(true));
        assert_eq!(rollback.code.as_deref(), Some("E_ROLLBACK_OK"));
    }

    #[test]
    fn operation_failure_without_rollback_leaves_the_field_empty() {
        // Read errors and pre-dispatch refusals carry no rollback; the panel keys its
        // compensation block off this `Option`.
        let mut op = operation("plugin.install");
        op.success = Some(false);
        assert_eq!(op.rollback, None);
    }

    #[test]
    fn operation_terminal_state_is_a_single_optional_bool() {
        // There is no separate "finished" flag: `Some(_)` *is* terminal, and the two
        // terminal values cannot coexist. Nothing clears `success` back to `None`, so
        // a finished operation never reverts to the spinner.
        let mut op = operation("plugin.install");
        assert!(op.success.is_none(), "pending");
        op.success = Some(true);
        assert_ne!(op.success, None, "terminal: no longer spinning");
        assert_ne!(op.success, Some(false), "success and failure are distinct");
        op.success = Some(false);
        assert_ne!(op.success, Some(true), "still terminal, now failed");
    }

    #[test]
    fn operation_success_follows_the_envelope_not_the_payload_parse() {
        // Current behaviour: `control_result` marks the operation successful before it
        // knows whether the payload parsed, and a parse failure only lands in
        // `failures`. So a refresh that arrives malformed still leaves an install
        // operation reading "Completed". Asserted as-is; flagged, not changed.
        let data = serde_json::json!({ "steps": ["validated"], "mods": "not-an-array" });
        let parse_failed = serde_json::from_value::<Vec<ModEntry>>(data["mods"].clone()).is_err();

        let mut op = operation("plugin.install");
        op.success = Some(true);
        op.steps = steps_from_envelope(&data);

        assert!(parse_failed, "fixture must fail to parse");
        assert_eq!(op.success, Some(true));
        assert_eq!(op.steps, vec!["validated".to_string()]);
    }

    // ---------- Controls ----------

    #[test]
    fn controls_default_is_empty_and_idle() {
        // Intent of the `Default` impl: nothing loaded, nothing armed, nothing
        // following. `App::new` layers the saved settings on top with
        // `..Default::default()`, so every field here is the launch baseline.
        let controls = Controls::default();

        assert!(controls.mods.is_empty());
        assert!(controls.validations.is_empty());
        assert!(controls.logs.is_empty());
        assert_eq!(controls.plugin_path, "");
        assert_eq!(controls.sha256, "");
        assert_eq!(controls.platform_dir, "");
        assert_eq!(controls.backend_path, "");

        // Both gates start closed.
        assert!(controls.confirmation.is_none());
        assert!(controls.operation.is_none());

        // No log tailing until the operator asks for it.
        assert!(!controls.follow_logs);
        assert_eq!(controls.log_count, 200);

        // No texture and no saved snapshot path until a snapshot round-trips.
        assert!(controls.snapshot.is_none());
        assert!(controls.snapshot_saved.is_none());

        // Comfortable layout, no banner.
        assert!(!controls.compact);
        assert!(controls.notice.is_none());
    }

    #[test]
    fn controls_default_paths_use_working_directory_for_snapshots_and_local_appdata_for_logs() {
        let cwd = std::env::current_dir().unwrap_or_default();
        let local = std::env::var_os("LOCALAPPDATA")
            .filter(|root| !root.is_empty())
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let controls = Controls::default();

        assert_eq!(
            controls.snapshot_path,
            cwd.join("snapshot.png").to_string_lossy().into_owned()
        );
        assert_eq!(
            controls.export_path,
            local
                .join("g3workbench")
                .join("logs")
                .join("g3workbench.log")
                .to_string_lossy()
                .into_owned()
        );
    }

    #[test]
    fn controls_default_fills_the_fields_the_saved_settings_override() {
        // `App::new` overrides only backend_path/platform_dir/compact/notice; the rest
        // must come from the defaults untouched.
        let controls = Controls {
            backend_path: "C:\\tools\\gogglesctl-backend.exe".into(),
            platform_dir: "D:\\work\\g3\\platform".into(),
            compact: true,
            notice: Some("Reconnected".into()),
            ..Default::default()
        };

        assert_eq!(controls.backend_path, "C:\\tools\\gogglesctl-backend.exe");
        assert_eq!(controls.platform_dir, "D:\\work\\g3\\platform");
        assert!(controls.compact);
        assert_eq!(controls.notice.as_deref(), Some("Reconnected"));

        assert!(controls.confirmation.is_none());
        assert!(controls.operation.is_none());
        assert_eq!(controls.log_count, 200);
        assert!(!controls.follow_logs);
        assert!(controls.mods.is_empty());
        assert!(controls.validations.is_empty());
        assert!(controls.snapshot.is_none());
        assert!(controls.snapshot_saved.is_none());
    }

    #[test]
    fn controls_validations_are_keyed_by_the_raw_plugin_path() {
        // app.rs inserts with the validated path as the key, so the map is a lookup by
        // path: re-validating the same file replaces the report instead of stacking.
        let mut controls = Controls::default();
        controls.validations.insert(
            "D:\\mods\\mod.elf".into(),
            Validation {
                valid: false,
                id: "com.example.mod".into(),
                abi: None,
                machine: Some("aarch64".into()),
                exports: None,
                has_descriptor: Some(false),
                warnings: vec!["no descriptor".into()],
                reason_code: Some("E_NO_DESCRIPTOR".into()),
                reason: Some("plugin.json missing".into()),
            },
        );

        let stored = controls
            .validations
            .get("D:\\mods\\mod.elf")
            .expect("report keyed by path");
        assert!(!stored.valid);
        assert_eq!(stored.reason_code.as_deref(), Some("E_NO_DESCRIPTOR"));
        assert_eq!(controls.validations.len(), 1);

        // The key is the raw string: no normalisation, so a different spelling is a
        // different entry.
        assert!(!controls.validations.contains_key("d:\\mods\\mod.elf"));

        // BTreeMap, so iteration is ordered by key rather than by insertion.
        controls.validations.insert(
            "A:\\other.elf".into(),
            Validation {
                valid: true,
                id: "com.example.other".into(),
                abi: Some("aarch64-v1".into()),
                machine: Some("aarch64".into()),
                exports: Some(vec!["natartos_mod_init".into()]),
                has_descriptor: Some(true),
                warnings: Vec::new(),
                reason_code: None,
                reason: None,
            },
        );
        let keys: Vec<&str> = controls.validations.keys().map(String::as_str).collect();
        assert_eq!(keys, vec!["A:\\other.elf", "D:\\mods\\mod.elf"]);
    }

    // ---------- lifecycle: the transitions `App` drives ----------

    /// `App::send_control` (app.rs:262) opens a transaction for the two install
    /// commands and for nothing else.
    fn opens_operation(request: &Request) -> bool {
        matches!(
            request,
            Request::PluginInstall { .. } | Request::PlatformInstall { .. }
        )
    }

    #[test]
    fn only_the_two_install_commands_open_an_operation() {
        // Everything else is a read or a one-shot mutation whose progress is tracked by
        // `failures` alone; opening a spinner for them would leave it stuck at None.
        assert!(opens_operation(&Request::PluginInstall {
            path: "D:\\mods\\mod.elf".into(),
            safe_mode_first: true,
            confirm: "install".into(),
            sha256: None,
        }));
        assert!(opens_operation(&Request::PlatformInstall {
            confirm: "install".into(),
            local: None,
        }));

        for request in [
            Request::Status,
            Request::ModsList,
            Request::ModsSet {
                id: "com.example".into(),
                enabled: true,
            },
            Request::PluginValidate {
                path: "D:\\mods\\mod.elf".into(),
                sha256: None,
            },
            Request::PlatformUninstall {
                confirm: "uninstall".into(),
            },
            Request::PlatformRecover {
                confirm: "recover".into(),
            },
            Request::SafeSet {
                on: true,
                confirm: Some("safe".into()),
            },
            Request::Reboot {
                confirm: "reboot".into(),
            },
            Request::LogsTail { n: 200 },
            Request::Snapshot {
                out: "snapshot.png".into(),
            },
            Request::AdbEnable {
                confirm: "adb".into(),
            },
        ] {
            assert!(!opens_operation(&request), "{}", request.cmd());
        }
    }

    #[test]
    fn confirmation_is_discarded_when_the_dialog_is_cancelled() {
        // `ui::panels::controls::confirmation` `take()`s the pending word and only
        // writes it back on repaint; Cancel and Escape drop it. A dismissed dialog
        // therefore cannot stay armed for the next frame.
        let mut controls = Controls {
            confirmation: Some(confirmation("reboot", "reboo")),
            ..Default::default()
        };

        let pending = controls.confirmation.take().expect("dialog had a gate");
        assert_eq!(pending.typed, "reboo", "half-typed input is thrown away");
        assert!(controls.confirmation.is_none(), "cancel clears the gate");
    }

    #[test]
    fn confirmation_survives_a_repaint_only_while_it_is_open() {
        // The `else if !close` branch writes the struct back so the operator keeps the
        // word they were typing; the button stays disabled until it matches exactly.
        let mut controls = Controls {
            confirmation: Some(confirmation("reboot", "")),
            ..Default::default()
        };

        let mut pending = controls.confirmation.take().expect("dialog had a gate");
        pending.typed.push('r');
        assert!(!accepts(&pending), "one letter is not the word");
        controls.confirmation = Some(pending);

        let kept = controls.confirmation.as_ref().expect("gate kept open");
        assert_eq!(kept.typed, "r");
        assert_eq!(kept.expected, "reboot");
        assert_eq!(kept.title, "Reboot the goggles", "the consequence line survives");
    }

    #[test]
    fn confirming_leaves_no_gate_behind() {
        // On submit the panel has already taken the gate and `App::send_control` never
        // re-arms it, so exactly one request goes out and the dialog cannot re-fire.
        let mut controls = Controls::default();
        let pending = controls.confirmation.take().unwrap_or_else(|| confirmation("reboot", ""));
        let sent = pending.request.confirmed(pending.typed);
        assert!(controls.confirmation.is_none());
        assert_eq!(sent.cmd(), "reboot");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&sent.to_line()).unwrap()["confirm"],
            ""
        );
    }

    #[test]
    fn a_result_for_another_command_leaves_the_operation_alone() {
        // `control_result` filters on `.cmd == cmd` because several commands are in
        // flight at once: a status reply must not finish an install.
        let mut controls = Controls {
            operation: Some(operation("plugin.install")),
            ..Default::default()
        };

        let arriving = Request::Status;
        if let Some(op) = controls
            .operation
            .as_mut()
            .filter(|o| o.cmd == arriving.cmd())
        {
            op.success = Some(true);
            op.steps = vec!["validated".into()];
        }

        let op = controls.operation.as_ref().expect("still tracked");
        assert_eq!(op.cmd, "plugin.install");
        assert_eq!(op.success, None, "an unrelated reply is not terminal");
        assert!(op.steps.is_empty());
    }

    #[test]
    fn a_second_install_overwrites_the_operation_still_in_flight() {
        // Current behaviour, and a real gap: `send_control` assigns a brand-new
        // Operation every time an install is dispatched, with no check that one is
        // already in flight. A double-click on Install therefore drops the first
        // transaction's checklist and rollback while its backend call is still
        // running, so a failure for the first one is matched against the second.
        // It SHOULD refuse to start while `operation.success.is_none()`, or queue.
        // Asserted as-is; product code left alone.
        let mut controls = Controls {
            operation: Some(Operation {
                cmd: "platform.install",
                steps: vec!["validated".into()],
                success: None,
                rollback: Some(Rollback {
                    attempted: true,
                    safe_mode: Some(false),
                    code: Some("E_BOOT".into()),
                }),
            }),
            ..Default::default()
        };

        controls.operation = Some(operation("platform.install"));

        let op = controls.operation.as_ref().expect("the second one wins");
        assert_eq!(op.cmd, "platform.install");
        assert!(op.steps.is_empty(), "the first transaction's progress is gone");
        assert!(op.rollback.is_none(), "and so is its compensation state");
        assert_eq!(op.success, None);
    }

    #[test]
    fn a_failed_log_tail_turns_following_off() {
        // `control_result`'s Err branch clears `follow_logs` on a `logs.tail` failure,
        // so a refused backend is polled once, not every two seconds forever.
        let mut controls = Controls {
            follow_logs: true,
            ..Default::default()
        };
        let failing = Request::LogsTail { n: controls.log_count };
        assert_eq!(failing.cmd(), "logs.tail");
        if failing.cmd() == "logs.tail" {
            controls.follow_logs = false;
        }
        assert!(!controls.follow_logs);

        // A failure of any other command leaves following exactly as it was.
        let mut untouched = Controls {
            follow_logs: true,
            ..Default::default()
        };
        if Request::Status.cmd() == "logs.tail" {
            untouched.follow_logs = false;
        }
        assert!(untouched.follow_logs);
    }

    #[test]
    fn log_count_bounds_reach_the_wire_unchanged() {
        // `ui::panels::controls::logs` bounds the DragValue to 0..=10000 and neither
        // end is adjusted on the way out: there is no floor of 1.
        for count in [0u32, 1, 200, 10_000] {
            let controls = Controls {
                log_count: count,
                ..Default::default()
            };
            let line: serde_json::Value =
                serde_json::from_str(&Request::LogsTail { n: controls.log_count }.to_line())
                    .unwrap();
            assert_eq!(line["n"], count);
            assert_eq!(line["cmd"], "logs.tail");
        }
    }

    #[test]
    fn steps_from_envelope_requires_every_element_to_be_a_string() {
        // `from_value::<Vec<String>>` is all-or-nothing: one non-string element and the
        // whole list collapses to empty rather than dropping the bad entry.
        assert!(steps_from_envelope(&serde_json::json!({ "steps": ["validated", 7] })).is_empty());
        assert!(steps_from_envelope(&serde_json::json!({ "steps": [["validated"]] })).is_empty());
        assert!(steps_from_envelope(&serde_json::json!({ "steps": ["validated", null] }))
            .is_empty());

        // An explicitly empty list and an absent one are the same thing to the panel.
        assert!(steps_from_envelope(&serde_json::json!({ "steps": [] })).is_empty());
        assert!(steps_from_envelope(&serde_json::json!({})).is_empty());

        // Duplicates are preserved: the checklist is a membership test, so a repeated
        // name is harmless rather than deduplicated.
        let repeated = steps_from_envelope(&serde_json::json!({ "steps": ["a", "a"] }));
        assert_eq!(repeated, vec!["a".to_string(), "a".to_string()]);
    }
}
