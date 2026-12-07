# DUML V1 frame — SPECIFIED from the builder

**Source:** `07-references/implementation reference/device-layer-FULL.c`
**Functions:** `sub_140155868` @ `0x140155868` (builder), `sub_140155808` @ `0x140155808`
(CRC-8), `sub_1401557A8` @ `0x1401557a8` (CRC-16).

**Grade: SPECIFIED.** Every byte assignment below is a literal store in the builder. The
polynomials are visible in the CRC routines. This supersedes the INFERRED table in
`duml-framing.md` for every field listed here.

---

## 1. The frame, in store order

```c
n0x3FF = (payload.end - payload.begin) + 13;
if (n0x3FF > 0x3FF) throw "DUML frame exceeds V1 length";

buf[0]  = 0x55;                          // magic
buf[1]  = n0x3FF;                        // total length, low byte
buf[2]  = (n0x3FF >> 8) & 0x03 | 0x04;   // length high bits | version marker
buf[3]  = crc8(buf, 3, 0x77);            // CRC-8 over bytes [0,3), seed 0x77
buf[4]  = hdr[0];                        // flags
buf[5]  = hdr[1];                        // source
buf[6]  = hdr[2];                        // destination
buf[7]  = hdr[3];
buf[8]  = hdr[32];
buf[9]  = hdr[4];                        // command_set
buf[10] = hdr[5];                        // command_id
// payload bytes follow from buf[11]
swap_adjacent_pairs(payload_tail);       // u16 endianness pass over the payload
crc16 = crc16(buf, len - 2, 0x3692);     // CRC-16 over [0, len-2), seed 0x3692
buf[len - 2] = crc16 & 0xFF;             // low
buf[len - 1] = crc16 >> 8;               // high  <- big-endian on the wire
```

### Field table

| Byte | Value | Status |
|---|---|---|
| 0 | `0x55` | SPECIFIED |
| 1 | total length, `payload_len + 13`, low byte | SPECIFIED |
| 2 | `(len >> 8) & 0x03 \| 0x04` — high 2 bits of length, **bit 2 always set** | SPECIFIED |
| 3 | CRC-8 over bytes 0–2, seed `0x77` | SPECIFIED |
| 4 | flags | SPECIFIED (constant `0x00` req / `0x80` resp from caller) |
| 5 | source | SPECIFIED |
| 6 | destination | SPECIFIED |
| 7 | header field at offset 3 | SPECIFIED as a byte; **name unresolved** |
| 8 | header field at offset 32 | SPECIFIED as a byte; **name unresolved** |
| 9 | `command_set` | SPECIFIED — matches `duml.send`'s `command_set` |
| 10 | `command_id` | SPECIFIED — matches `duml.send`'s `command_id` |
| 11.. | payload | SPECIFIED |
| `len-2` | CRC-16 **low** | SPECIFIED |
| `len-1` | CRC-16 **high** | SPECIFIED — big-endian placement |

Header overhead is **13 bytes**: 11 fixed + 2 CRC. Payload starts at byte 11.

---

## 2. The CRCs

Both are **reflected / LSB-first**, no final XOR, seed supplied by the caller.

### CRC-8 — `sub_140155808`

```c
uint8_t crc8(const uint8_t *p, size_t n, uint8_t seed) {
    uint8_t c = seed;
    for (size_t i = 0; i < n; i++) {
        c ^= p[i];
        for (int j = 8; j; j--)
            c = (c & 1) ? (c >> 1) ^ 0x8C : (c >> 1);
    }
    return c;
}
```

**Poly `0x8C` reflected** — i.e. the normal-form polynomial is `0x31`
(`x⁵ + x⁴ + 1`, reflected `0x31` → `0x8C`). This is the standard DJI CRC-8, now
confirmed from the binary rather than assumed.

### CRC-16 — `sub_1401557A8`

```c
uint16_t crc16(const uint8_t *p, size_t n, uint16_t seed) {
    uint16_t c = seed;
    for (size_t i = 0; i < n; i++) {
        c ^= p[i];
        for (int j = 8; j; j--)
            c = (c & 1) ? (c >> 1) ^ 0x8408 : (c >> 1);
    }
    return c;
}
```

**Poly `0x8408` reflected** — normal form `0x1021` (CRC-16/CCITT). Seed for the frame is
`0x3692`.

### Seeds

| CRC | Span | Seed |
|---|---|---|
| CRC-8 | `buf[0..3)` — the three bytes before the CRC itself | `0x77` |
| CRC-16 | `buf[0 .. len-2)` — everything but the two CRC bytes | `0x3692` |

Seed `0x3692` is an initial value, not a residue: there is no final XOR anywhere in either
routine.

---

## 3. Corrections to earlier notes

| Earlier claim | Corrected |
|---|---|
| max DUML frame **255** bytes | **`0x3FF` = 1023** bytes. `n0x3FF > 0x3FF` throws. |
| byte 2 "length high, UNKNOWN" | `(len >> 8) & 0x03 \| 0x04` — bits 0–1 carry length bits 8–9, bit 2 is a constant version marker. |
| byte 3 "CRC-8 INFERRED" | SPECIFIED, span `[0,3)`, seed `0x77`. |
| bytes 7–8 "seq LE u16 INFERRED" | **Not a `u16`.** Two independent header fields (offsets 3 and 32) written as single bytes. |
| bytes 9–11 `cmd_type`/`cmd_set`/`cmd_id` UNKNOWN | Byte 9 = `command_set`, byte 10 = `command_id` (SPECIFIED, cross-checked against `duml.send`). **Byte 11 is payload**, not a command byte — there is no separate `cmd_type` on the wire. |
| CRC-16 "span/seed UNKNOWN" | SPECIFIED: span `[0, len-2)`, seed `0x3692`, big-endian at the tail. |

The "cmd_type" concept does not survive. The request/response role is carried entirely by
byte 4's high bit, and bytes 9/10 are the command pair.

---

## 4. Rust shape

```rust
pub const MAGIC: u8 = 0x55;
pub const HEADER_LEN: usize = 11;
pub const OVERHEAD: usize = 13;          // 11 fixed + 2 CRC
pub const MAX_FRAME: usize = 0x3FF;      // 1023
pub const VERSION_MARKER: u8 = 0x04;

pub const CRC8_POLY: u8 = 0x8C;          // reflected 0x31
pub const CRC8_SEED: u8 = 0x77;
pub const CRC8_SPAN: usize = 3;

pub const CRC16_POLY: u16 = 0x8408;      // reflected 0x1021
pub const CRC16_SEED: u16 = 0x3692;
```

`CRC_CONFIRMED` can now flip to **true for the polynomial and the spans.** What a capture
still buys you is the *values* of header bytes 7 and 8 and the payload pair-swap rule — not
the checksum.

### Verification vectors

No captured frame is available, so the builder gives no end-to-end vector. What can be
asserted offline:

- `crc8(&[], 0, 0x77) == 0x77` — the routine is a pure accumulator.
- `crc8(&[0x55, len, hi], 3, 0x77)` must vary with every length byte.
- Frame length invariant: `buf.len() == payload.len() + 13` for all payloads up to 1010
  bytes.
- A frame built with the wrong seed must fail round-trip against `crc16(.., 0x3692)`
  only at the last two bytes — a useful negative test.

The one thing that needs hardware: confirm bytes 7 and 8 against a real request, and
confirm the payload pair-swap is unconditional or conditional on the command.
