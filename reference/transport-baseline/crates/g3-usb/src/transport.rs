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

    /// One bounded request/response exchange. After a successful read, bytes
    /// beyond `BulkReply::written()` are cleared. A failed read or rejected
    /// reply clears the entire buffer.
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

        let reply = self
            .bus
            .bulk_exchange(&mut self.interface, request, response, self.timeout_ms)
            .and_then(|read| {
                let written = check_response(read, response.len())?;
                let status = BulkStatus::from_byte(response[0])?;
                Ok(BulkReply {
                    request_id,
                    status,
                    written,
                })
            });
        let written = reply.as_ref().map_or(0, BulkReply::written);
        response[written..].fill(0);
        reply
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
    use crate::target::{
        DEFAULT_BULK_TIMEOUT_MS, DJI_VENDOR_ID, DUSS_INTERFACE_CLASS, DUSS_INTERFACE_PROTOCOL,
        DUSS_INTERFACE_SUBCLASS, GOGGLES_3_PRODUCT_ID,
    };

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
        DeviceTarget::new(DJI_VENDOR_ID, GOGGLES_3_PRODUCT_ID, "1ZNBH5C0A0", 3)
            .expect("serial is valid")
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
            let len = self.response.len();
            if len > response.len() {
                return Err(Error::BulkResponseTooLong {
                    len,
                    max: response.len(),
                });
            }
            response[..len].copy_from_slice(&self.response);
            Ok(len)
        }
    }

    #[test]
    fn exchange_returns_bounded_reply_and_releases() {
        let mut bus = FakeBus::new(vec![0x00, 0xaa, 0xbb]);
        let mut response = [0xffu8; 64];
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
        assert_eq!(&response[..3], &[0x00, 0xaa, 0xbb]);
        assert_eq!(&response[3..], &[0; 61]);
    }

    #[test]
    fn empty_read_clears_the_previous_response() {
        let mut bus = FakeBus::new(Vec::new());
        let mut response = [0x00, 0xaa, 0xbb];
        let mut channel = BulkChannel::open(&mut bus, &target(), 500).expect("fake bus binds");
        assert_eq!(
            channel.exchange(&[0x01], &mut response),
            Err(Error::BulkResponseTooShort { len: 0, min: 1 })
        );
        assert_eq!(response, [0; 3]);
    }

    #[test]
    fn oversized_read_clears_the_previous_response() {
        let mut bus = FakeBus::new(vec![0x00, 0xaa, 0xbb]);
        let mut response = [0x00, 0xcc];
        let mut channel = BulkChannel::open(&mut bus, &target(), 500).expect("fake bus binds");
        assert_eq!(
            channel.exchange(&[0x01], &mut response),
            Err(Error::BulkResponseTooLong { len: 3, max: 2 })
        );
        assert_eq!(response, [0; 2]);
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
        assert_eq!(response, [0; 8]);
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

    // ---- validate_timeout: the whole window, exactly ----

    #[test]
    fn timeout_window_is_pinned() {
        assert_eq!(MIN_BULK_TIMEOUT_MS, 50);
        assert_eq!(MAX_BULK_TIMEOUT_MS, 5_000);
    }

    #[test]
    fn minimum_timeout_is_accepted() {
        assert_eq!(validate_timeout(MIN_BULK_TIMEOUT_MS), Ok(()));
    }

    #[test]
    fn one_below_the_minimum_is_rejected_with_that_value() {
        assert_eq!(
            validate_timeout(MIN_BULK_TIMEOUT_MS - 1),
            Err(Error::InvalidTimeout {
                timeout_ms: MIN_BULK_TIMEOUT_MS - 1
            })
        );
    }

    #[test]
    fn maximum_timeout_is_accepted() {
        assert_eq!(validate_timeout(MAX_BULK_TIMEOUT_MS), Ok(()));
    }

    #[test]
    fn one_above_the_maximum_is_rejected_with_that_value() {
        assert_eq!(
            validate_timeout(MAX_BULK_TIMEOUT_MS + 1),
            Err(Error::InvalidTimeout {
                timeout_ms: MAX_BULK_TIMEOUT_MS + 1
            })
        );
    }

    #[test]
    fn zero_timeout_is_rejected_not_treated_as_unbounded() {
        assert_eq!(
            validate_timeout(0),
            Err(Error::InvalidTimeout { timeout_ms: 0 })
        );
        assert_eq!(
            Error::InvalidTimeout { timeout_ms: 0 }.to_string(),
            "invalid bulk exchange timeout 0 ms"
        );
    }

    #[test]
    fn a_timeout_inside_the_window_is_accepted_at_both_ends_and_the_middle() {
        for timeout_ms in [MIN_BULK_TIMEOUT_MS, 500, DEFAULT_BULK_TIMEOUT_MS, MAX_BULK_TIMEOUT_MS] {
            assert_eq!(validate_timeout(timeout_ms), Ok(()), "{timeout_ms} ms");
        }
    }

    #[test]
    fn timeout_at_u32_max_is_rejected() {
        assert_eq!(
            validate_timeout(u32::MAX),
            Err(Error::InvalidTimeout {
                timeout_ms: u32::MAX
            })
        );
    }

    #[test]
    fn default_bulk_timeout_is_pinned() {
        // 1000 ms. The value the vendor companion was observed passing on a
        // rooted Goggles 3; it is a DEFAULT, not a measured device ceiling.
        // The real accepted window is unmeasured beyond MIN/MAX above, and the
        // vendor's own value is not recovered from strings (`0x00252003` only
        // carries the rejection text).
        assert_eq!(DEFAULT_BULK_TIMEOUT_MS, 1_000);
        assert!(DEFAULT_BULK_TIMEOUT_MS >= MIN_BULK_TIMEOUT_MS);
        assert!(DEFAULT_BULK_TIMEOUT_MS <= MAX_BULK_TIMEOUT_MS);
        assert_eq!(validate_timeout(DEFAULT_BULK_TIMEOUT_MS), Ok(()));
    }

    #[test]
    fn channel_refuses_to_open_on_a_rejected_timeout() {
        // The gate runs before `usb.bind`, so the bus is never touched.
        let mut bus = FakeBus::new(vec![0x00]);
        for timeout_ms in [0, MIN_BULK_TIMEOUT_MS - 1, MAX_BULK_TIMEOUT_MS + 1] {
            assert_eq!(
                BulkChannel::open(&mut bus, &target(), timeout_ms).err(),
                Some(Error::InvalidTimeout { timeout_ms })
            );
        }
        assert!(!bus.claimed, "a rejected timeout must not claim");
        assert_eq!(bus.released, 0);
    }

    // ---- BoundInterface: pure state transitions ----

    #[test]
    fn bound_interface_starts_claimed_and_closed() {
        let interface = BoundInterface::new(3);
        assert_eq!(interface.interface_number(), 3);
        assert!(interface.is_claimed());
        assert!(!interface.is_bulk_open());
    }

    #[test]
    fn bound_interface_marks_open_then_released() {
        let mut interface = BoundInterface::new(7);
        interface.mark_bulk_open();
        assert!(interface.is_bulk_open());
        assert!(interface.is_claimed());
        interface.mark_released();
        assert!(!interface.is_claimed());
        assert!(!interface.is_bulk_open(), "release drops the open flag too");
        assert_eq!(interface.interface_number(), 7, "number survives release");
    }

    #[test]
    fn bound_interface_interface_number_covers_the_wire_range() {
        for number in [0u8, 1, 3, u8::MAX] {
            assert_eq!(BoundInterface::new(number).interface_number(), number);
        }
    }

    // ---- DeviceInfo: accessors ----

    #[test]
    fn device_info_keeps_the_function_and_serial() {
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
        )
        .expect("descriptor fits the supported bounds");
        let info = DeviceInfo::new(function.clone(), Some("1ZNBH5C0A0".to_owned()));
        assert_eq!(info.function(), &function);
        assert_eq!(info.serial(), Some("1ZNBH5C0A0"));
    }

    #[test]
    fn device_info_without_a_parent_serial_reports_none() {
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
        )
        .expect("descriptor fits the supported bounds");
        assert_eq!(DeviceInfo::new(function, None).serial(), None);
    }

    // ---- BulkChannel: the zero-fill invariant against a sentinel buffer ----

    #[test]
    fn short_read_zeroes_the_tail_and_leaves_the_head() {
        const SENTINEL: u8 = 0xff;
        let mut bus = FakeBus::new(vec![0x00, 0xaa, 0xbb, 0xcc]);
        let mut response = [SENTINEL; 16];
        let mut channel = BulkChannel::open(&mut bus, &target(), 500).expect("fake bus binds");

        let reply = channel
            .exchange(&[0x01], &mut response)
            .expect("status byte is accepted");
        assert_eq!(reply.written(), 4);
        assert_eq!(&response[..4], &[0x00, 0xaa, 0xbb, 0xcc], "head untouched");
        assert!(
            response[4..].iter().all(|&b| b == 0),
            "tail beyond the reported count must be zeroed, got {:?}",
            &response[4..]
        );
        channel.release().expect("fake bus releases");
    }

    #[test]
    fn minimum_length_read_zeroes_all_but_the_status_byte() {
        const SENTINEL: u8 = 0xff;
        let mut bus = FakeBus::new(vec![0x00]);
        let mut response = [SENTINEL; 8];
        let mut channel = BulkChannel::open(&mut bus, &target(), 500).expect("fake bus binds");

        let reply = channel
            .exchange(&[0x01], &mut response)
            .expect("status byte is accepted");
        assert_eq!(reply.written(), 1);
        assert_eq!(response[0], 0x00);
        assert_eq!(&response[1..], &[0u8; 7]);
        channel.release().expect("fake bus releases");
    }

    #[test]
    fn full_length_read_zeroes_nothing() {
        const SENTINEL: u8 = 0xff;
        let mut bus = FakeBus::new(vec![0x00, 0x11, 0x22, 0x33]);
        let mut response = [SENTINEL; 4];
        let mut channel = BulkChannel::open(&mut bus, &target(), 500).expect("fake bus binds");

        let reply = channel
            .exchange(&[0x01], &mut response)
            .expect("status byte is accepted");
        assert_eq!(reply.written(), response.len());
        assert_eq!(response, [0x00, 0x11, 0x22, 0x33]);
        channel.release().expect("fake bus releases");
    }

    #[test]
    fn request_ids_increment_and_wrap() {
        let mut bus = FakeBus::new(vec![0x00]);
        let mut response = [0u8; 4];
        let mut channel = BulkChannel::open(&mut bus, &target(), 500).expect("fake bus binds");

        assert_eq!(channel.exchange(&[0x01], &mut response).expect("ok").request_id(), 0);
        assert_eq!(channel.exchange(&[0x01], &mut response).expect("ok").request_id(), 1);

        channel.next_request_id = u16::MAX;
        assert_eq!(
            channel.exchange(&[0x01], &mut response).expect("ok").request_id(),
            u16::MAX
        );
        // NOTE: the id wraps rather than saturating, so ids repeat after 65536
        // exchanges. Pinned as observed; correlation is per-capture, not global.
        assert_eq!(channel.exchange(&[0x01], &mut response).expect("ok").request_id(), 0);
        channel.release().expect("fake bus releases");
    }

    #[test]
    fn buffer_at_the_frame_maximum_is_accepted() {
        let mut bus = FakeBus::new(vec![0x00]);
        let mut response = vec![0xffu8; MAX_BULK_FRAME];
        let mut channel = BulkChannel::open(&mut bus, &target(), 500).expect("fake bus binds");

        let reply = channel
            .exchange(&[0x01], &mut response)
            .expect("16 KiB buffer is inside the bound");
        assert_eq!(reply.written(), 1);
        assert_eq!(response[0], 0x00);
        assert!(response[1..].iter().all(|&b| b == 0));
        channel.release().expect("fake bus releases");
    }

    #[test]
    fn failed_bulk_open_releases_the_claim() {
        // `BulkChannel::open` releases the claim when `bulk.open` fails, so a
        // failed open never leaks the interface.
        struct OpenFailsBus {
            released: usize,
            claimed: bool,
        }

        impl UsbBus for OpenFailsBus {
            fn enumerate(&mut self) -> Result<Vec<DeviceInfo>> {
                Ok(Vec::new())
            }

            fn bind(&mut self, _target: &DeviceTarget) -> Result<BoundInterface> {
                self.claimed = true;
                Ok(BoundInterface::new(3))
            }

            fn release(&mut self, _interface: BoundInterface) -> Result<()> {
                self.claimed = false;
                self.released += 1;
                Ok(())
            }

            fn bulk_open(&mut self, _interface: &mut BoundInterface) -> Result<()> {
                Err(Error::Disconnected)
            }

            fn bulk_exchange(
                &mut self,
                _interface: &mut BoundInterface,
                _request: &[u8],
                _response: &mut [u8],
                _timeout_ms: u32,
            ) -> Result<usize> {
                unreachable!("open failed")
            }
        }

        let mut bus = OpenFailsBus {
            released: 0,
            claimed: false,
        };
        assert_eq!(
            BulkChannel::open(&mut bus, &target(), 500).err(),
            Some(Error::Disconnected)
        );
        assert_eq!(bus.released, 1);
        assert!(!bus.claimed);
    }

    #[test]
    fn released_interface_is_reported_as_not_claimed() {
        let mut bus = FakeBus::new(vec![0x00]);
        let channel = BulkChannel::open(&mut bus, &target(), 500).expect("fake bus binds");
        assert!(channel.interface().is_claimed());
        assert!(channel.interface().is_bulk_open());
        channel.release().expect("fake bus releases");
        assert!(!bus.claimed);
    }
}
