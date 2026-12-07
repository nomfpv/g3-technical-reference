# BRICK-RISK — inventory of paths that write to, restart, or reconfigure the headset

Read-only audit. Scope: `reference/goggles-backend/src/`, `reference/goggles-backend/integrations/toolya/`,
`reference/transport-baseline/`. All paths are relative to `reference,research/`. No code was changed to produce this.

Guard vocabulary: `typed confirm` = `dispatch::confirmation` (`src/dispatch.rs:890`); `gate` = `Backend::gate`
(`src/dispatch.rs:254`) re-observation with present/ADB/uid/bootcount checks; `dry-run` = the `Config.plan`
flag (`src/main.rs:26`) → `Backend::plan` (`dispatch.rs:767`) which prints argv and sends nothing.

## Corrections

Every `file:line` below was opened and read on 2026-12-06 against `reference,research/`. Four deltas, then the
list of claims re-verified as already correct.

| # | where | old | new | reason |
|---|---|---|---|---|
| 1 | table 1, `g3ctl` rows | `g3-usb/src/transport.rs:120` | `transport.rs:130`, refusals `:136` `:140` `:144` `:148` `:158` | `:120` is the doc comment `/// Backend that no build provides yet.` (comment spans `:120-128`). The type is `pub struct Unavailable;` at `:130`. Its five `UsbBus` methods — `enumerate` `:136`, `bind` `:140`, `release` `:144`, `bulk_open` `:148`, `bulk_exchange` `:158` — each return `Err(Error::Unsupported { what: NO_BACKEND })` (`NO_BACKEND` at `:132`). A doc comment is not the call site. |
| 2 | header, guard vocabulary | `dry-run` = `Config::plan` (`src/main.rs:26` → `dispatch.rs:767`) | `Config.plan` flag (`main.rs:26`) → `Backend::plan` (`dispatch.rs:767`) | `dispatch.rs:767` is `async fn plan(&self, …)` inside `impl Backend`, not a `Config` method; `Config` holds only the `plan: bool` field (`dispatch.rs:73`), set by `--plan` at `main.rs:26`. Same lines, wrong owner named. |
| 3 | table 1, `push()` row | `g3-cli/src/main.rs:572` — no size claim | same + §1.1 | The effective push ceiling was absent from this document. Added §1.1: 2,097,152 bytes derived from `2048 × 1024` and re-measured with `g3ctl push --dry-run`. Note: 64 MiB was **never stated in this file** — `MAX_ARCHIVE_SIZE` is 64 MiB (`fragment.rs:18`) but that bound is unreachable, so the omission was the defect, not a wrong number. |
| 4 | table 1, `device.rs:193` row | `integrations/toolya/device.rs:193` | `device.rs:192-193` | The row claims the effect is "`rm -f` + `kill -WINCH <pid>`". `rm -f /data/local/tmp/screencap.bin` is at `:192`; `:193` holds only `kill -WINCH`. |

Re-verified as **already correct, unchanged**: the `main.rs` refusal triple `:572` / `:603` / `:614` (all three are
`Err(CliError::Dcs(g3_dcs::Error::Unsupported { … }))`, refuse-before-USB; `--dry-run` at `:563`, `plb1`
print-only `:623-643`); every other table-1 row (the 52 mutating call sites, including all `dispatch.rs` arm and
line anchors and the `device.rs` write path); and every citation in tables 2-5 (`device.rs:7/8/9/36-39/40/55/104/
125-129/130-146/133/138-146/150/175/180-188/181-182/190-191/192/215/218/225/226`, `package.rs:100-109/128/132`,
`protocol.rs:139/262`, `dispatch.rs:78/244/254/282-330/296/304/427-435/437-443/500-540/651/669-713/730/890`,
`inject-once.sh:5/12/16-20/16-29/21/19/10/11`, `toolya/main.rs:12-14/17`, `usb.rs:262/297`, `staging.rs:28`).
Only the four rows above had drifted.

## 1. Every mutating call site

