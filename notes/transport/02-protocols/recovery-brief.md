# g3 Companion recovery: shared brief

The user lost the source of their app **g3 Companion 0.1.20** (website `https://example.invalid`).
We are rebuilding it from the binaries as a Rust workspace whose behaviour matches the original exactly
(same CLI, same HTTP/relay wire protocol, same JSON field names, same USB/DUML bytes, same limits,
timeouts, error strings and UI texts). Phase 1 (you) = document behavior and write a precise spec.
Phase 2 (later) = implement from the specs, **without reference access**, so the spec must be complete.

## Binaries
| What | File | reference instance_id |
|---|---|---|
| Outer launcher (Rust, Win32 GUI). Embeds core + libusb0.dll | `X:\g3\g3-companion.exe` | `876210665f4d` |
| Core (console). Rust app code 0x140001000-0x140012000 (network/relay/discovery/CLI) + C++ device layer ~0x140120000-0x140158000 (namespace `g3::device`, libusb0, SetupAPI, bcrypt) | `X:\g3\components\embedded_50553.exe` | `560ce35138d7` |
| libusb0.dll (stock libusb-win32, third party, NOT to be re-implemented) | `X:\g3\components\embedded_2ba75e.exe` | - |

Rust->C++ boundary in core: Rust `sub_14000B9E5` calls C++ `sub_1401337A8` (execute JSON transport request,
926 bytes) and `sub_140133B48` (free/cleanup?), Rust `sub_14000B478` calls `sub_140133C20`.
C++ dispatcher of transport primitives: `sub_14012CF90`.

## Talking to reference
Both databases are already open in a running reference-mcp HTTP server. Use the CLI client:

`<script.py>` is IDAPython run inside reference; its trailing expression is returned as JSON.
Start every script with
`exec(open("X:/reference/tools/mcp_helpers.py", encoding="utf-8").read())`
Read `X:\reference\MCP_CHEATSHEET.md` first (helpers: decomp, disasm, callers, callees, xrefs, strings_of,
find_strings, apply, export, readout ...). Keep results compact; write big output to files (e.g. `export()`
writes pseudocode to `X:\reference\build\mcp_out\`) and read them with the Read tool.
Put your temp scripts in `X:\g3\recovered\tools\<agent-name>\`.
**Never** call open_database / close_database / save_database. You MAY rename functions/locals and add
comments via `apply()` (prefix nothing special; use descriptive names like `relay_poll_loop`).
Do number conversions in Python.

Pre-recorded string->function maps: `X:\g3\recovered\notes\strings_core.txt`,
`X:\g3\recovered\notes\strings_outer.txt` (tab separated: address, JSON string, functions).

## What a spec must contain
Write to `X:\g3\recovered\spec\<component>.md`. Precise enough to re-implement byte-compatible
behaviour without the binary:
- every entry point, its inputs/outputs, and the control flow as readable pseudocode
- exact JSON shapes (field names, types, optional/required, validation rules, value ranges)
- exact wire formats (byte layouts, endianness, CRCs with polynomial/init/table, headers, content types)
- every constant: limits, sizes, timeouts, retry counts, ports, paths, URLs, magic values
- every user-visible or protocol string **verbatim**, and which condition produces it
- state machines, threads/concurrency, ordering, what is retried and what never is
- for library code (Rust std, reqwest/hyper/rustls/tokio, MSVC STL, nlohmann::json) just name the
  library + version/config used; do not spec library internals
- mark anything uncertain with `UNCERTAIN:` and explain why
Include reference addresses next to items for traceability. Do NOT write Rust implementation code.
Finish with a short summary of what you covered and any gaps.
