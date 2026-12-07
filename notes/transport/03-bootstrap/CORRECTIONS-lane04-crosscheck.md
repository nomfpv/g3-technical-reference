# 15a — lane 04 cross-check: independent reconstruction of the bootstrap script

**Why this file exists.** My lane-04 report was written to
`findings/15-lane04-script.md`; the parent's own reference-based recovery of the same lane
landed on that path at 16:06:59 and replaced it. I did **not** overwrite the parent's
document. This file is my version, kept deliberately **method-independent** of it:
nothing below uses the IDB, xrefs, or the carved `embedded-runtime.exe`. It is derived
only from the bytes of

`g3-downloads/g3Companion-Windows-x64.exe` — 3,171,840 b, sha256
`cf0131318059b00595ccf8ce1697e7c3324364e2013e0cf8a3a66efc6b7ea764`.

Because the two methods are independent, agreement between them is evidence, and
disagreement is a finding: they agree completely on order (§2) and disagree in six places
about contents and mechanism (§6), one of them on a blocking error.

**Offsets.** All offsets here are **file offsets in the launcher** (`0x00xxxxxx`);
VA = file offset + `0x140000000`. The parent's document cites VAs in the carved app
(`0x1402xxxxx`); §2 gives the exact linear mapping between the two address spaces, and
quotes the parent's fragment numbering rather than re-deriving it.

**Tags.** SPECIFIED = bytes; SPECIFIED×2 = bytes *and* an independent xref order agree;
INFERRED-STRONG = one reading survives; INFERRED-WEAK = several; UNRESOLVED.

---

## 1. Method (bytes only, three checks)

1. **NUL-delimited literal walk** of `0x00256C00`–`0x00257980` (the band holding every script literal; `0x00257980` is exactly
   where the next unrelated message begins). Literals carry no length
   prefix; boundaries are visible only through NUL padding, so a strict walk is required —
   `work/readout_stock.py` merges lines and hides both the single-byte literals and the
   multi-line literals' line offsets. Code in §8.
2. **Open-token analysis.** Every fragment ends either with a space or with an open
   construct that something else must close — `[ "$(cat ` at `0x0025794E`, `sha256sum `
   at `0x00257611`, `mkdir -m 700 ` at `0x00257910`, `trap ` at `0x002578F6`/`0x00257383`,
   `-c ` at `0x002573C8`, ` case "$f" in ` at `0x002577B7`. A fragment that ends open must be
   followed by a runtime-substituted value and then by a fragment that closes it. That is
   the only structural information the bytes provide about ordering.
3. **Negative checks re-run** so the claim "there is no other evidence" is honest:
   * no 8-byte VA and no 4-byte offset of any of 41 fragments exists anywhere in the file;
   * `work/xrefs.tsv` (2413 RIP-relative refs swept from `.text`) has **zero** targets in
     `0x140257000`–`0x14025A000`;
   * every long fragment occurs **exactly once**, so the fragmentation is real — each shell
     text is one contiguous literal, not a concatenation of small pieces. Short fragments
     recur as substrings and prove nothing on their own: `rm -f --` 2× (`0x002571B3`, and
     inside ` ]; then rm -f -- ` at `0x002571FC`), `/tmp/v` 2× (`0x0025716F`, and as a
     prefix of the owner path `0x00256D73`), `/blackbox/upgrade/` 2× (`0x0025719B`, and as
     a prefix of `0x0025723B`), `/blackbox/system/sys_perf/` 4× (standalone `0x00256D53`
     plus three inside script literals), `/data/export/exported/` 3× (`0x002552DB`,
     `0x00256D3B`, and inside `…g3_evidence.json` at `0x002580AB`). The two independent
     copies at `0x002552DB` / `0x00256D3B` are a caution: for a *path* constant the builder
     may load either, so a launcher-side grep cannot tell which array element a given
     `lea` refers to.

So from the launcher alone, the *order* of the fragments is not observable. What **is**
observable is a strong regularity:

### 1.1 The `.rdata` emission order of the script body is the reverse of the script order

`P26 → P25 → … → P16 → P15` (script order) is
`0x0025792B → 0x0025791F → 0x00257903 → 0x002578EB → 0x002578A3 → 0x00257863 →
0x002577C3 → 0x00257643 → 0x00257403 → 0x002573E3 → 0x002573BB → 0x0025738B`, i.e.
**strictly descending file offset** for all 12 literals (11 joins).

Five of those 11 joins are additionally pinned by a *unique* continuation prefix — the
literal that must follow is the only one in `.rdata` whose bytes start that way:
`#!/system/bin/sh` (`0x0025792B`), ` || exit 0` (`0x002578EB`), ` EXIT\n` (`0x002578A3`),
`) continue ;; esac` (`0x00257403`), ` </dev/null` (`0x0025738B`). The other six inherit the
descending rule, and none of them contradicts grammar. (Precision matters here: `)` alone
is **not** unique — three literals start with `)` (`0x0025791F`, `0x002573E3`,
`0x00257403`) — so the joins are counted as five, not eight.) §2 shows the parent's xref
order landing on the same sequence without using either rule.

---

## 2. Cross-check of the two independent orders

