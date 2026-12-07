//! Push (host -> device) state machine.
//!
//! The vendor's rules, in the order they matter:
//!
//! 1. One begin, then fragments at a fixed length.
//!    `Stock sender changed the fragment length.` (`0x00258193`)
//! 2. Never more fragments than declared.
//!    `Stock sender exceeded the file fragment count.` (`0x00258163`)
//! 3. Per-fragment retransmission budget.
//!    `DJI file-transfer fragment exceeded the retransmission limit.` (`0x0025644b`)
//! 4. No progress with nothing in flight ends the transfer.
//!    `DJI receiver made no progress and no fragments remain in flight.` (`0x00256493`)
//! 5. Finish only after every fragment is acknowledged, then verify the final
//!    MD5. `DJI receiver rejected the final MD5.` (`0x002564db`)
//!
//! The machine is pure: it never touches the device. A transport loop drives it
//! by feeding acknowledgements and lost lists and sending whatever fragments it
//! hands back.

use crate::error::{Error, Result};
use crate::fragment::{Fragment, FragmentPlan, LostList, MAX_RETRANSMIT_PER_FRAGMENT};
use crate::md5::hex;

/// Where a push currently is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushStage {
    /// Begin accepted; no fragment sent yet.
    Opened,
    /// At least one fragment has been handed to the transport.
    Sending,
    /// Every fragment is acknowledged; the final MD5 is outstanding.
    Verifying,
    /// The device confirmed the final MD5.
    Complete,
}

/// Host -> device transfer for one archive.
#[derive(Debug, Clone)]
pub struct FilePush {
    plan: FragmentPlan,
    digest: [u8; 16],
    acknowledged: Vec<bool>,
    acknowledged_count: u32,
    next_fresh: u32,
    in_flight: u32,
    retransmits: Vec<u32>,
    stage: PushStage,
}

impl FilePush {
    /// Open a push. `digest` must be the MD5 of the whole archive.
    pub fn begin(plan: FragmentPlan, digest: [u8; 16]) -> Result<Self> {
        let count = plan.fragment_count() as usize;
        Ok(Self {
            plan,
            digest,
            acknowledged: vec![false; count],
            acknowledged_count: 0,
            next_fresh: 0,
            in_flight: 0,
            retransmits: vec![0; count],
            stage: PushStage::Opened,
        })
    }

    /// The fragment plan this push is committed to.
    pub fn plan(&self) -> &FragmentPlan {
        &self.plan
    }

    /// Current stage.
    pub const fn stage(&self) -> PushStage {
        self.stage
    }

    /// Digest the device must confirm at the end.
    pub const fn digest(&self) -> [u8; 16] {
        self.digest
    }

    /// Digest as lowercase hex, for logs and CLI output.
    pub fn digest_hex(&self) -> String {
        hex(&self.digest)
    }

    /// `(acknowledged, total)` fragments.
    pub const fn progress(&self) -> (u32, u32) {
        (self.acknowledged_count, self.plan.fragment_count())
    }

    /// Fragments handed out and not yet acknowledged.
    pub const fn in_flight(&self) -> u32 {
        self.in_flight
    }

    /// Hand out the next fragment that has never been sent.
    ///
    /// Returns `Ok(None)` while unacknowledged work is still in flight, and
    /// [`Error::NoProgress`] once every fragment is acknowledged and none is in
    /// flight, which is the vendor's terminal condition.
    pub fn take_next(&mut self) -> Result<Option<Fragment>> {
        if self.next_fresh < self.plan.fragment_count() {
            let index = self.next_fresh;
            self.next_fresh += 1;
            let fragment = self.plan.fragment(index)?;
            self.in_flight += 1;
            self.stage = PushStage::Sending;
            return Ok(Some(fragment));
        }
        if self.in_flight == 0 {
            return Err(Error::NoProgress);
        }
        Ok(None)
    }

    /// Apply a per-fragment acknowledgement.
    ///
    /// A repeated acknowledgement is an error rather than a no-op, because it
    /// means the peer is not tracking what it already accepted.
    pub fn on_ack(&mut self, index: u32) -> Result<()> {
        if index >= self.plan.fragment_count() {
            return Err(Error::FragmentOutOfRange {
                index,
                count: self.plan.fragment_count(),
            });
        }
        if self.acknowledged[index as usize] {
            return Err(Error::FragmentAlreadyReceived { index });
        }
        self.acknowledged[index as usize] = true;
        self.acknowledged_count += 1;
        self.in_flight = self.in_flight.saturating_sub(1);
        Ok(())
    }

    /// Apply an actual rejection of one fragment.
    pub fn on_reject(&mut self, index: u32) -> Error {
        Error::FragmentRejected { index }
    }

    /// Apply a lost-list acknowledgement, returning the fragments to resend.
    ///
    /// Each missing index consumes one retransmission from its own budget.
    pub fn on_lost_list(&mut self, lost: &LostList) -> Result<Vec<Fragment>> {
        let mut resend = Vec::with_capacity(lost.missing_count());
        for index in lost.indices() {
            if index >= self.plan.fragment_count() {
                return Err(Error::FragmentOutOfRange {
                    index,
                    count: self.plan.fragment_count(),
                });
            }
            if self.acknowledged[index as usize] {
                return Err(Error::FragmentAlreadyReceived { index });
            }
            let spent = &mut self.retransmits[index as usize];
            if *spent >= MAX_RETRANSMIT_PER_FRAGMENT {
                return Err(Error::RetransmitLimitExceeded {
                    index,
                    limit: MAX_RETRANSMIT_PER_FRAGMENT,
                });
            }
            *spent += 1;
            resend.push(self.plan.fragment(index)?);
        }
        if resend.is_empty() {
            return Err(Error::TransferNotAcknowledged);
        }
        self.stage = PushStage::Sending;
        Ok(resend)
    }

