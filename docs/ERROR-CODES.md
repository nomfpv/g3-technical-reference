# ERROR-CODES — verified against source

Rewritten from source, not from the previous revision. Every line number below was read in the
file named, not inferred from a diff.

Path roots (all relative to `reference,research/`, except §8):

| Prefix | Root |
| --- | --- |
| `src/` | `goggles-backend/src/` |
| `tests/` | `goggles-backend/tests/` |
| `ui/src/` | `goggles-ui/src/` |
| `usb/` | `g3ctl/crates/g3-usb/src/` |
| C modules | `C:\src\c-modules\` |

Grades: **SPECIFIED** = read directly in source. **INFERRED** = follows from source order/values but
not stated. **UNKNOWN** = not settled by anything read; the settling command is given in §10.

## 0. Two facts that shape the whole reference

| Fact | Evidence | Grade |
| --- | --- | --- |
| No Rust error code in this project has a numeric value. `ErrorCode`, `g3_usb::Error`, `g3_dcs::Error`, `g3_duml::Error` are plain enums with no `#[repr]` and no explicit discriminants; identity is the serde rename (backend) or the variant name. | `src/error.rs:4-62`; `usb/error.rs:14-118`; `g3ctl/crates/g3-dcs/src/error.rs:14-137`; `g3ctl/crates/g3-duml/src/error.rs:10-75` | SPECIFIED |
| `goggles-backend` has **no `Display` impl** for `ErrorCode` or `WireError`. The human text is `WireError.msg: &'static str` (`src/error.rs:67`), chosen at each raise site and freely differing between sites that share a code. | `grep -rn "impl.*Display" goggles-backend/src/*.rs` → only `src/error.rs:118: pub fn internal(detail: impl std::fmt::Display)` | SPECIFIED |

The `0x0025xxxx` values in the g3ctl doc-comments are offsets into the vendor companion binary,
not error numbers — the file's own header says so: "Display strings are kept close to the vendor
companion's own text where the vendor string is literal evidence for the offset cited per variant"
(`usb/error.rs:3-4`). SPECIFIED.

Only the C modules carry real integers (§6).

---

## 1. Backend wire codes — `goggles-backend` (`src/error.rs`)

28 variants, one `#[serde(rename)]` each (`src/error.rs:6-61`). Set equality with
`goggles-backend/CONTRACT.md` §Stable failure codes is exact: 28 renames, 28 table rows, empty set
difference both ways (`diff <(grep -o 'rename = "E_[A-Z_]*"' src/error.rs | …) <(grep -o '^| \`E_[A-Z_]*\`' CONTRACT.md | …)` → no output). SPECIFIED.

"Behaviour" is what a caller must do next, read off the gate/transaction code at the cited site.

