# g3ctl-CLI — complete CLI reference, generated from the source and the running binary

Read-only. No source file was changed to produce this document.

## 0. Provenance of every claim in this file

| Item | Value | Grade |
|---|---|---|
| Source read end to end | `reference/transport-baseline/crates/g3-cli/src/main.rs` (1000 lines) | SPECIFIED (read in full, `wc -l` = 1000) |
| Supporting sources read | `g3-duml/src/spec.rs`, `g3-duml/src/capture.rs`, `g3-dcs/src/{lib,error,fragment,staging,primitives}.rs`, `g3-usb/src/{transport,target,error}.rs`, `PROTOCOL.md`, `README.md` | SPECIFIED |
| Binary | `reference/transport-baseline/target/debug/g3ctl.exe`, sha256 `c452bba67ddde5b5699f10b77a87821371573c31b141bbe55b9420d615aca670` | SPECIFIED (`sha256sum`) |
| Rebuilt before running | `cargo build -p g3-cli` → `Finished \`dev\` profile [unoptimized + debuginfo] target(s) in 0.72s` | SPECIFIED |
| Toolchain | `cargo 1.99.1 (5f94df478 2026-08-27)`, `rustc 1.99.1 (58cf8f9c3 2026-10-13)` | SPECIFIED |
| Runs captured | every invocation quoted below, each with its exit code taken from `echo "EXIT=$?"` | SPECIFIED |
| Capture time | 2026-12-06T22:27Z | SPECIFIED (`date -u`) |
| Host | Windows, Git Bash (MSYS2 argument translation active — see §8.1) | SPECIFIED |

Path shorthand used below: `main.rs` = `crates/g3-cli/src/main.rs` inside the workspace
`reference/transport-baseline/`; `transport.rs` = `crates/g3-usb/src/transport.rs`;
`capture.rs` = `crates/g3-duml/src/capture.rs`; `spec.rs` = `crates/g3-duml/src/spec.rs`;
`staging.rs`, `fragment.rs`, `error.rs` = the files of that name under `crates/g3-dcs/src/`;
`g3-usb/src/error.rs` is always cited in full because it shares the bare name with the DCS one.

Every example below was run as `./target/debug/g3ctl.exe …` from the workspace root. Shell
prompts are shown as `$ g3ctl …` for brevity.

## 1. Invocation model

`main` (`main.rs:64`) collects `env::args().skip(1)` — there is **no argv[0] handling, no config
file, no environment variable, no stdin read, and no `--help`**. The first token is the
subcommand; everything after it is parsed by that subcommand's arm.

| Fact | Evidence | Grade |
|---|---|---|
| `--help` is not a flag; it is an unknown subcommand | `$ g3ctl --help` → `g3ctl: unknown subcommand "--help"` (exit 2); `parse` matches only the six names (`main.rs:206-269`) | SPECIFIED |
| No subcommand → usage error + full usage text on stderr | `main.rs:65-71`; run below | SPECIFIED |
| Usage text is the `USAGE` const, `main.rs:45-62`, printed only for `CliError::Usage` (`main.rs:69-71`) | `main.rs:45-62`, `:69-71` | SPECIFIED |
| Errors go to stderr as `g3ctl: <error>` | `main.rs:67` | SPECIFIED |
| Data output goes to stdout via `println!` | `main.rs:443-449`, `553-561`, `593-598`, `631-641` | SPECIFIED |
| No shell completion, no `--version`, no aliases | absence in `main.rs:200-269` | SPECIFIED |

### 1.1 Exit codes

Two constants, `main.rs:40` and `main.rs:43`, mapped by `CliError::exit_code` (`main.rs:133-139`).

| Code | Constant | Trigger | Grade |
|---|---|---|---|
| `0` | `ExitCode::SUCCESS` | `run` returned `Ok` (`main.rs:66`) | SPECIFIED |
| `2` | `EXIT_USAGE = 2` (`main.rs:40`) | `CliError::Usage(_)` only — i.e. a *parse* failure (`main.rs:136`) | SPECIFIED |
| `1` | `EXIT_FAILURE = 1` (`main.rs:43`) | everything else: `Usb`, `Dcs`, `Duml`, `Io` (`main.rs:137`) | SPECIFIED |

Two consequences that are easy to get wrong, both observed:

| Case | Exit | Why it is not 2 | Grade |
|---|---|---|---|
| `--timeout-ms 0` / `6000` | **1** | range check happens in `validate_timeout` (`transport.rs:265`), which returns `g3_usb::Error::InvalidTimeout`; `parse` calls it at `main.rs:225`/`:243` so it fails during parsing but is wrapped as `CliError::Usb` (`impl From<g3_usb::Error>`, `main.rs:156-160`) → exit 1 | SPECIFIED (`g3ctl push … --timeout-ms 0` → `EXIT=1`) |
| staging-name / path / archive policy rejection | **1** | returned as `g3_dcs::Error`, `main.rs:543`/`:549`/`:585` → `CliError::Dcs` → exit 1 | SPECIFIED |

### 1.2 Missing subcommand, verbatim

```
$ g3ctl
g3ctl: missing subcommand

g3ctl <command> [options]

commands:
  devices                              enumerate DUSS candidates
  doctor                               print protocol constants and open gaps
  push <local> [remote-name]           stage a local archive on the device
  pull <remote-path> <local> --length <bytes>
                                       read a file back from the device
  exec <command...>                    run a command on the device
  plb1 --role <n> --a <n> --b <n> --c <n> --d <n> --e <n> --payload-hex <hex>
                                       encode one PLB1 frame and print its bytes

options:
  --dry-run                            push/pull: stop before touching USB
                                       plb1: report the plan, send nothing
  --timeout-ms <ms>                    bulk timeout, 50..=5000

EXIT=2
```

