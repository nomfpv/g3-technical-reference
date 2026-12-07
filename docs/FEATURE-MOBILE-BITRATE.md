# FEATURE-MOBILE-BITRATE — changing the live-view encoder bitrate while the headset runs

## 1 · What the references prove

Inspected set: the nine binaries in `reference/goggles-backend/references/natartos-offline/`
(every hash matched its manifest via a `hashlib.sha256` comparison of `manifest.json`
`files`+`mods`, and `natartos_loader.so` matched
`natartos-v0.1.0/manifest.json` → `41aa8197…85214e`), plus
`reference,research/g3/g3-companion.exe`.

| # | Claim | Grade | Evidence |
|---|---|---|---|
| 1 | No shipped reference contains any bitrate or encoder string | SPECIFIED | `llvm-strings --bytes=3` over all nine files, `grep -Ei 'bitrate\|bit_rate\|encoder\|kbps\|mbps\|mcs'` → 0 hits. The `--bytes=4` near-misses are runtime internals only: `conversion_rate` (in both `doom_goggles` and `fb_receiver`), `__libio_codecvt_encoding`, `snd_samplerate` |
| 2 | No shipped reference contains the word `video` except Doom's own video driver | SPECIFIED | Same sweep, 7 hits, all in `doom_goggles`: `autoadjust_video_settings`, `video_driver`, `v_video.c`, `i_video.c`, `I_VideoBuffer`, `I_BindVideoVariables`, `R_VideoErase` |
| 3 | The companion carries no video/encoder/bitrate vocabulary | SPECIFIED | `llvm-strings --bytes=3 g3-companion.exe` → 82 001 strings, `grep -ic video` = **0**; `grep -Ei 'bitrate\|encoder'` = 2, both `base64-0.23.1/src/write/encoder.rs` and `Encoderis_last` |
| 4 | The companion's whole device verb list is USB/DUML/staging, with no media verb | SPECIFIED | One `.rodata` run, verbatim and unseparated: `usb.bindusb.releasebulk.openbulk.exchangebulk.closeduml.sendstock.stage.beginstock.stage.commitstock.stage.abortstock.readstock.discardstock.stage.smallstock.bootstrap.launchstock.identity` |
| 5 | Mods are loaded into the stock goggles process `dji_glasses`, so a mod shares its address space | SPECIFIED | `references/natartos-offline/inject.sh:22-29` builds `PRELOAD=/vendor/natartos/natartos_loader.so` + enabled mods then `exec /system/bin/dji_glasses -g -f`; `natartos-source/src/natartos_loader.c:4,388-405` gates on `/proc/self/cmdline` containing `dji_glasses` |
| 6 | The SPECIFIED in-process seam is post-decode frame push, not an encoder | SPECIFIED (symbol) / INFERRED (payload) | `hook_overlay.so` strings: `duss_hal_display_push_frame`, `real push_frame=`, `hook: installed (atomic detour)`, `WARN: push_frame not found via RTLD_NEXT`, `capture: no fb`, `find_all_framebuffers`. That frame is delivered after decode; that it carries composed pixels is INFERRED from `capture: OK` (`sigwinch_handler`), `g_push_count` — not from `fb_write: OK`, which `sigurg_handler` logs after it *reads* `/data/local/tmp/fb_write.bin` **into** the framebuffer |
| 7 | The one encoder in the corpus is the host PC sender, not the goggles | SPECIFIED | `reference,research/g3-downloads/recorded/current/StreamSender/StreamSender.exe` strings: `bitrate_mbps`, `AMF bitrate failed`, `Bitrate: %s`, `##bitrate`, `%.1f / %d Mbps`, `encoder=nvidia-nvenc input=bgra-direct`, `usage: g3_wgc_nvenc HWND\|display:ID fps frame_count_or_0 bitrate_mbps`. `Quick start.txt:7` — "PC Sim sends 1080p H.264" |
| 8 | The goggles-side stream example is a *decoder* on a FIFO, fed by the PC | SPECIFIED | `fb_receiver` strings: `stbi__jpeg_decode_block`, `stbi__YCbCr_to_RGB_row`, `bad frame size: %u`, `frames: %u dec, %u drop`; `mod_stream.so` string: `mkfifo /data/local/tmp/fb_pipe; /vendor/natartos/apps/stream/fb_receiver /data/local/tmp/fb_pipe` |
| 9 | The wire contract has no video or bitrate command | SPECIFIED | `goggles-backend/CONTRACT.md:57-239` enumerates all **thirteen** commands (`### 1. status` at :57 through `### 13. platform.recover` at :225, with `### 12. adb.enable` at :239-251); `CONTRACT.md:301` — ``Commands are `backend-v1 status\|mods\|logs\|safe\|push\|start\|install\|uninstall\|recover\|snap\|reboot` `` |
| 10 | DUML carries `cmd_set`/`cmd_id`, but no allowlist is recovered and only one command is approved | SPECIFIED | `g3ctl/crates/g3-duml/src/frame.rs:8-15` frame layout table; `g3ctl/PROTOCOL.md:189` — "DUML command-set / command-id allowlists: not recovered, so `exec` refuses"; `PROTOCOL.md:214-215` — "**One `exec`** - the single approved command", vendor string `Core evidence route packet is not the approved command.` |
| 11 | The one stock config file the companion knows is a log pipeline, and it is hash-pinned for identity | SPECIFIED / INFERRED | Its keys are `enable`, `log_path`, `log_flights_num`, `log_slices_num`, `compress_threshold`, `log_rollback_period` (`transport-research/03-bootstrap/bootstrap-mechanism-EARLIER-DRAFT.md:170-179`); `g3-companion.exe` string `h=$(/system/xbin/busybox sha256sum ` and the pair `/system/etc/sys_perf_common.conf` + `Stock build differs from the observed target.` ⇒ INFERRED that editing it changes the build fingerprint the companion compares |

