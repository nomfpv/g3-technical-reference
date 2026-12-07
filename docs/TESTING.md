# Testing

Paths are relative to the repository root.

## 1. Test inventory

| Crate | File | Tests | Establishes |
|---|---|---:|---|
| gogglesctl-backend | `reference/goggles-backend/src/backup.rs` | 35 | The transaction directory is shell-safe and confined; source and copy are hashed as a pair and a mismatch refuses before a record exists; the observed state must be complete and typed, and a truncated or non-`NATARTOS` manifest is refused; an unverified backup is refused and is never a restore source; `restore_steps` stops the launcher first and removes the flag last, removes a file that was absent before, and refuses a stale or unverified txid; `retention` keeps the newest three verified and never an unverified one; `intent` names every file the transaction writes; the shipped `restore.sh` keeps the same order; the watchdog `next_action` table — absent/torn counter, loader words, health window, one and two incomplete boots, safe mode already on, restore-only enforcement, prefix-per-action, pruning |
| gogglesctl-backend | `reference/goggles-backend/src/exec_probe.rs` | 8 | The probe is three-valued and removes its own script on success, on a failed write, on a broken transport, on an unrecognised reply, before it prints any verdict, and from a panic between the write and the verdict; only an interpreter status reports a refusal, and an empty reply needs no second command |
| gogglesctl-backend | `reference/goggles-backend/src/package.rs` | 12 | Manifest schema and version gates; the vendor prefix is pinned and `init_rc` refused; the loader path and `inject.sh` are required; reference ids, file names, modes, device paths and lowercase sha256 are validated; the bundled loader and launcher cannot be substituted; descriptor id must match reference id |
| gogglesctl-backend | `reference/goggles-backend/src/protocol.rs` | 4 | The firmware pin: a readable wrong build is a mismatch naming both values, either property may carry the pin, an unreadable property is `Unknown` and never a pass, and the pin is matched as a component rather than a substring |
| gogglesctl-backend | `reference/goggles-backend/tests/domain.rs` | 15 | Every `E_*` code in `CONTRACT.md` is reachable from a real decision path; `status` always succeeds, including toolya-missing/timeout/failed; plugin install step order and post-validation push copies; stale generation is not health and rollback reports `E_SAFE_MODE_FAILED`; platform install/uninstall, mods, logs tail, safe set, reboot, adb enable replay paths; confirmation is required and byte-exact; `--plan` validates but spawns nothing |
| gogglesctl-backend | `reference/goggles-backend/tests/exec_probe.rs` | 2 | The false/unknown split at the dispatch boundary: a refused probe and an unanswered probe are different failures, and recovery may run when the answer is unknown or refused |
| gogglesctl-backend | `reference/goggles-backend/tests/probe.rs` | 4 | Twelve ELF fixtures map to their exact reason code; `valid.so`/`release_mod_doom.so` are accepted and export `natartos_mod_init`; seven bad descriptors, hash match/mismatch, warning for missing health export; every byte-prefix of `valid.so` parses without panicking |
| gogglesctl-backend | `reference/goggles-backend/tests/process.rs` | 2 | The built binary answers in order while stdin stays open, exits on EOF with no unsolicited line, writes nothing to stderr containing `panicked`; on Windows the image subsystem is `IMAGE_SUBSYSTEM_WINDOWS_GUI` (2) |
| gogglesctl-backend | `reference/goggles-backend/tests/process_supervision.rs` | 3 | Timeout kills grandchildren and keeps both partial streams; normal exit also kills children holding the output pipes; killing the backend closes the job object and takes its tree with it (Windows only) |
| gogglesctl-backend | `reference/goggles-backend/tests/safe_guard.rs` | 5 | The safe flag is forced before the first reference write even when the caller skipped safe mode; platform install forces the guard before the install reference call; a transaction that dies mid-way leaves the guard set; a completed transaction clears it; the flag is what health reads to admit success |
| gogglesctl-backend | `reference/goggles-backend/tests/wire.rs` | 6 | Malformed, unknown and non-UTF-8 lines each get one reply and keep the stream in order; request type/range/hash/duplicate-field rejection and the accepted set; prose is never parsed into a structured observation; `raw` is verbatim, untruncated, single-line; a serializer panic still yields `E_BAD_ENVELOPE`; `Cargo.lock` contains no network-capable crate |
| gogglesctl-backend | `reference/goggles-backend/tests/common/mod.rs` | 0 | Shared harness: `ReplayTool` queueing, staged plugin dir, offline package builder, `no_calls` assertion |
| goggles-ui | `reference/goggles-ui/src/config.rs` | 21 | Defaults equal `Saved::default()`; JSON round-trip preserves every field; a partial object fills only the missing fields; unknown fields are accepted and ignored while a wrong type is an error; a JSON array is read as a positional document; the path ends in `goggles_ui_config.json` and falls back to the temp directory without `APPDATA`; save-then-load round-trips through the file and overwrites rather than appends; an unreadable document falls back and reports once, a directory at the path reports a notice, and a directory as the save target reports an error; mono size is clamped into its supported range and a number literal outside a field range is rejected; empty and spaced strings pass through unchanged |
| goggles-ui | `reference/goggles-ui/src/control_state.rs` | 29 | The typed confirmation gate: untouched until armed, exact match only, empty typed word rejected, an empty expected word is pre-armed, the word goes to the wire verbatim, only mutating requests arm it, cancelling discards it, a repaint keeps it only while open, and confirming leaves no gate behind; operation progress is membership not a prefix; success takes the reported steps and failure keeps the steps the backend got through; a result for another command leaves the operation alone; a second install overwrites the one in flight; a failed log tail turns following off; log count bounds reach the wire unchanged |
| goggles-ui | `reference/goggles-ui/src/domain/state.rs` | 10 | Each session row of the state table derives correctly; bootcount outranks no-platform/no-device but not backend-missing; a missing field claims nothing; primary action labels; `gate` refuses all six mutations off-`Ready` |
| goggles-ui | `reference/goggles-ui/src/backend/mod.rs` | 6 | Missing backend refuses without panicking; status round-trips through the pump and records in-flight-then-complete; against the stub child: missing binary, `no-device`, `garbage`, `exit-after-1` map to `Missing`, `Alive`, `E_BAD_ENVELOPE`, `Exited{3}` |
| goggles-ui | `reference/goggles-ui/src/backend/protocol.rs` | 6 | Request encodings match contract bytes; activity records keep `request_raw`/`stdout_raw`/`stderr_raw` verbatim; backend errors survive; seven malformed envelopes become `E_BAD_ENVELOPE`; deadlines per class; duration formatting |
| goggles-ui | `reference/goggles-ui/src/domain/status.rs` | 16 | Missing and mistyped status fields become `None` instead of defaults; `device.firmware` carries the verdict and both readings across the boundary, and every `FirmwarePin` verdict survives it |
| goggles-ui | `reference/goggles-ui/src/ui/panels/overview.rs` | 4 | The firmware tone follows the pin for all three verdicts; a match shows the expected build and no refusal; a mismatch or an unknown names the expected build in the refusal; an absent firmware object is unknown with a refusal, never a match |
| goggles-ui | `reference/goggles-ui/src/ui/panels/setup.rs` | 8 | The rank covers every state; step status at each rank; a step without a rank is pending; the six steps appear in displayed order with states matching the step they represent; a pending bootcount is off-path |
| goggles-ui | `reference/goggles-ui/src/ui/panels/top.rs` | 5 | The build cell is green only on a matching pin and cannot go green on the string alone; a mismatch never greens it even without a string; no status grades every cell unknown; the hover detail names the verdict and both properties |
| goggles-ui | `reference/goggles-ui/src/backend/fake.rs` | 0 | Replay transport used by the `backend/mod.rs` tests |
| goggles-ui | `reference/goggles-ui/examples/stub_backend.rs` | 0 | Standalone stub process driven by `STUB_MODE` from the `backend/mod.rs` tests |
| g3-dcs | `reference/transport-baseline/crates/g3-dcs/src/fragment.rs` | 5 | Plan splits and bounds the last fragment; empty/oversized/short-fragment/too-many-fragment inputs rejected; length change detected; lost-list ranges must stay inside the plan and the list is bounded |
| g3-dcs | `reference/transport-baseline/crates/g3-dcs/src/pull.rs` | 6 | In-order and out-of-order assembly verify the digest; wrong length rejected before any copy; duplicate fragment rejected; incomplete transfer has no digest; declared digest mismatch fails closed |
| g3-dcs | `reference/transport-baseline/crates/g3-dcs/src/push.rs` | 8 | Each fragment sent once then verified; wrong final digest fails closed; `finish` requires every ack; repeated and out-of-range acks rejected; lost-list resend is bounded by the retransmit limit; empty lost-list is not an ack; no-progress signalled only when nothing is in flight |
| g3-dcs | `reference/transport-baseline/crates/g3-dcs/src/md5.rs` | 4 | RFC 1321 vectors, 1 MB vector, incremental equals one-shot across nine chunk sizes, distinct digests across ten padding lengths |
| g3-dcs | `reference/transport-baseline/crates/g3-dcs/src/opcode.rs` | 6 | Every token round-trips, the nine vendor literals are confirmed, the token bytes stop after three, the table ends after the ninth token, unknown tokens fail closed, and `Vbx` has no guessed role |
| g3-dcs | `reference/transport-baseline/crates/g3-dcs/src/primitives.rs` | 3 | Names round-trip, concatenated length is the 188 bytes measured in `.rdata`, unknown name fails closed |
| g3-dcs | `reference/transport-baseline/crates/g3-dcs/src/staging.rs` | 3 | Conforming name maps to its remote path and `.g3part`; traversal, separators, NUL and case variants rejected; identifier normalisation and length bound |
| g3-dcs | `reference/transport-baseline/crates/g3-dcs/src/error.rs` | 2 | MD5 mismatch prints both digests; `Unsupported` names the gap |
| g3-duml | `reference/transport-baseline/crates/g3-duml/src/frame.rs` | 10 | Empty and maximum payload round-trip; over-ceiling payload, truncation, trailing bytes, bad magic, bad version, encrypted payload rejected; header-CRC and body-CRC corruption detected |
| g3-duml | `reference/transport-baseline/crates/g3-duml/src/capture.rs` | 9 | PLB1 fields and payload parse, and the PLB1 builder round-trips through the parser at the full payload, at one byte more and for an empty payload; PLB1 truncation, trailing bytes, bad version and excess payload rejected; DUML request/response parse; DUML truncation, >255 bytes, bad role and both checksums rejected |
| g3-duml | `reference/transport-baseline/crates/g3-duml/src/crc.rs` | 3 | CRC8 table prefix matches the DUML table; CRC8 is seed-only; CRC16 is deterministic and seed-sensitive |
| g3-duml | `reference/transport-baseline/crates/g3-duml/src/error.rs` | 2 | V1 length message matches the vendor string; `Unsupported` carries its reason |
| g3-duml | `reference/transport-baseline/crates/g3-duml/src/spec.rs` | 20 | V1 payload ceiling is 56 bytes, matching the field width; public V1 is built from the documented constants and seeds; the payload limit is derived from the header length and saturates below the minimum body; body bounds are ordered and the offsets fit inside the minimum length; the version mask covers the length shift; the response and encrypted bit predicates, the verified flags and the distinct role addresses are pinned; the PB1 magic and length field fit the header; the two dialects do not share a ceiling by accident, and the CRC seeds and magic byte are the documented values |
| g3-usb | `reference/transport-baseline/crates/g3-usb/src/transport.rs` | 29 | Bounded exchange returns the reply and releases the interface; empty/oversized/rejected-status replies clear the buffer; empty request rejected; timeout window enforced — pinned default, minimum and maximum accepted, one below/above rejected naming the value, zero and `u32::MAX` rejected rather than read as unbounded, and the ends of the window accepted; `Unavailable` reports unsupported; a rejected timeout refuses to open; the bound interface starts claimed and closed, marks open then released, and reports a failed open as released; short and minimum-length reads zero the tail and leave the head; request ids increment and wrap; a buffer at the frame maximum is accepted |
| g3-usb | `reference/transport-baseline/crates/g3-usb/src/descriptor.rs` | 21 | Only one approved DUSS function is selected; two approved, missing identity, wrong identity, none approved rejected; two endpoints in one direction, single bulk endpoint, a function with no bulk endpoints, more than one bulk pair, and oversized endpoint or function sets rejected; the largest supported endpoint set and the longest supported identity accepted; endpoint construction is infallible and round-trips with its bulk and direction bits; the contract requires all three triplets; a bulk-pair failure propagates from the selected function; an empty function list and the ambiguity count are reported |
| g3-usb | `reference/transport-baseline/crates/g3-usb/src/bulk.rs` | 19 | Empty/oversized request and short/overflowing read rejected; only the accepted status byte decodes and every other byte fails closed carrying the value the device returned; request length zero, one and the maximum accepted, one past the maximum reports both lengths, and `usize::MAX` does not overflow the check; response length zero, one and equal to the buffer accepted, one past the buffer too long, and the documented order is kept when both buffer and length are zero or over; a short read zeroes the tail and leaves the head, and a zero read zeroes the whole buffer |
| g3-usb | `reference/transport-baseline/crates/g3-usb/src/target.rs` | 22 | Target pins interface number and matches serial; the vendor/product constants are pinned, the correct pair accepted, a wrong vendor or product rejected naming the value that was read (both in hex when both are wrong), and the vendor gate runs before the serial gate; a function off the DUSS contract is rejected; the serial must be bounded graphic ASCII counted in bytes, with the length bound accepted at the bound and rejected one byte over and at construction; prefix matching is case-sensitive, an empty identity is identity-missing and not a mismatch, and an identity that merely contains the prefix is rejected |
| g3-usb | `reference/transport-baseline/crates/g3-usb/src/error.rs` | 2 | Unsupported text; vendor messages preserved verbatim |
| g3ctl (bin) | `reference/transport-baseline/crates/g3-cli/src/main.rs` | 15 | Argument parsing for devices/doctor/push/pull/exec; push with and without a remote name; unknown flags, bad timeouts, misplaced `--length`, missing pull length and a missing exec command rejected; `--length` accepted only where it is meaningful; remote paths bounded and rooted; staging names policed; dry-run push and pull succeed with no device; `doctor` reports gaps and runs the frame self-test; `plb1` parses every field and the payload, and its frame length is the payload plus the header, bad hex and an oversized payload are rejected, and a dry run and a real run both stay off the bus; hex output is lowercase and pairs cleanly |