## 2. Dispatch table

`parse` (`main.rs:200`) → `run` (`main.rs:174`).

| Subcommand | Parse arm | Positionals | `Command` variant | Handler | Touches `UsbBus`? | Outcome today |
|---|---|---|---|---|---|---|
| `devices` | `main.rs:207` | none (`reject_positionals`, `:387`) | `Devices` | `devices()` `main.rs:434` | yes, `enumerate()` `:436` | always exit 1 |
| `doctor` | `main.rs:211` | none | `Doctor` | `doctor()` `main.rs:457` | yes, `enumerate()` `:487`; failure is printed, not fatal | always exit 0 |
| `push` | `main.rs:215` | 1–2 | `Push` | `push()` `main.rs:532` | **no** | exit 0 with `--dry-run`, else exit 1 |
| `pull` | `main.rs:241` | exactly 2 | `Pull` | `pull()` `main.rs:578` | **no** | exit 0 with `--dry-run`, else exit 1 |
| `exec` | `main.rs:255` | ≥1 | `Exec` | `exec()` `main.rs:609` | **no** | always exit 1 |
| `plb1` | `main.rs:268` | none | `Plb1` | `plb1()` `main.rs:623` | **no** | exit 0 unless a flag is bad |

`grep -n "bulk_exchange\|\.bind(\|bulk_open\|\.release(\|enumerate()" main.rs` returns only
`:436` and `:487` — **`bind`, `release`, `bulk_open` and `bulk_exchange` are never called by the
CLI at all**, on any subcommand. SPECIFIED.

## 3. Flags, by type and default

Numeric flags are parsed through the generic `flag_number<T: FromStr>` (`main.rs:332`), so the
integer width is the Rust type in the table — an out-of-range value is a *parse* failure.

| Flag | Value type | Default | Accepted by | Parse site | Grade |
|---|---|---|---|---|---|
| `--dry-run` | none (bool toggle) | `false` (`Options::default`, `main.rs:113-121`) | `push`, `pull`, `plb1` | `main.rs:403`, `:290` | SPECIFIED |
| `--timeout-ms <ms>` | `u32`, range `50..=5000` | `1000` (`DEFAULT_BULK_TIMEOUT_MS`, `target.rs:60`) | `push`, `pull` | `main.rs:405-415`; range at `main.rs:225`/`:243` → `transport.rs:265` | SPECIFIED |
| `--length <bytes>` | `usize`, `> 0`, `<= 67108864` | none — **required** | `pull` only (`allow_length` = `true` at `main.rs:241`) | `main.rs:414-421` | SPECIFIED |
| `--payload-hex <hex>` | even-length hex string, `≤ 768` decoded bytes | none — **required**; `""` is legal | `plb1` only | `main.rs:296-302` → `decode_payload_hex` `:347` | SPECIFIED |
| `--role <n>` | `u8` | none — required | `plb1` only | `main.rs:292` | SPECIFIED |
| `--a <n>` | `u16` | none — required | `plb1` only | `main.rs:293` | SPECIFIED |
| `--b <n>` | `u32` | none — required | `plb1` only | `main.rs:294` | SPECIFIED |
| `--c <n>` | `u32` | none — required | `plb1` only | `main.rs:295` | SPECIFIED |
| `--d <n>` | `u32` | none — required | `plb1` only | `main.rs:296` | SPECIFIED |
| `--e <n>` | `u16` | none — required | `plb1` only | `main.rs:297` | SPECIFIED |

Rejected-flag behaviour is uniform: any token starting with `--` that the arm does not know is
`CliError::Usage(format!("unknown flag {other:?}"))` (`main.rs:303` for `plb1`, `:423` for
`push`/`pull`). `devices`/`doctor` reject *any* extra token, flags included, because they never
call `parse_options` (`main.rs:207-213`).

## 4. Constants the CLI enforces

| Constant | Value | Defined | Used by |
|---|---|---|---|
| `DEFAULT_BULK_TIMEOUT_MS` | `1000` | `target.rs:60` | default `--timeout-ms` |
| `MIN_BULK_TIMEOUT_MS` / `MAX_BULK_TIMEOUT_MS` | `50` / `5000` | `target.rs:54`, `:57` | `validate_timeout` `transport.rs:265` |
| `MAX_ARCHIVE_SIZE` | `67108864` (64 MiB) | `fragment.rs:18` | `read_bounded` bound `main.rs:538` |
| `MIN_FRAGMENT_LEN` / `MAX_FRAGMENT_LEN` | `64` / `1024` | `fragment.rs:21`, `:29` | `FragmentPlan::new(data.len(), MAX_FRAGMENT_LEN)` `main.rs:540`, `:586` |
| `MAX_FRAGMENT_COUNT` | `2048` | `fragment.rs:34` | `FragmentPlan::new` `fragment.rs:111-116` |
| **effective max push size** | **2097152 bytes (2 MiB)** | derived: `2048 × 1024` | see §7.1 — the 64 MiB bound is *not* reachable |
| `MAX_PATH_LEN` | `255` | `staging.rs:40` | `check_remote_path` `main.rs:658-663`; `StagingName::remote_path` `staging.rs:103-115` |
| `MAX_BASENAME_LEN` | `64` | `staging.rs:34` | `StagingName::new` `staging.rs:58` |
| `REMOTE_STAGING_DIR` | `/blackbox/upgrade/` | `staging.rs:28` | `remote_path()` `staging.rs:112-113` |
| `STAGING_PREFIX` / `PARTIAL_SUFFIX` | `g3-upload-` / `.g3part` | `staging.rs:22`, `:25` | `StagingName` `:71`, `:74`, `:118-123` |
| basename alphabet | `abcdefghijklmnopqrstuvwxyz0123456789_.-` | `staging.rs:42` | `StagingName::new` `:64-70`, `from_identifier` `:87-93` |
| `pb1::MAX_PAYLOAD` | `768` (`0x300`) | `spec.rs:66-77` (`pub mod pb1`) | `decode_payload_hex` `main.rs:361-363`, `Plb1Build::encode` `capture.rs:113` |
| `pb1::HEADER_LEN` | `24` | `spec.rs:70` | `Plb1Build::encode` `capture.rs:119` |
| `MAX_BULK_FRAME` | `16384` | `target.rs:50` | printed by `doctor` only; never enforced on a frame the CLI builds |

