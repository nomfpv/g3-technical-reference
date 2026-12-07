# g3 bulk transport frame ("PLB1") — core/embedded_50553.exe

The device layer wraps each USB bulk message in a fixed 24-byte header + payload frame.
Confirmed from `sub_140134204` (parse) and `sub_1401344B0` (build).

## Frame layout (little-endian)
```
off  size  field
0    4     magic  = "PLB1"  (0x31424C50)
4    1     version = 1 (parser rejects anything else -> "unsupported bulk frame")
5    1     type/role byte            (build: a2[0];  parse -> struct+8)
6    2     u16 field A               (a2[2..3];        parse -> struct[5] WORD)
8    4     u32 field B               (a2[4..7];        parse -> v11)
12   4     u32 field C               (a2[8..11];       parse -> v12)
16   4     u32 field D               (a2[12..15];      parse -> v13)
20   2     u16 payload_len           (build writes (a2.word16 - a2.word12); parse reads word@10 = off20)
22   2     u16 field E               (a2[?]; build writes a2.word8; parse -> v14 word@11 = off22)
24   N     payload bytes (N = payload_len)
```
- Total frame length MUST equal `payload_len + 24`, else `"bulk frame length mismatch"`.
- `payload_len` MUST be `<= 0x300` (768). Build throws `std::invalid_argument("bulk payload exceeds maximum")` if payload > 768.
- Frame < 24 bytes -> `"short bulk frame"`.
- Magic/version mismatch -> `"unsupported bulk frame"`.

UNCERTAIN: exact semantic names of fields A..E and the type byte (offsets are certain, meanings are
inferred). `payload_len` is at off 20 per the parser (`*((u16*)v3+10)`), and the build computes it as a
difference of two words in the source struct — needs confirming field E vs payload_len ordering by
reading `sub_14013402C`/`sub_14013419C` (append-u16-LE helpers) and the source struct `a2`.

Helpers:
- `sub_14013419C(dst, u16)` = append one u16 LE to a growable byte vector (used for every header field).
- `sub_140133E50(dst, cur, src, len)` = append `len` payload bytes.
- `sub_140133DAC(dst, src, len)` = copy payload out on parse.
- `sub_14013402C` = reserve/resize the vector to `Size`.

## DUML dispatcher `sub_140148DE4` (1873 bytes)
Queued, thread-safe request/response engine (uses `_Mtx_lock`/`_Mtx_unlock`, `_Cnd_signal`).
- Queue full  -> `"DUML dispatcher queue is full."`
- Timeout      -> `"DUML operation timed out."`
- Oversize req -> `"DUML request is out of bounds."`
Signature (reference): `(a1 ctx, a2, a3, char a4, a5, int a6, char a7)`. A worker thread drains the queue and
performs bulk write/read via libusb0; a condvar wakes the caller with the response. (Detail pass pending.)

## DUSS USB function match `sub_140147F10` (1928 bytes)
Validates the goggles expose the approved bulk function before use:
- Requires exactly one bulk IN + one bulk OUT endpoint ("DUSS USB requires one bulk input and one bulk output").
- Interface contract class/subclass/proto `ff/43/01` (the "approved DUSS USB function").
- Errors: "BULK Interface", "DUSS USB endpoint direction is ambiguous", "...not a supported bulk pair",
  "...descriptor does not match the approved function contract", "multiple DUSS USB functions are ambiguous",
  "approved DUSS USB function was not found", "unsupported or incomplete managed USB identity".

Exported pseudocode: `X:\reference\build\mcp_out\duml_core.c`.
