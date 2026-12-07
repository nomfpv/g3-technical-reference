# Lane 06 — Target gating matrix

Status: **complete** (static). All operative constants recovered; a small number of
runtime-provided strings are marked UNKNOWN with the exact on-device command to obtain them.

reference: `g3-downloads/g3Companion-Windows-x64.exe`
(3,171,840 bytes, sha256 `cf0131318059b00595ccf8ce1697e7c3324364e2013e0cf8a3a66efc6b7ea764`).

---

## 0. Correction: the gating code is not in the outer `.text`

`_common.md` established "IDB has zero data xrefs; capstone sweep of outer `.text` found no
RIP refs to `0x140250000`–`0x140260000` / `0x14020A000`–`0x14020C000`". That is because the
outer PE contains an **embedded second PE** which owns all of these strings:

| property | value |
|---|---|
| embedded image | `findings/bin/embedded-runtime.exe` |
| size | 2,531,840 bytes |
| start in outer file | outer offset **`0x50553`** |
| image base | `0x140000000` |
| sections | `.text 0x140001000` (vsize `0x197894`), `.rdata 0x140199000` (vsize `0xBE6FA`), `.data 0x140258000`, `.pdata 0x14025D000`, `.fptable`, `.reloc` |

Offset conversion used throughout this report:

```
inner file offset = outer file offset − 0x50553
VA (.rdata)       = 0x140199000 + (inner offset − 0x197E00)   == inner offset + 0x14001A200
```

Verified on every evidence offset from `lane06-gating.md` (all bytes match):

| string | brief outer off | inner VA |
|---|---|---|
| `/system/build.prop` | `0x00257a83` | `0x140208730` |
| `/system/etc/sys_perf_common.conf` | `0x00257a9b` | `0x140208748` |
| `emmc_index` | `0x00257ac3` | `0x140208770` |
| `ro.build.version.incremental` | `0x00257af3` | `0x1402087a0` |
| `Stock build differs from the observed target.` | `0x00257b13` | `0x1402087c0` |
| `ro.product.device` | `0x00257b43` | `0x1402087f0` |
| `Unsupported stock Android build.` | `0x00257b5b` | `0x140208808` |
| `Unsupported sys_perf configuration.` | `0x00257c1b` | `0x1402088c8` |
| `Invalid active flight index.` | `0x00257c43` | `0x1402088f0` |
| `Unsupported stock bootstrap profile or metadata.` | `0x002579db` | `0x140208688` |
| `Invalid stock identity request.` | `0x00257d63` | `0x140208a10` |
| `Invalid stock hardware property.` | `0x00257d83` | `0x140208a30` |
| `Invalid stock firmware property.` | `0x00257dfb` | `0x140208aa8` |
| prop alphabet `a-zA-Z0-9_.-` | `0x00257db3` | `0x140208a60` |
| `0123456789` | `0x00257e23` | `0x140208ad0` |

The outer image is a loader/host layer only. Everything below is from the embedded image;
"VA" always means embedded-image VA.

Reproduction helpers (already in the tree): `work/lane06/xrefs-inner.tsv` (11,141 RIP-relative
data refs), `work/lane06/funcs_inner.py <VA…>` (`.pdata` lookup), `work/lane06/disrange.py START END`
(annotated capstone).

---

## 1. Gate chain, in execution order

Launch request (`stock.bootstrap.launch`) → envelope `0x14012cf90` → identity read `0x1401404ec`
→ prepare `0x14015096c` → generated launcher script executed on device.

Every check uses the same idiom `0x14012a8a8(condition, message)`: on `condition == false` it
constructs a `std::string` from the literal and calls `0x1401674d4(&string, &typeinfo@0x1402558a0)`
followed by `int3` (i.e. **C++ `throw`**). Consequences, both SPECIFIED from the code shape:

* **Fail-closed and first-error-wins** — the thrown exception abandons the rest of the routine,
  so only the first failing condition's message is ever produced.
* **Nothing is dispatched** on any throw; the envelope handler converts the exception into an
  error response and still reports `dispatch` (values `not-dispatched` / `preparation-incomplete`
  / `dispatched`, selected at `0x14012e57f`–`0x14012e5b6` from the status dword returned by
  `0x1401404ec`, where `0` = not-dispatched, `1` = preparation-incomplete, `2` = dispatched).

