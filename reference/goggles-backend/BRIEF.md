# Brief: gogglesctl-backend — Windows backend service

**You are building the backend only.** A separate Tauri/React application, written in parallel by someone else, is the UI. It speaks to your process over newline-delimited JSON. It renders what you report and decides nothing itself.

You do not build a UI. You do not build a device stack. You build a single Windows executable that wraps an existing, working CLI, validates plugin files, and reports honestly.

Read this document completely before writing code. Every requirement is testable.

---

## 0. What this is, and what is not

**Is:** a small, deterministic service that (a) invokes `toolya.exe` for every device operation, (b) validates a dropped plugin file before it goes near the device, (c) runs installs as explicit transactions with a safe-mode rollback, and (d) reports every outcome as a stable machine-readable envelope.

**Is not:**
- Not a device stack. No USB, no ADB, no DUML, no DCS, no protocol implementation.
- Not a reimplementation of g3. g3's architecture is not the target.
- Not a plugin loader. The device loads plugins; you move files.
- Not an abstraction layer over multiple vendors. There is one CLI: `toolya`.

**The design promise, in one sentence:** every mutating action is a bounded, reported, revertible transaction, and every failure names the exact thing that failed with the raw output attached.

---

## 1. Stack

**Rust**, single static-ish binary `gogglesctl-backend.exe`, no runtime dependencies.

Justification, so you do not relitigate it: the process is long-lived, must not leak child processes on Windows, and needs precise control over subprocess creation flags and timeouts. Rust with `tokio` for the event loop and `std::process` for children is the right weight. No async subprocess library that hides the exit path — you need to own it.

Crates: `serde`, `serde_json`, `tokio` (rt + process + io + time), `object` (ELF parsing), `sha2`, `anyhow` only inside internal functions — the wire format uses typed errors, never `anyhow`.

No `reqwest`, no `ureq`, no HTTP client at all. This binary makes zero network calls. Do not add a dependency that can open a socket.

---

## 2. The contract — frozen

The UI is being written against this exact document. Field names and command names do not change. If you believe one must change, stop and report it.

### Framing

- One request object per line on **stdin**.
- One response object per line on **stdout**.
- **stderr is for human diagnostics only.** The UI captures it and may show it on failure, but never parses it.
- Exactly one response per request, in order.
- The process runs until stdin closes.

### Requests

```
{"cmd":"status"}
{"cmd":"mods.list"}
{"cmd":"mods.set","id":"doom","enabled":false}
{"cmd":"plugin.validate","path":"C:\\…\\mod_x.so","sha256":"<64 hex, optional>"}
{"cmd":"plugin.install","path":"C:\\…\\mod_x.so","confirm":"<plugin id>",
 "safe_mode_first":true,"sha256":"<64 hex, optional>"}
{"cmd":"platform.install","confirm":"install"}
{"cmd":"platform.uninstall","confirm":"uninstall"}
{"cmd":"safe.set","on":true}
{"cmd":"safe.set","on":false,"confirm":"safe-off"}
{"cmd":"reboot","confirm":"reboot"}
{"cmd":"logs.tail","n":200}
{"cmd":"snapshot","out":"C:\\…\\snap.png"}
```

Unknown `cmd` → `E_UNKNOWN_CMD`. Malformed JSON → `E_BAD_REQUEST`, and the process continues. Never exit on a bad line.

### The `confirm` field

The confirmation the user actually typed. It is **a value, not a flag** — the backend re-checks it against the expected string, so a UI bug cannot bypass the gate.

| Command | Required `confirm` value |
|---|---|
| `platform.install` | `"install"` |
| `platform.uninstall` | `"uninstall"` |
| `plugin.install` | the plugin `id` returned by `plugin.validate` |
| `reboot` | `"reboot"` |
| `safe.set` with `on:false` | `"safe-off"` |
| `safe.set` with `on:true` | not required — safety-increasing |
| `mods.set` | not required — this is the recovery action |
| all read-only commands | not required |

Absent → `E_CONFIRM_REQUIRED`. Present but not byte-equal to the expected value → `E_CONFIRM_MISMATCH`. Comparison is exact: case-sensitive, no trimming. Both are checked **before** any subprocess is spawned.

### The `sha256` field

Optional, on `plugin.validate` and `plugin.install`. When present it must be 64 lowercase hex characters; compare it over the whole file bytes. Malformed (wrong length, non-hex, uppercase) → `E_BAD_REQUEST`. Mismatch → `E_PLUGIN_HASH_MISMATCH`. When absent, no hash check is performed and no warning is raised — it is genuinely optional, not a soft requirement.

