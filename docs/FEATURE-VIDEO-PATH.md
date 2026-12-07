# Frame path between a PC and the Goggles 3 over USB

Binary claims cite `llvm-nm`/`llvm-readobj`/`llvm-readobj` symbol+address; source claims cite `file:line`.
reference integrity: `sha256sum` of `mod_stream.so`, `fb_receiver`, `hook_overlay.so` equals
`references/natartos-offline/manifest.json:103`, `:34`, `:82`. Every claim below is about those shipped bytes.

## 1. What the references prove

`ls -l` + `file` over `references/natartos-offline/` (21 entries): 7 aarch64 `.so` (loader, 4 hooks, 2 mods), 2 aarch64 statically linked
executables (`fb_receiver`, `doom_goggles`), 7 JSON (6 descriptors + manifest), 1 `/system/bin/sh` script, 2 `.rgba` blobs, LICENSE, PROVENANCE.

| reference | type | video-relevant symbols / strings | grade |
|---|---|---|---|
| `mod_stream.so` | `ELF 64-bit LSB shared object, ARM aarch64, ... not stripped` | defined: `natartos_mod_init`@0x4a0, `natartos_mod_register`@0x4b0 (404 B); strings: `mkfifo /data/local/tmp/fb_pipe`, `/vendor/natartos/apps/stream/fb_receiver /data/local/tmp/fb_pipe`, `PC Stream`, `Screen share to goggles`, `/vendor/natartos/icons/natartos_icon_stream.rgba` | SPECIFIED |
| `fb_receiver` | `ELF 64-bit LSB executable, ARM aarch64, statically linked, not stripped` | `main`@0x400530; 48 `stbi_*` decode symbols (`stbi__jpeg_huff_decode`, `stbi_load_from_memory`@0x406c80); strings `input: %s (waiting for writer)`@0x45f120, `writer connected`@0x45f168, `input: stdin`@0x45f180, `bad frame size: %u`@0x45f1a0, `frames: %u dec, %u drop`@0x45f1b8, `fb_shared`@0x45f058, `fb_override`@0x45f0a8, `/dev/input/event0`@0x45f108 | SPECIFIED |
| `hook_overlay.so` | `ELF 64-bit LSB shared object, ARM aarch64, ... not stripped` | exported+defined `duss_hal_display_push_frame`@0xdb0, `ioctl`@0x2364, `natartos_mod_init`@0x2390; local `find_all_framebuffers`@0x5e0, `inject_thread_fn`@0x1bf0, `sigwinch_handler`@0x1e40, `back_watcher_thread_fn`@0xac4; BSS `g_framebuffers`@0x20020, `g_inject_last_counter`@0x20048, `g_real_push_frame`@0x20068; strings `screencap.bin`@0x3760, `fb_shared`@0x3720, `fb_override`@0x3700, `fb_stop`@0x3030, `/proc/self/maps`@0x36f0, `inject thr: start`, `push_frame: HOOK ALIVE` | SPECIFIED |
| `doom_goggles` | `ELF 64-bit LSB executable, ARM aarch64, statically linked, not stripped` | strings `/data/local/tmp/fb_shared`, `open fb_shared` — a second producer of the same buffer | SPECIFIED |
| `natartos_loader.so` | `ELF 64-bit LSB shared object, ARM aarch64` | dyn-syms only `dlsym`; strings are mod-load/health paths (`/vendor/natartos/mods`, `natartos_health_signal`) — no frame path | SPECIFIED |
| `hook_popen.so`, `hook_menu.so`, `hook_bitmap.so` | shared objects | dyn-syms `popen`, `natartos_menu_register`, `open/openat`; no frame path | SPECIFIED |
| `inject.sh` + `integrations/toolya/inject-once.sh` | `/system/bin/sh` scripts | `LD_PRELOAD=/vendor/natartos/natartos_loader.so:<each enabled .so>`, `exec /system/bin/dji_glasses -g -f` (`inject-once.sh:22-29`) — the hook must be in `dji_glasses` for any frame to reach the panel | SPECIFIED |
| `manifest.json` | JSON | `fb_receiver` → `/vendor/natartos/apps/stream/fb_receiver` mode 0755 (`:31-35`); stream mod: "Launches fb_receiver in FIFO mode with splash screen. Web or ADB client writes JPEG frames to pipe." (`:98-103`); overlay mod: "GOT-patches push_frame for frame injection (Doom/Stream), DMA-buf screencap (SIGWINCH)" (`:78`) | SPECIFIED (description corroborated by the two behavior specification below) |
| `*.json` mod descriptors, `*.rgba`, LICENSE, PROVENANCE | JSON/blobs | `{"id":"stream","type":"app"}`; `PROVENANCE.txt`: "inject.sh is replaced ... Native loader and plugin binaries are unmodified" | SPECIFIED |