The parent's consumer order (xref address inside `sub_14014E12C`) versus my descending
offset order. Every main-chain literal agrees; the only structural difference is that the
parent resolves the *cleanup* fragments (§3), which the byte method can order only by
grammar.

VAs in the carved app are derived from the launcher offset by the constant carve shift
`VA = offset − 0x4F353`: `0x0025716F → 0x140207E1C`, `0x00257C7B → 0x140208928`,
`0x00252083 → 0x140202D30` — i.e. the embedded image was carved at launcher file offset
`0x4F353`. Two of those three VAs are independently quoted in the parent's document
(`/tmp/v`, `.g3part`), which confirms the mapping; the rest of the column is my
arithmetic on it, and the row order is the parent's consumer order.

| Parent # | Literal (abbrev.) | Carved VA *(derived)* | Launcher file offset | My id | Order agreement |
|---|---|---|---|---|---|
| 00 | `/tmp/v` | `0x140207E1C` | `0x0025716F` | — | n/a (not in body) |
| 01 | `.once` | `0x140207E24` | `0x00257177` | — | n/a |
| 02 | `/data/export/exported/` | `0x1402079E8` | `0x00256D3B` | — | n/a |
| 03 | `/data/export/exist/` | `0x140207E30` | `0x00257183` | — | n/a |
| 04 | `/data/export/imported/` | `0x1402079D0` | `0x00256D23` | — | n/a |
| 05 | `/blackbox/upgrade/` | `0x140207E48` | `0x0025719B` | — | n/a |
| 06 | `rm -f --` | `0x140207E60` | `0x002571B3` | P01 | cleanup builder |
| 07 | `rm -f --` (2nd copy, in `.text`) | `0x14014E4A4` | *(none)* | — | see §6 C4 |
| 08 | `; rmdir ` | `0x140207E88` | `0x002571DB` | P04 | cleanup |
| 09 | ` 2>/dev/null \|\| :` | `0x140207E70` | `0x002571C3` | P03 | cleanup |
| 10 | `/tmp/g3-stock-bootstrap.owner` | `0x140207A20` | `0x00256D73` | — | cleanup |
| 11 | `; if [ "$(cat ` | `0x140207ED0` | `0x00257223` | P08 | cleanup |
| 12 | ` 2>/dev/null)" = ` | `0x140207EB8` | `0x0025720B` | P07 | cleanup |
| 13 | ` ]; then rm -f -- ` | `0x140207EA0` | `0x002571F3` | P06 | cleanup |
| 14 | `.g3part` | `0x140202D30` | `0x00252083`/`0x002555E3` | — | cleanup, then-branch |
| 15 | `/blackbox/upgrade/g3-upload-launch` | `0x140207EE8` | `0x0025723B` | P10 | cleanup, then-branch |
| 16 | `g3-upload-capsule` | `0x140207F10` | `0x00257263` | P11 | cleanup, then-branch |
| 17 | `g3-upload-core` | `0x140207F28` | `0x0025727B` | P12 | cleanup, then-branch |
| 18 | `trap ` | `0x140208030` | `0x00257383` | P14 | **inner** wrapper |
| 19 | ` EXIT; echo $$ … /system/bin/sh ` | `0x140207F40` | `0x00257293` | P13 | inner wrapper |
| 20 | `/blackbox/system/sys_perf/` | `0x140207A00` | `0x00256D53` | — | wrapper tail / path base |
| 21 | `#!/system/bin/sh … [ "$(cat ` | `0x1402085D8` | `0x0025792B` | P26 | **body 1/12** |
| 22 | `)" = ` | `0x1402085CC` | `0x0025791F` | P25 | 2/12 |
| 23 | ` ] \|\| exit 3\nmkdir -m 700 ` | `0x1402085B0` | `0x00257903` | P24 | 3/12 |
| 24 | ` \|\| exit 0\ntrap ` | `0x140208598` | `0x002578EB` | P23 | 4/12 |
| 25 | ` EXIT\n[ "$(id -u)" = 0 ] … [ "$(getprop ro.product.device)" = ` | `0x140208550` | `0x002578A3` | P22 | 5/12 |
| 26 | ` ] \|\| exit 3\n[ …incremental… = ` | `0x140208510` | `0x00257863` | P21 | 6/12 |
| 27 | ` ] \|\| exit 3\n# begin full log guard … [ "$flight" = ` | `0x140208470` | `0x002577C3` | P20 | 7/12 |
| 28 | ` ] \|\| exit 3\n[ -e …cur_flight_is_… case "$f" in ` | `0x1402082F0` | `0x00257643` | P19 | 8/12 |
| 29 | `) continue ;; esac … sha256sum ` | `0x1402080B0` | `0x00257403` | P18 | 9/12 |
| 30 | `) \|\| exit 3\n[ "${h%% *}" = ` | `0x140208090` | `0x002573E3` | P17 | 10/12 |
| 31 | ` ] \|\| exit 3\nnohup /system/bin/sh -c ` | `0x140208068` | `0x002573BB` | P16 | 11/12 |
| 32 | ` </dev/null >/dev/null 2>&1 &\ntrap - EXIT` | `0x140208038` | `0x0025738B` | P15 | 12/12 |

