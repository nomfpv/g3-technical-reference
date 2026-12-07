//! DUML V1 frame encode/decode.
//!
//! Layout (PROVEN from `sub_140155868`; all lengths in bytes):
//!
//! ```text
//!  0        0x55  magic
//!  1        frame_len & 0xFF                       (low 8 bits of total length)
//!  2        ((frame_len >> 8) & 0x03) | 0x04       (high 2 length bits | version marker)
//!  3        CRC-8 over bytes [0..3), seed 0x77
//!  4        flags            0x00 request / 0x80 response
//!  5        source           0xAA app / 0x00 device
//!  6        destination
//!  7        header byte A    (semantic UNKNOWN)
//!  8        header byte B    (semantic UNKNOWN)
//!  9        cmd_set
//! 10        cmd_id
//! 11..L-2   payload
//! L-2       CRC-16 low        over bytes [0..L-2), seed 0x3692
//! L-1       CRC-16 high       (high byte stored last)
//! ```
//!
//! `frame_len` is the whole frame including both CRCs. The maximum is 0x3FF
//! (1023); the builder throws above it. Every read is bounded by the caller's
//! slice and by [`FrameSpec::max_frame_len`]; a frame that declares more than it
//! carries is an error, never a short read.
//!
//! There is no `cmd_type` byte — bytes 7 and 8 are two independent header bytes
//! whose meaning is not yet captured (see [`crate::spec::HEADER_FIELDS_CONFIRMED`]),
//! and the payload is emitted verbatim (the builder's pair-swap, if
//! unconditional, is not yet applied).

use std::fmt;

use crate::crc::{crc16, crc8};
use crate::error::{Error, Result};
use crate::spec::{
    offsets, FrameSpec, ADDR_APP, ADDR_DEVICE, CRC8_SPAN, DUML_MAGIC, FLAGS_REQUEST, FLAGS_RESPONSE,
    FLAGS_RESPONSE_BIT, LEN_HIGH_MASK, VERSION_MARKER,
};

/// Fixed header bytes: magic, length low/high, CRC-8, flags, source,
/// destination, two opaque header bytes, cmd_set, cmd_id.
pub const HEADER_LEN: usize = 11;

/// Bytes after the payload: the CRC-16.
pub const TRAILER_LEN: usize = 2;

/// Smallest complete frame (empty payload).
pub const MIN_FRAME_LEN: usize = HEADER_LEN + TRAILER_LEN;

/// DUML command-set identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CommandSet(u8);

impl CommandSet {
    /// Wrap a wire value.
    pub const fn new(value: u8) -> Self {
        Self(value)
    }

    /// Wire value.
    pub const fn value(self) -> u8 {
        self.0
    }
}

impl fmt::Display for CommandSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "0x{:02x}", self.0)
    }
}

/// DUML command identifier, meaningful only inside its [`CommandSet`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CommandId(u8);

impl CommandId {
    /// Wrap a wire value.
    pub const fn new(value: u8) -> Self {
        Self(value)
    }

    /// Wire value.
    pub const fn value(self) -> u8 {
        self.0
    }
}

impl fmt::Display for CommandId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "0x{:02x}", self.0)
    }
}

/// A decoded DUML frame.
///
/// `header_a`/`header_b` are the two opaque header bytes (offsets 7 and 8) whose
/// meaning is not yet captured; they round-trip verbatim so a decoded frame
/// re-encodes byte-for-byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    flags: u8,
    source: u8,
    destination: u8,
    header_a: u8,
    header_b: u8,
    cmd_set: CommandSet,
    cmd_id: CommandId,
    payload: Vec<u8>,
}

