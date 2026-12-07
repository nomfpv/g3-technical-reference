# VFONT · Font / OSD text — from a plugin's atlas to visible glyphs

Rewritten 2026-12-06 after an independent review failed the previous version (§`## Review` at the
bottom). Every claim below was re-checked with
`"/c/Program Files/LLVM/bin/llvm-readobj.exe" -d --no-show-raw-insn` (and `--syms`, `-s -j .rodata`,
`llvm-strings`) on `reference/goggles-backend/references/natartos-offline/`
(`hook_overlay.so`, `hook_menu.so`, `fb_receiver`, `mod_doom.so`) and by reading
`C:\src\c-modules\font\{atlas.h,atlas.c,font_mod.c}`, which is where the font code
actually lives. **SPECIFIED** = the quoted instruction or source line shows it · **INFERRED** = names,
neighbours or a proved swap say it · **UNKNOWN** = a named measurement is still missing.

Cite note: other docs reference this file as `VFONT`. `§4.4` keeps its number; the evidence rows in
`§1` are renumbered, so an old "`VFONT §1 row N`" needs the table below, not the old numbering.

## 1 · What the references prove

| # | Site (reference) | What it proves | Grade |
|---|---|---|---|
| 1 | `duss_hal_display_push_frame` `T` `0xdb0`, size `0x1e0` (`hook_overlay.so`); args preserved `dc0 mov x9,x0` · `dc4 mov w10,w1` · `dc8 mov x11,x2`; real target `e08 ldr x3,[x5,#0x58]` (=`g_real_push_frame`, `0x20068`) · `e10`–`e20` restore `x0,x1,x2` and `br x16` | The only name for handing a finished frame to the panel. It is detoured; strings `real push_frame=` `0x3530`, `hook: installed (atomic detour)` `0x35a8` | SPECIFIED symbol / INFERRED role |
| 2 | `e00 ldr w0,[x5,#0x30]` · `e04 cbnz w0,0xe24` · `e24 mov w0,#0x0` · `e28 ret`, with `x5 = 0x20010` so the load is `g_inject_active` (`0x20040`, `.bss` 4 B) | **While injection is active the detour returns 0 and never reaches the real `push_frame`** (`e08`–`e20` is bypassed). The stock frame is suppressed, so an injected frame *replaces* the view instead of being drawn over | SPECIFIED |
| 3 | `watcher_thread_fn` `0x964`: `9fc mov x8,#0x30` (48 `faccessat`) on `0x3700` · `a10 mov x8,#0x38` (56 `openat`) `O_RDONLY` on `0x3720` · `a30 str w9,[x22]` (`g_inject_fd`) · `a2c mov w1,#0x1` · `a34 str w1,[x28,#0x30]` | The flag in row 2 is set only after `/data/local/tmp/fb_override` exists and `/data/local/tmp/fb_shared` opens | SPECIFIED |
| 4 | `find_all_framebuffers` `0x5e0`; `MAPS_PATH` `0x36f0` = `/proc/self/maps`; byte compare `688 cmp w1,#0x64`/`694 #0x6d`/`6a0 #0x61`/`6ac #0x62`/`6b8 #0x75`/`6c4 #0x66` (`d m a b u f`) | Display memory is found by scanning `/proc/self/maps` for `dmabuf` lines | SPECIFIED |
| 5 | `700 sub x0,x0,x14` (end − start) · `704 cmp x0,#0x7e9,lsl#12` · `708 ccmp w11,#0x3,#0x0,eq` · `70c b.le 0x830` | **A mapping is accepted only when its size equals 0x7e9000 exactly** (1920·1080·4), and at most 4 are kept — `ccmp` sets flags from `#0x0` when the size compare was not equal, so `b.le` is only reachable for equal size *and* count ≤ 3; anything else falls through to the reject path at `0x710` | SPECIFIED |
| 6 | `g_framebuffers` `0x20020` (0x20 B = 4 pointers), `g_fb_count` `0x20010`, `g_inject_fd` `0x20000` (`d`), `g_inject_frames` `0x20044`, `g_inject_last_counter` `0x20048`, `g_inject_active` `0x20040` | Pointer array of display surfaces plus counters | SPECIFIED |
| 7 | `inject_thread_fn` `0x1bf0`: `1ca8 ldrsw x0,[x21]` · `1cb0 add x1,sp,#0x4c` · `1cb4 mov x2,#0x4` · `1cb8 mov x3,#0x0` · `1cbc mov x8,#0x43` (67 `pread64`) | **The fb_shared counter is a u32 at file offset 0** (the `x3` = 0 argument) | SPECIFIED |
| 8 | `1cc8 ldr w0,[sp,#0x4c]` · `1cd0`–`1cdc` compare with `g_inject_last_counter` then bail | A frame is reloaded only when the counter changed. No counter change ⇒ no update | SPECIFIED |
| 9 | `1ce0 and w6,w0,#0x1` · `1ce4 mov x1,#0x40` · `1cf0 movk x9,#0x7e,lsl#16` · `1cf4 umaddl x6,w6,w19,x1` | File offset of the frame = `0x40 + (counter & 1) * 0x7e9000`; the two frames alternate and are selected by counter parity | SPECIFIED |
| 10 | `1d04 ldr x1,[x5,#0x10]` (=`g_framebuffers[0]`) · `1d18 mov x8,#0x43` · `1d1c svc`; copy `1d50 ldrb w1,[x2,x0]` · `1d54 strb w1,[x3,x0]` · `1d5c cmp x0,#0x7e9,lsl#12` | The `pread64` lands **directly in fb0**; fb0 is then copied byte-for-byte into the other framebuffers. **No conversion, no destination read** — the bytes you publish are the bytes the panel gets | SPECIFIED |
| 11 | `sigurg_handler` `0xf90`: `f98 bl find_all_framebuffers` · `fb0 mov x0,#-0x64` (AT_FDCWD) · `fb4 mov x2,#0x0` (**O_RDONLY**) on `0x3740` = `/data/local/tmp/fb_write.bin` · `fb8 mov x3,#0x0` · `fbc mov x8,#0x38` (56 `openat`) · `ff8 ldr x1,[x9,#0x10]` · `1010 mov x8,#0x3f` (63 **read**) · `102c cmp x3,#0x7e9,lsl#12` · `1030 b.ne 0x1170` · `1058 ldrb`/`105c strb` | **`sigurg_handler` reads a file INTO the display.** `fb_write.bin` is opened read-only and `read` fills `g_framebuffers[0]`; only if exactly `0x7e9000` bytes arrived is fb0 mirrored into the other framebuffers and `fb_write: OK` (`0x3170`) logged. It is not a capture | SPECIFIED |
| 12 | `sigwinch_handler` `0x1e40`: `1e98 mov x2,#0x241` (O_WRONLY\|O_CREAT\|O_TRUNC) on `0x3760` = `/data/local/tmp/screencap.bin` · `1f00 mov x8,#0x40` (64 `write`) · `1f20 cmp x4,#0x7e9,lsl#12` | The capture direction is the *other* handler: display → file, exactly `0x7e9000` bytes. This is how you read the composed surface | SPECIFIED |
| 13 | `inject_ui_repaint` `0x1194`: `11a0 add x1,x1,#0xf8` (`/dev/input/event0`) · `11a4 mov x2,#0x1` (O_WRONLY) · `11ac mov x8,#0x38` · `1250 mov x2,#0x18` · `1254 mov x8,#0x40` (24-byte `input_event` writes) · `11c4 mov x8,#0x65` (101 `nanosleep`) | A repaint is forced by poking input. No draw call, glyph writer or blit API exists anywhere in the mod layer | SPECIFIED |
| 14 | `fb_receiver`: `4005f0 mov x1,#0x2040`/`4005f8 movk x1,#0xfd,lsl#16` → `ftruncate64(fd, 0xfd2040)`; `400638 add x4,x0,#0x40`; `400650 stp q0,q0,[x3]` (zeroes the 0x40 header); `400654 stp x3,x4,[x23,#0x20]`; `400b14`–`400b38` frame select; `400b64 bl 0x406f20 <__aarch64_ldadd4_rel>` | The producer side of fb_shared: file is `0xfd2040` = 64-byte header + 2 × `0x7e9000`; **counter word at offset 0** (the stored pointer pair is `{counter, frame0}` = `{map, map+0x40}`); frame `p` at `0x40 + p*0x7e9000`, published by an atomic counter increment after the copy | SPECIFIED |
| 15 | `fb_receiver` `400af0 ldrb w2,[x0,#0x2]` · `400af8 ldurb w1,[x0,#-0x4]` · `400afc sturb w2,[x0,#-0x4]` · `400b00 sturb w1,[x0,#-0x2]` | The shipped producer swaps byte 0↔2 of every stb_image pixel before writing a frame ⇒ the frame the hook consumes has **B,G,R** in bytes 0,1,2 | INFERRED (implies BGRA at the panel) |
| 16 | `hook_menu.so` `make_icon` `0x460`: `634 ldrb w2,[x4,#0x2]`/`638 strb w2,[x3]` · `63c`/`640` `src[1]→dst[1]` · `644`/`648` `src[0]→dst[2]` · `64c`/`654` `src[3]→dst[3]` | A shipped, working per-pixel path from an NC01 payload into a toolkit bitmap, with bytes 0↔2 exchanged. NC01 is `R,G,B,A`; the toolkit bitmap is `B,G,R,A` | SPECIFIED swap / INFERRED roles |
| 17 | `hook_menu.so` `inject_items` `0xa64`: `1084 cmp w0,#0x4e` · `1090 #0x43` · `109c #0x30` · `10a8 #0x31` (`NC01`); `10b0 ldp w11,w12,[sp,#0xf4]` (w @+4, h @+8); `10b4`–`10c8` `1..256`; `10cc umull`/`10dc lsl #2` (w·h·4); `11c4 bl make_icon(w,h,g_icon_buf,0,0,0)`; `g_icon_buf` `0x20070` size `0x40000` | An icon file is a 12-byte `NC01` header plus `w*h*4` bytes, 1 ≤ w,h ≤ 256, ≤ `0x40000` | SPECIFIED |
| 18 | `natartos_icon_doom.rgba`, 43276 B, `od` → `4e 43 30 31 68 00 00 00 68 00 00 00 0c 08 06 ff` | 43276 = 12 + 104·104·4; the payload is 4 bytes/pixel, last byte `0xff`. `0c 08 06 ff` is the channel-order reference used in §2 | SPECIFIED |
| 19 | `fb_receiver` `draw_text` `0x4024c4`: `402614 cmp w1,#0x77f` · `40261c`/`402620`/`402624` three `strb` · `402628 strb w9,[x16,#0x3]` · `40263c add w28,w28,#0x780` · `40265c cmp w3,#0x5`; `fill_rect` `0x4026c0` writes `402724 strb w5,[x0,…]` · `402728 strb w6,[x9,#0x1]` · `40272c strb w7,[x9,#0x2]`, called with `400684 mov w7,#0x1c` · `40068c mov w6,#0x22` · `400690 mov w5,#0x28` | A shipped text renderer for this exact surface: 1920 px/row, 4 bytes/pixel, 5-row glyph masks. Its colours are text greys and a 28/34/40 splash background — distinct but *unlabelled*, so nothing here says which byte is red | SPECIFIED |
| 20 | `mod_doom.so` `.dynsym`: `natartos_mod_init` `0x4a0` (size 8), `natartos_mod_register` `0x4b0` (size `0x194`) | A plugin is a `.so` whose exported entry the loader calls; there is no font service to register with | SPECIFIED |
| 21 | `font`, `glyph`, `typeface` — `llvm-strings -a` over `hook_overlay.so`, `hook_bitmap.so`, `hook_menu.so`, `natartos_loader.so`, `mod_doom.so`, `mod_stream.so` → **0 hits each** | Nothing in the plugin layer names a font, a glyph or a typeface. There is no font in the firmware path a plugin can reach by name | SPECIFIED absence |