## 2 · Who owns the encoder

**The vendor's own definition comes first, and it names the target.** Announcements `:21` — "Mobile Bitrate is
a separate configuration for classic USB streaming that lets you go up to 30 Mbps" (priced at `:17`, "$30").
The feature therefore targets the goggles' **USB streaming output** with a 30 Mbps ceiling, not the aircraft
downlink. Which process produces that stream is still UNKNOWN; §5 rank 1 is the check that settles it.

Three different encoders are collapsed into the phrase "the encoder". No reference names one.

- **Aircraft / link encoder.** SPECIFIED by documentation only: `workorders/D-plugin-platform.md:43` — "DJI specifies an aircraft-paired video link and advertises a maximum link bitrate". INFERRED: the goggles are the receiving end of that link, so the encoder is not in the goggles' address space. Nothing in §1 rows 1-3 contradicts it; nothing proves it either.
- **Headset-local encoder.** UNKNOWN whether one exists. Rows 1-3 show zero encoder symbols or strings in the goggles-side corpus; row 8 shows the goggles stream example only decodes. A Goggles 3 may still encode for its own recording or uplink path, but no reference evidences it.
- **App / host encoder.** SPECIFIED to exist and to be live-adjustable: row 7, `bitrate_mbps` argv and `Bitrate: %s` / `##bitrate` UI strings in `StreamSender.exe`, and `Quick start.txt:26-27` — "Streaming controls capture and how changes take effect during a stream. Presets lets you preview, apply and save configurations."

**The evidence that decides it** is one observation, not an inference: which process holds the encoder's file descriptors. `workorders/D-plugin-platform.md:164` already specifies the capture — `p=$(pidof dji_glasses); for i in $p; do cat /proc/$i/maps; done` — searching for a venc/codec mapping, plus `llvm-strings` on `/system/bin/dji_glasses` and its `DT_NEEDED` for `grep -Ei 'enc|venc|codec|omx|h264|265'`.

## 3 · Three candidate mechanisms