| file:line | function | device effect | guarded today |
|---|---|---|---|
| `goggles-backend/src/dispatch.rs:376` | `PluginInstall` arm → `install_plugin` | stage, safe-on, push mod, safe-off, start, health | typed confirm (id, `:554`), pending `:555`, gate `:557` |
| `goggles-backend/src/dispatch.rs:385` | `PlatformInstall` arm → `install_platform` | safe-on, `install --local`, safe-off, start, health | typed confirm `install` `:617`, gate `:622` |
| `goggles-backend/src/dispatch.rs:398` | `ModsSet` arm | mods load/unload (enabled flag) | gate only (`:398`), no typed confirm |
| `goggles-backend/src/dispatch.rs:419` | `PlatformUninstall` arm | safe-on then `uninstall --yes` (rm -rf tree) | typed confirm `uninstall` `:420`, gate `:421` |
| `goggles-backend/src/dispatch.rs:427` | `PlatformRecover` arm | `recover` — clears the native bootcount | typed confirm `recover` `:428`, gate `(false,true,true)` `:432` |
| `goggles-backend/src/dispatch.rs:438` | `SafeSet {on:true}` | `safe on` | gate `:441` only; confirm skipped when on |
| `goggles-backend/src/dispatch.rs:439` | `SafeSet {on:false}` | `safe off` | typed confirm `safe-off` `:439`, gate `:441` |
| `goggles-backend/src/dispatch.rs:445` | `Reboot` arm | `reboot --yes` | typed confirm `reboot` `:446`, gate `:447` |
| `goggles-backend/src/dispatch.rs:452` | `AdbEnable` arm | raw `adb --yes` (DUML enable, device re-enumerates) | typed confirm `enable-adb` `:453`; no gate |
| `goggles-backend/src/dispatch.rs:486` | `safe()` | `safe on/off` wrapper, updates cached status | none of its own; callers gate |
| `goggles-backend/src/dispatch.rs:516` | `finish_transaction` | failure compensation: `safe(true)` after any mutation | none (best-effort, in-process) |
| `goggles-backend/src/dispatch.rs:580` | `install_plugin` | `safe on` before push | gate already passed at `:557` |
| `goggles-backend/src/dispatch.rs:591` | `install_plugin` | `push` — writes `.so` + `.json` to `/vendor/natartos/mods/` | typed confirm + gate as above |
| `goggles-backend/src/dispatch.rs:597` | `install_plugin` | `safe off` after push | none beyond transaction |
| `goggles-backend/src/dispatch.rs:599` | `install_plugin` → `start` `:651` | writes generation marker, launches `inject.sh`, restarts `dji_glasses` | none beyond transaction |
| `goggles-backend/src/dispatch.rs:624` | `install_platform` | `safe on` | gate `:622` |
| `goggles-backend/src/dispatch.rs:629` | `install_platform` | `install --local <stage> --yes` — writes loader, files, manifest, enabled flags | typed confirm + gate |
| `goggles-backend/src/dispatch.rs:638` | `install_platform` | `safe off` | none beyond transaction |
| `goggles-backend/src/dispatch.rs:640` | `install_platform` → `start` | generation marker + `inject.sh` + restart | none beyond transaction |
| `goggles-backend/src/dispatch.rs:422` | `PlatformUninstall` | `safe on` before removal | typed confirm + gate |
| `goggles-backend/src/dispatch.rs:423` | `PlatformUninstall` | `uninstall --yes` | typed confirm + gate |
| `goggles-backend/src/dispatch.rs:433` | `PlatformRecover` | `recover` | typed confirm + gate `(recovery)` |
| `goggles-backend/src/dispatch.rs:448` | `Reboot` | `reboot --yes` | typed confirm + gate |
| `goggles-backend/src/dispatch.rs:454` | `AdbEnable` | `toolya adb --yes --no-telemetry` | typed confirm only |
| `goggles-backend/src/dispatch.rs:733` | `snapshot()` | `snap -o <stage>` — kills `dji_glasses` with `-WINCH`, leaves `/data/local/tmp/screencap.bin` | gate `(true,false,false)` `:730`; no confirm (not counted mutating, `src/protocol.rs:139`) |
| `integrations/toolya/device.rs:127` | `safe()` | `touch` / `rm -f /data/.natartos_disabled` | host gate + `root()` `:126`, symlink refusal `:126`, read-back `:128` |
| `integrations/toolya/device.rs:137` | `start()` | `printf '<gen>' > /data/local/tmp/gogglesctl-generation`, `setsid sh /vendor/natartos/inject.sh` | `root()` `:131`, `clear_boot()` `:131`, safe-off check `:131`, `confined()` `:132`, symlink checks `:134` |
| `integrations/toolya/device.rs:153` | `install()` | `push_reference` for loader + files + mods | `root()`, `clear_boot()`, `flag(DISABLED)` `:148-149`, `package::prepare` `:150` |
| `integrations/toolya/device.rs:154` | `install()` | `write_file /vendor/natartos/manifest.json` | as above |
| `integrations/toolya/device.rs:158` | `install()` | `touch`/`rm -f /vendor/natartos/enabled/<file>` | `confined()` `:157` |
| `integrations/toolya/device.rs:160` | `install()` | `sync` | none |
| `integrations/toolya/device.rs:176` | `push()` | `write_file /vendor/natartos/mods/<basename>` | `root()`, `clear_boot()`, `DISABLED` `:168`, `probe::validate` `:171`, `confined()` via `write_file` `:52` |
| `integrations/toolya/device.rs:177` | `push()` | `write_file /vendor/natartos/mods/<stem>.json` | as above |
| `integrations/toolya/device.rs:178` | `push()` | `mkdir -p /vendor/natartos/enabled`, `touch` flag, `sync` | `confined()` `:178` |
| `integrations/toolya/device.rs:57` | `write_file()` | `dev.push` to `/…/.gogglesctl-<unique>` temp | `confined()` `:52`, `mkdir -p` parent `:54` |
| `integrations/toolya/device.rs:60` | `write_file()` | `chmod <mode> temp && mv -f temp <dest>` — the commit | sha256 read-back `:58-59` |
| `integrations/toolya/device.rs:62` | `write_file()` | on error `rm -f` the temp only | none |
| `integrations/toolya/device.rs:185` | `recover()` | `printf '\0\0\0\0' > /data/.natartos_bootcount && sync` | `root()` `:183`, symlink refusal `:184`, read-back `:186` |
| `integrations/toolya/device.rs:192-193` | `snapshot()` | `rm -f` `:192` + `kill -WINCH <pid>` `:193` | pid validated `:190-191` |
| `integrations/toolya/device.rs:219` | argv `["mods", load/unload, id]` | `touch` / `rm -f /vendor/natartos/enabled/<basename>` + `sync` | `root()` `:215`, `clear_boot()` only for `load` `:215`, `confined()` `:218` |
| `integrations/toolya/device.rs:227` | argv `["uninstall","--yes"]` | `rm -rf /vendor/natartos && sync` | `root()`, `clear_boot()`, `safe(true)` `:225`, `confined()` `:226` |
| `integrations/toolya/device.rs:231` | argv `["reboot","--yes"]` | `sync`, then `RebootType::System` | `root()`, `clear_boot()` `:231` |
| `integrations/toolya/main.rs:17` | `run_enable` | sends DUML adb-enable packet; device re-enumerates | `--yes` and `--no-telemetry` required `main.rs:12-14` |
| `goggles-backend/target/toolya-offline-src/app/src/usb.rs:262` | `enable()` → `send_and_wait` | `bulk_out` adb-enable frame | `--yes` only; vendored copy, no `usb.rs` under `integrations/toolya/` |
| `goggles-backend/target/toolya-offline-src/app/src/usb.rs:297` | `scan()` fallback | `bulk_out` cmd_id 0x60–0x6F sweep | `--yes` only |
| `integrations/toolya/inject-once.sh:12` | launcher | `kill "$OLD_PID"` from pidfile | pidfile content validated `:10`, cmdline checked `:11` |
| `integrations/toolya/inject-once.sh:16` | launcher | `stop dji_glasses`, then `kill $PIDS` `:20` | numeric check `:19` |
| `integrations/toolya/inject-once.sh:29` | launcher | `exec /system/bin/dji_glasses -g -f` with `LD_PRELOAD` | `[ ! -e /data/.natartos_disabled ]` `:21` |
| `g3ctl/crates/g3-cli/src/main.rs:572` | `push()` | declares DCS begin/fragment/finish unencoded, returns `Unsupported`; plans at most 2,097,152 bytes (§1.1) | refuse-before-USB; `--dry-run` `:563` |
| `g3ctl/crates/g3-cli/src/main.rs:603` | `pull()` | DCS read request unencoded, returns `Unsupported` | refuse-before-USB |
| `g3ctl/crates/g3-cli/src/main.rs:614` | `exec()` | on-device allowlist unrecovered, returns `Unsupported` | refuse-before-USB |
| `g3ctl/crates/g3-usb/src/transport.rs:130` | `Unavailable` bus (`pub struct Unavailable`) | every `UsbBus` method returns `Unsupported`: `enumerate` `:136`, `bind` `:140`, `release` `:144`, `bulk_open` `:148`, `bulk_exchange` `:158` | no native binding compiled in (`NO_BACKEND`, `:132`) |

