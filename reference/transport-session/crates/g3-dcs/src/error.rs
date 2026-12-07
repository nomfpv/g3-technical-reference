//! Typed DCS failures.
//!
//! Display text is the vendor companion's own wording where the wording is
//! literal evidence, with the file offset cited on the variant. The rule the
//! crate follows: an unknown or malformed input produces one of these and the
//! transfer is not advanced, so no partial write can be mistaken for progress.

use std::fmt;

/// Result alias used throughout the crate.
pub type Result<T> = std::result::Result<T, Error>;

/// A DCS-layer failure. Every variant is terminal for the current transfer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// A wire value this build does not model. Used instead of `todo!()`.
    Unsupported {
        /// Exactly what is missing.
        what: &'static str,
    },
    /// `Bundle size is outside the DJI transfer limit.` (0x00256323).
    ArchiveTooLarge {
        /// Declared archive length.
        len: usize,
        /// Largest accepted length.
        max: usize,
    },
    /// A zero-length archive has nothing to send.
    EmptyArchive,
    /// A fragment length outside the supported window.
    InvalidFragmentSize {
        /// Requested fragment length.
        len: usize,
        /// Smallest accepted fragment.
        min: usize,
        /// Largest accepted fragment.
        max: usize,
    },
    /// `Stock sender exceeded the file fragment count.` (0x00258163).
    FragmentCountExceeded {
        /// Fragment count implied by the plan.
        count: usize,
        /// Largest accepted count.
        max: usize,
    },
    /// `Stock sender changed the fragment length.` (0x00258193).
    FragmentLengthChanged {
        /// Length the plan requires.
        expected: usize,
        /// Length the sender used.
        actual: usize,
    },
    /// `DJI receiver ACK exceeded the final fragment.` (0x0025800b).
    FragmentOutOfRange {
        /// Index named by the peer.
        index: u32,
        /// Fragments in the plan.
        count: u32,
    },
    /// `Stock sender changed an already received fragment.` (0x0025609b).
    FragmentAlreadyReceived {
        /// Index repeated by the peer.
        index: u32,
    },
    /// `DJI receiver rejected a data fragment.` (0x00257fe3).
    FragmentRejected {
        /// Index the receiver rejected.
        index: u32,
    },
    /// `DJI file-transfer fragment exceeded the retransmission limit.` (0x0025644b).
    RetransmitLimitExceeded {
        /// Index that ran out of retries.
        index: u32,
        /// Retries allowed per fragment.
        limit: u32,
    },
    /// `DJI receiver made no progress and no fragments remain in flight.` (0x00256493).
    NoProgress,
    /// `Invalid DJI lost-list ACK length.` (0x00257fbb).
    LostListInvalid {
        /// Ranges supplied.
        len: usize,
        /// Largest accepted range count.
        max: usize,
    },
    /// `DJI receiver returned an invalid missing range.` (0x0025803b).
    LostListRangeInvalid {
        /// First fragment in the range.
        first: u32,
        /// Last fragment in the range.
        last: u32,
        /// Fragments in the plan.
        count: u32,
    },
    /// `DCS operation was not acknowledged; no replay attempted.` (0x00257003).
    TransferNotAcknowledged,
    /// `Unexpected DCS operation status.` (0x00257043).
    StatusUnexpected {
        /// Status byte the device returned.
        status: u8,
    },
    /// `DJI receiver rejected the final MD5.` (0x002564db).
    Md5Mismatch {
        /// Digest of the local bytes.
        expected: [u8; 16],
        /// Digest the device reported.
        actual: [u8; 16],
    },
    /// `Bootstrap archive checksum unavailable.` (0x0025712b).
    ChecksumUnavailable,
    /// `DJI upload basename violates the g3 staging policy.` (0x00255c63).
    StagingNameRejected,
    /// `DCS path exceeds wire bound.` (0x00256ef3) / `DCS path exceeds bound.`
    /// (0x00256f13).
    PathTooLong {
        /// Length of the composed path.
        len: usize,
        /// Largest accepted path.
        max: usize,
    },
    /// The transfer was asked to finish before every fragment was acknowledged.
    TransferIncomplete {
        /// Fragments acknowledged so far.
        acknowledged: u32,
        /// Fragments in the plan.
        count: u32,
    },
    /// A pulled file is missing bytes, so it has no digest yet.
    AssemblyIncomplete {
        /// Bytes received so far.
        received: usize,
        /// Bytes the device declared.
        total: usize,
    },
    /// A fragment arrived for a transfer that never opened.
    TransferNotOpened,
    /// A verb needs a specific USB channel state the caller has not reached.
    /// The asymmetry is the vendor's own: staging wants an idle channel
    /// (`stock staging requires an idle USB channel`, `0x002034a0`), while
    /// `stock.read`/`stock.discard`/`duml.send` require the managed USB be
    /// closed first (`close managed USB before stock read`, `0x00203770`).
    ChannelState {
        /// The verb that was attempted.
        verb: &'static str,
        /// The channel state it requires.
        needs: &'static str,
    },
    /// `stock.stage.chunk`/`commit` arrived before `stock.stage.begin`
    /// (`stock staging was not started`, `0x00203638`).
    StagingNotStarted,
    /// Declared begin `size` outside `1..=0x8000000` (PROVEN at
    /// device-layer-FULL.c:12079, error text `stock staging size … exceeds …
    /// byte bound`, `0x002035f8`).
    StagingSizeOutOfRange {
        /// Declared size.
        size: u64,
        /// Largest accepted size.
        max: u64,
    },
    /// A chunk `offset` did not equal the bytes already written
    /// (`stock staging offset mismatch`, `0x00203658`). The device demands
    /// strictly sequential, gap-free chunks.
    StagingOffsetMismatch {
        /// Offset the device expects (bytes written so far).
        expected: u64,
        /// Offset the caller supplied.
        actual: u64,
    },
    /// A chunk would push the written total past the declared size, or was
    /// empty (`stock staging chunk exceeds bound`, `0x00203680`).
    StagingChunkExceedsBound {
        /// Offset the chunk starts at.
        offset: u64,
        /// Chunk length.
        len: usize,
        /// Declared total size.
        declared: u64,
    },
    /// A chunk was larger than the device-advertised `max_chunk_size`
    /// (`0x00400000`, 4 MiB, PROVEN at device-layer-FULL.c:12118).
    ChunkTooLarge {
        /// Chunk length.
        len: usize,
        /// Largest accepted chunk.
        max: u32,
    },
    /// `stock.stage.commit` before every declared byte was written
    /// (`stock staging is incomplete`, `0x00203638`).
    StagingIncomplete {
        /// Bytes written so far.
        written: u64,
        /// Bytes the begin declared.
        declared: u64,
    },
    /// The optional commit `size` did not match the begin `size`
    /// (`stock commit size changed`, `0x002036e8`).
    CommitSizeChanged {
        /// Size declared at begin.
        declared: u64,
        /// Size supplied at commit.
        actual: u64,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported { what } => write!(f, "unsupported: {what}"),
            Self::ArchiveTooLarge { len, max } => write!(
                f,
                "bundle size is outside the DJI transfer limit ({len} > {max} bytes)"
            ),
            Self::EmptyArchive => write!(f, "archive is empty"),
            Self::InvalidFragmentSize { len, min, max } => {
                write!(f, "fragment size {len} is outside {min}..={max}")
            }
            Self::FragmentCountExceeded { count, max } => write!(
                f,
                "stock sender exceeded the file fragment count ({count} > {max})"
            ),
            Self::FragmentLengthChanged { expected, actual } => write!(
                f,
                "stock sender changed the fragment length ({actual} != {expected})"
            ),
            Self::FragmentOutOfRange { index, count } => {
                write!(
                    f,
                    "DJI receiver ACK exceeded the final fragment ({index} of {count})"
                )
            }
            Self::FragmentAlreadyReceived { index } => {
                write!(f, "fragment {index} was already received")
            }
            Self::FragmentRejected { index } => {
                write!(f, "DJI receiver rejected data fragment {index}")
            }
            Self::RetransmitLimitExceeded { index, limit } => write!(
                f,
                "DJI file-transfer fragment {index} exceeded the retransmission limit ({limit})"
            ),
            Self::NoProgress => write!(
                f,
                "DJI receiver made no progress and no fragments remain in flight"
            ),
            Self::LostListInvalid { len, max } => {
                write!(f, "invalid DJI lost-list ACK length ({len} > {max})")
            }
            Self::LostListRangeInvalid { first, last, count } => write!(
                f,
                "DJI receiver returned an invalid missing range {first}..={last} (of {count})"
            ),
            Self::TransferNotAcknowledged => {
                write!(f, "DCS operation was not acknowledged; no replay attempted")
            }
            Self::StatusUnexpected { status } => {
                write!(f, "unexpected DCS operation status 0x{status:02x}")
            }
            Self::Md5Mismatch { expected, actual } => write!(
                f,
                "DJI receiver rejected the final MD5 (local {}, device {})",
                crate::md5::hex(expected),
                crate::md5::hex(actual)
            ),
            Self::ChecksumUnavailable => write!(f, "bootstrap archive checksum unavailable"),
            Self::StagingNameRejected => {
                write!(f, "DJI upload basename violates the g3 staging policy")
            }
            Self::PathTooLong { len, max } => {
                write!(f, "DCS path exceeds wire bound ({len} > {max})")
            }
            Self::TransferIncomplete {
                acknowledged,
                count,
            } => write!(
                f,
                "transfer incomplete: {acknowledged} of {count} fragments acknowledged"
            ),
            Self::AssemblyIncomplete { received, total } => {
                write!(
                    f,
                    "stock status file is incomplete ({received} of {total} bytes)"
                )
            }
            Self::TransferNotOpened => write!(f, "DCS transfer was not opened"),
            Self::ChannelState { verb, needs } => {
                write!(f, "{verb} requires the USB channel to be {needs}")
            }
            Self::StagingNotStarted => write!(f, "stock staging was not started"),
            Self::StagingSizeOutOfRange { size, max } => write!(
                f,
                "stock staging size {size} is outside 1..={max} byte bound"
            ),
            Self::StagingOffsetMismatch { expected, actual } => write!(
                f,
                "stock staging offset mismatch (expected {expected}, got {actual})"
            ),
            Self::StagingChunkExceedsBound {
                offset,
                len,
                declared,
            } => write!(
                f,
                "stock staging chunk exceeds bound (offset {offset} + {len} > {declared})"
            ),
            Self::ChunkTooLarge { len, max } => {
                write!(f, "stock staging chunk {len} exceeds max_chunk_size {max}")
            }
            Self::StagingIncomplete { written, declared } => write!(
                f,
                "stock staging is incomplete ({written} of {declared} bytes)"
            ),
            Self::CommitSizeChanged { declared, actual } => write!(
                f,
                "stock commit size changed ({actual} != {declared})"
            ),
        }
    }
}

impl std::error::Error for Error {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn md5_mismatch_prints_both_digests() {
        let text = Error::Md5Mismatch {
            expected: [0u8; 16],
            actual: [0xffu8; 16],
        }
        .to_string();
        assert!(text.contains("00000000000000000000000000000000"));
        assert!(text.contains("ffffffffffffffffffffffffffffffff"));
    }

    #[test]
    fn unsupported_names_the_gap() {
        assert_eq!(
            Error::Unsupported {
                what: "lost-list wire format"
            }
            .to_string(),
            "unsupported: lost-list wire format"
        );
    }
}
