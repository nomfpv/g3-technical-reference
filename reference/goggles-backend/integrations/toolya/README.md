# Offline toolya integration

This overlay supplies the machine interface missing from upstream toolya. It
reuses upstream `core` and `cli/src/usb.rs` without changing their protocol code.
It replaces the CLI entry point: legacy natartos installation/cleanup, network
downloads/telemetry, TCP ADB and policy patching are not included. The backend
itself has no USB/ADB/protocol dependencies and only launches `toolya.exe`.

```powershell
powershell -NoProfile -File integrations\toolya\Build-Toolya.ps1 -Upstream C:\src\toolya
```

Development used upstream commit `62ad6ab50431ee711fc8c3356bfe6cfcd58458cf`.
Generated source is under `target/toolya-offline-src`; the executable and NOTICE
are copied to `target/release`. The overlay source is AGPL-3.0-or-later with the
upstream attribution preserved: **toolya — https://toolya.dev**. Distribute the
generated source, this backend source, and upstream LICENSE/NOTICE/THIRD-PARTY-NOTICES
alongside the companion when sharing the build.

No HTTP client is a dependency of either build. Upstream adb_client's library
contains other transport implementations; this entry point selects direct USB
only (VID 0x2ca3/PID 0x0020), refuses ambiguity, and never starts/connects an ADB
server or TCP transport. The backend also removes inherited TCP-ADB configuration.

## Machine interface

All calls append `--no-telemetry`. Missing that flag is refused. No shell is
launched on the host. Fixed one-shot device scripts go through upstream ADB APIs;
their own exit markers are parsed in `checked`, never human prose. Device paths
are restricted to ASCII basenames under `/vendor/natartos`; symlink ancestors
are refused before writes. Stream/TCP/input/unsafe research commands are absent.

Success stdout is exactly `{"schema":1,"data":<payload>}` plus newline. Failures
exit nonzero, diagnostics on stderr. Backend parser accepts schema 1 only.

| argv before telemetry flag | data |
| --- | --- |
| `backend-v1 status` | `{status:<wire status>,generation:string|null,loaded:string[]}` |
| `backend-v1 mods` | wire mods array |
| `backend-v1 mods load <id>` / `unload <id>` | `{}` |
| `backend-v1 logs` | wire logs array |
| `backend-v1 safe on` / `off` | `{}` |
| `backend-v1 push <so> [<json>]` | `{}` |
| `backend-v1 start` | `{generation:string}` |
| `backend-v1 install --local <directory> --yes` | `{}` |
| `backend-v1 uninstall --yes` | `{}` |
| `backend-v1 recover` | `{}` |
| `backend-v1 snap -o <local-png>` | `{}` |
| `backend-v1 reboot --yes` | `{}` |
| `adb --yes` | `{}` |

The backend emits `--yes` only after matching the wire confirmation. The companion
is internal, not an alternative confirmation UI. Status reports file existence,
manifest JSON, enabled-directory entries, uid, SELinux, and an actual unique
write/execute probe. Invalid installed descriptors use filename id/name; ambiguous
ids refuse work. Load evidence compares exact mapped paths in kernel `/proc/PID/maps`.
Start must observe a new dji_glasses PID before returning its generation identifier.

Install verifies/copies only schema-1 local manifest references under
`/vendor/natartos`, on an already-writable vendor filesystem. `backup` and `remove`
directives are not executed, and `init_rc` is rejected. There are no stock init or
policy changes. Uninstall removes only `/vendor/natartos`. Safe-off removes only
the disabled flag. Bootcount is never deleted, reset, or overwritten.

## Unverified on hardware

Physical USB driver claims, actual exec probe, writable vendor permissions,
inject.sh restart behavior, enabled-directory semantics, health/bootcount clearing,
and framebuffer capture need target-firmware verification. A stock read-only vendor
partition cannot be provisioned by this build under the no-remount/no-policy-patch
rule. Boot integration must already be supplied by provisioning/firmware. Unknown
observations remain null and refuse unsafe work.
