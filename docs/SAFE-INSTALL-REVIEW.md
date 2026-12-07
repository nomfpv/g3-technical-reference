# Safe-install review — work order F against the code

orders only as the specification. Paths are relative to `reference/goggles-backend/`
unless they start with `docs/` or `scripts/`.

**The tree changed while I was reviewing it.** `src/package.rs` was rewritten at 23:50:03 and again
at 23:54:12, and `integrations/toolya/restore.sh` was created at 23:52:53. The verdicts below
describe the tree as of 23:54:40, when I made the last run. Re-run the commands in §3 before
relying on any of them.

Evidence grades: **OBSERVED** (I ran it and quote it), **READ** (I read it in the code at the cited
line), **REPORTED-BY-SOURCE** (third-party `goggles3-community` tree, not verified), and
**UNVERIFIED-DEVICE** (needs the headset).

---

## 1. Findings ranked by what could brick a headset

| Rank | Item | Verdict | One line |
|---|---|---|---|
| 1 | 4 + 5 | **UNSOUND** | The safe flag comes off before `start`/health, and no backup exists on the device. The B-4 window was moved, not closed |
| 2 | 5 (`restore.sh`) | **UNSOUND** | The only recovery route that works without the app can remove safe mode over a corrupt or deleted loader |
| 3 | 5 (`backup.rs`) | **UNSOUND** | `verify()` never compares the loader or `inject.sh` hash with a read-back, so a bad backup is marked verified |
| 4 | 7 watchdog | **MISSING** | No code. Nothing reads the counter at startup, nothing escalates, and nothing auto-clears |
| 5 | 1 preflight | **UNSOUND / PARTIAL** | The backend runs none of P-4, P-5, P-8 or P-9. The script prints 7 rows, not 9, and `-SkipSpace` opens the gate |
| 6 | 9 `ModsSet` | **MISSING** | No typed confirm, and `enabled:false` still skips the bootcount refusal |
| 7 | 2 firmware | **SOUND (fail-closed), acceptance test missing** | Reads live `getprop`, not the cache. The 1600 alias is INFERRED |
| 8 | 6 `inject.sh` pin | **SOUND (code), tests red** | `pin_for` is wired as of 23:54:12. Three test fixtures still ship a synthetic loader |
| 9 | 3 probe | **SOUND** | Three-valued, and the script is cleaned up on every path |
| 10 | 4 ordering | **SOUND** | `safe on` is written by the host and again by the device before the first reference byte |
| 11 | 8 smoothness | **MISSING** | S-1, S-2, S-4, S-5 and S-6 are untouched |
| 12 | 10 slot-aware | **MISSING** (needs a device) | `docs/SLOT-MODEL.md`, which the design cites, does not exist |

---

## 2. Per item

### Item 4 + 5 — the post-`safe off` window (rank 1, UNSOUND)

**Evidence (READ).**
- Plugin path: `src/dispatch.rs:645` `self.safe(false, …)`, then `:647` `start`, then `:649` `health`.
- Platform path: `src/dispatch.rs:689` `safe(false)`, then `:691` `start`, then `:693` `health`.
- Compensation is in-process only: `src/dispatch.rs:557` (`finish_transaction`).
- `backup::` is referenced nowhere outside `src/backup.rs`. Neither `dispatch.rs` nor
  `integrations/toolya/device.rs` calls it. Nothing writes `RESTORE_SH` to
  `/data/local/tmp/natartos-restore.sh`.

**Why this is the worst finding.** The design's done-condition covers a backend killed between
`safe on` and the reference loop, and that case is now covered (item 4, below). The window that
remains runs from `safe off` to health confirmation. A backend death there, or a health timeout
whose compensating `safe on` fails, leaves the new tree live and unguarded. There is no on-device
backup and no on-device restore script, so B-1, B-2 and B-4 are still UNBOOTABLE-class whenever
the new loader is bad.

**Credit.** Each file write is now atomic. `device.rs:51-63` pushes to a temp file, reads it back,
compares sha256, then runs `mv -f`, so a single torn file is much less likely than §2 assumed.
Two residual issues remain:
- There is no `sync` between the temp write and the rename. The only `sync` is at `device.rs:180`,
  after the whole loop.
