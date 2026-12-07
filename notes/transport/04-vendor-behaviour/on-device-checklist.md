# F21 — Lane 10: on-device research plan (hardware-gated)

**2026-12-02 accepted revision:** Stage 1 uses the existing Toolya ADB-enable
mechanism; the remaining task is integration and per-session verification.
Use the PATH-based [device inspection script](../06-build/g3ctl/tools/discover-device.sh)
instead of assuming `/system/xbin/busybox` exists on this unit. Most of this
document already labels uncertainty correctly; several outcome implications and
the staging/brick warning are superseded by the precise corrections in
[root backend and capability sessions](../01-architecture/root-backend-and-session.md).
In particular, begin/chunk are host-side file assembly; only commit invokes the
device transfer engine. Plaintext does not establish unsigned acceptance, and a
decryption key does not provide a catalogue signing key.

**Subject:** the exact bench procedure to answer *what does the g3 core load on a Goggles 3,
and does it verify anything?*
**Status:** plan only. **No hardware was touched, no command in this document has been run.**
Nothing below is a result. Every claim is tagged SPECIFIED / INFERRED / UNTESTED.
**Inputs:** `findings/10-bootstrap-mechanism.md` (F19), `findings/briefs2/_common.md`,
`findings/bin/win.strings.txt`, `findings/bin/mac-helpers.strings.txt`,
`work/stock-region.txt`, and the public browser bundles in `vs/` (F02/F07/F09 already
read them; this lane re-derives the device-side model from them).
**Date:** 2026-12-02
**Provenance discipline:** every companion claim cites a file offset in
`g3Companion-Windows-x64.exe` (or the Mac helper, named as such); every website claim
cites `file:line` in `vs/`.

---

## 0. What this document is, and the one thing it is not

This lane was given no goggles. What follows is therefore a **procedure**, written so that
one person with a rooted Goggles 3, a USB cable and two hours can answer the remaining
questions and come back with the artefacts needed to write a plugin without owning the
device.

The plan is ordered so that the **cheapest decisive question is answered first** (§1, Q1),
because the answer changes what the rest of the project should build.

---

## 1. The questions, ranked by decision value

| # | Question | Why it decides things | Answered by |
|---|---|---|---|
| Q1 | Does a plugin arrive on the device as **ciphertext** (magic `VARTD001`) or plaintext? | If ciphertext, the device holds the unwrap key and the "seal" is on-device and extractable. If plaintext, the seal is entirely server-side and any process that can write the plugin dir owns the device. | E1 — one `od` command |
| Q2 | **What** opens plugin files, and from **where**? | Determines the ABI we must target, and whether root on the device is sufficient to install a plugin without the relay. | D1–D4 |
| Q3 | What does that component **verify**: signature, index, hash, nothing? | F19 §8 left this open ("absence of evidence in the strings"). This is the fork in the road for the whole project (§9). | F0–F2 (passive), then M0–M7 |
| Q4 | Where does the **key** live if anything is encrypted or signed? | If it is a constant in the core binary, the seal is breakable offline and the project can mint its own plugins. If it is device-unique or server-wrapped per install, it is not. | M8 |
| Q5 | Is plugin installation **bound** to an account/registration/device token? | Determines whether a rooted device can install a hand-made plugin with no g3 account at all. | G + D1 |

Q1 is a single `od` command against a file that is already on the device. Do it first.

---

## 2. Ground truth we already have (so the bench does not re-derive it)

### 2.1 Paths the companion provably writes or reads on the device

All SPECIFIED as string literals in the Windows build; the Mac helper repeats the same set at
`mac-helpers.strings.txt` `0x002c5f20`–`0x002c5f9d`, which corroborates that this is the
real device contract and not a dead code path.

| Path | Offset | Role (INFERRED unless noted) |
|---|---|---|
| `/blackbox/upgrade/g3-upload-launch` | `0x0025723b` | the launch script DJI's own upgrade path executes |
| `/blackbox/upgrade/g3-upload-capsule` | `0x00257263` | DCS file name, contents unknown |
| `/blackbox/upgrade/g3-upload-core` | `0x0025727b` | DCS file name, contents unknown (the Core) |
| `/blackbox/upgrade/` | `0x0025719b` | DJI's upgrade staging dir |
| `/blackbox/export_tmp/` | `0x0025806b` | DJI export scratch |
| `/blackbox/system/sys_perf/` | `0x00256d53`, `0x00257b8b` | DJI log dir; the injection lands here |
| `/blackbox/system/sys_perf/emmc_index` | `0x00257ac3` | active flight index (0–3) |
| `/blackbox/system/sys_perf/cur_flight_is_<n>` | `0x00257cfb` | flight marker |
| `/data/export/imported/` | `0x00256d23` | DJI import dir |
| `/data/export/exported/` | `0x00256d3b` | DJI export dir |
| `/data/export/exist/` | `0x00257183` | existence-marker dir |
| `/data/export/exported/g3_evidence.json` | `0x002580ab`, `0x002552db` | device self-report, read back as proof-of-state |
| `/tmp/v` | `0x0025716f` | the injected payload executed as root |
| `/tmp/g3-stock-bootstrap.owner` | `0x00256d73` | ownership token for the removal branch |
| `/tmp/latest_flight_system_path` | `0x00257ad3` | must NOT exist (`0x00257693`) |
| `/system/build.prop`, `/system/etc/sys_perf_common.conf` | `0x00257a83`, `0x00257a9b` | identity + sys_perf config |
| `/system/xbin/busybox` | `0x00257611`, `0x00257572` | busybox is at this exact path — SPECIFIED |
| `/system/bin/sh` | `0x0025792b`, `0x002573c8` | device shell — SPECIFIED |

Name fragments that build other file names: `g3-upload-` `0x00252073` / `0x002555d3`,
`.g3part` `0x00252083` / `0x002555e3`, `g3-bootstrap-` `0x00258093`,
`g3-removal-` `0x00258083`, `.once` `0x00257177`, and the suffix set
`all` `0x0025795b`, `bci` `0x00257963`, `.json` `0x00257967`, `.sh` `0x00257a67`,
`.txt` `0x00257a6f`, `.tar` `0x002570bf`.

Note on offsets: `findings/bin/win.strings.txt` is a readout of the **shipped container**
(launcher + embedded runtime + libusb + licences, see `findings/11a-ARCHITECTURE-CORRECTED.md`
§1). All offsets above are container offsets. If you analyse the carved app
`findings/bin/embedded-runtime.exe` instead, subtract `0x050553` to get its local offset.

**Note what is absent.** Verified negative: `grep -i plugin findings/bin/win.strings.txt`
returns exactly **two** hits, both prose — `0x002097e7` "The website/server performs device
analysis, installation, recovery and **plugin** policy" and `0x002cf61d` "device analysis,
installation, recovery, plugin and host-finding policy". There is **no plugin path, no plugin
file name, no `.so`, no `lua`, no `dlopen`, no `LD_PRELOAD`, and no plugin-verification
string** anywhere in the companion. SPECIFIED. The plugin store's location is therefore *only*
discoverable on the device.

