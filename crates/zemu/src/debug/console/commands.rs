//! The commands that work with every machine.

use super::frames::{
    select_called, select_caller, show_calls, show_frame, show_stack,
};
use super::keys::{press_keys, release_keys, type_text};
use super::session::{Ending, Session};
use super::symbol_files::{load_matching_symbols, load_symbols};
use super::variables::{change_variable, print_value, show_variables};
use crate::debug::registers::find_register;
use crate::debug::symbols::{LineLevel, SourcePlace, Symbols};
use crate::debug::text::{
    format_address, format_all_registers, format_dump, format_instruction,
    format_machine_registers, format_named_instruction, format_source,
    format_source_lines, format_source_places, parse_address, parse_byte,
    parse_memory_address, parse_number, parse_places, parse_source_line,
    parse_value,
};
use crate::debug::{Goal, HistoryEvent, LineMode, StopReason, ToolError};
use crate::device::PortRange;
use crate::host::pictures::encode_screenshot;
use crate::memory::{MemoryHandle, MemoryMap};
use crate::target::REGISTERS;

/// Entries shown by commands such as `history` if no number is given.
pub const DEFAULT_LINES: u64 = 16;
/// Lines that `list` shows before the one that was asked for.
const LINES_BEFORE: usize = 5;
/// Bytes shown by `dump` if no size is given.
const DEFAULT_DUMP_SIZE: u64 = 64;

/// Option that shows addresses as numbers only.
const RAW_OPTION: &str = "--raw";

/// The option of `symbols` that shows names instead of files.
const LIST_OPTION: &str = "--list";
/// What `--raw` uses instead of the names of the program.
static NO_SYMBOLS: Symbols = Symbols::new();

/// A command result is text to show, or an error to report.
pub type CommandResult = Result<String, ToolError>;

/// A command connects a name with the function that carries it out.
pub struct Command {
    /// Full name.
    pub name: &'static str,
    /// Short name, or an empty text.
    pub short: &'static str,
    /// Arguments; those in brackets can be left out.
    pub arguments: &'static str,
    /// What it does, in one line.
    pub summary: &'static str,
    /// The function.
    pub run: fn(&mut Session, &[&str]) -> CommandResult,
}

/// Build a command.
///
/// # Arguments
/// * `name` - Full name.
/// * `short` - Short name, or an empty text.
/// * `arguments` - Arguments for the help text.
/// * `summary` - What it does.
/// * `run` - The function.
///
/// # Returns
/// The command.
const fn build_command(
    name: &'static str,
    short: &'static str,
    arguments: &'static str,
    summary: &'static str,
    run: fn(&mut Session, &[&str]) -> CommandResult,
) -> Command {
    Command {
        name,
        short,
        arguments,
        summary,
        run,
    }
}

