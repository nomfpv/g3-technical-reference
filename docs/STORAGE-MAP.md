# STORAGE-MAP — where the goggles' storage goes, and what is safe to touch

Read-only analysis. Paths are relative to `reference,research/`. Builds on `docs/BRICK-RISK.md` (§2, §3),
`docs/STARTUP-MAP.md` (§1.4-1.12, §5), `docs/FEATURE-VIDEO-PATH.md` (§3-4) and `docs/PLUGIN-MODULE-MAP.md` (§1);
those documents are cited, not re-derived. New evidence here comes from
`transport-research/03-bootstrap/bootstrap-script-REASSEMBLED.md`, `transport-research/04-vendor-behaviour/on-device-checklist.md`,
`transport-research/05-implementation/strings-core.txt` and `docs/source/g3-announcements.txt`.

**Grade key.** SPECIFIED = quoted tool output, string offset, or source line shows it. INFERRED = names, neighbours
or partition semantics only. UNKNOWN = needs the named command; every UNKNOWN below carries the one observation
that retires it.

**Shorthand.** `device.rs` = `integrations/toolya/device.rs`; `loader.c` = `natartos-source/src/natartos_loader.c`
under `goggles-backend/references/`; `manifest.json` = `goggles-backend/references/natartos-offline/manifest.json`.

---

## 1. The one command that answers the partition question

Everything in this document is conditional on which filesystem backs each path. One command settles it, because
`df` reports the mount point in its last field and the same mount point appears twice iff two paths share a
filesystem.

```sh
df -k /vendor/natartos /data/local/tmp /blackbox /tmp 2>/dev/null \
  | awk 'NR>1{printf "%-28s total_kb=%-10s avail_kb=%-10s mount=%s\n",$1,$2,$4,$6}'; true
```

| Property of the command | Grade | Evidence |
|---|---|---|
| rides the shell channel the backend already uses | SPECIFIED | `raw()` → `dev.shell_command` (`device.rs:19-24`); every existing command is a one-shot string through it |
| survives the `checked()` wrapper's exit-marker test | SPECIFIED | wrapper `( {script}\n ); r=$?; printf '\n__GOGGLESCTL_EXIT=%s\n' "$r"` (`device.rs:26-27`); trailing `; true` forces status 0 |
| `awk` exists on the device at a known path | SPECIFIED | `/system/xbin/busybox` (`0x00257611`, `0x00257572`, `on-device-checklist.md:81`); g3's own script calls `/system/xbin/busybox awk` (`bootstrap-script-REASSEMBLED.md:§2`). Caveat: `on-device-checklist.md:6` says not to assume it exists on this unit — check with `ls -l /system/xbin/busybox` first, and fall back to the toybox `df`/`awk` on `PATH` |
| `df` exists | SPECIFIED | `/system/xbin/busybox` and toybox both ship it; g3's checklist issues `df -h` (`on-device-checklist.md:307`) and `transport-research/06-build/g3ctl/tools/discover-device.sh:33` runs `df -h` |
| `df -k` accepts multiple paths | UNKNOWN (busybox `df` does, toybox `df` does) | if the device revision rejects multi-arg, run one path per call; `; true` keeps the exit status clean either way |

**Why this one command gates the rest of the file.** `df`'s `mount=` field tells you, without guessing:

1. whether `/vendor/natartos` shares a filesystem with `/data` — if yes, the runtime consumers in §5 compete with
   the install for the same free space;
2. whether `/blackbox` is its own partition (the checklist asks you to confirm exactly this:
   `on-device-checklist.md:317`);
3. therefore **whether clearing flight logs frees anything the install needs.** If `/blackbox` is a separate
   mount, clearing logs does not help a `/vendor/natartos` install at all.

---

## 2. On-device layout — every path this build writes

`manifest.json` names 12 references, all pinned under `ROOT` (`device.rs:7`). `allowed_remote` refuses anything
outside that prefix (`src/package.rs:100-108`), and `confined()` refuses a symlink on any component
(`device.rs:44-49`).

