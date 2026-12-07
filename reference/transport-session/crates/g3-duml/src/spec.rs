//! Frame parameters as data, so the frame layer reads geometry from one place.
//!
//! Everything here is **PROVEN** from the companion's own CRC and builder
//! routines in `device-layer-FULL.c`:
//!
//! * CRC-8 `sub_140155808` — bitwise, poly `0x8C` (reflected `0x31`), no final XOR.
//! * CRC-16 `sub_1401557A8` — bitwise, poly `0x8408` (reflected `0x1021`), no final XOR.
//! * Builder `sub_140155868` — seeds, spans, the 0x3FF length ceiling, and the
//!   byte-2 `(len>>8)&0x03 | 0x04` version marker.
//!
//! The one thing still unconfirmed is the *meaning* of header bytes 7 and 8 and
//! whether the payload pair-swap is unconditional; see [`HEADER_FIELDS_CONFIRMED`].

/// DUML frame magic. The vendor error text calls the format "V1" (`0x00257f63`).
pub const DUML_MAGIC: u8 = 0x55;

// --- Addresses (PROVEN) ---------------------------------------------------

/// Source/destination address of the companion (app role).
pub const ADDR_APP: u8 = 0xAA;

/// Source/destination address of the goggles (device role).
pub const ADDR_DEVICE: u8 = 0x00;

// --- Byte 4 flags (PROVEN) ------------------------------------------------

/// Byte 4 of an outbound request. PROVEN: `devlow_all.c:20717`/`:22226`.
pub const FLAGS_REQUEST: u8 = 0x00;

/// Byte 4 of the device's approved response. PROVEN: `devlow_all.c:30232`.
pub const FLAGS_RESPONSE: u8 = 0x80;

/// Bit in byte 4 that marks a response.
pub const FLAGS_RESPONSE_BIT: u8 = 0x80;

// --- Byte 2: length high bits + version marker (PROVEN, sub_140155868) ----

/// Mask of the length high bits in byte 2 (frame length bits 8–9).
pub const LEN_HIGH_MASK: u8 = 0x03;

/// Bit 2 of byte 2, an always-set version marker.
pub const VERSION_MARKER: u8 = 0x04;

/// Frame-length ceiling. PROVEN: `sub_140155868` throws above `0x3FF` (1023).
/// The length is carried as 10 bits: low 8 in byte 1, high 2 in byte 2.
pub const MAX_FRAME_LEN: usize = 0x3FF;

// --- CRC parameters (PROVEN) ----------------------------------------------

/// CRC-8 seed. PROVEN: `sub_140155868`.
pub const CRC8_SEED: u8 = 0x77;

/// CRC-8 span: `buf[0..3)` (bytes 0,1,2), result stored at byte 3. PROVEN.
pub const CRC8_SPAN: usize = 3;

/// CRC-16 seed. PROVEN: `sub_140155868`.
pub const CRC16_SEED: u16 = 0x3692;

// CRC-16 span is `buf[0 .. len-2)`; the two CRC-16 bytes are stored low then
// high (high byte last). Both are handled in `frame::Frame::encode`/`decode`.

/// Operational payload ceiling for a `duml.send` command, 64 bytes. PROVEN:
/// the transport dispatcher rejects a longer payload (`transport payload
/// exceeds bound`). This is tighter than the frame can structurally hold, so it
/// is enforced by the caller, not the frame codec.
pub const DUML_SEND_MAX_PAYLOAD: usize = 0x40;

/// Largest payload a frame can structurally carry: the length ceiling minus the
/// 11-byte header and 2-byte CRC-16 trailer.
pub const DUML_V1_MAX_PAYLOAD: usize = MAX_FRAME_LEN - 13;

/// Byte offsets in a V1 frame. PROVEN from `sub_140155868` except where noted.
pub mod offsets {
    /// Magic `0x55`.
    pub const MAGIC: usize = 0;
    /// Frame length, low 8 bits.
    pub const LEN_LOW: usize = 1;
    /// Length high bits + version marker. See [`super::VERSION_MARKER`].
    pub const LEN_HIGH_VER: usize = 2;
    /// CRC-8 over bytes `[0..3)`.
    pub const HEADER_CRC8: usize = 3;
    /// Request/response flags. See [`super::FLAGS_REQUEST`].
    pub const FLAGS: usize = 4;
    /// Source address.
    pub const SOURCE: usize = 5;
    /// Destination address.
    pub const DESTINATION: usize = 6;
    /// First opaque header byte (struct offset 3). Semantic UNKNOWN.
    pub const HEADER7: usize = 7;
    /// Second opaque header byte (struct offset 32). Semantic UNKNOWN.
    pub const HEADER8: usize = 8;
    /// Command set.
    pub const CMD_SET: usize = 9;
    /// Command id.
    pub const CMD_ID: usize = 10;
    /// First payload byte.
    pub const PAYLOAD: usize = 11;
}

/// Whether header bytes 7 and 8 and the payload pair-swap are confirmed.
///
/// `false`: the CRC, spans, seeds and field *positions* are PROVEN, but the
/// *meaning* of bytes 7/8 and whether the builder's payload byte-pair swap is
/// unconditional both still need one captured `duml.send`. Encode leaves 7/8 as
/// caller-supplied (default 0) and does not swap, so a frame this build emits is
/// byte-accurate except possibly for those two bytes and pair ordering. The
/// transmit site warns once while this is false.
pub const HEADER_FIELDS_CONFIRMED: bool = false;

/// The `PLB1` bulk frame, confirmed twice and independently. (Unchanged.)
///
/// PROVEN: `duml_core.c:24` (`sub_140134204`, parser) compares the magic, the
/// version byte, `total == payload_len + 24`, and `payload_len <= 0x300`.
pub mod pb1 {
    /// `"PLB1"` little-endian.
    pub const MAGIC: u32 = 0x3142_4C50;
    /// Fixed header length; payload follows immediately.
    pub const HEADER_LEN: usize = 24;
    /// Only version 1 is accepted.
    pub const VERSION: u8 = 1;
    /// Offset of `payload_len` (u16 LE).
    pub const LEN_OFFSET: usize = 20;
    /// Largest payload a single frame may carry.
    pub const MAX_PAYLOAD: usize = 0x300;
}

/// CRC seeds and the frame-length ceiling for one frame dialect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameSpec {
    /// Seed for the header CRC-8.
    pub crc8_seed: u8,
    /// Seed for the body CRC-16.
    pub crc16_seed: u16,
    /// Largest total frame length the length field may declare.
    pub max_frame_len: usize,
}

impl FrameSpec {
    /// The V1 dialect, verified against the companion's CRC and builder code.
    pub const VERIFIED_V1: Self = Self {
        crc8_seed: CRC8_SEED,
        crc16_seed: CRC16_SEED,
        max_frame_len: MAX_FRAME_LEN,
    };

    /// Largest payload this dialect can carry (11-byte header + 2-byte CRC-16).
    pub const fn max_payload(&self) -> usize {
        self.max_frame_len.saturating_sub(13)
    }
}

impl Default for FrameSpec {
    fn default() -> Self {
        Self::VERIFIED_V1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_ceiling_follows_from_the_length_field() {
        assert_eq!(FrameSpec::VERIFIED_V1.max_payload(), 0x3FF - 13);
        assert_eq!(DUML_V1_MAX_PAYLOAD, 1010);
    }

    #[test]
    fn duml_send_bound_is_tighter_than_the_frame() {
        assert!(DUML_SEND_MAX_PAYLOAD < DUML_V1_MAX_PAYLOAD);
    }
}
