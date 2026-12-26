//! Commands that press keys of the machine.

use emulator::debugger::{Debugger, Goal, StopReason};
use emulator::keyboard::Key;
use emulator::machine::Machine;

use super::commands::{CommandResult, check_count};
use super::session::Session;

/// Milliseconds for which a key is held.
const HOLD_TIME: u64 = 60;
/// Milliseconds between two keys. The original Spectrum ROM needs 100 to
/// notice that the same key was pressed again.
const PAUSE_TIME: u64 = 140;

/// Carry out `press`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - Names of the keys to hold together.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if a key is unknown.
pub fn press_keys(session: &mut Session, arguments: &[&str]) -> CommandResult {
    if arguments.is_empty() {
        return Err("press needs the name of a key".into());
    }
    let mut keys = Vec::new();
    for name in arguments {
        let key = Key::from_name(name)
            .ok_or_else(|| format!("there is no key {name}"))?;
        if !session.debugger.get_machine().has_key(key) {
            return Err(format!("this machine has no key for {name}").into());
        }
        keys.push(key);
    }
    let reason = press_and_release(session, &keys);
    Ok(describe_end(session, reason, ""))
}

/// Carry out `type`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - Not used, because they do not show the spaces.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if the keyboard lacks a character. Nothing is typed then.
pub fn type_text(session: &mut Session, _arguments: &[&str]) -> CommandResult {
    let text = session.argument_text.clone();
    if text.is_empty() {
        return Err("type needs a text".into());
    }
    let characters = parse_characters(session.debugger.get_machine(), &text)?;
    for character in characters {
        for keys in character.strokes {
            let reason = press_and_release(session, &keys);
            if reason != StopReason::Goal {
                let rest = &text[character.end..];
                return Ok(describe_end(session, reason, rest));
            }
        }
    }
    Ok(describe_end(session, StopReason::Goal, ""))
}

/// A typed character knows the keys that enter it.
struct TypedCharacter {
    /// Keys to hold together, for each stroke.
    strokes: Vec<Vec<Key>>,
    /// Offset in the text behind the character.
    end: usize,
}

/// Translate a text into key strokes.
///
/// # Arguments
/// * `machine` - Machine whose keyboard is used.
/// * `text` - The text. `\n` stands for Enter and `\\` for a backslash.
///
/// # Returns
/// The characters in order.
///
/// # Errors
/// Fails if the keyboard lacks a character or a backslash stands alone.
fn parse_characters(
    machine: &Machine,
    text: &str,
) -> Result<Vec<TypedCharacter>, String> {
    let mut typed = Vec::new();
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        let mut strokes = machine.translate_character(character);
        if character == '\\' {
            match characters.next() {
                Some('\\') => {}
                Some('n') if machine.has_key(Key::Enter) => {
                    strokes = vec![vec![Key::Enter]];
                }
                Some('n') => strokes.clear(),
                _ => return Err("write \\\\ for a backslash".to_string()),
            }
        }
        if strokes.is_empty() {
            return Err(format!("this machine has no key for {character}"));
        }
        let end = text.len() - characters.as_str().len();
        typed.push(TypedCharacter { strokes, end });
    }
    Ok(typed)
}

/// Carry out `release`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - None expected.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if there are arguments.
pub fn release_keys(
    session: &mut Session,
    arguments: &[&str],
) -> CommandResult {
    check_count(arguments, 0, 0)?;
    session.debugger.get_machine_mut().release_all_keys();
    Ok("all keys released\n".to_string())
}

/// Press and release keys until the user pauses the machine.
///
/// # Arguments
/// * `session` - The session.
/// * `keys` - The keys to hold together.
///
/// # Returns
/// Why the machine stopped.
fn press_and_release(session: &mut Session, keys: &[Key]) -> StopReason {
    let console = &mut *session.console;
    hold_keys(session.debugger, keys, &mut || console.is_pausing())
}

/// Press keys together, hold them for a while and release them.
///
/// # Arguments
/// * `debugger` - Debugger with the machine.
/// * `keys` - The keys.
/// * `is_pausing` - Function that is asked regularly whether to pause.
///
/// # Returns
/// Why the machine stopped.
///
/// # Details
/// At a breakpoint or a pause the keys stay pressed, so that the program can
/// be followed while it reads them. If the program needs a tape or disk,
/// they are released, because the user has to act first.
pub fn hold_keys(
    debugger: &mut Debugger,
    keys: &[Key],
    is_pausing: &mut dyn FnMut() -> bool,
) -> StopReason {
    let machine = debugger.get_machine_mut();
    let clock_rate = u64::from(machine.get_clock_rate());
    machine.release_all_keys();
    for key in keys {
        machine.press_key(*key);
    }
    let goal = Goal::Cycles(clock_rate * HOLD_TIME / 1000);
    let reason = debugger.run(goal, is_pausing);
    if matches!(reason, StopReason::Breakpoint | StopReason::Pause) {
        return reason;
    }
    debugger.get_machine_mut().release_all_keys();
    if reason == StopReason::Request {
        return reason;
    }
    let goal = Goal::Cycles(clock_rate * PAUSE_TIME / 1000);
    debugger.run(goal, is_pausing)
}

/// Describe where the machine stopped and what is left to do.
///
/// # Arguments
/// * `session` - The session.
/// * `reason` - Why it stopped.
/// * `rest` - Text that was not typed.
///
/// # Returns
/// The description.
fn describe_end(session: &Session, reason: StopReason, rest: &str) -> String {
    let mut text = session.describe_stop(reason);
    if matches!(reason, StopReason::Breakpoint | StopReason::Pause) {
        text += "keys may still be pressed; release ends that\n";
    }
    if !rest.is_empty() {
        text += &format!("not typed: {rest}\n");
    }
    text
}
