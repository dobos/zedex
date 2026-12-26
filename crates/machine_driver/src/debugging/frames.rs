//! Commands that show the calls and what they have left on the stack.

use emulator::debugger::StackFrame;
use emulator::debugger::symbols::Symbols;

use super::commands::{
    CommandResult, DEFAULT_LINES, check_count, parse_optional, take_raw_option,
};
use super::session::Session;
use super::text::{
    format_address, format_instruction, format_source_lines,
    format_source_places, parse_number,
};

/// Values below this one are not shown as names, because they are rarely
/// addresses.
const LOWEST_NAMED_VALUE: u16 = 0x100;

/// Carry out `calls`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - None expected.
///
/// # Returns
/// Text to show, the innermost call first.
///
/// # Errors
/// Fails if there are arguments.
pub fn show_calls(session: &mut Session, arguments: &[&str]) -> CommandResult {
    let (symbols, arguments) =
        take_raw_option(&session.debugger.symbols, arguments);
    check_count(&arguments, 0, 0)?;
    let frames = session.debugger.list_frames();
    if frames.len() == 1 {
        return Ok("no calls\n".to_string());
    }
    let mut text = String::new();
    for (number, frame) in frames.iter().enumerate() {
        let mark = if number == session.frame { '>' } else { ' ' };
        text += &format!("{mark}{number:2X}  ");
        text += &match frame.entry {
            Some(call) => format!(
                "{}  {} {}, returns to {}\n",
                format_address(symbols, call.target),
                if call.is_interrupt {
                    "interrupted at"
                } else {
                    "called from"
                },
                format_address(symbols, call.origin),
                format_address(symbols, call.return_address)
            ),
            None => format!(
                "{}  first call known\n",
                format_address(symbols, frame.address)
            ),
        };
    }
    Ok(text)
}

/// Carry out `up`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - None expected.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if there are arguments or no caller is known.
pub fn select_caller(
    session: &mut Session,
    arguments: &[&str],
) -> CommandResult {
    check_count(arguments, 0, 0)?;
    select_frame(session, session.frame + 1)
}

/// Carry out `down`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - None expected.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if there are arguments or the current routine is selected already.
pub fn select_called(
    session: &mut Session,
    arguments: &[&str],
) -> CommandResult {
    check_count(arguments, 0, 0)?;
    let number = session.frame.checked_sub(1);
    select_frame(session, number.ok_or("this is the innermost frame")?)
}

/// Carry out `frame`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - Number of the frame as in `calls`, or nothing to show the
///   selected one.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if there is no such frame.
pub fn show_frame(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 0, 1)?;
    let number = match arguments.first() {
        Some(text) => parse_number(session.debugger, text)? as usize,
        None => session.frame,
    };
    select_frame(session, number)
}

/// Select a frame and describe it.
///
/// # Arguments
/// * `session` - The session.
/// * `number` - Its number, 0 for the current routine.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if there is no such frame. The selection stays then.
fn select_frame(session: &mut Session, number: usize) -> CommandResult {
    let frames = session.debugger.list_frames();
    let last = frames.len() - 1;
    let Some(frame) = frames.get(number) else {
        return Err(format!("the last frame is {last:X}").into());
    };
    session.frame = number;
    let symbols = &session.debugger.symbols;
    let state = match number.checked_sub(1).and_then(|n| frames[n].entry) {
        Some(call) if call.is_interrupt => "interrupted at",
        Some(_) => "calling at",
        None => "now at",
    };
    let instruction = session.debugger.disassemble(frame.address);
    let place = match symbols.describe_address(frame.address) {
        Some(name) => format!("{name}:\n"),
        None => String::new(),
    };
    Ok(format!(
        "frame {number:X} of {last:X}, {state}\n{place}{}{}",
        format_source_lines(symbols, frame.address),
        format_instruction(symbols, &instruction)
    ))
}

/// Carry out `stack`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - Number of values.
///
/// # Returns
/// Text to show, from the top of the stack in the selected frame.
///
/// # Errors
/// Fails if the arguments are wrong.
///
/// # Details
/// Return addresses are known from the recorded calls. If the number of bytes
/// before one is odd, the first byte stands alone, because routines make room
/// for single bytes at the top.
pub fn show_stack(session: &mut Session, arguments: &[&str]) -> CommandResult {
    let (symbols, arguments) =
        take_raw_option(&session.debugger.symbols, arguments);
    check_count(&arguments, 0, 1)?;
    let count = parse_optional(session, arguments.first(), DEFAULT_LINES)?;
    let machine = session.debugger.get_machine();
    let registers = &machine.cpu.registers;
    let pointers = [
        ("sp", registers.sp),
        ("ix", registers.ix),
        ("iy", registers.iy),
    ];
    let frames = session.debugger.list_frames();
    let mut number = session.frame;
    let mut address = u32::from(frames[number].stack_start);
    let mut text = format_frame_title(symbols, number, &frames[number]);
    for _ in 0..count {
        let Ok(place) = u16::try_from(address) else {
            break;
        };
        let entry = frames[number].entry;
        let slot = entry.map(|call| u32::from(call.stack_address));
        let is_single = place == u16::MAX
            || slot
                .is_some_and(|slot| slot > address && slot % 2 != address % 2);
        let low = machine.peek_memory(place);
        let high = machine.peek_memory(place.wrapping_add(1));
        let value = u16::from_le_bytes([low, high]);
        let shown = if is_single {
            format!("{low:02X}")
        } else {
            format!("{value:04X}")
        };
        let mut notes = Vec::new();
        let is_return = slot == Some(address);
        if is_return {
            let kind = match entry {
                Some(call) if call.is_interrupt => "returns from interrupt",
                _ => "returns",
            };
            let target = format_address(symbols, value);
            let source = format_source_places(symbols, value);
            let change = match entry {
                Some(call) if call.return_address != value => {
                    format!(", changed from {:04X}", call.return_address)
                }
                _ => String::new(),
            };
            notes.push(format!("{kind} to {target}{source}{change}"));
        } else if !is_single
            && value >= LOWEST_NAMED_VALUE
            && let Some(name) = symbols.find_name(value)
        {
            notes.push(name.to_string());
        }
        let size = if is_single { 1 } else { 2 };
        for (name, pointer) in pointers {
            let offset = u32::from(pointer).checked_sub(address);
            match offset.filter(|offset| *offset < size) {
                Some(0) => notes.push(format!("<- {name}")),
                Some(_) => notes.push(format!("<- {name} at the high byte")),
                None => {}
            }
        }
        let line = format!("  {place:04X}  {shown:<4}  {}", notes.join("  "));
        text += &format!("{}\n", line.trim_end());
        address += size;
        if is_return {
            number += 1;
            text += &format_frame_title(symbols, number, &frames[number]);
        }
    }
    Ok(text)
}

/// Format the title above the values of a frame.
///
/// # Arguments
/// * `symbols` - Names and source lines.
/// * `number` - Number of the frame.
/// * `frame` - The frame.
///
/// # Returns
/// One line of text.
fn format_frame_title(
    symbols: &Symbols,
    number: usize,
    frame: &StackFrame,
) -> String {
    let address = format_address(symbols, frame.address);
    let source = format_source_places(symbols, frame.address);
    format!("frame {number:X}, at {address}{source}\n")
}
