//! A Z80 emulator for the ZX Spectrum and other Z80 machines.
//!
//! The library never opens files and never reads the command line. Programs
//! such as the `zxemu` driver do that and pass data in as bytes.

pub mod bus;
pub mod cpu;
pub mod debugger;
pub mod device;
pub mod devices;
pub mod disassembler;
pub mod flat_memory;
pub mod machine;
pub mod runner;
pub mod spectrum;