## 2 · The pixel word: `0xRRGGBBAA`, which is `A,B,G,R` in memory

`atlas.h:23` is the definition the renderer implements: *"Pixels are `0xRRGGBBAA` in an unsigned int
(R in the top byte, A in the low byte)"*. The canvas is `unsigned int *` (`nt_canvas`, `atlas.h:59`),
and the target is little-endian (`llvm-readobj` header line: `hook_overlay.so: file format
elf64-littleaarch64`; the same for `hook_menu.so`, `fb_receiver`, `mod_doom.so`). So the word's bit
fields and the bytes they occupy are not the same thing:

| word bits | channel | byte index in memory |
|---|---|---|
| 31–24 | R | **3** |
| 23–16 | G | **2** |
| 15–8 | B | **1** |
| 7–0 | A | **0** |

**Canvas memory, ascending, is `A, B, G, R`.** Not `RGBA`, not `BGRA`. This one line invalidates the
old document's headline claim: a `nt_canvas` is *not* byte-compatible with an `NC01` payload, whose
bytes are `R,G,B,A` (row 18: `0c 08 06 ff`). Serialising needs a per-pixel **byte reverse**
`f[i] = c[3-i]`, and writing a canvas into a panel frame needs a **rotate** `d[i] = c[(i+1)&3]`
(because the panel reads `B,G,R,A`, rows 15–16). Neither is a `memcpy`.