### Response envelope

Exactly one of:

```json
{"ok":true,"data":{ … }}
{"ok":false,"error":{"code":"E_SOMETHING","msg":"one sentence, no trailing period",
                    "raw":"verbatim tool output","steps":["safe_on","validated"]}}
```

`raw` is never omitted. When there is no tool output, `raw` is `""`. Never truncate it. `msg` is one sentence, sentence case, no period, and never contains the word "error".

`error.steps` is **optional** and present only for `plugin.install` and `platform.install` failures. It lists the steps that actually completed, in order. This exists so the UI never has to parse `raw` — embedding a JSON line inside `raw` would violate the rule that raw output is never parsed.

### Payload shapes

**`status`**
```json
{
  "device":   {"present":true,"serial":"…","build":"…"},
  "session":  {"adb":true,"uid":0,"selinux":"enforcing","exec_probe":true},
  "platform": {"installed":true,"version":"v0.1.0",
               "bootcount_pending":false,"safe_mode":false}
}
```

`status` is the only command that must **always** succeed when the process is alive. If the device is absent, return `ok:true` with `present:false` — absence is a state, not an error.

**`mods.list`** → array, possibly empty
```json
[{"id":"doom","name":"Doom","enabled":true,
  "path":"/vendor/natartos/mods/mod_doom.so"}]
```

**`mods.set`** → `{}`. `enabled` is the requested end state, not a toggle.

**`platform.install` / `platform.uninstall` / `safe.set` / `reboot`** → `{}`

**`plugin.validate`** → always `ok:true`; validity is data, not an error
```json
{"valid":true,"id":"x","abi":"natartos",
 "exports":["natartos_mod_init"],"machine":"aarch64",
 "has_descriptor":true,"warnings":[]}
```
When invalid:
```json
{"valid":false,"reason_code":"E_PLUGIN_WRONG_ARCH",
 "reason":"ELF machine is x86_64, expected aarch64","warnings":[]}
```
**`id` is always present, valid or not.** It is the descriptor's `id` when a valid descriptor exists, otherwise the filename stem with every character outside `[a-z0-9_]` lowercased, and every other character replaced by `_`. This is the value the UI shows in the confirmation prompt and sends back as `confirm`, so it must be stable and non-empty for every input file.

**`plugin.install`**
```json
{"installed":true,"id":"x","loaded":true,
 "steps":["safe_on","validated","pushed","restarted","health_ok"]}
```

`steps` is the **ordered list of steps that actually ran**, and its final element names the last completed step. On failure, return `ok:false` with the code, and put the completed steps in `error.raw` as a JSON line — do not invent a partial `steps` array on the error path.

**`logs.tail`**
```json
[{"t":"2026-12-02T18:04:11Z","level":"info","msg":"…"}]
```

**`snapshot`** → `{"path":"C:\\…\\snap.png"}`

---

## 3. Error taxonomy — define these exactly

Stable, `SCREAMING_SNAKE`, never reused for a different meaning. The UI switches on these.

| Code | When |
|---|---|
| `E_UNKNOWN_CMD` | `cmd` not in the table |
| `E_BAD_REQUEST` | malformed JSON or missing required field |
| `E_BAD_ENVELOPE` | internal serialisation failure |
| `E_TOOLYA_MISSING` | `toolya.exe` not found |
| `E_TOOLYA_FAILED` | toolya exited non-zero |
| `E_TOOLYA_TIMEOUT` | toolya exceeded its deadline |
| `E_DEVICE_ABSENT` | no device visible to toolya |
| `E_ADB_DISABLED` | device present, ADB not enabled |
| `E_NO_PRIVILEGE` | ADB up, but not uid 0 |
| `E_EXEC_PROBE_FAILED` | uid 0, but no writable-and-executable path |
| `E_PLATFORM_MISSING` | natartos not installed |
| `E_BOOTCOUNT_PENDING` | bootcount file present; mutating work refused |
| `E_CONFIRM_REQUIRED` | mutating command without a `confirm` field |
| `E_CONFIRM_MISMATCH` | `confirm` present but not equal to the expected value |
| `E_SAFE_MODE_FAILED` | could not enter safe mode before an install |
| `E_PLUGIN_NOT_FOUND` | path does not exist |
| `E_PLUGIN_NOT_ELF` | not an ELF file |
| `E_PLUGIN_WRONG_ARCH` | `e_machine != 183` or not 64-bit LE |
| `E_PLUGIN_NO_ENTRY` | dynamic symbols lack `natartos_mod_init` |
| `E_PLUGIN_DESCRIPTOR_INVALID` | sibling `.json` present but unparsable |
| `E_PLUGIN_HASH_MISMATCH` | supplied sha256 does not match |
| `E_PLUGIN_INSTALL_FAILED` | push reported failure |
| `E_PLUGIN_NOT_LOADED` | pushed, but the device never reported it loaded |
| `E_INTERNAL` | anything unclassified — must include the panic site in `raw` |