## 2. Techniques

- Recording tool port: `ReplayTool` queue of expected argv plus canned output or typed failure, asserted empty at the end — `reference/goggles-backend/tests/common/mod.rs:36`, used by all of `tests/domain.rs`.
- Scripted side effect on a recorded call: the replay mutates the staged plugin file mid-push to prove the push carries the validated copy — `reference/goggles-backend/tests/domain.rs` (`plugin_transaction_pushes_validated_copies_*`).
- Contract-derived expectation: expected codes are scraped out of the `CONTRACT.md` table and compared with the set actually reached — `reference/goggles-backend/tests/domain.rs`.
- Synthetic fixtures: one ELF64 per rejection class, plus the unmodified upstream release reference — `reference/goggles-backend/tests/fixtures/`, driven by `tests/probe.rs`.
- Truncation sweep: every byte-prefix of a valid ELF is fed to the parser to prove it never panics — `reference/goggles-backend/tests/probe.rs`.
- Fake child process compiled at test time with `rustc`, forking a grandchild and publishing its pids to a file — `reference/goggles-backend/tests/process_supervision.rs:14`.
- Liveness assertion by handle: `OpenProcess`/`WaitForSingleObject` proves the descendant tree is gone — `reference/goggles-backend/tests/process_supervision.rs:43`.
- Real-binary pipe integration against `CARGO_BIN_EXE_*`, with PE header inspection of the shipped image — `reference/goggles-backend/tests/process.rs:20`.
- Dependency allowlist parsed from `Cargo.lock` plus a manifest scan for the `net` feature — `reference/goggles-backend/tests/wire.rs`.
- Injected `Serialize` failure to force the serialization-failure path — `reference/goggles-backend/tests/wire.rs` (`broken_envelope`).
- Memory-backed fake USB bus implementing the `UsbBus` trait, never touching the host stack — `reference/transport-baseline/crates/g3-usb/src/transport.rs:279`.
- Fake transport replaying recorded envelopes behind the real `Transport` trait — `reference/goggles-ui/src/backend/fake.rs:64`.
- Fake backend executable as a standalone example with a `STUB_MODE` switch, spawned as a real child — `reference/goggles-ui/examples/stub_backend.rs:40`, driven from `reference/goggles-ui/src/backend/mod.rs:521`.
- Pure-function table tests, one row per state/opcode/message — `reference/goggles-ui/src/domain/state.rs:230`, `reference/transport-baseline/crates/g3-dcs/src/opcode.rs:119`.
- Encode/decode round-trip plus single-byte corruption of each checksummed region — `reference/transport-baseline/crates/g3-duml/src/frame.rs:283`.
- Published reference vectors (RFC 1321) and a byte-count claim pinned to the instruction reference — `reference/transport-baseline/crates/g3-dcs/src/md5.rs:184`, `crates/g3-dcs/src/primitives.rs:106`.
- Temp staging directories created per test through `Stage::new()` — `reference/goggles-backend/tests/common/mod.rs`.

