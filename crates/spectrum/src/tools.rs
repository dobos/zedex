//! Debugger commands that only the Spectrum has.

use std::error::Error;
use std::path::Path;

use emulator::debugger::{Debugger, Tool, ToolError};
use emulator::machine::Machine;
use machine_driver::running::write_file;

use crate::screen::{DISPLAY_ADDRESS, DISPLAY_SIZE, Picture};

/// Save the current screen as a PNG file.
///
/// # Arguments
/// * `machine` - The machine.
/// * `path` - The file. An existing file is replaced.
///
/// # Errors
/// Fails if the PNG library reports an error or the file cannot be written.
pub fn save_screen(
    machine: &Machine,
    path: &Path,
) -> Result<(), Box<dyn Error>> {
    let memory = machine.copy_memory(DISPLAY_ADDRESS, DISPLAY_SIZE);
    let picture = Picture::decode(&memory, false).encode_png()?;
    Ok(write_file(path, &picture)?)
}

/// A screenshot tool saves the screen from within the debugger.
pub struct ScreenshotTool;

impl Tool for ScreenshotTool {
    fn get_name(&self) -> &str {
        "screenshot"
    }

    fn get_arguments(&self) -> &str {
        "FILE"
    }

    fn get_summary(&self) -> &str {
        "save the screen as a PNG file"
    }

    fn run(
        &mut self,
        debugger: &mut Debugger,
        arguments: &[&str],
    ) -> Result<String, ToolError> {
        let [path] = arguments else {
            return Err("screenshot needs the name of one file".into());
        };
        save_screen(debugger.get_machine(), Path::new(path))?;
        Ok(format!("screen saved to {path}\n"))
    }
}