| Destination | Written by | file:line | Mode |
|---|---|---|---|
| `/vendor/natartos/natartos_loader.so` | `install` → `push_reference` | `device.rs:153`; pinned `src/package.rs:128` | 0644 |
| `/vendor/natartos/inject.sh` | `install` → `push_reference` | `device.rs:153`; required `src/package.rs:132` | 0755 |
| `/vendor/natartos/icons/natartos_icon_doom.rgba` | `install` | `device.rs:153` | 0644 |
| `/vendor/natartos/icons/natartos_icon_stream.rgba` | `install` | `device.rs:153` | 0644 |
| `/vendor/natartos/apps/stream/fb_receiver` | `install` | `device.rs:153` | 0755 |
| `/vendor/natartos/apps/doom/doom_goggles` | `install` | `device.rs:153` | 0755 |
| `/vendor/natartos/mods/hook_bitmap.so` | `install` / `push` | `device.rs:153`, `:176` | 0644 |
| `/vendor/natartos/mods/hook_menu.so` | `install` / `push` | `device.rs:153`, `:176` | 0644 |
| `/vendor/natartos/mods/hook_overlay.so` | `install` / `push` | `device.rs:153`, `:176` | 0644 |
| `/vendor/natartos/mods/hook_popen.so` | `install` / `push` | `device.rs:153`, `:176` | 0644 |
| `/vendor/natartos/mods/mod_doom.so` | `install` / `push` | `device.rs:153`, `:176` | 0644 |
| `/vendor/natartos/mods/mod_stream.so` | `install` / `push` | `device.rs:153`, `:176` | 0644 |
| `/vendor/natartos/mods/<stem>.json` | `push` only | `device.rs:177` | 0644 |
| `/vendor/natartos/manifest.json` | `install`, **last** | `device.rs:154` | 0644 |
| `/vendor/natartos/enabled/<file>` | `install`, `push`, `mods load/unload` | `device.rs:158`, `:178`, `:219` | touch/rm |
| `/vendor/natartos/…/.gogglesctl-<unique>` (temp) | `write_file` | `device.rs:55`, `:57` | then `mv -f` (`:60`) |
| `/data/.natartos_disabled` | `safe()` | `device.rs:127` | touch / rm |
| `/data/.natartos_bootcount` | `recover()` | `device.rs:185` | 4-byte O_TRUNC |
| `/data/local/tmp/gogglesctl-generation` | `start()` | `device.rs:137` | `printf >` |
| `/data/local/tmp/natartos_inject.log` | launcher redirect | `device.rs:137` → `inject-once.sh:5` | append |
| `/data/local/tmp/gogglesctl-exec-<unique>` | `exec_probe()` | `device.rs:64-68` | 0700, removed |
| `/data/local/tmp/screencap.bin` | `hook_overlay.so` via SIGWINCH | `device.rs:192`; `FEATURE-VIDEO-PATH.md:§3` | 8,294,400 B |
| `/data/local/tmp/natartos.log` | loader `log_open()` | `loader.c:32`, `:149` | 0644 append |
| `/data/local/tmp/fb_shared` | `fb_receiver` / `doom_goggles` | `PLUGIN-MODULE-MAP.md:§2` | 0666 |
| `/data/local/tmp/fb_pipe` | `mod_stream.so` (`mkfifo`) | `PLUGIN-MODULE-MAP.md:§2` | FIFO |
| `/data/local/tmp/fb_override`, `fb_stop`, `natartos_background`, `debug_script_*` | mods | `PLUGIN-MODULE-MAP.md:§2` | flags |
| `/data/.natartos_status` | loader `write_status()` | `loader.c:208-211` | 0644 O_TRUNC |

SPECIFIED: `dispatch.rs` and `integrations/toolya/` contain **zero** references to `statvfs`, `df`, `free_space`,
`ENOSPC` or `avail`, and **zero** references to `blackbox`, `sys_perf`, `emmc` or `flight`
(`grep -rnE … src integrations/toolya --include=*.rs --include=*.sh` returns nothing). That is the "no free-space
preflight and no log-clear step" claim, SPECIFIED by absence.

---

## 3. Reboot durability

