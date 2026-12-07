# Lane F audit — what the tree does NOW

Snapshot taken **2026-12-07 00:22 local (23:22 UTC)**, against
`reference/goggles-backend`. Every line number below is that snapshot's. The tree was
**being edited while this ran**: `src/dispatch.rs` gained the backup wiring and `src/backup.rs`
gained the watchdog decision model during the audit window, and `cargo test --offline` went
`39 passed` → `4 failed (tests/domain.rs, in-flight edit)` → `39+10` → `50+10` in about six
minutes. A verdict below is a snapshot, not a stable state.

Snapshot identity — `md5sum` of the files every claim rests on:

```
b45b23e8e6b3d61f69045ae84f66525d  src/dispatch.rs          2026-12-07 00:16:07
afc6e9d70ebf337bf26468cff9a76561  src/backup.rs            2026-12-07 00:19:33
1120ea23eefdead1d64127b22582c018  src/protocol.rs          2026-12-06 23:45:11
cd01b46ae03a1efe763e1baf719cc0da  src/package.rs           2026-12-06 23:54:23
957200687504768158ba4dc3195d534f  integrations/toolya/device.rs  2026-12-07 00:12:47
5c8dd40db71d836cb97b39f47deab284  tests/domain.rs          2026-12-07 00:16:50
```

Last run, verbatim (`cargo test --offline`, `CARGO_EXIT=0`, 82 tests):

```
     Running unittests src\lib.rs — test result: ok. 50 passed; 0 failed
     Running tests\domain.rs      — test result: ok. 10 passed; 0 failed
     Running tests\exec_probe.rs  — test result: ok.  2 passed; 0 failed
     Running tests\probe.rs       — test result: ok.  4 passed; 0 failed
     Running tests\process.rs     — test result: ok.  2 passed; 0 failed
     Running tests\process_supervision.rs — test result: ok. 3 passed; 0 failed
     Running tests\safe_guard.rs  — test result: ok.  5 passed; 0 failed
     Running tests\wire.rs        — test result: ok.  6 passed; 0 failed
   Doc-tests gogglesctl_backend   — test result: ok.  0 passed; 0 failed
```

`cargo test --offline` still **never compiles `integrations/toolya/device.rs`** — that file is
built by `integrations/toolya/Build-Toolya.ps1` into `target/toolya-offline-src`. No host test
covers the device-side verbs below; their evidence is source only.

Item numbering: `F-safe-install.md` §7 numbers preflight=1, firmware=2, probe=3 … slot=10;
`workorders/QUEUE.md` tags them F-1…F-9 in the same order as §7. Both labels are in the first
column so a dispatch cannot send two workers at one item.

## Verdicts — the ten §7 items

