//! Debugger commands that only the Spectrum has.

use std::error::Error;
use std::path::Path;

use emulator::debugger::{Debugger, Tool, ToolError};
use emulator::machine::Machine;
use machine_driver::debugging::parse_address;
use machine_driver::pictures::save_frame;

use crate::screen::{DISPLAY_ADDRESS, DISPLAY_SIZE, decode_screen};

/// Save memory as a PNG file, decoded like the screen.
///
/// # Arguments
/// * `machine` - The machine.
/// * `address` - Address of the pixels; the colours follow them.
/// * `path` - The file. An existing file is replaced.
///
/// # Errors
/// Fails if the memory ends too early or the file cannot be written.
pub fn save_screen_memory(
    machine: &Machine,
    address: u16,
    path: &Path,
) -> Result<(), Box<dyn Error>> {
    if usize::from(address) + DISPLAY_SIZE > 0x10000 {
        return Err("a screen at this address goes beyond FFFF".into());
    }
    let memory = machine.copy_memory(address, DISPLAY_SIZE as u16);
    save_frame(&decode_screen(&memory, false), path)
}

/// A screen dump tool saves memory that has the layout of the screen.
///
/// It needs no ULA, and also shows pictures that are not on display.
pub struct ScreenDumpTool;

impl Tool for ScreenDumpTool {
    fn get_name(&self) -> &str {
        "dumpscreen"
    }

    fn get_arguments(&self) -> &str {
        "FILE [ADDRESS]"
    }

    fn get_summary(&self) -> &str {
        "save memory with the layout of the screen as a PNG file"
    }

    fn run(
        &mut self,
        debugger: &mut Debugger,
        arguments: &[&str],
        _is_pausing: &mut dyn FnMut() -> bool,
    ) -> Result<String, ToolError> {
        let (path, address) = match arguments {
            [path] => (path, DISPLAY_ADDRESS),
            [path, address] => (path, parse_address(debugger, address)?),
            _ => return Err("dumpscreen needs a file and an address".into()),
        };
        let machine = debugger.get_machine();
        save_screen_memory(machine, address, Path::new(path))?;
        Ok(format!("memory at {address:04X} saved to {path}\n"))
    }
}
