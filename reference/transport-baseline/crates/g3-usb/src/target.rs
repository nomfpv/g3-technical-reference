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

/// Bound on one enumeration pass.
///
/// Host-side guard, not a device-derived number: one physical device presents
/// several interfaces, so this is deliberately larger than
/// [`MAX_FUNCTION_CANDIDATES`], which is the vendor's per-device bound on DUSS
/// functions. A backend that reports more than this fails the whole pass rather
/// than being trusted.
pub const MAX_ENUMERATED_CANDIDATES: usize = 64;

/// Bound on a device interface path.
///
/// Host-side guard. The Windows device interface path for one interface is well
/// under this in practice, but the API returns a variable-length string, so the
/// ceiling is checked and the candidate rejected rather than truncated.
pub const MAX_DEVICE_PATH_LEN: usize = 512;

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

/// Admit a candidate only if its `idVendor`/`idProduct` is the Goggles 3 pair.
///
/// This is the first identity test on every admission path: a wrong device is
/// rejected here, so no serial string is read or compared off it. Both values
/// come from the same UTF-16 literal, `USB\VID_2CA3&PID_0020\` at `0x0025210b`.
pub fn check_vendor_product(vendor: u16, product: u16) -> Result<()> {
    if vendor == DJI_VENDOR_ID && product == GOGGLES_3_PRODUCT_ID {
        Ok(())
    } else {
        Err(Error::WrongVendorProduct { vendor, product })
    }
}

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
    /// Capture a target from a candidate device's enumeration fields.
    ///
    /// `vendor`, `product`, `serial` and `interface_number` are the values the
    /// backend read for one candidate. Order is deliberate and load-bearing:
    /// the vendor/product gate runs first, so a non-target device never has an
    /// identity string read from it, then the serial, and only a target that
    /// clears both is captured.
    pub fn new(vendor: u16, product: u16, serial: &str, interface_number: u8) -> Result<Self> {
        check_vendor_product(vendor, product)?;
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
    /// Descriptor-level only; the vendor/product and serial gates ran at
    /// construction.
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
    use crate::descriptor::{select_command_role, Endpoint};

    /// One approved DUSS function: contract class/subclass/protocol plus the
    /// canonical bulk pair, so only the identity under test can fail the gate.
    fn approved_function(identity: Option<&str>) -> FunctionDescriptor {
        FunctionDescriptor::new(
            3,
            0,
            DUSS_INTERFACE_CLASS,
            DUSS_INTERFACE_SUBCLASS,
            DUSS_INTERFACE_PROTOCOL,
            identity,
            vec![
                Endpoint::new(0x01, 0x02, 512),
                Endpoint::new(0x82, 0x02, 512),
            ],
        )
        .expect("descriptor fits the supported bounds")
    }

    /// Verdict for a raw identity string, through the pure selection rule.
    fn identity_verdict(identity: Option<&str>) -> Option<Error> {
        select_command_role(&[approved_function(identity)]).err()
    }

    fn identity_of_len(len: usize) -> String {
        let pad = len.saturating_sub(DUSS_IDENTITY_PREFIX.len());
        format!("{DUSS_IDENTITY_PREFIX}{}", "x".repeat(pad))
    }

    /// Admission with the real vendor/product pair, so a serial-only test is
    /// never accidentally decided by the vendor gate.
    fn admit(serial: &str, interface_number: u8) -> Result<DeviceTarget> {
        DeviceTarget::new(
            DJI_VENDOR_ID,
            GOGGLES_3_PRODUCT_ID,
            serial,
            interface_number,
        )
    }

    // ---- wire constants this module owns ----

    #[test]
    fn usb_identity_constants_are_pinned() {
        assert_eq!(DJI_VENDOR_ID, 0x2ca3);
        assert_eq!(GOGGLES_3_PRODUCT_ID, 0x0020);
        assert_eq!(DUSS_IDENTITY_PREFIX, "zv902 gl Ver.");
        assert_eq!(DUSS_IDENTITY_PREFIX.len(), 13);
        assert_eq!(MAX_SERIAL_LEN, 64);
        assert_eq!(MAX_IDENTITY_LEN, 64);
    }

    // ---- vendor/product gate: the first identity test ----

    #[test]
    fn correct_vendor_product_is_accepted() {
        assert_eq!(
            check_vendor_product(DJI_VENDOR_ID, GOGGLES_3_PRODUCT_ID),
            Ok(())
        );
    }

    #[test]
    fn wrong_vendor_is_rejected_with_the_value_that_was_read() {
        assert_eq!(
            check_vendor_product(0x0483, GOGGLES_3_PRODUCT_ID),
            Err(Error::WrongVendorProduct {
                vendor: 0x0483,
                product: GOGGLES_3_PRODUCT_ID,
            })
        );
    }

    #[test]
    fn wrong_product_is_rejected_with_the_value_that_was_read() {
        assert_eq!(
            check_vendor_product(DJI_VENDOR_ID, 0x5740),
            Err(Error::WrongVendorProduct {
                vendor: DJI_VENDOR_ID,
                product: 0x5740,
            })
        );
    }

    #[test]
    fn wrong_vendor_and_wrong_product_are_both_reported() {
        assert_eq!(
            check_vendor_product(0x0483, 0x5740),
            Err(Error::WrongVendorProduct {
                vendor: 0x0483,
                product: 0x5740,
            })
        );
        // A swapped pair is still wrong: neither field is matched separately.
        assert_eq!(
            check_vendor_product(GOGGLES_3_PRODUCT_ID, DJI_VENDOR_ID),
            Err(Error::WrongVendorProduct {
                vendor: 0x0020,
                product: 0x2ca3,
            })
        );
    }

    #[test]
    fn wrong_vendor_product_displays_both_values_in_hex() {
        let text = Error::WrongVendorProduct {
            vendor: 0x2ca1,
            product: 0x0021,
        }
        .to_string();
        assert!(text.contains("0x2ca1"), "missing vendor in {text:?}");
        assert!(text.contains("0x0021"), "missing product in {text:?}");
    }

    #[test]
    fn vendor_gate_runs_before_the_serial_gate() {
        // Correct VID/PID, unusable serial: the serial rule decides.
        assert_eq!(admit("", 3), Err(Error::TargetIdentityMissing));
        assert_eq!(admit("has space", 3), Err(Error::TargetIdentityMismatch));

        // Wrong VID/PID, perfect serial: the vendor/product rule decides, so the
        // serial is never reached.
        assert_eq!(
            DeviceTarget::new(0x0483, GOGGLES_3_PRODUCT_ID, "1ZNBH5C0A0", 3),
            Err(Error::WrongVendorProduct {
                vendor: 0x0483,
                product: GOGGLES_3_PRODUCT_ID,
            })
        );

        // Wrong product on an otherwise unusable serial is still the vendor
        // verdict, which is only possible if the gate ran first.
        assert_eq!(
            DeviceTarget::new(DJI_VENDOR_ID, 0x5740, "", 3),
            Err(Error::WrongVendorProduct {
                vendor: DJI_VENDOR_ID,
                product: 0x5740,
            })
        );
    }

    // ---- DeviceTarget: serial gate ----

    #[test]
    fn target_pins_interface_and_serial() {
        let target = admit("1ZNBH5C0A0", 3).expect("serial is valid");
        assert_eq!(target.serial(), "1ZNBH5C0A0");
        assert_eq!(target.interface_number(), 3);
        assert!(target.matches(&approved_function(Some("zv902 gl Ver. 1.2.3"))));
        assert!(!admit("1ZNBH5C0A0", 4)
            .expect("serial is valid")
            .matches(&approved_function(Some("zv902 gl Ver. 1.2.3"))));
    }

    #[test]
    fn target_rejects_a_function_off_the_duss_contract() {
        let target = admit("1ZNBH5C0A0", 3).expect("serial is valid");
        for (class, subclass, protocol) in
            [(0x08, 0x43, 0x01), (0xff, 0x42, 0x01), (0xff, 0x43, 0x02)]
        {
            let function = FunctionDescriptor::new(
                3,
                0,
                class,
                subclass,
                protocol,
                Some("zv902 gl Ver. 1.2.3"),
                vec![
                    Endpoint::new(0x01, 0x02, 512),
                    Endpoint::new(0x82, 0x02, 512),
                ],
            )
            .expect("descriptor fits the supported bounds");
            assert!(!target.matches(&function));
        }
    }

    #[test]
    fn empty_serial_is_identity_missing() {
        assert_eq!(admit("", 0), Err(Error::TargetIdentityMissing));
    }

    #[test]
    fn serial_at_the_length_bound_is_accepted() {
        let serial = "9".repeat(MAX_SERIAL_LEN);
        let target = admit(&serial, 3).expect("64 bytes is inside the bound");
        assert_eq!(target.serial(), serial);
    }

    #[test]
    fn serial_one_byte_over_the_bound_is_identity_missing() {
        // The length gate runs before the graphic-ASCII gate and reports the
        // read-failure variant, not the mismatch variant.
        let too_long = "9".repeat(MAX_SERIAL_LEN + 1);
        assert_eq!(admit(&too_long, 0), Err(Error::TargetIdentityMissing));
    }

    #[test]
    fn serial_length_is_counted_in_bytes_not_characters() {
        // 33 x 'é' = 66 UTF-8 bytes: a 33-character string is over the bound.
        let serial = "é".repeat(33);
        assert_eq!(serial.chars().count(), 33);
        assert_eq!(serial.len(), 66);
        assert_eq!(admit(&serial, 0), Err(Error::TargetIdentityMissing));
    }

    #[test]
    fn serial_must_be_graphic_ascii() {
        for serial in [
            "has space",
            "tab\there",
            "line\nbreak",
            "del\u{7f}",
            "é",
            "\u{0}",
        ] {
            assert_eq!(
                admit(serial, 0),
                Err(Error::TargetIdentityMismatch),
                "expected {serial:?} to be rejected"
            );
        }
        // Graphic ASCII with no whitespace is the shape the vendor reports.
        let target = admit("zv902-Ver_1.2.3", 0).expect("graphic ascii");
        assert_eq!(target.serial(), "zv902-Ver_1.2.3");
    }

    // ---- identity verdict: the pure rule ----

    #[test]
    fn matching_prefix_is_accepted() {
        assert_eq!(identity_verdict(Some("zv902 gl Ver. 1.2.3")), None);
        // The bare prefix with no version tail still passes the prefix rule.
        assert_eq!(identity_verdict(Some(DUSS_IDENTITY_PREFIX)), None);
    }

    #[test]
    fn wrong_prefix_is_identity_mismatch() {
        assert_eq!(
            identity_verdict(Some("zx999 gl Ver. 4")),
            Some(Error::TargetIdentityMismatch)
        );
    }

    #[test]
    fn empty_identity_is_identity_mismatch() {
        assert_eq!(
            identity_verdict(Some("")),
            Some(Error::TargetIdentityMismatch)
        );
    }

    #[test]
    fn identity_that_merely_contains_the_prefix_is_rejected() {
        for identity in [
            "xzv902 gl Ver. 1.2.3",
            " zv902 gl Ver. 1.2.3",
            "device: zv902 gl Ver. 1.2.3",
        ] {
            assert_eq!(
                identity_verdict(Some(identity)),
                Some(Error::TargetIdentityMismatch),
                "expected {identity:?} to be rejected"
            );
        }
    }

    #[test]
    fn prefix_match_is_case_sensitive() {
        for identity in [
            "ZV902 gl Ver. 1.2.3",
            "zv902 GL Ver. 1.2.3",
            "Zv902 gl ver. 1.2.3",
        ] {
            assert_eq!(
                identity_verdict(Some(identity)),
                Some(Error::TargetIdentityMismatch),
                "expected {identity:?} to be rejected"
            );
        }
    }

    #[test]
    fn missing_identity_is_identity_missing_not_mismatch() {
        assert_eq!(identity_verdict(None), Some(Error::TargetIdentityMissing));
    }

    #[test]
    fn identity_at_the_length_bound_is_accepted() {
        let identity = identity_of_len(MAX_IDENTITY_LEN);
        assert_eq!(identity.len(), MAX_IDENTITY_LEN);
        assert_eq!(identity_verdict(Some(&identity)), None);
    }

    #[test]
    fn identity_over_the_length_bound_is_rejected_at_construction() {
        // The bound is enforced when the descriptor is built, so the identity
        // never reaches the prefix rule.
        let identity = identity_of_len(MAX_IDENTITY_LEN + 1);
        assert_eq!(
            FunctionDescriptor::new(
                3,
                0,
                DUSS_INTERFACE_CLASS,
                DUSS_INTERFACE_SUBCLASS,
                DUSS_INTERFACE_PROTOCOL,
                Some(&identity),
                vec![
                    Endpoint::new(0x01, 0x02, 512),
                    Endpoint::new(0x82, 0x02, 512),
                ],
            ),
            Err(Error::TargetIdentityMismatch)
        );
    }
}
