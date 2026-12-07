# Frame-file loading into the display

The SIGURG path opens `/data/local/tmp/fb_write.bin` read-only and reads one frame
into the display buffer. Flags 0 correspond to read-only access. The operation
loads file pixels into the display; it does not save display pixels into a file.

The expected full frame is 1920 x 1080 x 4 = 8,294,400 bytes. A separate sustained
injection mode has different presentation behavior and must not be conflated
with this one-shot path. The sections below detail checks, outcomes and limits.

---

## 1. There is no `fb_write.bin` reference

`fb_write.bin` is not a file in the tree. It is a **string literal inside `hook_overlay.so`**, and it is
the only reference that contains it at all:



The two hits are the path and the log tag:



Both live in `.rodata` (VMA `0x3030`, size `0x780`, file offset == VMA for this section), so the
literal `0x3740` used in the code below is exactly the start of `"/data/local/tmp/fb_write.bin"`.
Confirmed by reading the section. Note the compiler deduplicated the common `/data/local/tmp/` prefix,
so `0x3740` is that shared prefix followed by the `fb_write.bin` tail at `0x3750`:



This is why the two path starts are 0x20 apart: three files under one prefix, `fb_shared` at `0x3720`,
`fb_write.bin` at `0x3740`, `screencap.bin` at `0x3760`. The last two are a pair of sibling
single-frame readouts — one inbound, one outbound — and that pairing is the whole story.

## 2. The handler and its installation

`init_hook` installs three handlers by `rt_sigaction` (`x8 = 0x86` = 134):

| address | signal | handler |
|---|---|---|
| `0x398` `mov x0, #0x1c` (28) | SIGWINCH | `sigwinch_handler` `0x1e40` (`add x5, x5, #0xe40` @`0x390`) |
| `0x3c4` `mov x0, #0x17` (23) | **SIGURG** | **`sigurg_handler` `0xf90`** (`add x5, x5, #0xf90` @`0x3c0`) |
| `0x3e4` `mov x0, #0xa` (10) | SIGUSR1 | `sigusr1_handler` `0x5b0` |

`sigurg_handler` is `0xf90`–`0x1190`, immediately followed by `inject_ui_repaint` at `0x1194`.

## 3. The open



The register setup, named:

- `0xfa0`–`0xfac` — path: `0x3000 + 0x6d0 + 0x70` = **`0x3740`** = `/data/local/tmp/fb_write.bin`.
- `0xfb0` — `mov x0, #-0x64` = `-100` = `AT_FDCWD`.
- `0xfb4` — `mov x2, #0x0` = **flags 0 = `O_RDONLY`**. This is the instruction the finding quotes.
- `0xfb8` — `mov x3, #0x0` = mode `0` (ignored without `O_CREAT`; the register is then reused as the
  byte accumulator, starting at 0).
- `0xfbc` — `mov x8, #0x38` = **56 = `openat`** on aarch64.
- `0xfc0` — `svc #0`.
- `0xfc4` — `tbnz w0, #0x1f, 0x1170`; a negative return (error) jumps to the epilogue.

So far the finding is correct: **the open uses flags 0.**

## 4. The syscall that follows — this is where the finding breaks

```
     ff8: f9400921    	ldr	x1, [x9, #0x10]
     ffc: cb0300e2    	sub	x2, x7, x3
     1000: f140405f   	cmp	x2, #0x10, lsl #12      // =0x10000
     1004: aa0403e0   	mov	x0, x4
     1008: 9a86d042   	csel	x2, x2, x6, le
     100c: 8b030021   	add	x1, x1, x3
     1010: d28007e8   	mov	x8, #0x3f               // =63
     1014: d4000001   	svc	#0
     1018: f100001f   	cmp	x0, #0x0
     101c: 54fffe8c   	b.gt	0xfec <sigurg_handler+0x5c>
```

`0x1010: mov x8, #0x3f` = **63**. On **aarch64**, syscall 63 is **`read`** and 64 is `write`. The
argument registers are set up as `read(fd, buf, len)`:

- `0x1004` — `x0 = x4` = the fd returned by the open at `0xfc0`.
- `0x100c` — `x1 = [x9, #0x10] + x3`, where `x9 = g_inject_fd + 0x10` = `0x20010`, so `x1` is loaded
  from `0x20020` — the base pointer of framebuffer[0], plus the running offset `x3`.
- `0xffc`/`0x1008` — `x2` = remaining bytes, capped at `0x10000` per call.

