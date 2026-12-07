# CONFLICT-RESOLUTIONS — the nine conflicts `README-RESEARCH.md` refused to settle

Every one of the nine rows in `docs/README-RESEARCH.md` § Conflicts is decided below by opening the primary
evidence: the reference with `llvm-nm` / `llvm-readobj` / `llvm-strings`, the source file, the implementation reference, or
`docs/source/g3-announcements.txt`.



**Rule applied throughout: primary evidence is never edited.** `reference,research/**` — the references and the
implementation reference — is the evidence archive. Where a *note inside it* is wrong (e.g. `duml-frame-SPECIFIED.md`'s field
names), the correction is listed here and in the `docs/` document that consumes it, not written into the archive.

Numbering below is `README-RESEARCH.md`'s own row numbers, so 1 is "documents read vs where the evidence is" and
2 is the official firmware-allowlist grade. The nine are rows 1-9 of that table.

| # | Conflict | Verdict in one line | Row |
|---|---|---|---|
| 1 | documents read vs where the evidence is | relay is faithful; the reading list was too narrow. Four primary docs are in the tree | [1](#1--documents-read-vs-where-the-evidence-is) |
| 2 | firmware allowlist grade | **INFERRED-by-documentation** (B) — `vs/app.js` and every one of its three literals are absent from every reference | [2](#2--firmware-allowlist-grade) |
| 3 | which property is the pin | **`ro.build.version.incremental`** — the vendor compares it and never reads `display.id`; our `device.rs:99` reads the wrong property | [3](#3--which-property-is-the-pin) |
| 4 | `fb_shared` one slot vs two | **two slots** — `ftruncate 0xFD2040` = 64 + 2 × 8,294,400, and the consumer's parity pick is the second proof | [4](#4--fb_shared-one-slot-vs-two) |
| 5 | DUML ceiling and layout | **1023 B total / 1010 B payload**, and the layout is `lib.rs`'s order — src@4, dst@5, seq@6-7, flags@8, set@9, id@10 | [5](#5--duml-ceiling-and-layout) |
| 6 | `/blackbox/upgrade` staging durability | **durable** (A in grade, B's evidence) — it is the same boot-mounted filesystem the flight-log tree lives on | [6](#6--blackboxupgrade-staging-durability) |
| 7 | H.264-over-TCP vs JPEG-over-FIFO | **not a conflict** — two lanes with different owners at both ends | [7](#7--h264-over-tcp-vs-jpeg-over-fifo) |
| 8 | twelve vs thirteen commands | **thirteen** in the wire, thirteen `###` headings in `CONTRACT.md`; "twelve" is stale prose | [8](#8--twelve-vs-thirteen-wire-commands) |
| 9 | is v1 "frozen" | **not a conflict** — frozen by `AGENTS.md:40-41`, never stated in `CONTRACT.md` (`grep -c` = 0), and `FIRMWARE-PIN` cites `AGENTS.md` | [9](#9--is-contract-v1-frozen) |

---

## 1 · Documents read vs where the evidence is

| | |
|---|---|
| **Claim A** (`README-RESEARCH.md` reading list) | The nine documents `FEATURE-HINTS`, `STORAGE-MAP`, `USB-NET`, `DVR-PATH`, `FIRMWARE-PIN`, `TELEMETRY-HINTS`, `INSTALL-ORDERING`, `BRICK-RISK`, `WIRE-CONTRACT` are the scope, so every claim about the four `FEATURE-*` features is relayed, "not verified at source". |
| **Claim B** (same document, row 1, column B) | `FEATURE-VIDEO-PATH.md`, `FEATURE-CAMERA-PIP.md`, `FEATURE-FONT-ENGINE.md`, `FEATURE-MOBILE-BITRATE.md` all exist on disk and hold the primary evidence. |
| **Evidence opened** | `ls docs/` → all four present (`FEATURE-VIDEO-PATH.md 17887 B`, `FEATURE-CAMERA-PIP.md`, `FEATURE-FONT-ENGINE.md`, `FEATURE-MOBILE-BITRATE.md`). Relay spot-checked at source, three of the four:<br>• `FEATURE-CAMERA-PIP.md:48` — "Steps 5-7 each exist as a SPECIFIED mechanism; step 4 is the only step with no reference evidence" = the relayed PiP conclusion.<br>• `FEATURE-FONT-ENGINE.md:35` (row 17) — the `NC01` icon parse, `12-byte header + w*h*4`, `1 ≤ w,h ≤ 256` = the relayed "only bitmap format SPECIFIED end to end".<br>• `FEATURE-MOBILE-BITRATE.md:11-13` (rows 1-3) — the 0-hit `bitrate\|encoder\|kbps` sweep over all nine references = the relayed bitrate claim.<br>• `FEATURE-VIDEO-PATH.md:146` (Review row 9) — "True for natartos. The vendor's channel exists … Device side UNKNOWN" = the relayed H.264 answer, and it already says which end is which. |
| **Verdict** | **B.** The relay is faithful — every claim I checked at source matches the words `README-RESEARCH` uses — so nothing in the index is wrong, but the index graded its own output INFERRED while the primary documents were sitting in the tree. The four `FEATURE-*` documents are primary evidence and belong in the reading list. |
| **Correction** | `docs/README-RESEARCH.md`: add the four documents to the reading list and mark row 1 resolved. No grade changes anywhere: the relayed grades are the grades those documents give. |

## 2 · Firmware allowlist grade

| | |
|---|---|
| **Claim A** (`FEATURE-HINTS.md:59`, row 26) | `{38460, v01.00.1600, 01.00.1600}` is the bootstrap allowlist, graded **SPECIFIED**, citing `CHK:124` → `vs/app.js:2486-2490`. |
| **Claim B** (`FIRMWARE-PIN.md:93-94`, §2.3, §7.3) | the same row is **INFERRED-by-documentation**: `vs/app.js` is not in the tree, and `COMP` holds no literal from the set. |
| **Evidence opened** | `find . -name app.js` → one hit only, `reference/goggles-ui/_old-tauri/node_modules/@tauri-apps/api/app.js` (a Tauri API stub, not the g3 web bundle). `find . -type d -name vs` → no output. Literal comparison, over every candidate reference:<br>`grep -ac 38460 …` / `grep -ac '01\.00\.1600' …` → **0 / 0** in `g3-downloads/g3Companion-Windows-x64.exe`, `g3/g3-companion.exe`, `g3-downloads/recorded/current/StreamSender/StreamSender.exe`, `g3/components/embedded_50553.exe`, and `goggles-backend/references/natartos-offline/doom_goggles`. `grep -ac e3t_zv902` on `COMP` → **0**.<br>What *is* in `COMP` (`llvm-strings -t x -n 8`): `257870 [ "$(getprop ro.build.version.incremental)" = `, `257af3 ro.build.version.incremental`, `257b13 Stock build differs from the observed target.`, `257dfb Invalid stock firmware property.` — the comparison exists, its right-hand side is a NUL placeholder. `grep -ac wrong-firmware COMP` → **0**. |
| **Verdict** | **B.** The row's technical implication (a hard gate exists) is SPECIFIED. The specific claimed literals are not decidable from anything in the tree, because the only source is a file that was never captured. A grade of SPECIFIED over an absent file is the defect. |
| **Correction** | `docs/FEATURE-HINTS.md` row 26: grade `SPECIFIED` → `INFERRED-by-documentation (vs/app.js absent from this tree; 0 literal hits in COMP)`. The row's settle command is already right and stays. |
| **Still open** | the literals themselves. One capture settles it: the `vs/app.js` bundle at lines 2486-2490 (external file, absent from this tree), or one `stock.identity` exchange against an off-pin unit and read which of `0x257b13` / `0x257b5b` / `0x257dfb` appears. |

## 3 · Which property is the pin

| | |
|---|---|
| **Claim A** (`FEATURE-HINTS.md:59` row 26 and the vendor) | `ro.build.version.incremental` is the pinned property. |
| **Claim B** (`FIRMWARE-PIN.md:§2.1`, `device.rs:99`) | our shipped code reads `ro.build.display.id` and labels it "Firmware" in the UI — a different property, so the settle command answers a question the product never asks. |
| **Evidence opened** | `llvm-strings -t x -n 8 g3Companion-Windows-x64.exe \| grep -iE "firmware\|stock build\|display\.id\|incremental\|zv902"` →<br>`2526c3 firmware` · `25550b zv902 gl Ver.` · `255b63 No DUSS function returned a valid matched ZV902 stock identity.` · `257870 [ "$(getprop ro.build.version.incremental)" = ` · `257af3 ro.build.version.incremental` · `257b13 Stock build differs from the observed target.` · `257dfb Invalid stock firmware property.`<br>`grep -ac "display.id" g3Companion-Windows-x64.exe` → **0**. Our side: `integrations/toolya/device.rs:99` runs `getprop ro.build.display.id`; the field is `device.build` (`src/protocol.rs:194`), rendered as "Firmware" (`goggles-ui/src/ui/panels/overview.rs:116-118`). |
| **Verdict** | **A.** The vendor's only build comparison is on `ro.build.version.incremental`, and `ro.build.display.id` appears in none of its strings. Our code reads the wrong property — a code defect, not a documentation question. `FEATURE-HINTS` row 26's settle command was right; `FIRMWARE-PIN` §7.1 was right to call the property unknown *before* this sweep and is now answerable. |
| **Correction** | `docs/FIRMWARE-PIN.md` §7.1: split the row — the **property** is SPECIFIED `ro.build.version.incremental` (`COMP 0x257870`, `0x257af3`; `display.id` 0 hits), only the **value on the owner's unit** is UNKNOWN. `docs/README-RESEARCH.md` § What blocks us: same split in the "Which property carries the firmware pin" row. |
| **Still open** | the value, and therefore which of the three literals the pin compares against — a DJI build can carry `38460` in `incremental` and `v01.00.1600` in `display.id`, so the fix must read **both** properties on the owner's unit before the constant is written. Listed as a code change, not applied here. |

## 4 · `fb_shared`: one slot vs two

| | |
|---|---|
| **Claim A** (`contract.rs:31`, quoted by `TELEMETRY-HINTS` §3.4/§7) | `"u32-counter + 60B-pad + bgra-1920x1080 (8294464 total)"` — one slot. |
| **Claim B** (`fb_receiver 0x4005f0`, `TELEMETRY-HINTS` §7, `STORAGE-MAP` §6, `DVR-PATH` §2.1) | `ftruncate 0xFD2040` = 16,588,864 — two slots. |
| **Evidence opened** | Producer, mine:<br>`llvm-readobj -d --start-address=0x4005c0 --stop-address=0x400690 references/natartos-offline/fb_receiver`<br>&nbsp;&nbsp;`4005d0: mov w1, #0x42` … `4005e0: bl 0x426bd0 <open64>` (the `O_RDWR\|O_CREAT` open of `/data/local/tmp/fb_shared`, rodata `0x5f058`)<br>&nbsp;&nbsp;`4005f0: mov x1, #0x2040` · `4005f8: movk x1, #0xfd, lsl #16` · `4005fc: bl 0x427c10 <ftruncate64>` → **0x00FD2040**<br>&nbsp;&nbsp;`400620: bl 0x427c50 <mmap64>` (same size), `400650: stp q0, q0, [x3]` · `400658: stp q0, q0, [x3, #0x20]` (64-byte header zeroed)<br>Consumer, mine:<br>`llvm-readobj -d --start-address=0x1cb0 --stop-address=0x1d08 references/natartos-offline/hook_overlay.so`<br>&nbsp;&nbsp;`1ce0: and w6, w0, #0x1` · `1ce4: mov x1, #0x40` · `1cf0: movk x9, #0x7e, lsl #16` · `1cf4: umaddl x6, w6, w19, x1` → offset `0x40 + (counter & 1) × 0x7E9000`<br>Arithmetic: `0xFD2040` = 16,588,864 = 64 + 2 × 8,294,400. |
| **Verdict** | **B — two slots.** The producer sizes and maps two slots and the consumer selects between them by the counter's low bit; a one-slot file would make every odd counter read past EOF. `contract.rs:31`'s `8294464` is arithmetically one slot and is wrong. |
| **Correction** | `docs/TELEMETRY-HINTS.md` §7 row 1: mark resolved (two slots) and say the wrong side is a code constant. `docs/FB-WRITE-PATH.md` / `DVR-PATH` §2.1 / `STORAGE-MAP` §6 are already right and need no change. The code constant is `target/toolya-offline-src/core/src/contract.rs:31` — generated ("GENERATED by tools/gen_contract.py — DO NOT EDIT"), with copies at `transport-research/07-references/upstream/toolya/core/src/contract.rs` and `transport-research/06-build/g3ctl/vendor/toolya-core/src/contract.rs`; listed as a code change with a generator update, **not** applied here. |
| **Residue (not one of the nine)** | `doom_goggles` truncates the same file to **one** slot: `433d84: mov x1, #0x9040` · `433d8c: movk x1, #0x7e, lsl #16` → `0x7E9040` = 8,294,464. That is `TELEMETRY-HINTS` §7 row 4, still open: which producer wins depends on launch order, and nothing in either reference checks. |

## 5 · DUML ceiling and layout

| | |
|---|---|
| **Claim A** (`TELEMETRY-HINTS` §2/§7, `duml-frame-SPECIFIED.md:16-17`, `lib.rs:89-107`) | ceiling `0x3FF` = **1023** B; layout src@4, dst@5, seq@6-7, ack@8, `command_set`@9, `command_id`@10, 13-byte overhead. |
| **Claim B** (`g3-duml` crate `spec.rs:42` = `VERIFIED_MAX_FRAME_LEN = 0xFF`, `frame.rs:1-24` = `cmd_type`@2, `cmd_set`@6, `cmd_id`@7) and `WIRE-CONTRACT` §9 ("`0xFF` ceiling … flags at byte 4, source at byte 5, destination at byte 6") | 255 B and the public DJI layout. |
| **Evidence opened** | Vendor builder, `transport-research/07-references/implementation reference/device-layer-FULL.c:41337-41367`, mine:<br>`n0x3FF = *(_QWORD *)(a2 + 16) - *(_QWORD *)(a2 + 8) + 13LL;`<br>`if ( n0x3FF > 0x3FF ) { sub_140122EBC(pExceptionObject, "DUML frame exceeds V1 length"); throw … }`<br>`*(_BYTE *)*p_traits = 85;` *(=0x55)* · `*(_BYTE *)(*p_traits + 1LL) = n0x3FF;` · `*(_BYTE *)(*p_traits + 2LL) = BYTE1(n0x3FF) & 3 \| 4;`<br>`*(_BYTE *)(traits + 3) = sub_140155808((char *)*p_traits, 3u, v6);` *(v6 = 119 = 0x77)*<br>`*(_BYTE *)(*p_traits + 4LL) = *(_BYTE *)a2;` · `+ 5LL = *(_BYTE *)(a2 + 1)` · `+ 6LL = *(_BYTE *)(a2 + 2)` · `+ 7LL = *(_BYTE *)(a2 + 3)` · `+ 8LL = *(_BYTE *)(a2 + 32)` · then `+ 9 + n2 = *(_BYTE *)(a2 + n2 + 4)` for n2 < 2<br>`v9 = sub_1401557A8(…, v8 - *p_traits - 2, 0x3692u);`<br>Our encoder, `lib.rs:102-106`: `make_pkt` builds `body = [HOST, dst, seq & 0xFF, seq >> 8, ack, cmd_set, cmd_id]` with `HOST = 0x2A` (`lib.rs:70`), then `frame()` prefixes `[0x55, len, (len>>8)&3\|4, crc8]` (`:89-92`).<br>The live vector (`TELEMETRY-HINTS` §1, `contract.rs:86`): `55 0e 04 66 2a 1b 11 27 40 07 64 01 34 9d` — 14 bytes = 13 + 1 payload; byte4 `2a` = `HOST`, byte5 `1b` = `contract.rs:20`'s `target: 0x1b`, bytes 6-7 `11 27` = seq `0x2711` LE, byte8 `40` = ack, byte9 `07` = `cmd_set`, byte10 `64` = `cmd_id`.<br>The reply check, `transport-research/07-references/upstream/toolya/cli/src/usb.rs:304`: `In::Data(r) if r.len() >= 11 && r[8] == 0xC0 && r[10] == cid => break,`.<br>Crate copies: `g3ctl/crates/g3-duml/src/spec.rs:42` = `pub const VERIFIED_MAX_FRAME_LEN: usize = 0xFF;`; `transport-research/06-build/g3ctl/crates/g3-duml/src/spec.rs:46` = `pub const MAX_FRAME_LEN: usize = 0x3FF;`. |
| **Verdict** | **Ceiling A, layout A.** 1023 B total is what the vendor's own builder throws against (`> 0x3FF`), so 255 B is wrong by a factor of four. On layout: the builder's copy order fixes eight of the eleven bytes, and the two things it cannot name are settled by live behaviour — byte 8 carries `0x40` on our request and the shipping code accepts a reply only when `r[8] == 0xC0` (= `0x80 \| 0x40`, response flag plus ack), while byte 4 carries `0x2A`, toolya's own host address, which under §9's reading would be an illegal "flags" value (`0x00` request / `0x80` response). The `cmd_type`@2 shape has no support of any kind. |
| **Correction** | `docs/WIRE-CONTRACT.md` §9 and its Verification row 380: ceiling `0x3FF` (1023) with 1010 B of payload; byte 4 source, byte 5 destination, bytes 6-7 sequence (LE), byte 8 flags/ack (`0x00` request, `0x80` response, `0xC0` on the accepted reply), byte 9 `command_set`, byte 10 `command_id`, payload from 11, two-byte CRC-16 trailer. `docs/TELEMETRY-HINTS.md` §2 row 2 and §4 row 3 and §7 rows 2-3: mark resolved. `docs/README-RESEARCH.md` row 5: mark resolved. The four archive notes that carry the old naming — `transport-research/02-protocols/duml-frame-SPECIFIED.md:44-52`, `transport-research/06-build/…/g3-duml/src/spec.rs:27-31`, `g3ctl/crates/g3-duml/src/{spec.rs:42,frame.rs:1-24}`, `transport-research/02-protocols/duml-framing.md` — are listed for correction and left untouched, because they are the evidence archive. |
| **Residue** | the **address** constants, not the offsets. `g3`-side `ADDR_APP = 0xAA` (`g3ctl/crates/g3-duml/src/spec.rs:20`) has no reference behind it (its cited `devlow_all.c:20717`/`:30232` is not in the tree; `find . -name 'devlow*l'` → nothing), while `0x2A` is in the only frame that ever enabled ADB. Whether the device also accepts `0xAA` is UNKNOWN; one captured request settles it. |

## 6 · `/blackbox/upgrade` staging durability

| | |
|---|---|
| **Claim A** (`BRICK-RISK.md:123`, §2) | "UNKNOWN whether the device treats it as persistent" — graded UNKNOWN. |
| **Claim B** (`STORAGE-MAP.md:99`, §3) | "**Yes**" durable, graded INFERRED, evidence `REMOTE_STAGING_DIR` (`staging.rs:28`). |
| **Evidence opened** | Our side: `staging.rs:28` `pub const REMOTE_STAGING_DIR: &str = "/blackbox/upgrade/";`, `:24-25` `PARTIAL_SUFFIX = ".g3part"` documented "Marker for a partially transferred file".<br>Vendor side, `transport-research/07-references/implementation reference/installer.c:273` and `device-layer-FULL.c:36961`: `sub_14014AAC0(v160, "/blackbox/upgrade/g3-upload-launch", v157);` — and the script it builds is executed in the same session through `/system/bin/sh` (`installer.c:277-283`: `trap … EXIT; echo $$ > /acct/tasks \|\| exit 3; … /system/bin/sh `).<br>Resumption by name, `device-layer-FULL.c:14735-14745`: accepts `g3-upload-<name>.g3part`, length ≤ 0x80, alphabet `[a-z0-9-]` — a partial-file marker only exists if the partial outlives the transfer session.<br>Durability of the parent, `docs/source/g3-announcements.txt` (quoted at `STORAGE-MAP` §4): "The internal storage is constantly getting filled with flight logs … Rebooting will close the active log making it eligible for deletion." A log tree at `/blackbox/system/sys_perf/` whose whole function is to accumulate per-flight records, and whose reboot behaviour is worth describing to users, is on a filesystem that survives reboot. |
| **Verdict** | **Durable.** `STORAGE-MAP`'s grade is right and `BRICK-RISK`'s UNKNOWN is wrong as stated — but `STORAGE-MAP`'s *evidence* is not evidence: a Rust constant holding the vendor's path string says nothing about mounts. The proof is the neighbouring tree: `/blackbox` holds the flight-log hierarchy across boots, so a file written under `/blackbox/upgrade/` persists by the same mechanism. Two independent supports from the vendor's own bytes: it names the directory as its upgrade staging point and executes a launch script out of it, and it defines a resumable `.g3part` name shape for it. Nothing in the vendor's flow needs a reboot between stage and launch, so durability is not *relied on* — it is a property of the mount, not of their protocol. |
| **Correction** | `docs/STORAGE-MAP.md` §3 row: keep "Yes", replace the evidence with the `/blackbox/system/sys_perf/` boot-persistence argument plus `installer.c:273` / `device-layer-FULL.c:14735`. `docs/BRICK-RISK.md` §2 last row: UNKNOWN → INFERRED durable, same evidence. `docs/README-RESEARCH.md` § What blocks us row and conflicts row 6: resolved. |
| **Residue** | retention, not durability: whether the vendor deletes `g3-upload-*` after a completed or failed install (`on-device-checklist.md:184`), and whether `/blackbox` is its own partition (`STORAGE-MAP` §9.1). One bench step closes both: `mount \| grep ' /blackbox '` then `ls -l /blackbox/upgrade` before and after one reboot. |

## 7 · H.264-over-TCP vs JPEG-over-FIFO

| | |
|---|---|
| **Claim A** (`USB-NET.md` §1 rows 1-7, `FEATURE-HINTS` row 6) | PC Sim sends **1080p H.264 over TCP 9153** to the goggles; the goggles are the listener. |
| **Claim B** (`TELEMETRY-HINTS` §1 and §7, `FEATURE-HINTS` row 5) | the inbound device path we hold is a **FIFO** carrying `4-byte LE length + JPEG` into `fb_receiver`; `contract.rs:47` contradicts itself with `TCP:7777` + `ffmpeg -f mjpeg`. |
| **Evidence opened** | Vendor lane, `QS` = `g3-downloads/recorded/current/StreamSender/Quick start.txt`:<br>`:7` "PC Sim sends 1080p H.264. Camera PiP sends 320 x 180 RGB at 30 fps."<br>`:19-20` "The sender uses USB control when available and falls back to the goggles USB network."<br>`:30-31` "Defaults are 9153 for PC Sim and 9131 for Camera PiP."<br>Our lane, `references/natartos-offline/fb_receiver` (static, so the symbol table is complete):<br>`llvm-nm fb_receiver \| grep -icE ' (socket\|bind\|listen\|accept\|recvfrom\|recv\|send)$'` → **0**<br>`llvm-strings fb_receiver \| grep -cE '9153\|7777'` → **0**<br>`llvm-strings -n 6 fb_receiver` → `input: %s (waiting for writer)` (0x5f120), `writer connected` (0x5f168), `bad frame size: %u`, `frames: %u dec, %u drop`; `llvm-nm \| grep -c stbi__jpeg` → **7** (decode only).<br>Framing, `FEATURE-VIDEO-PATH.md:60-64` at `0x400a50-0x400a68` (`ldr w28,[sp,#0x78]`, `cmp w1,#0x3fffff`) — 4-byte LE length, 1..=4,194,304, then JPEG.<br>Ported chain: `mod_stream.so` string `mkfifo /data/local/tmp/fb_pipe` then `/vendor/natartos/apps/stream/fb_receiver /data/local/tmp/fb_pipe`. |
| **Verdict** | **Not a conflict — two lanes.** A is the vendor's sender and the goggles' stock decoder (its own words, a different program from anything we ship). B is our natartos reference: a FIFO, JPEG-only, no socket of any kind, no port number in it. They cannot contradict each other because no reference implements both ends of either. `README-RESEARCH`'s "treat the inbound transport as unsettled until the capture lands" is wrong: the capture is needed for the *contents* of the vendor lane (hello and frame-header bytes, already listed at `USB-NET` §7.5), not to choose between two transports. |
| **Correction** | `docs/README-RESEARCH.md` conflicts row 7: resolved as two lanes, and drop "unsettled". `docs/TELEMETRY-HINTS.md` §7 last-but-one row: same, with the owner of each end named. `docs/USB-NET.md` §1 row 7 needs no change — it is the vendor lane and says so via `QS:7`. |
| **Residue** | `contract.rs:47` asserts `"fb_receiver on device (TCP:7777 → JPEG decode → fb_shared)"` and `:57` `STREAM_PORT: u16 = 7777`; `7777` appears in no reference we hold (`fb_receiver` strings: 0 hits). That constant is unsupported and should be marked so wherever it is quoted — it is either a third lane that never shipped or a stale design note. |

## 8 · Twelve vs thirteen wire commands

| | |
|---|---|
| **Claim A** (`WIRE-CONTRACT` §2/§3, `FEATURE-MOBILE-BITRATE.md:21,74`) | **thirteen** command names. |
| **Claim B** (`FEATURE-HINTS` row 32 and §4 item 1, `STORAGE-MAP` §8 gap 2 per `README-RESEARCH`) | **twelve**. |
| **Evidence opened** | `grep -c 'serde(rename' src/protocol.rs` → **14**, and the 14th is `:241 #[serde(rename_all = "snake_case")]` on a reply struct — the command renames are `:14 status`, `:16 mods.list`, `:18 mods.set`, `:20 plugin.validate`, `:25 plugin.install`, `:33 platform.install`, `:38 platform.uninstall`, `:40 platform.recover`, `:42 safe.set`, `:44 reboot`, `:46 logs.tail`, `:48 snapshot`, `:50 adb.enable` = **13**.<br>`grep -c '^### ' goggles-backend/CONTRACT.md` → **13**: `### 1. status` (:57) … `### 11. snapshot` (:213), `### 13. platform.recover` (:225), `### 12. adb.enable` (:239).<br>The prose that says "twelve": `CONTRACT.md:3` "… and `adb.enable` as the twelfth command" and `:245` "This resolves the brief's eleven named commands versus twelve requested commands." Both are history about the brief, written before `platform.recover` became §13.<br>`STORAGE-MAP.md:275` (§8 gap 2) does **not** say twelve — it lists eleven *toolya argv* arms: "status, mods, logs, safe, push, start, install, uninstall, recover, snap, reboot — no space arm". Different layer, correctly counted. |
| **Verdict** | **A — thirteen.** The contract file and the code agree at 13; the "twelve" instances are stale prose carried forward from `CONTRACT.md`'s own introduction, and one of them (`STORAGE-MAP` §8 gap 2) was mis-attributed by `README-RESEARCH` — that row is ten-toolya-arms counting, not a command count. `FEATURE-MOBILE-BITRATE.md:74` had already caught the same thing. |
| **Correction** | `docs/FEATURE-HINTS.md:65` (row 32) "our twelve commands" → "our thirteen commands"; `:124` (§4 item 1) "We ship twelve commands" → "thirteen commands". `docs/README-RESEARCH.md:221` "twelve commands (`WIRE-CONTRACT` says thirteen)" → "thirteen commands", and drop the `STORAGE-MAP` §8 gap 2 attribution in row 8. `CONTRACT.md:3`/`:245` are left as written (historical narrative about the brief, and the contract is a trusted source document); `WIRE-CONTRACT` §10 is the place that says so. |

## 9 · Is contract v1 "frozen"?

| | |
|---|---|
| **Claim A** (`FIRMWARE-PIN` §5 shape table and §6.1) | "contract v1 is frozen", "the frozen v1 envelope has no field to ask with". |
| **Claim B** (`WIRE-CONTRACT` §10, `FEATURE-HINTS` §4 item 1) | "`C` freezes nothing: `grep -c -i frozen CONTRACT.md` returns 0. The 'v1, new fields only' rule lives in `AGENTS.md`, not in the contract itself." |
| **Evidence opened** | `grep -c -i frozen reference/goggles-backend/CONTRACT.md` → **0**. `AGENTS.md:40-41`: "The wire contract in `goggles-backend/CONTRACT.md` is version 1 and frozen. New fields only, never a breaking change." `FIRMWARE-PIN.md:§5` row's own citation for the claim reads "contract v1 is frozen, \"new fields only\" (`AGENTS.md:40-41`)". |
| **Verdict** | **Not a conflict.** Both statements are true of different objects: `CONTRACT.md` never uses the word, and `AGENTS.md` freezes v1 for our own change discipline. `FIRMWARE-PIN` cites `AGENTS.md`, not the contract, so its premise is supported and its reasoning stands. `WIRE-CONTRACT` §10's sentence is accurate and is a clarification, not a refutation. `README-RESEARCH` read A as a claim about `CONTRACT.md` and therefore manufactured the disagreement. |
| **Correction** | `docs/README-RESEARCH.md` conflicts row 9: resolved as "same rule, two documents"; nothing to change in `FIRMWARE-PIN` or `WIRE-CONTRACT`. |

---

## Document corrections applied in this pass

Mechanical only: a wrong number, a wrong grade, a wrong count, a stale "unresolved" flag. Code and the evidence
archive are untouched.

| # | Document | Change |
|---|---|---|
| 1 | `docs/README-RESEARCH.md` | Conflicts heading now says resolved and points here; every row's verdict stated; four `FEATURE-*` documents added to the reading list; `:221` twelve → thirteen; row 8's `STORAGE-MAP` §8 gap 2 attribution removed. |
| 2 | `docs/FEATURE-HINTS.md` | Row 26 grade `SPECIFIED` → `INFERRED-by-documentation`; row 32 and §4 item 1 twelve → thirteen; row 32's DUML-adjacent note untouched. |
| 3 | `docs/FIRMWARE-PIN.md` | §7.1 split: property SPECIFIED (`ro.build.version.incremental`), value UNKNOWN; §7.3 records the 0-hit sweep across five references. |
| 4 | `docs/TELEMETRY-HINTS.md` | §2 row 2 resolved (crate already corrected at `transport-research/06-build/…/spec.rs:46`); §4 row 3 ceiling; §7 rows 1, 2, 3, 5 resolved with verdicts. |
| 5 | `docs/WIRE-CONTRACT.md` | §9 rewritten to the SPECIFIED field order and the 1023-byte ceiling; Verification row for the DUML gate fields updated. |
| 6 | `docs/STORAGE-MAP.md` | §3 `/blackbox/upgrade` row: evidence replaced with the `/blackbox/system/sys_perf/` persistence argument. |
| 7 | `docs/BRICK-RISK.md` | §2 last row: UNKNOWN → INFERRED durable, with the evidence and the one bench step that closes it. |

## Code and archive corrections listed, not applied

| # | Where | Change | Why not applied |
|---|---|---|---|
| 1 | `integrations/toolya/device.rs:99` | read `ro.build.version.incremental` (and keep `display.id` beside it), per §3 | code change; needs the owner's-unit read first, since a build can differ between the two properties |
| 2 | `target/toolya-offline-src/core/src/contract.rs:31` (+ 2 vendored copies) | `8294464` → two-slot figure, per §4 | generated file ("DO NOT EDIT"); the generator `tools/gen_contract.py` must move first |
| 3 | `target/toolya-offline-src/core/src/contract.rs:47,57` | `TCP:7777` / `STREAM_PORT = 7777` marked unsupported, per §7 residue | same generated constant; and it may be a real third lane, so it needs the capture, not an edit |
| 4 | `transport-research/02-protocols/duml-frame-SPECIFIED.md:44-52` | field names at bytes 4-8 → source / destination / seq / flags, per §5 | evidence archive — never edited |
| 5 | `transport-research/06-build/g3ctl/crates/g3-duml/src/spec.rs:27-31`, `g3ctl/crates/g3-duml/src/{spec.rs:42, frame.rs:1-24}` | same field names; and delete the `0xFF` ceiling with `PUBLIC_V1` | code in the tree, outside a documentation pass; the `transport-research/06-build` copy already carries the right ceiling and the right byte order |
