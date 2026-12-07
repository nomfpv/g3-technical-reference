//! Read-only parsing of complete PLB1 and DUML frames from captured bytes.

use std::fmt;

use crate::crc::{crc16, crc8};
use crate::error::{Error, Result};
use crate::spec::{
    offsets, pb1, ADDR_APP, ADDR_DEVICE, DJI_CRC16_SEED, DJI_CRC8_SEED, DUML_MAGIC,
    VERIFIED_MAX_FRAME_LEN, VERIFIED_REQUEST_FLAGS, VERIFIED_RESPONSE_FLAGS,
};

const DUML_VERSION_OFFSET: usize = 2;
const DUML_VERSION_MARKER: u8 = 0x04;
const DUML_HEADER_CRC_OFFSET: usize = 3;
const DUML_PAYLOAD_OFFSET: usize = 11;
const DUML_TRAILER_LEN: usize = 2;
const DUML_MIN_LEN: usize = DUML_PAYLOAD_OFFSET + DUML_TRAILER_LEN;

/// A malformed PLB1 frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plb1Error {
    ShortFrame,
    UnsupportedFrame,
    PayloadTooLong,
    LengthMismatch,
}

impl fmt::Display for Plb1Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ShortFrame => "short bulk frame",
            Self::UnsupportedFrame => "unsupported bulk frame",
            Self::PayloadTooLong => "bulk payload exceeds maximum",
            Self::LengthMismatch => "bulk frame length mismatch",
        })
    }
}

impl std::error::Error for Plb1Error {}

/// Fields from one complete PLB1 frame. Field names follow the proven layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plb1Frame<'a> {
    pub frame_type: u8,
    pub field_a: u16,
    pub field_b: u32,
    pub field_c: u32,
    pub field_d: u32,
    pub field_e: u16,
    pub payload: &'a [u8],
}

impl<'a> Plb1Frame<'a> {
    /// Parse one frame with an exact payload length and a 768-byte payload ceiling.
    pub fn parse(bytes: &'a [u8]) -> std::result::Result<Self, Plb1Error> {
        if bytes.len() < pb1::HEADER_LEN {
            return Err(Plb1Error::ShortFrame);
        }
        let (header, payload) = bytes.split_at(pb1::HEADER_LEN);
        if header[..4] != pb1::MAGIC.to_le_bytes() || header[4] != pb1::VERSION {
            return Err(Plb1Error::UnsupportedFrame);
        }
        let payload_len = usize::from(u16::from_le_bytes([
            header[pb1::LEN_OFFSET],
            header[pb1::LEN_OFFSET + 1],
        ]));
        if payload_len > pb1::MAX_PAYLOAD {
            return Err(Plb1Error::PayloadTooLong);
        }
        if payload.len() != payload_len {
            return Err(Plb1Error::LengthMismatch);
        }
        Ok(Self {
            frame_type: header[5],
            field_a: u16::from_le_bytes([header[6], header[7]]),
            field_b: u32::from_le_bytes([header[8], header[9], header[10], header[11]]),
            field_c: u32::from_le_bytes([header[12], header[13], header[14], header[15]]),
            field_d: u32::from_le_bytes([header[16], header[17], header[18], header[19]]),
            field_e: u16::from_le_bytes([header[22], header[23]]),
            payload,
        })
    }
}

/// Header fields for one outbound PLB1 frame.
///
/// The mirror of [`Plb1Frame`]: every field here lands in the byte range the
/// parser reads it from, so `Plb1Build::encode(..).parse()` round-trips exactly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plb1Build {
    /// Byte 5 of the header.
    pub role: u8,
    /// Bytes 6..8, little endian.
    pub field_a: u16,
    /// Bytes 8..12, little endian.
    pub field_b: u32,
    /// Bytes 12..16, little endian.
    pub field_c: u32,
    /// Bytes 16..20, little endian.
    pub field_d: u32,
    /// Bytes 22..24, little endian.
    pub field_e: u16,
}