**Alpha semantics** (`atlas.h:25`–`27`, `atlas.c:189`–`191`): coverage `cov` is 1 byte/pixel;
`k = (cov * colour_alpha + 127) / 255`. Colour channels move toward the text colour —
`mix(s,d,a) = (s*a + d*(255-a) + 127)/255` on R, G and B independently — and the alpha field
composites "over" with source alpha 255, `al = mix(255, dst_a, k)`, i.e. canvas alpha only ever moves
*toward* 255. `k == 0` leaves the pixel **exactly** untouched (`atlas.c:191 if (k) dst[dx] = ...`), and
`colour_alpha == 0` skips the glyph. Text is therefore a mask over whatever the canvas already held —
which is the behaviour a font plugin wants over video, and the reason a canvas must be pre-filled
before `nt_text` is meaningful.

**Trap worth naming:** a white glyph is `0xFFFFFFFF`, which is byte-order invariant, and
opaque-black `0x000000FF` only moves the `0xff`. A test that draws white text cannot detect the byte
order; that is exactly how "yes, to the NC01 file, exactly" survived until review.

**The panel side.** `make_icon`'s swap (row 16) and `fb_receiver`'s stb_image swap (row 15) both
exchange bytes 0 and 2, which only makes sense if the display surface is `B,G,R,A` in memory
(word `0xAARRGGBB`). Graded INFERRED: two independent shipped swaps agree, and `device.rs`'s host
snapshot does `pixel.swap(0,2)` for the same reason, but no reference states the layout in bytes.
Unknown 4.1 settles it.