This is **`read(fd, framebuffer[0] + offset, len)`**: the file is the *source*, the framebuffer is the
*destination*. Flags 0 (`O_RDONLY`) is not a mistake here — it is the only flag that works with this
call. A `write` here would return `EBADF` precisely because the fd is read-only, which is the mirror
image of what the finding assumed.

The function then closes and checks the total:

```
     1020: aa0403e0    	mov	x0, x4
     1024: d2800728    	mov	x8, #0x39               // =57 close
     1028: d4000001    	svc	#0
     102c: f15fa47f    	cmp	x3, #0x7e9, lsl #12     // =0x7e9000
     1030: 54000a01    	b.ne	0x1170 <sigurg_handler+0x1e0>
```

`0x7e9000` = 8,294,400 = `1920 * 1080 * 4` — one full RGBA frame, exactly the unit `screencap.bin`
uses. If the read total is not one whole frame the handler bails. If it is, it mirrors that frame into
every other framebuffer and then logs:

```
     1048: f8667804    	ldr	x4, [x0, x6, lsl #3]    ; other framebuffer base
     1050: f9400003    	ldr	x3, [x0]                ; framebuffer[0] base
     1058: 38616862    	ldrb	w2, [x3, x1]
     105c: 38216882    	strb	w2, [x4, x1]            ; copy frame 0 -> frame i
     ...
     10d0: d0000003    	adrp	x3, 0x3000
     10d8: 9105c063    	add	x3, x3, #0x170          ; 0x3170 "fb_write: OK"
     ...
     1134: d2808822    	mov	x2, #0x441              ; O_WRONLY|O_CREAT|O_APPEND
     1138: d2803483    	mov	x3, #0x1a4              ; 0644
     113c: d2800708    	mov	x8, #0x38               ; 56 openat  -> 0x3050 natartos.log
     115c: d2800808    	mov	x8, #0x40               ; 64 write   -> the log line
```

`0x10d8` is the **only** reference to `0x3170` in the whole `.text` (verified by sweeping all 95
`adrp ..., 0x3000` sites, and by confirming there is no relocation, no literal-pool dword `0x3170` in
`.rodata`/`.data` and no `movz`/`movk` forming it). It composes the line `[overlay] fb_write: OK` —
`'['` hardcoded at `0x1078`, the literal `overlay` from `0x3048` copied via `0x1084`
(`0x3000 + 0x47`, indexed from 2 to skip the hardcoded `'o'` at `0x108c`), `']'` at `0x10e0`, `' '` at
`0x10f0`, `fb_write: OK` from `0x3170`, `'\n'` at `0x1124` — and
writes it to `/data/local/tmp/natartos.log` (`0x3050`) opened with `0x441` at `0x1134`.

Note the shape of the bug the finding mis-identified: `0x1134` uses `0x441` and `0x1e98` uses `0x241`,
because *those* sites really do write. `0xfb4` uses 0 because that site reads. The module is consistent
with itself.

## 5. The direction table — perfect correlation, no exceptions

Every `openat` in `hook_overlay.so`, its flag immediate, and the data syscall it is paired with:

| open site | path literal | flags | data syscall | direction |
|---|---|---|---|---|
| `0x5f8` | `0x36f0` `/proc/self/maps` | `0x0` @`0x5f0` | `0x3f`=**63 read** @`0x768` | file → memory (`find_all_framebuffers`) |
| **`0xfbc`** | **`0x3740` `fb_write.bin`** | **`0x0` @`0xfb4`** | **`0x3f`=63 read @`0x1010`** | **file → framebuffer** |
| `0x1ea0` | `0x3760` `screencap.bin` | `0x241` @`0x1e98` | `0x40`=**64 write** @`0x1f00` | framebuffer → file |
| `0x113c` | `0x3050` `natartos.log` | `0x441` @`0x1134` | `0x40`=64 write @`0x115c` | log line → file |
| `0x548` | `0x36d0` `screencap.log` | `0x241` @`0x540` | `0x40`=64 write @`0x588` | log line → file |

Flags 0 ⟺ syscall 63. Flags `0x241`/`0x441`/`0x1` ⟺ syscall 64. There is **no** site where flags 0
is followed by a write.

The positive control, quoted in full — the sibling the finding says "kept `0x241`":

```
    1e88: d0000001    	adrp	x1, 0x3000
    1e8c: 911b4021    	add	x1, x1, #0x6d0
    1e90: 91024021    	add	x1, x1, #0x90           ; 0x3760 /data/local/tmp/screencap.bin
    1e94: 92800c60    	mov	x0, #-0x64              ; AT_FDCWD
    1e98: d2804822    	mov	x2, #0x241              ; O_WRONLY|O_CREAT|O_TRUNC
    1e9c: d28036c3    	mov	x3, #0x1b6              ; 0666
    1ea0: d2800708    	mov	x8, #0x38               ; 56 openat
    1ea4: d4000001    	svc	#0
    ...
    1f00: d2800808    	mov	x8, #0x40               ; 64 write
    1f04: d4000001    	svc	#0
```