| # (§7 / QUEUE) | Item | Verdict | What the tree does now | Still missing |
|---|---|---|---|---|
| 1 / F-1 | Preflight gate | **PARTIAL** | `scripts/preflight.ps1` runs, prints **seven** rows (ids 1–7: device present `:229`, ADB/root `:286`, firmware `:345`, free space `:396`, flight log `:483`, bootcount `:527`, half-installed `:596`) and exits non-zero. I ran it: `SUMMARY: 0 PASS, 1 FAIL, 6 UNKNOWN, 0 SKIPPED -> exit 1`, `exit code: 1`. **The backend never calls it**: `grep -rn preflight src/ integrations/` → no output, exit 1. The only caller is `scripts/check.ps1:251`. | Rows P-7 (probe) and P-9 (`inject.sh`) do not exist in the script, so it prints 7 of the 9 §7 demands, and there is no host call site before `safe on` — the script is a human gate, not a gate. |
| 2 / F-2 | Firmware comparison | **PARTIAL** | Model + dispatch layer is real: `protocol.rs:213` `PINNED_FIRMWARE_BUILD = "1600"`, `:228` `build_matches_pin`, `:242` `FirmwarePin {Match, Mismatch, Unknown}`, `:266` `firmware_pin`, carried at `device.firmware` (`:204`); `device.rs:104-106` reads `ro.build.display.id` **and** `ro.build.version.incremental` and grades them once; `dispatch.rs:115-134` `firmware_requirement` (Mismatch `:117`, unreadable → `E_STATE_UNKNOWN` `:118-124`), called at `:636` (plugin) and `:711` (platform), both **before** `self.backup` (`:657`/`:714`) and `safe(true)` (`:662`/`:720`). Tests `protocol::pin_tests::*` (4) pass. | Two consumers still read the old way: `scripts/preflight.ps1:345-390` grades `ro.build.display.id` alone against the literal `v01.00.1600` and never reads the fingerprint/incremental, and `goggles-ui` has no firmware field at all — `src/ui/panels/top.rs:45-48` still grades any non-empty `device.build` `Tri::Ok`, and `grep firmware src/domain/status.rs` is empty. |
| 3 / F-3 | Probe contract | **DONE** | `src/exec_probe.rs` is three-valued (`Outcome::{Executed,Refused,Unavailable}`) and owns the script removal; `dispatch.rs:394-410` is the only reader: `Some(false)`→`E_EXEC_PROBE_FAILED`, `None`→`E_STATE_UNKNOWN` via `require`. Tests `exec_probe::tests::*` (4) pass, incl. `a_failed_write_is_unavailable_and_removes_the_partial_script` and `an_unrecognised_reply_removes_the_script_and_stays_unknown`. | Nothing on the host side — the remaining half is S-2 (one probe per poll), which is item 8. |
| 4 / F-4 | Safe mode survives writer death | **DONE** | `device.rs:138-146` `force_safe` (`touch /data/.natartos_disabled && sync`, then reads the flag back and errors if it did not persist), called before the **first reference byte** at `:169` (inside `install`, ahead of the `push_reference` loop) and at `:188` (inside `push`). `tests/safe_guard.rs` (5) passes, incl. `guard_is_forced_before_the_first_reference_write_when_safe_mode_was_skipped` and `a_transaction_that_dies_mid_way_leaves_the_guard_set`. | Only a device can prove it: the acceptance is "kill the backend and read safe mode on the next status", which no host test can execute. |
| 5 / F-5 | Backup and restore | **PARTIAL** | Much bigger than the last audit found. `backup.rs` has `run_backup(shell, now_unix, seq, kind, version, manifest_bytes)` `:964` over a `Shell` trait, `backup_steps` `:267` (mkdir → hash-copy-hash → listings+flag+counter), `verify` `:481`, `restore_steps` `:575`, `retention` `:699`, and 29 `backup::tests::*`; `device.rs:203-243` `write_backup_file` + `backup()` verb (`:294-295` argv), which runs `run_backup` and publishes `record.json` **and** `restore.sh` to `/data/local/tmp/natartos-restore.sh`; `dispatch.rs:256-297` takes the backup in **both** install paths (`:657`, `:714`), with `E_BACKUP_FAILED` (`error.rs:68`) and test `a_refused_backup_fails_both_installs_before_safe_on`. `integrations/toolya/restore.sh` exists and orders stop-launcher → loader → launcher → manifest → verify → counter → flag, refused on an unverified txid. | The txid is **dropped**: `dispatch.rs:297` returns it, both call sites discard it with `.await?;`, and the success envelope (`:681`) carries only `tx.steps` — so the one string `restore.sh` needs is never surfaced to a human or a UI. `restore_steps`, `select`, `staleness`, `retention` and `intent_from_staged_files` have **no caller outside `backup.rs`** (`grep -rn` per symbol → nothing), so no restore fires on a failed transaction, no staleness check runs, and retention never deletes. |
| 6 / F-6 | Launcher protection | **DONE** | `package.rs:131-160` `PINNED_referenceS` embeds **all six** platform-owned references — loader `:133`, `inject.sh` `:138`, `apps/stream/fb_receiver`, `apps/doom/doom_goggles`, both icons — as `include_bytes!`; `pin_for` `:165`; enforcement `:250-256` refuses a manifest whose hash disagrees with the embedded bytes. The loader also gets a structural check (ELF magic, machine `[3,0,183,0]`) at `:264-271`. Tests pass: `boot_loader_cannot_be_substituted`, `boot_launcher_script_cannot_be_substituted`, `loader_path_and_inject_script_are_required`. | Nothing. This is the one item that has no open half. |
| 7 / F-7 | Watchdog | **PARTIAL** | The §5 decision model landed during this audit: `backup.rs:725-941` `Counter`/`Boot`/`Previous`/`Why`/`Action` + `next_action(flag, counter, previous, boot)` `:899`, with tests `one_incomplete_boot_restores_and_starts_when_a_backup_verified`, `a_second_incomplete_boot_restores_only_and_leaves_the_count_pending`, `one_incomplete_boot_without_a_usable_backup_leaves_safe_mode_on`, `safe_mode_already_on_repairs_the_tree_without_starting_the_mods`, `a_launch_inside_its_health_window_is_waited_out_not_repaired`, `an_absent_counter_is_clear_and_a_torn_one_refuses_every_write`, `the_loaders_own_words_map_to_the_four_boot_verdicts`, `every_action_reports_one_line_naming_what_it_will_do`. | **Nothing calls `next_action`** — `grep -rn next_action src/ integrations/` outside `backup.rs` → nothing. `src/main.rs` (55 lines) still only parses `--toolya/--plan/--version` and hands stdio to `wire::serve`; no observation runs at start-up, no "restore only" surface exists, and no path runs `restore.sh` after a pending boot. All bootcount sites in `dispatch.rs` (`:320` `pending`, `:331` `gate`, `:770` `health`, `:998` `bootcount_clear`) are refusals, not remedies. |
| 8 / F-8 | Smoothness | **NOT DONE** | All named defects stand. S-1: `device.rs:155` still `Instant::now() + Duration::from_secs(30)` for the `pidof` poll, inside the 60 s health deadline (`dispatch.rs:82`). S-2: `device.rs:101` calls `exec_probe(&mut dev)` inside `observe`, so every `status` poll still writes and execs a fresh script. S-5: `grep -rn "2048\|2097152\|2_097_152\|MAX_FRAG\|ceiling" src/*.rs integrations/toolya/device.rs` → no output, so no push-ceiling refusal. | Everything: the ceiling refusal, the hoisted probe, the shortened poll and the per-step progress (S-4) are untouched; only S-3 has a landed sibling, and it lives in the PowerShell script, not in `src/`. |
| 9 / F-9 | `ModsSet` guards | **PARTIAL** | Half landed. The bootcount exemption is gone: `dispatch.rs:470-479` now calls `gate(true, !enabled, true, …)` and then `bootcount_clear` (`:998`), which refuses `Some(true)` as `E_BOOTCOUNT_PENDING` and `None` as `E_STATE_UNKNOWN`, with `tests/domain.rs:464` `disabling_a_mod_is_refused_while_the_bootcount_is_pending_or_unknown` asserting the refusal fires for both `enabled` values and that no `mods` read happens (`be.tool.calls() == vec![argv("status", &[])]`). | No typed confirm: `protocol.rs:19` is still `ModsSet { id: String, enabled: bool }` with no `confirm` field, both handlers destructure only `{id, enabled}` (`dispatch.rs:470`, `:877`), and `tests/domain.rs:476` still sends `{"cmd":"mods.set","id":"x","enabled":true}` with no confirmation word. |
| 10 / — | Slot-aware install | **NOT DONE** | No slot or `unrd` code anywhere: `grep -rn "unrd\|slot" src/*.rs integrations/toolya/device.rs` returns two unrelated comments about the single-operation slot (`dispatch.rs:1`, `state.rs:2`). `docs/SLOT-MODEL.md` now **exists** (the last audit said it did not) and answers §2.1's design question in the direction §2.1 predicted: `/vendor/natartos` is a directory inside the running slot's vendor partition (`SLOT-MODEL.md:52-60`, `:78-86`), so there is no staged install to the inactive slot and §4's backup/restore stays the whole recovery. | The acceptance's four read-only commands were never run on hardware — `SLOT-MODEL.md` grades every slot claim REPORTED-BY-SOURCE/INFERRED and `unrd` on a retail unit **UNKNOWN** (`:33`), so the whole section is still third-party until a headset answers. |

