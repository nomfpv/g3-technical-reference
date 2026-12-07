# FIRMWARE-PIN — what pinning to v01.00.1600 actually costs

Read-only audit. Nothing was changed to produce this. Paths are relative to
`reference/goggles-backend/` unless marked; `device.rs` = `integrations/toolya/device.rs`,
`COMP` = `reference,research/g3-downloads/g3Companion-Windows-x64.exe`.

**SPECIFIED** = the quoted command output or `file:line` shows it · **INFERRED** = a name, a neighbour or a
single symbol says it · **UNKNOWN** = nothing we hold addresses it, and §7 names the one thing that settles it.
ELF/PE claims cite a file offset, because a binary has no source lines.

## 1 · What the source actually says

| Quote | `docs/source/g3-announcements.txt` |
|---|---|
| "please make sure to update your goggles to 1600 ahead of the installation." | `:22` |
| "Please ensure your goggles 3 are on firmware v01.00.1600" | `:29` |
| "Currently: DJI Goggles 3 .1600 firmware only." / "Other goggles models and firmware versions are not currently supported." | `:73-74` |
| "No. Dynamic detection helps the software adapt to changes, but it does not extend the current supported list. Each additional firmware still needs testing." | `:77` |
| "Do not change firmware just because someone else has a different version working." | `:80` |
| "Current support is Goggles 3 on .16." | `:83` |
| "Your full firmware version, so the team can confirm the correct setup." | `:91` |
| **PC side:** "make sure you update g3 to the newest release before you install!" | `:37` |
| **Plugin side:** "use the versions supplied together by the team." | `:86` |

Three pins, not one: device build (`1600`), PC tool ("newest release"), on-goggle plugin set
("versions supplied together"). The announcements never say what a wrong build *does* — no error text is
given to users — so the consequence model has to come from the bytes (§4).

## 2 · The identity check we can perform today

### 2.1 Ours, as shipped

One request produces the whole chain: `{"cmd":"status"}` (`WIRE-CONTRACT.md:31`). Runs in `observe()`,
`device.rs:87-118`, in this order.

| # | Read | Command / source | `file:line` | Value when it fails |
|---|---|---|---|---|
| 1 | VID/PID enumeration | `nusb::list_devices`, `0x2CA3/0x0020` | `device.rs:12` | `"Exactly one Goggles 3 must be connected"` |
| 2 | serial | USB descriptor | `device.rs:89` | `None` |
| 3 | ADB interface | class `0xff`, subclass `0x42`, protocol `1` | `device.rs:93-94` | `session.adb = false`, **returns** |
| 4 | uid | `id -u` | `device.rs:97` | `session.adb = null`, **returns** |
| 5 | SELinux | `getenforce` | `device.rs:98` | `"unknown"` |
| 6 | **build** | **`getprop ro.build.display.id`** | **`device.rs:99`** | **`build = None`** |

The field is `device.build: Option<String>` (`src/protocol.rs:194`). It is labelled **"Firmware"** in the
UI (`goggles-ui/src/ui/panels/overview.rs:116-118`) and shown in the status strip
(`goggles-ui/src/ui/panels/top.rs:46-49`).

Exact commands, today:

```sh
# via the shipped tool, from dist/Goggles 3 Control/ (EOF drains, then exits: WIRE-CONTRACT.md:95-96)
printf '{"cmd":"status"}\n' | ./runtime/gogglesctl-backend.exe --toolya ./runtime/toolya.exe
# direct, on-device
adb shell getprop ro.build.display.id
adb shell getprop ro.build.version.incremental      # the property the vendor tests (§2.3)
adb shell getprop ro.product.device
```

### 2.2 What a mismatched device reports: a different string in a green cell

| Claim | Evidence | Grade |
|---|---|---|
| No comparison against any expected value exists | `grep -rn "build" src/*.rs` over the backend returns **one** line, `src/protocol.rs:194`, the field definition | SPECIFIED |
| The UI renders any non-empty build as OK | `top.rs:47` `Some(b) if !b.is_empty() => Tri::Ok(b.to_owned())`; only `None`/empty yields `Tri::Unknown` (`:48`) | SPECIFIED |
| `status` succeeds on any value | "`status` always succeeds, including missing/broken toolya" (`WIRE-CONTRACT.md:45`) | SPECIFIED |
| A failed `getprop` is swallowed | `device.rs:99` ends `.ok()` — the error is dropped, no `E_*` is raised | SPECIFIED |
| A pin keyed naively on `build` misfires off-pin | `device.rs:90` (absent), `:91` (not exactly one), `:94` (no ADB interface), `:96` (claim failed) and `:97` (`id -u` failed) all **return before** `:99`, so `build` stays `None` from `:89` in every non-ADB state — a `require(build == PIN)` would report `E_STATE_UNKNOWN`, not "wrong firmware" | SPECIFIED by line order |