/// All commands in the order of the help text.
#[rustfmt::skip]
pub const COMMANDS: &[Command] = &[
    build_command("step", "s", "[COUNT]",
        "execute one or more instructions", execute_steps),
    build_command("next", "n", "",
        "execute one instruction, and a call as a whole", step_over),
    build_command("line", "l", "",
        "go to the next source line, also in calls and macros", step_line),
    build_command("nextline", "nl", "",
        "go to the next source line, over calls and macros", step_over_line),
    build_command("finish", "f", "",
        "run until the current routine returns", finish_call),
    build_command("run", "r", "",
        "run until a breakpoint or a pause", run_freely),
    build_command("until", "u", "ADDRESS|FILE:LINE",
        "run until an address or a source line is reached", run_until),
    build_command("cycles", "", "COUNT",
        "run for a number of T-states", run_cycles),
    build_command("pause", "", "",
        "stop the running machine; Ctrl+C does the same", report_pause),
    build_command("reset", "", "",
        "reset the machine", reset_machine),
    build_command("break", "b", "[ADDRESS|FILE:LINE]",
        "set a breakpoint, or list them all", set_breakpoint),
    build_command("delete", "", "ADDRESS|FILE:LINE|all",
        "remove breakpoints", delete_breakpoint),
    build_command("registers", "g", "",
        "show all registers, in an outer frame those at the call",
        show_registers),
    build_command("set", "", "REGISTER|VARIABLE VALUE",
        "change a register, one of a device (DEVICE.REGISTER) or a variable",
        set_register),
    build_command("list", "", "[ADDRESS|FILE:LINE] [COUNT]",
        "show the source around a place", list_source),
    build_command("variables", "v", "[global]",
        "show the variables of a compiled function", show_variables),
    build_command("print", "p", "VARIABLE",
        "show a variable or a part of it, such as balls[2].x or *place",
        print_value),
    build_command("level", "", "[source|assembly|switch]",
        "for compiled code, show the lines of its source or its assembly",
        select_level),
    build_command("disassemble", "d", "[ADDRESS] [COUNT] [--raw]",
        "show instructions", show_instructions),
    build_command("dump", "m", "ADDRESS|MEMORY@ADDRESS [SIZE]",
        "show what the CPU sees, or a memory that can be hidden", dump_memory),
    build_command("peek", "", "ADDRESS",
        "show one byte", peek_memory),
    build_command("poke", "", "ADDRESS BYTE...",
        "change memory, even ROM", poke_memory),
    build_command("in", "", "PORT",
        "read a port, as the CPU does; devices lists the ports", read_port),
    build_command("out", "", "PORT BYTE",
        "write to a port, as the CPU does", write_port),
    build_command("fill", "", "ADDRESS SIZE BYTE",
        "fill memory with one value", fill_memory),
    build_command("load", "", "FILE ADDRESS",
        "copy a file into memory", load_file),
    build_command("save", "", "FILE ADDRESS SIZE",
        "write memory to a file", save_file),
    build_command("symbols", "", "[FILE|clear|--list [NAME]]",
        "load names from a debug file of zasm, list or forget them",
        manage_symbols),
    build_command("calls", "c", "[--raw]",
        "show the calls that have not returned", show_calls),
    build_command("up", "", "",
        "look at the caller, for list, disassemble and stack", select_caller),
    build_command("down", "", "",
        "look at the called routine again", select_called),
    build_command("frame", "", "[NUMBER]",
        "look at a routine by its number in calls", show_frame),
    build_command("stack", "", "[COUNT] [--raw]",
        "show the stack, with return addresses", show_stack),
    build_command("history", "h", "[COUNT] [--raw]",
        "show the last instructions executed", show_history),
    build_command("devices", "", "",
        "show the memories, the devices and their registers", show_devices),
    build_command("type", "", "TEXT",
        "type a text on the keyboard of the machine; \\n is Enter", type_text),
    build_command("press", "", "KEY...",
        "press keys together, such as enter or shift 1", press_keys),
    build_command("release", "", "",
        "release keys that a breakpoint left pressed", release_keys),
    build_command("screenshot", "", "FILE",
        "save what the screen shows as a PNG file", take_screenshot),
    build_command("source", "", "FILE",
        "execute the commands in a file", execute_script),
    build_command("detach", "", "",
        "leave and let the machine run", detach),
    build_command("quit", "q", "",
        "end the emulator", quit),
    build_command("help", "?", "",
        "show this text", show_help),
];

/// Check the number of arguments.
///
/// # Arguments
/// * `arguments` - The arguments.
/// * `minimum` - Smallest number allowed.
/// * `maximum` - Largest number allowed.
///
/// # Errors
/// Fails if there are too few or too many.
pub fn check_count(
    arguments: &[&str],
    minimum: usize,
    maximum: usize,
) -> Result<(), ToolError> {
    if arguments.len() < minimum {
        return Err("an argument is missing, see help".into());
    }
    if arguments.len() > maximum {
        return Err("too many arguments, see help".into());
    }
    Ok(())
}

/// Take `--raw` out of the arguments, which hides all names.
///
/// # Arguments
/// * `symbols` - The names of the debugger.
/// * `arguments` - The arguments. The option can be anywhere.
///
/// # Returns
/// The names to show, and the other arguments.
pub fn take_raw_option<'a>(
    symbols: &'a Symbols,
    arguments: &[&'a str],
) -> (&'a Symbols, Vec<&'a str>) {
    let is_option = |argument: &&str| *argument == RAW_OPTION;
    let others = arguments
        .iter()
        .copied()
        .filter(|a| !is_option(a))
        .collect();
    if arguments.iter().any(is_option) {
        (&NO_SYMBOLS, others)
    } else {
        (symbols, others)
    }
}

