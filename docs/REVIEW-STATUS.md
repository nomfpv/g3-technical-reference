# Review status — were the 32 corrections actually applied?

Audit of the 2026-12-06 independent pass (`REVIEW-LOG.md`: 270 claims checked, 32 wrong over six documents).
Question asked of every one of the 32: **is the wrong passage in the document body now correct, or does the
error survive with only a note in the `## Review` section?**

Method: each Review row was traced to the body sentence it quotes, in
`FEATURE-CAMERA-PIP.md`, `FEATURE-FONT-ENGINE.md`, `FEATURE-VIDEO-PATH.md`, `FEATURE-MOBILE-BITRATE.md`,
`PLUGIN-MODULE-MAP.md`, `STARTUP-MAP.md`. Column "corrected in body?" answers from the text on disk after the
audit, not from intent. "this audit" = corrected by this pass (allowed for the four documents no other worker
was rewriting); "other worker" = corrected by the FONT-ENGINE / DVR-PATH rewrite in flight.

Row numbers are the Review-table row numbers in each document, so a correction can be found by its own cite.

## The 32 wrong claims

| # | Claim (as reported wrong) | Document | Where it appears | Corrected in body? | Annotation only? | IN PROGRESS |
|---|---|---|---|---|---|---|
| 1 | Shared-buffer update counter is at `+0x4c`; it is at **file offset 0** (0x4c is the pread stack slot) | FEATURE-CAMERA-PIP | §1 row 6, §2, §5 | **YES** — this audit (all three places) | No | — |
| 2 | Display regions kept if "larger than 0x7e9000"; they must **equal** 0x7e9000 | FEATURE-CAMERA-PIP | §1 row 3 | **YES** — this audit | No | — |
| 3 | §3 steps 5-7 / §5 read-composite-write run "over the live flight view"; the detour returns 0 without calling the real `push_frame` while `g_inject_active` | FEATURE-CAMERA-PIP | §1 row 2, §2, §3 step 7, §5 | **YES** — this audit (suppression now stated in all four) | No | — |
| 4 | `inject thr: fb_override gone` at `.rodata 0x3110-0x3130`; the path is 0x3110, the log string 0x3410, and removing the flag runs `overlay_cleanup` instead of a plain thread exit | FEATURE-CAMERA-PIP | §1 row 8 | **YES** — this audit | No | — |
| 5 | `rp:3-19` "lists no Goggles 3 … video-input interface"; `rp:16` lists one (full-screen analog, iface `ff/54/03`) | FEATURE-CAMERA-PIP | §1 row 20 | **YES** — this audit | No | — |
| 6 | Row 19 says "→ no output" yet claims `ENOCSI`/`__codecvt_*` substring hits; the sweep is 0 in all five files | FEATURE-CAMERA-PIP | §1 row 19 | **YES** — this audit (clause deleted) | No | — |
| 7 | Inventory "20 entries: 5 `.so` … 6 JSON" is **21 entries / 7 `.so` / 7 JSON** | FEATURE-VIDEO-PATH | §1, first line after the heading | **YES** — this audit | No | — |
| 8 | `stbi_load_from_memory`@`0x4006c80` has an extra digit — it is `0x406c80` | FEATURE-VIDEO-PATH | §1 `fb_receiver` row | **YES** — this audit | No | — |
| 9 | "the vendor's own `duss_hal_display_push_frame`@0xdb0 presents" — 0xdb0 is the hook's detour and suppresses the vendor call | FEATURE-VIDEO-PATH | §2, §6.3 | **YES** — this audit (both places; scanout now UNKNOWN) | No | — |
| 10 | `request::Snapshot` in `src/protocol.rs:56`; line 56 is blank, it is `:49` | FEATURE-VIDEO-PATH | §3, §5 | **YES** — this audit (both places) | No | — |
| 11 | `related-projects.md:24`; the pcdisplay row is `:16` | FEATURE-VIDEO-PATH | §6.7 | **YES** — this audit | No | — |
| 12 | `fragment.rs:39` for the 1024 B fragment bound; it is `:29` (and `target.rs:47`→`:50`) | FEATURE-VIDEO-PATH | §6.7 | **YES** — this audit (both cites) | No | — |
| 13 | `manifest.json:79-84` for the overlay description; it is on `:78` | FEATURE-VIDEO-PATH | §1 `manifest.json` row | **YES** — this audit | No | — |
| 14 | `CONTRACT.md` "enumerates all twelve commands"; there are **13** numbered sections | FEATURE-MOBILE-BITRATE | §1 row 9 | **YES** — this audit | No | — |
| 15 | `fb_write: OK` offered as evidence the push carries composed pixels; `sigurg_handler` logs it after **reading** a file into the framebuffer — `capture: OK` is the evidence | FEATURE-MOBILE-BITRATE | §1 row 6 | **YES** — this audit | No | — |
| 16 | §2 frames the target as the aircraft/link encoder; the vendor's own definition targets the goggles' **USB streaming output**, ceiling 30 Mbps (announcements `:21`) | FEATURE-MOBILE-BITRATE | §2 | **YES** — this audit (definition now leads §2) | No | — |
| 17 | "`natartos_loader.so` — the only `LD_PRELOAD` entry"; `inject.sh:26` appends every enabled mod, so it is the **first** | PLUGIN-MODULE-MAP | §2, first bullet | **YES** — this audit | No | — |
| 18 | Manifests differ "only by the `inject.sh` sha256 plus a trailing `gogglesctl_overlay`"; the offline copy also drops `backup` and the 5-path `remove` array | PLUGIN-MODULE-MAP | §1, SPECIFIED paragraph before §2 | **YES** — this audit | No | — |
| 19 | `grep -i 'camera\|isp'` over all ELF strings = 0; `isp` matches `display` (3× overlay, 14× doom), `camera` alone is 0 | PLUGIN-MODULE-MAP | §3 row 2 | **YES** — this audit | No | — |
| 20 | Slot mismatch gives Doom "half-invisible"; an odd counter makes the pread hit EOF, so the effect is **half the frame rate** | PLUGIN-MODULE-MAP | §4, slot-mismatch bullet | **YES** — this audit | No | — |
| 21 | §2 overlay capture/input "lists only SIGWINCH"; `init_hook` installs three handlers — 28 SIGWINCH, 23 SIGURG, 10 SIGUSR1 | PLUGIN-MODULE-MAP | §2, "overlay capture / input" bullet | **YES** — this audit | No | — |
| 22 | §6.10 `README.md:68-69` "calls this unverified"; `:68-69` are build prerequisites, the list is `:127-138` | STARTUP-MAP | §6 item 10 | **YES** — this audit | No | — |
| 23 | §5 "the next `start` fails `confined` (`device.rs:132`)"; a missing path passes `confined()`, and after uninstall `start` fails at `:131` ("Safe mode is still on", set at `:225`), or `:134` with safe mode cleared | STARTUP-MAP | §5, "What makes it unsafe" | **YES** — this audit | No | — |
| 24 | dma-buf mappings "≥ 0x7e9000"; the size must **equal** 0x7e9000 | FEATURE-FONT-ENGINE | §1 row 2 | **IN PROGRESS** (other worker, file mid-rewrite) | Was — file changed twice during this audit | **YES** |
| 25 | `sigurg_handler` "reads `g_framebuffers[0]` and `write`s 0x7e9000 bytes to a file" — direction reversed; it reads `fb_write.bin` **into** the display | FEATURE-FONT-ENGINE | §1 row 5 | **FIXED** in the rewrite — body row 11 (`:29`) and §7 row 2 (`:278`); `DVR-PATH.md` §3.3 corrected too, lines moved so cite the section | Was | **YES** — both copies fixed, 2026-12 |
| 26 | Row 4 "`pread64` … then `ldrb`/`strb` into `g_framebuffers[0]`"; the pread lands directly in fb0, the byte loop is the fb0→fbN copy | FEATURE-FONT-ENGINE | §1 row 4 | **IN PROGRESS** (other worker) | Was | **YES** |
| 27 | `fill_rect` "its own greys hide the channel order"; the splash bytes are 40,34,28 — not grey | FEATURE-FONT-ENGINE | §1 `fill_rect` row | **IN PROGRESS** (other worker) | Was | **YES** |
| 28 | "memory bytes R,G,B,A" ⇒ "Yes, to the NC01 file, exactly"; canvas words `0xRRGGBBAA` sit in memory as **A,B,G,R**, so NC01 needs a per-pixel byte reverse | FEATURE-FONT-ENGINE | §3 step 3, §3.3 headline | **IN PROGRESS** (other worker; new §2 is titled "The pixel word: `0xRRGGBBAA`, which is `A,B,G,R` in memory") | Was | **YES** — the named pixel-order item |
| 29 | c-modules line cites: `:18`→`:23`, blend `:21-22`→`:25+`, `nt_canvas` `:54`→`:59`; `:3-12` describes a grid, not `count*cell_w ≤ width` | FEATURE-FONT-ENGINE | §3 steps 2-3, §4 | **IN PROGRESS** (other worker) | Was | **YES** |
| 30 | §5 read-modify-write "over the live frame … needs no new capability" — stock pushes are suppressed, so the frame is not live | FEATURE-FONT-ENGINE | §5, §4.3 | **IN PROGRESS** (other worker; new corrections table row 7) | Was | **YES** |
| 31 | §4.1 channel order ranked with no evidence; `fb_receiver`'s 0↔2 swap and `device.rs:199` exist | FEATURE-FONT-ENGINE | §4.1 | **IN PROGRESS** (other worker) | Was | **YES** |
| 32 | §5 "Not buildable blind: replacing the stock OSD font"; the vendor ships a custom-fonts plugin (announcements `:21`) | FEATURE-FONT-ENGINE | §5, last bullet | **IN PROGRESS** (other worker; new corrections table row 9) | Was | **YES** |

