# TELEMETRY-HINTS — what the goggles provably receive from the PC, and every candidate delivery mechanism

Scope: PC → Goggles 3. Research source: `docs/source/g3-announcements.txt` (g3 sells a
telemetry plugin on this hardware). Grading: **SPECIFIED** = the quoted tool output or `file:line`
shows it · **INFERRED** = names, neighbours or vendor prose say it · **UNKNOWN** = needs the one
command named beside it.

Key paths. `loader.c` = `reference/goggles-backend/references/natartos-source/src/natartos_loader.c` ·
`common.h` = `.../references/natartos-source/include/natartos_common.h` ·
`device.rs` = `reference/goggles-backend/integrations/toolya/device.rs` ·
`contract.rs`/`lib.rs` = `goggles-backend/target/toolya-offline-src/core/src/` ·
`decomp` = `transport-research/07-references/implementation reference/device-layer-FULL.c` ·
`relay.md` = `transport-research/04-vendor-behaviour/relay-network-superseded.md` ·
references = `goggles-backend/references/natartos-offline/`.

Headline: **no telemetry or OSD ingest from the PC exists anywhere in the evidence.**
`llvm-strings -n 4` over all nine shipped ELF references: `osd|telemetry|duml|mavlink` = 0 hits
(only `dl-trampoline.o` and the letters `bosdth` match, both toolchain noise). `llvm-strings -n 5`
over `reference,research/g3/g3-companion.exe` (14,000 strings): `telemetry` 0, `osd` 0,
`mavlink` 0. `grep -c telemetry decomp` = 0, `grep -c osd decomp` = 0. g3's telemetry plugin is
therefore entirely on-device, not something the vendor companion carries (SPECIFIED by absence).

## 0 · Decision table

