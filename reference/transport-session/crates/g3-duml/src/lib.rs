//! DUML framing for the Goggles 3 command channel.
//!
//! What this crate does: encode and decode one V1 frame, with a bounded length
//! field, header CRC-8, body CRC-16, and a typed error for every way a frame can
//! be wrong. `DUML frame exceeds V1 length` is a literal vendor string
//! (`0x00257f63`); the length ceiling it implies is a six-bit field.
//!
//! What it does not do: no command-set allowlist, no sequence allocation, no
//! retransmission and no encryption. `DUML request expired before it was
//! written.` (`0x00255df3`) and `DUML operation timed out.` (`0x00255c43`) are
//! dispatcher policy and belong to the caller.
//!
//! Provenance discipline: seeds and the length ceiling are data in
//! [`spec::FrameSpec`]. Everything public-spec-derived is marked `// FILL:` in
//! [`spec`] and recorded in `g3ctl/PROTOCOL.md` as INFERRED until a captured
//! frame from the target device confirms it.

#![forbid(unsafe_code)]
#![deny(missing_debug_implementations)]

pub mod crc;
pub mod error;
pub mod frame;
pub mod spec;

pub use crc::{crc16, crc8, CRC16_POLY, CRC8_POLY, CRC_CONFIRMED};
pub use error::{Error, Result};
pub use frame::{CommandId, CommandSet, Frame, HEADER_LEN, MIN_FRAME_LEN, TRAILER_LEN};
pub use spec::{
    FrameSpec, CRC16_SEED, CRC8_SEED, DUML_MAGIC, DUML_SEND_MAX_PAYLOAD, DUML_V1_MAX_PAYLOAD,
    HEADER_FIELDS_CONFIRMED,
};