| Mechanism | What would prove it exists | First check |
|---|---|---|
| **3.1 Config file** — a stock settings file read at startup or on menu change | A file whose keys name a rate, and evidence the goggles process `open()`s it after boot | On device: `grep -rEil 'bitrate\|kbps\|mbps\|rate' /vendor /system/etc /blackbox 2>/dev/null`. Offline already negative for the references (row 1). Beware row 11: `/system/etc/sys_perf_common.conf` is in the companion's identity fingerprint (INFERRED), so a write there may trip its own guard |
| **3.2 Service command** — a DUML `cmd_set`/`cmd_id` that sets a rate | A captured DUML exchange carrying a rate field, or a vendor error string naming a rate parameter | Change the bitrate once in the stock goggles menu while a USB capture runs, then diff the `duml.send` frames; offline alternative: `llvm-strings --bytes=3 g3-companion.exe | grep -Ei 'bitrate|kbps|mcs'` (already 0 hits, row 3); the implementation reference `findings/13-lane02-duml.md` named at `g3ctl/crates/g3-duml/src/spec.rs:6` is **not present in this tree**, so it cannot be checked offline today. Row 10 says the allowlist is not recovered yet, so this is the block, not the mechanism |
| **3.3 Hook the encoder call** — in-process detour on an encoder symbol, the way `hook_overlay.so` detours `duss_hal_display_push_frame` | An exported encoder symbol resolvable via `RTLD_NEXT`/`RTLD_DEFAULT` inside `dji_glasses` | On device: `llvm-readelf -Ws --dyn-syms /system/bin/dji_glasses \| grep -Ei 'venc\|enc_\|codec\|rate'`, plus `/proc/<pid>/maps \| grep -Ei 'venc\|codec\|omx'`. Rows 5-6 prove the mechanism class works; rows 1-3 say the symbol is not in anything we hold |

## 4 · The read-only version: report the current bitrate without changing it

- **Reachable today — derived rate, not encoder rate.** `hook_overlay.so` already counts pushes (`g_push_count`, `push_frame: HOOK ALIVE`) and can read the framebuffer (`capture: OK`, `find_all_framebuffers`). That yields frames/s and resolution inside `dji_glasses`. Multiplying by an assumed bits-per-pixel is a number about the *display*, not the encoder; bitrate is not recoverable from it. SPECIFIED capability, SPECIFIED insufficiency.
- **What it needs: a byte or rate counter.** Either the encoded stream length before decode (no such seam in any reference — row 6 is post-decode), a link statistic the goggles already keeps, or a device-reported value in a DUML reply (row 10: no such command known).
- **Cheapest candidate source, unchecked:** the `sys_perf` logs. `g3-companion.exe` string table holds `/blackbox/system/sys_perf/emmc_index`, `/blackbox/system/sys_perf/`, `/system/sys_perf/emmc_index` and `/system/sys_perf/cur_flight_is_`; the ktop log content is UNKNOWN. One command settles whether it carries a link rate: `adb shell 'grep -aiE "kbps\|mbps\|bitrate\|mcs" /blackbox/system/sys_perf/*/* 2>/dev/null | head'`.
- **No headset write is required for any of the above**, so this section is safe to ship before the encoder question is answered.

## 5 · Unknowns, ranked, each with the command that settles it

| Rank | Unknown | Settling check |
|---|---|---|
| 1 | Does `dji_glasses` (or any process on the goggles) contain an encoder at all? | `adb shell 'p=$(pidof dji_glasses); cat /proc/$p/maps' \| grep -Ei 'venc\|codec\|omx\|h264'` and `llvm-strings /system/bin/dji_glasses \| grep -Ei 'bitrate\|venc\|encoder'` |
| 2 | Is there a stock bitrate setting the UI writes, and where does it land? | Change it once in the goggles menu; `find /data /blackbox -newer <marker>` and diff the file bytes |
| 3 | Does DUML expose a rate `cmd_set`/`cmd_id`? | One captured `duml.send` before/after a menu change (row 10 is the current block) |
| 4 | Does `sys_perf` already log the effective rate? | The `grep` in §4 |
| 5 | Does the aircraft's encoder accept any control from the goggles side? | No command known; only a device capture with the aircraft powered and the goggles menu opened can show it |
| 6 | Would a change apply live or need a stream restart? | Only after 1-3 are answered; measure with the frame counter already in `hook_overlay.so` |

