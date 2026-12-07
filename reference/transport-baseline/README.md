# g3ctl

A self-contained client for a **rooted DJI Goggles 3** over USB. It pushes files,
pulls files back and asks the device to run a command.

It replaces the *server* half of the g3 flow, not the device half: no relay, no
HTTPS, no account, no g3 bundle, no injected bootstrap.

> **Status: protocol scaffold.** The protocol layers are complete, bounded and
> unit-tested; the native USB binding and the few wire encodings that only a
> capture can settle are not. Every one of those is an explicit typed error, never
> a silent stub. `g3ctl doctor` prints the constants, their provenance and the
> open gaps.

## What it needs

* A Goggles 3 that is **already rooted**. Bootstrap injection is deliberately out
  of scope: see `../findings/10-bootstrap-mechanism.md` for how the vendor does it.
* A Windows host with an existing libusb-win32 (`libusb0.dll`) binding for the DJI
  DUSS function - the same binding the vendor companion installs. `g3ctl` does
  **not** install or replace drivers.
* Rust 1.7x or newer. The workspace has **no external crate dependencies**, so
  `cargo build --offline` works on an air-gapped machine.

## What it does not do

* No relay, no `https://example.invalid`, no pairing code, no account.
* No bootstrap/exploit. Root is assumed.
* No g3 component is linked, bundled, downloaded or executed.
* No driver installation, no Windows service, no registry writes.
* No plugin signature handling: the client never claims a bundle is trusted.
* No partial write. A transfer either completes and verifies, or it fails and
  reports which fragment was not acknowledged.

## Crates

| Crate | What lives there |
|---|---|
| `g3-usb` | device identity (`VID 0x2ca3`, `PID 0x0020`), DUSS command-role selection, `usb.bind` / `usb.release` / `bulk.open` / `bulk.exchange` seam, bulk frame bounds |
| `g3-duml` | DUML V1 frame encode/decode, header CRC-8 and body CRC-16, bounded length field |
| `g3-dcs` | fragment plan, push/pull state machines, lost-list ACK, MD5, staging-name policy, vendor primitive names |
| `g3-cli` | `g3ctl` binary: `devices`, `doctor`, `push`, `pull`, `exec` |

Dependency graph is acyclic: `g3-cli` -> `g3-dcs` -> `g3-duml` (by name
only), `g3-cli` -> `g3-usb`.

## Build and test

```bash
cd g3ctl
cargo build --offline      # no registry access needed: zero dependencies
cargo test  --offline
cargo run   --offline -p g3-cli -- doctor
```

## Use

```bash
g3ctl devices                                  # enumerate DUSS candidates
g3ctl doctor                                   # constants, provenance, gaps
g3ctl push ./plugin.tar --dry-run              # bound + fragment plan + MD5
g3ctl push ./plugin.tar g3-upload-plugin.tar
g3ctl pull /blackbox/system/sys_perf/emmc_index out.bin --length 1 --dry-run
g3ctl exec id
```

`--dry-run` performs everything that does not need the device: archive size bound
(64 MiB), fragment plan (1 KiB fragments, 2048 fragments max), MD5, staging-name
policy and remote-path bound. A real run without a USB backend fails with
`unsupported: libusb0 backend: no native USB binding is compiled into this build`
and exit code 1. A usage error exits 2.

## Safety posture

* `#![forbid(unsafe_code)]` in `g3-duml`, `g3-dcs` and `g3-cli`.
  `g3-usb` is the documented exception because libusb FFI needs it; it contains
  no `unsafe` today and any future block must carry a `// SAFETY:` note.
* Everything device-supplied is bounded before allocation or use: descriptor
  counts, endpoint counts, serial/identity length, bulk frame size, DUML payload
  length, archive size, fragment count, fragment length, retransmission budget,
  lost-list length, path length.
* Unknown input is an error. Unknown opcode token, unknown DUML version, unknown
  bulk status, unknown primitive name: all fail closed.
* Verification is two-stage, as the vendor does it: per-fragment acknowledgement
  and a final MD5 of the whole file.

## Where the gaps are

`PROTOCOL.md` lists every constant with its provenance and a numbered capture list.
The short version:

1. libusb0 binding (`usb.bind` / `usb.release` / `bulk.open` / `bulk.exchange`).
2. DUSS identity string and physical-parent serial readout.
3. DUML CRC seeds, response/encryption bit positions, approved command allowlist.
4. DCS `vb?` role identifiers, begin/fragment/finish encodings, lost-list bytes.
5. On-device command allowlist for `exec`.

Each gap appears in code as `Error::Unsupported { what }` naming the capture that
would close it, or as a `// FILL:` comment on the constant it affects.
