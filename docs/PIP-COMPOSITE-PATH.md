# PIP-COMPOSITE-PATH — the real obstacle to picture-in-picture

Review found it; this doc proves it and turns it into a plan. The obstacle is not "no compositor":
it is that **the shipped overlay hook does not let the real frame through.** While it injects, it
returns success and never calls the vendor's `push_frame`. What the panel shows during injection is
the mod's own bytes, not the flight view with an inset on top. A second video source therefore has
nothing to be drawn on top of unless something changes in one of three ways (§2).

**Status of the fix.** The blend step every route needs now exists and is tested: `nt_frame_composite`
/ `nt_frame_blit` in `pip/compositor.c` composite an overlay into the real frame **in place**, at the
fixed `0x7e9000` geometry, refusing impossible bounds instead of truncating them — §4.4-§4.6, measured
at **2.600 ms** for a full 1920x1080 overlay on the x86-64 host. What remains missing is entirely on the
device side: whether the buffer behind `x0` is readable and writable at all (§5, §6).

Citation keys: `ov` = `reference/goggles-backend/references/natartos-offline/hook_overlay.so`
(69,200 bytes) · `fbrecv` = `…/fb_receiver` · `atlas.h` = `C:\src\c-modules\font\atlas.h` ·
`color.h/.c` = `…/c-modules/color/` · `wire.h` = `…/c-modules/stream/wire.h` ·
`comp.c/.h` = `C:\src\c-modules\pip\compositor.c` / `compositor.h` ·
`ABI` = `docs/PLUGIN-ABI-QUICKREF.md` · `PIP` = `docs/FEATURE-CAMERA-PIP.md`.
Tool: `"/c/Program Files/LLVM/bin/llvm-readobj.exe"` (LLVM 23.1.6). Every quoted block is verbatim
output of `llvm-readobj.exe -d --no-show-raw-insn ov` unless its caption says `-t`, `-R` or
`-s -j .rodata`. Addresses are `.text` virtual offsets of `ov`, i.e. what `llvm-readobj -d` prints; the
object is loaded at an unknown base, and every `adrp`/`add` pair below is module-relative, so the
numbers are stable. Lines beginning `;` inside a quote are added commentary, not tool output.
Grades: **SPECIFIED** = the quoted output shows it · **INFERRED** = neighbours/naming only ·
**UNKNOWN** = the check that settles it is named.

---

## 1. The proof: the hook returns before `push_frame`

### 1.1 How control reaches the hook

| Fact | Evidence |
|---|---|
| `duss_hal_display_push_frame` is a 480-byte function in `ov`'s `.text` at `0xdb0` | `llvm-readobj -t ov` → `0000000000000db0 g F .text 00000000000001e0 duss_hal_display_push_frame` |
| The vendor symbol is also referenced **through the GOT**, so the mod both exports and imports the name | `llvm-readobj -R ov` → `000000000001ffd8 R_AARCH64_GLOB_DAT duss_hal_display_push_frame` |
| The saved original is resolved with `dlsym(RTLD_NEXT, …)`, exactly as `ABI §7` describes | `2394: mov x2, x0` (the `resolve` handed to the entry) · `23b4: mov x0, #-0x1` (`RTLD_NEXT`) · `23b0: add x1, x1, #0x4e0` → `.rodata 34e0 "duss_hal_display_push_frame"` · `23c0: blr x2`; the failure string is `.rodata 3500 "WARN: push_frame not found via RTLD_NEXT"` |
| Interposition itself is `LD_PRELOAD` symbol interposition, not the loader's `dlopen` | `ABI §3b`; `ov` exports the name in `.dynsym` |
| The mod additionally tries to **patch** the resolved function with a `B` and flush the I-cache, as a fallback | `26cc-2710` builds a stub (`movk x9, #0xd61f, lsl #48` = `br x…` in the tail), `2780: mov x8, #0xe2` (`mprotect`), `2794: stlr w5, [x6]` (the patch), `27a8/27c0: dc cvau` / `ic ivau`; strings `.rodata 35b0 "hook: installed (atomic detour)"`, `35d0 "hook: detour unavailable, preload-only"`. Where the veneer jumps back to is **INFERRED**, not needed for this finding |

So there are two ways the mod's body gets control, and both land in the same 0x1e0-byte function.

### 1.2 The body, verbatim

```
0000000000000db0 <duss_hal_display_push_frame>:
     db0:      	adrp	x6, 0x1f000
     db4:      	ldr	x6, [x6, #0xfe0]
     db8:      	adrp	x5, 0x20000 <g_inject_fd>
     dbc:      	add	x4, x5, #0x10
     dc0:      	mov	x9, x0
     dc4:      	mov	w10, w1
     dc8:      	mov	x11, x2
     dcc:      	ldr	w7, [x6]
     dd0:      	ldr	w3, [x4, #0x48]
     dd4:      	add	w7, w7, #0x1
     dd8:      	str	w7, [x6]
     ddc:      	add	w3, w3, #0x1
     de0:      	str	w3, [x4, #0x48]
     de4:      	ldr	w0, [x4, #0x4c]
     de8:      	cbz	w0, 0xdf4 <duss_hal_display_push_frame+0x44>
     dec:      	ldr	w0, [x4, #0x30]
     df0:      	cbz	w0, 0xe2c <duss_hal_display_push_frame+0x7c>
     df4:      	cmp	w3, #0x1
     df8:      	b.eq	0xe40 <duss_hal_display_push_frame+0x90>
     dfc:      	add	x5, x5, #0x10
     e00:      	ldr	w0, [x5, #0x30]
     e04:      	cbnz	w0, 0xe24 <duss_hal_display_push_frame+0x74>
     e08:      	ldr	x3, [x5, #0x58]
     e0c:      	cbz	x3, 0xe24 <duss_hal_display_push_frame+0x74>
     e10:      	mov	x2, x11
     e14:      	mov	w1, w10
     e18:      	mov	x0, x9
     e1c:      	mov	x16, x3
     e20:      	br	x16
     e24:      	mov	w0, #0x0                // =0
     e28:      	ret
```