## 3 · The exact path a frame takes

Precondition: `find_all_framebuffers` must return ≥ 1 buffer, i.e. at least one `/proc/self/maps`
`dmabuf` mapping of size **exactly** `0x7e9000` (row 5). A 1280×720 mapping, or a padded 1920-wide
mapping, is not accepted and the injection path degrades to nothing (`1dc0`–`1dcc`: if
`g_fb_count == 0` re-scan and loop).

1. **A producer writes `/data/local/tmp/fb_shared`** (row 14): `ftruncate64(fd, 0xfd2040)`, `mmap`,
   zero the 64-byte header; `u32 counter` at file offset **0**; frame `p` at `0x40 + p*0x7e9000`.
   `fb_receiver` refuses a frame that is not exactly 1920×1080 (`400b24 cmp w7,#0x780` ·
   `400b2c ccmp w8,#1080`) and writes frame `(counter+1) & 1` (`400b14`–`400b38`), *then* publishes by
   atomically incrementing the counter (`400b64 bl 0x406f20 <__aarch64_ldadd4_rel>`). Publish order is
   therefore write-then-bump: a reader that sees counter `C` can rely on frame `C & 1` being complete.
2. **The watcher opens it.** `watcher_thread_fn` polls twice a second (`970 ldr q0,[x0,#0x650]`
   reads the `timespec` at `0x3650` — `0065cd1d` = 500 000 000 ns — which `9b4` stores at `sp+0x80`,
   then `9d8 mov x8,#0x65` + `9dc svc` is the `nanosleep`):
   `faccessat("/data/local/tmp/fb_override")` → if absent it keeps waiting
   (`a04 cbnz x0,0x9d0`); when present it `openat("/data/local/tmp/fb_shared", O_RDONLY)`, stores the
   fd in `g_inject_fd`, sets `g_inject_active = 1` (`a34`) and logs
   `watcher: fb_shared opened, starting inject` (`0x30a0`).
3. **The overlay hook is now a replacement, not an overlay.** From that instant the detour in row 2
   returns `0` and the vendor's own `push_frame` is never called. Whatever the plugin writes into the
   dma-buf *is* the picture; the flight view is not underneath it.
4. **The consumer thread copies frames in.** `inject_thread_fn` (`0x1bf0`) polls at ~60 Hz — the
   `timespec` at `0x36b0` reads `2a50fe00` (`00fe502a` LE) = 16 666 666 ns: `1c18 ldr q0,[x0,#0x6b0]`,
   `1c1c mov x8,#0x65`, `1c24 str q0,[sp,#0x50]`, `1c28 svc` — and each pass does
   `pread64(fd, 4 B, offset 0)` for the counter (row 7); if the value is `0` or equals
   `g_inject_last_counter`, it does nothing (row 8). Otherwise it records the counter, computes the frame offset from the parity
   (row 9), `pread64`s `0x7e9000` bytes **straight into `g_framebuffers[0]`**, byte-copies fb0 into
   every other framebuffer (row 10) and increments `g_inject_frames` (`1d74`–`1d7c`).
5. **A repaint is forced** through `/dev/input/event0` (row 13) so the vendor UI redraws its chrome.
   It does not (and cannot) push the vendor's frame, because of step 3.
6. **The panel shows the injected bytes unchanged.** There is no composer between step 4 and the
   dma-buf: the `pread64` lands in fb0 and a `ldrb`/`strb` loop mirrors it. Whatever byte order,
   stride or alpha you publish is what is scanned out.
7. **Reading back what the panel holds** uses a different signal: `sigwinch_handler` writes exactly
   `0x7e9000` bytes of a framebuffer to `/data/local/tmp/screencap.bin` (row 12).
   `sigurg_handler` is the *opposite* direction — it feeds `/data/local/tmp/fb_write.bin` **into** the
   display (row 11), and only when the file is exactly `0x7e9000` bytes; a short file leaves fb0
   partly overwritten and mirrors nothing.

Steps 3–4 are what the previous version got wrong in three separate ways: it read the data direction
backwards for step 7's `sigurg` path, assumed the flight view was live underneath (§ old step 5), and
described the fb_shared header as a generic 64-byte block with the counter somewhere else.

## 4 · The unknowns that decide a font feature, ranked

1. **Channel order of the composed surface.** Settles whether a renderer writes straight into the
   frame or converts. Current evidence says `B,G,R,A` (rows 15–16, INFERRED). Settles it:
   `kill -WINCH $(pidof dji_glasses)`, pull `/data/local/tmp/screencap.bin`, compare the 4 bytes under
   a menu icon with that icon's `NC01` pixel `0c 08 06 ff` — `0c 08 06` means the surface matches an
   RGBA file, `06 08 0c` means bytes 0 and 2 are exchanged.
2. **What byte 3 means at the panel — alpha, or padding that must be `0xff`.** Decides whether canvas
   alpha (which only rises toward 255) can be left in place. Settles it: inject one frame through
   `fb_shared` holding a `(0,0,0,0x80)` pixel beside a known colour, `screencap`, read that pixel.
