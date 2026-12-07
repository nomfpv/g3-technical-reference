//! DUML V1 frame encode/decode.
//!
//! Layout (all multi-byte integers little-endian):
//!
//! ```text
//!  0        0x55
//!  1        (body_len << 2) | version        body_len = frame_len - 4
//!  2        cmd_type
//!  3        enc
//!  4..6     sequence
//!  6        cmd_set
//!  7        cmd_id
//!  8..      payload
//!  8+p      crc8   over bytes 0..8
//!  9+p..    crc16  over cmd_set..payload (bytes 6..8+p)
//! ```
//!
//! `body_len` counts `cmd_type` through `crc8`, which is what makes
//! `frame_len = body_len + 4`. Every read is bounded by the caller's slice and
//! by [`FrameSpec::max_body`]; a frame that declares more than it carries is an
//! error, never a short read.

use std::fmt;

use crate::crc::{crc16, crc8};
use crate::error::{Error, Result};
use crate::spec::{
    FrameSpec, CMD_TYPE_RESPONSE_BIT, DUML_LENGTH_SHIFT, DUML_MAGIC, DUML_V1_MIN_BODY,
    DUML_VERSION_MASK, DUML_VERSION_V1, ENC_ENCRYPTED_BIT,
};

/// Bytes before any payload: magic, `ver_len`, `cmd_type`, `enc`, `seq`,
/// `cmd_set`, `cmd_id`.
pub const HEADER_LEN: usize = 8;

/// Bytes after the payload: CRC-8 then CRC-16.
pub const TRAILER_LEN: usize = 3;

/// Smallest complete frame.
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    cmd_type: u8,
    enc: u8,
    sequence: u16,
    cmd_set: CommandSet,
    cmd_id: CommandId,
    payload: Vec<u8>,
}

impl Frame {
    /// Build a frame. The payload is bounded by `spec` at encode time.
    pub fn new(
        cmd_type: u8,
        enc: u8,
        sequence: u16,
        cmd_set: CommandSet,
        cmd_id: CommandId,
        payload: Vec<u8>,
    ) -> Self {
        Self {
            cmd_type,
            enc,
            sequence,
            cmd_set,
            cmd_id,
            payload,
        }
    }

    /// Build a plain V1 request frame (no encryption, response bit clear).
    pub fn request(
        sequence: u16,
        cmd_set: CommandSet,
        cmd_id: CommandId,
        payload: Vec<u8>,
    ) -> Self {
        Self::new(0, 0, sequence, cmd_set, cmd_id, payload)
    }

    /// Build a plain V1 response frame (response bit set, no encryption).
    pub fn response(
        sequence: u16,
        cmd_set: CommandSet,
        cmd_id: CommandId,
        payload: Vec<u8>,
    ) -> Self {
        Self::new(CMD_TYPE_RESPONSE_BIT, 0, sequence, cmd_set, cmd_id, payload)
    }

    /// Raw `cmd_type` byte.
    pub const fn cmd_type(&self) -> u8 {
        self.cmd_type
    }

    /// Raw `enc` byte.
    pub const fn enc(&self) -> u8 {
        self.enc
    }

    /// Whether the response bit is set.
    pub const fn is_response(&self) -> bool {
        self.cmd_type & CMD_TYPE_RESPONSE_BIT != 0
    }

    /// Whether the encryption bit is set.
    pub const fn is_encrypted(&self) -> bool {
        self.enc & ENC_ENCRYPTED_BIT != 0
    }

    /// Sequence number used to correlate a response with its request.
    pub const fn sequence(&self) -> u16 {
        self.sequence
    }

    /// Command set.
    pub const fn cmd_set(&self) -> CommandSet {
        self.cmd_set
    }

    /// Command id.
    pub const fn cmd_id(&self) -> CommandId {
        self.cmd_id
    }

