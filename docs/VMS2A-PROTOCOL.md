# Streaming transport specification

This note describes sender-to-receiver TCP framing: connection direction, startup
handshake, readiness response, idle keepalives and length-prefixed video payloads.
The sender and receiver roles are distinct; a configured receiver port is not a
host listening port.

Status labels describe the specification and its open questions. Receiver
conformance, negotiated limits and any uncertain byte order still require an
independent compatibility check. No live receiver result is implied here.

Component names below are neutral reference labels. The frame magic and numeric
fields describe the interface; component labels are not external filenames.

---

## 0. references and one correction to USB-NET.md

| reference | Path | SHA-256 (first 16) | Bytes |
|---|---|---|---|
| StreamSender **current** (primary subject) | `reference,research/g3-downloads/recorded/current/StreamSender/StreamSender.exe` | `557766fa3d3707b1` | 1 606 656 |
| StreamSender **stale** (cross-check) | `reference,research/g3-downloads/recorded/stale/StreamSender/StreamSender.exe` | `bbc195816a033132` | 1 271 808 |
| Companion runtime host (carve) | `notes/transport/07-references/bin/embedded-runtime.exe` | `484c3935c482b5a0` | 2 531 840 |
| Companion launcher resources (carve) | `reference,research/g3_win.bin` | `18aed76f28e69172` | 3 000 001 |

**Correction — there is no 5-byte `VMS2A` magic.** `llvm-strings -t x -n 4` reports `1f3a9 VMS2A`
and `104c08 VMS2 ready reply and idle keepalive passed`. The first hit is a **decoding reference**:
file offset `0x1f3a9` is inside `.text` (VA `0x14001ffa9`), and the five bytes `56 4D 53 32 41` are
`add eax, 0x32534D56` (imm32 = `"VMS2"`) followed by `0x41`, the REX.B prefix of the next
instruction `mov %eax,-0x50(%r11)`:

```
14001ffa2:  movl %r12d, %eax            ; r12d = 0 or 1, third argument (see §2)
14001ffa5:  shll $0x18, %eax            ; r12d << 24
14001ffa8:  addl $0x32534d56, %eax      ; imm = 0x32534D56  -> "VMS2" little-endian
14001ffad:  movl %eax, -0x50(%r11)      ; buf[0..3]        (0x41 = REX.B of this insn)
```

The magic is **4 bytes** and its fourth byte is `'2'` plus the flag argument. Byte 4 of the message
is the width, not a letter: the whole message is 16 bytes (`movl $0x10, %ebx`, `0x140020018`, sent
by a `send()` loop at `0x140020030`–`0x14002005e`). The vendor's own self-test prints the name
`VMS2` (`0x140106008`), which matches.

**The two "carved runtime copies" carry no part of this protocol.** `embedded-runtime.exe` imports
`libusb0.dll` + `ws2_32.dll` for the HTTPS relay (`/v1/relay/poll`,
`application/vnd.g3.relay-chunk-v1`) and `g3_win.bin` is launcher UI text; neither contains
`VMS2`, `9153`, `9131` or any socket video code (`llvm-strings -n 5 … | grep -ic 'VMS2\|9153\|9131'`
= 0 in both).

---

## 1. The socket itself (what precedes the first byte)

Constructor `0x14000f490`–`0x14000fb80`, object size **0x70**, state fields used throughout:

| Field | Meaning | SPECIFIED at |
|---|---|---|
| `+0x00` | `SOCKET` (init `-1`) | `0x14000f4f3`, `0x14000f592` |
| `+0x08` | `WSAStartup` done → call `WSACleanup` on teardown | `0x14000f574` |
| `+0x09` | **PiP mode** = `!arg10` | `0x14000f533`–`0x14000f53c` |
| `+0x0a` | **ready** (set by the ready reply) | `0x1400200cc`, read `0x140013097` |
| `+0x0b` | `shutdown()` already issued | `0x1400130aa` |
| `+0x10` | stop-event `HANDLE` | `0x14000f53f`, read `0x14001ff9e` |
| `+0x30` | last successful activity, `now()` in **ns** | `0x140020278`, `0x140028f2b` |

`now()` is `0x1400206d0`–`0x1400207a8`: `QueryPerformanceCounter × 1e9 / QueryPerformanceFrequency`
with 10 MHz / 24 MHz fast paths — **nanoseconds** (`0x140020743`, `0x14002075e`).

Socket setup, in order (all `setsockopt`/`socket` at the IAT slots in §10):

