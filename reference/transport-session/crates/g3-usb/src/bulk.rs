//! Bounded bulk-frame checks.
//!
//! The vendor's managed bulk channel is length-checked before use:
//! `bulk payload exceeds maximum` (`0x0025526b`), `short bulk frame`
//! (`0x0025528b`), `bulk frame length mismatch` (`0x002552bb`), and a status
//! byte it reports as `device returned bulk status ` (`0x0025665b`).

use crate::error::{Error, Result};
use crate::target::MAX_BULK_FRAME;

/// Status byte the device returns for an accepted exchange.
///
/// // FILL: capture one `bulk.exchange` on a rooted Goggles 3 and record which
/// // byte carries the status and which non-zero values exist. Only the
/// // accepted value is modelled; every other value fails closed.
pub const BULK_STATUS_OK: u8 = 0x00;

/// Decoded bulk status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkStatus {
    /// The device accepted the exchange.
    Ok,
}

impl BulkStatus {
    /// Interpret the device's status byte.
    pub fn from_byte(status: u8) -> Result<Self> {
        if status == BULK_STATUS_OK {
            Ok(Self::Ok)
        } else {
            Err(Error::BulkStatusRejected { status })
        }
    }

    /// Wire value of this status.
    pub const fn to_byte(self) -> u8 {
        BULK_STATUS_OK
    }
}

/// Reject a request the device must not be asked to accept.
pub fn check_request(len: usize) -> Result<()> {
    if len == 0 {
        return Err(Error::EmptyRequest);
    }
    if len > MAX_BULK_FRAME {
        return Err(Error::BulkPayloadTooLarge {
            len,
            max: MAX_BULK_FRAME,
        });
    }
    Ok(())
}

/// Validate a completed read against the caller's buffer.
///
/// `read` is what the backend reported; it may not exceed the buffer, and the
/// shortest usable frame is the one status byte.
pub fn check_response(read: usize, buffer_len: usize) -> Result<usize> {
    if read > buffer_len {
        return Err(Error::BulkResponseTooLong {
            len: read,
            max: buffer_len,
        });
    }
    if read == 0 {
        return Err(Error::BulkResponseTooShort { len: 0, min: 1 });
    }
    Ok(read)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_empty_and_oversized_requests() {
        assert_eq!(check_request(0), Err(Error::EmptyRequest));
        assert_eq!(
            check_request(MAX_BULK_FRAME + 1),
            Err(Error::BulkPayloadTooLarge {
                len: MAX_BULK_FRAME + 1,
                max: MAX_BULK_FRAME
            })
        );
        assert!(check_request(MAX_BULK_FRAME).is_ok());
    }

    #[test]
    fn rejects_short_and_overflowing_reads() {
        assert_eq!(
            check_response(0, 64),
            Err(Error::BulkResponseTooShort { len: 0, min: 1 })
        );
        assert_eq!(
            check_response(65, 64),
            Err(Error::BulkResponseTooLong { len: 65, max: 64 })
        );
        assert_eq!(check_response(12, 64), Ok(12));
    }

    #[test]
    fn only_the_accepted_status_decodes() {
        assert_eq!(BulkStatus::from_byte(0x00), Ok(BulkStatus::Ok));
        assert_eq!(
            BulkStatus::from_byte(0x07),
            Err(Error::BulkStatusRejected { status: 0x07 })
        );
    }
}