## 2. PC → headset

The PC end has no reference in this tree; the nearest thing is the ADB client. Bytes leave the PC as ADB
messages over USB bulk: the ADB interface is selected by descriptor, `class 0xff && subclass 0x42 && protocol 1`
(`integrations/toolya/device.rs:93`), on VID/PID `0x2CA3/0x0020` with `EP_OUT 0x04 / EP_IN 0x85`
(`target/toolya-offline-src/core/src/lib.rs:5`), and `adb_client` 3.2.3 transports it with `rusb`, i.e.
libusb-1.0 (`adb_client-3.2.3/src/message_devices/usb/usb_transport.rs:1-8`), not the vendor's libusb-win32
(`transport-research/02-protocols/usb-duss-layer.md:20-27`). On the headset end the receiving reference is
`mod_stream.so`: its shell string removes and recreates `/data/local/tmp/fb_pipe` with `mkfifo` and launches
`fb_receiver /data/local/tmp/fb_pipe`, so the transport inside the device is a **FIFO**, not a socket — SPECIFIED by
that string and by `fb_receiver` doing `open64(argv[1], 0)`@0x400884 with no `socket`/`bind`/`listen` call in
`main`@0x400530-0x400dd0 and no `7777` string (contrast `transport-research/06-build/g3ctl/vendor/toolya-core/src/contract.rs:47`,
which asserts `TCP:7777`). `fb_receiver` then decodes JPEG and writes the panel framebuffer through
`/data/local/tmp/fb_shared`, which `hook_overlay.so` copies into the display (`inject_thread_fn`@0x1bf0). 0xdb0 is
`hook_overlay.so`'s own detour, not a vendor entry point: while `g_inject_active` is set it returns 0 without
calling the saved original, so how injected frames reach scanout is UNKNOWN (`e00`-`e28`). INFERRED: the PC tool that actually writes the FIFO
exists upstream only ("Web or ADB client", `manifest.json:99`; nothing in `goggles-backend/src`).

## 3. Headset → PC

The only reference that produces pixels is `hook_overlay.so`: `sigwinch_handler`@0x1e40 locates the framebuffer
via `find_all_framebuffers`@0x5e0 (which reads `/proc/self/maps`@0x36f0), then
`openat("/data/local/tmp/screencap.bin"@0x3760, O_WRONLY|O_CREAT|O_TRUNC, 0666)` and `write`s exactly
`0x7e9000` = 8,294,400 bytes in chunks of at most `0x10000`, then compares the total and logs to
`/data/local/tmp/screencap.log`. The PC end is the ADB `Snapshot` request: `kill -WINCH <pidof dji_glasses>`,
poll for the file, `pull` it, expect `1920*1080*4`, swap bytes 0 and 2 per pixel, save PNG
(`integrations/toolya/device.rs:189-200`; dispatch `dispatch.rs:714`, request `request::Snapshot` in
`goggles-backend/src/protocol.rs:49`). Transport between the ends is the same ADB-over-USB-bulk channel, in the
file-transfer direction (`ADBDeviceExt::pull`). It is a **one-shot pull of a fixed-size file, not a stream**: the
file is truncated on every capture and carries no header, sequence number or timestamp — SPECIFIED by the flags word
`0x241` at 0x1e98 and by the fixed `0x7e9000` length compare at 0x1f20. INFERRED: that a repeat rate high enough
to look continuous is possible at all; nothing on the device paces captures.

## 4. The wire format question

- PC → headset: **4-byte length prefix, then that many bytes of JPEG.** SPECIFIED, no symbol needed — `main`
  reads 4 bytes (`read(fd, sp+0x78+off, 4-off)`@0x4008cc, loop bound `cmp w27,#0x3`@0x4008ec), loads them as a
  32-bit little-endian length (`ldr w28,[sp,#0x78]`@0x400a50), rejects anything outside 1..=4,194,304
  (`sub w1,w28,#1; cmp w1,#0x3fffff; b.ls`@0x400a54-0x400a60, else the `bad frame size: %u` log@0x400cfc), reads
  exactly that many bytes@0x400a68-0x400a8c, and hands buffer+length to
  `stbi__load_and_postprocess_8bit(req_comp=4)`@0x400acc. There is no magic, no sequence number, no checksum and no
  timestamp on the wire; framing is the length alone. Max frame 4 MiB (`malloc 0x400000`@0x40089c bounds it).
