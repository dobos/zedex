//! The debugger command `tape`.

use std::path::{Path, PathBuf};

use emulator::debugger::{Debugger, Goal, StopReason, Tool, ToolError};
use emulator::drive::{DriveAction, Request};
use emulator::keyboard::Key;
use machine_driver::debugging::{get_debug_path, load_matching_symbols};

use super::drive::{DRIVE_NAME, RecordMode, TapeDrive};
use crate::basic::{prepare_line, run_until_address};

/// Option of `tape run` that stops at the first instruction of the program.
const STOP_OPTION: &str = "--stop";
/// Label where programs of our assembler start.
const START_NAME: &str = "main";
/// Ending of the names of tape files.
const FILE_ENDING: &str = "tap";
/// Name for a file without a usable name.
const UNKNOWN_NAME: &str = "unnamed";

/// A tape tool inserts tapes and starts what is on them.
pub struct TapeTool {
    drive: TapeDrive,
    /// The debug files of the tapes, whether they exist or not.
    debug_files: Vec<String>,
}

impl TapeTool {
    /// Create the tool.
    ///
    /// # Arguments
    /// * `drive` - The drive that is connected to the machine.
    ///
    /// # Returns
    /// The tool.
    pub fn new(drive: TapeDrive) -> Self {
        let tape_path = drive.get_tape_path();
        let debug_files = tape_path
            .map(|path| get_debug_path(&path).display().to_string())
            .into_iter()
            .collect();
        Self { drive, debug_files }
    }
}

impl Tool for TapeTool {
    fn get_name(&self) -> &str {
        DRIVE_NAME
    }

    fn get_arguments(&self) -> &str {
        "[COMMAND]"
    }

    fn get_summary(&self) -> &str {
        "load and save with TAP files; see tape help"
    }

    fn is_taking_text(&self) -> bool {
        true
    }

    fn is_endless(&self, arguments: &[&str]) -> bool {
        let text = arguments.first().copied().unwrap_or("");
        split_word(text).0 == "run"
    }

    fn suggest_command(&self, request: &Request) -> Option<String> {
        if request.drive != DRIVE_NAME {
            return None;
        }
        let directory = self.drive.get_directory();
        let name = request.name.as_deref().map(build_file_name);
        if request.action == DriveAction::Save {
            let name = name.unwrap_or(UNKNOWN_NAME.to_string());
            let path = find_free_path(&directory, &name);
            return Some(format!("tape record {}", path.display()));
        }
        let path = name
            .map(|name| directory.join(name).with_added_extension(FILE_ENDING))
            .filter(|path| path.exists());
        Some(match path {
            Some(path) => format!("tape play {}", path.display()),
            None => "tape play ".to_string(),
        })
    }

    fn run(
        &mut self,
        debugger: &mut Debugger,
        arguments: &[&str],
        is_pausing: &mut dyn FnMut() -> bool,
    ) -> Result<String, ToolError> {
        let (word, rest) = split_word(arguments.first().copied().unwrap_or(""));
        if !["", "help", "eject", "on", "off"].contains(&word) {
            self.drive.check_rom(debugger.get_machine())?;
        }
        if ["", "help", "eject", "on", "off"].contains(&word)
            && !rest.is_empty()
        {
            return Err(format!("nothing is expected behind {word}").into());
        }
        match word {
            "" => {}
            "help" => return Ok(HELP.to_string()),
            "run" => return self.run_tape(debugger, rest, is_pausing),
            "play" => return self.play_tape(debugger, rest),
            "record" | "rec" => return self.record_tape(debugger, rest),
            "eject" => self.drive.eject(),
            "on" => self.drive.set_on(true),
            "off" => self.drive.set_on(false),
            _ => {
                return Err(format!(
                    "tape has no command {word}, try tape help; \
                     tape run FILE starts a program"
                )
                .into());
            }
        }
        Ok(self.drive.describe())
    }
}

/// Description of the commands.
const HELP: &str = "\
tape                        show the files and the position
tape run [--stop] FILE      reset, load the program and run; --stop: stop at
                            its label main
tape play FILE              insert a tape; the program reads it when it wants
tape record [OPTIONS] FILE  the next SAVE goes to this file; short: rec
     --replace              overwrite the file if it exists
     --append               add to the file if it exists
     --all                  not only the next SAVE, but all
tape eject                  take out the tape and end the recording
tape off                    let the ROM read and write the signal itself
tape on                     serve the ROM again
";