| Code | Num | Exact `msg` at the raise site (verbatim) | Produced at | Correct caller behaviour |
| --- | --- | --- | --- | --- |
| `E_UNKNOWN_CMD` | — | `Unknown command` | `src/protocol.rs:93` | Do not retry. The command set is closed (`src/protocol.rs:77-92`); fix `cmd`. |
| `E_BAD_REQUEST` | — | `Invalid request` | `src/protocol.rs:71`, raised `:72`, `:76`, `:99`, `:101`, `:108`, `:111`, `:112`, `:113`, `:116` | Resend a corrected line. One code covers non-JSON, missing `cmd`, any null field, bad id/hash/path/range, and unknown/missing fields (`deny_unknown_fields`, `src/protocol.rs:12`). |
| `E_BAD_ENVELOPE` | — | `Could not serialize response` | `src/wire.rs:18` — emitted as **fixed bytes**, never through `ErrorCode` | Backend bug. The request got no reply and cannot get one. `ErrorCode::BadEnvelope` is declared (`src/error.rs:10-11`) and **never constructed**: `grep -rn BadEnvelope goggles-backend/src goggles-backend/tests` matches only the declaration; the one other hit, `tests/wire.rs:137`, is the literal string in an expected-envelope fixture. |
| `E_TOOLYA_MISSING` | — | `Toolya executable was not found` (`src/tool.rs:47`) | `src/tool.rs:238` (`io::ErrorKind::NotFound` on spawn) | Do not retry. Supply `--toolya <exe>` (`src/main.rs:19-25`) or place `toolya.exe` beside the backend (`src/main.rs:13-15`). |
| `E_TOOLYA_FAILED` | — | `Toolya exited unsuccessfully` (`src/tool.rs:50`, the `_` arm)<br>`Toolya returned an unrecognised structured response` (`:202`)<br>`Toolya returned invalid observation values` (`:236`)<br>`Toolya returned invalid log records` (`:476`)<br>`Loader generation is missing` (`:663`)<br>`Toolya returned invalid mod records` (`:883`) | `src/tool.rs:240`, `:264`; `src/dispatch.rs:201`, `:235`, `:475`, `:662`, `:882` | Non-zero exit or off-schema stdout. Nothing about the device is confirmed; re-observe before deciding. `raw` carries the verbatim output (`src/tool.rs:100`). |
| `E_TOOLYA_TIMEOUT` | — | `Toolya exceeded its deadline` (`src/tool.rs:48`) | `src/tool.rs:275`; also `src/tool.rs:398` (ReplayTool harness only) | The child tree was killed (`job.kill()`, `src/tool.rs:281`). A mutation may already have been applied — re-observe, never blind-retry. |
| `E_DEVICE_ABSENT` | — | `Device is absent` | `src/dispatch.rs:284` | Stop. Retry only after a `status` observation reports `device.present`. |
| `E_ADB_DISABLED` | — | `ADB is not reachable` | `src/dispatch.rs:290` | Run the confirmed `adb.enable` (`src/dispatch.rs:452-461`), then re-observe. |
| `E_NO_PRIVILEGE` | — | `Device session does not have root privilege` | `src/dispatch.rs:318` | Refuse the mutation; no retry fixes this. |
| `E_EXEC_PROBE_FAILED` | — | `Device execution probe failed` | `src/dispatch.rs:334` | Do not attempt a write path; the tree is not writable+executable. |
| `E_PLATFORM_MISSING` | — | `Platform is not installed` | `src/dispatch.rs:343` | Install the platform (`platform.install`) before mod/plugin work. |
| `E_BOOTCOUNT_PENDING` | — | `Bootcount is pending` | `src/dispatch.rs:246` (`pending()`), `:299` (`gate`) | Clear it with the confirmed `platform.recover` (`"recover"`, `src/dispatch.rs:428-433`). A reboot is not a remedy. |
| `E_CONFIRM_REQUIRED` | — | `Confirmation is required` (`src/dispatch.rs:894`)<br>`Safe mode must already be on when skipping safe mode entry` (`:561`) | `src/dispatch.rs:893`, `:560` | Resend with `confirm` set to the exact token. The second text is a confirmation refusal, not a safe-mode failure. |
| `E_CONFIRM_MISMATCH` | — | `Confirmation does not match` | `src/dispatch.rs:898` | Resend with the exact token; comparison is exact, case sensitive, untrimmed (`src/dispatch.rs:897`). |
| `E_SAFE_MODE_FAILED` | — | `Could not change safe mode` | `src/dispatch.rs:491`; also the rollback code at `:513` | Safe mode is **not** known to be off. Treat the device as possibly in safe mode; re-observe. |
| `E_PLUGIN_NOT_FOUND` | — | `Plugin validation failed` (as `error.code`)<br>reason text in §2 | `src/dispatch.rs:552` (wire); `src/probe.rs:129` (reason) | Fix the path; nothing was pushed. |
| `E_PLUGIN_NOT_ELF` | — | `Plugin validation failed` | `src/dispatch.rs:552`; reasons `src/probe.rs:132`, `:135`, `:149`, `:171` | Rebuild with the natartos toolchain; nothing was pushed. |
| `E_PLUGIN_WRONG_ARCH` | — | `Plugin validation failed` | `src/dispatch.rs:552`; reasons `src/probe.rs:142-145`, `:157`, `:181` | Rebuild as ELF64 LE AArch64 `ET_DYN` without `PT_INTERP` and without `DF_1_PIE`. |
| `E_PLUGIN_NO_ENTRY` | — | `Plugin validation failed` | `src/dispatch.rs:552`; reason `src/probe.rs:211-214` | Export a defined `natartos_mod_init` `STT_FUNC` (`src/probe.rs:203-205`). |
| `E_PLUGIN_DESCRIPTOR_INVALID` | — | `Plugin validation failed` | `src/dispatch.rs:552`; reasons `src/probe.rs:225`, `:241` | Fix or remove the `<stem>.json` sidecar. A *missing* descriptor is only a warning, not this code (`src/probe.rs:237-239`). |
| `E_PLUGIN_HASH_MISMATCH` | — | `Plugin validation failed` | `src/dispatch.rs:552`; reason `src/probe.rs:244` | Recompute SHA-256 of the file (`src/probe.rs:106-108`) and resend. |
| `E_PLUGIN_INSTALL_FAILED` | — | `Could not push plugin files` | `src/dispatch.rs:592` | The push failed mid-transaction; `error.steps` and `error.rollback` are present. Do not assume the mod exists. |
| `E_PLUGIN_NOT_LOADED` | — | `Loader did not confirm the requested load` | `src/dispatch.rs:709` (health deadline expired, `:676-712`) | Confirm by observation: generation match, safe mode off, installed, bootcount clear, mod listed (`:690-697`). A blocking mod init produces exactly this (§STARTUP-MAP §4). |
| `E_STATE_UNKNOWN` | — | `Required device state is unknown` (`:277`)<br>`Bootcount state is unknown` (`:307`)<br>`Effective uid is unknown` (`:326`) | `src/dispatch.rs:276`, `:306`, `:325` | Re-observe. Distinct from a negative observation: a nullable field returned `null`. |
| `E_MOD_NOT_FOUND` | — | `Requested mod is not installed` | `src/dispatch.rs:405` | List mods (`mods.list`) and use an id from that reply. |
| `E_PLATFORM_PACKAGE_INVALID` | — | `Offline platform package is invalid` | `src/package.rs:113-116` (`bad()`), raised `:118`, `:119`, `:121`, `:123`, `:124`, `:134`, `:136`, `:158`, `:160`, `:162`, `:164`, `:166`, `:173`, `:175`, `:183`, `:185`, `:189`, `:198`, `:213`, `:221`, `:223` | Fix the on-disk package. `platform.install` never downloads (CONTRACT §2), so there is no fallback. |
| `E_SNAPSHOT_FAILED` | — | `Could not publish snapshot` (`:716`, `:761`)<br>`Could not capture snapshot` (`:740`)<br>`Snapshot file is missing` (`:746`)<br>`Snapshot is not a PNG image` (`:753`) | `src/dispatch.rs:716`, `:739`, `:745`, `:752`, `:760` | Nothing was published. The destination must not already exist and must end `.png` (`:719-726`). |
| `E_PREFLIGHT_REFUSED` | — | `Preflight refused the install: row <N> '<check>' is FAIL\|UNKNOWN` (optional ` (<k> more refusing rows in error.preflight)`); `'preflight contract' is UNKNOWN` when no row verdict exists | `src/dispatch.rs` `Backend::preflight`; graded by `dispatch::preflight::verdict` | Nothing was written (raised before backup and `safe on`). Read `error.preflight.refused`: act on each row's `observed` (attach/re-root the headset, free space, close the flight log by reboot, repair a half-installed tree), then retry. A `row:null` refusal means the gate itself did not run or drifted: restore `tools\preflight.ps1`, or update `preflight::ROWS` on purpose after a script change. Never retry around it. Added 2026-12-07; absent from `goggles-backend/CONTRACT.md`, as `E_FIRMWARE_MISMATCH` already is. |
| `E_INTERNAL` | — | `Backend operation failed` (`src/error.rs:121`)<br>`Toolya process supervision failed` (`src/tool.rs:49`)<br>`Protocol stream failed` (`src/wire.rs:81`) | `src/error.rs:117-124` (`internal()`, `#[track_caller]`); `src/state.rs:30-32` (concurrent mutation); `src/tool.rs:101`, `:201`, `:228`, `:252`, `:269`, `:289`, `:355`; `src/wire.rs:58`, `:79-83`; panic via `protect` (`src/dispatch.rs:39-52`) | Backend bug or refused concurrent mutation. `raw` is prefixed with the caller location (`src/error.rs:122`) and, inside a transaction, with the step output (`src/dispatch.rs:531-532`). Report it; do not retry a mutation. |