| # | function | condition | message on failure |
|---|---|---|---|
| A | `0x140154b5c` at `0x14012e556` (launch envelope) | request carries an *idle* USB channel | `stock launch requires an idle USB channel` (`0x140203398`) |
| B | `0x140154b5c` at `0x14012e556` | profile fields valid (§3) | `unsupported stock bootstrap profile` (`0x140203418`) |
| C | `0x140131c7c` at `0x14012e403` | `launch` object has exactly 5 members (`cmp rax,5`) | `invalid stock bootstrap envelope` (`0x1402033d0`) |
| D | `0x14014fdd4` (`0x14015008e`) | DCS read request for `vbb.json` written | `DCS return route was not written.` (`0x1402086c0`) |
| E | `0x14014fdd4` (`0x140150531`–`0x1401505e0`) | observed props well-formed (§4) | `Invalid stock hardware property.` / `Invalid stock firmware property.` |
| F | `0x14014fdd4` (`0x14015061f`) | physical USB target unchanged after the read | `Physical USB target changed after stock identity read.` (`0x140208ae0`) |
| G | `0x14014fdd4` (`0x14014fe18`–`0x14014fe68`, error return `0x1401507f5`/`0x140150846`) | declared `production_sn` length 1..32 and chars `A–Z`/`0–9`; other request-shape failures share this exit | `Invalid stock identity request.` (`0x140208a10`) |
| H | `0x14015096c` (`0x1401509c9`) | profile valid again (defence in depth) | `Unsupported stock bootstrap profile or metadata.` (`0x140208688`) |
| I | `0x14015096c` (`0x1401509d6`–`0x1401509fe`) | four metadata slots non-zero at `+0x38/+0x78/+0xb8/+0xf8` | same as H |
| J | `0x14015096c` (`0x140150b03`, `0x140150b7a`) | DCS route + return route written | `DCS route was not written.` / `DCS return route was not written.` |
| K | `0x14015096c` (`0x140151264`) | observed `ro.product.device` == declared hardware **and** observed `ro.build.version.incremental` == declared firmware (or declared firmware == `all`) | `Stock build differs from the observed target.` (`0x1402087c0`) |
| L | `0x14015096c` (`0x1401512ae` → `0x1401541a8`) | (observed device, observed build) ∈ compiled allowlist (§2) | `Unsupported stock Android build.` (`0x140208808`) |
| M | `0x14015096c` (`0x1401513f7`) | device sys_perf config matches all six required pairs (§5) | `Unsupported sys_perf configuration.` (`0x1402088c8`) |
| N | `0x14015096c` (`0x1401514a4`) | `emmc_index` content is exactly one char `0`–`3` | `Invalid active flight index.` (`0x1402088f0`) |
| O | generated script on device | see §7 (root, props re-read via `getprop`, flight guard, mount flags, sha256 of launcher) | shell `exit 3` (silent, no message) |

The observed props are read *from the device* over DCS: `0x140150ed0`–`0x140150f30` builds four
(remote-name, device-path) read pairs, so e.g. `vbb.json` ⇒ `/system/build.prop`,
`vbc.json` ⇒ `/system/etc/sys_perf_common.conf`, `vbi.json` ⇒ `/blackbox/system/sys_perf/emmc_index`,
`vbl.json` ⇒ `/tmp/latest_flight_system_path`. Parsing of the returned text is `0x14014f468`
(`Invalid stock configuration text.` / `Ambiguous stock configuration property.` /
`Required stock configuration property is missing.`).

---

## 2. Compiled allowlist — accepted (device, build) pairs (SPECIFIED)

`0x1401541a8(rcx = ro.product.device value, rdx = ro.build.version.incremental value) -> bool`,
called from the gate at `0x1401512ae` with the **observed** (not the declared) values.

The function compares byte constants directly, so the values are exact:

| device (9 chars) | build (5 chars) | proof |
|---|---|---|
| `e3t_zv902` | `29020` | `0x1401541d4` `movabs r10, 0x3039767a5f743365` (`"e3t_zv90"`), `0x1401541e8` `lea eax,[rbx-6]` with `ebx=0x38` ⇒ 9th char `'2'`; `0x140154211` `sub r9d,0x32303932` (`"2902"`), `0x14015421f` `sub r9d,r11d` with `r11=0x30` ⇒ `'0'` |
| `e3t_zv902` | `35808` | `0x140154242` `sub r9d,0x30383533` (`"3580"`), `0x140154250` `sub r9d,ebx` ⇒ `'8'` |
| `e3t_zv902` | `38460` | `0x140154273` `sub r9d,0x36343833` (`"3846"`), `0x140154281` `sub r9d,r11d` ⇒ `'0'` |
| `e3t_zv300` | `35808` | `0x1401542a0` `movabs rax,0x3033767a5f743365` (`"e3t_zv30"`), `0x1401542b4` `movzx eax,r11b` ⇒ 9th char `'0'`; build branch `0x1401542d6`/`0x1401542e2` (`"3580"`+`'8'`) |

