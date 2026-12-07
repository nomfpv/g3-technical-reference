//! Fragment planning and lost-list parsing.
//!
//! Every bound here exists because the vendor enforces one:
//! `Bundle size is outside the DJI transfer limit.` (`0x00256323`),
//! `Stock sender exceeded the file fragment count.` (`0x00258163`),
//! `Stock sender changed the fragment length.` (`0x00258193`),
//! `DJI receiver ACK exceeded the final fragment.` (`0x0025800b`),
//! `Invalid DJI lost-list ACK length.` (`0x00257fbb`),
//! `DJI receiver returned an invalid missing range.` (`0x0025803b`).

use crate::error::{Error, Result};

/// Largest archive this client will stage. Vendor message is literal; the
/// numeric ceiling is not.
///
/// // FILL: record the largest accepted `vbx` length on a rooted Goggles 3 and
/// // pin it here. 64 MiB is a provisional ceiling for plugin-sized bundles.
pub const MAX_ARCHIVE_SIZE: usize = 64 * 1024 * 1024;

/// Smallest data fragment the client will send.
pub const MIN_FRAGMENT_LEN: usize = 64;

/// Largest data fragment the client will send.
///
/// // FILL: the vendor refuses what it calls
/// // `DJI receiver negotiated unsafe file-transfer parameters.`
/// // (`0x002563c3`); capture the negotiated fragment length from one upload and
/// // use it as the ceiling.
pub const MAX_FRAGMENT_LEN: usize = 1024;

/// Largest number of fragments in one transfer.
///
/// // FILL: read the fragment count the device accepts in a `vbx` reply.
pub const MAX_FRAGMENT_COUNT: usize = 2048;

/// Largest number of missing ranges in one lost-list acknowledgement.
///
/// // FILL: capture a lost-list ACK with several holes and record its length.
pub const MAX_LOST_RANGES: usize = 64;

/// Retries allowed per fragment before the transfer is abandoned.
///
/// // FILL: the vendor errors at
/// // `DJI file-transfer fragment exceeded the retransmission limit.`
/// // (`0x0025644b`); the count it uses is not in the binary.
pub const MAX_RETRANSMIT_PER_FRAGMENT: u32 = 4;

/// One fragment of an archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fragment {
    index: u32,
    offset: usize,
    len: usize,
}

impl Fragment {
    /// Zero-based fragment index, as it goes on the wire.
    pub const fn index(&self) -> u32 {
        self.index
    }

    /// Byte offset of this fragment in the archive.
    pub const fn offset(&self) -> usize {
        self.offset
    }

    /// Byte length of this fragment. The last fragment may be shorter.
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Whether the fragment is empty (it never is; the plan rejects that).
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }
}

/// A fixed fragment layout for one archive.
///
/// The layout is computed once and never re-derived, because the vendor
/// abandons a transfer when the sender changes the fragment length mid-stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FragmentPlan {
    total_len: usize,
    fragment_len: usize,
    fragment_count: u32,
}

impl FragmentPlan {
    /// Plan a transfer, rejecting anything the device must not be asked to
    /// accept.
    pub fn new(total_len: usize, fragment_len: usize) -> Result<Self> {
        if total_len == 0 {
            return Err(Error::EmptyArchive);
        }
        if total_len > MAX_ARCHIVE_SIZE {
            return Err(Error::ArchiveTooLarge {
                len: total_len,
                max: MAX_ARCHIVE_SIZE,
            });
        }
        if !(MIN_FRAGMENT_LEN..=MAX_FRAGMENT_LEN).contains(&fragment_len) {
            return Err(Error::InvalidFragmentSize {
                len: fragment_len,
                min: MIN_FRAGMENT_LEN,
                max: MAX_FRAGMENT_LEN,
            });
        }

        let count = total_len.div_ceil(fragment_len);
        if count > MAX_FRAGMENT_COUNT {
            return Err(Error::FragmentCountExceeded {
                count,
                max: MAX_FRAGMENT_COUNT,
            });
        }

        Ok(Self {
            total_len,
            fragment_len,
            fragment_count: count as u32,
        })
    }

    /// Total archive length.
    pub const fn total_len(&self) -> usize {
        self.total_len
    }

    /// Nominal fragment length.
    pub const fn fragment_len(&self) -> usize {
        self.fragment_len
    }

    /// Number of fragments.
    pub const fn fragment_count(&self) -> u32 {
        self.fragment_count
    }

    /// Describe one fragment. Index is checked against the plan.
    pub fn fragment(&self, index: u32) -> Result<Fragment> {
        if index >= self.fragment_count {
            return Err(Error::FragmentOutOfRange {
                index,
                count: self.fragment_count,
            });
        }
        Ok(self.layout(index))
    }

    /// Every fragment, in order, which is also usable in reverse.
    pub fn fragments(&self) -> impl DoubleEndedIterator<Item = Fragment> + '_ {
        (0..self.fragment_count).map(move |index| self.layout(index))
    }

    /// Layout for an index the caller has already bounds-checked.
    fn layout(&self, index: u32) -> Fragment {
        let offset = index as usize * self.fragment_len;
        let len = (self.total_len - offset).min(self.fragment_len);
        Fragment { index, offset, len }
    }

    /// Check that a received fragment matches the planned length.
    pub fn check_length(&self, index: u32, actual: usize) -> Result<Fragment> {
        let planned = self.fragment(index)?;
        if planned.len() != actual {
            return Err(Error::FragmentLengthChanged {
                expected: planned.len,
                actual,
            });
        }
        Ok(planned)
    }
}

/// One inclusive range of missing fragment indices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FragmentRange {
    first: u32,
    last: u32,
}