`protect` wraps every handler in `catch_unwind` (`src/dispatch.rs:39-52`), so a panic surfaces as
`E_INTERNAL`, never as a dropped connection. SPECIFIED.

The backend's own process exit is not an error code: `main` prints
`"{diagnostic.msg}: {diagnostic.raw}"` to stderr and returns `ExitCode::FAILURE` (`src/main.rs:44-47`).

---

## 2. Probe reason strings — same six codes, different text

`plugin.validate` **always** succeeds, so these six codes never arrive as `error.code` there; they
arrive as `reason_code` with `reason` in the reply (`src/probe.rs:48-54`, produced by the `fail!`
macro at `src/probe.rs:116-126`). Through `plugin.install` the code arrives as `error.code` and
`msg` is overwritten to `Plugin validation failed` (`src/dispatch.rs:551-553`).

| Code | `reason` (verbatim) | At |
| --- | --- | --- |
| `E_PLUGIN_NOT_FOUND` | `Plugin is missing or unreadable` | `src/probe.rs:129` |
| `E_PLUGIN_NOT_ELF` | `File is not an ELF object`<br>`ELF header is incomplete`<br>`ELF tables are malformed`<br>`ELF dynamic table is malformed` | `:132`, `:135`, `:149`, `:171` |
| `E_PLUGIN_WRONG_ARCH` | `ELF must be 64-bit little-endian AArch64 ET_DYN`<br>`ELF has a PT_INTERP program header`<br>`ELF has the DF_1_PIE dynamic flag` | `:144`, `:157`, `:181` |
| `E_PLUGIN_NO_ENTRY` | `Dynamic symbols lack a defined natartos_mod_init function` | `:213` |
| `E_PLUGIN_DESCRIPTOR_INVALID` | `Plugin descriptor is invalid`<br>`Plugin descriptor is unreadable` | `:225`, `:241` |
| `E_PLUGIN_HASH_MISMATCH` | `Plugin SHA-256 does not match` | `:244` |

Warnings (never codes): `no exported health signal` (`:219`), `no descriptor` (`:238`),
`descriptor id '…' differs from filename stem '…'` (`:228-232`). SPECIFIED.

---

## 3. UI-synthesised codes — `goggles-ui`

Declared in one place: `ui/src/backend/protocol.rs:159-165`. No numeric value. These are the only
codes the backend never emits, and `CONTRACT.md` has no row for any of them (28-row table, verified).

| Code | Const | Exact `msg` | Produced at | Correct caller behaviour |
| --- | --- | --- | --- | --- |
| `E_TIMEOUT` | `:160` | `No response to {cmd} after {deadline}` | `ui/src/backend/mod.rs:413` | The UI watchdog fired; the backend may still answer. Do not resend a mutation on this alone. |
| `E_BACKEND_EXITED` | `:161` | `Could not write {cmd} to the backend` (`:363`)<br>`{cmd} abandoned: backend was restarted before it replied` (`:380-383`)<br>`Backend exited with code {code} during {cmd}` (`:403`) | `ui/src/backend/mod.rs:362`, `:379`, `:402` | Reconnect. `set_health(Health::Exited)` is set at `:367` and `:407`. |
| `E_BAD_ENVELOPE` | `:162` | `The backend wrote a line while no request was in flight` (`:280`)<br>`Response to {cmd} is not JSON ({e})` (`:302`)<br>`Malformed envelope: {reason}` (`:321`) | `ui/src/backend/protocol.rs:279`, `:301`, `:320`; `ui/src/app.rs:392` | Parse failure. `error_code` is set and the raw line is preserved (`protocol.rs:315`). Not the backend's `E_BAD_ENVELOPE` (§1) — same spelling, different producer. |
| `E_BACKEND_NOT_RUNNING` | `:163` | `Not sent: {why}` (`:329`)<br>`Not sent: no transport` (`:348`) | `ui/src/backend/mod.rs:328`, `:347` | Nothing reached stdin (`raw` says so, `:330`). Start the backend, then resend. |
| `E_BLOCKED` | `:164` | the gate reason, verbatim (`:234`)<br>`Waiting for {b}` (`:242`) | `ui/src/app.rs:233`, `:241` | A precondition failed before dispatch; `raw` is `refused before dispatch: {request line}` (`:235`). |