**Result:** the parent's xref order and my descending-offset order agree on all 12 body
literals, in the same sequence, without either method using the other. The body chain is
therefore **SPECIFIED×2**. This is the main acceptance value of this file: the reconstruction
of Script A does not depend on the IDB being right about xrefs, nor on a layout heuristic.

Two consequences follow immediately and are worth stating because they are cheap:

* the descending-offset rule is a **usable oracle** for any further Rust `push_str`-built
  string in this binary when xrefs are unavailable — the launcher's own xrefs cannot help
  (§1, check 3);
* the cleanup fragments (`06`–`17`) are consumed **before** the header (`21`), so the
  cleanup text is composed into a value *first* and then interpolated at two `trap` sites.
  The byte method cannot see that; my earlier grammar-only reading put the cleanup in the
  outer trap only. The parent's reading is better here (§3).

---

## 3. Script A — reconstruction with per-join provenance

`#~` lines are annotations. `〈X〉` is a runtime value (§5). Un-annotated lines are verbatim
bytes at the cited offset. Join tags: `F` = forced by a unique continuation token,
`O` = fixed by the two independent orders agreeing, `W` = weak.

```sh
#!/system/bin/sh                                                     # P26 0x0025792B
set -eu                                                              # P26 0x0025793C
umask 077                                                            # P26 0x00257944
[ "$(cat 〈P0〉)" = 〈V0〉 ] || exit 3                                  # P26 0x0025794E + P25 (hole at 0x00257957)
#~ J01 F  P26 ends open (`[ "$(cat `), so the next literal must start with the `)` that
#~        closes the substitution. Exactly three NUL-delimited literals in the `.rdata`
#~        script band start with `)` — P25, P17, P18 — and only P25 has the required shape
#~        `)" = `; the other two would leave `[ "$(cat` unparsable.
mkdir -m 700 〈P1〉 || exit 0                                          # P24 0x00257903
#~ J02 O  after the value, five literals start ` ] || exit 3`; descending order and the
#~        xref order both pick P24.
#~ J03 F  ` || exit 0` exists once in the file (P23 0x002578EB).
trap '〈H〉' EXIT                                                      # P23 + `'` 0x00256EE3 + P22
#~ J04 F  P23 ends `trap `; P22 is the only literal starting ` EXIT`.
#~        The quotes are the `'` literal 0x00256EE3; 〈H〉 is the cleanup value built from
#~        P01–P12 (parent fragments 06–17), interpolated here and in the inner wrapper.
[ "$(id -u)" = 0 ] || exit 3                                         # P22 0x002578A9
[ "$(getprop ro.product.device)" = 〈DEVICE〉 ] || exit 3               # P22 0x002578C6 + P21
#~ J05 O  same five-way tie as J02; P21 is the only one continuing with the incremental test.
[ "$(getprop ro.build.version.incremental)" = 〈BUILD〉 ] || exit 3      # P21 0x00257870 + P20
#~ J06 O  P20 is the only candidate continuing with `# begin full log guard`, which must
#~        follow the identity checks (the log path is per-flight).
# begin full log guard                                              # P20 0x002577D0
flight=$(cat /blackbox/system/sys_perf/emmc_index) || exit 3          # P20 0x002577E7
case "$flight" in 0|1|2|3) ;; *) exit 3 ;; esac                      # P20 0x00257824
[ "$flight" = 〈FLIGHT〉 ] || exit 3                                    # P20 0x00257854 + P19
#~ J07 O  P19 is the only candidate continuing with the cur_flight_is_ test.
[ -e /blackbox/system/sys_perf/cur_flight_is_"$flight" ] || exit 3                              # P19 0x00257650
[ ! -e /tmp/latest_flight_system_path ] && [ ! -L /tmp/latest_flight_system_path ] || exit 3    # P19 0x00257693
count=0                                                              # P19 0x002576F0
for f in "/blackbox/system/sys_perf/$flight/"ktop.log.*; do          # P19 0x002576F8
 [ -e "$f" ] || continue                                             # P19 0x00257734
 [ -f "$f" ] && [ ! -L "$f" ] || exit 3                               # P19 0x0025774D
 count=$((count+1)); [ "$count" -le 256 ] || exit 3                   # P19 0x00257775
 case "$f" in 〈PATTERN〉) continue ;; esac                            # P19 0x002577A9 + P18
#~ J08 F  P19 ends with ` case "$f" in ` at 0x002577B7 (hole), P18 is the only literal
#~        that can follow a `case` pattern.
#~        〈PATTERN〉 is UNRESOLVED and *cannot* be the injection literal — §6 C2.
 n=${f##*/}; n=${n#ktop.log.}; archived=0                             # P18 0x00257416
 case "$n" in *.tar.gz) n=${n%.tar.gz}; archived=1 ;; esac            # P18 0x00257440
 case "$n" in ''|*[!0-9]*) exit 3 ;; esac                             # P18 0x0025747B
 [ "${#n}" -le 10 ] || exit 3                                         # P18 0x002574A5
 [ "$archived" = 0 ] || continue                                      # P18 0x002574C3
 case "$n" in 1000000|1000001|1000002) continue ;; esac                # P18 0x002574E4
 [ "$n" -lt 999999 ] || exit 3                                        # P18 0x0025751C