Tally: 23 corrected in the body (this audit), 9 marked IN PROGRESS in `FEATURE-FONT-ENGINE.md` (7 of them
unapplied but owned by that rewrite), 0 that remain "annotation only and unassigned".

## Extras applied (not among the 32, same evidence, unambiguous)

| Claim | Document | Where | Done |
|---|---|---|---|
| `overlay_cleanup`'s restart fallback is missing: on repaint failure it runs `touch /data/local/tmp/natartos_restart; (sleep 1; kill $(pidof dji_glasses))`, written for the upstream respawn loop it no longer has | STARTUP-MAP | §5 "Consequence — nothing respawns" | **YES** — this audit (REVIEW-LOG's "single most important correction") |
| Same fallback absent from the `overlay_cleanup` description | PLUGIN-MODULE-MAP | §2 "overlay capture / input" | **YES** — this audit |
| "replaces the whole frame (INFERRED)" — upgrade to SPECIFIED, and the detour skips the real `push_frame` | PLUGIN-MODULE-MAP | §4 gaps | **YES** — this audit (grade raised) |

## Corrections nobody has applied yet — for dispatch

1. **FEATURE-FONT-ENGINE — the seven non-IN-PROGRESS items** (matrix rows 24, 26, 27, 29, 30, 31, 32). Owner:
   the worker rewriting that file. Do **not** patch in parallel; fold them into the rewrite. The two headline
   items it is fixing are the `A,B,G,R` pixel order and the `sigurg_handler` direction.
