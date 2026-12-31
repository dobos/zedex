//! The debugger command `tape`.

use std::path::Path;

use super::drive::{DRIVE_NAME, RecordMode, TapeDrive};
use crate::debug::{
    Debugger, Goal, StopReason, Suggestion, Tool, ToolError,
    load_matching_symbols,
};
use crate::device::drive::{DriveAction, Request};
use crate::device::keyboard::Key;
use crate::host::files::{FileAccess, UserFile};
use crate::target::platform::spectrum::rom::basic48::basic::{
    IDLE_CHECKS, prepare_line, run_until_address,
};

/// Option of `tape run` that stops at the first instruction of the program.
const STOP_OPTION: &str = "--stop";
/// Label where programs of our assembler start.
const START_NAME: &str = "main";
/// Option of `tape record` that overwrites a file.
const REPLACE_OPTION: &str = "--replace";
/// Ending of the names of tape files.
const FILE_ENDING: &str = "tap";
/// How often another ROM may come past the address of the load routine before
/// the tool gives up.
const LARGEST_DETOUR: u32 = 100;
/// Name for a file without a usable name.
const UNKNOWN_NAME: &str = "unnamed";

/// A tape tool inserts tapes and starts what is on them.
pub struct TapeTool {
    drive: TapeDrive,
    files: FileAccess,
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
        let files = drive.get_files();
        let debug_files = drive
            .get_tape_file()
            .map(|file| files.describe(&file.get_debug_file()))
            .into_iter()
            .collect();
        Self {
            drive,
            files,
            debug_files,
        }
    }
}

impl Tool for TapeTool {
    fn get_name(&self) -> &str {
        DRIVE_NAME
    }

    fn get_arguments(&self) -> &str {
        "[COMMAND]"
    }

    fn list_usages(&self) -> Vec<&str> {
        vec![
            "help",
            "eject",
            "on",
            "off",
            "run [--stop] FILE",
            "play FILE",
            "record [--replace] [--append] [--all] FILE",
            "rec [--replace] [--append] [--all] FILE",
        ]
    }

    fn get_summary(&self) -> &str {
        "load and save with TAP files; see tape help"
    }

    fn is_taking_text(&self) -> bool {
        true
    }

    fn is_endless(&self, arguments: &[&str]) -> bool {
        let text = arguments.first().copied().unwrap_or("");
        let (word, rest) = split_word(text);
        word == "run" && split_word(rest).0 != STOP_OPTION
    }

    fn describe_state(&self) -> String {
        self.drive.describe()
    }

    fn suggest_command(&self, request: &Request) -> Option<Suggestion> {
        if request.drive != DRIVE_NAME {
            return None;
        }
        let name = request.name.as_deref().map(build_file_name);
        if request.action == DriveAction::Save {
            let file = self.find_free_file(name.as_deref());
            return Some(Suggestion {
                command: "tape record ".to_string(),
                replacing_command: format!("tape record {REPLACE_OPTION} "),
                file: Some(self.files.describe(&file)),
                ending: FILE_ENDING.to_string(),
            });
        }
        let file = name
            .map(|name| self.propose_tape(&name))
            .filter(|file| matches!(self.files.check(file), Ok(Some(_))));
        let command = "tape play ".to_string();
        Some(Suggestion {
            replacing_command: command.clone(),
            command,
            file: file.map(|file| self.files.describe(&file)),
            ending: FILE_ENDING.to_string(),
        })
    }

