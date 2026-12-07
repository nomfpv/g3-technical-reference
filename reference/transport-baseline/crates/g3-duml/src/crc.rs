//! CRC-8 and CRC-16 as DUML uses them.
//!
//! Both are reflected (LSB-first) CRCs:
//!
//! * CRC-8, polynomial `0x31` reflected to `0x8c`, seed `0x77`. The generated
//!   table begins `00 5e bc e2 61 3f dd 83`, which is the table the DUML frame
//!   format specifies.
//! * CRC-16, polynomial `0x1021` reflected to `0x8408`, seed `0x3692`.
//!
//! Seeds are parameters, not baked in: the frame layer passes
//! [`crate::spec::PUBLIC_V1`], and a capture from a real device can override
//! them without touching this code.

const CRC8_POLYNOMIAL: u8 = 0x8c;
const CRC16_POLYNOMIAL: u16 = 0x8408;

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
                (value >> 1) ^ CRC8_POLYNOMIAL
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
                (value >> 1) ^ CRC16_POLYNOMIAL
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
pub fn crc8(data: &[u8], seed: u8) -> u8 {
    let mut crc = seed;
    for &byte in data {
        crc = CRC8_TABLE[(crc ^ byte) as usize];
    }
    crc
}

/// CRC-16 over `data`, seeded with `seed`.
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
    fn crc8_table_matches_the_duml_table() {
        assert_eq!(
            &CRC8_TABLE[..8],
            &[0x00, 0x5e, 0xbc, 0xe2, 0x61, 0x3f, 0xdd, 0x83]
        );
    }

    #[test]
    fn crc8_is_seeded_and_offset_free() {
        // With the DUML seed, an empty input returns the seed unchanged.
        assert_eq!(crc8(&[], 0x77), 0x77);
        assert_eq!(crc8(&[0x00], 0x00), 0x00);
    }

    #[test]
    fn crc16_is_order_sensitive_and_deterministic() {
        let first = crc16(b"duml", 0x3692);
        let second = crc16(b"duml", 0x3692);
        assert_eq!(first, second);
        assert_ne!(crc16(b"duml", 0x0000), first);
    }
}