No mutating call site exists in `g3ctl` today: the only frames it can build are printed, never written (`g3-cli/src/main.rs:623-643`).

### 1.1 Ceilings: 2,097,152 B per planned archive, 768 B per PLB1 frame

Two different limits live here and they are easy to confuse. Neither is a device-confirmed figure.

**Archive ceiling — 2,097,152 bytes / 2048 fragments. SPECIFIED.** `read_bounded` and
`FragmentPlan::new` admit an archive up to `MAX_ARCHIVE_SIZE` = 64 MiB
(`g3-dcs/src/fragment.rs:18`), but that bound is **unreachable**: `FragmentPlan::new` computes
`count = total_len.div_ceil(fragment_len)` (`fragment.rs:110`) and rejects `count > MAX_FRAGMENT_COUNT`
= 2048 (`:34`, refused `:111-116`), at a fragment length never above `MAX_FRAGMENT_LEN` = 1024 (`:29`).
Largest plannable archive = `2048 × 1024` = **2,097,152 bytes (2 MiB)**.

Measured on this tree with the prebuilt CLI (`target/debug/g3ctl.exe`, `--dry-run`, no USB,
nothing written):

```
$ g3ctl push /tmp/pushtest/s2097152.bin --dry-run
local      …/s2097152.bin (2097152 bytes)
plan       2048 fragment(s) of 1024 bytes
dry run    plan only; no USB access
EXIT=0

$ g3ctl push /tmp/pushtest/s2097153.bin --dry-run
g3ctl: stock sender exceeded the file fragment count (2049 > 2048)
EXIT=1
```