**Careful with the crypto grep.** The companion *does* contain `ed25519`, `aes`, `chacha`,
`hkdf`, `verify` and `signature` strings — but every one of them is attributable to the TLS
stack, not to any plugin check: `ring::signature::ED25519` `0x00239e7b`,
`ring-0.17.14\src\ec\curve25519\ed25519\signing.rs` `0x00237923`,
`rustls-0.23.46\src\webpki\verify.rs` `0x00241533`, `CertificateVerify` `0x0023f263`/
`0x0023f285`, and the ring AEAD/HKDF source paths `0x00239013`–`0x002394d3`. There is no
`ed25519-dalek`, no plugin-key path, and no `g3-SIGNED-INDEX-SLOT-V1` literal. So a raw
`grep ed25519` on this binary is a **false positive for plugin verification** — which is
exactly the mistake the bench must not repeat on the Core (§5 F0).

### 2.2 The device-side model, recovered from the public bundle

The browser bundle describes the device contract in more detail than the binary does. These
are SPECIFIED as strings in shipped JavaScript, INFERRED as descriptions of the device:

| Fact | Citation |
|---|---|
| The device reports a **plugin inventory**: `companion.transport.plugins.plugins` = array of `{id, kind, version, state, name}` | `vs/app.js:273-275`, `vs/workspace-model.js:214-215` |
| Built-in plugin ids exist: `webui`, `input-monitor`; and a `kind === "system"` exists | `vs/app.js:274`, `vs/workspace-model.js:215,229` |
| The device reports its **core** version and a reboot flag: `transport.core.{version,reboot_required}` | `vs/app.js:293,3062-3063`, `vs/workspace-model.js:207` |
| The device reports open **diagnostic access**: `transport.access.{active,hardware,firmware}` | `vs/app.js:292,324,2868,2488` |
| The **supported bootstrap firmware set** is literally `38460`, `v01.00.1600`, `01.00.1600` — anything else on an `e3t_zv902` is rejected as `wrong-firmware` | `vs/app.js:2486-2490` |
| The device reports a **command registry**: objects with `{id, plugin, online, flags, input_schema}`, where `id` is `<plugin>.<command>` matching `/^[a-z][a-z0-9.-]{0,95}$/` and `input_schema` is JSON Schema with `x-g3` extensions (`control`, `surface`, `options_command`, `options_field`, `parameter`) | `vs/plugin-controls.js:4-15,44-52` |
| **"Core remains the live schema/policy authority."** | `vs/plugin-controls.js:1` |
| Plugin runtime state is a revisioned object: `{supported, desired, epoch, revision, status, actual}` with `status ∈ {enabled, disabled, applying, error, unavailable}` | `vs/workspace-model.js:199-211` |
| Install/enable/disable/remove/status/control are distinct device jobs: `sealed-plugin-install`, `sealed-plugin-enable`, `sealed-plugin-disable`, `sealed-plugin-remove`, `sealed-plugin-status`, `sealed-plugin-control`; plus `sealed-core-bootstrap`, `sealed-core-update`, `core-removal`, `device-reboot`, `diagnostics-export`, `inventory`, `reconnect` | `vs/app.js:327-334` |
| The install job has a **`key-wrap` phase** | `vs/app.js:353,364` |
| Plugin **packages** are versioned and downgrade-refused (`installed_plugin_newer`, `older_plugin_release`) | `vs/app.js:132-133,320-321` |
| Core releases are identified as `g3-core-<major.minor.patch>` | `vs/app.js:287` |
| The device model id is **`e3t_zv902`**, displayed as "DJI Goggles 3" | `vs/app.js:682,2488`, `vs/workspace-model.js:219` |
| The publisher uploads an **"encrypted plugin file"** with magic `VARTD001` (≤128 MB) and a **"signed catalogue file"** with magic `g3-SIGNED-INDEX-SLOT-V1\0` (≤1 MiB+128) | `vs/app.js:155-156`, `vs/plugin-publisher.js:6-8,270` |
| The upload dialog itself calls the two objects "the encrypted plugin and signed catalogue files" | `vs/plugin-publisher.js:269` |
| A plugin must be **registered** before publication; the client can emit a `g3-PLUGIN-REGISTRATION-REQUEST-V1` document | `vs/plugin-publisher.js:323` |
| Core installation eligibility has a per-account toggle literally labelled **"Plugin token required"** (`token_required`), and the bootstrap flow has `token-required` / `token-spent` / `license-review` states | `vs/core-eligibility.js:12-13`, `vs/app.js:2506-2512` |

