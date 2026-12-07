//! The `vb?` operation tokens.
//!
//! All nine three-byte tokens are literal `.rdata` strings in the companion:
//!
//! | Token | Offset |
//! |---|---|
//! | `vbx` | `0x002570c7` |
//! | `vbb` | `0x00257a53` |
//! | `vbc` | `0x00257a57` |
//! | `vbi` | `0x00257a5b` |
//! | `vbl` | `0x00257a5f` |
//! | `vbm` | `0x00257a63` |
//! | `vbs` | `0x00257a7b` |
//! | `vbk` | `0x00257a7f` |
//! | `vbr` | `0x00257cc3` |
//!
//! Which token means begin / fragment / finish / abort is **not** recoverable
//! from strings. The vendor only says that a bad role is
//! `Stock sender used an unsupported file-transfer operation.` (`0x00256173`)
//! and that a bad status is `Unexpected DCS operation status.` (`0x00257043`).
//! [`DcsOpcode::role`] therefore returns [`Error::Unsupported`] until a capture
//! exists; it never guesses.

use crate::error::{Error, Result};

/// One `vb?` operation token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DcsOpcode {
    /// `vbx`
    Vbx,
    /// `vbb`
    Vbb,
    /// `vbc`
    Vbc,
    /// `vbi`
    Vbi,
    /// `vbl`
    Vbl,
    /// `vbm`
    Vbm,
    /// `vbs`
    Vbs,
    /// `vbk`
    Vbk,
    /// `vbr`
    Vbr,
}

/// The transfer step an opcode performs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DcsRole {
    /// Open the transfer and declare name, mode and length.
    Begin,
    /// One data fragment.
    Fragment,
    /// Declare the number of fragments and the final digest.
    Finish,
    /// Abandon the transfer.
    Abort,
    /// Status/acknowledgement for a step.
    Status,
    /// Directory listing.
    List,
    /// Verify a file the device already holds.
    Verify,
}

const UNKNOWN_ROLE: &str = "vb? opcode role mapping: capture one rooted-device upload and record which token opens, fragments, finishes and aborts";

impl DcsOpcode {
    /// Every token the companion contains.
    pub const ALL: [Self; 9] = [
        Self::Vbx,
        Self::Vbb,
        Self::Vbc,
        Self::Vbi,
        Self::Vbl,
        Self::Vbm,
        Self::Vbs,
        Self::Vbk,
        Self::Vbr,
    ];

    /// ASCII token bytes.
    pub const fn token(self) -> [u8; 3] {
        match self {
            Self::Vbx => *b"vbx",
            Self::Vbb => *b"vbb",
            Self::Vbc => *b"vbc",
            Self::Vbi => *b"vbi",
            Self::Vbl => *b"vbl",
            Self::Vbm => *b"vbm",
            Self::Vbs => *b"vbs",
            Self::Vbk => *b"vbk",
            Self::Vbr => *b"vbr",
        }
    }

    /// Parse a token, rejecting anything the companion does not contain.
    pub fn from_token(token: [u8; 3]) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|opcode| opcode.token() == token)
            .ok_or(Error::Unsupported {
                what: "unrecognised DCS operation token",
            })
    }

    /// Transfer step this token performs.
    ///
    /// // FILL: name the role of each token from one captured stock upload
    /// // (`vbx` first, then the fragment token, then the closing token and its
    /// // status). Until then this is an explicit error rather than a guess.
    pub fn role(self) -> Result<DcsRole> {
        Err(Error::Unsupported { what: UNKNOWN_ROLE })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_token_round_trips() {
        for opcode in DcsOpcode::ALL {
            assert_eq!(DcsOpcode::from_token(opcode.token()), Ok(opcode));
        }
    }

    #[test]
    fn tokens_are_the_vendor_literals() {
        let tokens: Vec<[u8; 3]> = DcsOpcode::ALL.iter().map(|opcode| opcode.token()).collect();
        assert!(tokens.contains(b"vbx"));
        assert!(tokens.contains(b"vbr"));
        assert_eq!(tokens.len(), 9);
    }

    #[test]
    fn unknown_tokens_fail_closed() {
        assert!(matches!(
            DcsOpcode::from_token(*b"vbz"),
            Err(Error::Unsupported { .. })
        ));
    }

    #[test]
    fn role_is_not_guessed() {
        assert!(matches!(
            DcsOpcode::Vbx.role(),
            Err(Error::Unsupported { .. })
        ));
    }
}
