# Lane 04 — the bootstrap script, reassembled

**Analysed file:** `findings/bin/embedded-runtime.exe` (the real app; carved from the
launcher at file `0x50553`, sha256 `484c3935…a89774`)
**reference DB:** `X:\g3\components\embedded_50553.exe`, instance `560ce35138d7`
**Function:** `sub_14014E12C`, VA `0x14014E12C`–`0x14014F047`, **3,867 bytes**, 22 callees

**Grade:** SPECIFIED for every fragment (verbatim, offset cited). INFERRED for the
fragment *ordering* inside the two `<FILL>` slots and for who executes the file.

Lane 04 was assigned to a sub-worker; it died on a provider error and the parent
recovered it directly from the app IDB. The result is better than the brief asked for:
the script is not one blob to be re-joined from ragged fragments, it is **33 literal
fragments with a single consumer**, xref-ordered.

---

## 1. The 33 fragments, in consumer order

recorded with `idautils.XrefsTo(ea, XREF_ALL)` filtered to call sites inside
`0x14014E12C..0x14014F047`, sorted by xref address. Reproduction: `work/step10_script.py`
→ `work/step10_out.json`.

| # | xref | string VA | len | literal |
|---|---|---|---|---|
| 00 | `0x14014E17C` | `0x140207E1C` | 6 | `/tmp/v` |
| 01 | `0x14014E190` | `0x140207E24` | 5 | `.once` |
| 02 | `0x14014E2AF` | `0x1402079E8` | 22 | `/data/export/exported/` |
| 03 | `0x14014E2B6` | `0x140207E30` | 19 | `/data/export/exist/` |
| 04 | `0x14014E2CA` | `0x1402079D0` | 22 | `/data/export/imported/` |
| 05 | `0x14014E39D` | `0x140207E48` | 18 | `/blackbox/upgrade/` |
| 06 | `0x14014E494` | `0x140207E60` | 8 | `rm -f --` |
| 07 | `0x14014E49F` | `0x14014E4A4` | 8 | `rm -f --` |
| 08 | `0x14014E521` | `0x140207E88` | 8 | `; rmdir ` |
| 09 | `0x14014E532` | `0x140207E70` | 17 | ` 2>/dev/null \|\| :` |
| 10 | `0x14014E592` | `0x140207A20` | 32 | `/tmp/g3-stock-bootstrap.owner` |
| 11 | `0x14014E602` | `0x140207ED0` | 14 | `; if [ "$(cat ` |
| 12 | `0x14014E616` | `0x140207EB8` | 17 | ` 2>/dev/null)" = ` |
| 13 | `0x14014E63E` | `0x140207EA0` | 18 | ` ]; then rm -f -- ` |
| 14 | `0x14014E795` | `0x140202D30` | 10 | `.g3part` |
| 15 | `0x14014E7BC` | `0x140207EE8` | 37 | `/blackbox/upgrade/g3-upload-launch` |
| 16 | `0x14014E7D7` | `0x140207F10` | 20 | `g3-upload-capsule` |
| 17 | `0x14014E804` | `0x140207F28` | 17 | `g3-upload-core` |
| 18 | `0x14014E866` | `0x140208030` | 5 | `trap ` |
| 19 | `0x14014E87A` | `0x140207F40` | 239 | ` EXIT; echo $$ > /acct/tasks \|\| exit 3; … /system/bin/sh ` |
| 20 | `0x14014E9E3` | `0x140207A00` | 26 | `/blackbox/system/sys_perf/` |
| 21 | `0x14014EBA2` | `0x1402085D8` | 44 | `#!/system/bin/sh\nset -eu\numask 077\n[ "$(cat ` |
| 22 | `0x14014EBB6` | `0x1402085CC` | 5 | `)" = ` |
| 23 | `0x14014EBE1` | `0x1402085B0` | 26 | ` ] \|\| exit 3\nmkdir -m 700 ` |
| 24 | `0x14014EC0D` | `0x140208598` | 16 | ` \|\| exit 0\ntrap ` |
| 25 | `0x14014EC39` | `0x140208550` | 70 | ` EXIT\n[ "$(id -u)" = 0 ] \|\| exit 3\n[ "$(getprop ro.product.device)" = ` |
| 26 | `0x14014EC68` | `0x140208510` | 59 | ` ] \|\| exit 3\n[ "$(getprop ro.build.version.incremental)" = ` |
| 27 | `0x14014EC9A` | `0x140208470` | 159 | ` ] \|\| exit 3\n# begin full log guard\nflight=$(cat /blackbox/system/sys_perf/emmc_index) …` |
| 28 | `0x14014ECCC` | `0x1402082F0` | 372 | ` ] \|\| exit 3\n[ -e …cur_flight_is_"$flight" ] …for f in …` |
| 29 | `0x14014ECFE` | `0x1402080B0` | 561 | `) continue ;; esac\n n=${f##*/}; … sha256sum ` |
| 30 | `0x14014ED32` | `0x140208090` | 27 | `) \|\| exit 3\n[ "${h%% *}" = ` |
| 31 | `0x14014ED63` | `0x140208068` | 37 | ` ] \|\| exit 3\nnohup /system/bin/sh -c ` |
| 32 | `0x14014ED91` | `0x140208038` | 42 | ` </dev/null >/dev/null 2>&1 &\ntrap - EXIT` |