| Call | Value | SPECIFIED at |
|---|---|---|
| `WSAStartup(0x202, &wsa)` | 2.2 | `0x14000f55d` |
| `socket(AF_INET=2, SOCK_STREAM=1, IPPROTO_TCP=6)` | — | `0x14000f578`–`0x14000f58c` |
| `setsockopt(SOL_SOCKET, SO_SNDTIMEO, 2000 ms)` | `0x7D0` | `0x14000f827`, `0x14000f84a` |
| `setsockopt(SOL_SOCKET, SO_RCVTIMEO, 2000 ms)` | `0x7D0` | `0x14000f850`, `0x14000f86b` |
| `setsockopt(IPPROTO_TCP, TCP_NODELAY, 1)` | 1 | `0x14000f871`, `0x14000f89c` |
| `setsockopt(SOL_SOCKET, SO_SNDBUF, 131072)` | `0x20000` | `0x14000f879`, `0x14000f8bd` |
| *(USB path only)* `setsockopt(IPPROTO_IP, IP_UNICAST_IF=31, htonl(ifindex))` | ifindex | `0x14000f65d`–`0x14000f668` |
| *(USB path only)* `bind(s, 192.168.60.1:0)` | `0xC0A83C01` | `0x14000f684`, `0x14000f6a1` |
| `htons(port)` → `sin_port`, `inet_pton("…")` → `sin_addr` | — | `0x14000f8d9`, `0x14000f8f6` |
| `ioctlsocket(FIONBIO=0x8004667E, 1)` → **non-blocking** | 1 | `0x14000f909`–`0x14000f916` |
| `connect(s, &sa, 16)` | — | `0x14000f93c`–`0x14000f949` |
| on `WSAEWOULDBLOCK` (`0x2733`): wait **3000 ms** (`0xBB8`) for writability, then `getsockopt(SO_ERROR)` | — | `0x14000f959`–`0x14000f9b6` |
| `ioctlsocket(FIONBIO, 0)` → **blocking** | 0 | `0x14000f9c2`–`0x14000f9d4` |

The wait helper is `0x140028a70`–`0x140028c2e`: it polls `select()` with a **100 ms** timeval
(`0x186A0` µs, `0x140028b0e`) and re-checks the stop event each round (`0x140028aad`), so every
"timeout" here is a 100 ms poll loop, not a blocking call.

---

## 2. Message 1 — HELLO (client → goggles, 16 bytes)

Builder `0x14001ff70`–`0x1400201bd`. Buffer base is `rsp+0xA8`; `[this+9]` at `0x14001ffc5` picks
the variant.

### 2a. `VMS2` variant — `[this+9] != 0` (the PC Sim / main stream)

| Off | Len | Field | Value / source | SPECIFIED at |
|---|---|---|---|---|
| 0x00 | 4 | magic | `"VMS2"` = `0x32534D56` **or** `"VMS3"` when `(flag<<24)` is added | `0x14001ffa2`–`0x14001ffad` |
| 0x03 | (1) | *magic 4th byte* | `'2' + (arg3 & 1)`: `'2'`=0x32 normal, `'3'`=0x33 for the source-HUD/diagnostics path | `0x14001ff97`, `0x14001ffa8` |
| 0x04 | 4 | **width** | `1920` (`0x780`) — an immediate, not configurable | `0x14001ffb1` |
| 0x08 | 4 | **height** | `1080` (`0x438`) — an immediate | `0x14001ffb9` |
| 0x0C | 4 | **fps** | `arg2` (`%edx`), the frame rate; `> 60` is rejected | `0x14001ffc1`, check `0x140024e97` |

### 2b. `VPP1` variant — `[this+9] == 0` (Camera PiP)

| Off | Len | Field | Value | SPECIFIED at |
|---|---|---|---|---|
| 0x00 | 4 | magic | `"VPP1"` = `0x31505056` — **no** flag byte added | `0x14001ffcb` |
| 0x04 | 4 | **width** | `320` (`0x140`) | `0x14001ffd3` |
| 0x08 | 4 | **height** | `180` (`0xB4`) | `0x14001ffdb` |
| 0x0C | 4 | **fps** | `arg2`, written byte-wise LSB-first (`-0x44…-0x41`) = same LE u32 | `0x14001ffe3`–`0x14001fffc` |

All integers are **little-endian** by construction (immediates stored with `movl`; the byte-wise
PiP stores are in ascending address order from the LSB). No `htonl`/`ntohl` is applied to any
field — those two imports exist only for `sin_addr`/`ifindex` (`0x14000f689`, `0x14000f454…`).

**Fields the hello does *not* carry:** bitrate, pixel format, stream id, codec, resolution index.
The message is exactly 16 bytes with exactly four fields; the stream identity is carried entirely by
*which* magic and *which* port (§5). Bitrate only ever exists as a local encoder setting.

### 2c. Which flag produces `VMS3`