Symbol map for the `[x4,#…]`/`[x5,#…]` operands (`x4 = x5 = 0x20010`, from `llvm-readobj -t ov`):

| Operand | Address | Symbol | Role |
|---|---|---|---|
| `[x6]` | GOT `0x1ffe0` → `.bss 0x20070` | `natartos_health_signal` | loader's health counter, `+1` per push (`ABI §2`) |
| `[x4,#0x48]` | `0x20058` | `g_push_count` | mod's own push counter, `+1` per push |
| `[x4,#0x4c]` | `0x2005c` | `g_exited_once` | post-exit bookkeeping branch |
| `[x4,#0x30]` | `0x20040` | `g_inject_active` | **the suppression flag** |
| `[x4,#0x50]` | `0x20060` | `g_post_exit_pushes` | counted at `0xe2c-0xe34` |
| `[x5,#0x58]` | `0x20068` | `g_real_push_frame` | the saved vendor entry point |
| `[x5,#0x38]`/`[#0x34]` | `0x20048`/`0x20044` | `g_inject_last_counter`/`g_inject_frames` | injection thread's state |

### 1.3 Where it diverts, and what it does instead

There are exactly **two** call-through sites and **two** suppression exits.

**Site 1 — the normal path, `0xdfc-0xe28`.** `0xe00: ldr w0, [x5, #0x30]` reads `g_inject_active`;
`0xe04: cbnz w0, 0xe24` jumps straight to `0xe24: mov w0, #0x0` / `e28: ret`. The vendor's
`push_frame` is **not called**, and the caller receives `0` — the success value. `0xe08-0xe20`
(load `g_real_push_frame`, restore `x0/w1/x2` from `x9/w10/x11`, `br x16`) is reached **only** when
`g_inject_active` is zero.

**Site 2 — the first-push path, `0xdf4 → 0xe40 … 0xf70`.** `0xdf4: cmp w3, #0x1` / `0xdf8: b.eq 0xe40`
sends push number 1 down a branch that builds the string `"push_frame: HOOK ALIVE"` in a 0x100-byte
stack buffer and writes it to `/data/local/tmp/natartos.log` (`0xef4-0xf38`: `openat`/`write`/`close`,
`x8 = 0x38/0x40/0x39`). It then repeats the same test:

```
     f3c:      	add	x5, x5, #0x10
     f40:      	ldr	w0, [x5, #0x30]
     f44:      	cbnz	w0, 0xf68 <duss_hal_display_push_frame+0x1b8>
     f48:      	ldr	x3, [x5, #0x58]
     f4c:      	cbz	x3, 0xf68 <duss_hal_display_push_frame+0x1b8>
     f50:      	mov	x2, x11
     f54:      	mov	w1, w10
     f58:      	mov	x0, x9
     f5c:      	mov	x16, x3
     f60:      	add	sp, sp, #0x100
     f64:      	br	x16
     f68:      	mov	w0, #0x0                // =0
     f6c:      	add	sp, sp, #0x100
     f70:      	ret
```

Same shape: `f44` tests `g_inject_active`, and `f68` returns `0` without calling through.

### 1.4 How the real frame is suppressed — three independent facts

1. **The gate is a single flag read.** `0xe00`/`0xf40` load `g_inject_active`; `0xe04`/`0xf44` branch
   to the `mov w0, #0x0; ret` exit whenever it is non-zero. Nothing else decides.
2. **The saved original is only used when the flag is clear.** Both `br x16` sites are behind
   `ldr x3, [x5, #0x58]` (`g_real_push_frame`) and both are skipped on the flag. `g_real_push_frame`
   is written twice — `27f0: str x3, [x2, #0x58]` and `2e98: str x6, [x2, #0x58]` — from the
   `RTLD_NEXT` resolution in `natartos_mod_init` (§1.1).
3. **The hook never looks at the frame.** In the whole 0xdb0-0xf8c range, `x0`, `w1` and `x2` are only
   *saved* (`dc0/dc4/dc8`) and *restored* (`e10-e18`, `f50-f58`). There is no load through `x9`, no
   load through `x11`, no `str` to any `dmabuf`. The function therefore cannot have modified, read
   or forwarded the frame's pixels — it either hands the vendor pointer on or returns `0`.

**Consequence:** during injection the vendor's display push is a no-op that reports success. The
picture on the panel is whatever the mod wrote into the framebuffers by other means (§1.6). This is a
**replace**, not a **composite**, and no amount of drawing care changes that ordering.

### 1.5 Who sets and clears the flag

| Address | Instruction | Effect |
|---|---|---|
| `0xa34` (`watcher_thread_fn`) | `str w1, [x28, #0x30]`, `w1 = 1` | after `open` of `/data/local/tmp/fb_shared` (`0xa08`, `.rodata 3720`) and before starting the inject thread: `g_inject_active = 1` |
| `0x17e0` (`overlay_cleanup`) | `str wzr, [x2, #0x30]` | `g_inject_active = 0` during teardown, so stock pushes resume |

`watcher_thread_fn` polls `0x9e0: ldr w0, [x28, #0x30]` and only enters the "start injecting" block
when it is still 0 — so the takeover is armed once per process and released only by cleanup.

### 1.6 What is drawn instead

`inject_thread_fn` (`0x1bf0`) never calls `push_frame`; it writes pixels into the display mappings it
found by scanning `/proc/self/maps`:

```
    1cbc:      	mov	x8, #0x43               // =67        ; pread64
    1cc8:      	ldr	w0, [sp, #0x4c]                      ; update counter, file offset 0
    1ce0:      	and	w6, w0, #0x1
    1cf4:      	umaddl	x6, w6, w19, x1                       ; 0x40 + (counter&1) * 0x7e9000
    1d04:      	ldr	x1, [x5, #0x10]                       ; g_framebuffers[0]
    1d18:      	mov	x8, #0x43               // =67
    1d1c:      	svc	#0
…
    1d50:      	ldrb	w1, [x2, x0]
    1d54:      	strb	w1, [x3, x0]
    1d5c:      	cmp	x0, #0x7e9, lsl #12     // =0x7e9000
    1d60:      	b.ne	0x1d50
```

Full-frame `pread` into `g_framebuffers[0]`, then a **byte-at-a-time** copy of all `0x7e9000` bytes
into every other buffer found. Presentation is then forced from the outside: `inject_ui_repaint`
(`0x1194`) writes 24-byte `input_event` records (`0x1250: mov x2, #0x18`, `0x1254: mov x8, #0x40`,
`.rodata 3100 "/dev/input/event0"`). This is the shipped "replace the frame" mechanism, and its cost
is the baseline every alternative in §2 is measured against.

### 1.7 What the hook still does not tell us

`push_frame`'s three arguments are forwarded untouched and never interpreted, by this mod or any
other in the set (`PIP` §2, §1 row 2). Their meanings — is `x0` a pixel pointer, a buffer object, a
struct? — are **UNKNOWN**, and that single unknown is what §5's experiment is built to settle. It
matters because route (a) below needs to *read* the frame the hook is given.

---

## 2. Three ways to get a composited result instead

All three need the same two things: **the real frame's pixels, and a present that does not erase
them.** They differ in who does the merge and how many bytes move per frame. Reference geometry:
1920x1080x4 = 2,073,600 px = **8,294,400 B** per frame; a 640x360 inset is 230,400 px = 921,600 B
(11.1 % of the frame); the vendor's documented Camera PiP size of 320x180 is 57,600 px = 230,400 B
(2.8 %).

### 2.1 Route (a) — keep the hook on the path, blend the bitmap into the real frame, then push

The hook stops returning `0`: it copies/blends into the buffer the vendor handed it and then
tail-calls `g_real_push_frame` with the original arguments (`e10-e20` shape, unchanged).

| | |
|---|---|
| **ABI gives today** | (i) a hook point that receives every push with `x0/w1/x2` intact (`§1.2`); (ii) `dlsym(RTLD_NEXT, "duss_hal_display_push_frame")` to reach the original, SPECIFIED in `ov` itself (`ABI §7`); (iii) `LD_PRELOAD` interposition, i.e. the hook is *in* the display thread (`ABI §3b`); (iv) mods may create threads and may write files (`ABI §8`); (v) a documented 64-byte-header frame sidecar for getting a bitmap in (`ABI §8`, `fbrecv`) |
| **Missing** | the meaning and validity of `x0` (§1.7); the frame's format and stride *as the vendor lays it out* — §3 settles the size question and leaves byte order INFERRED; whether that buffer is CPU-writable and when it is safe to touch (no ownership, refcount or fence in the ABI — `ABI §2` is one function pointer and nothing else); whether the vendor re-pushes from that same buffer, so a blend may be overwritten or, worse, blended twice |
| **Cost at 1920x1080** | cheapest variant, blend-in-place: only the inset rectangle is touched, 230,400 px. Measured host, `comp.c` at `-O2` (§4): **0.665 ms** nearest, **2.121 ms** bilinear for 640x360; 320x180 is 1/4 of that (≈0.17 / 0.53 ms). If the vendor buffer must not be mutated, add a full-frame preserve copy: **+0.280 ms** host for 8.29 MB. Device figures UNKNOWN — the model is "230,400 px of 4-lane blend, no full-frame traffic" |
| **Risk** | **highest timing risk, lowest technical risk.** The work runs on the vendor's display thread: whatever it costs is added to every push, so a slow composite stalls the UI/OSD rather than a private thread. Writing into a scan-out buffer that may be under DMA has no ABI guard. If the vendor stops pushing (menu, sleep, source switch) the inset stops with it — no frame, no composite |

That blend is no longer hypothetical: `nt_frame_composite` in `pip/compositor.c` now takes the real
frame at its fixed `0x7e9000` size and blends the inset into it in place, computing every clamp and
refusing impossible geometry rather than truncating it. API, bounds policy and measured cost:
**§4.4-§4.6**.

### 2.2 Route (b) — let the real frame through, draw into a second surface the display composites

`g_inject_active` stays 0, the hook becomes a pure pass-through (`0xe08-0xe20` with no gate), and the
inset goes to a surface the display hardware merges.

| | |
|---|---|
| **ABI gives today** | only the generic tools: `resolve(RTLD_NULL, "<name>")` for any symbol in the process, and the ability to interpose `ioctl` — `ov` already does (`llvm-readobj -t ov` → `ioctl` at `0x2364`), and it **swallows** one vendor request without forwarding it: `2364: mov x3, #0x4590` / `2368: movk x3, #0x4004, lsl #16` = `0x40044590` (_IOC_WRITE, type `0x45`, nr `0x90`, size 4) → `2384: mov w0, #0x0; ret`. That is proof a present/reconfigure request is interceptable, and proof the mod already lies to the vendor about one |
| **Missing** | everything else: no reference shows a second composited layer. `find_all_framebuffers` keeps up to four regions (`0x704-0x70c`) but **only at exactly `0x7e9000` bytes** (§3), so even if the display had a smaller overlay plane, this discovery code could not see it. No EGL/gralloc/HWC/plane string or call exists in any of the four mods (`PIP` §1 row 9). Whether a plane API exists, what configures it, and its format/position: UNKNOWN |
| **Cost at 1920x1080** | far and away the cheapest: only the inset is written — 921,600 B (0.9 MB) for 640x360, 230,400 B for 320x180. `comp.c`'s unscaled path measured **0.093 ms** host for a 640x360 blit at opacity 255 — the copy is not the cost, the display's own composer is free. No full-frame read, no full-frame write |
| **Risk** | **lowest cost, highest uncertainty — and unbounded.** If there is no plane, the route does not exist. If there is, it is an undocumented hardware path that a firmware update can remove, and its alpha/blend behaviour would have to be characterised on device. It is also the only route that keeps the stock picture, so it is the only one that cannot damage what the wearer is looking at |

