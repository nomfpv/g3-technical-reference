# VMS2A-CONTRADICTION — the two captures that disagree, and which one is about what

Two independent bodies of evidence describe media reaching a Goggles 3 over its own USB network, and
they do not agree. This doc puts both side by side, says what each one is actually describing, and
names the single test that settles the one real conflict. Nothing here replaces
`docs/VMS2A-PROTOCOL.md` (our reading of the vendor sender) or
`docs/USB-NET.md` (the host side); it is the reconciliation both of them need.

**SPECIFIED** = a quoted file or a command output shows it · **REPORTED-BY-SOURCE** = the community
author states it from their own unit · **UNKNOWN** = nothing we hold addresses it, and §5 names the
one command that would settle it.

## 1 · The two claims, verbatim

| Side | Claim | Grade | Where |
|---|---|---|---|
| Ours | The goggles run a **TCP listener**; the PC sender connects **out** to it | **SPECIFIED** | §2 below, three independent quotes from the sender itself |
| Ours | Default receiver ports are **9153** (PC Sim) and **9131** (Camera PiP) | **SPECIFIED** | `reference,research/g3-downloads/recorded/current/StreamSender/Quick start.txt:30-31` — "Defaults are 9153 for PC Sim and 9131 for Camera PiP. If you change a port, match it on the receiver" |
| Ours | Handshake: 16-byte hello magic `VMS2`, 1920/1080/fps at offsets 4/8/12, one-byte `'R'` ready reply within 6000 ms, then 4 zero-byte keepalives at 1 s, frames as LE u32 length + Annex B | REPORTED-BY-SOURCE (the sender's own protocol log line) | `docs/VMS2A-PROTOCOL.md`, and the `VMS2` / `VMS2 ready reply and idle keepalive passed` strings in `StreamSender.exe` (§2) |
| Theirs | The goggles bind **UDP 9003** (`0.0.0.0:9003`, `dji_sw_uav`) for UAV-side media transport, with a **20-byte header** — `u16` length \| `0x8000`, `u16` session id at +2, type at +6, XOR checksum of bytes 0..6 at +7 | **SPECIFIED, by experiment** | `COMM/NETWORK_ATTACK_SURFACE.md:81-102` |
| Theirs | **No listener at all on 9153 / 9131** on their unit | REPORTED-BY-SOURCE | `COMM/NETWORK_ATTACK_SURFACE.md:22-26` port table; their scan result |
| Theirs | Handshake is a probe + 34-byte ack, not our hello + `'R'` | REPORTED-BY-SOURCE | same section |

`COMM` = `reference,research/goggles3-community/dji-goggles3-display-unit-master/`.

## 2 · Why the direction is settled, and not by argument

Three things in the sender's own shipped files fix which end listens, and none of them is inference
about a port number:

1. `Quick start.txt:33-34` — "Setup requests Windows administrator approval to configure
   192.168.60.1/24 and **the sender's outbound TCP rule**." A program asks the firewall for an
   *outbound* rule when it is the client. A listener would need an inbound rule with the same
   ceremony, and the document never mentions one.
2. `Quick start.txt:30-31` — "match it on the receiver". Editing the port on the sender requires
   editing it on the goggles, which is the correct workflow only if the goggles own the socket.
3. `StreamSender.exe` strings (SPECIFIED by running `llvm-strings -a`): `Goggles port refused the
   connection. Open the selected input on the goggles.`, plus `Receiver ports`, `##sim-port`,
   `##pip-port`, `Save ports`, `Enter a port between 1 and 65535.`, `Stop streaming to change
   ports.` "Refused the connection" is a client's sentence. A server says "rejected", not "refused
   the connection".

So the goggles listen on 9153/9131 and the PC dials in. Their scan finding nothing on those ports
does not contradict that; §3 says why it is what you would expect from their vantage point.

## 3 · The two captures are about different planes

This is the part that was being read as a contradiction and is not one.

| | Plane A — "the receiver" | Plane B — `dji_sw_uav:9003` |
|---|---|---|
| Who talks | StreamSender on the PC (client) → the goggles (server) | the air unit / an on-device service (`dji_sw_uav`) ↔ anything on the link |
| Transport | TCP, port 9153 or 9131 | UDP, port 9003 |
| Framing | 16-byte `VMS2` hello, `'R'` reply, 1 s keepalive, LE u32 + Annex B frames | 20-byte header, `u16` length \| `0x8000`, session id, type, XOR checksum |
| Session rule | one receiver per port, armed by opening that input on the goggles | single slot keyed on source address, ~8 s timeout |
| What they measured | nothing listening on 9153/9131 | a full, working session, plus a squat/DoS |

A unit can only answer Plane A while the matching input is selected on the goggles — the sender says
so itself ("Open the selected input on the goggles"). A port scan run while the goggles are showing
a flight view, or before any source is chosen, will find **nothing** on 9153/9131 and still find 9003
answering, because 9003 belongs to a daemon and 9153 belongs to a receiver that is only armed on
demand. That is a complete explanation of their observation with no need to doubt either side.

## 4 · What must not be conflated

- **The 20-byte UDP header is not our header.** Neither is it a variant of it. Different transport,
  different port, different length field, and a checksum ours does not have. Do not fold
  `NETWORK_ATTACK_SURFACE.md` §4 into `VMS2A-PROTOCOL.md`; they are two documents about two
  protocols that happen to share a box.
- **Their "34-byte ack" is not our `'R'`.** Their probe/ack pair is the framing they catted off
  9003. If our `'R'` proves wrong on the device, it will be wrong for a reason local to Plane A, and
  their capture will not help.
- **`192.168.60.2` agrees**, and that is the one number that should: both sides see the goggles at
  it, the sender ships `.1` for the host adapter, and the sender even has a dialog for a duplicate
  `.1` on the link.

## 5 · The one test that settles the real conflict

There is exactly one open question worth a command, and it needs the headset on the USB link with
the receiver armed:

```powershell
# with the goggles showing the PC Sim input, from the host at 192.168.60.1
Test-NetConnection -ComputerName 192.168.60.2 -Port 9153 -InformationLevel Detailed
Test-NetConnection -ComputerName 192.168.60.2 -Port 9131 -InformationLevel Detailed
# and, to see what is armed *now*, the local table rather than a probe:
adb shell "cat /proc/net/tcp | head -30"    # 9153 = 0x23C1, 9131 = 0x23AB
```

`0x23C1` = 9153, `0x23AB` = 9131; a `0A` in the state column is LISTEN. If neither appears in
`/proc/net/tcp` while the input is selected, our port claim is wrong and
`docs/USB-NET.md`/`docs/VMS2A-PROTOCOL.md` need the correction. If it appears, their scan was simply
taken at the wrong moment and Plane A is confirmed end to end.

## 6 · What stays UNKNOWN

- Whether a **retail** unit exposes the receiver at all. Every quote above is about the PC simulator
  build; a production headset may not ship the receiver, and nothing we hold says it does.
- Which of `sort`/`9137` ordering the earlier PiP note claimed: `0x23AB` is 9131, and a second value
  was misread as 9137 in one draft. Only the encoded numbers above should be trusted.
- Whether the `VMS2` hello's size fields are honoured as 1920/1080 or overwritten by the receiver.
  One capture would say.
- The device-side read of `/proc/net/tcp` on a build where `unrd`/adb are not available. Everything
  in §5 assumes a shell.
