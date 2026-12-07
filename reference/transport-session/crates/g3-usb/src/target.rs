//! Device identity and the bounds the device is allowed to consume.
//!
//! Provenance for every constant is recorded in `g3ctl/PROTOCOL.md`.

use crate::descriptor::FunctionDescriptor;
use crate::error::{Error, Result};

/// DJI USB vendor id. Literal `USB\VID_2CA3&PID_0020\` at file offset
/// `0x0025210b` (UTF-16 `.rdata`).
pub const DJI_VENDOR_ID: u16 = 0x2ca3;

/// Goggles 3 product id. Literal `USB\VID_2CA3&PID_0020\` at `0x0025210b`.
pub const GOGGLES_3_PRODUCT_ID: u16 = 0x0020;

/// DUSS function class. Literal `USB\CLASS_FF&SUBCLASS_43&PROT_01` at
/// `0x002521a3`.
pub const DUSS_INTERFACE_CLASS: u8 = 0xff;

/// DUSS function subclass. See [`DUSS_INTERFACE_CLASS`].
pub const DUSS_INTERFACE_SUBCLASS: u8 = 0x43;

/// DUSS function protocol. See [`DUSS_INTERFACE_CLASS`].
pub const DUSS_INTERFACE_PROTOCOL: u8 = 0x01;

/// Prefix of the DUSS function identity string. Literal `zv902 gl Ver.` at
/// `0x0025550b`; the vendor requires a *matched* ZV902 identity
/// (`0x00255b63`).
pub const DUSS_IDENTITY_PREFIX: &str = "zv902 gl Ver.";

/// Bound on descriptors returned by one enumeration. Vendor:
/// `DUSS function count exceeds supported bounds.` (`0x0025578b`).
pub const MAX_FUNCTION_CANDIDATES: usize = 16;

/// Bound on endpoints considered per alternate setting. Vendor:
/// `USB interface descriptors exceed supported bounds.` (`0x002556c3`).
pub const MAX_ENDPOINTS_PER_FUNCTION: usize = 4;

/// Bound on a device serial string.
pub const MAX_SERIAL_LEN: usize = 64;

/// Bound on the DUSS identity string.
pub const MAX_IDENTITY_LEN: usize = 64;

/// Largest bulk frame this client will send or accept. Vendor:
/// `bulk payload exceeds maximum` (`0x0025526b`).
///
/// // FILL: the vendor's exact ceiling is not recoverable from strings; capture
/// // the largest accepted `bulk.exchange` on a rooted Goggles 3 and pin it here.
/// // One DCS fragment plus framing must fit inside it.
pub const MAX_BULK_FRAME: usize = 16 * 1024;

/// Lowest accepted bulk timeout. Complements `invalid bulk exchange timeout`
/// (`0x00252003`).
pub const MIN_BULK_TIMEOUT_MS: u32 = 50;

/// Highest accepted bulk timeout, so a stalled device cannot pin the host.
pub const MAX_BULK_TIMEOUT_MS: u32 = 5_000;

/// Default bulk timeout.
pub const DEFAULT_BULK_TIMEOUT_MS: u32 = 1_000;

/// A specific physical device plus the interface the command role lives on.
///
/// The vendor refuses to proceed when the physical parent, configuration or
/// alternate setting changes mid-flight (`0x00255a13`, `0x00255a73`), so the
/// target is captured once and compared, never re-derived per call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceTarget {
    serial: String,
    interface_number: u8,
}

impl DeviceTarget {
    /// Capture a target from a device serial and the DUSS interface number.
    pub fn new(serial: &str, interface_number: u8) -> Result<Self> {
        if serial.is_empty() || serial.len() > MAX_SERIAL_LEN {
            return Err(Error::TargetIdentityMissing);
        }
        if !serial.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(Error::TargetIdentityMismatch);
        }
        Ok(Self {
            serial: serial.to_owned(),
            interface_number,
        })
    }

    /// Device serial used to pin the physical parent.
    pub fn serial(&self) -> &str {
        &self.serial
    }

    /// DUSS interface number that carries the command role.
    pub fn interface_number(&self) -> u8 {
        self.interface_number
    }

    /// Whether `function` is the interface this target pinned.
    ///
    /// `Discovered DUSS function does not match the requested USB interface.`
    /// (`0x00256763`) is the vendor string for the `false` case.
    pub fn matches(&self, function: &FunctionDescriptor) -> bool {
        function.interface_number() == self.interface_number && function.matches_contract()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::descriptor::Endpoint;

    fn duss_function() -> FunctionDescriptor {
        FunctionDescriptor::new(
            3,
            0,
            DUSS_INTERFACE_CLASS,
            DUSS_INTERFACE_SUBCLASS,
            DUSS_INTERFACE_PROTOCOL,
            Some("zv902 gl Ver. 1.2.3"),
            vec![
                Endpoint::new(0x01, 0x02, 512),
                Endpoint::new(0x82, 0x02, 512),
            ],
        )
        .expect("descriptor fits the supported bounds")
    }

    #[test]
    fn target_pins_interface_and_serial() {
        let target = DeviceTarget::new("1ZNBH5C0A0", 3).expect("serial is valid");
        assert!(target.matches(&duss_function()));
        assert!(!DeviceTarget::new("1ZNBH5C0A0", 4)
            .expect("serial is valid")
            .matches(&duss_function()));
    }

    #[test]
    fn serial_must_be_bounded_graphic_ascii() {
        assert!(DeviceTarget::new("", 0).is_err());
        assert!(DeviceTarget::new("has space", 0).is_err());
        let too_long = "9".repeat(MAX_SERIAL_LEN + 1);
        assert!(DeviceTarget::new(&too_long, 0).is_err());
    }
}