    /// Move to verification. Requires every fragment acknowledged.
    pub fn finish(&mut self) -> Result<()> {
        if self.acknowledged_count != self.plan.fragment_count() {
            return Err(Error::TransferIncomplete {
                acknowledged: self.acknowledged_count,
                count: self.plan.fragment_count(),
            });
        }
        self.stage = PushStage::Verifying;
        Ok(())
    }

    /// Compare the device's final digest and close the transfer.
    pub fn verify_final(&mut self, device_digest: &[u8; 16]) -> Result<()> {
        if self.stage != PushStage::Verifying {
            return Err(Error::TransferNotAcknowledged);
        }
        if device_digest != &self.digest {
            return Err(Error::Md5Mismatch {
                expected: self.digest,
                actual: *device_digest,
            });
        }
        self.stage = PushStage::Complete;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fragment::{FragmentRange, MAX_FRAGMENT_LEN};

    fn push(total_len: usize) -> FilePush {
        let plan = FragmentPlan::new(total_len, MAX_FRAGMENT_LEN).expect("plan fits the bounds");
        FilePush::begin(plan, [0xab; 16]).expect("push opens")
    }

    #[test]
    fn sends_every_fragment_once_then_verifies() {
        let mut push = push(2500);
        assert_eq!(push.plan().fragment_count(), 3);
        assert_eq!(push.stage(), PushStage::Opened);

        let mut sent = Vec::new();
        for _ in 0..3 {
            let fragment = push
                .take_next()
                .expect("fragments remain")
                .expect("a fresh fragment");
            sent.push(fragment.index());
            push.on_ack(fragment.index()).expect("ack is accepted");
        }
        assert_eq!(sent, vec![0, 1, 2]);
        assert_eq!(push.take_next(), Err(Error::NoProgress));
        assert_eq!(push.progress(), (3, 3));
        assert_eq!(push.stage(), PushStage::Sending);

        push.finish().expect("all fragments acknowledged");
        assert_eq!(push.stage(), PushStage::Verifying);
        push.verify_final(&[0xab; 16]).expect("digest matches");
        assert_eq!(push.stage(), PushStage::Complete);
    }

    #[test]
    fn a_wrong_final_digest_fails_closed() {
        let mut push = push(1024);
        let fragment = push
            .take_next()
            .expect("fragment remains")
            .expect("one fragment");
        push.on_ack(fragment.index()).expect("ack is accepted");
        push.finish().expect("all fragments acknowledged");
        assert_eq!(
            push.verify_final(&[0x00; 16]),
            Err(Error::Md5Mismatch {
                expected: [0xab; 16],
                actual: [0x00; 16]
            })
        );
        assert_eq!(push.stage(), PushStage::Verifying);
    }

    #[test]
    fn finish_requires_every_ack() {
        let mut push = push(2500);
        push.take_next()
            .expect("fragment remains")
            .expect("first fragment");
        assert_eq!(
            push.finish(),
            Err(Error::TransferIncomplete {
                acknowledged: 0,
                count: 3
            })
        );
        assert_eq!(
            push.verify_final(&[0xab; 16]),
            Err(Error::TransferNotAcknowledged)
        );
    }

    #[test]
    fn repeated_and_out_of_range_acks_are_rejected() {
        let mut push = push(1024);
        push.on_ack(0).expect("first ack is accepted");
        assert_eq!(
            push.on_ack(0),
            Err(Error::FragmentAlreadyReceived { index: 0 })
        );
        assert_eq!(
            push.on_ack(5),
            Err(Error::FragmentOutOfRange { index: 5, count: 1 })
        );
    }

    #[test]
    fn lost_list_resends_and_is_bounded() {
        let mut push = push(4096);
        assert_eq!(push.plan().fragment_count(), 4);
        let lost = LostList::new(vec![FragmentRange::new(1, 2, 4).expect("range fits")])
            .expect("list fits");

        let resend = push.on_lost_list(&lost).expect("retries remain");
        assert_eq!(
            resend.iter().map(Fragment::index).collect::<Vec<_>>(),
            vec![1, 2]
        );

        for _ in 1..MAX_RETRANSMIT_PER_FRAGMENT {
            assert!(push.on_lost_list(&lost).is_ok());
        }
        assert_eq!(
            push.on_lost_list(&lost),
            Err(Error::RetransmitLimitExceeded {
                index: 1,
                limit: MAX_RETRANSMIT_PER_FRAGMENT
            })
        );
    }

    #[test]
    fn acknowledged_fragments_cannot_be_re_lost() {
        let mut push = push(4096);
        push.on_ack(1).expect("ack is accepted");
        let lost = LostList::new(vec![FragmentRange::new(1, 1, 4).expect("range fits")])
            .expect("list fits");
        assert_eq!(
            push.on_lost_list(&lost),
            Err(Error::FragmentAlreadyReceived { index: 1 })
        );
    }

    #[test]
    fn an_empty_lost_list_is_not_an_acknowledgement() {
        let mut push = push(4096);
        let lost = LostList::new(Vec::new()).expect("empty list fits");
        assert_eq!(
            push.on_lost_list(&lost),
            Err(Error::TransferNotAcknowledged)
        );
    }

    #[test]
    fn no_progress_is_reported_only_when_nothing_is_in_flight() {
        let mut push = push(1024);
        push.take_next()
            .expect("fragment remains")
            .expect("one fragment");
        assert_eq!(push.take_next(), Ok(None));
        push.on_ack(0).expect("ack is accepted");
        assert_eq!(push.take_next(), Err(Error::NoProgress));
    }
}
