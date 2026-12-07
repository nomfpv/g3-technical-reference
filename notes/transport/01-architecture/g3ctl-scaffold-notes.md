# F20 - Lane 09: `g3ctl` scaffold

**Date:** 2026-12-02
**Subject:** Rust workspace implementing the client half of a g3 companion replacement
**Source of every constant:** `g3-downloads/g3Companion-Windows-x64.exe`
3,171,840 b, sha256 `cf0131318059b00595ccf8ce1697e7c3324364e2013e0cf8a3a66efc6b7ea764`
(file offset + `0x140000000` = VA; readouts `findings/bin/win.strings.txt`,
`work/stock-region.txt`)
**Deliverable:** `g3ctl/` (30 files, 4,666 lines of Rust plus `README.md` and `PROTOCOL.md`)
**Discipline:** each claim is SPECIFIED / DERIVED / PUBLIC / PROVISIONAL / UNTESTED. No claim
about device behaviour in this report is anything other than UNTESTED: no hardware was used.

---

## 0. Verdict

The workspace exists, builds and tests clean offline:

| Command | Result |
|---|---|
| `cargo check --offline --workspace` | pass, 0 warnings |
| `cargo build --offline --workspace` | pass, 0 warnings |
| `cargo test --offline --workspace` | **80 tests pass, 0 failed** |
| `cargo clippy --offline --workspace --all-targets` | pass, 0 warnings |
| `cargo fmt --check` | pass |

Nothing in the workspace needs a registry: **there are no external crate dependencies**, so
`cargo build --offline` is not merely "acceptable" here, it succeeds. The native USB binding
is the one thing deliberately left as a typed seam, and that is what the first hardware lane
must fill.

No `todo!()`, no `unimplemented!()`, no `unreachable!()`, no `.unwrap()` in non-test code
(`grep -rn` evidence in §7). Every unimplemented wire value returns
`Error::Unsupported { what: "..." }` naming the capture that would close it.

---

## 1. Deliverables

| Path | Lines | Purpose |
|---|---|---|
| `g3ctl/Cargo.toml` | 13 | workspace, `resolver = "2"`, four members |
| `g3ctl/README.md` | 99 | what it is / needs / does not do, crate set, build + use |
| `g3ctl/PROTOCOL.md` | 216 | every constant with provenance tag and the capture list |
| `g3ctl/.gitignore` | 1 | `/target` |
| `g3ctl/crates/g3-usb/{Cargo.toml,src/*}` | 8 + 1,236 | identity, DUSS role selection, bulk seam, bounds |
| `g3ctl/crates/g3-duml/{Cargo.toml,src/*}` | 8 + 777 | V1 frame encode/decode, CRC-8/CRC-16 |
| `g3ctl/crates/g3-dcs/{Cargo.toml,src/*}` | 8 + 1,924 | fragment plan, push/pull machines, MD5, staging policy |
| `g3ctl/crates/g3-cli/{Cargo.toml,src/main.rs}` | 15 + 690 | `devices`, `doctor`, `push`, `pull`, `exec` |

All four crates carry `version.workspace`, `edition.workspace`, `publish.workspace` so nothing
in the tree is publishable by accident.

Per-crate modules:

* `g3-usb`: `error`, `target`, `descriptor`, `bulk`, `transport`.
* `g3-duml`: `error`, `spec`, `crc`, `frame`.
* `g3-dcs`: `error`, `fragment`, `opcode`, `primitives`, `staging`, `md5`, `push`, `pull`.
* `g3-cli`: one `main.rs` with the argument parser, the five subcommands and their tests.

---

## 2. Vendor primitive names are the seam names - SPECIFIED

One NUL-terminated `.rdata` run, first byte at file offset `0x00209dee`, terminator at
`0x00209eaa` (188 bytes), verbatim:

```text
usb.bind usb.release bulk.open bulk.exchange bulk.close duml.send
stock.stage.begin stock.stage.commit stock.stage.abort stock.read
stock.discard stock.stage.small stock.bootstrap.launch stock.identity
```

The 188-byte total is asserted in `g3-dcs::primitives` tests, so a transcription slip
fails the build's test suite. Mapping from vendor name to code:

| Vendor name | Code |
|---|---|
| `usb.bind` | `g3-usb::transport::UsbBus::bind` (`crates/g3-usb/src/transport.rs:94`) |
| `usb.release` | `UsbBus::release` (same trait) |
| `bulk.open` | `UsbBus::bulk_open` |
| `bulk.exchange` | `UsbBus::bulk_exchange`, wrapped by `BulkChannel::exchange` (`transport.rs:193`) |
| `bulk.close` | folded into `BulkChannel::release` (consumes the channel, so a released claim cannot be reused) |
| `duml.send` | `g3-duml::Frame::encode` / `Frame::decode` (`crates/g3-duml/src/frame.rs:178,213`) |
| `stock.stage.begin` / `.commit` / `.abort` | `FilePush::begin` / `finish` / `on_reject` (`crates/g3-dcs/src/push.rs:52,174,137`) - names kept in `g3_dcs::Primitive` |
| `stock.read` | `g3-dcs::pull::FilePull` (`crates/g3-dcs/src/pull.rs:18`) |
| `stock.discard` | `g3_dcs::staging::StagingName::partial_name` + the CLI's refusal path |
| `stock.identity` | `g3-usb::select_command_role` (`crates/g3-usb/src/descriptor.rs:179`) |

`g3ctl doctor` prints this list, so the vocabulary is discoverable from the binary itself.

---

## 3. Device identity and role gating

| Item | Value | Tag | Evidence |
|---|---|---|---|
| `DJI_VENDOR_ID` | `0x2ca3` | SPECIFIED | UTF-16 `USB\VID_2CA3&PID_0020\` at `0x0025210b` |
| `GOGGLES_3_PRODUCT_ID` | `0x0020` | SPECIFIED | same literal; composite `...&MI_` at `0x00252163` |
| DUSS class/subclass/protocol | `0xff`/`0x43`/`0x01` | SPECIFIED | `USB\CLASS_FF&SUBCLASS_43&PROT_01` at `0x002521a3` |
| identity prefix | `zv902 gl Ver.` | SPECIFIED | literal `0x0025550b`; matched identity required by `0x00255b63` |

`select_command_role` (`descriptor.rs:179`) implements exactly the vendor's gate, with one
typed error per rule: single contract match (`0x002553c3`), none (`0x002554db`), several
(`0x002554ab`), identity missing (`0x00255753`) or unmatched (`0x00255b63`), one bulk IN and
one bulk OUT (`0x00255473`), same-direction pair (`0x00255443`), non-bulk pair (`0x0025540b`).
`DeviceTarget::matches` is the `0x00256763` check
(`Discovered DUSS function does not match the requested USB interface.`).

The identity is captured once into `DeviceTarget` and compared, never re-derived, which mirrors
the vendor's refusal to continue after a mid-flight identity change (`0x00255a13`, `0x00255a73`,
`0x00255ba3`).

---

## 4. DUML frame layer

Layout implemented (`crates/g3-duml/src/frame.rs:1-30`, encode at `:178`, decode at `:213`):

```text
0x55 | (body_len << 2) | version | cmd_type | enc | seq:u16le | cmd_set | cmd_id | payload | crc8 | crc16:u16le
```

| Item | Value | Tag |
|---|---|---|
| magic / version / masks / CRC seeds | `0x55`, V1, `0x03`, seeds `0x77` and `0x3692` | PUBLIC (not confirmed from this binary) |
| `DUML_V1_MAX_BODY` = `0x3f`, payload ceiling = 56 | `crates/g3-duml/src/spec.rs:16` | DERIVED from a six-bit field; consistent with `DUML frame exceeds V1 length` (`0x00257f63`) |
| CRC-8 table `00 5e bc e2 61 3f dd 83 ...` | generated from reflected poly `0x31` | SPECIFIED by computation, asserted in test |
| response / encrypted bit position | `0x80` | PUBLIC, not SPECIFIED |

Seeds and the length ceiling are fields of `FrameSpec`, not baked into the codec, so a capture
that disproves a seed changes one constant. Decoding is strict: magic, version, body length,
CRC-8 over the header, CRC-16 over `cmd_set`..payload, and **no trailing bytes**. An encrypted
payload is refused (`Error::EncryptedPayloadUnsupported`) rather than half-parsed.

---

## 5. DCS file transfer

### 5.1 Opcode tokens - SPECIFIED literals, UNTESTED roles

`vbx` `0x002570c7`; `vbb` `0x00257a53`; `vbc` `0x00257a57`; `vbi` `0x00257a5b`; `vbl`
`0x00257a5f`; `vbm` `0x00257a63`; `vbs` `0x00257a7b`; `vbk` `0x00257a7f`; `vbr` `0x00257cc3`.

All nine are modelled as `DcsOpcode` with `token()`/`from_token()`. `DcsOpcode::role()` returns
`Error::Unsupported { what: "vb? opcode role mapping: capture one rooted-device upload ..." }`.
Guessing which token opens a transfer would be the single most expensive mistake available in
this lane, so the mapping is an error, not a default arm.

### 5.2 State machines

`FilePush` (`push.rs:39`, stages at `:26`): `take_next` (`:101`) hands out never-sent
fragments only; `on_ack` (`:120`) rejects a repeat (`0x0025609b`) and an out-of-plan index
(`0x0025800b`); `on_reject` (`:137`) is a typed error, not a silent retry; `on_lost_list`
(`:144`) consumes a per-fragment retransmission budget (`0x0025644b`) and rejects holes in
acknowledged fragments; `finish` (`:174`) requires every ack (`0x00257003`); `verify_final`
(`:186`) compares the device digest (`0x002564db`) and only then reaches `PushStage::Complete`.

`FilePull` (`pull.rs:62`): allocates exactly the declared length (bound-checked before
allocation), rejects a wrong per-fragment length before copying a byte (`0x00258193`),
rejects a repeat (`0x0025609b`), and refuses a digest while incomplete (`0x0025712b`).

Both machines are pure: no clock, no USB, no I/O. A transport feeds decoded events in.

### 5.3 Bounds

| Constant | Value | Tag | Vendor string |
|---|---|---|---|
| `MAX_ARCHIVE_SIZE` | 64 MiB (`fragment.rs:18`) | PROVISIONAL | `Bundle size is outside the DJI transfer limit.` `0x00256323` |
| `MAX_FRAGMENT_COUNT` | 2048 (`:34`) | PROVISIONAL | `Stock sender exceeded the file fragment count.` `0x00258163` |
| `MIN/MAX_FRAGMENT_LEN` | 64 / 1024 (`:22,:29`) | PROVISIONAL | `DJI receiver negotiated unsafe file-transfer parameters.` `0x002563c3` |
| `MAX_LOST_RANGES` | 64 (`:39`) | PROVISIONAL | `Invalid DJI lost-list ACK length.` `0x00257fbb` |
| `MAX_RETRANSMIT_PER_FRAGMENT` | 4 (`:46`) | PROVISIONAL | `... fragment exceeded the retransmission limit.` `0x0025644b` |
| `MAX_BULK_FRAME` | 16 KiB (`g3-usb/src/target.rs:50`) | PROVISIONAL | `bulk payload exceeds maximum` `0x0025526b` |
| bulk timeout window | 50..=5000 ms, default 1000 | PROVISIONAL | `invalid bulk exchange timeout` `0x00252003` |
| `MAX_PATH_LEN` | 255 (`staging.rs:40`) | PROVISIONAL | `DCS path exceeds wire bound.` `0x00256ef3` |
| descriptor/endpoint/identity bounds | 16 / 4 / 64 | PROVISIONAL | `0x0025578b`, `0x002556c3`, `0x00255753` |

PROVISIONAL means: the vendor enforces *a* bound with that message; the number is this client's
choice and is safe to tighten. Each carries a `// FILL:` comment naming the capture.