    /// Payload bytes.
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
        let body_len = DUML_V1_MIN_BODY + self.payload.len();
        if body_len > spec.max_body {
            return Err(Error::PayloadTooLong {
                len: self.payload.len(),
                max: max_payload,
            });
        }

        let mut bytes = Vec::with_capacity(HEADER_LEN + self.payload.len() + TRAILER_LEN);
        bytes.push(DUML_MAGIC);
        bytes.push(((body_len as u8) << DUML_LENGTH_SHIFT) | DUML_VERSION_V1);
        bytes.push(self.cmd_type);
        bytes.push(self.enc);
        bytes.extend_from_slice(&self.sequence.to_le_bytes());
        bytes.push(self.cmd_set.value());
        bytes.push(self.cmd_id.value());
        bytes.extend_from_slice(&self.payload);

        let header_crc = crc8(&bytes[..HEADER_LEN], spec.crc8_seed);
        bytes.push(header_crc);
        let body_crc = crc16(&bytes[6..HEADER_LEN + self.payload.len()], spec.crc16_seed);
        bytes.extend_from_slice(&body_crc.to_le_bytes());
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
        if bytes[0] != DUML_MAGIC {
            return Err(Error::BadMagic { got: bytes[0] });
        }

        let version = bytes[1] & DUML_VERSION_MASK;
        if version != DUML_VERSION_V1 {
            return Err(Error::UnsupportedVersion { version });
        }
        let body_len = usize::from(bytes[1] >> DUML_LENGTH_SHIFT);
        if body_len < DUML_V1_MIN_BODY || body_len > spec.max_body {
            return Err(Error::InvalidLength { body_len });
        }

        let frame_len = body_len + 4;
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

        let payload_len = body_len - DUML_V1_MIN_BODY;
        let payload_end = HEADER_LEN + payload_len;

        let frame_crc8 = bytes[payload_end];
        let computed_crc8 = crc8(&bytes[..HEADER_LEN], spec.crc8_seed);
        if frame_crc8 != computed_crc8 {
            return Err(Error::Crc8Mismatch {
                expected: frame_crc8,
                actual: computed_crc8,
            });
        }

        let frame_crc16 = u16::from_le_bytes([bytes[payload_end + 1], bytes[payload_end + 2]]);
        let computed_crc16 = crc16(&bytes[6..payload_end], spec.crc16_seed);
        if frame_crc16 != computed_crc16 {
            return Err(Error::Crc16Mismatch {
                expected: frame_crc16,
                actual: computed_crc16,
            });
        }

        let enc = bytes[3];
        if enc & ENC_ENCRYPTED_BIT != 0 {
            return Err(Error::EncryptedPayloadUnsupported);
        }

