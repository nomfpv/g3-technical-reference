# g3workbench backend and its configured-device companion

This crate is the headless service the g3workbench desktop app starts, plus the companion it
supervises. It is not launched by hand on a normal install: open `g3workbench.exe` from the
release folder and the app starts `runtime\g3workbench-backend.exe` as its child.

**[CONTRACT.md](CONTRACT.md) is the wire source of truth**: newline-delimited JSON over
stdio, version 1, frozen except for added fields. stdout carries the protocol only, so
every diagnostic goes to stderr. The frontend lives in `..\goggles-ui`.

## What ships in the folder

`dist\g3workbench` here is the packaged output; the folder is built, never hand-assembled.

| Path in the folder | Built from |
|---|---|
| `g3workbench.exe` | `..\goggles-ui` target `goggles-ui.exe`, renamed |
| `runtime\g3workbench-backend.exe` | this crate's target `gogglesctl-backend.exe`, renamed |
| `runtime\g3workbench-device.exe` | `integrations\configured-adb` target `g3workbench-device.exe` |
| `runtime\natartos-dist\` | `references\natartos-offline\`, checksum-verified natartos v0.1.0 payload |
| `runtime\toolya-NOTICE`, `runtime\toolya-LICENSE`, `runtime\toolya-THIRD-PARTY-NOTICES` | `..\..\notes\transport\07-references\upstream\toolya` |
| `tools\preflight.ps1` | `..\..\scripts\preflight.ps1` |
| `tools\preflight-flight.ps1` | Flight-log evidence parser used by preflight |
| `tools\restore.sh` | `integrations\toolya\restore.sh`, the same bytes the backend embeds |
| `plugin-sdk\hello_world.so`, `plugin-sdk\hello_world.json` | `plugin-sdk\Build-Hello.ps1` output |
| `README.md`, `LICENSES\`, `version.json`, `START HERE.txt` | the UI README, any `LICENSES\` trees, and the packager |

The two nesting levels are load-bearing: the app resolves
`<own folder>\runtime\g3workbench-backend.exe`, and the backend resolves `natartos-dist`
beside itself.

## Building the release folder

`Build-Distribution.ps1` in this directory is a compatibility entry point. It holds no
build or copy logic; it forwards to `..\..\scripts\package-release.ps1`, pins the output to
this crate's `dist`, and prints the launcher path as its last line.

```powershell
# from this directory
powershell -NoProfile -File Build-Distribution.ps1

# same package, with the UI crate path no longer a parameter
powershell -NoProfile -File ..\..\scripts\package-release.ps1 -OutDir .\dist
```

Both produce `dist\g3workbench\g3workbench.exe`. The packager builds the backend, the UI and the
companion with `--offline --locked`, runs the SDK's LLVM step, verifies the natartos
payload against its own manifest, assembles in a staging folder, hashes every file,
publishes only a complete folder, and replaces `dist\g3workbench` in one rename. A failure
leaves the previous release folder untouched.

Prerequisites: Windows x64, the Rust MSVC toolchain, C++ build tools, `cargo` on `PATH`
(the version is read from the UI Cargo metadata, so it is needed even with `-SkipBuild`),
and LLVM `clang.exe` plus `ld.lld.exe` in `C:\Program Files\LLVM\bin` for the plugin SDK.

Switches: `-Version` is an optional assertion that must equal the UI manifest version,
which is otherwise inferred; `-Configuration Debug` packages debug binaries with their
`.pdb` files and says why that is not shippable; `-SkipBuild` packages the binaries
already in the target trees; `-AllowStale` downgrades a staleness refusal to a warning, for
a dry run only; `-RequireLicense` refuses when the repository has no root `LICENSE` or a
`tools\` script is missing. `restore.sh` is required either way. `-UiRoot` is accepted and
ignored.

The legacy `dist\Goggles 3 Control` folder from the previous packaging script is not read,
not reused and not deleted.

## Running it, and moving it

Open `g3workbench.exe`. It loads its settings, starts the backend child from `runtime`, and the
backend starts `runtime\g3workbench-device.exe` beside itself. Keep `runtime` and `tools` next
to the launcher; `tools\preflight.ps1` still works if the app will not start.

The folder is relocatable as a unit - copy it anywhere, including to another machine of the
same architecture - because every lookup is relative to the executable. Nothing is
installed to `Program Files`, and no PATH entry or service is created. The app also accepts
a `GOGGLES_BACKEND` override or its own Settings backend-path override; that is a
development affordance, not part of the shipped layout.

### ADB must already be configured

Keep Android Platform Tools' `adb` on PATH. The device companion and the preflight
use the local ADB server. They require the authorized ADB serial to match the attached
DJI Goggles 3 (VID `0x2CA3`, PID `0x0020`). Open Setup and use Re-verify after
connecting the configured headset.

Before installing, capture the active flight log from the deployment directory.

```powershell
powershell -NoProfile -File .\tools\preflight.ps1 -RecordFlightBaseline
```

Reboot the same headset using its normal controls, reconnect, and run
`powershell -NoProfile -File .\tools\preflight.ps1`. Both flight-log rows need
evidence that the recorded log closed across the reboot. Retry installation from
Setup or Platform after all nine rows pass.

## Settings, logs and removal

Settings are `%APPDATA%\g3workbench\config.json`, created with defaults on first run. A valid
`%APPDATA%\goggles-ui\config.json` is imported once and left in place; a corrupt file is
reported and not silently overwritten by a guess. Manual log exports default to
`%LOCALAPPDATA%\g3workbench\logs\g3workbench.log`, whose directory is created on export, and the
destination is editable in Logs.

To remove the app, close its window, then in PowerShell verify the folder before deleting
it:

```powershell
(Resolve-Path -LiteralPath '.\g3workbench').Path      # must be the deployment you mean
Get-ChildItem -LiteralPath '.\g3workbench' -Name      # expect g3workbench.exe and runtime
Remove-Item -LiteralPath '.\g3workbench' -Recurse -Confirm
```

That removes everything inside that deployment folder, including any file you put there.
Settings in `%APPDATA%`, logs exported elsewhere and headset state survive. Never run it
against the repository root, which is also named `g3workbench`.

## Plugins, v1

`hello_world` is the confirmed v1 specimen: `plugin-sdk\hello_world.c` compiles offline with
`plugin-sdk\Build-Hello.ps1` to `target\plugin-sdk\hello_world.so`, the AArch64 ELF64
`ET_DYN` module validates with `valid: true`, `id: "hello_world"`, `has_descriptor: true`
and a `natartos_mod_init` export, and its install is SPECIFIED end to end in `--plan` mode
without device I/O. The ABI - entry symbol, 64 KiB load alignment, header-only logging,
menu and health symbols, no unload - is in
`..\..\docs\PLUGIN-ABI-QUICKREF.md`; the workflow is in
`..\..\docs\PLUGIN-COOKBOOK.md`.

Plan a plugin without touching the headset:

```powershell
$be  = (Resolve-Path dist\g3workbench\runtime\g3workbench-backend.exe).Path
$so  = (Resolve-Path target\plugin-sdk\hello_world.so).Path
$sha = (Get-FileHash -LiteralPath $so -Algorithm SHA256).Hash.ToLowerInvariant()
@{cmd='plugin.validate';path=$so;sha256=$sha} | ConvertTo-Json -Compress |
    & $be | ConvertFrom-Json | ConvertTo-Json -Depth 10
