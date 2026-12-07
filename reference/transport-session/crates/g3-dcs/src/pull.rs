//! Pull (device -> host) state machine.
//!
//! The device is the sender, so the host enforces the sender-side rules:
//! `Stock sender changed an already received fragment.` (`0x0025609b`),
//! `Stock sender changed the fragment length.` (`0x00258193`),
//! `Stock sender exceeded the file fragment count.` (`0x00258163`),
//! `Stock status file checksum or request did not verify.` (`0x00256103`).
//!
//! Bytes land in a buffer allocated once from the plan, so a device that
//! declares a huge file is refused before any allocation beyond the bound.

use crate::error::{Error, Result};
use crate::fragment::FragmentPlan;
use crate::md5::{hex, md5};

/// Host-side assembly of one pulled file.
#[derive(Debug, Clone)]
pub struct FilePull {
    plan: FragmentPlan,
    buffer: Vec<u8>,
    received: Vec<Option<usize>>,
    received_len: usize,
}

impl FilePull {
    /// Allocate the assembly buffer for a plan the device declared.
    pub fn begin(plan: FragmentPlan) -> Result<Self> {
        let total_len = plan.total_len();
        let count = plan.fragment_count() as usize;
        Ok(Self {
            plan,
            buffer: vec![0u8; total_len],
            received: vec![None; count],
            received_len: 0,
        })
    }

    /// The plan the device must follow.
    pub fn plan(&self) -> &FragmentPlan {
        &self.plan
    }

    /// Bytes assembled so far.
    pub const fn received_len(&self) -> usize {
        self.received_len
    }

    /// Whether every fragment has arrived.
    pub fn is_complete(&self) -> bool {
        self.received_len == self.plan.total_len()
    }

    /// `(received, total)` in bytes.
    pub fn progress(&self) -> (usize, usize) {
        (self.received_len, self.plan.total_len())
    }

    /// Accept one fragment.
    ///
    /// A fragment may only arrive once, and only at its planned length and
    /// offset. Anything else is rejected before a byte is copied.
    pub fn on_fragment(&mut self, index: u32, data: &[u8]) -> Result<()> {
        let planned = self.plan.check_length(index, data.len())?;
        if self.received[index as usize].is_some() {
            return Err(Error::FragmentAlreadyReceived { index });
        }
        let start = planned.offset();
        let end = start + planned.len();
        self.buffer[start..end].copy_from_slice(data);
        self.received[index as usize] = Some(planned.len());
        self.received_len += planned.len();
        Ok(())
    }

    /// Assemble the file, refusing an incomplete transfer.
    pub fn finish(&self) -> Result<&[u8]> {
        if !self.is_complete() {
            return Err(Error::AssemblyIncomplete {
                received: self.received_len,
                total: self.plan.total_len(),
            });
        }
        Ok(&self.buffer)
    }

    /// MD5 of the assembled file, available only when complete.
    pub fn digest(&self) -> Result<[u8; 16]> {
        let bytes = self.finish()?;
        Ok(md5(bytes))
    }

    /// MD5 as lowercase hex.
    pub fn digest_hex(&self) -> Result<String> {
        Ok(hex(&self.digest()?))
    }

    /// Compare the assembled file against the digest the device declared.
    pub fn verify(&self, declared: &[u8; 16]) -> Result<()> {
        let actual = self.digest()?;
        if &actual != declared {
            return Err(Error::Md5Mismatch {
                expected: actual,
                actual: *declared,
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fragment::MAX_FRAGMENT_LEN;

    fn plan(total_len: usize) -> FragmentPlan {
        FragmentPlan::new(total_len, MAX_FRAGMENT_LEN).expect("plan fits the bounds")
    }

    #[test]
    fn assembles_in_order_and_verifies_the_digest() {
        let source: Vec<u8> = (0..2000u32).map(|value| (value % 251) as u8).collect();
        let plan = plan(source.len());
        let mut pull = FilePull::begin(plan.clone()).expect("buffer fits");

        for fragment in plan.fragments() {
            let start = fragment.offset();
            let end = start + fragment.len();
            pull.on_fragment(fragment.index(), &source[start..end])
                .expect("fragment matches the plan");
            assert!(pull.received_len() <= source.len());
        }

        assert!(pull.is_complete());
        assert_eq!(pull.finish().expect("complete"), source.as_slice());
        assert_eq!(pull.digest().expect("complete"), md5(&source));
        assert!(pull.verify(&md5(&source)).is_ok());
    }

    #[test]
    fn out_of_order_fragments_assemble_correctly() {
        let source: Vec<u8> = (0..2500u32).map(|value| (value % 97) as u8).collect();
        let plan = plan(source.len());
        let mut pull = FilePull::begin(plan.clone()).expect("buffer fits");

        for fragment in plan.fragments().rev() {
            let start = fragment.offset();
            let end = start + fragment.len();
            pull.on_fragment(fragment.index(), &source[start..end])
                .expect("fragment matches the plan");
        }
        assert_eq!(pull.finish().expect("complete"), source.as_slice());
    }

    #[test]
    fn wrong_length_is_rejected_before_any_copy() {
        let source = vec![0x11u8; 2500];
        let plan = plan(source.len());
        let mut pull = FilePull::begin(plan).expect("buffer fits");
        assert_eq!(
            pull.on_fragment(2, &[0u8; 10]),
            Err(Error::FragmentLengthChanged {
                expected: 452,
                actual: 10
            })
        );
        assert_eq!(pull.received_len(), 0);
    }

    #[test]
    fn repeated_fragment_is_rejected() {
        let source = vec![0x22u8; 1024];
        let plan = plan(source.len());
        let mut pull = FilePull::begin(plan).expect("buffer fits");
        pull.on_fragment(0, &source)
            .expect("first copy is accepted");
        assert_eq!(
            pull.on_fragment(0, &source),
            Err(Error::FragmentAlreadyReceived { index: 0 })
        );
        assert_eq!(pull.received_len(), 1024);
    }

    #[test]
    fn incomplete_transfer_has_no_digest() {
        let plan = plan(2500);
        let pull = FilePull::begin(plan).expect("buffer fits");
        assert_eq!(
            pull.digest(),
            Err(Error::AssemblyIncomplete {
                received: 0,
                total: 2500
            })
        );
        assert!(pull.finish().is_err());
    }

    #[test]
    fn declared_digest_mismatch_fails_closed() {
        let source = vec![0x33u8; 512];
        let plan = plan(source.len());
        let mut pull = FilePull::begin(plan).expect("buffer fits");
        pull.on_fragment(0, &source).expect("copy is accepted");
        assert_eq!(
            pull.verify(&[0u8; 16]),
            Err(Error::Md5Mismatch {
                expected: md5(&source),
                actual: [0u8; 16]
            })
        );
    }
}