**DONE 3** (probe, writer-death, launcher protection) · **PARTIAL 5** (preflight, firmware,
backup, watchdog, `ModsSet`) · **NOT DONE 2** (smoothness, slot).

## Corrections — claims that are no longer true, graded

| Claim | Status | Evidence |
|---|---|---|
| Old audit: "P-3 firmware pin is missing / the value is collected and discarded" | **FALSE now** | `protocol.rs:242/266` grade it; `dispatch.rs:115-134` refuses `Mismatch` **and** `Unknown` on both install paths (`:636`, `:711`). |
| Old audit: "`src/backup.rs` header … is false in this tree, nothing calls any of it" | **FALSE now** | `dispatch.rs:256` + calls at `:657` and `:714`; `device.rs:227`/`:294` `backup` verb; `tests/domain.rs` `a_refused_backup_fails_both_installs_before_safe_on`. |
| Old audit: "`docs/SLOT-MODEL.md` does not exist" | **FALSE now** | It exists and grades eleven slot claims (`SLOT-MODEL.md:23-33`). |
| Brief: "the backend does NOT call `backup` yet" | **TRUE when written, FALSE at this snapshot** | `dispatch.rs:657`, `:714`, both `tx.step("backed_up")`. The call landed at 00:16:07; before that the only references were `lib.rs:9` and a doc comment. |
| Brief: "`run_backup(runner, …)` … with three tests" | **Partly** | The trait is `Shell`, not a runner: `backup.rs:964` `run_backup(shell: &mut dyn Shell, now_unix, seq, kind, version, manifest_bytes)`. There are 29 `backup::tests::*`, of which three drive `run_backup` (`a_backup_runs_the_three_steps_in_order_and_verifies`, `a_backup_refuses_a_mismatched_pair_and_a_failed_step`, `a_backup_on_a_first_install_records_absence_rather_than_failing`). |
| Brief: "preflight.ps1 prints 7 rows, not 9; the backend does not call it" | **TRUE** | Rows 1–7 only (`:229`–`:644`); `grep -rn preflight src/ integrations/` → nothing. |
| `F-safe-install.md` §3.1: "The backend calls the same checks before step 5" | **FALSE** | It calls none of them; `gate` (`dispatch.rs:331`) covers present/ADB/uid/bootcount/probe, firmware is separate (`:115`), `inject.sh` is in `package.rs:250`. P-4 free space, P-5 active flight log and P-8 half-installed have **no** backend equivalent — `grep -rn "free_space\|ENOSPC\|df -k" src/*.rs integrations/toolya/device.rs` returns only unrelated matches in `exec_probe.rs` comments. |
| `docs/BRICK-RISK.md:45`/`:145` still present `finish_transaction` as the only failure compensation | **Still stale** | `device.rs:169`/`:188` force the flag device-side before the first reference byte; `finish_transaction` (`dispatch.rs:583-617`) is now the second line, not the only one. |