3. **Does a written surface survive to the next push?** `push_frame` does not run while injection is
   active, so the answer only matters after `fb_override` is removed. Settles it: draw a marker into
   the map, `usleep 500000`, `kill -WINCH`, look for the marker in `screencap.bin`.
4. **Can the toolkit be given a font?** Decides whether *stock* OSD glyphs can be replaced rather than
   overpainted. The vendor ships this capability — announcements `:21`: *"The custom fonts plugin
   changes the O3/O4 OSD font glyphs and comes bundled with sneakyFPVs fonts"* — but no reference names
   a font resource (row 21). Settles it: `adb shell 'strings /system/bin/dji_glasses
   /vendor/lib64/*.so | grep -E "EwFont|ResourcesFont|__vmt_.*Font"'`; a name means `dlsym` can reach
   the font object, nothing means bitmap and string objects only.
5. **How often `duss_hal_display_push_frame` runs.** `g_push_count` (`0x20058`) exists but no rate does.
   Settles it: read the counter twice, one second apart, from a second mod.

## 5 · The atlas: `NTA1` bytes → a canvas of `0xRRGGBBAA` words

The parser is real and multi-row — this section matches `c-modules/font/atlas.h` and `atlas.c`, not an
older single-row sketch.

Header, 16 bytes, all `u16` little-endian (`atlas.h:3`–`11`, `docs/FORMATS.md §1`):

| off | field | rule |
|---|---|---|
| 0 | magic | `NTA1` |
| 4 | `width` | > 0, atlas width in pixels |
| 6 | `height` | > 0 |
| 8 | `cell_w` | > 0, ≤ `width` |
| 10 | `cell_h` | > 0, ≤ `height` |
| 12 | `first` | codepoint of glyph 0 |
| 14 | `count` | > 0; glyph `i` is codepoint `first + i` |
| 16 | coverage | `16 + width*height` bytes total file length, 1 byte/pixel, `stride = width` |

**Grid, not a strip.** `cells_per_row = width / cell_w` (≥ 1), `rows = ceil(count / cells_per_row)`,
and the grid must fit: `rows * cell_h ≤ height` (`atlas.c:19`–`34 grid_layout`). Glyph `i` sits at
`x = (i % cells_per_row) * cell_w`, `y = (i / cells_per_row) * cell_h`, offset
`row*cell_h*stride + col*cell_w` (`atlas.c:103`–`110 glyph_offset`). Unused cells in the last row and
unused bitmap rows below the grid are padding. A single-row atlas is just `rows == 1`
(`height == cell_h`). **Exact length: `16 + width*height` bytes** — longer or shorter is `NT_E_LENGTH`.

Errors are distinct and nothing is drawn on failure: `NT_E_NULL -1`, `NT_E_SHORT -2`, `NT_E_MAGIC -3`,
`NT_E_WIDTH -4`, `NT_E_HEIGHT -5`, `NT_E_CELL -6`, `NT_E_COUNT -7`, `NT_E_SPAN -8`, `NT_E_CELL_H -9`,
`NT_E_LENGTH -10`, `NT_E_SCALE -11`, `NT_E_RANGE -12`, `NT_E_ATLAS -13` (`atlas.h:37`–`49`).
`nt_text` returns the total advance (`== nt_text_width`) or a negative code. One byte per codepoint —
there is no UTF-8 decoding, so a `0x80+` byte is a codepoint index, not a multi-byte lead.

The parser is exercised, not just described. `.\build.ps1 -Name test_font -Src font\atlas_test.c
-Extra font\atlas.c -Include font -Host64 -Exe` then `.\out\test_font.exe` → `9/9 cases passed`,
including `PASS 8 multi-row grid parses and renders   expected 3 actual 3  (3 glyph count, 21 checks)`
and `PASS 9 multi-row grid bounds rejected   expected 0 actual 0  (hand-built span draws nothing, 7
checks)`. Multi-row atlases are the tested case, not an aspiration.

`font_mod.c` is the working target-side wrapper: `font_mod_init(const unsigned char *atlas_bytes,
unsigned long len)` copies at most 64 KiB into static storage, parses, and renders into a **static
320×240** word canvas, returning `nt_text`'s advance or an `NT_E_*` code (and filling opaque black on
failure). Note `font_mod_init` is a library entry, **not** the plugin ABI — a plugin's exported
`natartos_mod_init(void *(*resolve)(void *, const char *))` (row 20) is what the loader calls, and it
has to carry the atlas itself: an embedded `const` array in `.rodata`, or a file it opens (the
`hook_bitmap.so` pattern). There is no font service to ask the firmware for (row 21).

## 6 · From canvas to a carrier — what actually fits

