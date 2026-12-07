# Wire contract v1 — verified reference

Two independent wire protocols exist in this tree and this file now covers both:

1. **JSON Lines command contract** — `goggles-backend` ↔ `goggles-ui` over stdio
   (`CONTRACT.md`, version 1).
2. **Binary frames** — `g3ctl` ↔ the headset: the `DUML` V1 control frame and the
   `PLB1` bulk frame. The previous revision of this file did not mention these at all.

Every claim below is cited to code. Anything the code does not settle is marked
`UNVERIFIED` with the check that would settle it. The full audit is the
[`## Verification`](#verification) table at the end.

Citation legend: `P:` = `reference/goggles-backend/src`,
`C:` = `reference/goggles-backend/CONTRACT.md`,
`V:` = `reference/transport-baseline/crates`.

---

## 1. JSON envelope

Success — `data` present, `error` omitted entirely:
`{"ok":true,"data":<command payload>}`

Failure — `data` omitted entirely (not `null`), `error` present:
```json
{"ok":false,"error":{"code":"E_TOOLYA_FAILED","msg":"Toolya exited unsuccessfully","raw":"verbatim stdout followed by verbatim stderr","output":[{"argv":["backend-v1","status","--no-telemetry"],"exit_code":1,"stdout":"","stderr":"device unavailable\n"}]}}
```

- Field order and omission: `P:protocol.rs:158-163` — `ok: bool`, `data: Option<T>` and
  `error: Option<WireError>`, both `skip_serializing_if = "Option::is_none"`.
- `error.code`, `error.msg`, `error.raw`, `error.output` are always present
  (`P:error.rs:66-69`); `output` items are `{argv, exit_code, stdout, stderr}`
  (`P:tool.rs:20-25`).
- `exit_code` is `null` for a killed or unstarted process (`P:tool.rs:104`,
  `P:tool.rs:193`, `P:tool.rs:396`).
- `error.steps` and `error.rollback` appear **only** for `plugin.install` /
  `platform.install` failures (`P:protocol.rs:149-154` `is_transaction`,
  `P:dispatch.rs:152-153`). `steps` is an ordered array, possibly `[]`. `rollback` is
  `Option<Option<Rollback>>` (`P:error.rs:73`), so the key can be present with a JSON
  `null` value when no mutation had started (`P:dispatch.rs:121`,
  `P:dispatch.rs:153`); otherwise it is
  `{"attempted":true,"safe_mode":true|false|null,"code":null|<code>}` (`P:error.rs:76-81`).
- `error.preflight` (**new field, additive**) appears **only** on `E_PREFLIGHT_REFUSED` and is
  omitted for every other code (`P:error.rs` `WireError.preflight`, `skip_serializing_if`):
  `{"refused":[{"row":1..9|null,"check":"<script row name>","result":"FAIL"|"UNKNOWN","observed":"<script's observed text>"}]}`.
  `refused` lists every non-PASS row in script row order. `row:null` with
  `check:"preflight contract"` means no row verdict exists: script or PowerShell missing,
  timeout, stdout not the schema-1 document, a row renamed/renumbered/missing/extra, a `SKIP`,
  `skip_space:true`, or a summary/exit code that disagrees with the rows. `result` is only ever
  `FAIL` or `UNKNOWN`; a waived `SKIP` or an unrecognised word is reported as `UNKNOWN`.
- Framing/parse failures use this same generic envelope, so they carry no `steps` or
  `rollback` (`P:wire.rs:44-51`).
- Serialization failure has a fixed byte literal, `E_BAD_ENVELOPE`, with `raw:""` and
  `output:[]` (`P:wire.rs:16-19`).
- **Corrected rule:** `raw` is verbatim stdout followed by stderr per invocation
  (`P:tool.rs:27-29`) — but internal failures append a source site:
  `P:dispatch.rs:179-187` appends `\n<file>:<line>: process invocation`,
  `P:tool.rs:53-57` appends `\n<file>: process supervision`, and
  `P:error.rs:118-123` writes `file:line: detail` into `raw`. So `raw` is marker-free
  for all non-`E_INTERNAL` codes only.

## 2. Request parsing

One request per line; one response per request, in input order (`P:wire.rs:29-55`;
responses are awaited from an ordered channel, `P:wire.rs:55`). A second concurrent
mutation is refused, not queued (`P:state.rs:27-38`, returns `E_INTERNAL`).

`E_BAD_REQUEST` covers: invalid JSON or invalid UTF-8, missing `cmd`, non-string `cmd`,
missing/unknown/duplicate fields, wrong types, and every range/syntax check below
(`P:protocol.rs:70-119`, with the `cmd` shape check at `P:protocol.rs:73-76`).
`E_UNKNOWN_CMD` is returned **only** for a string `cmd` that is not one of the thirteen
names (`P:protocol.rs:77-94`).

**Rule the previous revision missed:** any explicitly `null` field is a bad request, even
for a field that is otherwise optional (`P:protocol.rs:95-100`). `"sha256":null` and
`"confirm":null` are `E_BAD_REQUEST`, not "absent"; omit the key instead.

Field checks (`P:protocol.rs:102-119`):
- `plugin.validate` / `plugin.install`: `path` non-empty and NUL-free; `sha256` if
  present is exactly 64 lowercase hex digits (`P:protocol.rs:63-68`).
- `mods.set`: `id` matches `[a-z0-9_][a-z0-9_-]*` (`P:protocol.rs:57-62`).
- `logs.tail`: `n` is a `u64` (`P:protocol.rs:47`), so a negative value fails type
  parsing; `n > 10000` is `E_BAD_REQUEST` (`P:protocol.rs:112`). `0..=10000` is legal.
- `snapshot.out`: non-empty, NUL-free (`P:protocol.rs:113`).
- `platform.install.local`: if present, non-empty, NUL-free (`P:protocol.rs:114-116`).

Unknown fields are rejected everywhere (`deny_unknown_fields` on `Request`,
`P:protocol.rs:12`; on every reply struct, `P:protocol.rs:183-246`).

## 3. Commands

`confirm` is optional in request syntax; the Confirm column is when it is *required*.
The Gate column is what each command re-observes before acting — the previous revision
omitted this and it is the main source of surprise: almost every read is gated too.

| Command | Required fields | Reply `data` | Gate | Confirm |
| --- | --- | --- | --- | --- |
| `status` | none | `{device:{present,serial,build}, session:{adb,uid,selinux,exec_probe}, platform:{installed,version,bootcount_pending,safe_mode}}` (`P:protocol.rs:183-212`) | none | no |
| `mods.list` | none | sorted array of `{id,name,enabled,path}`; `enabled` is nullable (`P:protocol.rs:227-234`, `P:dispatch.rs:394`) | device+adb+platform (`P:dispatch.rs:389`) | no |
| `mods.set` | `id:string`, `enabled:boolean` | `{}` (`P:dispatch.rs:417`) | device+adb+platform; enabling checks bootcount, disabling does **not** (`P:dispatch.rs:398`) | no |
| `plugin.validate` | `path:string` (optional `sha256:string`) | see §4 (`P:probe.rs:31-54`) | none — offline (`P:dispatch.rs:365-369`) | no |
| `plugin.install` | `path:string`, `confirm:string` = validation id (optional `safe_mode_first:boolean` default `true`, optional `sha256:string`) | `{"installed":true,"id","loaded":true,"steps":[]}` (`P:dispatch.rs:604`) | plugin validate → confirm → bootcount → device+adb+platform+uid+exec probe (`P:dispatch.rs:550-557`) | yes (id) |
| `platform.install` | `confirm:"install"` (optional `local:string`) | `{}` (`P:dispatch.rs:645`) | device+adb+uid+exec probe (`P:dispatch.rs:622`) | yes (`"install"`) |
| `platform.uninstall` | `confirm:"uninstall"` | `{}` (`P:dispatch.rs:425`) | device+adb+platform+uid+exec probe (`P:dispatch.rs:421`) | yes (`"uninstall"`) |
| `platform.recover` | `confirm:"recover"` | `{}` (`P:dispatch.rs:435`) | device+adb+uid; bootcount and exec probe deliberately skipped (`P:dispatch.rs:432`) | yes (`"recover"`) |
| `safe.set` | `on:boolean` | `{}` (`P:dispatch.rs:443`) | `on:false` → device+adb+platform+bootcount+uid+exec probe; `on:true` → device+adb+uid (`P:dispatch.rs:441`) | only `on:false` → `"safe-off"` (`P:dispatch.rs:438-440`) |
| `reboot` | `confirm:"reboot"` | `{}` (`P:dispatch.rs:450`) | device+adb+bootcount+uid+exec probe (`P:dispatch.rs:447`) | yes (`"reboot"`) |
| `logs.tail` | `n:integer` in `0..=10000` | array of `{t,level,msg}` where `t` is nullable and `level` is one of `info,warn,debug,error,unknown` (`P:protocol.rs:235-241`, `P:dispatch.rs:468-479`) | device+adb (`P:dispatch.rs:464`) | no |
| `snapshot` | `out:string` — must be `*.png` and must not already exist | `{"path":"<absolute>"}` (`P:dispatch.rs:765`) | device+adb+platform (`P:dispatch.rs:730`) | no |
| `adb.enable` | `confirm:"enable-adb"` | `{}` (`P:dispatch.rs:461`) | **none** — no observation before the call (`P:dispatch.rs:452-462`) | yes (`"enable-adb"`) |

Behaviour worth naming because the previous revision described it wrongly or not at all:

- `status` never fails on observation error: it prints `cause.msg` to stderr, stores
  `Status::unknown()` (all optional fields `null`, `selinux:"unknown"`), and replies
  `ok:true` (`P:dispatch.rs:353-363`, `P:protocol.rs:214-225`).
- `mods.set` is an end state: the `mods load|unload` call is skipped when the observed
  record already has `enabled == Some(enabled)` (`P:dispatch.rs:410`).
- `mods.set` with `enabled:false` passes `recovery = true`, so it does not require the
  execution probe — only root. It **is** refused by a pending (`E_BOOTCOUNT_PENDING`) or
  unreadable (`E_STATE_UNKNOWN`) bootcount, like every mutation except `platform.recover`
  and `safe.set{on:true}` (`P:dispatch.rs` `ModsSet` arm, `bootcount_clear`).
- `plugin.install` compares `confirm` against the id from its own fresh validation,
  before any gate or device write (`P:dispatch.rs:550-554`).
- `safe_mode_first:false` requires safe mode already observed on, else
  `E_CONFIRM_REQUIRED` (`P:dispatch.rs:558-564`).
- `platform.uninstall` enters safe mode (`P:dispatch.rs:422`) and never leaves it.
- `snapshot` refuses an existing destination and any non-`.png` extension with
  `E_SNAPSHOT_FAILED` (`P:dispatch.rs:715-726`), captures through a staging file,
  checks the PNG signature (`P:dispatch.rs:750`), and publishes by hard link so the
  destination appears atomically or not at all (`P:dispatch.rs:757-764`).
- `platform.install` never downloads: it prepares an offline directory and nothing in
  `package.rs` opens a network connection (`P:dispatch.rs:619-620`, `P:package.rs`
  contains no network call).
- `adb.enable` invokes `toolya` with `adb --yes --no-telemetry` and performs no gate at
  all (`P:dispatch.rs:452-462`).

Step lists (only these two commands are transactions, `P:protocol.rs:149-154`):
- `plugin.install` → `validated` (`P:dispatch.rs:556`), `preflight_ok`, `backed_up`, `safe_on` (`:584`, omitted when
  `safe_mode_first=false`), `pushed` (`:596`), `safe_off` (`:598`), `restarted`
  (`:600`), `health_ok` (`:603`).
- `platform.install` → `prepared` (`:621`), `preflight_ok`, `backed_up`, `safe_on` (`:628`), `installed` (`:637`),
  `safe_off` (`:639`), `restarted` (`:641`), `health_ok` (`:644`).
- `backed_up` is the toolya call `backend-v1 backup --kind plugin.install|platform.install
  --version <id|version> [--manifest <staged manifest.json>]` (platform passes the manifest),
  issued after the gate and firmware pin and before the first `safe on` (`P:dispatch.rs`
  `Backend::backup`). Any failure there is `E_BACKUP_FAILED` with no rollback, because
  nothing under `/vendor` or the safe flag has been touched yet.
- `preflight_ok` (**new step value, additive**) is the preflight gate, run once per transaction
  after the gate and firmware pin and before `backed_up` (`P:dispatch.rs` `Backend::preflight`,
  module `dispatch::preflight`). The backend runs
  `%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe -NoProfile -NonInteractive
  -ExecutionPolicy Bypass -File <preflight.ps1> -Json` under the toolya job object and lock,
  deadline 120 s, and reads its schema-1 stdout. The script is looked for at
  `<backend dir>\..	ools\preflight.ps1` (release layout) then the source tree's
  `scripts/preflight.ps1`. Only nine pinned rows all `PASS` with summary and exit `0` passes;
  anything else is `E_PREFLIGHT_REFUSED` with `rollback:null`, nothing written, and `steps`
  ending before `preflight_ok`. The script's stdout/stderr are in `output`/`raw`. A UI that
  lists known steps may ignore `preflight_ok`; `goggles-ui` already skips unknown names.

## 4. Reply payloads

`plugin.validate` is untagged (`P:probe.rs:31-36`), so exactly one of:
- valid: `{"valid":true,"id","abi":"natartos","exports":[],"machine":"aarch64","has_descriptor":bool,"warnings":[]}`
  (`P:probe.rs:37-46`, values at `P:probe.rs:248-254`)
- invalid: `{"valid":false,"id","reason_code":"E_…","reason","warnings":[]}`
  (`P:probe.rs:47-54`)

`exports` is sorted and de-duplicated (`P:probe.rs:216-217`); `warnings` can carry
`"no exported health signal"` (`P:probe.rs:219`) and `"no descriptor"` (`P:probe.rs:238`).

`logs.tail` returns the **last** `n` records (`P:dispatch.rs:480`), and any record whose
`level` is outside the five-value set is `E_TOOLYA_FAILED` (`P:dispatch.rs:468-479`).

`mods.list` items are sorted by `id` (`P:dispatch.rs:394`) and every record must have a
valid id, a unique id and a path under `/vendor/natartos/mods/`, else
`E_TOOLYA_FAILED` (`P:dispatch.rs:873-889`).

## 5. Failure codes

29 codes, spelled on the wire independently of the Rust names (`P:error.rs:5-62`); the
set in the previous revision was complete and correct except where noted below.

| Code | When it is raised (code path) |
| --- | --- |
| `E_UNKNOWN_CMD` | string `cmd` not one of the thirteen (`P:protocol.rs:77-94`) |
| `E_BAD_REQUEST` | invalid JSON/UTF-8, missing or non-string `cmd`, null field, unknown/duplicate/missing field, bad id/hash/range (`P:protocol.rs:70-119`) |
| `E_BAD_ENVELOPE` | response serialization failure (`P:wire.rs:18`) |
| `E_TOOLYA_MISSING` | configured executable not found (`P:tool.rs:47`) |
| `E_TOOLYA_FAILED` | toolya failed, or returned output that is not `schema:1` structured data or not valid records (`P:dispatch.rs:199-206`, `:228-239`, `:468-479`, `:873-889`) |
| `E_TOOLYA_TIMEOUT` | deadline exceeded, child tree terminated (`P:tool.rs:48`) |
| `E_DEVICE_ABSENT` | observation says `device.present == false` (`P:dispatch.rs:282-287`) |
| `E_ADB_DISABLED` | `session.adb == false` (`P:dispatch.rs:288-293`) |
| `E_NO_PRIVILEGE` | observed `session.uid` is not `0` (`P:dispatch.rs:314-322`) |
| `E_EXEC_PROBE_FAILED` | `session.exec_probe == false` (`P:dispatch.rs:331-338`) |
| `E_PLATFORM_MISSING` | `platform.installed == false` (`P:dispatch.rs:340-347`) |
| `E_BOOTCOUNT_PENDING` | nonzero native bootcount on a non-recovery mutation (`P:dispatch.rs:243-253`, `:294-303`) |
| `E_CONFIRM_REQUIRED` | confirm absent, or unsafe `safe_mode_first=false` (`P:dispatch.rs:892-896`, `:558-564`) |
| `E_CONFIRM_MISMATCH` | confirm differs, compared exact and case sensitively (`P:dispatch.rs:897-901`) |
| `E_SAFE_MODE_FAILED` | a `safe on` / `safe off` ack failed; also the rollback code when the first safe-on fails (`P:dispatch.rs:486-494`, `:509-514`) |
| `E_PLUGIN_NOT_FOUND` | plugin absent, unreadable, or not a regular file (`P:probe.rs:25-27`, `:129`) |
| `E_PLUGIN_NOT_ELF` | missing ELF magic or malformed ELF tables (`P:probe.rs:132`, `:135`, `:149`, `:171`) |
| `E_PLUGIN_WRONG_ARCH` | not ELF64 LE AArch64 ET_DYN (`P:probe.rs:143`, `:157`, `:181`) |
| `E_PLUGIN_NO_ENTRY` | no defined exported dynamic `STT_FUNC` entry (`P:probe.rs:212`) |
| `E_PLUGIN_DESCRIPTOR_INVALID` | present descriptor unreadable or invalid (`P:probe.rs:225-241`) |
| `E_PLUGIN_HASH_MISMATCH` | supplied hash differs (`P:probe.rs:244`) |
| `E_PLUGIN_INSTALL_FAILED` | plugin push ack failed (`P:dispatch.rs:591-595`) |
| `E_PLUGIN_NOT_LOADED` | loader never confirmed the requested load — **also raised for `platform.install`**, where it means the platform version/safe-off/bootcount-clear generation never confirmed (`P:dispatch.rs:669-713`) |
| `E_STATE_UNKNOWN` | required safety state unobserved (`P:dispatch.rs:275-280`, `:304-310`, `:323-329`) |
| `E_MOD_NOT_FOUND` | requested id absent from observed mods (`P:dispatch.rs:403-409`) |
| `E_PLATFORM_PACKAGE_INVALID` | offline distribution missing or invalid (`P:package.rs:110`, `P:dispatch.rs:619-620`) |
| `E_SNAPSHOT_FAILED` | destination exists / not `.png` / capture / signature / publication failed (`P:dispatch.rs:715-764`) |
| `E_BACKUP_FAILED` | the pre-install `backup` call failed, timed out, or replied with a transaction that is not verified, has a txid the restore would refuse, the wrong item count or another restore script; raised before `safe on` (`P:dispatch.rs` `Backend::backup`) |
| `E_PREFLIGHT_REFUSED` | **new code, additive.** The preflight gate did not pass: a row was `FAIL` or `UNKNOWN`, or the script's `-Json` contract could not be read (missing script/PowerShell, timeout, drift). `error.preflight.refused` names the rows; `msg` names the first `FAIL` row, else the first refusing row. Raised before the backup and before `safe on` of both installs, so nothing was written (`P:dispatch.rs` `Backend::preflight`, `preflight::verdict`). With no headset: row 1 `FAIL`. With one: row 9 is `UNKNOWN` by the script's design, so today this refuses every real install |
| `E_INTERNAL` | unclassified failure, concurrent mutation, panic or supervision failure; source site in `raw` (`P:state.rs:29-33`, `P:dispatch.rs:39-61`, `P:error.rs:117-124`) |

## 6. Framing, toolya and deadlines

- Each reply is flushed immediately (`P:wire.rs:60-64`); EOF drains accepted requests
  then exits (`P:wire.rs:55-74`). Diagnostics use stderr only (`P:wire.rs:78-84`).
- Responses are serialized completely before writing, so a half envelope is impossible
  (`P:wire.rs:14-22`).
- Toolya is invoked as an argv array on `toolya.exe`, never a shell
  (`P:tool.rs:205`), with `--no-telemetry` appended by `argv()` (`P:tool.rs:68-73`) or
  written explicitly for `adb` (`P:dispatch.rs:455`). The first element of `argv` is the
  scope word `backend-v1`, not the executable (`P:tool.rs:69`).
- One invocation at a time: a mutex serializes toolya because it holds the USB interface
  (`P:dispatch.rs:87-88`, `:166-169`).
- Deadlines: read 30 s, mutation 180 s (`P:tool.rs:16-17`); health confirmation 60 s
  total, polled at 1 s (`P:dispatch.rs:78-79`, `:676-707`). The UI watchdog is 65 s for
  reads and 1200 s for mutations (`goggles-ui/src/backend/protocol.rs:61-62`).
- Toolya structured replies are `{"schema":1,"data":…}` with unknown fields rejected
  (`P:protocol.rs:250-259`); a non-`1` schema is `E_TOOLYA_FAILED`.
- Bootcount: exactly 4 bytes read as a little-endian `u32`; zero means clear, nonzero
  means pending, any other length means unknown (`P:protocol.rs:261-265`).

## 7. Plan mode — a reply class the previous revision did not mention

`--plan` (`P:main.rs:26`) replaces every handler with `dispatch::plan`
(`P:dispatch.rs:144-148`), so **any** of the thirteen commands can return
`{"argv":[[…],…],"validation":null|<validate report>}` (`P:dispatch.rs:767-871`,
literal at `:870`). It sends nothing, and `plugin.install` / `platform.install` still run
their local validation and `confirm` comparison before answering
(`P:dispatch.rs:797-800`, `:816`).

Plan replies also carry a `preflight` key (**new field, additive**):
`{"argv":[<powershell>, "-NoProfile", …, "-Json"],"enforced":"…","refuses":"…","code":"E_PREFLIGHT_REFUSED"}`.
The gate is named, not run: running it would talk to the headset (`P:dispatch.rs` `plan`).

## 8. PLB1 bulk frame (binary)

Verified against the encoder `Plb1Build::encode` (`V:g3-duml/src/capture.rs:112-132`),
its mirror parser (`V:g3-duml/src/capture.rs:55-82`), the constants
(`V:g3-duml/src/spec.rs:66-77`), and an actual run of the CLI encoder. In this
section `capture.rs` means `V:g3-duml/src/capture.rs`.

Field order and widths — **`role u8`, then `field_a u16`, `field_b u32`, `field_c u32`,
`field_d u32`, `field_e u16`**, all little endian, plus a derived `payload_len u16`:

| Offset | Width | Field | Evidence |
| --- | --- | --- | --- |
| 0..4 | 4 | magic `0x3142_4C50` → ASCII `"PLB1"` | `V:g3-duml/src/spec.rs:68`, `capture.rs:120` |
| 4 | 1 | version, must be `1` | `V:g3-duml/src/spec.rs:72`, `capture.rs:60`, `:121` |
| 5 | 1 | `role` (u8) | `V:g3-duml/src/capture.rs:91-92`, `:122` |
| 6..8 | 2 | `field_a` (u16 LE) | `V:g3-duml/src/capture.rs:93-94`, `:123` |
| 8..12 | 4 | `field_b` (u32 LE) | `V:g3-duml/src/capture.rs:95-96`, `:124` |
| 12..16 | 4 | `field_c` (u32 LE) | `V:g3-duml/src/capture.rs:97-98`, `:125` |
| 16..20 | 4 | `field_d` (u32 LE) | `V:g3-duml/src/capture.rs:99-100`, `:126` |
| 20..22 | 2 | `payload_len` (u16 LE) — **derived from `payload.len()`, never a caller field** | `V:g3-duml/src/spec.rs:74`, `capture.rs:118`, `:127` |
| 22..24 | 2 | `field_e` (u16 LE) | `V:g3-duml/src/capture.rs:101-102`, `:128` |
| 24..24+n | n | payload, raw bytes | `V:g3-duml/src/capture.rs:130` |

- Header is exactly 24 bytes (`V:g3-duml/src/spec.rs:70`), so
  `total == payload_len + 24`, SPECIFIED by the encode and by the CLI test
  (`V:g3-duml/src/capture.rs:106`, `V:g3-cli/src/main.rs:943-949`).
- Payload ceiling is `0x300` = 768 bytes (`V:g3-duml/src/spec.rs:76`). Above it,
  `PayloadTooLong` is returned and **no bytes are produced** — no truncation, no clamp
  (`V:g3-duml/src/capture.rs:112-115`, `V:g3-cli/src/main.rs:361-363`,
  `:380-385`).
- The parser rejects short frames, a wrong magic or version, an excess length, and any
  trailing byte (`V:g3-duml/src/capture.rs:55-72`, tests `:329-359`).
- Nothing sends PLB1 yet: the CLI encodes and prints only
  (`V:g3-cli/src/main.rs:619-643`).

Ground truth from the real encoder
(`g3ctl plb1 --role 127 --a 1 --b 2 --c 3 --d 4 --e 5 --payload-hex 616263`, run
against `V:g3ctl/target/debug/g3ctl.exe`):

```
total=27 504c4231017f010002000000030000000400000003000500616263
         PLB1 ^^ ^^ ^^^^^ ^^^^^^^^^^ ^^^^^^^^^^ ^^^^^^^^^^ ^^^^^ ^^^^^ payload
              |  |  a=1    b=2        c=3        d=4        len=3 e=5
              |  role=0x7f
              version=1
```

A second run (`--role 1 --a 258 --b 4294967295 --c 16 --d 32 --e 65535 --payload-hex ""`)
printed `total=24 504c423101010201ffffffff10000000200000000000ffff`, which confirms the
offsets at their full width and that an empty payload is legal (`len=0`).

## 9. DUML V1 frame (control channel) — SPECIFIED from the vendor's own builder

**Corrected 2026-12-06** against the vendor's builder `sub_140155868` in
`transport-research/07-references/implementation reference/device-layer-FULL.c:41324-41369`, our shipped test
vector (`TOOLYA:contract.rs:86`), and the reply matcher the ADB enable path actually used
(`transport-research/07-references/upstream/toolya/cli/src/usb.rs:304`). The previous revision of
this section carried the `g3-duml` crate's offsets, one byte out, and a 255-byte ceiling
that the builder contradicts. Full working is `docs/CONFLICT-RESOLUTIONS.md` § 5.

| Byte | Content | Evidence |
| --- | --- | --- |
| 0 | magic `0x55` | `device-layer-FULL.c:41349` `*(_BYTE *)*p_traits = 85;` |
| 1 | total frame length, low 8 bits | `:41337` `n0x3FF = … + 13LL;` then `:41350` `*(_BYTE *)(*p_traits + 1LL) = n0x3FF;` |
| 2 | `(len >> 8) & 0x03 \| 0x04` — high 2 length bits, bit 2 a constant version marker | `:41351` `*(_BYTE *)(*p_traits + 2LL) = BYTE1(n0x3FF) & 3 \| 4;` |
| 3 | CRC-8 over bytes `[0,3)`, seed `0x77` | `:41353` `sub_140155808((char *)*p_traits, 3u, v6)`, seed at `:41348` `LOBYTE(v6) = 119` |
| 4 | **source** — `0x2A` from the PC in the only frame that ever enabled ADB | `:41355` copies header byte 0; `TOOLYA:lib.rs:70` `HOST: u8 = 0x2A`; `contract.rs:86` test vector byte 4 = `2a` |
| 5 | **destination** — `0x1B`, the goggles | `:41356` copies header byte 1; `contract.rs:20` `target: 0x1b` |
| 6-7 | **sequence**, u16 little-endian | `:41357-41358` copy header bytes 2 and 3; `lib.rs:103` writes `seq & 0xFF` then `seq >> 8`; test vector bytes 6-7 = `11 27` = `0x2711` |
| 8 | **flags / ack** — `0x40` on our request, `0x80` response bit, `0xC0` on the accepted reply | `:41359` copies header byte 32; `lib.rs:103` writes `ack`; `usb.rs:304` `r[8] == 0xC0 && r[10] == cid` |
| 9 | `command_set` | `:41361-41365` two-byte loop from header offset 4; test vector byte 9 = `07` |
| 10 | `command_id` | same loop, header offset 5; test vector byte 10 = `64` |
| 11.. | payload | builder appends from header offset 6 |
| `len-2`, `len-1` | CRC-16 over `[0, len-2)`, seed `0x3692`, low then high | `:41367` `sub_1401557A8(…, 0x3692u)`; `:41368` `*(v8 - 2) = v9`; `:41369` `HIBYTE(v9)` |

Ceiling: **`0x3FF` = 1023 bytes total** (1010 payload) — `:41338` `if ( n0x3FF > 0x3FF )`
throws `"DUML frame exceeds V1 length"`. Not 255: one length byte would make the ceiling
`0xFF`, but the builder writes two, and a 14-byte vector with a 1-byte payload
(`55 0e 04 66 2a 1b 11 27 40 07 64 01 34 9d`, `contract.rs:86`) cannot be a
255-byte-ceiling encoding of anything else. Overhead is 13 bytes either way.

Two constants in the `g3-duml` crate remain unbacked by any reference and are marked, not
adopted: `ADDR_APP = 0xAA` (`V:g3-duml/src/spec.rs:20`; its cited `devlow_all.c` is not
in this tree) and the flag values at byte 4 of that crate's model. The `0x2A` in the
working vector is the value that has actually switched a device.

Bulk data does not travel on this channel (`V:g3-duml/src/spec.rs:37-42`).

## 10. Conflict that remains in the source document

`C:225` carries the heading `### 13. platform.recover` and appears **before**
`### 12. adb.enable` at `C:239`, while `C:3` calls `adb.enable` "the twelfth command".
Both statements are in the source; this file does not silently renumber either. The code
has no ordering (`P:protocol.rs:13-52`), so the numbering is cosmetic only.

**Count, settled:** the set is **thirteen**, and both "twelve" sentences are history about
the brief, not a live count. `grep -c '^### ' CONTRACT.md` → **13** headings; the command
renames in `P:protocol.rs` are thirteen (`:14` … `:50`; the fourteenth `serde(rename` hit is
`:241` `rename_all` on a reply struct). `C:245` "eleven named commands versus twelve
requested" records the brief `platform.recover` arrived after, which is why `adb.enable`
was called "the twelfth". Any document saying our contract ships twelve commands is wrong
(see `docs/CONFLICT-RESOLUTIONS.md` § 8).

`C` freezes nothing: `grep -c -i frozen CONTRACT.md` returns 0. The "v1, new fields
only" rule lives in `AGENTS.md`, not in the contract itself — and it is a real rule there
(`AGENTS.md:40-41`), so both statements are true of their own document. Not a conflict:
`docs/CONFLICT-RESOLUTIONS.md` § 9.

---

## Verification

Legend: `P:` = `reference/goggles-backend/src`,
`C:` = `reference/goggles-backend/CONTRACT.md`,
`V:` = `reference/transport-baseline/crates`, `UI:` = `reference/goggles-ui/src`.
`WRONG` rows state the previous text, then the corrected value and its proof.

| Claim (previous revision) | Status | file:line |
| --- | --- | --- |
| Success envelope is `{"ok":true,"data":…}` | SPECIFIED | `P:protocol.rs:158-163` |
| Failure envelope omits `data` instead of sending `null` (previous text was silent) | SPECIFIED (was omitted) | `P:protocol.rs:160-163` |
| `error.code/.msg/.raw/.output` always present | SPECIFIED | `P:error.rs:66-69` |
| `steps`/`rollback` only for `plugin.install`/`platform.install` failures | SPECIFIED | `P:protocol.rs:149-154`, `P:dispatch.rs:152-153` |
| `error.rollback` is present but may be `null` (previous text implied an object) | WRONG → `Option<Option<Rollback>>`, key present with JSON `null` | `P:error.rs:73`, `P:dispatch.rs:121` |
| `rollback` object is `{attempted,safe_mode,code}` | SPECIFIED | `P:error.rs:76-81` |
| `raw` has no markers, no truncation | WRONG → true for non-internal codes only; `E_INTERNAL` appends `file:line` sites | `P:dispatch.rs:179-187`, `P:tool.rs:53-57`, `P:error.rs:118-123` |
| `raw` = stdout then stderr per invocation, no separator | SPECIFIED | `P:tool.rs:27-29` |
| `exit_code` null for killed/unstarted | SPECIFIED | `P:tool.rs:104`, `:193`, `:396` |
| `E_BAD_ENVELOPE` generic envelope on serialization failure | SPECIFIED | `P:wire.rs:16-19` |
| Parse failures carry no `steps`/`rollback` | SPECIFIED | `P:wire.rs:44-51` |
| One request per line, one reply per request, in input order | SPECIFIED | `P:wire.rs:29-55`, `:55` |
| Second concurrent mutation refused, not queued | SPECIFIED | `P:state.rs:27-38` |
| Every reply flushed immediately; EOF drains then exits | SPECIFIED | `P:wire.rs:60-64`, `:55-74` |
| Diagnostics on stderr only | SPECIFIED | `P:wire.rs:78-84`, `P:main.rs:46` |
| `E_UNKNOWN_CMD` only for an unknown string `cmd`; missing/non-string `cmd` is `E_BAD_REQUEST` | SPECIFIED | `P:protocol.rs:77-94` |
| Thirteen command names, no more, no fewer | SPECIFIED | `P:protocol.rs:13-52` |
| An explicit `null` on an optional field is a bad request (previous text was silent) | SPECIFIED (was omitted) | `P:protocol.rs:95-100` |
| `status` reply is an object with `device`,`session`,`platform` | SPECIFIED but incomplete → subfields documented in §3 | `P:protocol.rs:183-212` |
| `status` never fails; degraded reply is `unknown` with `selinux:"unknown"` | SPECIFIED | `P:dispatch.rs:353-363`, `P:protocol.rs:214-225` |
| `mods.list` items have `id`,`name`,`enabled`,`path` | WRONG → `enabled` is `string\|null`; also sorted by id and path-validated | `P:protocol.rs:227-234`, `P:dispatch.rs:394`, `:873-889` |
| `mods.list` needs a gate (previous text said "no mutation", implying no device state needed) | WRONG → requires device, adb and installed platform | `P:dispatch.rs:389` |
| `mods.set` reply `{}`, no confirmation | SPECIFIED | `P:dispatch.rs:397-418` |
| `mods.set` is an idempotent end state | SPECIFIED | `P:dispatch.rs:410` |
| `mods.set enabled:false` is not refused by a pending bootcount | SPECIFIED (was omitted) | `P:dispatch.rs:398`, `:261-263` |
| `plugin.validate` reply `valid:true,id,abi:"natartos",exports[],machine:"aarch64",has_descriptor,warnings[]` | SPECIFIED | `P:probe.rs:37-46`, `:248-254` |
| `plugin.validate` invalid reply `valid:false,id,reason_code,reason,warnings[]` | SPECIFIED | `P:probe.rs:47-54` |
| `plugin.validate` is offline and always answers | SPECIFIED | `P:dispatch.rs:365-369`, `P:probe.rs:260-264` |
| `plugin.install` fields incl. `safe_mode_first` default true | SPECIFIED | `P:protocol.rs:25-32`, `:53-55` |
| `plugin.install` confirm equals validation id, compared before any device step | SPECIFIED | `P:dispatch.rs:550-554` |
| `plugin.install` reply `installed,id,loaded,steps` | SPECIFIED | `P:dispatch.rs:604` |
| `plugin.install` step list `validated,safe_on,pushed,safe_off,restarted,health_ok` | SPECIFIED | `P:dispatch.rs:556`, `:584`, `:596`, `:598`, `:600`, `:603` |
| `safe_on` omitted only when `safe_mode_first=false` and safe mode already on | SPECIFIED | `P:dispatch.rs:558-564`, `:578-585` |
| `platform.install` confirm `"install"`, reply `{}` | SPECIFIED | `P:dispatch.rs:617`, `:645` |
| `platform.install` step list `prepared,safe_on,installed,safe_off,restarted,health_ok` | SPECIFIED | `P:dispatch.rs:621`, `:628`, `:637`, `:639`, `:641`, `:644` |
| `platform.install` never downloads | SPECIFIED | `P:dispatch.rs:619-620`, no network call in `P:package.rs` |
| `platform.uninstall` confirm `"uninstall"`, reply `{}` | SPECIFIED | `P:dispatch.rs:420`, `:425` |
| `platform.uninstall` leaves safe mode on (previous text was silent) | SPECIFIED (was omitted) | `P:dispatch.rs:422` |
| `platform.recover` confirm `"recover"`, reply `{}`, clears bootcount, single path | SPECIFIED | `P:dispatch.rs:427-436`, `C:227` |
| `platform.recover` skips bootcount and exec-probe gates | SPECIFIED | `P:dispatch.rs:432`, `:261-263`, `:331-338` |
| `safe.set` confirm required only for `on:false` → `"safe-off"` | SPECIFIED | `P:dispatch.rs:438-440` |
| `safe.set` gates differ by direction (`on:false` checks platform+bootcount+exec probe) | SPECIFIED (was omitted) | `P:dispatch.rs:441` |
| `reboot` confirm `"reboot"`, reply `{}` | SPECIFIED | `P:dispatch.rs:446`, `:450` |
| `adb.enable` confirm `"enable-adb"`, invokes `adb --yes --no-telemetry`, reply `{}` | SPECIFIED | `P:dispatch.rs:452-462` |
| `adb.enable` performs no device gate (previous text was silent) | SPECIFIED (was omitted) | `P:dispatch.rs:452-462` |
| `logs.tail` `n` in `0..10000` | SPECIFIED → `0..=10000`, type `u64` | `P:protocol.rs:47`, `:112` |
| `logs.tail` reply `t:string\|null`, `level`, `msg` | SPECIFIED but incomplete → `level` limited to `info,warn,debug,error,unknown`, returns the last n | `P:protocol.rs:235-241`, `P:dispatch.rs:468-480` |
| `snapshot` reply `path:string` absolute, no device mutation | SPECIFIED | `P:dispatch.rs:765`, `P:protocol.rs:139-147` |
| `snapshot` refuses an existing destination and a non-`.png` name (previous text was silent) | SPECIFIED (was omitted) | `P:dispatch.rs:715-726` |
| `snapshot` publishes atomically by hard link after a PNG signature check | SPECIFIED | `P:dispatch.rs:750`, `:757-764` |
| 28 failure codes, complete set | SPECIFIED | `P:error.rs:5-62` (28 renames, 28 doc rows) |
| `E_PLUGIN_NOT_LOADED` means "current loader session never established plugin load" | WRONG → also raised when `platform.install` health never confirms | `P:dispatch.rs:669-713` |
| `E_STATE_UNKNOWN` guards unobserved safety state | SPECIFIED | `P:dispatch.rs:275-280`, `:304-310`, `:323-329` |
| `E_INTERNAL` covers concurrent mutation and carries a source site | SPECIFIED | `P:state.rs:29-33`, `P:error.rs:117-124` |
| `confirm` compared exact, case sensitive, no trim, before any subprocess | SPECIFIED | `P:dispatch.rs:890-904`, `:550-554`, `:617-622` |
| Toolya called as an argv array on `toolya.exe`, never a shell, always `--no-telemetry` | SPECIFIED → first argv element is the scope word `backend-v1` | `P:tool.rs:68-73`, `:205`, `P:dispatch.rs:455` |
| Deadlines 30 s read / 180 s mutation / 60 s health | SPECIFIED | `P:tool.rs:16-17`, `P:dispatch.rs:78` |
| UI watchdog 65 s read / 1200 s mutation | SPECIFIED | `UI:backend/protocol.rs:61-62` |
| Toolya structured reply is `schema:1` with unknown fields rejected | SPECIFIED | `P:protocol.rs:250-259` |
| Bootcount is a 4-byte little-endian u32; other lengths are unknown | SPECIFIED | `P:protocol.rs:261-265` |
| Plan mode is inspection only and never authorizes execution | SPECIFIED | `P:dispatch.rs:144-148` |
| Plan-mode reply `{"argv":…,"validation":…}` for any command (previous text never described it) | SPECIFIED (was omitted) | `P:dispatch.rs:767-871`, `P:main.rs:26` |
| `--version` prints non-envelope text to stdout before serving (previous text claimed no unsolicited stdout) | WRONG → true only for the served protocol; startup prints `gogglesctl-backend <ver>` | `P:main.rs:27-32` |
| PLB1 frame layout (previous text described no PLB1 frame at all) | WRONG → 24-byte header, `PLB1`+version+`u8 role`+`u16 a`+`u32 b`+`u32 c`+`u32 d`+`u16 payload_len`+`u16 e` | `V:g3-duml/src/capture.rs:112-132` |
| PLB1 magic is ASCII `PLB1` (little-endian `0x3142_4C50`) | SPECIFIED | `V:g3-duml/src/spec.rs:68`, observed run §8 |
| PLB1 version byte is 1, at offset 4 | SPECIFIED | `V:g3-duml/src/spec.rs:72`, `V:g3-duml/src/capture.rs:60` |
| PLB1 `role` is u8 at offset 5 | SPECIFIED | `V:g3-duml/src/capture.rs:91-92`, `:122`, observed run §8 |
| PLB1 field widths/order `u16,u32,u32,u32,u16` at 6/8/12/16/22 | SPECIFIED | `V:g3-duml/src/capture.rs:93-102`, `:123-128`, observed run §8 |
| PLB1 `payload_len` is a u16 at offset 20 and is derived, not a caller field | SPECIFIED | `V:g3-duml/src/spec.rs:74`, `V:g3-duml/src/capture.rs:118`, `:127` |
| PLB1 header is 24 bytes, total = payload + 24 | SPECIFIED | `V:g3-duml/src/spec.rs:70`, `V:g3-cli/src/main.rs:943-949` |
| PLB1 payload ceiling 0x300 = 768; oversize emits no bytes | SPECIFIED | `V:g3-duml/src/spec.rs:76`, `V:g3-duml/src/capture.rs:112-115`, `V:g3-cli/src/main.rs:361-363` |
| PLB1 parse rejects short/trailing/bad-version/excess frames | SPECIFIED | `V:g3-duml/src/capture.rs:55-72`, `:329-359` |
| CLI `plb1` encodes but sends nothing | SPECIFIED | `V:g3-cli/src/main.rs:619-643` |
| PLB1 `role` and `field_a..field_e` meanings | UNVERIFIED — check: capture one real bulk transfer (`plb1` against live USB with a bulk writer, or a device-side trace) and compare which field changes per direction | `V:g3-duml/src/capture.rs:91-102` |
| 768 is the device's own limit rather than a conservative local bound | UNVERIFIED — check: send a 769-byte payload from a live bulk writer and read the device rejection | `V:g3-duml/src/spec.rs:76` |
| DUML magic `0x55`, level-1 length byte, byte-4 flags, byte-5 source, byte-6 destination | **WRONG** → byte 4 is **source** (`0x2A`), byte 5 **destination** (`0x1B`), bytes 6-7 **sequence** LE, byte 8 **flags/ack** (`0xC0` on the accepted reply) | `device-layer-FULL.c:41354-41361`; `TOOLYA:lib.rs:70,103`; `usb.rs:304`; `contract.rs:86` |
| DUML frame ceiling `0xFF` (255) | **WRONG** → `0x3FF` (1023) total, 1010 payload; the builder throws above it | `device-layer-FULL.c:41337-41340` `if ( n0x3FF > 0x3FF )` … `"DUML frame exceeds V1 length"` |
| `V:g3-duml/src/spec.rs:42` `VERIFIED_MAX_FRAME_LEN = 0xFF` is the device's limit | **WRONG, already fixed in the current crate copy** → `transport-research/06-build/g3ctl/crates/g3-duml/src/spec.rs:46` `MAX_FRAME_LEN: usize = 0x3FF`; the `g3ctl/` copy at `:42` still carries `0xFF` | `grep -n MAX_FRAME_LEN` on both copies |
| DUML version marker `0x04` at byte 2, payload at 11, 13-byte minimum | SPECIFIED | `V:g3-duml/src/capture.rs:12-17` |
| DUML CRC seeds `0x77` / `0x3692` are the device's real seeds | UNVERIFIED — code pins them but both are marked `// FILL:`; check against a captured, CRC-valid frame | `V:g3-duml/src/spec.rs:400-406` |
| `C` numbers `platform.recover` as §13 before §12 `adb.enable` | SPECIFIED | `C:225`, `C:239`, `C:3` |
| `C` never freezes the schema ("new fields only" is not stated) | SPECIFIED | `grep -i frozen C` → 0 matches; rule lives in `AGENTS.md` |
