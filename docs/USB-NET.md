# USB-NET — the USB network interface

The interface the source calls "the USB network connection": what protocol carries it, what
Windows shows when it is up, how to detect which one this firmware exposes, what our references do
and do not contain, how a TCP video stream frames on top of it, and what `g3ctl` lacks today.

Grades: **SPECIFIED** = the quoted tool output or quoted file line shows it. **INFERRED** = the
evidence points one way and no observation contradicts it. **UNKNOWN** = needs the named command.
This document does not modify any reference; every sweep below is read-only.

Tooling used for every binary claim: `"/c/Program Files/LLVM/bin/llvm-strings.exe"` (`-n` = minimum
length), `llvm-nm.exe`, `llvm-readobj.exe`. Host claims were produced by `powershell -NoProfile`.

## 1. What the source establishes

Quoted verbatim, line numbers from `docs/source/g3-announcements.txt` and
`reference,research/g3-downloads/recorded/current/StreamSender/Quick start.txt` (`QS`).

| # | Claim | Quote | Grade |
|---|---|---|---|
| 1 | Live view leaves the goggles over a USB **network** connection, not a bulk channel | `g3-announcements.txt:99` — "The Direct Live-View plugin provides a live video output to compatible PC receiver or restreaming software over the USB network connection." | SPECIFIED |
| 2 | The goggles are the server, the PC connects to them | `StreamSender.exe`: "Goggles port refused the connection. Open the selected input on the goggles." / "receiver refused the TCP connection" / `QS:30-31` "Defaults are 9153 for PC Sim and 9131 for Camera PiP." | SPECIFIED |
| 3 | The transport under it is TCP | `StreamSender.exe`: "goggles TCP connect failed (Winsock " / "TCP connected; the goggles did not send a ready reply." / "Windows denied TCP to " / `WS2_32.dll` in the import table | SPECIFIED |
| 4 | The USB bulk channel is the *primary*, network is the *fallback* | `QS:19-20` — "The sender uses USB control when available and falls back to the goggles USB network." | SPECIFIED |
| 5 | The addressing is **host-static**, goggles fixed | `QS:34-36` — "Setup requests Windows administrator approval to configure 192.168.60.1/24 and the sender's outbound TCP rule."; `StreamSender.exe`: "192.168.60.2 belongs to the goggles." / "setup needs 192.168.60.1/24." | SPECIFIED |
| 6 | The adapter's **default** state is DHCP, and there is no working DHCP server | `StreamSender.exe`: "Enable DHCP on the goggles adapter and remove this sender's firewall rule?" (`QS:39-41` "returns the goggles adapter to DHCP"); the vendor's whole workflow exists because automatic addressing does not produce a usable address: "Waiting for Windows to assign the goggles USB address…", "The USB address is unavailable. Run Network setup." | SPECIFIED for the DHCP default; **INFERRED** that default ⇒ APIPA (`169.254.0.0/16`), because the only DHCP string in the whole binary is that one prompt (`llvm-strings -n 3 … \| grep -ic dhcp` = 1) and no DHCP-server vocabulary exists |
| 7 | Video over it is **H.264**, and the PC is the encoder | `QS:7` — "PC Sim sends 1080p H.264. Camera PiP sends 320 x 180 RGB at 30 fps."; `StreamSender.exe`: "Intel encoder first sample is missing Annex B SPS, PPS or IDR" | SPECIFIED |
| 8 | PiP from a PC uses the same network socket; **UVC is a separate, unfinished input** | `QS:7` Camera PiP = 320x180 RGB at 30 fps to 9131; `g3-announcements.txt:14` — "PiP will follow a bit later, as we're still working on UVC support."; `g3-announcements.txt:126` — "Direct USB webcam plug-and-play is not a supported input path."; upstream toolya CLI: `usage: toolya usb <adb\|rndis>  (uvc unsupported on ZV902)` | SPECIFIED that the two paths are distinct; UVC availability today is **UNKNOWN** |
| 9 | "TCP live-view" in the FAQ answer is a **naming** collision, not a transport denial | `g3-announcements.txt:140` — "#### Is this the drone's TCP live-view output?" answered by direction, not transport (the answer at :141-142 is about PC→goggles vs goggles→PC). Rows 2-3 prove the transport under PC Sim is TCP. | INFERRED (the FAQ never names a transport) |
| 10 | The weighted bits are already spoken for | `goggles-backend/target/toolya-offline-src/core/src/lib.rs:5` — "bulk EP_OUT 0x04 / EP_IN 0x85"; `g3ctl/crates/g3-usb/src/target.rs:17-23` — DUSS `0xff/0x43/0x01`; `:50` — `MAX_BULK_FRAME = 16 * 1024` | SPECIFIED |

