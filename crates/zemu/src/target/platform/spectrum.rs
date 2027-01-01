//! The ZX Spectrum: its hardware, its screen and its debugger tools.
//!
//! What makes a model is in `model`, what a ROM needs is in `rom`,
//! and what is plugged in from the outside is in `extension`. Each model
//! has a small program in `src/bin`. Everything else is for all models.

pub mod device;
pub mod extension;
pub mod keyboard;
pub mod model;
pub mod program;
pub mod rom;
pub mod screen;
pub mod screenshot;