## What still needs a device at the desk

Every row below is a claim the host cannot settle. None of them is blocked on code.

| # | Proof needed | Command / observation | Item |
|---|---|---|---|
| D-1 | Safe mode is on after the backend dies mid-transaction | kill the backend between `safe on` and the push, then `adb shell ls /data/.natartos_disabled` | 4 |
| D-2 | A corrupted loader is restored byte-identical and the headset boots | corrupt `natartos_loader.so`, `adb shell sh /data/local/tmp/natartos-restore.sh <txid>`, compare `sha256sum` | 5 |
| D-3 | The pinned build reads the same after a cold boot as before it | `getprop ro.build.display.id` and `ro.build.version.incremental` before and after a reboot | 2 |
| D-4 | `unrd` exists on a **retail** unit and slot keys are writable | the four commands in `F-safe-install.md` §2.1 / `SLOT-MODEL.md:129-141` | 10 |
| D-5 | A pending counter reaches health or "safe mode restored" without a human | set `/data/.natartos_bootcount` to 2 by hand, start the backend | 7 |
| D-6 | Real per-step timings for one install | one recorded install, quoting the `pidof` poll and the health wait | 8 |
| D-7 | Real free-space and flight-log values | `scripts/preflight.ps1` with the headset attached — rows 4 and 5 have never been non-UNKNOWN | 1 |

## What to do next, in order

1. **Surface the txid, then use it.** `dispatch.rs:297` already returns it — put it in both
   success envelopes and in the failure `Rollback`, add the wire field, and let a failed
   transaction call `restore_steps` (`backup.rs:575`). Until then item 5's restore path is
   reachable only by a human who guessed a transaction id. File-disjoint from the UI work below
   only in `dispatch.rs`/`protocol.rs`.
2. **Wire the watchdog to the model that already exists.** `main.rs` reads the counter before
   serving, `dispatch.rs` asks `backup::next_action` (`:899`), and the two branches it returns
   (restore, or "safe mode restored, mods not running") become visible state. The decision logic
   and its eight tests are already written and currently unreachable.
3. **Finish preflight as a gate, not a report.** Add rows 8 (probe) and 9 (`inject.sh`) so it
   prints nine, and give P-4/P-5/P-8 backend equivalents or delete §3.1's claim that the backend
   calls the same checks. `package.rs:250` and `dispatch.rs:331` already cover two of the nine.
4. **`ModsSet` typed confirm.** Add `confirm` to `protocol.rs:19` (values `load`/`unload`), require
   it at `dispatch.rs:470`, mirror it in the plan path `:877`, and extend
   `disabling_a_mod_is_refused_while_the_bootcount_is_pending_or_unknown` — the bootcount half is
   already SPECIFIED, the confirmation half is not.
5. **Smoothness, cheapest first.** Hoist `exec_probe` out of `observe` (`device.rs:101`), shorten
   the `pidof` poll (`:155`), and add the 2,097,152 B push refusal with the real number in the
   message. Item 10 stays blocked on hardware and needs no code; D-4 is the only unblock.