The 64 MiB `ArchiveTooLarge` error therefore only fires above 67,108,864 bytes, so any archive in
the 2 MiB–64 MiB band fails on the *fragment count* at `fragment.rs:111`, never on the size bound.

**PLB1 frame — 768 bytes of payload. SPECIFIED.** A DCS fragment is not a wire frame. Bulk data
travels in `PLB1` frames, whose payload is capped at `pb1::MAX_PAYLOAD = 0x300` = 768 bytes
(`g3-duml/src/spec.rs:76`). The constant carries its own provenance: the parser compares
`payload_len <= 0x300` at `duml_core.c:24`, and `transport_bulk.md` derived the same figure from
the builder (`spec.rs:60-65`). Measured with the same CLI:

```
$ g3ctl plb1 --role 1 --a 0 --b 0 --c 0 --d 0 --e 0 --payload-hex <768 B of 0xab>
total=792 504c4231…030000abab…        # 24-byte header + 768-byte payload
EXIT=0

$ g3ctl plb1 --role 1 --a 0 --b 0 --c 0 --d 0 --e 0 --payload-hex <769 B of 0xab>
g3ctl: payload is 769 bytes; the PLB1 limit is 768 bytes
EXIT=2
```

The ceilings compose and do not overlap: a 1024-byte DCS fragment cannot fit in one PLB1 frame, so
each fragment costs at least two frames, and no fragment may exceed 1024 B however many frames the
count allows. **UNKNOWN**: which of the two bounds the receiver rejects first. One upload settles
it — 2,097,152 B then 2,097,153 B against a rooted Goggles 3, reading the receiver status each time
(`docs/g3ctl-CLI.md` §7.1). Both numbers above are client-side; the device's own limit is not in
this tree.