- Inside the device: **64-byte header + two 8,294,400-byte BGRA buffers** in `/data/local/tmp/fb_shared`
  (`ftruncate(0xFD2040)`@0x4005f0, `mmap`@0x400620, buffer base and base+0x40 stored@0x400650). Offset 0 holds a
  `u32` frame counter incremented with a release atomic (`__aarch64_ldadd4_rel`@0x400b64); the consumer polls it
  with `pread64(fd,4,0)`@0x1cbc and picks `64 + (counter&1)*0x7e9000`@0x1ce0-0x1cf4. SPECIFIED.
- Headset → PC: **nothing visible** — a bare 8,294,400-byte BGRA readout, no header at all (see §3).
- Not present anywhere in these references: TCP/UDP socket, RTP/MPEG-TS, protobuf envelope.

## 5. What is missing on each end

| end | missing | evidence |
|---|---|---|
| PC | any frame source, JPEG encoder, or FIFO writer | no `stream`/`video` request in `goggles-backend/src/protocol.rs` (only `Snapshot`@49); `CONTRACT.md` has no video field; grep for `fb_pipe` finds it only inside `mod_stream.so` |
| PC | a capture loop (device stops at one frame per `WINCH`) | `dispatch.rs:714` + `device.rs:193` |
| PC | confirmation/dry-run gate for a video write, required by `AGENTS.md` | none exists because no write exists |
| headset | JPEG encoder of any kind | 48 `stbi_*` symbols, all decode; no `stbi_write*`, `jpeg_*`, `deflate`, `compress2` in `fb_receiver` |
| headset | >60 fps display update | `inject_thread_fn` sleeps a `timespec` of `tv_nsec=0x00fe502a` (16,666,666 ns) per iteration (rodata@0x36b0, `nanosleep`@0x1c1c) |
| headset | multi-writer or reconnect on the FIFO | EOF ends the process: `read<=0` → free, kill child, `unlink /data/local/tmp/fb_override`@0x4008fc-0x400928 |
| headset | sequencing for the outbound path | `screencap.bin` is `O_TRUNC` each capture, 0x1e98 |
| both | a JPEG-path rate test | nothing in the references reports wall-clock throughput |

## 6. Unknowns, ranked, with the observation that settles each

1. **Bitrate ceiling.** 1080p at 100 fps inside 40 Mb/s is 5,000,000 B/s ÷ 100 = **50,000 B per frame before
   overhead**; one raw frame is 8,294,400 B, i.e. 166× over budget, so only compressed frames fit. Overhead is
   provable and small: an ADB message header is 6×`u32` = 24 B (`adb_transport_message.rs:21-27`) and a sync DATA
   subcommand 8 B per ≤65,535 B chunk (`adb_session.rs:113`, `BUFFER_SIZE=65535`@`:18`), ≈0.06% on 50 kB.
   What is unknown is what the device sustains. Settle it: push a 5,000,000-byte blob with `ADBDeviceExt::push`
   and time it; that number ÷ 50,000 is the frames-per-second the link allows.
2. **Whether the device can decode 100 fps of 1080p JPEG.** Settle it: replay a 100-frame sequence into
   `/data/local/tmp/fb_pipe`, then `adb shell cat /data/local/tmp/fb_receiver.log` and read
   `frames: %u dec, %u drop` (printed every 256 frames, `tst w24,#0xff`@0x400b70).
3. **How many frames reach the panel.** The 60 Hz poll (16.6 ms) implies ≥40% loss at 100 fps input. Settle it:
   sample `g_inject_frames` (BSS 0x20044) over 10 s; settle the panel truth by photographing the display, since
   0xdb0 is the hook's detour rather than the vendor's own function and no reference shows what reaches scanout.
4. **Whether the length prefix is honoured across back-to-back frames on a live FIFO.** Static proof only.
   Settle it: `cat frame1.jpg.prefixed frame2.jpg.prefixed > /data/local/tmp/fb_pipe` on device and confirm
   `frames: 2 dec, 0 drop`.
5. **Which PC tool writes the FIFO today.** Settle it: search upstream natartos for `fb_pipe`, or
   `strace -f -e trace=openat,write` the client while a stream runs.
6. **The interface/endpoint set this firmware actually exposes** (ADB `ff/42/01` is asserted by code at
   `device.rs:93`, not observed). Settle it: `lsusb -v -d 2ca3:0020` (Linux) or
   `Get-PnpDevice`/`usbipd list` on Windows.