### 5.4 Staging policy - SPECIFIED literals

`g3-upload-` (`0x002555d3`, also `0x00252073`), `.g3part` (`0x002555e3`, also `0x00252083`),
`/blackbox/upgrade/` (`0x0025719b`), alphabet `a-z0-9_.-` (`0x00256fab`, reuse for basenames is
INFERRED), policy error `DJI upload basename violates the g3 staging policy.` (`0x00255c63`).
`StagingName::new` (`staging.rs:57`) rejects traversal, separators, NUL, `.`/`..`, uppercase,
non-alphabet bytes, a missing prefix and a trailing `.g3part`.

### 5.5 MD5

Plain in-crate MD5, because the vendor requires MD5 at the transfer layer (`0x0025561b`,
`0x002564db`) and a crate dependency would break the offline build. Validated against RFC 1321
vectors (`""`, `"a"`, `"abc"`, `"message digest"`, a-z) plus the 10^6-byte `'a'` vector and an
incremental-vs-one-shot sweep over chunk sizes 1, 7, 55, 56, 57, 63, 64, 65, 127. Lowercase hex
alphabet is SPECIFIED (`0x002521eb`). **The digest's input convention is UNTESTED** and is a FILL.

---

## 6. Fail-closed behaviour, end to end

`g3ctl` refuses before touching the device in every path whose wire encoding is unknown, and
refuses before allocating in every path whose input is device-supplied:

| Input | Behaviour | Code |
|---|---|---|
| file over 64 MiB | `ArchiveTooLarge`, no read past the bound | `main.rs:507` `read_bounded` |
| archive name with `/`, `\`, NUL, `..`, uppercase, no prefix | `StagingNameRejected` | `staging.rs:57` |
| fragment length outside 64..=1024 | `InvalidFragmentSize` | `fragment.rs:92` |
| fragment count over 2048 | `FragmentCountExceeded` | `fragment.rs:92` |
| `--timeout-ms` outside 50..=5000 | `InvalidTimeout`, exit 1 | `main.rs:162` |
| pull path without `/`, containing `..`, `\` or over 255 bytes | `StagingNameRejected` / `PathTooLong` | `main.rs:488` |
| unknown flag, missing argument | usage error, exit 2 | `main.rs:183` |
| encrypted DUML payload | `EncryptedPayloadUnsupported` | `frame.rs:213` |
| unknown DUML version / bad magic / bad CRC / trailing bytes | typed error | `frame.rs:213` |
| unknown `vb?` token or role | `Unsupported` | `opcode.rs` |
| unknown bulk status byte | `BulkStatusRejected` | `bulk.rs:20` |
| real `push` / `pull` / `exec` / `devices` | `Unsupported` naming the missing capture | `main.rs:400,446,477,302` |

Observed CLI behaviour (SPECIFIED, run locally):

```text
$ g3ctl doctor
  target        VID 0x2ca3 PID 0x0020 (Goggles 3)
  duss function class 0xff subclass 0x43 protocol 0x01
  identity      requires prefix "zv902 gl Ver."
  bulk          frame <= 16384 bytes, timeout 50..=5000 ms
  duml          magic 0x55, V1 payload <= 56 bytes
  dcs           archive <= 67108864 bytes, fragment <= 1024 bytes, fragments <= 2048
  staging       directory "/blackbox/upgrade/"
  path bound    255 bytes
  self-test     a 12 byte DUML frame round-trips
backend:
  enumerate unavailable: unsupported: libusb0 backend: no native USB binding is compiled into this build

$ g3ctl push /tmp/plugin.tar --dry-run      # 3000-byte file
local      /tmp/plugin.tar (3000 bytes)
digest     2006f1aac473c2076b22bdfea4266d03
plan       3 fragment(s) of 1024 bytes
remote     /blackbox/upgrade/g3-upload-plugin.tar
partial    g3-upload-plugin.tar.g3part
dry run    plan only; no USB access                     -> exit 0

$ g3ctl devices        -> exit 1, unsupported: libusb0 backend ...
$ g3ctl exec id        -> exit 1, unsupported: on-device command allowlist ...
$ g3ctl push           -> exit 2, usage
```

---

## 7. Build and test evidence

Toolchain: `cargo 1.99.1 (5f94df478 2026-08-27)`, `rustc 1.99.1 (58cf8f9c26 2026-10-13)`.

```
$ cargo check --offline --workspace
    Finished `dev` profile ... in 0.21s
$ cargo build --offline --workspace
    Finished `dev` profile ... in 0.42s
$ cargo test  --offline --workspace
test result: ok. 10 passed; 0 failed        (g3-cli)
test result: ok. 35 passed; 0 failed        (g3-dcs)
test result: ok. 16 passed; 0 failed        (g3-duml)
test result: ok. 19 passed; 0 failed        (g3-usb)
$ cargo clippy --offline --workspace --all-targets
    Finished `dev` profile ...              # 0 warnings
$ cargo fmt --check                         # clean
```

Nothing failed. The offline build works because there are no dependencies; `Cargo.lock` records
the four local packages only. If a later lane adds a `libusb0` binding crate, that lane must
vendor it, and the README's "no external crate dependencies" sentence must be corrected at the
same time.

Checks that were run explicitly:

* `grep -rn -E "todo!\(|unimplemented!\(" crates` - only three doc-comment mentions explaining
  that `Error::Unsupported` replaces them.
* `grep -rn "unwrap()" crates` - no hits.
* `grep -rn "unsafe" crates` - `#![forbid(unsafe_code)]` in `g3-duml` (`lib.rs:18`),
  `g3-dcs` (`lib.rs:25`), `g3-cli` (`main.rs:19`); `g3-usb` states at `lib.rs:13-15`
  that it is the documented FFI exception and currently contains no `unsafe` block.

---

## 8. What is deliberately not implemented

Ordered so each item unblocks the next:

1. **libusb0 binding** - `usb_init`, `usb_find_busses`, `usb_find_devices`, `usb_open`,
   `usb_claim_interface`, `usb_bulk_read`, `usb_bulk_write`, `usb_release_interface`,
   `usb_get_descriptor`, `usb_get_string`, `usb_close`. The vendor imports exactly these
   (`findings/bin/win.strings.txt` lines 7784-7788, import table `0x002a597d`-`0x002a59c7`).
   `g3_usb::Unavailable` returns `Unsupported` for each until then. No hand-written FFI was
   added: reproducing `usb_device`/`usb_config_descriptor` layouts from memory would compile and
   then read the wrong offsets, which is worse than an explicit error.
2. **DUSS identity + physical-parent serial** readout (needed to build a `DeviceTarget`).
3. **DUML seeds, bit positions, approved command set** (`duml.send`).
4. **DCS `vb?` roles and request encodings** - begin/fragment/finish, lost-list bytes, status
   file header.
5. **On-device command allowlist** for `exec` (`Core evidence route packet is not the approved
   command.` `0x00256883`).

`PROTOCOL.md` §8 turns this into a six-step capture list.

---

## 9. Decisions a reviewer should sanity-check

1. **Zero external crates, including MD5.** Rationale: the brief allows an offline build to fail
   only because of vendoring; achieving a *passing* offline build is strictly stronger evidence
   that the code is syntactically and semantically complete. Cost: 238 lines of MD5 and a manual
   argument parser instead of `clap`.
2. **No hand-written FFI.** See §8.1. The seam is a trait with a typed-error implementation.
3. **`stock.stage.*` primitives are a naming module, not a trait.** `g3_dcs::Primitive`
   preserves the vendor vocabulary and is printed by `doctor`; adding a
   `StockStage` trait with no implementor would be scaffolding with no consumer.
4. **`pull` requires `--length`.** The status-file header carries the length in the real
   protocol; that header encoding is not recovered, so asking the user keeps the pull bounded
   instead of reading until the device stops talking.
5. **PROVISIONAL bounds are deliberately small.** 64 MiB archive / 1 KiB fragments / 2048
   fragments is plugin-sized, not firmware-sized. If a later lane needs firmware-sized transfers
   it must raise the constants *and* the tests in `fragment.rs` that pin the ceilings.

---

## 10. Risks

* **R1 - constants are guesses.** Nine PROVISIONAL bounds and both DUML seeds are not from the
  binary. Each is a single named constant with a `// FILL:` comment; none is used as a security
  boundary, and every one fails closed when exceeded. INFERRED/UNTESTED as tagged.
* **R2 - CRC span.** If the CRC-16 span is not `cmd_set`..payload, every frame fails to decode
  with `Crc16Mismatch` rather than being accepted - a loud failure, not a silent one.
* **R3 - opcode roles.** `role()` errors, so no code path can send the wrong token. The cost is
  that a real upload cannot start until the mapping is captured.
* **R4 - MD5 input convention.** A device that digests a prefixed buffer will reject the final
  MD5 (`Md5Mismatch`) after a complete, acknowledged transfer. Nothing is committed: the client
  never sends `stock.stage.commit`, so the device is left holding only the staged upload it was
  given, under `/blackbox/upgrade/` (`0x0025719b`).
* **R5 - no driver work.** `g3ctl` assumes an existing libusb-win32 binding, as the brief
  requires. On a host without one, enumeration will fail; the client does not, and must not,
  install a kernel driver.

---

## 11. Cross-lane notes

* Lane 01 (DCS): replace `DcsOpcode::role` and add the request encoders in `g3-dcs`; the state
  machines and bounds are ready and tested.
* Lane 02 (DUML): the only edits needed are `g3-duml/src/spec.rs` seeds/bit masks if a capture
  contradicts them; `frame.rs` needs no change for a span correction beyond the two slice bounds.
* Lane 05 (USB): implement `UsbBus` for a `libusb0` backend in `g3-usb::transport`; the
  descriptor model in `descriptor.rs` is what the backend must fill.
* Lane 06 (target gating): `ro.product.device` / `ro.build.version.incremental` compares belong
  in a new `g3-dcs` or `g3-usb` predicate, not in the CLI.

---

## 12. Reproduction

```bash
cd C:/src/transport
cargo build --offline --workspace
cargo test  --offline --workspace
cargo run   --offline -p g3-cli -- doctor
cargo run   --offline -p g3-cli -- push README.md --dry-run

# the primitive-name run used above
python - <<'PY'
data = open('../g3-downloads/g3Companion-Windows-x64.exe','rb').read()
start = data.index(b'usb.bind', 0x209c73); end = data.index(b'\x00', start)
print(hex(start), hex(end), end - start, data[start:end].decode())
PY
# -> 0x209dee 0x209eaa 188 usb.bind...stock.identity
```