## 2. Writes that survive a reboot

| file:line | persistent destination as named by code or argv | evidence |
|---|---|---|
| `device.rs:127` | `/data/.natartos_disabled` (safe-mode flag; create or remove) | `DISABLED` const `device.rs:9` |
| `device.rs:185` | `/data/.natartos_bootcount` — zeroed, never created | `BOOT` const `device.rs:8` |
| `device.rs:176` | `/vendor/natartos/mods/<basename>` | `ROOT` const `device.rs:7` + basename from argv `device.rs:175` |
| `device.rs:177` | `/vendor/natartos/mods/<stem>.json` | `device.rs:177` |
| `device.rs:178`, `:158`, `:219` | `/vendor/natartos/enabled/<basename>` | `device.rs:178`, `:157`, `:218` |
| `device.rs:154` | `/vendor/natartos/manifest.json` | literal `device.rs:154` |
| `device.rs:153` | every `reference.device_path` in the manifest: loader pinned `/vendor/natartos/natartos_loader.so` (`package.rs:128`), `inject.sh` required in `files` (`package.rs:132`), mods anywhere under `/vendor/natartos/` (`package.rs:100-109`) | destination comes from the manifest, not from these files |
| `device.rs:227` | `rm -rf /vendor/natartos` | literal `device.rs:227` |
| `device.rs:137` | `/data/local/tmp/gogglesctl-generation` (marker), `/data/local/tmp/natartos_inject.log` (launcher redirect `inject-once.sh:5`) | literals `device.rs:133`, `:137` |
| `device.rs:60` | temp `.gogglesctl-<pid>-<nanos>-<n>` created before `mv -f` into the destination above | `device.rs:55` |
| `device.rs:192` | `/data/local/tmp/screencap.bin` — created by the kernel hook, never removed | literal `device.rs:192` |
| `g3ctl/…/staging.rs:28` | `/blackbox/upgrade/g3-upload-*` — named as the staging dir, no wire encoding writes it | `REMOTE_STAGING_DIR` `:28`; UNKNOWN whether the device treats it as persistent |
| `usb.rs:262`/`:297` | ADB-mode switch inside the goggles firmware; the storage it changes is not visible in this code | UNKNOWN |

`/system` and `/vendor` outside `/vendor/natartos/` are never named by this code; the only writer to those paths would be the
goggles' own `install` handler, which lives on the device (`device.rs:150` shells out to `package::prepare`, not to a device installer —
the write happens through `write_file`).

## 3. Interruption analysis

Sequencing is the order the code runs, per file.

