//! A debugger command that enters lines into the original ROM.

use zedex::platform::spectrum::rom::LINE_END;

use crate::debug::{
    Debugger, Goal, Place, StopReason, Tool, ToolError, hold_keys,
};
use crate::device::keyboard::Key;
use crate::machine::Machine;
use crate::target::platform::spectrum::rom::basic48::keywords::{
    KeywordKind, Part, PlacedPart, split_line,
};

/// Start of the loop in which the ROM waits for a key.
const WAIT_ADDRESS: u16 = 0x15DE;
/// The instructions of this loop, to recognize the original ROM.
const WAIT_CODE: [u8; 6] = [0xCD, 0xE6, 0x15, 0xD8, 0x28, 0xFA];
/// Address in the loop that is reached when no key is left to process.
const IDLE_ADDRESS: u16 = 0x15E2;
/// Checks for a timeout before giving up: some seconds of emulated time.
pub(in crate::target::platform::spectrum) const IDLE_CHECKS: u32 = 500;

/// System variable whose bit 3 is clear while the cursor is `K`. Bit 7 is
/// clear after the syntax of a line was checked, and set when it is executed.
const FLAGS: u16 = 0x5C3B;
/// System variable with the cursor mode.
const MODE: u16 = 0x5C41;
/// System variable with the address of the line being edited.
const EDIT_LINE: u16 = 0x5C59;
/// System variable whose bit 3 is set by CAPS LOCK.
const FLAGS_2: u16 = 0x5C6A;
/// System variable whose bit 5 is set during `INPUT`.
const INPUT_FLAGS: u16 = 0x5C71;

/// Bit 3 of `FLAGS` and `FLAGS_2`.
const LETTER_BIT: u8 = 0x08;
/// Bit 7 of `FLAGS`.
const EXECUTION_BIT: u8 = 0x80;
/// Bit 5 of `INPUT_FLAGS`.
const INPUT_BIT: u8 = 0x20;

/// A cursor tells what the next key will enter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cursor {
    /// `K`: a letter gives a command.
    Keyword,
    /// `L` or `C`: a letter gives itself.
    Letter,
    /// `E`: a letter gives a function.
    Extended,
    /// `G`: a letter gives a graphics character.
    Graphics,
}

/// A BASIC tool enters a line as a listing shows it.
///
/// It looks at the variables of the ROM before each key, so it knows which
/// cursor is active.
pub struct BasicTool {
    /// T-states from one frame to the next.
    frame_length: u64,
}

impl BasicTool {
    /// Create the tool.
    ///
    /// # Arguments
    /// * `frame_length` - T-states from one frame of the machine to the next.
    ///
    /// # Returns
    /// The tool.
    pub fn new(frame_length: u64) -> Self {
        Self { frame_length }
    }
}

impl Tool for BasicTool {
    fn get_name(&self) -> &str {
        "basic"
    }

    fn get_arguments(&self) -> &str {
        "LINE"
    }

    fn get_summary(&self) -> &str {
        "enter a line of BASIC, with keywords in upper case"
    }

    fn is_taking_text(&self) -> bool {
        true
    }

    fn run(
        &mut self,
        debugger: &mut Debugger,
        arguments: &[&str],
        is_pausing: &mut dyn FnMut() -> bool,
    ) -> Result<String, ToolError> {
        let line = arguments.first().copied().unwrap_or("").trim_end();
        if line.is_empty() {
            return Err("basic needs a line".into());
        }
        if let Some(request) = debugger.get_machine().get_request() {
            return Err(request.describe().into());
        }
        prepare_line(debugger, line, is_pausing)?;
        let result = enter_keys(debugger, &[Key::Enter], is_pausing)
            .and_then(|()| run_until_idle(debugger, is_pausing));
        if debugger.get_machine().get_request().is_some() {
            return Ok("entered, the program needs a tape\n".to_string());
        }
        let is_idle = result
            .map_err(|error| format!("the line was entered, then {error}"))?;
        if !is_idle {
            return Ok("entered, the program is still running\n".to_string());
        }
        // The next frame shows the finished screen.
        debugger.run(Goal::Cycles(self.frame_length), is_pausing);
        if has_syntax_error(debugger.get_machine()) {
            let message = "syntax error, marked by ? on the screen";
            return Err(message.into());
        }
        Ok("entered\n".to_string())
    }
}

/// Enter a line, except for the ENTER at its end.
///
/// # Arguments
/// * `debugger` - Debugger with the machine.
/// * `line` - The line as a listing shows it.
/// * `is_pausing` - Function that is asked regularly whether to pause.
///
/// # Errors
/// Fails if the ROM does not wait for a line or does not take it, and if the
/// machine stops.
pub(in crate::target::platform::spectrum) fn prepare_line(
    debugger: &mut Debugger,
    line: &str,
    is_pausing: &mut dyn FnMut() -> bool,
) -> Result<(), ToolError> {
    let parts = split_line(line);
    check_characters(debugger.get_machine(), &parts)?;
    prepare_editor(debugger, is_pausing)?;
    for placed in parts {
        let result = enter_part(debugger, placed.part, is_pausing);
        result.map_err(|error| {
            format!("{error}; not entered: {}", &line[placed.start..])
        })?;
    }
    Ok(())
}

