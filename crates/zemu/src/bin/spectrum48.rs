//! The 48K Spectrum as a program: boots a ROM and saves the screen.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use zedex::shell::options::{Options, UsageError};
use zemu::host::files::{FileAccess, UserFile};
use zemu::host::pictures::encode_screenshot;
use zemu::host::running::{RunLimit, read_file, write_file};
use zemu::host::{RunSettings, run_program};
use zemu::target::platform::spectrum::device::tape::{
    RecordMode, TapeDrive, TapeTool,
};
use zemu::target::platform::spectrum::rom::original::basic::BasicTool;
use zemu::target::platform::spectrum::screen::DISPLAY_ADDRESS;
use zemu::target::platform::spectrum::screenshot::{
    ScreenDumpTool, encode_screen_memory,
};
use zemu::target::platform::spectrum::spectrum48::{
    CLOCK_RATE, ROM_SIZE, build_machine, build_machine_without_ula,
};

/// Description of the options of this machine.
const USAGE: &str = "\
Usage: spectrum48 --rom FILE [--cycles N | --seconds S | --debug MODE] OPTIONS

Emulates a 48K Spectrum. Without a limit it runs for 3 emulated seconds.

  --rom FILE         16K ROM image to boot
  --screenshot FILE  PNG file to write when the machine has stopped
                     (can be left out with --debug or --display)
  --ula on|off       off: no interrupts, keyboard and border; the PNG file
                     shows the screen memory (default: on)
  --tape FILE        TAP file from which programs load
  --record FILE      new TAP file for everything that programs save";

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
    let settings = RunSettings::take_from(&mut options, DEFAULT_LIMIT)?;
    let picture_path = if settings.is_interactive() {
        options.take_value("--screenshot")
    } else {
        Some(options.take_required("--screenshot")?)
    };
    let has_ula = match options.take_value("--ula").as_deref() {
        None | Some("on") => true,
        Some("off") => false,
        Some(other) => {
            let message = format!("--ula is on or off, not {other}");
            return Err(UsageError::new(message).into());
        }
    };
    let tape_path = options.take_value("--tape").map(PathBuf::from);
    let record_path = options.take_value("--record");
    options.check_all_taken()?;

    let rom = read_file(&rom_path)?;
    if rom.len() != ROM_SIZE {
        return Err(
            format!("the ROM has {} bytes, not {ROM_SIZE}", rom.len()).into()
        );
    }
    let mut machine = if has_ula {
        build_machine(rom)?
    } else {
        build_machine_without_ula(rom)?
    };
    let files = FileAccess::default();
    let drive = TapeDrive::connect(&mut machine, &files);
    let mut programs = vec![rom_path.as_path()];
    if let Some(path) = &tape_path {
        drive.check_rom(&machine)?;
        drive.insert_tape(&UserFile::new(path))?;
        programs.push(path);
    }
    if let Some(path) = record_path {
        drive.check_rom(&machine)?;
        let file = UserFile::new(Path::new(&path));
        drive.start_recording(&file, RecordMode::New, true)?;
    }
    let machine = settings.run(
        machine,
        vec![
            Box::new(BasicTool),
            Box::new(TapeTool::new(drive)),
            Box::new(ScreenDumpTool::new(files.clone())),
        ],
        &programs,
        &files,
    )?;
    if let Some(path) = picture_path {
        let picture = if has_ula {
            encode_screenshot(&machine)?
        } else {
            encode_screen_memory(&machine, DISPLAY_ADDRESS)?
        };
        write_file(Path::new(&path), &picture)?;
    }
    Ok(())
}
