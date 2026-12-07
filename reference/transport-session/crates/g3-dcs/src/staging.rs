//! Staging-name and remote-path policy.
//!
//! The vendor stages uploads in a fixed directory with a fixed name shape:
//!
//! * `g3-upload-` (`0x002555d3`, also `0x00252073`)
//! * `.g3part` (`0x002555e3`, also `0x00252083`)
//! * `/blackbox/upgrade/` (`0x0025719b`)
//!
//! and refuses anything else with
//! `DJI upload basename violates the g3 staging policy.` (`0x00255c63`).
//! Path length is bounded because the vendor errors with
//! `DCS path exceeds wire bound.` (`0x00256ef3`).
//!
//! The accepted character set is the same alphabet the bootstrap archive
//! enforces: `abcdefghijklmnopqrstuvwxyz0123456789_.-` (`0x00256fab`). That is
//! INFERRED for basenames - the literal is proven, its reuse for the staging
//! basename is not - and it is recorded as such in `PROTOCOL.md`.

use crate::error::{Error, Result};

/// Required prefix of a staged upload name.
pub const STAGING_PREFIX: &str = "g3-upload-";

/// Marker for a partially transferred file.
pub const PARTIAL_SUFFIX: &str = ".g3part";

/// Directory the device accepts uploads in.
pub const REMOTE_STAGING_DIR: &str = "/blackbox/upgrade/";

/// Smallest declared `stock.stage.begin` size. PROVEN: the begin handler
/// rejects `size == 0` (device-layer-FULL.c:12079, `(size - 1) > 0x7FFFFFF`).
pub const STAGING_MIN_SIZE: u64 = 1;

/// Largest declared `stock.stage.begin` size, 128 MiB. PROVEN:
/// device-layer-FULL.c:12079 throws `stock staging size N exceeds 134217728
/// byte bound` for `size - 1 > 0x7FFFFFF`.
pub const STAGING_MAX_SIZE: u64 = 0x0800_0000;

/// `max_chunk_size` the device advertises in its begin reply, 4 MiB. PROVEN:
/// device-layer-FULL.c:12118 emits the literal `0x400000`.
pub const DEVICE_MAX_CHUNK_SIZE: u32 = 0x0040_0000;

/// Largest accepted basename.
///
/// // FILL: the device rejects over-long names; capture the longest accepted
/// // basename. 64 is provisional.
pub const MAX_BASENAME_LEN: usize = 64;

/// Largest accepted composed remote path.
///
/// // FILL: `DCS path exceeds wire bound.` is the vendor error; the byte bound
/// // it corresponds to must be measured on the wire. 255 is provisional.
pub const MAX_PATH_LEN: usize = 255;

const BASENAME_ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789_.-";

/// A basename that satisfies the staging policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagingName {
    name: String,
}

impl StagingName {
    /// Validate a basename against the staging policy.
    ///
    /// Rejected: empty, too long, a path separator, a NUL, `.`/`..`, a leading
    /// `-`, a character outside the alphabet, a missing
    /// [`STAGING_PREFIX`], or a trailing [`PARTIAL_SUFFIX`] (that marker means
    /// "incomplete", which is never a name to send).
    pub fn new(name: &str) -> Result<Self> {
        if name.is_empty() || name.len() > MAX_BASENAME_LEN {
            return Err(Error::StagingNameRejected);
        }
        if name == "." || name == ".." {
            return Err(Error::StagingNameRejected);
        }
        if !name
            .as_bytes()
            .iter()
            .all(|byte| BASENAME_ALPHABET.contains(byte))
        {
            return Err(Error::StagingNameRejected);
        }
        if !name.starts_with(STAGING_PREFIX) {
            return Err(Error::StagingNameRejected);
        }
        if name.ends_with(PARTIAL_SUFFIX) {
            return Err(Error::StagingNameRejected);
        }
        Ok(Self {
            name: name.to_owned(),
        })
    }

    /// Build a name from a caller-supplied identifier (a plugin id, a digest,
    /// a build tag), rejecting characters the policy forbids.
    pub fn from_identifier(identifier: &str) -> Result<Self> {
        let mut name = String::with_capacity(STAGING_PREFIX.len() + identifier.len());
        name.push_str(STAGING_PREFIX);
        for character in identifier.chars() {
            let lowered = character.to_ascii_lowercase();
            if !lowered.is_ascii() || !BASENAME_ALPHABET.contains(&(lowered as u8)) {
                return Err(Error::StagingNameRejected);
            }
            name.push(lowered);
        }
        Self::new(&name)
    }

    /// The validated basename.
    pub fn as_str(&self) -> &str {
        &self.name
    }

    /// Compose the remote path, bounded by [`MAX_PATH_LEN`].
    pub fn remote_path(&self) -> Result<String> {
        let len = REMOTE_STAGING_DIR.len() + self.name.len();
        if len > MAX_PATH_LEN {
            return Err(Error::PathTooLong {
                len,
                max: MAX_PATH_LEN,
            });
        }
        let mut path = String::with_capacity(len);
        path.push_str(REMOTE_STAGING_DIR);
        path.push_str(&self.name);
        Ok(path)
    }

    /// Local partial-file name for an interrupted transfer.
    pub fn partial_name(&self) -> String {
        let mut name = String::with_capacity(self.name.len() + PARTIAL_SUFFIX.len());
        name.push_str(&self.name);
        name.push_str(PARTIAL_SUFFIX);
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_a_policy_conforming_name() {
        let name = StagingName::new("g3-upload-core.g3").expect("name conforms");
        assert_eq!(name.as_str(), "g3-upload-core.g3");
        assert_eq!(
            name.remote_path().expect("path fits"),
            "/blackbox/upgrade/g3-upload-core.g3"
        );
        assert_eq!(name.partial_name(), "g3-upload-core.g3.g3part");
    }

    #[test]
    fn rejects_traversal_and_separators() {
        for candidate in [
            "g3-upload-../etc/passwd",
            "g3-upload-a/b",
            "g3-upload-a\\b",
            "g3-upload-a\0b",
            "..",
            ".",
            "",
            "g3-UPLOAD-CORE",
            "g3-upload-.g3part",
            "other-upload-core",
        ] {
            assert_eq!(
                StagingName::new(candidate),
                Err(Error::StagingNameRejected),
                "accepted {candidate:?}"
            );
        }
    }

    #[test]
    fn identifier_input_is_normalised_and_bounded() {
        let name = StagingName::from_identifier("Core-1.2").expect("identifier is safe");
        assert_eq!(name.as_str(), "g3-upload-core-1.2");
        assert_eq!(
            StagingName::from_identifier("core/1"),
            Err(Error::StagingNameRejected)
        );
        let long = "a".repeat(MAX_BASENAME_LEN);
        assert_eq!(
            StagingName::from_identifier(&long),
            Err(Error::StagingNameRejected)
        );
    }
}