`arg3` is argv-derived in the stream worker (`0x140023390`–`0x140027aaa`):

```
140023ca6: leaq 0x1401061c8 "…--selected-source-hud"   ; len 0x15
140023cdc: leaq 0x140106190 "…--network-source-hud"    ; len 0x14
```

Either match sets `0x50(%rsp)` (`0x140023cf2`), which is passed both to the constructor
(`0x140023fdb`) and to the explicit hello call (`0x140024e76`). `arg10` = `0x51(%rsp)` =
`--selected-pip` / `--network-pip` (`0x140023c63`, `0x140023bf9`, stored `0x140023c7b`).

The same flag also selects the failure text: a short read during hello throws
*"receiver closed before acknowledging the **diagnostics protocol**"* (`0x140105d40` at
`0x14002013e`) when the flag is set, and *"goggles decoder did not become ready"* (`0x140105d80` at
`0x140020161`) otherwise. INFERRED: `"VMS3"` labels a diagnostics/secondary-channel handshake that
is off in normal streaming.

---

## 3. Message 2 — READY reply (goggles → client, 1 byte)

Read by the same function, after the hello is fully written:

| Step | Instruction | SPECIFIED at |
|---|---|---|
| deadline = `GetTickCount64() + 6000` (`0x1770`) | `leaq 0x1770(%rax), %r9` | `0x140020060`–`0x140020066` |
| wait for readable (100 ms polls of `select`, stop-event aware) | `callq 0x140028a70` | `0x140020075` |
| **exactly one byte** | `movl $0x1, %r8d; recv(s, &b, 1, 0)` | `0x14002007f`–`0x140020090` |
| must be `0x52` `'R'` | `cmpb $0x52, 0x20(%rsp)` | `0x1400200a9` |
| `[this+0x0a] = 1` (ready), `[this+0x30] = now()` | `movb $1`, `movq %rcx, 0x30(%r14)` | `0x1400200cc`–`0x1400200de` |

**No other field is read back.** `recv` is imported and called at exactly one site in the whole
binary (`0x140020090`), with length 1. After a good `'R'` the socket is a pure outbound channel.
Failure branches: `!= 'R'` → `0x140105d80`; `recv != 1` → `0x140105d40` (flag set) or `0x140105d80`;
hello write failure → `0x140105c00` *"goggles TCP connection lost; reconnecting"* (`0x14002011b`).

The vendor's own loopback self-test proves the shape: ctor at `0x1400234ea` (`127.0.0.1`, fps 60,
hello flag 0), then keepalives every 50 ms for a **2.3 s** window (`0x89173700` ns, `0x1400234fd`;
`Sleep(0x32)` at `0x140023521`), then prints `VMS2 ready reply and idle keepalive passed`
(`0x14002353c`). Only a `'R'` reply and ≥1 keepalive can satisfy it.

---

## 4. Message 3 — KEEPALIVE (client → goggles, 4 bytes, 1 s)

Function `0x1400201c0`–`0x1400201f3` (33 bytes), plus its portal from the send loops.

| Field | Value | SPECIFIED at |
|---|---|---|
| guard: socket `!= SOCKET_ERROR` | — | `0x1400201c6` |
| guard: **≥ 1 s since last write** | `cmpq $0x3b9aca00, %rcx` (1 000 000 000 ns) | `0x1400201e4` (skip if `<`, resend if `==`) |
| length | `movl $0x4, %ebx` | `0x1400201f8` |
| content | `movl $0x0, 0x60(%rsp)` → **four zero bytes** | `0x14002021a` |
| `send(s, buf, 4, 0)` in a loop | — | `0x140020230`–`0x140020255` |
| `[this+0x30] = now()` | `movq %rcx, 0x30(%rsi)` | `0x140020278` |

