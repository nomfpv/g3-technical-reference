# g3 replacement — corrected build plan

**Date:** 2026-12-02
**Verified against:** reference MCP `http://127.0.0.1:18746/mcp`, DB `X:\g3\g3-companion.exe`
(instance `876210665f4d`, 1130 functions, 702 unnamed)

---

## 0. Three corrections that change the project

### 0.1 The external reference report's function addresses are invalid

Every address it cites was checked against the live IDB.

| Claimed | Cited EA | Reality |
|---|---|---|
| `sub_14015096C` orchestrator (12 KB) | `0x14015096C` | **`.rdata`**, not code, not a function |
| `sub_14014E12C` staging | `0x14014E12C` | **`.rdata`**, nearest func 7015 bytes away |
| `sub_140154474` install | `0x140154474` | **`.rdata`**, nearest func 16481 bytes away |
| `sub_1401404EC` sys_perf | `0x1401404EC` | **`.rdata`**, 63399 bytes away |
| `sub_14013D124` bulk channel | `0x14013D124` | **`.rdata`**, 76655 bytes away |
| `sub_14013F030` DUML send | `0x14013F030` | **`.rdata`**, 68707 bytes away |
| `sub_140142404` DUML dispatch | `0x140142404` | **`.rdata`**, 55439 bytes away |
| `sub_14013D578` role discovery | `0x14013D578` | **`.rdata`**, 75547 bytes away |
| `sub_1401321B8` file upload | `0x1401321B8` | **`.rdata`**, 121563 bytes away |
| `sub_14014572C` file read | `0x14014572C` | **`.rdata`**, 42343 bytes away |
| `sub_14014D4C4` removal | `0x14014D4C4` | **`.rdata`**, 10191 bytes away |
| `sub_1400079F1` main | `0x1400079F1` | real, but **mid-function** (offset 1391 into `sub_140007482`) |
| `sub_14000CD2A` discovery | `0x14000CD2A` | real, but **mid-function** (offset 490 into `sub_14000CB40`) |
| `sub_140007E80` event parser | `0x140007E80` | **valid** — function start, 3719 bytes |

`.text` is `0x140001000`–`0x14003F5C0` (perm 5, R+X). `.rdata` is `0x14003F5F0`–`0x1402EA000`
(perm 4, R only). Eleven cited addresses are in read-only data.

**Consequence:** do not build on that map. Redo it from the live IDB.

### 0.2 The IDB has no data cross-references

`idautils.XrefsTo(<string>, XREF_ALL)` returns **0** for every `.rdata` string tested,
including control strings. No absolute pointers exist either:

- payload VA `0x140258C7B`: no qword-VA hit, no RVA-qword hit, no RVA-dword hit, file-wide.
- same for `/blackbox/system/sys_perf/`, `g3-upload-core`,
  `/v1/pairing/discover`, `/v1/relay/poll`, `ro.build.version.incremental`.

A local capstone linear sweep of all 252,928 bytes of `.text` recovered **2413** RIP-relative
data references to **1143** distinct targets — and **none** of them lands in the
`0x140250000`–`0x140260000` band holding the bootstrap strings, nor in the
`0x14020A000`–`0x14020C000` band holding the relay strings.

**Consequence:** string→consumer navigation does not work in this binary by any automated
route tried. The bootstrap strings sit in a region no `.text` instruction addresses
directly. Reaching the consumer requires either (a) a full recursive-descent instruction reference
with xref rebuild, or (b) dynamic instrumentation. Budget accordingly.

### 0.3 The g3 payloads are NOT inside the binary

A tar/gzip/zip/xz magic sweep over all 3,171,840 bytes finds:

- `ustar` at exactly one place: `0x00256FD3` — but at header offset `-257` the "name" is
  `ap shell text.`, i.e. this is the *literal string* `ustar` used by the tar **writer**,
  not a real archive.
- **0 gzip, 0 zip, 0 bzip2, 0 xz** occurrences.

