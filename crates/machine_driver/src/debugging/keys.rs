//! Commands that press keys of the machine.

use emulator::debugger::{Goal, StopReason};
use emulator::keyboard::Key;

use super::commands::{CommandResult, check_count, run_to_goal};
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
        check_key(session, key, name)?;
        keys.push(key);
    }
    let reason = hold_keys(session, &keys);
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
    for character in text.chars() {
        let key = Key::Character(character);
        check_key(session, key, &character.to_string())?;
    }
    let mut reason = StopReason::Goal;
    let mut characters = text.chars();
    while reason == StopReason::Goal {
        let Some(character) = characters.next() else {
            break;
        };
        reason = hold_keys(session, &[Key::Character(character)]);
    }
    Ok(describe_end(session, reason, characters.as_str()))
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

/// Check that the machine has a key.
///
/// # Arguments
/// * `session` - The session.
/// * `key` - The key.
/// * `name` - Its name for the message.
///
/// # Errors
/// Fails if it has no such key.
fn check_key(session: &Session, key: Key, name: &str) -> Result<(), String> {
    if session.debugger.get_machine().has_key(key) {
        Ok(())
    } else {
        Err(format!("this machine has no key for {name}"))
    }
}

/// Press keys together, hold them for a while and release them.
///
/// # Arguments
/// * `session` - The session.
/// * `keys` - The keys.
///
/// # Returns
/// Why the machine stopped.
///
/// # Details
/// At a breakpoint or a pause the keys stay pressed, so that the program can
/// be followed while it reads them.
fn hold_keys(session: &mut Session, keys: &[Key]) -> StopReason {
    let machine = session.debugger.get_machine_mut();
    let clock_rate = u64::from(machine.get_clock_rate());
    machine.release_all_keys();
    for key in keys {
        machine.press_key(*key);
    }
    let goal = Goal::Cycles(clock_rate * HOLD_TIME / 1000);
    let reason = run_to_goal(session, goal);
    if reason != StopReason::Goal {
        return reason;
    }
    session.debugger.get_machine_mut().release_all_keys();
    run_to_goal(session, Goal::Cycles(clock_rate * PAUSE_TIME / 1000))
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
    if reason != StopReason::Goal {
        text += "keys may still be pressed; release ends that\n";
        if !rest.is_empty() {
            text += &format!("not typed: {rest}\n");
        }
    }
    text
}
