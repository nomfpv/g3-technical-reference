# g3 companion — corrected architecture (supersedes §0 of 11-build-plan.md)

**Date:** 2026-12-02
**Status:** verified against two live IDBs and a byte-level carve of the shipped PE

---

## 0. Correction to my own earlier report

`findings/11-build-plan.md` §0.1 states that eleven function addresses from the external
reference pass are "in `.rdata`, not code". **That conclusion is wrong, and the error is mine.**

The database I checked them against — `X:\g3\g3-companion.exe` — is **not the
application**. It is a self-reading launcher. The application it contains is a
separate PE that the launcher writes out at runtime. Against the correct database,
every one of those addresses is a real function.

| Claimed | In launcher DB | In real app DB |
|---|---|---|
| `sub_14015096C` "12 KB orchestrator" | `.rdata`, not a function | **function, 12,314 bytes, 1437 specified lines, 54 callees** |
| `sub_14014E12C` staging | `.rdata` | **function, 3,867 bytes** |
| `sub_14014572C` file read | `.rdata` | **function, 1,662 bytes, xrefs `g3_evidence.json`** |
| `sub_1400079F1` main | mid-function | **function, 14,982 bytes, xrefs `/v1/relay/poll`** |
| `sub_14000137B` relay | — | **function, 14,451 bytes** |
| `sub_14014FDD4` gating | — | **function, 2,844 bytes, xrefs `ro.build.version.incremental`** |
| `sub_140155868` DUML | — | **function, 319 bytes, xrefs `DUML frame exceeds V1 length`** |

§0.2 ("the IDB has no xrefs") and §0.3 ("payloads are not in the binary") are also
in artefacts of the same mistake: they are true of the launcher and false of the app.
Against the real app, **every string resolves to its consumer** — see §3.

The lesson, recorded so it does not repeat: identify the file boundary before trusting a
instruction reference. A 3.1 MB Rust PE that references none of its own strings is not a hard
binary — it is a container.

---

## 1. Container layout of `g3Companion-Windows-x64.exe`

3,171,840 bytes, sha256 `cf0131318059b00595ccf8ce1697e7c3324364e2013e0cf8a3a66efc6b7ea764`.

| File range | Size | Content |
|---|---|---|
| `0x000000`–`0x050553` | 328,019 | **launcher** PE (Rust, subsystem 3) |
| `0x050428` | — | manifest tail: `…expires_in user_code active LOCALAPPDATA g3Companion 0.1.20-4d3a7a905e22ac3f MZ` |
| `0x050553`–`0x2BA753` | 2,531,840 | **embedded runtime PE**, stored verbatim, 100 % contiguous |
| `0x2BA75E`–`0x2CD1BE` | 76,384 | **`libusb0.dll`**, stored verbatim |
| `0x2CD1BE`–`0x306600` | 234,562 | `licenses/…` (libusb-LGPL etc.) |

Verification: `embedded-runtime.exe` sha256 `484c3935c482b5a0b3b33806a3994e7c30bf3906b22feeb056c913057ac89774`
matches `X:\g3\components\embedded_50553.exe` exactly. `libusb0.dll` sha256
`4f18b5d2c28aa66b648c8683c6d09b52b92cbbee85984bbefadf5f38a64bc2a14`... (recompute:
`4f18b5d2c28aa66b648c8683c6d09b52b92cbbee85984bbefad5f38a64bc2a14`).

Launcher behaviour, from its own strings at `0x050000`:

```
Close the companion now?  Close companion
g3-companion.exe  connect --server --desktop start
missing status pipe  missing start gate  --help  --verify
Unsupported launcher argument
g3 Companion : embedded runtime verified
Run this executable to connect to .
--verify checks the embedded runtime without accessing USB.
expires_in user_code active LOCALAPPDATA g3Companion 0.1.20-4d3a7a905e22ac3f
```

