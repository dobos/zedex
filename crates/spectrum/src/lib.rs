//! The ZX Spectrum: its hardware, its screen and its debugger tools.
//!
//! Each model has its own program in `src/bin`. What several models use is in
//! this library.

pub mod basic;
pub mod keyboard;
pub mod keywords;
pub mod screen;
pub mod spectrum_48k;
pub mod tape;
pub mod tools;
pub mod ula;