    /// Without a debug file with the label `main`, the beginning is where
    /// the ROM wants the first block of the tape.
    fn start_program(
        &mut self,
        debugger: &mut Debugger,
        path: &str,
        is_pausing: &mut dyn FnMut() -> bool,
    ) -> Result<Option<String>, ToolError> {
        let ending = Path::new(path).extension();
        if !ending.is_some_and(|text| text.eq_ignore_ascii_case(FILE_ENDING)) {
            return Ok(None);
        }
        self.drive.check_rom(debugger.get_machine())?;
        let text = self.insert_program(debugger, path)?;
        let start = self.find_start(debugger).ok();
        self.load_program(debugger, is_pausing)?;
        if let Some(start) = start {
            let state = self.run_to_start(debugger, start, is_pausing);
            if debugger.get_pc() != start {
                let error = format!("{START_NAME} was not reached: {state}");
                return Err(error.into());
            }
        }
        Ok(Some(text))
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
    /// Name a tape file next to the last file.
    ///
    /// # Arguments
    /// * `name` - Its name without ending.
    ///
    /// # Returns
    /// The file. It may not exist.
    fn propose_tape(&self, name: &str) -> UserFile {
        self.drive.propose_file(&format!("{name}.{FILE_ENDING}"))
    }

    /// Find a tape file that does not exist yet.
    ///
    /// # Arguments
    /// * `name` - Its name without ending, if the program has one.
    ///
    /// # Returns
    /// The file, with a number if the name is taken.
    fn find_free_file(&self, name: Option<&str>) -> UserFile {
        let name = name.unwrap_or(UNKNOWN_NAME);
        let mut file = self.propose_tape(name);
        let mut number = 2;
        while matches!(self.files.check(&file), Ok(Some(_))) {
            file = self.propose_tape(&format!("{name}-{number}"));
            number += 1;
        }
        file
    }

    /// Carry out `tape run`.
    ///
    /// # Arguments
    /// * `debugger` - The debugger.
    /// * `text` - The rest of the command.
    /// * `is_pausing` - Function that is asked regularly whether to pause.
    ///
    /// # Returns
    /// Text to show. With `--stop`, it tells why and where the machine
    /// stopped; otherwise the machine is ready to load the program.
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
        let names = self.insert_program(debugger, path)?;
        let start = if is_stopping {
            Some(self.find_start(debugger)?)
        } else {
            None
        };
        self.load_program(debugger, is_pausing)?;
        Ok(match start {
            Some(start) => {
                names + &self.run_to_start(debugger, start, is_pausing)
            }
            None => names,
        })
    }

    /// Insert the tape of a program instead of the last one.
    ///
    /// # Arguments
    /// * `debugger` - The debugger. It forgets the names of earlier tapes.
    /// * `path` - The tape.
    ///
    /// # Returns
    /// Text to show about the names of the program.
    ///
    /// # Errors
    /// Fails if the file is no tape.
    fn insert_program(
        &mut self,
        debugger: &mut Debugger,
        path: &str,
    ) -> Result<String, ToolError> {
        let tape = self.files.locate(path);
        self.drive.insert_tape(&tape)?;
        for name in self.debug_files.drain(..) {
            debugger.symbols.remove_table(&name);
        }
        Ok(self.load_names(debugger, &tape))
    }

