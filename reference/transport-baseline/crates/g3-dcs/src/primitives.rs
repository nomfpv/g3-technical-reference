//! The vendor's own operation names, used verbatim as the seam vocabulary.
//!
//! One NUL-terminated `.rdata` run holds the whole list, first byte at file
//! offset `0x00209dee`, last byte before the terminator at `0x00209eaa`:
//!
//! ```text
//! usb.bind usb.release bulk.open bulk.exchange bulk.close duml.send
//! stock.stage.begin stock.stage.commit stock.stage.abort stock.read
//! stock.discard stock.stage.small stock.bootstrap.launch stock.identity
//! ```
//!
//! The implementation split follows these names rather than around them:
//! `usb.*` and `bulk.*` live in `g3-usb`, `duml.send` in `g3-duml`,
//! `stock.*` and `stock.read` in this crate. None of them is implemented
//! against a device yet; [`Primitive`] exists so the naming stays stable.

use crate::error::{Error, Result};

/// One vendor operation name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Primitive {
    /// `usb.bind`
    UsbBind,
    /// `usb.release`
    UsbRelease,
    /// `bulk.open`
    BulkOpen,
    /// `bulk.exchange`
    BulkExchange,
    /// `bulk.close`
    BulkClose,
    /// `duml.send`
    DumlSend,
    /// `stock.stage.begin`
    StockStageBegin,
    /// `stock.stage.commit`
    StockStageCommit,
    /// `stock.stage.abort`
    StockStageAbort,
    /// `stock.read`
    StockRead,
    /// `stock.discard`
    StockDiscard,
    /// `stock.stage.small`
    StockStageSmall,
    /// `stock.bootstrap.launch`
    StockBootstrapLaunch,
    /// `stock.identity`
    StockIdentity,
}

impl Primitive {
    /// Every name, in the order it appears in the binary.
    pub const ALL: [Self; 14] = [
        Self::UsbBind,
        Self::UsbRelease,
        Self::BulkOpen,
        Self::BulkExchange,
        Self::BulkClose,
        Self::DumlSend,
        Self::StockStageBegin,
        Self::StockStageCommit,
        Self::StockStageAbort,
        Self::StockRead,
        Self::StockDiscard,
        Self::StockStageSmall,
        Self::StockBootstrapLaunch,
        Self::StockIdentity,
    ];

    /// The name, exactly as the companion spells it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UsbBind => "usb.bind",
            Self::UsbRelease => "usb.release",
            Self::BulkOpen => "bulk.open",
            Self::BulkExchange => "bulk.exchange",
            Self::BulkClose => "bulk.close",
            Self::DumlSend => "duml.send",
            Self::StockStageBegin => "stock.stage.begin",
            Self::StockStageCommit => "stock.stage.commit",
            Self::StockStageAbort => "stock.stage.abort",
            Self::StockRead => "stock.read",
            Self::StockDiscard => "stock.discard",
            Self::StockStageSmall => "stock.stage.small",
            Self::StockBootstrapLaunch => "stock.bootstrap.launch",
            Self::StockIdentity => "stock.identity",
        }
    }
}

impl std::str::FromStr for Primitive {
    type Err = Error;

    /// Resolve a name, rejecting anything outside the vendor's set.
    fn from_str(name: &str) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|primitive| primitive.as_str() == name)
            .ok_or(Error::Unsupported {
                what: "operation name is not one of the vendor primitives",
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for primitive in Primitive::ALL {
            assert_eq!(primitive.as_str().parse::<Primitive>(), Ok(primitive));
        }
    }

    #[test]
    fn concatenated_run_length_matches_the_binary() {
        // The run in `.rdata` is 188 bytes (`0x00209eaa - 0x00209dee`).
        let total: usize = Primitive::ALL
            .iter()
            .map(|primitive| primitive.as_str().len())
            .sum();
        assert_eq!(total, 188);
    }

    #[test]
    fn unknown_names_fail_closed() {
        assert!(matches!(
            "usb.exploit".parse::<Primitive>(),
            Err(Error::Unsupported { .. })
        ));
    }
}