- A multi-file tree can still be left half old and half new.

**Change needed.**
1. Wire `backup.rs`: take and verify the backup in `device.rs::install`/`push` after `force_safe`
   and before the first `write_file`, and write `restore.sh` in the same step.
2. Leave the safe flag **on** across `start`. Have `inject.sh`/the loader clear it, or clear it in
   the same device command that launches. Otherwise a host death after `safe off` must still find
   a verified backup and the watchdog (item 7).
3. Add `sync` after the temp push in `write_file`, before the `mv`.

### Item 5 — `integrations/toolya/restore.sh` (rank 2, UNSOUND)

This is the "app will not start" recovery path, so a defect here does its damage while the owner
is already in trouble. READ, script as created at 23:52:53:

| Line | Defect | Brick consequence | Change |
|---|---|---|---|
| `:80-83` | If `$DISABLED` is a symlink, the `touch` is **skipped and the script continues** to overwrite the loader. `touch` failure is not checked, and there is no `set -e` | The launcher is not stopped while the loader is being replaced, which is exactly what step 1 exists to prevent | `[ -L "$DISABLED" ] && exit 2; touch "$DISABLED" && sync \|\| exit 2` |
| `:115-121` | Verify compares the restored file with the **backup copy's current hash**. It never reads `record.json` or `backup.sha` (`backup.rs:44` `EXPECT`, which nothing reads) | A corrupted backup copy "verifies", then `:143` removes safe mode and the launcher runs a corrupt loader | Compare against the digest recorded at backup time (`backup.sha`), and check the backup copy against it **before** copying |
| `:92, :100-103` | A missing backup file is treated as "absent before the transaction" and the live target is removed with `rm -f` | A lost or deleted backup file deletes the live loader or manifest. Verify then expects absence, passes, and safe mode comes off | Decide present/absent from the record, not from file existence |
| `:45-51` | `tx-*-*` is the only check. There is no staleness check, although `backup.rs:658` `staleness()` exists | An old txid silently downgrades a later good install. §4 says this must not happen | Compare the current `manifest.json` sha against the record's `manifest_sha256` or intended sha, and refuse when neither matches |
| `:142-145` | Safe mode is removed unconditionally, and `record.safe_flag` is ignored | A device that was in safe mode before the transaction comes out of it | Restore the recorded flag state. Design §4 table: "restore must put it back on, not off" |

Two parts of the script are correct: the order of the steps (flag, loader, launcher, manifest,
verify, counter, flag off) and the absence of any recursive delete.

### Item 5 — `src/backup.rs` (rank 3, UNSOUND, not wired)

- `verify()` at `backup.rs:459-518` checks only that the loader and `inject.sh` hashes are
  syntactically valid (`:482`). The only content comparison is on `manifest.json` (`:505`). The
  doc comment at `:456` ("every recorded hash must equal what the device read back") is false.
- `parse_copied` returns `source_sha256` and `copy_sha256` (`:320-325`), but nothing compares them.
  Test `a_copy_that_differs_from_its_source_refuses_the_backup` exposes this (OBSERVED failure,
  §3).
- `valid_txid` accepts `"tx-"` (`:205-212`). OBSERVED test failure at `:777`.
- **Change needed:**
  - `verify` must take the device read-back for all three items and require
    `source == copy == recorded`.
  - Tighten `valid_txid` to `tx-<digits>-<digits>`.
  - Fix the two tests whose expectations are wrong: `:784` expects `allowed_path(ROOT)`, which the
    code rejects by design. `:1165` expects two pruned records, but with six verified records the
    code correctly prunes three.

### Item 7 — watchdog (rank 4, MISSING)

No code exists. A grep for `watchdog` in `src/` and `integrations/` finds only comments
(`package.rs:121`, `:922`). `main.rs` goes straight to `wire::serve` and reads no counter at
startup.

