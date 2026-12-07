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
            let token = opcode.token();
            assert_eq!(token.len(), 3);
            assert_eq!(DcsOpcode::from_token(token), Ok(opcode));
        }
    }

    #[test]
    fn tokens_are_the_vendor_literals() {
        let tokens: Vec<[u8; 3]> = DcsOpcode::ALL.iter().map(|opcode| opcode.token()).collect();
        assert!(tokens.contains(b"vbx"));
        assert!(tokens.contains(b"vbr"));
        assert_eq!(tokens.len(), 9);
        // `ALL` is in `.rdata` offset order, so the first and last entries are
        // the first and last literals in the table at the top of this module.
        assert_eq!(tokens.first(), Some(b"vbx"));
        assert_eq!(tokens.last(), Some(b"vbr"));

        let mut unique = tokens.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), tokens.len());
    }

    #[test]
    fn token_bytes_stop_after_three() {
        for opcode in DcsOpcode::ALL {
            let token = opcode.token();
            let debug = opcode;
            assert_eq!(token.first(), Some(&b'v'), "{debug:?}");
            assert_eq!(token.get(1), Some(&b'b'), "{debug:?}");
            assert!(token.get(2).is_some_and(u8::is_ascii_lowercase));
            // NOTE: `token()` is a bare `[u8; 3]`. The companion holds each
            // token as a NUL-terminated string, but the terminator is not part
            // of the token: there is no fourth byte, and a caller reading the
            // literal out of `.rdata` must not include it in the array.
            assert_eq!(token.get(3), None, "{debug:?}");
        }
    }

    #[test]
    fn opcode_table_ends_after_the_ninth_token() {
        assert_eq!(DcsOpcode::ALL.len(), 9);
        assert_eq!(DcsOpcode::ALL.get(0), Some(&DcsOpcode::Vbx));
        assert_eq!(DcsOpcode::ALL.get(8), Some(&DcsOpcode::Vbr));
        // One past the end.
        assert_eq!(DcsOpcode::ALL.get(9), None);
        assert_eq!(DcsOpcode::ALL.get(DcsOpcode::ALL.len()), None);
    }

    #[test]
    fn unknown_tokens_fail_closed() {
        // NOTE: the parse failure and the unimplemented role both return
        // `Error::Unsupported`, so only the `what` text tells them apart; a
        // caller that matches the variant alone sees one bucket for both.
        let rejected = Error::Unsupported {
            what: "unrecognised DCS operation token",
        };
        // `from_token` takes `[u8; 3]`, so every case here is three bytes. The
        // shifted case is what a caller reads if it starts one byte into the
        // `vbx ` literal in `.rdata` instead of at the `v`; it must fail closed
        // rather than be trimmed or padded back into `Vbx`.
        let shifted_one_byte_late: [u8; 3] = b"vbx "[1..].try_into().expect("three bytes");
        for token in [
            *b"vbz",
            *b"vbt",
            *b"VBX",
            shifted_one_byte_late,
            *b"vb\0",
            *b"\0\0\0",
            *b"vvx",
        ] {
            assert_eq!(DcsOpcode::from_token(token), Err(rejected.clone()));
        }
    }

    #[test]
    fn role_is_unmapped_for_every_token() {
        // The role table is empty by design, so every token in `ALL` maps to the
        // same explicit error. Nothing here guesses a role.
        let unmapped = Error::Unsupported { what: UNKNOWN_ROLE };
        for opcode in DcsOpcode::ALL {
            assert_eq!(opcode.role(), Err(unmapped.clone()), "{opcode:?}");
        }
        assert!(UNKNOWN_ROLE.contains("vb?"));
    }
}