    /// Reset the machine and let the ROM load from the tape.
    ///
    /// # Arguments
    /// * `debugger` - The debugger.
    /// * `is_pausing` - Function that is asked regularly whether to pause.
    ///
    /// # Errors
    /// Fails if the machine stops before the first block is wanted.
    fn load_program(
        &self,
        debugger: &mut Debugger,
        is_pausing: &mut dyn FnMut() -> bool,
    ) -> Result<(), ToolError> {
        self.drive.set_on(true);
        debugger.reset();
        self.enter_load_command(debugger, is_pausing)
            .map_err(|error| format!("LOAD \"\" was not entered: {error}"))?;
        Ok(())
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
        let tape = self.files.locate(text);
        let count = self.drive.insert_tape(&tape)?;
        let names = self.load_names(debugger, &tape);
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
                (REPLACE_OPTION, RecordMode::New) => mode = RecordMode::Replace,
                ("--append", RecordMode::New) => mode = RecordMode::Append,
                (REPLACE_OPTION | "--append", _) => {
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
        self.drive.start_recording(
            &self.files.locate(path),
            mode,
            is_for_all,
        )?;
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
    /// * `tape` - The tape.
    ///
    /// # Returns
    /// Text to show; empty if there are no names.
    fn load_names(
        &mut self,
        debugger: &mut Debugger,
        tape: &UserFile,
    ) -> String {
        let debug_file = self.files.describe(&tape.get_debug_file());
        if !self.debug_files.contains(&debug_file) {
            self.debug_files.push(debug_file);
        }
        load_matching_symbols(debugger, &self.files, tape, None)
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

    /// Let the ROM load, and stop when it wants the first block.
    ///
    /// # Arguments
    /// * `debugger` - Debugger with the machine, just reset.
    /// * `is_pausing` - Function that is asked regularly whether to pause.
    ///
    /// # Errors
    /// Fails if the machine stops before that.
    ///
    /// # Details
    /// The 48K gets the line `LOAD ""`. Larger models begin with a menu whose
    /// first line loads from tape. They only need ENTER, which the menu also
    /// takes if the key is held since the reset.
    fn enter_load_command(
        &self,
        debugger: &mut Debugger,
        is_pausing: &mut dyn FnMut() -> bool,
    ) -> Result<(), ToolError> {
        if self.drive.is_rom_visible(debugger.get_machine()) {
            prepare_line(debugger, "LOAD \"\"", is_pausing)?;
        }
        // The first block is wanted while the key is still pressed.
        debugger.get_machine_mut().press_key(Key::Enter);
        let result = self.run_until_loading(debugger, is_pausing);
        debugger.get_machine_mut().release_all_keys();
        if !result? {
            return Err("the ROM does not start to load".into());
        }
        Ok(())
    }

    /// Run until the load routine begins.
    ///
    /// # Arguments
    /// * `debugger` - Debugger with the machine.
    /// * `is_pausing` - Function that is asked regularly whether to pause.
    ///
    /// # Returns
    /// False if this does not happen within some seconds of emulated time.
    ///
    /// # Errors
    /// Fails if the machine stops at a breakpoint or the user pauses it.
    fn run_until_loading(
        &self,
        debugger: &mut Debugger,
        is_pausing: &mut dyn FnMut() -> bool,
    ) -> Result<bool, ToolError> {
        let address = self.drive.get_load_address();
        for _ in 0..LARGEST_DETOUR {
            if !run_until_address(debugger, address, IDLE_CHECKS, is_pausing)? {
                return Ok(false);
            }
            if self.drive.is_rom_visible(debugger.get_machine()) {
                return Ok(true);
            }
            // Another ROM has other code at this address.
            debugger.run(Goal::Steps(1), is_pausing);
        }
        Ok(false)
    }

    /// Run the machine until the program begins.
    ///
    /// # Arguments
    /// * `debugger` - Debugger with the machine.
    /// * `start` - Address of the first instruction.
    /// * `is_pausing` - Function that is asked regularly whether to pause.
    ///
    /// # Returns
    /// Text that tells why and where the machine stopped.
    fn run_to_start(
        &self,
        debugger: &mut Debugger,
        start: u16,
        is_pausing: &mut dyn FnMut() -> bool,
    ) -> String {
        // A breakpoint of the user at the same address has to stay.
        let is_new = !debugger.get_breakpoints().contains(&start);
        debugger.add_breakpoint(start);
        let reason = debugger.run(Goal::Endless, is_pausing);
        if is_new {
            debugger.remove_breakpoint(start);
        }
        let pc = debugger.get_pc();
        let reason = match reason {
            _ if is_new && pc == start => "stopped",
            StopReason::Breakpoint => "breakpoint reached",
            StopReason::Pause => "paused",
            StopReason::Goal | StopReason::Request => "stopped",
        };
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

#[cfg(test)]
#[path = "../../../../../../tests/unit/target/platform/spectrum/device/tape/test_tool.rs"]
mod tests;