### 2.3 Route (c) — replace the frame with a full composite produced by the mod

Keep `g_inject_active` set (so the vendor push stays suppressed) and make the injected buffer a real
composite: read the frame the hook was handed, blend the inset, publish the result — either straight
into the `dmabuf`s as today, or through `g_real_push_frame`.

| | |
|---|---|
| **ABI gives today** | the shipped mechanism, end to end: whole-frame writes into the scan-out buffers (`§1.6`), a `fb_shared`-shaped file (64-byte header, two `0x7e9000` slots, counter at file offset 0) as the transport, and `input_event` pokes to force presentation. Nothing about it is new work; `PIP` §5 already calls this "buildable now" |
| **Missing** | the *read* half only — the same unknown as route (a), §1.7. Everything else exists |
| **Cost at 1920x1080** | the most expensive, and the current implementation is the worst case of it: 8,294,400 B per destination buffer, copied **byte-wise**. The loop `0x1d50-0x1d60` is `ldrb`/`strb`/`add`/`cmp`/`b.ne` = 5 instructions per byte = **41.47 M instructions per buffer**, and with 4 buffers found that is 124.4 M instructions per frame before any blending. The `memcpy`-equivalent moving of the same 8.29 MB measured **0.280 ms** host, so the byte loop is roughly a 30x pessimisation of the only irreducible part. Add the composite itself: **+0.665 ms** (nearest 640x360). Device time UNKNOWN; the instruction count is not |
| **Risk** | **lowest technical risk, highest frame-rate risk.** It already works, and it already owns the panel — including when it stops working: `overlay_cleanup`'s fallback runs `.rodata 3370 "touch /data/local/tmp/natartos_restart; (sleep 1; kill $(pidof dji_glasses))"` (`1930-1938`, `blr x23`), which under `inject-once.sh` leaves the display down (`STARTUP-MAP.md`). Full takeover means no flight view at all unless the read half lands, and a full-frame-per-buffer cost that will show as dropped frames before it shows as anything else |

### 2.4 Side by side

| | (a) blend-then-push | (b) second surface | (c) full composite |
|---|---|---|---|
| vendor `push_frame` called | yes | yes | no (or yes, with a mod-built frame) |
| flight view preserved | yes | yes | only if the read half works |
| bytes moved / frame | 0.92 MB in place, +8.29 MB if copying | 0.23-0.92 MB | 8.29 MB x buffers + inset |
| host-measured compute | 0.67 ms (+0.28 copy) | 0.09 ms | 0.67 ms + copy cost |
| new firmware knowledge needed | arg meaning, layout, writability | existence of a plane + its API | arg meaning |
| blocking unknown count | 3 | 1 large | 1 |
| worst failure mode | stutter on the UI thread | route does not exist | display down / owned panel |

Recommendation, in the order the evidence supports: **§5's experiment first** — it is the read half
that all three routes need, and it is cheapest to run before choosing. Then route (c) is the only one
buildable today with no new firmware knowledge (`PIP` §5); route (a) is the one worth having once the
buffer is SPECIFIED readable and writable; route (b) is worth one reconnaissance command and no more
until a plane is actually observed.

---

## 3. The pixel format, precisely

### 3.1 The size rule is an equality, not a floor

`find_all_framebuffers` decides what counts as a display buffer at `0x700-0x70c`:

```
     6f8:      	mov	x0, x15
     6fc:      	bl	0x4c0 <parse_hex>
     700:      	sub	x0, x0, x14                        ; end - start = region length
     704:      	cmp	x0, #0x7e9, lsl #12     // =0x7e9000
     708:      	ccmp	w11, #0x3, #0x0, eq
     70c:      	b.le	0x830 <find_all_framebuffers+0x250>
```

Read it as a condition: `ccmp w11, #0x3, #0x0, eq` only compares the running count with 3 **when the
length equals `0x7e9000`**; otherwise it loads the flags `#0x0` (Z=0, N=0, V=0, so `N == V` and
`b.le` is false), which skips the region at `0x710`. So a mapping is accepted iff

> `length == 0x7e9000` **and** `count <= 3` (at most four buffers).

Not "larger than" — the wording in `PIP` §1 row 3 ("keeping regions larger than `0x7e9000` bytes") is
imprecise. Every mapping is filtered by exact equality. That single instruction pair is what makes
§3.2 a unique solution rather than a range.

### 3.2 What a 1920x1080 surface at exactly `0x7e9000` means

```
0x7e9000            = 0x7E9 * 0x1000 = 2025 * 4096                = 8,294,400 bytes
1920 * 1080                                                      = 2,073,600 pixels
8,294,400 / 2,073,600 = 4                    ← exactly, no remainder
stride = 1920 * 4    = 7,680 = 0x1E00        ← matches fbrecv 400750: mov x7, #0x1e00
1080 * 7,680         = 8,294,400 = 0x7e9000  ← closes
```

The equality forces both numbers at once, so there is nothing left to guess:

| Hypothesis | Stride | Total | Verdict |
|---|---|---|---|
| 32 bpp packed, 1920 px | 7,680 | **8,294,400 = 0x7e9000** | **the only fit** |
| 24 bpp (RGB888), 1920 px | 5,760 | 6,220,800 = 0x5EEC00 | 2,073,600 B short — exactly 1 byte/px |
| 32 bpp on a 1984-px padded row (64 B align) | 7,936 | 8,570,880 = 0x82C800 | over |
| 32 bpp stride 7,680, 1081 rows | 7,680 | 8,302,080 = 0x7EAE00 | over |
| any format with row padding | >7,680 or < | ≠ 0x7e9000 | excluded by the `==` in §3.1 |