### 3.1 Test-only strings — not on the wire

| String | Site | Note |
| --- | --- | --- |
| `E_UNKNOWN_CMD` | `ui/src/backend/fake.rs:101` | the fake transport's answer to an unmatched `cmd` |
| `E_NO_DEVICE` | `ui/src/backend/protocol.rs:469`, `:476`, `:482` | fixture line and its assertions |
| `E_X` | `ui/src/backend/protocol.rs:494` | fixture line only |
| `E_PUSH`, `E_ROLLBACK_OK`, `E_NO_DESCRIPTOR` | `ui/src/control_state.rs:322`, `:329`, `:489` | fabricated fixtures |
| `E_STUB_UNSUPPORTED` | `goggles-ui/examples/stub_backend.rs:59` | example binary only |

No file in `goggles-ui/src` compares a code string to decide behaviour: the only occurrences of a
literal `E_…` outside tests are the five `const`s at `protocol.rs:160-164` and the fake's fixture at
`fake.rs:101`. Display is unconditional — `ui/src/ui/panels/activity.rs:234` (code) and `:322`
(msg), `drawer.rs:221`, `controls.rs:51-52`, `setup.rs:52-53`. SPECIFIED.

---

## 4. `g3-usb::Error` — 23 variants, `Display` at `usb/error.rs:120-182`

Production sites exclude each file's `#[cfg(test)]` module (`bulk.rs:72`, `descriptor.rs:206`,
`target.rs:130`, `transport.rs:272`).

| Variant | Num | Exact `Display` text | Produced in production at | Correct caller behaviour |
| --- | --- | --- | --- | --- |
| `Unsupported { what }` | — | `unsupported: {what}` | `usb/transport.rs:136`, `:140`, `:144`, `:148`, `:158` — all `NO_BACKEND` (`:132`) | Terminal for the operation. There is no USB binding in this build; no transfer occurred. |
| `EnumerationFailed` | — | `USB enumeration failed` | **none** — no construction site anywhere in `g3ctl` | UNKNOWN reachability (§10.1). |
| `TargetNotFound` | — | `DJI physical USB parent was not found` | `g3-cli/src/main.rs:438` only | Nothing to talk to; `devices()` maps an empty enumeration to this. No retry inside the crate. |
| `WrongVendorProduct { vendor, product }` | — | `DJI physical USB parent mismatch (VID 0x{vendor:04x} PID 0x{product:04x})` | `usb/target.rs:71` | Wrong device. Raised before any serial or descriptor read (`usb/error.rs:29-30`); reject and do not fall back. |
| `TargetAmbiguous { function_count }` | — | `multiple DUSS USB functions are ambiguous ({function_count} candidates)` | `usb/descriptor.rs:192` | More than one contract-matching function; refuse rather than pick. |
| `TargetIdentityMissing` | — | `DUSS function identity string could not be read` | `usb/target.rs:97`; `usb/descriptor.rs:197` | No identity string; do not admit. |
| `TargetIdentityMismatch` | — | `no DUSS function returned a valid matched ZV902 stock identity` | `usb/descriptor.rs:89`, `:199`; `usb/target.rs:100` | Wrong stock identity; refuse. |
| `FunctionNotFound` | — | `approved DUSS USB function was not found` | `usb/descriptor.rs:189` | No approved function in the enumeration. |
| `FunctionCountExceeded { count }` | — | `DUSS function count exceeds supported bounds ({count})` | `usb/descriptor.rs:181` | Host-side bound, not a device message. Refuse the descriptor set. |
| `EndpointPairInvalid { interface_number }` | — | `DUSS USB requires one bulk input and one bulk output (interface {interface_number})` | `usb/descriptor.rs:160` | Refuse the interface; no bulk pair exists. |
| `EndpointDirectionAmbiguous { interface_number }` | — | `DUSS USB endpoint direction is ambiguous (interface {interface_number})` | `usb/descriptor.rs:168` | Refuse; direction cannot be resolved. |
| `DescriptorIncomplete` | — | `DUSS function descriptor is incomplete` | `usb/descriptor.rs:85` | Refuse the function. |
| `InterfaceNumberOutOfRange { interface_number }` | — | `unsupported managed USB interface {interface_number}` | **none** | UNKNOWN reachability (§10.1). |
| `ConfigurationUnavailable` | — | `USB configuration descriptors are unavailable or out of bounds` | **none** | UNKNOWN reachability (§10.1). |
| `BulkPayloadTooLarge { len, max }` | — | `bulk payload exceeds maximum ({len} > {max})` | `usb/bulk.rs:47` | Nothing was sent. `max` is `MAX_BULK_FRAME` = 16 KiB, provisional (`usb/target.rs:50`, FILL `:47-49`). |
| `BulkResponseTooShort { len, min }` | — | `short bulk frame ({len} < {min})` | `usb/bulk.rs:67` | Nothing was accepted; discard the frame. |
| `BulkResponseTooLong { len, max }` | — | `bulk frame length mismatch ({len} > {max})` | `usb/bulk.rs:61`; `usb/transport.rs:226` | Discard; the claimed length exceeds the caller's buffer (`usb/error.rs:89-92`). |
| `BulkStatusRejected { status }` | — | `device returned bulk status 0x{status:02x}` | `usb/bulk.rs:31` | The exchange is **not** performed. Only `0x00` is modelled; every other byte fails closed (`usb/bulk.rs:16-33`, FILL `:13-15`). |
| `EmptyRequest` | — | `bulk request is empty` | `usb/bulk.rs:44` | The transport never sends a zero-length frame (`usb/error.rs:99`); caller bug. |
| `Timeout { timeout_ms }` | — | `g3 bulk response timed out after {timeout_ms} ms` | **none** | UNKNOWN reachability (§10.1). |
| `InvalidTimeout { timeout_ms }` | — | `invalid bulk exchange timeout {timeout_ms} ms` | `usb/transport.rs:267` | Reject the timeout before any transfer; bounds are 50..=5000 ms (`usb/target.rs:54-57`). |
| `Disconnected` | — | `USB disconnected during the transfer` | **none in production** — only a test fixture (`usb/transport.rs:745`, inside the test module starting `:272`) | UNKNOWN reachability (§10.1). |
| `TrailingBytes { extra }` | — | `{extra} trailing bytes after a complete frame` | **none** | UNKNOWN reachability (§10.1). `g3-duml` has an identically-named but *distinct* variant (§5). |

