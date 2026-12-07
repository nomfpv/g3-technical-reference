# DVR-PATH — 60 fps recording arithmetic, and the three routes to a recorder

Scope: what a 50/60 fps analog DVR costs, where in the frame path it can attach, and what the shipped
bytes prove about each route. Grading: SPECIFIED = the quoted tool output shows it; INFERRED = names,
neighbours, or arithmetic only; UNKNOWN = needs the named command.

Source claims are `docs/source/g3-announcements.txt:NN`. Binary claims are `llvm-nm` /
`llvm-readobj -d` / `llvm-strings -t x` over `reference/goggles-backend/references/natartos-offline/`.
No code was changed to produce this.

## 0. What the source actually claims

| line | verbatim | grade |
|---|---|---|
| `:55` | `- DVR at a full 50-60 fps depending on NTSC/PAL` | SPECIFIED as a vendor claim |
| `:56` | `- Aspect ratio change 4:3/16:9` | SPECIFIED as a vendor claim |
| `:64` | `DJI osd being captured or not is now on a on/off switch in the analog camera settings bar` | SPECIFIED as a vendor claim |
| `:65` | `DVR should now be pretty solid and playbacks inside the albums menu` | SPECIFIED as a vendor claim |
| `:57` | `expect the link to cut out at literally any moment` (beta preview) | SPECIFIED |
| `:96` | `The internal storage is constantly getting filled with flight logs and usually always nearly full.` | SPECIFIED |

`:57` matters for the arithmetic: the feature shipped with a claim of continuous operation, not a
guarantee, so a DVR that drops on a 0.1% clock mismatch would not contradict the vendor's own text.

## 1. Prior art in this repo — taken as given, not re-derived

| fact | already proved in | this doc uses it for |
|---|---|---|
| The on-device frame wire is `4-byte LE length + JPEG`, `1..=4,194,304` bytes, no magic/seq/ts | `docs/FEATURE-VIDEO-PATH.md` §4 | route B cost |
| No encoder exists on the headset: 48 `stbi_*` symbols, all decode | `docs/FEATURE-VIDEO-PATH.md` §5, `docs/PLUGIN-MODULE-MAP.md` §3 | route A cost |
| `inject_thread_fn` polls a parity slot at a 16,666,666 ns `timespec`; `hook_overlay.so` replaces a whole `0x7e9000` buffer — offset 0 of `fb_shared` is the `u32` counter, the two pixel slots start at 0x40 (§5.1) | same two docs; slot arithmetic re-verified here | beat problem, OSD taxonomy |
| `screencap.bin` = one fixed `0x7e9000` readout, `O_TRUNC`, no seq/ts | `docs/FEATURE-VIDEO-PATH.md` §3 | route C ("existing recorder") |
| `/data/local/tmp` is the only device path any reference writes | `docs/PLUGIN-MODULE-MAP.md` §2 | storage location |
| `snapshot` is the only capture verb, and `protocol.rs:139-147` classifies it **not** mutating | `docs/WIRE-CONTRACT.md` §2, `protocol.rs:139-147` | DVR verb placement |
| A headset-writing verb needs typed confirm + gate + dry-run | `docs/BRICK-RISK.md` §1, `AGENTS.md:38` | DVR verb placement |
| The loader/mod lifecycle has no `dlclose`, no finalizer | `docs/PLUGIN-MODULE-MAP.md` §4 | teardown cost of every route |

New in this doc (not in any prior doc): the `fb_write.bin` frame-*load* path and its SIGURG handler
(§3.3), the `fb_receiver` write-side syscall inventory (§2.4), and the 59.94/60 beat arithmetic (§4).

## 2. Storage arithmetic

### 2.1 Bytes per frame

Rasters are the two analog ones the announcement implies, plus the panel slot the references are built
around. `1920*1080*4 = 8,294,400` = `0x7e9000` is SPECIFIED as the reference's frame unit, three ways:
`fb_receiver` `ftruncate64` to `0xFD2040` = 64 + 2 × 8,294,400; `hook_overlay.so` compares a copy
total against `cmp x0, #0x7e9, lsl #12` (0x1d5c); and `find_all_framebuffers` @0x704 accepts a
`/proc/self/maps` mapping **only** when `end - start` is exactly that (`cmp x0, #0x7e9, lsl #12`,
`ccmp w11, #0x3, #0x0, eq` @0x708, `b.le` @0x70c) — a slot of any other size is not even collected,
so 0x7e9000 is the only framebuffer size this hook can ever touch.