**Therefore: 32 bits per pixel, row-major, stride exactly `0x1E00` (7,680 B), no row padding, no
header, no alignment slack — 1080 whole rows of 1920 four-byte pixels.** The other constants in the
same producer agree: `fbrecv` builds `1920` (`#0x780`), `1080` (`#0x438`) and the `#0x1e00` row step,
and pads its file to `0xFD2040` = 64 + 2 x `0x7e9000` (`ABI §8`). Grade: SPECIFIED. These four
numbers are now compile-time constants in the module — `NT_FRAME_W/H/STRIDE/BYTES` — so the
composite of §4.4 cannot be called with any other geometry, only refused (`NT_FRAME_E_LEN`).

### 3.3 What the size cannot tell us: the byte order, and the two conventions in the tree

Every 32-bit packing order has the same size, so `0x7e9000` constrains the *width*, never the *lane
order*. Three claims have to be held apart:

| Claim | Evidence | Grade |
|---|---|---|
| `c-modules` canvases are `0xRRGGBBAA` **words**, so little-endian memory is **A, B, G, R** | `atlas.h:23` "Pixels are 0xRRGGBBAA in an unsigned int (R in the top byte, A in the low byte)"; `font/atlas.c:150` builds `(r << 24) \| (g << 16) \| (b << 8) \| al`; aarch64/x86-64 are little-endian (`file format elf64-littleaarch64`) | SPECIFIED |
| `color.h`'s "RGBA8888" is the **opposite** convention — memory **R, G, B, A**, alpha at byte 3 | `color.h:17` `NT_COLOR_BPP_RGBA8888 4u /* R,G,B,A in increasing address order */`; `color.c:110-117` reads `s[0]`, `s[2]`, `s[3]` and writes `d[3] = s[3]` as alpha | SPECIFIED |
| The panel is **B, G, R, A** in memory (byte 0 = blue, byte 3 = alpha) | both authors swap bytes 0 and 2 of stb_image's RGBA: `fbrecv 400af0: ldrb w2, [x0, #0x2]` / `400af8: ldurb w1, [x0, #-0x4]` / `400afc: sturb w2, [x0, #-0x4]` / `400b00: sturb w1, [x0, #-0x2]`; host side `device.rs:199` `pixel.swap(0,2)` | INFERRED — the readout test in `PIP` §4.3 settles it |

Two consequences, both arithmetic, both worth stating once so nobody re-derives them:

- **Canvas word → panel bytes is a rotate, not a swap.** Canvas memory `[A, B, G, R]`, panel
  `[B, G, R, A]`: that is the same four bytes rotated left by one, i.e. `word = 0xRRGGBBAA`,
  `panel_word = 0xAARRGGBB` = `(w >> 8) | (w << 24)` (a single `ror #8`), **not** the byte 0↔2 swap
  `nt_color_swap_rb` performs. Feeding a canvas through `nt_color_swap_rb` yields memory `[R, B, G, A]`
  — red and blue swapped *and* alpha in the wrong lane.
- **`comp.c` sidesteps all of it correctly.** `compositor.h:8-9` (as the header now stands): "Every lane is
  blended with the same weight, so the result is correct for that order without any lane being
  special-cased" — true, and it is the right call: a per-lane blend is invariant under any fixed
  permutation. The order only has to be resolved **once, at the boundary**, and it must be the *same*
  order on both sides. That is the requirement carried into §4. One exception exists and is
  deliberate: `NT_ALPHA_SRC` (§4.4) treats the low byte as coverage, so it *does* depend on the order —
  it is the only lane in the module that is special-cased, and §4.5 row 3 is where that lands.

---

## 4. The compositor — `pip/compositor.c`, and the full-frame composite route (a) needed

`C:\src\c-modules\pip\compositor.c` is an alpha compositor with scaling, and it is
tested. §4.1-§4.3 describe `nt_pip_place` as it stood: unchanged, still the scaled-inset blend step,
with its gaps at its boundary. §4.4-§4.6 describe the capability that did **not** exist when this
document was first written and now does: `nt_frame_composite` / `nt_frame_blit`, which take the real
frame at its fixed `0x7e9000` size and blend an inset into it **in place**, computing every clamp and
refusing impossible geometry instead of truncating it. Status: **EXISTS**, tested, built for the
target, cost measured (§4.6). `nt_pip_place`, `nt_blit`, the existing 8 cases and every reference in
`out/` are untouched.

### 4.1 What it is, verified today

| Property | Evidence |
|---|---|
| API | `int nt_pip_place(nt_img *dst, const nt_img *src, const nt_pip *p)` and `void nt_blit(...)` (`compositor.h:44,45`); `nt_img { w, h, px }`, `nt_pip { x, y, w, h, border, border_rgba, opacity, mode }`, `NT_SCALE_NEAREST`/`NT_SCALE_BILINEAR` |
| In-place, no allocation, no libc | builds for the target freestanding: `clang --target=aarch64-linux-gnu -O2 -ffreestanding -fno-builtin -nostdlib -fPIC -c` → no undefined symbols; `llvm-size` `.text = 2164` bytes (`nt_pip_place` `0x538`, `nt_blit` `0x33c`). It would fit in a mod's `.so` without touching its cost budget |
| Refuses before writing | 8 negative `NT_PIP_E_*` codes (`compositor.h:28-35`); every check precedes the first `str` (`compositor.c:81-93`, then no write until `:97`) |
| Its test passes, unmodified | built from the pristine sources to a temp dir and run: `PASS 1_nearest_solid_inset … PASS 8_other_refusals` / `PASS: 0 of 8 cases failed` — 11,488 checks (289+10+580+578+2576+578+6579+298), exit 0; those 8 are still green inside the 17-case run of §4.4 |
| Blends `s` over `d` at constant alpha, exactly | `blend()` `compositor.c:14-27`, `t = s*a + d*(255-a) + 128` then `(t + (t>>8)) >> 8`; `a == 255` returns `s`, `a == 0` returns `d` (both free) |
| Clips, borders, and scales corner-centre to corner-centre | border `compositor.c:97-109`, inset loop `compositor.c:117-128`; bilinear is 8-bit fixed point, no floats |

