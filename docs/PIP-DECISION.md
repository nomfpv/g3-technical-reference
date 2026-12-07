# PIP-DECISION — the observation order, the three wirings, and the one to try

This is the decision half of `docs/PIP-COMPOSITE-PATH.md`. That doc proved the obstacle (the shipped
hook replaces the flight view instead of compositing over it) and closed the software half: the
composite now exists and is tested (`nt_frame_composite`, §4.4-§4.6 there, **2.600 ms** for a full
1920x1080 overlay on the x86-64 host). What was left as an open item —

> "device readability/writability of `x0`, bitmap stride and byte order at the boundary, DMA safety"

— is turned here into a fixed order of observations, and then into a choice of how to wire the
composite once the answers are in. **Nothing in this doc is a device result.** Every row says what is
SPECIFIED, what is INFERRED and what is UNKNOWN today.

Grades: **SPECIFIED** = a quoted reference byte, instruction or arithmetic shows it, and where I checked it
myself today that is noted · **REPORTED-BY-SOURCE** = a third party states it from their unit ·
**INFERRED** = a name, a neighbour, or shipped behaviour implies it · **UNKNOWN** = nothing we hold
addresses it, and the row names the one command that would.



---

## 1. Settled first — the facts the procedure must not re-derive

These seven are SPECIFIED, and each one removes a question from §2.

| # | Fact | Evidence | Grade |
|---|---|---|---|
| S1 | The display surface is 1920x1080, 32 bpp, stride `0x1E00`, total **exactly** `0x7e9000` = 8,294,400 B. The size is an equality test, not a floor | `PIP-COMPOSITE-PATH` §3.2 arithmetic; `fbrecv` `40069c mov w3,#0x780` · `400694 mov w4,#0x438` · `400750 mov x7,#0x1e00`; `ov` `704: cmp x0,#0x7e9,lsl #12` | SPECIFIED |
| S2 | The hook sees **every** push with `x0/w1/x2` intact and never dereferences any of them | `PIP-COMPOSITE-PATH` §1.2: `dc0: mov x9,x0` · `dc4: mov w10,w1` · `dc8: mov x11,x2`, then `e10-e18` restore and `e20: br x16`; no load through `x9` in `0xdb0-0xf8c` | SPECIFIED |
| S3 | While `g_inject_active` is set the hook returns `0` **without** calling the vendor push, so injection *replaces* the flight view | `e00: ldr w0,[x5,#0x30]` · `e04: cbnz w0,0xe24` · `e24: mov w0,#0x0` · `e28: ret` | SPECIFIED |
| S4 | Display buffers are discovered by scanning **`/proc/self/maps`** for lines containing `dmabuf`, keeping regions whose size is exactly `0x7e9000`, at most 4, storing **base pointers only** — no permissions, no lengths | `ov` `5e0: adrp x1,0x3000` · `5e4: add x1,x1,#0x6d0` · `5e8: add x1,x1,#0x20` → `0x36f0`; `.rodata 36f0 /proc/self/maps` (`llvm-strings -t x`); `684-6c8` compares `0x64,0x6d,0x61,0x62,0x75,0x66` = `d,m,a,b,u,f`; `704`/`708` size + `w11 <= 3` | **SPECIFIED, reference check** |
| S5 | Because of S4, `FB-WRITE-PATH.md` §10's last bullet — "`find_all_framebuffers` parses `/data/local/tmp/fb_shared` as a newline-separated list … into `0x20020`" — is **wrong**. The open at `0x5f8` uses `0x36f0`, not `0x3720`. `FB-WRITE-PATH` §10 is the only place that says otherwise; `FEATURE-CAMERA-PIP` §1 row 3 is right | quoted above; `.rodata 3720 /data/local/tmp/fb_shared` is used by `watcher_thread_fn` (`0xa08`), not by the scan | **SPECIFIED, corrected today** |
| S6 | Injection writes full frames into those discovered buffers (`pread` into `[0]`, byte loop into the rest) and that is the shipped Display Overlay feature; presentation is forced by synthetic `input_event` writes | `1d04: ldr x1,[x5,#0x10]` · `1d50-1d60` byte copy · `1254: mov x8,#0x40`; `manifest.json` "overlay … GOT-patches push_frame for frame injection (Doom/Stream), DMA-buf screencap (SIGWINCH)" | code SPECIFIED; that the panel shows it **INFERRED** (shipped, user-facing, not reproduced here) |
| S7 | A second, *one-shot* write path exists that does **not** set `g_inject_active`: SIGURG reads `/data/local/tmp/fb_write.bin` (exactly `0x7e9000` bytes) into framebuffer[0] and mirrors it to the rest, then stock pushes resume | `FB-WRITE-PATH` §3-§7: `fb4: mov x2,#0x0` (`O_RDONLY`) · `1010: mov x8,#0x3f` (**read** on aarch64) · `102c: cmp x3,#0x7e9,lsl #12` | SPECIFIED |