So the honest statement of today's behaviour: **a device on 1000, 1500, 1600 or a future build reports
`device.build = "<that build's display.id>"` and nothing in the product reads it.** Our code cannot even
answer the pin question, because it asks a different property from the vendor's (§2.3).

### 2.3 The vendor's chain, for comparison

| Layer | Content | Evidence (my commands) | Grade |
|---|---|---|---|
| Windows USB parent | `USB\VID_2CA3&PID_0020\` | `od -A x -t x1z -j 0x25210b` → `>U.S.B.\.V.I.D._.<` … `>_.0.0.2.0.\.<`; asserted by `g3ctl/crates/g3-usb/src/target.rs:8-13` | SPECIFIED |
| DUSS function identity | prefix `zv902 gl Ver.` | `od -A x -t x1z -j 0x25550b` → `>zv902 gl Ver....<`; matched by `target.rs:25-28` | SPECIFIED twice |
| DUSS match failure | "No DUSS function returned a valid matched ZV902 stock identity." | `llvm-strings -t x` @ `0x255b63` | SPECIFIED |
| **build** | `[ "$(getprop ro.build.version.incremental)" = <slot> ]` | `llvm-strings -t x` @ `0x257870`; raw bytes below | SPECIFIED |
| refusal texts | "Stock build differs from the observed target." / "Unsupported stock Android build." / "Invalid stock firmware property." | @ `0x257b13`, `0x257b5b`, `0x257dfb` | SPECIFIED |
| accepted literal set | **not static**: `grep -c` for `38460` → 0, `01.00.1600` → 0, `e3t_zv902` → 0 | my run on `COMP` | SPECIFIED absent |

```
257890 63 72 65 6d 65 6e 74 61 6c 29 22 20 3d 20 00 00  >cremental)" = ..<
2578a0 00 00 00 20 45 58 49 54 0a 5b 20 22 24 28 69 64  >... EXIT.[ "$(id<
```

The expected value sits in NUL placeholders, so the accepted build string is supplied at run time
(server-side or patched), not compiled in. That single fact drives §6. The allowlist
`{38460, v01.00.1600, 01.00.1600}` quoted at `docs/FEATURE-HINTS.md:59` and
`transport-research/04-vendor-behaviour/on-device-checklist.md:124` cites `vs/app.js:2486-2490`, **a file that is not
in this tree** — `find . -name app.js` returns nothing. Grade that row INFERRED-by-documentation, not SPECIFIED.

## 3 · What our install path does today, on an older or newer build: nothing

Every gate on both write paths, and what it reads:

| Gate | `file:line` | Reads | Build consulted |
|---|---|---|---|
| `pending()` | `src/dispatch.rs:243-253` | `bootcount_pending` | no |
| `gate()` device | `:282-287` | `device.present` | no |
| `gate()` ADB | `:288-293` | `session.adb` | no |
| `gate()` bootcount | `:294-313` | `bootcount_pending` | no |
| `gate()` uid | `:314-330` | `session.uid` | no |
| `gate()` exec probe | `:331-338` | `session.exec_probe` | no |
| `gate()` platform | `:340-` | `platform.installed` | no |
| `install_plugin` | `:554-557` | `confirm` == validation id, `pending`, `gate(true,false,true)` | no |
| `install_platform` | `:617-622` | `confirm` == `"install"`, `pending`, `gate(false,false,true)` | no |
| `health` | `:690-697` | generation, `safe_mode`, `installed`, `bootcount`, loaded id, `platform.version` | no |
| `plan` (dry-run) | `:767-871` | argv + `probe::validate`; **never calls `observe`/`gate`** | no |

Four consequences, each SPECIFIED by reading the lines above:

1. **Older build and newer build take byte-identical paths.** No branch anywhere names a build.
2. **The only version comparison in the tree is not the firmware.** `dispatch.rs:695-696` compares
   `platform.version` to `prepared.version`, which is `manifest.json`'s `natartos_version`
   (`src/package.rs:87`, `:217`) — value `v0.1.0`, our own plugin platform.
3. **The package already declares its device and we drop it.** `references/natartos-offline/manifest.json:4`
   reads `"device": "E3T zv902"`. `Manifest` (`src/package.rs:85-95`) has no `device` field and carries no
   `deny_unknown_fields` (`grep -n deny_unknown_fields src/package.rs` → no output), so serde discards it
   silently. The model pin is one struct field away and today it is free text.
4. **No code exists for the failure.** `docs/ERROR-CODES.md` lists all 28 backend codes; none names
   firmware, build or version. `grep -rn downgrade src/*.rs` → no output, so there is no route back from a
   newer build either.

`gate()` is also the wrong single place to add the check: it is skipped entirely by dry-run (`:767`), so a
pin there is invisible to `--plan`, which `AGENTS.md:38` requires for every write path.

## 4 · What breaks first off-pin, ordered by likelihood

Ordering is **likelihood, not time**: every row is evaluated inside one `start()`/`install` sequence, so a
lower row breaking does not stop an upper one from having already broken silently. The rank is the number of
separately named stock surfaces a component depends on, discounted by how loudly it fails.

| # | Breaks | What it names on the stock build | Evidence | Symptom | Do we notice? |
|---|---|---|---|---|---|
| 1 | `hook_menu.so` | 9 engine symbols resolved by name: `__vmt_DuThemedControlsMoreMenu`, `MxBindableAbstractMenu_AddItemFromData`, `CoreVerticalList_OnSetNoOfItems`, `EwNewStringAnsi`, `EwCreateBitmap`, `EwLockBitmap`, `EwUnlockBitmap`, `EwNewObjectIndirect`, `__vmt_ResourcesBitmap`; hooks `MxBindableAbstractMenu_Reload` (`llvm-nm -D` → `0000000000001c00 T`) | `llvm-strings -n 6 hook_menu.so`; `nm` output above | menu never registers → Doom, Stream and Background unreachable though loaded | **No.** `natartos_mod_init`'s return is discarded (`STARTUP-MAP.md:45`), health only looks for the path in `/proc/<pid>/maps` (`device.rs:112-114`) |
| 2 | `hook_overlay.so` | `duss_hal_display_push_frame` via `RTLD_NEXT`; `find_all_framebuffers` over `/proc/self/maps`; fixed `0x7e9000` = 1920×1080×4 blit | strings `duss_hal_display_push_frame`, `find_all_framebuffers`, `/proc/self/maps`, `WARN: push_frame not found via RTLD_NEXT`, `hook: detour unavailable, preload-only`; geometry per `FEATURE-VIDEO-PATH.md:68` (`64 + (counter&1)*0x7e9000`) | no video, or a stale/garbled frame; the mod's own log line names which | **No.** Health passes on the maps entry alone |
| 3 | `inject-once.sh` | three namings of one stock component: `stop dji_glasses` (`:16`), `pidof dji_glasses` (`:18`), `exec /system/bin/dji_glasses -g -f` (`:29`) | `cat -n integrations/toolya/inject-once.sh` | `exec` fails, display stays down | **Yes, late.** `start()` polls `pidof` 30 s then errors (`device.rs:138-145`) |
| 4 | loader preload gate | `dji_glasses` substring of `/proc/self/cmdline` (`is_dji_glasses`) | `llvm-strings natartos_loader.so` → `/proc/self/cmdline`, `dji_glasses`, `is_dji_glasses`; `loader.c:388-401` | process runs, **no mod loads, no status write, no log** | **No** — total silence |
| 5 | `hook_bitmap.so`, `hook_popen.so` | `/system/etc/extern_bitmap/`, `./bin/debug_script_` → `/data/local/tmp/debug_script_` | `PLUGIN-MODULE-MAP.md:33,38` | custom background silently ignored; debug script redirect stops working | No |
| 6 | ADB bring-up | `cmd_id 0x64`, "empirically 0x64 on fw 01.00.1600 (0x65 does NOT trigger)" | `target/toolya-offline-src/core/src/lib.rs:6-8`, `contract.rs:17-20` | `adb.enable` needs a rescan | **Yes** — and it has a designed fallback: "If that doesn't switch (other firmware), fall back to the full 0x60–0x6F scan" (`app/src/usb.rs:255-256`, `:266-267`, `:291-299`) |

Two non-breakages worth stating, because they invert the naive expectation:

- **The one thing that keeps working is the one thing we display.** `getprop ro.build.display.id` answers on
  any DJI build, so a pin built on `device.build` would look healthy while rows 1-5 are broken.
- **Our `/vendor` rewrite is not a cause, it is the multiplier.** `device.rs:153-160` replaces loader,
  `inject.sh` and files with `manifest.json` last, and BRICK-RISK §5 records no rollback and
  `device.rs:227` no backup; `/vendor` writability is itself UNKNOWN (`STARTUP-MAP.md:82`, item 10).

## 5 · Hard refusal or typed override: fail closed, with a typed release

**Verdict: the default is refusal; the only release is typing back the observed build string; and there is no
release at all for a build newer than the pin.** Not a bare refusal, and not a warning.

| Observed build | `platform.install` / `plugin.install` | `start`, `mods.set load`, `safe.set` | Reason |
|---|---|---|---|
| `== 1600` | proceed | proceed | the pin |
| older, parseable | refuse; override = exact observed string | refuse; same override | the user has a supported upgrade route: "DJI assistant 2 installed" (`g3-announcements.txt:92`) |
| newer than pin | **refuse, no override** | **refuse, no override** | the only recovery route is a firmware downgrade and no code path performs one (`grep -rn downgrade src/*.rs` → empty); this is exactly the unrecoverable case in BRICK-RISK §5 |
| absent / unreadable | `E_STATE_UNKNOWN` | same | you cannot type back a value you were never shown; this is the existing `require()` shape at `dispatch.rs:275-279` |

Why not a bare refusal — three reasons, each with evidence:

1. **The field is unobserved.** Neither property has been read on the owner's unit; both sit in unrun
   baseline captures (`workorders/D-plugin-platform.md:148`, `workorders/E-analog-vrx.md:28`). A hard gate on
   an unproven field refuses every user, including the correct one, with no in-app way out.
2. **A bare refusal breaks the house rule it appears to serve.** `AGENTS.md:38-39`: "Code that writes to the
   headset ships with a typed confirmation, a dry-run output and a recovery route." With no override, an
   off-pin unit has no recovery route inside the product.
3. **The vendor's refusal is not override-less in effect.** Its escape hatch is server-side: "The
   website/server performs device analysis, installation, recovery and plugin policy." (help text at
   `COMP` `0x50090`-region) and `firmware` is an envelope field (`CHK:646`). We have no server, so the typed
   override is the only mechanism we can own.

Why not a warning: every failure in §4 is silent, and the UI already renders any build green
(`top.rs:47`). The acknowledgement must cost a keystroke and be recorded, which is what `confirmation` does.

Shape, using what exists:

| Element | Where | Note |
|---|---|---|
| token = the observed build string | beside `confirmation`, `src/dispatch.rs:890` | same pattern as `plugin.install`'s `confirm: <validation id>` (the `plugin.install` `confirm:` arm in `src/dispatch.rs`; the old line 554 has drifted, so cite the arm by name); compared exact, before any subprocess (`WIRE-CONTRACT.md:111-112`) |
| pin constant + verdict | one named block, with the command that produced it, per `AGENTS.md:42-43` | verdict ∈ `match \| older \| newer \| unknown` |
| verdict on the wire | **new field only** in `status` | contract v1 is frozen, "new fields only" (`AGENTS.md:40-41`); the UI parses status field-by-field (`goggles-ui/src/domain/status.rs:54` `s(v,"device","build")`), so additive is free |
| evaluation site | `observe()` next to `getprop` (`device.rs:99`), re-checked in `gate()` (`:254`) | before any subprocess |
| dry-run | **must also evaluate in `plan()` (`:767-871`)** | `plan()` never observes today; a check only in `gate()` is invisible to `--plan` |
| risk text names the unverified thing | per class | `platform.install`: "replaces loader + inject.sh under a live process, no rollback (BRICK-RISK §5)"; `plugin.install`: "the mod may load and be unreachable (§4 row 1)"; `start`: "`exec` replaces the shell, nothing respawns (STARTUP-MAP §5)" |

## 6 · The PC-side tool

### 6.1 Ours: three executables, no pin, no handshake

| Tool | Identity today | Evidence | Checked by |
|---|---|---|---|
| `Goggles 3 Control.exe` | none — `grep -rn "CARGO_PKG_VERSION\|--version" goggles-ui/src` → **no output** | — | — |
| `gogglesctl-backend.exe` | `--version` prints `gogglesctl-backend 0.1.0` + `toolya — https://toolya.dev` | `src/main.rs:27-33`; `Cargo.toml:3` | nothing |
| `toolya.exe` | `--version` prints four lines, **no number**, only the protocol tag `backend-v1` | `integrations/toolya/main.rs:9-11` | nothing |

The UI never asks the backend what it is (`goggles-ui/src/backend/protocol.rs` contains no `version`), and
the frozen v1 envelope has no field to ask with. A stale `runtime\` driven by a fresh UI is undetectable
today — which is precisely the failure `g3-announcements.txt:37` warns about.

### 6.2 The vendor's model, and what it proves

| Layer | Theirs | Evidence | Grade |
|---|---|---|---|
| local identity | `g3 Companion 0.1.20` | my run: `COMP --help` → `g3 Companion 0.1.20`; `--verify` → `g3 Companion 0.1.20: embedded runtime verified` (exit 0) | SPECIFIED |
| build hash | `0.1.20-4d3a7a905e22ac3f` | `llvm-strings -t x` @ `0x50428` | SPECIFIED |
| server-visible version | `companion_version` field; User-Agent `g3Companion/0.1.20` | @ `0x20994b`, `0x20922b` | SPECIFIED |
| who enforces "newest release" | the server: "The website/server performs device analysis, installation, recovery and plugin policy." | help text in the `0x50090`-region | SPECIFIED |
| PE version resource | **none** — `llvm-readobj --coff-resources` reports `Major Version: 0 / Minor Version: 0` throughout | my run | SPECIFIED |
| device-side refusal of the PC tool | "The goggles report that this firmware cannot start the Sim decoder." | current Sim `0x107b40`, stale Sim `0xed6a0` — both builds | SPECIFIED |
| on-goggle plugin pin | "with Core 0.3.154+ and Sim Display 0.1.67+"; "Core 0.3.155+ with Sim Display 0.1.70+" | `.../stale/StreamSender/Quick start.txt:51,56` | SPECIFIED |

Two transferable facts: the exe carries **no** version resource, so sha256 plus stdout is the only local
identity it can offer — the same position our three tools are in; and "newest release" is enforced by a
*server* comparing `companion_version`, which we do not have.

### 6.3 Verdict for the PC side: hard refusal, no override

The opposite of §5, and the reason is the cost asymmetry. Recovery from a PC-side mismatch is unzipping a
newer folder (`dist/Goggles 3 Control/START HERE.txt`: "Keep the runtime folder next to the app"), which
endangers nothing; recovery from a wrong device-side write can cost the headset. So:

| Rule | Mechanism |
|---|---|
| keep the version surfaces that exist | `gogglesctl-backend --version` (`main.rs:27-33`) stays the human answer |
| make the pair observable | add the backend's identity as a **new field** in the `status` reply; compare it at connect, the only place the pair is visible (`ARCHITECTURE.md:67`, `App::new` → `reconnect`) |
| refuse on mismatch, no token | the UI refuses to send any mutation and names the folder to replace — `E_BLOCKED` already means "UI refused to send because a precondition is unmet" (`ERROR-CODES.md:39`) |
| pin `toolya` by hash, not by output | its `--version` string carries no number (`integrations/toolya/main.rs:9-11`), so a numeric comparison is impossible today; either add a number to that string or compare sha256 of the exe |

## 7 · UNKNOWNs, ranked, each with the one observation that settles it

| # | UNKNOWN | One command that settles it |
|---|---|---|
| 1 | Which property carries the pin, and its value on the owner's unit | `adb shell 'getprop ro.build.display.id; getprop ro.build.version.incremental; getprop ro.product.device; getprop ro.build.fingerprint'` — if only one looks like `v01.00.1600`, `device.rs:99` reads the wrong property |
| 2 | The vendor's accepted literal set | `COMP` has none in static data (0 grep matches); run it against an off-pin unit and read which of `0x257b13` / `0x257b5b` / `0x257dfb` appears, or capture one `stock.identity` exchange (`0x209c73`) |
| 3 | The `vs/app.js:2486-2490` allowlist | absent from this tree (`find . -name app.js` → nothing); obtain the web bundle, or retire the citation in favour of 1 and 2 |
| 4 | Whether `/system/bin/dji_glasses` and `-g -f` survive the next build | `adb shell 'ls -l /system/bin/dji_glasses; tr "\0" " " < /proc/$(pidof dji_glasses)/cmdline; echo'` |
| 5 | Whether the nine engine symbols of §4 row 1 still exist | `adb shell 'cat /proc/$(pidof dji_glasses)/maps'` → pull each lib → `llvm-nm -D --defined-only <lib> \| grep -x <symbol>` per name |
| 6 | Whether `duss_hal_display_push_frame` is exported on a given build | same maps list, then `llvm-nm -D <lib> \| grep -x duss_hal_display_push_frame` |
| 7 | Whether the installed loader is the one we ship | `adb shell sha256sum /vendor/natartos/natartos_loader.so` against `41aa8197741560612efa0483e24b15851bd07d502abb0287ddde0056fa85214e` (`manifest.json:9`; `STARTUP-MAP.md:81`) |
| 8 | Whether the owner's unit is on-pin at all | 1 above; nothing in this tree has ever read it |