To the brief's question, "does it escalate or auto-clear twice": nothing auto-clears at all. That
is safe but stuck, as §5 describes. Two existing clear paths ignore the count:
- `device.rs:200-207` `recover`, which is human-confirmed.
- `restore.sh:136-139`.

When the watchdog is built, both of these must encode "counter ≥ 2 → restore only, never start".

**Change needed:** implement §5 steps 1–5 after items 4 and 5 are fixed, because the watchdog
restores to whatever backup exists.

### Item 1 — preflight (rank 5, UNSOUND / PARTIAL)

- **Backend:** before `safe on`, the backend checks presence, ADB, uid, bootcount, the exec probe
  (`dispatch.rs:283-390`) and firmware (`:599`, `:671`). It has **no** free-space (P-4),
  flight-log (P-5), half-installed (P-8) or `inject.sh`-identity (P-9) check. No `df`, `statfs` or
  log term appears in `src/` or `integrations/toolya/`. P-9 is covered indirectly by the package
  pin (item 6).
- **P-1:** VID/PID filtering does exist on the toolya side: `device.rs:12`, with `usb.rs:10-11`
  setting `0x2CA3`/`0x0020`.
- **`scripts/preflight.ps1`:** OBSERVED with no device attached:
  ```
  SUMMARY: 0 PASS, 1 FAIL, 6 UNKNOWN, 0 SKIPPED -> exit 1
  GATE CLOSED: one or more checks are FAIL or UNKNOWN. Do not write to the headset.
  ```
  UNKNOWN refuses, which is correct. Three problems:
  - It prints **7 rows**. The acceptance asks for 9: P-7 is folded into row 2 and P-9 is absent.
  - `-SkipSpace` reports `SKIP`, and the exit rule at `preflight.ps1:697` counts only FAIL and
    UNKNOWN, so a waived space check opens the gate. That is B-7 (ENOSPC mid-write) by flag.
  - Row 3 reads only `ro.build.display.id` and expects a `vXX.XX.NNNN` form (`:76-77`, `:364-373`).
    The backend reads two properties with a different rule, so the two gates can disagree.
- **Change needed:**
  - Implement P-4, P-5 and P-8 in `device.rs::observe` (new `Status` fields only, CONTRACT v1) and
    refuse in `gate()` on FAIL or unknown.
  - Make SKIP close the gate.
  - Make row 3 use `protocol::firmware_pin`'s rule.
  - Add rows for P-7 and P-9.

### Item 9 — `ModsSet` (rank 6, MISSING)

`dispatch.rs:438-439` takes no `confirmation(…)` and calls `gate(true, !enabled, true, …)`. As a
result, `enabled:false` passes `recovery = true` and skips both the bootcount refusal (`:290`,
`:324`) and the exec probe (`:372`). The device side matches: `device.rs:235` runs `clear_boot`
only for `load`. No test covers this.

**Change needed:** add a typed confirm (the mod id, as `install_plugin` uses), and call
`gate(true, false, true, …)`. If disabling while pending is a deliberate recovery action, make it
explicit and confirmed, as `PlatformRecover` is.

### Item 2 — firmware comparison (rank 7, SOUND fail-closed; acceptance test missing)

**Is the value stale?** No, not on the axis the brief asks about.

| Evidence | Grade | What it shows |
|---|---|---|
| `device.rs:104-106` | READ | Reads `getprop ro.build.display.id` and `ro.build.version.incremental` on every `observe`, through the gate's fresh observation (`dispatch.rs:293`). It never reads `/data/upgrade/device_info.json` |
| `goggles3-community/.../README.md:42-46` and `RUNBOOK.md:254-255` | REPORTED-BY-SOURCE | Name that JSON as the stale on-screen string |
| `README.md:276` | REPORTED-BY-SOURCE | Says to trust `ro.build.version.incremental` instead |

**Refusal.** `dispatch.rs:114-134` refuses `Unknown` as `E_STATE_UNKNOWN` and `Mismatch` as
`E_FIRMWARE_MISMATCH` with both observed values. It runs before the first write: `:599` precedes
`:626`, and `:671` precedes `:673`. Unknown does not fall through.

