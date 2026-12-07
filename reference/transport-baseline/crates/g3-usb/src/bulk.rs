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

    // ---- BulkStatus: the one modelled value, and every byte that is not it ----

    #[test]
    fn accepted_status_byte_round_trips() {
        assert_eq!(BULK_STATUS_OK, 0x00);
        let status = BulkStatus::from_byte(BULK_STATUS_OK).expect("0x00 is the accepted value");
        assert_eq!(status, BulkStatus::Ok);
        assert_eq!(status.to_byte(), BULK_STATUS_OK);
        assert_eq!(BulkStatus::Ok.to_byte(), 0x00);
    }

    #[test]
    fn every_non_accepted_status_byte_fails_closed() {
        // The device's other status values are unrecorded (see the FILL on
        // `BULK_STATUS_OK`), so the rule is total: anything but 0x00 rejects.
        for status in 1u8..=u8::MAX {
            assert_eq!(
                BulkStatus::from_byte(status),
                Err(Error::BulkStatusRejected { status }),
                "status 0x{status:02x} must be rejected"
            );
        }
    }

    #[test]
    fn rejected_status_carries_the_byte_the_device_returned() {
        assert_eq!(
            BulkStatus::from_byte(0xff),
            Err(Error::BulkStatusRejected { status: 0xff })
        );
        assert_eq!(
            Error::BulkStatusRejected { status: 0xff }.to_string(),
            "device returned bulk status 0xff"
        );
    }

    // ---- check_request: length arithmetic at the boundaries ----

    #[test]
    fn request_length_zero_is_empty_not_short() {
        // Zero is its own variant: an empty request is refused before the
        // maximum is ever consulted.
        assert_eq!(check_request(0), Err(Error::EmptyRequest));
        assert_eq!(
            Error::EmptyRequest.to_string(),
            "bulk request is empty"
        );
    }

    #[test]
    fn request_length_one_is_the_shortest_accepted_frame() {
        assert_eq!(check_request(1), Ok(()));
    }

    #[test]
    fn request_length_at_the_maximum_is_accepted() {
        assert_eq!(MAX_BULK_FRAME, 16 * 1024);
        assert_eq!(check_request(MAX_BULK_FRAME), Ok(()));
        assert_eq!(check_request(MAX_BULK_FRAME - 1), Ok(()));
    }

    #[test]
    fn request_one_past_the_maximum_reports_both_lengths() {
        assert_eq!(
            check_request(MAX_BULK_FRAME + 1),
            Err(Error::BulkPayloadTooLarge {
                len: MAX_BULK_FRAME + 1,
                max: MAX_BULK_FRAME,
            })
        );
        assert_eq!(
            Error::BulkPayloadTooLarge {
                len: MAX_BULK_FRAME + 1,
                max: MAX_BULK_FRAME,
            }
            .to_string(),
            "bulk payload exceeds maximum (16385 > 16384)"
        );
    }

    #[test]
    fn request_at_usize_max_does_not_overflow_the_check() {
        // `len > MAX_BULK_FRAME` is a comparison, not an addition, so the top
        // of the range is reported, not wrapped into the accepted window.
        assert_eq!(
            check_request(usize::MAX),
            Err(Error::BulkPayloadTooLarge {
                len: usize::MAX,
                max: MAX_BULK_FRAME,
            })
        );
    }

    // ---- check_response: read length against the caller's buffer ----

    #[test]
    fn response_length_zero_against_a_zero_buffer_is_too_short() {
        // The buffer-bound test runs first and `0 > 0` is false, so an empty
        // read into an empty buffer reaches the minimum test.
        assert_eq!(
            check_response(0, 0),
            Err(Error::BulkResponseTooShort { len: 0, min: 1 })
        );
    }

    #[test]
    fn response_length_one_is_the_shortest_accepted_frame() {
        assert_eq!(check_response(1, 1), Ok(1));
        assert_eq!(check_response(1, MAX_BULK_FRAME), Ok(1));
    }

    #[test]
    fn response_length_equal_to_the_buffer_is_accepted() {
        assert_eq!(check_response(64, 64), Ok(64));
        assert_eq!(check_response(MAX_BULK_FRAME, MAX_BULK_FRAME), Ok(MAX_BULK_FRAME));
    }

    #[test]
    fn response_one_past_the_buffer_is_too_long() {
        assert_eq!(
            check_response(65, 64),
            Err(Error::BulkResponseTooLong { len: 65, max: 64 })
        );
        assert_eq!(
            check_response(1, 0),
            Err(Error::BulkResponseTooLong { len: 1, max: 0 })
        );
        assert_eq!(
            Error::BulkResponseTooLong { len: 65, max: 64 }.to_string(),
            "bulk frame length mismatch (65 > 64)"
        );
    }

    #[test]
    fn response_over_the_buffer_and_zero_are_reported_in_the_documented_order() {
        // A read longer than the buffer is `TooLong` even when the buffer is
        // empty; `TooShort` is reserved for a zero read that fits.
        assert_eq!(
            check_response(usize::MAX, 0),
            Err(Error::BulkResponseTooLong {
                len: usize::MAX,
                max: 0
            })
        );
        assert_eq!(
            Error::BulkResponseTooShort { len: 0, min: 1 }.to_string(),
            "short bulk frame (0 < 1)"
        );
    }

    // ---- the tail beyond the reported count ----

    #[test]
    fn a_short_read_leaves_the_tail_to_be_zeroed_and_the_head_intact() {
        // This is the invariant `BulkChannel::exchange` relies on: it fills
        // `response[written..]` with zero and never touches the head. The
        // arithmetic is checked here against the same `check_response` the
        // channel uses, so the split index is the reported count.
        const SENTINEL: u8 = 0xff;
        let reported = [0x00, 0xaa, 0xbb, 0xcc];
        let mut buffer = [SENTINEL; 16];

        let written = check_response(reported.len(), buffer.len()).expect("fits the buffer");
        buffer[..written].copy_from_slice(&reported);
        buffer[written..].fill(0);

        assert_eq!(written, 4);
        assert_eq!(&buffer[..4], &reported, "head is the device's bytes");
        assert!(
            buffer[4..].iter().all(|&b| b == 0),
            "tail beyond the reported count must be zeroed, got {:?}",
            &buffer[4..]
        );
    }

    #[test]
    fn a_full_read_leaves_no_tail_to_zero() {
        const SENTINEL: u8 = 0xff;
        let reported = [0x00, 0x01, 0x02, 0x03];
        let mut buffer = [SENTINEL; 4];

        let written = check_response(reported.len(), buffer.len()).expect("fits the buffer");
        buffer[..written].copy_from_slice(&reported);
        buffer[written..].fill(0);

        assert_eq!(written, buffer.len());
        assert_eq!(buffer, reported, "a full read keeps every byte");
    }

    #[test]
    fn a_zero_read_leaves_the_whole_buffer_zeroed() {
        // The channel maps a failed reply to `written == 0`, so the fill covers
        // the sentinel entirely. `check_response` is only consulted on success.
        const SENTINEL: u8 = 0xff;
        let mut buffer = [SENTINEL; 8];
        let written = 0usize;
        buffer[written..].fill(0);
        assert_eq!(buffer, [0u8; 8]);
    }
}
