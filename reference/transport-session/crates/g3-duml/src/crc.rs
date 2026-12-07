//! CRC-8 and CRC-16 as DUML uses them.
//!
//! Both are reflected (LSB-first) CRCs with no final XOR. **PROVEN** from the
//! companion's own bitwise routines in `device-layer-FULL.c`:
//!
//! * CRC-8  `sub_140155808`: `c ^= p[i]; for _ in 0..8 { c = if c&1 { (c>>1)^0x8C } else { c>>1 } }`
//! * CRC-16 `sub_1401557A8`: the same shape with `0x8408`.
//!
//! `0x8C` is the reflection of `0x31`; `0x8408` is the reflection of `0x1021`.
//! Seeds (`0x77` / `0x3692`) and spans come from the builder `sub_140155868`
//! and live in [`crate::spec`]; the frame layer passes the seeds in so a future
//! dialect can override them without touching this code.

/// Whether the CRC polynomials, seeds and spans are verified against the binary.
///
/// `true`: the two bitwise loops and the builder were read directly
/// (`sub_140155808`, `sub_1401557A8`, `sub_140155868`), so the CRC layer is no
/// longer a candidate. What remains unconfirmed is not the CRC but the meaning
/// of header bytes 7/8 and the payload pair-swap — see
/// [`crate::spec::HEADER_FIELDS_CONFIRMED`], which the transmit site warns on.
pub const CRC_CONFIRMED: bool = true;

/// Reflected CRC-8 polynomial. PROVEN from `sub_140155808`.
pub const CRC8_POLY: u8 = 0x8c;

/// Reflected CRC-16 polynomial. PROVEN from `sub_1401557A8`.
pub const CRC16_POLY: u16 = 0x8408;

const CRC8_TABLE: [u8; 256] = build_crc8_table();
const CRC16_TABLE: [u16; 256] = build_crc16_table();

const fn build_crc8_table() -> [u8; 256] {
    let mut table = [0u8; 256];
    let mut index = 0usize;
    while index < 256 {
        let mut value = index as u8;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 1 != 0 {
                (value >> 1) ^ CRC8_POLY
            } else {
                value >> 1
            };
            bit += 1;
        }
        table[index] = value;
        index += 1;
    }
    table
}

const fn build_crc16_table() -> [u16; 256] {
    let mut table = [0u16; 256];
    let mut index = 0usize;
    while index < 256 {
        let mut value = index as u16;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 1 != 0 {
                (value >> 1) ^ CRC16_POLY
            } else {
                value >> 1
            };
            bit += 1;
        }
        table[index] = value;
        index += 1;
    }
    table
}

/// CRC-8 over `data`, seeded with `seed`.
///
/// The polynomial is [`CRC8_POLY`] (a `// FILL:` candidate); the seed is the
/// caller's. With any poly, an empty input returns the seed unchanged, which is
/// the one property this function guarantees before a capture exists.
pub fn crc8(data: &[u8], seed: u8) -> u8 {
    let mut crc = seed;
    for &byte in data {
        crc = CRC8_TABLE[(crc ^ byte) as usize];
    }
    crc
}

/// CRC-16 over `data`, seeded with `seed`. Polynomial is [`CRC16_POLY`], a
/// `// FILL:` candidate.
pub fn crc16(data: &[u8], seed: u16) -> u16 {
    let mut crc = seed;
    for &byte in data {
        crc = (crc >> 8) ^ CRC16_TABLE[((crc ^ u16::from(byte)) & 0xff) as usize];
    }
    crc
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_input_returns_the_seed_whatever_the_poly() {
        // Poly-independent: the only CRC property this build can assert before a
        // captured frame confirms [`CRC8_POLY`]/[`CRC16_POLY`].
        assert_eq!(crc8(&[], 0x77), 0x77);
        assert_eq!(crc8(&[], 0x00), 0x00);
        assert_eq!(crc16(&[], 0x3692), 0x3692);
    }

    #[test]
    fn crc_is_order_sensitive_and_deterministic() {
        assert_eq!(crc8(b"duml", 0x77), crc8(b"duml", 0x77));
        assert_ne!(crc8(b"duml", 0x77), crc8(b"lmud", 0x77));
        assert_eq!(crc16(b"duml", 0x3692), crc16(b"duml", 0x3692));
        assert_ne!(crc16(b"duml", 0x0000), crc16(b"duml", 0x3692));
    }

    /// The CRC-8 table the proven poly `0x8C` produces. No longer ignored: the
    /// polynomial was read directly from `sub_140155808`.
    #[test]
    fn crc8_table_head_matches_the_proven_poly() {
        assert_eq!(
            &CRC8_TABLE[..8],
            &[0x00, 0x5e, 0xbc, 0xe2, 0x61, 0x3f, 0xdd, 0x83]
        );
    }
}