impl FragmentRange {
    /// Build a range, rejecting an inverted or out-of-plan span.
    pub fn new(first: u32, last: u32, fragment_count: u32) -> Result<Self> {
        if first > last || last >= fragment_count {
            return Err(Error::LostListRangeInvalid {
                first,
                last,
                count: fragment_count,
            });
        }
        Ok(Self { first, last })
    }

    /// First missing index.
    pub const fn first(&self) -> u32 {
        self.first
    }

    /// Last missing index, inclusive.
    pub const fn last(&self) -> u32 {
        self.last
    }

    /// Number of indices in the range.
    pub const fn len(&self) -> u32 {
        self.last - self.first + 1
    }

    /// Whether the range is empty (it never is).
    pub const fn is_empty(&self) -> bool {
        false
    }

    /// Every index in the range.
    pub fn iter(&self) -> impl Iterator<Item = u32> + '_ {
        self.first..=self.last
    }
}

/// A bounded, validated set of missing fragments.
///
/// Constructed from ranges the caller parsed. The byte encoding of the
/// acknowledgement is deliberately not implemented here.
///
/// // FILL: capture a lost-list ACK from a rooted Goggles 3 and record the
/// // encoding of the range count and each `(first, last)` pair, then add the
/// // parser next to this type. Until then the transport may only build a
/// // `LostList` from ranges it has already decoded by hand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LostList {
    ranges: Vec<FragmentRange>,
}

impl LostList {
    /// Build a lost list, rejecting more ranges than the ACK bound allows.
    pub fn new(ranges: Vec<FragmentRange>) -> Result<Self> {
        if ranges.len() > MAX_LOST_RANGES {
            return Err(Error::LostListInvalid {
                len: ranges.len(),
                max: MAX_LOST_RANGES,
            });
        }
        Ok(Self { ranges })
    }

    /// The ranges, in the order the device reported them.
    pub fn ranges(&self) -> &[FragmentRange] {
        &self.ranges
    }

    /// Every missing index.
    pub fn indices(&self) -> impl Iterator<Item = u32> + '_ {
        self.ranges.iter().flat_map(FragmentRange::iter)
    }

    /// Number of missing fragments.
    pub fn missing_count(&self) -> usize {
        self.ranges.iter().map(|range| range.len() as usize).sum()
    }

    /// Whether the device reported no holes.
    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_splits_and_bounds_the_last_fragment() {
        let plan = FragmentPlan::new(2500, 1024).expect("plan fits the bounds");
        assert_eq!(plan.fragment_count(), 3);
        assert_eq!(plan.fragment(0).expect("in range").len(), 1024);
        assert_eq!(plan.fragment(1).expect("in range").offset(), 1024);
        assert_eq!(plan.fragment(2).expect("in range").len(), 452);
        assert_eq!(
            plan.fragment(3),
            Err(Error::FragmentOutOfRange { index: 3, count: 3 })
        );
    }

    #[test]
    fn plan_rejects_out_of_policy_inputs() {
        assert_eq!(FragmentPlan::new(0, 1024), Err(Error::EmptyArchive));
        assert_eq!(
            FragmentPlan::new(MAX_ARCHIVE_SIZE + 1, 1024),
            Err(Error::ArchiveTooLarge {
                len: MAX_ARCHIVE_SIZE + 1,
                max: MAX_ARCHIVE_SIZE
            })
        );
        assert_eq!(
            FragmentPlan::new(1024, MIN_FRAGMENT_LEN - 1),
            Err(Error::InvalidFragmentSize {
                len: MIN_FRAGMENT_LEN - 1,
                min: MIN_FRAGMENT_LEN,
                max: MAX_FRAGMENT_LEN
            })
        );
        assert_eq!(
            FragmentPlan::new(MAX_ARCHIVE_SIZE, MIN_FRAGMENT_LEN),
            Err(Error::FragmentCountExceeded {
                count: MAX_ARCHIVE_SIZE / MIN_FRAGMENT_LEN,
                max: MAX_FRAGMENT_COUNT
            })
        );
    }

    #[test]
    fn length_change_is_rejected() {
        let plan = FragmentPlan::new(2500, 1024).expect("plan fits the bounds");
        assert_eq!(
            plan.check_length(2, 512),
            Err(Error::FragmentLengthChanged {
                expected: 452,
                actual: 512
            })
        );
        assert!(plan.check_length(2, 452).is_ok());
    }

    #[test]
    fn ranges_must_stay_inside_the_plan() {
        assert_eq!(
            FragmentRange::new(3, 1, 4),
            Err(Error::LostListRangeInvalid {
                first: 3,
                last: 1,
                count: 4
            })
        );
        assert_eq!(
            FragmentRange::new(1, 4, 4),
            Err(Error::LostListRangeInvalid {
                first: 1,
                last: 4,
                count: 4
            })
        );
        let range = FragmentRange::new(1, 2, 4).expect("range is inside the plan");
        assert_eq!(range.iter().collect::<Vec<_>>(), vec![1, 2]);
        assert_eq!(range.len(), 2);
    }

    #[test]
    fn lost_list_is_bounded() {
        let range = FragmentRange::new(0, 0, 4).expect("range is inside the plan");
        let too_many = vec![range; MAX_LOST_RANGES + 1];
        assert_eq!(
            LostList::new(too_many),
            Err(Error::LostListInvalid {
                len: MAX_LOST_RANGES + 1,
                max: MAX_LOST_RANGES
            })
        );

        let list = LostList::new(vec![range, range]).expect("two ranges fit the bound");
        assert_eq!(list.missing_count(), 2);
        assert_eq!(list.indices().collect::<Vec<_>>(), vec![0, 0]);
        assert!(!list.is_empty());
    }
}
