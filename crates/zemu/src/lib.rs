//! A Z80 emulator for any Z80 machine.
//!
//! Only the module `host` opens files, reads the command line and knows about
//! displays. All others get their data as bytes, except for the console and
//! the editor in `debug`, which use `host`.

pub mod debug;
pub mod device;
pub mod host;
pub mod machine;
pub mod memory;
pub mod runner;
pub mod target;
