# Transport primitives — the complete JSON command API

**Source:** `07-references/implementation reference/device-layer-FULL.c`, function `sub_14012CF90`
(line 11138), dispatch region lines 11,870–12,560.
**Grade:** SPECIFIED for every field name, numeric bound and error string below — all are
literals compared or formatted in that function.

This is the interface the companion exposes to its own orchestrator. It is the boundary
`g3ctl` needs to reproduce. Everything here is ordinary file transfer and command
dispatch; nothing in this document is device- or root-specific.

---

## 1. Dispatch shape

`sub_14012CF90(ctx, request)` — `request` is a JSON object. The verb is matched by string
comparison against the object's command field, in this order:

```
stock.bootstrap.launch
stock.stage.small
stock.stage.begin
stock.stage.chunk
stock.stage.commit
stock.discard
stock.read
duml.send
   -> otherwise: std::runtime_error("unknown transport primitive")
```

Every reply is `{ "<field>": <value>, "error": <string> }`. `error` is present on every
path; its value is empty on success in the vendor's own serialisation.

---

## 2. `stock.stage.begin`

Start a multi-chunk staged upload.

| Field | Type | Constraint | Error string |
|---|---|---|---|
| `name` | string | passes the staging-name validator | `invalid stock staging name` |
| `size` | **integer** | `1 ..= 0x8000000` (134,217,728 = 128 MiB) | `invalid stock staging size` / `stock staging size N exceeds 134217728 byte bound` |

Precondition: the USB channel must be idle. Error string `stock staging requires an idle
USB channel`.

Side effect: creates a temporary file via `GetTempPathW` + `GetTempFileNameW` with prefix
`vsr`. Failure string `could not create stock staging file`. The staging record
(name, size, path) is stored in the global staging slot `qword_14025ABD0`.

**Reply:**
```json
{ "size": <requested size>, "max_chunk_size": 4194304 }
```

`max_chunk_size` is `0x400000` = **4 MiB**, emitted as a literal constant.

---

## 3. `stock.stage.chunk`

Append one chunk at an explicit offset.

| Field | Type | Constraint | Error string |
|---|---|---|---|
| `offset` | **integer** | must equal the running write offset exactly | `stock staging offset mismatch` |
| `hex` | string | hex-decoded; `offset + decoded_len <= size` | `stock staging chunk exceeds bound` |

Preconditions: a `stock.stage.begin` must have succeeded — else
`stock staging was not started`. Write failure: `stock staging write failed`.

**Reply:**
```json
{ "written": <offset after this chunk> }
```

Note the ordering: the offset is checked **before** the chunk is decoded, and the bound
check uses the decoded length. A caller that mis-tracks its own offset gets a hard error,
not a silent overwrite — that is the one behaviour worth copying exactly.

---

## 4. `stock.stage.small`

Single-shot variant: the whole file in one request. Used when the payload fits in one
message.

| Field | Type | Constraint | Error string |
|---|---|---|---|
| `name` | string | staging-name validator | `invalid stock staging name` |
| `hex` | string | hex-decoded, non-empty | `empty stock staging file` |

Precondition: idle USB channel — `stock upload requires an idle USB channel`.
Then: temp file creation (`could not create stock staging file`), write
(`stock staging write failed`), and handoff to the transfer engine
`sub_14014A2C8(ctx, file, name, progress_fn)`.

**Reply:** a single `ok` string value plus `error`.

---

## 5. `stock.stage.commit`

Finalise the staged file and hand it to the transfer engine. Same handoff as
`stock.stage.small`; the difference is that the bytes came from chunks.

Incomplete staging is rejected — the vendor string for the equivalent path is
`stock staging is incomplete`, and a size change between begin and commit gives
`stock commit size changed`.

---

## 6. `stock.discard`

| Field | Type | Error string |
|---|---|---|
| `name` | string | `invalid stock discard name` |

Precondition: `close managed USB before stock discard`.

---

## 7. `stock.read`

| Field | Type | Constraint | Error string |
|---|---|---|---|
| `kind` | string | `"evidence"` or `"receipt"` | `unsupported stock read kind` |
| `value` | string | — | — |
| `timeout_seconds` | integer | bounded | `invalid stock read deadline` |

Precondition: `close managed USB before stock read`.
Response ceiling **`0x1000` = 4096 bytes** — `stock read exceeds response bound`.

`kind = "evidence"` reads back `g3_evidence.json`; `kind = "receipt"` reads the
transfer receipt. These are the two allowlisted return channels.

---

## 8. `duml.send` — and the DUML bytes it fills in

This is where the remaining DUML unknowns get resolved.

| Field | Type | Constraint | Error string |
|---|---|---|---|
| `destination` | **integer** | `<= 0xFF` | `invalid transport field` |
| `command_set` | **integer** | `<= 0xFF` | `invalid transport field` |
| `command_id` | **integer** | `<= 0xFF` | `invalid transport field` |
| `payload` | array/string | `len <= 0x40` (**64**) | `transport payload exceeds bound` |
| `payload[i]` | **integer** | `<= 0xFF` | `invalid transport byte` |
| `disconnect_expected` | bool | — | — |

**Reply:**
```json
{ "sent": <n>, "acknowledged": <bool>, "response": <bytes> }
```

### 8.1 Consequences for the frame layout

Cross-referencing `duml-framing.md`, four of the seven previously-UNKNOWN bytes are now
known:

| Frame byte | Value | Source |
|---|---|---|
| 6 destination | `destination` field, u8 | SPECIFIED |
| 9 cmd_type | **not a caller input** — derived by the frame layer | INFERRED |
| 10 cmd_set | `command_set` field, u8 | SPECIFIED |
| 11 cmd_id | `command_id` field, u8 | SPECIFIED |
| 12.. payload | `payload`, **≤ 64 bytes** | SPECIFIED |

And the payload ceiling is now a hard number: **64 bytes per DUML command.** That is
tighter than the 255-byte frame limit, so the frame is never the binding constraint on
command payload — 64 + 12 header + 2 CRC = 78 bytes, comfortably inside 255.

`cmd_type` at byte 9 being derived rather than supplied is consistent with the observed
flag byte at offset 4 carrying the request/response distinction: the frame layer sets
`cmd_type` from its own role, and the caller never sees it.

**Still `// FILL:`** — byte 2, byte 3 (CRC-8 span/seed), bytes 7–8 (sequence — known to be
a global wrapping u16 from `sub_140140E4C`, but not confirmed as *frame* bytes 7–8), and
the CRC-16 span/seed.

---

## 9. Bounds summary — the whole table

| Limit | Value |
|---|---|
| staged file size | `1 ..= 134,217,728` (128 MiB) |
| `max_chunk_size` advertised | `4,194,304` (4 MiB) |
| `stock.read` response | `4096` bytes |
| DUML payload | `64` bytes |
| DUML destination / cmd_set / cmd_id | `u8` |
| DUML frame | `255` bytes total |
| PLB1 payload | `768` bytes |
| DUML dispatcher queue | `32` pending |
| DUML timeout | `1 ..= 30000` ms |
| DUML logical request | `16384` bytes |

---

## 10. Why this matters for `g3ctl`

The vendor's own design is **already** a generic uploader with an opaque payload:

- `stock.stage.begin` / `.chunk` / `.commit` take a **name and a byte count**. Nothing
  about the content.
- `stock.read` takes a **kind** from a two-item allowlist.
- `duml.send` takes a destination, a command triple, and ≤ 64 opaque bytes.

There is no place in this API where the caller supplies a root path or an escalation
target. A faithful reimplementation of these eight verbs is an uploader — which is
exactly the scope boundary already agreed: `install_and_launch` sits *above* this layer,
and `g3ctl` can implement the whole of it with a fake `LaunchBackend` and be complete.

---

## 11. Reproduction

```bash
F=transport-research/07-references/implementation reference/device-layer-FULL.c
grep -n 'stock\.\|duml\.send\|transport primitive' "$F" | sed -n '1,40p'
sed -n '12060,12300p' "$F"
sed -n '12300,12560p' "$F"
```