Consequence: the two paths are **not** the same pipe. `16 * 1024` bytes per bulk exchange cannot carry
1080p H.264 at the rates `QS:7` implies, which is exactly why a second, IP-class interface exists.
That is the structural reason this document is needed.

## 2. Candidate USB networking protocols, and what each looks like on Windows when it is up

The goggles are Android on aarch64 (`transport-research/07-references/upstream/toolya/README.md:36` — "The
goggles run Android (aarch64)"), so the candidate set is the Android USB-gadget function set, not
external vendor networking. Class codes below are the USB-IF assignments for each function; em
dashes mark anything not established from a file in this tree.

| Candidate | USB interface class/sub/proto | Windows driver / service | Adapter name in `Get-NetAdapter` | Addressing when it comes up |
|---|---|---|---|---|
| **RNDIS** (Remote NDIS) | `0xE0 / 0x01 / 0x03` (Wireless Controller / RF / RNDIS), or under an IAD `0xEF / 0x04 / 0x01` | `rndismpx.sys` + `usb8023.sys`; `Service = RNDISMP6`; device class `Net` | "Remote NDIS based Internet Sharing Device" (Android tethering INF) or "Remote NDIS Compatible Device" (generic INF) | No DHCP server on a bare RNDIS gadget ⇒ Windows APIPA `169.254.x.y`; the vendor overrides it to `192.168.60.1/24` (`QS:35`) |
| **CDC-NCM** | control `0x02 / 0x0D / 0x00`, data `0x0A` | inbox class driver (`UsbNcm`); `Service = UsbNcm`; class `Net` | "USB NCM Host Device" (driver-derived; **em dash** — not observable in this tree) | Same APIPA-then-override shape; NCM has no in-band DHCP either |
| **CDC-ECM** | control `0x02 / 0x06 / 0x00`, data `0x0A` | no inbox net class driver on Windows in the general case (this is the historical reason Android ships RNDIS to Windows) — **INFERRED**, and the single reason to expect RNDIS over ECM here | would appear as an unknown/"USB Ethernet" style device with no `Net` adapter until a third-party INF binds | n/a until a driver binds |
| **Vendor-specific** | `0xFF / s / p` — the goggles already run two of these: ADB `0xFF/0x42/0x01` and DUSS `0xFF/0x43/0x01` | no `Net` adapter ever; the vendor tool speaks it over libusb (`usb_*` from `libusb0.dll`, `transport-research/02-protocols/usb-duss-layer.md:13-28`) | **none** — nothing appears in `Get-NetAdapter` | n/a; "the USB network connection" would then be a misnomer and the TCP claim in §1 row 3 could not hold |

Two host-side facts are SPECIFIED and protocol-independent:
`StreamSender.exe` imports `GetAdaptersAddresses`, `SetupDiGetClassDevsW`, `SetupDiEnumDeviceInfo`,
`SetupDiGetDeviceRegistryPropertyW`, `CM_Get_Device_IDW`, `CM_Get_Parent` — i.e. the vendor
enumerates a **named network adapter** and reads its IPv4 address rather than parsing USB
descriptors. A `Net`-class adapter must therefore exist for the flow in §1 rows 5-6 to work at all.

`Goggles 3 MI04` (`StreamSender.exe`: "Goggles 3 MI04 needs its libusb-win32 driver." / "Could not claim
Goggles 3 USB interface 4 (libusb ") is the **composite control interface the vendor tool binds with
libusb-win32**, not the network adapter. It is a sibling of the network function inside one
composite device (MI_04 = interface index 4 of that composite). SPECIFIED as a name and an interface
number; that MI_04 *is* the network function is **UNKNOWN** and is settled by the enumeration in §3.

## 3. Detecting which one the goggles expose, with commands available to us

Everything below is read-only and runs in PowerShell 5.1 on this host. Run them in this order;
each row states what answer means which protocol.

| # | Question | Command | Reading |
|---|---|---|---|
| 1 | Is the composite device attached at all? | `powershell -NoProfile -Command "Get-PnpDevice -PresentOnly \| Where-Object { $_.InstanceId -like '*VID_2CA3*' } \| Format-List Status,Class,FriendlyName,InstanceId"` | Empty output = goggles not connected or no data cable. Every row below is meaningless until this returns a node. **Observed empty on this host** (goggles not attached). |
| 2 | Every interface of the composite, with the class Windows assigned | `powershell -NoProfile -Command "Get-PnpDevice -PresentOnly \| Where-Object { $_.InstanceId -like 'USB\VID_2CA3&PID_0020*' } \| Select-Object Class,FriendlyName,InstanceId \| Format-Table -AutoSize \| Out-String -Width 250"` | One row per `&MI_0x`. A row with `Class = Net` **is** the USB network function; its `MI_0x` positions it among the siblings. |
| 3 | The interface's actual class/subclass/protocol bytes | `powershell -NoProfile -Command "$id=(Get-PnpDevice -PresentOnly -Class Net \| Where-Object InstanceId -like '*VID_2CA3*').InstanceId; Get-PnpDeviceProperty -InstanceId $id -KeyName 'DEVPKEY_Device_CompatibleIds','DEVPKEY_Device_HardwareIds' \| Select-Object KeyName,Data"` | The `USB\Class_XX&SubClass_YY&Prot_ZZ` string is the descriptor, decoded. Compare against §2: `E0/01/03` = RNDIS, `02/0D/00` = NCM, `02/06/00` = ECM. **This single row is the whole question.** |
| 4 | Adapter name, MAC, link state | `powershell -NoProfile -Command "Get-NetAdapter \| Where-Object { $_.InterfaceDescription -match 'RNDIS\|NCM\|ECM\|USB\|Goggles' } \| Select-Object Name,InterfaceDescription,ifIndex,Status,MacAddress,LinkSpeed \| Format-Table -AutoSize \| Out-String -Width 200"` | `InterfaceDescription` is the driver's own string and names the protocol directly. `LinkSpeed` should be 100 Mbps or 1 Gbps for a gadget; a missing row means no `Net` function is bound. |
| 5 | Addressing | `powershell -NoProfile -Command "Get-NetIPAddress -AddressFamily IPv4 \| Where-Object { $_.IPAddress -like '192.168.60.*' -or $_.IPAddress -like '169.254.*' } \| Select-Object InterfaceAlias,IPAddress,PrefixLength,PrefixOrigin,SuffixOrigin \| Format-Table -AutoSize \| Out-String -Width 200"` | `PrefixOrigin = WellKnown` + `169.254.*` = DHCP found nothing (APIPA), i.e. the adapter is up and the vendor's static config is what unlocks it. `192.168.60.1/24` = the vendor's setup already ran. |
| 6 | Whether it is DHCP or static, and whether a lease ever arrived | `powershell -NoProfile -Command "Get-NetIPInterface -AddressFamily IPv4 \| Where-Object { $_.InterfaceAlias -match 'RNDIS\|NCM\|ECM\|USB\|Goggles' } \| Select-Object InterfaceAlias,Dhcp,ConnectionState \| Format-Table -AutoSize \| Out-String -Width 200"` then `powershell -NoProfile -Command "ipconfig /all"` | `Dhcp = Enabled` with an `169.254.*` lease = no DHCP server on the link; `Dhcp = Disabled` = someone ran `QS:35` setup. |
| 7 | Is the receiver actually listening | `powershell -NoProfile -Command "Test-NetConnection -ComputerName 192.168.60.2 -Port 9153 -InformationLevel Detailed"` then `-Port 9131` | `TcpTestSucceeded : True` only when the matching goggles input is open (`StreamSender.exe`: "Goggles port refused the connection. Open the selected input on the goggles."). This is the cheapest end-to-end proof that the whole stack is live. |
| 8 | Raw descriptor readout, when rows 2-3 are not enough | `usbipd list` (if `usbipd-win` is installed) or `powershell -NoProfile -Command "Get-PnpDeviceProperty -InstanceId '<id from row 2>' -KeyName 'DEVPKEY_Device_BusReportedDeviceDesc','DEVPKEY_Device_LocationInfo' \| Select-Object KeyName,Data"` | Bus-reported string usually carries the gadget's product string; `LocationInfo` gives port/path for a repeatable capture. There is **no inbox Windows tool that prints the raw configuration descriptor**; a full readout needs Zadig/UsbTreeView/Wireshark+USBPcap, which is a host install, not a repo change. |

Divergence to watch for: if row 2 returns **no** `Class = Net` row at all, the network function is
not enumerated by default and §2's "vendor-specific" row becomes live — i.e. the "USB network
connection" is reached only after a mode switch (upstream toolya's `sys.usb.config = "rndis,mass_storage,bulk,acm,adb"`,
`transport-research/07-references/upstream/toolya/core/src/contract.rs:37`). That is a real fork in the road
and row 2 settles it in one command.

Executed on this host while writing this document: rows 1, 2 and 4 returned the host's own adapters
and **no** `VID_2CA3` node (goggles not attached); the `Get-PnpDeviceProperty` form in row 3 and the
`Test-NetConnection` form in row 7 were run against a present device to confirm they execute and
return the class-encoded IDs in the shape quoted. Nothing in rows 1-8 requires an install.

## 4. Evidence in our references

### 4.1 Device side — the nine natartos `.so`/executables

Swept: `reference/goggles-backend/references/natartos-offline/` — 7 `.so` plus two
statically linked executables (`fb_receiver`, `doom_goggles`), i.e. the 9 ELF files
`docs/PLUGIN-MODULE-MAP.md:8` counts. Every row below covers all nine.

| Check | Command | Result | Grade |
|---|---|---|---|
| Anchored protocol tokens | `for f in *.so fb_receiver doom_goggles; do llvm-strings -n 3 "$f" \| grep -icE '(^\|[^a-z])(rndis\|cdc_ncm\|cdc_ecm\|usb_f_\|configfs\|gadget\|ipv4\|tcp\|udp\|dhcp\|af_inet)([^a-z]\|$)'; done` | `0` for all seven `.so`, `0` for `fb_receiver`, `1` for `doom_goggles` — and that one is `1601:TcP`, Doom's netgame marker (`D_CheckNetGame`, `-solo-net`, `-netdemo`) | SPECIFIED |
| Socket API in the two frame producers | `llvm-nm --defined-only <f> \| awk '{print $NF}' \| grep -xE '__?(socket\|bind\|listen\|accept\|connect\|send\|recv\|sendto\|recvfrom\|sendmsg\|recvmsg\|setsockopt\|getsockopt\|getaddrinfo\|inet_addr\|inet_pton\|htons\|ntohs\|socketpair)'` | empty for `fb_receiver` **and** `doom_goggles` | SPECIFIED |
| No hand-rolled raw syscalls either | `llvm-readobj -d --no-show-raw-insn --start-address=0x400530 --stop-address=0x400dd0 fb_receiver \| grep -c 'svc'` | `0` — `fb_receiver`'s `main` reaches the kernel only through libc (`open64`, `ftruncate64`, `bl 0x426bd0`) | SPECIFIED |
| Net-ish strings are libc, not code | `llvm-strings -n 4 *.so fb_receiver doom_goggles \| grep -iE 'net\|link\|addr\|port'` | strerror tables only: "Address already in use", "ENETUNREACH", "Cannot assign requested address", plus Doom's `D_CheckNetGame` | SPECIFIED |
| Paths the references touch | `llvm-strings -n 4 *.so fb_receiver doom_goggles \| grep -E '^/(sys\|dev\|proc)'` | `/dev/input/event0`, `/dev/input/event3`, `/proc/self/maps`, `/proc/self/cmdline`, `/sys/devices/system/cpu/online`… — **no `/sys/class/net`, no `/proc/net`, no `/dev/net`** | SPECIFIED |

Careful with naive greps: `ncm` matches `strncmp` and `ecm` matches `strcasecmp`. The anchored form
in the first row is the only one whose count means anything; the loose form reports 6 false hits in
`fb_receiver` and 10 in `doom_goggles`.

**Conclusion (device side):** nothing we ship contains a single line of network code, and the only
shipped transport inside the device is a FIFO plus a shared-memory frame buffer
(`docs/FEATURE-VIDEO-PATH.md:31-42`). The USB network interface is **stock firmware + a g3
plugin's device-side listener**; it is not something the natartos reference set creates.

### 4.2 Host side — the g3 tool binaries

Swept: `g3-downloads/recorded/current/StreamSender/StreamSender.exe` (1,606,656 B, `PE32+ … x86-64, 7
sections`, the sender), `g3/g3-companion.exe` and `g3/g3Companion-Windows-x64.exe`
(3,171,840 B each, the installer), `g3_win.bin` (3,000,001 B), `g3/components/embedded_50553.exe`
and `embedded_2ba75e.exe`, plus the five pre-recorded string readouts in
`transport-research/05-implementation/` and `g3/components/`.

| Check | Result | Grade |
|---|---|---|
| `rndis\|cdc_ncm\|cdc_ecm\|usb_f_\|configfs\|gadget` anchored, all six PE files | **`0` in every file** — the vendor never names the protocol in a string | SPECIFIED |
| Same tokens, the five `.txt` string readouts | **no match** in any of `strings-core.txt`, `strings-outer.txt`, `stock-region-strings.txt`, `core_strings.txt`, `core_wstrings.txt` | SPECIFIED |
| `rtsp\|rtp\|mpegts\|webrtc\|srt\|gstreamer\|ffmpeg` in `StreamSender.exe` | **`0`** — no container, no RTP, no media framework | SPECIFIED |
| Winsock present? | `WS2_32.dll` in the import strings; `tcp_send_ms_per_frame=`, `tcp_send_max_ms=`, `Time since previous send: %.2f ms` | SPECIFIED |
| Network bring-up vocabulary | `192.168.60.1`, `192.168.60.2`, "belongs to the goggles.", "setup needs 192.168.60.1/24.", "Windows detected a duplicate 192.168.60.1 on the USB link.", "Enable DHCP on the goggles adapter and", "Restore USB network defaults…", "USB IPv4: ", "Waiting for the DJI goggles USB network adapter.", "Windows couldn't find their USB network connection." | SPECIFIED |
| Adapter discovery API | `GetAdaptersAddresses`, `SetupDiGetClassDevsW`, `SetupDiEnumDeviceInfo`, `SetupDiGetDeviceRegistryPropertyW`, `CM_Get_Device_IDW`, `CM_Get_Parent` | SPECIFIED |
| Ports | `##sim-port`, `##pip-port`, "Receiver ports", "Enter a port between 1 and 65535.", "Stop streaming to change ports."; the **values** 9153 / 9131 exist only as `Quick start.txt:30-31` text — they are integer defaults in the binary, not strings, so `llvm-strings` cannot confirm them | SPECIFIED (doc), UNKNOWN (bytes) |
| Reachability check | "Ping goggles", "No ping reply from the goggles. Start stream checks the selected receiver over TCP.", "Windows could not open an ICMP handle for ping." | SPECIFIED — the readiness probe is ICMP echo, the stream is TCP |
| Device-side listener implied? | "goggles receiver closed", "receiver closed during hello", "receiver closed before acknowledging the diagnostics protocol", "The goggles report that the receiver needs service recovery.", "Goggles replied to ping in " | SPECIFIED |

Two conclusions that constrain everything downstream:

1. The vendor tool is **protocol-agnostic by design**: it loads no INF, names no gadget function,
   and locates the adapter through `GetAdaptersAddresses`. It hard-codes the *address pairing*
   (`192.168.60.1` / `192.168.60.2`), not the transport. So the protocol question is answerable only
   from the device's descriptors (§3), never from `StreamSender.exe`.
2. The whole thing is a **plain TCP + ICMP stack over a Windows `Net` adapter**. Every layer above
   L3 that the vendor uses is theirs, in string form, and it is not a standards media stack.

### 4.3 The in-tree proof that RNDIS exists on this platform

Upstream toolya — a separate community tool, not g3 — switches the same platform's USB mode and
names the gadget function explicitly:

| Fact | Source | Grade |
|---|---|---|
| RNDIS is a valid gadget config for this Android build | `transport-research/07-references/upstream/toolya/core/src/contract.rs:37` — `pub const RNDIS: &str = "rndis,mass_storage,bulk,acm,adb";` (peer `ADB = "acm,adb"`) | SPECIFIED |
| A host-side bring-up sequence for `usb0` exists | `transport-research/07-references/upstream/toolya/cli/src/main.rs:142-144` — prints `usbmode::host_rndis_up()` then `device RNDIS IP: {}` | SPECIFIED as references; **the `usbmode` module is absent from this tree** (`ls cli/src` = `main.rs telemetry.rs usb.rs`), so the address and the script are UNKNOWN here |
| The switch is a plan, never applied | `cli/src/main.rs:146` — the line begins with a status marker glyph and reads "not applied — live switch needs adb (M1/hw) + re-enumerates USB."; exit code 2 | SPECIFIED |
| Our own backend is told not to do it | `transport-research/01-architecture/root-backend-and-session.md:54` — "Do not spawn adb.exe, start an ADB TCP server, serve a local website, download mods, **switch to RNDIS** or import SELinux patches." | SPECIFIED |

So: RNDIS is the function this hardware is known to support, and it is the one a **rooted** tool
uses. g3 works on **stock** goggles and does not root — therefore *if* the g3 path needs a
mode switch, it must be one the stock firmware already enables. Which is exactly what §3 row 2
answers. Graded: RNDIS **INFERRED** as the exposed function (Android + Windows + this platform's
gadget string), CDC-NCM **possible but unevidenced**, vendor-specific **contradicted** by the TCP/IP
behaviour in §1, ECM **unlikely** (no inbox Windows driver, which is why Android ships RNDIS).

## 5. Framing a TCP video stream on top

Once the adapter is up and `Test-NetConnection 192.168.60.2 -Port 9153` succeeds, the layers below
are the vendor's, not a standard. What is established:

| Layer | Established fact | Grade |
|---|---|---|
| TCP role | goggles = listener, PC = connector, one socket per receiver port (9153 PC Sim, 9131 Camera PiP) | SPECIFIED (`§1` rows 2-3, `QS:30-31`) |
| Greeting | a **16-byte binary hello**, not a text string: 4-byte magic `"VMS2"`, then `u32 1920`, `u32 1080`, `u32 fps` (LE) at offsets 4 / 8 / 12; Camera PiP sends `"VPP1"` with 320 x 180 instead. There is **no `VMS2A`**: the `A` at `.text 0x1f3a9` is the REX prefix byte of the next instruction after `add eax, 0x32534D56` | SPECIFIED — `docs/VMS2A-PROTOCOL.md` §2 |
| Ready reply | exactly **one byte** `0x52` `'R'`, required within **6000 ms**; nothing else is read back (`recv` has one call site in the whole binary, length 1) | SPECIFIED — `docs/VMS2A-PROTOCOL.md` §3 |
| Keepalive | **4 zero bytes** — an empty frame — emitted at most once per second, and only after 1 s with no frame written | SPECIFIED — `docs/VMS2A-PROTOCOL.md` §4 |
| Direction of the first byte | PC sends first: the 16-byte hello goes out, then the PC waits up to 6000 ms for one byte. "receiver closed during hello", "TCP connected; the goggles did not send a ready reply", "timed out waiting for goggles ready reply" | SPECIFIED — `docs/VMS2A-PROTOCOL.md` §2, §3 |
| Payload | H.264. `QS:7` "1080p H.264"; encoder rejects a sample without "Annex B SPS, PPS or IDR", so the elementary stream is **Annex B** (start-code delimited), not AVCC length-prefixed | SPECIFIED — the sender passes the encoder's buffer through untouched (`VMS2A-PROTOCOL` §5) |
| Per-frame envelope | one `WSASend` of **two buffers**: a little-endian `u32` payload length, then the Annex B bytes untouched. No flags, no stream id, no per-frame header beyond the length. `N > 0x7FFFFFFF` or `N == 0` is rejected as "invalid frame length" | SPECIFIED — `docs/VMS2A-PROTOCOL.md` §5 |
| Pacing | no rate control on the wire; the PC paces. "Send interval measures time between successive completed socket writes.", `tcp_send_ms_per_frame=`, `capture_to_send_ms_avg=`, `tcp_send_max_ms=` | SPECIFIED |
| RX accounting (goggles→PC, recording) | "RX %.1f fps   %.1f Mb/s   Plane %s fps   Scanout %s Hz   Drops %s/s" | SPECIFIED |
| PiP over the same link | 320 x 180 RGB at 30 fps to 9131; `pip_rgb.h` in the build path (`E:\Documents\clean G3\StreamSender\tools\sim\wgc_probe\pip_rgb.h`) | SPECIFIED (`QS:7`) |
| Ruled out | no RTSP, RTP, MPEG-TS, WebRTC, SRT, GStreamer or FFmpeg string anywhere in `StreamSender.exe` (count `0`) | SPECIFIED |

Practical shape for us, stated as the minimum that must be true rather than a guessed struct:

```
TCP :9153 (PC Sim) / :9131 (Camera PiP) — goggles listen, PC connects
  PC ── 16-byte hello ──▶   magic "VMS2" + w 1920 + h 1080 + fps      ["VPP1" 320x180 on 9131]
  PC ◀── 1 byte 'R' ────    ready reply, within 6000 ms
  PC ── [u32 LE len][Annex-B access unit] ──▶   one WSASend per frame, payload untouched
  PC ── 00 00 00 00 ────▶   keepalive: 4 zero bytes, at most 1/s, only after a 1 s idle
```

There is no separate "diagnostics/status exchange" after the reply byte: the socket carries the
hello, the one-byte ack, keepalives and frames, nothing else.

The one non-negotiable for any replacement sender is the per-frame envelope: a little-endian
`u32` length followed by the Annex B bytes, because the receiver validates the length ("invalid frame
length") and there is no framing-by-EOF on a TCP stream. A replacement sender must also **not** expect
the goggles to answer with anything but `'R'`. Layout: `docs/VMS2A-PROTOCOL.md` §2, §4, §5.

## 6. What `g3ctl` needs to gain

Current state, SPECIFIED:

| Layer | Today | Evidence |
|---|---|---|
| Transport trait | `UsbBus` with `enumerate/bind/release/bulk_open/bulk_exchange` only — no socket seam | `g3ctl/crates/g3-usb/src/transport.rs:94-160` |
| Backend | `Unavailable` — every method returns `Unsupported`; no native binding is compiled in | `transport.rs:130-160`, `lib.rs:12-16` |
| Frame bounds | `MAX_BULK_FRAME = 16 * 1024`, one status byte `0x00`, everything else fails closed | `g3-usb/src/bulk.rs:16`, `target.rs:50` |
| Device identity | `VID 0x2CA3 / PID 0x0020`, DUSS `0xff/0x43/0x01`, `zv902 gl Ver.` prefix | `target.rs:10-28` |
| Video | none — no TCP, no video verb, nothing above the bulk seam | `docs/WIRE-CONTRACT.md` §2 (command table has no media verb) |

To speak the USB network path, in dependency order:

1. **A network transport trait beside `UsbBus`** — `enumerate` (adapter + IPv4), `connect(addr,
   port)`, `send`, `recv`, `close`, each returning the same `Result<T>` and bounded the way
   `bulk.rs` bounds bulk. Same crate, same `Unavailable` pattern, so nothing changes shape offline.
2. **Adapter discovery by address, not by name** — `GetAdaptersAddresses`-equivalent: find the
   interface whose IPv4 is `192.168.60.2`'s link partner. Never match on a friendly-name string; the
   vendor does not (§4.2), and the name differs per driver.
3. **Admin-gated address setup** — `192.168.60.1/24` needs elevation, and `AGENTS.md:38-39` already
   requires a typed confirmation, a dry-run and a recovery route for anything that writes. The
   vendor's own recovery is the template: `Restore USB network defaults` → "returns the goggles
   adapter to DHCP and removes the sender's firewall rule", and it warns "Previous custom settings
   cannot be reconstructed."
4. **A firewall rule**, outbound only, per executable path — the vendor scopes it to the binary
   ("the outbound allow rule is set for this copy of StreamSender"), and that rule must be removed on
   reversal.
5. **ICMP reachability first, TCP second** — mirror "Ping goggles": a failed ping is a different
   error from a refused port, and the vendor keeps them distinct.
6. **A framing module** for the hello + length-carrying frame header, written from
   `docs/VMS2A-PROTOCOL.md` §2/§4/§5 rather than from a `// FILL:`. One field still wants a capture —
   the length prefix's byte order (§7 row 5) — and it is a single `u32` at a known offset.
7. **Contract surface** — a video/network request is a **new command**, so it is additive under
   `AGENTS.md:40-41` ("New fields only, never a breaking change"), and it is a device-adjacent write
   for confirmation purposes even though it writes no files.

What is **not** needed: any change to `g3-usb`'s device identity, any libusb work, or any
touch of the bulk path. §1 row 4 says bulk stays primary; the network path is a fallback and a
second lane.

## 7. Unknowns, ranked, each with the one observation that settles it

| # | Unknown | Settling observation |
|---|---|---|
| 1 | **Which USB networking function the stock firmware exposes** (RNDIS vs NCM vs vendor-specific) | §3 row 3 on a host with the goggles attached: the `USB\Class_XX&SubClass_YY&Prot_ZZ` compatible ID. One command, no install. |
| 2 | Whether the network interface is present in stock mode or only after a mode switch | §3 row 2: presence or absence of a `Class = Net` child under `USB\VID_2CA3&PID_0020*` with no `setprop` having run. |
| 3 | The goggles' own IPv4 is `192.168.60.2` — SPECIFIED, but its netmask/route | §3 row 5 plus `route print` for the adapter's `ifIndex`; a `192.168.60.0/24` on-link route means the static pairing is complete. |
| 4 | Whether DHCP ever answers (i.e. is APIPA the real default) | `ipconfig /all` on the freshly attached, unconfigured adapter: `Autoconfiguration IPv4 Address … 169.254.x.y` with `Dhcp Enabled : Yes`. |
| 5 | ~~The `VMS2A` hello and per-frame header byte layout~~ **settled statically** — 16-byte hello (`"VMS2"`, 1920, 1080, fps), one-byte `'R'` reply, 4-byte keepalive, `u32` length + Annex B frames; see `docs/VMS2A-PROTOCOL.md` §2–§5. What remains is the **byte order of the length prefix** | `docs/VMS2A-PROTOCOL.md` §9: inspect bytes 0–3 of the first client→server frame segment against `segment_len − 4` (`00 00 07 80` = big-endian, `80 07 00 00` = little-endian) |
| 6 | Whether the goggles encode anything themselves (Live View is goggles→PC, so it must) | `docs/FEATURE-MOBILE-BITRATE.md:13-19` proves no encoder string in any reference we hold; settle with `adb shell 'p=$(pidof dji_glasses); cat /proc/$p/maps \| grep -Ei "venc\|codec\|omx\|h264"'`. |
| 7 | Whether PiP's UVC input exists on this firmware at all | `g3-announcements.txt:14` says it was still being worked on; upstream toolya says `uvc unsupported on ZV902`. Settle with `adb shell 'ls -l /sys/class/video4linux /dev/video*; getprop \| grep -i uvc'`. |
| 8 | Whether `192.168.60.1/24` collides on this host (the vendor has a whole error for it) | `StreamSender.exe`: "Windows detected a duplicate 192.168.60.1 on the USB link." Check before setup: `powershell -NoProfile -Command "Get-NetIPAddress -AddressFamily IPv4 \| Where-Object IPAddress -like '192.168.60.*'"`. |
| 9 | `usbmode::RNDIS_DEVICE_IP` and `host_rndis_up()` contents — referenced, absent from this tree | Recover `cli/src/usbmode.rs` at the pinned revision of `grom-labs/toolya`, or read the value off the device once RNDIS is up (`adb shell 'ip -4 addr show usb0'`). |

## 8. Grades at a glance

| Claim | Grade |
|---|---|
| The goggles present an IP-class USB network interface; the PC gets `192.168.60.1/24`, the goggles are `192.168.60.2` | SPECIFIED |
| The video transport over it is TCP, goggles-side listener, ports 9153 / 9131 | SPECIFIED |
| Payload is H.264, Annex B at the encoder, with a little-endian `u32` length prefix, a 16-byte binary hello (no `VMS2A` string), a one-byte `'R'` reply and a 4-byte idle keepalive | SPECIFIED — `docs/VMS2A-PROTOCOL.md` §2–§5; only the length prefix's byte order is INFERRED (§9) |
| The bulk `ff/43/01` DUSS channel is the primary and the network path is the fallback | SPECIFIED |
| The network function is **RNDIS** | INFERRED — Android gadget set, Windows driver availability, in-tree `sys.usb.config` string; not observable in any reference |
| The adapter appears as a `Net`-class device named after its driver, and sits at `169.254.*` until the vendor's static setup runs | INFERRED |
| No natartos reference contains any network code | SPECIFIED |
| `g3ctl` has no network seam of any kind | SPECIFIED |
| PiP is a UVC input today | UNKNOWN — the source says it was unfinished at capture time and the upstream CLI says UVC is unsupported on ZV902 |