/// Check that the keyboard has all characters.
///
/// # Arguments
/// * `machine` - The machine.
/// * `parts` - Parts of the line.
///
/// # Errors
/// Fails if a character cannot be entered.
fn check_characters(
    machine: &Machine,
    parts: &[PlacedPart],
) -> Result<(), String> {
    for placed in parts {
        if let Part::Character(character) = placed.part
            && machine.translate_character(character).is_empty()
        {
            return Err(format!("this machine has no key for {character}"));
        }
    }
    Ok(())
}

/// Get the editor of the ROM ready for a new line.
///
/// # Arguments
/// * `debugger` - Debugger with the machine.
/// * `is_pausing` - Function that is asked regularly whether to pause.
///
/// # Errors
/// Fails if the ROM is another one or does not wait for input.
///
/// # Details
/// Special modes and CAPS LOCK are switched off. What is left of an earlier
/// line is deleted, but not while a program waits for `INPUT`.
fn prepare_editor(
    debugger: &mut Debugger,
    is_pausing: &mut dyn FnMut() -> bool,
) -> Result<(), ToolError> {
    check_basic(debugger.get_machine())?;
    wait_for_editor(debugger, is_pausing)?;
    match read_cursor(debugger.get_machine()) {
        Cursor::Extended => enter_keys(debugger, &[Key::Tab], is_pausing)?,
        Cursor::Graphics => {
            enter_keys(
                debugger,
                &[Key::Shift, Key::Character('9')],
                is_pausing,
            )?;
        }
        Cursor::Keyword | Cursor::Letter => {}
    }
    if debugger.get_machine().peek_memory(FLAGS_2) & LETTER_BIT != 0 {
        enter_keys(debugger, &[Key::Shift, Key::Character('2')], is_pausing)?;
    }
    if debugger.get_machine().peek_memory(INPUT_FLAGS) & INPUT_BIT != 0 {
        return Ok(());
    }
    wait_for_editor(debugger, is_pausing)?;
    let mut length = measure_edit_line(debugger.get_machine());
    while length > 0 {
        enter_keys(debugger, &[Key::Backspace], is_pausing)?;
        wait_for_editor(debugger, is_pausing)?;
        let new_length = measure_edit_line(debugger.get_machine());
        if new_length >= length {
            return Err("the editor contains text that must go first".into());
        }
        length = new_length;
    }
    Ok(())
}

/// Check that the BASIC of the 48K is visible.
///
/// # Arguments
/// * `machine` - The machine.
///
/// # Errors
/// Fails if the machine does not have it, or shows another ROM now.
fn check_basic(machine: &Machine) -> Result<(), ToolError> {
    let size = WAIT_CODE.len();
    if machine.copy_memory(WAIT_ADDRESS, size as u16) == WAIT_CODE {
        return Ok(());
    }
    let start = usize::from(WAIT_ADDRESS);
    let map = machine.get_memory_map();
    let has_basic = map.list_memories().into_iter().any(|memory| {
        let code = map.get_bytes(memory).get(start..start + size);
        code == Some(&WAIT_CODE)
    });
    Err(if has_basic {
        "basic works only in 48 BASIC, which is in the menu; use type".into()
    } else {
        "basic needs the original 48K ROM; use type".into()
    })
}

/// Enter one part of a line.
///
/// # Arguments
/// * `debugger` - Debugger with the machine.
/// * `part` - The part.
/// * `is_pausing` - Function that is asked regularly whether to pause.
///
/// # Errors
/// Fails if the active cursor does not allow this part.
fn enter_part(
    debugger: &mut Debugger,
    part: Part,
    is_pausing: &mut dyn FnMut() -> bool,
) -> Result<(), ToolError> {
    wait_for_editor(debugger, is_pausing)?;
    let machine = debugger.get_machine();
    let cursor = read_cursor(machine);
    let strokes = match part {
        Part::Keyword(KeywordKind::Command, key) => {
            if cursor != Cursor::Keyword {
                return Err("the ROM takes no command here".into());
            }
            vec![vec![Key::Character(key)]]
        }
        Part::Keyword(KeywordKind::Symbol, key) => {
            vec![vec![Key::Control, Key::Character(key)]]
        }
        Part::Keyword(KeywordKind::Extended, key) => {
            vec![vec![Key::Tab], vec![Key::Character(key)]]
        }
        Part::Keyword(KeywordKind::ExtendedSymbol, key) => {
            vec![vec![Key::Tab], vec![Key::Control, Key::Character(key)]]
        }
        Part::Character(character) => {
            if cursor == Cursor::Keyword && character.is_ascii_alphabetic() {
                return Err("the ROM expects a command here".into());
            }
            machine.translate_character(character)
        }
    };
    for keys in strokes {
        wait_for_editor(debugger, is_pausing)?;
        enter_keys(debugger, &keys, is_pausing)?;
    }
    Ok(())
}

