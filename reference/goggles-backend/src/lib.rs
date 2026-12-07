//! Headless companion service the UI launches: one JSON request per line in, one envelope per
//! line out. Nothing else on the wire is ever parsed — a line that is not a valid request gets
//! an envelope back, not a diagnostic on stderr.
//!
//! `protocol` and `wire` own that contract's shape and framing, `dispatch` owns which command
//! runs and which gate guards it, and `state`/`probe`/`exec_probe`/`package`/`tool` do the device
//! work.

pub mod backup;
pub mod dispatch;
pub mod error;
pub mod exec_probe;
pub mod package;
pub mod probe;
pub mod protocol;
pub mod state;
pub mod tool;
pub mod wire;
