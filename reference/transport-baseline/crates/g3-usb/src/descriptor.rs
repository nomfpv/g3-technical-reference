//! Descriptor model and the DUSS command-role selection rules.
//!
//! The model is deliberately backend-free: a later libusb lane fills it from
//! real descriptors, and the selection rules below are unit-tested without a
//! device. Every rule has a matching vendor error string, cited at the error.

use crate::error::{Error, Result};
use crate::target::{
    DUSS_IDENTITY_PREFIX, DUSS_INTERFACE_CLASS, DUSS_INTERFACE_PROTOCOL, DUSS_INTERFACE_SUBCLASS,
    MAX_ENDPOINTS_PER_FUNCTION, MAX_FUNCTION_CANDIDATES, MAX_IDENTITY_LEN,
};

/// Bulk transfer `bmAttributes` value (USB 2.0, table 9-13).
pub const ENDPOINT_ATTRIBUTE_BULK: u8 = 0x02;

/// One endpoint descriptor, reduced to the fields the selection rules use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Endpoint {
    address: u8,
    attributes: u8,
    max_packet_size: u16,
}

impl Endpoint {
    /// Build an endpoint descriptor.
    pub const fn new(address: u8, attributes: u8, max_packet_size: u16) -> Self {
        Self {
            address,
            attributes,
            max_packet_size,
        }
    }

    /// `bEndpointAddress` as reported by the device.
    pub const fn address(&self) -> u8 {
        self.address
    }

    /// `bmAttributes` as reported by the device.
    pub const fn attributes(&self) -> u8 {
        self.attributes
    }

    /// `wMaxPacketSize` as reported by the device.
    pub const fn max_packet_size(&self) -> u16 {
        self.max_packet_size
    }

    /// Whether this is a bulk endpoint.
    pub const fn is_bulk(&self) -> bool {
        self.attributes & 0x03 == ENDPOINT_ATTRIBUTE_BULK
    }

    /// Whether this is a device-to-host (IN) endpoint.
    pub const fn is_in(&self) -> bool {
        self.address & 0x80 == 0x80
    }
}

/// One DUSS function (one alternate setting of one interface).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionDescriptor {
    interface_number: u8,
    alternate_setting: u8,
    class: u8,
    subclass: u8,
    protocol: u8,
    identity: Option<String>,
    endpoints: Vec<Endpoint>,
}

impl FunctionDescriptor {
    /// Build a descriptor, rejecting one the device must not be able to make us
    /// allocate for.
    pub fn new(
        interface_number: u8,
        alternate_setting: u8,
        class: u8,
        subclass: u8,
        protocol: u8,
        identity: Option<&str>,
        endpoints: Vec<Endpoint>,
    ) -> Result<Self> {
        if endpoints.len() > MAX_ENDPOINTS_PER_FUNCTION {
            return Err(Error::DescriptorIncomplete);
        }
        if let Some(identity) = identity {
            if identity.len() > MAX_IDENTITY_LEN {
                return Err(Error::TargetIdentityMismatch);
            }
        }
        Ok(Self {
            interface_number,
            alternate_setting,
            class,
            subclass,
            protocol,
            identity: identity.map(str::to_owned),
            endpoints,
        })
    }

    /// Interface number of this function.
    pub const fn interface_number(&self) -> u8 {
        self.interface_number
    }

    /// Alternate setting of this function.
    pub const fn alternate_setting(&self) -> u8 {
        self.alternate_setting
    }

    /// `bInterfaceClass`.
    pub const fn class(&self) -> u8 {
        self.class
    }

    /// `bInterfaceSubClass`.
    pub const fn subclass(&self) -> u8 {
        self.subclass
    }

    /// `bInterfaceProtocol`.
    pub const fn protocol(&self) -> u8 {
        self.protocol
    }

    /// DUSS identity string, when the function exposed one.
    pub fn identity(&self) -> Option<&str> {
        self.identity.as_deref()
    }

    /// Endpoints of this alternate setting.
    pub fn endpoints(&self) -> &[Endpoint] {
        &self.endpoints
    }

    /// `DUSS USB descriptor does not match the approved function contract`
    /// (`0x002553c3`) is the vendor error for a `false` result.
    pub const fn matches_contract(&self) -> bool {
        self.class == DUSS_INTERFACE_CLASS
            && self.subclass == DUSS_INTERFACE_SUBCLASS
            && self.protocol == DUSS_INTERFACE_PROTOCOL
    }

