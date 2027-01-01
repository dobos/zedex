//! The program that all models share: boots a ROM and saves the screen.
//!
//! The programs in `src/bin` only say which model it is.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use zedex::shell::options::{Options, UsageError};

use crate::debug::LoadedProgram;
use crate::host::files::{FileAccess, UserFile};
use crate::host::pictures::encode_screenshot;
use crate::host::running::{RunLimit, read_file, write_file};
use crate::host::{RunSettings, run_program};
use crate::target::platform::spectrum::device::tape::{
    RecordMode, TapeDrive, TapeTool,
};
use crate::target::platform::spectrum::extension::interface1::{
    self, Interface1,
};
use crate::target::platform::spectrum::model::{Model, Setup};
use crate::target::platform::spectrum::rom::ROM_SIZE;
use crate::target::platform::spectrum::rom::basic48::basic::BasicTool;
use crate::target::platform::spectrum::screen::DISPLAY_ADDRESS;
use crate::target::platform::spectrum::screenshot::{
    ScreenDumpTool, encode_screen_memory,
};

/// Description of the options, without the line that names the program.
const OPTIONS: &str =
    "  --screenshot FILE  PNG file to write when the machine has stopped
                     (can be left out with --debug or --display)
  --ula on|off       off: no interrupts, keyboard and border; the PNG file
                     shows the screen memory (default: on)
  --contention on|off
                     off: the CPU never waits for the ULA, so the same code
                     always takes the same time (default: on)
  --tape FILE        TAP file from which programs load
  --record FILE      new TAP file for everything that programs save";

/// Description of the options for what can be plugged in.
const EXTENSION_OPTIONS: &str = "
  --interface1 FILE  8K ROM of an Interface 1, which is plugged in then;
                     without Microdrives, network and serial port
  --cartridge FILE   16K ROM cartridge; it hides the built-in ROM, so --rom
                     can be left out";

/// Emulated seconds if no limit is given: long enough to boot the original
/// ROMs.
const DEFAULT_SECONDS: u64 = 3;

/// Run the program of a model.
///
/// # Arguments
/// * `model` - The model.
///
/// # Returns
/// Success, or failure after an error.
pub fn run_model(model: &Model) -> ExitCode {
    let Model {
        program,
        title,
        rom_count,
        has_extensions,
        ..
    } = model;
    let extension_options = if *has_extensions {
        EXTENSION_OPTIONS
    } else {
        ""
    };
    let (rom, description) = if *rom_count == 1 {
        ("FILE", "FILE         16K ROM image to boot".to_string())
    } else {
        let size = rom_count * ROM_SIZE / 1024;
        let text = format!(
            "FILE...      ROM images to boot, together {size}K: \
             one file, or\n{:21}one for each ROM in their order",
            ""
        );
        ("FILE...", text)
    };
    let usage = format!(
        "Usage: {program} --rom {rom} \
         [--cycles N | --seconds S | --debug MODE] OPTIONS\n\n\
         Emulates a {title}. Without a limit it runs for \
         {DEFAULT_SECONDS} emulated seconds.\n\n  \
         --rom {description}\n{OPTIONS}{extension_options}"
    );
    run_program(program, &usage, |options| run_spectrum(model, options))
}

