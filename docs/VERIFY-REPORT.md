# Verify report — release gate

Date 2026-12-07. Command: `powershell -NoProfile -ExecutionPolicy Bypass -File scripts/check.ps1 -Test`.
Logs: `/tmp/gate-N.log` (Git Bash temp). Device not attached, so the `preflight` row is DEVICE-ABSENT on every run.

## Runs

Crates in every table: goggles-ui, goggles-backend, g3ctl, c-modules, plugin-sdk, (payload from run 3 on), preflight. A cell is `check/test`.

| Run | Start | EXIT | goggles-ui | goggles-backend | g3ctl | c-modules | plugin-sdk | payload | preflight |
|---|---|---|---|---|---|---|---|---|---|
| 1 | 00:38:48 | 0 | PASS/PASS | PASS/PASS | PASS/PASS | PASS/PASS | PASS/PASS | (no row) | DEVICE-ABSENT |
| 2 | 00:39:48 | 0 | PASS/PASS | PASS/PASS | PASS/PASS | PASS/PASS | PASS/PASS | (no row) | DEVICE-ABSENT |
| 3 | 00:42:58 | 1 | PASS/PASS | FAIL/FAIL | PASS/PASS | FAIL/FAIL | PASS/PASS | PASS/PASS | DEVICE-ABSENT |
| 4 | 00:44:38 | 1 | PASS/FAIL | PASS/FAIL | PASS/PASS | PASS/PASS | PASS/PASS | PASS/PASS | DEVICE-ABSENT |
| 5 | 00:52:10 | 0 | PASS/PASS | PASS/PASS | PASS/PASS | PASS/PASS | PASS/PASS | PASS/PASS | DEVICE-ABSENT |
| 6 | 00:53:02 | 0 | PASS/PASS | PASS/PASS | PASS/PASS | PASS/PASS | PASS/PASS | PASS/PASS | DEVICE-ABSENT |

Before run 5 the tree was idle: a poll found no file under `reference,research`, `scripts`, `docs` modified for 75 s. Runs 5 and 6 are the quiescent runs. `find -newermt "-1 minutes"` after run 5 still listed `goggles-backend/src/dispatch.rs`, and after run 6 `goggles-backend/tests/uninstall_gate.rs`: other lanes kept writing, but did not break either run.

## Attributed failures

| Run | Row | Failure content | mtime evidence | Attribution |
|---|---|---|---|---|
| 3 | goggles-backend check+test | `E0433 cannot find module or crate preflight` at `src/dispatch.rs` lines 74, 86, 279, 286; no `src/preflight.rs` existed, `lib.rs` last modified 00:22 | `dispatch.rs` modified 00:44:29, i.e. after the run started 00:42:58; clippy run seconds later saw 4 errors, the check saw 2 | Mid-edit: `dispatch.rs` referenced a module another lane had not yet created. Not reproduced in runs 5/6. Not genuine. |
| 3 | c-modules | `lld-link: error: failed to write output ...\out\compositor_test.exe: permission denied` | Unrelated to repo source; the output exe was locked by another process | Environmental: concurrent run holding the exe. Not reproduced. Not genuine. |
| 4 | goggles-ui test | `ui::panels::overview::tests::mismatch_and_unknown_name_the_expected_build_in_the_refusal` panicked at `overview.rs:348`: "Device firmware does not match the pinned 1600 build" | `overview.rs` modified 00:40:15 and again 00:45:22 (after run start 00:44:38); `status.rs` 00:43:57, `state.rs` 00:44:15, `app.rs` 00:44:19 | Mid-edit by the UI lane. Passed in runs 5/6 with `overview.rs` unchanged. Not genuine. |
| 4 | goggles-backend test (`tests/domain.rs`) | 5 failed: `a_refused_backup_fails_both_installs_before_safe_on`, `every_contract_code_is_reachable_without_toolya_or_hardware`, `platform_transaction_and_other_commands_have_real_replay_paths`, `plugin_transaction_pushes_validated_copies_and_descriptor_then_confirms_new_generation`, `stale_generation_is_not_health_and_compensation_failure_is_honest`. Plugin case returned `E_PREFLIGHT_REFUSED`: row 7 `'Not half-installed / boot bytes'` vs pinned `'Not half-installed'` | `dispatch.rs` 00:44:29, `tests/common/mod.rs` 00:45:09, `tests/domain.rs` and `tests/safe_guard.rs` 00:45:17, all within the run | Mid-edit: the preflight row-name pin and the tests were being changed together. Passed in runs 5/6. Not genuine. |

No red reproduced across runs with unchanged mtimes, so there is no genuine failure. No file in `reference/transport-baseline` or an allowed script was changed.

## Clippy

`cargo clippy --offline --all-targets` in `reference/goggles-backend`: 0 errors, 34 warnings (33 in lib, plus 1 test-only). All are `clippy::result_large_err` ("the `Err`-variant returned from this function is very large"). Not fixed: all files belong to other lanes.

- `src/dispatch.rs`: 43, 134, 165, 199 (closure), 215, 247, 257, 265, 276, 326, 367, 377, 428, 445, 456, 527, 695, 713, 756, 830 (closure), 837, 887 (closure), 890, 914, 953, 1006, 1158, 1173, 1190
- `src/package.rs`: 202, and 394 (test build only)
- `src/protocol.rs`: 70
- `src/state.rs`: 27
- `src/wire.rs`: 49 (closure)

Line numbers are from the clippy run at ~00:53 while `dispatch.rs` was still being edited, so they may shift.

## Verdict

- Runs 1, 2, 5, 6: EXIT 0, all crate rows PASS; preflight DEVICE-ABSENT (no device attached, not a failure).
- Runs 3 and 4: EXIT 1. Every red is attributed to another lane editing source mid-run, or to a locked output exe; none reproduced.
- The gate has no known genuine failure. It is not safe to run while other lanes edit: run it only when no source file has changed for about a minute.
- Still needs the device: everything the preflight row reports as UNKNOWN.
