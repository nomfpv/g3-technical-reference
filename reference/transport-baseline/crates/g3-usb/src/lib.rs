//! USB layer for a rooted DJI Goggles 3, without any g3 component.
//!
//! Three separable pieces:
//!
//! * [`target`] - device identity (`VID 0x2ca3`, `PID 0x0020`, DUSS function
//!   class/subclass/protocol, matched `zv902` identity) and every bound.
//! * [`descriptor`] - the DUSS descriptor model plus the command-role
//!   selection rules the vendor applies before it will talk to a function.
//! * [`transport`] - the `usb.bind` / `usb.release` / `bulk.open` /
//!   `bulk.exchange` seam, with a [`transport::Unavailable`] backend that fails
//!   closed because no native binding is compiled in.
//!
//! This crate is the one place in the workspace where `unsafe` will be needed
//! (libusb FFI) and therefore the one crate without `#![forbid(unsafe_code)]`.
//! The current source contains no `unsafe` block at all; any future block must
//! carry a `// SAFETY:` comment naming the FFI contract it relies on.
//!
//! Read-only by construction: nothing here writes to the device until a caller
//! has selected a command role and opened a bulk channel on it.

#![deny(unsafe_op_in_unsafe_fn)]
#![deny(missing_debug_implementations)]

pub mod bulk;
pub mod descriptor;
pub mod error;
pub mod target;
pub mod transport;

pub use bulk::BulkStatus;
pub use descriptor::{select_command_role, Endpoint, FunctionDescriptor};
pub use error::{Error, Result};
pub use target::{
    check_vendor_product, DeviceTarget, DEFAULT_BULK_TIMEOUT_MS, DJI_VENDOR_ID,
    DUSS_IDENTITY_PREFIX, DUSS_INTERFACE_CLASS, DUSS_INTERFACE_PROTOCOL, DUSS_INTERFACE_SUBCLASS,
    GOGGLES_3_PRODUCT_ID, MAX_BULK_FRAME, MAX_BULK_TIMEOUT_MS, MIN_BULK_TIMEOUT_MS,
};
pub use transport::{
    validate_timeout, BoundInterface, BulkChannel, BulkReply, DeviceInfo, Unavailable, UsbBus,
};