impl Plb1Build {
    /// Encode one frame whose total length is exactly `payload.len() + 24`.
    ///
    /// Returns [`Plb1Error::PayloadTooLong`] above [`pb1::MAX_PAYLOAD`]. The
    /// length is never truncated and the payload is never clamped: an oversized
    /// payload produces no bytes at all, because a frame carrying a length it
    /// does not honour is worse than no frame.
    pub fn encode(&self, payload: &[u8]) -> std::result::Result<Vec<u8>, Plb1Error> {
        if payload.len() > pb1::MAX_PAYLOAD {
            return Err(Plb1Error::PayloadTooLong);
        }
        // MAX_PAYLOAD is 0x300, so the length fits the u16 field without a check
        // the compiler cannot see through.
        let payload_len = payload.len() as u16;
        let mut bytes = Vec::with_capacity(pb1::HEADER_LEN + payload.len());
        bytes.extend_from_slice(&pb1::MAGIC.to_le_bytes());
        bytes.push(pb1::VERSION);
        bytes.push(self.role);
        bytes.extend_from_slice(&self.field_a.to_le_bytes());
        bytes.extend_from_slice(&self.field_b.to_le_bytes());
        bytes.extend_from_slice(&self.field_c.to_le_bytes());
        bytes.extend_from_slice(&self.field_d.to_le_bytes());
        bytes.extend_from_slice(&payload_len.to_le_bytes());
        bytes.extend_from_slice(&self.field_e.to_le_bytes());
        debug_assert_eq!(bytes.len(), pb1::HEADER_LEN);
        bytes.extend_from_slice(payload);
        Ok(bytes)
    }
}

/// Fields from one captured DUML frame in the 255-byte profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DumlFrame<'a> {
    pub flags: u8,
    pub source: u8,
    pub destination: u8,
    /// Two independent header bytes in the proven builder.
    pub header_bytes: [u8; 2],
    pub command_set: u8,
    pub command_id: u8,
    /// Payload in wire order.
    pub payload: &'a [u8],
}