The enum header states the contract every caller must obey: "Nothing here retries and nothing here
writes: a caller that receives an error must treat the transfer as not-performed"
(`usb/error.rs:5-6`). SPECIFIED.

---

## 5. Sibling enums, counted but not tabulated here

Outside the stated scope; listed so the counts are not mistaken for gaps. Measured, not read in full
for Display text at every raise site.

| Enum | File | Variants | Has numeric value |
| --- | --- | --- | --- |
| `g3_dcs::Error` | `g3ctl/crates/g3-dcs/src/error.rs:15-137` | 22 | no |
| `g3_duml::Error` | `g3ctl/crates/g3-duml/src/error.rs:11-75` | 12 | no |
| `g3_duml::capture::Plb1Error` | `g3ctl/crates/g3-duml/src/capture.rs:21-37` | 4 | no |

Counts SPECIFIED (`awk '/^pub enum Error/,/^}/' <file> | grep -cE '^    [A-Z]'`). `Plb1Error`'s four
strings duplicate the vendor bulk wording: `short bulk frame`, `unsupported bulk frame`,
`bulk payload exceeds maximum`, `bulk frame length mismatch` (`capture.rs:31-34`).

---

## 6. C modules — the only codes with numeric values

Header is the contract; every negative return means nothing was written.

### 6.1 `NT_*` — font atlas (`font/atlas.h:36-49`, defined; produced in `font/atlas.c`)

`font/atlas.c` and `font/atlas.h` were rewritten on disk at 23:27 during this audit; the citations
below are against `atlas.c` md5 `399f8a11b562d6a88fe97852c3ed856b` and `atlas.h` md5
`d6940df025851b9754db43186f6b2e34`.

| Code | Value | Meaning (header comment) | Produced at | Correct caller behaviour |
| --- | --- | --- | --- | --- |
| `NT_OK` | `0` | success | `atlas.c:35`, `:68`, `:99` | draw/succeed |
| `NT_E_NULL` | `-1` | required pointer is NULL | `atlas.c:43`, `:95`, `:124`, `:162`; `font/font_mod.c:36` | caller bug; `*out` untouched (`atlas.h:61-62`) |
| `NT_E_SHORT` | `-2` | buffer shorter than the 16-byte header | `atlas.c:44` | supply a full header |
| `NT_E_MAGIC` | `-3` | magic is not `NTA1` | `atlas.c:45` | not an atlas |
| `NT_E_WIDTH` | `-4` | `width == 0` | `atlas.c:54` | reject the file |
| `NT_E_HEIGHT` | `-5` | `height == 0` | `atlas.c:55` | reject the file |
| `NT_E_CELL` | `-6` | `cell_w == 0` or `cell_h == 0` | `atlas.c:25` (via `grid_layout`, reached from `:56` and `:96`) | reject the file |
| `NT_E_COUNT` | `-7` | `count == 0` | `atlas.c:26` | reject the file |
| `NT_E_SPAN` | `-8` | `cell_w > width`, or `ceil(count / (width / cell_w)) * cell_h > height` | `atlas.c:28`, `:31` | reject the file |
| `NT_E_CELL_H` | `-9` | `cell_h > height` | `atlas.c:27` | reject the file |
| `NT_E_LENGTH` | `-10` | `len != 16 + height * width` | `atlas.c:58` | reject the file |
| `NT_E_SCALE` | `-11` | `scale < 1` | `atlas.c:125` | raise the scale |
| `NT_E_RANGE` | `-12` | advance or total width would overflow `int` | `atlas.c:126`, `:130` | shrink the scale or the string |
| `NT_E_ATLAS` | `-13` | hand-built atlas with `stride < width` | `atlas.c:98` only | unreachable from `nt_atlas_parse`, which sets `stride = w` (`:66`) |