| Path group | Durable across reboot? | Grade | Evidence / what settles it |
|---|---|---|---|
| `/vendor/natartos/**` (13 files above) | **Yes** — block-backed, survives | INFERRED | README:59-64: install "requires vendor to **already be writable**", no remount, no block-device work. A rw mount writes through. Settle: `sha256sum /vendor/natartos/natartos_loader.so` before and after one reboot |
| `/data/.natartos_bootcount`, `.natartos_disabled`, `.natartos_status` | **Yes** | SPECIFIED | the counter is only meaningful if it survives the crash it counts (`loader.c:25`, `STARTUP-MAP.md:§1.12`) |
| `/data/local/tmp/**` — the log, the marker, `fb_shared`, `fb_pipe`, `fb_override`, `fb_stop`, `screencap.bin`, `natartos_background`, `debug_script_*` | **Yes** — these accumulate | INFERRED | `/data/local/tmp` is a real directory on the `/data` partition, not tmpfs. Settle: same `df` from §1 — `mount=` identical to `/data/local/tmp`'s |
| `/tmp/v`, `/tmp/g3-stock-bootstrap.owner`, `/tmp/latest_flight_system_path` | **No** — tmpfs | INFERRED | `on-device-checklist.md:316` ("`/tmp` is `tmpfs` | reboot destroys `/tmp/v` and the owner file"), restated as UNTESTED at `:230`. Settle: `mount \| grep ' /tmp '` |
| `/blackbox/upgrade/g3-upload-*` (g3 staging) | **Yes** | INFERRED | `REMOTE_STAGING_DIR` (`g3ctl/crates/g3-dcs/src/staging.rs:28`); nothing in *this* repo writes it — `push()` returns `Unsupported` (`g3ctl/…/main.rs:572`, `BRICK-RISK.md:§1`) |
| `/blackbox/system/sys_perf/<n>/…` (flight logs) | **Yes**, and grows without our involvement | SPECIFIED that it exists and grows; INFERRED that `/blackbox` is separate | §4 |

**Consequence for the operator.** The durable-but-accumulating set is `/data/local/tmp/*`. Nothing in this build
ever removes `natartos.log`, `natartos_inject.log` or `screencap.bin`; `loader.c` opens the log `O_APPEND` with no
`O_TRUNC`, no size cap and no rotation (`grep -nE 'O_TRUNC|rotate|MAX_LOG|ftruncate|unlink' loader.c` matches only
the two `O_TRUNC` writes for bootcount/status, `:199` and `:208`). SPECIFIED. `snapshot()` deletes `screencap.bin`
before each capture (`device.rs:192`) but never after, so the last 7.91 MiB stays resident. SPECIFIED.

**Second consequence.** `logs()` cats the **entire** log regardless of the requested `n`:
`if [ -f /data/local/tmp/natartos.log ]; then cat /data/local/tmp/natartos.log; fi` (`device.rs:121-122`).
An unbounded log therefore makes every `logs.tail` an O(file size) ADB transfer. SPECIFIED.

---

## 4. The flight log — location and evidence

The primary statement, verbatim from the vendor running on this hardware (`docs/source/g3-announcements.txt`, FAQ,
NuclearSquirrel 11/17/26):

> **The website shows that my goggles are out of space and I need to clear logs. Is that normal?**
> Yes totally normal. The internal storage is constantly getting filled with flight logs and usually always nearly
> full. g3 needs a bit of space to install updates and will ask your permission to clear older logs. In some
> cases you may even be asked to reboot first. In that case an active flight log is taking up most of the space and
> those are not safe to delete. Rebooting will close the active log making it eligible for deletion.

The on-device paths behind that paragraph:

| Element | Literal | Offset / file:line | Grade |
|---|---|---|---|
| log root | `/blackbox/system/sys_perf/` | `0x140207A00`, `0x1402079D0` region; `strings-core.txt:1384`; `on-device-checklist.md:70` | SPECIFIED |
| log root, second ref | `/blackbox/system/sys_perf` | `0x140208838`; `strings-core.txt:1450` | SPECIFIED |
| active flight index | `emmc_index` (value `0`–`3`) | `0x140208770`; `strings-core.txt:1443`; range asserted `case "$flight" in 0\|1\|2\|3)` at `0x140208470` | SPECIFIED |
| active-flight marker | `cur_flight_is_` + index | `0x1402089A8`; `strings-core.txt:1462`; tested `[ -e /blackbox/system/sys_perf/cur_flight_is_"$flight" ]` | SPECIFIED |
| log file prefix | `ktop.log.` | `0x140208958`; `strings-core.txt:1460` | SPECIFIED literal; **INFERRED** that it is the whole basename (see below) |
| full log path built at run time | `/blackbox/system/sys_perf/"$flight/"ktop.log.*` | `0x2082F0` + `0x140208958`, quoted `"$flight/"` then bare `ktop.log.*` | SPECIFIED |
| 4 flight slots | `log_flights_num`, `log_slices_num` in `/system/etc/sys_perf_common.conf` | `0x140208868`, `0x140208880`, `0x140208748`; `strings-core.txt:1442,1452,1453` | SPECIFIED as keys; **values UNKNOWN** |
| rotation trigger | `compress_threshold` | `0x140208898`; `on-device-checklist.md:341-346` | SPECIFIED as key; value UNKNOWN |
| retention window | `log_rollback_period` | `0x1402088B0`; `strings-core.txt:1455` | SPECIFIED as key; value UNKNOWN |
| per-dir file cap the vendor enforces | 256 files | `count=$((count+1)); [ "$count" -le 256 ] \|\| exit 3` (`0x2082F0` fragment) | SPECIFIED |

**Caveat on the `ktop.log.` literal — stated, not smoothed over.** The reconstructed guard is
`for f in "/blackbox/system/sys_perf/$flight/"ktop.log.*; do …` (`bootstrap-script-REASSEMBLED.md:§2`). The quoted
`"$flight/"` closes immediately before `ktop.log.*`, so the on-device basename is `<dir>/ktop.log.<digits>`. The
leading `k` reads like the tail of a longer stem clipped at the fragment boundary
(`0x140208958` is a 10-byte literal; the 15-byte entry above it, `0x140208928`, is the injection payload and ends
in the same `ktop.log.` prefix). Do not assume the full stem from the fragment.
**Settle with one command:** `ls -la /blackbox/system/sys_perf/*/` — the real filenames are the truth, and they
also confirm whether the dir holds `<digits>` slices or `.tar.gz` archives.

**What the guard proves about the active log.** The vendor refuses to run unless the active index is readable, in
`0..3`, matches the value it computed, and `cur_flight_is_"$flight"` exists. It also refuses if
`/tmp/latest_flight_system_path` exists or is a symlink, and refuses entirely if the per-dir file count exceeds 256.
SPECIFIED (`bootstrap-script-REASSEMBLED.md:§2`). Read plainly: **a nearly-full log dir makes the vendor's own
installer refuse before it touches anything** — the "out of space" wall is a hard precondition, not a warning.

**Do not write here.** Any file matching `ktop.log.*` placed in `/blackbox/system/sys_perf/<flight>/` is root code
execution through the log compressor's unquoted interpolation, and the vendor's own payload is exactly that
(`0x140208928` = `ktop.log.999999;x=${PATH:0:1};sh ${x}tmp${x}v`). SPECIFIED. `on-device-checklist.md:815-820` says
the same as a rule, `on-device-checklist.md:§8.2 item 1` repeats it. This document adds nothing new here except the
storage framing: **the log dir is the one place on the device where "make space" and "run as root" are the same
directory.**

---

## 5. Closing the active log — exact procedure

The vendor states the mechanism but not the command. This is the procedure derived from it plus the artefacts.

**What "closed" means.** The active flight is the index in `emmc_index`, corroborated by the marker
`cur_flight_is_<index>`. "Close" = that flight stops being the active one, so its slice files are no longer being
appended to and are therefore deletable. The vendor asserts a reboot does this (quote in §4). **The mechanism by
which reboot advances the index is UNKNOWN** — no artefact in this tree shows it.
Settle it: read `emmc_index` and list `/blackbox/system/sys_perf/` immediately before and after one reboot; if the
index advanced or the old `cur_flight_is_N` disappeared, the FAQ mechanism is confirmed on hardware.