**Risks.**
- On this hardware the source reports numeric incrementals (v1300 → `29020`, `RUNBOOK.md:157`)
  and a non-version `ro.build.display.id` (`RETAIL_ROOT.md:33`). A real v1600 therefore matches
  only through the alias `38460`, which `protocol.rs:217-221` itself grades INFERRED. If that alias
  is wrong the result is a refusal, not a brick.
- `firmware_pin` passes when **either** property matches (`protocol.rs:278-285`), so a `1600`
  component in `display.id` overrides a contradicting incremental.

**Change needed:**
- Make `ro.build.version.incremental` authoritative, and refuse when the two properties disagree.
- Record `ro.dji.build.version` and `ro.boot.slot_suffix` alongside them.
- Add the dispatch-level acceptance test (wrong id → refused, message contains the value). Only
  `protocol.rs:399-407` tests the verdict.
- Settle the alias on the device: `adb shell getprop ro.build.version.incremental` on a known-1600
  unit (UNVERIFIED-DEVICE).

### Item 6 — launcher/loader pin (rank 8, SOUND in code, tests red)

`package.rs:131-177`, with `pin_for` called at `:250-258` as of 23:54:12, pins the loader,
`inject.sh`, both apps and both icons to `include_bytes!` copies. At 23:51 the tree did not
compile (`package.rs:250` and `:335` referenced the removed `shipped_launcher_sha256` and
`SHIPPED_LAUNCHER`). At 23:54 it compiles.

Three tests fail because their fixtures still ship a synthetic 64-byte loader (OBSERVED, §3):
- `package.rs:421` (`boot_loader_cannot_be_substituted`)
- `tests/domain.rs:305`
- `tests/safe_guard.rs:88`

**Change needed:** build the fixtures from `references/natartos-offline/natartos_loader.so`. Clippy
also reports `collapsible_if` at `:250`.

### Item 3 — probe contract (rank 9, SOUND)

- `exec_probe.rs:66-144`: symbolic `RAN=`/`NO_SCRIPT` replies, and an armed `Guard` that removes
  the script on every path that did not confirm in-band removal.
- `dispatch.rs:372-379` maps `None` to `E_STATE_UNKNOWN`, distinct from `E_EXEC_PROBE_FAILED`.
- Tests pass: 5 unit tests plus `tests/exec_probe.rs` (2).
- Nit: a `chmod` failure inside the script reports `RAN=1` → `Refused`, but it is a write-side
  failure.
- S-2 (one probe per `observe`, `device.rs:101`) is unchanged.

### Item 4 — safe-on ordering (rank 10, SOUND; acceptance UNVERIFIED-DEVICE)

- Host: `dispatch.rs:626` (plugin, now unconditional) and `:673` (platform), both before
  `push`/`install`.
- Device: `force_safe` at `device.rs:138-146` runs `touch && sync` with a read-back, and is called
  first in `install` (`:169`) and `push` (`:188`), before any `write_file`. The flag is written
  before the first reference, not only in compensation.
- OBSERVED: `cargo check --offline` in `target/toolya-offline-src`, whose `device.rs` is
  byte-identical to `integrations/toolya/device.rs`, ends `Finished … EXIT=0`.
- `tests/safe_guard.rs:101` asserts the order of host argv. It does not kill a process.
- Dry-run defect: `plan()` at `dispatch.rs:853-855` emits `safe on` only when `safe_mode_first`,
  but execution always sends it. The dry-run misstates what will be sent.

### Item 8 — smoothness (rank 11, MISSING)

- S-1: `device.rs:155` still polls for 30 s.
- S-2: still probes on every `observe` (`device.rs:101`).
- S-5 and S-6: no `2097152` or `768` constant in `src/` or `integrations/`.
- S-4: no progress work.

### Item 10 — slot-aware install (rank 12, MISSING; needs a device)