`screencap.bin` writes out; `fb_write.bin` reads in. They are not two versions of one function with a
flag lost at `0xfb4` — they are opposite directions, and each is internally correct.

## 6. Why the finding looked true

The finding transcribes `0x1010` as a write. On **x86-64** `1` is `write`; on **aarch64** `64` is
`write` and `63` is `read`. Reading `0x3f`/`0x40` as "write" makes flags 0 look fatal: a read-only fd
cannot be written, so `0x1030`'s equality test can never pass and `0x3170` looks dead. The premise
that generates the conclusion is the syscall number, and it is wrong.

## 7. Consequence

**Feature that depends on the path:** nothing writes to `fb_write.bin`; the path is a *one-shot
framebuffer upload*. `kill -URG` on `dji_glasses` makes `sigurg_handler` read a pre-baked
1920×1080 RGBA frame from `/data/local/tmp/fb_write.bin`, blit it into framebuffer[0], mirror that
frame into every other framebuffer, and append `[overlay] fb_write: OK` to `natartos.log`. Per
`docs/FEATURE-CAMERA-PIP.md` §8 it does **not** set `g_inject_active`, so stock pushes resume
immediately — it is a one-shot static image on the display (a test pattern / static overlay), not a
live video channel.

**What the user observes when it fails:** nothing at all, and no log line. Every failure exit in
`sigurg_handler` jumps to the bare epilogue at `0x1170` (`ldp x29, x30, [sp], #0x110` / `ret`), which
logs nothing: `0xfc4` (open failed), `0x1030` (wrong byte count), and `0xf9c` (no framebuffers) all
land there. Since no reference ships a `fb_write.bin`, the **default** behaviour of `kill -URG` is a
silent no-op — the file is absent, the open fails with `ENOENT`, and `0xfc4` bails. That silence is
what makes the path look dead, but it is an absent *input*, not broken code.

**Is `fb_write: OK` unreachable? No.** It is reachable exactly when the precondition holds: a
`fb_write.bin` of precisely 8,294,400 bytes exists. Then the read totals `0x7e9000`, `0x1030`'s `b.ne`
is not taken, and control reaches `0x10d0`–`0x10d8`. The message is gated on an input file, not on a
flags bug.

**Does the inferred `O_CREAT`/`O_TRUNC` contradict flags 0?** No, and the premise needs correcting on
two counts. First, flags are not in the string table — they are immediates in `.text`; the string
table only proves the path literal exists. Second, nothing infers `O_CREAT`/`O_TRUNC` for
`fb_write.bin`. The `0x241` immediate at `0x1e98` belongs to `screencap.bin` at `0x3760`, a different
literal. The two paths are adjacent in `.rodata` because they are the inbound and outbound halves of
one framebuffer-readout pair, which is exactly the reading the instruction reference supports. There is no
contradiction to resolve.

## 8. Cross-check against the other docs

**`docs/TELEMETRY-HINTS.md` — does not touch this path.** It contains no mention of `fb_write`,
`fb_write.bin`, `SIGURG` or `sigurg_handler`; `grep -n -i "fb_write\|dvr-path"` exits 1. It discusses
`fb_shared`, `fb_stop`, `fb_override` and `hook_overlay.so`'s `duss_hal_display_push_frame`, but the
SIGURG upload path is absent. It therefore cannot be assuming the path works — the task's premise that
this doc covers it is wrong, and no correction is needed there.

**`docs/DVR-PATH.md` — carried the same reversal, now corrected there.** It used to conclude the path was
dead, by the same mis-transcription. **As of the 2026-12 pass its §3.3 states the read direction** and its
"Corrections from review" §1 records the fix, so what follows is history, kept because the old wording is
still quoted in review ledgers. Its old §5 line 224 read "opens `fb_write.bin` with **flags 0**, then
`write`s 0x7e9000 bytes from framebuffer[0] with syscall `0x40`" — the syscall at `0x1010` is `0x3f`, not
`0x40`; `0x40` appears at `0x115c`, writing the log line to `natartos.log`. Its old line 225 ("the writes
cannot total 0x7e9000, so this path is dead as shipped"), old §6 line 360 (the route-comparison cell
"never-working `fb_write.bin` … unreachable as shipped") and old line 38 ("the `fb_write.bin` write path")
all carried it. Those line numbers no longer resolve: the section grew by ~164 lines and the passage is
now §3.3, so cite the section. The conclusion DVR-PATH needed (the tree contains no recorder; the nearest
thing is a single-frame readout) survives untouched, and its `screencap.bin` half was always correct.

