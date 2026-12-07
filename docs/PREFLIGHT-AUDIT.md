# Preflight audit — `scripts/preflight.ps1` vs `workorders/F-safe-install.md` §3

Audited 2026-12-06. Read-only audit; no product file was changed. Grades: SPECIFIED = observed here,
INFERRED = read from code/docs only, UNKNOWN = needs the device.

## Headline

1. **The script is not wired into the backend.** `grep -ri preflight` over `goggles-backend` (excluding `target/`)
   hits only `CONTRACT.md` lines 139/316/317, which use the word for the existing `status`-then-act step. Nothing in
   `src/` or `integrations/toolya/` invokes `scripts/preflight.ps1` or runs `df`, `emmc_index`, `cur_flight_is_*`
   or any half-installed listing. F-safe-install §3.1 says "the backend calls the same checks before step 5". It does not.
2. **The script implements 7 rows, not 9.** Rows are numbered 1–7 and do not match P-1…P-9. The exec probe (P-7) is
   folded into row 2; P-9 (inject.sh identity) is absent; the design's "nine rows" acceptance (F-safe-install:261) fails.
3. **No-device run exits 1 as required** (output below).
4. **The backend has gained part of the gate on its own** (not via the script): firmware pin (`dispatch.rs:109-134`,
   called at `:599` and `:671`), bootcount, uid, three-valued exec probe, all in `gate()` (`dispatch.rs:283-390`).
   F-safe-install §3's "Today" column is stale for P-3 and P-7.

## No-device run (SPECIFIED)

`powershell -NoProfile -ExecutionPolicy Bypass -File scripts\preflight.ps1`, adb 1.0.41 present, no headset:

```
Device present / identified | FAIL    | no PnP node for USB\VID_2CA3&PID_0020 (goggles not attached)
ADB reachable / root        | UNKNOWN | adb devices: 0 devices attached - probe not executable (rc=0)
Firmware identity           | UNKNOWN | no device serial available; expected pin=v01.00.1600; actual value not read
Free space                  | UNKNOWN | no device serial; avail_kb not measured; floors are 8192 KiB ... 32768 KiB ...
Active flight log           | UNKNOWN | emmc_index not read; reboot condition unknown. ACTION ...
Bootcount / last install    | UNKNOWN | counter not read; ...
Not half-installed          | UNKNOWN | tree not listed; ...
SUMMARY: 0 PASS, 1 FAIL, 6 UNKNOWN, 0 SKIPPED -> exit 1
GATE CLOSED: ...
exit code: 1
EXIT=1
```

UNKNOWN rows do produce exit 1: `preflight.ps1:697` sets 1 on `FAIL > 0 -or UNKNOWN > 0`. Not exercised here: the
attached-device paths (nothing could be attached), and a UNKNOWN-only run (the FAIL in row 1 alone would also give 1;
the six UNKNOWN rows plus the line-697 condition are the evidence, I did not isolate them).

## Table

Script row ≠ design id; mapped below. "Command verified" = run on a real headset; none is, the script itself labels
every device command `UNVERIFIED-DEVICE`. "Wired" = called by the backend.