/// Parse an optional number.
///
/// # Arguments
/// * `session` - The session.
/// * `text` - The argument, if given.
/// * `default` - Value to use without an argument.
///
/// # Returns
/// The number.
///
/// # Errors
/// Fails if the argument is not a number.
pub fn parse_optional(
    session: &Session,
    text: Option<&&str>,
    default: u64,
) -> Result<u64, ToolError> {
    match text {
        Some(text) => Ok(parse_number(session.debugger, text)?),
        None => Ok(default),
    }
}

/// Run towards a goal until the user pauses the machine.
///
/// # Arguments
/// * `session` - The session.
/// * `goal` - How far to run.
///
/// # Returns
/// Why the machine stopped.
fn run_to_goal(session: &mut Session, goal: Goal) -> StopReason {
    let console = &mut *session.console;
    session.debugger.run(goal, &mut || console.is_pausing())
}

/// Run towards a goal and describe where the machine stopped.
///
/// # Arguments
/// * `session` - The session.
/// * `goal` - How far to run.
///
/// # Returns
/// The description.
fn describe_run(session: &mut Session, goal: Goal) -> String {
    let reason = run_to_goal(session, goal);
    session.describe_stop(reason)
}

/// Carry out `step`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - Number of steps.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if the arguments are wrong.
fn execute_steps(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 0, 1)?;
    match parse_optional(session, arguments.first(), 1)? {
        0 => Ok(session.describe_state()),
        count => Ok(describe_run(session, Goal::Steps(count))),
    }
}

/// Carry out `next`.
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
fn step_over(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 0, 0)?;
    let console = &mut *session.console;
    let reason = session.debugger.step_over(&mut || console.is_pausing());
    Ok(session.describe_stop(reason))
}

/// Step by source line and describe where the machine stopped.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - None expected.
/// * `mode` - What to pass over.
///
/// # Returns
/// The description.
///
/// # Errors
/// Fails if there are arguments or no source is known.
fn describe_line_step(
    session: &mut Session,
    arguments: &[&str],
    mode: LineMode,
) -> CommandResult {
    check_count(arguments, 0, 0)?;
    let console = &mut *session.console;
    let reason = session
        .debugger
        .step_line(mode, &mut || console.is_pausing());
    let reason = reason.ok_or(
        "no source is known; load a program with its debug file and source",
    )?;
    Ok(session.describe_stop(reason))
}

/// Carry out `line`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - None expected.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if there are arguments or no source is known.
fn step_line(session: &mut Session, arguments: &[&str]) -> CommandResult {
    describe_line_step(session, arguments, LineMode::Into)
}

/// Carry out `nextline`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - None expected.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if there are arguments or no source is known.
fn step_over_line(session: &mut Session, arguments: &[&str]) -> CommandResult {
    describe_line_step(session, arguments, LineMode::Over { entered_macros: 0 })
}

/// Carry out `finish`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - None expected.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if there are arguments or no call was recorded.
fn finish_call(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 0, 0)?;
    let console = &mut *session.console;
    let reason = session.debugger.finish_call(&mut || console.is_pausing());
    let reason = reason.ok_or("no call to return from")?;
    Ok(session.describe_stop(reason))
}

/// Carry out `run`.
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
fn run_freely(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 0, 0)?;
    if session.console.can_run_on() {
        session.is_running_on = true;
        return Ok(String::new());
    }
    let hint = session.console.get_pause_hint();
    session.console.print_text(hint);
    Ok(describe_run(session, Goal::Endless))
}

/// Carry out `until`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - The address or source line.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if the arguments are wrong, or if the line has code at several
/// addresses.
fn run_until(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 1, 1)?;
    match parse_places(session.debugger, arguments[0])?.as_slice() {
        [address] => Ok(describe_run(session, Goal::Address(*address))),
        addresses => Err(format!(
            "{} has code at {} addresses (decimal), use break",
            arguments[0],
            addresses.len()
        )
        .into()),
    }
}

/// Carry out `cycles`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - Number of T-states.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if the arguments are wrong.
fn run_cycles(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 1, 1)?;
    let count = parse_number(session.debugger, arguments[0])?;
    Ok(describe_run(session, Goal::Cycles(count)))
}

/// Carry out `pause` while the machine is not running.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - Ignored.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Never fails.
fn report_pause(_session: &mut Session, _arguments: &[&str]) -> CommandResult {
    Ok("the machine is not running\n".to_string())
}