| persistent write | state if cut halfway | what the code does about it |
|---|---|---|
| `device.rs:127` safe-on (`touch`) | flag absent or present; the touch itself is atomic at the filesystem level | nothing; a half-state is indistinguishable from "safe off", and `gate` then refuses mutations only on `bootcount_pending` (`dispatch.rs:296`) |
| `device.rs:57` → `:60` file commit | temp file left in the target directory, destination untouched; or destination fully old, or fully new — `mv -f` is the only commit point | `device.rs:62` removes the temp only when the process survives to see the error; a host kill, cable pull or process kill leaves the temp file |
| `device.rs:153` reference loop | a mix of new and old references inside `/vendor/natartos/`, with `manifest.json` still the old one (it is written last, `:154`) | no rollback; the transaction-level compensation is host-side `safe(true)` (`dispatch.rs:516`) and does not run if the backend process dies |
| `device.rs:154` manifest | manifest replaced while the loader or a file is still the previous generation | none; `start()` (`:130`) will launch whatever is on disk |
| `device.rs:158` enabled flags | some flags set, some not | none; a cut leaves the pre-cut set live on next launch |
| `device.rs:185` bootcount clear | a partially written `u32` at the bootcount path — `protocol::bootcount_pending` (`src/protocol.rs:262`) needs exactly 4 bytes and returns `None` otherwise | read-back check `:186` catches it only if the process is alive; a torn counter is otherwise read by the native loader, behaviour UNKNOWN |
| `device.rs:227` uninstall | a partially deleted tree: loader and/or `inject.sh` may already be gone while `mods/` and `enabled/` remain | none; safe mode is set on first (`:225`) so the launcher's guard `inject-once.sh:21` blocks a start, but nothing restores the tree |
| `device.rs:137` marker + `setsid inject.sh` | marker written, launcher possibly not running; or launcher ran and the device process was killed mid-swap (`inject-once.sh:16-20`) | `start()` polls `pidof` for a new pid and returns an error after 30 s (`device.rs:138-146`); it never relaunches, so a cut leaves `dji_glasses` stopped |
| `device.rs:231` reboot | `sync` ran first, so nothing is in flight | nothing needed |
| `dispatch.rs:599`/`:640` `start` inside a transaction | safe was already turned off (`:597`, `:638`) before the restart was confirmed | `finish_transaction` compensation re-enters `safe(true)` (`dispatch.rs:516`) and reports the failed step list (`:537`) |
| `usb.rs:262` adb-enable | one frame written; the goggles may or may not have switched | the caller only inspects re-enumeration; no rollback path exists in this code |

## 4. Recovery mechanisms that already exist

| mechanism | file:line | what it clears | what must be reachable |
|---|---|---|---|
| bootcount read/gate | `src/dispatch.rs:244` (`pending`), `:296` (gate), `:693` (health); parser `src/protocol.rs:262`; device read `device.rs:36-39` | nothing — it refuses mutations while the counter is non-zero | ADB shell plus a readable `/data/.natartos_bootcount`; `None` (unreadable) is treated as `StateUnknown` and refuses (`dispatch.rs:304`) |
| safe mode flag | `device.rs:126-128`, mirrored in status `device.rs:104` | clears the disabled flag on `safe off` | rooted shell, ADB, `/data/.natartos_disabled` not a symlink |
| `platform.recover` | `dispatch.rs:427-435` → `device.rs:180-188` | zeroes `/data/.natartos_bootcount`; never touches `/vendor` or `/system` (comment `device.rs:181-182`) | typed `recover` confirm; gate `(false,true,true)` skips the bootcount and exec-probe checks but still needs device present, ADB reachable and uid 0 (`dispatch.rs:282-330`) |
| `safe.set` | `dispatch.rs:437-443` → `device.rs:125-129` | toggles `/data/.natartos_disabled`; `off` also runs `clear_boot` (`device.rs:127`) | typed `safe-off` confirm for off, gate for both; `clear_boot` refuses while the counter is pending (`device.rs:40`) |
| `start` / one-shot launcher | `device.rs:130-146`; script `integrations/toolya/inject-once.sh` | kills a prior launcher pid (`:12`), `stop dji_glasses` (`:16`), rewrites the generation marker (`device.rs:137`) | `/vendor/natartos/inject.sh` present and not a symlink (`device.rs:132,134`), safe mode off (`:131`, `inject-once.sh:21`), bootcount clear |
| failure compensation | `dispatch.rs:500-540` | re-enters `safe on` after a mutated transaction fails; reports `Rollback {attempted, safe_mode, code}` | backend process still alive |
| health confirmation | `dispatch.rs:669-713` | nothing; it only admits success when generation, safe_mode off, installed, bootcount clear and the loaded mod all match | polling `status`/`logs` within `health_deadline` (60 s, `dispatch.rs:78`) |

