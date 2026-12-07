//! Typed values the UI reads. Built from JSON once, at the boundary; a missing
//! or mistyped field becomes `None`, never a panic.
pub mod control;
pub mod state;
pub mod status;