Two consequences that shape everything below:

- **S4 makes the pivot question cheap.** The pointer the hook receives can be compared, in-process and
  at zero risk, against the ≤4 bases the shipped code already finds. If `x0` *is* one of them, then the
  buffer we would blend into is the same memory class the shipped injector already writes — so its
  writability stops being a guess and becomes an imported fact (S6).
- **S7 is the low-risk half of the write experiments.** A one-shot upload touches the display buffer
  without arming suppression, and is undone by the next stock push — or by nothing, if it never shows.

---

## 2. The decision procedure — observations in the order that rules out the most

The order is not the order of curiosity, it is **most route-space eliminated per unit of risk**: (i)
zero-risk in-process reads, (ii) a write that touches only mod-owned memory, (iii) the one-shot vendor
upload the references already ship, (iv) sustained writes. Each row names the single command or reference
read that settles it. Stop as soon as the branch the doc needs is decided.

| # | The exact observation | What it rules out / decides | The one command or reference read | Grade today | Outcome → branch |
|---|---|---|---|---|---|
| **O1** | How many **distinct** `x0` values arrive per second, and is the sequence cyclic? | Rules out "the vendor pushes from a pointer we never see" and decides whether there is one buffer (in-place is unambiguous) or 2-4 (each push must be composited, and a worker could target the one not scanning out) | Probe of `PIP-COMPOSITE-PATH` §5 extended to log `x0 w1 x2` once a second: `adb shell 'grep push_frame /data/local/tmp/natartos.log \| tail -20'`, then `awk '{print $2}' \| sort -u \| wc -l` | UNKNOWN (that the hook fires is SPECIFIED, S2 — only the values are unknown) | 1 distinct → single buffer, W1 simplest. 2-4 → W1 still correct (composite at every push); W2 becomes possible. 0 pushes ever → the hook is not on the live path; stop |
| **O2** | **The pivot.** Is `x0` inside a `/proc/self/maps` region whose size is exactly `0x7e9000`, what are its **permissions**, and is `x0` equal to one of the ≤4 bases S4 finds? | Collapses readability + writability + "do we even own the right buffer" into one address comparison. Rules out route (a) entirely if the mapping is not writable, and rules out everything else if `x0` is not a display buffer at all | Probe logs the maps line containing `x0` (read `/proc/self/maps` in-process, find the `[start,end)` that contains it, print it verbatim). Shell fallback: `adb shell 'cat /proc/$(pidof dji_glasses)/maps \| grep -i dmabuf'`, then check which range contains `x0` and subtract start from end | INFERRED that such regions exist **and are writable** (S4 + S6: the shipped code writes them); UNKNOWN for `x0`'s specific range | `rw-s` + size `0x7e9000` + `x0` ∈ {bases} → **(a) is legal memory**; go to O5. `r--s`/`r--p` → (a) dead, use W3. Not in a `0x7e9000` region → `x0` is a copy or a handle → O3 |
| **O3** | Do the 8,294,400 bytes at `x0` decode as the picture the wearer sees — clean, sheared, or garbage — and is there a header before the pixels? | Rules out handle-vs-pointer, a wrong offset, and a stride mismatch in one readout. Also the first half of byte order | `PIP-COMPOSITE-PATH` §5 probe: on push 200 write `0x7e9000` bytes from `x0` to `/data/local/tmp/push_probe.bin`; `ffmpeg -f rawvideo -pix_fmt bgra -s 1920x1080 -i push_probe.bin -frames:v 1 p_bgra.png`, then again with `rgba`; `xxd -l 64` for a header | UNKNOWN (read half) | Clean BGRA/RGBA decode → read half SPECIFIED, stride `0x1E00` confirmed. Sheared → stride differs from S1 (then nothing in `cm` fits without a stride field). Garbage at 0 but a picture at `+0x1000` → header; keep the offset. Garbage everywhere → only a two-step deref or none; (a) needs a different source |
| **O4** | Does the vendor accept a **pointer we own** in `x0` — does the panel show a mod-owned 8,294,400 B buffer passed to `g_real_push_frame`? | Rules out the entire DMA-write family if the answer is yes: with this, W3 costs one copy plus one blend and **no write into vendor memory at all** | Probe variant: fill a `malloc`'d `0x7e9000` buffer with a recognisable pattern, `br` to the saved original with `x0` = that buffer, everything else untouched, one launch | UNKNOWN. Touches no vendor memory, but if the vendor dereferences `x0` as a handle rather than pixels the call can fault — one shot, expect a possible process restart | Yes → **W3-via-pointer**, which is cheaper than W1 (0.24 ms for a 320x180 inset, §3) *and* never writes vendor memory. No → present must go through the dmabufs (W1, or W3-by-write) |
| **O5** | Does a write into the display buffer reach the panel, and does the next stock push erase it? | Rules out "writes to this dmabuf are ignored" and "stock push clobbers instantly". The `fb_write.bin` path (S7) is the test because it is one-shot and does not arm suppression | `FB-WRITE-PATH` §9 positive control: `adb shell 'head -c 8294400 /dev/urandom > /data/local/tmp/fb_write.bin; kill -URG $(pidof dji_glasses)'`, then watch the panel and `kill -WINCH` a readout 1 s later | mechanism SPECIFIED (S7); visibility and persistence UNKNOWN | Visible and persists ≥1 s → display buffer is writable *and* scan-out visible; W1 viable. Visible <1 frame → composite must be written before the push that presents it (which is where the hook sits anyway). Nothing → writes do not reach scanout; W1 dead, O4 decides the rest |
| **O6** | Is the panel's byte order the same as the buffer's, and is the mapping 1:1 with no offset? | Decides whether a `ror #8` (canvas `A,B,G,R` → panel `B,G,R,A`) is needed per pixel, and whether an offset must be added | Compare O3's readout against a simultaneous `kill -WINCH` `screencap.bin`: identical files → same memory, same order. If they differ, `cmp -l` gives the first differing offset (= header) and the channel test is a single known pixel pushed by O5 | INFERRED panel `B,G,R,A`: `fbrecv` swaps bytes 0↔2 of stb_image's RGBA (`400af0 ldrb w2,[x0,#0x2]` … `400afc sturb w2,[x0,#-0x4]`), host `device.rs:199 pixel.swap(0,2)`; the panel itself is UNKNOWN | Same order → feed `nt_frame_composite` the panel-ordered bitmap directly. Different → one `ror #8` per source pixel at load, not per frame: do it once when the slot is read |
| **O7** | Is the frame at `x0` refreshed by the vendor between pushes, or is it the same memory we just blended into? | Rules out **double-blend**: blending translucently into a buffer that is re-pushed without refresh compounds every frame. Also decides whether the read half of W3 is live or frozen | With W1 active at opacity 128 for 60 s, take two `kill -WINCH` readouts 1 s apart and compare the inset rectangle only: `cmp -l s1.bin s2.bin \| wc -l`, plus `grep -c 'inject thr' natartos.log` to confirm no injection was running | UNKNOWN. The suppression fact (S3) means W1 only runs with injection **off**, so stock pushes are happening — the open part is whether each push carries fresh pixels | Fresh each push → translucent in-place is safe indefinitely. Same buffer re-pushed → restrict to opacity 255 / full coverage, or composite in W2's worker only |
| **O8** | Over 60 s of continuous in-place blending, how many readouts show a half-drawn inset (a tearing signature), and do push timestamps stay even? | Bounds DMA safety. This is the one row with **no clean answer**: there is no fence, refcount or ownership anywhere in the ABI (`PLUGIN-ABI-QUICKREF` §2-§3 define the mod entry, the register call and a health counter, and nothing about buffer lifetime), so "is it safe" cannot be SPECIFIED from references — only its *absence of symptoms* can be measured | 30 `kill -WINCH` readouts during continuous W1 with a 2-px diagonal inset; count frames where the diagonal is broken. Push cadence: `natartos_health_signal`/`g_push_count` (`0x20058`) delta over 10 s | absence of a fence **SPECIFIED**; the risk is **UNKNOWN** and irreducible | 0 broken frames in 30 → ship it, and keep the counter in the telemetry. Any broken frames → move the blend off the display thread (W2, needs O1 ≥ 2) or off the vendor buffer (W3, needs O4) |
| **O9** | What is the device cost per frame, and what is the device's slowdown factor against this host? | Turns the host microseconds into a device budget; if the factor is > 5, the bilinear path stops fitting a 60 Hz frame | Probe timestamps either side of `nt_frame_composite` at the real inset size; compare against §3.1's host figures | UNKNOWN (host measured, device not) | Factor ≤ 4 → all three wirings fit. Factor > 4 → nearest only, or only W1 |