## Review

Independent pass, 2026-12-06. `llvm-strings --bytes=3` sweeps re-run over the nine binaries and `g3-companion.exe`; `llvm-strings` on `StreamSender.exe`; sources read with `sed -n`.

**Verdict: PASS-WITH-CORRECTIONS.** Every absence sweep reproduces exactly. One count and one piece of evidence are wrong, and the doc never cites the vendor's own definition of the feature.

| # | Body claim | Finding | Evidence (verbatim) | Grade |
|---|---|---|---|---|
| 1 | Row 9: "`CONTRACT.md:57-239` enumerates all twelve commands" | There are **13** numbered sections: `### 1. status` (:57) through `### 13. platform.recover` (:225), then `### 12. adb.enable` at :239-251. The quoted argv list spans `:301-302` | `grep -n '^### '` | SPECIFIED |
| 2 | Row 6: `fb_write: OK` as evidence that the push carries composed pixels | `sigurg_handler` logs `fb_write: OK` after it **reads** `/data/local/tmp/fb_write.bin` **into** the framebuffer, which is a write to the display, not a read of it. The inference rests on `capture: OK` (`sigwinch_handler`) instead | `fb4: mov x2, #0x0` · `1010: mov x8, #0x3f` · `.rodata 3740 … fb_write.bin` · `3170 fb_write: OK` | SPECIFIED |
| 3 | §2 frames the target as the aircraft/link encoder | Primary source missed. Announcements `:21`: "Mobile Bitrate is a separate configuration for classic USB streaming that lets you go up to 30 Mbps" (price `:17`). The vendor's feature targets the goggles' **USB streaming output**, ceiling 30 Mbps, not the aircraft link. Which process produces that stream is still UNKNOWN. To settle: run §5 rank 1 while a USB phone stream is active | `docs/source/g3-announcements.txt:17,21` | SPECIFIED (documentation) |
| 4 | §4: the companion "string table holds `/blackbox/system/sys_perf/emmc_index` … `/system/sys_perf/emmc_index`" | These are not separate entries. They sit inside shell lines | `flight=$(cat /blackbox/system/sys_perf/emmc_index) \|\| exit 3` | SPECIFIED (nit) |

**Verified correct:** row 1 (count `0`); row 2 (7 hits, all `doom_goggles`: `autoadjust_video_settings` … `R_VideoErase`); row 3 (`82001` strings, `video` 0, `bitrate|encoder` = `Encoderis_last` and the `base64-0.23.1/src/write/encoder.rs` path); row 4 (verb run quoted verbatim, present); row 5 (`inject.sh:22-29`, `natartos_loader.c:4`, `:388-405`); row 7 (`bitrate_mbps`, `AMF bitrate failed`, `Bitrate: %s`, `##bitrate`, `%.1f / %d Mbps`, `encoder=nvidia-nvenc input=bgra-direct`, and the `usage: g3_wgc_nvenc …` line, all present; `Quick start.txt:7`, `:26-27`); row 8; row 10 (`frame.rs:8-15`, `PROTOCOL.md:189`, `:214-215`); row 11 (`bootstrap-mechanism-EARLIER-DRAFT.md:170-179`; `h=$(/system/xbin/busybox sha256sum `, `/system/etc/sys_perf_common.conf`, `Stock build differs from the observed target.` present); `D-plugin-platform.md:43`, `:164`; `spec.rs:6` names `findings/13-lane02-duml.md`, and `find` does not locate it; all nine binary hashes equal `manifest.json`, and the loader `41aa8197…85214e` is identical in both manifests.
