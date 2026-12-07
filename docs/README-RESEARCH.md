# README-RESEARCH — read this before you touch the headset

One page, seven features, one question each: *what does it do, what do we actually know, and where is the proof.*

**This is an index, not new research.** Every claim below already appears in a source document and is cited to
it. Nothing here was re-derived, re-run or inferred from scratch. If a claim is not in a source document, it is
not on this page.

**Grading inherited from the sources.** SPECIFIED = a quoted tool output, a string offset, or a `file:line` shows
it. INFERRED = names, neighbours or vendor prose say it and nothing contradicts it. UNKNOWN = needs the named
observation, and every UNKNOWN lands in [What blocks us](#what-blocks-us).

**Where the evidence actually lives.** Four of these features are anchored in documents outside this index's
own reading list — `docs/FEATURE-VIDEO-PATH.md`, `docs/FEATURE-CAMERA-PIP.md`, `docs/FEATURE-FONT-ENGINE.md`,
`docs/FEATURE-MOBILE-BITRATE.md`. They are cited here exactly as `FEATURE-HINTS.md` §0 binds them (`VPATH`,
`VPIP`, `VFONT`, `VRATE`), not as documents re-read for this page. See [Conflicts](#conflicts) item 1.

---

## Native video output

**What it does.** Streams the goggles' display out to a PC receiver or restreaming software over the USB
network connection, goggles-side TCP listener on 9153 (PC Sim) / 9131 (Camera PiP), behind a external
hello/diagnostics handshake so only vetted receivers can decode it — not UVC, not MJPEG, not RTSP.
**SPECIFIED.** The goggles are the TCP listener and the PC connects; the transport is plain TCP over a Windows
`Net` adapter with ICMP as the readiness probe; the hello is a **16-byte binary record** — magic `"VMS2"`
(4 B, no `VMS2A`), then 1920 / 1080 / fps as LE `u32` at offsets 4/8/12, `"VPP1"` 320x180 for Camera PiP — the
reply is **one byte `'R'`**, the idle keepalive is **4 zero bytes at 1 s**, and each frame is a LE `u32`
length followed by the untouched Annex B bytes; H.264 is Annex B at the encoder; no RTSP/RTP/MPEG-TS/WebRTC/
SRT/GStreamer/FFmpeg string exists anywhere in `StreamSender.exe`; and **no natartos reference contains one line of
network code** — our only outbound path is not a socket at all but `kill -WINCH` → one fixed 8,294,400-byte
readout → pull. Every byte above is read off the shipped sender (`docs/VMS2A-PROTOCOL.md` §2–§5); the only
field still needing a wire capture is the length prefix's byte order (`§9`).
**Evidence.** `docs/USB-NET.md` §1 rows 1-3 and 7, §4.1, §4.2, §5, §8; `docs/FEATURE-HINTS.md` rows 6, 7, 37
and §2 row 3; `docs/FEATURE-VIDEO-PATH.md` §3 (via `FEATURE-HINTS` `VPATH`); `docs/WIRE-CONTRACT.md` §3
(thirteen commands, no media verb).

## Mobile bitrate

**What it does.** A separate *configuration* for "classic USB streaming" that lets the existing stock path go
up to 30 Mbps — a setting on a pipeline that already ships, not a new pipeline and not an encoder of ours.
**SPECIFIED.** The setting is in nothing we hold: `bitrate`, `bit_rate`, `encoder`, `kbps`, `mbps`, `mcs` return
**0 hits** across all nine natartos ELF references and 0 in the Windows companion; no reference imports an
encoder symbol at all (`fb_receiver` ships 48 `stbi_*` symbols and every one is decode); the switchable USB
function set is `rndis,mass_storage,bulk,acm,adb`, so a "classic streaming" mode must ride one of those five and
there is no UVC/ffs function to stream *from*. 30 Mbps is a documented ceiling on a path we have not mapped.
**Evidence.** `docs/FEATURE-HINTS.md` row 10, §2 row 2, §3 row 5; `docs/USB-NET.md` §1 row 8, §4.3, §7 item 6;
`docs/DVR-PATH.md` §2.2 (30 Mb/s row); `docs/FEATURE-MOBILE-BITRATE.md` §1 rows 1-3 (via `FEATURE-HINTS`
`VRATE`).

## PiP / UVC

**What it does.** Adds a smaller extra video view inside the glance, fed by a PC, alongside the goggles' own
stock camera view — two sources in one 1920×1080 buffer, which makes the inset a *composited* overlay rather
than a full-frame replace.
**SPECIFIED.** The shipped PiP wire is 320×180 RGB at 30 fps over TCP 9131 and carries no UVC code; `camera`,
`/dev/video`, `v4l2`, `h26[45]`, `uvc` return **0 hits** across all five goggles binaries; there is no UVC/ffs
function in the switchable gadget set; the device-side USB interface is `0xff/0x43/0x01`, i.e. a peripheral,
and no capture path exists in any reference. Our own `hook_overlay.so` replaces whole `0x7e9000` frames and none
of the four mods swept contains `blend`, `alpha`, `egl`, `gralloc`, `hwc`, `composer` or `surfaceflinger` — so
**the compositing step does not exist in anything we hold**. That missing step, not a video-in driver, is PiP's
hole.
**Evidence.** `docs/FEATURE-HINTS.md` rows 1-4, §2 row 1, §4 item 3; `docs/USB-NET.md` §1 row 8, §4.1, §7
item 7; `docs/FEATURE-CAMERA-PIP.md` §1, §3 step 4, §4.2 (via `FEATURE-HINTS` `VPIP`).

## Custom OSD fonts

**What it does.** Changes the O3/O4 OSD font glyphs inside the stock renderer and ships a set of fonts with the
plugin — glyph-level substitution, not text painted over the picture.
**SPECIFIED.** `font`, `glyph` and `typeface` return **0 hits each** in `hook_overlay.so`, `hook_bitmap.so`,
`hook_menu.so`, `natartos_loader.so`, `mod_doom.so` and `mod_stream.so`; across all nine ELF the only hits are
`fb_receiver`'s `g_font` and Doom's `hu_font`/`GSTFONT1/3`, i.e. toolchain and game noise, not an OSD font
engine. Stock text is reached as *string objects* (`EwNewStringAnsi`), and the only bitmap format we have
SPECIFIED end to end is the ≤256² NC01 icon (`12 + w·h·4` bytes). Whether a font resource object is reachable by
`dlsym` is **INFERRED, not SPECIFIED**.
**Evidence.** `docs/FEATURE-HINTS.md` row 11, §3 row 6; `docs/TELEMETRY-HINTS.md` §1 (NC01 icon row) and §4
(NC01 ceiling); `docs/FEATURE-FONT-ENGINE.md` §1 row 17, rows 5, 9-15, §4.4 (via `FEATURE-HINTS` `VFONT`).

## Simulator input

**What it does.** Captures a whole display or one individual window on the PC and streams it into the goggles
at low latency — 1080p H.264 for PC Sim, with the PC doing the capture and the encode.
**SPECIFIED.** Host capture is Windows Graphics Capture (`Direct3D11CaptureFramePool`, `GraphicsCaptureItem`,
`EnumDisplayMonitors`, `MonitorFromWindow`, `GetForegroundWindow`), with a hard dependency on Windows 11 and a
60 Hz desktop fallback; the sender reports plane fps separately from scanout and the goggles' scanout is
decoupled from the host clock (they can accept 120 Hz in the handshake while scanning out at 100 Hz). On the
device side the inbound path that we hold is a FIFO carrying `4-byte LE length + JPEG` (1..=4,194,304 bytes,
no magic/seq/ts) into `fb_receiver`, decoded by `stbi_*` into `fb_shared` parity slots, with the inject thread
pacing on a **relative** 16,666,666 ns sleep — which is 60.000 Hz nominal plus the work, not 60 Hz.
**Evidence.** `docs/FEATURE-HINTS.md` rows 3, 5, 12, 13, 14, 15, 16; `docs/USB-NET.md` §1 rows 4 and 7, §5;
`docs/TELEMETRY-HINTS.md` §1 (JPEG-into-FIFO row); `docs/DVR-PATH.md` §2.1, §4, §6; `docs/FEATURE-VIDEO-PATH.md`
§3-§5 (via `FEATURE-HINTS` `VPATH`).

## Analog RF / DVR

**What it does.** Receives an analog VTX on 5.8 GHz (announced as 56 channels plus race band), composites the
DJI OSD over it with an on/off switch, changes 4:3/16:9, and records on device at a full 50-60 fps depending on
NTSC/PAL, playable back inside the albums menu.
**SPECIFIED.** None of it exists in our bytes: `analog`, `vtx`, `ntsc`, `sdr`, `iio` return **0 matches** across
all nine ELF, and `dvr|mp4|venc|encoder|albums|h264|h265|hevc|mpegts` returns **0 per file** — so the recorder is
stock code we have not mapped, and there is no encoder in the tree to write one with. The only aspect algorithm
in the tree is `min(1920/w, 1080/h)` with centring, i.e. letterbox/pillarbox: it **cannot** stretch 4:3 to 16:9.
The only clock constant is `0x00fe502a` = 16,666,666 ns = 60.000 Hz with **no** 59.94 or 50 constant anywhere.
Two distinct tap points exist and they differ by exactly the compositing step: the pre-composite frame at
`fb_receiver` `0x400b50`, and the post-composite `duss_hal_display_push_frame`. The nearest thing to a recorder
is a one-shot **readout** — `screencap.bin`, and only that one: `O_WRONLY|O_CREAT|O_TRUNC` (`0x241` @`0x1e98`) then
`write` (syscall **64** @`0x1f00`) out of the framebuffer. The `fb_write.bin` SIGURG handler is its **mirror, not
its twin**: it opens `0x3740` with **flags 0** (`O_RDONLY` @`0xfb4`) and **`read`s** (syscall **63** @`0x1010`)
the file **into** `g_framebuffers[0]`, mirrors a full `0x7e9000` frame into the other buffers and only then logs
`fb_write: OK` (`0x3170`) — a frame *loader*, **SPECIFIED**, and not broken: flags 0 is the only flag that works with
syscall 63, so it is not "dead as shipped", it is missing an input file. Consequence unchanged: the tree contains
no recorder, and the sole framebuffer→file path is one `screencap.bin` frame per SIGWINCH.
**Evidence.** `docs/DVR-PATH.md` §0, §2.1-§2.4, §3.1-§3.3, §4, §5, §6; `docs/FEATURE-HINTS.md` rows 18-24;
`docs/PLUGIN-MODULE-MAP.md` §3 row 1 (via `FEATURE-HINTS` `MODMAP`).

## Plugin loading

**What it does.** A natartos mod `.so` lands under `/vendor/natartos/mods/`, is switched on by a flag file in
`/vendor/natartos/enabled/`, and is preloaded into `dji_glasses` by the loader — core first, then each enabled
mod, per launch.
**SPECIFIED.** The loader resolves exactly three mod-side names once each — `natartos_mod_init`,
`natartos_health_signal` (first export only) and `natartos_mod_register` — with **no** `dlclose`, no re-scan and
no callback registry, so a mod is never handed a payload and never unloaded. `inject-once.sh` preloads the
loader first and then each enabled `mods/*.so`. The install path pins 12 references + a manifest under
`/vendor/natartos/`, writes `manifest.json` **last**, commits each file through a temp + `mv -f` with a SHA-256
read-back, and walks
`validated → safe_on → pushed → safe_off → restarted → health_ok` with `E_PLUGIN_HASH_MISMATCH` on drift —
but health passes on the path merely appearing in `/proc/<pid>/maps`, so a mod that loads and is unreachable
reads healthy.
**Evidence.** `docs/TELEMETRY-HINTS.md` §3.3, §1 (NC01 row); `docs/WIRE-CONTRACT.md` §3, §4, §5; `docs/
STORAGE-MAP.md` §2, §7; `docs/BRICK-RISK.md` §1, §3, §5; `docs/INSTALL-ORDERING.md` (Core before plugin);
`docs/STARTUP-MAP.md` §1.8-1.9, §5 (via `FEATURE-HINTS` row 30).

---

## What blocks us

Every UNKNOWN named in the nine source documents, grouped by **the single action that settles it**. Where two
documents name the same unknown, it appears once and both cite.

### Bench run — one read-only command on the headset, or one host command with the device attached

| Unknown | Settle with | Source |
|---|---|---|
| Is `/blackbox` its own filesystem — does clearing flight logs free anything our install needs? | the `df -k /vendor/natartos /data/local/tmp /blackbox /tmp` comparison | `STORAGE-MAP` §9.1, §1 |
| What filesystem backs `/vendor/natartos`, and how much is free on it? | same `df` | `STORAGE-MAP` §9.2 |
| Does that `df` accept multiple paths on this revision? | run it; else one path per call | `STORAGE-MAP` §1 |
| Is `/tmp` tmpfs (making `/tmp/v` non-durable)? | `mount \| grep ' /tmp '` | `STORAGE-MAP` §9.3 |
| The real flight-log basename behind the `ktop.log.` fragment | `ls -la /blackbox/system/sys_perf/*/` | `STORAGE-MAP` §9.4 |
| Values of `log_flights_num`, `log_slices_num`, `compress_threshold`, `log_rollback_period` | `cat /system/etc/sys_perf_common.conf` | `STORAGE-MAP` §9.5 |
| Does a reboot actually advance `emmc_index` / clear `cur_flight_is_<n>`? | one reboot, two reads | `STORAGE-MAP` §9.6, §5 step 5 |
| Does `/data/local/tmp` survive a reboot on this firmware? | write one file, reboot, `ls -l` | `STORAGE-MAP` §9.7 |
| Actual mount sharing and reported capacity, incl. whether flight-log pressure reaches our write fs | `cat /proc/self/mountinfo; df -k /vendor /data /data/local/tmp /blackbox; df -i …` | `INSTALL-ORDERING` (Free space and ENOSPC, UNKNOWN 1) |
| Free space before an install; what the flight logs consume | `df -k /data /blackbox; du -sk /blackbox/*` | `FEATURE-HINTS` §3, `DVR-PATH` §8.1 |
| Active flight-log holder PID | `ls -l /proc/*/fd \| grep -i log` with a recording running | `FEATURE-HINTS` §3 |
| Which property carries the firmware pin, and its value on the owner's unit | `getprop ro.build.display.id; getprop ro.build.version.incremental; ro.product.device; ro.build.fingerprint` | `FIRMWARE-PIN` §7.1, §7.8 |
| Do `/system/bin/dji_glasses` and `-g -f` survive the next build? | `ls -l` + `tr "\0" " " < /proc/$(pidof dji_glasses)/cmdline` | `FIRMWARE-PIN` §7.4 |
| Do the nine engine symbols `hook_menu.so` resolves still exist? | pull each lib from `/proc/<pid>/maps`, `llvm-nm -D \| grep -x <symbol>` | `FIRMWARE-PIN` §7.5 |
| Is `duss_hal_display_push_frame` exported on this build? | same maps list, then `llvm-nm -D` | `FIRMWARE-PIN` §7.6 |
| Is the installed loader the one we ship? | `sha256sum /vendor/natartos/natartos_loader.so` vs `manifest.json:9` | `FIRMWARE-PIN` §7.7 |
| Which USB networking function the stock firmware exposes (RNDIS vs NCM vs vendor-specific) | the `USB\Class_XX&SubClass_YY&Prot_ZZ` compatible ID, §3 row 3 | `USB-NET` §7.1 |
| Is the network interface present in stock mode or only after a mode switch? | §3 row 2: presence of a `Class = Net` child, no `setprop` run | `USB-NET` §7.2, §3 |
| The goggles' netmask/route | §3 row 5 + `route print` for the adapter's `ifIndex` | `USB-NET` §7.3 |
| Does DHCP ever answer (is APIPA the real default)? | `ipconfig /all` on a freshly attached, unconfigured adapter | `USB-NET` §7.4 |
| Does `192.168.60.1/24` collide on this host? | `Get-NetIPAddress … -like '192.168.60.*'` before setup | `USB-NET` §7.8 |
| Does the goggles firmware act on `sys.usb.config rndis,…`? | `getprop sys.usb.config` → `setprop …` → `ip addr` → ping from PC | `TELEMETRY-HINTS` §6.6, §5 |
| Do the goggles encode anything themselves? | `cat /proc/$(pidof dji_glasses)/maps \| grep -Ei "venc\|codec\|omx\|h264"` | `USB-NET` §7.6 |
| Does PiP's UVC input exist on this firmware at all? | `ls -l /sys/class/video4linux /dev/video*; getprop \| grep -i uvc` | `USB-NET` §7.7, `FEATURE-HINTS` §3 |
| UVC capability in either direction | same command | `FEATURE-HINTS` §3 row 1 |
| Does the device take the USB host (OTG) role? | `cat /sys/class/udc/*/state; dmesg \| grep -i -e otg -e xhci` | `FEATURE-HINTS` §3 row 2 |
| Live-View / PiP receiver ports | `netstat -ltnp; ip -4 addr` with the network function up | `FEATURE-HINTS` §3 row 3, row 6 |
| Is there a "classic streaming" bitrate setting on the device? | `getprop \| grep -iE "usb\|stream\|bitrate"; grep -rEil "bitrate\|kbps\|mbps" /vendor /blackbox`, then change the setting once and `find /data /blackbox -newer <marker>` | `FEATURE-HINTS` §3 row 5, row 10 |
| Is the stock OSD font a resource object `dlsym` can reach? | `strings /system/bin/dji_glasses /vendor/lib64/*.so \| grep -E "EwFont\|ResourcesFont\|__vmt_.*Font"` | `FEATURE-HINTS` §3 row 6, row 11 |
| Recorder process and container | `ps -A \| grep -iE "rec\|enc\|mediaserver"; ls -lR /blackbox/media /sdcard/DCIM` | `FEATURE-HINTS` §3 row 8, row 19 |
| Where a vendor recorder lives and where the album scans | `ls -l /system/lib64 \| grep -i duss`, `llvm-nm -D` on that lib for `record\|mux\|venc` | `DVR-PATH` §8.3 |
| Any channel→frequency table (56 ch + race band) | `grep -rEil "raceband\|race_band\|R1.*R8" /vendor /blackbox`, else derive from the public plan and validate against a band scan | `FEATURE-HINTS` row 18 |
| Is the stock compositor's aspect path the same letterbox we have? | push a 4:3 JPEG through `fb_pipe` and read `frames: %u dec` + a screencap | `FEATURE-HINTS` row 20 |
| Real decode-to-panel latency and max sustainable rate | 300 pre-framed JPEGs into `fb_pipe`, read `fb_receiver.log`, sample `g_inject_frames` (BSS 0x20044) for 10 s | `DVR-PATH` §8.4 |
| Real per-frame JPEG size at 720×480 / 720×576 | `ls -l` the tee output, divide by frame count | `DVR-PATH` §8.5 |
| Is `push_frame`'s `x0` the composited frame (can the OSD toggle be built at all)? | log `w1`/`x2` from an instrumented `hook_overlay.so` for 100 calls + one OSD-visible screenshot | `DVR-PATH` §8.6 |
| Does the device answer a DUML command outside the adb-enable triple? | send our own frame, look for a `0xC0`-tagged bulk-IN reply | `TELEMETRY-HINTS` §6.1 |
| Is the 64-byte `duml.send` cap host-side only? | 65-byte payload via `duml.send` → expect `transport payload exceeds bound`; then the same via our own encoder | `TELEMETRY-HINTS` §6.2 |
| Do `fb_shared` header bytes 4..63 survive live traffic? | `dd` a magic at offset 4, wait 10 s, `od` it back | `TELEMETRY-HINTS` §6.3, §3.4 |
| Can a self-hosted relay drive the unmodified companion? | `connect --server http://127.0.0.1:8080` + the three documented endpoints | `TELEMETRY-HINTS` §6.4, §3.1 |
| Does the loader ever call a fourth symbol? | ship a decoy export and wait 60 s | `TELEMETRY-HINTS` §6.5, §3.3 |
| What is the DUML response budget? | bisect a multi-frame response until the bounded-stream error trips | `TELEMETRY-HINTS` §6.8 |
| Does the stock UI parse `/data/screendesk_1920.bmp` as boot background? | `strings /vendor/bin/dji_glasses \| grep -i screendesk` | `TELEMETRY-HINTS` §6.9 |
| SDR sample path — does the analog backend produce nonzero samples? | `TE` §3 steps 2-4: `/sys/class`, `/proc/devices`, one bounded read with RF off/on/off | `FEATURE-HINTS` §3 row 11, row 24 |
| Which errors the firmware's ADB receiver and block allocator surface after real ENOSPC? | **destructive**: one fault-injected install on a disposable device image | `INSTALL-ORDERING` (Free space and ENOSPC, UNKNOWN 2) |
| Does a specific plugin initialise against a particular stale core revision? | **destructive**: one controlled launch of that pair on an expendable headset image | `INSTALL-ORDERING` (Core before plugin, UNKNOWN) |
| Does a detached superg3 survive abrupt ADB session loss and restore the flag? | one headset acceptance run: kill the backend + pull USB after supervised safe-off, reconnect after lease expiry | `INSTALL-ORDERING` (Transaction death, UNKNOWN) |
| What the native loader does with a torn bootcount | write a short counter and launch once | `BRICK-RISK` §3 |
| Can a partially deleted `/vendor/natartos` be restored? | no code path re-creates the tree — try it on an expendable image, or accept manual | `BRICK-RISK` §5 |
| Is `/blackbox/upgrade/g3-upload-*` persistent? | create then reboot then `ls` (note `STORAGE-MAP` §3 grades this INFERRED-durable; see Conflicts 6) | `BRICK-RISK` §2 |

### Device capture — a trace taken while the thing runs, then read offline

| Unknown | Settle with | Source |
|---|---|---|
| The hello and per-frame header byte layout (**settled statically**, `docs/VMS2A-PROTOCOL.md`) | one Wireshark/USBPcap capture on the adapter while `StreamSender.exe` streams — only for the length prefix's byte order (`VMS2A-PROTOCOL` §9) | `USB-NET` §7.5, `VMS2A-PROTOCOL` §2–§5 |
| The receiver wire format / video decoder contract (paid, gated) | `adb shell 'tcpreadout -i any -w /data/local/tmp/pc.pcap port 9153'` with the goggles as server, pull, read the first four frames | `FEATURE-HINTS` §3 row 4, rows 8 and 37 |
| Can the goggles composite a second source into one 1920×1080 buffer? | `kill -WINCH` + pull `screencap.bin` with the stock camera view **and** a second source live; the flight picture and the inset must both be in one buffer | `FEATURE-HINTS` §3 row 7, row 4, row 21 |
| Does a telemetry session ride 9153/9131 or DUSS bulk? | `tcpreadout -c 20 port 9153 or port 9131` during a telemetry session | `FEATURE-HINTS` row 9 |
| Which DUML encoder matches the firmware — toolya's 13-byte header or `g3-duml`'s `PUBLIC_V1`? | capture one frame in each direction with `duml.send` and compare the CRC spans | `TELEMETRY-HINTS` §6.7, §2 |
| What PLB1's `role` and `field_a..field_e` actually mean | one real bulk transfer; compare which field changes per direction | `WIRE-CONTRACT` §8 UNVERIFIED rows |
| Is 768 bytes the device's own PLB1 limit or our conservative local bound? | send a 769-byte payload from a live bulk writer, read the rejection | `WIRE-CONTRACT` §8 UNVERIFIED rows |
| Are the DUML CRC seeds `0x77` / `0x3692` real? | compare against one captured, CRC-valid frame | `WIRE-CONTRACT` §9 UNVERIFIED rows |
| The vendor's accepted firmware literal set | run `COMP` against an off-pin unit and read which refusal appears, or capture one `stock.identity` exchange | `FIRMWARE-PIN` §7.2 |
| Where g3 enforces remaining space, and whether it refuses a plugin on stale core | one correlated install trace from website/companion to headset for a low-space, stale-core request, continued after space is freed | `INSTALL-ORDERING` (Binary checks, UNKNOWN) |

### reference scan — a tool run over bytes, blocked on an reference we do not hold

| Unknown | Settle with | Source |
|---|---|---|
| Whether the RF backend produces 720×480 / 720×576, interlaced fields or progressive, in which pixel format | `llvm-strings -n 4 <analog_backend>.so \| grep -iE '720\|480\|576\|yuv\|nv12\|v4l2\|iio\|interlac'` — **the analog plugin binary is not in this tree** | `DVR-PATH` §8.2; `PLUGIN-MODULE-MAP` §3 row 1 |
| Whether the analog plugin's own `.so` names a channel table / menu registration | grep it, "if it is ever obtainable" — **not obtainable** | `FEATURE-HINTS` row 22 |
| `usbmode::RNDIS_DEVICE_IP` and `host_rndis_up()` contents (referenced, absent) | recover `cli/src/usbmode.rs` at the pinned toolya revision, or read `ip -4 addr show usb0` once RNDIS is up | `USB-NET` §7.9 |
| The `{38460, v01.00.1600, 01.00.1600}` allowlist | obtain the `vs/app.js` web bundle (`vs/app.js:2486-2490` is cited but **not in this tree**), or retire the citation in favour of the two owner's-unit reads | `FIRMWARE-PIN` §7.3, §2.3 |
| Sizes of the g3 capsule/core bundles, needed for a `/blackbox` free-space floor | read them off the listing page — nothing in this tree carries them | `STORAGE-MAP` §6.1, §9.8 |

### Code we simply have not written

| Missing code | Why it blocks a feature | Source |
|---|---|---|
| A **compositing/blend step** into the 1920×1080 buffer | PiP's inset and analog's "capture the DJI OSD" toggle are the *same* missing capability; build it once and both unblock | `FEATURE-HINTS` §4 item 4, rows 4 and 21; `DVR-PATH` §5.2 |
| A **network transport + framing seam** in `g3ctl` | today `UsbBus` has no socket seam, the backend returns `Unsupported`, and `MAX_BULK_FRAME` is 16 KiB — a network video path is a different build, not an extension of `snapshot` | `USB-NET` §6 items 1-7, §7.1; `FEATURE-HINTS` §2 row 3 |
| A **media verb in the wire contract** | the thirteen commands contain no video and no network request; a video verb is additive but does not exist | `WIRE-CONTRACT` §3; `USB-NET` §6.7; `FEATURE-HINTS` row 8 |
| A written **receiver contract + conformance test** | the vendor's compatibility promise is a published contract; ours cannot be tested offline like `--loopback-handshake-test` tests theirs | `FEATURE-HINTS` §4 item 10, row 37 |
| A **free-space preflight / `space` command** | twelve commands (`WIRE-CONTRACT` says thirteen) contain no capacity observation, and `statvfs`/`df`/`ENOSPC`/`avail` appear **nowhere** in backend or toolya | `STORAGE-MAP` §2, §8 gaps 1-2; `INSTALL-ORDERING` (Free space, INFERRED 1) |
| A **log-clear step with typed confirmation** | the vendor treats it as mandatory on the same hardware; we treat it as invisible, and `dispatch::confirmation` does not cover it | `STORAGE-MAP` §8 gaps 3-4; `FEATURE-HINTS` §4 item 1 |
| A **resumable install journal / headset-local superg3** | compensation exists in-process only; a killed backend leaves a new loader beside a stale manifest with no rollback, and every new step widens the window | `BRICK-RISK` §3, §5; `INSTALL-ORDERING` (Transaction death); `FEATURE-HINTS` §4 item 8 |
| A **firmware assertion** in `observe()`, `gate()` and `plan()`, plus a `device` field in `Manifest` | no comparison against an expected build exists anywhere; `plan()` never observes, so a gate-only check is invisible to `--plan`; no downgrade route exists for a newer build | `FIRMWARE-PIN` §2.2, §3, §5, §7 |
| **PC-side version pairing** (backend identity in `status`, refuse on mismatch) | the UI never asks the backend what it is, and the frozen envelope has no field to ask with | `FIRMWARE-PIN` §6.1, §6.3 |
| An **encoder or DVR verbs** (`dvr.start` / `dvr.stop`, mutating class, typed confirm) | there is no encode symbol in the tree at all; `snapshot` is not a precedent because classification and gate differ | `DVR-PATH` §3.1, §5.3; `BRICK-RISK` §1 |
| A **write-side durability layer** — `statfs`, `fsync`, rotation, write-failure accounting | `hook_overlay.so`'s whole syscall surface has no `statfs`/`fsync`/`renameat`, and the drop counter is decode-side only, so ENOSPC is unobservable | `DVR-PATH` §2.4, §6 |
| A **monotonic pts derived at the write site** | `clock_gettime` is already linked but nothing uses it for frame timing; the only constant is 60.000 Hz and there is no 59.94/50 constant | `DVR-PATH` §4 |
| The **`mods unload` fix** (no `mkdir` on a disable path; `clear_boot` on `load` only) | a pending-bootcount unload can still create an enable directory it should not | `INSTALL-ORDERING` (Bootcount skip, INFERRED v1-compatible fix); `BRICK-RISK` §5 |
| A **`storage` observation before every mutating lane** | `plugin.install`/`platform.install` stage into a filesystem the vendor calls "usually always nearly full" | `FEATURE-HINTS` §4 item 1; `STORAGE-MAP` §6.1 |

**No settling action named by any source.** Two rows in `FEATURE-HINTS` §1 are graded UNKNOWN without a command
beside them, so they cannot be scheduled: the 60 Hz desktop-capture **fallback frame source** (row 14 — answered
only to the extent that `GetDC` is the sole GDI import) and the **per-firmware build branching** comparison
(row 28 — needs a second unit that does not exist). Both are listed here so they are not silently dropped.

---

## Conflicts

| # | Conflict | A | B |
|---|---|---|---|
| 1 | **Documents I was told to read vs where the evidence is** | This index's reading list: `FEATURE-HINTS`, `STORAGE-MAP`, `USB-NET`, `DVR-PATH`, `FIRMWARE-PIN`, `TELEMETRY-HINTS`, `INSTALL-ORDERING`, `BRICK-RISK`, `WIRE-CONTRACT` | Four features are anchored in `FEATURE-VIDEO-PATH.md`, `FEATURE-CAMERA-PIP.md`, `FEATURE-FONT-ENGINE.md`, `FEATURE-MOBILE-BITRATE.md`. All four **exist** on disk; none was in scope here. Every claim about them above is relayed through `FEATURE-HINTS` §0/§1, not verified at source. |
| 2 | **Firmware allowlist grade** | `FEATURE-HINTS` row 26 grades `{38460, v01.00.1600, 01.00.1600}` **SPECIFIED**, citing `CHK:124` (`on-device-checklist.md`) → `vs/app.js:2486-2490` | `FIRMWARE-PIN` §2.3 records `grep -c` = **0** for `38460`, `01.00.1600` and `e3t_zv902` in `COMP`, and `find . -name app.js` → nothing; the expected value sits in NUL placeholders supplied at run time. It grades the same row **INFERRED-by-documentation**. The stronger claim is the one with a source file that does not exist in this tree. |
| 3 | **Which property is the pin** | `FEATURE-HINTS` row 26 and the vendor both use `ro.build.version.incremental` | `FIRMWARE-PIN` §2.1 shows our code reads `ro.build.display.id` (`device.rs:99`) and labels it "Firmware" in the UI — a *different* property. The settle command in `FEATURE-HINTS` §3 would therefore answer a question our product never asks. |
| 4 | **`fb_shared` size** | `contract.rs:31`: `u32-counter + 60B-pad + bgra-1920x1080` = 8,294,464 (one slot) | `fb_receiver` `0x4005f0`: `ftruncate 0xFD2040` = 16,588,864 (two slots). `TELEMETRY-HINTS` §7 flags this as unresolved; `STORAGE-MAP` §6 (32 MiB floor) and `DVR-PATH` §2.1 quote the two-slot figure as settled fact without carrying the flag forward. |
| 5 | **DUML frame ceiling and layout** | `TELEMETRY-HINTS` §2/§7: 1023-byte ceiling (`duml-frame-SPECIFIED.md`) vs 255 (`spec.rs:42`), and two incompatible byte layouts (`lib.rs:89-107` vs `frame.rs:1-24`); "do not use `frame.rs` until one captured frame settles it" | `WIRE-CONTRACT` §9 states the `0xFF` length ceiling, byte-4 flags, byte-5 source and byte-6 destination as **SPECIFIED gate fields** — offsets that match `lib.rs` only. It picks a side the other document says is unproven. |
| 6 | **`/blackbox/upgrade` staging durability** | `BRICK-RISK` §2 lists `/blackbox/upgrade/g3-upload-*` persistence as **UNKNOWN** | `STORAGE-MAP` §3 grades the same path **INFERRED durable** (`REMOTE_STAGING_DIR`, `staging.rs:28`) and derives a free-space floor discussion from it. |
| 7 | **Inbound PC video transport** | `USB-NET` §1 row 7 / §5: PC Sim sends **1080p H.264** over TCP 9153; bulk is primary, network is fallback | `TELEMETRY-HINTS` §1 and `FEATURE-HINTS` row 5 describe the inbound device path as **FIFO + JPEG** (`fb_pipe` → `fb_receiver`). `TELEMETRY-HINTS` §7 already records the contradiction (`contract.rs:47` asserts `TCP:7777` + `ffmpeg -f mjpeg` vs the FIFO); no document reconciles H.264-TCP with JPEG-FIFO as "two different lanes". Treat the inbound transport as **unsettled** until the capture in "What blocks us" lands. |
| 8 | **Command count** | `WIRE-CONTRACT` §2/§3: **thirteen** command names, enumerated and matching the §3 table | `FEATURE-HINTS` row 32 and §4 item 1, and `STORAGE-MAP` §8 gap 2, say **twelve** (`STORAGE-MAP` lists 11 toolya argv arms). Different layers may be meant, but no document says so; the "twelve commands contain no storage observation" argument holds either way. |
| 9 | **Is contract v1 "frozen"?** | `FIRMWARE-PIN` §5 (shape table) and §6.1 state "contract v1 is frozen" and "the frozen v1 envelope has no field to ask with", and reason from it | `WIRE-CONTRACT` §10 states the opposite as **SPECIFIED**: "`C` freezes nothing: `grep -c -i frozen CONTRACT.md` returns 0. The 'v1, new fields only' rule lives in `AGENTS.md`, not in the contract itself." `FEATURE-HINTS` §4 item 1 agrees with `WIRE-CONTRACT` ("frozen v1 is not actually stated"). The additive-field argument survives either way, but the premise as `FIRMWARE-PIN` states it is not supported by the contract. |

**Not a conflict, recorded so it is not re-discovered:** `INSTALL-ORDERING` reaches the opposite *conclusion*
from `BRICK-RISK` §5 on `mods unload` — `BRICK-RISK` calls the pending-bootcount bypass a gap, `INSTALL-ORDERING`
shows `CONTRACT.md:83-88` and the UI both permit it as intentional v1 recovery behaviour. What disagrees is the
audit's *classification*, not its control-flow analysis. Its v1-compatible fix (no `mkdir` on unload) is on this
page under missing code.