**Boundary fact, not an observation (no device needed).** The *source* bitmap's stride is a `cm`
contract, not a firmware question: `cm/stream/wire.h` accepts a padded stride (`NTW_E_STRIDE` fires
only when `stride < w*4`), while `nt_img` has no stride field, so a padded NTF1 record must be repacked
before `nt_frame_composite`. **SPECIFIED** in the header; either repack at the boundary or add the field.

### 2.1 Why O2 is the pivot and the other eight are confirmations

The trio in the open item — "readability, writability, DMA safety" — is not three questions of equal
weight.

- **Readability** (O3) is the cheapest to settle and cannot be faked: either the bytes decode as the
  flight view or they do not.
- **Writability** (O2) is mostly answered *already*, by S4+S6: the shipped code writes buffers it found
  with exactly the same rule it would use on `x0`. What is genuinely unknown is only whether `x0` is
  one of *those* buffers or a different one (a copy, a stale slot, a handle). That is one `cmp` in a
  log line, not an experiment.
- **DMA safety** (O8) cannot be settled at all with what we hold. It can only be *bounded* by counting
  symptoms over 30 frames. Treat a clean 30-frame run as "not observed to tear", never as "safe".

If you only run two rows, run **O2 and O3**: they decide whether route (a) exists and whether the
composite ever gets valid pixels. O1, O4-O9 order the *fallbacks*.