impl TapeTool {
    /// Carry out `tape run`.
    ///
    /// # Arguments
    /// * `debugger` - The debugger.
    /// * `text` - The rest of the command.
    /// * `is_pausing` - Function that is asked regularly whether to pause.
    ///
    /// # Returns
    /// Text that tells why and where the machine stopped.
    ///
    /// # Errors
    /// Fails if the file is no tape or cannot be started.
    fn run_tape(
        &mut self,
        debugger: &mut Debugger,
        text: &str,
        is_pausing: &mut dyn FnMut() -> bool,
    ) -> Result<String, ToolError> {
        let (path, is_stopping) = match split_word(text) {
            (STOP_OPTION, path) => (path, true),
            _ => (text, false),
        };
        if path.is_empty() {
            return Err("tape run needs a file".into());
        }
        let path = Path::new(path);
        self.drive.insert_tape(path)?;
        for file in self.debug_files.drain(..) {
            debugger.symbols.remove_table(&file);
        }
        let names = self.load_names(debugger, path);
        let start = if is_stopping {
            Some(self.find_start(debugger)?)
        } else {
            None
        };
        self.drive.set_on(true);
        debugger.reset();
        self.enter_load_command(debugger, is_pausing)
            .map_err(|error| format!("LOAD \"\" was not entered: {error}"))?;
        Ok(names + &self.run_program(debugger, start, is_pausing))
    }

    /// Carry out `tape play`.
    ///
    /// # Arguments
    /// * `debugger` - The debugger.
    /// * `text` - The file.
    ///
    /// # Returns
    /// Text to show.
    ///
    /// # Errors
    /// Fails if the file is no tape.
    ///
    /// # Details
    /// The names of earlier tapes stay, because a program can be on several
    /// tapes.
    fn play_tape(
        &mut self,
        debugger: &mut Debugger,
        text: &str,
    ) -> Result<String, ToolError> {
        if text.is_empty() {
            return Err("tape play needs a file".into());
        }
        let path = Path::new(text);
        let count = self.drive.insert_tape(path)?;
        let names = self.load_names(debugger, path);
        let hint = describe_next_step(debugger);
        Ok(format!("{names}{text}: {count} blocks (decimal){hint}\n"))
    }

    /// Carry out `tape record`.
    ///
    /// # Arguments
    /// * `debugger` - The debugger.
    /// * `text` - Options and the file.
    ///
    /// # Returns
    /// Text to show.
    ///
    /// # Errors
    /// Fails if an option is unknown or the file exists.
    fn record_tape(
        &self,
        debugger: &Debugger,
        text: &str,
    ) -> Result<String, ToolError> {
        let mut mode = RecordMode::New;
        let mut is_for_all = false;
        let mut path = text;
        while path.starts_with("--") {
            let (option, rest) = split_word(path);
            match (option, mode) {
                ("--replace", RecordMode::New) => mode = RecordMode::Replace,
                ("--append", RecordMode::New) => mode = RecordMode::Append,
                ("--replace" | "--append", _) => {
                    let message = "use only one of --replace and --append";
                    return Err(message.into());
                }
                ("--all", _) => is_for_all = true,
                _ => {
                    let message = format!("tape record has no option {option}");
                    return Err(message.into());
                }
            }
            path = rest;
        }
        if path.is_empty() {
            return Err("tape record needs a file".into());
        }
        self.drive
            .start_recording(Path::new(path), mode, is_for_all)?;
        let range = if is_for_all {
            "everything that is saved"
        } else {
            "the next file that is saved"
        };
        let hint = describe_next_step(debugger);
        Ok(format!("{range} goes to {path}{hint}\n"))
    }

    /// Load the names that belong to a tape.
    ///
    /// # Arguments
    /// * `debugger` - The debugger.
    /// * `path` - The tape.
    ///
    /// # Returns
    /// Text to show; empty if there are no names.
    fn load_names(&mut self, debugger: &mut Debugger, path: &Path) -> String {
        let debug_file = get_debug_path(path).display().to_string();
        if !self.debug_files.contains(&debug_file) {
            self.debug_files.push(debug_file);
        }
        load_matching_symbols(debugger, path, None)
    }

    /// Find the first instruction of the program on the tape.
    ///
    /// # Arguments
    /// * `debugger` - The debugger with the names of the program.
    ///
    /// # Returns
    /// Its address.
    ///
    /// # Errors
    /// Fails if there is no debug file with the label `main`.
    fn find_start(&self, debugger: &Debugger) -> Result<u16, String> {
        let file = self.debug_files.last().map_or("", String::as_str);
        debugger
            .symbols
            .find_value_in(file, START_NAME)
            .and_then(|address| u16::try_from(address).ok())
            .ok_or_else(|| {
                format!("{STOP_OPTION} needs the label {START_NAME} in {file}")
            })
    }