Two strings are **code-adjacent literals inside `.text`**, not `.rdata`:
`0x14014E4A4` and `0x14014E4A4`-series are inline immediates. Everything else sits in
`.rdata` at `0x14020xxxx`.

---

## 2. Reassembled launcher script

Interpolating the fragments in order with the `<SLOT>` values the function fills at
runtime. Line breaks and indentation are from the embedded `\n` sequences; `<SLOT>`
marks a runtime-substituted value.

```sh
#!/system/bin/sh
set -eu
umask 077
[ "$(cat /tmp/g3-stock-bootstrap.owner)" = <OWNER_TOKEN> ] || exit 3
mkdir -m 700 /tmp/v || exit 0
trap <CLEANUP_COMMANDS> EXIT
[ "$(id -u)" = 0 ] || exit 3
[ "$(getprop ro.product.device)" = <DEVICE> ] || exit 3
[ "$(getprop ro.build.version.incremental)" = <INCREMENTAL> ] || exit 3
# begin full log guard
flight=$(cat /blackbox/system/sys_perf/emmc_index) || exit 3
case "$flight" in 0|1|2|3) ;; *) exit 3 ;; esac
[ "$flight" = <FLIGHT> ] || exit 3
[ -e /blackbox/system/sys_perf/cur_flight_is_"$flight" ] || exit 3
[ ! -e /tmp/latest_flight_system_path ] && [ ! -L /tmp/latest_flight_system_path ] || exit 3
count=0
for f in "/blackbox/system/sys_perf/$flight/"ktop.log.*; do
 [ -e "$f" ] || continue
 [ -f "$f" ] && [ ! -L "$f" ] || exit 3
 count=$((count+1)); [ "$count" -le 256 ] || exit 3
 case "$f" in <INJECTION_LITERAL>) continue ;; esac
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
h=$(/system/xbin/busybox sha256sum <BUNDLE_PATH>) || exit 3
[ "${h%% *}" = <BUNDLE_SHA256> ] || exit 3
nohup /system/bin/sh -c <PAYLOAD> </dev/null >/dev/null 2>&1 &
trap - EXIT
```

### 2.1 The `<CLEANUP_COMMANDS>` slot (fragments 06–09, 11–14)

Built as a compositional list, not a single literal:

```
rm -f -- <TARGET> 2>/dev/null || :
; rmdir <DIR> 2>/dev/null || :
; if [ "$(cat /tmp/g3-stock-bootstrap.owner 2>/dev/null)" = <OWNER_TOKEN> ]; then rm -f -- /tmp/g3-stock-bootstrap.owner; fi
```

The `|| :` on every clause is deliberate — an `EXIT` trap must never fail the script.
The owner-file conditional means **only the process that wrote the owner file may delete
it**, so a second concurrent launch cannot tear down the first one's state.

The `.g3part` suffix (`0x140202D30`) is the partial-upload marker: a bundle is written
as `name.g3part` and renamed only after the sha256 check, which is how a half-written
file can never be executed.

### 2.2 The `<PAYLOAD>` slot (fragment 19 + `0x140208928`)

```
 EXIT; echo $$ > /acct/tasks || exit 3; echo $$ > /dev/cpuctl/tasks || exit 3; /system/xbin/busybox awk -F: '$2=="cpu" && $3=="/" {c++} $2=="cpuacct" && $3=="/" {a++} END {exit !(c==1 && a==1)}' /proc/self/cgroup || exit 3; /system/bin/sh <INJECTION_LITERAL>
```

where `<INJECTION_LITERAL>` at VA `0x140208928` (outer file `0x00257C7B`) is:

```
ktop.log.999999;x=${PATH:0:1};sh ${x}tmp${x}v
```

and the fallback variant at `0x140208918` (outer `0x00257C6B`) is:

```
;# .999999
```