done                                                                 # P18 0x0025753B
# end full log guard                                                # P18 0x00257540
for m in /system /vendor; do                                         # P18 0x00257555
 /system/xbin/busybox awk -v m="$m" '$2==m {n++; if ($4 ~ /(^|,)ro(,|$)/ && $4 !~ /(^|,)rw(,|$)/) r++} END {exit !(n==1 && r==1)}' /proc/mounts || exit 3   # P18 0x00257572
done                                                                 # P18 0x0025760C
h=$(/system/xbin/busybox sha256sum 〈P2〉) || exit 3                    # P18 0x00257611 + P17
#~ J09 F  P18 ends open (`sha256sum `), so a `)` must close it; of the three `)`-initial
#~        literals only P17 opens with `) || exit 3` + the digest comparison, which is the
#~        only construct that can follow a command substitution under `set -e`.
#~        Hole for 〈P2〉 at 0x00257634, hole for 〈SHA256〉 at 0x002573FE.
[ "${h%% *}" = 〈SHA256〉 ] || exit 3                                   # P17 0x002573EF + P16
#~ J10 O  of the five ` ] || exit 3` candidates only P16 continues with `nohup`.
nohup /system/bin/sh -c '〈WRAPPER〉' </dev/null >/dev/null 2>&1 &      # P16 0x002573C8 + P15
#~ J11 F  P16 ends `-c `, P15 starts ` </dev/null`; the argument between them is Script B,
#~        the only text in the whole pool that begins ` EXIT;`. The single quotes are
#~        mandatory — §4.
trap - EXIT                                                          # P15 0x002573A9
```

Semantics that the bytes force (independent of the parent's document):

* `trap - EXIT` is the last statement, **after** the launch, and both live in one literal
  (`&\n` at `0x0025738B`, `trap - EXIT` at `0x002573A9`). Clearing the trap only on the
  success path is what lets the staged launcher survive a successful dispatch while any
  `exit 3` unwinds it.
* `${h%% *}` is field 1 of `sha256sum` output — the digest, not the path.
* The guard's ceiling is `999999` (`0x0025751C`), exactly the number in the injected name
  (`0x00257C7B`): no legitimate uncompressed log may occupy the payload's numeric slot,
  and no stale `999999` from an earlier attempt may exist. `1000000|1000001|1000002`
  (`0x002574E4`) are *skipped*, i.e. the three names a rotation produces next.
* The mount test requires exactly one `/system` and one `/vendor` entry (`n==1`), `ro`
  present and `rw` absent (`0x00257572`) — the only assertion in the script that the
  partitions were not remounted.
* `dash -n` and `bash --posix -n` accept the whole block with holes filled (§8.2).

### 3.1 The cleanup value `〈H〉` (parent fragments 06–17)

The parent's consumer order fixes the composition; the byte method adds two details the
xref list does not show:

* `rm -f --` (`0x002571B3`) has **no trailing space**; the separator is a **one-byte
  literal `' '` at `0x002571BF`** (invisible to `readout_stock.py`, absent from the parent's
  33-fragment list because reference does not index a 1-byte string). So the path list is built
  as `rm -f --` + `' '` + path + `' '` + path …, i.e. from a runtime array — consistent
  with the parent's consumer order, where fragments 02/03/04 appear as three adjacent rows
  before the `rm -f --` row, i.e. an array literal being constructed.
* `; rmdir ` (`0x002571DB`) is followed by ` 2>/dev/null || :` (`0x002571C3`) — the `|| :`
  is needed for `rmdir` (fails on a non-empty dir), not for `rm -f`.

Ordered by the parent's xrefs, the value reads:

```sh
rm -f -- 〈LIST〉; rmdir 〈DIR〉 2>/dev/null || :; if [ "$(cat /tmp/g3-stock-bootstrap.owner 2>/dev/null)" = 〈OWNER_TOKEN〉 ]; then rm -f -- 〈PARTIALS〉; fi
#~ 〈LIST〉  = ' '-joined: /data/export/imported/ (04), /data/export/exist/ (03),
#~           /data/export/exported/ (02), /blackbox/upgrade/ (05) and siblings — the
#~           exact membership is a runtime array, not text (INFERRED-WEAK).
#~ 〈DIR〉   = the same private directory as 〈P1〉 in the header line (INFERRED-WEAK).
#~ 〈PARTIALS〉 = <base> + g3-upload-{launch,capsule,core} + .g3part, i.e. the
#~           `.g3part` staging names (14→15→16→17 are consumed in that order, after
#~           ` ]; then rm -f -- `), INFERRED.
#~ `g3-upload-` (0x00252073) and `.g3part` (0x00252083) are adjacent in .rdata,
#~ which is the staging template `g3-upload-<x>.g3part` — SPECIFIED as a template.
```

The owner conditional is the interesting part: **only the process whose token is still in
the owner file may delete**, so a concurrent or later attempt cannot tear down an earlier
one's state. That reading is forced by `2>/dev/null` on the `cat` (a missing file must not
abort a trap under `set -e`) plus the token comparison.

---

## 4. Script B — the nested `sh -c` argument, and why quoting is mandatory

`trap ` (`P14`, 0x00257383) is consumed immediately before ` EXIT; echo $$ …`
(`P13`, 0x00257293), so the inner wrapper begins `trap <cleanup> EXIT;`. The full argument
of `nohup /system/bin/sh -c` is therefore:

```sh
trap 〈H〉 EXIT; echo $$ > /acct/tasks || exit 3; echo $$ > /dev/cpuctl/tasks || exit 3; /system/xbin/busybox awk -F: '$2=="cpu" && $3=="/" {c++} $2=="cpuacct" && $3=="/" {a++} END {exit !(c==1 && a==1)}' /proc/self/cgroup || exit 3; /system/bin/sh 〈P3〉
```

Offsets: `trap ` 0x00257383; ` EXIT; echo $$` 0x00257293; `/acct/tasks` write 0x0025729A;
`/dev/cpuctl/tasks` write 0x002572BB; `' /proc/self/cgroup || exit 3; /system/bin/sh `
0x00257354.