So exactly **two** product devices and **four** (device, build) combinations are accepted:
`e3t_zv902` with builds `29020`, `35808`, `38460`; `e3t_zv300` with build `35808` only.

Cross-checks: the same two device strings are re-tested in the profile validator
(`0x140154bdc`/`0x140154c14`, `"all"` branch), and `findings/bin/win.strings.txt` /
`work/lane02/rt.strings.txt` contain `e3t_zv90`, `e3t_zv30` as plain literals
(e.g. outer `0x001a3b29`, `0x001a3bf5`). The MAC builds contain **no** `e3t` strings
(`mac-main.strings.txt`, `mac-helpers.strings.txt`), i.e. this gate is Windows/runtime only.

`zv902 gl Ver.` (`0x1402061b8`, used at `0x140148da9`) is *not* a gate: it is only used to build a
fixed global name string at `0x14025acf0`–`0x14025ad10` (named kernel object). It does confirm the
`zv902` board family the codenames belong to.

### Value-format gates (independent of the allowlist) — `0x14014fdd4`

* `ro.product.device`: length **1..64** (`0x140150539` `lea rax,[rdx-1]; cmp rax,0x3f; ja fail`) and
  every char ∈ `a-zA-Z0-9_.-` (`0x140150565`, `strspn`-style call `0x14011851c`) else
  `Invalid stock hardware property.`
* `ro.build.version.incremental`: length **1..10** (`0x140150593` `cmp rax,9; ja fail`) and every char
  ∈ `0–9` (`0x1401505bf`) else `Invalid stock firmware property.`

---

## 3. Relay-declared profile requirements (SPECIFIED)

The `stock.bootstrap.launch` request is a 5-field object decoded into a 0x20-stride struct
(`session_id` → `[rsp+0x2d0]`, `production_sn` → `+0x20`, `hardware` → `+0x40`,
`firmware` → `+0x60`, `launcher_sha256` → `+0x80`; assignment sites `0x14012e42f` (session_id),
`0x14012e484` (production_sn), `0x14012e51d` (firmware), `0x14012e53d` (launcher_sha256);
`hardware` at `+0x40` is SPECIFIED by the validator comparing it against the device codenames).
Validator `0x140154b5c`:

| field | constraint | proof |
|---|---|---|
| `session_id` (+0x00) | exactly **32** chars, all ∈ `0123456789abcdef` | `0x140154c8a` `edx=0x20` → `0x14014f048` |
| `production_sn` (+0x20) | length **1..32**, chars `A–Z` or `0–9` | `0x140154c33`–`0x140154c83` (`al<0x41`, `al>0x5a`, `al-'0'>9` ⇒ reject) |
| `hardware` (+0x40) | must equal `e3t_zv902` or `e3t_zv300` when `firmware == "all"`; otherwise the pair (`hardware`,`firmware`) must be in the §2 allowlist | `0x140154b7c`, `0x140154bdc`/`0x140154c14` |
| `firmware` (+0x60) | allowlisted build (§2) or the literal `all` (`0x140208608`) | `0x140154ba7`–`0x140154bbc` (`"al"`+`'l'`) |
| `launcher_sha256` (+0x80) | exactly **64** chars, all ∈ `0123456789abcdef` | `0x140154c9d` `edx=0x40` → `0x14014f048` |

`production_sn` is format-checked twice: here, and again while the request is decoded
(`0x14014fe18`–`0x14014fe68`; same 1..32 / `A–Z`,`0–9` rule, error `Invalid stock identity request.`).

`0x14014f048(s, n)` = `s.size() == n && strspn(s, "0123456789abcdef") == n`
(`0x14014f04c`–`0x14014f082`). Breakdown of the `"all"` path: `all` is a *device-family*
wildcard — it skips the exact-build equality check (gate K) **but not** the allowlist (gate L),
so the observed build must still be one of the §2 builds for that device.