### 5.1 The procedure (destructive step needs a human yes)

| Step | Command | What it does |
|---|---|---|
| 1. measure | §1 `df` command | records `avail_kb` for the mount holding the flight logs |
| 2. identify the active flight | `f=$(cat /blackbox/system/sys_perf/emmc_index); printf '%s\n' "$f"; ls -d /blackbox/system/sys_perf/cur_flight_is_*` | prints the active index and the markers. The index with a matching marker is **ACTIVE — untouchable** |
| 3. confirm the guard's own preconditions | `case "$f" in 0\|1\|2\|3) echo ok;; *) echo REFUSE;; esac` | the vendor refuses outside `0..3`; so do we |
| 4. **reboot to close it** | `sync`, then reboot (`device.rs:231` → `RebootType::System`) | the vendor's stated claim: the active log closes and becomes eligible |
| 5. **verify it closed** | `f2=$(cat /blackbox/system/sys_perf/emmc_index); printf 'now=%s was=' "$f2"; ls -d /blackbox/system/sys_perf/cur_flight_is_*` | **closed iff `f2 != f`, or `cur_flight_is_$f` is gone.** A third check: `ls -l /blackbox/system/sys_perf/$f/` twice, 60 s apart — mtimes must stop advancing |
| 6. delete only from a non-active dir | `for d in /blackbox/system/sys_perf/*/; do n=${d%/}; n=${n##*/}; case "$n" in ''\|*[!0-9]*) continue;; esac; [ "$n" = "$f2" ] && continue; echo "would clear $d"; done` | dry run first: prints dirs that are numeric **and** not the active index |
| 7. execute | same loop with `rm -f` on `"$d"` + `ktop.log.*` only | deletes slice files, oldest flight first, never the active dir, never a non-matching name |
| 8. flush + re-measure | `sync`, then §1 `df` | confirms the space actually came back |

**Non-negotiable constraints on step 7** (each one is a refusal condition, not advice):

- never the directory whose index equals the current `emmc_index` — that is the vendor's own refusal condition;
- never anything that does not literally match `ktop.log.*` — a stray name in that dir can be executed as root;
- never `/tmp/latest_flight_system_path`, and never `>` over an existing file anywhere under `/blackbox`;
- never `/vendor` or `/system` (the vendor asserts both are `ro` with exactly one mount entry each before it runs);
- `sync` before any reboot and after any delete.

**Verification target.** Step 5 is the check the task asks for: *did the log close?* Two independent reads —
index value, and marker presence — plus the mtime-advance check. If all three say "still active", the log did not
close and step 6 must not run.

**Grade.** Step 4's effect: INFERRED from the vendor's own sentence (§4 quote), mechanism UNKNOWN. Steps 2, 3, 6,
7: SPECIFIED against the vendor's guard logic (index range, marker name, `ktop.log.` prefix, 256-file cap). Step 8:
SPECIFIED (`df`). Deletion itself is irreversible and has **no** typed confirmation anywhere in this build — see §8
gap 4.

---

## 6. Minimum free space before an install, and why that number

Payload measured from `manifest.json` → 12 references, summed with their real sizes on disk:

| Item | Bytes | MiB |
|---|---|---|
| full pushed tree (12 references) | 2,535,475 | 2.418 |
| largest single reference (`doom_goggles`) | 1,261,256 | 1.203 |
| **peak during a reinstall** = existing tree + one temp | **3,796,731** | **3.621** |
| largest single plugin (`hook_overlay.so` 69,200 + descriptor 91) | 69,291 | 0.066 |
| peak during a `plugin.install` = temp + destination for the largest file | 138,400 | 0.132 |

Why the reinstall figure is the peak: `write_file` writes `<parent>/.gogglesctl-<unique>` and only then
`mv -f` (`device.rs:55-60`). `mv` within one directory is a rename, so no second copy is ever made — but for the
duration of the temp write the **old** destination still exists beside it. Worst case is the largest reference
written over an intact tree: 2,535,475 + 1,261,256.

### 6.1 Floors