Every `E_` code must be reachable by a test.

---

## 4. Architecture

Six layers. Each testable without a device.

```
wire          stdin/stdout framing, JSON parse, envelope serialise
  ↓
dispatch      cmd → handler; enforces confirmation and boot gate
  ↓
domain        status, mods, plugin, platform — pure logic over a `Tool` port
  ↓
tool          spawn toolya, capture, timeout, map exit → typed error
  ↓
probe         ELF/symbol/descriptor validation — pure, offline
  ↓
state         boot gate, safe mode, in-flight operation lock
```

**The `Tool` port is the seam.** Define a trait:

```rust
trait Tool {
    async fn run(&self, args: &[String], deadline: Duration) -> Result<Output, ToolError>;
}
```

Two implementations: `ToolyaProcess` (real) and `ReplayTool` (test, returns recorded outputs by argv). **Every domain test runs against `ReplayTool`.** No test may require a device or a real `toolya.exe`.

`probe` takes a `&Path` and a byte reader. It never spawns anything.

---

## 5. The toolya layer

### Invocation

Only these argv shapes exist:

```
toolya adb --yes [--no-telemetry]
toolya natartos status
toolya natartos mods
toolya natartos mods load <name>
toolya natartos mods unload <name>
toolya natartos install --yes
toolya natartos uninstall --yes
toolya natartos push <files…>
toolya natartos logs
toolya natartos snap -o <file>
toolya natartos safe <on|off>
toolya natartos start
toolya natartos stream [--local <dir>]
toolya natartos stream --stop
toolya input <key|down|up|raw>
toolya reboot
```

`--no-telemetry` is **always** passed. This product makes no outbound calls and must not cause one.

### Process rules