## 5. `devices`

**Purpose.** Enumerate DUSS candidates and print what the command-role gate sees
(`main.rs:433-434`). Success output format: `interface {n} alt {n} class 0x.. subclass 0x..
protocol 0x.. identity {:?} serial {:?}` (`main.rs:442-452`).

**Flags.** None. Any argument at all is a usage error (`reject_positionals`, `main.rs:387-392`).

**Exit codes.** `0` if a candidate list is returned (unreachable today), `1` for every other path.

| Path | Line | Behaviour | Exit | Grade |
|---|---|---|---|---|
| empty candidate list | `main.rs:437-439` | `Error::TargetNotFound`, Display `DJI physical USB parent was not found` (`g3-usb/src/error.rs:125`) | 1 | SPECIFIED by code; **unreachable**, because `enumerate` errors first |
| backend absent | `main.rs:436` → `transport.rs:136` | `Error::Unsupported { what: NO_BACKEND }` | 1 | SPECIFIED (run below) |

```
$ g3ctl devices
g3ctl: unsupported: libusb0 backend: no native USB binding is compiled into this build
EXIT=1
```

**Bad input.**

| Input | Output (first line, verbatim) | Exit |
|---|---|---|
| `g3ctl devices extra` | `g3ctl: devices takes no arguments` + usage | 2 |
| `g3ctl devices --dry-run` | `g3ctl: devices takes no arguments` + usage | 2 |

Two real examples are therefore the only two reachable ones; there is no successful run to quote
and this document will not invent one.

## 6. `doctor`

**Purpose.** Print the protocol constants, their provenance-independent values, the vendor
primitive list, and every unrecovered gap; then run a DUML frame round-trip self-test
(`main.rs:456-457`, `duml_self_test` `main.rs:509`). Always succeeds — the absent backend is
reported, not raised (`main.rs:486-490`).

**Flags.** None (`reject_positionals`, `main.rs:211-213`; `g3ctl doctor --dry-run` →
`g3ctl: doctor takes no arguments`, exit 2).

**Exit codes.** `0`, except a self-test mismatch (`main.rs:519-523`) which would give `1`; that
branch has never been observed. The self-test compares `Frame::request(...)` encode→decode against
the original (`main.rs:510-518`).

**Example, run verbatim:**

```
$ g3ctl doctor
g3ctl doctor
  target        VID 0x2ca3 PID 0x0020 (Goggles 3)
  duss function class 0xff subclass 0x43 protocol 0x01
  identity      requires prefix "zv902 gl Ver."
  bulk          frame <= 16384 bytes, timeout 50..=5000 ms
  duml          magic 0x55, V1 payload <= 56 bytes
  dcs           archive <= 67108864 bytes, fragment <= 1024 bytes, fragments <= 2048
  staging       directory "/blackbox/upgrade/"
  path bound    255 bytes
  self-test     a 12 byte DUML frame round-trips

backend:
  enumerate unavailable: unsupported: libusb0 backend: no native USB binding is compiled into this build

vendor primitives (0x00209dee):
  usb.bind usb.release bulk.open bulk.exchange bulk.close duml.send stock.stage.begin stock.stage.commit stock.stage.abort stock.read stock.discard stock.stage.small stock.bootstrap.launch stock.identity

open gaps (see PROTOCOL.md for the full FILL list):
  - libusb0 binding: usb.bind / usb.release / bulk.open / bulk.exchange
  - DUSS identity string readout and the physical-parent serial
  - DUML CRC seeds, response/encryption bit positions, command allowlist
  - DCS vb? token roles, fragment and status encodings, lost-list bytes
  - on-device exec allowlist (the vendor names one approved command)
EXIT=0
```

Cross-check: 14 primitives are printed, matching `Primitive::ALL: [Self; 14]`
(`primitives.rs:54`) with names at `primitives.rs:74-87`. SPECIFIED.

## 7. `push <local> [remote-name]`

**Purpose.** Stage a local archive on the device: bound the size, hash it, plan fragments, derive
the staging name, print the plan, then stop (`main.rs:532-575`). Order of operations is fixed at
`main.rs:538-561`:

| Step | Line | Failure mode |
|---|---|---|
| 1. read ≤ 64 MiB, failing instead of truncating | `main.rs:538` → `read_bounded` `:676-693` | `CliError::Io` (exit 1) / `Dcs::ArchiveTooLarge` |
| 2. MD5 of the bytes | `main.rs:539` | none |
| 3. fragment plan at 1024 | `main.rs:540` → `fragment.rs:92` | `EmptyArchive` / `ArchiveTooLarge` / `FragmentCountExceeded` |
| 4. staging name | `main.rs:542-550` | `StagingNameRejected`, or `--dry-run`-only `Usage` if the basename is unusable (`main.rs:545-549`) |
| 5. print `local`/`digest`/`plan`/`remote`/`partial` | `main.rs:553-561` | `PathTooLong` from `remote_path()` (`staging.rs:105-109`) |
| 6. `--dry-run` returns here | `main.rs:563-566` | — |
| 7. re-validate timeout | `main.rs:568` | `InvalidTimeout` (already caught at parse time, `main.rs:225`) |
| 8. refuse | `main.rs:572-574` | `Dcs::Unsupported` (exit 1) |

**Flags.** `--dry-run`, `--timeout-ms <u32>`. `--length` is *not* accepted for `push`
(`parse_options(rest, false)`, `main.rs:216`).

**Exit codes.** `0` dry run, `1` every failure, `2` only for parse-level usage errors.

**Real examples.**

```
$ g3ctl push /tmp/vc/plugin.tar --dry-run
local      C:/src/AppData/Local/Temp/vc/plugin.tar (4096 bytes)
digest     4260137acd1ce53bc5e1860c29dc987e
plan       4 fragment(s) of 1024 bytes
remote     /blackbox/upgrade/g3-upload-plugin.tar
partial    g3-upload-plugin.tar.g3part
dry run    plan only; no USB access
EXIT=0
```

```
$ g3ctl push /tmp/vc/plugin.tar
local      C:/src/AppData/Local/Temp/vc/plugin.tar (4096 bytes)
digest     4260137acd1ce53bc5e1860c29dc987e
plan       4 fragment(s) of 1024 bytes
remote     /blackbox/upgrade/g3-upload-plugin.tar
partial    g3-upload-plugin.tar.g3part
g3ctl: unsupported: DCS begin/fragment/finish wire encoding: capture one upload from a rooted Goggles 3
EXIT=1
```

Note `4 fragment(s)` for 4096 bytes = `ceil(4096/1024)`; the `remote`/`partial` pair shows the
`g3-upload-` prefix added to the file stem and `.g3part` appended to the partial name.

**Bad input, all observed.**

| Input | Output (verbatim first line) | Exit |
|---|---|---|
| `push` (no positional) | `g3ctl: push takes <local> and an optional remote name` + usage | 2 |
| `push f --force` | `g3ctl: unknown flag "--force"` + usage | 2 |
| `push f --length 10` | `g3ctl: unknown flag "--length"` + usage | 2 |
| `push f --timeout-ms abc` | `g3ctl: --timeout-ms is not a number: "abc"` + usage | 2 |
| `push f --timeout-ms 0` | `g3ctl: invalid bulk exchange timeout 0 ms` | 1 |
| `push f --timeout-ms 6000` | `g3ctl: invalid bulk exchange timeout 6000 ms` | 1 |
| `push missing.tar --dry-run` | `g3ctl: /tmp/vc/nonexistent.tar: Das System kann den angegebenen Pfad nicht finden. (os error 3)` | 1 |
| `push <a directory> --dry-run` | `g3ctl: C:/src/AppData/Local/Temp/vc: Zugriff verweigert (os error 5)` | 1 |
| 0-byte file | `g3ctl: archive is empty` | 1 |
| 67108865-byte file | `g3ctl: bundle size is outside the DJI transfer limit (67108865 > 67108864 bytes)` | 1 |
| 2098177-byte file | `g3ctl: stock sender exceeded the file fragment count (2050 > 2048)` | 1 |
| remote name `core.tar` (no prefix) | `g3ctl: DJI upload basename violates the g3 staging policy` | 1 |

The OS error text is the Windows locale string from `std::io::Error` and is not the CLI's own
wording (`main.rs:679`, `main.rs:685`) — an English-locale host prints the English form. SPECIFIED.

### 7.1 The 64 MiB bound is not the real ceiling

`read_bounded` admits up to 64 MiB (`main.rs:538`, `fragment.rs:18`), but `FragmentPlan::new` then
rejects any plan above `2048` fragments at the fixed `1024`-byte fragment length
(`fragment.rs:110-116`), so the largest archive `push` will *ever* plan is `2097152` bytes.

| Size | Fragments | Result | Grade |
|---|---|---|---|
| `2097152` | `2048` | accepted, `EXIT=0` | SPECIFIED (`push …/two_mib.bin --dry-run` → `plan       2048 fragment(s) of 1024 bytes`) |
| `2098177` | `2050` | `stock sender exceeded the file fragment count (2050 > 2048)`, `EXIT=1` | SPECIFIED |
| `67108865` | `65537` | `bundle size is outside the DJI transfer limit (67108865 > 67108864 bytes)`, `EXIT=1` | SPECIFIED |

UNKNOWN: which bound the *device* enforces. Settled by one capture — upload a 2 MiB archive and
read the receiver's status, or by reading the vendor's own limit constant in
`devlow_all.c` if present.

## 8. `pull <remote-path> <local> --length <bytes>`

**Purpose.** Plan a read-back: validate the remote path, plan the fragment count from the declared
length, print the plan, then stop (`main.rs:578-607`).

| Step | Line |
|---|---|
| path policy check | `main.rs:585` → `check_remote_path` `:657-673` |
| fragment plan from `--length` | `main.rs:586` |
| print `remote`/`local`/`plan` | `main.rs:587-593` |
| `--dry-run` returns | `main.rs:595-599` |
| re-validate timeout | `main.rs:600` |
| refuse | `main.rs:603-605` |