## 3. How to run

```
cd "reference/goggles-backend" && cargo test --offline
cd "reference/goggles-ui" && cargo build --offline --example stub_backend && cargo test --offline
cd "reference/transport-baseline" && cargo test --offline --workspace
```

`tests/process_supervision.rs` is `#![cfg(windows)]` and the two `tests/process.rs` tests spawn the built binary, so those suites need a Windows host. Per-crate totals, counted from the `test result:` lines of those three commands on 2026-12-07: backend 96 (59 lib, 15 `domain`, 2 `exec_probe`, 4 `probe`, 2 `process`, 3 `process_supervision`, 5 `safe_guard`, 6 `wire`), ui 105, g3-cli 15, g3-dcs 37, g3-duml 44, g3-usb 93. The backend total moves whenever another lane lands a test — it read 82 at the snapshot in `docs/LANE-F-AUDIT.md` and 91 in `workorders/F-safe-install.md` §7 — so re-run the command rather than trusting the number here.

## 4. Not covered

Line numbers below are a 2026-12-07 read of the tree and move with it; the function name is the
durable part of each bullet.

- `reference/goggles-backend/src/dispatch.rs:935` — `snapshot()` past the pre-flight refusal: the ack, the missing-file read, the non-PNG magic check and the `hard_link` publication have no test. The only snapshot test stops at an existing destination (`tests/domain.rs:165`).
- `reference/goggles-backend/src/dispatch.rs:988` — `plan()`: only the `AdbEnable` arm is exercised. The Status, ModsList, ModsSet, PluginValidate, PluginInstall, PlatformInstall, PlatformUninstall, PlatformRecover, SafeSet, Reboot, LogsTail and Snapshot arms are never run in plan mode.
- `reference/goggles-backend/src/dispatch.rs:33` — `install_panic_hook()` is not called by any test; the no-panic assertion in `tests/process.rs` only checks stderr text.
- `reference/goggles-backend/src/package.rs:202` — `prepare()`: the schema, version, loader-path, missing-`inject.sh`, id and destination-prefix rejections are covered by `schema_and_version_gates`, `loader_path_and_inject_script_are_required`, `descriptor_id_must_match_the_reference_id` and `reference_device_paths_must_stay_inside_the_prefix`; the root-escape that `:283` refuses, a staged source whose canonical path leaves the package root, has no test.
- `reference/goggles-backend/src/package.rs:178` — `allowed_remote()` has conforming and refusing cases (`remote_path_policy_pins_the_vendor_prefix`); what is untested is the call from `dispatch.rs:1144` (`validate_mods`), which has no rejection case of its own.
- `reference/goggles-backend/src/tool.rs:97` — `ToolyaProcess::run` supervision exists only on Windows; on every other target the implementation is untested.
- `reference/goggles-backend/integrations/toolya/main.rs:1` and `integrations/toolya/device.rs:1` — the offline ADB-root companion has no tests in this tree.
- `reference/goggles-ui/src/backend/fake.rs:13` — `Scenario::Hang` is constructed only by the rail panel's test (`src/ui/panels/rail.rs:108`); the never-responds branch in `write_line` (`:126`) and the pending-timeout branch in `recv` (`:139`) have no test of their own.
- `reference/goggles-ui/src/backend/job.rs:27` — `Job::adopt` and `terminate` (`:66`) have no test; the UI-side job path is only exercised indirectly on the child-process side.
- `reference/transport-baseline/crates/g3-usb/src/transport.rs:338` — `FakeBus::bulk_open` always returns `Ok`, so the `bulk_open` failure path that releases the claimed interface has no test.

