//! Debugger commands that only the Spectrum has.

use std::error::Error;

use emulator::debugger::{Debugger, Tool, ToolError};
use emulator::machine::Machine;
use machine_driver::debugging::parse_address;
use machine_driver::files::FileAccess;
use machine_driver::pictures::encode_frame;

use crate::screen::{DISPLAY_ADDRESS, DISPLAY_SIZE, decode_screen};

/// Encode memory as a PNG file, decoded like the screen.
///
/// # Arguments
/// * `machine` - The machine.
/// * `address` - Address of the pixels; the colours follow them.
///
/// # Returns
/// The contents of the file.
///
/// # Errors
/// Fails if the memory ends too early.
pub fn encode_screen_memory(
    machine: &Machine,
    address: u16,
) -> Result<Vec<u8>, Box<dyn Error>> {
    if usize::from(address) + DISPLAY_SIZE > 0x10000 {
        return Err("a screen at this address goes beyond FFFF".into());
    }
    let memory = machine.copy_memory(address, DISPLAY_SIZE as u16);
    Ok(encode_frame(&decode_screen(&memory, false))?)
}

/// A screen dump tool saves memory that has the layout of the screen.
///
/// It needs no ULA, and also shows pictures that are not on display.
pub struct ScreenDumpTool {
    files: FileAccess,
}

impl ScreenDumpTool {
    /// Create the tool.
    ///
    /// # Arguments
    /// * `files` - Access to the files of the user.
    ///
    /// # Returns
    /// The tool.
    pub fn new(files: FileAccess) -> Self {
        Self { files }
    }
}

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
        let picture = encode_screen_memory(machine, address)?;
        self.files.write(&self.files.locate(path), &picture)?;
        Ok(format!("memory at {address:04X} saved to {path}\n"))
    }
}