**Remote-path policy** (`main.rs:657-673`), all five clauses required:
starts with `/`, no `..`, no `\0`, no `\`, `len > 1`; and `len <= 255` checked first
(`main.rs:658-663`). Failure is always `Dcs::StagingNameRejected`, whose Display text is the
*staging basename* message — `DJI upload basename violates the g3 staging policy`
(`error.rs:199-201`) — not a path-specific one. That wording is misleading for `pull`; the code
reuses the variant. SPECIFIED by reading, SPECIFIED by run.

**Flags.** `--dry-run`, `--timeout-ms <u32>`, `--length <usize>` (**required**). The length is required
because the stock status-file header that would carry it is one of the unrecovered encodings
(`PROTOCOL.md:210-213`: the header "carries the length this client must be told as `--length`
today"). SPECIFIED (doc + `main.rs:244-246`).

**Exit codes.** `0` dry run, `1` policy/plan/refusal, `2` parse.

**Real examples.** `--length 16` plans 1 fragment because the fragment length is always
`MAX_FRAGMENT_LEN`, not the declared length:

```
$ g3ctl pull /blackbox/system/sys_perf/emmc_index C:/src/AppData/Local/Temp/vc/out.bin --length 16 --dry-run
remote     /blackbox/system/sys_perf/emmc_index
local      C:/src/AppData/Local/Temp/vc/out.bin
plan       1 fragment(s) of 1024 bytes
dry run    plan only; no USB access
EXIT=0
```

```
$ g3ctl pull /blackbox/system/sys_perf/emmc_index C:/src/AppData/Local/Temp/vc/out.bin --length 16
remote     /blackbox/system/sys_perf/emmc_index
local      C:/src/AppData/Local/Temp/vc/out.bin
plan       1 fragment(s) of 1024 bytes
g3ctl: unsupported: DCS read request / stock status file encoding: capture one pull from a rooted Goggles 3
EXIT=1
```

**Bad input, all observed.**

| Input | Output (verbatim first line) | Exit |
|---|---|---|
| `pull /blackbox/x` (one positional) | `g3ctl: pull takes <remote-path> <local>` + usage | 2 |
| `pull /blackbox/x out.bin` (no `--length`) | `g3ctl: pull requires --length <bytes>` + usage | 2 |
| `pull /blackbox/x out.bin --length 999999999999999999999` | `g3ctl: --length is not a number: "999999999999999999999"` + usage | 2 |
| `--length 0` | `g3ctl: archive is empty` | 1 |
| `pull blackbox/x …` (no leading `/`) | `g3ctl: DJI upload basename violates the g3 staging policy` | 1 |
| `pull / …` | same message | 1 |
| `pull /blackbox/../etc/passwd …` | same message | 1 |

### 8.1 Windows host caveat, measured

Git Bash rewrites arguments that look like POSIX paths before the exe sees them. `/tmp/vc/plugin.tar`
reached the program as `C:/src/AppData/Local/Temp/vc/plugin.tar` — visible in the `push`
`local` line above — and therefore `/blackbox/...` reaches `pull` as
`C:/Program Files/Git/blackbox/...`, which fails the "starts with `/`" clause and prints the staging
message. SPECIFIED: the same command line succeeds with
`MSYS2_ARG_CONV_EXCL='*'` exported (the two runs in §8 above). On a cmd.exe or PowerShell host the
conversion does not occur; `--dry-run` output is otherwise identical.

## 9. `exec <command...>`

**Purpose.** Ask the device to run a command. It never will in this build: every token after `exec`
is taken verbatim as the command vector (`main.rs:264-266`), echoed, then refused
(`main.rs:611-616`).

**Flags.** None that work. `--dry-run` is detected and *refused explicitly* —
`exec has no dry run: the command allowlist is not recovered` (`main.rs:259-263`) — so unlike
`push`/`pull` there is no way to preview. Any `--`-prefixed token is otherwise accepted as part of
the command vector (it is a positional, not a flag), so `exec --force id` passes parse.

**Exit codes.** `2` for the empty/`--dry-run` usage errors, `1` for the refusal. Never `0`.

```
$ g3ctl exec id
command    ["id"]
g3ctl: unsupported: on-device command allowlist: capture the approved command and its framing
EXIT=1
```

```
$ g3ctl exec
g3ctl: exec requires a command
…usage…
EXIT=2
```

```
$ g3ctl exec --dry-run id
g3ctl: exec has no dry run: the command allowlist is not recovered
…usage…
EXIT=2
```

The quoted vendor evidence for the refusal is in the source comment: `Core evidence route packet is
not the approved command.`, offset `0x00256883` (`main.rs:611-613`). SPECIFIED (string present at that
offset — see `PROTOCOL.md:214-216`, capture-list item 6 of §8); UNKNOWN which single command is approved.

## 10. `plb1` — encode one PLB1 bulk frame

**Purpose.** Encode exactly one PLB1 bulk frame from seven CLI fields plus a hex payload and print
its total length and bytes. Nothing is sent: `plb1()` constructs no `UsbBus`
(`main.rs:619-643`; the `grep` in §2 shows no bus call outside `devices`/`doctor`).

**Signature.** `plb1 --role <u8> --a <u16> --b <u32> --c <u32> --d <u32> --e <u16> --payload-hex <hex> [--dry-run]`

All seven are required (`main.rs:314-326`); missing flags are reported in the fixed order
`--role`, `--a`, `--b`, `--c`, `--d`, `--e`, then `--payload-hex` (`main.rs:317-325`).

### 10.1 The 768-byte payload cap

The cap is `pb1::MAX_PAYLOAD = 0x300 = 768` (`spec.rs:76`), stated twice
independently in the source: the parser rejects `> 0x300` (`capture.rs:67-69`, comment "768-byte
payload ceiling" at `capture.rs:54`) and the builder refuses to encode above it
(`capture.rs:113-115`, on the rule that an oversized payload "produces no bytes at all,
because a frame carrying a length it does not honour is worse than no frame", `capture.rs:108-111`).
The CLI re-checks while decoding hex (`main.rs:361-363`) so an oversized payload is a usage error
before encoding is attempted.

One accepted boundary and three independent refusals, all SPECIFIED by run:

| Payload | Enforcement point that fires | Output | Exit |
|---|---|---|---|
| `768` bytes | none — accepted | `total=792 …` (768 + 24) | 0 |
| `769` bytes | `decode_payload_hex` `main.rs:361-363` | `g3ctl: payload is 769 bytes; the PLB1 limit is 768 bytes` + usage | 2 |
| odd digit count | `main.rs:349-355` | `g3ctl: --payload-hex needs an even number of hex digits, got 3 (limit 768 bytes)` + usage | 2 |
| non-hex digit | `hex_digit` `main.rs:368-377` | `g3ctl: --payload-hex is not hex: 'z' is not a hex digit` + usage | 2 |

`Plb1Error::PayloadTooLong` → `payload_too_long` (`main.rs:625`) is the fourth, belt-and-braces
mapping; it is unreachable from the CLI because hex decoding already refused. INFERRED
(unreachable by construction, not observed).

The 768-byte run, full line (the hex is 1584 characters; only the ends are shown here, marked):

```
$ g3ctl plb1 --role 1 --a 1 --b 1 --c 1 --d 1 --e 1 --payload-hex a5a5…(768 bytes)
total=792 504c42310101010001000000010000000100000000030100a5…a5a5a5a5
EXIT=0
```

Header recorded from that line by the shell: `504c42310101010001000000010000000100000000030100`, 24 bytes,
with bytes 20–21 = `0003` = 768 little-endian. SPECIFIED (`echo ${#HDR}/2` → `24`).

The 769-byte refusal, first line verbatim:

```
g3ctl: payload is 769 bytes; the PLB1 limit is 768 bytes
```

### 10.2 Header layout, verified byte for byte

Run: `plb1 --role 5 --a 4660 --b 16909060 --c 84281096 --d 151653132 --e 22136 --payload-hex 616263`
(field values are `0x1234`, `0x01020304`, `0x05060708`, `0x090a0b0c`, `0x5678`; payload `abc`).

```
total=27 504c42310105341204030201080706050c0b0a0903007856616263
```

| Offset | Bytes (this run) | Field | Encode site |
|---|---|---|---|
| `0..4` | `504c4231` | magic `PLB1` (LE `0x31424c50`) | `capture.rs:120` |
| `4` | `01` | version, only `1` accepted | `capture.rs:121` |
| `5` | `05` | `role` (`u8`) | `capture.rs:122` |
| `6..8` | `3412` | `field_a` (`u16` LE) | `capture.rs:123` |
| `8..12` | `04030201` | `field_b` (`u32` LE) | `capture.rs:124` |
| `12..16` | `08070605` | `field_c` (`u32` LE) | `capture.rs:125` |
| `16..20` | `0c0b0a09` | `field_d` (`u32` LE) | `capture.rs:126` |
| `20..22` | `0300` in §10.2's 3-byte run / `0003` in §10.1's 768-byte run | `payload_len` (`u16` LE) | `capture.rs:127`, `pb1::LEN_OFFSET = 20` (`spec.rs:74`) |
| `22..24` | `7856` | `field_e` (`u16` LE) | `capture.rs:128` |
| `24..` | `616263` | payload | `capture.rs:130` |

`total` is always `24 + payload_len`; the empty payload is legal and gives `total=24`:

```
$ g3ctl plb1 --role 5 --a 4660 --b 16909060 --c 84281096 --d 151653132 --e 22136 --payload-hex ""
total=24 504c42310105341204030201080706050c0b0a0900007856
EXIT=0
```

### 10.3 `--dry-run` changes the output shape

Without it: one line `total=<n> <hex>` (`main.rs:641`). With it: three lines, total/payload/role
first (`main.rs:630-637`).

```
$ g3ctl plb1 --role 5 --a 4660 --b 16909060 --c 84281096 --d 151653132 --e 22136 --payload-hex 616263 --dry-run
total=27 payload=3 role=5
504c42310105341204030201080706050c0b0a0903007856616263
dry run    encode only; no USB access
EXIT=0
```

### 10.4 `plb1` bad input

| Input | Output (verbatim first line) | Exit |
|---|---|---|
| `plb1` (nothing) | `g3ctl: plb1 requires --role <n>` + usage | 2 |
| all fields, no `--payload-hex` | `g3ctl: plb1 requires --payload-hex <hex> (empty string is legal)` + usage | 2 |
| `--role 300` | `g3ctl: --role is not a number: "300"` + usage | 2 |
| `--payload-hex 00 extra` | `g3ctl: plb1 takes no positional argument "extra"` + usage | 2 |
| `--payload-hex 00 --bogus` | `g3ctl: unknown flag "--bogus"` + usage | 2 |

Exit code is `2` for all of them because every one is constructed as `CliError::Usage`:
`main.rs:314` (missing field), `:325` (missing payload), `:303` (unknown flag), `:307` (positional),
`:340-343` (non-numeric value).

## 11. Refusals

Every path in `g3ctl` that refuses **before** any USB primitive is called. Column *BRICK-RISK*
records what `docs/BRICK-RISK.md` §1 claims, and whether the line number still holds.

### 11.1 Post-plan refusals — the three BRICK-RISK calls out

| file:line | Function | Refusal | Error / message | Exit | BRICK-RISK claim | Verdict |
|---|---|---|---|---|---|---|
| `main.rs:572` | `push()` | DCS begin/fragment/finish encoding not captured | `Dcs::Unsupported` — `unsupported: DCS begin/fragment/finish wire encoding: capture one upload from a rooted Goggles 3` | 1 | `main.rs:572` | **CORRECT — not moved** |
| `main.rs:603` | `pull()` | DCS read request / stock status encoding not captured | `Dcs::Unsupported` — `unsupported: DCS read request / stock status file encoding: capture one pull from a rooted Goggles 3` | 1 | `main.rs:603` | **CORRECT — not moved** |
| `main.rs:614` | `exec()` | On-device command allowlist not recovered | `Dcs::Unsupported` — `unsupported: on-device command allowlist: capture the approved command and its framing` | 1 | `main.rs:614` | **CORRECT — not moved** |
| `main.rs:563` | `push()` | `--dry-run` early return (the guard that makes 572 unreachable in dry mode) | none — `Ok(())` after `dry run    plan only; no USB access` | 0 | `:563` as the dry-run marker | **CORRECT** |
| `main.rs:595` | `pull()` | `--dry-run` early return | none | 0 | not claimed | NEW |
| `main.rs:623-643` | `plb1()` | nothing is sent, ever; no bus is constructed | — | 0 | "only frames it can build are printed, never written (`main.rs:623-643`)" | **CORRECT** |

The three refusals (572, 603, 614) are reachable only *after* the full plan has printed, and none
of them can have touched anything: `push`/`pull`/`exec` never name a `UsbBus` (grep in §2). SPECIFIED.

### 11.2 The transport seam — BRICK-RISK line number is wrong

BRICK-RISK states `g3ctl/crates/g3-usb/src/transport.rs:120`. Line 120 is a doc comment,
not a refusal. Measured positions:

| file:line | Content at that line | Grade |
|---|---|---|
| `transport.rs:120` | `/// Backend that no build provides yet.` — doc comment | SPECIFIED (`awk 'NR==120'`) |
| `transport.rs:130` | `pub struct Unavailable;` | SPECIFIED |
| `transport.rs:132` | `const NO_BACKEND: &str = "libusb0 backend: no native USB binding is compiled into this build";` | SPECIFIED |
| `transport.rs:136` | `enumerate` → `Err(Error::Unsupported { what: NO_BACKEND })` | SPECIFIED |
| `transport.rs:140` | `bind` (`usb.bind`) → `Err(…Unsupported…)` | SPECIFIED |
| `transport.rs:144` | `release` (`usb.release`) → `Err(…Unsupported…)` | SPECIFIED |
| `transport.rs:148` | `bulk_open` (`bulk.open`) → `Err(…Unsupported…)` | SPECIFIED |
| `transport.rs:158` | `bulk_exchange` (`bulk.exchange`) → `Err(…Unsupported…)` | SPECIFIED |

**Correction:** the `Unavailable` backend is declared at `transport.rs:129-130` and its five
refusals are `:136`, `:140`, `:144`, `:148`, `:158`; `:120` is the first line of its doc comment.
The substantive claim — *every* primitive fails closed — is correct (5 of 5 methods, `UsbBus`
trait at `transport.rs:94-118` has exactly five). BRICK-RISK's `transport.rs:120` should read
`transport.rs:130` (or `:136` for the first refusal).

Reachable from the CLI: only `enumerate` (`main.rs:436`, `:487`). The other four primitives are
refusals no CLI path can even reach today. SPECIFIED by the grep in §2.

### 11.3 Pre-USB guards inside the CLI (all before anything is opened)

| file:line | Guard | Rejects | Error text | Exit |
|---|---|---|---|---|
| `main.rs:203-205` | `parse` | empty argv — `missing subcommand` | `Usage` | 2 |
| `main.rs:269` | `parse` | unknown subcommand | `unknown subcommand {other:?}` | 2 |
| `main.rs:225`, `:243` | `parse` → `validate_timeout` (`transport.rs:265-270`) | `--timeout-ms` outside `50..=5000` | `invalid bulk exchange timeout {n} ms` | **1** |
| `main.rs:219-223` | `parse` | `push` with 0 or 3+ positionals | `push takes <local> and an optional remote name` | 2 |
| `main.rs:237-241` | `parse` | `pull` with ≠2 positionals | `pull takes <remote-path> <local>` | 2 |
| `main.rs:244-246` | `parse` | `pull` without `--length` | `pull requires --length <bytes>` | 2 |
| `main.rs:256-258` | `parse` | `exec` with no command | `exec requires a command` | 2 |
| `main.rs:259-263` | `parse` | `exec --dry-run` | `exec has no dry run: the command allowlist is not recovered` | 2 |
| `main.rs:303`, `:423` | both parsers | unknown `--flag` | `unknown flag {other:?}` | 2 |
| `main.rs:387-392` | `reject_positionals` | any argument to `devices`/`doctor` (flags included) | `{name} takes no arguments` | 2 |
| `main.rs:349-355` | `decode_payload_hex` | odd hex digit count | `--payload-hex needs an even number of hex digits, got {n} (limit 768 bytes)` | 2 |
| `main.rs:361-363` | `decode_payload_hex` | payload > 768 bytes | `payload is {n} bytes; the PLB1 limit is 768 bytes` | 2 |
| `main.rs:368-377` | `hex_digit` | non-hex character | `--payload-hex is not hex: {c:?} is not a hex digit` | 2 |
| `main.rs:538` → `:676-693` | `read_bounded` | unreadable path, or > 64 MiB | `{path}: {io}` / `bundle size is outside the DJI transfer limit ({len} > {max} bytes)` | 1 |
| `main.rs:540` → `fragment.rs:92-123` | `FragmentPlan::new` | 0 bytes, > 64 MiB, or > 2048 fragments | `archive is empty` / `bundle size …` / `stock sender exceeded the file fragment count ({n} > {max})` | 1 |
| `main.rs:542-550` → `staging.rs:57-95` | `StagingName::new` / `from_identifier` | bad basename (alphabet, prefix, suffix, length, `.`/`..`) | `DJI upload basename violates the g3 staging policy` | 1 |
| `main.rs:560` → `staging.rs:103-115` | `remote_path` | composed path > 255 bytes | `DCS path exceeds wire bound ({len} > {max})` | 1 |
| `main.rs:585` → `:657-673` | `check_remote_path` | path not absolute, contains `..` / NUL / `\`, is `/`, or > 255 bytes | `DJI upload basename violates the g3 staging policy` / `DCS path exceeds wire bound ({len} > {max})` | 1 |

Two rows judge a path from an argument: `main.rs:585` (`check_remote_path`, the `pull` remote path)
and `main.rs:560` (`remote_path`, the composed `push` staging path). The `pull` one reuses
`StagingNameRejected` (`error.rs:199-201`), whose Display names a *basename*; a distinct
`Error::PathRejected` variant would read correctly. INFERRED as an oversight (no comment defends
the reuse).

## 12. Test suite: it does not compile

`cargo build` succeeds; `cargo test` does not. Verbatim:

```
error[E0614]: type `[u8]` cannot be dereferenced
   --> crates\g3-dcs\src\opcode.rs:187:13
    |
187 |             *b"vbx "[1..],
    |             ^^^^^^^^^^^^^ can't be dereferenced

For more information, try `rustc --explain E0614`.
error: could not compile `g3-dcs` (lib test) due to 1 previous error
```

| Claim | Evidence | Grade |
|---|---|---|
| The reference component is unaffected | `cargo build -p g3-cli` → `Finished`, and every run quoted in this document came from that binary | SPECIFIED |
| The `#[cfg(test)]` modules in `g3-dcs` cannot be compiled on `rustc 1.99.1` | the error above; `opcode.rs:187` is inside `fn unknown_tokens_fail_closed` (`opcode.rs:175-194`) | SPECIFIED |
| The workspace declares 189 `#[test]` functions (sum of `grep -c '#\[test\]' crates/*/src/*.rs`); none can be *run* today | `cargo test` aborts at the first failing crate, `g3-dcs` | SPECIFIED |
| `docs/TESTING.md:21-26` row counts for `g3-dcs` describe tests that exist in source but are not currently executable | `TESTING.md` read; `cargo test` read | INFERRED (the tests are written; only the one line breaks the build) |
| Fix is a one-character change (`*b"vbx "[1..]` → `b"vbx "[1..]` or a `[b'v',b'b',b'x',b' ']` literal) | the compiler's span and message | INFERRED — not applied, no source was changed for this document |

## 13. Open items

| # | UNKNOWN | The one observation that settles it |
|---|---|---|
| 1 | Which primitive a real `push` must call first — the code names `vbx` begin / fragment / finish (`main.rs:569-573`) but no role mapping exists (`g3-dcs/src/opcode.rs`, `DcsOpcode::role` returns `Unsupported`) | One USB capture of a real g3 upload from a rooted Goggles 3, then diff the first bulk frame's `vbx` token against `opcode.rs` |
| 2 | Which single on-device command `exec` may send (vendor: `Core evidence route packet is not the approved command.`, `0x00256883`) | Capture the one approved `exec` round trip, or `llvm-strings --bytes=3 <g3 companion> \| grep -i "approved command"` on the companion and read the surrounding allowlist table |
| 3 | Whether the device accepts a 2 MiB archive (`MAX_FRAGMENT_COUNT` cap) or rejects earlier at `MAX_ARCHIVE_SIZE` | Upload exactly 2097152 bytes to a rooted device and read the receiver's status file |
| 4 | Whether `complete` output of `devices` ever prints an `identity`/`serial` pair — the format string at `main.rs:442-452` is unreachable | Once a `libusb0` backend exists, run `g3ctl devices` against an attached Goggles 3 |
| 5 | Whether the real PLB1 `payload_len` ceiling is 768 as `capture.rs:54` states or `MAX_BULK_FRAME` 16384 as `target.rs:50` implies — two different bounds in the same tree | One captured PLB1 frame larger than 768 bytes, if one exists; otherwise read `sub_140134204`'s comparison at `duml_core.c:24` alongside the PLB1 builder |
| 6 | Whether `role` (byte 5) is a channel id, a direction, or a session tag — the CLI treats it as an opaque `u8` | Two captured PLB1 frames in opposite directions from the same session |
| 7 | Whether `check_remote_path`'s rejection message is the one the device would use for a bad read path (`StagingNameRejected`, `error.rs:199`) | One real rejected `pull` from a rooted device, or the vendor string for a rejected read path in `devlow_all.c` |
