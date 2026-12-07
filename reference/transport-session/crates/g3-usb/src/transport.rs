//! The transport seam, named after the vendor's own primitives.
//!
//! Vendor primitive names, literal in one `.rdata` run at `0x00209c73`:
//! `usb.bind usb.release bulk.open bulk.exchange bulk.close`. This module keeps
//! that vocabulary so a later libusb lane can implement one trait rather than
//! re-shaping the protocol layers.
//!
//! This build ships no native USB binding. [`Unavailable`] is the honest
//! implementation: it returns [`Error::Unsupported`] for every primitive and
//! never reports a phantom success. The vendor companion reaches libusb-win32
//! through `libusb0.dll` (`usb_init`, `usb_find_busses`, `usb_open`,
//! `usb_claim_interface`, `usb_bulk_read`, `usb_bulk_write`; import table at
//! `0x002a597d`-`0x002a59c7`), which is the exact surface a backend must wrap.

use crate::bulk::{check_request, check_response, BulkStatus};
use crate::descriptor::FunctionDescriptor;
use crate::error::{Error, Result};
use crate::target::{DeviceTarget, MAX_BULK_FRAME, MAX_BULK_TIMEOUT_MS, MIN_BULK_TIMEOUT_MS};

/// One enumerated candidate: its descriptors plus the serial of its physical
/// parent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    function: FunctionDescriptor,
    serial: Option<String>,
}

impl DeviceInfo {
    /// Build an enumeration result.
    pub fn new(function: FunctionDescriptor, serial: Option<String>) -> Self {
        Self { function, serial }
    }

    /// Descriptors of the candidate function.
    pub fn function(&self) -> &FunctionDescriptor {
        &self.function
    }

    /// Serial of the physical parent, when the platform exposed one.
    pub fn serial(&self) -> Option<&str> {
        self.serial.as_deref()
    }
}

/// A claimed interface plus the state of its bulk channel.
///
/// Only a backend constructs these; the protocol layers only read them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoundInterface {
    interface_number: u8,
    claimed: bool,
    bulk_open: bool,
}

impl BoundInterface {
    /// Record a successful `usb.bind` claim.
    pub const fn new(interface_number: u8) -> Self {
        Self {
            interface_number,
            claimed: true,
            bulk_open: false,
        }
    }

    /// Interface number that was claimed.
    pub const fn interface_number(&self) -> u8 {
        self.interface_number
    }

    /// Whether `usb.bind` reported success and `usb.release` has not run.
    pub const fn is_claimed(&self) -> bool {
        self.claimed
    }

    /// Whether `bulk.open` reported success.
    pub const fn is_bulk_open(&self) -> bool {
        self.bulk_open
    }

    fn mark_bulk_open(&mut self) {
        self.bulk_open = true;
    }

    fn mark_released(&mut self) {
        self.claimed = false;
        self.bulk_open = false;
    }
}

/// The device-side primitives, one method per vendor name.
///
/// Implementations must be bounded: no method may loop on a device-supplied
/// length, and every method must return rather than block past `timeout_ms`.
pub trait UsbBus {
    /// Enumerate candidate DUSS functions. Vendor: `usb.bind` follows this.
    fn enumerate(&mut self) -> Result<Vec<DeviceInfo>>;

    /// `usb.bind`: claim the target's interface. Vendor error when the
    /// interface is taken: `managed USB bulk interface is busy`
    /// (`0x00256703`).
    fn bind(&mut self, target: &DeviceTarget) -> Result<BoundInterface>;

    /// `usb.release`: release the claimed interface.
    fn release(&mut self, interface: BoundInterface) -> Result<()>;

    /// `bulk.open`: open the bulk channel on the claimed interface.
    fn bulk_open(&mut self, interface: &mut BoundInterface) -> Result<()>;

    /// `bulk.exchange`: write `request`, read at most `response.len()` bytes,
    /// return the number of bytes read.
    fn bulk_exchange(
        &mut self,
        interface: &mut BoundInterface,
        request: &[u8],
        response: &mut [u8],
        timeout_ms: u32,
    ) -> Result<usize>;
}

/// Backend that no build provides yet.
///
/// // FILL: replace with a `libusb0` backend that implements `usb_init`,
/// // `usb_find_busses`, `usb_find_devices`, `usb_open`, `usb_claim_interface`,
/// // `usb_bulk_read`, `usb_bulk_write`, `usb_release_interface`, `usb_close`.
/// // `usb_get_descriptor`/`usb_get_string` supply the identity string the
/// // command-role gate needs. Capture from a rooted Goggles 3: the device
/// // descriptor, the DUSS function descriptor, the identity string, and the
/// // bulk pair's `wMaxPacketSize`.
#[derive(Debug, Default, Clone, Copy)]
pub struct Unavailable;

