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
}