## 5. Payload integrity

`scripts/payload-check.ps1` proves the install pipeline's promise — the device receives exactly the bytes the build shipped — without a device and without writing anything. `-Json` emits one document; any `FAIL` exits non-zero. `UNKNOWN` (a file absent, or the source unparseable) is never a `PASS`, and never a failure on its own: nothing was proved, nothing disproved.

| Section | Rows | Asserts |
|---|---|---|
| 1 `payload` | every file under `references/natartos-offline/` | sha256; whether `manifest.json` names it; whether the declared hash matches the bytes on disk |
| 2 `pinned` | every entry of `PINNED_referenceS` (`src/package.rs:131`) | the digest of the bytes the source compiles in via `include_bytes!` equals the bytes on disk for that device path |

- Section 1 covers what `package-release.ps1` copies wholesale into `runtime\natartos-dist`. `InManifest` reads `descriptor` for the `<mod>.json` files `prepare()` stages and re-hashes itself (`src/package.rs:282`), because the source manifest carries no hash for them. A file the manifest declares but that is absent from disk is a `FAIL` — `prepare()` rejects the package exactly there (`src/package.rs:265`).
- Section 2 is the chain `pin_for()` enforces at install time (`src/package.rs:250`). `-FromSource <file>` takes a plain list of device paths instead of parsing the Rust source. The two sides coincide when `-Root` is the real payload, so the row earns its keep when a second copy, a moved payload or a re-pointed manifest makes them diverge.
- A third, informational column hashes the same file in a packaged `dist\Goggles 3 Control\runtime\natartos-dist\` when one exists. Evidence, not a gate: a stale `dist\` must not colour a run red.
- `-Root <dir>` aims the sweep at a scratch copy, which is how the checker is tested: copy the payload aside, flip one byte, expect `FAIL` from both sections and exit 1, restore, expect `PASS`. Nothing under `references\` is ever written.

Current state — 21 payload rows, 6 pinned rows, 0 failed, 0 unknown, exit 0; all six pinned digests also match the checked-in `dist\` copy.

## Gate status

**2026-12-06 23:47** — g3ctl re-verified on this machine after the `g3-dcs` test fix recorded below (Windows; Windows PowerShell 5.1, `cargo 1.99.1 (5f94df478 2026-08-27)`). Bracket: an md5 manifest of every `.rs`/`.toml`/`.lock` under the three Rust crates, every `.c`/`.h`/`.ps1` under `C:\src\c-modules`, and `scripts\*.ps1`, taken before and after each run. Across the three runs quoted here the only tree that moved was `reference\goggles-backend` (`src\package.rs`, `src\lib.rs`, `src\dispatch.rs`, `src\exec_probe.rs`, `integrations\toolya\device.rs`), which another lane was rewriting throughout — so that row is a snapshot of a moving tree, not a verdict from this pass. The `g3ctl` and `c-modules` sources were md5-stable across all three.

### `.\scripts\check.ps1 -Test` — seven rows, exit 0

`check.ps1` carries the three cargo crates, `c-modules`, `plugin-sdk`, `payload` and `preflight`,
so the table has **seven** rows, not five. `payload` runs `scripts\payload-check.ps1` on every
invocation with or without `-Test`; `preflight` runs `scripts\preflight.ps1 -Json`, and a
`DEVICE-ABSENT` verdict there means the checks could not be asked with no headset attached, which
is not a failure. Observed 2026-12-07:

```
crate            check          test         
---------------  -------------  -------------
goggles-ui       PASS           PASS         
goggles-backend  PASS           PASS         
g3ctl         PASS           PASS         
c-modules        PASS           PASS         
plugin-sdk       PASS           PASS         
payload          PASS           PASS         
preflight        DEVICE-ABSENT  DEVICE-ABSENT