Model id `e3t_zv902` corroborates the binary's `ZV902` identity literals
(`zv902 gl Ver.` `0x0025550b`; "No DUSS function returned a valid matched ZV902 stock
identity" `0x00255b63`). **SPECIFIED: the target device is `e3t_zv902`.**

The firmware allowlist at `vs/app.js:2486-2490` is a direct answer to lane 06's task 1: the
bootstrap only proceeds on an `e3t_zv902` reporting `firmware ∈ {38460, v01.00.1600,
01.00.1600}`. If `transport.access.firmware` is the device's `ro.build.version.incremental`
(INFERRED), then `38460` is that property's expected value and the dotted forms are the
displayed version. Step A2 settles it, and it can also be read without a shell by letting
the official companion report `transport.access.firmware`.

### 2.3 The load-bearing inference this lane adds

F19 §8 concluded: "Nothing in this binary gates it on a signature checked *on the device* …
Stated honestly: this is absence of evidence in the strings, not proof of absence."

Since then, two facts make the on-device gate **more likely than F19 assumed**:

1. The reference the publisher ships is **encrypted** (`vs/app.js:155`), and the index is
   **signed** (`plugin-publisher.js:6-8`). SPECIFIED.
2. The companion holds **no signer, no key, no plugin code** — the vendor says so in its own
   README: *"It contains no server worker, private signer, Core installer or release
   bundles"* (`0x002cf746`), *"Account/release authorization and installation policy remain on
   the server"* (`0x002cf6f1`). SPECIFIED, and the absence of any plugin/`verify`/`ed25519`
   literal in the binary (2.1) corroborates it.

There are exactly two ways the encrypted reference can become a running plugin:

- **(a) The server decrypts** before relaying, and the device receives plaintext. Then the
  seal is server-side only — F19 §8's conclusion stands, and a rooted device that can write
  the plugin store can install anything.
- **(b) The device decrypts** with a key it holds, after verifying the signed index. Then the
  seal is a real on-device control, in the Core, and the whole question becomes "where is the
  key and is it extractable" — which is answerable offline once the Core binary is off the
  device.

`key-wrap` in the install job phases (`vs/app.js:353,364`) is evidence for (b): a wrap step
exists and it is described as *"Authorizing installation"*, i.e. an exchange with the device,
not a server-side operation. **INFERRED (medium confidence): (b) is the real architecture and
the seal is on-device.** Q1 (§1) settles it with one command. If (b) is true, the entire
project's plugin strategy depends on Q4 (key location).

### 2.4 What cannot be answered from any file we have

- Whether the four `stock.*` primitives the companion holds are enough to read the plugin
  store without the relay (needs a device).
- Whether `/blackbox/upgrade/g3-upload-*` is still present after a completed install
  (`.once` `0x00257177` and the removal branch `mac-helpers 0x002c5f64-0x002c5f85` suggest it
  is deleted; UNTESTED).
- The three `sys_perf_common.conf` **values** (lane 06 owns the static search; the device
  answers it directly, §5 A5).

---

## 3. Prerequisite: an interactive root shell (NOT read-only — do this once, deliberately)

Every command in §5 assumes a root shell on the goggles. Obtaining it is a device
modification, so it is separated out here rather than buried in the checklist. Ranked by
invasiveness:

**P1 — check whether adb is already there (read-only, do this first).**
The goggles are Android-shaped (`getprop`, `/system/bin/sh`, `/proc/mounts`). If `adbd` is
present and reachable, everything else is trivial.

```sh
getprop ro.debuggable; getprop ro.secure; getprop service.adb.tcp.port; getprop sys.usb.config
ls -l /system/bin/adbd /sbin/adbd 2>/dev/null
```
Meaning: `ro.debuggable=1` **and** an adbd binary ⇒ try `adb devices` from the host with USB
debugging enabled. If that works, stop here — you have the shell and every remaining step is
genuinely read-only. UNTESTED whether DJI ships adbd.

**P2 — reuse g3's own channel.** The companion already establishes root and an upload
path. Two options, both write to the device:
- (i) Let the official companion do a normal install (it roots the device and leaves the
  upload channel behind), then drive the `stock.*`/DCS primitives yourself with the
  lane 09/01 tooling to write **your own** launch script instead of g3's, whose only job
  is to start a shell you can reach (`/system/xbin/busybox nc -l -p <port> -e /system/bin/sh`,
  or write results into `/data/export/exported/` and pull them).
- (ii) Reproduce the log-injection yourself with your own `/tmp/v`. This is the same
  mechanism F19 §3 describes, verbatim, with your own payload. It is the least code but the
  highest chance of leaving the log dir in a state g3's guard rejects later.

Either way:

> **Rule for the whole run:** write only into `/data/local/tmp/`, `/tmp/`, and
> `/blackbox/upgrade/` (the last only via the product's own installer). Never `>` over an
> existing file. Never touch `/system` or `/vendor`. Never write a file matching
> `ktop.log.*` into `/blackbox/system/sys_perf/<flight>/` unless you are deliberately
> re-running the injection — that path is root code execution, and a stale `/tmp/v` will be
> executed as root at the next log compress.

**P3 — keep the shell alive across steps.** `/tmp` is very likely tmpfs (UNTESTED — check
`mount | grep ' /tmp '` in A). Your own helper script must therefore live in
`/data/local/tmp/`, not `/tmp/`. **Do not reboot between steps A and G** unless a step says
so; `/tmp/v`, `/tmp/g3-stock-bootstrap.owner` and any live script in `/tmp` are lost.

---

## 4. Host-side preparation (no device needed, do it before you start)

```sh
mkdir -p lab/device
BUSYBOX=/system/xbin/busybox   # SPECIFIED to exist at this path, 0x00257611
```
On the host: `pip install capstone pefile` (already present per `_common.md`), plus `file`,
`readelf`, `binwalk`-free (`python -c` suffices). Have USBPcap/Wireshark ready for §5 H.

Capture every command's output to `lab/device/<step>.txt` on the host, not on the device. The
simplest transport that needs no extra tooling on the device is base64 over your shell:

```sh
# host side, one-liner:
pull() { printf 'echo START; %s | /system/xbin/busybox base64; echo END\n' "$1"; }
```
and for whole files: `/system/xbin/busybox base64 < "$f"`. Files above ~1 MB are painful this
way — use the DCS pull the companion already implements (lane 01/09) for the big ones, or
`/data/export/exported/` plus the evidence route (§5 G).

---

## 5. The checklist

Each step gives the commands, the expected output, and what each possible output means for
the project. Steps A–E and G are read-only. F is the only write phase and is bounded (§6).

---

### A. Confirm root and identify the firmware

**A1 — am I root, and in which context**

```sh
id
cat /proc/version
uname -a
```
Expected: `uid=0(root) gid=0(root)`, with some SELinux `context=` (unknown and not important
here except as noted below).

| Observation | Meaning |
|---|---|
| `uid=0` | you are in the injected/root context; every step below is valid |
| `uid=2000`/`1000` | you are in the host-daemon or adb-shell context, **not** the injected shell. `id -u` = 0 is asserted by g3's own script (`0x002578a3`), so if the companion ever ran, a root path exists — find it again |
| `context=...:s0` with a non-permissive policy | SELinux may block `/proc/*/maps` reads of other domains; check `getenforce`. If `Enforcing`, note which reads fail rather than concluding "nothing there" — a failed `cat` is `Permission denied`, not an empty map set |

**A2 — firmware identity (this is the ground truth for lane 06's allowlist)**

```sh
getprop ro.product.device
getprop ro.build.version.incremental
getprop ro.build.version.release
getprop ro.build.version.sdk
getprop ro.build.fingerprint
getprop | sort > /data/local/tmp/getprop.txt
```

| Observation | Meaning |
|---|---|
| `ro.product.device` value | **This is the value at `0x00257b43`.** g3 refuses to run unless it matches (`0x002578eb ... \|\| exit 3`). Feed it to lane 06: it converts the UNKNOWN in the allowlist table to SPECIFIED |
| `ro.build.version.incremental` value | same, for `0x00257af3`. **Cross-check against the web bundle's allowlist** `{38460, v01.00.1600, 01.00.1600}` (`vs/app.js:2486-2490`): if this value is `38460`, lane 06's expected value is SPECIFIED twice over |
| a value that is **not** in the accepted set | the tool is build-pinned (`0x00257b13` "Stock build differs from the observed target.", `0x00257b5b` "Unsupported stock Android build."). On such a unit the companion refuses before touching anything, so this lane needs a unit on the supported firmware |
| `ro.build.fingerprint` contains `e3t_zv902` | confirms the model id from `vs/app.js:682` SPECIFIED on hardware |

**A3 — mounts and partitions (is anything remounted rw?)**

```sh
cat /proc/mounts
mount | grep -E ' /(system|vendor|data|blackbox|tmp) '
df -h
cat /proc/partitions
ls -la /blackbox/ /data/ 2>/dev/null
```

| Observation | Meaning |
|---|---|
| `/system` and `/vendor` appear once each, `ro` | expected — g3 asserts exactly this before running (`0x00257572`). Stock partitions intact |
| either is `rw` | someone (g3, or you) remounted it. This **breaks the "everything lives in /data + /blackbox + /tmp" inference** — if `/system` is rw, the Core may have been installed into `/system`, which changes both the retrieval plan and the brick risk |
| `/tmp` is `tmpfs` | reboot destroys `/tmp/v` and the owner file — sequence steps accordingly (P3) |
| `/blackbox` is its own ext4 partition | confirms DJI's blackbox partition; note its free space — you need room for §6 copies |
| `df` shows `/blackbox` nearly full | **do not** run §6 there; use `/data/local/tmp/` |

**A4 — did the tool touch the read-only partitions?**

```sh
ls -la --time-style=full-iso /system/build.prop /vendor/build.prop 2>/dev/null
find /system /vendor -xdev -type f -newer /system/build.prop 2>/dev/null | head -50
```

| Observation | Meaning |
|---|---|
| empty output | nothing in `/system` or `/vendor` was written after the firmware build. INFERRED support for "the Core and plugins live in `/data` + `/blackbox`" — which makes them trivial to copy and to replace |
| a handful of files, mtimes clustered at the install time | **the Core installer writes to `/system`**. That upgrades the whole lane: the plugin store location changes, and any experiment in §6 becomes a risk to a system partition |

**A5 — the config lane 06 needs**

```sh
cat /system/build.prop
cat /system/etc/sys_perf_common.conf
cat /blackbox/system/sys_perf/emmc_index; echo
ls -la /blackbox/system/sys_perf/ /blackbox/system/sys_perf/*/ 2>/dev/null
```

`sys_perf_common.conf` is the file whose keys g3 reads (`enable`, `log_path`,
`log_flights_num`, `log_slices_num`, `compress_threshold`, `log_rollback_period` —
`0x00257b83`–`0x00257c03`). **This single `cat` closes lane 06 task 2 and retires the last
INFERRED step of F19 §3** (`compress_threshold` as the trigger). It is the highest
value-per-keystroke command in the document after Q1.

---

### B. Inventory what g3 installed

```sh
B=/system/xbin/busybox
$B find /blackbox/upgrade -ls 2>/dev/null
ls -la /blackbox/upgrade/
$B find /data/export -ls 2>/dev/null | head -200
$B find /data/export/imported /data/export/exported /data/export/exist /blackbox/export_tmp -ls 2>/dev/null
$B find /tmp -maxdepth 2 -ls 2>/dev/null | head -60
$B find /blackbox -maxdepth 3 -ls 2>/dev/null | head -200
```

| Observation | Meaning |
|---|---|
| `/blackbox/upgrade/g3-upload-core` exists and is **tens of MB** | it is a DJI upgrade capsule, not a binary. The Core was installed through DJI's own upgrade path; retrieval is a separate job (§7 A2–A3) |
| `g3-upload-core` is **< 2 MB** | it is the Core itself (packed binary or a package). Copy it first, everything else second |
| `g3-upload-capsule` exists | unknown object; record size + first 4 KB hexreadout. Its name suggests a DJI "capsule" container |
| `/blackbox/upgrade/` is **empty** | the `.once` semantics (`0x00257177`) are confirmed: DJI consumed the files and g3 cleaned up. Then the interesting artefacts are the *installed* Core elsewhere (§5 D) and `/data/export/exported/g3_evidence.json`. **This is the most likely outcome and it moves all the weight onto step D** |
| `/data/export/imported/` contains files whose names repeat `/blackbox/upgrade/g3-upload-*` | confirms `imported/` is the landing area for DCS uploads — that is the channel a hand-made plugin would use |
| `/tmp/v` still present | copy it immediately — it is the exact payload that ran as root, i.e. the bootstrap script (§5 C) |
| `/tmp/g3-stock-bootstrap.owner` present | copy it, **do not delete it**: it gates the removal branch (`mac-helpers 0x002c5f64-0x002c5f85`) |

One more thing to look for while inventorying: the companion's read-back primitive
`stock.read` takes a **kind** of either `evidence` (`0x00252b2b`) or `receipt`
(`0x00252b3b`). `g3_evidence.json` is the evidence kind. So a second artefact — a
**receipt** — very likely exists too, and a receipt is normally the *signed* half of an
install (that is what a receipt is for). Grep the inventory for it:
```sh
B=/system/xbin/busybox; $B grep -rli 'receipt' /blackbox /data /tmp 2>/dev/null
```
If it exists, copy it (§7 D) and treat it as a candidate signature carrier for M5.

Then, regardless of the above, find every file on the box that mentions g3:

```sh
$B grep -rl -i g3 /blackbox /data /tmp 2>/dev/null | head -100
```
`grep -rl` over `/data` will be slow and will hit app caches; bound it with
`$B find /data -maxdepth 4 -type d` first and run per-directory if needed. Record the list —
this is the shortlist of "what g3 actually put here".

---

### C. Read the installed scripts

```sh
B=/system/xbin/busybox
$B grep -rl 'end full log guard' / --exclude-dir=proc --exclude-dir=sys 2>/dev/null
$B grep -rl 'g3-upload\|g3-stock-bootstrap' /blackbox /data /tmp /system 2>/dev/null | head
for f in /blackbox/upgrade/g3-upload-launch /tmp/v \
         /tmp/g3-stock-bootstrap.owner; do
  [ -f "$f" ] && { echo "===== $f"; ls -la "$f"; $B sha256sum "$f"; $B cat "$f"; }
done
```

(`busybox cat` rather than a pager — the shell may have no `less`.)

| Observation | Meaning |
|---|---|
| `g3-upload-launch` is a **shell script** | read it end to end: it names the interpreter, the paths it starts, and therefore where the Core lives and how it is launched. This is the single most informative file on the device |
| `g3-upload-launch` is a **stub** (few lines, execs something else) | follow the exec target; record its path and hash |
| `g3-upload-launch` is **absent** | it was `.once`. Then `g3_evidence.json` (§5 G) and the process table (§5 D) are the only remaining descriptions of what runs |
| the guard script (`# begin full log guard`, `0x002577d0`/`0x00257540`) is present as a **file** | it is not a file — it is a literal inside the host-built script that becomes `/tmp/v`. Finding it as a file means someone saved a copy; finding it only inside `/tmp/v` is expected |
| a script contains `trap … EXIT`, `/acct/tasks`, `/dev/cpuctl/tasks` (`0x00257293`) | it is the root-detach step from F19 §5; you have found the bootstrap |

Cross-check against lane 04's reconstruction, `findings/15-lane04-script.md` (33 fragments,
xref-ordered, `sub_14014E12C`, `0x14014E12C`–`0x14014F047`). This `cat` is the empirical
ground truth for that static reconstruction, and in particular for the two `<FILL>` slots
lane 04 could not resolve: the *ordering* of the fragments and **who executes the file** —
which is exactly what `g3-upload-launch` and the `.rc` grep in D5 answer.

---

### D. Locate the plugin loader

This is the core of the lane. It is ordered D1 (find the store) → D2 (find the processes) →
D3 (find the reader) → D4 (find the launch chain).

**D1 — find the plugin store**

```sh
B=/system/xbin/busybox
$B find / -xdev \( -iname '*plugin*' -o -iname '*g3*' \) 2>/dev/null | head -200
$B find /data /blackbox -xdev \( -name '*.so' -o -name '*.so.*' -o -name '*.lua' \
     -o -name 'manifest.json' -o -name '*.pkg' \) 2>/dev/null | head -200
```
Expected candidates: a directory containing one subdirectory or one archive per plugin, with
ids matching the inventory the site shows (`webui`, `input-monitor`, plus purchased plugins).

| Observation | Meaning |
|---|---|
| a dir with per-plugin subdirs each containing a manifest + a blob | the store layout is `id/manifest + id/payload`. Write a plugin = create a directory |
| a **single** file (sqlite db / JSON index / tarball) holding all plugins | the store is a registry. A file drop is not enough — you must edit the index. Check `file` type via `od -An -c -N16` (SQLite magic `SQLite format 3`) |
| both exist | an index *and* a payload dir; the index is the signed one (Q3), the payload dir holds `VARTD001` blobs (Q1) |
| nothing found under `/data` | search `/blackbox` (`$B find /blackbox -xdev -iname '*plugin*'`) and `/system` — the Core may live on a partition we have no literal for |

**D2 — every process, with its cmdline and uid**

```sh
for p in /proc/[0-9]*; do
  pid=${p#/proc/}
  printf '%s\t%s\t%s\n' "$pid" "$(tr '\0' ' ' < "$p/cmdline" 2>/dev/null)" \
    "$(awk '/^Uid:/{print $2}' "$p/status" 2>/dev/null)"
done | sort -n
```

| Observation | Meaning |
|---|---|
| one long-lived process whose exe is a non-stock path (`readlink /proc/<pid>/exe`) | that is the Core (or its superg3). Everything else in the lane keys off it |
| several short-lived `sh` children under the same parent | the Core shells out; check `/proc/<pid>/task/*/children` |
| a process whose cmdline mentions `g3` or the plugin store path | direct hit |
| no such process | the Core is not running (device idle / UI not started) or it is a kernel-side/DJINative component. Check `ls /proc/<pid>/exe` for **all** pids, not just the obvious ones |

**D3 — which process has the plugin store mapped or open**

```sh
for p in /proc/[0-9]*; do
  m=$(grep -E '/(data|blackbox|tmp)/' "$p/maps" 2>/dev/null) || continue
  echo "== ${p#/proc/} $(tr '\0' ' ' < "$p/cmdline" 2>/dev/null)"; echo "$m"
done
ls -l /proc/[0-9]*/fd 2>/dev/null | grep -E '/(data|blackbox|tmp)/' | sort -u
```

| Observation | Meaning |
|---|---|
| a `.so` under the plugin store appears in some `maps` | the plugin is a **native library, dlopen'd**. Q2 answered. Record the loading process, the exact path, and the mapping offsets — that identifies the loader and its `dlopen` argument |
| a plugin file appears only as an **open fd**, never a mapping | the loader `read()`s it (script interpreter, or it decrypts to memory). Then §6's mutations must be compared on *output*, not on mappings |
| nothing at all, even with plugins installed | the payload is decrypted in memory from an anonymous mapping (`/dev/ashmem`, `[anon:...]`) and never mmapped from disk — check for a large anonymous mapping in the same process and note its size. This is the strongest single indicator that Q1's answer is "ciphertext" |

**D4 — catch the reader red-handed (read-only, no chmod tricks)**

Installing/enabling a plugin from the website is a normal product action. While it is in
flight, sample the fd table:

```sh
term() { for i in $(seq 1 400); do
  ls -l /proc/[0-9]*/fd 2>/dev/null | grep -F "$1"
  date; sleep 0.25
done; }
term /data/        # or the plugin-store path found in D1
```
Trigger a `sealed-plugin-install` (or `sealed-plugin-enable`) from the site while this runs.
The pid that shows up is the loader.

| Observation | Meaning |
|---|---|
| one pid consistently opens the store | the loader is that process; `readlink /proc/<pid>/exe` and copy it (§7 B5). It is now an offline analysis target — no more device time needed for Q2/Q3 |
| the open appears and vanishes within one sample | the loader is short-lived (spawned per job by the Core). Widen the poll or read `/proc/<pid>/task/*/children` on the parent |
| no fd ever points at the store | the Core keeps the plugins in memory and only reads the store at boot — then sample during a **reboot** instead, and also `cat /proc/<pid>/maps` for the index file |

**D5 — the process tree that launches the Core at boot**

```sh
$B grep -rl 'g3' /system/etc/init /system/etc/init.d /vendor/etc/init 2>/dev/null
$B find / -xdev -name '*.rc' 2>/dev/null | head -50
$B grep -rl 'upgrade' /system/etc/init /vendor/etc/init 2>/dev/null
```
*(This is the one step where the answer is expected to be "a *stock* DJI service reads
`/blackbox/upgrade/`", not a g3 file. Record the stock service name — it is the executor of
`g3-upload-launch` and therefore the persistence anchor for the whole installation. It is
also the last INFERRED hop in F19 §3 for the sys_perf side: also grep those `.rc` files for
`sys_perf`.)*

---

### E. Determine the plugin format and ABI

**E1 — the decisive byte check (answer to Q1)**

For the plugin-store file(s) found in D1, and for anything that landed in
`/data/export/imported/`:

```sh
B=/system/xbin/busybox
f=<path>
$B od -An -c -N 16 "$f"
$B od -An -tx1 -N 16 "$f"
$B od -An -c -j 257 -N 8 "$f"     # USTAR magic position
ls -la "$f"; $B sha256sum "$f"
```

| First bytes | Meaning for the project |
|---|---|
| `V A R T D 0 0 1` | **the device receives the encrypted reference.** Q1 = ciphertext. The device holds the unwrap key ⇒ the seal is on-device ⇒ **Q4 becomes the whole game**: the key must be in the Core or derived from device identity. Until it is found, no hand-written plugin can be installed. This is architecture (b) of §2.3: F19 §8's conclusion is **wrong** and must be amended |
| `\x7f E L F` | the device receives a plaintext shared object. The relay (or the server) already decrypted it. ⇒ architecture (a): the seal is **server-side only**, F19 §8 stands, and a rooted device that can write the store can load arbitrary native code. Best possible outcome for the project |
| `ustar` at offset 257 | an archive. `$B tar -tvf "$f"` to list it; a member list containing `manifest.json` + one blob tells you the package shape |
| readable JSON / `#!` / Lua / JS | the plugin is interpreted. No ABI work at all; the language is the target |
| high entropy, no magic | a custom container. Record size and the first/last 256 bytes. The sibling catalogue's ceiling is `1 MiB + 128` (`vs/plugin-publisher.js:270`) although its text says "1 MB", which implies a **128-byte frame prefix** on the signed index — look for the same shape here |

**E2 — if it is ELF, extract the ABI**

```sh
# on device: just copy it out (any size)
/system/xbin/busybox base64 < "$f"        # small; else use the DCS pull
```
Then on the host:


| Observation | Meaning |
|---|---|
| `e_machine: AArch64` | the toolchain is NDK aarch64 (this is the device arch, not the host's) |
| `DT_NEEDED` lists only `libc.so`/`libc++_shared.so`/`liblog.so` | a normal NDK library; targetable with the public NDK |
| `DT_NEEDED` lists a g3 private library | the plugin links against a Core-provided API; **that library is the ABI header** and must be in the artefact list |
| exported symbols like `g3_plugin_init` / `*_entry` / `*_register` | the entry point contract; record the exact names |
| an embedded JSON blob near the end (`{"id":…,"commands":[…]}`) | the plugin *is* manifest+code in one file; the manifest is where commands/flags come from (D-table §2.2) |

**E3 — the command/control surface the Core expects**

The Core is the live authority for a command registry (`vs/plugin-controls.js:1`), so the
plugin almost certainly declares commands as `<plugin>.<name>` with JSON-Schema
`input_schema` and a `flags` bitmask (`vs/plugin-controls.js:4-15`). Confirm it on device by
reading the registry the Core reports — the cheapest way is the site's own "Refresh settings"
(the request to `/v1/me/companions/<id>/…` carries the registry). If you want it raw:

```sh
# the Core's own HTTP surface, if the webui plugin runs one:
$B cat /proc/net/tcp /proc/net/tcp6 | head -40
```
Decode the local-port hex words (field 2 is `ADDR:PORT` in hex, little-endian port). Then
fetch it — `$B wget -qO- http://127.0.0.1:<port>/`, and if busybox has no `wget`, base64 a
file over the shell instead. `webui` (`vs/app.js:274`) is a **built-in plugin**, so a local
HTTP server on the goggles is the most likely control transport. Finding it is worth more than any other single discovery,
because it is the interface a replacement client would use.

---

### F. Is there a signature check? (the only write phase — see §6 for the matrix)

**F0 — passive, do this before touching anything**

```sh
B=/system/xbin/busybox
for f in <core exe> <loader> <every non-stock .so in the store>; do
  echo "===== $f"
  $B grep -a -o -i -E 'ed25519|ed25519-dalek|secp256k1|ecdsa|rsa|pss|ring::|verify|signature|public_key|pubkey|sha256|sha3|blake|hmac|chacha20|aes|gcm|x25519|hkdf|mbedtls|openssl|BoringSSL' "$f" \
    | sort | uniq -c | sort -rn
done
```
Better still, pull the binaries and `strings -a -n 6 | grep -iE …` on the host.

| Observation | Meaning |
|---|---|
| `ed25519` / `verify` / a known crypto library's panic strings | a signature path exists in the loader. Q3 ≈ yes; §6 must then find *what* is signed |
| only `sha256`/`crc`/`md5` | hash-only. A hash binding is **not** a signature: it proves integrity against whatever supplies the hash. If that is a server catalogue the device trusts blindly, the seal is server-side again |
| `aes`/`chacha20`/`gcm` and **no** `verify` | decryption without authentication of origin — the key is the only gate, and it is extractable. Best case for reading the format |
| nothing at all | the loader is a script interpreter with no crypto; the gate is elsewhere (or absent) |
| the Core is **stripped** | do not conclude "no crypto"; search for the algorithm constants instead (see M8) |

**F1 — passive: is there a public key on the box at all?**

```sh
B=/system/xbin/busybox
$B find /blackbox /data /tmp -type f \( -name '*.pem' -o -name '*.der' -o -name '*.pub' \
   -o -name '*.key' -o -name '*.crt' \) 2>/dev/null
$B find /blackbox /data -type f -size -8k -newer /system/build.prop 2>/dev/null | head -50
```
A 32-byte file is an ed25519 public key. A 44-byte base64 or 64-hex-char file is the same key
in text. Record every candidate and its mtime relative to the install.

**F2 — passive: does the device parse the signed index?**

```sh
$B grep -rl 'g3-SIGNED-INDEX-SLOT-V1\|VARTD001' /blackbox /data /system 2>/dev/null
```
If this returns the Core binary, **the Core knows both formats** and therefore parses the
signed index on-device ⇒ architecture (b) of §2.3 confirmed with no mutation at all. If it
returns a *catalogue file*, copy that file: it is the signed index slot, and its structure is
the format to imitate.

---

### G. Capture `g3_evidence.json` and interpret it

```sh
B=/system/xbin/busybox
ls -la /data/export/exported/ /data/export/exist/ /data/export/imported/ 2>/dev/null
$B cat /data/export/exported/g3_evidence.json; echo
$B sha256sum /data/export/exported/g3_evidence.json
```

If it is absent, it is produced **on demand**: the companion asks the Core for it over the
"approved Core evidence route" (`0x00256883` "Core evidence route packet is not the approved
command", `0x00255f23` "Could not enable the approved Core evidence route") and the Core
writes the file, which the companion reads back. So: run the official companion once against
this device and the file appears. Do that **after** you have made your own copy of the
plugin store, because it is a write.

| Key to look for | Why it matters |
|---|---|
| a core/plugin version | cross-check against `transport.core.version` (`vs/app.js:293`) — confirms the file is the same authority the site reads |
| `production_sn` | binds the file to the device; if the file contains it, the evidence route is device-authenticated |
| a `verified`/`ok`/`signature` field | **if the device signs its own report**, the Core holds a private key — that is Q4 answered in the strongest possible way, and it means the device has an asymmetric identity the project would have to forge |
| a plugin list | duplicate of D1; if it disagrees with the filesystem, the Core's registry (not the files) is authoritative — which changes §6 entirely |
| `production_sn`, `hardware`, `firmware`, `launcher_sha256`, `session_id` | these field *names* all exist in the binary (`production_sn` `0x002526a3`, `hardware` `0x002526b3`, `firmware` `0x002526c3`, `launcher_sha256` `0x0025275b`, `session_id` `0x0025274b`) — the evidence JSON is likely built from the same vocabulary; map the names |

Then: `ls -la` the file and compare owner/group with the Core's process uid. A different uid
means a separate privileged writer.

---

### H. Host-side: capture the wire once (optional, high value, no device writes)

While an official install/plugin-install runs, capture USB with USBPcap and Wireshark.

| What to extract | Why |
|---|---|
| the DCS file names the companion actually sends | confirms whether the on-device names are `g3-upload-launch`/`-capsule`/`-core` and what suffix they carry (`.once`, `.tar`, `.json`) |
| the `key-wrap` exchange | if a wrapped key is visibly sent to the device, that is Q4 confirmed and possibly Q1's answer, without reading the device at all |
| the "approved Core evidence route" packet (`0x00256883`) | the exact hex the host sends; it is the request that makes the Core emit `g3_evidence.json` |
| firmware identity request/response | gives lane 06 the `production_sn`/`hardware`/`firmware` envelope (`0x002526a3`–`0x002526c3`) |

This is the cheapest way to get the protocol truth, and it requires no root at all.

---

## 6. The diff plan (task 3): what does the loader accept?

**Preconditions.** Answer D1 and D3 first. The matrix is worthless until you know (i) where
the store is, (ii) whether the Core scans it or reads an index, and (iii) how to observe a
successful load. Work from a copy; never mutate an installed stock plugin in place.

**Backup (once):**

```sh
mkdir -p /data/local/tmp/g3lab
cp -a <store> /data/local/tmp/g3lab/store-pristine
cd /data/local/tmp/g3lab && \
  /system/xbin/busybox find store-pristine -type f \
  -exec /system/xbin/busybox sha256sum {} \; > baseline.sha256
/system/xbin/busybox ls -laR store-pristine > baseline.ls
```

Mutation IDs below are `M0`–`M8`; they are distinct from the passive checks `F0`–`F2` in
§5 F.

**Observability first.** An experiment is only valid if a *success* can be distinguished from
a *silent no-op*. Before mutating anything, load a stock plugin and record what changes: the
`maps`/fd sample from D3, any log line (`dmesg | tail`, `/data/*/log*`), the site's inventory
(`transport.plugins.plugins`), and the plugin's UI responding. If you cannot make a stock
plugin produce a visible signal, stop — §6 cannot be run, and that fact is itself a result.

| ID | Target | Mutation | If it **loads** | If it **does not load** |
|---|---|---|---|---|
| M0 | — | install the same stock release twice, twice in a row | deterministic bytes/size | per-install wrapping or nonce — Q4 evidence |
| M1 | store dir | copy a stock plugin to a **new** filename in the same dir (`id.copy`), original untouched | the store is **directory-scanned** and the id comes from the file/manifest, not the name — a hand-made plugin needs no index edit | the store is **index-driven**; you must also place an entry in the index, which is the signed object (Q3) |
| M2 | scratch copy | flip 1 byte at the midpoint | **no content integrity check at all** — the seal is only the server's delivery gate | integrity is checked: AEAD tag, signature, or CRC. Distinguish: a *hash* failure gives a clean "invalid" error; a *decrypt* failure gives garbage or a crash |
| M3 | scratch copy | truncate to 50% | no length validation | length is inside a signed/AEAD frame |
| M4 | scratch copy | append 16 zero bytes | nothing binds total size | a trailer (tag/length) is verified |
| M5 | catalogue/index copy | flip one byte in the region that looks like a signature (first/last 64–128 B) | the index is not verified on device ⇒ **the seal is server-side**, F19 §8 confirmed | the index is verified on device ⇒ find the pubkey (F1) and the verifier (F0) |
| M6 | store | put plugin **B**'s payload under plugin **A**'s id | no binding between id and payload | ids are bound inside the signed index — the strongest form of the seal |
| M7 | store | compose a minimal package from the format learned in E1 with an empty payload and a copied manifest | the format is a template: **a plugin can be authored without g3** (the project's goal) | something device-bound is inside the package (serial, install nonce, account token — Q5) |
| M8 | pulled Core (host) | scan the binary for 32-byte high-entropy constants aligned to 4/8/16 bytes; test each as an ed25519 pubkey (32 B), an X25519 pubkey, or an AES key by trying to decrypt a captured `VARTD001` blob | a constant key ⇒ **the seal is extractable offline**; the project can mint plugins. This is the winning outcome | no constant key ⇒ the key is derived from device identity or wrapped per install (Q4 = no) |

**Correlating the mutations.** Keep every mutant, its `sha256sum`, its exact byte diff
(`cmp -l pristine mutant | head`), and the observed outcome in one TSV. "The loader accepted a
package that differs in 3 bytes at offsets 0x1a2, 0x1a3, 0x2ff" is the sentence the build
plan needs; "it seemed to work" is not.

**Restore after every mutant**, before the next one:

```sh
rm -rf <store>/<mutant>; cp -a /data/local/tmp/g3lab/store-pristine/<id> <store>/<id>
/system/xbin/busybox sha256sum -c baseline.sha256   # run from the dir the baseline was made in
```
Never leave two plugins with the same id in the store; never leave a partially-copied file for
the boot-time reader to find (§8).

---

## 7. Artefacts to bring back (task 4) — the exact list

Copy out, hash, and record size + `file`/`od` type for each. This list is what makes the
plugin writable without the device.

**A. The installer objects**
1. `/blackbox/upgrade/g3-upload-launch` — full copy (it is small).
2. `/blackbox/upgrade/g3-upload-capsule` — full copy if ≤ 64 MB, else first 4 KB + last
   1 KB + size + sha256.
3. `/blackbox/upgrade/g3-upload-core` — same rule. **If it exceeds ~200 MB, it is a DJI
   firmware capsule and the copy is not worth the risk** — record the size, the sha256 and the
   first 4 KB, and skip it.
4. `/tmp/v` and `/tmp/g3-stock-bootstrap.owner` if present.

**B. The Core**
5. The Core executable (`readlink /proc/<pid>/exe`), full copy — **the single most valuable
   artefact**. If larger than ~100 MB, take `file`, `readelf -hdW`, `nm -D`, `strings -a`
   (full output), and the ELF headers, and say so explicitly.
6. Every non-stock `.so` it maps (`/proc/<pid>/maps`), and `ldd`-equivalent
   (`readelf -dW | grep NEEDED`) for each.
7. `/proc/<pid>/maps`, `/proc/<pid>/status`, `/proc/<pid>/cmdline`, `/proc/<pid>/cwd`,
   `/proc/<pid>/exe` for every g3-related process.

**C. The plugin store**
8. The complete directory tree (`find … -ls`), plus **two byte-identical copies of one stock
   plugin** (to prove delivery determinism, M0) and **one copy of each distinct file type** in
   the store.
9. The signed index / catalogue file, whole, plus `od -An -tx1 -N 256` (the header is where
   the magic and probably the signature live).
10. The first 256 bytes of every plugin payload (`VARTD001` check, E1).

**D. The device's own description of itself**
11. `/data/export/exported/g3_evidence.json` raw, plus its `ls -la`. Plus the **receipt**
    artefact if B found one (`stock.read` kind `receipt`, `0x00252b3b`) — it is the likelier
    signature carrier.
12. `getprop` (full), `/proc/mounts`, `/proc/partitions`, `/proc/cmdline`, `df -h`.
13. `/system/build.prop` and `/system/etc/sys_perf_common.conf` — **lane 06 is blocked on
    these two**.
14. The process table from D2, and the `.rc` files from D5 that reference `sys_perf` or
    `upgrade`.

**E. The sys_perf hop (retires the last INFERRED item in F19 §3)**
15. The binary of the stock DJI daemon that compresses `ktop.log.*`. Find it:
    ```sh
    for p in /proc/[0-9]*; do tr '\0' ' ' < "$p/cmdline" | grep -q sys_perf && \
      echo "${p#/proc/}: $(tr '\0' ' ' < "$p/cmdline")"; done
    ```
    then copy `readlink /proc/<pid>/exe`. In it, the unquoted interpolation of the filename
    (the `system()`/`tar`/`compress` call) is the proof that F19 §3 is not merely INFERRED.

**F. The wire**
16. The USB capture from §5 H, with the DCS file names and the `key-wrap` exchange annotated.

---

## 8. Safety (task 5)

### 8.1 Brick risk, stated precisely

Two very different risk classes, and conflating them is how people lose devices.

**Class 1 — the Core bootstrap / DJI upgrade path. This is the brick risk.**
The companion hands a complete file to DJI's own DCS receiver, which DJI's stock upgrade
code then acts on. The companion's own state machine is built around not being allowed to
leave that half-done:

- `stock.stage.begin` `0x002528bb` → `stock.stage.chunk` `0x00252973` → `stock.stage.commit`
  `0x00252a03`, with `stock staging is incomplete` `0x00252a1b` and
  `stock commit size changed` `0x00252a3b` refusing a short file.
- `.g3part` `0x00252083` — partial data is held **host-side** under this suffix and only
  becomes a device file at commit. INFERRED, but it is the design intent of the three-stage
  split: the device should never see a partial file.
- `.once` `0x00257177`, the owner token `0x00256d73`, and the
  `preparation-incomplete`/`not-dispatched`/`dispatched` states `0x002527a3`–`0x00252793`
  exist precisely because "did the device get the whole thing" is ambiguous after an
  interruption.

> **The one thing not to do: never interrupt a `stock.stage.*` sequence.** In particular, do
> not unplug USB, kill the companion, let the host sleep, or power off the goggles between
> `stock.stage.begin` (`0x002528bb`) and `stock.stage.commit` (`0x00252a03`), and never
> power-cycle while DJI's upgrade status file is being written. Power off the *host's* USB
> autosuspend and put the goggles on mains/charged first. The vendor's own UI says the same
> thing: *"An installation is active. Keep USB and power connected; wait for the installer
> result before another device action."* (`vs/app.js:101`).

**Class 2 — the plugin store. Not a brick risk.**
Corrupting a plugin can at worst stop the Core/UI from starting and force a recovery. Say so
plainly so the operator does not refuse to run §6 out of fear of bricking: §6 never touches
`/system`, `/vendor`, `/blackbox/upgrade`, or the sys_perf log dir, and every mutant is copied
from a pristine backup that is restored immediately.

### 8.2 Specific don'ts

1. **Do not write any file matching `ktop.log.*` into `/blackbox/system/sys_perf/<flight>/`.**
   That path *is* root code execution (F19 §3). A stray `ktop.log.999999;…` re-fires at the
   next compression and runs whatever is at `/tmp/v` — as root, detached, with no TTY. If
   `/tmp/v` is stale or half-written, that is unreviewed root code.
2. **Do not delete `/tmp/g3-stock-bootstrap.owner`.** It is the token the removal branch
   compares against (`mac-helpers 0x002c5f64`–`0x002c5f85`: `; if [ "$(cat <owner>
   2>/dev/null)" = <token> ]; then rm -f -- …; rmdir …; fi`). If it is gone, that branch
   declines to clean up, so `g3-bootstrap-*` / `g3-removal-*` files stay behind — and
   the leftovers are then in the paths the guard scripts audit. INFERRED consequence: the
   next attempt fails its own preconditions rather than bricking anything.
3. **Do not `cat >` an existing script.** Always `cp` a backup first and write a new name.
4. **Do not run `g3-removal-*` or any `trap`-bearing script by hand.** `trap - EXIT`
   (`0x002573a9`) means the script deliberately disarms its own cleanup before detaching.
5. **Do not enable diagnostic access and leave it on.** `transport.access.active`
   (`vs/app.js:292`) is a live privileged channel to the PC; end it before any install
   (`vs/app.js:2868` requires exactly that).
6. **Do not reboot mid-run.** `/tmp` is tmpfs (verify in A3) and the `/tmp/v` + owner token are
   the only copies of the bootstrap.

### 8.3 Standing constraints from `_common.md`

Own device only; read-only against the local files in this repo; no `.exe` execution; no
effect on the target site. Warranty is void once g3 has rooted the unit — that has already
happened by the time this checklist applies.

---

## 9. Outcome → consequence for the project

Read the §5 F/E results into this table. It is the reason the lane exists.

| Outcome | Consequence |
|---|---|
| **`VARTD001` on device, key is a constant in the Core** (E1 = ciphertext, M8 = key found) | Best outcome. The seal is real but extractable: the project can author plugins, encrypt them itself, and install them over `dji`/DCS or any root channel. `g3ctl` gains a `plugin-pack` subcommand and no account is needed. |
| **`VARTD001` on device, no constant key** (E1 = ciphertext, M8 = nothing) | The seal holds. The key is per-install/device-derived, so the project cannot mint plugins. Options: (i) ship without plugin support; (ii) treat the Core as the target to analyse (a months-long RE effort); (iii) reconsider the whole "replace g3" goal for plugins specifically. **This is the branch that should be escalated to the owner before any further plugin work.** |
| **ELF or script on device** (E1 = plaintext) | F19 §8 stands: the seal is server-side only. Anyone with root writes and loads plugins; the marketplace's "sealed" language is a delivery gate, not a device control. The project's plugin path is straightforward and signed-plugin capability is not required. |
| **Loader is a Rust binary containing `ed25519`/`verify`** (F0) | A signature path exists; §6 M5/M6 must find what it covers. Note the publisher ships a *signed index* — if the device verifies that index, plugin ids and payload hashes are bound by g3's key and the only path is M8. |
| **No loader found; plugins compiled into the Core** | Plugins are not a unit at all on this firmware. Everything in `vs/` about releases/installs is a delivery mechanism for Core updates. Rebuild strategy changes: the project targets the Core, not plugins. |
| **`webui` plugin exposes a local HTTP API** (E3) | Major strategic find: a replacement client can drive the Core directly over loopback (or further out if the socket is reachable over USB-net), with no relay and no account. This may be worth more than the plugin answer itself. |
| **Plugin id bound in a signed index** (M1/M6 reject) | Hand-placed files are insufficient; any tooling must forge the index, which returns to M8. |

Cross-lane handoffs created by this lane:
- **lane 06** — the two `getprop` values and `/system/etc/sys_perf_common.conf` (A2/A5) turn
  its whole allowlist table from UNKNOWN to SPECIFIED, and the model id is `e3t_zv902`
  (`vs/app.js:682`, `0x0025550b`). Independently of any device, lane 06 can already mark its
  build allowlist as `{38460, v01.00.1600, 01.00.1600}` on the authority of
  `vs/app.js:2486-2490` — a shipped client-side gate, so SPECIFIED as *what the client accepts*,
  INFERRED as *what the device reports*.
- **lane 01** — the DCS file names and the `key-wrap` exchange from §5 H are the concrete
  frames its state machine is missing.
- **lane 04** — §5 C is the empirical ground truth for its static reconstruction.
- **lane 09** — the `stock.*` primitive set (`0x002526d3`–`0x00252b8b`) and the confirmed
  on-device paths give `g3ctl` its real constants; `g3ctl/PROTOCOL.md` should be filled
  from §2.1.
- **F19** — §2.3 amends its §8 conclusion: the on-device seal is **more likely** than "absence
  of evidence" suggested, because the publisher ships ciphertext plus a signed index and the
  companion provably holds neither.

---

## 10. UNTESTED index (everything this document asserts that a device must confirm)

1. That any of the §2.1 paths still exist after a completed install.
2. `/tmp` being tmpfs.
3. Whether `adbd` exists / USB debugging is reachable.
4. The plugin store location and layout (D1).
5. Which process is the loader (D2–D4).
6. The on-device plugin package format and the answer to Q1 (E1).
7. The on-device ABI, if native (E2).
8. Whether the `webui` plugin binds a listening socket (E3).
9. Whether anything is signature- or key-verified on device, and what (F0–F2, M0–M8).
10. Whether `g3_evidence.json` is signed by the device (G).
11. The `sys_perf` daemon's unquoted interpolation — F19 §3's last INFERRED hop (§7 E15).
12. The host-side `.g3part` staging claim (§8.1) — INFERRED from three-stage staging and
    the suffix literal, not observed.