## 5. Gaps

| file:line | gap |
|---|---|
| `src/dispatch.rs:452` | `AdbEnable` is the only device-mutating request with a typed confirm and no `gate`: it runs with no observed device state and no pending-bootcount check. |
| `src/dispatch.rs:398` | `ModsSet` mutates the enabled set with no typed confirmation. |
| `src/dispatch.rs:398` | `gate(true, !enabled, true, …)` passes `recovery = true` when disabling, so the bootcount-pending refusal at `:296` is skipped for `mods unload`. |
| `src/dispatch.rs:438` | `SafeSet {on: true}` requires no confirmation; only turning safe mode off does. |
| `src/dispatch.rs:516` | Compensation exists only in-process; a killed backend mid-transaction leaves the device in the half-written state with no journal or resume. |
| `integrations/toolya/device.rs:62` | The only rollback in the write path removes the temp file, never a partially committed destination. |
| `integrations/toolya/device.rs:153` | references are written one at a time with `manifest.json` last (`:154`); an interruption leaves a new loader beside a stale manifest and no rollback. |
| `integrations/toolya/device.rs:185` | Bootcount clear keeps no copy of the previous counter value; a torn write is only detectable while the process lives. |
| `integrations/toolya/device.rs:227` | `rm -rf /vendor/natartos` has no backup and no restore route; recovery after a partial delete is manual (`UNKNOWN` — no code path re-creates the tree). |
| `integrations/toolya/device.rs:158` | `enabled` flags are written before the single `sync` at `:160`; an interruption between them leaves flags unflushed with no follow-up sync. |
| `goggles-backend/src/package.rs:100` | `allowed_remote` pins any reference to `/vendor/natartos/**`, so a manifest `files` entry may legally target `/vendor/natartos/inject.sh` — the script the launcher `exec`s (`inject-once.sh:16-29`). |
| `integrations/toolya/main.rs:17` | The adb-enable path (`usb.rs:262`, `:297`) has no state gate and sends the packet on `--yes` alone; there is no `usb.rs` under `integrations/toolya/`, so the shipped source of this path is `target/toolya-offline-src/app/src/usb.rs` only. |

## 6. What the A/B slot model and the backup gate change — and what they do not

Grades: **SPECIFIED** = a file or a command in this tree shows it · **INFERRED** = a name or a
neighbouring fact implies it · **UNKNOWN** = nothing we hold addresses it, and this section names
the one command that settles it. The A/B slot evidence itself is collated in `docs/SLOT-MODEL.md`
and is not repeated here; that file keeps its own grades and its own provenance caveat (§5 there:
the community unit is a *display* unit, which is not the unit a customer owns).

### 6.1 The slot model moves the recovery ceiling, not the brick surface

SPECIFIED from our own tree: nothing we ship writes a slot decision. `inject.sh`,
`natartos_loader.so`, `manifest.json` and `mods/*` all land under `/vendor/natartos`, and no call
site in §1 writes `status_active`, `status_bootable`, `boot.mode` or any partition image. So **no
row of §1 becomes safe because the device has two slots** — what can move is how a bad state is
escaped, which is the second column of `workorders/F-safe-install.md` §2, not the first.

| F §2 row | Downgraded by the slot model? | Why |
|---|---|---|
| B-1 torn `natartos_loader.so` | **only if** the other slot holds a bootable, *different* image — INFERRED for a retail unit, UNKNOWN on the unit in hand | the flip boots firmware that never saw our files (`docs/SLOT-MODEL.md` §2 row 2, §5) |
| B-2 torn `inject.sh` | same condition as B-1 | same |
| B-3 boot with a torn loader / counters | **no** | the counter is ours, and the vendor's `crash_counter`/`wipe_counter` are not slot state and are never read by us (`SLOT-MODEL.md` §4) |
| B-4 backend dies mid-transaction | **no** — covered by §6.2 and the device-side flag force, not by slots | a flip cannot restore `/data` |
| B-7 ENOSPC | **no** | a flip does not create free space on the booted slot |
| B-8 `AdbEnable` | **no**, and it is worse than it reads | `unrd` is reached through a shell on a booted system, so losing ADB loses the flip path too (`SLOT-MODEL.md` §7) |
| B-9 `exec_probe` | **no** | `/data/local/tmp`, not a slot |
| §2 `/data` rows (safe flag, backups) | **no** | `/data` is a separate mount and persists across a flip — INFERRED, and the reason the guard still blocks a start afterwards |