Additionally `0x14015096c` requires four qwords of the identity struct to be non-zero, at offsets
`+0x38`, `+0x78`, `+0xb8`, `+0xf8` (0x40 apart). `+0x38` and `+0x78` are the size fields of the
`production_sn` (+0x20) and `firmware` (+0x60) strings; the slots covering `+0xa0` and `+0xe0`
are **UNKNOWN by name**. Behaviour is SPECIFIED regardless: any zero ⇒
`Unsupported stock bootstrap profile or metadata.`

---

## 4. Comparison order inside prepare `0x14015096c`

```
0x1401509c9  profile valid?                                -> H
0x1401509d6  metadata[+0x38,+0x78,+0xb8,+0xf8] != 0?       -> H
0x140150b03  DCS route written?                            -> "DCS route was not written."
0x140150b7a  DCS return route written?                     -> "DCS return route was not written."
0x14015111e  read vbb.json   -> build.prop text  [rsp+0x610]
0x14015113e  read vbc.json   -> sys_perf text    [rsp+0x690]
0x140151159  read vbi.json   -> emmc_index text  [rsp+0x188]
0x140151180  property "ro.build.version.incremental" -> observed build  [rsp+0x9b0]
0x1401511dd  property "ro.product.device"           -> observed device [rsp+0x990]
0x140151224  observed device == profile.hardware            -> K
0x140151234  profile.firmware == "all"  ||  observed build == profile.firmware  -> K
0x1401512ae  allowlist(observed device, observed build)     -> L
0x1401513c6  for each required sys_perf pair: device conf[key] == value   -> M
0x14015144f  emmc_index: size==1 and first byte in '0'..'3' -> N
0x1401514a9  build launcher script, dispatch
```

Note the direction of gate M: the *device's* `/system/etc/sys_perf_common.conf` must already contain
the six expected pairs; a differing value fails the launch.

---

## 5. `sys_perf_common.conf` — required pairs (SPECIFIED)

Six pairs are built at `0x1401512c1`–`0x140151363` by `0x14014a930(&slot, key, value)` and then
compared one by one against the device file text (`0x1401513c6`–`0x140151420`). Byte-level proof of
each value (recorded directly from the embedded image):

| key | value | key VA | value VA |
|---|---|---|---|
| `enable` | `1` | `0x140208830` | `0x14020882c` |
| `log_path` | `/blackbox/system/sys_perf` | `0x140208858` | `0x140208838` |
| `log_flights_num` | `4` | `0x140208868` | `0x140208864` |
| `log_slices_num` | `8` | `0x140208880` | `0x140208878` |
| `compress_threshold` | `3` | `0x140208898` | `0x140208890` |
| `log_rollback_period` | `60` | `0x1402088b0` | `0x1402088ac` |

The `.rdata` layout is key/value interleaved in a slightly scrambled order (e.g. `'8'` sits
directly behind `log_flights_num`), so the table above is derived from the **register operands**
of the six `0x14014a930` calls, not from memory adjacency. `log_rollback_period = 60` is therefore
*recovered*, not UNKNOWN.

**Scope correction to the brief:** there is no writer. The path `/system/etc/sys_perf_common.conf`
(`0x140208748`) has exactly one reference in the whole embedded image (`0x140150f4c`), and that
reference is the *read* side of the `vbc.json` pair. The companion never creates or edits
`sys_perf_common.conf`; it refuses devices whose existing file deviates
(`Unsupported sys_perf configuration.`). (SPECIFIED for this binary; INFERRED that no other
component writes it.)

---

## 6. Active flight index

* Source: `/blackbox/system/sys_perf/emmc_index` (read as `vbi.json`).
* Whitespace-trimmed (`0x1401542f4` trims `" \r\n\t"`), then **length must be 1** and the single
  byte must satisfy `'0' <= c <= '3'` (`0x14015144f`–`0x140151498`); anything else ⇒
  `Invalid active flight index.`
* The same value is re-checked on device inside the generated script (§7): `case "$flight" in
  0|1|2|3) ;; *) exit 3 ;; esac` plus equality with the value the companion read.

---

## 7. The on-device second gate: generated launcher script (SPECIFIED text)

`0x14014e12c` assembles a shell program and `0x140151c5d` dispatches it. The literals and the
concatenation order are recoverable exactly; `<...>` marks the values inserted at runtime
(`0x14014f8c4`, a shell-quoting helper that fails with `Invalid bootstrap shell text.`).