### 2.2 What the slot model changes about the order (`SLOT-MODEL.md`)

Nothing in this procedure writes a partition, a slot key or a boot image: the whole PiP path is a
preloaded `.so` and files under `/data/local/tmp`. So `SLOT-MODEL`'s brick surface (`F` §2 B-1…B-9) is
untouched by every row above — **SPECIFIED** by the write targets: every `openat` in `ov`'s direction
table (`FB-WRITE-PATH` §5) points under `/data/local/tmp`, and nothing in this path writes a partition
or a slot key. Two of its facts do change the *risk* of running O4-O8 unattended:

- The vendor carries `crash_counter` and `wipe_counter` beside the slot keys, and its own script clears
  them on a flip (**SPECIFIED** that the script writes them, `SLOT-MODEL` §1 quoting
  `COMM/set_active_slot.ps1:65-70`; the bootloader's semantics **REPORTED-BY-SOURCE**). A mod that
  panics the display process repeatedly is therefore not merely annoying: it pushes a counter we do not
  control. **Do not leave a crasher on the device**; O8's 60 s run is the only sustained one, so run it
  last and watch `natartos.log`'s push counter for a restart.
- The recovery lever is `unrd`-based slot flipping and its availability on **retail** firmware is
  **UNKNOWN** (`SLOT-MODEL` §6). So the fallback for "device stuck in a crash loop after O8" is a
  *reboot plus file removal*, not a slot flip, until §6 of that doc is answered. That is one read
  (`adb shell which unrd`) and it belongs in the preflight, not in the middle of a failure.

Grades for this subsection: write targets SPECIFIED; counter semantics REPORTED-BY-SOURCE; `unrd` on
retail UNKNOWN.

---

## 3. The three wirings, and what each costs per frame

All three use the same tested call (`nt_frame_composite`, `cm/pip/compositor.c`, `NT_FRAME_BYTES`
8,294,400, in place, refusing rather than truncating). They differ only in **whose memory is written
and on which thread**.

| | **W1 — in place on the frame the hook sees** | **W2 — separate pass, off the display thread** | **W3 — a shim that presents a composited frame** |
|---|---|---|---|
| What happens | the hook blends the inset into `x0` and tail-calls the real push with the original arguments | the hook hands `x0` + a sequence number to a worker and returns; the worker composites into the buffer that is **not** scanning out | the hook leaves `x0` untouched; a mod-owned 8,294,400 B buffer is composited and presented (through `g_real_push_frame` if O4 says yes, else into the dmabufs) |
| Bytes touched by us | the inset only: 921,600 B (640x360) or 230,400 B (320x180) of 8,294,400 | same inset, written one frame later | full frame in, inset blend, full frame out |
| **Host cost, measured** (§3.1) | **0.285 ms** (640x360 nearest, opacity 255) · **0.072 ms** (320x180) · 2.600 ms if the overlay is full-frame | W1's blend, off the display thread: **0.285 / 0.072 ms** of worker time, no copy (pointer handoff) | preserve copy **0.165 ms** + blend (0.072-0.285, or 2.600 full-frame) + present: **0.165 ms** per destination buffer — or **no** present copy at all if O4 says the vendor takes our pointer |
| Per-frame total, inset case | **0.29 ms** (640x360) / **0.07 ms** (320x180) | **0.29 ms** off-thread + 1 frame latency | by dmabuf write: 320x180 **0.40 ms** at 1 buffer, **0.90 ms** at 4; 640x360 **0.62 / 1.11 ms**. By vendor pointer (O4): **0.24 ms** (320x180), **0.45 ms** (640x360) |
| Per-frame total, full-frame overlay | 2.600 ms | 2.600 ms off-thread | **2.93 ms** at 1 buffer, **3.59 ms** at 4 |
| Share of a 60 Hz frame (16.67 ms) | 1.7 % (640x360) / 0.4 % (320x180) | 0 off the display thread | 2.4-6.7 % inset / 17.6-21.5 % full-frame |
| Needs from §2 | O2 writable, O5 visible, O7 no compound, O8 no tear | O2, O5, O7, O8 **and O1 ≥ 2 buffers** | O4 (pointer) **or** O5 (write) — no O7/O8 if O4 holds |
| Failure mode it risks | a torn frame on the UI thread, on a buffer possibly under DMA | one frame of PiP lag; if only one buffer exists it degenerates to W1 with extra jitter | 8.29 MB of write traffic per frame (the shipped byte loop is 41.47 M instructions per buffer, `PIP-COMPOSITE-PATH` §2.3) and it does **not** keep the stock picture if it suppresses pushes |

### 3.1 The cost basis, measured today

Harness: a scratch `bench.c` in `%TEMP%\pipbench\` (in neither repo), linking the shipped
`cm/pip/compositor.c` unchanged:

```
clang --target=x86_64-pc-windows-msvc -std=c11 -O2 -Wall -Wextra -Ipip bench.c pip/compositor.c -o bench.exe
```

Output, verbatim, from the quiet run (the same binary reproduced the doc's `2.600 ms` exactly):

```
bench: frame 1920x1080 stride 7680 bytes 8294400
full 1920x1080 1:1 nearest op255           rc=0 reps=20   total=   52.0 ms  per_frame=  2.600 ms   1.254 ns/inset-px
inset 640x360 1:1 nearest op255            rc=0 reps=400  total=  114.0 ms  per_frame=  0.285 ms   1.237 ns/inset-px
inset 320x180 1:1 nearest op255            rc=0 reps=800  total=   58.0 ms  per_frame=  0.072 ms   1.259 ns/inset-px
inset 640x360 1:1 nearest op128            rc=0 reps=400  total=  347.0 ms  per_frame=  0.868 ms   3.765 ns/inset-px
inset 320x180 1:1 nearest alpha=src        rc=0 reps=800  total=  186.0 ms  per_frame=  0.233 ms   4.036 ns/inset-px
inset 640x360 from 1280x720 nearest        rc=0 reps=400  total=  339.0 ms  per_frame=  0.848 ms   3.678 ns/inset-px
inset 640x360 1:1 bilinear op255           rc=0 reps=200  total=  458.0 ms  per_frame=  2.290 ms   9.939 ns/inset-px
```

From a later run of the same binary, the copy line and the variance:

```
copy 8294400 B (memcpy)                    reps=200  total=   33.0 ms  per_frame=  0.165 ms  (50269 MB/s)
```

Four things the numbers say, which the choice depends on:

1. **The cost is per inset pixel, near enough exactly:** 1.254 / 1.237 / 1.259 ns per pixel for full
   frame / 640x360 / 320x180 at opacity 255. A tighter inset is cheaper in proportion, with no
   full-frame work hiding anywhere. Scaling the 2.600 ms figure by pixel count (11.1 % and 2.8 %) gives
   0.289 / 0.073 ms — within 2 % of the measured values, so the extrapolation in
   `PIP-COMPOSITE-PATH` §2.1 is sound.
2. **Opacity 255 is 3x cheaper than 128**, and `NT_ALPHA_SRC` costs ~3.3x, because both leave the
   `a == 255` fast path. Transparent insets cost real time: 0.868 / 0.233 ms.
3. **Bilinear is ~8x nearest** at the same size (2.290 ms for 640x360), and scaling from a 1280x720
   source costs ~3x nearest (0.848 ms). Both are still small against a 16.67 ms frame.
4. **A full-frame copy is 0.165 ms** warm-cache (41-50 GB/s across runs; the earlier doc measured
   0.280 ms cold). Every route that preserves or publishes a frame pays this per copy; W1 pays none.

Variance, stated honestly: repeat runs of the same binary on a loaded machine gave `2.900-3.150 ms`
full-frame, `0.315-0.357 ms` (640x360) and `0.823-1.002 ms` (scaled). The **ratios** held; the absolute
numbers move by up to 20 %. Quote 2.600 ms as the reference and treat ±20 % as noise. Device figures
are UNKNOWN (O9) — and the device CPU is not this x86-64 host.

---

## 4. Recommendation

**Wire W1 — in place on the frame the hook sees — and gate it on O2. If O4 later answers yes, switch
to W3-via-pointer.** Reasons for W1 first, in order of weight:

1. **Cheapest per frame that copies nothing.** 0.29 ms (640x360) and 0.07 ms (320x180) is 1.7 % and
   0.4 % of a 60 Hz frame, 0.9 % and 0.2 % of a 30 fps PiP interval. It touches 11.1 % or 2.8 % of the
   frame and reads nothing it does not write. The full-frame figure (2.600 ms, 17.6-21.5 % of a 60 Hz
   frame) only applies if the overlay is the whole screen, which PiP is not.
2. **It keeps the stock picture by construction.** The hook composites *before* tail-calling the real
   push, so the flight view is what the wearer keeps seeing, with an inset in it — the whole feature,
   and the one thing the shipped injection does not do (S3). The present path stays exactly as the
   vendor wrote it.
3. **It needs no new buffer, no new firmware knowledge and no new reference.** The composite exists and
   is tested; the pointer is a parameter; the geometry is a constant.
4. **It needs one unknown answered, not two.** O2 (is the memory writable) before the first byte, and
   O8 (does it tear) over 30 frames after. W3-via-pointer needs O3 *and* O4 — a positive decode of
   `x0`'s bytes at some offset, plus the vendor accepting a pointer we own.

**The tie-break, stated now so it is not a post-hoc choice:** if O4 answers yes, W3-via-pointer is
**0.24 ms** for a 320x180 inset (copy 0.165 + blend 0.072) or 0.45 ms at 640x360, and it never writes
memory the display engine may be reading. At that point it beats W1 on safety for ~0.16 ms of copy, and
it should be taken. W1 wins only while O4 is unanswered or no, because it needs nothing new from the
vendor.

Fallbacks, in the order they become available: **O2 not writable** → W3-via-pointer (if O4 is yes) or
W3-by-write (0.40-1.11 ms, O5 permitting). **O7 compounds** → W2's worker if O1 shows ≥ 2 buffers, else
freeze to opaque insets. **O3 garbage at every offset** → no wiring in this doc is possible and the
source of frames must change before anything else is built.

### 4.1 The one line of code that would need to change to try it

In our own hook (a new mod, not the shipped `ov`), on the pass-through path that today is
`e08-e20` — `ldr x3,[x5,#0x58]` / restore args / `br x16` — insert exactly one call before the
tail-branch:

```c
if (nt_frame_composite((unsigned char *)x0, NT_FRAME_BYTES, &ov, &p) != NT_FRAME_OK) { log_once(x0); }
```

where `ov` is the bitmap (panel byte order, see O6) and `p` is `{x, y, w, h, border, border_rgba,
opacity, mode, alpha}` from config. The tail-branch after it is unchanged, so a refusal still leaves
the stock frame intact — the composite refuses before it writes.

That is the whole change: **one call, one line**, between `0xe0c` (`cbz x3`) and `0xe10`. `g_inject_active`
must stay 0 for this path, so the shipped overlay mod should not be installed at the same time (its
suppression would keep the hook from reaching this point at all).

### 4.2 What would make me abandon it

1. **O2 says the region containing `x0` is not writable** (`r--s`, `r--p`), or `x0` is outside every
   `0x7e9000` `dmabuf` region. In-place is then impossible by construction; go to W3 (or to nothing).
2. **O5 shows a write never reaches the panel.** Then the display buffer is not the present surface,
   and only O4's "vendor accepts our pointer" path remains.
3. **O7 shows the same buffer re-pushed without refresh, with translucent insets compounding** (the
   inset rectangle walks or saturates across readouts). Restrict to opacity 255 and full coverage, or move
   to W2's worker where the write lands on a buffer the display is not reading.
4. **O8 shows any broken frame in 30** (a torn diagonal, a half-written inset). The DMA hazard is real;
   leave the display thread (W2) or the vendor buffer (W3).
5. **O9 puts the device factor above ~5.** Then nearest-only, and if even that exceeds the PiP frame
   interval, the honest answer is that the composite must run at a lower PiP frame rate — not that a
   different wiring would be faster.
6. **O3's readout is garbage at every offset.** No pointer arithmetic fixes that; the source of frames
   changes first.

---

## 5. What this doc does not claim

- **No device result is reported here.** Every value in §1 comes from an reference quoted in the docs
  named above or checked by me today (marked "reference check"); every row in §2 is a command to run.
- The ordering in §2 is a judgement about **risk per bit of information**, not a measurement. If O2
  comes back unwritable, §2's rows O5, O7 and O8 become irrelevant — that is the intended shape of a
  procedure that rules out most first.
- §3's device numbers are UNKNOWN in the only sense that matters for a ship decision. The host figures
  are real, reproducible with the command in §3.1, and scaled by nothing.
- `SLOT-MODEL`'s recovery path is not part of this feature's design; it is the thing that would have to
  work if O8's sustained run goes wrong. It is **UNKNOWN** on retail firmware today (`SLOT-MODEL` §6).

**The single next action** is not a decision at all: build the `PIP-COMPOSITE-PATH` §5 probe with three
extra lines — log `x0` (O1), log the maps line containing it (O2), readout 8,294,400 bytes at push 200
(O3) — and run it once with Real View live and the shipped overlay mod uninstalled. That one run
answers O1-O3 and decides which of W1/W3 is even possible.
