//! The 48K Spectrum as a program: boots a ROM and saves the screen.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use machine_driver::options::Options;
use machine_driver::running::{RunLimit, read_file};
use machine_driver::{RunMode, run_program};
use spectrum::spectrum_48k::{CLOCK_RATE, ROM_SIZE, build_machine};
use spectrum::tools::{ScreenshotTool, save_screen};

/// Description of the options of this machine.
const USAGE: &str = "\
Usage: spectrum48 --rom FILE [--cycles N | --seconds S | --debug MODE] OPTIONS

Emulates a 48K Spectrum. Without a limit it runs for 3 emulated seconds.

  --rom FILE         16K ROM image to boot
  --screenshot FILE  PNG file to write when the machine has stopped
                     (can be left out with --debug)";

/// Run length if none is given: long enough to boot the original ROM.
const DEFAULT_LIMIT: RunLimit = RunLimit::Cycles(3 * CLOCK_RATE as u64);

/// Run the program.
///
/// # Returns
/// Success, or failure after an error.
fn main() -> ExitCode {
    run_program("spectrum48", USAGE, run_spectrum)
}

/// Boot the machine, let it run and write the screenshot.
///
/// # Arguments
/// * `options` - Options of the command line.
///
/// # Errors
/// Fails if an option is wrong, a file cannot be read or written, or the ROM
/// does not have 16K.
fn run_spectrum(mut options: Options) -> Result<(), Box<dyn Error>> {
    let rom_path = PathBuf::from(options.take_required("--rom")?);
    let mode = RunMode::take_from(&mut options, DEFAULT_LIMIT)?;
    let picture_path = match mode {
        RunMode::Debugged(_) => options.take_value("--screenshot"),
        RunMode::Limited(_) => Some(options.take_required("--screenshot")?),
    };
    options.check_all_taken()?;

    let rom = read_file(&rom_path)?;
    if rom.len() != ROM_SIZE {
        return Err(
            format!("the ROM has {} bytes, not {ROM_SIZE}", rom.len()).into()
        );
    }
    let machine =
        mode.run(build_machine(rom)?, vec![Box::new(ScreenshotTool)])?;
    if let Some(path) = picture_path {
        save_screen(&machine, Path::new(&path))?;
    }
    Ok(())
}