elapsed 40,1s
```

Exit 0. The lines above it read `preflight: 9 rows - 0 PASS, 1 FAIL, 8 UNKNOWN, 0 waived ->
DEVICE-ABSENT` and `21 payload row(s), 6 pinned row(s), 0 failed, 0 unknown -> PASS`.

The run recorded next predates the `payload` and `preflight` rows and so reported five. Best of
those three runs, which was the only one to exit 0:

```
crate            check  test 
---------------  -----  -----
goggles-ui       PASS   PASS 
goggles-backend  PASS   PASS 
g3ctl         PASS   PASS 
c-modules        PASS   PASS 
plugin-sdk       PASS   PASS 

elapsed 29,5s
```

The other two runs were identical except `goggles-backend  PASS   FAIL` (`elapsed 29,4s` and `37,4s`, both `CHECK_EXIT=1`); the failing run named `package::tests::boot_launcher_script_cannot_be_substituted` and `src\package.rs` was rewritten while it ran, so that cell is not attributable to anything in the g3ctl lane. The `g3ctl` row read `PASS PASS` in all seven gate runs made in this window, and no file under `reference\transport-baseline` changed during any of them.

The earlier table with `g3ctl  PASS   FAIL` in it (four rows, `elapsed 5,8s`, `CHECK_EXIT=1`) is superseded by the fix in the next section.

### goggles-backend — fixed, confirmed

The two failing lib tests at `src/package.rs` now pass. As of 2026-12-07 the lib suite reports
`test result: ok. 59 passed; 0 failed`, and the integration suites are green too: `domain` 15,
`exec_probe` 2, `probe` 4, `process` 2, `process_supervision` 3, `safe_guard` 5, `wire` 6 — 96
backend tests, none failing. Both `cargo check` and `cargo test` pass. (When this section was
first written the same command counted 10 lib and 33 total; the tree has grown since, and the
numbers here are the ones the commands print now.)

### g3ctl — fixed: the test-only `E0614` in `g3-dcs/src/opcode.rs`

Until this fix `cargo check --offline` passed while `cargo test --offline` refused to compile and exited 101, which is what the `test` column was reporting:

```
error[E0614]: type `[u8]` cannot be dereferenced
   --> crates\g3-dcs\src\opcode.rs:187:13
    |