7. **Whether a non-ADB video channel exists** — `ff/43/01` carries DUSS bulk (budget `MAX_BULK_FRAME = 16*1024`,
   marked `// FILL` at `g3ctl/crates/g3-usb/src/target.rs:50`) and `ff/54/03` is claimed for `pcdisplay`
   (`transport-research/04-vendor-behaviour/related-projects.md:16`), while the DCS file channel fragments at ≤1024 B with
   per-fragment ACK (`g3-dcs/src/fragment.rs:29`) — unusable for video. Settle it: `lsusb -v`, then one
   `bulk.exchange` capture to pin the real frame ceiling.
8. **Whether reads of the `fb_shared` counter can tear a half-written frame** (write happens before the atomic
   increment@0x400b64; the consumer reads the counter then the buffer). Settle it: run 30 s at 1080p and check the
   panel for horizontal splits; a double-buffer parity probe settles it in code.

## 7. What can be built today

- `C:/src/c-modules/stream/wire.h` is an incremental framed parser (`NTW_MAGIC "NTF1"`,
  `NTW_HEADER_LEN 32`, `seq/w/h/stride/payload_len/ts_us`). It is **not** the on-device framing: it must strip its
  32-byte header and re-emit the SPECIFIED 4-byte LE length + payload, and its payload contract is raw RGBA
  (`payload_len == stride*h`, `NTW_E_STRIDE`), while `fb_receiver` only accepts JPEG — so the encoder is the one
  missing piece, not the framing.
- `c-modules/simdisp/clock.h` supplies exactly the two behaviours the path needs and lacks: a fixed-rate clock
  with `dropped`/`produced` accounting (`nt_clock_init` clamps fps to 1..=1000; `mark` credits skipped slots) and
  `stats.h` gives median/p95/mean over a 256-entry ring — the measurement that turns unknown 1 into a number.
- Headset → PC needs no new device code for a first cut: `Snapshot` already works end to end
  (`dispatch.rs:714`, `device.rs:189-200`); a video version is N captures, bounded by the 60 Hz poll and by the
  missing sequence number (§3).
- Write-side safety that already exists and applies unchanged: `device.rs:12-18` refuses anything but exactly one
  matching device, and every device command goes through `checked()` with an `__GOGGLESCTL_EXIT=` marker.

## Review

Independent pass, 2026-12-06. Same LLVM tools; `sha256sum`; sources and `adb_client-3.2.3` read with `sed -n`.

**Verdict: PASS-WITH-CORRECTIONS.** The wire format (§4) and the snapshot path (§3) are SPECIFIED as written. Wrong: the inventory counts, one address, four line cites, and the sentence saying the vendor's function presents injected frames.