/// Carry out `reset`.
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
fn reset_machine(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 0, 0)?;
    session.debugger.reset();
    Ok(session.describe_state())
}

/// Carry out `break`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - The address or source line, or nothing to list all
///   breakpoints.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if the arguments are wrong.
fn set_breakpoint(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 0, 1)?;
    if let Some(text) = arguments.first() {
        let mut reply = String::new();
        for address in parse_places(session.debugger, text)? {
            session.debugger.add_breakpoint(address);
            let symbols = &session.debugger.symbols;
            let place = format_address(symbols, address);
            let source = format_source_places(symbols, address);
            reply += &format!("breakpoint at {place}{source}\n");
        }
        return Ok(reply);
    }
    let debugger = &session.debugger;
    let lines: String = debugger
        .get_breakpoints()
        .iter()
        .map(|&address| {
            let instruction = debugger.disassemble(address);
            let symbols = &debugger.symbols;
            let source = format_source_lines(symbols, address);
            source + &format_named_instruction(symbols, &instruction)
        })
        .collect();
    if lines.is_empty() {
        return Ok("no breakpoints\n".to_string());
    }
    Ok(lines)
}

/// Carry out `delete`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - An address, a source line or `all`.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if there is no such breakpoint.
fn delete_breakpoint(
    session: &mut Session,
    arguments: &[&str],
) -> CommandResult {
    check_count(arguments, 1, 1)?;
    if arguments[0] == "all" {
        for address in session.debugger.get_breakpoints().clone() {
            session.debugger.remove_breakpoint(address);
        }
        return Ok("all breakpoints removed\n".to_string());
    }
    let mut reply = String::new();
    for address in parse_places(session.debugger, arguments[0])? {
        if session.debugger.remove_breakpoint(address) {
            reply += &format!("breakpoint at {address:04X} removed\n");
        }
    }
    if reply.is_empty() {
        return Err(format!("no breakpoint at {}", arguments[0]).into());
    }
    Ok(reply)
}

/// Carry out `registers`.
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
fn show_registers(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 0, 0)?;
    if session.frame == 0 {
        return Ok(format_machine_registers(session.debugger.get_machine()));
    }
    let frames = session.debugger.list_frames();
    let registers = &frames[session.frame].registers;
    Ok(format!(
        "frame {:X}, when it was left:\n{}",
        session.frame,
        format_all_registers(registers)
    ))
}

/// Carry out `set`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - Name of the register, or a variable of a compiled program,
///   and new value. `$a` is always the register.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if the register does not exist or cannot hold the value.
fn set_register(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 2, usize::MAX)?;
    let text = session.argument_text.clone();
    let (target, value) = split_value(&text).ok_or("no value")?;
    let changed = change_variable(session, target, value)?;
    if let Some(reply) = changed {
        return Ok(reply);
    }
    check_count(arguments, 2, 2)?;
    let name = arguments[0].to_lowercase();
    let name = name.strip_prefix('$').unwrap_or(&name).to_string();
    let number = parse_value(session.debugger, arguments[1])?;
    let machine = session.debugger.get_machine_mut();
    if let Some((device, register)) = name.split_once('.') {
        let is_changed = u32::try_from(number).is_ok_and(|value| {
            machine.set_device_register(device, register, value)
        });
        if !is_changed {
            return Err(format!("{name} cannot be set to this value").into());
        }
        return Ok(String::new());
    }
    let Some(register) = find_register(&name) else {
        let names = REGISTERS.map(|register| register.name).join(" ");
        return Err(format!("no register {name}; there are: {names}").into());
    };
    let is_changed = u16::try_from(number)
        .is_ok_and(|value| register.write(&mut machine.cpu, value));
    if !is_changed {
        return Err(format!("{} is too large for {name}", arguments[1]).into());
    }
    Ok(session.describe_state())
}

/// Split what stands behind `set`.
///
/// # Arguments
/// * `text` - The text, such as `planet "Red Mars"` or `balls[1] .x 5`.
///
/// # Returns
/// The target and its value, or nothing if one is missing. A value in quotes
/// can have spaces, any other value is the last word.
fn split_value(text: &str) -> Option<(&str, &str)> {
    let text = text.trim();
    // The quote in `af'` belongs to the name of the register.
    let is_start = |(place, _): &(usize, char)| {
        text[*place..].trim_start().starts_with(['"', '\''])
    };
    let mut spaces = text.char_indices().filter(|(_, c)| c.is_whitespace());
    let place = match spaces.find(is_start) {
        Some((place, _)) => place,
        None => text.rfind(char::is_whitespace)?,
    };
    let (target, value) = text.split_at(place);
    Some((target.trim_end(), value.trim_start()))
}