Three other docs already carried the correct reading and still do — they contradicted DVR-PATH.md §5:

- `docs/FEATURE-CAMERA-PIP.md` §8: "It opens `/data/local/tmp/fb_write.bin` read-only, `read`s it into
  `g_framebuffers[0]` and copies that to the rest… `1010: mov x8, #0x3f` (read)". Correct.
- `docs/FEATURE-FONT-ENGINE.md` §7: refers to "the one-shot SIGURG path (#2)" that "does not set the
  flag". Correct, and consistent with the mirror-only behaviour.
- `docs/PLUGIN-MODULE-MAP.md` §7: "23 (SIGURG)→`sigurg_handler`, which reads `fb_write.bin` **into**
  the display". Correct.

So the workspace contained the refutation of its own DVR-PATH.md §5 in three places, and the fourth place —
DVR-PATH itself — has since been corrected (§3.3).

## 9. The one on-device command

The discriminator is whether the handler **creates** the file. A writer opened with `O_CREAT` (`0x241`)
would create it; a reader with `O_RDONLY` will not. Since no reference ships the file, this needs no
setup and one command settles it:

```
adb shell 'rm -f /data/local/tmp/fb_write.bin; kill -URG $(pidof dji_glasses); sleep 1; \
           ls -l /data/local/tmp/fb_write.bin; grep "fb_write" /data/local/tmp/natartos.log'
```

Expected, and what confirms the refutation: `ls` reports `No such file or directory`, and the `grep`
finds nothing. Absence of the file after SIGURG proves flags 0 is `O_RDONLY` and that the path is not a
writer; the empty log proves the failure is silent as described in §7. If instead the command leaves a
file behind, the finding would be vindicated — it will not.

Positive control, proving `fb_write: OK` is reachable rather than unreachable:

```
adb shell 'head -c 8294400 /dev/zero > /data/local/tmp/fb_write.bin; \
           kill -URG $(pidof dji_glasses); sleep 1; grep -c "fb_write: OK" /data/local/tmp/natartos.log'
```

`1` confirms the read completed one full frame, the mirror ran, and the message was logged. (`8294400`
is `0x7e9000` = 1920×1080×4; any other length leaves `0x1030`'s `b.ne` taken and logs nothing.)

If the device carries a static `strace`, the direct form — and the one that would have prevented this
finding — reads:

```
adb shell 'strace -f -e trace=openat,read,write -p $(pidof dji_glasses) & sleep 1; \
           kill -URG $(pidof dji_glasses); sleep 1; kill %1'
```

which should show `openat(AT_FDCWD, "/data/local/tmp/fb_write.bin", O_RDONLY) = 3` followed by
`read(3, ..., 8294400)`, and no `write` against fd 3.

## 10. Still open

- Whether the mirrored frame survives the next stock push is **UNKNOWN**. `sigurg_handler` never
  touches `g_inject_active` (`0x20040`): the only non-stack store in the whole function is the
  framebuffer mirror at `0x105c: strb w2, [x4, x1]`, and its `adrp x11, 0x20000` at `0xfd0` is used
  only to load framebuffer base pointers (`0xff8`, `0x1048`, `0x1050`). So the next stock
  `duss_hal_display_push_frame` should overwrite the uploaded frame. The §9 positive control shows the
  panel contents and whether it persists.
- Nothing in the tree sends SIGURG. `grep -rn SIGURG` finds only documentation, so the trigger is an
  external `kill -URG <pid>`; no product path drives this upload today.
- `find_all_framebuffers` (`0x5e0`) parses **`/proc/self/maps`** as a newline-separated list of
  `dmabuf` mappings into the pointer array at `0x20020`: the open at `0x5f8` builds `0x36f0` from
  `0x3000 + 0x6d0 + 0x20` (`5e0 adrp` · `5e4 add #0x6d0` · `5e8 add #0x20`), and `llvm-strings -t x`
  gives `36f0 /proc/self/maps`. It does **not** parse `/data/local/tmp/fb_shared` — `0x3720` is opened
  by `watcher_thread_fn` instead (`a08: add x1, x21, #0x50`, `x21 = 0x36d0`). Corrected 2026-12 against
  `llvm-readobj -d`; `docs/PIP-DECISION.md` §S5 had already flagged this cell as the only wrong copy. The
  format of that list beyond "newline-separated, ≤511 entries" is still not established here.