2. **FEATURE-CAMERA-PIP — three missed sources** (Review rows 7-9, not counted as wrong claims):
   (a) §3 step 1 says "no source at all" but the vendor's Camera PiP is PC-fed — `Quick start.txt:5-7`,
   `:30-31` port 9131, announcements `:14`, `:126`; (b) the `sigurg_handler` write path (installs 23 →
   `fb_write.bin` read into fb0, does not set `g_inject_active`) is missing from §1; (c) §4.3 should cite the
   `fb_receiver` 0↔2 swap and `device.rs:199` as INFERRED BGRA for fb_shared, distinct from the unknown panel order.
3. **FEATURE-VIDEO-PATH — three missed sources** (Review rows 8-10): cite `D-plugin-platform.md:42` for "40 Mb/s
   ≤100 fps"; record the vendor's USB-network channel (`Quick start.txt:19-20`, `:30-35`, announcements `:99`) in
   §4/§6.7; state the basis of the "BGRA" grade (SPECIFIED swap, INFERRED stb_image convention).
4. **Nits left alone deliberately** (below the wrong-claim bar, in documents now otherwise correct):
   FEATURE-MOBILE-BITRATE §4 sys_perf "string table entries" (they sit inside shell lines);
   PLUGIN-MODULE-MAP §2 "bounded by `cmp x0,#0x7e9,lsl#12` (0x1d5c)" (0x1d5c bounds the fb0→fbN copy);
   STARTUP-MAP §2 `*.so` mods still graded "INFERRED behaviour" though `mod_doom.so` 0x728 / `mod_stream.so` 0x740
   carry the commands (review calls it a SPECIFIED upgrade).

## Note on the two in-flight documents

`FEATURE-FONT-ENGINE.md` (126 → 285 lines) and `DVR-PATH.md` (421 → 584 lines) both grew during this audit and
their `sigurg_handler` direction and pixel-order passages were rewritten while it ran. Both are therefore
recorded as IN PROGRESS, not verified. `DVR-PATH.md:223/266/535` now describes `sigurg_handler` as a frame loader
reading a file **into** the display, which matches the correction. **No edit in this audit touched either file.**
(Line refs re-checked 2026-12: `:534` had drifted to the correction's preamble when the file grew again; the
statement itself is at `:535`, in §3.3 and "Corrections from review" §1.)