| Operation | Filesystem | Floor | Why this number |
|---|---|---|---|
| `platform.install` / `install --local` | the fs backing `/vendor/natartos` | **8 MiB free** | 3.621 MiB peak, doubled for margin, plus ext4 4 KiB block rounding across 12 files (≤48 KiB) and directory/inode slack. The doubling is not decoration: `install()` (`device.rs:147-160`) has no rollback, so it must never run at a one-block margin |
| `plugin.install` / `push` | same | **2 MiB free** | 0.132 MiB peak + the enabled-flag `sync`; sized for "tree already present, one mod replaced" |
| `snapshot` + `stream` + `doom` runtime | the fs backing `/data/local/tmp` | **32 MiB free** | `fb_shared` is `0xFD2040` = 16,588,864 B (15.82 MiB, both slots, `PLUGIN-MODULE-MAP.md:§2`) + `screencap.bin` 8,294,400 B (7.91 MiB) + unbounded `natartos.log`. 15.82 + 7.91 = 23.73; 32 leaves headroom for the log |
| any g3-style DCS staging push | the fs backing `/blackbox/upgrade` | **UNKNOWN** | the capsule/core bundle sizes are not in this tree — `on-device-checklist.md:65-67` records their contents as "unknown". Settle: read the bundle size off the listing page, then apply the same tree-plus-largest-temp rule |

### 6.2 Two traps in applying the floor

1. **A floor measured on the wrong mount is worse than no floor.** If `/blackbox` is its own partition, clearing
   1 GiB of flight logs does not move a `/vendor/natartos` install by one byte. §1 answers this; do not assume.
2. **`/vendor` must already be writable** (README:59-64). A full or `ro` `/vendor` fails the install at the first
   `push`, and there is no remount, no SELinux patch and no block-device path in this build — SPECIFIED by that same
   README paragraph and by the absence of any such call in `device.rs`.

---

## 7. Failure mode when space runs out mid-write

Restated from `BRICK-RISK.md:§3` with space as the trigger. The guarantee that holds: **a truncated file never
reaches its destination**, because `write_file` reads the temp back and compares SHA-256 before `mv`
(`device.rs:58-59`). The guarantees that do not hold are tree-level, not file-level.

| Interruption point | State if ENOSPC hits here | Compensation | Grade |
|---|---|---|---|
| `device.rs:57` temp write | push fails; hash compare never runs; `device.rs:62` `rm -f` removes the temp; destination untouched | the `rm -f` runs only while the process lives | SPECIFIED |
| temp removed but space still gone | **the temp already consumed the last free blocks**, so the retry starts from a lower baseline and can fail the same way | none — no backoff, no re-measure | INFERRED |
| `device.rs:153` reference loop | a mix of new and old files inside `/vendor/natartos`, manifest still the old one (`:154` is last) | none; `start()` (`device.rs:130`) launches whatever is on disk | SPECIFIED |
| `device.rs:154` manifest | **new loader + new mods + old manifest.** `status` then reports the old `natartos_version` (`device.rs:101`) while the bytes in place are new — silent skew between reported and actual | none | SPECIFIED |
| `device.rs:158` enabled flags | some flags set, some not; the unset mod is silently absent from `LD_PRELOAD` at the next launch (`inject-once.sh:26`) | none | SPECIFIED |
| `device.rs:137` generation marker | `printf '<gen>' > /data/local/tmp/gogglesctl-generation` truncates first, so it frees before it writes — but a *longer* new generation is the one case that needs free blocks. Failure leaves a stale marker → `health()` sees the old generation and returns `E_PLUGIN_NOT_LOADED` although the loader is healthy | none | INFERRED |
| `device.rs:185` bootcount clear | 4-byte O_TRUNC over an existing 4-byte file: truncate frees before write, so this succeeds even at 0 free | read-back check `:186` | SPECIFIED by the O_TRUNC ordering |
| `loader.c:149` loader log open | `O_APPEND\|O_CREAT` with **no** `O_TRUNC` — a new append costs fresh blocks. On failure `g_log_fd` stays `-1` and every `log_line` returns early (`loader.c:146,153`): **all diagnostics silently vanish** | none | SPECIFIED |
| `loader.c:199-201` bootcount increment | `if (fd < 0) return;` and `sys_write`'s return value is discarded — a short write leaves a torn counter. Same O_TRUNC ordering as above means this usually survives at 0 free; it fails only when the file is absent (first-ever launch) or the write is short. A torn counter is refused as unknown by the host (`WIRE-CONTRACT.md:§4`) | none | SPECIFIED code path; narrow trigger |
| `loader.c:208-210` status write | same shape; a failed short write leaves a 0-byte status, which `protocol::bootcount_pending`-style parsing treats as unknown → `E_STATE_UNKNOWN`, `gate` refuses mutations (`BRICK-RISK.md:§4`) | fail-closed on the host | SPECIFIED |