| Carrier | Bytes the consumer expects | Conversion from a canvas word | Limit | Grade |
|---|---|---|---|---|
| `NC01` icon file read by `hook_menu.so` | 12-byte header `NC01`,`u32 w`,`u32 h` + `w*h*4` in **R,G,B,A** (rows 17–18) | per-pixel **byte reverse** `c[3-i]` | w,h ≤ 256, `w*h*4 ≤ 0x40000`, no padding | SPECIFIED limit / conversion derived from row 18 + `atlas.h:23` |
| Toolkit bitmap via `make_icon` | after the swap: **B,G,R,A** (row 16) | byte **rotate** `c[(i+1)&3]` if you feed the bitmap directly; feeding an `NC01` file gets the R↔B exchange for free | dims 1..256, default 64×48 | SPECIFIED swap / INFERRED roles |
| `fb_shared` frame | `0x7e9000` bytes of **B,G,R,A** (rows 14–15, INFERRED) | byte **rotate** `c[(i+1)&3]` | exactly `0xfd2040` file: counter @0, frame @`0x40`/`0x7e9040` | SPECIFIED layout / INFERRED order |
| stock OSD string | UTF-8/Ansi string object handed to `EwNewStringAnsi` | none — the vendor rasterises with its own font | — | SPECIFIED that it is strings, not pixels |

A 1920×1080 word canvas is `1920*1080*4 = 8,294,400 = 0x7e9000` bytes of `.bss` — exactly one frame.
So "render into a canvas, rotate into the mapped frame" costs one full-frame buffer, and the rotate is
the only thing that stands between `nt_text` output and readable glyphs.

## 7 · What has to be true for a font to appear

1. **The plugin carries the atlas.** No font exists on the device that a mod can reach by name (row
   21); the bytes must ship in the plugin or be opened by it.
2. **The atlas parses.** 16-byte `NTA1` header, grid fits (`rows * cell_h ≤ height`), file length
   exactly `16 + width*height`, `cell_w ≤ width`. Anything else returns a distinct `NT_E_*` and draws
   nothing.
3. **The plugin owns a canvas** (caller-owned `unsigned int *`) and pre-fills it, because `k == 0`
   leaves pixels untouched and alpha only rises toward 255.
4. **The pixels are converted for the carrier**: reverse for `NC01`, rotate for the panel frame. A
   straight `memcpy` of canvas words shows glyphs with R and B exchanged and the panel's alpha byte
   taken from canvas red.
5. **A display surface of exactly `0x7e9000` exists** — otherwise `find_all_framebuffers` returns 0 and
   the injection loop does nothing (row 5, `1dc0`).
6. **The fb_shared file is complete** (`0xfd2040`), both frames are valid, and the `u32` counter at
   offset 0 is *incremented* per update — an unchanged counter reloads nothing (rows 7–9).
7. **The plugin composes the whole frame.** While injection is active the vendor's `push_frame` is
   suppressed (row 2), so glyphs drawn "over the video" are the only pixels there are; a glyph-only
   frame freezes the view to that frame.
8. **For the icon route instead:** a ≤256×256 `NC01` file plus an `natartos_menu_entry`
   (`icon_path`, `natartos_common.h:253`–`261`) reaches the toolkit through `make_icon` — SPECIFIED, but
   it buys a *menu icon*, not OSD glyphs.

## 8 · What can be built today, and what cannot

- **SPECIFIED before any hardware:** an `NTA1` atlas → `nt_text` canvas (multi-row grids included), and
  the two conversions to ship it. The parser and the blend are implemented and host-tested; the target
  wrapper is 320×240 demo-scaled and needs its canvas widened for a frame-sized buffer.
- **A full-frame text feature through `fb_shared`** is one parameter away: the producer contract
  (row 14), the consumer (`inject_thread_fn`), the suppress path (row 2) and the repaint poke
  (row 13) are all shipped. The open parameter is the frame's byte order (unknown 4.1).
- **A menu-page font sample** via `NC01`/`make_icon` needs no new mechanism (rows 16–18).
- **Replacing the stock OSD font glyph-for-glyph is not buildable blind.** The vendor's own "custom
  fonts" plugin proves it is possible, but no reference names a font resource; unknown 4.4 is the first
  step, and until it is answered the font has to be drawn by our own rasteriser into our own frame.

*The observation that settles the shape of this document:* the four facts that decide a font feature —
the canvas is `A,B,G,R`, frames are exactly `0x7e9000`, injection replaces the vendor's push, and the
counter lives at file offset 0 — are all one instruction each, and three of them were described
backwards or vaguely in the previous version.

## Rewritten against review

Each correction from the 2026-12-06 review was re-verified in the references and then applied.

