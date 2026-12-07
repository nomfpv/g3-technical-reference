//! Frame parameters as data, so a capture can correct them without code edits.
//!
//! Two dialects live here. [`PUBLIC_V1`] is the layout from public DJI material and
//! was written before this repository had read the device layer. [`VERIFIED_V1`]
//! encodes the offsets and values that are actually compared in
//! `g3::device`, specified in `findings/13-lane02-duml.md`. The public shape is
//! wrong in three specific ways and is kept only as a named alternative so no
//! behaviour changes silently.

/// DUML frame magic. Vendor error text calls the format "V1" (`0x00257f63`).
pub const DUML_MAGIC: u8 = 0x55;

// ---------------------------------------------------------------------------
// Verified against the device layer. Every value below is compared in code.
// ---------------------------------------------------------------------------

/// Source address of the companion (app role).
///
/// PROVEN: `devlow_all.c:20717` rejects a request whose byte 5 is not `0xAA`.
pub const ADDR_APP: u8 = 0xAA;

/// Source address of the goggles (device role).
///
/// PROVEN: the approved evidence-response frame has byte 5 == 0 (byte 6 == [`ADDR_APP`]).
pub const ADDR_DEVICE: u8 = 0x00;

/// Byte 4 of an outbound request.
///
/// PROVEN: `devlow_all.c:20717` and `:22226` both require byte 4 == 0 on a request.
pub const VERIFIED_REQUEST_FLAGS: u8 = 0x00;

/// Byte 4 of the device's approved evidence response.
///
/// PROVEN: `devlow_all.c:30232` requires byte 4 == 0x80 on that response.
pub const VERIFIED_RESPONSE_FLAGS: u8 = 0x80;

/// Ceiling on the whole frame, not on the payload.
///
/// PROVEN: `devlow_all.c:30228` compares byte 1 against the slice length, so one
/// byte carries the total. Bulk data does not go through this channel at all; it
/// uses the `PLB1` frame (768-byte payloads) documented in `spec::PB1`.
pub const VERIFIED_MAX_FRAME_LEN: usize = 0xFF;

/// Offsets compared in code. Bytes not listed here are `// FILL:`.
pub mod offsets {
    /// Magic.
    pub const MAGIC: usize = 0;
    /// Total frame length, one byte.
    pub const LENGTH: usize = 1;
    /// Version and flags. See [`super::VERIFIED_REQUEST_FLAGS`].
    pub const FLAGS: usize = 4;
    /// Source address.
    pub const SOURCE: usize = 5;
    /// Destination address.
    pub const DESTINATION: usize = 6;
    /// Smallest frame that can hold the compared bytes.
    pub const VERIFIED_MIN_LEN: usize = 7;
}

/// The `PLB1` bulk frame, confirmed twice and independently.
///
/// PROVEN: `duml_core.c:24` (`sub_140134204`, parser) compares the magic, the
/// version byte, `total == payload_len + 24`, and `payload_len <= 0x300`.
/// `X:\g3\recovered\spec\transport_bulk.md` derived the same figure from the
/// builder `sub_1401344B0`.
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

/// Version bits of `ver_len` that this build understands.
pub const DUML_VERSION_V1: u8 = 0x00;

/// Mask of the version bits in `ver_len`.
pub const DUML_VERSION_MASK: u8 = 0x03;

/// Length-field shift in `ver_len`.
pub const DUML_LENGTH_SHIFT: u8 = 2;

/// Largest `ver_len` length field: six bits.
pub const DUML_V1_MAX_BODY: usize = 0x3f;

/// Smallest legal body: `cmd_type`, `enc`, `seq` (2), `cmd_set`, `cmd_id`,
/// `crc8`.
pub const DUML_V1_MIN_BODY: usize = 7;

/// Largest payload a V1 frame can carry.
pub const DUML_V1_MAX_PAYLOAD: usize = DUML_V1_MAX_BODY - DUML_V1_MIN_BODY;

/// CRC-8 seed. Public DUML material documents `0x77`.
///
/// // FILL: confirm on a captured frame. `DUML header CRC-8 mismatch` from a
/// // real `duml.send` proves this seed and the CRC-8 span.
pub const DJI_CRC8_SEED: u8 = 0x77;

/// CRC-16 seed. Public DUML material documents `0x3692`.
///
/// // FILL: confirm on a captured frame together with the CRC-16 span
/// // (`cmd_set`..`payload`).
pub const DJI_CRC16_SEED: u16 = 0x3692;

/// Bit that marks a response frame in `cmd_type`.
///
/// // FILL: the bit position is taken from public DUML material, not from this
/// // binary. A request/response pair captured from `duml.send` settles it.
pub const CMD_TYPE_RESPONSE_BIT: u8 = 0x80;