The companion has a USTAR **builder** (`USTAR numeric overflow.`,
`Bootstrap USTAR name or link exceeds its bound.`, `Invalid bootstrap archive member.`)
and receives the archive contents over the relay. The `g3-upload-capsule` /
`g3-upload-core` payloads come from `g3.technology` at install time.

**Consequence:** no amount of implementation reference of this binary yields the g3 core or
its plugins. They are not there. The exploit strings are there; the goods are not.

---

## 1. What this means for the actual goal

Goal restated: **run my own plugins on my own Goggles 3, with no dependency on
g3.technology.**

Nothing above blocks that. But it changes the shortest path, because two assumptions
in the original plan are now false:

| Assumption | Reality |
|---|---|
| "Copy the exploit so I can root the goggles myself" | You do not need to. **Bootstrap is free.** Create a free account, pair, the core installs. Only plugins are paid. Root is $0. |
| "The core/plugins are in the binary, I can extract them" | They are not in the binary. Server-delivered. |

So the minimum viable path is:

1. **Root once, for free.** Run the stock companion against a free account. It roots the
   goggles and installs the g3 core. Nothing to clone.
2. **Build the app that replaces the server.** A DCS/DUML USB client that pushes files to
   a rooted goggles. This is the whole deliverable.
3. **Write plugins.** Against whatever the on-device loader accepts.

Step 2 is the buildable one and it needs **no** goggles to write the protocol layer.

---

## 2. Lane map (10 lanes)

Lanes 01–08 are offline (file-based). Lanes 09–10 need the reference DB (serialised, one worker)
or hardware.

| # | Lane | Input | Deliverable |
|---|---|---|---|
| 01 | DCS file-transfer protocol | strings + PE | opcode table (`vbx/vbb/vbc/vbi/vbl/vbm/vbs/vbk/vbr`), fragment state machine, MD5 verify, retransmit rules |
| 02 | DUML framing | strings + PE | frame layout, `DUML frame exceeds V1 length`, source/destination fields, dispatch result codes |
| 03 | Relay protocol | strings + JS | `/v1/relay/{start,poll,alive}` shapes, `vnd.g3.relay-chunk-v1` chunk format, command JSON |
| 04 | Bootstrap script | literals `0x140256000`–`0x140259000` | the full ordered shell script, every guard, every `exit 3` |
| 05 | USB / libusb layer | PE imports + strings | DUSS interface selection, bulk endpoints, interface claim/release, error map |
| 06 | Target gating | strings | exact `ro.product.device` / `ro.build.version.incremental` allowlist values |
| 07 | Local discovery | strings + JS | `127.0.0.1:17843` request/response, CORS/private-network headers, nonce flow |
| 08 | Embedded components | `embedded-runtime.exe`, `embedded-libusb0.dll` | what the 2.5 MB embedded runtime is and whether it is needed |
| 09 | IDB xref rebuild | reference MCP | recursive-descent disasm + xref rebuild so string→consumer works |
| 10 | On-device loader | **hardware** | what `/blackbox/upgrade/` and the plugin dir contains; what the loader verifies |

Lane 10 is blocked on a rooted Goggles 3. Everything else is not.

---

## 3. App shape (lane 08 target)

```
g3ctl/
  crates/
    g3-usb/      libusb0 bindings, device enumerate, interface claim, bulk IO
    g3-duml/     frame encode/decode, sequence numbers, ACK handling
    g3-dcs/      file push/pull state machine, fragment + MD5, progress
    g3-cli/      push <local> <remote>, pull <remote>, exec <cmd>, doctor
```

Mirrors the vendor split (`usb.bind`, `bulk.exchange`, `stock.stage.*`) without any
relay, any HTTPS, or any account.

---

## 4. Reproducing this section

```bash
python work/idamcp.py dbs                       # leases already open
python work/idamcp.py pyfile work/step01_verify_addrs.py
python work/idamcp.py pyfile work/step03_diag.py
python work/xrefscan.py                         # capstone .text sweep
python work/readout_stock.py                       # ordered .rdata string readout
```