187 |             *b"vbx "[1..],
    |             ^^^^^^^^^^^^^ can't be dereferenced

error: could not compile `g3-dcs` (lib test) due to 1 previous error
```

Cause: line 187 sat inside `#[cfg(test)] mod tests` (module still opens at `:119-120`), in `unknown_tokens_fail_closed`, whose loop body is `for token in [ *b"vbz", *b"vbt", *b"VBX", ... ]`. Every other element is a byte-string literal of type `[u8; 3]`; `b"vbx "[1..]` is a *slice* of the four-byte literal, so the leading `*` dereferenced an unsized `[u8]` and rustc rejected it. Being test-only is why `cargo check` stayed green — the gate needs the `-Test` column to see this class of defect at all.

The case itself was worth keeping: the slice is exactly `b"bx "`, the three bytes a caller reads if it starts one byte into the `vbx ` literal in `.rdata` instead of at the `v`, and it must fail closed rather than be trimmed or padded back into `Vbx`. So the fix keeps the case and the assertion and only repairs the type — the byte window is named once, as the `[u8; 3]` that `from_token` takes:

```rust
// `from_token` takes `[u8; 3]`, so every case here is three bytes. The
// shifted case is what a caller reads if it starts one byte into the
// `vbx ` literal in `.rdata` instead of at the `v`; it must fail closed
// rather than be trimmed or padded back into `Vbx`.
let shifted_one_byte_late: [u8; 3] = b"vbx "[1..].try_into().expect("three bytes");
```

