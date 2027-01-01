//! Commands that show the calls and what they have left on the stack.

use super::commands::{
    CommandResult, DEFAULT_LINES, check_count, parse_optional, take_raw_option,
};
use super::session::Session;
use crate::debug::calls::CallFrame;
use crate::debug::stack::list_stack;
use crate::debug::symbols::Symbols;
use crate::debug::text::{
    format_address, format_instruction, format_source_lines,
    format_source_places, parse_number,
};
use crate::debug::{AddressView, Debugger, StackFrame};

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
    let debugger = &*session.debugger;
    let (symbols, arguments) = take_raw_option(&debugger.symbols, arguments);
    check_count(&arguments, 0, 0)?;
    let frames = session.debugger.list_frames();
    if frames.len() == 1 {
        return Ok("no calls\n".to_string());
    }
    let mut text = String::new();
    for (number, frame) in frames.iter().enumerate() {
        let mark = if number == session.frame { '>' } else { ' ' };
        text += &format!("{mark}{number:2X}  ");
        let layout = frame.entry.as_ref().map(|call| call.layout);
        let mut view =
            debugger.get_earlier_view(layout.unwrap_or(frame.layout));
        view.symbols = symbols;
        text += &match &frame.entry {
            Some(call) => format!(
                "{}  {} {}, returns to {}\n",
                format_target(debugger, symbols, call),
                if call.is_interrupt {
                    "interrupted at"
                } else {
                    "called from"
                },
                format_address(&view, call.origin),
                format_address(&view, call.return_address)
            ),
            None => format!(
                "{}  first call known\n",
                format_address(&view, frame.address)
            ),
        };
    }
    Ok(text)
}

/// Format the address of a routine that was called.
///
/// # Arguments
/// * `debugger` - The debugger.
/// * `symbols` - Names, perhaps none.
/// * `call` - The call.
///
/// # Returns
/// The address with the memory and the name, if there are any.
fn format_target(
    debugger: &Debugger,
    symbols: &Symbols,
    call: &CallFrame,
) -> String {
    let mut view = debugger.get_earlier_view(call.target_layout);
    view.symbols = symbols;
    format_address(&view, call.target)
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
    if number != session.frame && session.console.is_editor() {
        return Err("select the routine in the call stack".into());
    }
    session.frame = number;
    let view = session.debugger.get_earlier_view(frame.layout);
    let state =
        match number.checked_sub(1).and_then(|n| frames[n].entry.as_ref()) {
            Some(call) if call.is_interrupt => "interrupted at",
            Some(_) => "calling at",
            None => "now at",
        };
    let instruction = session
        .debugger
        .disassemble_with(view.layout, frame.address);
    let place = match view.describe_address(frame.address) {
        Some(name) => format!("{name}:\n"),
        None => String::new(),
    };
    Ok(format!(
        "frame {number:X} of {last:X}, {state}\n{place}{}{}",
        format_source_lines(view.symbols, view.locate(frame.address)),
        format_instruction(&view, &instruction)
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
pub fn show_stack(session: &mut Session, arguments: &[&str]) -> CommandResult {
    let (symbols, arguments) =
        take_raw_option(&session.debugger.symbols, arguments);
    check_count(&arguments, 0, 1)?;
    let count = parse_optional(session, arguments.first(), DEFAULT_LINES)?;
    let frames = session.debugger.list_frames();
    let number = session.frame;
    let format_title = |number: usize| {
        let mut view = session.debugger.get_earlier_view(frames[number].layout);
        view.symbols = symbols;
        format_frame_title(&view, number, &frames[number])
    };
    let mut text = format_title(number);
    for entry in list_stack(session.debugger, symbols, number, count) {
        let shown = if entry.is_single {
            format!("{:02X}", entry.value)
        } else {
            format!("{:04X}", entry.value)
        };
        let notes = entry.notes.join("  ");
        let line = format!("  {:04X}  {shown:<4}  {notes}", entry.address);
        text += &format!("{}\n", line.trim_end());
        if entry.is_return {
            text += &format_title(entry.frame + 1);
        }
    }
    Ok(text)
}

/// Format the title above the values of a frame.
///
/// # Arguments
/// * `view` - Memories, names and source lines.
/// * `number` - Number of the frame.
/// * `frame` - The frame.
///
/// # Returns
/// One line of text.
fn format_frame_title(
    view: &AddressView,
    number: usize,
    frame: &StackFrame,
) -> String {
    let address = format_address(view, frame.address);
    let location = view.locate(frame.address);
    let source = format_source_places(view.symbols, location);
    format!("frame {number:X}, at {address}{source}\n")
}