**The one-sentence reading.** Space exhaustion does not corrupt a file — it corrupts a *transaction*, and the
transaction has no journal (`BRICK-RISK.md:§5`). The device ends up running a new loader against an old manifest,
reporting a version that is not on disk, with the host's own gate locked by an unreadable status file. Nothing in
that state is unrecoverable (`recover()` and `safe on` still work, `BRICK-RISK.md:§4`), but nothing in this build
detects it either.

---

## 8. Gaps this document exposes

| # | Gap | file:line | Consequence |
|---|---|---|---|
| 1 | No free-space preflight anywhere before a write | absent across `src/` + `integrations/toolya/` (SPECIFIED by grep, §2) | the first symptom of a full disk is a failed step list, not a refusal |
| 2 | No `df`/`space` command in the toolya argv set | `device.rs:207-235` (status, mods, logs, safe, push, start, install, uninstall, recover, snap, reboot — no space arm) | §1's command has to ride the generic shell channel or be added as a new arm |
| 3 | No log-clear step and no flight-log awareness | absent (SPECIFIED by grep, §2) | the vendor on the same hardware treats this as mandatory; we treat it as invisible |
| 4 | Log deletion has no typed confirmation | absent — `dispatch::confirmation` covers install / uninstall / reboot / recover / safe-off only (`BRICK-RISK.md:§1`) | if a clear step is added it must reuse that pattern, and must not be reachable from `mods unload`'s gate bypass |
| 5 | `natartos.log` grows without bound and is fully `cat`-ed on every `logs.tail` | `loader.c:149` (no cap), `device.rs:121-122` (full read) | unbounded `/data` growth on a device the vendor already calls "always nearly full" |
| 6 | `screencap.bin` (7.91 MiB) is removed before each capture but never after | `device.rs:192` | a permanent 7.91 MiB resident allocation on `/data` |
| 7 | Stale `/data/local/tmp/fb_*` flags survive a relaunch | `STARTUP-MAP.md:§5` | a stale `fb_override`/`fb_stop` is a durable-state hazard, not a space one, but it lives in the same directory |

---

## 9. Unknowns, each with the observation that settles it

| # | Unknown | Settle with |
|---|---|---|
| 1 | Is `/blackbox` its own filesystem, and does clearing flight logs help our install at all? | the §1 `df` — compare `mount=` across the four paths |
| 2 | What filesystem backs `/vendor/natartos`, and how much is free on it? | the §1 `df` |
| 3 | Is `/tmp` tmpfs (making `/tmp/v` non-durable)? | `mount \| grep ' /tmp '` |
| 4 | The real flight-log basename behind the `ktop.log.` fragment | `ls -la /blackbox/system/sys_perf/*/` |
| 5 | The values of `log_flights_num`, `log_slices_num`, `compress_threshold`, `log_rollback_period` | `cat /system/etc/sys_perf_common.conf` — `on-device-checklist.md:336` calls this the highest value-per-keystroke command in that document |
| 6 | Does a reboot actually advance `emmc_index` / clear `cur_flight_is_<n>`? | §5 step 4-5, one reboot, two reads |
| 7 | Does `/data/local/tmp` survive a reboot on this firmware? | write one file, reboot, `ls -l` |
| 8 | Sizes of the g3 capsule/core bundles, needed for a `/blackbox` floor | read them off the listing page; nothing in this tree carries them |
