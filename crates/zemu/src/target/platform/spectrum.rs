//! The ZX Spectrum: its hardware, its screen and its debugger tools.
//!
//! Each model has its own program in `src/bin`. What several models use is in
//! this module.

pub mod device;
pub mod keyboard;
pub mod rom;
pub mod screen;
pub mod screenshot;
pub mod spectrum48;