| # | Body claim | Finding | Evidence (verbatim) | Grade |
|---|---|---|---|---|
| 1 | §1: "20 entries: 5 aarch64 `.so` … 6 JSON" | **21** entries, **7** `.so` (loader, 4 hooks, 2 mods), **7** JSON (6 descriptors + manifest). PLUGIN-MODULE-MAP §1 has it right | `ls -la natartos-offline` lists 21 files | SPECIFIED |
| 2 | `stbi_load_from_memory`@0x4006c80 | Extra digit | `0000000000406c80 T stbi_load_from_memory` | SPECIFIED |
| 3 | §2 "the vendor's own `duss_hal_display_push_frame`@0xdb0 presents"; §6.3 "since `duss_hal_display_push_frame` is the vendor's own function" | 0xdb0 is hook_overlay's **detour**. While `g_inject_active` is set it returns 0 and never calls the saved original. How injected frames reach scanout is UNKNOWN; `inject_ui_repaint` pokes `event0` | `e00: ldr w0, [x5, #0x30]` · `e04: cbnz w0, 0xe24` · `e24: mov w0, #0x0` · `e28: ret` | SPECIFIED |
| 4 | `request::Snapshot` in `src/protocol.rs:56`; §5 "`Snapshot`@56" | Line 56 is blank | `src/protocol.rs:49: Snapshot { out: String },` | SPECIFIED |
| 5 | §6.7 `related-projects.md:24` | The file has 19 lines; the `ff/54/03` pcdisplay row is `:16` | `wc -l` → 19 | SPECIFIED |
| 6 | §6.7 `fragment.rs:39` "fragments at ≤1024 B" | `:39` is `MAX_LOST_RANGES`. The 1024 B bound is `:29`. Also `target.rs:47` is the FILL comment; the constant is `:50` | `fragment.rs:29: pub const MAX_FRAGMENT_LEN: usize = 1024;` · `target.rs:50: pub const MAX_BULK_FRAME: usize = 16 * 1024;` | SPECIFIED |
| 7 | `manifest.json:79-84` (overlay description) | The description is on `:78` | `78  "description": "GOT-patches push_frame …"` | SPECIFIED (nit) |
| 8 | §6.1 "40 Mb/s", 100 fps | Uncited. The source is `workorders/D-plugin-platform.md:42` "1080p ≤100 fps ≤40 Mb/s" | `grep -n` | SPECIFIED |
| 9 | §4 "Not present … TCP/UDP socket"; §6.7 open | True for natartos. The vendor's channel exists: `Quick start.txt:19-20` "falls back to the goggles USB network", `:33-35` `192.168.60.1/24` plus a TCP firewall rule, `:30-31` ports 9153 (PC Sim) / 9131 (Camera PiP); announcements `:99` Live-View "over the USB network connection". The wire layout is no longer a hole: `docs/VMS2A-PROTOCOL.md` §2–§5 (16-byte hello `"VMS2"`/1920/1080/fps, one-byte `'R'`, 4-byte keepalive, LE `u32` length + untouched Annex B) | vendor docs + `StreamSender.exe` instruction reference | SPECIFIED for the sender and for the documented ports; the goggles-side process is still UNKNOWN. To settle: `adb shell 'ip addr; cat /proc/net/tcp'` during a StreamSender stream — a listener on 9153 (`:23C1`) / 9131 (`:23AB`) names the receiving process |
| 10 | §4 "two … BGRA buffers" graded SPECIFIED | Keep, but name the basis: the 0↔2 swap of decoder output is SPECIFIED (`400af0`-`400b00`); that stb_image returns R,G,B,A for `req_comp=4` is the library's convention. FEATURE-FONT-ENGINE §4.1 and FEATURE-CAMERA-PIP §4.3 call the order unknown; they mean the panel, this means fb_shared. All three should say so | `400acc: bl 0x406a50 <stbi__load_and_postprocess_8bit>` with `400ab4: mov w4, #0x4` | SPECIFIED swap · library convention INFERRED |

**Verified correct:** sha256 of `mod_stream.so` / `fb_receiver` / `hook_overlay.so` equals `manifest.json:103` / `:34` / `:82`; `natartos_mod_init` 0x4a0 and `natartos_mod_register` 0x4b0 size `0x194` (404 B); stream strings at 0x6e0/0x6f0/0x708/0x740; `main` 0x400530 size `0x8a0` (end 0x400dd0); 48 `stbi` symbols and no `stbi_write`/`png`/`inflate`/`socket`/`listen`/`accept`/`bind`; string refs 0x45f058/0x45f0a8/0x45f108/0x45f120/0x45f168/0x45f1b8 used at the stated sites; every hook_overlay address in §1 row 3 matches `llvm-nm`; `400884: bl open64` with `w1=0`; `40089c: mov x0, #0x400000`; length read 0x4008cc-0x4008ec (`cmp w27, #0x3`); `400a50: ldr w28, [sp, #0x78]` and `400a54: mov w0, #0x3fffff` … `400a60: b.ls`; payload read 0x400a68-0x400a8c; ftruncate 0xfd2040, mmap, header zeroed, base+0x40 stored at `400654`; counter at offset 0 (`400b10 ldr x1,[x0,#0x20]` · `400b14 ldr w9,[x1]`); `400b64 bl __aarch64_ldadd4_rel`; `400b70 tst w24, #0xff`; EOF → `free`, `kill(child,9)` at 0x400ce4, `unlink` fb_override at 0x400924; timespec `.rodata 36b8 2a50fe00` = 16,666,666 ns, `nanosleep` 0x1c1c; `sigwinch_handler` flags `0x241`, ≤0x10000 chunks, 0x7e9000 compare at 0x1f20; `device.rs:12-18`, `:93`, `:189-200`, `:193`, `:27-29` (`__GOGGLESCTL_EXIT=`); `src/dispatch.rs:714`; `inject-once.sh:22-29`; `toolya-offline-src/core/src/lib.rs:5`; `usb_transport.rs` imports `rusb`; ADB header 6×u32 (`adb_transport_message.rs:19-26`); `adb_session.rs:18` `BUFFER_SIZE: usize = 65535`; `contract.rs:47` `TCP:7777`; `usb-duss-layer.md:20-27`.
