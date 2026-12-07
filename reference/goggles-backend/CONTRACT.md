# gogglesctl-backend wire contract v1

Supersedes BRIEF.md: adds checked confirmations, optional hashes, structured failure evidence, explicit unknown-state refusal, offline toolya integration, and `adb.enable` as the twelfth command; corrects bootcount presence versus value, boot-gate recovery, and safe-mode transaction contradictions.

This file is the single source of truth for the UI and backend. UTF-8 JSON Lines
over stdin/stdout, one request per line and exactly one response per request, in
input order. Requests may arrive while work runs; a second concurrent mutation is
refused, not queued for execution. Responses still retain input order. Each reply
is flushed immediately. EOF drains accepted requests then exits. Empty lines,
invalid UTF-8/JSON, duplicate/unknown fields, missing fields and incorrect types
produce `E_BAD_REQUEST`; an unknown string `cmd` produces `E_UNKNOWN_CMD`.
Diagnostics use stderr only. No request IDs or unsolicited stdout messages.

## Envelopes and common types

Success: `{"ok":true,"data":<command payload>}`

Failure:
```json
{"ok":false,"error":{"code":"E_TOOLYA_FAILED","msg":"Toolya exited unsuccessfully","raw":"verbatim stdout followed by verbatim stderr","output":[{"argv":["backend-v1","status","--no-telemetry"],"exit_code":1,"stdout":"","stderr":"device unavailable\n"}]}}
```

`error.code`, `error.msg`, `error.raw`, `error.output` are always present. `raw` is
the concatenation of captured stdout then stderr for each invocation, in invocation
order, with no markers and no truncation. No tool output means `raw:""` and
`output:[]`. `output` preserves stream boundaries, argv and exit codes; exit_code
is null for a killed or unstarted process. UTF-8 output is preserved verbatim;
invalid UTF-8 is decoded with replacement characters. The UI never parses `raw`.
`msg` is sentence case, no period and does not contain the word "error".

For `plugin.install` and `platform.install` failures only, `error.steps` is an
always-present ordered string array of completed steps (possibly empty).
Framing and request-parse failures use the generic envelope because no command
has been accepted yet.
`error.rollback` is also present on those failures: null if no mutation started,
otherwise `{"attempted":true,"safe_mode":true|false|null,"code":null|<error code>}`.
This reports a *separate safety compensation*, never a silent retry of failed work.
Safe mode is not claimed restored when its operation fails. Prior tool output is
kept alongside compensation output. Internal failures include a source site in
`raw`. No nested JSON is hidden in `raw` for the UI to interpret.

If the initial safe-on attempt itself fails, it is not repeated; rollback reports
that attempt with `safe_mode:null` and its failure code.

Paths are non-empty Windows/local path strings. IDs match `[a-z0-9_][a-z0-9_-]*`.
All fields are required unless explicitly marked optional. `sha256` is optional
on validation/install only: exactly 64 lowercase hexadecimal characters, compared
against all file bytes; malformed input is `E_BAD_REQUEST`. Absence skips hashing
comparison. `confirm` is optional in request syntax to permit a typed missing-
confirmation response. When required, compare the exact string, case sensitively,
without trimming, **before any subprocess for that request**. Missing yields
`E_CONFIRM_REQUIRED`; unequal yields `E_CONFIRM_MISMATCH`. `--yes` is possible
only after this comparison succeeds. `safe_mode_first` is not a confirmation.

## Commands and worked examples

### 1. status

No additional fields. Always succeeds, including missing/broken toolya. All
observations except selinux can be null when unobserved. Absence is false only
when toolya's structured observation establishes it. SELinux is `enforcing`,
`permissive`, or `unknown`. ADB is observed reachability, uid the effective uid,
exec_probe the result of a real temporary-file write/execute/cleanup probe.
No enabling ADB or changing safe mode is hidden in status. Probe is confined to
`/data/local/tmp`; bootcount is never written. Each call refreshes all state.

```json
{"cmd":"status"}
{"ok":true,"data":{"device":{"present":false,"serial":null,"build":null},"session":{"adb":false,"uid":null,"selinux":"unknown","exec_probe":null},"platform":{"installed":null,"version":null,"bootcount_pending":null,"safe_mode":null}}}
```

### 2. mods.list

No additional fields. Array sorted by id, each item has `id:string`, `name:string`,
`enabled:boolean|null`, `path:string`. Read `.so` files and sibling descriptors,
and enabled-directory entries through structured toolya output, never prose.