**Quoting is not a style choice, it is required by the text.** Without single quotes the
outer command line still parses but is functionally wrong: `sh -c` receives only `trap`
as its command, and `$$`, `$2`, `$3` are expanded by the *outer* shell, so the cgroup
assertion compares empty strings and the detached child is never the process whose PID was
written to the cgroup files. With single quotes, the inner shell expands them — which is
the intent. But single-quoting collides with the `awk` program's own single quotes, and
that is precisely what the second quote literal is for:

* `'` at `0x00256EE3` (1 byte) and `'\''` at `0x00256EE7` (4 bytes) are the
  wrap/escape pair of a `sh_single_quote` helper. `Invalid bootstrap shell text.`
  (`0x00256EC3`) sits immediately before them in `.rdata`, i.e. validate-then-quote.
* Verified (reproduce in §8.3): taking P14+P13 verbatim with two holes filled, replacing
  `'` → `'\''`, wrapping in `'…'` and letting `dash` parse the result returns text that is
  **byte-identical to the unescaped original (326/326 bytes)**, and that text passes
  `dash -n`. The absolute length depends on the fills; the identity does not.

---

## 5. Runtime-substituted values (the 13 holes)

| Hole | Position (file offset) | Must be | Best candidate | Provenance |
|---|---|---|---|---|
| `〈P0〉` | 0x00257957 (end of P26) | path of a file that already exists and holds `〈V0〉` | runtime-built (staging/owner path) | Cannot be the literal `/tmp/g3-stock-bootstrap.owner`: that literal is referenced **once**, inside the cleanup (§3.1), so the header's `cat` argument must be built. Parent's `<OWNER_TOKEN>`-vs-owner-file pairing is right in spirit, wrong in mechanism. |
| `〈V0〉` | 0x00257924 (end of P25) | ownership token | `session_id`-derived | Envelope key `session_id` 0x0025274B; same token as `〈OWNER_TOKEN〉`. |
| `〈P1〉` | 0x0025791D (end of P24) | a **new private directory**, mode 700 | runtime-built | `mkdir` is the atomic single-instance lock: it fails iff the dir exists, hence ` || exit 0` (repeat session = nothing to do). Not `/tmp/v` — §6 C1. |
| `〈H〉` | 0x002578FB (end of P23, after `trap `) | cleanup text, single-quoted | §3.1 | Built from P01–P12 (parent 06–17), interpolated at both `trap` sites. |
| `〈DEVICE〉` | 0x002578E9 (end of P22) | `ro.product.device`, charset `A-Za-z0-9_.-` | observed value | charset literal 0x00257DB3; `Invalid stock hardware property.` 0x00257D83. |
| `〈BUILD〉` | 0x0025789E (end of P21) | `ro.build.version.incremental`, same charset | observed value | `Invalid stock firmware property.` 0x00257DFB. No build-version literal exists in the file (regex for `NN.NN.NNNN`: 0 hits). |
| `〈FLIGHT〉` | 0x00257862 (end of P20) | `0|1|2|3`, charset `0123456789` | observed `emmc_index` | charset literal 0x00257E23; `Invalid active flight index.` 0x00257C43; re-asserted on device to catch a flight change (`Active flight changed before preparation.` 0x00257D0B, `… before dispatch.` 0x00257D3B). |
| `〈PATTERN〉` | 0x002577B7 (end of P19) | `case` pattern exempt from the numeric checks | unknown | UNRESOLVED, and **not** the injection literal — §6 C2. |
| `〈P2〉` | 0x00257634 (end of P18) | file whose digest is verified | runtime-built launcher path | pairs with `launcher_sha256` 0x0025275B; `Bootstrap archive checksum unavailable.` 0x0025712B. |
| `〈SHA256〉` | 0x002573FE (end of P17) | 64 lower-case hex | `launcher_sha256` | as above. |
| `〈WRAPPER〉` | 0x002573E0 (end of P16) | Script B, single-quoted, `'`→`'\''` | §4 | `'` 0x00256EE3, `'\''` 0x00256EE7, `Invalid bootstrap shell text.` 0x00256EC3. |
| `〈P3〉` | 0x00257382 (end of P13) | path handed to the root shell | `〈P2〉` or `/blackbox/system/sys_perf/…` | The parent's fragment 20 (`/blackbox/system/sys_perf/` 0x00256D53) is consumed immediately after P13, i.e. it feeds the text that follows `…/system/bin/sh ` — so a path **under the sys_perf dir** is at least as likely as `/tmp/v` here. UNRESOLVED (§6 C3). |
| `〈LIST〉`,`〈DIR〉`,`〈PARTIALS〉` | 0x002571BB / 0x002571E3 / 0x00257205 (ends of P01 / P04 / P06) | `rm`/`rmdir` operands | §3.1 | runtime arrays. |