`crates/g3-dcs/src/opcode.rs:180-198`. Still seven rejection cases and one `assert_eq!` against `Err(Error::Unsupported { .. })`; no test deleted, `#[ignore]`d or weakened.

After the fix, in `reference/transport-baseline`:

- `cargo test --offline` — exit 0. `g3ctl` 15, `g3_dcs` 37, `g3_duml` 44, `g3_usb` 93 = **189 passed; 0 failed; 0 ignored**, plus doc-tests 0/0/0.
- `cargo check --offline --all-targets` — exit 0, and **0 warnings** on a forced full rebuild (`touch` on every `crates/**/*.rs` first), so this is green from source rather than from a cached artefact.
- `cargo fmt --check` still reports the same 16 hunks for this crate and `opcode.rs` is not one of them: the fix added no formatting diff.

### `run-tests.ps1` (`C:\src\c-modules`) — exit 0

```
Module           Build  Run    Exit
---------------  -----  -----  ----
channel          PASS   PASS      0
color            PASS   PASS      0
atlas_generated  PASS   PASS      0
atlas            PASS   PASS      0
compositor       PASS   PASS      0
clock            PASS   PASS      0
wire             PASS   PASS      0
7 module(s): 7 clean, 0 failed, 0 skipped.
```

### Plugin validator — `scripts\verify-mod.ps1`, exit 0