/// Press keys together and release them.
///
/// # Arguments
/// * `debugger` - Debugger with the machine.
/// * `keys` - The keys.
/// * `is_pausing` - Function that is asked regularly whether to pause.
///
/// # Errors
/// Fails if the machine stops at a breakpoint or the user pauses it.
fn enter_keys(
    debugger: &mut Debugger,
    keys: &[Key],
    is_pausing: &mut dyn FnMut() -> bool,
) -> Result<(), ToolError> {
    match hold_keys(debugger, keys, is_pausing) {
        StopReason::Goal => Ok(()),
        StopReason::Breakpoint => {
            Err("stopped at a breakpoint; release lets go of keys".into())
        }
        StopReason::Pause => Err("paused; release lets go of keys".into()),
        StopReason::Request => Err("the program needs a tape".into()),
    }
}

/// Run until the editor waits for a key.
///
/// # Arguments
/// * `debugger` - Debugger with the machine.
/// * `is_pausing` - Function that is asked regularly whether to pause.
///
/// # Errors
/// Fails if this takes too long.
fn wait_for_editor(
    debugger: &mut Debugger,
    is_pausing: &mut dyn FnMut() -> bool,
) -> Result<(), ToolError> {
    if run_until_idle(debugger, is_pausing)? {
        Ok(())
    } else {
        Err("the ROM does not wait for input".into())
    }
}

/// Run until the ROM has nothing to do but wait for a key.
///
/// # Arguments
/// * `debugger` - Debugger with the machine.
/// * `is_pausing` - Function that is asked regularly whether to pause.
///
/// # Returns
/// False if the ROM is still busy after some seconds of emulated time.
///
/// # Errors
/// Fails if the machine stops at a breakpoint or the user pauses it.
///
/// # Details
/// Only then has the ROM drawn the line and chosen the cursor.
fn run_until_idle(
    debugger: &mut Debugger,
    is_pausing: &mut dyn FnMut() -> bool,
) -> Result<bool, ToolError> {
    run_until_place(debugger, IDLE_ADDRESS.into(), IDLE_CHECKS, is_pausing)
}

/// Run until a place is reached, but only for a certain time.
///
/// # Arguments
/// * `debugger` - Debugger with the machine.
/// * `place` - The place.
/// * `limit` - The time, in checks of the debugger for a pause. Each is some
///   10 milliseconds of emulated time.
/// * `is_pausing` - Function that is asked regularly whether to pause.
///
/// # Returns
/// False if the place was not reached in this time.
///
/// # Errors
/// Fails if the machine stops at a breakpoint or the user pauses it.
pub(in crate::target::platform::spectrum) fn run_until_place(
    debugger: &mut Debugger,
    place: Place,
    limit: u32,
    is_pausing: &mut dyn FnMut() -> bool,
) -> Result<bool, ToolError> {
    let mut checks = 0;
    let mut is_paused = false;
    let reason = debugger.run(Goal::Place(place), &mut || {
        checks += 1;
        is_paused = is_pausing();
        is_paused || checks > limit
    });
    match reason {
        StopReason::Goal => Ok(true),
        StopReason::Pause if is_paused => Err("paused".into()),
        StopReason::Pause => Ok(false),
        StopReason::Breakpoint => Err("stopped at a breakpoint".into()),
        StopReason::Request => Err("the program needs a tape".into()),
    }
}

/// Check whether the ROM has rejected the line that was entered.
///
/// # Arguments
/// * `machine` - The machine.
///
/// # Returns
/// True if the line has a syntax error. It is then still in the editor.
fn has_syntax_error(machine: &Machine) -> bool {
    let is_executed = machine.peek_memory(FLAGS) & EXECUTION_BIT != 0;
    !is_executed && measure_edit_line(machine) > 0
}

/// Find out which cursor is active.
///
/// # Arguments
/// * `machine` - The machine.
///
/// # Returns
/// The cursor.
fn read_cursor(machine: &Machine) -> Cursor {
    match machine.peek_memory(MODE) {
        0 if machine.peek_memory(FLAGS) & LETTER_BIT == 0 => Cursor::Keyword,
        0 => Cursor::Letter,
        1 => Cursor::Extended,
        _ => Cursor::Graphics,
    }
}

/// Measure the line in the editor.
///
/// # Arguments
/// * `machine` - The machine.
///
/// # Returns
/// Its length in bytes.
fn measure_edit_line(machine: &Machine) -> usize {
    let low = machine.peek_memory(EDIT_LINE);
    let high = machine.peek_memory(EDIT_LINE + 1);
    let start = u16::from_le_bytes([low, high]);
    (start..=0xFFFF)
        .take_while(|address| machine.peek_memory(*address) != LINE_END)
        .count()
}