/// Boot the machine, let it run and write the screenshot.
///
/// # Arguments
/// * `model` - The model.
/// * `options` - Options of the command line.
///
/// # Errors
/// Fails if an option is wrong, a file cannot be read or written, or the ROMs
/// do not have the right size.
fn run_spectrum(
    model: &Model,
    mut options: Options,
) -> Result<(), Box<dyn Error>> {
    let rom_paths: Vec<PathBuf> = options
        .take_values("--rom")
        .into_iter()
        .map(PathBuf::from)
        .collect();
    let extensions = Extensions::take_from(model, &mut options)?;
    let Some(last_rom_path) =
        extensions.cartridge.as_ref().or(rom_paths.last())
    else {
        return Err(UsageError::new("--rom is missing".to_string()).into());
    };
    let default_limit =
        RunLimit::Cycles(DEFAULT_SECONDS * u64::from(model.clock_rate));
    let settings = RunSettings::take_from(&mut options, default_limit)?;
    let picture_path = if settings.is_interactive() {
        options.take_value("--screenshot")
    } else {
        Some(options.take_required("--screenshot")?)
    };
    let setup = Setup {
        has_ula: take_switch(&mut options, "--ula")?,
        has_contention: take_switch(&mut options, "--contention")?,
        has_cartridge: extensions.cartridge.is_some(),
    };
    let tape_path = options.take_value("--tape").map(PathBuf::from);
    let record_path = options.take_value("--record");
    options.check_all_taken()?;

    let rom = read_rom(model, &rom_paths, extensions.cartridge.as_deref())?;
    let mut machine = model.build_machine_with(rom, setup)?;
    if let Some(path) = &extensions.interface1 {
        Interface1::connect(&mut machine, read_file(path)?)?;
    }
    let files = FileAccess::default();
    let drive = TapeDrive::connect(&mut machine, &files);
    // On larger models, the last ROM is the BASIC that programs call.
    let build_program = |path, memory| LoadedProgram { path, memory };
    let mut programs = vec![build_program(last_rom_path.as_path(), None)];
    if let Some(path) = &extensions.interface1 {
        programs.push(build_program(path, Some(interface1::ROM_NAME)));
    }
    if let Some(path) = &tape_path {
        drive.find_rom(&machine)?;
        drive.insert_tape(&UserFile::new(path))?;
        programs.push(build_program(path, None));
    }
    if let Some(path) = record_path {
        drive.find_rom(&machine)?;
        let file = UserFile::new(Path::new(&path));
        drive.start_recording(&file, RecordMode::New, true)?;
    }
    let machine = settings.run(
        machine,
        vec![
            Box::new(BasicTool::new(model.frame_length)),
            Box::new(TapeTool::new(drive)),
            Box::new(ScreenDumpTool::new(files.clone())),
        ],
        &programs,
        &files,
    )?;
    if let Some(path) = picture_path {
        let picture = if setup.has_ula {
            encode_screenshot(&machine)?
        } else {
            encode_screen_memory(&machine, DISPLAY_ADDRESS)?
        };
        write_file(Path::new(&path), &picture)?;
    }
    Ok(())
}

/// Extensions are what the user has plugged in.
#[derive(Default)]
struct Extensions {
    /// File with the ROM of an Interface 1.
    interface1: Option<PathBuf>,
    /// File with a cartridge.
    cartridge: Option<PathBuf>,
}

impl Extensions {
    /// Take the options for them.
    ///
    /// # Arguments
    /// * `model` - The model. Without extensions, the options stay and are
    ///   reported as unknown.
    /// * `options` - Options of the command line.
    ///
    /// # Returns
    /// The extensions.
    ///
    /// # Errors
    /// Fails if both are given.
    fn take_from(
        model: &Model,
        options: &mut Options,
    ) -> Result<Self, UsageError> {
        if !model.has_extensions {
            return Ok(Self::default());
        }
        let mut take = |name| options.take_value(name).map(PathBuf::from);
        let extensions = Self {
            interface1: take("--interface1"),
            cartridge: take("--cartridge"),
        };
        // Both want to replace the ROM. What the hardware does then is not
        // known.
        if extensions.interface1.is_some() && extensions.cartridge.is_some() {
            return Err(UsageError::new(
                "--interface1 and --cartridge cannot be used together"
                    .to_string(),
            ));
        }
        Ok(extensions)
    }
}

/// Read what the CPU finds as its ROM.
///
/// # Arguments
/// * `model` - The model.
/// * `paths` - Files with its ROMs.
/// * `cartridge` - File with a cartridge, which is used instead.
///
/// # Returns
/// The contents, one ROM behind the other.
///
/// # Errors
/// Fails if a file cannot be read or the size is wrong.
fn read_rom(
    model: &Model,
    paths: &[PathBuf],
    cartridge: Option<&Path>,
) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut rom = Vec::new();
    if let Some(path) = cartridge {
        rom = read_file(path)?;
        if rom.len() != ROM_SIZE {
            let size = rom.len();
            let text = format!(
                "a cartridge has {ROM_SIZE} bytes, but the file has {size}"
            );
            return Err(text.into());
        }
        return Ok(rom);
    }
    for path in paths {
        rom.extend(read_file(path)?);
    }
    let size = model.rom_count * ROM_SIZE;
    if rom.len() != size {
        let found = rom.len();
        return Err(format!(
            "the ROM of the {} has {size} bytes, but --rom gives {found}",
            model.title
        )
        .into());
    }
    Ok(rom)
}

/// Take an option that is `on` or `off`.
///
/// # Arguments
/// * `options` - Options of the command line.
/// * `name` - Name of the option, with the dashes.
///
/// # Returns
/// True for `on`, also if the option was not given.
///
/// # Errors
/// Fails if it has another value.
fn take_switch(options: &mut Options, name: &str) -> Result<bool, UsageError> {
    match options.take_value(name).as_deref() {
        None | Some("on") => Ok(true),
        Some("off") => Ok(false),
        Some(other) => {
            Err(UsageError::new(format!("{name} is on or off, not {other}")))
        }
    }
}