Evaluated as a command line by the trailing `/system/bin/sh`:

```sh
ktop.log.999999                  # command not found; harmless noise
;
x=${PATH:0:1}                    # PATH starts with '/', so x='/'
;
sh ${x}tmp${x}v                  # sh /tmp/v
;
# .999999  -> or the fallback's ';#' comment eats the remainder
```

`${PATH:0:1}` exists **only** to avoid a literal `/` in the string, so the payload
survives being embedded in a path segment. Fragment 19 in full is a cgroup-pinning guard:
it writes its own PID into both `/acct/tasks` and `/dev/cpuctl/tasks` and asserts via
`awk` that `/proc/self/cgroup` has exactly one `cpu` and one `cpuacct` root entry — the
standard Android way to escape the daemon's CPU cgroup so the child is not throttled or
killed with its parent.

---

## 3. What the script proves and what it does not

### SPECIFIED
- The script is **built at runtime from 33 literals** by `sub_14014E12C`. There is no
  embedded archive to unpack — that is why the earlier tar/gzip sweep found nothing.
- `/tmp/v` is the **real installer payload**, pushed separately, and `/tmp/v` is what the
  launcher ultimately runs.
- The launcher is **single-use**: an `.once` marker (`0x140207E24`) plus the
  `g3-stock-bootstrap.owner` handshake prevent re-execution.
- Verification is **two-layer**: sha256 of the bundle (script, `busybox sha256sum`) and
  MD5 at the DCS transfer layer (see lane 01).
- Target gating is **exact-match** on `ro.product.device` and
  `ro.build.version.incremental`, plus `flight ∈ {0,1,2,3}` and a `cur_flight_is_N`
  marker file.
- `/system` and `/vendor` must both be **read-only** with exactly one mount entry each —
  the script refuses to run on an already-modified system.
- Everything after the sha256 check is fire-and-forget:
  `nohup … </dev/null >/dev/null 2>&1 &` then `trap - EXIT`.

### INFERRED (needs hardware — lane 10)
- Which DJI daemon turns a filename in `/blackbox/system/sys_perf/<flight>/` into a shell
  command. The `case "$f" in <INJECTION_LITERAL>) continue ;; esac` guard in the launcher
  indicates the app *knows* that directory is dangerous and defends against its own
  injection appearing there — strong evidence the vector is the **log-rotation daemon**
  interpolating `$f` unquoted, not the upgrade daemon.
- The exact `<OWNER_TOKEN>`, `<DEVICE>`, `<INCREMENTAL>`, `<FLIGHT>` and `<BUNDLE_SHA256>`
  values are computed at runtime and never stored as literals. `<DEVICE>` should be
  `ZV902`-family per `sub_14013D578`; `<INCREMENTAL>` is read from the device, not hardcoded.
- `ZV902` — `sub_14013D578` (`0x14013D578`, 4,337 b) contains
  *"No DUSS function returned a valid matched ZV902 stock identity."* That is the goggles
  model code and the matcher key for command-role selection.

### UNTESTED
- Whether `mkdir -m 700 /tmp/v || exit 0` means "already installed, exit clean" — almost
  certainly yes, and it doubles as an idempotency guard.
- Whether the `.once` marker lives at `/tmp/v.once` (string adjacency suggests it) or is
  a separate sibling file.

---

## 4. Consequences for the replacement client

The replacement does **not** need to reproduce this script — it needs the device already
rooted by any means (including this one, once, using the stock launcher). After root, the
replacement only needs the transfer layer:

1. DCS push of a file into `/data/export/imported/` (lane 01).
2. `busybox sha256sum` verification is the device's job, not ours.
3. `duml.send` for command traffic (lane 02).

What *is* worth copying from this function, because it encodes real field failures:

- `.g3part` + rename-after-verify. Never write a target path directly.
- the `|| :` on every cleanup clause.
- the owner-file handshake so a concurrent session cannot delete another's state.
- `nohup … </dev/null >/dev/null 2>&1 &` + `trap - EXIT` for a detached child.
- re-assert identity immediately before the destructive call (`cur_flight_is_`,
  `emmc_index`), which `sub_14015096C` also does with "Active flight changed before
  dispatch."

---

## 5. Reproduction

```bash
python work/idamcp.py dbs
python work/idamcp.py pyfile work/step10_script.py > work/step10_out.json
python - <<'PY'
import json
d = json.loads(json.loads(open("work/step10_out.json").read())["result"])
for x in d: print(x["xref_from"], x["str_ea"], x["len"], repr(x["text"]))
PY
```

Single MCP call that produced this:

