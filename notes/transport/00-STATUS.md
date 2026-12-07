# 00 — Status

**2026-12-02 integration revision:** The current root/session design is
[root backend and capability sessions](01-architecture/root-backend-and-session.md).
Stage 1 reuses pinned Toolya source rather than discovering a new escalation.
The workspace now includes the pure Toolya plan adapter and capability verifier;
`g3ctl toolya-plan` is offline inspection only. Native USB/ADB execution and
the native scratch-probe transport remain unimplemented; no device was tested.
The original uploader-era snapshot below contains superseded protocol notes:
use the current brief and `02-protocols/duml-frame-SPECIFIED.md` for framing.
Host staging begin/chunk do not reach the device; commit invokes transfer.

**As of 2026-12-02.** Grades: SPECIFIED / INFERRED / UNKNOWN.

---

## 1. What the rebuild must do

A local uploader. Enumerate the Goggles 3 over USB, speak DUML for commands, speak PLB1
for bulk, push a file into the device's import directory, read back status. No relay, no
HTTPS, no account, no discovery listener.

That is the whole of `02-protocols/phase2-scope.md`, which was decided before this folder
existed and has not changed.

---

## 2. Solid ground — SPECIFIED

### 2.1 Container
- The shipped `.exe` is a self-reading launcher; the app is embedded at `0x50553`,
  stored verbatim, sha256 `484c3935…a89774`. Independently re-carved and hash-matched.
- `libusb0.dll` at `0x2BA75E`, sha256 `4f18b5d2…bc2a14`.
- Launcher CLI: `connect --server <url> [--desktop] [start]`, `--help`, `--verify`.
  `--verify` extracts and checks the runtime **without touching USB**.

### 2.2 PLB1 bulk frame
Two independent derivations agree — parser and builder.

```
0    4   "PLB1" (0x31424C50 LE)
4    1   version = 1              reject otherwise
5    1   type/role
6    2   u16 field A
8    4   u32 field B
12   4   u32 field C
16   4   u32 field D
20   2   payload_len              <= 0x300 (768)
22   2   u16 field E
24   N   payload
```
Total length must equal `payload_len + 24`.

### 2.3 DUML frame — the compared bytes
```
0    1   magic 0x55
1    1   total frame length (must equal the slice length)
4    1   flags: 0x00 request / 0x80 response
5    1   source: 0xAA app / 0x00 device
6    1   destination: 0xAA app
```
Frame ceiling **255 bytes total**. Bulk never travels this channel.

### 2.4 DUML dispatcher bounds
Timeout 1–30000 ms. Command byte must be non-zero. Logical payload ≤ 16384. Queue depth
32. Sequence = global wrapping u16. A request queued before USB is up **expires and is
not retried**.

### 2.5 USB layer
libusb-win32 **0.1.x** (`usb_init`/`usb_bulk_write`/…), not libusb-1.0. Device health via
`SetupDi*` + `CM_Get_DevNode_Status`. Async via `NtReadFile`/`NtWriteFile` + IOCP.
Interface contract for the command function: class/subclass/proto **`ff/43/01`**, exactly
one bulk IN and one bulk OUT.

### 2.6 Bootstrap script
Reassembled in full from 33 ordered fragments in `sub_14014E12C`. Exact-match gating on
`ro.product.device` and `ro.build.version.incremental`; `flight ∈ {0,1,2,3}`; `/system`
and `/vendor` must be read-only; sha256 verified before execution; single-use via an
`.once` marker and an owner-file handshake.

### 2.7 Toolchain
`g3ctl` — 4 crates, `cargo check --offline` clean, no `todo!()`, typed errors.

---

## 3. Partial — INFERRED

| Item | Status |
|---|---|
| DUML bytes 7–11 (sequence, cmd_type, cmd_set, cmd_id) | inferred from standard DJI layout |
| DUML CRC-8 (byte 3) and CRC-16 (last 2) | spans and seeds not verified |
| DUML byte 2 | length high byte, always 0 for frames ≤ 255 |
| PLB1 field **meanings** (A–E, type byte) | offsets certain, semantics inferred |
| Which daemon executes the injected filename | strong evidence for log rotation, not SPECIFIED |
| `<DEVICE>` / `<INCREMENTAL>` literal values | read at runtime, never stored |

One USB capture with a `duml.send` settles every DUML row at once.

---

## 4. Open — UNKNOWN

### 4.1 Blocks the build
- ~~**DCS stock transfer state machine.**~~ **Now specced** →
  `02-protocols/transport-primitives.md`. All eight verbs, every field, every bound,
  every error string, from `sub_14012CF90`. Still open: the transfer engine itself
  (`sub_14014A2C8`) — fragmentation, MD5, ack and lost-list handling.
- **VID/PID, interface number, endpoint addresses** for the Goggles 3. No string, GUID or
  constant survives in the binary. Needs `usbipd list`, Zadig, or `Get-PnpDevice` with a
  device attached.

### 4.2 Blocks first-contact
- Which interface carries DCS file transfer vs DUML.
- Whether the goggles require the libusb-win32 **filter** driver or accept plain WinUSB.
  `rusb` prefers WinUSB; the vendor uses the filter driver.
- The `<OWNER_TOKEN>` format and where `/tmp/g3-stock-bootstrap.owner` is written from.

### 4.3 Blocks parity, not function
- Relay JSON shapes (`network-layer-FULL.c`) — irrelevant to phase 2 by decision.
- Discovery listener details — irrelevant by decision.

---

## 5. Hardware checklist

`04-vendor-behaviour/on-device-checklist.md` has read-only commands A–G. They answer, in
order: is it rooted, what firmware, what is installed, where the plugin loader lives, what
ABI plugins use, whether signatures are checked.

**Do not run `stock.stage.*` commit paths against a device until the brick risk in that
document's warning section is read.** Staging is reversible; commit is not.

---

## 6. Lane status

| Lane | Subject | State |
|---|---|---|
| 01 | DCS stock transfer | **open — next** |
| 02 | DUML framing | done (partial, see §3) |
| 03 | Relay protocol | not needed for phase 2 |
| 04 | Bootstrap script | done, complete |
| 05 | USB / DUSS | done |
| 06 | Target gating | done |
| 07 | Local discovery | done, not needed for phase 2 |
| 08 | Embedded runtime | done — turned out to be the whole app |
| 09 | `g3ctl` scaffold | done, compiles |
| 10 | On-device checklist | done, awaiting hardware |

---

## 7. Immediate next steps

1. Spec the DCS transfer state machine from `sub_14012CF90` and implement
   `g3-dcs`. Everything else is already there.
2. Replace the `// FILL:` DUML bytes with captured values.
3. Fill in VID/PID and endpoints from one `Get-PnpDevice` readout.
4. Wire `g3-cli` end to end: enumerate → open → identify → stage → commit → read back.