`grid_layout` (`atlas.c:19-36`) is shared by `atlas.c:56` and `atlas.c:96`, so a parsed
and a hand-built atlas get identical layout rules. SPECIFIED.

### 6.2 `NT_PIP_*` — compositor (`pip/compositor.h:21-29`, produced in `pip/compositor.c`)

`compositor.c` md5 `b6e9e19f5f2643b97c6cbc61d133205f`, `compositor.h` md5
`370da024a7db8210cc4c2fef6a3fe6b6`.

| Code | Value | Meaning (header comment) | Produced at | Correct caller behaviour |
| --- | --- | --- | --- | --- |
| `NT_PIP_OK` | `0` | placed | `compositor.c:108`, `:126` | — |
| `NT_PIP_E_NULL` | `-1` | `dst`, `src`, `p` or a pixel pointer is NULL | `compositor.c:78` | caller bug; nothing written |
| `NT_PIP_E_DST_EMPTY` | `-2` | `dst->w == 0` or `dst->h == 0` | `compositor.c:79` | fix the canvas |
| `NT_PIP_E_SRC_EMPTY` | `-3` | `src->w == 0` or `src->h == 0` | `compositor.c:80` | fix the source |
| `NT_PIP_E_SIZE` | `-4` | `p->w == 0` or `p->h == 0` | `compositor.c:81` | fix the inset |
| `NT_PIP_E_OVERFLOW` | `-5` | `p->x + p->w` or `p->y + p->h` does not fit an `int` | `compositor.c:89` | move/shrink the inset |
| `NT_PIP_E_OFFCANVAS` | `-6` | inset lies entirely outside `dst` | `compositor.c:90-91` | skip the frame; nothing written |
| `NT_PIP_E_OPACITY` | `-7` | `p->opacity > 255` | `compositor.c:82` | clamp at the caller |
| `NT_PIP_E_MODE` | `-8` | `p->mode` is not a known `nt_scale` | `compositor.c:83` | pass `NT_SCALE_NEAREST` or `NT_SCALE_BILINEAR` |

All validation precedes the first write (`compositor.c:77`, header `:20`). `p->opacity == 0` is a
success with nothing written (`compositor.c:108`), not a code.

### 6.3 `NTW_*` — NTF1 stream parser (`stream/wire.h:17-24`, produced in `stream/wire.c`)

`wire.c` md5 `088b2873467ff6b4810f8752ee691389`, `wire.h` md5
`cd0e31b101e29935eaa30e8000692649`.

| Code | Value | Meaning (header comment) | Produced at | Correct caller behaviour |
| --- | --- | --- | --- | --- |
| `NTW_E_ARG` | `-1` | null pointer, `cap < NTW_MIN_CAP`, `len > NTW_MAX_PUSH`, bad state | `wire.c:136`, `:148` | **The only code returned before anything is consumed** (`wire.h:48`). Fix the call. |
| `NTW_E_MAGIC` | `-2` | bytes that are not the start of an NTF1 record | `wire.c:85` (via `note()`) | Resync already happened (`resync`, `:50-67`); keep pushing. |
| `NTW_E_ZERO` | `-3` | `w == 0 \|\| h == 0` | `wire.c:37` | record dropped; parsing continues. |
| `NTW_E_DIM` | `-4` | `w > max_w \|\| h > max_h` | `wire.c:39` | record dropped; parsing continues. |
| `NTW_E_STRIDE` | `-5` | `stride < w * 4` | `wire.c:41` | record dropped; parsing continues. |
| `NTW_E_LEN` | `-6` | `payload_len != stride * h` | `wire.c:43` | record dropped; parsing continues. |
| `NTW_E_CAP` | `-7` | `payload_len` does not fit the buffer | `wire.c:45` | grow the caller's buffer; record dropped. |
| `NTW_E_SINK` | `-8` | the sink returned non-zero for a delivered record | `wire.c:112` | the record **was** delivered; the sink's failure is reported, not retried. |

Contract: `ntw_push` returns `len` when nothing was refused, else the first code of the call, and
"processing still continues past a refusal, so later valid records in the same chunk are delivered"
(`wire.h:43-48`; `wire.c:156`). SPECIFIED — the first code is latched by `note()` (`wire.c:26-30`).

### 6.4 Module-local code

| Code | Value | Meaning | Produced at | Correct caller behaviour |
| --- | --- | --- | --- | --- |
| `FONT_MOD_E_TOO_BIG` | `-20` | atlas larger than `FONT_MOD_ATLAS_MAX` (64 KiB) | `font/font_mod.c:37` (`#define` `:11`) | shrink the atlas; the canvas is filled black by `font_mod_fail()` (`:22-26`) |

`font_mod_init` returns the atlas module's `NT_E_*` codes unchanged for every other failure
(`font/font_mod.c:36`, `:41`), so the two numbering schemes share one return value. SPECIFIED.
`font/font_mod.c` md5 `4042f615cdd14eb9aa06fb2f015df4a2`.

---

## 7. Corrections to the previous revision

It graded none of its claims, gave no numeric-value column, and cited line numbers that do not
contain the cited code.

