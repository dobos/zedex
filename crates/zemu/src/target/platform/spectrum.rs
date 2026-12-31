//! The ZX Spectrum: its hardware, its screen and its debugger tools.
//!
//! What makes a model is in `model`, what a ROM needs is in `rom`. Each model
//! has a small program in `src/bin`. Everything else is for all models.

pub mod device;
pub mod keyboard;
pub mod model;
pub mod program;
pub mod rom;
pub mod screen;
pub mod screenshot;
