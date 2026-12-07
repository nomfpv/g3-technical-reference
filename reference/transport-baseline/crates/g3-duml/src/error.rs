//! Typed DUML failures.

use std::fmt;

/// Result alias used throughout the crate.
pub type Result<T> = std::result::Result<T, Error>;

/// A frame-layer failure. Every variant is terminal: nothing is partially
/// decoded and nothing is re-encoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// A wire value this build does not model. Used instead of `todo!()`.
    Unsupported {
        /// Exactly what is missing.
        what: &'static str,
    },
    /// Fewer bytes than the shortest legal V1 frame.
    FrameTooShort {
        /// Bytes supplied.
        len: usize,
        /// Smallest legal frame.
        min: usize,
    },
    /// The frame exceeds the configured total-length ceiling.
    FrameTooLong { len: usize, max: usize },
    /// The flags and addresses do not describe an accepted frame role.
    InvalidRole {
        flags: u8,
        source: u8,
        destination: u8,
    },
    /// The frame does not start with `0x55`.
    BadMagic {
        /// First byte supplied.
        got: u8,
    },
    /// A DUML version other than V1.
    UnsupportedVersion {
        /// Version bits from `ver_len`.
        version: u8,
    },
    /// The `ver_len` body length cannot describe a header plus trailer.
    InvalidLength {
        /// Body length from `ver_len`.
        body_len: usize,
    },
    /// `DUML frame exceeds V1 length` (`0x00257f63`).
    PayloadTooLong {
        /// Requested payload length.
        len: usize,
        /// Largest payload a V1 frame can carry.
        max: usize,
    },
    /// CRC-8 over the header did not match the frame.
    Crc8Mismatch {
        /// CRC carried by the frame.
        expected: u8,
        /// CRC computed over the header.
        actual: u8,
    },
    /// CRC-16 over `cmd_set`..`payload` did not match the frame.
    Crc16Mismatch {
        /// CRC carried by the frame.
        expected: u16,
        /// CRC computed over the body.
        actual: u16,
    },
    /// The frame carried an encrypted payload.
    EncryptedPayloadUnsupported,
    /// Bytes remained after a complete frame.
    TrailingBytes {
        /// Unread bytes.
        extra: usize,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported { what } => write!(f, "unsupported: {what}"),
            Self::FrameTooShort { len, min } => {
                write!(f, "DUML frame is too short ({len} < {min} bytes)")
            }
            Self::FrameTooLong { len, max } => {
                write!(f, "DUML frame exceeds V1 length ({len} > {max} bytes)")
            }
            Self::InvalidRole { flags, source, destination } => write!(
                f,
                "invalid DUML role (flags 0x{flags:02x}, source 0x{source:02x}, destination 0x{destination:02x})"
            ),
            Self::BadMagic { got } => {
                write!(f, "DUML frame does not begin with 0x55 (got 0x{got:02x})")
            }
            Self::UnsupportedVersion { version } => {
                write!(f, "unsupported DUML version {version}")
            }
            Self::InvalidLength { body_len } => {
                write!(
                    f,
                    "DUML ver_len body length {body_len} cannot hold a header and trailer"
                )
            }
            Self::PayloadTooLong { len, max } => {
                write!(
                    f,
                    "DUML frame exceeds V1 length ({len} > {max} payload bytes)"
                )
            }
            Self::Crc8Mismatch { expected, actual } => write!(
                f,
                "DUML header CRC-8 mismatch (frame 0x{expected:02x}, computed 0x{actual:02x})"
            ),
            Self::Crc16Mismatch { expected, actual } => write!(
                f,
                "DUML body CRC-16 mismatch (frame 0x{expected:04x}, computed 0x{actual:04x})"
            ),
            Self::EncryptedPayloadUnsupported => {
                write!(f, "unsupported: DUML encrypted payload (no session key)")
            }
            Self::TrailingBytes { extra } => {
                write!(f, "{extra} trailing bytes after a complete DUML frame")
            }
        }
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v1_length_text_matches_the_vendor_string() {
        let text = Error::PayloadTooLong { len: 80, max: 56 }.to_string();
        assert!(text.starts_with("DUML frame exceeds V1 length"));
    }

    #[test]
    fn unsupported_carries_the_reason() {
        assert_eq!(
            Error::Unsupported { what: "field" }.to_string(),
            "unsupported: field"
        );
    }
}