```json
{"cmd":"mods.list"}
{"ok":true,"data":[{"id":"doom","name":"Doom","enabled":true,"path":"/vendor/natartos/mods/mod_doom.so"}]}
```

### 3. mods.set

`id:string`, `enabled:boolean`. Idempotent end state; no confirmation, because
disabling is a recovery action. Enabling requires a clear boot gate. Disabling
remains allowed with pending bootcount and never removes or resets that file.
An unknown mod yields `E_MOD_NOT_FOUND`. Device checks still apply.

```json
{"cmd":"mods.set","id":"doom","enabled":false}
{"ok":true,"data":{}}
```

### 4. plugin.validate

`path:string`, optional `sha256:string`. Offline, always succeeds for a validly
formed request; validity is payload data. Checks in order: regular file, ELF
magic, ELF64 little-endian AArch64 ET_DYN, a defined exported dynamic STT_FUNC
`natartos_mod_init`, descriptor, optional hash. No plugin code is executed.
Dynamic exported `natartos_*` symbols are sorted. A defined STT_OBJECT health
signal suppresses its warning. Descriptor requires nonempty valid `id`, `name`,
`type` in `app|tweak|theme|hook`; `menu` can be absent/null, otherwise requires
`action` in `launch|toggle|submenu|info` (matching upstream MOD_SPEC).
Optional descriptor fields are retained for the device, not executed here.

Valid payload: `valid:true,id:string,abi:"natartos",exports:string[],machine:
"aarch64",has_descriptor:boolean,warnings:string[]`.
Invalid payload: `valid:false,id:string,reason_code:<plugin code>,reason:string,
warnings:string[]`. `id` always exists: use a valid descriptor id when descriptor
validation is reached and succeeds, otherwise lowercase ASCII filename stem with
non `[a-z0-9_]` characters replaced by `_`; an empty result becomes `plugin`.
Warnings: missing descriptor, missing health signal, differing descriptor id/stem.
Unreadable or malformed ELF internals fail validation; they cannot crash the service.

```json
{"cmd":"plugin.validate","path":"C:\\mods\\x.so"}
{"ok":true,"data":{"valid":true,"id":"x","abi":"natartos","exports":["natartos_health_signal","natartos_mod_init"],"machine":"aarch64","has_descriptor":true,"warnings":[]}}
{"cmd":"plugin.validate","path":"C:\\mods\\bad.so"}
{"ok":true,"data":{"valid":false,"id":"bad","reason_code":"E_PLUGIN_NOT_ELF","reason":"File is not an ELF object","warnings":[]}}
```

### 5. plugin.install

`path:string`, `safe_mode_first:boolean` (optional, defaults true), optional
`sha256:string`, `confirm:string` required to equal validation's id.
Validation and confirmation precede subprocesses. A previously observed pending
boot gate refuses the request without tool calls; otherwise refresh the gate
before mutation. Requires observed device, ADB, uid 0, exec capability, installed
platform, and known clear bootcount. Unknown safety state refuses work.

Completed steps on success, in order: `validated`, `safe_on` (omitted only when
safe_mode_first=false and safe mode is already observed on), `pushed`, `safe_off`,
`restarted`, `health_ok`. Pushes a private validated copy of the SO and descriptor
in one toolya call without restarting, then leaves safe mode to start the loader.
Poll structured status/logs for up to 60 seconds for this id loaded in the current
loader session. Old free-text log mentions are not evidence. After any failed
mutating step, attempt safe on once; preserve both the primary failure and the
compensation result. Do not retry the failed step. Preflight refusals do not touch
the device. Success ends with safe mode off. A second install/mutation in flight
returns `E_INTERNAL` naming the blocking command and source site.

```json
{"cmd":"plugin.install","path":"C:\\mods\\x.so","safe_mode_first":true,"confirm":"x"}
{"ok":true,"data":{"installed":true,"id":"x","loaded":true,"steps":["validated","safe_on","pushed","safe_off","restarted","health_ok"]}}
```

### 6. platform.install

`confirm:"install"`; optional `local:string` selects an offline natartos
distribution directory, otherwise `<backend executable directory>/natartos-dist`.
Never downloads. Before device access validate schema-1 manifest, reference hashes,
and confined destination paths. Companion toolya installs only under
`/vendor/natartos` on an already-writable vendor filesystem. No remount or policy
patch. Firmware boot integration is a precondition supplied by firmware/provisioning;
installation does not rewrite stock init files. Device/capability/boot gates apply.
Success payload `{}`. Steps: `prepared`, `safe_on`, `installed`, `safe_off`,
`restarted`, `health_ok`. Health requires observed installed platform/version.
Any failure after mutation starts attempts safe on once, with structured evidence.