| Design check | Script row | Implemented | FAIL/UNKNOWN split correct | Observed value printed | Command verified | Wired into backend |
|---|---|---|---|---|---|---|
| P-1 device 0x2CA3/0x0020 | 1 | yes, `Get-PnpDevice` match on `VID_2CA3&PID_0020` | mostly: 0 nodes = FAIL, >1 = FAIL, cmdlet error = UNKNOWN. Weak: "absent" is FAIL, but the design wants a refusal either way, so harmless. Does not confirm the node is the ADB interface | yes (instance id, serial) | host side SPECIFIED to run (0 nodes). Match on a real unit UNVERIFIED | **No.** Backend relies on toolya `device.present`; no VID/PID enumerator (§3 row stands) |
| P-2 ADB + uid 0 | 2 | yes, `id -u` then exec probe | yes: no adb / 0 devices = UNKNOWN, uid≠0 = FAIL, no marker = UNKNOWN | yes (`uid=…; exec_probe=…`) | adb launch SPECIFIED; shell wrapper UNVERIFIED-DEVICE | **Partly, independently:** `gate()` `dispatch.rs:317-359` (adb, uid) |
| P-3 firmware == pin | 3 | yes, `getprop ro.build.display.id` only | mostly: unreadable = UNKNOWN, build ≠ 1600 = FAIL, unparseable = UNKNOWN. **Diverges from backend:** backend also reads `ro.build.version.incremental` and accepts alias `38460` (`protocol.rs:213-286`); script reads display.id only, so it can FAIL a unit the backend passes. FIRMWARE-PIN §7 item 1 says the property carrying the pin is itself UNKNOWN | yes (actual + expected) | UNVERIFIED-DEVICE; property choice UNKNOWN per FIRMWARE-PIN §7.1 | **Yes, in Rust, not the script:** `firmware_requirement` before first write (`dispatch.rs:599`, `:671`) |
| P-4 free space per mount | 4 | yes, STORAGE-MAP `df -k … \| awk` | mostly: no row for a floor-bearing path = UNKNOWN, below floor = FAIL. Flaws: (a) `/vendor/natartos` does not exist on a fresh device, `df` errors, row is dropped, check returns UNKNOWN forever before the first install; (b) the 32 MiB `/data/local/tmp` floor is a *runtime* floor (STORAGE-MAP:230), applied to install; (c) plugin floor 2 MiB (:229) not used; (d) `/blackbox` has no floor and is informational only, yet it is where "chronically full" lives; (e) `-SkipSpace` turns the row SKIP, which counts in neither FAIL nor UNKNOWN, so exit can be 0 with space unmeasured (warns, but exits 0) | yes (avail_kb, floor, mount) | UNVERIFIED-DEVICE; STORAGE-MAP:35 says multi-arg `df` is UNKNOWN. Transport byte-exactness for the awk string was SPECIFIED by the script's author (not re-run here). Line citations `STORAGE-MAP.md:214-219` in the script are stale: floors are now at `:228-230` | **No.** No `df`/space code exists in the backend |
| P-5 active flight log closed | 5 | yes (read-only; never reboots) | **No.** One snapshot cannot say "closed". STORAGE-MAP:183: closed iff the index advanced across a reboot. While the headset runs, `emmc_index` always has a matching `cur_flight_is_N`, so the check FAILs essentially always and cannot reach PASS until after a reboot **and** then only by the marker being absent, which STORAGE-MAP:172 lists as UNKNOWN. Also the design says a log is only a hazard if space must be freed; the check gates every install | yes | UNVERIFIED-DEVICE; reboot mechanism UNKNOWN (STORAGE-MAP:171, §7 item 6) | **No** |
| P-6 bootcount clear | 6 | yes | mostly: 0 = PASS, ≠0 = FAIL, wrong length / unreadable = UNKNOWN. **Silent-pass risk:** a missing counter file is PASS, detected by matching `No such file\|not found` in stderr; `adb exec-out cat` stderr text is not verified, and a differently worded error falls to UNKNOWN (safe), but a "no such file" from a vanished mount would pass | yes (counter, loader_status, disabled flag) | UNVERIFIED-DEVICE | **Yes, independently:** `pending()` and `gate()` in `src/dispatch.rs` (was lines 272 / 325-341; the backend file has been rewritten, so cite by function name) for mutations. Still skipped for `ModsSet{enabled:false}` per design |
| P-7 exec probe distinguishable from error | 2 (folded) | yes, probe copied from `device.rs:64-69`; 125 reported as "probe file could not be created" | yes: `execValue` 0 = ok, 125 / non-zero numeric = **FAIL** (the design wants 125 to be UNKNOWN, not "device refused"), missing marker = UNKNOWN | yes (`exec_probe=…`) | UNVERIFIED-DEVICE. The probe **writes** `/data/local/tmp/gogglesctl-exec-preflight` and runs it, which contradicts the header's "read-only" claim | **Yes:** three-valued, `exec_probe.rs`, `dispatch.rs:360-379`. Design's "B-9 collapse" is already fixed in the backend |
| P-8 not half-installed | 7 | yes | yes for the cases it classifies. Gap: loader+manifest+inject.sh all present is PASS without checking manifest content or hashes, so a complete-but-stale or corrupt tree passes. The `UNKNOWN` default at `:620` is reached by no branch I could find (all combinations are covered), so a parse oddity is the only route to UNKNOWN | yes (flags + entry count) | UNVERIFIED-DEVICE; `ls … \| wc -l` and `$(…)` assume the device shell supports them | **No** (backup.rs recognises a half-finished install for restore, not as a pre-write gate) |
| P-9 inject.sh is the expected one | none | **No row.** | n/a | n/a | n/a | **Partly in Rust, host side only:** `package.rs:110,139-140,253` refuses a package whose `inject.sh` is not the bundled launcher. Nothing hashes the file already on the device |