**Provenance of the values — enum evidence (all offsets in the launcher):** the bootstrap
envelope carries `production_sn` 0x002526A3, `hardware` 0x002526B3, `firmware` 0x002526C3,
`launch` 0x00252717, `session_id` 0x0025274B, `launcher_sha256` 0x0025275B, `name`
0x0025281F; the stage names are `stock.bootstrap.launch` 0x002526D3 and `stock.stage.small`
0x002527DB; the status vocabulary is `dispatched` 0x00252793, `preparation-incomplete`
0x002527A3, `not-dispatched` 0x002527BB, `dispatch` 0x002527CB; the identity/property
keys are also parsed host-side from `/system/build.prop` 0x00257A83 and
`/system/etc/sys_perf_common.conf` 0x00257A9B. So every substituted word is either a
runtime-built path or a value that has passed a charset allow-list
(`0x00257DB3`, `0x00257E23`, and `0x00256FAB` for USTAR names) — the one exception is
`〈PATTERN〉`, inserted **unquoted** into a `case` pattern.

---

## 6. Corrections to `15-lane04-script.md`

The ordering work in that document is sound and is better than what bytes alone can do
(§2 confirms it end to end). Six points do not survive re-checking:

### C1 (blocker) `mkdir -m 700 /tmp/v || exit 0` cannot be right

* `/tmp/v` is the payload that the injection runs (`sh ${x}tmp${x}v` → `sh /tmp/v`,
  `0x00257C7B`) and that the script digests (`sha256sum`). It is a **file**.
* `mkdir -m 700 /tmp/v` therefore fails whenever the payload exists, and `|| exit 0`
  converts that into success — every run would be a silent no-op, including the first.
* The byte evidence agrees: the `/tmp/v` literal (`0x0025716F`) is consumed at
  `0x14014E17C`, long before `mkdir -m 700 ` (`P24`, `0x00257903`), so it cannot be that
  argument; `〈P1〉` is a runtime-built directory.
* Fix: `mkdir -m 700 〈P1〉 || exit 0` with `〈P1〉` a new private dir (which is also what
  makes `; rmdir 〈DIR〉 2>/dev/null || :` in the trap meaningful).

### C2 `case "$f" in <INJECTION_LITERAL>` is impossible — two independent reasons

1. A `case` pattern is subject to parameter expansion. The injection literal contains
   `${PATH:0:1}`, which would expand to `/`, so the pattern would no longer match the
   on-disk name (which keeps the literal text). Quoting would fix that, but there is no
   `"` literal anywhere in the pool (`0x00256EE3` is the only quote literal and it is `'`).
2. By the parent's own table the injection literal (`0x140208928`) is **not** among the 33
   literals referenced by `sub_14014E12C`, so the builder does not push it; the pattern
   must be a runtime value.

Consequence: the inference in `15-lane04-script.md` §3 that the guard "defends against its
own injection appearing there" is unsupported. The guard exempts *something* from
`[ "$n" -lt 999999 ]`, and what that is remains open (§7).

### C3 `<PAYLOAD>` omits the `trap` prefix, and the launch line needs quoting

In the parent's consumer order, `trap ` (`0x00257383`, fragment 18) is consumed immediately
before ` EXIT; echo $$ …` (fragment 19) — the two adjacent rows. The wrapper therefore
starts `trap 〈H〉 EXIT;`, reusing the cleanup value built for the outer trap. The argument
must then be single-quoted with
`'\''` escaping (§4); the parent's §2.2 walk-through evaluates it "as a command line"
without the quoting, which as written would make `sh -c` receive only `trap` and would
expand `$$`/`$2` in the outer shell.

Related: `〈P3〉` (the trailing `/system/bin/sh 〈P3〉`) is *not* settled. The parent's
fragment 20 (`/blackbox/system/sys_perf/`, `0x140207A00`) is consumed right after P13,
which points at a path under the sys_perf directory rather than at `/tmp/v`.

### C4 the duplicate `rm -f --` (parent fragments 06 and 07)

Fragment 07 is listed with `str_ea 0x14014E4A4` — inside the carved app's `.text`, at the
call site itself. The launcher holds exactly two `rm -f --` byte sequences: the literal
`0x002571B3` and the copy embedded inside ` ]; then rm -f -- ` (`0x002571FC`). There is no
third copy in `.rdata`. So fragment 07 is either (a) a genuine second build site emitted
by a duplicated inlining, or (b) a string reference synthesised over instruction bytes that
happen to spell `rm -f --`. Check before relying on it: `get_bytes(0x14014E4A4, 8)` and
the instruction at the reported xref (`print(insn.mnemonic, insn.op_str)`). A `lea` whose
target is inside `.text` would confirm (a); a false positive usually shows a target that
is not operand-aligned. Nothing in this document depends on fragment 07.