    /// Enter `LOAD ""` and stop when the ROM wants the first block.
    ///
    /// # Arguments
    /// * `debugger` - Debugger with the machine, just reset.
    /// * `is_pausing` - Function that is asked regularly whether to pause.
    ///
    /// # Errors
    /// Fails if the machine stops before that.
    fn enter_load_command(
        &self,
        debugger: &mut Debugger,
        is_pausing: &mut dyn FnMut() -> bool,
    ) -> Result<(), ToolError> {
        prepare_line(debugger, "LOAD \"\"", is_pausing)?;
        // The first block is wanted while the key is still pressed.
        debugger.get_machine_mut().press_key(Key::Enter);
        let address = self.drive.get_load_address();
        let result = run_until_address(debugger, address, is_pausing);
        debugger.get_machine_mut().release_all_keys();
        if !result? {
            return Err("the ROM does not start to load".into());
        }
        Ok(())
    }

    /// Run the machine after the program has been asked for.
    ///
    /// # Arguments
    /// * `debugger` - Debugger with the machine.
    /// * `start` - Address at which to stop once, or nothing.
    /// * `is_pausing` - Function that is asked regularly whether to pause.
    ///
    /// # Returns
    /// Text that tells why and where the machine stopped.
    fn run_program(
        &self,
        debugger: &mut Debugger,
        start: Option<u16>,
        is_pausing: &mut dyn FnMut() -> bool,
    ) -> String {
        // A breakpoint of the user at the same address has to stay.
        let own_breakpoint = start
            .filter(|address| !debugger.get_breakpoints().contains(address));
        if let Some(address) = own_breakpoint {
            debugger.add_breakpoint(address);
        }
        let reason = debugger.run(Goal::Endless, is_pausing);
        let pc = debugger.get_pc();
        let reason = match reason {
            _ if own_breakpoint == Some(pc) => "stopped",
            StopReason::Breakpoint => "breakpoint reached",
            StopReason::Pause => "paused",
            StopReason::Goal | StopReason::Request => "stopped",
        };
        if let Some(address) = own_breakpoint {
            debugger.remove_breakpoint(address);
        }
        let place = match debugger.symbols.describe_address(pc) {
            Some(name) => format!("{pc:04X} {name}"),
            None => format!("{pc:04X}"),
        };
        format!("{reason} at {place}\n{}", self.drive.describe())
    }
}

/// Split the first word from a text.
///
/// # Arguments
/// * `text` - The text.
///
/// # Returns
/// The word and the rest, without spaces around them.
fn split_word(text: &str) -> (&str, &str) {
    let text = text.trim();
    match text.split_once(char::is_whitespace) {
        Some((word, rest)) => (word, rest.trim_start()),
        None => (text, ""),
    }
}

/// Tell the user how to go on after a file was chosen.
///
/// # Arguments
/// * `debugger` - The debugger.
///
/// # Returns
/// The end of a line, empty if the program does not wait for the file.
fn describe_next_step(debugger: &Debugger) -> &'static str {
    match debugger.get_machine().get_request() {
        Some(_) => "; enter run to go on",
        None => "",
    }
}

/// Build the name of a file from a name on the Spectrum.
///
/// # Arguments
/// * `name` - The name.
///
/// # Returns
/// The name without ending. Characters that could cause trouble on the PC
/// are replaced.
fn build_file_name(name: &str) -> String {
    let is_safe = |character: char| {
        character.is_ascii_alphanumeric() || " -_.".contains(character)
    };
    let replace = |character| if is_safe(character) { character } else { '_' };
    let name: String = name.trim().chars().map(replace).collect();
    match name.chars().next() {
        None => UNKNOWN_NAME.to_string(),
        // Hidden files and options begin like this.
        Some('.' | '-') => format!("_{}", &name[1..]),
        Some(_) => name,
    }
}

/// Find a file that does not exist yet.
///
/// # Arguments
/// * `directory` - Where it will be.
/// * `name` - Its name without ending.
///
/// # Returns
/// The path, with a number if the name is taken.
fn find_free_path(directory: &Path, name: &str) -> PathBuf {
    let build_path =
        |name: &str| directory.join(name).with_added_extension(FILE_ENDING);
    let mut path = build_path(name);
    let mut number = 2;
    while path.exists() {
        path = build_path(&format!("{name}-{number}"));
        number += 1;
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Verify that names of the Spectrum become harmless file names.
    #[test]
    fn verify_file_names() {
        for (name, expected) in [
            ("level2", "level2"),
            ("my game", "my game"),
            ("a/b\\c:d", "a_b_c_d"),
            ("../x", "_._x"),
            ("--all", "_-all"),
            ("5£", "5_"),
            ("", "unnamed"),
        ] {
            assert_eq!(build_file_name(name), expected);
        }
    }

    /// Verify that existing files are left alone.
    #[test]
    fn verify_free_path() {
        let directory = Path::new(env!("CARGO_MANIFEST_DIR"));
        let path = find_free_path(directory, "new v1.0");
        assert_eq!(path, directory.join("new v1.0.tap"));
    }
}