| # | Review correction | What I re-checked | Where it landed |
|---|---|---|---|
| 1 | `sigurg_handler` **reads a file into the display**; the old document had the direction reversed | `f98` scan, `fb4 mov x2,#0x0` (O_RDONLY), `fbc mov x8,#0x38` (openat), `ff8 ldr x1,[x9,#0x10]` (fb0), `1010 mov x8,#0x3f` (read), `102c cmp x3,#0x7e9,lsl#12`; path `0x3740` = `fb_write.bin`. Capture is `sigwinch_handler` → `screencap.bin` (`1e98`, `1f00`, `1f20`) | rows 11–12; §3 step 7 |
| 2 | Canvas words sit in memory as **A,B,G,R** | `atlas.h:23` `0xRRGGBBAA` (R top byte, A low byte) + little-endian ELF header for every reference; NC01 reference pixel `0c 08 06 ff` | §2 (bit/byte table), §5, §6 |
| 3 | The overlay hook **skips** the real `push_frame` while injecting, so it **replaces** the flight view | `e00 ldr w0,[x5,#0x30]` (g_inject_active `0x20040`), `e04 cbnz w0,0xe24`, `e24 mov w0,#0x0`, `e28 ret`; real detour only at `e08`–`e20`; flag set at `a34 str w1,[x28,#0x30]` | row 2, row 3, §3 step 3, §7.7 |
| 4 | Framebuffers accepted only at **exactly** `0x7e9000` bytes | `704 cmp x0,#0x7e9,lsl#12` · `708 ccmp w11,#0x3,#0x0,eq` · `70c b.le 0x830` — `ccmp` reloads flags from `#0x0` when the size differs, so a larger mapping is rejected, not accepted; cap 4 | row 5; §3 precondition; §7.5 |
| 5 | The fb_shared counter is at **offset 0** | consumer `1cb0`–`1cc4`: `pread64(fd, 4, **x3 = 0**)`; producer `4005f0` `ftruncate(0xfd2040)` + `400638 add x4,x0,#0x40` + `400654 stp x3,x4` (`{counter, frame0}`); frames at `0x40 + parity*0x7e9000` (`1cf4`, `400b38`) | rows 7, 9, 14; §3 steps 1 and 4 |
| 6 | Atlas described as `count*cell_w ≤ width`; line cites off | `atlas.h:3`–`17` and `atlas.c:19`–`34`: `cells_per_row = width / cell_w`, `rows = ceil(count / cells_per_row)`, `rows*cell_h ≤ height`, glyph at `(i % cpr, i / cpr)`, exact length `16 + width*height` | §5, whole section rewritten |
| 7 | §5 "read-modify-write over the live frame" was wrong | same suppression evidence as correction 3; §2 of the old doc's compose-over-a-live-view claim is gone | §3, §7.7 |
| 8 | The old "Yes, to the NC01 file, exactly" headline | canvas `A,B,G,R` vs NC01 `R,G,B,A` ⇒ byte reverse; panel `B,G,R,A` ⇒ rotate | §2, §6 |
| 9 | "Not buildable blind: replacing the stock OSD font" needed the vendor evidence | announcements `:21` ships a custom-fonts plugin; row 21 still shows 0 font names in the mods | §4.4, §8 |

Two errors found while re-checking, outside the corrections above, both now stated correctly here:
`g_inject_fd` is in `.data` at `0x20000` (not `.bss`), and a short `fb_write.bin` still leaves fb0
partly overwritten before the length check at `0x102c` decides not to mirror it.

## Review

Independent pass, 2026-12-06. Same LLVM tools on the cited references; `c-modules` read with `sed -n`/`grep -n`.
Kept verbatim as the record that failed the previous version; every numbered finding below is
addressed in `## Rewritten against review`.

**Verdict: FAIL.** Three conclusions do not hold: the headline "Yes, to the NC01 file, exactly" (byte order), the `sigurg_handler` row (the data runs the other way), and §5's read-modify-write "over the live frame" (stock pushes are suppressed). The binary facts behind `make_icon`, NC01 and `fb_receiver` are correct.