const NO_BACKEND: &str = "libusb0 backend: no native USB binding is compiled into this build";

impl UsbBus for Unavailable {
    fn enumerate(&mut self) -> Result<Vec<DeviceInfo>> {
        Err(Error::Unsupported { what: NO_BACKEND })
    }

    fn bind(&mut self, _target: &DeviceTarget) -> Result<BoundInterface> {
        Err(Error::Unsupported { what: NO_BACKEND })
    }

    fn release(&mut self, _interface: BoundInterface) -> Result<()> {
        Err(Error::Unsupported { what: NO_BACKEND })
    }

    fn bulk_open(&mut self, _interface: &mut BoundInterface) -> Result<()> {
        Err(Error::Unsupported { what: NO_BACKEND })
    }

    fn bulk_exchange(
        &mut self,
        _interface: &mut BoundInterface,
        _request: &[u8],
        _response: &mut [u8],
        _timeout_ms: u32,
    ) -> Result<usize> {
        Err(Error::Unsupported { what: NO_BACKEND })
    }
}

/// Outcome of one `bulk.exchange`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BulkReply {
    request_id: u16,
    status: BulkStatus,
    written: usize,
}

impl BulkReply {
    /// Client-side id of the request, for correlation with a later capture.
    pub const fn request_id(&self) -> u16 {
        self.request_id
    }

    /// Device status of the exchange.
    pub const fn status(&self) -> BulkStatus {
        self.status
    }

    /// Bytes the device wrote into the caller's response buffer.
    pub const fn written(&self) -> usize {
        self.written
    }
}

/// An owned `usb.bind` + `bulk.open` pair with bounded exchanges.
///
/// Dropping the value without calling [`BulkChannel::release`] leaks the claim
/// in the backend; callers are expected to release explicitly, which is why the
/// CLI calls it before returning any error.
#[derive(Debug)]
pub struct BulkChannel<'a, B: UsbBus> {
    bus: &'a mut B,
    interface: BoundInterface,
    next_request_id: u16,
    timeout_ms: u32,
}

impl<'a, B: UsbBus> BulkChannel<'a, B> {
    /// `usb.bind` then `bulk.open`. On a failed `bulk.open` the claim is
    /// released before the error is returned, so a failed open never leaves the
    /// device claimed.
    pub fn open(bus: &'a mut B, target: &DeviceTarget, timeout_ms: u32) -> Result<Self> {
        validate_timeout(timeout_ms)?;
        let mut interface = bus.bind(target)?;
        if let Err(error) = bus.bulk_open(&mut interface) {
            let _ = bus.release(interface);
            return Err(error);
        }
        interface.mark_bulk_open();
        Ok(Self {
            bus,
            interface,
            next_request_id: 0,
            timeout_ms,
        })
    }

    /// One bounded request/response exchange.
    pub fn exchange(&mut self, request: &[u8], response: &mut [u8]) -> Result<BulkReply> {
        check_request(request.len())?;
        if response.len() > MAX_BULK_FRAME {
            return Err(Error::BulkResponseTooLong {
                len: response.len(),
                max: MAX_BULK_FRAME,
            });
        }
        let request_id = self.next_request_id;
        self.next_request_id = self.next_request_id.wrapping_add(1);

        let read =
            self.bus
                .bulk_exchange(&mut self.interface, request, response, self.timeout_ms)?;
        let written = check_response(read, response.len())?;
        let status = BulkStatus::from_byte(response[0])?;
        Ok(BulkReply {
            request_id,
            status,
            written,
        })
    }

    /// `usb.release`. Consumes the channel so a released claim cannot be used.
    pub fn release(mut self) -> Result<()> {
        let interface = self.interface;
        self.interface.mark_released();
        self.bus.release(interface)
    }

    /// The claim this channel holds.
    pub const fn interface(&self) -> BoundInterface {
        self.interface
    }
}