Run against the existing SDK artefact `reference/goggles-backend/target/plugin-sdk/hello_world.so` (2312 bytes) with sidecar `hello_world.json` and `-Backend reference/goggles-backend/target/debug/gogglesctl-backend.exe`. No rebuild was needed.

```
PASS  file exists, regular, non-zero size
PASS  ELF magic 7F 45 4C 46
PASS  ELF class 2 (64-bit)
PASS  ELF data 1 (little-endian)
PASS  machine is AArch64
PASS  ELF type is SharedObject
PASS  natartos_mod_init present and defined
PASS  no DT_NEEDED entries
PASS  no PT_INTERP program header
PASS  sidecar exists and parses
PASS  sidecar id matches [a-z0-9_][a-z0-9_-]*
PASS  sidecar name non-empty
PASS  sidecar type app|tweak|theme|hook
PASS  sidecar id equals .so stem
PASS  backend ok
PASS  backend valid
PASS  backend id equals .so stem
PASS  backend exports natartos_mod_init

18 checks, 18 passed, 0 failed
```

### Pre-existing `cargo fmt --check` diffs — reported, not fixed

`check.ps1` does not run `fmt`, so this is outside the gate; all three crates exit 1 anyway. 34 hunks total.

| Crate | Exit | Hunks |
|---|---:|---:|
| goggles-ui | 1 | 11 |
| goggles-backend | 1 | 7 |
| g3ctl | 1 | 16 |

- `goggles-ui` (11): `src/config.rs:107`, `:124`, `:184`; `src/control_state.rs:139`, `:336`; `src/domain/status.rs:156`; `src/ui/panels/controls.rs:206`; `src/ui/panels/mod.rs:3`; `src/ui/panels/overview.rs:3`; `src/ui/panels/setup.rs:247`, `:309`
- `goggles-backend` (7): `src/package.rs:224`, `:460`, `:494`, `:502`, `:530`, `:663`, `:675`
- `g3ctl` (16): `crates/g3-cli/src/main.rs:294`; `crates/g3-duml/src/capture.rs:301`; `crates/g3-duml/src/spec.rs:271`, `:314`, `:337`, `:393`, `:408`; `crates/g3-usb/src/bulk.rs:151`, `:222`; `crates/g3-usb/src/descriptor.rs:374`, `:396`, `:462`; `crates/g3-usb/src/transport.rs:517`, `:687`, `:695`, `:699`

Nearly all are rustfmt wanting a long call/`fs::write` argument list exploded one-per-line; `goggles-backend/src/package.rs:224` is a blank-line rule. Left untouched.

### Note on the `c-modules` row

`c-modules` lives outside this repository and was being edited by another worker during the first verification pass. In that pass `color` genuinely failed to compile under `-Wall -Wextra -Werror`:

```
color_test.c:219:15: error: unused variable 'rc' [-Werror,-Wunused-variable]
color_test.c:429:15: error: unused variable 'rc' [-Werror,-Wunused-variable]
color_test.c:571:22: error: variable 's' is uninitialized when passed as a const pointer argument here [-Werror,-Wuninitialized-const-pointer]
3 errors generated.
```

with `channel` also failing to build, and `analog/channel_test.c` (23:29:23), `color/color.c` (23:30:20) and `color/color_test.c` (23:30:26) all rewritten during that window — so the row read `FAIL FAIL` from a half-written tree, not from a gate regression. (That pass also ran two builders against the same `out/` directory at once, a further confounder; it was discarded.) The table above is from a run bracketed by md5 manifests showing no source change, where the same row reads `PASS PASS`.
