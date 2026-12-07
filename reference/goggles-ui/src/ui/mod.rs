//! The presentation tree: `panels` (route screens and overlays), `widgets` (hand-built
//! atoms) and `theme` (palette, fonts, spacing).
//! Nothing in here owns state or performs a backend call; panels take `&mut App`.
//! The order these modules are declared in is not the order they are drawn — `app.rs`
//! composes the frame.
pub mod panels;
pub mod theme;
pub mod widgets;