| Previous claim | Reality | Grade |
| --- | --- | --- |
| 24 of 28 backend rows cite a wrong line | `E_UNKNOWN_CMD` `protocol.rs:86`→`:93`; `E_BAD_REQUEST` `:64`→`:71`; `E_TOOLYA_MISSING` `tool.rs:47`→`:238` (47 is the msg table); `E_TOOLYA_FAILED` `dispatch.rs:193`→`:201`; `E_DEVICE_ABSENT` `:276`→`:284`; `E_ADB_DISABLED` `:282`→`:290`; `E_NO_PRIVILEGE` `:310`→`:318`; `E_EXEC_PROBE_FAILED` `:326`→`:334`; `E_PLATFORM_MISSING` `:335`→`:343`; `E_BOOTCOUNT_PENDING` `:238/:291`→`:246/:299`; `E_CONFIRM_REQUIRED` `:552/:885`→`:560/:893`; `E_CONFIRM_MISMATCH` `:890`→`:898`; `E_SAFE_MODE_FAILED` `:483/:505`→`:491/:513`; `E_PLUGIN_NOT_FOUND` `probe.rs:126`→`:129`; `E_PLUGIN_NOT_ELF` `:129/:132/:146`→`:132/:135/:149/:171`; `E_PLUGIN_WRONG_ARCH` `:140`→`:142-145/:157/:181`; `E_PLUGIN_NO_ENTRY` `:176`→`:211-214`; `E_PLUGIN_DESCRIPTOR_INVALID` `:189/:205`→`:225/:241`; `E_PLUGIN_HASH_MISMATCH` `:208`→`:244`; `E_PLUGIN_INSTALL_FAILED` `:584`→`:592`; `E_PLUGIN_NOT_LOADED` `:701`→`:709`; `E_STATE_UNKNOWN` `:268/:298/:317`→`:276/:306/:325`; `E_MOD_NOT_FOUND` `:397`→`:405`; `E_SNAPSHOT_FAILED` `:708`–`:752`→`:716/:739/:745/:752/:760` (708 is the `E_PLUGIN_NOT_LOADED` raise) | SPECIFIED |
| 3 backend rows cite a correct line | `E_BAD_ENVELOPE` `wire.rs:18`, `E_TOOLYA_TIMEOUT` `tool.rs:275`, `E_INTERNAL` `error.rs:120` — correct; the last two were incomplete and are expanded in §1 | SPECIFIED |
| `E_PLATFORM_PACKAGE_INVALID` "(`package.rs:113`)" | correct as the definition site inside `bad()`; the 21 raise sites were unlisted | SPECIFIED |
| `msg` implied to be a fixed per-code string | every code can carry several texts; a per-raise-site text column is required (§1, §2) | SPECIFIED |
| `E_PLUGIN_*` described only as wire codes | they are primarily `reason_code`/`reason` in a **successful** `plugin.validate` reply (§2) | SPECIFIED |
| "UI display … `activity.rs:232` and `:319`, `drawer.rs:218`, `controls.rs:47`, `setup.rs:52`" | `ui/panels/activity.rs:234` and `:322`, `ui/panels/drawer.rs:221`, `ui/panels/controls.rs:51`, `:52`, `ui/panels/setup.rs:52`, `:53`; the last three were also missing their `panels/` directory | SPECIFIED |
| `E_BACKEND_EXITED` / `E_BACKEND_NOT_RUNNING` cited once each | 3 and 2 production sites respectively (`mod.rs:362/379/402`, `:328/347`) | SPECIFIED |
| "Test-only strings … `E_NO_DEVICE`, `E_STUB_UNSUPPORTED`" | also `E_X`, `E_PUSH`, `E_ROLLBACK_OK`, `E_NO_DESCRIPTOR` (§3.1) | SPECIFIED |
| "The only string comparison in UI source is a fabricated `E_UNKNOWN_CMD`" | it is not a comparison; it is a literal passed to `err()` at `fake.rs:101`. The conclusion (no code-string branching) holds | SPECIFIED |
| "the backend's 28 codes … parity is exact" | correct; `CONTRACT.md` has 28 rows and the set difference is empty both ways | SPECIFIED |
| Doc listed no `g3-usb`, no `g3-dcs`/`g3-duml`, no C-module codes | 23 + 22 + 12 (+4 `Plb1Error`) + 30 C codes were absent | SPECIFIED |

Nothing in the previous revision was invented: every code it named exists. What it lacked was
numeric values (none exist for Rust), per-site `msg` text, probe `reason` text, correct lines, and
the three other code families.

---

## 8. Unmeasured against a real device — the `// FILL` sites

`grep -rn "FILL" goggles-backend/src goggles-backend/CONTRACT.md goggles-backend/README.md
C:/src/c-modules` returns **no output**: no backend code and no C code carries a
FILL marker, so no row of §1 or §6 is FILL-flagged and their device behaviour is UNKNOWN rather than
marked. Every FILL marker in the tree lives in `g3ctl` (SPECIFIED).