```
#!/system/bin/sh
set -eu
umask 077
[ "$(cat '<OWNER>')" = '<TOKEN>' ] || exit 3           # <OWNER> = /tmp/g3-stock-bootstrap.owner
mkdir -m 700 '<DIR>' || exit 0                        # existing staging dir => silent no-op
trap '<TRAP>' EXIT
[ "$(id -u)" = 0 ] || exit 3
[ "$(getprop ro.product.device)" = '<HARDWARE>' ] || exit 3
[ "$(getprop ro.build.version.incremental)" = '<FIRMWARE>' ] || exit 3
# begin full log guard
flight=$(cat /blackbox/system/sys_perf/emmc_index) || exit 3
case "$flight" in 0|1|2|3) ;; *) exit 3 ;; esac
[ "$flight" = '<FLIGHT>' ] || exit 3
[ -e /blackbox/system/sys_perf/cur_flight_is_"$flight" ] || exit 3
[ ! -e /tmp/latest_flight_system_path ] && [ ! -L /tmp/latest_flight_system_path ] || exit 3
count=0
for f in "/blackbox/system/sys_perf/$flight/"ktop.log.*; do
 [ -e "$f" ] || continue
 [ -f "$f" ] && [ ! -L "$f" ] || exit 3
 count=$((count+1)); [ "$count" -le 256 ] || exit 3
 case "$f" in '<PATTERN>') continue ;; esac
 n=${f##*/}; n=${n#ktop.log.}; archived=0
 case "$n" in *.tar.gz) n=${n%.tar.gz}; archived=1 ;; esac
 case "$n" in ''|*[!0-9]*) exit 3 ;; esac
 [ "${#n}" -le 10 ] || exit 3
 [ "$archived" = 0 ] || continue
 case "$n" in 1000000|1000001|1000002) continue ;; esac
 [ "$n" -lt 999999 ] || exit 3
done
# end full log guard
for m in /system /vendor; do
 /system/xbin/busybox awk -v m="$m" '$2==m {n++; if ($4 ~ /(^|,)ro(,|$)/ && $4 !~ /(^|,)rw(,|$)/) r++} END {exit !(n==1 && r==1)}' /proc/mounts || exit 3
done
h=$(/system/xbin/busybox sha256sum '<PATH>') || exit 3
[ "${h%% *}" = '<SHA256>' ] || exit 3
nohup /system/bin/sh -c '<PAYLOAD>' </dev/null >/dev/null 2>&1 &
trap - EXIT
```

Fragment VAs, in concatenation order (evidence for the reconstruction):

`0x1402085d8` header, `0x1402085cc` `)" = `, `0x1402085b0` ` ] || exit 3\nmkdir -m 700 `,
`0x140208598` ` || exit 0\ntrap `, `0x140208550` ` EXIT\n[ "$(id -u)" = 0 ] || exit 3\n[ "$(getprop ro.product.device)" = `,
`0x140208510` ` ] || exit 3\n[ "$(getprop ro.build.version.incremental)" = `,
`0x140208470` ` ] || exit 3\n# begin full log guard\n…`, `0x1402082f0` ` ] || exit 3\n[ -e …`, 
`0x1402080b0` log-retention block, `0x140208090` `) || exit 3\n[ "${h%% *}" = `,
`0x140208068` ` ] || exit 3\nnohup /system/bin/sh -c `, `0x140208038` ` </dev/null >/dev/null 2>&1 &\ntrap - EXIT\n`
(concat sites `0x14014eba2`–`0x14014eda1`).

Consequences worth recording:

* **Every failure inside the script is `exit 3` with no message** to the host; the only
  distinguishable outcomes over the relay are "dispatched" (the script started) and silence.
  The single exception is `mkdir -m 700 … || exit 0`: if the staging directory already exists the
  script exits 0 before any identity check (idempotent re-run path).
* `<HARDWARE>`/`<FIRMWARE>` are inserted from the identity struct at `+0x40`/`+0x60`
  (= declared hardware/firmware = observed values after gate K). Because the fragment is emitted
  literally, a profile with `firmware = "all"` produces
  `[ "$(getprop ro.build.version.incremental)" = 'all' ] || exit 3`, which can never be true —
  an `"all"` profile passes the host gates (K, L) and then always dies at `exit 3` on device.
  (SPECIFIED: the literal insertion. INFERRED: the practical consequence, since no special-casing of
  `"all"` exists anywhere in `0x14014e12c` — the `all` literal `0x140208608` is referenced only at
  `0x140151234`.)
* `getprop` is used only in these two lines; the binary contains no `system/bin/getprop` path
  string (it relies on `PATH`), and no other property names are ever gated.

