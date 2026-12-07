# transport-research — rebuilding g3 Companion without the website

Everything found so far, in one place, for the rebuild of a standalone Goggles 3
uploader that does not talk to `g3.technology`.

**Assembled:** 2026-12-02
**Target device:** DJI Goggles 3 (model code `ZV902`)
**Goal:** local/offline uploader. No relay, no account, no outbound network socket.
See `02-protocols/phase2-scope.md` — that decision predates this folder and is unchanged.

---

## Read in this order

| # | File | Why |
|---|---|---|
| 1 | `00-STATUS.md` | what works, what's open, what's blocked |
| 2 | `01-architecture/container-and-corrections.md` | **the two binaries and why that matters** |
| 3 | `02-protocols/VERIFIED-FACTS.md` | every protocol constant on one page |
| 4 | `02-protocols/plb1-bulk-frame.md` | the bulk frame, confirmed twice |
| 5 | `02-protocols/duml-framing.md` | the command frame, from the instruction reference |
| 6 | `06-build/g3ctl/` | the Rust workspace that implements it |

---

## Layout

```
transport-research/
├── README.md                          this file
├── 00-STATUS.md                       progress, gaps, blockers
│
├── 01-architecture/
│   ├── container-and-corrections.md   launcher vs app, offset mapping
│   ├── original-build-plan-superseded.md
│   └── g3ctl-scaffold-notes.md
│
├── 02-protocols/
│   ├── VERIFIED-FACTS.md              one-page constants sheet
│   ├── plb1-bulk-frame.md             USB bulk frame  (VERIFIED)
│   ├── duml-framing.md                DUML frame      (VERIFIED in part)
│   ├── usb-duss-layer.md              libusb-win32 / SetupAPI / interface contract
│   ├── phase2-scope.md                the agreed phase-2 scope
│   └── recovery-brief.md              the original spec-writing brief
│
├── 03-bootstrap/
│   ├── bootstrap-script-REASSEMBLED.md   the full launcher script, 33 fragments
│   └── bootstrap-mechanism-EARLIER-DRAFT.md  superseded in parts, kept for history
│
├── 04-vendor-behaviour/
│   ├── target-gating.md               device/build allowlist, ZV902
│   ├── local-discovery.md             127.0.0.1:17843, CORS question
│   ├── on-device-checklist.md         what to read once hardware exists
│   ├── related-projects.md            Twotoz/toz, juliensnz/goggles3-analog
│   ├── vendor-readme.txt              the vendor's own README, verbatim
│   └── vendor-manifest.json           file hashes from the shipped package
│
├── 05-implementation/
│   ├── strings-core.txt               string -> function map, app
│   ├── strings-outer.txt              string -> function map, launcher
│   ├── function-index.txt             function list with named locals
│   ├── xrefs-inner-app.tsv            capstone xref sweep, app
│   ├── xrefs-outer-wrapper.tsv        capstone xref sweep, launcher
│   └── stock-region-strings.txt       ordered .rdata readout around the payload strings
│
├── 06-build/
│   └── g3ctl/                      Rust workspace (4 crates, cargo check clean)
│       ├── crates/g3-usb           device discovery, bulk transport
│       ├── crates/g3-duml          DUML frame encode/decode, CRC-8/CRC-16
│       ├── crates/g3-dcs           file transfer, fragmentation, MD5
│       └── crates/g3-cli           the binary
│
└── 07-references/
    ├── bin/
    │   ├── embedded-runtime.exe       the real app, 2,531,840 b
    │   └── embedded-libusb0.dll       76,384 b
    ├── implementation reference/
    │   ├── device-layer-FULL.c        43,635 lines — the whole C++ device layer
    │   ├── duml-core-8-functions.c    PLB1 build/parse, DUML dispatcher, DUSS match
    │   ├── network-layer-FULL.c       12,371 lines — the Rust relay layer
    │   ├── installer.c                5,810 lines
    │   └── devtop_*.c                 bootstrap, usb, removal, observe, verify
    └── tls-roots/                     118 DER certs, the bundled trust store
```

---

## The one thing to understand first

`g3Companion-Windows-x64.exe` is **not the application**. It is a self-reading
launcher. The application is a separate PE embedded at file offset `0x50553` and stored
verbatim, 2,531,840 bytes.

```
0x000000 .. 0x050553   launcher PE                   328,019 b
0x050553 .. 0x2BA753   embedded runtime PE         2,531,840 b   <- the app
0x2BA75E .. 0x2CD1BE   libusb0.dll                    76,384 b
0x2CD1BE .. 0x306600   licenses/                     234,562 b
```

Both are in `07-references/bin/`. **Analyse the embedded one.** The launcher references
none of the interesting strings, which is why a instruction reference of it looks empty.

Offset mapping when reading old notes:

```
outer_file_offset = embedded_file_offset + 0x00050553
VA                = embedded_file_offset + 0x140000000
```

---

## Ground rules used throughout

- Every claim carries a file offset or a `file:line` into the implementation reference.
- Grades are explicit: **SPECIFIED** (compared in code), **INFERRED** (consistent but not
  compared), **UNKNOWN** (no evidence). `// FILL:` marks a slot waiting on hardware.
- Nothing here was executed against the live site or a device. Static analysis only.
- Negative results are recorded too, so they don't get re-derived.

---

## What this is not

- Not a copy of g3's code. The implementation reference exports are reference material for
  writing an independent implementation against a wire protocol.
- Not an attack on g3.technology. The phase-2 target has no website component at all.
- Not complete. `00-STATUS.md` lists every gap honestly.
