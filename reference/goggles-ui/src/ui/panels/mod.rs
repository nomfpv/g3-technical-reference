//! The panels that compose the frame: `rail` (navigation), `central` (the only scroll
//! area, switching on `Route` between `setup`, `overview`, `controls` and `activity`),
//! and the overlays `top` and `drawer`.
//! A panel owns no state and sends no request on its own; it reads and mutates `App`.
//! This declaration order is not the draw order — `app.rs` calls them in its sequence.
pub mod activity;
pub mod central;
pub mod controls;
pub mod drawer;
pub mod overview;
pub mod setup;
pub mod rail;
pub mod top;