impl Frame {
    /// Build a frame from every field, including the two opaque header bytes.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        flags: u8,
        source: u8,
        destination: u8,
        header_a: u8,
        header_b: u8,
        cmd_set: CommandSet,
        cmd_id: CommandId,
        payload: Vec<u8>,
    ) -> Self {
        Self {
            flags,
            source,
            destination,
            header_a,
            header_b,
            cmd_set,
            cmd_id,
            payload,
        }
    }

    /// Build a request from the app to `destination`. Flags clear, source
    /// [`ADDR_APP`], both opaque header bytes 0 (see
    /// [`crate::spec::HEADER_FIELDS_CONFIRMED`]).
    pub fn request(
        destination: u8,
        cmd_set: CommandSet,
        cmd_id: CommandId,
        payload: Vec<u8>,
    ) -> Self {
        Self::new(
            FLAGS_REQUEST,
            ADDR_APP,
            destination,
            0,
            0,
            cmd_set,
            cmd_id,
            payload,
        )
    }

    /// Build a response from the device to `destination` (response bit set).
    pub fn response(
        destination: u8,
        cmd_set: CommandSet,
        cmd_id: CommandId,
        payload: Vec<u8>,
    ) -> Self {
        Self::new(
            FLAGS_RESPONSE,
            ADDR_DEVICE,
            destination,
            0,
            0,
            cmd_set,
            cmd_id,
            payload,
        )
    }

    /// Raw byte-4 flags.
    pub const fn flags(&self) -> u8 {
        self.flags
    }

    /// Whether the response bit (byte 4, 0x80) is set.
    pub const fn is_response(&self) -> bool {
        self.flags & FLAGS_RESPONSE_BIT != 0
    }

    /// Source address (byte 5).
    pub const fn source(&self) -> u8 {
        self.source
    }

    /// Destination address (byte 6).
    pub const fn destination(&self) -> u8 {
        self.destination
    }

    /// First opaque header byte (offset 7, meaning not yet captured).
    pub const fn header_a(&self) -> u8 {
        self.header_a
    }

    /// Second opaque header byte (offset 8, meaning not yet captured).
    pub const fn header_b(&self) -> u8 {
        self.header_b
    }

    /// Command set (byte 9).
    pub const fn cmd_set(&self) -> CommandSet {
        self.cmd_set
    }

    /// Command id (byte 10).
    pub const fn cmd_id(&self) -> CommandId {
        self.cmd_id
    }

    /// Payload bytes (byte 11 onward).
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }

    /// Encode to wire bytes.
    pub fn encode(&self, spec: &FrameSpec) -> Result<Vec<u8>> {
        let max_payload = spec.max_payload();
        if self.payload.len() > max_payload {
            return Err(Error::PayloadTooLong {
                len: self.payload.len(),
                max: max_payload,
            });
        }
        let frame_len = HEADER_LEN + self.payload.len() + TRAILER_LEN;
        if frame_len > spec.max_frame_len {
            return Err(Error::PayloadTooLong {
                len: self.payload.len(),
                max: max_payload,
            });
        }

        let mut bytes = Vec::with_capacity(frame_len);
        bytes.push(DUML_MAGIC); // 0
        bytes.push((frame_len & 0xFF) as u8); // 1
        bytes.push((((frame_len >> 8) as u8) & LEN_HIGH_MASK) | VERSION_MARKER); // 2
        debug_assert_eq!(bytes.len(), CRC8_SPAN);
        let header_crc = crc8(&bytes[..CRC8_SPAN], spec.crc8_seed); // over [0..3)
        bytes.push(header_crc); // 3
        bytes.push(self.flags); // 4
        bytes.push(self.source); // 5
        bytes.push(self.destination); // 6
        bytes.push(self.header_a); // 7
        bytes.push(self.header_b); // 8
        bytes.push(self.cmd_set.value()); // 9
        bytes.push(self.cmd_id.value()); // 10
        bytes.extend_from_slice(&self.payload); // 11..

        debug_assert_eq!(bytes.len(), frame_len - TRAILER_LEN);
        let body_crc = crc16(&bytes, spec.crc16_seed); // over [0..len-2)
        bytes.push((body_crc & 0xFF) as u8); // low
        bytes.push((body_crc >> 8) as u8); // high, stored last
        Ok(bytes)
    }

    /// Decode exactly one frame. Trailing bytes are an error, so a caller can
    /// never mistake a concatenation for one frame.
    pub fn decode(bytes: &[u8], spec: &FrameSpec) -> Result<Self> {
        if bytes.len() < MIN_FRAME_LEN {
            return Err(Error::FrameTooShort {
                len: bytes.len(),
                min: MIN_FRAME_LEN,
            });
        }
        if bytes[offsets::MAGIC] != DUML_MAGIC {
            return Err(Error::BadMagic {
                got: bytes[offsets::MAGIC],
            });
        }
        if bytes[offsets::LEN_HIGH_VER] & VERSION_MARKER == 0 {
            return Err(Error::UnsupportedVersion {
                version: bytes[offsets::LEN_HIGH_VER],
            });
        }

        let frame_len = usize::from(bytes[offsets::LEN_LOW])
            | (usize::from(bytes[offsets::LEN_HIGH_VER] & LEN_HIGH_MASK) << 8);
        if frame_len < MIN_FRAME_LEN || frame_len > spec.max_frame_len {
            return Err(Error::InvalidLength { frame_len });
        }
        if bytes.len() < frame_len {
            return Err(Error::FrameTooShort {
                len: bytes.len(),
                min: frame_len,
            });
        }
        if bytes.len() > frame_len {
            return Err(Error::TrailingBytes {
                extra: bytes.len() - frame_len,
            });
        }

        let frame_crc8 = bytes[offsets::HEADER_CRC8];
        let computed_crc8 = crc8(&bytes[..CRC8_SPAN], spec.crc8_seed);
        if frame_crc8 != computed_crc8 {
            return Err(Error::Crc8Mismatch {
                expected: frame_crc8,
                actual: computed_crc8,
            });
        }

        let body_end = frame_len - TRAILER_LEN;
        let frame_crc16 = u16::from(bytes[body_end]) | (u16::from(bytes[body_end + 1]) << 8);
        let computed_crc16 = crc16(&bytes[..body_end], spec.crc16_seed);
        if frame_crc16 != computed_crc16 {
            return Err(Error::Crc16Mismatch {
                expected: frame_crc16,
                actual: computed_crc16,
            });
        }

        Ok(Self {
            flags: bytes[offsets::FLAGS],
            source: bytes[offsets::SOURCE],
            destination: bytes[offsets::DESTINATION],
            header_a: bytes[offsets::HEADER7],
            header_b: bytes[offsets::HEADER8],
            cmd_set: CommandSet(bytes[offsets::CMD_SET]),
            cmd_id: CommandId(bytes[offsets::CMD_ID]),
            payload: bytes[offsets::PAYLOAD..body_end].to_vec(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::{FrameSpec, DUML_V1_MAX_PAYLOAD};

    fn spec() -> FrameSpec {
        FrameSpec::VERIFIED_V1
    }

    #[test]
    fn round_trips_an_empty_payload() {
        let frame = Frame::request(0x00, CommandSet::new(0x00), CommandId::new(0x01), Vec::new());
        let bytes = frame.encode(&spec()).expect("payload fits V1");
        assert_eq!(bytes.len(), MIN_FRAME_LEN);
        assert_eq!(bytes[0], DUML_MAGIC);
        // frame_len low byte == 13, version marker set, length high bits clear.
        assert_eq!(bytes[1], MIN_FRAME_LEN as u8);
        assert_eq!(bytes[2], VERSION_MARKER);
        assert_eq!(Frame::decode(&bytes, &spec()).expect("frame is intact"), frame);
    }

    #[test]
    fn round_trips_the_largest_payload() {
        let payload = vec![0xa5u8; DUML_V1_MAX_PAYLOAD];
        let frame = Frame::response(0xAA, CommandSet::new(0x1f), CommandId::new(0x40), payload);
        let bytes = frame.encode(&spec()).expect("payload fits V1");
        assert_eq!(bytes.len(), MIN_FRAME_LEN + DUML_V1_MAX_PAYLOAD);
        assert_eq!(bytes.len(), spec().max_frame_len);
        let decoded = Frame::decode(&bytes, &spec()).expect("frame is intact");
        assert_eq!(decoded, frame);
        assert!(decoded.is_response());
    }

    #[test]
    fn opaque_header_bytes_round_trip_verbatim() {
        let frame = Frame::new(
            0x00,
            ADDR_APP,
            0x12,
            0x34,
            0x56,
            CommandSet::new(0x0a),
            CommandId::new(0x0b),
            vec![1, 2, 3],
        );
        let bytes = frame.encode(&spec()).expect("fits");
        assert_eq!(bytes[offsets::HEADER7], 0x34);
        assert_eq!(bytes[offsets::HEADER8], 0x56);
        assert_eq!(Frame::decode(&bytes, &spec()).expect("intact"), frame);
    }

    #[test]
    fn crc16_high_byte_is_stored_last() {
        let frame = Frame::request(0x00, CommandSet::new(0), CommandId::new(0), vec![0xaa, 0xbb]);
        let bytes = frame.encode(&spec()).expect("fits");
        let body_end = bytes.len() - TRAILER_LEN;
        let expected = crc16(&bytes[..body_end], spec().crc16_seed);
        assert_eq!(bytes[body_end], (expected & 0xFF) as u8);
        assert_eq!(bytes[body_end + 1], (expected >> 8) as u8);
    }

    #[test]
    fn a_flipped_payload_byte_fails_the_crc16() {
        let frame = Frame::request(0x00, CommandSet::new(0), CommandId::new(1), vec![9, 9, 9]);
        let mut bytes = frame.encode(&spec()).expect("fits");
        bytes[offsets::PAYLOAD] ^= 0xFF;
        assert!(matches!(
            Frame::decode(&bytes, &spec()),
            Err(Error::Crc16Mismatch { .. })
        ));
    }

    #[test]
    fn a_flipped_length_byte_fails_the_crc8() {
        let frame = Frame::request(0x00, CommandSet::new(0), CommandId::new(1), vec![1]);
        let mut bytes = frame.encode(&spec()).expect("fits");
        bytes[offsets::LEN_LOW] ^= 0x01;
        // Either the length no longer matches the slice, or the CRC-8 catches it.
        assert!(Frame::decode(&bytes, &spec()).is_err());
    }

    #[test]
    fn rejects_a_payload_over_the_v1_ceiling() {
        let frame = Frame::request(
            0x00,
            CommandSet::new(0),
            CommandId::new(0),
            vec![0u8; DUML_V1_MAX_PAYLOAD + 1],
        );
        assert_eq!(
            frame.encode(&spec()),
            Err(Error::PayloadTooLong {
                len: DUML_V1_MAX_PAYLOAD + 1,
                max: DUML_V1_MAX_PAYLOAD
            })
        );
    }

    #[test]
    fn rejects_trailing_bytes() {
        let frame = Frame::request(0x00, CommandSet::new(0), CommandId::new(0), vec![1]);
        let mut bytes = frame.encode(&spec()).expect("fits");
        bytes.push(0x00);
        assert!(matches!(
            Frame::decode(&bytes, &spec()),
            Err(Error::TrailingBytes { extra: 1 })
        ));
    }
}