        Ok(Self {
            cmd_type: bytes[2],
            enc,
            sequence: u16::from_le_bytes([bytes[4], bytes[5]]),
            cmd_set: CommandSet(bytes[6]),
            cmd_id: CommandId(bytes[7]),
            payload: bytes[HEADER_LEN..payload_end].to_vec(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::{FrameSpec, DUML_V1_MAX_PAYLOAD};

    fn spec() -> FrameSpec {
        FrameSpec::PUBLIC_V1
    }

    #[test]
    fn round_trips_an_empty_payload() {
        let frame = Frame::request(
            0x1234,
            CommandSet::new(0x00),
            CommandId::new(0x01),
            Vec::new(),
        );
        let bytes = frame.encode(&spec()).expect("payload fits V1");
        assert_eq!(bytes.len(), MIN_FRAME_LEN);
        assert_eq!(bytes[0], DUML_MAGIC);
        assert_eq!(bytes[1] >> 2, DUML_V1_MIN_BODY as u8);
        assert_eq!(
            Frame::decode(&bytes, &spec()).expect("frame is intact"),
            frame
        );
    }

    #[test]
    fn round_trips_the_largest_payload() {
        let payload = vec![0xa5u8; DUML_V1_MAX_PAYLOAD];
        let frame = Frame::response(7, CommandSet::new(0x1f), CommandId::new(0x40), payload);
        let bytes = frame.encode(&spec()).expect("payload fits V1");
        assert_eq!(bytes.len(), MIN_FRAME_LEN + DUML_V1_MAX_PAYLOAD);
        let decoded = Frame::decode(&bytes, &spec()).expect("frame is intact");
        assert_eq!(decoded, frame);
        assert!(decoded.is_response());
        assert!(!decoded.is_encrypted());
    }

    #[test]
    fn rejects_a_payload_over_the_v1_ceiling() {
        let frame = Frame::request(
            0,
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
    fn rejects_truncated_frames() {
        let frame = Frame::request(1, CommandSet::new(0), CommandId::new(0), vec![1, 2, 3]);
        let bytes = frame.encode(&spec()).expect("payload fits V1");
        assert_eq!(
            Frame::decode(&bytes[..MIN_FRAME_LEN - 1], &spec()),
            Err(Error::FrameTooShort {
                len: MIN_FRAME_LEN - 1,
                min: MIN_FRAME_LEN
            })
        );
        assert_eq!(
            Frame::decode(&bytes[..bytes.len() - 1], &spec()),
            Err(Error::FrameTooShort {
                len: bytes.len() - 1,
                min: bytes.len()
            })
        );
    }

    #[test]
    fn rejects_trailing_bytes() {
        let frame = Frame::request(1, CommandSet::new(0), CommandId::new(0), Vec::new());
        let mut bytes = frame.encode(&spec()).expect("payload fits V1");
        bytes.push(0x00);
        assert_eq!(
            Frame::decode(&bytes, &spec()),
            Err(Error::TrailingBytes { extra: 1 })
        );
    }

    #[test]
    fn rejects_a_corrupted_header_crc() {
        let frame = Frame::request(1, CommandSet::new(0), CommandId::new(0), Vec::new());
        let mut bytes = frame.encode(&spec()).expect("payload fits V1");
        bytes[2] ^= 0x01;
        match Frame::decode(&bytes, &spec()) {
            Err(Error::Crc8Mismatch { .. }) | Err(Error::Crc16Mismatch { .. }) => {}
            other => panic!("expected a CRC failure, got {other:?}"),
        }
    }

    #[test]
    fn rejects_a_corrupted_body_crc() {
        let frame = Frame::response(1, CommandSet::new(2), CommandId::new(3), vec![9, 9]);
        let mut bytes = frame.encode(&spec()).expect("payload fits V1");
        let last = bytes.len() - 1;
        bytes[last] ^= 0xff;
        assert!(matches!(
            Frame::decode(&bytes, &spec()),
            Err(Error::Crc16Mismatch { .. })
        ));
    }

    #[test]
    fn rejects_a_bad_magic() {
        let frame = Frame::request(1, CommandSet::new(0), CommandId::new(0), Vec::new());
        let mut bytes = frame.encode(&spec()).expect("payload fits V1");
        bytes[0] = 0x56;
        assert_eq!(
            Frame::decode(&bytes, &spec()),
            Err(Error::BadMagic { got: 0x56 })
        );
    }

    #[test]
    fn rejects_an_unsupported_version() {
        let frame = Frame::request(1, CommandSet::new(0), CommandId::new(0), Vec::new());
        let mut bytes = frame.encode(&spec()).expect("payload fits V1");
        bytes[1] |= 0x01;
        assert_eq!(
            Frame::decode(&bytes, &spec()),
            Err(Error::UnsupportedVersion { version: 1 })
        );
    }

    #[test]
    fn rejects_an_encrypted_payload() {
        let mut frame = Frame::request(1, CommandSet::new(0), CommandId::new(0), Vec::new());
        frame.enc = ENC_ENCRYPTED_BIT;
        let bytes = frame.encode(&spec()).expect("payload fits V1");
        assert_eq!(
            Frame::decode(&bytes, &spec()),
            Err(Error::EncryptedPayloadUnsupported)
        );
    }
}