| # | Body claim | Finding | Evidence (verbatim) | Grade |
|---|---|---|---|---|
| 1 | Row 2: dma-buf mappings "≥ 0x7e9000" | The size must **equal** 0x7e9000 | `704: cmp x0, #0x7e9, lsl #12` · `708: ccmp w11, #0x3, #0x0, eq` · `70c: b.le 0x830` | SPECIFIED |
| 2 | Row 5: `sigurg_handler` "reads `g_framebuffers[0]` and `write`s 0x7e9000 bytes to a file" | Reversed. It opens `/data/local/tmp/fb_write.bin` **O_RDONLY** and `read`s (syscall 63) **into** `g_framebuffers[0]`, then copies fb0→fb1..n and logs `fb_write: OK`. "Readable" still holds, through `sigwinch_handler` 0x1e40. `docs/DVR-PATH.md` §3.3 carried the same reversal at its old lines 224-225 and now states the read direction too — cite that section, not the line, because the lines moved | `fac: add x1, x1, #0x70` (→0x3740 `fb_write.bin`) · `fb4: mov x2, #0x0` · `ff8: ldr x1, [x9, #0x10]` · `1010: mov x8, #0x3f`; capture: `1e98: mov x2, #0x241` · `1f00: mov x8, #0x40` | SPECIFIED |
| 3 | Row 4: "`pread64` … then `ldrb`/`strb` into `g_framebuffers[0]`" | The pread lands directly in fb0. `ldrb`/`strb` is used only for the fb0→fbN copy | `1d04: ldr x1, [x5, #0x10]` · `1d14: add x1, x1, x18` · `1d18: mov x8, #0x43` | SPECIFIED |
| 4 | Row 15: `fill_rect` "Its own greys hide the channel order" | The splash background is not grey. Bytes 0,1,2 = 40,34,28. That does not decide the order, but the claim is false | `400684: mov w7, #0x1c` · `40068c: mov w6, #0x22` · `400690: mov w5, #0x28` → `4006ac: bl 0x4026c0 <fill_rect>`; `402724: strb w5, [x0, w8, sxtw]` · `402728: strb w6, [x9, #0x1]` · `40272c: strb w7, [x9, #0x2]` | SPECIFIED |
| 5 | §3.3 "memory bytes R,G,B,A" → "Yes, to the NC01 file, exactly" | `atlas.h:23` "Pixels are 0xRRGGBBAA in an unsigned int (R in the top byte, A in the low byte)". aarch64 and x86-64 are little-endian (`file format elf64-littleaarch64`), so canvas memory is **A,B,G,R**, the reverse of NC01's `0c 08 06 ff` (alpha last). Serialising needs a per-pixel byte reverse. The R↔B paragraph about `make_icon` inherits the same error | `font/atlas.h:23`; `llvm-readobj` header line | SPECIFIED |
| 6 | c-modules line cites | `:18` → `:23`. Blend `:21-22` → `:25+`. `nt_canvas` `:54` → `:59`. `:3-12` describes a **grid** (`cells_per_row = width / cell_w`, `rows * cell_h <= height`, `:12-15`), not `count*cell_w ≤ width`. `atlas.c:105-112` is `glyph_offset`/`in_range`; `blend` is at `atlas.c:144`, used at `:191` | `grep -n` output | SPECIFIED |
| 7 | §5 "Read-modify-write over the live frame … needs no new capability"; §4.3 | While fb_shared injection is active, the hook returns before the real `push_frame`, so the frame is not live. The one-shot SIGURG path (#2) does not set the flag | `e00: ldr w0, [x5, #0x30]` · `e04: cbnz w0, 0xe24` · `e24: mov w0, #0x0` · `e28: ret`; flag set at `a34: str w1, [x28, #0x30]` | SPECIFIED suppression. Frozen frame INFERRED |
| 8 | §4.1 channel order ranked with no evidence | Existing evidence: `fb_receiver` swaps 0↔2 of stb_image output (`400af0`-`400b00`), and the host snapshot does `pixel.swap(0,2)` (`device.rs:199`). FEATURE-VIDEO-PATH §4 already calls fb_shared BGRA | as cited | INFERRED BGRA for the panel. The screencap test still decides |
| 9 | §5 "Not buildable blind: replacing the stock OSD font" | The vendor ships exactly this: announcements `:21` "The custom fonts plugin changes the O3/O4 OSD font glyphs and comes bundled with sneakyFPVs fonts". Feasibility is SPECIFIED as vendor documentation; the mechanism is UNKNOWN. §4.4's `strings … grep EwFont` is the right first step | `docs/source/g3-announcements.txt:21` | SPECIFIED (documentation) |
| nit | Row 3: `g_inject_fd` listed as `b` | It is `d` (.data) | `0000000000020000 d g_inject_fd` | SPECIFIED |

**Verified correct:** `duss_hal_display_push_frame` T, size `00000000000001e0`, args forwarded at 0xe10-0xe20; strings `real push_frame=` (0x3530) and `hook: installed (atomic detour)` (0x35a8); `g_framebuffers` 0x20020, `g_fb_count` 0x20010, `g_inject_frames` 0x20044; slot math 0x1ce0-0x1cf4; `inject_ui_repaint` 0x1194 with `ioctl` 0x2364 and `/dev/input/event0`; all eight `dlsym` names (0x2930-0x29d8) and cache stores 0x2360-0x2408 into `g_create_bmp`…`g_add_item_from_data` at the stated addresses; the `make_icon` swap 0x634-0x654, lock-frame fields 0x528-0x530, bounds 0x498-0x4d4 (default 64×48) and no-source fill 0x69c-0x6b8; the only two call sites, `d14` `(w,h,NULL,0x80,0x80,0x80)` and `11c4` `(w,h,buf,0,0,0)`, so "every call site passes grey" holds; the NC01 checks `1084 cmp w0,#0x4e` · `1090 #0x43` · `109c #0x30` · `10a8 #0x31`; `g_icon_buf` size `0000000000040000`; icon `4e43 3031 6800 0000 6800 0000 0c08 06ff`; `natartos_common.h:253-261`, `:257`, `:41`; `natartos_menu_register` 0x11d0; `draw_text` 0x4024c4 (size 0x1fc), `fill_rect` 0x4026c0, clamps `0x437`/`0x77f`, stride `0x1e00`; table base `0x45f270` + `0x30` = `g_font` 0x45f2a0, size `0x54`; `hu_font` and `/data/local/tmp/fb_shared` in `doom_goggles`; `font|glyph|typeface` 0 hits in all six files; `font_mod.c:9-10` (320×240).