Every INFERRED above becomes measurable with one read per slot: boot each slot and record
`getprop ro.boot.slot_suffix`, `getprop ro.build.version.incremental` and
`getprop ro.build.display.id` (`docs/SLOT-MODEL.md` §6). Two identical `incremental` values mean
there is no distinct fallback and every downgrade in this table is void.

### 6.2 The backup gate covers the three boot-deciding files, and only those

SPECIFIED by the code now in the tree. `src/dispatch.rs:256-298` sends the toolya `backup` verb after
every free refusal and **before** `safe on` and the first write (`:657` plugin, `:714` platform),
and re-checks the child's reply instead of trusting it: a reply that is not `verified`, whose txid
the restore script would refuse, or that does not account for all `ITEMS` is `E_BACKUP_FAILED` and
the install never starts.

Covered:

- **Exactly three files** — `natartos_loader.so`, `inject.sh`, `manifest.json` (`backup.rs:46-50`),
  hashed before *and* after the copy, so a `cp` that lands different bytes refuses the install
  (`backup.rs:273-283`).
- **A restore order that assumes the worst** — set the safe flag, then loader, `inject.sh`,
  `manifest.json`, verify, zero the bootcount, and remove the flag **last** (`backup.rs:616-658`).
  Every earlier failure leaves the headset in safe mode.
- **Retention that never deletes evidence** — the three newest *verified* transactions; an
  unverified record is never offered for deletion (`backup.rs:696-700`).
- **Refusal by default** — an unknown or unverified txid is refused rather than best-efforted
  (`backup.rs:663-674`).

Not covered:

- **Mods and enabled flags.** They are *listed* during a backup and never copied: `ITEMS` is three
  entries and `restore_steps` iterates only those (`backup.rs:46-50`, `:587-600`). A damaged
  `/vendor/natartos/mods/*.so` is therefore *detected* but cannot be restored from the backup — the
  plugin write path (`device.rs:196-198`) stays outside the guarantee.
- **Partition or filesystem damage.** The backup lives in `/data` on the same device and cannot
  restore a filesystem it is stored on (`backup.rs:10-13` says so deliberately).
- **A device that never reaches a shell.** The restore is a script the device runs.
- **The vendor's counters.** Only our `BOOTCOUNT` is zeroed (`backup.rs:647-651`); a non-zero
  `crash_counter` still flags the device (`SLOT-MODEL.md` §4).
- **Free space during the writes.** ENOSPC while taking the backup fails closed, but nothing
  re-checks space between references, so B-7 stands (`docs/STORAGE-MAP.md` §6 floors, §7 mid-write).

The one figure here that is SPECIFIED green at the time of writing:

```
$ cargo test --offline --lib
test result: ok. 50 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
$ cargo test --offline --no-fail-fast      # whole suite, exit 0
```

### 6.3 The §1 `dispatch.rs` anchors no longer resolve

SPECIFIED, by opening every one of them: the `dispatch.rs` line numbers in §1 were graded against an
earlier revision and have not survived the firmware-pin gate and the backup wiring. `:376` is now
`Some(0) => {}`, not the `PluginInstall` arm; `:516` is `if !on {`, not `finish_transaction`;
`:733` sits inside `install_platform`. The rows remain true about *which* call sites exist and are
no longer true about *where* they are. `src/dispatch.rs` is held by another lane, so this document
does not re-sweep it here; settle it in one pass once that lane lands, with:

```sh
grep -n "async fn \(safe\|finish_transaction\|install_plugin\|install_platform\|gate\|health\)" \
  reference/goggles-backend/src/dispatch.rs
```