impl<'a> DumlFrame<'a> {
    /// Parse one frame, checking the two CRCs over the original captured bytes.
    pub fn parse(bytes: &'a [u8]) -> Result<Self> {
        if bytes.len() < DUML_MIN_LEN {
            return Err(Error::FrameTooShort {
                len: bytes.len(),
                min: DUML_MIN_LEN,
            });
        }
        if bytes.len() > VERIFIED_MAX_FRAME_LEN {
            return Err(Error::FrameTooLong {
                len: bytes.len(),
                max: VERIFIED_MAX_FRAME_LEN,
            });
        }
        if bytes[offsets::MAGIC] != DUML_MAGIC {
            return Err(Error::BadMagic {
                got: bytes[offsets::MAGIC],
            });
        }
        let declared_len = usize::from(bytes[offsets::LENGTH]);
        if declared_len < DUML_MIN_LEN {
            return Err(Error::FrameTooShort {
                len: declared_len,
                min: DUML_MIN_LEN,
            });
        }
        if bytes.len() < declared_len {
            return Err(Error::FrameTooShort {
                len: bytes.len(),
                min: declared_len,
            });
        }
        if bytes.len() > declared_len {
            return Err(Error::TrailingBytes {
                extra: bytes.len() - declared_len,
            });
        }
        let version = bytes[DUML_VERSION_OFFSET];
        if version != DUML_VERSION_MARKER {
            return Err(Error::UnsupportedVersion { version });
        }
        let flags = bytes[offsets::FLAGS];
        let source = bytes[offsets::SOURCE];
        let destination = bytes[offsets::DESTINATION];
        if !matches!(
            (flags, source, destination),
            (VERIFIED_REQUEST_FLAGS, ADDR_APP, ADDR_APP)
                | (VERIFIED_RESPONSE_FLAGS, ADDR_DEVICE, ADDR_APP)
        ) {
            return Err(Error::InvalidRole {
                flags,
                source,
                destination,
            });
        }
        let expected = bytes[DUML_HEADER_CRC_OFFSET];
        let actual = crc8(&bytes[..DUML_HEADER_CRC_OFFSET], DJI_CRC8_SEED);
        if actual != expected {
            return Err(Error::Crc8Mismatch { expected, actual });
        }
        let payload_end = bytes.len() - DUML_TRAILER_LEN;
        let expected = u16::from_le_bytes([bytes[payload_end], bytes[payload_end + 1]]);
        let actual = crc16(&bytes[..payload_end], DJI_CRC16_SEED);
        if actual != expected {
            return Err(Error::Crc16Mismatch { expected, actual });
        }

        Ok(Self {
            flags,
            source,
            destination,
            header_bytes: [bytes[7], bytes[8]],
            command_set: bytes[9],
            command_id: bytes[10],
            payload: &bytes[DUML_PAYLOAD_OFFSET..payload_end],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLB1_FIXTURE: &[u8] =
        b"PLB1\x01\x05\x34\x12\x04\x03\x02\x01\x08\x07\x06\x05\x0c\x0b\x0a\x09\x03\x00\x78\x56abc";
    const DUML_REQUEST: [u8; 16] = [
        0x55, 0x10, 0x04, 0x56, 0x00, 0xaa, 0xaa, 0x19, 0x34, 0x00, 0x00, 0x11, 0x22, 0x33, 0x78,
        0x32,
    ];
    const DUML_RESPONSE: [u8; 16] = [
        0x55, 0x10, 0x04, 0x56, 0x80, 0x00, 0xaa, 0x19, 0x34, 0x00, 0x00, 0x11, 0x22, 0x33, 0x50,
        0x47,
    ];

    #[test]
    fn parses_plb1_fields_and_payload() {
        assert_eq!(
            Plb1Frame::parse(PLB1_FIXTURE),
            Ok(Plb1Frame {
                frame_type: 5,
                field_a: 0x1234,
                field_b: 0x0102_0304,
                field_c: 0x0506_0708,
                field_d: 0x090a_0b0c,
                field_e: 0x5678,
                payload: b"abc",
            })
        );
    }

    #[test]
    fn plb1_builder_round_trips_through_the_parser() {
        let build = Plb1Build {
            role: 5,
            field_a: 0x1234,
            field_b: 0x0102_0304,
            field_c: 0x0506_0708,
            field_d: 0x090a_0b0c,
            field_e: 0x5678,
        };
        let bytes = build.encode(b"abc").expect("payload fits");
        assert_eq!(bytes.len(), pb1::HEADER_LEN + 3);
        assert_eq!(
            Plb1Frame::parse(&bytes),
            Ok(Plb1Frame {
                frame_type: 5,
                field_a: 0x1234,
                field_b: 0x0102_0304,
                field_c: 0x0506_0708,
                field_d: 0x090a_0b0c,
                field_e: 0x5678,
                payload: b"abc",
            })
        );
        assert_eq!(&bytes[..pb1::HEADER_LEN], &PLB1_FIXTURE[..pb1::HEADER_LEN]);
    }

    #[test]
    fn plb1_builder_accepts_the_full_payload_and_refuses_one_more() {
        let build = Plb1Build {
            role: 1,
            field_a: 0,
            field_b: 0,
            field_c: 0,
            field_d: 0,
            field_e: 0,
        };
        let payload = vec![0xa5u8; pb1::MAX_PAYLOAD];
        let bytes = build.encode(&payload).expect("payload is at the ceiling");
        assert_eq!(bytes.len(), pb1::HEADER_LEN + pb1::MAX_PAYLOAD);
        let parsed = Plb1Frame::parse(&bytes).expect("parses at the ceiling");
        assert_eq!(parsed.payload, payload.as_slice());

        let oversized = vec![0u8; pb1::MAX_PAYLOAD + 1];
        assert_eq!(
            build.encode(&oversized),
            Err(Plb1Error::PayloadTooLong)
        );
    }

    #[test]
    fn plb1_builder_emits_a_bare_header_for_an_empty_payload() {
        let bytes = Plb1Build {
            role: 0x7f,
            field_a: 1,
            field_b: 2,
            field_c: 3,
            field_d: 4,
            field_e: 5,
        }
        .encode(&[])
        .expect("empty payload is legal");
        assert_eq!(bytes.len(), pb1::HEADER_LEN);
        let parsed = Plb1Frame::parse(&bytes).expect("parses without a payload");
        assert_eq!(parsed.frame_type, 0x7f);
        assert_eq!(parsed.field_e, 5);
        assert_eq!(parsed.payload, b"");
    }

    #[test]
    fn rejects_plb1_truncation_and_trailing_bytes() {
        assert_eq!(
            Plb1Frame::parse(&PLB1_FIXTURE[..23]),
            Err(Plb1Error::ShortFrame)
        );
        assert_eq!(
            Plb1Frame::parse(&PLB1_FIXTURE[..26]),
            Err(Plb1Error::LengthMismatch)
        );
        let mut bytes = PLB1_FIXTURE.to_vec();
        bytes.push(0);
        assert_eq!(Plb1Frame::parse(&bytes), Err(Plb1Error::LengthMismatch));
    }

    #[test]
    fn rejects_plb1_bad_version_and_excess_payload() {
        let mut bytes = PLB1_FIXTURE.to_vec();
        bytes[4] = 2;
        assert_eq!(Plb1Frame::parse(&bytes), Err(Plb1Error::UnsupportedFrame));
        bytes[4] = 1;
        bytes.resize(pb1::HEADER_LEN + pb1::MAX_PAYLOAD, 0);
        bytes[pb1::LEN_OFFSET..pb1::LEN_OFFSET + 2].copy_from_slice(&0x300u16.to_le_bytes());
        assert_eq!(
            Plb1Frame::parse(&bytes).unwrap().payload.len(),
            pb1::MAX_PAYLOAD
        );
        bytes.push(0);
        bytes[pb1::LEN_OFFSET..pb1::LEN_OFFSET + 2].copy_from_slice(&0x301u16.to_le_bytes());
        assert_eq!(Plb1Frame::parse(&bytes), Err(Plb1Error::PayloadTooLong));
    }

    #[test]
    fn parses_duml_request_and_response() {
        let request = DumlFrame::parse(&DUML_REQUEST).expect("valid request fixture");
        assert_eq!(
            request,
            DumlFrame {
                flags: 0,
                source: 0xaa,
                destination: 0xaa,
                header_bytes: [0x19, 0x34],
                command_set: 0,
                command_id: 0,
                payload: &[0x11, 0x22, 0x33],
            }
        );
        assert_eq!(
            DumlFrame::parse(&DUML_RESPONSE),
            Ok(DumlFrame {
                flags: 0x80,
                source: 0,
                ..request
            })
        );
    }

    #[test]
    fn rejects_duml_truncation_and_a_frame_over_255_bytes() {
        assert!(matches!(
            DumlFrame::parse(&DUML_REQUEST[..15]),
            Err(Error::FrameTooShort { .. })
        ));
        assert_eq!(
            DumlFrame::parse(&[0; 256]),
            Err(Error::FrameTooLong { len: 256, max: 255 })
        );
    }

    #[test]
    fn rejects_duml_bad_role_and_checksums() {
        let mut bytes = DUML_REQUEST;
        bytes[6] = 0;
        assert!(matches!(
            DumlFrame::parse(&bytes),
            Err(Error::InvalidRole { .. })
        ));
        let mut bytes = DUML_REQUEST;
        bytes[3] ^= 1;
        assert!(matches!(
            DumlFrame::parse(&bytes),
            Err(Error::Crc8Mismatch { .. })
        ));
        let mut bytes = DUML_REQUEST;
        bytes[13] ^= 1;
        assert!(matches!(
            DumlFrame::parse(&bytes),
            Err(Error::Crc16Mismatch { .. })
        ));
    }
}