```json
{"cmd":"platform.install","confirm":"install","local":"C:\\natartos-dist"}
{"ok":true,"data":{}}
```

### 7. platform.uninstall

`confirm:"uninstall"`. Device/capability/boot gates apply. Enter safe mode, remove
the confined natartos installation through safe toolya integration; never delete,
reset, or overwrite bootcount. Leave safe mode on. Preserve stock init and policy.

```json
{"cmd":"platform.uninstall","confirm":"uninstall"}
{"ok":true,"data":{}}
```

### 8. safe.set

`on:boolean`; require `confirm:"safe-off"` only for `on:false`. Turning safe mode
on is always allowed as recovery even with pending/unknown bootcount. Turning it
off requires known clear bootcount and installed platform. Never resets bootcount.

```json
{"cmd":"safe.set","on":true}
{"ok":true,"data":{}}
{"cmd":"safe.set","on":false,"confirm":"safe-off"}
{"ok":true,"data":{}}
```

### 9. reboot

`confirm:"reboot"`. Device/capability/clear-boot gates apply. Execute graceful
reboot through toolya, invalidate all cached observations. No automatic reconnect,
ADB enable, hard reboot or alternative mechanism.

```json
{"cmd":"reboot","confirm":"reboot"}
{"ok":true,"data":{}}
```

### 10. logs.tail

`n:integer` in 0..10000. Returns the last n records, chronological order, each
`t:string|null`, `level:"info"|"warn"|"debug"|"error"|"unknown"`, `msg:string`.
Structured records preserve observed timestamps/levels. Unstructured device log
lines are display-only (`t:null,level:"unknown"`), never used for decisions.

```json
{"cmd":"logs.tail","n":2}
{"ok":true,"data":[{"t":null,"level":"unknown","msg":"[loader] started"}]}
```

### 11. snapshot

`out:string`, a local PNG destination. Allowed during bootcount pending. Capture
through toolya into a temporary sibling file, check PNG signature, atomically
publish without silently overwriting an existing file. Success contains only
`path:string`, the absolute output path. Failure leaves no partial destination.

```json
{"cmd":"snapshot","out":"C:\\captures\\snap.png"}
{"ok":true,"data":{"path":"C:\\captures\\snap.png"}}
```

### 13. platform.recover

`confirm:"recover"`. The single explicit path that clears the native bootcount.
Requires an observed, rooted device (present, ADB, uid 0) but is allowed while
bootcount is pending, because its purpose is to leave a crash-forced safe mode.
Writes four zero bytes to the counter under `/data` only; never touches `/vendor`,
`/system`, mods, or safe-mode state. After recovery, call status and then leave
safe mode as needed. Success payload `{}`.

```json
{"cmd":"platform.recover","confirm":"recover"}
{"ok":true,"data":{}}
```

### 12. adb.enable

`confirm:"enable-adb"`. Explicit operation; never run automatically from another
command. Invokes `toolya adb --yes --no-telemetry` once. Allowed while bootcount is
pending because it restores the recovery interface, not mod execution. Success
payload `{}` means enable was accepted; call status to observe re-enumeration.
This resolves the brief's eleven named commands versus twelve requested commands.

```json
{"cmd":"adb.enable","confirm":"enable-adb"}
{"ok":true,"data":{}}
```

## Stable failure codes

Bootcount is the native four-byte little-endian unsigned counter. Missing means
clear; value zero means clear; a nonzero value means pending; any other format
means unknown and refuses unsafe mutation. The loader itself resets the counter
after a healthy 30-second session. The backend writes it only through the explicit,
confirmed `platform.recover` command (which zeroes it); no other path writes it, and
nothing ever deletes it.
This corrects the brief's presence-only rule, which would permanently block a
healthy device because the native loader retains its counter file.