### C5 `〈DEVICE〉 = ZV902` is unproven (and probably not a script value)

`ZV902` occurs exactly once in the launcher, inside the message
`No DUSS function returned a valid matched ZV902 stock identity.` (`0x00255B63`). There is
no `ZV902` literal used as a substitution value; the script's `〈DEVICE〉` is the
`ro.product.device` string observed at identity time. The message is evidence that the
*matcher* knows a model token, not that the script receives it.

### C6 wording: the archive is built, not absent

"There is no embedded archive to unpack" is right about the *bootstrap* (nothing is
embedded), but the binary definitely **constructs** a USTAR archive:
`USTAR numeric overflow.` 0x00256F33, `Bootstrap USTAR name or link exceeds its bound.`
0x00256F53, `Invalid bootstrap archive member.` 0x00256F83, `ustar` 0x00256FD3,
`Bootstrap archive exceeds bound.` 0x00256FDB, member charset 0x00256FAB, `%0*llo`
0x00256F2B (octal field formatting), `./` 0x00256F4B. So a *staging* archive is assembled
in memory and pushed over DCS; it is simply not present as a blob in the file.

---

## 7. Still unresolved (and why)

1. `〈PATTERN〉` (hole at `0x002577B7`, resumed by `0x00257403`). It runs *before* the
   numeric checks, so
   whatever matches is exempt from `[ "$n" -lt 999999 ]`, i.e. it is the "our own file"
   exemption without which no retry can pass the guard. It cannot be the injection literal
   (§6 C2), it cannot be a literal glob (no `*` or `[` literal exists anywhere in
   `0x00256D00`–`0x00257980`), and it cannot be a quoted exact name (no `"` literal). It is
   therefore runtime-built — most plausibly a glob over the numeric index the caller used
   to name the payload. Deciding needs the code path that builds it, which the IDB has
   (the push is a `String`, not a `&str`).
2. `〈P1〉`/`〈DIR〉` (the private dir) and `〈P0〉`/`〈P2〉`/`〈P3〉` (the built paths): all are
   runtime `String`s; the bases are among the pool constants
   (`/tmp/v` 0x0025716F, `/blackbox/system/sys_perf/` 0x00256D53, `/blackbox/upgrade/`
   0x0025719B, `/data/export/imported/` 0x00256D23, `/data/export/exported/` 0x00256D3B,
   `/data/export/exist/` 0x00257183, `/blackbox/export_tmp/` 0x0025806B) but the
   concatenation is code.
3. The one-byte literal `-` at `0x00257233`: nothing in the pool consumes a free-standing
   dash (`trap - EXIT` already exists verbatim at `0x002573A9`). Its xref would settle it;
   reference does not index 1-byte strings, which is also why `' '` (`0x002571BF`) is missing
   from the parent's table.
4. Whether the trap's owner-file conditional uses the same token as the header check
   (`〈V0〉` = `〈OWNER_TOKEN〉`). One `String` variable makes it so; nothing in the bytes
   forces it.
5. The device-side hop (unchanged from `findings/10`): that DJI's `sys_perf` pipeline
   interpolates a log filename unquoted is not provable from this binary. The guard's
   `*.tar.gz` branch (`0x00257440`) and the `# begin/end full log guard` comments
   (`0x002577D0`, `0x00257540`) are the only corroboration, and they are strong.

---

## 8. Reproduce

### 8.1 Exact literal table (`0x00256C00`–`0x00257980`)

```bash
python - <<'PY'
data=open("g3-downloads/g3Companion-Windows-x64.exe","rb").read()
LO,HI=0x256c00,0x257980
i=LO
while i<HI:
    if 0x20<=data[i]<=0x7e or data[i] in (0x0a,0x09):
        j=i
        while j<HI and (0x20<=data[j]<=0x7e or data[j] in (0x0a,0x09)): j+=1
        print(f"0x{i:08x} len={j-i:3d} {data[i:j]!r}"); i=j
    else: i+=1
PY
```

`python work/readout_stock.py | diff - work/stock-region.txt` → identical (382 lines).

### 8.2 Whole-script syntax check