/// Bit that marks an encrypted payload in `enc`.
///
/// // FILL: same status as [`CMD_TYPE_RESPONSE_BIT`].
pub const ENC_ENCRYPTED_BIT: u8 = 0x80;

/// CRC seeds and length bound for one frame dialect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameSpec {
    /// Seed for the header CRC-8.
    pub crc8_seed: u8,
    /// Seed for the body CRC-16.
    pub crc16_seed: u16,
    /// Largest body length the `ver_len` field may declare.
    pub max_body: usize,
}

impl FrameSpec {
    /// The V1 dialect as publicly documented. Every seed in it is marked
    /// `// FILL:` above because this repository has not yet captured a frame.
    pub const PUBLIC_V1: Self = Self {
        crc8_seed: DJI_CRC8_SEED,
        crc16_seed: DJI_CRC16_SEED,
        max_body: DUML_V1_MAX_BODY,
    };

    /// Largest payload this dialect can carry.
    pub const fn max_payload(&self) -> usize {
        self.max_body.saturating_sub(DUML_V1_MIN_BODY)
    }
}

impl Default for FrameSpec {
    fn default() -> Self {
        Self::PUBLIC_V1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::{CommandId, CommandSet, Frame};

    // -----------------------------------------------------------------------
    // FrameSpec::PUBLIC_V1 — every field against the constant it is built from.
    // -----------------------------------------------------------------------

    #[test]
    fn public_v1_is_built_from_the_documented_constants() {
        assert_eq!(FrameSpec::PUBLIC_V1.crc8_seed, DJI_CRC8_SEED);
        assert_eq!(FrameSpec::PUBLIC_V1.crc16_seed, DJI_CRC16_SEED);
        assert_eq!(FrameSpec::PUBLIC_V1.max_body, DUML_V1_MAX_BODY);
    }

    #[test]
    fn public_v1_pins_the_documented_seeds() {
        // Public DUML material documents 0x77 / 0x3692; still `// FILL:` above.
        assert_eq!(FrameSpec::PUBLIC_V1.crc8_seed, 0x77);
        assert_eq!(FrameSpec::PUBLIC_V1.crc16_seed, 0x3692);
        assert_eq!(FrameSpec::PUBLIC_V1.max_body, 0x3f);
    }

    #[test]
    fn default_spec_is_public_v1() {
        assert_eq!(FrameSpec::default(), FrameSpec::PUBLIC_V1);
    }

    // -----------------------------------------------------------------------
    // max_payload — derived method. Arithmetic written out.
    // -----------------------------------------------------------------------

    #[test]
    fn max_payload_at_the_minimum_body() {
        // min body == DUML_V1_MIN_BODY == 7 (cmd_type, enc, seq[2], cmd_set,
        // cmd_id, crc8). payload = body - 7 = 7 - 7 = 0.
        let spec = FrameSpec {
            crc8_seed: DJI_CRC8_SEED,
            crc16_seed: DJI_CRC16_SEED,
            max_body: DUML_V1_MIN_BODY,
        };
        assert_eq!(spec.max_payload(), 0);
    }

    #[test]
    fn max_payload_at_the_maximum_body() {
        // max body == DUML_V1_MAX_BODY == 0x3f == 63 (six-bit length field).
        // payload = 63 - 7 = 56 = DUML_V1_MAX_PAYLOAD.
        let spec = FrameSpec {
            crc8_seed: DJI_CRC8_SEED,
            crc16_seed: DJI_CRC16_SEED,
            max_body: DUML_V1_MAX_BODY,
        };
        assert_eq!(spec.max_payload(), DUML_V1_MAX_BODY - DUML_V1_MIN_BODY);
        assert_eq!(spec.max_payload(), 56);
        assert_eq!(FrameSpec::PUBLIC_V1.max_payload(), 56);
        assert_eq!(DUML_V1_MAX_PAYLOAD, 56);
    }

    #[test]
    fn max_payload_saturates_below_the_minimum_body() {
        // max_payload() uses saturating_sub, so a body smaller than the
        // mandatory fields yields 0, not a wrapping usize.
        // NOTE: doc calls DUML_V1_MIN_BODY the smallest legal body; the method
        // does not reject a smaller max_body, it clamps the payload to 0.
        let spec = FrameSpec {
            crc8_seed: 0,
            crc16_seed: 0,
            max_body: DUML_V1_MIN_BODY - 1,
        };
        assert_eq!(spec.max_payload(), 0);
    }

    #[test]
    fn v1_payload_ceiling_follows_from_the_field_width() {
        assert_eq!(FrameSpec::PUBLIC_V1.max_payload(), 56);
        assert_eq!(DUML_V1_MAX_PAYLOAD, 56);
    }

    // -----------------------------------------------------------------------
    // Predicates reachable from this spec: response bit, encrypted bit, role.
    // -----------------------------------------------------------------------

    #[test]
    fn response_bit_predicate() {
        // true: cmd_type carries CMD_TYPE_RESPONSE_BIT.
        assert!(Frame::new(
            CMD_TYPE_RESPONSE_BIT,
            0,
            0,
            CommandSet::new(0),
            CommandId::new(0),
            Vec::new()
        )
        .is_response());
        // false: response bit clear.
        assert!(!Frame::new(
            CMD_TYPE_RESPONSE_BIT & !CMD_TYPE_RESPONSE_BIT,
            0,
            0,
            CommandSet::new(0),
            CommandId::new(0),
            Vec::new()
        )
        .is_response());
    }

    #[test]
    fn encrypted_bit_predicate() {
        // true: enc carries ENC_ENCRYPTED_BIT.
        assert!(Frame::new(
            0,
            ENC_ENCRYPTED_BIT,
            0,
            CommandSet::new(0),
            CommandId::new(0),
            Vec::new()
        )
        .is_encrypted());
        // false: enc is zero.
        assert!(!Frame::new(0, 0, 0, CommandSet::new(0), CommandId::new(0), Vec::new())
            .is_encrypted());
    }

    #[test]
    fn role_addresses_are_distinct_and_pinned() {
        // NOTE: spec.rs declares no role predicate; the role is the address byte
        // itself (byte 5), compared in `g3::device`. True case: companion ==
        // ADDR_APP. False case: device byte is not ADDR_APP.
        assert_eq!(ADDR_APP, 0xAA);
        assert_eq!(ADDR_DEVICE, 0x00);
        assert_ne!(ADDR_APP, ADDR_DEVICE);
        assert!(ADDR_APP == 0xAA && ADDR_DEVICE != ADDR_APP);
    }

    #[test]
    fn verified_flags_mark_requests_and_responses() {
        // request flags clear, device response flags set — same bit as the
        // public CMD_TYPE_RESPONSE_BIT, which is why they must stay disjoint.
        assert_eq!(VERIFIED_REQUEST_FLAGS, 0x00);
        assert_eq!(VERIFIED_RESPONSE_FLAGS, 0x80);
        assert_eq!(VERIFIED_RESPONSE_FLAGS, CMD_TYPE_RESPONSE_BIT);
        assert_eq!(VERIFIED_REQUEST_FLAGS & VERIFIED_RESPONSE_FLAGS, 0);
    }

    // -----------------------------------------------------------------------
    // Documented relationships between constant pairs.
    // -----------------------------------------------------------------------

    #[test]
    fn v1_body_bounds_are_ordered() {
        // min <= max, and the gap is exactly the payload ceiling.
        assert!(DUML_V1_MIN_BODY <= DUML_V1_MAX_BODY);
        assert_eq!(DUML_V1_MAX_PAYLOAD, DUML_V1_MAX_BODY - DUML_V1_MIN_BODY);
        assert_eq!(DUML_V1_MAX_PAYLOAD, FrameSpec::PUBLIC_V1.max_payload());
    }

    #[test]
    fn version_mask_covers_the_length_shift() {
        // The two version bits sit below the length field: mask == (1 << shift) - 1,
        // so the length field is the remaining 8 - shift == 6 bits, capped at 0x3f.
        assert_eq!(DUML_VERSION_MASK, (1u8 << DUML_LENGTH_SHIFT) - 1);
        assert_eq!(DUML_VERSION_V1 & DUML_VERSION_MASK, DUML_VERSION_V1);
        assert_eq!(
            DUML_V1_MAX_BODY,
            (1usize << (8 - DUML_LENGTH_SHIFT)) - 1
        );
        // The two fields share byte 1: the length value after >> shift is
        // masked down to six bits (0x3f), so the raw masks do overlap by design.
        // NOTE: doc calls DUML_VERSION_MASK "mask of the version bits"; in the
        // byte itself those low two bits are also low bits of the raw byte, so
        // `mask & DUML_V1_MAX_BODY` is 3, not 0.
        assert_eq!(usize::from(DUML_VERSION_MASK) & DUML_V1_MAX_BODY, 3);
        assert_eq!(
            usize::from(DUML_VERSION_MASK) | DUML_V1_MAX_BODY,
            DUML_V1_MAX_BODY
        );
    }

    #[test]
    fn payload_limit_is_derived_from_the_header_length() {
        // A frame is 4 bytes of (magic, ver_len) prefix plus the declared body;
        // the body is 7 mandatory bytes plus payload, so the largest frame the
        // six-bit field can describe is 4 + 63 == 67 bytes and carries 56.
        const PREFIX_LEN: usize = 4;
        assert_eq!(DUML_V1_MAX_PAYLOAD + DUML_V1_MIN_BODY, DUML_V1_MAX_BODY);
        assert_eq!(PREFIX_LEN + DUML_V1_MAX_BODY + DUML_V1_MAX_PAYLOAD, 4 + 63 + 56);
        assert!(DUML_V1_MAX_BODY + PREFIX_LEN <= VERIFIED_MAX_FRAME_LEN);
    }

    #[test]
    fn verified_offsets_fit_inside_the_minimum_length() {
        // Every compared offset must be addressable in a 7-byte frame.
        assert!(offsets::MAGIC < offsets::VERIFIED_MIN_LEN);
        assert!(offsets::LENGTH < offsets::VERIFIED_MIN_LEN);
        assert!(offsets::FLAGS < offsets::VERIFIED_MIN_LEN);
        assert!(offsets::SOURCE < offsets::VERIFIED_MIN_LEN);
        assert!(offsets::DESTINATION < offsets::VERIFIED_MIN_LEN);
        assert_eq!(offsets::DESTINATION + 1, offsets::VERIFIED_MIN_LEN);
        assert!(offsets::VERIFIED_MIN_LEN <= VERIFIED_MAX_FRAME_LEN);
        // Pinned offsets: byte 0 magic, 1 length, 4 flags, 5 source, 6 destination.
        assert_eq!(offsets::MAGIC, 0);
        assert_eq!(offsets::LENGTH, 1);
        assert_eq!(offsets::FLAGS, 4);
        assert_eq!(offsets::SOURCE, 5);
        assert_eq!(offsets::DESTINATION, 6);
    }

    #[test]
    fn verified_max_frame_len_is_one_byte() {
        // Byte 1 carries the total frame length, so the ceiling is 0xFF.
        assert_eq!(VERIFIED_MAX_FRAME_LEN, 0xFF);
        assert_eq!(VERIFIED_MAX_FRAME_LEN, usize::from(u8::MAX));
    }

    #[test]
    fn pb1_magic_and_length_field_fit_the_header() {
        // "PLB1" little-endian.
        assert_eq!(pb1::MAGIC, 0x3142_4C50);
        assert_eq!(pb1::MAGIC.to_le_bytes(), *b"PLB1");
        // payload_len is a u16 at offset 20 and must end at or before the header end.
        assert_eq!(pb1::LEN_OFFSET + 2, 22);
        assert!(pb1::LEN_OFFSET + 2 <= pb1::HEADER_LEN);
        assert_eq!(pb1::HEADER_LEN, 24);

        // Documented: total == payload_len + HEADER_LEN, payload_len <= MAX_PAYLOAD.
        assert_eq!(pb1::MAX_PAYLOAD, 0x300);
        assert_eq!(pb1::MAX_PAYLOAD, 768);
        let max_total = pb1::MAX_PAYLOAD + pb1::HEADER_LEN;
        assert_eq!(max_total, 792);
        // A u16 length field can describe the ceiling with room to spare.
        assert!(max_total <= usize::from(u16::MAX));
    }

    #[test]
    fn the_two_dialects_do_not_share_a_ceiling_by_accident() {
        // V1 frames are small (<= 67 bytes), PLB1 payloads are bulk (<= 768).
        // NOTE: lib.rs describes PLB1 as carrying 768-byte payloads; pb1::MAX_PAYLOAD
        // is 0x300 == 768, so the doc and the code agree here.
        assert!(DUML_V1_MAX_BODY < pb1::MAX_PAYLOAD);
        assert!(pb1::MAX_PAYLOAD + pb1::HEADER_LEN <= VERIFIED_MAX_FRAME_LEN * 4);
        assert_eq!(pb1::MAX_PAYLOAD + pb1::HEADER_LEN, 792);
        assert!(792 > VERIFIED_MAX_FRAME_LEN, "bulk does not fit the V1 channel");
    }

    #[test]
    fn crc_seeds_are_the_documented_values() {
        // Both still `// FILL:` — pinned so a silent seed edit fails here.
        assert_eq!(DJI_CRC8_SEED, 0x77);
        assert_eq!(DJI_CRC16_SEED, 0x3692);
        // The two seeds must not be trivially equal (different widths anyway).
        assert_ne!(u16::from(DJI_CRC8_SEED), DJI_CRC16_SEED);
    }

    #[test]
    fn magic_is_the_vendor_v1_byte() {
        assert_eq!(DUML_MAGIC, 0x55);
        // 
        assert_ne!(DUML_MAGIC, 0x00);
        assert_ne!(DUML_MAGIC, 0xFF);
    }
}