/// Carry out `list`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - Address or source line, and number of lines.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if the arguments are wrong or the source is not known.
fn list_source(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 0, 2)?;
    let count = parse_optional(session, arguments.get(1), DEFAULT_LINES)?;
    let symbols = &session.debugger.symbols;
    let pc = session.get_frame_address();
    let text = arguments.first();
    let source_line = match text {
        Some(text) => parse_source_line(text)?,
        None => None,
    };
    let mut place = if let Some((name, line)) = source_line {
        SourcePlace {
            file: symbols.find_source(name)?,
            name: name.to_string(),
            line,
        }
    } else {
        let address = match text {
            Some(text) => parse_address(session.debugger, text)?,
            None => pc,
        };
        symbols
            .find_place(address)
            .ok_or_else(|| format!("no source line belongs to {address:04X}"))?
    };
    let lines = place.file.lines.as_ref();
    let size = lines
        .ok_or_else(|| format!("the source {} was not loaded", place.name))?
        .len();
    if place.line > size {
        let name = &place.name;
        return Err(format!("{name} has only {size} lines (decimal)").into());
    }
    place.line = place.line.saturating_sub(LINES_BEFORE).max(1);
    Ok(format_source(symbols, &place, count as usize, pc))
}

/// Carry out `level`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - `source` or `assembly`, `switch` for the other one, or
///   nothing to show which it is.
///
/// # Returns
/// Text to show, with the current line.
///
/// # Errors
/// Fails if the arguments are wrong or nobody has written the assembly.
fn select_level(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 0, 1)?;
    let address = session.get_frame_address();
    let symbols = &mut session.debugger.symbols;
    let level = match (arguments.first(), symbols.level) {
        (None, level) => level,
        (Some(&"source"), _) | (Some(&"switch"), LineLevel::Assembly) => {
            LineLevel::Source
        }
        (Some(&"assembly"), _) | (Some(&"switch"), LineLevel::Source) => {
            LineLevel::Assembly
        }
        (Some(text), _) => {
            let message = format!("{text} is neither source nor assembly");
            return Err(message.into());
        }
    };
    if level == LineLevel::Assembly && !symbols.has_assembly() {
        let message = "the assembly of this program is not known; zcc writes \
                       it with --assembly, and VS Code with \"assembly\" in \
                       zedex.build.results";
        return Err(message.into());
    }
    symbols.level = level;
    let name = match symbols.level {
        LineLevel::Source => "source",
        LineLevel::Assembly => "assembly",
    };
    let lines = format_source_lines(symbols, address);
    Ok(format!("lines of the {name}\n{lines}"))
}

/// Carry out `disassemble`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - Address and number of instructions.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if the arguments are wrong.
fn show_instructions(
    session: &mut Session,
    arguments: &[&str],
) -> CommandResult {
    let (symbols, arguments) =
        take_raw_option(&session.debugger.symbols, arguments);
    check_count(&arguments, 0, 2)?;
    let mut address = match arguments.first() {
        Some(text) => parse_address(session.debugger, text)?,
        None => session.get_frame_address(),
    };
    let count = parse_optional(session, arguments.get(1), DEFAULT_LINES)?;
    let mut text = String::new();
    for _ in 0..count.min(0x10000) {
        let instruction = session.debugger.disassemble(address);
        text += &format_named_instruction(symbols, &instruction);
        address = instruction.get_end();
    }
    Ok(text)
}

/// Carry out `dump`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - Address, or memory and address in it, and the size.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if the arguments are wrong.
fn dump_memory(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 1, 2)?;
    let size = parse_optional(session, arguments.get(1), DEFAULT_DUMP_SIZE)?;
    let size = size.min(0x10000) as usize;
    let machine = session.debugger.get_machine();
    let place = parse_memory_address(session.debugger, arguments[0])?;
    if let Some((memory, start)) = place {
        let bytes = &machine.get_memory_map().get_bytes(memory)[start..];
        return Ok(format_dump(start, &bytes[..size.min(bytes.len())]));
    }
    let address = parse_address(session.debugger, arguments[0])?;
    let start = usize::from(address);
    let size = size.min(0x10000 - start);
    let bytes: Vec<u8> = (start..start + size)
        .map(|address| machine.peek_memory(address as u16))
        .collect();
    Ok(format_dump(start, &bytes))
}

/// Carry out `peek`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - The address.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if the arguments are wrong.
fn peek_memory(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 1, 1)?;
    let address = parse_address(session.debugger, arguments[0])?;
    let value = session.debugger.get_machine().peek_memory(address);
    Ok(format!("{address:04X}: {value:02X} (#{value})\n"))
}

/// Change a range of memory.
///
/// # Arguments
/// * `session` - The session.
/// * `address` - First address.
/// * `bytes` - New contents.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if the range goes beyond `FFFF` or contains unused addresses.
fn change_memory(
    session: &mut Session,
    address: u16,
    bytes: &[u8],
) -> CommandResult {
    let start = usize::from(address);
    if start + bytes.len() > 0x10000 {
        return Err("the bytes do not fit below 10000".into());
    }
    let machine = session.debugger.get_machine_mut();
    let mut failures = 0;
    for (offset, &byte) in bytes.iter().enumerate() {
        if !machine.poke_memory((start + offset) as u16, byte) {
            failures += 1;
        }
    }
    if failures > 0 {
        let message = format!("no memory at {failures} of the addresses");
        return Err(message.into());
    }
    Ok(format!("{} bytes written (decimal)\n", bytes.len()))
}

/// Carry out `poke`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - Address and bytes.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if the arguments are wrong or there is no memory.
fn poke_memory(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 2, usize::MAX)?;
    let address = parse_address(session.debugger, arguments[0])?;
    let bytes: Result<Vec<u8>, String> = arguments[1..]
        .iter()
        .map(|text| parse_byte(session.debugger, text))
        .collect();
    change_memory(session, address, &bytes?)
}

/// Carry out `in`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - The port.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if the arguments are wrong.
fn read_port(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 1, 1)?;
    let port = parse_address(session.debugger, arguments[0])?;
    let value = session.debugger.get_machine_mut().read_port(port);
    Ok(format!("port {port:04X}: {value:02X} (#{value})\n"))
}

/// Carry out `out`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - The port and the byte.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if the arguments are wrong.
fn write_port(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 2, 2)?;
    let port = parse_address(session.debugger, arguments[0])?;
    let value = parse_byte(session.debugger, arguments[1])?;
    session.debugger.get_machine_mut().write_port(port, value);
    Ok(format!("{value:02X} written to port {port:04X}\n"))
}

/// Carry out `fill`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - Address, size and byte.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if the arguments are wrong or there is no memory.
fn fill_memory(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 3, 3)?;
    let address = parse_address(session.debugger, arguments[0])?;
    let size = parse_number(session.debugger, arguments[1])?;
    let byte = parse_byte(session.debugger, arguments[2])?;
    // One more than fits is enough to get the error message.
    let bytes = vec![byte; size.min(0x10001) as usize];
    change_memory(session, address, &bytes)
}

/// Carry out `load`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - File and address.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if the file cannot be read or does not fit.
///
/// # Details
/// If a debug file of the same program is next to it, its names are loaded.
fn load_file(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 2, 2)?;
    let address = parse_address(session.debugger, arguments[1])?;
    let files = session.files;
    let file = files.locate(arguments[0]);
    let text = change_memory(session, address, &files.read(&file)?)?;
    let names =
        load_matching_symbols(session.debugger, files, &file, Some(address));
    Ok(text + &names)
}

/// Carry out `save`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - File, address and size.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if the file cannot be written or the range is too large.
fn save_file(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 3, 3)?;
    let start = usize::from(parse_address(session.debugger, arguments[1])?);
    let size = parse_number(session.debugger, arguments[2])?;
    if size > (0x10000 - start) as u64 {
        return Err("the range goes beyond FFFF".into());
    }
    let machine = session.debugger.get_machine();
    let bytes: Vec<u8> = (start..start + size as usize)
        .map(|address| machine.peek_memory(address as u16))
        .collect();
    let file = session.files.locate(arguments[0]);
    session.files.write(&file, &bytes)?;
    Ok(format!("{size} bytes saved (decimal)\n"))
}

/// Carry out `symbols`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - A file, `clear`, `--list` with a part of the names to
///   show, or nothing to list the files.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if the file cannot be read or is no debug file.
fn manage_symbols(session: &mut Session, arguments: &[&str]) -> CommandResult {
    if arguments.first() == Some(&LIST_OPTION) {
        check_count(arguments, 1, 2)?;
        let part = arguments.get(1).unwrap_or(&"");
        return Ok(list_names(&session.debugger.symbols, part));
    }
    check_count(arguments, 0, 1)?;
    match arguments.first() {
        None => {
            let files: String = session
                .debugger
                .symbols
                .list_names()
                .iter()
                .map(|(file, names)| {
                    format!("{} names from {file} (decimal)\n", names.len())
                })
                .collect();
            Ok(if files.is_empty() {
                "no names\n".to_string()
            } else {
                files
            })
        }
        Some(&"clear") => {
            session.debugger.symbols.remove_all();
            Ok("all names forgotten\n".to_string())
        }
        Some(name) => {
            let file = session.files.locate(name);
            Ok(load_symbols(session.debugger, session.files, &file)?)
        }
    }
}

/// List names with their values.
///
/// # Arguments
/// * `symbols` - The names of the debugger.
/// * `part` - Text that a name must contain, in upper or lower case.
///
/// # Returns
/// Text to show, one part for each file.
fn list_names(symbols: &Symbols, part: &str) -> String {
    let part = part.to_ascii_lowercase();
    let mut text = String::new();
    for (file, mut names) in symbols.list_names() {
        names.retain(|(name, _)| name.to_ascii_lowercase().contains(&part));
        if names.is_empty() {
            continue;
        }
        text += &format!("{file}\n");
        for (name, value) in names {
            text += &match u16::try_from(value) {
                Ok(value) => format!("  {value:04X}  {name}\n"),
                Err(_) => format!("  #{value}  {name}\n"),
            };
        }
    }
    if text.is_empty() {
        text += "no names\n";
    }
    text
}

/// Carry out `history`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - Number of entries.
///
/// # Returns
/// Text to show, the latest entry last.
///
/// # Errors
/// Fails if the arguments are wrong.
fn show_history(session: &mut Session, arguments: &[&str]) -> CommandResult {
    let (symbols, arguments) =
        take_raw_option(&session.debugger.symbols, arguments);
    check_count(&arguments, 0, 1)?;
    let count = parse_optional(session, arguments.first(), DEFAULT_LINES)?;
    let entries = session.debugger.get_history();
    let skipped = entries.len().saturating_sub(count as usize);
    let mut text = String::new();
    for entry in entries.iter().skip(skipped) {
        let line = match (entry.disassemble(), entry.event) {
            (Some(instruction), _) => format_instruction(symbols, &instruction),
            (None, HistoryEvent::Served) => {
                format!("{:04X}  (done by a drive)\n", entry.address)
            }
            (None, _) => format!("{:04X}  (interrupt)\n", entry.address),
        };
        text += &format!("{:>10}  {line}", entry.clock);
    }
    if text.is_empty() {
        text += "nothing executed yet\n";
    }
    Ok(text)
}

/// Carry out `devices`.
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
fn show_devices(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 0, 0)?;
    let machine = session.debugger.get_machine();
    let map = machine.get_memory_map();
    let mut text = "memory\n".to_string();
    for memory in map.list_memories() {
        text += &describe_memory(map, memory);
    }
    for device in machine.get_devices() {
        let name = device.get_name();
        text += &format!("{name}\n");
        for range in device.list_register_addresses() {
            text += &format!(
                "  registers in memory: {:04X}-{:04X}\n",
                range.first, range.last
            );
        }
        for range in device.list_ports() {
            text += &describe_ports(&range);
        }
        for register in device.list_registers() {
            let width = usize::from(register.bits.div_ceil(4));
            text += &format!(
                "  register {name}.{}: {:0width$X}\n",
                register.name, register.value
            );
        }
    }
    Ok(text)
}

/// Describe the ports of a device.
///
/// # Arguments
/// * `range` - The ports.
///
/// # Returns
/// One line, for example `port 00FE (every xxxxxxxx xxxxxxx0): ...`. An `x`
/// is an address line that the device does not look at.
fn describe_ports(range: &PortRange) -> String {
    let mut text = format!("  port {:04X}", range.usual_port);
    if range.mask != u16::MAX {
        text += " (every ";
        for line in (0..u16::BITS).rev() {
            let bit = 1 << line;
            text.push(match (range.mask & bit != 0, range.value & bit != 0) {
                (false, _) => 'x',
                (true, false) => '0',
                (true, true) => '1',
            });
            if line == 8 {
                text.push(' ');
            }
        }
        text.push(')');
    }
    text.push(':');
    let mut separator = "";
    for (direction, purpose) in [("in", range.input), ("out", range.output)] {
        if !purpose.is_empty() {
            text += &format!("{separator} {direction}: {purpose}");
            separator = ";";
        }
    }
    text + "\n"
}

/// Describe a memory and where the CPU sees it.
///
/// # Arguments
/// * `map` - All memories.
/// * `memory` - The memory.
///
/// # Returns
/// One line.
fn describe_memory(map: &MemoryMap, memory: MemoryHandle) -> String {
    let view = map.get_view(memory);
    let access = if view.is_writable {
        "read and write"
    } else {
        "read only"
    };
    let speed = if view.is_contended { ", contended" } else { "" };
    let mappings = map.list_mappings(memory);
    let places: Vec<String> = mappings
        .iter()
        .map(|mapping| format!("{:04X}-{:04X}", mapping.first, mapping.last))
        .collect();
    let visibility = if places.is_empty() {
        "hidden".to_string()
    } else {
        format!("visible at {}", places.join(" and "))
    };
    let size = view.bytes.len();
    format!(
        "  {}: {size:X} bytes, {access}{speed}, {visibility}\n",
        view.name
    )
}

/// Carry out `source`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - The file.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if the file cannot be read.
fn execute_script(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 1, 1)?;
    let script = session.files.read(&session.files.locate(arguments[0]))?;
    session
        .console
        .insert_script(&String::from_utf8_lossy(&script));
    Ok(String::new())
}

/// Carry out `screenshot`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - The file.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if the machine has no video device or the file cannot be written.
fn take_screenshot(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 1, 1)?;
    let picture = encode_screenshot(session.debugger.get_machine())?;
    let file = session.files.locate(arguments[0]);
    session.files.write(&file, &picture)?;
    Ok(format!("screen saved to {}\n", arguments[0]))
}

/// Carry out `detach`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - None expected.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Fails if the debugger was not reached over TCP.
fn detach(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 0, 0)?;
    if !session.console.can_detach() {
        return Err("only possible over TCP; use run or quit".into());
    }
    session.ending = Some(Ending::Detach);
    Ok("detached, the machine runs on\n".to_string())
}

/// Carry out `quit`.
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
fn quit(session: &mut Session, arguments: &[&str]) -> CommandResult {
    check_count(arguments, 0, 0)?;
    session.ending = Some(Ending::Quit);
    Ok(String::new())
}

/// Carry out `help`.
///
/// # Arguments
/// * `session` - The session.
/// * `arguments` - Ignored.
///
/// # Returns
/// Text to show.
///
/// # Errors
/// Never fails.
fn show_help(session: &mut Session, _arguments: &[&str]) -> CommandResult {
    let mut text = String::new();
    for command in COMMANDS {
        let usage = format!("{} {}", command.name, command.arguments);
        text +=
            &format!("{:<2} {usage:<34} {}\n", command.short, command.summary);
    }
    if !session.tools.is_empty() {
        text += "\nOnly for this machine:\n";
    }
    for tool in session.tools.iter() {
        let usage = format!("{} {}", tool.get_name(), tool.get_arguments());
        text += &format!("   {usage:<34} {}\n", tool.get_summary());
    }
    text += "\nAll numbers, also counts, are hexadecimal: 1F or 0x1F.\n\
             Write #31 for decimal and $hl for the value of a register.\n\
             An address can also be a name, such as main or main+5.\n\
             A source line is a file and a decimal number: demo.asm:84.\n\
             --raw shows addresses without names.\n\n";
    text += if session.console.is_editor() {
        "Files are on the computer of the emulator.\n"
    } else {
        "Files are on your computer, and remote:FILE on that of the\n\
         emulator.\n\
         !COMMAND runs a command of the shell on your computer.\n"
    };
    Ok(text)
}

#[cfg(test)]
#[path = "../../../tests/unit/debug/console/test_commands.rs"]
mod tests;