Assemble the twelve body literals plus the `trap` lines with the holes filled (`〈H〉` = the
cleanup above, `〈P1〉` = `/tmp/g3-bootstrap`, `〈V0〉`/`〈OWNER_TOKEN〉` = `SESS`,
`〈DEVICE〉` = `ZV902`, `〈BUILD〉` = `1.2.3`, `〈FLIGHT〉` = `1`, `〈PATTERN〉` =
`ktop.log.999999`, `〈P2〉` = `〈P3〉` = `/tmp/g3-bootstrap/launch`, `〈SHA256〉` = 64 hex),
write to `recon.sh` (37 lines), then `dash -n recon.sh` and `bash --posix -n recon.sh` →
both exit 0. Note what this proves and what it does not: the *syntax* of the reconstruction
is closed under POSIX sh, but a hole filled with a wrong *value* (e.g. §6 C1's `/tmp/v`)
still parses — syntax checking cannot confirm the operands, only that no text is missing.

### 8.3 Quoting round-trip (`'` 0x00256EE3, `'\''` 0x00256EE7)

```bash
cd /tmp && mkdir -p q && cd q
python - <<'PY'
d=open("C:/research-references/g3Companion-Windows-x64.exe","rb").read()
H=b"rm -f -- /tmp/v /data/export/imported/ 2>/dev/null || :; rm -f -- .g3part"
S=b"trap "+H+d[0x257293:0x257293+239]+b"/tmp/v"   # P14 + <H> + P13 + <P3>
open("S.bin","wb").write(S)
BS=chr(92).encode()
E=b"printf '%s' "+b"'"+S.replace(b"'", b"'"+BS+b"''")+b"'"
open("E.bin","wb").write(E)
print("inner",len(S),"outer",len(E),"escapes",S.count(b"'"))
PY
A=$(dash -c "$(cat E.bin)"); printf '%s' "$A" > A.bin
cmp S.bin A.bin && echo "byte-identical: $(wc -c < A.bin) bytes"
dash -n A.bin && echo "inner text parses"
```

Observed: `inner 326 outer 346 escapes 2`, then `byte-identical: 326 bytes` and
`inner text parses`. For contrast, dropping the quotes makes the same text parse as a
command *sequence* whose first command is `nohup /system/bin/sh -c trap`, i.e. `sh -c`
receives the word `trap` and the rest runs in the outer shell — the silent failure mode the
quoting exists to prevent.

### 8.4 Negative checks

```bash
# no pointer / offset to any script fragment
python - <<'PY'
import struct
d=open("g3-downloads/g3Companion-Windows-x64.exe","rb").read()
for off in (0x2571b3,0x257403,0x25792b,0x257c7b):
    for pat in (struct.pack("<Q",0x140000000+off), struct.pack("<I",off)):
        print(hex(off), hex(0x140000000+off), pat.hex(), sum(1 for i in range(len(d)) if d.startswith(pat,i)))
PY
# -> 0 hits in every case
awk -F'\t' '{v=strtonum($3); if (v>=0x140257000 && v<=0x14025a000) print}' work/xrefs.tsv | wc -l
# -> 0
```

---

## 9. What this file adds over `15-lane04-script.md`

1. A **method-independent confirmation** of the entire 12-literal body order (§2), so the
   script reconstruction no longer rests on one tool being right.
2. The **quoting requirement and its proof** (§4) — without it the launch line silently
   breaks the detachment design, and it is the only explanation for the `'\''` literal.
3. The **`' '` joiner** (`0x002571BF`) that assembles the `rm -f --` path list, and the
   `g3-upload-<x>.g3part` staging template (`0x00252073`/`0x00252083`).
4. A complete **hole ledger** (§5) and **exit-code map**. The file contains exactly 21
   exit tokens, all inside script literals: the single `exit 0` is at `0x002578EF`
   (`mkdir` lock held ⇒ soft skip), and `exit 3` occurs 20× at
   `0x002572B3`, `0x002572DA`, `0x0025736B`, `0x002573C1`, `0x002573E8`, `0x00257496`,
   `0x002574BC`, `0x00257534`, `0x00257605`, `0x00257649`, `0x0025768C`, `0x002576E9`,
   `0x0025776E`, `0x002577A2`, `0x002577C9`, `0x0025781D`, `0x00257845`, `0x00257869`,
   `0x002578BF`, `0x00257909` — i.e. every failure path in the reconstruction is matched
   by a token in the bytes, and there are no exit tokens outside the script (nothing in the
   host-side code exits 3).
5. Six corrections, one of them blocking (§6 C1).
6. Offset corrections to `findings/10-bootstrap-mechanism.md`, independent of both
   reconstructions. That table cites the *literal* a line lives in rather than the line,
   which is only an off-by-N problem, except where the line is in a different literal
   altogether:

   | findings/10 says | actual line offset | why |
   |---|---|---|
   | `0x002578A3` `[ "$(id -u)" = 0 ]` | **0x002578A9** | 0x2578A3 is the literal start ` EXIT\n` |
   | `0x002578EB` `[ "$(getprop ro.product.device)" = ` | **0x002578C6** | 0x2578EB is ` || exit 0\ntrap ` — a different literal entirely |
   | `0x00257863` incremental test | **0x00257870** | 13-byte ` ] || exit 3\n` prefix |
   | `0x00257805` `flight=$(cat …)` | **0x002577E7** | 0x257805 is mid-path; the line sits inside the 0x002577C3 literal |
   | `0x00257666` `cur_flight_is_` test | **0x00257650** | the line sits inside the 0x00257643 literal |
   | `0x00257725` `for f in …` | **0x002576F8** | same |

   Correct as cited in findings/10: `0x00257854` (`[ "$flight" = `), `0x00257824`
   (`case "$flight" in …`), `0x00257693`, `0x00257734`, `0x0025774D`, `0x00257775`,
   `0x002577A9`, `0x00257416`, `0x00257440`, `0x0025747B`, `0x002574A5`, `0x002574C3`,
   `0x002574E4`, `0x0025751C`, `0x002577D0`, and every property-key offset in its second
   table. All 39 script line offsets in §3 of this file were machine-verified against the
   bytes (39/39).