    /// The single (OUT, IN) bulk pair this function must expose.
    ///
    /// Vendor rules: `DUSS USB requires one bulk input and one bulk output`
    /// (`0x00255473`), `DUSS USB endpoint direction is ambiguous`
    /// (`0x00255443`), `DUSS USB endpoints are not a supported bulk pair`
    /// (`0x0025540b`).
    pub fn bulk_pair(&self) -> Result<(Endpoint, Endpoint)> {
        let bulk: Vec<Endpoint> = self
            .endpoints
            .iter()
            .copied()
            .filter(Endpoint::is_bulk)
            .collect();
        if bulk.len() != 2 {
            return Err(Error::EndpointPairInvalid {
                interface_number: self.interface_number,
            });
        }
        let out = bulk.iter().find(|endpoint| !endpoint.is_in());
        let in_ = bulk.iter().find(|endpoint| endpoint.is_in());
        match (out, in_) {
            (Some(out), Some(in_)) => Ok((*out, *in_)),
            _ => Err(Error::EndpointDirectionAmbiguous {
                interface_number: self.interface_number,
            }),
        }
    }
}

/// Pick the one function that carries the command role.
///
/// This is the vendor's "command-role discovery" gate: exactly one approved
/// DUSS function, matched identity, one bulk pair. Any other shape fails closed.
pub fn select_command_role(functions: &[FunctionDescriptor]) -> Result<&FunctionDescriptor> {
    if functions.len() > MAX_FUNCTION_CANDIDATES {
        return Err(Error::FunctionCountExceeded {
            count: functions.len(),
        });
    }

    let mut approved = functions
        .iter()
        .filter(|function| function.matches_contract());
    let candidate = approved.next().ok_or(Error::FunctionNotFound)?;
    let remaining = approved.count();
    if remaining > 0 {
        return Err(Error::TargetAmbiguous {
            function_count: remaining + 1,
        });
    }

    let identity = candidate.identity().ok_or(Error::TargetIdentityMissing)?;
    if !identity.starts_with(DUSS_IDENTITY_PREFIX) {
        return Err(Error::TargetIdentityMismatch);
    }

    candidate.bulk_pair()?;
    Ok(candidate)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn function(interface_number: u8, class: u8, identity: Option<&str>) -> FunctionDescriptor {
        FunctionDescriptor::new(
            interface_number,
            0,
            class,
            0x43,
            0x01,
            identity,
            vec![
                Endpoint::new(0x01, 0x02, 512),
                Endpoint::new(0x82, 0x02, 512),
            ],
        )
        .expect("descriptor fits the supported bounds")
    }

    #[test]
    fn selects_the_only_approved_function() {
        let functions = vec![
            function(0, 0x08, None),
            function(3, 0xff, Some("zv902 gl Ver. 4")),
        ];
        let selected = select_command_role(&functions).expect("one approved DUSS function");
        assert_eq!(selected.interface_number(), 3);
    }

    #[test]
    fn rejects_two_approved_functions() {
        let functions = vec![
            function(3, 0xff, Some("zv902 gl Ver. 4")),
            function(4, 0xff, Some("zv902 gl Ver. 4")),
        ];
        assert_eq!(
            select_command_role(&functions),
            Err(Error::TargetAmbiguous { function_count: 2 })
        );
    }

    #[test]
    fn rejects_missing_identity_and_wrong_identity() {
        let missing = vec![function(3, 0xff, None)];
        assert_eq!(
            select_command_role(&missing),
            Err(Error::TargetIdentityMissing)
        );

        let wrong = vec![function(3, 0xff, Some("zx999 gl Ver. 4"))];
        assert_eq!(
            select_command_role(&wrong),
            Err(Error::TargetIdentityMismatch)
        );
    }

    #[test]
    fn rejects_no_approved_function() {
        let functions = vec![function(0, 0x03, Some("zv902 gl Ver. 4"))];
        assert_eq!(
            select_command_role(&functions),
            Err(Error::FunctionNotFound)
        );
    }

    #[test]
    fn rejects_two_endpoints_in_the_same_direction() {
        let descriptor = FunctionDescriptor::new(
            3,
            0,
            0xff,
            0x43,
            0x01,
            Some("zv902 gl Ver. 4"),
            vec![
                Endpoint::new(0x01, 0x02, 512),
                Endpoint::new(0x02, 0x02, 512),
            ],
        )
        .expect("descriptor fits the supported bounds");
        assert_eq!(
            descriptor.bulk_pair(),
            Err(Error::EndpointDirectionAmbiguous {
                interface_number: 3
            })
        );
    }

    #[test]
    fn rejects_a_single_bulk_endpoint() {
        let descriptor = FunctionDescriptor::new(
            3,
            0,
            0xff,
            0x43,
            0x01,
            Some("zv902 gl Ver. 4"),
            vec![
                Endpoint::new(0x01, 0x02, 512),
                Endpoint::new(0x82, 0x03, 64),
            ],
        )
        .expect("descriptor fits the supported bounds");
        assert_eq!(
            descriptor.bulk_pair(),
            Err(Error::EndpointPairInvalid {
                interface_number: 3
            })
        );
    }

    #[test]
    fn rejects_oversized_endpoint_sets() {
        let endpoints = vec![Endpoint::new(0x01, 0x02, 512); MAX_ENDPOINTS_PER_FUNCTION + 1];
        let built = FunctionDescriptor::new(3, 0, 0xff, 0x43, 0x01, None, endpoints);
        assert_eq!(built, Err(Error::DescriptorIncomplete));
    }

    #[test]
    fn accepts_the_largest_supported_endpoint_set() {
        let endpoints = vec![Endpoint::new(0x01, 0x02, 512); MAX_ENDPOINTS_PER_FUNCTION];
        let built = FunctionDescriptor::new(3, 0, 0xff, 0x43, 0x01, None, endpoints);
        assert_eq!(
            built.map(|descriptor| descriptor.endpoints().len()),
            Ok(MAX_ENDPOINTS_PER_FUNCTION)
        );
    }

    #[test]
    fn rejects_oversized_identity() {
        let identity = "zv902 gl Ver. ".to_string() + &"x".repeat(MAX_IDENTITY_LEN);
        assert!(identity.len() > MAX_IDENTITY_LEN);
        let built = FunctionDescriptor::new(3, 0, 0xff, 0x43, 0x01, Some(&identity), Vec::new());
        assert_eq!(built, Err(Error::TargetIdentityMismatch));
    }

    #[test]
    fn accepts_the_longest_supported_identity() {
        let identity = "x".repeat(MAX_IDENTITY_LEN);
        let built = FunctionDescriptor::new(3, 0, 0xff, 0x43, 0x01, Some(&identity), Vec::new());
        assert_eq!(
            built.map(|descriptor| descriptor.identity().map(str::len)),
            Ok(Some(MAX_IDENTITY_LEN))
        );
    }

    #[test]
    fn endpoint_construction_is_infallible_and_round_trips() {
        // `Endpoint::new` is a const constructor: it validates nothing and must
        // not, so the vendor's endpoint rules stay in one place (`bulk_pair`).
        let endpoint = Endpoint::new(0x82, 0x02, 512);
        assert_eq!(endpoint.address(), 0x82);
        assert_eq!(endpoint.attributes(), 0x02);
        assert_eq!(endpoint.max_packet_size(), 512);
        assert!(endpoint.is_bulk());
        assert!(endpoint.is_in());

        let zeroed = Endpoint::new(0x00, 0x00, 0x0000);
        assert_eq!(zeroed.address(), 0x00);
        assert_eq!(zeroed.attributes(), 0x00);
        assert_eq!(zeroed.max_packet_size(), 0x0000);
        assert!(!zeroed.is_bulk());
        assert!(!zeroed.is_in());
    }

    #[test]
    fn endpoint_bulk_and_direction_bits() {
        // `is_bulk` masks the low transfer-type bits; the high reserved bits are
        // ignored, so a device that sets them still reports as bulk.
        for attributes in [0x02u8, 0x82, 0xc2, 0xfe] {
            assert!(Endpoint::new(0x01, attributes, 512).is_bulk(), "{attributes:#04x}");
        }
        for attributes in [0x00u8, 0x01, 0x03, 0x80, 0x81] {
            assert!(!Endpoint::new(0x01, attributes, 512).is_bulk(), "{attributes:#04x}");
        }

        // `is_in` tests only bit 7 of `bEndpointAddress`.
        assert!(Endpoint::new(0x80, 0x02, 512).is_in());
        assert!(Endpoint::new(0xff, 0x02, 512).is_in());
        assert!(!Endpoint::new(0x00, 0x02, 512).is_in());
        assert!(!Endpoint::new(0x7f, 0x02, 512).is_in());
    }

    #[test]
    fn rejects_a_function_with_no_bulk_endpoints() {
        let descriptor = FunctionDescriptor::new(
            3,
            0,
            0xff,
            0x43,
            0x01,
            Some("zv902 gl Ver. 4"),
            vec![
                Endpoint::new(0x81, 0x03, 64),
                Endpoint::new(0x02, 0x03, 64),
            ],
        )
        .expect("descriptor fits the supported bounds");
        assert_eq!(
            descriptor.bulk_pair(),
            Err(Error::EndpointPairInvalid {
                interface_number: 3
            })
        );
    }

    #[test]
    fn rejects_more_than_one_bulk_pair() {
        let descriptor = FunctionDescriptor::new(
            3,
            0,
            0xff,
            0x43,
            0x01,
            Some("zv902 gl Ver. 4"),
            vec![
                Endpoint::new(0x01, 0x02, 512),
                Endpoint::new(0x82, 0x02, 512),
                Endpoint::new(0x84, 0x02, 512),
            ],
        )
        .expect("descriptor fits the supported bounds");
        assert_eq!(
            descriptor.bulk_pair(),
            Err(Error::EndpointPairInvalid {
                interface_number: 3
            })
        );
    }

    #[test]
    fn returns_the_out_and_in_bulk_pair_verbatim() {
        // The IN endpoint is listed first on purpose: selection is by direction
        // bit, not by position in the alternate setting.
        let descriptor = FunctionDescriptor::new(
            7,
            1,
            0xff,
            0x43,
            0x01,
            Some("zv902 gl Ver. 4"),
            vec![
                Endpoint::new(0x88, 0x02, 512),
                Endpoint::new(0x07, 0x02, 512),
            ],
        )
        .expect("descriptor fits the supported bounds");
        let (out, in_) = descriptor.bulk_pair().expect("one bulk pair");
        assert_eq!(out.address(), 0x07);
        assert_eq!(in_.address(), 0x88);
    }

    #[test]
    fn matches_contract_requires_all_three_triplets() {
        let approved = FunctionDescriptor::new(3, 0, 0xff, 0x43, 0x01, None, Vec::new())
            .expect("descriptor fits the supported bounds");
        assert!(approved.matches_contract());

        for (class, subclass, protocol) in [(0xfeu8, 0x43u8, 0x01u8), (0xff, 0x42, 0x01), (0xff, 0x43, 0x00)] {
            let other = FunctionDescriptor::new(3, 0, class, subclass, protocol, None, Vec::new())
                .expect("descriptor fits the supported bounds");
            assert!(
                !other.matches_contract(),
                "{class:#04x}/{subclass:#04x}/{protocol:#04x} must not match"
            );
        }
    }

    #[test]
    fn rejects_more_function_candidates_than_the_supported_bound() {
        let count = MAX_FUNCTION_CANDIDATES + 1;
        let functions: Vec<FunctionDescriptor> = (0..count as u8)
            .map(|interface_number| function(interface_number, 0x08, None))
            .collect();
        assert_eq!(
            select_command_role(&functions),
            Err(Error::FunctionCountExceeded { count })
        );
    }

    #[test]
    fn accepts_exactly_the_supported_function_count() {
        let mut functions: Vec<FunctionDescriptor> = (0..MAX_FUNCTION_CANDIDATES as u8)
            .map(|interface_number| function(interface_number, 0x08, None))
            .collect();
        functions[MAX_FUNCTION_CANDIDATES - 1] = function(9, 0xff, Some("zv902 gl Ver. 4"));
        let selected = select_command_role(&functions).expect("count is at the bound");
        assert_eq!(selected.interface_number(), 9);
    }

    #[test]
    fn propagates_a_bulk_pair_failure_from_the_selected_function() {
        let broken = FunctionDescriptor::new(
            3,
            0,
            0xff,
            0x43,
            0x01,
            Some("zv902 gl Ver. 4"),
            vec![Endpoint::new(0x81, 0x03, 64)],
        )
        .expect("descriptor fits the supported bounds");
        let functions = vec![broken];
        assert_eq!(
            select_command_role(&functions),
            Err(Error::EndpointPairInvalid {
                interface_number: 3
            })
        );
    }

    #[test]
    fn rejects_an_empty_function_list() {
        assert_eq!(select_command_role(&[]), Err(Error::FunctionNotFound));
    }

    #[test]
    fn ambiguity_count_reports_every_matching_function() {
        let functions = vec![
            function(3, 0xff, Some("zv902 gl Ver. 4")),
            function(4, 0xff, Some("zv902 gl Ver. 4")),
            function(5, 0xff, Some("zv902 gl Ver. 4")),
        ];
        assert_eq!(
            select_command_role(&functions),
            Err(Error::TargetAmbiguous { function_count: 3 })
        );
    }
}
