//! Typed failures for the USB, descriptor and bulk layers.
//!
//! Display strings are kept close to the vendor companion's own text where the
//! vendor string is literal evidence for the failure (offset cited per variant).
//! Nothing here retries and nothing here writes: a caller that receives an
//! error must treat the transfer as not-performed.

use std::fmt;

/// Result alias used throughout the crate.
pub type Result<T> = std::result::Result<T, Error>;

/// A USB-layer failure. Every variant is terminal for the current operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// A wire value, device capability or backend that this build does not
    /// implement. Used instead of `todo!()`/`unimplemented!()`.
    Unsupported {
        /// Exactly what is missing, in vendor-primitive terms.
        what: &'static str,
    },
    /// `USB enumeration failed` (0x00255db3).
    EnumerationFailed,
    /// `DJI physical USB parent was not found.` (0x00255dcb).
    TargetNotFound,
    /// A candidate device is not the DJI Goggles 3: its `idVendor`/`idProduct`
    /// pair is not `USB\VID_2CA3&PID_0020\` (literal at `0x0025210b`).
    ///
    /// Raised before any serial or descriptor test, so a wrong device is
    /// rejected without reading identity strings off it.
    WrongVendorProduct {
        /// `idVendor` the candidate reported.
        vendor: u16,
        /// `idProduct` the candidate reported.
        product: u16,
    },
    /// `multiple DUSS USB functions are ambiguous` (0x002554ab) /
    /// `Multiple physical DJI devices are ambiguous` (0x00255843).
    TargetAmbiguous {
        /// How many contract-matching functions were found.
        function_count: usize,
    },
    /// `DUSS function identity string could not be read.` (0x00255753).
    TargetIdentityMissing,
    /// `No DUSS function returned a valid matched ZV902 stock identity.` (0x00255b63).
    TargetIdentityMismatch,
    /// `approved DUSS USB function was not found` (0x002554db).
    FunctionNotFound,
    /// `DUSS function count exceeds supported bounds.` (0x0025578b).
    FunctionCountExceeded {
        /// Number of functions the device reported.
        count: usize,
    },
    /// `DUSS USB requires one bulk input and one bulk output` (0x00255473).
    EndpointPairInvalid {
        /// Interface whose endpoint set did not form a bulk pair.
        interface_number: u8,
    },
    /// `DUSS USB endpoint direction is ambiguous` (0x00255443).
    EndpointDirectionAmbiguous {
        /// Interface with the ambiguous endpoint set.
        interface_number: u8,
    },
    /// `DUSS function descriptor is incomplete.` (0x0025572b).
    DescriptorIncomplete,
    /// `unsupported managed USB interface` (0x0025667b).
    InterfaceNumberOutOfRange {
        /// Interface number that is outside the supported bound.
        interface_number: u8,
    },
    /// `USB configuration descriptors are unavailable or out of bounds.` (0x00255653).
    ConfigurationUnavailable,
    /// `bulk payload exceeds maximum` (0x0025526b).
    BulkPayloadTooLarge {
        /// Requested length.
        len: usize,
        /// Largest accepted length.
        max: usize,
    },
    /// `short bulk frame` (0x0025528b).
    BulkResponseTooShort {
        /// Bytes the backend read.
        len: usize,
        /// Smallest accepted frame.
        min: usize,
    },
    /// `bulk frame length mismatch` (0x002552bb).
    BulkResponseTooLong {
        /// Bytes the backend claimed to read.
        len: usize,
        /// Size of the caller's buffer.
        max: usize,
    },
    /// `device returned bulk status ` (0x0025665b) with a non-zero status.
    BulkStatusRejected {
        /// The status byte the device returned.
        status: u8,
    },
    /// An empty bulk request; the transport never sends a zero-length frame.
    EmptyRequest,
    /// The bulk exchange did not complete inside its timeout.
    Timeout {
        /// Timeout that elapsed, in milliseconds.
        timeout_ms: u32,
    },
    /// `invalid bulk exchange timeout` (0x00252003).
    InvalidTimeout {
        /// Rejected timeout, in milliseconds.
        timeout_ms: u32,
    },
    /// `USB disconnected during the stock status read.` (0x00255f93).
    Disconnected,
    /// Bytes were left over after a complete frame was decoded.
    TrailingBytes {
        /// Number of unread bytes.
        extra: usize,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported { what } => write!(f, "unsupported: {what}"),
            Self::EnumerationFailed => write!(f, "USB enumeration failed"),
            Self::TargetNotFound => write!(f, "DJI physical USB parent was not found"),
            Self::WrongVendorProduct { vendor, product } => write!(
                f,
                "DJI physical USB parent mismatch (VID 0x{vendor:04x} PID 0x{product:04x})"
            ),
            Self::TargetAmbiguous { function_count } => write!(
                f,
                "multiple DUSS USB functions are ambiguous ({function_count} candidates)"
            ),
            Self::TargetIdentityMissing => write!(f, "DUSS function identity string could not be read"),
            Self::TargetIdentityMismatch => {
                write!(f, "no DUSS function returned a valid matched ZV902 stock identity")
            }
            Self::FunctionNotFound => write!(f, "approved DUSS USB function was not found"),
            Self::FunctionCountExceeded { count } => {
                write!(f, "DUSS function count exceeds supported bounds ({count})")
            }
            Self::EndpointPairInvalid { interface_number } => write!(
                f,
                "DUSS USB requires one bulk input and one bulk output (interface {interface_number})"
            ),
            Self::EndpointDirectionAmbiguous { interface_number } => write!(
                f,
                "DUSS USB endpoint direction is ambiguous (interface {interface_number})"
            ),
            Self::DescriptorIncomplete => write!(f, "DUSS function descriptor is incomplete"),
            Self::InterfaceNumberOutOfRange { interface_number } => {
                write!(f, "unsupported managed USB interface {interface_number}")
            }
            Self::ConfigurationUnavailable => {
                write!(f, "USB configuration descriptors are unavailable or out of bounds")
            }
            Self::BulkPayloadTooLarge { len, max } => {
                write!(f, "bulk payload exceeds maximum ({len} > {max})")
            }
            Self::BulkResponseTooShort { len, min } => {
                write!(f, "short bulk frame ({len} < {min})")
            }
            Self::BulkResponseTooLong { len, max } => {
                write!(f, "bulk frame length mismatch ({len} > {max})")
            }
            Self::BulkStatusRejected { status } => {
                write!(f, "device returned bulk status 0x{status:02x}")
            }
            Self::EmptyRequest => write!(f, "bulk request is empty"),
            Self::Timeout { timeout_ms } => {
                write!(f, "g3 bulk response timed out after {timeout_ms} ms")
            }
            Self::InvalidTimeout { timeout_ms } => {
                write!(f, "invalid bulk exchange timeout {timeout_ms} ms")
            }
            Self::Disconnected => write!(f, "USB disconnected during the transfer"),
            Self::TrailingBytes { extra } => {
                write!(f, "{extra} trailing bytes after a complete frame")
            }
        }
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_displays_what() {
        let text = Error::Unsupported {
            what: "libusb0 backend",
        }
        .to_string();
        assert_eq!(text, "unsupported: libusb0 backend");
    }

    #[test]
    fn vendor_text_is_preserved_verbatim() {
        assert_eq!(
            Error::TargetNotFound.to_string(),
            "DJI physical USB parent was not found"
        );
        assert_eq!(
            Error::FunctionNotFound.to_string(),
            "approved DUSS USB function was not found"
        );
    }
}