@{cmd='plugin.install';path=$so;sha256=$sha;safe_mode_first=$true;confirm='hello_world'} |
    ConvertTo-Json -Compress | & $be --plan
```

The only accepted install order is safe mode on, push the validated bytes plus descriptor,
safe mode off, start, confirm a fresh loader generation - which is what the backend's
`platform.install` and `plugin.install` already do; the order is not something a caller can
rearrange. A module that fails validation is refused before anything is written. On-headset
observation of the `[hello_world] hello from natartos` line and the remaining ABI unknowns
are listed in `..\..\docs\PLUGIN-ABI-QUICKREF.md` §10 and have not been collected here.

## Recovery, and what it cannot do

The app's recovery controls are deliberately narrow. `platform.recover` clears the crash
counter so mods can be enabled again after a crash-forced safe mode; it does not rebuild or
verify a tree. Safe mode stays available, and disabling a mod does not require recovery.

There is no in-app tree restore in this build: neither the UI nor the stdio contract has a
restore verb. `backup::select` accepts only a transaction whose record reached
`verified: true`, and an unverified record is never a restore source, so a recovery aimed at
the current live tree - which no record describes - is refused rather than guessed at. That
refusal stands: an unverified source is not quietly promoted into a restore.

Owner recovery is the on-device script only, and only as the existing documentation
describes it: the backend deploys `restore.sh` to `/data/local/tmp/natartos-restore.sh` at
backup time, and it is run over an already-working ADB shell with a transaction id:

```powershell
adb shell sh /data/local/tmp/natartos-restore.sh <txid>
```

It refuses a wrongly shaped or unverified id, and it restores the loader, the launcher and
the manifest in that order, verifies them, zeroes the counter last and leaves safe mode
only on a verified tree. Its real limits are recorded in `..\..\docs\BRICK-PATH-HUNT.md`
M01-M07: it restores three core files and not deleted plugins, descriptors or enabled
state; it does not check firmware or serial binding; it does not supervise the display; and
a symlinked or unwritable guard, a failed `sync` or a cut copy can leave a tree that is
neither old nor new. Treat it as the last route, verify the transaction and the guard
before running it, and read that document before relying on it. `tools\preflight.ps1` is
the read-only gate that belongs before any of this.

## Scope of this build

No device operation runs automatically, in the build or in the app. There is no raw USB
path, no unlock, no exploit and no automatic mutation retry. Platform installation writes
only under `/vendor/natartos` and requires that vendor area to already be writable: the
build does not remount, patch SELinux, rewrite stock init or address a block device, so it
cannot silently make read-only stock firmware writable. Activation is explicit and, after a
reboot, ADB must be re-enabled by hand where the firmware requires it.

Build-time Cargo and `git` reads are the only host work; the delivered backend and
companion perform no network operations.

## Verification status

The packaging run is the acceptance surface: it builds the three crates and the SDK module,
checks the payload against `manifest.json`, checks freshness against sources, hashes every
staged file and republishes only a complete folder. `..\..\scripts\smoke-release.ps1
-PackagePath dist\g3workbench` is the launch harness: it copies the folder out, starts it with
an isolated `APPDATA`, and reports the title, the child process, the first-run config and
shutdown. Nothing in this directory claims a pass that was not produced by one of those
runs.

Attribution: **toolya - https://toolya.dev**, Copyright (c) 2026 grom-labs,
AGPL-3.0-or-later plus its attribution term; see `runtime\toolya-NOTICE` in the package and
`integrations\toolya\README.md` here. natartos release provenance and licence travel with
its payload.