| Code | Meaning |
| --- | --- |
| `E_UNKNOWN_CMD` | Unknown command string |
| `E_BAD_REQUEST` | Invalid JSON, fields, types, id, range or hash syntax |
| `E_BAD_ENVELOPE` | Internal response serialization failure |
| `E_TOOLYA_MISSING` | Configured toolya executable is missing |
| `E_TOOLYA_FAILED` | Toolya failed or returned invalid structured output |
| `E_TOOLYA_TIMEOUT` | Toolya exceeded its deadline; child tree terminated |
| `E_DEVICE_ABSENT` | Structured observation establishes device absence |
| `E_ADB_DISABLED` | Device present but ADB is not reachable |
| `E_NO_PRIVILEGE` | Observed effective uid is not zero |
| `E_EXEC_PROBE_FAILED` | Actual write/execute probe failed |
| `E_PLATFORM_MISSING` | Platform is observed absent |
| `E_BOOTCOUNT_PENDING` | Native bootcount is nonzero; unsafe mutation refused |
| `E_CONFIRM_REQUIRED` | Required confirmation absent or unsafe safe_mode_first=false |
| `E_CONFIRM_MISMATCH` | Confirmation differs from expected exact value |
| `E_SAFE_MODE_FAILED` | Entering or leaving safe mode failed |
| `E_PLUGIN_NOT_FOUND` | Plugin is absent, unreadable, or not a regular file |
| `E_PLUGIN_NOT_ELF` | Plugin lacks ELF magic or its ELF tables are malformed |
| `E_PLUGIN_WRONG_ARCH` | Plugin is not ELF64 LE AArch64 ET_DYN |
| `E_PLUGIN_NO_ENTRY` | Missing defined exported dynamic STT_FUNC entry point |
| `E_PLUGIN_DESCRIPTOR_INVALID` | Present descriptor is unreadable or invalid |
| `E_PLUGIN_HASH_MISMATCH` | Supplied plugin hash differs |
| `E_PLUGIN_INSTALL_FAILED` | Toolya plugin push failed |
| `E_PLUGIN_NOT_LOADED` | Current loader session never established plugin load |
| `E_STATE_UNKNOWN` | Required safety state is unobserved |
| `E_MOD_NOT_FOUND` | Requested id is absent from observed mods |
| `E_PLATFORM_PACKAGE_INVALID` | Offline distribution is missing or invalid |
| `E_SNAPSHOT_FAILED` | Destination/capture/PNG/publication failed |
| `E_BACKUP_FAILED` | Pre-install device backup refused, failed or was not verified; nothing was written |
| `E_INTERNAL` | Unclassified failure or concurrent mutation; source site included |

## Toolya integration and safety boundary

The upstream CLI lacks required structured surfaces and contains unsafe legacy
uninstall/safe-off behavior. This backend uses the supplied `backend-v1` extension,
not those legacy paths. See `integrations/toolya/README.md` for the build overlay.
Each call is an argv array passed to `toolya.exe`, never to a host shell.
All calls include `--no-telemetry`; inherited TCP-ADB/telemetry environment is
removed. Commands are `backend-v1 status|mods|logs|safe|push|start|install|uninstall|
recover|snap|reboot|backup` and the explicitly confirmed `adb` enable command. The extension
uses upstream USB/ADB implementation; no device protocol is implemented here.
Structured reply schema and supported argv are defined in that integration doc.
An incompatible stock executable fails closed instead of parsing prose.

Read deadline 30 seconds; mutation deadline 180 seconds; health confirmation total
60 seconds, including tool call time. Windows children start suspended, with
CREATE_NO_WINDOW and CREATE_NEW_PROCESS_GROUP, are assigned to a kill-on-close
job before resuming, and their entire job is terminated on timeout, cancellation,
normal completion or backend exit/crash. Output pipes are drained separately.
No network operation, automatic retry, remount, block-device access, system write,
bootcount mutation, protocol fallback, plugin execution or GUI is part of backend.

Those are per-tool deadlines. The native UI transport watchdog is 65 seconds for
read commands (status preflight plus the read) and 1200 seconds for mutations
(preflight, bounded transaction steps, health, and safety compensation). It does
not kill a backend that is still completing bounded work.

Local startup configuration is outside the wire contract: `--toolya <exe>`
(default sibling toolya.exe), `--plan` (same request protocol but returns argv and
offline validation evidence without spawning), and `--version` (human attribution).
In plan mode each successful payload is `{"argv":string[][],"validation":null|<plugin.validate payload>}`;
validation/confirmation syntax still applies, but no observed-device safety claim
is made. Staging paths use descriptive `<staged-...>`/`<validated-package>` placeholders.
Plan is inspection only and never authorizes later execution.