### 4.2 How it maps onto route (a)

The hook body becomes, in one sentence: `nt_frame_composite(x0, 0x7e9000, &bitmap, &p); return real_push_frame(a, b, c);`

```
at 0xe24 (currently: mov w0,#0 ; ret)
  frame  = the pixels at x0, len 0x7e9000                 ← the only thing still needed from §5
  bitmap = { w: src_w, h: src_h, px: <inset from fb_shared slot, byte order fixed> }
  p      = { x, y, w, h, border: 2, border_rgba: <panel order>, opacity: 0..255,
             mode: NT_SCALE_NEAREST | NT_SCALE_BILINEAR, alpha: NT_ALPHA_INSET | NT_ALPHA_SRC }
  nt_frame_composite(frame, 0x7e9000, &bitmap, &p)        ← 0 or a refusal code; refusal writes nothing
  then fall through to 0xe08-0xe20 unchanged              ← br x16, the vendor frame still goes out
```

Everything the compositor needs at the hook is now the **base pointer alone**: 1920x1080 and the
`0x7e9000` length are compiled into the module (constants, not arguments), so a wrong stride is not
expressible and a short or padded buffer is refused rather than sheared. Geometry, opacity, scale,
border and alpha mode are mod-owned config, as `PIP` §3 step 8 already assumed. §4.4 is what changed.

### 4.3 How it maps onto route (c)

Same call, different destination: `dst` is the mod's own 1920x1080 working buffer, which starts as a
copy of the frame the hook was handed (or of `fb_shared`, if the read half is not available yet), and
the result is what `inject_thread_fn` publishes. The difference from (a) is only *where the pointer
points* and *who presents*:

```
read frame (hook, or fb_shared)  →  composite = copy of frame
                                 →  nt_frame_composite(composite, 0x7e9000, &bitmap, &p)
                                 →  publish: pread-style write into each g_framebuffer (8.29 MB x n)
                                 →  inject_ui_repaint pokes /dev/input/event0
```

Route (c) needs one extra buffer of 8,294,400 B and a full-frame copy per frame; route (a) needs
neither, because `nt_frame_composite` blends where it is given the pointer. The same function serves
both routes with no edit and no difference except which buffer it is handed.

### 4.4 What now EXISTS — the full-frame composite (this section used to be "what it needs to be given")

| | |
|---|---|
| Entry points | `int nt_frame_composite(unsigned char *frame, unsigned long len, const nt_img *ov, const nt_frame_pip *p)` for the full geometry, and `int nt_frame_blit(frame, len, ov, x, y, opacity, alpha)` for the plain "put it here, unscaled" call (`compositor.h:93-103`). `nt_frame_pip` adds `alpha` to `nt_pip` and reuses the same `x, y, w, h, border, border_rgba, opacity, mode` |
| The frame description is now compiled in, not supplied | `NT_FRAME_W 1920u`, `NT_FRAME_H 1080u`, `NT_FRAME_STRIDE 7680u`, `NT_FRAME_BYTES 8294400ul` (`compositor.h:60-63`). The caller passes a **length**, never a stride: `len != NT_FRAME_BYTES` is `NT_FRAME_E_LEN` (`-2`), so §3.2's equality is enforced at the boundary and a padded or short buffer cannot be silently sheared |
| In place — no spare buffer | the frame is walked as `unsigned int *dst` and each word is read, blended and written back (`compositor.c:192,232`). Route (a)'s traffic is the inset only; there is no 8.29 MB copy anywhere in the call, and no allocation |
| Refuses, never truncates | 10 codes, `NT_FRAME_OK 0` and `NT_FRAME_E_* -1..-10` (`compositor.h:81-91`); every check precedes the first store (`compositor.c:172-190`), and a refusal leaves all 8,294,400 bytes as they were — each test asserts that across the whole frame |
| Bounds are computed | the inset extent is built in `i64` so `x + w` cannot wrap; `NT_FRAME_E_OVERFLOW` (`-9`) if it would not fit in an `int`; `NT_FRAME_E_OFFSCREEN` (`-10`) if `x0 >= 1920` or `y0 >= 1080` or `x1 <= 0` or `y1 <= 0`, i.e. the rect lies wholly outside; otherwise each edge is clamped independently to `[0,1920) x [0,1080)` and the source index is taken from the **unclamped** origin, so a straddling inset maps the right pixels. The border rect is clipped separately, skips the inset's own pixels, and still draws when `opacity == 0` (matching `nt_pip_place`) |
| Alpha modes | `NT_ALPHA_INSET` — `p->opacity` as constant coverage, exactly the old `blend(s, d, a)`. `NT_ALPHA_SRC` — per-pixel coverage from the **low byte** of the source word (`s & 0xff`, the `A` of `A,B,G,R`, §3.3) times `p->opacity` / 255, and the frame's own alpha lane is preserved: `out = (out & 0xffffff00u) \| (d & 0xffu)`, because coverage is not colour |
| Fast path | `mode == NT_SCALE_NEAREST && p->w == ov->w && p->h == ov->h` sets `one_to_one` and skips `map_pos` altogether (`compositor.c:217`); the 1:1 blit is then one blend per pixel |
| Tests | `pip/compositor_test.c`, 17 cases: the original 8 unmodified (11,488 checks) plus 9 new — `9_frame_1to1_blit`, `10_frame_corners` (all four), `11_frame_edge_straddle` (one per edge), `12_frame_zero_inset`, `13_frame_overlay_larger` (overlay > frame, scaled and 1:1), `14_frame_unaligned_x`, `15_frame_alpha_extremes` (0/128/255 × inset/src), `16_frame_refusals` (all 10 codes + boundaries), `17_frame_matches_pip_place` — a differential oracle that runs the untouched `nt_pip_place` on a copied frame and requires the 8,294,400-byte result to be byte-identical over 10 configurations. Run: `PASS: 0 of 17 cases failed`, exit 0 |
| Refusal codes are pinned by literals | the new cases compare against `-1..-10`, not the macros, so a renumbering of `NT_FRAME_E_*` breaks the test instead of the caller |
| Target build | `build.ps1 -Name compositor -Src pip/compositor.c -Include pip` → `out/compositor.so`, 5,720 B, `elf64-littleaarch64`, `SharedObject`, **no `PT_INTERP`, no `DT_NEEDED`**, `.text 0xe30` (3,632 B, up from 2,164 B for the whole module before this work); `llvm-nm --print-size` gives `nt_frame_composite` 0x518 (1,304 B), `nt_frame_blit` 0x44 (68 B). `llvm-nm -u out/compositor.so` prints nothing; every function is local (`.hidden`): `t nt_pip_place`, `t nt_blit`, `t nt_frame_composite`, `t nt_frame_blit`. The only header added is `<stddef.h>` (freestanding) for the `size_t` alignment test |

