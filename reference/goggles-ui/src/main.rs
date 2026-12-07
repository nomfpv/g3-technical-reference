//! Crate root of the binary: window title and geometry, then `App::new` handed to
//! eframe. There is no lib target, so this file alone mounts every module.
//! It starts no backend work and does no I/O; `App` owns all of that.
//! `#![deny(unsafe_code)]` declared here covers the entire crate.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![deny(unsafe_code)]

mod app;
mod backend;
mod config;
mod control_state;
mod domain;
mod ui;

const APP_NAME: &str = "g3workbench";
const WINDOW_TITLE: &str = concat!("g3workbench ", env!("CARGO_PKG_VERSION"));

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id(APP_NAME)
            .with_title(WINDOW_TITLE)
            .with_inner_size([1100.0, 760.0])
            .with_min_inner_size([880.0, 620.0]),
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