- Spawn with `CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP` on Windows. No console window may flash.
- Pass argv as an array. Never build a command string. Never invoke through `cmd.exe`.
- Capture stdout and stderr separately and keep both verbatim.
- Deadlines: **30 s** for read-only, **180 s** for mutating. On expiry, kill the child tree, then return `E_TOOLYA_TIMEOUT` with whatever was captured.
- On process exit, kill every child. Register a Windows job object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` so orphans cannot survive a backend crash.
- **`--yes` is added only after the `confirm` field has been checked against the table in §2 and matched.** `--yes` is never derived from a boolean and never defaulted. The check happens before spawn.

### Output handling

`toolya` prints human prose. **Do not parse prose to decide anything.**

State comes from files and from the two structured surfaces that exist:

- `/data/.natartos_bootcount` → `platform.bootcount_pending`
- `/data/.natartos_status` → `platform.version`, `platform.safe_mode`
- `/vendor/natartos/enabled/` → `enabled` per mod in `mods.list`
- `/vendor/natartos/mods/*.so` + sibling `*.json` → mod `id` and `name`

Read those through `toolya`, and where no structured surface exists, return `null` and let the UI render `unknown`. Never infer a value from a sentence. Where you must parse `toolya`'s `status` output for want of anything better, isolate that parse in one function, one test per output shape, and treat an unrecognised shape as `null` — never a guess.

---

## 6. Plugin validation — the real engineering

`plugin.validate` runs before any install and never touches the device.

### Checks, in order, first failure wins

1. **Exists and is a regular file.** `E_PLUGIN_NOT_FOUND`.
2. **ELF magic.** `\x7fELF` at offset 0. `E_PLUGIN_NOT_ELF`.
3. **64-bit, little-endian, AArch64.** `EI_CLASS == 2`, `EI_DATA == 1`, `e_machine == 183` (EM_AARCH64), `e_type == 3` (ET_DYN). `E_PLUGIN_WRONG_ARCH`.
4. **Exports `natartos_mod_init`.** Present in the dynamic symbol table, defined (`st_shndx != SHN_UNDEF`), type `STT_FUNC`. `E_PLUGIN_NO_ENTRY`.
5. **Collect evidence for the report:** `natartos_mod_register`, `natartos_health_signal` (type `STT_OBJECT` — its absence is a warning, not an error), plus any `natartos_*` symbols found.
6. **Descriptor.** A sibling `<stem>.json` is optional. If present, parse and validate: requires `id`, `name`, `type`; `type` ∈ `{app, tweak, theme, hook}`; `menu.action` ∈ `{launch, toggle, submenu}` when `menu` is present. `E_PLUGIN_DESCRIPTOR_INVALID`.
7. **Optional sha256.** If the request carries `sha256`, validate its shape first (64 lowercase hex, else `E_BAD_REQUEST`), then compare it over the whole file. Mismatch → `E_PLUGIN_HASH_MISMATCH`. Absent → skip entirely, no warning.

### Warnings, not errors

- No descriptor → `has_descriptor:false`, warning `"no descriptor; mod will load but may not appear in the menu"`.
- No `natartos_health_signal` → warning `"no health signal; loader cannot confirm liveness"`.
- Descriptor `id` differs from filename stem → warning naming both.

### Reporting

Return `exports` as a sorted array of the `natartos_*` symbols found, `machine` as `"aarch64"`, `abi` as `"natartos"`. `valid` is true only when no check failed.

---

## 7. The install transaction

`plugin.install` is the only operation with a real failure mode that can leave a device worse. It is a transaction, not a sequence of calls.

```
1  gate        bootcount clear? platform installed? `confirm` equal to the plugin id?
                → E_BOOTCOUNT_PENDING / E_PLATFORM_MISSING /
                  E_CONFIRM_REQUIRED / E_CONFIRM_MISMATCH
2  validate    run §6 in-process, including `sha256` when supplied.
                invalid → the validate reason code, nothing installed, no steps
               steps += "validated"
3  safe_on     toolya natartos safe on        → E_SAFE_MODE_FAILED
               steps += "safe_on"
4  push        toolya natartos push <so> [<json>]
                → E_PLUGIN_INSTALL_FAILED, and attempt safe_on again before returning
               steps += "pushed"
5  restart     toolya natartos start          (loader picks up the new mod)
               steps += "restarted"
6  confirm     poll `status` + `logs` until the mod id appears as loaded,
               deadline 60 s
               loaded    → steps += "health_ok", return ok
               not loaded → safe_on, then E_PLUGIN_NOT_LOADED with the tail of the
                            device log in `raw` and the completed steps in
                            `error.steps`
```

Rules:
- **One install in flight at a time.** A second `plugin.install` while one runs → `E_INTERNAL` with `raw` naming the blocking operation. Do not queue silently.
- `safe_mode_first:false` skips step 3 only if `platform.safe_mode` is already true. Otherwise reject with `E_CONFIRM_REQUIRED`.
- Step 4 always pushes the descriptor alongside the `.so` when one exists. A mod that loads but is invisible in the menu is a support ticket.
- Never leave safe mode on after a successful install. Never leave it off after a failure.
- On any unexpected path, safe mode on is the resting state.

---

## 8. Boot gate

On startup and on every `status`, read `/data/.natartos_bootcount`.

- Present → `platform.bootcount_pending: true`.
- While true, **every mutating command returns `E_BOOTCOUNT_PENDING`.** `status`, `mods.list`, `plugin.validate`, `logs.tail` and `snapshot` remain allowed.
- Clearing is the user's decision: the UI sends no separate command; the gate lifts when the file is gone, which happens when the device boots cleanly with mods loading, or when the user disables a mod.
- **Never delete that file.** It is the device's own safety mechanism. Deleting it is the one action that removes the fallback.

---

## 9. Capability session

Keep this from the earlier work; it is the right height.

`session` reports what is *observed*, not what is assumed:

- `adb` — `toolya natartos status` or `adb devices` reachability
- `uid` — effective uid as observed
- `selinux` — `permissive` / `enforcing` / `unknown`
- `exec_probe` — **a real probe.** Write a small file to a device path and execute it. `uid == 0` alone does not establish execution capability: a `noexec` mount or an SELinux context will refuse. Report `false` when the probe fails.

Re-verify on every `status` after a reconnect or reboot. Cache nothing across process restarts.

---

## 10. Safety rules

Hard requirements. Each has a test.

- The backend contains **no** operation that writes to `/system`, remounts a partition, or addresses a block device. Not disabled — absent.
- No command is dispatched without checking the confirmation token, and the check happens before the subprocess is spawned.
- Never auto-retry. Never fall back to a different mechanism. On failure, stop and report observed state.
- Never delete `/data/.natartos_bootcount`.
- Kill the child tree on timeout and on exit. No orphaned `toolya.exe`.
- Zero network. No dependency that can open a socket.

---

## 11. Acceptance criteria

Each is a test. Ship nothing that fails one.

1. `status` with no device attached returns `ok:true` with `device.present:false`. The process does not exit and does not error.
2. Every `E_` code in §3 is produced by at least one test using `ReplayTool`.
3. A malformed JSON line produces `E_BAD_REQUEST`, and the next line is handled correctly.
4. An unknown `cmd` produces `E_UNKNOWN_CMD` and the process stays alive.
5. `plugin.validate` on an x86_64 ELF returns `valid:false` with `E_PLUGIN_WRONG_ARCH`, and no `toolya` process is spawned.
6. `plugin.validate` on an AArch64 `.so` lacking `natartos_mod_init` returns `E_PLUGIN_NO_ENTRY`.
7. `plugin.validate` on a real `natartos_loader.so`-style file returns `valid:true` with `exports` containing `natartos_mod_init`.
8. `plugin.install` with `bootcount_pending` returns `E_BOOTCOUNT_PENDING` and the `ReplayTool` records **zero** invocations.
9. `plugin.install` where step 6 never confirms returns `E_PLUGIN_NOT_LOADED` **and** a `safe on` invocation follows it.
10. A `toolya` child that ignores the deadline is killed, its tree with it, and `E_TOOLYA_TIMEOUT` carries the partial output.
11. `--no-telemetry` appears on the `adb` invocation in every recorded argv.
12. No `--yes` appears in any recorded argv unless the request carried a confirmation token.
13. The binary produces no console window when spawned from another process.
14. `grep` of `Cargo.lock` shows no HTTP client crate.
15. `platform.install` without `confirm` returns `E_CONFIRM_REQUIRED`; with `confirm:"wrong"` returns `E_CONFIRM_MISMATCH`; in both cases `ReplayTool` records zero invocations.
16. `plugin.install` with `confirm` set to a different plugin's id returns `E_CONFIRM_MISMATCH`, not `E_PLUGIN_NOT_FOUND`.
17. `safe.set` with `on:true` succeeds with no `confirm`; with `on:false` and no `confirm` returns `E_CONFIRM_REQUIRED`.
18. `plugin.validate` with a malformed `sha256` returns `E_BAD_REQUEST`; with a well-formed but wrong hash returns `valid:false` / `E_PLUGIN_HASH_MISMATCH`.
19. A `plugin.install` failing at the load-confirmation step returns `ok:false` with `error.steps == ["safe_on","validated","pushed"]`.
20. `plugin.validate` returns a non-empty `id` for a `.so` with no descriptor, and the same `id` for the same path on repeated calls.

---

## 12. Build order

Each step ends in something runnable and testable.

1. **Wire** — stdin/stdout framing, envelope, error taxonomy, `E_UNKNOWN_CMD`, `E_BAD_REQUEST`, a `status` that always returns. Binary runs, speaks the protocol, exits cleanly on stdin close.
2. **Tool port** — `ToolyaProcess` + `ReplayTool`, job object, `CREATE_NO_WINDOW`, timeouts, child-tree kill. `toolya-plan`-style dry run that prints argv without spawning.
3. **Probe** — §6 in full, pure, offline, exhaustively tested against fixture ELFs.
4. **Status and mods** — `status`, `mods.list`, `mods.set`, boot gate, capability session.
5. **Install** — §7 transaction against `ReplayTool`, then against hardware.
6. **Logs, snapshot, stream, input, reboot.**

Do not start step *n+1* before step *n* passes its acceptance criteria.

---

## 13. What to carry over, and what to drop

**Carry over:** the capability-session verification, the exec probe, the typed error discipline, the attribution handling for toolya's NOTICE.

**Drop from the main line:** the DUML frame work, the USB transport, the DCS push engine, the pinned `toolya-core` linkage, `g3ctl`'s CLI. They are not wrong — they are aimed at a problem that is already solved upstream. Keep them on a branch named `fallback-g3-route` for the day `toolya` fails on this firmware. Do not wire them into the binary.

Direct integration of `toolya-core` was defensible when the goal was a device stack. It is not defensible now: it costs maintenance and buys nothing, and the private-use AGPL question is not a factor.

---

## 14. What not to do

- Do not add a command, rename a field, or change a code.
- Do not parse `toolya`'s prose to decide anything.
- Do not implement any part of the device protocol.
- Do not design a plugin ABI or a plugin loader. The device has one: `natartos_mod_init`, `natartos_mod_register`, `natartos_health_signal`, in-process `.so`. Read `grom-labs/natartos`: `MOD_SPEC.md`, `include/natartos_common.h`, and the v0.1.0 `manifest.json`.
- Do not build a per-plugin process superg3 or an IPC framework for plugins. That design space is closed.
- Do not retry, do not fall back, do not recover silently.
- Do not delete the bootcount file.
- Do not add a network dependency.
- Do not build a GUI.