| # | Mechanism | Evidence | Cost | Risk of bricking |
|---|---|---|---|---|
| 1 | **New wire request handled by the existing companion** | **SPECIFIED** the verb set is a fixed string-compare chain ending in a throw: `if (sub_1146EC(Buf1,"duml.send") == 0) { … throw "unknown transport primitive"; }` (`decomp:12202-12206`); shipped verb list verbatim from the binary: `usb.bind usb.release bulk.open bulk.exchange bulk.close duml.send stock.stage.begin stock.stage.commit stock.stage.abort stock.read stock.discard stock.stage.small stock.bootstrap.launch stock.identity`. **SPECIFIED** no extension surface: no `LoadLibrary`/`.dll`-load string, no plugin directory; the binary refuses local device work — `fatal("unsupported local command; use the website for device operations")` (`relay.md:56`); the local listener answers only `POST /v1/pairing/discover` with a one-key 64-hex-nonce body (`relay.md:473-474,613`). | Patch a Rust release binary, **or** impersonate the website: implement `POST /v1/relay/start` → `{"relay_token":…}`, `POST /v1/relay/poll`, `POST /v1/relay/alive` (`relay.md:401-403`) and launch `g3-companion.exe connect --server http://127.0.0.1:<port>`. Host-only, no device code. Cheaper still: **our own sender already exists** — `make_pkt(dst,cmd_set,cmd_id,payload,ack,seq)` (`lib.rs:102`) over the bulk pipe (EP_OUT 0x04 / EP_IN 0x85, `lib.rs:5`). | **None new.** A verb that only forwards DUML writes nothing persistent. Inherits only what it sends (see #4). |
| 2 | **A file the reader polls** | **SPECIFIED** readers are the platform's normal idiom: the consumer polls the `fb_shared` counter every `tv_nsec=0x00fe502a` (16,666,666 ns — `mov x8,#0x65` nanosleep, `llvm-readobj hook_overlay.so 0x1c18-0x1c28`, rodata `0x36b0`) then `pread64(fd,&w,4,0)` (`0x1cb8-0x1cc4`, `mov x8,#0x43`, `x2=4`, `x3=0`); existence flags `/data/local/tmp/fb_stop` (rodata 0x3030) and `/data/local/tmp/fb_override` (0x3110) gate the whole thread (`0x1c68-0x1c90`); stock opens bitmaps from `/system/etc/extern_bitmap/` and `/etc/extern_bitmap/` (`llvm-strings -t x hook_bitmap.so` → `be0`, `c00`; suffix list `.jpg .bmp .png .BMP .JPG .PNG` at `a68-a98`). **SPECIFIED** writer exists: temp-file push, sha256 read-back, `mv -f` commit (`device.rs:51-63`). | One mod with a poll loop built only from `common.h` (`sys_openat:41`, `sys_read:86`, `sys_nanosleep_ms:104`); host side already ships (`mods.set`, `plugin.install`) — no new wire work. Cheapest of the four. | **LOW.** Payload lands in `/data/local/tmp`, never on the boot path. The only exposure is the loader's own counter if the mod blocks in init (`loader.c:427`); recovery is the confirmed `platform.recover` → `device.rs:180-188`. |
| 3 | **A plugin `.so` exporting a symbol the loader calls** | **SPECIFIED** the loader resolves exactly three mod-side names, once each: `natartos_mod_init` (`loader.c:333`), `natartos_health_signal` (`:341`, first export only `:339-346`), `natartos_mod_register` (`:378`); `grep -n dlsym loader.c` = 8 lines, all accounted for. No `dlclose`, no re-scan, no callback registry. **SPECIFIED** a *different* symbol is called per frame by the vendor display path: `hook_overlay.so` exports `T duss_hal_display_push_frame` 0xdb0, which bumps a counter then tail-branches with its arguments intact (`x9=x0, w10=w1, x11=x2` at `0xdc0-0xdc8`; `mov x2,x11 / mov w1,w10 / mov x0,x9 / br x16` at `0xe10-0xe20`). | Zero new delivery work — the `.so` *is* the payload — but it buys code residency, not a data channel: the bytes must still arrive by #2 or #4. | **HIGHEST.** Every mod is mapped inside `dji_glasses`' constructor; a crash or hang during `natartos_mod_init` burns one bootcount per launch and five trips safe mode (`loader.c:25,427`, threshold `:416-419`), where no mod runs at all. `natartos_patch_vmt` restores `PROT_READ` only (`common.h:241`). Recoverable, but only by a confirmed `platform.recover`. |
| 4 | **An extension of an existing frame format** | **SPECIFIED 60 spare bytes reachable through the display path.** Producer opens `fb_shared` `O_RDWR\|O_CREAT` (`mov w1,#0x42`, `0x4005d0-0x4005e0`), `ftruncate64` to `0xFD2040` (`0x4005f0-0x4005fc`), then zeroes the whole 64-byte header — `stp q0,q0,[x3]` and `stp q0,q0,[x3,#0x20]` (`0x400650`, `0x400658`). Consumer reads **only** `[0,4)` (`pread64(…,4,0)`) and copies from `0x40 + (counter&1)*0x7e9000` (`0x1ce0-0x1cf4`). Nothing in either reference touches bytes 4..63; `contract.rs:31` names the layout `"u32-counter + 60B-pad + bgra-1920x1080 (8294464 total)"`. | Needs a device-side producer change (extend `fb_receiver`, or a header-writer mod) — so it inherits #3's install risk — then the PC needs no new transport: the payload rides the SPECIFIED `fb_pipe` JPEG path. Medium/high. | **MODERATE.** Nothing persistent, but the same bytes are copied to the panel every 16.7 ms; a bad value shows as a broken picture, recovered by `rm /data/local/tmp/fb_override` or the shipped cleanup (`0x3208`). **The DUML variant is the dangerous one:** an unobserved `cmd_set`/`cmd_id` can reboot the goggles or leave USB in another mode — that is exactly what `cmd_set 0x07 / cmd_id 0x64` exists to do (`contract.rs:20`; "goggles re-enumerate in ~5s", `usb.rs:263`). |

Reading of the table: #1 and #4 change who speaks, #2 and #3 change who listens. Only #2 needs no
write outside `/data/local/tmp`, and only #2's payload is bounded by the filesystem rather than by a
64-byte field.

## 1 · What the goggles receive today, exactly

Every PC → device channel that is SPECIFIED to work, with the receiver named.

| Channel | Accepted shape, verbatim | Receiver | Proof | Grade |
|---|---|---|---|---|
| ADB shell, uid 0 | one `sh` script string; our wrapper appends `printf '\n__GOGGLESCTL_EXIT=%s\n' "$r"` | `/system/bin/sh` in the goggles | `device.rs:19-26` (`dev.shell_command(&script,…)` at `:21`), `:27-35` | SPECIFIED |
| ADB file write | bytes → `<parent>/.gogglesctl-<unique>` → sha256 read-back → `chmod <mode> tmp && mv -f tmp <dest>` | kernel filesystem | `device.rs:51-63`; destinations `/vendor/natartos/{mods,enabled}` `device.rs:167-178`, `/data/.natartos_*` `device.rs:126-128,180-188` | SPECIFIED |
| DUML command frame | `55 0e 04 66 2a 1b 11 27 40 07 64 01 34 9d` = `0x55 \| len \| (len>>8)\|4 \| crc8(0x77) \| src=0x2a \| dst=0x1b \| seq=0x2711 \| ack=0x40 \| cmd_set=0x07 \| cmd_id=0x64 \| payload 0x01 \| crc16(0x3692)` | goggles DUML stack; effect is USB re-enumeration into ADB | test vector `contract.rs:86`, command tuple `contract.rs:20`, builder `lib.rs:102-107`, framing `lib.rs:89-97` | SPECIFIED (empirical — `lib.rs:6-8`: "empirically 0x64 on fw 01.00.1600 (0x65 does NOT trigger)") |
| DUML handshake | 4 fixed bodies + 24 repetition frames, stops early on `</dji>` | goggles DUML stack | `lib.rs:145-172`, `expect: b"</dji>"` `lib.rs:173`; response matched by `contains_subslice` `usb.rs:234-260` | SPECIFIED |
| `duml.send` (companion verb) | `{destination≤0xFF, command_set≤0xFF, command_id≤0xFF, payload: byte[] ≤ 0x40, disconnect_expected: bool}` → `{sent, acknowledged, response}` | goggles DUML stack, 5000 ms window | `decomp:12202-12300`; type check `decomp:12248`, cap `n0x40 > 0x40 → "transport payload exceeds bound"` `decomp:12253`; `sub_140154CC0(&v281,&n2,5000)` `decomp:12281`; summary `transport-research/02-protocols/transport-primitives.md` §8 | SPECIFIED |
| `stock.stage.*` upload | `{name, size}` with `1 ≤ size ≤ 0x8000000`, then `{offset, hex}` chunks, `max_chunk_size: 0x400000` | DJI file-transfer engine, staging dir | `decomp:12079` (`(n0xFF-1) > 0x7FFFFFF`), `:12116-12118` (`max_chunk_size`, `LODWORD(n0xFF)=0x400000`) | SPECIFIED |
| `stock.read` | `{kind:"evidence"\|"receipt", value, timeout_seconds}` → ≤ `0x1000` bytes | `/data/export/exported/g3_evidence.json`, transfer receipt | bound `decomp:12405-12406` (`<= 0x1000 → "stock read exceeds response bound"`); allowlisted path `decomp:30299-30302`, `:42680` | SPECIFIED |
| JPEG frame into a FIFO | `u32 LE length` then that many bytes, `1 ≤ len-1 ≤ 0x3fffff` (`0x400a54-0x400a60`), payload must decode as JPEG | `fb_receiver` → `/data/local/tmp/fb_shared` | `malloc(0x400000)` `0x40089c`, `stbi__load_and_postprocess_8bit(req_comp=4)` `0x400acc`; `docs/FEATURE-VIDEO-PATH.md:58-67`; FIFO created by `mod_stream.so` `nohup sh -c 'rm -f /data/local/tmp/fb_pipe; mkfifo …'` | SPECIFIED |
| NC01 icon file | `"NC01" \| u32 w \| u32 h \| w*h*4`, `1 ≤ w,h ≤ 256` | the stock toolkit, via `natartos_menu_register` | `hook_menu.so` parse `0xfb0-0x11c8`, buffer `0x40000`; `natartos_icon_doom.rgba` = 43276 = 12 + 104·104·4; `docs/FEATURE-FONT-ENGINE.md` rows 9-15 | SPECIFIED |

**Nothing in that table carries telemetry or OSD text.** What the *stock* display provably acts on
from the PC is limited to (a) DUML commands, (b) an image file the toolkit opens by name
(`hook_bitmap.so` proves the open() sites exist; that the goggles then parse the file is INFERRED),
(c) complete frames a mod copies into the display buffers. Everything else is our own reference's
pipeline, not the stock UI's.

The reverse leg is equally narrow and equally SPECIFIED: `duml.send` returns a `response` byte string
(`decomp:12300`), `stock.read` returns ≤4096 bytes of one allowlisted file (`decomp:12405`), and
`snapshot` is `kill -WINCH` + a bare `0x7e9000`-byte BGRA readout with no header, truncated on every
capture (`docs/FEATURE-VIDEO-PATH.md:44-49,82`).

## 2 · The one armed conflict in the wire code: two DUML encoders

Both are in-tree; they are not the same format, and only one is empirically confirmed.

| Encoder | Layout | Where | Status |
|---|---|---|---|
| Toolya / device-layer | byte0 `0x55` · byte1 total-len low · byte2 `(len>>8)&3 \| 0x04` · byte3 `crc8([0,3), seed 0x77)` · byte4 flags · byte5 src · byte6 dst · byte7 hdr[3] · byte8 hdr[32] · byte9 `command_set` · byte10 `command_id` · 11.. payload · tail2 `crc16([0,len-2), seed 0x3692)` | `lib.rs:89-107`; byte-by-byte builder proofs `transport-research/02-protocols/duml-frame-SPECIFIED.md:14-31` | **SPECIFIED** by the adb-enable test vector and live device behaviour. Overhead 13 B; ceiling `0x3FF` = 1023 B (`duml-frame-SPECIFIED.md:16-17`). |
| `g3-duml` crate | byte1 `(body_len<<2) \| version` · byte2 `cmd_type` · byte3 `enc` · 4..6 seq · 6 cmd_set · 7 cmd_id · trailing `crc8` then `crc16` | `g3ctl/crates/g3-duml/src/frame.rs:1-24`; `spec.rs:42` sets `VERIFIED_MAX_FRAME_LEN = 0xFF` | **CONFLICT** — `spec.rs:1-7` states the public shape "is wrong in three specific ways"; `PUBLIC_V1` and `VERIFIED_V1` are both still in the tree. Do not use `frame.rs` to push a new payload until one captured frame settles which one the firmware parses. |

Also worth stating plainly, because it sets the ceiling for #1 and #4: our own encoder does **not**
enforce the 1023-byte bound — `frame()` computes `n = body.len() + 6` and emits `(n & 0xFF)` and
`((n >> 8) & 3) | 4` with no error (`lib.rs:89-97`) — while the vendor's builder throws above `0x3FF`
(`duml-frame-SPECIFIED.md:16-17`). A 2000-byte payload produces a frame whose length byte lies. SPECIFIED
from both sources.

## 3 · The four candidate mechanisms

### 3.1 A new wire request handled by the existing companion

**For.** The channel is already authenticated, already rooted, and already generic: `duml.send`
forwards an arbitrary ≤64-byte blob to any `cmd_set`/`cmd_id` and returns the device's answer
(`decomp:12202-12300`); `stock.stage.*` forwards an arbitrary ≤128 MiB file into the DJI transfer
engine. Transport caps are generous — relay request ≤12 MiB, response ≤36 MiB, `/v1/relay/*` HTTP
body ≤40 MiB, chunk payload ≤4 MiB (`relay.md:617-618`) — and the envelope is plain HTTPS JSON
polling, not a external binary channel (`relay.md:401-403`).

**Against.** The dispatch is a closed string-compare chain ending in a throw
(`decomp:12202-12206`), there is no DLL/plugin loader in the binary, and the binary deliberately
refuses device work from the command line (`relay.md:56`). The local HTTP listener is pairing-only,
one body shape, 64-hex nonce, 1..=128-byte body (`relay.md:473-474,613`), so it cannot inject a
command locally. "A new request" therefore means *patching a third-party release binary* or
*replacing the website*. And g3's own telemetry product does neither — the companion has zero
telemetry/OSD strings, which is what you would expect if the plugin is a device-side file uploaded
through the existing verbs (SPECIFIED absences above; INFERRED that g3 rides `stock.stage.*`).

**Ceiling.** 64 bytes of opaque payload per `duml.send` (host-side cap, `decomp:12248-12253`);
1010 bytes of payload per frame if you use your own sender (`1023 − 13` header,
`duml-frame-SPECIFIED.md:16-17`); 128 MiB per staged file.

**The one experiment.** Capture one real session's `/v1/relay/poll` response, then replay it against
the untouched binary and follow it with a payload test. Start
`g3-companion.exe connect --server http://127.0.0.1:8080` against a 30-line local server
answering `/v1/relay/start` → `{"relay_token":"x"}`, `/v1/relay/alive` → `{}`, `/v1/relay/poll` →
the captured command wrapper, first with the control tuple (`cmd_set 0x07, cmd_id 0x64,
payload [0x01]`) — **expect the goggles to re-enumerate into ADB** — then with the same tuple and a
64-byte payload whose first byte is `0x01` — **expect `acknowledged:true` and a non-empty
`response`**. Re-enumeration on run 1 proves the replay path; `true` on run 2 proves the ≤64-byte
opaque channel is a usable data pipe with no new verb at all. UNKNOWN until then: the exact transport
wrapper shape — the capture settles it.

### 3.2 A file the reader polls

**For.** This is what the platform already does everywhere. `fb_shared` is polled on a 60 Hz
`nanosleep` and read with a 4-byte `pread64` at offset 0 (`0x1c18-0x1cc4`); `/data/local/tmp/fb_stop`
and `/data/local/tmp/fb_override` are pure existence flags checked every iteration
(`0x1c68-0x1c90`); `natartos_background` is a toggle file (`hook_bitmap.so` rodata `0xaf0`, `0xbb0`);
the bootcount is a 4-byte file (`loader.c:28,189-203`); icons are files. The write side already
exists and is already used by the shipping installer (`device.rs:51-63`). A mod needs no new
primitive: the whole loop is `sys_openat` + `sys_read` + `sys_nanosleep_ms`
(`common.h:41,86,104`).

**Against.** Only cadence and throughput are missing, and neither is measured. ADB sync moves
≤65,535-byte data chunks (`docs/FEATURE-VIDEO-PATH.md:90`, citing `adb_session.rs:113`,
`BUFFER_SIZE=65535` at `:18`); the DCS path is worse for a hot loop — ≤2048 fragments of 64..1024
bytes (`g3ctl/crates/g3-dcs/src/fragment.rs:21-34`) inside a ≤64 MiB archive, staged as
`/blackbox/upgrade/g3-upload-*.g3part` (`staging.rs:22-28`). A poll loop also costs a thread
and wakeups inside `dji_glasses`; the shipped 60 Hz poller is the only measured precedent.

**Ceiling.** The filesystem. Practical limits: one `adb push` at sync-chunk granularity; one DCS
archive ≤64 MiB; per-read latency = the mod's own sleep interval (SPECIFIED only at 16.6 ms, `0x36b0`).

**The one experiment.** Deploy a hello-class mod that polls `/data/local/tmp/nttele.bin` and, on each
`u32` counter change, appends one line `ttele seq=<n>` to `/data/local/tmp/natartos.log`; then
`adb push` a new counter value three times and run
`adb shell 'grep -c "ttele seq=" /data/local/tmp/natartos.log'`. **Three lines = PC→mod data delivery
works with zero new transport; fewer = the reader missed a write, and the miss rate is the finding.**
Then the throughput number: `adb push` a 5,000,000-byte file and time it (the measurement
`docs/FEATURE-VIDEO-PATH.md:87-95` asks for).

### 3.3 A plugin `.so` exporting a symbol the loader calls

**For.** The ABI is SPECIFIED and small: `int natartos_mod_init(void *(*resolve)(void*,const char*))` is
called with the process's own `dlsym` (`loader.c:331-336`), `natartos_mod_register` after the whole
scan (`:374-382`), and the first `natartos_health_signal` object is cached (`:339-346`). The resolver
argument is the important part: a mod can reach any symbol the host process has, including
`pthread_create` and libc (INFERRED — bionic is present in any Android process; settle with
`adb shell 'llvm-nm -D /apex/com.android.runtime/lib64/bionic/libc.so | grep -w socket'`). A mod is
never unloaded, so its state is resident until process exit (`grep -c dlclose loader.c` = 0).

**Against.** The loader calls each of the three names **once** and never again — no message loop, no
per-frame hook, no re-scan. A `.so` cannot be *handed* a payload by the loader; it can only run code
that fetches one. The one SPECIFIED repeatedly-called symbol is not a loader call at all:
`duss_hal_display_push_frame` is called by the vendor's own display path every frame, and
`hook_overlay.so` interposes it (`llvm-nm -D` → `T duss_hal_display_push_frame 0xdb0`; the export
increments two counters and tail-branches with `x0,x1,x2` intact, `0xdb0-0xe28`). That is a per-frame
*tick*, not a data channel.

**Ceiling.** 0 bytes of payload through any symbol. What it buys is unlimited: arbitrary code inside
`dji_glasses` with `dlsym` in hand — which is why every other mechanism on this page ultimately needs
one.

**The one experiment.** Build one mod exporting `natartos_mod_init`, `natartos_mod_register` **and** a
decoy `natartos_telemetry_push` that appends a marker if ever called; log entry to each real entry
point; launch once and wait 60 s. **Expect `natartos_mod_init` 1×, `natartos_mod_register` 1×, decoy
0×** (`adb shell 'grep -c …'`). Any decoy call falsifies the closed-symbol-surface claim, and that
would be the cheapest delivery mechanism in this whole document.

### 3.4 An extension of an existing frame format

**For.** There is real, unused room, in a file both sides already handle:

| Format | Used | Free | Proof |
|---|---|---|---|
| `fb_shared` 64-byte header | bytes 0..3 = atomic counter | **bytes 4..63 (60 B)**, zeroed once by the producer, never read or written again | `stp q0,q0,[x3]` `/ [x3,#0x20]` `0x400650`,`0x400658`; `pread64(…,4,0)` `0x1cb8-0x1cc4`; `contract.rs:31` |
| `fb_shared` body | 2 × 8,294,400 B BGRA, parity-selected | none | `ftruncate 0xFD2040` `0x4005f0`; `0x1ce0-0x1cf4` |
| `fb_pipe` frame | 4-byte length + JPEG | 0 — framing is the length alone; any non-JPEG fails `stbi__jpeg_*` | `0x400a50-0x400a68`; `docs/FEATURE-VIDEO-PATH.md:58-67` |
| NC01 icon | 12-byte header + RGBA | 0 — byte-exact `w*h*4` | `hook_menu.so 0xfb0-0x11c8` |
| `screencap.bin` | 8,294,400 raw BGRA | 0 — no header at all | `docs/FEATURE-VIDEO-PATH.md:44-49` |
| PLB1 bulk frame | 24-byte header + ≤768 B | header fields A..E, semantics unknown; `version` must be 1 | `transport-research/02-protocols/plb1-bulk-frame.md:7-26`; `spec.rs:66-77` |

**Against.** The room is only usable if a *device-side* writer exists, and none does today: the PC's
only SPECIFIED route into `fb_shared` is JPEG pixels through `fb_receiver`, which zeroes the header at
startup and never writes it again. So this mechanism always drags in #2 or #3 for the producer side.
For DUML, a "format extension" is really a *command-space* extension: byte 2 bit 2 is a constant
version marker and bits 0-1 are length (`duml-frame-SPECIFIED.md:20-21`), so there is no version field to
negotiate a richer payload with. PLB1 does have a version byte, but the parser accepts only `1` —
`version = 1 (parser rejects anything else -> "unsupported bulk frame")`
(`plb1-bulk-frame.md:10,23`) — so bumping it is a device-side change, not a PC-side one.

**Ceiling.** 60 spare header bytes per frame slot (free, in-band, refreshed with every frame); or
4,194,304 B per `fb_pipe` frame if you redefine the payload inside a JPEG-shaped envelope
(`malloc(0x400000)` `0x40089c`); or, on DUML, 1010 B per frame with our own sender versus 64 B
through `duml.send`.

**The one experiment.** Prove bytes 4..63 survive traffic, then prove a reader sees them. With
`fb_receiver` streaming, write a magic into the header —
`adb shell 'printf "NTT1\x01\x00\x00\x00" | dd of=/data/local/tmp/fb_shared bs=1 seek=4 conv=notrunc'`
— wait 10 s, then `adb shell 'od -An -tx1 -j4 -N8 /data/local/tmp/fb_shared'`. **`4e 54 54 31 …`
still there = the header is a live sideband through the display path; zeros = the producer or the
overlay rewrites it and the mechanism dies here.** Then have a mod `pread64` offset 4 and log it,
which closes the loop end to end. (If the chosen format is DUML instead: send one 1010-byte payload
through our own encoder and read `acknowledged` — that measures whether the 64-byte cap is a host
limit or a device one.)

## 4 · Payload ceiling, all mechanisms and formats on one page

| Bound | Value | Source |
|---|---|---|
| `duml.send` payload | **64 B** (host-side cap) | `decomp:12248-12253` |
| DUML V1 frame, vendor builder | **1023 B** total ⇒ 1010 B payload | `duml-frame-SPECIFIED.md:16-17` |
| DUML frame, `g3-duml` `VERIFIED_V1` | 255 B total | `spec.rs:42` |
| DUML frame, our encoder | no check — length is masked and lies above 1023 | `lib.rs:89-97` |
| `duml.send` window | 5000 ms | `decomp:12281` |
| DUML dispatcher queue | 32 pending | `decomp:32704`; `transport-primitives.md` §9 |
| DUML logical request / timeout | 16384 B; 1..=30000 ms | `decomp:32610-32612` |
| PLB1 bulk payload | 768 B (`0x300`), version 1 only | `plb1-bulk-frame.md:7-26`; `spec.rs:66-77` |
| `stock.stage` file / chunk | 128 MiB / 4 MiB | `decomp:12079`, `:12118` |
| `stock.read` response | 4096 B | `decomp:12405` |
| Relay transport request / response | 12 MiB / 36 MiB | `relay.md:618` |
| `/v1/relay/*` HTTP body | 40 MiB (`0x2800000`) | `relay.md:358`, `:617` |
| DCS archive / fragment / count | 64 MiB / 64..1024 B / 2048 | `g3-dcs/src/fragment.rs:18-34` |
| ADB sync data chunk | 65,535 B | `docs/FEATURE-VIDEO-PATH.md:90` |
| `fb_pipe` JPEG frame | 4,194,304 B | `fb_receiver 0x40089c`, `0x400a54-0x400a60` |
| `fb_shared` header / slot | 64 B (4 used) / 8,294,400 B ×2 | `0x4005f0`, `0x400650` |
| NC01 icon | 12 + 256·256·4 = 262,156 B, menu icon path only | `hook_menu.so 0x498-0x4d4`, `0xfb0-0x11c8` |
| Backend JSONL reply | no stated line cap; `logs.tail n ∈ 0..10000` | `docs/WIRE-CONTRACT.md` §2; `protocol.rs:112` |

## 5 · What "richer telemetry" can mean here, per the only vendor that ships it

g3's own words, `docs/source/g3-announcements.txt`:

- "It sends data received by the goggles to compatible PC software for display, logging or supported
  integrations. **Telemetry and live video are separate outputs.**" (FAQ)
- "Why does the raw output look like strange characters? It is data for software to decode, not a
  plain-text dashboard." (FAQ) — the goggles side emits a binary blob; the PC decodes it.
- "Can I use JSON, CSV or MAVLink? These are output options handled by the PC receiver." (FAQ) — the
  richer formatting lives on the PC, so the device-side payload may be small.
- "Does it contain every flight value? No." (FAQ)
- Direction, from the video sibling: "the Direct Live-View plugin provides a live video output to
  compatible PC receiver or restreaming software **over the USB network connection**" (FAQ), and
  PiP "adds a smaller extra video view" fed by "supported video supplied by a PC" (FAQ).

Two readings follow, and they change which mechanism matters. If the payload is *goggles → PC*
telemetry, the shipped narrow channels (`duml.send` `response`; `stock.read` ≤4096 B of one
allowlisted file) are the only SPECIFIED carriers, and a richer feed needs a device-side publisher —
mechanisms #2/#3 applied in reverse. If the payload is *PC → goggles* OSD text, nothing in the
evidence accepts it today, so #2 or #4 must be built. The one unexplained transport is g3's "USB
network connection": `contract.rs:37` carries `RNDIS = "rndis,mass_storage,bulk,acm,adb"` as a
`sys.usb.config` value, but no code in the tree ever applies it (SPECIFIED absence: `grep -rn rndis
--include=*.rs` returns only that constant plus two JSON emitters in `lib.rs:232,258`). Whether that
string makes the goggles a network host is UNKNOWN — settle it with
`adb shell 'getprop sys.usb.config; setprop sys.usb.config rndis,mass_storage,bulk,acm,adb; sleep 3; ip addr'`
and one `ping` from the PC.

## 6 · Unknowns, ranked, each with the one command that settles it

1. **Does the device answer a DUML command outside the adb-enable triple?** Send our own frame
   (`lib.rs:102`) to a candidate telemetry `cmd_set`/`cmd_id` and read the bulk-IN bytes; a `0xC0`-tagged
   reply means the command space is open, silence means it is not — `usb.rs:304` shows the reply shape
   the shipping code already looks for (`r.len() >= 11 && r[8] == 0xC0 && r[10] == cid`).
2. **Is the 64-byte `duml.send` cap host-side only?** `duml.send` with a 65-byte payload → expect
   `"transport payload exceeds bound"` before any USB write (`decomp:12253`); then the same bytes
   through our own encoder → device answer or not.
3. **Do `fb_shared` header bytes 4..63 survive live traffic?** The `dd`/`od` probe in §3.4.
4. **Can a self-hosted relay drive the unmodified companion?** `connect --server http://127.0.0.1:8080`
   with the three endpoints of `relay.md:401-403` and a captured wrapper.
5. **Does the loader ever call a fourth symbol?** The decoy-export experiment in §3.3.
6. **Does the goggles firmware act on `sys.usb.config rndis,…`?** `setprop` + `ip addr` as in §5.
7. **Which DUML encoder matches the firmware** — toolya's 13-byte-header build (`lib.rs:89-107`) or the
   crate's `PUBLIC_V1` shape (`frame.rs:1-24`)? Capture one frame in each direction with
   `duml.send` and compare the CRC spans.
8. **What is the DUML response budget?** The binary holds `"DUML response exceeded its bounded stream
   budget."` (`decomp:28119`) with no literal beside it; bisect a multi-frame response and read where
   it trips.
9. **Does the stock UI parse `/data/screendesk_1920.bmp` as its boot background?** `contract.rs:25-26`
   names the path and format (`bmp-24bit-1920x1080-bgr-bottomup-54hdr`) with no proof of a reader:
   `adb shell 'strings /vendor/bin/dji_glasses | grep -i screendesk'`.

## 7 · Conflicts recorded, not resolved

| Conflict | A | B |
|---|---|---|
| `fb_shared` total size | `contract.rs:31`: `"u32-counter + 60B-pad + bgra-1920x1080 (8294464 total)"` (one slot) | `fb_receiver 0x4005f0`: `ftruncate 0xFD2040` = 16,588,864 (two slots) |
| DUML frame ceiling | `duml-frame-SPECIFIED.md:16-17`: `0x3FF` = 1023 | `spec.rs:42`: `VERIFIED_MAX_FRAME_LEN = 0xFF` = 255 |
| DUML layout | `lib.rs:89-107` — byte 9 is `command_set`, byte 10 `command_id` | `frame.rs:1-24` — byte 2 `cmd_type`, byte 6 `cmd_set`, byte 7 `cmd_id` |
| One-slot producer vs parity consumer | `doom_goggles` `ftruncate 0x7E9040` (one slot) | consumer always reads `counter & 1` (`0x1ce0`) — `docs/PLUGIN-MODULE-MAP.md:64` calls the consequence UNKNOWN |
| PC video transport | `contract.rs:47` asserts `TCP:7777` and `ffmpeg -f mjpeg tcp://…`; `contract.rs:57` pins `STREAM_PORT 7777` | `mod_stream.so`/`fb_receiver` use a FIFO and a bare 4-byte-length stream; `docs/FEATURE-VIDEO-PATH.md:33-37,58-67` records the contradiction |
| g3's claim of a USB *network* channel | FAQ: "over the USB network connection" | `contract.rs:37` `RNDIS` string, never applied by any code in the tree |