There is no code, and `docs/SLOT-MODEL.md` does not exist. Two REPORTED-BY-SOURCE leads are worth
adding to the four read-only commands in §2.1:
- `unrd -s … crash_counter 0` (`goggles3-community/.../AGENTS.md:448`) suggests the
  bootloader-side slot logic keeps its own crash counter. That bears on the "does it auto-fall-back"
  UNKNOWN. Settle it with `adb shell unrd -g crash_counter`.
- Whether `/vendor` is per-slot decides whether `/vendor/natartos` survives a flip. Settle it with
  `adb shell 'ls /dev/block/by-name/ | grep -i vendor; mount | grep vendor'`.

---

## 3. What I ran (OBSERVED)

All runs were in `reference/goggles-backend`.

**23:51, `cargo test --offline`: failed to compile.**
```
error: couldn't read `src\../integrations/toolya/restore.sh` … (os error 2)  --> src\backup.rs:42:30
error[E0425]: cannot find value `SHIPPED_LAUNCHER` in this scope            --> src\package.rs:335:27
error[E0425]: cannot find function `shipped_launcher_sha256` in this scope  --> src\package.rs:250:62
EXIT=101
```

**23:54:22, `cargo test --offline --no-fail-fast`: compiles, 8 failures.**
```
unittests src\lib.rs      test result: FAILED. 30 passed; 6 failed
tests\domain.rs           test result: FAILED. 7 passed; 1 failed
tests\exec_probe.rs       test result: ok. 2 passed; 0 failed
tests\probe.rs            test result: ok. 4 passed; 0 failed
tests\process.rs          test result: ok. 2 passed; 0 failed
tests\process_supervision test result: ok. 3 passed; 0 failed
tests\safe_guard.rs       test result: FAILED. 4 passed; 1 failed
tests\wire.rs             test result: ok. 6 passed; 0 failed
EXIT=101
```

The failures, by panic site:

| Panic site | Message | Real cause |
|---|---|---|
| `backup.rs:784` | `assertion failed: allowed_path(ROOT)` | The test is wrong |
| `backup.rs:777` | `"tx-" should be refused` | Code bug |
| `backup.rs:853` | ``unwrap_err()` on an `Ok` value`` | Code gap: `verify` does not compare item hashes |
| `backup.rs:1165` | `only the two oldest verified transactions go` (left has 3) | The test is wrong |
| `backup.rs:1207` | `loader copy` | The test greps a literal that `restore.sh`'s `restore_one` helper does not contain |
| `package.rs:421` | `…natartos_loader.so may only ship the bundled loader` | Fixture |
| `tests/domain.rs:305` | `left: Bool(false) right: true` | Same fixture |
| `tests/safe_guard.rs:88` | `E_PLATFORM_PACKAGE_INVALID … bundled loader` | Same fixture |

**23:54:40, `cargo clippy --offline --all-targets`:**
```
warning: this `if` statement can be collapsed   --> src\package.rs:250:9
Finished `dev` profile … EXIT=0
```

**`powershell -NoProfile -File scripts/preflight.ps1`, no goggles attached:** 7 rows, then
`SUMMARY: 0 PASS, 1 FAIL, 6 UNKNOWN, 0 SKIPPED -> exit 1`.

**`cargo check --offline` in `target/toolya-offline-src`:** `device.rs` is identical to the
integration copy (checked with `diff -q`). It ends `Finished … EXIT=0`, with three dead-code
warnings in upstream `usb.rs`.

I changed no product code. To expose the `backup.rs` failures while the live tree did not compile,
I ran the tests once on a scratch copy outside the repo (`/tmp/fscratch`), with stand-ins for the
two missing symbols. The live run at 23:54 reproduced the same `backup.rs` failures.

Nothing in this review was run against a headset. Every device acceptance in §7 of the work order
is still UNVERIFIED-DEVICE.

---

## Re-review — the same tree, later the same night

from §1. Grades use the same vocabulary as the review above, plus **OBSERVED** for anything I ran.

| Rank in §1 | Item | Then | Now | Evidence |
|---|---|---|---|---|
| 3 | `backup.rs` verify | UNSOUND — `verify()` never compares the loader/launcher hash with a read-back | **CLOSED** | `backup::copies_match_sources` refuses a pair whose copy differs from its source *before* a record exists (`src/backup.rs`); `run_backup` sets `verified` only after `verify()` returns Ok; the record carries the copy's digest, which the pair check has already proved equal. Tests: `a_copy_that_differs_from_its_source_refuses_the_backup`, `a_backup_refuses_a_mismatched_pair_and_a_failed_step` |
| 1 | flag off before `start`/health | UNSOUND — the B-4 window moved, not closed | **NARROWED, not closed** | Any error after `tx.mutated` re-asserts the flag through `self.safe(true, …)` in `finish_transaction` (`src/dispatch.rs:576-604`). The residual window is host death between `safe off` and `health`, which no host-side code can close. Still UNVERIFIED-DEVICE |
| 6 | `ModsSet` bootcount | MISSING — `enabled:false` skipped the refusal | **CLOSED** | `Request::ModsSet` now calls `bootcount_clear` on both branches (`src/dispatch.rs:470-476`); the exec-probe exemption stays, the counter one does not |
| 8 | `inject.sh` pin fixtures | SOUND code, tests red | **CLOSED** | The pin table covers all six platform-owned references; the test fixtures ship the bundled loader and launcher bytes instead of synthetic ones. `cargo test --offline` → `53 passed; 0 failed` |
| 5 | preflight | UNSOUND/PARTIAL — 7 rows, and the backend runs none of them | **SCRIPT CLOSED, BACKEND STILL OPEN** | `scripts/preflight.ps1` now prints **9 rows**; with no headset it reports `SUMMARY: 0 PASS, 1 FAIL, 8 UNKNOWN, 0 SKIPPED -> exit 1` and `GATE CLOSED`. P-4 and P-5 both carry the command that would settle them. `grep -rn preflight src/ integrations/` still returns nothing: the backend does not call it |
| 4 | watchdog | MISSING — no code | **PARTIAL** | `docs/WATCHDOG.md` describes the lifecycle with every writer and reader named; the decision half lives in `src/backup.rs` as a pure function with tests. Nothing reads the counter at startup yet |
| 9 | probe | SOUND | **SOUND, with a softer promise** | Three-valued (`Outcome::{Executed,Refused,Unavailable}`) all the way to `dispatch::require`, which maps `None` to `E_STATE_UNKNOWN` (`src/exec_probe.rs:32-49`, `src/dispatch.rs:349-357`). The module no longer claims "every path removes the script": it tries, names the three mechanisms, and states the residue a dead transport leaves |

### Also closed since §1

- **`g3ctl`'s test-only `E0614`** (`crates/g3-dcs/src/opcode.rs:187`, `*b"vbx "[1..]` dereferenced an
  unsized slice): fixed as a type repair, not a deleted case — 189 tests, `EXIT=0`.
- **`cargo clippy --all-targets`**: the `if`-collapse warning at `src/package.rs:250` is gone; `src/backup.rs`
  has none. Both were mine.
- **`scripts/check.ps1` c-modules row**: every module directory is now on the clang include path and the
  `/* NT_TEST_DEPS: */` line is honoured, the same opt-in `run-tests.ps1` reads, so the two sweeps
  cannot disagree about which tests are healthy.

### Still open, and who has to close it

| Item | What is actually missing | Needs |
|---|---|---|
| P-1..P-9 in the backend | the script exists and is honest; `dispatch.rs` never runs it before the first write | code only |
| watchdog at startup | nothing reads the counter on a fresh launch, nothing escalates | code + one device observation |
| the restore route | `restore.sh` and `restore_steps` exist; no verb or command runs either | code only |
| every device acceptance in `workorders/F-safe-install.md` §7 | the gate refuses to write without a headset, correctly | the headset |
| the A/B slot model | documented and graded (`docs/SLOT-MODEL.md`); whether `unrd` exists on retail is UNKNOWN | `adb shell which unrd` |

The single line that matters: **the code that could not brick a headset is now gated by a backup that
runs, and the script that would recover it is checked by a test. What is still open is that nothing
in the product chooses to run either of them without a human, and no acceptance clause has been seen
on a device.**