So the keepalive is an **empty frame**: the same 4-byte length field as a video frame, with the
value `0x00000000` and no payload. Called from the frame loops at `0x14002658c` and `0x1400268c0`
and from the self-test at `0x14002351c`; with no traffic the cadence is one zero word per second.
INFERRED (from the self-test's 50 ms ticking) that it fires at the first opportunity at/after the
1 s mark, so the on-wire spacing is 1000 ms + up to one frame interval.

---

## 5. Message 4 — FRAME (client → goggles, `4 + N` bytes)

Sender `0x140028d26`–`0x140028f8b`. Gate `0x140023220` (fires at most once per configured fps).

| Off | Len | Field | SPECIFIED at |
|---|---|---|---|
| 0x00 | 4 | **payload length** `N`, LE u32, *not* byte-swapped (`N = end − begin` stored straight from `%eax`) | `0x140028e36` (`subq`), `0x140028e71` (`movl %eax, 0x7f(%rbp)`) |
| 0x04 | N | **H.264 Annex B access unit, verbatim** | `0x140028e49`, `0x140028e77` (`buf[1] = {N, payload}`) |

Framing is a **4-byte length prefix with no Annex B added** — it is *both*: the stream is
length-delimited at the transport layer and Annex-B-coded inside the payload.

* One `WSASend` with **two** `WSABUF`s: `{len=4, buf=&hdr}` then `{len=N, buf=payload}`
  (`movl $0x4,%esi` `0x140028e58`; `movl $0x2,%r8d` `0x140028e6b`; `WSASend` `0x140028e83`).
  `lpOverlapped`/`dwFlags` are 0 → synchronous.
* Partial write: `n = *lpNumberOfBytesSent; if (n > 4) consumed = n - 4;` then the remainder of the
  payload is completed with the plain send loop (`0x140028ef3`–`0x140028f1a` → `0x1400230f0`).
  The `- 4` proves the header precedes the payload in the same byte stream.
* `N == 0` or `N > 0x7FFFFFFF` → throws *"invalid frame length"* (`0x140105dc0` at `0x140028fd1`;
  compare `cmpq $0x7fffffff` at `0x140028e39`). So `N` is a 31-bit byte count.
* Send failure `!= 0` or 0 bytes written → throws *"goggles TCP connection lost; reconnecting"*
  (`0x140105c00` at `0x140028f8f` / `0x140028ff2`).
* On success `[this+0x30] = now()` (`0x140028f2b`) — this is what gates the keepalive in §4, so a
  keepalive is only emitted when the stream has been idle for a second.

The payload is passed through untouched (no copy, no scan in the sender). Annex B is *required of the
encoder*, SPECIFIED in the Intel wrapper: bytes `00 00 01` are located (`0x1400c0866`–`0x1400c0875`,
also matching the 4-byte form by starting the scan one byte in) and the NAL type (`& 0x1f`) must
include **5** (IDR), **7** (SPS) and **8** (PPS) (`0x1400c0877`–`0x1400c08ba`), else
*"Intel encoder first sample is missing Annex B SPS, PPS or IDR"* (`0x140117b60`, thrown
`0x1400c096f`). Nothing rewrites the payload, so the wire carries the encoder's Annex B blob as-is.

---

## 6. Port selection — 9153 vs 9131

Defaults are written by the settings constructor (`0x14002ddb1`, `0x14002ddbb`):

```
14002ddb1: movl $0x23c1, 0x6c0(%rdi)   ; 9153 = PC Sim
14002ddbb: movl $0x23ab, 0x6c4(%rdi)   ; 9131 = Camera PiP
```

They are then persisted/overridden per user through `RegQueryValueExW` (value names the single
characters `"S"` and `"P"`, `0x1401095c8` / `0x1401095d8`) into two globals, validated to 1…65535:

| Global | Meaning | Written at |
|---|---|---|
| `0x14014da50` | **Sim port**, default `0x23C1` | `0x1400482d7`–`0x140048307` (`0x140048378`) |
| `0x14014da54` | **PiP port**, default `0x23AB` | `0x140048396`–`0x140048423` |

Selection at connect time (`0x14004633f`):

```
14004633f: movl 0x14014da50, %r15d          ; sim port
140046346: cmpl $0x2, 0x14014d660           ; input-mode global == 2 (Camera PiP)
14004634d: cmovel 0x14014da54, %r15d        ;  -> pip port
```

and identically in the status/address formatter (`0x14003d487`, `0x14004038c`: `cmpl $0x1,
0x14014d664` → `cmove` sim port). The integer is rendered to text and handed to the constructor as
a string (ctor `0x14000f8cf` → `stoi`-like `0x1400d1090` → `htons`), and the UI text is
`"192.168.60.2:"` + port (`0x140109670`, expanded at `0x14003d4dc`). PiP mode and PiP port are the
same `--*-pip` flag, so **9153 ↔ `VMS2` ↔ PC Sim** and **9131 ↔ `VPP1` ↔ Camera PiP** — the two
channels are one code path differing in magic, dimensions and port only.

---

## 7. Disconnect, teardown, retry

* The stream object's destructor `0x140013070`–`0x1400130e8` runs the whole teardown:
  1. if the stop event exists and is *not* signalled (`WaitForSingleObject(ev,0)` at `0x140013088`),
     and `[+9]`(PiP) `== 0`, `[+0x0a]`(ready) `== 0`, `[+0x0b]`(already sent) `== 0`
     (`0x140013092`–`0x14001309f`), set `[+0x0b]=1` and **`shutdown(s, SD_SEND=1)`** (`0x1400130b3`);
  2. `closesocket(s)` if `s != -1` (`0x1400130ca`);
  3. `WSACleanup()` if `WSAStartup` had run (`0x1400130db`).
  So a PiP stream, or a stream that never got its `'R'`, is torn down **without** a graceful
  half-close — a `RST`/`FIN` observation on 9131 is expected.
* Any `send`/`WSASend`/`recv` error throws `"goggles TCP connection lost; reconnecting"`
  (`0x140105c00`, sites `0x14002011b`, `0x140020282`, `0x14002315c`, `0x140028f8f`, `0x140028ff2`);
  the missing/short `'R'` throws `"timed out waiting for goggles ready reply"` (`0x140105b98`,
  `0x140028b9e`) or `"goggles decoder did not become ready"` (`0x140105d80`).
* **There is no internal retry loop and no backoff constant.** The worker
  `0x140023390`–`0x140027aaa` is entered once per attempt (`callq 0x140023390` from `0x140050f35`)
  and contains no backward branch into its connect block; a scan of every jump inside it finds no
  target between `0x140023f00` and `0x140024150` other than forward ones. Reconnect is the caller's
  UI state machine re-invoking the worker (the UI text is *"Network-only mode. Select the input on
  the goggles. Stop here to end retries."*, `0x14010b370`). Every bound on one attempt is a
  constant already listed: **2000 ms** SO_SNDTIMEO/SO_RCVTIMEO, **3000 ms** connect deadline,
  **6000 ms** ready deadline, **100 ms** `select` granularity, 1 s keepalive. The only 5000 ms
  (`0x1388`) wait in the process is a shutdown join in the UI loop (`0x1400515b4`), not a backoff.

---

## 8. SPECIFIED vs INFERRED

| # | Claim | Grade | Proof / what is missing |
|---|---|---|---|
| 1 | Magic is **4 bytes** `"VMS2"`; `"VMS2A"` is a `llvm-strings` false positive | SPECIFIED | `0x14001ffa8` imm `0x32534D56`; `0x41` is a REX prefix; 16-byte message |
| 2 | Hello = 16 bytes: `magic`, `width`, `height`, `fps` | SPECIFIED | `0x140020018` len 16; stores at `0x14001ffad`,`ffb1`,`ffb9`,`ffc1` |
| 3 | `VMS2` carries 1920×1080; `VPP1` carries 320×180 | SPECIFIED | `0x780`/`0x438` @ `0x14001ffb1`,`ffb9`; `0x140`/`0xB4` @ `0x14001ffd3`,`ffdb` |
| 4 | Field order is width@4, height@8, fps@12 | SPECIFIED | store order + send base `rsp+0xA8` |
| 5 | All fields little-endian | SPECIFIED (code) | no `htonl` on any field; `htonl` only for `sin_addr`/`ifindex` |
| 6 | 4th magic byte = `'2' + flag` (`VMS3` variant exists) | SPECIFIED arithmetic, INFERRED meaning ("diagnostics protocol" reading) | `0x14001ffa2`–`ffad`; flag origin `0x140023cdc` |
| 7 | Ready reply = exactly 1 byte `0x52` `'R'`, no payload | SPECIFIED | `recv(…,1,…)` `0x140020090`, `cmpb $0x52` `0x1400200a9` |
| 8 | Ready deadline 6000 ms; success sets ready + timestamp | SPECIFIED | `0x140020066`, `0x1400200cc` |
| 9 | Keepalive = 4 zero bytes, ≥1 s apart, gated on last write | SPECIFIED | `0x1400201e4`, `0x1400201f8`, `0x14002021a` |
| 10 | Frames = LE u32 length then payload, no extra header/flags | SPECIFIED | 2-`WSABUF` `WSASend` `0x140028e58`–`0x140028e83`; `n-4` accounting `0x140028efb` |
| 11 | Length counts payload only (excludes the 4 prefix bytes) | SPECIFIED | `subq $0x4,%r15` then `end-begin-consumed` |
| 12 | Length endianness on the wire | **INFERRED** | no `htonl`; value stored raw. Confirm byte order in §9 (offset 0–3) |
| 13 | Payload is Annex B and untouched by the sender | SPECIFIED | pass-through; encoder gate `0x1400c0866`–`0x1400c08ba` |
| 14 | Ports 9153 (Sim, `0x23C1`) / 9131 (PiP, `0x23AB`), user-overridable | SPECIFIED | `0x14002ddb1`,`ddbb`; loader `0x140048378`,`0x140048423`; select `0x14004633f` |
| 15 | Sender binds source 192.168.60.1 in USB mode | SPECIFIED | `0x14000f684` `0xC0A83C01`, `0x14000f6a1` `bind` |
| 16 | Socket tuning: timeouts 2 s, `SO_SNDBUF` 128 KiB, `TCP_NODELAY`, non-blocking connect | SPECIFIED | §1 table |
| 17 | Teardown: `shutdown(SD_SEND)` (except PiP / not-ready), `closesocket`, `WSACleanup` | SPECIFIED | `0x140013092`–`0x1400130db` |
| 18 | No reconnect backoff; retries are caller re-invocations | SPECIFIED (absence) | no back-branch in worker; no `Sleep` in the attempt path |
| 19 | Goggles never send anything after `'R'` on this socket | SPECIFIED (code) | single `recv` site, length 1 |
| 20 | Exact wire cadence of keepalives vs frame gaps | **INFERRED** | `==` comparison at `0x1400201eb` fires on first call at/after 1 s |
| 21 | Same protocol in the older build | SPECIFIED | stale `0x14001ed62`–`0x14001edbc`, `0x1770`@`0x14001ee26`, `0x3b9aca00`@`0x14001efa4`, `2000`/`0x1005`/`0x1006`/`0x8004667E`/`0xBB8` present |

---

## 9. The one capture that settles rows 12, 20 — and where to look

**Capture:** on the host while `StreamSender.exe` streams PC Sim, on the goggles USB-network adapter —
Wireshark/USBPcap filter `tcp port 9153` (repeat on 9131 for the PiP map), capturing the handshake
plus ~5 s of video. Device side is equivalent if `tcpreadout` exists:
`adb shell tcpreadout -i usb0 -w /data/local/tmp/v.pcap port 9153`.

Then inspect only these offsets, by direction:

| Where | Bytes to check | Settles |
|---|---|---|
| client→server, **first payload segment after `SYN/ACK`**, **offset 0–3** | expect `56 4D 53 32` = `VMS2` (or `56 4D 53 33` = `VMS3` if the run used `--network-source-hud`) | §8 rows 1, 6 — kills the `VMS2A` reading |
| same segment, **offset 4–7** | expect `80 07 00 00` = 1920 LE (`40 01 00 00` = 320 on 9131) | §8 rows 3, 4, 5 |
| same segment, **offset 8–11** | expect `38 04 00 00` = 1080 LE (`B4 00 00 00` = 180 on 9131) | §8 rows 3, 4 |
| same segment, **offset 12–15** | expect `1E 00 00 00` for a 30 fps session (`3C 00 00 00` = 60) | §8 row 4 |
| same segment, **total length** | must be exactly **16** bytes | §8 row 2 |
| server→client, **first byte after the hello** | exactly one byte `0x52`; the next server→client byte must not exist | §8 rows 7, 19 |
| client→server, **first 4 bytes of the first frame segment** | `L` such that `L == segment_len − 4` (and `L` is a plausible frame size, not a byte-swapped value ≥ 16 MiB) | §8 **row 12** (endianness), row 11 |
| client→server, **byte 4 of that same segment** | expect `00 00 00 01` or `00 00 01` (Annex B start code) | §8 row 13 |
| any **idle → first byte after ~1 s** | a 4-byte segment of `00 00 00 00`; measure the gap between two of them | §8 rows 9, **20** |
| server→client at disconnect from a PiP run | `RST` rather than `FIN` from the client | §8 row 17 |

If the 4-byte prefix arrives as `00 00 07 80` for a 1920-byte frame, row 12 flips to big-endian and
the length field must be read with `ntohl`-style semantics; nothing else in this document changes.

---

## 10. Reproduction



`ws2_32` is imported **by ordinal**; resolved against this host's `ws2_32.dll`, the IAT slots used
here are: `0x140103450` setsockopt (21), `0x140103458` socket (23), `0x140103460` send (19),
`0x140103468` select (18), `0x140103470` recv (16), `0x140103478` inet_ntop, `0x140103480` ntohl (14),
`0x140103488` htonl (8), `0x140103490` getsockopt (7), `0x140103498` inet_pton, `0x1401034A0` WSASend,
`0x1401034A8` WSARecv, `0x1401034B0` WSAGetOverlappedResult, `0x1401034B8` WSAGetLastError (111),
`0x1401034C0` WSACleanup (116), `0x1401034C8` WSAStartup (115), `0x1401034D0` htons (9),
`0x1401034D8` `__WSAFDIsSet` (151), `0x1401034E0` bind (2), `0x1401034E8` closesocket (3),
`0x1401034F0` connect (4), `0x1401034F8` ioctlsocket (10), `0x140103500` shutdown (22).
Other slots cited above: `0x1401039D0` WaitForSingleObject, `0x1401039D8` SetEvent,
`0x140103A28` Sleep, `0x140103A78` GetTickCount64, `0x140103900` QueryPerformanceCounter,
`0x140103908` QueryPerformanceFrequency, `0x140103928` RegQueryValueExW.

---

## 11. Corrections and open items against the earlier docs

* `USB-NET.md` §7 row 5 and §8: the hello is **not** "5-byte magic + unknown"; it is the 16-byte
  record in §2, and the `A` is an instruction byte. Nothing about the payload framing is unknown any
  more; only the length field's byte order (§8 row 12) is INFERRED.
* `USB-NET.md` §1 row 7 stays correct but should be refined: the sender does not *encode* Annex B,
  it *validates* it (NAL 5/7/8 present) and forwards the encoder's bytes unmodified.
* Still open, not answerable from this binary: what the goggles' own encoder sends back (they never
  write on this socket — §3), and whether the receiver tolerates a `>= 60 fps` you cannot request
  through the UI (`cmpl $0x3c` gate, `0x140024e97`).

---

## 12. Third-party cross-check — `goggles3-community/dji-goggles3-display-unit-master`

Sources: `NETWORK_ATTACK_SURFACE.md` and `LIVEVIEW_CAPTURE.md`, measured on a rooted retail
**v01.00.1300 / build 29020** unit with an O4-series air unit linked. Grade of everything in the
"third-party report" column: **REPORTED-BY-SOURCE** — it is their measurement on their unit, not
ours, and we have not reproduced it. Our column is the instruction reference in §1–§7.

| Field | StreamSender (ours, instruction reference) | Third-party report | Agree / differ |
|---|---|---|---|
| Server address | goggles `192.168.60.2` (§6; `0x140109670`) | `192.168.60.2` (`rndis0`, `192.168.60.2/24`) | **agree** |
| Host address | `192.168.60.1/24`, bound as the socket source in USB mode (`0x14000f684`) | host adapter set to the goggles' subnet via WMI `MSFT_NetAdapter`; the address itself is not stated | **agree in substance**, theirs less specific |
| Transport | **TCP**, goggles listen, PC connects (§1) | **UDP** to 9003 for the CosmoViewer helper; TCP only for 1415 / 8902 | **differ** |
| Video port | **9153** (PC Sim) / **9131** (Camera PiP), registry-overridable (§6) | **9003 UDP** media transport (`dji_sw_uav`); **no 9153 and no 9131 in their `ss -lnutp` inventory** | **differ** — see the note below |
| Listener actually observed | not observed by us at all; 9153/9131 is a *connect target* SPECIFIED from the sender side | their inventory: TCP 1415 `irisdbgd`, TCP 8902 `dji_sdrs_agent`, UDP 9003 `dji_sw_uav`, UDP 7400/7412–7417 DDS — nothing else | **differ**; ours stays UNOBSERVED |
| Who sends video | **PC → goggles** (StreamSender is the sender; one `recv` site, 1 byte) | **goggles → PC** (CosmoViewer is a receiver) | **differ** (opposite directions — not the same channel) |
| Handshake | 16-byte hello, then **one byte `'R'`** within 6000 ms (§2, §3) | fixed-length probe at startup, then a periodic **34-byte ack** echoing reply fields | **differ** |
| Magic / version tag | 4-byte ASCII `"VMS2"` (or `"VMS3"`); `"VPP1"` for PiP | none stated — the 9003 header starts with a `u16` length | **differ** |
| Length field | **`u32`** payload length, alone in the header (§5) | **`u16`** length in the same word as a `0x8000` magic, must equal the datagram length | **differ** |
| Session id | none | `u16` at **+2** (§4 of their note) | **differ** |
| Checksum | none | XOR of bytes 0–6 at **+7** | **differ** |
| Payload offset | **+4** | **+0x14** (20-byte header; type at +6, 1 = telemetry, 2 = video) | **differ** |
| Payload codec / framing | H.264 **Annex B**, bytes untouched by the sender (§5) | raw **H.264 Annex-B**; helper scans `00 00 00 01` | **agree** |
| Keepalive | 4 zero bytes, ≤1/s, only after a 1 s idle (§4) | periodic 34-byte ack echoing the reply | **differ** |
| Gate before video flows | the selected input must be open on the goggles ("Open the selected input on the goggles") | video never arrives until `dji_media_server`'s video work mode is selected; their capture showed control + telemetry only | **agree in shape**, different mechanism |
| Decoded picture geometry | sender's PiP stream is 320x180 (encoder-side) | display plane 4 = **1440x1080 NV12** (1152 rows incl. padding), plane 5 = 1920x1080 ARGB | not comparable — different stages |

**On the port disagreement, precisely:** their sweep lists no TCP video listener. That does not
refute 9153/9131 — our evidence is the vendor's own documentation (`Quick start.txt:30-31`) plus a
sender that does `connect()` to those ports and has a dedicated error for "port refused the
connection". It does mean **nobody has yet seen a listener on 9153 or 9131**, and the simplest
reading is that the Direct Live-View receiver is a *plugin* that was not installed/enabled on their
unit (their `ss` sweep was in default state), so its socket did not exist. Proposed reason:
INFERRED. First observation that settles it: their §1 inventory re-run with the Live-View plugin
active — `adb shell 'ss -lnutp | grep -E "9153|9131"'` (hex `:23C1` / `:23AB` in `/proc/net/tcp`).

**What this buys us:** nothing about our own wire format, but two leads worth grading separately —
(a) their `9003` header is a *third* framing in the same product line, so "one DJI media framing"
is not a safe assumption; (b) their display-plane inventory (§13) touches our own PIP blocker.

---

## 13. Is the real flight frame readable while our overlay hook is injecting?

One worker needs this answered from the two sources, so here it is unhedged, with the premise
corrected first.

**The premise needs inverting.** StreamSender **does not receive frames from the goggles** — §3 proves the
only `recv` on the socket is a 1-byte `'R'`, and after that the socket is outbound only. So the
vendor sender is *not* evidence that a frame exists anywhere on the goggles after our hook. The
goggles→PC direction (Live View, `dji_sw_uav` UDP 9003 per the third party) is a different path and a
different program, and no reference we hold implements it.

**What the sources do establish, in two places:**

1. **At the hook, before the suppression.** `PIP-COMPOSITE-PATH` §1.2/§1.4: `g_inject_active` is read
   at `0xe00` and `0xe04` branches to `e24: mov w0, #0x0 / e28: ret`. The hook **returns without
   calling the vendor's `push_frame`** — but it is still *called* by the vendor with the real frame in
   `x0/w1/x2` on every push. So the real frame is present and handed to us at the moment of the call;
   suppression only skips the forward. Whether `x0` is a pixel pointer is still UNKNOWN and is exactly
   what `PIP-COMPOSITE-PATH` §5's pass-through probe tests. That is a *read at the hook* route, not an
   *after the hook* route.
2. **On the display side, via a hardware plane the hook never sees.** `LIVEVIEW_CAPTURE.md` §1,
   REPORTED-BY-SOURCE: `/proc/display/plane` reports `VOP 0: plane 4 - video: 1440x1080 yuv420sp-8`
   (the decoded live picture) alongside `plane 5 - gfx0: 1920x1080 argb8888` (UI), and
   `/proc/display/testcmd` `readoutframe` readouts either plane non-disruptively while the live view runs.
   This is the "somewhere after the hook" the question asks for: the flight picture is scanned out
   from a **video plane** whose geometry (1440×1080 NV12) and format differ from the 1920×1080 ARGB
   surface our mod writes — i.e. it is composed by the VOP from at least two planes, and the decoded
   frame is a driver-level object, not the app's `push_frame` argument. It also **closes
   `PIP-COMPOSITE-PATH` §6 OPEN row 5** ("whether a second composited surface exists at all"): per
   that source, one does, it is plane 4, and there is a supported way to read it.

**The honest limit.** Their plane readout was taken with **no mod installed**. Nothing in either source
shows plane 4's content while `g_inject_active` is set, so it is not yet SPECIFIED readable *during*
injection. Two outcomes are possible and the 1440×1080-vs-1920×1080 mismatch only makes the first
more likely (INFERRED): plane 4 is fed independently of the ARGB push (readable during injection —
route (b) of `PIP-COMPOSITE-PATH` §2.2 becomes real), or the suppressed push is also plane 4's only
producer (it shows the mod's bitmap or the last real frame).

**One test decides it**, run with the mod actively injecting:

```sh
adb shell 'mkdir -p /mnt/cap'
adb shell 'echo readoutframe,vop=0,plane=4,num=3,path=/mnt/cap/seq.bin > /proc/display/testcmd'
adb shell 'dmesg | tail -3'       # expect "readout 3 frames"
adb pull /mnt/cap/seq.bin && \
  ffmpeg -f rawvideo -pix_fmt nv12 -s 1440x1152 -i seq.bin -frames:v 1 plane4.png
```

`path=` must be a **file** (a directory yields `create readout file … failed`, `readout 0 frames`); the
buffer is **NV12 1440×1152 = 2,488,320 B** (1080 visible rows, 72 padding), BT.601 for RGB. Flight
view in `plane4.png` ⇒ the real frame is readable under injection and does not depend on the hook.
The mod's own bitmap or a frozen frame ⇒ plane 4 shares the suppressed producer, and the only read
point left is the hook's `x0` (`PIP-COMPOSITE-PATH` §5).