## Other defects found

- **Header claims "read-only … never writes" but row 2 creates and executes a file in `/data/local/tmp`.** Accurate wording: writes one
  self-deleting probe file.
- **Rows 5, 6, 7 shell out through `Invoke-Adb` without the exit marker**, so a transport failure is distinguished from "empty output"
  only by stderr text. Row 4 and 2/3 use the marker; the others do not.
- **`device_command_verified` in `-Json` is `($r.device_command -eq '')`**, i.e. true only for rows that run no device command. Honest, but
  consumers must not read it as "this command worked on a device"; it never can say that today.
- **Row 1 PASS does not feed row 2.** It extracts a serial from the PnP instance id; the ADB serial can differ. If PnP passes and `adb
  devices` is empty, row 2 is UNKNOWN (correct); if both exist with different serials, the later device rows use the adb serial (correct).
- **Doc/line drift:** many `file:line` citations in the script (`STORAGE-MAP.md:214-219`, `:25`, `:179`, `:182`) predate edits; `:25` and
  `:179` still land on the right command, `:214-219` does not.
- **Command invention check:** all commands trace to `STORAGE-MAP.md:25,180`, `device.rs:64-69,99,154`, `FIRMWARE-PIN.md:55`. None invented.
  But "traces to a doc" is not "observed on the headset": nothing here has run against hardware. Per the evidence rule, grade all
  device commands UNVERIFIED until a unit run exists (FIRMWARE-PIN §7 item 1 is the one command that settles the property).
- Third-party tree `goggles3-community/…display-unit-master` was **not** used to grade anything above (REPORTED-BY-SOURCE only).

## Shortest list of changes to make it trustworthy

1. **Make the backend run it or own the checks.** Pick one: (a) add a `preflight` request that runs these same checks in Rust before
   `safe_on` at `dispatch.rs:626` / `:673` and returns the nine rows on the wire (new fields only, CONTRACT v1); or (b) have install call the
   script and refuse on exit ≠ 0. (a) is the design's own §3.1. Today P-4, P-5, P-8, P-9(device) and P-1 are not enforced anywhere.
2. **Renumber the rows to P-1…P-9** and add P-9 (device `inject.sh` sha256 against the bundled launcher); split P-7 out of row 2 and make 125 /
   "no marker" UNKNOWN, not FAIL.
3. **Fix check 5**: take two snapshots across the operator's reboot, or reduce it to "report only unless space is short"; a single
   snapshot cannot return PASS.
4. **Fix check 4**: tolerate a missing `/vendor/natartos` by `df`-ing its nearest existing parent; use the install floors (8 MiB, 2 MiB) for
   install and drop the runtime 32 MiB floor; give `/blackbox` a floor or state why not; make `-SkipSpace` exit non-zero or remove it.
5. **Align P-3 with the backend** (read `ro.build.version.incremental` too, accept alias `38460`), or call the backend's verdict.
6. **Run it once on the headset** and replace `UNVERIFIED-DEVICE` with quoted output; fix the stale line citations; correct the "read-only" header.