The one assumption the new code *does* hard-code is the panel: 1920x1080 at exactly `0x7e9000`. If a
device shows a different geometry, `NT_FRAME_W/H/STRIDE/BYTES` is the single place it changes, and the
length check turns every other caller into a refusal rather than a corruption.

### 4.5 What is still open (this section used to be "what it currently assumes that would have to change")

Rows 1-5 are the same five assumptions, re-scored now that the composite exists.

| # | Assumption | Status |
|---|---|---|
| 1 | `nt_img` has **no stride field** | **Half closed.** Closed for the frame: the framebuffer's stride *is* `1920*4`, so it is a constant and the module refuses any other length. Still open for the *bitmap*: `wire.h:21,27` carries an explicit `stride` and accepts padding (`stride >= w*4`), so a padded NTF1 record still has to be repacked at the boundary (or `nt_img` gains the field, as `color.h` already has it) |
| 2 | Constant alpha only; the source's alpha lane is blended as colour | **Closed**, by `NT_ALPHA_SRC` (§4.4): per-pixel coverage from the low byte, alpha lane of the frame preserved. No change to `blend`'s contract — it is a caller-side mode |
| 3 | "Byte order does not matter" | **Unchanged, still a boundary concern.** The composite is byte-order agnostic for colour words; byte order only becomes semantic under `NT_ALPHA_SRC`, where the low byte is taken as coverage, which is only true in the canvas convention `A,B,G,R`. An `R,G,B,A` bitmap would give 100 % or 0 % coverage from blue. Fix at the call site with a rotate (`ror #8`), not with `nt_color_swap_rb` (§3.3) |
| 4 | `dst` is writable, stable, not overlapping anything | **Still open, and outside any freestanding compositor.** At route (a)'s hook `dst` is memory the vendor may still be DMA-ing from; there is still no fence, refcount or ownership in the ABI (§2.1). Route (c) remains the version that removes the assumption, and the composite drops into it unchanged |
| 5 | Cost is irrelevant | **Measured now** — §4.6. The full-frame 1:1 composite is the worst case the API allows (2,073,600 px through the blend), and it is quoted there per frame and per pixel |

Two things the module still cannot do and is not asked to: it never *finds* the framebuffer (that is the
`/proc/self/maps` scan, §3.1) and it never *presents* (that is `push_frame` or the `input_event` poke).
Both stay outside it, which is why it drops into (a) or (c) with no edit.

### 4.6 The measured cost of the full-frame composite

`bench_frame()` in `pip/compositor_test.c` composites a **full 1920x1080 overlay into a full
1920x1080 frame, in place** — the maximum work route (a) can ask for, since a real inset is smaller —
and prints `total / per_frame / ns-per-pixel`. Host: x86-64 Windows, `clang -O2 -Wall -Wextra
-Werror`, `out/compositor_test.exe` (project `build.ps1`). Quoted verbatim from the run:

```
BENCH full-frame composite: 1920x1080 overlay -> 1920x1080 frame, in place
BENCH opacity=255 nearest 1:1  reps=20  total=52.0 ms  per_frame=2.600 ms  1.254 ns/px
BENCH verify: frame==overlay yes (first word 0x203040FF, last 0x202FE300)
BENCH opacity=128 nearest 1:1  reps=10  total=79.0 ms  per_frame=7.900 ms  3.810 ns/px
BENCH opacity=255 bilinear 1:1  reps=5  total=100.0 ms  per_frame=20.000 ms  9.645 ns/px
BENCH alpha=src(0xFF) nearest 1:1  reps=20  total=169.0 ms  per_frame=8.450 ms  4.075 ns/px
```

A second run of the same binary, for variance: `per_frame=2.750 ms` (opaque nearest), `7.800 ms`
(opacity 128), `20.000 ms` (bilinear), `8.800 ms` (`alpha=src`) — i.e. **±0.15 ms** on the
2.6 ms figure, and the bilinear path is the stable, dominant one.

Read it as four points on the same 2,073,600-px frame:

* **Opaque nearest 1:1 — 2.600 ms**, `1.254 ns/px`. This is the floor: one word in, one blend, one word
  out, no `map_pos`. `verify` shows the result is the overlay bit-for-bit (first word `0x203040FF`,
  last `0x202FE300`), i.e. `a == 255` really does return the source without arithmetic.
* **Half opacity — 7.900 ms**, `3.810 ns/px`: 3.0x the opaque path for the same traffic, because the
  general `blend` runs instead of the `a == 255` shortcut.