---

## 8. Failure matrix (message → effect)

| mismatch | message | effect |
|---|---|---|
| device/build not in §2 allowlist | `Unsupported stock Android build.` | throw, `dispatch = not-dispatched`, no script generated |
| observed device/build ≠ declared profile (and declared ≠ `all`) | `Stock build differs from the observed target.` | throw, no dispatch |
| declared firmware = `all`, device not in {`e3t_zv902`,`e3t_zv300`} | `unsupported stock bootstrap profile` (envelope) / `Unsupported stock bootstrap profile or metadata.` (prepare) | throw, no dispatch |
| malformed `session_id` / `launcher_sha256` / `production_sn` | `unsupported stock bootstrap profile` | throw |
| `ro.product.device` malformed (len ∉ 1..64 or bad char) | `Invalid stock hardware property.` | throw, before any dispatch |
| `ro.build.version.incremental` malformed (len ∉ 1..10 or non-digit) | `Invalid stock firmware property.` | throw |
| build.prop unreadable / property absent | `Invalid stock configuration text.` / `Ambiguous stock configuration property.` / `Required stock configuration property is missing.` (`0x14014f468`) | throw (fires before the format checks) |
| USB target changed during identity read | `Physical USB target changed after stock identity read.` / `Production serial changed.` / `Stock USB identity did not settle.` | throw |
| `/system/etc/sys_perf_common.conf` key missing or value different | `Unsupported sys_perf configuration.` | throw |
| `emmc_index` not a single `0`–`3` | `Invalid active flight index.` | throw |
| not root / wrong prop at exec time / flight changed / `/tmp/latest_flight_system_path` present / rw-mounted `/system` \| `/vendor` / launcher sha mismatch | *(none)* | script `exit 3`, nothing uploaded |
| staging dir already exists | *(none)* | script `exit 0` (silent no-op) |

---

## 9. UNKNOWN / runtime-only values

Everything below is data supplied at run time, not compiled constants. Command to obtain each on a
real device (root shell) is given; nothing here is guessed.

| item | where it comes from | how to observe |
|---|---|---|
| actual `ro.product.device` of the unit | device | `adb shell getprop ro.product.device` — expect `e3t_zv902` or `e3t_zv300` |
| actual `ro.build.version.incremental` | device | `adb shell getprop ro.build.version.incremental` — expect `29020`, `35808` or `38460` |
| rendered `<HARDWARE>`/`<FIRMWARE>` in the script | relay profile | equal to the two `getprop` values above (gate K) |
| `<FLIGHT>` | `emmc_index` | `adb shell cat /blackbox/system/sys_perf/emmc_index` |
| `<PATTERN>` (log-file skip pattern) | computed in `0x14014e12c` from runtime input | `adb shell ls /blackbox/system/sys_perf/*/` |
| `<OWNER>`/`<TOKEN>`/`<TRAP>`/`<DIR>` | runtime (`/tmp/g3-stock-bootstrap.owner` is the owner file, `0x140207a20`) | `adb shell ls -l /tmp/g3-stock-bootstrap.*` |
| `<PATH>` / `<SHA256>` | staged launcher + expected digest (INFERRED = profile `launcher_sha256`, the only 64-hex value in the profile) | `adb shell ls -l /data/local/tmp/ /tmp` during a launch |
| `<PAYLOAD>` | `nohup /system/bin/sh -c '<payload>'` — path of the staged bootstrap script | as above |
| names of metadata slots `+0xa0` / `+0xe0` in the identity struct | static gap | not required for gating; any zero ⇒ metadata error |
| relay-side source of `hardware`/`firmware`/`session_id`/`launcher_sha256` | server | out of scope of this lane (see lanes 03/04/07) |

---

## 10. Notes for other lanes

* Lane 02/05 (USB): the companion drives `USB\VID_2CA3&PID_0020` (UTF-16 registry path at
  `0x140202db8`) and refuses to act unless the channel is idle *and* the physical target is
  unchanged across the identity read — the anti-race checks are real, not cosmetic.
* Lane 04 (script): the generated launcher in §7 is the same program lane 04 reconstructed from
  the outer string region; the fragments in §7 are its authoritative source text, including the
  `1000000|1000001|1000002` retention exemptions and the 256-file cap.
* Lane 10 (on-device): the sys_perf expectations in §5 plus the `/proc/mounts` `ro`-flag check and
  `cur_flight_is_<n>` marker are the device-side preconditions a real unit must satisfy.
