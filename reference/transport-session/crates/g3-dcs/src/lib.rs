//! DJI DCS file transfer for a rooted Goggles 3.
//!
//! Split into four parts:
//!
//! * [`fragment`] - the fixed fragment layout, the lost-list model and every
//!   count/size bound.
//! * [`push`] - host -> device: fragments, acks, lost lists, retransmission
//!   budget, final MD5.
//! * [`pull`] - device -> host: bounded assembly, per-fragment length checks,
//!   MD5 of the result.
//! * [`staging`] - the name and path policy the device applies before it will
//!   accept an upload.
//!
//! Both state machines are pure: they never touch USB and never read a clock.
//! A transport drives them with decoded events, which keeps every rule above
//! unit-testable and keeps a failed transfer from being half-applied.
//!
//! The one deliberate gap is the wire meaning of the `vb?` tokens; see
//! [`opcode::DcsOpcode::role`], which returns [`Error::Unsupported`] rather than
//! guessing.
//!
//! Nothing here talks to a relay, an HTTPS endpoint or an account. The target is
//! a locally connected device that is already rooted.

#![forbid(unsafe_code)]
#![deny(missing_debug_implementations)]

pub mod error;
pub mod fragment;
pub mod launch;
pub mod md5;
pub mod opcode;
pub mod primitives;
pub mod pull;
pub mod push;
pub mod staging;

pub use error::{Error, Result};
pub use launch::{LaunchBackend, LaunchError, LaunchTicket, Status, UnavailableLaunch};
pub use fragment::{
    Fragment, FragmentPlan, FragmentRange, LostList, MAX_ARCHIVE_SIZE, MAX_FRAGMENT_COUNT,
    MAX_FRAGMENT_LEN, MAX_LOST_RANGES, MAX_RETRANSMIT_PER_FRAGMENT, MIN_FRAGMENT_LEN,
};
pub use md5::{hex, md5, Md5};
pub use opcode::{DcsOpcode, DcsRole};
pub use primitives::Primitive;
pub use pull::FilePull;
pub use push::{FilePush, PushStage};
pub use staging::{
    StagingName, DEVICE_MAX_CHUNK_SIZE, MAX_BASENAME_LEN, MAX_PATH_LEN, PARTIAL_SUFFIX,
    REMOTE_STAGING_DIR, STAGING_MAX_SIZE, STAGING_MIN_SIZE, STAGING_PREFIX,
};