* **Bilinear 1:1 — 20.000 ms**, `9.645 ns/px`: 7.7x the nearest path. The mappings are the identity
  here, so every fraction is 0 — and `sample_bilinear` still runs for every pixel, four taps and the
  fixed-point normalisation each time. This is the inside of `map_pos`/`sample_bilinear` that §2.1
  blamed, now counted: bilinear costs 7.7x even when there is nothing to interpolate.
* **`NT_ALPHA_SRC` — 8.450 ms**, `4.075 ns/px`: per-pixel coverage costs 1.6 ms more than constant
  alpha at the same size, and that is the price of keyed/rounded insets.

Scale to a real inset by pixel count: a 640x360 overlay is 230,400 px = 11.1 % of these numbers
(≈0.29 ms opaque nearest, ≈2.22 ms bilinear), and the vendor-documented 320x180 Camera PiP is 2.8 %
(≈0.07 ms nearest). This supersedes nothing in §2.1 — the `nt_pip_place` inset-only measurement there
(0.665 ms nearest / 2.121 ms bilinear for 640x360) stays valid for the less general call — but it does
mean the composited full frame costs **2.6 ms**, not the ~41.47 M-instruction byte loop §2.3 counted,
on the same host. Device timings remain UNKNOWN; the instruction counts and these host figures are what
we have. Guard against regression by rerunning the benchmark, not by trusting this table.

---

## 5. The one on-device experiment that proves the real frame is still available at the hook

Everything in §2 waits on one question: **is the buffer the hook is handed a live 1920x1080 frame?**
One experiment answers it, and it also settles byte order and stride in the same run.

**Build a pass-through probe.** ~25 lines, modelled exactly on the hook's own prologue and epilogue:
`natartos_mod_init(resolve)` calls `resolve((void *)-1, "duss_hal_display_push_frame")` (the
`RTLD_NEXT` idiom `ov` already uses at `0x23b4-0x23c0`) and stores it in a global. The export
`duss_hal_display_push_frame(x0, w1, x2)` copies no pixels on the normal path — it **prints the three
arguments** to `/data/local/tmp/natartos.log`, and on the 200th call only, writes the `0x7e9000` bytes
starting at the pointer in `x0` to `/data/local/tmp/push_probe.bin`. Then it tail-branches to the saved
original with the three arguments untouched — the `e10-e20` shape, 5 instructions. It never
suppresses, never sets `g_inject_active`, never writes a framebuffer.

**Install only the probe**: remove the `enabled/hook_overlay.so` marker (so `ov` is not preloaded and
its `0x17e0`-style teardown is not involved), keep Real View live, one launch.

**The check, and why it is decisive:**

1. The panel keeps showing the flight view throughout, because the probe forwards every push. If the
   buffer in `x0` were a scratch, stale or handle-only value, the picture could not be the flight view
   — the vendor is being called with that same `x0`. So the two observations are tied to one pointer.
2. Pull the file and decode it: `ffmpeg -f rawvideo -pix_fmt bgra -s 1920x1080 -i push_probe.bin -frames:v 1 probe_bgra.png`,
   then repeat with `-pix_fmt rgba`. Exactly one of the two looks like what the wearer sees; the other
   has red and blue exchanged. That single pair of commands therefore settles **byte order**, and a
   clean 1920x1080 decode with no shear settles **stride = 0x1E00**.
3. `x0` in the log line settles whether the argument is a pixel pointer (decodes) or something that
   must be dereferenced once (garbage, with a plausible pointer inside it). If it is the latter, repeat
   with a single `ldr` — same file, same check.

**What each outcome licenses:** a clean decode at `x0` proves the read half and unlocks routes (a) and
(c) — the frame can be both read and written in place. A clean decode only after one dereference
proves the same with one more instruction. Garbage at every offset means the real frame is not
reachable from this hook and only route (b) remains.

---

## 6. OPEN — what this doc does not settle

| # | UNKNOWN | Why it matters | One command / test that settles it |
|---|---|---|---|
| 1 | meaning, layout and writability of `push_frame`'s `x0/w1/x2` | blocks the read half of (a) and (c) | §5 |
| 2 | panel byte order | decides rotate-vs-swap at the boundary (§3.3) | §5 item 2 (both `-pix_fmt` variants) |
| 3 | whether the vendor re-pushes from the same buffer, so an in-place blend is stable | decides whether (a) compounds or is safe | §5, then take two frames 1 s apart and `cmp` the untouched region |
| 4 | how many buffers `g_fb_count` is on a live device (1-4) | route (c) cost is linear in it, at 8.29 MB and 41.47 M instructions each | the probe logs `g_fb_count`-equivalent: `grep dmabuf /proc/$(pidof dji_glasses)/maps` and count `0x7e9000`-sized regions |
| 5 | whether a second composited surface exists at all — **lead exists, unverified**: a third-party note reports `VOP 0: plane 4 - video: 1440x1080 yuv420sp-8` beside `plane 5 - gfx0: 1920x1080 argb8888`, readoutable via `/proc/display/testcmd` (REPORTED-BY-SOURCE, taken with no mod active — `VMS2A-PROTOCOL` §13) | the entire of route (b) | `ls -l /dev/dri /dev/graphics` on device and `grep -c -E "plane\|overlay\|hwc" /proc/$(pidof dji_glasses)/maps`; plus `llvm-strings` over any vendor `.so` that owns `duss_hal_display_*` for `plane`/`layer`/`crtc`. Cheapest first: `cat /proc/display/plane` and one `readoutframe` **with the mod injecting** (`VMS2A-PROTOCOL` §13) |
| 6 | device timing for any route | the host numbers in §2 and §4.6 are x86-64 at `-O2`, not the goggles; §4.6 measures the full-frame composite at **2.600 ms**, so this is the last gap | the probe's own log timestamps either side of `nt_frame_composite` at 1920x1080 |
| 7 | whether the `0x40044590` ioctl the mod swallows is the present call | would make the present path directly interceptable | `strace -f -e trace=ioctl -p $(pidof dji_glasses)` while a framebuffer write is poked |