| format | 720×480 | 720×576 | 1920×1080 |
|---|---|---|---|
| BGRA 8-bit (4 B/px; the decode path's byte order is B,G,R,A — §5.1) | 1,382,400 | 1,658,880 | 8,294,400 |
| YUV 4:2:2 packed | 691,200 | 829,440 | 4,147,200 |
| YUV 4:2:0 planar | 518,400 | 622,080 | 3,110,400 |

### 2.2 Rate and minutes per GB — 60 fps (NTSC) and 50 fps (PAL)

`min/GB` uses 1 GB = 10^9 B; `min/GiB` uses 2^30. Seconds in brackets.

| format | 60 fps MB/s | 60 fps min/GB | 50 fps MB/s | 50 fps min/GB |
|---|---|---|---|---|
| 720×480 BGRA | 82.94 | 0.20 (12.1 s) | 69.12 | 0.24 (14.5 s) |
| 720×480 YUV 4:2:2 | 41.47 | 0.40 (24.1 s) | 34.56 | 0.48 (28.9 s) |
| 720×480 YUV 4:2:0 | 31.10 | 0.54 (32.2 s) | 25.92 | 0.64 (38.6 s) |
| 720×576 BGRA | 99.53 | 0.17 (10.0 s) | 82.94 | 0.20 (12.1 s) |
| 720×576 YUV 4:2:2 | 49.77 | 0.33 (20.1 s) | 41.47 | 0.40 (24.1 s) |
| 720×576 YUV 4:2:0 | 37.32 | 0.45 (26.8 s) | 31.10 | 0.54 (32.2 s) |
| 1920×1080 BGRA | 497.66 | 0.03 (2.0 s) | 414.72 | 0.04 (2.4 s) |
| 1920×1080 YUV 4:2:0 | 186.62 | 0.09 (5.4 s) | 155.52 | 0.11 (6.4 s) |

**Invariant worth designing around:** `720·480·60 = 720·576·50 = 20,736,000` pixels/s and
`1920·1080·4·60` scales identically — NTSC-60 and PAL-50 produce *the same byte rate* at equal
bits-per-pixel. The fps choice is not a storage knob; only the codec and bpp are.

Raw is not a candidate at any raster: 1 GB buys 2 s (1080p BGRA) to 39 s (720×480 4:2:0 at 50 fps).
Every viable route is compressed, so the table that decides the design is the encoded one:

| codec budget | MB/s | min/GB | max bytes/frame @60 (kB) | max bytes/frame @50 (kB) |
|---|---|---|---|---|
| 4 Mb/s | 0.50 | 33.3 | 8.1 | 9.8 |
| 8 Mb/s | 1.00 | 16.7 | 16.3 | 19.5 |
| 12 Mb/s | 1.50 | 11.1 | 24.4 | 29.3 |
| 20 Mb/s | 2.50 | 6.7 | 40.7 | 48.8 |
| 30 Mb/s (g3's own Mobile Bitrate ceiling, `:21`) | 3.75 | 4.4 | 61.0 | 73.2 |

MJPEG — the format route B already carries — by measured frame size at the 60 fps write clock:

| JPEG kB/frame | MB/s | min/GB | notes |
|---|---|---|---|
| 30 | 1.80 | 9.3 | 720×480 q~75 territory, INFERRED |
| 40 | 2.40 | 6.9 | |
| 80 | 4.80 | 3.5 | |
| 150 | 9.00 | 1.9 | ~1080p q~75, INFERRED |
| 4,194,304 (the wire cap) | 251.7 | 0.07 | SPECIFIED cap, `mov w0, #0x3fffff` @0x400a54 + `cmp w1, w0` @0x400a5c |

### 2.3 How this interacts with a nearly-full `/data`

| fact | grade | evidence |
|---|---|---|
| The only device path any reference touches is `/data/local/tmp/*` — written by some, **read** by one (`fb_write.bin` is opened `O_RDONLY` by `sigurg_handler`, §3.3) | SPECIFIED | `llvm-strings` path sweep over all 9 ELF: `fb_shared`, `fb_pipe`, `screencap.bin`, `fb_write.bin`, `fb_stop`, `fb_override`, `natartos.log`, `fb_receiver.log`; zero hits for `sdcard`, `/data/media`, `DCIM`, `/mnt` |
| Flight logs sit on the same partition and are "usually always nearly full" | SPECIFIED as a vendor statement | `:96` |
| An active flight log is not safe to delete | SPECIFIED as a vendor statement | `:96` |
| Nothing in the tree checks free space or durable-flushes | SPECIFIED | `llvm-nm fb_receiver \| grep -icE "statvfs\|statfs\|fsync\|..."` = `0`; `hook_overlay.so` uses 14 distinct syscalls and `statfs` (0x2b) / `fsync` (0x52) are not among them (§6, syscall histogram) |
| Total internal capacity | UNKNOWN | needs `adb shell df -h /data` |
| Bytes already consumed by logs | UNKNOWN | needs `adb shell du -sh /data/* 2>/dev/null \| sort -h \| tail` |

Consequences, in order of severity:

1. **A DVR is a co-tenant of the flight log, not a guest.** The recorder's budget is *free space at
   start*, which the vendor says is near zero. From the tables above, 100 MB buys **200 s** at 4 Mb/s
   H.264, **100 s** at 8 Mb/s, **42 s** at 40 kB MJPEG frames, and **0.2 s** of 1080p BGRA raw
   (100 MB ÷ 497.66 MB/s). A recorder that assumes a fixed partition records for seconds, not minutes.
2. **No reference can report ENOSPC.** With no `statfs` and no `fsync`, the failure is a short `write`
   and — for route A/B — a frame that silently never lands, exactly the case `frames: %u dec, %u drop`
   (`fb_receiver` 0x45f1b8, logged every 256 frames via `tst w24, #0xff` @0x400b70) would mis-report,
   because drop counts decode failures, not write failures.
3. **A truncated container is worse than no file** if route C indexes it into the albums menu
   (`:65`): the stock album app would try to play a file with no moov/mdat terminator. `O_TRUNC`
   policy (`screencap.bin`, flags `0x241` @0x1e98) makes every recording start at offset 0, so an
   ENOSPC stop leaves a valid-prefix, invalid-tail file.
4. **`/data/local/tmp` is the wrong namespace for user media.** Every existing path is `tmp`
   (SPECIFIED, above). A DVR that wants album visibility must write where the album indexes, which no
   reference names (UNKNOWN, §8 item 3).

### 2.4 Write-path preconditions no code satisfies today

| precondition | present? | evidence |
|---|---|---|
| free-space probe | no | no `statfs`/`statvfs` symbol or syscall |
| durable flush before close | no | no `fsync`/`fdatasync` |
| file rotation / segmenting | no | no `rename`, no sizing logic; `screencap.bin` is `O_TRUNC` one-shot |
| write-failure accounting | no | drop counter is decode-side only (`tst w24, #0xff` @0x400b70) |
| monotonic timestamps | **partly** | `clock_gettime` exists in both: syscall 113 in `hook_overlay.so` (`x8, #0x71` @0xbac, @0xc34) and `clock_gettime`@0x425760 in `fb_receiver`; nothing calls it for frame timing |

## 3. The three routes

| | A. write frames from the decode loop | B. tee the raw stream before decode | C. vendor / existing recorder |
|---|---|---|---|
| attach point | `fb_receiver` `main`, after the 0x7e9000 memcpy @0x400b50, before `free` @0x400b6c | `fb_receiver` `main`, after the payload read completes @0x400a8c, before `stbi__load_and_postprocess_8bit` @0x400acc | unknown; only the announcement's `:65` points at one |
| what is in hand | decoded RGBA from stb, `w7`×`w8`, byte-swapped in place @0x400af0-0x400b08 → memory order B,G,R,A (§5.1) | the exact wire bytes: `u32 LE len` in `w28` @0x400a50 + JPEG in the `malloc(0x400000)` buffer @0x40089c | — |
| new code needed | encoder + container + index + fsync + rotation | a `write()` of `4+len`, plus a container/index later | an interface nobody has documented |
| per-frame cost | 8,294,400 B copy at 1080p, 1,382,400 B at 720×480, *then* encode | one `write()` of `4+len`; ≤4,194,300 B, typically 30–150 kB | assumed free (hardware) |
| CPU | highest: no encoder exists anywhere in the tree (SPECIFIED, 0 hits for `encoder\|venc\|h264\|mpeg`) | lowest: zero transcode, no re-wrap | unknown, likely zero on the host CPU |
| clock available | none in `fb_receiver`: it blocks on `read` and has no sleep symbol | same | display-paced if tapped at `push_frame` — and skipped entirely while the overlay injector is active (§5.1) |
| fidelity | re-encodes an already-decoded, already-scaled frame: **second-generation loss** | preserves the producer's bytes verbatim: a tee file replays through `fb_receiver` unchanged | lossless by construction |
| OSD capturable | no (§5.2) | no — OSD is composited after this point | yes, if tapped post-composite |
| lifetime | dies with the stream: `read<=0` → kill child, `unlink fb_override` @0x4008fc-0x400928 | same | stock process lifetime |
| storage risk | highest (32-bit B,G,R,A pixels or freshly encoded, mid-stream) | lowest (bounded by producer bitrate) | lowest (vendor rotation) |
| verdict | most code, worst fidelity, no benefit | **only route buildable from SPECIFIED bytes** | only route that can satisfy `:65` |

### 3.1 Route A — exact insertion, and why it is the expensive one

```
  400b3c:      \tb.ne\t0x400b98 <main+0x668>        ; not exactly 1920x1080 -> aspect-fit path
  400b40:      \tmov\tx2, #0x9000
  400b4c:      \tmovk\tx2, #0x7e, lsl #16            ; 0x7e9000 = 8,294,400
  400b50:      \tbl\t0x4002b0 <.plt+0x10>            ; memcpy into the fb_shared slot
  400b64:      \tbl\t0x406f20 <__aarch64_ldadd4_rel> ; counter++ (the consumer's wakeup)
  400b6c:      \tbl\t0x41fa60 <free>                 ; x28 = the decoded buffer, freed here
```
SPECIFIED: the decoded buffer `x28` is live only between 0x400ad0 and 0x400b6c. A writer placed there
holds 8.29 MB of 32-bit pixels per frame (byte order B,G,R,A, §5.1) and must either store it (497.66 MB/s, §2.2) or encode it — and the
tree contains no encoder: `llvm-strings` over all 9 ELF for `dvr|mp4|venc|encoder|albums|h264|h265|
hevc|mpegts` returns **0** for every file, individually. Route A therefore means shipping a codec.

### 3.2 Route B — exact insertion, and why it is nearly free

```
  400a50:      \tldr\tw28, [sp, #0x78]        ; 4-byte LE length, just read
  400a54:      \tmov\tw0, #0x3fffff           ; =4194303
  400a5c:      \tcmp\tw1, w0
  400a60:      \tb.ls\t0x400a90 <main+0x560>
  400a84:      \tadd\tw26, w26, w0             ; bytes read so far
  400a88:      \tcmp\tw26, w28
  400a8c:      \tb.ge\t0x400a9c <main+0x56c>   ; whole payload resident in x21
  400acc:      \tbl\t0x406a50 <stbi__load_and_postprocess_8bit>
```
SPECIFIED: between 0x400a8c and 0x400acc the process holds `w28` bytes at `x21` — the untouched JPEG,
with the length already framed. The tee is `write(fd, &len, 4); write(fd, x21, len)`, i.e. the wire
format of `docs/FEATURE-VIDEO-PATH.md` §4 reproduced byte-for-byte, so the recording is replayable by
the same binary. Costs are timing, not code: it adds two syscalls *inside* the panel path (the frame
cannot be presented until the tee returns) and it inherits the FIFO's single-reader rule — the same
`read` loop serves the display, so a slow disk stalls the goggles, not just the recording.

### 3.3 Route C — what the references say about an existing recorder

Nothing. The per-file counts are the whole of it:

```
hook_bitmap.so       0
hook_menu.so         0
hook_overlay.so      0
hook_popen.so        0
mod_doom.so          0
mod_stream.so        0
natartos_loader.so   0
fb_receiver          0
doom_goggles         0
```
(`grep -cEi "dvr|mp4|venc|encoder|albums|h264|h265|hevc|mpegts"` per binary.)

The tree contains exactly one framebuffer→file path and exactly one file→framebuffer path, in two
different signal handlers. Only the first is a readout:

```
     85:   3170 fb_write: OK
    120:   36d0 /data/local/tmp/screencap.log
    122:   3700 /data/local/tmp/fb_override
    123:   3720 /data/local/tmp/fb_shared
    124:   3740 /data/local/tmp/fb_write.bin
    125:   3760 /data/local/tmp/screencap.bin
```
**Outbound — `screencap.bin`, SIGWINCH @0x1e98, and this one is a readout.** `sigwinch_handler` opens
`/data/local/tmp/screencap.bin` (0x3000 + 0x6d0 + 0x90) with `mov x2, #0x241`
(`O_WRONLY|O_CREAT|O_TRUNC`, mode `0x1b6`) @0x1e98, `write`s (syscall `0x40` @0x1f00) framebuffer[n] in
≤0x10000-byte chunks, closes, and requires the total to be exactly 0x7e9000 (`cmp x4, #0x7e9, lsl #12`
@0x1f20) before logging `capture: OK` (0x3478).

**Inbound — `fb_write.bin`, SIGURG @0xf90, and this one is not.** `fb_write.bin` (0x3740) is referenced
exactly once, in `sigurg_handler`, installed for signal `0x17` = 23 = SIGURG by `init_hook`
@0x3c0-0x3d4 (`add x5, x5, #0xf90` @0x3c0, `mov x0, #0x17` @0x3c4). It runs the **opposite**
direction from `screencap.bin`: it reads a 0x7e9000-byte file **into** the framebuffer and then
replicates it to every other framebuffer. The whole open/read/close/verify sequence, quoted:

```
     f98:      \tbl\t0x5e0 <find_all_framebuffers>   ; w5 = count, bail if 0 (@0xf9c)
     fa0:      \tadrp\tx1, 0x3000 <natartos_mod_init+0xc70>
     fa4:      \tadd\tx1, x1, #0x6d0                 ; base 0x36d0
     fac:      \tadd\tx1, x1, #0x70                  ; +0x70 -> 0x3740 /data/local/tmp/fb_write.bin
     fb0:      \tmov\tx0, #-0x64                     ; =-100 AT_FDCWD
     fb4:      \tmov\tx2, #0x0                       ; flags = 0 (O_RDONLY: a READ target)
     fb8:      \tmov\tx3, #0x0                       ; mode = 0
     fbc:      \tmov\tx8, #0x38                      ;=56 openat
     fc0:      \tsvc\t#0
     fc4:      \ttbnz\tw0, #0x1f, 0x1170             ; open failed -> bare return, no log
     fc8:      \tmov\tx7, #0x9000
     fdc:      \tmovk\tx7, #0x7e, lsl #16            ; x7 = 0x7e9000 wanted
     ff8:      \tldr\tx1, [x9, #0x10]                ; x9 = 0x20010 -> 0x20020 = g_framebuffers[0]
     1000:     \tcmp\tx2, #0x10, lsl #12             ; chunk = min(remaining, 0x10000)
     100c:     \tadd\tx1, x1, x3                     ; dest = framebuffer[0] + bytes so far
     1010:     \tmov\tx8, #0x3f                      ;=63 read   <-- the data syscall
     1014:     \tsvc\t#0
     1018:     \tcmp\tx0, #0x0
     101c:     \tb.gt\t0xfec                        ; x3 += bytes read, loop
     1020:     \tmov\tx0, x4
     1024:     \tmov\tx8, #0x39                      ;=57 close
     1028:     \tsvc\t#0
     102c:     \tcmp\tx3, #0x7e9, lsl #12            ; whole 0x7e9000 read?
     1030:     \tb.ne\t0x1170                       ; short file -> bare return, no log
     1048:     \tldr\tx4, [x0, x6, lsl #3]            ; then: byte-copy fb[0] -> fb[1..count-1]
     1058:     \tldrb\tw2, [x3, x1]
     105c:     \tstrb\tw2, [x4, x1]
```
SPECIFIED: flags `0` = `O_RDONLY` is *correct here* — the data moves by syscall `0x3f` (63, `read`) into
`g_framebuffers[0]`, not by `0x40` (`write`) out of it. After the read, `cmp x3, #0x7e9, lsl #12`
@0x102c gates the rest on having exactly 0x7e9000 bytes, and 0x1048-0x1074 copies framebuffer[0] into
each of the other 3-or-fewer framebuffers, 0x7e9000 bytes each. SPECIFIED: the only `0x40` in this handler
(0x115c) writes the **log line**, not pixels — `fb_write: OK` (0x3170, appended at 0x10d8) goes into
`/data/local/tmp/natartos.log` via `openat` @0x113c with flags `0x441` (`O_WRONLY|O_CREAT|O_APPEND`),
mode `0x1a4`.

So the earlier reading of this site — "writes the display out, cannot write, dead as shipped, a copy that
lost its `O_TRUNC`" — is backwards. SPECIFIED: `sigurg_handler` is a **frame loader**, the exact mirror of
`screencap.bin`: a pre-rendered 0x7e9000 frame is read off disk and pushed into every framebuffer.
`screencap.bin` holds `0x241` and `fb_write.bin` holds `0` because one writes and one reads; nothing was
dropped in copying. `fb_write: OK` **is** reachable, as soon as a file of exactly 0x7e9000 bytes exists.
It is useless as a capture and only just adequate as a player, and for reasons other than "dead": it is
one-shot and all-or-nothing (a short file returns silently with no log at all, @0x1030), it carries no
seq/ts, it re-blits the same still to every buffer rather than pacing frames, and it is driven by a
signal whose sender is not in this tree (`natartos_loader.so` exports `health_thread_fn` @0xe60 and
`g_health_signal_ptr` @0x20820, strings `health: mod signal OK`, `natartos_health_signal` — INFERRED: a
health poke is what raises it; UNKNOWN: the number it sends, settle with
`llvm-readobj -d natartos_loader.so | sed -n '/<health_thread_fn>:/,+80p'`).

Route C's supporting evidence is therefore one line of prose (`:65`) and no byte: the tree has one
full-frame **out** path (`screencap.bin`, single frame, signal-triggered, `O_TRUNC`) and one full-frame
**in** path (`fb_write.bin`), and neither is a recorder — they are mirror halves of a screenshot/logo
primitive with no container, no index and no rotation between them. Route C's cost is not code, it is
knowledge: which library, which call, which directory the album scans. Grade INFERRED that a vendor
recorder exists at all (the goggles record the O3/O4 feed today; nothing here proves the analog backend
can reach it).

## 4. The beat: 59.94 Hz source, 60 Hz write clock

NTSC's real rate is 60000/1001 = 59.940060 Hz. PAL's is exactly 50.000. Of the four source/clock
combinations, one is exact (PAL/50), one beats (NTSC/60), and two are not rates at all (NTSC/50 loses
9.94 frames/s, PAL/60 is short by 10 frames/s) — and the tree ships a constant for exactly one of them.
Note that the instruction reference quotations in this document keep `llvm-readobj`'s tab separators as `\t`.

| quantity | value |
|---|---|
| Δ between 59.940060 and 60.000000 | 0.059940 Hz |
| frames of slip per 1 s / 1 min / 10 min / 1 h | 0.060 / 3.60 / 35.96 / 215.8 |
| wall-clock time per one-frame slip | 16.683 s |
| timeline drift if pts = n/60 | 0.999 ms per second, 3.60 s per hour |

A naive frame-accurate counter — `ts = n * 16666666 ns`, or `pts = n / 60` written into a container —
asserts 36,000 frames for 10 minutes of NTSC footage when 35,964 arrived. The file then claims a
duration 0.6 s too long, and any counter that *also* enforces accuracy (`if seq != expected: drop`)
fires once per 16.683 s: 36 duplicated-or-dropped frames per 10 minutes, each a visible 16.7 ms hitch,
which is exactly the kind of artefact `:57` pre-emptively excuses.

The references make this worse in three specific ways, all SPECIFIED:

1. **The only clock constant in the tree is 60.000 Hz, hard-coded.** `hook_overlay.so` .rodata at
   0x36b0:
   ```
    36b0 00000000 00000000 2a50fe00 00000000  ........*P......
   ```
   `0x00fe502a` = 16,666,666 ns = 60.000000 Hz nominal. There is no second timespec, so PAL 50 Hz has
   no clock in the tree at all: a PAL source against this constant slips 10 frames/s, not a beat but a
   collapse.
2. **The sleep is *relative***, so the true period is 16.666666 ms **plus** the work:
   ```
       1c14:      \tmov\tx1, #0x0                // =0     ; flags = TIMER_REL
       1c18:      \tldr\tq0, [x0, #0x6b0]                  ; the 16,666,666 ns timespec
       1c1c:      \tmov\tx8, #0x65               // =101   ; clock_nanosleep
       1c20:      \tmov\tx0, x23
       1c24:      \tstr\tq0, [sp, #0x50]
       1c28:      \tsvc\t#0
   ```
   A relative 16.666666 ms sleep issued *after* the copy cannot produce 60.000 Hz — it produces
   `1/(16.666666 ms + work)`, strictly slower, and the work here is a byte-at-a-time copy
   (`ldrb w1, [x2, x0]` / `strb w1, [x3, x0]` / `cmp x0, #0x7e9, lsl #12`, @0x1d50-0x1d60) of
   8,294,400 bytes.
   INFERRED: the residual is milliseconds, i.e. tens of Hz, not 60.
3. **The counter that would be trusted reports the wrong thing.** `0x1d70-0x1d7c` increments
   `g_inject_frames` once per *copy*, not once per source frame, and the source-side counter
   (`__aarch64_ldadd4_rel` @0x400b64) is bumped by the producer. Neither is a timestamp and neither is
   monotonic (`clock_gettime` is used only for the BACK long-press, `mov x0, #0x1` @0xba8/@0xc30).

**Fix, and it is cheap:** derive pts from `CLOCK_MONOTONIC` deltas at the write site — the syscall is
already present in both binaries (§2.4) — and declare the timebase as 60000/1001 for NTSC and 50/1 for
PAL rather than counting ticks. A counter may still *detect* the mismatch, but must never *steer* it:
duplicate or drop only on a full frame of lateness (≥16.7 ms), which the beat alone never reaches
(0.999 ms/s accumulates to one frame in 16.7 s, not per frame).

## 5. Where the aspect switch and the OSD toggle belong

### 5.1 The two facts that decide both placements

**Only one aspect algorithm exists in the tree, and it letterboxes.** `fb_receiver` @0x400bbc-0x400bdc:

```
  400bb8:      \tmov\tw1, #0x44f00000         // =1156579328    ; 1920.0f
  400bbc:      \tmov\tw0, #0x44870000         // =1149698048    ; 1080.0f
  400bd0:      \tfdiv\ts1, s1, s3                             ; 1920 / src_w
  400bd4:      \tfdiv\ts0, s0, s2                             ; 1080 / src_h
  400bd8:      \tfcmpe\ts1, s0
  400bdc:      \tb.mi\t0x400cb8 <main+0x788>                  ; take the MIN ratio
```
SPECIFIED: `min(1920/w, 1080/h)` is a *uniform* scale, followed by centring
(`sub w1, w1, w10; asr w1, #1` @0x400bf8-0x400c08) — letterbox/pillarbox. It can never stretch 4:3 to
16:9. An anamorphic switch is therefore a **different scale mode**, not a parameter of this one, and
this code is reached only when the source is not exactly 1920×1080 (`b.ne` @0x400b3c) — true for every
720×480 or 720×576 analog frame.

**Two tap points exist, and they differ by exactly the compositing step.** `hook_overlay.so` exports
`duss_hal_display_push_frame` (0xdb0), which at entry bumps two counters — `adrp x5, 0x20000` +
`add x4, x5, #0x10` puts `x4` at 0x20010, so `[x4, #0x48]` is 0x20058, which `llvm-nm` names
`0000000000020058 b g_push_count`:

```
      dc8:      \tmov\tx11, x2
      dd0:      \tldr\tw3, [x4, #0x48]      ; g_push_count @0x20058
      dd4:      \tadd\tw7, w7, #0x1
      dd8:      \tstr\tw7, [x6]
      ddc:      \tadd\tw3, w3, #0x1
      de0:      \tstr\tw3, [x4, #0x48]
```
It does **not** unconditionally tail-call the real present. That counter counts *entries*, and a gate
below it decides whether anything reaches the panel at all:

```
      dfc:      \tadd\tx5, x5, #0x10
      e00:      \tldr\tw0, [x5, #0x30]      ; 0x20040 = g_inject_active
      e04:      \tcbnz\tw0, 0xe24            ; injecting -> return 0, real present SKIPPED
      e08:      \tldr\tx3, [x5, #0x58]      ; 0x20068 = g_real_push_frame
      e0c:      \tcbz\tx3, 0xe24             ; unresolved  -> return 0
      e10:      \tmov\tx2, x11
      e14:      \tmov\tw1, w10
      e18:      \tmov\tx0, x9
      e1c:      \tmov\tx16, x3
      e20:      \tbr\tx16                     ; tail-call (x0, w1, x2) unchanged
      e24:      \tmov\tw0, #0x0               ; =0
      e28:      \tret
```
SPECIFIED: whenever `g_inject_active` is non-zero — i.e. for as long as `inject_thread_fn` is feeding the
panel from `fb_shared` — this function returns 0 **without calling the real
`duss_hal_display_push_frame`**. So `g_push_count` equals "presents" only when the injector is off; with
the injector on it counts calls whose frame is thrown away, and `x0` here is the app's *candidate*
frame, discarded rather than composited. That is the single most important fact for a tap placed here.

The slot layout those two paths agree on, all SPECIFIED. `fb_shared` is a 0xFD2040-byte file = 64 + 2 ×
0x7e9000: a `u32` counter at **offset 0** and two 0x7e9000 pixel slots at 0x40 and 0x40 + 0x7e9000.
`inject_thread_fn` reads the counter with `pread64` of 4 bytes at offset 0 (`mov x2, #0x4` / `mov x3,
#0x0` @0x1cb4-0x1cb8, syscall `0x43` @0x1cbc), skips the frame when it matches the last one seen
(`ldr w1, [x5, #0x38]` = `g_inject_last_counter` @0x20048, @0x1cd4), takes `counter & 0x1` as the parity
(@0x1ce0) and prefetches `0x7e9000` bytes from file offset `0x40 + parity*0x7e9000`
(`umaddl x6, w6, w19, x1` with `x1 = #0x40` @0x1ce4-0x1cf4) into `g_framebuffers[0]`, then byte-copies
that into the other slots (@0x1d40-0x1d6c, `cmp x0, #0x7e9, lsl #12` @0x1d5c). The producer side
matches: `fb_receiver` publishes with `ldadd4` on the counter field `[x19+0x98]` (0x400b64) and memcpys
into the pixel field `[x19+0xa0] + ((counter+1) & 0x1) * 0x7e9000` (0x400b10-0x400b50); its splash
`fill_rect` writes the pixel field by the same parity formula (@0x400668-0x400698).

That function's `x0` is therefore the last buffer an app hands to the panel, and its size is fixed by
`find_all_framebuffers` (0x5e0): it scans `/proc/self/maps` (0x36f0) for `dmabuf`, parses each mapping's
hex start/end, and accepts one only when `end - start` is **exactly** 0x7e9000 (`sub x0, x0, x14`
@0x700, `cmp x0, #0x7e9, lsl #12` @0x704, `ccmp w11, #0x3, #0x0, eq` @0x708 → store at 0x834, capping
the list at four). No other size is ever collected, so every framebuffer this hook can reach is
1920×1080×4: the *size* is SPECIFIED, the channel order is not. What the order evidence says: the decode
path writes byte order **B,G,R,A** — `stbi__load_and_postprocess_8bit` with `req_comp = 4` (`mov w4,
#0x4` @0x400ab4) returns R,G,B,A and 0x400af0-0x400b08 swaps bytes 0 and 2 of each word
(`ldrb w2,[x0,#0x2]` / `ldurb w1,[x0,#-0x4]` / `sturb w2,[x0,#-0x4]` / `sturb w1,[x0,#-0x2]`), leaving
byte 3 = alpha. `doom_goggles` `DG_DrawFrame`@0x434030-0x434040 is consistent with that: `ldr w2,[x3]`
/ `orr w2, w2, #0xff000000` / `str w2,[x0],#0x4` — alpha forced into byte 3, no reorder. But
`fb_receiver`'s own splash disagrees on R/B: `fill_rect`@0x4026c0 stores its three colour bytes at
offsets 0, 1, 2 and `0xff` at 3 (`strb w5,[x0,…]` / `strb w6,[x9,#0x1]` / `strb w7,[x9,#0x2]` /
`strb w12,[x9,#0x3]` with `mov w12, #-0x1` @0x4026e0), so it is R,G,B,A by the same reading. So: alpha
last in both (an "A,B,G,R" canvas — alpha first — is contradicted by both paths), BGRA SPECIFIED for the
decode producer, and "every producer writes BGRA" downgraded to UNKNOWN for the splash. Everything
upstream of the tap — the RF decode, `fb_receiver`'s output at 0x400b50 — is **pre-composite** and
carries no stock overlay.

### 5.2 Placement

| control | belongs | why | grade |
|---|---|---|---|
| aspect 4:3 / 16:9 | (i) as **metadata at the RF decode output** — tag each frame's display aspect; or (ii) as a **stretch/letterbox selection at the final blit into the 1920×1080 slot** | It is a *scale mode*, and the only scale code in the tree (0x400bd0) implements one of the two modes. It must not be applied inside an encoder, or the file and the screen disagree. It cannot be applied in `push_frame` at all: that function moves no pixels (0xdb0-0xe28 is counters, one gate, one `br x16`). The fixed raster is enforced earlier — `find_all_framebuffers`' exact-0x7e9000 filter (@0x704) and the injector's fixed-0x7e9000 `pread64` (@0x1cf4) — so a different raster needs a different slot, not a flag. | INFERRED from SPECIFIED instruction reference |
| DJI OSD capture on/off | at the **tap selector**, resolved once at recording start: pre-composite (RF frame, no OSD) vs post-composite (`duss_hal_display_push_frame` `x0`, or the DMA-buf that `find_all_framebuffers`/`sigwinch_handler` reads via `/proc/self/maps` @0x36f0) | The DJI OSD is not in the decoder's buffers; it is composited above them. The only OSD renderer the references contain is `fb_receiver`'s own splash (`draw_text`@0x4024c4, `fill_rect`@0x4026c0, `g_font`@0x45f2a0, strings `PC STREAM`, `READY...`, `splash shown`), which is *not* DJI's OSD — so a pre-composite tap cannot produce an "OSD captured" file at all. Second constraint: this tap only sees a frame that reaches the panel when `g_inject_active` is 0 (`cbnz` @0xe04), so while the overlay injector is running it observes frames the detour then discards. | SPECIFIED that the two taps are distinct, and that the post-composite one can be suppressed; INFERRED that DJI's OSD lives in the post-composite buffer |

The consequence the toggle hides: **OSD-on forces the display-paced tap, and that tap is a `push_frame`
call, not a `push_frame` present.** The frame behind it advances once per call — at the panel's ~60 Hz
only while the injector owns the feeder (the 16,666,666 ns poll, §4), and not at all as a "present" while
`g_inject_active` is set (§5.1) — while the source runs at 59.94 or 50. So OSD-on inherits the beat *and*
drops every PAL frame it cannot fit, and OSD-off is the only setting that can be frame-accurate. Worse,
OSD-on and the overlay injector are mutually exclusive by construction: with the injector active the
detour discards the app's frame, so the only post-composite content on the panel is whatever
`fb_shared` carries, which has no stock OSD either. A DVR that wants OSD therefore has to keep the
injector off and accept the beat anyway. That is a fidelity decision, not a cosmetic
one, and it belongs in the file name or container metadata so a recording's provenance is knowable
after the fact.

### 5.3 Where a DVR verb belongs in the wire contract

`snapshot` is not a precedent to copy blindly. `protocol.rs:139-147` lists it among the non-mutating
verbs (`!matches!(Status | ModsList | PluginValidate | LogsTail | Snapshot)`) because it only pulls a
file; a DVR start/stop **writes bytes to the headset** and so falls on the other side of `AGENTS.md:38`
("typed confirmation, a dry-run output and a …") and needs the `dispatch.rs:254` gate plus a typed
confirm — the same class as `plugin.install`, not the class of `snapshot`. Two verbs, not one:
`dvr.start{seconds:u32, confirm:"start"}` and `dvr.stop{}`, with `dvr.stop` idempotent so a lost reply
cannot leave a recorder running while the UI believes it stopped.

## 6. Strings and symbols per route — support and contradiction

| route | supporting strings/symbols (verbatim) | contradicting |
|---|---|---|
| A (decode loop) | `memcpy` into `0x7e9000` @0x400b50; `clock_gettime`@0x425760 for timestamps; `frames: %u dec, %u drop`@0x45f1b8 for drop accounting | `0` hits for `encoder\|venc\|h264\|h265\|hevc\|mpegts` in all 9 ELF; `llvm-nm fb_receiver \| grep -icE "statvfs\|statfs\|fsync\|deflate\|compress\|jpeg_write\|stbi_write\|png_"` = `0`; the buffer is freed 28 bytes of code later (@0x400b6c) |
| B (raw tee) | the length is already materialised (`ldr w28,[sp,#0x78]`@0x400a50) and the payload already resident before decode (@0x400a8c); cap SPECIFIED by `mov w0, #0x3fffff`@0x400a54 + `cmp w1, w0`@0x400a5c; `input: %s (waiting for writer)`@0x45f120, `writer connected`@0x45f168 | single-reader FIFO: EOF ends the process (`read<=0` → `unlink /data/local/tmp/fb_override`) @0x4008fc-0x400928; the tee sits *inside* the panel path, so a slow disk stalls the display |
| C (vendor recorder) | none — the per-file table in §3.3 is 0 everywhere | the nearest paths are one full-frame **out**-readout, `screencap.bin` (`mov x2, #0x241` = `O_WRONLY\|O_CREAT\|O_TRUNC` @0x1e98, `write` `0x40` @0x1f00, fixed `0x7e9000` @0x1f20), and one full-frame **in**-load, `fb_write.bin` (`mov x2, #0x0` @0xfb4 = `O_RDONLY`, `read` `0x3f` @0x1010 into `g_framebuffers[0]`, `fb_write: OK`@0x3170 on a full 0x7e9000 read @0x102c). Neither is a recorder: no container, no index, no rotation, one frame per signal |
| aspect switch | `1920.0f`/`1080.0f` + `fdiv`/`fcmpe`/`b.mi` min-ratio @0x400bb8-0x400bdc; `capture: OK\|short\|no fb\|open fail` @0x3440-0x349c | there is no stretch anywhere: grep of all 9 ELF for `aspect` returns exactly one hit, `aspect_ratio_correct` in `doom_goggles` (a Doom config string), and `osd` returns exactly one, `bosdth` in `doom_goggles` (a libc/gconv artefact) |
| OSD toggle | `duss_hal_display_push_frame`@0xdb0 + entry counter `g_push_count`@0x20058 = the post-composite tap — but the real present is gated on `g_inject_active`@0x20040 and skipped while injecting (`cbnz` @0xe04 → `ret` @0xe28), so the counter is per-call, not per-present; `/proc/self/maps`@0x36f0 + `screencap.bin` = a second post-composite tap | `fb_receiver` has no OSD source: its only text path is `draw_text`/`fill_rect`/`g_font` drawing `PC STREAM`/`READY...`, and 0 hits for `ntsc`, `pal` (other than glibc `paligned_mem`/`DOCTYPE` noise), `analog`, `interlac`, `yuv`, `nv12`, `bt656` |
| frame clock / beat | the single timespec `2a50fe00` = 16,666,666 ns @0x36b0; relative-sleep flags `mov x1, #0x0` @0x1c14; `clock_gettime` CLOCK_MONOTONIC `mov x0, #0x1` @0xba8 | there is no 59.94/29.97 constant and no second rate anywhere in the 9 ELF (`grep -c "60000/1001\|29.97\|59.94"` = 0); nothing reads a source timebase |

`hook_overlay.so` syscall histogram — the whole of its kernel surface, which is why the
free-space/durability claim in §2.4 is SPECIFIED rather than assumed:

```
     30 x8, #0x38     ; 56  openat
     27 x8, #0x39     ; 57  close
     21 x8, #0x40     ; 64  write
      9 x8, #0x65     ; 101 clock_nanosleep
      5 x8, #0x3f     ; 63  read
      3 x8, #0x30     ; 48  faccessat
      2 x8, #0xe2     ; 226  (unattributed)
      2 x8, #0x71     ; 113 clock_gettime
      2 x8, #0x43     ; 67  pread64
      1 x8, #0xde     ; 222 mmap
      1 x8, #0xd7     ; 215 munmap
      1 x8, #0x86     ; 134 rt_sigaction
      1 x8, #0x2      ; 2   (unattributed; not a write path)
      1 x8, #0x1d     ; 29  ioctl
```
No `statfs` (0x2b), no `fsync` (0x52), no `ftruncate` (0x2e), no `renameat` (0x26), no `unlinkat`
(0x23) at the write site — deletion happens only through the `system()` shell string at 0x3208
(`rm -f /data/local/tmp/fb_override /data/local/tmp/fb_shared /data/local/tmp/fb_stop`). Consistent
with "one-shot readout", inconsistent with any recorder.

## 7. Recommendation, costed

| step | route | cost | gets you |
|---|---|---|---|
| 1 | B | ~2 syscalls/frame in `fb_receiver`; no new codec, no new container if the file is the wire format itself | a replayable, provably-lossless capture of every frame the goggles decoded |
| 2 | B + monotonic pts | `clock_gettime` already linked | beat-immune durations; VFR tolerated |
| 3 | A only if a container is mandatory | shipping a codec the tree does not have | album-playable files, at second-generation quality |
| 4 | C only if `:65` must be matched | discovering the interface (§8 item 3) | hardware encode + rotation + album index |

Sequence matters: step 1 produces the only artefact that can *measure* the unknowns in §8, so a
build that starts at step 3 has no ground truth to validate against.

## 8. UNKNOWNs, each with the one command that settles it

1. **Free space on `/data`, and what the flight logs hold.** `adb shell df -h /data` then
   `adb shell 'du -sh /data/* 2>/dev/null | sort -h | tail -15'`.
2. **Whether the RF backend produces 720×480 / 720×576, interlaced fields or progressive frames, and in
   which pixel format.** `llvm-strings -n 4 <analog_backend>.so | grep -iE '720|480|576|yuv|nv12|v4l2|iio|interlac'`
   over the analog plugin binary, which is not in this tree (`docs/PLUGIN-MODULE-MAP.md` §3 row 1: 0
   hits for `analog|vtx|ntsc|sdr|iio` in all 9 shipped ELF).
3. **Whether a vendor recorder exists and where the album scans.** `adb shell 'ls -l /system/lib64 | grep -i duss'`
   then `llvm-nm -D --defined-only /system/lib64/libduss*.so | grep -iE 'record|mux|venc'`; and after one
   stock recording, `adb shell 'find /data -name "*.mp4" -newer /data/local/tmp/marker'`.
4. **What the real decode-to-panel latency and max sustainable rate are** (decides whether a tee inside
   the panel path is admissible). Push 300 pre-framed JPEGs into `/data/local/tmp/fb_pipe`, then read
   `frames: %u dec, %u drop` from `/data/local/tmp/fb_receiver.log` and sample `g_inject_frames`
   (BSS 0x20044) over 10 s.
5. **What the real per-frame JPEG size is at 720×480 and 720×576**, which fixes the §2.2 MJPEG rows:
   `ls -l` the tee output of step 1 and divide by frame count.
6. **Whether `duss_hal_display_push_frame`'s `x0` is the composited frame** (decides whether the OSD
   toggle can be implemented at all). Set a breakpoint-free probe: log `w1`/`x2` from a patched
   `hook_overlay.so` for 100 calls, or `hook: installed (atomic detour)` vs `detour unavailable,
   preload-only` in `/data/local/tmp/natartos.log` plus one screenshot comparison with the OSD visible.
   Note the call is recorded even when `g_inject_active` suppresses the present (@0xe04), so a probe
   must log `g_inject_active` alongside `x0` or it cannot tell a shown frame from a discarded one.

## Corrections from review

Five findings were checked against the references with `llvm-readobj -d` (LLVM at
`/c/Program Files/LLVM/bin/`). One was a real reversal of meaning that the route analysis rested on;
three were wrong or missing mechanism; one does not apply and the check itself turned up a different
error. Nothing else in the document changed.

1. **`sigurg_handler` reads a file INTO the display; it does not write the display out** (the old
   lines 224-225). Corrected in §3.3, §6 route C row, and the §3.3 lead-in. The quoted sequence is
   `openat(AT_FDCWD, "/data/local/tmp/fb_write.bin", 0, 0)` @0xfa0-0xfc0 → `read` syscall `0x3f` @0x1010
   into `g_framebuffers[0]` (0x20020, loaded @0xff8, advanced @0x100c) → `close` `0x39` @0x1024 →
   `cmp x3, #0x7e9, lsl #12` @0x102c → byte-copy fb[0] into fb[1..count-1] @0x1048-0x1074. There is no
   `0x40` from framebuffer memory anywhere in the handler; the only `0x40` (0x115c) writes the log line
   `fb_write: OK` (0x3170) to `natartos.log` (openat @0x113c, flags `0x441`). Nothing is `mmap`ed: the
   read targets the dmabufs resolved by `find_all_framebuffers` @0xf98.
   Consequences fixed, not just the sentence: the "dead as shipped / cannot write / `fb_write: OK` is
   unreachable" verdict is inverted — it works as shipped given a 0x7e9000-byte file, and its real
   limits are one-shot, all-or-nothing, no seq/ts, no pacing. The "near-copy of `screencap.bin` that
   lost its `O_TRUNC`" claim is withdrawn: the two handlers run opposite directions, so `0x241` vs `0`
   is correct on both. The "nearest thing to a recorder … in two places" claim is withdrawn: there is
   one full-frame out-path (`screencap.bin`, SIGWINCH @0x1e98) and one full-frame in-path
   (`fb_write.bin`), and route C's verdict now reads as mirror halves of a screenshot/logo primitive
   with no container between them. Route C's own grade (INFERRED vendor recorder, no byte in the tree)
   is unchanged and now better supported.

2. **The overlay hook skips `push_frame` while injecting** — applied. §5.1 previously said the detour
   "tail-calls the real one" unconditionally. It does not: `ldr w0, [x5, #0x30]` @0xe00 reads
   `g_inject_active` @0x20040 and `cbnz w0, 0xe24` @0xe04 returns 0 without the `br x16` @0xe20.
   `g_push_count` is therefore a per-*call* counter (bumped at 0xdcc-0xde0, before the gate), not a
   per-presented-frame counter. The dependent conclusions were corrected: §5.2's OSD row, the
   "consequence the toggle hides" paragraph (OSD-on and the injector are mutually exclusive, not merely
   display-paced), the §6 OSD row, the §3 "clock available" row, and §8 item 6's probe instruction.

3. **Framebuffers exist only at exactly 0x7e9000 bytes** — applied as a missing constraint and as a new
   proof. `find_all_framebuffers` @0x5e0 scans `/proc/self/maps` (0x36f0) for `dmabuf`, parses hex
   start/end and accepts a mapping only when `end - start` is exactly 0x7e9000 (`sub x0, x0, x14`
   @0x700, `cmp x0, #0x7e9, lsl #12` @0x704, `ccmp w11, #0x3, #0x0, eq` @0x708 → store @0x834, list
   capped at four). §2.1 now uses it as a third proof of the frame unit, and §5.1 upgrades the raster
   from INFERRED to SPECIFIED by size. It also removed a false mechanism: `push_frame` does not "copy a
   fixed 0x7e9000 buffer" — it moves no pixels at all; the fixed raster is enforced by the maps filter
   and by the injector's fixed-size `pread64` (@0x1cf4).

4. **The `fb_shared` counter is at offset 0** — applied; the document asserted the 64-byte header
   arithmetic but never placed the counter. Now stated in §1 and §5.1: `u32` counter at offset 0
   (`pread64` of 4 bytes at offset 0, `mov x2, #0x4`/`mov x3, #0x0` @0x1cb4-0x1cb8, syscall `0x43`
   @0x1cbc), parity = `counter & 0x1` (@0x1ce0), pixel slots at 0x40 and 0x40+0x7e9000 (@0x1ce4-0x1cf4),
   file 0xFD2040. Producer side agrees: `fb_receiver`'s `ldadd4` @0x400b64 targets the mapping's first
   word.

5. **"Canvas words in memory as A,B,G,R"** — checked, does **not** apply as stated, and the check found
   a different error worth fixing. Both pixel paths put alpha in byte 3, so an alpha-first canvas is
   contradicted: the decode path swaps bytes 0 and 2 only (`ldrb w2,[x0,#0x2]` / `ldurb w1,[x0,#-0x4]`
   / `sturb w2,[x0,#-0x4]` / `sturb w1,[x0,#-0x2]` @0x400af0-0x400b08, `req_comp = 4` @0x400ab4), and
   `fill_rect` @0x4026c0 stores `0xff` at offset 3. What did not hold is the old §5.1 claim that BGRA is
   "what every producer writes": the decode path is SPECIFIED B,G,R,A, while `fill_rect` (the splash
   renderer) stores its three colour bytes at offsets 0/1/2 with no recoverable channel assignment, so
   it is R,G,B,A by the same reading and the two disagree on R/B. §5.1 now grades BGRA SPECIFIED for the
   decode producer and UNKNOWN for the splash, and §3/§6 no longer label the shared buffer "RGBA".
