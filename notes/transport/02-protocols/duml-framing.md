# Lane 02 — DUML framing, verified from the device layer

**Source:** `X:\reference\build\mcp_out\devlow_all.c` (43,635-line implementation reference of the C++
device layer) and `duml_core.c` (1,049 lines, 8 core functions).
**Target binary:** `X:\g3\components\embedded_50553.exe`, image base `0x140000000`.

Lane 02 was assigned to a sub-worker and died on a provider streaming error. The parent
recovered it from the pre-existing implementation reference exports, which is faster and more
reliable than re-behavior specification.

**Grade:** SPECIFIED = byte offset compared in code. INFERRED = consistent with the code but
not directly compared. UNKNOWN = no evidence.

---

## 1. Corrected layout

The scaffold in `g3ctl/crates/g3-duml/` currently implements the **publicly
documented** DUML V1 layout: `ver_len = (body_len << 2) | version` in byte 1, `cmd_type`
at byte 2, `enc` at byte 3. **That is not what this binary does.** Three comparisons in
the device layer settle it.

### 1.1 Evidence

**a) Outbound request validation** — `devlow_all.c:20717` (inside the DUML queue submit):

```c
n3000 = (**(_QWORD **)(a1 + 16) - *(_QWORD *)sub_140140EC0(&v15)) / 1000000LL;
if ( *a3 != 89 || a3[4] != 0 || (v8 = 1, a3[5] != 0xAA) )
  v8 = 0;
```

**b) Device response validation** — `devlow_all.c:22226`:

```c
if ( *(_BYTE *)a3 != 89 || *((_BYTE *)a3 + 4) != 0 || (v8 = 0, *((_BYTE *)a3 + 5) != 0xAA) )
```

**c) The approved evidence-response frame** — `devlow_all.c:30226`:

```c
if ( ((v32.m128i_i64[1] - v32.m128i_i64[0]) & 0xFFFFFFFFFFFFFFE0uLL) != 0x20
  || (void *)*((unsigned __int8 *)Src[0] + 1) != (void *)((char *)Src[1] - (char *)Src[0])
  || *(_BYTE *)v32.m128i_i64[0] != 89
  || *(_BYTE *)(v32.m128i_i64[0] + 1) != 0x97
  || *(_BYTE *)(v32.m128i_i64[0] + 4) != 0x80
  || *(_BYTE *)(v32.m128i_i64[0] + 5) != 0
  || *(_BYTE *)(v32.m128i_i64[0] + 6) != 0xAA )
```

Note the error string when it fails: `"Core evidence route packet is not the approved command."`
(`0x37` = 55 chars) — so byte 4 and byte 6 together identify *the command*, not just flags.

**d) Field names, verbatim from the error formatter** — `devlow_all.c:20741`:

```c
sub_140114AB4(v39, " DUML source=");
sub_140114A34(v38, v10, " destination=");
sub_140114A34(v37, Dst, " command=");
sub_140114A34(v36, Src, ":");
sub_140114A34(v35, v22, ": ");
```

So the frame has **source**, **destination**, and **command** fields, and the app formats
them as `source=… destination=… command=…:…: message`.

### 1.2 The layout

```
off  size  field                 verified by
 0    1    magic = 0x55          (a) (b) (c)
 1    1    total frame length    (c) `Src[0][1] == Src[1]-Src[0]`
 2    1    length high / reserved   UNKNOWN (always 0 for frames ≤ 255)
 3    1    header CRC-8          INFERRED (never compared; consistent with DJI)
 4    1    version + flags       (a)(b) = 0x00 request; (c) = 0x80 response
 5    1    source address        (a) 0xAA = app on request; (c) 0x00 = device on response
 6    1    destination address   (c) 0xAA = app on the device's response
 7    2    sequence (LE u16)     INFERRED — `sub_140140E4C()` assigns a u16 to request +2
 9    1    cmd_type              UNKNOWN
10    1    cmd_set               UNKNOWN
11    1    cmd_id                UNKNOWN
12    n    payload               INFERRED (standard DJI)
last 2     CRC-16               INFERRED
```

**Consequences that contradict the scaffold:**

| Scaffold assumption | Verified reality |
|---|---|
| `ver_len = (body_len << 2) \| version` in byte 1 | byte 1 is the **plain total frame length** |
| version at bits 0–1 of byte 1 | version/flags live in **byte 4**, whole byte |
| `cmd_type` at byte 2 | byte 2 is length-high / reserved |
| `enc` at byte 3 | byte 3 is the header CRC-8 |
| no source/destination concept | **source and destination are first-class** |
| max body 0x3f (63) | max **total** frame 255 |

**DUML frames are capped at 255 bytes.** That is not a limitation to work around — it is
the design. Bulk transfers go over PLB1 (`transport_bulk.md`), which carries ≤ 768-byte
payloads per frame. DUML is the **command** channel only.

### 1.3 Address roles

`0xAA` = the app (companion). `0x00` = the device. That is the whole addressing model
observed. A replacement client must send source `0xAA` and will receive source `0x00`
with destination `0xAA`.

---

## 2. The dispatcher — `sub_140148DE4` (1,873 bytes)

A bounded, thread-safe request/response queue. Not a framer; framing happens above it.

### 2.1 Admission bounds — `duml_core.c:193`

```c
if ( (unsigned __int64)(a5 - 1) > 0x752F
  || *(_BYTE *)(a3 + 1) == 0
  || (v38 = a3 + 8, *(_QWORD *)(a3 + 16) - *(_QWORD *)(a3 + 8) > 0x4000u) )
{
  sub_140126B7C(&Dst, "DUML request is out of bounds.");
```

| Bound | Value | Meaning |
|---|---|---|
| `a5` (timeout, ms) | `1 ..= 0x7530` = **1–30000 ms** | `(a5-1) > 0x752F` rejects 0 and > 30000 |
| request type byte (`a3+1`) | **must be non-zero** | 0 is not a valid command |
| payload size | **≤ 0x4000 = 16384** | vector `end - begin` |

Note the payload ceiling: 16 KB at the *dispatcher*, while a single frame is ≤ 255 bytes.
The dispatcher therefore accepts a logical request that must be fragmented by the frame
layer. **That fragmentation is not in `duml_core.c`** — it belongs to the caller.

### 2.2 Queue depth — `duml_core.c:261`

```c
n0x20 = *(_QWORD *)(a1 + 584);
if ( n0x20 >= 0x20 )
{
  sub_140126B7C(&Dst, "DUML dispatcher queue is full.");
```

**Max 32 pending requests.** Fixed-size ring at `a1+552`, power-of-two mask
`a1+576 &= (a1+568 - 1)`, growth via `sub_14013B8F4`.

### 2.3 Deadline

```c
*(_QWORD *)sub_140140EC0(&v37) + 1000000 * a5
```

`a5` is milliseconds, multiplied by 1,000,000 → the clock is **nanoseconds**
(`std::chrono::steady_clock` on Windows is 100 ns ticks, so 1e6 ns = 1 ms). Consistent
with `sub_140140EC0` being called elsewhere and divided by `1000000LL` to get ms
(`devlow_all.c:20716`).

### 2.4 Sequence allocation — `duml_core.c:219`

```c
*(_WORD *)(a3 + 2) = sub_140140E4C();
```

A global monotonically increasing **u16** written back into the caller's request struct
at `+2`. Wraps at 65536; the binary performs no duplicate detection.

### 2.5 Dispatcher errors, verbatim

```
DUML request is out of bounds.
DUML dispatcher queue is full.
DUML dispatcher is busy.
DUML dispatcher stopped.
DUML operation timed out.
DUML request expired before it was written.
DUML request expired before a device connection was available.
DUML response exceeded its bounded stream budget.
DUML response timed out.
```

`"DUML request expired before a device connection was available."` is the key one: a
request can be **queued before USB is up** and will be dropped on deadline, not retried.

---

## 3. DUSS function matching — `sub_140147F10` (1,928 bytes)

Already summarised in `recovered\spec\transport_bulk.md`; corroborated here.

```
interface class/subclass/protocol  ff / 43 / 01    (approved DUSS USB function)
exactly one bulk IN endpoint  +  one bulk OUT endpoint
```

Verbatim errors:

```
DUSS USB requires one bulk input and one bulk output
DUSS USB endpoint direction is ambiguous
not a supported bulk pair
descriptor does not match the approved function contract
multiple DUSS USB functions are ambiguous
approved DUSS USB function was not found
unsupported or incomplete managed USB identity
```

`ff/43/01` is the DUML/command interface. `ff/54/03` (from
`recovered\notes\related_projects.md`) is the **pcdisplay** interface used by
`juliensnz/goggles3-analog` — a different function on the same device, and not needed by
a replacement uploader.

---

## 4. PLB1 — the bulk frame (verified independently)

From `duml_core.c:24`, `sub_140134204`:

```c
if ( (*v3 | (v3[1] << 8) | (*((unsigned __int16 *)v3 + 1) << 16)) == 0x31424C50 && v3[4] == 1 )
{
  n0x300 = *((unsigned __int16 *)v3 + 10);
  if ( n0x18 == n0x300 + 24 && (unsigned __int16)n0x300 <= 0x300u )
```

`0x31424C50` = `"PLB1"` little-endian. Version byte must be `1`. Total length must equal
`payload_len + 24`. `payload_len` at offset 20, ceiling `0x300` = **768**.

This independently confirms `X:\g3\recovered\spec\transport_bulk.md`, which was written
from `sub_1401344B0` (the builder). Two derivations agree.

---

## 5. Corrective action for `g3ctl/crates/g3-duml/`

The scaffold was written against public DJI documentation and is **honestly marked** —
every public-derived value carries `// FILL:`. That discipline paid off: the assumptions
are wrong in a specific, correctable way rather than buried.

Required changes:

1. `frame::HEADER_LEN` — the header is **12 bytes** if the standard cmd triple holds, or
   7 bytes minimum. Pending capture. Do not assume 8.
2. Byte 1 is the **total frame length**, not a packed `ver_len`. `DUML_LENGTH_SHIFT` and
   `DUML_VERSION_MASK` must go.
3. Byte 4 carries version/flags: `0x00` request, `0x80` on the device's response.
4. Add `ADDR_APP = 0xAA`, `ADDR_DEVICE = 0x00`.
5. `DUML_V1_MAX_BODY` → the ceiling is **255 total frame bytes**, not 63 body bytes.
6. `src\spec.rs` gains the verified constants above; the existing `PUBLIC_V1` stays as a
   named alternative dialect so nothing silently changes behaviour.
7. Keep `// FILL:` on bytes 7–11 (sequence, cmd_type, cmd_set, cmd_id) and on both CRC
   spans — those are still INFERRED.

### `// FILL:` — what a single capture settles

- byte 2 (length high byte, or reserved)
- byte 3 (header CRC-8 span and seed)
- bytes 7–11 (sequence, cmd_type, cmd_set, cmd_id)
- CRC-16 span and seed
- whether the outgoing request's destination is `0x00` or a different device address

One `duml.send` with a USB capture and all seven resolve at once.

---

## 6. Reproduction