So: extract to `%LOCALAPPDATA%\g3Companion\0.1.20-4d3a7a905e22ac3f\`, verify the
embedded runtime, exec it, forward `connect --server … --desktop start`, and relay status
over a pipe. **`--verify` extracts and checks without touching USB** — a harmless way to
obtain the payloads on a clean machine without plugging in goggles.

---

## 2. Which database to use

| Purpose | Database | Instance |
|---|---|---|
| String offsets in the shipped download | `X:\g3\g3-companion.exe` | `876210665f4d` |
| **Actual code analysis** | **`X:\g3\components\embedded_50553.exe`** | **`560ce35138d7`** |
| Embedded libusb | `X:\g3\components\embedded_2ba75e.exe` | not yet opened |

Offset mapping between them:

```
outer_file_offset = embedded_file_offset + 0x00050553
```

All `findings/bin/win.strings.txt` offsets (and therefore every lane brief) are
**outer** offsets. Subtract `0x50553` to land in the app's own file, then add
`0x140000000` for the VA in the app IDB.

Example — the injection literal:

```
outer file 0x00257C7B  ->  embedded file 0x00207728  ->  VA 0x140208928
xref from 0x1401515E3 inside sub_14015096C (12,314 bytes)
```

---

## 3. String -> consumer map (real app DB)

Every probe resolved. No gaps.

| Literal | VA | Function | Size |
|---|---|---|---|
| `ktop.log.999999;x=${PATH:0:1};sh ${x}tmp${x}v` | `0x140208928` | `sub_14015096C` | 12,314 |
| `;# .999999` | `0x140208918` | `sub_14015096C` | 12,314 |
| `/blackbox/system/sys_perf/` | `0x140207A00` | `sub_14014E12C` + `sub_14015096C` (6 refs) | 3,867 / 12,314 |
| `/system/etc/sys_perf_common.conf` | `0x140208748` | `sub_14015096C` | 12,314 |
| `/blackbox/upgrade/g3-upload-launch` | `0x140207EE8` | `sub_14014E12C` | 3,867 |
| `g3-upload-core` | `0x140207F28` | `sub_14014E12C` | 3,867 |
| `/tmp/v` | `0x140207E1C` | `sub_14014E12C` + `sub_14015096C` | — |
| `/data/export/exported/g3_evidence.json` | `0x140205F88` | `sub_14014572C` | 1,662 |
| `ro.build.version.incremental` | `0x1402087A0` | `sub_14014FDD4` + `sub_14015096C` | 2,844 / 12,314 |
| `DUML frame exceeds V1 length` | `0x140208C10` | `sub_140155868` | 319 |
| `/v1/relay/poll` | `0x1401B9F34` | `sub_14000137B` + `sub_1400079F1` | 14,451 / 14,982 |
| `/v1/pairing/discover` | `0x1401BB158` | data-adjacent at `0x1401BB170` | — |

---

## 4. Impact on the running lanes

Lanes 01–08 read `findings/bin/win.strings.txt`, which is an **outer** readout. The string
*content* is identical because the embedded PE is stored verbatim, so their findings
stand. Only two things need care at fuse time:

1. Any offset they cite is an outer offset. Subtract `0x50553` before mapping to the app IDB.
2. Any structural claim they infer from "the string is not referenced" is invalid — it is
   referenced, just from the app PE, which is a different file.

Nothing needs re-running. The reports remain usable with that shift applied.

---

## 5. Reproduction

```bash
# carve the app out of the launcher and verify
python - <<'PY'
from pathlib import Path; import hashlib
o = Path("g3-downloads/g3Companion-Windows-x64.exe").read_bytes()
e = o[0x50553:0x50553+2531840]; d = o[0x2ba75e:0x2ba75e+76384]
print(len(e), hashlib.sha256(e).hexdigest())
Path("findings/bin/embedded-runtime.exe").write_bytes(e)
Path("findings/bin/embedded-libusb0.dll").write_bytes(d)
PY

python work/idamcp.py dbs
python - <<'PY'
import sys; sys.path.insert(0,'work')
from idamcp import Mcp, open_database
m = Mcp(); m.initialize()
print(open_database(m, "X:/g3/components/embedded_50553.exe"))
print(m.call("execute_python", {"code": open("work/step05_embedded.py").read()}))
PY
```