| Code | Module | FILL site | What is unmeasured |
| --- | --- | --- | --- |
| `BulkPayloadTooLarge` | g3-usb | `usb/target.rs:47-49` | `MAX_BULK_FRAME` = 16 KiB is provisional; "the vendor's exact ceiling is not recoverable from strings" |
| `BulkStatusRejected` | g3-usb | `usb/bulk.rs:13-15`, `:124-125` | only `0x00` is modelled; "which byte carries the status and which non-zero values exist" is unrecorded |
| `Unsupported` | g3-usb | `usb/transport.rs:122-128` | no USB backend is compiled; the replacement primitives are named but not captured |
| `Unsupported` | g3-dcs | `g3-dcs/src/opcode.rs:111-116`; `g3-cli/src/main.rs:569-574`, `:601-605` | every `push`/`pull` refuses with this code; no stock upload was ever captured |
| `ArchiveTooLarge` | g3-dcs | `g3-dcs/src/fragment.rs:16-18` | `MAX_ARCHIVE_SIZE` = 64 MiB provisional |
| `InvalidFragmentSize` | g3-dcs | `fragment.rs:25-29` | `MAX_FRAGMENT_LEN` = 1024 provisional — vendor refuses "negotiated unsafe file-transfer parameters" (`0x002563c3`) |
| `FragmentCountExceeded` | g3-dcs | `fragment.rs:33-34` | `MAX_FRAGMENT_COUNT` = 2048; the count a device accepts in a `vbx` reply was never read |
| `LostListInvalid` | g3-dcs | `fragment.rs:38-39`, `:227-230` | `MAX_LOST_RANGES` = 64; the lost-list ACK encoding is deliberately unimplemented |
| `RetransmitLimitExceeded` | g3-dcs | `fragment.rs:43-46` | `MAX_RETRANSMIT_PER_FRAGMENT` = 4; "the count it uses is not in the binary" |
| `StagingNameRejected` | g3-dcs | `g3-dcs/src/staging.rs:32-34` | `MAX_BASENAME_LEN` = 64 provisional |
| `PathTooLong` | g3-dcs | `staging.rs:38-40` | `MAX_PATH_LEN` = 255 provisional; the byte bound behind `DCS path exceeds wire bound.` is unmeasured |
| `Md5Mismatch` | g3-dcs | `g3-dcs/src/md5.rs:12-15` | whether the digest covers the whole file with no prefix or name |
| `Crc8Mismatch` | g3-duml | `g3-duml/src/spec.rs:100-102` | seed `0x77` and the CRC-8 span; no frame has been captured |
| `Crc16Mismatch` | g3-duml | `spec.rs:106-108` | seed `0x3692` and the CRC-16 span |
| `InvalidRole` | g3-duml | `spec.rs:112-114` | `CMD_TYPE_RESPONSE_BIT` = `0x80` taken from public material, not this binary |
| `EncryptedPayloadUnsupported` | g3-duml | `spec.rs:118-119` | `ENC_ENCRYPTED_BIT` = `0x80`, "same status as `CMD_TYPE_RESPONSE_BIT`" |

---

## 9. Source drift recorded, not corrected

| Site | Observation | Grade |
| --- | --- | --- |
| `font/atlas.c`, `font/atlas.h` | Rewritten at 23:27 on the day of this audit, mid-task: `wc -l` went 192→196 and 69→74. The change made the grid rule explicit (cells_per_row = `width / cell_w`, `rows = ceil(count / cells_per_row)`, `atlas.h:12-17`) and added the `per_row` derivation at `atlas.c:166`. Every line number in §6.1 is against the md5s pinned there; any earlier revision of this document or of `atlas.c` will not match. | SPECIFIED |
| `docs/FORMATS.md`, `README.md` under `c-modules` | Neither names any `NT_E_*`, `NT_PIP_E_*` or `NTW_E_*`; the headers are the only reference for all 30 C codes. | SPECIFIED |
| `font/atlas.h:30-31` | Names six codes as "part of the contract" (`NT_E_SHORT`, `NT_E_CELL_H`, `NT_E_NULL`, `NT_E_SCALE`, `NT_E_RANGE`, `NT_E_ATLAS`) but defines thirteen. The other seven are documented only by their own `#define` comments. | SPECIFIED |

---

## 10. UNKNOWN, each with the one thing that settles it

| # | Question | Settling observation |
| --- | --- | --- |
| 10.1 | Are the 6 never-constructed `g3-usb` variants (`EnumerationFailed`, `InterfaceNumberOutOfRange`, `ConfigurationUnavailable`, `Timeout`, `Disconnected`, `TrailingBytes`) intended to be reachable? | `git -C "reference/transport-baseline" log -S 'EnumerationFailed' --oneline -- crates/g3-usb/src` |
| 10.2 | Do `E_DEVICE_ABSENT`, `E_ADB_DISABLED`, `E_NO_PRIVILEGE`, `E_EXEC_PROBE_FAILED`, `E_STATE_UNKNOWN` fire as described on real hardware? | `echo '{"cmd":"mods.set","id":"x","enabled":true}' \| gogglesctl-backend --toolya toolya.exe` with ADB off, then with a non-rooted shell, and diff the `error.code` |
| 10.3 | Is `ErrorCode::BadEnvelope` ever meant to be constructed? | `rg -n 'BadEnvelope' goggles-backend` — today: the declaration and one test fixture |
| 10.4 | Does a blocking mod init really yield `E_PLUGIN_NOT_LOADED` at 60 s? | A mod sleeping 40 s in `natartos_mod_init`, then `od -An -tu4 /data/.natartos_bootcount` before and after (per `docs/STARTUP-MAP.md` §6.6) |
| 10.5 | Which values the device returns in the bulk status byte (all non-zero values) | One `bulk.exchange` captured on a rooted Goggles 3 (`usb/bulk.rs:13-15`) |
