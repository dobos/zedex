//! The 48K Spectrum: boots a ROM and saves the screen.

use std::error::Error;
use std::path::{Path, PathBuf};

use emulator::debugger::{Debugger, Tool, ToolError};
use emulator::devices::{MemoryBlock, MemorySizeError};
use emulator::machine::Machine;
use emulator::spectrum::screen::{DISPLAY_ADDRESS, DISPLAY_SIZE, Picture};

use crate::debugging::{DebugMode, debug_machine};
use crate::options::{Options, UsageError};
use crate::running::{RunLimit, read_file, run_machine, write_file};

/// Name of the machine on the command line.
pub const NAME: &str = "spectrum-48k";

/// Description of the options of this machine.
pub const USAGE: &str = "\
Options of spectrum-48k (runs for 3 emulated seconds):

  --rom FILE         16K ROM image to boot
  --screenshot FILE  PNG file to write when the machine has stopped
                     (can be left out with --debug)";

/// Clock rate in T-states per second.
const CLOCK_RATE: u32 = 3_500_000;
/// Size of the ROM in bytes.
const ROM_SIZE: usize = 0x4000;
/// Address of the first byte of RAM.
const RAM_ADDRESS: u16 = 0x4000;
/// Size of the RAM in bytes.
const RAM_SIZE: usize = 0xC000;
/// Run length if none is given: long enough to boot the original ROM.
const DEFAULT_LIMIT: RunLimit = RunLimit::Cycles(3 * CLOCK_RATE as u64);

/// Boot the machine, let it run and write the screenshot.
///
/// # Arguments
/// * `options` - Options that the driver has not used itself.
///
/// # Errors
/// Fails if an option is wrong, a file cannot be read or written, or the ROM
/// does not have 16K.
pub fn run(mut options: Options) -> Result<(), Box<dyn Error>> {
    let rom_path = PathBuf::from(options.take_required("--rom")?);
    let debug_mode = DebugMode::take_from(&mut options)?;
    let picture_path = match debug_mode {
        Some(_) => options.take_value("--screenshot"),
        None => Some(options.take_required("--screenshot")?),
    };
    let limit = RunLimit::take_from(&mut options)?;
    if debug_mode.is_some() && limit.is_some() {
        let message = "a run limit cannot be used with --debug";
        return Err(UsageError::new(message.to_string()).into());
    }
    options.check_all_taken()?;

    let rom = read_file(&rom_path)?;
    if rom.len() != ROM_SIZE {
        return Err(
            format!("the ROM has {} bytes, not 16384", rom.len()).into()
        );
    }
    let machine = build_machine(rom)?;
    let machine = match debug_mode {
        Some(mode) => {
            debug_machine(machine, vec![Box::new(ScreenshotTool)], mode)?
        }
        None => run_machine(machine, limit.unwrap_or(DEFAULT_LIMIT)),
    };
    if let Some(path) = picture_path {
        write_file(Path::new(&path), &encode_screen(&machine)?)?;
    }
    Ok(())
}

/// Build the machine.
///
/// # Arguments
/// * `rom` - Contents of the ROM.
///
/// # Returns
/// The machine, ready to boot.
///
/// # Errors
/// Fails if the ROM has an unsuitable size.
fn build_machine(rom: Vec<u8>) -> Result<Machine, MemorySizeError> {
    let mut machine = Machine::new(CLOCK_RATE);
    machine.add_device(MemoryBlock::create_rom("rom", 0x0000, rom)?);
    let ram = MemoryBlock::create_ram("ram", RAM_ADDRESS, RAM_SIZE)?;
    machine.add_device(ram);
    Ok(machine)
}

/// Encode the current screen as a PNG file.
///
/// # Arguments
/// * `machine` - The machine.
///
/// # Returns
/// The contents of the file.
///
/// # Errors
/// Fails if the PNG library reports an error.
fn encode_screen(machine: &Machine) -> Result<Vec<u8>, Box<dyn Error>> {
    let memory = machine.copy_memory(DISPLAY_ADDRESS, DISPLAY_SIZE);
    Ok(Picture::decode(&memory, false).encode_png()?)
}

/// A screenshot tool saves the screen from within the debugger.
struct ScreenshotTool;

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
        let picture = encode_screen(debugger.get_machine())?;
        write_file(Path::new(path), &picture)?;
        Ok(format!("screen saved to {path}\n"))
    }
}