/// Reject a timeout outside the supported window.
pub fn validate_timeout(timeout_ms: u32) -> Result<()> {
    if !(MIN_BULK_TIMEOUT_MS..=MAX_BULK_TIMEOUT_MS).contains(&timeout_ms) {
        return Err(Error::InvalidTimeout { timeout_ms });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::descriptor::Endpoint;
    use crate::target::{DUSS_INTERFACE_CLASS, DUSS_INTERFACE_PROTOCOL, DUSS_INTERFACE_SUBCLASS};

    /// In-memory bus used to exercise the bounded channel logic without a
    /// device. It never touches the host USB stack.
    struct FakeBus {
        response: Vec<u8>,
        released: usize,
        last_request: Vec<u8>,
        claimed: bool,
    }

    impl FakeBus {
        fn new(response: Vec<u8>) -> Self {
            Self {
                response,
                released: 0,
                last_request: Vec::new(),
                claimed: false,
            }
        }
    }

    fn target() -> DeviceTarget {
        DeviceTarget::new("1ZNBH5C0A0", 3).expect("serial is valid")
    }

    impl UsbBus for FakeBus {
        fn enumerate(&mut self) -> Result<Vec<DeviceInfo>> {
            let function = FunctionDescriptor::new(
                3,
                0,
                DUSS_INTERFACE_CLASS,
                DUSS_INTERFACE_SUBCLASS,
                DUSS_INTERFACE_PROTOCOL,
                Some("zv902 gl Ver. 4"),
                vec![
                    Endpoint::new(0x01, 0x02, 512),
                    Endpoint::new(0x82, 0x02, 512),
                ],
            )?;
            Ok(vec![DeviceInfo::new(
                function,
                Some("1ZNBH5C0A0".to_owned()),
            )])
        }

        fn bind(&mut self, _target: &DeviceTarget) -> Result<BoundInterface> {
            self.claimed = true;
            Ok(BoundInterface::new(3))
        }

        fn release(&mut self, interface: BoundInterface) -> Result<()> {
            assert!(interface.is_claimed());
            self.claimed = false;
            self.released += 1;
            Ok(())
        }

        fn bulk_open(&mut self, interface: &mut BoundInterface) -> Result<()> {
            interface.mark_bulk_open();
            Ok(())
        }

        fn bulk_exchange(
            &mut self,
            _interface: &mut BoundInterface,
            request: &[u8],
            response: &mut [u8],
            _timeout_ms: u32,
        ) -> Result<usize> {
            self.last_request = request.to_vec();
            let len = self.response.len().min(response.len());
            response[..len].copy_from_slice(&self.response[..len]);
            Ok(len)
        }
    }

    #[test]
    fn exchange_returns_bounded_reply_and_releases() {
        let mut bus = FakeBus::new(vec![0x00, 0xaa, 0xbb]);
        let mut response = [0u8; 64];
        {
            let mut channel = BulkChannel::open(&mut bus, &target(), 500).expect("fake bus binds");
            let reply = channel
                .exchange(&[0x01, 0x02], &mut response)
                .expect("status byte is accepted");
            assert_eq!(reply.status(), BulkStatus::Ok);
            assert_eq!(reply.written(), 3);
            assert_eq!(reply.request_id(), 0);
            assert_eq!(channel.interface().interface_number(), 3);
            channel.release().expect("fake bus releases");
        }
        assert_eq!(bus.released, 1);
        assert!(!bus.claimed);
        assert_eq!(bus.last_request, vec![0x01, 0x02]);
    }

    #[test]
    fn rejected_status_fails_closed() {
        let mut bus = FakeBus::new(vec![0x09]);
        let mut response = [0u8; 8];
        let mut channel = BulkChannel::open(&mut bus, &target(), 500).expect("fake bus binds");
        assert_eq!(
            channel.exchange(&[0x01], &mut response),
            Err(Error::BulkStatusRejected { status: 0x09 })
        );
    }

    #[test]
    fn empty_request_and_oversized_buffer_are_rejected() {
        let mut bus = FakeBus::new(vec![0x00]);
        let mut response = [0u8; 8];
        let mut channel = BulkChannel::open(&mut bus, &target(), 500).expect("fake bus binds");
        assert_eq!(
            channel.exchange(&[], &mut response),
            Err(Error::EmptyRequest)
        );

        let mut big = vec![0u8; MAX_BULK_FRAME + 1];
        assert_eq!(
            channel.exchange(&[0x01], &mut big),
            Err(Error::BulkResponseTooLong {
                len: MAX_BULK_FRAME + 1,
                max: MAX_BULK_FRAME
            })
        );
    }

    #[test]
    fn timeouts_are_windowed() {
        assert_eq!(
            validate_timeout(MIN_BULK_TIMEOUT_MS - 1),
            Err(Error::InvalidTimeout {
                timeout_ms: MIN_BULK_TIMEOUT_MS - 1
            })
        );
        assert_eq!(
            validate_timeout(MAX_BULK_TIMEOUT_MS + 1),
            Err(Error::InvalidTimeout {
                timeout_ms: MAX_BULK_TIMEOUT_MS + 1
            })
        );
        assert!(validate_timeout(MIN_BULK_TIMEOUT_MS).is_ok());
    }

    #[test]
    fn unavailable_backend_reports_unsupported() {
        let mut bus = Unavailable;
        assert!(matches!(bus.enumerate(), Err(Error::Unsupported { .. })));
        assert!(matches!(
            bus.bind(&target()),
            Err(Error::Unsupported { .. })
        ));
    }
}
