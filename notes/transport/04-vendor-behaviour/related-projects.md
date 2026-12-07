# Related projects (DJI goggles analog-FPV scene) — reference only

**2026-12-02 revision:** Stage 1 reuses and verifies the existing Toolya ADB-enable
mechanism for E3T zv902. See [the integration design](../01-architecture/root-backend-and-session.md).
The earlier list below was incomplete; it did not actually include a Toolya row.

| Project | Relevance to this build | Boundary |
|---|---|---|
| [grom-labs/toolya](https://github.com/grom-labs/toolya) | Working public ADB-enable; pinned native core reused by the local app | AGPL-3.0-or-later plus NOTICE attribution; exclude telemetry and independently verify the session |
| [ggurov/dji-goggles3-display-unit](https://github.com/ggurov/dji-goggles3-display-unit) | Engineering-to-retail upgrade experience and separate retail-root research | Engineering-unit flash procedure is not a stock-unit installer |
| [fpv-wtf/wtfos](https://github.com/fpv-wtf/wtfos) | Older-goggles firmware/framework experience | No inferred G3 ABI compatibility |

| Repo | What | Mechanism | Overlap with g3 |
|---|---|---|---|
| github.com/Twotoz/toz | Research: native analog FPV on Goggles 2 & 3, no extra hardware (attack the sealed USB modem / G3 "Sparrow2") | Early research, ADB evidence, firmware inventory, DSP notes. Empty g2src/g3src stubs | Domain only. No DUML/companion/plugin code to reuse |
| github.com/juliensnz/goggles3-analog | Swift relay: analog feed full-screen on **rooted** G3 (needs toolya+tinkerglass) + Wi-Fi dongle | pcdisplay protobuf envelopes over USB iface `ff/54/03` or TCP via ADB | Domain + libusb plumbing reference. Different protocol (needs already-rooted device) |
| **g3 companion (this project)** | Companion that talks to **stock** goggles and installs a payload | **DUML over USB iface `ff/43/01`**, custom "PLB1" bulk framing, uploads to `/blackbox/upgrade/g3-upload-launch`, reads `g3_evidence.json` | — (this is the thing we're rebuilding) |

g3 is the most productized of the three and the only one using DJI's native DUML against a stock device.
